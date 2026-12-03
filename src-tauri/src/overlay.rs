//! The in-game overlay: a tiny, transparent, click-through, always-on-top
//! window that never steals focus from the game. It shows the
//! "game window or full screen?" picker and the "clip saved" toasts.

use crate::win::Rect;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const LABEL: &str = "overlay";
const W: f64 = 400.0;
const H: f64 = 240.0;

pub fn ensure(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("Reverse overlay")
        .inner_size(W, H)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
        .ok()?;
    if let Ok(hwnd) = w.hwnd() {
        unsafe {
            let h = HWND(hwnd.0);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) as isize);
            // Never show up in our own clips, recordings or screenshots.
            let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        }
    }
    let _ = w.set_ignore_cursor_events(true);
    Some(w)
}

pub fn destroy(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

/// Show the overlay on `monitor` without activating it, then send `payload`.
pub fn show(app: &AppHandle, monitor: Rect, position: &str, interactive: bool, payload: serde_json::Value) {
    let Some(w) = ensure(app) else { return };
    let _ = w.set_size(LogicalSize::new(W, H));
    let scale = w.scale_factor().unwrap_or(1.0);
    let (pw, ph) = ((W * scale) as i32, (H * scale) as i32);
    let m = (16.0 * scale) as i32;
    let x = match position {
        "top-left" | "bottom-left" => monitor.x + m,
        "top-center" => monitor.x + (monitor.w - pw) / 2,
        _ => monitor.x + monitor.w - pw - m,
    };
    let y = if position.starts_with("bottom") { monitor.y + monitor.h - ph - m * 4 } else { monitor.y + m };
    let _ = w.set_position(PhysicalPosition::new(x, y));
    let _ = w.set_ignore_cursor_events(!interactive);
    let _ = app.emit_to(LABEL, "overlay", payload);
    if let Ok(hwnd) = w.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                HWND(hwnd.0),
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

pub fn send(app: &AppHandle, payload: serde_json::Value) {
    let _ = app.emit_to(LABEL, "overlay", payload);
}

pub fn set_interactive(app: &AppHandle, interactive: bool) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.set_ignore_cursor_events(!interactive);
    }
}

pub fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        if let Ok(hwnd) = w.hwnd() {
            unsafe {
                let _ = ShowWindow(HWND(hwnd.0), SW_HIDE);
            }
        }
        let _ = w.set_ignore_cursor_events(true);
    }
}

pub const INDICATOR: &str = "recind";
const IW: f64 = 132.0;
const IH: f64 = 40.0;

/// The recording indicator: a red dot and a timer in a corner of the screen.
/// Like the overlay it is click-through, never focused, and invisible to every
/// capture (our own clips, screenshots, recordings, and also OBS/Discord).
pub fn show_indicator(app: &AppHandle, monitor: Rect, position: &str, since_ms: i64) {
    hide_indicator(app);
    // The page sees its window label and asks for the start time itself.
    let _ = since_ms;
    let url = "overlay.html";
    let Ok(w) = WebviewWindowBuilder::new(app, INDICATOR, WebviewUrl::App(url.into()))
        .title("Reverse recording")
        .inner_size(IW, IH)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
    else {
        return;
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    let (pw, ph) = ((IW * scale) as i32, (IH * scale) as i32);
    let m = (14.0 * scale) as i32;
    let x = if position.ends_with("left") { monitor.x + m } else { monitor.x + monitor.w - pw - m };
    let y = if position.starts_with("bottom") { monitor.y + monitor.h - ph - m * 4 } else { monitor.y + m };
    let _ = w.set_position(PhysicalPosition::new(x, y));
    let _ = w.set_ignore_cursor_events(true);
    if let Ok(hwnd) = w.hwnd() {
        unsafe {
            let h = HWND(hwnd.0);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_TRANSPARENT.0) as isize);
            let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

pub fn hide_indicator(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(INDICATOR) {
        let _ = w.destroy();
    }
}
