// StarScreen panel firmware entry point: board drivers + LVGL + the StarScreen core.
// Unofficial and independent; not endorsed or supported by Cloud Imperium Games.
#ifndef VMFD_TICKER   // the LED ticker has its own entry point (src/ticker/)
#include <Arduino.h>
#include <stdarg.h>
#include <Preferences.h>
#include <lvgl.h>

#if defined(VMFD_BOARD_WAVESHARE7) || defined(VMFD_BOARD_WAVESHARE43)
#include "board_waveshare7.h"
#elif defined(VMFD_BOARD_SUNTON50) || defined(VMFD_BOARD_SUNTON70)
#include "board_sunton_rgb.h"
#elif defined(VMFD_BOARD_GUITION43)
#include "board_guition43.h"
#elif defined(VMFD_BOARD_CYD28)
#include "board_cyd28.h"
#elif defined(VMFD_BOARD_ROUND21)
#include "board_round21.h"
#elif defined(VMFD_BOARD_T4S3) || defined(VMFD_BOARD_WSAMOLED241)
#include "board_amoled241.h"
#elif defined(VMFD_BOARD_CYD40)
#include "board_cyd40.h"
#elif defined(VMFD_BOARD_CROW35)
#include "board_crow35.h"
#elif defined(VMFD_BOARD_CROW70) || defined(VMFD_BOARD_CROW50)
#include "board_crowadv_rgb.h"
#else
#error "Pick a board: build one of the PlatformIO environments (see platformio.ini)."
#endif

#include "vmfd_core.h"

#if defined(BOARD_AUDIO_I2S) || defined(BOARD_AUDIO_DAC)
#include <driver/i2s.h>
#endif

static LGFX lcd;
static Preferences prefs;

// The display and its draw buffers (a Wi-Fi update swaps them for one small buffer for a while).
static lv_display_t *s_disp;
static void *s_buf1, *s_buf2;
static size_t s_buf_bytes;
// Strips handed to the flush task and not yet copied. Changed from both cores, so atomic: a plain
// counter lost updates, and the screen buffers were then freed (for Wi-Fi) while still being copied
// (memory overwritten, the serial driver crashed) or the wait for it never ended (frozen panel).
#include <atomic>
static std::atomic<int> s_flush_pending{0};

// ---- Hooks for the core ---------------------------------------------------------------------------

#if defined(VMFD_BOARD_WAVESHARE7)
// The Waveshare 7" has two USB-C ports: the ESP32-S3's own (USB) and a CH343 on its UART0 (the
// one marked UART, with the board's switch on UART 1). The panel listens on both and answers on
// the one the bridge last spoke on.
static bool s_uart_link;
#endif

extern "C" void vmfd_port_write(const uint8_t *data, size_t len) {
#if defined(VMFD_BOARD_WAVESHARE7)
    if (s_uart_link) { Serial0.write(data, len); return; }
#endif
    Serial.write(data, len);
}

extern "C" uint32_t vmfd_millis(void) { return millis(); }

extern "C" vmfd_layout_t vmfd_role_layout(uint8_t role, vmfd_layout_t board);
static bool s_native_portrait, s_turned;
#if !ARDUINO_USB_CDC_ON_BOOT
static void rx_begin(void);
#endif
extern "C" bool vmfd_board_native_portrait(void) { return s_native_portrait; }
extern "C" bool vmfd_board_turned(void) { return s_turned; }
extern "C" void vmfd_board_restart(void) {
    delay(300);   // the settings are written
    ESP.restart();
}

extern "C" bool vmfd_board_load_settings(vmfd_settings_t *s) {
    return prefs.getBytes("settings", s, sizeof *s) == sizeof *s;
}

extern "C" void vmfd_board_save_settings(const vmfd_settings_t *s) {
    prefs.putBytes("settings", s, sizeof *s);
}

extern "C" void vmfd_board_set_brightness(uint8_t pct) {
    board_set_brightness(lcd, pct < 10 ? 10 : pct);
}

// ---- Sound -------------------------------------------------------------------------------------------
// The core's synthesizer renders 16 kHz samples; a task on the other core streams them to the
// speaker (I2S amplifier or DAC), or, on boards without one, keeps the synth running so a buzzer or
// vibration motor on the spare pin can follow it.

static vmfd_settings_t *s_settings_view;  // the core's settings, for the spare pin's mode

extern "C" bool vmfd_board_has_speaker(void) {
#if defined(BOARD_AUDIO_I2S) || defined(BOARD_AUDIO_DAC)
    return true;
#elif defined(BOARD_AUX_PIN)
    return true;  // a buzzer, once the spare pin drives one
#else
    return false;
#endif
}

extern "C" const char *vmfd_board_id(void) { return VMFD_BOARD_ID; }

extern "C" const char *vmfd_board_aux_pin_name(void) {
#ifdef BOARD_AUX_PIN
    return BOARD_AUX_NAME;
#else
    return NULL;
#endif
}

static volatile uint32_t s_audio_last_busy;

static void audio_task(void *arg) {
    (void)arg;
    static int16_t mono[256];
#if defined(BOARD_AUDIO_I2S) || defined(BOARD_AUDIO_DAC)
    static uint16_t frames[512];
    bool amp_on = false;
#endif
    for (;;) {
        vmfd_audio_render(mono, 256);
        bool busy = vmfd_audio_busy();
        if (busy) s_audio_last_busy = millis();
#if defined(BOARD_AUDIO_I2S) || defined(BOARD_AUDIO_DAC)
        // The amplifier is on only while there is something to hear (no hiss in between).
        bool want = millis() - s_audio_last_busy < 300;
        if (want != amp_on) {
#ifdef BOARD_AMP_EN
            digitalWrite(BOARD_AMP_EN, want ? BOARD_AMP_EN_ON : !BOARD_AMP_EN_ON);
#endif
            amp_on = want;
        }
        for (int i = 0; i < 256; i++) {
#ifdef BOARD_AUDIO_DAC
            uint16_t u = (uint16_t)((int32_t)mono[i] + 32768);   // the DAC takes unsigned samples
#else
            uint16_t u = (uint16_t)mono[i];
#endif
            frames[2 * i] = u;
            frames[2 * i + 1] = u;
        }
        size_t written;
        i2s_write(I2S_NUM_0, frames, sizeof frames, &written, portMAX_DELAY);
#else
        vTaskDelay(pdMS_TO_TICKS(16));   // 256 samples at 16 kHz
#endif
    }
}

static void audio_begin(void) {
#if defined(BOARD_AUDIO_I2S) || defined(BOARD_AUDIO_DAC)
#ifdef BOARD_AMP_EN
    pinMode(BOARD_AMP_EN, OUTPUT);
    digitalWrite(BOARD_AMP_EN, !BOARD_AMP_EN_ON);
#endif
    i2s_config_t cfg = {};
#ifdef BOARD_AUDIO_DAC
    cfg.mode = (i2s_mode_t)(I2S_MODE_MASTER | I2S_MODE_TX | I2S_MODE_DAC_BUILT_IN);
    cfg.communication_format = I2S_COMM_FORMAT_STAND_MSB;
#else
    cfg.mode = (i2s_mode_t)(I2S_MODE_MASTER | I2S_MODE_TX);
    cfg.communication_format = I2S_COMM_FORMAT_STAND_I2S;
#endif
    cfg.sample_rate = VMFD_AUDIO_RATE;
    cfg.bits_per_sample = I2S_BITS_PER_SAMPLE_16BIT;
    cfg.channel_format = I2S_CHANNEL_FMT_RIGHT_LEFT;
    cfg.intr_alloc_flags = 0;
    cfg.dma_buf_count = 4;
    cfg.dma_buf_len = 256;
    cfg.use_apll = false;
    cfg.tx_desc_auto_clear = true;
    if (i2s_driver_install(I2S_NUM_0, &cfg, 0, NULL) != ESP_OK) return;
#ifdef BOARD_AUDIO_DAC
    i2s_set_pin(I2S_NUM_0, NULL);
    i2s_set_dac_mode(I2S_DAC_CHANNEL_LEFT_EN);   // GPIO26
#else
    i2s_pin_config_t pins = {};
    pins.mck_io_num = I2S_PIN_NO_CHANGE;
    pins.bck_io_num = BOARD_I2S_BCLK;
    pins.ws_io_num = BOARD_I2S_WS;
    pins.data_out_num = BOARD_I2S_DOUT;
    pins.data_in_num = I2S_PIN_NO_CHANGE;
    i2s_set_pin(I2S_NUM_0, &pins);
#endif
#endif
    xTaskCreatePinnedToCore(audio_task, "audio", 4096, NULL, 2, NULL, 0);
}

// The spare pin follows the settings: a buzzer plays the loudest note, a motor runs on hits.
static void aux_tick(void) {
#ifdef BOARD_AUX_PIN
    static uint8_t mode = 255;
    static uint16_t tone_now = 0;
    static bool motor = false;
    uint8_t want = s_settings_view ? s_settings_view->aux_pin : 0;
    if (want != mode) {
        if (mode == 1) ledcDetachPin(BOARD_AUX_PIN);
        mode = want;
        tone_now = 0;
        motor = false;
        if (mode == 1) { ledcSetup(0, 2000, 10); ledcAttachPin(BOARD_AUX_PIN, 0); ledcWrite(0, 0); }
        else { pinMode(BOARD_AUX_PIN, OUTPUT); digitalWrite(BOARD_AUX_PIN, LOW); }
    }
    if (mode == 1) {
        uint16_t t = vmfd_audio_tone();
        if (t != tone_now) {
            if (t) { ledcWriteTone(0, t); ledcWrite(0, 512); }
            else ledcWrite(0, 0);
            tone_now = t;
        }
    } else if (mode == 2) {
        bool m = vmfd_audio_haptic();
        if (m != motor) { digitalWrite(BOARD_AUX_PIN, m ? HIGH : LOW); motor = m; }
    }
#endif
}

// ---- LVGL glue --------------------------------------------------------------------------------------

static uint32_t tick_cb(void) { return millis(); }

// LVGL draws RGB565; the panels take it byte-swapped. Swapping in internal RAM (one tight loop)
// and handing LovyanGFX its native format lets it copy rows with memcpy instead of converting
// every pixel.
static inline void push_strip(const lv_area_t *a, uint8_t *px) {
    uint32_t w = lv_area_get_width(a), h = lv_area_get_height(a);
    vmfd_heap_probe("before copying a strip to the screen");
    lv_draw_sw_rgb565_swap(px, w * h);
    lcd.pushImage(a->x1, a->y1, w, h, (lgfx::swap565_t *)px);
    static char tag[48];
    snprintf(tag, sizeof tag, "copying strip %d,%d %ux%u", (int)a->x1, (int)a->y1, (unsigned)w, (unsigned)h);
    vmfd_heap_probe(tag);
}

#if defined(BOARD_RGB_FREQ) && !defined(BOARD_SYNC_FLUSH)
// RGB panels: the copy into the PSRAM frame buffer runs on the other core while LVGL draws the
// next strip into its second buffer.
struct flush_job_t {
    lv_display_t *disp;
    lv_area_t area;
    uint8_t *px;
};
static QueueHandle_t s_flush_q;

static void flush_task(void *arg) {
    (void)arg;
    flush_job_t j;
    for (;;) {
        if (xQueueReceive(s_flush_q, &j, portMAX_DELAY) != pdTRUE) continue;
        push_strip(&j.area, j.px);
        lv_display_flush_ready(j.disp);
        s_flush_pending--;
    }
}

static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    flush_job_t j = {disp, *a, px};
    s_flush_pending++;
    xQueueSend(s_flush_q, &j, portMAX_DELAY);
}
#else
static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    push_strip(a, px);
    lv_display_flush_ready(disp);
}
#endif

#ifdef BOARD_EVEN_AREAS
// Some panels (RM690B0) take only windows that start on an even pixel and are an even size.
static void even_areas_cb(lv_event_t *e) {
    lv_area_t *a = (lv_area_t *)lv_event_get_param(e);
    a->x1 &= ~1;
    a->y1 &= ~1;
    a->x2 |= 1;
    a->y2 |= 1;
}
#endif

static void touch_cb(lv_indev_t *indev, lv_indev_data_t *data) {
    (void)indev;
    uint16_t x, y;
    if (lcd.getTouch(&x, &y)) {
        data->point.x = x;
        data->point.y = y;
        data->state = LV_INDEV_STATE_PRESSED;
    } else {
        data->state = LV_INDEV_STATE_RELEASED;
    }
}

#if BOARD_TOUCH_NEEDS_CAL
// Resistive touch: calibrate once with four corner targets, then remember it.
// Hold the screen while powering on to calibrate again.
static void touch_calibration(void) {
    uint16_t cal[8];
    bool have = prefs.getBytes("touchcal", cal, sizeof cal) == sizeof cal;
    uint16_t x, y;
    bool force = lcd.getTouch(&x, &y);
    if (have && !force) {
        lcd.setTouchCalibrate(cal);
        return;
    }
    lcd.fillScreen(TFT_BLACK);
    lcd.setTextColor(TFT_WHITE, TFT_BLACK);
    lcd.setTextDatum(textdatum_t::middle_center);
    lcd.drawString("Touch the arrow tips", lcd.width() / 2, lcd.height() / 2);
    lcd.calibrateTouch(cal, TFT_YELLOW, TFT_BLACK, 20);
    prefs.putBytes("touchcal", cal, sizeof cal);
    lcd.fillScreen(TFT_BLACK);
}
#endif

// ---- Wi-Fi updates (boards with two app slots) -----------------------------------------------------
// The panel joins the network only to scan, check or update. It reads the newest version from the
// redirect GitHub gives for "latest release", downloads StarScreen-<board>-ota.bin from it over
// HTTPS (checked against the certificate bundle), writes it into the other app slot and restarts.
#ifdef BOARD_WIFI_OTA
#include <WiFi.h>
#include "esp_http_client.h"
#include "esp_https_ota.h"
// The IDF certificate bundle (built into the core). Arduino's WiFiClientSecure has a header of the
// same name that hides the IDF one, so declare the function here.
extern "C" esp_err_t esp_crt_bundle_attach(void *conf);

#define REPO_URL "https://github.com/jade-on-mesh/StarScreen"
#include "esp_ota_ops.h"

// LVGL runs in Arduino's loop task. Its default 8 KB was too little for the star map's globe and
// labels (a stack overflow on the 7" CrowPanel in 0.3.19): 16 KB, from internal RAM.
SET_LOOP_TASK_STACK_SIZE(16 * 1024);

// A Wi-Fi update starts on probation: Arduino would accept it before setup() even runs, so it is
// accepted here instead, after 15 s of running. If it crashes or hangs before then, the bootloader
// goes back to the firmware that was there before.
extern "C" bool verifyRollbackLater() { return true; }
static void accept_after_boot() {
    static bool done = false;
    if (done || millis() < 15000) return;
    done = true;
    esp_ota_img_states_t st;
    if (esp_ota_get_state_partition(esp_ota_get_running_partition(), &st) == ESP_OK && st == ESP_OTA_IMG_PENDING_VERIFY)
        esp_ota_mark_app_valid_cancel_rollback();
}

static char s_wifi_ssid[33], s_wifi_pass[64];
static SemaphoreHandle_t s_wifi_lock;
static int s_wifi_state, s_wifi_pct;
static char s_wifi_msg[96], s_wifi_latest[24];
static volatile int s_wifi_req;                 // 1 check, 2 install, 3 scan
static char s_scan[16][33];
static volatile int s_scan_n;                   // -1 scanning
static volatile int s_mem_req, s_mem_done;      // 1 shrink the screen buffers, 2 restore them
static char s_location[256];

static void wifi_set(int state, int pct, const char *fmt, ...) {
    char m[96];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(m, sizeof m, fmt, ap);
    va_end(ap);
    xSemaphoreTake(s_wifi_lock, portMAX_DELAY);
    s_wifi_state = state;
    s_wifi_pct = pct;
    snprintf(s_wifi_msg, sizeof s_wifi_msg, "%s", m);
    xSemaphoreGive(s_wifi_lock);
}

// Runs on the UI thread: TLS needs internal RAM, which the screen's two big buffers mostly fill.
static void mem_service(void) {
    int req = s_mem_req;
    if (!req) return;
    lv_refr_now(s_disp);
    for (int i = 0; s_flush_pending.load() > 0 && i < 2000; i++) delay(1);
    if (s_flush_pending.load() > 0) return;   // still copying: try again on the next loop
    int w = lcd.width();
    if (req == 1 && s_buf2) {
        size_t small = (size_t)w * 16 * 2;
        void *b = heap_caps_malloc(small, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL);
        if (b) {
            lv_display_set_buffers(s_disp, b, NULL, small, LV_DISPLAY_RENDER_MODE_PARTIAL);
            heap_caps_free(s_buf1);
            heap_caps_free(s_buf2);
            s_buf1 = b;
            s_buf2 = NULL;
        }
    } else if (req == 2 && !s_buf2) {
        void *b1 = heap_caps_malloc(s_buf_bytes, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL);
        void *b2 = heap_caps_malloc(s_buf_bytes, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL);
        if (b1 && b2) {
            lv_display_set_buffers(s_disp, b1, b2, s_buf_bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
            heap_caps_free(s_buf1);
            s_buf1 = b1;
            s_buf2 = b2;
        } else {
            heap_caps_free(b1);
            heap_caps_free(b2);
        }
    }
    s_mem_req = 0;
    s_mem_done = req;
}

static bool mem(int op) {
    s_mem_done = 0;
    s_mem_req = op;
    for (int i = 0; i < 300 && s_mem_done != op; i++) vTaskDelay(pdMS_TO_TICKS(10));
    return s_mem_done == op;
}

static bool newer(const char *a, const char *b) {
    int x[3] = {0}, y[3] = {0};
    sscanf(a, "%d.%d.%d", &x[0], &x[1], &x[2]);
    sscanf(b, "%d.%d.%d", &y[0], &y[1], &y[2]);
    for (int i = 0; i < 3; i++) if (x[i] != y[i]) return x[i] > y[i];
    return false;
}

static esp_err_t http_evt(esp_http_client_event_t *e) {
    if (e->event_id == HTTP_EVENT_ON_HEADER && e->header_key && !strcasecmp(e->header_key, "Location"))
        snprintf(s_location, sizeof s_location, "%s", e->header_value);
    return ESP_OK;
}

static bool latest_version(char *out, size_t n) {
    s_location[0] = 0;
    esp_http_client_config_t c = {};
    c.url = REPO_URL "/releases/latest";
    c.method = HTTP_METHOD_HEAD;
    c.crt_bundle_attach = esp_crt_bundle_attach;
    c.disable_auto_redirect = true;
    c.event_handler = http_evt;
    c.timeout_ms = 15000;
    c.buffer_size = 2048;
    c.buffer_size_tx = 1024;
    esp_http_client_handle_t h = esp_http_client_init(&c);
    if (!h) return false;
    esp_err_t r = esp_http_client_perform(h);
    int st = esp_http_client_get_status_code(h);
    esp_http_client_cleanup(h);
    const char *t = strstr(s_location, "/tag/v");
    if (r != ESP_OK || (st != 301 && st != 302) || !t) return false;
    snprintf(out, n, "%s", t + 6);
    out[strcspn(out, "?#/")] = 0;
    return *out != 0;
}

static bool join(void) {
    wifi_set(1, 0, "Joining %s", s_wifi_ssid);
    WiFi.persistent(false);
    WiFi.mode(WIFI_STA);
    WiFi.begin(s_wifi_ssid, s_wifi_pass);
    for (int i = 0; i < 200 && WiFi.status() != WL_CONNECTED; i++) vTaskDelay(pdMS_TO_TICKS(100));
    if (WiFi.status() == WL_CONNECTED) return true;
    wifi_set(6, 0, "Can't join %s: check the password, or that it's in range", s_wifi_ssid);
    return false;
}

static void wifi_off(void) {
    WiFi.disconnect(true);
    WiFi.mode(WIFI_OFF);
}

static void install(const char *version) {
    char url[200];
    snprintf(url, sizeof url, REPO_URL "/releases/download/v%s/StarScreen-%s-ota.bin", version, VMFD_BOARD_ID);
    wifi_set(4, 0, "Downloading %s", version);
    esp_http_client_config_t c = {};
    c.url = url;
    c.crt_bundle_attach = esp_crt_bundle_attach;
    c.timeout_ms = 20000;
    c.buffer_size = 4096;
    c.buffer_size_tx = 2048;   // GitHub's download redirect is a long URL
    c.keep_alive_enable = true;
    esp_https_ota_config_t oc = {};
    oc.http_config = &c;
    esp_https_ota_handle_t oh = NULL;
    esp_err_t r = esp_https_ota_begin(&oc, &oh);
    if (r != ESP_OK) {
        wifi_set(6, 0, "Download failed (%s)", esp_err_to_name(r));
        return;
    }
    int total = esp_https_ota_get_image_size(oh);
    while ((r = esp_https_ota_perform(oh)) == ESP_ERR_HTTPS_OTA_IN_PROGRESS) {
        int got = esp_https_ota_get_image_len_read(oh);
        int pct = total > 0 ? got * 100 / total : 0;
        wifi_set(4, pct, "Downloading %s: %d%%", version, pct);
    }
    if (r == ESP_OK && esp_https_ota_is_complete_data_received(oh)) {
        r = esp_https_ota_finish(oh);
        if (r == ESP_OK) {
            wifi_set(5, 100, "Installed %s: restarting", version);
            vTaskDelay(pdMS_TO_TICKS(1500));
            esp_restart();
        }
        wifi_set(6, 0, "The download didn't check out (%s)", esp_err_to_name(r));
    } else {
        esp_https_ota_abort(oh);
        wifi_set(6, 0, "Download failed (%s)", esp_err_to_name(r));
    }
}

static void wifi_task(void *arg) {
    (void)arg;
    for (;;) {
        int req = s_wifi_req;
        if (!req) { vTaskDelay(pdMS_TO_TICKS(100)); continue; }
        s_wifi_req = 0;
        mem(1);
        if (req == 3) {
            WiFi.mode(WIFI_STA);
            WiFi.disconnect();
            int n = WiFi.scanNetworks();
            int k = 0;
            // Strongest first, each name once.
            for (int pass = 0; pass < n && k < 16; pass++) {
                int best = -1;
                for (int i = 0; i < n; i++) {
                    String id = WiFi.SSID(i);
                    if (id.length() == 0) continue;
                    bool seen = false;
                    for (int j = 0; j < k; j++) if (id == s_scan[j]) seen = true;
                    if (seen) continue;
                    if (best < 0 || WiFi.RSSI(i) > WiFi.RSSI(best)) best = i;
                }
                if (best < 0) break;
                snprintf(s_scan[k++], 33, "%s", WiFi.SSID(best).c_str());
            }
            WiFi.scanDelete();
            wifi_off();
            s_scan_n = k;
        } else if (join()) {
            wifi_set(1, 0, "Checking GitHub");
            char v[24];
            if (!latest_version(v, sizeof v)) {
                wifi_set(6, 0, "Couldn't reach GitHub from %s", s_wifi_ssid);
            } else {
                xSemaphoreTake(s_wifi_lock, portMAX_DELAY);
                snprintf(s_wifi_latest, sizeof s_wifi_latest, "%s", v);
                xSemaphoreGive(s_wifi_lock);
                if (!newer(v, VMFD_FW_VERSION)) wifi_set(2, 0, "Up to date (%s)", VMFD_FW_VERSION);
                else if (req == 1) wifi_set(3, 0, "%s is available over Wi-Fi", v);
                else install(v);
            }
            wifi_off();
        }
        mem(2);
    }
}

extern "C" bool vmfd_board_wifi_supported(void) { return true; }
extern "C" const char *vmfd_board_wifi_ssid(void) { return s_wifi_ssid; }
extern "C" void vmfd_board_wifi_save(const char *ssid, const char *pass) {
    snprintf(s_wifi_ssid, sizeof s_wifi_ssid, "%s", ssid ? ssid : "");
    snprintf(s_wifi_pass, sizeof s_wifi_pass, "%s", pass ? pass : "");
    prefs.putString("wifi_ssid", s_wifi_ssid);
    prefs.putString("wifi_pass", s_wifi_pass);
    wifi_set(0, 0, "");
}
extern "C" void vmfd_board_wifi_scan(void) {
    s_scan_n = -1;
    s_wifi_req = 3;
}
extern "C" int vmfd_board_wifi_scan_result(char (*names)[33], int max) {
    int n = s_scan_n;
    if (n < 0) return -1;
    for (int i = 0; i < n && i < max; i++) memcpy(names[i], s_scan[i], 33);
    return n < max ? n : max;
}
extern "C" void vmfd_board_wifi_update(int op) {
    int st = s_wifi_state;
    if (st == 1 || st == 4 || st == 5 || s_wifi_req) return;  // already at it
    s_wifi_req = op;
    wifi_set(1, 0, "Starting Wi-Fi");
}
extern "C" int vmfd_board_wifi_status(char *msg, size_t n, int *pct, char *latest, size_t ln) {
    xSemaphoreTake(s_wifi_lock, portMAX_DELAY);
    int st = s_wifi_state;
    if (n) snprintf(msg, n, "%s", s_wifi_msg);
    if (ln) snprintf(latest, ln, "%s", s_wifi_latest);
    *pct = s_wifi_pct;
    xSemaphoreGive(s_wifi_lock);
    return st;
}

static void wifi_begin(void) {
    s_wifi_lock = xSemaphoreCreateMutex();
    snprintf(s_wifi_ssid, sizeof s_wifi_ssid, "%s", prefs.getString("wifi_ssid", "").c_str());
    snprintf(s_wifi_pass, sizeof s_wifi_pass, "%s", prefs.getString("wifi_pass", "").c_str());
    xTaskCreatePinnedToCore(wifi_task, "wifi", 10240, NULL, 1, NULL, 0);
}
#endif

void setup() {
    // What arrives while a heavy page draws (a ship's hologram, a planet) must fit until the loop
    // reads it again: 4 KB overflowed on the big panels, and parts of models were lost.
#if defined(CONFIG_IDF_TARGET_ESP32S3) || defined(CONFIG_IDF_TARGET_ESP32P4)
    Serial.setRxBufferSize(16384);
#else
    Serial.setRxBufferSize(4096);
#endif
#if ARDUINO_USB_CDC_ON_BOOT
    Serial.begin(921600);
#else
    // A UART board (through a CH340 and the like, with no flow control): the chip's receive FIFO
    // holds 128 bytes and the core empties it once 112 have come, which leaves 16 bytes, under
    // 0.2 ms at this speed, before bytes are lost. The 7" CrowPanel, busy feeding its screen, was
    // late often enough to fail a check every few hundred messages. Empty it at 32: about 1 ms.
    Serial.begin(921600, SERIAL_8N1, -1, -1, false, 20000UL, 32);
#endif
#if ARDUINO_USB_CDC_ON_BOOT
    Serial.setTxTimeoutMs(0);  // never block the UI when no PC is listening
#endif
#if defined(VMFD_BOARD_WAVESHARE7)
    Serial0.setRxBufferSize(16384);
    Serial0.begin(921600);
#endif
    prefs.begin("vmfd", false);

    board_pre_init();
    lcd.init();
    lcd.setRotation(0);
    // An upright board picked as a main panel runs sideways (its pages are made for landscape).
    s_native_portrait = lcd.height() > lcd.width();
    {
        // Turned a quarter for the Screen setting (landscape / portrait), or on auto for the role.
        vmfd_settings_t st;
        if (vmfd_board_load_settings(&st) && vmfd_wants_turn(&st, VMFD_LAYOUT, s_native_portrait, lcd.width() == lcd.height())) {
            lcd.setRotation(1);
            s_turned = true;
        }
    }
    lcd.fillScreen(TFT_BLACK);
    board_set_brightness(lcd, 80);
#if BOARD_TOUCH_NEEDS_CAL
    touch_calibration();
#endif

    lv_init();
    lv_tick_set_cb(tick_cb);
    int w = lcd.width(), h = lcd.height();
    lv_display_t *disp = lv_display_create(w, h);
    size_t buf_bytes = (size_t)w * BOARD_DRAW_LINES * sizeof(uint16_t);
    // Draw buffers in internal DMA-capable RAM; the RGB panel's frame buffer lives in PSRAM.
    void *buf1 = heap_caps_malloc(buf_bytes, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL);
    void *buf2 = heap_caps_malloc(buf_bytes, MALLOC_CAP_DMA | MALLOC_CAP_INTERNAL);
    lv_display_set_buffers(disp, buf1, buf2, buf_bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
    s_disp = disp;
    s_buf1 = buf1;
    s_buf2 = buf2;
    s_buf_bytes = buf_bytes;
    lv_display_set_flush_cb(disp, flush_cb);
#ifdef BOARD_EVEN_AREAS
    lv_display_add_event_cb(disp, even_areas_cb, LV_EVENT_INVALIDATE_AREA, NULL);
#endif
#if defined(BOARD_RGB_FREQ) && !defined(BOARD_SYNC_FLUSH)
    s_flush_q = xQueueCreate(2, sizeof(flush_job_t));
    xTaskCreatePinnedToCore(flush_task, "flush", 3072, NULL, 3, NULL, 0);
#endif
    lv_indev_t *indev = lv_indev_create();
    lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(indev, touch_cb);

    vmfd_core_init(VMFD_LAYOUT, w, h, VMFD_PANEL_NAME);
    s_settings_view = vmfd_core_settings();
#if !ARDUINO_USB_CDC_ON_BOOT
    rx_begin();
#endif
    audio_begin();
#ifdef BOARD_WIFI_OTA
    wifi_begin();
#endif
}

#if !ARDUINO_USB_CDC_ON_BOOT
// A serial chip (CH340 and the like) can't make the PC wait: while the screen takes a while to
// draw, its bytes overflow and models arrive with pieces missing (asked for again and again on
// the CrowPanel 7"). So the other core drains the serial port the whole time into a large buffer
// (in PSRAM when there is some), and the loop takes from that. One writer, one reader.
static uint8_t *s_rx_ring;
static size_t s_rx_cap;
static volatile size_t s_rx_head, s_rx_tail;   // written by the reader task / by the loop

static void rx_task(void *) {
    uint8_t b[512];
    for (;;) {
        int n = Serial.available();
        if (n <= 0) { vTaskDelay(1); continue; }
        if (n > (int)sizeof b) n = sizeof b;
        n = Serial.readBytes(b, n);
        size_t h = s_rx_head, t = s_rx_tail;
        size_t room = (t + s_rx_cap - h - 1) % s_rx_cap;
        if ((size_t)n > room) n = (int)room;   // full: drop (the panel asks for a model again)
        size_t first = s_rx_cap - h < (size_t)n ? s_rx_cap - h : (size_t)n;
        memcpy(s_rx_ring + h, b, first);
        if ((size_t)n > first) memcpy(s_rx_ring, b + first, (size_t)n - first);
        __sync_synchronize();
        s_rx_head = (h + (size_t)n) % s_rx_cap;
    }
}

static void rx_begin(void) {
    // Big enough to ride out a slow frame (32 KB filled up while the 7" CrowPanel drew its star
    // map, and the bytes dropped then failed their checks): 256 KB of PSRAM. A few tens of KB a
    // second is nothing beside what the screen reads from it.
    s_rx_cap = psramFound() ? 256 * 1024 : 16 * 1024;
    s_rx_ring = (uint8_t *)(psramFound() ? heap_caps_malloc(s_rx_cap, MALLOC_CAP_SPIRAM) : malloc(s_rx_cap));
    if (!s_rx_ring) { s_rx_cap = 0; return; }
    xTaskCreatePinnedToCore(rx_task, "serial rx", 3072, NULL, 4, NULL, 0);
}
#endif

void loop() {
    uint8_t buf[256];
    int n;
#if !ARDUINO_USB_CDC_ON_BOOT
    if (s_rx_cap) {
        for (;;) {
            size_t t = s_rx_tail, h = s_rx_head;
            if (t == h) break;
            size_t k = 0;
            while (t != h && k < sizeof buf) { buf[k++] = s_rx_ring[t]; t = (t + 1) % s_rx_cap; }
            __sync_synchronize();
            s_rx_tail = t;
            vmfd_core_rx(buf, k);
        }
    } else
#endif
    while ((n = Serial.available()) > 0) {
        if (n > (int)sizeof buf) n = sizeof buf;
        n = Serial.readBytes(buf, n);
#if defined(VMFD_BOARD_WAVESHARE7)
        s_uart_link = false;
#endif
        vmfd_core_rx(buf, (size_t)n);
    }
#if defined(VMFD_BOARD_WAVESHARE7)
    while ((n = Serial0.available()) > 0) {
        if (n > (int)sizeof buf) n = sizeof buf;
        n = Serial0.readBytes(buf, n);
        s_uart_link = true;
        vmfd_core_rx(buf, (size_t)n);
    }
#endif
    vmfd_heap_probe("loop");
    vmfd_core_tick();
    vmfd_heap_probe("after messages and UI updates");
    lv_timer_handler();
    vmfd_heap_probe("after drawing the screen");
    aux_tick();
#ifdef BOARD_WIFI_OTA
    mem_service();
    accept_after_boot();
#endif
    delay(1);
}
#endif  // VMFD_TICKER
