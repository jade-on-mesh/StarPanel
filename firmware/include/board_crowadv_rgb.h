// Elecrow CrowPanel Advance 7.0" and 5.0" (ESP32-S3-WROOM-1-N16R8): 800x480 IPS RGB panel, GT911
// touch. Both sizes share one pinout. Pins, timings and the backlight controller come from
// Elecrow's own examples for these boards ("platfromIO_70_50_43", 7.0" V1.2+, 5.0" V1.1+).
//
// Backlight: newer boards (7.0" V1.2+, 5.0" V1.1+) have an STC8H1K28 at I2C 0x30 that takes
// one-byte commands (0x10 brightest, 0x05 off; 0x19 wakes touch). Older ones (V1.0) have a
// TCA9534 expander at 0x18 instead, its P1 switching the backlight and P2 resetting touch. We
// probe for both.
//
// The USB-C port goes through a CH340 USB-serial chip, so GPIO19/20 are free: GPIO19 is on the
// board's I/O header and can drive a buzzer or a vibration motor.
#pragma once
#ifndef BOARD_RGB_FREQ
#define BOARD_RGB_FREQ 12000000   // a little under 14 MHz: the panel reads PSRAM directly (no bounce buffer) and lost its place when PSRAM was busy
#endif
#define LGFX_USE_V1
#include <LovyanGFX.hpp>
#include <lgfx/v1/platforms/esp32s3/Bus_RGB.hpp>
#include <lgfx/v1/platforms/esp32s3/Panel_RGB.hpp>

#define VMFD_LAYOUT VMFD_LAYOUT_MFD
// The display copy runs in the main loop here: the touch chip is read through the same display
// driver, which isn't safe to use from two tasks at once (the 7" rebooted with memory overwritten).
#define BOARD_SYNC_FLUSH
#if defined(VMFD_BOARD_CROW70)
#define VMFD_PANEL_NAME "CrowPanel Advance 7in MFD"
#define VMFD_BOARD_ID "crow70"
#else
#define VMFD_PANEL_NAME "CrowPanel Advance 5in MFD"
#define VMFD_BOARD_ID "crow50"
#endif
#define BOARD_AUX_PIN 19
#define BOARD_AUX_NAME "I/O header GPIO19"

#define CROW_STC8 0x30
#define CROW_TCA9534 0x18

static bool s_crow_stc8;

static bool crow_present(uint8_t addr) {
    uint8_t dummy = 0;
    return lgfx::i2c::transactionWrite(0, addr, &dummy, 0, 100000).has_value();
}

static void crow_cmd(uint8_t cmd) { lgfx::i2c::transactionWrite(0, CROW_STC8, &cmd, 1, 100000); }

static void tca_write(uint8_t reg, uint8_t value) {
    uint8_t b[2] = {reg, value};
    lgfx::i2c::transactionWrite(0, CROW_TCA9534, b, 2, 100000);
}

static void board_pre_init(void) {
    lgfx::i2c::init(0, 15, 16);
    delay(50);
    if (crow_present(CROW_STC8)) {
        s_crow_stc8 = true;
        // Wake the touch controller with INT (GPIO1) low, which also selects address 0x5D.
        crow_cmd(0x19);
        pinMode(1, OUTPUT);
        digitalWrite(1, LOW);
        delay(120);
        pinMode(1, INPUT);
        delay(100);
    } else if (crow_present(CROW_TCA9534)) {
        tca_write(0x03, 0xE1);  // P1..P4 outputs
        tca_write(0x01, 0x00);
        pinMode(1, OUTPUT);
        digitalWrite(1, LOW);
        delay(20);
        tca_write(0x01, 0x04);  // touch reset released (P2)
        delay(100);
        pinMode(1, INPUT);
    }
}

class LGFX : public lgfx::LGFX_Device {
    lgfx::Bus_RGB _bus;
    lgfx::Panel_RGB _panel;
    lgfx::Touch_GT911 _touch;

public:
    LGFX(void) {
        {
            auto cfg = _panel.config();
            cfg.memory_width = 800;
            cfg.memory_height = 480;
            cfg.panel_width = 800;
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
            cfg.pin_d0 = GPIO_NUM_21;
            cfg.pin_d1 = GPIO_NUM_47;
            cfg.pin_d2 = GPIO_NUM_48;
            cfg.pin_d3 = GPIO_NUM_45;
            cfg.pin_d4 = GPIO_NUM_38;
            cfg.pin_d5 = GPIO_NUM_9;
            cfg.pin_d6 = GPIO_NUM_10;
            cfg.pin_d7 = GPIO_NUM_11;
            cfg.pin_d8 = GPIO_NUM_12;
            cfg.pin_d9 = GPIO_NUM_13;
            cfg.pin_d10 = GPIO_NUM_14;
            cfg.pin_d11 = GPIO_NUM_7;
            cfg.pin_d12 = GPIO_NUM_17;
            cfg.pin_d13 = GPIO_NUM_18;
            cfg.pin_d14 = GPIO_NUM_3;
            cfg.pin_d15 = GPIO_NUM_46;
            cfg.pin_henable = GPIO_NUM_42;
            cfg.pin_vsync = GPIO_NUM_41;
            cfg.pin_hsync = GPIO_NUM_40;
            cfg.pin_pclk = GPIO_NUM_39;
            // 14 MHz, as in Elecrow's flicker fix for the Advance boards: LovyanGFX on Arduino-ESP32
            // 2.0.x has no bounce buffer, so the panel reads straight from PSRAM and loses sync
            // (shifted, tearing bands) when the clock is faster than PSRAM can feed while drawing.
            cfg.freq_write = BOARD_RGB_FREQ;
            cfg.hsync_polarity = 0;
            cfg.hsync_front_porch = 8;
            cfg.hsync_pulse_width = 4;
            cfg.hsync_back_porch = 8;
            cfg.vsync_polarity = 0;
            cfg.vsync_front_porch = 8;
            cfg.vsync_pulse_width = 4;
            cfg.vsync_back_porch = 8;
            cfg.pclk_idle_high = 1;
            _bus.config(cfg);
        }
        _panel.setBus(&_bus);
        {
            auto cfg = _touch.config();
            cfg.x_min = 0;
            cfg.x_max = 799;
            cfg.y_min = 0;
            cfg.y_max = 479;
            cfg.pin_int = -1;
            cfg.pin_rst = -1;
            cfg.bus_shared = false;
            cfg.offset_rotation = 0;
            cfg.i2c_port = 0;
            cfg.pin_sda = GPIO_NUM_15;
            cfg.pin_scl = GPIO_NUM_16;
            cfg.freq = 400000;
            cfg.i2c_addr = 0x5D;
            _touch.config(cfg);
            _panel.setTouch(&_touch);
        }
        setPanel(&_panel);
    }
};

// STC8: 0x05 (off) .. 0x10 (brightest). TCA9534: on or off only.
static void board_set_brightness(LGFX &lcd, uint8_t pct) {
    (void)lcd;
    if (s_crow_stc8) {
        uint8_t level = pct == 0 ? 0x05 : (uint8_t)(0x06 + (pct > 100 ? 100 : pct) * 10 / 100);
        crow_cmd(level);
    } else {
        tca_write(0x01, pct > 0 ? 0x06 : 0x04);  // P1 backlight, P2 touch reset kept high
    }
}

#define BOARD_TOUCH_NEEDS_CAL 0
#define BOARD_DRAW_LINES 48
