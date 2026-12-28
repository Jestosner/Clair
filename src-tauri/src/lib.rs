//! Clair desktop application shell (Tauri v2).

mod commands;
mod error;
mod hotkey;
mod reminder;
mod service;
mod state;
mod tray;
mod updater;
mod windows;

use std::path::PathBuf;
use std::sync::Arc;

use clair_audio::AudioService;
use clair_core::{FsrsScheduler, Storage};
use clair_ocr::LocalOcrService;
use clair_platform_win::{WindowsSecretStore, WindowsSelectionCapturer};
use clair_storage_sqlite::SqliteStorage;
use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

/// Resolves `%APPDATA%\Clair` on Windows (or platform config dir elsewhere).
fn app_data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Clair")
}

fn init_app_state() -> Option<(AppState, clair_core::AppSettings)> {
    let data_dir = app_data_dir();
    let db_path = data_dir.join("clair.db");
    info!(path = %db_path.display(), "opening Clair SQLite database");

    let storage = match SqliteStorage::open(&db_path) {
        Ok(s) => Arc::new(s),
        Err(err) => {
            error!(error = %err, "fatal: failed to open Clair database");
            return None;
        }
    };

    let audio = match AudioService::new(data_dir.join("audio"), data_dir.join("voices")) {
        Ok(a) => Arc::new(a),
        Err(err) => {
            error!(error = %err, "fatal: failed to initialize audio service");
            return None;
        }
    };

    let ocr = Arc::new(LocalOcrService::new(data_dir.join("ocr")));

    let initial_settings = storage.load_settings().unwrap_or_default();
    let app_state = AppState::new(
        storage,
        Arc::new(FsrsScheduler::new()),
        Arc::new(WindowsSelectionCapturer::new()),
        Arc::new(WindowsSecretStore::new()),
        audio,
        ocr,
    );

    Some((app_state, initial_settings))
}

/// Boots Clair's logging, panic hook, SQLite database, audio cache, tray icon, global shortcut, and windows.
pub fn run() {
    init_logging();
    install_panic_hook();

    let Some((app_state, initial_settings)) = init_app_state() else {
        return;
    };
    let initial_hotkey = initial_settings.hotkey.clone();
    let initial_ocr_hotkey = initial_settings.ocr_hotkey.clone();

    let cli_minimized = std::env::args().any(|arg| arg == "--minimized" || arg == "--background");
    let start_minimized = cli_minimized || initial_settings.start_minimized;

    let builder = build_tauri_builder(
        app_state,
        initial_hotkey,
        initial_ocr_hotkey,
        start_minimized,
    );

    match builder.build(tauri::generate_context!()) {
        Ok(app) => {
            app.run(|_app_handle, event| {
                if let RunEvent::ExitRequested { api, code, .. } = event
                    && code.is_none()
                {
                    // Keep Clair running silently in the system tray with zero WebView2 processes
                    // when all windows are closed. Explicit `app.exit(0)` passes `Some(0)` and exits.
                    api.prevent_exit();
                }
            });
        }
        Err(err) => {
            error!(error = %err, "error building Clair desktop application");
        }
    }
}

fn build_tauri_builder(
    app_state: AppState,
    initial_hotkey: String,
    initial_ocr_hotkey: String,
    start_minimized: bool,
) -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        // Single-instance guard ensures Clair runs cleanly as a single background service:
        // launching Clair again focuses the existing instance instead of spawning duplicates.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let requested_minimized = args
                .iter()
                .any(|a| a == "--minimized" || a == "--background");
            if !requested_minimized {
                tray::show_companion_window(app);
            }
        }))
        .manage(app_state)
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            setup_app(
                app.handle(),
                &initial_hotkey,
                &initial_ocr_hotkey,
                start_minimized,
            )?;
            Ok(())
        })
        .on_window_event(handle_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::get_latest_lookup,
            commands::get_popup_chat,
            commands::explain_text,
            commands::ask_follow_up,
            commands::save_followup_chat,
            commands::list_followup_chats,
            commands::delete_followup_chat,
            commands::clear_followup_chats,
            commands::trigger_hotkey_lookup_now,
            commands::set_hotkeys_suspended,
            commands::set_popup_pinned,
            commands::hide_popup,
            commands::hide_companion_window,
            commands::minimize_companion_window,
            commands::toggle_maximize_companion_window,
            commands::is_companion_maximized,
            commands::open_companion_window,
            commands::open_companion_tab,
            commands::open_popup_window,
            commands::resize_popup,
            commands::broadcast_theme,
            commands::get_service_status,
            commands::open_real_clips,
            commands::save_flashcard,
            commands::update_flashcard,
            commands::delete_flashcard,
            commands::list_flashcards,
            commands::list_due_flashcards,
            commands::list_flashcard_tags,
            commands::preview_card_ratings,
            commands::submit_review,
            commands::get_study_stats,
            commands::list_lookup_history,
            commands::clear_lookup_history,
            commands::get_settings,
            commands::update_settings,
            commands::get_gemini_api_key_status,
            commands::set_gemini_api_key,
            commands::delete_gemini_api_key,
            commands::get_groq_api_key_status,
            commands::set_groq_api_key,
            commands::delete_groq_api_key,
            commands::list_groq_models,
            commands::export_cards_json,
            commands::import_cards_json,
            commands::export_cards_anki_csv,
            commands::reset_local_data,
            commands::resolve_pronunciation,
            commands::get_audio_status,
            commands::clear_audio_cache,
            commands::install_voice_model,
            commands::remove_voice_model,
            commands::get_ocr_status,
            commands::install_ocr_language,
            commands::remove_ocr_language,
            commands::clear_ocr_models,
            commands::start_screen_ocr,
            commands::get_ocr_screenshot,
            commands::cancel_screen_ocr,
            commands::submit_ocr_region,
            commands::get_app_version,
            commands::get_update_status,
            commands::check_for_update,
            commands::open_external_url,
        ])
}

fn setup_app(
    handle: &tauri::AppHandle,
    initial_hotkey: &str,
    initial_ocr_hotkey: &str,
    start_minimized: bool,
) -> tauri::Result<()> {
    tray::setup_tray(handle)?;

    if let Err(err) = hotkey::setup_global_hotkeys(handle, initial_hotkey, initial_ocr_hotkey) {
        warn!(
            error = %err,
            hotkey = %initial_hotkey,
            ocr_hotkey = %initial_ocr_hotkey,
            "global hotkeys failed to register on startup"
        );
    }

    reminder::spawn_daily_reminder_loop(handle.clone());
    updater::spawn_startup_update_check(handle.clone());
    windows::spawn_ocr_idle_reaper(handle.clone());

    if !start_minimized {
        windows::show_companion_window_async(handle, None);
    }

    Ok(())
}

fn handle_window_event(window: &tauri::Window, event: &WindowEvent) {
    match (window.label(), event) {
        // Closing Real Clips destroys its WebView2 renderer natively and returns focus to Clair.
        ("clips", WindowEvent::CloseRequested { .. }) => {
            let handle = window.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                windows::return_after_clips_closed(&handle);
            });
        }
        // Closing the Screen OCR overlay frees the captured monitor buffer and destroys the WebView.
        ("ocr", WindowEvent::CloseRequested { .. }) => {
            window.state::<AppState>().set_ocr_session(None);
        }
        // Clicking outside an unpinned Lookup Popup hides it immediately and destroys it after idle
        // (ignoring transient focus bounces right after showing/creating the popup on Windows).
        ("popup", WindowEvent::Focused(false)) => {
            let state = window.state::<AppState>();
            if !state.is_popup_pinned() && !state.is_popup_focus_guard_active() {
                windows::hide_popup_and_schedule_eviction(window.app_handle());
            }
        }
        // Safety guard: never leave global shortcuts suspended if Companion loses focus or closes
        // mid-recording in Settings.
        (
            "main",
            WindowEvent::Focused(false)
            | WindowEvent::CloseRequested { .. }
            | WindowEvent::Destroyed,
        ) => {
            let state = window.state::<AppState>();
            if state.are_hotkeys_suspended() {
                hotkey::resume_global_hotkeys(window.app_handle());
            }
        }
        _ => {}
    }
}

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log_dir = app_data_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("clair.log");
    rotate_log_if_oversized(&log_path, MAX_LOG_BYTES);

    if let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .try_init();
    }
}

fn rotate_log_if_oversized(log_path: &std::path::Path, max_bytes: u64) {
    let Ok(meta) = std::fs::metadata(log_path) else {
        return;
    };
    if meta.len() < max_bytes {
        return;
    }
    let backup = log_path.with_extension("log.1");
    let _ = std::fs::remove_file(&backup);
    let _ = std::fs::rename(log_path, &backup);
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map_or_else(
            || "unknown".to_owned(),
            |loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
        );
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic payload");
        error!(location = %location, panic = %payload, "fatal panic captured by Clair panic hook");
        previous(info);
    }));
}
