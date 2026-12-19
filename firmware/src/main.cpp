// VerseMFD panel firmware entry point: board drivers + LVGL + the VerseMFD core.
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
#else
#error "Pick a board: build one of the PlatformIO environments (waveshare7, cyd40, crow35)."
#endif

#include "vmfd_core.h"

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

// ---- LVGL glue --------------------------------------------------------------------------------------

static uint32_t tick_cb(void) { return millis(); }

static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    uint32_t w = lv_area_get_width(a), h = lv_area_get_height(a);
    lcd.pushImage(a->x1, a->y1, w, h, (lgfx::rgb565_t *)px);
    lv_display_flush_ready(disp);
}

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
    lv_indev_t *indev = lv_indev_create();
    lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(indev, touch_cb);

    vmfd_core_init(VMFD_LAYOUT, w, h, VMFD_PANEL_NAME);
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
    delay(2);
}
