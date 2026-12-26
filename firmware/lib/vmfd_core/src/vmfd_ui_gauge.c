// StarScreen round instrument (480x480 round screens): one reading at a time on a dial, in the
// theme's colours. Tap for the next instrument, hold for the previous one; the choice is kept.
// The outer ring flashes when a caution or warning lamp comes on.
// A 4 MB board has just 3 MB for all of this: the code that lays pages out is built small there
// (the drawing in vmfd_ui.c and vmfd_ui_planet.c stays fast).
#ifdef VMFD_TIGHT_FLASH
#pragma GCC optimize("Os")
#endif
#include <math.h>
#include <stdio.h>
#include <string.h>

#include "vmfd_ui_int.h"

static const uint16_t SUBS[] = {
    VF_GAME_STATE, VF_GAME_TIME_MS, VF_VEH_PRESENT, VF_VEH_NAME, VF_VEH_MAKER_CODE, VF_PLAYER, VF_LOCOMOTION,
    VF_MASTER_MODE, VF_SPEED, VF_H2_FUEL, VF_QT_FUEL, VF_G_CUR, VF_G_PEAK, VF_ALTITUDE, VF_RADAR_ALT, VF_VSI,
    VF_HEADING, VF_SHIELD_LEVEL, VF_HULL, VF_QT_STATE, VF_QT_SPOOL, VF_QT_DEST, VF_QT_ETA, VF_HP, VF_O2,
    VF_ANN_PWR, VF_ANN_WPN, VF_ANN_THR, VF_ANN_SHLD, VF_ANN_COOL, VF_ANN_QDRV, VF_ANN_RADR, VF_ANN_PROX, VF_ANN_HIT, VF_ANN_MISL,
    VF_THREAT_LEVEL,
};

const uint16_t *gauge_subscriptions(int *count) {
    *count = (int)(sizeof SUBS / sizeof SUBS[0]);
    return SUBS;
}

enum { G_SPEED, G_ALT, G_HDG, G_SHLD, G_HULL, G_FUEL, G_QT, G_G, G_HP, G_COUNT };
static const char *NAMES[G_COUNT] = {"Speed", "Altitude", "Heading", "Shields", "Hull", "Hydrogen", "Quantum", "G load", "Health"};

static lv_obj_t *s_face, *s_ring, *s_arc, *s_scale, *s_title, *s_value, *s_unit, *s_sub, *s_status, *s_dots[G_COUNT];
static lv_obj_t *s_card[4];
static int s_size;

static int gauge_sel(void) { return g_settings.gauge < G_COUNT ? g_settings.gauge : G_SPEED; }

static void show_sel(void);

static void step(int d) {
    g_settings.gauge = (uint8_t)((gauge_sel() + d + G_COUNT) % G_COUNT);
    ui_save_settings();
    show_sel();
    gauge_update();
}

static void face_cb(lv_event_t *e) {
    lv_event_code_t c = lv_event_get_code(e);
    if (c == LV_EVENT_SHORT_CLICKED) step(1);
    else if (c == LV_EVENT_LONG_PRESSED) step(-1);
}

// A dial's span: 270 degrees, open at the bottom (LVGL counts angles clockwise from 3 o'clock).
#define DIAL_START 135
#define DIAL_SPAN 270

void gauge_build(lv_obj_t *scr) {
    s_size = g_w < g_h ? g_w : g_h;
    int sz = s_size;
    lv_obj_set_style_bg_color(scr, C(T->bg), 0);

    // The face: the screen's own circle, so nothing falls outside the round glass.
    s_face = ui_box(scr);
    lv_obj_set_size(s_face, sz, sz);
    lv_obj_center(s_face);
    lv_obj_set_style_radius(s_face, LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_bg_color(s_face, C(T->panel), 0);
    lv_obj_set_style_bg_opa(s_face, LV_OPA_COVER, 0);
    lv_obj_set_style_clip_corner(s_face, true, 0);
    lv_obj_add_flag(s_face, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(s_face, face_cb, LV_EVENT_SHORT_CLICKED, NULL);
    lv_obj_add_event_cb(s_face, face_cb, LV_EVENT_LONG_PRESSED, NULL);

    // Outer ring: the bezel, which flashes with the master caution.
    s_ring = lv_arc_create(s_face);
    lv_obj_set_size(s_ring, sz - 4, sz - 4);
    lv_obj_center(s_ring);
    lv_arc_set_bg_angles(s_ring, 0, 360);
    lv_arc_set_angles(s_ring, 0, 0);
    lv_obj_remove_style(s_ring, NULL, LV_PART_KNOB);
    lv_obj_remove_flag(s_ring, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_style_arc_width(s_ring, sz / 60 + 2, LV_PART_MAIN);
    lv_obj_set_style_arc_color(s_ring, C(T->line), LV_PART_MAIN);

    // Tick marks around the dial.
    int dial = sz * 82 / 100;
    s_scale = lv_scale_create(s_face);
    lv_obj_set_size(s_scale, dial, dial);
    lv_obj_center(s_scale);
    lv_scale_set_mode(s_scale, LV_SCALE_MODE_ROUND_INNER);
    lv_scale_set_angle_range(s_scale, DIAL_SPAN);
    lv_scale_set_rotation(s_scale, DIAL_START);
    lv_scale_set_total_tick_count(s_scale, 28);
    lv_scale_set_major_tick_every(s_scale, 3);
    lv_scale_set_label_show(s_scale, false);
    lv_obj_set_style_length(s_scale, sz / 30, LV_PART_ITEMS);
    lv_obj_set_style_length(s_scale, sz / 18, LV_PART_INDICATOR);
    lv_obj_set_style_line_color(s_scale, C(T->dim), LV_PART_ITEMS);
    lv_obj_set_style_line_color(s_scale, C(T->text), LV_PART_INDICATOR);
    lv_obj_set_style_line_width(s_scale, 2, LV_PART_ITEMS);
    lv_obj_set_style_line_width(s_scale, 3, LV_PART_INDICATOR);
    lv_obj_set_style_arc_width(s_scale, 0, LV_PART_MAIN);
    lv_obj_remove_flag(s_scale, LV_OBJ_FLAG_CLICKABLE);

    // The reading's arc, just inside the bezel.
    s_arc = lv_arc_create(s_face);
    lv_obj_set_size(s_arc, sz * 90 / 100, sz * 90 / 100);
    lv_obj_center(s_arc);
    lv_arc_set_rotation(s_arc, DIAL_START);
    lv_arc_set_bg_angles(s_arc, 0, DIAL_SPAN);
    lv_arc_set_range(s_arc, 0, 1000);
    lv_obj_remove_style(s_arc, NULL, LV_PART_KNOB);
    lv_obj_remove_flag(s_arc, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_style_arc_width(s_arc, sz / 24, LV_PART_MAIN);
    lv_obj_set_style_arc_width(s_arc, sz / 24, LV_PART_INDICATOR);
    lv_obj_set_style_arc_color(s_arc, C(T->panel2), LV_PART_MAIN);
    lv_obj_set_style_arc_rounded(s_arc, T->frame == VT_FRAME_ELBOW, LV_PART_MAIN);
    lv_obj_set_style_arc_rounded(s_arc, T->frame == VT_FRAME_ELBOW, LV_PART_INDICATOR);

    // Readout in the middle.
    lv_obj_t *mid = ui_box(s_face);
    lv_obj_set_size(mid, sz * 62 / 100, LV_SIZE_CONTENT);
    lv_obj_center(mid);
    lv_obj_set_flex_flow(mid, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(mid, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_row(mid, 2, 0);
    lv_obj_remove_flag(mid, LV_OBJ_FLAG_CLICKABLE);
    int big = sz >= 400;
    s_title = ui_label(mid, ui_font_px(big ? 24 : 16), T->dim, "");
    // The reading: the largest face, drawn half as big again (LVGL's fonts stop at 48 px).
    s_value = ui_label(mid, ui_font_px(big ? 48 : 32), T->text, "--");
    if (big) {
        lv_obj_set_style_transform_scale(s_value, 400, 0);  // 256 = 1:1
        lv_obj_set_style_transform_pivot_x(s_value, LV_PCT(50), 0);
        lv_obj_set_style_transform_pivot_y(s_value, LV_PCT(50), 0);
        lv_obj_set_style_margin_ver(s_value, sz / 18, 0);
    }
    s_unit = ui_label(mid, ui_font_px(big ? 20 : 14), T->dim, "");
    s_sub = ui_label(mid, ui_font_px(big ? 16 : 12), T->dim, "");
    lv_obj_set_style_text_align(s_sub, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_set_width(s_sub, LV_PCT(100));
    lv_label_set_long_mode(s_sub, LV_LABEL_LONG_DOT);
    lv_obj_set_height(s_sub, lv_font_get_line_height(lv_obj_get_style_text_font(s_sub, 0)));

    // Compass points, shown with the heading.
    static const char *pts[4] = {"N", "E", "S", "W"};
    for (int i = 0; i < 4; i++) {
        s_card[i] = ui_label(s_face, ui_font_px(sz >= 400 ? 24 : 14), i == 0 ? T->accent : T->dim, pts[i]);
        int r = sz * 34 / 100;
        lv_obj_align(s_card[i], LV_ALIGN_CENTER, i == 1 ? r : i == 3 ? -r : 0, i == 0 ? -r : i == 2 ? r : 0);
    }

    // Link state at the top, page dots in the dial's open bottom.
    s_status = ui_label(s_face, F.small, T->caution, "");
    lv_obj_align(s_status, LV_ALIGN_TOP_MID, 0, sz / 9);
    lv_obj_t *dots = ui_row(s_face, 6);
    lv_obj_set_size(dots, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_align(dots, LV_ALIGN_BOTTOM_MID, 0, -sz / 14);
    lv_obj_remove_flag(dots, LV_OBJ_FLAG_CLICKABLE);
    for (int i = 0; i < G_COUNT; i++) {
        s_dots[i] = ui_box(dots);
        lv_obj_set_size(s_dots[i], 8, 8);
        lv_obj_set_style_radius(s_dots[i], LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_bg_opa(s_dots[i], LV_OPA_COVER, 0);
        lv_obj_remove_flag(s_dots[i], LV_OBJ_FLAG_CLICKABLE);
    }
    show_sel();
}

static void show_sel(void) {
    int sel = gauge_sel();
    ui_set_text(s_title, ui_up(NAMES[sel]));
    for (int i = 0; i < G_COUNT; i++) lv_obj_set_style_bg_color(s_dots[i], C(i == sel ? T->accent : T->line), 0);
    bool dial = sel != G_ALT && sel != G_HDG;
    if (dial) lv_obj_remove_flag(s_scale, LV_OBJ_FLAG_HIDDEN);
    else lv_obj_add_flag(s_scale, LV_OBJ_FLAG_HIDDEN);
    // Heading is a full circle with a marker; the others fill a 270 degree dial.
    if (sel == G_HDG) {
        lv_arc_set_bg_angles(s_arc, 0, 360);
        lv_arc_set_rotation(s_arc, 0);
    } else {
        lv_arc_set_bg_angles(s_arc, 0, DIAL_SPAN);
        lv_arc_set_rotation(s_arc, DIAL_START);
    }
    for (int i = 0; i < 4; i++) {
        if (sel == G_HDG) lv_obj_remove_flag(s_card[i], LV_OBJ_FLAG_HIDDEN);
        else lv_obj_add_flag(s_card[i], LV_OBJ_FLAG_HIDDEN);
    }
    if (sel == G_ALT) lv_obj_add_flag(s_arc, LV_OBJ_FLAG_HIDDEN);
    else lv_obj_remove_flag(s_arc, LV_OBJ_FLAG_HIDDEN);
}

static uint32_t sev_color(int sev) {
    return sev == SEV_WARNING ? T->warning : sev == SEV_CAUTION ? T->caution : T->accent;
}

static void set_fill(float frac, int sev) {
    if (frac < 0) frac = 0;
    if (frac > 1) frac = 1;
    lv_arc_set_angles(s_arc, 0, (int32_t)lrintf(frac * DIAL_SPAN));
    lv_obj_set_style_arc_color(s_arc, C(sev_color(sev)), LV_PART_INDICATOR);
}

static int pct_sev(float v, float caution, float warning) { return v <= warning ? SEV_WARNING : v <= caution ? SEV_CAUTION : SEV_OK; }

void gauge_update(void) {
    char b[32], sub[64];
    const char *unit = "";
    float v = 0, w = 0;
    int sel = gauge_sel();
    bool veh = vmfd_b(VF_VEH_PRESENT);
    snprintf(b, sizeof b, "--");
    sub[0] = 0;
    switch (sel) {
        case G_SPEED:
            if (veh && vmfd_get_f(VF_SPEED, &v)) {
                ui_fmt_speed(b, sizeof b, v, &unit);
                bool nav = vmfd_i(VF_MASTER_MODE, 0) == 1;
                set_fill(v / (nav ? 1300.0f : 300.0f), SEV_OK);
                snprintf(sub, sizeof sub, "%s", nav ? "NAV" : "SCM");
            } else set_fill(0, SEV_OK);
            break;
        case G_ALT:
            if (vmfd_get_f(VF_ALTITUDE, &v) && v > 0) {
                if (v >= 10000) { snprintf(b, sizeof b, "%.1f", v / 1000.0f); unit = "km"; }
                else { snprintf(b, sizeof b, "%.0f", v); unit = "m"; }
                if (vmfd_get_f(VF_RADAR_ALT, &w) && w > 0 && w < 20000) snprintf(sub, sizeof sub, "RADAR %.0f m", w);
                if (vmfd_get_f(VF_VSI, &w)) snprintf(sub + strlen(sub), sizeof sub - strlen(sub), "%sVSI %+.0f", sub[0] ? "  " : "", w);
            } else snprintf(sub, sizeof sub, "IN SPACE");
            break;
        case G_HDG:
            if (veh && vmfd_get_f(VF_HEADING, &v)) {
                v = fmodf(v + 360.0f, 360.0f);
                snprintf(b, sizeof b, "%03.0f", v);
                unit = "deg";
                // A short marker on the circle at the heading (north at the top).
                int a = (int)lrintf(v) + 270;
                lv_arc_set_angles(s_arc, (a - 4 + 360) % 360, (a + 4) % 360);
                lv_obj_set_style_arc_color(s_arc, C(T->accent), LV_PART_INDICATOR);
                static const char *card[8] = {"N", "NE", "E", "SE", "S", "SW", "W", "NW"};
                snprintf(sub, sizeof sub, "%s", card[((int)lrintf(v / 45.0f)) % 8]);
            } else lv_arc_set_angles(s_arc, 0, 0);
            break;
        case G_SHLD:
        case G_HULL:
        case G_FUEL:
        case G_HP: {
            uint16_t f = sel == G_SHLD ? VF_SHIELD_LEVEL : sel == G_HULL ? VF_HULL : sel == G_FUEL ? VF_H2_FUEL : VF_HP;
            bool ok = (sel == G_HP || veh) && vmfd_get_f(f, &v);
            if (ok) {
                snprintf(b, sizeof b, "%.0f", v * 100.0f);
                unit = "%";
                set_fill(v, pct_sev(v, 0.5f, 0.25f));
                if (sel == G_FUEL && vmfd_get_f(VF_QT_FUEL, &w)) snprintf(sub, sizeof sub, "QUANTUM %.0f%%", w * 100.0f);
                if (sel == G_HP && vmfd_get_f(VF_O2, &w)) snprintf(sub, sizeof sub, "OXYGEN %.0f%%", w * 100.0f);
                if (sel == G_HULL && vmfd_get_f(VF_SHIELD_LEVEL, &w)) snprintf(sub, sizeof sub, "SHIELDS %.0f%%", w * 100.0f);
            } else set_fill(0, SEV_OK);
            break;
        }
        case G_QT: {
            int st = vmfd_i(VF_QT_STATE, 0);
            const char *dest = vmfd_get_s(VF_QT_DEST);
            if (st == 4 && vmfd_get_f(VF_QT_ETA, &v)) {
                int s = (int)lrintf(v);
                snprintf(b, sizeof b, "%d:%02d", s / 60, s % 60);
                unit = "to arrival";
                set_fill(1, SEV_OK);
            } else if (st == 3 && vmfd_get_f(VF_QT_SPOOL, &v)) {
                snprintf(b, sizeof b, "%.0f", v * 100.0f);
                unit = "% spooled";
                set_fill(v, SEV_OK);
            } else {
                snprintf(b, sizeof b, "%s", st == 5 ? "COOL" : st == 2 ? "READY" : "OFF");
                unit = "";
                set_fill(0, SEV_OK);
            }
            snprintf(sub, sizeof sub, "%s", dest && *dest ? ui_up(dest) : "NO ROUTE");
            break;
        }
        case G_G:
            if (veh && vmfd_get_f(VF_G_CUR, &v)) {
                snprintf(b, sizeof b, "%.1f", v);
                unit = "G";
                float a = fabsf(v);
                set_fill(a / 10.0f, a >= 8 ? SEV_WARNING : a >= 5 ? SEV_CAUTION : SEV_OK);
                if (vmfd_get_f(VF_G_PEAK, &w)) snprintf(sub, sizeof sub, "PEAK %.1f", w);
            } else set_fill(0, SEV_OK);
            break;
    }
    ui_set_text(s_value, b);
    ui_set_text(s_unit, unit);
    ui_set_text(s_sub, sub);

    vmfd_link_t link = vmfd_link();
    // The firmware version for the first few seconds (a round gauge has no settings page).
    char ver[32];
    snprintf(ver, sizeof ver, "STARSCREEN %s", VMFD_FW_VERSION);
    if (vmfd_millis() < 8000) ui_set_text(s_status, ver);
    else ui_set_text(s_status, link == VMFD_LINK_LIVE ? "" : link == VMFD_LINK_NO_BRIDGE ? "NO BRIDGE" : link == VMFD_LINK_NO_GAME ? "NO GAME" : link == VMFD_LINK_STALE ? "STALE" : "CONNECTING");

    // The bezel flashes with the worst lamp: amber for a caution, red for a warning.
    int worst = 0;
    for (int i = 0; i < 10; i++) {
        int32_t s = vmfd_i((uint16_t)(VF_ANN_PWR + i), 0);
        int lv = (s == 3 || s == 4) ? 1 : (s == 5 || s == 6) ? 2 : 0;
        if (lv > worst) worst = lv;
    }
    bool blink = worst && (vmfd_millis() / 400) % 2 == 0;
    lv_obj_set_style_arc_color(s_ring, C(blink ? (worst == 2 ? T->warning : T->caution) : T->line), LV_PART_MAIN);
}

// Simulator: show instrument i.
void vmfd_ui_gauge_select(int i) {
    g_settings.gauge = (uint8_t)(i % G_COUNT);
    if (s_face) { show_sel(); gauge_update(); }
}
