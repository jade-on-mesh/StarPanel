// Location maps: the insides of contested zones, the Executive Hangar, stations and more, from the
// player's own game files (the bridge's roommap.rs). A view of the star map page.
//
// The panel asks for a map and a deck (vmfd_send_plan) and gets two pictures, for itself alone:
// kind 12, the deck's floor and walls as runs, and kind 13, lines of text, tab-separated:
//   T map deck title | Z height (a line a deck, from the top) | D revision of the deck picture
//   S spot mark level x y deck name | K door card(-1) door's name, where the card is
//   R a b from to how | P x y deck (the way, point by point) | L map here group title | W a message
//   G spot (a place your planned route goes to)
//   Y x y deck age (where you are, and how many seconds ago that was)
//
// Tap a mark, then another: the way between them on foot. Find lists everything, and which card
// opens which door.

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "vmfd_ui_int.h"
#include "vmfd_internal.h"

#ifndef VMFD_LV_BUILTIN_MEM

#define MAX_SPOTS 160
#define MAX_KEYS 24
#define MAX_PATH 220
#define MAX_MAPS 64
#define MAX_DECKS 16

typedef struct { int16_t id, x, y; int8_t deck; char mark; const char *name; } spot_t;
typedef struct { int16_t door, card; const char *name, *where; } pkey_t;
typedef struct { float x, y; int8_t deck; } way_t;
typedef struct { int16_t map; bool here; const char *group, *title; } place_t;
typedef struct {
    char *text;                    // the lines, cut up in place
    int ns, nk, np, nm, nd, map, deck, a, b;
    int32_t deck_rev;
    int16_t z[MAX_DECKS];
    const char *title, *from, *to, *how, *msg;
    spot_t s[MAX_SPOTS];
    pkey_t k[MAX_KEYS];
    way_t p[MAX_PATH];
    place_t m[MAX_MAPS];
    bool you;
    way_t me;
    int32_t me_age;                // when the lines came
    int ng;
    int16_t g[12];                 // where the planned route goes
    uint32_t me_at;
} info_t;
#define YOU (-2)                   // in place of a spot: where you are
#define ROUTE (-3)                 // in place of both: the route planned (the list the Route key opens)

static info_t *P;                  // what's on the map
static uint32_t s_gen;             // the lines' picture it's from
static int s_want_map = -1, s_want_deck = -1, s_a = -1, s_b = -1;
static bool s_asked;               // waiting for an answer
static uint32_t s_ask_at;
static float s_cx, s_cy, s_ppm;    // the middle of the view (m) and pixels a metre; 0: fit it
static int s_fit_map = -2, s_fit_deck = -2;
static bool s_to_way;              // show the whole way once it's here
static int s_moved;
static bool s_find_me;             // Me was pressed: the next position picks the map and the middle of the view
static uint32_t s_find_at;
static int32_t s_fix_age = -1;
static uint16_t *s_px;             // the drawn plan
static size_t s_px_cap;
static lv_image_dsc_t s_img;
static uint32_t s_drawn;           // what the drawn plan shows, so it's only drawn again when it changes
static char s_here[64];            // where you were when the list was asked for

static void ask(void) {
    vmfd_planet_t d;
    vmfd_send_plan((int16_t)s_want_map, (int8_t)s_want_deck, (int16_t)s_a, (int16_t)s_b, vmfd_planet(12, &d) ? d.rev : 0);
    s_asked = true;
    s_ask_at = vmfd_millis();
}

static char *field(char **c) {     // the next field of a line
    char *f = *c;
    if (!f) return (char *)"";
    char *t = strchr(f, '\t');
    if (t) { *t = 0; *c = t + 1; } else *c = NULL;
    return f;
}

static void parse(const vmfd_planet_t *pt) {
    size_t n = (size_t)pt->w * pt->h * 2;
    if (!P) P = calloc(1, sizeof *P);
    if (!P) return;
    char *t = realloc(P->text, n + 1);
    if (!t) return;
    memcpy(t, pt->px, n);
    t[n] = 0;
    memset(P, 0, sizeof *P);
    P->text = t;
    P->map = -1;
    P->a = P->b = -1;
    P->title = P->from = P->to = P->how = "";
    for (char *l = t, *next; l && *l; l = next) {
        next = strchr(l, '\n');
        if (next) *next++ = 0;
        char *c = l;
        char k = *field(&c);
        if (k == 'T') { P->map = atoi(field(&c)); P->deck = atoi(field(&c)); P->title = field(&c); }
        else if (k == 'Z' && P->nd < MAX_DECKS) P->z[P->nd++] = (int16_t)atoi(field(&c));
        else if (k == 'D') P->deck_rev = (int32_t)strtol(field(&c), NULL, 10);
        else if (k == 'S' && P->ns < MAX_SPOTS) {
            spot_t *s = &P->s[P->ns++];
            s->id = (int16_t)atoi(field(&c));
            s->mark = *field(&c);
            field(&c);
            s->x = (int16_t)atoi(field(&c));
            s->y = (int16_t)atoi(field(&c));
            s->deck = (int8_t)atoi(field(&c));
            s->name = field(&c);
        } else if (k == 'K' && P->nk < MAX_KEYS) {
            pkey_t *q = &P->k[P->nk++];
            q->door = (int16_t)atoi(field(&c));
            q->card = (int16_t)atoi(field(&c));
            q->name = field(&c);
            q->where = field(&c);
        } else if (k == 'R') { P->a = atoi(field(&c)); P->b = atoi(field(&c)); P->from = field(&c); P->to = field(&c); P->how = field(&c); }
        else if (k == 'P' && P->np < MAX_PATH) {
            way_t *w = &P->p[P->np++];
            w->x = (float)atof(field(&c));
            w->y = (float)atof(field(&c));
            w->deck = (int8_t)atoi(field(&c));
        } else if (k == 'L' && P->nm < MAX_MAPS) {
            place_t *m = &P->m[P->nm++];
            m->map = (int16_t)atoi(field(&c));
            m->here = *field(&c) == '1';
            m->group = field(&c);
            m->title = field(&c);
        } else if (k == 'Y') {
            P->you = true;
            P->me.x = (float)atof(field(&c));
            P->me.y = (float)atof(field(&c));
            P->me.deck = (int8_t)atoi(field(&c));
            P->me_age = atoi(field(&c));
            P->me_at = vmfd_millis();
        } else if (k == 'G' && P->ng < 12) P->g[P->ng++] = (int16_t)atoi(field(&c));
        else if (k == 'W') P->msg = field(&c);
    }
}

static const spot_t *spot(int id) {
    for (int i = 0; P && i < P->ns; i++) if (P->s[i].id == id) return &P->s[i];
    return NULL;
}

// The deck's picture, if it's this deck's.
typedef struct { int w, h; float x0, y1, mpp; const uint8_t *at, *runs; size_t nruns; uint32_t gen; } deck_t;
static uint32_t rd32(const uint8_t *b) { return b[0] | (b[1] << 8) | (b[2] << 16) | ((uint32_t)b[3] << 24); }
static bool deck(deck_t *d) {
    vmfd_planet_t p;
    if (!P || P->map < 0 || !vmfd_planet(12, &p) || p.rev != P->deck_rev) return false;
    const uint8_t *b = (const uint8_t *)p.px;
    size_t n = (size_t)p.w * p.h * 2;
    if (n < 24) return false;
    d->w = b[0] | (b[1] << 8);
    d->h = b[2] | (b[3] << 8);
    float f[3];
    memcpy(f, b + 4, sizeof f);
    d->x0 = f[0];
    d->y1 = f[1];
    d->mpp = f[2];
    size_t head = 16 + (size_t)(d->h + 1) * 4;
    if (!d->w || !d->h || !(d->mpp > 0) || head > n) return false;
    d->at = b + 16;
    d->runs = b + head;
    d->nruns = n - head;
    d->gen = p.gen;
    return true;
}

static uint16_t mix565(uint32_t a, uint32_t b, int k) {   // k of 256 parts b
    int r = (int)((a >> 16 & 255) * (256 - k) + (b >> 16 & 255) * k) >> 8, g = (int)((a >> 8 & 255) * (256 - k) + (b >> 8 & 255) * k) >> 8, u = (int)((a & 255) * (256 - k) + (b & 255) * k) >> 8;
    return (uint16_t)((r >> 3) << 11 | (g >> 2) << 5 | u >> 3);
}

// Floor and walls into s_px, w x h, as the view has them.
static void draw_plan(const deck_t *d, int w, int h, float ppm) {
    uint16_t col[3] = {mix565(T->bg, T->bg, 0), mix565(T->bg, T->accent, 56), mix565(T->bg, T->text, 215)};
    uint8_t line[2048];
    if (w > (int)sizeof line) w = sizeof line;
    float left = s_cx - w / 2.0f / ppm, top = s_cy + h / 2.0f / ppm;     // metres
    float sx = d->mpp * ppm;                                             // screen pixels a plan pixel
    float ox = (d->x0 - left) * ppm;
    int stride = s_img.header.stride / 2;
    for (int y = 0; y < h; y++) {
        memset(line, 0, (size_t)w);
        float a = (d->y1 - top + y / ppm) / d->mpp, b = (d->y1 - top + (y + 1) / ppm) / d->mpp;
        int r0 = (int)floorf(a), r1 = (int)floorf(b);
        if (r1 <= r0) r1 = r0 + 1;
        for (int r = r0 < 0 ? 0 : r0; r < r1 && r < d->h; r++) {
            size_t i = rd32(d->at + (size_t)r * 4), e = rd32(d->at + (size_t)r * 4 + 4);
            if (e > d->nruns) break;
            for (int x = 0; i < e; i++) {
                int v = d->runs[i] >> 6, n = d->runs[i] & 63;
                if (v) {
                    int c0 = (int)(ox + x * sx), c1 = (int)(ox + (x + n) * sx);
                    if (c1 <= c0) c1 = c0 + 1;
                    if (c0 < 0) c0 = 0;
                    if (c1 > w) c1 = w;
                    for (int c = c0; c < c1; c++) if (line[c] < v) line[c] = (uint8_t)v;
                }
                x += n;
            }
        }
        uint16_t *o = s_px + (size_t)y * stride;
        for (int x = 0; x < w; x++) o[x] = col[line[x] > 2 ? 2 : line[x]];
    }
}

static bool overlaps(const lv_area_t *a, const lv_area_t *b) { return a->x1 <= b->x2 && a->x2 >= b->x1 && a->y1 <= b->y2 && a->y2 >= b->y1; }

static void words(lv_layer_t *layer, const lv_area_t *at, const char *t, const lv_font_t *f, uint32_t c) {
    lv_draw_label_dsc_t d;
    lv_draw_label_dsc_init(&d);
    d.font = f;
    d.text = t;
    d.text_local = 1;
    d.align = LV_TEXT_ALIGN_CENTER;
    d.color = C(T->bg);   // an edge round it, so it reads over walls
    static const int8_t E[4][2] = {{-1, 0}, {1, 0}, {0, -1}, {0, 1}};
    for (int i = 0; i < 4; i++) {
        lv_area_t s = *at;
        lv_area_move(&s, E[i][0], E[i][1]);
        lv_draw_label(layer, &d, &s);
    }
    d.color = C(c);
    lv_draw_label(layer, &d, at);
}

static void note(lv_layer_t *layer, const lv_area_t *a, const char *t) {
    lv_draw_label_dsc_t d;
    lv_draw_label_dsc_init(&d);
    d.font = F.body;
    d.text = t;
    d.text_local = 1;
    d.align = LV_TEXT_ALIGN_CENTER;
    d.color = C(T->text);
    int m = (a->y1 + a->y2) / 2, lh = lv_font_get_line_height(d.font);
    lv_area_t q = {a->x1 + 10, m - lh, a->x2 - 10, m + lh * 2};
    lv_draw_label(layer, &d, &q);
}

static void draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    if (w < 40 || h < 40) return;
    deck_t d;
    if (!deck(&d)) {
        note(layer, &a, P && P->msg ? P->msg : P && P->map >= 0 ? "Loading the map..." : P && P->nm ? "Tap Places to choose a map." : vmfd_link() == VMFD_LINK_NO_BRIDGE ? "Location maps come from the StarScreen app." : "Asking the StarScreen app for its maps...");
        return;
    }
    g_vmfd_step = "plan";
    float fit = fminf((w - 8) / (d.w * d.mpp), (h - 8) / (d.h * d.mpp));
    if (s_fit_map != P->map || s_fit_deck != P->deck) {
        bool other = s_fit_map != P->map;
        s_fit_map = P->map;
        s_fit_deck = P->deck;
        if (other) s_ppm = 0;      // another deck of the same map keeps the view
    }
    if (s_to_way && P->np > 1) {   // the whole way in view
        float x0 = 1e9f, x1 = -1e9f, y0 = 1e9f, y1 = -1e9f;
        for (int i = 0; i < P->np; i++) {
            x0 = fminf(x0, P->p[i].x); x1 = fmaxf(x1, P->p[i].x);
            y0 = fminf(y0, P->p[i].y); y1 = fmaxf(y1, P->p[i].y);
        }
        s_cx = (x0 + x1) / 2;
        s_cy = (y0 + y1) / 2;
        s_ppm = fminf(fminf((w - 40) / (x1 - x0 + 6), (h - (g_compact ? 60 : 90)) / (y1 - y0 + 6)), 12);
        s_cy += (g_compact ? 14 : 22) / s_ppm;   // clear of the words on top
        s_to_way = false;
    }
    if (s_ppm <= 0) { s_ppm = fit; s_cx = d.x0 + d.w * d.mpp / 2; s_cy = d.y1 - d.h * d.mpp / 2; }
    if (s_ppm < fit * 0.8f) s_ppm = fit * 0.8f;

    // The plan: drawn again only when the view, the deck or the theme changed. Half as fine when
    // there's no memory for all of it.
    int half = 1;
    size_t need = (size_t)((w + 1) & ~1) * h * 2;
    if (s_px_cap < need) {
        free(s_px);
        s_px_cap = 0;
        s_px = malloc(need);
        if (s_px) s_px_cap = need;
        else {
            size_t q = (size_t)((w / 2 + 2) & ~1) * (h / 2 + 1) * 2;
            s_px = malloc(q);
            if (!s_px) { note(layer, &a, "Not enough memory for the map."); g_vmfd_step = ""; return; }
            s_px_cap = q;
        }
        s_drawn = 0;
    }
    if (s_px_cap < need) half = 2;
    int pw = (w + half - 1) / half, ph = (h + half - 1) / half;
    uint32_t key = 2166136261u;
    uint32_t bits[8] = {d.gen, (uint32_t)w, (uint32_t)h, T->bg, T->accent ^ T->text};
    memcpy(&bits[5], &s_cx, 4);
    memcpy(&bits[6], &s_cy, 4);
    memcpy(&bits[7], &s_ppm, 4);
    for (int i = 0; i < 8; i++) key = (key ^ bits[i]) * 16777619u;
    if (!key) key = 1;
    if (key != s_drawn) {
        s_img.header.magic = LV_IMAGE_HEADER_MAGIC;
        s_img.header.cf = LV_COLOR_FORMAT_RGB565;
        s_img.header.w = (uint32_t)pw;
        s_img.header.h = (uint32_t)ph;
        s_img.header.stride = (uint32_t)((pw + 1) & ~1) * 2;
        s_img.data = (const uint8_t *)s_px;
        s_img.data_size = s_img.header.stride * (uint32_t)ph;
        draw_plan(&d, pw, ph, s_ppm / half);
        lv_image_cache_drop(&s_img);
        s_drawn = key;
    }
    lv_draw_image_dsc_t im;
    lv_draw_image_dsc_init(&im);
    im.src = &s_img;
    im.scale_x = im.scale_y = 256 * half;
    im.pivot.x = im.pivot.y = 0;
    lv_area_t ia = {a.x1, a.y1, a.x1 + pw - 1, a.y1 + ph - 1};
    lv_draw_image(layer, &im, &ia);

    int mx = (a.x1 + a.x2) / 2, my = (a.y1 + a.y2) / 2;
#define SX(x) (mx + (int)(((x) - s_cx) * s_ppm))
#define SY(y) (my - (int)(((y) - s_cy) * s_ppm))
    // The way: thick on this deck, thin where it's on another.
    lv_draw_line_dsc_t ln;
    lv_draw_line_dsc_init(&ln);
    // In a colour that stands out from the walls (in some themes OK is as white as they are).
    uint32_t way = T->ok, tries[] = {T->ok, T->accent2, T->accent, T->caution};
    for (int i = 0; i < 4; i++) {
        int df = 0;
        for (int k = 0; k < 24; k += 8) df += LV_ABS((int)(tries[i] >> k & 255) - (int)(T->text >> k & 255));
        if (df > 170) { way = tries[i]; break; }
    }
    ln.color = C(way);
    ln.round_start = ln.round_end = 1;
    for (int i = 1; i < P->np; i++) {
        const way_t *u = &P->p[i - 1], *v = &P->p[i];
        ln.p1.x = SX(u->x); ln.p1.y = SY(u->y); ln.p2.x = SX(v->x); ln.p2.y = SY(v->y);
        if ((ln.p1.x < a.x1 && ln.p2.x < a.x1) || (ln.p1.x > a.x2 && ln.p2.x > a.x2) || (ln.p1.y < a.y1 && ln.p2.y < a.y1) || (ln.p1.y > a.y2 && ln.p2.y > a.y2)) continue;
        bool here = u->deck == P->deck || v->deck == P->deck;
        ln.width = here ? (g_compact ? 3 : 5) : 1;
        ln.opa = here ? LV_OPA_COVER : LV_OPA_70;
        lv_draw_line(layer, &ln);
    }
    // The marks, then the rooms' names where there's room for them.
    lv_area_t used[96];
    int nu = 0, r = g_compact ? 7 : 10;
    const lv_font_t *mf = &lv_font_montserrat_12;
    for (int i = 0; i < P->ns; i++) {
        const spot_t *s = &P->s[i];
        bool on = s->id == s_a || s->id == s_b;
        for (int g = 0; s_a == ROUTE && g < P->ng; g++) on = on || P->g[g] == s->id;
        if (s->mark == '-' || (s->deck != P->deck && !on)) continue;
        int x = SX(s->x), y = SY(s->y);
        if (x < a.x1 + r || x > a.x2 - r || y < a.y1 + r || y > a.y2 - r) continue;
        bool lock = s->mark == 'D' || s->mark == 'P';
        uint32_t bg = on ? way : lock ? T->caution : T->accent;
        lv_draw_rect_dsc_t c;
        lv_draw_rect_dsc_init(&c);
        c.bg_color = C(bg);
        c.radius = LV_RADIUS_CIRCLE;
        c.border_width = 1;
        c.border_color = C(T->bg);
        int q = on ? r + 2 : r;
        lv_area_t ca = {x - q, y - q, x + q, y + q};
        lv_draw_rect(layer, &c, &ca);
        char t[2] = {s->mark, 0};
        lv_draw_label_dsc_t ld;
        lv_draw_label_dsc_init(&ld);
        ld.font = mf;
        ld.text = t;
        ld.text_local = 1;
        ld.align = LV_TEXT_ALIGN_CENTER;
        ld.color = lv_color_hex(vmfd_contrast(0x000000, bg) > vmfd_contrast(0xFFFFFF, bg) ? 0x000000 : 0xFFFFFF);
        int lh = lv_font_get_line_height(mf);
        lv_area_t ta = {x - q, y - lh / 2, x + q, y + lh / 2};
        lv_draw_label(layer, &ld, &ta);
        if (nu < 96) used[nu++] = ca;
    }
    // You: a ring with a dot, in the way's colour, and how old the position is.
    if (P->you) {
        int x = SX(P->me.x), y = SY(P->me.y), q = g_compact ? 9 : 13;
        if (x > a.x1 && x < a.x2 && y > a.y1 && y < a.y2) {
            lv_draw_rect_dsc_t c;
            lv_draw_rect_dsc_init(&c);
            c.radius = LV_RADIUS_CIRCLE;
            c.bg_color = C(T->bg);
            c.bg_opa = P->me.deck == P->deck ? LV_OPA_COVER : LV_OPA_50;
            c.border_width = g_compact ? 3 : 4;
            c.border_color = C(way);
            lv_area_t ca = {x - q, y - q, x + q, y + q};
            lv_draw_rect(layer, &c, &ca);
            c.border_width = 0;
            c.bg_color = C(T->text);
            c.bg_opa = LV_OPA_COVER;
            lv_area_t cd = {x - q / 3, y - q / 3, x + q / 3, y + q / 3};
            lv_draw_rect(layer, &c, &cd);
            int32_t age = P->me_age + (int32_t)((vmfd_millis() - P->me_at) / 1000);
            char yt[40];
            if (age < 60) snprintf(yt, sizeof yt, "You");
            else if (age < 5400) snprintf(yt, sizeof yt, "You, %d min ago", (int)(age / 60));
            else snprintf(yt, sizeof yt, "You, %d h ago", (int)((age + 1800) / 3600));
            const lv_font_t *yf = g_compact ? &lv_font_montserrat_12 : &lv_font_montserrat_14;
            int tw = lv_text_get_width(yt, (uint32_t)strlen(yt), yf, 0), th = lv_font_get_line_height(yf);
            lv_area_t t = {x - tw / 2 - 2, y + q + 2, x + tw / 2 + 2, y + q + 2 + th};
            if (t.y2 > a.y2) lv_area_move(&t, 0, -(2 * q + 4 + th));
            words(layer, &t, yt, yf, T->text);
            if (nu < 95) { used[nu++] = ca; used[nu++] = t; }
        }
    }
    const lv_font_t *rf = g_compact ? &lv_font_montserrat_12 : &lv_font_montserrat_14;
    int rh = lv_font_get_line_height(rf);
    for (int i = 0; i < P->ns; i++) {
        const spot_t *s = &P->s[i];
        if (s->mark != '-' || s->deck != P->deck) continue;
        int tw = lv_text_get_width(s->name, (uint32_t)strlen(s->name), rf, 0), x = SX(s->x), y = SY(s->y);
        // On its place, else just above or below it.
        for (int k = 0; k < 3; k++) {
            int yy = y + (k == 1 ? -(r + rh / 2 + 2) : k == 2 ? r + rh / 2 + 2 : 0);
            lv_area_t t = {x - tw / 2 - 2, yy - rh / 2, x + tw / 2 + 2, yy + rh / 2};
            if (t.x1 < a.x1 || t.x2 > a.x2 || t.y1 < a.y1 || t.y2 > a.y2) continue;
            bool hit = false;
            for (int u = 0; u < nu && !hit; u++) hit = overlaps(&t, &used[u]);
            if (hit) continue;
            words(layer, &t, s->name, rf, T->text);
            if (nu < 96) used[nu++] = t;
            break;
        }
    }
    // What's chosen, on top.
    char t[220] = "";
    const spot_t *sa = spot(s_a), *sb = spot(s_b);
    if (s_a == ROUTE) snprintf(t, sizeof t, P->a == ROUTE ? "%s  >  %s\n%s" : "No route planned yet: press Route.", P->from, P->to, P->how);
    else if (s_a == YOU && !sb && P->you) snprintf(t, sizeof t, "You are here.\nNow tap where you want to go.");
    else if ((sa || s_a == YOU) && sb && P->a == s_a && P->b == s_b) snprintf(t, sizeof t, "%s  >  %s\n%s", P->from, P->to, P->how);
    else if (sa && sb) snprintf(t, sizeof t, "%s  >  %s", sa->name, sb->name);
    else if (sa) snprintf(t, sizeof t, "%s\nNow tap where you want to go.", sa->name);
    else snprintf(t, sizeof t, "%s", P->title);
    if (P->msg) snprintf(t, sizeof t, "%s", P->msg);
    if (t[0]) {
        const lv_font_t *tf = g_compact ? &lv_font_montserrat_12 : &lv_font_montserrat_14;
        lv_point_t sz;
        lv_text_get_size(&sz, t, tf, 0, 0, w - 20, LV_TEXT_FLAG_NONE);
        lv_area_t b = {a.x1 + 2, a.y1 + 2, a.x1 + sz.x + 16, a.y1 + sz.y + 10};
        lv_draw_rect_dsc_t c;
        lv_draw_rect_dsc_init(&c);
        c.bg_color = C(T->bg);
        c.bg_opa = LV_OPA_90;
        c.border_width = 1;
        c.border_color = C(way);
        c.radius = T->radius > 6 ? 6 : T->radius;
        lv_draw_rect(layer, &c, &b);
        lv_draw_label_dsc_t ld;
        lv_draw_label_dsc_init(&ld);
        ld.font = tf;
        ld.text = t;
        ld.text_local = 1;
        ld.color = C(T->text);
        lv_area_t q = {b.x1 + 6, b.y1 + 4, b.x2 - 4, b.y2};
        lv_draw_label(layer, &ld, &q);
    }
    g_vmfd_step = "";
}

static void pick(int id) {
    if (s_a == -1 || s_a == ROUTE || s_b >= 0 || s_a == id) { s_a = id; s_b = -1; }
    else { s_b = id; s_to_way = true; }
    if (s_b >= 0) ask();
}

static void touch_cb(lv_event_t *e) {
    lv_event_code_t c = lv_event_get_code(e);
    lv_obj_t *o = lv_event_get_target(e);
    if (c == LV_EVENT_PRESSED) { s_moved = 0; return; }
    if (c == LV_EVENT_PRESSING) {
        lv_point_t v;
        lv_indev_get_vect(lv_indev_active(), &v);
        s_moved += LV_ABS(v.x) + LV_ABS(v.y);
        if (s_moved < 8 || (!v.x && !v.y) || s_ppm <= 0) return;
        s_cx -= v.x / s_ppm;
        s_cy += v.y / s_ppm;
        lv_obj_invalidate(o);
        return;
    }
    if (s_moved >= 8) return;      // it was dragged
    deck_t d;
    if (!deck(&d)) {
        if (P && P->nm) ui_plan_places_cb(NULL);
        return;
    }
    lv_point_t p;
    lv_indev_get_point(lv_indev_active(), &p);
    lv_area_t a;
    lv_obj_get_coords(o, &a);
    int mx = (a.x1 + a.x2) / 2, my = (a.y1 + a.y2) / 2, best = g_compact ? 26 : 34, id = -1;
    if (P->you) {
        int dx = SX(P->me.x) - p.x, dy = SY(P->me.y) - p.y, q = (int)sqrtf((float)(dx * dx + dy * dy));
        if (q < best / 2) { s_a = YOU; s_b = -1; lv_obj_invalidate(o); return; }
    }
    for (int i = 0; i < P->ns; i++) {
        if (P->s[i].deck != P->deck) continue;
        int dx = SX(P->s[i].x) - p.x, dy = SY(P->s[i].y) - p.y, q = (int)sqrtf((float)(dx * dx + dy * dy));
        if (q < best) { best = q; id = P->s[i].id; }
    }
    if (id >= 0) pick(id);
    else { bool had = s_b >= 0 || s_a == ROUTE; s_a = s_b = -1; if (had) ask(); }
    lv_obj_invalidate(o);
}

lv_obj_t *ui_plan(lv_obj_t *parent) {
    lv_obj_t *o = ui_box(parent);
    lv_obj_add_flag(o, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_SCROLLABLE | LV_OBJ_FLAG_SCROLL_CHAIN | LV_OBJ_FLAG_GESTURE_BUBBLE);
    lv_obj_add_event_cb(o, draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_add_event_cb(o, touch_cb, LV_EVENT_PRESSED, NULL);
    lv_obj_add_event_cb(o, touch_cb, LV_EVENT_PRESSING, NULL);
    lv_obj_add_event_cb(o, touch_cb, LV_EVENT_CLICKED, NULL);
    return o;
}

void ui_plan_update(lv_obj_t *o) {
    vmfd_planet_t t, d;
    static uint32_t s_deck_gen;
    if (vmfd_planet(13, &t) && t.gen != s_gen) {
        s_gen = t.gen;
        parse(&t);
        // Its message is only on the way to an answer, which can take a while the first time.
        s_ask_at = vmfd_millis();
        if (P && !P->msg) {
            if (s_find_me && P->map >= 0) {
                s_find_me = false;
                if (P->you) {
                    s_cx = P->me.x;
                    s_cy = P->me.y;
                    if (s_ppm < 3) s_ppm = 3;
                    s_fit_map = P->map;
                    if (s_b < 0) s_a = YOU;
                }
            }
            s_asked = P->map >= 0 && !(vmfd_planet(12, &d) && d.rev == P->deck_rev);
            if (P->map >= 0) { s_want_map = P->map; s_want_deck = P->deck; }
        } else if (P && P->msg && !strncmp(P->msg, "No map", 6)) s_asked = false;
        lv_obj_invalidate(o);
    }
    if (vmfd_planet(12, &d) && d.gen != s_deck_gen) {
        s_deck_gen = d.gen;
        if (P && d.rev == P->deck_rev) s_asked = false;
        lv_obj_invalidate(o);
    }
    if (vmfd_link() == VMFD_LINK_NO_BRIDGE) return;
    // Somewhere new, and no map chosen by hand: whatever is where you are now.
    const char *h = vmfd_get_s(VF_NAV_STATION);
    if (!h || !*h) h = vmfd_get_s(VF_LOC_PLACE);
    if (!h) h = "";
    bool moved = strncmp(h, s_here, sizeof s_here - 1) != 0;
    if (moved) snprintf(s_here, sizeof s_here, "%s", h);
    uint32_t now = vmfd_millis();
    // A new position (Me, Locate on NAV, or /showlocation typed by hand): the map moves with you.
    int32_t age = vmfd_i(VF_NAV_FIX_AGE, -1);
    bool fresh = age >= 0 && (s_fix_age < 0 || age < s_fix_age) && P;
    s_fix_age = age;
    if (fresh) {
        if (s_find_me) s_want_map = s_want_deck = -1;
        ask();
        return;
    }
    if (s_find_me && now - s_find_at > 12000 && !s_asked) {
        s_find_me = false;
        ui_toast("No position came back from the game", SEV_NONE);
    }
    // (The panel lets go of its pictures when it's short of memory.)
    deck_t dk;
    bool lost = P && P->map >= 0 && !s_asked && !deck(&dk);
    if (lost || (!P && !s_asked) || (moved && s_want_map < 0) || (s_asked && now - s_ask_at > (P && P->msg ? 45000u : 6000u))) ask();
}

void ui_plan_zoom(lv_obj_t *o, int dir) {
    if (!dir) s_ppm = 0;
    else s_ppm *= dir > 0 ? 1.4f : 1 / 1.4f;
    if (s_ppm > 40) s_ppm = 40;
    if (o) lv_obj_invalidate(o);
}

const char *ui_plan_title(void) { return P && P->map >= 0 ? P->title : "Location maps"; }

int ui_plan_decks(int *at, char *height, size_t n) {
    if (height && n) height[0] = 0;
    if (!P || P->map < 0 || P->deck < 0 || P->deck >= P->nd) return 0;
    if (at) *at = P->deck;
    if (height) snprintf(height, n, "%s%d m", P->z[P->deck] > 0 ? "+" : "", P->z[P->deck]);
    return P->nd;
}

// Where am I: types /showlocation, and shows the map you're on with you in the middle.
void ui_plan_me_cb(lv_event_t *e) {
    (void)e;
    if (vmfd_i(VF_NAV_LOCATE, 0) == 0) ui_toast("Type /showlocation in the game's chat", SEV_NONE);
    else {
        vmfd_send_nav(1, 0);
        ui_toast("Locating", SEV_NONE);
    }
    s_find_me = true;
    s_find_at = vmfd_millis();
}

void ui_plan_deck(int step) {   // down the list of decks is down the building
    if (!P || P->map < 0) return;
    int to = (s_want_deck < 0 ? P->deck : s_want_deck) + step;
    if (to < 0 || to >= P->nd) return;
    s_want_deck = to;
    ask();
}

// The picture and its words go when the page does: they're the biggest things here.
void ui_plan_reset(void) {
    free(s_px);
    s_px = NULL;
    s_px_cap = 0;
    s_drawn = 0;
}

static lv_obj_t *sheet_list(const char *title) {
    lv_obj_t *b = ui_sheet_open(title);
    lv_obj_set_flex_flow(b, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(b, g_compact ? 4 : 6, 0);
    lv_obj_add_flag(b, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(b, LV_DIR_VER);
    return b;
}
static lv_obj_t *sheet_row(lv_obj_t *b, const char *t, const char *under, lv_event_cb_t cb, int v, bool on) {
    lv_obj_t *k = ui_nav_btn(b, t, cb, (void *)(intptr_t)v, on);
    lv_obj_set_size(k, LV_PCT(98), under ? (g_compact ? 44 : 58) : (g_compact ? 30 : 40));
    lv_obj_t *l = lv_obj_get_child(k, 0);
    lv_label_set_long_mode(l, LV_LABEL_LONG_DOT);
    lv_obj_set_size(l, LV_PCT(94), lv_font_get_line_height(F.body));
    lv_obj_align(l, under ? LV_ALIGN_TOP_LEFT : LV_ALIGN_LEFT_MID, 8, under ? (g_compact ? 4 : 7) : 0);
    if (under) {
        lv_obj_t *u = ui_label(k, F.small, on ? T->on_accent : T->text, ui_up(under));
        lv_label_set_long_mode(u, LV_LABEL_LONG_DOT);
        lv_obj_set_size(u, LV_PCT(94), lv_font_get_line_height(F.small));
        lv_obj_align(u, LV_ALIGN_BOTTOM_LEFT, 8, g_compact ? -4 : -7);
    }
    return k;
}

static void place_cb(lv_event_t *e) {
    s_want_map = (int)(intptr_t)lv_event_get_user_data(e);
    s_want_deck = s_a = s_b = -1;
    s_to_way = false;
    ask();
    ui_sheet_close();
}
void ui_plan_places_cb(lv_event_t *e) {
    (void)e;
    if (!P || !P->nm) { ui_toast("The app hasn't sent its list of maps yet", SEV_NONE); return; }
    lv_obj_t *b = sheet_list("Location maps");
    const char *g = "";
    for (int i = 0; i < P->nm; i++) {
        if (strcmp(P->m[i].group, g)) ui_label(b, F.small, P->m[i].here ? T->ok : T->text, ui_up(P->m[i].group));
        g = P->m[i].group;
        sheet_row(b, P->m[i].title, NULL, place_cb, P->m[i].map, P->m[i].map == P->map);
    }
}

static void find_cb(lv_event_t *e) {
    const spot_t *s = spot((int)(intptr_t)lv_event_get_user_data(e));
    ui_sheet_close();
    if (!s) return;
    s_cx = s->x;
    s_cy = s->y;
    if (s_ppm < 2.5f) s_ppm = 2.5f;
    int dk = s->deck, id = s->id;
    if (s_a == ROUTE) s_a = s_b = -1;
    if (P->you && s_a == -1) s_a = YOU;   // from where you are, unless you've picked a start
    pick(id);
    if (dk != P->deck && s_b < 0) { s_want_deck = dk; ask(); }
}
static void door_cb(lv_event_t *e) {
    int i = (int)(intptr_t)lv_event_get_user_data(e);
    ui_sheet_close();
    if (!P || i >= P->nk) return;
    const pkey_t *k = &P->k[i];
    const spot_t *c = spot(k->card < 0 ? k->door : k->card);
    if (!c) return;
    s_want_deck = c->deck;
    if (k->card < 0) { s_a = k->door; s_b = -1; s_cx = c->x; s_cy = c->y; }
    else { s_a = k->card; s_b = k->door; s_to_way = true; }
    ask();
}
void ui_plan_find_cb(lv_event_t *e) {
    (void)e;
    if (!P || P->map < 0) { ui_plan_places_cb(NULL); return; }
    lv_obj_t *b = sheet_list(s_a != -1 && s_a != ROUTE && s_b < 0 ? "Where to?" : "Find on this map");
    if (P->nk) ui_label(b, F.small, T->text, ui_up("Which card opens which door"));
    for (int i = 0; i < P->nk; i++) sheet_row(b, P->k[i].name, P->k[i].where, door_cb, i, false);
    ui_label(b, F.small, T->text, ui_up("Everything on the map"));
    static const char ORDER[] = "DCPRFBH$SKL-";
    for (const char *o = ORDER; *o; o++)
        for (int i = 0; i < P->ns; i++)
            if (P->s[i].mark == *o) sheet_row(b, P->s[i].name, NULL, find_cb, P->s[i].id, P->s[i].id == s_a || P->s[i].id == s_b);
}

// Plan a route: cards you hold, where from, where to (the bridge's roomplan.rs).
void ui_plan_route_cb(lv_event_t *e) {
    (void)e;
    if (!P || P->map < 0) { ui_plan_places_cb(NULL); return; }
    ui_list_open_at(LIST_ROUTE, P->map);
}
void ui_plan_show_route(void) {
    s_a = s_b = ROUTE;
    s_to_way = true;
    ask();
}

// For the simulator's screenshots.
void ui_plan_show(int a, int b) { s_a = a; s_b = b; s_to_way = b >= 0 || a == ROUTE; }

#else   // the CYDs take no pictures

lv_obj_t *ui_plan(lv_obj_t *parent) { return ui_box(parent); }
void ui_plan_update(lv_obj_t *o) { (void)o; }
void ui_plan_zoom(lv_obj_t *o, int dir) { (void)o; (void)dir; }
void ui_plan_reset(void) {}
const char *ui_plan_title(void) { return ""; }
int ui_plan_decks(int *at, char *height, size_t n) { (void)at; if (n) height[0] = 0; return 0; }
void ui_plan_deck(int step) { (void)step; }
void ui_plan_places_cb(lv_event_t *e) { (void)e; }
void ui_plan_find_cb(lv_event_t *e) { (void)e; }
void ui_plan_me_cb(lv_event_t *e) { (void)e; }
void ui_plan_show(int a, int b) { (void)a; (void)b; }
void ui_plan_route_cb(lv_event_t *e) { (void)e; }
void ui_plan_show_route(void) {}

#endif
