// StarScreen wire protocol v1 (see protocol/PROTOCOL.md) and the field value store.
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <math.h>

#include "vmfd_internal.h"
#include "vmfd_audio.h"
#ifdef ESP_PLATFORM
#include "esp_heap_caps.h"
#endif

// What the panel was doing, for the heap check below: the last messages it handled (type, and
// the kind of model or picture) and the step of drawing it was in.
static uint8_t s_last_in[12][2];
static uint8_t s_last_in_at;
volatile const char *g_vmfd_step = "";

// ---- Value store ----------------------------------------------------------------------------

typedef struct {
    uint8_t present;
    uint8_t n;  // f32x4 count
    union {
        float f;
        int32_t i;
        int64_t l;
        float f4[4];
    } v;
} slot_t;

// On the heap (allocated at start with the text pool): 13 KB the ESP32 without PSRAM can't spare
// in static memory.
static slot_t *s_slots;
// Text values live in a pool allocated at start, one slot per text field (kept off the static
// memory, which the ESP32 without PSRAM has little of).
static char (*s_str_pool)[VMFD_STR_MAX];
static int16_t s_str_slot[VMFD_FIELD_COUNT];
static char s_str_none[VMFD_STR_MAX];

static void str_pool_init(void) {
    if (!s_slots) s_slots = calloc(VMFD_FIELD_COUNT, sizeof *s_slots);
    if (s_str_pool) return;
    int n = 0;
    for (int i = 0; i < VMFD_FIELD_COUNT; i++) s_str_slot[i] = (int16_t)(VMFD_FIELDS[i].type == VT_STR ? n++ : -1);
    s_str_pool = calloc((size_t)(n ? n : 1), VMFD_STR_MAX);
}

static char *str_of(int i) {
    if (!s_str_pool || s_str_slot[i] < 0) return s_str_none;
    return s_str_pool[s_str_slot[i]];
}
static uint32_t s_generation;

static int index_of(uint16_t id) {
    int lo = 0, hi = VMFD_FIELD_COUNT - 1;
    while (lo <= hi) {
        int mid = (lo + hi) / 2;
        uint16_t m = VMFD_FIELDS[mid].id;
        if (m == id) return mid;
        if (m < id) lo = mid + 1; else hi = mid - 1;
    }
    return -1;
}

static const slot_t *slot(uint16_t id) {
    int i = index_of(id);
    return (i >= 0 && s_slots && s_slots[i].present) ? &s_slots[i] : NULL;
}

bool vmfd_get_f(uint16_t id, float *out) {
    const slot_t *s = slot(id);
    int i = index_of(id);
    if (!s) return false;
    switch (VMFD_FIELDS[i].type) {
        case VT_F32: *out = s->v.f; return true;
        case VT_I32: case VT_U8: case VT_BOOL: *out = (float)s->v.i; return true;
        case VT_I64: *out = (float)s->v.l; return true;
        default: return false;
    }
}

bool vmfd_get_i(uint16_t id, int32_t *out) {
    const slot_t *s = slot(id);
    int i = index_of(id);
    if (!s) return false;
    switch (VMFD_FIELDS[i].type) {
        case VT_I32: case VT_U8: case VT_BOOL: *out = s->v.i; return true;
        case VT_F32: *out = (int32_t)s->v.f; return true;
        case VT_I64: *out = (int32_t)s->v.l; return true;
        default: return false;
    }
}

bool vmfd_get_l(uint16_t id, int64_t *out) {
    const slot_t *s = slot(id);
    int i = index_of(id);
    if (!s) return false;
    if (VMFD_FIELDS[i].type == VT_I64) { *out = s->v.l; return true; }
    int32_t v;
    if (vmfd_get_i(id, &v)) { *out = v; return true; }
    return false;
}

bool vmfd_get_b(uint16_t id, bool *out) {
    int32_t v;
    if (!vmfd_get_i(id, &v)) return false;
    *out = v != 0;
    return true;
}

const char *vmfd_get_s(uint16_t id) {
    int i = index_of(id);
    if (i < 0 || !s_slots || !s_slots[i].present || VMFD_FIELDS[i].type != VT_STR) return NULL;
    return str_of(i);
}

int vmfd_get_f4(uint16_t id, float out[4]) {
    int i = index_of(id);
    if (i < 0 || !s_slots || !s_slots[i].present || VMFD_FIELDS[i].type != VT_F32X4) return 0;
    for (int k = 0; k < s_slots[i].n; k++) out[k] = s_slots[i].v.f4[k];
    return s_slots[i].n;
}

float vmfd_f(uint16_t id, float fallback) { float v; return vmfd_get_f(id, &v) ? v : fallback; }
int32_t vmfd_i(uint16_t id, int32_t fallback) { int32_t v; return vmfd_get_i(id, &v) ? v : fallback; }
bool vmfd_b(uint16_t id) { bool v; return vmfd_get_b(id, &v) && v; }
uint32_t vmfd_store_generation(void) { return s_generation; }

// ---- Framing --------------------------------------------------------------------------------

uint16_t vmfd_crc16(const uint8_t *data, size_t len) {
    uint16_t crc = 0xFFFF;
    for (size_t i = 0; i < len; i++) {
        crc ^= (uint16_t)data[i] << 8;
        for (int b = 0; b < 8; b++) crc = (crc & 0x8000) ? (uint16_t)((crc << 1) ^ 0x1021) : (uint16_t)(crc << 1);
    }
    return crc;
}

// COBS(payload ‖ crc) ‖ 0x00. Returns the frame length, 0 if it doesn't fit.
size_t vmfd_frame_encode(const uint8_t *payload, size_t len, uint8_t *out, size_t out_size) {
    uint8_t body[VMFD_MAX_FRAME + 2];
    if (len > VMFD_MAX_FRAME) return 0;
    memcpy(body, payload, len);
    uint16_t crc = vmfd_crc16(payload, len);
    body[len] = (uint8_t)(crc & 0xFF);
    body[len + 1] = (uint8_t)(crc >> 8);
    size_t blen = len + 2;
    if (out_size < blen + blen / 254 + 3) return 0;

    size_t o = 0, code_at = o++;
    uint8_t code = 1;
    for (size_t i = 0; i < blen; i++) {
        if (body[i] == 0) {
            out[code_at] = code;
            code_at = o++;
            code = 1;
        } else {
            out[o++] = body[i];
            if (++code == 0xFF) {
                out[code_at] = code;
                code_at = o++;
                code = 1;
            }
        }
    }
    out[code_at] = code;
    out[o++] = 0;
    return o;
}

static void send_payload(const uint8_t *payload, size_t len) {
    uint8_t frame[VMFD_MAX_FRAME + 16];
    size_t n = vmfd_frame_encode(payload, len, frame, sizeof frame);
    if (n) vmfd_port_write(frame, n);
}

// ---- Protocol state -------------------------------------------------------------------------

static uint8_t s_rx[VMFD_MAX_FRAME + 16];
static size_t s_rx_len;
static bool s_rx_overflow;
static uint32_t s_bad_crc, s_too_long, s_frames;   // for the "missed a model" note
static bool s_welcomed;
static uint32_t s_last_rx_ms;
static uint32_t s_last_hello_ms;
static uint32_t s_last_ping_ms;
static uint8_t s_link_state = VMFD_LINK_NO_GAME;
static uint8_t s_kind;
static char s_name[32];
static const uint16_t *s_subs;
static int s_sub_count;
static uint8_t s_next_req = 1;

void vmfd_proto_init(uint8_t kind, const char *name, const uint16_t *subs, int sub_count) {
    str_pool_init();
    s_kind = kind;
    strncpy(s_name, name ? name : "panel", sizeof s_name - 1);
    s_subs = subs;
    s_sub_count = sub_count;
    s_last_rx_ms = vmfd_millis() - 100000;
    s_last_hello_ms = vmfd_millis() - 100000;
}

// A new role for the panel (Settings): it says hello again with its new kind and fields.
void vmfd_proto_set_kind(uint8_t kind, const uint16_t *subs, int sub_count) {
    s_kind = kind;
    s_subs = subs;
    s_sub_count = sub_count;
    s_welcomed = false;
    s_last_hello_ms = vmfd_millis() - 100000;
}

bool vmfd_proto_welcomed(void) { return s_welcomed; }

vmfd_link_t vmfd_link(void) {
    if (!s_welcomed || (uint32_t)(vmfd_millis() - s_last_rx_ms) > 3000) return VMFD_LINK_NO_BRIDGE;
    return (vmfd_link_t)s_link_state;
}

static void send_hello(void) {
    uint8_t p[8 + 64 + 2 * 200 + 34];
    size_t o = 0;
    p[o++] = 0x01;
    p[o++] = VMFD_PROTO_VERSION;
    p[o++] = s_kind;
    size_t nl = strlen(s_name);
    p[o++] = (uint8_t)nl;
    memcpy(p + o, s_name, nl);
    o += nl;
    if (!s_subs) {
        p[o++] = 0xFF;
        p[o++] = 0xFF;
    } else {
        int n = s_sub_count > 200 ? 200 : s_sub_count;
        p[o++] = (uint8_t)(n & 0xFF);
        p[o++] = (uint8_t)(n >> 8);
        for (int i = 0; i < n; i++) {
            p[o++] = (uint8_t)(s_subs[i] & 0xFF);
            p[o++] = (uint8_t)(s_subs[i] >> 8);
        }
    }
    // Since 0.2: the firmware version and the board id, so the bridge can offer updates.
    const char *extra[2] = {VMFD_FW_VERSION, vmfd_board_id()};
    for (int i = 0; i < 2; i++) {
        size_t n = extra[i] ? strlen(extra[i]) : 0;
        if (n > 15) n = 15;
        p[o++] = (uint8_t)n;
        if (n) memcpy(p + o, extra[i], n);
        o += n;
    }
    send_payload(p, o);
}

void vmfd_send_update(uint8_t op) {
    uint8_t p[3] = {0x0B, 5, op};
    send_payload(p, sizeof p);
}

void vmfd_send_action(const char *action, uint16_t hold_ms) {
    uint8_t p[8 + 64];
    size_t n = strlen(action);
    if (n > 63) n = 63;
    p[0] = 0x05;
    p[1] = s_next_req++;
    if (s_next_req == 0) s_next_req = 1;
    p[2] = (uint8_t)(hold_ms & 0xFF);
    p[3] = (uint8_t)(hold_ms >> 8);
    p[4] = (uint8_t)n;
    memcpy(p + 5, action, n);
    send_payload(p, 5 + n);
}

static uint32_t rd_u32(const uint8_t *b) { return (uint32_t)b[0] | ((uint32_t)b[1] << 8) | ((uint32_t)b[2] << 16) | ((uint32_t)b[3] << 24); }

static void apply_state(const uint8_t *p, size_t len) {
    if (len < 3) return;
    s_link_state = p[1];
    uint8_t count = p[2];
    size_t o = 3;
    for (uint8_t k = 0; k < count; k++) {
        if (o + 3 > len) return;
        uint16_t id = (uint16_t)(p[o] | (p[o + 1] << 8));
        uint8_t type = p[o + 2];
        o += 3;
        int i = index_of(id);
        slot_t tmp = {0};
        char str[VMFD_STR_MAX];
        str[0] = 0;
        size_t need = 0;
        switch (type) {
            case 0: break;
            case VT_BOOL: case VT_U8: need = 1; break;
            case VT_I32: case VT_F32: need = 4; break;
            case VT_I64: need = 8; break;
            case VT_STR: need = (o < len) ? 1u + p[o] : 1; break;
            case VT_F32X4: need = (o < len) ? 1u + 4u * (p[o] > 4 ? 4 : p[o]) : 1; break;
            default: return;  // unknown type: can't skip safely
        }
        if (o + need > len) return;
        if (type != 0) {
            tmp.present = 1;
            switch (type) {
                case VT_BOOL: case VT_U8: tmp.v.i = p[o]; break;
                case VT_I32: tmp.v.i = (int32_t)rd_u32(p + o); break;
                case VT_F32: { uint32_t u = rd_u32(p + o); memcpy(&tmp.v.f, &u, 4); break; }
                case VT_I64: { uint64_t lo = rd_u32(p + o), hi = rd_u32(p + o + 4); tmp.v.l = (int64_t)(lo | (hi << 32)); break; }
                case VT_STR: { size_t n = p[o]; if (n > VMFD_STR_MAX - 1) n = VMFD_STR_MAX - 1; memcpy(str, p + o + 1, n); str[n] = 0; break; }
                case VT_F32X4: { tmp.n = p[o] > 4 ? 4 : p[o]; for (int q = 0; q < tmp.n; q++) { uint32_t u = rd_u32(p + o + 1 + 4 * q); memcpy(&tmp.v.f4[q], &u, 4); } break; }
            }
        }
        o += need;
        if (i < 0) continue;            // a field from a newer bridge: skip it
        if (type != 0 && type != VMFD_FIELDS[i].type) continue;
        if (!s_slots) str_pool_init();
        if (!s_slots) continue;
        s_slots[i] = tmp;
        if (type == VT_STR) memcpy(str_of(i), str, VMFD_STR_MAX);
    }
    s_generation++;
}

// ---- Ship outline (SHAPE): rev:i32 chunk:u8 chunks:u8 count:u8 segs[count][6], 3D ------------
#define VMFD_SHAPE_MAX 720
// On the heap when the first outline arrives (4 KB of static RAM the 2.8" CYD can't spare).
static int8_t (*s_shape)[6];
static bool shape_buf(void) {
    if (!s_shape) s_shape = calloc(VMFD_SHAPE_MAX, 6);
    return s_shape != NULL;
}
static int s_shape_n, s_shape_ready_n;
static int32_t s_shape_rev, s_shape_ready_rev;
static uint8_t s_shape_next;
static uint32_t s_shape_gen;

static void apply_shape(const uint8_t *p, size_t len) {
    if (len < 8) return;
    int32_t rev = (int32_t)(p[1] | (p[2] << 8) | (p[3] << 16) | ((uint32_t)p[4] << 24));
    uint8_t chunk = p[5], chunks = p[6], count = p[7];
    if (len < 8u + count * 6u) return;
    if (chunk == 0 || rev != s_shape_rev) {
        s_shape_rev = rev;
        s_shape_n = 0;
        s_shape_next = 0;
    }
    if (chunk != s_shape_next) return;  // a chunk went missing: wait for the next whole set
    if (!shape_buf()) return;
    for (int i = 0; i < count && s_shape_n < VMFD_SHAPE_MAX; i++, s_shape_n++)
        memcpy(s_shape[s_shape_n], p + 8 + i * 6, 6);
    s_shape_next++;
    if (s_shape_next >= chunks) {
        s_shape_ready_n = s_shape_n;
        s_shape_ready_rev = rev;
        s_shape_gen++;
    }
}

// ---- Other model data (MODEL messages): the solid faces and the target's outline --------------
// kind:u8 ‖ rev:i32 ‖ chunk:u8 ‖ chunks:u8 ‖ count:u8 ‖ items[count][stride]
#define VMFD_FACES_MAX 360
#define VMFD_TSEGS_MAX 720
typedef struct {
    int8_t *buf;
    int stride, max;
    int n, ready_n;
    int32_t rev, ready_rev;
    uint8_t next;
    uint32_t gen;
} model_slot_t;
// Allocated when the first model arrives: the side panel never asks for these.
// Kinds 3 and 4: the moving part of each outline segment and each face (ships from the game's files).
static model_slot_t s_models[4] = {
    {NULL, 9, VMFD_FACES_MAX, 0, 0, 0, 0, 0, 0},
    {NULL, 6, VMFD_TSEGS_MAX, 0, 0, 0, 0, 0, 0},
    {NULL, 1, VMFD_SHAPE_MAX, 0, 0, 0, 0, 0, 0},
    {NULL, 1, VMFD_FACES_MAX, 0, 0, 0, 0, 0, 0},
};

static bool model_buf(model_slot_t *m) {
    if (!m->buf) m->buf = calloc((size_t)m->max, (size_t)m->stride);
    return m->buf != NULL;
}

static void apply_model(const uint8_t *p, size_t len) {
    if (len < 9 || p[1] < 1 || p[1] > 4) return;
    model_slot_t *m = &s_models[p[1] - 1];
    if (!model_buf(m)) return;
    int32_t rev = (int32_t)(p[2] | (p[3] << 8) | (p[4] << 16) | ((uint32_t)p[5] << 24));
    uint8_t chunk = p[6], chunks = p[7], count = p[8];
    if (len < 9u + (size_t)count * (size_t)m->stride) return;
    if (chunk == 0 || rev != m->rev) {
        m->rev = rev;
        m->n = 0;
        m->next = 0;
    }
    if (chunk != m->next) return;
    for (int i = 0; i < count && m->n < m->max; i++, m->n++)
        memcpy(m->buf + (size_t)m->n * m->stride, p + 9 + (size_t)i * m->stride, (size_t)m->stride);
    m->next++;
    if (m->next >= chunks) {
        m->ready_n = m->n;
        m->ready_rev = rev;
        m->gen++;
    }
}

// ---- Pictures of the body you're on (PLANET): from the player's PlanetFab maps ---------------------
// kind:u8 ‖ rev:i32 ‖ chunk:u16 ‖ chunks:u16 ‖ data; the data of all chunks: w:u16 h:u16
// lat0 lon0 dlat dlon:f32, then w×h RGB565 pixels. Kind 0 the globe, 1 the close-up.
#define VMFD_PLANET_MAXPX (256 * 160)
#define VMFD_PLACE_MAXPX (320 * 180)   // kind 2: the picture of where you are
#define VMFD_PTS_MAX (1000 * 3)        // kind 3: the known places on the body (lat, lon, kind rows)
#define VMFD_HOLO_MAX (40000 * 6)      // kind 4: the ship hologram's points (x, y, z, facing, light[, part] rows)
#define VMFD_BODY_MAX (24000 * 6)      // kind 5: the on-foot body's points (the same rows, part = body part)
#define VMFD_ART_MAXPX (200 * 200)     // kind 6: the radio's cover art; kind 7: an item's picture; kind 8: your theme's logo
#define VMFD_LOGOS_MAXPX (96 * 96 * 16)  // kind 15: the radio stations' logos, square, one under the other
#define VMFD_STATION_MAX (8000 * 15)   // kind 9: a station's lines, 15 values each, then its pads
#define VMFD_NAMES_MAX (16 * 1024)     // kind 11: the names of kind 3's places, in its order, a line each (w = 16-bit words)
#define VMFD_PLAN_MAX (62 * 1024)     // kind 12: a deck of the location map this panel asked for; kind 13: what's on it, in lines (vmfd_ui_plan.c)
// Kind 10: the ground this panel asked to see closer (vmfd_send_view), only for it: 200 x 200.
// The bridge cuts every picture into parts of this many bytes (the last one shorter).
#define VMFD_PLANET_CHUNK 480
#ifdef VMFD_LV_BUILTIN_MEM
#define VMFD_PLANET_PARTS 8      // the CYDs take no pictures: no room kept for them
#else
#define VMFD_PLANET_PARTS 1024
#endif
typedef struct {
    uint8_t *buf;     // header + pixels, as they arrive
    size_t cap, got;
    int32_t rev;
    uint16_t next;    // parts still to come
    uint16_t chunks;
    uint8_t have[VMFD_PLANET_PARTS / 8];   // which parts have come (a part lost on a noisy line is filled in by the next send)
    vmfd_planet_t ready;
    uint8_t *ready_buf;
    size_t ready_cap;  // the ready picture's buffer size (reused for the next one)
    int32_t refused;   // a picture with no room for it
} planet_slot_t;
static planet_slot_t s_planet[16];   // the globe, the close-up, the picture of where you are, the places, the hologram, the body
static uint16_t planet_rev_field(int kind) {
    return kind == 0 ? VF_PLANET_GLOBE_REV : kind == 1 ? VF_PLANET_CLOSE_REV : kind == 2 ? VF_PLACE_PIC_REV : kind == 3 ? VF_NAV_PTS_REV : kind == 4 ? VF_HOLO_REV : kind == 5 ? VF_BODY_REV : kind == 6 ? VF_RADIO_ART_REV : kind == 7 ? VF_ITEM_PIC_REV : kind == 9 ? VF_NAV_STATION_REV : kind == 11 ? VF_NAV_PTS_REV : VF_UTHEME_LOGO_REV;
}

static void apply_planet(const uint8_t *p, size_t len) {
#ifdef VMFD_LV_BUILTIN_MEM
    (void)p; (void)len;  // no room for pictures: the panel draws the bodies itself
#else
    if (len < 11 || p[1] > 15) return;
    planet_slot_t *s = &s_planet[p[1]];
    int32_t rev = (int32_t)(p[2] | (p[3] << 8) | (p[4] << 16) | ((uint32_t)p[5] << 24));
    uint16_t chunk = (uint16_t)(p[6] | (p[7] << 8)), chunks = (uint16_t)(p[8] | (p[9] << 8));
    const uint8_t *d = p + 10;
    size_t n = len - 10;
    int kind = p[1];
    size_t maxpx = kind == 2 ? VMFD_PLACE_MAXPX : kind == 3 ? VMFD_PTS_MAX : kind == 4 ? VMFD_HOLO_MAX : kind == 5 ? VMFD_BODY_MAX : kind == 9 ? VMFD_STATION_MAX : kind == 11 || kind == 13 || kind == 14 ? VMFD_NAMES_MAX : kind == 12 ? VMFD_PLAN_MAX : kind == 15 ? VMFD_LOGOS_MAXPX : kind >= 6 ? VMFD_ART_MAXPX : VMFD_PLANET_MAXPX;
    if (chunks == 0 || chunks > VMFD_PLANET_PARTS || chunk >= chunks || n > VMFD_PLANET_CHUNK) return;
    // Kind 8 (the boot logo) carries an opacity byte a pixel after its colours: RGB565A8.
    size_t bpp = kind == 8 ? 3 : 2;
    if (rev != s->rev || chunks != s->chunks || !s->buf) {
        // A new picture: room for all its parts, whichever comes first. The parts come in any
        // order and each goes in its place, so a resend only has to fill the gaps.
        size_t need = (size_t)chunks * VMFD_PLANET_CHUNK;
        if (need > 20 + maxpx * bpp + VMFD_PLANET_CHUNK) return;
        if (s->cap < need) {
            free(s->buf);
            s->buf = malloc(need);
            s->cap = s->buf ? need : 0;
        }
        if (!s->buf) { s->refused = rev; return; }   // no room: don't ask for it again
        s->rev = rev;
        s->chunks = chunks;
        s->next = chunks;
        s->got = 0;
        memset(s->have, 0, sizeof s->have);
    }
    size_t at = (size_t)chunk * VMFD_PLANET_CHUNK;
    if (at + n > s->cap || (chunk + 1 < chunks && n != VMFD_PLANET_CHUNK)) return;
    if (s->have[chunk >> 3] & (1u << (chunk & 7))) return;
    memcpy(s->buf + at, d, n);
    s->have[chunk >> 3] |= (uint8_t)(1u << (chunk & 7));
    if (chunk + 1 == chunks) s->got = at + n;   // the length: from the last part
    if (--s->next > 0) return;
    if (s->got < 20) { s->rev = 0; return; }
    {
        uint16_t w0 = (uint16_t)(s->buf[0] | (s->buf[1] << 8)), h0 = (uint16_t)(s->buf[2] | (s->buf[3] << 8));
        if (w0 == 0 || h0 == 0 || (size_t)w0 * h0 > maxpx) { s->rev = 0; return; }
    }
    // Whole: swap it in as the ready picture.
    uint8_t *b = s->buf;
    uint16_t w = (uint16_t)(b[0] | (b[1] << 8)), h = (uint16_t)(b[2] | (b[3] << 8));
    if (s->got < 20 + (size_t)w * h * bpp) { s->rev = 0; s->chunks = 0; return; }
    float f[4];
    memcpy(f, b + 4, sizeof f);
    uint8_t *old = s->ready_buf;
    size_t oldcap = old ? s->ready_cap : 0;
    s->ready_buf = b;
    s->ready_cap = s->cap;
    s->ready.w = w;
    s->ready.h = h;
    s->ready.lat0 = f[0];
    s->ready.lon0 = f[1];
    s->ready.dlat = f[2];
    s->ready.dlon = f[3];
    s->ready.px = (const uint16_t *)(b + 20);
    s->ready.rev = rev;
    s->ready.gen++;
    s->buf = old;
    s->cap = oldcap;
    s->got = 0;
    s->rev = 0;
    s->chunks = 0;
#endif
}

bool vmfd_planet(int kind, vmfd_planet_t *out) {
    if (kind < 0 || kind > 15 || !s_planet[kind].ready_buf) return false;
    // Only the picture the bridge says is current (another body's must never show).
    int32_t want;
    if (kind != 10 && kind < 12 && (!vmfd_get_i(planet_rev_field(kind), &want) || want != s_planet[kind].ready.rev)) return false;
    if (out) *out = s_planet[kind].ready;
    return true;
}

void vmfd_planet_forget(void) {
    for (int k = 0; k < 16; k++) {
        free(s_planet[k].ready_buf);
        s_planet[k].ready_buf = NULL;
        s_planet[k].ready.gen++;
    }
}

int vmfd_faces(const int8_t (**tris)[9], uint32_t *gen) {
    if (tris) *tris = (const int8_t (*)[9])s_models[0].buf;
    if (gen) *gen = s_models[0].gen;
    return s_models[0].buf ? s_models[0].ready_n : 0;
}

// ---- Moving parts (PARTS): rev:i32 ‖ n:u8 ‖ n × (q:i16×4 /32767, t:i16×3 /64 in model units) --------
// Where each moving part of the ship is now: the bridge follows the game's gear, VTOL and
// transformation and the panel moves those pieces of the outline, faces and points.
static float (*s_partm)[12];   // allocated with the first PARTS: most ships never send any
static int s_parts_n;
static int32_t s_parts_rev;
static uint32_t s_parts_gen;

static void apply_parts(const uint8_t *p, size_t len) {
    if (len < 6) return;
    int32_t rev = (int32_t)(p[1] | (p[2] << 8) | (p[3] << 16) | ((uint32_t)p[4] << 24));
    int n = p[5];
    if (n > VMFD_PARTS_MAX || len < 6u + (size_t)n * 14u) return;
    if (!s_partm) s_partm = calloc(VMFD_PARTS_MAX, sizeof *s_partm);
    if (!s_partm) return;
    // The bridge repeats it every 2 s in case one was lost: the same again changes nothing.
    static uint8_t s_last[6 + VMFD_PARTS_MAX * 14];
    static size_t s_last_len;
    size_t used = 6u + (size_t)n * 14u;
    if (used == s_last_len && rev == s_parts_rev && !memcmp(s_last, p, used)) return;
    memcpy(s_last, p, used);
    s_last_len = used;
    for (int i = 0; i < n; i++) {
        const uint8_t *q = p + 6 + i * 14;
        float v[7];
        for (int k = 0; k < 7; k++) v[k] = (float)(int16_t)(q[k * 2] | (q[k * 2 + 1] << 8));
        float x = v[0] / 32767.0f, y = v[1] / 32767.0f, z = v[2] / 32767.0f, w = v[3] / 32767.0f;
        float l = sqrtf(x * x + y * y + z * z + w * w);
        if (l < 1e-6f) { x = y = z = 0; w = 1; l = 1; }
        x /= l; y /= l; z /= l; w /= l;
        float *m = s_partm[i];
        m[0] = 1 - 2 * (y * y + z * z); m[1] = 2 * (x * y - z * w);     m[2] = 2 * (x * z + y * w);
        m[3] = 2 * (x * y + z * w);     m[4] = 1 - 2 * (x * x + z * z); m[5] = 2 * (y * z - x * w);
        m[6] = 2 * (x * z - y * w);     m[7] = 2 * (y * z + x * w);     m[8] = 1 - 2 * (x * x + y * y);
        m[9] = v[4] / 64.0f; m[10] = v[5] / 64.0f; m[11] = v[6] / 64.0f;
    }
    s_parts_n = n;
    s_parts_rev = rev;
    s_parts_gen++;
}

int vmfd_parts(const float (**m)[12], int32_t *rev) {
    if (m) *m = (const float (*)[12])s_partm;
    if (rev) *rev = s_parts_rev;
    return s_partm ? s_parts_n : 0;
}

uint32_t vmfd_parts_generation(void) { return s_parts_gen; }

void vmfd_parts_set(const float (*m)[12], int n, int32_t rev) {
    if (n > VMFD_PARTS_MAX) n = VMFD_PARTS_MAX;
    if (!s_partm) s_partm = calloc(VMFD_PARTS_MAX, sizeof *s_partm);
    if (!s_partm) return;
    if (n > 0) memcpy(s_partm, m, (size_t)n * sizeof s_partm[0]);
    s_parts_n = n;
    s_parts_rev = rev;
    s_parts_gen++;
}

// The part of each outline segment (kind 3) or face (kind 4), when they belong to this outline.
int vmfd_seg_parts(const uint8_t **parts, int32_t *rev) {
    if (parts) *parts = (const uint8_t *)s_models[2].buf;
    if (rev) *rev = s_models[2].ready_rev;
    return s_models[2].buf ? s_models[2].ready_n : 0;
}

int vmfd_face_parts(const uint8_t **parts, int32_t *rev) {
    if (parts) *parts = (const uint8_t *)s_models[3].buf;
    if (rev) *rev = s_models[3].ready_rev;
    return s_models[3].buf ? s_models[3].ready_n : 0;
}

void vmfd_part_maps_set(const uint8_t *segp, int nseg, const uint8_t *facep, int nface, int32_t rev) {
    if (segp && model_buf(&s_models[2])) {
        if (nseg > VMFD_SHAPE_MAX) nseg = VMFD_SHAPE_MAX;
        memcpy(s_models[2].buf, segp, (size_t)nseg);
        s_models[2].n = s_models[2].ready_n = nseg;
        s_models[2].ready_rev = rev;
    }
    if (facep && model_buf(&s_models[3])) {
        if (nface > VMFD_FACES_MAX) nface = VMFD_FACES_MAX;
        memcpy(s_models[3].buf, facep, (size_t)nface);
        s_models[3].n = s_models[3].ready_n = nface;
        s_models[3].ready_rev = rev;
    }
}

int vmfd_target_shape(const int8_t (**segs)[6], int32_t *rev) {
    if (segs) *segs = (const int8_t (*)[6])s_models[1].buf;
    if (rev) *rev = s_models[1].ready_rev;
    return s_models[1].buf ? s_models[1].ready_n : 0;
}

void vmfd_faces_set(const int8_t (*tris)[9], int n) {
    if (n > VMFD_FACES_MAX) n = VMFD_FACES_MAX;
    if (!model_buf(&s_models[0])) return;
    memcpy(s_models[0].buf, tris, (size_t)n * 9);
    s_models[0].n = s_models[0].ready_n = n;
    s_models[0].gen++;
}

void vmfd_target_shape_set(const int8_t (*segs)[6], int n, int32_t rev) {
    if (n > VMFD_TSEGS_MAX) n = VMFD_TSEGS_MAX;
    if (!model_buf(&s_models[1])) return;
    memcpy(s_models[1].buf, segs, (size_t)n * 6);
    s_models[1].n = s_models[1].ready_n = n;
    s_models[1].rev = s_models[1].ready_rev = rev;
    s_models[1].gen++;
}

// ---- Panel commands --------------------------------------------------------------------------

void vmfd_send_page_shown(const char *page) {
    uint8_t p[24];
    size_t n = strlen(page);
    if (n > 15) n = 15;
    p[0] = 0x0B;
    p[1] = 1;
    p[2] = (uint8_t)n;
    memcpy(p + 3, page, n);
    send_payload(p, 3 + n);
}

void vmfd_send_recorder(uint8_t op, uint8_t arg, float pos) {
    uint8_t p[8];
    uint32_t u;
    memcpy(&u, &pos, 4);
    p[0] = 0x0B; p[1] = 2; p[2] = op; p[3] = arg;
    p[4] = (uint8_t)u; p[5] = (uint8_t)(u >> 8); p[6] = (uint8_t)(u >> 16); p[7] = (uint8_t)(u >> 24);
    send_payload(p, 8);
}

void vmfd_send_wing_ping(const char *handle) {
    uint8_t p[72];
    size_t n = handle ? strlen(handle) : 0;
    if (n > 63) n = 63;
    p[0] = 0x0B; p[1] = 3; p[2] = (uint8_t)n;
    if (n) memcpy(p + 3, handle, n);
    send_payload(p, 3 + n);
}

// Read aloud: the text of the readout held on the panel, for the app's local voice.
void vmfd_send_speak(const char *text) {
    uint8_t p[208];
    size_t n = text ? strlen(text) : 0;
    if (n > 200) n = 200;
    p[0] = 0x0B; p[1] = 13; p[2] = (uint8_t)n;
    if (n) memcpy(p + 3, text, n);
    send_payload(p, 3 + n);
}

void vmfd_send_theme(uint8_t theme) {
    uint8_t p[3] = {0x0B, 12, theme};
    send_payload(p, 3);
}

// The panel makes a sound: the app can play the same one on the PC's speakers (Options, Cockpit
// sounds). `pack` is the sound pack in use; its top bit says the pack's own alarm is on.
void vmfd_send_sound(uint8_t snd, uint8_t pack) {
    uint8_t p[4] = {0x0B, 14, snd, pack};
    send_payload(p, 4);
}

void vmfd_send_place(uint8_t place) {
    uint8_t p[3] = {0x0B, 11, place};
    send_payload(p, 3);
}

// Crew mode: 1 mark a target by name ("" clears), 2 a quick call, 3 take a seat ("" leaves).
void vmfd_send_crew(uint8_t op, const char *text) {
    uint8_t p[72];
    size_t n = text ? strlen(text) : 0;
    if (n > 63) n = 63;
    p[0] = 0x0B; p[1] = 10; p[2] = op; p[3] = (uint8_t)n;
    if (n) memcpy(p + 4, text, n);
    send_payload(p, 4 + n);
}

// Navigation: op 1 locate, 2 pick picker row arg, 3 picker category arg, 4 picker page by arg,
// 5 clear the destination, 6 favourite it, 7 the picker opened, 8 next globe layer, 9 places on/off, 10 scroll the picker by arg rows.
void vmfd_send_nav(uint8_t op, int16_t arg) {
    uint8_t p[5] = {0x0B, 7, op, (uint8_t)arg, (uint8_t)((uint16_t)arg >> 8)};
    send_payload(p, 5);
}

// The globe zoomed in on this panel: the ground round (lat, lon), span_km across, please.
void vmfd_send_view(float lat, float lon, float span_km) {
    uint8_t p[14] = {0x0B, 15};
    float f[3] = {lat, lon, span_km};
    memcpy(p + 2, f, 12);
    send_payload(p, 14);
}

// A location map: its place in the bridge's list (-1: where you are), the deck, the way from spot a
// to spot b (-1: none), and the revision of the deck picture already here.
void vmfd_send_plan(int16_t map, int8_t deck, int16_t a, int16_t b, int32_t have) {
    uint32_t h = (uint32_t)have;
    uint8_t p[13] = {0x0B, 16, (uint8_t)map, (uint8_t)((uint16_t)map >> 8), (uint8_t)deck, (uint8_t)a, (uint8_t)((uint16_t)a >> 8), (uint8_t)b, (uint8_t)((uint16_t)b >> 8),
                     (uint8_t)h, (uint8_t)(h >> 8), (uint8_t)(h >> 16), (uint8_t)(h >> 24)};
    send_payload(p, 13);
}

// A list for this panel (vmfd_ui_lists.c): op 0 show it (or its part `arg`), 1 tick row `arg`.
void vmfd_send_list(uint8_t list, uint8_t op, int16_t arg) {
    uint8_t p[6] = {0x0B, 17, list, op, (uint8_t)arg, (uint8_t)((uint16_t)arg >> 8)};
    send_payload(p, 6);
}

// Timers: 1 the hangar's lights all turned red just now, 2 the arg'th turned green, 3 the arg'th went
// out, 4 forget them; 5 a new timer of arg minutes, 6 end the arg'th one (from 0).
void vmfd_send_timer(uint8_t op, int16_t arg) {
    uint8_t p[5] = {0x0B, 18, op, (uint8_t)arg, (uint8_t)((uint16_t)arg >> 8)};
    send_payload(p, 5);
}

void vmfd_send_rock(float mass, float res) {
    uint8_t p[10] = {0x0B, 19};
    float f[2] = {mass, res};
    memcpy(p + 2, f, 8);
    send_payload(p, 10);
}

void vmfd_send_refinery(uint8_t op) {
    uint8_t p[3] = {0x0B, 8, op};
    send_payload(p, 3);
}

void vmfd_send_mine(int32_t rs) {
    uint32_t u = (uint32_t)rs;
    uint8_t p[6] = {0x0B, 9, (uint8_t)u, (uint8_t)(u >> 8), (uint8_t)(u >> 16), (uint8_t)(u >> 24)};
    send_payload(p, 6);
}

void vmfd_send_trade_refresh(void) {
    uint8_t p[2] = {0x0B, 4};
    send_payload(p, 2);
}

// A model or picture arrives in chunks, and a set with a chunk missing is dropped (getting into a
// ship rebuilds the screen just as the ship's model arrives, and serial input can overflow then).
// The bridge sends a set only once, so when what we hold stays behind what the bridge says is
// current, ask it to send the models again.
void vmfd_send_log(const char *t);
void vmfd_models_check(void) {
    static uint32_t s_behind_since, s_asked;
    static int s_tries;        // asks for the set wanted now; three at most
    static int32_t s_tries_for;
    int32_t want;
    bool behind = vmfd_get_i(VF_SHAPE_REV, &want) && want != 0 && want != s_shape_ready_rev;
    if (s_kind == 1) {
        if (vmfd_get_i(VF_TGT_REV, &want) && want != 0 && want != s_models[1].ready_rev) behind = true;
#ifndef VMFD_LV_BUILTIN_MEM
        for (int k = 0; k < 12; k++)
            if (k != 10 && vmfd_get_i(planet_rev_field(k), &want) && want != 0 && want != s_planet[k].ready.rev &&
                want != s_planet[k].refused)
                behind = true;
#endif
    }
    uint32_t now = vmfd_millis();
    if (!behind || vmfd_link() != VMFD_LINK_LIVE) { s_behind_since = 0; return; }
    // Up to ten asks for the same revisions, further apart each time; a new ship, target, picture
    // or body starts the count again. (Three was too few: an ask while the bridge is still sending
    // is let go, and on a busy serial line the body hologram then never arrived.)
    int32_t a = 0, b = 0, key = 0;
    vmfd_get_i(VF_SHAPE_REV, &a); vmfd_get_i(VF_TGT_REV, &b);
    key = a * 31 + b * 17;
#ifndef VMFD_LV_BUILTIN_MEM
    for (int k = 0; k < 12; k++) { int32_t r = 0; vmfd_get_i(planet_rev_field(k), &r); key = key * 7 + r; }
#endif
    if (key != s_tries_for) { s_tries_for = key; s_tries = 0; }
    if (s_tries >= 10) return;
    if (!s_behind_since) { s_behind_since = now | 1; return; }
    // Give a set in flight time to finish; then ask, 8 s apart at first, up to 40 s.
    uint32_t gap = 8000u * (uint32_t)(s_tries < 5 ? 1 + s_tries : 5);
    if (now - s_behind_since < 3000 || (s_asked && now - s_asked < gap)) return;
    s_asked = now | 1;
    s_tries++;
    {
        // What's missing and how the line is doing, for the bridge's log.
        char t[200];
        int o = snprintf(t, sizeof t, "missing:");
        int32_t w = 0;
        if (vmfd_get_i(VF_SHAPE_REV, &w) && w && w != s_shape_ready_rev) o += snprintf(t + o, sizeof t - o, " outline %ld/%ld", (long)s_shape_ready_rev, (long)w);
        if (s_kind == 1 && vmfd_get_i(VF_TGT_REV, &w) && w && w != s_models[1].ready_rev) o += snprintf(t + o, sizeof t - o, " model1 %ld/%ld", (long)s_models[1].ready_rev, (long)w);
#ifndef VMFD_LV_BUILTIN_MEM
        for (int k = 0; k < 12 && s_kind == 1; k++)
            if (k != 10 && vmfd_get_i(planet_rev_field(k), &w) && w && w != s_planet[k].ready.rev && w != s_planet[k].refused)
                o += snprintf(t + o, sizeof t - o, " pic%d %ld/%ld", k, (long)s_planet[k].ready.rev, (long)w);
#endif
        snprintf(t + o, sizeof t - o, "; frames ok %lu, bad crc %lu, too long %lu",
                 (unsigned long)s_frames, (unsigned long)s_bad_crc, (unsigned long)s_too_long);
        vmfd_send_log(t);
    }
    uint8_t p[2] = {0x0B, 6};
    send_payload(p, 2);
}

int vmfd_shape(const int8_t (**segs)[6], int32_t *rev) {
    if (segs) *segs = (const int8_t (*)[6])s_shape;
    if (rev) *rev = s_shape_ready_rev;
    return s_shape ? s_shape_ready_n : 0;
}

uint32_t vmfd_shape_generation(void) { return s_shape_gen; }

// For the simulator and tests: install an outline directly.
void vmfd_shape_set(const int8_t (*segs)[6], int n, int32_t rev) {
    if (n > VMFD_SHAPE_MAX) n = VMFD_SHAPE_MAX;
    if (!shape_buf()) return;
    memcpy(s_shape, segs, (size_t)n * 6);
    s_shape_n = s_shape_ready_n = n;
    s_shape_rev = s_shape_ready_rev = rev;
    s_shape_gen++;
}

static void handle_payload_(const uint8_t *p, size_t len);
static uint32_t s_watch_until;   // memory checked after every step until then (see vmfd_heap_probe)
static void handle_payload(const uint8_t *p, size_t len) {
    handle_payload_(p, len);
    // Anything but plain telemetry (models, pictures, parts, commands): watch memory closely for
    // two minutes, and check right after this one.
    if (p[0] != 0x03) s_watch_until = vmfd_millis() + 120000;
    static char tag[24];
    snprintf(tag, sizeof tag, "after msg %02X/%u", p[0], len > 1 ? p[1] : 0);
    vmfd_heap_probe(tag);
}

// The CrowPanel 7" damages memory and we don't know where: while watching, check the heap after
// each step (a message applied, the screen drawn, a strip copied) and name the first step that
// leaves it damaged. A few milliseconds each, and only after a model or picture arrived.
void vmfd_heap_probe(const char *where) {
#if defined(ESP_PLATFORM) && defined(VMFD_HEAP_PROBE)   // off: a full heap walk at every step swamped PSRAM (torn screens, lost serial bytes)
    static bool told;
    static const char *last_ok = "start";
    if (told || (int32_t)(vmfd_millis() - s_watch_until) > 0) return;
    if (heap_caps_check_integrity_all(false)) { last_ok = where; return; }
    told = true;
    char b[220];
    int n = snprintf(b, sizeof b, "HEAP DAMAGED at %s (fine at %s, step %s) msgs:", where, last_ok,
                     g_vmfd_step ? (const char *)g_vmfd_step : "");
    for (int i = 0; i < 12 && n < (int)sizeof b - 8; i++) {
        uint8_t *e = s_last_in[(s_last_in_at + i) % 12];
        n += snprintf(b + n, sizeof b - n, " %02X/%u", e[0], e[1]);
    }
    vmfd_send_log(b);
#else
    (void)where;
#endif
}

static void handle_payload_(const uint8_t *p, size_t len) {
    s_last_in[s_last_in_at % 12][0] = p[0];
    s_last_in[s_last_in_at % 12][1] = len > 1 ? p[1] : 0;
    s_last_in_at++;
    s_last_rx_ms = vmfd_millis();
    switch (p[0]) {
        case 0x02:  // WELCOME
            if (!s_welcomed) {
                if (s_slots) memset(s_slots, 0, VMFD_FIELD_COUNT * sizeof *s_slots);
                s_generation++;
            }
            // A bridge (re)starting numbers its pictures afresh: a picture kept from before could
            // carry the number of a new one and show in its place (a cover from an earlier song).
            vmfd_planet_forget();
            for (size_t k = 0; k < sizeof s_planet / sizeof s_planet[0]; k++) { s_planet[k].rev = 0; s_planet[k].chunks = 0; }
            s_welcomed = true;
            {
                // Once per boot: ask the bridge to check GitHub unless it did lately.
                static bool asked;
                if (!asked) {
                    asked = true;
                    vmfd_send_update(4);
                }
                // Where this panel sits in a panel wall, for the app and the page picks.
                vmfd_send_place(vmfd_core_settings()->reserved[3]);
                vmfd_send_theme(vmfd_core_settings()->theme);
            }
            break;
        case 0x03:
            if (s_welcomed) apply_state(p, len);
            break;
        case 0x04:
            if (len >= 2) vmfd_ui_on_event(p[1]);
            break;
        case 0x06:
            if (len >= 3) vmfd_ui_on_action_result(p[1], p[2]);
            break;
        case 0x09:
            apply_shape(p, len);
            break;
        case 0x0A:  // PAGE: show this page [flags: 1 = the situation picked it] [reason]
            if (len >= 2 && (size_t)p[1] + 2 <= len) {
                char name[16], why[41] = "";
                size_t n = p[1] > 15 ? 15 : p[1];
                memcpy(name, p + 2, n);
                name[n] = 0;
                size_t at = 2 + (size_t)p[1];
                uint8_t flags = at < len ? p[at] : 0;
                if (at + 2 <= len && at + 2 + p[at + 1] <= len) {
                    size_t wn = p[at + 1] > 40 ? 40 : p[at + 1];
                    memcpy(why, p + at + 2, wn);
                    why[wn] = 0;
                }
                if (flags & 1) vmfd_ui_on_page_auto(name, why);
                else vmfd_ui_on_page(name);
            }
            break;
        case 0x0C:
            apply_model(p, len);
            break;
        case 0x0D:
            apply_planet(p, len);
            break;
        case 0x0E:  // SETTING from the app: key 1 = place in a panel wall, 2 = theme
            if (len >= 3) vmfd_ui_setting(p[1], p[2]);
            break;
        case 0x0F:  // PARTS: where the ship's moving parts are now
            apply_parts(p, len);
            break;
        case 0x10:  // AUDIO: the radio, [seq] then 16 kHz μ-law samples
            if (len > 2) vmfd_audio_stream(p + 2, len - 2);
            break;
        default: break;  // PING and unknown
    }
}

static void decode_frame(void) {
    uint8_t out[VMFD_MAX_FRAME + 16];
    size_t o = 0, i = 0;
    while (i < s_rx_len) {
        uint8_t code = s_rx[i++];
        if (code == 0) return;
        size_t end = i + code - 1;
        if (end > s_rx_len || o + (end - i) + 1 > sizeof out) return;
        memcpy(out + o, s_rx + i, end - i);
        o += end - i;
        i = end;
        if (code < 0xFF && i < s_rx_len) out[o++] = 0;
    }
    if (o < 3) return;
    uint16_t crc = (uint16_t)(out[o - 2] | (out[o - 1] << 8));
    if (vmfd_crc16(out, o - 2) != crc) { s_bad_crc++; return; }
    s_frames++;
    handle_payload(out, o - 2);
}

void vmfd_core_rx(const uint8_t *data, size_t len) {
    for (size_t k = 0; k < len; k++) {
        uint8_t b = data[k];
        if (b == 0) {
            if (s_rx_overflow) s_too_long++;
            else if (s_rx_len) decode_frame();
            s_rx_len = 0;
            s_rx_overflow = false;
        } else if (s_rx_len < sizeof s_rx) {
            s_rx[s_rx_len++] = b;
        } else {
            s_rx_overflow = true;
        }
    }
}

// A note to the bridge's log ("panel log: ...").
void vmfd_send_log(const char *t) {
    uint8_t p[2 + 200];
    size_t n = strlen(t);
    if (n > 200) n = 200;
    p[0] = 0x08;
    p[1] = (uint8_t)n;
    memcpy(p + 2, t, n);
    send_payload(p, 2 + n);
}

// Once a second: is the heap still whole? The first time it isn't, say what came in last and what
// was being drawn, so the bridge's log shows where memory got damaged (the 7" CrowPanel reboots
// with its serial driver overwritten).
static void heap_check(uint32_t now) {
#ifdef ESP_PLATFORM
    static uint32_t last;
    static bool told;
    if (told || now - last < 60000) return;   // once a minute: the walk reads all of PSRAM, which the screen is fed from
    last = now;
    if (heap_caps_check_integrity_all(false)) return;
    told = true;
    // Which memory: internal RAM or PSRAM (they're damaged by different things).
    bool in_ok = heap_caps_check_integrity(MALLOC_CAP_INTERNAL, false), ps_ok = heap_caps_check_integrity(MALLOC_CAP_SPIRAM, false);
    char b[200];
    int n = snprintf(b, sizeof b, "HEAP DAMAGED in %s%s (step %s, %lus up) after:", in_ok ? "" : "internal RAM ", ps_ok ? "" : "PSRAM",
                     g_vmfd_step ? (const char *)g_vmfd_step : "", (unsigned long)(now / 1000));
    for (int i = 0; i < 12 && n < (int)sizeof b - 8; i++) {
        uint8_t *e = s_last_in[(s_last_in_at + i) % 12];
        n += snprintf(b + n, sizeof b - n, " %02X/%u", e[0], e[1]);
    }
    vmfd_send_log(b);
    heap_caps_check_integrity_all(true);   // prints the damaged block to the serial port as well
#else
    (void)now;
#endif
}

void vmfd_proto_tick(void) {
    uint32_t now = vmfd_millis();
    heap_check(now);
    bool lost = (uint32_t)(now - s_last_rx_ms) > 3000;
    if (lost && s_welcomed) s_welcomed = false;  // the bridge restarted or the cable moved
    if (!s_welcomed && (uint32_t)(now - s_last_hello_ms) >= 1000) {
        s_last_hello_ms = now;
        send_hello();
    }
    if (s_welcomed && (uint32_t)(now - s_last_ping_ms) >= 1000) {
        s_last_ping_ms = now;
        uint8_t p = 0x07;
        send_payload(&p, 1);
    }
}

// ---- Entry points ---------------------------------------------------------------------------

void vmfd_core_init(vmfd_layout_t layout, int width, int height, const char *panel_name) {
    // The panel's role (Settings) can make any board a main panel, a side panel or a button box.
    vmfd_settings_t st;
    vmfd_layout_t eff = layout;
    if (vmfd_board_load_settings(&st) && st.version == 3) eff = vmfd_role_layout(st.reserved[4], layout);
    int count = 0;
    const uint16_t *subs = vmfd_ui_subscriptions(eff, &count);
    vmfd_proto_init(vmfd_layout_kind(eff), panel_name, subs, count);
    vmfd_ui_set_board_layout(layout);
    vmfd_ui_init(eff, width, height);
}

void vmfd_core_tick(void) {
    vmfd_proto_tick();
    vmfd_ui_tick();
}
