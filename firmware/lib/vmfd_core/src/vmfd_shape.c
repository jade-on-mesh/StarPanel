// Non-rectangular widgets: an object keeps its normal styles (bg colour and opacity, border colour
// and width) but is drawn as a parallelogram, capsule or cut-corner outline instead of a rectangle.
#include "vmfd_ui_int.h"

static int shape_points(int shape, const lv_area_t *a, float inset, lv_point_precise_t *p) {
    float x1 = a->x1 + inset, y1 = a->y1 + inset, x2 = a->x2 - inset, y2 = a->y2 - inset;
    float h = y2 - y1;
    switch (shape) {
        case VT_SHAPE_SLANT: {
            float k = h * 0.36f;
            p[0].x = x1 + k; p[0].y = y1;
            p[1].x = x2;     p[1].y = y1;
            p[2].x = x2 - k; p[2].y = y2;
            p[3].x = x1;     p[3].y = y2;
            return 4;
        }
        case VT_SHAPE_CAPSULE: {
            float k = h * 0.5f;
            p[0].x = x1 + k; p[0].y = y1;
            p[1].x = x2 - k; p[1].y = y1;
            p[2].x = x2;     p[2].y = y1 + h / 2;
            p[3].x = x2 - k; p[3].y = y2;
            p[4].x = x1 + k; p[4].y = y2;
            p[5].x = x1;     p[5].y = y1 + h / 2;
            return 6;
        }
        case UI_SHAPE_SCREEN: {
            float c = h * 0.06f + 10;
            p[0].x = x1 + c; p[0].y = y1;
            p[1].x = x2 - c; p[1].y = y1;
            p[2].x = x2;     p[2].y = y1 + c;
            p[3].x = x2;     p[3].y = y2;
            p[4].x = x1;     p[4].y = y2;
            p[5].x = x1;     p[5].y = y1 + c;
            return 6;
        }
        default:
            return 0;
    }
}

static void shape_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_current_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    int shape = (int)(intptr_t)lv_event_get_user_data(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int bw = lv_obj_get_style_border_width(o, LV_PART_MAIN);
    lv_point_precise_t p[8];
    int n = shape_points(shape, &a, bw / 2.0f, p);
    if (n < 3) return;

    lv_opa_t opa = lv_obj_get_style_bg_opa(o, LV_PART_MAIN);
    if (opa > LV_OPA_MIN) {
        lv_color_t col = lv_obj_get_style_bg_color(o, LV_PART_MAIN);
        lv_draw_triangle_dsc_t t;
        lv_draw_triangle_dsc_init(&t);
        t.bg_color = col;
        t.bg_opa = opa;
        if (shape == VT_SHAPE_SLANT || shape == VT_SHAPE_CAPSULE) {
            // A rectangle with a triangle at each end: no anti-aliased seams through the middle.
            int x1 = a.x1, x2 = a.x2, y1 = a.y1, y2 = a.y2;
            int h = y2 - y1, k = shape == VT_SHAPE_SLANT ? (int)(h * 0.36f + 0.5f) : h / 2;
            float ym = (y1 + y2) / 2.0f;
            lv_area_t mid = {x1 + k, y1, x2 - k, y2};
            if (mid.x2 >= mid.x1) {
                lv_draw_rect_dsc_t r;
                lv_draw_rect_dsc_init(&r);
                r.bg_color = col;
                r.bg_opa = opa;
                r.radius = 0;
                lv_draw_rect(layer, &r, &mid);
            }
            if (shape == VT_SHAPE_SLANT) {
                t.p[0].x = x1;         t.p[0].y = y2 + 1;
                t.p[1].x = x1 + k + 1; t.p[1].y = y1;
                t.p[2].x = x1 + k + 1; t.p[2].y = y2 + 1;
                lv_draw_triangle(layer, &t);
                t.p[0].x = x2 - k - 1; t.p[0].y = y1;
                t.p[1].x = x2 + 1;     t.p[1].y = y1;
                t.p[2].x = x2 - k - 1; t.p[2].y = y2 + 1;
                lv_draw_triangle(layer, &t);
            } else {
                t.p[0].x = x1;         t.p[0].y = ym;
                t.p[1].x = x1 + k + 1; t.p[1].y = y1;
                t.p[2].x = x1 + k + 1; t.p[2].y = y2 + 1;
                lv_draw_triangle(layer, &t);
                t.p[0].x = x2 - k - 1; t.p[0].y = y1;
                t.p[1].x = x2 + 1;     t.p[1].y = ym;
                t.p[2].x = x2 - k - 1; t.p[2].y = y2 + 1;
                lv_draw_triangle(layer, &t);
            }
        } else {
            for (int i = 1; i + 1 < n; i++) {
                t.p[0] = p[0];
                t.p[1] = p[i];
                t.p[2] = p[i + 1];
                lv_draw_triangle(layer, &t);
            }
        }
    }
    lv_opa_t bopa = lv_obj_get_style_border_opa(o, LV_PART_MAIN);
    if (bw > 0 && bopa > LV_OPA_MIN) {
        lv_draw_line_dsc_t l;
        lv_draw_line_dsc_init(&l);
        l.color = lv_obj_get_style_border_color(o, LV_PART_MAIN);
        l.width = bw;
        l.opa = bopa;
        l.round_start = 1;
        l.round_end = 1;
        for (int i = 0; i < n; i++) {
            l.p1 = p[i];
            l.p2 = p[(i + 1) % n];
            lv_draw_line(layer, &l);
        }
    }
    lv_event_stop_processing(e);
}

static void shape_cover_cb(lv_event_t *e) {
    lv_event_set_cover_res(e, LV_COVER_RES_NOT_COVER);
    lv_event_stop_processing(e);
}

void ui_shape(lv_obj_t *o, int shape) {
    if (!o) return;
    while (lv_obj_remove_event_cb(o, shape_draw_cb)) {}
    while (lv_obj_remove_event_cb(o, shape_cover_cb)) {}
    if (shape == VT_SHAPE_RECT) return;
    lv_obj_add_event_cb(o, shape_draw_cb, (lv_event_code_t)(LV_EVENT_DRAW_MAIN | LV_EVENT_PREPROCESS), (void *)(intptr_t)shape);
    lv_obj_add_event_cb(o, shape_cover_cb, (lv_event_code_t)(LV_EVENT_COVER_CHECK | LV_EVENT_PREPROCESS), NULL);
    lv_obj_set_style_shadow_width(o, 0, 0);
}
