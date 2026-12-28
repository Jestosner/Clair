use std::str::FromStr;
use std::time::Duration;

use clair_core::{CoreError, LanguageCode, detect_script_language};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tracing::{info, warn};

use crate::commands;
use crate::error::CommandError;
use crate::service::{LookupOptions, perform_lookup};
use crate::state::{AppState, LookupSnapshot, ShortcutAction};
use crate::windows;

pub const EVENT_LOOKUP_UPDATED: &str = "clair://lookup-updated";

/// Initializes the Tauri global-shortcut plugin and registers the lookup and Screen OCR hotkeys.
pub fn setup_global_hotkeys(
    app: &AppHandle,
    lookup_hotkey: &str,
    ocr_hotkey: &str,
) -> Result<(), CoreError> {
    app.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, shortcut, event| {
                if event.state() != ShortcutState::Pressed {
                    return;
                }
                let action = app.state::<AppState>().shortcut_action(shortcut);
                match action {
                    Some(ShortcutAction::Lookup) => {
                        trigger_selection_lookup(app.clone());
                    }
                    Some(ShortcutAction::Ocr) => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = commands::launch_screen_ocr(handle).await {
                                warn!(error = %err.message, "Screen OCR hotkey failed to start");
                            }
                        });
                    }
                    None => {}
                }
            })
            .build(),
    )
    .map_err(|err| CoreError::Platform(format!("failed to init global shortcut plugin: {err}")))?;

    register_hotkeys(app, lookup_hotkey, ocr_hotkey, None, None)
}

/// Temporarily unregisters all OS global shortcuts while recording a new shortcut in Settings.
pub fn suspend_global_hotkeys<R: Runtime>(app: &AppHandle<R>) {
    if let Some(state) = app.try_state::<AppState>() {
        state.set_hotkeys_suspended(true);
        state.set_registered_shortcuts(None, None);
    }
    if let Err(err) = app.global_shortcut().unregister_all() {
        warn!(error = %err, "failed to unregister global shortcuts while suspending");
    }
}

/// Restores saved global shortcuts if they were suspended for hotkey recording.
pub fn resume_global_hotkeys<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if !state.set_hotkeys_suspended(false) {
        return;
    }

    match state.get_settings() {
        Ok(settings) => {
            if let Err(err) =
                register_hotkeys(app, &settings.hotkey, &settings.ocr_hotkey, None, None)
            {
                warn!(
                    error = %err,
                    hotkey = %settings.hotkey,
                    ocr_hotkey = %settings.ocr_hotkey,
                    "failed to resume global shortcuts after recording"
                );
            }
        }
        Err(err) => {
            warn!(error = %err, "failed to load settings while resuming global shortcuts");
        }
    }
}

/// Validates and registers the lookup shortcut (required) and Screen OCR shortcut (empty disables).
/// Rolls back to the fallback pair if registration fails during a live Settings update.
pub fn register_hotkeys<R: Runtime>(
    app: &AppHandle<R>,
    lookup_hotkey: &str,
    ocr_hotkey: &str,
    fallback_lookup: Option<&str>,
    fallback_ocr: Option<&str>,
) -> Result<(), CoreError> {
    let (lookup_shortcut, ocr_shortcut) = validate_hotkey_pair(lookup_hotkey, ocr_hotkey)?;

    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    if let Err(err) = manager.register(lookup_shortcut) {
        let (restored_lookup, restored_ocr) =
            rollback_hotkeys(manager, fallback_lookup, fallback_ocr);
        set_state_shortcuts(app, restored_lookup, restored_ocr);
        return Err(CoreError::Platform(format!(
            "could not register lookup hotkey '{lookup_hotkey}' (another app may own it): {err}"
        )));
    }

    if let Some(ocr_sc) = ocr_shortcut
        && let Err(err) = manager.register(ocr_sc)
    {
        if fallback_lookup.is_some() {
            let _ = manager.unregister_all();
            let (restored_lookup, restored_ocr) =
                rollback_hotkeys(manager, fallback_lookup, fallback_ocr);
            set_state_shortcuts(app, restored_lookup, restored_ocr);
        } else {
            set_state_shortcuts(app, Some(lookup_shortcut), None);
        }
        return Err(CoreError::Platform(format!(
            "could not register Screen OCR hotkey '{ocr_hotkey}' (another app may own it): {err}"
        )));
    }

    set_state_shortcuts(app, Some(lookup_shortcut), ocr_shortcut);
    info!(
        lookup_hotkey = %lookup_hotkey,
        ocr_hotkey = %ocr_hotkey,
        "registered global shortcuts"
    );
    Ok(())
}

fn set_state_shortcuts<R: Runtime>(
    app: &AppHandle<R>,
    lookup: Option<Shortcut>,
    ocr: Option<Shortcut>,
) {
    if let Some(state) = app.try_state::<AppState>() {
        state.set_registered_shortcuts(lookup, ocr);
    }
}

fn rollback_hotkeys<R: Runtime>(
    manager: &tauri_plugin_global_shortcut::GlobalShortcut<R>,
    fallback_lookup: Option<&str>,
    fallback_ocr: Option<&str>,
) -> (Option<Shortcut>, Option<Shortcut>) {
    let restored_lookup = fallback_lookup
        .and_then(|raw| parse_shortcut(raw, "lookup").ok())
        .filter(|sc| manager.register(*sc).is_ok());
    let restored_ocr = fallback_ocr
        .filter(|raw| !raw.trim().is_empty())
        .and_then(|raw| parse_shortcut(raw, "Screen OCR").ok())
        .filter(|sc| Some(*sc) != restored_lookup && manager.register(*sc).is_ok());
    (restored_lookup, restored_ocr)
}

fn validate_hotkey_pair(
    lookup_str: &str,
    ocr_str: &str,
) -> Result<(Shortcut, Option<Shortcut>), CoreError> {
    let lookup_trimmed = lookup_str.trim();
    if lookup_trimmed.is_empty() {
        return Err(CoreError::Platform(
            "Lookup hotkey cannot be empty (try e.g. 'Ctrl+Alt+T').".to_owned(),
        ));
    }
    let lookup = parse_shortcut(lookup_trimmed, "lookup")?;

    let ocr_trimmed = ocr_str.trim();
    let ocr = if ocr_trimmed.is_empty() {
        None
    } else {
        let sc = parse_shortcut(ocr_trimmed, "Screen OCR")?;
        if sc == lookup {
            return Err(CoreError::Platform(
                "Lookup and Screen OCR hotkeys cannot be the same.".to_owned(),
            ));
        }
        Some(sc)
    };

    Ok((lookup, ocr))
}

fn parse_shortcut(raw: &str, label: &str) -> Result<Shortcut, CoreError> {
    let normalized = normalize_shortcut_syntax(raw);
    Shortcut::from_str(&normalized).map_err(|err| {
        CoreError::Platform(format!(
            "invalid {label} hotkey '{raw}' (try e.g. 'Ctrl+Alt+T'): {err}"
        ))
    })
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
        .map(|part| normalize_shortcut_token(part.trim()))
        .collect::<Vec<_>>()
        .join("+")
}

fn normalize_shortcut_token(token: &str) -> String {
    match token.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => "Control".to_owned(),
        "alt" | "option" => "Alt".to_owned(),
        "shift" => "Shift".to_owned(),
        "super" | "win" | "meta" | "cmd" => "Super".to_owned(),
        "space" | "spacebar" => "Space".to_owned(),
        "up" | "arrowup" => "ArrowUp".to_owned(),
        "down" | "arrowdown" => "ArrowDown".to_owned(),
        "left" | "arrowleft" => "ArrowLeft".to_owned(),
        "right" | "arrowright" => "ArrowRight".to_owned(),
        "pageup" => "PageUp".to_owned(),
        "pagedown" => "PageDown".to_owned(),
        "home" => "Home".to_owned(),
        "end" => "End".to_owned(),
        "insert" => "Insert".to_owned(),
        "delete" | "del" => "Delete".to_owned(),
        "tab" => "Tab".to_owned(),
        "enter" | "return" => "Enter".to_owned(),
        "backspace" => "Backspace".to_owned(),
        "esc" | "escape" => "Escape".to_owned(),
        "-" | "minus" => "Minus".to_owned(),
        "=" | "equal" => "Equal".to_owned(),
        "[" | "bracketleft" => "BracketLeft".to_owned(),
        "]" | "bracketright" => "BracketRight".to_owned(),
        "\\" | "backslash" => "Backslash".to_owned(),
        ";" | "semicolon" => "Semicolon".to_owned(),
        "'" | "quote" => "Quote".to_owned(),
        "," | "comma" => "Comma".to_owned(),
        "." | "period" => "Period".to_owned(),
        "/" | "slash" => "Slash".to_owned(),
        "`" | "backquote" => "Backquote".to_owned(),
        "numpad0" => "Numpad0".to_owned(),
        "numpad1" => "Numpad1".to_owned(),
        "numpad2" => "Numpad2".to_owned(),
        "numpad3" => "Numpad3".to_owned(),
        "numpad4" => "Numpad4".to_owned(),
        "numpad5" => "Numpad5".to_owned(),
        "numpad6" => "Numpad6".to_owned(),
        "numpad7" => "Numpad7".to_owned(),
        "numpad8" => "Numpad8".to_owned(),
        "numpad9" => "Numpad9".to_owned(),
        "numpadadd" => "NumpadAdd".to_owned(),
        "numpadsubtract" => "NumpadSubtract".to_owned(),
        "numpadmultiply" => "NumpadMultiply".to_owned(),
        "numpaddivide" => "NumpadDivide".to_owned(),
        "numpaddecimal" => "NumpadDecimal".to_owned(),
        "numpadenter" => "NumpadEnter".to_owned(),
        "numpadequal" => "NumpadEqual".to_owned(),
        key => key.to_ascii_uppercase(),
    }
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
        assert_eq!(
            normalize_shortcut_syntax("Ctrl+Shift+Space"),
            "Control+Shift+Space"
        );
        assert_eq!(
            normalize_shortcut_syntax("Ctrl+Alt+Up"),
            "Control+Alt+ArrowUp"
        );
        assert_eq!(
            normalize_shortcut_syntax("Win+Alt+PageDown"),
            "Super+Alt+PageDown"
        );
        assert_eq!(normalize_shortcut_syntax("Ctrl+Alt+-"), "Control+Alt+Minus");
        assert_eq!(
            normalize_shortcut_syntax("Ctrl+Alt+Numpad7"),
            "Control+Alt+Numpad7"
        );
    }

    #[test]
    fn parses_recorded_special_and_standard_shortcuts() {
        let samples = [
            "Ctrl+Alt+T",
            "Ctrl+Shift+9",
            "Ctrl+Alt+F8",
            "F12",
            "Ctrl+Shift+Space",
            "Ctrl+Alt+Up",
            "Ctrl+Alt+Down",
            "Ctrl+Alt+Left",
            "Ctrl+Alt+Right",
            "Ctrl+Alt+PageUp",
            "Ctrl+Alt+PageDown",
            "Ctrl+Alt+Home",
            "Ctrl+Alt+End",
            "Ctrl+Alt+Insert",
            "Ctrl+Alt+Delete",
            "Ctrl+Alt+Tab",
            "Ctrl+Alt+Enter",
            "Ctrl+Alt+-",
            "Ctrl+Alt+=",
            "Ctrl+Alt+[",
            "Ctrl+Alt+]",
            "Ctrl+Alt+\\",
            "Ctrl+Alt+;",
            "Ctrl+Alt+'",
            "Ctrl+Alt+,",
            "Ctrl+Alt+.",
            "Ctrl+Alt+/",
            "Ctrl+Alt+`",
            "Ctrl+Alt+Numpad0",
            "Ctrl+Alt+Numpad9",
            "Ctrl+Alt+NumpadAdd",
            "Ctrl+Alt+NumpadSubtract",
            "Ctrl+Alt+NumpadMultiply",
            "Ctrl+Alt+NumpadDivide",
            "Ctrl+Alt+NumpadDecimal",
            "Ctrl+Alt+NumpadEnter",
        ];

        for sample in samples {
            parse_shortcut(sample, "test")
                .unwrap_or_else(|err| panic!("expected '{sample}' to parse cleanly: {err}"));
        }
    }

    #[test]
    fn validates_lookup_and_ocr_hotkey_pair() {
        let (lookup, ocr) =
            validate_hotkey_pair("Ctrl+Alt+T", "Ctrl+Alt+O").expect("valid distinct pair");
        assert_ne!(Some(lookup), ocr);
        assert!(ocr.is_some());

        let (_, disabled_ocr) = validate_hotkey_pair("Ctrl+Alt+T", "   ").expect("empty disables");
        assert!(disabled_ocr.is_none());

        assert!(validate_hotkey_pair("Ctrl+Alt+T", "control + alt + t").is_err());
        assert!(validate_hotkey_pair("", "Ctrl+Alt+O").is_err());
        assert!(validate_hotkey_pair("Ctrl+Alt+T", "NotAKey+???").is_err());
    }
}
