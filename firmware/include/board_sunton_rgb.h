// Sunton ESP32-8048S050C (5") and ESP32-8048S070C (7"): ESP32-S3 N16R8, 800x480 RGB panel, GT911
// touch, PWM backlight on GPIO2. The budget cousins of the Waveshare and CrowPanel boards. Pins and
// timings from the community board definitions (github.com/rzeldent/platformio-espressif32-sunton).
//
// The USB-C port goes through a CH340 USB-serial chip, so the panel shows up as a COM port that
// the bridge finds like any other.
#pragma once
#ifndef BOARD_RGB_FREQ
#if defined(VMFD_BOARD_SUNTON70)
#define BOARD_RGB_FREQ 12500000
#else
#define BOARD_RGB_FREQ 14000000  // their 16 MHz, eased as on the other RGB boards (PSRAM bandwidth)
#endif
#endif
#define LGFX_USE_V1
#include <LovyanGFX.hpp>
#include <lgfx/v1/platforms/esp32s3/Bus_RGB.hpp>
#include <lgfx/v1/platforms/esp32s3/Panel_RGB.hpp>

#define VMFD_LAYOUT VMFD_LAYOUT_MFD
#if defined(VMFD_BOARD_SUNTON70)
#define VMFD_PANEL_NAME "Sunton 7in MFD"
#define VMFD_BOARD_ID "sunton70"
#else
#if defined(VMFD_BOARD_GUITION50)
#define VMFD_PANEL_NAME "Guition 5in MFD"
#define VMFD_BOARD_ID "guition50"
#else
#define VMFD_PANEL_NAME "Sunton 5in MFD"
#define VMFD_BOARD_ID "sunton50"
#endif
#endif

static void board_pre_init(void) {}

class LGFX : public lgfx::LGFX_Device {
    lgfx::Bus_RGB _bus;
    lgfx::Panel_RGB _panel;
    lgfx::Light_PWM _light;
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
#if defined(VMFD_BOARD_SUNTON70)
            // d0..d4, d5..d10, d11..d15 (the definitions' R, G and B groups in that order)
            cfg.pin_d0 = GPIO_NUM_15;
            cfg.pin_d1 = GPIO_NUM_7;
            cfg.pin_d2 = GPIO_NUM_6;
            cfg.pin_d3 = GPIO_NUM_5;
            cfg.pin_d4 = GPIO_NUM_4;
            cfg.pin_d5 = GPIO_NUM_9;
            cfg.pin_d6 = GPIO_NUM_46;
            cfg.pin_d7 = GPIO_NUM_3;
            cfg.pin_d8 = GPIO_NUM_8;
            cfg.pin_d9 = GPIO_NUM_16;
            cfg.pin_d10 = GPIO_NUM_1;
            cfg.pin_d11 = GPIO_NUM_14;
            cfg.pin_d12 = GPIO_NUM_21;
            cfg.pin_d13 = GPIO_NUM_47;
            cfg.pin_d14 = GPIO_NUM_48;
            cfg.pin_d15 = GPIO_NUM_45;
            cfg.pin_henable = GPIO_NUM_41;
            cfg.pin_vsync = GPIO_NUM_40;
            cfg.pin_hsync = GPIO_NUM_39;
            cfg.pin_pclk = GPIO_NUM_42;
            cfg.hsync_polarity = 0;
            cfg.hsync_front_porch = 210;
            cfg.hsync_pulse_width = 30;
            cfg.hsync_back_porch = 16;
            cfg.vsync_polarity = 0;
            cfg.vsync_front_porch = 22;
            cfg.vsync_pulse_width = 13;
            cfg.vsync_back_porch = 10;
#else
            cfg.pin_d0 = GPIO_NUM_8;
            cfg.pin_d1 = GPIO_NUM_3;
            cfg.pin_d2 = GPIO_NUM_46;
            cfg.pin_d3 = GPIO_NUM_9;
            cfg.pin_d4 = GPIO_NUM_1;
            cfg.pin_d5 = GPIO_NUM_5;
            cfg.pin_d6 = GPIO_NUM_6;
            cfg.pin_d7 = GPIO_NUM_7;
            cfg.pin_d8 = GPIO_NUM_15;
            cfg.pin_d9 = GPIO_NUM_16;
            cfg.pin_d10 = GPIO_NUM_4;
            cfg.pin_d11 = GPIO_NUM_45;
            cfg.pin_d12 = GPIO_NUM_48;
            cfg.pin_d13 = GPIO_NUM_47;
            cfg.pin_d14 = GPIO_NUM_21;
            cfg.pin_d15 = GPIO_NUM_14;
            cfg.pin_henable = GPIO_NUM_40;
            cfg.pin_vsync = GPIO_NUM_41;
            cfg.pin_hsync = GPIO_NUM_39;
            cfg.pin_pclk = GPIO_NUM_42;
            cfg.hsync_polarity = 0;
            cfg.hsync_front_porch = 8;
            cfg.hsync_pulse_width = 4;
            cfg.hsync_back_porch = 8;
            cfg.vsync_polarity = 0;
            cfg.vsync_front_porch = 8;
            cfg.vsync_pulse_width = 4;
            cfg.vsync_back_porch = 8;
#endif
            cfg.freq_write = BOARD_RGB_FREQ;
            cfg.pclk_active_neg = 1;
            cfg.de_idle_high = 0;
            cfg.pclk_idle_high = 0;
            _bus.config(cfg);
        }
        _panel.setBus(&_bus);
        {
            auto cfg = _light.config();
            cfg.pin_bl = GPIO_NUM_2;
            cfg.invert = false;
            cfg.freq = 12000;
            cfg.pwm_channel = 7;
            _light.config(cfg);
            _panel.setLight(&_light);
        }
        {
            auto cfg = _touch.config();
            cfg.x_min = 0;
            cfg.x_max = 799;
            cfg.y_min = 0;
            cfg.y_max = 479;
            cfg.pin_int = -1;
            cfg.pin_rst = 38;
            cfg.bus_shared = false;
            cfg.offset_rotation = 0;
            cfg.i2c_port = 0;
            cfg.pin_sda = GPIO_NUM_19;
            cfg.pin_scl = GPIO_NUM_20;
            cfg.freq = 400000;
            cfg.i2c_addr = 0x5D;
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
#define BOARD_DRAW_LINES 48
