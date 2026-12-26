// StarScreen desktop simulator: runs the real panel core under LVGL, fed by a byte stream the bridge
// recorded (--record-wire), and writes screenshots. Also runs the theme contrast check.
//
//   vmfd_sim --wire drak.wire --t 50 --layout mfd --w 800 --h 480 --theme all --page all --out shots/
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>

#include "lvgl.h"
#include "vmfd_core.h"
#include "vmfd_internal.h"
#include "vmfd_theme.h"
#include "vmfd_audio.h"

static uint32_t s_now;
static uint16_t *s_fb;
static int s_w, s_h;
static vmfd_settings_t s_settings;
static bool s_have_settings;

void vmfd_port_write(const uint8_t *d, size_t n) {
    // Read aloud (PANEL 13): show what the panel would have the app say.
    if (n > 4 && d[1] == 0x0B && d[2] == 13 && (size_t)d[3] + 4 <= n) printf("SPEAK: %.*s\n", d[3], (const char *)d + 4);
}
uint32_t vmfd_millis(void) { return s_now; }
bool vmfd_board_load_settings(vmfd_settings_t *s) { if (s_have_settings) *s = s_settings; return s_have_settings; }
void vmfd_board_save_settings(const vmfd_settings_t *s) { s_settings = *s; s_have_settings = true; }
void vmfd_board_set_brightness(uint8_t pct) { (void)pct; }
bool vmfd_board_has_speaker(void) { return true; }
const char *vmfd_board_aux_pin_name(void) { return "Sensor pin (GPIO6)"; }
const char *vmfd_board_id(void) { return "sim"; }
// A pretend Wi-Fi, to see the Updates screen and the setup screen.
bool vmfd_board_wifi_supported(void) { return true; }
const char *vmfd_board_wifi_ssid(void) { return getenv("SIM_WIFI") ? getenv("SIM_WIFI") : ""; }
void vmfd_board_wifi_save(const char *ssid, const char *pass) { (void)ssid; (void)pass; }
void vmfd_board_wifi_scan(void) {}
int vmfd_board_wifi_scan_result(char (*names)[33], int max) {
    const char *n[3] = {"Hangar Bay 7", "Starwatcher-5G", "Neighbors Guest"};
    for (int i = 0; i < 3 && i < max; i++) snprintf(names[i], 33, "%s", n[i]);
    return 3;
}
void vmfd_board_wifi_update(int op) { (void)op; }
int vmfd_board_wifi_status(char *msg, size_t n, int *pct, char *latest, size_t ln) {
    snprintf(msg, n, "%s", getenv("SIM_WIFI") ? "0.3.2 is available over Wi-Fi" : "");
    snprintf(latest, ln, "%s", getenv("SIM_WIFI") ? "0.3.2" : "");
    *pct = 0;
    return getenv("SIM_WIFI") ? 3 : 0;
}
void vmfd_ui_test_wifi_setup(int stage);
void vmfd_ui_gauge_select(int i);
void vmfd_ui_panel_tab(int i);

// Renders every sound to a WAV file: each maker's click, page and power-up, and the shared alerts.
static void write_wav(const char *path, const int16_t *s, int n) {
    FILE *f = fopen(path, "wb");
    if (!f) { perror(path); exit(1); }
    uint32_t rate = VMFD_AUDIO_RATE, bytes = (uint32_t)n * 2, riff = 36 + bytes, fmt = 16, br = rate * 2;
    uint16_t pcm = 1, ch = 1, align = 2, bits = 16;
    fwrite("RIFF", 1, 4, f); fwrite(&riff, 4, 1, f); fwrite("WAVEfmt ", 1, 8, f); fwrite(&fmt, 4, 1, f);
    fwrite(&pcm, 2, 1, f); fwrite(&ch, 2, 1, f); fwrite(&rate, 4, 1, f); fwrite(&br, 4, 1, f); fwrite(&align, 2, 1, f); fwrite(&bits, 2, 1, f);
    fwrite("data", 1, 4, f); fwrite(&bytes, 4, 1, f); fwrite(s, 2, (size_t)n, f);
    fclose(f);
}

static void render_sounds(const char *dir) {
    static const char *prof[VMFD_PROF_COUNT] = {"default", "drake", "origin", "aegis", "anvil", "rsi", "misc", "argo", "crusader",
                                                "banu", "vanduul", "esperia", "aopoa", "greys", "startrip", "retro"};
    static const char *alerts[] = {"caution", "warning", "missile", "hit", "ping", "emp", "denied", "power_down", "voice", "tick"};
    mkdir(dir, 0755);
    int n = VMFD_AUDIO_RATE * 3;
    int16_t *buf = malloc((size_t)n * 2);
    vmfd_audio_set_volume(80);
    char path[512];
    for (int p = 0; p < VMFD_PROF_COUNT; p++) {
        // One file per maker: click, click, page, then the power-up.
        vmfd_audio_set_profile(p);
        memset(buf, 0, (size_t)n * 2);
        int at = 0, chunk = 256;
        int cues[4] = {0, VMFD_AUDIO_RATE / 4, VMFD_AUDIO_RATE / 2, VMFD_AUDIO_RATE};
        int sounds[4] = {VMFD_SND_CLICK, VMFD_SND_CLICK, VMFD_SND_PAGE, VMFD_SND_BOOT};
        int next = 0;
        while (at < n) {
            while (next < 4 && cues[next] <= at) vmfd_audio_play(sounds[next++]);
            vmfd_audio_render(buf + at, at + chunk <= n ? chunk : n - at);
            at += chunk;
        }
        snprintf(path, sizeof path, "%s/maker_%02d_%s.wav", dir, p, prof[p]);
        write_wav(path, buf, n);
    }
    for (int a = 0; a < (int)(sizeof alerts / sizeof alerts[0]); a++) {
        int len = VMFD_AUDIO_RATE * 3 / 2;
        memset(buf, 0, (size_t)len * 2);
        vmfd_audio_play(VMFD_SND_CAUTION + a);
        for (int at = 0; at < len; at += 256) vmfd_audio_render(buf + at, at + 256 <= len ? 256 : len - at);
        while (len > 1 && buf[len - 1] == 0) len--;
        snprintf(path, sizeof path, "%s/alert_%s.wav", dir, alerts[a]);
        write_wav(path, buf, len);
    }
    free(buf);
    printf("wrote sounds to %s\n", dir);
}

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

// ---- Performance: what the panel redraws, frame by frame (--perf seconds) ----------------------
static uint32_t *s_heat;            // how many times each pixel was redrawn
static uint64_t s_px, s_flushes;
static int s_frame_px, s_frames, s_max_frame_px;
static void perf_flush(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    int w = lv_area_get_width(a), h = lv_area_get_height(a);
    s_px += (uint64_t)w * h;
    s_frame_px += w * h;
    s_flushes++;
    for (int y = a->y1; y <= a->y2; y++)
        for (int x = a->x1; x <= a->x2; x++) s_heat[y * s_w + x]++;
    if (lv_display_flush_is_last(disp)) {
        s_frames++;
        if (s_frame_px > s_max_frame_px) s_max_frame_px = s_frame_px;
        s_frame_px = 0;
    }
    lv_display_flush_ready(disp);
}
// Who asks for redraws: lv_inv_area is wrapped (link with -Wl,--wrap=lv_inv_area) and each call's
// stack is kept, to name the first panel function in it at the end.
#include <execinfo.h>
typedef struct { void *bt[14]; int n; int px; } inv_t;
static inv_t *s_inv;
static int s_inv_n, s_inv_cap, s_track;
void __real_lv_inv_area(lv_display_t *d, const lv_area_t *a);
void __wrap_lv_inv_area(lv_display_t *d, const lv_area_t *a) {
    if (s_track && a) {
        if (s_inv_n == s_inv_cap) { s_inv_cap = s_inv_cap ? s_inv_cap * 2 : 4096; s_inv = realloc(s_inv, sizeof(inv_t) * s_inv_cap); }
        inv_t *e = &s_inv[s_inv_n++];
        e->n = backtrace(e->bt, 14);
        int x1 = a->x1 < 0 ? 0 : a->x1, y1 = a->y1 < 0 ? 0 : a->y1, x2 = a->x2 >= s_w ? s_w - 1 : a->x2, y2 = a->y2 >= s_h ? s_h - 1 : a->y2;
        e->px = x2 >= x1 && y2 >= y1 ? (x2 - x1 + 1) * (y2 - y1 + 1) : 0;
    }
    __real_lv_inv_area(d, a);
}
static void inv_report(const char *exe, const char *out) {
    // Every address once through addr2line, then sum the pixels by the first non-LVGL function.
    char path[600];
    snprintf(path, sizeof path, "%s/inv_addrs.txt", out);
    FILE *f = fopen(path, "w");
    for (int i = 0; i < s_inv_n; i++) for (int k = 1; k < s_inv[i].n; k++) fprintf(f, "%p\n", s_inv[i].bt[k]);
    fclose(f);
    char cmd[1400];
    snprintf(cmd, sizeof cmd, "sort -u %s/inv_addrs.txt > %s/inv_u.txt && addr2line -f -s -e %s < %s/inv_u.txt | paste - - > %s/inv_names.txt", out, out, exe, out, out);
    if (system(cmd) != 0) return;
    snprintf(path, sizeof path, "%s/inv_events.txt", out);
    f = fopen(path, "w");
    for (int i = 0; i < s_inv_n; i++) {
        fprintf(f, "%d", s_inv[i].px);
        for (int k = 1; k < s_inv[i].n; k++) fprintf(f, " %p", s_inv[i].bt[k]);
        fputc('\n', f);
    }
    fclose(f);
}
static double now_us(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e6 + t.tv_nsec / 1e3;
}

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

// Feeds chunks until the demo reaches lap time t (seconds) in lap s_lap (0 = the first). Returns
// false at end of file.
static int s_lap;
static bool play_until(wire_t *w, double t) {
    int lap = 0;
    double prev = -1;
    while (w->pos + 6 <= w->len) {
        uint32_t ts = (uint32_t)w->data[w->pos] | (uint32_t)w->data[w->pos + 1] << 8 | (uint32_t)w->data[w->pos + 2] << 16 | (uint32_t)w->data[w->pos + 3] << 24;
        uint16_t n = (uint16_t)(w->data[w->pos + 4] | w->data[w->pos + 5] << 8);
        if (w->pos + 6 + n > w->len) return false;
        s_now = 10000 + ts;
        vmfd_core_rx(w->data + w->pos + 6, n);
        w->pos += 6 + n;
        double dt = demo_t();
        if (prev >= 0 && dt + 50 < prev) lap++;
        if (dt >= 0) prev = dt;
        if (lap >= s_lap && dt >= t && dt < t + 5) return true;
    }
    return false;
}

// A finger for --drag: pressed at one point, moved to another, held for a picture, let go.
static int s_ptr_x, s_ptr_y, s_ptr_down;
static void ptr_read(lv_indev_t *in, lv_indev_data_t *d) {
    (void)in;
    d->point.x = s_ptr_x;
    d->point.y = s_ptr_y;
    d->state = s_ptr_down ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
}

// A PLANET message (0x0D) as the bridge sends it: kind, rev 1, 480-byte chunks of a 20-byte
// header and w×h 16-bit values.
void ui_plan_show(int a, int b);
void ui_rock_show(int mass, int res);
void ui_list_open(int list);
static void send_planet_n(uint8_t kind, uint16_t w16, uint16_t h16, const uint16_t *px, size_t nwords);
static void send_planet(uint8_t kind, uint16_t w16, uint16_t h16, const uint16_t *px) { send_planet_n(kind, w16, h16, px, (size_t)w16 * h16); }
static float s_pic_f[4];   // the picture header's four numbers, for the next one sent
static void send_planet_n(uint8_t kind, uint16_t w16, uint16_t h16, const uint16_t *px, size_t nwords) {
    size_t npx = nwords, total = 20 + npx * 2;
    uint8_t *data = calloc(1, total);
    memcpy(data, &w16, 2); memcpy(data + 2, &h16, 2);
    memcpy(data + 4, s_pic_f, 16);
    memset(s_pic_f, 0, sizeof s_pic_f);
    if (px) memcpy(data + 20, px, npx * 2);
    uint16_t chunks = (uint16_t)((total + 479) / 480);
    for (uint16_t c = 0; c < chunks; c++) {
        uint8_t p[520], fr[1100];
        size_t n = 0, off = (size_t)c * 480, len = total - off > 480 ? 480 : total - off;
        int32_t rev = 1;
        p[n++] = 0x0D; p[n++] = kind;
        memcpy(p + n, &rev, 4); n += 4;
        memcpy(p + n, &c, 2); n += 2;
        memcpy(p + n, &chunks, 2); n += 2;
        memcpy(p + n, data + off, len); n += len;
        size_t fl = vmfd_frame_encode(p, n, fr, sizeof fr);
        vmfd_core_rx(fr, fl);
    }
    free(data);
}

static int s_radio_beat, s_radio_beat_bands, s_planet_test;   // --radio-beat N: N frames of made-up music on the radio's waveform
static double beat_rms(int b) {
    // A kick every 19 bars (124 bpm), a hat between, a bed of music under them; mastered loud.
    int k = b % 19, h = (b + 9) % 19;
    double v = 0.16 + 0.03 * ((b * 2654435761u >> 24) & 15) / 15.0;
    v += 0.32 * exp(-k / 3.0) + 0.1 * exp(-h / 1.5);
    return v;
}
static void settle(int frames);
static void apply_sets(const char **sets, int nsets, int late);
static void radio_beat(int frames) {
    static int t0b = 1000;
    for (int f = 0; f < frames; f++) {
        int bar = t0b + f * 60 / 25;
        char item[96], *q = item;
        q += sprintf(q, "@1309=s:%d,", bar);
        for (int i = 0; i < 48; i++) {
            double l = sqrt(beat_rms(bar + i) * 2.2); if (l > 1) l = 1;
            *q++ = (char)('0' + (int)(l * 63));
        }
        *q = 0;
        char ms[40];
        sprintf(ms, "@130A=i:%d", bar * 25);
        // Lows from the kick, highs from the hat, mids from the bed of music.
        char bands[96], *r = bands;
        r += sprintf(r, "@130E=s:%d,", bar);
        for (int i = 0; i < 18; i++) {
            int b = bar + i, k = b % 19, h = (b + 9) % 19;
            double e[3] = {0.05 + 0.5 * exp(-k / 3.0), 0.12 + 0.03 * ((b * 2654435761u >> 24) & 15) / 15.0 + 0.1 * exp(-k / 2.0), 0.03 + 0.25 * exp(-h / 1.5)};
            for (int j = 0; j < 3; j++) { double l = sqrt(e[j] * 1.5); if (l > 1) l = 1; *r++ = (char)('0' + (int)(l * 63)); }
        }
        *r = 0;
        // The equaliser: a spectrum falling off to the highs, the kick in the lows, the hat up high.
        char eq[64], *e = eq;
        e += sprintf(e, "@130F=s:");
        {
            int k = bar % 19, h = (bar + 9) % 19;
            for (int j = 0; j < 32; j++) {
                double v = 0.75 - j * 0.012 + 0.08 * sin(bar * 0.3 + j);
                if (j < 6) v += 0.25 * exp(-k / 3.0);
                if (j > 22) v += 0.3 * exp(-h / 1.5) - 0.1;
                if (v < 0) v = 0;
                if (v > 1) v = 1;
                *e++ = (char)('0' + (int)(v * 63));
            }
            *e = 0;
        }
        const char *two[4] = {item, ms, bands, eq};
        apply_sets(two, s_radio_beat_bands ? 4 : 2, 1);
        settle(1);
    }
}
// --planet-test: a 120x120 picture (kind 6) sent with parts out of order and some lost, then
// the lost ones again; prints whether the panel put it together.
static int planet_test(void) {
    enum { W = 120, H = 120 };
    static uint8_t data[20 + W * H * 2];
    memset(data, 0, sizeof data);
    data[0] = W; data[2] = H;
    for (size_t i = 20; i < sizeof data; i++) data[i] = (uint8_t)(i * 7);
    int chunks = (int)((sizeof data + 479) / 480);
    int32_t rev = 7;
    char set[40];
    sprintf(set, "1308=i:%d", rev);
    const char *one[1] = {set};
    apply_sets(one, 1, 0);
    for (int pass = 0; pass < 2; pass++) {
        for (int k = 0; k < chunks; k++) {
            int c = (k * 37) % chunks;              // out of order
            if (pass == 0 && c % 5 == 2) continue;  // lost on the first send
            size_t off = (size_t)c * 480, n = sizeof data - off < 480 ? sizeof data - off : 480;
            static uint8_t p[600], fr[700];
            p[0] = 0x0D; p[1] = 6;
            memcpy(p + 2, &rev, 4);
            p[6] = (uint8_t)c; p[7] = (uint8_t)(c >> 8); p[8] = (uint8_t)chunks; p[9] = (uint8_t)(chunks >> 8);
            memcpy(p + 10, data + off, n);
            size_t fl = vmfd_frame_encode(p, 10 + n, fr, sizeof fr);
            vmfd_core_rx(fr, fl);
        }
        vmfd_planet_t pl;
        bool ok = vmfd_planet(6, &pl);
        printf("pass %d: %s", pass, ok ? "whole" : "not yet");
        if (ok) printf(" %dx%d, pixels %s", pl.w, pl.h, memcmp(pl.px, data + 20, W * H * 2) ? "WRONG" : "right");
        printf("\n");
    }
    return 0;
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

// --set ID=t:value sends a field once at the start; "@ID=t:value" sends it just before the
// screenshot instead, as a change (for things shown when a value changes, like the arrival title).
static void apply_sets(const char **sets, int nsets, int late) {
    for (int k = 0; k < nsets; k++) {
        const char *item = sets[k];
        if ((item[0] == '@') != (late != 0)) continue;
        if (item[0] == '@') item++;
        uint8_t p[96] = {0x03, 2, 1}, fr[200];
        unsigned id = 0;
        const char *eq = strchr(item, '=');
        if (!eq || sscanf(item, "%x", &id) != 1 || eq[1] == 0 || eq[2] != ':') continue;
        char ty = eq[1];
        const char *v = eq + 3;
        size_t n = 3;
        p[n++] = id & 0xFF; p[n++] = id >> 8;
        if (ty == 's') { size_t l = strlen(v) > 63 ? 63 : strlen(v); p[n++] = 6; p[n++] = (uint8_t)l; memcpy(p + n, v, l); n += l; }
        else if (ty == 'u') { p[n++] = 2; p[n++] = (uint8_t)atoi(v); }
        else if (ty == 'b') { p[n++] = 1; p[n++] = (uint8_t)atoi(v); }
        else if (ty == 'i') { int32_t x = atoi(v); p[n++] = 3; memcpy(p + n, &x, 4); n += 4; }
        else if (ty == 'f') { float x = (float)atof(v); p[n++] = 4; memcpy(p + n, &x, 4); n += 4; }
        else if (ty == 'l') { int64_t x = atoll(v); p[n++] = 5; memcpy(p + n, &x, 8); n += 8; }
        else if (ty == 'q') {  // up to four floats: "0.9,0,0.6,0"
            float q[4];
            int c = sscanf(v, "%f,%f,%f,%f", &q[0], &q[1], &q[2], &q[3]);
            if (c < 1) continue;
            p[n++] = 7; p[n++] = (uint8_t)c;
            memcpy(p + n, q, 4 * (size_t)c); n += 4 * (size_t)c;
        }
        else continue;
        size_t fl = vmfd_frame_encode(p, n, fr, sizeof fr);
        vmfd_core_rx(fr, fl);
    }
}

int main(int argc, char **argv) {
    const char *wire_path = NULL, *out = "shots", *theme = "all", *page = "all", *layout = "mfd", *prefix = "";
    double t = 50;
    int w = 800, h = 480, link_test = 0, dead = 0, check_only = 0, map_view = 0;
    float hyaw = 0, hpitch = 52, hzoom = 1, mrot = 0, mtilt = 0.42f, mzoom = 1;
    int drag[4] = {0}, dragging = 0;
    double rig_deg = -999;
    const char *rig_file = NULL;
    int list_n = 0; const char *list_file[3]; int nlists = 0;
    const char *place_pic = NULL; int pic_w = 0, pic_h = 0, npts = 0, extra_frames = 0, after_frames = 0, seq_frames = 0, trip_mirror = 0, tap_x = -1, tap_y = -1, a11y = 0, hold_x = -1, hold_y = -1, scan_steps = 0; const char *holo_file = NULL;
    const char *station_file = NULL;
    int taps = 1, npics = 0;
    struct { int kind; const char *file; } pics[8]; const char *body_file = NULL; const char *logo_file = NULL;
    int fx_which = 0, effects = 0;
    const char *bridge_page = NULL;
    int vgqr = 0;
    double perf = 0;
    int wifi_setup = 0, gauge_sel = -1, panel_tab = -1;
    const char *sets[96];
    int nsets = 0;
    float fx_p = 0;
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
        else if (!strcmp(argv[i], "--drag") && i + 4 < argc) { for (int k = 0; k < 4; k++) drag[k] = atoi(argv[++i]); dragging = 1; }
        else if (!strcmp(argv[i], "--pts") && i + 1 < argc) npts = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--frames") && i + 1 < argc) extra_frames = atoi(argv[++i]);   // run longer (animations)
        else if (!strcmp(argv[i], "--seq") && i + 1 < argc) seq_frames = atoi(argv[++i]);   // also N frames, one per 40 ms: _SEQnnn
        else if (!strcmp(argv[i], "--radio-beat") && i + 1 < argc) s_radio_beat = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--radio-bands")) s_radio_beat_bands = 1;
        else if (!strcmp(argv[i], "--planet-test")) s_planet_test = 1;
        else if (!strcmp(argv[i], "--after") && i + 1 < argc) after_frames = atoi(argv[++i]);   // frames (60 ms) after the late sets
        else if (!strcmp(argv[i], "--trip-mirror")) trip_mirror = 1;
        else if (!strcmp(argv[i], "--trip-centre")) trip_mirror = 2;
        else if (!strcmp(argv[i], "--tap") && i + 2 < argc) { tap_x = atoi(argv[++i]); tap_y = atoi(argv[++i]); }
        else if (!strcmp(argv[i], "--a11y") && i + 1 < argc) a11y = atoi(argv[++i]);   // accessibility bits, as the app sends them
        else if (!strcmp(argv[i], "--hold") && i + 2 < argc) { hold_x = atoi(argv[++i]); hold_y = atoi(argv[++i]); }   // a long press (read aloud)
        else if (!strcmp(argv[i], "--scan-steps") && i + 1 < argc) scan_steps = atoi(argv[++i]);   // let scanning step this many times
        else if (!strcmp(argv[i], "--body-points") && i + 1 < argc) body_file = argv[++i];
        else if (!strcmp(argv[i], "--role") && i + 1 < argc) {
            // the panel's role setting: 1 main panel, 2 side panel, 3 button box
            memset(&s_settings, 0, sizeof s_settings);
            s_settings.version = 3; s_settings.volume = 60; s_settings.brightness = 80; s_settings.auto_page = 1;
            s_settings.reserved[0] = 2; s_settings.reserved[2] = 1;
            s_settings.reserved[4] = (uint8_t)atoi(argv[++i]);
            s_have_settings = true;
        }   // the on-foot body's points: 6 rows of u16 (the bridge's picture kind 5)
        else if (!strcmp(argv[i], "--logo") && i + 1 < argc) logo_file = argv[++i];   // the boot logo as the bridge packs it (orglogo dump_for_the_simulator); add --set 0x1B65=i:1 --set 0x1B66=i:3
        else if (!strcmp(argv[i], "--holo-points") && i + 1 < argc) holo_file = argv[++i];   // a ship's hologram points (the bridge's .holoN.bin); add --set 0x01F1=i:1   // StarTrip with the elbow on the right
        else if (!strcmp(argv[i], "--place-pic") && i + 3 < argc) { place_pic = argv[++i]; pic_w = atoi(argv[++i]); pic_h = atoi(argv[++i]); }
        else if (!strcmp(argv[i], "--station") && i + 1 < argc) station_file = argv[++i];   // a station's lines: any file of 15-word lines with its ship's points before them (.holoN.bin); add --set 0x162B=i:1
        else if (!strcmp(argv[i], "--taps") && i + 1 < argc) taps = atoi(argv[++i]);   // that tap, this many times
        else if (!strcmp(argv[i], "--pic") && i + 2 < argc && npics < 8) { pics[npics].kind = atoi(argv[++i]); pics[npics++].file = argv[++i]; }   // a picture as the bridge sends it: w h (u16), four floats, 16-bit words
        else if (!strcmp(argv[i], "--check")) check_only = 1;
        else if (!strcmp(argv[i], "--rig-test") && i + 1 < argc) rig_deg = atof(argv[++i]);
        else if (!strcmp(argv[i], "--rig-file") && i + 1 < argc) rig_file = argv[++i];   // a ship from the game's files: counts, outline, faces, part maps, parts, points (rev 777; add --set 0x01F0=i:777 --set 0x01F1=i:1)   // a made-up ship whose wing turns this far (moving parts)
        else if (!strcmp(argv[i], "--overflow")) s_overflow = 1;
        else if (!strcmp(argv[i], "--ellipsis")) s_overflow = 2;
        else if (!strcmp(argv[i], "--scroll") && i + 1 < argc) s_scroll = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--fx") && i + 2 < argc) { fx_which = atoi(argv[++i]); fx_p = (float)atof(argv[++i]); }
        else if (!strcmp(argv[i], "--effects")) effects = 1;
        else if (!strcmp(argv[i], "--lap") && i + 1 < argc) s_lap = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--bridge-page") && i + 1 < argc) bridge_page = argv[++i];
        else if (!strcmp(argv[i], "--vgqr")) vgqr = 1;
        else if (!strcmp(argv[i], "--list") && i + 2 < argc && nlists < 3) { list_n = atoi(argv[++i]); list_file[nlists++] = argv[++i]; }   // a list open over the page (1 shopping, 3 records), with these lines; 2: an answer for the LOOT page (more than one: in turn)
        else if (!strcmp(argv[i], "--plan") && i + 2 < argc) { int a = atoi(argv[++i]); ui_plan_show(a, atoi(argv[++i])); }   // two things chosen on the location map (with --map-view 2 and --pic 12 and 13)
        else if (!strcmp(argv[i], "--rock") && i + 2 < argc) { int a = atoi(argv[++i]); ui_rock_show(a, atoi(argv[++i])); }   // a rock typed on the OPS keypad: mass, resistance
        else if (!strcmp(argv[i], "--perf") && i + 1 < argc) perf = atof(argv[++i]);
        else if (!strcmp(argv[i], "--gauge") && i + 1 < argc) gauge_sel = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--tab") && i + 1 < argc) panel_tab = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--wifi-setup") && i + 1 < argc) wifi_setup = atoi(argv[++i]) + 1;
        else if (!strcmp(argv[i], "--set") && i + 1 < argc && nsets < 96) sets[nsets++] = argv[++i];
        else if (!strcmp(argv[i], "--wav") && i + 1 < argc) { render_sounds(argv[++i]); return 0; }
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
    bool gauge = !strcmp(layout, "gauge"), panel = gauge || !strcmp(layout, "panel");
    vmfd_core_init(gauge ? VMFD_LAYOUT_GAUGE : panel ? VMFD_LAYOUT_PANEL : VMFD_LAYOUT_MFD, w, h, "sim");
    // The power-on splash covers the screen for a few seconds: only shown when asked for (--fx 6 p).
    if (fx_which != 6) vmfd_ui_fx_freeze(7, 0);
    if (trip_mirror) vmfd_ui_set_trip_layout(trip_mirror);
    if (gauge && gauge_sel >= 0) vmfd_ui_gauge_select(gauge_sel);
    if (!gauge && panel && panel_tab >= 0) vmfd_ui_panel_tab(panel_tab);
    // Screenshots show pages at rest: effects stay off unless asked for (--effects, --fx).
    vmfd_ui_set_effects(effects);
    vmfd_ui_map_view(map_view);
    vmfd_ui_holo_view(hyaw, hpitch, hzoom);
    vmfd_ui_map_camera(mrot, mtilt, mzoom);

    wire_t wire = {0};
    if (wire_path && !link_test) {
        wire = load(wire_path);
        if (!play_until(&wire, t)) fprintf(stderr, "warning: the recording ended before t=%.1f\n", t);
        printf("at demo t=%.2f s, ship %s\n", demo_t(), vmfd_get_s(VF_VEH_NAME) ? vmfd_get_s(VF_VEH_NAME) : "(none)");
    }
    // --set 0x0908=s:Nyx / u:4 / f:9.5 / b:1 / i:3: a real STATE frame, as the bridge would send.
    if (place_pic) {
        // A picture of where you are (a raw .565 file), as kind 2.
        uint16_t *px = calloc((size_t)pic_w * pic_h, 2);
        FILE *f = fopen(place_pic, "rb");
        if (f) { size_t got = fread(px, 2, (size_t)pic_w * pic_h, f); (void)got; fclose(f); }
        send_planet(2, (uint16_t)pic_w, (uint16_t)pic_h, px);
        free(px);
    }
    if (logo_file) {
        FILE *f = fopen(logo_file, "rb");
        uint16_t wh[2];
        if (f && fread(wh, 2, 2, f) == 2) {
            size_t n = (size_t)wh[0] * wh[1], words = n + (n + 1) / 2;
            uint16_t *px = calloc(words, 2);
            size_t got = fread(px, 2, words, f); (void)got;
            send_planet_n(8, wh[0], wh[1], px, words);
            free(px);
        }
        if (f) fclose(f);
    }
    if (holo_file) {
        FILE *f = fopen(holo_file, "rb");
        uint32_t w = 0;
        if (f && fread(&w, 4, 1, f) == 1 && w > 0 && w < 65536) {
            // The points, then the lines (15 words each), if the file has them.
            uint16_t *px = calloc(300000, 2);
            size_t got = fread(px, 2, 300000, f);
            if (got > (size_t)w * 5 && !getenv("SIM_NO_LINES")) { s_pic_f[2] = (float)((got - (size_t)w * 5) / 15); s_pic_f[3] = 1; }
            send_planet_n(4, (uint16_t)w, 5, px, got);
            free(px);
        }
        if (f) fclose(f);
    }
    for (int i = 0; i < npics; i++) {
        FILE *f = fopen(pics[i].file, "rb");
        uint16_t wh[2];
        if (f && fread(wh, 2, 2, f) == 2 && fread(s_pic_f, 4, 4, f) == 4) {
            uint16_t *px = calloc(300000, 2);
            size_t got = fread(px, 2, 300000, f);
            send_planet_n((uint8_t)pics[i].kind, wh[0], wh[1], px, got);
            free(px);
        }
        if (f) fclose(f);
    }
    if (station_file) {
        FILE *f = fopen(station_file, "rb");
        uint32_t w = 0;
        if (f && fread(&w, 4, 1, f) == 1) {
            uint16_t *px = calloc(300000, 2);
            size_t got = fread(px, 2, 300000, f), n = (got - (size_t)w * 5) / 15;
            memmove(px, px + (size_t)w * 5, n * 30);
            static const int pads[7][5] = {{-30, 4, -60, 1, 3}, {-20, 4, -60, 2, 3}, {40, 4, 10, 3, 4}, {50, 4, 60, 4, 5}, {-50, 4, 60, 5, 5}, {0, 20, 80, 0, 4}, {4, 20, 80, 0, 3}};
            uint16_t *p = px + n * 15;
            for (int i = 0; i < 7; i++) { for (int k = 0; k < 3; k++) *p++ = (uint16_t)(int16_t)(pads[i][k] * 64); *p++ = (uint16_t)(pads[i][3] | pads[i][4] << 8); *p++ = 0; }
            s_pic_f[0] = 15.7f; s_pic_f[1] = 3997; s_pic_f[2] = 7; s_pic_f[3] = 1;
            send_planet_n(9, (uint16_t)n, 15, px, n * 15 + 35);
            free(px);
        }
        if (f) fclose(f);
    }
    if (body_file) {
        FILE *f = fopen(body_file, "rb");
        if (f) {
            fseek(f, 0, SEEK_END);
            long len = ftell(f);
            fseek(f, 0, SEEK_SET);
            uint32_t w = (uint32_t)(len / 12);
            uint16_t *px = calloc((size_t)w * 6, 2);
            size_t got = fread(px, 2, (size_t)w * 6, f); (void)got;
            send_planet(5, (uint16_t)w, 6, px);
            free(px);
            fclose(f);
        }
    }
    if (rig_file) {
        FILE *f = fopen(rig_file, "rb");
        int32_t c[4] = {0};
        if (f && fread(c, 4, 4, f) == 4) {
            int ns = c[0], nf = c[1], np = c[2], npt = c[3];
            int8_t (*segs)[6] = malloc((size_t)ns * 6); uint8_t *sp = malloc((size_t)ns);
            int8_t (*tris)[9] = malloc((size_t)nf * 9); uint8_t *fp = malloc((size_t)nf);
            float (*m)[12] = malloc((size_t)np * 48); uint16_t *px = malloc((size_t)npt * 12);
            size_t got = fread(segs, 6, (size_t)ns, f); got += fread(sp, 1, (size_t)ns, f);
            got += fread(tris, 9, (size_t)nf, f); got += fread(fp, 1, (size_t)nf, f);
            got += fread(m, 48, (size_t)np, f); got += fread(px, 2, (size_t)npt * 6, f); (void)got;
            vmfd_shape_set((const int8_t (*)[6])segs, ns, 777);
            vmfd_faces_set((const int8_t (*)[9])tris, nf);
            vmfd_part_maps_set(sp, ns, fp, nf, 777);
            vmfd_parts_set((const float (*)[12])m, np, 777);
            send_planet(4, (uint16_t)npt, 6, px);
            free(segs); free(sp); free(tris); free(fp); free(m); free(px);
        }
        if (f) fclose(f);
    }
    if (rig_deg > -998) {
        // A made-up ship: a body (part 0) and one wing (part 1) hinged on the body's right side,
        // turned up by rig_deg about the fore-aft axis, as the bridge sends a ship whose wings fold.
        static int8_t segs[20][6];
        static uint8_t sp[20];
        int n = 0;
        int8_t body[8][3] = {{-15,-10,-90},{15,-10,-90},{15,10,-90},{-15,10,-90},{-15,-10,90},{15,-10,90},{15,10,90},{-15,10,90}};
        int edges[12][2] = {{0,1},{1,2},{2,3},{3,0},{4,5},{5,6},{6,7},{7,4},{0,4},{1,5},{2,6},{3,7}};
        for (int e = 0; e < 12; e++) { for (int k = 0; k < 3; k++) { segs[n][k] = body[edges[e][0]][k]; segs[n][3 + k] = body[edges[e][1]][k]; } sp[n++] = 0; }
        int8_t wing[4][3] = {{15,0,-40},{110,0,10},{110,0,40},{15,0,40}};
        for (int e = 0; e < 4; e++) { for (int k = 0; k < 3; k++) { segs[n][k] = wing[e][k]; segs[n][3 + k] = wing[(e + 1) % 4][k]; } sp[n++] = 1; }
        static int8_t tris[2][9] = {{15,0,-40, 110,0,10, 110,0,40}, {15,0,-40, 110,0,40, 15,0,40}};
        static uint8_t fp[2] = {1, 1};
        vmfd_shape_set((const int8_t (*)[6])segs, n, 777);
        vmfd_faces_set((const int8_t (*)[9])tris, 2);
        vmfd_part_maps_set(sp, n, fp, 2, 777);
        float a = (float)(rig_deg * 3.14159265 / 180.0), c = cosf(a), sn = sinf(a);
        // Rotation about z (the fore-aft axis), keeping the hinge (15, 0, 0) where it is.
        float m[1][12] = {{c, -sn, 0, sn, c, 0, 0, 0, 1, 0, 0, 0}};
        m[0][9] = 15 - (c * 15);
        m[0][10] = 0 - (sn * 15);
        vmfd_parts_set((const float (*)[12])m, 1, 777);
        // The hologram's points along every edge, with their parts (six rows).
        int per = 60, w = n * per;
        uint16_t *px = calloc((size_t)w * 6, 2);
        for (int i = 0; i < n; i++)
            for (int j = 0; j < per; j++) {
                int q = i * per + j;
                float t = j / (float)(per - 1);
                for (int k = 0; k < 3; k++) px[k * w + q] = (uint16_t)(int16_t)((segs[i][k] + (segs[i][3 + k] - segs[i][k]) * t) * 64);
                px[3 * w + q] = 0x7F00;   // facing up
                px[4 * w + q] = 200 | (1 << 8);
                px[5 * w + q] = sp[i];
            }
        send_planet(4, (uint16_t)w, 6, px);
        free(px);
    }
    if (npts > 0) {
        // Known places on the body (kind 3): rows of lat×100, lon×100 and kind, spread about.
        uint16_t *px = calloc((size_t)npts * 3, 2);
        uint32_t r = 12345;
        for (int i = 0; i < npts; i++) {
            r = r * 1103515245u + 12345u; int la = (int)((r >> 8) % 15000) - 7500;
            r = r * 1103515245u + 12345u; int lo = (int)((r >> 8) % 36000) - 18000;
            px[i] = (uint16_t)(int16_t)la; px[npts + i] = (uint16_t)(int16_t)lo;
            px[2 * npts + i] = (uint16_t)(2 + i % 4) | (i % 5 == 0 ? 8 : 0);
        }
        send_planet(3, (uint16_t)npts, 3, px);
        free(px);
    }
    apply_sets(sets, nsets, 0);
    if (s_planet_test) return planet_test();
    vmfd_ui_set_dead(dead);
    if (0) {
    for (int k = 0; k < nsets; k++) {
        uint8_t p[96] = {0x03, 2, 1}, fr[200];
        unsigned id = 0;
        char ty = 0;
        const char *eq = strchr(sets[k], '=');
        if (!eq || sscanf(sets[k], "%x", &id) != 1 || eq[1] == 0 || eq[2] != ':') continue;
        ty = eq[1];
        const char *v = eq + 3;
        size_t n = 3;
        p[n++] = id & 0xFF; p[n++] = id >> 8;
        if (ty == 's') { size_t l = strlen(v) > 63 ? 63 : strlen(v); p[n++] = 6; p[n++] = (uint8_t)l; memcpy(p + n, v, l); n += l; }
        else if (ty == 'u') { p[n++] = 2; p[n++] = (uint8_t)atoi(v); }
        else if (ty == 'b') { p[n++] = 1; p[n++] = (uint8_t)atoi(v); }
        else if (ty == 'i') { int32_t x = atoi(v); p[n++] = 3; memcpy(p + n, &x, 4); n += 4; }
        else if (ty == 'f') { float x = (float)atof(v); p[n++] = 4; memcpy(p + n, &x, 4); n += 4; }
        else continue;
        size_t fl = vmfd_frame_encode(p, n, fr, sizeof fr);
        vmfd_core_rx(fr, fl);
    }
    }
    if (perf > 0) {
        // Render like an ESP32 board: 48-line strips into a small buffer; effects on, as on a panel.
        vmfd_ui_set_effects(getenv("PERF_NOFX") ? 0 : 1);
        if (strcmp(page, "all")) for (int i = 0; i < vmfd_ui_page_count(); i++) if (!strcmp(vmfd_ui_page_name(i), page)) vmfd_ui_show_page(i);
        if (strcmp(theme, "all") && strcmp(theme, "auto")) vmfd_ui_force_theme(vmfd_theme_by_code(theme));
        size_t sb = (size_t)w * 48 * 2;
        lv_display_set_buffers(disp, malloc(sb), NULL, sb, LV_DISPLAY_RENDER_MODE_PARTIAL);
        lv_display_set_flush_cb(disp, perf_flush);
        s_heat = calloc((size_t)w * h, 4);
        for (int i = 0; i < 30; i++) { s_now += 16; vmfd_core_tick(); lv_timer_handler(); }  // settle
        s_px = s_flushes = 0; s_frames = s_max_frame_px = 0;
        s_track = 1;
        memset(s_heat, 0, (size_t)w * h * 4);
        double render_us = 0, t_end = s_now + perf * 1000, switch_us = 0, worst_us = 0;
        int switches = 0;
        uint32_t next_switch = s_now + 1500;
        while (s_now < t_end) {
            s_now += 16;
            if (getenv("PERF_PAGES") && s_now >= next_switch) {
                // Like a person paging: a different page every 1.5 s; time the switch.
                static const char *cycle[] = {"FLT", "SHIP", "SYS", "WPN", "NAV", "MAP", "MSN", "VIT"};
                const char *want = cycle[switches % 8];
                double t0 = now_us();
                for (int i = 0; i < vmfd_ui_page_count(); i++) if (!strcmp(vmfd_ui_page_name(i), want)) vmfd_ui_show_page(i);
                lv_timer_handler();
                double dt = now_us() - t0;
                switch_us += dt;
                if (dt > worst_us) worst_us = dt;
                switches++;
                next_switch = s_now + 1500;
            }
            while (wire.data && wire.pos + 6 <= wire.len) {
                uint32_t ts = (uint32_t)wire.data[wire.pos] | (uint32_t)wire.data[wire.pos + 1] << 8 | (uint32_t)wire.data[wire.pos + 2] << 16 | (uint32_t)wire.data[wire.pos + 3] << 24;
                uint16_t n = (uint16_t)(wire.data[wire.pos + 4] | wire.data[wire.pos + 5] << 8);
                if (10000 + ts > s_now) break;
                vmfd_core_rx(wire.data + wire.pos + 6, n);
                wire.pos += 6 + n;
            }
            double t0 = now_us();
            vmfd_core_tick();
            lv_timer_handler();
            render_us += now_us() - t0;
        }
        printf("perf %s %s %dx%d over %.0f s: %d frames, %.1f full screens/s redrawn, avg %.0f px/frame, max %d px/frame, %llu flushes, cpu %.1f ms/s\n",
               theme, page, w, h, perf, s_frames, (double)s_px / (w * h) / perf, s_frames ? (double)s_px / s_frames : 0, s_max_frame_px,
               (unsigned long long)s_flushes, render_us / 1000 / perf);
        // Heat map: dark = never redrawn, bright = redrawn on most frames.
        char hp[512];
        snprintf(hp, sizeof hp, "%s/heat_%s_%s.pgm", out, theme, page);
        FILE *hf = fopen(hp, "wb");
        fprintf(hf, "P5 %d %d 255\n", w, h);
        for (int i = 0; i < w * h; i++) { double v = s_frames ? 255.0 * s_heat[i] / (perf * 60) : 0; fputc(v > 255 ? 255 : (int)v, hf); }
        fclose(hf);
        if (switches) printf("page switches: %d, average %.1f ms, worst %.1f ms (desktop CPU)\n", switches, switch_us / 1000 / switches, worst_us / 1000);
        s_track = 0;
        inv_report(argv[0], out);
        return 0;
    }
    if (bridge_page) {
        // The bridge asks for a page: a real PAGE frame through the protocol.
        uint8_t p[24], frame[64];
        size_t n = strlen(bridge_page);
        p[0] = 0x0A;
        p[1] = (uint8_t)n;
        memcpy(p + 2, bridge_page, n);
        size_t fl = vmfd_frame_encode(p, n + 2, frame, sizeof frame);
        vmfd_core_rx(frame, fl);
        settle(4);
        page = "current";
    }

    int t0 = 0, t1 = vmfd_theme_count();
    if (strcmp(theme, "all") && strcmp(theme, "auto")) { t0 = vmfd_theme_by_code(theme); t1 = t0 + 1; if (t0 < 0) { fprintf(stderr, "no theme %s\n", theme); return 1; } }
    int p0 = 0, p1 = panel ? 1 : vmfd_ui_page_count();
    if (!panel && !strcmp(page, "current")) {
        p0 = -2; p1 = -1;
    } else if (!panel && strcmp(page, "all")) {
        p0 = -1;
        for (int i = 0; i < vmfd_ui_page_count(); i++) if (!strcmp(vmfd_ui_page_name(i), page)) p0 = i;
        if (p0 < 0) { fprintf(stderr, "no page %s\n", page); return 1; }
        p1 = p0 + 1;
    }
    for (int ti = t0; ti < t1; ti++) {
        vmfd_ui_force_theme(strcmp(theme, "auto") ? ti : -1);
        for (int pi = p0; pi < p1; pi++) {
            if (!panel && pi >= 0) vmfd_ui_show_page(pi);
            settle(4 + extra_frames);
            apply_sets(sets, nsets, 1);
            if (s_radio_beat) radio_beat(s_radio_beat);
            else settle(14 + after_frames);
            if (s_scroll) { scroll_first(lv_screen_active()); settle(2); }
            if (vgqr) { shipmap_open_verseguide(); settle(2); }
            if (wifi_setup) { vmfd_ui_test_wifi_setup(wifi_setup - 1); settle(8); }
            if (fx_which) { vmfd_ui_fx_freeze(fx_which, fx_p); lv_obj_invalidate(lv_screen_active()); lv_refr_now(NULL); }
            char path[512];
            if (dragging) {
                // Press, move in 12 steps, a picture while still held (_DRAG), then let go.
                static lv_indev_t *ptr;
                if (!ptr) { ptr = lv_indev_create(); lv_indev_set_type(ptr, LV_INDEV_TYPE_POINTER); lv_indev_set_read_cb(ptr, ptr_read); }
                s_ptr_x = drag[0]; s_ptr_y = drag[1]; s_ptr_down = 1;
                for (int k = 0; k < 3; k++) { s_now += 20; lv_indev_read(ptr); lv_timer_handler(); }
                for (int k = 1; k <= 12; k++) {
                    s_ptr_x = drag[0] + (drag[2] - drag[0]) * k / 12;
                    s_ptr_y = drag[1] + (drag[3] - drag[1]) * k / 12;
                    s_now += 60;
                    lv_indev_read(ptr);
                    vmfd_core_tick();
                    lv_timer_handler();
                }
                lv_refr_now(NULL);
                snprintf(path, sizeof path, "%s/%s%s_%s_DRAG.ppm", out, prefix, strcmp(theme, "auto") ? vmfd_theme_code(ti) : "AUTO", pi >= 0 ? vmfd_ui_page_name(pi) : "CURRENT");
                write_ppm(path);
                s_ptr_down = 0;
                for (int k = 0; k < 3; k++) { s_now += 20; lv_indev_read(ptr); lv_timer_handler(); }
                settle(4);
            }
            if (a11y) {
                vmfd_ui_setting(6, (uint8_t)a11y);
                settle(4);
                static const char *keep[] = {"0x0200=f:11"};   // a frame now and then keeps the link up
                for (int k = 0; k < scan_steps; k++) { s_now += 1510; apply_sets(keep, 1, 0); vmfd_core_tick(); lv_timer_handler(); }
                lv_refr_now(NULL);
            }
            if (hold_x >= 0) {
                static lv_indev_t *hp;
                if (!hp) { hp = lv_indev_create(); lv_indev_set_type(hp, LV_INDEV_TYPE_POINTER); lv_indev_set_read_cb(hp, ptr_read); }
                for (int k = 0; k < 3; k++) { s_now += 2100; vmfd_core_tick(); lv_timer_handler(); }
                s_ptr_x = hold_x; s_ptr_y = hold_y; s_ptr_down = 1;
                for (int k = 0; k < 40; k++) { s_now += 30; lv_indev_read(hp); lv_timer_handler(); }
                s_ptr_down = 0;
                for (int k = 0; k < 3; k++) { s_now += 20; lv_indev_read(hp); lv_timer_handler(); }
                settle(4);
            }
            if (list_n && list_n != 2) { ui_list_open(list_n); settle(3); }
            for (int li = 0; li < nlists; li++) {
                FILE *f = fopen(list_file[li], "rb");
                static uint16_t t[16384];
                memset(t, 0, sizeof t);
                size_t n = f ? fread(t, 1, sizeof t - 2, f) : 0;
                if (f) fclose(f);
                send_planet_n(14, (uint16_t)((n + 1) / 2), 1, t, (n + 1) / 2);
                settle(8);
            }
            if (tap_x >= 0) {
                // A real tap through a touch screen (so the panel's own touch hooks see it).
                static lv_indev_t *tp;
                if (!tp) { tp = lv_indev_create(); lv_indev_set_type(tp, LV_INDEV_TYPE_POINTER); lv_indev_set_read_cb(tp, ptr_read); }
                static const char *up[] = {"0x0200=f:11"};   // keeps the link up
                if (taps > 1) apply_sets(up, 1, 0);
                s_now += 2100; vmfd_core_tick(); lv_timer_handler();
                for (int tn = 0; tn < taps; tn++) {
                s_ptr_x = tap_x; s_ptr_y = tap_y; s_ptr_down = 1;
                for (int k = 0; k < 3; k++) { s_now += 20; lv_indev_read(tp); lv_timer_handler(); }
                s_ptr_down = 0;
                for (int k = 0; k < 3; k++) { s_now += 20; lv_indev_read(tp); lv_timer_handler(); }
                for (int q = 0; q < (tn + 1 < taps || taps == 1 ? 1 : 10); q++) { if (taps > 1) apply_sets(up, 1, 0); settle(4); }
                }
            }
            snprintf(path, sizeof path, "%s/%s%s_%s.ppm", out, prefix, strcmp(theme, "auto") ? vmfd_theme_code(ti) : "AUTO", gauge ? "GAUGE" : panel ? "PANEL" : pi >= 0 ? vmfd_ui_page_name(pi) : "CURRENT");
            write_ppm(path);
            for (int k = 0; k < seq_frames; k++) {
                // An animation, frame by frame (for GIFs): 40 ms apart.
                s_now += 40;
                vmfd_core_tick();
                lv_timer_handler();
                lv_refr_now(NULL);
                snprintf(path, sizeof path, "%s/%sSEQ%03d.ppm", out, prefix, k);
                write_ppm(path);
            }
            if (s_overflow) {
                char tag[96];
                snprintf(tag, sizeof tag, "%s/%s/%dx%d", strcmp(theme, "auto") ? vmfd_theme_code(ti) : "AUTO", gauge ? "GAUGE" : panel ? "PANEL" : vmfd_ui_page_name(pi), w, h);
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

// SIM_APP=1: as the Android app, which updates itself (its button on the Settings page).
bool vmfd_board_updates_itself(void) { return getenv("SIM_APP") != NULL; }
void vmfd_board_update_self(void) {}
int vmfd_board_update_self_status(char *msg, size_t n, int *pct) {
    const char *e = getenv("SIM_APP");
    *pct = 42;
    snprintf(msg, n, "%s", e && strlen(e) > 1 ? e : "");
    return e && strlen(e) > 1 ? 4 : 0;
}
