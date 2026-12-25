// StarScreen Panel: a StarScreen MFD in a window on this PC, for a second monitor, a small USB or
// HDMI screen, or just to try StarScreen without a board. It is the same panel core the boards run,
// drawn into a Win32 window, and it talks to the bridge on this PC over loopback (127.0.0.1:2964),
// so it needs no pairing. Run as many as you like, each with its own name.
//
//   StarScreen-Panel.exe [--name "Left MFD"] [--size 800x480] [--layout mfd|panel|gauge]
//                        [--monitor N] [--fullscreen] [--pos X,Y] [--zoom 150]
//                        [--cell L,T,W,H]   (a borderless part of the monitor, in percent: a monitor wall)
//                        [--vr left|right|low|wrist-left|wrist-right] [--vr-size metres]
//                        [--vr-pos x,y,z] [--vr-rot pitch,yaw,roll]   (a SteamVR overlay; no window)
//
// Settings (theme, page, place in a panel wall...) are kept per name in StarScreen's data folder.
// Unofficial and independent; not endorsed or supported by Cloud Imperium Games.
// The core first: Windows' headers also name an enumerator VT_BOOL.
#define VT_BOOL VMFD_VT_BOOL
#include "vr.h"
#include "lvgl.h"
#include "vmfd_core.h"
#undef VT_BOOL

#define WIN32_LEAN_AND_MEAN
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <shlobj.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>

#define DESKTOP_PORT 2964

static char s_name[64] = "Desktop MFD";
static char s_settings_path[MAX_PATH];
static int s_w = 800, s_h = 480, s_zoom = 100;
static HWND s_hwnd;
static uint32_t *s_fb;   // the screen, 32-bit, s_w x s_h
static BITMAPINFO s_bmi;
static SOCKET s_sock = INVALID_SOCKET;
static uint32_t s_next_try;
static int s_bright = 100;
static bool s_down;
static int s_px, s_py;

// ---- Hooks for the core ---------------------------------------------------------------------------

uint32_t vmfd_millis(void) { return (uint32_t)GetTickCount64(); }

void vmfd_port_write(const uint8_t *d, size_t n) {
    if (s_sock == INVALID_SOCKET) return;
    while (n > 0) {
        int k = send(s_sock, (const char *)d, (int)n, 0);
        if (k <= 0) {
            closesocket(s_sock);
            s_sock = INVALID_SOCKET;
            return;
        }
        d += k;
        n -= (size_t)k;
    }
}

bool vmfd_board_load_settings(vmfd_settings_t *s) {
    FILE *f = fopen(s_settings_path, "rb");
    if (!f) return false;
    bool ok = fread(s, 1, sizeof *s, f) == sizeof *s;
    fclose(f);
    return ok;
}

void vmfd_board_save_settings(const vmfd_settings_t *s) {
    FILE *f = fopen(s_settings_path, "wb");
    if (!f) return;
    fwrite(s, 1, sizeof *s, f);
    fclose(f);
}

void vmfd_board_set_brightness(uint8_t pct) {
    s_bright = pct < 10 ? 10 : pct > 100 ? 100 : pct;
    if (s_hwnd) InvalidateRect(s_hwnd, NULL, FALSE);
}
bool vmfd_board_has_speaker(void) { return false; }
const char *vmfd_board_aux_pin_name(void) { return NULL; }
const char *vmfd_board_id(void) { return "desktop"; }
bool vmfd_board_wifi_supported(void) { return false; }
const char *vmfd_board_wifi_ssid(void) { return ""; }
void vmfd_board_wifi_save(const char *ssid, const char *pass) { (void)ssid; (void)pass; }
void vmfd_board_wifi_scan(void) {}
// Defined here too: weak definitions in the core do not reach other objects in a MinGW link.
bool vmfd_board_native_portrait(void) { return false; }
bool vmfd_board_turned(void) { return false; }
void vmfd_board_restart(void) {}
int vmfd_board_wifi_scan_result(char (*names)[33], int max) { (void)names; (void)max; return 0; }
void vmfd_board_wifi_update(int op) { (void)op; }
int vmfd_board_wifi_status(char *msg, size_t n, int *pct, char *latest, size_t ln) {
    (void)pct;
    if (n) msg[0] = 0;
    if (ln) latest[0] = 0;
    return 0;
}

// ---- The bridge link -----------------------------------------------------------------------------

static void link_poll(void) {
    uint32_t now = vmfd_millis();
    if (s_sock == INVALID_SOCKET) {
        if ((int32_t)(now - s_next_try) < 0) return;
        s_next_try = now + 2000;
        SOCKET s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
        if (s == INVALID_SOCKET) return;
        struct sockaddr_in a = {0};
        a.sin_family = AF_INET;
        a.sin_port = htons(DESKTOP_PORT);
        a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        if (connect(s, (struct sockaddr *)&a, sizeof a) != 0) {
            closesocket(s);
            return;
        }
        BOOL nd = TRUE;
        setsockopt(s, IPPROTO_TCP, TCP_NODELAY, (const char *)&nd, sizeof nd);
        u_long nb = 1;
        ioctlsocket(s, FIONBIO, &nb);
        s_sock = s;
        char hello[128];
        snprintf(hello, sizeof hello, "STARSCREEN-DESKTOP 1 %s\n", s_name);
        send(s_sock, hello, (int)strlen(hello), 0);
    }
    uint8_t buf[4096];
    for (;;) {
        int k = recv(s_sock, (char *)buf, sizeof buf, 0);
        if (k > 0) {
            vmfd_core_rx(buf, (size_t)k);
            continue;
        }
        if (k == 0 || WSAGetLastError() != WSAEWOULDBLOCK) {
            closesocket(s_sock);
            s_sock = INVALID_SOCKET;
        }
        break;
    }
}

// ---- Screen and pointer ------------------------------------------------------------------------

static bool s_vr_dirty;
static void flush_cb(lv_display_t *disp, const lv_area_t *a, uint8_t *px) {
    // RGB565 strip into the 32-bit frame, dimmed by the brightness setting.
    int w = lv_area_get_width(a);
    const uint16_t *src = (const uint16_t *)px;
    for (int y = a->y1; y <= a->y2; y++) {
        uint32_t *dst = s_fb + (size_t)y * s_w + a->x1;
        for (int x = 0; x < w; x++) {
            uint16_t c = *src++;
            uint32_t r = ((c >> 11) & 31) * 255 / 31, g = ((c >> 5) & 63) * 255 / 63, b = (c & 31) * 255 / 31;
            if (s_bright < 100) { r = r * s_bright / 100; g = g * s_bright / 100; b = b * s_bright / 100; }
            dst[x] = (r << 16) | (g << 8) | b;
        }
    }
    RECT r = {a->x1 * s_zoom / 100, a->y1 * s_zoom / 100, (a->x2 + 1) * s_zoom / 100 + 1, (a->y2 + 1) * s_zoom / 100 + 1};
    InvalidateRect(s_hwnd, &r, FALSE);
    s_vr_dirty = true;
    lv_display_flush_ready(disp);
}

static void pointer_cb(lv_indev_t *indev, lv_indev_data_t *data) {
    (void)indev;
    data->point.x = s_px;
    data->point.y = s_py;
    data->state = s_down ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
}

static LRESULT CALLBACK wnd_proc(HWND h, UINT m, WPARAM wp, LPARAM lp) {
    switch (m) {
        case WM_PAINT: {
            PAINTSTRUCT ps;
            HDC dc = BeginPaint(h, &ps);
            RECT cr;
            GetClientRect(h, &cr);
            SetStretchBltMode(dc, HALFTONE);
            StretchDIBits(dc, 0, 0, cr.right, cr.bottom, 0, 0, s_w, s_h, s_fb, &s_bmi, DIB_RGB_COLORS, SRCCOPY);
            EndPaint(h, &ps);
            return 0;
        }
        case WM_LBUTTONDOWN:
        case WM_MOUSEMOVE:
        case WM_LBUTTONUP: {
            RECT cr;
            GetClientRect(h, &cr);
            int x = (short)LOWORD(lp), y = (short)HIWORD(lp);
            s_px = cr.right > 0 ? x * s_w / cr.right : x;
            s_py = cr.bottom > 0 ? y * s_h / cr.bottom : y;
            if (m == WM_LBUTTONDOWN) { s_down = true; SetCapture(h); }
            if (m == WM_LBUTTONUP) { s_down = false; ReleaseCapture(); }
            return 0;
        }
        case WM_KEYDOWN:
            if (wp == VK_ESCAPE && (GetWindowLongPtr(h, GWL_STYLE) & WS_POPUP)) PostQuitMessage(0);
            return 0;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
    }
    return DefWindowProcW(h, m, wp, lp);
}

// The rectangle of monitor number n (1 = the first), or the primary monitor's.
typedef struct { int want, seen; RECT r; bool found; } mon_find_t;
static BOOL CALLBACK mon_cb(HMONITOR hm, HDC dc, LPRECT rc, LPARAM lp) {
    (void)hm; (void)dc;
    mon_find_t *f = (mon_find_t *)lp;
    if (++f->seen == f->want) { f->r = *rc; f->found = true; return FALSE; }
    return TRUE;
}

static void data_dir(char *out, size_t n) {
    char base[MAX_PATH] = "";
    if (SHGetFolderPathA(NULL, CSIDL_LOCAL_APPDATA, NULL, 0, base) != S_OK) strcpy(base, ".");
    snprintf(out, n, "%s\\StarScreen", base);
    CreateDirectoryA(out, NULL);
}

int WINAPI WinMain(HINSTANCE inst, HINSTANCE prev, LPSTR cmd, int show) {
    (void)prev; (void)cmd; (void)show;
    int argc = __argc;
    char **argv = __argv;
    vmfd_layout_t layout = VMFD_LAYOUT_MFD;
    int monitor = 0, px = CW_USEDEFAULT, py = CW_USEDEFAULT;
    bool fullscreen = false;
    int cell[4] = {-1, -1, -1, -1};
    int vr_place = VR_OFF;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--name") && i + 1 < argc) snprintf(s_name, sizeof s_name, "%s", argv[++i]);
        else if (!strcmp(argv[i], "--size") && i + 1 < argc) sscanf(argv[++i], "%dx%d", &s_w, &s_h);
        else if (!strcmp(argv[i], "--zoom") && i + 1 < argc) s_zoom = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--monitor") && i + 1 < argc) monitor = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--fullscreen")) fullscreen = true;
        else if (!strcmp(argv[i], "--pos") && i + 1 < argc) sscanf(argv[++i], "%d,%d", &px, &py);
        else if (!strcmp(argv[i], "--vr") && i + 1 < argc) vr_place = vr_place_by_name(argv[++i]);
        else if (!strcmp(argv[i], "--vr-size") && i + 1 < argc) vr_set_width((float)atof(argv[++i]));
        else if (!strcmp(argv[i], "--vr-pos") && i + 1 < argc) { float x, y, z; if (sscanf(argv[++i], "%f,%f,%f", &x, &y, &z) == 3) vr_set_pos(x, y, z); }
        else if (!strcmp(argv[i], "--vr-rot") && i + 1 < argc) { float p, y, r; if (sscanf(argv[++i], "%f,%f,%f", &p, &y, &r) == 3) vr_set_rot(p, y, r); }
        else if (!strcmp(argv[i], "--cell") && i + 1 < argc) sscanf(argv[++i], "%d,%d,%d,%d", &cell[0], &cell[1], &cell[2], &cell[3]);
        else if (!strcmp(argv[i], "--layout") && i + 1 < argc) {
            const char *l = argv[++i];
            layout = !strcmp(l, "gauge") ? VMFD_LAYOUT_GAUGE : !strcmp(l, "panel") ? VMFD_LAYOUT_PANEL : VMFD_LAYOUT_MFD;
        }
    }
    // A monitor wall cell: its share of the monitor, drawn at a size the pages are made for (about
    // 480 tall) and scaled up to fill it.
    RECT cell_r = {0};
    bool in_cell = cell[2] > 0 && cell[3] > 0;
    if (in_cell) {
        mon_find_t cf = {monitor, 0, {0}, false};
        if (monitor > 0) EnumDisplayMonitors(NULL, NULL, mon_cb, (LPARAM)&cf);
        RECT m = cf.found ? cf.r : (RECT){0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)};
        int mw = m.right - m.left, mh = m.bottom - m.top, gap = 4;
        cell_r.left = m.left + mw * cell[0] / 100 + gap / 2;
        cell_r.top = m.top + mh * cell[1] / 100 + gap / 2;
        cell_r.right = m.left + mw * (cell[0] + cell[2]) / 100 - gap / 2;
        cell_r.bottom = m.top + mh * (cell[1] + cell[3]) / 100 - gap / 2;
        int cw = cell_r.right - cell_r.left, ch = cell_r.bottom - cell_r.top;
        // At least 600 wide to lay out in (a narrow cell draws a little smaller instead of cramped).
        int zh = ch * 100 / 480, zw = cw * 100 / 600;
        int zoom = zh < zw ? zh : zw;
        if (zoom < 60) zoom = 60;
        if (zoom > 400) zoom = 400;
        s_zoom = zoom;
        s_w = cw * 100 / zoom;
        s_h = ch * 100 / zoom;
    }
    if (s_w < 240) s_w = 240;
    if (s_h < 200) s_h = 200;
    if (s_w > 2560) s_w = 2560;
    if (s_h > 1600) s_h = 1600;
    if (s_zoom < 50 || s_zoom > 400) s_zoom = 100;
    {
        char dir[MAX_PATH], safe[64];
        data_dir(dir, sizeof dir);
        size_t k = 0;
        for (const char *c = s_name; *c && k < sizeof safe - 1; c++) safe[k++] = (isalnum((unsigned char)*c) ? *c : '-');
        safe[k] = 0;
        snprintf(s_settings_path, sizeof s_settings_path, "%s\\panel-%s.bin", dir, safe);
    }

    WSADATA wsa;
    WSAStartup(MAKEWORD(2, 2), &wsa);

    // The window: the screen's size (times the zoom), or the whole monitor.
    WNDCLASSW wc = {0};
    wc.lpfnWndProc = wnd_proc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hIcon = LoadIcon(inst, MAKEINTRESOURCE(1));
    wc.lpszClassName = L"StarScreenPanel";
    RegisterClassW(&wc);
    wchar_t title[96];
    swprintf(title, 96, L"StarScreen: %hs", s_name);
    DWORD style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    RECT wr = {0, 0, s_w * s_zoom / 100, s_h * s_zoom / 100};
    mon_find_t mf = {monitor, 0, {0}, false};
    if (monitor > 0) EnumDisplayMonitors(NULL, NULL, mon_cb, (LPARAM)&mf);
    if (in_cell) {
        style = WS_POPUP;
        wr = cell_r;
    } else if (fullscreen) {
        style = WS_POPUP;
        RECT r = mf.found ? mf.r : (RECT){0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)};
        wr = r;
    } else {
        AdjustWindowRect(&wr, style, FALSE);
        if (mf.found && px == CW_USEDEFAULT) {
            px = mf.r.left + 20;
            py = mf.r.top + 20;
        }
        OffsetRect(&wr, px == CW_USEDEFAULT ? 0 : px - wr.left, py == CW_USEDEFAULT ? 0 : py - wr.top);
    }
    // In VR the panel is an overlay: its window stays hidden (it still takes the messages).
    s_hwnd = CreateWindowExW(0, wc.lpszClassName, title, style | (vr_place ? 0 : WS_VISIBLE), fullscreen || in_cell || px != CW_USEDEFAULT ? wr.left : CW_USEDEFAULT,
                             fullscreen || in_cell || py != CW_USEDEFAULT ? wr.top : CW_USEDEFAULT, wr.right - wr.left, wr.bottom - wr.top, NULL, NULL, inst, NULL);

    s_fb = calloc((size_t)s_w * s_h, 4);
    s_bmi.bmiHeader.biSize = sizeof s_bmi.bmiHeader;
    s_bmi.bmiHeader.biWidth = s_w;
    s_bmi.bmiHeader.biHeight = -s_h;   // top-down
    s_bmi.bmiHeader.biPlanes = 1;
    s_bmi.bmiHeader.biBitCount = 32;
    s_bmi.bmiHeader.biCompression = BI_RGB;

    lv_init();
    lv_tick_set_cb(vmfd_millis);
    lv_display_t *disp = lv_display_create(s_w, s_h);
    lv_display_set_color_format(disp, LV_COLOR_FORMAT_RGB565);
    size_t bytes = (size_t)s_w * (s_h / 4) * 2;
    lv_display_set_buffers(disp, malloc(bytes), NULL, bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
    lv_display_set_flush_cb(disp, flush_cb);
    lv_indev_t *ind = lv_indev_create();
    lv_indev_set_type(ind, LV_INDEV_TYPE_POINTER);
    lv_indev_set_read_cb(ind, pointer_cb);

    vmfd_core_init(layout, s_w, s_h, s_name);
    if (vr_place && !vr_start(vr_place, s_w, s_h, s_name)) {
        // No SteamVR: say why, and show the panel as a window instead.
        char msg[256];
        snprintf(msg, sizeof msg, "%s.\n\nThe panel opens as a window instead.", vr_status());
        MessageBoxA(NULL, msg, "StarScreen Panel: VR", MB_OK | MB_ICONINFORMATION);
        ShowWindow(s_hwnd, SW_SHOW);
    }

    MSG msg;
    for (;;) {
        while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
            if (msg.message == WM_QUIT) goto done;
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        link_poll();
        vmfd_core_tick();
        lv_timer_handler();
        if (vr_active()) {
            bool moved;
            if (!vr_poll(&s_px, &s_py, &s_down, &moved)) goto done;   // SteamVR closed
            vr_frame(s_fb, s_vr_dirty);
            s_vr_dirty = false;
        }
        Sleep(5);
    }
done:
    vr_stop();
    if (s_sock != INVALID_SOCKET) closesocket(s_sock);
    WSACleanup();
    return 0;
}
