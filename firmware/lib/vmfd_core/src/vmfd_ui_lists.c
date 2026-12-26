// Lists over a page: the shopping list (TRADE), your things (VIT), each ship's service record
// (SHIP). The bridge sends them as lines (its sheets.rs; picture kind 14) when asked:
//   S list | T title | H heading right | I id state text right | N note
// state: 0 plain, 1 ticked, 2 to tick, 3 opens another list.

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "vmfd_ui_int.h"
#include "vmfd_internal.h"

#ifndef VMFD_LV_BUILTIN_MEM

static lv_obj_t *s_body;
static lv_timer_t *s_t;
static int s_list;
static uint32_t s_gen, s_asked_at;
static bool s_waiting;

static void ask(int op, int arg) {
    vmfd_send_list((uint8_t)s_list, (uint8_t)op, (int16_t)arg);
    s_asked_at = vmfd_millis();
    s_waiting = true;
}

static char *field(char **c) {
    char *f = *c;
    if (!f) return (char *)"";
    char *t = strchr(f, '\t');
    if (t) { *t = 0; *c = t + 1; } else *c = NULL;
    return f;
}

static void open_cb(lv_event_t *e) { ask(0, (int)(intptr_t)lv_event_get_user_data(e)); }
static void tick_cb(lv_event_t *e) { ask(1, (int)(intptr_t)lv_event_get_user_data(e)); }

static lv_obj_t *line(lv_obj_t *parent, const lv_font_t *f, uint32_t color, const char *left, const char *right) {
    lv_obj_t *r = ui_row(parent, 8);
    lv_obj_t *a = ui_label(r, f, color, left);
    lv_label_set_long_mode(a, LV_LABEL_LONG_WRAP);
    lv_obj_set_flex_grow(a, 1);
    lv_obj_set_width(a, 1);
    if (right && *right) {
        // Never more than half the row, so what it is always shows.
        lv_obj_t *b = ui_label(r, f, color, right);
        lv_label_set_long_mode(b, LV_LABEL_LONG_WRAP);
        lv_obj_set_style_max_width(b, LV_PCT(50), 0);
        lv_obj_set_style_text_align(b, LV_TEXT_ALIGN_RIGHT, 0);
    }
    return r;
}

static void fill(const vmfd_planet_t *pt) {
    size_t n = (size_t)pt->w * pt->h * 2;
    char *t = malloc(n + 1);
    if (!t) return;
    memcpy(t, pt->px, n);
    t[n] = 0;
    char *c = t, *next = strchr(t, '\n');
    if (next) *next++ = 0;
    if (*field(&c) != 'S' || atoi(field(&c)) != s_list) { free(t); return; }   // an answer to the one before
    s_waiting = false;
    int32_t keep = lv_obj_get_scroll_y(s_body);
    static char s_title[48];
    char title[48] = "";
    lv_obj_clean(s_body);
    int opens = 0;
    for (char *l = next; l && *l; l = next) {
        next = strchr(l, '\n');
        if (next) *next++ = 0;
        c = l;
        char k = *field(&c);
        if (k == 'T') { snprintf(title, sizeof title, "%s", field(&c)); continue; }
        if (k == 'H') {
            char *a = field(&c), *b = field(&c);
            lv_obj_t *r = line(s_body, F.body, T->accent, ui_up(a), b);
            lv_obj_set_style_pad_top(r, g_compact ? 4 : 8, 0);
        } else if (k == 'N') {
            lv_obj_t *q = ui_label(s_body, F.small, T->text, field(&c));
            lv_label_set_long_mode(q, LV_LABEL_LONG_WRAP);
            lv_obj_set_width(q, LV_PCT(98));
        } else if (k == 'I') {
            int id = atoi(field(&c)), st = atoi(field(&c));
            char *a = field(&c), *b = field(&c);
            if (st == 0) { line(s_body, F.small, T->text, a, b); continue; }
            // Something to press: a tick, or the way into another list.
            if (st == 3 && id < 0) opens = 1;
            lv_obj_t *w = lv_button_create(s_body);
            lv_obj_remove_style_all(w);
            lv_obj_set_size(w, LV_PCT(98), LV_SIZE_CONTENT);
            lv_obj_set_style_min_height(w, g_compact ? 30 : 40, 0);
            lv_obj_set_style_bg_color(w, C(T->panel2), 0);
            lv_obj_set_style_bg_opa(w, LV_OPA_COVER, 0);
            lv_obj_set_style_radius(w, T->radius > 8 ? 8 : T->radius, 0);
            lv_obj_set_style_pad_hor(w, 8, 0);
            lv_obj_set_style_pad_ver(w, g_compact ? 5 : 8, 0);
            lv_obj_set_flex_flow(w, LV_FLEX_FLOW_ROW);
            lv_obj_set_flex_align(w, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
            lv_obj_set_style_pad_column(w, 8, 0);
            if (st != 3) {
                int q = g_compact ? 16 : 20;
                lv_obj_t *box = ui_box(w);
                lv_obj_set_size(box, q, q);
                lv_obj_set_style_border_width(box, 2, 0);
                lv_obj_set_style_border_color(box, C(st == 1 ? T->ok : T->text), 0);
                lv_obj_set_style_radius(box, 3, 0);
                if (st == 1) lv_obj_center(ui_label(box, &lv_font_montserrat_12, T->ok, LV_SYMBOL_OK));
            }
            lv_obj_t *r = line(w, F.small, T->text, a, b);
            lv_obj_set_flex_grow(r, 1);
            lv_obj_set_width(r, 1);
            if (st == 1) lv_obj_set_style_text_decor(lv_obj_get_child(r, 0), LV_TEXT_DECOR_STRIKETHROUGH, 0);
            if (st == 3) ui_label(w, &lv_font_montserrat_14, T->text, id < 0 ? LV_SYMBOL_LEFT : LV_SYMBOL_RIGHT);
            lv_obj_add_event_cb(w, st == 3 ? open_cb : tick_cb, LV_EVENT_CLICKED, (void *)(intptr_t)id);
        }
    }
    // The same list again (something ticked): where you were in it.
    static int s_deep;
    if (!strcmp(title, s_title) && s_deep == opens) {
        lv_obj_update_layout(s_body);
        lv_obj_scroll_to_y(s_body, keep, LV_ANIM_OFF);
    } else lv_obj_scroll_to_y(s_body, 0, LV_ANIM_OFF);
    s_deep = opens;
    snprintf(s_title, sizeof s_title, "%s", title);
    free(t);
}

static void step(lv_timer_t *t) {
    (void)t;
    vmfd_planet_t pt;
    if (vmfd_planet(14, &pt) && pt.gen != s_gen) { s_gen = pt.gen; fill(&pt); }
    if (s_waiting && vmfd_millis() - s_asked_at > 5000 && lv_obj_get_child_count(s_body) <= 1) ask(0, -1);
}

static void gone_cb(lv_event_t *e) {
    (void)e;
    if (s_t) lv_timer_delete(s_t);
    s_t = NULL;
    s_body = NULL;
}

void ui_list_open(int list) {
    static const char *const TITLES[] = {"", "Shopping list", "Your things", "Service record"};
    s_body = ui_sheet_open(TITLES[list]);
    s_list = list;
    vmfd_planet_t pt;
    s_gen = vmfd_planet(14, &pt) ? pt.gen : 0;   // not the answer from last time
    lv_obj_set_flex_flow(s_body, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(s_body, g_compact ? 4 : 6, 0);
    lv_obj_add_flag(s_body, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(s_body, LV_DIR_VER);
    lv_obj_add_event_cb(s_body, gone_cb, LV_EVENT_DELETE, NULL);
    lv_obj_t *l = ui_label(s_body, F.body, T->text, vmfd_link() == VMFD_LINK_NO_BRIDGE ? "This list comes from the StarScreen app." : "Asking the StarScreen app...");
    lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(l, LV_PCT(98));
    if (s_t) lv_timer_delete(s_t);
    s_t = lv_timer_create(step, 60, NULL);
    ask(0, -1);
}

void ui_list_cb(lv_event_t *e) { ui_list_open((int)(intptr_t)lv_event_get_user_data(e)); }

#endif
