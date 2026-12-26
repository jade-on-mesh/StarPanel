// SHIP (the cockpit's SELF STATUS: hologram, gimbal mode, group, shields) and MAP (a star map in
// the style of the mobiGlas map, drawn from the location hierarchy the game sends).
//
// The game sends no coordinates. The map is a chart of where you are: the system's star, its
// planets' orbits in order, and you on the body or place the hierarchy names. Distances are not
// to scale.
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <ctype.h>
#include "vmfd_ui_int.h"
#include "vmfd_line.h"

// ---- Star charts ----------------------------------------------------------------------------------

enum { BK_PLANET, BK_MOON, BK_BELT, BK_GATE, BK_STATION };

typedef struct {
    const char *name;
    uint8_t kind;
    int8_t parent;    // index of the parent body in the same system, -1 for the star
    uint8_t orbit;    // ring number around the parent (1 = innermost)
    int16_t angle;    // degrees around the parent, 0 = right, counter-clockwise on screen
    uint8_t lpoint;   // stations: the parent planet's Lagrange point they sit at (1-5), 0 = none
} chart_body_t;

typedef struct {
    const char *name;
    const chart_body_t *bodies;
    int count;
    char spectral;    // the star's spectral class: O B A F G K M
} chart_t;

// A star's colour by its spectral class, hot blue to cool red.
static uint32_t star_color(char cls) {
    switch (cls) {
        case 'O': return 0x9BB0FF;
        case 'B': return 0xAABFFF;
        case 'A': return 0xD5E0FF;
        case 'F': return 0xFFF8E0;
        case 'G': return 0xFFE066;
        case 'K': return 0xFFA54F;
        case 'M': return 0xFF6A4A;
        default: return T->caution;
    }
}

static const chart_body_t STANTON[] = {
    {"Hurston", BK_PLANET, -1, 1, 200},
    {"Crusader", BK_PLANET, -1, 2, 40},
    {"Aaron Halo", BK_BELT, -1, 3, 0},
    {"ArcCorp", BK_PLANET, -1, 4, 300},
    {"microTech", BK_PLANET, -1, 5, 120},
    {"Pyro Gateway", BK_GATE, -1, 6, 160},
    {"Nyx Gateway", BK_GATE, -1, 6, 330},
    {"Arial", BK_MOON, 0, 1, 30}, {"Aberdeen", BK_MOON, 0, 2, 140}, {"Magda", BK_MOON, 0, 3, 250}, {"Ita", BK_MOON, 0, 4, 320},
    {"Cellin", BK_MOON, 1, 1, 60}, {"Daymar", BK_MOON, 1, 2, 190}, {"Yela", BK_MOON, 1, 3, 300},
    {"Lyria", BK_MOON, 3, 1, 70}, {"Wala", BK_MOON, 3, 2, 230},
    {"Calliope", BK_MOON, 4, 1, 20}, {"Clio", BK_MOON, 4, 2, 150}, {"Euterpe", BK_MOON, 4, 3, 270},
};

static const chart_body_t PYRO[] = {
    {"Pyro I", BK_PLANET, -1, 1, 90},
    {"Monox", BK_PLANET, -1, 2, 220},
    {"Bloom", BK_PLANET, -1, 3, 10},
    {"Pyro IV", BK_PLANET, -1, 4, 150},
    {"Pyro V", BK_PLANET, -1, 5, 280},
    {"Terminus", BK_PLANET, -1, 6, 60},
    {"Stanton Gateway", BK_GATE, -1, 7, 200},
    {"Nyx Gateway", BK_GATE, -1, 7, 330},
    {"Ignis", BK_MOON, 4, 1, 20}, {"Vatra", BK_MOON, 4, 2, 80}, {"Adir", BK_MOON, 4, 3, 140},
    {"Fairo", BK_MOON, 4, 4, 200}, {"Fuego", BK_MOON, 4, 5, 260}, {"Vuur", BK_MOON, 4, 6, 320},
};

static const chart_body_t NYX[] = {
    {"Nyx I", BK_PLANET, -1, 1, 330},
    {"Nyx II", BK_PLANET, -1, 2, 150},
    {"Glaciem Ring", BK_BELT, -1, 3, 0},
    {"Nyx III", BK_PLANET, -1, 4, 60},
    {"Keeger Belt", BK_BELT, -1, 5, 0},
    {"Stanton Gateway", BK_GATE, -1, 6, 230},
    {"Pyro Gateway", BK_GATE, -1, 6, 110},
    {"Delamar", BK_MOON, 2, 1, 210},
    {"People's Service Station Delta", BK_STATION, 0, 0, 0, 1},   // Nyx I L1
};

static const chart_t CHARTS[] = {
    {"Stanton", STANTON, sizeof STANTON / sizeof STANTON[0], 'G'},   // G-type main sequence
    {"Pyro", PYRO, sizeof PYRO / sizeof PYRO[0], 'K'},               // K-type flare star
    {"Nyx", NYX, sizeof NYX / sizeof NYX[0], 'F'},                   // F-type main sequence
};

// Names match ignoring case, spaces and punctuation (the game may write People’s or People's).
static bool same(const char *a, const char *b) {
    if (!a || !b) return false;
    for (;;) {
        while (*a && !isalnum((unsigned char)*a)) a++;
        while (*b && !isalnum((unsigned char)*b)) b++;
        if (!*a || !*b) return !*a && !*b;
        if (tolower((unsigned char)*a) != tolower((unsigned char)*b)) return false;
        a++, b++;
    }
}

static const chart_t *chart_for(const char *system) {
    if (!system) return NULL;
    for (size_t i = 0; i < sizeof CHARTS / sizeof CHARTS[0]; i++)
        if (same(CHARTS[i].name, system)) return &CHARTS[i];
    return NULL;
}

static int body_index(const chart_t *c, const char *name) {
    if (!c || !name || !*name) return -1;
    for (int i = 0; i < c->count; i++)
        if (same(c->bodies[i].name, name)) return i;
    return -1;
}

static int hash_angle(const char *s) {
    uint32_t h = 2166136261u;
    for (; s && *s; s++) h = (h ^ (uint8_t)tolower((unsigned char)*s)) * 16777619u;
    return (int)(h % 360);
}

// Where you are on a chart: the deepest named level that the chart knows, plus a place name for
// what it doesn't (a station, an outpost).
typedef struct {
    const chart_t *chart;
    const char *system;
    int body;            // chart index of the body you're at, -1: the star's space
    int planet;          // the planet that body orbits (or the body itself)
    const char *place;   // the innermost named place the chart doesn't know, or NULL
    const char *crumbs[5];
    int ncrumbs;
} where_t;

static void locate(where_t *w) {
    memset(w, 0, sizeof *w);
    w->body = w->planet = -1;
    w->system = vmfd_get_s(VF_LOC_SYSTEM);
    w->chart = chart_for(w->system);
    const char *lv[4] = {vmfd_get_s(VF_LOC_L2), vmfd_get_s(VF_LOC_L3), vmfd_get_s(VF_LOC_L4), vmfd_get_s(VF_LOC_L5)};
    if (w->system && *w->system) w->crumbs[w->ncrumbs++] = w->system;
    for (int i = 0; i < 4; i++) {
        if (!lv[i] || !*lv[i]) break;
        w->crumbs[w->ncrumbs++] = lv[i];
        int b = body_index(w->chart, lv[i]);
        if (b >= 0) { w->body = b; w->place = NULL; }
        else w->place = lv[i];
    }
    if (w->body >= 0 && w->chart->bodies[w->body].kind == BK_STATION) {
        w->planet = -1;  // a station in open space: shown on the system view
    } else if (w->body >= 0) {
        int b = w->body;
        while (w->chart->bodies[b].parent >= 0 && w->chart->bodies[b].kind == BK_MOON) b = w->chart->bodies[b].parent;
        w->planet = b;
    }
}

// ---- Map drawing ------------------------------------------------------------------------------------

typedef struct {
    uint8_t view;   // 0 system, 1 local
    uint32_t key;   // what was drawn, to redraw only on change
} map_t;

static lv_obj_t *s_map, *s_crumb, *s_keys[2], *s_map_note;
static lv_obj_t *s_globe;   // the body you're on, when VerseGuide knows where you are on it
static bool s_globe_on;
static lv_obj_t *s_station;   // the station you're at, in the same place
static bool s_station_on;
static lv_obj_t *s_plan, *s_plan_bar, *s_plan_z, *s_keybox, *s_focus_btn;   // the location map, its buttons, the deck's height; the keys it takes the place of
static uint8_t s_map_view;

// The chart's camera: orbits seen from above at an angle, as the mobiGlas shows them. Drag across
// to turn the chart, up and down to change the angle; + and - zoom.
static float TILT = 0.42f, s_map_rot = 0, s_map_zoom = 1.0f;
static bool s_focus_you = true;   // zoom keeps you in place (true) or the star / planet (false)

static void ell_point(int cx, int cy, float rx, float ry, int deg, int32_t *x, int32_t *y) {
    float a = (deg + s_map_rot) * 3.14159265f / 180.0f;
    *x = cx + (int32_t)(rx * cosf(a));
    *y = cy - (int32_t)(ry * sinf(a));
}

// A station at its planet's Lagrange point on the system view: L1 inside the orbit towards the
// star, L2 outside, L3 opposite, L4 ahead and L5 behind by 60 degrees.
static void lpoint_pos(const chart_t *c, int idx, int cx, int cy, float step, int32_t *x, int32_t *y) {
    const chart_body_t *s = &c->bodies[idx], *p = &c->bodies[s->parent];
    float R = step * (p->orbit + 0.3f), r = R;
    int a = p->angle;
    switch (s->lpoint) {
        case 1: r = R * 0.82f; break;
        case 2: r = R * 1.18f; break;
        case 3: a += 180; break;
        case 4: a += 60; break;
        case 5: a -= 60; break;
    }
    ell_point(cx, cy, r, r * TILT, a, x, y);
}

static void draw_ellipse(lv_layer_t *layer, int cx, int cy, float rx, float ry, uint32_t col, lv_opa_t opa, int dash) {
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    l.color = C(col);
    l.opa = opa;
    l.width = 1;
    int steps = 72;
    for (int i = 0; i < steps; i++) {
        if (dash && (i % 2)) continue;
        int32_t x1, y1, x2, y2;
        ell_point(cx, cy, rx, ry, i * 360 / steps, &x1, &y1);
        ell_point(cx, cy, rx, ry, (i + 1) * 360 / steps, &x2, &y2);
        if (x1 == x2 && y1 == y2) continue;   // a zero-length line upsets LVGL's line drawer
        l.p1.x = x1; l.p1.y = y1; l.p2.x = x2; l.p2.y = y2;
        lv_draw_line(layer, &l);
    }
}

static void draw_dot(lv_layer_t *layer, int x, int y, int r, uint32_t col, lv_opa_t opa, bool ring) {
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.radius = LV_RADIUS_CIRCLE;
    if (ring) {
        d.bg_opa = LV_OPA_TRANSP;
        d.border_color = C(col);
        d.border_width = 1;
        d.border_opa = opa;
    } else {
        d.bg_color = C(col);
        d.bg_opa = opa;
    }
    lv_area_t a = {x - r, y - r, x + r, y + r};
    lv_draw_rect(layer, &d, &a);
}

static void draw_text(lv_layer_t *layer, int x, int y, const char *txt, const lv_font_t *f, uint32_t col, lv_opa_t opa, bool centre) {
    lv_draw_label_dsc_t d;
    lv_draw_label_dsc_init(&d);
    d.font = f;
    d.color = C(col);
    d.opa = opa;
    d.text = ui_up(txt);
    d.text_local = 1;
    lv_point_t sz;
    lv_text_get_size(&sz, d.text, f, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
    lv_area_t a;
    a.x1 = centre ? x - sz.x / 2 : x;
    a.y1 = y - sz.y / 2;
    a.x2 = a.x1 + sz.x;
    a.y2 = a.y1 + sz.y;
    lv_draw_label(layer, &d, &a);
}

// The "you are here" marker: a ring with a chevron in it, in the good colour, as on the mobiGlas.
static void draw_you(lv_layer_t *layer, int x, int y, int r) {
    uint32_t g = T->ok;
    draw_dot(layer, x, y, r + 3, g, LV_OPA_30, false);
    draw_dot(layer, x, y, r, g, LV_OPA_COVER, true);
    lv_draw_triangle_dsc_t t;
    lv_draw_triangle_dsc_init(&t);
    t.bg_color = C(g);
    t.bg_opa = LV_OPA_COVER;
    t.p[0].x = x;           t.p[0].y = y - r * 2 / 3;
    t.p[1].x = x + r / 2;   t.p[1].y = y + r / 2;
    t.p[2].x = x - r / 2;   t.p[2].y = y + r / 2;
    lv_draw_triangle(layer, &t);
}

// A mission waypoint: a diamond in the caution colour.
static void draw_waypoint(lv_layer_t *layer, int x, int y, int r, const char *label, const lv_font_t *f) {
    lv_draw_triangle_dsc_t t;
    lv_draw_triangle_dsc_init(&t);
    t.bg_color = C(T->caution);
    t.bg_opa = LV_OPA_COVER;
    t.p[0].x = x; t.p[0].y = y - r; t.p[1].x = x + r; t.p[1].y = y; t.p[2].x = x; t.p[2].y = y + r;
    lv_draw_triangle(layer, &t);
    t.p[1].x = x - r;
    lv_draw_triangle(layer, &t);
    draw_text(layer, x, y - r - lv_font_get_line_height(f) / 2 - 1, label, f, T->caution, LV_OPA_COVER, true);
}

// The mission waypoint on a chart. pos(i) gives a body's position on the view shown,
// or false when it isn't on it.
typedef bool (*body_pos_fn)(int idx, int32_t *x, int32_t *y, void *ctx);
// A contract accepted in the last minute: its place pulses on the map (and the map redraws for it).
static bool msn_fresh(void) {
    int64_t now = 0, since = 0;
    if (!vmfd_b(VF_HAS_CONTRACT) || !vmfd_get_l(VF_GAME_TIME_MS, &now) || !vmfd_get_l(VF_CONTRACT_SINCE_MS, &since) || since <= 0) return false;
    return now - since >= 0 && now - since < 60000;
}

static void draw_markers(lv_layer_t *layer, const chart_t *c, body_pos_fn pos, void *ctx, const lv_font_t *f) {
    if (!c) return;
    const char *mp = vmfd_get_s(VF_MSN_PLACE);
    int mi = body_index(c, mp);
    int32_t x, y;
    if (mi >= 0 && vmfd_b(VF_HAS_CONTRACT) && pos(mi, &x, &y, ctx)) {
        if (msn_fresh()) {
            // Just accepted: rings spreading out from the place, and its name on the marker.
            uint32_t t = lv_tick_get();
            int base = g_compact ? 8 : 12, grow = g_compact ? 14 : 22;
            for (int k = 0; k < 2; k++) {
                uint32_t ph = (t + k * 600) % 1200;
                lv_draw_arc_dsc_t a;
                lv_draw_arc_dsc_init(&a);
                a.center.x = x; a.center.y = y;
                a.radius = (uint16_t)(base + grow * ph / 1200);
                a.start_angle = 0; a.end_angle = 360;
                a.width = 2;
                a.color = C(T->caution);
                a.opa = (lv_opa_t)(LV_OPA_COVER - (LV_OPA_COVER * ph / 1200));
                lv_draw_arc(layer, &a);
            }
            draw_waypoint(layer, x - 16, y - 10, g_compact ? 5 : 8, mp, f);
        } else {
            draw_waypoint(layer, x - 16, y - 10, g_compact ? 4 : 6, "MSN", f);
        }
    }
    // Starglance wingmates at the body they're at (or heading to, hollow), with their initial.
    if (vmfd_i(VF_WING_SRC, 0) != 2) return;
    int stack[64] = {0};
    for (int i = 0; i < 6; i++) {
        const char *d = vmfd_get_s((uint16_t)(VF_WINGB0 + i));
        const char *who = vmfd_get_s((uint16_t)(VF_WING0 + i));
        if (!d || !who || !*who) continue;
        const char *bar = strchr(d, '|');
        if (!bar) continue;
        char place[48];
        const char *ps = bar + 1;
        bool going = *ps == '>';
        // The body is the 7th field; the place (2nd) is the fallback.
        const char *bp = d;
        for (int f = 0; f < 6 && bp; f++) { bp = strchr(bp, '|'); if (bp) bp++; }
        if (bp && *bp) ps = bp;
        else if (going) ps++;
        size_t n = strcspn(ps, "|");
        if (n >= sizeof place) n = sizeof place - 1;
        memcpy(place, ps, n);
        place[n] = 0;
        int bi = body_index(c, place);
        if (bi < 0 || !pos(bi, &x, &y, ctx)) continue;
        int k = bi < 64 ? stack[bi]++ : 0;
        int r = g_compact ? 5 : 7;
        int wx = x + 14 + k * (2 * r + 3), wy = y - 12;
        lv_draw_arc_dsc_t a;
        lv_draw_arc_dsc_init(&a);
        a.center.x = wx; a.center.y = wy; a.radius = r; a.start_angle = 0; a.end_angle = 360;
        a.width = going ? 2 : r;
        a.color = C(T->accent);
        lv_draw_arc(layer, &a);
        char ini[2] = {who[0], 0};
        draw_text(layer, wx, wy, ini, f, going ? T->accent : T->on_accent, LV_OPA_COVER, true);
    }
}

typedef struct { const chart_t *c; int cx, cy; float step; int planet; } pos_ctx_t;

// System view: a moon shows at its planet.
static bool sys_pos(int idx, int32_t *x, int32_t *y, void *v) {
    pos_ctx_t *p = v;
    const chart_body_t *b = &p->c->bodies[idx];
    if (b->kind == BK_STATION && b->parent >= 0) { lpoint_pos(p->c, idx, p->cx, p->cy, p->step, x, y); return true; }
    int ang = b->angle;
    while (b->parent >= 0) { ang = b->angle; b = &p->c->bodies[b->parent]; }
    if (b->kind == BK_BELT) {
        // A body in a belt (Delamar in the Glaciem Ring): on the ring at its own angle.
        if (b == &p->c->bodies[idx]) return false;
        float rx = p->step * (b->orbit + 0.3f), ry = rx * TILT;
        ell_point(p->cx, p->cy, rx, ry, ang, x, y);
        return true;
    }
    float rx = p->step * (b->orbit + 0.3f), ry = rx * TILT;
    ell_point(p->cx, p->cy, rx, ry, b->angle, x, y);
    return true;
}

// Local view: the planet in the middle and its moons.
static bool local_pos(int idx, int32_t *x, int32_t *y, void *v) {
    pos_ctx_t *p = v;
    const chart_body_t *b = &p->c->bodies[idx];
    if (idx == p->planet) { *x = p->cx; *y = p->cy; return true; }
    if (b->parent != p->planet) return false;
    float rx = p->step * (b->orbit + 0.9f), ry = rx * TILT;
    ell_point(p->cx, p->cy, rx, ry, b->angle, x, y);
    return true;
}

// A shorter label for long place names on the chart: "People's Service Station Delta" -> "PSS Delta".
static const char *short_name(const char *n) {
    static char buf[48];
    if (!n) return "";
    const char *pss = "People's Service Station ";
    if (!strncmp(n, pss, strlen(pss))) { snprintf(buf, sizeof buf, "PSS %s", n + strlen(pss)); return buf; }
    return n;
}

// Where you are on the system view, for a star at (cx, cy) and this ring step.
static void sys_you(const where_t *W, int cx, int cy, float step, int rings, int32_t *x, int32_t *y) {
    const chart_t *c = W->chart;
    if (c && W->body >= 0 && c->bodies[W->body].kind == BK_STATION && c->bodies[W->body].parent >= 0) {
        lpoint_pos(c, W->body, cx, cy, step, x, y);
        return;
    }
    if (c && W->planet >= 0) {
        const chart_body_t *b = &c->bodies[W->planet];
        float rx = step * (b->orbit + 0.3f), ry = rx * TILT;
        ell_point(cx, cy, rx, ry, b->kind == BK_BELT ? 210 : b->angle, x, y);
        return;
    }
    if (W->place) {
        float rx = step * (rings + 0.6f) * 0.8f, ry = rx * TILT;
        ell_point(cx, cy, rx, ry, hash_angle(W->place), x, y);
        return;
    }
    *x = cx + (int)step / 2;
    *y = cy;
}

// Where you are on the local view, for the planet at (cx, cy).
static void local_you(const where_t *W, int cx, int cy, float step, int32_t *x, int32_t *y) {
    const chart_t *c = W->chart;
    int pr = (int)(step * 0.55f);
    *x = cx;
    *y = cy - pr;
    if (W->body >= 0 && W->body != W->planet && c->bodies[W->body].parent == W->planet) {
        const chart_body_t *b = &c->bodies[W->body];
        float rx = step * (b->orbit + 0.9f), ry = rx * TILT;
        ell_point(cx, cy, rx, ry, b->angle, x, y);
    } else if (W->body == W->planet && W->place) {
        int ang = hash_angle(W->place);
        *x = cx + (int)(pr * cosf((ang + s_map_rot) * 0.01745f));
        *y = cy - (int)(pr * sinf((ang + s_map_rot) * 0.01745f) * TILT * 2.0f);
    }
}

static void map_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    int cx = a.x1 + w / 2, cy = a.y1 + h / 2;
    where_t W;
    locate(&W);
    const lv_font_t *tiny = g_compact ? &lv_font_montserrat_12 : F.small;
    uint32_t orbit = T->accent2, label = T->text, faint = T->dim;

    // Guide lines through the centre, as on the mobiGlas.
    lv_draw_line_dsc_t gl;
    lv_draw_line_dsc_init(&gl);
    gl.color = C(T->line);
    gl.opa = LV_OPA_50;
    gl.width = 1;
    gl.dash_width = 3;
    gl.dash_gap = 4;
    gl.p1.x = cx; gl.p1.y = a.y1 + 4; gl.p2.x = cx; gl.p2.y = a.y2 - 4;
    lv_draw_line(layer, &gl);
    gl.p1.x = a.x1 + 4; gl.p1.y = cy; gl.p2.x = a.x2 - 4; gl.p2.y = cy;
    lv_draw_line(layer, &gl);

    if (!W.system || !*W.system) {
        draw_text(layer, cx, cy, "Location unknown", F.body, faint, LV_OPA_COVER, true);
        return;
    }
    const chart_t *c = W.chart;

    bool close_up = s_map_view == 1 && (s_globe_on || s_station_on);   // the body or station has its own object
    if (!close_up && (s_map_view == 0 || W.planet < 0)) {
        // System view: star, orbits, planets, belts, gateways.
        int mx = g_compact ? 50 : 64;   // room for labels at the ends of the widest orbit
        float rmax = (w / 2 - mx) < (h / 2 - 14) / TILT ? (w / 2 - mx) : (h / 2 - 14) / TILT;
        int rings = 1;
        if (c) for (int i = 0; i < c->count; i++) if (c->bodies[i].parent < 0 && c->bodies[i].orbit > rings) rings = c->bodies[i].orbit;
        float step1 = rmax / (rings + 0.3f);
        float step = step1 * s_map_zoom;
        if (s_focus_you) {
            // Zoom about where you are: you stay put on screen, the chart grows around you.
            int32_t ox, oy;
            sys_you(&W, 0, 0, step1, rings, &ox, &oy);
            cx -= (int)(ox * (s_map_zoom - 1));
            cy -= (int)(oy * (s_map_zoom - 1));
        }
        uint32_t sc = star_color(c ? c->spectral : 0);
        draw_dot(layer, cx, cy, g_compact ? 5 : 8, sc, LV_OPA_30, false);
        draw_dot(layer, cx, cy, g_compact ? 3 : 4, sc, LV_OPA_COVER, false);
        draw_text(layer, a.x1 + 6, a.y1 + (g_compact ? 10 : 16), W.system, g_compact ? F.body : F.value, label, LV_OPA_COVER, false);
        int32_t you_x = -1, you_y = -1;
        if (c) {
            for (int i = 0; i < c->count; i++) {
                const chart_body_t *b = &c->bodies[i];
                if (b->parent >= 0) continue;
                float rx = step * (b->orbit + 0.3f), ry = rx * TILT;
                bool here = i == W.planet;
                if (b->kind == BK_BELT) {
                    draw_ellipse(layer, cx, cy, rx, ry, orbit, LV_OPA_40, 1);
                    draw_ellipse(layer, cx, cy, rx + 3, ry + 2, orbit, LV_OPA_20, 1);
                    int32_t lx, ly;
                    ell_point(cx, cy, rx, ry, 64, &lx, &ly);
                    if (!g_compact) draw_text(layer, lx + 24, ly - 8, b->name, tiny, faint, LV_OPA_COVER, true);
                    if (here) ell_point(cx, cy, rx, ry, 210, &you_x, &you_y);
                    continue;
                }
                if (b->kind == BK_PLANET) draw_ellipse(layer, cx, cy, rx, ry, orbit, here ? LV_OPA_80 : LV_OPA_40, 0);
                int32_t x, y;
                ell_point(cx, cy, rx, ry, b->angle, &x, &y);
                if (b->kind == BK_GATE) {
                    draw_dot(layer, x, y, g_compact ? 3 : 4, label, LV_OPA_COVER, true);
                } else {
                    draw_dot(layer, x, y, g_compact ? 3 : 5, here ? T->ok : label, LV_OPA_COVER, false);
                }
                draw_text(layer, x, y + (g_compact ? 9 : 13), b->name, tiny, here ? label : faint, LV_OPA_COVER, true);
                if (here) { you_x = x; you_y = y; }
            }
        }
        // Stations at Lagrange points.
        if (c) {
            for (int i = 0; i < c->count; i++) {
                const chart_body_t *b = &c->bodies[i];
                if (b->kind != BK_STATION || b->parent < 0) continue;
                int32_t x, y;
                lpoint_pos(c, i, cx, cy, step, &x, &y);
                bool here = i == W.body;
                int r = g_compact ? 2 : 3;
                lv_draw_rect_dsc_t d;
                lv_draw_rect_dsc_init(&d);
                d.bg_color = C(here ? T->ok : label);
                d.bg_opa = LV_OPA_COVER;
                lv_area_t sq = {x - r, y - r, x + r, y + r};
                lv_draw_rect(layer, &d, &sq);
                static const char *LP[6] = {"", "L1", "L2", "L3", "L4", "L5"};
                if (!here && !g_compact && b->lpoint <= 5) draw_text(layer, x, y + 11, LP[b->lpoint], tiny, faint, LV_OPA_COVER, true);
            }
        }
        if (you_x < 0 || (c && W.body >= 0 && c->bodies[W.body].kind == BK_STATION)) {
            // A station, deep space or a place the chart doesn't know.
            int32_t x, y;
            sys_you(&W, cx, cy, step, rings, &x, &y);
            you_x = x; you_y = y;
        }
        draw_you(layer, you_x, you_y, g_compact ? 6 : 9);
        if (!W.place && c && W.body >= 0 && c->bodies[W.body].kind == BK_STATION)
            draw_text(layer, you_x + (g_compact ? 10 : 14), you_y - (g_compact ? 10 : 14), short_name(c->bodies[W.body].name), tiny, T->ok, LV_OPA_COVER, false);
        if (W.place) draw_text(layer, you_x + (g_compact ? 10 : 14), you_y - (g_compact ? 10 : 14), W.place, tiny, T->ok, LV_OPA_COVER, false);

        // The quantum jump in progress (the game sends one jump at a time, not the whole route):
        // a dashed line to the destination, a marker along it as you travel, the name and ETA.
        const char *dest = vmfd_get_s(VF_QT_DEST);
        int qts = vmfd_i(VF_QT_STATE, 0);
        if (dest && *dest && (qts == 3 || qts == 4)) {
            static char s_dest_seen[64];
            static float s_rem_start;
            float rem = vmfd_f(VF_QT_REMAINING, -1);
            if (strncmp(s_dest_seen, dest, sizeof s_dest_seen - 1)) {
                snprintf(s_dest_seen, sizeof s_dest_seen, "%s", dest);
                s_rem_start = 0;
            }
            if (rem > s_rem_start) s_rem_start = rem;
            char eta[48] = "";
            float es = vmfd_f(VF_QT_ETA, -1);
            if (qts == 4 && es >= 0) snprintf(eta, sizeof eta, "%d:%02d", (int)es / 60, (int)es % 60);
            else if (qts == 3) snprintf(eta, sizeof eta, "%s", ui_up("Aligning"));
            int di = body_index(c, dest);
            if (c && di >= 0 && c->bodies[di].kind != BK_BELT) {
                pos_ctx_t pq = {c, cx, cy, step, -1};
                int32_t x = cx, y = cy;
                if (!sys_pos(di, &x, &y, &pq)) { x = cx; y = cy; }
                lv_draw_line_dsc_t l;
                lv_draw_line_dsc_init(&l);
                l.color = C(T->accent);
                l.width = 2;
                l.dash_width = 6;
                l.dash_gap = 4;
                l.p1.x = you_x; l.p1.y = you_y; l.p2.x = x; l.p2.y = y;
                if (you_x != x || you_y != y) lv_draw_line(layer, &l);
                draw_dot(layer, x, y, g_compact ? 6 : 9, T->accent, LV_OPA_COVER, true);
                if (qts == 4 && s_rem_start > 0 && rem >= 0) {
                    float f = 1.0f - rem / s_rem_start;
                    f = f < 0 ? 0 : f > 1 ? 1 : f;
                    int px = you_x + (int)((x - you_x) * f), py = you_y + (int)((y - you_y) * f);
                    draw_dot(layer, px, py, g_compact ? 3 : 4, T->accent, LV_OPA_COVER, false);
                }
                char lab[96];
                snprintf(lab, sizeof lab, "%s %s", short_name(c->bodies[di].name), eta);
                draw_text(layer, x, y - (g_compact ? 12 : 16), lab, tiny, T->accent, LV_OPA_COVER, true);
            } else {
                char lab[112];
                snprintf(lab, sizeof lab, "QT > %s  %s", dest, eta);
                draw_text(layer, cx, a.y2 - (g_compact ? 26 : 32), lab, tiny, T->accent, LV_OPA_COVER, true);
            }
        }
        if (!c) draw_text(layer, cx, a.y2 - 12, "No chart for this system", tiny, faint, LV_OPA_COVER, true);
        pos_ctx_t pc = {c, cx, cy, step, -1};
        draw_markers(layer, c, sys_pos, &pc, tiny);
    } else if (close_up) {
        // VerseGuide knows where you are on a body: the globe (its own object) shows it; here only
        // its name.
        const char *vb = vmfd_get_s(s_station_on ? VF_NAV_STATION : VF_VG_BODY);
        if (!vb || !*vb) vb = vmfd_get_s(VF_LOC_BODY);
        draw_text(layer, a.x1 + 6, a.y1 + (g_compact ? 10 : 16), vb ? vb : "", g_compact ? F.body : F.value, label, LV_OPA_COVER, false);
    } else {
        // Local view: the planet you're at, its moons, and you.
        const chart_body_t *p = &c->bodies[W.planet];
        int moons = 0;
        for (int i = 0; i < c->count; i++) if (c->bodies[i].parent == W.planet && c->bodies[i].orbit > moons) moons = c->bodies[i].orbit;
        float rmax = (w / 2 - 8) < (h / 2 - 8) / TILT ? (w / 2 - 8) : (h / 2 - 8) / TILT;
        float step1 = rmax / (moons + 1.6f);
        float step = step1 * s_map_zoom;
        if (s_focus_you) {
            int32_t ox, oy;
            local_you(&W, 0, 0, step1, &ox, &oy);
            cx -= (int)(ox * (s_map_zoom - 1));
            cy -= (int)(oy * (s_map_zoom - 1));
        }
        int pr = (int)(step * 0.55f);
        if (p->kind == BK_BELT) {
            draw_ellipse(layer, cx, cy, step * 0.8f, step * 0.8f * TILT, orbit, LV_OPA_60, 1);
        } else {
            draw_dot(layer, cx, cy, pr, T->panel2, LV_OPA_COVER, false);
            draw_dot(layer, cx, cy, pr, orbit, LV_OPA_80, true);
        }
        draw_text(layer, a.x1 + 6, a.y1 + (g_compact ? 10 : 16), p->name, g_compact ? F.body : F.value, label, LV_OPA_COVER, false);
        int you_x = cx, you_y = cy - pr;
        for (int i = 0; i < c->count; i++) {
            const chart_body_t *b = &c->bodies[i];
            if (b->parent != W.planet) continue;
            float rx = step * (b->orbit + 0.9f), ry = rx * TILT;
            bool here = i == W.body;
            draw_ellipse(layer, cx, cy, rx, ry, orbit, here ? LV_OPA_80 : LV_OPA_40, 0);
            int32_t x, y;
            ell_point(cx, cy, rx, ry, b->angle, &x, &y);
            draw_dot(layer, x, y, g_compact ? 3 : 5, here ? T->ok : label, LV_OPA_COVER, false);
            draw_text(layer, x, y + (g_compact ? 9 : 13), b->name, tiny, here ? label : faint, LV_OPA_COVER, true);
            if (here) { you_x = x; you_y = y; }
        }
        if (W.body == W.planet && W.place) {
            int ang = hash_angle(W.place);
            you_x = cx + (int)(pr * cosf((ang + s_map_rot) * 0.01745f));
            you_y = cy - (int)(pr * sinf((ang + s_map_rot) * 0.01745f) * TILT * 2.0f);
        }
        draw_you(layer, you_x, you_y, g_compact ? 6 : 9);
        if (W.place) draw_text(layer, you_x + (g_compact ? 10 : 14), you_y - (g_compact ? 10 : 14), W.place, tiny, T->ok, LV_OPA_COVER, false);
        pos_ctx_t pc = {c, cx, cy, step, W.planet};
        draw_markers(layer, c, local_pos, &pc, tiny);
    }
}

static void map_drag_cb(lv_event_t *e) {
    lv_indev_t *in = lv_indev_active();
    if (!in) return;
    lv_point_t v;
    lv_indev_get_vect(in, &v);
    if (!v.x && !v.y) return;
    s_map_rot += v.x * 0.5f;
    TILT -= v.y * 0.004f;
    if (TILT < 0.15f) TILT = 0.15f;
    if (TILT > 1.0f) TILT = 1.0f;
    lv_obj_invalidate(lv_event_get_target(e));
}

static void map_zoom_cb(lv_event_t *e) {
    int dir = (int)(intptr_t)lv_event_get_user_data(e);
    if (s_map_view == 2) { ui_plan_zoom(s_plan, dir); return; }
    if (s_station_on) { ui_station_zoom(s_station, dir); return; }
    if (s_globe_on) { ui_planet_zoom(s_globe, dir); return; }
    if (dir == 0) { s_map_rot = 0; TILT = 0.42f; s_map_zoom = 1.0f; }
    else s_map_zoom *= dir > 0 ? 1.25f : 0.8f;
    if (s_map_zoom < 0.5f) s_map_zoom = 0.5f;
    if (s_map_zoom > 4.0f) s_map_zoom = 4.0f;
    if (s_map) lv_obj_invalidate(s_map);
}

// The zoom's centre: X = where you are, a star = the star (or the planet, close up). Tap to swap.
static void focus_draw_cb(lv_event_t *e) {
    lv_obj_t *b = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(b, &a);
    int cx = (a.x1 + a.x2) / 2, cy = (a.y1 + a.y2) / 2, r = lv_area_get_width(&a) / 3;
    if (s_focus_you) {
        lv_draw_line_dsc_t l;
        lv_draw_line_dsc_init(&l);
        l.color = C(T->ok);
        l.width = 2;
        l.round_start = l.round_end = 1;
        l.p1.x = cx - r; l.p1.y = cy - r; l.p2.x = cx + r; l.p2.y = cy + r;
        lv_draw_line(layer, &l);
        l.p1.x = cx + r; l.p1.y = cy - r; l.p2.x = cx - r; l.p2.y = cy + r;
        lv_draw_line(layer, &l);
    } else {
        // A five-pointed star from five triangles.
        lv_draw_triangle_dsc_t t;
        lv_draw_triangle_dsc_init(&t);
        t.bg_color = C(T->caution);
        t.bg_opa = LV_OPA_COVER;
        float ri = r * 0.42f;
        for (int k = 0; k < 5; k++) {
            float ao = (-90 + k * 72) * 0.0174533f, al = ao - 0.6283f, ar = ao + 0.6283f;
            t.p[0].x = cx + (int32_t)(r * cosf(ao)); t.p[0].y = cy + (int32_t)(r * sinf(ao));
            t.p[1].x = cx + (int32_t)(ri * cosf(al)); t.p[1].y = cy + (int32_t)(ri * sinf(al));
            t.p[2].x = cx + (int32_t)(ri * cosf(ar)); t.p[2].y = cy + (int32_t)(ri * sinf(ar));
            lv_draw_triangle(layer, &t);
        }
        lv_draw_rect_dsc_t d;
        lv_draw_rect_dsc_init(&d);
        d.bg_color = C(T->caution);
        d.radius = LV_RADIUS_CIRCLE;
        lv_area_t m = {cx - (int)ri, cy - (int)ri, cx + (int)ri, cy + (int)ri};
        lv_draw_rect(layer, &d, &m);
    }
}

static void focus_cb(lv_event_t *e) {
    s_focus_you = !s_focus_you;
    lv_obj_invalidate(lv_event_get_target(e));
    if (s_map) lv_obj_invalidate(s_map);
    ui_toast(s_focus_you ? "Zoom on your location" : "Zoom on the star", SEV_NONE);
}

static uint32_t map_key(void) {
    uint32_t h = 2166136261u;
    const uint16_t ids[] = {VF_LOC_SYSTEM, VF_LOC_L2, VF_LOC_L3, VF_LOC_L4, VF_LOC_L5, VF_QT_DEST, VF_MSN_PLACE,
                            VF_WINGB0, VF_WINGB1, VF_WINGB2, VF_WINGB3, VF_WINGB4, VF_WINGB5};
    for (size_t i = 0; i < sizeof ids / sizeof ids[0]; i++) {
        const char *s = vmfd_get_s(ids[i]);
        for (; s && *s; s++) h = (h ^ (uint8_t)*s) * 16777619u;
        h = (h ^ 0x1F) * 16777619u;
    }
    // A quantum jump redraws once a second (its ETA and the marker along the line).
    int qs = vmfd_i(VF_QT_STATE, 0);
    h = (h ^ (uint32_t)qs) * 16777619u;
    if (qs == 3 || qs == 4) h = (h ^ (uint32_t)(int)vmfd_f(VF_QT_ETA, 0)) * 16777619u;
    return h ^ s_map_view;
}

static void key_cb(lv_event_t *e) {
    int v = (int)(intptr_t)lv_event_get_user_data(e);
    bool swap = (v == 2) != (s_map_view == 2);
    s_map_view = (uint8_t)v;
    if (swap) { ui_rebuild_soon(); return; }   // the location map has the page laid out its own way
    if (s_map) lv_obj_invalidate(s_map);
}

static lv_obj_t *map_key_row(lv_obj_t *parent, const char *text, char digit, int view) {
    lv_obj_t *r = lv_button_create(parent);
    lv_obj_remove_style_all(r);
    lv_obj_set_size(r, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_remove_flag(r, LV_OBJ_FLAG_SCROLLABLE);  // a plain row: its text steps down rather than spilling
    lv_obj_set_flex_flow(r, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(r, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(r, 6, 0);
    lv_obj_set_style_pad_ver(r, g_compact ? 3 : 6, 0);
    lv_obj_add_event_cb(r, key_cb, LV_EVENT_CLICKED, (void *)(intptr_t)view);
    lv_obj_t *kl = ui_label(r, F.small, T->text, ui_up(text));
    lv_obj_set_flex_grow(kl, 1);  // takes what is left of the row; ends in an ellipsis if too long
    lv_obj_set_width(kl, 1);
    lv_label_set_long_mode(kl, LV_LABEL_LONG_DOT);
    lv_obj_set_style_text_align(kl, LV_TEXT_ALIGN_RIGHT, 0);
    lv_obj_t *box = ui_box(r);
    lv_obj_set_size(box, g_compact ? 16 : 22, g_compact ? 16 : 22);
    lv_obj_set_style_border_width(box, 1, 0);
    lv_obj_set_style_border_color(box, C(T->text), 0);
    lv_obj_set_style_radius(box, 2, 0);
    char d[2] = {digit, 0};
    lv_obj_center(ui_label(box, F.small, T->text, d));
    return r;
}

// ---- VerseGuide link: a QR code that opens verseguide.com at the body you're at -------------------
// Linking is what VerseGuide's terms allow; no VerseGuide data is used here. Codes are the ones its
// own pages use (verseguide.com/location/<SYSTEM>/<code>).

typedef struct { const char *sys, *name, *code; } vg_body_t;
static const vg_body_t VG_BODIES[] = {
    {"STANTON", "Hurston", "I"}, {"STANTON", "Arial", "1A"}, {"STANTON", "Aberdeen", "1B"}, {"STANTON", "Magda", "1C"},
    {"STANTON", "Ita", "1D"}, {"STANTON", "Crusader", "II"}, {"STANTON", "Cellin", "2A"}, {"STANTON", "Daymar", "2B"},
    {"STANTON", "Yela", "2C"}, {"STANTON", "ArcCorp", "III"}, {"STANTON", "Lyria", "3A"}, {"STANTON", "Wala", "3B"},
    {"STANTON", "microTech", "IV"}, {"STANTON", "Calliope", "4A"}, {"STANTON", "Clio", "4B"}, {"STANTON", "Euterpe", "4C"},
    {"PYRO", "Pyro I", "I"}, {"PYRO", "Monox", "II"}, {"PYRO", "Pyro II", "II"}, {"PYRO", "Bloom", "III"},
    {"PYRO", "Pyro III", "III"}, {"PYRO", "Pyro IV", "IV"}, {"PYRO", "Pyro V", "V"}, {"PYRO", "Ignis", "5A"},
    {"PYRO", "Vatra", "5B"}, {"PYRO", "Adir", "5C"}, {"PYRO", "Fairo", "5D"}, {"PYRO", "Fuego", "5E"},
    {"PYRO", "Vuur", "5F"}, {"PYRO", "Terminus", "VI"}, {"PYRO", "Pyro VI", "VI"},
    {"NYX", "Nyx I", "I"}, {"NYX", "Nyx II", "II"}, {"NYX", "Delamar", "DELAMAR"}, {"NYX", "Nyx III", "III"},
    {"NYX", "Glaciem Alpha", "GLACIEM.ALPHA"}, {"NYX", "Glaciem Bravo", "GLACIEM.BRAVO"}, {"NYX", "Glaciem Charlie", "GLACIEM.CHARLIE"},
    {"NYX", "Keeger Alpha", "KEEGER.ALPHA"}, {"NYX", "Keeger Lambda", "KEEGER.LAMBDA"}, {"NYX", "Keeger Theta", "KEEGER.THETA"},
};

// The link for where you are: the deepest body VerseGuide has a page for, else the system, else
// the site. Returns the name it found (for the caption).
static const char *vg_url(char *out, size_t n) {
    const char *sys = vmfd_get_s(VF_LOC_SYSTEM);
    char up[16] = "";
    for (size_t i = 0; sys && sys[i] && i < sizeof up - 1; i++) up[i] = (char)toupper((unsigned char)sys[i]), up[i + 1] = 0;
    const char *lv[4] = {vmfd_get_s(VF_LOC_L2), vmfd_get_s(VF_LOC_L3), vmfd_get_s(VF_LOC_L4), vmfd_get_s(VF_LOC_L5)};
    const vg_body_t *hit = NULL;
    for (int i = 0; i < 4; i++) {
        if (!lv[i] || !*lv[i]) break;
        for (size_t k = 0; k < sizeof VG_BODIES / sizeof VG_BODIES[0]; k++)
            if (!strcmp(VG_BODIES[k].sys, up) && same(VG_BODIES[k].name, lv[i])) hit = &VG_BODIES[k];
    }
    if (hit) {
        snprintf(out, n, "https://verseguide.com/location/%s/%s", hit->sys, hit->code);
        return hit->name;
    }
    if (!strcmp(up, "STANTON") || !strcmp(up, "PYRO") || !strcmp(up, "NYX")) {
        snprintf(out, n, "https://verseguide.com/location/%s", up);
        return sys;
    }
    snprintf(out, n, "https://verseguide.com/");
    return NULL;
}

static lv_obj_t *s_vg_layer;

static void vg_close_cb(lv_event_t *e) {
    (void)e;
    if (s_vg_layer) lv_obj_delete_async(s_vg_layer);
    s_vg_layer = NULL;
}

static void services_cb(lv_event_t *e) { (void)e; ui_nav_services(); }

static void vg_open_cb(lv_event_t *e) {
    (void)e;
    if (s_vg_layer) return;
    char url[96];
    const char *name = vg_url(url, sizeof url);
    lv_obj_t *o = lv_obj_create(lv_layer_top());
    lv_obj_remove_style_all(o);
    lv_obj_set_size(o, LV_PCT(100), LV_PCT(100));
    lv_obj_set_style_bg_color(o, C(T->bg), 0);
    lv_obj_set_style_bg_opa(o, LV_OPA_90, 0);
    lv_obj_add_flag(o, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(o, vg_close_cb, LV_EVENT_CLICKED, NULL);
    lv_obj_set_flex_flow(o, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(o, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_row(o, g_compact ? 4 : 10, 0);
    s_vg_layer = o;
    char b[96];
    snprintf(b, sizeof b, "VerseGuide: %s", name ? name : "open the site");
    ui_label(o, F.body, T->text, ui_up(b));
    int h = lv_obj_get_height(lv_layer_top());
    int qs = h - (g_compact ? 90 : 140);
    if (qs > 260) qs = 260;
    if (qs < 90) qs = 90;
    // Dark modules on white with a quiet zone, whatever the theme, so phones can read it.
    lv_obj_t *frame = lv_obj_create(o);
    lv_obj_remove_style_all(frame);
    lv_obj_set_size(frame, qs + 16, qs + 16);
    lv_obj_set_style_bg_color(frame, lv_color_white(), 0);
    lv_obj_set_style_bg_opa(frame, LV_OPA_COVER, 0);
    lv_obj_set_style_radius(frame, 4, 0);
    lv_obj_t *qr = lv_qrcode_create(frame);
    lv_qrcode_set_size(qr, qs);
    lv_qrcode_set_dark_color(qr, lv_color_black());
    lv_qrcode_set_light_color(qr, lv_color_white());
    lv_qrcode_update(qr, url, strlen(url));
    lv_obj_center(qr);
    lv_obj_t *ul = ui_label(o, F.small, T->dim, url);
    lv_label_set_long_mode(ul, LV_LABEL_LONG_DOT);
    lv_obj_set_width(ul, LV_PCT(90));
    lv_obj_set_style_text_align(ul, LV_TEXT_ALIGN_CENTER, 0);
    ui_label(o, F.small, T->dim, ui_up("Scan with your phone. Tap anywhere to close."));
}

#ifndef VMFD_LV_BUILTIN_MEM
static void plan_deck_cb(lv_event_t *e) { ui_plan_deck((int)(intptr_t)lv_event_get_user_data(e)); }
#endif

// Swaps the star map for the location map and back. True while the location map shows.
static bool plan_step(void) {
    if (!s_plan) return false;
    bool on = s_map_view == 2;
    if (on == lv_obj_has_flag(s_plan, LV_OBJ_FLAG_HIDDEN)) {
        lv_obj_t *show[] = {s_plan, s_plan_bar}, *hide[] = {s_map, s_keybox, s_focus_btn};
        for (int i = 0; i < 2; i++) if (on) lv_obj_remove_flag(show[i], LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(show[i], LV_OBJ_FLAG_HIDDEN);
        for (int i = 0; i < 3; i++) if (on) lv_obj_add_flag(hide[i], LV_OBJ_FLAG_HIDDEN); else lv_obj_remove_flag(hide[i], LV_OBJ_FLAG_HIDDEN);
        if (on) {
            lv_obj_add_flag(s_globe, LV_OBJ_FLAG_HIDDEN);
            lv_obj_add_flag(s_station, LV_OBJ_FLAG_HIDDEN);
            s_globe_on = s_station_on = false;
        }
    }
    if (!on) return false;
    ui_plan_update(s_plan);
    int at = 0;
    char h[16] = "";
    ui_plan_decks(&at, h, sizeof h);
    ui_set_text(s_plan_z, h);
    return true;
}

void shipmap_open_verseguide(void) { vg_open_cb(NULL); }

void shipmap_build_map(lv_obj_t *content, lv_obj_t *rail) {
#ifndef VMFD_LV_BUILTIN_MEM
    if (s_map_view == 2) ui_content_taller();
#endif
    lv_obj_update_layout(content);
    int cw = lv_obj_get_width(content), ch = lv_obj_get_height(content);
    lv_obj_t *col = ui_col(content, 2);
    lv_obj_set_size(col, cw, ch);
    lv_obj_t *mid = ui_box(col);
    lv_obj_set_width(mid, cw);
    lv_obj_set_flex_grow(mid, 1);
    s_map = ui_box(mid);
    lv_obj_set_size(s_map, LV_PCT(100), LV_PCT(100));
    lv_obj_add_event_cb(s_map, map_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_add_flag(s_map, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_remove_flag(s_map, LV_OBJ_FLAG_SCROLL_CHAIN | LV_OBJ_FLAG_GESTURE_BUBBLE);
    lv_obj_add_event_cb(s_map, map_drag_cb, LV_EVENT_PRESSING, NULL);
    {
        lv_obj_update_layout(mid);
        int gs = lv_obj_get_height(mid) - (g_compact ? 24 : 40);
        int gw = lv_obj_get_width(mid) - 2 * (g_compact ? 140 : 200);
        if (gs > gw) gs = gw;
        if (gs < 60) gs = 60;
        s_globe = ui_planet(mid, gs, 0);
        lv_obj_align(s_globe, LV_ALIGN_CENTER, 0, g_compact ? 6 : 12);
        lv_obj_add_flag(s_globe, LV_OBJ_FLAG_HIDDEN);
        s_globe_on = false;
        // At a station: the station, as wide as there's room for left of the keys.
        s_station = ui_station(mid);
        lv_obj_set_size(s_station, lv_obj_get_width(mid) - (g_compact ? 60 : 100), lv_obj_get_height(mid) - (g_compact ? 4 : 8));
        lv_obj_align(s_station, LV_ALIGN_LEFT_MID, 0, 0);
        lv_obj_clean(s_station);   // the map's own buttons zoom it
        lv_obj_add_flag(s_station, LV_OBJ_FLAG_HIDDEN);
    }
    // View keys on the right, as the mobiGlas lists its shortcuts.
    lv_obj_t *keys = ui_col(mid, 0);
    lv_obj_set_size(keys, g_compact ? 130 : 190, LV_SIZE_CONTENT);
    lv_obj_set_flex_align(keys, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_END, LV_FLEX_ALIGN_END);
    lv_obj_align(keys, LV_ALIGN_BOTTOM_RIGHT, 0, 0);
    s_keys[0] = map_key_row(keys, "My location", '2', 1);
    s_keys[1] = map_key_row(keys, "System map", '1', 0);
    lv_obj_t *svk = map_key_row(keys, "Services", 'S', 0);
    lv_obj_remove_event_cb(svk, key_cb);
    lv_obj_add_event_cb(svk, services_cb, LV_EVENT_CLICKED, NULL);
#ifndef VMFD_LV_BUILTIN_MEM
    map_key_row(keys, "Location maps", 'M', 2);
#endif
    lv_obj_t *vgk = map_key_row(keys, "VerseGuide", 'Q', 0);
    lv_obj_remove_event_cb(vgk, key_cb);
    lv_obj_add_event_cb(vgk, vg_open_cb, LV_EVENT_CLICKED, NULL);
    // Zoom in, out and reset, top right.
    lv_obj_t *zoombox = ui_box(mid);
    int zs = g_compact ? 22 : 30;
    lv_obj_set_size(zoombox, zs, zs * 4 + 12);
    lv_obj_align(zoombox, LV_ALIGN_TOP_RIGHT, 0, 0);
    ui_view_buttons(zoombox, map_zoom_cb);
    // + and - on top, then the zoom's centre (X / star), then reset.
    lv_obj_t *fb = ui_view_btn(zoombox, "", focus_cb, 0);
    lv_obj_add_event_cb(fb, focus_draw_cb, LV_EVENT_DRAW_POST, NULL);
    lv_obj_align(lv_obj_get_child(zoombox, 0), LV_ALIGN_TOP_RIGHT, 0, 0);
    lv_obj_align(lv_obj_get_child(zoombox, 1), LV_ALIGN_TOP_RIGHT, 0, zs + 4);
    lv_obj_align(fb, LV_ALIGN_TOP_RIGHT, 0, 2 * (zs + 4));
    lv_obj_align(lv_obj_get_child(zoombox, 2), LV_ALIGN_TOP_RIGHT, 0, 3 * (zs + 4));
#ifndef VMFD_LV_BUILTIN_MEM
    // The location map: the whole width, with its buttons in a row of their own underneath.
    s_keybox = keys;
    s_focus_btn = fb;
    s_plan = ui_plan(mid);
    lv_obj_set_size(s_plan, cw - zs - 6, LV_PCT(100));
    lv_obj_align(s_plan, LV_ALIGN_LEFT_MID, 0, 0);
    lv_obj_add_flag(s_plan, LV_OBJ_FLAG_HIDDEN);
    int bgap = g_compact ? 4 : 8;
    s_plan_bar = ui_col(col, bgap);
    lv_obj_set_width(s_plan_bar, cw);
    lv_obj_t *r1 = ui_row(s_plan_bar, bgap), *r2 = cw < 440 ? ui_row(s_plan_bar, bgap) : r1;   // narrow: the decks in a row of their own
    static const struct { const char *t; int grow, row; lv_event_cb_t cb; int v; } PB[] = {
        {"Places", 3, 1, ui_plan_places_cb, 0}, {"Find", 3, 1, ui_plan_find_cb, 0}, {"Route", 3, 3, ui_plan_route_cb, 0}, {LV_SYMBOL_DOWN, 2, 2, plan_deck_cb, 1}, {"", 0, 2, NULL, 0}, {LV_SYMBOL_UP, 2, 2, plan_deck_cb, -1}, {"Locate", 3, 1, ui_plan_me_cb, 0}, {"Star map", 3, 1, key_cb, 1}};
    for (int i = 0; i < 8; i++) {
        lv_obj_t *row = PB[i].row == 1 || (PB[i].row == 3 && cw >= 360) ? r1 : r2;
        if (!PB[i].cb) {
            s_plan_z = ui_label(row, F.body, T->text, "");
            lv_obj_set_width(s_plan_z, g_compact ? 56 : 80);
            lv_obj_set_style_text_align(s_plan_z, LV_TEXT_ALIGN_CENTER, 0);
            continue;
        }
        lv_obj_t *b = ui_nav_btn(row, PB[i].t, PB[i].cb, (void *)(intptr_t)PB[i].v, false);
        lv_obj_set_flex_grow(b, PB[i].grow);
        lv_obj_set_width(b, 1);
        lv_obj_set_height(b, g_compact ? 28 : 38);
        if (PB[i].row == 2) lv_obj_set_style_text_font(lv_obj_get_child(b, 0), &lv_font_montserrat_14, 0);
    }
    lv_obj_add_flag(s_plan_bar, LV_OBJ_FLAG_HIDDEN);
#endif
    // Breadcrumb: system > planet > place.
    lv_obj_t *crumb = ui_row(col, 6);
    if (s_map_view == 2 && s_plan) lv_obj_add_flag(crumb, LV_OBJ_FLAG_HIDDEN);   // its name is on the map
    lv_obj_set_width(crumb, cw);
    lv_obj_set_flex_align(crumb, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    ui_label(crumb, &lv_font_montserrat_14, T->text, LV_SYMBOL_GPS);
    s_crumb = ui_label(crumb, F.body, T->text, "");
    lv_label_set_long_mode(s_crumb, LV_LABEL_LONG_DOT);
    lv_obj_set_flex_grow(s_crumb, 1);
    lv_obj_set_height(s_crumb, lv_font_get_line_height(F.body));
    s_map_note = NULL;
    lv_obj_set_user_data(s_map, (void *)(uintptr_t)0);
    if (s_map_view == 2 && s_plan) return;   // on foot: no ship's buttons, and all the room for the map
    ui_action_btn(rail, "Quantum", "v_toggle_qdrive_engagement", st_qt, BTN_HOLD);
    ui_action_btn(rail, "Lights", "v_lights", st_lights, BTN_TAP);
    ui_action_btn(rail, "Gear", "v_toggle_landing_system", st_gear, BTN_TAP);
    ui_action_btn_only_if_fitted(ui_action_btn(rail, "VTOL", "v_vtol_toggle", st_vtol, BTN_TAP));
    ui_action_btn_only_if_fitted(ui_action_btn(rail, "Transform", "v_transform_cycle", st_xform, BTN_TAP));
    lv_obj_set_user_data(s_map, (void *)(uintptr_t)0);
}

void shipmap_update_map(void) {
    if (!s_map || plan_step()) return;
    where_t W;
    locate(&W);
    char b[160];
    size_t n = 0;
    b[0] = 0;
    for (int i = 0; i < W.ncrumbs && n < sizeof b - 8; i++)
        n += (size_t)snprintf(b + n, sizeof b - n, "%s%s", i ? "  >  " : "", W.crumbs[i]);
    ui_set_text(s_crumb, W.ncrumbs ? ui_up(b) : ui_up("Location unknown"));
    for (int i = 0; i < 2; i++) {
        bool on = (s_map_view == (i == 0 ? 1 : 0));
        lv_obj_t *lbl = lv_obj_get_child(s_keys[i], 0);
        ui_set_color(lbl, on ? T->accent : T->text);
    }
    float vlat = vmfd_f(VF_VG_LAT, NAN);
    const char *vb = vmfd_get_s(VF_VG_BODY), *lb = vmfd_get_s(VF_LOC_BODY);
    // The globe: where VerseGuide places you, or the body you're at when there's a PlanetFab map of it.
    bool on = s_globe && s_map_view == 1 && ((vb && *vb && !isnan(vlat)) || (lb && *lb && ui_planet_has_map()));
    if (on != s_globe_on) {
        s_globe_on = on;
        if (on) lv_obj_remove_flag(s_globe, LV_OBJ_FLAG_HIDDEN);
        else lv_obj_add_flag(s_globe, LV_OBJ_FLAG_HIDDEN);
        lv_obj_invalidate(s_map);
    }
    if (on) ui_planet_update(s_globe);
    bool st = s_station && s_map_view == 1 && !on && ui_station_has();
    if (st != s_station_on) {
        s_station_on = st;
        if (st) lv_obj_remove_flag(s_station, LV_OBJ_FLAG_HIDDEN); else lv_obj_add_flag(s_station, LV_OBJ_FLAG_HIDDEN);
        lv_obj_invalidate(s_map);
    }
    if (st) ui_station_update(s_station);
    uint32_t key = map_key();
    uintptr_t old = (uintptr_t)lv_obj_get_user_data(s_map);
    if (msn_fresh()) lv_obj_invalidate(s_map);   // the rings spread
    if (old != key) {
        lv_obj_set_user_data(s_map, (void *)(uintptr_t)key);
        lv_obj_invalidate(s_map);
    }
}

void shipmap_reset(void) {
    s_map = s_crumb = s_keys[0] = s_keys[1] = NULL;
    s_globe = s_station = NULL;
    s_plan = s_plan_bar = s_plan_z = s_keybox = s_focus_btn = NULL;
    ui_plan_reset();
    s_globe_on = s_station_on = false;
    if (s_vg_layer) lv_obj_delete(s_vg_layer);
    s_vg_layer = NULL;
}

// ---- SHIP: the cockpit's SELF STATUS screen ---------------------------------------------------------

static lv_obj_t *s_holo, *s_gimbal_v, *s_group_v, *s_shield_v, *s_hull_v, *s_wpn_row;

// A caption over a value in a box with one cut corner, like the cockpit's GIMBAL and GROUP boxes.
static lv_obj_t *capbox(lv_obj_t *parent, const char *cap, bool right) {
    lv_obj_t *col = ui_col(parent, 0);
    lv_obj_set_flex_align(col, LV_FLEX_ALIGN_START, right ? LV_FLEX_ALIGN_END : LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    ui_label(col, F.small, T->text, ui_up(cap));
    lv_obj_t *box = ui_box(col);
    lv_obj_set_size(box, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_set_style_border_width(box, 1, 0);
    lv_obj_set_style_border_color(box, C(T->accent2), 0);
    lv_obj_set_style_bg_color(box, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(box, LV_OPA_60, 0);
    lv_obj_set_style_pad_hor(box, g_compact ? 6 : 10, 0);
    lv_obj_set_style_pad_ver(box, 2, 0);
    lv_obj_set_style_radius(box, T->radius ? 3 : 0, 0);
    return ui_label(box, F.body, T->text, "--");
}

static lv_obj_t *s_ship_name;

void shipmap_build_ship(lv_obj_t *content, lv_obj_t *rail) {
    lv_obj_update_layout(content);
    int cw = lv_obj_get_width(content), ch = lv_obj_get_height(content);
    lv_obj_t *root = ui_box(content);
    lv_obj_set_size(root, cw, ch);
    int foot = g_compact ? 26 : 40;
    int hs = ch - foot;
    if (hs > cw - 2 * (g_compact ? 90 : 150)) hs = cw - 2 * (g_compact ? 90 : 150);
    s_holo = ui_holo(root, hs, hs, true);
    lv_obj_align(s_holo, LV_ALIGN_TOP_MID, 0, 0);

    lv_obj_t *tl = ui_box(root);
    lv_obj_set_size(tl, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_align(tl, LV_ALIGN_TOP_LEFT, 0, 0);
    s_gimbal_v = capbox(tl, "Gimbal", false);
    lv_obj_t *tr = ui_box(root);
    lv_obj_set_size(tr, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_align(tr, LV_ALIGN_TOP_RIGHT, 0, 0);
    s_group_v = capbox(tr, "Group", true);
    lv_obj_t *bl = ui_box(root);
    lv_obj_set_size(bl, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_align(bl, LV_ALIGN_LEFT_MID, 0, g_compact ? 10 : 20);
    s_shield_v = capbox(bl, "Shield", false);
    lv_obj_t *br = ui_box(root);
    lv_obj_set_size(br, LV_SIZE_CONTENT, LV_SIZE_CONTENT);
    lv_obj_align(br, LV_ALIGN_RIGHT_MID, 0, g_compact ? 10 : 20);
    s_hull_v = capbox(br, "Hull", true);
    ui_holo_buttons_under(s_holo, br);   // zoom and reset under Hull, clear of the ship

    // Which ship this is, bottom left above the weapons.
    s_ship_name = ui_label(root, F.label, T->text, "");
    lv_obj_align(s_ship_name, LV_ALIGN_BOTTOM_LEFT, 0, -foot);
    lv_label_set_long_mode(s_ship_name, LV_LABEL_LONG_DOT);
    lv_obj_set_width(s_ship_name, (cw - hs) / 2 + hs / 4);

    // Weapons along the bottom: a tick per weapon, lit when ready.
    s_wpn_row = ui_row(root, g_compact ? 6 : 12);
    lv_obj_set_size(s_wpn_row, cw, foot);
    lv_obj_align(s_wpn_row, LV_ALIGN_BOTTOM_MID, 0, 0);
    lv_obj_set_flex_align(s_wpn_row, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    for (int i = 0; i < 8; i++) {
        lv_obj_t *c = ui_col(s_wpn_row, 1);
        lv_obj_set_flex_align(c, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_t *l = ui_label(c, F.label, T->text, "");
        if (T->variant == VT_VAR_ANVIL) {
            // Anvil: each gun in its own lit box, like the ammo boxes under the Asgard's hologram.
            lv_obj_set_style_border_width(l, g_compact ? 1 : 2, 0);
            lv_obj_set_style_border_color(l, C(T->accent), 0);
            lv_obj_set_style_pad_hor(l, g_compact ? 3 : 6, 0);
            lv_obj_set_style_pad_ver(l, g_compact ? 0 : 2, 0);
            if (g_compact) lv_obj_set_style_text_font(l, F.small, 0);  // the box and its bar fit the row
        }
        lv_obj_t *bar = ui_box(c);
        lv_obj_set_size(bar, g_compact ? 18 : 28, 3);
        lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
        lv_obj_add_flag(c, LV_OBJ_FLAG_HIDDEN);
    }

    ui_action_btn(rail, "Gimbal", "v_weapon_gimbals_state_toggle", st_gimbal, BTN_TAP);
    ui_action_btn(rail, "Shields", "v_power_toggle_shields", st_pwr_shields, BTN_TAP);
    ui_action_btn(rail, "Weapons", "v_power_toggle_weapons", st_pwr_weapons, BTN_TAP);
    ui_action_btn(rail, "Stagger", "v_weapon_staggered_fire_toggle", st_stagger, BTN_TAP);
    // The ship's own moving parts, where the hologram shows them move.
    ui_action_btn_only_if_fitted(ui_action_btn(rail, "VTOL", "v_vtol_toggle", st_vtol, BTN_TAP));
    ui_action_btn_only_if_fitted(ui_action_btn(rail, "Transform", "v_transform_cycle", st_xform, BTN_TAP));
    ui_action_btn(rail, "Ping", "v_invoke_ping", NULL, BTN_HOLD);
#ifndef VMFD_LV_BUILTIN_MEM
    ui_nav_btn(rail, "Record", ui_list_cb, (void *)(intptr_t)LIST_RECORD, false);
#endif
    ui_nav_btn(rail, "Emergency", ui_emergency_cb, NULL, false);
}

void ui_weapon_short(char *out, size_t n, const char *name) {
    // "CF-337 Panther Repeater" -> "Panther": the word the cockpit shows. The longest word before
    // the kind of gun that isn't a model number, too short or a quoted edition ("Bulldog", not
    // "Hazard-Zone"); with none, the longest word before it ("M5A Cannon Defense Division" ->
    // "M5A", "DR Model-XJ1 Repeater" -> "Model-XJ1").
    static const char *kinds[] = {"Cannon", "Repeater", "Scattergun", "Gatling", "Mass", "Driver", "Laser", "Missile",
                                  "Torpedo", "Mining", "Tractor", "Beam", "EMP", "Generator", NULL};
    const char *best = NULL, *any = NULL;
    size_t bl = 0, al = 0;
    const char *p = name;
    while (*p) {
        while (*p == ' ') p++;
        if (!*p) break;
        const char *s = p;
        while (*p && *p != ' ') p++;
        size_t l = (size_t)(p - s);
        bool kind = false;
        for (int k = 0; kinds[k]; k++) if (strlen(kinds[k]) == l && !strncmp(s, kinds[k], l)) kind = true;
        if (kind && any) break;   // what follows is an edition's name
        if (kind) continue;
        if (l > al && *s != '"') { any = s; al = l; }
        bool digits = false;
        for (const char *q = s; q < p; q++) if (isdigit((unsigned char)*q)) digits = true;
        if (!digits && *s != '"' && l >= 3 && l > bl) { best = s; bl = l; }
    }
    if (!best) { best = any ? any : name; bl = any ? al : strlen(name); }
    while (bl && (*best == '\'' || *best == '"')) { best++; bl--; }
    while (bl && (best[bl - 1] == '\'' || best[bl - 1] == '"')) bl--;
    if (bl >= n) bl = n - 1;
    memcpy(out, best, bl);
    out[bl] = 0;
}

void shipmap_update_ship(void) {
    if (!s_holo) return;
    ui_holo_update(s_holo);
    if (s_ship_name) {
        const char *vn = vmfd_get_s(VF_VEH_NAME);
        ui_set_text(s_ship_name, vn ? ui_up(vn) : "");
    }
    bool g;
    if (vmfd_get_b(VF_GIMBALS_LOCKED, &g)) ui_set_text(s_gimbal_v, ui_up(g ? "Pip fxd" : "Gimbal"));
    else ui_set_text(s_gimbal_v, "--");
    const char *preset = vmfd_get_s(VF_WPN_PRESET);
    ui_set_text(s_group_v, preset ? ui_up(preset) : "--");
    char b[24];
    float v;
    if (vmfd_get_f(VF_SHIELD_LEVEL, &v)) {
        snprintf(b, sizeof b, "%d%%", (int)(v * 100 + 0.5f));
        ui_set_text(s_shield_v, b);
        ui_set_color(s_shield_v, v < 0.25f ? T->warning : T->text);
    } else ui_set_text(s_shield_v, vmfd_b(VF_VEH_PRESENT) ? "OFF" : "--");
    if (vmfd_get_f(VF_HULL, &v)) {
        snprintf(b, sizeof b, "%d%%", (int)(v * 100 + 0.5f));
        ui_set_text(s_hull_v, b);
        ui_set_color(s_hull_v, v < 0.25f ? T->warning : v < 0.5f ? T->caution : T->text);
    } else ui_set_text(s_hull_v, "--");
    for (int i = 0; i < 8; i++) {
        lv_obj_t *c = lv_obj_get_child(s_wpn_row, i);
        const char *name = vmfd_get_s((uint16_t)(VF_WPN0_NAME + i));
        if (!name) { lv_obj_add_flag(c, LV_OBJ_FLAG_HIDDEN); continue; }
        lv_obj_remove_flag(c, LV_OBJ_FLAG_HIDDEN);
        char nm[16];
        ui_weapon_short(nm, sizeof nm, name);
        ui_set_text(lv_obj_get_child(c, 0), ui_up(nm));
        int32_t f = vmfd_i((uint16_t)(VF_WPN0_FLAGS + i), 0);
        lv_obj_t *bar = lv_obj_get_child(c, 1);
        lv_obj_set_style_bg_color(bar, C((f & 2) ? T->accent : (f & 1) ? T->caution : T->line), 0);
    }
}

void shipmap_reset_ship(void) { s_holo = s_gimbal_v = s_group_v = s_shield_v = s_hull_v = s_wpn_row = s_ship_name = NULL; }

void shipmap_show_plan(void) { s_map_view = 2; }
bool shipmap_plan_on(void) { return s_map_view == 2; }
void vmfd_ui_map_view(int view) { s_map_view = (uint8_t)(view < 0 || view > 2 ? 0 : view); if (s_map) lv_obj_invalidate(s_map); }

void vmfd_ui_map_camera(float rot, float tilt, float zoom) { s_map_rot = rot; TILT = tilt; s_map_zoom = zoom; }
