// StarScreen panel core: protocol, value store, themes and UI.
// Unofficial and independent; not endorsed by Cloud Imperium Games.
#pragma once

// This firmware's version; releases on GitHub are tagged v<this>.
#define VMFD_FW_VERSION "2.0.5"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "vmfd_fields.h"

#ifdef __cplusplus
extern "C" {
#endif

// ---- What each board provides ---------------------------------------------------------------
void vmfd_port_write(const uint8_t *data, size_t len);  // send bytes to the bridge
uint32_t vmfd_millis(void);

typedef struct {
    uint8_t version;
    uint8_t theme;        // 0 = AUTO (by ship maker), else theme index + 1
    uint8_t fallback;     // theme index used by AUTO when the maker is unknown
    uint8_t night_auto;   // switch to NIGHT while the canopy night vision is on
    uint8_t auto_page;    // follow the situation (the bridge's pages for it; without it, the seat's mode)
    uint8_t brightness;   // 10..100
    uint8_t volume;       // 0..100, 0 = silent
    uint8_t effects;      // 0 off, 1 on: power-up, page transitions, damage
    uint8_t aux_pin;      // what the board's spare pin drives: 0 nothing, 1 buzzer, 2 vibration motor
    uint8_t gauge;        // round gauge panels: which instrument is shown
    uint8_t reserved[6];  // [0] settings migrations done, [1] StarTrip layout: 0 elbow left, 1 reversed (elbow on the right), 2 centred,
                          // [2] quantum tunnel and arrival cards, [3] place in a panel wall (0 none, 1 left, 2 centre, 3 right, 4 overhead, 5 low),
                          // [4] role: 0 the board's own, 1 main panel (pages), 2 side panel (lamps and switches), 3 button box,
                          // [5] screen: 0 auto (upright boards turn sideways as a main panel), 1 landscape, 2 portrait
    // Per-maker override: indexed by the maker theme AUTO would pick; 0 = that maker's own theme,
    // else the index + 1 of the theme to use instead (normally one of the generic themes).
    uint8_t maker_theme[48];
} vmfd_settings_t;

bool vmfd_board_load_settings(vmfd_settings_t *s);   // false = use defaults
// Upright boards (the CYD 4.0) turn sideways when they're a main panel: whether this one is upright
// on its own, and whether it was turned at start (the turn needs a restart to change).
bool vmfd_board_native_portrait(void);
bool vmfd_board_turned(void);
void vmfd_board_restart(void);
// Whether the screen should be turned a quarter from how the board is built, for these settings:
// the Screen choice (auto, landscape, portrait) and, on auto, the role.
bool vmfd_wants_turn(const vmfd_settings_t *s, int board_layout, bool native_portrait, bool square);
// Memory check for hunting damage (a no-op unless the panel is watching).
void vmfd_heap_probe(const char *where);
void vmfd_board_save_settings(const vmfd_settings_t *s);
void vmfd_board_set_brightness(uint8_t pct);
bool vmfd_board_has_speaker(void);          // a speaker or buzzer the volume setting applies to
const char *vmfd_board_aux_pin_name(void);  // the spare pin for a buzzer or vibration motor, NULL = none
const char *vmfd_board_id(void);            // the board's id in release file names: waveshare7, crow35, cyd40
// Optional (weak defaults: false / nothing): a board that installs its own updates, such as the
// Android app, which downloads it and asks Android to install it.
bool vmfd_board_updates_itself(void);
void vmfd_board_update_self(void);
// How that's going: 0 nothing, 1 looking, 3 already the newest, 4 downloading (*pct), 5 installing,
// 6 failed or waiting for you (msg says what). Weak default: 0.
int vmfd_board_update_self_status(char *msg, size_t n, int *pct);
const char *vmfd_board_link_hint(void);     // what to do while there's no bridge (weak default: USB)
// Optional Wi-Fi updates straight from GitHub (weak defaults: not supported). The board joins the
// network only while it scans or updates.
bool vmfd_board_wifi_supported(void);
const char *vmfd_board_wifi_ssid(void);                      // "" = no network set up
void vmfd_board_wifi_save(const char *ssid, const char *pass);  // ssid "" forgets the network
void vmfd_board_wifi_scan(void);                             // starts a scan
int vmfd_board_wifi_scan_result(char (*names)[33], int max); // -1 still scanning, else how many (strongest first)
void vmfd_board_wifi_update(int op);                         // 1 check, 2 download and install
// 0 idle, 1 working, 2 up to date, 3 newer available, 4 downloading, 5 installed (restarting), 6 failed
int vmfd_board_wifi_status(char *msg, size_t n, int *pct, char *latest, size_t latest_n);

// ---- Layouts --------------------------------------------------------------------------------
typedef enum {
    VMFD_LAYOUT_MFD = 1,    // landscape multifunction display (800x480, 480x320)
    VMFD_LAYOUT_PANEL = 2,  // portrait side panel: caution lamps and switches (320x480, 240x320)
    VMFD_LAYOUT_GAUGE = 3,  // round instrument: one reading at a time, tap for the next (480x480)
    VMFD_LAYOUT_BUTTONS = 4,  // a grid of action buttons (any panel, by its role setting)
} vmfd_layout_t;

// ---- Core API -------------------------------------------------------------------------------
void vmfd_core_init(vmfd_layout_t layout, int width, int height, const char *panel_name);
void vmfd_core_rx(const uint8_t *data, size_t len);  // feed every byte from the bridge
void vmfd_core_tick(void);                           // call often (every 5-20 ms)
vmfd_settings_t *vmfd_core_settings(void);           // the settings in use (the board reads a few)

// ---- Value store ----------------------------------------------------------------------------
bool vmfd_get_f(uint16_t id, float *out);
bool vmfd_get_i(uint16_t id, int32_t *out);   // I32, U8 and BOOL fields
bool vmfd_get_l(uint16_t id, int64_t *out);
bool vmfd_get_b(uint16_t id, bool *out);
const char *vmfd_get_s(uint16_t id);          // NULL when absent
int vmfd_get_f4(uint16_t id, float out[4]);   // count, 0 when absent
float vmfd_f(uint16_t id, float fallback);
int32_t vmfd_i(uint16_t id, int32_t fallback);
bool vmfd_b(uint16_t id);                     // false when absent

// ---- Ship outline (from the bridge's SHAPE messages) -----------------------------------------
// 3D line segments x1,y1,z1,x2,y2,z2 in -127..127 (Y up, nose towards -Z). Returns the count
// (0: none yet).
int vmfd_shape(const int8_t (**segs)[6], int32_t *rev);
uint32_t vmfd_shape_generation(void);
void vmfd_shape_set(const int8_t (*segs)[6], int n, int32_t rev);

// Solid faces of the ship (triangles x1,y1,z1,x2,y2,z2,x3,y3,z3, same space as the outline) and the
// target's outline. `gen` changes whenever the faces do.
// A picture of the body the player is on, from their PlanetFab maps: kind 0 the globe (whole body),
// 1 the close-up around them. Equirectangular RGB565 over a lat/lon box; gen changes with each.
typedef struct {
    int w, h;
    float lat0, lon0, dlat, dlon;  // top edge, left edge, height and width of the box, in degrees
    const uint16_t *px;
    uint32_t gen;
    int32_t rev;
} vmfd_planet_t;
bool vmfd_planet(int kind, vmfd_planet_t *out);
void vmfd_planet_forget(void);
int vmfd_faces(const int8_t (**tris)[9], uint32_t *gen);
int vmfd_target_shape(const int8_t (**segs)[6], int32_t *rev);
void vmfd_faces_set(const int8_t (*tris)[9], int n);
void vmfd_target_shape_set(const int8_t (*segs)[6], int n, int32_t rev);
// Ships that change shape: each moving part as a 3×3 rotation and an offset (model units), and
// which part each segment/face belongs to (0 = the ship). Point parts are row 6 of the hologram.
#define VMFD_PARTS_MAX 64
int vmfd_parts(const float (**m)[12], int32_t *rev);
uint32_t vmfd_parts_generation(void);
void vmfd_parts_set(const float (*m)[12], int n, int32_t rev);
int vmfd_seg_parts(const uint8_t **parts, int32_t *rev);
int vmfd_face_parts(const uint8_t **parts, int32_t *rev);
void vmfd_part_maps_set(const uint8_t *segp, int nseg, const uint8_t *facep, int nface, int32_t rev);

// ---- Link -----------------------------------------------------------------------------------
typedef enum {
    VMFD_LINK_NO_BRIDGE = 255,
    VMFD_LINK_NO_GAME = 0,
    VMFD_LINK_CONNECTING = 1,
    VMFD_LINK_LIVE = 2,
    VMFD_LINK_STALE = 3,
    VMFD_LINK_REJECTED = 4,
} vmfd_link_t;
vmfd_link_t vmfd_link(void);

// Sends a game action the player touched. hold_ms 0 = tap.
void vmfd_send_action(const char *action, uint16_t hold_ms);

// Panel commands: the page shown now; flight recorder (op: 1 play flight arg, 2 pause, 3 resume,
// 4 back to live, 5 seek to pos s, 6 start/stop recording, 7 show debrief of flight arg); ping a
// wingmate ("" = everyone); fetch trade prices again.
void vmfd_send_page_shown(const char *page);
void vmfd_send_recorder(uint8_t op, uint8_t arg, float pos);
void vmfd_send_wing_ping(const char *handle);
void vmfd_send_crew(uint8_t op, const char *text);
void vmfd_send_speak(const char *text);   // read a readout aloud (the app's local voice)
void vmfd_send_theme(uint8_t theme);   // the theme setting (0 AUTO, else index + 1), for the app
void vmfd_send_place(uint8_t place);   // place in a panel wall: 0 none, 1 left, 2 centre, 3 right, 4 overhead, 5 low
void vmfd_ui_setting(uint8_t key, uint8_t value);   // a setting the app changed (bridge message 0x0E)   // crew mode: 1 mark a target, 2 a quick call, 3 take a seat
void vmfd_send_trade_refresh(void);
void vmfd_send_nav(uint8_t op, int16_t arg);   // navigation: see vmfd_proto.c
void vmfd_send_view(float lat, float lon, float span_km);   // the ground there, closer (picture kind 10)
void vmfd_send_plan(int16_t map, int8_t deck, int16_t a, int16_t b, int32_t have);   // a location map (picture kinds 12 and 13)
void vmfd_send_list(uint8_t list, uint8_t op, int16_t arg);   // the shopping list, your things, service records (picture kind 14)
void vmfd_send_refinery(uint8_t op);   // 1: take away the ready orders
void vmfd_send_mine(int32_t rs);       // what could a rock with this scan signature be
void vmfd_send_rock(float mass, float res);      // a rock's mass and resistance (%): does the laser break it (mine_calc)
void vmfd_send_timer(uint8_t op, int16_t arg);   // timers and the Executive Hangar's lights: see vmfd_proto.c
// Asks the bridge to send the ship, target and planet models again if one came in incomplete.
void vmfd_models_check(void);
// Updates: 1 check now, 2 update the bridge, 3 update this panel (the bridge flashes it over USB),
// 4 check unless checked lately.
void vmfd_send_update(uint8_t op);
// Shows the MAP page's VerseGuide QR code (the simulator uses it for screenshots).
void shipmap_open_verseguide(void);

// ---- Hooks the UI implements, called by the protocol ------------------------------------------
void vmfd_ui_on_event(uint8_t event);
void vmfd_ui_on_action_result(uint8_t req, uint8_t status);
void vmfd_ui_on_page(const char *name);   // the bridge asks for a page (by short name)
void vmfd_ui_on_page_auto(const char *name, const char *why);  // ...because of the situation

// ---- Sound (vmfd_audio.c) -------------------------------------------------------------------------
// The board pulls 16 kHz mono samples with vmfd_audio_render from its audio task (or polls
// vmfd_audio_tone for a buzzer). The UI queues sounds with vmfd_audio_play.
#define VMFD_AUDIO_RATE 16000
void vmfd_audio_render(int16_t *out, int n);
uint16_t vmfd_audio_tone(void);          // Hz of the loudest voice now, 0 = silent (buzzers)
bool vmfd_audio_haptic(void);            // true while a vibration pulse should run
bool vmfd_audio_busy(void);              // something is playing (boards gate their amplifier)

// ---- Testing hooks (simulator) ------------------------------------------------------------------
int vmfd_theme_count(void);
const char *vmfd_theme_name(int index);
const char *vmfd_theme_code(int index);
void vmfd_ui_force_theme(int index);   // -1 = back to settings
void vmfd_ui_set_trip_mirror(bool on); // StarTrip with the elbow on the right
void vmfd_ui_set_trip_layout(int layout); // StarTrip: 0 elbow left, 1 right, 2 centred
void vmfd_ui_show_page(int page);
int vmfd_ui_page_count(void);
const char *vmfd_ui_page_name(int page);
void vmfd_ui_map_view(int view);
void vmfd_ui_holo_view(float yaw, float pitch, float zoom);
void vmfd_ui_map_camera(float rot, float tilt, float zoom);   // star map camera (degrees, 0.15..1, 1 = fit)   // hologram camera (degrees, 1 = fit)   // star map: 0 system, 1 your planet and its moons
int vmfd_theme_check_all(char *report, size_t size);  // number of contrast failures
void vmfd_ui_set_dead(bool dead);
void vmfd_ui_set_effects(int on);
void vmfd_ui_fx_freeze(int which, float p);   // 1 power-up, 2 page change, 3 EMP, 4 power off, 5 damage

#ifdef __cplusplus
}
#endif
