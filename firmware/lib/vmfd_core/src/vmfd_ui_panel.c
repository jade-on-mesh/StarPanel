// StarScreen side panel (portrait 320x480): master caution, the ten caution lamps and switches.
// A 4 MB board has just 3 MB for all of this: the code that lays pages out is built small there
// (the drawing in vmfd_ui.c and vmfd_ui_planet.c stays fast).
#ifdef VMFD_TIGHT_FLASH
#pragma GCC optimize("Os")
#endif
#include <stdio.h>
#include <string.h>

#include "vmfd_ui_int.h"

static const uint16_t SUBS[] = {
    VF_GAME_STATE, VF_GAME_TIME_MS, VF_VEH_PRESENT, VF_VEH_NAME, VF_VEH_MAKER_CODE, VF_LIGHTS, VF_DOOR_OPEN, VF_DOOR_LOCK,
    VF_MASTER_MODE, VF_MM_SPOOLED, VF_GEAR, VF_VTOL, VF_LANDED,
    VF_IFCS_COUPLED, VF_IFCS_ESP, VF_IFCS_GRAVCOMP, VF_IFCS_GSAFE, VF_IFCS_CRUISE, VF_IFCS_LIMITER, VF_IFCS_PROX,
    VF_IFCS_PROX_LAND, VF_IFCS_STABILITY, VF_IFCS_CORE, VF_IFCS_WIND, VF_IFCS_COMMAND, VF_LIGHT_AMP,
    VF_PWR_PLANTS, VF_PWR_ENGINES, VF_PWR_WEAPONS, VF_PWR_COOLERS, VF_PWR_LIFE, VF_PWR_GRAVITY, VF_PWR_SENSORS,
    VF_PWR_SHIELD_GEN, VF_PWR_SHIELD_EMIT,
    VF_ANN_PWR, VF_ANN_WPN, VF_ANN_THR, VF_ANN_SHLD, VF_ANN_COOL, VF_ANN_QDRV, VF_ANN_RADR, VF_ANN_PROX, VF_ANN_HIT, VF_ANN_MISL,
    VF_QT_STATE, VF_PLAYER, VF_SHIELD_LEVEL, VF_HULL, VF_LOCOMOTION, VF_THREAT_LEVEL, VF_TRANSFORM,
};

const uint16_t *panel_subscriptions(int *count) {
    *count = (int)(sizeof SUBS / sizeof SUBS[0]);
    return SUBS;
}

static int s_tab;
static lv_obj_t *s_badge, *s_name, *s_link, *s_mc, *s_mc_label, *s_lamps[10], *s_lamp_grid, *s_tab_area, *s_tabs;
static uint8_t s_acked[10];  // annunciator state the player acknowledged, per lamp

static const char *const LAMP_NAMES[10] = {"POWER", "WEAPONS", "THRUST", "SHIELD", "COOLING", "QUANTUM", "RADAR", "PROX", "HIT", "MISSILE"};
static lv_obj_t *s_mc_sub;

static int lamp_level(int32_t s) { return (s == 3 || s == 4) ? 1 : (s == 5 || s == 6) ? 2 : 0; }

static void mc_cb(lv_event_t *e) {
    (void)e;
    for (int i = 0; i < 10; i++) s_acked[i] = (uint8_t)ui_lamp_state((uint16_t)(VF_ANN_PWR + i));
}

static void tab_cb(lv_event_t *e);

static const struct { const char *name; uint16_t field; const char *action; } TILES[12] = {
    {"Cpld", VF_IFCS_COUPLED, "v_ifcs_vector_decoupling_toggle"},
    {"ESP", VF_IFCS_ESP, "v_ifcs_toggle_esp"},
    {"Grav", VF_IFCS_GRAVCOMP, "v_ifcs_gravity_compensation_toggle"},
    {"G-safe", VF_IFCS_GSAFE, "v_ifcs_toggle_gforce_safety"},
    {"Cruise", VF_IFCS_CRUISE, ""},
    {"Limit", VF_IFCS_LIMITER, "v_ifcs_speed_limiter_toggle"},
    {"Prox", VF_IFCS_PROX, "v_ifcs_proximity_assist_toggle"},
    {"P land", VF_IFCS_PROX_LAND, ""},
    {"Stab", VF_IFCS_STABILITY, "v_ifcs_stability_toggle"},
    {"Core", VF_IFCS_CORE, "v_ifcs_core_toggle"},
    {"Wind", VF_IFCS_WIND, "v_ifcs_wind_compensation_toggle"},
    {"Cmd", VF_IFCS_COMMAND, "v_ifcs_command_toggle"},
};

static void grid_btn_size(lv_obj_t *b, int cols, int h) {
    int w = (g_w - UI_PAD * 2 - (cols - 1) * UI_PAD) / cols;
    lv_obj_set_size(b, w, h);
}

static void theme_cb(lv_event_t *e) {
    g_settings.theme = (uint8_t)(intptr_t)lv_event_get_user_data(e);
    ui_save_settings();
}

static void night_cb(lv_event_t *e) {
    lv_obj_t *sw = lv_event_get_current_target(e);
    g_settings.night_auto = lv_obj_has_state(sw, LV_STATE_CHECKED);
    ui_save_settings();
}

static bool short_screen(void) { return g_h < 400; }

static void build_tab(void) {
    lv_obj_clean(s_tab_area);
    lv_obj_set_flex_flow(s_tab_area, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(s_tab_area, UI_PAD, 0);
    lv_obj_set_style_pad_column(s_tab_area, UI_PAD, 0);
    lv_obj_set_flex_align(s_tab_area, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    // Short screens (the 2.8" button box) give the lamps a tab of their own.
    bool lamps = short_screen() ? s_tab == 3 : s_tab != 2;
    if (lamps) lv_obj_remove_flag(s_lamp_grid, LV_OBJ_FLAG_HIDDEN);
    else lv_obj_add_flag(s_lamp_grid, LV_OBJ_FLAG_HIDDEN);
    lv_obj_update_layout(lv_obj_get_parent(s_tab_area));
    int h = lv_obj_get_content_height(s_tab_area);

    if (s_tab == 0) {
        bool big = (T->flags & VT_FLAG_BIG) != 0 || g_w < 300;  // narrow screens: two across
        int cols = big ? 2 : 4;
        int rows = big ? 5 : 3;
        int bh = (h - (rows - 1) * UI_PAD) / rows;
        if (bh > 44) bh = 44;
        struct { const char *t, *a; ui_state_fn st; } b[] = {
            {"Power", "v_power_toggle", st_pwr_all}, {"Shields", "v_power_toggle_shields", st_pwr_shields},
            {"Thrust", "v_power_toggle_thrusters", st_pwr_engines}, {"WPN", "v_power_toggle_weapons", st_pwr_weapons},
            {"Gear", "v_toggle_landing_system", st_gear}, {"Lights", "v_lights", st_lights},
            {"Doors", "v_toggle_all_doors", st_doors}, {"NAV/SCM", "v_master_mode_cycle", st_scm},
        };
        for (int i = 0; i < 8; i++) grid_btn_size(ui_action_btn(s_tab_area, b[i].t, b[i].a, b[i].st, BTN_TAP), cols, bh);
        lv_obj_t *qt = ui_action_btn(s_tab_area, "Quantum engage", "v_toggle_qdrive_engagement", st_qt, BTN_TAP);
        grid_btn_size(qt, 1, bh);
    } else if (s_tab == 1) {
        int th = (h - 2 * UI_PAD) / 3;
        int tw = (g_w - UI_PAD * 2 - 3 * UI_PAD) / 4;
        for (int i = 0; i < 12; i++) ui_tile(s_tab_area, TILES[i].name, TILES[i].action, TILES[i].field, tw, th);
    } else if (s_tab == 2) {
        lv_obj_add_flag(s_tab_area, LV_OBJ_FLAG_SCROLLABLE);
        int bh = 30;
        char v[64];
        snprintf(v, sizeof v, "StarScreen %s  |  %s", VMFD_FW_VERSION, vmfd_board_id());
        lv_obj_t *ver = ui_label(s_tab_area, F.body, T->accent, v);
        lv_obj_set_width(ver, LV_PCT(100));
        // What this panel is for: the main panel's pages, these lamps and switches, or a button box.
        lv_obj_t *role = ui_nav_btn(s_tab_area, LV_SYMBOL_SETTINGS "  Use this panel as...", ui_role_menu_cb, NULL, false);
        grid_btn_size(role, 1, bh);
        lv_obj_t *a = ui_nav_btn(s_tab_area, "AUTO (by maker)", theme_cb, (void *)(intptr_t)0, g_settings.theme == 0);
        grid_btn_size(a, 1, bh);
        for (int i = 0; i < VMFD_THEME_COUNT; i++) {
            if (i == vmfd_user_theme_index() && !vmfd_user_theme_ready()) continue;
            lv_obj_t *t = ui_nav_btn(s_tab_area, vmfd_theme_at(i)->name, theme_cb, (void *)(intptr_t)(i + 1), g_settings.theme == i + 1);
            grid_btn_size(t, 2, bh);
            lv_label_set_long_mode(lv_obj_get_child(t, 0), LV_LABEL_LONG_DOT);
            lv_obj_set_width(lv_obj_get_child(t, 0), LV_PCT(95));
        }
        lv_obj_t *r = ui_row(s_tab_area, 8);
        lv_obj_t *sw = lv_switch_create(r);
        lv_obj_set_size(sw, 44, 24);
        lv_obj_set_style_bg_color(sw, C(T->panel2), 0);
        lv_obj_set_style_bg_color(sw, C(T->accent), LV_PART_INDICATOR | LV_STATE_CHECKED);
        if (g_settings.night_auto) lv_obj_add_state(sw, LV_STATE_CHECKED);
        lv_obj_add_event_cb(sw, night_cb, LV_EVENT_VALUE_CHANGED, NULL);
        ui_label(r, F.body, T->text, "Night red with NV");
    }
    // Tab buttons.
    lv_obj_clean(s_tabs);
    static const char *names[4] = {"SYS", "IFCS", "SET", "LAMP"};
    static const int order_short[4] = {3, 0, 1, 2}, order[3] = {0, 1, 2};
    int n = short_screen() ? 4 : 3;
    for (int k = 0; k < n; k++) {
        int i = short_screen() ? order_short[k] : order[k];
        lv_obj_t *b = ui_nav_btn(s_tabs, names[i], tab_cb, (void *)(intptr_t)i, i == s_tab);
        lv_obj_set_height(b, LV_PCT(100));
        lv_obj_set_flex_grow(b, 1);
    }
}

static void tab_cb(lv_event_t *e) {
    s_tab = (int)(intptr_t)lv_event_get_user_data(e);
    build_tab();
}

void panel_build(lv_obj_t *scr) {
    int pad = UI_PAD;
    static bool first = true;
    if (first && short_screen()) s_tab = 3;  // the lamps first
    first = false;
    lv_obj_set_flex_flow(scr, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_all(scr, pad, 0);
    lv_obj_set_style_pad_row(scr, pad, 0);

    lv_obj_t *top = ui_row(scr, 6);
    lv_obj_set_height(top, 30);
    s_badge = ui_chip(top, "----");
    ui_chip_set(s_badge, NULL, SEV_OK);
    s_name = ui_label(top, F.body, T->text, "");
    lv_obj_set_flex_grow(s_name, 1);
    lv_label_set_long_mode(s_name, LV_LABEL_LONG_DOT);
    s_link = ui_chip(top, "LINK");

    s_mc = lv_button_create(scr);
    lv_obj_set_size(s_mc, LV_PCT(100), 52);
    lv_obj_set_style_shadow_width(s_mc, 0, 0);
    lv_obj_set_style_radius(s_mc, T->frame == VT_FRAME_ELBOW ? LV_RADIUS_CIRCLE : T->radius, 0);
    lv_obj_set_style_border_width(s_mc, 2, 0);
    // What it says: no cautions; which lights are on (tap to acknowledge); or acknowledged.
    lv_obj_set_flex_flow(s_mc, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(s_mc, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_all(s_mc, 2, 0);
    lv_obj_set_style_pad_row(s_mc, 0, 0);
    s_mc_label = ui_label(s_mc, F.value, T->lamp_off_text, ui_up("No cautions"));
    lv_label_set_long_mode(s_mc_label, LV_LABEL_LONG_DOT);
    lv_obj_set_width(s_mc_label, LV_PCT(100));
    lv_obj_set_style_text_align(s_mc_label, LV_TEXT_ALIGN_CENTER, 0);
    s_mc_sub = ui_label(s_mc, F.small, T->lamp_off_text, "");
    lv_obj_add_event_cb(s_mc, mc_cb, LV_EVENT_CLICKED, NULL);

    s_lamp_grid = ui_box(scr);
    lv_obj_set_size(s_lamp_grid, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(s_lamp_grid, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(s_lamp_grid, pad, 0);
    lv_obj_set_style_pad_column(s_lamp_grid, pad, 0);
    int lw = (g_w - pad * 3) / 2;
    for (int i = 0; i < 10; i++) s_lamps[i] = ui_lamp(s_lamp_grid, LAMP_NAMES[i], (uint16_t)(VF_ANN_PWR + i), lw, 32);

    s_tab_area = ui_box(scr);
    lv_obj_set_width(s_tab_area, LV_PCT(100));
    lv_obj_set_flex_grow(s_tab_area, 1);

    s_tabs = ui_row(scr, pad);
    lv_obj_set_height(s_tabs, 40);
    build_tab();
}

void panel_update(void) {
    const char *code = vmfd_get_s(VF_VEH_MAKER_CODE);
    const char *name = vmfd_get_s(VF_VEH_NAME);
    ui_set_text(lv_obj_get_child(s_badge, 0), code ? code : (vmfd_b(VF_VEH_PRESENT) ? "VEH" : vmfd_i(VF_LOCOMOTION, 0) == 2 ? "EVA" : "ON FOOT"));
    ui_set_text(s_name, name ? ui_up(name) : "");
    vmfd_link_t link = vmfd_link();
    ui_chip_set(s_link, link == VMFD_LINK_LIVE ? "LIVE" : link == VMFD_LINK_NO_BRIDGE ? "NO BRIDGE" : link == VMFD_LINK_NO_GAME ? "NO GAME" : link == VMFD_LINK_STALE ? "STALE" : link == VMFD_LINK_REJECTED ? "PASS?" : "CONNECT",
                link == VMFD_LINK_LIVE ? SEV_GOOD : link == VMFD_LINK_NO_BRIDGE || link == VMFD_LINK_REJECTED ? SEV_WARNING : SEV_CAUTION);

    int worst = 0, on = 0;
    char lit[64] = "", ackd[64] = "";
    // The game's lights blink to major for a moment as systems switch: a light counts for the
    // master caution once it has held its level for a second.
    static uint8_t held_lv[10];
    static uint32_t held_since[10];
    uint32_t now_ms = vmfd_millis();
    for (int i = 0; i < 10; i++) {
        if (!lv_obj_has_flag(s_lamp_grid, LV_OBJ_FLAG_HIDDEN)) ui_lamp_update(s_lamps[i]);
        int32_t s = ui_lamp_state((uint16_t)(VF_ANN_PWR + i));
        int raw = lamp_level(s);
        if (raw != held_lv[i]) { held_lv[i] = (uint8_t)raw; held_since[i] = now_ms; }
        int lv = (raw == 0 || now_ms - held_since[i] >= 1000) ? raw : 0;
        if (lv == 0) s_acked[i] = 0;
        if (lv == 0) continue;
        on = on > lv ? on : lv;
        bool new_one = lamp_level(s_acked[i]) < lv;
        char *dst = new_one ? lit : ackd;
        size_t n = strlen(dst);
        snprintf(dst + n, 64 - n, "%s%s", n ? ", " : "", LAMP_NAMES[i]);
        if (new_one && lv > worst) worst = lv;
    }
    bool blink = (vmfd_millis() / 400) % 2 == 0;
    uint32_t bg = T->lamp_off, fg = T->lamp_off_text, border = T->line;
    if (worst && blink) {
        bg = worst == 2 ? T->warning : T->caution;
        fg = worst == 2 ? T->on_warning : T->on_caution;
        border = bg;
    } else if (worst) {
        border = worst == 2 ? T->warning : T->caution;
        fg = border;
    } else if (on) {
        border = on == 2 ? T->warning : T->caution;   // acknowledged, still on: an outline only
    }
    lv_obj_set_style_bg_color(s_mc, C(bg), 0);
    lv_obj_set_style_bg_opa(s_mc, LV_OPA_COVER, 0);
    lv_obj_set_style_border_color(s_mc, C(border), 0);
    char t[96];
    if (worst) snprintf(t, sizeof t, "%s: %s", worst == 2 ? "Warning" : "Caution", lit);
    else if (on) snprintf(t, sizeof t, "Acknowledged: %s", ackd);
    else snprintf(t, sizeof t, "No cautions");
    ui_set_text(s_mc_label, ui_up(t));
    ui_set_color(s_mc_label, fg);
    ui_set_text(s_mc_sub, worst ? "tap to acknowledge" : "");
    ui_set_color(s_mc_sub, fg);
    if (worst) lv_obj_remove_flag(s_mc_sub, LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(s_mc_sub, LV_OBJ_FLAG_HIDDEN);

    for (uint32_t i = 0; i < lv_obj_get_child_count(s_tab_area); i++) {
        lv_obj_t *b = lv_obj_get_child(s_tab_area, (int32_t)i);
        if (!lv_obj_check_type(b, &lv_button_class)) continue;
        if (s_tab == 0) ui_action_btn_update(b);
        else if (s_tab == 1) ui_tile_update(b);
    }
}

// Simulator: show tab i (0 SYS, 1 IFCS, 2 SET, 3 lamps on short screens).
void vmfd_ui_panel_tab(int i) {
    s_tab = i;
    if (s_tab_area) build_tab();
}
