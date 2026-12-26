//! Lazy window lifecycle and idle resource reclamation.
//!
//! Keeping hidden `WebView2` windows resident in memory consumes ~180–200 MB of Chromium renderer,
//! GPU, manager, and utility processes even while Clair sits silently in the system tray.
//!
//! Instead, Clair constructs windows on demand and destroys them when closed or idle:
//! - `main` (Studio): created on demand; destroyed immediately when closed to the system tray.
//! - `popup` (Lookup): created on demand; hidden immediately on dismiss and destroyed after 45 s
//!   of inactivity so rapid consecutive lookups stay instant while idle tray RAM drops to 0 MB of
//!   `WebView2`.
//! - `ocr` & `clips`: destroyed immediately when finished/cancelled.
//! - Local ONNX OCR sessions: automatically unloaded after 2 minutes of OCR inactivity.

use std::time::Duration;

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, Runtime, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tracing::{info, warn};

use crate::commands::EVENT_NAVIGATE_TAB;
use crate::service::{ScreenRect, compute_popup_position};
use crate::state::AppState;

/// Grace period before a hidden `popup` window is destroyed so rapid repeat lookups stay instant.
const POPUP_IDLE_DESTROY_DELAY: Duration = Duration::from_secs(45);

/// Grace period ignoring transient `Focused(false)` focus bounces when a cold `WebView2` popup
/// first opens on Windows (initial controller creation, foreground transition, or key release).
const COLD_POPUP_FOCUS_GUARD: Duration = Duration::from_millis(800);

/// Short grace period ignoring transient focus bounces when re-showing an already-warm popup.
pub(crate) const WARM_POPUP_FOCUS_GUARD: Duration = Duration::from_millis(350);

/// Delay before re-asserting focus once if cold `WebView2` initialization bounced focus away.
const COLD_POPUP_REFOCUS_DELAY: Duration = Duration::from_millis(180);

/// How long local ONNX OCR sessions stay warm in RAM before automatic eviction.
const OCR_IDLE_UNLOAD_DELAY: Duration = Duration::from_secs(120);

/// Interval between lightweight background OCR idle checks.
const OCR_IDLE_CHECK_INTERVAL: Duration = Duration::from_secs(30);

/// Normalizes a companion tab slug (`review`, `deck`, `history`, `extras`, `settings`, `updates`).
#[must_use]
pub fn normalize_companion_tab(tab: &str) -> &'static str {
    match tab.trim().to_ascii_lowercase().as_str() {
        "deck" => "deck",
        "history" => "history",
        "extras" => "extras",
        "settings" => "settings",
        "updates" => "updates",
        _ => "review",
    }
}

/// Ensures the Companion Studio window (`main`) exists, brings it to the front, and optionally
/// navigates to `tab`.
///
/// MUST be called off the Windows UI thread (from an `async` command or `tauri::async_runtime::spawn`)
/// because `WebviewWindowBuilder::build()` deadlocks `WebView2` if invoked synchronously on the
/// main UI thread.
pub fn ensure_companion_window<R: Runtime>(app: &AppHandle<R>, tab: Option<&str>) {
    let normalized_tab = tab.map(normalize_companion_tab);

    if let Some(existing) = app.get_webview_window("main") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        if let Some(target_tab) = normalized_tab {
            let _ = app.emit_to("main", EVENT_NAVIGATE_TAB, target_tab);
        }
        return;
    }

    let url = match normalized_tab {
        Some(target_tab) => format!("index.html?window=main&tab={target_tab}"),
        None => "index.html?window=main".to_owned(),
    };

    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(url.into()))
        .title("Clair")
        .inner_size(1012.0, 712.0)
        .min_inner_size(792.0, 572.0)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(true)
        .center()
        .visible(true)
        .focused(true);

    match builder.build() {
        Ok(win) => {
            let _ = win.show();
            let _ = win.set_focus();
        }
        Err(err) => {
            warn!(error = %err, "failed creating Companion Studio window");
        }
    }
}

/// Safe fire-and-forget helper to open the Companion Studio window from synchronous callbacks
/// (`setup`, tray events, single-instance hook, or `WindowEvent` handlers).
pub fn show_companion_window_async<R: Runtime>(app: &AppHandle<R>, tab: Option<&str>) {
    let handle = app.clone();
    let owned_tab = tab.map(str::to_owned);
    tauri::async_runtime::spawn(async move {
        ensure_companion_window(&handle, owned_tab.as_deref());
    });
}

/// Ensures the floating Lookup Popup window (`popup`) exists, cancels any pending idle destruction,
/// positions it near `cursor` (or centered if `None`), and focuses it.
///
/// MUST be called off the Windows UI thread.
pub fn ensure_popup_window<R: Runtime>(app: &AppHandle<R>, cursor: Option<(i32, i32)>) {
    let generation = app
        .try_state::<AppState>()
        .map_or(0, |state| state.bump_popup_idle_gen());

    if let Some(existing) = app.get_webview_window("popup") {
        if let Some(state) = app.try_state::<AppState>() {
            state.arm_popup_focus_guard(WARM_POPUP_FOCUS_GUARD);
        }
        if let Some((cx, cy)) = cursor {
            position_window_near_cursor(&existing, cx, cy);
        } else if !existing.is_visible().unwrap_or(false) {
            let _ = existing.center();
        }
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    let builder = WebviewWindowBuilder::new(
        app,
        "popup",
        WebviewUrl::App("index.html?window=popup".into()),
    )
    .title("Clair Lookup")
    .inner_size(432.0, 520.0)
    .min_inner_size(380.0, 380.0)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(true)
    .visible(false)
    .focused(false);

    match builder.build() {
        Ok(popup) => {
            if let Some(state) = app.try_state::<AppState>() {
                state.arm_popup_focus_guard(COLD_POPUP_FOCUS_GUARD);
            }
            if let Some((cx, cy)) = cursor {
                position_window_near_cursor(&popup, cx, cy);
            } else {
                let _ = popup.center();
            }
            let _ = popup.show();
            let _ = popup.set_focus();
            schedule_cold_popup_refocus(app.clone(), generation);
        }
        Err(err) => {
            warn!(error = %err, "failed creating Lookup Popup window");
        }
    }
}

/// Re-asserts focus once on a freshly constructed popup if cold `WebView2` startup bounced focus
/// away, ensuring `Esc` and click-outside dismissal still work reliably.
fn schedule_cold_popup_refocus<R: Runtime>(app: AppHandle<R>, generation: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(COLD_POPUP_REFOCUS_DELAY).await;
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        if state.current_popup_idle_gen() != generation {
            return;
        }
        if let Some(popup) = app.get_webview_window("popup")
            && popup.is_visible().unwrap_or(false)
            && !popup.is_focused().unwrap_or(false)
        {
            let _ = popup.set_focus();
        }
    });
}

/// Hides the Lookup Popup immediately and schedules its `WebView2` instance to be destroyed after
/// [`POPUP_IDLE_DESTROY_DELAY`] if it remains hidden and unpinned.
pub fn hide_popup_and_schedule_eviction<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    state.set_popup_pinned(false);
    state.clear_popup_focus_guard();
    let generation = state.bump_popup_idle_gen();

    if let Some(popup) = app.get_webview_window("popup") {
        let _ = popup.hide();
    }

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(POPUP_IDLE_DESTROY_DELAY).await;
        let Some(state) = handle.try_state::<AppState>() else {
            return;
        };
        if state.current_popup_idle_gen() != generation || state.is_popup_pinned() {
            return;
        }
        if let Some(popup) = handle.get_webview_window("popup")
            && !popup.is_visible().unwrap_or(false)
        {
            info!("destroying idle Lookup Popup window to free WebView2 RAM");
            let _ = popup.destroy();
        }
    });
}

/// Returns focus to whichever Clair window (`popup` or `main`) launched Real Clips.
pub fn return_after_clips_closed<R: Runtime>(app: &AppHandle<R>) {
    let return_target = app
        .try_state::<AppState>()
        .map_or_else(|| "main".to_owned(), |s| s.clips_return_target());

    if return_target == "popup" {
        ensure_popup_window(app, None);
    } else {
        ensure_companion_window(app, None);
    }
}

/// Spawns a quiet periodic task that unloads idle ONNX OCR sessions after [`OCR_IDLE_UNLOAD_DELAY`].
pub fn spawn_ocr_idle_reaper<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(OCR_IDLE_CHECK_INTERVAL);
        loop {
            ticker.tick().await;
            if let Some(state) = app.try_state::<AppState>() {
                let _ = state.ocr.unload_if_idle(OCR_IDLE_UNLOAD_DELAY);
            }
        }
    });
}

fn position_window_near_cursor<R: Runtime>(popup: &WebviewWindow<R>, cx: i32, cy: i32) {
    let size = popup
        .outer_size()
        .ok()
        .filter(|s| s.width > 0 && s.height > 0);
    let popup_w = size.map_or(432, |s| i32::try_from(s.width).unwrap_or(432));
    let popup_h = size.map_or(520, |s| i32::try_from(s.height).unwrap_or(520));

    let active_monitor = popup
        .available_monitors()
        .ok()
        .and_then(|monitors| {
            monitors.into_iter().find(|m| {
                let pos = m.position();
                let sz = m.size();
                let mw = i32::try_from(sz.width).unwrap_or(1920);
                let mh = i32::try_from(sz.height).unwrap_or(1080);
                cx >= pos.x && cx < pos.x + mw && cy >= pos.y && cy < pos.y + mh
            })
        })
        .or_else(|| popup.current_monitor().ok().flatten());

    let monitor = active_monitor.map_or(
        ScreenRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        |m| ScreenRect {
            x: m.position().x,
            y: m.position().y,
            width: i32::try_from(m.size().width).unwrap_or(1920),
            height: i32::try_from(m.size().height).unwrap_or(1080),
        },
    );

    let (x, y) = compute_popup_position((cx, cy), (popup_w, popup_h), monitor);
    let _ = popup.set_position(PhysicalPosition::new(x, y));
}
