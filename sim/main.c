// VerseMFD desktop simulator: runs the real panel core under LVGL, fed by a byte stream the bridge
// recorded (--record-wire), and writes screenshots. Also runs the theme contrast check.
//
//   vmfd_sim --wire drak.wire --t 50 --layout mfd --w 800 --h 480 --theme all --page all --out shots/
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#include "lvgl.h"
#include "vmfd_core.h"
#include "vmfd_internal.h"
#include "vmfd_theme.h"

static uint32_t s_now;
static uint16_t *s_fb;
static int s_w, s_h;
static vmfd_settings_t s_settings;
static bool s_have_settings;

void vmfd_port_write(const uint8_t *d, size_t n) { (void)d; (void)n; }
uint32_t vmfd_millis(void) { return s_now; }
bool vmfd_board_load_settings(vmfd_settings_t *s) { if (s_have_settings) *s = s_settings; return s_have_settings; }
void vmfd_board_save_settings(const vmfd_settings_t *s) { s_settings = *s; s_have_settings = true; }
void vmfd_board_set_brightness(uint8_t pct) { (void)pct; }

static uint32_t tick_cb(void) { return s_now; }

static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    uint16_t *src = (uint16_t *)px;
    for (int y = a->y1; y <= a->y2; y++)
        for (int x = a->x1; x <= a->x2; x++) s_fb[y * s_w + x] = *src++;
    lv_display_flush_ready(disp);
}

static void write_ppm(const char *path) {
    FILE *f = fopen(path, "wb");
    if (!f) { perror(path); exit(1); }
    fprintf(f, "P6\n%d %d\n255\n", s_w, s_h);
    for (int i = 0; i < s_w * s_h; i++) {
        uint16_t c = s_fb[i];
        uint8_t rgb[3] = {(uint8_t)(((c >> 11) & 0x1F) * 255 / 31), (uint8_t)(((c >> 5) & 0x3F) * 255 / 63), (uint8_t)((c & 0x1F) * 255 / 31)};
        fwrite(rgb, 1, 3, f);
    }
    fclose(f);
}

// ---- Overflow check: anything drawn outside its parent's box, or text wider than its room ----
static int s_overflow, s_ov_count, s_scroll;

static bool scroll_first(lv_obj_t *o) {
    // Scroll the first scrolling list on the page by s_scroll pixels (to shoot what is below).
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) {
        lv_obj_t *c = lv_obj_get_child(o, (int32_t)i);
        if (lv_obj_has_flag(c, LV_OBJ_FLAG_SCROLLABLE) && lv_obj_get_scroll_bottom(c) > 0) { lv_obj_scroll_to_y(c, s_scroll, LV_ANIM_OFF); return true; }
        if (scroll_first(c)) return true;
    }
    return false;
}
static const char *s_ov_tag;

static const char *obj_text(lv_obj_t *o) {
    // The object's own label text, or its first child label's, to name it in the report.
    if (lv_obj_check_type(o, &lv_label_class)) return lv_label_get_text(o);
    for (uint32_t i = 0; i < lv_obj_get_child_count(o); i++) {
        lv_obj_t *c = lv_obj_get_child(o, (int32_t)i);
        if (lv_obj_check_type(c, &lv_label_class)) return lv_label_get_text(c);
    }
    return "";
}

static bool visible(lv_obj_t *o) {
    for (lv_obj_t *p = o; p; p = lv_obj_get_parent(p))
        if (lv_obj_has_flag(p, LV_OBJ_FLAG_HIDDEN) || lv_obj_get_style_opa(p, 0) == LV_OPA_TRANSP) return false;
    return true;
}

static void ov_report(const char *what, lv_obj_t *o, const lv_area_t *a, const lv_area_t *pa) {
    s_ov_count++;
    printf("  %s %s \"%s\" [%d,%d %dx%d] in [%d,%d %dx%d]\n", s_ov_tag, what, obj_text(o),
           (int)a->x1, (int)a->y1, (int)lv_area_get_width(a), (int)lv_area_get_height(a),
           (int)pa->x1, (int)pa->y1, (int)lv_area_get_width(pa), (int)lv_area_get_height(pa));
}

static bool in_scroller(lv_obj_t *o) {
    for (lv_obj_t *p = lv_obj_get_parent(o); p; p = lv_obj_get_parent(p))
        if (lv_obj_has_flag(p, LV_OBJ_FLAG_SCROLLABLE) &&
            (lv_obj_get_scroll_bottom(p) > 0 || lv_obj_get_scroll_top(p) > 0 || lv_obj_get_scroll_right(p) > 0 || lv_obj_get_scroll_left(p) > 0))
            return true;
    return false;
}

static void ov_walk(lv_obj_t *o, int depth) {
    uint32_t n = lv_obj_get_child_count(o);
    lv_area_t pa;
    lv_obj_get_coords(o, &pa);
    bool scroller = lv_obj_has_flag(o, LV_OBJ_FLAG_SCROLLABLE) &&
                    (lv_obj_get_scroll_bottom(o) > 0 || lv_obj_get_scroll_top(o) > 0 || lv_obj_get_scroll_right(o) > 0);
    for (uint32_t i = 0; i < n; i++) {
        lv_obj_t *c = lv_obj_get_child(o, (int32_t)i);
        if (!visible(c)) continue;
        lv_area_t a;
        lv_obj_get_coords(c, &a);
        if (lv_area_get_width(&a) <= 0 || lv_area_get_height(&a) <= 0) continue;
        if (in_scroller(c)) { ov_walk(c, depth + 1); continue; }
        lv_area_t box = a;
        if (lv_obj_check_type(c, &lv_label_class)) {
            // A label's visible ink: its text's width, and the letters' height rather than the
            // line box (capitals stand about 60% of it), centred in the label's box.
            const char *tx = lv_label_get_text(c);
            bool caps = true;
            for (const char *q = tx; *q; q++) if (*q >= 'a' && *q <= 'z') { caps = false; break; }
            const lv_font_t *lf = lv_obj_get_style_text_font(c, 0);
            int lh = lv_font_get_line_height(lf);
            lv_point_t ts;
            lv_text_get_size(&ts, tx, lf, lv_obj_get_style_text_letter_space(c, 0), lv_obj_get_style_text_line_space(c, 0), LV_COORD_MAX, LV_TEXT_FLAG_NONE);
            int ink_h = ts.y - (lh - lh * (caps ? 6 : 8) / 10), cy = (a.y1 + a.y2) / 2;
            int ink_w = lv_label_get_long_mode(c) == LV_LABEL_LONG_DOT || ts.x > lv_area_get_width(&a) ? lv_area_get_width(&a) : ts.x;
            lv_text_align_t al = lv_obj_get_style_text_align(c, 0);
            int x1 = al == LV_TEXT_ALIGN_CENTER ? (a.x1 + a.x2 - ink_w) / 2 : al == LV_TEXT_ALIGN_RIGHT ? a.x2 - ink_w + 1 : a.x1;
            a.x1 = x1; a.x2 = x1 + ink_w - 1;
            a.y1 = cy - ink_h / 2; a.y2 = cy + ink_h / 2;
        }
        // Out of the screen, anywhere in the tree.
        lv_area_t scr = {0, 0, s_w - 1, s_h - 1};
        if (a.x1 < -1 || a.y1 < -1 || a.x2 > s_w || a.y2 > s_h) ov_report("off-screen", c, &a, &scr);
        // Out of its parent (a scrolling list may hold rows out of view; those are fine).
        else if (depth > 0 && !scroller && (a.x1 < pa.x1 - 2 || a.y1 < pa.y1 - 2 || a.x2 > pa.x2 + 2 || a.y2 > pa.y2 + 2))
            ov_report("outside parent", c, &a, &pa);
        if (lv_obj_check_type(c, &lv_label_class)) {
            // Text wider than the label's own box: it is cut off or runs over its neighbours.
            const lv_font_t *f = lv_obj_get_style_text_font(c, 0);
            int ls = lv_obj_get_style_text_letter_space(c, 0);
            lv_point_t sz;
            lv_text_get_size(&sz, lv_label_get_text(c), f, ls, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
            int room = lv_area_get_width(&box) - lv_obj_get_style_pad_left(c, 0) - lv_obj_get_style_pad_right(c, 0);
            const char *lt = lv_label_get_text(c);
            bool wraps = lv_obj_get_style_width(c, 0) != LV_SIZE_CONTENT && lv_label_get_long_mode(c) == LV_LABEL_LONG_WRAP && (strchr(lt, ' ') || strchr(lt, '\n'));
            bool dots = lv_label_get_long_mode(c) == LV_LABEL_LONG_DOT;
            if (dots && s_overflow == 2 && sz.x > room + 2) printf("  %s ellipsis \"%s\" needs %d has %d\n", s_ov_tag, lt, (int)sz.x, room);
            if (wraps || dots) { /* wraps onto more lines, or ends in an ellipsis: both stay inside */ }
            else if (sz.x > room + 2 && strchr(lv_label_get_text(c), '\n') == NULL) ov_report("text too wide", c, &a, &a);
            // Text wider than the parent: it spills over the button or box it sits in.
            else if (depth > 0 && sz.x > lv_area_get_width(&pa) + 2) ov_report("text wider than parent", c, &a, &pa);

        }
        ov_walk(c, depth + 1);
    }
}

typedef struct { uint8_t *data; size_t len, pos; } wire_t;

static wire_t load(const char *path) {
    wire_t w = {0};
    FILE *f = fopen(path, "rb");
    if (!f) { perror(path); exit(1); }
    fseek(f, 0, SEEK_END);
    w.len = (size_t)ftell(f);
    fseek(f, 0, SEEK_SET);
    w.data = malloc(w.len);
    if (fread(w.data, 1, w.len, f) != w.len) { perror("read"); exit(1); }
    fclose(f);
    return w;
}

// Demo-flight time within the lap, from the demo's game clock.
static double demo_t(void) {
    int64_t gt;
    if (!vmfd_get_l(VF_GAME_TIME_MS, &gt)) return -1;
    double s = (double)(gt - 1797000000000LL) / 1000.0 - 0.05;
    return fmod(s, 100.0);
}

// Feeds chunks until the demo reaches lap time t (seconds). Returns false at end of file.
static bool play_until(wire_t *w, double t) {
    while (w->pos + 6 <= w->len) {
        uint32_t ts = (uint32_t)w->data[w->pos] | (uint32_t)w->data[w->pos + 1] << 8 | (uint32_t)w->data[w->pos + 2] << 16 | (uint32_t)w->data[w->pos + 3] << 24;
        uint16_t n = (uint16_t)(w->data[w->pos + 4] | w->data[w->pos + 5] << 8);
        if (w->pos + 6 + n > w->len) return false;
        s_now = 10000 + ts;
        vmfd_core_rx(w->data + w->pos + 6, n);
        w->pos += 6 + n;
        double dt = demo_t();
        if (dt >= t && dt < t + 5) return true;
    }
    return false;
}

static void settle(int frames) {
    for (int i = 0; i < frames; i++) {
        s_now += 60;
        vmfd_core_tick();
        lv_timer_handler();
    }
    lv_obj_invalidate(lv_screen_active());
    lv_refr_now(NULL);
}

int main(int argc, char **argv) {
    const char *wire_path = NULL, *out = "shots", *theme = "all", *page = "all", *layout = "mfd", *prefix = "";
    double t = 50;
    int w = 800, h = 480, link_test = 0, dead = 0, check_only = 0, map_view = 0;
    float hyaw = 0, hpitch = 52, hzoom = 1, mrot = 0, mtilt = 0.42f, mzoom = 1;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--wire")) wire_path = argv[++i];
        else if (!strcmp(argv[i], "--t")) t = atof(argv[++i]);
        else if (!strcmp(argv[i], "--w")) w = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--h")) h = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--theme")) theme = argv[++i];
        else if (!strcmp(argv[i], "--page")) page = argv[++i];
        else if (!strcmp(argv[i], "--layout")) layout = argv[++i];
        else if (!strcmp(argv[i], "--out")) out = argv[++i];
        else if (!strcmp(argv[i], "--prefix")) prefix = argv[++i];
        else if (!strcmp(argv[i], "--no-bridge")) link_test = 1;
        else if (!strcmp(argv[i], "--dead")) dead = 1;
        else if (!strcmp(argv[i], "--map-view") && i + 1 < argc) map_view = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--holo") && i + 3 < argc) { hyaw = atof(argv[++i]); hpitch = atof(argv[++i]); hzoom = atof(argv[++i]); }
        else if (!strcmp(argv[i], "--map-camera") && i + 3 < argc) { mrot = atof(argv[++i]); mtilt = atof(argv[++i]); mzoom = atof(argv[++i]); }
        else if (!strcmp(argv[i], "--check")) check_only = 1;
        else if (!strcmp(argv[i], "--overflow")) s_overflow = 1;
        else if (!strcmp(argv[i], "--ellipsis")) s_overflow = 2;
        else if (!strcmp(argv[i], "--scroll") && i + 1 < argc) s_scroll = atoi(argv[++i]);
    }

    char report[8192] = {0};
    int bad = vmfd_theme_check_all(report, sizeof report);
    printf("theme contrast check: %d failure(s) across %d themes\n%s", bad, vmfd_theme_count(), report);
    if (check_only) return bad ? 1 : 0;

    mkdir(out, 0755);
    s_w = w;
    s_h = h;
    s_fb = calloc((size_t)w * h, 2);
    lv_init();
    lv_tick_set_cb(tick_cb);
    lv_display_t *disp = lv_display_create(w, h);
    size_t bufsz = (size_t)w * h * 2;
    void *buf = malloc(bufsz);
    lv_display_set_buffers(disp, buf, NULL, bufsz, LV_DISPLAY_RENDER_MODE_FULL);
    lv_display_set_flush_cb(disp, flush_cb);

    s_now = 10000;
    bool panel = !strcmp(layout, "panel");
    vmfd_core_init(panel ? VMFD_LAYOUT_PANEL : VMFD_LAYOUT_MFD, w, h, "sim");
    vmfd_ui_map_view(map_view);
    vmfd_ui_holo_view(hyaw, hpitch, hzoom);
    vmfd_ui_map_camera(mrot, mtilt, mzoom);

    wire_t wire = {0};
    if (wire_path && !link_test) {
        wire = load(wire_path);
        if (!play_until(&wire, t)) fprintf(stderr, "warning: the recording ended before t=%.1f\n", t);
        printf("at demo t=%.2f s, ship %s\n", demo_t(), vmfd_get_s(VF_VEH_NAME) ? vmfd_get_s(VF_VEH_NAME) : "(none)");
    }
    vmfd_ui_set_dead(dead);

    int t0 = 0, t1 = vmfd_theme_count();
    if (strcmp(theme, "all") && strcmp(theme, "auto")) { t0 = vmfd_theme_by_code(theme); t1 = t0 + 1; if (t0 < 0) { fprintf(stderr, "no theme %s\n", theme); return 1; } }
    int p0 = 0, p1 = panel ? 1 : vmfd_ui_page_count();
    if (!panel && strcmp(page, "all")) {
        p0 = -1;
        for (int i = 0; i < vmfd_ui_page_count(); i++) if (!strcmp(vmfd_ui_page_name(i), page)) p0 = i;
        if (p0 < 0) { fprintf(stderr, "no page %s\n", page); return 1; }
        p1 = p0 + 1;
    }
    for (int ti = t0; ti < t1; ti++) {
        vmfd_ui_force_theme(strcmp(theme, "auto") ? ti : -1);
        for (int pi = p0; pi < p1; pi++) {
            if (!panel) vmfd_ui_show_page(pi);
            settle(4);
            if (s_scroll) { scroll_first(lv_screen_active()); settle(2); }
            char path[512];
            snprintf(path, sizeof path, "%s/%s%s_%s.ppm", out, prefix, strcmp(theme, "auto") ? vmfd_theme_code(ti) : "AUTO", panel ? "PANEL" : vmfd_ui_page_name(pi));
            write_ppm(path);
            if (s_overflow) {
                char tag[96];
                snprintf(tag, sizeof tag, "%s/%s/%dx%d", strcmp(theme, "auto") ? vmfd_theme_code(ti) : "AUTO", panel ? "PANEL" : vmfd_ui_page_name(pi), w, h);
                s_ov_tag = tag;
                ov_walk(lv_screen_active(), 0);
                ov_walk(lv_layer_top(), 0);
            }
        }
        if (!strcmp(theme, "auto")) break;
    }
    if (s_overflow) printf("overflow check: %d problem(s)\n", s_ov_count);
    printf("wrote screenshots to %s\n", out);
    free(wire.data);
    return 0;
}
