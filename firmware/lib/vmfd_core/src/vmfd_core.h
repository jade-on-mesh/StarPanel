// VerseMFD panel core: protocol, value store, themes and UI.
// Unofficial and independent; not endorsed by Cloud Imperium Games.
#pragma once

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
    uint8_t auto_page;    // follow the seat's operator mode
    uint8_t brightness;   // 10..100
    uint8_t reserved[10];
    // Per-maker override: indexed by the maker theme AUTO would pick; 0 = that maker's own theme,
    // else the index + 1 of the theme to use instead (normally one of the generic themes).
    uint8_t maker_theme[48];
} vmfd_settings_t;

bool vmfd_board_load_settings(vmfd_settings_t *s);   // false = use defaults
void vmfd_board_save_settings(const vmfd_settings_t *s);
void vmfd_board_set_brightness(uint8_t pct);

// ---- Layouts --------------------------------------------------------------------------------
typedef enum {
    VMFD_LAYOUT_MFD = 1,    // landscape multifunction display (800x480, 480x320)
    VMFD_LAYOUT_PANEL = 2,  // portrait side panel: caution lamps and switches (320x480)
} vmfd_layout_t;

// ---- Core API -------------------------------------------------------------------------------
void vmfd_core_init(vmfd_layout_t layout, int width, int height, const char *panel_name);
void vmfd_core_rx(const uint8_t *data, size_t len);  // feed every byte from the bridge
void vmfd_core_tick(void);                           // call often (every 5-20 ms)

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

// ---- Hooks the UI implements, called by the protocol ------------------------------------------
void vmfd_ui_on_event(uint8_t event);
void vmfd_ui_on_action_result(uint8_t req, uint8_t status);

// ---- Testing hooks (simulator) ------------------------------------------------------------------
int vmfd_theme_count(void);
const char *vmfd_theme_name(int index);
const char *vmfd_theme_code(int index);
void vmfd_ui_force_theme(int index);   // -1 = back to settings
void vmfd_ui_show_page(int page);
int vmfd_ui_page_count(void);
const char *vmfd_ui_page_name(int page);
void vmfd_ui_map_view(int view);
void vmfd_ui_holo_view(float yaw, float pitch, float zoom);
void vmfd_ui_map_camera(float rot, float tilt, float zoom);   // star map camera (degrees, 0.15..1, 1 = fit)   // hologram camera (degrees, 1 = fit)   // star map: 0 system, 1 your planet and its moons
int vmfd_theme_check_all(char *report, size_t size);  // number of contrast failures
void vmfd_ui_set_dead(bool dead);

#ifdef __cplusplus
}
#endif
