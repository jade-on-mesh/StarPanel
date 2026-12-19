// Guition JC4827W543C (4.3", ESP32-S3 N4R8): 480x272 IPS panel driven by an NV3041A over quad
// SPI, GT911 touch, PWM backlight on GPIO1. About $12: the cheapest full-page MFD. Pins from the
// community board definition (github.com/rzeldent/platformio-espressif32-sunton).
//
// LovyanGFX has no NV3041A driver, so the screen goes through Arduino_GFX (moononournation), behind
// the few LovyanGFX-style calls main.cpp makes. Touch uses LovyanGFX's GT911 driver on its own.
// 4 MB of flash leaves no room for a second app slot: this board updates through the PC.
#pragma once
#define LGFX_USE_V1
#include <LovyanGFX.hpp>
#include <Arduino_GFX_Library.h>

#define VMFD_LAYOUT VMFD_LAYOUT_MFD
#define VMFD_PANEL_NAME "Guition 4.3in MFD"
#define VMFD_BOARD_ID "guition43"

#define G43_BL 1
#define G43_BL_CH 7

static void board_pre_init(void) {}

class LGFX {
    Arduino_DataBus *_bus = nullptr;
    Arduino_GFX *_gfx = nullptr;
    lgfx::Touch_GT911 _touch;
    bool _touch_ok = false;

public:
    LGFX(void) {
        auto cfg = _touch.config();
        cfg.x_min = 0;
        cfg.x_max = 479;
        cfg.y_min = 0;
        cfg.y_max = 271;
        cfg.pin_int = 3;
        cfg.pin_rst = 38;
        cfg.bus_shared = false;
        cfg.offset_rotation = 0;
        cfg.i2c_port = 0;
        cfg.pin_sda = 8;
        cfg.pin_scl = 4;
        cfg.freq = 400000;
        cfg.i2c_addr = 0x5D;
        _touch.config(cfg);
    }

    bool init(void) {
        // CS, SCK, D0..D3
        _bus = new Arduino_ESP32QSPI(45, 47, 21, 48, 40, 39);
        _gfx = new Arduino_NV3041A(_bus, GFX_NOT_DEFINED, 0, true /* IPS */);
        bool ok = _gfx->begin();
        ledcSetup(G43_BL_CH, 12000, 8);
        ledcAttachPin(G43_BL, G43_BL_CH);
        ledcWrite(G43_BL_CH, 200);
        _touch_ok = _touch.init();
        return ok;
    }
    void setRotation(int r) { if (_gfx) _gfx->setRotation(r); }
    int width(void) const { return 480; }
    int height(void) const { return 272; }
    void fillScreen(uint32_t c) { if (_gfx) _gfx->fillScreen((uint16_t)c); }
    // main.cpp hands over big-endian (byte-swapped) RGB565, as LovyanGFX takes it.
    void pushImage(int32_t x, int32_t y, int32_t w, int32_t h, const lgfx::swap565_t *px) {
        _gfx->draw16bitBeRGBBitmap((int16_t)x, (int16_t)y, (uint16_t *)px, (int16_t)w, (int16_t)h);
    }
    bool getTouch(uint16_t *x, uint16_t *y) {
        if (!_touch_ok) return false;
        lgfx::touch_point_t tp;
        if (_touch.getTouchRaw(&tp, 1) == 0) return false;
        if (tp.x < 0 || tp.y < 0 || tp.x >= 480 || tp.y >= 272) return false;
        *x = (uint16_t)tp.x;
        *y = (uint16_t)tp.y;
        return true;
    }
    void setBrightness(uint8_t v) { ledcWrite(G43_BL_CH, v); }
};

static void board_set_brightness(LGFX &lcd, uint8_t pct) {
    lcd.setBrightness((uint8_t)(pct * 255 / 100));
}

#define BOARD_TOUCH_NEEDS_CAL 0
#define BOARD_DRAW_LINES 34
