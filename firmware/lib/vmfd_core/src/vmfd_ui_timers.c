// TIMERS: everything you're waiting on in one list, soonest first (the contract's clock, refinery
// orders, your own timers), and the Executive Hangar: its five lights, when it opens or closes, and
// its next openings. All from fields, so the small panels have it too.

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "vmfd_ui_int.h"
#include "vmfd_internal.h"

#define ROWS 8

static lv_obj_t *s_content, *s_list, *s_none, *s_more;
static struct { lv_obj_t *box, *name, *sub, *left; int timer; } R[ROWS];
static lv_obj_t *s_light[5], *s_state, *s_big, *s_cap, *s_next, *s_set;
static int s_end;                  // the timer tapped once: the next tap ends it
static uint32_t s_end_at;

typedef struct { char name[64], sub[48]; long secs; int timer; } wait_t;   // secs 0: ready; timer -1: not one of yours

static void clock_text(char *b, size_t n, long s) {
    if (s < 0) s = 0;
    if (s >= 3600) snprintf(b, n, "%ld:%02ld:%02ld", s / 3600, s / 60 % 60, s % 60);
    else snprintf(b, n, "%ld:%02ld", s / 60, s % 60);
}

static int by_time(const void *a, const void *b) {
    long x = ((const wait_t *)a)->secs, y = ((const wait_t *)b)->secs;
    return x < y ? -1 : x > y;
}

// All there is to wait for, soonest first.
static int gather(wait_t *w) {
    int n = 0;
    int64_t ends, now;
    const char *t = vmfd_get_s(VF_CONTRACT_TITLE);
    if (vmfd_b(VF_HAS_CONTRACT) && vmfd_get_l(VF_CONTRACT_ENDS_MS, &ends) && vmfd_get_l(VF_GAME_TIME_MS, &now) && ends > now) {
        snprintf(w[n].name, sizeof w[n].name, "%s", t && *t ? t : "Contract");
        snprintf(w[n].sub, sizeof w[n].sub, "Contract runs out");
        w[n].secs = (long)((ends - now) / 1000);
        w[n++].timer = -1;
    }
    for (int i = 0; i < 4; i++) {
        const char *r = vmfd_get_s((uint16_t)(VF_REF0 + i));   // "station|ores|seconds" (-1: ready)
        if (!r || !*r) continue;
        const char *a = strchr(r, '|'), *b = a ? strchr(a + 1, '|') : NULL;
        if (!b) continue;
        snprintf(w[n].name, sizeof w[n].name, "%.*s", (int)(a - r), r);
        snprintf(w[n].sub, sizeof w[n].sub, "Refinery%s%.*s", b - a > 1 ? ": " : "", (int)(b - a - 1), a + 1);
        long s = atol(b + 1);
        w[n].secs = s < 0 ? 0 : s;
        w[n++].timer = -1;
    }
    for (int i = 0; i < 3 && n < ROWS; i++) {
        const char *s = vmfd_get_s((uint16_t)(VF_TMR_1 + i));  // "Name 1:04:32"
        const char *sp = s ? strrchr(s, ' ') : NULL;
        if (!sp) continue;
        long v = 0, part = 0;
        for (const char *c = sp + 1; *c; c++) {
            if (*c == ':') { v = (v + part) * 60; part = 0; }
            else if (*c >= '0' && *c <= '9') part = part * 10 + (*c - '0');
        }
        snprintf(w[n].name, sizeof w[n].name, "%.*s", (int)(sp - s), s);
        snprintf(w[n].sub, sizeof w[n].sub, "Timer");
        w[n].secs = v + part;
        w[n++].timer = i;
    }
    qsort(w, (size_t)n, sizeof *w, by_time);
    return n;
}

static void row_cb(lv_event_t *e) {
    int i = R[(int)(intptr_t)lv_event_get_user_data(e)].timer;
    if (i < 0) return;
    uint32_t now = vmfd_millis();
    if (s_end != i + 1 || now - s_end_at > 4000) {
        s_end = i + 1;
        s_end_at = now;
        ui_toast("Tap again to end this timer", SEV_CAUTION);
        return;
    }
    s_end = 0;
    vmfd_send_timer(6, (int16_t)i);
}

static lv_obj_t *sheet_btn(lv_obj_t *b, const char *t, lv_event_cb_t cb, int v, int pct) {
    lv_obj_t *k = ui_nav_btn(b, t, cb, (void *)(intptr_t)v, false);
    lv_obj_set_size(k, LV_PCT(pct), g_compact ? 30 : 42);
    return k;
}
static lv_obj_t *sheet(const char *title) {
    lv_obj_t *b = ui_sheet_open(title);
    lv_obj_set_flex_flow(b, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_row(b, g_compact ? 4 : 8, 0);
    lv_obj_set_style_pad_column(b, 0, 0);
    lv_obj_set_flex_align(b, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_add_flag(b, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(b, LV_DIR_VER);
    return b;
}

static void add_cb(lv_event_t *e) {
    vmfd_send_timer(5, (int16_t)(intptr_t)lv_event_get_user_data(e));
    ui_sheet_close();
}
static void new_cb(lv_event_t *e) {
    (void)e;
    lv_obj_t *b = sheet("New timer");
    static const int M[] = {5, 10, 15, 20, 30, 45, 60, 90, 120};
    for (int i = 0; i < 9; i++) {
        char t[16];
        if (M[i] < 60) snprintf(t, sizeof t, "%d min", M[i]);
        else if (M[i] % 60) snprintf(t, sizeof t, "%d h %d min", M[i] / 60, M[i] % 60);
        else snprintf(t, sizeof t, "%d h", M[i] / 60);
        sheet_btn(b, t, add_cb, M[i], 32);
    }
}

static void lights_pick(lv_event_t *e) {
    int v = (int)(intptr_t)lv_event_get_user_data(e);
    vmfd_send_timer((uint8_t)(v / 10), (int16_t)(v % 10));
    ui_toast(v / 10 == 4 ? "Hangar clock cleared" : "Hangar clock set", SEV_GOOD);
    ui_sheet_close();
}
static void lights_say(lv_obj_t *b, const char *t) {
    lv_obj_t *l = ui_label(b, F.body, T->text, t);
    lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(l, LV_PCT(100));
}
static void lights_cb(lv_event_t *e) {
    (void)e;
    lv_obj_t *b = sheet("Set the hangar's clock");
    lights_say(b, "Watch the five lights by the hangar door. When one changes, press what it did.");
    static const char *const N[5] = {"1st", "2nd", "3rd", "4th", "5th"};
    sheet_btn(b, "All five turned red", lights_pick, 10, 100);
    lights_say(b, "Turned green (it's closed, charging):");
    for (int i = 0; i < 5; i++) sheet_btn(b, N[i], lights_pick, 21 + i, 19);
    lights_say(b, "Went out (it's open):");
    for (int i = 0; i < 5; i++) sheet_btn(b, N[i], lights_pick, 31 + i, 19);
    if (vmfd_i(VF_TMR_EXEC_STATE, 0)) sheet_btn(b, "Forget the clock", lights_pick, 40, 100);
}

static void hangar_build(lv_obj_t *p) {
    lv_obj_set_flex_flow(p, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(p, g_compact ? 3 : 8, 0);
    lv_obj_set_flex_align(p, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_t *r = ui_row(p, g_compact ? 8 : 14);
    lv_obj_set_width(r, LV_PCT(100));
    lv_obj_set_flex_align(r, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_update_layout(p);
    int d = (lv_obj_get_content_width(p) - 4 * (g_compact ? 8 : 14)) / 5, most = g_compact ? 26 : 44;
    if (d > most) d = most;
    if (d < 12) d = 12;
    for (int i = 0; i < 5; i++) {
        s_light[i] = ui_box(r);
        lv_obj_set_size(s_light[i], d, d);
        lv_obj_set_style_radius(s_light[i], LV_RADIUS_CIRCLE, 0);
        lv_obj_set_style_border_width(s_light[i], 2, 0);
        lv_obj_set_style_bg_opa(s_light[i], LV_OPA_COVER, 0);
    }
    s_state = ui_label(p, F.value, T->text, "");
    s_big = ui_label(p, g_compact ? F.big : F.huge, T->text, "");
    s_cap = ui_label(p, F.small, T->text, "");
    s_next = ui_label(p, F.small, T->text, "");
    lv_obj_t *wrap[2] = {s_cap, s_next};
    for (int i = 0; i < 2; i++) {
        lv_label_set_long_mode(wrap[i], LV_LABEL_LONG_WRAP);
        lv_obj_set_width(wrap[i], LV_PCT(100));
        lv_obj_set_style_text_align(wrap[i], LV_TEXT_ALIGN_CENTER, 0);
    }
    s_set = ui_nav_btn(p, "Set by the lights", lights_cb, NULL, false);
    lv_obj_set_size(s_set, LV_PCT(90), g_compact ? 28 : 38);
}

void timers_build(lv_obj_t *content, lv_obj_t *rail) {
    s_content = content;
    s_end = 0;
    lv_obj_update_layout(content);
    int cw = lv_obj_get_content_width(content);
    bool narrow = cw < 420;
    lv_obj_t *root = ui_box(content);
    lv_obj_set_size(root, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(root, narrow ? LV_FLEX_FLOW_COLUMN : LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(root, UI_PAD, 0);
    lv_obj_set_style_pad_row(root, UI_PAD, 0);
    if (narrow) {
        lv_obj_add_flag(root, LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_set_scroll_dir(root, LV_DIR_VER);
    }
    lv_obj_t *lp = ui_panel(root, "waiting on"), *lo = lv_obj_get_parent(lp);
    lv_obj_t *hp = ui_panel(root, "executive hangar"), *ho = lv_obj_get_parent(hp);
    if (narrow) {
        lv_obj_set_width(lo, LV_PCT(100));
        lv_obj_set_width(ho, LV_PCT(100));
        lv_obj_set_height(lo, LV_SIZE_CONTENT);
        lv_obj_set_height(ho, LV_SIZE_CONTENT);
        lv_obj_set_height(lp, LV_SIZE_CONTENT);
        lv_obj_set_height(hp, LV_SIZE_CONTENT);
        lv_obj_set_flex_grow(lp, 0);
        lv_obj_set_flex_grow(hp, 0);
    } else {
        lv_obj_set_height(lo, LV_PCT(100));
        lv_obj_set_height(ho, LV_PCT(100));
        lv_obj_set_width(lo, 1);
        lv_obj_set_width(ho, 1);
        lv_obj_set_flex_grow(lo, 5);
        lv_obj_set_flex_grow(ho, 4);
        lv_obj_add_flag(lp, LV_OBJ_FLAG_SCROLLABLE);
        lv_obj_set_scroll_dir(lp, LV_DIR_VER);
    }
    s_list = lp;
    lv_obj_set_flex_flow(lp, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(lp, g_compact ? 3 : 6, 0);
    for (int i = 0; i < ROWS; i++) {
        lv_obj_t *b = lv_button_create(lp);
        lv_obj_remove_style_all(b);
        lv_obj_set_size(b, LV_PCT(100), LV_SIZE_CONTENT);
        lv_obj_set_style_bg_color(b, C(T->panel2), 0);
        lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
        lv_obj_set_style_radius(b, T->radius > 8 ? 8 : T->radius, 0);
        lv_obj_set_style_pad_hor(b, 8, 0);
        lv_obj_set_style_pad_ver(b, g_compact ? 3 : 6, 0);
        lv_obj_set_style_pad_column(b, 8, 0);
        lv_obj_set_flex_flow(b, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(b, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_add_event_cb(b, row_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
        lv_obj_t *c = ui_col(b, 1);
        lv_obj_set_flex_grow(c, 1);
        lv_obj_set_width(c, 1);
        R[i].box = b;
        R[i].name = ui_label(c, F.body, T->text, "");
        R[i].sub = ui_label(c, F.small, T->text, "");
        lv_obj_t *two[2] = {R[i].name, R[i].sub};
        for (int k = 0; k < 2; k++) {
            lv_label_set_long_mode(two[k], LV_LABEL_LONG_DOT);
            lv_obj_set_size(two[k], LV_PCT(100), lv_font_get_line_height(k ? F.small : F.body));
        }
        R[i].left = ui_label(b, g_compact ? F.body : F.value, T->text, "");
        R[i].timer = -1;
        lv_obj_add_flag(b, LV_OBJ_FLAG_HIDDEN);
    }
    s_more = ui_label(lp, F.small, T->text, "");
    s_none = ui_label(lp, F.body, T->text, "Nothing to wait for. Contracts with a time limit, refinery orders and your timers show here.");
    lv_label_set_long_mode(s_none, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(s_none, LV_PCT(100));
    hangar_build(hp);
    ui_nav_btn(rail, "New timer", new_cb, NULL, false);
}

static void shown(lv_obj_t *o, bool on) {
    if (on) lv_obj_remove_flag(o, LV_OBJ_FLAG_HIDDEN);
    else lv_obj_add_flag(o, LV_OBJ_FLAG_HIDDEN);
}

void timers_update(void) {
    if (!s_content || !lv_obj_is_valid(s_list)) return;
    wait_t w[ROWS + 1];
    int n = gather(w);
    char b[128];
    for (int i = 0; i < ROWS; i++) {
        shown(R[i].box, i < n);
        if (i >= n) continue;
        R[i].timer = w[i].timer;
        ui_set_text(R[i].name, w[i].name);
        ui_set_text(R[i].sub, w[i].sub);
        if (w[i].secs > 0) clock_text(b, sizeof b, w[i].secs);
        else snprintf(b, sizeof b, "%s", ui_up("Ready"));
        ui_set_text(R[i].left, b);
        ui_set_color(R[i].left, w[i].secs <= 0 ? T->ok : w[i].secs < 300 ? T->caution : T->text);
    }
    shown(s_none, n == 0);
    int more = vmfd_i(VF_TMR_MORE, 0);
    shown(s_more, more > 0);
    snprintf(b, sizeof b, "And %d more timer%s", more, more == 1 ? "" : "s");
    ui_set_text(s_more, b);

    int st = vmfd_i(VF_TMR_EXEC_STATE, 0), green = vmfd_i(VF_TMR_EXEC_GREEN, 0);
    for (int i = 0; i < 5; i++) {
        // Charging: green one by one, the rest red. Open: they go out one by one.
        // (Their own colours in every theme: you're matching them to the ones on the wall.)
        bool lit = st && i < green, red = st == 1 && i >= green;
        uint32_t c = lit ? 0x2FC75A : red ? 0xE5383B : T->panel2;
        lv_obj_set_style_bg_color(s_light[i], C(c), 0);
        lv_obj_set_style_border_color(s_light[i], C(lit || red ? c : T->text), 0);
        lv_obj_set_style_border_opa(s_light[i], lit || red ? LV_OPA_COVER : LV_OPA_50, 0);
    }
    ui_set_text(s_state, ui_up(st == 0 ? "Not set" : st == 2 ? "Open" : "Closed"));
    ui_set_color(s_state, st == 2 ? T->ok : st ? T->warning : T->text);
    shown(s_big, st != 0);
    shown(s_next, st != 0);
    if (!st) {
        ui_set_text(s_cap, "The game doesn't say where the hangar is in its cycle. Set it once by its lights, and it counts from there.");
        return;
    }
    clock_text(b, sizeof b, vmfd_i(VF_TMR_EXEC_LEFT, 0));
    ui_set_text(s_big, b);
    char c[24];
    clock_text(c, sizeof c, vmfd_i(VF_TMR_EXEC_LIGHT, 0));
    snprintf(b, sizeof b, "%s. Next light %s", st == 2 ? "until it closes" : "until it opens", c);
    ui_set_text(s_cap, b);
    const char *nx = vmfd_get_s(VF_TMR_EXEC_NEXT);
    snprintf(b, sizeof b, "%s", nx ? nx : "");
    char t[128];
    size_t k = (size_t)snprintf(t, sizeof t, "Next openings\n");
    for (const char *p = b; *p && k < sizeof t - 1; p++) t[k++] = *p == '|' ? '\n' : *p;
    t[k] = 0;
    ui_set_text(s_next, t);
}
