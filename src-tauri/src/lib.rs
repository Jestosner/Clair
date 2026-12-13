//! Clair desktop application shell (Tauri v2).

mod commands;
mod error;
mod hotkey;
mod reminder;
mod service;
mod state;
mod tray;

use std::path::PathBuf;
use std::sync::Arc;

use clair_audio::AudioService;
use clair_core::{FsrsScheduler, Storage};
use clair_platform_win::{WindowsSecretStore, WindowsSelectionCapturer};
use clair_storage_sqlite::SqliteStorage;
use tauri::{Manager, WindowEvent};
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

    let initial_settings = storage.load_settings().unwrap_or_default();
    let app_state = AppState::new(
        storage,
        Arc::new(FsrsScheduler::new()),
        Arc::new(WindowsSelectionCapturer::new()),
        Arc::new(WindowsSecretStore::new()),
        audio,
    );

    Some((app_state, initial_settings))
}

/// Boots Clair's logging, SQLite database, audio cache, tray icon, global shortcut, and windows.
pub fn run() {
    init_logging();

    let Some((app_state, initial_settings)) = init_app_state() else {
        return;
    };
    let initial_hotkey = initial_settings.hotkey.clone();

    let cli_minimized = std::env::args().any(|arg| arg == "--minimized" || arg == "--background");
    let start_minimized = cli_minimized || initial_settings.start_minimized;

    let builder = tauri::Builder::default()
        // Single-instance guard ensures Clair runs cleanly as a single background service:
        // launching Clair again focuses the existing instance instead of spawning duplicates.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let requested_minimized = args.iter().any(|a| a == "--minimized" || a == "--background");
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
        .setup(move |app| {
            let handle = app.handle();
            tray::setup_tray(handle)?;

            if let Err(err) = hotkey::setup_global_hotkey(handle, &initial_hotkey) {
                warn!(error = %err, hotkey = %initial_hotkey, "global hotkey failed to register on startup");
            }

            reminder::spawn_daily_reminder_loop(handle.clone());

            if !start_minimized {
                tray::show_companion_window(handle);
            }

            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            // Closing the Companion window hides it to the system tray instead of exiting Clair.
            ("main", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = window.hide();
            }
            // Closing the Real Clips viewer stops audio playback and returns to Clair seamlessly.
            ("clips", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                commands::close_clips_and_return(window.app_handle());
            }
            // Clicking outside an unpinned Lookup Popup dismisses it cleanly.
            ("popup", WindowEvent::Focused(false)) => {
                let state = window.state::<AppState>();
                if !state.is_popup_pinned() {
                    let _ = window.hide();
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_latest_lookup,
            commands::explain_text,
            commands::trigger_hotkey_lookup_now,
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
            commands::preview_card_ratings,
            commands::submit_review,
            commands::get_study_stats,
            commands::list_lookup_history,
            commands::clear_lookup_history,
            commands::get_settings,
            commands::update_settings,
            commands::get_api_key_status,
            commands::set_api_key,
            commands::delete_api_key,
            commands::get_groq_api_key_status,
            commands::set_groq_api_key,
            commands::delete_groq_api_key,
            commands::list_groq_models,
            commands::export_cards_json,
            commands::export_cards_anki_csv,
            commands::resolve_pronunciation,
            commands::get_audio_status,
            commands::clear_audio_cache,
            commands::install_voice_model,
            commands::remove_voice_model,
            commands::open_external_url,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        error!(error = %err, "error running Clair desktop application");
    }
}

fn init_logging() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let log_dir = app_data_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("clair.log");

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
