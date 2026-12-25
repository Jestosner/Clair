//! Automatic signed update checker & installer powered by `tauri-plugin-updater`,
//! with a read-only GitHub Releases API fallback when `latest.json` is not published yet.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt as _;
use tauri_plugin_updater::{Update, UpdaterExt as _};
use tracing::{info, warn};

use crate::error::CommandError;
use crate::state::AppState;

pub const EVENT_UPDATE_STATUS: &str = "clair://update-status";

const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Jestosner/Clair/releases/latest";
const USER_AGENT: &str = concat!(
    "ClairLanguageApp/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Jestosner/Clair)"
);

/// Current lifecycle state of Clair's automatic updater, mirrored to the Companion & Updates UI.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateStatus {
    Idle {
        #[serde(rename = "lastCheckedAt", skip_serializing_if = "Option::is_none")]
        last_checked_at: Option<String>,
    },
    Checking,
    UpToDate {
        #[serde(rename = "currentVersion")]
        current_version: String,
        #[serde(rename = "lastCheckedAt", skip_serializing_if = "Option::is_none")]
        last_checked_at: Option<String>,
    },
    Available {
        #[serde(rename = "currentVersion")]
        current_version: String,
        version: String,
        notes: Option<String>,
        #[serde(rename = "pubDate", skip_serializing_if = "Option::is_none")]
        pub_date: Option<String>,
        #[serde(rename = "lastCheckedAt", skip_serializing_if = "Option::is_none")]
        last_checked_at: Option<String>,
        #[serde(rename = "downloadUrl", skip_serializing_if = "Option::is_none")]
        download_url: Option<String>,
    },
    Downloading {
        version: String,
        #[serde(rename = "downloadedBytes")]
        downloaded_bytes: u64,
        #[serde(rename = "totalBytes")]
        total_bytes: Option<u64>,
        percent: u8,
    },
    Installing {
        version: String,
    },
    Error {
        message: String,
        #[serde(rename = "lastCheckedAt", skip_serializing_if = "Option::is_none")]
        last_checked_at: Option<String>,
    },
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self::Idle {
            last_checked_at: None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct GithubLatestRelease {
    tag_name: String,
    body: Option<String>,
    published_at: Option<String>,
    html_url: Option<String>,
}

/// Spawns a non-blocking startup update check 5 seconds after boot.
///
/// - When `auto_update_enabled` is `true` and a newer signed release is published on GitHub,
///   Clair notifies the user, downloads and cryptographically verifies the installer, installs
///   it cleanly, and relaunches automatically.
/// - When `auto_update_enabled` is `false`, Clair still runs a silent check-only pass so the
///   **Updates** sidebar tab lights up when a new release is ready without auto-installing.
pub fn spawn_startup_update_check(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;

        let auto_enabled = app
            .try_state::<AppState>()
            .and_then(|s| s.get_settings().ok())
            .is_none_or(|settings| settings.auto_update_enabled);

        if let Err(err) = check_and_maybe_install(&app, auto_enabled, true).await {
            warn!(error = %err.message, "background update check did not complete");
        }
    });
}

/// Checks GitHub Releases (`latest.json`, falling back to GitHub Releases API when `latest.json`
/// has not yet been published) for a newer version of Clair.
///
/// - When `install_if_found` is `true` and a signed `latest.json` update is found, automatically
///   downloads, verifies, installs, and restarts.
/// - When `silent_errors` is `true` (background startup check), network/offline errors reset cleanly
///   to `Idle` instead of flashing an error banner to the user.
pub async fn check_and_maybe_install(
    app: &AppHandle,
    install_if_found: bool,
    silent_errors: bool,
) -> Result<UpdateStatus, CommandError> {
    let state = app.state::<AppState>();
    let Some(_guard) = state.try_begin_update_check() else {
        return Ok(state.get_update_status());
    };

    let current_version = env!("CARGO_PKG_VERSION").to_owned();
    publish_status(app, &UpdateStatus::Checking);

    let updater = match app.updater() {
        Ok(u) => u,
        Err(err) => {
            return handle_update_error(app, silent_errors, format!("updater init failed: {err}"));
        }
    };

    match updater.check().await {
        Ok(Some(update)) => {
            finish_signed_update(
                app,
                update,
                current_version,
                install_if_found,
                silent_errors,
            )
            .await
        }
        Ok(None) => {
            let status = UpdateStatus::UpToDate {
                current_version,
                last_checked_at: Some(Utc::now().to_rfc3339()),
            };
            publish_status(app, &status);
            Ok(status)
        }
        Err(primary_err) => {
            warn!(
                error = %primary_err,
                "signed updater manifest unavailable; checking GitHub Releases API fallback"
            );
            match fetch_github_release_status(
                &state.http_client,
                GITHUB_LATEST_RELEASE_URL,
                &current_version,
            )
            .await
            {
                Ok(status) => {
                    publish_status(app, &status);
                    Ok(status)
                }
                Err(fallback_err) => handle_update_error(
                    app,
                    silent_errors,
                    format!("Could not check for updates: {fallback_err}"),
                ),
            }
        }
    }
}

async fn finish_signed_update(
    app: &AppHandle,
    update: Update,
    current_version: String,
    install_if_found: bool,
    silent_errors: bool,
) -> Result<UpdateStatus, CommandError> {
    let checked_at = Utc::now().to_rfc3339();
    let next_version = update.version.clone();
    let notes = update.body.clone();
    let pub_date = update
        .date
        .and_then(|dt| DateTime::<Utc>::from_timestamp(dt.unix_timestamp(), 0))
        .map(|dt| dt.to_rfc3339());
    info!(
        current = %current_version,
        next = %next_version,
        auto_install = install_if_found,
        "found newer signed Clair release"
    );

    let available = UpdateStatus::Available {
        current_version,
        version: next_version.clone(),
        notes,
        pub_date,
        last_checked_at: Some(checked_at),
        download_url: None,
    };
    publish_status(app, &available);

    if !install_if_found {
        return Ok(available);
    }

    download_and_restart(app, update, next_version, silent_errors).await
}

async fn fetch_github_release_status(
    client: &reqwest::Client,
    endpoint: &str,
    current_version: &str,
) -> Result<UpdateStatus, String> {
    let response = client
        .get(endpoint)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|err| format!("unable to reach GitHub Releases: {err}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "GitHub Releases returned HTTP {}",
            response.status()
        ));
    }

    let release: GithubLatestRelease = response
        .json()
        .await
        .map_err(|err| format!("invalid GitHub release metadata: {err}"))?;

    let checked_at = Utc::now().to_rfc3339();
    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();

    if is_newer_version(&latest_version, current_version) {
        info!(
            current = %current_version,
            latest = %latest_version,
            "found newer Clair release via GitHub Releases API"
        );
        Ok(UpdateStatus::Available {
            current_version: current_version.to_owned(),
            version: latest_version,
            notes: release.body.filter(|b| !b.trim().is_empty()),
            pub_date: release.published_at,
            last_checked_at: Some(checked_at),
            download_url: release.html_url,
        })
    } else {
        Ok(UpdateStatus::UpToDate {
            current_version: current_version.to_owned(),
            last_checked_at: Some(checked_at),
        })
    }
}

fn is_newer_version(candidate: &str, current: &str) -> bool {
    match (parse_semver_core(candidate), parse_semver_core(current)) {
        (Some(cand), Some(curr)) => cand > curr,
        _ => false,
    }
}

fn parse_semver_core(raw: &str) -> Option<(u64, u64, u64)> {
    let core = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

async fn download_and_restart(
    app: &AppHandle,
    update: Update,
    next_version: String,
    silent_errors: bool,
) -> Result<UpdateStatus, CommandError> {
    let _ = app
        .notification()
        .builder()
        .title(format!("Updating Clair to v{next_version}"))
        .body("Downloading verified update in the background. Clair will relaunch automatically.")
        .show();

    let downloaded_acc = Arc::new(AtomicU64::new(0));
    let last_emitted = Arc::new(AtomicU64::new(0));
    let progress_app = app.clone();
    let progress_ver = next_version.clone();
    let finish_app = app.clone();
    let finish_ver = next_version.clone();

    publish_status(
        app,
        &UpdateStatus::Downloading {
            version: next_version.clone(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: 0,
        },
    );

    let install_res = update
        .download_and_install(
            move |chunk_len, total_bytes| {
                let done = downloaded_acc.fetch_add(chunk_len as u64, Ordering::Relaxed)
                    + (chunk_len as u64);
                let prev = last_emitted.load(Ordering::Relaxed);
                if done.saturating_sub(prev) >= 128 * 1024 || total_bytes.is_some_and(|t| done >= t)
                {
                    last_emitted.store(done, Ordering::Relaxed);
                    let percent = total_bytes.filter(|&t| t > 0).map_or(0, |t| {
                        u8::try_from((done.saturating_mul(100) / t).min(100)).unwrap_or(100)
                    });
                    publish_status(
                        &progress_app,
                        &UpdateStatus::Downloading {
                            version: progress_ver.clone(),
                            downloaded_bytes: done,
                            total_bytes,
                            percent,
                        },
                    );
                }
            },
            move || {
                publish_status(
                    &finish_app,
                    &UpdateStatus::Installing {
                        version: finish_ver.clone(),
                    },
                );
            },
        )
        .await;

    if let Err(err) = install_res {
        return handle_update_error(
            app,
            silent_errors,
            format!("Update download/install failed: {err}"),
        );
    }

    let installing = UpdateStatus::Installing {
        version: next_version,
    };
    publish_status(app, &installing);

    // Relaunch into the newly installed version seamlessly.
    app.restart();
}

fn handle_update_error(
    app: &AppHandle,
    silent_errors: bool,
    message: String,
) -> Result<UpdateStatus, CommandError> {
    let checked_at = Utc::now().to_rfc3339();
    if silent_errors {
        warn!(error = %message, "silent background update check failed");
        let idle = UpdateStatus::Idle {
            last_checked_at: None,
        };
        publish_status(app, &idle);
        Ok(idle)
    } else {
        publish_status(
            app,
            &UpdateStatus::Error {
                message: message.clone(),
                last_checked_at: Some(checked_at),
            },
        );
        Err(CommandError::internal(message))
    }
}

fn publish_status(app: &AppHandle, status: &UpdateStatus) {
    if let Some(state) = app.try_state::<AppState>() {
        state.set_update_status(status.clone());
    }
    let _ = app.emit(EVENT_UPDATE_STATUS, status);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semantic_versions_accurately() {
        assert!(!is_newer_version("1.0.1", "1.0.1"));
        assert!(!is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.1.0", "1.0.1"));
        assert!(is_newer_version("v1.10.0", "1.2.9"));
        assert!(is_newer_version("2.0.0", "1.99.99"));
    }
}
