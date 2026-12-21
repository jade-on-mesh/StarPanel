// StarScreen on the LILYGO T-Display-P4 (ESP32-P4): its MIPI-DSI screen (4.05" TFT, HI8561, or
// 4.1" AMOLED, RM69A10; the driver finds which) shown landscape as a full MFD, touch, and the
// bridge over the P4.U USB-C port. That port reaches the P4's UART0 through a USB-serial chip (as
// LilyGo's PC-facing examples use it); the P4's own USB Serial/JTAG is served too, so either
// wiring works.
//
// LilyGo's lilygo_device_driver powers up and starts the screen and touch (GPL-3.0, fetched by
// fetch_drivers.sh); everything else is StarScreen's own core, shared with the other panels.
// Unofficial and independent; not endorsed or supported by Cloud Imperium Games.
#include <cstdio>
#include <cstring>

#include "driver/usb_serial_jtag.h"
#include "driver/usb_serial_jtag_vfs.h"
#include "driver/uart.h"
#include "driver/uart_vfs.h"
#include "esp_heap_caps.h"
#include "esp_lcd_mipi_dsi.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "nvs.h"
#include "nvs_flash.h"

#include "lilygo_device_driver.h"
#include "lvgl.h"

extern "C" {
#include "vmfd_core.h"
}

namespace board = lilygo_device_driver::t_display_p4;
using DeviceDriver = lilygo_device_driver::TDisplayP4Driver;

#define PANEL_NAME "T-Display-P4 MFD"

// The glass has rounded corners (and the TFT a camera hole at one short end), so the MFD is drawn
// inside a margin: landscape pixels kept clear at the left and right ends, and at the top and
// bottom. The border stays black.
#define INSET_X 44  // the long edges' ends: the corners and the camera hole
#define INSET_Y 14  // top and bottom

static nvs_handle_t s_nvs;
static int s_nat_w, s_nat_h;  // the drawn area in the glass's own (portrait) pixels
static uint8_t *s_rot_buf;
static bool s_dpi_ready;
static lv_display_t *s_disp;

// ---- Hooks for the core ---------------------------------------------------------------------------

#define LINK_BAUD 921600  // as every StarScreen board

extern "C" void vmfd_port_write(const uint8_t *data, size_t len) {
    uart_write_bytes(UART_NUM_0, data, len);     // P4.U (queued in the driver's buffer)
    usb_serial_jtag_write_bytes(data, len, 0);   // the built-in USB, if a board wires it out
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
    auto &d = DeviceDriver::GetInstance();
    if (d.screen_type() == board::device::ScreenType::kHi8561 && d.chip().pt4103 != nullptr)
        d.chip().pt4103->FadeTo({.value = pct, .scale = 100}, 200, cpp_bus_driver::Pwm::FadeMode::kNoWait);
    else if (d.screen_type() == board::device::ScreenType::kRm69a10 && d.chip().rm69a10 != nullptr)
        d.chip().rm69a10->SetBrightness((uint8_t)(pct * 255 / 100));
}

extern "C" bool vmfd_board_has_speaker(void) { return false; }
extern "C" const char *vmfd_board_id(void) { return "tdisplayp4"; }
extern "C" const char *vmfd_board_aux_pin_name(void) { return NULL; }

// ---- Screen ---------------------------------------------------------------------------------------

static void flush_cb(lv_display_t *disp, const lv_area_t *area, uint8_t *px) {
    // The glass is portrait; LVGL draws landscape and each strip is turned on the way out.
    lv_area_t rot = *area;
    lv_display_rotation_t r = lv_display_get_rotation(disp);
    if (r != LV_DISPLAY_ROTATION_0) {
        lv_color_format_t cf = lv_display_get_color_format(disp);
        lv_display_rotate_area(disp, &rot);
        lv_draw_sw_rotate(px, s_rot_buf, lv_area_get_width(area), lv_area_get_height(area),
                          lv_draw_buf_width_to_stride(lv_area_get_width(area), cf),
                          lv_draw_buf_width_to_stride(lv_area_get_width(&rot), cf), r, cf);
        px = s_rot_buf;
    }
    // Into the margin's frame: the drawn area starts INSET_Y across and INSET_X down the glass.
    lv_area_move(&rot, INSET_Y, INSET_X);
    auto &d = DeviceDriver::GetInstance();
    bool sent = false;
    if (s_dpi_ready && d.screen_type() == board::device::ScreenType::kHi8561 && d.chip().hi8561 != nullptr)
        sent = d.chip().hi8561->SendColorStreamCoordinate(rot.x1, rot.y1, rot.x2 + 1, rot.y2 + 1, px);
    else if (s_dpi_ready && d.screen_type() == board::device::ScreenType::kRm69a10 && d.chip().rm69a10 != nullptr)
        sent = d.chip().rm69a10->SendColorStreamCoordinate(rot.x1, rot.y1, rot.x2 + 1, rot.y2 + 1, px);
    if (!sent) lv_display_flush_ready(disp);  // the DPI callback says ready otherwise
}

static bool IRAM_ATTR trans_done_cb(esp_lcd_panel_handle_t, esp_lcd_dpi_panel_event_data_t *, void *ctx) {
    lv_display_flush_ready((lv_display_t *)ctx);
    return false;
}

// ---- Touch ---------------------------------------------------------------------------------------
// The touch chip is read every 10 ms in a task of its own, not only between frames: a big screen
// redrawn in software can take long enough for a whole tap to happen between two reads, and the
// chip keeps only its latest report (the lift), so the tap was lost. Each press is counted, and
// the screen is given every new press, then its release.
//
// A held finger keeps reporting with a new frame number; a report that repeats exactly (same frame
// number and place) is stale and doesn't keep a press alive, so a press can't get stuck down.

static portMUX_TYPE s_touch_lock = portMUX_INITIALIZER_UNLOCKED;
static volatile bool s_touch_down;
static volatile int16_t s_touch_x, s_touch_y;   // where the latest press is (the glass's pixels)
static volatile uint32_t s_touch_presses;       // presses seen so far
static volatile int s_touch_note;               // for the log: 1 down, 2 up (lift), 3 up (quiet), 4 up (stale)

static void touch_task(void *) {
    auto &d = DeviceDriver::GetInstance();
    bool down = false;
    uint32_t seen = 0;          // when a fresh report last said a finger is on the glass
    int last_seq = -1, last_x = -1, last_y = -1, last_p = -1;
    uint32_t still_since = 0;   // when the contact last moved or changed pressure
    bool shut = false;          // the repeating report was let go: ignore it until something changes
    for (;;) {
        cpp_bus_driver::TouchFrame f;
        cpp_bus_driver::TouchReadStatus st = cpp_bus_driver::TouchReadStatus::kNoData;
        bool hi8561 = false;
        if (d.screen_type() == board::device::ScreenType::kHi8561 && d.chip().hi8561_touch != nullptr) {
            st = d.chip().hi8561_touch->ReadTouchFrame(&f);
            hi8561 = true;
        } else if (d.screen_type() == board::device::ScreenType::kRm69a10 && d.chip().gt9895 != nullptr)
            st = d.chip().gt9895->ReadTouchFrame(&f);
        uint32_t now = vmfd_millis();
        bool was = down;
        int why = 0;
        if (st == cpp_bus_driver::TouchReadStatus::kSuccess && f.contact_count > 0) {
            int x = f.contacts[0].x - INSET_Y, y = f.contacts[0].y - INSET_X;
            int pr = f.contacts[0].pressure;
            bool moved = x != last_x || y != last_y || pr != last_p;
            if (moved) shut = false;
            if (moved || !down) still_since = now;
            // A real finger never stays exactly still: the same spot and pressure for 0.6 s is a
            // report the chip keeps repeating after the lift.
            bool frozen = !hi8561 && !moved && now - still_since > 600;
            bool fresh = !frozen && !shut && (hi8561 || f.sequence != last_seq || moved);
            last_seq = f.sequence; last_x = x; last_y = y; last_p = pr;
            if (fresh) {
                seen = now;
                taskENTER_CRITICAL(&s_touch_lock);
                s_touch_x = (int16_t)LV_CLAMP(0, x, s_nat_w - 1);
                s_touch_y = (int16_t)LV_CLAMP(0, y, s_nat_h - 1);
                taskEXIT_CRITICAL(&s_touch_lock);
                down = true;
            } else if (down && (frozen || now - seen > 150)) {
                down = false;
                shut = true;
                why = 4;
            }
        } else if (st == cpp_bus_driver::TouchReadStatus::kNoData) {
            // The HI8561 is read as it is now: no contacts is no finger. The GT9895 reports events:
            // an event with no contacts is the lift; no event only means nothing new.
            if (hi8561 || f.event_flags != 0) { down = false; shut = false; why = 2; }
            else if (now - seen > 150) { down = false; why = 3; }
        } else if (now - seen > 150) {
            // A gesture-only frame, a bad report or a bus error: don't leave a press stuck.
            down = false;
            why = 3;
        }
        if (down != was) {
            taskENTER_CRITICAL(&s_touch_lock);
            if (down) s_touch_presses++;
            s_touch_down = down;
            s_touch_note = down ? 1 : why;
            taskEXIT_CRITICAL(&s_touch_lock);
        }
        vTaskDelay(pdMS_TO_TICKS(10));
    }
}

static void touch_cb(lv_indev_t *, lv_indev_data_t *data) {
    static uint32_t given;  // presses already given to the screen
    taskENTER_CRITICAL(&s_touch_lock);
    bool down = s_touch_down;
    uint32_t presses = s_touch_presses;
    lv_point_t p = {s_touch_x, s_touch_y};
    taskEXIT_CRITICAL(&s_touch_lock);
    // A press since the last read is given even if it has already ended; its release comes next.
    if (presses != given) {
        given = presses;
        down = true;
    }
    // The glass's own coordinates, less the inset: LVGL turns them to the landscape screen itself.
    data->point = p;
    data->state = down ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
}

static uint32_t tick_cb(void) { return vmfd_millis(); }

static void ui_task(void *) {
    auto &d = DeviceDriver::GetInstance();
    const auto &si = d.screen_info();
    lv_init();
    lv_tick_set_cb(tick_cb);

    // Native (portrait) size less the margin: landscape X runs along the glass's height.
    s_nat_w = si.width - 2 * INSET_Y;
    s_nat_h = si.height - 2 * INSET_X;
    s_disp = lv_display_create(s_nat_w, s_nat_h);
    lv_display_set_color_format(s_disp, LV_COLOR_FORMAT_RGB565);
    // A tenth of the screen per strip, in PSRAM; the second buffer takes each strip turned.
    size_t lines = si.height / 10;
    size_t bytes = (size_t)lv_draw_buf_width_to_stride(si.height, LV_COLOR_FORMAT_RGB565) * lines;
    size_t rot_bytes = (size_t)lv_draw_buf_width_to_stride(si.height, LV_COLOR_FORMAT_RGB565) * si.width;
    void *buf = heap_caps_malloc(bytes, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT | MALLOC_CAP_DMA);
    s_rot_buf = (uint8_t *)heap_caps_malloc(rot_bytes, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT | MALLOC_CAP_DMA);
    if (!buf || !s_rot_buf) printf("starscreen: out of memory for the draw buffers (%u + %u bytes)\n", (unsigned)bytes, (unsigned)rot_bytes);
    lv_display_set_buffers(s_disp, buf, NULL, bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
    lv_display_set_flush_cb(s_disp, flush_cb);
    // The margin stays black: clear the whole glass once, a band at a time, before the callbacks
    // (each band is copied before SendColorStreamCoordinate returns without them).
    {
        int band = 32;
        size_t bb = (size_t)si.width * band * 2;
        uint8_t *black = (uint8_t *)heap_caps_calloc(1, bb, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT | MALLOC_CAP_DMA);
        for (int y = 0; black && y < si.height; y += band) {
            int y2 = y + band < si.height ? y + band : si.height;
            if (d.screen_type() == board::device::ScreenType::kHi8561 && d.chip().hi8561 != nullptr)
                d.chip().hi8561->SendColorStreamCoordinate(0, y, si.width, y2, black);
            else if (d.screen_type() == board::device::ScreenType::kRm69a10 && d.chip().rm69a10 != nullptr)
                d.chip().rm69a10->SendColorStreamCoordinate(0, y, si.width, y2, black);
            vTaskDelay(1);
        }
        heap_caps_free(black);
    }
    if (d.bus().screen_mipi_bus != nullptr && d.bus().screen_mipi_bus->device_handle() != nullptr) {
        esp_lcd_dpi_panel_event_callbacks_t cbs = {};
        cbs.on_color_trans_done = trans_done_cb;
        s_dpi_ready = esp_lcd_dpi_panel_register_event_callbacks(d.bus().screen_mipi_bus->device_handle(), &cbs, s_disp) == ESP_OK;
    }
    // Landscape: the MFD's pages are laid out wide.
    lv_display_set_rotation(s_disp, LV_DISPLAY_ROTATION_90);

    lv_indev_t *indev = lv_indev_create();
    lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(indev, touch_cb);
    // Read 60 times a second (LVGL's default is 30).
    lv_timer_set_period(lv_indev_get_read_timer(indev), 16);
    xTaskCreatePinnedToCore(touch_task, "touch", 4096, NULL, 4, NULL, 0);

    int w = lv_display_get_horizontal_resolution(s_disp), h = lv_display_get_vertical_resolution(s_disp);
    printf("starscreen: %s screen %dx%d, drawing %dx%d, DPI callbacks %s\n", si.name ? si.name : "?", si.width, si.height, w, h,
           s_dpi_ready ? "on" : "off");
    vmfd_core_init(VMFD_LAYOUT_MFD, w, h, PANEL_NAME);
    printf("starscreen: core started\n");
    lv_refr_now(s_disp);
    printf("starscreen: first frame drawn\n");
    vmfd_board_set_brightness(vmfd_core_settings()->brightness ? vmfd_core_settings()->brightness : 80);

    uint8_t rx[512];
    for (;;) {
        int n;
        while ((n = uart_read_bytes(UART_NUM_0, rx, sizeof rx, 0)) > 0) vmfd_core_rx(rx, (size_t)n);
        while ((n = usb_serial_jtag_read_bytes(rx, sizeof rx, 0)) > 0) vmfd_core_rx(rx, (size_t)n);
        vmfd_core_tick();
        uint32_t t0 = vmfd_millis();
        lv_timer_handler();
        uint32_t took = vmfd_millis() - t0;
        // For the bridge's log: each touch, and a screen that takes long to draw.
        static uint32_t slowest, slow_at;
        if (took > slowest) slowest = took;
        if (vmfd_millis() - slow_at > 10000) {
            if (slowest > 200) printf("starscreen: slowest screen update in 10 s: %u ms\n", (unsigned)slowest);
            slowest = 0;
            slow_at = vmfd_millis();
        }
        int note = s_touch_note;
        if (note) {
            s_touch_note = 0;
            static const char *what[] = {"", "down", "up (lifted)", "up (no reports)", "up (stale report)"};
            printf("starscreen: touch %s at %d,%d\n", what[note], s_touch_x, s_touch_y);
        }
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

    // UART0 (P4.U), at the bridge's speed. printf goes through the same driver as the bridge's
    // messages, so log text never lands in the middle of one.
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
    auto &d = DeviceDriver::GetInstance();
    printf("starscreen: board init %s\n", d.InitMinimal() ? "ok" : "FAILED");
    printf("starscreen: screen init %s\n", d.InitScreen() ? "ok" : "FAILED");
    printf("starscreen: touch init %s\n", d.InitTouch() ? "ok" : "FAILED");
    printf("starscreen: backlight init %s\n", d.InitScreenBacklight() ? "ok" : "FAILED");
    if (d.screen_type() == board::device::ScreenType::kHi8561 && d.chip().hi8561 != nullptr) {
        d.chip().hi8561->SetSleep(false);
        d.chip().hi8561->SetScreenOff(false);
    } else if (d.screen_type() == board::device::ScreenType::kRm69a10 && d.chip().rm69a10 != nullptr) {
        d.chip().rm69a10->SetSleep(false);
        d.chip().rm69a10->SetScreenOff(false);
    }
    xTaskCreatePinnedToCore(ui_task, "ui", 24 * 1024, NULL, 3, NULL, 1);
}
