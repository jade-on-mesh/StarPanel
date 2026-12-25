// StarScreen LED ticker: UEX market prices scrolling on HUB75 RGB LED matrix panels (64x32 each,
// chained), driven by an ESP32-S3. Built only in the "ticker" environments (VMFD_TICKER).
// Unofficial and independent; not endorsed or supported by Cloud Imperium Games.
//
// It talks to the StarScreen bridge over USB like the panels do (the same protocol): the bridge
// sends the ticker_* fields (protocol/fields.def) and this draws them. The matrix driver is
// ESP32-HUB75-MatrixPanel-DMA (MIT licence, github.com/mrcodetastic/ESP32-HUB75-MatrixPanel-DMA),
// built without Adafruit GFX; the letters are StarScreen's own 5x7 font (tick_font.h).
#ifdef VMFD_TICKER
#include <Arduino.h>
#include <Preferences.h>
#include <ESP32-HUB75-MatrixPanel-I2S-DMA.h>

extern "C" {
#include "vmfd_core.h"
#include "vmfd_internal.h"
#include "vmfd_fields.h"
}
#include "tick_font.h"

#ifndef TICKER_W
#define TICKER_W 64
#endif
#ifndef TICKER_H
#define TICKER_H 32
#endif

static MatrixPanel_I2S_DMA *s_m;
static int s_panels = 1;
static Preferences s_prefs;

// ---- What the protocol core asks of a board (the ticker has no screen UI) -------------------------

extern "C" void vmfd_port_write(const uint8_t *data, size_t len) { Serial.write(data, len); }
extern "C" uint32_t vmfd_millis(void) { return millis(); }
extern "C" const char *vmfd_board_id(void) { return TICKER_BOARD_ID; }
extern "C" bool vmfd_board_load_settings(vmfd_settings_t *s) { (void)s; return false; }
extern "C" void vmfd_board_save_settings(const vmfd_settings_t *s) { (void)s; }
extern "C" void vmfd_board_set_brightness(uint8_t pct) { (void)pct; }
extern "C" void vmfd_audio_stream(const uint8_t *b, size_t n) { (void)b; (void)n; }
extern "C" void vmfd_ui_init(vmfd_layout_t layout, int w, int h) { (void)layout; (void)w; (void)h; }
extern "C" void vmfd_ui_set_board_layout(vmfd_layout_t layout) { (void)layout; }
extern "C" vmfd_layout_t vmfd_role_layout(uint8_t role, vmfd_layout_t board) { (void)role; return board; }
extern "C" uint8_t vmfd_layout_kind(vmfd_layout_t layout) { (void)layout; return 5; }
extern "C" void vmfd_ui_tick(void) {}
static vmfd_settings_t s_settings;
extern "C" vmfd_settings_t *vmfd_core_settings(void) { return &s_settings; }
extern "C" void vmfd_ui_setting(uint8_t key, uint8_t value) { (void)key; (void)value; }
extern "C" void vmfd_ui_on_event(uint8_t e) { (void)e; }
extern "C" void vmfd_ui_on_action_result(uint8_t r, uint8_t s) { (void)r; (void)s; }
extern "C" void vmfd_ui_on_page(const char *n) { (void)n; }
extern "C" void vmfd_ui_on_page_auto(const char *n, const char *w) { (void)n; (void)w; }

static const uint16_t SUBS[] = {VF_TICKER_1, VF_TICKER_2, VF_TICKER_3, VF_TICKER_4, VF_TICKER_5, VF_TICKER_6, VF_TICKER_7,
                                VF_TICKER_8, VF_TICKER_9, VF_TICKER_10, VF_TICKER_AGE, VF_TICKER_PANELS, VF_TICKER_SPEED, VF_TICKER_BRIGHT};
extern "C" const uint16_t *vmfd_ui_subscriptions(vmfd_layout_t layout, int *count) {
    (void)layout;
    *count = (int)(sizeof SUBS / sizeof SUBS[0]);
    return SUBS;
}

// ---- Drawing ---------------------------------------------------------------------------------------

static const TickGlyph *glyph(char c) {
    if (c >= 'a' && c <= 'z' && c != 'k' && c != 'v') c = (char)(c - 32);
    for (const auto &g : TICK_FONT)
        if (g.c == c) return &g;
    return nullptr;
}

// Width in pixels of text at a scale (5 columns + 1 gap per letter).
static int text_w(const char *t, int scale) { return (int)strlen(t) * 6 * scale; }

// Draws text with its top-left at (x, y); only what lands on the matrix.
static void text(int x, int y, const char *t, int scale, uint8_t r, uint8_t g, uint8_t b) {
    int W = TICKER_W * s_panels;
    for (; *t; t++, x += 6 * scale) {
        if (x >= W) return;
        if (x + 5 * scale < 0) continue;
        const TickGlyph *gl = glyph(*t);
        if (!gl) continue;
        for (int row = 0; row < 7; row++)
            for (int col = 0; col < 5; col++)
                if (gl->rows[row] & (0x10 >> col))
                    for (int dy = 0; dy < scale; dy++)
                        for (int dx = 0; dx < scale; dx++) {
                            int px = x + col * scale + dx, py = y + row * scale + dy;
                            if (px >= 0 && px < W && py >= 0 && py < TICKER_H) s_m->drawPixelRGB888(px, py, r, g, b);
                        }
    }
}

// One ticker item, laid out as coloured parts.
struct Part { char t[16]; uint8_t r, g, b; };
struct Item { Part p[3]; int n; int w; };

static void price_text(char *out, size_t n, long v) {
    if (v >= 1000000) snprintf(out, n, "%.2fM", v / 1e6);
    else if (v >= 100000) snprintf(out, n, "%.0fk", v / 1e3);
    else if (v >= 10000) snprintf(out, n, "%.1fk", v / 1e3);
    else snprintf(out, n, "%ld", v);
}

// "QUAN|150882|-2.1" → QUAN (amber) 151k (white) v2.1% (red).
static bool make_item(const char *s, Item *it, int scale) {
    if (!s || !*s) return false;
    char code[12] = "", price[16] = "", ch[12] = "";
    const char *a = strchr(s, '|');
    if (!a) return false;
    const char *b = strchr(a + 1, '|');
    snprintf(code, sizeof code, "%.*s", (int)(a - s), s);
    long v = atol(a + 1);
    price_text(price, sizeof price, v);
    if (b && b[1]) {
        float c = atof(b + 1);
        snprintf(ch, sizeof ch, "%c%.1f%%", c >= 0 ? '^' : 'v', fabsf(c));
    }
    it->n = 0;
    auto add = [&](const char *t, uint8_t r, uint8_t g, uint8_t bl) {
        Part &p = it->p[it->n++];
        snprintf(p.t, sizeof p.t, "%s", t);
        p.r = r; p.g = g; p.b = bl;
    };
    add(code, 255, 166, 40);
    add(price, 235, 240, 245);
    if (*ch) {
        float c = atof(b + 1);
        if (fabsf(c) < 0.05f) add(ch, 140, 150, 160);
        else if (c > 0) add(ch, 60, 230, 110);
        else add(ch, 255, 70, 60);
    }
    it->w = 0;
    for (int i = 0; i < it->n; i++) it->w += text_w(it->p[i].t, scale) + (i ? 4 * scale : 0);
    it->w += 12 * scale;   // the gap before the next item
    return true;
}

static int s_scroll;
static uint32_t s_last_step;

static void draw(void) {
    int W = TICKER_W * s_panels;
    const int scale = 2;
    static const uint16_t F[] = {VF_TICKER_1, VF_TICKER_2, VF_TICKER_3, VF_TICKER_4, VF_TICKER_5,
                                 VF_TICKER_6, VF_TICKER_7, VF_TICKER_8, VF_TICKER_9, VF_TICKER_10};
    Item items[10];
    int n = 0, total = 0;
    for (int i = 0; i < 10; i++)
        if (make_item(vmfd_get_s(F[i]), &items[n], scale)) total += items[n++].w;
    s_m->clearScreen();
    if (!n) {
        const char *m = vmfd_proto_welcomed() ? "WAITING FOR UEX" : "STARSCREEN";
        text((W - text_w(m, 1)) / 2, 8, m, 1, 120, 200, 220);
        const char *h = vmfd_proto_welcomed() ? "MARKET PRICES" : "PLUG INTO THE PC";
        text((W - text_w(h, 1)) / 2, 19, h, 1, 80, 110, 130);
    } else {
        if (s_scroll >= total) s_scroll -= total;
        // The row of items, drawn twice so the end runs into the start.
        int x = -s_scroll;
        for (int rep = 0; rep < 2 && x < W; rep++)
            for (int i = 0; i < n && x < W; i++) {
                int px = x;
                for (int k = 0; k < items[i].n; k++) {
                    text(px, 3, items[i].p[k].t, scale, items[i].p[k].r, items[i].p[k].g, items[i].p[k].b);
                    px += text_w(items[i].p[k].t, scale) + 4 * scale;
                }
                x += items[i].w;
            }
        // Below: where the prices come from and how old they are.
        char foot[32];
        int age = vmfd_i(VF_TICKER_AGE, -1);
        if (age < 0) snprintf(foot, sizeof foot, "UEX");
        else if (age < 60) snprintf(foot, sizeof foot, "UEX AVG SELL %dM AGO", age);
        else snprintf(foot, sizeof foot, "UEX AVG SELL %dH AGO", age / 60);
        if (text_w(foot, 1) > W) snprintf(foot, sizeof foot, age < 0 ? "UEX" : (age < 60 ? "UEX %dM" : "UEX %dH"), age < 60 ? age : age / 60);
        text((W - text_w(foot, 1)) / 2, 23, foot, 1, 90, 120, 140);
    }
    s_m->flipDMABuffer();
}

static void start_matrix(int panels) {
    HUB75_I2S_CFG cfg(TICKER_W, TICKER_H, panels);
#ifdef TICKER_PIN_E
    cfg.gpio.e = TICKER_PIN_E;
#endif
    cfg.double_buff = true;
    cfg.clkphase = false;   // what Waveshare's P2.5 panels need
    s_m = new MatrixPanel_I2S_DMA(cfg);
    if (!s_m->begin()) {
        Serial.println("ticker: the matrix didn't start");
    }
    s_m->setBrightness8(100);
    s_m->clearScreen();
}

void setup() {
    Serial.setRxBufferSize(4096);
    Serial.begin(921600);
    Serial.setTxTimeoutMs(0);
    s_prefs.begin("ticker", false);
    s_panels = s_prefs.getUChar("panels", 1);
    if (s_panels < 1 || s_panels > 4) s_panels = 1;
    start_matrix(s_panels);
    vmfd_proto_init(5, "ticker", SUBS, (int)(sizeof SUBS / sizeof SUBS[0]));
}

void loop() {
    static uint8_t buf[1024];
    int n;
    while ((n = Serial.available()) > 0) {
        if (n > (int)sizeof buf) n = sizeof buf;
        n = Serial.readBytes(buf, n);
        vmfd_core_rx(buf, (size_t)n);
    }
    vmfd_proto_tick();

    // How many panels the app says are chained: a change restarts with the new width.
    int want = vmfd_i(VF_TICKER_PANELS, 0);
    if (want >= 1 && want <= 4 && want != s_panels) {
        s_prefs.putUChar("panels", (uint8_t)want);
        delay(50);
        ESP.restart();
    }
    static int bright = -1;
    int b = vmfd_i(VF_TICKER_BRIGHT, 40);
    if (b != bright) {
        bright = b;
        s_m->setBrightness8((uint8_t)(b * 255 / 100));
    }
    // Scroll: 1 slow (25 px/s) .. 5 fast (90 px/s), one pixel a step.
    int sp = vmfd_i(VF_TICKER_SPEED, 3);
    if (sp < 1) sp = 1;
    if (sp > 5) sp = 5;
    uint32_t step_ms = 1000 / (uint32_t)(25 + (sp - 1) * 16);
    uint32_t now = millis();
    if (now - s_last_step >= step_ms) {
        s_last_step = now;
        s_scroll++;
        draw();
    }
}
#endif
