use std::time::Duration;

use chrono::{Local, NaiveDate, Timelike, Utc};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_notification::NotificationExt;
use tracing::warn;

use crate::state::AppState;

/// Spawns a quiet once-per-minute background loop that fires at most ONE gentle Windows
/// reminder per day if `daily_reminder_enabled` is turned on in Settings and cards are due.
pub fn spawn_daily_reminder_loop<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        let mut last_notified_day: Option<NaiveDate> = None;
        let mut ticker = tokio::time::interval(Duration::from_secs(60));

        loop {
            ticker.tick().await;

            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };
            let Ok(settings) = state.storage.load_settings() else {
                continue;
            };
            if !settings.daily_reminder_enabled {
                continue;
            }

            let local_now = Local::now();
            let today = local_now.date_naive();
            if last_notified_day == Some(today) {
                continue;
            }

            if local_now.hour() != u32::from(settings.daily_reminder_hour) {
                continue;
            }

            let due = state.storage.count_due_cards(Utc::now()).unwrap_or(0);
            if due == 0 {
                continue;
            }

            let body = if due == 1 {
                "You have 1 card ready for a quick review.".to_owned()
            } else {
                format!("You have {due} cards ready for a quick review.")
            };

            if let Err(err) = app
                .notification()
                .builder()
                .title("Clair — Time to Review")
                .body(body)
                .show()
            {
                warn!(error = %err, "failed to show daily reminder notification");
            } else {
                last_notified_day = Some(today);
            }
        }
    });
}
