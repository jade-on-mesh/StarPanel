// StarScreen UI infrastructure: theme selection, fonts, chrome, overlays, widgets and state helpers.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>

#include "vmfd_audio.h"
#include "vmfd_ui_int.h"
#include "vmfd_internal.h"
#include "src/widgets/label/lv_label_private.h"
#include "src/misc/lv_text_private.h"
#include "vmfd_line.h"
static void squeeze_caps(void);

// StarTrip's console colours, in the order blocks and buttons take them: lavender, periwinkle,
// peach, salmon, gold, ice blue, rose. Orange stays the theme's accent (the elbow, the page shown).
static lv_obj_t *s_trip_title;  // StarTrip: the page's name in big letters at the top right
static lv_obj_t *s_trip_bar, *s_trip_row, *s_trip_cap;  // StarTrip: the orange top bar, the row on it, the end cap
static void trip_fit_title(const char *name);
static int s_title_w;
static int s_trip_panel;  // panels built on this page so far (each takes the next colour)
static uint32_t trip_color(int i) {
    static const uint32_t c[] = {0xCC99CC, 0x9999FF, 0xFF9966, 0xCC6666, 0xFFCC66, 0x99CCFF, 0xCC6699};
    return c[((i % 7) + 7) % 7];
}
static void squeeze_col(lv_obj_t *col);
#ifndef LV_LABEL_DOT_END_INV
#define LV_LABEL_DOT_END_INV 0xFFFFFFFF  /* as in lv_label.c */
#endif

const vmfd_theme_t *T;
vmfd_fonts_t F;
vmfd_layout_t g_layout;
int g_w, g_h;
bool g_compact;
vmfd_settings_t g_settings;

static int s_theme = -1;          // current theme index
static int s_forced_theme = -1;   // simulator override
static int s_page = PG_FLT;
static bool s_dead;
static int s_last_op = -1;

__attribute__((weak)) const char *vmfd_board_link_hint(void) { return "Start StarScreen on your PC and connect this panel by USB."; }

static lv_obj_t *s_content, *s_rail, *s_actions, *s_top_name, *s_top_badge, *s_top_page, *s_top_link, *s_top_clock;
static lv_obj_t *s_strip_lamps[10];
static lv_obj_t *s_overlay, *s_overlay_title, *s_overlay_text, *s_dead_tint, *s_toast;
// The death recap inside the KIA overlay, and the arrival title.
static lv_obj_t *s_dead_card, *s_dead_cause, *s_dead_where, *s_dead_rows[4], *s_arrive, *s_arrive_title, *s_arrive_sub;
static int32_t s_arrive_prev = -1;
static lv_obj_t *s_gnd;
static uint32_t s_gnd_next_snd;
static uint32_t s_arrive_until;
static char s_arrive_t[64], s_arrive_s[64];
static lv_timer_t *s_toast_timer;
static int s_top_h, s_rail_w, s_act_w, s_strip_h;
// Out of a vehicle the annunciators (PWR, WPN, THR...) mean nothing: the screen is built without
// them while on foot, and rebuilt with them once you're in a vehicle for a moment.
static uint32_t s_foot_since;
static int s_crus_side;  // Crusader toggle tags: 0 = bar right of the name, 1 = left

// ---- Fonts and theme --------------------------------------------------------------------------

LV_FONT_DECLARE(vmfd_barlow_ci_12)
LV_FONT_DECLARE(vmfd_barlow_ci_14)
LV_FONT_DECLARE(vmfd_barlow_ci_16)
LV_FONT_DECLARE(vmfd_barlow_ci_20)
LV_FONT_DECLARE(vmfd_barlow_ci_24)
LV_FONT_DECLARE(vmfd_barlow_ci_28)
LV_FONT_DECLARE(vmfd_barlow_ci_32)
LV_FONT_DECLARE(vmfd_barlow_ci_40)
LV_FONT_DECLARE(vmfd_barlow_ci_48)
LV_FONT_DECLARE(vmfd_sq_12)
LV_FONT_DECLARE(vmfd_sq_14)
LV_FONT_DECLARE(vmfd_sq_16)
LV_FONT_DECLARE(vmfd_sq_20)
LV_FONT_DECLARE(vmfd_sq_24)
LV_FONT_DECLARE(vmfd_sq_28)
LV_FONT_DECLARE(vmfd_sq_32)
LV_FONT_DECLARE(vmfd_sq_40)
LV_FONT_DECLARE(vmfd_sq_48)
LV_FONT_DECLARE(vmfd_barlow_c_12)
LV_FONT_DECLARE(vmfd_cp_12)
LV_FONT_DECLARE(vmfd_cp_14)
LV_FONT_DECLARE(vmfd_cp_16)
LV_FONT_DECLARE(vmfd_cp_20)
LV_FONT_DECLARE(vmfd_cp_24)
LV_FONT_DECLARE(vmfd_cp_28)
LV_FONT_DECLARE(vmfd_cp_32)
LV_FONT_DECLARE(vmfd_cp_40)
LV_FONT_DECLARE(vmfd_cp_48)
LV_FONT_DECLARE(vmfd_ant_12)
LV_FONT_DECLARE(vmfd_ant_14)
LV_FONT_DECLARE(vmfd_ant_16)
LV_FONT_DECLARE(vmfd_ant_20)
LV_FONT_DECLARE(vmfd_ant_24)
LV_FONT_DECLARE(vmfd_ant_28)
LV_FONT_DECLARE(vmfd_ant_32)
LV_FONT_DECLARE(vmfd_ant_40)
LV_FONT_DECLARE(vmfd_ant_48)
LV_FONT_DECLARE(vmfd_tit_12)
LV_FONT_DECLARE(vmfd_tit_14)
LV_FONT_DECLARE(vmfd_tit_16)
LV_FONT_DECLARE(vmfd_tit_20)
LV_FONT_DECLARE(vmfd_tit_24)
LV_FONT_DECLARE(vmfd_tit_28)
LV_FONT_DECLARE(vmfd_tit_32)
LV_FONT_DECLARE(vmfd_tit_40)
LV_FONT_DECLARE(vmfd_tit_48)
LV_FONT_DECLARE(vmfd_aw_12)
LV_FONT_DECLARE(vmfd_aw_14)
LV_FONT_DECLARE(vmfd_aw_16)
LV_FONT_DECLARE(vmfd_aw_20)
LV_FONT_DECLARE(vmfd_aw_24)
LV_FONT_DECLARE(vmfd_aw_28)
LV_FONT_DECLARE(vmfd_aw_32)
LV_FONT_DECLARE(vmfd_aw_40)
LV_FONT_DECLARE(vmfd_aw_48)
LV_FONT_DECLARE(vmfd_sofia_12)
LV_FONT_DECLARE(vmfd_sofia_14)
LV_FONT_DECLARE(vmfd_sofia_16)
LV_FONT_DECLARE(vmfd_sofia_20)
LV_FONT_DECLARE(vmfd_sofia_24)
LV_FONT_DECLARE(vmfd_sofia_28)
LV_FONT_DECLARE(vmfd_sofia_32)
LV_FONT_DECLARE(vmfd_sofia_40)
LV_FONT_DECLARE(vmfd_sofia_48)
LV_FONT_DECLARE(vmfd_kode_12)
LV_FONT_DECLARE(vmfd_kode_14)
LV_FONT_DECLARE(vmfd_kode_16)
LV_FONT_DECLARE(vmfd_kode_20)
LV_FONT_DECLARE(vmfd_kode_24)
LV_FONT_DECLARE(vmfd_kode_28)
LV_FONT_DECLARE(vmfd_kode_32)
LV_FONT_DECLARE(vmfd_kode_40)
LV_FONT_DECLARE(vmfd_kode_48)
LV_FONT_DECLARE(vmfd_mono_12)
LV_FONT_DECLARE(vmfd_mono_14)
LV_FONT_DECLARE(vmfd_mono_16)
LV_FONT_DECLARE(vmfd_mono_20)
LV_FONT_DECLARE(vmfd_mono_24)
LV_FONT_DECLARE(vmfd_mono_28)
LV_FONT_DECLARE(vmfd_mono_32)
LV_FONT_DECLARE(vmfd_mono_40)
LV_FONT_DECLARE(vmfd_mono_48)
LV_FONT_DECLARE(vmfd_orb_12)
LV_FONT_DECLARE(vmfd_orb_14)
LV_FONT_DECLARE(vmfd_orb_16)
LV_FONT_DECLARE(vmfd_orb_20)
LV_FONT_DECLARE(vmfd_orb_24)
LV_FONT_DECLARE(vmfd_orb_28)
LV_FONT_DECLARE(vmfd_orb_32)
LV_FONT_DECLARE(vmfd_orb_40)
LV_FONT_DECLARE(vmfd_orb_48)
LV_FONT_DECLARE(vmfd_exo_12)
LV_FONT_DECLARE(vmfd_exo_14)
LV_FONT_DECLARE(vmfd_exo_16)
LV_FONT_DECLARE(vmfd_exo_20)
LV_FONT_DECLARE(vmfd_exo_24)
LV_FONT_DECLARE(vmfd_exo_28)
LV_FONT_DECLARE(vmfd_exo_32)
LV_FONT_DECLARE(vmfd_exo_40)
LV_FONT_DECLARE(vmfd_exo_48)
LV_FONT_DECLARE(vmfd_exoi_12)
LV_FONT_DECLARE(vmfd_exoi_14)
LV_FONT_DECLARE(vmfd_exoi_16)
LV_FONT_DECLARE(vmfd_exoi_20)
LV_FONT_DECLARE(vmfd_exoi_24)
LV_FONT_DECLARE(vmfd_exoi_28)
LV_FONT_DECLARE(vmfd_exoi_32)
LV_FONT_DECLARE(vmfd_exoi_40)
LV_FONT_DECLARE(vmfd_exoi_48)
LV_FONT_DECLARE(vmfd_wide_12)
LV_FONT_DECLARE(vmfd_barlow_c_14)
LV_FONT_DECLARE(vmfd_wide_14)
LV_FONT_DECLARE(vmfd_barlow_c_16)
LV_FONT_DECLARE(vmfd_wide_16)
LV_FONT_DECLARE(vmfd_barlow_c_20)
LV_FONT_DECLARE(vmfd_wide_20)
LV_FONT_DECLARE(vmfd_barlow_c_24)
LV_FONT_DECLARE(vmfd_wide_24)
LV_FONT_DECLARE(vmfd_barlow_c_28)
LV_FONT_DECLARE(vmfd_wide_28)
LV_FONT_DECLARE(vmfd_barlow_c_32)
LV_FONT_DECLARE(vmfd_wide_32)
LV_FONT_DECLARE(vmfd_barlow_c_40)
LV_FONT_DECLARE(vmfd_wide_40)
LV_FONT_DECLARE(vmfd_barlow_c_48)
LV_FONT_DECLARE(vmfd_wide_48)

// Boards with little flash (the CYDs, all small screens) leave out the 40 and 48 px sizes, which
// take a third of the firmware and that a small screen never asks for: they get the 32.
#ifdef VMFD_SMALL_FONTS
#define F40(n) (&n##_32)
#define F48(n) (&n##_32)
#else
#define F40(n) (&n##_40)
#define F48(n) (&n##_48)
#endif

static const lv_font_t *font_size(int px) {
    if (T && T->font == VT_FONT_BARLOW_CI) {
        switch (px) {
            case 12: return &vmfd_barlow_ci_12;
            case 14: return &vmfd_barlow_ci_14;
            case 16: return &vmfd_barlow_ci_16;
            case 20: return &vmfd_barlow_ci_20;
            case 24: return &vmfd_barlow_ci_24;
            case 28: return &vmfd_barlow_ci_28;
            case 32: return &vmfd_barlow_ci_32;
            case 40: return F40(vmfd_barlow_ci);
            default: return F48(vmfd_barlow_ci);
        }
    }
    if (T && T->font == VT_FONT_BARLOW_C) {
        switch (px) {
            case 12: return &vmfd_barlow_c_12; case 14: return &vmfd_barlow_c_14; case 16: return &vmfd_barlow_c_16;
            case 20: return &vmfd_barlow_c_20; case 24: return &vmfd_barlow_c_24; case 28: return &vmfd_barlow_c_28;
            case 32: return &vmfd_barlow_c_32; case 40: return F40(vmfd_barlow_c); default: return F48(vmfd_barlow_c);
        }
    }
    if (T && T->font == VT_FONT_ORB && !(g_compact && px < 20)) {
        switch (px) {
            case 12: return &vmfd_orb_12; case 14: return &vmfd_orb_14; case 16: return &vmfd_orb_16;
            case 20: return &vmfd_orb_20; case 24: return &vmfd_orb_24; case 28: return &vmfd_orb_28;
            case 32: return &vmfd_orb_32; case 40: return F40(vmfd_orb); default: return F48(vmfd_orb);
        }
    }
    if (T && T->font == VT_FONT_EXOI) {
        switch (px) {
            case 12: return &vmfd_exoi_12; case 14: return &vmfd_exoi_14; case 16: return &vmfd_exoi_16;
            case 20: return &vmfd_exoi_20; case 24: return &vmfd_exoi_24; case 28: return &vmfd_exoi_28;
            case 32: return &vmfd_exoi_32; case 40: return F40(vmfd_exoi); default: return F48(vmfd_exoi);
        }
    }
    if (T && T->font == VT_FONT_EXO) {
        switch (px) {
            case 12: return &vmfd_exo_12; case 14: return &vmfd_exo_14; case 16: return &vmfd_exo_16;
            case 20: return &vmfd_exo_20; case 24: return &vmfd_exo_24; case 28: return &vmfd_exo_28;
            case 32: return &vmfd_exo_32; case 40: return F40(vmfd_exo); default: return F48(vmfd_exo);
        }
    }
    if (T && T->font == VT_FONT_ANT) {
        switch (px) {
            case 12: return &vmfd_ant_12; case 14: return &vmfd_ant_14; case 16: return &vmfd_ant_16;
            case 20: return &vmfd_ant_20; case 24: return &vmfd_ant_24; case 28: return &vmfd_ant_28;
            case 32: return &vmfd_ant_32; case 40: return F40(vmfd_ant); default: return F48(vmfd_ant);
        }
    }
    if (T && T->font == VT_FONT_TIT) {
        switch (px) {
            case 12: return &vmfd_tit_12; case 14: return &vmfd_tit_14; case 16: return &vmfd_tit_16;
            case 20: return &vmfd_tit_20; case 24: return &vmfd_tit_24; case 28: return &vmfd_tit_28;
            case 32: return &vmfd_tit_32; case 40: return F40(vmfd_tit); default: return F48(vmfd_tit);
        }
    }
    if (T && T->font == VT_FONT_SOFIA) {
        switch (px) {
            case 12: return &vmfd_sofia_12; case 14: return &vmfd_sofia_14; case 16: return &vmfd_sofia_16;
            case 20: return &vmfd_sofia_20; case 24: return &vmfd_sofia_24; case 28: return &vmfd_sofia_28;
            case 32: return &vmfd_sofia_32; case 40: return F40(vmfd_sofia); default: return F48(vmfd_sofia);
        }
    }
    if (T && T->font == VT_FONT_KODE) {
        switch (px) {
            case 12: return &vmfd_kode_12; case 14: return &vmfd_kode_14; case 16: return &vmfd_kode_16;
            case 20: return &vmfd_kode_20; case 24: return &vmfd_kode_24; case 28: return &vmfd_kode_28;
            case 32: return &vmfd_kode_32; case 40: return F40(vmfd_kode); default: return F48(vmfd_kode);
        }
    }
    if (T && T->font == VT_FONT_MONO) {
        switch (px) {
            case 12: return &vmfd_mono_12; case 14: return &vmfd_mono_14; case 16: return &vmfd_mono_16;
            case 20: return &vmfd_mono_20; case 24: return &vmfd_mono_24; case 28: return &vmfd_mono_28;
            case 32: return &vmfd_mono_32; case 40: return F40(vmfd_mono); default: return F48(vmfd_mono);
        }
    }
    if (T && T->font == VT_FONT_CP) {
        switch (px) {
            case 12: return &vmfd_cp_12; case 14: return &vmfd_cp_14; case 16: return &vmfd_cp_16;
            case 20: return &vmfd_cp_20; case 24: return &vmfd_cp_24; case 28: return &vmfd_cp_28;
            case 32: return &vmfd_cp_32; case 40: return F40(vmfd_cp); default: return F48(vmfd_cp);
        }
    }
    // Michroma is very wide: on the small screens the small text drops to the condensed face and
    // only values and headings stay in it.
    if (T && T->font == VT_FONT_WIDE && !(g_compact && px < 20)) {
        switch (px) {
            case 12: return &vmfd_wide_12; case 14: return &vmfd_wide_14; case 16: return &vmfd_wide_16;
            case 20: return &vmfd_wide_20; case 24: return &vmfd_wide_24; case 28: return &vmfd_wide_28;
            case 32: return &vmfd_wide_32; case 40: return F40(vmfd_wide); default: return F48(vmfd_wide);
        }
    }
    // Audiowide is wide too, and steps down the same way.
    if (T && T->font == VT_FONT_AW && !(g_compact && px < 20)) {
        switch (px) {
            case 12: return &vmfd_aw_12; case 14: return &vmfd_aw_14; case 16: return &vmfd_aw_16;
            case 20: return &vmfd_aw_20; case 24: return &vmfd_aw_24; case 28: return &vmfd_aw_28;
            case 32: return &vmfd_aw_32; case 40: return F40(vmfd_aw); default: return F48(vmfd_aw);
        }
    }
    if (T && (T->font == VT_FONT_SQ || T->font == VT_FONT_WIDE || T->font == VT_FONT_ORB || T->font == VT_FONT_AW)) {
        switch (px) {
            case 12: return &vmfd_sq_12;
            case 14: return &vmfd_sq_14;
            case 16: return &vmfd_sq_16;
            case 20: return &vmfd_sq_20;
            case 24: return &vmfd_sq_24;
            case 28: return &vmfd_sq_28;
            case 32: return &vmfd_sq_32;
            case 40: return F40(vmfd_sq);
            default: return F48(vmfd_sq);
        }
    }
    switch (px) {
        case 12: return &lv_font_montserrat_12;
        case 14: return &lv_font_montserrat_14;
        case 16: return &lv_font_montserrat_16;
        case 20: return &lv_font_montserrat_20;
        case 24: return &lv_font_montserrat_24;
        case 28: return &lv_font_montserrat_28;
        case 32: return &lv_font_montserrat_32;
        case 40: return F40(lv_font_montserrat);
        default: return F48(lv_font_montserrat);
    }
}

// The theme's face at a pixel size (12..48), for layouts with their own scale.
const lv_font_t *ui_font_px(int px) { return font_size(px); }

static int step_up(int px) {
    static const int sizes[] = {12, 14, 16, 20, 24, 28, 32, 40, 48};
    for (int i = 0; i < 8; i++) if (sizes[i] == px) return sizes[i + 1];
    return 48;
}

static int step_down(int px) {
    static const int sizes[] = {12, 14, 16, 20, 24, 28, 32, 40, 48};
    for (int i = 1; i < 9; i++) if (sizes[i] == px) return sizes[i - 1];
    return 12;
}

// The smallest text, below every theme's 12 px: only for words that would otherwise be cut short.
#define FIT_MIN_PX 10

// ---- Keeping text inside its box ---------------------------------------------------------------
// A label whose text is wider or taller than the box it sits in steps down through the theme's
// font sizes until it fits; if even the smallest is too wide, it ends in an ellipsis. Labels that
// wrap onto several lines, and labels in boxes that grow with them, are left alone.

static int font_px(const lv_font_t *f) {
    static const int sizes[] = {12, 14, 16, 20, 24, 28, 32, 40, 48};
    for (int i = 0; i < 9; i++) if (font_size(sizes[i]) == f) return sizes[i];
    if (f == &lv_font_unscii_16) return 16;  // the bitmap mono face steps down to the theme's 14
    if (f == &lv_font_montserrat_10) return FIT_MIN_PX;
    return 0;
}

static void fit_label(lv_obj_t *l, bool dots);

// A label's whole text. In dot mode LVGL writes the "..." into the text it keeps (saving the
// letters it covered), so lv_label_get_text gives the shortened text: put the letters back.
static const char *full_text(lv_obj_t *l, char *buf, size_t n) {
    lv_label_t *lb = (lv_label_t *)l;
    if (lb->long_mode != LV_LABEL_LONG_DOT || lb->dot_end == LV_LABEL_DOT_END_INV || !lb->text) return lb->text;
    uint32_t byte_i = lv_text_encoded_get_byte_id(lb->text, lb->dot_end - LV_LABEL_DOT_NUM);
    const char *saved = lb->dot_tmp_alloc ? lb->dot.tmp_ptr : lb->dot.tmp;
    if (!saved || byte_i >= n) return lb->text;
    memcpy(buf, lb->text, byte_i);
    snprintf(buf + byte_i, n - byte_i, "%s", saved);
    return buf;
}

// A label's own font and letter spacing, kept when fitting first makes it smaller.
typedef struct { lv_obj_t *label; const lv_font_t *font; int32_t ls; } fit_own_t;
static void fit_own_free_cb(lv_event_t *e) { ((fit_own_t *)lv_event_get_user_data(e))->label = NULL; }

// Remember a label's own size (and spacing) before fitting first changes it, for ui_set_text to
// go back to.
static void remember_own(lv_obj_t *l) {
    if (lv_obj_get_user_data(l)) return;
    // From the system heap on first use, not static RAM (the CYDs have none to spare).
    enum { N_OWNS = 160 };
    static fit_own_t *owns;
    static int n_owns;
    if (!owns && !(owns = calloc(N_OWNS, sizeof *owns))) return;
    fit_own_t *o = NULL;
    for (int i = 0; i < n_owns; i++) if (!owns[i].label) { o = &owns[i]; break; }
    if (!o && n_owns < N_OWNS) o = &owns[n_owns++];
    if (!o) return;
    o->label = l;
    o->font = lv_obj_get_style_text_font(l, 0);
    o->ls = lv_obj_get_style_text_letter_space(l, 0);
    lv_obj_set_user_data(l, o);
    lv_obj_add_event_cb(l, fit_own_free_cb, LV_EVENT_DELETE, o);
}

void ui_fit_label(lv_obj_t *l) { fit_label(l, false); }

static void fit_label(lv_obj_t *l, bool dots) {
    if (!l || !lv_obj_check_type(l, &lv_label_class)) return;
    lv_obj_t *p = lv_obj_get_parent(l);
    if (!p) return;
    bool content_w = lv_obj_get_style_width(l, 0) == LV_SIZE_CONTENT;
    if (content_w && lv_obj_get_style_width(p, 0) == LV_SIZE_CONTENT && lv_obj_get_style_height(p, 0) == LV_SIZE_CONTENT) return;
    char whole[160];
    const char *txt = full_text(l, whole, sizeof whole);
    if (!txt || !*txt) return;
    // Wrapping text finds its own lines; a single word cannot wrap, so it is fitted like the rest.
    if (!content_w && lv_label_get_long_mode(l) == LV_LABEL_LONG_WRAP && (strchr(txt, ' ') || strchr(txt, '\n'))) return;
    int room_w = lv_obj_get_content_width(p), room_h = lv_obj_get_content_height(p);
    if (!content_w) { int lw = lv_obj_get_content_width(l); if (lw > 0 && lw < room_w) room_w = lw; }
    if (lv_obj_get_style_width(p, 0) == LV_SIZE_CONTENT) room_w = LV_COORD_MAX;
    if (lv_obj_get_style_height(p, 0) == LV_SIZE_CONTENT) room_h = LV_COORD_MAX;
    if (room_w <= 4 || room_h <= 4) return;
    const lv_font_t *f = lv_obj_get_style_text_font(l, 0);
    int ls = lv_obj_get_style_text_letter_space(l, 0), lsp = lv_obj_get_style_text_line_space(l, 0);
    lv_point_t sz;
    lv_text_get_size(&sz, txt, f, ls, lsp, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
    // Height is judged by the letters, not the line box: capitals stand about 60% of the line.
    bool caps = true;
    for (const char *c = txt; *c; c++) if (*c >= 'a' && *c <= 'z') { caps = false; break; }
    int lh = lv_font_get_line_height(f);
    sz.y -= lh - lh * (caps ? 6 : 8) / 10;
    if (sz.x <= room_w + 1 && sz.y <= room_h + 2) return;
    // A name of two or more words that is too wide (a tile's "Power plants") goes onto two lines
    // first, when its box has the height to spare: only for text set once, as pages are built.
    // (A button's name, sized to its button, counts too.)
    bool btn_name = !content_w && lv_obj_check_type(p, &lv_button_class) && lv_obj_get_child_count(p) == 1;
    if (dots && (content_w || btn_name) && sz.x > room_w + 1 && !strchr(txt, '\n') && strchr(txt, ' ') && strlen(txt) < sizeof whole) {
        int others = 0;
        for (uint32_t i = 0; i < lv_obj_get_child_count(p); i++) {
            lv_obj_t *c = lv_obj_get_child(p, (int32_t)i);
            if (c != l && !lv_obj_has_flag(c, LV_OBJ_FLAG_HIDDEN)) others += lv_obj_get_height(c);
        }
        int line = lv_font_get_line_height(f);
        if (room_h != LV_COORD_MAX && others + 2 * line + lsp <= room_h) {
            // Break at the space nearest the middle.
            char two[160];
            snprintf(two, sizeof two, "%s", txt);
            int len = (int)strlen(two), best = -1;
            for (int i = 0; i < len; i++) if (two[i] == ' ' && (best < 0 || abs(i - len / 2) < abs(best - len / 2))) best = i;
            two[best] = '\n';
            lv_label_set_text(l, two);
            lv_obj_set_style_text_align(l, LV_TEXT_ALIGN_CENTER, 0);
            if (btn_name) { lv_label_set_long_mode(l, LV_LABEL_LONG_CLIP); lv_obj_set_height(l, LV_SIZE_CONTENT); lv_obj_center(l); }
            snprintf(whole, sizeof whole, "%s", two);
            txt = whole;
            lv_text_get_size(&sz, txt, f, ls, lsp, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
            if (sz.x <= room_w + 1) return;
        }
    }
    int px = font_px(f);
    while (px > FIT_MIN_PX && (sz.x > room_w + 1 || sz.y > room_h + 2)) {
        px = px > 12 ? step_down(px) : FIT_MIN_PX;
        f = px == FIT_MIN_PX ? &lv_font_montserrat_10 : font_size(px);
        if (ls > 0) ls--;
        lv_text_get_size(&sz, txt, f, ls, lsp, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
        lh = lv_font_get_line_height(f);
        sz.y -= lh - lh * (caps ? 6 : 8) / 10;
    }
    if (px) {
        remember_own(l);
        lv_obj_set_style_text_font(l, f, 0);
        lv_obj_set_style_text_letter_space(l, ls, 0);
    }
    if (dots && sz.x > room_w + 1 && strlen(txt) > 3) {
        lv_label_set_long_mode(l, LV_LABEL_LONG_DOT);
        lv_obj_set_width(l, room_w);
    }
}

static void fit_tree(lv_obj_t *o) {
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) {
        lv_obj_t *c = lv_obj_get_child(o, (int32_t)i);
        if (lv_obj_check_type(c, &lv_label_class)) fit_label(c, true);
        else fit_tree(c);
    }
}

static void shrink_labels(lv_obj_t *o) {
    // One font size smaller for every label under o.
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) {
        lv_obj_t *c = lv_obj_get_child(o, (int32_t)i);
        if (lv_obj_check_type(c, &lv_label_class)) {
            int px = font_px(lv_obj_get_style_text_font(c, 0));
            if (px > 12) lv_obj_set_style_text_font(c, font_size(step_down(px)), 0);
        } else shrink_labels(c);
    }
}

static bool fit_rows(lv_obj_t *o) {
    // A row of items wider than its box (one that is not meant to scroll) gets smaller text
    // throughout until it fits. Returns true if anything changed.
    bool changed = false;
    // Any box that is not meant to scroll and whose contents reach past its edges. (Scrolling
    // lists keep the scrollable flag; plain boxes have it removed.)
    if (!lv_obj_has_flag(o, LV_OBJ_FLAG_SCROLLABLE) && lv_obj_get_child_count(o) > 0 &&
        (lv_obj_get_scroll_right(o) > 1 || lv_obj_get_scroll_left(o) > 1 || lv_obj_get_scroll_bottom(o) > 1 || lv_obj_get_scroll_top(o) > 1)) {
        shrink_labels(o);
        changed = true;
    }
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) changed |= fit_rows(lv_obj_get_child(o, (int32_t)i));
    return changed;
}

void ui_fit_row(lv_obj_t *row) {
    // For text that changes at run time (speeds, headings): shrink the row's text until it fits.
    if (!row) return;
    for (int i = 0; i < 4; i++) {
        lv_obj_update_layout(row);
        if (lv_obj_get_scroll_right(row) <= 1 && lv_obj_get_scroll_left(row) <= 1 &&
            lv_obj_get_scroll_bottom(row) <= 1 && lv_obj_get_scroll_top(row) <= 1) return;
        shrink_labels(row);
    }
}

void ui_fit_all(lv_obj_t *root) {
    if (!root) return;
    lv_obj_update_layout(root);
    fit_tree(root);
    lv_obj_update_layout(root);
    for (int i = 0; i < 3 && fit_rows(root); i++) lv_obj_update_layout(root);
}

// ---- Cut-off text: tap it to read it all ----------------------------------------------------------
// Any line of text that's cut short with "..." can be tapped: the whole text then opens over that
// side of the panel, wrapped, until it's tapped again (or after ten seconds). Done for the whole
// panel at once through the touch screen's own events, so every page gets it, including text that
// changes while the page is up. Buttons keep their own tap.

static lv_obj_t *s_fulltext;
static lv_timer_t *s_fulltext_timer;

static void fulltext_close(void) {
    if (s_fulltext_timer) { lv_timer_delete(s_fulltext_timer); s_fulltext_timer = NULL; }
    if (s_fulltext) { lv_obj_delete_async(s_fulltext); s_fulltext = NULL; }
}
static void fulltext_close_cb(lv_event_t *e) { (void)e; fulltext_close(); }
static void fulltext_timer_cb(lv_timer_t *t) { (void)t; s_fulltext_timer = NULL; fulltext_close(); }

// The label under the point, deepest first (the top-most child wins).
static lv_obj_t *label_at(lv_obj_t *o, const lv_point_t *p) {
    for (int32_t i = (int32_t)lv_obj_get_child_count(o) - 1; i >= 0; i--) {
        lv_obj_t *c = lv_obj_get_child(o, i);
        if (lv_obj_has_flag(c, LV_OBJ_FLAG_HIDDEN)) continue;
        lv_area_t a;
        lv_obj_get_coords(c, &a);
        if (p->x < a.x1 || p->x > a.x2 || p->y < a.y1 || p->y > a.y2) continue;
        if (lv_obj_check_type(c, &lv_button_class)) return NULL;   // a button's text: the button's tap
        if (lv_obj_check_type(c, &lv_label_class)) return c;
        lv_obj_t *l = label_at(c, p);
        if (l) return l;
    }
    return NULL;
}

// The label's whole text, if it doesn't fit on its line (NULL if it fits). Taking the dots off
// gives LVGL's own copy of the text back; the dots go back on straight after.
static bool label_is_cut(lv_obj_t *l);
static const char *label_cut_text(lv_obj_t *l, char *buf, size_t n) {
    lv_label_long_mode_t mode = lv_label_get_long_mode(l);
    if (mode != LV_LABEL_LONG_DOT && mode != LV_LABEL_LONG_CLIP) return NULL;
    if (mode == LV_LABEL_LONG_DOT && !label_is_cut(l)) return NULL;
    lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
    const char *t = lv_label_get_text(l);
    snprintf(buf, n, "%s", t ? t : "");
    lv_label_set_long_mode(l, mode);
    if (!buf[0]) return NULL;
    lv_point_t sz;
    lv_text_get_size(&sz, buf, lv_obj_get_style_text_font(l, 0), lv_obj_get_style_text_letter_space(l, 0),
                     lv_obj_get_style_text_line_space(l, 0), LV_COORD_MAX, LV_TEXT_FLAG_NONE);
    return sz.x > lv_obj_get_content_width(l) + 1 ? buf : NULL;
}

static void fulltext_open(const char *text, int x) {
    fulltext_close();
    int w = g_w / 2, left = x < g_w / 2 ? 0 : g_w - w;
    s_fulltext = ui_box(lv_layer_top());
    lv_obj_add_flag(s_fulltext, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_pos(s_fulltext, left, 0);
    lv_obj_set_size(s_fulltext, w, g_h);
    lv_obj_set_style_bg_color(s_fulltext, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_fulltext, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(s_fulltext, C(T->accent), 0);
    lv_obj_set_style_border_width(s_fulltext, g_compact ? 2 : 3, 0);
    lv_obj_set_style_radius(s_fulltext, T->radius, 0);
    lv_obj_set_style_pad_all(s_fulltext, g_compact ? 8 : 16, 0);
    lv_obj_set_style_pad_row(s_fulltext, g_compact ? 6 : 10, 0);
    lv_obj_set_flex_flow(s_fulltext, LV_FLEX_FLOW_COLUMN);
    lv_obj_add_flag(s_fulltext, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_t *l = ui_label(s_fulltext, F.value, T->text, text);
    lv_obj_set_width(l, LV_PCT(100));
    lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
    lv_obj_t *hint = ui_label(s_fulltext, F.small, T->dim, ui_up("Tap to close"));
    (void)hint;
    lv_obj_add_event_cb(s_fulltext, fulltext_close_cb, LV_EVENT_CLICKED, NULL);
    s_fulltext_timer = lv_timer_create(fulltext_timer_cb, 10000, NULL);
    lv_timer_set_repeat_count(s_fulltext_timer, 1);
}

static void fulltext_indev_cb(lv_event_t *e) {
    lv_obj_t *act = (lv_obj_t *)lv_event_get_param(e);
    if (!act || act == s_fulltext || s_fulltext) return;
    if (lv_obj_check_type(act, &lv_button_class)) return;   // buttons do what they do
    lv_indev_t *indev = (lv_indev_t *)lv_event_get_target(e);
    lv_point_t p;
    lv_indev_get_point(indev, &p);
    lv_obj_t *l = label_at(act, &p);
    if (!l) return;
    char *buf = lv_malloc(512);   // only while tapping (the CYDs have no static RAM to spare)
    if (!buf) return;
    const char *t = label_cut_text(l, buf, 512);
    if (t) fulltext_open(t, p.x);
    lv_free(buf);
}

// ---- Cut-off text: a second line where the page has room -----------------------------------------
// A line cut short with "..." gets a second line when the column it sits in has a line's height
// to spare below its last item: the text wraps, and only what still doesn't fit is cut. Checked
// as text changes (once a second), so it follows the page.
static bool label_is_cut(lv_obj_t *l) {
    return lv_label_get_long_mode(l) == LV_LABEL_LONG_DOT && ((lv_label_t *)l)->dot_end != 0xFFFFFFFFu;
}

// Room below the last shown item of a column (its own padding aside), in pixels.
static int column_room(lv_obj_t *col) {
    lv_area_t ca;
    lv_obj_get_content_coords(col, &ca);
    int32_t bottom = ca.y1;
    for (uint32_t i = 0; i < lv_obj_get_child_count(col); i++) {
        lv_obj_t *c = lv_obj_get_child(col, i);
        if (lv_obj_has_flag(c, LV_OBJ_FLAG_HIDDEN) || lv_obj_has_flag(c, LV_OBJ_FLAG_FLOATING)) continue;
        if (lv_obj_get_style_flex_grow(c, 0) > 0) return 0;   // a growing item takes all the room
        lv_area_t a;
        lv_obj_get_coords(c, &a);
        if (a.y2 > bottom) bottom = a.y2;
    }
    return ca.y2 - bottom;
}

static void grow_cut_lines(lv_obj_t *o) {
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) {
        lv_obj_t *c = lv_obj_get_child(o, i);
        if (lv_obj_has_flag(c, LV_OBJ_FLAG_HIDDEN) || lv_obj_check_type(c, &lv_button_class)) continue;
        if (!lv_obj_check_type(c, &lv_label_class)) { grow_cut_lines(c); continue; }
        if (!label_is_cut(c)) continue;
        int lh = lv_font_get_line_height(lv_obj_get_style_text_font(c, 0));
        int h = lv_obj_get_height(c);
        if (h < lh - 2 || h >= 2 * lh - 2) continue;          // already two lines (fonts may have been made smaller to fit)
        if (h > lh) lh = h;
        // The column it's in: up past the rows that hold it.
        lv_obj_t *col = lv_obj_get_parent(c);
        while (col && lv_obj_get_parent(col) && lv_obj_get_style_layout(col, 0) == LV_LAYOUT_FLEX
               && !(lv_obj_get_style_flex_flow(col, 0) & LV_FLEX_FLOW_COLUMN))
            col = lv_obj_get_parent(col);
        if (!col || column_room(col) < lh) continue;
        lv_obj_set_height(c, 2 * lh);
        lv_obj_update_layout(col);
    }
}

// Colour-blind safe lamps (Accessibility in the app): a caution gets "!" before its name and a thin
// ring, a warning "!!" and a heavy ring, so they differ in shape as well as colour. The marks go on
// only where the name still fits.
static void a11y_text(lv_obj_t *lab, char *out, size_t n, const char *txt, int level, int32_t box_w) {
    int lv = level < 0 ? -level : level;
    snprintf(out, n, "%s", txt);
    if (lv == 0) return;
    char m[40];
    snprintf(m, sizeof m, "%s %s", lv == 2 ? "!!" : "!", txt);
    const lv_font_t *f = lv_obj_get_style_text_font(lab, 0);
    int32_t ls = lv_obj_get_style_text_letter_space(lab, 0);
    if (f && lv_text_get_width(m, (uint32_t)strlen(m), f, ls) <= box_w - 6) snprintf(out, n, "%s", m);
}

static void a11y_ring(lv_obj_t *l, int level) {
    if (!(g_a11y & A11Y_SHAPES)) return;
    int lv = level < 0 ? -level : level;
    lv_obj_set_style_outline_width(l, lv == 2 ? 4 : lv == 1 ? 1 : 0, 0);
    lv_obj_set_style_outline_pad(l, lv == 2 ? 2 : 1, 0);
    lv_obj_set_style_outline_color(l, lv_color_hex(lv == 2 ? T->warning : T->caution), 0);
    lv_obj_set_style_outline_opa(l, lv ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
}

// Read aloud: the text of every label in a readout, joined ("Speed, 245 m/s"), without icons.
static void speak_collect(lv_obj_t *o, char *buf, size_t n) {
    if (lv_obj_has_flag(o, LV_OBJ_FLAG_HIDDEN)) return;
    if (lv_obj_check_type(o, &lv_label_class)) {
        char tmp[200];
        const char *t = label_cut_text(o, tmp, sizeof tmp);
        if (!t) t = lv_label_get_text(o);
        size_t len = strlen(buf);
        bool first = true;
        for (const unsigned char *c = (const unsigned char *)t; *c && len + 4 < n; ) {
            // LVGL's symbols sit in U+F000..U+F8FF (EF 80 80 .. EF A3 BF): nothing to say.
            if (c[0] == 0xEF && c[1] >= 0x80 && c[1] <= 0xA3 && c[2]) { c += 3; continue; }
            if (*c == '\n' || *c == ' ') {
                if (!first && buf[len - 1] != ' ') buf[len++] = ' ';
                c++;
                continue;
            }
            if (first && len) { buf[len++] = ','; buf[len++] = ' '; }   // each label its own part
            first = false;
            buf[len++] = (char)*c++;
        }
        while (len && buf[len - 1] == ' ') len--;
        buf[len] = 0;
        return;
    }
    uint32_t k = lv_obj_get_child_count(o);
    for (uint32_t i = 0; i < k; i++) speak_collect(lv_obj_get_child(o, i), buf, n);
}

static void speak_indev_cb(lv_event_t *e) {
    if (!(g_a11y & A11Y_SPEAK)) return;
    lv_obj_t *act = (lv_obj_t *)lv_event_get_param(e);
    if (!act || lv_obj_check_type(act, &lv_button_class)) return;   // buttons keep their holds
    lv_indev_t *indev = (lv_indev_t *)lv_event_get_target(e);
    lv_point_t p;
    lv_indev_get_point(indev, &p);
    lv_obj_t *l = label_at(act, &p);
    if (!l) return;
    // The label's box, if it's a readout (not most of the page); else the label alone.
    lv_obj_t *box = lv_obj_get_parent(l);
    if (!box || (int32_t)lv_obj_get_width(box) * lv_obj_get_height(box) > g_w * g_h / 4) box = l;
    char buf[201];
    buf[0] = 0;
    speak_collect(box, buf, sizeof buf);
    if (buf[0]) vmfd_send_speak(buf);
}

// Hooks every touch screen once (they may be made after the panel's first screen).
static void fulltext_hook(void) {
    static lv_indev_t *hooked[4];
    for (lv_indev_t *d = lv_indev_get_next(NULL); d; d = lv_indev_get_next(d)) {
        if (lv_indev_get_type(d) != LV_INDEV_TYPE_POINTER) continue;
        bool done = false;
        for (int i = 0; i < 4; i++) if (hooked[i] == d) done = true;
        if (done) continue;
        for (int i = 0; i < 4; i++) if (!hooked[i]) { hooked[i] = d; lv_indev_add_event_cb(d, fulltext_indev_cb, LV_EVENT_CLICKED, NULL); lv_indev_add_event_cb(d, speak_indev_cb, LV_EVENT_LONG_PRESSED, NULL); break; }
    }
}

uint8_t g_a11y;
uint16_t g_scan_ms = 1500;

static void pick_fonts(void) {
    int sm = 14, lb = 14, bd = 16, vl = 24, bg = 40, hg = 48;
    if (g_compact) { sm = 12; lb = 12; bd = 14; vl = 20; bg = 28; hg = 32; }
    if (T->font == VT_FONT_BARLOW_CI || T->font == VT_FONT_BARLOW_C || T->font == VT_FONT_ANT) { sm = step_up(sm); lb = step_up(lb); bd = step_up(bd); vl = step_up(vl); }
    if ((T->font == VT_FONT_WIDE || T->font == VT_FONT_ORB || T->font == VT_FONT_AW) && !g_compact) { sm = step_down(sm); lb = step_down(lb); bd = step_down(step_down(bd)); vl = step_down(vl); bg = step_down(bg); hg = step_down(hg); }
    if (T->flags & VT_FLAG_BIG) { sm = step_up(sm); lb = step_up(lb); bd = step_up(bd); vl = step_up(vl); bg = step_up(bg); hg = step_up(hg); }
    // Bigger text from the app: everything but the largest sizes one step up.
    if (g_a11y & A11Y_BIG) { sm = step_up(sm); lb = step_up(lb); bd = step_up(bd); vl = step_up(vl); }
    F.small = font_size(sm);
    F.label = font_size(lb);
    F.body = font_size(bd);
    F.value = font_size(vl);
    F.big = font_size(bg);
    F.huge = font_size(hg);
    if (T->flags & VT_FLAG_MONO) {
        if (!g_compact) { F.label = &lv_font_unscii_16; F.small = &lv_font_unscii_16; }
    }
}

int vmfd_ui_auto_theme(void);

// On foot: out of any vehicle, or walking or on EVA (inside a ship's corridors too).
static bool foot_now(void) {
    int loco = vmfd_i(VF_LOCOMOTION, 0);
    return !vmfd_b(VF_VEH_PRESENT) || loco == 1 || loco == 2;
}

// The pages that make sense on foot, in the order the rail lists them there.
static const int FOOT_PAGES[] = {PG_SELF, PG_MSN, PG_RES, PG_TRADE, PG_MAP, PG_NAV, PG_LOOT, PG_TIMERS, PG_PERF, PG_RADIO, PG_COMMS, PG_MINE, PG_SET, PG_WING};
// The order the rail lists every page in a vehicle (Wing comes last, below Settings).
static const int RAIL_PAGES[PG_COUNT] = {PG_FLT, PG_SHIP, PG_CMBT, PG_SYS, PG_QT, PG_WPN, PG_IFCS, PG_OPS, PG_SELF, PG_NAV, PG_MAP, PG_MSN,
                                         PG_RES, PG_TRADE, PG_LOOT, PG_TIMERS, PG_LOG, PG_PERF, PG_RADIO, PG_COMMS, PG_MINE, PG_SET, PG_WING};
#define FOOT_N ((int)(sizeof FOOT_PAGES / sizeof FOOT_PAGES[0]))

static bool s_on_foot;
static bool s_ground;    // driving a ground vehicle (or in an ATLS): no quantum or flight-control pages
static uint32_t s_ground_since;
static bool s_director;

// Ground vehicles, gravlevs, boats and the ATLS suit (which the game may report as a ship).
bool ui_ground_vehicle(void) {
    if (!vmfd_b(VF_VEH_PRESENT)) return false;
    int t = vmfd_i(VF_VEH_TYPE, 1);
    const char *c = vmfd_get_s(VF_VEH_CLASS);
    return (t >= 2 && t <= 4) || (c && strstr(c, "ATLS"));
}

bool ui_driving(void) { return s_ground; }

// A page's title: the flight page is the Drive page in a ground vehicle, and ATLS in the suit.
const char *ui_page_title(int page) {
    if (page == PG_FLT && s_ground) {
        const char *c = vmfd_get_s(VF_VEH_CLASS);
        return c && strstr(c, "ATLS") ? "ATLS" : "Drive";
    }
    if (page == PG_MAP && page == s_page && shipmap_plan_on()) return "Location map";
    if (page == PG_MINE) return ui_mine_title();
    return PAGE_TITLES[page];
}

// The pages that make sense in a ground vehicle: all but quantum and flight control.
static bool ground_page(int page) { return page != PG_QT && page != PG_IFCS; }  // the bridge picks pages for the situation: it decides, not the seat mode

// Your things come as a list from the app, like pictures: the CYDs have no memory for them.
#ifdef VMFD_LV_BUILTIN_MEM
#define HAS_PAGE(p) ((p) != PG_LOOT)
#else
#define HAS_PAGE(p) true
#endif

// The pages the rail, the picker and the chevrons offer: every one in a vehicle, only the on-foot
// ones on foot (no flight, quantum or ship pages with no ship).
// The radio's page is there only while it plays.
static int page_list(int *out) {
    int n = 0;
    bool mine = ui_mine_present();   // your own page, once you've made one in the app
    if (!s_on_foot) {
        for (int k = 0; k < PG_COUNT; k++) {
            int i = RAIL_PAGES[k];
            if ((!s_ground || ground_page(i)) && (i != PG_MINE || mine) && HAS_PAGE(i)) out[n++] = i;
        }
        return n;
    }
    for (int i = 0; i < FOOT_N; i++)
        if ((FOOT_PAGES[i] != PG_MINE || mine) && HAS_PAGE(FOOT_PAGES[i])) out[n++] = FOOT_PAGES[i];
    return n;
}

static bool page_fits(int page) {
    if ((page == PG_MINE && !ui_mine_present()) || !HAS_PAGE(page)) return false;
    if (!s_on_foot) return !s_ground || ground_page(page);
    for (int i = 0; i < FOOT_N; i++)
        if (FOOT_PAGES[i] == page) return true;
    return false;
}

static int desired_theme_raw(void) {
    if (s_forced_theme >= 0) return s_forced_theme;
    int night = vmfd_theme_by_code("NIGHT");
    if (g_settings.night_auto && vmfd_b(VF_LIGHT_AMP) && night >= 0) return night;
    // On foot (and on EVA) the on-foot theme, whatever the ships use.
    if (foot_now()) return g_settings.fallback < VMFD_THEME_COUNT ? g_settings.fallback : 0;
    // In a ship: a theme picked for every ship wins; then a per-maker override; then the maker's own.
    if (g_settings.theme > 0 && g_settings.theme <= VMFD_THEME_COUNT) return g_settings.theme - 1;
    int t = vmfd_ui_auto_theme();
    if (t >= 0) {
        if (t < (int)sizeof g_settings.maker_theme && g_settings.maker_theme[t] > 0 && g_settings.maker_theme[t] <= VMFD_THEME_COUNT)
            return g_settings.maker_theme[t] - 1;
        return t;
    }
    return g_settings.fallback < VMFD_THEME_COUNT ? g_settings.fallback : 0;
}

static int desired_theme(void) {
    int t = desired_theme_raw();
    // Your own theme, picked before the app has sent it (a panel just started): the maker's for now.
    if (t == vmfd_user_theme_index() && !vmfd_user_theme_ready()) {
        t = vmfd_ui_auto_theme();
        if (t < 0) t = g_settings.fallback < VMFD_THEME_COUNT - 1 ? g_settings.fallback : 0;
    }
    return t;
}

int vmfd_ui_auto_theme(void) {
    // The theme AUTO picks for the current ship, before any override: by class, then by maker.
    int t = vmfd_theme_for_class(vmfd_get_s(VF_VEH_CLASS));
    if (t >= 0) return t;
    return vmfd_theme_for_maker(vmfd_get_s(VF_VEH_MAKER_CODE));
}

uint32_t ui_sev_color(int sev) {
    switch (sev) {
        case SEV_CAUTION: return T->caution;
        case SEV_WARNING: return T->warning;
        case SEV_GOOD: return T->ok;
        case SEV_NONE: return T->dim;
        default: return T->accent;
    }
}

// ---- Text helpers -----------------------------------------------------------------------------

const char *ui_up(const char *s) {
    static char ring[8][96];
    static int k;
    if (!s) return "";
    if (!(T->flags & VT_FLAG_UPPER)) return s;
    char *out = ring[k++ & 7];
    size_t i = 0;
    for (; s[i] && i < sizeof ring[0] - 1; i++) out[i] = (char)toupper((unsigned char)s[i]);
    out[i] = 0;
    return out;
}

lv_obj_t *ui_label(lv_obj_t *parent, const lv_font_t *font, uint32_t color, const char *text) {
    if (T && (T->variant == VT_VAR_ANVIL || T->variant == VT_VAR_DRAKE || T->variant == VT_VAR_GREYS)) {
        // Anvil's screens set their capitals wide; Drake's and Grey's CRTs space their monospace out.
        lv_obj_t *l0 = lv_label_create(parent);
        lv_obj_set_style_text_letter_space(l0, ((T->variant == VT_VAR_DRAKE || T->variant == VT_VAR_GREYS) && !g_compact) ? 2 : 1, 0);
        lv_obj_set_style_text_font(l0, font, 0);
        lv_obj_set_style_text_color(l0, C(color), 0);
        lv_label_set_text(l0, text ? text : "");
        return l0;
    }
    lv_obj_t *l = lv_label_create(parent);
    lv_obj_set_style_text_font(l, font, 0);
    lv_obj_set_style_text_color(l, C(color), 0);
    lv_label_set_text(l, text ? text : "");
    return l;
}

void ui_set_text(lv_obj_t *label, const char *text) {
    if (!label) return;
    char whole[160];
    const char *cur = lv_obj_check_type(label, &lv_label_class) ? full_text(label, whole, sizeof whole) : lv_label_get_text(label);
    if (cur && text && strcmp(cur, text) == 0) return;
    // New text starts from the label's own size again, so a short word isn't left small because
    // a long one came before it.
    const fit_own_t *own = lv_obj_get_user_data(label);
    if (own && own->label == label && lv_obj_check_type(label, &lv_label_class) && lv_obj_get_style_text_font(label, 0) != own->font) {
        lv_obj_set_style_text_font(label, own->font, 0);
        lv_obj_set_style_text_letter_space(label, own->ls, 0);
    }
    lv_label_set_text(label, text ? text : "");
    lv_obj_t *p = lv_obj_get_parent(label);
    if (p && lv_obj_get_width(p) > 0) ui_fit_label(label);  // only once its box has a real size
}

void ui_set_color(lv_obj_t *obj, uint32_t color) {
    if (!obj) return;
    lv_color_t c = C(color);
    if (!lv_color_eq(lv_obj_get_style_text_color(obj, 0), c)) lv_obj_set_style_text_color(obj, c, 0);
}

void ui_fmt_thousands(char *out, size_t n, long long v) {
    char tmp[32];
    bool neg = v < 0;
    unsigned long long u = neg ? (unsigned long long)(-v) : (unsigned long long)v;
    int len = 0;
    do {
        if (len && len % 4 == 3) tmp[len++] = ',';
        tmp[len++] = (char)('0' + u % 10);
        u /= 10;
    } while (u && len < 30);
    size_t o = 0;
    if (neg && o < n - 1) out[o++] = '-';
    while (len && o < n - 1) out[o++] = tmp[--len];
    out[o] = 0;
}

// AU in the lore's scale: Star Citizen builds its systems at a tenth of the lore's size (microTech
// is 0.29 AU from Stanton in the game, 2.9 AU on the ARK star map), so game metres times 10.
// Under 1 AU: three significant figures (0.213 AU); over it, two decimals.
void ui_fmt_au(char *out, size_t n, double m) {
    double v = m * 10.0 / 149597870700.0;
    if (v >= 1) { snprintf(out, n, "%.2f AU", v); return; }
    int mag = v > 0 ? (int)floor(log10(v)) : -3;
    int dec = 2 - mag;
    if (dec < 3) dec = 3;
    if (dec > 8) dec = 8;
    snprintf(out, n, "%.*f AU", dec, v);
}

bool ui_dist_au(void) {
    int32_t v = 0;
    return vmfd_get_i(VF_DIST_AU, &v) && v;
}

void ui_fmt_distance(char *out, size_t n, double m) {
    if (m < 0) m = 0;
    if (ui_dist_au()) {
        // From 10 million km in AU; below that plain km ("9,500,000 km"): no Mm or Gm.
        if (m >= 1e10) { ui_fmt_au(out, n, m); return; }
        if (m >= 1e6) {
            long km = (long)(m / 1e3 + 0.5);
            char d[16];
            snprintf(d, sizeof d, "%ld", km);
            int len = (int)strlen(d), o = 0;
            for (int i = 0; i < len && o < (int)n - 4; i++) {
                if (i > 0 && (len - i) % 3 == 0) out[o++] = ',';
                out[o++] = d[i];
            }
            snprintf(out + o, n - (size_t)o, " km");
            return;
        }
    }
    if (m < 1000) snprintf(out, n, "%.0f m", m);
    else if (m < 1e6) snprintf(out, n, "%.1f km", m / 1e3);
    else if (m < 1e9) snprintf(out, n, "%.2f Mm", m / 1e6);
    else snprintf(out, n, "%.2f Gm", m / 1e9);
}

void ui_fmt_duration(char *out, size_t n, float s) {
    if (s < 0) s = 0;
    long t = (long)ceilf(s);
    if (t >= 3600) snprintf(out, n, "%ld:%02ld:%02ld", t / 3600, (t / 60) % 60, t % 60);
    else snprintf(out, n, "%ld:%02ld", t / 60, t % 60);
}

void ui_fmt_speed(char *out, size_t n, float mps, const char **unit) {
    if (mps >= 10000000.0f) {
        // Quantum speeds: thousands of km/s read better as a fraction of light speed.
        snprintf(out, n, "%.2f", mps / 299792458.0f);
        *unit = "c";
    } else if (mps >= 100000.0f) {
        ui_fmt_thousands(out, n, (long long)(mps / 1000.0f));
        *unit = "km/s";
    } else {
        ui_fmt_thousands(out, n, (long long)lrintf(mps));
        *unit = "m/s";
    }
}

// ---- Containers -------------------------------------------------------------------------------

lv_obj_t *ui_box(lv_obj_t *parent) {
    lv_obj_t *o = lv_obj_create(parent);
    lv_obj_remove_style_all(o);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_CLICKABLE);
    return o;
}

lv_obj_t *ui_row(lv_obj_t *parent, int gap) {
    lv_obj_t *o = ui_box(parent);
    lv_obj_set_size(o, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(o, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(o, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(o, gap, 0);
    return o;
}

lv_obj_t *ui_col(lv_obj_t *parent, int gap) {
    lv_obj_t *o = ui_box(parent);
    lv_obj_set_size(o, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(o, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(o, gap, 0);
    return o;
}

typedef struct {
    lv_point_precise_t pts[7];
    lv_obj_t *line, *cut_tl, *cut_br;
} chamfer_pts_t;

static void free_user_data_cb(lv_event_t *e) {
    void *d = lv_event_get_user_data(e);
    if (d) lv_free(d);
}

static lv_obj_t *corner_cut(lv_obj_t *panel, int cut) {
    // A screen-coloured diamond centred on the corner clips it at 45°.
    lv_obj_t *d = lv_obj_create(panel);
    lv_obj_remove_style_all(d);
    lv_obj_add_flag(d, LV_OBJ_FLAG_IGNORE_LAYOUT | LV_OBJ_FLAG_FLOATING);
    lv_obj_remove_flag(d, LV_OBJ_FLAG_CLICKABLE);
    int s = (int)(cut * 1.42f);
    lv_obj_set_size(d, s, s);
    lv_obj_set_style_bg_color(d, C(T->bg), 0);
    lv_obj_set_style_bg_opa(d, LV_OPA_COVER, 0);
    lv_obj_set_style_transform_pivot_x(d, s / 2, 0);
    lv_obj_set_style_transform_pivot_y(d, s / 2, 0);
    lv_obj_set_style_transform_rotation(d, 450, 0);
    return d;
}

static void chamfer_size_cb(lv_event_t *e) {
    lv_obj_t *panel = lv_event_get_current_target(e);
    chamfer_pts_t *p = lv_event_get_user_data(e);
    lv_obj_t *line = p->line, *cut_tl = p->cut_tl, *cut_br = p->cut_br;
    int w = lv_obj_get_width(panel), h = lv_obj_get_height(panel);
    int c = g_compact ? 8 : 12;
    int b = T->border ? T->border : 1;
    float o = b / 2.0f;
    lv_point_precise_t pts[7] = {{c, o}, {w - o, o}, {w - o, h - c}, {w - c, h - o}, {o, h - o}, {o, c}, {c, o}};
    memcpy(p->pts, pts, sizeof pts);
    lv_line_set_points(line, p->pts, 7);
    int s = (int)(c * 1.42f);
    lv_obj_set_pos(cut_tl, -s / 2, -s / 2);
    lv_obj_set_pos(cut_br, w - s / 2, h - s / 2);
    lv_obj_move_to_index(line, -1);
}

static void bracket_lines(lv_obj_t *panel) {
    static lv_point_precise_t corners[4][3];
    static bool init;
    int L = g_compact ? 10 : 14;
    if (!init) init = true;
    // Four L shapes positioned with alignment; points are local to each line object.
    lv_point_precise_t shapes[4][3] = {
        {{0, L}, {0, 0}, {L, 0}},
        {{0, 0}, {L, 0}, {L, L}},
        {{0, 0}, {0, L}, {L, L}},
        {{L, 0}, {L, L}, {0, L}},
    };
    memcpy(corners, shapes, sizeof shapes);
    lv_align_t al[4] = {LV_ALIGN_TOP_LEFT, LV_ALIGN_TOP_RIGHT, LV_ALIGN_BOTTOM_LEFT, LV_ALIGN_BOTTOM_RIGHT};
    for (int i = 0; i < 4; i++) {
        lv_obj_t *ln = lv_line_create(panel);
        lv_obj_add_flag(ln, LV_OBJ_FLAG_IGNORE_LAYOUT | LV_OBJ_FLAG_FLOATING);
        lv_line_set_points(ln, corners[i], 3);
        lv_obj_set_style_line_color(ln, C(T->accent), 0);
        lv_obj_set_style_line_width(ln, T->border ? T->border : 2, 0);
        lv_obj_align(ln, al[i], 0, 0);
    }
}

void ui_frame_decorate(lv_obj_t *panel) {
    lv_obj_set_style_radius(panel, T->radius, 0);
    lv_obj_set_style_border_color(panel, C(T->line), 0);
    lv_obj_set_style_border_width(panel, T->border, 0);
    if (T->flags & VT_FLAG_OUTLINE) lv_obj_set_style_bg_opa(panel, LV_OPA_TRANSP, 0);
    switch (T->frame) {
        case VT_FRAME_CHAMFER: {
            lv_obj_set_style_border_width(panel, 0, 0);
            lv_obj_set_style_radius(panel, 0, 0);
            lv_obj_t *line = lv_line_create(panel);
            lv_obj_add_flag(line, LV_OBJ_FLAG_IGNORE_LAYOUT | LV_OBJ_FLAG_FLOATING);
            lv_obj_set_style_line_color(line, C(T->line), 0);
            lv_obj_set_style_line_width(line, T->border ? T->border : 1, 0);
            lv_obj_move_to_index(line, 0);
            lv_obj_t *a = corner_cut(panel, g_compact ? 8 : 12);
            lv_obj_t *b = corner_cut(panel, g_compact ? 8 : 12);
            lv_obj_move_to_index(a, 1);
            lv_obj_move_to_index(b, 2);
            chamfer_pts_t *p = lv_malloc(sizeof *p);
            memset(p, 0, sizeof *p);
            p->line = line;
            p->cut_tl = a;
            p->cut_br = b;
            lv_obj_add_event_cb(panel, chamfer_size_cb, LV_EVENT_SIZE_CHANGED, p);
            lv_obj_add_event_cb(panel, free_user_data_cb, LV_EVENT_DELETE, p);
            break;
        }
        case VT_FRAME_BRACKET:
            lv_obj_set_style_border_width(panel, 0, 0);
            bracket_lines(panel);
            break;
        case VT_FRAME_ELBOW: {
            // A bracket: a bar down the left that curves into a bar along the top, in the next of the
            // console colours (panels on a page take them in turn).
            uint32_t col = trip_color(s_trip_panel++);
            lv_obj_set_style_border_side(panel, LV_BORDER_SIDE_LEFT | LV_BORDER_SIDE_TOP, 0);
            lv_obj_set_style_border_width(panel, g_compact ? 4 : 6, 0);
            lv_obj_set_style_border_color(panel, C(col), 0);
            lv_obj_set_style_radius(panel, g_compact ? 12 : 18, 0);
            lv_obj_set_style_pad_left(panel, UI_PAD + (g_compact ? 4 : 6), 0);
            lv_obj_set_style_pad_top(panel, UI_PAD + (g_compact ? 2 : 3), 0);
            lv_obj_set_user_data(panel, (void *)(uintptr_t)col);
            break;
        }
        case VT_FRAME_BEZEL:
            lv_obj_set_style_outline_width(panel, 1, 0);
            lv_obj_set_style_outline_color(panel, C(T->accent), 0);
            lv_obj_set_style_outline_pad(panel, 1, 0);
            break;
        case VT_FRAME_GLASS:
            lv_obj_set_style_bg_opa(panel, LV_OPA_TRANSP, 0);
            lv_obj_set_style_border_width(panel, 0, 0);
            lv_obj_set_style_radius(panel, 0, 0);
            break;
        case VT_FRAME_ORNATE:
            lv_obj_set_style_border_color(panel, C(T->accent), 0);
            lv_obj_set_style_outline_width(panel, 2, 0);
            lv_obj_set_style_outline_color(panel, C(T->line), 0);
            lv_obj_set_style_outline_pad(panel, 3, 0);
            break;
        default: break;
    }
}

static void stripes(lv_obj_t *parent, int h) {
    static lv_point_precise_t pts[2];
    pts[0].x = 0; pts[0].y = h; pts[1].x = h; pts[1].y = 0;
    lv_obj_t *row = ui_box(parent);
    lv_obj_set_size(row, h * 3, h);
    for (int i = 0; i < 4; i++) {
        lv_obj_t *ln = lv_line_create(row);
        lv_line_set_points(ln, pts, 2);
        lv_obj_set_style_line_color(ln, C(T->accent), 0);
        lv_obj_set_style_line_width(ln, 3, 0);
        lv_obj_set_pos(ln, i * (h * 3 / 4), 0);
    }
}

lv_obj_t *ui_panel(lv_obj_t *parent, const char *title) {
    lv_obj_t *p = lv_obj_create(parent);
    lv_obj_remove_style_all(p);
    lv_obj_remove_flag(p, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_remove_flag(p, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_style_bg_color(p, C(T->panel), 0);
    lv_obj_set_style_bg_opa(p, LV_OPA_COVER, 0);
    lv_obj_set_style_pad_all(p, UI_PAD + (T->frame == VT_FRAME_ORNATE ? 3 : 0), 0);
    lv_obj_set_style_pad_row(p, g_compact ? 2 : 4, 0);
    lv_obj_set_flex_flow(p, LV_FLEX_FLOW_COLUMN);
    ui_frame_decorate(p);
    if (title && T->frame == VT_FRAME_GLASS) {
        lv_obj_set_style_pad_hor(p, 0, 0);
        lv_obj_set_style_pad_top(p, 0, 0);
        lv_obj_t *head = ui_row(p, 6);
        lv_obj_set_style_bg_color(head, C(T->panel2), 0);
        lv_obj_set_style_bg_opa(head, LV_OPA_80, 0);
        lv_obj_set_style_border_side(head, LV_BORDER_SIDE_LEFT, 0);
        lv_obj_set_style_border_width(head, 3, 0);
        lv_obj_set_style_border_color(head, C(T->accent2), 0);
        lv_obj_set_style_pad_hor(head, 8, 0);
        lv_obj_set_style_pad_ver(head, 2, 0);
        ui_label(head, &lv_font_montserrat_12, T->accent2, LV_SYMBOL_DOWN);
        lv_obj_t *tl = ui_label(head, F.label, T->text, ui_up(title));
        // The title takes the rest of the head and ends in an ellipsis if it is too long.
        lv_obj_set_flex_grow(tl, 1);
        lv_obj_set_width(tl, 1);
        lv_label_set_long_mode(tl, LV_LABEL_LONG_DOT);
    } else if (title) {
        lv_obj_t *head = ui_row(p, 6);
        if (T->frame == VT_FRAME_STRIPE) stripes(head, g_compact ? 8 : 10);
        // StarTrip: the title sits at the right, in its bracket's colour.
        bool trip = T->frame == VT_FRAME_ELBOW;
        lv_obj_t *tl = ui_label(head, F.label, trip ? (uint32_t)(uintptr_t)lv_obj_get_user_data(p) : T->dim, ui_up(title));
        if (trip) lv_obj_set_style_text_align(tl, LV_TEXT_ALIGN_RIGHT, 0);
        lv_obj_set_flex_grow(tl, 1);
        lv_obj_set_width(tl, 1);
        lv_label_set_long_mode(tl, LV_LABEL_LONG_DOT);
    }
    lv_obj_t *content = ui_box(p);
    lv_obj_set_width(content, LV_PCT(100));
    lv_obj_set_flex_grow(content, 1);
    return content;
}


// ---- Origin-style details -------------------------------------------------------------------------

static void segments_cb(lv_event_t *e) {
    lv_obj_t *bar = lv_event_get_current_target(e);
    int step = (int)(intptr_t)lv_event_get_user_data(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(bar, &a);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(T->bg);
    l.width = 2;
    bool vertical = lv_area_get_height(&a) > lv_area_get_width(&a);
    if (vertical) {
        for (int y = a.y2 - step; y > a.y1; y -= step) {
            l.p1.x = a.x1; l.p1.y = y; l.p2.x = a.x2 + 1; l.p2.y = y;
            lv_draw_line(layer, &l);
        }
    } else {
        for (int x = a.x1 + step; x < a.x2; x += step) {
            l.p1.x = x; l.p1.y = a.y1; l.p2.x = x; l.p2.y = a.y2 + 1;
            lv_draw_line(layer, &l);
        }
    }
}

void ui_segments(lv_obj_t *bar, int step) {
    lv_obj_add_event_cb(bar, segments_cb, LV_EVENT_DRAW_POST, (void *)(intptr_t)step);
}

lv_obj_t *ui_radio(lv_obj_t *parent, int size) {
    lv_obj_t *r = ui_box(parent);
    lv_obj_set_size(r, size, size);
    // Origin uses round group selectors; the Aegis and Anvil tables use small squares.
    lv_obj_set_style_radius(r, T->chrome == VT_CHROME_STD ? 1 : LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_border_width(r, 2, 0);
    lv_obj_set_style_border_color(r, C(T->accent2), 0);
    lv_obj_set_style_bg_color(r, C(T->accent), 0);
    lv_obj_set_style_bg_opa(r, LV_OPA_TRANSP, 0);
    return r;
}

void ui_radio_set(lv_obj_t *r, bool on) {
    lv_obj_set_style_bg_opa(r, on ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
    lv_obj_set_style_border_color(r, C(on ? T->text : T->accent2), 0);
    lv_obj_set_style_border_width(r, on ? 3 : 2, 0);
    lv_obj_set_style_shadow_color(r, C(T->accent), 0);
    lv_obj_set_style_shadow_width(r, on ? 10 : 0, 0);
    lv_obj_set_style_shadow_opa(r, LV_OPA_50, 0);
}

// ---- Ship hologram: the outline the bridge sends, with the shield faces around it ----------------

typedef struct {
    int16_t faces[4];   // 0..1000, -1 unknown
    uint8_t nfaces;     // 0 (no shield data), 1, 2 or 4: Front, Back, Left, Right (the game's order)
    bool shields_on;
    bool show_shields;
    bool target;        // shows the target (its outline, shields and aspect), not your ship
    uint32_t gen, fgen;
    int16_t hits[4];    // recent hit strength per side, 0..1000
    uint8_t zones[5];   // annunciator state per area: nose, centre, wings, tail, drive
    int16_t aspect;
    uint8_t pulse;
    // Flying with the ship (your own ship only): bank and climb in degrees, smoothed.
    float bank, climb, hdg_prev;
    uint32_t hdg_at, last_ms;
    float turn_rate;
    // Damage: how hurt (0..1), a fresh hit (0..1, fading), the hull before.
    float hurt, hit, hull_prev;
    // Destroyed: when it broke apart (0: whole).
    uint32_t boom_at;
} holo_t;

// Areas of the ship the annunciators colour on the solid hologram.
enum { Z_NOSE, Z_CORE, Z_WING, Z_TAIL, Z_DRIVE };
static int zone_of(float x, float z) {
    if (z < -55) return Z_NOSE;
    if (z > 70) return Z_DRIVE;
    if (z > 40) return Z_TAIL;
    if (x > 48 || x < -48) return Z_WING;
    return Z_CORE;
}
static uint32_t mix_rgb(uint32_t a, uint32_t b, int t /*0..256*/) {
    int r = ((a >> 16) & 255) * (256 - t) + ((b >> 16) & 255) * t;
    int g = ((a >> 8) & 255) * (256 - t) + ((b >> 8) & 255) * t;
    int bl = (a & 255) * (256 - t) + (b & 255) * t;
    return (uint32_t)(((r >> 8) << 16) | ((g >> 8) << 8) | (bl >> 8));
}

// Solid faces, painter's algorithm: projected once, sorted far to near, flat shaded.
#define HOLO_TRIS 360
typedef struct {
    float p[HOLO_TRIS][6];
    float depth[HOLO_TRIS];
    int16_t order[HOLO_TRIS];
    uint16_t shade[HOLO_TRIS];
    uint8_t zone[HOLO_TRIS];
} solid_scratch_t;
static solid_scratch_t *s_solid;   // allocated on first use (PSRAM on the boards that have it)
#define s_tp (s_solid->p)
#define s_tdepth (s_solid->depth)
#define s_torder (s_solid->order)
#define s_tshade (s_solid->shade)
#define s_tzone (s_solid->zone)

// The ship's own attitude on the hologram: climb (nose up, about x) then bank (right wing down,
// about z), applied to the model before the camera. Set per draw.
static float s_mc = 1, s_ms = 0, s_bc = 1, s_bs = 0;
static inline void model_xf(float *x, float *y, float *z) {
    float y1 = *y * s_mc - *z * s_ms, z1 = *y * s_ms + *z * s_mc;   // nose (−z) up
    float x2 = *x * s_bc + y1 * s_bs, y2 = -*x * s_bs + y1 * s_bc;  // right wing (+x) down
    *x = x2; *y = y2; *z = z1;
}

// Ships that change shape: where each moving part is now (set per frame by holo_parts_begin).
static const float (*s_pm)[12];
static int s_pn;
static inline void part_xf(int part, float *x, float *y, float *z) {
    if (part <= 0 || part > s_pn) return;
    const float *m = s_pm[part - 1];
    float a = *x, b = *y, c = *z;
    *x = m[0] * a + m[1] * b + m[2] * c + m[9];
    *y = m[3] * a + m[4] * b + m[5] * c + m[10];
    *z = m[6] * a + m[7] * b + m[8] * c + m[11];
}
// The parts in force for this outline (rev), or none.
static void holo_parts_begin(bool target, int32_t rev) {
    s_pn = 0;
    if (target) return;
    int32_t prev;
    int n = vmfd_parts(&s_pm, &prev);
    if (n > 0 && prev == rev) s_pn = n;
}

static void draw_solid(lv_layer_t *layer, const holo_t *h, const int8_t (*tris)[9], int n, int cx, int cy, float k,
                       float cy_, float sy_, float cp, float sp, uint32_t hull, const uint8_t *fparts) {
    if (n > HOLO_TRIS) n = HOLO_TRIS;
    if (!s_solid) s_solid = lv_malloc(sizeof *s_solid);
    if (!s_solid) return;
    // Light from above, a little left and towards the viewer.
    const float lx = -0.35f, ly = 0.8f, lz = 0.5f;
    for (int i = 0; i < n; i++) {
        float vx[3], vy[3], vz[3];
        float mx = 0, mz = 0, dsum = 0;
        for (int e = 0; e < 3; e++) {
            float x = tris[i][e * 3], y = tris[i][e * 3 + 1], z = tris[i][e * 3 + 2];
            if (fparts) part_xf(fparts[i], &x, &y, &z);
            mx += x; mz += z;
            model_xf(&x, &y, &z);
            float x1 = x * cy_ + z * sy_, z1 = -x * sy_ + z * cy_;
            float up = y * cp - z1 * sp, depth = y * sp + z1 * cp;
            float persp = 1.0f / (1.0f + depth * 0.0014f);
            s_tp[i][e * 2] = cx + x1 * k * persp;
            s_tp[i][e * 2 + 1] = cy - up * k * persp;
            vx[e] = x1; vy[e] = up; vz[e] = depth;
            dsum += depth;
        }
        s_tdepth[i] = dsum;
        s_torder[i] = (int16_t)i;
        float ax = vx[1] - vx[0], ay = vy[1] - vy[0], az = vz[1] - vz[0];
        float bx = vx[2] - vx[0], by = vy[2] - vy[0], bz = vz[2] - vz[0];
        float nx = ay * bz - az * by, ny = az * bx - ax * bz, nz = ax * by - ay * bx;
        float len = sqrtf(nx * nx + ny * ny + nz * nz);
        float d = len > 0 ? fabsf((nx * lx + ny * ly + nz * lz) / len) : 0.5f;
        s_tshade[i] = (uint16_t)(60 + d * 196);
        s_tzone[i] = (uint8_t)zone_of(mx / 3, mz / 3);
    }
    // Far first: deeper (larger depth = nearer the viewer) drawn last. Insertion sort: n is small.
    for (int i = 1; i < n; i++) {
        int16_t v = s_torder[i];
        float dv = s_tdepth[v];
        int j = i - 1;
        while (j >= 0 && s_tdepth[s_torder[j]] > dv) { s_torder[j + 1] = s_torder[j]; j--; }
        s_torder[j + 1] = v;
    }
    bool pulse = (vmfd_millis() / 300) & 1;
    lv_draw_triangle_dsc_t d;
    lv_draw_triangle_dsc_init(&d);
    uint32_t dark = T->bg;
    for (int o = 0; o < n; o++) {
        int i = s_torder[o];
        uint32_t base = hull;
        uint8_t zs = h->zones[s_tzone[i]];
        if (zs >= 5) base = mix_rgb(hull, T->warning, pulse ? 230 : 150);
        else if (zs >= 3) base = mix_rgb(hull, T->caution, 170);
        uint32_t col = mix_rgb(dark, base, s_tshade[i]);
        d.bg_color = C(col);
        d.bg_opa = LV_OPA_80;
        for (int e = 0; e < 3; e++) { d.p[e].x = s_tp[i][e * 2]; d.p[e].y = s_tp[i][e * 2 + 1]; }
        lv_draw_triangle(layer, &d);
    }
}

// The view, shared by every hologram so a turn on one page holds on the next. Yaw turns the ship
// about its vertical axis; pitch is the camera's height, 0 level behind the ship, 90 straight down.
static float s_holo_yaw = 0, s_holo_pitch = 52, s_holo_zoom = 1.0f;
// Until you turn it yourself, the view suits the ship's shape: from above at an angle, or nearly
// level from behind when it stands taller than it is wide (the Reliant with its wings upright),
// which from above would be a jumble of edges. Reset hands it back.
static bool s_holo_touched;
static bool s_holo_tall;
#define HOLO_PITCH_FLAT 52.0f
#define HOLO_PITCH_TALL 6.0f

void vmfd_ui_holo_view(float yaw, float pitch, float zoom) {
    s_holo_yaw = yaw;
    s_holo_pitch = pitch < 0 ? 0 : pitch > 90 ? 90 : pitch;
    s_holo_zoom = zoom < 0.5f ? 0.5f : zoom > 3.0f ? 3.0f : zoom;
}

static void holo_del_cb(lv_event_t *e) { lv_free(lv_event_get_user_data(e)); }

// ---- Quantum travel on the hologram and the QT page ------------------------------------------------
// One shared state, stepped by time: rings spin up with the spool, line up as calibration fills,
// pulse when ready; in travel, streaks rush past and the jump flashes.
static struct { float spin, align, ready, warp, flash, flow, phase; uint32_t t; int state; } s_qfx;

static bool qfx_step(void) {
    uint32_t now = vmfd_millis();
    float dt = s_qfx.t ? (now - s_qfx.t) / 1000.0f : 0;
    if (dt > 0.2f) dt = 0.2f;
    s_qfx.t = now;
    int st = vmfd_i(VF_QT_STATE, 0);
    float spool = vmfd_f(VF_QT_SPOOL, 0), cal = vmfd_f(VF_QT_CALIB, 0);
    spool = spool < 0 ? 0 : spool > 1 ? 1 : spool;
    cal = cal < 0 ? 0 : cal > 1 ? 1 : cal;
    bool charging = (st == 2 || st == 3) && (spool > 0.01f || st == 3);
    float want_spin = charging ? 0.35f + 0.65f * spool : 0;
    float want_align = charging ? (st == 3 ? (cal > 0.02f ? cal : 0.02f) : cal) : 0;
    float want_ready = charging && spool >= 0.99f && (st == 2 || cal >= 0.999f) ? 1 : 0;
    float want_warp = st == 4 ? 1 : 0;
    float k = 1 - expf(-dt * 2.4f);
    s_qfx.spin += (want_spin - s_qfx.spin) * k;
    s_qfx.align += (want_align - s_qfx.align) * (1 - expf(-dt * 6));
    s_qfx.ready += (want_ready - s_qfx.ready) * (1 - expf(-dt * 3));
    float before = s_qfx.warp;
    s_qfx.warp += (want_warp - s_qfx.warp) * (1 - expf(-dt * (want_warp > 0 ? 1.2f : 0.8f)));
    if (before < 0.08f && s_qfx.warp >= 0.08f && want_warp > 0) s_qfx.flash = 1;
    s_qfx.flash -= dt * 2.2f;
    if (s_qfx.flash < 0) s_qfx.flash = 0;
    s_qfx.flow += dt * (1.5f + 60 * s_qfx.warp * s_qfx.warp);
    s_qfx.phase += dt * (0.6f + 4.5f * s_qfx.spin);
    s_qfx.state = st;
    return s_qfx.spin > 0.01f || s_qfx.warp > 0.01f || s_qfx.flash > 0;
}

bool ui_qfx_active(void) { return s_qfx.spin > 0.01f || s_qfx.warp > 0.01f || s_qfx.flash > 0; }

// A tiny repeatable random number per (i, salt), 0..1.
static float qrnd(int i, int salt) {
    uint32_t x = (uint32_t)i * 2654435761u ^ (uint32_t)salt * 40503u;
    x ^= x >> 13; x *= 0x5bd1e995u; x ^= x >> 15;
    return (x & 0xFFFF) / 65535.0f;
}

typedef struct { float cy, sy, cp, sp, k; int cx, cy0; } holo_cam_t;

static bool cam_project(const holo_cam_t *c, float x, float y, float z, float *ox, float *oy) {
    float x1 = x * c->cy + z * c->sy, z1 = -x * c->sy + z * c->cy;
    float up = y * c->cp - z1 * c->sp, depth = y * c->sp + z1 * c->cp;
    float persp = 1.0f / (1.0f + depth * 0.0014f);
    if (persp <= 0.05f) return false;
    *ox = c->cx + x1 * c->k * persp;
    *oy = c->cy0 - up * c->k * persp;
    return true;
}

static void holo_qfx(lv_layer_t *layer, const holo_cam_t *c, int r) {
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    uint32_t col = T->accent, hot = T->ok;
    // Spool rings: four tilted loops around the ship, each a comet with a fading tail.
    float glow = s_qfx.spin * (1 - s_qfx.warp);
    if (glow > 0.01f) {
        float beat = s_qfx.ready * (0.5f + 0.5f * sinf(s_qfx.phase * 3.0f));
        for (int ring = 0; ring < 4; ring++) {
            // Line up as calibration fills: each ring lights in turn.
            float lit = s_qfx.align * 4 - ring;
            lit = lit < 0.15f ? 0.15f : lit > 1 ? 1 : lit;
            float tilt = (qrnd(ring, 1) - 0.5f) * 1.6f, roll = qrnd(ring, 2) * 3.1416f;
            float R = 92 + 14 * ring - 10 * s_qfx.ready;
            float dir = ring & 1 ? -1 : 1;
            float head = s_qfx.phase * (1.1f + 0.3f * ring) * dir + qrnd(ring, 3) * 6.283f;
            float ct = cosf(tilt), st = sinf(tilt), cr = cosf(roll), sr = sinf(roll);
            float px = 0, py = 0;
            bool pv = false;
            const int N = 22;
            for (int i = 0; i <= N; i++) {
                float a = head - dir * i * 0.09f;
                float x = cosf(a) * R, y = 0, z = sinf(a) * R;
                float y1 = y * ct - z * st, z1 = y * st + z * ct;      // tilt
                float x2 = x * cr - y1 * sr, y2 = x * sr + y1 * cr;    // roll
                float qx, qy;
                bool qv = cam_project(c, x2, y2, z1, &qx, &qy);
                if (qv && pv && (fabsf(qx - px) >= 1 || fabsf(qy - py) >= 1)) {
                    float fade = 1.0f - (float)i / N;
                    l.color = C(i < 3 ? hot : col);
                    l.width = i < 3 ? 3 : 2;
                    int op = (int)(255 * glow * lit * fade * (0.7f + 0.5f * beat));
                    l.opa = (lv_opa_t)(op > 255 ? 255 : op);
                    l.p1.x = (int32_t)px; l.p1.y = (int32_t)py; l.p2.x = (int32_t)qx; l.p2.y = (int32_t)qy;
                    if (l.opa > 4 && !(l.p1.x == l.p2.x && l.p1.y == l.p2.y)) lv_draw_line(layer, &l);
                }
                px = qx; py = qy; pv = qv;
            }
        }
    }
    // Travel: streaks rushing past along the ship, nose to tail.
    if (s_qfx.warp > 0.01f) {
        l.width = 2;
        for (int i = 0; i < 70; i++) {
            float ang = qrnd(i, 5) * 6.283f, rad = 30 + powf(qrnd(i, 6), 0.7f) * 110;
            float sp = 0.6f + 0.8f * qrnd(i, 7);
            float span = 700;
            float z = fmodf(qrnd(i, 8) * span + s_qfx.flow * 60 * sp, span) - span / 2;
            float len = 20 + 260 * s_qfx.warp * s_qfx.warp * sp;
            float x = cosf(ang) * rad, y = sinf(ang) * rad * 0.8f;
            float ax, ay, bx, by;
            if (!cam_project(c, x, y, z, &ax, &ay) || !cam_project(c, x, y, z + len, &bx, &by)) continue;
            float edge = 1 - fabsf(z) / (span / 2);
            int op = (int)(230 * s_qfx.warp * edge);
            if (op < 6 || (fabsf(ax - bx) < 1 && fabsf(ay - by) < 1)) continue;
            l.color = C(qrnd(i, 9) > 0.75f ? hot : col);
            l.opa = (lv_opa_t)op;
            l.p1.x = (int32_t)ax; l.p1.y = (int32_t)ay; l.p2.x = (int32_t)bx; l.p2.y = (int32_t)by;
            if (l.p1.x == l.p2.x && l.p1.y == l.p2.y) continue;
            lv_draw_line(layer, &l);
        }
    }
    // The jump: a flash that fades.
    if (s_qfx.flash > 0) {
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.bg_color = C(0xFFFFFF);
        d.bg_opa = (lv_opa_t)(160 * s_qfx.flash);
        d.radius = LV_RADIUS_CIRCLE;
        int rr = (int)(r * (0.4f + 0.8f * (1 - s_qfx.flash)));
        lv_area_t a = {c->cx - rr, c->cy0 - rr, c->cx + rr, c->cy0 + rr};
        lv_draw_rect(layer, &d, &a);
    }
}

static uint32_t face_color(int v) {
    if (v < 0) return T->line;
    return v < 250 ? T->warning : v < 500 ? T->caution : T->accent;
}

// ---- The ship as a hologram of light ------------------------------------------------------------
// The bridge samples the FleetYards model into points (holo.rs): fold lines (canopy frames, hatches,
// panel edges) and the surface, each with its position, which way it faces and how bright it is
// (how exposed that spot is on the full model). Every frame the panel turns the points with the
// view and the ship's bank and climb, adds their light into a buffer, softens it into a glow and
// draws it in the hull's colour: no depth sorting, no hidden surfaces. Warning areas glow in their
// colour with the same detail.
#ifndef VMFD_LV_BUILTIN_MEM   // no PSRAM: no room for the light buffers, the drawn model stays
typedef struct {
    uint32_t gen;      // the points these were made from
    int n;
    float rad;         // the ship's size, for the scale
    float ex, ez, ey;  // its half-width, half-length and half-height, for the shield bubble
    int8_t *nrm;       // facing, 3 per point
    uint8_t *light;    // brightness 0..255
    uint8_t *flags;    // bit 0 a fold line; bits 4..6 the area (zone_of)
    int size;          // the light buffers' side, in pixels
    uint16_t *acc;     // light added up
    uint8_t *sev;      // the most urgent area colour that lit each pixel: 0 hull, 1 caution, 2 warning
    uint16_t *tmp;
    uint8_t *img;      // ARGB8888, drawn over the page
} holo_pts_t;
static holo_pts_t s_hp;
static uint8_t s_tone[1024];   // light added up -> brightness (light adds without washing out)
static uint8_t s_white[1024];  // and how far the brightest folds go towards white

static void holo_tones(void) {
    if (!s_tone[1023]) {
        for (int i = 0; i < 1024; i++) {
            float lum = i / 128.0f;   // the buffer holds light × 128
            s_tone[i] = (uint8_t)(255 * (1 - expf(-lum * 1.5f)));
            float w = powf(1 - expf(-lum * 0.5f), 3) * 0.3f;
            s_white[i] = (uint8_t)(255 * (w > 1 ? 1 : w));
        }
    }
}

static void holo_pts_prepare(const vmfd_planet_t *pt) {
    if (s_hp.gen == pt->gen && s_hp.nrm) return;
    lv_free(s_hp.nrm); lv_free(s_hp.light); lv_free(s_hp.flags);
    s_hp.nrm = NULL; s_hp.light = NULL; s_hp.flags = NULL;
    int n = pt->w;
    s_hp.nrm = lv_malloc((size_t)n * 3);
    s_hp.light = lv_malloc((size_t)n);
    s_hp.flags = lv_malloc((size_t)n);
    if (!s_hp.nrm || !s_hp.light || !s_hp.flags) { s_hp.n = 0; return; }
    const uint16_t *px = pt->px;
    float r2 = 0, ex = 1, ey = 1, ez = 1;
    for (int i = 0; i < n; i++) {
        float x = (int16_t)px[i] / 64.0f, y = (int16_t)px[n + i] / 64.0f, z = (int16_t)px[2 * n + i] / 64.0f;
        float d = x * x + y * y + z * z;
        if (d > r2) r2 = d;
        if (fabsf(x) > ex) ex = fabsf(x);
        if (fabsf(y) > ey) ey = fabsf(y);
        if (fabsf(z) > ez) ez = fabsf(z);
        // Octahedral facing to a unit vector.
        uint16_t o = px[3 * n + i];
        float ox = (int8_t)(o & 0xFF) / 127.0f, oy = (int8_t)(o >> 8) / 127.0f, oz = 1.0f - fabsf(ox) - fabsf(oy);
        if (oz < 0) { float tx = (1.0f - fabsf(oy)) * (ox < 0 ? -1.0f : 1.0f); oy = (1.0f - fabsf(ox)) * (oy < 0 ? -1.0f : 1.0f); ox = tx; }
        float l = sqrtf(ox * ox + oy * oy + oz * oz);
        if (l < 1e-6f) l = 1;
        s_hp.nrm[i * 3] = (int8_t)(ox / l * 127);
        s_hp.nrm[i * 3 + 1] = (int8_t)(oy / l * 127);
        s_hp.nrm[i * 3 + 2] = (int8_t)(oz / l * 127);
        s_hp.light[i] = (uint8_t)(px[4 * n + i] & 0xFF);
        s_hp.flags[i] = (uint8_t)(((px[4 * n + i] >> 8) & 1) | (zone_of(x, z) << 4));
    }
    s_hp.rad = sqrtf(r2) * 0.9f;
    if (s_hp.rad < 10) s_hp.rad = 10;
    s_hp.ex = ex; s_hp.ey = ey; s_hp.ez = ez;
    s_hp.n = n;
    s_hp.gen = pt->gen;
    holo_tones();
}

static bool holo_pts_buffers(int size) {
    if (s_hp.size == size && s_hp.img) return true;
    lv_free(s_hp.acc); lv_free(s_hp.sev); lv_free(s_hp.tmp); lv_free(s_hp.img);
    s_hp.acc = lv_malloc((size_t)size * size * 2);
    s_hp.sev = lv_malloc((size_t)size * size);
    s_hp.tmp = lv_malloc((size_t)size * size * 2);
    s_hp.img = lv_malloc((size_t)size * size * 4);
    s_hp.size = (s_hp.acc && s_hp.sev && s_hp.tmp && s_hp.img) ? size : 0;
    return s_hp.size != 0;
}

// Draws the hologram; false when there are no points (or no room), and the faces are drawn instead.
// The shield bubble: a ring shaped around the hull at the ship's own level, turning and banking
// with it, each side as bright as its shield face (one bubble, front/back, or four faces). A hit
// sends a ripple out from that side.
static void holo_bubble(lv_layer_t *layer, const holo_t *h, float m[3][3], float k, int cx, int cy) {
    float f[4] = {0};
    int nf = vmfd_get_f4(VF_SHIELD_FACES, f);
    if (nf <= 0) return;
    float ax = s_hp.ex * 1.18f + 6, az = s_hp.ez * 1.12f + 6;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    const int seg = 64;
    for (int ring = 0; ring < 2; ring++) {
        for (int i = 0; i < seg; i++) {
            float t0 = (float)i / seg * 6.2831853f, t1 = (float)(i + 1) / seg * 6.2831853f, tm = (t0 + t1) / 2;
            // Which face this part of the ring belongs to, in the ship's frame: the nose is -z.
            float sx = sinf(tm), cz = cosf(tm);
            int face = nf == 1 ? 0 : nf == 2 ? (cz < 0 ? 0 : 1) : (fabsf(cz) >= fabsf(sx) ? (cz < 0 ? 0 : 1) : (sx < 0 ? 2 : 3));
            float level = f[face < nf ? face : 0];
            int hit = h->hits[nf == 4 ? face : nf == 2 ? face : 0];
            float scale = 1, opa;
            if (ring == 0) {
                if (level <= 0.01f) continue;
                opa = 40 + 140 * level;
                // A failing face shimmers.
                if (level < 0.3f) opa *= 0.55f + 0.45f * sinf(vmfd_millis() * 0.012f + tm * 3);
                l.color = C(level < 0.25f ? T->warning : level < 0.5f ? T->caution : T->accent2);
                l.width = 2;
            } else {
                // The ripple: grows out and fades as the hit does (the bridge decays it over ~2 s).
                if (hit <= 40) continue;
                float hv = hit / 1000.0f;
                scale = 1.0f + 0.28f * (1 - hv);
                opa = 255 * hv;
                l.color = C(T->warning);
                l.width = 3;
            }
            l.opa = (lv_opa_t)(opa > 255 ? 255 : opa);
            float pts[2][2];
            for (int e = 0; e < 2; e++) {
                float t = e ? t1 : t0;
                float x = sinf(t) * ax * scale, y = 0, z = cosf(t) * az * scale;
                float X = m[0][0] * x + m[0][1] * y + m[0][2] * z;
                float Y = m[1][0] * x + m[1][1] * y + m[1][2] * z;
                float D = m[2][0] * x + m[2][1] * y + m[2][2] * z;
                float persp = 1.0f / (1.0f - D * 0.0012f);
                pts[e][0] = cx + X * k * persp;
                pts[e][1] = cy - Y * k * persp;
                // The far half of the ring is behind the hull: fainter.
                if (e == 0 && D < 0) l.opa = (lv_opa_t)(l.opa * 0.45f);
            }
            l.p1.x = (lv_value_precise_t)pts[0][0]; l.p1.y = (lv_value_precise_t)pts[0][1];
            l.p2.x = (lv_value_precise_t)pts[1][0]; l.p2.y = (lv_value_precise_t)pts[1][1];
            lv_draw_line(layer, &l);
        }
    }
}

// Lasting damage: ember scorch marks on the sides the hull loss came from, fading as it's repaired.
static void holo_scorch(lv_layer_t *layer, float m[3][3], float k, int cx, int cy) {
    float sc[4] = {0};
    if (vmfd_get_f4(VF_HOLO_SCARS, sc) < 4) return;
    // Where each side's mark sits, in the ship's frame (the nose is -z): front, back, left, right.
    const float at[4][3] = {{0, 0, -0.62f}, {0, 0, 0.62f}, {-0.6f, 0, 0.1f}, {0.6f, 0, 0.1f}};
    uint32_t t = vmfd_millis();
    for (int i = 0; i < 4; i++) {
        float v = sc[i];
        if (v < 0.04f) continue;
        float x = at[i][0] * s_hp.ex, y = 0, z = at[i][2] * s_hp.ez;
        float X = m[0][0] * x + m[0][1] * y + m[0][2] * z;
        float Y = m[1][0] * x + m[1][1] * y + m[1][2] * z;
        float D = m[2][0] * x + m[2][1] * y + m[2][2] * z;
        float persp = 1.0f / (1.0f - D * 0.0012f);
        int px = (int)(cx + X * k * persp), py = (int)(cy - Y * k * persp);
        float base = (s_hp.ex > s_hp.ez ? s_hp.ex : s_hp.ez) * k * (0.10f + 0.16f * v);
        // Glowing embers: a dark burn, a red glow and a hot core that flickers.
        float flick = 0.75f + 0.25f * sinf((t + i * 977) * 0.011f);
        static const uint32_t col[3] = {0x3A0A04, 0xC2361A, 0xFFB15A};
        static const float rad[3] = {1.0f, 0.62f, 0.26f};
        static const float op[3] = {0.55f, 0.6f, 0.85f};
        for (int r = 0; r < 3; r++) {
            int rr = (int)(base * rad[r]) + 1;
            lv_draw_rect_dsc_t d;
            lv_draw_rect_dsc_init(&d);
            d.radius = LV_RADIUS_CIRCLE;
            d.bg_color = C(col[r]);
            d.bg_opa = (lv_opa_t)(255 * op[r] * (r == 2 ? flick : 1) * (0.4f + 0.6f * v) * (D < 0 ? 0.55f : 1));
            if (r == 1) {
                d.shadow_width = rr;
                d.shadow_color = C(col[1]);
                d.shadow_opa = (lv_opa_t)(120 * v);
            }
            lv_area_t a = {px - rr, py - rr, px + rr, py + rr};
            lv_draw_rect(layer, &d, &a);
        }
    }
}

// The ship's lines (the bridge's hololines.rs), after the points in the same picture: x y z, x y z
// (i16, × 64), brightness (low byte) and part (high), then a bit for each of 128 directions the line
// can be seen from. Returns how many there are.
#define HOLO_DIRS 128
#define HOLO_REC (7 + HOLO_DIRS / 16)
static int holo_lines(const vmfd_planet_t *pt, const uint16_t **rec) {
    if (pt->dlon != 1.0f || pt->dlat < 1 || pt->dlat > 20000) return 0;
    *rec = pt->px + (size_t)pt->w * pt->h;
    return (int)pt->dlat;
}

// The directions nearest a view, and how much each counts.
typedef struct { uint8_t i[4]; float w[4]; } holo_look_t;
static float (*s_hdir)[3];
static void holo_look(holo_look_t *l, float x, float y, float z) {
    float best[4] = {-2, -2, -2, -2};
    memset(l, 0, sizeof *l);
    for (int i = 0; i < HOLO_DIRS; i++) {
        float d = s_hdir[i][0] * x + s_hdir[i][1] * y + s_hdir[i][2] * z;
        for (int k = 0; k < 4; k++) {
            if (d <= best[k]) continue;
            for (int j = 3; j > k; j--) { best[j] = best[j - 1]; l->i[j] = l->i[j - 1]; }
            best[k] = d; l->i[k] = (uint8_t)i;
            break;
        }
    }
    // The fourth only sets the scale, so a direction fades out before it drops off the list.
    float sum = 0;
    for (int k = 0; k < 3; k++) { l->w[k] = best[k] - best[3] + 0.002f; sum += l->w[k]; }
    for (int k = 0; k < 3; k++) l->w[k] /= sum;
}

// One line into the light buffer, soft at its sides. The brightest line at a pixel wins, so where
// many meet they stay lines and don't pile up into a white patch.
static void holo_stroke(int size, float x0, float y0, float x1, float y1, int light, uint8_t sv) {
    float hi = size - 2.0f;
    // Cut to the picture.
    float dx = x1 - x0, dy = y1 - y0, t0 = 0, t1 = 1;
    float p[4] = {-dx, dx, -dy, dy}, q[4] = {x0 - 1, hi - x0, y0 - 1, hi - y0};
    for (int i = 0; i < 4; i++) {
        if (fabsf(p[i]) < 1e-6f) { if (q[i] < 0) return; continue; }
        float t = q[i] / p[i];
        if (p[i] < 0) { if (t > t0) t0 = t; } else if (t < t1) t1 = t;
    }
    if (t0 > t1) return;
    x1 = x0 + dx * t1; y1 = y0 + dy * t1; x0 += dx * t0; y0 += dy * t0;
    dx = x1 - x0; dy = y1 - y0;
    bool steep = fabsf(dy) > fabsf(dx);
    int n = (int)(steep ? fabsf(dy) : fabsf(dx)) + 1;
    int32_t fx = (int32_t)(x0 * 65536), fy = (int32_t)(y0 * 65536);
    int32_t sx = (int32_t)(dx * 65536 / n), sy = (int32_t)(dy * 65536 / n);
    int side = steep ? 1 : size;
    for (int i = 0; i <= n; i++, fx += sx, fy += sy) {
        int x = fx >> 16, y = fy >> 16;
        int f = ((steep ? fx : fy) >> 8) & 255;
        if (steep) y = (fy + 32768) >> 16; else x = (fx + 32768) >> 16;
        int at = y * size + x;
        int a = (light * (256 - f)) >> 8, b = (light * f) >> 8;
        if (a > s_hp.acc[at]) { s_hp.acc[at] = (uint16_t)a; if (sv > s_hp.sev[at]) s_hp.sev[at] = sv; }
        if (b > s_hp.acc[at + side]) { s_hp.acc[at + side] = (uint16_t)b; if (sv > s_hp.sev[at + side]) s_hp.sev[at + side] = sv; }
    }
}

// Draws the ship's lines, the ones behind the ship left out. m turns the model to the view.
static bool holo_draw_lines(const uint16_t *r, int n, int parts, float rad, float m[3][3], float k, int size, const uint8_t *zsev) {
    if (!s_hdir) {
        s_hdir = lv_malloc(sizeof(float) * 3 * HOLO_DIRS);
        if (!s_hdir) return false;
        for (int i = 0; i < HOLO_DIRS; i++) {
            float y = 1.0f - 2.0f * (i + 0.5f) / HOLO_DIRS, rr = sqrtf(1 - y * y), a = i * 2.3999632f;
            s_hdir[i][0] = rr * cosf(a); s_hdir[i][1] = y; s_hdir[i][2] = rr * sinf(a);
        }
    }
    static holo_look_t look[VMFD_PARTS_MAX + 1];
    if (parts > VMFD_PARTS_MAX) parts = VMFD_PARTS_MAX;
    holo_look(&look[0], m[2][0], m[2][1], m[2][2]);
    // A moving part is looked at from its own side: the view, turned back by how far it has turned.
    for (int i = 0; i < parts; i++) {
        const float *q = s_pm[i];
        holo_look(&look[i + 1], q[0] * m[2][0] + q[3] * m[2][1] + q[6] * m[2][2], q[1] * m[2][0] + q[4] * m[2][1] + q[7] * m[2][2],
                  q[2] * m[2][0] + q[5] * m[2][1] + q[8] * m[2][2]);
    }
    float half = size / 2.0f, inv_rad = 1.0f / rad;
    // Three levels of detail, in order: the finer lines come up as the ship gets bigger on the
    // screen (k: pixels a model unit), before they'd run together.
    float lvl[4] = {1, (k - 0.75f) / 0.5f, (k - 1.5f) / 0.8f, 0};
    for (int i = 1; i < 3; i++) lvl[i] = lvl[i] < 0 ? 0 : lvl[i] > 1 ? 1 : lvl[i];
    for (int i = 0; i < n; i++, r += HOLO_REC) {
        float fine = lvl[r[6] & 3] * ((r[6] & 3) ? 0.8f : 1.0f);
        if (fine <= 0) continue;
        int part = r[6] >> 8;
        const holo_look_t *l = &look[part <= parts ? part : 0];
        float see = 0;
        for (int j = 0; j < 3; j++) if (r[7 + (l->i[j] >> 4)] >> (l->i[j] & 15) & 1) see += l->w[j];
        if (see < 0.3f) continue;
        see = see > 0.75f ? 1 : (see - 0.3f) / 0.45f;
        float s[2][2], d = 0, zx = 0, zz = 0;
        for (int e = 0; e < 2; e++) {
            float x = (int16_t)r[e * 3] * (1 / 64.0f), y = (int16_t)r[e * 3 + 1] * (1 / 64.0f), z = (int16_t)r[e * 3 + 2] * (1 / 64.0f);
            zx += x * 0.5f; zz += z * 0.5f;
            if (part) part_xf(part, &x, &y, &z);
            float D = m[2][0] * x + m[2][1] * y + m[2][2] * z;
            float persp = k / (1.0f - D * 0.0012f);
            s[e][0] = half + (m[0][0] * x + m[0][1] * y + m[0][2] * z) * persp;
            s[e][1] = half - (m[1][0] * x + m[1][1] * y + m[1][2] * z) * persp;
            d += D * 0.5f;
        }
        float depth = 0.62f + 0.38f * (d * inv_rad + 1) * 0.5f;
        holo_stroke(size, s[0][0], s[0][1], s[1][0], s[1][1], (int)((r[6] & 0xFC) * see * depth * fine), zsev[zone_of(zx, zz) & 7]);
    }
    return true;
}

// The light gathered in the buffer, drawn over the page: each line crisp, with a glow round it.
static void holo_glow(lv_layer_t *layer, int size, int cx, int cy, uint32_t hull, bool lined, bool pulse, float fade, int shown) {
    // A soft glow: the light spread over its neighbours (two passes, across then down).
    uint16_t *acc = s_hp.acc, *tmp = s_hp.tmp;
    for (int y = 0; y < size; y++) {
        const uint16_t *row = acc + y * size;
        uint16_t *t = tmp + y * size;
        for (int x = 0; x < size; x++) {
            uint32_t v = row[x] * 4u;
            if (x > 0) v += row[x - 1] * 2u;
            if (x < size - 1) v += row[x + 1] * 2u;
            if (x > 1) v += row[x - 2];
            if (x < size - 2) v += row[x + 2];
            t[x] = (uint16_t)(v / 10 > 65535 ? 65535 : v / 10);
        }
    }
    uint32_t cols[3] = {hull, T->caution, T->warning};
    if (pulse) cols[2] = mix_rgb(T->warning, 0xFFFFFF, 60);
    uint8_t *img = s_hp.img;
    for (int y = 0; y < size; y++) {
        bool scan = (y % 3) == 0;
        for (int x = 0; x < size; x++) {
            int idx = y * size + x;
            uint32_t v = tmp[idx] * 4u;
            if (y > 0) v += tmp[idx - size] * 2u;
            if (y < size - 1) v += tmp[idx + size] * 2u;
            if (y > 1) v += tmp[idx - 2 * size];
            if (y < size - 2) v += tmp[idx + 2 * size];
            v = v / 10;
            // The point itself stays crisp, the spread is a glow around it.
            uint32_t lum = acc[idx] + (lined ? v / 5 : v / 2);
            if (lum > 1023) lum = 1023;
            uint8_t a = s_tone[lum], wh = s_white[lum];
            if (scan) a = (uint8_t)(a * 220 / 256);
            a = (uint8_t)(a * fade);
            uint32_t c = cols[s_hp.sev[idx]];
            if (!acc[idx] && s_hp.sev[idx] == 0 && x > 0 && x < size - 1) {
                // A glow pixel takes the colour of its brightest neighbour's area.
                uint8_t sv = s_hp.sev[idx - 1] > s_hp.sev[idx + 1] ? s_hp.sev[idx - 1] : s_hp.sev[idx + 1];
                c = cols[sv];
            }
            c = mix_rgb(c, 0xFFFFFF, wh);
            uint8_t *o = img + idx * 4;
            o[0] = c & 0xFF; o[1] = (c >> 8) & 0xFF; o[2] = (c >> 16) & 0xFF; o[3] = a;
        }
    }
    static lv_image_dsc_t dsc;
    memset(&dsc, 0, sizeof dsc);
    dsc.header.magic = LV_IMAGE_HEADER_MAGIC;
    dsc.header.cf = LV_COLOR_FORMAT_ARGB8888;
    dsc.header.w = (uint32_t)size;
    dsc.header.h = (uint32_t)size;
    dsc.header.stride = (uint32_t)size * 4;
    dsc.data = img;
    dsc.data_size = (uint32_t)size * size * 4;
    lv_image_cache_drop(&dsc);
    lv_draw_image_dsc_t d;
    lv_draw_image_dsc_init(&d);
    d.src = &dsc;
    if (shown > size) { d.scale_x = d.scale_y = shown * 256 / size; d.pivot.x = d.pivot.y = size / 2; }   // a big screen: drawn larger
    lv_area_t area = {cx - size / 2, cy - size / 2, cx - size / 2 + size - 1, cy - size / 2 + size - 1};
    lv_draw_image(layer, &d, &area);
}

static bool holo_points(lv_layer_t *layer, const holo_t *h, int cx, int cy, int r, float cy_, float sy_, float cp, float sp,
                        float zoom, uint32_t hull, float boom) {
    vmfd_planet_t pt;
    if (h->target || !vmfd_planet(4, &pt) || (pt.h != 5 && pt.h != 6) || pt.w == 0) return false;
    holo_pts_prepare(&pt);
    if (!s_hp.n) return false;
    int size = r * 2;
    if (size < 32) return false;
    if (size > 480) size = 480;
    if (!holo_pts_buffers(size)) return false;
    memset(s_hp.acc, 0, (size_t)size * size * 2);
    memset(s_hp.sev, 0, (size_t)size * size);
    // The whole turn as one matrix: the ship's climb and bank, then the view's yaw and pitch.
    float m[3][3];
    for (int c = 0; c < 3; c++) {
        float x = c == 0, y = c == 1, z = c == 2;
        model_xf(&x, &y, &z);
        float x1 = x * cy_ + z * sy_, z1 = -x * sy_ + z * cy_;
        m[0][c] = x1;                 // right
        m[1][c] = y * cp - z1 * sp;   // up
        m[2][c] = y * sp + z1 * cp;   // depth, as the faces use it
    }
    float k = (float)r * 0.96f / s_hp.rad * zoom;
    float half = size / 2.0f, inv_rad = 1.0f / s_hp.rad;
    const uint16_t *px = pt.px;
    int n = s_hp.n;
    bool pulse = (vmfd_millis() / 300) & 1;
    uint8_t zsev[5];
    for (int z = 0; z < 5; z++) zsev[z] = h->zones[z] >= 5 ? 2 : h->zones[z] >= 3 ? 1 : 0;
    const uint16_t *prow = (pt.h == 6 && s_pn) ? px + 5 * n : NULL;
    // With lines, the points are a faint skin under them (and the pieces of an explosion).
    const uint16_t *lrec = NULL;
    int nlines = holo_lines(&pt, &lrec);
    bool lined = boom <= 0 && nlines > 0;
    // The ship's width and height as posed (for the view), from its own extent: the model's origin
    // is often at the wheels, so measuring from it counted the whole height as half (the Zeus got
    // the upright ships' level view).
    float x_lo = 1e9f, x_hi = -1e9f, y_lo = 1e9f, y_hi = -1e9f;
    for (int i = 0; i < n; i++) {
        float x = (int16_t)px[i] * (1 / 64.0f), y = (int16_t)px[n + i] * (1 / 64.0f), z = (int16_t)px[2 * n + i] * (1 / 64.0f);
        int part = prow ? (int)(prow[i] & 0xFF) : 0;
        if (part) part_xf(part, &x, &y, &z);
        if (x < x_lo) x_lo = x;
        if (x > x_hi) x_hi = x;
        if (y < y_lo) y_lo = y;
        if (y > y_hi) y_hi = y;
        if (boom > 0) {
            // Broken apart: every point flies out from the middle.
            float d = sqrtf(x * x + y * y + z * z) + 1, push = boom * (80 + 140 * qrnd(i, 11));
            x += x / d * push; y += y / d * push + boom * 30 * (qrnd(i, 12) - 0.5f); z += z / d * push;
        }
        float X = m[0][0] * x + m[0][1] * y + m[0][2] * z;
        float Y = m[1][0] * x + m[1][1] * y + m[1][2] * z;
        float D = m[2][0] * x + m[2][1] * y + m[2][2] * z;
        float persp = 1.0f / (1.0f - D * 0.0012f);   // D grows towards the viewer: nearer is larger
        int sx = (int)(half + X * k * persp), sy2 = (int)(half - Y * k * persp);
        if ((unsigned)sx >= (unsigned)size || (unsigned)sy2 >= (unsigned)size) continue;
        const int8_t *nv = s_hp.nrm + i * 3;
        float nx_ = nv[0], ny_ = nv[1], nz_ = nv[2];
        if (part > 0 && part <= s_pn) {
            const float *pm = s_pm[part - 1];
            float a = nx_, b = ny_, c = nz_;
            nx_ = pm[0] * a + pm[1] * b + pm[2] * c;
            ny_ = pm[3] * a + pm[4] * b + pm[5] * c;
            nz_ = pm[6] * a + pm[7] * b + pm[8] * c;
        }
        float nz = (m[2][0] * nx_ + m[2][1] * ny_ + m[2][2] * nz_) * (1 / 127.0f);
        bool fold = s_hp.flags[i] & 1;
        float face = fabsf(nz);
        // Nearer is brighter; side-on surfaces glow (the rim); the far side is fainter.
        float depth = 0.55f + 0.45f * (D * inv_rad + 1) * 0.5f;
        float rim = (1 - face) * (1 - face);
        float lit = fold ? 1.25f : 0.55f + 1.1f * rim;
        if (lined) {
            if (fold || nz < 0.05f) continue;
            lit *= 0.35f;
        } else if (!fold && nz < 0) lit *= 0.45f;   // the far side, seen through the hologram
        float I = s_hp.light[i] * (1.25f / 255) * depth * lit * 0.6f;
        int idx = sy2 * size + sx;
        uint32_t a = s_hp.acc[idx] + (uint32_t)(I * 128);
        s_hp.acc[idx] = a > 65535 ? 65535 : (uint16_t)a;
        uint8_t sv = zsev[(s_hp.flags[i] >> 4) & 7];
        if (sv > s_hp.sev[idx]) s_hp.sev[idx] = sv;
    }
    // Taller than wide (with some give, so it doesn't flip back and forth): the level view.
    float wide = x_hi - x_lo, tall = y_hi - y_lo;
    if (!h->target && wide > 0) {
        bool t = s_holo_tall ? tall > wide * 0.85f : tall > wide * 1.15f;
        if (t != s_holo_tall) {
            s_holo_tall = t;
            if (!s_holo_touched) s_holo_pitch = t ? HOLO_PITCH_TALL : HOLO_PITCH_FLAT;   // from the next frame
        }
    }
    if (lined) holo_draw_lines(lrec, nlines, s_pm ? s_pn : 0, s_hp.rad, m, k, size, zsev);
    holo_glow(layer, size, cx, cy, hull, lined, pulse, boom > 0 ? 1 - boom : 1, size);
    if (boom <= 0) {
        holo_scorch(layer, m, k, cx, cy);
        holo_bubble(layer, h, m, k, cx, cy);
    }
    return true;
}

// ---- The station you're at or heading for, in lines -------------------------------------------------
// Picture kind 9 (the bridge's station.rs), from the player's own game files: its lines as a ship's
// are, then its landing pads. It turns slowly until a finger takes hold of it.
static float s_st_yaw = 30, s_st_pitch = 24, s_st_zoom = 1;
static bool s_st_held;
static uint32_t s_st_gen;

static void station_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    vmfd_planet_t pt;
    if (!vmfd_planet(9, &pt) || pt.h != HOLO_REC || pt.dlon != 1.0f) return;
    g_vmfd_step = "station";
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a), size = w < h ? w : h;
    // A wide panel shows more than a square of it: as wide as there's memory for.
    if (w > h) size = w < h * 3 / 2 ? w : h * 3 / 2;
    int want = size;
    if (size > 480) size = 480;
    if (size < 40 || !holo_pts_buffers(size)) return;
    holo_tones();
    memset(s_hp.acc, 0, (size_t)size * size * 2);
    memset(s_hp.sev, 0, (size_t)size * size);
    float cy = cosf(s_st_yaw * 0.0174533f), sy = sinf(s_st_yaw * 0.0174533f), cp = cosf(s_st_pitch * 0.0174533f), sp = sinf(s_st_pitch * 0.0174533f);
    float m[3][3] = {{cy, 0, sy}, {sy * sp, cp, -cy * sp}, {-sy * cp, sp, cy * cp}};
    float k = (w < h ? w : h) / 200.0f * s_st_zoom;
    static const uint8_t calm[8];
    holo_draw_lines(pt.px, pt.w, 0, 150, m, k * size / want, size, calm);
    int cx = (a.x1 + a.x2) / 2, cyy = (a.y1 + a.y2) / 2;
    holo_glow(layer, size, cx, cyy, (T->flags & VT_FLAG_LIGHT) || T->frame == VT_FRAME_GLASS ? T->text : T->accent2, true, false, 1, want);
    // The pads: a mark each, and its number and size where there's room for the words.
    int np = (int)pt.dlat;
    if (np > 40) np = 40;
    const uint16_t *pd = pt.px + (size_t)pt.w * pt.h;
    lv_area_t used[40];
    int nu = 0;
    lv_draw_rect_dsc_t mk;
    lv_draw_rect_dsc_init(&mk);
    mk.bg_color = C(T->ok);
    mk.border_width = 1;
    mk.border_color = lv_color_hex(0x000000);
    lv_draw_label_dsc_t ld;
    lv_draw_label_dsc_init(&ld);
    ld.font = &lv_font_montserrat_12;
    ld.text_local = 1;
    for (int i = 0; i < np; i++, pd += 5) {
        float x = (int16_t)pd[0] / 64.0f, y = (int16_t)pd[1] / 64.0f, z = (int16_t)pd[2] / 64.0f;
        float D = m[2][0] * x + m[2][1] * y + m[2][2] * z, ps = k / (1.0f - D * 0.0012f);
        int px = cx + (int)((m[0][0] * x + m[0][1] * y + m[0][2] * z) * ps), py = cyy - (int)((m[1][0] * x + m[1][1] * y + m[1][2] * z) * ps);
        if (px < a.x1 + 3 || px > a.x2 - 3 || py < a.y1 + 3 || py > a.y2 - 3) continue;
        lv_area_t q = {px - 3, py - 3, px + 3, py + 3};
        lv_draw_rect(layer, &mk, &q);
        static const char *const sz[] = {"XXS", "XXS", "XS", "S", "M", "L", "XL"};
        int num = pd[3] & 0xFF, cl = pd[3] >> 8;
        char t[12];
        if (num) snprintf(t, sizeof t, "%02d %s", num, sz[cl > 6 ? 6 : cl]);
        else snprintf(t, sizeof t, "%s", sz[cl > 6 ? 6 : cl]);
        int tw = lv_text_get_width(t, (uint32_t)strlen(t), ld.font, 0), th = lv_font_get_line_height(ld.font);
        lv_area_t ta = {px + 6, py - th / 2, px + 6 + tw, py + th / 2};
        if (ta.x2 > a.x2) { ta.x1 = px - 6 - tw; ta.x2 = px - 6; }
        bool hit = ta.y1 < a.y1 || ta.y2 > a.y2;
        for (int u = 0; u < nu && !hit; u++) hit = ta.x1 <= used[u].x2 + 2 && ta.x2 >= used[u].x1 - 2 && ta.y1 <= used[u].y2 && ta.y2 >= used[u].y1;
        if (hit) continue;
        used[nu++] = ta;
        ld.text = t;
        ld.color = lv_color_hex(0x000000);
        lv_area_t sh = ta;
        lv_area_move(&sh, 1, 1);
        lv_draw_label(layer, &ld, &sh);
        ld.color = C(T->text);
        lv_draw_label(layer, &ld, &ta);
    }
    // How big it is.
    char t[24];
    if (pt.lon0 >= 1000) snprintf(t, sizeof t, "%.1f km", pt.lon0 / 1000); else snprintf(t, sizeof t, "%.0f m", pt.lon0);
    ld.text = t;
    ld.color = C(T->dim);
    ld.align = LV_TEXT_ALIGN_RIGHT;
    lv_area_t ta = {a.x2 - 90, a.y1 + 8, a.x2 - 2, a.y1 + 8 + lv_font_get_line_height(ld.font)};
    lv_draw_label(layer, &ld, &ta);
    g_vmfd_step = "";
}
static void station_drag_cb(lv_event_t *e) {
    lv_point_t v;
    lv_indev_get_vect(lv_indev_active(), &v);
    if (!v.x && !v.y) return;
    s_st_held = true;
    s_st_yaw += v.x * 0.6f / s_st_zoom;
    s_st_pitch += v.y * 0.5f / s_st_zoom;
    if (s_st_pitch > 89) s_st_pitch = 89;
    if (s_st_pitch < -89) s_st_pitch = -89;
    lv_obj_invalidate(lv_event_get_target(e));
}
static void station_zoom(int d) {
    if (!d) { s_st_zoom = 1; s_st_yaw = 30; s_st_pitch = 24; s_st_held = false; }
    else s_st_zoom *= d > 0 ? 1.35f : 1 / 1.35f;
    if (s_st_zoom > 8) s_st_zoom = 8;
    if (s_st_zoom < 0.6f) s_st_zoom = 0.6f;
}
static void station_zoom_cb(lv_event_t *e) {
    station_zoom((int)(intptr_t)lv_event_get_user_data(e));
    lv_obj_invalidate(lv_obj_get_parent(lv_event_get_target(e)));
}
#endif

void ui_station_zoom(lv_obj_t *o, int dir) {   // from buttons elsewhere (the star map's)
#ifndef VMFD_LV_BUILTIN_MEM
    station_zoom(dir);
    lv_obj_invalidate(o);
#else
    (void)o; (void)dir;
#endif
}

bool ui_station_has(void) {
#ifdef VMFD_LV_BUILTIN_MEM
    return false;
#else
    return vmfd_planet(9, NULL);
#endif
}

lv_obj_t *ui_station(lv_obj_t *parent) {
    lv_obj_t *o = ui_box(parent);
#ifndef VMFD_LV_BUILTIN_MEM
    lv_obj_add_event_cb(o, station_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_add_flag(o, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_SCROLLABLE | LV_OBJ_FLAG_SCROLL_CHAIN | LV_OBJ_FLAG_GESTURE_BUBBLE);
    lv_obj_add_event_cb(o, station_drag_cb, LV_EVENT_PRESSING, NULL);
    ui_view_buttons(o, station_zoom_cb);
#endif
    return o;
}

// Turns it, a little at a time, while nobody holds it.
void ui_station_update(lv_obj_t *o) {
#ifndef VMFD_LV_BUILTIN_MEM
    static uint32_t at;
    vmfd_planet_t pt;
    if (!o || !vmfd_planet(9, &pt)) return;
    // Its buttons only where they fit.
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) {
        if (lv_obj_get_height(o) < (g_compact ? 78 : 102)) lv_obj_add_flag(lv_obj_get_child(o, i), LV_OBJ_FLAG_HIDDEN);
        else lv_obj_remove_flag(lv_obj_get_child(o, i), LV_OBJ_FLAG_HIDDEN);
    }
    if (pt.gen != s_st_gen) { s_st_gen = pt.gen; s_st_held = false; s_st_zoom = 1; lv_obj_invalidate(o); }
    if (s_st_held || vmfd_millis() - at < 100) return;
    s_st_yaw += at ? (vmfd_millis() - at > 500 ? 0.4f : (vmfd_millis() - at) * 0.004f) : 0;
    if (s_st_yaw > 360) s_st_yaw -= 360;
    at = vmfd_millis();
    lv_obj_invalidate(o);
#else
    (void)o;
#endif
}

static void holo_draw_cb_(lv_event_t *e);

// Into the quantum tunnel and out of it: as the jump starts your ship shoots away to a point ahead,
// and as it ends she comes back from there. The tunnel (vmfd_ui_fx.c) waits for her to be gone.
#define JUMP_OUT_MS 850
#define JUMP_IN_MS 900
static uint32_t s_jump_out, s_jump_in, s_holo_seen;
static bool jump_step(void) {
    static bool was, known;
    uint32_t now = vmfd_millis();
    bool qt = vmfd_i(VF_QT_STATE, 0) == 4 && vmfd_b(VF_VEH_PRESENT);
    if (known && qt != was && g_settings.reserved[2]) {
        if (qt) { s_jump_out = now | 1; s_jump_in = 0; }
        else { s_jump_in = now | 1; s_jump_out = 0; }
    }
    was = qt;
    known = true;
    // No tunnel to follow her into (tapped away, or effects off): she comes back.
    if (s_jump_out && now - s_jump_out > JUMP_OUT_MS + 150) { s_jump_out = 0; s_jump_in = now | 1; }
    bool going = s_jump_out || (s_jump_in && now - s_jump_in < JUMP_IN_MS + 80);
    if (s_jump_in && now - s_jump_in >= JUMP_IN_MS + 80) s_jump_in = 0;
    return going;
}
bool ui_holo_leaving(void) {
    uint32_t now = vmfd_millis();
    if (now - s_holo_seen > 400) return false;   // no ship on this page
    jump_step();
    return s_jump_out && now - s_jump_out < JUMP_OUT_MS;
}
// How far away she is now: 0 here, 1 gone.
static float jump_far(void) {
    uint32_t now = vmfd_millis();
    if (s_jump_out) { float t = (now - s_jump_out) / (float)JUMP_OUT_MS; return t < 1 ? t * t * t : 1; }
    if (s_jump_in && now - s_jump_in < JUMP_IN_MS) { float t = 1 - (now - s_jump_in) / (float)JUMP_IN_MS; return t * t * t; }
    return 0;
}

static void holo_draw_cb(lv_event_t *e) {
    g_vmfd_step = "hologram";
    holo_draw_cb_(e);
    g_vmfd_step = "";
}
static void holo_draw_cb_(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    holo_t *h = lv_event_get_user_data(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), hh = lv_area_get_height(&a);
    int cx = a.x1 + w / 2, cy = a.y1 + hh / 2;
    int r = (w < hh ? w : hh) / 2;
    bool aegis = T->chrome == VT_CHROME_STD;
    uint32_t now_ms = vmfd_millis();
    // A fresh hit shakes the ship (not the shield ring).
    int shx = 0, shy = 0;
    if (!h->target && h->hit > 0.02f) {
        float m = h->hit * (r / 25.0f + 1);
        shx = (int)(sinf(now_ms * 0.09f) * m);
        shy = (int)(cosf(now_ms * 0.13f) * m);
    }
    // Your ship banks and climbs as it flies; the target and a hand-turned view don't.
    float bank = h->target ? 0 : h->bank, climb = h->target ? 0 : h->climb;
    s_mc = cosf(climb * 0.0174533f); s_ms = sinf(climb * 0.0174533f);
    s_bc = cosf(bank * 0.0174533f); s_bs = sinf(bank * 0.0174533f);

    if (h->show_shields) {
        // Front, back, left, right as arcs around the ship (LVGL angles: 0 = right, clockwise).
        static const int16_t a4[4][2] = {{232, 308}, {52, 128}, {142, 218}, {322, 38}};
        // Always the four sides, as on the Hits ring: a ship with one shield bubble (or two halves)
        // shows it on each side it covers.
        int nf = h->nfaces;
        int aw = aegis ? r / 5 : r / 9;
        if (aw < 4) aw = 4;
        // The faces turn with the ship: front stays at its nose.
        int rot = (int)(h->target ? -(180 - h->aspect) : -s_holo_yaw);
        for (int i = 0; i < 4; i++) {
            lv_draw_arc_dsc_t d;
            lv_draw_arc_dsc_init(&d);
            d.center.x = cx;
            d.center.y = cy;
            d.radius = (uint16_t)(r - 1);
            d.width = (uint16_t)aw;
            d.rounded = aegis ? 0 : 1;
            d.start_angle = (a4[i][0] + rot + 720) % 360;
            d.end_angle = (a4[i][1] + rot + 720) % 360;
            // Track first, then the face's strength as brightness: a face at zero is only its track.
            d.color = C(T->line);
            d.opa = LV_OPA_40;
            lv_draw_arc(layer, &d);
            int v = nf == 4 ? h->faces[i] : nf == 2 ? (i < 2 ? h->faces[i] : (h->faces[0] + h->faces[1]) / 2) : nf >= 1 ? h->faces[0] : -1;
            if (v > 0 && h->shields_on) {
                d.color = C(face_color(v));
                d.opa = (lv_opa_t)(LV_OPA_20 + (LV_OPA_70 - LV_OPA_20) * v / 1000);
                lv_draw_arc(layer, &d);
            }
            // A hit on this side flashes its arc.
            int hit = h->hits[i];
            if (hit > 30) {
                d.color = C(0xFFFFFF);
                d.opa = (lv_opa_t)(hit * 200 / 1000);
                d.width = (uint16_t)(aw + 2);
                lv_draw_arc(layer, &d);
                d.width = (uint16_t)aw;
            }
        }
        // F, B, L, R just inside each side, small, as on the Hits ring.
        if (r >= 60) {
            static const char *lab[4] = {"F", "B", "L", "R"};
            static const int16_t mid[4] = {270, 90, 180, 0};
            lv_draw_label_dsc_t ld;
            lv_draw_label_dsc_init(&ld);
            ld.font = &lv_font_montserrat_12;
            ld.color = C(T->dim);
            ld.align = LV_TEXT_ALIGN_CENTER;
            int rr = r - aw - 10;
            for (int i = 0; i < 4; i++) {
                float a = (float)(mid[i] + rot) * 0.0174533f;
                int x = cx + (int)(cosf(a) * rr), y = cy + (int)(sinf(a) * rr);
                lv_area_t la = {x - 8, y - 7, x + 8, y + 7};
                ld.text = lab[i];
                lv_draw_label(layer, &ld, &la);
            }
        }
        r -= aw + (aegis ? r / 10 : 4);
    }

    const int8_t (*segs)[6];
    int n = h->target ? vmfd_target_shape(&segs, NULL) : vmfd_shape(&segs, NULL);
    if (!n) {
        // No outline yet: a simple dart, so the widget is never blank.
        static const int8_t dart[6][6] = {{0, 0, -120, 80, 0, 90}, {80, 0, 90, 0, 0, 50}, {0, 0, 50, -80, 0, 90},
                                          {-80, 0, 90, 0, 0, -120}, {0, 0, -120, 0, 30, 60}, {0, 30, 60, 0, 0, 50}};
        segs = dart;
        n = 6;
    }
    // Moving parts (gear, wings...) of a ship from the game's files.
    const uint8_t *sparts = NULL;
    {
        int32_t srev = 0, prev = 0;
        if (!h->target) vmfd_shape(NULL, &srev);
        holo_parts_begin(h->target, srev);
        if (s_pn && (vmfd_seg_parts(&sparts, &prev) != n || prev != srev)) sparts = NULL;
    }
    // Turn (yaw), tilt (pitch), then a mild perspective so the far side reads as further away.
    float yaw = h->target ? 180.0f - h->aspect : s_holo_yaw, pitch = h->target ? 28.0f : s_holo_pitch;
    float zoom = h->target ? 1.0f : s_holo_zoom;
    if (!h->target) {
        s_holo_seen = now_ms;
        float far = jump_far();
        if (far > 0) {
            // Down the middle and up a little, with the light she leaves behind.
            int ty = cy - r * 2 / 5;
            lv_draw_line_dsc_t sl;
            lv_draw_line_dsc_init(&sl);
            sl.round_start = sl.round_end = 1;
            for (int i = 0; i < 14; i++) {
                float a = i * 0.4488f + 0.2f, d0 = r * (0.10f + 0.9f * (1 - far)), d1 = d0 + r * far * (0.35f + 0.05f * (i % 5));
                int x0 = cx + (int)(cosf(a) * d0), y0 = ty + (int)(sinf(a) * d0 * 0.8f), x1 = cx + (int)(cosf(a) * d1), y1 = ty + (int)(sinf(a) * d1 * 0.8f);
                if (x0 == x1 && y0 == y1) continue;   // LVGL can't draw a line with no length
                sl.p1.x = x0; sl.p1.y = y0; sl.p2.x = x1; sl.p2.y = y1;
                sl.color = C(i % 3 ? T->accent : T->text);
                sl.width = i % 3 ? 1 : 2;
                sl.opa = (lv_opa_t)(200 * far * (1.2f - far) / 0.36f > 255 ? 255 : 200 * far * (1.2f - far) / 0.36f);
                lv_draw_line(layer, &sl);
            }
            cy += (int)((ty - cy) * far);
            zoom *= 1 - 0.985f * far;
            if (far > 0.985f) return;
        }
    }
    float ya = yaw * 0.0174533f, pa = pitch * 0.0174533f;
    float cy_ = cosf(ya), sy_ = sinf(ya), cp = cosf(pa), sp = sinf(pa);
    float k = (float)r / 127.0f * zoom * 0.95f;
    holo_cam_t cam = {cy_, sy_, cp, sp, k, cx, cy};
    // Quantum: behind the ship.
    if (!h->target && ui_qfx_active()) holo_qfx(layer, &cam, r);
    cx += shx;
    cy += shy;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    uint32_t hull = aegis ? (T->variant == VT_VAR_ANVIL ? 0xF0E4E2 : 0xEDE6D2) : (T->frame == VT_FRAME_GLASS ? T->text : T->accent2);
    if (T->flags & VT_FLAG_LIGHT) hull = T->text;
    // Damage: the hull reddens as it's worn down, and flashes red on a fresh hit.
    if (!h->target) {
        int t = (int)(h->hurt * 150 + h->hit * 220);
        if (t > 240) t = 240;
        if (t > 0) hull = mix_rgb(hull, T->warning, t);
    }
    // Broken apart: every edge flies out from the middle and fades over 2.5 s.
    float boom = 0;
    if (!h->target && h->boom_at) {
        boom = (now_ms - h->boom_at) / 2500.0f;
        if (boom >= 1) return;
    }
    // The hologram of light, when the bridge sent the ship's points (not on wireframe or light themes).
#ifndef VMFD_LV_BUILTIN_MEM
    if (!(T->flags & (VT_FLAG_OUTLINE | VT_FLAG_LIGHT)) && holo_points(layer, h, cx, cy, r, cy_, sy_, cp, sp, zoom, hull, boom)) return;
#endif
    l.color = C(hull);
    bool dense = n > 300;
    // The solid ship under its outline (not on wireframe themes, and not for the target).
    const int8_t (*tris)[9];
    int nt = (h->target || boom > 0 || (T->flags & VT_FLAG_OUTLINE)) ? 0 : vmfd_faces(&tris, NULL);
    const uint8_t *fparts = NULL;
    if (nt && s_pn) {
        int32_t frev, srev;
        vmfd_shape(NULL, &srev);
        if (vmfd_face_parts(&fparts, &frev) != nt || frev != srev) fparts = NULL;
    }
    if (nt) draw_solid(layer, h, tris, nt, cx, cy, k, cy_, sy_, cp, sp, mix_rgb(T->text, hull, 90), fparts);
    // Project every segment once into a small stack buffer per batch.
    for (int pass = 0; pass < 2; pass++) {
        l.width = pass == 0 ? 3 : 1;
        l.opa = pass == 0 ? LV_OPA_10 : (dense || nt ? LV_OPA_60 : LV_OPA_90);
        if (boom > 0) l.opa = (lv_opa_t)(l.opa * (1 - boom));
        if (pass == 0 && nt) continue;
        if (pass == 0 && (T->flags & VT_FLAG_LIGHT)) continue;
        for (int i = 0; i < n; i++) {
            float sx[2], sy2[2];
            // Breaking apart: the edge moves out along its middle's direction, and tumbles a little.
            float ox = 0, oy = 0, oz = 0;
            if (boom > 0) {
                float mx = (segs[i][0] + segs[i][3]) * 0.5f, my = (segs[i][1] + segs[i][4]) * 0.5f, mz = (segs[i][2] + segs[i][5]) * 0.5f;
                float d = sqrtf(mx * mx + my * my + mz * mz) + 1;
                float push = boom * (80 + 140 * qrnd(i, 11));
                ox = mx / d * push; oy = my / d * push + boom * 30 * (qrnd(i, 12) - 0.5f); oz = mz / d * push;
            }
            for (int e = 0; e < 2; e++) {
                float x = segs[i][e * 3], y = segs[i][e * 3 + 1], z = segs[i][e * 3 + 2];
                if (sparts) part_xf(sparts[i], &x, &y, &z);
                x += ox; y += oy; z += oz;
                model_xf(&x, &y, &z);
                float x1 = x * cy_ + z * sy_, z1 = -x * sy_ + z * cy_;
                float up = y * cp - z1 * sp;      // up on screen
                float depth = y * sp + z1 * cp;   // toward the viewer
                float persp = 1.0f / (1.0f + depth * 0.0014f);
                sx[e] = cx + x1 * k * persp;
                sy2[e] = cy - up * k * persp;
            }
            // Edges seen end-on shrink to a dot; LVGL's line drawer can't take a zero-length line.
            if (fabsf(sx[0] - sx[1]) < 1.0f && fabsf(sy2[0] - sy2[1]) < 1.0f) continue;
            l.p1.x = (int32_t)sx[0]; l.p1.y = (int32_t)sy2[0];
            l.p2.x = (int32_t)sx[1]; l.p2.y = (int32_t)sy2[1];
            if (l.p1.x == l.p2.x && l.p1.y == l.p2.y) continue;
            lv_draw_line(layer, &l);
        }
    }
    if (h->show_shields && h->nfaces > 1 && T->variant == VT_VAR_ARGO) {
        // Argo's SHIELDS screen: each face's strength printed beside it.
        static const int16_t ang4[4] = {270, 90, 180, 0};
        static const int16_t ang2[2] = {270, 90};
        char t[8];
        lv_draw_label_dsc_t d;
        lv_draw_label_dsc_init(&d);
        d.font = F.label;
        d.color = C(T->caution);
        int rr = (w < hh ? w : hh) / 2 - 4;
        for (int i = 0; i < h->nfaces && i < 4; i++) {
            int a = (h->nfaces == 4 ? ang4[i] : ang2[i]) - (int)yaw;
            int v = h->faces[i] < 0 ? 0 : h->faces[i] / 10;
            snprintf(t, sizeof t, "%d", v);
            d.text = t;
            d.text_local = 1;
            lv_point_t sz;
            lv_text_get_size(&sz, t, d.font, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
            int tx = cx + (int)(rr * 0.82f * cosf(a * 0.0174533f)) - sz.x / 2;
            int ty = cy + (int)(rr * 0.82f * sinf(a * 0.0174533f)) - sz.y / 2;
            if (h->nfaces == 4 && (i == 2 || i == 3)) ty -= rr / 3;
            lv_area_t ta = {tx, ty, tx + sz.x, ty + sz.y};
            lv_draw_label(layer, &d, &ta);
        }
    }
}

static void holo_drag_cb(lv_event_t *e) {
    lv_indev_t *in = lv_indev_active();
    if (!in) return;
    lv_point_t v;
    lv_indev_get_vect(in, &v);
    if (!v.x && !v.y) return;
    s_holo_yaw += v.x * 0.8f;
    if (s_holo_yaw > 180) s_holo_yaw -= 360;
    if (s_holo_yaw < -180) s_holo_yaw += 360;
    s_holo_pitch += v.y * 0.5f;
    s_holo_touched = true;
    if (s_holo_pitch < 0) s_holo_pitch = 0;
    if (s_holo_pitch > 90) s_holo_pitch = 90;
    lv_obj_invalidate(lv_event_get_target(e));
}

static void holo_zoom_cb(lv_event_t *e) {
    int dir = (int)(intptr_t)lv_event_get_user_data(e);
    lv_obj_t *btn = lv_event_get_target(e);
    lv_obj_t *holo = lv_obj_get_user_data(btn) ? (lv_obj_t *)lv_obj_get_user_data(btn) : lv_obj_get_parent(btn);
    if (dir == 0) { s_holo_yaw = 0; s_holo_pitch = s_holo_tall ? HOLO_PITCH_TALL : HOLO_PITCH_FLAT; s_holo_zoom = 1.0f; s_holo_touched = false; }
    else s_holo_zoom *= dir > 0 ? 1.25f : 0.8f;
    vmfd_ui_holo_view(s_holo_yaw, s_holo_pitch, s_holo_zoom);
    lv_obj_invalidate(holo);
}

static lv_obj_t *view_btn(lv_obj_t *parent, const char *sym, lv_event_cb_t cb, int dir) {
    lv_obj_t *b = lv_button_create(parent);
    lv_obj_remove_style_all(b);
    int s = g_compact ? 22 : 30;
    lv_obj_set_size(b, s, s);
    lv_obj_add_flag(b, LV_OBJ_FLAG_IGNORE_LAYOUT);
    lv_obj_set_style_border_width(b, 1, 0);
    lv_obj_set_style_border_color(b, C(T->accent2), 0);
    lv_obj_set_style_bg_color(b, C(T->panel), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_70, 0);
    lv_obj_set_style_radius(b, T->radius ? 4 : 0, 0);
    lv_obj_center(ui_label(b, &lv_font_montserrat_14, T->text, sym));
    lv_obj_add_event_cb(b, cb, LV_EVENT_CLICKED, (void *)(intptr_t)dir);
    return b;
}

lv_obj_t *ui_view_btn(lv_obj_t *parent, const char *sym, lv_event_cb_t cb, int v) { return view_btn(parent, sym, cb, v); }

// Zoom in, zoom out and back to the cockpit's view, in a column on the widget's right edge.
void ui_view_buttons(lv_obj_t *o, lv_event_cb_t cb) {
    int s = g_compact ? 22 : 30, g = 4;
    lv_obj_t *b1 = view_btn(o, LV_SYMBOL_PLUS, cb, 1);
    lv_obj_t *b2 = view_btn(o, LV_SYMBOL_MINUS, cb, -1);
    lv_obj_t *b3 = view_btn(o, LV_SYMBOL_REFRESH, cb, 0);
    lv_obj_align(b1, LV_ALIGN_BOTTOM_RIGHT, 0, -2 * (s + g));
    lv_obj_align(b2, LV_ALIGN_BOTTOM_RIGHT, 0, -(s + g));
    lv_obj_align(b3, LV_ALIGN_BOTTOM_RIGHT, 0, 0);
}

// The hologram's buttons moved out beside it, to its lower right, for a ring that fills the widget
// (StarTrip). Call once the hologram is in place.
void ui_holo_buttons_beside(lv_obj_t *holo) {
    if (!holo) return;
    lv_obj_t *p = lv_obj_get_parent(holo);
    lv_obj_update_layout(p);
    int s = g_compact ? 22 : 30, g = 4;
    for (int i = 0; lv_obj_get_child_count(holo); i++) {
        lv_obj_t *b = lv_obj_get_child(holo, 0);
        lv_obj_set_user_data(b, holo);
        lv_obj_set_parent(b, p);
        lv_obj_align_to(b, holo, LV_ALIGN_OUT_RIGHT_BOTTOM, g, -(2 - i) * (s + g));
    }
}

// The hologram's buttons in a row under another widget (the Self Status page's Hull readout), so
// they keep clear of the ship. Call once both are in place.
void ui_holo_buttons_under(lv_obj_t *holo, lv_obj_t *anchor) {
    if (!holo || !anchor) return;
    lv_obj_t *p = lv_obj_get_parent(holo);
    lv_obj_update_layout(p);
    int s = g_compact ? 22 : 30, g = 4;
    for (int i = 0; lv_obj_get_child_count(holo); i++) {
        lv_obj_t *b = lv_obj_get_child(holo, 0);
        lv_obj_set_user_data(b, holo);
        lv_obj_set_parent(b, p);
        lv_obj_align_to(b, anchor, LV_ALIGN_OUT_BOTTOM_RIGHT, -(2 - i) * (s + g), g * 2);
    }
}

lv_obj_t *ui_holo(lv_obj_t *parent, int w, int h, bool shields) {
    lv_obj_t *o = ui_box(parent);
    lv_obj_set_size(o, w, h);
    holo_t *st = lv_malloc(sizeof(holo_t));
    memset(st, 0, sizeof *st);
    for (int i = 0; i < 4; i++) st->faces[i] = -1;
    st->show_shields = shields;
    st->shields_on = true;
    st->gen = vmfd_shape_generation();
    lv_obj_add_event_cb(o, holo_draw_cb, LV_EVENT_DRAW_MAIN, st);
    lv_obj_add_event_cb(o, holo_del_cb, LV_EVENT_DELETE, st);
    lv_obj_set_user_data(o, st);
    // Drag across to turn the ship, up and down to tilt it.
    lv_obj_add_flag(o, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_SCROLL_CHAIN | LV_OBJ_FLAG_GESTURE_BUBBLE);
    lv_obj_add_event_cb(o, holo_drag_cb, LV_EVENT_PRESSING, NULL);
    ui_view_buttons(o, holo_zoom_cb);
    return o;
}

// Your ship's motion and damage on the hologram: bank from how fast the heading turns, climb from
// the vertical speed, a red tint as the hull wears, a shake and flash on a hit, and breaking apart
// when the hull is gone. True when it needs drawing again.
static bool holo_fly(holo_t *st) {
    uint32_t now = vmfd_millis();
    float dt = st->last_ms ? (now - st->last_ms) / 1000.0f : 0;
    if (dt > 0.3f) dt = 0.3f;
    st->last_ms = now;
    bool moving = false;
    float hdg = vmfd_f(VF_HEADING, NAN), spd = vmfd_f(VF_SPEED, 0), vsi = vmfd_f(VF_VSI, 0);
    bool landed = vmfd_b(VF_LANDED) || !vmfd_b(VF_VEH_PRESENT);
    if (!isnan(hdg)) {
        if (st->hdg_at && hdg != st->hdg_prev) {
            float dh = hdg - st->hdg_prev;
            if (dh > 180) dh -= 360;
            if (dh < -180) dh += 360;
            float span = (now - st->hdg_at) / 1000.0f;
            if (span > 0.03f && span < 3) st->turn_rate = dh / span;
            st->hdg_at = now;
        } else if (!st->hdg_at) st->hdg_at = now;
        st->hdg_prev = hdg;
    }
    if (st->hdg_at && now - st->hdg_at > 1200) st->turn_rate *= 0.8f;   // the heading stopped changing
    float want_bank = 0, want_climb = 0;
    if (!landed && spd > 5) {
        want_bank = st->turn_rate * 1.1f;
        if (want_bank > 38) want_bank = 38;
        if (want_bank < -38) want_bank = -38;
        float horiz = sqrtf(fmaxf(1, spd * spd - vsi * vsi));
        want_climb = atan2f(vsi, horiz) * 57.2958f * 0.8f;
        if (want_climb > 30) want_climb = 30;
        if (want_climb < -30) want_climb = -30;
    }
    float kk = 1 - expf(-dt * 3.0f);
    float nb = st->bank + (want_bank - st->bank) * kk, nc = st->climb + (want_climb - st->climb) * kk;
    if (fabsf(nb - st->bank) > 0.15f || fabsf(nc - st->climb) > 0.15f) moving = true;
    st->bank = nb;
    st->climb = nc;
    // Damage.
    float hull;
    if (vmfd_get_f(VF_HULL, &hull)) {
        float hurt = 1 - hull;
        if (hurt < 0) hurt = 0;
        if (fabsf(hurt - st->hurt) > 0.01f) { st->hurt = hurt; moving = true; }
        if (st->hull_prev > 0 && hull < st->hull_prev - 0.005f) {
            st->hit += 0.6f + (st->hull_prev - hull) * 4;
            if (st->hit > 1) st->hit = 1;
        }
        // Destroyed: the hull hit zero while flying.
        if (hull <= 0.005f && st->hull_prev > 0.02f && !st->boom_at) st->boom_at = now | 1;
        if (hull > 0.05f && st->boom_at) st->boom_at = 0;   // a new ship, or repaired
        st->hull_prev = hull;
    }
    if (st->hit > 0) { st->hit -= dt * 1.1f; if (st->hit < 0) st->hit = 0; moving = true; }
    if (st->boom_at && now - st->boom_at < 2600) moving = true;
    return moving;
}

void ui_holo_update(lv_obj_t *o) {
    if (!o) return;
    holo_t *st = lv_obj_get_user_data(o);
    bool dirty = false;
    uint32_t g = vmfd_shape_generation();
    if (g != st->gen) { st->gen = g; dirty = true; }
    uint32_t fg = 0;
    vmfd_faces(NULL, &fg);
    if (st->target) { int32_t r = 0; vmfd_target_shape(NULL, &r); fg = (uint32_t)r; }
    if (fg != st->fgen) { st->fgen = fg; dirty = true; }
    float f[4];
    if (!st->target) {
        float hv[4] = {0};
        int hn = vmfd_get_f4(VF_HIT_FACES, hv);
        for (int i = 0; i < 4; i++) {
            int v = i < hn ? (int)(hv[i] * 1000) : 0;
            if (abs(v - st->hits[i]) > 40 || (v == 0 && st->hits[i])) { st->hits[i] = (int16_t)v; dirty = true; }
        }
        static const uint16_t zf[5][2] = {{VF_ANN_RADR, VF_ANN_RADR}, {VF_ANN_PWR, VF_ANN_COOL}, {VF_ANN_WPN, VF_ANN_WPN},
                                          {VF_ANN_THR, VF_ANN_THR}, {VF_ANN_THR, VF_ANN_QDRV}};
        bool warn = false;
        // Areas are tinted only once the hull has taken damage: a lit annunciator alone (weapons
        // unpowered, say) is not damage, and an undamaged ship stays the hologram's own colour.
        bool hurt = vmfd_f(VF_HULL, 1.0f) < 0.995f;
        for (int z = 0; z < 5; z++) {
            int a = hurt ? vmfd_i(zf[z][0], 1) : 0, b = hurt ? vmfd_i(zf[z][1], 1) : 0;
            if (a < 3) a = 0;
            if (b < 3) b = 0;
            int worst = a > b ? a : b;
            if (worst != st->zones[z]) { st->zones[z] = (uint8_t)worst; dirty = true; }
            if (worst >= 5) warn = true;
        }
        // Warning areas pulse.
        uint8_t ph = (uint8_t)((vmfd_millis() / 300) & 1);
        if (warn && ph != st->pulse) { st->pulse = ph; dirty = true; }
        if (holo_fly(st)) dirty = true;
        if (jump_step()) dirty = true;
        if (qfx_step()) dirty = true;
    } else {
        int a = (int)vmfd_f(VF_TGT_ASPECT, 0);
        if (abs(a - st->aspect) >= 2) { st->aspect = (int16_t)a; dirty = true; }
    }
    int n = vmfd_get_f4(st->target ? VF_TGT_SHIELD_FACES : VF_SHIELD_FACES, f);
    if (n != st->nfaces) { st->nfaces = (uint8_t)n; dirty = true; }
    for (int i = 0; i < n && i < 4; i++) {
        int v = (int)(f[i] * 1000);
        if (v != st->faces[i]) { st->faces[i] = (int16_t)v; dirty = true; }
    }
    bool on = true;
    if (!st->target) vmfd_get_b(VF_PWR_SHIELD_GEN, &on);
    if (on != st->shields_on) { st->shields_on = on; dirty = true; }
    if (dirty) lv_obj_invalidate(o);
}

// ---- The QT page's warp: behind the spool and calibration rings ------------------------------------
// While the drive spools, short arcs circle the gauges, faster as it spools; ready, they pulse; in
// travel, streaks fly out from the middle like stars going past, after a flash at the jump.
static void warp_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), hh = lv_area_get_height(&a);
    int cx = a.x1 + w / 2, cy = a.y1 + hh / 2, r = (w < hh ? w : hh) / 2;
    if (!ui_qfx_active()) return;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    float glow = s_qfx.spin * (1 - s_qfx.warp);
    if (glow > 0.01f) {
        lv_draw_arc_dsc_t d;
        lv_draw_arc_dsc_init(&d);
        d.center.x = cx; d.center.y = cy;
        d.rounded = 1;
        float beat = s_qfx.ready * (0.5f + 0.5f * sinf(s_qfx.phase * 3.0f));
        for (int ring = 0; ring < 3; ring++) {
            float lit = s_qfx.align * 3 - ring;
            lit = lit < 0.2f ? 0.2f : lit > 1 ? 1 : lit;
            d.radius = (uint16_t)(r * (0.32f + 0.1f * ring));
            d.width = (uint16_t)(r > 80 ? 3 : 2);
            d.color = C(ring == 1 ? T->accent2 : T->accent);
            d.opa = (lv_opa_t)(220 * glow * lit * (0.7f + 0.5f * beat) > 255 ? 255 : 220 * glow * lit * (0.7f + 0.5f * beat));
            int start = (int)(s_qfx.phase * (ring & 1 ? -70 : 90) * (1 + 0.3f * ring)) % 360;
            if (start < 0) start += 360;
            for (int q = 0; q < 3; q++) {
                int a0 = (start + q * 120) % 360;
                d.start_angle = a0;
                d.end_angle = (a0 + 40 + (int)(30 * s_qfx.align)) % 360;
                lv_draw_arc(layer, &d);
            }
        }
    }
    if (s_qfx.warp > 0.01f) {
        for (int i = 0; i < 64; i++) {
            float ang = qrnd(i, 21) * 6.283f, sp = 0.5f + qrnd(i, 22);
            float t = fmodf(qrnd(i, 23) + s_qfx.flow * 0.05f * sp, 1.0f);   // 0 at the middle, 1 at the edge
            float d0 = r * (0.1f + 0.9f * t * t), len = r * (0.05f + 0.35f * s_qfx.warp * t);
            float x0 = cx + cosf(ang) * d0, y0 = cy + sinf(ang) * d0;
            float x1 = cx + cosf(ang) * (d0 + len), y1 = cy + sinf(ang) * (d0 + len);
            if (fabsf(x1 - x0) < 1 && fabsf(y1 - y0) < 1) continue;
            l.color = C(qrnd(i, 24) > 0.7f ? T->ok : T->accent);
            l.width = t > 0.6f ? 2 : 1;
            l.opa = (lv_opa_t)(220 * s_qfx.warp * t);
            l.p1.x = (int32_t)x0; l.p1.y = (int32_t)y0; l.p2.x = (int32_t)x1; l.p2.y = (int32_t)y1;
            if (l.p1.x == l.p2.x && l.p1.y == l.p2.y) continue;
            lv_draw_line(layer, &l);
        }
    }
    if (s_qfx.flash > 0) {
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.bg_color = C(0xFFFFFF);
        d.bg_opa = (lv_opa_t)(150 * s_qfx.flash);
        d.radius = LV_RADIUS_CIRCLE;
        int rr = (int)(r * (0.3f + 0.7f * (1 - s_qfx.flash)));
        lv_area_t fa = {cx - rr, cy - rr, cx + rr, cy + rr};
        lv_draw_rect(layer, &d, &fa);
    }
}

lv_obj_t *ui_warp(lv_obj_t *parent, int size) {
    lv_obj_t *o = ui_box(parent);
    lv_obj_set_size(o, size, size);
    lv_obj_add_flag(o, LV_OBJ_FLAG_FLOATING);
    lv_obj_center(o);
    lv_obj_add_event_cb(o, warp_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    return o;
}

void ui_warp_update(lv_obj_t *o) {
    if (!o) return;
    static bool was;
    bool on = qfx_step();
    if (on || was) lv_obj_invalidate(o);
    was = on;
}

// A hologram of the target: its outline turned to its aspect, with its shield faces.
lv_obj_t *ui_holo_target(lv_obj_t *parent, int w, int h) {
    lv_obj_t *o = ui_holo(parent, w, h, true);
    holo_t *st = lv_obj_get_user_data(o);
    st->target = true;
    // No camera buttons: the target's own aspect sets the view.
    while (lv_obj_get_child_count(o)) lv_obj_delete(lv_obj_get_child(o, 0));
    lv_obj_remove_flag(o, LV_OBJ_FLAG_CLICKABLE);
    return o;
}

lv_obj_t *ui_hudbar(lv_obj_t *parent, int w, int h) {
    static lv_grad_dsc_t grad;
    grad.dir = LV_GRAD_DIR_HOR;
    grad.stops_count = 3;
    grad.stops[0].color = lv_color_hex(0x3ACB7A); grad.stops[0].frac = 0;   grad.stops[0].opa = LV_OPA_COVER;
    grad.stops[1].color = lv_color_hex(0x4C8FE6); grad.stops[1].frac = 150; grad.stops[1].opa = LV_OPA_COVER;
    grad.stops[2].color = lv_color_hex(0xE8367E); grad.stops[2].frac = 255; grad.stops[2].opa = LV_OPA_COVER;
    lv_obj_t *frame = ui_box(parent);
    lv_obj_set_size(frame, w, h + 6);
    lv_obj_set_style_border_width(frame, 1, 0);
    lv_obj_set_style_border_color(frame, C(T->accent2), 0);
    lv_obj_set_style_border_side(frame, (lv_border_side_t)(LV_BORDER_SIDE_LEFT | LV_BORDER_SIDE_RIGHT), 0);
    lv_obj_set_style_pad_hor(frame, 4, 0);
    lv_obj_t *bar = lv_bar_create(frame);
    lv_obj_set_size(bar, LV_PCT(100), h);
    lv_obj_center(bar);
    lv_bar_set_range(bar, 0, 1000);
    lv_obj_set_style_radius(bar, 0, 0);
    lv_obj_set_style_radius(bar, 0, LV_PART_INDICATOR);
    lv_obj_set_style_bg_color(bar, C(T->line), 0);
    lv_obj_set_style_bg_opa(bar, LV_OPA_50, 0);
    lv_obj_set_style_bg_grad(bar, &grad, LV_PART_INDICATOR);
    lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, LV_PART_INDICATOR);
    return bar;
}

// HUD-style zoned bar: green, blue and magenta zones with end caps and a white value marker.
typedef struct { int16_t green_end, magenta_start, value; } zone_t;

static void zone_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_current_target(e);
    zone_t *z = lv_obj_get_user_data(o);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int cap = 6;
    int x1 = a.x1 + cap, x2 = a.x2 - cap, w = x2 - x1;
    int bh = lv_area_get_height(&a) / 2;
    int y1 = a.y1 + (lv_area_get_height(&a) - bh) / 2, y2 = y1 + bh - 1;
    lv_draw_rect_dsc_t r;
    lv_draw_rect_dsc_init(&r);
    r.radius = 0;
    struct { int from, to; uint32_t col; } zones[3] = {
        {0, z->green_end, 0x3ACB7A}, {z->green_end, z->magenta_start, 0x6CB6F0}, {z->magenta_start, 1000, 0xE8367E}};
    for (int i = 0; i < 3; i++) {
        lv_area_t zr = {x1 + w * zones[i].from / 1000, y1, x1 + w * zones[i].to / 1000 - (i < 2 ? 2 : 0), y2};
        if (zr.x2 <= zr.x1) continue;
        r.bg_color = C(zones[i].col);
        r.bg_opa = LV_OPA_80;
        lv_draw_rect(layer, &r, &zr);
    }
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(T->accent2);
    l.width = 2;
    l.p1.x = a.x1 + 2; l.p1.y = a.y1; l.p2.x = a.x1 + 2; l.p2.y = a.y2;
    lv_draw_line(layer, &l);
    l.p1.x = a.x2 - 2; l.p2.x = a.x2 - 2;
    lv_draw_line(layer, &l);
    if (z->value >= 0) {
        int vx = x1 + w * (z->value > 1000 ? 1000 : z->value) / 1000;
        l.color = C(T->text);
        l.width = 3;
        l.p1.x = vx; l.p1.y = a.y1; l.p2.x = vx; l.p2.y = a.y2;
        lv_draw_line(layer, &l);
    }
}

lv_obj_t *ui_zonebar(lv_obj_t *parent, int w, int h, int green_end, int magenta_start) {
    zone_t *z = lv_malloc(sizeof *z);
    z->green_end = (int16_t)green_end;
    z->magenta_start = (int16_t)magenta_start;
    z->value = -1;
    lv_obj_t *o = ui_box(parent);
    lv_obj_set_size(o, w, h);
    lv_obj_set_user_data(o, z);
    lv_obj_add_event_cb(o, free_user_data_cb, LV_EVENT_DELETE, z);
    lv_obj_add_event_cb(o, zone_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    return o;
}

void ui_zonebar_set(lv_obj_t *o, int value) {
    zone_t *z = lv_obj_get_user_data(o);
    if (!z || z->value == value) return;
    z->value = (int16_t)value;
    lv_obj_invalidate(o);
}

void ui_tick_label(lv_obj_t *label) {
    lv_obj_set_style_border_side(label, LV_BORDER_SIDE_LEFT, 0);
    lv_obj_set_style_border_width(label, 2, 0);
    lv_obj_set_style_border_color(label, C(T->accent2), 0);
    lv_obj_set_style_pad_left(label, 6, 0);
}

// ---- Widgets ----------------------------------------------------------------------------------

typedef struct {
    int style;
    float min, max;
    lv_obj_t *arc, *scale, *needle, *bar, *value, *unit;
} gauge_t;

lv_obj_t *ui_gauge(lv_obj_t *parent, int style, const char *title, const char *unit, float min, float max, int size) {
    gauge_t *g = lv_malloc(sizeof *g);
    memset(g, 0, sizeof *g);
    g->style = style;
    g->min = min;
    g->max = max;
    lv_obj_t *box = ui_box(parent);
    lv_obj_set_user_data(box, g);
    lv_obj_add_event_cb(box, free_user_data_cb, LV_EVENT_DELETE, g);
    int track = g_compact ? 8 : 12;

    if (style == VT_GAUGE_BAR) {
        lv_obj_set_size(box, size, LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(box, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_style_pad_row(box, 2, 0);
        lv_obj_t *row = ui_row(box, 4);
        lv_obj_set_flex_align(row, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_END);
        lv_obj_t *t = ui_label(row, F.label, T->dim, ui_up(title));
        lv_obj_set_flex_grow(t, 1);
        lv_label_set_long_mode(t, LV_LABEL_LONG_DOT);  // gives way to a long value with an ellipsis
        lv_obj_set_height(t, lv_font_get_line_height(F.label));
        g->value = ui_label(row, F.big, T->text, "--");
        g->unit = ui_label(row, F.small, T->dim, unit ? unit : "");
        g->bar = lv_bar_create(box);
        lv_obj_set_size(g->bar, LV_PCT(100), track + 6);
        lv_bar_set_range(g->bar, 0, 1000);
        lv_obj_set_style_radius(g->bar, T->radius ? 4 : 0, 0);
        lv_obj_set_style_radius(g->bar, T->radius ? 4 : 0, LV_PART_INDICATOR);
        lv_obj_set_style_bg_color(g->bar, C(T->line), 0);
        lv_obj_set_style_bg_opa(g->bar, LV_OPA_50, 0);
        lv_obj_set_style_bg_color(g->bar, C(T->accent), LV_PART_INDICATOR);
        if (T->flags & VT_FLAG_SEGMENTS) ui_segments(g->bar, g_compact ? 6 : 8);
        if (T->flags & VT_FLAG_OUTLINE) {
            lv_obj_set_style_bg_opa(g->bar, LV_OPA_TRANSP, 0);
            lv_obj_set_style_border_width(g->bar, 1, 0);
            lv_obj_set_style_border_color(g->bar, C(T->line), 0);
            lv_obj_set_style_bg_opa(g->bar, LV_OPA_TRANSP, LV_PART_INDICATOR);
            lv_obj_set_style_border_width(g->bar, 2, LV_PART_INDICATOR);
            lv_obj_set_style_border_color(g->bar, C(T->accent), LV_PART_INDICATOR);
        }
        return box;
    }

    lv_obj_set_size(box, size, size);
    if (style == VT_GAUGE_NEEDLE) {
        g->scale = lv_scale_create(box);
        lv_obj_set_size(g->scale, size, size);
        lv_obj_center(g->scale);
        lv_scale_set_mode(g->scale, LV_SCALE_MODE_ROUND_INNER);
        lv_scale_set_range(g->scale, (int32_t)min, (int32_t)max);
        lv_scale_set_angle_range(g->scale, 270);
        lv_scale_set_rotation(g->scale, 135);
        lv_scale_set_total_tick_count(g->scale, 41);
        lv_scale_set_major_tick_every(g->scale, 10);
        lv_scale_set_label_show(g->scale, false);
        lv_obj_set_style_bg_color(g->scale, C(T->panel2), 0);
        lv_obj_set_style_bg_opa(g->scale, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(g->scale, LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_border_width(g->scale, T->frame == VT_FRAME_BEZEL ? 4 : 2, 0);
        lv_obj_set_style_border_color(g->scale, C(T->line), 0);
        lv_obj_set_style_arc_width(g->scale, 0, LV_PART_MAIN);
        lv_obj_set_style_line_color(g->scale, C(T->dim), LV_PART_ITEMS);
        lv_obj_set_style_length(g->scale, size / 22, LV_PART_ITEMS);
        lv_obj_set_style_line_color(g->scale, C(T->text), LV_PART_INDICATOR);
        lv_obj_set_style_line_width(g->scale, 3, LV_PART_INDICATOR);
        lv_obj_set_style_length(g->scale, size / 11, LV_PART_INDICATOR);
        lv_obj_set_style_pad_all(g->scale, 6, 0);
        g->needle = lv_line_create(g->scale);
        lv_obj_set_style_line_width(g->needle, g_compact ? 3 : 4, 0);
        lv_obj_set_style_line_color(g->needle, C(T->accent), 0);
        lv_obj_set_style_line_rounded(g->needle, true, 0);
        lv_scale_set_line_needle_value(g->scale, g->needle, size / 2 - size / 8, (int32_t)min);
        lv_obj_t *hub = ui_box(box);
        lv_obj_set_size(hub, size / 10, size / 10);
        lv_obj_center(hub);
        lv_obj_set_style_radius(hub, LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_bg_color(hub, C(T->accent), 0);
        lv_obj_set_style_bg_opa(hub, LV_OPA_COVER, 0);
    } else {
        g->arc = lv_arc_create(box);
        lv_obj_set_size(g->arc, size, size);
        lv_obj_center(g->arc);
        lv_arc_set_bg_angles(g->arc, 135, 45);
        lv_arc_set_range(g->arc, 0, 1000);
        lv_arc_set_value(g->arc, 0);
        lv_obj_remove_style(g->arc, NULL, LV_PART_KNOB);
        lv_obj_remove_flag(g->arc, LV_OBJ_FLAG_CLICKABLE);
        int w = (T->flags & VT_FLAG_OUTLINE) ? 2 : track;
        lv_obj_set_style_arc_width(g->arc, w, LV_PART_MAIN);
        lv_obj_set_style_arc_width(g->arc, (T->flags & VT_FLAG_OUTLINE) ? 4 : track, LV_PART_INDICATOR);
        lv_obj_set_style_arc_color(g->arc, C(T->line), LV_PART_MAIN);
        lv_obj_set_style_arc_opa(g->arc, (T->flags & VT_FLAG_OUTLINE) ? LV_OPA_COVER : LV_OPA_60, LV_PART_MAIN);
        lv_obj_set_style_arc_color(g->arc, C(T->accent), LV_PART_INDICATOR);
        lv_obj_set_style_arc_rounded(g->arc, T->radius > 0, LV_PART_MAIN);
        lv_obj_set_style_arc_rounded(g->arc, T->radius > 0, LV_PART_INDICATOR);
    }
    lv_obj_t *col = ui_col(box, 0);
    lv_obj_set_flex_align(col, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_align(col, LV_ALIGN_CENTER, 0, style == VT_GAUGE_NEEDLE ? size / 5 : 0);
    g->value = ui_label(col, style == VT_GAUGE_NEEDLE ? F.value : F.big, T->text, "--");
    g->unit = ui_label(col, F.small, T->dim, unit ? unit : "");
    lv_obj_t *t = ui_label(box, F.label, T->dim, ui_up(title));
    lv_obj_align(t, LV_ALIGN_BOTTOM_MID, 0, 0);
    return box;
}

void ui_gauge_set(lv_obj_t *box, float value, const char *text, int sev) {
    gauge_t *g = lv_obj_get_user_data(box);
    if (!g) return;
    float r = (g->max > g->min) ? (value - g->min) / (g->max - g->min) : 0;
    if (r < 0) r = 0;
    if (r > 1) r = 1;
    if (isnan(value) || sev == SEV_NONE) r = 0;
    uint32_t col = ui_sev_color(sev == SEV_NONE ? SEV_OK : sev);
    if (g->arc) {
        lv_arc_set_value(g->arc, (int32_t)(r * 1000));
        lv_obj_set_style_arc_color(g->arc, C(col), LV_PART_INDICATOR);
    }
    if (g->bar) {
        lv_bar_set_value(g->bar, (int32_t)(r * 1000), LV_ANIM_OFF);
        lv_obj_set_style_bg_color(g->bar, C(col), LV_PART_INDICATOR);
        if (T->flags & VT_FLAG_OUTLINE) lv_obj_set_style_border_color(g->bar, C(col), LV_PART_INDICATOR);
    }
    if (g->scale) {
        lv_scale_set_line_needle_value(g->scale, g->needle, lv_obj_get_width(g->scale) / 2 - lv_obj_get_width(g->scale) / 8,
                                       (int32_t)(g->min + r * (g->max - g->min)));
        lv_obj_set_style_line_color(g->needle, C(col), 0);
    }
    ui_set_text(g->value, text);
    ui_set_color(g->value, sev == SEV_NONE ? T->dim : (sev == SEV_OK ? T->text : ui_sev_color(sev)));
}

void ui_gauge_unit(lv_obj_t *box, const char *unit) {
    gauge_t *g = lv_obj_get_user_data(box);
    if (g && g->unit) ui_set_text(g->unit, unit);
}

lv_obj_t *ui_barrow(lv_obj_t *parent, const char *title) {
    lv_obj_t *box = ui_box(parent);
    lv_obj_set_size(box, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(box, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(box, 2, 0);
    lv_obj_t *row = ui_row(box, 4);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(row, F.label, T->dim, ui_up(title));
    ui_label(row, F.body, T->text, "--");
    lv_obj_t *bar = lv_bar_create(box);
    lv_obj_set_size(bar, LV_PCT(100), g_compact ? 7 : 10);
    lv_bar_set_range(bar, 0, 1000);
    int rad = T->radius ? 3 : 0;
    lv_obj_set_style_radius(bar, rad, 0);
    lv_obj_set_style_radius(bar, rad, LV_PART_INDICATOR);
    lv_obj_set_style_bg_color(bar, C(T->line), 0);
    lv_obj_set_style_bg_opa(bar, LV_OPA_50, 0);
    lv_obj_set_style_bg_color(bar, C(T->accent), LV_PART_INDICATOR);
    if (T->flags & VT_FLAG_OUTLINE) {
        lv_obj_set_style_bg_opa(bar, LV_OPA_TRANSP, 0);
        lv_obj_set_style_border_width(bar, 1, 0);
        lv_obj_set_style_border_color(bar, C(T->line), 0);
    }
    if (T->frame == VT_FRAME_ELBOW) {
        lv_obj_set_style_radius(bar, LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_radius(bar, LV_RADIUS_CIRCLE, LV_PART_INDICATOR);
    }
    if (T->flags & VT_FLAG_SEGMENTS) {
        lv_obj_set_height(bar, g_compact ? 8 : 12);
        lv_obj_set_style_radius(bar, 0, 0);
        lv_obj_set_style_radius(bar, 0, LV_PART_INDICATOR);
        ui_segments(bar, g_compact ? 5 : 7);
    }
    return box;
}

// Blinking for a value at a warning level (fuel, food and water at 15% or less): the object fades in
// and out until it's no longer warned about.
static void flash_exec(void *o, int32_t v) { lv_obj_set_style_opa((lv_obj_t *)o, (lv_opa_t)v, 0); }

void ui_flash(lv_obj_t *o, bool on) {
    if (!o) return;
    bool now = lv_obj_has_flag(o, LV_OBJ_FLAG_USER_4);
    if (on == now) return;
    if (on) {
        lv_obj_add_flag(o, LV_OBJ_FLAG_USER_4);
        lv_anim_t a;
        lv_anim_init(&a);
        lv_anim_set_var(&a, o);
        lv_anim_set_values(&a, LV_OPA_COVER, LV_OPA_30);
        lv_anim_set_duration(&a, 450);
        lv_anim_set_playback_duration(&a, 450);
        lv_anim_set_repeat_count(&a, LV_ANIM_REPEAT_INFINITE);
        lv_anim_set_exec_cb(&a, flash_exec);
        lv_anim_start(&a);
    } else {
        lv_obj_remove_flag(o, LV_OBJ_FLAG_USER_4);
        lv_anim_delete(o, flash_exec);
        lv_obj_set_style_opa(o, LV_OPA_COVER, 0);
    }
}

void ui_barrow_set(lv_obj_t *b, float ratio, const char *text, int sev) {
    lv_obj_t *row = lv_obj_get_child(b, 0);
    lv_obj_t *val = lv_obj_get_child(row, 1);
    lv_obj_t *bar = lv_obj_get_child(b, 1);
    if (isnan(ratio) || ratio < 0) ratio = 0;
    if (ratio > 1) ratio = 1;
    lv_bar_set_value(bar, (int32_t)(ratio * 1000), LV_ANIM_OFF);
    uint32_t col = ui_sev_color(sev == SEV_NONE ? SEV_OK : sev);
    lv_obj_set_style_bg_color(bar, C(col), LV_PART_INDICATOR);
    ui_set_text(val, text);
    ui_set_color(val, sev == SEV_NONE ? T->dim : (sev == SEV_OK ? T->text : ui_sev_color(sev)));
    ui_flash(bar, sev == SEV_WARNING);
}

lv_obj_t *ui_vbar(lv_obj_t *parent, const char *title, int w, int h, int min, int max) {
    lv_obj_t *box = ui_col(parent, 2);
    lv_obj_set_flex_align(box, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(box, F.label, T->dim, ui_up(title));
    lv_obj_t *bar = lv_bar_create(box);
    lv_obj_set_size(bar, w, h);
    lv_bar_set_mode(bar, LV_BAR_MODE_SYMMETRICAL);
    lv_bar_set_range(bar, min, max);
    lv_obj_set_style_bg_color(bar, C(T->panel2), 0);
    lv_obj_set_style_border_width(bar, 1, 0);
    lv_obj_set_style_border_color(bar, C(T->line), 0);
    lv_obj_set_style_bg_color(bar, C(T->accent), LV_PART_INDICATOR);
    lv_obj_set_style_radius(bar, T->radius ? 3 : 0, 0);
    lv_obj_set_style_radius(bar, T->radius ? 3 : 0, LV_PART_INDICATOR);
    if (T->flags & VT_FLAG_SEGMENTS) {
        lv_obj_set_style_radius(bar, 0, 0);
        lv_obj_set_style_radius(bar, 0, LV_PART_INDICATOR);
        ui_segments(bar, g_compact ? 5 : 7);
    }
    // A fixed width that holds the longest value, so a changing number never pushes it wider.
    lv_point_t sz, tz;
    lv_text_get_size(&sz, "-000", F.body, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
    lv_text_get_size(&tz, ui_up(title), F.label, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
    int bw = LV_MAX(LV_MAX(sz.x, tz.x), w) + 4;
    lv_obj_set_width(box, bw);
    lv_obj_t *v = ui_label(box, F.body, T->text, "--");
    lv_obj_set_width(v, lv_pct(100));
    lv_obj_set_style_text_align(v, LV_TEXT_ALIGN_CENTER, 0);
    lv_label_set_long_mode(v, LV_LABEL_LONG_CLIP);
    return box;
}

void ui_vbar_set(lv_obj_t *b, float value, const char *text) {
    lv_obj_t *bar = lv_obj_get_child(b, 1);
    lv_bar_set_value(bar, (int32_t)value, LV_ANIM_OFF);
    ui_set_text(lv_obj_get_child(b, 2), text);
}

lv_obj_t *ui_readout(lv_obj_t *parent, const char *title, const lv_font_t *font) {
    lv_obj_t *box = ui_col(parent, 0);
    ui_label(box, F.label, T->dim, ui_up(title));
    ui_label(box, font ? font : F.value, T->text, "--");
    return box;
}

void ui_readout_set(lv_obj_t *r, const char *text, int sev) {
    lv_obj_t *v = lv_obj_get_child(r, 1);
    ui_set_text(v, text);
    ui_set_color(v, sev == SEV_NONE ? T->dim : (sev == SEV_OK ? T->text : ui_sev_color(sev)));
}

lv_obj_t *ui_chip(lv_obj_t *parent, const char *text) {
    lv_obj_t *c = ui_box(parent);
    lv_obj_set_size(c, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_set_style_pad_hor(c, g_compact ? 5 : 8, 0);
    lv_obj_set_style_pad_ver(c, 2, 0);
    lv_obj_set_style_radius(c, T->frame == VT_FRAME_ELBOW ? LV_RADIUS_CIRCLE : (T->radius ? 4 : 0), 0);
    lv_obj_set_style_border_width(c, 1, 0);
    lv_obj_set_style_border_color(c, C(T->line), 0);
    lv_obj_set_style_bg_color(c, C(T->lamp_off), 0);
    lv_obj_set_style_bg_opa(c, LV_OPA_COVER, 0);
    ui_label(c, F.small, T->lamp_off_text, ui_up(text));
    if (T->shape == VT_SHAPE_SLANT) {
        lv_obj_set_style_pad_hor(c, g_compact ? 9 : 13, 0);
        ui_shape(c, VT_SHAPE_SLANT);
    }
    return c;
}

// A CrimeStat chip: hidden at 0, else "CRIMESTAT n" on a colour from pale yellow (1) to bright red
// (5), the same on every theme so the level reads at a glance. Dark text on all five (each passes
// 4.5:1 on its colour).
void ui_chip_crimestat(lv_obj_t *c, int32_t cs) {
    if (!c) return;
    if (cs <= 0) { lv_obj_add_flag(c, LV_OBJ_FLAG_HIDDEN); return; }
    lv_obj_remove_flag(c, LV_OBJ_FLAG_HIDDEN);
    static const uint32_t COL[5] = {0xF6EDB8, 0xF7D84A, 0xF6A531, 0xF26A2E, 0xFF2424};
    int i = cs > 5 ? 4 : (int)cs - 1;
    char b[24];
    snprintf(b, sizeof b, "CRIMESTAT %ld", (long)cs);
    lv_obj_t *l = lv_obj_get_child(c, 0);
    ui_set_text(l, b);
    lv_obj_set_style_bg_color(c, lv_color_hex(COL[i]), 0);
    lv_obj_set_style_bg_opa(c, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(c, lv_color_hex(COL[i]), 0);
    ui_set_color(l, 0x14110A);
}

void ui_chip_set(lv_obj_t *c, const char *text, int sev) {
    lv_obj_t *l = lv_obj_get_child(c, 0);
    if (text) ui_set_text(l, ui_up(text));
    uint32_t bg, fg;
    switch (sev) {
        case SEV_CAUTION: bg = T->caution; fg = T->on_caution; break;
        case SEV_WARNING: bg = T->warning; fg = T->on_warning; break;
        case SEV_OK: case SEV_GOOD: bg = T->accent; fg = T->on_accent; break;
        default: bg = T->lamp_off; fg = T->lamp_off_text; break;
    }
    if (T->flags & VT_FLAG_OUTLINE && (sev == SEV_OK || sev == SEV_GOOD)) {
        lv_obj_set_style_bg_color(c, C(T->bg), 0);
        lv_obj_set_style_border_color(c, C(T->accent), 0);
        fg = T->accent;
    } else {
        lv_obj_set_style_bg_color(c, C(bg), 0);
        lv_obj_set_style_border_color(c, C(sev == SEV_NONE ? T->line : bg), 0);
    }
    ui_set_color(l, fg);
}

// Lamps: annunciator states 1 nominal, 2 off, 3 minor flash, 4 minor on, 5 major flash, 6 major on.
typedef struct { uint16_t field; char text[16]; } lamp_t;

lv_obj_t *ui_lamp(lv_obj_t *parent, const char *text, uint16_t field, int w, int h) {
    lamp_t *d = lv_malloc(sizeof *d);
    d->field = field;
    strncpy(d->text, text, sizeof d->text - 1);
    d->text[sizeof d->text - 1] = 0;
    lv_obj_t *l = ui_box(parent);
    lv_obj_set_size(l, w, h);
    lv_obj_set_user_data(l, d);
    lv_obj_add_event_cb(l, free_user_data_cb, LV_EVENT_DELETE, d);
    lv_obj_set_style_radius(l, T->frame == VT_FRAME_ELBOW ? 0 : (T->radius ? 3 : 0), 0);  // StarTrip: square blocks
    lv_obj_set_style_bg_opa(l, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(l, 1, 0);
    lv_obj_t *lab = ui_label(l, h < 24 ? F.small : F.body, T->lamp_off_text, text);
    lv_obj_center(lab);
    if (T->shape == VT_SHAPE_SLANT) ui_shape(l, VT_SHAPE_SLANT);
    ui_lamp_update(l);
    return l;
}

// A warning light's state as it should be read (the lamps and the master caution alike): as
// Starglance reads them, the hit light is always major, and THR lit in NAV is the quantum drive
// at work, not a thruster fault.
int32_t ui_lamp_state(uint16_t field) {
    int32_t s = vmfd_i(field, 0);
    if (field == VF_ANN_HIT && (s == 3 || s == 4)) s += 2;
    if (field == VF_ANN_THR && vmfd_i(VF_MASTER_MODE, 0) == 1 && s >= 3) s = 1;
    return s;
}

void ui_lamp_update(lv_obj_t *l) {
    lamp_t *d = lv_obj_get_user_data(l);
    if (!d) return;
    int32_t s = ui_lamp_state(d->field);
    bool blink_on = (vmfd_millis() / 400) % 2 == 0;
    int level = 0;  // 0 unlit, 1 caution, 2 warning
    if (s == 4 || (s == 3 && blink_on)) level = 1;
    if (s == 6 || (s == 5 && blink_on)) level = 2;
    if ((s == 3 || s == 5) && !blink_on) level = -(s == 3 ? 1 : 2);  // flashing, dark phase
    uint32_t bg = T->lamp_off, fg = T->lamp_off_text, border = T->frame == VT_FRAME_GLASS ? T->accent2 : T->line;
    if (level == 1) { bg = T->caution; fg = T->on_caution; border = bg; }
    if (level == 2) { bg = T->warning; fg = T->on_warning; border = bg; }
    if (level < 0) border = level == -1 ? T->caution : T->warning;
    if (s == 1) fg = T->lamp_off_text;
    if (T->chrome == VT_CHROME_STD) {
        // The game's boxed lamps: a lit box when nominal, bare text when off, a coloured box when lit.
        bool anvil = T->variant == VT_VAR_ANVIL;
        lv_opa_t opa = LV_OPA_TRANSP;
        int lv = level < 0 ? -level : level;
        uint32_t col = lv == 2 ? T->warning : lv == 1 ? T->caution : T->accent;
        if (s == 1) { border = T->accent; fg = T->text; opa = anvil ? LV_OPA_30 : LV_OPA_TRANSP; bg = T->accent; }
        else if (level == 0) { border = T->bg; fg = T->dim; }
        else { border = col; fg = col; bg = col; opa = level > 0 ? LV_OPA_20 : LV_OPA_TRANSP; }
        if (T->variant == VT_VAR_ARGO) {
            // Argo's pod: amber outlines when nominal; a caution fills amber, a warning red.
            if (s == 1) { border = T->caution; fg = T->caution; opa = LV_OPA_TRANSP; }
            else if (level > 0) { bg = col; fg = lv == 2 ? T->on_warning : T->on_caution; opa = LV_OPA_COVER; }
        } else if (T->variant == VT_VAR_TUMBRIL) {
            // Cyclone keys: a glowing cyan face when lit, yellow when they want attention, red for
            // a warning, a dark key with its name when off.
            if (s == 1) { bg = 0x4FD8F0; border = 0xA8F0FA; fg = 0x04202A; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = col; border = col; fg = lv == 2 ? T->on_warning : T->on_caution; opa = LV_OPA_COVER; }
            else { bg = 0x1C1F22; border = 0x3A4046; fg = 0xC8CCD0; opa = LV_OPA_COVER; }
        } else if (T->variant == VT_VAR_RSIZ) {
            // Zeus lamps: lavender-ringed keys when lit, a cream ring when they want attention,
            // red for a warning, bare text when off.
            if (s == 1) { bg = 0x1A1E2A; border = 0xB8B4F2; fg = 0xF0F2FA; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? T->warning : 0x2E2A1A; border = lv == 2 ? T->warning : 0xF2E0A0; fg = lv == 2 ? T->on_warning : 0xF2E0A0; opa = LV_OPA_COVER; }
            else { fg = 0xD8DEEA; }
        } else if (T->variant == VT_VAR_RSI) {
            // Skylark lamps: white-ringed rounded keys when lit, orange when they want attention,
            // red for a warning, bare text when off.
            if (s == 1) { bg = 0x1A1E22; border = 0xF2F4F6; fg = 0xF2F4F6; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? T->warning : 0x3A2410; border = lv == 2 ? T->warning : 0xF29A3A; fg = lv == 2 ? T->on_warning : 0xF7B060; opa = LV_OPA_COVER; }
            else { fg = 0xD4DAE0; }
        } else if (T->variant == VT_VAR_VANDUUL) {
            // Scythe keys: slanted violet blocks when lit, yellow or red when they want attention,
            // bare grey italics when off. Drawn by mirai_tab_cb from the outline colour.
            if (s == 1) { bg = 0x6A4CF0; fg = 0xF4F0FF; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = col; fg = lv == 2 ? T->on_warning : T->on_caution; opa = LV_OPA_COVER; }
            else { bg = 0x1E2232; fg = 0xC0C0D8; opa = LV_OPA_TRANSP; }
            border = bg;
        } else if (T->variant == VT_VAR_MIRAI) {
            // Guardian lamps: slanted light-blue tabs when lit, yellow or red when they want
            // attention, bare text when off. The slanted shape is drawn by mirai_tab_cb, which
            // takes its fill from the outline colour set below.
            if (s == 1) { bg = 0x6CCBFF; fg = 0x06143A; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = col; fg = lv == 2 ? T->on_warning : T->on_caution; opa = LV_OPA_COVER; }
            else { bg = 0x0C1446; fg = 0xA8C8F0; opa = LV_OPA_TRANSP; }
            border = bg;
        } else if (T->variant == VT_VAR_MISC) {
            // Starlight lamps: gold-outlined keys when lit, a bright yellow face when they want
            // attention, bare text when off.
            if (s == 1) { bg = 0x2E2814; border = 0xE8C860; fg = 0xF6E2A8; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? T->warning : 0xF2DE5A; border = bg; fg = lv == 2 ? T->on_warning : 0x241E04; opa = LV_OPA_COVER; }
            else { fg = 0xD8C490; }
        } else if (T->variant == VT_VAR_KRUGER) {
            // L-22 lamps: round buttons, pale-ringed when lit, a cream face when they want
            // attention, red for a warning, bare text when off.
            if (s == 1) { bg = 0x101A16; border = 0xE6F2EA; fg = 0xF2FFF6; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? T->warning : 0xF2E6A0; border = bg; fg = lv == 2 ? T->on_warning : 0x2A2410; opa = LV_OPA_COVER; }
            else { fg = 0xD6E8DC; }
        } else if (T->variant == VT_VAR_GREYCAT) {
            // UTV status panel: small orange tiles when lit, yellow or red when they want
            // attention, dark grey tiles when off.
            if (s == 1) { bg = 0xF29A3A; border = 0xF7B866; fg = 0x1C0E02; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = col; border = col; fg = lv == 2 ? T->on_warning : T->on_caution; opa = LV_OPA_COVER; }
            else { bg = 0x1A1A17; border = 0x2E2C24; fg = 0xA89E78; opa = LV_OPA_COVER; }
        } else if (T->variant == VT_VAR_GATAC) {
            // Syulen lamps: violet outlined pills when lit, yellow when they want attention,
            // bare text when off.
            if (s == 1) { bg = 0x3A2478; border = 0xB48CFF; fg = 0xE6DAFF; opa = LV_OPA_50; }
            else if (level > 0) { bg = 0x2A2410; border = col; fg = col; opa = LV_OPA_COVER; }
            else { fg = 0xE0D6FA; }
        } else if (T->variant == VT_VAR_AOPOA) {
            // San'tok.yai keys: blue-ringed with blue names when lit, a yellow ring when they want
            // attention, solid red for a warning, bare pale names when off.
            if (s == 1) { bg = 0x16263C; border = 0x4A9AF0; fg = 0x6AB8FF; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? T->warning : 0x3A3208; border = col; fg = lv == 2 ? T->on_warning : col; opa = LV_OPA_COVER; }
            else { fg = 0xE0E8F0; }
        } else if (T->variant == VT_VAR_ESPR) {
            // Stinger lamps: round, a violet disc with a pale ring when lit, a yellow ring when they
            // want attention, a red one for a warning, a faint disc when off.
            if (s == 1) { bg = 0x3A2C6E; border = 0xC9A8FF; fg = 0xF4ECFF; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? 0x3A1014 : 0x2A2408; border = col; fg = lv == 2 ? 0xFF8080 : col; opa = LV_OPA_COVER; }
            else { bg = 0x2A2440; fg = 0xD8D2F0; opa = LV_OPA_60; }
        } else if (T->variant == VT_VAR_CRUS) {
            // Intrepid pillar keys: blue-ringed with blue names when lit, solid yellow or red when
            // they want attention, bare grey names when off.
            if (s == 1) { bg = 0x18202E; border = 0x4A86FF; fg = 0x6AA4FF; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = col; border = col; fg = lv == 2 ? T->on_warning : T->on_caution; opa = LV_OPA_COVER; }
            else { fg = 0xC8CCD4; }
        } else if (T->variant == VT_VAR_GREYS) {
            // Basher keys: green-outlined with green names when lit, a yellow face when they want
            // attention, red for a warning, bare white names when off.
            if (s == 1) { bg = 0x0C1A0A; border = 0x8CF07A; fg = 0x9CF28A; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? T->warning : 0xF2E85A; border = bg; fg = lv == 2 ? T->on_warning : 0x1A1804; opa = LV_OPA_COVER; }
            else { fg = 0xD8DCD0; }
        } else if (T->variant == VT_VAR_DRAKE) {
            // Command Module keys: amber-outlined when lit, a cream face when they want attention, pink
            // for a warning, bare text when off.
            if (s == 1) { bg = 0x1E1A10; border = 0xE8B070; fg = 0xF8E0B4; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = lv == 2 ? 0xF4A0A0 : 0xF8E0B4; border = bg; fg = 0x2A1A0A; opa = LV_OPA_COVER; }
            else { fg = 0xF2DDB8; }
        } else if (T->variant == VT_VAR_CNOU) {
            // Nomad: chunky rounded keys, white with a pale outline when lit, yellow when they
            // want attention, plain text when off.
            if (s == 1) { bg = 0x1E282C; border = 0xC9D6D6; fg = 0xFFFFFF; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = 0x2A2A14; border = col; fg = col; opa = LV_OPA_COVER; }
            else { fg = 0xC7D3D3; }
        } else if (T->variant == VT_VAR_BANU) {
            // Banu: nominal systems lit as solid red blocks; a caution in amber.
            if (s == 1) { bg = 0xC8261F; border = 0xFF5A4A; fg = 0xFFF0E8; opa = LV_OPA_COVER; }
            else if (level > 0) { bg = col; border = col; fg = lv == 2 ? T->on_warning : T->on_caution; opa = LV_OPA_COVER; }
        }
        lv_obj_set_style_bg_color(l, C(bg), 0);
        lv_obj_set_style_bg_opa(l, opa, 0);
        lv_obj_set_style_border_color(l, C(border), 0);
        lv_obj_set_style_border_opa(l, (s == 1 || level != 0) ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
        if ((T->variant == VT_VAR_MIRAI || T->variant == VT_VAR_VANDUUL) && lv_obj_has_flag(l, LV_OBJ_FLAG_USER_1)) {
            // The slanted tab is drawn by mirai_tab_cb from the outline colour and opacity.
            lv_obj_set_style_outline_color(l, C(bg), 0);
            lv_obj_set_style_outline_opa(l, opa, 0);
            lv_obj_set_style_outline_width(l, 0, 0);
            lv_obj_set_style_bg_opa(l, LV_OPA_TRANSP, 0);
            lv_obj_set_style_border_opa(l, LV_OPA_TRANSP, 0);
        }
        lv_obj_t *lab0 = lv_obj_get_child(l, 0);
        if (g_a11y & A11Y_SHAPES) {
            char marked[32];
            a11y_text(lab0, marked, sizeof marked, d->text, level, lv_obj_get_width(l));
            ui_set_text(lab0, marked);
            if (!lv_obj_has_flag(l, LV_OBJ_FLAG_USER_1)) a11y_ring(l, level);
        } else {
            ui_set_text(lab0, d->text);
        }
        ui_set_color(lab0, fg);
        lv_obj_center(lab0);
        return;
    }
    lv_obj_set_style_bg_color(l, C(bg), 0);
    lv_obj_set_style_border_color(l, C(border), 0);
    lv_obj_t *lab = lv_obj_get_child(l, 0);
    char text[32];
    bool mono = (T->flags & VT_FLAG_MONO) != 0;
    if (g_a11y & A11Y_SHAPES) {
        a11y_text(lab, text, sizeof text, d->text, level, lv_obj_get_width(l));
    } else if ((T->flags & VT_FLAG_SHAPES) && level != 0 && lv_obj_get_width(l) >= 100) {
        int lv = level < 0 ? -level : level;
        snprintf(text, sizeof text, "%s %s", lv == 2 ? (mono ? "!!" : LV_SYMBOL_WARNING) : "!", d->text);
    } else {
        snprintf(text, sizeof text, "%s", d->text);
    }
    ui_set_text(lab, text);
    ui_set_color(lab, level < 0 ? (level == -1 ? T->caution : T->warning) : fg);
    a11y_ring(l, level);
    lv_obj_center(lab);
}

// Action buttons.
typedef struct {
    char action[48];
    ui_state_fn state;
    int kind;
    uint32_t pressed_at;
    uint32_t armed_at;
    char text[24];
    uint32_t idle_bg;  // StarTrip: the console colour this button wears when it isn't lit
    bool only_if_fitted;   // hidden while the ship doesn't have it (VTOL, transform)
} btn_t;

static void click_sound_cb(lv_event_t *e) {
    (void)e;
    vmfd_audio_play(VMFD_SND_CLICK);
}

void ui_click_sound(lv_obj_t *obj) {
    lv_obj_add_event_cb(obj, click_sound_cb, LV_EVENT_PRESSED, NULL);
}

static void btn_style_base(lv_obj_t *b) {
    ui_click_sound(b);
    // A tapped button would stay "focused" (drawn as held down) until something else is tapped.
    lv_obj_remove_flag(b, LV_OBJ_FLAG_CLICK_FOCUSABLE);
    if (T->shape != VT_SHAPE_RECT) ui_shape(b, T->shape);
    lv_obj_set_style_radius(b, T->frame == VT_FRAME_ELBOW ? LV_RADIUS_CIRCLE : T->radius / 2, 0);
    lv_obj_set_style_bg_color(b, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(b, (T->flags & VT_FLAG_OUTLINE) ? LV_OPA_TRANSP : LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(b, T->frame == VT_FRAME_ELBOW ? 0 : (T->border ? T->border : 1), 0);
    lv_obj_set_style_border_color(b, C(T->line), 0);
    lv_obj_set_style_shadow_width(b, 0, 0);
    lv_obj_set_style_bg_color(b, C(T->accent2), LV_STATE_PRESSED);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, LV_STATE_PRESSED);
    lv_obj_set_style_pad_all(b, 2, 0);
}

static void action_btn_cb(lv_event_t *e) {
    lv_obj_t *b = lv_event_get_current_target(e);
    btn_t *d = lv_obj_get_user_data(b);
    lv_event_code_t code = lv_event_get_code(e);
    if (!d) return;
    uint32_t now = vmfd_millis();
    if (d->kind == BTN_HOLD) {
        if (code == LV_EVENT_PRESSED) d->pressed_at = now;
        if (code == LV_EVENT_RELEASED) {
            uint32_t held = now - d->pressed_at;
            vmfd_send_action(d->action, held < 300 ? 0 : (uint16_t)(held > 10000 ? 10000 : held));
        }
        return;
    }
    if (code != LV_EVENT_CLICKED) return;
    if (d->kind == BTN_CONFIRM) {
        if (d->armed_at && now - d->armed_at < 2500) {
            d->armed_at = 0;
            vmfd_send_action(d->action, 0);
        } else {
            d->armed_at = now;
            ui_toast("TAP AGAIN TO CONFIRM", SEV_CAUTION);
        }
        ui_action_btn_update(b);
        return;
    }
    vmfd_send_action(d->action, 0);
}

lv_obj_t *ui_action_btn(lv_obj_t *parent, const char *text, const char *action, ui_state_fn state, int kind) {
    btn_t *d = lv_malloc(sizeof *d);
    memset(d, 0, sizeof *d);
    strncpy(d->action, action, sizeof d->action - 1);
    strncpy(d->text, text, sizeof d->text - 1);
    d->state = state;
    d->kind = kind;
    lv_obj_t *b = lv_button_create(parent);
    lv_obj_set_user_data(b, d);
    lv_obj_add_event_cb(b, free_user_data_cb, LV_EVENT_DELETE, d);
    btn_style_base(b);
    lv_obj_set_size(b, LV_PCT(100), g_compact ? 34 : 46);
    const lv_font_t *bf = g_compact ? F.label : F.body;
    lv_obj_t *l = ui_label(b, bf, T->text, ui_up(text));
    lv_label_set_long_mode(l, LV_LABEL_LONG_DOT);
    lv_obj_set_style_text_align(l, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_set_width(l, LV_PCT(100));
    lv_obj_set_height(l, lv_font_get_line_height(bf));
    lv_obj_center(l);
    if (T->frame == VT_FRAME_ELBOW) {
        // A lozenge in the next console colour down the column, its name centred on it.
        d->idle_bg = trip_color((int)lv_obj_get_index(b) + 1);
        lv_obj_set_style_pad_hor(b, g_compact ? 8 : 12, 0);
    }
    lv_obj_add_event_cb(b, action_btn_cb, LV_EVENT_CLICKED, NULL);
    lv_obj_add_event_cb(b, action_btn_cb, LV_EVENT_PRESSED, NULL);
    lv_obj_add_event_cb(b, action_btn_cb, LV_EVENT_RELEASED, NULL);
    ui_action_btn_update(b);
    return b;
}

void ui_action_btn_only_if_fitted(lv_obj_t *b) {
    btn_t *d = lv_obj_get_user_data(b);
    if (d) { d->only_if_fitted = true; ui_action_btn_update(b); }
}

void ui_action_btn_update(lv_obj_t *b) {
    btn_t *d = lv_obj_get_user_data(b);
    if (!d) return;
    int s = d->state ? d->state() : -1;
    if (d->only_if_fitted) {
        bool hide = s < 0;
        if (hide != lv_obj_has_flag(b, LV_OBJ_FLAG_HIDDEN)) {
            if (hide) lv_obj_add_flag(b, LV_OBJ_FLAG_HIDDEN);
            else lv_obj_remove_flag(b, LV_OBJ_FLAG_HIDDEN);
        }
    }
    bool armed = d->kind == BTN_CONFIRM && d->armed_at && vmfd_millis() - d->armed_at < 2500;
    uint32_t bg = T->panel2, fg = T->text, border = T->line;
    lv_opa_t opa = (T->flags & VT_FLAG_OUTLINE) ? LV_OPA_TRANSP : LV_OPA_COVER;
    if (T->frame == VT_FRAME_GLASS) { bg = T->lamp_off; border = T->accent2; }
    if (T->frame == VT_FRAME_ELBOW) { bg = d->idle_bg ? d->idle_bg : T->accent2; fg = T->on_accent; }
    if (s == -1 && T->frame == VT_FRAME_GLASS && d->state) fg = T->dim;
    if (s == 1) { bg = T->accent; fg = T->on_accent; border = T->accent; opa = LV_OPA_COVER; }
    if (s == 2) { border = T->caution; fg = (T->frame == VT_FRAME_ELBOW) ? T->on_caution : T->caution; if (T->frame == VT_FRAME_ELBOW) bg = T->caution; }
    if (armed) { bg = T->caution; fg = T->on_caution; border = T->caution; opa = LV_OPA_COVER; }
    if (T->frame == VT_FRAME_ELBOW && s != 1 && s != 2 && !armed) fg = 0x000000;
    lv_obj_set_style_bg_color(b, C(bg), 0);
    lv_obj_set_style_bg_opa(b, opa, 0);
    lv_obj_set_style_border_color(b, C(border), 0);
    lv_obj_t *l = lv_obj_get_child(b, 0);
    ui_set_color(l, fg);
}

lv_obj_t *ui_nav_btn(lv_obj_t *parent, const char *text, lv_event_cb_t cb, void *user, bool selected) {
    lv_obj_t *b = lv_button_create(parent);
    btn_style_base(b);
    lv_obj_set_size(b, LV_PCT(100), g_compact ? 30 : 40);
    uint32_t bg = selected ? T->accent : T->panel2, fg = selected ? T->on_accent : T->text;
    if (T->frame == VT_FRAME_GLASS && !selected) { bg = T->lamp_off; lv_obj_set_style_border_color(b, C(T->accent2), 0); }
    if (T->frame == VT_FRAME_ELBOW) {
        static const int cycle[] = {0, 1, 2, 3};
        (void)cycle;
        bg = selected ? T->accent2 : T->panel2;
        fg = selected ? 0x000000 : T->text;
        lv_obj_set_style_radius(b, LV_RADIUS_CIRCLE, 0);
    }
    lv_obj_set_style_bg_color(b, C(bg), 0);
    lv_obj_set_style_bg_opa(b, (selected || !(T->flags & VT_FLAG_OUTLINE)) ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
    if (selected) lv_obj_set_style_border_color(b, C(T->frame == VT_FRAME_ELBOW ? T->accent2 : T->accent), 0);
    lv_obj_t *l = ui_label(b, F.body, fg, ui_up(text));
    lv_obj_center(l);
    lv_obj_add_event_cb(b, cb, LV_EVENT_CLICKED, user);
    return b;
}

// IFCS-style tile: title, ON/OFF/N/A, tap toggles.
typedef struct { uint16_t field; char action[48]; } tile_t;

static void tile_cb(lv_event_t *e) {
    tile_t *d = lv_obj_get_user_data(lv_event_get_current_target(e));
    if (!d) return;
    if (!d->action[0]) ui_toast("Display only", SEV_NONE);
    else if (vmfd_i(d->field, 0) >= 2) vmfd_send_action(d->action, 0);
    else ui_toast("Not fitted", SEV_NONE);
}

lv_obj_t *ui_tile(lv_obj_t *parent, const char *title, const char *action, uint16_t field, int w, int h) {
    tile_t *d = lv_malloc(sizeof *d);
    d->field = field;
    strncpy(d->action, action, sizeof d->action - 1);
    d->action[sizeof d->action - 1] = 0;
    lv_obj_t *b = lv_button_create(parent);
    lv_obj_set_user_data(b, d);
    lv_obj_add_event_cb(b, free_user_data_cb, LV_EVENT_DELETE, d);
    btn_style_base(b);
    lv_obj_set_size(b, w, h);
    lv_obj_set_style_pad_hor(b, g_compact ? 2 : 4, 0);  // the name gets the tile's full width
    lv_obj_set_flex_flow(b, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(b, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(b, F.label, T->dim, ui_up(title));
    ui_label(b, F.body, T->text, "--");
    lv_obj_add_event_cb(b, tile_cb, LV_EVENT_CLICKED, NULL);
    ui_tile_update(b);
    return b;
}

void ui_tile_update(lv_obj_t *b) {
    tile_t *d = lv_obj_get_user_data(b);
    if (!d) return;
    int32_t s = vmfd_i(d->field, 0);
    lv_obj_t *t = lv_obj_get_child(b, 0), *v = lv_obj_get_child(b, 1);
    uint32_t bg = T->panel2, fg = T->text, tfg = T->dim, border = T->line;
    const char *txt = "--";
    if (s == 1) { txt = "N/A"; fg = T->dim; }
    if (s == 2) { txt = "OFF"; }
    if (s == 3) { txt = "ON"; bg = T->accent; fg = T->on_accent; tfg = T->on_accent; border = T->accent; }
    if (T->frame == VT_FRAME_ELBOW && s != 3) { bg = T->panel2; }
    if (T->frame == VT_FRAME_GLASS && s != 3) { bg = T->lamp_off; border = T->accent2; }
    lv_obj_set_style_bg_color(b, C(bg), 0);
    lv_obj_set_style_bg_opa(b, (s == 3 || !(T->flags & VT_FLAG_OUTLINE)) ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
    lv_obj_set_style_border_color(b, C(border), 0);
    ui_set_text(v, txt);
    ui_set_color(v, fg);
    ui_set_color(t, tfg);
}

// ---- State helpers ------------------------------------------------------------------------------

static int deploy_state(uint16_t f) {
    int32_t g;
    if (!vmfd_get_i(f, &g) || g == 0) return -1;
    return g == 3 ? 1 : g == 1 ? 0 : 2;
}
int st_gear(void) { return deploy_state(VF_GEAR); }
int st_vtol(void) { return deploy_state(VF_VTOL); }
int st_xform(void) { return deploy_state(VF_TRANSFORM); }
static int b_state(uint16_t f) { bool v; return vmfd_get_b(f, &v) ? (v ? 1 : 0) : -1; }
int st_lights(void) { return vmfd_b(VF_VEH_PRESENT) ? b_state(VF_LIGHTS) : -1; }
int st_doors(void) { int32_t v; return vmfd_get_i(VF_DOOR_OPEN, &v) && v ? (v == 1 ? 1 : 0) : -1; }
int st_locks(void) { int32_t v; return vmfd_get_i(VF_DOOR_LOCK, &v) && v ? (v == 2 ? 1 : 0) : -1; }
int st_scm(void) {
    int32_t m;
    if (!vmfd_get_i(VF_MASTER_MODE, &m) || m == 0) return -1;
    if (!vmfd_b(VF_MM_SPOOLED)) return 2;
    return m == 2 ? 1 : 0;
}
int st_decoupled(void) { int32_t v = vmfd_i(VF_IFCS_COUPLED, 0); return v == 2 ? 1 : v == 3 ? 0 : -1; }
int st_pwr_all(void) { return b_state(VF_PWR_PLANTS); }
int st_pwr_shields(void) { return b_state(VF_PWR_SHIELD_GEN); }
int st_pwr_engines(void) { return b_state(VF_PWR_ENGINES); }
int st_pwr_weapons(void) { return b_state(VF_PWR_WEAPONS); }
int st_qt(void) {
    int32_t s;
    if (!vmfd_get_i(VF_QT_STATE, &s) || s == 0) return -1;
    return (s == 3 || s == 4) ? 1 : s == 5 ? 2 : 0;
}
int st_gimbal(void) { return vmfd_b(VF_WPN_PRESENT) ? b_state(VF_GIMBALS_LOCKED) : -1; }
int st_stagger(void) { return vmfd_b(VF_WPN_PRESENT) ? b_state(VF_STAGGERED) : -1; }
int st_lag(void) { return vmfd_b(VF_WPN_PRESENT) ? b_state(VF_LAG_PIPS) : -1; }
int st_fade(void) { return vmfd_b(VF_WPN_PRESENT) ? b_state(VF_FADING_PIPS) : -1; }
int st_prec(void) { return vmfd_b(VF_WPN_PRESENT) ? b_state(VF_PRECISION_LINES) : -1; }
static int tri_state(uint16_t f) { int32_t v = vmfd_i(f, 0); return v == 3 ? 1 : v == 2 ? 0 : -1; }
int st_coupled(void) { return tri_state(VF_IFCS_COUPLED); }
int st_esp(void) { return tri_state(VF_IFCS_ESP); }
int st_gsafe(void) { return tri_state(VF_IFCS_GSAFE); }
int st_nv(void) { return vmfd_b(VF_VEH_PRESENT) ? b_state(VF_LIGHT_AMP) : -1; }

// ---- Feedback -----------------------------------------------------------------------------------

static void toast_hide_cb(lv_timer_t *t) {
    (void)t;
    if (s_toast) lv_obj_add_flag(s_toast, LV_OBJ_FLAG_HIDDEN);
    s_toast_timer = NULL;
}

void ui_toast(const char *text, int sev) {
    if (!s_toast) return;
    lv_obj_t *l = lv_obj_get_child(s_toast, 0);
    ui_set_text(l, ui_up(text));
    uint32_t bg = sev == SEV_WARNING ? T->warning : sev == SEV_CAUTION ? T->caution : T->accent;
    uint32_t fg = sev == SEV_WARNING ? T->on_warning : sev == SEV_CAUTION ? T->on_caution : T->on_accent;
    lv_obj_set_style_bg_color(s_toast, C(bg), 0);
    ui_set_color(l, fg);
    lv_obj_remove_flag(s_toast, LV_OBJ_FLAG_HIDDEN);
    if (s_toast_timer) lv_timer_delete(s_toast_timer);
    s_toast_timer = lv_timer_create(toast_hide_cb, 1600, NULL);
    lv_timer_set_repeat_count(s_toast_timer, 1);
}

void vmfd_ui_on_action_result(uint8_t req, uint8_t status) {
    (void)req;
    const char *msg = NULL;
    int sev = SEV_CAUTION;
    switch (status) {
        case 1: return;  // OK: the state change is the feedback
        case 2: msg = "Not available"; break;
        case 3: msg = "Not available in this seat"; break;
        case 4: msg = "Too fast - try again"; break;
        case 5: msg = "Action failed"; sev = SEV_WARNING; break;
        case 6: msg = "Can't hold this action"; break;
        case 7: msg = "Blocked by the game right now"; break;
        case 100: msg = "Game not connected"; sev = SEV_WARNING; break;
        case 101: msg = "Turn on Game Telemetry Actions"; sev = SEV_WARNING; break;
        case 102: msg = "Action not allowed by the game"; break;
        default: msg = "Action failed"; break;
    }
    ui_toast(msg, sev);
}

void vmfd_ui_on_event(uint8_t ev) {
    if (ev == 2) s_dead = true;           // ACTOR_DEAD
    if (ev == 1 || ev == 5) s_dead = false; // spawn, respawn
}

void vmfd_ui_set_dead(bool dead) { s_dead = dead; }
// The death recap: "seconds before|hull %|shield %|speed|altitude|health %|g" rows from the bridge.
static void death_recap(void) {
    if (!s_dead_cause) return;
    const char *cause = vmfd_get_s(VF_DEATH_CAUSE), *where = vmfd_get_s(VF_DEATH_WHERE);
    bool any = cause && *cause;
    ui_set_text(s_dead_cause, any ? cause : "Cause unknown");
    ui_set_text(s_dead_where, where && *where ? where : "");
    if (where && *where) lv_obj_remove_flag(s_dead_where, LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(s_dead_where, LV_OBJ_FLAG_HIDDEN);
    for (int i = 0; i < 4; i++) {
        if (!s_dead_rows[i]) continue;
        // On a small screen the two rows shown are 5 s before and the moment itself.
        int src = s_dead_rows[3] ? i : (i == 0 ? 1 : 3);
        const char *r = vmfd_get_s((uint16_t)(VF_RECAP0 + src));
        int v[7];
        float g = -1;
        char line[96] = "";
        if (r && sscanf(r, "%d|%d|%d|%d|%d|%d|%f", &v[0], &v[1], &v[2], &v[3], &v[4], &v[5], &g) == 7) {
            char *p = line, *end = line + sizeof line;
            if (g_compact) p += snprintf(p, end - p, v[0] ? "-%ds" : "END", v[0]);
            else p += snprintf(p, end - p, v[0] ? "%2ds BEFORE" : "AT DEATH ", v[0]);
            if (v[1] >= 0) p += snprintf(p, end - p, " HULL %d%%", v[1]);
            if (v[2] >= 0 && !g_compact) p += snprintf(p, end - p, "  SHLD %d%%", v[2]);
            if (v[3] >= 0) p += snprintf(p, end - p, "  %d m/s", v[3]);
            if (v[4] >= 0 && !g_compact) p += snprintf(p, end - p, v[4] >= 10000 ? "  ALT %.0f km" : "  ALT %.0f m", v[4] >= 10000 ? v[4] / 1000.0 : (double)v[4]);
            if (v[5] >= 0 && p < end) snprintf(p, end - p, "  HP %d%%", v[5]);
        }
        ui_set_text(s_dead_rows[i], line);
        if (line[0]) { lv_obj_remove_flag(s_dead_rows[i], LV_OBJ_FLAG_HIDDEN); any = true; }
        else lv_obj_add_flag(s_dead_rows[i], LV_OBJ_FLAG_HIDDEN);
    }
    // Nothing from the bridge (an older one, or the log said nothing yet): KIA alone.
    if (s_dead_card) {
        if (any) lv_obj_remove_flag(s_dead_card, LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(s_dead_card, LV_OBJ_FLAG_HIDDEN);
    }
}

// The arrival title shows for about 4 s when the bridge says you've arrived somewhere new.
static lv_obj_t *s_arrive_disc, *s_arrive_facts, *s_arrive_pic, *s_arrive_time;
static int s_arrive_ds;
static void show_obj(lv_obj_t *o, bool on) { if (on) lv_obj_remove_flag(o, LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(o, LV_OBJ_FLAG_HIDDEN); }
static char s_arrive_body[40], s_arrive_f[160];
static int s_arrive_oy, s_arrive_oh;

// Centres the card in the page area once its content is known.
static void arrive_place(void) {
    lv_obj_update_layout(s_arrive);
    int h = lv_obj_get_height(s_arrive);
    int y = s_arrive_oy + (s_arrive_oh - h) / 2;
    if (!s_arrive_body[0] && !s_arrive_f[0]) y = s_arrive_oy + s_arrive_oh / 7;
    lv_obj_set_y(s_arrive, y < s_arrive_oy ? s_arrive_oy : y);
}

// ---- Crash debrief: the last 20 s before a crash, from the bridge ----------------------------------

static lv_obj_t *s_dbf, *s_dbf_at, *s_dbf_graph, *s_dbf_c1, *s_dbf_c2, *s_dbf_row;
static int32_t s_dbf_prev = -1;
static bool s_dbf_open;

static int hexv(char c) { return c >= '0' && c <= '9' ? c - '0' : c >= 'A' && c <= 'F' ? c - 'A' + 10 : c >= 'a' && c <= 'f' ? c - 'a' + 10 : 0; }

static void dbf_graph_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    const char *al = vmfd_get_s(VF_DBF_ALT);
    if (!al || strlen(al) < 8 || w < 40 || h < 20) return;
    int n = (int)strlen(al) / 2;
    if (n > 30) n = 30;
    int safe = vmfd_i(VF_DBF_SAFE, 255);
    // The ground, then the path down to it.
    lv_draw_rect_dsc_t g;
    lv_draw_rect_dsc_init(&g);
    g.bg_color = C(T->panel2);
    g.bg_opa = LV_OPA_COVER;
    lv_area_t ga = {a.x1, a.y2 - h / 8, a.x2, a.y2};
    lv_draw_rect(layer, &g, &ga);
    int top = a.y1 + 4, bot = a.y2 - h / 8;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.width = 3;
    l.round_start = l.round_end = 1;
    for (int i = 0; i + 1 < n; i++) {
        int v0 = hexv(al[i * 2]) * 16 + hexv(al[i * 2 + 1]), v1 = hexv(al[i * 2 + 2]) * 16 + hexv(al[i * 2 + 3]);
        l.p1.x = a.x1 + (w - 1) * i / (n - 1);
        l.p2.x = a.x1 + (w - 1) * (i + 1) / (n - 1);
        l.p1.y = bot - (bot - top) * v0 / 255;
        l.p2.y = bot - (bot - top) * v1 / 255;
        l.color = C(safe != 255 && i >= safe ? T->warning : T->accent);
        lv_draw_line(layer, &l);
    }
    // The last safe pull-up and the impact.
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.radius = LV_RADIUS_CIRCLE;
    int r = g_compact ? 4 : 6;
    if (safe != 255 && safe < n) {
        int v = hexv(al[safe * 2]) * 16 + hexv(al[safe * 2 + 1]);
        int x = a.x1 + (w - 1) * safe / (n - 1), y = bot - (bot - top) * v / 255;
        d.bg_color = C(T->caution);
        lv_area_t c = {x - r, y - r, x + r, y + r};
        lv_draw_rect(layer, &d, &c);
    }
    d.bg_color = C(T->warning);
    lv_area_t c = {a.x2 - r * 2, bot - r, a.x2, bot + r};
    lv_draw_rect(layer, &d, &c);
}

static void dbf_tap_cb(lv_event_t *e) {
    (void)e;
    s_dbf_open = false;
    if (s_dbf) lv_obj_add_flag(s_dbf, LV_OBJ_FLAG_HIDDEN);
}

static void debrief_card(bool live) {
    if (!s_dbf) return;
    int32_t seq = vmfd_i(VF_DBF_SEQ, 0);
    if (s_dbf_prev >= 0 && seq != s_dbf_prev && live && seq) {
        s_dbf_open = true;
        lv_obj_invalidate(s_dbf_graph);
    }
    s_dbf_prev = seq;
    if (!s_dbf_open) { lv_obj_add_flag(s_dbf, LV_OBJ_FLAG_HIDDEN); return; }
    const char *at = vmfd_get_s(VF_DBF_AT), *c1 = vmfd_get_s(VF_DBF_CAUSE), *c2 = vmfd_get_s(VF_DBF_CAUSE2), *row = vmfd_get_s(VF_DBF_SAFE_ROW);
    ui_set_text(s_dbf_at, at ? ui_up(at) : "");
    ui_set_text(s_dbf_c1, c1 ? c1 : "");
    ui_set_text(s_dbf_c2, c2 ? c2 : "");
    char b[96] = "";
    if (row && *row) {
        // "speed|alt|shield|warning"
        char f[4][20] = {{0}};
        const char *p = row;
        for (int i = 0; i < 4; i++) {
            const char *q = strchr(p, '|');
            size_t k = q ? (size_t)(q - p) : strlen(p);
            if (k > 19) k = 19;
            memcpy(f[i], p, k);
            if (!q) break;
            p = q + 1;
        }
        for (char *c = f[3]; *c; c++) if (*c >= 'A' && *c <= 'Z') *c = (char)(*c + 32);
        if (g_compact) snprintf(b, sizeof b, "Safe until: %s, %s", f[0], f[1]);
        else snprintf(b, sizeof b, "Last safe pull-up: %s at %s, before the %s warning", f[0], f[1], f[3]);
    } else {
        snprintf(b, sizeof b, "There was no safe moment to pull up in the last 20 s");
    }
    ui_set_text(s_dbf_row, b);
    lv_obj_remove_flag(s_dbf, LV_OBJ_FLAG_HIDDEN);
}

// ---- The play session that just ended: a card until tapped -----------------------------------------
static lv_obj_t *s_ses;
static int32_t s_ses_prev = -1;
static void ses_tap_cb(lv_event_t *e) {
    (void)e;
    if (s_ses) { lv_obj_delete_async(s_ses); s_ses = NULL; }
}
static void session_card(void) {
    if (g_layout != VMFD_LAYOUT_MFD) return;
    int32_t seq = vmfd_i(VF_SESSION_SEQ, 0);
    bool fresh = s_ses_prev >= 0 && seq != s_ses_prev && seq > 0;
    s_ses_prev = seq;
    if (!fresh) return;
    // "seconds|aUEC earned|contracts|kills|deaths|crashes|ships"
    const char *v = vmfd_get_s(VF_SESSION_SUMMARY);
    if (!v || !*v) return;
    char f[7][64] = {{0}};
    const char *p = v;
    for (int i = 0; i < 7; i++) {
        const char *q = strchr(p, '|');
        size_t k = q ? (size_t)(q - p) : strlen(p);
        if (k > 63) k = 63;
        memcpy(f[i], p, k);
        if (!q) break;
        p = q + 1;
    }
    if (s_ses) lv_obj_delete(s_ses);
    s_ses = ui_box(lv_layer_top());
    lv_obj_set_size(s_ses, g_w, g_h);
    lv_obj_set_style_bg_color(s_ses, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_ses, LV_OPA_90, 0);
    lv_obj_add_flag(s_ses, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(s_ses, ses_tap_cb, LV_EVENT_CLICKED, NULL);
    lv_obj_set_flex_flow(s_ses, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(s_ses, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_row(s_ses, g_compact ? 4 : 10, 0);
    ui_label(s_ses, F.label, T->dim, ui_up("Session over"));
    char b[160], dur[32], money[32];
    ui_fmt_duration(dur, sizeof dur, (float)atol(f[0]));
    long long earned = atoll(f[1]);
    ui_fmt_thousands(money, sizeof money, earned < 0 ? -earned : earned);
    snprintf(b, sizeof b, "%s", dur);
    ui_label(s_ses, F.big, T->text, b);
    snprintf(b, sizeof b, "%s%s aUEC", earned < 0 ? "-" : "+", money);
    ui_label(s_ses, F.value, earned < 0 ? T->caution : T->ok, b);
    {
        static const char *w1[4] = {"contract", "kill", "death", "crash"}, *wn[4] = {"contracts", "kills", "deaths", "crashes"};
        b[0] = 0;
        for (int i = 0; i < 4; i++) {
            size_t l = strlen(b);
            snprintf(b + l, sizeof b - l, "%s%s %s", i ? "  \xC2\xB7  " : "", f[2 + i], atoi(f[2 + i]) == 1 ? w1[i] : wn[i]);
        }
    }
    ui_label(s_ses, F.body, T->text, b);
    if (f[6][0]) {
        lv_obj_t *sh = ui_label(s_ses, F.small, T->dim, f[6]);
        lv_label_set_long_mode(sh, LV_LABEL_LONG_WRAP);
        lv_obj_set_width(sh, g_w * 4 / 5);
        lv_obj_set_style_text_align(sh, LV_TEXT_ALIGN_CENTER, 0);
    }
    ui_label(s_ses, F.small, T->dim, "Tap to close");
}

// ---- An item's card: where to buy it (the companion looked it up in Cornerstone's item finder) ------
static lv_obj_t *s_item, *s_item_pic;
static int32_t s_item_seq = -1;
static uint32_t s_item_until, s_item_pic_gen;

static void item_close_cb(lv_event_t *e) {
    (void)e;
    if (s_item && lv_obj_is_valid(s_item)) lv_obj_delete(s_item);
    s_item = NULL;
    s_item_until = 0;
}

static void item_picture(void) {
    if (!s_item_pic || !lv_obj_is_valid(s_item_pic)) return;
    static lv_image_dsc_t pic;
    vmfd_planet_t pp;
    if (!vmfd_planet(7, &pp) || pp.w == 0 || pp.h == 0) { lv_obj_add_flag(s_item_pic, LV_OBJ_FLAG_HIDDEN); return; }
    if (pp.gen == s_item_pic_gen && lv_image_get_src(s_item_pic) == &pic) return;
    s_item_pic_gen = pp.gen;
    memset(&pic, 0, sizeof pic);
    pic.header.magic = LV_IMAGE_HEADER_MAGIC;
    pic.header.cf = LV_COLOR_FORMAT_RGB565;
    pic.header.w = (uint32_t)pp.w;
    pic.header.h = (uint32_t)pp.h;
    pic.header.stride = (uint32_t)pp.w * 2;
    pic.data = (const uint8_t *)pp.px;
    pic.data_size = (uint32_t)pp.w * pp.h * 2;
    lv_image_cache_drop(&pic);
    lv_image_set_src(s_item_pic, &pic);
    int max_h = g_h / (g_compact ? 4 : 3), max_w = g_w / 2;
    uint32_t sc = (uint32_t)(256L * max_h / pp.h);
    if ((long)pp.w * sc / 256 > max_w) sc = (uint32_t)(256L * max_w / pp.w);
    lv_image_set_scale(s_item_pic, sc);
    lv_obj_set_size(s_item_pic, (int32_t)((long)pp.w * sc / 256), (int32_t)((long)pp.h * sc / 256));
    lv_image_set_inner_align(s_item_pic, LV_IMAGE_ALIGN_CENTER);
    lv_obj_remove_flag(s_item_pic, LV_OBJ_FLAG_HIDDEN);
}

static void item_tick(void) {
    int32_t seq = vmfd_i(VF_ITEM_SEQ, 0);
    uint32_t now = vmfd_millis();
    if (s_item_seq < 0) s_item_seq = seq;   // what was already there at start: no card
    if (seq != s_item_seq && seq != 0 && g_layout == VMFD_LAYOUT_MFD) {
        s_item_seq = seq;
        item_close_cb(NULL);
        const char *nm = vmfd_get_s(VF_ITEM_NAME);
        if (!nm || !*nm) return;
        s_item = ui_box(lv_layer_top());
        int w = g_w * (g_compact ? 9 : 7) / 10;
        lv_obj_set_size(s_item, w, LV_SIZE_CONTENT);
        lv_obj_align(s_item, LV_ALIGN_CENTER, 0, 0);
        lv_obj_set_style_bg_color(s_item, C(T->panel), 0);
        lv_obj_set_style_bg_opa(s_item, LV_OPA_COVER, 0);
        lv_obj_set_style_border_color(s_item, C(T->accent), 0);
        lv_obj_set_style_border_width(s_item, 2, 0);
        lv_obj_set_style_radius(s_item, 6, 0);
        lv_obj_set_style_pad_all(s_item, g_compact ? 6 : 12, 0);
        lv_obj_set_flex_flow(s_item, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_flex_align(s_item, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_row(s_item, g_compact ? 2 : 6, 0);
        lv_obj_add_flag(s_item, LV_OBJ_FLAG_CLICKABLE);
        lv_obj_add_event_cb(s_item, item_close_cb, LV_EVENT_CLICKED, NULL);
        s_item_pic = lv_image_create(s_item);
        lv_obj_remove_flag(s_item_pic, LV_OBJ_FLAG_CLICKABLE);
        lv_obj_add_flag(s_item_pic, LV_OBJ_FLAG_HIDDEN);
        s_item_pic_gen = 0;
        lv_obj_t *t = ui_label(s_item, g_compact ? F.body : F.value, T->text, nm);
        lv_label_set_long_mode(t, LV_LABEL_LONG_WRAP);
        lv_obj_set_width(t, LV_PCT(100));
        lv_obj_set_style_text_align(t, LV_TEXT_ALIGN_CENTER, 0);
        const char *kd = vmfd_get_s(VF_ITEM_KIND);
        if (kd && *kd) ui_label(s_item, F.small, T->dim, ui_up(kd));
        int shown = 0;
        for (int i = 0; i < (g_compact ? 3 : 4); i++) {
            const char *sh = vmfd_get_s(VF_ITEM_SHOP0 + i);
            if (!sh || !*sh) continue;
            const char *bar = strchr(sh, '|');
            char place[64];
            snprintf(place, sizeof place, "%.*s", bar ? (int)(bar - sh) : (int)strlen(sh), sh);
            lv_obj_t *row = ui_row(s_item, 6);
            lv_obj_set_width(row, LV_PCT(100));
            lv_obj_t *pl = ui_label(row, F.small, T->text, place);
            lv_label_set_long_mode(pl, LV_LABEL_LONG_DOT);
            lv_obj_set_flex_grow(pl, 1);
            lv_obj_set_height(pl, lv_font_get_line_height(F.small));
            ui_label(row, F.small, T->accent, bar ? bar + 1 : "");
            shown++;
        }
        int more = vmfd_i(VF_ITEM_MORE, 0);
        char b[48];
        if (!shown) ui_label(s_item, F.small, T->caution, "Nothing on record");
        else if (more > 0) { snprintf(b, sizeof b, "and %d more shops", more); ui_label(s_item, F.small, T->dim, b); }
        const char *src = vmfd_get_s(VF_ITEM_SOURCE);
        ui_label(s_item, &lv_font_montserrat_12, T->dim, src && *src ? src : "Cornerstone Universal Item Finder");
        s_item_until = now + 30000;
    }
    if (!s_item) return;
    if (!lv_obj_is_valid(s_item)) { s_item = NULL; return; }
    item_picture();
    if ((int32_t)(now - s_item_until) >= 0) item_close_cb(NULL);
}

// ---- "Started a refinery job?" (the bridge saw your aUEC fall at a refinery station) ------------
static lv_obj_t *s_rask;
static char s_rask_was[64];
static void rask_cb(lv_event_t *e) {
    vmfd_send_refinery((uint8_t)(intptr_t)lv_event_get_user_data(e));
    if (s_rask) { lv_obj_delete_async(s_rask); s_rask = NULL; }
}
static void refinery_ask(void) {
    if (g_layout != VMFD_LAYOUT_MFD) return;
    const char *a = vmfd_get_s(VF_REF_ASK);
    if (!a || !*a) {
        s_rask_was[0] = 0;
        if (s_rask) { lv_obj_delete(s_rask); s_rask = NULL; }
        return;
    }
    if (!strcmp(a, s_rask_was)) return;
    snprintf(s_rask_was, sizeof s_rask_was, "%s", a);
    char st[64] = "", spent[24] = "";
    const char *bar = strchr(a, '|');
    snprintf(st, sizeof st, "%.*s", bar ? (int)(bar - a) : (int)strlen(a), a);
    if (bar) ui_fmt_thousands(spent, sizeof spent, atol(bar + 1));
    if (s_rask) lv_obj_delete(s_rask);
    s_rask = ui_box(lv_layer_top());
    int w = g_w * (g_compact ? 9 : 7) / 10;
    lv_obj_set_size(s_rask, w, LV_SIZE_CONTENT);
    lv_obj_align(s_rask, LV_ALIGN_CENTER, 0, 0);
    lv_obj_set_style_bg_color(s_rask, C(T->panel), 0);
    lv_obj_set_style_bg_opa(s_rask, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(s_rask, C(T->accent), 0);
    lv_obj_set_style_border_width(s_rask, 2, 0);
    lv_obj_set_style_radius(s_rask, 6, 0);
    lv_obj_set_style_pad_all(s_rask, g_compact ? 6 : 12, 0);
    lv_obj_set_flex_flow(s_rask, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_rask, g_compact ? 4 : 8, 0);
    char b[160];
    snprintf(b, sizeof b, "At %s, %s aUEC spent. Started a refinery job?", st, spent);
    lv_obj_t *q = ui_label(s_rask, F.body, T->text, b);
    lv_label_set_long_mode(q, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(q, LV_PCT(100));
    ui_label(s_rask, F.small, T->dim, "Yes, ready in:");
    lv_obj_t *row = ui_row(s_rask, g_compact ? 4 : 8);
    lv_obj_set_width(row, LV_PCT(100));
    static const char *t[5] = {"1 h", "2 h", "4 h", "8 h", "No"};
    for (int i = 0; i < 5; i++) {
        lv_obj_t *bt = ui_nav_btn(row, t[i], rask_cb, (void *)(intptr_t)(i < 4 ? 11 + i : 10), false);
        lv_obj_set_flex_grow(bt, 1);
        lv_obj_set_height(bt, g_compact ? 30 : 40);
    }
}

// "SERAPHIM STATION" against the place the picture is of: either holding the other, any case.
static bool ci_has(const char *h, const char *n) {
    size_t ln = strlen(n);
    if (!ln) return false;
    for (; *h; h++) {
        size_t i = 0;
        while (i < ln && h[i] && tolower((unsigned char)h[i]) == tolower((unsigned char)n[i])) i++;
        if (i == ln) return true;
    }
    return false;
}
// The arrival card prefers the photo of the place (the one NAV shows under Location), when the
// bridge has one of where you arrived; else the body as the globe draws it.
static void arrive_photo(void) {
    if (!s_arrive_pic) return;
    static lv_image_dsc_t pic;
    vmfd_planet_t pp;
    const char *of = vmfd_get_s(VF_PLACE_PIC_OF);
    bool has = of && *of && s_arrive_t[0] && (ci_has(s_arrive_t, of) || ci_has(of, s_arrive_t)) && vmfd_planet(2, &pp) && pp.w > 0 && pp.h > 0;
    if (has && (pic.data != (const uint8_t *)pp.px || lv_image_get_src(s_arrive_pic) != &pic)) {
        memset(&pic, 0, sizeof pic);
        pic.header.magic = LV_IMAGE_HEADER_MAGIC;
        pic.header.cf = LV_COLOR_FORMAT_RGB565;
        pic.header.w = (uint32_t)pp.w;
        pic.header.h = (uint32_t)pp.h;
        pic.header.stride = (uint32_t)pp.w * 2;
        pic.data = (const uint8_t *)pp.px;
        pic.data_size = (uint32_t)pp.w * pp.h * 2;
        lv_image_cache_drop(&pic);
        lv_image_set_src(s_arrive_pic, &pic);
        // Its height a bit over the globe's, kept in shape, and no wider than the card.
        int want_h = s_arrive_ds * 3 / 2, max_w = lv_obj_get_content_width(s_arrive) - 16;
        uint32_t sc = (uint32_t)(256L * want_h / pp.h);
        if (max_w > 16 && (long)pp.w * sc / 256 > max_w) sc = (uint32_t)(256L * max_w / pp.w);
        if (sc < 16) sc = 16;
        lv_image_set_scale(s_arrive_pic, sc);
        lv_obj_set_size(s_arrive_pic, (int32_t)((long)pp.w * sc / 256), (int32_t)((long)pp.h * sc / 256));
        lv_image_set_inner_align(s_arrive_pic, LV_IMAGE_ALIGN_CENTER);
    }
    bool was = !lv_obj_has_flag(s_arrive_pic, LV_OBJ_FLAG_HIDDEN);
    show_obj(s_arrive_pic, has);
    // Under the photo of a known place on a planet or moon: its local time (where you stand once
    // landed, else the destination's).
    if (s_arrive_time) {
        const char *lt = vmfd_get_s(VF_NAV_LOCAL_TIME);
        if (!lt || !*lt) lt = vmfd_get_s(VF_NAV_DEST_LOCAL);
        bool t = has && lt && *lt && !vmfd_b(VF_NAV_NO_BODY);
        if (t) {
            char b[40];
            snprintf(b, sizeof b, "%s %s", ui_up("Local time"), lt);
            ui_set_text(s_arrive_time, b);
        }
        show_obj(s_arrive_time, t);
    }
    if (has && s_arrive_disc) show_obj(s_arrive_disc, false);
    else if (s_arrive_disc) show_obj(s_arrive_disc, s_arrive_body[0] != 0);
    if (was != has) arrive_place();
}

static void arrival_title(bool live) {
    if (!s_arrive) return;
    int32_t seq = vmfd_i(VF_ARRIVE_SEQ, 0);
    uint32_t now = vmfd_millis();
    if (s_arrive_prev >= 0 && seq != s_arrive_prev && live) {
        const char *t = vmfd_get_s(VF_ARRIVE_TITLE), *sub = vmfd_get_s(VF_ARRIVE_SUB);
        if (t && *t) {
            char up[64];
            size_t n = 0;
            for (; t[n] && n < sizeof up - 1; n++) up[n] = (char)toupper((unsigned char)t[n]);
            up[n] = 0;
            snprintf(s_arrive_t, sizeof s_arrive_t, "%s", up);
            snprintf(s_arrive_s, sizeof s_arrive_s, "%s", sub ? sub : "");
            ui_set_text(s_arrive_title, up);
            lv_obj_set_style_text_font(s_arrive_title, n > 16 ? F.value : F.big, 0);
            ui_set_text(s_arrive_sub, s_arrive_s);
            // The card (Settings: quantum tunnel and arrival cards): the body and what it's like there.
            bool card = g_settings.reserved[2] != 0;
            const char *bd = vmfd_get_s(VF_ARRIVE_BODY), *env = vmfd_get_s(VF_ARRIVE_ENV), *sun = vmfd_get_s(VF_ARRIVE_SUN), *zone = vmfd_get_s(VF_ARRIVE_ZONE);
            snprintf(s_arrive_body, sizeof s_arrive_body, "%s", card && bd ? bd : "");
            s_arrive_f[0] = 0;
            if (card) {
                const char *parts[3] = {env, sun, zone};
                for (int i = 0; i < 3; i++) {
                    if (!parts[i] || !*parts[i]) continue;
                    size_t l = strlen(s_arrive_f);
                    snprintf(s_arrive_f + l, sizeof s_arrive_f - l, "%s%s", l ? (g_compact ? "\n" : "   ") : "", parts[i]);
                }
            }
            if (s_arrive_disc) {
                show_obj(s_arrive_disc, s_arrive_body[0] != 0);
                lv_obj_invalidate(s_arrive_disc);
            }
            if (s_arrive_facts) {
                ui_set_text(s_arrive_facts, s_arrive_f);
                show_obj(s_arrive_facts, s_arrive_f[0] != 0);
            }
            lv_obj_remove_flag(s_arrive, LV_OBJ_FLAG_HIDDEN);
            arrive_photo();
            arrive_place();
            lv_obj_fade_in(s_arrive, 350, 0);
            s_arrive_until = now + (card ? 6000 : 4000);
        }
    }
    s_arrive_prev = seq;
    if (s_arrive_until) arrive_photo();   // the photo can come in while the card is up
    if (s_arrive_until && s_arrive_disc && !lv_obj_has_flag(s_arrive_disc, LV_OBJ_FLAG_HIDDEN)) ui_planet_update(s_arrive_disc);
    if (s_arrive_until && (int32_t)(now - s_arrive_until) >= 0) {
        s_arrive_until = 0;
        lv_obj_add_flag(s_arrive, LV_OBJ_FLAG_HIDDEN);
    } else if (s_arrive_until && (int32_t)(s_arrive_until - now) < 700 && lv_obj_get_style_opa(s_arrive, 0) == LV_OPA_COVER) {
        lv_obj_fade_out(s_arrive, 600, 0);
    } else if (!live && s_arrive_until) {
        s_arrive_until = 0;
        lv_obj_add_flag(s_arrive, LV_OBJ_FLAG_HIDDEN);
    }
}

static void dead_tap_cb(lv_event_t *e) {
    (void)e;
    s_dead = false;
    if (s_dead_tint) lv_obj_add_flag(s_dead_tint, LV_OBJ_FLAG_HIDDEN);
}
vmfd_settings_t *vmfd_core_settings(void) { return &g_settings; }
void vmfd_ui_setting(uint8_t key, uint8_t value) {
    // The theme picked in the app: for ships and on foot alike (AUTO keeps the on-foot theme).
    if (key == 2 && value <= VMFD_THEME_COUNT) {
        if (g_settings.theme != value || (value > 0 && g_settings.fallback != value - 1)) {
            g_settings.theme = value;
            if (value > 0) g_settings.fallback = (uint8_t)(value - 1);
            vmfd_board_save_settings(&g_settings);
            if (s_page == PG_SET) ui_rebuild();
        }
        vmfd_send_theme(g_settings.theme);
        return;
    }
    // Cockpit sounds from the app: 3 = pack (0 the theme's own, else pack + 1), 4 = preview
    // (pack * 4 + which), 5 = the pack's own alarm on or off.
    if (key == 3) { vmfd_audio_set_pack(value == 0 ? -1 : value - 1); return; }
    if (key == 4) { vmfd_audio_preview(value / 4, value % 4); return; }
    if (key == 5) { vmfd_audio_set_pack_alarm(value != 0); return; }
    // Accessibility: 6 = the A11Y_* bits, 7 = scanning step in tenths of a second.
    if (key == 6) {
        uint8_t was = g_a11y;
        g_a11y = value;
        if ((was ^ value) & (A11Y_BIG | A11Y_SHAPES)) ui_rebuild_soon();
        if ((was ^ value) & A11Y_SCAN) ui_scan_set((value & A11Y_SCAN) != 0);
        return;
    }
    if (key == 7) { g_scan_ms = (uint16_t)(value < 5 ? 500 : value > 50 ? 5000 : value * 100); return; }
    if (key == 1 && value <= 5 && g_settings.reserved[3] != value) {
        g_settings.reserved[3] = value;
        vmfd_board_save_settings(&g_settings);
        vmfd_send_place(value);
        if (s_page == PG_SET) ui_rebuild();
    }
}
void vmfd_ui_set_effects(int on) { g_settings.effects = (uint8_t)(on ? 1 : 0); }

void ui_save_settings(void) { vmfd_board_save_settings(&g_settings); }

// ---- Chrome (MFD layout) --------------------------------------------------------------------------

// A page change asked for from a tap: done once LVGL has finished with the tap, since the page
// (and maybe the button tapped) is rebuilt.
static void step_page_async(void *p) { vmfd_ui_show_page((int)(intptr_t)p); }
void ui_show_page_later(int page) { lv_async_call(step_page_async, (void *)(intptr_t)page); }

static void nav_cb(lv_event_t *e) {
    ui_show_page_later((int)(intptr_t)lv_event_get_user_data(e));
}

static lv_obj_t *s_root;

static lv_obj_t *s_caps, *s_origin_title, *s_origin_hdg, *s_origin_spd, *s_picker;
static void origin_after_page(void);
// A page with no buttons of its own takes the strip under it where they'd be (until the next page).
static int s_content_h0;
void ui_content_taller(void) {
    if (T->chrome != VT_CHROME_ORIGIN && T->chrome != VT_CHROME_STD) return;
    lv_obj_update_layout(s_actions);
    int more = lv_obj_get_y(s_actions) + lv_obj_get_height(s_actions) - lv_obj_get_y(s_content) - lv_obj_get_height(s_content);
    if (more <= 0 || lv_obj_get_y(s_actions) < lv_obj_get_y(s_content) + lv_obj_get_height(s_content) - 8) return;
    s_content_h0 = lv_obj_get_height(s_content);
    lv_obj_set_height(s_content, s_content_h0 + more);
}
static void fit_hdg_spd(void);

// StarTrip reversed (Settings): the elbow on the right, page rail on the right, the page's buttons
// on the left. Built as usual, then every piece of the frame moves to its mirror position; text
// stays the right way round.
static bool trip_mirrored(void) { return T->frame == VT_FRAME_ELBOW && g_settings.reserved[1] == 1; }
// StarTrip centred: one bar straight across the top, edge to edge, so it joins the side panels'
// bars into one line across the desk, with the page's name in a gap in the middle. The pages hang
// from it as a row of tabs, and the page's buttons sit in a band along the bottom. No name, clock or
// state on the bar: the side panels show those.
static bool trip_centred(void) { return T->frame == VT_FRAME_ELBOW && g_settings.reserved[1] == 2; }
static lv_obj_t *s_trip_band;   // centred: the band behind the page's buttons
static int trip_tab_h(void) { return g_compact ? 26 : 34; }
bool ui_trip_centred(void) { return trip_centred(); }
// The page's buttons stand in a column at the side (not a row, as with Origin-style chrome or
// the centred StarTrip panel).
bool ui_actions_column(void) { return !(T->chrome == VT_CHROME_ORIGIN || T->chrome == VT_CHROME_STD) && !trip_centred(); }
static int trip_band_h(void) { return g_compact ? 32 : 42; }   // slim: the page above keeps its room
static lv_obj_t *s_trip_bar2;   // centred: the top bar's right-hand part
static int trip_side_w(void) { return g_compact ? 14 : 22; }

static void mirror_x(lv_obj_t *o) {
    if (!o) return;
    lv_obj_update_layout(o);
    lv_obj_set_x(o, g_w - lv_obj_get_x(o) - lv_obj_get_width(o));
}

static void mirror_children(lv_obj_t *scr) {
    lv_obj_update_layout(scr);
    for (uint32_t i = 0; i < lv_obj_get_child_count(scr); i++) mirror_x(lv_obj_get_child(scr, (int32_t)i));
}

// StarTrip's page rail: square-cornered blocks in the console colours, the name at the bottom right
// and a small code number at the top left (decoration, as on the consoles it borrows from). The page
// shown is the theme's orange.
static lv_obj_t *trip_rail_block(lv_obj_t *parent, int i, bool selected, int h) {
    lv_obj_t *b = lv_button_create(parent);
    lv_obj_remove_style_all(b);
    lv_obj_set_size(b, LV_PCT(100), h);
    lv_obj_set_style_bg_color(b, C(selected ? T->accent : trip_color(i)), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(b, C(0xFFFFFF), LV_STATE_PRESSED);
    bool m = trip_mirrored();
    if (m) lv_obj_set_style_pad_left(b, g_compact ? 4 : 6, 0);
    else lv_obj_set_style_pad_right(b, g_compact ? 4 : 6, 0);
    lv_obj_set_style_pad_bottom(b, 1, 0);
    lv_obj_t *l = ui_label(b, F.label, 0x000000, ui_up(PAGE_NAMES[i]));
    lv_obj_align(l, m ? LV_ALIGN_BOTTOM_LEFT : LV_ALIGN_BOTTOM_RIGHT, 0, 0);
    if (!g_compact && h >= 30) {  // on a small screen the code would run into the name
        char code[12];
        snprintf(code, sizeof code, "%02d-%04d", i + 1, (i * 7919 + 1031) % 10000);
        lv_obj_t *c = ui_label(b, ui_font_px(12), 0x000000, code);
        lv_obj_align(c, m ? LV_ALIGN_TOP_RIGHT : LV_ALIGN_TOP_LEFT, m ? -(g_compact ? 3 : 5) : (g_compact ? 3 : 5), 1);
    }
    lv_obj_add_event_cb(b, nav_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
    return b;
}

static void picker_open_cb(lv_event_t *e);

// The rail's MENU block: opens the page menu (every page by its full name).
static lv_obj_t *rail_menu_block(lv_obj_t *parent, int h) {
    if (T->frame != VT_FRAME_ELBOW) {
        lv_obj_t *b = ui_nav_btn(parent, "MENU", picker_open_cb, NULL, false);
        if (h > 0) lv_obj_set_height(b, h);
        return b;
    }
    lv_obj_t *b = lv_button_create(parent);
    lv_obj_remove_style_all(b);
    lv_obj_set_size(b, LV_PCT(100), h);
    lv_obj_set_style_bg_color(b, C(0xFFCC99), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(b, C(0xFFFFFF), LV_STATE_PRESSED);
    bool m = trip_mirrored();
    if (m) lv_obj_set_style_pad_left(b, g_compact ? 4 : 6, 0);
    else lv_obj_set_style_pad_right(b, g_compact ? 4 : 6, 0);
    lv_obj_set_style_pad_bottom(b, 1, 0);
    lv_obj_t *l = ui_label(b, F.label, 0x000000, "MENU");
    lv_obj_align(l, m ? LV_ALIGN_BOTTOM_LEFT : LV_ALIGN_BOTTOM_RIGHT, 0, 0);
    lv_obj_add_event_cb(b, picker_open_cb, LV_EVENT_CLICKED, NULL);
    return b;
}

static void build_rail(void) {
    if (!s_rail) return;
    lv_obj_clean(s_rail);
    // The pages share the rail's height; buttons shrink to fit, down to a size a finger can still
    // hit, and the rail scrolls past that (keeping the page shown in view).
    lv_obj_update_layout(s_rail);
    int gap = lv_obj_get_style_pad_row(s_rail, 0);
    // MENU takes PERF's place and PERF moves to the end, below SET: the blocks are sized for the
    // rest, so PERF sits past the bottom and the rail scrolls to it. (-1 is the MENU block.)
    int pages[PG_COUNT], np = page_list(pages);
    int list[PG_COUNT + 1], n = 0;
    bool perf = false;
    for (int k = 0; k < np; k++) {
        if (pages[k] == PG_PERF) { list[n++] = -1; perf = true; }
        else list[n++] = pages[k];
    }
    if (perf) list[n++] = PG_PERF; else list[n++] = -1;
    int shown = perf ? n - 1 : n;
    int h = (lv_obj_get_content_height(s_rail) - gap * (shown - 1)) / shown;
    int min_h = g_compact ? 24 : 22;
    if (h < min_h) h = min_h;
    lv_obj_t *sel = NULL;
    for (int k = 0; k < n; k++) {
        int i = list[k];
        if (T->frame == VT_FRAME_ELBOW && trip_centred()) {
            // A row of tabs: they share the width, down to a size a finger can hit, then scroll.
            int gapc = lv_obj_get_style_pad_column(s_rail, 0);
            int w = (lv_obj_get_content_width(s_rail) - gapc * (shown - 1)) / shown;
            if (w < (g_compact ? 44 : 60)) w = g_compact ? 44 : 60;
            if (i < 0) { lv_obj_set_width(rail_menu_block(s_rail, lv_obj_get_content_height(s_rail)), w); continue; }
            lv_obj_t *b = trip_rail_block(s_rail, i, i == s_page, lv_obj_get_content_height(s_rail));
            lv_obj_set_width(b, w);
            if (i == s_page) sel = b;
            continue;
        }
        if (i < 0) { rail_menu_block(s_rail, T->frame == VT_FRAME_ELBOW ? (h > 44 ? 44 : h) : (h < (g_compact ? 30 : 40) ? h : 0)); continue; }
        if (T->frame == VT_FRAME_ELBOW) {
            lv_obj_t *b = trip_rail_block(s_rail, i, i == s_page, h > 44 ? 44 : h);
            if (i == s_page) sel = b;
            continue;
        }
        lv_obj_t *b = ui_nav_btn(s_rail, PAGE_NAMES[i], nav_cb, (void *)(intptr_t)i, i == s_page);
        if (h < (g_compact ? 30 : 40)) lv_obj_set_height(b, h);
        if (i == s_page) sel = b;
    }
    if (sel) {
        lv_obj_update_layout(s_rail);
        lv_obj_scroll_to_view(sel, LV_ANIM_OFF);
    }
}

static int s_content_w0;  // the content's width beside a column of page buttons (0: no such column)
static int s_content_h0;  // centred StarTrip: the content's height above the band of buttons

// Centred StarTrip: the page's buttons as equal lozenges across the band; a page without buttons
// gets the band's room too.
static void trip_band_after_page(void) {
    int n = (int)lv_obj_get_child_count(s_actions);
    lv_obj_set_height(s_content, s_content_h0 + (n ? 0 : trip_band_h()));
    if (s_trip_band) { if (n) lv_obj_remove_flag(s_trip_band, LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(s_trip_band, LV_OBJ_FLAG_HIDDEN); }
    if (!n) { lv_obj_add_flag(s_actions, LV_OBJ_FLAG_HIDDEN); return; }
    lv_obj_remove_flag(s_actions, LV_OBJ_FLAG_HIDDEN);
    lv_obj_update_layout(s_actions);
    int gap = lv_obj_get_style_pad_column(s_actions, 0);
    int most = g_compact ? 110 : 170;
    int w = (lv_obj_get_content_width(s_actions) - gap * (n - 1)) / n;
    if (w > most) w = most;
    int h = lv_obj_get_content_height(s_actions);
    for (int i = 0; i < n; i++) {
        lv_obj_t *b = lv_obj_get_child(s_actions, i);
        lv_obj_set_size(b, w, h);
        lv_obj_set_style_radius(b, h / 2, 0);
        lv_obj_set_style_text_font(b, g_compact ? F.small : F.label, 0);   // a size down, to fit the slim band
        if (w < (g_compact ? 80 : 120)) lv_obj_set_style_pad_hor(b, g_compact ? 3 : 5, 0);  // seven buttons: room for the names
    }
}
static int s_content_x0;  // and where it starts
static int s_act_x0 = -1, s_act_w0;  // the buttons' column as the layout made it

// StarTrip's side panels on Vitals: the buttons' column slim, so the injury hologram gets the
// width (and is as big as on the centre panel).
static bool slim_buttons(void) { return T->frame == VT_FRAME_ELBOW && !trip_centred() && s_page == PG_SELF && s_content_w0 && s_act_x0 >= 0; }

static void build_page(void) {
    s_trip_panel = 1;  // the first panel takes periwinkle
    lv_obj_clean(s_content);
    lv_obj_clean(s_actions);
    if (s_content_h0) { lv_obj_set_height(s_content, s_content_h0); s_content_h0 = 0; }
    if (s_content_w0) { lv_obj_set_pos(s_content, s_content_x0, lv_obj_get_y(s_content)); lv_obj_set_width(s_content, s_content_w0); lv_obj_remove_flag(s_actions, LV_OBJ_FLAG_HIDDEN); }
    if (s_content_w0 && s_act_x0 >= 0) { lv_obj_set_x(s_actions, s_act_x0); lv_obj_set_width(s_actions, s_act_w0); }
    if (slim_buttons()) {
        int slim = g_compact ? 52 : 74, give = s_act_w0 - slim;
        if (give > 0) {
            lv_obj_set_width(s_actions, slim);
            lv_obj_set_width(s_content, s_content_w0 + give);
            if (trip_mirrored()) lv_obj_set_x(s_content, s_content_x0 - give);
            else lv_obj_set_x(s_actions, s_act_x0 + give);
            lv_obj_update_layout(lv_screen_active());
        }
    }
    pages_build(s_page, s_content, s_actions);
    if (slim_buttons()) {
        // Small pills with the small font to fit the slim column.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_height(b, g_compact ? 24 : 32);
            lv_obj_set_style_pad_hor(b, 2, 0);
            lv_obj_set_style_text_font(b, F.small, 0);
            for (uint32_t k = 0; k < lv_obj_get_child_count(b); k++) {
                lv_obj_t *l = lv_obj_get_child(b, (int32_t)k);
                lv_obj_set_style_text_font(l, F.small, 0);
                if (lv_obj_check_type(l, &lv_label_class)) {
                    lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
                    lv_obj_set_width(l, LV_PCT(100));
                    lv_obj_set_style_text_align(l, LV_TEXT_ALIGN_CENTER, 0);
                }
            }
        }
    }
    ui_portrait_fix(s_content);
    if (s_content_w0 && lv_obj_get_child_count(s_actions) == 0) {
        // A page without buttons of its own (TRADE) gets their column too: built again, wider.
        lv_obj_clean(s_content);
        lv_obj_add_flag(s_actions, LV_OBJ_FLAG_HIDDEN);
        lv_obj_set_width(s_content, s_content_w0 + s_act_w);
        if (trip_mirrored()) lv_obj_set_x(s_content, s_content_x0 - s_act_w);  // the buttons' column is on the left
        lv_obj_update_layout(s_content);
        s_trip_panel = 1;
        pages_build(s_page, s_content, s_actions);
        ui_portrait_fix(s_content);
    }
    if (trip_centred()) trip_band_after_page();
    else if (g_h < 400) squeeze_col(s_actions);  // a page's buttons beside it, on short screens
    ui_set_text(s_top_page, ui_up(PAGE_NAMES[s_page]));
    if (s_trip_title) trip_fit_title(ui_up(ui_page_title(s_page)));
    if (T->chrome == VT_CHROME_ORIGIN || T->chrome == VT_CHROME_STD) origin_after_page();
    // More buttons in the row under the page than it has room for: each gives a little, down to a
    // width its word still fits (past that the row scrolls, as before).
    if (T->chrome == VT_CHROME_ORIGIN || T->chrome == VT_CHROME_STD) {
        lv_obj_update_layout(s_actions);
        int n = (int)lv_obj_get_child_count(s_actions), gap = lv_obj_get_style_pad_column(s_actions, 0), W = lv_obj_get_content_width(s_actions), sum = gap * (n - 1), shown = 0;
        for (int i = 0; i < n; i++) if (!lv_obj_has_flag(lv_obj_get_child(s_actions, i), LV_OBJ_FLAG_HIDDEN)) { sum += lv_obj_get_width(lv_obj_get_child(s_actions, i)); shown++; } else sum -= gap;
        int each = shown ? (W - gap * (shown - 1)) / shown : 0;
        if (sum > W && each >= (g_compact ? 44 : 72))
            for (int i = 0; i < n; i++) lv_obj_set_width(lv_obj_get_child(s_actions, i), each);
    }
    ui_fit_all(s_root);
    fit_hdg_spd();
}

// StarTrip: the orange bar (ship, LIVE, clock), then the page's name in big letters right after it,
// then the lilac end cap, which takes whatever width is left so nothing leaves a gap. The title is
// measured as LVGL lays it out, at the size it's drawn.
static void trip_fit_title(const char *name) {
    int cap_min = g_compact ? 24 : 40, gap = g_compact ? 6 : 10;
    ui_set_text(s_trip_title, name);
    lv_label_set_long_mode(s_trip_title, LV_LABEL_LONG_CLIP);
    lv_obj_set_width(s_trip_title, LV_SIZE_CONTENT);
    lv_obj_update_layout(s_trip_title);
    int tw = lv_obj_get_width(s_trip_title);
    int most = g_w * 45 / 100;
    if (tw > most) { tw = most; lv_obj_set_width(s_trip_title, tw); lv_label_set_long_mode(s_trip_title, LV_LABEL_LONG_DOT); }
    s_title_w = tw;
    if (trip_centred()) {
        // The name in a gap in the middle of the full-width bar.
        int pad = g_compact ? 8 : 14;
        lv_obj_set_x(s_trip_title, (g_w - tw) / 2);
        if (s_trip_cap) { lv_obj_set_x(s_trip_cap, (g_w - tw) / 2 - pad); lv_obj_set_width(s_trip_cap, tw + pad * 2); }
        return;
    }
    int bar_end = g_w - cap_min - gap - tw - gap;
    int tx = bar_end + gap;
    lv_obj_set_x(s_trip_title, tx);
    if (s_trip_bar) { lv_obj_set_x(s_trip_bar, s_rail_w / 2); lv_obj_set_width(s_trip_bar, bar_end - s_rail_w / 2); }
    if (s_trip_row) { lv_obj_set_x(s_trip_row, s_rail_w + 4); lv_obj_set_width(s_trip_row, bar_end - (s_rail_w + 4)); }
    if (s_trip_cap) {
        lv_obj_set_x(s_trip_cap, tx + tw + gap);
        lv_obj_set_width(s_trip_cap, g_w - (tx + tw + gap));
    }
    if (trip_mirrored()) {
        mirror_x(s_trip_title);
        mirror_x(s_trip_bar);
        mirror_x(s_trip_row);
        mirror_x(s_trip_cap);
        lv_obj_set_style_text_align(s_trip_title, LV_TEXT_ALIGN_RIGHT, 0);
    }
}

static void elbow_chrome(lv_obj_t *scr) {
    // Elbow: an accent bar runs down the left and along the top, joined by a curved corner.
    int r = g_compact ? 16 : 26;
    // The side bar only runs down to the page rail: below that the rail's coloured blocks are the bar.
    lv_obj_t *side = ui_box(scr);
    lv_obj_set_pos(side, 0, 0);
    lv_obj_set_size(side, s_rail_w, s_top_h + (g_compact ? 10 : 16) + r);
    lv_obj_set_style_bg_color(side, C(T->accent), 0);
    lv_obj_set_style_bg_opa(side, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(side, r, 0);
    // The top bar starts halfway across the side bar: its rounded left end sits on solid orange and
    // its square part covers the side bar's rounded top-right corner, so the join has no gap.
    // The top bar stops short of the right edge: the page's name stands in the gap in big orange
    // letters, closed by a small rounded cap.
    int cap = g_compact ? 14 : 22;
    lv_obj_t *top = ui_box(scr);
    s_trip_bar = top;
    lv_obj_set_pos(top, s_rail_w / 2, 0);
    lv_obj_set_size(top, g_w - s_rail_w / 2 - s_title_w - cap - 8, s_top_h - 6);
    lv_obj_set_style_bg_color(top, C(T->accent), 0);
    lv_obj_set_style_bg_opa(top, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(top, 0, 0);
    lv_obj_t *endcap = ui_box(scr);
    s_trip_cap = endcap;
    lv_obj_set_pos(endcap, g_w - cap, 0);
    lv_obj_set_size(endcap, cap, s_top_h - 6);
    lv_obj_set_style_bg_color(endcap, C(trip_color(0)), 0);
    lv_obj_set_style_bg_opa(endcap, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(endcap, (s_top_h - 6) / 2, 0);
    s_trip_title = ui_label(scr, ui_font_px(g_compact ? 20 : 32), T->accent, "");
    lv_obj_set_width(s_trip_title, s_title_w);
    lv_obj_set_style_text_align(s_trip_title, LV_TEXT_ALIGN_LEFT, 0);
    lv_label_set_long_mode(s_trip_title, LV_LABEL_LONG_DOT);
    lv_obj_set_pos(s_trip_title, g_w - cap - 4 - s_title_w, (s_top_h - 6 - lv_font_get_line_height(lv_obj_get_style_text_font(s_trip_title, 0))) / 2);
    lv_obj_t *fill = ui_box(scr);
    lv_obj_set_pos(fill, s_rail_w, s_top_h - 6);
    lv_obj_set_size(fill, r, r);
    lv_obj_set_style_bg_color(fill, C(T->accent), 0);
    lv_obj_set_style_bg_opa(fill, LV_OPA_COVER, 0);
    lv_obj_t *inner = ui_box(scr);
    lv_obj_set_pos(inner, s_rail_w, s_top_h - 6);
    lv_obj_set_size(inner, r * 2, r * 2);
    lv_obj_set_style_bg_color(inner, C(T->bg), 0);
    lv_obj_set_style_bg_opa(inner, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(inner, r, 0);
}

// Centred StarTrip: the bar straight across, and the page's name in a gap in its middle.
static void trip_bar_across(lv_obj_t *scr) {
    int bar_h = s_top_h - 6;
    lv_obj_t *bar = ui_box(scr);
    s_trip_bar = bar;
    lv_obj_set_pos(bar, 0, 0);
    lv_obj_set_size(bar, g_w, bar_h);
    lv_obj_set_style_bg_color(bar, C(T->accent), 0);
    lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(bar, 0, 0);
    // The gap: a black block the bar's height, the name on it (placed by trip_fit_title).
    s_trip_cap = ui_box(scr);
    lv_obj_set_pos(s_trip_cap, g_w / 2, 0);
    lv_obj_set_size(s_trip_cap, 10, bar_h);
    lv_obj_set_style_bg_color(s_trip_cap, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_trip_cap, LV_OPA_COVER, 0);
    s_trip_title = ui_label(scr, ui_font_px(g_compact ? 20 : 32), T->accent, "");
    lv_obj_set_style_text_align(s_trip_title, LV_TEXT_ALIGN_CENTER, 0);
    int lh = lv_font_get_line_height(lv_obj_get_style_text_font(s_trip_title, 0));
    lv_obj_set_pos(s_trip_title, g_w / 2, (bar_h - lh) / 2);
}

// (The earlier centred layout's right elbow; kept for reference, not built.)
static void __attribute__((unused)) elbow_chrome_right(lv_obj_t *scr) {
    int r = g_compact ? 16 : 26, side = trip_side_w(), bar_h = s_top_h - 6;
    int bottom = g_h - s_strip_h - 4;
    lv_obj_t *sb = ui_box(scr);
    lv_obj_set_pos(sb, g_w - side, 0);
    lv_obj_set_size(sb, side, bottom);
    lv_obj_set_style_bg_color(sb, C(T->accent), 0);
    lv_obj_set_style_bg_opa(sb, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(sb, side / 2, 0);
    // A lilac block lower down the bar, as the consoles break their side bars up.
    lv_obj_t *blk = ui_box(scr);
    lv_obj_set_pos(blk, g_w - side, bottom * 2 / 3);
    lv_obj_set_size(blk, side, bottom / 6);
    lv_obj_set_style_bg_color(blk, C(trip_color(0)), 0);
    lv_obj_set_style_bg_opa(blk, LV_OPA_COVER, 0);
    s_trip_bar2 = ui_box(scr);
    lv_obj_set_pos(s_trip_bar2, g_w / 2, 0);
    lv_obj_set_size(s_trip_bar2, g_w / 2 - side / 2, bar_h);
    lv_obj_set_style_bg_color(s_trip_bar2, C(T->accent), 0);
    lv_obj_set_style_bg_opa(s_trip_bar2, LV_OPA_COVER, 0);
    // The outer corner rounded, the inner corner curved: a filled square with a page-coloured circle.
    lv_obj_t *corner = ui_box(scr);
    lv_obj_set_pos(corner, g_w - side - r, 0);
    lv_obj_set_size(corner, side + r, bar_h);
    lv_obj_set_style_bg_color(corner, C(T->accent), 0);
    lv_obj_set_style_bg_opa(corner, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(corner, 0, 0);
    lv_obj_t *fill = ui_box(scr);
    lv_obj_set_pos(fill, g_w - side - r, bar_h);
    lv_obj_set_size(fill, r, r);
    lv_obj_set_style_bg_color(fill, C(T->accent), 0);
    lv_obj_set_style_bg_opa(fill, LV_OPA_COVER, 0);
    lv_obj_t *inner = ui_box(scr);
    lv_obj_set_pos(inner, g_w - side - 2 * r, bar_h);
    lv_obj_set_size(inner, r * 2, r * 2);
    lv_obj_set_style_bg_color(inner, C(T->bg), 0);
    lv_obj_set_style_bg_opa(inner, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(inner, r, 0);
}

static void build_mfd(lv_obj_t *scr) {
    s_top_h = g_compact ? 28 : 40;
    s_rail_w = g_compact ? 70 : 100;
    s_act_w = g_compact ? 84 : 120;
    s_strip_h = s_on_foot ? 0 : (g_compact ? 22 : 30);
    bool elbow = T->frame == VT_FRAME_ELBOW;
    s_trip_title = s_trip_bar = s_trip_row = s_trip_cap = s_trip_bar2 = NULL;
    s_title_w = elbow ? (g_compact ? 120 : 230) : 0;
    s_trip_band = NULL;
    bool across = elbow && trip_centred();
    if (across) trip_bar_across(scr);
    else if (elbow) elbow_chrome(scr);

    // Top bar.
    lv_obj_t *top = ui_box(scr);
    if (elbow) s_trip_row = top;
    lv_obj_set_pos(top, elbow ? s_rail_w + 4 : 0, 0);
    lv_obj_set_size(top, elbow ? g_w - s_rail_w - 8 - s_title_w - (g_compact ? 14 : 22) - 8 : g_w, elbow ? s_top_h - 6 : s_top_h);
    lv_obj_set_flex_flow(top, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(top, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_hor(top, UI_PAD * 2, 0);
    lv_obj_set_style_pad_column(top, UI_PAD * 2, 0);
    if (!elbow) {
        lv_obj_set_style_bg_color(top, C(T->panel), 0);
        lv_obj_set_style_bg_opa(top, (T->flags & VT_FLAG_OUTLINE) ? LV_OPA_TRANSP : LV_OPA_COVER, 0);
        lv_obj_set_style_border_side(top, LV_BORDER_SIDE_BOTTOM, 0);
        lv_obj_set_style_border_width(top, T->border ? T->border : 1, 0);
        lv_obj_set_style_border_color(top, C(T->frame == VT_FRAME_STRIPE ? T->accent : T->line), 0);
    }
    uint32_t top_text = elbow ? 0x000000 : T->text;
    uint32_t top_dim = elbow ? 0x000000 : T->dim;
    s_top_badge = ui_chip(top, "----");
    ui_chip_set(s_top_badge, NULL, SEV_OK);
    if (elbow) {
        lv_obj_set_style_bg_color(s_top_badge, C(0x000000), 0);
        lv_obj_set_style_border_width(s_top_badge, 0, 0);
        ui_set_color(lv_obj_get_child(s_top_badge, 0), T->accent);
    }
    if (T->frame == VT_FRAME_STRIPE) stripes(top, g_compact ? 12 : 16);
    s_top_name = ui_label(top, F.body, top_text, "");
    lv_obj_set_flex_grow(s_top_name, 1);
    lv_label_set_long_mode(s_top_name, LV_LABEL_LONG_DOT);
    s_top_page = ui_label(top, F.label, top_dim, "");
    if (elbow) lv_obj_add_flag(s_top_page, LV_OBJ_FLAG_HIDDEN);  // the big title says it
    s_top_link = ui_chip(top, "LINK");
    s_top_clock = ui_label(top, F.body, top_text, "--:--:--");
    {
        // Fixed width (the widest time this font can show), so the digits' different widths don't
        // shift the rest of the bar every second.
        int32_t widest = 0;
        char sample[9] = "--:--:--";
        for (char d = '/'; d <= '9'; d++) {
            if (d != '/') { for (int i = 0; i < 8; i++) if (i != 2 && i != 5) sample[i] = d; }
            lv_point_t sz;
            lv_text_get_size(&sz, sample, F.body, lv_obj_get_style_text_letter_space(s_top_clock, 0), 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
            if (sz.x > widest) widest = sz.x;
        }
        lv_obj_set_width(s_top_clock, widest + 2);
        lv_obj_set_style_text_align(s_top_clock, LV_TEXT_ALIGN_RIGHT, 0);
    }

    if (across) lv_obj_add_flag(top, LV_OBJ_FLAG_HIDDEN);  // the side panels show name, state and clock

    if (across) {
        int bar_h = s_top_h - 6, tab_h = trip_tab_h(), band_h = trip_band_h(), gap = g_compact ? 3 : 4;
        int bottom = g_h - s_strip_h - (s_strip_h ? 2 : 0);
        s_rail = ui_box(scr);
        lv_obj_set_pos(s_rail, 0, bar_h + gap);
        lv_obj_set_size(s_rail, g_w, tab_h);
        lv_obj_set_flex_flow(s_rail, LV_FLEX_FLOW_ROW);
        lv_obj_set_style_pad_column(s_rail, 3, 0);
        lv_obj_add_flag(s_rail, LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_set_scroll_dir(s_rail, LV_DIR_HOR);
        lv_obj_set_scrollbar_mode(s_rail, LV_SCROLLBAR_MODE_OFF);
        int cy = bar_h + gap + tab_h + UI_PAD;
        s_content = ui_box(scr);
        lv_obj_set_pos(s_content, UI_PAD * 2, cy);
        s_content_h0 = bottom - band_h - UI_PAD - cy;
        lv_obj_set_size(s_content, g_w - UI_PAD * 4, s_content_h0);
        s_content_w0 = 0;
        s_content_x0 = UI_PAD * 2;
        // The band: a tan bar (a colour none of the buttons on it use), the page's buttons on it.
        s_trip_band = ui_box(scr);
        lv_obj_set_pos(s_trip_band, 0, bottom - band_h);
        lv_obj_set_size(s_trip_band, g_w, band_h);
        lv_obj_set_style_bg_color(s_trip_band, C(0xFFCC99), 0);
        lv_obj_set_style_bg_opa(s_trip_band, LV_OPA_COVER, 0);
        s_actions = ui_box(scr);
        lv_obj_set_pos(s_actions, 0, bottom - band_h + (g_compact ? 4 : 6));
        lv_obj_set_size(s_actions, g_w, band_h - (g_compact ? 8 : 12));
        lv_obj_set_flex_flow(s_actions, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(s_actions, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(s_actions, g_compact ? 6 : 10, 0);
        lv_obj_set_style_pad_hor(s_actions, g_compact ? 8 : 16, 0);
        lv_obj_remove_flag(s_actions, LV_OBJ_FLAG_SCROLLABLE);
    } else {
    // Page rail.
    s_rail = ui_box(scr);
    // StarTrip: the rail's blocks are the elbow's vertical bar, edge to edge, split by thin black gaps.
    int rail_y = s_top_h + UI_PAD + (elbow ? (g_compact ? 10 : 16) + (g_compact ? 16 : 26) + 3 : 0);
    lv_obj_set_pos(s_rail, elbow ? 0 : UI_PAD, rail_y);
    lv_obj_set_size(s_rail, s_rail_w - (elbow ? 0 : UI_PAD * 2), g_h - s_strip_h - 4 - rail_y);
    lv_obj_set_flex_flow(s_rail, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_rail, elbow ? 3 : (g_compact ? 3 : 4), 0);
    lv_obj_add_flag(s_rail, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scrollbar_mode(s_rail, LV_SCROLLBAR_MODE_OFF);

    // Content.
    int cx = s_rail_w + (elbow ? UI_PAD * 2 : 0);
    // Centred: room on the right for the second elbow's side bar.
    int rside = 0;
    int cw = g_w - s_rail_w - s_act_w - (elbow ? UI_PAD * 2 : 0) - rside;
    s_content = ui_box(scr);
    lv_obj_set_pos(s_content, cx, s_top_h + UI_PAD);
    lv_obj_set_size(s_content, cw, g_h - s_top_h - s_strip_h - UI_PAD * 2);
    s_content_w0 = cw;
    s_content_x0 = cx;

    // Action rail.
    s_actions = ui_box(scr);
    lv_obj_set_pos(s_actions, g_w - s_act_w + UI_PAD - rside, s_top_h + UI_PAD + (rside ? (g_compact ? 10 : 18) : 0));
    lv_obj_set_size(s_actions, s_act_w - UI_PAD * 2, g_h - s_top_h - s_strip_h - UI_PAD * 2 - (rside ? (g_compact ? 10 : 18) : 0));
    lv_obj_set_flex_flow(s_actions, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_actions, g_compact ? 4 : 6, 0);
    lv_obj_add_flag(s_actions, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scrollbar_mode(s_actions, LV_SCROLLBAR_MODE_OFF);
    }

    // Annunciator strip (not on foot: the page gets the room).
    if (!s_on_foot) {
    lv_obj_t *strip = ui_box(scr);
    lv_obj_set_pos(strip, UI_PAD, g_h - s_strip_h);
    lv_obj_set_size(strip, g_w - UI_PAD * 2, s_strip_h - 3);
    lv_obj_set_flex_flow(strip, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(strip, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    static const char *names[10] = {"PWR", "WPN", "THR", "SHLD", "COOL", "QDRV", "RADR", "PROX", "HIT", "MISL"};
    int lw = (g_w - UI_PAD * 2 - 9 * 4) / 10;
    for (int i = 0; i < 10; i++) s_strip_lamps[i] = ui_lamp(strip, names[i], (uint16_t)(VF_ANN_PWR + i), lw, s_strip_h - 5);
    }

    if (trip_mirrored()) {
        mirror_children(scr);
        s_content_x0 = lv_obj_get_x(s_content);
        // The top bar reads from the elbow outwards: the clock by the elbow, the name last.
        if (s_trip_row) lv_obj_set_style_flex_flow(s_trip_row, LV_FLEX_FLOW_ROW_REVERSE, 0);
    }
    lv_obj_update_layout(scr);
    s_act_x0 = lv_obj_get_x(s_actions);
    s_act_w0 = lv_obj_get_width(s_actions);
    build_rail();
    build_page();
}

static void scanlines_draw_cb(lv_event_t *e) {
    // Only the lines crossing the area being redrawn, one thin rectangle each. (A tiled 1x3
    // image did the same picture with a draw call per 3 pixels: most of a Drake panel's time.)
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t clip = layer->_clip_area;
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = lv_color_black();
    d.bg_opa = 70;  // 27% black, every third row
    int y0 = clip.y1 + ((2 - clip.y1 % 3) + 3) % 3;
    for (int y = y0; y <= clip.y2; y += 3) {
        lv_area_t a = {clip.x1, y, clip.x2, y};
        lv_draw_rect(layer, &d, &a);
    }
}

static void scanlines(lv_obj_t *scr) {
    // CRT scanlines: a dark line every 3 px.
    lv_obj_t *o = ui_box(scr);
    lv_obj_set_size(o, g_w, g_h);
    lv_obj_add_flag(o, LV_OBJ_FLAG_IGNORE_LAYOUT | LV_OBJ_FLAG_FLOATING);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_CLICKABLE);
    // Cover the whole screen even when the screen has padding (the side-panel layout).
    lv_obj_set_pos(o, -lv_obj_get_style_pad_left(scr, 0), -lv_obj_get_style_pad_top(scr, 0));
    lv_obj_add_event_cb(o, scanlines_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
}

// ---- Origin chrome ----------------------------------------------------------------------------------
// Slanted annunciator tabs across the top (five left, five right) with heading and speed between,
// the page on the glass, the page's actions as a row of slanted buttons, a chevron footer for paging,
// and a column of capsule toggles where the cockpit's centre console sits.


static void origin_step_cb(lv_event_t *e) {
    int dir = (int)(intptr_t)lv_event_get_user_data(e);
    int list[PG_COUNT], n = page_list(list), at = -1;
    for (int k = 0; k < n; k++)
        if (list[k] == s_page) at = k;
    if (at < 0) at = dir > 0 ? -1 : 0;
    // The page changes once this tap is finished with: rebuilt under the finger, the arrow would
    // never see its release (and stay lit), and LVGL must not lose objects mid-event.
    lv_async_call(step_page_async, (void *)(intptr_t)list[(at + dir + n) % n]);
}

static void picker_pick_cb(lv_event_t *e) {
    int page = (int)(intptr_t)lv_event_get_user_data(e);
    if (s_picker) { lv_obj_delete_async(s_picker); s_picker = NULL; }
    lv_async_call(step_page_async, (void *)(intptr_t)page);
}

// The page bar: the page's name, with the menu mark saying that a tap opens the page menu.
static void page_title_set(void) {
    if (!s_origin_title) return;
    char b[64];
    snprintf(b, sizeof b, LV_SYMBOL_LIST "  %s", ui_up(ui_page_title(s_page)));
    ui_set_text(s_origin_title, b);
}

static void picker_open_cb(lv_event_t *e) {
    (void)e;
    if (s_picker) {
        lv_obj_delete_async(s_picker);
        s_picker = NULL;
        page_title_set();
        return;
    }
    // The bar says what's open: the menu, not the page under it.
    if (s_origin_title) ui_set_text(s_origin_title, LV_SYMBOL_LIST "  MENU");   // the same menu icon as on the pages (tap again to close)
    lv_obj_update_layout(s_content);
    lv_area_t a;
    lv_obj_get_coords(s_content, &a);
    s_picker = ui_box(lv_layer_top());
    lv_obj_add_flag(s_picker, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_pos(s_picker, a.x1, a.y1);
    lv_obj_set_size(s_picker, lv_area_get_width(&a), lv_area_get_height(&a));
    lv_obj_set_style_bg_color(s_picker, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_picker, LV_OPA_90, 0);
    lv_obj_set_style_pad_all(s_picker, UI_PAD * 2, 0);
    lv_obj_set_style_pad_row(s_picker, UI_PAD, 0);
    lv_obj_set_style_pad_column(s_picker, UI_PAD * 2, 0);
    lv_obj_set_flex_flow(s_picker, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_flex_align(s_picker, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_add_flag(s_picker, LV_OBJ_FLAG_SCROLLABLE);
    int bw = (lv_area_get_width(&a) - UI_PAD * 12) / 3, bh = g_compact ? 30 : 40;
    int list[PG_COUNT], n = page_list(list);
    for (int k = 0; k < n; k++) {
        int i = list[k];
        lv_obj_t *b = ui_nav_btn(s_picker, ui_page_title(i), picker_pick_cb, (void *)(intptr_t)i, i == s_page);
        lv_obj_set_size(b, bw, bh);
    }
}

static lv_obj_t *origin_tabs(lv_obj_t *parent, int first, int w, int h) {
    static const char *names[10] = {"PWR", "WPN", "THR", "SHLD", "COOL", "QTM", "RADR", "PROX", "HIT", "MISL"};
    lv_obj_t *row = ui_box(parent);
    lv_obj_set_size(row, w, h);
    lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    int ov = (int)(h * (g_compact ? 0.28f : 0.40f));
    int tw = (w + ov * 4) / 5;  // tabs overlap by their slant, like the cockpit's
    for (int i = 0; i < 5; i++) {
        lv_obj_t *l = ui_lamp(row, names[first + i], (uint16_t)(VF_ANN_PWR + first + i), tw, h);
        ui_shape(l, first ? VT_SHAPE_TAB_R : VT_SHAPE_TAB_L);
        s_strip_lamps[first + i] = l;
    }
    lv_obj_set_style_pad_column(row, -ov, 0);
    return row;
}

// Switches with nothing to do in a ground vehicle or the ATLS: hidden there.
static void ground_hide(lv_obj_t *b, const char *text) {
    static const char *const FLIGHT[] = {"VTOL", "GEAR", "GSAF", "CPLD", "ESP", "MODE"};
    if (!s_ground) return;
    for (unsigned i = 0; i < sizeof FLIGHT / sizeof FLIGHT[0]; i++)
        if (!strcmp(text, FLIGHT[i])) { lv_obj_add_flag(b, LV_OBJ_FLAG_HIDDEN); return; }
}

static lv_obj_t *capsule(lv_obj_t *parent, const char *text, const char *action, ui_state_fn st, int w, int h) {
    lv_obj_t *b = ui_action_btn(parent, text, action, st, BTN_TAP);
    lv_obj_set_size(b, w, h);
    ground_hide(b, text);
    ui_shape(b, VT_SHAPE_CAPSULE);
    return b;
}

static void build_mfd_origin(lv_obj_t *scr) {
    int pad = g_compact ? 5 : 8;
    s_top_h = g_compact ? 30 : 44;
    int foot_h = g_compact ? 30 : 44;
    int act_h = g_compact ? 30 : 40;
    int caps_w = g_compact ? 78 : 116;
    int center_w = g_compact ? 92 : 150;
    s_rail_w = 0;
    s_strip_h = foot_h;
    s_act_w = caps_w;

    if (T->bg2) {
        lv_obj_set_style_bg_grad_color(scr, C(T->bg2), 0);
        lv_obj_set_style_bg_grad_dir(scr, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_color(scr, C(T->bg2), 0);
        lv_obj_set_style_bg_grad_color(scr, C(T->bg), 0);
        lv_obj_set_style_bg_main_stop(scr, 0, 0);
        lv_obj_set_style_bg_grad_stop(scr, 200, 0);
    }

    // Top: tabs | heading and speed | tabs.
    int tabs_w = (g_w - center_w) / 2 - pad;
    int tab_h = s_top_h - (g_compact ? 6 : 10);
    lv_obj_t *lt = origin_tabs(scr, 0, tabs_w, tab_h);
    lv_obj_set_pos(lt, pad, (s_top_h - tab_h) / 2 + 2);
    lv_obj_t *rt = origin_tabs(scr, 5, tabs_w, tab_h);
    lv_obj_set_pos(rt, g_w - pad - tabs_w, (s_top_h - tab_h) / 2 + 2);
    lv_obj_t *mid = ui_row(scr, g_compact ? 8 : 16);
    lv_obj_set_size(mid, center_w, s_top_h);
    lv_obj_set_pos(mid, (g_w - center_w) / 2, 0);
    lv_obj_set_flex_align(mid, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    s_origin_hdg = ui_label(mid, F.body, T->text, "---\xC2\xB0");
    s_origin_spd = ui_label(mid, F.body, T->text, "");

    // Screen outline around the page.
    int body_y = s_top_h + pad / 2;
    int body_h = g_h - body_y - foot_h - pad / 2;
    int body_w = g_w - caps_w - pad * 3;
    lv_obj_t *frame = ui_box(scr);
    lv_obj_set_pos(frame, pad, body_y);
    lv_obj_set_size(frame, body_w, body_h + foot_h);
    lv_obj_set_style_border_width(frame, 1, 0);
    lv_obj_set_style_border_color(frame, C(T->accent2), 0);
    lv_obj_set_style_border_opa(frame, LV_OPA_50, 0);
    ui_shape(frame, UI_SHAPE_SCREEN);

    s_content = ui_box(scr);
    lv_obj_set_pos(s_content, pad * 2, body_y + pad);
    lv_obj_set_size(s_content, body_w - pad * 2, body_h - act_h - pad * 2);

    s_actions = ui_box(scr);
    lv_obj_set_pos(s_actions, pad * 2, body_y + body_h - act_h);
    lv_obj_set_size(s_actions, body_w - pad * 2, act_h - 4);
    lv_obj_set_flex_flow(s_actions, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(s_actions, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(s_actions, g_compact ? 2 : 4, 0);
    lv_obj_add_flag(s_actions, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(s_actions, LV_DIR_HOR);
    lv_obj_set_scrollbar_mode(s_actions, LV_SCROLLBAR_MODE_OFF);

    // Footer: < PAGE TITLE ////  >
    lv_obj_t *foot = ui_row(scr, pad);
    lv_obj_set_size(foot, body_w - pad * 2, foot_h - pad);
    lv_obj_set_pos(foot, pad * 2, g_h - foot_h);
    int chev_w = g_compact ? 54 : 84;
    // The hatched band runs behind the whole title row.
    lv_obj_t *band = ui_box(foot);
    lv_obj_add_flag(band, LV_OBJ_FLAG_IGNORE_LAYOUT);
    lv_obj_set_size(band, body_w - pad * 2 - chev_w, foot_h - pad - 8);
    lv_obj_align(band, LV_ALIGN_LEFT_MID, chev_w / 2, 0);
    lv_obj_set_style_bg_color(band, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(band, LV_OPA_60, 0);
    lv_obj_set_style_bg_grad_color(band, C(T->bg), 0);
    lv_obj_set_style_bg_grad_dir(band, LV_GRAD_DIR_VER, 0);
    lv_obj_set_style_border_width(band, 1, 0);
    lv_obj_set_style_border_color(band, C(T->line), 0);
    lv_obj_set_style_border_side(band, LV_BORDER_SIDE_TOP | LV_BORDER_SIDE_BOTTOM, 0);
    {
        static lv_point_precise_t bp[2];
        int bh = foot_h - pad - 8;
        bp[0].x = 0; bp[0].y = bh; bp[1].x = bh * 0.9f; bp[1].y = 0;
        int bw2 = body_w - pad * 2 - chev_w;
        int lo = g_compact ? bw2 / 7 : bw2 / 5, hi = bw2 - lo;
        int c1 = g_compact ? bw2 * 2 / 9 : bw2 * 2 / 7, c2 = bw2 - c1;
        for (int x = lo; x < hi; x += g_compact ? 7 : 10) {
            if (x > c1 && x < c2) continue;   // keep the title clear
            lv_obj_t *ln = lv_line_create(band);
            lv_line_set_points(ln, bp, 2);
            lv_obj_set_style_line_color(ln, C(T->line), 0);
            lv_obj_set_style_line_opa(ln, LV_OPA_50, 0);
            lv_obj_set_style_line_width(ln, g_compact ? 2 : 4, 0);
            lv_obj_set_pos(ln, x, 0);
        }
    }
    lv_obj_t *prev = ui_nav_btn(foot, LV_SYMBOL_LEFT, origin_step_cb, (void *)(intptr_t)-1, false);
    lv_obj_set_size(prev, chev_w, foot_h - pad - 2);
    ui_shape(prev, VT_SHAPE_TAB_L);
    lv_obj_t *mid2 = lv_button_create(foot);
    lv_obj_remove_style_all(mid2);
    lv_obj_set_height(mid2, LV_PCT(100));
    lv_obj_set_flex_grow(mid2, 1);
    lv_obj_add_event_cb(mid2, picker_open_cb, LV_EVENT_CLICKED, NULL);
    s_origin_title = ui_label(mid2, F.value, T->text, "");
    lv_obj_center(s_origin_title);
    lv_obj_t *next = ui_nav_btn(foot, LV_SYMBOL_RIGHT, origin_step_cb, (void *)(intptr_t)1, false);
    lv_obj_set_size(next, chev_w, foot_h - pad - 2);
    ui_shape(next, VT_SHAPE_TAB_R);

    // Capsule column with the console glow behind it.
    int cx = g_w - caps_w - pad;
    lv_obj_t *glow = ui_box(scr);
    lv_obj_set_pos(glow, cx, s_top_h);
    lv_obj_set_size(glow, caps_w, g_h - s_top_h - pad);
    lv_obj_set_style_bg_color(glow, C(T->accent2), 0);
    lv_obj_set_style_bg_opa(glow, LV_OPA_40, 0);
    lv_obj_set_style_bg_grad_color(glow, C(T->bg), 0);
    lv_obj_set_style_bg_grad_dir(glow, LV_GRAD_DIR_HOR, 0);
    lv_obj_set_style_bg_main_stop(glow, 0, 0);
    lv_obj_set_style_bg_grad_stop(glow, 255, 0);
    lv_obj_set_style_shadow_color(glow, C(T->accent2), 0);
    lv_obj_set_style_shadow_width(glow, g_compact ? 10 : 18, 0);
    lv_obj_set_style_shadow_opa(glow, LV_OPA_30, 0);
    lv_obj_set_style_radius(glow, g_compact ? 12 : 20, 0);
    lv_obj_set_style_border_width(glow, 1, 0);
    lv_obj_set_style_border_color(glow, C(T->accent2), 0);
    lv_obj_set_style_border_opa(glow, LV_OPA_30, 0);

    s_caps = ui_box(scr);
    lv_obj_set_pos(s_caps, cx + (g_compact ? 6 : 10), s_top_h + pad * 2);
    lv_obj_set_size(s_caps, caps_w - (g_compact ? 12 : 20), g_h - s_top_h - pad * 4);
    lv_obj_set_flex_flow(s_caps, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_caps, g_compact ? 4 : 7, 0);
    int cw = caps_w - (g_compact ? 12 : 20), chh = g_compact ? 24 : 32;
    capsule(s_caps, "CPLD", "v_ifcs_vector_decoupling_toggle", st_coupled, cw, chh);
    capsule(s_caps, "ESP", "v_ifcs_toggle_esp", st_esp, cw, chh);
    capsule(s_caps, "LOCK", "v_weapon_gimbals_state_toggle", st_gimbal, cw, chh);
    lv_obj_t *gap = ui_box(s_caps);
    lv_obj_set_size(gap, 1, g_compact ? 6 : 14);
    capsule(s_caps, "VTOL", "v_vtol_toggle", st_vtol, cw, chh);
    capsule(s_caps, "GEAR", "v_toggle_landing_system", st_gear, cw, chh);
    capsule(s_caps, "GSAF", "v_ifcs_toggle_gforce_safety", st_gsafe, cw, chh);
    lv_obj_t *gap2 = ui_box(s_caps);
    lv_obj_set_size(gap2, 1, g_compact ? 6 : 14);
    capsule(s_caps, "LIGHT", "v_lights", st_lights, cw, chh);
    capsule(s_caps, "MODE", "v_master_mode_cycle", st_scm, cw, chh);

    build_page();
}


// ---- Standard chrome (Aegis, Anvil) -------------------------------------------------------------------
// The game's common MFD: boxed annunciator tabs across the top, the page, a row of boxed buttons,
// a < TITLE > footer (hatched band on Aegis, a solid bar on Anvil), and the console toggles in a column.

static lv_obj_t *s_std_band;

void ui_hatch_cb(lv_event_t *e) {
    // Diagonal stripes across the band, the Aegis footer's texture.
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int h = lv_area_get_height(&a);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(T->variant == VT_VAR_CNOU ? 0x55656A : T->accent);
    l.opa = T->variant == VT_VAR_CNOU ? LV_OPA_60 : LV_OPA_20;
    l.width = g_compact ? 2 : 3;
    for (int x = a.x1 - h; x < a.x2; x += g_compact ? 7 : 10) {
        // A 45-degree stripe from (x, y2) up to (x + h, y1), cut to the band.
        int x1 = x, y1 = a.y2, x2 = x + h, y2 = a.y1;
        if (x1 < a.x1) { y1 -= a.x1 - x1; x1 = a.x1; }
        if (x2 > a.x2) { y2 += x2 - a.x2; x2 = a.x2; }
        if (x2 <= x1) continue;
        l.p1.x = x1; l.p1.y = y1;
        l.p2.x = x2; l.p2.y = y2;
        lv_draw_line(layer, &l);
    }
}

static void std_corners_cb(lv_event_t *e) {
    // Corner brackets around the page, as the Anvil screens frame theirs.
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int k = g_compact ? 8 : 14;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(T->variant == VT_VAR_ARGO ? T->warning : T->accent2);
    l.opa = LV_OPA_80;
    l.width = 2;
    int xs[2] = {a.x1, a.x2}, ys[2] = {a.y1, a.y2};
    for (int i = 0; i < 2; i++) for (int j = 0; j < 2; j++) {
        int x = xs[i], y = ys[j], dx = i ? -k : k, dy = j ? -k : k;
        l.p1.x = x; l.p1.y = y; l.p2.x = x + dx; l.p2.y = y;
        lv_draw_line(layer, &l);
        l.p2.x = x; l.p2.y = y + dy;
        lv_draw_line(layer, &l);
    }
}

// Mirai: a slanted tab (a parallelogram leaning right), filled from the object's outline colour.
static void mirai_tab_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_opa_t opa = lv_obj_get_style_outline_opa(o, 0);
    if (opa == LV_OPA_TRANSP) return;
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int k = g_compact ? 3 : lv_area_get_height(&a) / 3;
    lv_draw_triangle_dsc_t t;
    lv_draw_triangle_dsc_init(&t);
    t.bg_color = lv_obj_get_style_outline_color(o, 0);
    t.bg_opa = opa;
    // A solid middle, with a triangle at each end that overlaps it so no seam shows.
    lv_draw_rect_dsc_t r;
    lv_draw_rect_dsc_init(&r);
    r.bg_color = t.bg_color;
    r.bg_opa = opa;
    lv_area_t m = {a.x1 + k, a.y1, a.x2 - k, a.y2};
    lv_draw_rect(layer, &r, &m);
    t.p[0] = (lv_point_precise_t){a.x1 + k + 1, a.y1};
    t.p[1] = (lv_point_precise_t){a.x1 + k + 1, a.y2 + 1};
    t.p[2] = (lv_point_precise_t){a.x1, a.y2 + 1};
    lv_draw_triangle(layer, &t);
    t.p[0] = (lv_point_precise_t){a.x2 - k - 1, a.y1};
    t.p[1] = (lv_point_precise_t){a.x2 + 1, a.y1};
    t.p[2] = (lv_point_precise_t){a.x2 - k - 1, a.y2 + 1};
    lv_draw_triangle(layer, &t);
}

// Mirai: the screen as a wide hexagon pointed at the sides, deep navy inside, its slanted side
// edges glowing magenta and its top and bottom ruled in dim blue.
static void mirai_frame_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int h = lv_area_get_height(&a), k = g_compact ? 10 : 18, ym = a.y1 + h / 2;
    lv_point_precise_t p[6] = {{a.x1 + k, a.y1}, {a.x2 - k, a.y1}, {a.x2, ym}, {a.x2 - k, a.y2}, {a.x1 + k, a.y2}, {a.x1, ym}};
    // Fill: a solid middle and a triangle at each pointed side, overlapping so no seam shows.
    lv_draw_rect_dsc_t r;
    lv_draw_rect_dsc_init(&r);
    r.bg_color = C(0x0A1250);
    r.bg_opa = LV_OPA_COVER;
    lv_area_t m = {a.x1 + k, a.y1, a.x2 - k, a.y2};
    lv_draw_rect(layer, &r, &m);
    lv_draw_triangle_dsc_t t;
    lv_draw_triangle_dsc_init(&t);
    t.bg_color = r.bg_color;
    t.bg_opa = LV_OPA_COVER;
    t.p[0] = (lv_point_precise_t){a.x1 + k + 1, a.y1};
    t.p[1] = (lv_point_precise_t){a.x1, ym};
    t.p[2] = (lv_point_precise_t){a.x1 + k + 1, a.y2};
    lv_draw_triangle(layer, &t);
    t.p[0] = (lv_point_precise_t){a.x2 - k - 1, a.y1};
    t.p[1] = (lv_point_precise_t){a.x2, ym};
    t.p[2] = (lv_point_precise_t){a.x2 - k - 1, a.y2};
    lv_draw_triangle(layer, &t);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    for (int i = 0; i < 6; i++) {
        bool side = i == 1 || i == 2 || i == 4 || i == 5;
        for (int pass = 0; pass < (side ? 2 : 1); pass++) {
            l.color = C(side ? (pass ? 0xFF7AD0 : 0xFF2FA8) : 0x2A3A8A);
            l.width = side ? (pass ? 2 : (g_compact ? 6 : 9)) : 2;
            l.opa = side && !pass ? LV_OPA_30 : LV_OPA_COVER;
            l.p1 = p[i];
            l.p2 = p[(i + 1) % 6];
            lv_draw_line(layer, &l);
        }
    }
}

static lv_obj_t *std_tabs(lv_obj_t *parent, int first, int w, int h) {
    static const char *names[10] = {"PWR", "WPN", "THR", "SHLD", "COOL", "QTM", "RADR", "PROX", "HIT", "MISL"};
    lv_obj_t *row = ui_box(parent);
    lv_obj_set_size(row, w, h);
    lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    int tw = (w - 4 * (g_compact ? 2 : 4)) / 5;
    for (int i = 0; i < 5; i++) {
        lv_obj_t *l = ui_lamp(row, names[first + i], (uint16_t)(VF_ANN_PWR + first + i), tw, h);
        lv_obj_set_style_radius(l, (T->variant == VT_VAR_KRUGER || T->variant == VT_VAR_ESPR) ? LV_RADIUS_CIRCLE : (T->variant == VT_VAR_RSI || T->variant == VT_VAR_RSIZ) ? (g_compact ? 4 : 7) : T->radius, 0);
        if (T->variant == VT_VAR_RSI || T->variant == VT_VAR_RSIZ) lv_obj_set_style_border_width(l, 2, 0);
        if (T->variant == VT_VAR_MIRAI || T->variant == VT_VAR_VANDUUL) {
            lv_obj_add_event_cb(l, mirai_tab_cb, LV_EVENT_DRAW_MAIN, NULL);
            lv_obj_add_flag(l, LV_OBJ_FLAG_USER_1);
            // Smaller names so they stay inside the slanted ends.
            lv_obj_t *ll = lv_obj_get_child(l, 0);
            if (ll) { lv_obj_set_style_text_font(ll, F.small, 0); lv_obj_set_style_text_letter_space(ll, 0, 0); }
            ui_lamp_update(l);
        }
        lv_obj_set_style_border_width(l, (T->variant == VT_VAR_ANVIL || T->variant == VT_VAR_KRUGER) ? 2 : 1, 0);
        s_strip_lamps[first + i] = l;
    }
    return row;
}

// A console toggle: Aegis draws a small square that fills when on above an underlined label;
// Anvil a boxed label that lights.
static lv_obj_t *std_toggle(lv_obj_t *parent, const char *text, const char *action, ui_state_fn st, int w, int h) {
    lv_obj_t *b = ui_action_btn(parent, text, action, st, BTN_TAP);
    lv_obj_set_size(b, w, h);
    ground_hide(b, text);
    if (T->variant == VT_VAR_AEGIS) {
        lv_obj_t *sq = ui_box(b);
        int q = g_compact ? 8 : 11;
        lv_obj_set_size(sq, q, q);
        lv_obj_add_flag(sq, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(sq, LV_ALIGN_LEFT_MID, g_compact ? 4 : 8, 0);
        lv_obj_set_style_border_width(sq, 1, 0);
        lv_obj_set_style_border_color(sq, C(T->accent2), 0);
        lv_obj_t *lab = lv_obj_get_child(b, 0);
        lv_obj_set_width(lab, w - q - (g_compact ? 12 : 20));
        lv_label_set_long_mode(lab, LV_LABEL_LONG_CLIP);
        lv_obj_set_style_text_align(lab, LV_TEXT_ALIGN_RIGHT, 0);
        lv_obj_align(lab, LV_ALIGN_LEFT_MID, q + (g_compact ? 8 : 14), 0);
    } else if (T->variant == VT_VAR_ARGO) {
        // Argo: a white light over a small red caption, as on the M.O.L.E's side pods.
        lv_obj_t *lt = ui_box(b);
        lv_obj_set_size(lt, w / 2, g_compact ? 6 : h / 3);
        lv_obj_add_flag(lt, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(lt, LV_ALIGN_TOP_MID, 0, 0);
        lv_obj_set_style_radius(lt, 2, 0);
        lv_obj_set_style_pad_ver(b, 0, 0);
        lv_obj_t *lab = lv_obj_get_child(b, 0);
        lv_obj_align(lab, LV_ALIGN_BOTTOM_MID, 0, 0);
    } else if (T->variant == VT_VAR_RSI || T->variant == VT_VAR_RSIZ) {
        // RSI: a name in the bezel strip with a short orange bar to its left when on.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 2 : 3, h * 3 / 5);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_LEFT_MID, g_compact ? 4 : 8, 0);
        lv_obj_set_style_pad_left(b, g_compact ? 8 : 14, 0);
    } else if (T->variant == VT_VAR_VANDUUL) {
        // Vanduul: a small lavender-outlined pill tag that fills violet when on.
        lv_obj_set_style_radius(b, LV_RADIUS_CIRCLE, 0);
    } else if (T->variant == VT_VAR_MIRAI) {
        // Mirai: a light-blue tag with a small magenta bar at its right edge.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 2 : 3, h * 3 / 5);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_RIGHT_MID, -(g_compact ? 3 : 6), 0);
        lv_obj_set_style_pad_right(b, g_compact ? 8 : 14, 0);
    } else if (T->variant == VT_VAR_MISC) {
        // MISC: a dark slate key with a teal bar beside the name when on, like the Starlight's
        // HUD tags.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 3 : 5, h * 3 / 5);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_RIGHT_MID, -(g_compact ? 3 : 6), 0);
        lv_obj_set_style_radius(bar, 1, 0);
        lv_obj_set_style_pad_right(b, g_compact ? 8 : 14, 0);
    } else if (T->variant == VT_VAR_TUMBRIL) {
        // Tumbril: a dark key with a small square light at its left that glows cyan when on.
        lv_obj_t *lt = ui_box(b);
        int q = g_compact ? 6 : 9;
        lv_obj_set_size(lt, q, q);
        lv_obj_add_flag(lt, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(lt, LV_ALIGN_LEFT_MID, g_compact ? 4 : 8, 0);
        lv_obj_set_style_radius(lt, 1, 0);
        lv_obj_set_style_pad_left(b, g_compact ? 10 : 18, 0);
    } else if (T->variant == VT_VAR_KRUGER) {
        // Kruger: right-set text with a small bar at its edge, as on the L-22's side pods.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 3 : 4, h / 2);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_RIGHT_MID, -(g_compact ? 3 : 6), 0);
        lv_obj_set_style_radius(bar, 1, 0);
        lv_obj_set_style_pad_right(b, g_compact ? 8 : 14, 0);
    } else if (T->variant == VT_VAR_GREYCAT) {
        // Greycat: a square-cornered utility button that fills tan when on.
        lv_obj_set_style_radius(b, 2, 0);
    } else if (T->variant == VT_VAR_GATAC) {
        // Gatac: a small dark tag with a cyan bar at its edge when on, as on the Syulen's HUD.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 3 : 4, h * 3 / 5);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_RIGHT_MID, -(g_compact ? 3 : 6), 0);
        lv_obj_set_style_radius(bar, 1, 0);
        lv_obj_set_style_pad_right(b, g_compact ? 8 : 14, 0);
    } else if (T->variant == VT_VAR_AOPOA) {
        // Aopoa: a translucent blue tag with a small lime bar, like CPLD / ESP / GSAF.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 3 : 5, h / 2);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_LEFT_MID, g_compact ? 3 : 6, 0);
        lv_obj_set_style_radius(bar, 1, 0);
    } else if (T->variant == VT_VAR_ESPR) {
        // Esperia: a thin outlined pill, like the CPLD / ESP / GSAF tags on the Stinger's yoke.
        lv_obj_set_style_radius(b, LV_RADIUS_CIRCLE, 0);
    } else if (T->variant == VT_VAR_CRUS) {
        // Crusader: a bare name with a small cyan bar beside it, as on the Intrepid's centre holo.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 3 : 4, h * 3 / 5);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, s_crus_side ? LV_ALIGN_LEFT_MID : LV_ALIGN_RIGHT_MID, s_crus_side ? 1 : -1, 0);
        lv_obj_set_style_radius(bar, 1, 0);
    } else if (T->variant == VT_VAR_GREYS) {
        // Grey's Market: a square black key that rings and glows green when on, like the Basher's keypad.
        lv_obj_set_style_radius(b, 3, 0);
    } else if (T->variant == VT_VAR_DRAKE) {
        // Drake: a chunky rounded key that glows orange when on, like the Command Module's side pod.
        lv_obj_set_style_radius(b, g_compact ? 4 : 7, 0);
    } else if (T->variant == VT_VAR_CNOU) {
        // Consolidated Outland: a grey tab, with a short yellow bar at its inner edge when on,
        // like the CPLD / ESP / LOCK tags on the Nomad's canopy.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 3 : 5, h * 3 / 5);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_LEFT_MID, g_compact ? 3 : 6, 0);
        lv_obj_set_style_radius(bar, 1, 0);
        lv_obj_set_style_pad_left(b, g_compact ? 8 : 14, 0);
    } else if (T->variant == VT_VAR_BANU) {
        // Banu: the name, and a short indicator bar beside it.
        lv_obj_t *bar = ui_box(b);
        lv_obj_set_size(bar, g_compact ? 4 : 6, h * 3 / 5);
        lv_obj_add_flag(bar, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(bar, LV_ALIGN_LEFT_MID, g_compact ? 4 : 8, 0);
        lv_obj_set_style_pad_left(b, g_compact ? 10 : 16, 0);
    }
    return b;
}

static void std_toggle_style(lv_obj_t *b) {
    btn_t *d = lv_obj_get_user_data(b);
    if (!d) return;
    int s = d->state ? d->state() : -1;
    lv_obj_t *lab = lv_obj_get_child(b, 0);
    if (T->variant == VT_VAR_AEGIS) {
        lv_obj_set_style_bg_opa(b, LV_OPA_TRANSP, 0);
        lv_obj_set_style_border_side(b, LV_BORDER_SIDE_BOTTOM, 0);
        lv_obj_set_style_border_color(b, C(T->accent2), 0);
        lv_obj_set_style_border_width(b, 1, 0);
        ui_set_color(lab, s == 1 ? T->accent : T->text);
        lv_obj_t *sq = lv_obj_get_child(b, 1);
        if (sq) {
            lv_obj_set_style_bg_color(sq, C(s == 2 ? T->caution : T->accent), 0);
            lv_obj_set_style_bg_opa(sq, s == 1 || s == 2 ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
        }
        lv_obj_align(lab, LV_ALIGN_LEFT_MID, (g_compact ? 8 : 11) + (g_compact ? 8 : 14), 0);
    } else if (T->variant == VT_VAR_ARGO) {
        lv_obj_set_style_bg_opa(b, LV_OPA_TRANSP, 0);
        lv_obj_set_style_border_width(b, 0, 0);
        lv_obj_t *lt = lv_obj_get_child(b, 1);
        bool on = s == 1;
        lv_obj_set_style_bg_color(lt, C(on ? 0xF6F2EA : (s == 2 ? T->caution : 0x2A2A2E)), 0);
        lv_obj_set_style_bg_opa(lt, LV_OPA_COVER, 0);
        lv_obj_set_style_shadow_color(lt, C(0xFFF6E8), 0);
        lv_obj_set_style_shadow_width(lt, on ? 8 : 0, 0);
        lv_obj_set_style_shadow_opa(lt, LV_OPA_40, 0);
        ui_set_color(lab, T->warning);
        lv_obj_align(lab, LV_ALIGN_BOTTOM_MID, 0, 0);
    } else if (T->variant == VT_VAR_RSIZ) {
        lv_obj_set_style_bg_color(b, C(0x1E2838), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_80, 0);
        lv_obj_set_style_border_width(b, 0, 0);
        lv_obj_set_style_radius(b, 2, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? 0xF2B04A : s == 2 ? T->warning : 0x3A4658), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? 0xF0F2FA : 0xA8B4CC);
    } else if (T->variant == VT_VAR_RSI) {
        lv_obj_set_style_bg_opa(b, LV_OPA_TRANSP, 0);
        lv_obj_set_style_border_width(b, 0, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? 0xF29A3A : s == 2 ? T->warning : 0x4A5056), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? 0xF7B060 : 0xE0E4E8);
    } else if (T->variant == VT_VAR_VANDUUL) {
        bool on = s == 1;
        lv_obj_set_style_bg_color(b, C(on ? 0x5A3CE0 : 0x1A1E2C), 0);
        lv_obj_set_style_bg_opa(b, on ? LV_OPA_COVER : LV_OPA_60, 0);
        lv_obj_set_style_border_width(b, g_compact ? 1 : 2, 0);
        lv_obj_set_style_border_color(b, C(s == 2 ? T->warning : 0xB8A8FF), 0);
        lv_obj_set_style_shadow_color(b, C(0x8A6CFF), 0);
        lv_obj_set_style_shadow_width(b, on ? 12 : 0, 0);
        lv_obj_set_style_shadow_opa(b, LV_OPA_50, 0);
        ui_set_color(lab, on ? 0xF4F0FF : 0xC0C0D8);
        lv_obj_center(lab);
    } else if (T->variant == VT_VAR_MIRAI) {
        bool on = s == 1;
        lv_obj_set_style_bg_color(b, C(on ? 0x2E8EE8 : 0x0A1240), 0);
        lv_obj_set_style_bg_opa(b, on ? LV_OPA_COVER : LV_OPA_70, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(on ? 0x6CCBFF : 0x3A5AA8), 0);
        lv_obj_set_style_radius(b, 2, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 2 ? T->warning : 0xFF4FB8), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, on ? 0xF2F8FF : 0x9FC2F0);
    } else if (T->variant == VT_VAR_MISC) {
        lv_obj_set_style_bg_color(b, C(0x2A2E33), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(0x434950), 0);
        lv_obj_set_style_radius(b, 3, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? 0x46D1AE : s == 2 ? T->warning : 0x4A5058), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? 0xF4F0E4 : 0xA8A89E);
    } else if (T->variant == VT_VAR_TUMBRIL) {
        bool on = s == 1;
        lv_obj_set_style_bg_color(b, C(0x1A1D20), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, g_compact ? 2 : 3, 0);
        lv_obj_set_style_border_color(b, C(0x8A6A1E), 0);
        lv_obj_set_style_radius(b, 3, 0);
        lv_obj_t *lt = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(lt, C(on ? 0x6AE4F6 : s == 2 ? T->caution : 0x30363C), 0);
        lv_obj_set_style_bg_opa(lt, LV_OPA_COVER, 0);
        lv_obj_set_style_shadow_color(lt, C(0x6AE4F6), 0);
        lv_obj_set_style_shadow_width(lt, on ? 10 : 0, 0);
        lv_obj_set_style_shadow_opa(lt, LV_OPA_70, 0);
        ui_set_color(lab, on ? 0xF2F2F0 : 0xA8ACB0);
    } else if (T->variant == VT_VAR_KRUGER) {
        lv_obj_set_style_bg_opa(b, LV_OPA_TRANSP, 0);
        lv_obj_set_style_border_width(b, 0, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? 0xF2FFF6 : s == 2 ? T->warning : 0x3A4A44), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? 0xF2FFF6 : 0xA8BCB2);
    } else if (T->variant == VT_VAR_GREYCAT) {
        bool on = s == 1;
        lv_obj_set_style_bg_color(b, C(on ? 0xE8D78E : s == 2 ? T->warning : 0x0C0C0A), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(on ? 0xE8D78E : 0x5A5440), 0);
        ui_set_color(lab, on ? 0x1C1A10 : T->dim);
    } else if (T->variant == VT_VAR_GATAC) {
        lv_obj_set_style_bg_color(b, C(0x1D1A2C), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_80, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(0x34304A), 0);
        lv_obj_set_style_radius(b, 2, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? T->ok : s == 2 ? T->warning : 0x34304A), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? T->ok : 0xB9B2DA);
    } else if (T->variant == VT_VAR_AOPOA) {
        lv_obj_set_style_bg_color(b, C(0x24405E), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, 0, 0);
        lv_obj_set_style_radius(b, 2, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? 0xC8E84A : s == 2 ? T->warning : 0x34506E), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? 0x9AD0FF : 0xA8BCD0);
        lv_obj_set_style_pad_hor(b, 0, 0);
        lv_label_set_long_mode(lab, LV_LABEL_LONG_CLIP);
        lv_obj_set_width(lab, lv_obj_get_width(b) - (g_compact ? 12 : 20));
        lv_obj_set_style_text_align(lab, LV_TEXT_ALIGN_CENTER, 0);
        lv_obj_align(lab, LV_ALIGN_LEFT_MID, g_compact ? 10 : 16, 0);
    } else if (T->variant == VT_VAR_ESPR) {
        bool on = s == 1;
        lv_obj_set_style_bg_color(b, C(on ? 0x3A2C70 : s == 2 ? 0x3A1014 : 0x161A26), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(on ? 0xD8CCFF : s == 2 ? T->warning : 0x5A5E78), 0);
        lv_obj_set_style_shadow_color(b, C(0xA070FF), 0);
        lv_obj_set_style_shadow_width(b, on ? 10 : 0, 0);
        lv_obj_set_style_shadow_opa(b, LV_OPA_50, 0);
        ui_set_color(lab, on ? 0xFFFFFF : s == 2 ? T->warning : 0xB0B4CC);
    } else if (T->variant == VT_VAR_CRUS) {
        lv_obj_set_style_bg_opa(b, LV_OPA_TRANSP, 0);
        lv_obj_set_style_border_width(b, 0, 0);
        lv_obj_set_style_shadow_width(b, 0, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? 0x46D8F0 : s == 2 ? T->warning : 0x3A4048), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? 0x6AA4FF : s == 2 ? T->warning : 0x9AA4B4);
        lv_obj_set_style_text_letter_space(lab, 0, 0);
        lv_label_set_long_mode(lab, LV_LABEL_LONG_CLIP);
        lv_obj_set_style_pad_hor(b, 0, 0);
        bool left = lv_obj_get_x(bar) < lv_obj_get_width(b) / 2;
        lv_obj_set_width(lab, lv_obj_get_width(b) - (g_compact ? 8 : 12));
        lv_obj_set_style_text_align(lab, left ? LV_TEXT_ALIGN_LEFT : LV_TEXT_ALIGN_RIGHT, 0);
        lv_obj_align(lab, left ? LV_ALIGN_LEFT_MID : LV_ALIGN_RIGHT_MID, left ? (g_compact ? 6 : 9) : -(g_compact ? 6 : 9), 0);
    } else if (T->variant == VT_VAR_GREYS) {
        bool on = s == 1;
        lv_obj_set_style_bg_color(b, C(on ? 0x16301A : s == 2 ? 0x3A1410 : 0x0A0C0A), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, on ? 2 : 1, 0);
        lv_obj_set_style_border_color(b, C(on ? 0x8CF07A : s == 2 ? T->warning : 0x262A24), 0);
        lv_obj_set_style_shadow_color(b, C(0x6CE060), 0);
        lv_obj_set_style_shadow_width(b, on ? 12 : 0, 0);
        lv_obj_set_style_shadow_opa(b, LV_OPA_50, 0);
        ui_set_color(lab, on ? 0xB6FFA0 : s == 2 ? T->warning : 0x74C064);
        lv_obj_set_style_text_letter_space(lab, 0, 0);
        lv_label_set_long_mode(lab, LV_LABEL_LONG_CLIP);
        lv_obj_set_style_pad_hor(b, 0, 0);
        lv_obj_center(lab);
    } else if (T->variant == VT_VAR_DRAKE) {
        bool on = s == 1;
        lv_obj_set_style_bg_color(b, C(on ? 0xD9824A : s == 2 ? T->warning : 0x1E1A12), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, on ? 2 : 1, 0);
        lv_obj_set_style_border_color(b, C(on ? 0xFFD0A0 : 0x3A3324), 0);
        lv_obj_set_style_shadow_color(b, C(0xFF9A50), 0);
        lv_obj_set_style_shadow_width(b, on ? 14 : 0, 0);
        lv_obj_set_style_shadow_opa(b, LV_OPA_60, 0);
        ui_set_color(lab, on ? 0x2A1406 : 0xF2DDB8);  // dark on the lit orange key, readable
        lv_obj_set_style_text_letter_space(lab, 0, 0);
        lv_label_set_long_mode(lab, LV_LABEL_LONG_CLIP);
        lv_obj_set_style_pad_hor(b, 0, 0);
        lv_obj_center(lab);
    } else if (T->variant == VT_VAR_CNOU) {
        lv_obj_set_style_bg_color(b, C(0x2B3438), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(s == 1 ? 0x56666B : 0x2B3438), 0);
        lv_obj_set_style_radius(b, 3, 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? T->ok : s == 2 ? T->warning : 0x46545A), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? T->text : T->dim);
    } else if (T->variant == VT_VAR_BANU) {
        lv_obj_set_style_bg_color(b, C(T->panel), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_60, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(T->line), 0);
        lv_obj_t *bar = lv_obj_get_child(b, 1);
        lv_obj_set_style_bg_color(bar, C(s == 1 ? T->ok : s == 2 ? T->caution : T->line), 0);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        ui_set_color(lab, s == 1 ? T->ok : T->accent);
        // Keep the wide name clear of the bar.
        lv_obj_set_style_pad_hor(b, 0, 0);
        lv_label_set_long_mode(lab, LV_LABEL_LONG_CLIP);
        lv_obj_set_width(lab, lv_obj_get_width(b) - (g_compact ? 14 : 22));
        lv_obj_align(lab, LV_ALIGN_LEFT_MID, g_compact ? 12 : 20, 0);
    }
}

// Banu: the screen as an angular wing, its edge lit like the Defender's neon trim: a wide soft
// glow, then a bright line, then a fainter second line inside.
static void std_banu_frame_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    int k = h / 6, kk = w / 14;
    lv_point_precise_t p[6] = {
        {a.x1 + kk, a.y1}, {a.x2 - kk, a.y1}, {a.x2, a.y1 + k}, {a.x2 - kk / 2, a.y2}, {a.x1 + kk / 2, a.y2}, {a.x1, a.y1 + k}};
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    for (int pass = 0; pass < 3; pass++) {
        int in = pass == 2 ? (g_compact ? 4 : 7) : 0;
        l.color = C(pass == 1 ? 0xFF9A7A : T->accent);
        l.width = pass == 0 ? 7 : pass == 1 ? 2 : 1;
        l.opa = pass == 0 ? LV_OPA_20 : pass == 1 ? LV_OPA_COVER : LV_OPA_50;
        for (int i = 0; i < 6; i++) {
            lv_point_precise_t a1 = p[i], b1 = p[(i + 1) % 6];
            if (in) {
                int cx = (a.x1 + a.x2) / 2, cy = (a.y1 + a.y2) / 2;
                a1.x += a1.x < cx ? in : -in; a1.y += a1.y < cy ? in : -in;
                b1.x += b1.x < cx ? in : -in; b1.y += b1.y < cy ? in : -in;
            }
            l.p1 = a1;
            l.p2 = b1;
            lv_draw_line(layer, &l);
        }
    }
}

// Consolidated Outland: the console's lit teal trim, a glowing line along the top of the screen
// that steps down into a notch in the middle, as on the Nomad's dash.
static void std_cnou_trim_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int w = lv_area_get_width(&a), d = g_compact ? 4 : 7, y = a.y1 + 1;
    int n1 = a.x1 + w * 2 / 7, n2 = a.x1 + w * 5 / 7;
    lv_point_precise_t p[6] = {{a.x1 + d, y}, {n1, y}, {n1 + d * 2, y + d}, {n2 - d * 2, y + d}, {n2, y}, {a.x2 - d, y}};
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    for (int pass = 0; pass < 2; pass++) {
        l.color = C(pass ? T->accent2 : T->accent);
        l.width = pass ? 2 : 6;
        l.opa = pass ? LV_OPA_COVER : LV_OPA_20;
        for (int i = 0; i < 5; i++) {
            l.p1 = p[i];
            l.p2 = p[i + 1];
            lv_draw_line(layer, &l);
        }
    }
}

// Gatac: the screen's violet neon tube, with its inner corner cut on a long slant as on the
// Syulen's canopy screens: a wide soft glow, a bright lavender tube and a white core.
static void std_gatac_frame_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    int cut = h / 7, r = g_compact ? 4 : 8;
    lv_point_precise_t p[7] = {
        {a.x1 + r, a.y1}, {a.x2 - w / 22, a.y1}, {a.x2, a.y1 + cut}, {a.x2, a.y2 - r},
        {a.x2 - r, a.y2}, {a.x1 + r, a.y2}, {a.x1, a.y2 - r}};
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    for (int pass = 0; pass < 3; pass++) {
        l.color = C(pass == 0 ? 0x8A5CFF : pass == 1 ? 0xC6A6FF : 0xF6F0FF);
        l.width = pass == 0 ? (g_compact ? 8 : 12) : pass == 1 ? (g_compact ? 3 : 5) : 1;
        l.opa = pass == 0 ? LV_OPA_20 : pass == 1 ? LV_OPA_COVER : LV_OPA_70;
        for (int i = 0; i < 7; i++) {
            l.p1 = p[i];
            l.p2 = i == 6 ? (lv_point_precise_t){a.x1, a.y1 + r} : p[i + 1];
            lv_draw_line(layer, &l);
        }
        l.p1 = (lv_point_precise_t){a.x1, a.y1 + r};
        l.p2 = p[0];
        lv_draw_line(layer, &l);
    }
}

// Tumbril: a chunky mustard housing with its top corners cut, a charcoal screen inside and an
// orange glow along the inside of the top edge, as on the Cyclone's dash.
static void tmbl_frame_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int bz = g_compact ? 6 : 10, k = g_compact ? 18 : 34;
    for (int pass = 0; pass < 2; pass++) {
        int in = pass ? bz : 0, kk = pass ? k - bz / 2 : k;
        lv_color_t c = pass ? C(0x202326) : C(0xB8861E);
        lv_area_t r = {a.x1 + in, a.y1 + in + kk, a.x2 - in, a.y2 - in};
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.bg_color = c;
        d.bg_opa = LV_OPA_COVER;
        d.radius = pass ? 2 : 6;
        lv_draw_rect(layer, &d, &r);
        lv_area_t t = {a.x1 + in + kk, a.y1 + in, a.x2 - in - kk, a.y1 + in + kk + 2};
        d.radius = 0;
        lv_draw_rect(layer, &d, &t);
        lv_draw_triangle_dsc_t tr;
        lv_draw_triangle_dsc_init(&tr);
        tr.bg_color = c;
        tr.bg_opa = LV_OPA_COVER;
        tr.p[0] = (lv_point_precise_t){a.x1 + in + kk + 1, a.y1 + in};
        tr.p[1] = (lv_point_precise_t){a.x1 + in + kk + 1, a.y1 + in + kk + 1};
        tr.p[2] = (lv_point_precise_t){a.x1 + in, a.y1 + in + kk + 1};
        lv_draw_triangle(layer, &tr);
        tr.p[0] = (lv_point_precise_t){a.x2 - in - kk - 1, a.y1 + in};
        tr.p[1] = (lv_point_precise_t){a.x2 - in, a.y1 + in + kk + 1};
        tr.p[2] = (lv_point_precise_t){a.x2 - in - kk - 1, a.y1 + in + kk + 1};
        lv_draw_triangle(layer, &tr);
    }
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    int y = a.y1 + bz + 1, ki = k - bz / 2;
    for (int pass = 0; pass < 2; pass++) {
        l.color = C(pass ? 0xFF9A5A : 0xFF6A2A);
        l.width = pass ? 2 : (g_compact ? 5 : 8);
        l.opa = pass ? LV_OPA_COVER : LV_OPA_30;
        l.p1 = (lv_point_precise_t){a.x1 + bz + ki, y};
        l.p2 = (lv_point_precise_t){a.x2 - bz - ki, y};
        lv_draw_line(layer, &l);
    }
}

static void aopoa_frame_cb(lv_event_t *e) {
    // The San'tok.yai's holo panes: a glowing cyan line along the foot, and a strip of small
    // cyan triangles of varying brightness along the top, densest towards the centre console.
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    static const uint32_t col[3] = {0x1E5A6A, 0x3AB8D0, 0xB8F4FF};
    for (int p = 0; p < 3; p++) {
        l.color = C(col[p]);
        l.width = p == 0 ? (g_compact ? 5 : 8) : p == 1 ? (g_compact ? 2 : 4) : (g_compact ? 1 : 2);
        l.p1 = (lv_point_precise_t){a.x1, a.y2 - 2};
        l.p2 = (lv_point_precise_t){a.x2, a.y2 - 2};
        lv_draw_line(layer, &l);
    }
    int t = g_compact ? 5 : 8, w = lv_area_get_width(&a);
    lv_draw_triangle_dsc_t d;
    lv_draw_triangle_dsc_init(&d);
    d.bg_color = C(0x5AE0F0);
    uint32_t seed = 0xA0B0A1u;
    for (int x = a.x1 + w / 3; x + t < a.x2 - 2; x += t) {
        seed = seed * 1103515245u + 12345u;
        int r = (int)((seed >> 16) % 100);
        int dens = (x - a.x1) * 100 / w;  // more towards the right-hand (console) side
        if (r > dens) continue;
        d.bg_opa = (lv_opa_t)(60 + (seed >> 8) % 170);
        bool up = ((x - a.x1) / t) & 1;
        int y0 = a.y1 + 2;
        if (up) {
            d.p[0] = (lv_point_precise_t){x, y0 + t};
            d.p[1] = (lv_point_precise_t){x + t, y0 + t};
            d.p[2] = (lv_point_precise_t){x + t / 2, y0};
        } else {
            d.p[0] = (lv_point_precise_t){x, y0};
            d.p[1] = (lv_point_precise_t){x + t, y0};
            d.p[2] = (lv_point_precise_t){x + t / 2, y0 + t};
        }
        lv_draw_triangle(layer, &d);
    }
}

static void espr_vein(lv_layer_t *layer, lv_draw_line_dsc_t *l, int x1, int y1, int x2, int y2, uint32_t *seed, int amp) {
    // One jagged vein from (x1, y1) to (x2, y2): steps along the line, each point pushed off it
    // by a small fixed pseudo-random amount, with an occasional short branch.
    int dx = x2 - x1, dy = y2 - y1;
    int len = (int)sqrtf((float)(dx * dx + dy * dy));
    int step = g_compact ? 9 : 14, n = len / step;
    if (n < 2) n = 2;
    float nx = -(float)dy / (float)len, ny = (float)dx / (float)len;
    lv_point_precise_t prev = {x1, y1};
    for (int i = 1; i <= n; i++) {
        *seed = *seed * 1103515245u + 12345u;
        int off = i == n ? 0 : (int)((*seed >> 16) % (unsigned)(2 * amp + 1)) - amp;
        lv_point_precise_t p = {x1 + dx * i / n + (int)(nx * off), y1 + dy * i / n + (int)(ny * off)};
        l->p1 = prev;
        l->p2 = p;
        lv_draw_line(layer, l);
        if (((*seed >> 8) & 7) == 0 && i < n) {
            // A short branch, folding back into a small cell.
            lv_point_precise_t b = {p.x + (int)(nx * amp * 2) + (int)(dx / n / 2), p.y + (int)(ny * amp * 2) + (int)(dy / n / 2)};
            l->p1 = p;
            l->p2 = b;
            lv_draw_line(layer, l);
        }
        prev = p;
    }
}

static void espr_frame_cb(lv_event_t *e) {
    // The Stinger's screens hang in a frame of glowing violet veins: a soft wide glow under a
    // thin bright line, along each edge and curling round the corners.
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int k = g_compact ? 10 : 18, amp = g_compact ? 2 : 4;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    // Solid strokes, widest and darkest first, so overlapping segments leave no beads.
    static const uint32_t col[3] = {0x34265E, 0x7A4ED8, 0xE6D2FF};
    for (int pass = 0; pass < 3; pass++) {
        uint32_t seed = 0x5EED1234u;
        l.color = C(col[pass]);
        l.width = pass == 0 ? (g_compact ? 5 : 9) : pass == 1 ? (g_compact ? 2 : 4) : (g_compact ? 1 : 2);
        l.opa = LV_OPA_COVER;
        int x1 = a.x1 + 1, y1 = a.y1 + 1, x2 = a.x2 - 1, y2 = a.y2 - 1;
        espr_vein(layer, &l, x1 + k, y1, x2 - k, y1, &seed, amp);
        espr_vein(layer, &l, x2, y1 + k, x2, y2 - k, &seed, amp);
        espr_vein(layer, &l, x2 - k, y2, x1 + k, y2, &seed, amp);
        espr_vein(layer, &l, x1, y2 - k, x1, y1 + k, &seed, amp);
        // Corners: a short diagonal and a small loop.
        int cx[4] = {x1, x2, x2, x1}, cy[4] = {y1, y1, y2, y2}, sx[4] = {1, -1, -1, 1}, sy[4] = {1, 1, -1, -1};
        for (int c = 0; c < 4; c++) {
            espr_vein(layer, &l, cx[c] + sx[c] * k, cy[c], cx[c], cy[c] + sy[c] * k, &seed, amp / 2);
            espr_vein(layer, &l, cx[c] + sx[c] * k, cy[c], cx[c] + sx[c] * k * 2, cy[c] + sy[c] * k, &seed, amp / 2);
            espr_vein(layer, &l, cx[c], cy[c] + sy[c] * k, cx[c] + sx[c] * k, cy[c] + sy[c] * k * 2, &seed, amp / 2);
        }
    }
}

static void crus_frame_cb(lv_event_t *e) {
    // The Intrepid's screen: a thin blue line round the glass inside the bezel, and two small
    // cyan lights in the bezel above its right corner.
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int bw = lv_obj_get_style_border_width(o, 0);
    lv_draw_rect_dsc_t r;
    lv_draw_rect_dsc_init(&r);
    r.bg_opa = LV_OPA_TRANSP;
    r.border_color = C(0x4A7AD8);
    r.border_width = 1;
    r.border_opa = LV_OPA_80;
    r.radius = g_compact ? 3 : 5;
    lv_area_t in = {a.x1 + bw + 1, a.y1 + bw + 1, a.x2 - bw - 1, a.y2 - bw - 1};
    lv_draw_rect(layer, &r, &in);
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = C(0xA8F2FF);
    d.bg_opa = LV_OPA_COVER;
    d.radius = LV_RADIUS_CIRCLE;
    d.shadow_color = C(0x46D8F0);
    d.shadow_width = g_compact ? 4 : 8;
    d.shadow_opa = LV_OPA_70;
    int q = g_compact ? 2 : 3, cy = a.y1 + bw / 2;
    for (int k = 0; k < 2; k++) {
        int cx = a.x2 - bw - (g_compact ? 14 : 26) - k * (g_compact ? 9 : 16);
        lv_area_t dot = {cx - q, cy - q, cx + q, cy + q};
        lv_draw_rect(layer, &d, &dot);
    }
}

static void greys_frame_cb(lv_event_t *e) {
    // Three small amber lights set in each side of the Basher's screen housing.
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int bw = lv_obj_get_style_border_width(o, 0);
    int r = g_compact ? 1 : 2, gap = g_compact ? 9 : 16;
    int cy = a.y1 + lv_area_get_height(&a) * 2 / 5;
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = C(0xFFB648);
    d.bg_opa = LV_OPA_COVER;
    d.radius = 1;
    d.shadow_color = C(0xFF9A30);
    d.shadow_width = g_compact ? 4 : 8;
    d.shadow_opa = LV_OPA_70;
    for (int side = 0; side < 2; side++) {
        int cx = side ? a.x2 - bw / 2 : a.x1 + bw / 2;
        for (int k = -1; k <= 1; k++) {
            lv_area_t dot = {cx - r, cy + k * gap - r - 1, cx + r, cy + k * gap + r + 1};
            lv_draw_rect(layer, &d, &dot);
        }
    }
}

static void greys_bar_cb(lv_event_t *e) {
    // Fine vertical striping across the lit footer bar, like the Basher's tube.
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(0x3E8A30);
    l.opa = LV_OPA_30;
    l.width = 1;
    for (int x = a.x1 + 1; x < a.x2; x += 3) {
        l.p1 = (lv_point_precise_t){x, a.y1};
        l.p2 = (lv_point_precise_t){x, a.y2};
        lv_draw_line(layer, &l);
    }
}

static void build_mfd_std(lv_obj_t *scr) {
    bool anvil = T->variant == VT_VAR_ANVIL, argo = T->variant == VT_VAR_ARGO, banu = T->variant == VT_VAR_BANU,
         cnou = T->variant == VT_VAR_CNOU, drake = T->variant == VT_VAR_DRAKE,
         gatac = T->variant == VT_VAR_GATAC, greycat = T->variant == VT_VAR_GREYCAT,
         kruger = T->variant == VT_VAR_KRUGER, misc = T->variant == VT_VAR_MISC,
         mirai = T->variant == VT_VAR_MIRAI, rsi = T->variant == VT_VAR_RSI,
         rsiz = T->variant == VT_VAR_RSIZ, tmbl = T->variant == VT_VAR_TUMBRIL,
         vncl = T->variant == VT_VAR_VANDUUL, greys = T->variant == VT_VAR_GREYS, crus = T->variant == VT_VAR_CRUS, espr = T->variant == VT_VAR_ESPR, aopoa = T->variant == VT_VAR_AOPOA;
    int pad = g_compact ? 5 : 8;
    s_top_h = g_compact ? 28 : 40;
    int foot_h = g_compact ? 28 : 40;
    int act_h = g_compact ? 28 : 38;
    int col_w = g_compact ? 74 : 112;
    int center_w = g_compact ? 92 : 150;
    s_rail_w = 0;
    s_strip_h = foot_h;
    s_act_w = col_w;

    if (T->bg2) {
        lv_obj_set_style_bg_color(scr, C(T->bg2), 0);
        lv_obj_set_style_bg_grad_color(scr, C(T->bg), 0);
        lv_obj_set_style_bg_grad_dir(scr, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_main_stop(scr, 0, 0);
        lv_obj_set_style_bg_grad_stop(scr, 255, 0);
    }

    if (argo || greys) {
        // Argo: heading and range at the left; the lamps in a small 5 x 2 pod at the top right,
        // as on the M.O.L.E's dash. Grey's Market: the same 5 x 2 key pod, in rusty metal, as
        // on the Basher's dash.
        s_top_h = g_compact ? 46 : greys ? 60 : 52;
        int pod_w = g_compact ? 250 : 330, pod_h = s_top_h - 6;
        lv_obj_t *pod = ui_box(scr);
        lv_obj_set_pos(pod, g_w - pad - pod_w, 3);
        lv_obj_set_size(pod, pod_w, pod_h);
        lv_obj_set_style_bg_color(pod, C(greys ? 0x0C0E0B : 0x0E0E10), 0);
        lv_obj_set_style_bg_opa(pod, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(pod, g_compact ? 5 : 8, 0);
        lv_obj_set_style_border_width(pod, greys ? (g_compact ? 2 : 4) : 2, 0);
        lv_obj_set_style_border_color(pod, C(greys ? 0x4A3624 : 0x3A3A3E), 0);
        lv_obj_set_style_pad_all(pod, 3, 0);
        lv_obj_set_flex_flow(pod, LV_FLEX_FLOW_ROW_WRAP);
        lv_obj_set_flex_align(pod, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER);
        static const char *names[10] = {"PWR", "WPN", "THR", "SHLD", "PROX", "QTM", "RADR", "MISL", "COOL", "HIT"};
        static const uint8_t idx[10] = {0, 1, 2, 3, 7, 5, 6, 9, 4, 8};
        int pb = greys ? (g_compact ? 0 : 4) : 0;
        int lw = (pod_w - 6 - pb - 4 * 4) / 5, lh = (pod_h - 6 - pb - 3) / 2;
        for (int i = 0; i < 10; i++) {
            lv_obj_t *l = ui_lamp(pod, names[i], (uint16_t)(VF_ANN_PWR + idx[i]), lw, lh);
            lv_obj_set_style_radius(l, greys ? 3 : 2, 0);
            lv_obj_set_style_border_width(l, greys && !g_compact ? 2 : 1, 0);
            s_strip_lamps[idx[i]] = l;
        }
        lv_obj_t *mid = ui_row(scr, g_compact ? 8 : 16);
        lv_obj_set_size(mid, g_w - pod_w - pad * 3, s_top_h);
        lv_obj_set_pos(mid, pad * 2, 0);
        lv_obj_set_flex_align(mid, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        s_origin_hdg = ui_label(mid, F.value, T->accent, "---\xC2\xB0");
        s_origin_spd = ui_label(mid, F.value, T->accent, "");
    } else if (crus) {
        // Crusader: heading and speed at the middle of a slim strip; the console toggles fill its
        // two ends (added with the console below), and the lamps stand in a pillar beside the screen.
        s_top_h = g_compact ? 26 : 36;
        int bw0 = g_w - col_w - pad * 3;
        lv_obj_t *mid = ui_row(scr, g_compact ? 8 : 14);
        lv_obj_set_size(mid, center_w, s_top_h);
        lv_obj_set_pos(mid, pad + (bw0 - center_w) / 2, 0);
        lv_obj_set_flex_align(mid, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        s_origin_hdg = ui_label(mid, F.label, T->accent, "---\xC2\xB0");
        s_origin_spd = ui_label(mid, F.label, T->accent, "");
    } else if (rsi || rsiz) {
        // RSI: the lamps stand in the strip beside the screen (added with the toggles below), as
        // on the Skylark and the Zeus; heading and speed sit on a slim strip above the screen.
        s_top_h = g_compact ? 26 : 34;
        int bw0 = g_w - col_w - pad * 3;
        lv_obj_t *mid = ui_row(scr, g_compact ? 8 : 14);
        lv_obj_set_size(mid, bw0, s_top_h);
        lv_obj_set_pos(mid, pad, 0);
        lv_obj_set_flex_align(mid, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        s_origin_hdg = ui_label(mid, F.label, T->accent, "---\xC2\xB0");
        s_origin_spd = ui_label(mid, F.label, T->accent, "");
    } else if (!anvil) {
        // Aegis and Banu: five tabs | heading and speed | five tabs across the top of the screen.
        int tabs_w = (g_w - center_w) / 2 - pad;
        int tab_h = s_top_h - (g_compact ? 8 : 12);
        lv_obj_t *lt = std_tabs(scr, 0, tabs_w, tab_h);
        lv_obj_set_pos(lt, pad, (s_top_h - tab_h) / 2);
        lv_obj_t *rt = std_tabs(scr, 5, tabs_w, tab_h);
        lv_obj_set_pos(rt, g_w - pad - tabs_w, (s_top_h - tab_h) / 2);
        lv_obj_t *mid = ui_row(scr, g_compact ? 8 : 14);
        lv_obj_set_size(mid, center_w, s_top_h);
        lv_obj_set_pos(mid, (g_w - center_w) / 2, 0);
        lv_obj_set_flex_align(mid, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        s_origin_hdg = ui_label(mid, F.label, T->accent, "---\xC2\xB0");
        s_origin_spd = ui_label(mid, F.label, T->accent, "");
    } else {
        // Anvil: no tabs on the screen; the lamps sit in the console, as on the Asgard.
        s_top_h = pad;
    }

    // The screen: a thin frame (Aegis) or corner brackets (Anvil).
    int body_y = s_top_h + pad / 2 + (banu ? pad / 2 : 0);
    int body_h = g_h - body_y - foot_h - pad / 2;
    int body_w = g_w - col_w - pad * 3;
    lv_obj_t *frame = ui_box(scr);
    lv_obj_set_pos(frame, pad, body_y);
    lv_obj_set_size(frame, body_w, body_h + foot_h - pad / 2);
    if (anvil) {
        lv_obj_add_event_cb(frame, std_corners_cb, LV_EVENT_DRAW_MAIN, NULL);
    } else {
        lv_obj_set_style_border_width(frame, 1, 0);
        lv_obj_set_style_border_color(frame, C(T->accent2), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_40, 0);
        lv_obj_set_style_radius(frame, g_compact ? 6 : 10, 0);
        lv_obj_set_style_bg_color(frame, C(T->panel), 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_40, 0);
    }
    if (argo) {
        // A rugged tablet: a thick dark bezel with rounded corners and a thin light edge.
        lv_obj_set_style_border_width(frame, g_compact ? 4 : 7, 0);
        lv_obj_set_style_border_color(frame, C(0x0B0B0D), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 10 : 16, 0);
        lv_obj_set_style_outline_width(frame, 2, 0);
        lv_obj_set_style_outline_color(frame, C(0x46464B), 0);
        lv_obj_set_style_bg_color(frame, C(0x1C1C1F), 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    } else if (vncl) {
        // A pane of smoky glass with no bezel, a faint violet line along its top.
        lv_obj_set_style_border_width(frame, 1, 0);
        lv_obj_set_style_border_side(frame, LV_BORDER_SIDE_TOP, 0);
        lv_obj_set_style_border_color(frame, C(0x8A70F0), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_60, 0);
        lv_obj_set_style_radius(frame, 2, 0);
        lv_obj_set_style_bg_color(frame, C(0x2C3246), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x161A26), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    } else if (tmbl) {
        lv_obj_set_style_border_width(frame, 0, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_TRANSP, 0);
        lv_obj_add_event_cb(frame, tmbl_frame_cb, LV_EVENT_DRAW_MAIN, NULL);
    } else if (rsiz) {
        // Slate glass in a chunky blue-steel housing.
        lv_obj_set_style_border_width(frame, g_compact ? 5 : 9, 0);
        lv_obj_set_style_border_color(frame, C(0x1E3A5C), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 6 : 10, 0);
        lv_obj_set_style_outline_width(frame, 2, 0);
        lv_obj_set_style_outline_color(frame, C(0x3A6A9A), 0);
        lv_obj_set_style_bg_color(frame, C(0x2A323C), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x161B22), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    } else if (rsi) {
        // Slate glass in a brushed silver bezel with a dark inner lip and small corner screws.
        lv_obj_set_style_border_width(frame, g_compact ? 5 : 9, 0);
        lv_obj_set_style_border_color(frame, C(0x9AA2AA), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 5 : 8, 0);
        lv_obj_set_style_outline_width(frame, 2, 0);
        lv_obj_set_style_outline_color(frame, C(0x5A626A), 0);
        lv_obj_set_style_bg_color(frame, C(0x2E343A), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x1C2024), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_shadow_width(frame, 0, 0);
    } else if (mirai) {
        lv_obj_set_style_border_width(frame, 0, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_TRANSP, 0);
        lv_obj_add_event_cb(frame, mirai_frame_cb, LV_EVENT_DRAW_MAIN, NULL);
    } else if (misc) {
        // Olive glass in a thick dark slate bezel with soft corners.
        lv_obj_set_style_border_width(frame, g_compact ? 5 : 9, 0);
        lv_obj_set_style_border_color(frame, C(0x262B31), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 8 : 14, 0);
        lv_obj_set_style_outline_width(frame, 1, 0);
        lv_obj_set_style_outline_color(frame, C(0x3E454D), 0);
        lv_obj_set_style_bg_color(frame, C(0x3A3522), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x1E1C13), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    } else if (kruger) {
        // A rounded black screen in a dark rim, its edge picked out faintly in mint.
        lv_obj_set_style_border_width(frame, g_compact ? 4 : 7, 0);
        lv_obj_set_style_border_color(frame, C(0x1A201E), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 22 : 44, 0);
        lv_obj_set_style_outline_width(frame, 1, 0);
        lv_obj_set_style_outline_color(frame, C(0x5FE0A0), 0);
        lv_obj_set_style_outline_opa(frame, LV_OPA_40, 0);
        lv_obj_set_style_bg_color(frame, C(0x030605), 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    } else if (greycat) {
        // A chunky grey housing with an orange trim round it, black glass inside.
        lv_obj_set_style_border_width(frame, g_compact ? 5 : 9, 0);
        lv_obj_set_style_border_color(frame, C(0x2B2E30), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 8 : 14, 0);
        lv_obj_set_style_outline_width(frame, g_compact ? 2 : 3, 0);
        lv_obj_set_style_outline_color(frame, C(0xC2661E), 0);
        lv_obj_set_style_bg_color(frame, C(0x050505), 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    } else if (gatac) {
        lv_obj_set_style_border_width(frame, 0, 0);
        lv_obj_set_style_radius(frame, g_compact ? 4 : 8, 0);
        lv_obj_set_style_bg_color(frame, C(0x140F26), 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_70, 0);
        lv_obj_add_event_cb(frame, std_gatac_frame_cb, LV_EVENT_DRAW_MAIN, NULL);
    } else if (aopoa) {
        // Slate-blue holo glass with no bezel, a glowing cyan line along its foot and a scatter of
        // cyan triangles along its top.
        lv_obj_set_style_border_width(frame, 0, 0);
        lv_obj_set_style_radius(frame, g_compact ? 3 : 5, 0);
        lv_obj_set_style_bg_color(frame, C(0x2A3A50), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x1A2634), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
        lv_obj_add_event_cb(frame, aopoa_frame_cb, LV_EVENT_DRAW_MAIN_END, NULL);
    } else if (espr) {
        // Dusky glass with no bezel, framed by glowing violet veins.
        lv_obj_set_style_border_width(frame, 0, 0);
        lv_obj_set_style_radius(frame, g_compact ? 10 : 18, 0);
        lv_obj_set_style_bg_color(frame, C(0x1C2030), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x121520), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
        lv_obj_add_event_cb(frame, espr_frame_cb, LV_EVENT_DRAW_MAIN_END, NULL);
    } else if (crus) {
        // Charcoal glass in a dark bezel, a thin blue line round the glass, two cyan lights above.
        lv_obj_set_style_border_width(frame, g_compact ? 6 : 10, 0);
        lv_obj_set_style_border_color(frame, C(0x26282C), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 6 : 10, 0);
        lv_obj_set_style_outline_width(frame, 1, 0);
        lv_obj_set_style_outline_color(frame, C(0x45484E), 0);
        lv_obj_set_style_bg_color(frame, C(0x24272C), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x17191C), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
        lv_obj_add_event_cb(frame, crus_frame_cb, LV_EVENT_DRAW_MAIN_END, NULL);
    } else if (greys) {
        // A thick rusty housing round a black-green CRT, with amber lights down each side.
        lv_obj_set_style_border_width(frame, g_compact ? 6 : 11, 0);
        lv_obj_set_style_border_color(frame, C(0x3E2E20), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 5 : 8, 0);
        lv_obj_set_style_outline_width(frame, 2, 0);
        lv_obj_set_style_outline_color(frame, C(0x6A5038), 0);
        lv_obj_set_style_bg_color(frame, C(0x0E1A0C), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x070C06), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
        lv_obj_add_event_cb(frame, greys_frame_cb, LV_EVENT_DRAW_MAIN_END, NULL);
    } else if (drake) {
        // A thick charcoal CRT housing round an olive screen.
        lv_obj_set_style_border_width(frame, g_compact ? 5 : 9, 0);
        lv_obj_set_style_border_color(frame, C(0x1A1712), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, g_compact ? 8 : 12, 0);
        lv_obj_set_style_outline_width(frame, 2, 0);
        lv_obj_set_style_outline_color(frame, C(0x3A3024), 0);
        lv_obj_set_style_bg_color(frame, C(0x3A3620), 0);
        lv_obj_set_style_bg_grad_color(frame, C(0x26231A), 0);
        lv_obj_set_style_bg_grad_dir(frame, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    } else if (cnou) {
        // A slate glass panel with square-ish corners and the lit trim below it.
        lv_obj_set_style_border_width(frame, 1, 0);
        lv_obj_set_style_border_color(frame, C(0x2A3539), 0);
        lv_obj_set_style_border_opa(frame, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(frame, 3, 0);
        lv_obj_set_style_bg_color(frame, C(0x141B1E), 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
        lv_obj_add_event_cb(frame, std_cnou_trim_cb, LV_EVENT_DRAW_MAIN, NULL);
    } else if (banu) {
        lv_obj_set_style_border_width(frame, 0, 0);
        lv_obj_set_style_bg_color(frame, C(T->panel), 0);
        lv_obj_set_style_bg_opa(frame, LV_OPA_TRANSP, 0);
        lv_obj_add_event_cb(frame, std_banu_frame_cb, LV_EVENT_DRAW_MAIN, NULL);
    }

    s_content = ui_box(scr);
    lv_obj_set_pos(s_content, pad * 2, body_y + pad);
    lv_obj_set_size(s_content, body_w - pad * 2, body_h - act_h - pad * 2);

    s_actions = ui_box(scr);
    lv_obj_set_pos(s_actions, pad * 2, body_y + body_h - act_h);
    lv_obj_set_size(s_actions, body_w - pad * 2, act_h - 4);
    lv_obj_set_flex_flow(s_actions, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(s_actions, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(s_actions, g_compact ? 3 : 5, 0);
    lv_obj_add_flag(s_actions, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(s_actions, LV_DIR_HOR);
    lv_obj_set_scrollbar_mode(s_actions, LV_SCROLLBAR_MODE_OFF);

    // Footer: < | TITLE | >
    int fy = g_h - foot_h;
    int chev_w = g_compact ? 30 : 46;
    int fh = foot_h - pad;
    lv_obj_t *prev = ui_nav_btn(scr, LV_SYMBOL_LEFT, origin_step_cb, (void *)(intptr_t)-1, false);
    lv_obj_set_size(prev, chev_w, fh);
    lv_obj_set_pos(prev, pad * 2, fy);
    lv_obj_t *next = ui_nav_btn(scr, LV_SYMBOL_RIGHT, origin_step_cb, (void *)(intptr_t)1, false);
    lv_obj_set_size(next, chev_w, fh);
    lv_obj_set_pos(next, pad * 2 + body_w - pad * 2 - chev_w, fy);
    s_std_band = lv_button_create(scr);
    lv_obj_remove_style_all(s_std_band);
    int bw = body_w - pad * 2 - chev_w * 2 - pad * 2;
    lv_obj_set_size(s_std_band, bw, fh);
    lv_obj_set_pos(s_std_band, pad * 3 + chev_w, fy);
    lv_obj_add_event_cb(s_std_band, picker_open_cb, LV_EVENT_CLICKED, NULL);
    lv_obj_set_style_radius(s_std_band, T->radius, 0);
    if (argo || banu) {
        // Argo and Banu: no band, just a thin rule with the title sitting on it, between two
        // small outlined arrow boxes (Banu's right one in yellow).
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_TRANSP, 0);
        lv_obj_t *rule = ui_box(s_std_band);
        lv_obj_set_size(rule, bw, banu ? 1 : 2);
        lv_obj_add_flag(rule, LV_OBJ_FLAG_IGNORE_LAYOUT);
        lv_obj_align(rule, LV_ALIGN_CENTER, 0, 0);
        lv_obj_set_style_bg_color(rule, C(T->accent), 0);
        lv_obj_set_style_bg_opa(rule, LV_OPA_COVER, 0);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            int sz = fh * 3 / 4;
            lv_obj_set_size(ends[i], sz + (g_compact ? 4 : 8), sz);
            lv_obj_set_y(ends[i], fy + (fh - sz) / 2);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_TRANSP, 0);
            lv_obj_set_style_radius(ends[i], argo ? 3 : 0, 0);
            lv_obj_set_style_border_width(ends[i], banu ? 1 : 2, 0);
            uint32_t ec = banu && i == 1 ? T->ok : T->accent;
            lv_obj_set_style_border_color(ends[i], C(ec), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, ec);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - lv_obj_get_style_width(next, 0));
    } else if (vncl) {
        // A navy band outlined in blue with the title in white, between small blue-outlined
        // arrow boxes.
        lv_obj_set_style_bg_color(s_std_band, C(0x1A2048), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x5A6AE8), 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0x141838), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0x5A6AE8), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0xC8D0FF);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (tmbl) {
        // A silver band with the title in dark capitals, between small dark boxes outlined and
        // marked in cyan.
        lv_obj_set_style_bg_color(s_std_band, C(0xB4BAC0), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 0, 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0x1A1D20), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0x4FD8F0), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0x4FD8F0);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (rsiz) {
        // A solid lavender band with dark italic title, a small back box and a pale pink
        // forward box, as on the Zeus.
        lv_obj_set_style_bg_color(s_std_band, C(0xA8A6E8), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 0, 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(i ? 0xE6C8F0 : 0x2A3240), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 0, 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, i ? 0x3A2850 : 0xD8DEEA);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (rsi) {
        // A thin dark band with the title in white, between slanted chevron boxes, the forward
        // one outlined in orange.
        lv_obj_set_style_bg_color(s_std_band, C(0x2A3036), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_side(s_std_band, LV_BORDER_SIDE_TOP, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x7A838C), 0);
        lv_obj_set_style_radius(s_std_band, 0, 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0x343A40), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], i ? 1 : 0, 0);
            lv_obj_set_style_border_color(ends[i], C(0xF29A3A), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) {
                ui_set_text(ch, i ? LV_SYMBOL_RIGHT LV_SYMBOL_RIGHT : LV_SYMBOL_LEFT LV_SYMBOL_LEFT);
                lv_obj_set_style_text_letter_space(ch, -4, 0);
                ui_set_color(ch, i ? 0xF29A3A : 0xC8CED4);
            }
        }
    } else if (mirai) {
        // A navy band with the title in light blue, between two navy double-chevron boxes.
        lv_obj_set_style_bg_color(s_std_band, C(0x14206E), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x2E4AA8), 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 3 / 4;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0x1A2A88), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 0, 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) {
                ui_set_text(ch, i ? LV_SYMBOL_RIGHT LV_SYMBOL_RIGHT : LV_SYMBOL_LEFT LV_SYMBOL_LEFT);
                lv_obj_set_style_text_letter_space(ch, -4, 0);
                ui_set_color(ch, 0x6CCBFF);
            }
        }
    } else if (misc) {
        // A gold-outlined band with the title in italic cream-gold; teal outlined boxes either
        // side, alike (a solid forward box, as on the ship, looked held down on a panel).
        lv_obj_set_style_bg_color(s_std_band, C(0x2E2A1A), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0xB8964E), 0);
        lv_obj_set_style_radius(s_std_band, 3, 0);
        int bh2 = fh * 3 / 4;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w, bh2 * 3 / 4);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2 + bh2 / 8);
            lv_obj_set_style_bg_color(ends[i], C(0x16241E), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 3, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0x46D1AE), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0xE8FFF6);
        }
    } else if (kruger) {
        // A mint-tinted band with the title in mint, small pale outlined arrow boxes either side.
        lv_obj_set_style_bg_color(s_std_band, C(0x5FE0A0), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_20, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x5FE0A0), 0);
        lv_obj_set_style_border_opa(s_std_band, LV_OPA_60, 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2 * 3 / 4);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2 + bh2 / 8);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_TRANSP, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0xD6E8DC), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0xD6E8DC);
        }
        lv_obj_set_x(prev, pad * 3);
        lv_obj_set_x(next, pad + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (greycat) {
        // A dark band ruled top and bottom in tan, between two solid orange arrow tiles.
        lv_obj_set_style_bg_color(s_std_band, C(0x14130F), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_std_band, 0, 0);
        lv_obj_set_style_border_side(s_std_band, LV_BORDER_SIDE_TOP | LV_BORDER_SIDE_BOTTOM, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x8A7E58), 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0xF29A3A), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 1, 0);
            lv_obj_set_style_border_width(ends[i], 0, 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0x1C0E02);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (gatac) {
        // A translucent pink-to-violet band, a small violet box at each end, centred on it.
        lv_obj_set_style_bg_color(s_std_band, C(0xF0B4E4), 0);
        lv_obj_set_style_bg_grad_color(s_std_band, C(0x6A4CC0), 0);
        lv_obj_set_style_bg_grad_dir(s_std_band, LV_GRAD_DIR_HOR, 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_70, 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w, bh2 * 3 / 4);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2 + bh2 / 8);
            lv_obj_set_style_bg_color(ends[i], C(0x2A1A5A), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_80, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0xA984FF), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0xEFE8FF);
        }
    } else if (aopoa) {
        // A blue band with the title in pale italics, between two small lime-outlined boxes.
        lv_obj_set_style_bg_color(s_std_band, C(0x3468AC), 0);
        lv_obj_set_style_bg_grad_color(s_std_band, C(0x2A5894), 0);
        lv_obj_set_style_bg_grad_dir(s_std_band, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x5A8CD0), 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 3 / 5;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2 - (g_compact ? 1 : 2));
            lv_obj_set_style_bg_color(ends[i], C(0x1A2636), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0xB8E84A), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0xE6F2FA);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (espr) {
        // A dusky slate band outlined in pale lavender, between two small outlined arrow boxes.
        lv_obj_set_style_bg_color(s_std_band, C(0x2A3048), 0);
        lv_obj_set_style_bg_grad_color(s_std_band, C(0x20243A), 0);
        lv_obj_set_style_bg_grad_dir(s_std_band, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x9AA0D8), 0);
        lv_obj_set_style_radius(s_std_band, 3, 0);
        int bh2 = fh * 3 / 5;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0x1A1E2C), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 3, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0xB8BCF0), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0xF0EEFA);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (crus) {
        // A dark grey band with the title in pale italics, between two small blue-outlined boxes.
        lv_obj_set_style_bg_color(s_std_band, C(0x30333A), 0);
        lv_obj_set_style_bg_grad_color(s_std_band, C(0x25282D), 0);
        lv_obj_set_style_bg_grad_dir(s_std_band, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(0x3E434B), 0);
        lv_obj_set_style_radius(s_std_band, 2, 0);
        int bh2 = fh * 3 / 5;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0x1C1E22), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0x5A88D8), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, 0xC8CCD4);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (greys) {
        // A lit green bar, finely striped like the tube, with the title in dark spaced capitals;
        // bare green chevrons either side, a thin green rule along the top.
        lv_obj_set_style_bg_color(s_std_band, C(0x9CF28A), 0);
        lv_obj_set_style_bg_grad_color(s_std_band, C(0x7CE06A), 0);
        lv_obj_set_style_bg_grad_dir(s_std_band, LV_GRAD_DIR_VER, 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_std_band, 0, 0);
        lv_obj_add_event_cb(s_std_band, greys_bar_cb, LV_EVENT_DRAW_MAIN_END, NULL);
        int bh2 = fh * 3 / 5;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_TRANSP, 0);
            lv_obj_set_style_border_width(ends[i], 0, 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, T->accent);
        }
    } else if (drake) {
        // A cream band with the title in dark spaced capitals, bare chevrons either side.
        lv_obj_set_style_bg_color(s_std_band, C(0xF8E0B4), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_std_band, 0, 0);
        int bh2 = fh * 3 / 4;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2 - 3);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_TRANSP, 0);
            lv_obj_set_style_border_width(ends[i], 0, 0);
            lv_obj_set_y(ends[i], fy - 3);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, T->accent2);
        }
    } else if (cnou) {
        // A flat grey band with the title, between two small outlined arrow boxes.
        lv_obj_set_style_bg_color(s_std_band, C(T->panel2), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_std_band, 0, 0);
        int bh2 = fh * 2 / 3;
        lv_obj_set_height(s_std_band, bh2);
        lv_obj_set_y(s_std_band, fy + (fh - bh2) / 2);
        lv_obj_t *ends[2] = {prev, next};
        for (int i = 0; i < 2; i++) {
            lv_obj_set_size(ends[i], chev_w * 3 / 4, bh2);
            lv_obj_set_y(ends[i], fy + (fh - bh2) / 2);
            lv_obj_set_style_bg_color(ends[i], C(0x0D1316), 0);
            lv_obj_set_style_bg_opa(ends[i], LV_OPA_COVER, 0);
            lv_obj_set_style_radius(ends[i], 2, 0);
            lv_obj_set_style_border_width(ends[i], 1, 0);
            lv_obj_set_style_border_color(ends[i], C(0x7D8B8E), 0);
            lv_obj_t *ch = lv_obj_get_child(ends[i], 0);
            if (ch) ui_set_color(ch, T->text);
        }
        lv_obj_set_x(next, pad * 2 + body_w - pad * 2 - chev_w * 3 / 4);
    } else if (anvil) {
        lv_obj_set_style_bg_color(s_std_band, C(T->accent), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
    } else {
        lv_obj_set_style_bg_color(s_std_band, C(T->panel2), 0);
        lv_obj_set_style_bg_opa(s_std_band, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(s_std_band, 1, 0);
        lv_obj_set_style_border_color(s_std_band, C(T->accent2), 0);
        lv_obj_add_event_cb(s_std_band, ui_hatch_cb, LV_EVENT_DRAW_MAIN_END, NULL);
    }
    s_origin_title = ui_label(s_std_band, F.body, anvil ? T->on_accent : T->text, "");
    lv_obj_set_style_text_letter_space(s_origin_title, g_compact ? 1 : 3, 0);
    lv_obj_center(s_origin_title);
    if (drake) ui_set_color(s_origin_title, 0x2A1A0A);
    if (greys) ui_set_color(s_origin_title, 0x0A1606);
    if (crus) ui_set_color(s_origin_title, 0xD6DAE2);
    if (espr) ui_set_color(s_origin_title, 0xF0EEFA);
    if (aopoa) ui_set_color(s_origin_title, 0xF2F8FF);
    if (gatac) ui_set_color(s_origin_title, 0xFFFFFF);
    if (kruger) ui_set_color(s_origin_title, 0x7FF0B8);
    if (misc) ui_set_color(s_origin_title, 0xF2DCA0);
    if (mirai) ui_set_color(s_origin_title, 0x6CCBFF);
    if (rsi) ui_set_color(s_origin_title, 0xF2F4F6);
    if (rsiz) ui_set_color(s_origin_title, 0x14122E);
    if (tmbl) ui_set_color(s_origin_title, 0x1A1D20);
    if (vncl) ui_set_color(s_origin_title, 0xF0EEFF);
    if (argo || banu) {
        // Knock the rule out behind the title.
        lv_obj_set_style_bg_color(s_origin_title, C(argo ? 0x1C1C1F : T->bg), 0);
        lv_obj_set_style_bg_opa(s_origin_title, LV_OPA_COVER, 0);
        lv_obj_set_style_pad_hor(s_origin_title, g_compact ? 6 : 12, 0);
        ui_set_color(s_origin_title, argo ? 0xF4F1EA : T->accent2);
    }

    // Console toggles: VTOL GEAR GSAF | CPLD ESP LOCK | LIGHT MODE.
    int cx = g_w - col_w - pad;
    s_caps = ui_box(scr);
    lv_obj_set_flex_flow(s_caps, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(s_caps, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_row(s_caps, g_compact ? 3 : 6, 0);
    if (anvil) {
        // The Asgard's centre console: heading and range over a 2 x 5 grid of boxed lamps, then
        // the toggles, on a dark strip.
        lv_obj_t *con = ui_box(scr);
        lv_obj_set_pos(con, cx, pad);
        lv_obj_set_size(con, col_w, g_compact ? 142 : 170);
        lv_obj_set_style_bg_color(con, C(T->panel), 0);
        lv_obj_set_style_bg_opa(con, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(con, 1, 0);
        lv_obj_set_style_border_color(con, C(T->line), 0);
        lv_obj_set_style_pad_all(con, g_compact ? 3 : 5, 0);
        lv_obj_set_flex_flow(con, LV_FLEX_FLOW_ROW_WRAP);
        lv_obj_set_flex_align(con, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
        lv_obj_set_style_pad_row(con, g_compact ? 2 : 4, 0);
        int inner = col_w - (g_compact ? 6 : 10) - 2;
        lv_obj_t *hs = ui_row(con, g_compact ? 4 : 8);  // heading and speed on their own line
        lv_obj_set_width(hs, inner);
        s_origin_hdg = ui_label(hs, F.small, T->accent, "---\xC2\xB0");
        s_origin_spd = ui_label(hs, F.small, T->accent, "");
        static const char *names[10] = {"PWR", "THR", "WPN", "SHLD", "COOL", "QTM", "RADR", "PROX", "MISL", "HIT"};
        static const uint8_t idx[10] = {0, 2, 1, 3, 4, 5, 6, 7, 9, 8};
        int lw = (inner - (g_compact ? 2 : 4)) / 2, lh = g_compact ? 16 : 24;
        for (int i = 0; i < 10; i++) {
            lv_obj_t *l = ui_lamp(con, names[i], (uint16_t)(VF_ANN_PWR + idx[i]), lw, lh);
            lv_obj_set_style_radius(l, 0, 0);
            lv_obj_set_style_border_width(l, 2, 0);
            s_strip_lamps[idx[i]] = l;
        }
        int ctop = pad + (g_compact ? 146 : 176);
        lv_obj_set_pos(s_caps, cx, ctop);
        lv_obj_set_size(s_caps, col_w, g_h - ctop - pad);
        lv_obj_set_style_bg_color(s_caps, C(T->panel), 0);
        lv_obj_set_style_bg_opa(s_caps, LV_OPA_80, 0);
        lv_obj_set_style_pad_ver(s_caps, pad, 0);
        lv_obj_set_style_pad_row(s_caps, g_compact ? 2 : 4, 0);
    } else {
        lv_obj_set_pos(s_caps, cx, s_top_h + pad);
        lv_obj_set_size(s_caps, col_w, g_h - s_top_h - pad * 2);
    }
    if (tmbl) {
        // The Cyclone's switch pod: dark keys set in a mustard housing.
        lv_obj_set_style_bg_color(s_caps, C(0x2A2620), 0);
        lv_obj_set_style_bg_opa(s_caps, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_caps, g_compact ? 4 : 8, 0);
        lv_obj_set_style_border_width(s_caps, g_compact ? 4 : 7, 0);
        lv_obj_set_style_border_color(s_caps, C(0xB8861E), 0);
        lv_obj_set_style_pad_ver(s_caps, g_compact ? 4 : 10, 0);
    }
    if (rsiz) {
        // The Zeus's side strip: a narrow blue-steel column of lamp-style tags.
        lv_obj_set_style_bg_color(s_caps, C(0x12161C), 0);
        lv_obj_set_style_bg_opa(s_caps, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_caps, g_compact ? 4 : 8, 0);
        lv_obj_set_style_border_width(s_caps, g_compact ? 3 : 5, 0);
        lv_obj_set_style_border_color(s_caps, C(0x1E3A5C), 0);
        lv_obj_set_style_pad_ver(s_caps, g_compact ? 4 : 10, 0);
    }
    if (rsi) {
        // The Skylark's bezel strip: a dark perforated-looking column beside the screen.
        lv_obj_set_style_bg_color(s_caps, C(0x16191C), 0);
        lv_obj_set_style_bg_opa(s_caps, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_caps, g_compact ? 4 : 6, 0);
        lv_obj_set_style_border_width(s_caps, g_compact ? 3 : 5, 0);
        lv_obj_set_style_border_color(s_caps, C(0x8C949C), 0);
        lv_obj_set_style_pad_ver(s_caps, g_compact ? 4 : 10, 0);
    }
    if (kruger) {
        // The L-22's side pods: a dark rounded slab, the switch names set right.
        lv_obj_set_style_bg_color(s_caps, C(0x141A18), 0);
        lv_obj_set_style_bg_opa(s_caps, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_caps, g_compact ? 14 : 28, 0);
        lv_obj_set_style_border_width(s_caps, 2, 0);
        lv_obj_set_style_border_color(s_caps, C(0x2A3330), 0);
        lv_obj_set_style_pad_ver(s_caps, g_compact ? 6 : 14, 0);
    }
    if (crus) {
        // The Intrepid: the toggles as tags along the top strip either side of heading and speed,
        // as on its centre holo; the lamps in two columns on a pillar beside the screen.
        lv_obj_set_pos(s_caps, pad, 0);
        lv_obj_set_size(s_caps, body_w, s_top_h);
        lv_obj_set_flex_flow(s_caps, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(s_caps, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_row(s_caps, 0, 0);
        int tw = (body_w - center_w - 8) / 8, th = s_top_h - (g_compact ? 6 : 10);
        s_crus_side = 0;
        std_toggle(s_caps, "CPLD", "v_ifcs_vector_decoupling_toggle", st_coupled, tw, th);
        std_toggle(s_caps, "ESP", "v_ifcs_toggle_esp", st_esp, tw, th);
        std_toggle(s_caps, "LOCK", "v_weapon_gimbals_state_toggle", st_gimbal, tw, th);
        std_toggle(s_caps, "LGHT", "v_lights", st_lights, tw, th);
        lv_obj_t *gap = ui_box(s_caps);
        lv_obj_set_size(gap, center_w, th);
        s_crus_side = 1;
        std_toggle(s_caps, "MODE", "v_master_mode_cycle", st_scm, tw, th);
        std_toggle(s_caps, "VTOL", "v_vtol_toggle", st_vtol, tw, th);
        std_toggle(s_caps, "GEAR", "v_toggle_landing_system", st_gear, tw, th);
        std_toggle(s_caps, "GSAF", "v_ifcs_toggle_gforce_safety", st_gsafe, tw, th);
        lv_obj_t *pil = ui_box(scr);
        int ph = body_h + foot_h - pad / 2, bwid = g_compact ? 3 : 5, ip = g_compact ? 3 : 6;
        lv_obj_set_pos(pil, cx, body_y);
        lv_obj_set_size(pil, col_w, ph);
        lv_obj_set_style_bg_color(pil, C(0x1C1E21), 0);
        lv_obj_set_style_bg_opa(pil, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(pil, bwid, 0);
        lv_obj_set_style_border_color(pil, C(0x26282C), 0);
        lv_obj_set_style_radius(pil, g_compact ? 6 : 10, 0);
        lv_obj_set_style_outline_width(pil, 1, 0);
        lv_obj_set_style_outline_color(pil, C(0x45484E), 0);
        lv_obj_set_style_pad_all(pil, ip, 0);
        lv_obj_set_flex_flow(pil, LV_FLEX_FLOW_ROW_WRAP);
        lv_obj_set_flex_align(pil, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER);
        int inner_w = col_w - 2 * (bwid + ip), inner_h = ph - 2 * (bwid + ip);
        int lw = (inner_w - (g_compact ? 3 : 6)) / 2, lh = (inner_h - 4 * (g_compact ? 4 : 8)) / 5;
        if (lh > (g_compact ? 38 : 64)) lh = g_compact ? 38 : 64;
        static const char *names[10] = {"PWR", "WPN", "THR", "SHLD", "COOL", "QTM", "RADR", "PROX", "HIT", "MISL"};
        for (int r = 0; r < 5; r++)
            for (int c = 0; c < 2; c++) {
                int i = c * 5 + r;
                lv_obj_t *l = ui_lamp(pil, names[i], (uint16_t)(VF_ANN_PWR + i), lw, lh);
                lv_obj_set_style_radius(l, g_compact ? 4 : 7, 0);
                lv_obj_set_style_border_width(l, g_compact ? 1 : 2, 0);
                s_strip_lamps[i] = l;
                ui_lamp_update(l);
            }
        build_page();
        return;
    }
    if (drake || greys) {
        // The Command Module's side pod: a 2 x 4 keypad of glowing keys. Grey's Market: the
        // Basher's tilted keypad, black keys in a rusty pod.
        lv_obj_set_flex_flow(s_caps, LV_FLEX_FLOW_ROW_WRAP);
        lv_obj_set_flex_align(s_caps, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
        lv_obj_set_style_pad_row(s_caps, g_compact ? 6 : 12, 0);
        lv_obj_set_style_pad_top(s_caps, g_compact ? 4 : 10, 0);
        lv_obj_set_style_bg_color(s_caps, C(greys ? 0x14110C : 0x15120D), 0);
        lv_obj_set_style_bg_opa(s_caps, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_caps, greys ? (g_compact ? 6 : 10) : (g_compact ? 8 : 14), 0);
        lv_obj_set_style_border_width(s_caps, greys ? (g_compact ? 3 : 5) : 2, 0);
        lv_obj_set_style_border_color(s_caps, C(greys ? 0x4A3624 : 0x2E271C), 0);
        int kw = (col_w - (g_compact ? 9 : 15)) / 2, kh = g_compact ? 30 : 46;
        std_toggle(s_caps, "CPLD", "v_ifcs_vector_decoupling_toggle", st_coupled, kw, kh);
        std_toggle(s_caps, "VTOL", "v_vtol_toggle", st_vtol, kw, kh);
        std_toggle(s_caps, "ESP", "v_ifcs_toggle_esp", st_esp, kw, kh);
        std_toggle(s_caps, "GEAR", "v_toggle_landing_system", st_gear, kw, kh);
        std_toggle(s_caps, "LOCK", "v_weapon_gimbals_state_toggle", st_gimbal, kw, kh);
        std_toggle(s_caps, "GSAF", "v_ifcs_toggle_gforce_safety", st_gsafe, kw, kh);
        std_toggle(s_caps, "LGHT", "v_lights", st_lights, kw, kh);
        std_toggle(s_caps, "MODE", "v_master_mode_cycle", st_scm, kw, kh);
        build_page();
        return;
    }
    int tw = col_w - (g_compact ? 8 : 14), th = anvil ? (g_compact ? 16 : 26) : argo ? (g_compact ? 25 : 40) : (g_compact ? 24 : 32);
    bool tight = anvil || argo;
    if (rsi || rsiz) {
        // The lamp keys in two columns at the top of the strip, the switch names below them.
        int bwid = g_compact ? 3 : 5;
        lv_obj_t *lp = ui_box(s_caps);
        lv_obj_set_size(lp, col_w - 2 * bwid - (g_compact ? 4 : 8), LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(lp, LV_FLEX_FLOW_ROW_WRAP);
        lv_obj_set_flex_align(lp, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
        lv_obj_set_style_pad_row(lp, g_compact ? 2 : 4, 0);
        int lw = (col_w - 2 * bwid - (g_compact ? 4 : 8) - (g_compact ? 3 : 6)) / 2, lh = g_compact ? 15 : 24;
        static const char *names[10] = {"PWR", "WPN", "THR", "SHLD", "COOL", "QTM", "RADR", "PROX", "HIT", "MISL"};
        for (int r = 0; r < 5; r++)
            for (int c = 0; c < 2; c++) {
                int i = c * 5 + r;
                lv_obj_t *l = ui_lamp(lp, names[i], (uint16_t)(VF_ANN_PWR + i), lw, lh);
                lv_obj_set_style_radius(l, g_compact ? 4 : 7, 0);
                lv_obj_set_style_border_width(l, g_compact ? 1 : 2, 0);
                lv_obj_t *ll = lv_obj_get_child(l, 0);
                if (ll) lv_obj_set_style_text_font(ll, F.small, 0);
                s_strip_lamps[i] = l;
                ui_lamp_update(l);
            }
        lv_obj_t *g0 = ui_box(s_caps);
        lv_obj_set_size(g0, 1, g_compact ? 3 : 8);
        th = g_compact ? 16 : 26;
        tight = true;
        lv_obj_set_style_pad_row(s_caps, g_compact ? 2 : 3, 0);
        lv_obj_set_style_pad_ver(s_caps, g_compact ? 3 : 8, 0);
    }
    if (argo) {
        // Red corner brackets around the toggle pod, as on the M.O.L.E.
        lv_obj_add_event_cb(s_caps, std_corners_cb, LV_EVENT_DRAW_MAIN, NULL);
        lv_obj_set_style_pad_row(s_caps, g_compact ? 1 : 3, 0);
    }
    std_toggle(s_caps, "VTOL", "v_vtol_toggle", st_vtol, tw, th);
    std_toggle(s_caps, "GEAR", "v_toggle_landing_system", st_gear, tw, th);
    std_toggle(s_caps, "GSAF", "v_ifcs_toggle_gforce_safety", st_gsafe, tw, th);
    lv_obj_t *gap = ui_box(s_caps);
    lv_obj_set_size(gap, 1, tight ? (g_compact ? 3 : 6) : (g_compact ? 6 : 14));
    std_toggle(s_caps, "CPLD", "v_ifcs_vector_decoupling_toggle", st_coupled, tw, th);
    std_toggle(s_caps, "ESP", "v_ifcs_toggle_esp", st_esp, tw, th);
    std_toggle(s_caps, "LOCK", "v_weapon_gimbals_state_toggle", st_gimbal, tw, th);
    lv_obj_t *gap2 = ui_box(s_caps);
    lv_obj_set_size(gap2, 1, tight ? (g_compact ? 3 : 6) : (g_compact ? 6 : 14));
    std_toggle(s_caps, "LIGHT", "v_lights", st_lights, tw, th);
    std_toggle(s_caps, "MODE", "v_master_mode_cycle", st_scm, tw, th);

    build_page();
}

static void origin_after_page(void) {
    page_title_set();
    lv_obj_update_layout(s_actions);   // on a screen just built its height isn't worked out yet
    int bh = lv_obj_get_height(s_actions);
    int bw = g_compact ? 70 : 104;
    for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
        lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
        lv_obj_set_size(b, bw, bh);
    }
    if (T->variant == VT_VAR_AOPOA) {
        // San'tok.yai buttons: dark, outlined in lime, like HAIL.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 2, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0xA8D840), 0);
        }
    }
    if (T->variant == VT_VAR_ESPR) {
        // Stinger buttons: dusky, outlined in periwinkle, like HAIL.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 3, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0x7A9AF0), 0);
        }
    }
    if (T->variant == VT_VAR_CRUS) {
        // Intrepid buttons: dark with a thin steel-blue outline, like HAIL.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 3, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0x5A78B8), 0);
        }
    }
    if (T->variant == VT_VAR_GREYS) {
        // Basher buttons: square, green outlined, like the NO TARGET / READY TO SCAN boxes.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 0, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0x6CC85C), 0);
        }
    }
    if (T->variant == VT_VAR_VANDUUL) {
        // Scythe buttons: violet outlined.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 3, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0x9F84FF), 0);
        }
    }
    if (T->variant == VT_VAR_TUMBRIL) {
        // Cyclone buttons: dark with a cyan outline, like the HAIL tags.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 2, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0x4FD8F0), 0);
        }
    }
    if (T->variant == VT_VAR_RSIZ) {
        // Zeus buttons: dark with a lavender outline, like HAIL.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 3, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0xB8B4F2), 0);
        }
    }
    if (T->variant == VT_VAR_RSI) {
        // Skylark buttons: dark with a white outline, like the HAIL tags.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 3, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0xC8CED4), 0);
        }
    }
    if (T->variant == VT_VAR_MIRAI) {
        // Guardian buttons: magenta outlined, like HAIL.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 2, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0xFF4FB8), 0);
        }
    }
    if (T->variant == VT_VAR_MISC) {
        // Starlight buttons: teal outlined with teal text, like HAIL.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 3, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0x46D1AE), 0);
        }
    }
    if (T->variant == VT_VAR_KRUGER) {
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++)
            lv_obj_set_style_radius(lv_obj_get_child(s_actions, (int32_t)i), LV_RADIUS_CIRCLE, 0);
    }
    if (T->variant == VT_VAR_GATAC) {
        // Syulen buttons: violet outlined with cyan text, like HAIL.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 3, 0);
            lv_obj_set_style_border_width(b, 1, 0);
            lv_obj_set_style_border_color(b, C(0xA984FF), 0);
        }
    }
    if (T->variant == VT_VAR_CNOU) {
        // Nomad buttons: a dark grey slab with a white bar at each end, as on READY TO SCAN.
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            lv_obj_set_style_radius(b, 0, 0);
            lv_obj_set_style_border_side(b, LV_BORDER_SIDE_LEFT | LV_BORDER_SIDE_RIGHT, 0);
            lv_obj_set_style_border_width(b, 2, 0);
            lv_obj_set_style_border_color(b, C(0xE6EEEE), 0);
        }
    }
}

static bool s_hdg_hidden;

static void fit_hdg_spd(void) {
    // Heading and speed share a small slot. The text steps down to fit; if the speed is still too
    // long (quantum travel), the heading steps aside until there is room again.
    if (!s_origin_spd || !s_origin_hdg) return;
    lv_obj_t *row = lv_obj_get_parent(s_origin_spd);
    lv_obj_remove_flag(s_origin_hdg, LV_OBJ_FLAG_HIDDEN);
    ui_fit_row(row);
    lv_obj_update_layout(row);
    bool over = lv_obj_get_scroll_right(row) > 1 || lv_obj_get_scroll_left(row) > 1 || lv_obj_get_scroll_bottom(row) > 1;
    if (over) lv_obj_add_flag(s_origin_hdg, LV_OBJ_FLAG_HIDDEN);
    s_hdg_hidden = over;
    if (over) ui_fit_row(row);
}

static void update_origin(void) {
    char b[32];
    float v;
    if (vmfd_get_f(VF_HEADING, &v)) {
        snprintf(b, sizeof b, "%03.0f\xC2\xB0", fmodf(v + 360.0f, 360.0f));
        ui_set_text(s_origin_hdg, b);
    } else ui_set_text(s_origin_hdg, "---\xC2\xB0");
    if (vmfd_get_f(VF_SPEED, &v)) {
        const char *unit;
        char n[24];
        ui_fmt_speed(n, sizeof n, v, &unit);
        snprintf(b, sizeof b, "%s %s", n, unit);
        const char *cur = s_origin_spd ? lv_label_get_text(s_origin_spd) : NULL;
        bool changed = cur && strlen(cur) != strlen(b);
        ui_set_text(s_origin_spd, b);
        if (changed) fit_hdg_spd();
    } else ui_set_text(s_origin_spd, "");
    for (uint32_t i = 0; s_caps && i < lv_obj_get_child_count(s_caps); i++) {
        lv_obj_t *c = lv_obj_get_child(s_caps, (int32_t)i);
        if (lv_obj_check_type(c, &lv_button_class)) {
            ui_action_btn_update(c);
            if (T->chrome == VT_CHROME_STD) std_toggle_style(c);
        }
    }
}

static void build_overlays(void) {
    lv_obj_t *top = lv_layer_top();
    lv_obj_clean(top);
    s_item = NULL;   // its card went with the layer (a new look shows it no more)
    int ox = 0, ow = g_w, oy = 40, oh = g_h - 90;
    if (g_layout == VMFD_LAYOUT_MFD && s_content) {
        lv_obj_update_layout(s_content);
        lv_area_t a;
        lv_obj_get_coords(s_content, &a);
        ox = a.x1; oy = a.y1; ow = lv_area_get_width(&a); oh = lv_area_get_height(&a);
    }

    s_dead_tint = ui_box(top);
    lv_obj_set_pos(s_dead_tint, ox, oy);
    lv_obj_set_size(s_dead_tint, ow, oh);
    lv_obj_set_style_bg_color(s_dead_tint, C(T->warning), 0);
    lv_obj_set_style_bg_opa(s_dead_tint, LV_OPA_30, 0);
    lv_obj_set_flex_flow(s_dead_tint, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(s_dead_tint, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_row(s_dead_tint, g_compact ? 4 : 8, 0);
    ui_label(s_dead_tint, F.huge, T->warning, "KIA");
    // What the log says killed you, and the readings in the seconds before (from the bridge).
    lv_obj_t *card = s_dead_card = ui_box(s_dead_tint);
    lv_obj_set_size(card, LV_PCT(g_compact ? 94 : 80), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(card, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(card, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_set_style_pad_all(card, g_compact ? 6 : 12, 0);
    lv_obj_set_style_pad_row(card, 3, 0);
    lv_obj_set_style_bg_color(card, C(T->panel), 0);
    lv_obj_set_style_bg_opa(card, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(card, 1, 0);
    lv_obj_set_style_border_color(card, C(T->warning), 0);
    lv_obj_set_style_radius(card, T->radius, 0);
    s_dead_cause = ui_label(card, F.body, T->text, "");
    lv_label_set_long_mode(s_dead_cause, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(s_dead_cause, LV_PCT(100));
    s_dead_where = ui_label(card, F.small, T->dim, "");
    int rows = g_compact ? 2 : 4;
    for (int i = 0; i < 4; i++) {
        s_dead_rows[i] = i < rows ? ui_label(card, F.small, T->text, "") : NULL;
        if (s_dead_rows[i]) lv_label_set_long_mode(s_dead_rows[i], LV_LABEL_LONG_CLIP), lv_obj_set_width(s_dead_rows[i], LV_PCT(100));
    }
    lv_obj_t *hint = ui_label(s_dead_tint, F.small, T->warning, "Tap to dismiss");
    lv_obj_set_style_bg_color(hint, C(T->bg), 0);
    lv_obj_set_style_bg_opa(hint, LV_OPA_COVER, 0);
    lv_obj_set_style_pad_hor(hint, 8, 0);
    lv_obj_set_style_pad_ver(hint, 3, 0);
    // Normally the respawn clears it; a tap does too, in case the game never says so.
    lv_obj_add_flag(s_dead_tint, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(s_dead_tint, dead_tap_cb, LV_EVENT_CLICKED, NULL);
    lv_obj_add_flag(s_dead_tint, LV_OBJ_FLAG_HIDDEN);

    // The crash debrief (from the bridge), over the KIA card.
    s_dbf = ui_box(top);
    lv_obj_set_pos(s_dbf, ox + ow / 20, oy + (g_compact ? 2 : oh / 14));
    lv_obj_set_size(s_dbf, ow * 9 / 10, g_compact ? oh - 4 : oh * 6 / 7);
    lv_obj_set_flex_flow(s_dbf, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_all(s_dbf, g_compact ? 6 : 12, 0);
    lv_obj_set_style_pad_row(s_dbf, g_compact ? 2 : 4, 0);
    lv_obj_set_style_bg_color(s_dbf, C(T->panel), 0);
    lv_obj_set_style_bg_opa(s_dbf, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(s_dbf, 2, 0);
    lv_obj_set_style_border_color(s_dbf, C(T->warning), 0);
    lv_obj_set_style_radius(s_dbf, T->radius, 0);
    s_dbf_at = ui_label(s_dbf, g_compact ? F.body : F.value, T->warning, "");
    lv_label_set_long_mode(s_dbf_at, LV_LABEL_LONG_DOT);
    lv_obj_set_width(s_dbf_at, LV_PCT(100));
    lv_obj_t *cap = ui_label(s_dbf, F.small, T->dim, ui_up("Debrief: the last 20 seconds"));
    s_dbf_graph = ui_box(s_dbf);
    lv_obj_set_width(s_dbf_graph, LV_PCT(100));
    lv_obj_set_flex_grow(s_dbf_graph, 1);
    lv_obj_set_height(s_dbf_graph, 1);
    lv_obj_add_event_cb(s_dbf_graph, dbf_graph_cb, LV_EVENT_DRAW_MAIN, NULL);
    s_dbf_c1 = ui_label(s_dbf, g_compact ? F.small : F.body, T->text, "");
    lv_label_set_long_mode(s_dbf_c1, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(s_dbf_c1, LV_PCT(100));
    s_dbf_c2 = ui_label(s_dbf, F.small, T->text, "");
    lv_label_set_long_mode(s_dbf_c2, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(s_dbf_c2, LV_PCT(100));
    if (g_compact) lv_obj_add_flag(s_dbf_c2, LV_OBJ_FLAG_HIDDEN);   // room for the graph
    if (g_compact) lv_obj_add_flag(cap, LV_OBJ_FLAG_HIDDEN);
    s_dbf_row = ui_label(s_dbf, F.small, T->caution, "");
    lv_label_set_long_mode(s_dbf_row, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(s_dbf_row, LV_PCT(100));
    ui_label(s_dbf, F.small, T->dim, "Tap to close");
    lv_obj_add_flag(s_dbf, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(s_dbf, dbf_tap_cb, LV_EVENT_CLICKED, NULL);
    lv_obj_add_flag(s_dbf, LV_OBJ_FLAG_HIDDEN);

    // The ground warning from the bridge (SINK RATE, PULL UP), over whatever page is showing.
    s_gnd = ui_label(top, F.huge, T->warning, "PULL UP");
    lv_obj_set_style_bg_color(s_gnd, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_gnd, LV_OPA_80, 0);
    lv_obj_set_style_border_width(s_gnd, 3, 0);
    lv_obj_set_style_border_color(s_gnd, C(T->warning), 0);
    lv_obj_set_style_radius(s_gnd, T->radius, 0);
    lv_obj_set_style_pad_hor(s_gnd, 18, 0);
    lv_obj_set_style_pad_ver(s_gnd, 6, 0);
    lv_obj_align(s_gnd, LV_ALIGN_TOP_MID, 0, oy + oh / 3);
    lv_obj_add_flag(s_gnd, LV_OBJ_FLAG_HIDDEN);

    // The arrival title: a place's name across the upper part of the page for a few seconds.
    s_arrive = ui_box(top);
    lv_obj_set_size(s_arrive, ow * 9 / 10, LV_SIZE_CONTENT);
    lv_obj_set_pos(s_arrive, ox + ow / 20, oy + oh / 7);
    lv_obj_set_flex_flow(s_arrive, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(s_arrive, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_ver(s_arrive, g_compact ? 6 : 12, 0);
    lv_obj_set_style_pad_row(s_arrive, 2, 0);
    lv_obj_set_style_bg_color(s_arrive, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_arrive, LV_OPA_COVER, 0);
    s_arrive_oy = oy;
    s_arrive_oh = oh;
    lv_obj_set_style_border_side(s_arrive, LV_BORDER_SIDE_TOP | LV_BORDER_SIDE_BOTTOM, 0);
    lv_obj_set_style_border_width(s_arrive, 2, 0);
    lv_obj_set_style_border_color(s_arrive, C(T->accent), 0);
    lv_obj_remove_flag(s_arrive, LV_OBJ_FLAG_CLICKABLE);
    s_arrive_title = ui_label(s_arrive, F.big, T->text, "");
    lv_label_set_long_mode(s_arrive_title, LV_LABEL_LONG_DOT);
    lv_obj_set_width(s_arrive_title, LV_PCT(100));
    lv_obj_set_style_text_align(s_arrive_title, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_set_style_text_letter_space(s_arrive_title, g_compact ? 2 : 6, 0);
    s_arrive_sub = ui_label(s_arrive, F.label, T->accent, "");
    s_arrive_facts = ui_label(s_arrive, F.small, T->text, "");
    lv_obj_set_width(s_arrive_facts, LV_PCT(100));
    lv_label_set_long_mode(s_arrive_facts, LV_LABEL_LONG_WRAP);
    lv_obj_set_style_text_align(s_arrive_facts, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_add_flag(s_arrive_facts, LV_OBJ_FLAG_HIDDEN);
    // The body, above the name.
    // The body itself, as the NAV globe draws it: its PlanetFab map when there is one, else its
    // drawn surface (not a plain ball).
    int ds = (g_compact ? oh / 5 : oh / 4);
    s_arrive_disc = ui_planet(s_arrive, ds, 0);
    lv_obj_remove_flag(s_arrive_disc, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_move_to_index(s_arrive_disc, 0);
    lv_obj_add_flag(s_arrive_disc, LV_OBJ_FLAG_HIDDEN);
    s_arrive_ds = ds;
    s_arrive_pic = lv_image_create(s_arrive);
    lv_obj_remove_flag(s_arrive_pic, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_move_to_index(s_arrive_pic, 0);
    lv_obj_add_flag(s_arrive_pic, LV_OBJ_FLAG_HIDDEN);
    // The local time there, under the place's photo.
    s_arrive_time = ui_label(s_arrive, F.label, T->accent, "");
    lv_obj_set_width(s_arrive_time, LV_PCT(100));
    lv_obj_set_style_text_align(s_arrive_time, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_remove_flag(s_arrive_time, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_move_to_index(s_arrive_time, 1);
    lv_obj_add_flag(s_arrive_time, LV_OBJ_FLAG_HIDDEN);
    // A rebuild (a page or theme change) while a title is up shows it again.
    if (s_arrive_until && (int32_t)(s_arrive_until - vmfd_millis()) > 300) {
        ui_set_text(s_arrive_title, s_arrive_t);
        lv_obj_set_style_text_font(s_arrive_title, strlen(s_arrive_t) > 16 ? F.value : F.big, 0);
        ui_set_text(s_arrive_sub, s_arrive_s);
        ui_set_text(s_arrive_facts, s_arrive_f);
        if (s_arrive_f[0]) lv_obj_remove_flag(s_arrive_facts, LV_OBJ_FLAG_HIDDEN);
        if (s_arrive_body[0]) lv_obj_remove_flag(s_arrive_disc, LV_OBJ_FLAG_HIDDEN);
        arrive_photo();
        arrive_place();
    } else {
        lv_obj_add_flag(s_arrive, LV_OBJ_FLAG_HIDDEN);
    }

    s_overlay = ui_box(top);
    lv_obj_set_size(s_overlay, ow * 4 / 5, LV_SIZE_CONTENT);
    lv_obj_set_pos(s_overlay, ox + ow / 10, oy + oh / 4);
    lv_obj_set_flex_flow(s_overlay, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(s_overlay, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_all(s_overlay, g_compact ? 10 : 18, 0);
    lv_obj_set_style_pad_row(s_overlay, 8, 0);
    lv_obj_set_style_bg_color(s_overlay, C(T->panel), 0);
    lv_obj_set_style_bg_opa(s_overlay, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(s_overlay, 2, 0);
    lv_obj_set_style_border_color(s_overlay, C(T->accent), 0);
    lv_obj_set_style_radius(s_overlay, T->radius, 0);
    s_overlay_title = ui_label(s_overlay, F.value, T->accent, "");
    s_overlay_text = ui_label(s_overlay, F.body, T->text, "");
    lv_label_set_long_mode(s_overlay_text, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(s_overlay_text, LV_PCT(100));
    lv_obj_set_style_text_align(s_overlay_text, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_add_flag(s_overlay, LV_OBJ_FLAG_HIDDEN);

    s_toast = ui_box(top);
    lv_obj_set_size(s_toast, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_align(s_toast, LV_ALIGN_BOTTOM_MID, 0, -(g_layout == VMFD_LAYOUT_MFD ? s_strip_h + 8 : 70));
    lv_obj_set_style_pad_hor(s_toast, 14, 0);
    lv_obj_set_style_pad_ver(s_toast, 6, 0);
    lv_obj_set_style_radius(s_toast, T->radius, 0);
    lv_obj_set_style_bg_opa(s_toast, LV_OPA_COVER, 0);
    ui_label(s_toast, F.body, T->on_accent, "");
    lv_obj_add_flag(s_toast, LV_OBJ_FLAG_HIDDEN);
}

void ui_rebuild(void) {
    T = vmfd_theme_at(s_theme);
    s_content_w0 = 0;  // set again by a layout with a column of page buttons
    s_act_x0 = -1;
    pick_fonts();
    if (s_toast_timer) { lv_timer_delete(s_toast_timer); s_toast_timer = NULL; }
    lv_obj_t *scr = lv_screen_active();
    lv_obj_clean(scr);
    lv_obj_remove_flag(scr, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_style_bg_color(scr, C(T->bg), 0);
    lv_obj_set_style_bg_opa(scr, LV_OPA_COVER, 0);
    lv_obj_set_style_text_color(scr, C(T->text), 0);
    s_root = scr;
    s_content_h0 = 0;
    s_content = s_rail = s_actions = s_top_name = s_top_badge = s_top_page = s_top_link = s_top_clock = NULL;
    // StarTrip's big page title belongs to the screen just cleared: a theme without it must not
    // write to it (the 7" crashed going from StarTrip on foot to the ship maker's theme).
    s_trip_title = s_trip_bar = s_trip_row = s_trip_cap = NULL;
    s_title_w = 0;
    s_caps = s_origin_title = s_origin_hdg = s_origin_spd = s_picker = s_std_band = NULL;
    memset(s_strip_lamps, 0, sizeof s_strip_lamps);
    s_on_foot = foot_now();
    s_ground = !s_on_foot && ui_ground_vehicle();
    // On foot without the bridge choosing pages, leave a ship page for the first on-foot one.
    if (s_on_foot && !page_fits(s_page) && (!s_director || !g_settings.auto_page)) s_page = FOOT_PAGES[0];
    if (s_ground && !page_fits(s_page)) s_page = PG_FLT;   // the Drive page
    lv_obj_set_style_bg_grad_dir(scr, LV_GRAD_DIR_NONE, 0);
    if (g_layout == VMFD_LAYOUT_MFD && T->chrome == VT_CHROME_ORIGIN) build_mfd_origin(scr);
    else if (g_layout == VMFD_LAYOUT_MFD && T->chrome == VT_CHROME_STD) build_mfd_std(scr);
    else if (g_layout == VMFD_LAYOUT_MFD) build_mfd(scr);
    else if (g_layout == VMFD_LAYOUT_GAUGE) gauge_build(scr);
    else if (g_layout == VMFD_LAYOUT_BUTTONS) buttons_build(scr);
    else panel_build(scr);
    // A ship maker's frame keeps its shape on foot, but its lamps go dark and blank.
    if (s_on_foot)
        for (int i = 0; i < 10; i++)
            if (s_strip_lamps[i]) lv_obj_add_flag(s_strip_lamps[i], LV_OBJ_FLAG_HIDDEN);
    squeeze_caps();
    if (T->flags & VT_FLAG_SCAN) scanlines(scr);
    build_overlays();
    fx_build(g_layout == VMFD_LAYOUT_MFD ? s_content : NULL);
    land_build(g_layout == VMFD_LAYOUT_MFD ? s_content : NULL);
    ui_fit_all(scr);
    ui_fit_all(lv_layer_top());
}

// Short screens (480x272): a game-style rail of toggles taller than its box gives up height evenly
// across its buttons (and its gaps) until it fits.
static void squeeze_col(lv_obj_t *col) {
    if (!col || lv_obj_get_style_flex_flow(col, 0) != LV_FLEX_FLOW_COLUMN) return;
    for (int round = 0; round < 6; round++) {
        lv_obj_update_layout(col);
        int over = lv_obj_get_scroll_bottom(col);
        if (over <= 0) return;
        if (round == 0 && lv_obj_get_style_pad_row(col, 0) > 2) lv_obj_set_style_pad_row(col, 2, 0);
        int n = (int)lv_obj_get_child_count(col);
        if (n == 0) return;
        int per = (over + n - 1) / n + 1;
        for (int i = 0; i < n; i++) {
            lv_obj_t *c = lv_obj_get_child(col, i);
            int h = lv_obj_get_height(c);
            int nh = h - per;
            if (nh < (lv_obj_get_width(c) > 4 ? 11 : 1)) nh = lv_obj_get_width(c) > 4 ? 11 : 1;
            lv_obj_set_height(c, nh);
        }
    }
}

static void squeeze_caps(void) {
    if (g_h >= 400) return;  // only short screens need it
    squeeze_col(s_caps);
}

// ---- Updates ------------------------------------------------------------------------------------

static void update_chrome(void) {
    const char *code = vmfd_get_s(VF_VEH_MAKER_CODE);
    const char *name = vmfd_get_s(VF_VEH_NAME);
    bool veh = vmfd_b(VF_VEH_PRESENT);
    if (s_top_badge) ui_set_text(lv_obj_get_child(s_top_badge, 0), code ? code : (veh ? "VEH" : vmfd_i(VF_LOCOMOTION, 0) == 2 ? "EVA" : "ON FOOT"));
    const char *player = vmfd_get_s(VF_PLAYER);
    if (s_top_name) ui_set_text(s_top_name, name ? ui_up(name) : (player ? player : ""));

    int64_t ms;
    char clock[16] = "--:--:--";
    if (vmfd_get_l(VF_GAME_TIME_MS, &ms)) {
        long long s = ms / 1000;
        snprintf(clock, sizeof clock, "%02lld:%02lld:%02lld", (s / 3600) % 24, (s / 60) % 60, s % 60);
    }
    if (s_top_clock) ui_set_text(s_top_clock, clock);

    vmfd_link_t link = vmfd_link();
    if (s_top_link) {
        const char *t = "LIVE";
        int sev = SEV_GOOD;
        switch (link) {
            case VMFD_LINK_NO_BRIDGE: t = "NO BRIDGE"; sev = SEV_WARNING; break;
            case VMFD_LINK_NO_GAME: t = "NO GAME"; sev = SEV_CAUTION; break;
            case VMFD_LINK_CONNECTING: t = "CONNECT"; sev = SEV_CAUTION; break;
            case VMFD_LINK_STALE: t = "STALE"; sev = SEV_CAUTION; break;
            case VMFD_LINK_REJECTED: t = "PASS?"; sev = SEV_WARNING; break;
            default:
                if (vmfd_i(VF_REC_STATE, 0) >= 2) { t = "REPLAY"; sev = SEV_CAUTION; }
                // At the game's menu or loading screen: nothing worth a pill (it read like a button).
                else if (vmfd_i(VF_GAME_STATE, 3) != 3) t = NULL;
                break;
        }
        if (t) {
            ui_chip_set(s_top_link, t, sev);
            lv_obj_remove_flag(s_top_link, LV_OBJ_FLAG_HIDDEN);
        } else {
            lv_obj_add_flag(s_top_link, LV_OBJ_FLAG_HIDDEN);
        }
    }

    // Overlay card.
    const char *title = NULL, *text = NULL;
    switch (link) {
        case VMFD_LINK_NO_BRIDGE: title = "WAITING FOR BRIDGE"; text = vmfd_board_link_hint(); break;
        case VMFD_LINK_NO_GAME: title = "NO GAME"; text = "Start Star Citizen and turn on Game Telemetry in Options > Comms, FOIP, VR & Head Tracking."; break;
        case VMFD_LINK_CONNECTING: title = "CONNECTING"; text = "Waiting for the game..."; break;
        case VMFD_LINK_REJECTED: title = "PASSPHRASE REJECTED"; text = "Copy the Game Telemetry Passphrase again in the game options, then restart the bridge."; break;
        default: break;
    }
    bool on_settings = g_layout == VMFD_LAYOUT_MFD && s_page == PG_SET;
    if (s_overlay) {
        if (title && !on_settings) {
            ui_set_text(s_overlay_title, title);
            ui_set_text(s_overlay_text, text);
            lv_obj_remove_flag(s_overlay, LV_OBJ_FLAG_HIDDEN);
        } else {
            lv_obj_add_flag(s_overlay, LV_OBJ_FLAG_HIDDEN);
        }
    }
    if (s_dead_tint) {
        if (s_dead && link == VMFD_LINK_LIVE) {
            lv_obj_remove_flag(s_dead_tint, LV_OBJ_FLAG_HIDDEN);
            death_recap();
        } else {
            lv_obj_add_flag(s_dead_tint, LV_OBJ_FLAG_HIDDEN);
        }
    }
    arrival_title(link == VMFD_LINK_LIVE && !s_dead);
    debrief_card(link == VMFD_LINK_LIVE);
    session_card();
    refinery_ask();
    if (s_gnd) {
        int w = vmfd_i(VF_GND_WARN, 0);
        bool show_it = link == VMFD_LINK_LIVE && !s_dead && w >= 2 && vmfd_b(VF_VEH_PRESENT) && !vmfd_b(VF_LANDED);
        if (show_it) {
            uint32_t now = vmfd_millis();
            ui_set_text(s_gnd, w >= 3 ? "PULL UP" : "SINK RATE");
            uint32_t col = w >= 3 ? T->warning : T->caution;
            lv_obj_set_style_border_color(s_gnd, C(col), 0);
            ui_set_color(s_gnd, (now / 300) & 1 ? T->text : col);
            lv_obj_remove_flag(s_gnd, LV_OBJ_FLAG_HIDDEN);
            if ((int32_t)(now - s_gnd_next_snd) >= 0) {
                vmfd_audio_play(w >= 3 ? VMFD_SND_WARNING : VMFD_SND_CAUTION);
                s_gnd_next_snd = now + (w >= 3 ? 900 : 1800);
            }
        } else {
            lv_obj_add_flag(s_gnd, LV_OBJ_FLAG_HIDDEN);
        }
    }
    if (g_layout == VMFD_LAYOUT_MFD)
        for (int i = 0; i < 10; i++) if (s_strip_lamps[i]) ui_lamp_update(s_strip_lamps[i]);
}

// Following what you're doing, after Starglance's flight phases: on foot, quantum, combat (held
// 20 s after the last hit, missile or major shield warning), an operator mode, or flying. The page
// changes only when the phase does, so a page picked by hand stays until something happens.
static int s_last_phase = -1;
static uint32_t s_combat_until;

static int flight_phase(void) {
    int op = vmfd_i(VF_OP_MODE, 0), loco = vmfd_i(VF_LOCOMOTION, 0);
    int hit = vmfd_i(VF_ANN_HIT, 0), misl = vmfd_i(VF_ANN_MISL, 0), shld = vmfd_i(VF_ANN_SHLD, 0);
    uint32_t now = vmfd_millis();
    if (hit >= 3 || misl >= 3 || shld >= 5) s_combat_until = now + 20000;
    int qt = vmfd_i(VF_QT_STATE, 0);
    if (loco == 1 || loco == 2) return PG_SELF;
    if (qt == 3 || qt == 4 || op == 8) return PG_QT;
    if ((int32_t)(s_combat_until - now) > 0) return PG_CMBT;
    if (op == 6 || op == 7 || op == 9 || op == 11) return PG_OPS;
    if (op == 3 || op == 4 || op == 5) return PG_WPN;
    if (op == 2) return PG_FLT;
    return -1;
}


static void auto_page(void) {
    // Pages follow the situation from the bridge, which sees every panel and never gives two the
    // same page. A panel switching by itself on the seat mode put every panel on the same page,
    // so it no longer does.
    (void)s_director;
    return;
    if (!g_settings.auto_page || g_layout != VMFD_LAYOUT_MFD || s_forced_theme >= 0) return;
    int phase = flight_phase();
    if (phase == s_last_phase) return;
    bool first = s_last_phase < 0 && s_last_op < 0;
    s_last_phase = phase;
    s_last_op = 0;
    if (first || s_page == PG_SET) return;
    if (phase >= 0 && phase != s_page) vmfd_ui_show_page(phase);
}

static uint32_t s_last_update;

// ---- Threat stripe ----------------------------------------------------------------------------
// A hazard stripe along the top of the screen on every page and layout while the threat level is
// Alert (amber) or Danger (red), and a tone each time the level rises (never as it falls).

static lv_obj_t *s_stripe;
static int s_threat_shown = -1, s_threat_prev;

static void stripe_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int h = lv_area_get_height(&a);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = lv_color_hex(0x000000);
    l.width = h;
    l.opa = LV_OPA_80;
    for (int x = a.x1 - 2 * h; x < a.x2 + 2 * h; x += 3 * h) {
        l.p1.x = x; l.p1.y = a.y2;
        l.p2.x = x + h; l.p2.y = a.y1;
        lv_draw_line(layer, &l);
    }
}

// A Geiger counter: random ticks, more of them the stronger the radiation (main panels only, so a
// wall of side panels doesn't rattle).
static void geiger_tick(void) {
    static uint32_t next;
    if (g_layout != VMFD_LAYOUT_MFD || !g_settings.volume) return;
    float r;
    if (!vmfd_get_f(VF_RADIATION, &r) || r < 0.05f) return;
    uint32_t now = vmfd_millis();
    if ((int32_t)(now - next) < 0) return;
    vmfd_audio_play(VMFD_SND_TICK);
    // Ticks a second: about 1 at the faintest to 30 in a strong field; the gaps are random.
    float rate = 1.0f + r * 20.0f;
    if (rate > 30) rate = 30;
    float u = (float)((now * 2654435761u) >> 8 & 0xFFFF) / 65536.0f;
    next = now + (uint32_t)(-logf(1.0f - u * 0.98f) * 1000.0f / rate);
}

static void threat_tick(void) {
    int32_t lv = 0;
    int lvl = vmfd_get_i(VF_THREAT_LEVEL, &lv) ? (int)lv : 0;
    if (lvl < 0 || lvl > 2) lvl = 0;
    if (lvl > s_threat_prev) vmfd_audio_play(lvl == 2 ? VMFD_SND_WARNING : VMFD_SND_CAUTION);
    s_threat_prev = lvl;
    if (!s_stripe || !lv_obj_is_valid(s_stripe)) {
        s_stripe = lv_obj_create(lv_layer_top());
        lv_obj_remove_style_all(s_stripe);
        lv_obj_set_size(s_stripe, LV_PCT(100), g_h >= 600 ? 10 : 6);
        lv_obj_set_pos(s_stripe, 0, 0);
        lv_obj_set_style_bg_opa(s_stripe, LV_OPA_COVER, 0);
        lv_obj_remove_flag(s_stripe, LV_OBJ_FLAG_CLICKABLE);
        lv_obj_add_event_cb(s_stripe, stripe_draw_cb, LV_EVENT_DRAW_MAIN_END, NULL);
        s_threat_shown = -1;
    }
    if (lvl == s_threat_shown) return;
    s_threat_shown = lvl;
    if (lvl == 0) lv_obj_add_flag(s_stripe, LV_OBJ_FLAG_HIDDEN);
    else {
        lv_obj_set_style_bg_color(s_stripe, lv_color_hex(lvl == 2 ? T->warning : T->caution), 0);
        lv_obj_remove_flag(s_stripe, LV_OBJ_FLAG_HIDDEN);
        lv_obj_move_foreground(s_stripe);
    }
}

void vmfd_ui_tick(void) {
    {
        static uint32_t last_hook;
        if (vmfd_millis() - last_hook > 2000) { last_hook = vmfd_millis(); fulltext_hook(); }
        static uint32_t last_grow;
        if (s_content && vmfd_millis() - last_grow > 1000) { last_grow = vmfd_millis(); grow_cut_lines(s_content); }
    }
    // The theme setting changed (here or from the app): tell the app.
    {
        static int told = -1;
        if (told != g_settings.theme) { told = g_settings.theme; vmfd_send_theme(g_settings.theme); }
    }
    int want = desired_theme();
    // Getting in or out of a vehicle: rebuild once it has held for 1.5 s, so a seat change
    // or a moment's gap in telemetry doesn't rebuild the screen over and over.
    bool foot = foot_now(), refoot = false;
    if (foot != s_on_foot) {
        if (!s_foot_since) s_foot_since = vmfd_millis() | 1;
        else if (vmfd_millis() - s_foot_since > 1500) refoot = true;
    } else s_foot_since = 0;
    // Getting into a ground vehicle or out of one, held 1.5 s the same way.
    bool ground = !foot && ui_ground_vehicle();
    if (ground != s_ground) {
        if (!s_ground_since) s_ground_since = vmfd_millis() | 1;
        else if (vmfd_millis() - s_ground_since > 1500) refoot = true;
    } else s_ground_since = 0;
    // The radio page is always in the list (its Play button starts the radio); the bridge shows it
    // when the radio starts.
    if (want != s_theme || refoot) {
        s_theme = want;
        s_foot_since = 0;
        s_ground_since = 0;
        ui_rebuild();
    }
    fx_tick();
    vmfd_models_check();
    uint32_t now = vmfd_millis();
    if (now - s_last_update < 33) return;  // 30 updates a second, as often as the bridge sends
    s_last_update = now;
    threat_tick();
    geiger_tick();
    more_tick();
    land_tick(s_page);
    item_tick();
    ui_updates_tick();
    auto_page();
    {
        // Your own page made, changed to none or removed in the app: the page list follows.
        static int was = -1;
        int now_mine = ui_mine_present();
        if (was >= 0 && now_mine != was) {
            if (!now_mine && s_page == PG_MINE) s_page = PG_FLT;
            ui_rebuild_soon();
        }
        was = now_mine;
    }
    // Your own theme from the app's Theme designer: taken in whenever it changes; a panel showing
    // it (or its Settings page, which lists it) is rebuilt.
    {
        static int32_t seen = -1;
        int32_t rev = vmfd_i(VF_UTHEME_REV, -1);
        if (rev == 0 && seen != 0) {
            // Deleted in the app: panels showing it go back to their maker's theme.
            seen = 0;
            if (vmfd_user_theme_ready()) {
                vmfd_user_theme_clear();
                ui_rebuild_soon();
            }
        } else if (rev > 0 && rev != seen) {
            seen = rev;
            if (vmfd_user_theme_set(vmfd_get_s(VF_UTHEME_NAME), vmfd_get_s(VF_UTHEME_C1), vmfd_get_s(VF_UTHEME_C2),
                                    vmfd_get_s(VF_UTHEME_STYLE)) == 0 &&
                (s_theme == vmfd_user_theme_index() || desired_theme() == vmfd_user_theme_index() || s_page == PG_SET))
                ui_rebuild_soon();
        }
    }
    update_chrome();
    if (g_layout == VMFD_LAYOUT_MFD) {
        if (T->chrome == VT_CHROME_ORIGIN || T->chrome == VT_CHROME_STD) update_origin();
        if (s_page != PG_SET) pages_update(s_page);
        for (uint32_t i = 0; s_actions && i < lv_obj_get_child_count(s_actions); i++) {
            lv_obj_t *b = lv_obj_get_child(s_actions, (int32_t)i);
            if (lv_obj_check_type(b, &lv_button_class) && lv_obj_get_user_data(b)) ui_action_btn_update(b);
        }
    } else if (g_layout == VMFD_LAYOUT_GAUGE) {
        gauge_update();
    } else if (g_layout == VMFD_LAYOUT_BUTTONS) {
        buttons_tick();
    } else {
        panel_update();
    }
}

// ---- Init and test hooks ------------------------------------------------------------------------

// ---- The panel's role ------------------------------------------------------------------------------

static vmfd_layout_t s_board_layout = VMFD_LAYOUT_MFD;
void vmfd_ui_set_board_layout(vmfd_layout_t layout) { s_board_layout = layout; }
int ui_board_layout(void) { return (int)s_board_layout; }

// A main panel on a screen taller than wide: page columns stack instead of standing side by side.
bool ui_portrait(void) { return g_layout == VMFD_LAYOUT_MFD && g_h > g_w * 115 / 100; }

// Once a page is built: each stacked column full width (the pages size their columns for a row,
// as thin strips beside each other), sharing the height as they shared the width.
void ui_portrait_fix(lv_obj_t *root) {
    if (!root || !ui_portrait()) return;
    uint32_t n = lv_obj_get_child_count(root);
    bool stacked = lv_obj_has_flag(root, LV_OBJ_FLAG_USER_1);
    for (uint32_t i = 0; i < n; i++) {
        lv_obj_t *c = lv_obj_get_child(root, (int32_t)i);
        if (stacked) {
            lv_obj_set_width(c, LV_PCT(100));
            if (lv_obj_get_style_flex_grow(c, 0) == 0) lv_obj_set_flex_grow(c, 1);
        }
        ui_portrait_fix(c);
    }
}

vmfd_layout_t vmfd_role_layout(uint8_t role, vmfd_layout_t board) {
    switch (role) {
        case 1: return VMFD_LAYOUT_MFD;
        case 2: return VMFD_LAYOUT_PANEL;
        case 3: return VMFD_LAYOUT_BUTTONS;
        default: return board;
    }
}

// What the bridge is told the panel is: a button box gets what a side panel gets.
uint8_t vmfd_layout_kind(vmfd_layout_t layout) { return (uint8_t)(layout == VMFD_LAYOUT_BUTTONS ? VMFD_LAYOUT_PANEL : layout); }

static lv_obj_t *s_role_menu;
static void rebuild_async(void *u) { (void)u; ui_rebuild(); }
void ui_rebuild_soon(void) { lv_async_call(rebuild_async, NULL); }
// Defaults for boards (and the simulator) that never turn.
__attribute__((weak)) bool vmfd_board_native_portrait(void) { return false; }
__attribute__((weak)) bool vmfd_board_turned(void) { return false; }
__attribute__((weak)) void vmfd_board_restart(void) {}

bool vmfd_wants_turn(const vmfd_settings_t *s, int board_layout, bool native_portrait, bool square) {
    if (square || !s || s->version != 3) return false;
    // A main panel is always landscape (its frames are drawn for a wide screen); the Screen choice
    // is for side panels and button boxes.
    if (vmfd_role_layout(s->reserved[4], (vmfd_layout_t)board_layout) == VMFD_LAYOUT_MFD) return native_portrait;
    switch (s->reserved[5]) {
        case 1: return native_portrait;    // landscape
        case 2: return !native_portrait;   // portrait
        default: return native_portrait && vmfd_role_layout(s->reserved[4], (vmfd_layout_t)board_layout) == VMFD_LAYOUT_MFD;
    }
}

static void role_pick_cb(lv_event_t *e) {
    int role = (int)(intptr_t)lv_event_get_user_data(e);
    if (s_role_menu) { lv_obj_delete_async(s_role_menu); s_role_menu = NULL; }
    if (role < 0) return;
    g_settings.reserved[4] = (uint8_t)role;
    ui_save_settings();
    vmfd_layout_t eff = vmfd_role_layout((uint8_t)role, s_board_layout);
    // The screen turned for this role (an upright board as a main panel, on Screen: auto): a restart.
    if (vmfd_wants_turn(&g_settings, s_board_layout, vmfd_board_native_portrait(), g_w == g_h) != vmfd_board_turned()) {
        vmfd_board_restart();
        return;
    }
    if (eff == g_layout) return;
    g_layout = eff;
    int count = 0;
    const uint16_t *subs = vmfd_ui_subscriptions(eff, &count);
    vmfd_proto_set_kind(vmfd_layout_kind(eff), subs, count);
    lv_async_call(rebuild_async, NULL);   // not while LVGL is still handling this tap
}

// The role picker: main panel (pages), side panel (lamps and switches), or button box.
void ui_role_menu_cb(lv_event_t *e) {
    (void)e;
    if (s_role_menu) { lv_obj_delete_async(s_role_menu); s_role_menu = NULL; return; }
    s_role_menu = ui_box(lv_layer_top());
    lv_obj_add_flag(s_role_menu, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_size(s_role_menu, g_w, g_h);
    lv_obj_set_style_bg_color(s_role_menu, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_role_menu, LV_OPA_90, 0);
    lv_obj_set_flex_flow(s_role_menu, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(s_role_menu, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_row(s_role_menu, g_compact ? 4 : 8, 0);
    ui_label(s_role_menu, F.value, T->text, ui_up("Use this panel as"));
    static const char *names[4] = {"Board default", "Main panel (pages)", "Side panel (lamps, switches)", "Button box"};
    int cur = g_settings.reserved[4] > 3 ? 0 : g_settings.reserved[4];
    int bw = g_w * 3 / 4, bh = g_compact ? 32 : 44;
    for (int i = 0; i < 4; i++) {
        lv_obj_t *b = ui_nav_btn(s_role_menu, names[i], role_pick_cb, (void *)(intptr_t)i, i == cur);
        lv_obj_set_size(b, bw, bh);
    }
    lv_obj_t *x = ui_nav_btn(s_role_menu, "Cancel", role_pick_cb, (void *)(intptr_t)-1, false);
    lv_obj_set_size(x, bw / 2, bh);
}

const uint16_t *vmfd_ui_subscriptions(vmfd_layout_t layout, int *count) {
    if (layout == VMFD_LAYOUT_PANEL) return panel_subscriptions(count);
    if (layout == VMFD_LAYOUT_GAUGE) return gauge_subscriptions(count);
    *count = 0;
    return NULL;
}

void vmfd_ui_init(vmfd_layout_t layout, int w, int h) {
    g_layout = layout;
    g_w = w;
    g_h = h;
    g_compact = (w < 700 && h < 700);
    memset(&g_settings, 0, sizeof g_settings);
    bool loaded = vmfd_board_load_settings(&g_settings) && g_settings.version == 3;
    if (!loaded) {
        memset(&g_settings, 0, sizeof g_settings);
        g_settings.version = 3;
        g_settings.volume = 60;
        g_settings.effects = 1;
        g_settings.aux_pin = 0;
        g_settings.theme = 0;
        int trip = vmfd_theme_by_code("TRIP");
        g_settings.fallback = (uint8_t)(trip >= 0 ? trip : 0);
        g_settings.reserved[0] = 2;
        g_settings.reserved[2] = 1;
        g_settings.night_auto = 1;
        g_settings.auto_page = 1;
        g_settings.brightness = 80;
    }
    if (g_settings.reserved[0] < 1) {
        // StarTrip became the on-foot theme in 0.7.0: move panels still on the old default (Glass).
        int glass = vmfd_theme_by_code("GLASS"), trip = vmfd_theme_by_code("TRIP");
        if (glass >= 0 && trip >= 0 && g_settings.fallback == glass) g_settings.fallback = (uint8_t)trip;
        g_settings.reserved[0] = 1;
        vmfd_board_save_settings(&g_settings);
    }
    if (g_settings.reserved[0] < 2) {
        // 1.0: the quantum tunnel and arrival cards start on.
        g_settings.reserved[2] = 1;
        g_settings.reserved[0] = 2;
        vmfd_board_save_settings(&g_settings);
    }
    vmfd_board_set_brightness(g_settings.brightness);
    char report[2048] = {0};
    int bad = vmfd_theme_check_all(report, sizeof report);
    if (bad) {
        // A theme with unreadable text is a build error; log it loudly over the link.
        uint8_t p[130];
        p[0] = 0x08;
        size_t n = strlen(report);
        if (n > 120) n = 120;
        p[1] = (uint8_t)n;
        memcpy(p + 2, report, n);
        uint8_t frame[160];
        size_t fl = vmfd_frame_encode(p, n + 2, frame, sizeof frame);
        if (fl) vmfd_port_write(frame, fl);
    }
    s_theme = desired_theme();
    ui_rebuild();
}

int vmfd_theme_count(void) { return VMFD_THEME_COUNT; }
const char *vmfd_theme_name(int i) { return (i >= 0 && i < VMFD_THEME_COUNT) ? vmfd_theme_at(i)->name : ""; }
const char *vmfd_theme_code(int i) { return (i >= 0 && i < VMFD_THEME_COUNT) ? VMFD_THEMES[i].code : ""; }
void vmfd_ui_force_theme(int index) { s_forced_theme = index; }
void vmfd_ui_set_trip_layout(int layout) {
    g_settings.reserved[1] = (uint8_t)(layout >= 0 && layout <= 2 ? layout : 0);
    if (s_root) ui_rebuild();
}
void vmfd_ui_set_trip_mirror(bool on) {
    g_settings.reserved[1] = on ? 1 : 0;
    if (s_root) ui_rebuild();
}
int vmfd_ui_page_count(void) { return PG_COUNT; }
const char *vmfd_ui_page_name(int p) { return (p >= 0 && p < PG_COUNT) ? PAGE_NAMES[p] : ""; }

void vmfd_ui_show_page(int page) {
    if (page < 0 || page >= PG_COUNT || g_layout != VMFD_LAYOUT_MFD) return;
    bool changed = page != s_page;
    s_page = page;
    if (!s_content) return;
    if (s_picker) { lv_obj_delete(s_picker); s_picker = NULL; }
    build_rail();
    build_page();
    vmfd_send_page_shown(PAGE_NAMES[page]);
    if (changed) fx_page_changed(s_content);
}

int ui_current_page(void) { return s_page; }

void vmfd_ui_on_page(const char *name) {
#ifndef VMFD_LV_BUILTIN_MEM
    // The location maps are a view of the star map's page ("show the location map").
    if (!strcmp(name, "PLAN")) {
        shipmap_show_plan();
        if (s_page != PG_MAP || !s_content) vmfd_ui_show_page(PG_MAP);
        else { ui_rebuild_soon(); vmfd_send_page_shown("MAP"); }
        return;
    }
#endif
    for (int i = 0; i < PG_COUNT; i++)
        if (!strcmp(PAGE_NAMES[i], name)) {
            if (i != s_page || !s_content) vmfd_ui_show_page(i);
            else vmfd_send_page_shown(PAGE_NAMES[i]);
            return;
        }
}

void vmfd_ui_on_page_auto(const char *name, const char *why) {
    s_director = true;
    if (!g_settings.auto_page || g_layout != VMFD_LAYOUT_MFD) {
        // Set not to follow: stay, and tell the bridge which page this panel keeps.
        if (s_page >= 0 && s_page < PG_COUNT) vmfd_send_page_shown(PAGE_NAMES[s_page]);
        return;
    }
    if (s_page == PG_SET) {
        vmfd_send_page_shown(PAGE_NAMES[s_page]);  // never pull someone out of Settings
        return;
    }
    vmfd_ui_on_page(name);
    if (why && *why) ui_toast(why, SEV_NONE);
}

int vmfd_theme_check_all(char *report, size_t size) {
    int bad = 0;
    for (int i = 0; i < VMFD_THEME_COUNT; i++) bad += vmfd_theme_check(&VMFD_THEMES[i], report, size);
    return bad;
}
