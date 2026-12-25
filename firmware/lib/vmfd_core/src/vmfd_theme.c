// StarScreen theme table. Manufacturer themes are original designs inspired by each maker's general
// feel; they use no game artwork, logos or fonts.
#include "vmfd_theme.h"

#include <math.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

#define T(...) {__VA_ARGS__}

const vmfd_theme_t VMFD_THEMES[] = {
    // ---- manufacturer themes ----------------------------------------------------------------
    { .code = "DRAK", .name = "Drake", .makers = "DRAK",
      .bg = 0x14110B, .panel = 0x2B2817, .panel2 = 0x3A3520, .line = 0x7A6238,
      .text = 0xF6CD92, .dim = 0xC9A270, .accent = 0xF2A65E, .on_accent = 0x1C1004, .accent2 = 0xF8E0B4,
      .ok = 0xF8E0B4, .caution = 0xF2B23A, .on_caution = 0x1C1404, .warning = 0xFF7468, .on_warning = 0x1E0606,
      .lamp_off = 0x1E1A10, .lamp_off_text = 0xE8C894,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_BAR, .radius = 0, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SCAN,
      .font = VT_FONT_MONO, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x232014, .variant = VT_VAR_DRAKE },

    // Origin: dark blue glass, ice-blue linework, condensed oblique type, slanted tabs, chevron
    // paging and a capsule toggle column. Matched to in-game reference screenshots (325a cockpit).
    { .code = "ORIG", .name = "Origin", .makers = "ORIG",
      .bg = 0x030B13, .panel = 0x071A2B, .panel2 = 0x0D2A44, .line = 0x2B5F8A,
      .text = 0xEFE9DA, .dim = 0x9CC6E8, .accent = 0xA9D4F5, .on_accent = 0x1B2B40, .accent2 = 0x6FB6E8,
      .ok = 0xA9D4F5, .caution = 0xD2E04A, .on_caution = 0x2A3008, .warning = 0xFF5A82, .on_warning = 0x1A0008,
      .lamp_off = 0x0A1A2A, .lamp_off_text = 0xA8D8FF,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 10, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SEGMENTS,
      .font = VT_FONT_BARLOW_CI, .chrome = VT_CHROME_ORIGIN, .shape = VT_SHAPE_SLANT, .bg2 = 0x0A2238 },

    { .code = "AEGS", .name = "Aegis", .makers = "AEGS",
      .bg = 0x04121A, .panel = 0x0A2229, .panel2 = 0x123740, .line = 0x2D6872,
      .text = 0xEAF4F3, .dim = 0x94BEC3, .accent = 0x9BE7EA, .on_accent = 0x062026, .accent2 = 0x5CC0C9,
      .ok = 0x76E08A, .caution = 0xE8D24B, .on_caution = 0x1C1804, .warning = 0xFF5468, .on_warning = 0x1E0508,
      .lamp_off = 0x0A2229, .lamp_off_text = 0xB5D6D9,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 3, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SEGMENTS,
      .font = VT_FONT_SQ, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x0E2E36, .variant = VT_VAR_AEGIS },

    { .code = "ANVL", .name = "Anvil", .makers = "ANVL",
      .bg = 0x061411, .panel = 0x0B231E, .panel2 = 0x123630, .line = 0x2E6E5E,
      .text = 0xD9FBEA, .dim = 0x8CC9AE, .accent = 0x8FF5C3, .on_accent = 0x05231A, .accent2 = 0x5FD8A6,
      .ok = 0x8FF5C3, .caution = 0xF0D25A, .on_caution = 0x1F1805, .warning = 0xFF5A4E, .on_warning = 0x1F0503,
      .lamp_off = 0x0B231E, .lamp_off_text = 0xBFEBD6,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 0, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SEGMENTS | VT_FLAG_SCAN,
      .font = VT_FONT_SQ, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x0D2A24, .variant = VT_VAR_ANVIL },

    // RSI: white type on slate glass in a brushed silver bezel, orange for what wants attention,
    // matched to the Skylark.
    { .code = "RSI", .name = "RSI", .makers = "RSI",
      .bg = 0x101316, .panel = 0x23282D, .panel2 = 0x30363C, .line = 0x59626B,
      .text = 0xF2F4F6, .dim = 0xAEB6BE, .accent = 0xE8ECEF, .on_accent = 0x14171A, .accent2 = 0xF29A3A,
      .ok = 0xE8ECEF, .caution = 0xF29A3A, .on_caution = 0x1C0E02, .warning = 0xFF4E4E, .on_warning = 0x1E0404,
      .lamp_off = 0x23282D, .lamp_off_text = 0xD4DAE0,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 3, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_ORB, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x1B1F23, .variant = VT_VAR_RSI },

    // RSI's newer line: white italic type on slate glass in a blue-steel housing, lavender
    // lamps and title band, matched to the Zeus. Picked for Zeus-class ships.
    { .code = "RSIZ", .name = "RSI (Zeus)", .makers = "",
      .bg = 0x0E1218, .panel = 0x1E252E, .panel2 = 0x2A3340, .line = 0x4A5A72,
      .text = 0xF0F2FA, .dim = 0xAEB8CC, .accent = 0xB8B4F2, .on_accent = 0x14122E, .accent2 = 0xF2B04A,
      .ok = 0xE8ECF6, .caution = 0xF2E0A0, .on_caution = 0x221C08, .warning = 0xFF5A5A, .on_warning = 0x1E0404,
      .lamp_off = 0x1E252E, .lamp_off_text = 0xD8DEEA,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 3, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_EXOI, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x171D25, .variant = VT_VAR_RSIZ },

    // MISC: cream-gold italic type on olive glass, teal for what is on, matched to the Starlight.
    { .code = "MISC", .name = "MISC", .makers = "MISC",
      .bg = 0x12110B, .panel = 0x26231A, .panel2 = 0x3A3424, .line = 0x6A5A38,
      .text = 0xF2DCA0, .dim = 0xC2AC7C, .accent = 0xD9B866, .on_accent = 0x1C1606, .accent2 = 0x46D1AE,
      .ok = 0x46D1AE, .caution = 0xF2C23A, .on_caution = 0x1C1404, .warning = 0xFF5A48, .on_warning = 0x1E0604,
      .lamp_off = 0x26231A, .lamp_off_text = 0xD8C490,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_BAR, .radius = 3, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_EXOI, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x34301E, .variant = VT_VAR_MISC },

    // Crusader: narrow white italics on charcoal glass in a dark bezel with a thin blue inner line,
    // blue-ringed lamp keys standing in two pillars beside the screen, the console toggles as
    // small tags with cyan bars, and pill switches. Matched to in-game reference screenshots
    // (Intrepid cockpit).
    { .code = "CRUS", .name = "Crusader", .makers = "CRUS",
      .bg = 0x141619, .panel = 0x1E2125, .panel2 = 0x2C2F34, .line = 0x4A5260,
      .text = 0xE6EAF2, .dim = 0xA0A8B6, .accent = 0x5A96FF, .on_accent = 0x0A1428, .accent2 = 0x46D8F0,
      .ok = 0x46D8F0, .caution = 0xF2C84A, .on_caution = 0x1E1804, .warning = 0xFF5A5A, .on_warning = 0x200606,
      .lamp_off = 0x1A1C20, .lamp_off_text = 0xC8CCD4,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_BAR, .radius = 4, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_SOFIA, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x1E2125, .variant = VT_VAR_CRUS },

    { .code = "ARGO", .name = "Argo", .makers = "ARGO",
      .bg = 0x161618, .panel = 0x212124, .panel2 = 0x2B2B2F, .line = 0x7A4428,
      .text = 0xF2EAE0, .dim = 0xB8AB9C, .accent = 0xFF7A3D, .on_accent = 0x1A0C04, .accent2 = 0xE8743E,
      .ok = 0xF2C230, .caution = 0xF2C230, .on_caution = 0x1C1505, .warning = 0xFF4E3E, .on_warning = 0x1A0503,
      .lamp_off = 0x212124, .lamp_off_text = 0xCDBDAB,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 4, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SEGMENTS,
      .font = VT_FONT_BARLOW_C, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0, .variant = VT_VAR_ARGO },

    { .code = "CNOU", .name = "Consolidated Outland", .makers = "CNOU",
      .bg = 0x0D1316, .panel = 0x172024, .panel2 = 0x343E43, .line = 0x3A474D,
      .text = 0xEEF4F3, .dim = 0x9FB1B3, .accent = 0x6FE8D8, .on_accent = 0x04201C, .accent2 = 0xA8F2E6,
      .ok = 0xE8E24E, .caution = 0xE8C24E, .on_caution = 0x1A1604, .warning = 0xFF5A4E, .on_warning = 0x1E0404,
      .lamp_off = 0x172024, .lamp_off_text = 0xC7D3D3,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 4, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_CP, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x1B2A2E, .variant = VT_VAR_CNOU },

    { .code = "BANU", .name = "Banu", .makers = "BANU",
      .bg = 0x130505, .panel = 0x200A09, .panel2 = 0x2C110F, .line = 0x7E2C22,
      .text = 0xF7E6DA, .dim = 0xCC9E8E, .accent = 0xFF6A4A, .on_accent = 0x1E0604, .accent2 = 0xFF8A5C,
      .ok = 0xF2D33A, .caution = 0xF2B23A, .on_caution = 0x1E1404, .warning = 0xFF3B3B, .on_warning = 0x1E0404,
      .lamp_off = 0x200A09, .lamp_off_text = 0xDDB3A3,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 2, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SEGMENTS,
      .font = VT_FONT_WIDE, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x2A0A08, .variant = VT_VAR_BANU },

    // Aopoa: pale italics on slate-blue holo glass edged by a glowing cyan line and a scatter of
    // cyan triangles, blue-ringed lamp keys, translucent tags with lime bars, a blue title band
    // between lime-outlined boxes, lime for whatever is chosen. Matched to in-game reference
    // screenshots (San'tok.yai cockpit).
    { .code = "XIAN", .name = "Aopoa", .makers = "XNAA",
      .bg = 0x0E1620, .panel = 0x1E2C3E, .panel2 = 0x2A3C54, .line = 0x4A6A90,
      .text = 0xEAF2FA, .dim = 0xA8BCD0, .accent = 0x5AB0FF, .on_accent = 0x0A1830, .accent2 = 0xB8E84A,
      .ok = 0xB8E84A, .caution = 0xF2D23A, .on_caution = 0x221C04, .warning = 0xFF5A5A, .on_warning = 0x200606,
      .lamp_off = 0x18222E, .lamp_off_text = 0xE0E8F0,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 3, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_TIT, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x16202C, .variant = VT_VAR_AOPOA },

    // Gatac: holographic glass in glowing violet neon frames, matched to the Syulen.
    { .code = "GAMA", .name = "Gatac", .makers = "GAMA",
      .bg = 0x0B0912, .panel = 0x171230, .panel2 = 0x2A2052, .line = 0x4A3A84,
      .text = 0xEFE8FF, .dim = 0xB7AADD, .accent = 0xA984FF, .on_accent = 0x12062A, .accent2 = 0x62E6F2,
      .ok = 0x62E6F2, .caution = 0xF2E04A, .on_caution = 0x1A1604, .warning = 0xFF5C7C, .on_warning = 0x1E040A,
      .lamp_off = 0x171230, .lamp_off_text = 0xD8CCF6,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 4, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_MONTSERRAT, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x1C1236, .variant = VT_VAR_GATAC },

    // Greycat Industrial: cream and orange on black glass in a chunky grey housing, matched to
    // the UTV.
    { .code = "GRIN", .name = "Greycat", .makers = "GRIN",
      .bg = 0x050505, .panel = 0x0F0F0D, .panel2 = 0x1C1B16, .line = 0x4A4430,
      .text = 0xF0E4B4, .dim = 0xB8AC82, .accent = 0xF29A3A, .on_accent = 0x1C0E02, .accent2 = 0xE8D78E,
      .ok = 0xE8D78E, .caution = 0xF2C23A, .on_caution = 0x1C1404, .warning = 0xFF4E4E, .on_warning = 0x1E0404,
      .lamp_off = 0x1A1A17, .lamp_off_text = 0xA89E78,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_BAR, .radius = 2, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_ORB, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0, .variant = VT_VAR_GREYCAT },

    // Kruger Intergalactic: mint on black in rounded screens, round lamps, matched to the L-22.
    // Grey's Market: green phosphor on a scanlined black-green CRT in a rusty housing, a lit
    // green footer bar with dark capitals and blocky monospace type. Matched to in-game
    // reference screenshots (Basher cockpit). Ships are GLSN_*, parts GREY_*.
    { .code = "GREY", .name = "Grey's Market", .makers = "GLSN GREY",
      .bg = 0x080C07, .panel = 0x101A0E, .panel2 = 0x1A2A16, .line = 0x4E8A40,
      .text = 0x9CF28A, .dim = 0x74C064, .accent = 0x8CF07A, .on_accent = 0x0A1606, .accent2 = 0xB6FFA0,
      .ok = 0x8CF07A, .caution = 0xF2E85A, .on_caution = 0x1A1804, .warning = 0xFF5A4A, .on_warning = 0x1E0604,
      .lamp_off = 0x111611, .lamp_off_text = 0xD8DCD0,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_BAR, .radius = 0, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SCAN,
      .font = VT_FONT_KODE, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x0E160C, .variant = VT_VAR_GREYS },

    { .code = "KRIG", .name = "Kruger", .makers = "KRIG",
      .bg = 0x040807, .panel = 0x0C1412, .panel2 = 0x16231F, .line = 0x2E4A40,
      .text = 0xDDF7E6, .dim = 0x9CC4AE, .accent = 0x5FE0A0, .on_accent = 0x02140A, .accent2 = 0xBDF2D2,
      .ok = 0x5FE0A0, .caution = 0xF2DE6A, .on_caution = 0x1A1604, .warning = 0xFF5A5A, .on_warning = 0x1E0404,
      .lamp_off = 0x0C1412, .lamp_off_text = 0xD6E8DC,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 10, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_EXO, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0, .variant = VT_VAR_KRUGER },

    // Vanduul (and Esperia's Vanduul replicas): smoky glass panes with no bezel, violet neon
    // slanted keys and white italic type, red for warnings, matched to the Scythe.
    { .code = "VNCL", .name = "Vanduul", .makers = "VNCL",
      .bg = 0x0C0E16, .panel = 0x1E2232, .panel2 = 0x2A3048, .line = 0x4A4E7A,
      .text = 0xF0EEFF, .dim = 0xB4B4D4, .accent = 0xA88EFF, .on_accent = 0x120A30, .accent2 = 0xFF5A66,
      .ok = 0xA88EFF, .caution = 0xF2C820, .on_caution = 0x1C1604, .warning = 0xFF5A66, .on_warning = 0x1E0406,
      .lamp_off = 0x1E2232, .lamp_off_text = 0xC0C0D8,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 3, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_EXOI, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x141826, .variant = VT_VAR_VANDUUL },

    // Esperia: pale lavender wide type on dusky glass framed by glowing violet veins, round lamps,
    // outlined pill tags, periwinkle tabs and violet switches. Matched to in-game reference
    // screenshots (Stinger cockpit).
    { .code = "ESPR", .name = "Esperia", .makers = "ESPR",
      .bg = 0x0E1018, .panel = 0x1A1E2C, .panel2 = 0x262B40, .line = 0x6A5AB8,
      .text = 0xF0EEFA, .dim = 0xB0B4CC, .accent = 0xB28CFF, .on_accent = 0x1A0E30, .accent2 = 0x7A8CF2,
      .ok = 0xB28CFF, .caution = 0xF2D23A, .on_caution = 0x221C04, .warning = 0xFF5A5A, .on_warning = 0x200606,
      .lamp_off = 0x1C1E2A, .lamp_off_text = 0xD8D2F0,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 3, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_AW, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x161A28, .variant = VT_VAR_ESPR },

    // Tumbril: charcoal screens with cut top corners in a chunky mustard housing, white italic
    // headings, red-orange and cyan for state, matched to the Cyclone.
    { .code = "TMBL", .name = "Tumbril", .makers = "TMBL",
      .bg = 0x141618, .panel = 0x24282B, .panel2 = 0x30353A, .line = 0x585E64,
      .text = 0xF2F2F0, .dim = 0xB4B8BC, .accent = 0xFF7A58, .on_accent = 0x1E0802, .accent2 = 0x4FD8F0,
      .ok = 0x4FD8F0, .caution = 0xF2D24A, .on_caution = 0x1C1604, .warning = 0xFF5A4A, .on_warning = 0x1E0404,
      .lamp_off = 0x24282B, .lamp_off_text = 0xC8CCD0,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 2, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_SQ, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x1E2124, .variant = VT_VAR_TUMBRIL },

    // Mirai: deep navy hexagonal screens edged in magenta, slanted light-blue lamp tabs, matched
    // to the Guardian MX.
    { .code = "RACE", .name = "Mirai", .makers = "MRAI",
      .bg = 0x05081C, .panel = 0x0C1446, .panel2 = 0x16205E, .line = 0x2A3A8A,
      .text = 0xD6EAFF, .dim = 0x97AEE4, .accent = 0x5CC8FF, .on_accent = 0x041030, .accent2 = 0xFF4FB8,
      .ok = 0x5CC8FF, .caution = 0xF2D24A, .on_caution = 0x1A1604, .warning = 0xFF4646, .on_warning = 0x1E0404,
      .lamp_off = 0x0C1446, .lamp_off_text = 0xA8C8F0,
      .frame = VT_FRAME_GLASS, .gauge = VT_GAUGE_ARC, .radius = 2, .border = 1, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_MONTSERRAT, .chrome = VT_CHROME_STD, .shape = VT_SHAPE_RECT, .bg2 = 0x0A1036, .variant = VT_VAR_MIRAI },

    // ---- generic themes ---------------------------------------------------------------------
    // StarTrip: an original take on the 24th-century starship console look: elbow bars, pill
    // buttons and pastel blocks on black, in Antonio, an open-licence tall condensed face.
    { .code = "TRIP", .name = "StarTrip", .makers = "",
      .bg = 0x000000, .panel = 0x000000, .panel2 = 0x0E0E14, .line = 0x9999FF,
      .text = 0xFFCC99, .dim = 0xCC99CC, .accent = 0xFF9900, .on_accent = 0x000000, .accent2 = 0x9999FF,
      .ok = 0x99CCFF, .caution = 0xFFCC66, .on_caution = 0x000000, .warning = 0xFF6655, .on_warning = 0x000000,
      .lamp_off = 0x1A1A24, .lamp_off_text = 0xA3A3D6,
      .frame = VT_FRAME_ELBOW, .gauge = VT_GAUGE_BAR, .radius = 20, .border = 0, .flags = VT_FLAG_UPPER,
      .font = VT_FONT_ANT },

    { .code = "GLASS", .name = "Glass cockpit", .makers = "",
      .bg = 0x000000, .panel = 0x0A0A0A, .panel2 = 0x161616, .line = 0x3A3A3A,
      .text = 0xFFFFFF, .dim = 0xB0B0B0, .accent = 0x3DFF6E, .on_accent = 0x001A06, .accent2 = 0xFF4FD8,
      .ok = 0x3DFF6E, .caution = 0xFFBF00, .on_caution = 0x000000, .warning = 0xFF3B30, .on_warning = 0x000000,
      .lamp_off = 0x161616, .lamp_off_text = 0x9C9C9C,
      .frame = VT_FRAME_PLAIN, .gauge = VT_GAUGE_ARC, .radius = 0, .border = 1, .flags = VT_FLAG_UPPER },

    { .code = "STEAM", .name = "Steam gauges", .makers = "",
      .bg = 0x15120E, .panel = 0x1F1B16, .panel2 = 0x2A251E, .line = 0x6E6150,
      .text = 0xF3EAD7, .dim = 0xC2B59B, .accent = 0xF5D48A, .on_accent = 0x1A1200, .accent2 = 0xE8E0CC,
      .ok = 0x9CCC65, .caution = 0xFFB74D, .on_caution = 0x170C00, .warning = 0xEF5350, .on_warning = 0x170000,
      .lamp_off = 0x2E2820, .lamp_off_text = 0xAD9F85,
      .frame = VT_FRAME_BEZEL, .gauge = VT_GAUGE_NEEDLE, .radius = 14, .border = 4, .flags = VT_FLAG_UPPER },

    { .code = "PHOS", .name = "Phosphor CRT", .makers = "",
      .bg = 0x020A03, .panel = 0x031005, .panel2 = 0x062009, .line = 0x0F5A1C,
      .text = 0x6DFF8A, .dim = 0x44C45F, .accent = 0x9DFFB0, .on_accent = 0x021004, .accent2 = 0x6DFF8A,
      .ok = 0x6DFF8A, .caution = 0xD8FF6D, .on_caution = 0x0A1000, .warning = 0xE8FFE8, .on_warning = 0x021004,
      .lamp_off = 0x05170A, .lamp_off_text = 0x44A85B,
      .frame = VT_FRAME_PLAIN, .gauge = VT_GAUGE_BAR, .radius = 0, .border = 1,
      .flags = VT_FLAG_UPPER | VT_FLAG_MONO | VT_FLAG_SCAN | VT_FLAG_SHAPES },

    { .code = "VECT", .name = "Vector wireframe", .makers = "",
      .bg = 0x000000, .panel = 0x000000, .panel2 = 0x000000, .line = 0x00B8E6,
      .text = 0xC8F6FF, .dim = 0x6FC6DD, .accent = 0x00E5FF, .on_accent = 0x000000, .accent2 = 0xFFFFFF,
      .ok = 0x00FFA0, .caution = 0xFFE600, .on_caution = 0x000000, .warning = 0xFF4D79, .on_warning = 0x000000,
      .lamp_off = 0x000000, .lamp_off_text = 0x5FAEC2,
      .frame = VT_FRAME_PLAIN, .gauge = VT_GAUGE_ARC, .radius = 0, .border = 1,
      .flags = VT_FLAG_UPPER | VT_FLAG_OUTLINE | VT_FLAG_MONO },

    { .code = "NIGHT", .name = "Night red", .makers = "",
      .bg = 0x000000, .panel = 0x080000, .panel2 = 0x120000, .line = 0x4A0A0A,
      .text = 0xFF5A48, .dim = 0xE84E3E, .accent = 0xFF7A66, .on_accent = 0x000000, .accent2 = 0xFF9A85,
      .ok = 0xFF9A85, .caution = 0xFF8C42, .on_caution = 0x000000, .warning = 0xFF3030, .on_warning = 0x000000,
      .lamp_off = 0x120000, .lamp_off_text = 0xE24A3A,
      .frame = VT_FRAME_PLAIN, .gauge = VT_GAUGE_ARC, .radius = 4, .border = 1, .flags = VT_FLAG_UPPER | VT_FLAG_SHAPES },

    { .code = "HIVIS", .name = "High visibility", .makers = "",
      .bg = 0x000000, .panel = 0x000000, .panel2 = 0x1A1A1A, .line = 0xFFFFFF,
      .text = 0xFFFFFF, .dim = 0xE0E0E0, .accent = 0xFFD600, .on_accent = 0x000000, .accent2 = 0x00B4FF,
      .ok = 0x00E676, .caution = 0xFFD600, .on_caution = 0x000000, .warning = 0xFF6E40, .on_warning = 0x000000,
      .lamp_off = 0x1A1A1A, .lamp_off_text = 0xD0D0D0,
      .frame = VT_FRAME_PLAIN, .gauge = VT_GAUGE_BAR, .radius = 6, .border = 3,
      .flags = VT_FLAG_UPPER | VT_FLAG_BIG | VT_FLAG_SHAPES },

    // Your own theme, from the app's Theme designer. This entry stands in for it until the app has
    // sent one (vmfd_theme_at gives the real one); it stays last, so saved choices keep their place.
    { .code = "USER", .name = "Your theme", .makers = "",
      .bg = 0x0A0F14, .panel = 0x121A22, .panel2 = 0x1C2733, .line = 0x3A5068,
      .text = 0xEEF2F6, .dim = 0xA8B8C8, .accent = 0x7CC4FF, .on_accent = 0x06121E, .accent2 = 0xB8E0FF,
      .ok = 0x6FE3A0, .caution = 0xF2D04A, .on_caution = 0x1A1404, .warning = 0xFF6A6A, .on_warning = 0x1E0606,
      .lamp_off = 0x121A22, .lamp_off_text = 0xC8D4E0,
      .frame = VT_FRAME_ROUNDED, .gauge = VT_GAUGE_ARC, .radius = 6, .border = 1, .flags = VT_FLAG_UPPER },
};

const int VMFD_THEME_COUNT = (int)(sizeof VMFD_THEMES / sizeof VMFD_THEMES[0]);

// ---- Your own theme ----------------------------------------------------------------------------

// On the heap once the app sends one: static RAM is tight on the CYDs.
typedef struct { vmfd_theme_t t; char name[32]; } user_theme_t;
static user_theme_t *s_user;
static bool s_user_set;

int vmfd_user_theme_index(void) { return VMFD_THEME_COUNT - 1; }
bool vmfd_user_theme_ready(void) { return s_user_set; }

const vmfd_theme_t *vmfd_theme_at(int i) {
    if (i < 0 || i >= VMFD_THEME_COUNT) i = 0;
    if (i == VMFD_THEME_COUNT - 1 && s_user_set && s_user) return &s_user->t;
    return &VMFD_THEMES[i];
}

static int hex_list(const char *s, uint32_t *out, int n) {
    int got = 0;
    while (s && *s && got < n) {
        char *end;
        unsigned long v = strtoul(s, &end, 16);
        if (end == s) return -1;
        out[got++] = (uint32_t)(v & 0xFFFFFF);
        s = *end == ',' ? end + 1 : end;
        if (*end && *end != ',') return -1;
    }
    return got;
}

void vmfd_user_theme_clear(void) { s_user_set = false; }

int vmfd_user_theme_set(const char *name, const char *c1, const char *c2, const char *style) {
    uint32_t a[8], b[9];
    long st[8];
    if (hex_list(c1, a, 8) != 8 || hex_list(c2, b, 9) != 9 || !style) return -1;
    const char *p = style;
    for (int i = 0; i < 8; i++) {
        char *end;
        st[i] = strtol(p, &end, 10);
        if (end == p) return -1;
        p = *end == ',' ? end + 1 : end;
    }
    if (!s_user) s_user = (user_theme_t *)calloc(1, sizeof *s_user);
    if (!s_user) return -1;
    vmfd_theme_t t = VMFD_THEMES[VMFD_THEME_COUNT - 1];
    t.name = s_user->name;
    t.bg = a[0]; t.panel = a[1]; t.panel2 = a[2]; t.line = a[3];
    t.text = a[4]; t.dim = a[5]; t.accent = a[6]; t.on_accent = a[7];
    t.accent2 = b[0]; t.ok = b[1]; t.caution = b[2]; t.on_caution = b[3]; t.warning = b[4]; t.on_warning = b[5];
    t.lamp_off = b[6]; t.lamp_off_text = b[7]; t.bg2 = b[8];
    // Only the shapes any theme may use: none of a maker's own chrome variants.
    t.frame = (uint8_t)(st[0] >= 0 && st[0] <= VT_FRAME_GLASS ? st[0] : VT_FRAME_PLAIN);
    t.gauge = (uint8_t)(st[1] >= 0 && st[1] <= VT_GAUGE_BAR ? st[1] : VT_GAUGE_ARC);
    t.radius = (uint8_t)(st[2] >= 0 && st[2] <= 24 ? st[2] : 6);
    t.border = (uint8_t)(st[3] >= 0 && st[3] <= 4 ? st[3] : 1);
    t.flags = (uint16_t)(st[4] & 0xFF);
    t.font = (uint8_t)(st[5] >= 0 && st[5] <= VT_FONT_KODE ? st[5] : VT_FONT_MONTSERRAT);
    t.chrome = (uint8_t)(st[6] == VT_CHROME_STD ? VT_CHROME_STD : VT_CHROME_RAIL);
    t.shape = (uint8_t)(st[7] >= 0 && st[7] <= VT_SHAPE_PILL && st[7] != VT_SHAPE_TAB_L && st[7] != VT_SHAPE_TAB_R ? st[7] : VT_SHAPE_RECT);
    t.variant = VT_VAR_NONE;
    // Text that can't be read never reaches the screen (the app checks the same before saving).
    if (vmfd_theme_check(&t, NULL, 0) > 0) return -2;
    snprintf(s_user->name, sizeof s_user->name, "%s", name && *name ? name : "Your theme");
    s_user->t = t;
    s_user_set = true;
    return 0;
}

int vmfd_theme_for_maker(const char *code) {
    if (!code || !*code) return -1;
    size_t n = strlen(code);
    for (int i = 0; i < VMFD_THEME_COUNT; i++) {
        const char *m = VMFD_THEMES[i].makers;
        while (m && *m) {
            const char *sp = strchr(m, ' ');
            size_t len = sp ? (size_t)(sp - m) : strlen(m);
            if (len == n && strncmp(m, code, n) == 0) return i;
            m = sp ? sp + 1 : NULL;
        }
    }
    return -1;
}

int vmfd_theme_for_class(const char *cls) {
    static const struct { const char *prefix, *theme; } MAP[] = {
        {"RSI_Zeus", "RSIZ"},
    };
    if (!cls || !*cls) return -1;
    for (size_t i = 0; i < sizeof MAP / sizeof MAP[0]; i++)
        if (strncmp(cls, MAP[i].prefix, strlen(MAP[i].prefix)) == 0) return vmfd_theme_by_code(MAP[i].theme);
    return -1;
}

int vmfd_theme_by_code(const char *code) {
    for (int i = 0; i < VMFD_THEME_COUNT; i++)
        if (strcmp(VMFD_THEMES[i].code, code) == 0) return i;
    return -1;
}

static double channel(uint32_t c) {
    double v = c / 255.0;
    return v <= 0.03928 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4);
}

static double luminance(uint32_t rgb) {
    return 0.2126 * channel((rgb >> 16) & 0xFF) + 0.7152 * channel((rgb >> 8) & 0xFF) + 0.0722 * channel(rgb & 0xFF);
}

double vmfd_contrast(uint32_t a, uint32_t b) {
    double la = luminance(a), lb = luminance(b);
    double hi = la > lb ? la : lb, lo = la > lb ? lb : la;
    return (hi + 0.05) / (lo + 0.05);
}

int vmfd_theme_check(const vmfd_theme_t *t, char *report, size_t size) {
    struct { const char *what; uint32_t fg, bg; double min; } pairs[] = {
        {"text on bg", t->text, t->bg, 4.5},
        {"text on panel", t->text, t->panel, 4.5},
        {"text on panel2", t->text, t->panel2, 4.5},
        {"dim on bg", t->dim, t->bg, 4.5},
        {"dim on panel", t->dim, t->panel, 4.5},
        {"dim on panel2", t->dim, t->panel2, 4.5},
        {"accent on panel", t->accent, t->panel, 4.5},
        {"accent on panel2", t->accent, t->panel2, 4.5},
        {"accent2 on panel", t->accent2, t->panel, 4.5},
        {"on_accent on accent", t->on_accent, t->accent, 4.5},
        {"ok on panel", t->ok, t->panel, 4.5},
        {"caution on panel", t->caution, t->panel, 4.5},
        {"warning on panel", t->warning, t->panel, 4.5},
        {"on_caution on caution", t->on_caution, t->caution, 4.5},
        {"on_warning on warning", t->on_warning, t->warning, 4.5},
        {"lamp text on unlit lamp", t->lamp_off_text, t->lamp_off, 4.5},
        {"text on bg (top bar)", t->dim, t->bg, 4.5},
    };
    int failures = 0;
    size_t used = report && size ? strlen(report) : 0;
    for (size_t i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        double c = vmfd_contrast(pairs[i].fg, pairs[i].bg);
        if (c + 1e-9 < pairs[i].min) {
            failures++;
            if (report && used < size) {
                int n = snprintf(report + used, size - used, "%s: %s %.2f < %.1f (#%06X on #%06X)\n", t->code,
                                 pairs[i].what, c, pairs[i].min, (unsigned)pairs[i].fg, (unsigned)pairs[i].bg);
                if (n > 0) used += (size_t)n;
            }
        }
    }
    return failures;
}
