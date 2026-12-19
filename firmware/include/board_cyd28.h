// ESP32-2432S028R "Cheap Yellow Display" (2.8", 240x320 ILI9341 on SPI, XPT2046 resistive touch on
// its own SPI pins). The cheapest panel: an original ESP32 without PSRAM, so it runs the side
// panel layout as a button box: master caution, the caution lamps and a page of switches.
// Pins from the community board definition (github.com/rzeldent/platformio-espressif32-sunton).
//
// Some newer CYDs ("v2"/"v3") carry an ST7789 instead of the ILI9341: build with
// -DVMFD_CYD28_ST7789 for those.
#pragma once
#define LGFX_USE_V1
#include <LovyanGFX.hpp>

#define VMFD_LAYOUT VMFD_LAYOUT_PANEL
#define VMFD_PANEL_NAME "CYD 2.8 button box"
#define VMFD_BOARD_ID "cyd28"
// The onboard speaker connector: the ESP32's DAC on GPIO26 drives its little amplifier.
#define BOARD_AUDIO_DAC 1

static void board_pre_init(void) {
    // RGB status LED off (common anode, active low).
    pinMode(4, OUTPUT); digitalWrite(4, HIGH);
    pinMode(16, OUTPUT); digitalWrite(16, HIGH);
    pinMode(17, OUTPUT); digitalWrite(17, HIGH);
}

class LGFX : public lgfx::LGFX_Device {
#ifdef VMFD_CYD28_ST7789
    lgfx::Panel_ST7789 _panel;
#else
    lgfx::Panel_ILI9341 _panel;
#endif
    lgfx::Bus_SPI _bus;
    lgfx::Light_PWM _light;
    lgfx::Touch_XPT2046 _touch;

public:
    LGFX(void) {
        {
            auto cfg = _bus.config();
            cfg.spi_host = HSPI_HOST;
            cfg.spi_mode = 0;
            cfg.freq_write = 40000000;
            cfg.freq_read = 16000000;
            cfg.spi_3wire = false;
            cfg.use_lock = true;
            cfg.dma_channel = SPI_DMA_CH_AUTO;
            cfg.pin_sclk = 14;
            cfg.pin_mosi = 13;
            cfg.pin_miso = 12;
            cfg.pin_dc = 2;
            _bus.config(cfg);
            _panel.setBus(&_bus);
        }
        {
            auto cfg = _panel.config();
            cfg.pin_cs = 15;
            cfg.pin_rst = -1;
            cfg.pin_busy = -1;
            cfg.memory_width = 240;
            cfg.memory_height = 320;
            cfg.panel_width = 240;
            cfg.panel_height = 320;
            cfg.offset_rotation = 0;
            cfg.readable = false;
#ifdef VMFD_CYD28_ST7789
            cfg.invert = true;
#else
            cfg.invert = false;
#endif
            cfg.rgb_order = false;
            cfg.dlen_16bit = false;
            cfg.bus_shared = false;  // the touch controller has its own pins
            _panel.config(cfg);
        }
        {
            auto cfg = _light.config();
            cfg.pin_bl = 21;
            cfg.invert = false;
            cfg.freq = 12000;
            cfg.pwm_channel = 7;
            _light.config(cfg);
            _panel.setLight(&_light);
        }
        {
            // XPT2046 on the other SPI host. Rough raw range; the first boot runs a 4-corner
            // calibration and saves it (hold the screen while powering on to calibrate again).
            auto cfg = _touch.config();
            cfg.x_min = 300; cfg.x_max = 3900; cfg.y_min = 200; cfg.y_max = 3800;
            cfg.pin_int = 36;
            cfg.bus_shared = false;
            cfg.spi_host = VSPI_HOST;
            cfg.freq = 1000000;
            cfg.pin_sclk = 25;
            cfg.pin_mosi = 32;
            cfg.pin_miso = 39;
            cfg.pin_cs = 33;
            cfg.offset_rotation = 0;
            _touch.config(cfg);
            _panel.setTouch(&_touch);
        }
        setPanel(&_panel);
    }
};

static void board_set_brightness(LGFX &lcd, uint8_t pct) {
    lcd.setBrightness((uint8_t)(pct * 255 / 100));
}

#define BOARD_TOUCH_NEEDS_CAL 1
#define BOARD_DRAW_LINES 20
