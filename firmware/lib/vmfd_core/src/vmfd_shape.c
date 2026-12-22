// Non-rectangular widgets: an object keeps its normal styles (bg colour and opacity, border colour
// and width) but is drawn as a parallelogram, capsule or cut-corner outline instead of a rectangle.
#include "vmfd_ui_int.h"
#include "vmfd_line.h"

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
        case VT_SHAPE_TAB_L: {
            float k = h * 0.55f;
            p[0].x = x1;     p[0].y = y1;
            p[1].x = x2 - k; p[1].y = y1;
            p[2].x = x2;     p[2].y = y2;
            p[3].x = x1 + k; p[3].y = y2;
            return 4;
        }
        case VT_SHAPE_TAB_R: {
            float k = h * 0.55f;
            p[0].x = x1 + k; p[0].y = y1;
            p[1].x = x2;     p[1].y = y1;
            p[2].x = x2 - k; p[2].y = y2;
            p[3].x = x1;     p[3].y = y2;
            return 4;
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
        if (shape == VT_SHAPE_TAB_L) {
            int x1 = a.x1, x2 = a.x2, y1 = a.y1, y2 = a.y2;
            int k = (int)((y2 - y1) * 0.55f + 0.5f);
            lv_area_t mid = {x1 + k, y1, x2 - k, y2};
            if (mid.x2 >= mid.x1) {
                lv_draw_rect_dsc_t r;
                lv_draw_rect_dsc_init(&r);
                r.bg_color = col;
                r.bg_opa = opa;
                lv_draw_rect(layer, &r, &mid);
            }
            t.p[0].x = x1;         t.p[0].y = y1;
            t.p[1].x = x1 + k + 1; t.p[1].y = y1;
            t.p[2].x = x1 + k + 1; t.p[2].y = y2 + 1;
            lv_draw_triangle(layer, &t);
            t.p[0].x = x2 - k - 1; t.p[0].y = y1;
            t.p[1].x = x2 + 1;     t.p[1].y = y2 + 1;
            t.p[2].x = x2 - k - 1; t.p[2].y = y2 + 1;
            lv_draw_triangle(layer, &t);
        } else if (shape == VT_SHAPE_SLANT || shape == VT_SHAPE_CAPSULE || shape == VT_SHAPE_TAB_R) {
            // A rectangle with a triangle at each end: no anti-aliased seams through the middle.
            int x1 = a.x1, x2 = a.x2, y1 = a.y1, y2 = a.y2;
            int h = y2 - y1, k = shape == VT_SHAPE_SLANT ? (int)(h * 0.36f + 0.5f) : shape == VT_SHAPE_TAB_R ? (int)(h * 0.55f + 0.5f) : h / 2;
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
            if (shape == VT_SHAPE_SLANT || shape == VT_SHAPE_TAB_R) {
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
        l.round_start = 1;
        l.round_end = 1;
        bool glass = T && T->frame == VT_FRAME_GLASS;
        bool tab = shape == VT_SHAPE_TAB_L || shape == VT_SHAPE_TAB_R;
        int passes = glass ? 2 : 1;
        for (int pass = 0; pass < passes; pass++) {
            // Glass themes get a soft glow under each line, like the cockpit's bloom.
            l.width = (glass && pass == 0) ? bw + 4 : bw;
            l.opa = (glass && pass == 0) ? (lv_opa_t)(bopa / 5) : bopa;
            for (int i = 0; i < n; i++) {
                if (tab && ((shape == VT_SHAPE_TAB_L && i == 2) || (shape == VT_SHAPE_TAB_R && i == 2))) continue;
                l.p1 = p[i];
                l.p2 = p[(i + 1) % n];
                lv_draw_line(layer, &l);
            }
            if (tab) {
                // The foot: the bottom edge runs on toward the next tab.
                float k = (a.y2 - a.y1) * 0.55f;
                if (shape == VT_SHAPE_TAB_L) { l.p1 = p[3]; l.p2 = p[2]; l.p2.x += k * 0.7f; }
                else { l.p1 = p[3]; l.p1.x -= k * 0.7f; l.p2 = p[2]; }
                lv_draw_line(layer, &l);
            }
        }
        if (tab || shape == VT_SHAPE_CAPSULE) {
            // A faint second outline just inside the first.
            lv_point_precise_t q[8];
            float cx = 0, cy = 0;
            for (int i = 0; i < n; i++) { cx += p[i].x; cy += p[i].y; }
            cx /= n; cy /= n;
            for (int i = 0; i < n; i++) {
                q[i].x = p[i].x + (p[i].x < cx ? 3 : -3);
                q[i].y = p[i].y + (p[i].y < cy ? 3 : p[i].y > cy ? -3 : 0);
            }
            l.width = 1;
            l.opa = (lv_opa_t)(bopa * 2 / 5);
            for (int i = 0; i < n; i++) {
                l.p1 = q[i];
                l.p2 = q[(i + 1) % n];
                lv_draw_line(layer, &l);
            }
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
    if (shape == VT_SHAPE_PILL) {
        lv_obj_set_style_radius(o, LV_RADIUS_CIRCLE, 0);
        return;
    }
    lv_obj_add_event_cb(o, shape_draw_cb, (lv_event_code_t)(LV_EVENT_DRAW_MAIN | LV_EVENT_PREPROCESS), (void *)(intptr_t)shape);
    lv_obj_add_event_cb(o, shape_cover_cb, (lv_event_code_t)(LV_EVENT_COVER_CHECK | LV_EVENT_PREPROCESS), NULL);
    lv_obj_set_style_shadow_width(o, 0, 0);
}
