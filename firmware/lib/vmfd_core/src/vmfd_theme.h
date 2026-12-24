// StarScreen themes. Each theme is colours plus a few shape choices; the UI builds every screen
// from them. vmfd_theme_check() enforces readable text (WCAG contrast) in every theme, light or dark.
#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    VT_FRAME_PLAIN = 0,   // thin border
    VT_FRAME_ROUNDED,     // rounded panels
    VT_FRAME_CHAMFER,     // angular: clipped corner lines
    VT_FRAME_BRACKET,     // corner brackets, no full border
    VT_FRAME_ELBOW,       // elbow bars and pill buttons (TNG-inspired)
    VT_FRAME_BEZEL,       // thick instrument bezels
    VT_FRAME_STRIPE,      // hazard stripes on headers
    VT_FRAME_ORNATE,      // double frame
    VT_FRAME_GLASS,       // no boxes: content on the glass, sections marked by a banded header
} vmfd_frame_t;

// Typeface families (each converted from an OFL font; see fonts/).
typedef enum {
    VT_FONT_MONTSERRAT = 0,   // LVGL's built-in sans
    VT_FONT_BARLOW_CI,        // Barlow Condensed SemiBold Italic: condensed oblique (Origin)
    VT_FONT_SQ,               // from Saira Semi Condensed SemiBold: squared technical sans (Aegis, Anvil)
    VT_FONT_BARLOW_C,         // Barlow Condensed SemiBold: condensed upright (Argo)
    VT_FONT_WIDE,             // from Michroma: wide extended (Banu)
    VT_FONT_MONO,             // from Share Tech Mono: CRT monospace (Drake)
    VT_FONT_ORB,              // from Orbitron: rounded square techno (Greycat)
    VT_FONT_EXO,              // Exo 2 SemiBold: rounded geometric (Kruger)
    VT_FONT_EXOI,             // Exo 2 Bold Italic: forward-leaning (MISC)
    VT_FONT_CP,               // from Chakra Petch: squared techy (Consolidated Outland)
    VT_FONT_ANT,              // Antonio SemiBold: tall condensed, LCARS-like (StarTrip)
    VT_FONT_TIT,              // Titillium Web SemiBold Italic: light techy italic (Aopoa)
    VT_FONT_AW,               // from Audiowide: wide rounded techno (Esperia)
    VT_FONT_SOFIA,            // Sofia Sans Condensed SemiBold Italic: narrow italic (Crusader)
    VT_FONT_KODE,             // Kode Mono SemiBold: blocky terminal monospace (Grey's Market)
} vmfd_font_family_t;

// Screen chrome: where pages, lamps and buttons live.
typedef enum {
    VT_CHROME_RAIL = 0,   // page rail left, action rail right, lamp strip at the bottom
    VT_CHROME_ORIGIN,     // slanted lamp tabs on top, chevron page footer, capsule toggle column
    VT_CHROME_STD,        // the game's common MFD: boxed lamp tabs, < TITLE > footer, toggle column (Aegis, Anvil)
} vmfd_chrome_t;

// Shape of buttons, chips and lamps.
typedef enum {
    VT_SHAPE_RECT = 0,
    VT_SHAPE_SLANT,       // parallelogram leaning right
    VT_SHAPE_CAPSULE,     // elongated hexagon with pointed ends
    VT_SHAPE_TAB_L,       // lamp tab leaning back, with a foot line (left group of Origin tabs)
    VT_SHAPE_TAB_R,       // lamp tab leaning forward, with a foot line (right group)
    VT_SHAPE_PILL,        // fully rounded
} vmfd_shape_t;

typedef enum {
    VT_GAUGE_ARC = 0,
    VT_GAUGE_NEEDLE,
    VT_GAUGE_BAR,
} vmfd_gauge_style_t;

enum {
    VT_FLAG_UPPER = 1 << 0,     // labels in capitals
    VT_FLAG_OUTLINE = 1 << 1,   // wireframe: outlines instead of fills
    VT_FLAG_MONO = 1 << 2,      // monospace bitmap font for labels
    VT_FLAG_BIG = 1 << 3,       // larger text (accessibility)
    VT_FLAG_SCAN = 1 << 4,      // CRT scanlines
    VT_FLAG_SHAPES = 1 << 5,    // caution/warning lamps carry shape marks, not only colour
    VT_FLAG_LIGHT = 1 << 6,     // light theme
    VT_FLAG_SEGMENTS = 1 << 7,  // bars drawn as stacks of segments
};

typedef struct {
    const char *code;   // short id, e.g. "DRAK"
    const char *name;   // display name
    const char *makers; // maker codes that pick this theme on AUTO, space separated
    uint32_t bg, panel, panel2, line;
    uint32_t text, dim, accent, on_accent, accent2;
    uint32_t ok, caution, on_caution, warning, on_warning;
    uint32_t lamp_off, lamp_off_text;
    uint8_t frame, gauge, radius, border;
    uint16_t flags;
    uint8_t font, chrome, shape;
    uint32_t bg2;        // optional: background gradient colour toward the top (0 = flat)
    uint8_t variant;     // chrome details: VT_VAR_*
} vmfd_theme_t;

// Variants of VT_CHROME_STD.
enum { VT_VAR_NONE = 0, VT_VAR_AEGIS, VT_VAR_ANVIL, VT_VAR_ARGO, VT_VAR_BANU, VT_VAR_CNOU, VT_VAR_DRAKE, VT_VAR_GATAC, VT_VAR_GREYCAT, VT_VAR_KRUGER, VT_VAR_MISC, VT_VAR_MIRAI, VT_VAR_RSI, VT_VAR_RSIZ, VT_VAR_TUMBRIL, VT_VAR_VANDUUL, VT_VAR_GREYS, VT_VAR_CRUS, VT_VAR_ESPR, VT_VAR_AOPOA };

extern const vmfd_theme_t VMFD_THEMES[];
extern const int VMFD_THEME_COUNT;
// Some makers dress certain lines differently: a theme for a ship class prefix, or -1.
int vmfd_theme_for_class(const char *cls);

// Index of the theme for a maker code, or -1.
int vmfd_theme_for_maker(const char *code);
int vmfd_theme_by_code(const char *code);

// Your own theme (the app's Theme designer): always the last entry; vmfd_theme_at gives it once
// the app has sent one, and the stand-in entry before that.
const vmfd_theme_t *vmfd_theme_at(int i);
int vmfd_user_theme_index(void);
bool vmfd_user_theme_ready(void);
// 0: set; -1: malformed; -2: some text wouldn't be readable (kept as it was).
void vmfd_user_theme_clear(void);
int vmfd_user_theme_set(const char *name, const char *c1, const char *c2, const char *style);

double vmfd_contrast(uint32_t a, uint32_t b);
// Appends one line per failure to report; returns the number of failures.
int vmfd_theme_check(const vmfd_theme_t *t, char *report, size_t size);

#ifdef __cplusplus
}
#endif
