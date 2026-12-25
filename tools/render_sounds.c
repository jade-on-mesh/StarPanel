// Renders the panels' sound-pack sounds to WAV files with the panels' own synthesizer
// (firmware/lib/vmfd_core/src/vmfd_audio.c), so the app can preview them on the PC.
//
//   tools/render_sounds.sh        (writes bridge/assets/sounds/*.wav)
//
// One file per pack and sound: <pack>-click.wav, -page.wav, -powerup.wav, -alarm.wav, plus
// startup.wav, the StarScreen jingle played with the splash animation.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vmfd_audio.c"

static const char *PACK[VMFD_PROF_COUNT] = {"DEFAULT", "DRAK", "ORIG", "AEGS", "ANVL", "RSI", "MISC", "ARGO",
                                            "CRUS", "BANU", "VNCL", "ESPR", "XNAA", "GREY", "TRIP", "RETRO"};
static const char *WHICH[4] = {"click", "page", "powerup", "alarm"};

static void put32(FILE *f, uint32_t v) { fputc(v & 255, f); fputc(v >> 8 & 255, f); fputc(v >> 16 & 255, f); fputc(v >> 24, f); }
static void put16(FILE *f, uint16_t v) { fputc(v & 255, f); fputc(v >> 8, f); }

// Plays one queued sound to its end (at most 6 s) and writes it out, trailing silence trimmed.
static int render(const char *path, int snd) {
    static int16_t buf[16000 * 6];
    int n = 0;
    vmfd_audio_play(snd);
    do {
        vmfd_audio_render(buf + n, 256);
        n += 256;
    } while (vmfd_audio_busy() && n + 256 <= (int)(sizeof buf / sizeof buf[0]));
    while (n > 0 && abs(buf[n - 1]) < 8) n--;
    FILE *f = fopen(path, "wb");
    if (!f) { perror(path); return 1; }
    fwrite("RIFF", 1, 4, f); put32(f, 36 + n * 2); fwrite("WAVEfmt ", 1, 8, f);
    put32(f, 16); put16(f, 1); put16(f, 1); put32(f, VMFD_AUDIO_RATE); put32(f, VMFD_AUDIO_RATE * 2); put16(f, 2); put16(f, 16);
    fwrite("data", 1, 4, f); put32(f, n * 2);
    for (int i = 0; i < n; i++) put16(f, (uint16_t)buf[i]);
    fclose(f);
    return 0;
}

int main(int argc, char **argv) {
    const char *dir = argc > 1 ? argv[1] : ".";
    char path[512];
    int bad = 0;
    vmfd_audio_set_volume(80);
    for (int p = 0; p < VMFD_PROF_COUNT; p++)
        for (int w = 0; w < 4; w++) {
            snprintf(path, sizeof path, "%s/%s-%s.wav", dir, PACK[p], WHICH[w]);
            bad |= render(path, PREVIEW_BASE + p * 4 + w);
        }
    snprintf(path, sizeof path, "%s/startup.wav", dir);
    bad |= render(path, VMFD_SND_SPLASH);
    return bad;
}
