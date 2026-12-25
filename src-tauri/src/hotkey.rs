use std::str::FromStr;
use std::time::Duration;

use clair_core::{CoreError, LanguageCode, detect_script_language};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tracing::{info, warn};

use crate::error::CommandError;
use crate::service::{LookupOptions, perform_lookup};
use crate::state::{AppState, LookupSnapshot};
use crate::windows;

pub const EVENT_LOOKUP_UPDATED: &str = "clair://lookup-updated";

/// Initializes the Tauri global-shortcut plugin and registers the configured hotkey.
pub fn setup_global_hotkey<R: Runtime>(
    app: &AppHandle<R>,
    hotkey_str: &str,
) -> Result<(), CoreError> {
    app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    trigger_selection_lookup(app.clone());
                }
            })
            .build(),
    )
    .map_err(|err| CoreError::Platform(format!("failed to init global shortcut plugin: {err}")))?;

    register_hotkey(app, hotkey_str, None)
}

/// Unregisters any previous global shortcut and binds `hotkey_str` (e.g. `"Ctrl+Alt+T"`).
/// If registration fails and `fallback_hotkey` is provided, automatically rolls back to it.
pub fn register_hotkey<R: Runtime>(
    app: &AppHandle<R>,
    hotkey_str: &str,
    fallback_hotkey: Option<&str>,
) -> Result<(), CoreError> {
    let normalized = normalize_shortcut_syntax(hotkey_str);
    let shortcut = Shortcut::from_str(&normalized).map_err(|err| {
        CoreError::Platform(format!(
            "invalid hotkey '{hotkey_str}' (try e.g. 'Ctrl+Alt+T'): {err}"
        ))
    })?;

    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    if let Err(err) = manager.register(shortcut) {
        if let Some(prev) = fallback_hotkey
            && let Ok(prev_shortcut) = Shortcut::from_str(&normalize_shortcut_syntax(prev))
        {
            let _ = manager.register(prev_shortcut);
        }
        return Err(CoreError::Platform(format!(
            "could not register global hotkey '{hotkey_str}' (another app may own it): {err}"
        )));
    }

    info!(hotkey = %hotkey_str, "registered global lookup shortcut");
    Ok(())
}

const HOTKEY_DEBOUNCE: Duration = Duration::from_millis(350);

/// Captures highlighted text off the UI thread, positions and shows the Lookup Popup near the
/// cursor, and streams state transitions (`Loading` -> `Ready` / `Error`) to the popup.
pub fn trigger_selection_lookup<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let Some(capture_guard) = state.try_begin_lookup_capture(HOTKEY_DEBOUNCE) else {
            return;
        };

        let settings = match state.get_settings() {
            Ok(s) => s,
            Err(err) => {
                publish_lookup(
                    &app,
                    &LookupSnapshot::Error {
                        phrase: None,
                        error: CommandError::from(err),
                    },
                );
                return;
            }
        };

        let capturer = state.capturer.clone();
        let max_chars = settings.max_selection_chars;

        // Run blocking Win32 SendInput + clipboard poll on Tokio's blocking thread pool.
        let capture_result =
            tauri::async_runtime::spawn_blocking(move || capturer.capture_selection(max_chars))
                .await;
        drop(capture_guard);

        let selection = match capture_result {
            Ok(Ok(sel)) => sel,
            Ok(Err(err)) => {
                let err_payload = CommandError::from(err);
                publish_lookup(
                    &app,
                    &LookupSnapshot::Error {
                        phrase: None,
                        error: err_payload,
                    },
                );
                show_popup_near(&app, None);
                return;
            }
            Err(join_err) => {
                publish_lookup(
                    &app,
                    &LookupSnapshot::Error {
                        phrase: None,
                        error: CommandError::internal(format!(
                            "selection capture task failed: {join_err}"
                        )),
                    },
                );
                return;
            }
        };

        let preview_lang =
            detect_script_language(&selection.text).unwrap_or_else(LanguageCode::auto);
        publish_lookup(
            &app,
            &LookupSnapshot::Loading {
                phrase: selection.text.clone(),
                source_lang: preview_lang,
                target_lang: settings.target_lang.clone(),
            },
        );
        show_popup_near(&app, Some((selection.cursor_x, selection.cursor_y)));

        let phrase_copy = selection.text.clone();
        match perform_lookup(
            &state,
            LookupOptions {
                raw_phrase: selection.text,
                context: None,
                force_refresh: false,
            },
        )
        .await
        {
            Ok(result) => {
                publish_lookup(
                    &app,
                    &LookupSnapshot::Ready {
                        result: Box::new(result),
                    },
                );
            }
            Err(err) => {
                publish_lookup(
                    &app,
                    &LookupSnapshot::Error {
                        phrase: Some(phrase_copy),
                        error: CommandError::from(err),
                    },
                );
            }
        }
    });
}

/// Persists `snapshot` in `AppState` and broadcasts it to the popup `WebView` if currently open.
pub fn publish_lookup<R: Runtime>(app: &AppHandle<R>, snapshot: &LookupSnapshot) {
    app.state::<AppState>().set_latest_lookup(snapshot.clone());
    if app.get_webview_window("popup").is_some()
        && let Err(err) = app.emit_to("popup", EVENT_LOOKUP_UPDATED, snapshot)
    {
        warn!(error = %err, "failed to emit lookup update to popup");
    }
}

/// Ensures the floating Lookup Popup exists, positions it near `(cursor_x, cursor_y)` on the
/// active monitor, and focuses it.
pub fn show_popup_near<R: Runtime>(app: &AppHandle<R>, cursor: Option<(i32, i32)>) {
    windows::ensure_popup_window(app, cursor);
}

/// Normalizes user-friendly shortcut strings (`"Ctrl+Alt+T"`) into Tauri's parser format.
fn normalize_shortcut_syntax(raw: &str) -> String {
    raw.split('+')
        .map(|part| match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Control".to_owned(),
            "alt" | "option" => "Alt".to_owned(),
            "shift" => "Shift".to_owned(),
            "super" | "win" | "meta" | "cmd" => "Super".to_owned(),
            key => key.to_ascii_uppercase(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_user_friendly_hotkeys() {
        assert_eq!(normalize_shortcut_syntax("Ctrl+Alt+T"), "Control+Alt+T");
        assert_eq!(
            normalize_shortcut_syntax(" alt + shift + d "),
            "Alt+Shift+D"
        );
    }
}
