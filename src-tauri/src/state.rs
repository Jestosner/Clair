use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use clair_audio::AudioService;
use clair_core::{Explanation, LanguageCode, Scheduler, SecretStore, SelectionCapturer, Storage};
use serde::Serialize;

use crate::error::CommandError;

/// Complete explanation payload shared between Rust and the Lookup Popup UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookupResult {
    pub phrase: String,
    pub normalized_phrase: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub context: Option<String>,
    pub explanation: Explanation,
    pub from_cache: bool,
    pub existing_card_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_used: Option<String>,
}

/// Latest popup state snapshot stored in [`AppState`] so the popup `WebView` can hydrate
/// cleanly even if it finishes mounting slightly after a hotkey event fires.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum LookupSnapshot {
    Idle,
    Loading {
        phrase: String,
        source_lang: LanguageCode,
        target_lang: LanguageCode,
    },
    Ready {
        result: Box<LookupResult>,
    },
    Error {
        phrase: Option<String>,
        error: CommandError,
    },
}

/// Shared application state managed by Tauri (`Send + Sync`).
pub struct AppState {
    pub storage: Arc<dyn Storage>,
    pub scheduler: Arc<dyn Scheduler>,
    pub capturer: Arc<dyn SelectionCapturer>,
    pub secrets: Arc<dyn SecretStore>,
    pub audio: Arc<AudioService>,
    popup_pinned: AtomicBool,
    voice_install_active: AtomicBool,
    latest_lookup: Mutex<LookupSnapshot>,
    clips_return_target: Mutex<String>,
}

/// RAII guard resetting `voice_install_active` when a voice download finishes or errors.
pub struct VoiceInstallGuard<'a>(&'a AtomicBool);

impl Drop for VoiceInstallGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl AppState {
    #[must_use]
    pub fn new(
        storage: Arc<dyn Storage>,
        scheduler: Arc<dyn Scheduler>,
        capturer: Arc<dyn SelectionCapturer>,
        secrets: Arc<dyn SecretStore>,
        audio: Arc<AudioService>,
    ) -> Self {
        Self {
            storage,
            scheduler,
            capturer,
            secrets,
            audio,
            popup_pinned: AtomicBool::new(false),
            voice_install_active: AtomicBool::new(false),
            latest_lookup: Mutex::new(LookupSnapshot::Idle),
            clips_return_target: Mutex::new("main".to_owned()),
        }
    }

    #[must_use]
    pub fn try_begin_voice_install(&self) -> Option<VoiceInstallGuard<'_>> {
        self.voice_install_active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| VoiceInstallGuard(&self.voice_install_active))
    }

    #[must_use]
    pub fn is_popup_pinned(&self) -> bool {
        self.popup_pinned.load(Ordering::Relaxed)
    }

    pub fn set_popup_pinned(&self, pinned: bool) {
        self.popup_pinned.store(pinned, Ordering::Relaxed);
    }

    #[must_use]
    pub fn get_latest_lookup(&self) -> LookupSnapshot {
        self.latest_lookup
            .lock()
            .map_or(LookupSnapshot::Idle, |guard| guard.clone())
    }

    pub fn set_latest_lookup(&self, snapshot: LookupSnapshot) {
        if let Ok(mut guard) = self.latest_lookup.lock() {
            *guard = snapshot;
        }
    }

    pub fn set_clips_return_target(&self, target: &str) {
        if let Ok(mut guard) = self.clips_return_target.lock() {
            let normalized = if target.eq_ignore_ascii_case("popup") {
                "popup"
            } else {
                "main"
            };
            normalized.clone_into(&mut guard);
        }
    }

    #[must_use]
    pub fn clips_return_target(&self) -> String {
        self.clips_return_target
            .lock()
            .map_or_else(|_| "main".to_owned(), |guard| guard.clone())
    }
}
