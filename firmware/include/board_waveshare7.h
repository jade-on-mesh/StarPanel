// Waveshare ESP32-S3-Touch-LCD-7 and ESP32-S3-Touch-LCD-4.3: 800x480 RGB panel (ST7262), GT911
// touch, CH422G IO expander. The two boards share one design: pins and timings match Waveshare's
// board definitions in ESP32_Display_Panel.
#pragma once
#ifndef BOARD_RGB_FREQ
#define BOARD_RGB_FREQ 12000000   // under 14 MHz: the panel reads PSRAM directly (no bounce buffer) and flickered when PSRAM was busy
#endif
#define LGFX_USE_V1
#include <LovyanGFX.hpp>
#include <lgfx/v1/platforms/esp32s3/Bus_RGB.hpp>
#include <lgfx/v1/platforms/esp32s3/Panel_RGB.hpp>

#define VMFD_LAYOUT VMFD_LAYOUT_MFD
#if defined(VMFD_BOARD_WAVESHARE43)
#define VMFD_PANEL_NAME "Waveshare 4.3in MFD"
#define VMFD_BOARD_ID "waveshare43"
#else
#define VMFD_PANEL_NAME "Waveshare 7in MFD"
#define VMFD_BOARD_ID "waveshare7"
#endif
// No speaker. The Sensor header's GPIO6 is free: settings can make it drive a passive buzzer or a
// vibration motor (through a transistor; the pin gives 3.3 V and a few mA).
#define BOARD_AUX_PIN 6
#define BOARD_AUX_NAME "Sensor header GPIO6"

// CH422G: writing to I2C "address" 0x24 sets the mode, 0x38 sets outputs EXIO0..7.
#define CH422G_MODE 0x24
#define CH422G_OUT 0x38
#define EXIO_TP_RST (1 << 1)
#define EXIO_BL (1 << 2)
#define EXIO_LCD_RST (1 << 3)
#define EXIO_SD_CS (1 << 4)
#define EXIO_USB_SEL (1 << 5)  // low = native USB on GPIO19/20, high = CAN. Keep it low.

static uint8_t g_exio;

static void ch422g_write(uint8_t addr, uint8_t value) {
    lgfx::i2c::transactionWrite(0, addr, &value, 1, 400000);
}

static void ch422g_set(uint8_t bits, bool on) {
    g_exio = on ? (g_exio | bits) : (g_exio & ~bits);
    ch422g_write(CH422G_OUT, g_exio);
}

// Resets the LCD and touch through the expander. GT911 INT (GPIO4) low during reset selects 0x5D.
static void board_pre_init(void) {
    lgfx::i2c::init(0, 8, 9);
    ch422g_write(CH422G_MODE, 0x01);  // EXIO pins as outputs
    g_exio = EXIO_SD_CS;              // SD deselected, USB selected, backlight off
    ch422g_write(CH422G_OUT, g_exio);
    pinMode(4, OUTPUT);
    digitalWrite(4, LOW);
    delay(10);
    ch422g_set(EXIO_LCD_RST | EXIO_TP_RST, true);
    delay(100);
    pinMode(4, INPUT);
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
            cfg.pin_d0 = GPIO_NUM_14;
            cfg.pin_d1 = GPIO_NUM_38;
            cfg.pin_d2 = GPIO_NUM_18;
            cfg.pin_d3 = GPIO_NUM_17;
            cfg.pin_d4 = GPIO_NUM_10;
            cfg.pin_d5 = GPIO_NUM_39;
            cfg.pin_d6 = GPIO_NUM_0;
            cfg.pin_d7 = GPIO_NUM_45;
            cfg.pin_d8 = GPIO_NUM_48;
            cfg.pin_d9 = GPIO_NUM_47;
            cfg.pin_d10 = GPIO_NUM_21;
            cfg.pin_d11 = GPIO_NUM_1;
            cfg.pin_d12 = GPIO_NUM_2;
            cfg.pin_d13 = GPIO_NUM_42;
            cfg.pin_d14 = GPIO_NUM_41;
            cfg.pin_d15 = GPIO_NUM_40;
            cfg.pin_henable = GPIO_NUM_5;
            cfg.pin_vsync = GPIO_NUM_3;
            cfg.pin_hsync = GPIO_NUM_46;
            cfg.pin_pclk = GPIO_NUM_7;
            // No bounce buffer with LovyanGFX here, so stay well under what PSRAM can feed.
            cfg.freq_write = BOARD_RGB_FREQ;
            cfg.hsync_polarity = 0;
            cfg.hsync_front_porch = 8;
            cfg.hsync_pulse_width = 4;
            cfg.hsync_back_porch = 8;
            cfg.vsync_polarity = 0;
            cfg.vsync_front_porch = 8;
            cfg.vsync_pulse_width = 4;
            cfg.vsync_back_porch = 8;
            cfg.pclk_active_neg = 1;
            cfg.de_idle_high = 0;
            cfg.pclk_idle_high = 0;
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
            cfg.pin_sda = GPIO_NUM_8;
            cfg.pin_scl = GPIO_NUM_9;
            cfg.freq = 400000;
            cfg.i2c_addr = 0x5D;
            _touch.config(cfg);
            _panel.setTouch(&_touch);
        }
        setPanel(&_panel);
    }
};

// The backlight is switched by the expander: on or off, no dimming.
static void board_set_brightness(LGFX &lcd, uint8_t pct) {
    (void)lcd;
    ch422g_set(EXIO_BL, pct > 0);
}

#define BOARD_TOUCH_NEEDS_CAL 0
#define BOARD_DRAW_LINES 48
