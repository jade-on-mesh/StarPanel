// StarScreen for Android: the panel core (the same code the ESP32 panels run) as a native library.
// Java owns the network and the window; this file is the "board": it draws LVGL into a frame,
// shows the frame on the Surface, reads touches, plays the panel's sounds through AAudio and keeps
// the panel's settings in a file.
//
// Threads: every LVGL and core call happens on Java's panel thread (nativeInit, nativeRx,
// nativeTick, nativeTakeTx). The UI thread only sets the Surface and touches; AAudio's thread only
// renders sound, as the ESP32 boards' audio task does.
#include <jni.h>
#include <android/log.h>
#include <android/native_window.h>
#include <android/native_window_jni.h>
#include <aaudio/AAudio.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "lvgl.h"
#include "vmfd_core.h"
#include "vmfd_audio.h"

#define TAG "StarScreen"
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, TAG, __VA_ARGS__)

static int s_w, s_h;
static uint16_t *s_fb;                 // the whole frame, RGB565, s_w x s_h
static bool s_inited;
static ANativeWindow *s_win;
static pthread_mutex_t s_win_lock = PTHREAD_MUTEX_INITIALIZER;
static volatile int s_present_all;     // the Surface changed: show the whole frame again
static volatile int s_touch_x, s_touch_y, s_touch_down;
static char s_settings_path[512];
static volatile int s_brightness = 100, s_brightness_changed, s_update_asked;
static struct timespec s_t0;

// Bytes for the bridge, collected during a tick and taken by Java afterwards.
static uint8_t s_tx[32 * 1024];
static size_t s_tx_len;

// ---- Board hooks the core calls ------------------------------------------------------------
void vmfd_port_write(const uint8_t *d, size_t n) {
    if (s_tx_len + n > sizeof s_tx) return;  // Java takes the bytes every tick; this never fills
    memcpy(s_tx + s_tx_len, d, n);
    s_tx_len += n;
}

uint32_t vmfd_millis(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint32_t)((t.tv_sec - s_t0.tv_sec) * 1000 + (t.tv_nsec - s_t0.tv_nsec) / 1000000);
}

#define SETTINGS_MAGIC 0x31505053u  // "SPP1"

bool vmfd_board_load_settings(vmfd_settings_t *s) {
    FILE *f = fopen(s_settings_path, "rb");
    if (!f) return false;
    uint32_t magic = 0, size = 0;
    bool ok = fread(&magic, 4, 1, f) == 1 && fread(&size, 4, 1, f) == 1 && magic == SETTINGS_MAGIC &&
              size == sizeof *s && fread(s, sizeof *s, 1, f) == 1;
    fclose(f);
    return ok;
}

void vmfd_board_save_settings(const vmfd_settings_t *s) {
    char tmp[520];
    snprintf(tmp, sizeof tmp, "%s.new", s_settings_path);
    FILE *f = fopen(tmp, "wb");
    if (!f) return;
    uint32_t magic = SETTINGS_MAGIC, size = sizeof *s;
    bool ok = fwrite(&magic, 4, 1, f) == 1 && fwrite(&size, 4, 1, f) == 1 && fwrite(s, sizeof *s, 1, f) == 1;
    ok = fclose(f) == 0 && ok;
    if (ok) rename(tmp, s_settings_path);
}

void vmfd_board_set_brightness(uint8_t pct) {
    s_brightness = pct;
    s_brightness_changed = 1;
}

bool vmfd_board_has_speaker(void) { return true; }
const char *vmfd_board_aux_pin_name(void) { return NULL; }
const char *vmfd_board_id(void) { return "android"; }
bool vmfd_board_updates_itself(void) { return true; }
void vmfd_board_update_self(void) { s_update_asked = 1; }
// How the update is going, told by Java (AppUpdate) from its own thread.
static pthread_mutex_t s_upd_lock = PTHREAD_MUTEX_INITIALIZER;
static int s_upd_state, s_upd_pct;
static char s_upd_msg[240];
int vmfd_board_update_self_status(char *msg, size_t n, int *pct) {
    pthread_mutex_lock(&s_upd_lock);
    int st = s_upd_state;
    snprintf(msg, n, "%s", s_upd_msg);
    *pct = s_upd_pct;
    pthread_mutex_unlock(&s_upd_lock);
    return st;
}
const char *vmfd_board_link_hint(void) { return "Turn on Wi-Fi panels in StarScreen's Options on your PC. This device reconnects by itself."; }

// ---- Display -----------------------------------------------------------------------------
static void present(void) {
    pthread_mutex_lock(&s_win_lock);
    if (s_win) {
        ANativeWindow_Buffer b;
        if (ANativeWindow_lock(s_win, &b, NULL) == 0) {
            if (b.format == WINDOW_FORMAT_RGB_565 && b.width == s_w && b.height == s_h) {
                uint16_t *dst = (uint16_t *)b.bits;
                for (int y = 0; y < s_h; y++) memcpy(dst + (size_t)y * b.stride, s_fb + (size_t)y * s_w, (size_t)s_w * 2);
            }
            ANativeWindow_unlockAndPost(s_win);
        }
    }
    pthread_mutex_unlock(&s_win_lock);
}

static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    // Direct mode: LVGL drew into s_fb itself. Show the frame once its last area is done.
    (void)a;
    (void)px;
    if (lv_display_flush_is_last(disp)) present();
    lv_display_flush_ready(disp);
}

static void touch_cb(lv_indev_t *indev, lv_indev_data_t *data) {
    (void)indev;
    data->point.x = s_touch_x;
    data->point.y = s_touch_y;
    data->state = s_touch_down ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
}

static uint32_t tick_cb(void) { return vmfd_millis(); }

// ---- Sound -------------------------------------------------------------------------------
// The core makes mono samples at VMFD_AUDIO_RATE; the stream may run at another rate, so they are
// resampled (linear) here.
static AAudioStream *s_audio;
static int s_out_channels = 1;
static double s_step, s_frac;
static int16_t s_src[256], s_prev, s_cur;
static int s_src_len, s_src_pos;

static int16_t next_src(void) {
    if (s_src_pos >= s_src_len) {
        vmfd_audio_render(s_src, 256);
        s_src_len = 256;
        s_src_pos = 0;
    }
    return s_src[s_src_pos++];
}

static aaudio_data_callback_result_t audio_cb(AAudioStream *st, void *user, void *data, int32_t frames) {
    (void)st;
    (void)user;
    int16_t *out = data;
    for (int32_t i = 0; i < frames; i++) {
        while (s_frac >= 1.0) {
            s_prev = s_cur;
            s_cur = next_src();
            s_frac -= 1.0;
        }
        int16_t v = (int16_t)(s_prev + (s_cur - s_prev) * s_frac);
        s_frac += s_step;
        for (int c = 0; c < s_out_channels; c++) *out++ = v;
    }
    return AAUDIO_CALLBACK_RESULT_CONTINUE;
}

static void audio_stop(void) {
    if (!s_audio) return;
    AAudioStream_requestStop(s_audio);
    AAudioStream_close(s_audio);
    s_audio = NULL;
}

static void audio_start(void) {
    if (s_audio) return;
    AAudioStreamBuilder *b;
    if (AAudio_createStreamBuilder(&b) != AAUDIO_OK) return;
    AAudioStreamBuilder_setFormat(b, AAUDIO_FORMAT_PCM_I16);
    AAudioStreamBuilder_setChannelCount(b, 1);
    AAudioStreamBuilder_setSampleRate(b, VMFD_AUDIO_RATE);
    AAudioStreamBuilder_setPerformanceMode(b, AAUDIO_PERFORMANCE_MODE_LOW_LATENCY);
    AAudioStreamBuilder_setDataCallback(b, audio_cb, NULL);
    aaudio_result_t r = AAudioStreamBuilder_openStream(b, &s_audio);
    if (r != AAUDIO_OK) {
        // Some devices only open at their own rate: ask for the default and resample.
        AAudioStreamBuilder_setSampleRate(b, AAUDIO_UNSPECIFIED);
        r = AAudioStreamBuilder_openStream(b, &s_audio);
    }
    AAudioStreamBuilder_delete(b);
    if (r != AAUDIO_OK) {
        s_audio = NULL;
        LOGI("no sound: %s", AAudio_convertResultToText(r));
        return;
    }
    s_out_channels = AAudioStream_getChannelCount(s_audio);
    if (s_out_channels < 1) s_out_channels = 1;
    int rate = AAudioStream_getSampleRate(s_audio);
    s_step = (double)VMFD_AUDIO_RATE / (rate > 0 ? rate : VMFD_AUDIO_RATE);
    s_frac = 1.0;
    AAudioStream_requestStart(s_audio);
}

// ---- JNI ---------------------------------------------------------------------------------
#define JFN(name) Java_io_github_jade_1on_1mesh_starscreen_Native_##name

JNIEXPORT void JNICALL JFN(init)(JNIEnv *env, jclass cls, jstring dir, jint layout, jint w, jint h, jstring name) {
    (void)cls;
    if (s_inited) return;  // once per process; the layout is fixed until the app restarts
    clock_gettime(CLOCK_MONOTONIC, &s_t0);
    const char *d = (*env)->GetStringUTFChars(env, dir, NULL);
    snprintf(s_settings_path, sizeof s_settings_path, "%s/panel-settings.bin", d);
    (*env)->ReleaseStringUTFChars(env, dir, d);
    s_w = w;
    s_h = h;
    s_fb = calloc((size_t)w * h, 2);

    lv_init();
    lv_tick_set_cb(tick_cb);
    lv_display_t *disp = lv_display_create(w, h);
    lv_display_set_color_format(disp, LV_COLOR_FORMAT_RGB565);
    lv_display_set_buffers(disp, s_fb, NULL, (uint32_t)w * h * 2, LV_DISPLAY_RENDER_MODE_DIRECT);
    lv_display_set_flush_cb(disp, flush_cb);
    lv_indev_t *indev = lv_indev_create();
    lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(indev, touch_cb);

    const char *n = (*env)->GetStringUTFChars(env, name, NULL);
    static char panel_name[64];
    snprintf(panel_name, sizeof panel_name, "%s", n);
    (*env)->ReleaseStringUTFChars(env, name, n);
    vmfd_core_init(layout == 2 ? VMFD_LAYOUT_PANEL : VMFD_LAYOUT_MFD, w, h, panel_name);
    s_inited = true;
    LOGI("panel core started: %dx%d layout %d", w, h, layout);
}

JNIEXPORT void JNICALL JFN(setSurface)(JNIEnv *env, jclass cls, jobject surface) {
    (void)cls;
    pthread_mutex_lock(&s_win_lock);
    if (s_win) ANativeWindow_release(s_win);
    s_win = NULL;
    if (surface) {
        s_win = ANativeWindow_fromSurface(env, surface);
        if (s_win) ANativeWindow_setBuffersGeometry(s_win, s_w, s_h, WINDOW_FORMAT_RGB_565);
    }
    pthread_mutex_unlock(&s_win_lock);
    s_present_all = 1;
}

JNIEXPORT void JNICALL JFN(touch)(JNIEnv *env, jclass cls, jint x, jint y, jboolean down) {
    (void)env;
    (void)cls;
    s_touch_x = x < 0 ? 0 : x >= s_w ? s_w - 1 : x;
    s_touch_y = y < 0 ? 0 : y >= s_h ? s_h - 1 : y;
    s_touch_down = down;
}

JNIEXPORT void JNICALL JFN(rx)(JNIEnv *env, jclass cls, jbyteArray data, jint len) {
    (void)cls;
    if (!s_inited || len <= 0) return;
    jbyte *b = (*env)->GetByteArrayElements(env, data, NULL);
    vmfd_core_rx((const uint8_t *)b, (size_t)len);
    (*env)->ReleaseByteArrayElements(env, data, b, JNI_ABORT);
}

// Runs the panel for one step. Returns flags: 1 vibrate now, 2 brightness changed, 4 the panel
// asked for an update.
JNIEXPORT jint JNICALL JFN(tick)(JNIEnv *env, jclass cls) {
    (void)env;
    (void)cls;
    if (!s_inited) return 0;
    vmfd_core_tick();
    lv_timer_handler();
    if (s_present_all) {
        s_present_all = 0;
        present();
    }
    int f = 0;
    if (vmfd_audio_haptic()) f |= 1;
    if (s_brightness_changed) {
        s_brightness_changed = 0;
        f |= 2;
    }
    if (s_update_asked) {
        s_update_asked = 0;
        f |= 4;
    }
    return f;
}

JNIEXPORT jbyteArray JNICALL JFN(takeTx)(JNIEnv *env, jclass cls) {
    (void)cls;
    if (s_tx_len == 0) return NULL;
    jbyteArray a = (*env)->NewByteArray(env, (jsize)s_tx_len);
    if (a) (*env)->SetByteArrayRegion(env, a, 0, (jsize)s_tx_len, (const jbyte *)s_tx);
    s_tx_len = 0;
    return a;
}

JNIEXPORT jint JNICALL JFN(brightness)(JNIEnv *env, jclass cls) {
    (void)env;
    (void)cls;
    return s_brightness;
}

JNIEXPORT void JNICALL JFN(audio)(JNIEnv *env, jclass cls, jboolean on) {
    (void)env;
    (void)cls;
    if (on) audio_start();
    else audio_stop();
}

JNIEXPORT void JNICALL JFN(updateStatus)(JNIEnv *env, jclass cls, jint state, jint pct, jstring msg) {
    (void)cls;
    const char *m = msg ? (*env)->GetStringUTFChars(env, msg, NULL) : NULL;
    pthread_mutex_lock(&s_upd_lock);
    s_upd_state = state;
    s_upd_pct = pct;
    snprintf(s_upd_msg, sizeof s_upd_msg, "%s", m ? m : "");
    pthread_mutex_unlock(&s_upd_lock);
    if (m) (*env)->ReleaseStringUTFChars(env, msg, m);
}

JNIEXPORT jstring JNICALL JFN(version)(JNIEnv *env, jclass cls) {
    (void)cls;
    return (*env)->NewStringUTF(env, VMFD_FW_VERSION);
}
