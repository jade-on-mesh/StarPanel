// Screen effects: each maker's power-up sequence, page transitions, damage glitches, the EMP
// blackout, a dark screen when the ship's power is off, and "offline" veils over pages whose
// system has no power. Plus the sounds that go with them and with the ship's alerts.
//
// Everything draws on one layer above the UI (lv_layer_top) and never takes touches, so the panel
// stays usable under any effect. Effects are cheap on purpose: covers are solid rectangles that
// shrink (only the uncovered strip redraws), glitch bars are small objects.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vmfd_audio.h"
#include "vmfd_ui_int.h"
#include "vmfd_line.h"

enum { BOOT_CRT, BOOT_SWEEP, BOOT_TEXT, BOOT_HOLO, BOOT_LCARS, BOOT_LOGO };
enum { TR_NONE, TR_CHEVRON, TR_ROLL, TR_SHUTTER, TR_IRIS, TR_FADE, TR_LCARS };
enum { M_IDLE, M_BOOT, M_EMP, M_OFF, M_TRANS, M_FLASH, M_SPLASH, M_TUNNEL };

typedef struct {
    const char *code;
    uint8_t profile, boot, trans;
} fx_style_t;

static const fx_style_t STYLES[] = {
    {"DRAK", VMFD_PROF_DRAKE, BOOT_CRT, TR_ROLL},       {"ORIG", VMFD_PROF_ORIGIN, BOOT_SWEEP, TR_CHEVRON},
    {"AEGS", VMFD_PROF_AEGIS, BOOT_TEXT, TR_SHUTTER},   {"ANVL", VMFD_PROF_ANVIL, BOOT_TEXT, TR_SHUTTER},
    {"RSI", VMFD_PROF_RSI, BOOT_SWEEP, TR_FADE},        {"RSIZ", VMFD_PROF_RSI, BOOT_SWEEP, TR_FADE},
    {"MISC", VMFD_PROF_MISC, BOOT_TEXT, TR_FADE},       {"CRUS", VMFD_PROF_CRUSADER, BOOT_SWEEP, TR_FADE},
    {"ARGO", VMFD_PROF_ARGO, BOOT_TEXT, TR_SHUTTER},    {"CNOU", VMFD_PROF_DRAKE, BOOT_CRT, TR_ROLL},
    {"BANU", VMFD_PROF_BANU, BOOT_HOLO, TR_IRIS},       {"XIAN", VMFD_PROF_AOPOA, BOOT_HOLO, TR_IRIS},
    {"GAMA", VMFD_PROF_AOPOA, BOOT_HOLO, TR_IRIS},      {"GRIN", VMFD_PROF_ARGO, BOOT_TEXT, TR_SHUTTER},
    {"GREY", VMFD_PROF_GREYS, BOOT_CRT, TR_ROLL},       {"KRIG", VMFD_PROF_ANVIL, BOOT_TEXT, TR_SHUTTER},
    {"VNCL", VMFD_PROF_VANDUUL, BOOT_HOLO, TR_IRIS},    {"ESPR", VMFD_PROF_ESPERIA, BOOT_HOLO, TR_IRIS},
    {"TMBL", VMFD_PROF_ARGO, BOOT_TEXT, TR_SHUTTER},    {"RACE", VMFD_PROF_CRUSADER, BOOT_SWEEP, TR_IRIS},
    {"TRIP", VMFD_PROF_TRIP, BOOT_LCARS, TR_LCARS},     {"GLASS", VMFD_PROF_DEFAULT, BOOT_SWEEP, TR_FADE},
    {"STEAM", VMFD_PROF_RETRO, BOOT_CRT, TR_FADE},      {"PHOS", VMFD_PROF_RETRO, BOOT_CRT, TR_ROLL},
    {"VECT", VMFD_PROF_RETRO, BOOT_CRT, TR_ROLL},       {"NIGHT", VMFD_PROF_DEFAULT, BOOT_SWEEP, TR_FADE},
    {"HIVIS", VMFD_PROF_DEFAULT, BOOT_SWEEP, TR_NONE},
};

static fx_style_t style(void) {
    // The boot logo (set in the app's Theme designer): bit 0 on your own theme, bit 1 on every
    // theme. A maker's theme keeps its own power-up unless there's a logo or words to show.
    int boot = vmfd_i(VF_UTHEME_BOOT, 0);
    bool mine = !strcmp(T->code, "USER");
    const char *words = vmfd_get_s(VF_UTHEME_BOOT_TEXT);
    bool logo = (boot & (mine ? 1 : 2)) && (mine || vmfd_planet(8, NULL) || (words && *words));
    fx_style_t d = {"", VMFD_PROF_DEFAULT, BOOT_SWEEP, TR_FADE};
    for (size_t i = 0; i < sizeof STYLES / sizeof STYLES[0]; i++)
        if (!strcmp(STYLES[i].code, T->code)) { d = STYLES[i]; break; }
    if (logo) d.boot = BOOT_LOGO;
    return d;
}

int fx_sound_profile(void) { return style().profile; }

#define BARS 7
static lv_obj_t *s_full, *s_veil, *s_veil_label, *s_bars[BARS];
static lv_obj_t *s_content_ref;
static int s_mode = M_IDLE;
static uint32_t s_t0, s_dur;
static int s_trans_style;
static lv_area_t s_trans_area;
static uint32_t s_rng = 0x1234567u;
static char s_boot_lines[6][40];
static int s_boot_nlines;
static bool s_forced;   // a test hook froze the effect at a set progress
static float s_forced_p;

static uint32_t rnd(void) {
    s_rng ^= s_rng << 13;
    s_rng ^= s_rng >> 17;
    s_rng ^= s_rng << 5;
    return s_rng;
}

static bool fx_on(void) { return g_settings.effects != 0; }

static float progress(void) {
    if (s_forced) return s_forced_p;
    if (!s_dur) return 1;
    float p = (float)(vmfd_millis() - s_t0) / (float)s_dur;
    return p < 0 ? 0 : p > 1 ? 1 : p;
}

static void fill(lv_layer_t *layer, int x1, int y1, int x2, int y2, uint32_t col, lv_opa_t opa) {
    if (x2 < x1 || y2 < y1 || opa == 0) return;
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = C(col);
    d.bg_opa = opa;
    d.radius = 0;
    lv_area_t a = {x1, y1, x2, y2};
    lv_draw_rect(layer, &d, &a);
}

static void tri(lv_layer_t *layer, float x1, float y1, float x2, float y2, float x3, float y3, uint32_t col, lv_opa_t opa) {
    lv_draw_triangle_dsc_t d;
    lv_draw_triangle_dsc_init(&d);
    d.bg_color = C(col);
    d.bg_opa = opa;
    d.p[0].x = x1; d.p[0].y = y1;
    d.p[1].x = x2; d.p[1].y = y2;
    d.p[2].x = x3; d.p[2].y = y3;
    lv_draw_triangle(layer, &d);
}

static void text(lv_layer_t *layer, int x, int y, const char *t, uint32_t col, lv_opa_t opa, const lv_font_t *font) {
    lv_draw_label_dsc_t d;
    lv_draw_label_dsc_init(&d);
    d.font = font;
    d.color = C(col);
    d.opa = opa;
    d.text = t;
    d.text_local = 1;
    lv_area_t a = {x, y, x + g_w, y + lv_font_get_line_height(font)};
    lv_draw_label(layer, &d, &a);
}

static void text_centered(lv_layer_t *layer, const lv_area_t *box, const char *t, uint32_t col, lv_opa_t opa, const lv_font_t *font) {
    lv_point_t sz;
    lv_text_get_size(&sz, t, font, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
    int x = (box->x1 + box->x2) / 2 - sz.x / 2, y = (box->y1 + box->y2) / 2 - sz.y / 2;
    text(layer, x, y, t, col, opa, font);
}

// The area outside an octagon centred in `a`, with half-size r: four rectangles and four corners.
static void outside_octagon(lv_layer_t *layer, const lv_area_t *a, float rx, float ry, uint32_t col) {
    float cx = (a->x1 + a->x2) / 2.0f, cy = (a->y1 + a->y2) / 2.0f;
    float c = (rx < ry ? rx : ry) * 0.42f;   // corner cut
    int l = (int)(cx - rx), r = (int)(cx + rx), t = (int)(cy - ry), b = (int)(cy + ry);
    fill(layer, a->x1, a->y1, a->x2, t, col, LV_OPA_COVER);
    fill(layer, a->x1, b, a->x2, a->y2, col, LV_OPA_COVER);
    fill(layer, a->x1, t, l, b, col, LV_OPA_COVER);
    fill(layer, r, t, a->x2, b, col, LV_OPA_COVER);
    tri(layer, l, t, l + c, t, l, t + c, col, LV_OPA_COVER);
    tri(layer, r, t, r - c, t, r, t + c, col, LV_OPA_COVER);
    tri(layer, l, b, l + c, b, l, b - c, col, LV_OPA_COVER);
    tri(layer, r, b, r - c, b, r, b - c, col, LV_OPA_COVER);
}

static float ease(float p);

static void draw_boot(lv_layer_t *layer, float p) {
    lv_area_t s = {0, 0, g_w - 1, g_h - 1};
    int w = g_w, h = g_h, cx = w / 2, cy = h / 2;
    uint32_t black = 0x000000, glow = T->accent, bright = T->text;
    switch (style().boot) {
        case BOOT_CRT: {
            // A dot grows into a line, the line opens into the picture, then the screen settles.
            if (p < 0.12f) {
                float q = p / 0.12f;
                fill(layer, 0, 0, w - 1, h - 1, black, LV_OPA_COVER);
                int half = (int)(q * w / 2);
                fill(layer, cx - half, cy - 1, cx + half, cy + 1, bright, LV_OPA_COVER);
                fill(layer, cx - half, cy - 4, cx + half, cy + 4, glow, LV_OPA_30);
            } else if (p < 0.45f) {
                float q = (p - 0.12f) / 0.33f;
                q = q * q * (3 - 2 * q);
                int half = (int)(2 + q * h / 2);
                fill(layer, 0, 0, w - 1, cy - half, black, LV_OPA_COVER);
                fill(layer, 0, cy + half, w - 1, h - 1, black, LV_OPA_COVER);
                fill(layer, 0, cy - half, w - 1, cy + half, bright, (lv_opa_t)(LV_OPA_60 * (1 - q)));
                fill(layer, 0, cy - half - 2, w - 1, cy - half, glow, LV_OPA_80);
                fill(layer, 0, cy + half, w - 1, cy + half + 2, glow, LV_OPA_80);
            } else {
                float q = (p - 0.45f) / 0.55f;
                // Phosphor settling: dark bands drift down and fade.
                lv_opa_t o = (lv_opa_t)(LV_OPA_50 * (1 - q));
                int off = (int)(q * 60) % 12;
                for (int y = off; y < h; y += 12) fill(layer, 0, y, w - 1, y + 3, black, o);
                if (q < 0.5f) fill(layer, 0, 0, w - 1, h - 1, glow, (lv_opa_t)(LV_OPA_20 * (1 - q * 2)));
            }
            break;
        }
        case BOOT_SWEEP: {
            // A bright edge sweeps across, revealing the screen behind it.
            float q = p < 0.75f ? p / 0.75f : 1;
            q = q * q * (3 - 2 * q);
            int x = (int)(q * (w + 40)) - 20;
            fill(layer, x + 10, 0, w - 1, h - 1, black, LV_OPA_COVER);
            fill(layer, x - 2, 0, x + 2, h - 1, bright, LV_OPA_90);
            fill(layer, x - 12, 0, x + 10, h - 1, glow, LV_OPA_30);
            fill(layer, x - 40, 0, x - 12, h - 1, glow, LV_OPA_10);
            if (p > 0.75f) fill(layer, 0, 0, w - 1, h - 1, glow, (lv_opa_t)(LV_OPA_20 * (1 - (p - 0.75f) / 0.25f)));
            break;
        }
        case BOOT_TEXT: {
            // A self-test printout, then the page wipes in from the top.
            const lv_font_t *f = g_compact ? F.small : F.label;
            int lh = lv_font_get_line_height(f) + 2;
            if (p < 0.7f) {
                fill(layer, 0, 0, w - 1, h - 1, black, LV_OPA_COVER);
                int shown = (int)(p / 0.7f * (s_boot_nlines + 1));
                int y = h / 6;
                for (int i = 0; i < s_boot_nlines && i < shown; i++, y += lh) text(layer, w / 10, y, s_boot_lines[i], i == 0 ? bright : glow, LV_OPA_COVER, f);
                if (((vmfd_millis() / 250) & 1) || s_forced) fill(layer, w / 10, y + 2, w / 10 + lh / 2, y + lh - 2, glow, LV_OPA_COVER);
            } else {
                float q = (p - 0.7f) / 0.3f;
                int y = (int)(q * h);
                fill(layer, 0, y, w - 1, h - 1, black, LV_OPA_COVER);
                fill(layer, 0, y - 2, w - 1, y, glow, LV_OPA_COVER);
            }
            break;
        }
        case BOOT_LOGO: {
            // The logo (see-through: RGB565A8) fades in on the theme's ground, holds, then the whole
            // veil fades away to the page.
            float veil = p < 0.75f ? 1 : 1 - ease((p - 0.75f) / 0.25f);
            float in = p < 0.08f ? 0 : p < 0.45f ? ease((p - 0.08f) / 0.37f) : 1;
            fill(layer, 0, 0, w - 1, h - 1, T->bg, (lv_opa_t)(255 * veil));
            lv_opa_t o = (lv_opa_t)(255 * veil * in);
            // The words under it: only those set in the app (none: the logo alone).
            const char *cap = vmfd_get_s(VF_UTHEME_BOOT_TEXT);
            if (!cap) cap = "";
            const lv_font_t *cf = g_compact ? F.label : F.value;
            int lh = lv_font_get_line_height(cf);
            vmfd_planet_t pp;
            if (vmfd_planet(8, &pp) && pp.w > 0 && pp.h > 0 && pp.w <= w && pp.h + lh + 12 <= h) {
                static lv_image_dsc_t dsc;
                memset(&dsc, 0, sizeof dsc);
                dsc.header.magic = LV_IMAGE_HEADER_MAGIC;
                dsc.header.cf = LV_COLOR_FORMAT_RGB565A8;
                dsc.header.w = (uint32_t)pp.w;
                dsc.header.h = (uint32_t)pp.h;
                dsc.header.stride = (uint32_t)pp.w * 2;
                dsc.data = (const uint8_t *)pp.px;
                dsc.data_size = (uint32_t)pp.w * pp.h * 3;
                lv_draw_image_dsc_t d;
                lv_draw_image_dsc_init(&d);
                d.src = &dsc;
                d.opa = o;
                int top = *cap ? cy - (pp.h + 12 + lh) / 2 : cy - pp.h / 2;
                lv_area_t a = {cx - pp.w / 2, top, cx - pp.w / 2 + pp.w - 1, top + pp.h - 1};
                if (o > LV_OPA_MIN) lv_draw_image(layer, &d, &a);
                lv_area_t tb = {0, top + pp.h + 12, w - 1, top + pp.h + 12 + lh};
                if (*cap && o > LV_OPA_MIN) text_centered(layer, &tb, ui_up(cap), T->accent, o, cf);
            } else {
                // No picture (the CYDs take none): the words alone, larger (your theme's name if none).
                if (!*cap) cap = T->name;
                lv_area_t tb = {0, 0, w - 1, h - 1};
                if (o > LV_OPA_MIN) text_centered(layer, &tb, ui_up(cap), T->accent, o, F.big);
            }
            break;
        }
        case BOOT_HOLO: {
            // Strips resolve out of the dark, shimmering, in a scattered order.
            int strips = 16, sh = (h + strips - 1) / strips;
            for (int i = 0; i < strips; i++) {
                float at = ((i * 7) % strips) / (float)strips * 0.6f;
                float q = (p - at) / 0.35f;
                if (q >= 1) continue;
                int y1 = i * sh, y2 = y1 + sh - 1;
                if (q <= 0) { fill(layer, 0, y1, w - 1, y2, black, LV_OPA_COVER); continue; }
                fill(layer, 0, y1, w - 1, y2, black, (lv_opa_t)(LV_OPA_COVER * (1 - q)));
                fill(layer, 0, y1, w - 1, y1 + 1, glow, (lv_opa_t)(LV_OPA_70 * (1 - q)));
            }
            // Sparkle.
            for (int k = 0; k < 40 && p < 0.9f; k++) {
                int x = (int)(rnd() % (uint32_t)w), y = (int)(rnd() % (uint32_t)h);
                fill(layer, x, y, x + 1, y + 1, glow, LV_OPA_80);
            }
            break;
        }
        case BOOT_LCARS: {
            // Coloured blocks fill the screen in reading order, then clear the same way.
            static const uint32_t pal[5] = {0xFF9C00, 0xCC99CC, 0x9999FF, 0xFFCC66, 0xCC6666};
            int cols = 6, rows = 5, bw = w / cols, bh = h / rows;
            for (int r = 0; r < rows; r++)
                for (int c = 0; c < cols; c++) {
                    int i = r * cols + c, n = rows * cols;
                    float on = i / (float)n * 0.45f, off = 0.5f + i / (float)n * 0.45f;
                    int x1 = c * bw, y1 = r * bh, x2 = (c == cols - 1) ? w - 1 : x1 + bw - 1, y2 = (r == rows - 1) ? h - 1 : y1 + bh - 1;
                    if (p < off) fill(layer, x1, y1, x2, y2, black, LV_OPA_COVER);
                    if (p >= on && p < off) {
                        lv_draw_rect_dsc_t d;
                        lv_draw_rect_dsc_init(&d);
                        d.bg_color = C(pal[(i * 3) % 5]);
                        d.radius = bh / 2 < 18 ? bh / 2 : 18;
                        lv_area_t a = {x1 + 3, y1 + 3, x2 - 3, y2 - 3};
                        lv_draw_rect(layer, &d, &a);
                    }
                }
            break;
        }
    }
    (void)s;
}

static void draw_trans(lv_layer_t *layer, float p) {
    lv_area_t a = s_trans_area;
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    uint32_t bg = T->bg;
    float q = p * p * (3 - 2 * p);
    switch (s_trans_style) {
        case TR_CHEVRON: {
            int x = a.x1 + (int)(q * (w + h / 2));
            int k = h / 4;
            fill(layer, x, a.y1, a.x2, a.y2, bg, LV_OPA_COVER);
            tri(layer, x - k, a.y1, x, a.y1, x, a.y1 + h / 2, bg, LV_OPA_COVER);
            tri(layer, x - k, a.y2, x, a.y2, x, a.y1 + h / 2, bg, LV_OPA_COVER);
            // The chevron's lit edge.
            lv_draw_line_dsc_t l;
            lv_draw_line_dsc_init(&l);
            l.color = C(T->accent);
            l.width = 2;
            l.p1.x = x - k; l.p1.y = a.y1; l.p2.x = x; l.p2.y = a.y1 + h / 2;
            lv_draw_line(layer, &l);
            l.p1.x = x; l.p1.y = a.y1 + h / 2; l.p2.x = x - k; l.p2.y = a.y2;
            lv_draw_line(layer, &l);
            break;
        }
        case TR_ROLL: {
            int y = a.y1 + (int)(q * h);
            fill(layer, a.x1, y, a.x2, a.y2, bg, LV_OPA_COVER);
            fill(layer, a.x1, y - 2, a.x2, y, T->accent, LV_OPA_COVER);
            fill(layer, a.x1, y - 8, a.x2, y - 2, T->accent, LV_OPA_20);
            break;
        }
        case TR_SHUTTER: {
            int half = (int)((1 - q) * h / 2);
            int cy = (a.y1 + a.y2) / 2;
            fill(layer, a.x1, a.y1, a.x2, a.y1 + half, bg, LV_OPA_COVER);
            fill(layer, a.x1, a.y2 - half, a.x2, a.y2, bg, LV_OPA_COVER);
            if (half > 2) {
                fill(layer, a.x1, a.y1 + half - 2, a.x2, a.y1 + half, T->accent2, LV_OPA_COVER);
                fill(layer, a.x1, a.y2 - half, a.x2, a.y2 - half + 2, T->accent2, LV_OPA_COVER);
            }
            (void)cy;
            break;
        }
        case TR_IRIS: {
            float rx = 6 + q * w * 0.75f, ry = 6 + q * h * 0.75f;
            outside_octagon(layer, &a, rx, ry, bg);
            break;
        }
        case TR_FADE: {
            // Four steps, not one per frame: each step redraws the whole page under it.
            int step = (int)(q * 4);
            if (step < 4) fill(layer, a.x1, a.y1, a.x2, a.y2, bg, (lv_opa_t)(LV_OPA_COVER * (4 - step) / 5));
            break;
        }
        case TR_LCARS: {
            static const uint32_t pal[4] = {0xFF9C00, 0xCC99CC, 0x9999FF, 0xFFCC66};
            int bands = 6, bh = h / bands;
            for (int i = 0; i < bands; i++) {
                float qi = (p - i * 0.07f) / 0.6f;
                qi = qi < 0 ? 0 : qi > 1 ? 1 : qi;
                int x = a.x1 + (int)(qi * w);
                int y1 = a.y1 + i * bh, y2 = i == bands - 1 ? a.y2 : y1 + bh - 1;
                fill(layer, x, y1, a.x2, y2, bg, LV_OPA_COVER);
                if (qi < 1) {
                    lv_draw_rect_dsc_t d;
                    lv_draw_rect_dsc_init(&d);
                    d.bg_color = C(pal[i % 4]);
                    d.radius = bh / 2;
                    lv_area_t b = {x - 2, y1 + 2, x + bh, y2 - 2};
                    lv_draw_rect(layer, &d, &b);
                }
            }
            break;
        }
        default: break;
    }
}

// ---- Redraw only the moving edge -------------------------------------------------------------
// A transition's cover is solid; between two frames only the strip its edge crossed changes, so
// only that is invalidated (the page under it is drawn once, not on every frame).
static float s_prev_p;

static void inv(int x1, int y1, int x2, int y2) {
    if (x1 > x2) { int t = x1; x1 = x2; x2 = t; }
    if (y1 > y2) { int t = y1; y1 = y2; y2 = t; }
    lv_area_t r = {x1, y1, x2, y2};
    lv_obj_invalidate_area(s_full, &r);
}

static float ease(float p) { return p * p * (3 - 2 * p); }

static void trans_dirty(float p0, float p1) {
    lv_area_t a = s_trans_area;
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    float q0 = ease(p0), q1 = ease(p1);
    switch (s_trans_style) {
        case TR_CHEVRON: {
            int k = h / 4, x0 = a.x1 + (int)(q0 * (w + h / 2)), x1 = a.x1 + (int)(q1 * (w + h / 2));
            inv(x0 - k - 3, a.y1, x1 + 3, a.y2);
            break;
        }
        case TR_ROLL: {
            int y0 = a.y1 + (int)(q0 * h), y1 = a.y1 + (int)(q1 * h);
            inv(a.x1, y0 - 9, a.x2, y1 + 1);
            break;
        }
        case TR_SHUTTER: {
            int h0 = (int)((1 - q0) * h / 2), h1 = (int)((1 - q1) * h / 2);
            inv(a.x1, a.y1 + h1 - 3, a.x2, a.y1 + h0 + 1);
            inv(a.x1, a.y2 - h0 - 1, a.x2, a.y2 - h1 + 3);
            break;
        }
        case TR_IRIS: {
            // The ring between the old and the new octagon: four bands around the old one's middle.
            float r0x = 6 + q0 * w * 0.75f, r0y = 6 + q0 * h * 0.75f, r1x = 6 + q1 * w * 0.75f, r1y = 6 + q1 * h * 0.75f;
            int cx = (a.x1 + a.x2) / 2, cy = (a.y1 + a.y2) / 2;
            int ix = (int)(r0x * 0.5f), iy = (int)(r0y * 0.5f), ox = (int)r1x + 2, oy = (int)r1y + 2;
            inv(cx - ox, cy - oy, cx + ox, cy - iy);
            inv(cx - ox, cy + iy, cx + ox, cy + oy);
            inv(cx - ox, cy - iy, cx - ix, cy + iy);
            inv(cx + ix, cy - iy, cx + ox, cy + iy);
            break;
        }
        case TR_FADE:
            if ((int)(q0 * 4) != (int)(q1 * 4)) lv_obj_invalidate_area(s_full, &a);
            break;
        case TR_LCARS: {
            int bands = 6, bh = h / bands;
            for (int i = 0; i < bands; i++) {
                float a0 = (p0 - i * 0.07f) / 0.6f, a1 = (p1 - i * 0.07f) / 0.6f;
                a0 = a0 < 0 ? 0 : a0 > 1 ? 1 : a0;
                a1 = a1 < 0 ? 0 : a1 > 1 ? 1 : a1;
                if (a0 == a1) continue;
                int y1 = a.y1 + i * bh, y2 = i == bands - 1 ? a.y2 : y1 + bh - 1;
                inv(a.x1 + (int)(a0 * w) - 3, y1, a.x1 + (int)(a1 * w) + bh + 2, y2);
            }
            break;
        }
        default:
            lv_obj_invalidate_area(s_full, &a);
            break;
    }
}

// Boots likewise: only what moved since the last frame, and no more than 30 whole-screen frames
// a second for the parts that do change everywhere.
static void inv_full_capped(void) {
    static uint32_t last;
    uint32_t now = vmfd_millis();
    if (now - last >= 33) { last = now; lv_obj_invalidate(s_full); }
}

static void boot_dirty(float p0, float p1) {
    int w = g_w, h = g_h, cx = w / 2, cy = h / 2;
    switch (style().boot) {
        case BOOT_SWEEP: {
            float a = p0 < 0.75f ? ease(p0 / 0.75f) : 1, b = p1 < 0.75f ? ease(p1 / 0.75f) : 1;
            int x0 = (int)(a * (w + 40)) - 20, x1 = (int)(b * (w + 40)) - 20;
            if (p1 > 0.75f) inv_full_capped();  // the glow fades over the whole screen
            else if (x0 != x1) inv(x0 - 42, 0, x1 + 12, h - 1);
            break;
        }
        case BOOT_TEXT: {
            const lv_font_t *f = g_compact ? F.small : F.label;
            int lh = lv_font_get_line_height(f) + 2;
            if (p1 < 0.7f) {
                // New lines and the cursor's blink, in the text block.
                int n0 = (int)(p0 / 0.7f * (s_boot_nlines + 1)), n1 = (int)(p1 / 0.7f * (s_boot_nlines + 1));
                static int blink_prev = -1;
                int blink = (int)((vmfd_millis() / 250) & 1);
                if (n0 != n1 || blink != blink_prev) inv(w / 10, h / 6 + (n0 < n1 ? n0 : n1) * lh - 2, w - 1, h / 6 + ((n0 > n1 ? n0 : n1) + 1) * lh + 2);
                blink_prev = blink;
            } else if (p0 < 0.7f) {
                lv_obj_invalidate(s_full);  // the printout ends: the page shows under the wipe
            } else {
                int y0 = (int)((p0 - 0.7f) / 0.3f * h), y1 = (int)((p1 - 0.7f) / 0.3f * h);
                inv(0, y0 - 3, w - 1, y1 + 1);
            }
            break;
        }
        case BOOT_CRT:
            if (p1 < 0.12f) inv(0, cy - 5, w - 1, cy + 5);
            else if (p1 < 0.45f) {
                // The picture opens from the middle: the two moving edges.
                float a = p0 < 0.12f ? 0 : (p0 - 0.12f) / 0.33f, b = (p1 - 0.12f) / 0.33f;
                int h0 = (int)(2 + ease(a) * h / 2), h1 = (int)(2 + ease(b) * h / 2);
                if (p0 < 0.12f) lv_obj_invalidate(s_full);
                else { inv(0, cy - h1 - 3, w - 1, cy + h1 + 3); (void)h0; }
            } else inv_full_capped();
            break;
        default:
            inv_full_capped();
            break;
    }
    (void)cx;
}

// ---- The StarScreen splash: once, when the panel powers on ----------------------------------------
// Our own mark (two swept blades meeting at a bright tip, the same shapes as assets/brand) and the
// wordmark, drawn in code. Fixed brand colours on a fixed dark ground, so it reads the same under
// every theme. About 2.8 s; a tap skips to the fade.

LV_FONT_DECLARE(vmfd_orb_12)
LV_FONT_DECLARE(vmfd_orb_14)

#define SPLASH_MS 2800u   // the animation's clock (p = 0..1)
#define SPLASH_HOLD 2000u // the finished card stays this long before the fade
#define SPLASH_AT_FADE ((uint32_t)(SPLASH_MS * 0.86f))
#define SPLASH_TOTAL (SPLASH_MS + SPLASH_HOLD)
#define SP_BG 0x0A0F1C
#define SP_STAR 0xF2F6FF
#define SP_SCREEN 0x9FB4D6
#define SP_BLADE2 0x7F96BC
#define SP_TAG 0x7D8FB0

static bool s_splashed;
static void set_mode(int mode, uint32_t dur);

static float clamp01(float v) { return v < 0 ? 0 : v > 1 ? 1 : v; }
static float span(float p, float a, float b) { return clamp01((p - a) / (b - a)); }
static float smooth(float q) { return q * q * (3 - 2 * q); }
static float back_out(float q) { float c = 1.6f; q -= 1; return 1 + (c + 1) * q * q * q + c * q * q; }

typedef struct { float x, y; } sp_pt;
static sp_pt bez(sp_pt a, sp_pt b, sp_pt c, sp_pt d, float u) {
    float v = 1 - u;
    sp_pt r = {v * v * v * a.x + 3 * v * v * u * b.x + 3 * v * u * u * c.x + u * u * u * d.x,
               v * v * v * a.y + 3 * v * v * u * b.y + 3 * v * u * u * c.y + u * u * u * d.y};
    return r;
}

// One blade, grown from the tip to fraction g of its length. Outer and inner edges are the logo's
// two curves, both run from the tip; the blade is a thin sliver, so a fan from the tip fills it.
static void blade(lv_layer_t *layer, const sp_pt o[4], const sp_pt in[4], float g, float cx, float cy, float sc,
                  uint32_t col, lv_opa_t opa) {
    if (g <= 0.01f || opa == 0) return;
    // Logo space is 0..100 around (50,50), turned -45 degrees.
    const float cs = 0.70710678f, sn = -0.70710678f;
    enum { N = 10 };
    sp_pt pts[2 * N + 2];
    int n = 0;
    for (int i = 0; i <= N; i++) pts[n++] = bez(o[0], o[1], o[2], o[3], g * i / N);
    for (int i = N; i >= 1; i--) pts[n++] = bez(in[0], in[1], in[2], in[3], g * i / N);
    float sx[2 * N + 2], sy[2 * N + 2];
    for (int i = 0; i < n; i++) {
        float x = pts[i].x - 50, y = pts[i].y - 50;
        sx[i] = cx + (x * cs - y * sn) * sc;
        sy[i] = cy + (x * sn + y * cs) * sc;
    }
    for (int i = 1; i + 1 < n; i++) tri(layer, sx[0], sy[0], sx[i], sy[i], sx[i + 1], sy[i + 1], col, opa);
}

static void sp_line(lv_layer_t *layer, float x1, float y1, float x2, float y2, int w, uint32_t col, lv_opa_t opa) {
    // LVGL divides by the length of a slanted line: skip ones too short to see.
    if (opa == 0 || fabsf(x2 - x1) + fabsf(y2 - y1) < 1.5f) return;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(col);
    l.opa = opa;
    l.width = w;
    l.round_start = l.round_end = 1;
    l.p1.x = x1; l.p1.y = y1; l.p2.x = x2; l.p2.y = y2;
    lv_draw_line(layer, &l);
}

// The wordmark itself: the brand's "Star" (bold) and "Screen" (light), slanted, as two alpha masks
// (vmfd_splash_word.c, made by tools/make_splash_word.py) tinted here.
extern const lv_image_dsc_t vmfd_splash_star, vmfd_splash_screen;
extern const int vmfd_splash_word_w, vmfd_splash_star_x, vmfd_splash_screen_x;

static void sp_word_part(lv_layer_t *layer, const lv_image_dsc_t *img, float x, float y, int scale, uint32_t col,
                         lv_opa_t opa, int clip_x2) {
    if (opa == 0) return;
    lv_draw_image_dsc_t d;
    lv_draw_image_dsc_init(&d);
    d.src = img;
    d.scale_x = d.scale_y = scale;
    d.pivot.x = 0; d.pivot.y = 0;
    d.recolor = C(col);
    d.recolor_opa = LV_OPA_COVER;
    d.opa = opa;
    d.antialias = 1;
    lv_area_t a = {(int)x, (int)y, (int)x + img->header.w - 1, (int)y + img->header.h - 1};
    lv_area_t keep = layer->_clip_area, c = keep;
    if (c.x2 > clip_x2) c.x2 = clip_x2;
    if (c.x2 < c.x1) return;
    layer->_clip_area = c;
    lv_draw_image(layer, &d, &a);
    layer->_clip_area = keep;
}

static void draw_splash(lv_layer_t *layer, float p) {
    int w = g_w, h = g_h;
    float m = (float)(w < h ? w : h);
    float fade = 1 - smooth(span(p, 0.86f, 1.0f));   // the whole splash fades to the panel underneath
    lv_opa_t base = (lv_opa_t)(255 * fade);
    fill(layer, 0, 0, w - 1, h - 1, SP_BG, base);
    if (fade <= 0.01f) return;

    // Layout: the mark above the wordmark, tagline and status under it; all centred.
    bool wide = w > h * 1.3f;
    bool round = g_layout == VMFD_LAYOUT_GAUGE;           // a round screen: keep clear of the rim
    float want = w * (wide ? 0.60f : round ? 0.72f : 0.86f);
    float ksc = want / vmfd_splash_word_w;
    if (ksc * vmfd_splash_star.header.h > h * 0.17f) ksc = h * 0.17f / vmfd_splash_star.header.h;
    if (ksc > 1.4f) ksc = 1.4f;
    int wscale = (int)(ksc * 256);
    const lv_font_t *tf = m >= 400 ? &vmfd_orb_14 : &vmfd_orb_12;
    int wh = (int)(vmfd_splash_star.header.h * ksc), th = lv_font_get_line_height(tf);
    float ms = m * (wide ? 0.36f : 0.32f);                 // mark size
    // Turned, the mark spans about 0.83 x 0.77 of its box, its middle 0.08 left of and 0.05 below
    // the box centre: offset so the drawn shape sits centred.
    float block = ms * 0.80f + wh + th * 2.6f;
    float top = (h - block) / 2;
    float mcx = w / 2.0f + ms * 0.08f, mcy = top + ms * 0.40f - ms * 0.05f;
    int wy = (int)(top + ms * 0.80f + 4);
    float cxs = w / 2.0f, cys = h / 2.0f;

    // 1. Warp: stars stream out from the centre, then slow to a still field.
    uint32_t seed = 0x9E3779B9u;
    float warp = 1 - smooth(span(p, 0.05f, 0.42f));
    float appear = span(p, 0.0f, 0.10f);
    for (int i = 0; i < 70; i++) {
        seed = seed * 1664525u + 1013904223u;
        float a = (seed >> 8) * (6.2831853f / 16777216.0f);
        seed = seed * 1664525u + 1013904223u;
        float r0 = 0.08f + (seed >> 8) * (1.0f / 16777216.0f) * 0.95f;
        seed = seed * 1664525u + 1013904223u;
        float bri = 0.35f + (seed >> 8) * (0.65f / 16777216.0f);
        float r = r0 * (0.55f + 0.45f * smooth(span(p, 0, 0.42f)));
        float rx = cosf(a), ry = sinf(a), R = m * 0.75f + (w > h ? w : h) * 0.25f;
        float x = cxs + rx * r * R, y = cys + ry * r * R;
        float len = warp * r * R * 0.35f;
        lv_opa_t o = (lv_opa_t)(255 * bri * appear * fade * (0.55f + 0.45f * (1 - warp)));
        if (len > 2) sp_line(layer, x - rx * len, y - ry * len, x, y, 1 + (bri > 0.8f), SP_STAR, o);
        else fill(layer, (int)x, (int)y, (int)x + (bri > 0.8f), (int)y + (bri > 0.8f), SP_STAR, o);
    }

    // 2. The mark: the blades sweep out from the tip and settle with a little overshoot.
    static const sp_pt O1[4] = {{97, 50}, {72, 37}, {42, 27}, {4, 26}}, I1[4] = {{97, 50}, {72, 46}, {48, 43}, {26, 42}};
    static const sp_pt O2[4] = {{97, 50}, {74, 57}, {50, 66}, {18, 80}}, I2[4] = {{97, 50}, {78, 52}, {58, 55}, {36, 60}};
    float g1 = smooth(span(p, 0.18f, 0.44f)), g2 = smooth(span(p, 0.24f, 0.50f));
    float pop = back_out(span(p, 0.18f, 0.50f));
    float sc = ms / 100 * (0.80f + 0.20f * pop);
    lv_opa_t mo = (lv_opa_t)(255 * fade);
    blade(layer, O1, I1, g1, mcx, mcy, sc, SP_SCREEN, mo);
    blade(layer, O2, I2, g2, mcx, mcy, sc, SP_BLADE2, mo);
    // The two speed lines, and the bright tip with a flare as the blades land.
    {
        const float cs = 0.70710678f, sn = -0.70710678f;
        #define SPX(X, Y) (mcx + (((X) - 50) * cs - ((Y) - 50) * sn) * sc)
        #define SPY(X, Y) (mcy + (((X) - 50) * sn + ((Y) - 50) * cs) * sc)
        float s1 = smooth(span(p, 0.40f, 0.56f)), s2 = smooth(span(p, 0.44f, 0.60f));
        if (s1 > 0) sp_line(layer, SPX(62, 50), SPY(62, 50), SPX(62 - 32 * s1, 50), SPY(62 - 32 * s1, 50), m > 300 ? 3 : 2, SP_SCREEN, (lv_opa_t)(190 * fade));
        if (s2 > 0) sp_line(layer, SPX(50, 44.5f), SPY(50, 44.5f), SPX(50 - 30 * s2, 44.5f - 0.5f * s2), SPY(50 - 30 * s2, 44.5f - 0.5f * s2), 2, SP_SCREEN, (lv_opa_t)(115 * fade));
        float tx = SPX(97, 50), ty = SPY(97, 50);
        #undef SPX
        #undef SPY
        float tip = span(p, 0.14f, 0.22f);
        if (tip > 0) {
            int tr = (int)(ms * 0.028f) + 2;
            lv_draw_rect_dsc_t d;
            lv_draw_rect_dsc_init(&d);
            d.radius = LV_RADIUS_CIRCLE;
            d.bg_color = C(0xFFFFFF);
            d.bg_opa = (lv_opa_t)(255 * tip * fade);
            float flare = span(p, 0.44f, 0.62f);
            float glow = flare > 0 && flare < 1 ? sinf(flare * 3.14159f) : 0;
            d.shadow_width = (int32_t)(tr * (3 + 6 * glow));
            d.shadow_color = C(SP_SCREEN);
            d.shadow_opa = (lv_opa_t)(200 * fade);
            lv_area_t a = {(int)tx - tr, (int)ty - tr, (int)tx + tr, (int)ty + tr};
            lv_draw_rect(layer, &d, &a);
            if (glow > 0) {
                float L = ms * 0.5f * glow;
                sp_line(layer, tx - L, ty, tx + L, ty, 1, 0xFFFFFF, (lv_opa_t)(220 * glow * fade));
                sp_line(layer, tx, ty - L * 0.6f, tx, ty + L * 0.6f, 1, 0xFFFFFF, (lv_opa_t)(160 * glow * fade));
            }
        }
    }

    // 3. The wordmark: revealed behind a bright scan edge, Star sliding in first, then Screen.
    int total = (int)(vmfd_splash_word_w * ksc);
    int x = (w - total) / 2;
    float wq = span(p, 0.42f, 0.74f);
    float edge = x + wq * (total + 20) - 10;
    if (wq > 0) {
        float q1 = smooth(span(p, 0.42f, 0.58f)), q2 = smooth(span(p, 0.50f, 0.72f));
        int clip = wq < 1 ? (int)edge : w;
        sp_word_part(layer, &vmfd_splash_star, x + vmfd_splash_star_x * ksc - (1 - q1) * wh * 0.6f, wy, wscale, SP_STAR,
                     (lv_opa_t)(255 * q1 * fade), clip);
        sp_word_part(layer, &vmfd_splash_screen, x + vmfd_splash_screen_x * ksc - (1 - q2) * wh * 0.6f, wy, wscale,
                     SP_SCREEN, (lv_opa_t)(255 * q2 * fade), clip);
    }
    if (wq > 0 && wq < 1) {
        int ex = (int)edge;
        fill(layer, ex - 1, wy - 2, ex + 1, wy + wh + 2, 0xFFFFFF, (lv_opa_t)(230 * fade));
        fill(layer, ex - 14, wy - 2, ex - 2, wy + wh + 2, SP_SCREEN, (lv_opa_t)(40 * fade));
    }

    // 4. A rule draws out from the middle, the tagline fades up, then the status line and a bar.
    float rq = smooth(span(p, 0.60f, 0.76f));
    int ry = wy + wh + 3 + wh / 8, half = (int)(total * 0.5f * rq);
    if (half > 0) {
        fill(layer, w / 2 - half, ry, w / 2 + half, ry, SP_SCREEN, (lv_opa_t)(150 * fade));
        fill(layer, w / 2 - half / 3, ry, w / 2 + half / 3, ry, 0xFFFFFF, (lv_opa_t)(200 * fade));
    }
    float tq = smooth(span(p, 0.64f, 0.80f));
    lv_area_t tb = {0, ry + 4, w - 1, ry + 4 + th};
    const char *tag = (m >= 300 && w >= 400) ? "PHYSICAL COCKPIT DISPLAYS FOR STAR CITIZEN" : "COCKPIT DISPLAYS";
    if (tq > 0) text_centered(layer, &tb, tag, SP_TAG, (lv_opa_t)(255 * tq * fade), tf);

    // Status: the firmware version, and whether the bridge has answered yet.
    float sq = smooth(span(p, 0.70f, 0.82f));
    if (sq > 0) {
        char st[48];
        vmfd_link_t lk = vmfd_link();
        const char *ls_t = lk == VMFD_LINK_LIVE ? "LINKED" : lk == VMFD_LINK_NO_GAME ? "BRIDGE FOUND" : "LOOKING FOR BRIDGE";
        snprintf(st, sizeof st, "V%s  -  %s", VMFD_FW_VERSION, ls_t);
        int by = (int)(h - th * 2.2f);
        if (by < tb.y2 + 4 || round) by = tb.y2 + (int)(th * 0.9f);
        lv_area_t sb = {0, by, w - 1, by + th};
        text_centered(layer, &sb, st, SP_TAG, (lv_opa_t)(220 * sq * fade), tf);
        int bw = (int)(w * 0.28f), bx = (w - bw) / 2, bby = by + th + 3;
        fill(layer, bx, bby, bx + bw, bby + 1, SP_BLADE2, (lv_opa_t)(70 * sq * fade));
        float bp = span(p, 0.70f, 0.86f);
        fill(layer, bx, bby, bx + (int)(bw * bp), bby + 1, SP_SCREEN, (lv_opa_t)(230 * sq * fade));
    }
}

// ---- The quantum tunnel: every panel shows the jump while it lasts --------------------------------
// Driven by the quantum state alone, so all panels enter and leave it together; the drop-out is a
// white flash on all of them. A tap hides it for the rest of this jump.

static bool s_tunnel_skip;
static float s_qt_total;

static bool cinematics_on(void) { return g_settings.reserved[2] != 0; }

// A jump point's wormhole: a dark, winding teal tube twisting towards a white glow, with streaks
// spiralling past, unlike the straight blue rings of a quantum jump.
static uint32_t s_worm_t0;
static void ring(lv_layer_t *layer, int x, int y, int rx, int ry, int bw, uint32_t col, lv_opa_t opa, bool fillit) {
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.radius = LV_RADIUS_CIRCLE;
    d.bg_opa = fillit ? opa : LV_OPA_TRANSP;
    d.bg_color = C(col);
    d.border_width = fillit ? 0 : bw;
    d.border_color = C(col);
    d.border_opa = opa;
    lv_area_t a = {x - rx, y - ry, x + rx, y + ry};
    lv_draw_rect(layer, &d, &a);
}
static void draw_wormhole(lv_layer_t *layer) {
    int w = g_w, h = g_h, cx = w / 2, cy = h * 46 / 100;
    float m = (float)(w < h ? w : h);
    uint32_t t = vmfd_millis();
    if (!s_worm_t0) s_worm_t0 = t;
    fill(layer, 0, 0, w - 1, h - 1, 0x010508, LV_OPA_COVER);
    // Where the tube's centre is at depth z (0 near, 1 far): it winds as it goes.
    float tt = t * 0.001f;
    #define WX(z) (cx + sinf((z) * 4.2f + tt * 0.9f) * m * 0.32f * (z))
    #define WY(z) (cy + cosf((z) * 3.1f + tt * 0.7f) * m * 0.18f * (z))
    // The glow at the far end.
    // (dim enough that the words over it stay readable)
    static const uint32_t gc[4] = {0x071E24, 0x0D3740, 0x18606B, 0x3C9FAA};
    for (int i = 0; i < 4; i++) {
        int r = (int)(m * (0.30f - 0.065f * i));
        ring(layer, (int)WX(1.0f), (int)WY(1.0f), r, r, 0, gc[i], (lv_opa_t)(110 + 35 * i), true);
    }
    // The tube's walls: rings coming towards you, nearer ones bigger, thicker and darker teal.
    for (int i = 0; i < 14; i++) {
        float z = 1.0f - fmodf(i / 14.0f + tt * 0.22f, 1.0f);
        float n = 1.0f - z;
        int rx = (int)(m * (0.06f + 1.05f * n * n)), ry = rx;   // circles: LVGL rounds a non-square box into a pill
        uint32_t col = z > 0.6f ? 0x9FEFF5 : z > 0.3f ? 0x45C3CF : 0x1F7F8C;
        ring(layer, (int)WX(z), (int)WY(z), rx, ry, 1 + (int)(n * 5), col, (lv_opa_t)(60 + 150 * n * (1 - n) * 4 > 230 ? 230 : 60 + 150 * n * (1 - n) * 4), false);
    }
    // Streaks spiralling out of it.
    uint32_t seed = 0x7A11E5u;
    float R = (float)(w > h ? w : h) * 0.8f;
    for (int i = 0; i < 40; i++) {
        seed = seed * 1664525u + 1013904223u;
        float a = (seed >> 8) * (6.2831853f / 16777216.0f);
        seed = seed * 1664525u + 1013904223u;
        float q = fmodf((seed >> 8) * (1.0f / 16777216.0f) + tt * 1.1f, 1.0f);
        float r0 = m * 0.1f + R * q * q, r1 = m * 0.1f + R * (q + 0.1f) * (q + 0.1f);
        float a0 = a + q * 1.4f, a1 = a + (q + 0.1f) * 1.4f;   // the twist
        float ox = WX(0.5f), oy = WY(0.5f);
        sp_line(layer, ox + cosf(a0) * r0, oy + sinf(a0) * r0 * 0.7f, ox + cosf(a1) * r1, oy + sinf(a1) * r1 * 0.7f, q > 0.6f ? 2 : 1, 0xCFFBFF, (lv_opa_t)(200 * q));
    }
    #undef WX
    #undef WY
    // The words: a jump point, how long you've been in it.
    char b[32];
    int lh = lv_font_get_line_height(F.label), bh = lv_font_get_line_height(F.big);
    lv_area_t a1 = {0, cy - bh - lh - 6, w - 1, cy - bh - 6};
    text_centered(layer, &a1, ui_up("Jump point"), 0xBFF4F8, LV_OPA_COVER, F.label);
    lv_area_t a2 = {0, cy - bh, w - 1, cy};
    text_centered(layer, &a2, ui_up("Wormhole"), 0xFFFFFF, LV_OPA_COVER, F.big);
    int sec = (int)((t - s_worm_t0) / 1000);
    snprintf(b, sizeof b, "%d:%02d", sec / 60, sec % 60);
    lv_area_t a3 = {0, cy + 4, w - 1, cy + 4 + lv_font_get_line_height(F.huge)};
    text_centered(layer, &a3, b, 0xE6FCFF, LV_OPA_COVER, F.huge);
}

static uint32_t mix_rgb(uint32_t a, uint32_t b, float t) {
    if (t < 0) t = 0;
    if (t > 1) t = 1;
    int r = (int)(((a >> 16) & 255) * (1 - t) + ((b >> 16) & 255) * t);
    int g = (int)(((a >> 8) & 255) * (1 - t) + ((b >> 8) & 255) * t);
    int l = (int)((a & 255) * (1 - t) + (b & 255) * t);
    return (uint32_t)(r << 16 | g << 8 | l);
}

static void draw_tunnel(lv_layer_t *layer) {
    if (vmfd_b(VF_QT_JUMP)) { draw_wormhole(layer); return; }
    s_worm_t0 = 0;
    int w = g_w, h = g_h, cx = w / 2, cy = h * 46 / 100;
    float m = (float)(w < h ? w : h);
    uint32_t t = vmfd_millis();
    // The theme's own colours (an app setting), on a near-black so the words stay bright on it.
    bool themed = vmfd_b(VF_QT_THEME_COLORS);
    uint32_t glow = themed ? T->accent : 0x35689E, ring_c = themed ? mix_rgb(T->accent2, 0xFFFFFF, 0.35f) : 0xBFE4FF;
    uint32_t streak = themed ? mix_rgb(T->accent, 0xFFFFFF, 0.6f) : 0xE8F4FF, base = themed ? mix_rgb(0x000000, T->accent, 0.04f) : 0x04060C;
    fill(layer, 0, 0, w - 1, h - 1, base, LV_OPA_COVER);
    // The glow at the end of the tunnel.
    // Soft steps of light (round, so they read as a glow, not as shapes); kept dim behind the words.
    for (int i = 0; i < 7; i++) {
        float q = i / 6.0f;
        int rx = (int)(m * (0.95f - 0.8f * q)), ry = rx;
        static const uint32_t gc[7] = {0x08142A, 0x0C1D3A, 0x11284C, 0x17345E, 0x1E4272, 0x285488, 0x35689E};
        static const uint8_t go[7] = {255, 200, 170, 150, 130, 120, 110};
        int i_ = i;
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.radius = LV_RADIUS_CIRCLE;
        // Themed: the same steps, from near-black up to two-thirds of the accent (dim behind the words).
        d.bg_color = C(themed ? mix_rgb(base, glow, 0.12f + 0.55f * q) : gc[i_]);
        d.bg_opa = go[i_];
        lv_area_t a = {cx - rx, cy - ry, cx + rx, cy + ry};
        lv_draw_rect(layer, &d, &a);
    }
    // Streaks rushing out from the centre.
    uint32_t seed = 0x51F15EEDu;
    float R = (float)(w > h ? w : h) * 0.75f;
    for (int i = 0; i < 48; i++) {
        seed = seed * 1664525u + 1013904223u;
        float a = (seed >> 8) * (6.2831853f / 16777216.0f);
        seed = seed * 1664525u + 1013904223u;
        float ph = (seed >> 8) * (1.0f / 16777216.0f);
        float q = fmodf(ph + t * 0.0009f, 1.0f);
        float r0 = m * 0.3f + R * q * q, r1 = m * 0.3f + R * (q + 0.12f) * (q + 0.12f);
        float ca = cosf(a), sa = sinf(a) * 0.65f;
        sp_line(layer, cx + ca * r0, cy + sa * r0, cx + ca * r1, cy + sa * r1, q > 0.6f ? 2 : 1, streak, (lv_opa_t)(220 * q));
    }
    // Rings flying past.
    for (int i = 0; i < 3; i++) {
        float q = fmodf(t * 0.0007f + i / 3.0f, 1.0f);
        int rx = (int)(m * 0.3f + q * q * m * 1.1f), ry = rx;
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.radius = LV_RADIUS_CIRCLE;
        d.bg_opa = LV_OPA_TRANSP;
        d.border_color = C(ring_c);
        d.border_width = 1 + (int)(q * 2);
        d.border_opa = (lv_opa_t)(170 * (1 - q) * q * 4 > 170 ? 170 : 170 * (1 - q) * q * 4);
        lv_area_t a = {cx - rx, cy - ry, cx + rx, cy + ry};
        lv_draw_rect(layer, &d, &a);
    }
    // The words: where to, how long, how far along.
    char b[64];
    const char *dest = vmfd_get_s(VF_QT_DEST);
    float eta = vmfd_f(VF_QT_ETA, NAN), rem = vmfd_f(VF_QT_REMAINING, NAN);
    int lh = lv_font_get_line_height(F.label);
    lv_area_t a1 = {0, cy - lv_font_get_line_height(F.big) - lh - 6, w - 1, cy - lv_font_get_line_height(F.big) - 6};
    // "Arriving at" only with somewhere to arrive; else just the jump, and a hint to tap it away.
    bool known = dest && *dest;
    text_centered(layer, &a1, ui_up(known ? "Arriving at" : "Tap to show the page"), 0xCFE8FF, known ? LV_OPA_COVER : LV_OPA_70, F.label);
    snprintf(b, sizeof b, "%s", known ? ui_up(dest) : ui_up("Quantum travel"));
    lv_area_t a2 = {0, cy - lv_font_get_line_height(F.big), w - 1, cy};
    text_centered(layer, &a2, b, 0xFFFFFF, LV_OPA_COVER, F.big);
    if (isfinite(eta)) {
        int sec = (int)(eta + 0.5f);
        if (sec >= 3600) snprintf(b, sizeof b, "%d:%02d:%02d", sec / 3600, sec / 60 % 60, sec % 60);
        else snprintf(b, sizeof b, "%d:%02d", sec / 60, sec % 60);
        lv_area_t a3 = {0, cy + 4, w - 1, cy + 4 + lv_font_get_line_height(F.huge)};
        text_centered(layer, &a3, b, 0xFFF6DC, LV_OPA_COVER, F.huge);
    }
    if (isfinite(rem) && rem > s_qt_total) s_qt_total = rem;
    int bx = w / 16, bw = w - 2 * bx, by = h - lh * 2 - 14;
    if (isfinite(rem) && s_qt_total > 0) {
        float pr = 1 - rem / s_qt_total;
        fill(layer, bx, by, bx + bw, by + 3, 0xFFFFFF, LV_OPA_20);
        fill(layer, bx, by, bx + (int)(bw * pr), by + 3, 0xE9D9A8, LV_OPA_COVER);
    }
    // Bottom line: distance left, fuel after the jump, the contract clock.
    char l[40] = "", mid[40] = "", r[40] = "";
    if (isfinite(rem)) {
        if (ui_dist_au()) { char d[24]; ui_fmt_distance(d, sizeof d, rem); snprintf(l, sizeof l, "%s to go", d); }
        else if (rem > 1e9f) snprintf(l, sizeof l, "%.1f Gm to go", rem / 1e9f);
        else if (rem > 1e6f) snprintf(l, sizeof l, "%.0f Mm to go", rem / 1e6f);
        else snprintf(l, sizeof l, "%.0f km to go", rem / 1e3f);
    }
    float jl = vmfd_f(VF_QT_JUMPS_LEFT, NAN);
    if (isfinite(jl)) snprintf(mid, sizeof mid, jl < 1.0f ? "Fuel: last jump" : "Fuel after: %.0f more jumps", jl);
    float sp = vmfd_f(VF_QT_SPARE_S, NAN);
    if (isfinite(sp)) snprintf(r, sizeof r, sp >= 0 ? "Contract: %.0f min to spare" : "Contract: %.0f min late", fabsf(sp) / 60);
    int ty = by + 10;
    if (g_compact) {
        lv_area_t t1 = {0, ty, w - 1, ty + lh};
        text_centered(layer, &t1, *mid ? mid : l, 0xCFE8FF, LV_OPA_COVER, F.small);
    } else {
        text(layer, bx, ty, l, 0xCFE8FF, LV_OPA_COVER, F.small);
        lv_area_t t2 = {0, ty, w - 1, ty + lh};
        text_centered(layer, &t2, mid, 0xCFE8FF, LV_OPA_COVER, F.small);
        if (*r) {
            lv_point_t sz;
            lv_text_get_size(&sz, r, F.small, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
            text(layer, bx + bw - sz.x, ty, r, sp >= 0 ? 0xCFE8FF : 0xFF9A8A, LV_OPA_COVER, F.small);
        }
    }
}

static uint32_t s_off_tap;  // when a tap on the powered-off screen last asked the ship to power on

static void splash_tap_cb(lv_event_t *e) {
    (void)e;
    // Powered off: a tap powers the ship on (once every two seconds at most, as it's a toggle).
    if (s_mode == M_OFF) {
        uint32_t now = vmfd_millis();
        if (!s_off_tap || now - s_off_tap > 2000) {
            s_off_tap = now ? now : 1;
            vmfd_send_action("v_power_toggle", 0);
            vmfd_audio_play(VMFD_SND_PAGE);
            lv_obj_invalidate(s_full);
        }
        return;
    }
    // Skip straight to the fade.
    if (s_mode == M_TUNNEL) { s_tunnel_skip = true; set_mode(M_IDLE, 0); return; }
    if (s_mode != M_SPLASH) return;
    if (s_forced) { s_dur = 0; return; }   // the still card: just end it
    uint32_t now = vmfd_millis(), at = SPLASH_AT_FADE + SPLASH_HOLD;
    if (now - s_t0 < at) s_t0 = now - at;
}

static void full_draw_cb(lv_event_t *e) {
    lv_layer_t *layer = lv_event_get_layer(e);
    float p = progress();
    switch (s_mode) {
        case M_BOOT: draw_boot(layer, p); break;
        case M_TUNNEL: draw_tunnel(layer); break;
        case M_SPLASH: {
            // Wall-clock time to animation progress: play up to the fade, hold the finished card, fade.
            float ap = p;
            if (!s_forced) {
                uint32_t ms = vmfd_millis() - s_t0;
                ap = ms < SPLASH_AT_FADE ? (float)ms / SPLASH_MS
                   : ms < SPLASH_AT_FADE + SPLASH_HOLD ? 0.86f
                   : (float)(ms - SPLASH_HOLD) / SPLASH_MS;
                if (ap > 1) ap = 1;
            }
            draw_splash(layer, ap);
            break;
        }
        case M_TRANS: draw_trans(layer, p); break;
        case M_EMP: {
            // Black, with static and the odd flash of the picture coming back.
            bool peek = !s_forced && (rnd() % 100) < 6;
            if (!peek) fill(layer, 0, 0, g_w - 1, g_h - 1, 0x000000, LV_OPA_COVER);
            for (int k = 0; k < 9; k++) {
                int y = (int)(rnd() % (uint32_t)g_h), hh = 1 + (int)(rnd() % 3u);
                int x = (int)(rnd() % (uint32_t)(g_w / 2)), ww = g_w / 4 + (int)(rnd() % (uint32_t)(g_w / 2));
                fill(layer, x, y, x + ww, y + hh, (rnd() & 1) ? T->text : T->warning, (lv_opa_t)(LV_OPA_20 + rnd() % 60));
            }
            lv_area_t box = {0, g_h / 2 - 20, g_w - 1, g_h / 2 + 20};
            if ((vmfd_millis() / 400) & 1 || s_forced) text_centered(layer, &box, ui_up("Power bus fault"), T->warning, LV_OPA_COVER, F.label);
            break;
        }
        case M_OFF: {
            // Dark until the ship powers up: none of the pages show through.
            fill(layer, 0, 0, g_w - 1, g_h - 1, 0x000000, LV_OPA_COVER);
            int lh = g_compact ? 22 : 30;
            lv_area_t box = {0, g_h / 2 - lh, g_w - 1, g_h / 2};
            text_centered(layer, &box, ui_up("Ship power off"), T->dim, LV_OPA_COVER, F.label);
            bool asked = s_off_tap && vmfd_millis() - s_off_tap < 4000;
            lv_area_t box2 = {0, g_h / 2 + 4, g_w - 1, g_h / 2 + 4 + lh};
            text_centered(layer, &box2, asked ? "Powering on..." : "Tap to power on", T->dim, LV_OPA_60, F.label);
            break;
        }
        case M_FLASH:
            fill(layer, 0, 0, g_w - 1, g_h - 1, p < 0.4f ? 0xFFFFFF : 0x000000, p < 0.4f ? LV_OPA_30 : LV_OPA_40);
            break;
        default: break;
    }
}

// ---- The voice companion's waveform -------------------------------------------------------------
// The bridge sends the levels ahead of time with how far the speakers are into the reply; the
// panel keeps its own clock against that position (the earliest it implies: links only delay),
// so the bars move with the voice however the link jitters.
// The radio's fine waveform shows the last few seconds, so the rings hold 256 bars (6.4 s) where
// there's memory for it; the CYDs keep 64.
#ifdef VMFD_LV_BUILTIN_MEM
#define WRING 64
#else
#define WRING 256
#endif
typedef struct {
    uint8_t ring[WRING];
    int32_t seq, top;
    uint32_t anchor, last;
    bool anchored;
    char prev[72];
} wavebuf_t;
#define VMFD_UI_BANDS_STR 64
static lv_obj_t *s_wave;
static wavebuf_t s_cw = {.seq = -1, .top = -1}, s_rw = {.seq = -1, .top = -1};

static float wb_level(const wavebuf_t *w, int bar) {
    if (bar < 0 || bar > w->top || w->top - bar >= WRING) return 0;
    return w->ring[bar & (WRING - 1)] / 63.0f;
}

// New levels and the speakers' position from the bridge. `seq` changes for each new sound.
static bool wb_feed(wavebuf_t *w, const char *str, int32_t ms, int32_t seq, uint32_t now) {
    if (!str || !*str) return false;
    if (seq != w->seq) {
        w->seq = seq;
        w->top = -1;
        w->anchored = false;
        w->prev[0] = 0;
        memset(w->ring, 0, sizeof w->ring);
    }
    if (ms > 0) {
        uint32_t cand = now - (uint32_t)ms;
        // The earliest position the bridge implies (links only delay). But if the panel's clock
        // has got well past the newest bar it has while new bars keep coming, one early reading
        // put it ahead: it goes by the latest instead (else the newest part stayed flat).
        int32_t here = (int32_t)((now - w->anchor) / 25);
        bool ahead = w->anchored && w->top >= 0 && here > w->top + 6;
        if (!w->anchored || (int32_t)(cand - w->anchor) < 0 || ahead) w->anchor = cand;
        w->anchored = true;
    }
    if (strcmp(str, w->prev)) {
        snprintf(w->prev, sizeof w->prev, "%s", str);
        int bar = atoi(str);
        const char *c = strchr(str, ',');
        for (int i = 0; c && c[1 + i]; i++) {
            int b = bar + i;
            w->ring[b & (WRING - 1)] = (uint8_t)(c[1 + i] - '0') & 63;
            if (b > w->top) w->top = b;
        }
    }
    w->last = now;
    return true;
}

// The level `ago` bars before the one at the speakers now (fractions blend).
static float wb_at(const wavebuf_t *w, float ago) {
    float t = (float)(uint32_t)(vmfd_millis() - w->anchor) / 25.0f - ago;
    int b = (int)floorf(t);
    float f = t - b;
    return wb_level(w, b) * (1 - f) + wb_level(w, b + 1) * f;
}

// Lows, mids and highs for the fine waveform, on the same bars as the radio's levels.
static uint8_t s_band[WRING][3];
static int32_t s_btop = -1, s_bgen = -1;
static char s_bprev[VMFD_UI_BANDS_STR];

static void bands_feed(const char *str, int32_t gen) {
    if (gen != s_bgen) { s_bgen = gen; s_btop = -1; s_bprev[0] = 0; }
    if (!str || !*str || !strcmp(str, s_bprev)) return;
    snprintf(s_bprev, sizeof s_bprev, "%s", str);
    int bar = atoi(str);
    const char *c = strchr(str, ',');
    if (!c) return;
    c++;
    for (int i = 0; c[0] && c[1] && c[2]; i++, c += 3) {
        int b = bar + i;
        for (int k = 0; k < 3; k++) s_band[b & (WRING - 1)][k] = (uint8_t)(c[k] - '0') & 63;
        if (b > s_btop) s_btop = b;
    }
}

bool fx_radio_bands(float ago, float out[3]) {
    if (!s_rw.anchored || s_btop < 0) return false;
    float t = (float)(uint32_t)(vmfd_millis() - s_rw.anchor) / 25.0f - ago;
    int b = (int)floorf(t);
    if (b < 0 || b > s_btop || s_btop - b >= WRING) return false;
    for (int k = 0; k < 3; k++) out[k] = s_band[b & (WRING - 1)][k] / 63.0f;
    return true;
}

bool fx_radio_level(float ago, float *out) {
    if (!s_rw.anchored || !vmfd_b(VF_RADIO_ON)) return false;
    *out = wb_at(&s_rw, ago);
    return true;
}

static void wave_draw_cb(lv_event_t *e) {
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(lv_event_get_target_obj(e), &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = C(T->bg);
    d.bg_opa = LV_OPA_70;
    d.radius = h / 2;
    d.border_color = C(T->accent);
    d.border_opa = LV_OPA_40;
    d.border_width = 1;
    lv_draw_rect(layer, &d, &a);
    uint32_t now = vmfd_millis();
    float fade = 1.0f;
    const char *live = vmfd_get_s(VF_COMP_WAVE);
    if (!live || !*live) fade = 1.0f - (float)(now - s_cw.last) / 400.0f;
    if (fade <= 0 || !s_cw.anchored) return;
    int bw = w / 70 < 2 ? 2 : w / 70, gap = bw > 3 ? bw / 2 : 1;
    int n = (w - h) / (bw + gap);
    if (n < 3) return;
    n |= 1;
    int x0 = a.x1 + (w - n * (bw + gap) + gap) / 2, mid = (a.y1 + a.y2) / 2, half = h / 2 - 4;
    for (int i = 0; i < n; i++) {
        int dist = i - n / 2;
        if (dist < 0) dist = -dist;
        float lv = wb_at(&s_cw, (float)dist);
        int bh = (int)(lv * half);
        if (bh < 1) bh = 1;
        float edge = 1.0f - (float)dist / (n / 2 + 1);
        int x = x0 + i * (bw + gap);
        d.bg_color = C(T->accent);
        d.bg_opa = (lv_opa_t)(LV_OPA_COVER * (0.35f + 0.65f * edge) * fade);
        d.radius = bw / 2;
        d.border_width = 0;
        lv_area_t r = {x, mid - bh, x + bw - 1, mid + bh};
        lv_draw_rect(layer, &d, &r);
    }
}

static void wave_tick(uint32_t now) {
    // The radio's clock runs whatever page is shown (its page reads it).
    {
        int32_t ms = vmfd_i(VF_RADIO_WAVE_MS, 0);
        // A new timeline when a stream's bars start again or the radio comes on. (The count is kept
        // apart from the buffer's own: bumping that one directly never reset it, so after the first
        // stream the waveform stayed flat until the panel restarted.)
        static int32_t s_rms_prev, s_rgen;
        static bool was_on;
        bool on = vmfd_b(VF_RADIO_ON);
        if (ms > 0 && ms < s_rms_prev - 2000) s_rgen++;
        if (on && !was_on) s_rgen++;
        if (ms > 0) s_rms_prev = ms;
        was_on = on;
        wb_feed(&s_rw, vmfd_get_s(VF_RADIO_WAVE), ms, s_rgen, now);
        bands_feed(vmfd_get_s(VF_RADIO_WAVE_BANDS), s_rgen);
    }
    if (!s_wave) return;
    bool speaking = wb_feed(&s_cw, vmfd_get_s(VF_COMP_WAVE), vmfd_i(VF_COMP_WAVE_MS, 0), vmfd_i(VF_COMP_WAVE_SEQ, 0), now);
    bool show = s_cw.seq >= 0 && (speaking || now - s_cw.last < 400);
    if (show == lv_obj_has_flag(s_wave, LV_OBJ_FLAG_HIDDEN)) {
        if (show) lv_obj_remove_flag(s_wave, LV_OBJ_FLAG_HIDDEN);
        else lv_obj_add_flag(s_wave, LV_OBJ_FLAG_HIDDEN);
    }
    if (show) lv_obj_invalidate(s_wave);
}

static lv_obj_t *layer_obj(void) {
    lv_obj_t *o = lv_obj_create(lv_layer_top());
    lv_obj_remove_style_all(o);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_CLICKABLE | LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_add_flag(o, LV_OBJ_FLAG_HIDDEN | LV_OBJ_FLAG_IGNORE_LAYOUT);
    return o;
}

void fx_build(lv_obj_t *content) {
    s_content_ref = content;
    s_full = layer_obj();
    lv_obj_set_size(s_full, g_w, g_h);
    lv_obj_set_pos(s_full, 0, 0);
    lv_obj_add_event_cb(s_full, full_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_add_event_cb(s_full, splash_tap_cb, LV_EVENT_PRESSED, NULL);
    s_veil = layer_obj();
    lv_obj_set_style_bg_color(s_veil, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_veil, LV_OPA_80, 0);
    s_veil_label = ui_label(s_veil, F.label, T->dim, "");
    lv_obj_center(s_veil_label);
    for (int i = 0; i < BARS; i++) {
        s_bars[i] = layer_obj();
        lv_obj_set_style_bg_opa(s_bars[i], LV_OPA_60, 0);
    }
    s_wave = layer_obj();
    {
        int wh = g_h / 8 < 36 ? 36 : g_h / 8, ww = g_w * 3 / 4;
        lv_obj_set_size(s_wave, ww, wh);
        lv_obj_set_pos(s_wave, (g_w - ww) / 2, g_h - wh - g_h / 20);
        lv_obj_add_event_cb(s_wave, wave_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
        s_cw.seq = -1;
    }
    // Always shown (it draws nothing when idle), so effects never redraw the whole screen to appear.
    lv_obj_remove_flag(s_full, LV_OBJ_FLAG_HIDDEN);
    vmfd_audio_set_profile(fx_sound_profile());
    vmfd_audio_set_volume(g_settings.volume);
    // The StarScreen splash, once per power-on. A rebuild during it (the first theme from the
    // bridge, say) keeps it running on the new layer.
    if (!s_splashed) {
        s_splashed = true;
        set_mode(M_SPLASH, fx_on() ? SPLASH_TOTAL : 1600);
        if (!fx_on()) { s_forced = true; s_forced_p = 0.84f; }   // effects off: a still card, then off
        // The StarScreen jingle, timed to the animation (a short chime with effects off).
        vmfd_audio_play(fx_on() ? VMFD_SND_SPLASH : VMFD_SND_BOOT);
    } else if (s_mode == M_SPLASH || s_mode == M_TUNNEL || s_mode == M_OFF) {
        // Rebuilt mid-splash, mid-jump or powered off: it still takes the tap.
        lv_obj_add_flag(s_full, LV_OBJ_FLAG_CLICKABLE);
    }
}

static void set_mode(int mode, uint32_t dur) {
    int was = s_mode;
    float was_p = s_prev_p;
    s_mode = mode;
    s_t0 = vmfd_millis();
    s_dur = dur;
    s_forced = false;
    s_prev_p = 0;
    if (!s_full) return;
    // The layer stays visible (drawing nothing when idle): hiding or showing it would redraw the
    // whole screen. Only what the change touches is invalidated.
    lv_obj_remove_flag(s_full, LV_OBJ_FLAG_HIDDEN);
    // Only the splash takes touches (a tap skips it); every other effect lets them through.
    if (mode == M_SPLASH || mode == M_TUNNEL || mode == M_OFF) lv_obj_add_flag(s_full, LV_OBJ_FLAG_CLICKABLE);
    else lv_obj_remove_flag(s_full, LV_OBJ_FLAG_CLICKABLE);
    if (mode == M_TRANS) lv_obj_invalidate_area(s_full, &s_trans_area);
    else if (mode == M_IDLE && was == M_TRANS) trans_dirty(was_p, 1.0f);
    else if (mode == M_IDLE && was == M_IDLE) return;
    else lv_obj_invalidate(s_full);
}

static void boot_text(void) {
    const char *maker = vmfd_get_s(VF_VEH_MAKER);
    const char *ship = vmfd_get_s(VF_VEH_NAME);
    char m[40];
    snprintf(m, sizeof m, "%s", maker && *maker ? maker : "Flight systems");
    snprintf(s_boot_lines[0], sizeof s_boot_lines[0], "%s", ui_up(m));
    snprintf(s_boot_lines[1], sizeof s_boot_lines[1], "%s", ui_up("Power bus ........ ok"));
    snprintf(s_boot_lines[2], sizeof s_boot_lines[2], "%s", ui_up("IFCS link ........ ok"));
    snprintf(s_boot_lines[3], sizeof s_boot_lines[3], "%s", ui_up("Sensor array ..... ok"));
    snprintf(s_boot_lines[4], sizeof s_boot_lines[4], "%s", ui_up("Shield emitters .. ok"));
    snprintf(s_boot_lines[5], sizeof s_boot_lines[5], "%.39s", ship ? ui_up(ship) : "");
    s_boot_nlines = 6;
}

void fx_boot(void) {
    if (s_mode == M_SPLASH || s_mode == M_TUNNEL) return;
    if (!fx_on()) { vmfd_audio_play(VMFD_SND_BOOT); return; }
    boot_text();
    static const uint16_t dur[6] = {1500, 1100, 2000, 1500, 1500, 3000};
    set_mode(M_BOOT, dur[style().boot]);
    vmfd_audio_play(VMFD_SND_BOOT);
}

void fx_page_changed(lv_obj_t *content) {
    vmfd_audio_play(VMFD_SND_PAGE);
    if (!fx_on() || !content || s_mode == M_BOOT || s_mode == M_EMP || s_mode == M_OFF || s_mode == M_SPLASH || s_mode == M_TUNNEL) return;
    int st = style().trans;
    if (st == TR_NONE) return;
    lv_obj_update_layout(content);
    lv_obj_get_coords(content, &s_trans_area);
    s_trans_style = st;
    set_mode(M_TRANS, st == TR_LCARS ? 360 : st == TR_FADE ? 220 : 280);
}

// ---- Alerts and sounds ------------------------------------------------------------------------

static int8_t s_ann_prev[10];
static int32_t s_hit_prev = -1, s_ping_prev = -1, s_voice_prev = -1, s_ref_prev = -1;
static int32_t s_bp_prev = -1, s_msn_prev = -1, s_money_prev = -1, s_qtsoon_prev = -1;
static uint32_t s_missile_next, s_last_hit_snd;
static int8_t s_pwr_prev = -1;
static bool s_emp_prev, s_veh_prev;
static float s_dmg_prev;

static void alerts(void) {
    if (vmfd_link() != VMFD_LINK_LIVE) return;
    uint32_t now = vmfd_millis();
    for (int i = 0; i < 10; i++) {
        int v = vmfd_i((uint16_t)(VF_ANN_PWR + i), 1);
        int was = s_ann_prev[i];
        if (was && v != was) {
            bool major = v == 5 || v == 6, minor = v == 3 || v == 4;
            bool was_major = was == 5 || was == 6, was_minor = was == 3 || was == 4;
            if (major && !was_major && VF_ANN_PWR + i != VF_ANN_MISL && VF_ANN_PWR + i != VF_ANN_HIT) vmfd_audio_play(VMFD_SND_WARNING);
            else if (minor && !was_minor && !was_major) vmfd_audio_play(VMFD_SND_CAUTION);
        }
        s_ann_prev[i] = (int8_t)v;
    }
    int misl = vmfd_i(VF_ANN_MISL, 1);
    if ((misl == 5 || misl == 6 || misl == 3 || misl == 4) && (int32_t)(now - s_missile_next) >= 0) {
        vmfd_audio_play(VMFD_SND_MISSILE);
        s_missile_next = now + 700;
    }
    int32_t hs = vmfd_i(VF_HIT_SEQ, 0);
    if (s_hit_prev >= 0 && hs != s_hit_prev && now - s_last_hit_snd > 250) {
        vmfd_audio_play(VMFD_SND_HIT);
        s_last_hit_snd = now;
    }
    s_hit_prev = hs;
    int32_t ps = vmfd_i(VF_PING_SEQ, 0);
    if (s_ping_prev >= 0 && ps != s_ping_prev) {
        vmfd_audio_play(VMFD_SND_PING);
        const char *from = vmfd_get_s(VF_PING_FROM);
        char t[112];
        snprintf(t, sizeof t, "Ping from %s", from && *from ? from : "your wing");
        ui_toast(t, SEV_CAUTION);
    }
    s_ping_prev = ps;
    // Patch check: once per run, say when something StarScreen reads stopped working.
    {
        static bool told;
        if (!told && vmfd_i(VF_PATCH_OK, 0) == 2) {
            told = true;
            const char *t = vmfd_get_s(VF_PATCH_TEXT);
            if (t && *t) ui_toast(t, SEV_CAUTION);
        }
    }
    // Crew mode: a call from someone on your crew.
    {
        static int32_t prev = -1;
        int32_t cs = vmfd_i(VF_CREW_CALL_SEQ, 0);
        if (prev >= 0 && cs != prev && vmfd_b(VF_CREW_ON)) {
            vmfd_audio_play(VMFD_SND_PING);
            vmfd_audio_haptic_pulse(200);
            const char *c = vmfd_get_s(VF_CREW_CALL);
            if (c && *c) ui_toast(c, SEV_CAUTION);
        }
        prev = cs;
    }
    // Panel wall: a hit sweeps across the panels from the side it came from. Each panel knows its
    // place (Settings) and flashes a little later the further it sits from that side.
    {
        static int32_t prev = -1;
        static uint32_t due;
        int32_t ws = vmfd_i(VF_WALL_HIT_SEQ, 0);
        int pos = g_settings.reserved[3];   // 0 none, 1 left, 2 centre, 3 right, 4 overhead, 5 low
        if (prev >= 0 && ws != prev && pos && fx_on() && s_mode == M_IDLE) {
            int side = vmfd_i(VF_WALL_HIT_SIDE, 0);
            // Steps from the hit side: left/right hits cross the wall; front/back start overhead.
            static const uint8_t steps[4][6] = {
                {0, 1, 1, 1, 0, 2},   // front
                {0, 1, 1, 1, 2, 0},   // back
                {0, 0, 1, 2, 1, 1},   // left
                {0, 2, 1, 0, 1, 1},   // right
            };
            due = now + 1 + steps[side & 3][pos < 6 ? pos : 0] * 110;
        }
        prev = ws;
        if (due && (int32_t)(now - due) >= 0) {
            due = 0;
            if (s_mode == M_IDLE) set_mode(M_FLASH, 140);
        }
    }
    // A refinery order is ready.
    int32_t rs = vmfd_i(VF_REF_SEQ, 0);
    if (s_ref_prev >= 0 && rs != s_ref_prev) {
        vmfd_audio_play(VMFD_SND_PING);
        const char *what = vmfd_get_s(VF_REF_LAST);
        char t[112];
        snprintf(t, sizeof t, "Refinery ready: %s", what && *what ? what : "an order");
        ui_toast(t, SEV_GOOD);
    }
    s_ref_prev = rs;
    // A new blueprint (from Game.log).
    int32_t bs = vmfd_i(VF_BP_SEQ, 0);
    if (s_bp_prev >= 0 && bs != s_bp_prev) {
        vmfd_audio_play(VMFD_SND_PING);
        const char *what = vmfd_get_s(VF_BP_LAST);
        char t[112];
        snprintf(t, sizeof t, "New blueprint: %s", what && *what ? what : "?");
        ui_toast(t, SEV_GOOD);
    }
    s_bp_prev = bs;
    // A contract ended: "Complete|title".
    int32_t ms = vmfd_i(VF_MSN_SEQ, 0);
    if (s_msn_prev >= 0 && ms != s_msn_prev) {
        const char *m = vmfd_get_s(VF_MSN_LAST);
        if (m && *m) {
            const char *bar = strchr(m, '|');
            bool ok = !strncmp(m, "Complete", 8), failed = !strncmp(m, "Fail", 4);
            char t[112];
            snprintf(t, sizeof t, "%s: %s", ok ? "Contract complete" : failed ? "Contract failed" : "Contract ended", bar ? bar + 1 : m);
            if (ok) vmfd_audio_play(VMFD_SND_PING);
            ui_toast(t, ok ? SEV_GOOD : failed ? SEV_WARNING : SEV_CAUTION);
        }
    }
    s_msn_prev = ms;
    // Fines, crimes, an impounded ship; purchases and claims stay in the log.
    int32_t ns = vmfd_i(VF_MONEY_SEQ, 0);
    if (s_money_prev >= 0 && ns != s_money_prev) {
        const char *m = vmfd_get_s(VF_MONEY_LAST);
        if (m && m[0] && m[1] == '|' && strchr("FCI", m[0])) {
            vmfd_audio_play(VMFD_SND_CAUTION);
            ui_toast(m + 2, m[0] == 'F' ? SEV_CAUTION : SEV_WARNING);
        }
    }
    s_money_prev = ns;
    // A minute before a quantum jump ends: a buzz and a note, so you can look away during it.
    int32_t qs = vmfd_i(VF_QT_SOON_SEQ, 0);
    if (s_qtsoon_prev >= 0 && qs != s_qtsoon_prev) {
        vmfd_audio_play(VMFD_SND_PING);
        vmfd_audio_haptic_pulse(450);
        float spare;
        char t[112];
        if (vmfd_get_f(VF_QT_SPARE_S, &spare)) {
            int m = (int)(fabsf(spare) / 60.0f + 0.5f);
            snprintf(t, sizeof t, spare >= 0 ? "Arriving in 1 min, %d min to spare" : "Arriving in 1 min, %d min late", m);
        } else {
            snprintf(t, sizeof t, "Arriving in 1 min");
        }
        ui_toast(t, SEV_CAUTION);
    }
    s_qtsoon_prev = qs;
    int32_t vs = vmfd_i(VF_VOICE_SEQ, 0);
    if (s_voice_prev >= 0 && vs != s_voice_prev) {
        vmfd_audio_play(VMFD_SND_VOICE);
        const char *t = vmfd_get_s(VF_VOICE_TEXT);
        if (t) {
            char m[80];
            snprintf(m, sizeof m, "Voice: %s", t);
            ui_toast(m, SEV_GOOD);
        }
    }
    s_voice_prev = vs;
    // The radio's track, when it changes.
    static char s_radio_prev[64];
    const char *rt = vmfd_b(VF_RADIO_ON) ? vmfd_get_s(VF_RADIO_TITLE) : NULL;
    if (rt && *rt && strcmp(rt, s_radio_prev)) {
        const char *r2 = vmfd_get_s(VF_RADIO_TITLE2);
        char m[150];
        snprintf(m, sizeof m, "Now playing: %s%s", rt, r2 ? r2 : "");
        ui_toast(m, SEV_NONE);
    }
    snprintf(s_radio_prev, sizeof s_radio_prev, "%s", rt ? rt : "");
}

// ---- The tick -----------------------------------------------------------------------------------

static void veil(void) {
    if (!s_veil) return;
    const char *msg = NULL;
    int page = ui_current_page();
    bool live = vmfd_link() == VMFD_LINK_LIVE && vmfd_b(VF_VEH_PRESENT) && fx_on();
    bool b;
    // Some ships never report a weapons or sensors switch, and the game then sends "off" for it:
    // a system counts as offline only once it has been seen on in this ship.
    static char ship[48];
    static bool wpn_seen, sens_seen;
    const char *name = vmfd_get_s(VF_VEH_NAME);
    if (strncmp(name ? name : "", ship, sizeof ship - 1)) {
        snprintf(ship, sizeof ship, "%s", name ? name : "");
        wpn_seen = sens_seen = false;
    }
    if (vmfd_get_b(VF_PWR_WEAPONS, &b) && b) wpn_seen = true;
    if (vmfd_get_b(VF_PWR_SENSORS, &b) && b) sens_seen = true;
    if (live) {
        if (page == PG_WPN && wpn_seen && vmfd_get_b(VF_PWR_WEAPONS, &b) && !b) msg = "Weapons offline";
        else if (page == PG_QT && vmfd_i(VF_QT_STATE, 0) == 1) msg = "Quantum drive offline";
        else if ((page == PG_CMBT || page == PG_SHIP) && sens_seen && vmfd_get_b(VF_PWR_SENSORS, &b) && !b) msg = "Sensors offline";
    }
    if (!msg || !s_content_ref || s_mode == M_OFF || s_mode == M_EMP) {
        lv_obj_add_flag(s_veil, LV_OBJ_FLAG_HIDDEN);
        return;
    }
    lv_area_t a;
    lv_obj_get_coords(s_content_ref, &a);
    lv_obj_set_pos(s_veil, a.x1, a.y1);
    lv_obj_set_size(s_veil, lv_area_get_width(&a), lv_area_get_height(&a));
    ui_set_text(s_veil_label, ui_up(msg));
    lv_obj_center(s_veil_label);
    lv_obj_remove_flag(s_veil, LV_OBJ_FLAG_HIDDEN);
}

static void glitch(float dmg, float hull, bool force) {
    int want = 0;
    if ((fx_on() && s_mode == M_IDLE) || force) {
        want = (int)(dmg * (BARS + 1));
        if (hull >= 0 && hull < 0.3f && (rnd() % 100) < 12) want += 1;
        if (want > BARS) want = BARS;
    }
    for (int i = 0; i < BARS; i++) {
        lv_obj_t *b = s_bars[i];
        if (!b) continue;
        if (i >= want || (rnd() % 100) < 35) {
            lv_obj_add_flag(b, LV_OBJ_FLAG_HIDDEN);
            continue;
        }
        int h = 1 + (int)(rnd() % 6u), y = (int)(rnd() % (uint32_t)(g_h - h));
        int w = g_w / 6 + (int)(rnd() % (uint32_t)(g_w * 5 / 6)), x = (int)(rnd() % (uint32_t)(g_w - w + 1));
        uint32_t cols[4] = {T->text, T->accent, T->warning, T->bg};
        lv_obj_set_style_bg_color(b, C(cols[rnd() % 4]), 0);
        lv_obj_set_style_bg_opa(b, (lv_opa_t)(LV_OPA_30 + rnd() % 50), 0);
        lv_obj_set_pos(b, x, y);
        lv_obj_set_size(b, w, h);
        lv_obj_remove_flag(b, LV_OBJ_FLAG_HIDDEN);
    }
}

void fx_tick(void) {
    if (!s_full) return;
    uint32_t now = vmfd_millis();
    wave_tick(now);
    alerts();
    bool live = vmfd_link() == VMFD_LINK_LIVE;
    bool veh = live && vmfd_b(VF_VEH_PRESENT);
    bool pwr_known, pwr = true;
    pwr_known = veh && vmfd_get_b(VF_PWR_PLANTS, &pwr);
    // The game's "power off" keeps the plants, coolers and life support running: the ship is off
    // when everything you fly with is (engines, weapons, sensors, gravity, shields).
    if (pwr_known && pwr) {
        static const uint16_t flying[] = {VF_PWR_ENGINES, VF_PWR_WEAPONS, VF_PWR_SENSORS, VF_PWR_GRAVITY, VF_PWR_SHIELD_GEN};
        bool any = false, known = true;
        for (unsigned k = 0; k < sizeof flying / sizeof flying[0]; k++) {
            bool on = false;
            if (!vmfd_get_b(flying[k], &on)) { known = false; break; }
            any |= on;
        }
        if (known && !any) pwr = false;
    }
    bool emp = veh && vmfd_b(VF_EMP);
    float hull = vmfd_f(VF_HULL, -1);
    float dmg = vmfd_f(VF_DMG_PULSE, 0);

    // Power and EMP.
    if (emp && !s_emp_prev) {
        vmfd_audio_play(VMFD_SND_EMP);
        if (fx_on() && s_mode != M_SPLASH) set_mode(M_EMP, 0);
    }
    if (pwr_known) {
        if (s_pwr_prev == 1 && !pwr && !emp) {
            vmfd_audio_play(VMFD_SND_POWER_DOWN);
            // Powered off is a state, not an effect: shown with effects off too.
            if (s_mode != M_SPLASH) set_mode(M_OFF, 0);
        }
        if ((s_pwr_prev == 0 || (s_emp_prev && !emp)) && pwr) fx_boot();
        s_pwr_prev = pwr ? 1 : 0;
    } else if (!veh) {
        s_pwr_prev = -1;
    }
    if (veh && !s_veh_prev && pwr_known && pwr) fx_boot();   // a panel joining a powered ship
    if (s_mode == M_EMP && !emp) set_mode(M_IDLE, 0);
    if (s_mode == M_OFF && (pwr || !pwr_known || emp)) set_mode(emp ? M_EMP : M_IDLE, 0);
    // Sitting down in a ship that's off: its pages, powered off until it powers up.
    if (veh && pwr_known && !pwr && !emp && s_mode == M_IDLE) set_mode(M_OFF, 0);
    if (!veh && (s_mode == M_OFF || s_mode == M_EMP)) set_mode(M_IDLE, 0);
    if (s_mode == M_OFF) {  // "Powering on..." goes back to "Tap to power on" if the ship stays off
        static bool was_asked;
        bool asked = s_off_tap && now - s_off_tap < 4000;
        if (asked != was_asked) { was_asked = asked; if (s_full) lv_obj_invalidate(s_full); }
    }
    s_emp_prev = emp;
    s_veh_prev = veh;

    // A heavy hit flashes the whole screen.
    if (fx_on() && dmg > 0.45f && s_dmg_prev <= 0.45f && s_mode == M_IDLE) set_mode(M_FLASH, 140);
    s_dmg_prev = dmg;

    // Timed effects end; running ones redraw.
    if ((s_mode == M_BOOT || s_mode == M_TRANS || s_mode == M_FLASH) && !s_forced && now - s_t0 >= s_dur) set_mode(M_IDLE, 0);
    // The quantum tunnel: on while travelling (unless tapped away), a white flash on the way out.
    {
        bool qt = live && veh && vmfd_i(VF_QT_STATE, 0) == 4;
        if (!qt) { s_tunnel_skip = false; s_qt_total = 0; }
        if (qt && !s_tunnel_skip && cinematics_on() && fx_on() && s_mode == M_IDLE && !ui_holo_leaving()) set_mode(M_TUNNEL, 0);
        if (s_mode == M_TUNNEL && !qt) {
            set_mode(M_FLASH, 260);
            vmfd_audio_play(VMFD_SND_PAGE);
        }
        if (s_mode == M_TUNNEL) {
            static uint32_t last;
            if (now - last >= 66) { last = now; lv_obj_invalidate(s_full); }
        }
    }
    if (s_mode == M_SPLASH) {
        // Ends on its own clock (the still card when effects are off is frozen, so it times out here).
        if (now - s_t0 >= s_dur) { s_forced = false; set_mode(M_IDLE, 0); }
        else if (!s_forced) {
            static uint32_t last;
            if (now - last >= 30) { last = now; lv_obj_invalidate(s_full); }
        }
    }
    if (s_mode == M_TRANS || s_mode == M_BOOT) {
        float p = progress();
        if (s_mode == M_TRANS) trans_dirty(s_prev_p, p);
        else boot_dirty(s_prev_p, p);
        s_prev_p = p;
    } else if (s_mode == M_EMP || s_mode == M_FLASH) {
        // Static and flashes: about 30 frames a second is plenty.
        static uint32_t last;
        if (now - last >= 33) { last = now; lv_obj_invalidate(s_full); }
    }
    static uint32_t last_glitch;
    if (now - last_glitch >= 60) {
        last_glitch = now;
        glitch(veh ? dmg : 0, veh ? hull : -1, false);
        veil();
    }
}

// ---- Test hooks (simulator) -----------------------------------------------------------------------

// Shows an effect frozen at progress p: 1 boot, 2 transition, 3 EMP, 4 power off, 5 damage bars,
// 6 the StarScreen splash, 7 end the splash.
void vmfd_ui_fx_freeze(int which, float p) {
    if (!s_full) return;
    if (which == 7) {   // no splash (screenshots of pages at rest)
        s_splashed = true;
        if (s_mode == M_SPLASH) { s_forced = false; set_mode(M_IDLE, 0); }
        return;
    }
    if (which == 5) {
        glitch(0.9f, 0.2f, true);
        return;
    }
    if (which == 1) { boot_text(); set_mode(M_BOOT, 1000); }
    if (which == 2) {
        lv_obj_update_layout(s_content_ref);
        lv_obj_get_coords(s_content_ref, &s_trans_area);
        s_trans_style = style().trans;
        set_mode(M_TRANS, 300);
    }
    if (which == 3) set_mode(M_EMP, 0);
    if (which == 4) set_mode(M_OFF, 0);
    if (which == 6) set_mode(M_SPLASH, SPLASH_TOTAL);
    if (which == 8) set_mode(M_TUNNEL, 0);   // the quantum tunnel (or wormhole, with qt_jump set)
    if (which == 8) set_mode(M_TUNNEL, 0);
    s_forced = true;
    s_forced_p = p;
    lv_obj_invalidate(s_full);
}
