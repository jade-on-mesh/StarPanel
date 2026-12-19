// Elecrow CrowPanel Advance 3.5" (ESP32-S3-WROOM-1-N16R8): ILI9488 480x320 on SPI, GT911 touch.
// Pins from Elecrow's own LovyanGFX driver for this board (V1.2-V1.4).
#pragma once
#define LGFX_USE_V1
#include <LovyanGFX.hpp>

#define VMFD_LAYOUT VMFD_LAYOUT_MFD
#define VMFD_PANEL_NAME "CrowPanel 3.5 MFD"
#define VMFD_BOARD_ID "crow35"
// Speaker: the onboard I2S amplifier (V1.2 and later), enabled by pulling GPIO21 low. Pins from
// Elecrow's lesson "Microphone Record Playback".
#define BOARD_AUDIO_I2S 1
#define BOARD_I2S_BCLK 13
#define BOARD_I2S_WS 11
#define BOARD_I2S_DOUT 12
#define BOARD_AMP_EN 21
#define BOARD_AMP_EN_ON LOW

static void board_pre_init(void) {}

class LGFX : public lgfx::LGFX_Device {
    lgfx::Panel_ILI9488 _panel;
    lgfx::Bus_SPI _bus;
    lgfx::Light_PWM _light;
    lgfx::Touch_GT911 _touch;

public:
    LGFX(void) {
        {
            auto cfg = _bus.config();
            cfg.spi_host = SPI2_HOST;
            cfg.spi_mode = 0;
            cfg.freq_write = 40000000;
            cfg.freq_read = 16000000;
            cfg.spi_3wire = false;
            cfg.use_lock = true;
            cfg.dma_channel = SPI_DMA_CH_AUTO;
            cfg.pin_sclk = 42;
            cfg.pin_mosi = 39;
            cfg.pin_miso = -1;
            cfg.pin_dc = 41;
            _bus.config(cfg);
            _panel.setBus(&_bus);
        }
        {
            auto cfg = _panel.config();
            cfg.pin_cs = 40;
            cfg.pin_rst = 2;
            cfg.pin_busy = -1;
            cfg.memory_width = 320;
            cfg.memory_height = 480;
            cfg.panel_width = 320;
            cfg.panel_height = 480;
            cfg.offset_x = 0;
            cfg.offset_y = 0;
            cfg.offset_rotation = 3;  // landscape
            cfg.dummy_read_pixel = 8;
            cfg.dummy_read_bits = 1;
            cfg.readable = false;
            cfg.invert = true;
            cfg.rgb_order = false;
            cfg.dlen_16bit = false;
            cfg.bus_shared = true;
            _panel.config(cfg);
        }
        {
            auto cfg = _light.config();
            cfg.pin_bl = 38;
            cfg.invert = false;
            cfg.freq = 12000;
            cfg.pwm_channel = 7;
            _light.config(cfg);
            _panel.setLight(&_light);
        }
        {
            auto cfg = _touch.config();
            cfg.x_min = 0;
            cfg.x_max = 319;
            cfg.y_min = 0;
            cfg.y_max = 479;
            cfg.pin_int = 47;
            cfg.pin_rst = 48;
            cfg.bus_shared = false;
            cfg.offset_rotation = 0;
            cfg.i2c_port = 0;
            cfg.pin_sda = GPIO_NUM_15;
            cfg.pin_scl = GPIO_NUM_16;
            cfg.freq = 400000;
            cfg.i2c_addr = 0x14;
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
