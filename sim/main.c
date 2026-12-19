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
            char path[512];
            snprintf(path, sizeof path, "%s/%s%s_%s.ppm", out, prefix, strcmp(theme, "auto") ? vmfd_theme_code(ti) : "AUTO", panel ? "PANEL" : vmfd_ui_page_name(pi));
            write_ppm(path);
        }
        if (!strcmp(theme, "auto")) break;
    }
    printf("wrote screenshots to %s\n", out);
    free(wire.data);
    return 0;
}
