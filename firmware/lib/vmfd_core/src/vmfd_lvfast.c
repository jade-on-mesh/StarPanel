// Redraw only what changed. LVGL redraws an object whenever one of its styles is set or a flag is
// added or removed, even when the value is the same as before, and the panel's pages refresh
// their colours, lamps and visibility on every update. Measured in the simulator (--perf), that
// redrew most of the screen on every frame, which is what made the panels feel slow.
//
// These wrap LVGL's own functions (every build links with
//   -Wl,--wrap=lv_obj_set_local_style_prop -Wl,--wrap=lv_obj_add_flag -Wl,--wrap=lv_obj_remove_flag)
// and skip the call when it would change nothing, so every page benefits without each call site
// having to check.
#include "lvgl.h"

void __real_lv_obj_set_local_style_prop(lv_obj_t *obj, lv_style_prop_t prop, lv_style_value_t value, lv_style_selector_t selector);
void __real_lv_obj_add_flag(lv_obj_t *obj, lv_obj_flag_t f);
void __real_lv_obj_remove_flag(lv_obj_t *obj, lv_obj_flag_t f);

static bool is_color_prop(lv_style_prop_t p) {
    switch (p) {
        case LV_STYLE_BG_COLOR:
        case LV_STYLE_BG_GRAD_COLOR:
        case LV_STYLE_BG_IMAGE_RECOLOR:
        case LV_STYLE_BORDER_COLOR:
        case LV_STYLE_OUTLINE_COLOR:
        case LV_STYLE_SHADOW_COLOR:
        case LV_STYLE_IMAGE_RECOLOR:
        case LV_STYLE_LINE_COLOR:
        case LV_STYLE_ARC_COLOR:
        case LV_STYLE_TEXT_COLOR:
            return true;
        default:
            return false;
    }
}

static bool is_pointer_prop(lv_style_prop_t p) {
    switch (p) {
        case LV_STYLE_TEXT_FONT:
        case LV_STYLE_BG_IMAGE_SRC:
        case LV_STYLE_ARC_IMAGE_SRC:
        case LV_STYLE_BG_GRAD:
        case LV_STYLE_ANIM:
        case LV_STYLE_TRANSITION:
        case LV_STYLE_COLOR_FILTER_DSC:
        case LV_STYLE_BITMAP_MASK_SRC:
            return true;
        default:
            return false;
    }
}

void __wrap_lv_obj_set_local_style_prop(lv_obj_t *obj, lv_style_prop_t prop, lv_style_value_t value, lv_style_selector_t selector) {
    lv_style_value_t cur;
    if (obj && lv_obj_get_local_style_prop(obj, prop, &cur, selector) == LV_STYLE_RES_FOUND) {
        bool same = is_color_prop(prop) ? lv_color_eq(cur.color, value.color)
                  : is_pointer_prop(prop) ? cur.ptr == value.ptr
                  : cur.num == value.num;
        if (same) return;
    }
    __real_lv_obj_set_local_style_prop(obj, prop, value, selector);
}

void __wrap_lv_obj_add_flag(lv_obj_t *obj, lv_obj_flag_t f) {
    if (obj && lv_obj_has_flag(obj, f)) return;  // already set
    __real_lv_obj_add_flag(obj, f);
}

void __wrap_lv_obj_remove_flag(lv_obj_t *obj, lv_obj_flag_t f) {
    if (obj && !lv_obj_has_flag_any(obj, f)) return;  // already clear
    __real_lv_obj_remove_flag(obj, f);
}
