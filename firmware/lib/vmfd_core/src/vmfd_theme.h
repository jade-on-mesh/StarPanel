// VerseMFD themes. Each theme is colours plus a few shape choices; the UI builds every screen
// from them. vmfd_theme_check() enforces readable text (WCAG contrast) in every theme, light or dark.
#pragma once
#include <stddef.h>
#include <stdint.h>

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
} vmfd_frame_t;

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
};

typedef struct {
    const char *code;   // short id, e.g. "DRAK"
    const char *name;   // display name
    const char *makers; // maker codes that pick this theme on AUTO, space separated
    uint32_t bg, panel, panel2, line;
    uint32_t text, dim, accent, on_accent, accent2;
    uint32_t ok, caution, on_caution, warning, on_warning;
    uint32_t lamp_off, lamp_off_text;
    uint8_t frame, gauge, radius, border, flags;
} vmfd_theme_t;

extern const vmfd_theme_t VMFD_THEMES[];
extern const int VMFD_THEME_COUNT;

// Index of the theme for a maker code, or -1.
int vmfd_theme_for_maker(const char *code);
int vmfd_theme_by_code(const char *code);

double vmfd_contrast(uint32_t a, uint32_t b);
// Appends one line per failure to report; returns the number of failures.
int vmfd_theme_check(const vmfd_theme_t *t, char *report, size_t size);

#ifdef __cplusplus
}
#endif
