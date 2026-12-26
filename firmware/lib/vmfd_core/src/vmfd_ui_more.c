// Pages for combat, the tracked mission, trade, the wing and the flight recorder.
// A 4 MB board has just 3 MB for all of this: the code that lays pages out is built small there
// (the drawing in vmfd_ui.c and vmfd_ui_planet.c stays fast).
#ifdef VMFD_TIGHT_FLASH
#pragma GCC optimize("Os")
#endif
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "vmfd_ui_int.h"
#include "vmfd_line.h"

// ---- Small helpers ----------------------------------------------------------------------------------

#define FMAX 10
#define FLEN 48
// Splits "a|b|c" into fields. Returns the count.
static int split(const char *s, char out[FMAX][FLEN]) {
    int n = 0;
    if (!s) return 0;
    while (n < FMAX) {
        const char *bar = strchr(s, '|');
        size_t len = bar ? (size_t)(bar - s) : strlen(s);
        if (len >= FLEN) len = FLEN - 1;
        memcpy(out[n], s, len);
        out[n][len] = 0;
        n++;
        if (!bar) break;
        s = bar + 1;
    }
    return n;
}

static void show(lv_obj_t *o, bool on) {
    if (!o) return;
    if (on) lv_obj_remove_flag(o, LV_OBJ_FLAG_HIDDEN);
    else lv_obj_add_flag(o, LV_OBJ_FLAG_HIDDEN);
}

static lv_obj_t *s_content, *s_rail;

static lv_obj_t *columns(lv_obj_t *parent, int gap) {
    lv_obj_t *row = ui_box(parent);
    lv_obj_set_size(row, LV_PCT(100), LV_PCT(100));
    if (ui_portrait()) {
        // A tall screen: the columns one above another, each the full width (ui_portrait_fix).
        lv_obj_set_flex_flow(row, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_style_pad_row(row, gap, 0);
        lv_obj_add_flag(row, LV_OBJ_FLAG_USER_1);
    } else {
        lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
        lv_obj_set_style_pad_column(row, gap, 0);
    }
    return row;
}

static lv_obj_t *stack(lv_obj_t *parent, int grow) {
    lv_obj_t *c = ui_box(parent);
    lv_obj_set_height(c, LV_PCT(100));
    lv_obj_set_flex_grow(c, grow);
    lv_obj_set_width(c, 1);
    lv_obj_set_flex_flow(c, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(c, UI_PAD, 0);
    return c;
}

// A themed panel that grows in its row (or column) and lays its content out in a column.
static lv_obj_t *panel(lv_obj_t *parent, const char *title, int grow, bool in_column) {
    lv_obj_t *c = ui_panel(parent, title);
    lv_obj_t *p = lv_obj_get_parent(c);
    if (in_column) {
        lv_obj_set_width(p, LV_PCT(100));
        lv_obj_set_height(p, 1);
    } else {
        lv_obj_set_height(p, LV_PCT(100));
        lv_obj_set_width(p, 1);
    }
    lv_obj_set_flex_grow(p, grow);
    lv_obj_set_flex_flow(c, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(c, g_compact ? 2 : 4, 0);
    return c;
}

static lv_obj_t *wrap_label(lv_obj_t *parent, const lv_font_t *f, uint32_t col, const char *t) {
    lv_obj_t *l = ui_label(parent, f, col, t);
    lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
    lv_obj_set_width(l, LV_PCT(100));
    return l;
}

// One line that ends in an ellipsis: LVGL only cuts a label short when its height is fixed.
// A heading in the first of its forms that fits its column ("Wanted", then "Want"). Before the
// page is laid out, the first.
static void text_fit(lv_obj_t *l, const char *const *forms, int n) {
    int w = lv_obj_get_content_width(l);
    const lv_font_t *f = lv_obj_get_style_text_font(l, 0);
    int ls = lv_obj_get_style_text_letter_space(l, 0);
    for (int i = 0; i < n; i++) {
        const char *t = ui_up(forms[i]);
        lv_point_t sz;
        lv_text_get_size(&sz, t, f, ls, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
        if (w <= 0 || sz.x <= w || i == n - 1) { ui_set_text(l, t); return; }
    }
}

static void one_line(lv_obj_t *l) {
    lv_label_set_long_mode(l, LV_LABEL_LONG_DOT);
    lv_obj_set_height(l, lv_font_get_line_height(lv_obj_get_style_text_font(l, 0)));
}

static lv_obj_t *line_label(lv_obj_t *parent, const lv_font_t *f, uint32_t col, const char *t) {
    lv_obj_t *l = ui_label(parent, f, col, t);
    lv_obj_set_width(l, LV_PCT(100));
    one_line(l);
    return l;
}

// A two-part row: name on the left, value on the right.
static lv_obj_t *kv(lv_obj_t *parent, const lv_font_t *f, lv_obj_t **value) {
    lv_obj_t *r = ui_box(parent);
    lv_obj_set_size(r, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(r, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(r, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(r, 6, 0);
    lv_obj_t *k = ui_label(r, f, T->dim, "");
    lv_obj_set_flex_grow(k, 1);
    lv_obj_set_width(k, 1);
    one_line(k);
    *value = ui_label(r, f, T->text, "");
    return k;
}

static void small_btn_style(lv_obj_t *b, int w, int h) {
    lv_obj_set_size(b, w, h);
}

static lv_obj_t *cmd_btn(lv_obj_t *parent, const char *text, lv_event_cb_t cb, void *user, int w, int h) {
    lv_obj_t *b = ui_nav_btn(parent, text, cb, user, false);
    small_btn_style(b, w, h);
    return b;
}

// Hides the children of a column that would run past its bottom edge (call after layout).
static void hide_overflow(lv_obj_t *col) {
    lv_obj_update_layout(col);
    lv_area_t a;
    lv_obj_get_content_coords(col, &a);
    for (uint32_t i = 0; i < lv_obj_get_child_count(col); i++) {
        lv_obj_t *c = lv_obj_get_child(col, (int32_t)i);
        lv_area_t ca;
        lv_obj_get_coords(c, &ca);
        if (ca.y2 > a.y2 + 1) lv_obj_add_flag(c, LV_OBJ_FLAG_HIDDEN);
    }
}

static float fclamp(float v, float a, float b) { return v < a ? a : v > b ? b : v; }

// ---- Threat history (kept whatever page is on screen) ------------------------------------------------

#define HIST 120   // two samples a second: one minute
static int8_t s_h_shield[HIST], s_h_hull[HIST];   // 0..100, -1 unknown
static uint8_t s_h_mark[HIST];                     // bit 0 hit, bit 1 missile
static int s_h_head;
static uint32_t s_h_last;
static int32_t s_h_hitseq = -1;
static uint32_t s_h_gen;   // changes with each sample

void more_tick(void) {
    uint32_t now = vmfd_millis();
    if (now - s_h_last < 500) return;
    s_h_last = now;
    bool veh = vmfd_b(VF_VEH_PRESENT) && vmfd_link() == VMFD_LINK_LIVE;
    float sh = vmfd_f(VF_SHIELD_LEVEL, -1), hu = vmfd_f(VF_HULL, -1);
    int32_t hs = vmfd_i(VF_HIT_SEQ, 0);
    int m = vmfd_i(VF_ANN_MISL, 1);
    uint8_t mark = 0;
    if (s_h_hitseq >= 0 && hs != s_h_hitseq) mark |= 1;
    if (m >= 3) mark |= 2;
    s_h_hitseq = hs;
    s_h_head = (s_h_head + 1) % HIST;
    s_h_shield[s_h_head] = (int8_t)(veh && sh >= 0 ? (int)(sh * 100) : -1);
    s_h_hull[s_h_head] = (int8_t)(veh && hu >= 0 ? (int)(hu * 100) : -1);
    s_h_mark[s_h_head] = veh ? mark : 0;
    s_h_gen++;
}

static void timeline_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    if (w < 10 || h < 8) return;
    lv_draw_line_dsc_t l;
    lv_draw_line_dsc_init(&l);
    // Grid: 50 % line.
    l.color = C(T->line);
    l.opa = LV_OPA_50;
    l.width = 1;
    l.p1.x = a.x1; l.p2.x = a.x2;
    l.p1.y = l.p2.y = a.y1 + h / 2;
    lv_draw_line(layer, &l);
    // Marks first, then the two traces.
    for (int i = 0; i < HIST; i++) {
        int idx = (s_h_head + 1 + i) % HIST;
        int x = a.x1 + i * (w - 1) / (HIST - 1);
        if (s_h_mark[idx]) {
            lv_draw_rect_dsc_t r;
            lv_draw_rect_dsc_init(&r);
            r.bg_color = C((s_h_mark[idx] & 2) ? T->caution : T->warning);
            r.bg_opa = LV_OPA_70;
            lv_area_t m = {x - 1, (s_h_mark[idx] & 1) ? a.y1 : a.y2 - h / 4, x + 1, a.y2};
            lv_draw_rect(layer, &r, &m);
        }
    }
    for (int trace = 0; trace < 2; trace++) {
        int8_t *v = trace == 0 ? s_h_shield : s_h_hull;
        l.color = C(trace == 0 ? T->accent : T->text);
        l.opa = LV_OPA_COVER;
        l.width = 2;
        int px = -1, py = -1;
        for (int i = 0; i < HIST; i++) {
            int idx = (s_h_head + 1 + i) % HIST;
            if (v[idx] < 0) { px = -1; continue; }
            int x = a.x1 + i * (w - 1) / (HIST - 1);
            int y = a.y2 - v[idx] * (h - 3) / 100 - 1;
            if (px >= 0 && (px != x || py != y)) {
                l.p1.x = px; l.p1.y = py; l.p2.x = x; l.p2.y = y;
                lv_draw_line(layer, &l);
            }
            px = x; py = y;
        }
    }
}

// The hit ring: the four sides around your ship; each lights with its shield and flashes on hits.
static void hitring_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    int r = (w < h ? w : h) / 2 - 2;
    if (r < 10) return;
    int cx = a.x1 + w / 2, cy = a.y1 + h / 2;
    float faces[4] = {-1, -1, -1, -1}, hits[4] = {0};
    int nf = vmfd_get_f4(VF_SHIELD_FACES, faces);
    vmfd_get_f4(VF_HIT_FACES, hits);
    static const int16_t ang[4][2] = {{230, 310}, {50, 130}, {140, 220}, {320, 40}};
    static const char *lab[4] = {"F", "B", "L", "R"};
    int aw = r / 4 < 5 ? 5 : r / 4;
    for (int i = 0; i < 4; i++) {
        lv_draw_arc_dsc_t d;
        lv_draw_arc_dsc_init(&d);
        d.center.x = cx; d.center.y = cy;
        d.radius = (uint16_t)r;
        d.width = (uint16_t)aw;
        d.start_angle = ang[i][0]; d.end_angle = ang[i][1];
        d.color = C(T->line);
        d.opa = LV_OPA_40;
        lv_draw_arc(layer, &d);
        float f = nf == 4 ? faces[i] : nf == 2 ? faces[i < 2 ? i : 0] : nf == 1 ? faces[0] : -1;
        if (nf == 2 && i >= 2) f = (faces[0] + faces[1]) / 2;
        if (f > 0) {
            d.color = C(f < 0.25f ? T->warning : f < 0.5f ? T->caution : T->accent);
            d.opa = (lv_opa_t)(LV_OPA_30 + f * 150);
            lv_draw_arc(layer, &d);
        }
        if (hits[i] > 0.03f) {
            d.color = C(0xFFFFFF);
            d.opa = (lv_opa_t)(hits[i] * 230);
            d.width = (uint16_t)(aw + 4);
            d.radius = (uint16_t)(r + 2);
            lv_draw_arc(layer, &d);
        }
        // Side letter just inside the ring.
        float mid = ((ang[i][0] + ((ang[i][1] - ang[i][0] + 360) % 360) / 2) % 360) * 0.0174533f;
        lv_draw_label_dsc_t t;
        lv_draw_label_dsc_init(&t);
        t.font = F.small;
        t.color = C(T->dim);
        t.text = lab[i];
        int lr = r - aw - lv_font_get_line_height(F.small) / 2 - 2;
        int lx = cx + (int)(lr * cosf(mid)), ly = cy + (int)(lr * sinf(mid));
        lv_area_t ta = {lx - 8, ly - lv_font_get_line_height(F.small) / 2, lx + 8, ly + lv_font_get_line_height(F.small) / 2};
        t.align = LV_TEXT_ALIGN_CENTER;
        lv_draw_label(layer, &t, &ta);
    }
}

// ---- Page state ----------------------------------------------------------------------------------------

#define RD_STATIONS 16   // the most radio stations shown
static struct {
    // combat
    lv_obj_t *t_none, *t_body, *t_name, *t_maker, *t_holo, *t_range, *t_close, *t_aspect, *t_hull, *t_sub[6], *t_note;
    lv_obj_t *ring, *ring_lbl, *timeline, *log[8], *kd;
    uint32_t tl_gen;
    // threat board (shown while there's no target)
    lv_obj_t *th_status, *th_radar, *th_rate, *th_trend, *th_fight, *th_names[4], *th_name_lbl[4];
    // mission
    lv_obj_t *m_none, *m_body, *m_title, *m_giver, *m_prog, *m_due, *m_age, *m_obj, *m_place, *m_place_row, *m_prev[4];
    lv_obj_t *pl_head, *pl_t[4], *pl_s[4];
    lv_obj_t *m_it[8], *m_done_h, *m_diff, *m_mins, *m_rep, *m_buy, *m_paid, *m_law, *m_haul, *m_bp, *w_crew;
    lv_obj_t *m_needs, *m_brief_h, *m_brief, *m_en_h, *m_en[3], *m_opens;
    lv_obj_t *op, *cpw, *r_box, *r_where, *r_head[4], *r_list[4], *r_none, *r_lhead, *r_loot;   // the resources, big
    // trade
    lv_obj_t *tr_msg, *tr_where, *tr_age, *tr_cargo, *tr_rows[14][5], *tr_routes[6][3], *tr_body, *tr_rh, *tr_hh, *tr_chain;
    // wing
    lv_obj_t *w_msg, *w_state, *w_cards[6], *w_handle[6], *w_seen[6], *w_ship[6], *w_place[6], *w_bars[6], *w_hull[6], *w_shd[6],
        *w_bell[6], *w_pingall, *w_note;
    lv_obj_t *c_box, *c_title, *c_rows[4], *c_note;
    char w_names[6][FLEN];
    // recorder
    lv_obj_t *r_state, *r_name, *r_time, *r_bar, *r_play, *r_flights[6], *r_dbf[8][2], *r_rec;
    int r_selected;
    uint32_t r_last_seek;
    // radio
    lv_obj_t *rd_box, *rd_art, *rd_disc, *rd_station, *rd_title, *rd_status, *rd_wave;
    int32_t rd_art_gen;
    // The row of stations under the waveform.
    lv_obj_t *rd_strip, *rd_tile[RD_STATIONS], *rd_logo[RD_STATIONS], *rd_name[RD_STATIONS];
    char rd_names[130];
    int rd_n, rd_at, rd_size;
    int32_t rd_logos_gen;
    // comms
    lv_obj_t *cm_row[6], *cm_kind[6], *cm_text[6], *cm_age[6], *cm_none;
} M;

// ---- Combat ---------------------------------------------------------------------------------------------

static const char *SUB_NAMES[6] = {"PWR", "WPN", "THR", "SHD", "QDR", "CLR"};


static void val_set(lv_obj_t *o, const char *text, int sev);
static void price(char *out, size_t n, const char *v);

// ---- Threat board: where fire comes from, how hard, and who Game.log names ------------------------

static void threat_radar_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    int r = (w < h ? w : h) / 2 - 2;
    if (r < 12) return;
    int cx = a.x1 + w / 2, cy = a.y1 + h / 2;
    float dir[4] = {0};
    vmfd_get_f4(VF_THR_DIR, dir);
    lv_draw_rect_dsc_t bg;
    lv_draw_rect_dsc_init(&bg);
    bg.radius = LV_RADIUS_CIRCLE;
    bg.bg_color = C(T->panel2);
    bg.bg_opa = LV_OPA_60;
    bg.border_color = C(T->line);
    bg.border_width = 1;
    lv_area_t c = {cx - r, cy - r, cx + r, cy + r};
    lv_draw_rect(layer, &bg, &c);
    // Sectors: front at the top, as on the hologram.
    static const int16_t ang[4][2] = {{225, 315}, {45, 135}, {135, 225}, {315, 45}};
    for (int i = 0; i < 4; i++) {
        lv_draw_arc_dsc_t d;
        lv_draw_arc_dsc_init(&d);
        d.center.x = cx; d.center.y = cy;
        d.start_angle = ang[i][0]; d.end_angle = ang[i][1];
        d.radius = (uint16_t)(r - 1);
        d.width = (uint16_t)(r * 2 / 3);
        d.color = C(T->warning);
        d.opa = (lv_opa_t)(dir[i] * 200);
        if (dir[i] > 0.02f) lv_draw_arc(layer, &d);
    }
    for (int k = 1; k <= 2; k++) {
        lv_draw_rect_dsc_t rg;
        lv_draw_rect_dsc_init(&rg);
        rg.radius = LV_RADIUS_CIRCLE;
        rg.bg_opa = LV_OPA_TRANSP;
        rg.border_color = C(T->line);
        rg.border_width = 1;
        rg.border_opa = LV_OPA_50;
        int rr = r * k / 3;
        lv_area_t q = {cx - rr, cy - rr, cx + rr, cy + rr};
        lv_draw_rect(layer, &rg, &q);
    }
    // You, in the middle, nose up.
    lv_draw_triangle_dsc_t t;
    lv_draw_triangle_dsc_init(&t);
    t.bg_color = C(T->text);
    t.bg_opa = LV_OPA_COVER;
    int s = r / 7 + 3;
    t.p[0].x = cx; t.p[0].y = cy - s;
    t.p[1].x = cx - s * 2 / 3; t.p[1].y = cy + s * 2 / 3;
    t.p[2].x = cx + s * 2 / 3; t.p[2].y = cy + s * 2 / 3;
    lv_draw_triangle(layer, &t);
}

static void threat_name_cb(lv_event_t *e) {
    int i = (int)(intptr_t)lv_event_get_user_data(e);
    if (i < 0 || i > 3) return;
    // The name as the row shows it now: the first field of "name|ship|what|time".
    const char *l = vmfd_get_s((uint16_t)(VF_THR0 + i));
    char who[40];
    size_t n = 0;
    while (l && l[n] && l[n] != '|' && n < sizeof who - 1) { who[n] = l[n]; n++; }
    who[n] = 0;
    if (!who[0]) return;
    const char *mark = vmfd_get_s(VF_THR_MARK);
    bool same = mark && !strcmp(mark, who);
    if (vmfd_b(VF_CREW_ON)) {
        vmfd_send_crew(1, same ? "" : who);
        ui_toast(same ? "Mark cleared" : "Marked for the crew", SEV_NONE);
    } else {
        ui_toast("Crew mode is off: marks go to your crew", SEV_NONE);
    }
}

static void build_threats(lv_obj_t *box) {
    lv_obj_set_flex_align(box, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    lv_obj_set_style_pad_row(box, g_compact ? 2 : 4, 0);
    M.th_status = ui_label(box, g_compact ? F.body : F.value, T->text, "");
    one_line(M.th_status);
    lv_obj_set_width(M.th_status, LV_PCT(100));
    lv_obj_t *row = ui_box(box);
    lv_obj_set_width(row, LV_PCT(100));
    lv_obj_set_flex_grow(row, 1);
    lv_obj_set_height(row, 1);
    lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(row, UI_PAD, 0);
    M.th_radar = ui_box(row);
    lv_obj_set_size(M.th_radar, 60, 60);
    lv_obj_add_event_cb(M.th_radar, threat_radar_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_t *col = ui_box(row);
    lv_obj_set_height(col, LV_PCT(100));
    lv_obj_set_flex_grow(col, 1);
    lv_obj_set_width(col, 1);
    lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(col, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    const lv_font_t *kf = g_compact ? F.small : F.body;
    lv_obj_t *k;
    k = kv(col, kf, &M.th_rate); ui_set_text(k, ui_up(g_compact ? "/min" : "Hits / min"));
    k = kv(col, kf, &M.th_trend); ui_set_text(k, ui_up("Trend"));
    if (!g_compact) { k = kv(col, kf, &M.th_fight); ui_set_text(k, ui_up("Fight")); }
    int nn = g_compact ? 1 : 4;
    for (int i = 0; i < nn; i++) {
        M.th_names[i] = lv_button_create(box);
        lv_obj_remove_style_all(M.th_names[i]);
        lv_obj_set_size(M.th_names[i], LV_PCT(100), LV_SIZE_CONTENT);
        lv_obj_set_style_pad_ver(M.th_names[i], g_compact ? 2 : 5, 0);
        lv_obj_set_style_pad_hor(M.th_names[i], 6, 0);
        lv_obj_set_style_bg_color(M.th_names[i], C(T->panel2), 0);
        lv_obj_set_style_bg_opa(M.th_names[i], LV_OPA_COVER, 0);
        lv_obj_set_style_border_side(M.th_names[i], LV_BORDER_SIDE_LEFT, 0);
        lv_obj_set_style_border_width(M.th_names[i], 3, 0);
        lv_obj_set_style_border_color(M.th_names[i], C(T->caution), 0);
        lv_obj_set_style_radius(M.th_names[i], T->radius > 4 ? 4 : T->radius, 0);
        lv_obj_add_event_cb(M.th_names[i], threat_name_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
        M.th_name_lbl[i] = ui_label(M.th_names[i], F.small, T->text, "");
        lv_obj_set_width(M.th_name_lbl[i], LV_PCT(100));
        one_line(M.th_name_lbl[i]);
        ui_set_text(M.th_name_lbl[i], "-");
    }
    // The radar takes the height its row has.
    lv_obj_update_layout(s_content);
    int rs = lv_obj_get_content_height(row), rw = lv_obj_get_content_width(row) / 2;
    if (rs > rw) rs = rw;
    if (rs > 150) rs = 150;
    if (rs < 24) rs = 24;
    lv_obj_set_size(M.th_radar, rs, rs);
    // Measured with the name rows in place; they show once Game.log names someone.
    for (int i = 0; i < nn; i++) lv_obj_add_flag(M.th_names[i], LV_OBJ_FLAG_HIDDEN);
}

static void update_threats(void) {
    if (!M.th_status) return;
    float dir[4] = {0};
    vmfd_get_f4(VF_THR_DIR, dir);
    float rate = vmfd_f(VF_THR_RATE, 0), fight = vmfd_f(VF_THR_FIGHT_S, NAN);
    int top = 0;
    for (int i = 1; i < 4; i++) if (dir[i] > dir[top]) top = i;
    float second = 0;
    for (int i = 0; i < 4; i++) if (i != top && dir[i] > second) second = dir[i];
    // A side is named only when the hits clearly came from it.
    bool clear = dir[top] > 0.05f && dir[top] >= second * 1.5f;
    static const char *SIDE[4] = {"front", "behind", "left", "right"};
    char b[64];
    if (rate > 0.1f) {
        static const char *LONG_[4] = {"Under fire from the front", "Under fire from behind", "Under fire from the left", "Under fire from the right"};
        static const char *SHORT_[4] = {"Fire: front", "Fire: behind", "Fire: left", "Fire: right"};
        snprintf(b, sizeof b, "%s", ui_up(clear ? (g_compact ? SHORT_[top] : LONG_[top]) : "Under fire"));
        ui_set_text(M.th_status, b);
        ui_set_color(M.th_status, T->warning);
    } else if (isfinite(fight)) {
        ui_set_text(M.th_status, ui_up("Fire stopped"));
        ui_set_color(M.th_status, T->caution);
    } else {
        ui_set_text(M.th_status, ui_up(g_compact ? "Quiet" : "Quiet: no incoming fire"));
        ui_set_color(M.th_status, T->dim);
    }
    (void)SIDE;
    snprintf(b, sizeof b, "%.0f", rate);
    val_set(M.th_rate, b, rate > 20 ? SEV_WARNING : rate > 5 ? SEV_CAUTION : SEV_NONE);
    int tr = vmfd_i(VF_THR_TREND, 0);
    static const char *TR[4] = {"--", "Easing", "Steady", "Rising"};
    val_set(M.th_trend, TR[tr & 3], tr == 3 ? SEV_WARNING : tr == 1 ? SEV_GOOD : SEV_NONE);
    if (isfinite(fight)) snprintf(b, sizeof b, "%d:%02d, %d hits", (int)fight / 60, (int)fight % 60, (int)vmfd_i(VF_THR_HITS, 0));
    else snprintf(b, sizeof b, "--");
    if (g_compact && isfinite(fight)) snprintf(b, sizeof b, "%d:%02d", (int)fight / 60, (int)fight % 60);
    if (M.th_fight) val_set(M.th_fight, b, SEV_NONE);
    lv_obj_invalidate(M.th_radar);
    // Names from Game.log: "name|ship|what|unix s".
    const char *mark = vmfd_get_s(VF_THR_MARK);
    for (int i = 0; i < 4; i++) {
        if (!M.th_names[i]) continue;
        const char *l = vmfd_get_s((uint16_t)(VF_THR0 + i));
        if (!l || !*l) { show(M.th_names[i], false); continue; }
        char who[40] = "", ship[40] = "", what[40] = "";
        const char *p = l;
        char *outs[3] = {who, ship, what};
        for (int f = 0; f < 3; f++) {
            const char *q = strchr(p, '|');
            size_t n = q ? (size_t)(q - p) : strlen(p);
            if (n > 39) n = 39;
            memcpy(outs[f], p, n);
            outs[f][n] = 0;
            if (!q) break;
            p = q + 1;
        }
        bool marked = mark && *mark && !strcmp(mark, who);
        char line[160];
        snprintf(line, sizeof line, "%s%s%s%s  %s", marked ? "> " : "", who, *ship ? ", " : "", ship, what);
        ui_set_text(M.th_name_lbl[i], line);
        bool hostile = strstr(what, "you") && strncmp(what, "killed by", 9) != 0;
        lv_obj_set_style_border_color(M.th_names[i], C(marked ? T->accent : hostile ? T->warning : T->caution), 0);
        show(M.th_names[i], true);
    }
}

static void build_cmbt(void) {
    int gap = UI_PAD;
    lv_obj_t *cols = columns(s_content, gap);
    lv_obj_t *tp = panel(cols, "threats", 3, false);
    M.t_none = ui_box(tp);
    lv_obj_set_size(M.t_none, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(M.t_none, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(M.t_none, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    // No target data in the game's telemetry yet: the threat board takes this space.
    M.t_note = NULL;
    build_threats(M.t_none);

    M.t_body = ui_box(tp);
    lv_obj_set_size(M.t_body, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(M.t_body, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(M.t_body, g_compact ? 2 : 4, 0);
    lv_obj_t *head = ui_box(M.t_body);
    lv_obj_set_size(head, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(head, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(head, 6, 0);
    M.t_name = ui_label(head, F.value, T->text, "");
    lv_obj_set_flex_grow(M.t_name, 1);
    lv_obj_set_width(M.t_name, 1);
    one_line(M.t_name);
    M.t_maker = ui_chip(head, "----");

    lv_obj_t *mid = ui_box(M.t_body);
    lv_obj_set_width(mid, LV_PCT(100));
    lv_obj_set_flex_grow(mid, 1);
    lv_obj_set_height(mid, 1);
    lv_obj_set_flex_flow(mid, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(mid, gap, 0);
    M.t_holo = ui_holo_target(mid, 40, 40);
    lv_obj_t *nums = ui_box(mid);
    lv_obj_set_height(nums, LV_PCT(100));
    lv_obj_set_flex_grow(nums, 1);
    lv_obj_set_width(nums, 1);
    lv_obj_set_flex_flow(nums, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(nums, g_compact ? 1 : 3, 0);
    if (g_compact) {
        // Small screen: one line each, name and value.
        lv_obj_t *k;
        k = kv(nums, F.small, &M.t_range); ui_set_text(k, ui_up("Range"));
        k = kv(nums, F.small, &M.t_close); ui_set_text(k, ui_up("Closing"));
        k = kv(nums, F.small, &M.t_aspect); ui_set_text(k, ui_up("Aspect"));
    } else {
        M.t_range = ui_readout(nums, "range", F.value);
        M.t_close = ui_readout(nums, "closing", F.value);
        M.t_aspect = ui_readout(nums, "aspect", F.body);
    }
    M.t_hull = ui_barrow(M.t_body, "hull");

    lv_obj_t *subs = ui_box(M.t_body);
    lv_obj_set_size(subs, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(subs, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_column(subs, 4, 0);
    lv_obj_set_style_pad_row(subs, 2, 0);
    for (int i = 0; i < 6; i++) M.t_sub[i] = ui_chip(subs, SUB_NAMES[i]);

    lv_obj_t *right = stack(cols, 2);
    lv_obj_t *hp = panel(right, "hits", 3, true);
    lv_obj_t *ringrow = ui_box(hp);
    lv_obj_set_width(ringrow, LV_PCT(100));
    lv_obj_set_flex_grow(ringrow, 1);
    lv_obj_set_height(ringrow, 1);
    lv_obj_set_flex_flow(ringrow, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(ringrow, gap, 0);
    M.ring = ui_box(ringrow);
    lv_obj_set_size(M.ring, 40, 40);
    lv_obj_add_event_cb(M.ring, hitring_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_t *kcol = ui_box(ringrow);
    lv_obj_set_height(kcol, LV_PCT(100));
    lv_obj_set_flex_grow(kcol, 1);
    lv_obj_set_width(kcol, 1);
    lv_obj_set_flex_flow(kcol, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_flex_align(kcol, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    {
        lv_obj_t *k;
        const lv_font_t *kf = g_compact ? F.small : F.body;
        k = kv(kcol, kf, &M.ring_lbl); ui_set_text(k, ui_up(g_compact ? "Hits" : "Hits taken"));
        k = kv(kcol, kf, &M.kd); ui_set_text(k, ui_up(g_compact ? "K / D" : "Kills / deaths"));
    }
    if (!g_compact) {
        M.timeline = ui_box(hp);
        lv_obj_set_size(M.timeline, LV_PCT(100), 46);
        lv_obj_add_event_cb(M.timeline, timeline_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    }
    lv_obj_t *lp = panel(right, "combat log", 3, true);
    for (int i = 0; i < (g_compact ? 4 : 6); i++) M.log[i] = line_label(lp, F.small, T->text, "");
    // The ring takes the height its row has.
    lv_obj_update_layout(s_content);
    int rs = lv_obj_get_content_height(ringrow);
    int rw = lv_obj_get_content_width(ringrow) / 2;
    if (rs > rw) rs = rw;
    if (rs > 120) rs = 120;
    if (rs < 30) rs = 30;
    lv_obj_set_size(M.ring, rs, rs);
    // The target hologram takes the height of its row; log lines that don't fit are left out.
    int hs = lv_obj_get_content_height(mid);
    int hw = lv_obj_get_content_width(mid) * 45 / 100;
    if (hs > hw) hs = hw;
    if (hs > 190) hs = 190;
    if (hs < 30) hs = 30;
    lv_obj_set_size(M.t_holo, hs, hs);
    hide_overflow(lp);
    hide_overflow(nums);

    ui_action_btn(s_rail, "Cycle target", "v_target_cycle_hostile_fwd", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Decoy", "v_weapon_countermeasure_decoy_launch", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Noise", "v_weapon_countermeasure_noise_launch", NULL, BTN_TAP);
}

static float subsys(const char *s, const char *name) {
    if (!s) return -1;
    const char *p = strstr(s, name);
    if (!p) return -1;
    p = strchr(p, ':');
    return p ? (float)atof(p + 1) : -1;
}

// Sets a readout, or on the small screen the value label of a name/value row.
static void val_set(lv_obj_t *o, const char *text, int sev) {
    if (!o) return;
    if (lv_obj_check_type(o, &lv_label_class)) {
        ui_set_text(o, text);
        ui_set_color(o, sev == SEV_CAUTION ? T->caution : sev == SEV_WARNING ? T->warning : T->text);
    } else {
        ui_readout_set(o, text, sev);
    }
}

static void update_cmbt(void) {
    bool tgt = vmfd_b(VF_TGT_PRESENT);
    show(M.t_none, !tgt);
    show(M.t_body, tgt);
    if (M.t_note) show(M.t_note, vmfd_i(VF_TGT_SOURCE, 0) == 0);
    if (!tgt) update_threats();
    char b[48];
    if (tgt) {
        // The name the game shows, and the ship it is when that's a pilot's name: "AEGS_Gladius" ->
        // "Gladius" (the maker is on the chip beside it).
        const char *n = vmfd_get_s(VF_TGT_NAME), *cls = vmfd_get_s(VF_TGT_CLASS);
        char ship[40] = "";
        if (cls && *cls) {
            const char *u = strchr(cls, '_');
            snprintf(ship, sizeof ship, "%s", u && u - cls <= 4 ? u + 1 : cls);
            for (char *q = ship; *q; q++) if (*q == '_') *q = ' ';
        }
        char nm[80];
        if (n && *ship && !strstr(n, ship)) snprintf(nm, sizeof nm, "%s · %s", n, ship);
        else snprintf(nm, sizeof nm, "%s", n ? n : (*ship ? ship : "--"));
        ui_set_text(M.t_name, ui_up(nm));
        const char *mk = vmfd_get_s(VF_TGT_MAKER_CODE);
        ui_chip_set(M.t_maker, mk ? mk : "----", SEV_NONE);
        float d = vmfd_f(VF_TGT_DIST, NAN), cl = vmfd_f(VF_TGT_CLOSURE, NAN);
        if (isfinite(d)) ui_fmt_distance(b, sizeof b, d); else snprintf(b, sizeof b, "--");
        val_set(M.t_range, b, d < 800 ? SEV_CAUTION : SEV_NONE);
        if (isfinite(cl)) snprintf(b, sizeof b, "%+.0f m/s", cl); else snprintf(b, sizeof b, "--");
        val_set(M.t_close, b, cl > 150 ? SEV_CAUTION : SEV_NONE);
        float asp = vmfd_f(VF_TGT_ASPECT, NAN);
        const char *what = !isfinite(asp) ? "--" : fabsf(asp) < 30 ? "head on" : fabsf(asp) > 150 ? "tail" : asp < 0 ? "left side" : "right side";
        if (isfinite(asp)) snprintf(b, sizeof b, "%s %.0f%s", what, fabsf(asp), "\xC2\xB0"); else snprintf(b, sizeof b, "--");
        val_set(M.t_aspect, b, SEV_NONE);
        float hu = vmfd_f(VF_TGT_HULL, -1);
        if (hu >= 0) {
            snprintf(b, sizeof b, "%.0f%%", hu * 100);
            ui_barrow_set(M.t_hull, hu, b, hu < 0.25f ? SEV_GOOD : hu < 0.5f ? SEV_CAUTION : SEV_NONE);
        }
        const char *ss = vmfd_get_s(VF_TGT_SUBSYS);
        for (int i = 0; i < 6; i++) {
            float v = subsys(ss, SUB_NAMES[i]);
            if (v < 0) { ui_chip_set(M.t_sub[i], SUB_NAMES[i], SEV_NONE); continue; }
            snprintf(b, sizeof b, "%s %.0f", SUB_NAMES[i], v * 100);
            ui_chip_set(M.t_sub[i], b, v < 0.25f ? SEV_WARNING : v < 0.6f ? SEV_CAUTION : SEV_OK);
        }
        // Keep the hologram within its row (the row settles after the first layout).
        lv_obj_t *mid = lv_obj_get_parent(M.t_holo);
        int room = lv_obj_get_content_height(mid), cur = lv_obj_get_height(M.t_holo);
        int wroom = lv_obj_get_content_width(mid) * 45 / 100;
        if (room > wroom) room = wroom;
        if (room > 190) room = 190;
        if (room >= 30 && room != cur) lv_obj_set_size(M.t_holo, room, room);
        ui_holo_update(M.t_holo);
    }
    lv_obj_invalidate(M.ring);
    snprintf(b, sizeof b, "%d", (int)vmfd_i(VF_HIT_SEQ, 0));
    val_set(M.ring_lbl, b, SEV_NONE);
    snprintf(b, sizeof b, "%d / %d", (int)vmfd_i(VF_KILLS, 0), (int)vmfd_i(VF_DEATHS, 0));
    val_set(M.kd, b, SEV_NONE);
    if (M.timeline && M.tl_gen != s_h_gen) {
        M.tl_gen = s_h_gen;
        lv_obj_invalidate(M.timeline);
    }
    for (int i = 0; i < 8 && M.log[i]; i++) {
        char f[FMAX][FLEN];
        int n = split(vmfd_get_s((uint16_t)(VF_CLOG0 + i)), f);
        if (n < 3) { ui_set_text(M.log[i], ""); continue; }
        char line[120];
        snprintf(line, sizeof line, "%s  %s", f[0], f[2]);
        ui_set_text(M.log[i], line);
        char k = f[1][0];
        ui_set_color(M.log[i], k == 'K' || k == 'V' ? T->ok : k == 'D' || k == 'M' ? T->warning : k == 'H' || k == 'E' ? T->caution : T->text);
    }
}

// ---- Mission ----------------------------------------------------------------------------------------------

static void map_cb(lv_event_t *e) {
    (void)e;
    ui_show_page_later(PG_MAP);
}

// ---- Resources here: what can be harvested on this body, from the game's data -----------------------

static const char *const RES_HEADS[4] = {"By ship", "By ground vehicle", "By hand", "Plants and more"};

// One kind's whole list: its two fields joined. False when there's none.
static bool res_text(int i, char *out, size_t n, bool *salvage) {
    const char *a = vmfd_get_s((uint16_t)(VF_RES_SHIP + i));
    const char *b = vmfd_get_s((uint16_t)(VF_RES_SHIP2 + i));
    if (!a || !*a) return false;
    *salvage = i == 3 && a[0] == '!';
    snprintf(out, n, "%s%s", *salvage ? a + 1 : a, b ? b : "");
    return true;
}

// The big view: a heading and the full list for each kind (the RES page, and MSN with no contract).
static void res_block(lv_obj_t *parent) {
    M.r_box = ui_box(parent);
    lv_obj_set_size(M.r_box, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(M.r_box, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(M.r_box, g_compact ? 2 : 4, 0);
    M.r_where = wrap_label(M.r_box, g_compact ? F.body : F.value, T->text, "");
    for (int i = 0; i < 4; i++) {
        M.r_head[i] = line_label(M.r_box, F.label, T->accent, ui_up(RES_HEADS[i]));
        M.r_list[i] = wrap_label(M.r_box, F.body, T->text, "");
    }
    // The loot at the place you're at (its crates, lockers and racks), from the game's data.
    M.r_lhead = line_label(M.r_box, F.label, T->accent, ui_up("Loot here"));
    M.r_loot = wrap_label(M.r_box, F.body, T->text, "");
    M.r_none = wrap_label(M.r_box, F.body, T->dim, "Nothing known to harvest here.");
}

static bool res_block_update(void) {
    if (!M.r_box) return false;
    const char *body = vmfd_get_s(VF_LOC_BODY), *place = vmfd_get_s(VF_LOC_PLACE);
    char b[160];
    snprintf(b, sizeof b, "%s", body && *body ? body : place && *place ? place : "");
    ui_set_text(M.r_where, b);
    show(M.r_where, b[0] != 0);
    bool any = false;
    for (int i = 0; i < 4; i++) {
        bool salvage = false;
        bool has = res_text(i, b, sizeof b, &salvage);
        show(M.r_head[i], has);
        show(M.r_list[i], has);
        if (!has) continue;
        any = true;
        ui_set_text(M.r_head[i], ui_up(salvage ? "Salvage" : RES_HEADS[i]));
        ui_set_text(M.r_list[i], b);
    }
    {
        const char *at = vmfd_get_s(VF_RES_LOOT_AT), *a = vmfd_get_s(VF_RES_LOOT), *b2 = vmfd_get_s(VF_RES_LOOT2);
        bool loot = a && *a;
        show(M.r_lhead, loot);
        show(M.r_loot, loot);
        if (loot) {
            char h[96];
            snprintf(h, sizeof h, "Loot at %s", at && *at ? at : "this place");
            ui_set_text(M.r_lhead, ui_up(h));
            snprintf(b, sizeof b, "%s%s", a, b2 ? b2 : "");
            ui_set_text(M.r_loot, b);
            any = true;
        }
    }
    show(M.r_none, !any);
    return any;
}

static void build_res(void) {
    lv_obj_t *cols = columns(s_content, UI_PAD);
    lv_obj_t *p = panel(cols, "resources here", 1, false);
    lv_obj_add_flag(p, LV_OBJ_FLAG_SCROLLABLE | LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_scroll_dir(p, LV_DIR_VER);
    lv_obj_set_scrollbar_mode(p, LV_SCROLLBAR_MODE_ACTIVE);
    res_block(p);
    ui_action_btn(s_rail, "mobiGlas", "mobiglas", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Star map", "v_starmap", NULL, BTN_TAP);
}

static void update_res(void) { res_block_update(); }

// The mission page: what the contract asks for, line by line, and where it goes, with the terms
// beside it and the brief below. Small type, so all of it is on one screen. (Where you are is on NAV.)
static void msn_scrolls(lv_obj_t *o) {
    lv_obj_add_flag(o, LV_OBJ_FLAG_SCROLLABLE | LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_scroll_dir(o, LV_DIR_VER);
    lv_obj_set_scrollbar_mode(o, LV_SCROLLBAR_MODE_ACTIVE);
}

// A small heading with its value beside it on the right.
static lv_obj_t *msn_pair(lv_obj_t *parent, const char *name) {
    lv_obj_t *r = ui_box(parent);
    lv_obj_set_size(r, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(r, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(r, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(r, 6, 0);
    ui_label(r, F.small, T->dim, ui_up(name));
    lv_obj_t *v = ui_label(r, F.small, T->text, "");
    lv_obj_set_flex_grow(v, 1);
    lv_obj_set_width(v, 1);
    lv_label_set_long_mode(v, LV_LABEL_LONG_WRAP);
    lv_obj_set_style_text_align(v, LV_TEXT_ALIGN_RIGHT, 0);
    return v;
}
static void msn_pair_set(lv_obj_t *v, const char *text, int sev) {
    if (!v) return;
    show(lv_obj_get_parent(v), text && *text);
    if (!text || !*text) return;
    ui_set_text(v, text);
    ui_set_color(v, sev == SEV_CAUTION ? T->caution : sev == SEV_WARNING ? T->warning : sev == SEV_GOOD ? T->ok : T->text);
}

static void build_msn(void) {
    int gap = UI_PAD;
    lv_obj_t *cols = columns(s_content, gap);
    lv_obj_t *cp = panel(cols, "contract", 2, false);
    M.m_none = wrap_label(cp, F.body, T->dim, "No tracked contract. Track one in your mobiGlas contract manager.");
    // The contract planner, while none is tracked: your contracts, best pay for your time first.
    M.pl_head = line_label(cp, F.label, T->accent, ui_up("Your contracts, best first"));
    for (int i = 0; i < (g_compact ? 2 : 4); i++) {
        M.pl_t[i] = line_label(cp, F.body, T->text, "");
        M.pl_s[i] = line_label(cp, F.small, T->dim, "");
    }
    // It can hold more than a small screen fits (terms, blueprints, what it opens): let it scroll.
    msn_scrolls(cp);
    M.m_body = ui_box(cp);
    lv_obj_set_size(M.m_body, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(M.m_body, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(M.m_body, g_compact ? 1 : 3, 0);
    M.m_title = wrap_label(M.m_body, F.body, T->text, "");
    M.m_giver = wrap_label(M.m_body, F.small, T->accent, "");
    M.m_prog = ui_barrow(M.m_body, "objectives");
    M.m_due = msn_pair(M.m_body, "Time left");
    M.m_age = msn_pair(M.m_body, "Tracked for");
    M.m_diff = msn_pair(M.m_body, "Difficulty");
    M.m_mins = msn_pair(M.m_body, "Usually takes");
    M.m_rep = msn_pair(M.m_body, "Reputation");
    M.m_buy = msn_pair(M.m_body, "Buy-in");
    M.m_paid = msn_pair(M.m_body, "Paid before");
    M.m_law = msn_pair(M.m_body, "Terms");
    // From Game.log: hauling steps done, and the blueprints this contract can give you.
    M.m_haul = msn_pair(M.m_body, "Cargo");
    M.m_opens = wrap_label(M.m_body, F.small, T->dim, "");   // the next contract in its chain
    M.m_bp = wrap_label(M.m_body, F.small, T->dim, "");
    M.m_needs = wrap_label(M.m_body, F.small, T->accent, "");   // a Wikelo trade: what's still to bring

    // No contract tracked: the resources here, in full, in the room the contract would use.
    res_block(cp);
    lv_obj_t *op = panel(cols, "objectives", 3, false);
    M.op = lv_obj_get_parent(op);   // the whole column, heading included
    M.cpw = lv_obj_get_parent(cp);
    lv_obj_set_style_pad_row(op, g_compact ? 2 : 4, 0);
    M.m_obj = wrap_label(op, F.body, T->accent, "");
    // Each thing it asks for: a box (ticked when done), how many, what, and where it's found.
    for (int i = 0; i < 8; i++) {
        lv_obj_t *r = M.m_it[i] = ui_box(op);
        lv_obj_set_size(r, LV_PCT(100), LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(r, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(r, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(r, g_compact ? 5 : 8, 0);
        lv_obj_t *box = ui_box(r);
        int bs = g_compact ? 9 : 12;
        lv_obj_set_size(box, bs, bs);
        lv_obj_set_style_border_width(box, 2, 0);
        lv_obj_set_style_border_color(box, C(T->accent), 0);
        lv_obj_set_style_radius(box, 2, 0);
        lv_obj_t *n = ui_label(r, F.body, T->accent, "");
        lv_obj_set_style_text_align(n, LV_TEXT_ALIGN_RIGHT, 0);
        lv_obj_t *l = ui_label(r, F.body, T->text, "");
        lv_obj_set_flex_grow(l, 1);
        lv_obj_set_width(l, 1);
        lv_label_set_long_mode(l, LV_LABEL_LONG_WRAP);
        ui_label(r, F.small, T->dim, "");
        lv_obj_add_flag(r, LV_OBJ_FLAG_HIDDEN);
    }
    M.m_place_row = ui_box(op);
    lv_obj_set_size(M.m_place_row, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(M.m_place_row, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(M.m_place_row, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(M.m_place_row, 6, 0);
    M.m_place = ui_label(M.m_place_row, F.body, T->text, "");
    lv_obj_set_flex_grow(M.m_place, 1);
    lv_obj_set_width(M.m_place, 1);
    lv_label_set_long_mode(M.m_place, LV_LABEL_LONG_WRAP);
    cmd_btn(M.m_place_row, "Map", map_cb, NULL, g_compact ? 56 : 80, g_compact ? 26 : 34);
    M.m_done_h = line_label(op, F.small, T->dim, ui_up("Done"));
    for (int i = 0; i < 4; i++) {
        M.m_prev[i] = line_label(op, F.small, T->dim, "");
        lv_obj_set_style_text_decor(M.m_prev[i], LV_TEXT_DECOR_STRIKETHROUGH, 0);
    }
    // From the game's data: who you'll meet, and the contract's brief (it can be long: scroll).
    M.m_en_h = line_label(op, F.small, T->accent, ui_up("Enemies"));
    for (int i = 0; i < 3; i++) {
        M.m_en[i] = ui_box(op);
        lv_obj_set_size(M.m_en[i], LV_PCT(100), LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(M.m_en[i], LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(M.m_en[i], LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_t *l = ui_label(M.m_en[i], F.small, T->text, "");
        lv_obj_set_flex_grow(l, 1);
        lv_obj_set_width(l, 1);
        one_line(l);
        ui_label(M.m_en[i], F.small, T->text, "");
    }
    M.m_brief_h = line_label(op, F.small, T->accent, ui_up("Brief"));
    M.m_brief = wrap_label(op, F.small, T->dim, "");
    lv_obj_set_flex_align(op, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_START);
    msn_scrolls(op);
    ui_action_btn(s_rail, "mobiGlas", "mobiglas", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Star map", "v_starmap", NULL, BTN_TAP);
}

static bool s_pl_any;
static void update_msn(void) {
    {
        // Planner rows: "title|pay|minutes|per min|blueprint %|note".
        bool tracked = vmfd_b(VF_HAS_CONTRACT);
        bool any = false;
        for (int i = 0; i < 4 && M.pl_t[i]; i++) {
            char f[FMAX][FLEN];
            int k = tracked ? 0 : split(vmfd_get_s((uint16_t)(VF_CON0 + i)), f);
            show(M.pl_t[i], k >= 1);
            show(M.pl_s[i], k >= 1);
            if (k < 1) continue;
            any = true;
            ui_set_text(M.pl_t[i], f[0]);
            char sub[160] = "", t[32];
            size_t n = 0;
            if (k > 1 && f[1][0]) { price(t, sizeof t, f[1]); n += snprintf(sub + n, sizeof sub - n, "~%s", t); }
            if (k > 2 && f[2][0] && n < sizeof sub) n += snprintf(sub + n, sizeof sub - n, "%s%s min", n ? ", " : "", f[2]);
            if (k > 3 && f[3][0] && n < sizeof sub) { price(t, sizeof t, f[3]); n += snprintf(sub + n, sizeof sub - n, "%s%s/min", n ? ", " : "", t); }
            if (k > 4 && f[4][0] && n < sizeof sub) n += snprintf(sub + n, sizeof sub - n, "%sBP %s%%", n ? ", " : "", f[4]);
            if (k > 5 && f[5][0] && n < sizeof sub) snprintf(sub + n, sizeof sub - n, "%s%s", n ? ", " : "", f[5]);
            ui_set_text(M.pl_s[i], sub);
            ui_set_color(M.pl_t[i], i == 0 ? T->text : T->dim);
        }
        show(M.pl_head, any);
        s_pl_any = any;
    }

    bool has = vmfd_b(VF_HAS_CONTRACT);
    {
        // The tracked contract's enemies ("label|count") and brief, from the game's data.
        bool anyen = false;
        for (int i = 0; i < 3 && M.m_en[i]; i++) {
            const char *e = has ? vmfd_get_s((uint16_t)(VF_CONTRACT_ENEMY0 + i)) : NULL;
            show(M.m_en[i], e && *e);
            if (!e || !*e) continue;
            anyen = true;
            char lab[72];
            snprintf(lab, sizeof lab, "%s", e);
            char *bar = strrchr(lab, '|');
            const char *cnt = "";
            if (bar) { *bar = 0; cnt = bar + 1; }
            ui_set_text(lv_obj_get_child(M.m_en[i], 0), lab);
            ui_set_text(lv_obj_get_child(M.m_en[i], 1), cnt);
        }
        show(M.m_en_h, anyen);
        char brief[800] = "";
        size_t bn = 0;
        for (int i = 0; i < 12 && has; i++) {
            const char *p = vmfd_get_s((uint16_t)(i < 4 ? VF_CONTRACT_BRIEF0 + i : VF_CONTRACT_BRIEF4 + i - 4));
            if (p && *p && bn < sizeof brief) bn += snprintf(brief + bn, sizeof brief - bn, "%s%s", bn ? " " : "", p);
        }
        if (M.m_brief) {
            ui_set_text(M.m_brief, brief);
            show(M.m_brief, bn > 0);
            show(M.m_brief_h, bn > 0);
        }
    }
    // No contract and no planner: the resources take the contract's and objective's room.
    bool idle = !has && !s_pl_any;
    show(M.r_box, idle);
    show(M.op, !idle);
    if (M.cpw) lv_obj_set_flex_grow(M.cpw, idle ? 1 : 2);
    if (idle) res_block_update();
    show(M.m_none, idle);
    show(M.m_body, has);
    char b[64];
    const char *t = vmfd_get_s(VF_CONTRACT_TITLE);
    ui_set_text(M.m_title, has && t ? t : "");
    const char *g = vmfd_get_s(VF_CONTRACT_GIVER);
    {
        // The giver, then what the game's data says of it: "stars|buy-in|minutes|rep|illegal|
        // shareable|paid before". A line each, only the ones it has.
        ui_set_text(M.m_giver, has && g ? g : "");
        show(M.m_giver, has && g && *g);
        char d[FMAX][FLEN], v[40];
        int nf = has ? split(vmfd_get_s(VF_CONTRACT_INFO), d) : 0;
        for (int i = nf; i < 7; i++) d[i][0] = 0;
        v[0] = 0; if (atoi(d[0]) > 0) snprintf(v, sizeof v, "%d of 5", atoi(d[0]));
        msn_pair_set(M.m_diff, v, atoi(d[0]) >= 4 ? SEV_CAUTION : SEV_NONE);
        v[0] = 0; if (atoi(d[2]) > 0) snprintf(v, sizeof v, g_compact ? "~%d min" : "about %d min", atoi(d[2]));
        msn_pair_set(M.m_mins, v, SEV_NONE);
        v[0] = 0; if (atoi(d[3])) snprintf(v, sizeof v, "%+d", atoi(d[3]));
        msn_pair_set(M.m_rep, v, SEV_NONE);
        v[0] = 0; if (atol(d[1]) > 0) { ui_fmt_thousands(v, sizeof v - 6, atol(d[1])); strcat(v, " aUEC"); }
        msn_pair_set(M.m_buy, v, SEV_NONE);
        v[0] = 0; if (atol(d[6]) > 0) { ui_fmt_thousands(v, sizeof v - 6, atol(d[6])); strcat(v, " aUEC"); }
        msn_pair_set(M.m_paid, v, SEV_NONE);
        snprintf(v, sizeof v, "%s%s%s", atoi(d[4]) ? "ILLEGAL" : "", atoi(d[4]) && atoi(d[5]) ? ", " : "", atoi(d[5]) ? "shareable" : "");
        msn_pair_set(M.m_law, v, atoi(d[4]) ? SEV_WARNING : SEV_NONE);
        if (M.m_opens) {
            const char *op = has ? vmfd_get_s(VF_CONTRACT_OPENS) : NULL;
            char ob[96];
            snprintf(ob, sizeof ob, "Opens up: %s", op ? op : "");
            ui_set_text(M.m_opens, ob);
            show(M.m_opens, op && *op);
        }
    }
    int done = vmfd_i(VF_OBJ_DONE, 0), total = vmfd_i(VF_OBJ_TOTAL, 0);
    snprintf(b, sizeof b, "%d / %d", done, total);
    ui_barrow_set(M.m_prog, total > 0 ? (float)done / total : 0, b, SEV_NONE);
    int64_t now = 0, ends = 0, since = 0;
    vmfd_get_l(VF_GAME_TIME_MS, &now);
    if (vmfd_get_l(VF_CONTRACT_ENDS_MS, &ends) && now) {
        float left = (float)(ends - now) / 1000.0f;
        ui_fmt_duration(b, sizeof b, left > 0 ? left : 0);
        msn_pair_set(M.m_due, b, left < 300 ? SEV_WARNING : left < 900 ? SEV_CAUTION : SEV_NONE);
    } else {
        msn_pair_set(M.m_due, "no limit", SEV_NONE);
    }
    if (vmfd_get_l(VF_CONTRACT_SINCE_MS, &since) && now) {
        ui_fmt_duration(b, sizeof b, (float)(now - since) / 1000.0f);
        msn_pair_set(M.m_age, b, SEV_NONE);
    }
    const char *o = vmfd_get_s(VF_CONTRACT_OBJECTIVE);
    ui_set_text(M.m_obj, has ? (o && *o ? o : "No objective shown") : "");
    // What it asks for: "o|3x|Pouchweed|microTech".
    bool items = false;
    int nw = 0;
    char f[FMAX][FLEN];
    for (int i = 0; i < 8; i++) {
        const char *it = has ? vmfd_get_s((uint16_t)(VF_OBJ_ITEM0 + i)) : NULL;
        int k = it && *it ? split(it, f) : 0;
        show(M.m_it[i], k >= 3);
        if (k < 3) continue;
        items = true;
        bool ok = f[0][0] == 'x';
        lv_obj_t *r = M.m_it[i], *box = lv_obj_get_child(r, 0), *n = lv_obj_get_child(r, 1), *l = lv_obj_get_child(r, 2), *w = lv_obj_get_child(r, 3);
        lv_obj_set_style_bg_opa(box, ok ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
        lv_obj_set_style_bg_color(box, C(T->ok), 0);
        lv_obj_set_style_border_color(box, C(ok ? T->ok : T->accent), 0);
        ui_set_text(n, f[1]);
        show(n, f[1][0] != 0);
        ui_set_color(n, ok ? T->dim : T->accent);
        ui_set_text(l, f[2]);
        ui_set_color(l, ok ? T->dim : T->text);
        lv_obj_set_style_text_decor(l, ok ? LV_TEXT_DECOR_STRIKETHROUGH : LV_TEXT_DECOR_NONE, 0);
        char on[FLEN + 8];
        snprintf(on, sizeof on, "on %s", k > 3 ? f[3] : "");
        ui_set_text(w, k > 3 && f[3][0] ? on : "");
        lv_point_t sz;
        lv_text_get_size(&sz, f[1], F.body, 0, 0, LV_COORD_MAX, LV_TEXT_FLAG_NONE);
        if (sz.x > nw) nw = sz.x;
    }
    // The counts line up.
    for (int i = 0; i < 8; i++) if (nw > 0) lv_obj_set_width(lv_obj_get_child(M.m_it[i], 1), nw + 2);
    const char *pl = vmfd_get_s(VF_MSN_PLACE);
    bool place = has && pl && *pl;
    show(M.m_place_row, place);
    if (place) {
        char pb[96];
        snprintf(pb, sizeof pb, "%s %s%s", LV_SYMBOL_GPS, items ? "Deliver to " : "", pl);
        ui_set_text(M.m_place, pb);
    }
    show(M.m_done_h, has && vmfd_get_s(VF_OBJ_PREV0) && *vmfd_get_s(VF_OBJ_PREV0));
    for (int i = 0; i < 4; i++) {
        const char *p = vmfd_get_s((uint16_t)(VF_OBJ_PREV0 + i));
        ui_set_text(M.m_prev[i], has && p ? p : "");
        show(M.m_prev[i], has && p && *p);   // empty lines would push the enemies and brief down
    }
    // Hauling: "pickups done|pickups|drop-offs done|drop-offs".
    const char *h = vmfd_get_s(VF_HAUL);
    int pd, pt, dd, dt;
    bool haul = has && h && sscanf(h, "%d|%d|%d|%d", &pd, &pt, &dd, &dt) == 4;
    if (!haul) msn_pair_set(M.m_haul, NULL, SEV_NONE);
    if (haul) {
        snprintf(b, sizeof b, "picked up %d/%d  delivered %d/%d", pd, pt, dd, dt);
        msn_pair_set(M.m_haul, b, pd + dd == pt + dt ? SEV_GOOD : SEV_NONE);
    }
    // Blueprints: "missing|total|chance %|names".
    const char *bp = vmfd_get_s(VF_BP_CONTRACT);
    int miss, tot, pct;
    char names[64] = "";
    char line[160];
    if (has && bp && sscanf(bp, "%d|%d|%d|%63[^\n]", &miss, &tot, &pct, names) >= 3) {
        if (miss > 0) snprintf(line, sizeof line, "Blueprints: %d of %d not yours yet, %d%% chance%s%s", miss, tot, pct, names[0] ? ": " : "", names);
        else snprintf(line, sizeof line, "Blueprints: you have all %d it gives", tot);
    } else {
        int owned = vmfd_i(VF_BP_OWNED, 0);
        if (owned > 0) snprintf(line, sizeof line, "Blueprints owned: %d", owned); else line[0] = 0;
    }
    ui_set_text(M.m_bp, line);
    const char *nd = vmfd_get_s(VF_CONTRACT_NEEDS);
    show(M.m_needs, has && nd && *nd);
    if (has && nd && *nd) {
        bool all = !strcmp(nd, "All gathered");
        snprintf(line, sizeof line, all ? "Wikelo: everything gathered" : "Still to bring: %s", nd);
        ui_set_text(M.m_needs, line);
        ui_set_color(M.m_needs, all ? T->ok : T->accent);
    }
}

// ---- Trade ---------------------------------------------------------------------------------------------------

static void refresh_cb(lv_event_t *e) {
    (void)e;
    vmfd_send_trade_refresh();
    ui_toast("Fetching prices", SEV_NONE);
}

static void price(char *out, size_t n, const char *v) {
    long x = atol(v);
    if (x <= 0) { snprintf(out, n, "-"); return; }
    ui_fmt_thousands(out, n, x);
}

static lv_obj_t *grid_row(lv_obj_t *parent, int ncols, const int *pct, lv_obj_t **cells, uint32_t col) {
    lv_obj_t *r = ui_box(parent);
    lv_obj_set_size(r, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(r, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(r, 4, 0);
    for (int c = 0; c < ncols; c++) {
        lv_obj_t *l = ui_label(r, F.small, col, "");
        lv_obj_set_flex_grow(l, pct[c]);
        lv_obj_set_width(l, 1);
        one_line(l);
        if (c > 0) lv_obj_set_style_text_align(l, LV_TEXT_ALIGN_RIGHT, 0);
        if (cells) cells[c] = l;
    }
    return r;
}

static void build_trade(void) {
    int gap = UI_PAD;
    lv_obj_t *col = ui_box(s_content);
    lv_obj_set_size(col, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(col, gap, 0);
    lv_obj_t *head = ui_box(col);
    lv_obj_set_size(head, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(head, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(head, 6, 0);
    M.tr_where = ui_label(head, F.value, T->text, "--");
    lv_obj_set_flex_grow(M.tr_where, 1);
    lv_obj_set_width(M.tr_where, 1);
    one_line(M.tr_where);
    M.tr_cargo = ui_chip(head, "--- SCU");
    M.tr_age = ui_chip(head, "--");
#ifndef VMFD_LV_BUILTIN_MEM
    cmd_btn(head, "My list", ui_list_cb, (void *)(intptr_t)LIST_SHOPPING, g_compact ? 62 : 84, g_compact ? 26 : 32);
#endif
    cmd_btn(head, LV_SYMBOL_REFRESH, refresh_cb, NULL, g_compact ? 34 : 44, g_compact ? 26 : 32);
    M.tr_msg = wrap_label(col, F.body, T->dim, "");

    M.tr_body = ui_box(col);
    lv_obj_set_width(M.tr_body, LV_PCT(100));
    lv_obj_set_flex_grow(M.tr_body, 1);
    lv_obj_set_height(M.tr_body, 1);
    lv_obj_set_flex_flow(M.tr_body, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(M.tr_body, gap, 0);
    lv_obj_t *here = panel(M.tr_body, "here", 1, false);
    // The name gets the room: prices and stock are a few digits.
    // Prices are per SCU; stock is what it sells, wanted what it buys.
    static const int pc5[5] = {7, 3, 3, 3, 3};
    lv_obj_t *hr = M.tr_hh = grid_row(here, 5, pc5, NULL, T->dim);
    static const char *h5[5] = {"Commodity", "Buy", "Sell", "Stock", "Wanted"};   // prices per SCU, stock in SCU
    for (int c = 0; c < 5; c++) ui_set_text(lv_obj_get_child(hr, c), ui_up(h5[c]));
    // Every commodity the terminal trades (up to 14); the list scrolls when they don't all fit.
    int rows = g_h < 300 ? 8 : 14;
    lv_obj_t *list = ui_box(here);
    lv_obj_set_width(list, LV_PCT(100));
    lv_obj_set_flex_grow(list, 1);
    lv_obj_set_height(list, 1);
    lv_obj_set_flex_flow(list, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(list, lv_obj_get_style_pad_row(here, 0), 0);
    lv_obj_add_flag(list, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scroll_dir(list, LV_DIR_VER);
    for (int i = 0; i < rows; i++) grid_row(list, 5, pc5, M.tr_rows[i], T->text);
    lv_obj_t *runs = panel(M.tr_body, "best runs", 1, false);
    static const int pc3[3] = {8, 3, 4};
    lv_obj_t *rh = M.tr_rh = grid_row(runs, 3, pc3, NULL, T->dim);
    static const char *h3[3] = {"Run", "aUEC/SCU", "Full hold"};
    for (int c = 0; c < 3; c++) ui_set_text(lv_obj_get_child(rh, c), ui_up(h3[c]));
    // Each run takes two lines: the commodity, and where to take it underneath.
    for (int i = 0; i < (g_compact ? 2 : 4); i++) {
        lv_obj_t *r = grid_row(runs, 3, pc3, M.tr_routes[i], T->text);
        lv_obj_set_style_pad_bottom(r, g_compact ? 1 : 3, 0);
        // the commodity, where to, and what the figures assume (on two lines where there's room)
        lv_obj_set_height(M.tr_routes[i][0], 4 * lv_font_get_line_height(lv_obj_get_style_text_font(M.tr_routes[i][0], 0)));
    }
    M.tr_chain = wrap_label(runs, F.small, T->dim, "Prices: UEX, reported by players");
    // As many runs as the panel has room for (themes with taller frames fit fewer): first the
    // figures go back to one line, then runs go.
    lv_obj_update_layout(runs);
    if (lv_obj_get_scroll_bottom(runs) > 0)
        for (int i = 0; i < (g_compact ? 2 : 4); i++)
            lv_obj_set_height(M.tr_routes[i][0], 3 * lv_font_get_line_height(lv_obj_get_style_text_font(M.tr_routes[i][0], 0)));
    lv_obj_update_layout(runs);
    for (int i = (g_compact ? 2 : 4) - 1; i > 0 && lv_obj_get_scroll_bottom(runs) > 0; i--) {
        lv_obj_delete(lv_obj_get_parent(M.tr_routes[i][0]));
        for (int c = 0; c < 3; c++) M.tr_routes[i][c] = NULL;
        lv_obj_update_layout(runs);
    }
}

static void update_trade(void) {
    int st = vmfd_i(VF_TRADE_STATE, 0);
    const char *msg = NULL;
    switch (st) {
        case 0: msg = "Trade prices are off. Start the bridge with --trade to fetch them from UEX."; break;
        case 1: msg = "Fetching prices..."; break;
        case 3: msg = "No UEX trade terminal found where you are."; break;
        case 4: msg = "Couldn't reach UEX. The bridge will try again when you move."; break;
        default: break;
    }
    ui_set_text(M.tr_msg, msg ? msg : "");
    show(M.tr_msg, msg != NULL);
    show(M.tr_body, st == 2);
    const char *w = vmfd_get_s(VF_TRADE_WHERE);
    ui_set_text(M.tr_where, w && *w ? w : "--");
    char b[176];
    int scu = vmfd_i(VF_CARGO_SCU, -1);
    {
        // Whose hold: "Hull A · 64 SCU", "(last ship)" on foot.
        char hs[FMAX][FLEN];
        int hn = split(vmfd_get_s(VF_TRD_HOLD_SHIP), hs);
        if (scu > 0 && hn >= 2) snprintf(b, sizeof b, "%s %s %d SCU%s", hs[0], "\xC2\xB7", scu, atoi(hs[1]) ? " (last ship)" : "");
        else if (scu > 0) snprintf(b, sizeof b, "%d SCU", scu);
        else snprintf(b, sizeof b, "No hold known");
    }
    ui_chip_set(M.tr_cargo, b, SEV_NONE);
    int age = vmfd_i(VF_TRADE_AGE_MIN, -1);
    if (age >= 0) { if (age < 120) snprintf(b, sizeof b, "%d min old", age); else snprintf(b, sizeof b, "%d h old", age / 60); }
    else snprintf(b, sizeof b, "--");
    ui_chip_set(M.tr_age, b, age > 720 ? SEV_CAUTION : SEV_NONE);
    if (st != 2) return;
    for (int i = 0; i < 14 && M.tr_rows[i][0]; i++) {
        char f[FMAX][FLEN];
        int n = split(vmfd_get_s((uint16_t)(i < 8 ? VF_TRADE0 + i : VF_TRADE8 + (i - 8))), f);
        lv_obj_t *row = lv_obj_get_parent(M.tr_rows[i][0]);
        if (n < 5) { for (int c = 0; c < 5; c++) ui_set_text(M.tr_rows[i][c], ""); lv_obj_add_flag(row, LV_OBJ_FLAG_HIDDEN); continue; }
        lv_obj_remove_flag(row, LV_OBJ_FLAG_HIDDEN);
        ui_set_text(M.tr_rows[i][0], f[0]);
        price(b, sizeof b, f[1]); ui_set_text(M.tr_rows[i][1], b);
        price(b, sizeof b, f[2]); ui_set_text(M.tr_rows[i][2], b);
        for (int c = 0; c < 2; c++) {
            long v = atol(f[3 + c]);
            if (v > 0) ui_fmt_thousands(b, sizeof b, v); else snprintf(b, sizeof b, "-");
            ui_set_text(M.tr_rows[i][3 + c], b);
        }
        ui_set_color(M.tr_rows[i][1], atol(f[1]) > 0 ? T->accent : T->dim);
        ui_set_color(M.tr_rows[i][2], atol(f[2]) > 0 ? T->ok : T->dim);
    }
    // The trade copilot (runs by profit per hour, with a time for each) when the bridge has it.
    const char *best = vmfd_get_s(VF_TRD_BEST);
    bool co = best && *best;
    // Headings in their long forms where they fit, short ones where they don't.
    if (M.tr_hh) {
        static const char *const f5[5][2] = {{"Commodity", "Item"}, {"Buy", "Buy"}, {"Sell", "Sell"}, {"Stock", "Stk"}, {"Wanted", "Want"}};
        for (int c = 0; c < 5; c++) text_fit(lv_obj_get_child(M.tr_hh, c), f5[c], 2);
    }
    if (M.tr_rh) {
        static const char *const h3[3][2] = {{"Run", "Run"}, {"aUEC/SCU", "/SCU"}, {"Full hold", "Hold"}};
        static const char *const hc[3][2] = {{"Run (time)", "Run"}, {"Profit", "Profit"}, {"Per hour", "/h"}};
        for (int c = 0; c < 3; c++) text_fit(lv_obj_get_child(M.tr_rh, c), co ? hc[c] : h3[c], 2);
    }
    if (M.tr_chain) {
        const char *ch = vmfd_get_s(VF_TRD_CHAIN), *fit = vmfd_get_s(VF_TRD_FIT);
        if (co && ch && *ch) {
            const char *bar = strrchr(ch, '|');
            char ph[24] = "";
            if (bar) price(ph, sizeof ph, bar + 1);
            int wl = bar ? (int)(bar - ch) : (int)strlen(ch);
            snprintf(b, sizeof b, "Round trip: %.*s, %s/h%s%s", wl, ch, ph, fit && *fit ? ". Fits " : "", fit && *fit ? fit : "");
        } else snprintf(b, sizeof b, "Prices: UEX, reported by players");
        ui_set_text(M.tr_chain, b);
        ui_set_color(M.tr_chain, co ? T->text : T->dim);
    }
    for (int i = 0; co && i < 6 && M.tr_routes[i][0]; i++) {
        // "From → To|commodity|profit|minutes|per hour|SCU"
        char f[FMAX][FLEN];
        int n = i < 4 ? split(vmfd_get_s((uint16_t)(VF_TRD_BEST + i)), f) : 0;
        if (n < 5) { for (int c = 0; c < 3; c++) ui_set_text(M.tr_routes[i][c], ""); continue; }
        const char *to = strstr(f[0], "\xE2\x86\x92");
        char run[200], why[96] = "";
        // What the figures assume: "SCU|limit|cost|buy|sell|margin|demand".
        char d[FMAX][FLEN];
        if (split(vmfd_get_s((uint16_t)(VF_TRD_DET0 + i)), d) >= 6) {
            const char *lim = d[1][0] == 'h' ? "hold full" : d[1][0] == 's' ? "all in stock" : d[1][0] == 'd' ? "all they want"
                            : d[1][0] == 'w' ? "what you can afford" : "all on offer";
            char cost[24], mg[24];
            price(cost, sizeof cost, d[2]);
            price(mg, sizeof mg, d[5]);
            if (atol(d[0]) <= 0) snprintf(why, sizeof why, "Costs more than you have");
            else if (g_compact) snprintf(why, sizeof why, "%s SCU, %s", d[0], lim);
            else snprintf(why, sizeof why, "%s SCU, %s \xC2\xB7 costs %s \xC2\xB7 +%s/SCU", d[0], lim, cost, mg);
        }
        snprintf(run, sizeof run, "%s\n" LV_SYMBOL_RIGHT " %s, %s min\n%s", f[1], to ? to + 4 : f[0], f[3], why);
        ui_set_text(M.tr_routes[i][0], run);
        price(b, sizeof b, f[2]); ui_set_text(M.tr_routes[i][1], b);
        price(b, sizeof b, f[4]); ui_set_text(M.tr_routes[i][2], b);
        ui_set_color(M.tr_routes[i][2], T->ok);
    }
    for (int i = 0; !co && i < 6 && M.tr_routes[i][0]; i++) {
        char f[FMAX][FLEN];
        int n = split(vmfd_get_s((uint16_t)(VF_ROUTE0 + i)), f);
        if (n < 5) { for (int c = 0; c < 3; c++) ui_set_text(M.tr_routes[i][c], ""); continue; }
        char run[100];
        snprintf(run, sizeof run, "%s\n" LV_SYMBOL_RIGHT " %s", f[0], f[1]);
        ui_set_text(M.tr_routes[i][0], run);
        price(b, sizeof b, f[2]); ui_set_text(M.tr_routes[i][1], b);
        price(b, sizeof b, f[3]); ui_set_text(M.tr_routes[i][2], b);
        ui_set_color(M.tr_routes[i][2], T->ok);
    }
}

// ---- Wing -----------------------------------------------------------------------------------------------------

static void ping_cb(lv_event_t *e) {
    int i = (int)(intptr_t)lv_event_get_user_data(e);
    vmfd_send_wing_ping(i < 0 ? "" : M.w_names[i]);
    ui_toast(i < 0 ? "Pinged the wing" : "Ping sent", SEV_NONE);
}

static lv_obj_t *mini_bar(lv_obj_t *parent, uint32_t col) {
    lv_obj_t *b = lv_bar_create(parent);
    lv_obj_set_height(b, g_compact ? 4 : 6);
    lv_obj_set_flex_grow(b, 1);
    lv_obj_set_width(b, 1);
    lv_bar_set_range(b, 0, 100);
    lv_obj_set_style_radius(b, 0, 0);
    lv_obj_set_style_radius(b, 0, LV_PART_INDICATOR);
    lv_obj_set_style_bg_color(b, C(T->panel2), 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(b, C(col), LV_PART_INDICATOR);
    return b;
}

static void crew_call_cb(lv_event_t *e) {
    const char *t = lv_event_get_user_data(e);
    vmfd_send_crew(2, t);
    ui_toast("Sent to your crew", SEV_NONE);
}

static void update_crew(void) {
    bool on = vmfd_b(VF_CREW_ON);
    show(M.c_box, on);
    if (!on) return;
    const char *seat = vmfd_get_s(VF_CREW_SEAT);
    char b[128];
    snprintf(b, sizeof b, "%s %s", ui_up("Crew, your seat:"), seat && *seat ? ui_up(seat) : "--");
    ui_set_text(M.c_title, b);
    int64_t gms = 0;
    vmfd_get_l(VF_GAME_TIME_MS, &gms);
    long nowu = (long)(gms / 1000);
    for (int i = 0; i < 4; i++) {
        if (!M.c_rows[i]) continue;
        char f[FMAX][FLEN];
        int k = split(vmfd_get_s((uint16_t)(VF_CREW0 + i)), f);
        if (k < 2) { show(M.c_rows[i], false); continue; }
        long ts = k >= 4 ? atol(f[3]) : 0;
        long ago = nowu > 0 && ts > 0 ? nowu - ts : -1;
        if (k >= 3 && f[2][0] && ago >= 0 && ago < 600) snprintf(b, sizeof b, "%s (%s): %s, %lds ago", f[0], f[1], f[2], ago);
        else if (k >= 3 && f[2][0]) snprintf(b, sizeof b, "%s (%s): %s", f[0], f[1], f[2]);
        else snprintf(b, sizeof b, "%s (%s)", f[0], f[1]);
        ui_set_text(M.c_rows[i], b);
        show(M.c_rows[i], true);
    }
    const char *note = vmfd_get_s(VF_CREW_NOTE);
    ui_set_text(M.c_note, note ? note : "");
    show(M.c_note, note && *note);
}

static void build_wing(void) {
    int gap = UI_PAD;
    lv_obj_t *col = ui_box(s_content);
    lv_obj_set_size(col, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(col, gap, 0);
    lv_obj_t *head = ui_box(col);
    lv_obj_set_size(head, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(head, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(head, 6, 0);
    M.w_state = ui_label(head, F.value, T->text, "--");
    lv_obj_set_flex_grow(M.w_state, 1);
    lv_obj_set_width(M.w_state, 1);
    one_line(M.w_state);
    M.w_pingall = cmd_btn(head, "Ping all", ping_cb, (void *)(intptr_t)-1, g_compact ? 84 : 110, g_compact ? 26 : 34);
    M.w_msg = wrap_label(col, F.body, T->dim, "");

    // Crew mode: seats, calls and the crew's note; the call buttons send what you press.
    M.c_box = ui_box(col);
    lv_obj_set_size(M.c_box, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(M.c_box, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(M.c_box, 2, 0);
    M.c_title = line_label(M.c_box, F.label, T->accent, "");
    for (int i = 0; i < (g_compact ? 2 : 4); i++) M.c_rows[i] = line_label(M.c_box, F.small, T->text, "");
    M.c_note = wrap_label(M.c_box, F.small, T->caution, "");
    lv_obj_t *calls = ui_box(M.c_box);
    lv_obj_set_size(calls, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(calls, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_column(calls, 4, 0);
    lv_obj_set_style_pad_row(calls, 4, 0);
    static const char *CALLS[4] = {"Shields ready", "Need repairs", "Target down", "On my way"};
    for (int i = 0; i < (g_compact ? 2 : 4); i++) cmd_btn(calls, CALLS[i], crew_call_cb, (void *)CALLS[i], g_compact ? 110 : 140, g_compact ? 26 : 34);
    lv_obj_add_flag(M.c_box, LV_OBJ_FLAG_HIDDEN);

    lv_obj_t *grid = ui_box(col);
    lv_obj_set_width(grid, LV_PCT(100));
    lv_obj_set_flex_grow(grid, 1);
    lv_obj_set_height(grid, 1);
    lv_obj_set_flex_flow(grid, LV_FLEX_FLOW_ROW_WRAP);
    lv_obj_set_style_pad_column(grid, gap, 0);
    lv_obj_set_style_pad_row(grid, gap, 0);
    lv_obj_add_flag(grid, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scrollbar_mode(grid, LV_SCROLLBAR_MODE_OFF);
    lv_obj_update_layout(s_content);
    int cw = (lv_obj_get_content_width(s_content) - gap) / 2;
    for (int i = 0; i < 6; i++) {
        lv_obj_t *card = ui_panel(grid, NULL);
        lv_obj_t *outer = lv_obj_get_parent(card);
        lv_obj_set_size(outer, cw, LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(card, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(card, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(card, 6, 0);
        M.w_cards[i] = outer;
        lv_obj_t *names = ui_box(card);
        lv_obj_set_height(names, LV_SIZE_CONTENT);
        lv_obj_set_flex_grow(names, 1);
        lv_obj_set_width(names, 1);
        lv_obj_set_flex_flow(names, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_style_pad_row(names, 1, 0);
        lv_obj_t *top = ui_box(names);
        lv_obj_set_size(top, LV_PCT(100), LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(top, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(top, LV_FLEX_ALIGN_SPACE_BETWEEN, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(top, 4, 0);
        M.w_handle[i] = ui_label(top, F.body, T->text, "");
        lv_obj_set_flex_grow(M.w_handle[i], 1);
        lv_obj_set_width(M.w_handle[i], 1);
        one_line(M.w_handle[i]);
        M.w_seen[i] = ui_label(top, F.small, T->dim, "");
        lv_obj_set_width(M.w_seen[i], LV_SIZE_CONTENT);
        M.w_ship[i] = line_label(names, F.small, T->text, "");
        M.w_place[i] = line_label(names, F.small, T->dim, "");
        M.w_bars[i] = ui_box(names);
        lv_obj_set_size(M.w_bars[i], LV_PCT(100), LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(M.w_bars[i], LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(M.w_bars[i], LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(M.w_bars[i], 4, 0);
        lv_obj_set_style_pad_top(M.w_bars[i], 2, 0);
        M.w_shd[i] = mini_bar(M.w_bars[i], T->accent);
        M.w_hull[i] = mini_bar(M.w_bars[i], T->ok);
        M.w_bell[i] = cmd_btn(card, LV_SYMBOL_BELL, ping_cb, (void *)(intptr_t)i, g_compact ? 34 : 44, g_compact ? 26 : 32);
    }
    M.w_note = wrap_label(col, F.small, T->dim, "");
    M.w_crew = wrap_label(col, F.body, T->text, "");
}

static void update_wing(void) {
    update_crew();
    int st = vmfd_i(VF_WING_STATE, 0);
    int src = vmfd_i(VF_WING_SRC, 0);
    bool sg = src == 2;
    const char *name = vmfd_get_s(VF_WING_NAME);
    int n = vmfd_i(VF_WING_N, 0);
    char b[176];
    static const char *relay_states[4] = {"off", "connecting", "online", "relay unreachable"};
    static const char *sg_states[4] = {"off", "connecting", "online", "Starglance"};
    if (sg && st == 3) snprintf(b, sizeof b, "%s", ui_up("Starglance"));
    else snprintf(b, sizeof b, "%s  %s  %d", name && *name ? ui_up(name) : ui_up("Wing"), (sg ? sg_states : relay_states)[st & 3], n);
    ui_set_text(M.w_state, b);
    const char *msg = NULL;
    if (st == 0) msg = "Wing is off. Start the bridge with --starglance to show your Starglance wing, or with --wing HOST:7741 --wing-key \"your phrase\" --wing-handle NAME for pings.";
    else if (sg && st == 3) msg = name && *name ? name : "Starglance isn't answering.";
    else if (n == 0) msg = sg ? "No one in your wing is online." : "No wingmates online.";
    ui_set_text(M.w_msg, msg ? msg : "");
    show(M.w_msg, msg != NULL);
    show(M.w_pingall, !sg);
    ui_set_text(M.w_note, sg ? "From Starglance on this PC: what your wingmates share with your fleet."
                             : "Your wing sees your handle and your pings, nothing from the game.");
    {
        // Your party and who's aboard, from the game's own notices (Game.log).
        const char *party = vmfd_get_s(VF_CREW_PARTY), *ab = vmfd_get_s(VF_CREW_ABOARD);
        char c[176] = "";
        size_t n = 0;
        if (party && *party) n += snprintf(c + n, sizeof c - n, "Party: %s", party);
        if (ab && *ab && n < sizeof c) {
            const char *bar = strchr(ab, '|');
            int ship = bar ? (int)(bar - ab) : (int)strlen(ab);
            snprintf(c + n, sizeof c - n, "%sAboard %.*s%s%s", n ? "\n" : "", ship, ab, bar && bar[1] ? ": " : "", bar ? bar + 1 : "");
        }
        ui_set_text(M.w_crew, c);
        show(M.w_crew, c[0] != 0);
    }
    for (int i = 0; i < 6; i++) {
        char f[FMAX][FLEN];
        int k = split(vmfd_get_s((uint16_t)(VF_WING0 + i)), f);
        show(M.w_cards[i], k >= 2);
        if (k < 2) { M.w_names[i][0] = 0; continue; }
        snprintf(M.w_names[i], FLEN, "%s", f[0]);
        ui_set_text(M.w_handle[i], f[0]);
        int age = atoi(f[1]);
        char d[FMAX][FLEN];
        int dk = sg ? split(vmfd_get_s((uint16_t)(VF_WINGB0 + i)), d) : 0;
        show(M.w_bell[i], !sg);
        show(M.w_ship[i], dk >= 1 && d[0][0]);
        show(M.w_place[i], dk >= 2 && d[1][0]);
        if (dk >= 1) ui_set_text(M.w_ship[i], d[0]);
        if (dk >= 2) {
            if (d[1][0] == '>') snprintf(b, sizeof b, LV_SYMBOL_RIGHT " %s", d[1] + 1);
            else snprintf(b, sizeof b, "%s", d[1]);
            ui_set_text(M.w_place[i], b);
        }
        bool has_hull = dk >= 3 && d[2][0], has_shd = dk >= 4 && d[3][0];
        show(M.w_bars[i], has_hull || has_shd);
        if (has_hull) {
            float h = fclamp((float)atof(d[2]), 0, 1);
            lv_bar_set_value(M.w_hull[i], (int)(h * 100), LV_ANIM_OFF);
            lv_obj_set_style_bg_color(M.w_hull[i], C(h < 0.35f ? T->warning : h < 0.7f ? T->caution : T->ok), LV_PART_INDICATOR);
        }
        show(M.w_hull[i], has_hull);
        if (has_shd) lv_bar_set_value(M.w_shd[i], (int)(fclamp((float)atof(d[3]), 0, 1) * 100), LV_ANIM_OFF);
        show(M.w_shd[i], has_shd);
        const char *status = dk >= 5 ? d[4] : "";
        const char *alarm = dk >= 6 ? d[5] : "";
        uint32_t scol = T->ok;
        if (sg && status[0]) {
            snprintf(b, sizeof b, "%s", status);
            if (!strcmp(status, "STALE") || !strcmp(status, "OFF")) scol = T->dim;
            else if (!strcmp(status, "DOWN")) scol = T->warning;
            else if (!strcmp(status, "QT")) scol = T->accent;
        } else if (age < 10) {
            snprintf(b, sizeof b, "%s", sg ? "" : "online");
        } else {
            snprintf(b, sizeof b, "%ds", age);
            scol = T->dim;
        }
        if (sg && age >= 10 && status[0]) snprintf(b + strlen(b), sizeof b - strlen(b), " %ds", age > 999 ? 999 : age);
        ui_set_text(M.w_seen[i], b);
        ui_set_color(M.w_seen[i], scol);
        lv_obj_t *card = lv_obj_get_child(M.w_cards[i], 0);
        uint32_t border = !strcmp(alarm, "major") ? T->warning : !strcmp(alarm, "minor") ? T->caution : T->line;
        if (card) lv_obj_set_style_border_color(card, C(border), 0);
        lv_obj_set_style_border_color(M.w_cards[i], C(border), 0);
    }
}

// ---- Flight recorder ----------------------------------------------------------------------------------------

static void rec_cb(lv_event_t *e) {
    int op = (int)(intptr_t)lv_event_get_user_data(e);
    if (op == 1) vmfd_send_recorder(1, (uint8_t)(M.r_selected < 0 ? 0 : M.r_selected), 0);
    else if (op == 2) vmfd_send_recorder(vmfd_i(VF_REC_STATE, 0) == 2 ? 2 : 3, 0, 0);
    else if (op == 0) vmfd_send_recorder(5, 0, 0);
    else vmfd_send_recorder((uint8_t)op, 0, 0);
}

static void flight_cb(lv_event_t *e) {
    int i = (int)(intptr_t)lv_event_get_user_data(e);
    M.r_selected = i;
    vmfd_send_recorder(7, (uint8_t)i, 0);
    for (int k = 0; k < 6; k++)
        if (M.r_flights[k]) lv_obj_set_style_border_width(M.r_flights[k], k == i ? 2 : 1, 0);
}

static void scrub_cb(lv_event_t *e) {
    lv_indev_t *in = lv_indev_active();
    if (!in) return;
    int st = vmfd_i(VF_REC_STATE, 0);
    float len = vmfd_f(VF_REC_LEN_S, 0);
    if (st < 2 || len <= 0) return;
    lv_point_t p;
    lv_indev_get_point(in, &p);
    lv_area_t a;
    lv_obj_get_content_coords(lv_event_get_target(e), &a);
    float x = fclamp((float)(p.x - a.x1) / (float)lv_area_get_width(&a), 0, 1);
    uint32_t now = vmfd_millis();
    if (lv_event_get_code(e) == LV_EVENT_RELEASED || now - M.r_last_seek > 150) {
        M.r_last_seek = now;
        vmfd_send_recorder(5, 0, x * len);
    }
}

static void bar_draw_cb(lv_event_t *e) {
    lv_obj_t *o = lv_event_get_target(e);
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_content_coords(o, &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    lv_draw_rect_dsc_t r;
    lv_draw_rect_dsc_init(&r);
    r.bg_color = C(T->lamp_off);
    r.border_color = C(T->line);
    r.border_width = 1;
    r.radius = T->radius ? h / 2 : 0;
    lv_draw_rect(layer, &r, &a);
    int st = vmfd_i(VF_REC_STATE, 0);
    float pos = vmfd_f(VF_REC_POS_S, 0), len = vmfd_f(VF_REC_LEN_S, 0);
    float x = st >= 2 && len > 0 ? fclamp(pos / len, 0, 1) : st == 1 ? 1 : 0;
    if (x > 0) {
        lv_area_t f = a;
        f.x2 = a.x1 + (int)(x * (w - 1));
        r.bg_color = C(st == 1 ? T->warning : T->accent);
        r.bg_opa = st == 1 ? LV_OPA_30 : LV_OPA_60;
        r.border_width = 0;
        lv_draw_rect(layer, &r, &f);
    }
    // Event marks.
    const char *marks = vmfd_get_s(VF_REC_MARKS);
    while (marks && *marks) {
        int p = atoi(marks);
        const char *colon = strchr(marks, ':');
        char k = colon ? colon[1] : 'C';
        int mx = a.x1 + p * (w - 1) / 999;
        lv_draw_rect_dsc_t m;
        lv_draw_rect_dsc_init(&m);
        m.bg_color = C(k == 'C' || k == 'D' ? T->warning : k == 'Q' ? T->accent2 : T->ok);
        lv_area_t ma = {mx - 1, a.y1 - 2, mx + 1, a.y2 + 2};
        lv_draw_rect(layer, &m, &ma);
        const char *comma = strchr(marks, ',');
        marks = comma ? comma + 1 : NULL;
    }
}

static void build_log(void) {
    int gap = UI_PAD;
    M.r_selected = -1;
    lv_obj_t *col = ui_box(s_content);
    lv_obj_set_size(col, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(col, gap, 0);
    lv_obj_t *head = ui_box(col);
    lv_obj_set_size(head, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(head, LV_FLEX_FLOW_ROW);
    lv_obj_set_flex_align(head, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_set_style_pad_column(head, 6, 0);
    M.r_state = ui_chip(head, "IDLE");
    M.r_name = ui_label(head, F.body, T->text, "");
    lv_obj_set_flex_grow(M.r_name, 1);
    lv_obj_set_width(M.r_name, 1);
    one_line(M.r_name);
    M.r_time = ui_label(head, F.body, T->dim, "");
    M.r_bar = ui_box(col);
    lv_obj_set_size(M.r_bar, LV_PCT(100), g_compact ? 16 : 22);
    lv_obj_add_flag(M.r_bar, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_remove_flag(M.r_bar, LV_OBJ_FLAG_SCROLL_CHAIN | LV_OBJ_FLAG_GESTURE_BUBBLE);
    lv_obj_add_event_cb(M.r_bar, bar_draw_cb, LV_EVENT_DRAW_MAIN, NULL);
    lv_obj_add_event_cb(M.r_bar, scrub_cb, LV_EVENT_PRESSING, NULL);
    lv_obj_add_event_cb(M.r_bar, scrub_cb, LV_EVENT_RELEASED, NULL);
    lv_obj_t *btns = ui_box(col);
    lv_obj_set_size(btns, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(btns, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(btns, gap, 0);
    int bh = g_compact ? 26 : 34;
    lv_obj_t *b;
    b = cmd_btn(btns, LV_SYMBOL_PREV, rec_cb, (void *)(intptr_t)0, 1, bh); lv_obj_set_flex_grow(b, 1);
    M.r_play = cmd_btn(btns, LV_SYMBOL_PLAY " Play", rec_cb, (void *)(intptr_t)1, 1, bh); lv_obj_set_flex_grow(M.r_play, 2);
    b = cmd_btn(btns, LV_SYMBOL_PAUSE, rec_cb, (void *)(intptr_t)2, 1, bh); lv_obj_set_flex_grow(b, 1);
    b = cmd_btn(btns, "Live", rec_cb, (void *)(intptr_t)4, 1, bh); lv_obj_set_flex_grow(b, 2);
    M.r_rec = cmd_btn(btns, "Rec", rec_cb, (void *)(intptr_t)6, 1, bh); lv_obj_set_flex_grow(M.r_rec, 2);

    lv_obj_t *body = ui_box(col);
    lv_obj_set_width(body, LV_PCT(100));
    lv_obj_set_flex_grow(body, 1);
    lv_obj_set_height(body, 1);
    lv_obj_set_flex_flow(body, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(body, gap, 0);
    lv_obj_t *fl = panel(body, "flights", 2, false);
    lv_obj_add_flag(fl, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scrollbar_mode(fl, LV_SCROLLBAR_MODE_OFF);
    for (int i = 0; i < 6; i++) {
        M.r_flights[i] = ui_nav_btn(fl, "", flight_cb, (void *)(intptr_t)i, false);
        lv_obj_set_height(M.r_flights[i], g_compact ? 24 : 30);
        lv_obj_t *l = lv_obj_get_child(M.r_flights[i], 0);
        if (l) { lv_obj_set_width(l, LV_PCT(100)); lv_obj_set_style_text_font(l, F.small, 0); one_line(l); }
    }
    lv_obj_t *db = panel(body, "debrief", 3, false);
    lv_obj_add_flag(db, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_scrollbar_mode(db, LV_SCROLLBAR_MODE_AUTO);
    for (int i = 0; i < 8; i++) M.r_dbf[i][0] = kv(db, F.small, &M.r_dbf[i][1]);
}

static void update_log(void) {
    int st = vmfd_i(VF_REC_STATE, 0);
    static const char *names[4] = {"IDLE", "REC", "PLAYBACK", "PAUSED"};
    static const int sevs[4] = {SEV_NONE, SEV_WARNING, SEV_GOOD, SEV_CAUTION};
    ui_chip_set(M.r_state, names[st & 3], sevs[st & 3]);
    const char *n = vmfd_get_s(VF_REC_NAME);
    ui_set_text(M.r_name, n && *n ? n : (st == 0 ? "Not recording" : ""));
    char b[48], c[24];
    float pos = vmfd_f(VF_REC_POS_S, 0), len = vmfd_f(VF_REC_LEN_S, 0);
    ui_fmt_duration(b, sizeof b, pos);
    if (st >= 2) {
        ui_fmt_duration(c, sizeof c, len);
        strncat(b, " / ", sizeof b - strlen(b) - 1);
        strncat(b, c, sizeof b - strlen(b) - 1);
    }
    ui_set_text(M.r_time, st ? b : "");
    lv_obj_invalidate(M.r_bar);
    for (int i = 0; i < 6; i++) {
        char f[FMAX][FLEN];
        int k = split(vmfd_get_s((uint16_t)(VF_FLIGHT0 + i)), f);
        show(M.r_flights[i], k >= 4);
        if (k < 4) continue;
        char t[176];
        snprintf(t, sizeof t, "%s  %s  %s min", f[2], f[1], f[3]);
        lv_obj_t *l = lv_obj_get_child(M.r_flights[i], 0);
        if (l) ui_set_text(l, t);
    }
    for (int i = 0; i < 8; i++) {
        char f[FMAX][FLEN];
        int k = split(vmfd_get_s((uint16_t)(VF_DBF0 + i)), f);
        ui_set_text(M.r_dbf[i][0], k >= 2 ? f[0] : "");
        ui_set_text(M.r_dbf[i][1], k >= 2 ? f[1] : "");
    }
}

// ---- Radio -------------------------------------------------------------------------------------------------
// The station, the track and its cover (or a record when it has none), and the music's waveform,
// in step with the speakers.

static void rd_disc_cb(lv_event_t *e) {
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(lv_event_get_target_obj(e), &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a), r = (w < h ? w : h) / 2 - 2;
    int cx = (a.x1 + a.x2) / 2, cy = (a.y1 + a.y2) / 2;
    lv_draw_arc_dsc_t d;
    lv_draw_arc_dsc_init(&d);
    d.center.x = cx;
    d.center.y = cy;
    d.start_angle = 0;
    d.end_angle = 360;
    // A record: grooves, a label, and a bright arc that turns while it plays.
    for (int k = r; k > r / 3; k -= (r / 9 > 2 ? r / 9 : 2)) {
        d.radius = (uint16_t)k;
        d.width = 1;
        d.color = C(T->dim);
        d.opa = LV_OPA_50;
        lv_draw_arc(layer, &d);
    }
    d.radius = (uint16_t)(r / 3);
    d.width = (uint16_t)(r / 3);
    d.color = C(T->accent);
    d.opa = LV_OPA_COVER;
    lv_draw_arc(layer, &d);
    uint32_t spin = (vmfd_millis() / 8) % 360;
    d.radius = (uint16_t)(r - 2);
    d.width = 3;
    d.start_angle = (lv_value_precise_t)spin;
    d.end_angle = (lv_value_precise_t)((spin + 40) % 360);
    d.color = C(T->accent2);
    lv_draw_arc(layer, &d);
}

static void rd_wave_cb(lv_event_t *e) {
    lv_layer_t *layer = lv_event_get_layer(e);
    lv_area_t a;
    lv_obj_get_coords(lv_event_get_target_obj(e), &a);
    int w = lv_area_get_width(&a), h = lv_area_get_height(&a);
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = C(T->line);
    d.bg_opa = LV_OPA_40;
    lv_area_t axis = {a.x1, (a.y1 + a.y2) / 2, a.x2, (a.y1 + a.y2) / 2};
    if (vmfd_i(VF_RADIO_WAVE_STYLE, 0) != 2) lv_draw_rect(layer, &d, &axis);   // the equaliser has no middle line
    int mid = (a.y1 + a.y2) / 2, half = h / 2 - 2;
    if (vmfd_i(VF_RADIO_WAVE_STYLE, 0) == 2) {
        // A 32-band graphic equaliser, 40 Hz to 16 kHz: segmented bars that rise at once and fall
        // smoothly, each with a cap that holds its peak a moment and then drops.
        enum { NE = 32 };
        static float shown[NE], peak[NE];
        static uint32_t peak_at[NE], last;
        uint32_t now = vmfd_millis();
        float dt = last ? (float)(uint32_t)(now - last) / 1000.0f : 0;
        if (dt > 0.2f) dt = 0.2f;
        last = now;
        const char *eq = vmfd_get_s(VF_RADIO_EQ);
        bool on = vmfd_b(VF_RADIO_ON);
        for (int k = 0; k < NE; k++) {
            float want = (on && eq && (int)strlen(eq) > k) ? (float)((eq[k] - '0') & 63) / 63.0f : 0;
            if (want > shown[k]) shown[k] = want;
            else shown[k] -= (shown[k] - want) * (1 - expf(-dt * 9.0f)) + dt * 0.15f;
            if (shown[k] < 0) shown[k] = 0;
            if (shown[k] >= peak[k]) { peak[k] = shown[k]; peak_at[k] = now; }
            else if ((uint32_t)(now - peak_at[k]) > 600) peak[k] -= dt * 0.6f;
            if (peak[k] < shown[k]) peak[k] = shown[k];
        }
        int gap = w / NE > 6 ? 2 : 1;
        int bw = (w - gap * (NE - 1)) / NE;
        if (bw < 1) bw = 1;
        int x0 = a.x1 + (w - (bw * NE + gap * (NE - 1))) / 2;
        int segs = h / 7 < 8 ? 8 : h / 7 > 24 ? 24 : h / 7;
        int sh = h / segs;
        int sgap = sh > 4 ? 1 : 0;
        d.radius = 0;
        for (int k = 0; k < NE; k++) {
            int x = x0 + k * (bw + gap);
            int lit = (int)(shown[k] * segs + 0.5f);
            for (int g = 0; g < segs; g++) {
                int y2 = a.y2 - g * sh, y1 = y2 - sh + 1 + sgap;
                float frac = (float)g / (float)segs;
                bool hot = frac >= 0.75f;
                d.bg_color = C(hot ? T->accent2 : T->accent);
                d.bg_opa = g < lit ? LV_OPA_COVER : LV_OPA_10;
                lv_area_t r = {x, y1, x + bw - 1, y2};
                lv_draw_rect(layer, &d, &r);
            }
            int pg = (int)(peak[k] * segs + 0.5f) - 1;
            if (pg >= 0 && pg >= lit - 1) {
                // The cap: a thin bar along the top of the peak's segment.
                int top = a.y2 - pg * sh - sh + 1 + sgap, ch = sh > 5 ? sh / 3 : 2;
                d.bg_color = C(T->text);
                d.bg_opa = LV_OPA_COVER;
                lv_area_t cap = {x, top, x + bw - 1, top + ch - 1};
                lv_draw_rect(layer, &d, &cap);
            }
        }
        return;
    }
    if (vmfd_i(VF_RADIO_WAVE_STYLE, 0) == 1) {
        // Fine, like a DJ deck's waveform: the last 4 s (160 bars of 25 ms) as one solid shape
        // mirrored about the middle, in three layers from the outside in. The levels come
        // square-rooted (for the bars style), so they're squared back, and the shape is scaled
        // between the quietest and loudest moment on screen: each beat stands up as a spike that
        // falls away, with gaps between, however loud the track is mastered.
        enum { NB = 160 };
        float lv, v[NB], lo = 1e9f, hi = 0;
        if (!fx_radio_level(0, &lv)) return;
        for (int i = 0; i < NB; i++) {
            fx_radio_level((float)(NB - 1 - i), &lv);
            v[i] = lv * lv;
            if (v[i] > hi) hi = v[i];
            if (v[i] > 0.0005f && v[i] < lo) lo = v[i];
        }
        if (hi < 0.002f) return;
        if (lo > hi) lo = 0;
        lo *= 0.85f;
        float span = hi - lo < 0.02f ? 0.02f : hi - lo;
        // With the bridge's lows, mids and highs, each bar is three layers over each other, as on
        // a DJ deck: lows at the back, mids, then highs in front, each as tall as its share (the
        // strongest of the three takes the bar's full height). Without them, three layers inside
        // each other.
        static const float layer_k[3] = {1.0f, 0.68f, 0.38f};
        uint32_t layer_c[3] = {T->accent2, T->accent, T->text};
        static const lv_opa_t layer_o[3] = {LV_OPA_COVER, LV_OPA_COVER, LV_OPA_80};
        d.radius = 0;
        for (int k = 0; k < 3; k++) {
            d.bg_color = C(layer_c[k]);
            d.bg_opa = layer_o[k];
            for (int i = 0; i < NB; i++) {
                if (v[i] <= 0) continue;
                float u = (v[i] - lo) / span;
                if (u < 0) u = 0;
                u = powf(u, 1.4f);                       // more room between the hits
                float share = layer_k[k], bd[3];
                if (fx_radio_bands((float)(NB - 1 - i), bd)) {
                    float e[3], top = 0;
                    for (int j = 0; j < 3; j++) { e[j] = bd[j] * bd[j]; if (e[j] > top) top = e[j]; }
                    share = top > 0 ? sqrtf(e[k] / top) : 0;
                }
                int bh = (int)(u * share * half);
                if (bh < 1) { if (k) continue; bh = 1; }
                int x0 = a.x1 + i * w / NB, x1 = a.x1 + (i + 1) * w / NB - 1;
                if (x1 < x0) x1 = x0;
                lv_area_t r = {x0, mid - bh, x1, mid + bh};
                lv_draw_rect(layer, &d, &r);
            }
        }
        return;
    }
    int bw = w / 90 < 2 ? 2 : w / 90, gap = bw > 3 ? bw / 2 : 1;
    int n = w / (bw + gap);
    // Newest on the right, the last few seconds scrolling left; brighter as it comes in.
    for (int i = 0; i < n; i++) {
        float ago = (float)(n - 1 - i) * 0.5f, lv;
        if (!fx_radio_level(ago, &lv)) return;
        int bh = (int)(lv * half);
        if (bh < 1) bh = 1;
        float fresh = (float)i / (float)n;
        d.bg_color = C(fresh > 0.85f ? T->accent2 : T->accent);
        d.bg_opa = (lv_opa_t)(LV_OPA_COVER * (0.3f + 0.7f * fresh));
        d.radius = bw / 2;
        int x = a.x1 + i * (bw + gap);
        lv_area_t r = {x, mid - bh, x + bw - 1, mid + bh};
        lv_draw_rect(layer, &d, &r);
    }
}

static void rd_wave_tap_cb(lv_event_t *e);

static void rd_station_cb(lv_event_t *e) {
    char a[40];
    snprintf(a, sizeof a, "starscreen_radio_station_%d", (int)(intptr_t)lv_event_get_user_data(e));
    vmfd_send_action(a, 0);
}

// The stations, a logo and a short name each, in a row that swipes sideways.
static void rd_stations(const char *names) {
    snprintf(M.rd_names, sizeof M.rd_names, "%s", names);
    lv_obj_clean(M.rd_strip);
    M.rd_n = 0;
    M.rd_at = -1;
    M.rd_logos_gen = -1;
    const char *p = M.rd_names;
    while (*p && M.rd_n < RD_STATIONS) {
        const char *q = strchr(p, '|');
        int len = q ? (int)(q - p) : (int)strlen(p), i = M.rd_n++;
        char nm[24];
        snprintf(nm, sizeof nm, "%.*s", len, p);
        lv_obj_t *b = lv_button_create(M.rd_strip);
        lv_obj_remove_style_all(b);
        lv_obj_set_flex_flow(b, LV_FLEX_FLOW_COLUMN);
        lv_obj_set_style_pad_row(b, 2, 0);
        lv_obj_remove_flag(b, LV_OBJ_FLAG_GESTURE_BUBBLE);
        lv_obj_add_event_cb(b, rd_station_cb, LV_EVENT_CLICKED, (void *)(intptr_t)i);
        M.rd_tile[i] = b;
#ifdef VMFD_LV_BUILTIN_MEM
        // No pictures on these: the names, as buttons.
        lv_obj_set_size(b, LV_SIZE_CONTENT, LV_PCT(100));
        lv_obj_set_style_pad_hor(b, 8, 0);
        lv_obj_set_flex_align(b, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_border_width(b, 1, 0);
        M.rd_logo[i] = NULL;
        M.rd_name[i] = ui_label(b, F.small, T->text, nm);
#else
        lv_obj_set_size(b, M.rd_size, LV_SIZE_CONTENT);
        lv_obj_t *box = ui_box(b);
        lv_obj_set_size(box, M.rd_size, M.rd_size);
        lv_obj_remove_flag(box, LV_OBJ_FLAG_CLICKABLE);
        lv_obj_set_style_border_width(box, g_compact ? 2 : 3, 0);
        M.rd_logo[i] = lv_image_create(box);
        lv_obj_center(M.rd_logo[i]);
        lv_obj_add_flag(M.rd_logo[i], LV_OBJ_FLAG_HIDDEN);
        M.rd_name[i] = ui_label(b, F.small, T->text, nm);
        lv_obj_set_width(M.rd_name[i], M.rd_size);
        lv_label_set_long_mode(M.rd_name[i], LV_LABEL_LONG_DOT);
        lv_obj_set_height(M.rd_name[i], lv_font_get_line_height(F.small));
#endif
        if (!q) break;
        p = q + 1;
    }
}

static void rd_strip_update(void) {
    char names[130];
    const char *a = vmfd_get_s(VF_RADIO_STATIONS), *b = vmfd_get_s(VF_RADIO_STATIONS2);
    snprintf(names, sizeof names, "%s%s", a ? a : "", b ? b : "");
    if (strcmp(names, M.rd_names)) rd_stations(names);
    // (An older StarScreen on the PC sends no list: no row.)
    if ((M.rd_n == 0) != lv_obj_has_flag(M.rd_strip, LV_OBJ_FLAG_HIDDEN)) {
        if (M.rd_n) lv_obj_remove_flag(M.rd_strip, LV_OBJ_FLAG_HIDDEN);
        else lv_obj_add_flag(M.rd_strip, LV_OBJ_FLAG_HIDDEN);
    }
    if (!M.rd_n) return;
#ifndef VMFD_LV_BUILTIN_MEM
    vmfd_planet_t pp;
    bool has = vmfd_planet(15, &pp) && pp.w > 0;
    int32_t gen = has ? (int32_t)pp.gen : -2;
    if (gen != M.rd_logos_gen) {
        M.rd_logos_gen = gen;
        static lv_image_dsc_t pic[RD_STATIONS];
        for (int i = 0; i < M.rd_n; i++) {
            if (!has || (i + 1) * pp.w > pp.h) { lv_obj_add_flag(M.rd_logo[i], LV_OBJ_FLAG_HIDDEN); continue; }
            memset(&pic[i], 0, sizeof pic[i]);
            pic[i].header.magic = LV_IMAGE_HEADER_MAGIC;
            pic[i].header.cf = LV_COLOR_FORMAT_RGB565;
            pic[i].header.w = pic[i].header.h = (uint32_t)pp.w;
            pic[i].header.stride = (uint32_t)pp.w * 2;
            pic[i].data = (const uint8_t *)(pp.px + (size_t)i * pp.w * pp.w);
            pic[i].data_size = (uint32_t)pp.w * pp.w * 2;
            lv_image_cache_drop(&pic[i]);
            lv_image_set_src(M.rd_logo[i], &pic[i]);
            int in = M.rd_size - 2 * (g_compact ? 2 : 3);
            // Rounded up, so no line of the page shows along an edge.
            lv_image_set_scale(M.rd_logo[i], (uint32_t)((256L * in + pp.w - 1) / pp.w));
            lv_obj_set_size(M.rd_logo[i], in, in);
            lv_image_set_inner_align(M.rd_logo[i], LV_IMAGE_ALIGN_CENTER);
            lv_obj_center(M.rd_logo[i]);
            lv_obj_remove_flag(M.rd_logo[i], LV_OBJ_FLAG_HIDDEN);
        }
    }
#endif
    int32_t at = 0;
    vmfd_get_i(VF_RADIO_STATION_AT, &at);
    if (at == M.rd_at) return;
    bool first = M.rd_at < 0;
    M.rd_at = at;
    for (int i = 0; i < M.rd_n; i++) {
        bool on = i == at;
        lv_obj_t *frame = M.rd_logo[i] ? lv_obj_get_parent(M.rd_logo[i]) : M.rd_tile[i];
        lv_obj_set_style_border_color(frame, C(on ? T->accent : T->line), 0);
        lv_obj_set_style_border_opa(frame, on || !M.rd_logo[i] ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
        lv_obj_set_style_text_color(M.rd_name[i], C(on ? T->accent : T->text), 0);
    }
    // One picked by voice may be off the end of the row.
    if (at < M.rd_n) {
        lv_obj_update_layout(M.rd_strip);
        lv_obj_scroll_to_view(M.rd_tile[at], first ? LV_ANIM_OFF : LV_ANIM_ON);
    }
}

static void build_radio(void) {
    lv_obj_t *col = ui_box(s_content);
    lv_obj_set_size(col, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(col, UI_PAD, 0);
    lv_obj_t *top = ui_box(col);
    lv_obj_set_width(top, LV_PCT(100));
    lv_obj_set_height(top, 1);
    lv_obj_set_flex_grow(top, 3);
    lv_obj_set_flex_flow(top, ui_portrait() ? LV_FLEX_FLOW_COLUMN : LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(top, UI_PAD * 2, 0);
    lv_obj_set_style_pad_row(top, UI_PAD, 0);
    lv_obj_set_flex_align(top, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
    lv_obj_update_layout(s_content);
    int ch = lv_obj_get_content_height(s_content), cw = lv_obj_get_content_width(s_content);
    // The stations: five and a bit across, so it's plain there are more to swipe to.
#ifdef VMFD_LV_BUILTIN_MEM
    int strip = lv_font_get_line_height(F.small) + 10;
#else
    int across = ui_portrait() ? cw * 10 / 33 : cw * 10 / 56, tall = ui_portrait() ? ch / 6 : ch * 3 / 10;
    M.rd_size = across < tall ? across : tall;
    if (M.rd_size > 144) M.rd_size = 144;   // the logos come 96 across: no bigger than they look good
    int strip = M.rd_size + 2 + lv_font_get_line_height(F.small);
#endif
    ch -= strip + UI_PAD;
    // No taller than its share of the page: a cover past its box made the page's text smaller.
    int side = ui_portrait() ? cw * 2 / 3 : (ch - UI_PAD) * 3 / 5 - 1;
    if (!ui_portrait() && side > cw * 2 / 5) side = cw * 2 / 5;
    if (ui_portrait() && side > ch * 2 / 5) side = ch * 2 / 5;
    if (side < 40) side = 40;
    M.rd_box = ui_box(top);
    lv_obj_set_size(M.rd_box, side, side);
    M.rd_disc = lv_obj_create(M.rd_box);
    lv_obj_remove_style_all(M.rd_disc);
    lv_obj_set_size(M.rd_disc, LV_PCT(100), LV_PCT(100));
    lv_obj_add_event_cb(M.rd_disc, rd_disc_cb, LV_EVENT_DRAW_MAIN, NULL);
    M.rd_art = lv_image_create(M.rd_box);
    lv_obj_center(M.rd_art);
    lv_obj_add_flag(M.rd_art, LV_OBJ_FLAG_HIDDEN);
    lv_obj_t *txt = ui_box(top);
    lv_obj_set_height(txt, LV_SIZE_CONTENT);
    if (ui_portrait()) lv_obj_set_width(txt, LV_PCT(100));
    else { lv_obj_set_width(txt, 1); lv_obj_set_flex_grow(txt, 1); }
    lv_obj_set_flex_flow(txt, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(txt, g_compact ? 2 : 6, 0);
    M.rd_station = wrap_label(txt, F.label, T->accent, "");
    M.rd_title = wrap_label(txt, g_compact ? F.body : F.value, T->text, "");
    M.rd_status = line_label(txt, F.small, T->dim, "");
    if (side < 70) one_line(M.rd_title);   // the smallest screens: three lines is all there's room for
    M.rd_wave = lv_obj_create(col);
    lv_obj_remove_style_all(M.rd_wave);
    lv_obj_set_width(M.rd_wave, LV_PCT(100));
    lv_obj_set_height(M.rd_wave, 1);
    lv_obj_set_flex_grow(M.rd_wave, 2);
    lv_obj_add_event_cb(M.rd_wave, rd_wave_cb, LV_EVENT_DRAW_MAIN, NULL);
    // A tap on the waveform or equaliser: the next style (bars, fine, equaliser), for every panel.
    lv_obj_add_flag(M.rd_wave, LV_OBJ_FLAG_CLICKABLE);
    lv_obj_add_event_cb(M.rd_wave, rd_wave_tap_cb, LV_EVENT_CLICKED, NULL);
    M.rd_strip = ui_box(col);
    lv_obj_set_size(M.rd_strip, LV_PCT(100), strip);
    lv_obj_set_flex_flow(M.rd_strip, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(M.rd_strip, g_compact ? 6 : 8, 0);
    lv_obj_add_flag(M.rd_strip, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_remove_flag(M.rd_strip, LV_OBJ_FLAG_GESTURE_BUBBLE | LV_OBJ_FLAG_SCROLL_CHAIN);
    lv_obj_set_scroll_dir(M.rd_strip, LV_DIR_HOR);
    lv_obj_set_scrollbar_mode(M.rd_strip, LV_SCROLLBAR_MODE_OFF);
    M.rd_at = -1;
    ui_action_btn(s_rail, "Play", "starscreen_radio_play", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Stop", "starscreen_radio_stop", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Vol +", "starscreen_radio_up", NULL, BTN_TAP);
    ui_action_btn(s_rail, "Vol -", "starscreen_radio_down", NULL, BTN_TAP);
    M.rd_art_gen = -1;
}

static void rd_wave_tap_cb(lv_event_t *e) {
    (void)e;
    vmfd_send_action("starscreen_radio_wave", 0);
}

static void update_radio(void) {
    if (!M.rd_wave) return;
    const char *st = vmfd_get_s(VF_RADIO_STATION), *tt = vmfd_get_s(VF_RADIO_TITLE);
    ui_set_text(M.rd_station, ui_up(st && *st ? st : "Radio"));
    const char *t2 = vmfd_get_s(VF_RADIO_TITLE2);
    char full[132];
    snprintf(full, sizeof full, "%s%s", tt ? tt : "", t2 ? t2 : "");
    ui_set_text(M.rd_title, full);
    float lv;
    bool on = vmfd_b(VF_RADIO_ON);
    const char *fq = vmfd_get_s(VF_RADIO_FREQ);
    char air[40];
    if (fq && *fq) snprintf(air, sizeof air, "%s, on the air", fq);
    else snprintf(air, sizeof air, "On the air");
    ui_set_text(M.rd_status, !on ? (M.rd_n ? "Off. Tap Play or a station." : "Off. Tap Play to listen.") : fx_radio_level(0, &lv) ? air : "Tuning in...");
    rd_strip_update();
    // The cover, scaled to the box, when the bridge has one for this track.
    static lv_image_dsc_t pic;
    vmfd_planet_t pp;
    bool has = vmfd_planet(6, &pp) && pp.w > 0 && pp.h > 0;
    // (The box has no size yet on a page just built, as after a seat change or coming back to
    // Radio: lay it out first, or the cover is scaled to nothing and never redone.)
    if (has && (int32_t)pp.gen != M.rd_art_gen && lv_obj_get_width(M.rd_box) <= 0) lv_obj_update_layout(M.rd_box);
    if (has && (int32_t)pp.gen != M.rd_art_gen && lv_obj_get_width(M.rd_box) > 0) {
        M.rd_art_gen = (int32_t)pp.gen;
        memset(&pic, 0, sizeof pic);
        pic.header.magic = LV_IMAGE_HEADER_MAGIC;
        pic.header.cf = LV_COLOR_FORMAT_RGB565;
        pic.header.w = (uint32_t)pp.w;
        pic.header.h = (uint32_t)pp.h;
        pic.header.stride = (uint32_t)pp.w * 2;
        pic.data = (const uint8_t *)pp.px;
        pic.data_size = (uint32_t)pp.w * pp.h * 2;
        lv_image_cache_drop(&pic);
        lv_image_set_src(M.rd_art, &pic);
        int side = lv_obj_get_width(M.rd_box);
        uint32_t sc = (uint32_t)(256L * side / (pp.w > pp.h ? pp.w : pp.h));
        lv_image_set_scale(M.rd_art, sc);
        lv_obj_set_size(M.rd_art, (int32_t)((long)pp.w * sc / 256), (int32_t)((long)pp.h * sc / 256));
        lv_image_set_inner_align(M.rd_art, LV_IMAGE_ALIGN_CENTER);
        lv_obj_center(M.rd_art);
    }
    if (has == lv_obj_has_flag(M.rd_art, LV_OBJ_FLAG_HIDDEN)) {
        if (has) { lv_obj_remove_flag(M.rd_art, LV_OBJ_FLAG_HIDDEN); lv_obj_add_flag(M.rd_disc, LV_OBJ_FLAG_HIDDEN); }
        else { lv_obj_add_flag(M.rd_art, LV_OBJ_FLAG_HIDDEN); lv_obj_remove_flag(M.rd_disc, LV_OBJ_FLAG_HIDDEN); }
    }
    if (!has) lv_obj_invalidate(M.rd_disc);
    lv_obj_invalidate(M.rd_wave);
}

// ---- Comms: what Game.log records (party, friends, the hangar, contract givers, the law) -------------------

static void comms_atc_cb(lv_event_t *e) {
    (void)e;
    vmfd_send_action("v_atc_request", 0);
}

static void build_comms(void) {
    int gap = UI_PAD;
    lv_obj_t *col = ui_box(s_content);
    lv_obj_set_size(col, LV_PCT(100), LV_PCT(100));
    lv_obj_set_flex_flow(col, LV_FLEX_FLOW_COLUMN);
    lv_obj_set_style_pad_row(col, g_compact ? 2 : 4, 0);
    lv_obj_t *list = panel(col, "messages", 1, true);
    M.cm_none = ui_label(list, F.body, T->dim, "No messages yet. Party invites, the hangar queue, contract givers and the law show up here.");
    lv_obj_set_width(M.cm_none, LV_PCT(100));
    lv_label_set_long_mode(M.cm_none, LV_LABEL_LONG_WRAP);
    for (int i = 0; i < 6; i++) {
        lv_obj_t *r = ui_box(list);
        M.cm_row[i] = r;
        lv_obj_set_size(r, LV_PCT(100), LV_SIZE_CONTENT);
        lv_obj_set_flex_flow(r, LV_FLEX_FLOW_ROW);
        lv_obj_set_flex_align(r, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
        lv_obj_set_style_pad_column(r, 8, 0);
        lv_obj_set_style_pad_ver(r, g_compact ? 2 : 5, 0);
        lv_obj_set_style_border_side(r, LV_BORDER_SIDE_BOTTOM, 0);
        lv_obj_set_style_border_width(r, 1, 0);
        lv_obj_set_style_border_color(r, lv_color_hex(T->line), 0);
        M.cm_kind[i] = ui_chip(r, "");
        lv_obj_set_width(M.cm_kind[i], g_compact ? 64 : 92);
        M.cm_text[i] = ui_label(r, g_compact ? F.small : F.body, T->text, "");
        lv_obj_set_flex_grow(M.cm_text[i], 1);
        lv_obj_set_width(M.cm_text[i], 1);
        one_line(M.cm_text[i]);
        M.cm_age[i] = ui_label(r, F.small, T->dim, "");
        lv_obj_add_flag(r, LV_OBJ_FLAG_HIDDEN);
    }
    lv_obj_t *btns = ui_box(col);
    lv_obj_set_size(btns, LV_PCT(100), LV_SIZE_CONTENT);
    lv_obj_set_flex_flow(btns, LV_FLEX_FLOW_ROW);
    lv_obj_set_style_pad_column(btns, gap, 0);
    lv_obj_t *atc = cmd_btn(btns, "Request landing", comms_atc_cb, NULL, 1, g_compact ? 26 : 34);
    lv_obj_set_width(atc, g_compact ? 150 : 230);
}

static void update_comms(void) {
    static const struct { char k; const char *name; int sev; } KINDS[] = {
        {'A', "HANGAR", SEV_OK}, {'P', "PARTY", SEV_GOOD}, {'F', "FRIEND", SEV_GOOD},
        {'C', "CONTRACT", SEV_OK}, {'L', "LAW", SEV_WARNING}, {'M', "MEDICAL", SEV_CAUTION},
    };
    static const uint16_t ROWS[6] = {VF_COMMS_1, VF_COMMS_2, VF_COMMS_3, VF_COMMS_4, VF_COMMS_5, VF_COMMS_6};
    int shown = 0;
    for (int i = 0; i < 6; i++) {
        const char *v = vmfd_get_s(ROWS[i]);
        const char *bar = v ? strchr(v, '|') : NULL;
        if (!v || !*v || !bar) { lv_obj_add_flag(M.cm_row[i], LV_OBJ_FLAG_HIDDEN); continue; }
        lv_obj_remove_flag(M.cm_row[i], LV_OBJ_FLAG_HIDDEN);
        shown++;
        const char *name = "NOTE";
        int sev = SEV_NONE;
        for (size_t k = 0; k < sizeof KINDS / sizeof KINDS[0]; k++)
            if (KINDS[k].k == v[0]) { name = KINDS[k].name; sev = KINDS[k].sev; }
        ui_chip_set(M.cm_kind[i], name, sev);
        char age[8] = "";
        size_t n = (size_t)(bar - v - 1);
        if (n >= sizeof age) n = sizeof age - 1;
        memcpy(age, v + 1, n);
        age[n] = 0;
        ui_set_text(M.cm_age[i], age);
        ui_set_text(M.cm_text[i], bar + 1);
    }
    if (shown) lv_obj_add_flag(M.cm_none, LV_OBJ_FLAG_HIDDEN);
    else lv_obj_remove_flag(M.cm_none, LV_OBJ_FLAG_HIDDEN);
    hide_overflow(lv_obj_get_parent(M.cm_row[0]));   // small screens: whole rows only
}

// ---- Entry points -------------------------------------------------------------------------------------------

void more_build(int page, lv_obj_t *content, lv_obj_t *rail) {
    s_content = content;
    s_rail = rail;
    memset(&M, 0, sizeof M);
    M.r_selected = -1;
    switch (page) {
        case PG_CMBT: build_cmbt(); break;
        case PG_MSN: build_msn(); break;
        case PG_RES: build_res(); break;
        case PG_TRADE: build_trade(); break;
        case PG_WING: build_wing(); break;
        case PG_LOG: build_log(); break;
        case PG_RADIO: build_radio(); break;
        case PG_COMMS: build_comms(); break;
        default: break;
    }
}

void more_update(int page) {
    switch (page) {
        case PG_CMBT: update_cmbt(); break;
        case PG_MSN: update_msn(); break;
        case PG_RES: update_res(); break;
        case PG_TRADE: update_trade(); break;
        case PG_WING: update_wing(); break;
        case PG_LOG: update_log(); break;
        case PG_RADIO: update_radio(); break;
        case PG_COMMS: update_comms(); break;
        default: break;
    }
}
