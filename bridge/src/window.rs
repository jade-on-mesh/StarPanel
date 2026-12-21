//! StarScreen's own window on Windows: a native window with the app's page in Microsoft's WebView2,
//! in this process. Closing it hides it (the bridge keeps feeding the panels, the tray icon stays);
//! Quit, from the tray or the page, ends the process and the window with it.
//!
//! The window runs its own event loop on a thread of its own. `show` creates it the first time and
//! brings it to the front after that. Without the WebView2 runtime `show` answers false, and the
//! caller falls back to an Edge window.

use std::sync::{mpsc, Mutex, OnceLock};

use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::platform::windows::{EventLoopBuilderExtWindows, IconExtWindows, WindowBuilderExtWindows};
use tao::window::{Icon, Window, WindowBuilder};
use wry::{WebView, WebViewBuilder};

#[derive(Debug)]
enum Cmd {
    Show,
}

static PROXY: OnceLock<Mutex<EventLoopProxy<Cmd>>> = OnceLock::new();
static BROKEN: OnceLock<String> = OnceLock::new();

/// Opens (or brings back) the window on `url`. False when there's no window to be had (no WebView2
/// runtime, or it failed to start): the caller opens the page some other way.
pub fn show(url: &str) -> bool {
    if let Some(why) = BROKEN.get() {
        tracing::warn!("no StarScreen window ({why}): opening it in Edge");
        return false;
    }
    if let Some(p) = PROXY.get() {
        return p.lock().map(|p| p.send_event(Cmd::Show).is_ok()).unwrap_or(false);
    }
    // The first time: start the window's thread and wait for it to say whether the window came up.
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let url = url.to_owned();
    std::thread::Builder::new()
        .name("window".into())
        .spawn(move || run(url, ready_tx))
        .ok();
    match ready_rx.recv() {
        Ok(Ok(())) => true,
        Ok(Err(why)) => {
            tracing::warn!("couldn't open StarScreen's window: {why}");
            let _ = BROKEN.set(why);
            false
        }
        Err(_) => {
            let _ = BROKEN.set("the window's thread stopped".into());
            false
        }
    }
}

fn build(url: &str, el: &tao::event_loop::EventLoopWindowTarget<Cmd>) -> Result<(Window, WebView), String> {
    let icon = Icon::from_resource(1, None).ok();
    let window = WindowBuilder::new()
        .with_title("StarScreen")
        .with_window_icon(icon.clone())
        .with_taskbar_icon(icon)
        .with_inner_size(tao::dpi::LogicalSize::new(1180.0, 800.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(720.0, 520.0))
        .build(el)
        .map_err(|e| format!("the window: {e}"))?;
    let data = crate::paths::data_dir().join("webview");
    let _ = std::fs::create_dir_all(&data);
    let ctx = Box::leak(Box::new(wry::WebContext::new(Some(data))));
    let webview = WebViewBuilder::new_with_web_context(ctx)
        .with_url(url)
        .with_devtools(false)
        .with_background_color((8, 14, 30, 255))
        .build(&window)
        .map_err(|e| format!("WebView2: {e}"))?;
    Ok((window, webview))
}

fn run(url: String, ready: mpsc::Sender<Result<(), String>>) {
    let mut event_loop = EventLoopBuilder::<Cmd>::with_user_event().with_any_thread(true).build();
    let _ = PROXY.set(Mutex::new(event_loop.create_proxy()));
    let mut ui: Option<(Window, WebView)> = None;
    let mut ready = Some(ready);
    // run_return, not run: run ends the process when the loop stops, and a window that couldn't
    // start must leave the bridge running.
    event_loop.run_return(move |event, el, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match build(&url, el) {
                Ok(w) => {
                    ui = Some(w);
                    if let Some(r) = ready.take() {
                        let _ = r.send(Ok(()));
                    }
                }
                Err(e) => {
                    if let Some(r) = ready.take() {
                        let _ = r.send(Err(e));
                    }
                    *flow = ControlFlow::Exit;
                }
            },
            Event::UserEvent(Cmd::Show) => {
                if let Some((w, _)) = &ui {
                    w.set_visible(true);
                    w.set_minimized(false);
                    w.set_focus();
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                // Close hides: the bridge keeps running in the tray. Quit StarScreen ends it.
                if let Some((w, _)) = &ui {
                    w.set_visible(false);
                }
            }
            _ => {}
        }
    });
}
