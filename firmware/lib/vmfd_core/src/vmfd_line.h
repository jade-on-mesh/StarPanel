// Every line the firmware draws goes through here. LVGL 9.2 (with float coordinates) decides between
// its flat, upright and slanted line code on the unrounded ends, then rounds them: two ends under a
// pixel apart pass as slanted and then divide by zero (a panel reboot, seen when a ship transformed).
// Here the ends are rounded first, and a line that rounds to a point, or has an end that isn't a
// finite on-screen-ish number, isn't drawn.
#pragma once
#include <math.h>
#include "lvgl.h"

static inline void vmfd_draw_line_safe(lv_layer_t *layer, lv_draw_line_dsc_t *d) {
    float c[4] = {(float)d->p1.x, (float)d->p1.y, (float)d->p2.x, (float)d->p2.y};
    for (int i = 0; i < 4; i++) {
        if (!isfinite(c[i]) || c[i] > 16000.0f || c[i] < -16000.0f) return;
        c[i] = roundf(c[i]);
    }
    if (c[0] == c[2] && c[1] == c[3]) return;
    lv_value_precise_t p1x = d->p1.x, p1y = d->p1.y, p2x = d->p2.x, p2y = d->p2.y;
    d->p1.x = (lv_value_precise_t)c[0]; d->p1.y = (lv_value_precise_t)c[1];
    d->p2.x = (lv_value_precise_t)c[2]; d->p2.y = (lv_value_precise_t)c[3];
    lv_draw_line(layer, d);
    d->p1.x = p1x; d->p1.y = p1y; d->p2.x = p2x; d->p2.y = p2y;
}
#define lv_draw_line(layer, dsc) vmfd_draw_line_safe((layer), (dsc))
