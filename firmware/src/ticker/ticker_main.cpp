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
                                VF_TICKER_8, VF_TICKER_9, VF_TICKER_10, VF_TICKER_AGE, VF_TICKER_PANELS, VF_TICKER_SPEED, VF_TICKER_BRIGHT, VF_TICKER_STYLE};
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
static int s_flip;              // the item on show in flip mode
static uint32_t s_flip_at;      // when it came up
static int s_flip_prev = -1;    // the one sliding away

static const uint16_t ITEM_F[] = {VF_TICKER_1, VF_TICKER_2, VF_TICKER_3, VF_TICKER_4, VF_TICKER_5,
                                  VF_TICKER_6, VF_TICKER_7, VF_TICKER_8, VF_TICKER_9, VF_TICKER_10};

static int load_items(Item *items, int scale) {
    int n = 0;
    for (int i = 0; i < 10; i++)
        if (make_item(vmfd_get_s(ITEM_F[i]), &items[n], scale)) n++;
    return n;
}

static void age_text(char *out, size_t n, bool short_form) {
    int age = vmfd_i(VF_TICKER_AGE, -1);
    if (age < 0) snprintf(out, n, "UEX");
    else if (short_form) snprintf(out, n, age < 60 ? "UEX %dM" : "UEX %dH", age < 60 ? age : age / 60);
    else snprintf(out, n, age < 60 ? "UEX AVG SELL %dM AGO" : "UEX AVG SELL %dH AGO", age < 60 ? age : age / 60);
}

// One part of an item at (x, y).
static int part(int x, int y, const Part &p, int scale) {
    text(x, y, p.t, scale, p.r, p.g, p.b);
    return text_w(p.t, scale);
}

// A row of items scrolling past at height y, `off` pixels along; the end runs into the start.
static void scroll_row(Item *items, int n, int y, int scale, int off) {
    int W = TICKER_W * s_panels, total = 0;
    for (int i = 0; i < n; i++) total += items[i].w;
    if (total <= 0) return;
    off %= total;
    int x = -off;
    for (int rep = 0; rep < 3 && x < W; rep++)
        for (int i = 0; i < n && x < W; i++) {
            int px = x;
            for (int k = 0; k < items[i].n; k++) px += part(px, y, items[i].p[k], scale) + 4 * scale;
            x += items[i].w;
        }
}

// Flip mode: one whole item, laid out for the width (dy slides it up or down).
static void flip_item(const Item &big, const Item &small, int dy) {
    int W = TICKER_W * s_panels;
    char age[24];
    const Part *code = &big.p[0], *price = &big.p[1];
    const Part *chg = big.n > 2 ? &big.p[2] : nullptr;
    int wc = text_w(code->t, 2), wp = text_w(price->t, 2), wg = chg ? text_w(chg->t, 2) : 0;
    if (wc + wp + wg + (chg ? 16 : 8) <= W) {
        // Everything big on one line (four panels), where it comes from below.
        int x = (W - (wc + wp + wg + (chg ? 16 : 8))) / 2;
        x += part(x, 3 + dy, *code, 2) + 8;
        x += part(x, 3 + dy, *price, 2) + 8;
        if (chg) part(x, 3 + dy, *chg, 2);
        age_text(age, sizeof age, text_w("UEX AVG SELL 99M AGO", 1) > W);
        text((W - text_w(age, 1)) / 2, 23 + dy, age, 1, 90, 120, 140);
    } else if (wc + wp + 8 <= W) {
        // Code and price big; below, the change and how old the prices are.
        int x = (W - (wc + wp + 8)) / 2;
        x += part(x, 3 + dy, *code, 2) + 8;
        part(x, 3 + dy, *price, 2);
        age_text(age, sizeof age, true);
        int wcs = chg ? text_w(small.p[2].t, 1) : 0, wa = text_w(age, 1);
        int bx = (W - (wcs + (chg ? 12 : 0) + wa)) / 2;
        if (chg) bx += part(bx, 23 + dy, small.p[2], 1) + 12;
        text(bx, 23 + dy, age, 1, 90, 120, 140);
    } else {
        // One panel: code and change small on top, the price big below.
        part(1, 1 + dy, small.p[0], 1);
        if (chg) part(W - text_w(small.p[2].t, 1), 1 + dy, small.p[2], 1);
        part((W - wp) / 2 + 1, 11 + dy, *price, 2);
    }
}

static void draw(void) {
    int W = TICKER_W * s_panels;
    Item big[10], small[10];
    int n = load_items(big, 2);
    load_items(small, 1);
    s_m->clearScreen();
    if (!n) {
        const char *m = vmfd_proto_welcomed() ? "WAITING FOR UEX" : "STARSCREEN";
        text((W - text_w(m, 1)) / 2, 8, m, 1, 120, 200, 220);
        const char *h = vmfd_proto_welcomed() ? "MARKET PRICES" : "PLUG INTO THE PC";
        text((W - text_w(h, 1)) / 2, 19, h, 1, 80, 110, 130);
        s_m->flipDMABuffer();
        return;
    }
    if (vmfd_i(VF_TICKER_STYLE, 0) == 1) {
        // Flip: each item for a few seconds, then the next slides up.
        int sp = vmfd_i(VF_TICKER_SPEED, 3);
        static const uint32_t HOLD[6] = {0, 9000, 7000, 5000, 4000, 3000};
        uint32_t now = millis(), hold = HOLD[sp < 1 ? 1 : sp > 5 ? 5 : sp];
        if (now - s_flip_at >= hold) {
            s_flip_prev = s_flip % n;
            s_flip = (s_flip + 1) % n;
            s_flip_at = now;
        }
        s_flip %= n;
        uint32_t t = now - s_flip_at;
        if (t < 350 && s_flip_prev >= 0 && s_flip_prev < n) {
            int dy = (int)(t * 32 / 350);
            flip_item(big[s_flip_prev], small[s_flip_prev], -dy);
            flip_item(big[s_flip], small[s_flip], 32 - dy);
        } else {
            flip_item(big[s_flip], small[s_flip], 0);
        }
    } else {
        // Scroll: the first half of the list big; the rest, and how old the prices are, small below.
        int top = n <= 3 ? n : (n + 1) / 2;
        scroll_row(big, top, 3, 2, s_scroll);
        Item low[11];
        int m = 0;
        for (int i = top; i < n; i++) low[m++] = small[i];
        Item &a = low[m++];
        a.n = 1;
        age_text(a.p[0].t, sizeof a.p[0].t, true);
        a.p[0].r = 90; a.p[0].g = 120; a.p[0].b = 140;
        a.w = text_w(a.p[0].t, 1) + 12;
        if (m == 1) text((W - text_w(a.p[0].t, 1)) / 2, 23, a.p[0].t, 1, 90, 120, 140);
        else scroll_row(low, m, 23, 1, s_scroll);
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
    if (vmfd_i(VF_TICKER_STYLE, 0) == 1) step_ms = 33;   // flip: smooth slides, no scrolling
    if (now - s_last_step >= step_ms) {
        s_last_step = now;
        s_scroll++;
        draw();
    }
}
#endif
