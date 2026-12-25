// StarScreen Panel in VR: the panel as a SteamVR overlay, beside your stick, low in front, or on a
// wrist. Written for StarScreen. Nothing from the OpenVR SDK is built in: SteamVR's own client
// library is loaded from where SteamVR says it is installed (its openvrpaths.vrpath file), and
// called through its C function tables, so StarScreen works with whatever SteamVR is installed.
//
// The panel's picture goes up with SetOverlayRaw (no graphics device needed); the VR laser pointer
// comes back as mouse events, which become touches on the panel.

#include <windows.h>
#include <shlobj.h>
#include <stdio.h>
#include <string.h>
#include <stdint.h>
#include <stdbool.h>
#include <math.h>
#include <ctype.h>
#include <stdlib.h>
#include "vr.h"

// ---- What StarScreen uses of SteamVR's interfaces (positions in its function tables) ---------
#define OVR_INTERFACE "FnTable:IVROverlay_029"
#define SYS_INTERFACE "FnTable:IVRSystem_026"
enum {
    OV_CREATE = 1, OV_DESTROY = 3, OV_SET_FLAG = 11, OV_WIDTH = 22, OV_CURVATURE = 24, OV_ABSOLUTE = 33,
    OV_DEVICE_RELATIVE = 35, OV_SHOW = 43, OV_HIDE = 44, OV_POLL = 49, OV_INPUT_METHOD = 51,
    OV_MOUSE_SCALE = 53, OV_RAW = 63,
};
enum { SYS_CONTROLLER_FOR_ROLE = 18 };
enum { OVR_APP_OVERLAY = 2, OVR_ORIGIN_SEATED = 0, OVR_INPUT_MOUSE = 1, OVR_ROLE_LEFT = 1, OVR_ROLE_RIGHT = 2, OVR_NO_DEVICE = 0xFFFFFFFF };
enum { EV_MOUSE_MOVE = 300, EV_MOUSE_DOWN = 301, EV_MOUSE_UP = 302, EV_QUIT = 700 };

typedef struct { float m[3][4]; } mat34;
typedef struct { float x, y; } vec2;
#pragma pack(push, 4)
typedef struct {
    uint32_t type, device;
    float age;
    union { struct { float x, y; uint32_t button, cursor; } mouse; uint8_t raw[48]; } data;
} vr_event;
#pragma pack(pop)

typedef int (*fn_create)(const char *, const char *, uint64_t *);
typedef int (*fn_destroy)(uint64_t);
typedef int (*fn_flag)(uint64_t, int, bool);
typedef int (*fn_float)(uint64_t, float);
typedef int (*fn_absolute)(uint64_t, int, mat34 *);
typedef int (*fn_relative)(uint64_t, uint32_t, mat34 *);
typedef int (*fn_handle)(uint64_t);
typedef bool (*fn_poll)(uint64_t, vr_event *, uint32_t);
typedef int (*fn_input)(uint64_t, int);
typedef int (*fn_scale)(uint64_t, vec2 *);
typedef int (*fn_raw)(uint64_t, void *, uint32_t, uint32_t, uint32_t);
typedef uint32_t (*fn_role)(int);

// SteamVR's client core: a C++ object, so its methods take the object first.
typedef struct core core_t;
typedef struct {
    int (*init)(core_t *, int app_type, const char *startup);
    void (*cleanup)(core_t *);
    int (*valid)(core_t *, const char *version);
    void *(*generic)(core_t *, const char *version, int *err);
} core_vtbl;
struct core { core_vtbl *vt; };
typedef void *(*fn_factory)(const char *name, int *ret);

static core_t *s_core;
static void **s_ov, **s_sys;
static uint64_t s_handle;
static int s_place = VR_OFF;
static float s_width = 0.30f;
static float s_pos[3], s_rot[3];
static bool s_pos_set, s_rot_set;
static uint32_t s_device = OVR_NO_DEVICE;
static DWORD s_last_try, s_last_frame;
static uint8_t *s_rgba;
static int s_w, s_h;
static char s_status[160] = "";

const char *vr_status(void) { return s_status; }

int vr_place_by_name(const char *n) {
    if (!strcmp(n, "left")) return VR_LEFT;
    if (!strcmp(n, "right")) return VR_RIGHT;
    if (!strcmp(n, "low")) return VR_LOW;
    if (!strcmp(n, "wrist-left")) return VR_WRIST_LEFT;
    if (!strcmp(n, "wrist-right")) return VR_WRIST_RIGHT;
    return VR_OFF;
}

void vr_set_width(float m) { if (m >= 0.08f && m <= 2.0f) s_width = m; }
void vr_set_pos(float x, float y, float z) { s_pos[0] = x; s_pos[1] = y; s_pos[2] = z; s_pos_set = true; }
void vr_set_rot(float pitch, float yaw, float roll) { s_rot[0] = pitch; s_rot[1] = yaw; s_rot[2] = roll; s_rot_set = true; }

// Where SteamVR is: the first "runtime" folder in %LOCALAPPDATA%\openvr\openvrpaths.vrpath.
static bool runtime_dir(char *out, size_t n) {
    char base[MAX_PATH], path[MAX_PATH + 64];
    if (SHGetFolderPathA(NULL, CSIDL_LOCAL_APPDATA, NULL, 0, base) != S_OK) return false;
    snprintf(path, sizeof path, "%s\\openvr\\openvrpaths.vrpath", base);
    FILE *f = fopen(path, "rb");
    if (!f) return false;
    static char buf[16384];
    size_t len = fread(buf, 1, sizeof buf - 1, f);
    fclose(f);
    buf[len] = 0;
    char *r = strstr(buf, "\"runtime\"");
    if (!r) return false;
    r = strchr(r, '[');
    if (!r) return false;
    r = strchr(r, '"');
    if (!r) return false;
    r++;
    size_t k = 0;
    while (*r && *r != '"' && k < n - 1) {
        if (*r == '\\' && r[1]) r++;   // JSON escapes ("\\" in paths)
        out[k++] = *r++;
    }
    out[k] = 0;
    return k > 0;
}

// The overlay's place: in front of your seat (seated origin, metres; x right, y up, -z ahead), or
// on a controller.
static void place_matrix(mat34 *t, float x, float y, float z, float pitch_deg, float yaw_deg, float roll_deg) {
    float p = pitch_deg * 3.14159265f / 180, yw = yaw_deg * 3.14159265f / 180, r = roll_deg * 3.14159265f / 180;
    float cp = cosf(p), sp = sinf(p), cy = cosf(yw), sy = sinf(yw), cr = cosf(r), sr = sinf(r);
    // R = Ry(yaw) * Rx(pitch) * Rz(roll)
    float m[3][3] = {
        {cy * cr + sy * sp * sr, -cy * sr + sy * sp * cr, sy * cp},
        {cp * sr, cp * cr, -sp},
        {-sy * cr + cy * sp * sr, sy * sr + cy * sp * cr, cy * cp},
    };
    for (int i = 0; i < 3; i++) {
        for (int j = 0; j < 3; j++) t->m[i][j] = m[i][j];
    }
    t->m[0][3] = x;
    t->m[1][3] = y;
    t->m[2][3] = z;
}

static void apply_place(void) {
    mat34 t;
    float x, y, z, pitch, yaw, roll = 0;
    bool wrist = s_place == VR_WRIST_LEFT || s_place == VR_WRIST_RIGHT;
    switch (s_place) {
        case VR_LEFT: x = -0.42f; y = -0.22f; z = -0.50f; pitch = -25; yaw = 35; break;
        case VR_RIGHT: x = 0.42f; y = -0.22f; z = -0.50f; pitch = -25; yaw = -35; break;
        case VR_LOW: x = 0.0f; y = -0.38f; z = -0.48f; pitch = -45; yaw = 0; break;
        // On the forearm just behind the controller, facing up toward your eyes.
        case VR_WRIST_LEFT: x = 0.0f; y = 0.03f; z = 0.14f; pitch = -80; yaw = 0; roll = 90; break;
        case VR_WRIST_RIGHT: x = 0.0f; y = 0.03f; z = 0.14f; pitch = -80; yaw = 0; roll = -90; break;
        default: return;
    }
    if (s_pos_set) { x = s_pos[0]; y = s_pos[1]; z = s_pos[2]; }
    if (s_rot_set) { pitch = s_rot[0]; yaw = s_rot[1]; roll = s_rot[2]; }
    place_matrix(&t, x, y, z, pitch, yaw, roll);
    if (wrist) {
        if (s_device == OVR_NO_DEVICE) return;
        ((fn_relative)s_ov[OV_DEVICE_RELATIVE])(s_handle, s_device, &t);
    } else {
        ((fn_absolute)s_ov[OV_ABSOLUTE])(s_handle, OVR_ORIGIN_SEATED, &t);
    }
}

static bool vr_connect(const char *key, const char *name) {
    char dir[MAX_PATH], dll[MAX_PATH + 64];
    if (!runtime_dir(dir, sizeof dir)) {
        snprintf(s_status, sizeof s_status, "SteamVR isn't installed (no openvrpaths.vrpath)");
        return false;
    }
    snprintf(dll, sizeof dll, "%s\\bin\\win64\\vrclient_x64.dll", dir);
    HMODULE m = LoadLibraryExA(dll, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!m) {
        snprintf(s_status, sizeof s_status, "SteamVR's client library didn't load (%s)", dll);
        return false;
    }
    fn_factory factory = (fn_factory)(void *)GetProcAddress(m, "VRClientCoreFactory");
    int ret = 0;
    s_core = factory ? (core_t *)factory("IVRClientCore_003", &ret) : NULL;
    if (!s_core) {
        snprintf(s_status, sizeof s_status, "this SteamVR is too old or too new for StarScreen (client core)");
        return false;
    }
    int err = s_core->vt->init(s_core, OVR_APP_OVERLAY, NULL);
    if (err != 0) {
        snprintf(s_status, sizeof s_status, "SteamVR isn't running (error %d): start it, then reopen", err);
        s_core = NULL;
        return false;
    }
    s_ov = (void **)s_core->vt->generic(s_core, OVR_INTERFACE, &err);
    s_sys = (void **)s_core->vt->generic(s_core, SYS_INTERFACE, &err);
    if (!s_ov) {
        snprintf(s_status, sizeof s_status, "this SteamVR doesn't offer %s", OVR_INTERFACE);
        s_core->vt->cleanup(s_core);
        s_core = NULL;
        return false;
    }
    if (((fn_create)s_ov[OV_CREATE])(key, name, &s_handle) != 0) {
        snprintf(s_status, sizeof s_status, "SteamVR refused the overlay (is \"%s\" already open?)", name);
        s_core->vt->cleanup(s_core);
        s_core = NULL;
        return false;
    }
    ((fn_float)s_ov[OV_WIDTH])(s_handle, s_width);
    if (s_place == VR_LEFT || s_place == VR_RIGHT) ((fn_float)s_ov[OV_CURVATURE])(s_handle, 0.08f);
    ((fn_input)s_ov[OV_INPUT_METHOD])(s_handle, OVR_INPUT_MOUSE);
    vec2 sc = {(float)s_w, (float)s_h};
    ((fn_scale)s_ov[OV_MOUSE_SCALE])(s_handle, &sc);
    apply_place();
    ((fn_handle)s_ov[OV_SHOW])(s_handle);
    snprintf(s_status, sizeof s_status, "in VR");
    return true;
}

bool vr_start(int place, int w, int h, const char *name) {
    s_place = place;
    s_w = w;
    s_h = h;
    s_rgba = (uint8_t *)malloc((size_t)w * h * 4);
    if (!s_rgba) return false;
    char key[96];
    snprintf(key, sizeof key, "starscreen.panel.");
    size_t k = strlen(key);
    for (const char *c = name; *c && k < sizeof key - 1; c++) key[k++] = (char)(isalnum((unsigned char)*c) ? tolower((unsigned char)*c) : '-');
    key[k] = 0;
    s_last_try = GetTickCount();
    return vr_connect(key, name);
}

bool vr_active(void) { return s_core && s_ov; }

// The panel's picture (32-bit BGRX, top row first), at most about 30 times a second.
void vr_frame(const uint32_t *bgrx, bool changed) {
    if (!vr_active()) return;
    DWORD now = GetTickCount();
    // A wrist overlay waits for its controller to turn on, and follows it if it changes.
    if ((s_place == VR_WRIST_LEFT || s_place == VR_WRIST_RIGHT) && s_sys && now - s_last_try > 2000) {
        s_last_try = now;
        uint32_t d = ((fn_role)s_sys[SYS_CONTROLLER_FOR_ROLE])(s_place == VR_WRIST_LEFT ? OVR_ROLE_LEFT : OVR_ROLE_RIGHT);
        if (d != s_device) {
            s_device = d;
            if (d != OVR_NO_DEVICE) apply_place();
        }
    }
    if (!changed || now - s_last_frame < 33) return;
    s_last_frame = now;
    size_t n = (size_t)s_w * s_h;
    for (size_t i = 0; i < n; i++) {
        uint32_t p = bgrx[i];
        s_rgba[i * 4 + 0] = (uint8_t)(p >> 16);
        s_rgba[i * 4 + 1] = (uint8_t)(p >> 8);
        s_rgba[i * 4 + 2] = (uint8_t)p;
        s_rgba[i * 4 + 3] = 255;
    }
    ((fn_raw)s_ov[OV_RAW])(s_handle, s_rgba, (uint32_t)s_w, (uint32_t)s_h, 4);
}

// The laser pointer: a touch where it points, pressed while the trigger is held. False when
// SteamVR is closing (the panel closes too).
bool vr_poll(int *x, int *y, bool *down, bool *moved) {
    *moved = false;
    if (!vr_active()) return true;
    vr_event e;
    while (((fn_poll)s_ov[OV_POLL])(s_handle, &e, sizeof e)) {
        switch (e.type) {
            case EV_MOUSE_MOVE:
            case EV_MOUSE_DOWN:
            case EV_MOUSE_UP:
                *x = (int)e.data.mouse.x;
                *y = s_h - 1 - (int)e.data.mouse.y;   // SteamVR counts from the bottom
                if (e.type == EV_MOUSE_DOWN) *down = true;
                if (e.type == EV_MOUSE_UP) *down = false;
                *moved = true;
                break;
            case EV_QUIT:
                vr_stop();
                return false;
        }
    }
    return true;
}

void vr_stop(void) {
    if (!s_core) return;
    if (s_ov && s_handle) ((fn_destroy)s_ov[OV_DESTROY])(s_handle);
    s_core->vt->cleanup(s_core);
    s_core = NULL;
    s_ov = NULL;
}
