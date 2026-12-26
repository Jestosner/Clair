use chrono::Utc;
use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tracing::warn;

use crate::commands;
use crate::hotkey;
use crate::state::AppState;

const TRAY_ID: &str = "clair-tray";
const MENU_DUE: &str = "tray-review-due";
const MENU_OPEN: &str = "tray-open";
const MENU_LOOKUP: &str = "tray-lookup";
const MENU_OCR: &str = "tray-ocr";
const MENU_QUIT: &str = "tray-quit";

/// Initializes the Windows system tray icon, menu, and click handlers.
pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let due_count = current_due_count(app);
    let menu = build_tray_menu(app, due_count)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(format_tooltip(due_count))
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_DUE | MENU_OPEN => {
                show_companion_window(app);
            }
            MENU_LOOKUP => {
                hotkey::trigger_selection_lookup(app.clone());
            }
            MENU_OCR => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::launch_screen_ocr(handle).await {
                        warn!(error = %err.message, "tray Screen OCR failed to start");
                    }
                });
            }
            MENU_QUIT => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_companion_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

/// Refreshes the passive due-card count shown in the system tray tooltip and menu.
pub fn refresh_tray_due_count(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    let due_count = current_due_count(app);
    if let Err(err) = tray.set_tooltip(Some(format_tooltip(due_count))) {
        warn!(error = %err, "failed to update tray tooltip");
    }
    if let Ok(menu) = build_tray_menu(app, due_count)
        && let Err(err) = tray.set_menu(Some(menu))
    {
        warn!(error = %err, "failed to update tray menu");
    }
}

/// Brings the Companion window to the front (creating it lazily if closed).
pub fn show_companion_window(app: &AppHandle) {
    crate::windows::show_companion_window_async(app, None);
}

fn current_due_count(app: &AppHandle) -> u64 {
    app.try_state::<AppState>()
        .and_then(|state| state.storage.count_due_cards(Utc::now()).ok())
        .unwrap_or(0)
}

fn build_tray_menu(
    app: &AppHandle,
    due_count: u64,
) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let due_label = if due_count == 0 {
        "Review Cards (All caught up)".to_owned()
    } else if due_count == 1 {
        "Review Due Cards (1 due)".to_owned()
    } else {
        format!("Review Due Cards ({due_count} due)")
    };

    let (lookup_hotkey, ocr_hotkey) = app
        .try_state::<AppState>()
        .and_then(|state| state.get_settings().ok())
        .map_or_else(
            || (None, None),
            |s| {
                let lookup = (!s.hotkey.trim().is_empty()).then_some(s.hotkey);
                let ocr = (!s.ocr_hotkey.trim().is_empty()).then_some(s.ocr_hotkey);
                (lookup, ocr)
            },
        );
    let lookup_label = lookup_hotkey.map_or_else(
        || "Explain Highlighted Text".to_owned(),
        |k| format!("Explain Highlighted Text ({k})"),
    );
    let ocr_label = ocr_hotkey.map_or_else(
        || "Scan Screen Text (OCR)".to_owned(),
        |k| format!("Scan Screen Text ({k})"),
    );

    let due_item = MenuItemBuilder::with_id(MENU_DUE, due_label).build(app)?;
    let lookup_item = MenuItemBuilder::with_id(MENU_LOOKUP, lookup_label).build(app)?;
    let ocr_item = MenuItemBuilder::with_id(MENU_OCR, ocr_label).build(app)?;
    let open_item = MenuItemBuilder::with_id(MENU_OPEN, "Open Clair").build(app)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItemBuilder::with_id(MENU_QUIT, "Quit Clair").build(app)?;

    MenuBuilder::new(app)
        .items(&[
            &due_item,
            &lookup_item,
            &ocr_item,
            &open_item,
            &sep,
            &quit_item,
        ])
        .build()
}

fn format_tooltip(due_count: u64) -> String {
    match due_count {
        0 => "Clair: All caught up".to_owned(),
        1 => "Clair: 1 card due for review".to_owned(),
        n => format!("Clair: {n} cards due for review"),
    }
}
