// Lists over a page: the shopping list (TRADE), each ship's service record (SHIP); and a page of
// their own for your things. The bridge sends them as lines (its sheets.rs; picture kind 14) when asked:
//   S list arg | T title | H heading right | I id state text right | N note
// state: 0 plain, 1 ticked, 2 to tick, 3 opens another list.

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "vmfd_ui_int.h"
#include "vmfd_internal.h"

#ifndef VMFD_LV_BUILTIN_MEM

static lv_obj_t *s_body;
static lv_timer_t *s_t;
static int s_list, s_sel;    // which list, and the row that's open beside it
static int s_arg;            // what it was opened with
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

static void things_pick(int id);
static void open_cb(lv_event_t *e) {
    int id = (int)(intptr_t)lv_event_get_user_data(e);
    if (s_list == LIST_LOOT) things_pick(id);
    else if (s_list == LIST_ROUTE) { ui_sheet_close(); ui_plan_show_route(); }
    else ask(0, id);
}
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

// The rows of a list into `body`; `title` gets its T line.
static void rows(lv_obj_t *body, char *next, char *title, size_t nt) {
    lv_obj_clean(body);
    for (char *l = next; l && *l; l = next) {
        next = strchr(l, '\n');
        if (next) *next++ = 0;
        char *c = l;
        char k = *field(&c);
        if (k == 'T') { snprintf(title, nt, "%s", field(&c)); continue; }
        if (k == 'H') {
            char *a = field(&c), *b = field(&c);
            lv_obj_t *r = line(body, F.body, T->accent, ui_up(a), b);
            lv_obj_set_style_pad_top(r, g_compact ? 4 : 8, 0);
        } else if (k == 'N') {
            lv_obj_t *q = ui_label(body, F.small, T->text, field(&c));
            lv_label_set_long_mode(q, LV_LABEL_LONG_WRAP);
            lv_obj_set_width(q, LV_PCT(98));
        } else if (k == 'I') {
            int id = atoi(field(&c)), st = atoi(field(&c));
            char *a = field(&c), *b = field(&c);
            if (st == 0) { line(body, F.small, T->text, a, b); continue; }
            // Something to press: a tick, or the way into another list.
            lv_obj_t *w = lv_button_create(body);
            lv_obj_remove_style_all(w);
            lv_obj_set_size(w, LV_PCT(98), LV_SIZE_CONTENT);
            lv_obj_set_style_min_height(w, g_compact ? 30 : 40, 0);
            lv_obj_set_style_bg_color(w, C(s_list == LIST_LOOT && id == s_sel ? T->accent : T->panel2), 0);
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
            uint32_t ink = s_list == LIST_LOOT && id == s_sel ? T->on_accent : T->text;
            lv_obj_t *r = line(w, F.small, ink, a, b);
            lv_obj_set_flex_grow(r, 1);
            lv_obj_set_width(r, 1);
            if (st == 1 && s_list == LIST_SHOPPING) lv_obj_set_style_text_decor(lv_obj_get_child(r, 0), LV_TEXT_DECOR_STRIKETHROUGH, 0);
            if (st == 3) ui_label(w, &lv_font_montserrat_14, ink, LV_SYMBOL_RIGHT);
            lv_obj_add_event_cb(w, st == 3 ? open_cb : tick_cb, LV_EVENT_CLICKED, (void *)(intptr_t)id);
        }
    }
}

// The answer as text, past its S line, if it's to `list`; free it after (*keep). *arg: what was asked.
static char *answer(const vmfd_planet_t *pt, int list, int *arg, char **keep) {
    size_t n = (size_t)pt->w * pt->h * 2;
    char *t = malloc(n + 1);
    if (!t) return NULL;
    memcpy(t, pt->px, n);
    t[n] = 0;
    char *c = t, *next = strchr(t, '\n');
    if (next) *next++ = 0;
    if (*field(&c) != 'S' || atoi(field(&c)) != list) { free(t); return NULL; }   // to the one before
    *arg = atoi(field(&c));
    *keep = t;
    return next ? next : t + n;
}

static void fill(const vmfd_planet_t *pt) {
    int arg;
    char *t, title[48] = "", *next = answer(pt, s_list, &arg, &t);
    if (!next) return;
    s_waiting = false;
    int32_t keep = lv_obj_get_scroll_y(s_body);   // the same list again, something ticked: where you were in it
    rows(s_body, next, title, sizeof title);
    lv_obj_update_layout(s_body);
    lv_obj_scroll_to_y(s_body, keep, LV_ANIM_OFF);
    free(t);
}

static void step(lv_timer_t *t) {
    (void)t;
    vmfd_planet_t pt;
    if (vmfd_planet(14, &pt) && pt.gen != s_gen) { s_gen = pt.gen; fill(&pt); }
    if (s_waiting && vmfd_millis() - s_asked_at > 5000 && lv_obj_get_child_count(s_body) <= 1) ask(0, s_arg);
}

static void gone_cb(lv_event_t *e) {
    (void)e;
    if (s_t) lv_timer_delete(s_t);
    s_t = NULL;
    s_body = NULL;
}

void ui_list_open(int list) { ui_list_open_at(list, -1); }
void ui_list_open_at(int list, int arg) {
    static const char *const TITLES[] = {"", "Shopping list", "Your things", "Service record", "Mining laser", "Plan a route"};
    s_arg = arg;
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
    ask(0, arg);
}

// ---- Your things: their page ----------------------------------------------------------------------
// The places on the left, what's at the chosen one on the right; on a narrow screen one at a time.
static lv_obj_t *s_left, *s_right, *s_head, *s_back;
static bool s_narrow, s_deep;
static uint32_t s_pgen, s_hash[2], s_poll_at, s_ask_at2;
static int s_owed;             // 0 nothing asked, 1 the places, 2 the things there

static void things_ask(int what) {
    vmfd_send_list(LIST_LOOT, 0, (int16_t)(what == 1 ? -1 : s_sel));
    s_owed = what;
    s_ask_at2 = vmfd_millis();
}
static void things_show(void) {
    if (!s_narrow) return;
    if (s_deep) { lv_obj_add_flag(s_left, LV_OBJ_FLAG_HIDDEN); lv_obj_remove_flag(lv_obj_get_parent(s_right), LV_OBJ_FLAG_HIDDEN); }
    else { lv_obj_remove_flag(s_left, LV_OBJ_FLAG_HIDDEN); lv_obj_add_flag(lv_obj_get_parent(s_right), LV_OBJ_FLAG_HIDDEN); }
}
static void things_pick(int id) {
    s_sel = id;
    s_deep = true;
    s_hash[0] = s_hash[1] = 0;     // both drawn again: the row lit, and its things
    lv_obj_clean(s_right);         // not the last one's things under this one's name
    ui_set_text(s_head, "");
    things_show();
    things_ask(2);
}
static void things_back_cb(lv_event_t *e) {
    (void)e;
    s_deep = false;
    s_sel = 0;
    s_hash[0] = 0;
    things_show();
    things_ask(1);
}
static lv_obj_t *pane(lv_obj_t *parent) {
    lv_obj_t *b = ui_box(parent);
    lv_obj_set_flex_flow(b, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(b, g_compact ? 4 : 6, 0);
    lv_obj_add_flag(b, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(b, LV_DIR_VER);
    return b;
}
static void things_note(const char *t) {
    lv_obj_clean(s_left);
    lv_obj_t *l = ui_label(s_left, F.body, T->text, t);
    lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(l, LV_PCT(98));
}

void loot_build(lv_obj_t *content) {
    lv_obj_update_layout(content);
    int cw = lv_obj_get_content_width(content);
    s_list = LIST_LOOT;
    s_narrow = cw < 420;
    lv_obj_t *row = ui_box(content);
    lv_obj_set_size(row, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(row, UI_PAD * 2, 0);
    s_left = pane(row);
    lv_obj_set_size(s_left, s_narrow ? LV_PCT(100) : LV_PCT(42), LV_PCT(100));
    lv_obj_t *col = ui_col(row, g_compact ? 4 : 6);
    lv_obj_set_height(col, LV_PCT(100));
    if (s_narrow) lv_obj_set_width(col, LV_PCT(100));
    else { lv_obj_set_flex_grow(col, 1); lv_obj_set_width(col, 1); }
    lv_obj_t *h = ui_row(col, 8);
    s_back = NULL;
    if (s_narrow) {
        s_back = ui_nav_btn(h, LV_SYMBOL_LEFT "  Loot", things_back_cb, NULL, false);
        lv_obj_set_size(s_back, g_compact ? 74 : 100, g_compact ? 26 : 34);
    }
    s_head = ui_label(h, F.value, T->text, "");
    lv_label_set_long_mode(s_head, LV_LABEL_LONG_DOT);
    lv_obj_set_flex_grow(s_head, 1);
    lv_obj_set_width(s_head, 1);
    lv_obj_set_height(s_head, lv_font_get_line_height(F.value));
    s_right = pane(col);
    lv_obj_set_width(s_right, LV_PCT(100));
    lv_obj_set_style_pad_right(s_right, g_compact ? 4 : 8, 0);
    lv_obj_set_flex_grow(s_right, 1);
    lv_obj_set_height(s_right, 1);
    things_note(vmfd_link() == VMFD_LINK_NO_BRIDGE ? "This page comes from the StarScreen app." : "Asking the StarScreen app...");
    s_hash[0] = s_hash[1] = 0;
    s_pgen = 0;                // what was here last shows at once, then the news
    s_poll_at = 0;
    s_owed = 0;
    things_show();
}

void loot_update(void) {
    uint32_t now = vmfd_millis();
    vmfd_planet_t pt;
    s_list = LIST_LOOT;
    if (vmfd_planet(14, &pt) && pt.gen != s_pgen) {
        s_pgen = pt.gen;
        int arg = 0;
        char *t, title[48] = "", *next = answer(&pt, LIST_LOOT, &arg, &t);
        if (next) {
            uint32_t h = 2166136261u;
            for (const char *c = next; *c; c++) h = (h ^ (uint8_t)*c) * 16777619u;
            h |= 1;
            int side = arg < 0 ? 0 : 1;
            if (side == 1 && arg != s_sel) h = s_hash[1];   // to a row left since
            if (h != s_hash[side]) {                         // only what changed is drawn again
                s_hash[side] = h;
                lv_obj_t *b = side ? s_right : s_left;
                if (!side && !s_sel && !s_narrow) {
                    // Opens on the first: what you looted.
                    int first = 0;
                    const char *i = strstr(next, "I\t");
                    if (i && sscanf(i, "I\t%d", &first) == 1) s_sel = first;
                }
                int32_t keep = lv_obj_get_scroll_y(b);
                static int s_was;
                rows(b, next, title, sizeof title);
                lv_obj_update_layout(b);
                lv_obj_scroll_to_y(b, side && s_was != arg ? 0 : keep, LV_ANIM_OFF);
                if (side) { s_was = arg; ui_set_text(s_head, ui_up(title)); }
            }
            free(t);
            if (s_owed == (side ? 2 : 1)) s_owed = 0;
            if (!side && s_sel) things_ask(2);
        }
    }
    if (vmfd_link() == VMFD_LINK_NO_BRIDGE) return;
    // Fresh when the page comes up, then every ten seconds; again when an answer got lost.
    if (!s_poll_at || now - s_poll_at > 10000) { s_poll_at = now | 1; things_ask(1); }
    else if (s_owed && now - s_ask_at2 > 4000) things_ask(s_owed);
}

void ui_list_cb(lv_event_t *e) { ui_list_open((int)(intptr_t)lv_event_get_user_data(e)); }

#else   // the CYDs take no lists

void loot_build(lv_obj_t *content) { (void)content; }
void loot_update(void) {}

#endif
