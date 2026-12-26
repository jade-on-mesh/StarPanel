// Shared UI internals: theme state, fonts, widget helpers.
#pragma once
#include "lvgl.h"
#include "vmfd_internal.h"
#include "vmfd_theme.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    const lv_font_t *small;   // captions, units
    const lv_font_t *label;   // widget titles
    const lv_font_t *body;    // buttons, text
    const lv_font_t *value;   // readouts
    const lv_font_t *big;     // primary numbers
    const lv_font_t *huge;    // hero numbers
} vmfd_fonts_t;

extern const vmfd_theme_t *T;   // current theme
// Accessibility, set from the app (sent again each time the panel connects).
#define A11Y_SHAPES 1   // caution and warning lamps carry marks, not only colour
#define A11Y_BIG    2   // text one size up
#define A11Y_SPEAK  4   // hold a readout to hear it
#define A11Y_SCAN   8   // single-switch scanning
extern uint8_t g_a11y;
extern uint16_t g_scan_ms;
void ui_scan_set(bool on);
extern vmfd_fonts_t F;
extern vmfd_layout_t g_layout;
extern int g_w, g_h;
extern bool g_compact;
void ui_hatch_cb(lv_event_t *e);
void ui_fit_label(lv_obj_t *l);
void ui_fit_all(lv_obj_t *root);
void ui_fit_row(lv_obj_t *row);
int vmfd_ui_auto_theme(void);   // diagonal stripes over an object (standard chrome)          // small screen (480x320, 320x480)
extern vmfd_settings_t g_settings;

static inline lv_color_t C(uint32_t rgb) { return lv_color_hex(rgb); }
#define UI_PAD (g_compact ? 4 : 6)

// Severity for colouring values.
enum { SEV_NONE = -1, SEV_OK = 0, SEV_CAUTION = 1, SEV_WARNING = 2, SEV_GOOD = 3 };
uint32_t ui_sev_color(int sev);

// Text helpers.
const char *ui_up(const char *s);                 // upper-cases if the theme wants it (static buffer ring)
lv_obj_t *ui_label(lv_obj_t *parent, const lv_font_t *font, uint32_t color, const char *text);
void ui_set_text(lv_obj_t *label, const char *text);   // only redraws on change
void ui_set_color(lv_obj_t *obj, uint32_t color);
void ui_fmt_thousands(char *out, size_t n, long long v);
void ui_fmt_distance(char *out, size_t n, double metres);
void ui_fmt_duration(char *out, size_t n, float seconds);
void ui_fmt_speed(char *out, size_t n, float mps, const char **unit);

// Containers.
lv_obj_t *ui_box(lv_obj_t *parent);                              // bare, transparent, no scroll
lv_obj_t *ui_row(lv_obj_t *parent, int gap);
lv_obj_t *ui_col(lv_obj_t *parent, int gap);
lv_obj_t *ui_panel(lv_obj_t *parent, const char *title);         // themed panel; returns its content column
void ui_frame_decorate(lv_obj_t *panel);

// Widgets. Each returns its container; setters take that container.
lv_obj_t *ui_gauge(lv_obj_t *parent, int style, const char *title, const char *unit, float min, float max, int size);
void ui_gauge_set(lv_obj_t *g, float value, const char *text, int sev);
void ui_gauge_unit(lv_obj_t *g, const char *unit);
lv_obj_t *ui_barrow(lv_obj_t *parent, const char *title);          // label, value text and bar
void ui_barrow_set(lv_obj_t *b, float ratio, const char *text, int sev);
void ui_flash(lv_obj_t *o, bool on);
lv_obj_t *ui_vbar(lv_obj_t *parent, const char *title, int w, int h, int min, int max);  // centred-zero vertical bar
void ui_vbar_set(lv_obj_t *b, float value, const char *text);
lv_obj_t *ui_readout(lv_obj_t *parent, const char *title, const lv_font_t *font);
void ui_readout_set(lv_obj_t *r, const char *text, int sev);
lv_obj_t *ui_chip(lv_obj_t *parent, const char *text);
void ui_chip_set(lv_obj_t *chip, const char *text, int sev);       // SEV_NONE = unlit
void ui_chip_crimestat(lv_obj_t *chip, int32_t cs);                 // hidden at 0; 1 pale yellow .. 5 bright red
lv_obj_t *ui_lamp(lv_obj_t *parent, const char *text, uint16_t field, int w, int h);
void ui_lamp_update(lv_obj_t *lamp);

// Buttons that send a game action. state() returns -1 unknown, 0 off, 1 on, 2 moving.
typedef int (*ui_state_fn)(void);
enum { BTN_TAP = 0, BTN_HOLD = 1, BTN_CONFIRM = 2 };
lv_obj_t *ui_action_btn(lv_obj_t *parent, const char *text, const char *action, ui_state_fn state, int kind);
void ui_action_btn_update(lv_obj_t *btn);
lv_obj_t *ui_nav_btn(lv_obj_t *parent, const char *text, lv_event_cb_t cb, void *user, bool selected);
lv_obj_t *ui_tile(lv_obj_t *parent, const char *title, const char *action, uint16_t tri_field, int w, int h);
void ui_tile_update(lv_obj_t *tile);

// Origin-style details.
void ui_segments(lv_obj_t *bar, int step);          // cut a bar into segments
lv_obj_t *ui_radio(lv_obj_t *parent, int size);     // group selector circle
void ui_radio_set(lv_obj_t *r, bool on);
lv_obj_t *ui_holo(lv_obj_t *parent, int w, int h, bool shields);  // ship outline with shield arcs
void ui_holo_update(lv_obj_t *o);
lv_obj_t *ui_holo_target(lv_obj_t *parent, int w, int h);  // the target, turned to its aspect
bool ui_qfx_active(void);           // quantum spooling, travelling or just jumped
lv_obj_t *ui_warp(lv_obj_t *parent, int size);   // the QT page's warp: rings and streaks behind its gauges
void ui_warp_update(lv_obj_t *o);
void ui_holo_buttons_beside(lv_obj_t *holo);
int ui_board_layout(void);
bool ui_portrait(void);
bool ui_trip_centred(void);         // StarTrip's centre layout (bar across, buttons in a band)
bool ui_actions_column(void);       // the page's buttons stand in a column at the side
void ui_portrait_fix(lv_obj_t *root);
void ui_fmt_au(char *out, size_t n, double m);
bool ui_dist_au(void);
void ui_holo_buttons_under(lv_obj_t *holo, lv_obj_t *anchor);
lv_obj_t *ui_planet(lv_obj_t *parent, int size, int mode);   // the body you're on: 0 globe, 1 close-up first
void ui_planet_update(lv_obj_t *o);
bool ui_planet_has_map(void);
void ui_planet_zoom(lv_obj_t *o, int dir);
lv_obj_t *ui_station(lv_obj_t *parent);      // the station you're at or heading for, in lines, with its pads
void ui_station_update(lv_obj_t *o);
bool ui_station_has(void);
void ui_station_zoom(lv_obj_t *o, int dir);
lv_obj_t *ui_plan(lv_obj_t *parent);         // a location map: its floor plan, what's on it, the way there
void ui_plan_update(lv_obj_t *o);
void ui_plan_zoom(lv_obj_t *o, int dir);
void ui_plan_reset(void);                    // the page is going away
const char *ui_plan_title(void);
int ui_plan_decks(int *at, char *height, size_t n);   // how many, the one shown and its height
void ui_plan_deck(int step);
void ui_plan_places_cb(lv_event_t *e);       // the list of maps
void ui_plan_find_cb(lv_event_t *e);         // what's on this one, and which card opens which door
void ui_plan_me_cb(lv_event_t *e);           // locate, and show where you are on it
void ui_plan_show(int a, int b);             // for the simulator: these two chosen
void shipmap_show_plan(void);
bool shipmap_plan_on(void);                  // the star map's page shows a location map
void ui_content_taller(void);                // this page has no buttons: it takes their strip too
lv_obj_t *ui_sheet_open(const char *title);  // a pop-up over the page; returns its body
void ui_sheet_close(void);
enum { LIST_SHOPPING = 1, LIST_LOOT = 2, LIST_RECORD = 3, LIST_LASERS = 4, LIST_ROUTE = 5 };
void ui_list_open_at(int list, int arg);       // ...asked for with that arg (LIST_ROUTE: the map)
void ui_plan_route_cb(lv_event_t *e);          // plan a route on the location map
void ui_plan_show_route(void);
void ui_rock_show(int mass, int res);
void timers_build(lv_obj_t *content, lv_obj_t *rail);   // timers and the Executive Hangar (vmfd_ui_timers.c)
void timers_update(void);
void ui_list_open(int list);                 // one of the bridge's lists, over the page
void loot_build(lv_obj_t *content);         // your things, on their own page
void loot_update(void);
void ui_list_cb(lv_event_t *e);              // the same from a button (user data: which)
void ui_body_colors(const char *body, uint32_t out[3]);   // dark, mid, light of a body's look
void ui_view_buttons(lv_obj_t *o, lv_event_cb_t cb);   // +, - and reset; cb gets 1, -1 or 0
lv_obj_t *ui_view_btn(lv_obj_t *parent, const char *sym, lv_event_cb_t cb, int v);  // one more button in their style
lv_obj_t *ui_hudbar(lv_obj_t *parent, int w, int h); // green-blue-magenta HUD bar, range 0..1000
void ui_tick_label(lv_obj_t *label);                // thin accent tick at the left of a list item
lv_obj_t *ui_zonebar(lv_obj_t *parent, int w, int h, int green_end, int magenta_start);  // zones in 0..1000
void ui_zonebar_set(lv_obj_t *z, int value);         // 0..1000, -1 hides the marker

// Shapes (vmfd_shape.c): draw an object as a parallelogram, capsule or cut-corner outline.
#define UI_SHAPE_SCREEN 10
void ui_shape(lv_obj_t *o, int shape);

// Feedback.
void ui_toast(const char *text, int sev);
void ui_rebuild(void);
void ui_rebuild_soon(void);         // rebuilt on the next pass (not from inside a draw or an update)
bool ui_mine_present(void);         // your own page (2.0): one is made in the app
const char *ui_mine_title(void);
void ui_mine_build(lv_obj_t *content, lv_obj_t *rail);
void ui_mine_update(void);
void land_build(lv_obj_t *content);   // the approach and landing card (2.0)
void land_tick(int page);
int32_t ui_lamp_state(uint16_t field);
void ui_show_page_later(int page);
// The hologram's flight into the quantum tunnel: true while a hologram on screen is still going.
bool ui_holo_leaving(void);
void ui_nav_services(void);      // NAV with the destination list open on places with services
void ui_emergency_cb(lv_event_t *e);   // eject and self-destruct, under their covers
void ui_save_settings(void);

// Common state functions.
int st_gear(void);
int st_lights(void);
int st_doors(void);
int st_locks(void);
int st_scm(void);
int st_decoupled(void);
int st_vtol(void);
int st_xform(void);
void ui_action_btn_only_if_fitted(lv_obj_t *b);
bool ui_ground_vehicle(void);
const char *ui_page_title(int page);
bool ui_driving(void);   // the Drive page is the one built (set at each rebuild)
int st_pwr_all(void);
int st_pwr_shields(void);
int st_pwr_engines(void);
int st_pwr_weapons(void);
int st_qt(void);
int st_gimbal(void);
int st_stagger(void);
int st_lag(void);
int st_fade(void);
int st_prec(void);
int st_nv(void);
int st_coupled(void);
int st_esp(void);
int st_gsafe(void);

// MFD pages (vmfd_ui_pages.c).
enum { PG_FLT, PG_SHIP, PG_CMBT, PG_SYS, PG_QT, PG_WPN, PG_IFCS, PG_OPS, PG_SELF, PG_NAV, PG_MAP, PG_MSN, PG_RES, PG_TRADE, PG_WING, PG_LOG, PG_PERF, PG_RADIO, PG_COMMS, PG_MINE, PG_SET, PG_LOOT, PG_TIMERS, PG_COUNT };
extern const char *const PAGE_NAMES[PG_COUNT];
extern const char *const PAGE_TITLES[PG_COUNT];
void pages_build(int page, lv_obj_t *content, lv_obj_t *rail);
void pages_update(int page);
void settings_build(lv_obj_t *content);

// SHIP and MAP pages (vmfd_ui_shipmap.c).
void shipmap_build_ship(lv_obj_t *content, lv_obj_t *rail);
void shipmap_update_ship(void);
void shipmap_reset_ship(void);
void shipmap_build_map(lv_obj_t *content, lv_obj_t *rail);
void shipmap_update_map(void);
void shipmap_reset(void);
void ui_weapon_short(char *out, size_t n, const char *name);  // "CF-337 Panther Repeater" -> "Panther"
#define VT_GAME_STYLE (T->chrome == VT_CHROME_ORIGIN || T->chrome == VT_CHROME_STD)

// Combat, mission, trade, wing and flight recorder pages (vmfd_ui_more.c).
void more_build(int page, lv_obj_t *content, lv_obj_t *rail);
void more_update(int page);
// The radio's waveform clock (vmfd_ui_fx.c): its level (0-1) `ago` bars before the one playing now.
bool fx_radio_level(float ago, float *out);
bool fx_radio_bands(float ago, float out[3]);   // low, mid, high (0..1), when the bridge sends them
void ui_updates_tick(void);  // a toast once per boot when a newer release is out
void more_tick(void);   // keeps histories (threat timeline) whatever page is shown

// Effects and sounds (vmfd_ui_fx.c).
void fx_build(lv_obj_t *content);
void fx_tick(void);
void fx_boot(void);
void fx_page_changed(lv_obj_t *content);
int fx_sound_profile(void);
int ui_current_page(void);
void ui_click_sound(lv_obj_t *obj);   // a click from the maker's sound profile when pressed

// Side panel (vmfd_ui_panel.c).
void panel_build(lv_obj_t *scr);
void buttons_build(lv_obj_t *scr);
void buttons_tick(void);
void ui_role_menu_cb(lv_event_t *e);
void panel_update(void);
const uint16_t *panel_subscriptions(int *count);

// Round instrument (vmfd_ui_gauge.c).
const lv_font_t *ui_font_px(int px);
void gauge_build(lv_obj_t *scr);
void gauge_update(void);
const uint16_t *gauge_subscriptions(int *count);

#ifdef __cplusplus
}
#endif
