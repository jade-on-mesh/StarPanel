// Your own page (2.0): built in the app's page designer from any of the telemetry fields, sent
// by the bridge as up to 16 widgets on a grid of up to 6 x 6 cells, drawn in the panel's theme.
//
// Each widget arrives as "kind,field,x,y,w,h,lo,hi,warn,label[,action]":
//   R a readout (any field), D a dial, B a bar (numbers, lo to hi), C a chip (lit while the field
//   is on or not zero), K a button (presses `action`; lit from the field when one is given).
// `warn` (optional) turns a number's colour to warning at or above it. A last part "%" shows a
// 0..1 value as a percentage.
// A 4 MB board has just 3 MB for all of this: the code that lays pages out is built small there
// (the drawing in vmfd_ui.c and vmfd_ui_planet.c stays fast).
#ifdef VMFD_TIGHT_FLASH
#pragma GCC optimize("Os")
#endif
#include "vmfd_ui_int.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MINE_MAX 16

typedef struct {
    char kind;
    uint16_t field;
    uint8_t type;
    int x, y, w, h;
    float lo, hi, warn;
    bool has_warn;
    char label[24];
    char action[40];
    bool pct;
    lv_obj_t *obj;
} mine_w_t;

static mine_w_t *s_w;   // MINE_MAX of them, from the heap when the page is first built (not static RAM: the CYDs have none to spare)
static int s_n;
static int32_t s_built_rev = -1;

bool ui_mine_present(void) {
    const char *n = vmfd_get_s(VF_CPAGE_NAME);
    return n && *n;
}

const char *ui_mine_title(void) {
    const char *n = vmfd_get_s(VF_CPAGE_NAME);
    return n && *n ? n : "Custom page";
}

static uint8_t field_type(uint16_t id) {
    for (int i = 0; i < VMFD_FIELD_COUNT; i++)
        if (VMFD_FIELDS[i].id == id) return VMFD_FIELDS[i].type;
    return 0;
}

// Splits "a,b,c" in place; returns the number of parts (empty parts kept).
static int split(char *s, char **parts, int max) {
    int n = 0;
    parts[n++] = s;
    for (char *p = s; *p && n < max; p++)
        if (*p == ',') { *p = 0; parts[n++] = p + 1; }
    return n;
}

// A small dial's number in a font that fits inside its ring.
static void labels_font(lv_obj_t *o, const lv_font_t *f) {
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) {
        lv_obj_t *c = lv_obj_get_child(o, (int32_t)i);
        if (lv_obj_check_type(c, &lv_label_class)) lv_obj_set_style_text_font(c, f, 0);
        labels_font(c, f);
    }
}

static bool parse(const char *src, mine_w_t *w) {
    char buf[72];
    snprintf(buf, sizeof buf, "%s", src);
    char *p[12];
    int n = split(buf, p, 12);
    if (n < 10 || !p[0][0]) return false;
    memset(w, 0, sizeof *w);
    w->kind = p[0][0];
    w->field = (uint16_t)strtoul(p[1], NULL, 16);
    w->type = w->field ? field_type(w->field) : 0;
    w->x = atoi(p[2]); w->y = atoi(p[3]); w->w = atoi(p[4]); w->h = atoi(p[5]);
    w->lo = (float)atof(p[6]); w->hi = (float)atof(p[7]);
    if (!(w->hi > w->lo)) w->hi = w->lo + 1;
    w->has_warn = p[8][0] != 0;
    w->warn = (float)atof(p[8]);
    snprintf(w->label, sizeof w->label, "%s", p[9]);
    if (n > 10) snprintf(w->action, sizeof w->action, "%s", p[10]);
    w->pct = n > 11 && p[11][0] == '%';
    if (w->w < 1) w->w = 1;
    if (w->h < 1) w->h = 1;
    return strchr("RDBCK", w->kind) != NULL && (w->kind == 'K' ? w->action[0] != 0 : w->type != 0);
}

// The field's value as a number (bools 0/1), if it has one now.
__attribute__((noinline)) static bool num(const mine_w_t *w, float *out) {
    switch (w->type) {
        case VT_F32: return vmfd_get_f(w->field, out);
        case VT_BOOL: case VT_U8: case VT_I32: {
            int32_t v;
            if (!vmfd_get_i(w->field, &v)) return false;
            *out = (float)v;
            return true;
        }
        default: return false;
    }
}

__attribute__((noinline)) static void text_of(const mine_w_t *w, char *b, size_t n) {
    float v;
    if (w->type == VT_STR) {
        const char *s = vmfd_get_s(w->field);
        snprintf(b, n, "%s", s && *s ? s : "--");
    } else if (w->type == VT_BOOL) {
        bool on;
        snprintf(b, n, "%s", vmfd_get_b(w->field, &on) ? (on ? "ON" : "OFF") : "--");
    } else if (num(w, &v) && w->pct) {
        snprintf(b, n, "%ld%%", lroundf(v * 100));
    } else if (num(w, &v)) {
        if (w->type == VT_F32 && fabsf(v) < 100) snprintf(b, n, "%.1f", v);
        else ui_fmt_thousands(b, n, (long long)lroundf(v));
    } else {
        snprintf(b, n, "--");
    }
}

__attribute__((noinline)) static int sev_of(const mine_w_t *w) {
    float v;
    if (!num(w, &v)) return SEV_NONE;
    return w->has_warn && v >= w->warn ? SEV_WARNING : SEV_OK;
}

void ui_mine_build(lv_obj_t *content, lv_obj_t *rail) {
    s_n = 0;
    if (!s_w && !(s_w = calloc(MINE_MAX, sizeof *s_w))) return;
    lv_obj_set_layout(content, LV_LAYOUT_NONE);
    s_built_rev = 0;   // as the update reads it when there's none (never a rebuild loop)
    vmfd_get_i(VF_CPAGE_REV, &s_built_rev);
    int32_t grid = 0x33;
    vmfd_get_i(VF_CPAGE_GRID, &grid);
    int cols = grid & 15, rows = (grid >> 4) & 15;
    if (cols < 1 || cols > 6) cols = 3;
    if (rows < 1 || rows > 6) rows = 3;
    lv_obj_update_layout(content);
    int cw = lv_obj_get_content_width(content), ch = lv_obj_get_content_height(content);
    int gap = g_compact ? 4 : UI_PAD;
    int cell_w = (cw - gap * (cols - 1)) / cols, cell_h = (ch - gap * (rows - 1)) / rows;
    if (!ui_mine_present()) {
        ui_label(content, F.body, T->dim, "Make a page of your own in the StarScreen app: Panels › Page designer.");
        return;
    }
    for (int i = 0; i < MINE_MAX; i++) {
        const char *src = vmfd_get_s((uint16_t)(VF_CPAGE_W0 + i));
        mine_w_t w;
        if (!src || !*src || !parse(src, &w)) continue;
        if (w.x < 0 || w.y < 0 || w.x >= cols || w.y >= rows) continue;
        if (w.x + w.w > cols) w.w = cols - w.x;
        if (w.y + w.h > rows) w.h = rows - w.y;
        int px = w.x * (cell_w + gap), py = w.y * (cell_h + gap);
        int pw = w.w * cell_w + (w.w - 1) * gap, ph = w.h * cell_h + (w.h - 1) * gap;
        if (w.kind == 'K') {
            // Buttons stand on the page itself (the rail keeps the page's usual ones).
            lv_obj_t *b = ui_action_btn(content, w.label[0] ? w.label : w.action, w.action, NULL, BTN_TAP);
            lv_obj_set_pos(b, px, py);
            lv_obj_set_size(b, pw, ph);
            w.obj = b;
        } else {
            lv_obj_t *cell = ui_box(content);
            lv_obj_set_pos(cell, px, py);
            lv_obj_set_size(cell, pw, ph);
            lv_obj_t *p = ui_panel(cell, w.kind == 'C' ? NULL : w.label);
            lv_obj_set_size(lv_obj_get_parent(p), LV_PCT(100), LV_PCT(100));   // the panel fills its cells
            lv_obj_set_flex_align(p, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
            switch (w.kind) {
                case 'D': {
                    int side = pw < ph ? pw : ph;
                    side -= g_compact ? 20 : 34;
                    if (side < 40) side = 40;
                    int gs = T->gauge == VT_GAUGE_BAR ? VT_GAUGE_ARC : T->gauge;
                    w.obj = ui_gauge(p, gs, NULL, "", w.lo, w.hi, side);
                    if (side < 150) labels_font(w.obj, side < 70 ? F.small : side < 110 ? F.label : F.value);
                    break;
                }
                case 'B':
                    w.obj = ui_barrow(p, "");   // the panel's title already names it
                    lv_obj_set_width(w.obj, LV_PCT(100));
                    break;
                case 'C':
                    w.obj = ui_chip(p, w.label[0] ? w.label : "--");
                    break;
                default: {
                    const lv_font_t *f = ph > (g_compact ? 70 : 110) && pw > (g_compact ? 90 : 150) ? F.big : F.value;
                    w.obj = ui_readout(p, NULL, f);
                    break;
                }
            }
        }
        s_w[s_n++] = w;
    }
    (void)rail;
}

// One widget's value. (Kept apart from the loop: the ESP32 compiler trips over it inlined.)
__attribute__((noinline)) static void update_one(mine_w_t *w) {
    char b[64];
    float v = 0;
    bool has = num(w, &v);
    int sev = sev_of(w);
    if (w->kind == 'K') { ui_action_btn_update(w->obj); return; }
    if (w->kind == 'C') {
        bool lit;
        if (w->type == VT_STR) { const char *s = vmfd_get_s(w->field); lit = s && *s; }
        else lit = has && v != 0;
        ui_chip_set(w->obj, w->label[0] ? w->label : "--", lit ? (w->has_warn ? SEV_WARNING : SEV_GOOD) : SEV_NONE);
        return;
    }
    text_of(w, b, sizeof b);
    if (w->kind == 'D') {
        ui_gauge_set(w->obj, has ? v : w->lo, b, sev);
    } else if (w->kind == 'B') {
        float r = has ? (v - w->lo) / (w->hi - w->lo) : 0;
        if (r < 0) r = 0;
        if (r > 1) r = 1;
        ui_barrow_set(w->obj, r, b, sev);
    } else {
        ui_readout_set(w->obj, b, sev);
    }
}

void ui_mine_update(void) {
    // Changed in the app: built again (on the next pass, not while drawing).
    int32_t rev = 0;
    vmfd_get_i(VF_CPAGE_REV, &rev);
    if (rev != s_built_rev) {
        s_built_rev = rev;
        ui_rebuild_soon();
        return;
    }
    for (int i = 0; i < s_n; i++) {
        mine_w_t *w = &s_w[i];
        if (w->obj && lv_obj_is_valid(w->obj)) update_one(w);
    }
}
