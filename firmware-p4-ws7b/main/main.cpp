// StarScreen on the Waveshare ESP32-P4-WIFI6-Touch-LCD-7B: its 7" 1024x600 MIPI-DSI screen
// (EK79007) as a full MFD, GT911 touch, and the bridge over either USB-C port ("USB to UART", UART0
// through the board's USB-serial chip, or "USB1.1 FS", the P4's own USB Serial/JTAG).
//
// The screen and touch go through Espressif's esp_lcd drivers (EK79007 from esp-iot-solution,
// GT911 from esp-bsp, Apache-2.0, fetched by fetch_drivers.sh). Pins, lane rate and backlight as in
// Waveshare's board support package (Apache-2.0): touch I2C on GPIO 7 (SDA) and 8 (SCL), the
// screen's reset on GPIO 33, the backlight PWM on GPIO 32 (active low), 2 lanes at 1 Gbps. The
// panel is mounted upside down to its scan (Waveshare's own demos turn it 180 degrees), so each
// strip is turned on its way out and LVGL turns the touches to match.
// Unofficial and independent; not endorsed or supported by Cloud Imperium Games.
#include <cstdio>
#include <cstring>

#include "driver/gpio.h"
#include "driver/i2c_master.h"
#include "driver/ledc.h"
#include "driver/uart.h"
#include "driver/uart_vfs.h"
#include "driver/usb_serial_jtag.h"
#include "esp_heap_caps.h"
#include "esp_lcd_ek79007.h"
#include "esp_lcd_mipi_dsi.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_touch_gt911.h"
#include "esp_ldo_regulator.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "nvs.h"
#include "nvs_flash.h"

#include "lvgl.h"

extern "C" {
#include "vmfd_core.h"
}

#define PANEL_NAME "Waveshare 7in P4 MFD"
#define SCREEN_W 1024
#define SCREEN_H 600
#define PIN_TOUCH_SDA GPIO_NUM_7
#define PIN_TOUCH_SCL GPIO_NUM_8
#define PIN_LCD_RST GPIO_NUM_33
#define PIN_BACKLIGHT GPIO_NUM_32
#define LINK_BAUD 921600

static nvs_handle_t s_nvs;
static esp_lcd_panel_handle_t s_panel;
static esp_lcd_touch_handle_t s_touch;
static lv_display_t *s_disp;
static uint8_t *s_rot_buf;

// ---- Hooks for the core ---------------------------------------------------------------------------

extern "C" void vmfd_port_write(const uint8_t *data, size_t len) {
    uart_write_bytes(UART_NUM_0, data, len);
    usb_serial_jtag_write_bytes(data, len, 0);
}

extern "C" uint32_t vmfd_millis(void) { return (uint32_t)(esp_timer_get_time() / 1000); }

extern "C" bool vmfd_board_load_settings(vmfd_settings_t *s) {
    size_t n = sizeof *s;
    return nvs_get_blob(s_nvs, "settings", s, &n) == ESP_OK && n == sizeof *s;
}

extern "C" void vmfd_board_save_settings(const vmfd_settings_t *s) {
    nvs_set_blob(s_nvs, "settings", s, sizeof *s);
    nvs_commit(s_nvs);
}

extern "C" void vmfd_board_set_brightness(uint8_t pct) {
    if (pct < 10) pct = 10;
    if (pct > 100) pct = 100;
    ledc_set_duty(LEDC_LOW_SPEED_MODE, LEDC_CHANNEL_0, (uint32_t)pct * 1023 / 100);
    ledc_update_duty(LEDC_LOW_SPEED_MODE, LEDC_CHANNEL_0);
}

extern "C" bool vmfd_board_has_speaker(void) { return false; }
extern "C" const char *vmfd_board_id(void) { return "ws7b"; }
extern "C" const char *vmfd_board_aux_pin_name(void) { return NULL; }

// ---- Screen ---------------------------------------------------------------------------------------

static bool IRAM_ATTR trans_done_cb(esp_lcd_panel_handle_t, esp_lcd_dpi_panel_event_data_t *, void *ctx) {
    lv_display_flush_ready((lv_display_t *)ctx);
    return false;
}

static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    // Turn the strip half round for the upside-down panel, then the DPI panel copies it into its
    // frame buffer; the callback above says when.
    lv_area_t r = *a;
    int32_t w = lv_area_get_width(a), h = lv_area_get_height(a);
    uint32_t stride = lv_draw_buf_width_to_stride(w, LV_COLOR_FORMAT_RGB565);
    lv_draw_sw_rotate(px, s_rot_buf, w, h, stride, stride, LV_DISPLAY_ROTATION_180, LV_COLOR_FORMAT_RGB565);
    lv_display_rotate_area(disp, &r);
    if (esp_lcd_panel_draw_bitmap(s_panel, r.x1, r.y1, r.x2 + 1, r.y2 + 1, s_rot_buf) != ESP_OK) lv_display_flush_ready(disp);
}

static bool screen_init(void) {
    // The MIPI-DSI PHY runs from the P4's LDO channel 3 at 2.5 V.
    esp_ldo_channel_handle_t ldo = NULL;
    esp_ldo_channel_config_t lc = {};
    lc.chan_id = 3;
    lc.voltage_mv = 2500;
    if (esp_ldo_acquire_channel(&lc, &ldo) != ESP_OK) printf("starscreen: DSI power (LDO 3) failed\n");

    esp_lcd_dsi_bus_handle_t bus = NULL;
    esp_lcd_dsi_bus_config_t bc = {};
    bc.bus_id = 0;
    bc.num_data_lanes = 2;
    bc.phy_clk_src = MIPI_DSI_PHY_PLLREF_CLK_SRC_DEFAULT;
    bc.lane_bit_rate_mbps = 1000;
    if (esp_lcd_new_dsi_bus(&bc, &bus) != ESP_OK) return false;
    esp_lcd_panel_io_handle_t io = NULL;
    esp_lcd_dbi_io_config_t dbi = {};
    dbi.virtual_channel = 0;
    dbi.lcd_cmd_bits = 8;
    dbi.lcd_param_bits = 8;
    if (esp_lcd_new_panel_io_dbi(bus, &dbi, &io) != ESP_OK) return false;
    // As EK79007_1024_600_PANEL_60HZ_CONFIG (its macros are C designated initialisers, not C++).
    esp_lcd_dpi_panel_config_t dpi = {};
    dpi.dpi_clk_src = MIPI_DSI_DPI_CLK_SRC_DEFAULT;
    dpi.dpi_clock_freq_mhz = 52;
    dpi.virtual_channel = 0;
    dpi.pixel_format = LCD_COLOR_PIXEL_FORMAT_RGB565;
    dpi.num_fbs = 1;
    dpi.video_timing.h_size = SCREEN_W;
    dpi.video_timing.v_size = SCREEN_H;
    dpi.video_timing.hsync_pulse_width = 10;
    dpi.video_timing.hsync_back_porch = 160;
    dpi.video_timing.hsync_front_porch = 160;
    dpi.video_timing.vsync_pulse_width = 1;
    dpi.video_timing.vsync_back_porch = 23;
    dpi.video_timing.vsync_front_porch = 12;
    dpi.flags.use_dma2d = true;
    ek79007_vendor_config_t vc = {};
    vc.mipi_config.dsi_bus = bus;
    vc.mipi_config.dpi_config = &dpi;
    esp_lcd_panel_dev_config_t pc = {};
    pc.reset_gpio_num = PIN_LCD_RST;
    pc.rgb_ele_order = LCD_RGB_ELEMENT_ORDER_RGB;
    pc.bits_per_pixel = 16;
    pc.vendor_config = &vc;
    if (esp_lcd_new_panel_ek79007(io, &pc, &s_panel) != ESP_OK) return false;
    esp_lcd_panel_reset(s_panel);
    if (esp_lcd_panel_init(s_panel) != ESP_OK) return false;
    esp_lcd_panel_disp_on_off(s_panel, true);
    return true;
}

static void backlight_init(void) {
    ledc_timer_config_t t = {};
    t.speed_mode = LEDC_LOW_SPEED_MODE;
    t.duty_resolution = LEDC_TIMER_10_BIT;
    t.timer_num = LEDC_TIMER_0;
    t.freq_hz = 5000;
    t.clk_cfg = LEDC_AUTO_CLK;
    ledc_timer_config(&t);
    ledc_channel_config_t c = {};
    c.gpio_num = PIN_BACKLIGHT;
    c.speed_mode = LEDC_LOW_SPEED_MODE;
    c.channel = LEDC_CHANNEL_0;
    c.timer_sel = LEDC_TIMER_0;
    c.duty = 0;
    c.flags.output_invert = 1;   // the backlight driver is on when the pin is low
    ledc_channel_config(&c);
}

// ---- Touch ---------------------------------------------------------------------------------------
// Read every 10 ms in a task of its own, as on the T-Display-P4: a big screen redrawn in software
// can take long enough for a whole tap to happen between two of LVGL's reads.

static portMUX_TYPE s_touch_lock = portMUX_INITIALIZER_UNLOCKED;
static volatile bool s_touch_down;
static volatile int16_t s_touch_x, s_touch_y;
static volatile uint32_t s_touch_presses;

static bool touch_init(void) {
    i2c_master_bus_handle_t i2c = NULL;
    i2c_master_bus_config_t ic = {};
    ic.i2c_port = I2C_NUM_0;
    ic.sda_io_num = PIN_TOUCH_SDA;
    ic.scl_io_num = PIN_TOUCH_SCL;
    ic.clk_source = I2C_CLK_SRC_DEFAULT;
    ic.glitch_ignore_cnt = 7;
    ic.flags.enable_internal_pullup = true;
    if (i2c_new_master_bus(&ic, &i2c) != ESP_OK) return false;
    // The GT911 answers at 0x5D or 0x14 depending on how it came up: try both.
    const uint16_t addrs[2] = {ESP_LCD_TOUCH_IO_I2C_GT911_ADDRESS, ESP_LCD_TOUCH_IO_I2C_GT911_ADDRESS_BACKUP};
    for (int k = 0; k < 2; k++) {
        if (i2c_master_probe(i2c, addrs[k], 50) != ESP_OK) continue;
        esp_lcd_panel_io_handle_t tio = NULL;
        // As ESP_LCD_TOUCH_IO_I2C_GT911_CONFIG.
        esp_lcd_panel_io_i2c_config_t tc = {};
        tc.dev_addr = addrs[k];
        tc.scl_speed_hz = 400000;
        tc.control_phase_bytes = 1;
        tc.dc_bit_offset = 0;
        tc.lcd_cmd_bits = 16;
        tc.flags.disable_control_phase = 1;
        if (esp_lcd_new_panel_io_i2c(i2c, &tc, &tio) != ESP_OK) continue;
        esp_lcd_touch_io_gt911_config_t gt = {};
        gt.dev_addr = (uint8_t)addrs[k];
        esp_lcd_touch_config_t cfg = {};
        cfg.x_max = SCREEN_W;
        cfg.y_max = SCREEN_H;
        cfg.rst_gpio_num = GPIO_NUM_NC;   // not wired on this board
        cfg.int_gpio_num = GPIO_NUM_NC;
        cfg.driver_data = &gt;
        if (esp_lcd_touch_new_i2c_gt911(tio, &cfg, &s_touch) == ESP_OK) return true;
    }
    return false;
}

static void touch_task(void *) {
    uint32_t seen = 0;
    bool down = false;
    for (;;) {
        bool now_down = false;
        int x = 0, y = 0;
        if (s_touch && esp_lcd_touch_read_data(s_touch) == ESP_OK) {
            esp_lcd_touch_point_data_t pt[1];
            uint8_t n = 0;
            if (esp_lcd_touch_get_data(s_touch, pt, &n, 1) == ESP_OK && n > 0) {
                now_down = true;
                x = pt[0].x;
                y = pt[0].y;
            }
        }
        uint32_t t = vmfd_millis();
        if (now_down) {
            seen = t;
            taskENTER_CRITICAL(&s_touch_lock);
            s_touch_x = (int16_t)LV_CLAMP(0, x, SCREEN_W - 1);
            s_touch_y = (int16_t)LV_CLAMP(0, y, SCREEN_H - 1);
            if (!down) s_touch_presses++;
            s_touch_down = true;
            taskEXIT_CRITICAL(&s_touch_lock);
            down = true;
        } else if (down && t - seen > 40) {
            taskENTER_CRITICAL(&s_touch_lock);
            s_touch_down = false;
            taskEXIT_CRITICAL(&s_touch_lock);
            down = false;
        }
        vTaskDelay(pdMS_TO_TICKS(10));
    }
}

static void touch_cb(lv_indev_t *, lv_indev_data_t *data) {
    static uint32_t given;
    taskENTER_CRITICAL(&s_touch_lock);
    bool down = s_touch_down;
    uint32_t presses = s_touch_presses;
    lv_point_t p = {s_touch_x, s_touch_y};
    taskEXIT_CRITICAL(&s_touch_lock);
    if (presses != given) {
        given = presses;
        down = true;
    }
    data->point = p;
    data->state = down ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
}

static uint32_t tick_cb(void) { return vmfd_millis(); }

static void ui_task(void *) {
    lv_init();
    lv_tick_set_cb(tick_cb);
    s_disp = lv_display_create(SCREEN_W, SCREEN_H);
    lv_display_set_color_format(s_disp, LV_COLOR_FORMAT_RGB565);
    lv_display_set_rotation(s_disp, LV_DISPLAY_ROTATION_180);
    // A tenth of the screen per strip, in PSRAM.
    size_t bytes = (size_t)lv_draw_buf_width_to_stride(SCREEN_W, LV_COLOR_FORMAT_RGB565) * (SCREEN_H / 10);
    void *buf = heap_caps_malloc(bytes, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    s_rot_buf = (uint8_t *)heap_caps_malloc(bytes + 256, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT | MALLOC_CAP_DMA);
    if (!buf || !s_rot_buf) printf("starscreen: out of memory for the draw buffer (%u bytes)\n", (unsigned)bytes);
    lv_display_set_buffers(s_disp, buf, NULL, bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
    lv_display_set_flush_cb(s_disp, flush_cb);
    esp_lcd_dpi_panel_event_callbacks_t cbs = {};
    cbs.on_color_trans_done = trans_done_cb;
    esp_lcd_dpi_panel_register_event_callbacks(s_panel, &cbs, s_disp);

    lv_indev_t *indev = lv_indev_create();
    lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(indev, touch_cb);
    lv_timer_set_period(lv_indev_get_read_timer(indev), 16);
    xTaskCreatePinnedToCore(touch_task, "touch", 4096, NULL, 4, NULL, 0);

    vmfd_core_init(VMFD_LAYOUT_MFD, SCREEN_W, SCREEN_H, PANEL_NAME);
    lv_refr_now(s_disp);
    vmfd_board_set_brightness(vmfd_core_settings()->brightness ? vmfd_core_settings()->brightness : 80);
    printf("starscreen: core started, %dx%d\n", SCREEN_W, SCREEN_H);

    uint8_t rx[512];
    for (;;) {
        int n;
        while ((n = uart_read_bytes(UART_NUM_0, rx, sizeof rx, 0)) > 0) vmfd_core_rx(rx, (size_t)n);
        while ((n = usb_serial_jtag_read_bytes(rx, sizeof rx, 0)) > 0) vmfd_core_rx(rx, (size_t)n);
        vmfd_core_tick();
        lv_timer_handler();
        vTaskDelay(1);
    }
}

extern "C" void app_main(void) {
    esp_err_t e = nvs_flash_init();
    if (e == ESP_ERR_NVS_NO_FREE_PAGES || e == ESP_ERR_NVS_NEW_VERSION_FOUND) {
        nvs_flash_erase();
        nvs_flash_init();
    }
    nvs_open("vmfd", NVS_READWRITE, &s_nvs);

    usb_serial_jtag_driver_config_t usb = {};
    usb.rx_buffer_size = 4096;
    usb.tx_buffer_size = 4096;
    usb_serial_jtag_driver_install(&usb);

    uart_config_t uc = {};
    uc.baud_rate = LINK_BAUD;
    uc.data_bits = UART_DATA_8_BITS;
    uc.parity = UART_PARITY_DISABLE;
    uc.stop_bits = UART_STOP_BITS_1;
    uc.flow_ctrl = UART_HW_FLOWCTRL_DISABLE;
    uc.source_clk = UART_SCLK_DEFAULT;
    uart_driver_install(UART_NUM_0, 8192, 8192, 0, NULL, 0);
    uart_param_config(UART_NUM_0, &uc);
    uart_vfs_dev_use_driver(UART_NUM_0);

    printf("starscreen: %s starting\n", VMFD_FW_VERSION);
    backlight_init();
    printf("starscreen: screen init %s\n", screen_init() ? "ok" : "FAILED");
    printf("starscreen: touch init %s\n", touch_init() ? "ok" : "FAILED");
    xTaskCreatePinnedToCore(ui_task, "ui", 24 * 1024, NULL, 3, NULL, 1);
}
