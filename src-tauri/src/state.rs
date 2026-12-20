use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use clair_audio::AudioService;
use clair_core::{Explanation, LanguageCode, Scheduler, SecretStore, SelectionCapturer, Storage};
use clair_ocr::LocalOcrService;
use clair_platform_win::CapturedMonitor;
use serde::Serialize;

use crate::error::CommandError;
use crate::updater::UpdateStatus;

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

/// Active Screen OCR snapshot held while the user drags a selection box on the overlay.
#[derive(Debug, Clone)]
pub struct OcrSession {
    pub monitor: CapturedMonitor,
    pub preview_data_url: String,
}

/// Shared application state managed by Tauri (`Send + Sync`).
pub struct AppState {
    pub storage: Arc<dyn Storage>,
    pub scheduler: Arc<dyn Scheduler>,
    pub capturer: Arc<dyn SelectionCapturer>,
    pub secrets: Arc<dyn SecretStore>,
    pub audio: Arc<AudioService>,
    pub ocr: Arc<LocalOcrService>,
    popup_pinned: AtomicBool,
    popup_idle_gen: AtomicU64,
    voice_install_active: AtomicBool,
    ocr_install_active: AtomicBool,
    update_check_active: AtomicBool,
    latest_lookup: Mutex<LookupSnapshot>,
    clips_return_target: Mutex<String>,
    ocr_session: Mutex<Option<OcrSession>>,
    update_status: Mutex<UpdateStatus>,
}

/// RAII guard resetting an [`AtomicBool`] flag when an async operation finishes or errors.
pub struct FlagGuard<'a>(&'a AtomicBool);

impl Drop for FlagGuard<'_> {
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
        ocr: Arc<LocalOcrService>,
    ) -> Self {
        Self {
            storage,
            scheduler,
            capturer,
            secrets,
            audio,
            ocr,
            popup_pinned: AtomicBool::new(false),
            popup_idle_gen: AtomicU64::new(0),
            voice_install_active: AtomicBool::new(false),
            ocr_install_active: AtomicBool::new(false),
            update_check_active: AtomicBool::new(false),
            latest_lookup: Mutex::new(LookupSnapshot::Idle),
            clips_return_target: Mutex::new("main".to_owned()),
            ocr_session: Mutex::new(None),
            update_status: Mutex::new(UpdateStatus::default()),
        }
    }

    #[must_use]
    pub fn try_begin_voice_install(&self) -> Option<FlagGuard<'_>> {
        self.voice_install_active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| FlagGuard(&self.voice_install_active))
    }

    #[must_use]
    pub fn try_begin_ocr_install(&self) -> Option<FlagGuard<'_>> {
        self.ocr_install_active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| FlagGuard(&self.ocr_install_active))
    }

    #[must_use]
    pub fn try_begin_update_check(&self) -> Option<FlagGuard<'_>> {
        self.update_check_active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| FlagGuard(&self.update_check_active))
    }

    pub fn set_ocr_session(&self, session: Option<OcrSession>) {
        if let Ok(mut guard) = self.ocr_session.lock() {
            *guard = session;
        }
    }

    #[must_use]
    pub fn take_ocr_session(&self) -> Option<OcrSession> {
        self.ocr_session
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    #[must_use]
    pub fn ocr_preview_info(&self) -> Option<(String, u32, u32)> {
        self.ocr_session.lock().ok().and_then(|guard| {
            guard.as_ref().map(|s| {
                (
                    s.preview_data_url.clone(),
                    s.monitor.width,
                    s.monitor.height,
                )
            })
        })
    }

    #[must_use]
    pub fn get_update_status(&self) -> UpdateStatus {
        self.update_status
            .lock()
            .map_or_else(|_| UpdateStatus::default(), |guard| guard.clone())
    }

    pub fn set_update_status(&self, status: UpdateStatus) {
        if let Ok(mut guard) = self.update_status.lock() {
            *guard = status;
        }
    }

    #[must_use]
    pub fn is_popup_pinned(&self) -> bool {
        self.popup_pinned.load(Ordering::Relaxed)
    }

    pub fn set_popup_pinned(&self, pinned: bool) {
        self.popup_pinned.store(pinned, Ordering::Relaxed);
    }

    /// Advances and returns the popup idle-eviction generation counter, invalidating any
    /// previously scheduled idle-destroy timer.
    pub fn bump_popup_idle_gen(&self) -> u64 {
        self.popup_idle_gen.fetch_add(1, Ordering::AcqRel) + 1
    }

    #[must_use]
    pub fn current_popup_idle_gen(&self) -> u64 {
        self.popup_idle_gen.load(Ordering::Acquire)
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
