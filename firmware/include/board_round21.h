// Waveshare ESP32-S3-Touch-LCD-2.1 (and the 2.1B with the curved glass): a round 2.1" 480x480 IPS
// panel (ST7701S on a 16-bit RGB bus), CST820 touch, TCA9554 I/O expander. It runs the round
// instrument layout: one reading at a time, tap for the next.
//
// The ST7701S is set up over 3-wire SPI before the RGB bus starts. Its chip select is on the
// expander, so this file sends Waveshare's init sequence itself (bit-banged, as in Waveshare's
// example and CircuitPython's board definition), then hands LovyanGFX a plain RGB panel.
#pragma once
#ifndef BOARD_RGB_FREQ
#define BOARD_RGB_FREQ 12000000
#endif
#define LGFX_USE_V1
#include <LovyanGFX.hpp>
#include <lgfx/v1/platforms/esp32s3/Bus_RGB.hpp>
#include <lgfx/v1/platforms/esp32s3/Panel_RGB.hpp>

#define VMFD_LAYOUT VMFD_LAYOUT_GAUGE
#define VMFD_PANEL_NAME "Round 2.1in gauge"
#define VMFD_BOARD_ID "round21"

#define R21_SDA 15
#define R21_SCL 7
#define R21_TCA 0x20
#define R21_EXIO_LCD_RST (1 << 0)
#define R21_EXIO_TP_RST (1 << 1)
#define R21_EXIO_LCD_CS (1 << 2)
#define R21_EXIO_SD_CS (1 << 3)
#define R21_LCD_SDA 1
#define R21_LCD_SCK 2

static void r21_tca(uint8_t reg, uint8_t value) {
    uint8_t b[2] = {reg, value};
    lgfx::i2c::transactionWrite(0, R21_TCA, b, 2, 400000);
}

// 9-bit words: the data/command bit, then the byte, MSB first (CPOL = CPHA = 0).
static void r21_send(bool data, uint8_t v) {
    uint16_t bits = v | (data ? 0x100 : 0);
    for (int i = 0; i < 9; i++) {
        digitalWrite(R21_LCD_SCK, LOW);
        digitalWrite(R21_LCD_SDA, (bits & 0x100) ? HIGH : LOW);
        digitalWrite(R21_LCD_SCK, HIGH);
        bits <<= 1;
    }
    digitalWrite(R21_LCD_SCK, LOW);
}

#define R21_DELAY 0x80
static const uint8_t R21_INIT[] = {
    0xff, 5, 0x77, 0x01, 0x00, 0x00, 0x10,
    0xc0, 2, 0x3b, 0x00,
    0xc1, 2, 0x0b, 0x02,
    0xc2, 2, 0x07, 0x02,
    0xcc, 1, 0x10,
    0xcd, 1, 0x08,
    0xb0, 16, 0x00, 0x11, 0x16, 0x0e, 0x11, 0x06, 0x05, 0x09, 0x08, 0x21, 0x06, 0x13, 0x10, 0x29, 0x31, 0x18,
    0xb1, 16, 0x00, 0x11, 0x16, 0x0e, 0x11, 0x07, 0x05, 0x09, 0x09, 0x21, 0x05, 0x13, 0x11, 0x2a, 0x31, 0x18,
    0xff, 5, 0x77, 0x01, 0x00, 0x00, 0x11,
    0xb0, 1, 0x6d,
    0xb1, 1, 0x37,
    0xb2, 1, 0x81,
    0xb3, 1, 0x80,
    0xb5, 1, 0x43,
    0xb7, 1, 0x85,
    0xb8, 1, 0x20,
    0xc1, 1, 0x78,
    0xc2, 1, 0x78,
    0xd0, 1, 0x88,
    0xe0, 3, 0x00, 0x00, 0x02,
    0xe1, 11, 0x03, 0xa0, 0x00, 0x00, 0x04, 0xa0, 0x00, 0x00, 0x00, 0x20, 0x20,
    0xe2, 13, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xe3, 4, 0x00, 0x00, 0x11, 0x00,
    0xe4, 2, 0x22, 0x00,
    0xe5, 16, 0x05, 0xec, 0xa0, 0xa0, 0x07, 0xee, 0xa0, 0xa0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xe6, 4, 0x00, 0x00, 0x11, 0x00,
    0xe7, 2, 0x22, 0x00,
    0xe8, 16, 0x06, 0xed, 0xa0, 0xa0, 0x08, 0xef, 0xa0, 0xa0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xeb, 7, 0x00, 0x00, 0x40, 0x40, 0x00, 0x00, 0x00,
    0xed, 16, 0xff, 0xff, 0xff, 0xba, 0x0a, 0xbf, 0x45, 0xff, 0xff, 0x54, 0xfb, 0xa0, 0xab, 0xff, 0xff, 0xff,
    0xef, 6, 0x10, 0x0d, 0x04, 0x08, 0x3f, 0x1f,
    0xff, 5, 0x77, 0x01, 0x00, 0x00, 0x13,
    0xef, 1, 0x08,
    0xff, 5, 0x77, 0x01, 0x00, 0x00, 0x00,
    0x36, 1, 0x00,
    0x3a, 1, 0x66,
    0x11, R21_DELAY, 0xff,  // sleep out, then 500 ms
    0x20, R21_DELAY, 120,   // inversion off, then 120 ms
    0x29, 0,                // display on
};

static void board_pre_init(void) {
    lgfx::i2c::init(0, R21_SDA, R21_SCL);
    const uint8_t idle = R21_EXIO_LCD_RST | R21_EXIO_TP_RST | R21_EXIO_LCD_CS | R21_EXIO_SD_CS;
    // LCD and touch held in reset, then let go.
    r21_tca(1, idle & ~(R21_EXIO_LCD_RST | R21_EXIO_TP_RST));
    r21_tca(3, 0x70);  // EXIO4..6 (IMU and RTC interrupts) inputs, the rest outputs
    delay(10);
    r21_tca(1, idle);
    delay(120);

    pinMode(R21_LCD_SDA, OUTPUT);
    pinMode(R21_LCD_SCK, OUTPUT);
    digitalWrite(R21_LCD_SCK, LOW);
    for (size_t i = 0; i < sizeof R21_INIT;) {
        uint8_t cmd = R21_INIT[i], n = R21_INIT[i + 1] & ~R21_DELAY;
        bool wait = R21_INIT[i + 1] & R21_DELAY;
        r21_tca(1, idle & ~R21_EXIO_LCD_CS);
        r21_send(false, cmd);
        for (uint8_t j = 0; j < n; j++) r21_send(true, R21_INIT[i + 2 + j]);
        r21_tca(1, idle);
        if (wait) {
            uint8_t ms = R21_INIT[i + 2 + n];
            delay(ms == 0xff ? 500 : ms);
            n++;
        }
        i += 2 + n;
    }
    // GPIO1/2 are the SD card's lines too: let them go.
    pinMode(R21_LCD_SDA, INPUT);
    pinMode(R21_LCD_SCK, INPUT);
}

class LGFX : public lgfx::LGFX_Device {
    lgfx::Bus_RGB _bus;
    lgfx::Panel_RGB _panel;
    lgfx::Light_PWM _light;
    lgfx::Touch_CST816S _touch;  // the CST820 speaks the same protocol

public:
    LGFX(void) {
        {
            auto cfg = _panel.config();
            cfg.memory_width = 480;
            cfg.memory_height = 480;
            cfg.panel_width = 480;
            cfg.panel_height = 480;
            cfg.offset_x = 0;
            cfg.offset_y = 0;
            _panel.config(cfg);
        }
        {
            auto cfg = _panel.config_detail();
            cfg.use_psram = 1;
            _panel.config_detail(cfg);
        }
        {
            auto cfg = _bus.config();
            cfg.panel = &_panel;
            // B0..B4, G0..G5, R0..R4
            cfg.pin_d0 = GPIO_NUM_5;
            cfg.pin_d1 = GPIO_NUM_45;
            cfg.pin_d2 = GPIO_NUM_48;
            cfg.pin_d3 = GPIO_NUM_47;
            cfg.pin_d4 = GPIO_NUM_21;
            cfg.pin_d5 = GPIO_NUM_14;
            cfg.pin_d6 = GPIO_NUM_13;
            cfg.pin_d7 = GPIO_NUM_12;
            cfg.pin_d8 = GPIO_NUM_11;
            cfg.pin_d9 = GPIO_NUM_10;
            cfg.pin_d10 = GPIO_NUM_9;
            cfg.pin_d11 = GPIO_NUM_46;
            cfg.pin_d12 = GPIO_NUM_3;
            cfg.pin_d13 = GPIO_NUM_8;
            cfg.pin_d14 = GPIO_NUM_18;
            cfg.pin_d15 = GPIO_NUM_17;
            cfg.pin_henable = GPIO_NUM_40;
            cfg.pin_vsync = GPIO_NUM_39;
            cfg.pin_hsync = GPIO_NUM_38;
            cfg.pin_pclk = GPIO_NUM_41;
            cfg.freq_write = BOARD_RGB_FREQ;
            cfg.hsync_polarity = 0;
            cfg.hsync_front_porch = 50;
            cfg.hsync_pulse_width = 8;
            cfg.hsync_back_porch = 10;
            cfg.vsync_polarity = 0;
            cfg.vsync_front_porch = 8;
            cfg.vsync_pulse_width = 3;
            cfg.vsync_back_porch = 8;
            cfg.pclk_active_neg = 0;
            cfg.de_idle_high = 0;
            cfg.pclk_idle_high = 0;
            _bus.config(cfg);
        }
        _panel.setBus(&_bus);
        {
            auto cfg = _light.config();
            cfg.pin_bl = GPIO_NUM_6;
            cfg.invert = false;
            cfg.freq = 12000;
            cfg.pwm_channel = 7;
            _light.config(cfg);
            _panel.setLight(&_light);
        }
        {
            auto cfg = _touch.config();
            cfg.x_min = 0;
            cfg.x_max = 479;
            cfg.y_min = 0;
            cfg.y_max = 479;
            cfg.pin_int = 16;
            cfg.pin_rst = -1;  // on the expander, released in board_pre_init
            cfg.bus_shared = false;
            cfg.offset_rotation = 0;
            cfg.i2c_port = 0;
            cfg.pin_sda = R21_SDA;
            cfg.pin_scl = R21_SCL;
            cfg.freq = 400000;
            cfg.i2c_addr = 0x15;
            _touch.config(cfg);
            _panel.setTouch(&_touch);
        }
        setPanel(&_panel);
    }
};

static void board_set_brightness(LGFX &lcd, uint8_t pct) {
    lcd.setBrightness((uint8_t)(pct * 255 / 100));
}

#define BOARD_TOUCH_NEEDS_CAL 0
#define BOARD_DRAW_LINES 40
