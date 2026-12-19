// 2.41" AMOLED boards on an ESP32-S3: an RM690B0 panel (450x600, shown landscape as 600x450) on
// quad SPI, with no backlight (brightness is a display command).
//
//  - LILYGO T4-S3 2.41" (VMFD_BOARD_T4S3): panel power through GPIO9, reset on GPIO13, CST226SE
//    touch. Pins and init from LilyGo's LilyGo-AMOLED-Series library.
//  - Waveshare ESP32-S3-Touch-AMOLED-2.41 (VMFD_BOARD_WSAMOLED241): reset through a TCA9554 I/O
//    expander, FT5x06-family touch. Pins and init from Waveshare's examples.
//
// The panel goes through Arduino_GFX (LovyanGFX has no RM690B0 driver), behind the few
// LovyanGFX-style calls main.cpp makes; the touch chips are read directly over I2C.
// If touch comes out turned or mirrored on a board, build with -DVMFD_AMOLED_TOUCH_ALT.
#pragma once
#define LGFX_USE_V1
#include <LovyanGFX.hpp>
#include <Arduino_GFX_Library.h>
#include <Wire.h>

#define VMFD_LAYOUT VMFD_LAYOUT_MFD
#if defined(VMFD_BOARD_T4S3)
#define VMFD_PANEL_NAME "T4-S3 2.41in AMOLED MFD"
#define VMFD_BOARD_ID "t4s3"
#define A241_D0 14
#define A241_D1 10
#define A241_D2 16
#define A241_D3 12
#define A241_SCK 15
#define A241_CS 11
#define A241_RST 13
#define A241_SDA 6
#define A241_SCL 7
#define A241_TOUCH_ADDR 0x5A  // CST226SE
#define A241_TOUCH_RST 17
#else
#define VMFD_PANEL_NAME "Waveshare 2.41in AMOLED MFD"
#define VMFD_BOARD_ID "wsamoled241"
#define A241_D0 11
#define A241_D1 12
#define A241_D2 13
#define A241_D3 14
#define A241_SCK 10
#define A241_CS 9
#define A241_RST GFX_NOT_DEFINED  // on the TCA9554
#define A241_SDA 47
#define A241_SCL 48
#define A241_TOUCH_ADDR 0x38  // FT5x06 family
#define A241_TCA 0x20
#endif

#define A241_W 600
#define A241_H 450

static void a241_reg(uint8_t addr, uint8_t reg, uint8_t v) {
    Wire.beginTransmission(addr);
    Wire.write(reg);
    Wire.write(v);
    Wire.endTransmission();
}

static void board_pre_init(void) {
    Wire.begin(A241_SDA, A241_SCL, 400000);
#if defined(VMFD_BOARD_T4S3)
    pinMode(9, OUTPUT);  // the panel's power
    digitalWrite(9, HIGH);
    pinMode(A241_TOUCH_RST, OUTPUT);
    digitalWrite(A241_TOUCH_RST, LOW);
    delay(20);
    digitalWrite(A241_TOUCH_RST, HIGH);
    delay(50);
#else
    // TCA9554: EXIO0 resets the panel, EXIO1 the touch chip.
    a241_reg(A241_TCA, 3, 0xFC);  // EXIO0 and EXIO1 outputs
    a241_reg(A241_TCA, 1, 0x03);
    delay(100);
    a241_reg(A241_TCA, 1, 0x00);
    delay(100);
    a241_reg(A241_TCA, 1, 0x03);
    delay(200);
#endif
}

class LGFX {
    Arduino_DataBus *_bus = nullptr;
    Arduino_GFX *_gfx = nullptr;

public:
    bool init(void) {
        _bus = new Arduino_ESP32QSPI(A241_CS, A241_SCK, A241_D0, A241_D1, A241_D2, A241_D3);
        // 450x600 with a 16-pixel column offset; rotation 1 shows it landscape.
        _gfx = new Arduino_RM690B0(_bus, A241_RST, 1, 450, 600, 16, 0, 16, 0);
        bool ok = _gfx->begin();
#if defined(VMFD_BOARD_T4S3)
        // LilyGo's extra setting for this panel's power chip (SWIRE for the BV6804).
        _bus->beginWrite();
        _bus->writeC8D8(0xFE, 0x20);
        _bus->writeC8D8(0x5A, 0x51);
        _bus->writeC8D8(0x5B, 0x2E);
        _bus->writeC8D8(0xFE, 0x00);
        _bus->endWrite();
#endif
        return ok;
    }
    void setRotation(int r) { (void)r; }  // fixed landscape, set in init()
    int width(void) const { return A241_W; }
    int height(void) const { return A241_H; }
    void fillScreen(uint32_t c) { if (_gfx) _gfx->fillScreen((uint16_t)c); }
    void pushImage(int32_t x, int32_t y, int32_t w, int32_t h, const lgfx::swap565_t *px) {
        _gfx->draw16bitBeRGBBitmap((int16_t)x, (int16_t)y, (uint16_t *)px, (int16_t)w, (int16_t)h);
    }
    // AMOLED: brightness is the panel's own register.
    void setBrightness(uint8_t v) {
        if (!_bus) return;
        _bus->beginWrite();
        _bus->writeC8D8(0x51, v);
        _bus->endWrite();
    }
    bool getTouch(uint16_t *x, uint16_t *y) {
        int rx, ry;
        if (!read_touch(&rx, &ry)) return false;
        // The touch panel reports the glass upright (450 wide, 600 tall); turn it to landscape.
#ifdef VMFD_AMOLED_TOUCH_ALT
        int sx = 599 - ry, sy = rx;
#else
        int sx = ry, sy = 449 - rx;
#endif
        if (sx < 0 || sy < 0 || sx >= A241_W || sy >= A241_H) return false;
        *x = (uint16_t)sx;
        *y = (uint16_t)sy;
        return true;
    }

private:
    bool read_touch(int *x, int *y) {
#if defined(VMFD_BOARD_T4S3)
        // CST226SE: 28 bytes from register 0; byte 5 holds the number of touches.
        uint8_t b[28];
        Wire.beginTransmission(A241_TOUCH_ADDR);
        Wire.write(0x00);
        if (Wire.endTransmission(false) != 0) return false;
        if (Wire.requestFrom((int)A241_TOUCH_ADDR, 28) != 28) return false;
        for (int i = 0; i < 28; i++) b[i] = Wire.read();
        if (b[0] == 0xAB) return false;
        int n = b[5] & 0x7F;
        if (n == 0 || n > 5) {
            a241_reg(A241_TOUCH_ADDR, 0x00, 0xAB);  // acknowledge
            return false;
        }
        *x = (b[1] << 4) | (b[3] >> 4);
        *y = (b[2] << 4) | (b[3] & 0x0F);
        return true;
#else
        // FT5x06 family: touches at 0x02, first point from 0x03.
        uint8_t b[5];
        Wire.beginTransmission(A241_TOUCH_ADDR);
        Wire.write(0x02);
        if (Wire.endTransmission(false) != 0) return false;
        if (Wire.requestFrom((int)A241_TOUCH_ADDR, 5) != 5) return false;
        for (int i = 0; i < 5; i++) b[i] = Wire.read();
        int n = b[0] & 0x0F;
        if (n == 0 || n > 5) return false;
        *x = ((b[1] & 0x0F) << 8) | b[2];
        *y = ((b[3] & 0x0F) << 8) | b[4];
        return true;
#endif
    }
};

static void board_set_brightness(LGFX &lcd, uint8_t pct) {
    lcd.setBrightness((uint8_t)(pct * 255 / 100));
}

#define BOARD_TOUCH_NEEDS_CAL 0
#define BOARD_DRAW_LINES 30
#define BOARD_EVEN_AREAS 1  // the RM690B0 takes windows that start and end on even pixels
