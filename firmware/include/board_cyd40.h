// ESP32-32E 4.0" display (E32R40T resistive / E32N40T capacitive): 320x480 ST7796S on SPI.
// Pins from lcdwiki.com/4.0inch_ESP32-32E_Display.
#pragma once
#define LGFX_USE_V1
#include <LovyanGFX.hpp>

#define VMFD_LAYOUT VMFD_LAYOUT_PANEL
#define VMFD_PANEL_NAME "CYD 4.0 side panel"
#define VMFD_BOARD_ID "cyd40"
// Speaker: the ESP32's DAC on GPIO26 into the onboard amplifier, which GPIO4 enables when low
// (lcdwiki.com/4.0inch_ESP32-32E_Display).
#define BOARD_AUDIO_DAC 1
#define BOARD_AMP_EN 4
#define BOARD_AMP_EN_ON LOW

static void board_pre_init(void) {
    // RGB status LED off (common anode, active low).
    pinMode(22, OUTPUT); digitalWrite(22, HIGH);
    pinMode(16, OUTPUT); digitalWrite(16, HIGH);
    pinMode(17, OUTPUT); digitalWrite(17, HIGH);
    pinMode(4, OUTPUT); digitalWrite(4, HIGH);  // audio amplifier off
}

#ifndef VMFD_CYD40_CAPACITIVE
// The XPT2046 read the way LovyanGFX does, but for a light touch: no waiting for the chip's own
// pen-down signal (it needs a firm press), and a lower pressure needed to count. Positions out of
// the panel's range still don't count, so an untouched screen stays untouched.
struct Touch_XPT2046_Light : public lgfx::Touch_XPT2046 {
    static constexpr int PRESS_MIN = 0x60;   // LovyanGFX: 0x100
    uint_fast8_t getTouchRaw(lgfx::touch_point_t *__restrict tp, uint_fast8_t count) override {
        if (!_inited || count == 0) return 0;
        tp->size = 0;
        uint8_t data[57];
        memset(data, 0, 8);
        data[0] = 0x91; data[2] = 0xB1; data[4] = 0xD1; data[6] = 0xC1;
        data[56] = 0x80;
        memcpy(&data[8], data, 8);
        memcpy(&data[16], data, 16);
        memcpy(&data[32], data, 24);
        lgfx::spi::beginTransaction(_cfg.spi_host, _cfg.freq, 0);
        if (_cfg.pin_cs > -1) lgfx::gpio_lo(_cfg.pin_cs);
        lgfx::spi::readBytes(_cfg.spi_host, data, 57);
        if (_cfg.pin_cs > -1) lgfx::gpio_hi(_cfg.pin_cs);
        lgfx::spi::endTransaction(_cfg.spi_host);
        size_t ix = 0, iy = 0, iz = 0;
        uint_fast16_t xt[7], yt[7], zt[7];
        for (size_t j = 0; j < 7; ++j) {
            auto d = &data[j * 8];
            int x = (d[5] << 8 | d[6]) >> 3;
            int y = (d[1] << 8 | d[2]) >> 3;
            int z = 0x3200 + y - x + (((d[3] << 8 | d[4]) - (d[7] << 8 | d[8])) >> 1);
            if (x > 128 && x <= 3968) xt[ix++] = x;
            if (y > 128 && y <= 3968) yt[iy++] = y;
            if (z > 0) zt[iz++] = z;
        }
        if (ix < 3 || iy < 3 || iz < 3) return 0;
        std::sort(xt, xt + ix);
        std::sort(yt, yt + iy);
        std::sort(zt, zt + iz);
        tp->x = xt[ix >> 1];
        tp->y = yt[iy >> 1];
        int z = zt[iz >> 1];
        if (z < PRESS_MIN) return 0;
        tp->size = z >> 8 ? z >> 8 : 1;
        return 1;
    }
};
#endif

class LGFX : public lgfx::LGFX_Device {
    lgfx::Panel_ST7796 _panel;
    lgfx::Bus_SPI _bus;
    lgfx::Light_PWM _light;
#ifdef VMFD_CYD40_CAPACITIVE
    lgfx::Touch_FT5x06 _touch;
#else
    Touch_XPT2046_Light _touch;
#endif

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
            cfg.pin_rst = -1;  // shares the ESP32 EN line
            cfg.pin_busy = -1;
            cfg.memory_width = 320;
            cfg.memory_height = 480;
            cfg.panel_width = 320;
            cfg.panel_height = 480;
            cfg.offset_rotation = 0;
            cfg.readable = false;
            cfg.invert = false;
            cfg.rgb_order = false;
            cfg.dlen_16bit = false;
            cfg.bus_shared = true;
            _panel.config(cfg);
        }
        {
            auto cfg = _light.config();
            cfg.pin_bl = 27;
            cfg.invert = false;
            cfg.freq = 12000;
            cfg.pwm_channel = 7;
            _light.config(cfg);
            _panel.setLight(&_light);
        }
        {
            auto cfg = _touch.config();
#ifdef VMFD_CYD40_CAPACITIVE
            cfg.x_min = 0; cfg.x_max = 319; cfg.y_min = 0; cfg.y_max = 479;
            cfg.pin_int = -1;
            cfg.bus_shared = false;
            cfg.i2c_port = 1;
            cfg.pin_sda = 32;
            cfg.pin_scl = 25;
            cfg.freq = 400000;
            cfg.i2c_addr = 0x38;
#else
            // Rough raw range; the first boot runs a 4-corner calibration and saves it.
            cfg.x_min = 300; cfg.x_max = 3900; cfg.y_min = 200; cfg.y_max = 3800;
            cfg.pin_int = -1;   // the chip's pen-down signal needs a firm press: read it instead
            cfg.bus_shared = true;
            cfg.spi_host = HSPI_HOST;
            cfg.freq = 1000000;
            cfg.pin_sclk = 14;
            cfg.pin_mosi = 13;
            cfg.pin_miso = 12;
            cfg.pin_cs = 33;
#endif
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

#ifdef VMFD_CYD40_CAPACITIVE
#define BOARD_TOUCH_NEEDS_CAL 0
#else
#define BOARD_TOUCH_NEEDS_CAL 1
#endif
#define BOARD_DRAW_LINES 30
