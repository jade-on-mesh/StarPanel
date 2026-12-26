// StarScreen multifunction display pages.
// A 4 MB board has just 3 MB for all of this: the code that lays pages out is built small there
// (the drawing in vmfd_ui.c and vmfd_ui_planet.c stays fast).
#ifdef VMFD_TIGHT_FLASH
#pragma GCC optimize("Os")
#endif
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vmfd_audio.h"
#include "vmfd_ui_int.h"
#include "vmfd_line.h"

const char *const PAGE_NAMES[PG_COUNT] = {"FLT", "SHIP", "CMBT", "SYS", "QT", "WPN", "IFCS", "OPS", "VIT", "NAV", "MAP",
                                          "MSN", "RES", "TRADE", "WING", "LOG", "PERF", "RADIO", "COMMS", "CUSTOM", "SET", "LOOT", "TIMERS"};
const char *const PAGE_TITLES[PG_COUNT] = {"Flight", "Self status", "Combat", "Power management", "Quantum", "Weapon config",
                                           "Configuration", "Operator mode", "Vitals", "Navigation", "Star map", "Mission",
                                           "Resources", "Trade", "Wing", "Flight recorder", "Diagnostics", "Radio", "Comms", "Custom page", "Settings", "Loot", "Timers"};

// Widget handles for the page on screen. Reset on every build.
static struct {
    lv_obj_t *speed, *compass, *heading, *gmeter, *vsi, *h2, *qtf, *boost, *alt, *ralt, *atmo;
    lv_obj_t *c_mode, *c_gear, *c_landed, *c_cpld, *c_cruise;
    lv_obj_t *d_route, *d_eta, *d_place, *d_lights, *d_hull;
    lv_obj_t *faces[4];
    int face_count;
    lv_obj_t *shield_pct, *hull, *pwr[9];
    lv_obj_t *qt_warp, *qt_spool, *qt_calib, *qt_state, *qt_pct, *qt_dest, *qt_eta, *qt_dist, *qt_fuel, *qt_speed;
    lv_obj_t *w_preset, *w_ready, *w_rows[8], *w_decoy, *w_noise, *w_set[5];
    lv_obj_t *tiles[12], *i_chips[3];
    lv_obj_t *o_mode, *o_adv;
    int o_built_op, o_built_ref;
    lv_obj_t *rk_tab[3], *rk_ans[4], *rf_rows[4], *rf_left[4];
    lv_obj_t *v_bars[4], *v_hr, *v_temp, *v_intox, *v_ext, *v_rad, *v_press, *v_grav, *v_breath, *v_arm, *v_cs;
    lv_obj_t *n_sys, *n_body, *n_place, *n_juris, *n_arm, *n_cs, *n_uec, *c_title, *c_giver, *c_obj, *c_prog, *c_time, *c_none;
    lv_obj_t *g_tape, *g_arrow, *g_instr, *g_to, *g_dist, *g_eta, *g_hdg, *g_msg, *g_steer, *g_st_title, *g_planet, *g_surf, *g_lat, *g_lon, *g_alt, *g_ltime, *g_sun,
        *g_route, *g_src, *g_cs, *g_compass, *g_pic, *g_credit, *g_card, *g_zone, *g_here, *g_layer, *g_pois, *g_rd;
    lv_obj_t *pk, *g_stat, *g_stat_p, *pk_list, *pk_title, *pk_cats[12], *pk_rows[8], *pk_name[8], *pk_dist[8], *pk_fav, *pk_layer, *pk_pois;
    lv_obj_t *p_fps, *p_frame, *p_gpu, *p_main, *p_render, *p_ping, *p_loss, *p_srv, *p_vram, *p_shard, *p_off, *p_region, *p_up, *p_cig;
    lv_obj_t *v_body, *v_inj, *qt_spare;
    lv_obj_t *h_mode1, *h_mode2, *h_spd_bar, *h_spd, *h_g, *h_ab, *h_h, *h_ab_bar, *h_decoy, *h_noise, *h_dsq, *h_nsq;
    lv_obj_t *f_h2_arc, *f_qt_arc, *f_h2_val, *f_qt_val, *t_scale, *t_val, *t_unit;
    lv_obj_t *o_cols[5], *o_stat[4], *o_out, *o_pwr_dot[9], *v_heart, *p_col[12], *p_out, *p_sys;
} W;

static lv_obj_t *s_content, *s_rail;

static int content_w(void) { lv_obj_update_layout(s_content); return lv_obj_get_width(s_content); }
static int content_h(void) { return lv_obj_get_height(s_content); }

static lv_obj_t *columns(lv_obj_t *parent, int gap) {
    lv_obj_t *row = ui_box(parent);
    lv_obj_set_size(row, LV_PCT(100), LV_PCT(100));
    if (ui_portrait()) {
        // A tall screen: the columns one above another, each the full width (ui_portrait_fix).
        lv_obj_set_flex_flow(row, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_style_pad_row(row, gap, 0);
        lv_obj_add_flag(row, LV_OBJ_FLAG_USER_1);
    } else {
        lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
        lv_obj_set_style_pad_column(row, gap, 0);
    }
    return row;
}

static lv_obj_t *grow_panel(lv_obj_t *parent, const char *title, int grow) {
    lv_obj_t *c = ui_panel(parent, title);
    lv_obj_t *p = lv_obj_get_parent(c);
    lv_obj_set_height(p, LV_PCT(100));
    lv_obj_set_flex_grow(p, grow);
    return c;
}

static void fmt_pct(char *b, size_t n, float r) { snprintf(b, n, "%.0f%%", r * 100.0f); }

static int sev_low(float r, float caution, float warning) {
    if (r <= warning) return SEV_WARNING;
    if (r <= caution) return SEV_CAUTION;
    return SEV_OK;
}

// ---- FLT ------------------------------------------------------------------------------------------

static const char *compass_labels[] = {"N", "E", "S", "W", "N", NULL};

static lv_obj_t *compass(lv_obj_t *parent, int size) {
    lv_obj_t *box = ui_box(parent);
    lv_obj_set_size(box, size, size);
    lv_obj_t *s = lv_scale_create(box);
    lv_obj_set_size(s, size, size);
    lv_obj_center(s);
    lv_scale_set_mode(s, LV_SCALE_MODE_ROUND_INNER);
    lv_scale_set_range(s, 0, 360);
    lv_scale_set_angle_range(s, 360);
    lv_scale_set_total_tick_count(s, 37);
    lv_scale_set_major_tick_every(s, 9);
    lv_scale_set_text_src(s, compass_labels);
    lv_scale_set_label_show(s, true);
    lv_obj_set_style_bg_color(s, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(s, (T->flags & VT_FLAG_OUTLINE) ? LV_OPA_TRANSP : LV_OPA_COVER, 0);
    lv_obj_set_style_radius(s, LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_border_width(s, T->frame == VT_FRAME_BEZEL ? 4 : 1, 0);
    lv_obj_set_style_border_color(s, C(T->line), 0);
    lv_obj_set_style_arc_width(s, 0, 0);
    lv_obj_set_style_pad_all(s, 4, 0);
    lv_obj_set_style_line_color(s, C(T->dim), LV_PART_ITEMS);
    lv_obj_set_style_length(s, size / 24, LV_PART_ITEMS);
    lv_obj_set_style_line_color(s, C(T->accent), LV_PART_INDICATOR);
    lv_obj_set_style_line_width(s, 3, LV_PART_INDICATOR);
    lv_obj_set_style_length(s, size / 12, LV_PART_INDICATOR);
    lv_obj_set_style_text_color(s, C(T->text), LV_PART_INDICATOR);
    lv_obj_set_style_text_font(s, size < 160 ? F.small : F.body, LV_PART_INDICATOR);
    lv_obj_t *mark = ui_label(box, F.body, T->accent, LV_SYMBOL_DOWN);
    lv_obj_align(mark, LV_ALIGN_TOP_MID, 0, 0);
    lv_obj_t *col = ui_col(box, 0);
    lv_obj_set_flex_align(col, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_center(col);
    W.heading = ui_label(col, size < 160 ? F.body : F.value, T->text, "---");
    if (size >= 160) ui_label(col, F.small, T->dim, ui_up("hdg"));
    return s;
}

static void build_flt(void) {
    int cw = content_w(), ch = content_h(), gap = UI_PAD;
    lv_obj_set_flex_flow(s_content, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_content, gap, 0);

    lv_obj_t *top = ui_panel(s_content, NULL);
    lv_obj_t *tp = lv_obj_get_parent(top);
    lv_obj_set_size(tp, LV_PCT(100), (int)(ch * 0.56f));
    lv_obj_set_flex_flow(top, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(top, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    int big = (int)(ch * 0.56f) - UI_PAD * 2 - 4;
    if (big > cw * 0.36f) big = (int)(cw * 0.36f);
    // Never taller than the panel's inside, whatever its padding and title take.
    lv_obj_update_layout(s_content);
    int avail = lv_obj_get_content_height(top);
    if (avail > 20 && big > avail - 2) big = avail - 2;
    // And the row's width: the speed dial, compass, small G dial and the VSI column side by side.
    {
        lv_point_t vz;
        lv_text_get_size(&vz, "-000", F.body, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
        int row_w = lv_obj_get_content_width(top), fixed = vz.x + 8 + gap * 4;
        int fit = T->gauge == VT_GAUGE_BAR ? (row_w - (int)(cw * 0.38f) - fixed) : (int)((row_w - fixed) / 2.5f);
        if (row_w > 40 && fit > 40 && big > fit) big = fit;
    }
    int gstyle = T->gauge == VT_GAUGE_BAR ? VT_GAUGE_ARC : T->gauge;
    if (T->gauge == VT_GAUGE_BAR) {
        int gw = (int)(cw * 0.38f);
        lv_obj_t *col = ui_col(top, gap * 2);
        lv_obj_set_width(col, gw);
        W.speed = ui_gauge(col, VT_GAUGE_BAR, "speed", "m/s", 0, 1400, gw);
        W.gmeter = ui_gauge(col, VT_GAUGE_BAR, "g", "G", 0, 9, gw);
    } else {
        W.speed = ui_gauge(top, gstyle, "speed", "m/s", 0, 1400, big);
    }
    W.compass = compass(top, big);
    lv_obj_t *side = ui_col(top, gap);
    lv_obj_set_flex_align(side, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    if (T->gauge != VT_GAUGE_BAR) W.gmeter = ui_gauge(side, gstyle, "g", "", 0, 9, (int)(big * 0.5f));
    int vsi_h = T->gauge == VT_GAUGE_BAR ? big - 40 : (int)(big * 0.6f);
    int vsi_max = avail - 2 * lv_font_get_line_height(F.small) - 8;  // the bar plus its label and value
    if (avail > 20 && vsi_h > vsi_max) vsi_h = vsi_max;
    W.vsi = ui_vbar(top, "vsi", g_compact ? 12 : 16, vsi_h, -500, 500);
    if (lv_obj_get_child_count(side) == 0) lv_obj_delete(side);

    lv_obj_t *bottom = ui_box(s_content);
    lv_obj_set_width(bottom, LV_PCT(100));
    lv_obj_set_flex_grow(bottom, 1);
    lv_obj_set_flex_flow(bottom, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(bottom, gap, 0);
    lv_obj_t *fuel = grow_panel(bottom, "fuel", 1);
    lv_obj_set_flex_flow(fuel, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(fuel, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    W.h2 = ui_barrow(fuel, "hydrogen");
    W.qtf = ui_barrow(fuel, "quantum");
    W.boost = ui_barrow(fuel, "boost");
    lv_obj_t *nav = grow_panel(bottom, "altitude", 1);
    lv_obj_set_flex_flow(nav, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(nav, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    const lv_font_t *rf = g_compact ? F.body : F.value;
    lv_obj_t *r1 = ui_row(nav, gap * (g_compact ? 2 : 3));
    W.alt = ui_readout(r1, "asl", rf);
    W.ralt = ui_readout(r1, "radar", rf);
    W.atmo = ui_readout(r1, "atmo", rf);
    lv_obj_t *r2 = ui_row(nav, 4);
    lv_obj_set_flex_flow(r2, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(r2, 4, 0);
    W.c_mode = ui_chip(r2, "MODE");
    W.c_gear = ui_chip(r2, "GEAR");
    W.c_cpld = ui_chip(r2, "CPLD");
    W.c_landed = ui_chip(r2, "LANDED");
    W.c_cruise = ui_chip(r2, "CRUISE");
    if (g_compact) { lv_obj_add_flag(W.c_landed, LV_OBJ_FLAG_HIDDEN); lv_obj_add_flag(W.c_cruise, LV_OBJ_FLAG_HIDDEN); }

    ui_action_btn(s_rail, "Gear", "v_toggle_landing_system", st_gear, BTN_TAP);
    ui_action_btn(s_rail, "Lights", "v_lights", st_lights, BTN_TAP);
    ui_action_btn(s_rail, "NAV/SCM", "v_master_mode_cycle", st_scm, BTN_TAP);
    ui_action_btn(s_rail, "Decouple", "v_ifcs_vector_decoupling_toggle", st_decoupled, BTN_TAP);
    ui_action_btn_only_if_fitted(ui_action_btn(s_rail, "VTOL", "v_vtol_toggle", st_vtol, BTN_TAP));
    ui_action_btn_only_if_fitted(ui_action_btn(s_rail, "Transform", "v_transform_cycle", st_xform, BTN_TAP));
    ui_action_btn(s_rail, "G reset", "v_ifcs_reset_gmeter_max", NULL, BTN_TAP);
    ui_action_btn(s_rail, "ATC", "v_atc_request", NULL, BTN_TAP);
}

// "62%" -> "62%  18 min": how long the hydrogen lasts at the current burn (from the bridge).
static void fuel_endure(char *b, size_t n) {
    float s;
    if (!vmfd_get_f(VF_H2_ENDURE_S, &s) || s <= 0) return;
    size_t l = strlen(b);
    if (s >= 5940) snprintf(b + l, n - l, "  %.0f h", s / 3600.0f);
    else if (s >= 90) snprintf(b + l, n - l, "  %.0f min", s / 60.0f);
    else snprintf(b + l, n - l, "  %.0f s", s);
}

// "40%" -> "40%  3 jumps": jumps like the last one the quantum fuel still allows.
static void fuel_jumps(char *b, size_t n) {
    float j;
    if (!vmfd_get_f(VF_QT_JUMPS_LEFT, &j) || j < 0) return;
    size_t l = strlen(b);
    int k = (int)floorf(j + 0.05f);
    snprintf(b + l, n - l, k == 1 ? "  1 jump" : "  %d jumps", k);
}

// ---- Drive: the flight page in a ground vehicle or the ATLS suit -----------------------------------------
// The game sends no pitch or roll, so no tilt gauge: speed in km/h, heading with the route guide,
// hull and fuel, where you are and the way to your destination.
static void build_drive(void) {
    int cw = content_w(), ch = content_h(), gap = UI_PAD;
    lv_obj_set_flex_flow(s_content, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_content, gap, 0);
    lv_obj_t *top = ui_panel(s_content, NULL);
    lv_obj_t *tp = lv_obj_get_parent(top);
    lv_obj_set_size(tp, LV_PCT(100), (int)(ch * 0.52f));
    lv_obj_set_flex_flow(top, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(top, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_update_layout(s_content);
    int big = lv_obj_get_content_height(top) - 2;
    if (big > cw * 0.4f) big = (int)(cw * 0.4f);
    if (big < 40) big = 40;
    int gstyle = T->gauge == VT_GAUGE_BAR ? VT_GAUGE_ARC : T->gauge;
    W.speed = ui_gauge(top, gstyle, "speed", "km/h", 0, 150, big);
    W.compass = compass(top, big);

    lv_obj_t *bottom = ui_box(s_content);
    lv_obj_set_width(bottom, LV_PCT(100));
    lv_obj_set_flex_grow(bottom, 1);
    lv_obj_set_flex_flow(bottom, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(bottom, gap, 0);
    lv_obj_t *vp = grow_panel(bottom, "vehicle", 1);
    lv_obj_set_flex_flow(vp, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(vp, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    W.d_hull = ui_barrow(vp, "hull");
    W.h2 = ui_barrow(vp, "fuel");
    W.d_lights = ui_chip(vp, "LIGHTS");
    lv_obj_t *rp = grow_panel(bottom, "route", 1);
    lv_obj_set_flex_flow(rp, LV_FLEX_FLOW_COLUMN);
    W.d_route = ui_label(rp, g_compact ? F.body : F.value, T->accent, "");
    lv_label_set_long_mode(W.d_route, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.d_route, LV_PCT(100));
    W.d_eta = ui_label(rp, F.body, T->text, "");
    W.d_place = ui_label(rp, F.small, T->dim, "");
    lv_label_set_long_mode(W.d_place, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.d_place, LV_PCT(100));

    ui_action_btn(s_rail, "Lights", "v_lights", st_lights, BTN_TAP);
    ui_action_btn(s_rail, "Star map", "v_starmap", NULL, BTN_TAP);
}

static void update_drive(void) {
    char b[48];
    float v;
    bool veh = vmfd_b(VF_VEH_PRESENT);
    if (veh && vmfd_get_f(VF_SPEED, &v)) {
        float kmh = v * 3.6f;
        snprintf(b, sizeof b, "%.0f", kmh);
        ui_gauge_set(W.speed, kmh > 150 ? 150 : kmh, b, SEV_OK);
    } else ui_gauge_set(W.speed, 0, "--", SEV_NONE);
    if (veh && vmfd_get_f(VF_HEADING, &v)) {
        snprintf(b, sizeof b, "%03.0f", fmodf(v + 360.0f, 360.0f));
        ui_set_text(W.heading, b);
        int rot = (int)lrintf(270.0f - v);
        rot = ((rot % 360) + 360) % 360;
        lv_scale_set_rotation(W.compass, rot);
    } else ui_set_text(W.heading, "---");
    if (veh && vmfd_get_f(VF_HULL, &v)) { fmt_pct(b, sizeof b, v); ui_barrow_set(W.d_hull, v, b, sev_low(v, 0.5f, 0.25f)); }
    else ui_barrow_set(W.d_hull, 0, "--", SEV_NONE);
    if (veh && vmfd_get_f(VF_H2_FUEL, &v)) { fmt_pct(b, sizeof b, v); fuel_endure(b, sizeof b); ui_barrow_set(W.h2, v, b, sev_low(v, 0.3f, 0.15f)); }
    else ui_barrow_set(W.h2, 0, veh ? "N/A" : "--", SEV_NONE);
    ui_chip_set(W.d_lights, "LIGHTS", vmfd_b(VF_LIGHTS) ? SEV_GOOD : SEV_NONE);
    // The way to your destination, from VerseGuide's directions when it has some.
    const char *ins = vmfd_get_s(VF_VG_GUIDE_INSTR), *dist = vmfd_get_s(VF_VG_GUIDE_DIST), *eta = vmfd_get_s(VF_VG_GUIDE_ETA);
    bool route = vmfd_i(VF_VG_GUIDE_STATE, 0) > 0 && ins && *ins;
    ui_set_text(W.d_route, route ? ins : "No destination");
    ui_set_color(W.d_route, route ? T->accent : T->dim);
    snprintf(b, sizeof b, "%s%s%s", route && dist ? dist : "", route && dist && eta && *eta ? ", " : "", route && eta ? eta : "");
    ui_set_text(W.d_eta, b);
    const char *place = vmfd_get_s(VF_LOC_PLACE), *body = vmfd_get_s(VF_LOC_BODY);
    snprintf(b, sizeof b, "%s%s%s", place ? place : "", place && body ? ", " : "", body ? body : "");
    ui_set_text(W.d_place, b);
}

static void update_flt(void) {
    char b[32], u[16];
    const char *unit;
    float v;
    bool veh = vmfd_b(VF_VEH_PRESENT);
    if (veh && vmfd_get_f(VF_SPEED, &v)) {
        ui_fmt_speed(b, sizeof b, v, &unit);
        ui_gauge_set(W.speed, v, b, SEV_OK);
        ui_gauge_unit(W.speed, unit);
    } else {
        ui_gauge_set(W.speed, 0, "--", SEV_NONE);
    }
    if (veh && vmfd_get_f(VF_HEADING, &v)) {
        snprintf(b, sizeof b, "%03.0f", fmodf(v + 360.0f, 360.0f));
        ui_set_text(W.heading, b);
        int rot = (int)lrintf(270.0f - v);
        rot = ((rot % 360) + 360) % 360;
        static int last_rot = -1;
        static lv_obj_t *last_compass;
        if (last_compass != W.compass || last_rot != rot) {
            lv_scale_set_rotation(W.compass, rot);
            last_rot = rot;
            last_compass = W.compass;
        }
    } else {
        ui_set_text(W.heading, "---");
    }
    if (veh && vmfd_get_f(VF_G_CUR, &v)) {
        float peak = vmfd_f(VF_G_PEAK, v);
        snprintf(b, sizeof b, T->gauge == VT_GAUGE_BAR ? "%.1f" : "%.1f", v);
        ui_gauge_set(W.gmeter, v, b, v > 7 ? SEV_WARNING : v > 5 ? SEV_CAUTION : SEV_OK);
        (void)peak;
    } else {
        ui_gauge_set(W.gmeter, 0, "--", SEV_NONE);
    }
    if (veh && vmfd_get_f(VF_VSI, &v)) {
        snprintf(b, sizeof b, "%+.0f", v);
        ui_vbar_set(W.vsi, v, b);
    } else {
        ui_vbar_set(W.vsi, 0, "--");
    }
    if (veh && vmfd_get_f(VF_H2_FUEL, &v)) { fmt_pct(b, sizeof b, v); fuel_endure(b, sizeof b); ui_barrow_set(W.h2, v, b, sev_low(v, 0.3f, 0.15f)); }
    else ui_barrow_set(W.h2, 0, "--", SEV_NONE);
    if (veh && vmfd_get_f(VF_QT_FUEL, &v)) { fmt_pct(b, sizeof b, v); fuel_jumps(b, sizeof b); ui_barrow_set(W.qtf, v, b, sev_low(v, 0.25f, 0.1f)); }
    else ui_barrow_set(W.qtf, 0, veh ? "N/A" : "--", SEV_NONE);
    if (veh && vmfd_get_f(VF_BOOST_RESERVE, &v)) {
        fmt_pct(b, sizeof b, v);
        if (vmfd_b(VF_BOOST_ENGAGED)) strncat(b, " ON", sizeof b - strlen(b) - 1);
        ui_barrow_set(W.boost, v, b, vmfd_b(VF_BOOST_CRITICAL) ? SEV_WARNING : SEV_OK);
    } else ui_barrow_set(W.boost, 0, "--", SEV_NONE);
    if (veh && vmfd_get_f(VF_ALTITUDE, &v)) { ui_fmt_distance(b, sizeof b, v); ui_readout_set(W.alt, b, SEV_OK); }
    else ui_readout_set(W.alt, "--", SEV_NONE);
    if (veh && vmfd_get_f(VF_RADAR_ALT, &v)) { ui_fmt_distance(b, sizeof b, v); ui_readout_set(W.ralt, b, v < 30 && !vmfd_b(VF_LANDED) && st_gear() == 0 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.ralt, "--", SEV_NONE);
    if (veh && vmfd_get_f(VF_ATMO, &v)) { snprintf(b, sizeof b, "%.2f", v); ui_readout_set(W.atmo, b, SEV_OK); }
    else ui_readout_set(W.atmo, "--", SEV_NONE);
    (void)u;

    int32_t mm = vmfd_i(VF_MASTER_MODE, 0);
    ui_chip_set(W.c_mode, mm == 1 ? "NAV" : mm == 2 ? "SCM" : mm == 3 ? "STEALTH" : "MODE", mm ? (vmfd_b(VF_MM_SPOOLED) ? SEV_OK : SEV_CAUTION) : SEV_NONE);
    int g = st_gear();
    ui_chip_set(W.c_gear, g == 1 ? "GEAR DN" : g == 0 ? "GEAR UP" : g == 2 ? "GEAR..." : "GEAR", g == 1 ? SEV_GOOD : g == 2 ? SEV_CAUTION : SEV_NONE);
    ui_chip_set(W.c_landed, "LANDED", vmfd_b(VF_LANDED) ? SEV_GOOD : SEV_NONE);
    int d = st_decoupled();
    ui_chip_set(W.c_cpld, d == 1 ? "DECOUPLED" : "COUPLED", d == 1 ? SEV_CAUTION : d == 0 ? SEV_GOOD : SEV_NONE);
    ui_chip_set(W.c_cruise, "CRUISE", vmfd_i(VF_IFCS_CRUISE, 0) == 3 ? SEV_GOOD : SEV_NONE);
}


// ---- FLT, Origin layout ------------------------------------------------------------------------------
// The cockpit's HUD band (mode, zoned speed bar, speed and G, boost and hydrogen, countermeasures)
// over a fuel ring, compass ring and altitude tape.

static lv_obj_t *fuel_arc(lv_obj_t *box, int d, int a0, int a1, bool reverse, uint32_t col) {
    lv_obj_t *arc = lv_arc_create(box);
    lv_obj_set_size(arc, d, d);
    lv_obj_center(arc);
    lv_arc_set_bg_angles(arc, a0, a1);
    lv_arc_set_range(arc, 0, 1000);
    if (reverse) lv_arc_set_mode(arc, LV_ARC_MODE_REVERSE);
    lv_obj_remove_style(arc, NULL, LV_PART_KNOB);
    lv_obj_remove_flag(arc, LV_OBJ_FLAG_CLICKABLE);
    int w = g_compact ? 4 : 6;
    lv_obj_set_style_arc_width(arc, w, 0);
    lv_obj_set_style_arc_width(arc, w, LV_PART_INDICATOR);
    lv_obj_set_style_arc_color(arc, C(T->line), 0);
    lv_obj_set_style_arc_opa(arc, LV_OPA_60, 0);
    lv_obj_set_style_arc_color(arc, C(col), LV_PART_INDICATOR);
    lv_obj_set_style_arc_rounded(arc, false, 0);
    lv_obj_set_style_arc_rounded(arc, false, LV_PART_INDICATOR);
    return arc;
}

static lv_obj_t *fuel_ring(lv_obj_t *parent, int d) {
    lv_obj_t *box = ui_box(parent);
    lv_obj_set_size(box, d, d);
    lv_obj_t *disc = ui_box(box);
    lv_obj_set_size(disc, d - 6, d - 6);
    lv_obj_center(disc);
    lv_obj_set_style_radius(disc, LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_bg_color(disc, C(0x01070D), 0);
    lv_obj_set_style_bg_opa(disc, LV_OPA_80, 0);
    lv_obj_set_style_border_width(disc, 1, 0);
    lv_obj_set_style_border_color(disc, C(T->line), 0);
    // Magenta marks the empty end of each arc, as in the cockpit.
    fuel_arc(box, d, 200, 214, false, 0xE8367E);
    lv_arc_set_value(lv_obj_get_child(box, -1), 1000);
    fuel_arc(box, d, 146, 160, false, 0xE8367E);
    lv_arc_set_value(lv_obj_get_child(box, -1), 1000);
    W.f_h2_arc = fuel_arc(box, d, 216, 322, false, T->accent);
    W.f_qt_arc = fuel_arc(box, d, 38, 144, true, T->accent);
    lv_obj_t *col = ui_col(box, 0);
    lv_obj_set_flex_align(col, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_center(col);
    ui_label(col, F.small, T->text, "Hydrogen Fuel");
    W.f_h2_val = ui_label(col, F.value, T->text, "--");
    lv_obj_t *rule = ui_box(col);
    lv_obj_set_size(rule, d * 2 / 3, 1);
    lv_obj_set_style_bg_color(rule, C(T->line), 0);
    lv_obj_set_style_bg_opa(rule, LV_OPA_COVER, 0);
    W.f_qt_val = ui_label(col, F.value, T->text, "--");
    ui_label(col, F.small, T->text, "Quantum Fuel");
    return box;
}

static void build_flt_origin(void) {
    int cw = content_w(), ch = content_h(), gap = UI_PAD;
    lv_obj_set_flex_flow(s_content, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_content, gap, 0);

    // HUD band.
    lv_obj_t *band = ui_row(s_content, g_compact ? 4 : 8);
    lv_obj_set_height(band, LV_MAX(g_compact ? 34 : 48, 2 * lv_font_get_line_height(F.body) + 2));  // room for the two stacked readouts
    lv_obj_t *mode = ui_col(band, 0);
    lv_obj_set_style_border_width(mode, 1, 0);
    lv_obj_set_style_border_color(mode, C(T->accent2), 0);
    lv_obj_set_style_pad_hor(mode, 4, 0);
    W.h_mode1 = ui_label(mode, F.small, T->text, "SCM");
    W.h_mode2 = ui_label(mode, F.small, T->text, "GUN");
    int zb = g_compact ? (cw - 260) / 2 : (cw - 400) / 2;
    W.h_spd_bar = ui_zonebar(band, zb, g_compact ? 18 : 24, 170, 820);
    lv_obj_t *sp = ui_col(band, 0);
    W.h_spd = ui_label(sp, F.body, T->text, "--");
    W.h_g = ui_label(sp, F.body, T->text, "--");
    lv_obj_t *spacer = ui_box(band);
    lv_obj_set_height(spacer, 1);
    lv_obj_set_flex_grow(spacer, 1);
    lv_obj_t *ab = ui_col(band, 0);
    lv_obj_set_flex_align(ab, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_END);
    W.h_ab = ui_label(ab, F.body, T->text, "--");
    W.h_h = ui_label(ab, F.body, T->text, "--");
    W.h_ab_bar = ui_zonebar(band, zb, g_compact ? 18 : 24, 120, 700);
    lv_obj_t *cm = ui_col(band, 2);
    lv_obj_t *r1 = ui_row(cm, 4);
    lv_obj_set_width(r1, LV_SIZE_CONTENT);
    W.h_decoy = ui_label(r1, F.small, T->text, "DECOY --");
    W.h_dsq = ui_box(r1);
    lv_obj_t *r2 = ui_row(cm, 4);
    lv_obj_set_width(r2, LV_SIZE_CONTENT);
    W.h_noise = ui_label(r2, F.small, T->text, "NOISE --");
    W.h_nsq = ui_box(r2);
    lv_obj_t *sq[2] = {W.h_dsq, W.h_nsq};
    for (int i = 0; i < 2; i++) {
        lv_obj_set_size(sq[i], g_compact ? 9 : 12, g_compact ? 9 : 12);
        lv_obj_set_style_radius(sq[i], 2, 0);
        lv_obj_set_style_bg_color(sq[i], C(T->accent2), 0);
        lv_obj_set_style_bg_opa(sq[i], LV_OPA_COVER, 0);
    }

    // Fuel ring, compass ring, altitude tape and VSI.
    lv_obj_t *row = ui_row(s_content, gap);
    lv_obj_set_flex_grow(row, 1);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    int d = ch - (g_compact ? 34 : 48) - gap * 2 - (g_compact ? 22 : 30);
    if (d > cw * 0.34f) d = (int)(cw * 0.34f);
    fuel_ring(row, d);
    W.compass = compass(row, (int)(d * 0.92f));
    lv_obj_t *tape = ui_box(row);
    lv_obj_set_size(tape, g_compact ? 66 : 96, d);
    int sx = g_compact ? 28 : 40;
    W.t_unit = ui_label(tape, F.small, T->text, "KM");
    lv_obj_align(W.t_unit, LV_ALIGN_TOP_LEFT, sx - 6, 0);
    W.t_scale = lv_scale_create(tape);
    lv_obj_set_size(W.t_scale, 12, d - 24);
    lv_obj_align(W.t_scale, LV_ALIGN_BOTTOM_LEFT, sx, -2);
    lv_scale_set_mode(W.t_scale, LV_SCALE_MODE_VERTICAL_LEFT);
    lv_scale_set_total_tick_count(W.t_scale, 17);
    lv_scale_set_major_tick_every(W.t_scale, 4);
    lv_scale_set_label_show(W.t_scale, true);
    lv_obj_set_style_line_color(W.t_scale, C(T->accent2), LV_PART_MAIN);
    lv_obj_set_style_line_color(W.t_scale, C(T->accent2), LV_PART_ITEMS);
    lv_obj_set_style_line_color(W.t_scale, C(T->text), LV_PART_INDICATOR);
    lv_obj_set_style_length(W.t_scale, 4, LV_PART_ITEMS);
    lv_obj_set_style_length(W.t_scale, 8, LV_PART_INDICATOR);
    lv_obj_set_style_text_color(W.t_scale, C(T->dim), LV_PART_INDICATOR);
    lv_obj_set_style_text_font(W.t_scale, F.small, LV_PART_INDICATOR);
    lv_scale_set_range(W.t_scale, 0, 100);
    lv_obj_t *vbox = ui_box(tape);
    // A fixed-width readout that stays inside the tape; long values step down a font size.
    lv_obj_set_size(vbox, (g_compact ? 66 : 96) - sx - (g_compact ? -2 : 6), LV_SIZE_CONTENT);
    lv_obj_align(vbox, LV_ALIGN_LEFT_MID, g_compact ? sx - 2 : sx + 6, 12);  // on the small tape it sits over the scale like a pointer box
    lv_obj_set_style_border_width(vbox, 1, 0);
    lv_obj_set_style_border_color(vbox, C(T->text), 0);
    lv_obj_set_style_bg_color(vbox, C(T->bg), 0);
    lv_obj_set_style_bg_opa(vbox, LV_OPA_COVER, 0);
    lv_obj_set_style_pad_hor(vbox, 4, 0);
    W.t_val = ui_label(vbox, g_compact ? F.small : F.body, T->text, "--");
    lv_obj_set_width(W.t_val, lv_pct(100));
    lv_label_set_long_mode(W.t_val, LV_LABEL_LONG_CLIP);
    lv_obj_set_style_text_align(W.t_val, LV_TEXT_ALIGN_CENTER, 0);
    W.vsi = ui_vbar(row, "vsi", g_compact ? 10 : 14, d - 50, -500, 500);

    // Status chips.
    lv_obj_t *r3 = ui_row(s_content, 4);
    lv_obj_set_flex_flow(r3, LV_FLEX_FLOW_ROW_WRAP);
    W.c_mode = ui_chip(r3, "MODE");
    W.c_gear = ui_chip(r3, "GEAR");
    W.c_cpld = ui_chip(r3, "CPLD");
    W.c_landed = ui_chip(r3, "LANDED");
    W.c_cruise = ui_chip(r3, "CRUISE");

    ui_action_btn(s_rail, "Gear", "v_toggle_landing_system", st_gear, BTN_TAP);
    ui_action_btn(s_rail, "Lights", "v_lights", st_lights, BTN_TAP);
    ui_action_btn(s_rail, "NAV/SCM", "v_master_mode_cycle", st_scm, BTN_TAP);
    ui_action_btn(s_rail, "Decouple", "v_ifcs_vector_decoupling_toggle", st_decoupled, BTN_TAP);
    ui_action_btn(s_rail, "G reset", "v_ifcs_reset_gmeter_max", NULL, BTN_TAP);
    ui_action_btn(s_rail, "ATC", "v_atc_request", NULL, BTN_TAP);
}

static void update_flt_origin(void) {
    char b[40];
    float v;
    bool veh = vmfd_b(VF_VEH_PRESENT);
    int32_t mm = vmfd_i(VF_MASTER_MODE, 0), qt = vmfd_i(VF_QT_STATE, 0);
    ui_set_text(W.h_mode1, mm == 1 ? "NAV" : mm == 3 ? "STLTH" : "SCM");
    ui_set_text(W.h_mode2, mm == 1 ? (qt >= 3 && qt <= 4 ? "QT" : "CRZ") : "GUN");
    if (veh && vmfd_get_f(VF_SPEED, &v)) {
        float top = mm == 1 ? 1400.0f : 300.0f;
        ui_zonebar_set(W.h_spd_bar, (int)(v / top * 1000.0f));
        if (v >= 100000.0f) snprintf(b, sizeof b, "%.0fKM/S", v / 1000.0f); else snprintf(b, sizeof b, "%.0fM/S", v);
        ui_set_text(W.h_spd, b);
    } else { ui_zonebar_set(W.h_spd_bar, -1); ui_set_text(W.h_spd, "--"); }
    if (veh && vmfd_get_f(VF_G_CUR, &v)) { snprintf(b, sizeof b, "%.1f G", v); ui_set_text(W.h_g, b); ui_set_color(W.h_g, v > 7 ? T->warning : v > 5 ? T->caution : T->text); }
    else ui_set_text(W.h_g, "--");
    float res = vmfd_f(VF_BOOST_RESERVE, -1), h2 = vmfd_f(VF_H2_FUEL, -1), qf = vmfd_f(VF_QT_FUEL, -1);
    if (veh && res >= 0) { snprintf(b, sizeof b, "AB %.0f%%", res * 100); ui_set_text(W.h_ab, b); ui_zonebar_set(W.h_ab_bar, (int)(res * 1000)); }
    else { ui_set_text(W.h_ab, "AB --"); ui_zonebar_set(W.h_ab_bar, -1); }
    ui_set_color(W.h_ab, vmfd_b(VF_BOOST_CRITICAL) ? T->warning : T->text);
    if (veh && h2 >= 0) { snprintf(b, sizeof b, "H %.0f%%", h2 * 100); ui_set_text(W.h_h, b); } else ui_set_text(W.h_h, "H --");
    int32_t dcy = vmfd_i(VF_CM_DECOY, -1), noi = vmfd_i(VF_CM_NOISE, -1);
    if (dcy >= 0) snprintf(b, sizeof b, "DECOY %ld", (long)dcy); else snprintf(b, sizeof b, "DECOY --");
    ui_set_text(W.h_decoy, b);
    if (noi >= 0) snprintf(b, sizeof b, "NOISE %ld", (long)noi); else snprintf(b, sizeof b, "NOISE --");
    ui_set_text(W.h_noise, b);
    lv_obj_set_style_bg_opa(W.h_dsq, dcy > 0 ? LV_OPA_COVER : LV_OPA_20, 0);
    lv_obj_set_style_bg_opa(W.h_nsq, noi > 0 ? LV_OPA_COVER : LV_OPA_20, 0);

    // Fuel ring.
    lv_arc_set_value(W.f_h2_arc, h2 >= 0 ? (int32_t)(h2 * 1000) : 0);
    lv_arc_set_value(W.f_qt_arc, qf >= 0 ? (int32_t)(qf * 1000) : 0);
    lv_obj_set_style_arc_color(W.f_h2_arc, C(h2 >= 0 && h2 < 0.15f ? T->warning : T->accent), LV_PART_INDICATOR);
    lv_obj_set_style_arc_color(W.f_qt_arc, C(qf >= 0 && qf < 0.1f ? T->warning : T->accent), LV_PART_INDICATOR);
    if (h2 >= 0) { snprintf(b, sizeof b, "%.0f%%", h2 * 100); fuel_endure(b, sizeof b); } else snprintf(b, sizeof b, "--");
    ui_set_text(W.f_h2_val, b);
    if (qf >= 0) snprintf(b, sizeof b, "%.0f%%", qf * 100); else snprintf(b, sizeof b, veh ? "N/A" : "--");
    ui_set_text(W.f_qt_val, b);
    // Critically low: the readouts flash, as the bars do. Hydrogen only with the engines on (it
    // reads 0 while they're off or starting).
    bool engines = vmfd_b(VF_PWR_ENGINES);
    ui_flash(W.f_h2_val, veh && engines && h2 >= 0 && h2 < 0.15f);
    ui_flash(W.f_qt_val, veh && qf >= 0 && qf < 0.1f);

    // Compass.
    if (veh && vmfd_get_f(VF_HEADING, &v)) {
        snprintf(b, sizeof b, "%03.0f", fmodf(v + 360.0f, 360.0f));
        ui_set_text(W.heading, b);
        int rot = (int)lrintf(270.0f - v);
        lv_scale_set_rotation(W.compass, ((rot % 360) + 360) % 360);
    } else ui_set_text(W.heading, "---");

    // Altitude tape: radar altitude near the ground, sea-level altitude otherwise.
    float alt;
    bool have = veh && (vmfd_get_f(VF_RADAR_ALT, &alt) || vmfd_get_f(VF_ALTITUDE, &alt));
    if (have) {
        bool km = alt >= 1000.0f;
        float val = km ? alt / 1000.0f : alt;
        int unit = km ? 1 : (val < 100 ? 10 : 100);  // one major tick per unit, four on the tape
        int lo = (int)floorf(val / unit) * unit - 2 * unit;
        lv_scale_set_range(W.t_scale, lo, lo + 4 * unit);
        ui_set_text(W.t_unit, km ? "KM" : "M");
        if (km) snprintf(b, sizeof b, g_compact ? "%.1f" : "%.2f", val); else snprintf(b, sizeof b, "%.0f", val);
        ui_set_text(W.t_val, b);
    } else ui_set_text(W.t_val, "--");
    if (veh && vmfd_get_f(VF_VSI, &v)) { snprintf(b, sizeof b, "%+.0f", v); ui_vbar_set(W.vsi, v, b); }
    else ui_vbar_set(W.vsi, 0, "--");

    ui_chip_set(W.c_mode, mm == 1 ? "NAV" : mm == 2 ? "SCM" : mm == 3 ? "STEALTH" : "MODE", mm ? (vmfd_b(VF_MM_SPOOLED) ? SEV_OK : SEV_CAUTION) : SEV_NONE);
    int g = st_gear();
    ui_chip_set(W.c_gear, g == 1 ? "GEAR DN" : g == 0 ? "GEAR UP" : g == 2 ? "GEAR..." : "GEAR", g == 1 ? SEV_GOOD : g == 2 ? SEV_CAUTION : SEV_NONE);
    ui_chip_set(W.c_landed, "LANDED", vmfd_b(VF_LANDED) ? SEV_GOOD : SEV_NONE);
    int dc = st_decoupled();
    ui_chip_set(W.c_cpld, dc == 1 ? "DECOUPLED" : "COUPLED", dc == 1 ? SEV_CAUTION : dc == 0 ? SEV_GOOD : SEV_NONE);
    ui_chip_set(W.c_cruise, "CRUISE", vmfd_i(VF_IFCS_CRUISE, 0) == 3 ? SEV_GOOD : SEV_NONE);
}

// ---- SYS ------------------------------------------------------------------------------------------

static const struct { const char *name; const char *shortname; uint16_t field; const char *action; } POWER[9] = {
    {"Power plants", "Pwr plant", VF_PWR_PLANTS, "v_power_toggle"},
    {"Engines", "Eng", VF_PWR_ENGINES, "v_power_toggle_thrusters"},
    {"Weapons", "Wpn", VF_PWR_WEAPONS, "v_power_toggle_weapons"},
    {"Shld gen", "Sh gen", VF_PWR_SHIELD_GEN, "v_power_toggle_shields"},
    {"Shld emit", "Sh emit", VF_PWR_SHIELD_EMIT, NULL},
    {"Coolers", "Cool", VF_PWR_COOLERS, NULL},
    {"Life support", "Life sup", VF_PWR_LIFE, NULL},
    {"Gravity", "Grav", VF_PWR_GRAVITY, NULL},
    {"Sensors", "Sens", VF_PWR_SENSORS, NULL},
};

static void power_cb(lv_event_t *e) {
    int i = (int)(intptr_t)lv_event_get_user_data(e);
    if (POWER[i].action) vmfd_send_action(POWER[i].action, 0);
    else ui_toast("Display only", SEV_NONE);
}

static void build_sys_origin(void);
static lv_obj_t *power_cols(lv_obj_t *parent, int w, int h);
static void power_cols_update(void);
static void build_sys(void) {
    if (VT_GAME_STYLE && g_layout == VMFD_LAYOUT_MFD) { build_sys_origin(); return; }
    int ch = content_h(), gap = UI_PAD;
    lv_obj_t *cols = columns(s_content, gap);
    // The power split, as the ship's own power screen: output, then a column per group.
    lv_obj_t *sh = grow_panel(cols, "power split", 5);
    lv_obj_set_flex_flow(sh, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(sh, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    W.hull = NULL;
    W.shield_pct = NULL;
    W.face_count = 0;
    (void)ch;
    lv_obj_t *orow = ui_row(sh, g_compact ? 4 : 8);
    lv_obj_set_width(orow, LV_PCT(100));
    lv_obj_set_flex_align(orow, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_END);
    ui_label(orow, F.small, T->dim, ui_up("Output"));
    W.p_out = ui_label(orow, F.value, T->text, "--");
    lv_obj_update_layout(lv_screen_active());
    lv_obj_t *pr = power_cols(sh, 10, lv_obj_get_content_height(sh) - lv_obj_get_height(orow) - (g_compact ? 4 : 8));
    lv_obj_set_width(pr, LV_PCT(100));

    lv_obj_t *pw = grow_panel(cols, "power", 6);
    lv_obj_set_flex_flow(pw, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_flex_align(pw, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_SPACE_EVENLY);
    lv_obj_update_layout(pw);
    int tw = (lv_obj_get_content_width(pw) - 2 * gap) / 3;
    int th = (lv_obj_get_content_height(pw) - 2 * gap) / 3;
    for (int i = 0; i < 9; i++) {
        lv_obj_t *b = lv_button_create(pw);
        lv_obj_set_size(b, tw, th);
        if (T->shape != VT_SHAPE_RECT) ui_shape(b, T->shape);
        lv_obj_set_style_radius(b, T->frame == VT_FRAME_ELBOW ? 14 : T->radius / 2, 0);
        lv_obj_set_style_shadow_width(b, 0, 0);
        lv_obj_set_style_pad_hor(b, g_compact ? 2 : 4, 0);  // not LVGL's default button padding
        lv_obj_set_style_border_width(b, POWER[i].action ? (T->border ? T->border : 1) : 1, 0);
        lv_obj_set_style_border_color(b, C(T->line), 0);
        lv_obj_set_flex_flow(b, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_flex_align(b, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        ui_label(b, F.label, T->dim, ui_up(g_compact ? POWER[i].shortname : POWER[i].name));
        ui_label(b, F.body, T->text, "--");
        lv_obj_add_event_cb(b, power_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
        W.pwr[i] = b;
    }

    ui_action_btn(s_rail, "Power", "v_power_toggle", st_pwr_all, BTN_TAP);
    ui_action_btn(s_rail, "Shields", "v_power_toggle_shields", st_pwr_shields, BTN_TAP);
    ui_action_btn(s_rail, "Thrust", "v_power_toggle_thrusters", st_pwr_engines, BTN_TAP);
    ui_action_btn(s_rail, "Weapons", "v_power_toggle_weapons", st_pwr_weapons, BTN_TAP);
    ui_action_btn(s_rail, "Doors", "v_toggle_all_doors", st_doors, BTN_TAP);
    ui_action_btn(s_rail, "Locks", "v_toggle_all_doorlocks", st_locks, BTN_TAP);
    ui_action_btn(s_rail, "Reset split", "v_engineering_assignment_reset", NULL, BTN_TAP);
}

// ---- SYS, Origin glass style: stat stack | level columns | power list ------------------------------

static void levelcol_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    int v = (int)(intptr_t)lv_obj_get_user_data(o);   // 0..1000, or -1 for unknown
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int segs = g_compact ? 8 : 12, mk = g_compact ? 5 : 8;
    int x1 = a.x1 + mk + 2, x2 = a.x2;
    int h = lv_area_get_height(&a), sh = h / segs, gap = g_compact ? 2 : 3;
    int lit = v < 0 ? 0 : (v * segs + 500) / 1000;
    uint32_t col = v < 0 ? T->line : v < 250 ? T->warning : v < 500 ? T->caution : T->accent;
    for (int i = 0; i < segs; i++) {
        lv_area_t r = {x1, a.y2 - (i + 1) * sh + gap, x2, a.y2 - i * sh};
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.radius = sh / 3;
        d.border_width = 1;
        d.border_color = C(i < lit ? col : T->line);
        d.border_opa = i == lit - 1 ? LV_OPA_COVER : i < lit ? LV_OPA_70 : LV_OPA_40;
        d.bg_color = C(col);
        d.bg_opa = i == lit - 1 ? LV_OPA_COVER : i < lit ? LV_OPA_10 : LV_OPA_TRANSP;
        lv_draw_rect(layer, &d, &r);
    }
    if (v >= 0) {
        // Marker at the level, like the cockpit's slider handles.
        int y = a.y2 - lit * sh + sh / 2;
        if (lit == 0) y = a.y2 - sh / 2;
        lv_draw_triangle_dsc_t t;
        lv_draw_triangle_dsc_init(&t);
        t.bg_color = C(T->text);
        t.bg_opa = LV_OPA_COVER;
        t.p[0].x = a.x1;      t.p[0].y = y - mk / 2;
        t.p[1].x = a.x1 + mk; t.p[1].y = y;
        t.p[2].x = a.x1;      t.p[2].y = y + mk / 2;
        lv_draw_triangle(layer, &t);
    }
}

static lv_obj_t *levelcol(lv_obj_t *parent, const char *label, int w, int h) {
    lv_obj_t *c = ui_col(parent, g_compact ? 3 : 6);
    lv_obj_set_size(c, w, h);
    lv_obj_set_flex_align(c, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_t *bar = ui_box(c);
    lv_obj_set_width(bar, w - 6);
    lv_obj_set_flex_grow(bar, 1);
    lv_obj_set_user_data(bar, (void *)(intptr_t)-1);
    lv_obj_add_event_cb(bar, levelcol_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_t *tag = ui_box(c);
    lv_obj_set_size(tag, w, g_compact ? 20 : 30);
    lv_obj_set_style_bg_color(tag, C(T->lamp_off), 0);
    lv_obj_set_style_bg_opa(tag, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(tag, 1, 0);
    lv_obj_set_style_border_color(tag, C(T->accent2), 0);
    if (T->chrome == VT_CHROME_ORIGIN) ui_shape(tag, VT_SHAPE_SLANT);
    else lv_obj_set_style_radius(tag, T->radius, 0);
    lv_obj_t *l = ui_label(tag, F.small, T->text, ui_up(label));
    lv_obj_center(l);
    return bar;
}

static lv_obj_t *statcell(lv_obj_t *parent, const char *name, int w, int h) {
    lv_obj_t *b = ui_box(parent);
    lv_obj_set_size(b, w, h);
    if (T->variant == VT_VAR_ANVIL) {
        // Anvil: the caption on the screen, the value in a lit block with dark figures.
        lv_obj_t *row = ui_row(b, g_compact ? 4 : 8);
        lv_obj_set_size(row, w, h);
        lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        ui_label(row, F.small, T->text, ui_up(name));
        lv_obj_t *blk = ui_box(row);
        lv_obj_set_size(blk, w * 2 / 5, h - (g_compact ? 6 : 10));
        lv_obj_set_style_bg_color(blk, C(T->accent), 0);
        lv_obj_set_style_bg_opa(blk, LV_OPA_COVER, 0);
        lv_obj_t *v = ui_label(blk, F.body, T->on_accent, "--");
        lv_obj_center(v);
        return v;
    }
    lv_obj_set_style_bg_color(b, C(T->lamp_off), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_70, 0);
    lv_obj_set_style_border_width(b, 1, 0);
    lv_obj_set_style_border_color(b, C(T->accent2), 0);
    if (T->chrome == VT_CHROME_ORIGIN) ui_shape(b, VT_SHAPE_TAB_L);   // Origin: leaning cells
    else lv_obj_set_style_radius(b, T->radius, 0);                     // Aegis: plain rounded boxes
    lv_obj_t *col = ui_col(b, 0);
    lv_obj_set_style_pad_left(col, T->chrome == VT_CHROME_ORIGIN ? h * 0.45f : (g_compact ? 6 : 10), 0);
    lv_obj_align(col, LV_ALIGN_LEFT_MID, 0, 0);
    ui_label(col, F.small, T->dim, ui_up(name));
    return ui_label(col, F.body, T->text, "--");
}

// ---- SYS: power columns, as the ship's own power screen ------------------------------------------
// Each column is as many segments as the ship's default loadout gives it (from the game files).
// The game doesn't send how the segments are set, so a column shows whether its group is on, and
// its buttons press the game's keys: tap + or − for a segment, hold for max or min.

static const struct { const char *name; const char *shortname; uint16_t segs; uint16_t power; const char *inc, *dec, *max, *min; } PCOL[4] = {
    {"Weapons", "Wpn", VF_PWR_SEG_WPN, VF_PWR_WEAPONS, "v_engineering_assignment_weapons_increase", "v_engineering_assignment_weapons_decrease", "v_engineering_assignment_weapons_max", "v_engineering_assignment_weapons_min"},
    {"Engines", "Eng", VF_PWR_SEG_ENG, VF_PWR_ENGINES, "v_engineering_assignment_engine_increase", "v_engineering_assignment_engine_decrease", "v_engineering_assignment_engine_max", "v_engineering_assignment_engine_min"},
    {"Shields", "Shld", VF_PWR_SEG_SHD, VF_PWR_SHIELD_GEN, "v_engineering_assignment_shields_increase", "v_engineering_assignment_shields_decrease", "v_engineering_assignment_shields_max", "v_engineering_assignment_shields_min"},
    {"Coolers", "Cl", VF_PWR_SEG_COOL, VF_PWR_COOLERS, NULL, NULL, NULL, NULL},
};

static int s_pcol_avail;   // the most height a column's segments can take

// user data: segments | (state << 8): state 0 unknown, 1 off, 2 on.
static void pcol_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    intptr_t u = (intptr_t)lv_obj_get_user_data(o);
    int segs = (int)(u & 0xFF), state = (int)(u >> 8);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    if (segs <= 0) segs = 1;
    int h = lv_area_get_height(&a), gap = g_compact ? 2 : 3;
    int sh = h / segs;
    for (int i = 0; i < segs; i++) {
        lv_area_t r = {a.x1, a.y2 - (i + 1) * sh + gap, a.x2, a.y2 - i * sh};
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.radius = sh / 4;
        d.border_width = 1;
        d.border_color = C(state == 2 ? T->accent : T->line);
        d.border_opa = state == 2 ? LV_OPA_COVER : LV_OPA_50;
        d.bg_color = C(T->accent);
        d.bg_opa = state == 2 ? LV_OPA_30 : LV_OPA_TRANSP;
        lv_draw_rect(layer, &d, &r);
    }
}

static void pcol_btn_cb(lv_event_t *e) {
    const char *a = lv_event_get_user_data(e);
    if (a) vmfd_send_action(a, 0);
}

static lv_obj_t *pcol_btn(lv_obj_t *parent, const char *sym, const char *tap, const char *hold, int w) {
    lv_obj_t *b = lv_button_create(parent);
    (void)w;
    lv_obj_set_size(b, LV_PCT(100), g_compact ? 20 : 30);
    lv_obj_set_style_shadow_width(b, 0, 0);
    lv_obj_set_style_radius(b, T->radius / 2, 0);
    lv_obj_set_style_bg_color(b, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(b, 1, 0);
    lv_obj_set_style_border_color(b, C(T->accent2), 0);
    lv_obj_t *l = ui_label(b, F.body, T->text, sym);
    lv_obj_center(l);
    lv_obj_add_event_cb(b, pcol_btn_cb, LV_EVENT_SHORT_CLICKED, (void *)tap);
    lv_obj_add_event_cb(b, pcol_btn_cb, LV_EVENT_LONG_PRESSED, (void *)hold);
    return b;
}

// The ship's own columns (pwr_layout from the bridge, from its default loadout): a code and the
// segments for each; without it, the four groups. s_pl_n columns, s_pl_seg[i] segments,
// s_pl_kind[i] = PCOL index (0-3) for a group with buttons, else 4 + an index into PL_MORE.
static const struct { char code; const char *name, *shortname; uint16_t power; } PL_MORE[] = {
    {'L', "Life", "Life", VF_PWR_LIFE}, {'R', "Radar", "Rdr", VF_PWR_SENSORS}, {'Q', "Quantum", "QT", 0},
    {'I', "QED", "QED", 0}, {'P', "EMP", "EMP", 0}, {'T', "Tractor", "Trac", 0}, {'M', "Mining", "Mine", 0},
    {'V', "Salvage", "Salv", 0}, {'N', "Scanner", "Scan", 0},
};
static int s_pl_n, s_pl_kind[12], s_pl_seg[12];
static char s_pl_sig[96];

static void power_layout_parse(void) {
    char lay[96];
    const char *g = vmfd_get_s(VF_PWR_LAYOUT);
    snprintf(lay, sizeof lay, "%s", g ? g : "");
    snprintf(s_pl_sig, sizeof s_pl_sig, "%s", lay);
    s_pl_n = 0;
    for (char *t = strtok(lay, "|"); t && s_pl_n < 12; t = strtok(NULL, "|")) {
        if (!t[0]) continue;
        int n = atoi(t + 1), k = -1;
        static const char main4[4] = {'W', 'E', 'S', 'C'};
        for (int i = 0; i < 4; i++) if (t[0] == main4[i]) k = i;
        for (int i = 0; k < 0 && i < (int)(sizeof PL_MORE / sizeof PL_MORE[0]); i++) if (t[0] == PL_MORE[i].code) k = 4 + i;
        if (k < 0) continue;
        s_pl_kind[s_pl_n] = k;
        s_pl_seg[s_pl_n++] = n;
    }
    if (!s_pl_n) for (int i = 0; i < 4; i++) { s_pl_kind[i] = i; s_pl_seg[i] = -1; s_pl_n = 4; }
}

static void pl_rebuild(void *u) { (void)u; ui_rebuild(); }

// True when the ship's layout has changed since the page was built (the page is then rebuilt).
static bool ui_power_layout_changed(void) {
    const char *g = vmfd_get_s(VF_PWR_LAYOUT);
    char lay[96];
    snprintf(lay, sizeof lay, "%s", g ? g : "");
    return strcmp(lay, s_pl_sig) != 0;
}

// The power columns in `parent`, w wide and h high. Returns the row.
static lv_obj_t *power_cols(lv_obj_t *parent, int w, int h) {
    lv_obj_t *row = ui_row(parent, g_compact ? 3 : 6);
    // A share of whatever width the row gets (a fixed width overflowed StarTrip's narrow panel).
    lv_obj_set_size(row, w, h);
    lv_obj_set_style_max_width(row, LV_PCT(100), 0);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_END);
    power_layout_parse();
    int cw = g_compact ? 50 : 80;
    int pct = 88 / s_pl_n;
    bool tight = g_compact || s_pl_n > 6;
    for (int i = 0; i < 12; i++) W.p_col[i] = NULL;
    for (int i = 0; i < s_pl_n; i++) {
        int k = s_pl_kind[i];
        lv_obj_t *c = ui_col(row, g_compact ? 2 : 4);
        lv_obj_set_size(c, 1, h);
        lv_obj_set_flex_grow(c, 1);
        (void)pct;
        lv_obj_set_style_max_width(c, cw, 0);
        lv_obj_set_flex_align(c, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        if (k < 4 && PCOL[k].inc) pcol_btn(c, LV_SYMBOL_PLUS, PCOL[k].inc, PCOL[k].max, cw);
        lv_obj_t *bar = ui_box(c);
        lv_obj_set_width(bar, LV_PCT(88));
        lv_obj_set_height(bar, 10);
        lv_obj_set_user_data(bar, (void *)(intptr_t)0);
        lv_obj_add_event_cb(bar, pcol_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
        W.p_col[i] = bar;
        if (k < 4 && PCOL[k].dec) pcol_btn(c, LV_SYMBOL_MINUS, PCOL[k].dec, PCOL[k].min, cw);
        const char *nm = k < 4 ? (tight ? PCOL[k].shortname : PCOL[k].name) : (tight ? PL_MORE[k - 4].shortname : PL_MORE[k - 4].name);
        char one[2] = {k < 4 ? "WESC"[k] : PL_MORE[k - 4].code, 0};
        if (g_compact && s_pl_n > 6) nm = one;   // a small screen with many columns: one letter each
        lv_obj_t *lb = ui_label(c, F.small, T->text, ui_up(nm));
        lv_label_set_long_mode(lb, LV_LABEL_LONG_CLIP);
        lv_obj_set_width(lb, LV_PCT(100));
        lv_obj_set_style_text_align(lb, LV_TEXT_ALIGN_CENTER, 0);
    }
    // What's left for the segments once the buttons and the name are in.
    int btn = g_compact ? 20 : 30, gapc = g_compact ? 2 : 4;
    s_pcol_avail = h - 2 * btn - lv_font_get_line_height(F.small) - 4 * gapc;
    if (s_pcol_avail < 40) s_pcol_avail = 40;
    return row;
}

static void power_cols_update(void) {
    // Another ship (another layout): build the page again.
    if (W.p_col[0] && ui_power_layout_changed()) { snprintf(s_pl_sig, sizeof s_pl_sig, "%s", vmfd_get_s(VF_PWR_LAYOUT) ? vmfd_get_s(VF_PWR_LAYOUT) : ""); lv_async_call(pl_rebuild, NULL); return; }
    int32_t out = 0;
    char b[24];
    for (int i = 0; i < s_pl_n && i < 12; i++) {
        if (!W.p_col[i]) continue;
        int32_t n = 0;
        bool on = false;
        int k = s_pl_kind[i];
        if (s_pl_seg[i] >= 0) n = s_pl_seg[i];
        else vmfd_get_i(PCOL[k].segs, &n);
        uint16_t pf = k < 4 ? PCOL[k].power : PL_MORE[k - 4].power;
        int st = pf && vmfd_get_b(pf, &on) ? (on ? 2 : 1) : 0;
        intptr_t u = (n > 0 ? (n > 40 ? 40 : n) : 4) | (st << 8);
        if ((intptr_t)lv_obj_get_user_data(W.p_col[i]) != u) {
            lv_obj_set_user_data(W.p_col[i], (void *)u);
            // Short boxes like the game's, stacked from the bottom; a big column fills the height.
            int segs = (int)(u & 0xFF), per = g_compact ? 22 : 34;
            int hh = segs * per;
            if (hh > s_pcol_avail) hh = s_pcol_avail;
            lv_obj_set_height(W.p_col[i], hh);
            lv_obj_invalidate(W.p_col[i]);
        }
    }
    if (W.p_out) {
        if (vmfd_get_i(VF_PWR_OUTPUT, &out) && out > 0) { snprintf(b, sizeof b, "%ld", (long)out); ui_set_text(W.p_out, b); }
        else ui_set_text(W.p_out, "--");
    }
}

static void build_sys_origin(void) {
    int cw = content_w(), ch = content_h(), gap = UI_PAD;
    lv_obj_t *row = ui_row(s_content, gap * 2);
    lv_obj_set_size(row, cw, ch);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);

    int sw = cw * 27 / 100;
    lv_obj_t *stack = ui_col(row, g_compact ? 2 : 4);
    lv_obj_set_size(stack, sw, ch);
    int cellh = (ch - (g_compact ? 2 : 4) * 4) * 2 / 11;
    static const char *names[4] = {"Shield", "Hull", "Hydrogen", "Quantum"};
    for (int i = 0; i < 4; i++) W.o_stat[i] = statcell(stack, names[i], sw, cellh);
    lv_obj_t *out = ui_box(stack);
    lv_obj_set_width(out, sw);
    lv_obj_set_flex_grow(out, 1);
    lv_obj_set_style_border_width(out, 1, 0);
    lv_obj_set_style_border_color(out, C(T->accent2), 0);
    lv_obj_set_style_bg_color(out, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(out, LV_OPA_50, 0);
    if (T->chrome == VT_CHROME_ORIGIN) ui_shape(out, UI_SHAPE_SCREEN);
    else lv_obj_set_style_radius(out, T->radius, 0);
    lv_obj_t *oc = ui_col(out, 0);
    lv_obj_center(oc);
    lv_obj_set_flex_align(oc, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(oc, F.small, T->dim, ui_up("Output"));
    W.p_out = ui_label(oc, F.value, T->text, "--");
    W.o_out = ui_label(oc, F.small, T->dim, "--/09");

    float faces[4];
    int n = vmfd_get_f4(VF_SHIELD_FACES, faces);
    W.face_count = n > 0 ? n : 4;
    static const char *fn4l[4] = {"Front", "Back", "Left", "Right"}, *fn4s[4] = {"Frt", "Bck", "Lft", "Rgt"};
    const char *const *fn4 = g_compact ? fn4s : fn4l;
    static const char *fn2[2] = {"Front", "Back"};
    int pl = cw * 22 / 100;
    int ncol = W.face_count + 1;
    int colw = (cw - sw - pl - gap * 6) / ncol - gap * 2;
    if (colw > (g_compact ? 44 : 70)) colw = g_compact ? 44 : 70;
    (void)fn4; (void)fn2; (void)colw;
    for (int i = 0; i < 5; i++) W.o_cols[i] = NULL;
    // The power split, as the ship's own power screen.
    power_cols(row, cw - sw - pl - gap * 4, ch);

    lv_obj_t *list = ui_col(row, 0);
    lv_obj_set_size(list, pl, ch);
    lv_obj_set_flex_align(list, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    for (int i = 0; i < 9; i++) {
        lv_obj_t *r = lv_button_create(list);
        lv_obj_remove_style_all(r);
        lv_obj_set_size(r, pl, ch / 9);
        lv_obj_add_event_cb(r, power_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
        lv_obj_set_style_border_side(r, LV_BORDER_SIDE_BOTTOM, 0);
        lv_obj_set_style_border_width(r, 1, 0);
        lv_obj_set_style_border_color(r, C(T->line), 0);
        lv_obj_set_style_border_opa(r, LV_OPA_50, 0);
        lv_obj_t *l = ui_label(r, F.small, T->text, g_compact ? POWER[i].shortname : POWER[i].name);
        ui_tick_label(l);
        lv_obj_align(l, LV_ALIGN_LEFT_MID, 0, 0);
        lv_obj_t *d = ui_box(r);
        int ds = g_compact ? 8 : 12;
        lv_obj_set_size(d, ds, ds);
        lv_obj_align(d, LV_ALIGN_RIGHT_MID, -2, 0);
        lv_obj_set_style_border_width(d, 1, 0);
        lv_obj_set_style_border_color(d, C(T->accent2), 0);
        W.o_pwr_dot[i] = d;
    }

    ui_action_btn(s_rail, "Power", "v_power_toggle", st_pwr_all, BTN_TAP);
    ui_action_btn(s_rail, "Shields", "v_power_toggle_shields", st_pwr_shields, BTN_TAP);
    ui_action_btn(s_rail, "Thrust", "v_power_toggle_thrusters", st_pwr_engines, BTN_TAP);
    ui_action_btn(s_rail, "Weapons", "v_power_toggle_weapons", st_pwr_weapons, BTN_TAP);
    ui_action_btn(s_rail, "Doors", "v_toggle_all_doors", st_doors, BTN_TAP);
    ui_action_btn(s_rail, "Locks", "v_toggle_all_doorlocks", st_locks, BTN_TAP);
    ui_action_btn(s_rail, "Reset split", "v_engineering_assignment_reset", NULL, BTN_TAP);
}

static void levelcol_set(lv_obj_t *bar, bool known, float v) {
    intptr_t nv = known ? (intptr_t)(v * 1000) : -1;
    if (nv > 1000) nv = 1000;
    if (nv < -1) nv = 0;
    if ((intptr_t)lv_obj_get_user_data(bar) != nv) {
        lv_obj_set_user_data(bar, (void *)nv);
        lv_obj_invalidate(bar);
    }
}

static void update_sys_origin(void) {
    char b[24];
    float faces[4], v;
    int n = vmfd_get_f4(VF_SHIELD_FACES, faces);
    if (n && n != W.face_count) { pages_build(PG_SYS, s_content, s_rail); return; }
    for (int i = 0; i < W.face_count; i++) if (W.o_cols[i]) levelcol_set(W.o_cols[i], i < n, i < n ? faces[i] : 0);
    bool hk = vmfd_get_f(VF_HULL, &v);
    if (W.o_cols[W.face_count]) levelcol_set(W.o_cols[W.face_count], hk, v);
    power_cols_update();
    static const uint16_t sf[4] = {VF_SHIELD_LEVEL, VF_HULL, VF_H2_FUEL, VF_QT_FUEL};
    for (int i = 0; i < 4; i++) {
        if (vmfd_get_f(sf[i], &v)) {
            fmt_pct(b, sizeof b, v);
            ui_set_text(W.o_stat[i], b);
            if (T->variant != VT_VAR_ANVIL) ui_set_color(W.o_stat[i], v < 0.25f ? T->warning : T->text);
        } else ui_set_text(W.o_stat[i], "--");
    }
    int on_n = 0, known_n = 0;
    for (int i = 0; i < 9; i++) {
        bool on;
        bool known = vmfd_get_b(POWER[i].field, &on);
        known_n += known;
        on_n += known && on;
        lv_obj_set_style_bg_color(W.o_pwr_dot[i], C(T->accent), 0);
        lv_obj_set_style_bg_opa(W.o_pwr_dot[i], known && on ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
    }
    if (known_n) { snprintf(b, sizeof b, "%d/9 on", on_n); ui_set_text(W.o_out, b); }
    else ui_set_text(W.o_out, "--/9 on");
}

static void update_sys(void) {
    if (VT_GAME_STYLE && g_layout == VMFD_LAYOUT_MFD) { update_sys_origin(); return; }
    char b[24];
    float faces[4];
    int n = vmfd_get_f4(VF_SHIELD_FACES, faces);
    power_cols_update();
    if (W.face_count && n && n != W.face_count) { pages_build(PG_SYS, s_content, s_rail); return; }
    for (int i = 0; i < W.face_count; i++) {
        float r = i < n ? faces[i] : 0;
        lv_arc_set_value(W.faces[i], (int32_t)(r * 1000));
        int sev = n ? sev_low(r, 0.5f, 0.25f) : SEV_NONE;
        lv_obj_set_style_arc_color(W.faces[i], C(sev == SEV_OK ? T->accent : ui_sev_color(sev)), LV_PART_INDICATOR);
    }
    float v;
    if (W.shield_pct) {
        if (vmfd_get_f(VF_SHIELD_LEVEL, &v)) { fmt_pct(b, sizeof b, v); ui_set_text(W.shield_pct, b); ui_set_color(W.shield_pct, v < 0.25f ? T->warning : T->text); }
        else ui_set_text(W.shield_pct, vmfd_b(VF_VEH_PRESENT) ? "OFF" : "--");
    }
    if (W.hull) {
        if (vmfd_get_f(VF_HULL, &v)) { fmt_pct(b, sizeof b, v); ui_barrow_set(W.hull, v, b, sev_low(v, 0.5f, 0.25f)); }
        else ui_barrow_set(W.hull, 0, "--", SEV_NONE);
    }
    for (int i = 0; i < 9; i++) {
        bool on;
        bool known = vmfd_get_b(POWER[i].field, &on);
        lv_obj_t *t = lv_obj_get_child(W.pwr[i], 0), *val = lv_obj_get_child(W.pwr[i], 1);
        uint32_t bg = T->panel2, fg = T->text, tfg = T->dim;
        if (known && on) { bg = T->accent; fg = T->on_accent; tfg = T->on_accent; }
        if (T->frame == VT_FRAME_GLASS) {
            bg = T->lamp_off;
            fg = known && on ? T->accent : T->dim;
            tfg = T->text;
            lv_obj_set_style_border_color(W.pwr[i], C(known && on ? T->accent : T->line), 0);
        }
        lv_obj_set_style_bg_color(W.pwr[i], C(bg), 0);
        lv_obj_set_style_bg_opa(W.pwr[i], (known && on) || !(T->flags & VT_FLAG_OUTLINE) ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
        ui_set_text(val, known ? (on ? "ON" : "OFF") : "--");
        ui_set_color(val, fg);
        ui_set_color(t, tfg);
    }
}

// ---- QT -------------------------------------------------------------------------------------------

static lv_obj_t *ring(lv_obj_t *parent, int size, int width, uint32_t color) {
    lv_obj_t *a = lv_arc_create(parent);
    lv_obj_set_size(a, size, size);
    lv_obj_center(a);
    lv_arc_set_bg_angles(a, 0, 360);
    lv_arc_set_rotation(a, 270);
    lv_arc_set_range(a, 0, 1000);
    lv_obj_remove_style(a, NULL, LV_PART_KNOB);
    lv_obj_remove_flag(a, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_style_arc_width(a, (T->flags & VT_FLAG_OUTLINE) ? 2 : width, 0);
    lv_obj_set_style_arc_width(a, width, LV_PART_INDICATOR);
    lv_obj_set_style_arc_color(a, C(T->line), 0);
    lv_obj_set_style_arc_opa(a, LV_OPA_60, 0);
    lv_obj_set_style_arc_color(a, C(color), LV_PART_INDICATOR);
    lv_obj_set_style_arc_rounded(a, T->radius > 0, LV_PART_INDICATOR);
    return a;
}

static void build_qt(void) {
    int ch = content_h(), gap = UI_PAD;
    lv_obj_t *cols = columns(s_content, gap);
    lv_obj_t *drive = grow_panel(cols, "quantum drive", 5);
    lv_obj_set_flex_align(drive, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_flex_flow(drive, LV_FLEX_FLOW_COLUMN);
    lv_obj_update_layout(drive);
    int d = lv_obj_get_content_height(drive) - 4;
    int maxw = content_w() * 5 / 9 - gap - UI_PAD * 2 - 6;
    if (d > maxw) d = maxw;
    if (d > lv_obj_get_content_width(drive) - 8) d = lv_obj_get_content_width(drive) - 8;  // the panel's real inside
    if (d < 60) d = 60;
    (void)ch;
    lv_obj_t *box = ui_box(drive);
    lv_obj_set_size(box, d, d);
    W.qt_warp = ui_warp(box, d);   // behind the rings
    int w = T->frame == VT_FRAME_GLASS ? (g_compact ? 5 : 8) : (g_compact ? 10 : 16);
    W.qt_spool = ring(box, d, w, T->accent);
    W.qt_calib = ring(box, d - 2 * w - 8, w, T->accent2);
    lv_obj_t *col = ui_col(box, 0);
    lv_obj_set_flex_align(col, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_center(col);
    // The panel can settle narrower once the columns share out their width: keep the rings inside.
    lv_obj_update_layout(drive);
    int dd = lv_obj_get_content_width(drive) - 4;
    if (lv_obj_get_content_height(drive) - 4 < dd) dd = lv_obj_get_content_height(drive) - 4;
    if (dd < d && dd > 40) {
        lv_obj_set_size(box, dd, dd);
        lv_obj_set_size(W.qt_spool, dd, dd);
        lv_obj_set_size(W.qt_calib, dd - 2 * w - 8, dd - 2 * w - 8);
        lv_obj_set_size(W.qt_warp, dd, dd);
    }
    W.qt_state = ui_label(col, g_compact ? F.body : F.value, T->text, "--");
    W.qt_pct = ui_label(col, F.small, T->dim, "");

    lv_obj_t *info = grow_panel(cols, "travel", 4);
    lv_obj_set_flex_flow(info, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(info, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    W.qt_dest = ui_readout(info, "destination", F.value);
    lv_label_set_long_mode(lv_obj_get_child(W.qt_dest, 1), LV_LABEL_LONG_DOT);
    lv_obj_set_width(lv_obj_get_child(W.qt_dest, 1), LV_PCT(100));
    lv_obj_set_width(W.qt_dest, LV_PCT(100));
    W.qt_eta = ui_readout(info, "eta", F.big);
    W.qt_spare = ui_readout(info, "contract", F.body);
    W.qt_dist = ui_readout(info, "distance", F.value);
    W.qt_speed = ui_readout(info, "speed", F.body);
    W.qt_fuel = ui_barrow(info, "quantum fuel");

    ui_action_btn(s_rail, "QT mode", "v_set_quantum_mode", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Engage", "v_toggle_qdrive_engagement", st_qt, BTN_TAP);
    ui_action_btn(s_rail, "NAV", "v_master_mode_set_nav", NULL, BTN_TAP);
    ui_action_btn(s_rail, "SCM", "v_master_mode_set_scm", NULL, BTN_TAP);
}

static void update_qt(void) {
    char b[32];
    ui_warp_update(W.qt_warp);
    int32_t s = vmfd_i(VF_QT_STATE, 0);
    static const char *names[] = {"--", "OFF", "IDLE", "ALIGNING", "TRAVELING", "COOLDOWN"};
    float spool = vmfd_f(VF_QT_SPOOL, 0), calib = vmfd_f(VF_QT_CALIB, 0);
    // Idle with the drive fully spooled: READY, flashing, as the drive is set to jump.
    bool ready = s == 2 && spool >= 0.99f;
    ui_set_text(W.qt_state, ui_up(ready ? "READY" : names[s >= 0 && s <= 5 ? s : 0]));
    if (ready) ui_set_color(W.qt_state, (vmfd_millis() / 500) & 1 ? T->dim : T->ok);
    else ui_set_color(W.qt_state, s == 4 ? T->accent : s == 5 ? T->caution : T->text);
    if (s == 4) { spool = 1; calib = 1; }
    lv_arc_set_value(W.qt_spool, (int32_t)(spool * 1000));
    lv_arc_set_value(W.qt_calib, (int32_t)(calib * 1000));
    lv_obj_set_style_arc_color(W.qt_spool, C(s == 5 ? T->caution : T->accent), LV_PART_INDICATOR);
    if (s == 3) snprintf(b, sizeof b, "SPOOL %.0f%%  CAL %.0f%%", spool * 100, calib * 100);
    else b[0] = 0;
    ui_set_text(W.qt_pct, b);
    const char *dest = vmfd_get_s(VF_QT_DEST);
    ui_readout_set(W.qt_dest, dest ? dest : "--", dest ? SEV_OK : SEV_NONE);
    float v;
    if (vmfd_get_f(VF_QT_ETA, &v)) { ui_fmt_duration(b, sizeof b, v); ui_readout_set(W.qt_eta, b, SEV_OK); }
    else ui_readout_set(W.qt_eta, "--:--", SEV_NONE);
    if (vmfd_get_f(VF_QT_REMAINING, &v)) { ui_fmt_distance(b, sizeof b, v); ui_readout_set(W.qt_dist, b, SEV_OK); }
    else ui_readout_set(W.qt_dist, "--", SEV_NONE);
    if (vmfd_get_f(VF_SPEED, &v)) {
        const char *unit;
        char n[24];
        ui_fmt_speed(n, sizeof n, v, &unit);
        snprintf(b, sizeof b, "%s %s", n, unit);
        ui_readout_set(W.qt_speed, b, SEV_OK);
    } else ui_readout_set(W.qt_speed, "--", SEV_NONE);
    if (vmfd_get_f(VF_QT_FUEL, &v)) { fmt_pct(b, sizeof b, v); fuel_jumps(b, sizeof b); ui_barrow_set(W.qt_fuel, v, b, sev_low(v, 0.25f, 0.1f)); }
    else ui_barrow_set(W.qt_fuel, 0, "--", SEV_NONE);
    // The tracked contract's deadline against the arrival.
    if (vmfd_get_f(VF_QT_SPARE_S, &v)) {
        char d[24];
        ui_fmt_duration(d, sizeof d, fabsf(v));
        snprintf(b, sizeof b, v >= 0 ? "%s to spare" : "%s late", d);
        ui_readout_set(W.qt_spare, b, v < 0 ? SEV_WARNING : v < 120 ? SEV_CAUTION : SEV_GOOD);
    } else ui_readout_set(W.qt_spare, "--", SEV_NONE);
}

// ---- WPN ------------------------------------------------------------------------------------------

static void build_wpn(void) {
    int gap = UI_PAD;
    lv_obj_t *cols = columns(s_content, gap);
    lv_obj_t *wl = grow_panel(cols, "weapons", 6);
    lv_obj_set_flex_flow(wl, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(wl, g_compact ? 2 : 4, 0);
    lv_obj_t *head = ui_row(wl, gap);
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    if (T->frame == VT_FRAME_GLASS && !g_compact) {
        lv_obj_t *cap = ui_label(wl, F.small, T->dim, "Group    Preset");
        lv_obj_move_to_index(cap, lv_obj_get_index(head));
    }
    W.w_preset = ui_label(head, g_compact ? F.body : F.value, T->accent, "--");
    lv_obj_set_flex_grow(W.w_preset, 1);
    lv_label_set_long_mode(W.w_preset, LV_LABEL_LONG_DOT);
    lv_obj_set_height(W.w_preset, lv_font_get_line_height(g_compact ? F.body : F.value));
    W.w_ready = ui_label(head, g_compact ? F.label : F.body, T->text, "");
    bool glass = T->frame == VT_FRAME_GLASS;
    int rs = g_compact ? 14 : 22, rcol = g_compact ? 30 : 48;
    if (glass) {
        lv_obj_t *hr = ui_row(wl, 4);
        lv_obj_t *hn = ui_label(hr, F.small, T->dim, "Weapon");
        lv_obj_set_flex_grow(hn, 1);
        const char *heads[3] = {"PWR", "RDY", "GRP"};
        for (int k = 0; k < (g_compact ? 2 : 3); k++) {
            lv_obj_t *h = ui_label(hr, F.small, T->dim, heads[k]);
            lv_obj_set_width(h, rcol);
            lv_obj_set_style_text_align(h, LV_TEXT_ALIGN_CENTER, 0);
        }
    }
    for (int i = 0; i < 8; i++) {
        lv_obj_t *r = ui_row(wl, 4);
        lv_obj_t *name = ui_label(r, F.body, T->text, "");
        lv_obj_set_flex_grow(name, 1);
        lv_label_set_long_mode(name, LV_LABEL_LONG_DOT);
        lv_obj_set_height(name, lv_font_get_line_height(F.body));
        if (glass && T->variant == VT_VAR_ANVIL) {
            // Anvil: each gun on a lit band.
            lv_obj_set_style_bg_color(r, C(T->panel2), 0);
            lv_obj_set_style_bg_opa(r, LV_OPA_COVER, 0);
            lv_obj_set_style_margin_bottom(r, 3, 0);
        }
        if (glass) {
            if (T->chrome != VT_CHROME_STD) ui_tick_label(name);
            else {
                char t[8];
                snprintf(t, sizeof t, "%s", LV_SYMBOL_RIGHT);
                (void)t;
                lv_obj_set_style_pad_left(name, 8, 0);
            }
            lv_obj_set_style_border_side(r, LV_BORDER_SIDE_BOTTOM, 0);
            lv_obj_set_style_border_width(r, 1, 0);
            lv_obj_set_style_border_color(r, C(T->line), 0);
            lv_obj_set_style_border_opa(r, LV_OPA_50, 0);
            lv_obj_set_style_pad_ver(r, 0, 0);
            lv_obj_set_height(r, rs + (g_compact ? 8 : 18));
            for (int k = 0; k < (g_compact ? 2 : 3); k++) {
                lv_obj_t *cell = ui_box(r);
                lv_obj_set_size(cell, rcol, LV_PCT(100));
                if (k == 0) {
                    // The selected column gets a lit band, as in the cockpit's group table.
                    lv_obj_set_style_bg_color(cell, C(T->panel2), 0);
                    lv_obj_set_style_bg_opa(cell, LV_OPA_70, 0);
                }
                lv_obj_center(ui_radio(cell, rs));
            }
        } else {
            ui_chip(r, "PWR");
            ui_chip(r, "RDY");
            if (!g_compact) ui_chip(r, "GRP");
        }
        W.w_rows[i] = r;
    }
    lv_obj_t *right = ui_box(cols);
    lv_obj_set_height(right, LV_PCT(100));
    lv_obj_set_flex_grow(right, 4);
    lv_obj_set_flex_flow(right, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(right, gap, 0);
    lv_obj_t *cm = ui_panel(right, g_compact ? "decoys" : "countermeasures");
    lv_obj_set_flex_grow(lv_obj_get_parent(cm), 1);
    lv_obj_set_width(lv_obj_get_parent(cm), LV_PCT(100));
    lv_obj_t *cmr = ui_row(cm, gap * 3);
    lv_obj_set_flex_align(cmr, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    W.w_decoy = ui_readout(cmr, "decoy", F.big);
    W.w_noise = ui_readout(cmr, "noise", F.big);
    if (T->frame == VT_FRAME_GLASS) {
        // A slanted stat panel, like the cockpit's power readouts.
        lv_obj_set_style_bg_color(cmr, C(T->panel), 0);
        lv_obj_set_style_bg_opa(cmr, LV_OPA_COVER, 0);
        lv_obj_set_style_border_width(cmr, 1, 0);
        lv_obj_set_style_border_color(cmr, C(T->accent2), 0);
        lv_obj_set_style_pad_ver(cmr, 6, 0);
        lv_obj_set_style_pad_hor(cmr, g_compact ? 26 : 40, 0);
        if (T->chrome == VT_CHROME_ORIGIN) ui_shape(cmr, VT_SHAPE_SLANT);
        else { lv_obj_set_style_radius(cmr, T->radius, 0); lv_obj_set_style_pad_hor(cmr, g_compact ? 10 : 20, 0); }
    }
    lv_obj_t *st = ui_panel(right, "settings");
    lv_obj_set_flex_grow(lv_obj_get_parent(st), 1);
    lv_obj_set_width(lv_obj_get_parent(st), LV_PCT(100));
    lv_obj_set_flex_flow(st, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(st, 4, 0);
    lv_obj_set_style_pad_column(st, 4, 0);
    static const char *names[5] = {"GIMBAL LOCK", "STAGGER", "LAG PIP", "FADE PIP", "PRECISION"};
    static const char *short_names[5] = {"GIMBAL", "STAGGER", "LAG", "FADE", "PREC"};  // the 3.5" screen
    for (int i = 0; i < 5; i++) W.w_set[i] = ui_chip(st, g_compact ? short_names[i] : names[i]);

    ui_action_btn(s_rail, "Gimbal", "v_weapon_gimbals_state_toggle", st_gimbal, BTN_TAP);
    ui_action_btn(s_rail, "Stagger", "v_weapon_staggered_fire_toggle", st_stagger, BTN_TAP);
    ui_action_btn(s_rail, "Lead/Lag", "v_weapon_pip_toggle_lead_lag", st_lag, BTN_TAP);
    ui_action_btn(s_rail, "Fade", "v_weapon_pip_fade_toggle", st_fade, BTN_TAP);
    ui_action_btn(s_rail, "Precision", "v_weapon_pip_prec_line_toggle", st_prec, BTN_TAP);
    ui_action_btn(s_rail, "Ping", "v_invoke_ping", NULL, BTN_HOLD);
}

static void update_wpn(void) {
    char b[32];
    bool present = vmfd_b(VF_WPN_PRESENT);
    const char *preset = vmfd_get_s(VF_WPN_PRESET);
    ui_set_text(W.w_preset, present ? (preset ? ui_up(preset) : "PRESET") : ui_up("no weapons"));
    ui_set_color(W.w_preset, present ? T->accent : T->dim);
    int32_t ready = vmfd_i(VF_WPN_READY, 0), count = vmfd_i(VF_WPN_COUNT, 0);
    if (present) snprintf(b, sizeof b, "%ld/%ld %s", (long)ready, (long)count, ui_up("ready")); else b[0] = 0;
    ui_set_text(W.w_ready, b);
    ui_set_color(W.w_ready, ready < count ? T->caution : T->text);
    for (int i = 0; i < 8; i++) {
        const char *name = present ? vmfd_get_s((uint16_t)(VF_WPN0_NAME + i)) : NULL;
        lv_obj_t *r = W.w_rows[i];
        if (!name) { lv_obj_add_flag(r, LV_OBJ_FLAG_HIDDEN); continue; }
        lv_obj_remove_flag(r, LV_OBJ_FLAG_HIDDEN);
        if (T->chrome == VT_CHROME_STD) {
            // Aegis and Anvil list each gun by its short name, in capitals.
            char sn[24];
            ui_weapon_short(sn, sizeof sn, name);
            ui_set_text(lv_obj_get_child(r, 0), ui_up(sn));
        } else ui_set_text(lv_obj_get_child(r, 0), name);
        int32_t f = vmfd_i((uint16_t)(VF_WPN0_FLAGS + i), 0);
        if (T->frame == VT_FRAME_GLASS) {
            for (int k = 0; k < (g_compact ? 2 : 3); k++)
                ui_radio_set(lv_obj_get_child(lv_obj_get_child(r, k + 1), 0), (f >> k) & 1);
            continue;
        }
        ui_chip_set(lv_obj_get_child(r, 1), NULL, (f & 1) ? SEV_GOOD : SEV_NONE);
        ui_chip_set(lv_obj_get_child(r, 2), NULL, (f & 2) ? SEV_GOOD : ((f & 1) ? SEV_CAUTION : SEV_NONE));
        if (!g_compact) ui_chip_set(lv_obj_get_child(r, 3), NULL, (f & 4) ? SEV_GOOD : SEV_NONE);
    }
    int32_t dcy = vmfd_i(VF_CM_DECOY, -1), noi = vmfd_i(VF_CM_NOISE, -1);
    if (present && dcy >= 0) { snprintf(b, sizeof b, "%ld", (long)dcy); ui_readout_set(W.w_decoy, b, dcy <= 4 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.w_decoy, "--", SEV_NONE);
    if (present && noi >= 0) { snprintf(b, sizeof b, "%ld", (long)noi); ui_readout_set(W.w_noise, b, noi <= 2 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.w_noise, "--", SEV_NONE);
    uint16_t f[5] = {VF_GIMBALS_LOCKED, VF_STAGGERED, VF_LAG_PIPS, VF_FADING_PIPS, VF_PRECISION_LINES};
    for (int i = 0; i < 5; i++) ui_chip_set(W.w_set[i], NULL, present && vmfd_b(f[i]) ? SEV_GOOD : SEV_NONE);
}

// ---- IFCS -----------------------------------------------------------------------------------------

static const struct { const char *name; uint16_t field; const char *action; } IFCS[12] = {
    {"Coupled", VF_IFCS_COUPLED, "v_ifcs_vector_decoupling_toggle"},
    {"ESP", VF_IFCS_ESP, "v_ifcs_toggle_esp"},
    {"Grav comp", VF_IFCS_GRAVCOMP, "v_ifcs_gravity_compensation_toggle"},
    {"G-safe", VF_IFCS_GSAFE, "v_ifcs_toggle_gforce_safety"},
    {"Cruise", VF_IFCS_CRUISE, ""},
    {"Limiter", VF_IFCS_LIMITER, "v_ifcs_speed_limiter_toggle"},
    {"Prox", VF_IFCS_PROX, "v_ifcs_proximity_assist_toggle"},
    {"Prox land", VF_IFCS_PROX_LAND, ""},
    {"Stability", VF_IFCS_STABILITY, "v_ifcs_stability_toggle"},
    {"Core", VF_IFCS_CORE, "v_ifcs_core_toggle"},
    {"Wind", VF_IFCS_WIND, "v_ifcs_wind_compensation_toggle"},
    {"Command", VF_IFCS_COMMAND, "v_ifcs_command_toggle"},
};

static void build_ifcs(void) {
    int gap = UI_PAD;
    lv_obj_t *p = ui_panel(s_content, "flight control");
    lv_obj_t *pp = lv_obj_get_parent(p);
    lv_obj_set_size(pp, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(p, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_flex_align(p, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_set_style_pad_row(p, gap, 0);
    lv_obj_update_layout(pp);
    int cw = lv_obj_get_content_width(p), chh = lv_obj_get_content_height(p);
    int chip_h = g_compact ? 26 : 34;
    int tw = (cw - 3 * gap) / 4, th = (chh - 3 * gap - chip_h) / 3;
    for (int i = 0; i < 12; i++) W.tiles[i] = ui_tile(p, IFCS[i].name, IFCS[i].action, IFCS[i].field, tw, th);
    lv_obj_t *r = ui_row(p, gap);
    W.i_chips[0] = ui_chip(r, g_compact ? "HUD SCM" : "ADV HUD SCM");
    W.i_chips[1] = ui_chip(r, g_compact ? "HUD NAV" : "ADV HUD NAV");
    W.i_chips[2] = ui_chip(r, g_compact ? "NIGHT VIS" : "NIGHT VISION");

    ui_action_btn(s_rail, "G reset", "v_ifcs_reset_gmeter_max", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Limit +", "v_ifcs_speed_limiter_up", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Limit -", "v_ifcs_speed_limiter_down", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Night vis", "v_light_amplification_toggle", st_nv, BTN_TAP);
    ui_action_btn(s_rail, "Adv HUD", "v_flight_advanced_hud_toggle", NULL, BTN_TAP);
}

static void update_ifcs(void) {
    for (int i = 0; i < 12; i++) ui_tile_update(W.tiles[i]);
    ui_chip_set(W.i_chips[0], NULL, vmfd_b(VF_ADV_HUD_SCM) ? SEV_GOOD : SEV_NONE);
    ui_chip_set(W.i_chips[1], NULL, vmfd_b(VF_ADV_HUD_NAV) ? SEV_GOOD : SEV_NONE);
    ui_chip_set(W.i_chips[2], NULL, vmfd_b(VF_LIGHT_AMP) ? SEV_GOOD : SEV_NONE);
}

// ---- OPS ------------------------------------------------------------------------------------------

typedef struct { const char *name; const char *action; int kind; } op_btn_t;

static const op_btn_t OPS_MINING[] = {{"Laser type", "v_toggle_mining_laser_type", BTN_TAP}, {"Module 1", "v_mining_use_consumable1", BTN_TAP},
    {"Module 2", "v_mining_use_consumable2", BTN_TAP}, {"Module 3", "v_mining_use_consumable3", BTN_TAP},
    {"Jettison volatile", "v_jettison_volatile_cargo", BTN_CONFIRM}, {NULL, NULL, 0}};
static const op_btn_t OPS_SALVAGE[] = {{"Gimbal mode", "v_salvage_toggle_gimbal_mode", BTN_TAP}, {"Reset gimbal", "v_salvage_reset_gimbal", BTN_TAP},
    {"All heads", "v_salvage_focus_all_heads", BTN_TAP}, {"Left head", "v_salvage_focus_left", BTN_TAP},
    {"Right head", "v_salvage_focus_right", BTN_TAP}, {"Cycle modifier", "v_salvage_cycle_modifiers_focused", BTN_TAP},
    {"Beam +", "v_salvage_increase_beam_spacing", BTN_TAP}, {"Beam -", "v_salvage_decrease_beam_spacing", BTN_TAP}, {NULL, NULL, 0}};
static const op_btn_t OPS_SCAN[] = {{"Scan", "v_scanning_trigger_scan", BTN_TAP}, {"Focus +", "v_inc_scan_focus_level", BTN_TAP},
    {"Focus -", "v_dec_scan_focus_level", BTN_TAP}, {"Ping (hold)", "v_invoke_ping", BTN_HOLD}, {NULL, NULL, 0}};
static const op_btn_t OPS_GENERAL[] = {{"ATC request", "v_atc_request", BTN_TAP}, {"Docking", "v_toggle_docking_request", BTN_TAP},
    {"Flight ready", "v_flightready", BTN_TAP}, {"Hail target", "v_target_hail", BTN_TAP}, {"Night vision", "v_light_amplification_toggle", BTN_TAP},
    {"Ping (hold)", "v_invoke_ping", BTN_HOLD}, {NULL, NULL, 0}};

static int st_mode_flight(void) { return vmfd_i(VF_OP_MODE, 0) == 2; }
static int st_mode_guns(void) { return vmfd_i(VF_OP_MODE, 0) == 3; }
static int st_mode_mining(void) { return vmfd_i(VF_OP_MODE, 0) == 7; }
static int st_mode_salvage(void) { return vmfd_i(VF_OP_MODE, 0) == 11; }
static int st_mode_scan(void) { return vmfd_i(VF_OP_MODE, 0) == 6; }
static int st_mode_qt(void) { return vmfd_i(VF_OP_MODE, 0) == 8; }

static const char *op_name(int op) {
    switch (op) {
        case 1: return "Inactive"; case 2: return "Flight"; case 3: return "Guns"; case 4: return "Turret";
        case 5: return "Missiles"; case 6: return "Scanning"; case 7: return "Mining"; case 8: return "Quantum";
        case 9: return "Refuel"; case 11: return "Salvage"; default: return "No seat";
    }
}

// ---- OPS: the operator mode's actions; in mining mode the rock signature keypad; refinery orders --

// What's typed on the keypad: the scan signature, or the rock's mass and resistance. Kept while the
// panel runs, so flipping through the pages loses nothing.
static char s_rk[3][8];
static int s_rk_at;
static void rk_show(void) {
    static const char *const N[3] = {"Signature", "Mass", "Resistance"}, *const S[3] = {"RS", "Mass", "Res"};
    for (int i = 0; i < 3; i++) {
        if (!W.rk_tab[i]) return;
        char t[40];
        bool on = i == s_rk_at;
        snprintf(t, sizeof t, "%s\n%s%s%s", ui_up(g_compact || lv_obj_get_width(W.rk_tab[i]) < 100 ? S[i] : N[i]), s_rk[i][0] ? s_rk[i] : on ? "" : "-", i == 2 && s_rk[i][0] ? "%" : "", on ? "_" : "");
        lv_obj_t *l = lv_obj_get_child(W.rk_tab[i], 0);
        ui_set_text(l, t);
        ui_set_color(l, on ? T->on_accent : T->text);
        lv_obj_set_style_bg_color(W.rk_tab[i], C(on ? T->accent : T->panel2), 0);
    }
}
static void rk_send(void) {
    if (s_rk_at == 0) vmfd_send_mine(s_rk[0][0] ? atoi(s_rk[0]) : 0);
    else vmfd_send_rock((float)atoi(s_rk[1]), (float)atoi(s_rk[2]));
}
static void rk_tab_cb(lv_event_t *e) {
    s_rk_at = (int)(intptr_t)lv_event_get_user_data(e);
    rk_show();
    rk_send();
}
static void rk_key_cb(lv_event_t *e) {
    int k = (int)(intptr_t)lv_event_get_user_data(e);
    char *b = s_rk[s_rk_at];
    size_t n = strlen(b), most = s_rk_at == 2 ? 3 : 6;
    if (k == 10) { if (n) b[n - 1] = 0; }            // back
    else if (k == 11) b[0] = 0;                      // clear
    else if (n < most && !(n == 0 && k == 0 && s_rk_at != 2)) { b[n] = (char)('0' + k); b[n + 1] = 0; }
    if (s_rk_at == 2 && atoi(b) > 100) snprintf(b, sizeof s_rk[2], "100");
    rk_show();
    rk_send();
}
// For the simulator's screenshots.
void ui_rock_show(int mass, int res) { snprintf(s_rk[1], sizeof s_rk[1], "%d", mass % 1000000); snprintf(s_rk[2], sizeof s_rk[2], "%d", res % 101); s_rk_at = 2; }
static void rf_clear_cb(lv_event_t *e) { (void)e; vmfd_send_refinery(1); ui_toast("Ready orders taken away", SEV_NONE); }

static void build_ops(void) {
    int op = vmfd_i(VF_OP_MODE, 0);
    int nref = vmfd_i(VF_REF_N, 0);
    W.o_built_op = op;
    W.o_built_ref = nref > 0;
    bool mining = op == 7;
    const op_btn_t *set = mining ? OPS_MINING : op == 11 ? OPS_SALVAGE : op == 6 ? OPS_SCAN : OPS_GENERAL;
    int gap = UI_PAD;
    lv_obj_t *col = ui_col(s_content, gap);
    lv_obj_set_size(col, LV_PCT(100), LV_PCT(100));
    lv_obj_t *top = ui_row(col, gap);
    lv_obj_set_width(top, LV_PCT(100));
    // With refinery orders, they get the bottom part; the actions keep most of the page.
    if (nref > 0) lv_obj_set_height(top, LV_PCT(g_compact ? 74 : 70));
    else lv_obj_set_flex_grow(top, 1);
    lv_obj_set_flex_align(top, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_t *p = grow_panel(top, "operator mode", mining ? 3 : 1);
    lv_obj_t *pp = lv_obj_get_parent(p);
    lv_obj_set_height(pp, LV_PCT(100));
    lv_obj_set_flex_flow(p, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_flex_align(p, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_set_style_pad_row(p, UI_PAD, 0);
    W.o_mode = ui_label(p, F.big, T->accent, ui_up(op_name(op)));
    lv_obj_set_width(W.o_mode, LV_PCT(100));
    W.o_adv = NULL;
    if (mining) {
        // The mining advisor's call on the rock last checked in the app (two lines, kept in place).
        W.o_adv = ui_label(p, F.small, T->text, "");
        lv_obj_set_width(W.o_adv, LV_PCT(100));
        lv_label_set_long_mode(W.o_adv, LV_LABEL_LONG_DOT);
        lv_obj_set_height(W.o_adv, lv_font_get_line_height(F.small) * 2 + 2);
    }
    // The rock signature keypad, beside the mining actions.
    if (mining) {
        lv_obj_t *rk = grow_panel(top, "rock", 2);
        lv_obj_set_height(lv_obj_get_parent(rk), LV_PCT(100));
        lv_obj_set_flex_flow(rk, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_style_pad_row(rk, g_compact ? 1 : 3, 0);
        // What the keypad types into: tap one.
        lv_obj_t *tabs = ui_row(rk, 3);
        lv_obj_set_width(tabs, LV_PCT(100));
        for (int i = 0; i < 3; i++) {
            lv_obj_t *b = lv_button_create(tabs);
            lv_obj_remove_style_all(b);
            lv_obj_set_flex_grow(b, 1);
            lv_obj_set_width(b, 1);
            lv_obj_set_height(b, g_compact ? 30 : 44);
            lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
            lv_obj_set_style_radius(b, T->radius > 6 ? 6 : T->radius, 0);
            lv_obj_t *l = ui_label(b, g_compact ? &lv_font_montserrat_12 : F.small, T->text, "");
            lv_obj_set_style_text_align(l, LV_TEXT_ALIGN_CENTER, 0);
            lv_obj_center(l);
            lv_obj_add_event_cb(b, rk_tab_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
            W.rk_tab[i] = b;
        }
        lv_obj_update_layout(tabs);
        if (!s_rk[0][0] && vmfd_i(VF_MINE_RS, 0) > 0) snprintf(s_rk[0], sizeof s_rk[0], "%d", (int)vmfd_i(VF_MINE_RS, 0) % 1000000);
        rk_show();
        if (s_rk_at) rk_send();
        lv_obj_t *keys = ui_row(rk, 3);
        lv_obj_set_width(keys, LV_PCT(100));
        lv_obj_set_flex_flow(keys, LV_FLEX_FLOW_ROW_WRAP);
        lv_obj_set_style_pad_row(keys, 3, 0);
        static const char *lab[12] = {"1", "2", "3", "4", "5", "6", "7", "8", "9", "C", "0", LV_SYMBOL_BACKSPACE};
        static const int val[12] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 0, 10};
        for (int i = 0; i < 12; i++) {
            lv_obj_t *b = ui_nav_btn(keys, lab[i], rk_key_cb, (void *)(intptr_t)val[i], false);
            lv_obj_set_size(b, LV_PCT(31), g_compact ? 18 : 30);
        }
        for (int i = 0; i < (g_compact ? 1 : 3); i++) {
            W.rk_ans[i] = ui_label(rk, g_compact ? &lv_font_montserrat_12 : F.small, i == 0 ? T->ok : T->text, "");
            lv_label_set_long_mode(W.rk_ans[i], i == 0 ? LV_LABEL_LONG_WRAP : LV_LABEL_LONG_DOT);
            lv_obj_set_width(W.rk_ans[i], LV_PCT(100));
        }
    }
    // Refinery orders, soonest first.
    if (nref > 0) {
        lv_obj_t *rf = ui_panel(col, "refinery");
        lv_obj_t *rfp = lv_obj_get_parent(rf);
        lv_obj_set_width(rfp, LV_PCT(100));
        lv_obj_set_flex_grow(rfp, 1);
        lv_obj_set_flex_flow(rf, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_style_pad_row(rf, 1, 0);
        int rows = g_compact ? 1 : 3;
        for (int i = 0; i < rows; i++) {
            lv_obj_t *r = ui_row(rf, gap);
            lv_obj_set_height(r, LV_SIZE_CONTENT);
            lv_obj_set_width(r, LV_PCT(100));
            W.rf_rows[i] = ui_label(r, g_compact ? &lv_font_montserrat_12 : F.small, T->text, "");
            lv_label_set_long_mode(W.rf_rows[i], LV_LABEL_LONG_DOT);
            lv_obj_set_flex_grow(W.rf_rows[i], 1);
            lv_obj_set_width(W.rf_rows[i], 1);
            W.rf_left[i] = ui_label(r, g_compact ? &lv_font_montserrat_12 : F.small, T->dim, "");
        }
        ui_nav_btn(s_rail, "Collected", rf_clear_cb, NULL, false);
    }
    lv_obj_update_layout(col);
    int cw = lv_obj_get_content_width(p);
    int n = 0;
    while (set[n].name) n++;
    int bw = (cw - UI_PAD) / 2;
    int rows = (n + 1) / 2;
    int adv_h = W.o_adv ? lv_obj_get_height(W.o_adv) + UI_PAD : 0;
    int bh = (lv_obj_get_content_height(p) - lv_obj_get_height(W.o_mode) - adv_h - UI_PAD * (rows + 1)) / (rows > 0 ? rows : 1);
    if (bh > (g_compact ? 48 : 70)) bh = g_compact ? 48 : 70;
    if (bh < 20) bh = 20;
    for (int i = 0; i < n; i++) {
        lv_obj_t *b = ui_action_btn(p, set[i].name, set[i].action, NULL, set[i].kind);
        lv_obj_set_size(b, bw, bh);
    }
    if (op == 9) {
        lv_obj_t *l = ui_label(p, F.body, T->dim, "Refuelling has no remote actions yet.");
        lv_obj_set_width(l, LV_PCT(100));
    }

#ifndef VMFD_LV_BUILTIN_MEM
    if (mining) ui_nav_btn(s_rail, "Laser", ui_list_cb, (void *)(intptr_t)LIST_LASERS, false);
#endif
    ui_action_btn(s_rail, "Flight", "v_set_flight_mode", st_mode_flight, BTN_TAP);
    ui_action_btn(s_rail, "Guns", "v_set_guns_mode", st_mode_guns, BTN_TAP);
    ui_action_btn(s_rail, "Mining", "v_set_mining_mode", st_mode_mining, BTN_TAP);
    ui_action_btn(s_rail, "Salvage", "v_set_salvage_mode", st_mode_salvage, BTN_TAP);
    ui_action_btn(s_rail, "Scan", "v_set_scan_mode", st_mode_scan, BTN_TAP);
    ui_action_btn(s_rail, "Quantum", "v_set_quantum_mode", st_mode_qt, BTN_TAP);
}

static void update_ops(void) {
    if (vmfd_i(VF_OP_MODE, 0) != W.o_built_op || (vmfd_i(VF_REF_N, 0) > 0) != W.o_built_ref) { pages_build(PG_OPS, s_content, s_rail); return; }
    lv_obj_t *p = lv_obj_get_parent(W.o_mode);
    if (W.o_adv) {
        int v = vmfd_i(VF_MINE_VERDICT, 0);
        static const char *VERD[4] = {"Mining", "Skip it", "Marginal", "Crack it"};
        char b[160];
        float val = vmfd_f(VF_MINE_VALUE, 0);
        if (v > 0 && val > 0) snprintf(b, sizeof b, "%s  %.0fk", ui_up(VERD[v & 3]), val / 1000);
        else snprintf(b, sizeof b, "%s", ui_up(v > 0 ? VERD[v & 3] : "Mining"));
        ui_set_text(W.o_mode, b);
        ui_set_color(W.o_mode, v == 3 ? T->ok : v == 1 ? T->warning : v == 2 ? T->caution : T->accent);
        const char *why = vmfd_get_s(VF_MINE_WHY), *r0 = vmfd_get_s(VF_MINE_REF0);
        char ref[64] = "";
        if (r0 && *r0) {
            const char *bar = strchr(r0, '|');
            snprintf(ref, sizeof ref, "%.*s", bar ? (int)(bar - r0) : (int)strlen(r0), r0);
        }
        if (v > 0 && g_compact) snprintf(b, sizeof b, "%s%s", ref[0] ? "Refine at " : (why ? why : ""), ref);
        else if (v > 0) snprintf(b, sizeof b, "%s%s%s%s", why && *why ? why : "", why && *why && ref[0] ? "\n" : "", ref[0] ? "Refine at " : "", ref);
        else snprintf(b, sizeof b, "Type a rock's mass and resistance here, or check one in the app for its worth.");
        ui_set_text(W.o_adv, b);
    }
    for (uint32_t i = 0; i < lv_obj_get_child_count(p); i++) {
        lv_obj_t *b = lv_obj_get_child(p, (int32_t)i);
        if (lv_obj_check_type(b, &lv_button_class)) ui_action_btn_update(b);
    }
    if (W.rk_tab[0] && s_rk_at) {
        // Does the laser break it: "% of what it needs|lasers|gadget|% with it".
        char f[4][40] = {{0}}, l[3][120] = {{0}};
        const char *a = vmfd_get_s(VF_MINE_CALC), *gear = vmfd_get_s(VF_MINE_GEAR);
        for (int k = 0; a && *a && k < 4; k++) {
            const char *e = strchr(a, '|');
            snprintf(f[k], sizeof f[k], "%.*s", e ? (int)(e - a) : (int)strlen(a), a);
            a = e ? e + 1 : "";
        }
        int pct = atoi(f[0]), need = atoi(f[1]), with = atoi(f[3]);
        uint32_t ink = T->text;
        if (!s_rk[1][0]) snprintf(l[0], sizeof l[0], "Type the rock's mass and resistance from the scan.");
        else if (!gear || !*gear) snprintf(l[0], sizeof l[0], "Which laser? Pick it with Laser, or in the app.");
        else if (!f[0][0]) snprintf(l[0], sizeof l[0], "Working it out...");
        else if (pct >= 100) { snprintf(l[0], sizeof l[0], "Your laser breaks it: %d%%", pct); ink = T->ok; }
        else if (with >= 100) { snprintf(l[0], sizeof l[0], "Breaks with a gadget: %s", f[2]); ink = T->caution; }
        else { snprintf(l[0], sizeof l[0], need >= 99 ? "Too much for lasers like this" : "Needs %d lasers like yours", need); ink = T->warning; }
        if (f[0][0] && s_rk[1][0] && pct < 100) snprintf(l[1], sizeof l[1], with >= 100 ? "%d%% of the power it needs, %d%% with it" : f[2][0] ? "%d%% of the power it needs, %d%% with %s" : "%d%% of the power it needs", pct, with, f[2]);
        else if (f[0][0] && s_rk[1][0]) snprintf(l[1], sizeof l[1], "of the power it needs (a community estimate)");
        if (gear && *gear) snprintf(l[2], sizeof l[2], "%s", gear);
        for (int i = 0; i < 3 && W.rk_ans[i]; i++) ui_set_text(W.rk_ans[i], l[i]);
        if (W.rk_ans[0]) ui_set_color(W.rk_ans[0], ink);
    } else if (W.rk_tab[0]) {
        if (W.rk_ans[0]) ui_set_color(W.rk_ans[0], T->ok);
        for (int i = 0; i < 4 && W.rk_ans[i]; i++) {
            const char *a = s_rk[0][0] ? vmfd_get_s((uint16_t)(VF_MINE_ANS0 + i)) : NULL;
            char line[160] = "";
            if (a) {
                char f[3][64] = {{0}};
                int k = 0;
                const char *q = a;
                while (*q && k < 3) {
                    const char *e = strchr(q, '|');
                    size_t len = e ? (size_t)(e - q) : strlen(q);
                    if (len > 63) len = 63;
                    memcpy(f[k], q, len);
                    k++;
                    if (!e) break;
                    q = e + 1;
                }
                if (f[1][0] && strcmp(f[1], "-")) snprintf(line, sizeof line, i == 0 ? "%s x %s\n%s" : "%s x %s   %s", f[1], f[0], f[2]);
                else snprintf(line, sizeof line, i == 0 ? "%s\n%s" : "%s   %s", f[0], f[2]);
            }
            ui_set_text(W.rk_ans[i], line);
        }
    }
    for (int i = 0; i < 4 && W.rf_rows[i]; i++) {
        const char *r = vmfd_get_s((uint16_t)(VF_REF0 + i));
        char f[3][48] = {{0}};
        int k = 0;
        const char *q = r ? r : "";
        while (*q && k < 3) {
            const char *e = strchr(q, '|');
            size_t len = e ? (size_t)(e - q) : strlen(q);
            if (len > 47) len = 47;
            memcpy(f[k], q, len);
            k++;
            if (!e) break;
            q = e + 1;
        }
        char line[110];
        snprintf(line, sizeof line, "%s%s%s", f[0], f[0][0] && f[1][0] ? ": " : "", f[1]);
        ui_set_text(W.rf_rows[i], r ? line : "");
        long left = atol(f[2]);
        char lt[24];
        if (!r) lt[0] = 0;
        else if (left < 0) snprintf(lt, sizeof lt, "READY");
        else if (left >= 3600) snprintf(lt, sizeof lt, "%ldh %02ldm", left / 3600, (left % 3600) / 60);
        else snprintf(lt, sizeof lt, "%ld min", (left + 59) / 60);
        ui_set_text(W.rf_left[i], lt);
        ui_set_color(W.rf_left[i], left < 0 ? T->ok : T->dim);
    }
}

// ---- SELF -----------------------------------------------------------------------------------------

// ---- Heart monitor -----------------------------------------------------------------------------------
// The game sends the heart rate, never a waveform, so the beat has the usual shape and the player's
// timing: the same model Starglance uses (MIT), P, Q, R, S and T waves as Gaussians whose spacing
// tightens above about 100 a minute. A sweep crosses the trace every 4 seconds.

static float ecg_g(float x, float mid, float w) { return expf(-((x - mid) * (x - mid)) / (2 * w * w)); }
static float ecg(float tau, float period) {
    float x = tau / fminf(1.0f, period / 0.62f);
    return 0.12f * ecg_g(x, 0.06f, 0.022f) - 0.1f * ecg_g(x, 0.165f, 0.008f) + ecg_g(x, 0.19f, 0.009f) -
           0.24f * ecg_g(x, 0.214f, 0.01f) + 0.26f * ecg_g(x, 0.39f, 0.04f);
}

static void heart_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    float bpm = 0;
    vmfd_get_f(VF_HEART_RATE, &bpm);
    const float sweep = 4.0f;
    float now = vmfd_millis() / 1000.0f;
    float head = fmodf(now, sweep) / sweep * w;   // where the pen is
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(bpm > 160 ? T->warning : bpm > 120 ? T->caution : T->ok);
    l.width = 2;
    int base = a.y1 + h * 2 / 3;
    int prev_y = base;
    for (int x = 0; x < w; x += 2) {
        // Time this column was written: behind the pen, this sweep; ahead of it, the last one.
        float dx = head - x;
        if (dx < 0) dx += w;
        float t = now - dx / w * sweep;
        float y = 0;
        if (bpm > 0) {
            float p = 60.0f / bpm;
            y = ecg(fmodf(t, p), p);
        }
        int py = base - (int)(y * h * 0.6f);
        float age = dx / w;   // fade the old trace toward the gap
        l.opa = (lv_opa_t)(LV_OPA_COVER * (1.0f - age * 0.75f));
        if (x > 0 && !(dx < 4 && dx >= 0)) {
            l.p1.x = a.x1 + x - 2; l.p1.y = prev_y;
            l.p2.x = a.x1 + x;     l.p2.y = py;
            lv_draw_line(layer, &l);
        }
        prev_y = py;
    }
}

#ifndef VMFD_LV_BUILTIN_MEM
// Your character as a hologram, from the game's own models (picture kind 5 from the bridge): it
// turns a little either way, nearer points brighter, each part of the body in its injury colour.
// The injury scan (an idea from BlackXparrow's Xparrow): when you're newly hurt, a line sweeps up
// the hologram and shows the bones of each injured part, tinted by how bad it is: minor, moderate,
// severe. The bones stay while the injury does. They're placed from each part's own points.
static uint32_t s_scan_at;   // when the scan started (0 = none yet)
static int s_scan_sum = -1;
#define SCAN_MS 1800
static bool injury_scanning(void) { return s_scan_at && vmfd_millis() - s_scan_at < SCAN_MS; }
static int s_scan_line;      // the sweep's row in the hologram, while scanning

static void bone(lv_layer_t *layer, lv_draw_line_dsc_t *l, float x1, float y1, float x2, float y2) {
    l->p1.x = (lv_value_precise_t)x1; l->p1.y = (lv_value_precise_t)y1;
    l->p2.x = (lv_value_precise_t)x2; l->p2.y = (lv_value_precise_t)y2;
    // A dark edge first, so the bone shows on the part's colour.
    lv_draw_line_dsc_t sh = *l;
    sh.width = l->width + 3; sh.color = C(T->bg); sh.opa = LV_OPA_70;
    lv_draw_line(layer, &sh);
    lv_draw_line(layer, l);
}

static void joint(lv_layer_t *layer, uint32_t col, lv_opa_t opa, float x, float y, int r) {
    lv_draw_arc_dsc_t a;
    lv_draw_arc_dsc_init(&a);
    a.center.x = (int32_t)x; a.center.y = (int32_t)y;
    a.radius = (uint16_t)(r < 2 ? 2 : r); a.width = 2;
    a.start_angle = 0; a.end_angle = 360;
    a.color = C(col); a.opa = opa;
    lv_draw_arc(layer, &a);
}

static void injury_scan(lv_layer_t *layer, int x0, int y0, int w, int h, const int sev[7], double pm[7][6]) {
    int sum = 0;
    for (int i = 1; i < 7; i++) sum += sev[i];
    uint32_t now = vmfd_millis();
    bool scanning = injury_scanning();
    float line = (float)s_scan_line;   // y of the sweep
    if (scanning) {
        // The sweep: a bright line with a fading wake below it.
        lv_draw_rect_dsc_t r;
        lv_draw_rect_dsc_init(&r);
        r.bg_color = C(T->accent);
        for (int k = 0; k < 4; k++) {
            r.bg_opa = (lv_opa_t)(k == 0 ? LV_OPA_80 : LV_OPA_30 / k);
            lv_area_t a = {x0, y0 + (int)line + k * 3, x0 + w - 1, y0 + (int)line + k * 3 + (k ? 2 : 1)};
            if (a.y1 >= y0 && a.y2 < y0 + h) lv_draw_rect(layer, &r, &a);
        }
    }
    if (!sum) return;
    bool pulse = (now / 400) & 1;
    for (int part = 1; part < 7; part++) {
        double *m = pm[part];
        if (!sev[part] || m[0] < 8) continue;
        double cxp = m[1] / m[0], cyp = m[2] / m[0];
        // Below the sweep only while it's going; all of it afterwards.
        if (scanning && cyp < line) continue;
        double vxx = m[3] / m[0] - cxp * cxp, vyy = m[4] / m[0] - cyp * cyp, vxy = m[5] / m[0] - cxp * cyp;
        // The part's long axis and its length (about two standard deviations each way).
        double ang = 0.5 * atan2(2 * vxy, vxx - vyy);
        double l1 = (vxx + vyy) / 2 + sqrt(((vxx - vyy) / 2) * ((vxx - vyy) / 2) + vxy * vxy);
        double l2 = (vxx + vyy) - l1;
        float half = (float)(sqrt(l1 > 0 ? l1 : 0) * 1.7), wide = (float)(sqrt(l2 > 0 ? l2 : 0) * 1.7);
        if (part >= 3) half *= 0.88f;   // limbs: from shoulder or hip to the wrist or ankle
        float ux = (float)cos(ang), uy = (float)sin(ang);
        float cx = x0 + (float)cxp, cy = y0 + (float)cyp;
        uint32_t col = sev[part] >= 3 ? T->warning : sev[part] == 2 ? T->caution : T->accent;
        lv_opa_t opa = (lv_opa_t)(sev[part] >= 3 && pulse ? LV_OPA_COVER : LV_OPA_80);
        lv_draw_line_dsc_t l;
        lv_draw_line_dsc_init(&l);
        l.color = C(col); l.opa = opa; l.width = h >= 150 ? 2 : 1; l.round_start = 1; l.round_end = 1;
        if (part == 1) {
            // The skull: a round outline with the jaw below it.
            float r = fmaxf(half, wide) * 0.75f;
            joint(layer, col, opa, cx, cy - r * 0.15f, (int)r);
            bone(layer, &l, cx - r * 0.5f, cy + r * 0.8f, cx + r * 0.5f, cy + r * 0.8f);
        } else if (part == 2) {
            // The spine along the torso, the ribs across it, the pelvis at the bottom.
            float px = -uy, py = ux;   // across
            if (uy < 0) { ux = -ux; uy = -uy; }   // down the screen
            bone(layer, &l, cx - ux * half, cy - uy * half, cx + ux * half, cy + uy * half);
            for (int k = 0; k < 4; k++) {
                float t = -0.7f + k * 0.28f, rx = cx + ux * half * t, ry = cy + uy * half * t, rw = wide * (0.9f - k * 0.08f);
                bone(layer, &l, rx, ry, rx + px * rw, ry + py * rw + rw * 0.25f);
                bone(layer, &l, rx, ry, rx - px * rw, ry - py * rw + rw * 0.25f);
            }
            float bx = cx + ux * half * 0.85f, by = cy + uy * half * 0.85f;
            bone(layer, &l, bx - px * wide * 0.7f, by - py * wide * 0.7f, bx + px * wide * 0.7f, by + py * wide * 0.7f);
        } else {
            // An arm or a leg: two long bones with the elbow or knee between them.
            float ax = cx - ux * half, ay = cy - uy * half, bx = cx + ux * half, by = cy + uy * half;
            bone(layer, &l, ax, ay, cx, cy);
            bone(layer, &l, cx, cy, bx, by);
            int jr = (int)(wide * 0.35f) + 1;
            joint(layer, col, opa, ax, ay, jr);
            joint(layer, col, opa, cx, cy, jr);
            joint(layer, col, opa, bx, by, jr);
        }
    }
}

static uint8_t *s_body_img;
static uint16_t *s_body_acc;
static uint8_t *s_body_sev;
static int s_body_w, s_body_h;
static bool body_hologram(lv_layer_t *layer, const lv_area_t *box) {
    vmfd_planet_t pt;
    if (!vmfd_planet(5, &pt) || pt.h != 6 || pt.w == 0) return false;
    // The whole box: the arms reach out in the game's rest pose, and the figure is fitted to it.
    int h = lv_area_get_height(box), w = lv_area_get_width(box);
    if (w > h) w = h;
    if (h < 60 || w < 30) return false;
    if (w != s_body_w || h != s_body_h) {
        free(s_body_img); free(s_body_acc); free(s_body_sev);
        s_body_img = malloc((size_t)w * h * 4);
        s_body_acc = malloc((size_t)w * h * 2);
        s_body_sev = malloc((size_t)w * h);
        s_body_w = w; s_body_h = h;
        if (!s_body_img || !s_body_acc || !s_body_sev) { s_body_w = s_body_h = 0; return false; }
    }
    memset(s_body_acc, 0, (size_t)w * h * 2);
    memset(s_body_sev, 0, (size_t)w * h);
    int sev[7] = {0};
    for (int i = 0; i < 6; i++) sev[i + 1] = vmfd_i((uint16_t)(VF_INJ_HEAD + i), 0);
    float yaw = sinf(vmfd_millis() * 0.0004f) * 0.6f, cy = cosf(yaw), sy = sinf(yaw);
    int n = pt.w;
    const uint16_t *px = pt.px;
    // The figure's reach (once per body): fit its height and its arms' span, whichever is tighter.
    static uint32_t ext_gen = UINT32_MAX;
    static float zlo, zhi, xr;
    if (ext_gen != pt.gen) {
        ext_gen = pt.gen;
        zlo = 1e9f; zhi = -1e9f; xr = 1;
        for (int i = 0; i < n; i++) {
            float x = (int16_t)px[i], y = (int16_t)px[n + i], z = (int16_t)px[2 * n + i];
            float r = sqrtf(x * x + y * y);
            if (r > xr) xr = r;
            if (z < zlo) zlo = z;
            if (z > zhi) zhi = z;
        }
    }
    float k = fminf((h - 6) / fmaxf(zhi - zlo, 1), (w - 6) / (2 * xr));
    float zmid = (zhi + zlo) / 2;
    // Each point covers a few pixels on a bigger panel, so the body reads as a surface, not a speckle.
    int dot = h >= 150 ? 2 : 1;
    // Each point's share of the light: the same overall brightness however many points there are
    // (newer bridges send twice as many, for the finer detail).
    float dens = 0.45f * fminf(1.0f, 11800.0f / (float)n);
    if (n > 15000 && h < 300) dot = 1;   // with that many points, one pixel each keeps the detail
    // Where each body part lies on screen (for its bones in the injury scan): count, sums, products.
    double pm[7][6];
    memset(pm, 0, sizeof pm);
    for (int i = 0; i < n; i++) {
        float x = (int16_t)px[i], y = (int16_t)px[n + i], z = (int16_t)px[2 * n + i];
        // The front faces -y: seen from the front, the character's left (+x) is on your right.
        float X = x * cy + y * sy, D = -x * sy + y * cy;
        int sx = (int)(w / 2 + X * k), syy = (int)(h / 2 - (z - zmid) * k);
        float near = 0.55f + 0.45f * (1 - (D * (1 / 64.0f) + 127) / 254);   // -y is towards you
        // Dimmer per point than before: with this many the surface would saturate and lose its depth.
        uint32_t add = (uint32_t)(px[4 * n + i] * near * near * dens) / (uint32_t)(dot > 1 ? dot : 1);
        int part = (px[5 * n + i] & 0xFF) % 7;
        uint8_t sv = (uint8_t)sev[part];
        if (part) {
            double *m = pm[part];
            m[0] += 1; m[1] += sx; m[2] += syy; m[3] += (double)sx * sx; m[4] += (double)syy * syy; m[5] += (double)sx * syy;
        }
        for (int dy = 0; dy < dot; dy++)
            for (int dx = 0; dx < dot; dx++) {
                int qx = sx + dx - dot / 2, qy = syy + dy - dot / 2;
                if ((unsigned)qx >= (unsigned)w || (unsigned)qy >= (unsigned)h) continue;
                int idx = qy * w + qx;
                uint32_t a = s_body_acc[idx] + add;
                s_body_acc[idx] = a > 65535 ? 65535 : (uint16_t)a;
                if (sv > s_body_sev[idx]) s_body_sev[idx] = sv;
            }
    }
    {
        // A new or worse injury starts the scan (here, so the picture and the sweep agree).
        int sum = 0;
        for (int i = 1; i < 7; i++) sum += sev[i];
        if (s_scan_sum >= 0 && sum > s_scan_sum) s_scan_at = vmfd_millis() ? vmfd_millis() : 1;
        s_scan_sum = sum;
        s_scan_line = injury_scanning() ? (int)(h * (1.0f - (float)(vmfd_millis() - s_scan_at) / SCAN_MS)) : -1;
    }
    // Close the pinholes between points (a pixel with lit pixels on both sides, across or up and
    // down, takes their average), so the surface reads as solid and its shading shows the detail.
    for (int pass = 0; pass < 2; pass++)
    for (int y = 1; y < h - 1; y++) {
        for (int x = 1; x < w - 1; x++) {
            int idx = y * w + x;
            if (s_body_acc[idx]) continue;
            uint16_t l = s_body_acc[idx - 1], r = s_body_acc[idx + 1], u = s_body_acc[idx - w], d = s_body_acc[idx + w];
            if (l && r) { s_body_acc[idx] = (uint16_t)((l + r) / 2); s_body_sev[idx] = s_body_sev[idx - 1]; }
            else if (u && d) { s_body_acc[idx] = (uint16_t)((u + d) / 2); s_body_sev[idx] = s_body_sev[idx - w]; }
        }
    }
    bool pulse = (vmfd_millis() / 300) & 1;
    uint32_t cols[4] = {T->accent2, T->accent, T->caution, pulse ? T->warning : 0xFFFFFF};
    for (int y = 0; y < h; y++) {
        for (int x = 0; x < w; x++) {
            int idx = y * w + x;
            uint32_t v = s_body_acc[idx] * 2u;
            // a little glow from the neighbours
            if (x > 0) v += s_body_acc[idx - 1] / 2;
            if (x < w - 1) v += s_body_acc[idx + 1] / 2;
            if (y > 0) v += s_body_acc[idx - w] / 2;
            if (y < h - 1) v += s_body_acc[idx + w] / 2;
            uint8_t sv = s_body_sev[idx];
            if (!sv && x > 0 && x < w - 1) sv = s_body_sev[idx - 1] > s_body_sev[idx + 1] ? s_body_sev[idx - 1] : s_body_sev[idx + 1];
            uint32_t c = cols[sv & 3];
            bool xray = sv && (!injury_scanning() || y >= s_scan_line);
            uint8_t *o = s_body_img + idx * 4;
            // The silhouette's edge glows brighter, so the shape reads at a glance.
            // (Only the outside edge: a gap inside the body, with body a few pixels beyond it, isn't one.)
            if (s_body_acc[idx] && x > 3 && x < w - 4 && y > 3 && y < h - 4 &&
                ((!s_body_acc[idx - 1] && !s_body_acc[idx - 4]) || (!s_body_acc[idx + 1] && !s_body_acc[idx + 4]) ||
                 (!s_body_acc[idx - w] && !s_body_acc[idx - 4 * w]) || (!s_body_acc[idx + w] && !s_body_acc[idx + 4 * w])))
                v += 200;
            uint32_t al = v > 255 ? 255 : v;
            if ((y % 3) == 0) al = al * 220 / 256;
            if (xray) al = al * 110 / 256;   // see-through, for the bones
            o[0] = c & 0xFF; o[1] = (c >> 8) & 0xFF; o[2] = (c >> 16) & 0xFF; o[3] = (uint8_t)al;
        }
    }
    static lv_image_dsc_t dsc;
    memset(&dsc, 0, sizeof dsc);
    dsc.header.magic = LV_IMAGE_HEADER_MAGIC;
    dsc.header.cf = LV_COLOR_FORMAT_ARGB8888;
    dsc.header.w = (uint32_t)w;
    dsc.header.h = (uint32_t)h;
    dsc.header.stride = (uint32_t)w * 4;
    dsc.data = s_body_img;
    dsc.data_size = (uint32_t)w * h * 4;
    lv_image_cache_drop(&dsc);
    lv_draw_image_dsc_t d;
    lv_draw_image_dsc_init(&d);
    d.src = &dsc;
    int x0 = box->x1 + (lv_area_get_width(box) - w) / 2, y0 = box->y1 + (lv_area_get_height(box) - h) / 2;
    lv_area_t area = {x0, y0, x0 + w - 1, y0 + h - 1};
    lv_draw_image(layer, &d, &area);
    injury_scan(layer, x0, y0, w, h, sev, pm);
    return true;
}
#endif

// A figure with each body part coloured by its injury: none, minor (tier 3), moderate (tier 2),
// severe (tier 1). The game names head, torso, both arms and both legs.
static void body_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    // The figure is 10 units wide and 24 tall, scaled to fit with room for the caption.
    int capt = lv_font_get_line_height(F.small) + 4;
#ifndef VMFD_LV_BUILTIN_MEM
    {
        // Your own body from the game when the bridge has sent it; else the drawn figure.
        lv_area_t hb = {a.x1, a.y1, a.x2, a.y2 - capt};
        if (body_hologram(layer, &hb)) {
            int worst = 0;
            for (int i = 0; i < 6; i++) { int s2 = vmfd_i((uint16_t)(VF_INJ_HEAD + i), 0); if (s2 > worst) worst = s2; }
            lv_draw_label_dsc_t t;
            lv_draw_label_dsc_init(&t);
            t.font = F.small;
            t.align = LV_TEXT_ALIGN_CENTER;
            static const char *words2[4] = {"NONE", "MINOR", "MODERATE", "SEVERE"};
            t.color = C(worst >= 3 ? T->warning : worst == 2 ? T->caution : worst ? T->accent : T->dim);
            t.text = words2[worst & 3];
            lv_area_t ta = {a.x1, a.y2 - capt + 4, a.x2, a.y2};
            lv_draw_label(layer, &t, &ta);
            return;
        }
    }
#endif
    float u = fminf(w / 10.0f, (h - capt) / 24.0f);
    if (u <= 1) return;
    int cx = a.x1 + w / 2, top = a.y1 + (int)((h - capt - 24 * u) / 2);
    int worst = 0;
    // A silhouette in the body type of your character (female or male, from the game's files),
    // each part coloured by its injury. Units: 10 wide, 24 tall, x from the middle; right halves,
    // mirrored for the other side.
    const char *sx = vmfd_get_s(VF_BODY_SEX);
    bool fem = sx && sx[0] == 'f';
    static const float TORSO_F[][2] = {{0, 3.35f}, {0.5f, 3.4f}, {1.15f, 3.75f}, {1.95f, 4.15f}, {2.0f, 5.1f}, {2.15f, 6.2f}, {1.95f, 7.3f},
                                       {1.5f, 8.7f}, {1.75f, 9.8f}, {2.35f, 11.0f}, {2.25f, 12.4f}, {0, 12.7f}};
    static const float TORSO_M[][2] = {{0, 3.35f}, {0.6f, 3.4f}, {1.5f, 3.7f}, {2.55f, 4.15f}, {2.5f, 5.3f}, {2.35f, 6.8f}, {2.1f, 8.2f},
                                       {1.95f, 9.4f}, {2.0f, 10.8f}, {2.1f, 12.3f}, {0, 12.6f}};
    static const float ARM_F[][2] = {{1.95f, 4.2f}, {2.55f, 4.45f}, {2.85f, 6.0f}, {3.05f, 8.3f}, {3.4f, 11.3f}, {2.95f, 11.55f}, {2.6f, 8.5f},
                                     {2.15f, 6.2f}};
    static const float ARM_M[][2] = {{2.45f, 4.15f}, {3.15f, 4.5f}, {3.45f, 6.2f}, {3.55f, 8.5f}, {3.75f, 11.4f}, {3.2f, 11.65f}, {2.95f, 8.6f},
                                     {2.55f, 6.4f}};
    static const float LEG_F[][2] = {{0.15f, 12.5f}, {2.25f, 12.2f}, {2.05f, 15.0f}, {1.75f, 17.8f}, {1.6f, 20.5f}, {1.55f, 23.4f}, {0.75f, 23.6f},
                                     {0.7f, 20.5f}, {0.45f, 17.8f}, {0.3f, 15.0f}};
    static const float LEG_M[][2] = {{0.15f, 12.4f}, {2.1f, 12.1f}, {2.1f, 15.0f}, {1.9f, 17.8f}, {1.75f, 20.5f}, {1.7f, 23.4f}, {0.75f, 23.6f},
                                     {0.75f, 20.5f}, {0.5f, 17.8f}, {0.3f, 15.0f}};
    for (int i = 0; i < 6; i++) {
        int sev = vmfd_i((uint16_t)(VF_INJ_HEAD + i), 0);
        if (sev > worst) worst = sev;
        uint32_t col = sev >= 3 ? T->warning : sev == 2 ? T->caution : sev == 1 ? T->accent : T->lamp_off;
        lv_opa_t opa = sev ? LV_OPA_COVER : LV_OPA_70;
        float pts[24][2];
        int n = 0;
        if (i == 0) {
            // The head, an oval, and the neck under it.
            float rx = fem ? 1.2f : 1.3f, ry = fem ? 1.55f : 1.65f, hy = 1.75f;
            for (int k = 0; k < 16; k++) { float t2 = k * 6.2831853f / 16; pts[n][0] = rx * cosf(t2); pts[n][1] = hy + ry * sinf(t2); n++; }
        } else {
            // The torso both sides; an arm or leg on one side (the figure faces you: its left on your right).
            const float (*src)[2] = i == 1 ? (fem ? TORSO_F : TORSO_M) : i <= 3 ? (fem ? ARM_F : ARM_M) : (fem ? LEG_F : LEG_M);
            int m = i == 1 ? (fem ? 12 : 11) : i <= 3 ? 8 : 10;
            float side = (i == 2 || i == 4) ? 1.0f : -1.0f;
            if (i == 1) {
                for (int k = 0; k < m; k++) { pts[n][0] = src[k][0]; pts[n][1] = src[k][1]; n++; }
                for (int k = m - 2; k >= 1; k--) { pts[n][0] = -src[k][0]; pts[n][1] = src[k][1]; n++; }
            } else {
                for (int k = 0; k < m; k++) { pts[n][0] = side * src[k][0]; pts[n][1] = src[k][1]; n++; }
            }
        }
        // Filled as a fan from its middle (every part is star-shaped from there).
        float mx = 0, my = 0;
        for (int k = 0; k < n; k++) { mx += pts[k][0]; my += pts[k][1]; }
        mx /= n; my /= n;
        for (int k = 0; k < n; k++) {
            const float *p1 = pts[k], *p2 = pts[(k + 1) % n];
            lv_draw_triangle_dsc_t d;
            lv_draw_triangle_dsc_init(&d);
            d.bg_color = C(col);
            d.bg_opa = opa;
            d.p[0].x = cx + mx * u; d.p[0].y = top + my * u;
            d.p[1].x = cx + p1[0] * u; d.p[1].y = top + p1[1] * u;
            d.p[2].x = cx + p2[0] * u; d.p[2].y = top + p2[1] * u;
            lv_draw_triangle(layer, &d);
        }
        // Its outline.
        lv_draw_line_dsc_t l;
        lv_draw_line_dsc_init(&l);
        l.color = C(sev ? col : T->line);
        l.width = 1;
        l.opa = LV_OPA_80;
        for (int k = 0; k < n; k++) {
            const float *p1 = pts[k], *p2 = pts[(k + 1) % n];
            l.p1.x = cx + p1[0] * u; l.p1.y = top + p1[1] * u;
            l.p2.x = cx + p2[0] * u; l.p2.y = top + p2[1] * u;
            lv_draw_line(layer, &l);
        }
    }
    lv_draw_label_dsc_t t;
    lv_draw_label_dsc_init(&t);
    t.font = F.small;
    t.align = LV_TEXT_ALIGN_CENTER;
    static const char *words[4] = {"NONE", "MINOR", "MODERATE", "SEVERE"};
    t.color = C(worst >= 3 ? T->warning : worst == 2 ? T->caution : worst ? T->accent : T->dim);
    t.text = words[worst & 3];
    lv_area_t ta = {a.x1, a.y2 - capt + 4, a.x2, a.y2};
    lv_draw_label(layer, &t, &ta);
}

// ---- Sheets: a pop-up over the page, closed by its button, a tap outside or a page change --------
static lv_obj_t *s_sheet;
static void sheet_close(void) {
    if (s_sheet) { lv_obj_delete_async(s_sheet); s_sheet = NULL; }
}
static void sheet_close_cb(lv_event_t *e) { (void)e; sheet_close(); }
static lv_obj_t *sheet_open(const char *title, uint32_t edge) {
    sheet_close();
    lv_area_t a;
    lv_obj_update_layout(s_content);
    lv_obj_get_coords(s_content, &a);
    s_sheet = ui_box(lv_layer_top());
    lv_obj_add_flag(s_sheet, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_pos(s_sheet, a.x1, a.y1);
    lv_obj_set_size(s_sheet, lv_area_get_width(&a), lv_area_get_height(&a));
    lv_obj_set_style_bg_color(s_sheet, C(T->bg), 0);
    lv_obj_set_style_bg_opa(s_sheet, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(s_sheet, 2, 0);
    lv_obj_set_style_border_color(s_sheet, C(edge), 0);
    lv_obj_set_style_radius(s_sheet, T->radius, 0);
    lv_obj_set_style_pad_all(s_sheet, g_compact ? 6 : 12, 0);
    lv_obj_set_style_pad_row(s_sheet, g_compact ? 6 : 10, 0);
    lv_obj_set_flex_flow(s_sheet, LV_FLEX_FLOW_COLUMN);
    lv_obj_t *head = ui_row(s_sheet, UI_PAD);
    lv_obj_set_width(head, LV_PCT(100));
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(head, F.body, T->text, ui_up(title));
    lv_obj_t *x = ui_nav_btn(head, "Close", sheet_close_cb, NULL, false);
    lv_obj_set_size(x, g_compact ? 74 : 110, g_compact ? 26 : 36);
    lv_obj_t *body = ui_box(s_sheet);
    lv_obj_set_width(body, LV_PCT(100));
    lv_obj_set_flex_grow(body, 1);
    return body;
}

lv_obj_t *ui_sheet_open(const char *title) { return sheet_open(title, T->accent); }
void ui_sheet_close(void) { sheet_close(); }

// The game's emotes, as its telemetry names them. (One it won't take: the bridge presses your key
// for it, or types its chat command.)
static const char *const EMOTES[] = {"wave", "salute", "greet", "agree", "disagree", "dance", "cheer", "clap", "laugh", "bow", "point", "come",
                                     "wait", "attention", "atease", "sit", "sleep", "whistle", "flex", "flirt", "chicken", "bored", "blah", "burp",
                                     "gasp", "cry", "angry", "failure", "gloat", "taunt", "threaten", "smell", "rude", "launch"};
static void emote_cb(lv_event_t *e) {
    char a[32];
    snprintf(a, sizeof a, "emote_%s", EMOTES[(int)(intptr_t)lv_event_get_user_data(e)]);
    vmfd_send_action(a, 0);
}
static void emotes_cb(lv_event_t *e) {
    (void)e;
    lv_obj_t *b = sheet_open("Emotes", T->accent);
    int gap = g_compact ? 4 : 8;
    lv_obj_set_style_pad_row(b, gap, 0);
    lv_obj_set_style_pad_column(b, gap, 0);
    lv_obj_set_flex_flow(b, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_add_flag(b, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(b, LV_DIR_VER);
    lv_obj_update_layout(s_sheet);
    int w = lv_obj_get_content_width(b), cols = w > 900 ? 7 : w > 520 ? 5 : w > 330 ? 4 : 3, bw = (w - gap * (cols - 1)) / cols;
    for (int i = 0; i < (int)(sizeof EMOTES / sizeof EMOTES[0]); i++) {
        char t[16];
        snprintf(t, sizeof t, "%s", !strcmp(EMOTES[i], "atease") ? "at ease" : EMOTES[i]);
        t[0] = (char)(t[0] - 32);
        lv_obj_t *k = ui_nav_btn(b, t, emote_cb, (void *)(intptr_t)i, false);
        lv_obj_set_size(k, bw, g_compact ? 30 : 42);
    }
}

// ---- Under a hinged cover: eject and self-destruct. Lift the cover, then press; it falls shut by
// itself after a few seconds, or with a tap on it.
typedef struct { const char *action, *text; lv_obj_t *cover, *btn; int open; uint32_t at; } guard_t;
static guard_t s_guard[2];
static lv_timer_t *s_guard_t;
static void guard_size(void *g, int32_t v) {
    guard_t *q = g;
    if (!q->cover) return;
    q->open = v;
    lv_obj_invalidate(lv_obj_get_parent(q->cover));
}
static void guard_move(guard_t *g, bool open) {
    lv_anim_t a;
    lv_anim_init(&a);
    lv_anim_set_var(&a, g);
    lv_anim_set_exec_cb(&a, guard_size);
    lv_anim_set_values(&a, g->open, open ? 1000 : 0);
    lv_anim_set_duration(&a, open ? 260 : 180);
    lv_anim_set_path_cb(&a, open ? lv_anim_path_ease_out : lv_anim_path_bounce);
    lv_anim_start(&a);
    g->at = open ? (vmfd_millis() | 1) : 0;
}
static void guard_tick(lv_timer_t *t) {
    (void)t;
    for (int i = 0; i < 2; i++) if (s_guard[i].cover && s_guard[i].at && vmfd_millis() - s_guard[i].at > 6000) guard_move(&s_guard[i], false);
}
static void guard_tap_cb(lv_event_t *e) {
    guard_t *g = lv_event_get_user_data(e);
    if (!g->at) { guard_move(g, true); return; }
    // The cover's up: a tap on its lifted edge shuts it, one on the button does it.
    lv_point_t p;
    lv_indev_get_point(lv_indev_active(), &p);
    lv_area_t a;
    lv_obj_get_coords(g->cover, &a);
    if (p.y < a.y1 + lv_area_get_height(&a) / 4 || g->open < 900) { guard_move(g, false); return; }
    vmfd_send_action(g->action, 0);
    guard_move(g, false);
    ui_toast(g->text, SEV_WARNING);
}
static void guard_draw_cb(lv_event_t *e) {
    guard_t *g = lv_event_get_user_data(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(lv_event_get_target(e), &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    lv_draw_rect_dsc_t r;
    lv_draw_rect_dsc_init(&r);
    // The well and the red button in it.
    r.bg_color = lv_color_hex(0x16181C); r.radius = 8; r.border_width = 2; r.border_color = lv_color_hex(0x5A6068);
    lv_draw_rect(layer, &r, &a);
    int bh = h * 58 / 100, bw = w * 80 / 100;
    lv_area_t b = {a.x1 + (w - bw) / 2, a.y1 + h * 34 / 100, a.x1 + (w + bw) / 2, a.y1 + h * 34 / 100 + bh};
    r.bg_color = lv_color_hex(0xC4201A); r.border_color = lv_color_hex(0xFF8A80); r.radius = 12;
    lv_draw_rect(layer, &r, &b);
    lv_draw_label_dsc_t l;
    lv_draw_label_dsc_init(&l);
    l.font = g_compact ? F.body : F.value; l.color = lv_color_hex(0xFFFFFF); l.align = LV_TEXT_ALIGN_CENTER; l.text = ui_up(g->text); l.text_local = 1;
    lv_point_t ts;
    lv_text_get_size(&ts, l.text, l.font, 0, 0, bw - 8, LV_TEXT_FLAG_NONE);
    lv_area_t la = {b.x1 + 4, b.y1 + (bh - ts.y) / 2, b.x2 - 4, b.y1 + (bh + ts.y) / 2};
    lv_draw_label(layer, &l, &la);
    // The cover, hinged at the top: shorter as it swings up toward you.
    int ch = h - (h * 78 / 100) * g->open / 1000;
    lv_area_t c = {a.x1 - 2 * g->open / 1000, a.y1, a.x2 + 2 * g->open / 1000, a.y1 + ch - 1}, was = layer->_clip_area;
    // (LVGL's own call for this has two names, by version.)
    lv_area_t clip = {LV_MAX(was.x1, c.x1), LV_MAX(was.y1, c.y1), LV_MIN(was.x2, c.x2), LV_MIN(was.y2, c.y2)};
    if (clip.x1 > clip.x2 || clip.y1 > clip.y2) return;
    r.bg_color = lv_color_hex(0xF2B705); r.border_color = lv_color_hex(0x2A2408); r.radius = 8; r.border_width = 0;
    lv_draw_rect(layer, &r, &c);
    layer->_clip_area = clip;
    lv_draw_line_dsc_t s;
    lv_draw_line_dsc_init(&s);
    int step = g_compact ? 26 : 40;
    s.color = lv_color_hex(0x1C1A10); s.width = step / 2;
    for (int x = a.x1 - h; x < a.x2 + step; x += step) {
        s.p1.x = x; s.p1.y = c.y2 + 4; s.p2.x = x + ch + 8; s.p2.y = c.y1 - 4;
        lv_draw_line(layer, &s);
    }
    layer->_clip_area = was;
    r.bg_opa = LV_OPA_TRANSP; r.border_width = 3; r.border_opa = LV_OPA_COVER;
    lv_draw_rect(layer, &r, &c);
    if (g->open < 500) {
        // Its name on a plate, so it's read with the cover down.
        int ph = ts.y + (g_compact ? 26 : 36), pw = w * 76 / 100;
        lv_area_t p = {a.x1 + (w - pw) / 2, c.y1 + (ch - ph) / 2, a.x1 + (w + pw) / 2, c.y1 + (ch + ph) / 2};
        r.bg_opa = LV_OPA_COVER; r.bg_color = lv_color_hex(0x14120A); r.border_width = 0; r.radius = 4;
        lv_draw_rect(layer, &r, &p);
        lv_area_t q = {p.x1 + 4, p.y1 + (g_compact ? 4 : 6), p.x2 - 4, p.y1 + (g_compact ? 4 : 6) + ts.y};
        lv_draw_label(layer, &l, &q);
        l.font = &lv_font_montserrat_12; l.color = lv_color_hex(0xF2B705); l.text = "LIFT THE COVER"; l.text_local = 0;
        lv_area_t q2 = {p.x1 + 2, p.y2 - (g_compact ? 17 : 22), p.x2 - 2, p.y2};
        lv_draw_label(layer, &l, &q2);
    }
}
static void guard_gone_cb(lv_event_t *e) {
    (void)e;
    for (int i = 0; i < 2; i++) { lv_anim_delete(&s_guard[i], guard_size); s_guard[i].cover = NULL; s_guard[i].at = 0; s_guard[i].open = 0; }
    if (s_guard_t) { lv_timer_delete(s_guard_t); s_guard_t = NULL; }
}
void ui_emergency_cb(lv_event_t *e) {
    (void)e;
    lv_obj_t *b = sheet_open("Emergency", T->warning);
    lv_obj_set_flex_flow(b, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(b, g_compact ? 10 : 24, 0);
    static const char *const act[2] = {"v_eject", "v_self_destruct"}, *const name[2] = {"Eject", "Self destruct"};
    lv_obj_add_event_cb(b, guard_gone_cb, LV_EVENT_DELETE, NULL);
    for (int i = 0; i < 2; i++) {
        guard_t *g = &s_guard[i];
        memset(g, 0, sizeof *g);
        g->action = act[i];
        g->text = name[i];
        lv_obj_t *o = ui_box(b);
        lv_obj_set_height(o, LV_PCT(100));
        lv_obj_set_flex_grow(o, 1);
        lv_obj_add_flag(o, LV_OBJ_FLAG_CLICKABLE);
        lv_obj_add_event_cb(o, guard_draw_cb, LV_EVENT_DRAW_MAIN, g);
        lv_obj_add_event_cb(o, guard_tap_cb, LV_EVENT_CLICKED, g);
        g->cover = o;
    }
    if (!s_guard_t) s_guard_t = lv_timer_create(guard_tick, 250, NULL);
}

static void build_self(void) {
    int gap = UI_PAD;
    lv_obj_t *cols = columns(s_content, gap);
    lv_obj_t *vit = grow_panel(cols, "vitals", 5);
    lv_obj_set_flex_flow(vit, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(vit, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    static const char *names[4] = {"health", "oxygen", "food", "water"};
    for (int i = 0; i < 4; i++) W.v_bars[i] = ui_barrow(vit, names[i]);
    lv_obj_t *r = ui_row(vit, gap * 3);
    W.v_hr = ui_readout(r, "heart rate", F.big);
    W.v_temp = ui_readout(r, "body", F.value);
    W.v_heart = ui_box(r);
    lv_obj_set_height(W.v_heart, lv_font_get_line_height(F.big) + lv_font_get_line_height(F.label));
    lv_obj_set_flex_grow(W.v_heart, 1);
    lv_obj_add_event_cb(W.v_heart, heart_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    W.v_intox = ui_chip(vit, "SOBER");
    lv_obj_t *env = grow_panel(cols, "environment", 4);
    lv_obj_set_flex_flow(env, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(env, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_t *e1 = ui_row(env, gap * 3);
    lv_obj_set_flex_flow(e1, LV_FLEX_FLOW_ROW_WRAP);  // a second line rather than past the edge
    W.v_ext = ui_readout(e1, "outside", F.value);
    W.v_rad = ui_readout(e1, "radiation", F.value);
    lv_obj_t *e2 = ui_row(env, gap * 3);
    lv_obj_set_flex_flow(e2, LV_FLEX_FLOW_ROW_WRAP);
    W.v_press = ui_readout(e2, "pressure", F.value);
    W.v_grav = ui_readout(e2, "gravity", F.value);
    lv_obj_t *e3 = ui_row(env, 4);
    lv_obj_set_flex_flow(e3, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(e3, 4, 0);
    W.v_breath = ui_chip(e3, "AIR");
    W.v_arm = ui_chip(e3, "ARMISTICE");
    W.v_cs = ui_chip(e3, "CRIMESTAT");
    // Injuries by body part, from the game's medical notices (Game.log): a figure, or on a small
    // screen a chip naming the worst.
    if (g_compact) {
        W.v_inj = ui_chip(e3, "NO INJURY");
    } else {
        // StarTrip: a wider share, so the figure is as big on the side panels (slim buttons) as
        // on the centre one.
        lv_obj_t *inj = grow_panel(cols, "injuries", T->frame == VT_FRAME_ELBOW ? 3 : 2);
        W.v_body = ui_box(inj);
        lv_obj_set_size(W.v_body, LV_PCT(100), LV_PCT(100));
        lv_obj_add_event_cb(W.v_body, body_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    }

    ui_action_btn(s_rail, "Helmet", "toggleEquipHelmet", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Light", "toggle_flashlight", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Visor wipe", "visor_wipe", NULL, BTN_TAP);
    ui_action_btn(s_rail, "mobiGlas", "mobiglas", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Star map", "v_starmap", NULL, BTN_TAP);
    ui_nav_btn(s_rail, "Emotes", emotes_cb, NULL, false);
}

static void update_self(void) {
    char b[32];
    uint16_t f[4] = {VF_HP, VF_O2, VF_HUNGER, VF_THIRST};
    for (int i = 0; i < 4; i++) {
        float v;
        if (vmfd_get_f(f[i], &v)) {
            fmt_pct(b, sizeof b, v);
            int sv = sev_low(v, i == 0 ? 0.5f : 0.3f, i == 0 ? 0.25f : 0.15f);
            // Air running out: how long, from the bridge's watch on the fall (it flashes too).
            float left = 1e9f;
            if (i == 1 && vmfd_get_f(VF_O2_LEFT_S, &left) && left >= 0 && left < 600) {
                size_t l = strlen(b);
                snprintf(b + l, sizeof b - l, "  %d:%02d left", (int)left / 60, (int)left % 60);
                if (left < 60) sv = SEV_WARNING; else if (sv < SEV_CAUTION) sv = SEV_CAUTION;
            }
            ui_barrow_set(W.v_bars[i], v, b, sv);
        }
        else ui_barrow_set(W.v_bars[i], 0, "--", SEV_NONE);
    }
    float v;
    if (vmfd_get_f(VF_HEART_RATE, &v) && v > 0) { snprintf(b, sizeof b, "%.0f", v); ui_readout_set(W.v_hr, b, v > 160 ? SEV_WARNING : v > 120 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.v_hr, "--", SEV_NONE);
    if (W.v_heart) lv_obj_invalidate(W.v_heart);
    if (vmfd_get_f(VF_BODY_TEMP, &v)) {
        // Heading for too cold or too hot: which, and how long until it gets dangerous.
        float left = 1e9f;
        int hd = vmfd_i(VF_TEMP_HEADING, 0);
        if (hd && vmfd_get_f(VF_TEMP_LEFT_S, &left) && left >= 0 && left < 600)
            snprintf(b, sizeof b, "%.1f C %s %d:%02d", v, hd == 1 ? LV_SYMBOL_DOWN : LV_SYMBOL_UP, (int)left / 60, (int)left % 60);
        else snprintf(b, sizeof b, "%.1f C", v);
        ui_readout_set(W.v_temp, b, (v > 39 || v < 35 || (hd && left < 60)) ? SEV_WARNING : hd ? SEV_CAUTION : SEV_OK);
    }
    else ui_readout_set(W.v_temp, "--", SEV_NONE);
    int32_t ix = vmfd_i(VF_INTOX, 0);
    static const char *intox[] = {"SOBER", "MILD", "INTOXICATED", "OVERDOSE"};
    ui_chip_set(W.v_intox, intox[ix < 0 ? 0 : ix > 3 ? 3 : ix], ix >= 3 ? SEV_WARNING : ix >= 1 ? SEV_CAUTION : SEV_NONE);
    if (vmfd_get_f(VF_EXT_TEMP, &v)) { snprintf(b, sizeof b, "%.0f C", v); ui_readout_set(W.v_ext, b, SEV_OK); }
    else ui_readout_set(W.v_ext, "--", SEV_NONE);
    if (vmfd_get_f(VF_RADIATION, &v)) { snprintf(b, sizeof b, "%.2f", v); ui_readout_set(W.v_rad, b, v > 1 ? SEV_WARNING : v > 0.3f ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.v_rad, "--", SEV_NONE);
    if (vmfd_get_f(VF_PRESSURE, &v)) { snprintf(b, sizeof b, "%.2f atm", v); ui_readout_set(W.v_press, b, SEV_OK); }
    else ui_readout_set(W.v_press, "--", SEV_NONE);
    if (vmfd_get_f(VF_GRAVITY, &v)) { snprintf(b, sizeof b, "%.2f G", v); ui_readout_set(W.v_grav, b, SEV_OK); }
    else ui_readout_set(W.v_grav, "--", SEV_NONE);
    bool known;
    bool br;
    known = vmfd_get_b(VF_BREATHABLE, &br);
    ui_chip_set(W.v_breath, known ? (br ? "AIR OK" : "NO AIR") : "AIR", known ? (br ? SEV_GOOD : SEV_CAUTION) : SEV_NONE);
    ui_chip_set(W.v_arm, "ARMISTICE", vmfd_b(VF_ARMISTICE) ? SEV_GOOD : SEV_NONE);
    ui_chip_crimestat(W.v_cs, vmfd_i(VF_CRIMESTAT, 0));
    if (W.v_inj) {
        static const char *parts[6] = {"HEAD", "TORSO", "L ARM", "R ARM", "L LEG", "R LEG"};
        int worst = 0, at = 0;
        for (int i = 0; i < 6; i++) {
            int v2 = vmfd_i((uint16_t)(VF_INJ_HEAD + i), 0);
            if (v2 > worst) { worst = v2; at = i; }
        }
        char c[24];
        if (worst) snprintf(c, sizeof c, "INJURED %s", parts[at]); else snprintf(c, sizeof c, "NO INJURY");
        ui_chip_set(W.v_inj, c, worst >= 3 ? SEV_WARNING : worst ? SEV_CAUTION : SEV_NONE);
    }
    if (W.v_body) {
        static int32_t was = -1;
        int32_t now = 0;
        for (int i = 0; i < 6; i++) now = now * 4 + vmfd_i((uint16_t)(VF_INJ_HEAD + i), 0);
        if (now != was) { was = now; lv_obj_invalidate(W.v_body); }
#ifndef VMFD_LV_BUILTIN_MEM
        // The body hologram turns: redrawn about ten times a second while it's there.
        static uint32_t at;
        if (vmfd_planet(5, NULL) && vmfd_millis() - at > (injury_scanning() ? 40u : 100u)) { at = vmfd_millis(); lv_obj_invalidate(W.v_body); }
#endif
    }
}

// ---- NAV: steering to VerseGuide's destination, and the body you're on ----------------------------

// The heading tape: your heading in the middle, VerseGuide's heading to fly as a bug.
static void tape_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    float hdg = vmfd_f(VF_HEADING, NAN), to = vmfd_f(VF_VG_ROUTE_HDG, NAN);
    float mid = !isnan(hdg) ? hdg : !isnan(to) ? to : 0;
    float span = 80.0f, ppd = w / span;
    int base = a.y2 - 4;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(T->accent2);
    l.width = 2;
    l.p1.x = a.x1; l.p1.y = base; l.p2.x = a.x2; l.p2.y = base;
    lv_draw_line(layer, &l);
    lv_draw_label_dsc_t t;
    lv_draw_label_dsc_init(&t);
    t.font = F.small;
    t.color = C(T->text);
    t.align = LV_TEXT_ALIGN_CENTER;
    int first = (int)floorf((mid - span / 2) / 5.0f) * 5;
    for (int d = first; d <= mid + span / 2; d += 5) {
        int x = a.x1 + (int)((d - (mid - span / 2)) * ppd);
        if (x < a.x1 || x > a.x2) continue;
        bool big = ((d % 15) + 15) % 15 == 0;
        l.width = big ? 2 : 1;
        l.p1.x = l.p2.x = x;
        l.p1.y = base - (big ? h / 3 : h / 6);
        l.p2.y = base;
        lv_draw_line(layer, &l);
        if (big) {
            char b[8];
            snprintf(b, sizeof b, "%03d", ((d % 360) + 360) % 360);
            int lh = lv_font_get_line_height(F.small);
            lv_area_t ta = {x - 24, base - h / 3 - lh - 1, x + 24, base - h / 3 - 1};
            if (ta.y1 < a.y1) { ta.y1 = a.y1; ta.y2 = a.y1 + lh; }   // short tape: keep the numbers whole
            t.text = b;
            lv_draw_label(layer, &t, &ta);
        }
    }
    if (!isnan(to)) {
        float dd = to - mid;
        while (dd > 180) dd -= 360;
        while (dd < -180) dd += 360;
        if (dd < -span / 2) dd = -span / 2;
        if (dd > span / 2) dd = span / 2;
        int x = a.x1 + w / 2 + (int)(dd * ppd);
        lv_draw_rect_dsc_t r;
        lv_draw_rect_dsc_init(&r);
        r.bg_color = C(T->ok);
        r.radius = 3;
        lv_area_t m = {x - 6, base - h / 2, x + 6, base};
        lv_draw_rect(layer, &r, &m);
    }
    if (!isnan(hdg)) {
        lv_draw_triangle_dsc_t tr;
        lv_draw_triangle_dsc_init(&tr);
        tr.bg_color = C(T->accent);
        int x = a.x1 + w / 2;
        tr.p[0].x = x - 7; tr.p[0].y = base + 4;
        tr.p[1].x = x + 7; tr.p[1].y = base + 4;
        tr.p[2].x = x; tr.p[2].y = base - 8;
        lv_draw_triangle(layer, &tr);
    }
}

// The turn arrow: a ring with an arrow turned by VerseGuide's turn (straight up: on course).
static void arrow_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int r = lv_area_get_width(&a) / 2, cx = a.x1 + r, cy = a.y1 + r;
    float turn = vmfd_f(VF_VG_GUIDE_TURN, NAN);
    bool known = !isnan(turn);
    uint32_t col = !known ? T->dim : fabsf(turn) < 3 ? T->ok : T->caution;
    lv_draw_arc_dsc_t ad;
    lv_draw_arc_dsc_init(&ad);
    ad.center.x = cx; ad.center.y = cy; ad.radius = (uint16_t)(r - 2);
    ad.width = (uint16_t)(r > 30 ? 4 : 3);
    ad.start_angle = 0; ad.end_angle = 360;
    ad.color = C(col);
    lv_draw_arc(layer, &ad);
    if (!known) return;
    float t = turn;
    if (t > 90) t = 90;
    if (t < -90) t = -90;
    float ang = (t - 90) * 0.0174533f, len = r * 0.62f;
    float ux = cosf(ang), uy = sinf(ang);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(col);
    l.width = r > 30 ? 7 : 5;
    l.round_start = l.round_end = 1;
    l.p1.x = cx - ux * len * 0.6f; l.p1.y = cy - uy * len * 0.6f;
    l.p2.x = cx + ux * len * 0.45f; l.p2.y = cy + uy * len * 0.45f;
    lv_draw_line(layer, &l);
    lv_draw_triangle_dsc_t tr;
    lv_draw_triangle_dsc_init(&tr);
    tr.bg_color = C(col);
    float hx = cx + ux * len, hy = cy + uy * len, px = -uy, py = ux, hw = r * 0.3f;
    tr.p[0].x = hx; tr.p[0].y = hy;
    tr.p[1].x = hx - ux * hw * 1.2f + px * hw; tr.p[1].y = hy - uy * hw * 1.2f + py * hw;
    tr.p[2].x = hx - ux * hw * 1.2f - px * hw; tr.p[2].y = hy - uy * hw * 1.2f - py * hw;
    lv_draw_triangle(layer, &tr);
}

// A caption and its value on one line, for small screens. Child 1 is the value,
// like ui_readout, so ui_readout_set works on it.
static lv_obj_t *nav_pair(lv_obj_t *parent, const char *title, const lv_font_t *font) {
    lv_obj_t *r = ui_row(parent, 4);
    lv_obj_set_width(r, LV_SIZE_CONTENT);
    lv_obj_set_flex_align(r, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(r, F.label, T->dim, ui_up(title));
    lv_obj_t *v = ui_label(r, font, T->text, "--");
    lv_label_set_long_mode(v, LV_LABEL_LONG_CLIP);
    return r;
}

// ---- Destination picker (StarScreen's own navigation) ---------------------------------------------
// The bridge sends eight rows of the current category and page; tapping one sets it as the
// destination. Everything is worked out on the bridge, from StarMap's places.

static const char *PK_CATS[12] = {"Near", "Mission", "Outposts", "Caves", "Wrecks", "Other", "Favs", "Bodies", "Trade", "Refine", "Heal", "Refuel"};

static void pick_show(bool on);
static void pick_update(void);

static void locate_cb(lv_event_t *e) {
    (void)e;
    if (vmfd_i(VF_NAV_LOCATE, 0) == 0) { ui_toast("Type /showlocation in the game's chat", SEV_NONE); return; }
    vmfd_send_nav(1, 0);
    ui_toast("Locating", SEV_NONE);
}
// The star map's Services key: NAV, with the list open on places that trade.
static bool s_pick_services;
void ui_nav_services(void) {
    s_pick_services = true;
    vmfd_send_nav(3, 8);
    ui_show_page_later(PG_NAV);
}
static void pick_open_cb(lv_event_t *e) { (void)e; pick_show(true); vmfd_send_nav(7, 0); }
static void pick_close_cb(lv_event_t *e) { (void)e; pick_show(false); }
static void pick_cat_cb(lv_event_t *e) { vmfd_send_nav(3, (int16_t)(intptr_t)lv_event_get_user_data(e)); }
// A finger up or down the list scrolls it, a row at a time, and a flick carries on a little: the
// bridge has the whole list and sends the eight rows in view.
static int16_t s_pk_dy, s_pk_v;
static bool s_pk_moved;
static void pick_scroll_cb(lv_event_t *e) {
    lv_event_code_t c = lv_event_get_code(e);
    if (c == LV_EVENT_PRESSED) { s_pk_dy = s_pk_v = 0; s_pk_moved = false; return; }
    int h = lv_obj_get_height(lv_event_get_target(e));
    if (h < 8) return;
    if (c == LV_EVENT_PRESSING) {
        lv_point_t v;
        lv_indev_get_vect(lv_indev_active(), &v);
        s_pk_dy += v.y;
        s_pk_v = (int16_t)((s_pk_v + v.y) / 2);
        int n = s_pk_dy / h;
        if (!n && !s_pk_moved && LV_ABS(s_pk_dy) > h / 2) n = s_pk_dy > 0 ? 1 : -1;
        if (!n) return;
        s_pk_dy -= n * h;
        s_pk_moved = true;
        vmfd_send_nav(10, (int16_t)-n);
    } else if (s_pk_moved && LV_ABS(s_pk_v) > h / 4) {
        vmfd_send_nav(10, (int16_t)(-s_pk_v * 6 / h));
    }
}
// Where in the list the rows in view are, at its right edge. From the heading: "Near you 9-16 of 112".
static void pick_bar_cb(lv_event_t *e) {
    const char *t = vmfd_get_s(VF_NAV_LIST_TITLE), *of = t ? strstr(t, " of ") : NULL;
    if (!of) return;
    const char *p = of;
    while (p > t && p[-1] != ' ') p--;
    int a = atoi(p), n = atoi(of + 4);
    if (n <= 8 || a < 1) return;
    lv_area_t o;
    lv_obj_get_coords(lv_event_get_target(e), &o);
    int H = lv_area_get_height(&o), h = H * 8 / n;
    if (h < 14) h = 14;
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = C(T->accent);
    d.radius = 2;
    lv_area_t b = {o.x2 - 3, o.y1 + (H - h) * (a - 1) / (n - 8), o.x2, 0};
    b.y2 = b.y1 + h - 1;
    lv_draw_rect(lv_event_get_layer(e), &d, &b);
}
static void pick_row_cb(lv_event_t *e) {
    if (s_pk_moved) return;   // the end of a scroll, not a tap
    int i = (int)(intptr_t)lv_event_get_user_data(e);
    if (i >= vmfd_i(VF_NAV_LIST_N, 0)) return;
    vmfd_send_nav(2, (int16_t)i);
    pick_show(false);
    ui_toast("Destination set", SEV_OK);
}
static void pick_page_cb(lv_event_t *e) { vmfd_send_nav(4, (int16_t)(intptr_t)lv_event_get_user_data(e)); }
static void pick_clear_cb(lv_event_t *e) { (void)e; vmfd_send_nav(5, 0); pick_show(false); ui_toast("Destination cleared", SEV_NONE); }
static void pick_fav_cb(lv_event_t *e) { (void)e; vmfd_send_nav(6, 0); }
static void layer_cb(lv_event_t *e) {
    (void)e;
    if (!(vmfd_i(VF_NAV_LAYERS, 0) & 2)) { ui_toast("Export biomes in StarScreen's Planet maps", SEV_NONE); return; }
    vmfd_send_nav(8, 0);
}
static void pois_cb(lv_event_t *e) { (void)e; vmfd_send_nav(9, 0); }

// A small button with its label in a smaller font on small screens.
static lv_obj_t *small_btn(lv_obj_t *parent, const char *text, lv_event_cb_t cb, void *user, int w_pct) {
    lv_obj_t *b = ui_nav_btn(parent, text, cb, user, false);
    lv_obj_set_size(b, LV_PCT(w_pct), g_compact ? 22 : 32);
    lv_obj_t *l = lv_obj_get_child(b, 0);
    if (g_compact && l) lv_obj_set_style_text_font(l, &lv_font_montserrat_12, 0);
    return b;
}

static void build_picker(void) {
    int gap = g_compact ? 2 : 4;
    lv_obj_t *pk = ui_box(s_content);
    W.pk = pk;
    lv_obj_add_flag(pk, LV_OBJ_FLAG_FLOATING);
    lv_obj_set_size(pk, LV_PCT(100), LV_PCT(100));
    lv_obj_set_pos(pk, 0, 0);
    lv_obj_set_style_bg_color(pk, C(T->panel), 0);
    lv_obj_set_style_bg_opa(pk, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(pk, 2, 0);
    lv_obj_set_style_border_color(pk, C(T->accent), 0);
    lv_obj_set_style_radius(pk, T->radius, 0);
    lv_obj_set_style_pad_all(pk, g_compact ? 4 : 8, 0);
    lv_obj_set_flex_flow(pk, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(pk, gap, 0);
    lv_obj_add_flag(pk, LV_OBJ_FLAG_HIDDEN);
    lv_obj_t *head = ui_row(pk, gap);
    lv_obj_set_width(head, LV_PCT(100));
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    W.pk_title = ui_label(head, g_compact ? F.small : F.body, T->accent, ui_up("Destination"));
    lv_label_set_long_mode(W.pk_title, LV_LABEL_LONG_DOT);
    lv_obj_set_flex_grow(W.pk_title, 1);
    lv_obj_set_width(W.pk_title, 1);
    small_btn(head, "Close", pick_close_cb, NULL, 18);
    lv_obj_t *cats = ui_row(pk, gap);
    lv_obj_set_width(cats, LV_PCT(100));
    lv_obj_set_flex_flow(cats, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(cats, gap, 0);
    for (int i = 0; i < 12; i++) W.pk_cats[i] = small_btn(cats, PK_CATS[i], pick_cat_cb, (void *)(intptr_t)i, 23);
    lv_obj_t *list = ui_col(pk, gap);
    lv_obj_set_width(list, LV_PCT(100));
    lv_obj_set_flex_grow(list, 1);
    lv_obj_set_style_pad_right(list, 8, 0);
    lv_obj_remove_flag(list, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_add_event_cb(list, pick_bar_cb, LV_EVENT_DRAW_POST, NULL);
    W.pk_list = list;
    for (int i = 0; i < 8; i++) {
        lv_obj_t *r = ui_nav_btn(list, "", pick_row_cb, (void *)(intptr_t)i, false);
        static const lv_event_code_t ev[] = {LV_EVENT_PRESSED, LV_EVENT_PRESSING, LV_EVENT_RELEASED, LV_EVENT_PRESS_LOST};
        for (int k = 0; k < 4; k++) lv_obj_add_event_cb(r, pick_scroll_cb, ev[k], NULL);
        lv_obj_remove_flag(r, LV_OBJ_FLAG_SCROLL_CHAIN_VER);
        lv_obj_add_flag(r, LV_OBJ_FLAG_PRESS_LOCK);
        lv_obj_set_width(r, LV_PCT(100));
        lv_obj_set_height(r, LV_PCT(11));   // eight to the list, however many there are
        lv_obj_set_style_pad_hor(r, 6, 0);
        lv_obj_t *nl = lv_obj_get_child(r, 0);
        lv_obj_set_style_text_font(nl, g_compact ? &lv_font_montserrat_12 : F.body, 0);
        lv_label_set_long_mode(nl, LV_LABEL_LONG_DOT);
        lv_obj_set_width(nl, LV_PCT(g_compact ? 74 : 62));
        lv_obj_align(nl, LV_ALIGN_LEFT_MID, 0, 0);
        lv_obj_t *dl = ui_label(r, g_compact ? &lv_font_montserrat_12 : F.small, T->dim, "");
        lv_label_set_long_mode(dl, LV_LABEL_LONG_DOT);
        lv_obj_set_width(dl, LV_PCT(g_compact ? 25 : 37));
        lv_obj_set_style_text_align(dl, LV_TEXT_ALIGN_RIGHT, 0);
        lv_obj_align(dl, LV_ALIGN_RIGHT_MID, 0, 0);
        W.pk_rows[i] = r;
        W.pk_name[i] = nl;
        W.pk_dist[i] = dl;
    }
    lv_obj_t *foot = ui_row(pk, gap);
    lv_obj_set_width(foot, LV_PCT(100));
    small_btn(foot, LV_SYMBOL_LEFT, pick_page_cb, (void *)(intptr_t)-1, 15);
    small_btn(foot, LV_SYMBOL_RIGHT, pick_page_cb, (void *)(intptr_t)1, 15);
    small_btn(foot, "Clear", pick_clear_cb, NULL, 17);
    W.pk_fav = small_btn(foot, "Fav", pick_fav_cb, NULL, 15);
    W.pk_layer = small_btn(foot, "Biomes", layer_cb, NULL, 17);
    W.pk_pois = small_btn(foot, "Places", pois_cb, NULL, 15);
}

static void pick_show(bool on) {
    if (!W.pk) return;
    if (on) { lv_obj_remove_flag(W.pk, LV_OBJ_FLAG_HIDDEN); lv_obj_move_foreground(W.pk); pick_update(); }
    else lv_obj_add_flag(W.pk, LV_OBJ_FLAG_HIDDEN);
}

static void btn_text(lv_obj_t *b, const char *t) {
    if (b && lv_obj_get_child(b, 0)) ui_set_text(lv_obj_get_child(b, 0), ui_up(t));
}

static void btn_sel(lv_obj_t *b, bool sel) {
    if (!b) return;
    lv_obj_set_style_bg_color(b, C(sel ? T->accent : T->panel2), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    lv_obj_t *l = lv_obj_get_child(b, 0);
    if (l) lv_obj_set_style_text_color(l, C(sel ? T->on_accent : T->text), 0);
}

static void layer_texts(void) {
    int have = vmfd_i(VF_NAV_LAYERS, 0), layer = vmfd_i(VF_NAV_LAYER, 0);
    bool pois = vmfd_b(VF_NAV_POIS_ON);
    // Each button says what's shown, lit while it is on.
    bool bio = (have & 2) && layer == 1;
    btn_text(W.g_layer, bio ? "Biomes on" : "Biomes off");
    btn_text(W.pk_layer, bio ? "Biomes on" : "Biomes off");
    btn_text(W.g_pois, pois ? "Places on" : "Places off");
    btn_text(W.pk_pois, pois ? "Places on" : "Places off");
    btn_sel(W.g_layer, bio);
    btn_sel(W.pk_layer, bio);
    btn_sel(W.g_pois, pois);
    btn_sel(W.pk_pois, pois);
}

static void pick_update(void) {
    if (!W.pk || lv_obj_has_flag(W.pk, LV_OBJ_FLAG_HIDDEN)) return;
    const char *t = vmfd_get_s(VF_NAV_LIST_TITLE);
    if (strcmp(lv_label_get_text(W.pk_title), ui_up(t && *t ? t : "Destination"))) lv_obj_invalidate(W.pk_list);
    ui_set_text(W.pk_title, ui_up(t && *t ? t : "Destination"));
    int cat = vmfd_i(VF_NAV_LIST_CAT, 0), n = vmfd_i(VF_NAV_LIST_N, 0);
    for (int i = 0; i < 12; i++) btn_sel(W.pk_cats[i], i == cat);
    for (int i = 0; i < 8; i++) {
        const char *row = i < n ? vmfd_get_s((uint16_t)(VF_NAV_LIST0 + i)) : NULL;
        char f[4][48] = {{0}};
        int k = 0;
        if (row) {
            const char *p = row;
            while (*p && k < 4) {
                const char *q = strchr(p, '|');
                size_t len = q ? (size_t)(q - p) : strlen(p);
                if (len > 47) len = 47;
                memcpy(f[k], p, len);
                f[k][len] = 0;
                k++;
                if (!q) break;
                p = q + 1;
            }
        }
        char name[64], dist[64];
        snprintf(name, sizeof name, "%s%s", f[3][0] == '1' ? "* " : "", f[0]);
        if (f[2][0] && !g_compact) snprintf(dist, sizeof dist, "%s  %s", f[2], f[1]); else snprintf(dist, sizeof dist, "%s", f[1]);
        ui_set_text(W.pk_name[i], row ? name : "");
        ui_set_text(W.pk_dist[i], row ? dist : "");
        if (row) lv_obj_remove_flag(W.pk_rows[i], LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(W.pk_rows[i], LV_OBJ_FLAG_HIDDEN);
    }
    btn_text(W.pk_fav, vmfd_b(VF_NAV_FAV) ? "Unfav" : "Fav");
    layer_texts();
}

// ---- Compass ----------------------------------------------------------------------------------------
// In a seat the card turns with the ship (the mark at the top is the nose); on foot it turns to the
// way you walk, worked out by the bridge from your positions (the game sends no facing on foot), and
// standing still it shows north up with an arrow to the destination. A destination's bearing is the
// accent marker on the ring. Dimmed with no position.
static void compass_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int capt = lv_font_get_line_height(F.small) + 2;
    int side = lv_area_get_width(&a) < lv_area_get_height(&a) - capt ? lv_area_get_width(&a) : lv_area_get_height(&a) - capt;
    if (side < 30) return;
    int r = side / 2 - 2, cx = (a.x1 + a.x2) / 2, cy = a.y1 + side / 2;
    int src = vmfd_i(VF_NAV_COURSE_SRC, 0);
    float course = vmfd_f(VF_NAV_COURSE, NAN);
    bool turn = (src == 1 || src == 2) && !isnan(course);
    float card = turn ? course : 0;            // the direction at the top of the card
    const char *to = vmfd_get_s(VF_VG_ROUTE_TO);
    float brg = (vmfd_i(VF_VG_STATE, 0) == 3 && to && *to) ? vmfd_f(VF_VG_ROUTE_HDG, NAN) : NAN;
    uint32_t ring = src ? T->accent2 : T->line, ink = src ? T->text : T->dim;
    lv_draw_arc_dsc_t ad;
    lv_draw_arc_dsc_init(&ad);
    ad.center.x = cx; ad.center.y = cy; ad.radius = (uint16_t)r;
    ad.width = (uint16_t)(r > 40 ? 3 : 2);
    ad.start_angle = 0; ad.end_angle = 360;
    ad.color = C(ring);
    lv_draw_arc(layer, &ad);
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.round_start = l.round_end = 1;
    for (int k = 0; k < 8; k++) {   // ticks every 45 degrees
        float ang = (k * 45 - card - 90) * 0.0174533f, ux = cosf(ang), uy = sinf(ang);
        float in = k % 2 ? 0.86f : 0.78f;
        l.color = C(k == 0 && src ? T->accent : ring);
        l.width = k % 2 ? 2 : 3;
        l.p1.x = cx + ux * r * in; l.p1.y = cy + uy * r * in;
        l.p2.x = cx + ux * (r - 1); l.p2.y = cy + uy * (r - 1);
        lv_draw_line(layer, &l);
    }
    lv_draw_label_dsc_t t;
    lv_draw_label_dsc_init(&t);
    t.font = F.small;
    t.align = LV_TEXT_ALIGN_CENTER;
    int fh = lv_font_get_line_height(F.small);
    static const char *const nesw[4] = {"N", "E", "S", "W"};
    for (int k = 0; k < 4 && r > 26; k++) {
        float ang = (k * 90 - card - 90) * 0.0174533f;
        int lx = cx + (int)(cosf(ang) * r * 0.55f), ly = cy + (int)(sinf(ang) * r * 0.55f);
        t.color = C(k == 0 && src ? T->accent : ink);
        t.text = nesw[k];
        lv_area_t ta = {lx - fh, ly - fh / 2, lx + fh, ly + fh / 2};
        lv_draw_label(layer, &t, &ta);
    }
    lv_draw_triangle_dsc_t tr;
    lv_draw_triangle_dsc_init(&tr);
    if (!isnan(brg) && src) {
        if (turn) {   // the destination's marker on the ring
            float ang = (brg - card - 90) * 0.0174533f, ux = cosf(ang), uy = sinf(ang), px = -uy, py = ux;
            float tip = r * 0.74f, base = r + 1, hw = r * 0.16f;
            tr.bg_color = C(T->caution);
            tr.p[0].x = cx + ux * tip; tr.p[0].y = cy + uy * tip;
            tr.p[1].x = cx + ux * base + px * hw; tr.p[1].y = cy + uy * base + py * hw;
            tr.p[2].x = cx + ux * base - px * hw; tr.p[2].y = cy + uy * base - py * hw;
            lv_draw_triangle(layer, &tr);
        } else {      // north up: an arrow from the middle toward the destination
            float ang = (brg - 90) * 0.0174533f, ux = cosf(ang), uy = sinf(ang), px = -uy, py = ux;
            l.color = C(T->caution);
            l.width = r > 40 ? 4 : 3;
            l.p1.x = cx - ux * r * 0.2f; l.p1.y = cy - uy * r * 0.2f;
            l.p2.x = cx + ux * r * 0.45f; l.p2.y = cy + uy * r * 0.45f;
            lv_draw_line(layer, &l);
            float hx = cx + ux * r * 0.7f, hy = cy + uy * r * 0.7f, hw = r * 0.16f;
            tr.bg_color = C(T->caution);
            tr.p[0].x = hx; tr.p[0].y = hy;
            tr.p[1].x = hx - ux * hw * 1.6f + px * hw; tr.p[1].y = hy - uy * hw * 1.6f + py * hw;
            tr.p[2].x = hx - ux * hw * 1.6f - px * hw; tr.p[2].y = hy - uy * hw * 1.6f - py * hw;
            lv_draw_triangle(layer, &tr);
        }
    }
    if (turn) {   // the lubber mark: where you point
        float hw = r * 0.14f;
        tr.bg_color = C(T->text);
        tr.p[0].x = cx; tr.p[0].y = cy - r + r * 0.16f;
        tr.p[1].x = cx - hw; tr.p[1].y = cy - r - 2;
        tr.p[2].x = cx + hw; tr.p[2].y = cy - r - 2;
        lv_draw_triangle(layer, &tr);
    }
    // Under it: the heading, or what it's showing.
    char b[24];
    static const char *const pts[8] = {"N", "NE", "E", "SE", "S", "SW", "W", "NW"};
    if (turn) snprintf(b, sizeof b, "%03d %s", (int)lroundf(course) % 360, pts[(int)lroundf(course / 45.0f) % 8]);
    else if (src == 3) snprintf(b, sizeof b, "%s", ui_up("N up"));
    else snprintf(b, sizeof b, "--");   // no position yet
    t.color = C(src ? T->text : T->dim);
    t.text = b;
    lv_area_t ca = {a.x1, cy + r + 3, a.x2, cy + r + 3 + capt};
    lv_draw_label(layer, &t, &ca);
}

static lv_obj_t *compass_make(lv_obj_t *parent, int side) {
    lv_obj_t *c = ui_box(parent);
    lv_obj_set_size(c, side, side + lv_font_get_line_height(F.small) + 4);
    lv_obj_add_event_cb(c, compass_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    return c;
}

static void build_nav(void) {
    int gap = UI_PAD;
    int cw = content_w(), ch = content_h();
    lv_obj_t *col = ui_col(s_content, gap);
    lv_obj_set_size(col, LV_PCT(100), LV_PCT(100));
    // Steering, across the top.
    lv_obj_t *st = ui_panel(col, "steering");
    lv_obj_t *stp = lv_obj_get_parent(st);
    // Its title: "Steering" only while it steers you somewhere, else "Route".
    {
        lv_obj_t *head = lv_obj_get_child(stp, 0);
        W.g_st_title = (head && head != st) ? lv_obj_get_child(head, -1) : NULL;
    }
    lv_obj_set_width(stp, LV_PCT(100));
    // As tall as what it holds (a share of the page cut off its numbers on some themes),
    // and at least the share it had.
    lv_obj_set_height(stp, LV_SIZE_CONTENT);
    lv_obj_set_style_min_height(stp, ch * (g_compact ? 46 : 44) / 100, 0);
    lv_obj_set_flex_flow(st, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(st, g_compact ? 1 : 3, 0);
    lv_obj_set_flex_grow(st, 0);
    lv_obj_set_height(st, LV_SIZE_CONTENT);
    W.g_msg = ui_label(st, F.body, T->dim, "Press Locate, then Destination.");
    lv_label_set_long_mode(W.g_msg, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.g_msg, LV_PCT(100));
    W.g_steer = ui_col(st, g_compact ? 1 : 3);
    lv_obj_set_width(W.g_steer, LV_PCT(100));
    lv_obj_set_height(W.g_steer, LV_SIZE_CONTENT);
    W.g_tape = ui_box(W.g_steer);
    lv_obj_set_size(W.g_tape, LV_PCT(100), g_compact ? 30 : 40);
    lv_obj_add_event_cb(W.g_tape, tape_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_t *mid = ui_row(W.g_steer, g_compact ? 6 : 12);
    lv_obj_set_width(mid, LV_PCT(100));
    lv_obj_set_flex_align(mid, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    int as = g_compact ? 34 : 46;
    W.g_arrow = ui_box(mid);
    lv_obj_set_size(W.g_arrow, as, as);
    lv_obj_add_event_cb(W.g_arrow, arrow_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_t *words = ui_col(mid, 0);
    lv_obj_set_flex_grow(words, 1);
    lv_obj_set_width(words, 1);
    W.g_instr = ui_label(words, F.value, T->caution, "");
    lv_label_set_long_mode(W.g_instr, LV_LABEL_LONG_DOT);
    lv_obj_set_width(W.g_instr, LV_PCT(100));
    W.g_to = ui_label(words, F.body, T->text, "");
    lv_label_set_long_mode(W.g_to, LV_LABEL_LONG_DOT);
    lv_obj_set_width(W.g_to, LV_PCT(100));
    if (g_compact) {
        // No room for a row of its own: the numbers sit beside the instruction.
        lv_obj_t *nums = ui_col(mid, 0);
        W.g_dist = nav_pair(nums, "dist", F.small);
        W.g_eta = nav_pair(nums, "eta", F.small);
        W.g_hdg = nav_pair(nums, "hdg", F.small);
        lv_obj_add_flag(W.g_hdg, LV_OBJ_FLAG_HIDDEN);   // the tape already shows the heading
    } else {
        lv_obj_t *nums = ui_row(W.g_steer, gap);
        lv_obj_set_width(nums, LV_PCT(100));
        W.g_dist = ui_readout(nums, "distance", F.body);
        W.g_eta = ui_readout(nums, "eta", F.body);
        W.g_hdg = ui_readout(nums, "heading", F.body);
        for (int k = 0; k < 3; k++) lv_obj_set_flex_grow(lv_obj_get_child(nums, k), 1);
    }

    // The body you're on, and where you are.
    lv_obj_t *row = ui_row(col, gap);
    lv_obj_set_width(row, LV_PCT(100));
    lv_obj_set_flex_grow(row, 1);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_t *bp = grow_panel(row, "surface", 2);
    // The whole panel (frame and title) is what hides at a station.
    W.g_surf = bp;
    while (lv_obj_get_parent(W.g_surf) && lv_obj_get_parent(W.g_surf) != row) W.g_surf = lv_obj_get_parent(W.g_surf);
    lv_obj_set_flex_flow(bp, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(bp, gap, 0);
    lv_obj_set_flex_align(bp, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_update_layout(col);
    int ps = lv_obj_get_content_height(bp) - 2, stat_h = ps;
    // Measured before the location card joins the row: this card gets two thirds of it then.
    int bw = lv_obj_get_content_width(bp) * 2 / 3;
    int pw = bw / 2;
    if (ps > pw) ps = pw;
    // Room beside it for the latitude column, however tall the panel is (a narrow window).
    int beside = g_compact ? 70 : 120;
    if (ps > bw - beside - gap) ps = bw - beside - gap;
    if (ps < 40) ps = 40;
    W.g_planet = ui_planet(bp, ps, 1);
    lv_obj_t *rd = ui_col(bp, g_compact ? 0 : 2);
    lv_obj_set_flex_grow(rd, 1);
    // As tall as the panel, from the top: with more lines than fit, the extra ones go (see
    // update_nav), never the latitude off the top or the buttons off the bottom.
    lv_obj_set_height(rd, LV_PCT(100));
    lv_obj_remove_flag(rd, LV_OBJ_FLAG_SCROLLABLE);
    W.g_rd = rd;
    if (g_compact) {
        W.g_lat = nav_pair(rd, "lat", F.body);
        W.g_lon = nav_pair(rd, "lon", F.body);
        W.g_alt = nav_pair(rd, "alt", F.body);
        W.g_ltime = nav_pair(rd, "local", F.body);
    } else {
        // Label and value on one line each, so the sun, the nearest place and the buttons fit too.
        W.g_lat = nav_pair(rd, "lat", F.value);
        W.g_lon = nav_pair(rd, "lon", F.value);
        W.g_alt = nav_pair(rd, "alt", F.value);
        W.g_ltime = nav_pair(rd, "local time", F.value);
    }
    lv_obj_add_flag(W.g_ltime, LV_OBJ_FLAG_HIDDEN);
    W.g_sun = ui_label(rd, F.small, T->caution, "");
    lv_label_set_long_mode(W.g_sun, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.g_sun, LV_PCT(100));
    // Biome, too low for quantum, the nearest place.
    W.g_here = ui_label(rd, g_compact ? &lv_font_montserrat_12 : F.small, T->dim, "");
    lv_label_set_long_mode(W.g_here, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.g_here, LV_PCT(100));
    if (!g_compact) {
        lv_obj_t *lb = ui_row(rd, 4);
        lv_obj_set_width(lb, LV_PCT(100));
        W.g_layer = small_btn(lb, "Biomes", layer_cb, NULL, 48);
        W.g_pois = small_btn(lb, "Places on", pois_cb, NULL, 48);
    }
    // At a station: the station itself, where the planet was.
    lv_obj_t *sp2 = grow_panel(row, "station", 2);
    W.g_stat_p = sp2;
    while (lv_obj_get_parent(W.g_stat_p) && lv_obj_get_parent(W.g_stat_p) != row) W.g_stat_p = lv_obj_get_parent(W.g_stat_p);
    W.g_stat = ui_station(sp2);
    lv_obj_set_width(W.g_stat, LV_PCT(100));
    lv_obj_set_height(W.g_stat, stat_h < 40 ? 40 : stat_h);
    lv_obj_add_flag(W.g_stat_p, LV_OBJ_FLAG_HIDDEN);
    lv_obj_t *lp = grow_panel(row, "location", 1);
    lv_obj_set_flex_flow(lp, LV_FLEX_FLOW_COLUMN);
    W.n_sys = ui_label(lp, F.small, T->dim, "--");
    lv_label_set_long_mode(W.n_sys, LV_LABEL_LONG_DOT);
    lv_obj_set_width(W.n_sys, LV_PCT(100));
    W.n_body = ui_label(lp, F.value, T->text, "");
    lv_label_set_long_mode(W.n_body, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.n_body, LV_PCT(100));
    if (T->frame == VT_FRAME_ELBOW) {
        // StarTrip: the card's title stands alone at the right of its heading, so the place's
        // name goes on that line, at the left, and the picture gets the height.
        lv_obj_t *frame = lv_obj_get_parent(lp);
        lv_obj_t *head = lv_obj_get_child(frame, 0);
        lv_obj_t *title = head && head != lp ? lv_obj_get_child(head, 0) : NULL;
        if (title) {
            lv_obj_set_parent(W.n_body, head);
            lv_obj_move_to_index(W.n_body, 0);
            lv_label_set_long_mode(W.n_body, LV_LABEL_LONG_WRAP);   // a long name takes two lines
            lv_obj_set_width(W.n_body, 1);
            lv_obj_set_flex_grow(W.n_body, 3);
            lv_obj_set_flex_grow(title, 0);
            lv_obj_set_width(title, LV_SIZE_CONTENT);
            lv_obj_set_flex_align(head, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
        }
    }
    W.g_route = ui_label(lp, F.body, T->text, "");
    lv_label_set_long_mode(W.g_route, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.g_route, LV_PCT(100));
    // Warnings at the destination (armistice, no-fly), then what it is and how to get in.
    W.g_zone = ui_label(lp, F.small, T->warning, "");
    lv_label_set_long_mode(W.g_zone, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.g_zone, LV_PCT(100));
    W.g_card = ui_label(lp, g_compact ? &lv_font_montserrat_12 : F.small, T->text, "");
    lv_label_set_long_mode(W.g_card, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.g_card, LV_PCT(100));
    W.g_src = ui_label(lp, &lv_font_montserrat_12, T->dim, "");
    lv_label_set_long_mode(W.g_src, LV_LABEL_LONG_DOT);
    lv_obj_set_width(W.g_src, LV_PCT(100));
    lv_obj_add_flag(W.g_src, LV_OBJ_FLAG_HIDDEN);   // where the position came from: not shown
    // Your CrimeStat, if any (pale yellow 1 to bright red 5).
    W.g_cs = ui_chip(lp, "CRIMESTAT");
    ui_chip_crimestat(W.g_cs, 0);
    // A picture of where you are, from the Star Citizen Wiki, fitted into the space left and set to
    // the left. Not on small screens. Who took it and its licence are in the StarScreen app's list
    // of photo credits, so the photo gets the room here.
    W.g_pic = lv_image_create(lp);
    lv_obj_set_width(W.g_pic, LV_PCT(100));
    lv_obj_set_flex_grow(W.g_pic, 1);
    lv_image_set_inner_align(W.g_pic, LV_IMAGE_ALIGN_LEFT_MID);   // scaled to fit in update_nav
    lv_obj_add_flag(W.g_pic, LV_OBJ_FLAG_HIDDEN);
    (void)cw;

    ui_nav_btn(s_rail, "Locate", locate_cb, NULL, false);
    ui_nav_btn(s_rail, "Destination", pick_open_cb, NULL, false);
    ui_action_btn(s_rail, "QT mode", "v_set_quantum_mode", NULL, BTN_TAP);
    ui_action_btn(s_rail, "NAV/SCM", "v_master_mode_cycle", st_scm, BTN_TAP);
    ui_action_btn(s_rail, "Star map", "v_starmap", NULL, BTN_TAP);
    ui_action_btn(s_rail, "ATC", "v_atc_request", NULL, BTN_TAP);   // ask for landing / hangar
    // The compass: under the buttons when they stand in a column; otherwise in the page's lower
    // right corner, beside where you are (StarTrip's centre panel puts that in the middle).
    int room = 0, cwid = 0;
    if (ui_actions_column()) {
        // What's left under the buttons (some themes' buttons fill the column).
        lv_obj_update_layout(s_rail);
        lv_area_t ca;
        lv_obj_get_content_coords(s_rail, &ca);
        int32_t bottom = ca.y1;
        for (uint32_t i = 0; i < lv_obj_get_child_count(s_rail); i++) {
            lv_area_t a;
            lv_obj_get_coords(lv_obj_get_child(s_rail, i), &a);
            if (a.y2 > bottom) bottom = a.y2;
        }
        room = ca.y2 - bottom - lv_obj_get_style_pad_row(s_rail, 0) - lv_font_get_line_height(F.small) - 4;
        cwid = lv_area_get_width(&ca);
    }
    if (room >= (g_compact ? 48 : 64)) {
        W.g_compass = compass_make(s_rail, room < cwid ? room : cwid);
    } else {
        int side = g_compact ? 72 : 120;
        lv_obj_t *cp = ui_col(row, 0);
        lv_obj_set_size(cp, side, LV_PCT(100));
        lv_obj_set_flex_align(cp, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        W.g_compass = compass_make(cp, side);
        if (ui_trip_centred()) {
            lv_obj_set_style_text_align(W.g_msg, LV_TEXT_ALIGN_CENTER, 0);
            lv_obj_set_style_text_align(W.g_instr, LV_TEXT_ALIGN_CENTER, 0);
            lv_obj_set_style_text_align(W.g_to, LV_TEXT_ALIGN_CENTER, 0);
        }
    }
    build_picker();
    if (s_pick_services) { s_pick_services = false; pick_show(true); }
}

static void show(lv_obj_t *o, bool on) { if (on) lv_obj_remove_flag(o, LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(o, LV_OBJ_FLAG_HIDDEN); }

static void fmt_latlon(char *b, size_t n, float v, char pos, char neg) {
    if (isnan(v)) snprintf(b, n, "--");
    else snprintf(b, n, "%.2f\xC2\xB0 %c", fabsf(v), v >= 0 ? pos : neg);
}

static void update_nav(void) {
    char b[96];
    if (W.g_compass) {   // redrawn when what it shows changes
        static int32_t last;
        int32_t k = (int32_t)lroundf(vmfd_f(VF_NAV_COURSE, -1) * 2) * 16 + vmfd_i(VF_NAV_COURSE_SRC, 0) * 4
                  + (int32_t)lroundf(vmfd_f(VF_VG_ROUTE_HDG, -1)) * 4096;
        if (k != last) { last = k; lv_obj_invalidate(W.g_compass); }
    }
    int st = vmfd_i(VF_VG_STATE, 0);
    bool on = st == 3;
    const char *to = vmfd_get_s(VF_VG_ROUTE_TO);
    bool route = on && to && *to;
    int warn = vmfd_i(VF_VG_GUIDE_WARN, 0), gs = vmfd_i(VF_VG_GUIDE_STATE, 0);
    int own = vmfd_i(VF_GND_WARN, 0);  // the bridge's own, which knows how hard this ship brakes
    if (own > warn) warn = own;
    bool arrived = vmfd_b(VF_VG_ARRIVED);
    show(W.g_steer, route || warn);
    show(W.g_msg, !(route || warn));
    if (W.g_st_title) ui_set_text(W.g_st_title, ui_up(route ? "Steering" : warn ? "Ground" : "Route"));
    {
        const char *m = vmfd_get_s(VF_VG_MSG);
        if (!on) ui_set_text(W.g_msg, st == 0 ? "Press Locate (or type /showlocation in the game's chat), then Destination." : (m && *m ? m : "Waiting for VerseGuide"));
        else ui_set_text(W.g_msg, m && *m ? m : "Press Destination to pick where to go.");
    }
    static const char *warns[4] = {"", "TOO LOW", "SINK RATE", "PULL UP"};
    const char *instr = vmfd_get_s(VF_VG_GUIDE_INSTR);
    const char *it = warn ? warns[warn & 3] : arrived ? "YOU HAVE ARRIVED" : (instr && *instr ? instr : "");
    ui_set_text(W.g_instr, ui_up(it));
    if (warn || arrived) ui_set_color(W.g_instr, (vmfd_millis() / 400) & 1 ? T->dim : (warn == 3 ? T->warning : warn ? T->caution : T->ok));
    else ui_set_color(W.g_instr, gs == 2 ? T->caution : T->dim);
    if (route) { snprintf(b, sizeof b, "to %s", to); ui_set_text(W.g_to, b); }
    else ui_set_text(W.g_to, "");
    const char *d = vmfd_get_s(VF_VG_GUIDE_DIST);
    if (!(d && *d)) d = vmfd_get_s(VF_VG_ROUTE_DIST);
    ui_readout_set(W.g_dist, d && *d ? d : "--", d && *d ? SEV_OK : SEV_NONE);
    const char *eta = vmfd_get_s(VF_VG_GUIDE_ETA);
    ui_readout_set(W.g_eta, eta && *eta ? eta : "--", eta && *eta ? SEV_OK : SEV_NONE);
    float hdg = vmfd_f(VF_HEADING, NAN), rh = vmfd_f(VF_VG_ROUTE_HDG, NAN);
    if (!isnan(hdg) && !isnan(rh)) snprintf(b, sizeof b, "%03.0f\xC2\xB0 > %03.0f\xC2\xB0", hdg, rh);
    else if (!isnan(rh)) snprintf(b, sizeof b, "fly %03.0f\xC2\xB0", rh);
    else snprintf(b, sizeof b, "--");
    ui_readout_set(W.g_hdg, b, isnan(rh) ? SEV_NONE : SEV_OK);
    lv_obj_invalidate(W.g_tape);
    lv_obj_invalidate(W.g_arrow);

    // At a station or in a belt there's no planet to draw: the place card takes the row.
    bool at_st = vmfd_b(VF_NAV_NO_BODY) && ui_station_has();
    if (W.g_surf) show(W.g_surf, !vmfd_b(VF_NAV_NO_BODY));
    if (W.g_stat_p) show(W.g_stat_p, at_st);
    if (at_st) ui_station_update(W.g_stat);
    ui_planet_update(W.g_planet);
    float lat = vmfd_f(VF_VG_LAT, NAN), lon = vmfd_f(VF_VG_LON, NAN), alt = vmfd_f(VF_VG_ALT, NAN);
    fmt_latlon(b, sizeof b, lat, 'N', 'S');
    ui_readout_set(W.g_lat, b, isnan(lat) ? SEV_NONE : SEV_OK);
    fmt_latlon(b, sizeof b, lon, 'E', 'W');
    ui_readout_set(W.g_lon, b, isnan(lon) ? SEV_NONE : SEV_OK);
    if (!isnan(alt)) { ui_fmt_distance(b, sizeof b, alt); ui_readout_set(W.g_alt, b, SEV_OK); }
    else ui_readout_set(W.g_alt, "--", SEV_NONE);
    // The local time, by the sun where you stand: only on a planet or moon.
    {
        const char *lt = vmfd_get_s(VF_NAV_LOCAL_TIME);
        bool has = lt && *lt && !vmfd_b(VF_NAV_NO_BODY);
        show(W.g_ltime, has);
        if (has) ui_readout_set(W.g_ltime, lt, SEV_OK);
    }
    // How long to sunrise or sunset: StarScreen's own reckoning, else VerseGuide's line.
    const char *sun = vmfd_b(VF_NAV_NO_BODY) ? NULL : vmfd_get_s(VF_NAV_SUN_NEXT);
    if (!sun || !*sun) sun = on ? vmfd_get_s(VF_VG_SUN_LINE) : NULL;
    ui_set_text(W.g_sun, sun ? ui_up(sun) : "");
    show(W.g_sun, sun && *sun);

    const char *sys = vmfd_get_s(VF_LOC_SYSTEM), *body = vmfd_get_s(VF_LOC_BODY), *place = vmfd_get_s(VF_LOC_PLACE);
    const char *vb = vmfd_get_s(VF_VG_BODY);
    snprintf(b, sizeof b, "%s%s%s", sys ? sys : "--", body && vb ? "  >  " : "", body && vb ? body : "");
    ui_set_text(W.n_sys, ui_up(b));
    show(W.n_sys, sys && *sys);   // nothing known: no line of "--"
    ui_set_text(W.n_body, vb && *vb ? vb : place ? place : body ? body : "");
    if (route) { snprintf(b, sizeof b, "%s %s", LV_SYMBOL_RIGHT, to); ui_set_text(W.g_route, b); }
    else ui_set_text(W.g_route, "");
    show(W.g_route, route);   // an empty line would still take a line's height
    // Where the position came from isn't shown: it only took room.
    ui_chip_crimestat(W.g_cs, vmfd_i(VF_CRIMESTAT, 0));
    show(W.g_src, false);
    // What's around you.
    {
        char h[160] = "";
        const char *biome = vmfd_get_s(VF_NAV_BIOME), *near = vmfd_get_s(VF_NAV_NEAR);
        size_t o = 0;
        if (vmfd_b(VF_NAV_QT_LOW)) o += snprintf(h + o, sizeof h - o, "Too low for quantum\n");
        if (biome && *biome && o < sizeof h) o += snprintf(h + o, sizeof h - o, "%s\n", biome);
        if (!g_compact && near && *near && o < sizeof h) o += snprintf(h + o, sizeof h - o, "Near %s\n", near);
        if (o > 0 && o < sizeof h && h[o - 1] == '\n') h[o - 1] = 0;
        ui_set_text(W.g_here, h);
        show(W.g_here, h[0] != 0);
        // More than the panel holds: the places line goes, then the sun's.
        if (W.g_rd) {
            lv_obj_update_layout(W.g_rd);
            if (lv_obj_get_scroll_bottom(W.g_rd) > 0 && h[0]) {
                show(W.g_here, false);
                lv_obj_update_layout(W.g_rd);
            }
            // Still too much: the numbers in the smaller type, then the sun's line joins the clock's.
            if (lv_obj_get_scroll_bottom(W.g_rd) > 0 && F.value != F.body) {
                lv_obj_t *rows[4] = {W.g_lat, W.g_lon, W.g_alt, W.g_ltime};
                for (int i = 0; i < 4; i++) lv_obj_set_style_text_font(lv_obj_get_child(rows[i], 1), F.body, 0);
                lv_obj_update_layout(W.g_rd);
            }
            if (lv_obj_get_scroll_bottom(W.g_rd) > 0) {
                show(W.g_sun, false);
                const char *lt = vmfd_get_s(VF_NAV_LOCAL_TIME), *in = sun ? strstr(sun, " in ") : NULL;
                if (lt && *lt && in && !lv_obj_has_flag(W.g_ltime, LV_OBJ_FLAG_HIDDEN)) {
                    char j[64];
                    snprintf(j, sizeof j, "%s, %s %s", lt, strstr(sun, "unrise") ? "rise" : "set", in + 4);
                    ui_readout_set(W.g_ltime, j, SEV_OK);
                }
            }
        }
    }
    // The destination's card.
    {
        const char *zone = route ? vmfd_get_s(VF_NAV_ZONE) : NULL;
        ui_set_text(W.g_zone, zone && *zone ? ui_up(zone) : "");
        show(W.g_zone, zone && *zone);
        char c[400] = "";
        size_t o = 0;
        uint16_t lines_big[] = {VF_NAV_DEST_KIND, VF_NAV_STEP, VF_NAV_DEST_INFO1, VF_NAV_DEST_INFO2, VF_NAV_DEST_ENV, VF_NAV_DEST_SUN};
        uint16_t lines_small[] = {VF_NAV_STEP, VF_NAV_DEST_SUN};
        const uint16_t *ls = g_compact ? lines_small : lines_big;
        int nl = g_compact ? 2 : 6;
        for (int i = 0; route && i < nl && o < sizeof c; i++) {
            const char *v = vmfd_get_s(ls[i]);
            if (!v || !*v) continue;
            o += snprintf(c + o, sizeof c - o, "%s%s", o ? "\n" : "", v);
        }
        ui_set_text(W.g_card, c);
        show(W.g_card, c[0] != 0);
    }
    layer_texts();
    pick_update();

    // The picture of where you are.
    static lv_image_dsc_t pic;
    static uint32_t pic_gen = UINT32_MAX;
    static int32_t pic_rev;
    vmfd_planet_t pp;
    bool has = !g_compact && vmfd_planet(2, &pp);
    if (has && (pp.gen != pic_gen || pp.rev != pic_rev || lv_image_get_src(W.g_pic) != &pic)) {
        pic_gen = pp.gen;
        pic_rev = pp.rev;
        memset(&pic, 0, sizeof pic);
        pic.header.magic = LV_IMAGE_HEADER_MAGIC;
        pic.header.cf = LV_COLOR_FORMAT_RGB565;
        pic.header.w = (uint32_t)pp.w;
        pic.header.h = (uint32_t)pp.h;
        pic.header.stride = (uint32_t)pp.w * 2;
        pic.data = (const uint8_t *)pp.px;
        pic.data_size = (uint32_t)pp.w * pp.h * 2;
        lv_image_cache_drop(&pic);
        lv_image_set_src(W.g_pic, &pic);
    }
    show(W.g_pic, has);
    // With a picture the place's name is set smaller, to leave it room.
    const lv_font_t *nf = has ? F.body : F.value;
    if (lv_obj_get_style_text_font(W.n_body, 0) != nf) lv_obj_set_style_text_font(W.n_body, nf, 0);
    if (has) {
        // Fit the space the panel leaves it, keeping its shape (LVGL 9.2 has no "contain").
        int aw = lv_obj_get_content_width(W.g_pic), ah = lv_obj_get_content_height(W.g_pic);
        if (aw > 8 && ah > 8 && pp.w > 0 && pp.h > 0) {
            uint32_t sc = (uint32_t)LV_MIN(256L * aw / pp.w, 256L * ah / pp.h);
            if (sc < 32) sc = 32;
            if (lv_image_get_scale(W.g_pic) != (int32_t)sc) {
                lv_image_set_pivot(W.g_pic, 0, pp.h / 2);   // scaled from its left edge, so it stays to the left
                lv_image_set_scale(W.g_pic, sc);
            }
        }
    }

}

// ---- PERF -----------------------------------------------------------------------------------------

// Origin glass list helpers: a ▼ group band and a ticked row with the value on the right.
static void glass_band(lv_obj_t *parent, const char *title) {
    lv_obj_t *b = ui_row(parent, 6);
    lv_obj_set_width(b, LV_PCT(100));
    lv_obj_set_height(b, g_compact ? 18 : 26);
    lv_obj_set_style_bg_color(b, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_80, 0);
    lv_obj_set_style_pad_hor(b, 6, 0);
    lv_obj_set_flex_align(b, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(b, &lv_font_montserrat_12, T->accent, LV_SYMBOL_DOWN);
    ui_label(b, F.body, T->text, title);
}

static lv_obj_t *glass_row(lv_obj_t *parent, const char *name) {
    lv_obj_t *r = ui_box(parent);
    lv_obj_set_width(r, LV_PCT(100));
    lv_obj_set_flex_grow(r, 1);
    lv_obj_set_style_border_side(r, LV_BORDER_SIDE_BOTTOM, 0);
    lv_obj_set_style_border_width(r, 1, 0);
    lv_obj_set_style_border_color(r, C(T->line), 0);
    lv_obj_set_style_border_opa(r, LV_OPA_50, 0);
    lv_obj_t *l = ui_label(r, F.label, T->text, name);
    ui_tick_label(l);
    lv_obj_align(l, LV_ALIGN_LEFT_MID, g_compact ? 4 : 10, 0);
    lv_obj_t *v = ui_label(r, F.body, T->text, "--");
    lv_obj_align(v, LV_ALIGN_RIGHT_MID, -6, 0);
    return r;
}

static void build_perf_origin(void) {
    int cw = content_w(), ch = content_h(), gap = UI_PAD;
    lv_obj_t *row = ui_row(s_content, gap * 2);
    lv_obj_set_size(row, cw, ch);
    lv_obj_set_flex_align(row, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    int sw = cw * 30 / 100;
    lv_obj_t *stack = ui_col(row, g_compact ? 2 : 4);
    lv_obj_set_size(stack, sw, ch);
    int cellh = (ch - (g_compact ? 2 : 4) * 2) / 3;
    static const char *names[3] = {"fps", "ping", "server fps"};
    lv_obj_t **dst[3] = {&W.p_fps, &W.p_ping, &W.p_srv};
    for (int i = 0; i < 3; i++) {
        lv_obj_t *b = ui_box(stack);
        lv_obj_set_size(b, sw, cellh);
        lv_obj_set_style_bg_color(b, C(T->lamp_off), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_70, 0);
        lv_obj_set_style_border_width(b, 1, 0);
        lv_obj_set_style_border_color(b, C(T->accent2), 0);
        ui_shape(b, VT_SHAPE_TAB_L);
        lv_obj_t *r = ui_readout(b, names[i], i == 0 ? F.big : F.value);
        lv_obj_set_style_pad_left(r, cellh * 0.5f, 0);
        lv_obj_align(r, LV_ALIGN_LEFT_MID, 0, 0);
        *dst[i] = r;
    }
    lv_obj_t *list = ui_col(row, 0);
    lv_obj_set_height(list, ch);
    lv_obj_set_flex_grow(list, 1);
    glass_band(list, ui_up("Client"));
    W.p_frame = glass_row(list, "Frame time");
    W.p_gpu = glass_row(list, "GPU");
    W.p_main = glass_row(list, "Main thread");
    W.p_render = glass_row(list, "Render thread");
    W.p_vram = ui_barrow(list, "vram");
    glass_band(list, ui_up("Network"));
    W.p_loss = glass_row(list, "Packet loss");
    W.p_shard = glass_row(list, "Shard");
    if (!g_compact) {
        W.p_region = glass_row(list, "Region");
        W.p_up = glass_row(list, "Connected");
        W.p_cig = glass_row(list, "RSI status");
    }
    W.p_off = ui_label(list, F.small, T->caution, "Turn on Game Telemetry Debug Info in the game options.");
    lv_label_set_long_mode(W.p_off, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.p_off, LV_PCT(100));
}

static void build_perf(void) {
    if (VT_GAME_STYLE && g_layout == VMFD_LAYOUT_MFD) { build_perf_origin(); return; }
    int gap = UI_PAD;
    lv_obj_t *cols = columns(s_content, gap);
    lv_obj_t *cl = grow_panel(cols, "client", 1);
    lv_obj_set_flex_flow(cl, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(cl, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    W.p_fps = ui_readout(cl, "fps", F.huge);
    lv_obj_t *r = ui_row(cl, gap * 3);
    W.p_frame = ui_readout(r, "frame", F.value);
    W.p_gpu = ui_readout(r, "gpu", F.value);
    lv_obj_t *r2 = ui_row(cl, gap * 3);
    W.p_main = ui_readout(r2, "main", F.value);
    W.p_render = ui_readout(r2, "render", F.value);
    W.p_vram = ui_barrow(cl, "vram");
    lv_obj_t *nw = grow_panel(cols, "network", 1);
    lv_obj_set_flex_flow(nw, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(nw, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    W.p_ping = ui_readout(nw, "ping", F.big);
    lv_obj_t *r3 = ui_row(nw, gap * 3);
    W.p_loss = ui_readout(r3, "loss", F.value);
    W.p_srv = ui_readout(r3, "server fps", F.value);
    W.p_shard = ui_readout(nw, "shard", F.body);
    if (!g_compact) {
        lv_obj_t *r4 = ui_row(nw, gap * 3);
        W.p_region = ui_readout(r4, "region", F.body);
        W.p_up = ui_readout(r4, "connected", F.body);
        W.p_cig = ui_readout(nw, "rsi status", F.body);
    }
    W.p_off = ui_label(nw, F.body, T->caution, "Turn on Game Telemetry Debug Info in the game options to see these.");
    lv_label_set_long_mode(W.p_off, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(W.p_off, LV_PCT(100));
}

static void ms_readout(lv_obj_t *r, uint16_t f) {
    char b[16];
    float v;
    if (vmfd_get_f(f, &v)) { snprintf(b, sizeof b, "%.1f ms", v); ui_readout_set(r, b, SEV_OK); }
    else ui_readout_set(r, "--", SEV_NONE);
}

static void update_perf(void) {
    char b[32];
    float v;
    bool on = vmfd_get_f(VF_DBG_FPS, &v);
    show(W.p_off, !on);
    if (on) { snprintf(b, sizeof b, "%.0f", v); ui_readout_set(W.p_fps, b, v < 20 ? SEV_WARNING : v < 30 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.p_fps, "--", SEV_NONE);
    ms_readout(W.p_frame, VF_DBG_FRAME_MS);
    ms_readout(W.p_gpu, VF_DBG_GPU_MS);
    ms_readout(W.p_main, VF_DBG_MAIN_MS);
    ms_readout(W.p_render, VF_DBG_RENDER_MS);
    int32_t used, budget;
    if (vmfd_get_i(VF_DBG_VRAM_USED, &used) && vmfd_get_i(VF_DBG_VRAM_BUDGET, &budget) && budget > 0) {
        snprintf(b, sizeof b, "%.1f / %.1f GB", used / 1024.0, budget / 1024.0);
        float r = (float)used / (float)budget;
        ui_barrow_set(W.p_vram, r, b, r > 0.95f ? SEV_WARNING : r > 0.85f ? SEV_CAUTION : SEV_OK);
    } else ui_barrow_set(W.p_vram, 0, "--", SEV_NONE);
    if (vmfd_get_f(VF_DBG_PING_MS, &v)) { snprintf(b, sizeof b, "%.0f ms", v); ui_readout_set(W.p_ping, b, v > 200 ? SEV_WARNING : v > 120 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.p_ping, "--", SEV_NONE);
    if (vmfd_get_f(VF_DBG_LOSS_PCT, &v)) { snprintf(b, sizeof b, "%.1f%%", v); ui_readout_set(W.p_loss, b, v > 2 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.p_loss, "--", SEV_NONE);
    if (vmfd_get_f(VF_DBG_SERVER_FPS, &v)) { snprintf(b, sizeof b, "%.0f", v); ui_readout_set(W.p_srv, b, v < 10 ? SEV_CAUTION : SEV_OK); }
    else ui_readout_set(W.p_srv, "--", SEV_NONE);
    const char *sh = vmfd_get_s(VF_DBG_SHARD);
    // The shard's id from Game.log when the telemetry has no name for it.
    const char *sid = vmfd_get_s(VF_SRV_SHARD);
    if (!sh && sid) sh = sid;
    ui_readout_set(W.p_shard, sh ? sh : "--", sh ? SEV_OK : SEV_NONE);
    if (W.p_region) {
        const char *rg = vmfd_get_s(VF_SRV_REGION);
        ui_readout_set(W.p_region, rg ? rg : "--", rg ? SEV_OK : SEV_NONE);
        int64_t since, now;
        if (vmfd_get_l(VF_SRV_SINCE_MS, &since) && vmfd_get_l(VF_GAME_TIME_MS, &now) && now > since) {
            ui_fmt_duration(b, sizeof b, (float)(now - since) / 1000.0f);
            ui_readout_set(W.p_up, b, SEV_OK);
        } else ui_readout_set(W.p_up, "--", SEV_NONE);
        int cs = vmfd_i(VF_CIG_STATUS, 0);
        const char *ct = vmfd_get_s(VF_CIG_STATUS_TEXT);
        ui_readout_set(W.p_cig, cs && ct ? ct : "--", cs >= 4 ? SEV_WARNING : cs >= 2 ? SEV_CAUTION : cs == 1 ? SEV_GOOD : SEV_NONE);
    }
}

// ---- Settings ---------------------------------------------------------------------------------------

static void rebuild_settings(void *u) {
    (void)u;
    if (s_content && lv_obj_is_valid(s_content)) pages_build(PG_SET, s_content, s_rail);
}

static void theme_pick_cb(lv_event_t *e) {
    int v = (int)(intptr_t)lv_event_get_user_data(e);
    g_settings.theme = (uint8_t)v;
    ui_save_settings();
    lv_async_call(rebuild_settings, NULL);  // after this click has been handled
}

#define VMFD_THEME_MAX 48  // as many as g_settings.maker_theme has room for

// Your own theme is listed once the app has sent it (made in its Theme designer).
static bool theme_listed(int i) { return i != vmfd_user_theme_index() || vmfd_user_theme_ready(); }

static bool theme_is_generic(int i) {
    // Generic themes are not tied to a maker or a ship class.
    return i >= 0 && i < VMFD_THEME_COUNT && theme_listed(i) && !VMFD_THEMES[i].makers[0] && VMFD_THEMES[i].variant == VT_VAR_NONE;
}

static void maker_pick_cb(lv_event_t *e) {
    int v = (int)(intptr_t)lv_event_get_user_data(e);
    int t = vmfd_ui_auto_theme();
    if (t >= 0 && t < (int)sizeof g_settings.maker_theme) g_settings.maker_theme[t] = (uint8_t)v;
    ui_save_settings();
    lv_async_call(rebuild_settings, NULL);  // after this click has been handled
}

static void maker_clear_cb(lv_event_t *e) {
    (void)e;
    memset(g_settings.maker_theme, 0, sizeof g_settings.maker_theme);
    ui_save_settings();
    lv_async_call(rebuild_settings, NULL);  // after this click has been handled
}

static uint8_t s_fallback_order[VMFD_THEME_MAX];  // drop-down row -> theme

static void fallback_cb(lv_event_t *e) {
    uint32_t row = lv_dropdown_get_selected(lv_event_get_target(e));
    if (row < VMFD_THEME_MAX) g_settings.fallback = s_fallback_order[row];
    ui_save_settings();
    lv_async_call(rebuild_settings, NULL);  // after this click has been handled
}

// Screen: auto / landscape / portrait. Turning takes a restart (the screen is set up at start).
static void screen_cb(lv_event_t *e) {
    uint8_t v = (uint8_t)lv_dropdown_get_selected(lv_event_get_target(e));
    if (v == g_settings.reserved[5]) return;
    g_settings.reserved[5] = v;
    ui_save_settings();
    if (vmfd_wants_turn(&g_settings, ui_board_layout(), vmfd_board_native_portrait(), g_w == g_h) != vmfd_board_turned()) vmfd_board_restart();
}

static void place_cb(lv_event_t *e) {
    uint32_t row = lv_dropdown_get_selected(lv_event_get_target(e));
    if (row <= 5) {
        g_settings.reserved[3] = (uint8_t)row;
        ui_save_settings();
        vmfd_send_place((uint8_t)row);
    }
}

static void style_dropdown(lv_obj_t *dd) {
    lv_obj_set_style_text_font(dd, F.body, 0);
    lv_obj_set_style_text_color(dd, C(T->text), 0);
    lv_obj_set_style_bg_color(dd, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(dd, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(dd, C(T->accent), 0);
    lv_obj_set_style_border_width(dd, 1, 0);
    lv_obj_set_style_radius(dd, T->radius ? 6 : 0, 0);
    lv_obj_set_style_pad_ver(dd, g_compact ? 4 : 8, 0);
    lv_obj_t *ddl = lv_dropdown_get_list(dd);
    lv_obj_set_style_text_font(ddl, F.body, 0);
    lv_obj_set_style_text_color(ddl, C(T->text), 0);
    lv_obj_set_style_bg_color(ddl, C(T->panel), 0);
    lv_obj_set_style_bg_opa(ddl, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(ddl, C(T->accent), 0);
    lv_obj_set_style_bg_color(ddl, C(T->accent), LV_PART_SELECTED | LV_STATE_CHECKED);
    lv_obj_set_style_text_color(ddl, C(T->bg), LV_PART_SELECTED | LV_STATE_CHECKED);
    lv_obj_set_style_bg_color(ddl, C(T->panel2), LV_PART_SELECTED | LV_STATE_PRESSED);
    lv_obj_set_style_max_height(ddl, g_h * 2 / 3, 0);
}

static void toggle_cb(lv_event_t *e) {
    uint8_t *flag = lv_event_get_user_data(e);
    lv_obj_t *sw = lv_event_get_current_target(e);
    *flag = lv_obj_has_state(sw, LV_STATE_CHECKED) ? 1 : 0;
    ui_save_settings();
}

static void mirror_rebuild(void *u) {
    (void)u;
    ui_rebuild();
}

static void mirror_cb(lv_event_t *e) {
    lv_obj_t *dd = lv_event_get_current_target(e);
    g_settings.reserved[1] = (uint8_t)lv_dropdown_get_selected(dd);   // 0 left, 1 right, 2 centre
    ui_save_settings();
    lv_async_call(mirror_rebuild, NULL);  // after this click has been handled
}

static void volume_cb(lv_event_t *e) {
    lv_obj_t *sl = lv_event_get_current_target(e);
    g_settings.volume = (uint8_t)lv_slider_get_value(sl);
    vmfd_audio_set_volume(g_settings.volume);
    if (lv_event_get_code(e) == LV_EVENT_RELEASED) {
        ui_save_settings();
        vmfd_audio_play(VMFD_SND_CLICK);
    }
}
static void aux_cb(lv_event_t *e) {
    g_settings.aux_pin = (uint8_t)((g_settings.aux_pin + 1) % 3);
    ui_save_settings();
    if (g_settings.aux_pin == 2) vmfd_audio_haptic_pulse(200);
    lv_async_call(rebuild_settings, NULL);
    (void)e;
}
static void bright_cb(lv_event_t *e) {
    lv_obj_t *sl = lv_event_get_current_target(e);
    g_settings.brightness = (uint8_t)lv_slider_get_value(sl);
    vmfd_board_set_brightness(g_settings.brightness);
    if (lv_event_get_code(e) == LV_EVENT_RELEASED) ui_save_settings();
}

static lv_obj_t *theme_btn(lv_obj_t *parent, int value, const char *name, const vmfd_theme_t *preview, int w, int h, bool selected) {
    lv_obj_t *b = lv_button_create(parent);
    lv_obj_set_size(b, w, h);
    lv_obj_set_style_shadow_width(b, 0, 0);
    lv_obj_set_style_radius(b, preview->radius > 8 ? 8 : preview->radius, 0);
    lv_obj_set_style_bg_color(b, C(preview->panel2), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    lv_obj_set_style_border_width(b, selected ? 3 : 1, 0);
    lv_obj_set_style_border_color(b, C(selected ? T->accent : preview->line), 0);
    lv_obj_set_style_pad_all(b, 2, 0);
    lv_obj_t *l = ui_label(b, F.small, preview->text, name);
    lv_label_set_long_mode(l, LV_LABEL_LONG_DOT);
    lv_obj_set_width(l, LV_PCT(100));
    lv_obj_set_height(l, lv_font_get_line_height(F.small));
    lv_obj_set_style_text_align(l, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_center(l);
    lv_obj_t *sw = ui_box(b);
    lv_obj_set_size(sw, LV_PCT(60), 4);
    lv_obj_align(sw, LV_ALIGN_BOTTOM_MID, 0, 0);
    lv_obj_set_style_bg_color(sw, C(preview->accent), 0);
    lv_obj_set_style_bg_opa(sw, LV_OPA_COVER, 0);
    lv_obj_add_event_cb(b, theme_pick_cb, LV_EVENT_CLICKED, (void *)(intptr_t)value);
    return b;
}

static void show_obj(lv_obj_t *o, bool on) {
    if (!o) return;
    if (on) lv_obj_remove_flag(o, LV_OBJ_FLAG_HIDDEN);
    else lv_obj_add_flag(o, LV_OBJ_FLAG_HIDDEN);
}

// ---- Updates (in Settings) -----------------------------------------------------------------------------

// "0.2.10" > "0.2.9"; a pre-release ("0.3.0-beta") sorts before its release.
static bool ver_newer(const char *a, const char *b) {
    if (!a || !*a) return false;
    if (!b || !*b) return true;
    int x[4] = {0, 0, 0, 1}, y[4] = {0, 0, 0, 1};
    const char *v[2] = {a, b};
    int *o[2] = {x, y};
    for (int k = 0; k < 2; k++) {
        const char *q = v[k];
        if (*q == 'v' || *q == 'V') q++;
        for (int i = 0; i < 3 && *q; i++) {
            o[k][i] = atoi(q);
            while (*q && *q != '.' && *q != '-') q++;
            if (*q == '.') q++;
            else break;
        }
        if (strchr(v[k], '-')) o[k][3] = 0;
    }
    for (int i = 0; i < 4; i++)
        if (x[i] != y[i]) return x[i] > y[i];
    return false;
}

__attribute__((weak)) bool vmfd_board_updates_itself(void) { return false; }
__attribute__((weak)) int vmfd_board_update_self_status(char *msg, size_t n, int *pct) { if (n) msg[0] = 0; *pct = 0; return 0; }
__attribute__((weak)) bool vmfd_board_wifi_supported(void) { return false; }
__attribute__((weak)) const char *vmfd_board_wifi_ssid(void) { return ""; }
__attribute__((weak)) void vmfd_board_wifi_save(const char *ssid, const char *pass) { (void)ssid; (void)pass; }
__attribute__((weak)) void vmfd_board_wifi_scan(void) {}
__attribute__((weak)) int vmfd_board_wifi_scan_result(char (*names)[33], int max) { (void)names; (void)max; return 0; }
__attribute__((weak)) void vmfd_board_wifi_update(int op) { (void)op; }
__attribute__((weak)) int vmfd_board_wifi_status(char *msg, size_t n, int *pct, char *latest, size_t ln) {
    if (n) msg[0] = 0;
    if (ln) latest[0] = 0;
    *pct = 0;
    return 0;
}

static bool wifi_on(void) {
    const char *s = vmfd_board_wifi_ssid();
    return vmfd_board_wifi_supported() && s && *s;
}
__attribute__((weak)) void vmfd_board_update_self(void) {}

static bool board_in_release(void) {
    if (vmfd_board_updates_itself()) return true;
    const char *boards = vmfd_get_s(VF_UPD_BOARDS);
    const char *me = vmfd_board_id();
    if (!boards || !me || !*me) return false;
    size_t n = strlen(me);
    for (const char *p = boards; (p = strstr(p, me)) != NULL; p += n)
        if ((p == boards || p[-1] == ',') && (p[n] == 0 || p[n] == ',')) return true;
    return false;
}

static struct {
    lv_obj_t *ver, *msg, *bar, *b_bridge, *b_panel, *l_bridge, *l_panel, *wifi;
    int armed;          // 2 bridge, 3 panel: the next tap confirms
    uint32_t armed_ms;
} U;

static void upd_overlay(void) {
    lv_obj_t *o = lv_obj_create(lv_layer_top());
    lv_obj_remove_style_all(o);
    lv_obj_set_size(o, LV_PCT(100), LV_PCT(100));
    lv_obj_set_style_bg_color(o, C(T->bg), 0);
    lv_obj_set_style_bg_opa(o, LV_OPA_COVER, 0);
    lv_obj_add_flag(o, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_t *l = ui_label(o, F.value, T->text, "Updating firmware");
    lv_obj_align(l, LV_ALIGN_CENTER, 0, -16);
    lv_obj_t *m = ui_label(o, F.body, T->dim, "Keep the USB cable plugged in.\nThe panel restarts when it's done.");
    lv_obj_set_style_text_align(m, LV_TEXT_ALIGN_CENTER, 0);
    lv_obj_align(m, LV_ALIGN_CENTER, 0, 24);
}

static void upd_cb(lv_event_t *e) {
    int op = (int)(intptr_t)lv_event_get_user_data(e);
    uint32_t now = lv_tick_get();
    if (op == 1) {
        if (wifi_on()) vmfd_board_wifi_update(1);
        if (vmfd_link() != VMFD_LINK_NO_BRIDGE) vmfd_send_update(1);
        ui_toast(wifi_on() ? "Checking over Wi-Fi" : "Checking for updates", SEV_NONE);
        return;
    }
    // The app asks Android, which asks you: no need to tap twice.
    if (op == 3 && vmfd_board_updates_itself()) { vmfd_board_update_self(); return; }
    if (U.armed != op || now - U.armed_ms > 5000) {
        U.armed = op;
        U.armed_ms = now;
        ui_toast("Tap again to confirm", SEV_CAUTION);
        return;
    }
    U.armed = 0;
    if (op == 2) {
        vmfd_send_update(2);
        ui_toast("Updating the bridge", SEV_NONE);
    } else if (wifi_on()) {
        vmfd_board_wifi_update(2);
        ui_toast("Downloading over Wi-Fi", SEV_NONE);
    } else {
        upd_overlay();
        vmfd_send_update(3);
    }
}

// ---- Wi-Fi setup (for updates straight from GitHub) ---------------------------------------------

static struct {
    lv_obj_t *root, *list, *ta, *kb, *title, *pick;
    lv_timer_t *poll;
    char ssid[33];
    char names[16][33];
    int stage;   // 0 choosing a network, 1 typing the name, 2 typing the password
} WF;

// Changes to the screen run after the touch that asked for them (LVGL mustn't delete a widget
// inside its own event).
static void wifi_close_now(void *u) {
    (void)u;
    if (WF.root) lv_obj_delete(WF.root);  // its delete handler tidies the rest
}
static void wifi_close(void) { lv_async_call(wifi_close_now, NULL); }

// The screen can also be deleted by a theme rebuild (a new ship while it's open): forget it then.
static void wifi_deleted_cb(lv_event_t *e) {
    if (lv_event_get_target(e) != WF.root) return;
    if (WF.poll) lv_timer_delete(WF.poll);
    memset(&WF, 0, sizeof WF);
}
static void wifi_close_cb(lv_event_t *e) { (void)e; wifi_close(); }

static void wifi_show_list(void);
static void wifi_ask(int stage);

static void wifi_ask_now(void *u) {
    if (WF.root) wifi_ask((int)(intptr_t)u);
}
static void wifi_list_now(void *u) {
    (void)u;
    if (WF.root) wifi_show_list();
}

static void wifi_pick_cb(lv_event_t *e) {
    int i = (int)(intptr_t)lv_event_get_user_data(e);
    if (i < 0) { WF.ssid[0] = 0; lv_async_call(wifi_ask_now, (void *)(intptr_t)1); return; }   // "Other network"
    snprintf(WF.ssid, sizeof WF.ssid, "%s", WF.names[i]);
    lv_async_call(wifi_ask_now, (void *)(intptr_t)2);
}

static void wifi_poll_cb(lv_timer_t *t) {
    (void)t;
    if (!WF.list || WF.stage != 0) return;
    int n = vmfd_board_wifi_scan_result(WF.names, 16);
    if (n < 0) return;
    lv_timer_pause(WF.poll);
    lv_obj_clean(WF.list);
    if (n == 0) ui_label(WF.list, F.small, T->dim, "No networks found. Scan again, or type the name.");
    for (int i = 0; i < n; i++) {
        lv_obj_t *b = ui_nav_btn(WF.list, WF.names[i], wifi_pick_cb, (void *)(intptr_t)i, !strcmp(WF.names[i], vmfd_board_wifi_ssid()));
        lv_obj_set_height(b, g_compact ? 28 : 36);
    }
    lv_obj_t *o = ui_nav_btn(WF.list, "Other network...", wifi_pick_cb, (void *)(intptr_t)-1, false);
    lv_obj_set_height(o, g_compact ? 28 : 36);
}

static void wifi_scan_cb(lv_event_t *e) {
    (void)e;
    if (!WF.list) return;
    lv_obj_clean(WF.list);
    ui_label(WF.list, F.small, T->dim, "Scanning...");
    vmfd_board_wifi_scan();
    lv_timer_resume(WF.poll);
}

static void wifi_forget_cb(lv_event_t *e) {
    (void)e;
    vmfd_board_wifi_save("", "");
    ui_toast("Wi-Fi forgotten: updates come through the PC", SEV_NONE);
    wifi_close();
}

static void wifi_kb_cb(lv_event_t *e) {
    lv_event_code_t c = lv_event_get_code(e);
    if (c == LV_EVENT_CANCEL) { lv_async_call(wifi_list_now, NULL); return; }
    if (c != LV_EVENT_READY) return;
    const char *v = lv_textarea_get_text(WF.ta);
    if (WF.stage == 1) {
        if (!*v) return;
        snprintf(WF.ssid, sizeof WF.ssid, "%s", v);
        lv_async_call(wifi_ask_now, (void *)(intptr_t)2);
        return;
    }
    vmfd_board_wifi_save(WF.ssid, v);
    char m[80];
    snprintf(m, sizeof m, "Updates will use %s", WF.ssid);
    ui_toast(m, SEV_GOOD);
    wifi_close();
}

static void wifi_ask(int stage) {
    WF.stage = stage;
    lv_obj_clean(WF.list);
    lv_obj_add_flag(WF.list, LV_OBJ_FLAG_HIDDEN);
    char t[80];
    if (stage == 1) snprintf(t, sizeof t, "%s", ui_up("Network name"));
    else snprintf(t, sizeof t, "%s %s", ui_up("Password for"), WF.ssid);
    ui_set_text(WF.title, t);
    WF.ta = lv_textarea_create(WF.root);
    lv_textarea_set_one_line(WF.ta, true);
    lv_textarea_set_password_mode(WF.ta, stage == 2);
    lv_textarea_set_max_length(WF.ta, stage == 1 ? 32 : 63);
    lv_obj_set_width(WF.ta, LV_PCT(100));
    lv_obj_set_style_bg_color(WF.ta, C(T->panel2), 0);
    lv_obj_set_style_text_color(WF.ta, C(T->text), 0);
    lv_obj_set_style_border_color(WF.ta, C(T->accent), 0);
    lv_obj_set_style_text_font(WF.ta, &lv_font_montserrat_16, 0);
    WF.kb = lv_keyboard_create(WF.root);
    lv_obj_set_size(WF.kb, LV_PCT(100), g_compact ? 150 : 230);
    lv_obj_set_style_bg_color(WF.kb, C(T->panel), 0);
    lv_obj_set_style_bg_color(WF.kb, C(T->panel2), LV_PART_ITEMS);
    lv_obj_set_style_text_color(WF.kb, C(T->text), LV_PART_ITEMS);
    lv_obj_set_style_border_color(WF.kb, C(T->line), LV_PART_ITEMS);
    lv_keyboard_set_textarea(WF.kb, WF.ta);
    lv_obj_add_event_cb(WF.kb, wifi_kb_cb, LV_EVENT_ALL, NULL);
}

static void wifi_show_list(void) {
    if (WF.ta) { lv_obj_delete(WF.ta); WF.ta = NULL; }
    if (WF.kb) { lv_obj_delete(WF.kb); WF.kb = NULL; }
    WF.stage = 0;
    ui_set_text(WF.title, ui_up("Wi-Fi for updates"));
    lv_obj_remove_flag(WF.list, LV_OBJ_FLAG_HIDDEN);
    wifi_scan_cb(NULL);
}

static void wifi_open_cb(lv_event_t *e) {
    (void)e;
    if (WF.root) return;
    WF.root = lv_obj_create(lv_layer_top());
    lv_obj_remove_style_all(WF.root);
    lv_obj_set_size(WF.root, LV_PCT(100), LV_PCT(100));
    lv_obj_set_style_bg_color(WF.root, C(T->bg), 0);
    lv_obj_set_style_bg_opa(WF.root, LV_OPA_COVER, 0);
    lv_obj_set_style_pad_all(WF.root, g_compact ? 6 : 12, 0);
    lv_obj_set_style_pad_row(WF.root, 6, 0);
    lv_obj_set_flex_flow(WF.root, LV_FLEX_FLOW_COLUMN);
    lv_obj_add_flag(WF.root, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(WF.root, wifi_deleted_cb, LV_EVENT_DELETE, NULL);
    lv_obj_t *head = ui_row(WF.root, 6);
    lv_obj_set_width(head, LV_PCT(100));
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    WF.title = ui_label(head, F.body, T->text, ui_up("Wi-Fi for updates"));
    lv_obj_set_flex_grow(WF.title, 1);
    lv_label_set_long_mode(WF.title, LV_LABEL_LONG_DOT);
    lv_obj_t *btns = ui_row(head, 6);
    lv_obj_set_width(btns, LV_SIZE_CONTENT);
    lv_obj_t *b;
    b = ui_nav_btn(btns, "Scan", wifi_scan_cb, NULL, false); lv_obj_set_size(b, g_compact ? 60 : 90, g_compact ? 26 : 34);
    if (*vmfd_board_wifi_ssid()) { b = ui_nav_btn(btns, "Forget", wifi_forget_cb, NULL, false); lv_obj_set_size(b, g_compact ? 66 : 96, g_compact ? 26 : 34); }
    b = ui_nav_btn(btns, "Close", wifi_close_cb, NULL, false); lv_obj_set_size(b, g_compact ? 60 : 90, g_compact ? 26 : 34);
    lv_obj_t *note = ui_label(WF.root, F.small, T->dim, "The panel joins this network only to check for and download updates from GitHub.");
    lv_obj_set_width(note, LV_PCT(100));
    lv_label_set_long_mode(note, LV_LABEL_LONG_WRAP);
    WF.list = ui_col(WF.root, 4);
    lv_obj_set_width(WF.list, LV_PCT(100));
    lv_obj_set_flex_grow(WF.list, 1);
    lv_obj_add_flag(WF.list, LV_OBJ_FLAG_SCROLLABLE);
    WF.poll = lv_timer_create(wifi_poll_cb, 300, NULL);
    wifi_scan_cb(NULL);
}

// Simulator: the Wi-Fi setup screen, on its network list (0) or the password keyboard (2).
void vmfd_ui_test_wifi_setup(int stage) {
    wifi_open_cb(NULL);
    if (stage == 2) {
        vmfd_board_wifi_scan_result(WF.names, 16);
        snprintf(WF.ssid, sizeof WF.ssid, "%s", WF.names[0]);
        wifi_ask(2);
    }
}

static void updates_build(lv_obj_t *parent) {
    memset(&U, 0, sizeof U);
    lv_obj_t *h = ui_label(parent, F.body, T->text, ui_up("Updates"));
    lv_obj_set_width(h, LV_PCT(100));
    lv_obj_set_style_pad_top(h, 6, 0);
    U.ver = ui_label(parent, F.small, T->dim, "");
    lv_obj_set_width(U.ver, LV_PCT(100));
    U.msg = ui_label(parent, F.small, T->dim, "");
    lv_obj_set_width(U.msg, LV_PCT(100));
    lv_label_set_long_mode(U.msg, LV_LABEL_LONG_WRAP);
    U.bar = lv_bar_create(parent);
    lv_obj_set_size(U.bar, LV_PCT(100), 6);
    lv_bar_set_range(U.bar, 0, 100);
    lv_obj_set_style_bg_color(U.bar, C(T->panel2), 0);
    lv_obj_set_style_bg_color(U.bar, C(T->accent), LV_PART_INDICATOR);
    lv_obj_t *row = ui_row(parent, 6);
    lv_obj_set_flex_flow(row, vmfd_board_updates_itself() ? LV_FLEX_FLOW_COLUMN : LV_FLEX_FLOW_ROW_WRAP);
    if (vmfd_board_updates_itself()) lv_obj_set_flex_align(row, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_set_style_pad_row(row, 6, 0);
    ui_nav_btn(row, "Check for updates", upd_cb, (void *)(intptr_t)1, false);
    // An app that updates itself (Android): always here, so there's always a way to.
    if (vmfd_board_updates_itself()) {
        U.b_panel = ui_nav_btn(row, "Update app", upd_cb, (void *)(intptr_t)3, false);
        U.l_panel = lv_obj_get_child(U.b_panel, 0);
    }
    U.b_bridge = ui_nav_btn(row, "Update bridge", upd_cb, (void *)(intptr_t)2, false);
    U.l_bridge = lv_obj_get_child(U.b_bridge, 0);
    if (!U.b_panel) {
        U.b_panel = ui_nav_btn(row, "Update this panel", upd_cb, (void *)(intptr_t)3, false);
        U.l_panel = lv_obj_get_child(U.b_panel, 0);
    }
    if (vmfd_board_wifi_supported()) {
        lv_obj_t *wr = ui_row(parent, 6);
        lv_obj_set_width(wr, LV_PCT(100));
        lv_obj_set_flex_align(wr, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        U.wifi = ui_label(wr, F.small, T->dim, "");
        lv_obj_set_flex_grow(U.wifi, 1);
        lv_label_set_long_mode(U.wifi, LV_LABEL_LONG_WRAP);
        lv_obj_t *wb = ui_nav_btn(wr, "Set up Wi-Fi", wifi_open_cb, NULL, false);
        lv_obj_set_size(wb, g_compact ? 110 : 160, g_compact ? 28 : 36);
    }
}

static void settings_update(void) {
    if (!U.ver || !lv_obj_is_valid(U.ver)) return;
    const char *latest = vmfd_get_s(VF_UPD_LATEST);
    const char *bridge = vmfd_get_s(VF_UPD_BRIDGE);
    int st = vmfd_i(VF_UPD_STATE, 0);
    bool linked = vmfd_link() != VMFD_LINK_NO_BRIDGE;
    char b[160];
    snprintf(b, sizeof b, "Panel %s  |  Bridge %s  |  Newest %s", VMFD_FW_VERSION, bridge && *bridge ? bridge : "?",
             latest && *latest ? latest : "?");
    ui_set_text(U.ver, b);
    const char *msg = vmfd_get_s(VF_UPD_MSG);
    if (!linked) msg = wifi_on() ? "Check for updates to look over Wi-Fi." : "Connect the bridge to check for updates.";
    else if (!msg || !*msg) msg = st == 0 ? "Not checked yet." : "";
    ui_set_text(U.msg, msg);
    ui_set_color(U.msg, st == 6 ? T->caution : st == 3 ? T->ok : T->dim);
    bool busy = st == 4 || st == 5;
    show_obj(U.bar, busy);
    if (busy) lv_bar_set_value(U.bar, (int)vmfd_f(VF_UPD_PCT, 0), LV_ANIM_OFF);
    bool panel_new = linked && !busy && ver_newer(latest, VMFD_FW_VERSION) && board_in_release();
    if (wifi_on()) {
        // Wi-Fi set up: the panel checks and downloads by itself.
        char wm[96], wl[24];
        int pct = 0;
        int ws = vmfd_board_wifi_status(wm, sizeof wm, &pct, wl, sizeof wl);
        bool wbusy = ws == 1 || ws == 4 || ws == 5;
        if (*wm) {
            ui_set_text(U.msg, wm);
            ui_set_color(U.msg, ws == 6 ? T->caution : ws == 3 ? T->ok : T->dim);
        }
        show_obj(U.bar, ws == 4);
        if (ws == 4) lv_bar_set_value(U.bar, pct, LV_ANIM_OFF);
        if (*wl) latest = wl;
        panel_new = !wbusy && ws == 3;
        busy = busy || wbusy;
    }
    if (U.wifi) {
        char w[80];
        snprintf(w, sizeof w, "Wi-Fi: %s", wifi_on() ? vmfd_board_wifi_ssid() : "not set up (updates come through the PC)");
        ui_set_text(U.wifi, w);
    }
    if (vmfd_board_updates_itself()) {
        char am[240] = "";
        int pct = 0, as = vmfd_board_update_self_status(am, sizeof am, &pct);
        if (as) {
            ui_set_text(U.msg, am);
            ui_set_color(U.msg, as == 6 ? T->caution : as == 3 ? T->ok : T->text);
        }
        show_obj(U.bar, busy || as == 4);
        if (as == 4) lv_bar_set_value(U.bar, pct, LV_ANIM_OFF);
        panel_new = true;
    }
    bool bridge_new = linked && !busy && ver_newer(latest, bridge);
    show_obj(U.b_bridge, bridge_new);
    show_obj(U.b_panel, panel_new);
    if (U.armed && lv_tick_get() - U.armed_ms > 5000) U.armed = 0;
    snprintf(b, sizeof b, U.armed == 2 ? "Tap again: bridge %s" : "Update bridge to %s", latest ? latest : "");
    if (U.l_bridge) ui_set_text(U.l_bridge, b);
    snprintf(b, sizeof b, U.armed == 3 ? "Tap again: panel %s" : "Update this panel to %s", latest ? latest : "");
    if (vmfd_board_updates_itself()) snprintf(b, sizeof b, ver_newer(latest, VMFD_FW_VERSION) ? "Update app to %s" : "Update app", latest ? latest : "");
    if (U.l_panel) ui_set_text(U.l_panel, b);
}

// While this panel's update downloads (over Wi-Fi, or the bridge fetching its image), a card over
// whatever page is showing: what it's getting, a big progress bar and the percentage.
static struct { lv_obj_t *veil, *title, *bar, *pct, *msg; } UC;

static void upd_card_build(void) {
    UC.veil = lv_obj_create(lv_layer_top());
    lv_obj_remove_style_all(UC.veil);
    lv_obj_set_size(UC.veil, LV_PCT(100), LV_PCT(100));
    lv_obj_set_style_bg_color(UC.veil, lv_color_hex(0x000000), 0);
    lv_obj_set_style_bg_opa(UC.veil, LV_OPA_70, 0);
    lv_obj_add_flag(UC.veil, LV_OBJ_FLAG_CLICKABLE);  // nothing underneath is pressed meanwhile
    lv_obj_t *card = lv_obj_create(UC.veil);
    lv_obj_remove_style_all(card);
    int w = lv_display_get_horizontal_resolution(NULL), h = lv_display_get_vertical_resolution(NULL);
    lv_obj_set_size(card, w * 8 / 10, LV_SIZE_CONTENT);
    lv_obj_center(card);
    lv_obj_set_style_bg_color(card, C(T->panel), 0);
    lv_obj_set_style_bg_opa(card, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(card, C(T->accent), 0);
    lv_obj_set_style_border_width(card, 2, 0);
    lv_obj_set_style_radius(card, T->radius ? 10 : 0, 0);
    int pad = h < 340 ? 10 : 18;
    lv_obj_set_style_pad_all(card, pad, 0);
    lv_obj_set_style_pad_row(card, pad / 2 + 2, 0);
    lv_obj_set_flex_flow(card, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(card, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    UC.title = ui_label(card, F.value, T->accent, "");
    UC.pct = ui_label(card, F.big, T->text, "");
    UC.bar = lv_bar_create(card);
    lv_obj_set_size(UC.bar, LV_PCT(100), h < 340 ? 16 : 26);
    lv_bar_set_range(UC.bar, 0, 100);
    lv_obj_set_style_bg_color(UC.bar, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(UC.bar, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(UC.bar, C(T->accent), LV_PART_INDICATOR);
    lv_obj_set_style_radius(UC.bar, T->radius ? 6 : 0, 0);
    lv_obj_set_style_radius(UC.bar, T->radius ? 6 : 0, LV_PART_INDICATOR);
    UC.msg = ui_label(card, F.small, T->dim, "");
    lv_label_set_long_mode(UC.msg, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(UC.msg, LV_PCT(100));
    lv_obj_set_style_text_align(UC.msg, LV_TEXT_ALIGN_CENTER, 0);
}

static void upd_card_tick(void) {
    char wm[96], wl[24], title[64] = "", msg[96] = "";
    int pct = 0;
    bool show = false;
    if (wifi_on()) {
        int ws = vmfd_board_wifi_status(wm, sizeof wm, &pct, wl, sizeof wl);
        if (ws == 4 || ws == 5) {
            show = true;
            snprintf(title, sizeof title, ws == 5 ? "Installing %s" : "Downloading %s", *wl ? wl : "update");
            if (ws == 5) pct = 100;
            snprintf(msg, sizeof msg, "%s", ws == 5 ? "Restarting in a moment." : "Over Wi-Fi. Keep the panel powered.");
        }
    }
    if (!show && vmfd_i(VF_UPD_STATE, 0) == 4) {
        // The bridge fetching this panel's image, before it flashes it over USB.
        const char *m = vmfd_get_s(VF_UPD_MSG);
        char mine[48], old_name[48];   // a StarPanel bridge (before the rename) names it StarPanel-<board>.bin
        snprintf(mine, sizeof mine, "StarScreen-%s.bin", vmfd_board_id());
        snprintf(old_name, sizeof old_name, "StarPanel-%s.bin", vmfd_board_id());
        const char *newest = vmfd_get_s(VF_UPD_LATEST);
        // A panel already on the newest release isn't the one being updated (an older bridge left
        // its download state behind after flashing it).
        bool have_it = newest && !strcmp(newest, VMFD_FW_VERSION);
        if (m && (strstr(m, mine) || strstr(m, old_name)) && !have_it) {
            show = true;
            const char *latest = vmfd_get_s(VF_UPD_LATEST);
            snprintf(title, sizeof title, "Downloading %s", latest && *latest ? latest : "update");
            pct = (int)vmfd_f(VF_UPD_PCT, 0);
            snprintf(msg, sizeof msg, "Through the PC. The screen goes dark while it's flashed: don't unplug it.");
        }
    }
    if (UC.veil && !lv_obj_is_valid(UC.veil)) UC.veil = NULL;  // a theme change cleared the top layer
    if (!show) {
        if (UC.veil) { lv_obj_delete(UC.veil); UC.veil = NULL; }
        return;
    }
    if (!UC.veil) upd_card_build();
    if (pct < 0) pct = 0;
    if (pct > 100) pct = 100;
    char p[8];
    snprintf(p, sizeof p, "%d%%", pct);
    ui_set_text(UC.title, ui_up(title));
    ui_set_text(UC.pct, p);
    ui_set_text(UC.msg, msg);
    lv_bar_set_value(UC.bar, pct, LV_ANIM_OFF);
}

// Once per boot: say so when there's a newer release (from any page).
void ui_updates_tick(void) {
    upd_card_tick();
    static bool told;
    if (told || vmfd_i(VF_UPD_STATE, 0) != 3) return;
    const char *latest = vmfd_get_s(VF_UPD_LATEST);
    const char *bridge = vmfd_get_s(VF_UPD_BRIDGE);
    if (ver_newer(latest, VMFD_FW_VERSION) || ver_newer(latest, bridge)) {
        char b[64];
        snprintf(b, sizeof b, "Update %s available: Settings", latest);
        ui_toast(b, SEV_NONE);
    }
    told = true;
}

void settings_build(lv_obj_t *content) {
    s_content = content;
    lv_obj_t *p = ui_panel(content, "theme");
    lv_obj_t *pp = lv_obj_get_parent(p);
    lv_obj_set_size(pp, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(p, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(p, 4, 0);
    lv_obj_set_style_pad_column(p, 4, 0);
    // Which firmware this panel runs, first thing on the page.
    {
        char v[64];
        snprintf(v, sizeof v, "StarScreen %s  |  %s", VMFD_FW_VERSION, vmfd_board_id());
        lv_obj_t *ver = ui_label(p, F.body, T->accent, v);
        lv_obj_set_width(ver, LV_PCT(100));
    }
    lv_obj_add_flag(p, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_update_layout(pp);
    int cw = lv_obj_get_content_width(p);
    int per = g_compact ? 3 : 4;
    int bw = (cw - (per - 1) * 4) / per, bh = g_compact ? 28 : 36;
    char autoname[48];
    snprintf(autoname, sizeof autoname, "AUTO (by maker)");
    lv_obj_t *gh = ui_label(p, F.body, T->text, ui_up("In a ship:"));
    lv_obj_set_width(gh, LV_PCT(100));
    theme_btn(p, 0, autoname, T, bw, bh, g_settings.theme == 0);
    for (int i = 0; i < VMFD_THEME_COUNT; i++)
        if (theme_listed(i)) theme_btn(p, i + 1, vmfd_theme_at(i)->name, vmfd_theme_at(i), bw, bh, g_settings.theme == i + 1);

    // Per maker: the current ship's maker can use one of the generic themes instead of its own.
    // (A theme picked above for every ship takes priority over this.)
    lv_obj_t *mk = ui_row(p, 4);
    lv_obj_set_flex_flow(mk, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(mk, 4, 0);
    lv_obj_set_style_pad_top(mk, 8, 0);
    int at = vmfd_ui_auto_theme();
    char hd[80];
    if (at >= 0) snprintf(hd, sizeof hd, "%s ships use:", VMFD_THEMES[at].name);
    else snprintf(hd, sizeof hd, "Board a ship to choose a theme for its maker.");
    lv_obj_t *hl = ui_label(mk, F.body, T->text, ui_up(hd));
    lv_obj_set_width(hl, LV_PCT(100));
    if (at >= 0 && at < (int)sizeof g_settings.maker_theme) {
        int cur = g_settings.maker_theme[at];
        lv_obj_t *own = theme_btn(mk, 0, "Own theme", &VMFD_THEMES[at], bw, bh, cur == 0);
        lv_obj_remove_event_cb(own, theme_pick_cb);
        lv_obj_add_event_cb(own, maker_pick_cb, LV_EVENT_CLICKED, (void *)(intptr_t)0);
        for (int i = 0; i < VMFD_THEME_COUNT; i++) {
            if (!theme_is_generic(i)) continue;
            lv_obj_t *b = theme_btn(mk, i + 1, vmfd_theme_at(i)->name, vmfd_theme_at(i), bw, bh, cur == i + 1);
            lv_obj_remove_event_cb(b, theme_pick_cb);
            lv_obj_add_event_cb(b, maker_pick_cb, LV_EVENT_CLICKED, (void *)(intptr_t)(i + 1));
        }
    }
    // The makers that already have an override, and a way to clear them all.
    char list[160] = "";
    for (int i = 0; i < VMFD_THEME_COUNT && i < (int)sizeof g_settings.maker_theme; i++) {
        int o = g_settings.maker_theme[i];
        if (o <= 0 || o > VMFD_THEME_COUNT) continue;
        char one[48];
        snprintf(one, sizeof one, "%s%s > %s", list[0] ? ", " : "", VMFD_THEMES[i].name, vmfd_theme_at(o - 1)->name);
        strncat(list, one, sizeof list - strlen(list) - 1);
    }
    if (list[0]) {
        lv_obj_t *ll = ui_label(mk, F.small, T->dim, list);
        lv_obj_set_width(ll, LV_PCT(100));
        lv_obj_t *cb = ui_nav_btn(mk, "Clear maker overrides", maker_clear_cb, NULL, false);
        (void)cb;
    }
    if (g_settings.theme > 0) {
        lv_obj_t *nt = ui_label(mk, F.small, T->caution, "A theme is picked for every ship above; pick AUTO to use each maker's own.");
        lv_obj_set_width(nt, LV_PCT(100));
    }

    lv_obj_t *opts = ui_row(p, 8);
    lv_obj_set_flex_flow(opts, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(opts, 6, 0);
    lv_obj_set_style_pad_top(opts, 6, 0);
    // On foot and unknown ships: a drop-down of every theme, the general ones first.
    lv_obj_t *fr = ui_row(opts, 8);
    lv_obj_set_width(fr, LV_PCT(100));
    lv_obj_set_flex_align(fr, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(fr, F.body, T->text, ui_up("On foot and unknown ships:"));
    // On the heap while it's built (the drop-down keeps its own copy): RAM is tight on the CYDs.
    const size_t opts_cap = VMFD_THEME_MAX * 24;
    char *opts_txt = lv_malloc(opts_cap);
    if (!opts_txt) return;
    int n = 0, sel = 0;
    opts_txt[0] = 0;
    for (int pass = 0; pass < 2; pass++)
        for (int i = 0; i < VMFD_THEME_COUNT && n < VMFD_THEME_MAX; i++) {
            if (!theme_listed(i) || theme_is_generic(i) != (pass == 0)) continue;
            if (i == g_settings.fallback % VMFD_THEME_COUNT) sel = n;
            s_fallback_order[n++] = (uint8_t)i;
            if (opts_txt[0]) strncat(opts_txt, "\n", opts_cap - strlen(opts_txt) - 1);
            strncat(opts_txt, vmfd_theme_at(i)->name, opts_cap - strlen(opts_txt) - 1);
        }
    lv_obj_t *dd = lv_dropdown_create(fr);
    lv_dropdown_set_options(dd, opts_txt);
    lv_free(opts_txt);
    lv_dropdown_set_selected(dd, (uint32_t)sel);
    lv_obj_set_flex_grow(dd, 1);
    lv_obj_set_style_text_font(dd, F.body, 0);
    lv_obj_set_style_text_color(dd, C(T->text), 0);
    lv_obj_set_style_bg_color(dd, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(dd, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(dd, C(T->accent), 0);
    lv_obj_set_style_border_width(dd, 1, 0);
    lv_obj_set_style_radius(dd, T->radius ? 6 : 0, 0);
    lv_obj_set_style_pad_ver(dd, g_compact ? 4 : 8, 0);
    lv_obj_t *ddl = lv_dropdown_get_list(dd);
    lv_obj_set_style_text_font(ddl, F.body, 0);
    lv_obj_set_style_text_color(ddl, C(T->text), 0);
    lv_obj_set_style_bg_color(ddl, C(T->panel), 0);
    lv_obj_set_style_bg_opa(ddl, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(ddl, C(T->accent), 0);
    lv_obj_set_style_bg_color(ddl, C(T->accent), LV_PART_SELECTED | LV_STATE_CHECKED);
    lv_obj_set_style_text_color(ddl, C(T->bg), LV_PART_SELECTED | LV_STATE_CHECKED);
    lv_obj_set_style_bg_color(ddl, C(T->panel2), LV_PART_SELECTED | LV_STATE_PRESSED);
    lv_obj_set_style_max_height(ddl, g_h * 2 / 3, 0);
    lv_obj_add_event_cb(dd, fallback_cb, LV_EVENT_VALUE_CHANGED, NULL);
    struct { const char *name; uint8_t *flag; } toggles[4] = {{"Night red with night vision", &g_settings.night_auto}, {"Follow the situation", &g_settings.auto_page},
                                                              {"Screen effects (power-up, page changes, damage)", &g_settings.effects},
                                                              {"Quantum tunnel and arrival cards", &g_settings.reserved[2]}};
    {
        // StarTrip's elbow and page rail: on the left, on the right, or centred (an elbow each side).
        lv_obj_t *tr = ui_row(opts, 8);
        lv_obj_set_width(tr, LV_PCT(100));
        lv_obj_set_flex_align(tr, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        ui_label(tr, F.body, T->text, ui_up("StarTrip layout:"));
        lv_obj_t *td = lv_dropdown_create(tr);
        lv_dropdown_set_options(td, "Left\nRight\nCentre");
        lv_dropdown_set_selected(td, g_settings.reserved[1] <= 2 ? g_settings.reserved[1] : 0);
        lv_obj_set_flex_grow(td, 1);
        style_dropdown(td);
        lv_obj_add_event_cb(td, mirror_cb, LV_EVENT_VALUE_CHANGED, NULL);
    }
    for (int i = 0; i < 4; i++) {
        lv_obj_t *r = ui_row(opts, 8);
        lv_obj_t *sw = lv_switch_create(r);
        lv_obj_set_size(sw, g_compact ? 40 : 50, g_compact ? 22 : 26);
        lv_obj_set_style_bg_color(sw, C(T->panel2), 0);
        lv_obj_set_style_bg_color(sw, C(T->accent), LV_PART_INDICATOR | LV_STATE_CHECKED);
        lv_obj_set_style_bg_color(sw, C(T->text), LV_PART_KNOB);
        if (*toggles[i].flag) lv_obj_add_state(sw, LV_STATE_CHECKED);
        lv_obj_add_event_cb(sw, toggle_cb, LV_EVENT_VALUE_CHANGED, toggles[i].flag);
        ui_label(r, F.body, T->text, toggles[i].name);
    }
    {
        // Where this panel sits in a panel wall (also set from the app's Wall layout page).
        lv_obj_t *pr = ui_row(opts, 8);
        lv_obj_set_width(pr, LV_PCT(100));
        lv_obj_set_flex_align(pr, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        ui_label(pr, F.body, T->text, ui_up("Place in a panel wall:"));
        lv_obj_t *pd = lv_dropdown_create(pr);
        lv_dropdown_set_options(pd, "None\nLeft\nCentre\nRight\nOverhead\nLow");
        lv_dropdown_set_selected(pd, g_settings.reserved[3] <= 5 ? g_settings.reserved[3] : 0);
        lv_obj_set_flex_grow(pd, 1);
        style_dropdown(pd);
        lv_obj_add_event_cb(pd, place_cb, LV_EVENT_VALUE_CHANGED, NULL);
    }
    {
        // What this panel is for: pages, lamps and switches, or a box of buttons.
        lv_obj_t *rr = ui_row(opts, 8);
        lv_obj_set_width(rr, LV_PCT(100));
        lv_obj_set_flex_align(rr, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        ui_label(rr, F.body, T->text, ui_up("Use this panel as:"));
        static const char *rn[4] = {"Board default", "Main panel", "Side panel", "Button box"};
        lv_obj_t *rb = ui_nav_btn(rr, rn[g_settings.reserved[4] > 3 ? 0 : g_settings.reserved[4]], ui_role_menu_cb, NULL, false);
        lv_obj_set_flex_grow(rb, 1);
        lv_obj_set_height(rb, g_compact ? 28 : 36);
    }
    if (g_w != g_h) {
        // Landscape or portrait (or auto: upright boards turn sideways as a main panel).
        lv_obj_t *sr = ui_row(opts, 8);
        lv_obj_set_width(sr, LV_PCT(100));
        lv_obj_set_flex_align(sr, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        ui_label(sr, F.body, T->text, ui_up(g_layout == VMFD_LAYOUT_MFD ? "Screen (side panel, buttons)" : "Screen"));
        lv_obj_t *sd = lv_dropdown_create(sr);
        lv_dropdown_set_options(sd, "Auto\nLandscape\nPortrait");
        lv_dropdown_set_selected(sd, g_settings.reserved[5] <= 2 ? g_settings.reserved[5] : 0);
        lv_obj_set_flex_grow(sd, 1);
        style_dropdown(sd);
        lv_obj_add_event_cb(sd, screen_cb, LV_EVENT_VALUE_CHANGED, NULL);
    }
    lv_obj_t *r = ui_row(opts, 8);
    ui_label(r, F.body, T->text, ui_up("Brightness"));
    lv_obj_t *sl = lv_slider_create(r);
    lv_obj_set_flex_grow(sl, 1);
    lv_slider_set_range(sl, 10, 100);
    lv_slider_set_value(sl, g_settings.brightness, LV_ANIM_OFF);
    lv_obj_set_style_bg_color(sl, C(T->panel2), 0);
    lv_obj_set_style_bg_color(sl, C(T->accent), LV_PART_INDICATOR);
    lv_obj_set_style_bg_color(sl, C(T->text), LV_PART_KNOB);
    lv_obj_add_event_cb(sl, bright_cb, LV_EVENT_VALUE_CHANGED, NULL);
    lv_obj_add_event_cb(sl, bright_cb, LV_EVENT_RELEASED, NULL);
    if (vmfd_board_has_speaker()) {
        lv_obj_t *vr = ui_row(opts, 8);
        ui_label(vr, F.body, T->text, ui_up("Volume"));
        lv_obj_t *vs = lv_slider_create(vr);
        lv_obj_set_flex_grow(vs, 1);
        lv_slider_set_range(vs, 0, 100);
        lv_slider_set_value(vs, g_settings.volume, LV_ANIM_OFF);
        lv_obj_set_style_bg_color(vs, C(T->panel2), 0);
        lv_obj_set_style_bg_color(vs, C(T->accent), LV_PART_INDICATOR);
        lv_obj_set_style_bg_color(vs, C(T->text), LV_PART_KNOB);
        lv_obj_add_event_cb(vs, volume_cb, LV_EVENT_VALUE_CHANGED, NULL);
        lv_obj_add_event_cb(vs, volume_cb, LV_EVENT_RELEASED, NULL);
    }
    const char *aux = vmfd_board_aux_pin_name();
    if (aux) {
        static const char *modes[3] = {"nothing", "a buzzer", "a vibration motor"};
        char ab[96];
        snprintf(ab, sizeof ab, "%s drives: %s", aux, modes[g_settings.aux_pin % 3]);
        lv_obj_t *abb = ui_nav_btn(opts, ab, aux_cb, NULL, false);
        lv_obj_set_width(abb, LV_PCT(100));
    }
    updates_build(opts);
    lv_obj_t *note = ui_label(opts, F.small, T->dim, "StarScreen: an unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group of companies. Neither endorsed nor supported by RSI or CIG.");
    lv_obj_set_width(note, LV_PCT(100));
}


// ---- Configuration (Aegis, Anvil): the game's FLIGHT / GUNNERY / HUD lists of switches ------------

typedef struct { const char *name; uint16_t field; uint8_t kind; const char *action; } cfg_row_t;
enum { CFG_TRI, CFG_BOOL, CFG_NOT };   // tri-state IFCS (3 = on), bool, inverted bool
static const cfg_row_t CFG_FLIGHT[] = {
    {"Enable coupled mode", VF_IFCS_COUPLED, CFG_TRI, "v_ifcs_vector_decoupling_toggle"},
    {"Enable cruise mode", VF_IFCS_CRUISE, CFG_TRI, NULL},
    {"Enable gravity compensation", VF_IFCS_GRAVCOMP, CFG_TRI, "v_ifcs_gravity_compensation_toggle"},
    {"Enable proximity assist", VF_IFCS_PROX, CFG_TRI, "v_ifcs_proximity_assist_toggle"},
    {"Enable G-safe", VF_IFCS_GSAFE, CFG_TRI, "v_ifcs_toggle_gforce_safety"},
    {"Enable ESP", VF_IFCS_ESP, CFG_TRI, "v_ifcs_toggle_esp"},
    {"Speed limiter", VF_IFCS_LIMITER, CFG_TRI, "v_ifcs_speed_limiter_toggle"},
    {NULL, 0, 0, NULL}};
static const cfg_row_t CFG_GUNNERY[] = {
    {"Gimbals locked", VF_GIMBALS_LOCKED, CFG_BOOL, "v_weapon_gimbals_state_toggle"},
    {"Show precision lines", VF_PRECISION_LINES, CFG_BOOL, "v_weapon_pip_prec_line_toggle"},
    {"Show lag pips", VF_LAG_PIPS, CFG_BOOL, "v_weapon_pip_toggle_lead_lag"},
    {"Fade pips", VF_FADING_PIPS, CFG_BOOL, "v_weapon_pip_fade_toggle"},
    {"Enable individual pips", VF_SINGLE_PIP, CFG_NOT, NULL},
    {"Magnify symbology", VF_MAGNIFIED_UI, CFG_BOOL, NULL},
    {"Staggered fire", VF_STAGGERED, CFG_BOOL, "v_weapon_staggered_fire_toggle"},
    {NULL, 0, 0, NULL}};
static const cfg_row_t CFG_HUD[] = {
    {"Advanced HUD - SCM", VF_ADV_HUD_SCM, CFG_BOOL, NULL},
    {"Advanced HUD - NAV", VF_ADV_HUD_NAV, CFG_BOOL, NULL},
    {"Night vision", VF_LIGHT_AMP, CFG_BOOL, "v_light_amplification_toggle"},
    {NULL, 0, 0, NULL}};
static const cfg_row_t *const CFG_TABS[3] = {CFG_FLIGHT, CFG_GUNNERY, CFG_HUD};
static const char *const CFG_TAB_NAMES[3] = {"Flight", "Gunnery", "HUD"};
static uint8_t s_cfg_tab;
static lv_obj_t *s_cfg_tabs[3], *s_cfg_sw[8];

static int cfg_state(const cfg_row_t *r) {
    int32_t v;
    if (!vmfd_get_i(r->field, &v)) return -1;
    if (r->kind == CFG_TRI) return v == 3 ? 1 : v == 2 ? 0 : -1;
    return r->kind == CFG_NOT ? !v : !!v;
}

static void cfg_tab_cb(lv_event_t *e) {
    s_cfg_tab = (uint8_t)(intptr_t)lv_event_get_user_data(e);
    pages_build(PG_IFCS, s_content, s_rail);
}

static void cfg_row_cb(lv_event_t *e) {
    const cfg_row_t *r = lv_event_get_user_data(e);
    if (r->action) vmfd_send_action(r->action, 0);
    else ui_toast("Set in the game's options", SEV_NONE);
}

static void build_cfg_std(void) {
    bool anvil = T->variant == VT_VAR_ANVIL;
    int cw = content_w(), ch = content_h();
    lv_obj_t *col = ui_col(s_content, 0);
    lv_obj_set_size(col, cw, ch);
    // Sub-tabs: the chosen one is a lit block.
    lv_obj_t *tabs = ui_row(col, 2);
    lv_obj_set_size(tabs, cw, g_compact ? 22 : 30);
    for (int i = 0; i < 3; i++) {
        lv_obj_t *t = lv_button_create(tabs);
        lv_obj_remove_style_all(t);
        lv_obj_set_height(t, LV_PCT(100));
        lv_obj_set_flex_grow(t, 1);
        bool on = i == s_cfg_tab;
        lv_obj_set_style_bg_color(t, C(on ? (T->variant == VT_VAR_BANU ? T->ok : T->accent) : (T->variant == VT_VAR_BANU ? 0x5A1410 : T->panel2)), 0);
        lv_obj_set_style_bg_opa(t, on ? LV_OPA_COVER : (anvil ? LV_OPA_80 : LV_OPA_TRANSP), 0);
        lv_obj_set_style_radius(t, anvil ? 0 : (g_compact ? 8 : 12), 0);
        lv_obj_add_event_cb(t, cfg_tab_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
        lv_obj_center(ui_label(t, F.label, on ? (T->variant == VT_VAR_BANU ? T->on_caution : T->on_accent) : (T->variant == VT_VAR_BANU ? T->accent : T->text), ui_up(CFG_TAB_NAMES[i])));
        if (T->variant == VT_VAR_CNOU) lv_obj_set_style_radius(t, 2, 0);
        if (T->variant == VT_VAR_VANDUUL) {
            // Scythe tabs: violet blocks, the chosen one bright with white text.
            lv_obj_set_style_radius(t, 2, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x6A4CF0 : 0x3A3480), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0xFFFFFF : 0xD0C8FF);
        }
        if (T->variant == VT_VAR_TUMBRIL) {
            // Cyclone tabs: dark blocks, the chosen one underlined in red-orange.
            lv_obj_set_style_radius(t, 0, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x30353A : 0x1C1F22), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            lv_obj_set_style_border_side(t, LV_BORDER_SIDE_BOTTOM, 0);
            lv_obj_set_style_border_width(t, on ? 2 : 1, 0);
            lv_obj_set_style_border_color(t, C(on ? 0xFF6A48 : 0x585E64), 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0xF2F2F0 : 0xB4B8BC);
        }
        if (T->variant == VT_VAR_RSIZ) {
            // Zeus tabs: steel-grey blocks, the chosen one pale with dark italic text.
            lv_obj_set_style_radius(t, 2, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0xCED4E2 : 0x4A5466), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x1A1E2A : 0xE6EAF2);
        }
        if (T->variant == VT_VAR_RSI) {
            // Skylark tabs: grey blocks, the chosen one pale with orange text.
            lv_obj_set_style_radius(t, 1, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0xD8DDE2 : 0x3A4046), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x8A4A0A : 0xE6EAEE);
        }
        if (T->variant == VT_VAR_MIRAI) {
            // Guardian tabs: blue blocks, the chosen one light blue with dark text.
            lv_obj_set_style_radius(t, 0, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x6CCBFF : 0x2450B0), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x06143A : 0xCFE4FF);
        }
        if (T->variant == VT_VAR_MISC) {
            // Starlight tabs: the chosen one teal, the others gold, dark italic names on both.
            lv_obj_set_style_radius(t, 2, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x3FC7A0 : 0xB89A5A), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x062018 : 0x221A08);
        }
        if (T->variant == VT_VAR_KRUGER) {
            // L-22 tabs: the chosen one mint-ringed with mint text, the others olive blocks.
            lv_obj_set_style_radius(t, 2, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x0E2A1E : 0x7C806A), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            lv_obj_set_style_border_width(t, on ? 1 : 0, 0);
            lv_obj_set_style_border_color(t, C(0x5FE0A0), 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x7FF0B8 : 0x161A12);
        }
        if (T->variant == VT_VAR_GREYCAT) {
            // UTV tabs: the chosen one a tan block, the others tan text on black.
            lv_obj_set_style_radius(t, 1, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0xE8D78E : 0x14130F), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x1C1A10 : 0xE8D78E);
        }
        if (T->variant == VT_VAR_GATAC) {
            // Syulen tabs: violet blocks, the chosen one brighter.
            lv_obj_set_style_radius(t, 3, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x7A4CFF : 0x3E2A8A), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0xFFFFFF : 0xCFC2F4);
        }
        if (T->variant == VT_VAR_AOPOA) {
            // San'tok.yai tabs: blue blocks, the chosen one lime with dark text.
            lv_obj_set_style_radius(t, 2, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x9CD83A : 0x2F64A8), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x102004 : 0xF0F6FF);
        }
        if (T->variant == VT_VAR_ESPR) {
            // Stinger tabs: periwinkle blocks, the chosen one brighter with a pale edge.
            lv_obj_set_style_radius(t, 3, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x5A64D8 : 0x323A80), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            lv_obj_set_style_border_width(t, 1, 0);
            lv_obj_set_style_border_color(t, C(on ? 0xE0E4FF : 0x4A52A0), 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0xFFFFFF : 0xD8DCFF);
        }
        if (T->variant == VT_VAR_CRUS) {
            // Intrepid tabs: dark grey blocks, the chosen one lighter with a blue edge.
            lv_obj_set_style_radius(t, 2, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x3A4252 : 0x2A2D32), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            lv_obj_set_style_border_width(t, 1, 0);
            lv_obj_set_style_border_color(t, C(on ? 0x7A9AE0 : 0x3A3E45), 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0xF2F4F8 : 0xB4BCC8);
        }
        if (T->variant == VT_VAR_GREYS) {
            // Basher tabs: green names on the tube, the chosen one on a dark green block.
            lv_obj_set_style_radius(t, 0, 0);
            lv_obj_set_style_bg_color(t, C(on ? 0x2A4A22 : 0x0C140A), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0xC8FFB4 : T->text);
        }
        if (T->variant == VT_VAR_DRAKE) {
            // Command Module tabs: the chosen one a cream block, the others bare amber text.
            lv_obj_set_style_radius(t, 0, 0);
            lv_obj_set_style_bg_color(t, C(0xF8E0B4), 0);
            lv_obj_set_style_bg_opa(t, on ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
            ui_set_color(lv_obj_get_child(t, 0), on ? 0x2A1A0A : T->accent);
        }
        if (T->variant == VT_VAR_CNOU && !on) {
            // The Nomad's idle tabs are pale and hatched.
            lv_obj_set_style_bg_color(t, C(0xBFC9CA), 0);
            lv_obj_set_style_bg_opa(t, LV_OPA_COVER, 0);
            lv_obj_set_style_radius(t, 2, 0);
            lv_obj_add_event_cb(t, ui_hatch_cb, LV_EVENT_DRAW_MAIN_END, NULL);
            ui_set_color(lv_obj_get_child(t, 0), 0x1E282C);
        }
        s_cfg_tabs[i] = t;
    }
    const cfg_row_t *rows = CFG_TABS[s_cfg_tab];
    int n = 0;
    while (rows[n].name) n++;
    int rh = (ch - (g_compact ? 26 : 36)) / (n > 6 ? n : 6);
    for (int i = 0; i < n && i < 8; i++) {
        lv_obj_t *r = lv_button_create(col);
        lv_obj_remove_style_all(r);
        lv_obj_set_size(r, cw, rh);
        lv_obj_set_style_border_side(r, LV_BORDER_SIDE_BOTTOM, 0);
        lv_obj_set_style_border_width(r, 1, 0);
        lv_obj_set_style_border_color(r, C(T->line), 0);
        lv_obj_set_style_border_opa(r, LV_OPA_50, 0);
        lv_obj_add_event_cb(r, cfg_row_cb, LV_EVENT_CLICKED, (void *)&rows[i]);
        char t[64];
        snprintf(t, sizeof t, "%s  %s", LV_SYMBOL_RIGHT, ui_up(rows[i].name));
        lv_obj_t *l = ui_label(r, F.label, T->text, t);
        lv_obj_align(l, LV_ALIGN_LEFT_MID, g_compact ? 4 : 10, 0);
        // The switch: a pill with a knob (Aegis), a small square that fills (Anvil).
        lv_obj_t *sw = ui_box(r);
        int sh = g_compact ? 12 : 16;
        lv_obj_set_size(sw, anvil ? sh + 6 : sh * 2, sh);
        lv_obj_align(sw, LV_ALIGN_RIGHT_MID, -(g_compact ? 8 : 16), 0);
        lv_obj_set_style_radius(sw, anvil ? 1 : LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_border_width(sw, anvil ? 2 : 1, 0);
        lv_obj_t *knob = ui_box(sw);
        lv_obj_set_size(knob, anvil ? sh / 2 + 2 : sh - 6, anvil ? sh / 2 - 1 : sh - 6);
        lv_obj_set_style_radius(knob, anvil ? 0 : LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_bg_opa(knob, LV_OPA_COVER, 0);
        s_cfg_sw[i] = sw;
    }
    for (int i = n; i < 8; i++) s_cfg_sw[i] = NULL;
    ui_action_btn(s_rail, "G reset", "v_ifcs_reset_gmeter_max", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Limit +", "v_ifcs_speed_limiter_up", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Limit -", "v_ifcs_speed_limiter_down", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Adv HUD", "v_flight_advanced_hud_toggle", NULL, BTN_TAP);
}

static void update_cfg_std(void) {
    bool anvil = T->variant == VT_VAR_ANVIL;
    const cfg_row_t *rows = CFG_TABS[s_cfg_tab];
    for (int i = 0; i < 8 && s_cfg_sw[i]; i++) {
        int st = cfg_state(&rows[i]);
        lv_obj_t *sw = s_cfg_sw[i], *knob = lv_obj_get_child(sw, 0);
        bool sq = anvil || T->variant == VT_VAR_DRAKE || T->variant == VT_VAR_GREYCAT || T->variant == VT_VAR_GREYS;
        uint32_t on_col = anvil ? T->accent : T->variant == VT_VAR_VANDUUL ? 0xA890FF : T->variant == VT_VAR_TUMBRIL ? 0x4FD8F0 : T->variant == VT_VAR_RSIZ ? 0xF0F2FA : T->variant == VT_VAR_RSI ? 0xF2F4F6 : T->variant == VT_VAR_MIRAI ? 0x5CD8FF : T->variant == VT_VAR_MISC ? 0x46D1AE : T->variant == VT_VAR_CNOU ? 0xE6EEEE : T->variant == VT_VAR_GATAC ? 0xD9C8FF : T->ok;
        lv_obj_set_style_border_color(sw, C(st == 1 ? on_col : T->dim), 0);
        lv_obj_set_style_bg_color(sw, C(on_col), 0);
        lv_obj_set_style_bg_opa(sw, (!anvil && st == 1) ? LV_OPA_30 : LV_OPA_TRANSP, 0);
        lv_obj_set_style_bg_color(knob, C(st == 1 ? on_col : T->dim), 0);
        if (anvil) {
            lv_obj_set_style_bg_opa(knob, st == 1 ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
            lv_obj_center(knob);
        } else {
            lv_obj_align(knob, st == 1 ? LV_ALIGN_RIGHT_MID : LV_ALIGN_LEFT_MID, st == 1 ? -2 : 2, 0);
        }
        if (sq && !anvil) {
            // Drake: a square slot with a cream block that slides right when on.
            lv_obj_set_style_radius(sw, 0, 0);
            lv_obj_set_style_radius(knob, 0, 0);
            lv_obj_set_style_bg_opa(sw, LV_OPA_TRANSP, 0);
            lv_obj_set_style_border_color(sw, C(T->accent2), 0);
            if (T->variant == VT_VAR_GREYCAT && st != 1) {
                // The UTV shows an off setting as a small red light.
                lv_obj_set_style_border_color(sw, C(T->warning), 0);
                lv_obj_set_style_bg_color(knob, C(T->warning), 0);
            }
        }
        if (T->variant == VT_VAR_AOPOA) {
            // The San'tok.yai's switch: a green pill with a white knob when on, dark with a blue
            // knob when off.
            bool on = st == 1;
            lv_obj_set_style_border_color(sw, C(on ? 0xB8E84A : 0x3E5470), 0);
            lv_obj_set_style_bg_color(sw, C(on ? 0x5AA830 : 0x1E2A3A), 0);
            lv_obj_set_style_bg_opa(sw, LV_OPA_COVER, 0);
            lv_obj_set_style_bg_color(knob, C(on ? 0xFFFFFF : 0x4A9AF0), 0);
        }
        if (T->variant == VT_VAR_ESPR) {
            // The Stinger's switch: a violet pill with a white knob when on, dark with grey when off.
            bool on = st == 1;
            lv_obj_set_style_border_color(sw, C(on ? 0xC9B4FF : 0x4A4E66), 0);
            lv_obj_set_style_bg_color(sw, C(on ? 0x8A6CF0 : 0x22263A), 0);
            lv_obj_set_style_bg_opa(sw, LV_OPA_COVER, 0);
            lv_obj_set_style_bg_color(knob, C(on ? 0xFFFFFF : 0x8A8EA8), 0);
        }
        if (T->variant == VT_VAR_CRUS) {
            // The Intrepid's switch: a pale blue-grey pill with a white knob when on, a dark pill
            // with a blue knob when off.
            bool on = st == 1;
            lv_obj_set_style_border_color(sw, C(on ? 0xB4C0E0 : 0x3A3E46), 0);
            lv_obj_set_style_bg_color(sw, C(on ? 0x8A9AC8 : 0x23262B), 0);
            lv_obj_set_style_bg_opa(sw, LV_OPA_COVER, 0);
            lv_obj_set_style_bg_color(knob, C(on ? 0xFFFFFF : 0x3A7CFF), 0);
        }
        if (T->variant == VT_VAR_GREYS) {
            // The Basher's switch: a green block in a green slot when on, a red block in a
            // dark red slot when off.
            bool on = st == 1;
            lv_obj_set_style_border_color(sw, C(on ? 0x8CF07A : 0xA8342A), 0);
            lv_obj_set_style_bg_color(sw, C(on ? 0x2A5A22 : 0x3A1210), 0);
            lv_obj_set_style_bg_opa(sw, LV_OPA_COVER, 0);
            lv_obj_set_style_bg_color(knob, C(on ? 0xA8FF94 : 0xFF4A3A), 0);
        }
        if (T->variant == VT_VAR_TUMBRIL && st != 1) {
            // The Cyclone shows an off setting in red, as on "Enable headlights".
            lv_obj_set_style_border_color(sw, C(0xFF4A3A), 0);
            lv_obj_set_style_bg_color(knob, C(0xFF4A3A), 0);
        }
        if (T->variant == VT_VAR_RSIZ && st != 1) {
            // The Zeus shows an off setting as a lavender knob.
            lv_obj_set_style_border_color(sw, C(0x6A6898), 0);
            lv_obj_set_style_bg_color(knob, C(0xD8D0F6), 0);
        }
        if (T->variant == VT_VAR_RSI && st != 1) {
            // The Skylark marks an off setting with a red light in a white slot.
            lv_obj_set_style_border_color(sw, C(0xE8ECEF), 0);
            lv_obj_set_style_bg_color(knob, C(T->warning), 0);
        }
        if (T->variant == VT_VAR_MIRAI && st != 1) {
            // The Guardian shows an off setting in pink.
            lv_obj_set_style_border_color(sw, C(0xFF4FB8), 0);
            lv_obj_set_style_bg_color(knob, C(0xFF4FB8), 0);
        }
        lv_obj_set_style_opa(sw, st < 0 ? LV_OPA_40 : LV_OPA_COVER, 0);
    }
}

static void build_ifcs(void);
static void update_ifcs(void);

// ---- Dispatch -------------------------------------------------------------------------------------

void pages_build(int page, lv_obj_t *content, lv_obj_t *rail) {
    s_content = content;
    s_rail = rail;
    lv_obj_clean(content);
    lv_obj_clean(rail);
    sheet_close();
    memset(&W, 0, sizeof W);
    shipmap_reset();
    shipmap_reset_ship();
    lv_obj_set_flex_flow(content, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_row(content, 0, 0);
    switch (page) {
        case PG_FLT: if (ui_driving()) build_drive(); else if (VT_GAME_STYLE) build_flt_origin(); else build_flt(); break;
        case PG_SHIP: shipmap_build_ship(content, rail); break;
        case PG_MAP: shipmap_build_map(content, rail); break;
        case PG_SYS: build_sys(); break;
        case PG_QT: build_qt(); break;
        case PG_WPN: build_wpn(); break;
        case PG_IFCS: if (T->chrome == VT_CHROME_STD && g_layout == VMFD_LAYOUT_MFD) build_cfg_std(); else build_ifcs(); break;
        case PG_OPS: build_ops(); break;
        case PG_SELF: build_self(); break;
        case PG_NAV: build_nav(); break;
        case PG_PERF: build_perf(); break;
        case PG_MINE: ui_mine_build(content, rail); break;
        case PG_SET: settings_build(content); break;
        case PG_LOOT: loot_build(content); break;
        case PG_TIMERS: timers_build(content, rail); break;
        case PG_CMBT: case PG_MSN: case PG_RES: case PG_TRADE: case PG_WING: case PG_LOG: case PG_RADIO: case PG_COMMS: more_build(page, content, rail); break;
        default: break;
    }
    pages_update(page);
}

void pages_update(int page) {
    switch (page) {
        case PG_FLT: if (ui_driving()) update_drive(); else if (VT_GAME_STYLE) update_flt_origin(); else update_flt(); break;
        case PG_SHIP: shipmap_update_ship(); break;
        case PG_MAP: shipmap_update_map(); break;
        case PG_SYS: update_sys(); break;
        case PG_QT: update_qt(); break;
        case PG_WPN: update_wpn(); break;
        case PG_IFCS: if (T->chrome == VT_CHROME_STD && g_layout == VMFD_LAYOUT_MFD) update_cfg_std(); else update_ifcs(); break;
        case PG_OPS: update_ops(); break;
        case PG_SELF: update_self(); break;
        case PG_NAV: update_nav(); break;
        case PG_PERF: update_perf(); break;
        case PG_CMBT: case PG_MSN: case PG_RES: case PG_TRADE: case PG_WING: case PG_LOG: case PG_RADIO: case PG_COMMS: more_update(page); break;
        case PG_MINE: ui_mine_update(); break;
        case PG_SET: settings_update(); break;
        case PG_LOOT: loot_update(); break;
        case PG_TIMERS: timers_update(); break;
    }
}
