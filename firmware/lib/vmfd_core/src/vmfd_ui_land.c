// Approach and landing guide (2.0): a card over the lower part of the Flight and Navigation
// pages while coming in to land, from the bridge's appr_* fields (the game's radar altitude,
// vertical speed and gear: there's no pad position to fly a slope to). A height tape with the
// ship on it, the sink rate against the one to aim for, the time to the ground and the gear.
// At touchdown the card shows the landing's grade for a few seconds.
#include "vmfd_ui_int.h"

#include <math.h>
#include <stdio.h>
#include <string.h>

static lv_obj_t *s_card, *s_tape, *s_alt, *s_sink, *s_aim, *s_tti, *s_gear, *s_grade, *s_gnote;
static lv_obj_t *s_content;
static int32_t s_seq_seen = -1;
static uint32_t s_grade_until;

#define GRADE_MS 8000

static uint32_t sink_colour(float sink, float aim) {
    if (sink > aim * 2.0f) return T->warning;
    if (sink > aim * 1.3f) return T->caution;
    return T->ok;
}

// The tape: the height from the ground up, the ship's marker at its height, coloured by how its
// sink rate compares with the one to aim for.
static void tape_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    float alt = vmfd_f(VF_RADAR_ALT, 0), vsi = vmfd_f(VF_VSI, 0), aim = vmfd_f(VF_APPR_TARGET_SINK, 1);
    float top = alt * 1.4f < 50 ? 50 : alt * 1.4f;
    int h = lv_area_get_height(&a), w = lv_area_get_width(&a);
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.radius = 0;
    // The scale and the ground.
    d.bg_color = C(T->line);
    lv_area_t axis = {a.x1 + w / 2 - 1, a.y1, a.x1 + w / 2 + 1, a.y2};
    lv_draw_rect(layer, &d, &axis);
    d.bg_color = C(T->accent);
    lv_area_t ground = {a.x1, a.y2 - 3, a.x2, a.y2};
    lv_draw_rect(layer, &d, &ground);
    for (int k = 1; k < 4; k++) {
        int y = a.y2 - h * k / 4;
        d.bg_color = C(T->line);
        lv_area_t tick = {a.x1 + w / 2 - 8, y, a.x1 + w / 2 + 8, y + 1};
        lv_draw_rect(layer, &d, &tick);
    }
    // The ship: a chevron at its height.
    int y = a.y2 - (int)(h * (alt / top));
    if (y < a.y1 + 6) y = a.y1 + 6;
    d.bg_color = C(sink_colour(-vsi, aim));
    lv_area_t ship = {a.x1 + 4, y - 4, a.x2 - 4, y + 4};
    d.radius = 4;
    lv_draw_rect(layer, &d, &ship);
}

void land_build(lv_obj_t *content) {
    s_content = content;
    s_card = NULL;
    if (!content) return;
    s_card = lv_obj_create(lv_layer_top());
    lv_obj_remove_style_all(s_card);
    lv_obj_add_flag(s_card, LV_OBJ_FLAG_HIDDEN | LV_OBJ_FLAG_IGNORE_LAYOUT);
    lv_obj_remove_flag(s_card, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_style_bg_color(s_card, C(T->panel), 0);
    lv_obj_set_style_bg_opa(s_card, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(s_card, C(T->accent), 0);
    lv_obj_set_style_border_width(s_card, 2, 0);
    lv_obj_set_style_radius(s_card, g_compact ? 6 : 10, 0);
    lv_obj_set_style_pad_all(s_card, g_compact ? 6 : 12, 0);
    lv_obj_set_style_pad_column(s_card, g_compact ? 8 : 16, 0);
    lv_obj_set_flex_flow(s_card, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(s_card, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);

    s_tape = lv_obj_create(s_card);
    lv_obj_remove_style_all(s_tape);
    lv_obj_set_size(s_tape, g_compact ? 26 : 40, LV_PCT(100));
    lv_obj_add_event_cb(s_tape, tape_draw_cb, LV_EVENT_DRAW_MAIN, NULL);

    lv_obj_t *grid = ui_row(s_card, g_compact ? 8 : 18);
    lv_obj_set_flex_grow(grid, 1);
    lv_obj_set_flex_flow(grid, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_flex_align(grid, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_height(grid, LV_PCT(100));
    // Read at a glance on the way down: the panel's biggest numbers.
    const lv_font_t *big = g_compact ? F.value : F.big;
    s_alt = ui_readout(grid, "HEIGHT", big);
    s_sink = ui_readout(grid, "SINK", big);
    s_tti = ui_readout(grid, "TO THE GROUND", big);
    lv_obj_t *gc = ui_col(grid, 4);
    s_gear = ui_chip(gc, "GEAR");
    s_aim = ui_label(gc, F.small, T->dim, "");

    // The grade after touchdown: a big letter and what made it.
    lv_obj_t *gr = ui_col(s_card, 2);
    s_grade = ui_label(gr, F.big, T->accent, "");
    s_gnote = ui_label(gr, F.label, T->text, "");
    // (s_seq_seen is kept: a page rebuilt just after touchdown still shows the grade.)
}

static void place_card(void) {
    lv_area_t a;
    lv_obj_get_coords(s_content, &a);
    int h = lv_area_get_height(&a) * 42 / 100;
    if (h < 70) h = 70;
    lv_obj_set_pos(s_card, a.x1 + 4, a.y2 - h - 4);
    lv_obj_set_size(s_card, lv_area_get_width(&a) - 8, h);
}

void land_tick(int page) {
    if (!s_card || !lv_obj_is_valid(s_card)) return;
    uint32_t now = vmfd_millis();
    int32_t seq = vmfd_i(VF_LAND_SEQ, 0);
    if (s_seq_seen < 0) s_seq_seen = seq;   // not the grade of a landing from before this page was built
    if (seq != s_seq_seen) {
        s_seq_seen = seq;
        s_grade_until = now + GRADE_MS;
    }
    bool grading = (int32_t)(s_grade_until - now) > 0;
    bool appr = vmfd_b(VF_APPR_ON);
    bool show = (appr || grading) && (page == PG_FLT || page == PG_NAV) && vmfd_b(VF_VEH_PRESENT);
    if (!show) {
        if (!lv_obj_has_flag(s_card, LV_OBJ_FLAG_HIDDEN)) lv_obj_add_flag(s_card, LV_OBJ_FLAG_HIDDEN);
        return;
    }
    if (lv_obj_has_flag(s_card, LV_OBJ_FLAG_HIDDEN)) {
        place_card();
        lv_obj_remove_flag(s_card, LV_OBJ_FLAG_HIDDEN);
    }
    char b[48];
    lv_obj_t *grid = lv_obj_get_parent(lv_obj_get_parent(s_alt));
    if (grading && !appr) {
        // Touched down: the grade.
        lv_obj_add_flag(s_tape, LV_OBJ_FLAG_HIDDEN);
        lv_obj_add_flag(grid, LV_OBJ_FLAG_HIDDEN);
        const char *g = vmfd_get_s(VF_LAND_GRADE);
        if (!g || !*g) g = "?";
        snprintf(b, sizeof b, "%s", g);
        ui_set_text(s_grade, b);
        lv_obj_set_style_text_color(s_grade, C(g[0] == 'A' || g[0] == 'B' ? T->ok : g[0] == 'C' ? T->caution : T->warning), 0);
        const char *note = vmfd_get_s(VF_LAND_NOTE);
        snprintf(b, sizeof b, "LANDED - %.1f m/s - %s", vmfd_f(VF_LAND_SINK, 0), note ? note : "");
        ui_set_text(s_gnote, ui_up(b));
        lv_obj_remove_flag(lv_obj_get_parent(s_grade), LV_OBJ_FLAG_HIDDEN);
        return;
    }
    lv_obj_add_flag(lv_obj_get_parent(s_grade), LV_OBJ_FLAG_HIDDEN);
    lv_obj_remove_flag(s_tape, LV_OBJ_FLAG_HIDDEN);
    lv_obj_remove_flag(grid, LV_OBJ_FLAG_HIDDEN);
    float alt = vmfd_f(VF_RADAR_ALT, 0), sink = -vmfd_f(VF_VSI, 0), aim = vmfd_f(VF_APPR_TARGET_SINK, 1), tti;
    ui_fmt_distance(b, sizeof b, alt);
    ui_readout_set(s_alt, b, SEV_OK);
    snprintf(b, sizeof b, "%.1f m/s", sink);
    uint32_t c = sink_colour(sink, aim);
    ui_readout_set(s_sink, b, c == T->warning ? SEV_WARNING : c == T->caution ? SEV_CAUTION : SEV_OK);
    if (vmfd_get_f(VF_APPR_TTI, &tti)) snprintf(b, sizeof b, "%.0f s", tti);
    else snprintf(b, sizeof b, "--");
    ui_readout_set(s_tti, b, SEV_OK);
    int gear = vmfd_i(VF_GEAR, 0);
    bool down = gear == 2 || gear == 3;
    ui_chip_set(s_gear, down ? "GEAR DOWN" : "GEAR UP", down ? SEV_GOOD : alt < 60 ? SEV_WARNING : SEV_CAUTION);
    snprintf(b, sizeof b, "AIM %.1f M/S", aim);
    ui_set_text(s_aim, b);
    lv_obj_invalidate(s_tape);
}
