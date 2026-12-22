// The button box: any panel, even a lone 2.8", as a grid of big buttons for the game's own
// actions, each lit by the state it switches. Chosen as the panel's role in Settings.
#include <stdio.h>
#include <string.h>

#include "vmfd_ui_int.h"

typedef struct { const char *name; const char *action; ui_state_fn state; int kind; bool fitted_only; } bb_t;

static const bb_t BUTTONS[] = {
    {"Gear", "v_toggle_landing_system", st_gear, BTN_TAP, false},
    {"Lights", "v_lights", st_lights, BTN_TAP, false},
    {"Doors", "v_toggle_all_doors", st_doors, BTN_TAP, false},
    {"Locks", "v_toggle_all_doorlocks", st_locks, BTN_TAP, false},
    {"NAV/SCM", "v_master_mode_cycle", st_scm, BTN_TAP, false},
    {"Quantum", "v_toggle_qdrive_engagement", st_qt, BTN_HOLD, false},
    {"Decouple", "v_ifcs_vector_decoupling_toggle", st_decoupled, BTN_TAP, false},
    {"ESP", "v_ifcs_toggle_esp", st_esp, BTN_TAP, false},
    {"G-safe", "v_ifcs_toggle_gforce_safety", st_gsafe, BTN_TAP, false},
    {"Shields", "v_power_toggle_shields", st_pwr_shields, BTN_TAP, false},
    {"Weapons", "v_power_toggle_weapons", st_pwr_weapons, BTN_TAP, false},
    {"Engines", "v_power_toggle_thrusters", st_pwr_engines, BTN_TAP, false},
    {"Gimbal", "v_weapon_gimbals_state_toggle", st_gimbal, BTN_TAP, false},
    {"Night vis", "v_light_amplification_toggle", st_nv, BTN_TAP, false},
    {"ATC", "v_atc_request", NULL, BTN_TAP, false},
    {"Ping", "v_invoke_ping", NULL, BTN_HOLD, false},
    {"VTOL", "v_vtol_toggle", st_vtol, BTN_TAP, true},
    {"Transform", "v_transform_cycle", st_xform, BTN_TAP, true},
};
#define NB ((int)(sizeof BUTTONS / sizeof BUTTONS[0]))

// (no list of the buttons: the grid's children are them; the 2.8" has no RAM to spare)
static lv_obj_t *s_name, *s_grid;

void buttons_build(lv_obj_t *scr) {
    lv_obj_set_style_bg_color(scr, C(T->bg), 0);
    lv_obj_set_style_bg_opa(scr, LV_OPA_COVER, 0);
    int pad = g_compact ? 4 : 8;
    lv_obj_t *col = ui_box(scr);
    lv_obj_set_size(col, g_w, g_h);
    lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_all(col, pad, 0);
    lv_obj_set_style_pad_row(col, pad, 0);
    // The ship's name, and a tap on it for the panel's settings (its role, theme...).
    s_name = ui_label(col, F.body, T->dim, "");
    lv_label_set_long_mode(s_name, LV_LABEL_LONG_DOT);
    lv_obj_set_width(s_name, LV_PCT(100));
    lv_obj_t *grid = ui_box(col);
    lv_obj_set_width(grid, LV_PCT(100));
    lv_obj_set_flex_grow(grid, 1);
    lv_obj_set_flex_flow(grid, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(grid, pad, 0);
    lv_obj_set_style_pad_column(grid, pad, 0);
    lv_obj_add_flag(grid, LV_OBJ_FLAG_SCROLLABLE);
    s_grid = grid;
    // As many columns as fit buttons a thumb can hit (about 90 px wide).
    int cols = (g_w - pad * 2) / (g_compact ? 76 : 120);
    if (cols < 2) cols = 2;
    if (cols > 6) cols = 6;
    int bw = (g_w - pad * 2 - (cols - 1) * pad) / cols;
    int rows = (NB + cols - 1) / cols;
    lv_obj_update_layout(col);
    int avail = lv_obj_get_content_height(grid);
    int bh = (avail - (rows - 1) * pad) / rows;
    int minh = g_compact ? 34 : 48;
    if (bh < minh) bh = minh;   // more than fit: the grid scrolls
    if (bh > 110) bh = 110;
    for (int i = 0; i < NB; i++) {
        lv_obj_t *b = ui_action_btn(grid, BUTTONS[i].name, BUTTONS[i].action, BUTTONS[i].state, BUTTONS[i].kind);
        lv_obj_set_size(b, bw, bh);
        if (BUTTONS[i].fitted_only) ui_action_btn_only_if_fitted(b);
    }
    lv_obj_t *set = ui_nav_btn(col, LV_SYMBOL_SETTINGS "  Panel settings", ui_role_menu_cb, NULL, false);
    lv_obj_set_height(set, g_compact ? 28 : 36);
}

void buttons_tick(void) {
    const char *n = vmfd_get_s(VF_VEH_NAME);
    if (s_name) ui_set_text(s_name, n && *n ? n : "No ship");
    for (uint32_t i = 0; s_grid && i < lv_obj_get_child_count(s_grid); i++) ui_action_btn_update(lv_obj_get_child(s_grid, (int32_t)i));
}
