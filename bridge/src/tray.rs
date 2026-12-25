//! The StarScreen icon in the Windows notification area (system tray): click it to open the window;
//! right-click for Open StarScreen, Open data folder and Quit. Plain Win32 calls, no extra crates.

#![cfg(windows)]
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::sync::OnceLock;

type HWND = isize;
type HANDLE = isize;

#[repr(C)]
struct WNDCLASSW {
    style: u32,
    lpfnWndProc: unsafe extern "system" fn(HWND, u32, usize, isize) -> isize,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HANDLE,
    hIcon: HANDLE,
    hCursor: HANDLE,
    hbrBackground: HANDLE,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
#[derive(Default)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt: POINT,
    lPrivate: u32,
}

#[repr(C)]
struct NOTIFYICONDATAW {
    cbSize: u32,
    hWnd: HWND,
    uID: u32,
    uFlags: u32,
    uCallbackMessage: u32,
    hIcon: HANDLE,
    szTip: [u16; 128],
    dwState: u32,
    dwStateMask: u32,
    szInfo: [u16; 256],
    uVersion: u32,
    szInfoTitle: [u16; 64],
    dwInfoFlags: u32,
    guidItem: [u32; 4],
    hBalloonIcon: HANDLE,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: HWND, menu: HANDLE, inst: HANDLE, param: *mut core::ffi::c_void) -> HWND;
    fn DefWindowProcW(h: HWND, m: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(m: *mut MSG, h: HWND, a: u32, b: u32) -> i32;
    fn TranslateMessage(m: *const MSG) -> i32;
    fn DispatchMessageW(m: *const MSG) -> isize;
    fn LoadIconW(inst: HANDLE, name: *const u16) -> HANDLE;
    fn CreatePopupMenu() -> HANDLE;
    fn AppendMenuW(menu: HANDLE, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: HANDLE, flags: u32, x: i32, y: i32, r: i32, h: HWND, rect: *const core::ffi::c_void) -> i32;
    fn DestroyMenu(menu: HANDLE) -> i32;
    fn SetForegroundWindow(h: HWND) -> i32;
    fn GetCursorPos(p: *mut POINT) -> i32;
    fn PostMessageW(h: HWND, m: u32, w: usize, l: isize) -> i32;
    fn RegisterWindowMessageW(name: *const u16) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HANDLE;
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(msg: u32, data: *const NOTIFYICONDATAW) -> i32;
}

const WM_APP_TRAY: u32 = 0x8000 + 1;
const WM_LBUTTONUP: isize = 0x0202;
const WM_RBUTTONUP: isize = 0x0205;
const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const MF_STRING: u32 = 0;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RIGHTBUTTON: u32 = 2;
const TPM_RETURNCMD: u32 = 0x100;
const WM_NULL: u32 = 0;
const ID_OPEN: usize = 1;
const ID_FOLDER: usize = 2;
const ID_QUIT: usize = 3;

static KEY: OnceLock<String> = OnceLock::new();
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        // Icon 1 in the exe's resources (assets/starscreen.rc).
        hIcon: unsafe { LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as *const u16) },
        szTip: [0; 128],
        dwState: 0,
        dwStateMask: 0,
        szInfo: [0; 256],
        uVersion: 0,
        szInfoTitle: [0; 64],
        dwInfoFlags: 0,
        guidItem: [0; 4],
        hBalloonIcon: 0,
    };
    let tip = format!("StarScreen {}", env!("CARGO_PKG_VERSION"));
    for (i, c) in tip.encode_utf16().take(127).enumerate() {
        d.szTip[i] = c;
    }
    d
}

fn open() {
    if let Some(k) = KEY.get() {
        crate::app::open_window(k);
    }
}

unsafe fn menu(hwnd: HWND) {
    let m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, ID_OPEN, wide("Open StarScreen").as_ptr());
    AppendMenuW(m, MF_STRING, ID_FOLDER, wide("Open data folder").as_ptr());
    AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(m, MF_STRING, ID_QUIT, wide("Quit StarScreen").as_ptr());
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    // Without this the menu doesn't close when you click elsewhere (a known tray quirk).
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(m, TPM_RIGHTBUTTON | TPM_RETURNCMD, p.x, p.y, 0, hwnd, std::ptr::null()) as usize;
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(m);
    match id {
        ID_OPEN => open(),
        ID_FOLDER => {
            let dir = crate::paths::data_dir();
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::process::Command::new("explorer").arg(dir).spawn();
        }
        ID_QUIT => {
            Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd));
            tracing::info!("quit from the tray icon");
            crate::localllm::stop();
            std::process::exit(0);
        }
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg == WM_APP_TRAY {
        match l & 0xFFFF {
            WM_LBUTTONUP => open(),
            WM_RBUTTONUP => menu(hwnd),
            _ => {}
        }
        return 0;
    }
    if Some(&msg) == TASKBAR_CREATED.get() {
        // Explorer restarted: put the icon back.
        Shell_NotifyIconW(NIM_ADD, &icon_data(hwnd));
        return 0;
    }
    DefWindowProcW(hwnd, msg, w, l)
}

/// Shows the icon for as long as the app runs (its own thread). `key` opens the window.
pub fn start(key: String) {
    let _ = KEY.set(key);
    std::thread::spawn(|| unsafe {
        let class = wide("StarScreenTray");
        let inst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: 0,
            hCursor: 0,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wc);
        let _ = TASKBAR_CREATED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        // A hidden top-level window (never shown): the tray sends its clicks here.
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("StarScreen").as_ptr(), 0, 0, 0, 0, 0, 0, 0, inst, std::ptr::null_mut());
        if hwnd == 0 {
            tracing::warn!("couldn't make the tray icon's window");
            return;
        }
        if Shell_NotifyIconW(NIM_ADD, &icon_data(hwnd)) == 0 {
            tracing::warn!("couldn't add the tray icon");
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
}
