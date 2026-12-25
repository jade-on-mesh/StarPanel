// Panel sounds (see vmfd_audio.c).
#pragma once
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

// Maker sound profiles: each has its own click, page and power-up sounds.
enum {
    VMFD_PROF_DEFAULT, VMFD_PROF_DRAKE, VMFD_PROF_ORIGIN, VMFD_PROF_AEGIS, VMFD_PROF_ANVIL, VMFD_PROF_RSI,
    VMFD_PROF_MISC, VMFD_PROF_ARGO, VMFD_PROF_CRUSADER, VMFD_PROF_BANU, VMFD_PROF_VANDUUL, VMFD_PROF_ESPERIA,
    VMFD_PROF_AOPOA, VMFD_PROF_GREYS, VMFD_PROF_TRIP, VMFD_PROF_RETRO, VMFD_PROF_COUNT
};

enum {
    VMFD_SND_CLICK, VMFD_SND_PAGE, VMFD_SND_BOOT,                // from the maker profile
    VMFD_SND_CAUTION, VMFD_SND_WARNING, VMFD_SND_MISSILE, VMFD_SND_HIT, VMFD_SND_PING, VMFD_SND_EMP,
    VMFD_SND_DENIED, VMFD_SND_POWER_DOWN, VMFD_SND_VOICE, VMFD_SND_TICK,
    VMFD_SND_COUNT,
    VMFD_SND_SPLASH = 40   // the StarScreen jingle, timed to the splash animation
};

void vmfd_audio_play(int snd);
void vmfd_audio_set_volume(uint8_t v);
void vmfd_audio_set_profile(int profile);
// The app's choice of sound pack (-1: the theme's own), pack alarms, and previews of a pack's sound
// (which: 0 click, 1 page change, 2 power-up, 3 alarm).
void vmfd_audio_set_pack(int pack);
void vmfd_audio_set_pack_alarm(bool on);
void vmfd_audio_preview(int pack, int which);
void vmfd_audio_haptic_pulse(uint16_t ms);
// The radio from the bridge: 16 kHz μ-law samples, mixed in with the panel's own sounds.
void vmfd_audio_stream(const uint8_t *ulaw_bytes, size_t n);

#ifdef __cplusplus
}
#endif
