// Single-switch scanning: a highlight steps through the controls on the screen by itself, and one
// press anywhere on the panel chooses the highlighted one. Turned on from the app (Accessibility).
//
// Controls are found afresh at every step (pages are rebuilt, popups come and go), so no pointer
// to an object is kept that could outlive it: the last highlighted one is only compared with the
// controls found now, and only touched again if it is still among them.

#include "vmfd_ui_int.h"

#define SCAN_MAX 64

static lv_timer_t *s_timer;
static lv_obj_t *s_catch;      // full-screen catcher on the top layer: a press chooses
static lv_obj_t *s_ring;       // the highlight
static lv_obj_t *s_lit;        // the highlighted control (compared, never used unless found again)
static int s_idx = -1;

static int s_n;
static lv_obj_t *s_found[SCAN_MAX];

static bool visible_on_screen(lv_obj_t *o) {
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    return a.x2 > 0 && a.y2 > 0 && a.x1 < g_w && a.y1 < g_h && lv_area_get_width(&a) >= 24 && lv_area_get_height(&a) >= 18;
}

// A control: something you can tap that does something (it has handlers) and is on the screen.
static void collect(lv_obj_t *o) {
    if (s_n >= SCAN_MAX || o == s_catch || o == s_ring || lv_obj_has_flag(o, LV_OBJ_FLAG_HIDDEN)) return;
    if (lv_obj_has_flag(o, LV_OBJ_FLAG_CLICKABLE) && lv_obj_get_event_count(o) > 0 && !lv_obj_check_type(o, &lv_label_class) && visible_on_screen(o)) {
        s_found[s_n++] = o;
        return;   // its children belong to it
    }
    uint32_t k = lv_obj_get_child_count(o);
    for (uint32_t i = 0; i < k; i++) collect(lv_obj_get_child(o, i));
}

static void find_controls(void) {
    s_n = 0;
    // A popup on the top layer takes the scan to itself.
    lv_obj_t *top = lv_layer_top();
    uint32_t k = lv_obj_get_child_count(top);
    for (uint32_t i = 0; i < k; i++) collect(lv_obj_get_child(top, i));
    if (s_n == 0) collect(lv_screen_active());
}

static int found_at(lv_obj_t *o) {
    for (int i = 0; i < s_n; i++) if (s_found[i] == o) return i;
    return -1;
}

// The highlight is a ring of its own on the top layer, over the control: nothing on the control
// changes, and no container can clip it.
static void light(lv_obj_t *o, bool on) {
    if (!s_ring) return;
    if (!on || !o) { lv_obj_add_flag(s_ring, LV_OBJ_FLAG_HIDDEN); return; }
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int pad = 4;
    lv_obj_set_pos(s_ring, a.x1 - pad, a.y1 - pad);
    lv_obj_set_size(s_ring, lv_area_get_width(&a) + 2 * pad, lv_area_get_height(&a) + 2 * pad);
    lv_obj_set_style_border_color(s_ring, lv_color_hex(T->caution), 0);
    lv_obj_remove_flag(s_ring, LV_OBJ_FLAG_HIDDEN);
    lv_obj_move_foreground(s_ring);
}

static void step_cb(lv_timer_t *t) {
    (void)t;
    if (s_timer) lv_timer_set_period(s_timer, g_scan_ms);
    if (s_catch) lv_obj_move_foreground(s_catch);   // above any popup opened since
    find_controls();
    int was = found_at(s_lit);
    if (s_n == 0) { light(NULL, false); s_lit = NULL; s_idx = -1; return; }
    s_idx = was >= 0 ? (was + 1) % s_n : (s_idx + 1 >= s_n || s_idx < 0 ? 0 : s_idx + 1);
    s_lit = s_found[s_idx];
    lv_obj_scroll_to_view(s_lit, LV_ANIM_OFF);
    light(s_lit, true);
}

static void choose_cb(lv_event_t *e) {
    (void)e;
    find_controls();
    int at = found_at(s_lit);
    if (at < 0) return;
    lv_obj_t *o = s_lit;
    light(NULL, false);
    s_lit = NULL;
    s_idx = -1;   // start again from the first control (the page may change)
    if (s_timer) lv_timer_reset(s_timer);
    lv_obj_send_event(o, LV_EVENT_PRESSED, NULL);
    lv_obj_send_event(o, LV_EVENT_RELEASED, NULL);
    lv_obj_send_event(o, LV_EVENT_SHORT_CLICKED, NULL);
    lv_obj_send_event(o, LV_EVENT_CLICKED, NULL);
}

void ui_scan_set(bool on) {
    if (on && !s_timer) {
        s_catch = lv_obj_create(lv_layer_top());
        lv_obj_remove_style_all(s_catch);
        lv_obj_set_size(s_catch, g_w, g_h);
        lv_obj_set_pos(s_catch, 0, 0);
        lv_obj_add_flag(s_catch, LV_OBJ_FLAG_CLICKABLE);
        lv_obj_remove_flag(s_catch, LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_add_event_cb(s_catch, choose_cb, LV_EVENT_CLICKED, NULL);
        s_ring = lv_obj_create(lv_layer_top());
        lv_obj_remove_style_all(s_ring);
        lv_obj_set_style_border_width(s_ring, 4, 0);
        lv_obj_set_style_border_opa(s_ring, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(s_ring, T->radius + 4, 0);
        lv_obj_remove_flag(s_ring, LV_OBJ_FLAG_CLICKABLE);
        lv_obj_add_flag(s_ring, LV_OBJ_FLAG_HIDDEN);
        s_lit = NULL;
        s_idx = -1;
        s_timer = lv_timer_create(step_cb, g_scan_ms, NULL);
    } else if (!on && s_timer) {
        lv_timer_delete(s_timer);
        s_timer = NULL;
        s_lit = NULL;
        if (s_catch) { lv_obj_delete(s_catch); s_catch = NULL; }
        if (s_ring) { lv_obj_delete(s_ring); s_ring = NULL; }
    }
}
