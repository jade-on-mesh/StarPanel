// A tiny synthesizer for the panels' sounds: no samples, every sound is a few notes with a
// waveform, a pitch sweep and an envelope. Each maker has its own clicks, page sounds and power-up;
// alerts (caution, warning, missile, hits, pings) are shared so they always mean the same thing.
//
// The UI queues sounds (vmfd_audio_play) from its thread; the board's audio task renders samples
// (vmfd_audio_render). The queue is a single-producer, single-consumer ring.
#include <math.h>
#include <stdlib.h>
#include <string.h>

#include "vmfd_audio.h"
#include "vmfd_core.h"

enum { W_SINE, W_SQUARE, W_TRI, W_SAW, W_NOISE, W_BELL, W_FM, W_THUMP };

typedef struct {
    uint8_t wave;
    uint16_t f0, f1;      // Hz at start and end (sweep)
    uint16_t delay_ms;    // after the sound starts
    uint16_t ms;          // length
    uint8_t vol;          // 0..100
    uint16_t decay;       // 0: flat with short release; else exponential decay time constant, ms
    uint16_t attack;      // ms to swell in (0: 3 ms)
} note_t;

#define MAXN 8
typedef struct {
    note_t n[MAXN];
} sound_t;

#define N(w, a, b, d, l, v, k) {w, a, b, d, l, v, k, 0}
#define PREVIEW_BASE 64   // queued sound numbers from here on are previews: 64 + pack * 4 + (click, page, power-up, alarm)
#define NA(w, a, b, d, l, v, k, at) {w, a, b, d, l, v, k, at}   // with a swell-in

// ---- Per-maker sounds: click, page change, power-up ------------------------------------------------
static const sound_t PROFILE[VMFD_PROF_COUNT][3] = {
    [VMFD_PROF_DEFAULT] = {
        {{N(W_SINE, 1600, 1500, 0, 30, 45, 12)}},
        {{N(W_SINE, 900, 1300, 0, 70, 30, 0)}},
        {{N(W_SINE, 300, 900, 0, 500, 30, 0), N(W_SINE, 1200, 1200, 520, 160, 35, 80)}},
    },
    [VMFD_PROF_DRAKE] = {  // chunky relay clack
        {{N(W_THUMP, 180, 90, 0, 40, 70, 10), N(W_NOISE, 2500, 2500, 0, 18, 30, 5)}},
        {{N(W_SQUARE, 220, 180, 0, 50, 25, 20), N(W_THUMP, 140, 70, 40, 50, 50, 15)}},
        {{N(W_THUMP, 90, 40, 0, 300, 70, 120), N(W_SQUARE, 60, 120, 200, 700, 22, 0), N(W_NOISE, 4000, 4000, 200, 600, 10, 250),
          N(W_SQUARE, 440, 440, 950, 80, 25, 0), N(W_SQUARE, 660, 660, 1050, 120, 25, 0)}},
    },
    [VMFD_PROF_ORIGIN] = {  // soft glass
        {{N(W_SINE, 2300, 2250, 0, 40, 35, 14), N(W_SINE, 4600, 4600, 0, 25, 10, 8)}},
        {{N(W_SINE, 1400, 2100, 0, 120, 25, 0)}},
        {{N(W_SINE, 523, 523, 0, 400, 25, 200), N(W_SINE, 659, 659, 150, 400, 25, 200), N(W_SINE, 784, 784, 300, 500, 25, 250),
          N(W_SINE, 1046, 1046, 450, 700, 22, 350)}},
    },
    [VMFD_PROF_AEGIS] = {  // crisp military double tick
        {{N(W_SQUARE, 1200, 1200, 0, 12, 30, 0), N(W_SQUARE, 1200, 1200, 30, 12, 22, 0)}},
        {{N(W_SQUARE, 900, 900, 0, 30, 20, 0), N(W_SQUARE, 1350, 1350, 40, 40, 20, 0)}},
        {{N(W_SAW, 110, 220, 0, 600, 20, 0), N(W_SQUARE, 880, 880, 650, 60, 25, 0), N(W_SQUARE, 880, 880, 760, 60, 25, 0),
          N(W_SQUARE, 1320, 1320, 870, 160, 25, 0)}},
    },
    [VMFD_PROF_ANVIL] = {  // two-tone confirm
        {{N(W_SQUARE, 800, 800, 0, 18, 28, 0), N(W_SQUARE, 600, 600, 20, 22, 22, 0)}},
        {{N(W_TRI, 600, 900, 0, 80, 35, 0)}},
        {{N(W_TRI, 150, 450, 0, 700, 35, 0), N(W_SQUARE, 600, 600, 750, 90, 22, 0), N(W_SQUARE, 800, 800, 850, 200, 22, 0)}},
    },
    [VMFD_PROF_RSI] = {
        {{N(W_SINE, 1500, 1500, 0, 35, 40, 15)}},
        {{N(W_SINE, 1000, 1000, 0, 50, 25, 0), N(W_SINE, 1500, 1500, 55, 70, 25, 30)}},
        {{N(W_SINE, 392, 392, 0, 300, 25, 150), N(W_SINE, 587, 587, 250, 400, 25, 200), N(W_SINE, 784, 784, 500, 700, 25, 350)}},
    },
    [VMFD_PROF_MISC] = {  // woodblock
        {{N(W_TRI, 900, 700, 0, 40, 55, 9)}},
        {{N(W_TRI, 700, 500, 0, 40, 45, 10), N(W_TRI, 1050, 800, 60, 40, 45, 10)}},
        {{N(W_TRI, 440, 440, 0, 120, 40, 40), N(W_TRI, 550, 550, 140, 120, 40, 40), N(W_TRI, 660, 660, 280, 120, 40, 40),
          N(W_TRI, 880, 880, 420, 400, 40, 150)}},
    },
    [VMFD_PROF_ARGO] = {  // industrial clunk
        {{N(W_THUMP, 250, 120, 0, 35, 60, 10), N(W_SQUARE, 500, 500, 0, 15, 15, 0)}},
        {{N(W_THUMP, 200, 100, 0, 50, 55, 15), N(W_NOISE, 1500, 1500, 0, 50, 15, 20)}},
        {{N(W_THUMP, 70, 40, 0, 400, 70, 150), N(W_SAW, 80, 160, 300, 800, 18, 0), N(W_SQUARE, 330, 330, 1150, 250, 22, 0)}},
    },
    [VMFD_PROF_CRUSADER] = {  // smooth ping
        {{N(W_SINE, 1800, 1800, 0, 60, 35, 25)}},
        {{N(W_SINE, 1200, 1800, 0, 140, 22, 0)}},
        {{N(W_SINE, 600, 600, 0, 900, 20, 400), N(W_SINE, 900, 900, 200, 900, 20, 400), N(W_SINE, 1200, 1200, 400, 900, 20, 450)}},
    },
    [VMFD_PROF_BANU] = {  // warbling FM
        {{N(W_FM, 700, 900, 0, 60, 35, 25)}},
        {{N(W_FM, 500, 1100, 0, 150, 28, 0)}},
        {{N(W_FM, 200, 800, 0, 900, 30, 0), N(W_FM, 900, 600, 800, 500, 25, 250)}},
    },
    [VMFD_PROF_VANDUUL] = {  // harsh saw
        {{N(W_SAW, 160, 110, 0, 50, 40, 18)}},
        {{N(W_SAW, 120, 220, 0, 90, 30, 0), N(W_NOISE, 900, 900, 0, 90, 15, 40)}},
        {{N(W_SAW, 55, 110, 0, 900, 35, 0), N(W_SAW, 82, 165, 0, 900, 25, 0), N(W_NOISE, 600, 600, 600, 500, 20, 200)}},
    },
    [VMFD_PROF_ESPERIA] = {  // rising sweep
        {{N(W_SINE, 1100, 1700, 0, 45, 35, 0)}},
        {{N(W_SINE, 700, 1800, 0, 160, 25, 0), N(W_SINE, 1400, 3600, 0, 160, 8, 0)}},
        {{N(W_SINE, 200, 1600, 0, 900, 22, 0), N(W_SINE, 400, 3200, 0, 900, 8, 0), N(W_SINE, 1600, 1600, 900, 600, 22, 250)}},
    },
    [VMFD_PROF_AOPOA] = {  // bell chime
        {{N(W_BELL, 1320, 1320, 0, 260, 30, 90)}},
        {{N(W_BELL, 990, 990, 0, 300, 25, 110), N(W_BELL, 1480, 1480, 90, 300, 20, 110)}},
        {{N(W_BELL, 660, 660, 0, 900, 30, 350), N(W_BELL, 990, 990, 250, 900, 25, 350), N(W_BELL, 1320, 1320, 500, 1100, 25, 450)}},
    },
    [VMFD_PROF_GREYS] = {  // crackly
        {{N(W_SQUARE, 700, 650, 0, 30, 25, 10), N(W_NOISE, 3000, 3000, 0, 30, 25, 8)}},
        {{N(W_NOISE, 2000, 2000, 0, 60, 30, 25), N(W_SQUARE, 330, 330, 20, 60, 20, 0)}},
        {{N(W_NOISE, 3000, 3000, 0, 700, 25, 250), N(W_SQUARE, 110, 330, 300, 600, 20, 0), N(W_SQUARE, 494, 494, 950, 150, 22, 0)}},
    },
    [VMFD_PROF_TRIP] = {  // LCARS-style chirps (original)
        {{N(W_SINE, 1760, 1760, 0, 45, 35, 0), N(W_SINE, 2350, 2350, 55, 50, 35, 0)}},
        {{N(W_SINE, 1175, 1175, 0, 50, 30, 0), N(W_SINE, 1568, 1568, 60, 50, 30, 0), N(W_SINE, 2093, 2093, 120, 70, 30, 0)}},
        {{N(W_SINE, 880, 880, 0, 80, 28, 0), N(W_SINE, 1175, 1175, 100, 80, 28, 0), N(W_SINE, 1568, 1568, 200, 80, 28, 0),
          N(W_SINE, 2093, 2093, 300, 80, 28, 0), N(W_SINE, 1568, 1568, 420, 90, 28, 0), N(W_SINE, 2349, 2349, 540, 250, 28, 100)}},
    },
    [VMFD_PROF_RETRO] = {  // CRT and steam gauges: a dry tick
        {{N(W_SQUARE, 2000, 2000, 0, 6, 25, 0)}},
        {{N(W_SQUARE, 1000, 1000, 0, 25, 18, 0), N(W_NOISE, 6000, 6000, 0, 25, 10, 8)}},
        {{N(W_SINE, 15700, 15700, 0, 900, 4, 0), N(W_THUMP, 80, 50, 0, 200, 60, 80), N(W_NOISE, 5000, 5000, 100, 500, 12, 150)}},
    },
};

// ---- Each pack's own alarm (the warning, when the app turns pack alarms on) -----------------------
// Still three beats over about half a second, like the shared warning, so it reads as a warning.
static const sound_t PACK_ALARM[VMFD_PROF_COUNT] = {
    [VMFD_PROF_DEFAULT] = {{N(W_SQUARE, 1400, 1400, 0, 90, 60, 0), N(W_SQUARE, 1400, 1400, 150, 90, 60, 0), N(W_SQUARE, 1400, 1400, 300, 90, 60, 0)}},
    [VMFD_PROF_DRAKE] = {{N(W_SAW, 230, 200, 0, 140, 60, 0), N(W_NOISE, 1800, 1800, 0, 140, 25, 0), N(W_SAW, 230, 200, 190, 140, 60, 0),
                          N(W_NOISE, 1800, 1800, 190, 140, 25, 0), N(W_SAW, 230, 200, 380, 160, 60, 0), N(W_NOISE, 1800, 1800, 380, 160, 25, 0)}},
    [VMFD_PROF_ORIGIN] = {{N(W_SINE, 1568, 1568, 0, 240, 50, 110), N(W_SINE, 1175, 1175, 170, 240, 50, 110), N(W_SINE, 1568, 1568, 340, 300, 50, 140)}},
    [VMFD_PROF_AEGIS] = {{N(W_SQUARE, 1000, 1000, 0, 100, 55, 0), N(W_SQUARE, 1400, 1400, 110, 100, 55, 0), N(W_SQUARE, 1000, 1000, 220, 100, 55, 0),
                          N(W_SQUARE, 1400, 1400, 330, 100, 55, 0)}},
    [VMFD_PROF_ANVIL] = {{N(W_TRI, 600, 1400, 0, 220, 60, 0), N(W_TRI, 1400, 600, 220, 220, 60, 0), N(W_TRI, 600, 1400, 440, 220, 60, 0)}},
    [VMFD_PROF_RSI] = {{N(W_SINE, 800, 1100, 0, 120, 55, 0), N(W_SINE, 1000, 1350, 160, 120, 55, 0), N(W_SINE, 1200, 1600, 320, 180, 55, 0)}},
    [VMFD_PROF_MISC] = {{N(W_SQUARE, 1200, 1200, 0, 70, 50, 0), N(W_TRI, 1200, 1200, 0, 70, 30, 0), N(W_SQUARE, 1200, 1200, 130, 70, 50, 0),
                         N(W_TRI, 1200, 1200, 130, 70, 30, 0), N(W_SQUARE, 1200, 1200, 260, 70, 50, 0), N(W_TRI, 1200, 1200, 260, 70, 30, 0)}},
    [VMFD_PROF_ARGO] = {{N(W_SAW, 185, 185, 0, 200, 60, 0), N(W_THUMP, 90, 50, 0, 120, 50, 40), N(W_SAW, 185, 185, 260, 260, 60, 0),
                         N(W_THUMP, 90, 50, 260, 120, 50, 40)}},
    [VMFD_PROF_CRUSADER] = {{N(W_SINE, 1800, 1800, 0, 160, 55, 60), N(W_SINE, 1800, 1800, 170, 160, 55, 60), N(W_SINE, 2400, 2400, 340, 220, 50, 90)}},
    [VMFD_PROF_BANU] = {{N(W_FM, 600, 1000, 0, 150, 55, 0), N(W_FM, 1000, 600, 170, 150, 55, 0), N(W_FM, 600, 1200, 340, 200, 55, 0)}},
    [VMFD_PROF_VANDUUL] = {{N(W_SAW, 110, 160, 0, 140, 60, 0), N(W_NOISE, 900, 900, 0, 140, 25, 30), N(W_SAW, 110, 160, 180, 140, 60, 0),
                            N(W_NOISE, 900, 900, 180, 140, 25, 30), N(W_SAW, 110, 180, 360, 200, 60, 0)}},
    [VMFD_PROF_ESPERIA] = {{N(W_SINE, 700, 1800, 0, 140, 55, 0), N(W_SINE, 700, 1800, 170, 140, 55, 0), N(W_SINE, 700, 2200, 340, 200, 55, 0)}},
    [VMFD_PROF_AOPOA] = {{N(W_BELL, 1760, 1760, 0, 260, 50, 100), N(W_BELL, 1760, 1760, 170, 260, 50, 100), N(W_BELL, 2349, 2349, 340, 360, 50, 140)}},
    [VMFD_PROF_GREYS] = {{N(W_SQUARE, 700, 650, 0, 110, 50, 0), N(W_NOISE, 3000, 3000, 0, 110, 35, 20), N(W_SQUARE, 700, 650, 160, 110, 50, 0),
                          N(W_NOISE, 3000, 3000, 160, 110, 35, 20), N(W_SQUARE, 900, 850, 320, 150, 50, 0), N(W_NOISE, 3000, 3000, 320, 150, 35, 20)}},
    [VMFD_PROF_TRIP] = {{N(W_SINE, 600, 1250, 0, 300, 55, 0), N(W_SINE, 600, 1250, 320, 300, 55, 0)}},   // a rising whoop, twice (original)
    [VMFD_PROF_RETRO] = {{N(W_SQUARE, 2000, 2000, 0, 40, 50, 0), N(W_SQUARE, 2000, 2000, 120, 40, 50, 0), N(W_SQUARE, 2000, 2000, 240, 40, 50, 0),
                          N(W_SQUARE, 1000, 1000, 360, 140, 45, 0)}},
};

// ---- Shared alerts ------------------------------------------------------------------------------
static const sound_t ALERT[VMFD_SND_COUNT - VMFD_SND_CAUTION] = {
    // caution: a soft two-tone chime
    {{N(W_SINE, 1046, 1046, 0, 220, 55, 120), N(W_SINE, 784, 784, 230, 320, 55, 160)}},
    // warning: three quick high tones
    {{N(W_SQUARE, 1400, 1400, 0, 90, 60, 0), N(W_SQUARE, 1400, 1400, 150, 90, 60, 0), N(W_SQUARE, 1400, 1400, 300, 90, 60, 0)}},
    // missile: fast alternating, repeated by the UI while the warning lasts
    {{N(W_SQUARE, 1800, 1800, 0, 70, 60, 0), N(W_SQUARE, 1200, 1200, 90, 70, 60, 0), N(W_SQUARE, 1800, 1800, 180, 70, 60, 0),
      N(W_SQUARE, 1200, 1200, 270, 70, 60, 0)}},
    // hit: low thump with grit
    {{N(W_THUMP, 120, 45, 0, 220, 85, 70), N(W_NOISE, 1200, 1200, 0, 120, 30, 40)}},
    // ping: sonar
    {{N(W_SINE, 1320, 1320, 0, 700, 40, 260), N(W_SINE, 1320, 1320, 380, 600, 15, 220)}},
    // EMP: falling zap and static
    {{N(W_SAW, 2400, 60, 0, 600, 40, 0), N(W_NOISE, 4000, 4000, 100, 900, 25, 400)}},
    // denied
    {{N(W_SQUARE, 330, 300, 0, 120, 40, 0), N(W_SQUARE, 247, 220, 140, 180, 40, 0)}},
    // power down
    {{N(W_SINE, 900, 120, 0, 600, 30, 0), N(W_THUMP, 90, 40, 450, 250, 50, 90)}},
    // voice acknowledged
    {{N(W_SINE, 1500, 1500, 0, 40, 25, 0), N(W_SINE, 2000, 2000, 50, 60, 25, 0)}},
    // Geiger tick: a short dry crack of noise
    {{N(W_NOISE, 6000, 6000, 0, 6, 45, 2)}},
};

// ---- The StarScreen jingle, timed to the splash (vmfd_ui_fx.c draw_splash) -----------------------------
// D Lydian. 0-1.2 s the star warp: a low swell and a rising whoosh. 0.4-1.4 s the blades sweep out:
// a rising sparkle. 1.4 s they land: a soft impact and an open chord. 1.6 s "Star" and 2.0 s
// "Screen" land: a chime each. 2.1 s the tagline: the chord resolves and rings through the hold.
// The StarScreen jingle, cinematic: a rumble and a riser through the warp, one heavy hit as the blades land, a dark
// open chord (fifths and a ninth, no bright third) swelling under the wordmark.
static const note_t SPLASH[] = {
    NA(W_TRI, 41, 55, 0, 1450, 34, 0, 900),        // rumble, rising under the warp
    NA(W_TRI, 82, 110, 0, 1450, 14, 0, 900),
    NA(W_NOISE, 300, 5000, 0, 1400, 14, 0, 1300),  // the riser
    NA(W_FM, 147, 220, 200, 1200, 6, 0, 1000),     // a metallic edge on it
    N(W_NOISE, 6000, 300, 1360, 60, 18, 0),        // a breath in, just before
    N(W_THUMP, 70, 32, 1400, 900, 70, 260),        // the hit
    N(W_NOISE, 2500, 400, 1400, 900, 22, 300),
    N(W_SAW, 73, 73, 1400, 2600, 10, 1300),        // D2 under it all
    NA(W_TRI, 147, 147, 1450, 2900, 20, 0, 600),   // the chord swells: D3 A3 E4 A4
    NA(W_TRI, 220, 220, 1480, 2850, 17, 0, 650),
    NA(W_TRI, 330, 330, 1550, 2800, 13, 0, 700),
    NA(W_TRI, 440, 440, 1700, 2650, 10, 0, 800),
    NA(W_FM, 880, 880, 2050, 2300, 4, 0, 900),     // a cold glint as the tagline comes up
    NA(W_SINE, 1320, 1320, 2200, 2100, 3, 0, 1000),
};

// ---- Engine -------------------------------------------------------------------------------------
#define VOICES 16   // the splash jingle has up to 14 notes sounding at once
typedef struct {
    note_t n;
    int32_t wait;      // samples before it starts
    int32_t pos, len;  // samples
    uint32_t phase;    // 16.16 of a cycle
    uint32_t lfsr;
    int32_t lp;        // filter state
} voice_t;

static voice_t s_v[VOICES];
static volatile uint8_t s_q_head, s_q_tail;
static uint8_t s_queue[16];
static volatile uint8_t s_volume = 60;
static volatile uint8_t s_profile;
static volatile uint16_t s_tone;
static volatile uint32_t s_haptic_until;   // in rendered samples
static volatile uint32_t s_haptic_req_ms;
static uint32_t s_clock;
static int16_t *s_sine;   // 256 entries, on the heap: the 2.8" CYD has no static RAM to spare
static bool s_init;

static void init_tables(void) {
    if (!s_sine) s_sine = (int16_t *)malloc(256 * sizeof(int16_t));
    if (!s_sine) return;   // no sound rather than no screen
    for (int i = 0; i < 256; i++) s_sine[i] = (int16_t)(32767.0 * sin(i * 6.283185307 / 256.0));
    s_init = true;
}

void vmfd_audio_set_volume(uint8_t v) { s_volume = v > 100 ? 100 : v; }
// The theme's pack, unless the app picked one (s_pack >= 0).
static volatile int8_t s_pack = -1;
static volatile uint8_t s_theme_profile;
static volatile bool s_pack_alarm;
void vmfd_audio_set_profile(int p) {
    s_theme_profile = (uint8_t)((p >= 0 && p < VMFD_PROF_COUNT) ? p : 0);
    s_profile = s_pack >= 0 ? (uint8_t)s_pack : s_theme_profile;
}
void vmfd_audio_set_pack(int p) {
    s_pack = (int8_t)((p >= 0 && p < VMFD_PROF_COUNT) ? p : -1);
    s_profile = s_pack >= 0 ? (uint8_t)s_pack : s_theme_profile;
}
void vmfd_audio_set_pack_alarm(bool on) { s_pack_alarm = on; }
void vmfd_audio_preview(int pack, int which) {
    if (pack < 0 || pack >= VMFD_PROF_COUNT || which < 0 || which > 3) return;
    vmfd_audio_play(PREVIEW_BASE + pack * 4 + which);
}

void vmfd_send_sound(uint8_t snd, uint8_t pack);   // vmfd_proto.c

void vmfd_audio_play(int snd) {
    // The PC is told even when this panel is muted or has no speaker: it has its own volume.
    if (snd < PREVIEW_BASE) vmfd_send_sound((uint8_t)snd, (uint8_t)(s_profile | (s_pack_alarm ? 0x80 : 0)));
    if (s_volume == 0 && snd != VMFD_SND_HIT) return;
    uint8_t next = (uint8_t)((s_q_head + 1) & 15);
    if (next == s_q_tail) return;  // full: drop
    s_queue[s_q_head] = (uint8_t)snd;
    s_q_head = next;
}

void vmfd_audio_haptic_pulse(uint16_t ms) {
    s_haptic_req_ms = ms;
}

static const sound_t *sound_for(int snd) {
    if (snd >= PREVIEW_BASE && snd < PREVIEW_BASE + VMFD_PROF_COUNT * 4) {
        int pk = (snd - PREVIEW_BASE) / 4, which = (snd - PREVIEW_BASE) % 4;
        return which == 3 ? &PACK_ALARM[pk] : &PROFILE[pk][which];
    }
    if (snd == VMFD_SND_WARNING && s_pack_alarm) return &PACK_ALARM[s_profile];
    if (snd >= VMFD_SND_CLICK && snd <= VMFD_SND_BOOT) return &PROFILE[s_profile][snd - VMFD_SND_CLICK];
    if (snd >= VMFD_SND_CAUTION && snd < VMFD_SND_COUNT) return &ALERT[snd - VMFD_SND_CAUTION];
    return NULL;
}

static void start(int snd) {
    const sound_t *s = sound_for(snd);
    const note_t *notes = s ? s->n : NULL;
    int count = MAXN;
    if (snd == VMFD_SND_SPLASH) { notes = SPLASH; count = (int)(sizeof SPLASH / sizeof SPLASH[0]); }
    if (!notes) return;
    if (snd == VMFD_SND_HIT) s_haptic_until = s_clock + VMFD_AUDIO_RATE / 6;
    for (int k = 0; k < count; k++) {
        const note_t *n = &notes[k];
        if (!n->ms) break;
        // A free voice, else the one nearest its end.
        int best = 0, left = 0x7fffffff;
        for (int i = 0; i < VOICES; i++) {
            int l = s_v[i].len - s_v[i].pos + s_v[i].wait;
            if (s_v[i].len == 0) { best = i; break; }
            if (l < left) { left = l; best = i; }
        }
        voice_t *v = &s_v[best];
        memset(v, 0, sizeof *v);
        v->n = *n;
        v->wait = n->delay_ms * VMFD_AUDIO_RATE / 1000;
        v->len = n->ms * VMFD_AUDIO_RATE / 1000;
        v->lfsr = 0xACE1u + (uint32_t)k * 7919u;
    }
}

static inline int32_t wave(voice_t *v, uint32_t freq) {
    uint32_t inc = (freq << 16) / VMFD_AUDIO_RATE;
    v->phase += inc;
    uint8_t idx = (uint8_t)(v->phase >> 8);
    if (!s_sine) return 0;
    switch (v->n.wave) {
        case W_SINE: return s_sine[idx];
        case W_SQUARE: return (v->phase & 0x8000) ? 20000 : -20000;
        case W_TRI: { int32_t p = (int32_t)(v->phase & 0xFFFF); return p < 32768 ? p * 2 - 32768 : 98303 - p * 2; }
        case W_SAW: return (int32_t)(v->phase & 0xFFFF) - 32768;
        case W_NOISE: {
            // LFSR noise, smoothed by a one-pole low-pass whose cut-off follows freq.
            v->lfsr = (v->lfsr >> 1) ^ (-(int32_t)(v->lfsr & 1u) & 0xB400u);
            int32_t x = (v->lfsr & 1) ? 26000 : -26000;
            int32_t a = (int32_t)(freq * 65536 / (freq + VMFD_AUDIO_RATE / 6));
            v->lp += (int32_t)(((int64_t)(x - v->lp) * a) >> 16);
            return v->lp;
        }
        case W_BELL: {
            uint8_t i2 = (uint8_t)(((v->phase * 177u) / 64u) >> 8);  // an inharmonic partial at 2.77x
            int32_t partial = s_sine[i2] * (v->len - v->pos) / (v->len ? v->len : 1);
            return (s_sine[idx] * 2 + partial) / 3;
        }
        case W_FM: {
            uint8_t mod = (uint8_t)((v->phase * 3) >> 8);
            uint8_t i2 = (uint8_t)(idx + (s_sine[mod] >> 10));
            return s_sine[i2];
        }
        case W_THUMP: {
            int32_t s = s_sine[idx];
            return s + s / 2 > 32767 ? 32767 : s + s / 2 < -32767 ? -32767 : s + s / 2;
        }
        default: return 0;
    }
}

// ---- The radio from the bridge: 16 kHz μ-law, a ring the link fills and render empties -----------
#define RADIO_RING 8192                 // half a second
#define RADIO_START 4000                // a quarter-second buffered before it plays
static uint8_t *s_radio;                // allocated when the radio first plays (the ESP32's static RAM is full)
static volatile uint32_t s_radio_w, s_radio_r;
static volatile bool s_radio_on;
static volatile uint32_t s_radio_last;   // s_clock when data last came

static int16_t ulaw(uint8_t u) {
    u = ~u;
    int t = ((u & 0x0F) << 3) + 0x84;
    t <<= (u & 0x70) >> 4;
    return (int16_t)((u & 0x80) ? (0x84 - t) : (t - 0x84));
}

void vmfd_audio_stream(const uint8_t *ulaw_bytes, size_t n) {
    if (!s_radio) {
        uint8_t *b = (uint8_t *)malloc(RADIO_RING);
        if (!b) return;
        s_radio = b;
    }
    for (size_t i = 0; i < n; i++) {
        if (s_radio_w - s_radio_r >= RADIO_RING) break;   // full: drop the rest
        s_radio[s_radio_w % RADIO_RING] = ulaw_bytes[i];
        s_radio_w++;
    }
    s_radio_last = s_clock;
}

void vmfd_audio_render(int16_t *out, int n) {
    if (!s_init) init_tables();
    while (s_q_tail != s_q_head) {
        start(s_queue[s_q_tail]);
        s_q_tail = (uint8_t)((s_q_tail + 1) & 15);
    }
    if (s_haptic_req_ms) {
        s_haptic_until = s_clock + s_haptic_req_ms * VMFD_AUDIO_RATE / 1000;
        s_haptic_req_ms = 0;
    }
    int vol = s_volume;
    uint32_t have = s_radio_w - s_radio_r;
    if (!s_radio_on && have >= RADIO_START) s_radio_on = true;
    if (s_radio_on && have == 0) s_radio_on = false;
    if (!s_radio) s_radio_on = false;   // ran dry: buffer again before playing on
    uint32_t loud_f = 0;
    int loud = 0;
    for (int k = 0; k < n; k++) {
        int32_t mix = 0;
        for (int i = 0; i < VOICES; i++) {
            voice_t *v = &s_v[i];
            if (!v->len) continue;
            if (v->wait > 0) { v->wait--; continue; }
            if (v->pos >= v->len) { v->len = 0; continue; }
            uint32_t f = v->n.f0 + (uint32_t)(((int32_t)v->n.f1 - (int32_t)v->n.f0) * v->pos / v->len);
            int32_t s = wave(v, f);
            // Envelope: 3 ms attack; then either exponential decay or flat with a 15 ms release.
            int32_t att = VMFD_AUDIO_RATE * (v->n.attack ? v->n.attack : 3) / 1000, rel = VMFD_AUDIO_RATE * 15 / 1000;
            if (v->n.attack && !v->n.decay) rel = VMFD_AUDIO_RATE * 120 / 1000;   // swells fade out softly too
            int32_t env = 1024;
            if (v->pos < att) env = v->pos * 1024 / att;
            if (v->n.decay) {
                float tau = v->n.decay * (VMFD_AUDIO_RATE / 1000.0f);
                env = (int32_t)(env * expf(-(float)v->pos / tau));
            }
            if (v->len - v->pos < rel) env = env * (v->len - v->pos) / rel;
            int32_t amp = env * v->n.vol / 100;
            mix += (s * amp) >> 10;
            if (k == 0 && amp > loud) { loud = amp; loud_f = f; }
            v->pos++;
        }
        if (s_radio_on && s_radio_r != s_radio_w) {
            mix += ulaw(s_radio[s_radio_r % RADIO_RING]);
            s_radio_r++;
        }
        mix = mix * vol / 100;
        // Soft limit.
        if (mix > 24000) mix = 24000 + (mix - 24000) / 4;
        if (mix < -24000) mix = -24000 + (mix + 24000) / 4;
        if (mix > 32767) mix = 32767;
        if (mix < -32767) mix = -32767;
        out[k] = (int16_t)mix;
        s_clock++;
    }
    s_tone = (uint16_t)(loud > 64 && vol > 0 ? loud_f : 0);
}

uint16_t vmfd_audio_tone(void) { return s_tone; }
bool vmfd_audio_haptic(void) { return (int32_t)(s_haptic_until - s_clock) > 0; }

bool vmfd_audio_busy(void) {
    if (s_q_tail != s_q_head) return true;
    if (s_radio_on || s_radio_w != s_radio_r) return true;
    for (int i = 0; i < VOICES; i++) if (s_v[i].len) return true;
    return false;
}
