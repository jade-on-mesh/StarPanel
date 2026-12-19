// StarPanel panel firmware entry point: board drivers + LVGL + the StarPanel core.
// Unofficial and independent; not endorsed or supported by Cloud Imperium Games.
#include <Arduino.h>
#include <Preferences.h>
#include <lvgl.h>

#if defined(VMFD_BOARD_WAVESHARE7)
#include "board_waveshare7.h"
#elif defined(VMFD_BOARD_CYD40)
#include "board_cyd40.h"
#elif defined(VMFD_BOARD_CROW35)
#include "board_crow35.h"
#elif defined(VMFD_BOARD_CROW70) || defined(VMFD_BOARD_CROW50)
#include "board_crowadv_rgb.h"
#else
#error "Pick a board: build one of the PlatformIO environments (waveshare7, crow70, crow50, cyd40, crow35)."
#endif

#include "vmfd_core.h"

#if defined(BOARD_AUDIO_I2S) || defined(BOARD_AUDIO_DAC)
#include <driver/i2s.h>
#endif

static LGFX lcd;
static Preferences prefs;

// ---- Hooks for the core ---------------------------------------------------------------------------

extern "C" void vmfd_port_write(const uint8_t *data, size_t len) {
    Serial.write(data, len);
}

extern "C" uint32_t vmfd_millis(void) { return millis(); }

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
            digitalWrite(BOARD_AMP_EN, want ? BOARD_AMP_EN_ON : !BOARD_AMP_EN_ON);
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
    pinMode(BOARD_AMP_EN, OUTPUT);
    digitalWrite(BOARD_AMP_EN, !BOARD_AMP_EN_ON);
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
    lv_draw_sw_rgb565_swap(px, w * h);
    lcd.pushImage(a->x1, a->y1, w, h, (lgfx::swap565_t *)px);
}

#ifdef BOARD_RGB_FREQ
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
    }
}

static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    flush_job_t j = {disp, *a, px};
    xQueueSend(s_flush_q, &j, portMAX_DELAY);
}
#else
static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    push_strip(a, px);
    lv_display_flush_ready(disp);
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

void setup() {
    Serial.setRxBufferSize(4096);
    Serial.begin(921600);
#if ARDUINO_USB_CDC_ON_BOOT
    Serial.setTxTimeoutMs(0);  // never block the UI when no PC is listening
#endif
    prefs.begin("vmfd", false);

    board_pre_init();
    lcd.init();
    lcd.setRotation(0);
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
    lv_display_set_flush_cb(disp, flush_cb);
#ifdef BOARD_RGB_FREQ
    s_flush_q = xQueueCreate(2, sizeof(flush_job_t));
    xTaskCreatePinnedToCore(flush_task, "flush", 3072, NULL, 3, NULL, 0);
#endif
    lv_indev_t *indev = lv_indev_create();
    lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(indev, touch_cb);

    vmfd_core_init(VMFD_LAYOUT, w, h, VMFD_PANEL_NAME);
    s_settings_view = vmfd_core_settings();
    audio_begin();
}

void loop() {
    uint8_t buf[256];
    int n;
    while ((n = Serial.available()) > 0) {
        if (n > (int)sizeof buf) n = sizeof buf;
        n = Serial.readBytes(buf, n);
        vmfd_core_rx(buf, (size_t)n);
    }
    vmfd_core_tick();
    lv_timer_handler();
    aux_tick();
    delay(1);
}
