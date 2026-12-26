// The body you're on, for NAV and the star map: a globe centred on you, or the ground around you.
//
// The surface is the player's own PlanetFab map (gitlab.com/LordSkippy/PlanetFab) when the bridge
// has one; otherwise each body is drawn here in its own look (Daymar's tan dunes, Yela's ice,
// Crusader's bands...), our drawing, not the game's data. Lit for day or night from VerseGuide, with
// you, VerseGuide's destination and the way between.

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "vmfd_ui_int.h"
#include "vmfd_internal.h"
#include "vmfd_line.h"

#define DEG (3.14159265f / 180.0f)

typedef enum { ST_ROCK, ST_DUNES, ST_ICE, ST_GAS, ST_CITY, ST_LAVA, ST_GREEN, ST_OCEAN } style_t;
typedef struct { const char *name; uint32_t dark, mid, light; style_t style; } body_look_t;

// How each body looks from orbit, as we draw it.
static const body_look_t LOOKS[] = {
    {"hurston", 0x5A3A22, 0x8E6A44, 0xC4A070, ST_GREEN},
    {"arial", 0x2A1A14, 0x6A3A24, 0xD07030, ST_LAVA},
    {"aberdeen", 0x5C5428, 0x9C8C44, 0xD4C470, ST_ROCK},
    {"magda", 0x3A4250, 0x6C7484, 0xA8B0BC, ST_ROCK},
    {"ita", 0x463C34, 0x7A6C5E, 0xB0A290, ST_ROCK},
    {"crusader", 0x8A5A4A, 0xC8907A, 0xF0D0BC, ST_GAS},
    {"cellin", 0x4C5248, 0x80887A, 0xB8BEB0, ST_ROCK},
    {"daymar", 0x6B4A2A, 0xC79A63, 0xF0D3A0, ST_DUNES},
    {"yela", 0x7C90A8, 0xBCCCDC, 0xF0F6FC, ST_ICE},
    {"arccorp", 0x4A3A30, 0x7A6A5C, 0xFFB060, ST_CITY},
    {"lyria", 0x6E88A8, 0xAEC4DC, 0xEAF2FA, ST_ICE},
    {"wala", 0x6A6450, 0xA49C80, 0xD8D0B4, ST_ROCK},
    {"microtech", 0x8C9CB0, 0xD0DAE6, 0xFFFFFF, ST_ICE},
    {"calliope", 0x5C7088, 0x9AAEC4, 0xDCE6F0, ST_ICE},
    {"clio", 0x7C94AC, 0xC0D2E2, 0xF6FAFE, ST_ICE},
    {"euterpe", 0x8EA2B6, 0xD2DEEA, 0xFFFFFF, ST_ICE},
    {"pyroi", 0x2A1612, 0x6A2E1C, 0xE06A2A, ST_LAVA},
    {"monox", 0x3E3E40, 0x707074, 0xA8A8AC, ST_ROCK},
    {"bloom", 0x3A4A30, 0x6A7A50, 0xA4B080, ST_GREEN},
    {"pyroiv", 0x4A3A34, 0x7E6A5E, 0xB6A08E, ST_ROCK},
    {"pyrov", 0x8A4A24, 0xD08040, 0xF4C890, ST_GAS},
    {"ignis", 0x2C1A14, 0x704030, 0xE27A3A, ST_LAVA},
    {"vatra", 0x4C4038, 0x806E60, 0xB8A492, ST_ROCK},
    {"adir", 0x46423C, 0x7A746A, 0xB2AC9E, ST_ROCK},
    {"fairo", 0x7890A6, 0xB8C8D8, 0xEEF4FA, ST_ICE},
    {"fuego", 0x2E1610, 0x763422, 0xEA7034, ST_LAVA},
    {"vuur", 0x4A4038, 0x7C6C5C, 0xB4A08A, ST_ROCK},
    {"terminus", 0x7A8A9E, 0xBCC8D6, 0xF2F6FA, ST_ICE},
    {"nyxi", 0x4E6236, 0xA89060, 0xEEF0F2, ST_OCEAN},   // seas, tan and green land, snowy peaks
    {"nyxii", 0x3C3A44, 0x6C6878, 0xA6A2B4, ST_ROCK},
    {"nyxiii", 0x7088A0, 0xB0C2D4, 0xEAF0F8, ST_ICE},
    {"delamar", 0x3A3430, 0x6A625A, 0xA0968A, ST_ROCK},
};
static const body_look_t LOOK_DEFAULT = {"", 0x4A4440, 0x7E766C, 0xB4AA9C, ST_ROCK};

static const body_look_t *look_for(const char *body) {
    char n[32];
    size_t k = 0;
    for (const char *c = body ? body : ""; *c && k < sizeof n - 1; c++)
        if ((*c >= 'a' && *c <= 'z') || (*c >= '0' && *c <= '9')) n[k++] = *c;
        else if (*c >= 'A' && *c <= 'Z') n[k++] = (char)(*c + 32);
    n[k] = 0;
    for (size_t i = 0; i < sizeof LOOKS / sizeof LOOKS[0]; i++)
        if (!strcmp(n, LOOKS[i].name)) return &LOOKS[i];
    return &LOOK_DEFAULT;
}

// The three colours of a body's look (dark, mid, light), for small drawings such as the arrival card.
void ui_body_colors(const char *body, uint32_t out[3]) {
    const body_look_t *L = look_for(body);
    out[0] = L->dark;
    out[1] = L->mid;
    out[2] = L->light;
}

// ---- Noise ----------------------------------------------------------------------------------------

static inline float hash3(int x, int y, int z, int seed) {
    uint32_t h = (uint32_t)(x * 374761393 + y * 668265263 + z * 2147483647 + seed * 1274126177);
    h = (h ^ (h >> 13)) * 1274126177u;
    return (float)((h ^ (h >> 16)) & 0xFFFF) / 65535.0f;
}

static float vnoise(float x, float y, float z, int seed) {
    int xi = (int)floorf(x), yi = (int)floorf(y), zi = (int)floorf(z);
    float xf = x - xi, yf = y - yi, zf = z - zi;
    float u = xf * xf * (3 - 2 * xf), v = yf * yf * (3 - 2 * yf), w = zf * zf * (3 - 2 * zf);
    float c000 = hash3(xi, yi, zi, seed), c100 = hash3(xi + 1, yi, zi, seed), c010 = hash3(xi, yi + 1, zi, seed), c110 = hash3(xi + 1, yi + 1, zi, seed);
    float c001 = hash3(xi, yi, zi + 1, seed), c101 = hash3(xi + 1, yi, zi + 1, seed), c011 = hash3(xi, yi + 1, zi + 1, seed), c111 = hash3(xi + 1, yi + 1, zi + 1, seed);
    float x00 = c000 + (c100 - c000) * u, x10 = c010 + (c110 - c010) * u, x01 = c001 + (c101 - c001) * u, x11 = c011 + (c111 - c011) * u;
    float y0 = x00 + (x10 - x00) * v, y1 = x01 + (x11 - x01) * v;
    return y0 + (y1 - y0) * w;
}

static float fbm(float x, float y, float z, int oct, int seed) {
    float a = 0.5f, s = 0, f = 1;
    for (int i = 0; i < oct; i++) { s += a * vnoise(x * f, y * f, z * f, seed + i); f *= 2.03f; a *= 0.5f; }
    return s;
}

static inline uint32_t mix3(uint32_t a, uint32_t b, float t) {
    if (t < 0) t = 0;
    if (t > 1) t = 1;
    int r = (int)(((a >> 16) & 255) + (((int)((b >> 16) & 255) - (int)((a >> 16) & 255)) * t));
    int g = (int)(((a >> 8) & 255) + (((int)((b >> 8) & 255) - (int)((a >> 8) & 255)) * t));
    int bl = (int)((a & 255) + (((int)(b & 255) - (int)(a & 255)) * t));
    return (uint32_t)(r << 16 | g << 8 | bl);
}

// The drawn surface at the point (x, y, z) on the unit sphere (body frame, z north).
static uint32_t drawn_color(const body_look_t *L, float x, float y, float z, int oct) {
    float n = fbm(x * 3.0f + 11, y * 3.0f + 7, z * 3.0f + 3, oct, 1);
    switch (L->style) {
        case ST_GAS: {
            float lat = asinf(z);
            float band = sinf(lat * 14.0f + (fbm(x * 2, y * 2, z * 2, 3, 5) - 0.5f) * 3.0f);
            return mix3(mix3(L->dark, L->mid, 0.5f + band * 0.5f), L->light, fbm(x * 6, y * 6, z * 1.5f, 3, 9) - 0.3f);
        }
        case ST_DUNES: {
            // Long wind-streaked dunes: noise stretched along one direction, with a few craters' worth of dark.
            float streak = fbm(x * 2.0f, y * 2.0f, z * 16.0f, oct, 3);
            return mix3(mix3(L->dark, L->mid, n * 1.6f - 0.1f), L->light, streak * 1.4f - 0.55f);
        }
        case ST_ICE: {
            float crack = fabsf(vnoise(x * 9, y * 9, z * 9, 4) - 0.5f);
            uint32_t c = mix3(L->mid, L->light, n * 1.5f - 0.3f);
            return crack < 0.03f ? mix3(c, L->dark, 0.6f) : c;
        }
        case ST_CITY: {
            uint32_t c = mix3(L->dark, L->mid, n * 1.5f - 0.2f);
            float lights = vnoise(x * 40, y * 40, z * 40, 6);
            return lights > 0.78f ? mix3(c, L->light, (lights - 0.78f) * 4.0f) : c;
        }
        case ST_LAVA: {
            float flow = fbm(x * 5, y * 5, z * 5, oct, 7);
            uint32_t c = mix3(L->dark, L->mid, n * 1.4f - 0.2f);
            return flow > 0.62f ? mix3(c, L->light, (flow - 0.62f) * 5.0f) : c;
        }
        case ST_GREEN: {
            float wet = fbm(x * 4 + 3, y * 4, z * 4, oct, 8);
            uint32_t c = mix3(L->dark, L->mid, n * 1.5f - 0.2f);
            return mix3(c, L->light, wet * 1.2f - 0.5f);
        }
        case ST_OCEAN: {
            // Seas with lighter shallows; land from green lowlands to tan, snow on the heights and poles.
            float h = fbm(x * 2.2f + 5, y * 2.2f + 1, z * 2.2f + 9, oct, 4);
            const float sea = 0.52f;
            if (h < sea) return mix3(0x163E66, 0x2F6E9C, (h - (sea - 0.16f)) / 0.16f);
            float up = (h - sea) / (1.0f - sea);
            float polar = fabsf(z);
            if (up > 0.55f - polar * 0.35f || polar > 0.9f) return mix3(L->mid, L->light, (up - 0.4f) * 3.0f + (polar - 0.8f) * 4.0f);
            return mix3(L->dark, L->mid, up * 1.8f + (n - 0.5f) * 0.8f);
        }
        default: {
            // Rock: mottled, with darker crater floors where a coarse cell's noise dips.
            float crater = vnoise(x * 7, y * 7, z * 7, 2);
            uint32_t c = mix3(mix3(L->dark, L->mid, n * 1.6f - 0.2f), L->light, fbm(x * 9, y * 9, z * 9, 2, 3) - 0.45f);
            return crater < 0.18f ? mix3(c, L->dark, (0.18f - crater) * 4.0f) : c;
        }
    }
}

static inline uint32_t tex_color(const vmfd_planet_t *t, float lat, float lon) {
    float u = (lon - t->lon0) / t->dlon, v = (t->lat0 - lat) / t->dlat;
    if (t->dlon >= 359.0f) u -= floorf(u);
    if (u < 0 || u >= 1 || v < 0 || v >= 1) return 0x101010;
    int x = (int)(u * t->w), y = (int)(v * t->h);
    if (x >= t->w) x = t->w - 1;
    if (y >= t->h) y = t->h - 1;
    uint16_t p = t->px[y * t->w + x];
    return (uint32_t)((((p >> 11) & 31) << 19) | (((p >> 5) & 63) << 10) | ((p & 31) << 3));
}

// Between its pixels too, for a picture shown larger than it is.
static uint32_t tex_smooth(const vmfd_planet_t *t, float lat, float lon) {
    float u = (lon - t->lon0) / t->dlon, v = (t->lat0 - lat) / t->dlat;
    bool wrap = t->dlon >= 359.0f;
    if (wrap) u -= floorf(u);
    float fx = u * t->w - 0.5f, fy = v * t->h - 0.5f;
    int x0 = (int)floorf(fx), y0 = (int)floorf(fy);
    int tx = (int)((fx - x0) * 256), ty = (int)((fy - y0) * 256);
    uint32_t c[4];
    for (int i = 0; i < 4; i++) {
        int x = x0 + (i & 1), y = y0 + (i >> 1);
        if (wrap) x = (x + t->w) % t->w;
        x = x < 0 ? 0 : x >= t->w ? t->w - 1 : x;
        y = y < 0 ? 0 : y >= t->h ? t->h - 1 : y;
        uint16_t p = t->px[y * t->w + x];
        c[i] = (uint32_t)((((p >> 11) & 31) << 19) | (((p >> 5) & 63) << 10) | ((p & 31) << 3));
    }
    uint32_t out = 0;
    for (int s = 0; s <= 16; s += 8) {
        int a = (c[0] >> s) & 255, b = (c[1] >> s) & 255, d = (c[2] >> s) & 255, e = (c[3] >> s) & 255;
        int top = a * 256 + (b - a) * tx, bot = d * 256 + (e - d) * tx;
        out |= (uint32_t)((top * 256 + (bot - top) * ty) >> 16) << s;
    }
    return out;
}

static inline uint16_t to565(uint32_t c, float k) {
    if (k < 0) k = 0;
    if (k > 1.25f) k = 1.25f;
    int r = (int)(((c >> 16) & 255) * k), g = (int)(((c >> 8) & 255) * k), b = (int)((c & 255) * k);
    if (r > 255) r = 255;
    if (g > 255) g = 255;
    if (b > 255) b = 255;
    return (uint16_t)(((r & 0xF8) << 8) | ((g & 0xFC) << 3) | (b >> 3));
}

// ---- The widget -----------------------------------------------------------------------------------

typedef struct {
    int mode;                 // 0 globe, 1 the ground around you (falls back to the globe)
    int size;
    uint8_t *buf;             // RGB565 then the alpha plane (RGB565A8)
    lv_image_dsc_t img;
    bool drawn;               // buf holds a picture
    // What the picture was made from:
    char body[32];
    float clat, clon;
    int day, closeup;
    uint32_t tex_gen;
    // Markers: you and the destination (NAN when unknown).
    float ylat, ylon, dlat, dlon;
    char dest[40];
    // Where the star is overhead (NAN: not known, then the old day or night look), and your track.
    float slat, slon;
    float track[40][2];
    int track_n;
    uint32_t track_hash;
    // The close-up box when the picture is one.
    vmfd_planet_t box;
    // Turned by hand: the centre the player dragged it to, until a tap brings it back.
    bool turned, dragged, pressed;
    float vlat, vlon;
    uint32_t drawn_at;        // when it was last drawn while dragging
    // Flying down: how many times closer than the whole globe, where that's heading, and the
    // ground asked for so far.
    float zoom, zto;
    uint32_t view_gen, stale, settled;   // stale: a closer view of the body before this one
    float ask[3];
    uint32_t pts_gen;         // the known places drawn (StarMap's), and whether they're shown
    bool pts_on;
} planet_t;

static void planet_del_cb(lv_event_t *e) {
    planet_t *st = lv_event_get_user_data(e);
    free(st->buf);
    lv_free(st);
}

// Projects (lat, lon) into the picture; false when it's on the far side or off the close-up.
static bool project(const planet_t *st, float lat, float lon, float *px, float *py) {
    if (isnan(lat) || isnan(lon)) return false;
    float r = st->size / 2.0f, R = (r - 1) * st->zoom;
    if (st->closeup) {
        float u = (lon - st->box.lon0) / st->box.dlon, v = (st->box.lat0 - lat) / st->box.dlat;
        *px = u * st->size;
        *py = v * st->size;
        return u >= 0 && u <= 1 && v >= 0 && v <= 1;
    }
    float p0 = st->clat * DEG, l = (lon - st->clon) * DEG, p = lat * DEG;
    float x = cosf(p) * sinf(l);
    float y = cosf(p0) * sinf(p) - sinf(p0) * cosf(p) * cosf(l);
    float z = sinf(p0) * sinf(p) + cosf(p0) * cosf(p) * cosf(l);
    *px = r + x * R;
    *py = r - y * R;
    return z > 0 && *px >= 0 && *py >= 0 && *px < st->size && *py < st->size;
}

static void render(planet_t *st, const vmfd_planet_t *tex, bool have_tex, int step) {
    int S = st->size;
    uint16_t *rgb = (uint16_t *)st->buf;
    uint8_t *alpha = st->buf + (size_t)S * S * 2;
    const body_look_t *L = look_for(st->body);
    int oct = S > 200 ? 4 : 3;
    // Closer, the drawn ground gets finer (and a closer picture of the real one, when it has come).
    for (float z = st->zoom; z >= 2 && oct < 9; z /= 2) oct++;
    vmfd_planet_t near = {0};
    bool hn = have_tex && st->zoom > 1.3f && vmfd_planet(10, &near) && near.gen != st->stale;
    if (st->closeup) {
        // The ground around you, as the close-up picture has it: a square, lit evenly.
        for (int y = 0; y < S; y++)
            for (int x = 0; x < S; x++) {
                float lat = tex->lat0 - tex->dlat * (y + 0.5f) / S, lon = tex->lon0 + tex->dlon * (x + 0.5f) / S;
                rgb[y * S + x] = to565(tex_color(tex, lat, lon), 1.0f);
                alpha[y * S + x] = 255;
            }
        st->drawn = true;
        return;
    }
    float r = S / 2.0f, p0 = st->clat * DEG, l0 = st->clon * DEG;
    float sp0 = sinf(p0), cp0 = cosf(p0), sl0 = sinf(l0), cl0 = cosf(l0);
    // Sunlight in view space: up and to the left by day; from behind and to the right at night, so
    // where you are is dark with a lit rim.
    float lx = st->day ? -0.48f : 0.82f, ly = st->day ? 0.52f : 0.22f, lz = st->day ? 0.70f : -0.52f;
    // With the star's real place, its light falls where it does on the body: day around the point
    // under it, night on the far side, a soft edge between.
    bool real_sun = !isnan(st->slat) && !isnan(st->slon);
    float sx = 0, sy = 0, sz = 0;
    if (real_sun) {
        float sp = st->slat * DEG, sl = st->slon * DEG;
        sx = cosf(sp) * cosf(sl);
        sy = sinf(sp);
        sz = cosf(sp) * sinf(sl);
    }
    // step > 1 while the globe is being turned: one colour per step×step block, so it keeps up.
    if (step < 1) step = 1;
    float R = r * st->zoom;
    // The night side close up: dim, not black, so there's ground to see.
    float dark = st->zoom > 2 ? 0.42f : 0.13f;
    for (int y = 0; y < S; y += step) {
        float Y = (r - (y + step * 0.5f)) / R;
        for (int x = 0; x < S; x += step) {
            float X = (x + step * 0.5f - r) / R;
            float rho2 = X * X + Y * Y;
            int i = y * S + x;
            if (rho2 >= 1.0f) {
                for (int yy = y; yy < y + step && yy < S; yy++)
                    for (int xx = x; xx < x + step && xx < S; xx++) { alpha[yy * S + xx] = 0; rgb[yy * S + xx] = 0; }
                continue;
            }
            float Z = sqrtf(1.0f - rho2);
            // View → body frame (z north): rotate by the centre latitude, then longitude.
            float by = Y * cp0 + Z * sp0;                 // sin(lat)
            float t = Z * cp0 - Y * sp0;                  // cos(lat)·cos(dlon)
            float bx = t * cl0 - X * sl0, bz = t * sl0 + X * cl0;
            uint32_t c;
            if (have_tex) {
                float la = asinf(by) / DEG, lo = atan2f(bz, bx) / DEG;
                float nl = lo;
                if (hn) { while (nl < near.lon0) nl += 360; while (nl >= near.lon0 + 360) nl -= 360; }
                if (hn && la <= near.lat0 && la > near.lat0 - near.dlat && nl < near.lon0 + near.dlon) c = tex_smooth(&near, la, nl);
                else c = st->zoom > 1.3f ? tex_smooth(tex, la, lo) : tex_color(tex, la, lo);
            }
            else c = drawn_color(L, bx, bz, by, oct);
            float k;
            if (real_sun) {
                float sun = bx * sx + by * sy + bz * sz;          // the star's height in the sky there
                float d = (sun + 0.05f) / 0.18f;                  // dusk and dawn over a few degrees
                if (d < 0) d = 0;
                if (d > 1) d = 1;
                k = dark + (1 - dark) * d * (0.62f + 0.38f * (sun > 0 ? sun : 0)) * (0.8f + 0.2f * Z);
            } else {
                float lit = X * lx + Y * ly + Z * lz;
                k = 0.12f + 0.98f * (lit > 0 ? lit : 0) * (0.75f + 0.25f * Z);
            }
            uint16_t px = to565(c, k);
            if (step == 1) {
                rgb[i] = px;
                float edge = (1.0f - sqrtf(rho2)) * R;
                alpha[i] = edge >= 1.0f ? 255 : (uint8_t)(edge * 255);
                continue;
            }
            for (int yy = y; yy < y + step && yy < S; yy++)
                for (int xx = x; xx < x + step && xx < S; xx++) {
                    float XX = (xx + 0.5f - r) / R, YY = (r - (yy + 0.5f)) / R, q = XX * XX + YY * YY;
                    rgb[yy * S + xx] = px;
                    alpha[yy * S + xx] = q < 1.0f ? 255 : 0;
                }
        }
    }
    st->drawn = true;
}

static void planet_draw_cb_(lv_event_t *e);
static void planet_draw_cb(lv_event_t *e) {
    g_vmfd_step = "planet";
    planet_draw_cb_(e);
    g_vmfd_step = "";
}
static void planet_draw_cb_(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    planet_t *st = lv_event_get_user_data(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int S = st->size;
    lv_area_t ia = {a.x1, a.y1, a.x1 + S - 1, a.y1 + S - 1};
    if (st->drawn) {
        lv_draw_image_dsc_t d;
        lv_draw_image_dsc_init(&d);
        d.src = &st->img;
        lv_draw_image(layer, &d, &ia);
    } else {
        // No memory for a picture: a plain disc in the body's colour.
        lv_draw_rect_dsc_t r;
        lv_draw_rect_dsc_init(&r);
        r.bg_color = C(look_for(st->body)->mid);
        r.radius = LV_RADIUS_CIRCLE;
        lv_draw_rect(layer, &r, &ia);
    }
    // Where you've been on this body this flight, under everything else.
    if (st->track_n >= 2 && !st->closeup) {
        // Along the ground from each fix to the next, dotted: your trail, not a pointer.
        lv_draw_rect_dsc_t dot;
        lv_draw_rect_dsc_init(&dot);
        dot.radius = LV_RADIUS_CIRCLE;
        int dr = S > 200 ? 2 : 1;
        float px = -99, py = -99, gap = dr * 2 + 4;
        for (int k = 0; k + 1 < st->track_n; k++) {
            float p[2][3];
            for (int e = 0; e < 2; e++) {
                float la = st->track[k + e][0] * 0.0174533f, lo = st->track[k + e][1] * 0.0174533f;
                p[e][0] = cosf(la) * cosf(lo); p[e][1] = cosf(la) * sinf(lo); p[e][2] = sinf(la);
            }
            float c = p[0][0] * p[1][0] + p[0][1] * p[1][1] + p[0][2] * p[1][2];
            float w = acosf(c > 1 ? 1 : c < -1 ? -1 : c), sw = sinf(w);
            int n = (int)(w * S / 2) + 1;
            for (int i = 0; i <= n; i++) {
                float t = (float)i / n, u = 1 - t;
                if (sw > 1e-4f) { u = sinf((1 - t) * w) / sw; t = sinf(t * w) / sw; }
                float x = p[0][0] * u + p[1][0] * t, y = p[0][1] * u + p[1][1] * t, z = p[0][2] * u + p[1][2] * t;
                float sx, sy;
                if (!project(st, atan2f(z, sqrtf(x * x + y * y)) * 57.29578f, atan2f(y, x) * 57.29578f, &sx, &sy)) continue;
                if ((sx - px) * (sx - px) + (sy - py) * (sy - py) < gap * gap) continue;
                px = sx; py = sy;
                int cx = a.x1 + (int)sx, cy = a.y1 + (int)sy;
                // A dark edge, so it reads on any ground, day or night.
                lv_area_t da = {cx - dr - 1, cy - dr - 1, cx + dr, cy + dr};
                dot.bg_color = lv_color_hex(0x000000); dot.bg_opa = LV_OPA_50;
                lv_draw_rect(layer, &dot, &da);
                lv_area_t db = {cx - dr, cy - dr, cx + dr - 1, cy + dr - 1};
                dot.bg_color = C(T->accent); dot.bg_opa = LV_OPA_COVER;
                lv_draw_rect(layer, &dot, &db);
            }
        }
    }
    // The way from you to the destination, then the two markers.
    float yx, yy, dx, dy;
    bool yv = project(st, st->ylat, st->ylon, &yx, &yy), dv = project(st, st->dlat, st->dlon, &dx, &dy);
    if (!isnan(st->ylat) && !isnan(st->dlat)) {
        lv_draw_line_dsc_t l;
        lv_draw_line_dsc_init(&l);
        l.width = S > 200 ? 3 : 2;
        // Dashed by drawing every other step: LVGL 9.2 can't dash a slanted line.
        l.round_start = l.round_end = 1;
        float px = 0, py = 0;
        bool pv = false;
        for (int k = 0; k <= 40; k++) {
            float t = k / 40.0f;
            float dl = st->dlon - st->ylon;
            if (dl > 180) dl -= 360;
            if (dl < -180) dl += 360;
            float la = st->ylat + (st->dlat - st->ylat) * t, lo = st->ylon + dl * t;
            float qx, qy;
            bool qv = project(st, la, lo, &qx, &qy);
            if (qv && pv && (k & 1)) {
                l.p1.x = a.x1 + (int32_t)px; l.p1.y = a.y1 + (int32_t)py;
                l.p2.x = a.x1 + (int32_t)qx; l.p2.y = a.y1 + (int32_t)qy;
                // LVGL divides by the length: a line whose ends share a pixel crashes it.
                if (l.p1.x == l.p2.x && l.p1.y == l.p2.y) { px = qx; py = qy; pv = qv; continue; }
                l.color = lv_color_hex(0x000000);
                l.opa = LV_OPA_50;
                l.width = (S > 200 ? 3 : 2) + 3;
                lv_draw_line(layer, &l);
                l.color = C(T->ok);
                l.opa = LV_OPA_COVER;
                l.width = S > 200 ? 3 : 2;
                lv_draw_line(layer, &l);
            }
            px = qx; py = qy; pv = qv;
        }
    }
    // The known places on this body: a small square each, coloured by kind, dimmer once visited.
    vmfd_planet_t pts;
    if (st->pts_on && vmfd_planet(3, &pts) && pts.h == 3) {
        int n = pts.w, ps = S > 200 ? 2 : 1;
        if (st->zoom > 6) ps++;
        // Their names, on a big view: as many as fit without running into each other, more as you
        // get closer. They come in order of note.
        vmfd_planet_t nm;
        const char *name = NULL, *nend = NULL;
        if (S >= 200 && !st->closeup && vmfd_planet(11, &nm)) { name = (const char *)nm.px; nend = name + (size_t)nm.w * 2; }
        static lv_area_t used[40];
        int nu = 0, most = st->zoom < 1.5f ? 10 : st->zoom < 4 ? 18 : 40;
        // Kept clear for you, the destination and the scale bar.
        int bh = lv_font_get_line_height(F.body) / 2 + 2;
        for (int k = 0; k < 2; k++) {
            if (!(k == 0 ? yv : dv)) continue;
            int mx = a.x1 + (int)(k == 0 ? yx : dx), my = a.y1 + (int)(k == 0 ? yy : dy);
            const char *w = k == 0 ? ui_up("You") : ui_up(st->dest);
            int ww = 18 + lv_text_get_width(w, (uint32_t)strlen(w), F.body, 2);
            bool right = mx - a.x1 <= S / 2;
            used[nu++] = (lv_area_t){right ? mx - 8 : mx - ww, my - bh, right ? mx + ww : mx + 8, my + bh};
        }
        used[nu++] = (lv_area_t){a.x1 + S - S / 5 - 10, a.y1 + S - 26, a.x1 + S, a.y1 + S};
        lv_draw_label_dsc_t ld;
        lv_draw_label_dsc_init(&ld);
        ld.font = &lv_font_montserrat_12;
        ld.text_local = 1;
        int th = lv_font_get_line_height(ld.font);
        lv_draw_rect_dsc_t r;
        lv_draw_rect_dsc_init(&r);
        r.border_color = lv_color_hex(0x000000);
        r.border_width = 1;
        // The squares first, then the names over them.
        const char *first = name;
        for (int pass = 0; pass < (first ? 2 : 1); pass++) {
        name = first;
        for (int i = 0; i < n; i++) {
            float la = (int16_t)pts.px[i] / 100.0f, lo = (int16_t)pts.px[n + i] / 100.0f;
            int kind = pts.px[2 * n + i];
            float qx, qy;
            const char *me = name;
            int len = 0;
            if (name) {
                while (name + len < nend && name[len] != '\n' && name[len]) len++;
                name += len + 1;
                if (name >= nend) name = NULL;
            }
            if (!project(st, la, lo, &qx, &qy)) continue;
            int cat = kind & 7;
            r.bg_color = C(cat == 2 ? T->accent2 : cat == 3 ? T->caution : cat == 4 ? T->text : T->dim);
            r.bg_opa = (kind & 8) ? LV_OPA_40 : LV_OPA_COVER;
            r.border_opa = (kind & 8) ? LV_OPA_30 : LV_OPA_70;
            lv_area_t m = {a.x1 + (int)qx - ps, a.y1 + (int)qy - ps, a.x1 + (int)qx + ps, a.y1 + (int)qy + ps};
            if (!pass) { lv_draw_rect(layer, &r, &m); continue; }
            if (!len || nu >= most) continue;
            char t[40];
            snprintf(t, sizeof t, "%.*s", len, me);
            int tw = lv_text_get_width(t, (uint32_t)strlen(t), ld.font, 0);
            lv_area_t ta = {m.x2 + 4, m.y1 + ps - th / 2, m.x2 + 4 + tw, m.y1 + ps + th / 2};
            if (ta.x2 > a.x1 + S) { ta.x2 = m.x1 - 4; ta.x1 = ta.x2 - tw; }
            bool hit = ta.y1 < a.y1 || ta.y2 > a.y1 + S || ta.x1 < a.x1;
            for (int u = 0; u < nu && !hit; u++) hit = ta.x1 <= used[u].x2 + 4 && ta.x2 >= used[u].x1 - 4 && ta.y1 <= used[u].y2 && ta.y2 >= used[u].y1;
            if (hit) continue;
            used[nu++] = ta;
            ld.text = t;
            ld.color = lv_color_hex(0x000000);
            for (int o = -1; o <= 1; o += 2) { lv_area_t sh = ta; lv_area_move(&sh, o, 1); lv_draw_label(layer, &ld, &sh); }
            ld.color = lv_color_hex(0xFFFFFF);
            lv_draw_label(layer, &ld, &ta);
        }
        }
    }
    int mr = S > 200 ? 7 : 5;
    if (dv) {
        lv_draw_rect_dsc_t r;
        lv_draw_rect_dsc_init(&r);
        r.bg_color = C(T->ok);
        r.border_color = lv_color_hex(0x000000);
        r.border_width = 2;
        lv_area_t m = {a.x1 + (int)dx - mr, a.y1 + (int)dy - mr, a.x1 + (int)dx + mr, a.y1 + (int)dy + mr};
        lv_draw_rect(layer, &r, &m);
    }
    if (yv) {
        lv_draw_rect_dsc_t r;
        lv_draw_rect_dsc_init(&r);
        r.bg_color = C(T->accent);
        r.radius = LV_RADIUS_CIRCLE;
        r.border_color = lv_color_hex(0x000000);
        r.border_width = 2;
        lv_area_t m = {a.x1 + (int)yx - mr, a.y1 + (int)yy - mr, a.x1 + (int)yx + mr, a.y1 + (int)yy + mr};
        lv_draw_rect(layer, &r, &m);
    }
    // How far across: a bar of a round length, bottom right.
    float rkm = vmfd_f(VF_VG_RADIUS_KM, NAN);
    if (S >= 200 && !st->closeup && rkm > 0) {
        float kmpx = rkm / (S / 2.0f * st->zoom), want = kmpx * S / 5, unit = powf(10, floorf(log10f(want)));
        float len = want / unit >= 5 ? 5 * unit : want / unit >= 2 ? 2 * unit : unit;
        int px = (int)(len / kmpx);
        lv_draw_rect_dsc_t r;
        lv_draw_rect_dsc_init(&r);
        r.bg_color = C(T->text);
        lv_area_t b = {a.x1 + S - px, a.y1 + S - 3, a.x1 + S - 1, a.y1 + S - 2};
        lv_draw_rect(layer, &r, &b);
        lv_area_t e1 = {b.x1, b.y1 - 4, b.x1 + 1, b.y2}, e2 = {b.x2 - 1, b.y1 - 4, b.x2, b.y2};
        lv_draw_rect(layer, &r, &e1);
        lv_draw_rect(layer, &r, &e2);
        char t[20];
        if (len < 1) snprintf(t, sizeof t, "%.0f m", len * 1000); else snprintf(t, sizeof t, "%.0f km", len);
        lv_draw_label_dsc_t ld;
        lv_draw_label_dsc_init(&ld);
        ld.font = &lv_font_montserrat_12;
        ld.text_local = 1;
        ld.text = t;
        ld.color = C(T->text);
        ld.align = LV_TEXT_ALIGN_RIGHT;
        lv_area_t ta = {a.x1 + S - 90, b.y1 - 6 - lv_font_get_line_height(ld.font), a.x1 + S - 1, b.y1 - 6};
        lv_draw_label(layer, &ld, &ta);
    }
    // Names beside the markers on a big view: dark-edged so they read on any ground,
    // kept inside the disc and shortened to fit.
    if (S >= 200) {
        lv_draw_label_dsc_t t;
        lv_draw_label_dsc_init(&t);
        t.font = F.body;
        // Space letters as this theme's labels do, and measure with it.
        int ls = (T->variant == VT_VAR_ANVIL || T->variant == VT_VAR_DRAKE || T->variant == VT_VAR_GREYS)
                     ? ((T->variant != VT_VAR_ANVIL && !g_compact) ? 2 : 1) : 0;
        t.letter_space = ls;
        int lh = lv_font_get_line_height(F.body);
        bool near = yv && dv && fabsf(yx - dx) < 3 * mr + 6 && fabsf(yy - dy) < lh;
        for (int k = 0; k < 2; k++) {
            bool v = k == 0 ? yv : dv;
            if (!v || (k == 0 && near)) continue;   // close together: the destination's name says enough
            const char *src = k == 0 ? ui_up("You") : (st->dest[0] ? ui_up(st->dest) : NULL);
            if (!src) continue;
            float mx = k == 0 ? yx : dx, my = k == 0 ? yy : dy;
            int right = S - ((int)mx + mr + 4), left = (int)mx - mr - 4;
            bool on_right = right >= left;
            int room = (on_right ? right : left) - 8;   // clear of a frame drawn over the disc edge
            if (room < 24) continue;
            char txt[64];
            snprintf(txt, sizeof txt, "%s", src);
            int n = (int)strlen(txt);
            while (n > 3 && lv_text_get_width(txt, n, F.body, ls) > room) {
                n--;
                while (n > 0 && (txt[n] & 0xC0) == 0x80) n--;   // don't split a UTF-8 letter
                snprintf(txt + n, sizeof txt - n, "..");
                n = (int)strlen(txt) - 2;
            }
            int tw = lv_text_get_width(txt, (uint32_t)strlen(txt), F.body, ls);
            int y0 = a.y1 + (int)my - lh / 2;
            if (y0 < a.y1) y0 = a.y1;
            if (y0 + lh > a.y1 + S) y0 = a.y1 + S - lh;
            lv_area_t ta;
            ta.x1 = on_right ? a.x1 + (int)mx + mr + 4 : a.x1 + (int)mx - mr - 4 - tw;
            ta.x2 = ta.x1 + tw;
            ta.y1 = y0; ta.y2 = y0 + lh;
            t.text = txt;
            t.color = lv_color_hex(0x000000);
            for (int ox = -1; ox <= 1; ox += 2) {
                lv_area_t sa = ta;
                lv_area_move(&sa, ox, 1);
                lv_draw_label(layer, &t, &sa);
            }
            t.color = C(k == 0 ? T->accent : T->ok);
            lv_draw_label(layer, &t, &ta);
        }
    }
}

// A tap on a globe turned by hand brings it back to where you are; otherwise it switches between
// the globe and the ground around you (when there's a close-up to show).
static void planet_click_cb(lv_event_t *e) {
    planet_t *st = lv_event_get_user_data(e);
    if (st->dragged) return;   // the end of a drag, not a tap
    if (st->turned) st->turned = false;
    else if (st->zto <= 1.01f) st->mode ^= 1;
    st->drawn = false;
    ui_planet_update(lv_event_get_target(e));
}

// A finger dragged across the globe turns it: left and right in longitude, up and down in
// latitude, as if the globe were under the finger. While it moves the globe is drawn in 3-pixel
// blocks, at most every 50 ms; on release, in full.
static void planet_drag_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    planet_t *st = lv_event_get_user_data(e);
    lv_event_code_t code = lv_event_get_code(e);
    if (code == LV_EVENT_PRESSED) { st->dragged = false; st->pressed = true; return; }
    if (code == LV_EVENT_RELEASED || code == LV_EVENT_PRESS_LOST) {
        st->pressed = false;
        if (st->dragged && st->buf) {
            st->drawn = false;   // drawn again in full
            ui_planet_update(o);
        }
        return;
    }
    if (code != LV_EVENT_PRESSING || st->closeup || !st->buf) return;
    lv_indev_t *in = lv_indev_active();
    if (!in) return;
    lv_point_t v;
    lv_indev_get_vect(in, &v);
    if (!v.x && !v.y) return;
    if (!st->turned) {
        st->turned = true;
        st->vlat = isnan(st->clat) ? 0 : st->clat;
        st->vlon = isnan(st->clon) ? 0 : st->clon;
    }
    st->dragged = true;
    float r = st->size / 2.0f * st->zoom, k = 1.0f / (r * DEG);   // degrees per pixel at the middle
    st->vlon -= v.x * k / fmaxf(0.2f, cosf(st->vlat * DEG));
    st->vlat += v.y * k;
    if (st->vlat > 89.0f) st->vlat = 89.0f;
    if (st->vlat < -89.0f) st->vlat = -89.0f;
    st->vlon = fmodf(st->vlon + 540.0f, 360.0f) - 180.0f;
    uint32_t now = vmfd_millis();
    if (now - st->drawn_at < 50) return;
    st->drawn_at = now;
    vmfd_planet_t globe = {0};
    bool hg = vmfd_planet(0, &globe);
    st->clat = st->vlat;
    st->clon = st->vlon;
    render(st, &globe, hg, st->size > 160 ? 3 : 2);
    lv_obj_invalidate(o);
}

lv_obj_t *ui_planet(lv_obj_t *parent, int size, int mode) {
    lv_obj_t *o = ui_box(parent);
    lv_obj_set_size(o, size, size);
    lv_obj_add_flag(o, LV_OBJ_FLAG_OVERFLOW_VISIBLE);
    planet_t *st = lv_malloc(sizeof(planet_t));
    memset(st, 0, sizeof *st);
    st->mode = mode;
    st->size = size;
    st->zoom = st->zto = 1;
    st->clat = st->clon = NAN;
    st->ylat = st->ylon = st->dlat = st->dlon = NAN;
    st->day = -1;
    st->slat = st->slon = NAN;
    st->buf = malloc((size_t)size * size * 3);
    if (st->buf) {
        st->img.header.magic = LV_IMAGE_HEADER_MAGIC;
        st->img.header.cf = LV_COLOR_FORMAT_RGB565A8;
        st->img.header.w = (uint32_t)size;
        st->img.header.h = (uint32_t)size;
        st->img.header.stride = (uint32_t)size * 2;
        st->img.data = st->buf;
        st->img.data_size = (uint32_t)size * size * 3;
    }
    lv_obj_set_user_data(o, st);
    lv_obj_add_event_cb(o, planet_draw_cb, LV_EVENT_DRAW_MAIN, st);
    lv_obj_add_event_cb(o, planet_del_cb, LV_EVENT_DELETE, st);
    lv_obj_add_flag(o, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(o, planet_click_cb, LV_EVENT_CLICKED, st);
    lv_obj_add_event_cb(o, planet_drag_cb, LV_EVENT_PRESSED, st);
    lv_obj_add_event_cb(o, planet_drag_cb, LV_EVENT_PRESSING, st);
    lv_obj_add_event_cb(o, planet_drag_cb, LV_EVENT_RELEASED, st);
    lv_obj_add_event_cb(o, planet_drag_cb, LV_EVENT_PRESS_LOST, st);
    // A drag here turns the globe: it doesn't scroll what's around it or swipe the page.
    lv_obj_remove_flag(o, LV_OBJ_FLAG_SCROLL_CHAIN_HOR | LV_OBJ_FLAG_SCROLL_CHAIN_VER | LV_OBJ_FLAG_GESTURE_BUBBLE);
    return o;
}

// Follows VerseGuide and the PlanetFab pictures; draws the picture again only when what it shows changes.
void ui_planet_update(lv_obj_t *o) {
    if (!o) return;
    planet_t *st = lv_obj_get_user_data(o);
    const char *body = vmfd_get_s(VF_VG_BODY);
    if (!body) body = vmfd_get_s(VF_LOC_BODY);
    float ylat = vmfd_f(VF_VG_LAT, NAN), ylon = vmfd_f(VF_VG_LON, NAN);
    float dlat = vmfd_f(VF_VG_DEST_LAT, NAN), dlon = vmfd_f(VF_VG_DEST_LON, NAN);
    bool known;
    bool dayb = true;
    known = vmfd_get_b(VF_VG_SUN_DAY, &dayb);
    int day = known ? (dayb ? 1 : 0) : 1;
    const char *to = vmfd_get_s(VF_VG_ROUTE_TO);
    float slat = vmfd_f(VF_NAV_SUN_LAT, NAN), slon = vmfd_f(VF_NAV_SUN_LON, NAN);
    // The track: parsed again only when it changes.
    const char *tr = vmfd_get_s(VF_NAV_TRACK);
    uint32_t th = 5381;
    for (const char *c = tr ? tr : ""; *c; c++) th = th * 33 + (uint8_t)*c;
    bool track_changed = th != st->track_hash;
    if (track_changed) {
        st->track_hash = th;
        st->track_n = 0;
        const char *c = tr ? tr : "";
        while (*c && st->track_n < 40) {
            char *end;
            float la = strtof(c, &end);
            if (end == c || *end != ',') break;
            float lo = strtof(end + 1, &end);
            st->track[st->track_n][0] = la;
            st->track[st->track_n][1] = lo;
            st->track_n++;
            c = *end == ';' ? end + 1 : end;
            if (!*end) break;
        }
    }
    vmfd_planet_t globe = {0}, close = {0};
    bool hg = vmfd_planet(0, &globe), hc = st->mode == 1 && vmfd_planet(1, &close);
    float clat = isnan(ylat) ? 0 : ylat, clon = isnan(ylon) ? 0 : ylon;
    if (st->turned && !hc) { clat = st->vlat; clon = st->vlon; }
    uint32_t gen = hc ? close.gen + 0x10000u : hg ? globe.gen : 0;
    // The star moves across the body as it turns: drawn again every couple of degrees.
    bool sun_moved = isnan(slat) != isnan(st->slat) || (!isnan(slat) && (fabsf(slat - st->slat) > 2.0f || fabsf(remainderf(slon - st->slon, 360.0f)) > 2.0f));
    bool redraw = !st->drawn || strncmp(st->body, body ? body : "", sizeof st->body) || st->day != day || st->tex_gen != gen || sun_moved ||
                  st->closeup != (int)hc ||
                  (!hc && (st->turned ? (clat != st->clat || clon != st->clon) : (fabsf(clat - st->clat) > 1.0f / st->zoom || fabsf(clon - st->clon) > 1.0f / st->zoom)));
    bool moved = !(st->ylat == ylat || (isnan(st->ylat) && isnan(ylat))) || !(st->ylon == ylon || (isnan(st->ylon) && isnan(ylon))) ||
                 !(st->dlat == dlat || (isnan(st->dlat) && isnan(dlat))) || !(st->dlon == dlon || (isnan(st->dlon) && isnan(dlon)));
    st->ylat = ylat; st->ylon = ylon; st->dlat = dlat; st->dlon = dlon;
    snprintf(st->dest, sizeof st->dest, "%s", to ? to : "");
    // While a finger turns it, the drag draws it (coarsely); in full once it lets go.
    if (st->pressed && st->turned) redraw = false;
    // On the way down (or up): a few quick frames, then in full.
    bool moving = fabsf(st->zoom - st->zto) > st->zto * 0.01f;
    if (moving) {
        float f = st->zto / st->zoom;
        st->zoom = fabsf(f - 1) < 0.12f ? st->zto : st->zoom * powf(f, 0.45f);
        redraw = true;
    }
    // There a moment: the real ground, closer, if there's a map of it and it isn't here yet.
    vmfd_planet_t near = {0};
    if (vmfd_planet(10, &near) && near.gen != st->view_gen) { st->view_gen = near.gen; if (st->zoom > 1.3f) redraw = true; }
    float rkm = vmfd_f(VF_VG_RADIUS_KM, NAN);
    uint32_t now = vmfd_millis();
    if (moving || st->pressed || redraw) st->settled = now;
    else if (hg && !hc && st->zoom > 1.3f && rkm > 0 && now - st->settled > 250) {
        float span = 2 * rkm / st->zoom, deg = rkm * DEG;
        float off = hypotf((clat - st->ask[0]) * deg, remainderf(clon - st->ask[1], 360) * deg * cosf(clat * DEG));
        if (st->ask[2] <= 0 || off > span * 0.2f || span * 1.5f < st->ask[2] * 0.7f || span * 1.5f > st->ask[2] * 1.3f) {
            st->ask[0] = clat; st->ask[1] = clon; st->ask[2] = span * 1.5f;
            vmfd_send_view(clat, clon, st->ask[2]);
        }
    }
    if (strncmp(st->body, body ? body : "", sizeof st->body)) {
        vmfd_planet_t old;
        st->stale = vmfd_planet(10, &old) ? old.gen : 0;
        st->ask[2] = 0;
        st->zoom = st->zto = 1;
        st->turned = false;
    }
    if (redraw && st->buf) {
        snprintf(st->body, sizeof st->body, "%s", body ? body : "");
        st->day = day;
        st->slat = slat;
        st->slon = slon;
        st->tex_gen = gen;
        st->closeup = hc;
        st->clat = clat;
        st->clon = clon;
        if (hc) st->box = close;
        render(st, hc ? &close : &globe, hc || hg, moving && st->size > 160 ? 3 : 1);
    } else if (redraw) {
        snprintf(st->body, sizeof st->body, "%s", body ? body : "");
    }
    // The known places changed, or were turned on or off.
    vmfd_planet_t pts;
    bool on = vmfd_b(VF_NAV_POIS_ON);
    uint32_t pg = vmfd_planet(3, &pts) ? pts.gen : 0;
    if (pg != st->pts_gen || on != st->pts_on) {
        st->pts_gen = pg;
        st->pts_on = on;
        moved = true;
    }
    if (redraw || moved || track_changed) lv_obj_invalidate(o);
}

// Closer to, or further from, the ground in the middle of the view; 0: the whole globe, over you.
void ui_planet_zoom(lv_obj_t *o, int dir) {
    planet_t *st = o ? lv_obj_get_user_data(o) : NULL;
    if (!st) return;
    float km = vmfd_f(VF_VG_RADIUS_KM, 500), most = km * 2 / 8;   // down to 8 km across
    if (dir == 0) { st->zto = 1; st->turned = false; }
    else st->zto *= dir > 0 ? 1.8f : 1 / 1.8f;
    if (st->zto < 1) st->zto = 1;
    if (st->zto > most) st->zto = most;
    st->mode = 0;
    ui_planet_update(o);
}

bool ui_planet_has_map(void) {
    return vmfd_planet(0, NULL);
}
