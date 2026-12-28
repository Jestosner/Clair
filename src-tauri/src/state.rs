use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clair_ai::{ProviderCooldowns, build_http_client};
use clair_audio::AudioService;
use clair_core::{
    AppSettings, CoreError, Explanation, FollowUpMessage, LanguageCode, Scheduler, SecretStore,
    SelectionCapturer, Storage,
};
use clair_ocr::LocalOcrService;
use clair_platform_win::CapturedMonitor;
use reqwest::Client;
use serde::Serialize;
use tauri_plugin_global_shortcut::Shortcut;

use crate::error::CommandError;
use crate::updater::UpdateStatus;

/// Which global hotkey triggered the callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    Lookup,
    Ocr,
}

#[derive(Debug, Clone, Default)]
struct RegisteredShortcuts {
    lookup: Option<Shortcut>,
    ocr: Option<Shortcut>,
}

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

/// Ephemeral follow-up chat thread attached to the currently displayed lookup in the popup.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupChatState {
    pub messages: Vec<FollowUpMessage>,
    pub saved_chat_id: Option<String>,
    pub saved_message_count: usize,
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
    pub http_client: Client,
    pub provider_cooldowns: ProviderCooldowns,
    popup_pinned: AtomicBool,
    popup_idle_gen: AtomicU64,
    popup_focus_guard_until: Mutex<Option<Instant>>,
    lookup_capture_active: AtomicBool,
    last_hotkey_at: Mutex<Option<Instant>>,
    ocr_capture_active: AtomicBool,
    last_ocr_hotkey_at: Mutex<Option<Instant>>,
    hotkeys_suspended: AtomicBool,
    registered_shortcuts: Mutex<RegisteredShortcuts>,
    cached_settings: Mutex<Option<AppSettings>>,
    voice_install_active: AtomicBool,
    ocr_install_active: AtomicBool,
    update_check_active: AtomicBool,
    latest_lookup: Mutex<LookupSnapshot>,
    popup_chat: Mutex<PopupChatState>,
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
        let http_client =
            build_http_client(Duration::from_secs(20)).unwrap_or_else(|_| Client::new());
        Self {
            storage,
            scheduler,
            capturer,
            secrets,
            audio,
            ocr,
            http_client,
            provider_cooldowns: ProviderCooldowns::new(),
            popup_pinned: AtomicBool::new(false),
            popup_idle_gen: AtomicU64::new(0),
            popup_focus_guard_until: Mutex::new(None),
            lookup_capture_active: AtomicBool::new(false),
            last_hotkey_at: Mutex::new(None),
            ocr_capture_active: AtomicBool::new(false),
            last_ocr_hotkey_at: Mutex::new(None),
            hotkeys_suspended: AtomicBool::new(false),
            registered_shortcuts: Mutex::new(RegisteredShortcuts::default()),
            cached_settings: Mutex::new(None),
            voice_install_active: AtomicBool::new(false),
            ocr_install_active: AtomicBool::new(false),
            update_check_active: AtomicBool::new(false),
            latest_lookup: Mutex::new(LookupSnapshot::Idle),
            popup_chat: Mutex::new(PopupChatState::default()),
            clips_return_target: Mutex::new("main".to_owned()),
            ocr_session: Mutex::new(None),
            update_status: Mutex::new(UpdateStatus::default()),
        }
    }

    /// Returns cached settings if available, otherwise loads from SQLite and populates the cache.
    pub fn get_settings(&self) -> Result<AppSettings, CoreError> {
        if let Ok(guard) = self.cached_settings.lock()
            && let Some(cached) = guard.as_ref()
        {
            return Ok(cached.clone());
        }
        let loaded = self.storage.load_settings()?;
        if let Ok(mut guard) = self.cached_settings.lock() {
            *guard = Some(loaded.clone());
        }
        Ok(loaded)
    }

    pub fn set_cached_settings(&self, settings: AppSettings) {
        if let Ok(mut guard) = self.cached_settings.lock() {
            *guard = Some(settings);
        }
    }

    pub fn invalidate_settings_cache(&self) {
        if let Ok(mut guard) = self.cached_settings.lock() {
            *guard = None;
        }
    }

    /// Prevents concurrent clipboard captures and debounces rapid hotkey double-taps.
    #[must_use]
    pub fn try_begin_lookup_capture(&self, debounce: Duration) -> Option<FlagGuard<'_>> {
        try_begin_debounced_flag(&self.lookup_capture_active, &self.last_hotkey_at, debounce)
    }

    /// Prevents concurrent Screen OCR captures and debounces rapid hotkey double-taps.
    #[must_use]
    pub fn try_begin_ocr_capture(&self, debounce: Duration) -> Option<FlagGuard<'_>> {
        try_begin_debounced_flag(&self.ocr_capture_active, &self.last_ocr_hotkey_at, debounce)
    }

    pub fn set_hotkeys_suspended(&self, suspended: bool) -> bool {
        self.hotkeys_suspended.swap(suspended, Ordering::AcqRel)
    }

    #[must_use]
    pub fn are_hotkeys_suspended(&self) -> bool {
        self.hotkeys_suspended.load(Ordering::Acquire)
    }

    pub fn set_registered_shortcuts(&self, lookup: Option<Shortcut>, ocr: Option<Shortcut>) {
        if let Ok(mut guard) = self.registered_shortcuts.lock() {
            *guard = RegisteredShortcuts { lookup, ocr };
        }
    }

    #[must_use]
    pub fn shortcut_action(&self, shortcut: &Shortcut) -> Option<ShortcutAction> {
        let guard = self.registered_shortcuts.lock().ok()?;
        if guard.lookup.as_ref() == Some(shortcut) {
            Some(ShortcutAction::Lookup)
        } else if guard.ocr.as_ref() == Some(shortcut) {
            Some(ShortcutAction::Ocr)
        } else {
            None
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

    /// Suppresses transient `WindowEvent::Focused(false)` auto-hide events on the Lookup Popup
    /// for `duration` while `WebView2` initializes or focus settles on Windows.
    pub fn arm_popup_focus_guard(&self, duration: Duration) {
        let deadline = Instant::now() + duration;
        if let Ok(mut guard) = self.popup_focus_guard_until.lock() {
            let next = match *guard {
                Some(existing) if existing > deadline => existing,
                _ => deadline,
            };
            *guard = Some(next);
        }
    }

    /// Returns `true` if a post-show focus-loss grace window is still active for the popup.
    #[must_use]
    pub fn is_popup_focus_guard_active(&self) -> bool {
        let Ok(mut guard) = self.popup_focus_guard_until.lock() else {
            return false;
        };
        let Some(deadline) = *guard else {
            return false;
        };
        if Instant::now() < deadline {
            true
        } else {
            *guard = None;
            false
        }
    }

    pub fn clear_popup_focus_guard(&self) {
        if let Ok(mut guard) = self.popup_focus_guard_until.lock() {
            *guard = None;
        }
    }

    #[must_use]
    pub fn get_latest_lookup(&self) -> LookupSnapshot {
        self.latest_lookup
            .lock()
            .map_or(LookupSnapshot::Idle, |guard| guard.clone())
    }

    pub fn set_latest_lookup(&self, snapshot: LookupSnapshot) {
        let should_clear_chat = !matches!(snapshot, LookupSnapshot::Ready { .. });
        if let Ok(mut guard) = self.latest_lookup.lock() {
            *guard = snapshot;
        }
        if should_clear_chat {
            self.clear_popup_chat();
        }
    }

    #[must_use]
    pub fn get_popup_chat(&self) -> PopupChatState {
        self.popup_chat
            .lock()
            .map_or_else(|_| PopupChatState::default(), |guard| guard.clone())
    }

    pub fn set_popup_chat(&self, chat: PopupChatState) {
        if let Ok(mut guard) = self.popup_chat.lock() {
            *guard = chat;
        }
    }

    pub fn clear_popup_chat(&self) {
        if let Ok(mut guard) = self.popup_chat.lock() {
            *guard = PopupChatState::default();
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

fn try_begin_debounced_flag<'a>(
    flag: &'a AtomicBool,
    last_at: &Mutex<Option<Instant>>,
    debounce: Duration,
) -> Option<FlagGuard<'a>> {
    let now = Instant::now();
    {
        let guard = last_at.lock().ok()?;
        if let Some(prev) = *guard
            && now.duration_since(prev) < debounce
        {
            return None;
        }
    }

    let acquired = flag
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok();
    if !acquired {
        return None;
    }

    if let Ok(mut guard) = last_at.lock() {
        *guard = Some(now);
    }
    Some(FlagGuard(flag))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use clair_audio::AudioService;
    use clair_core::{CapturedSelection, CoreError, FsrsScheduler, SecretStore, SelectionCapturer};
    use clair_ocr::LocalOcrService;
    use clair_storage_sqlite::SqliteStorage;

    use super::*;

    struct DummyCapturer;
    impl SelectionCapturer for DummyCapturer {
        fn capture_selection(&self, _max_chars: usize) -> Result<CapturedSelection, CoreError> {
            Err(CoreError::EmptySelection)
        }
    }

    struct EmptySecretStore;
    impl SecretStore for EmptySecretStore {
        fn get_secret(&self, _key: &str) -> Result<Option<String>, CoreError> {
            Ok(None)
        }
        fn set_secret(&self, _key: &str, _value: &str) -> Result<(), CoreError> {
            Ok(())
        }
        fn delete_secret(&self, _key: &str) -> Result<(), CoreError> {
            Ok(())
        }
    }

    fn make_test_state() -> AppState {
        let storage = Arc::new(SqliteStorage::open_in_memory().expect("in-memory sqlite"));
        let audio = Arc::new(
            AudioService::new(
                std::env::temp_dir().join("clair-state-test-audio"),
                std::env::temp_dir().join("clair-state-test-voices"),
            )
            .expect("audio service"),
        );
        let ocr = Arc::new(LocalOcrService::new(
            std::env::temp_dir().join("clair-state-test-ocr"),
        ));
        AppState::new(
            storage,
            Arc::new(FsrsScheduler::new()),
            Arc::new(DummyCapturer),
            Arc::new(EmptySecretStore),
            audio,
            ocr,
        )
    }

    #[test]
    fn popup_focus_guard_arms_preserves_longer_deadline_and_clears() {
        let state = make_test_state();
        assert!(!state.is_popup_focus_guard_active());

        state.arm_popup_focus_guard(Duration::from_millis(200));
        assert!(state.is_popup_focus_guard_active());

        // Arming a shorter duration must not shorten an already-active longer deadline.
        state.arm_popup_focus_guard(Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(15));
        assert!(state.is_popup_focus_guard_active());

        state.clear_popup_focus_guard();
        assert!(!state.is_popup_focus_guard_active());
    }

    #[test]
    fn popup_focus_guard_expires_cleanly() {
        let state = make_test_state();
        state.arm_popup_focus_guard(Duration::from_millis(15));
        assert!(state.is_popup_focus_guard_active());
        std::thread::sleep(Duration::from_millis(25));
        assert!(!state.is_popup_focus_guard_active());
    }

    #[test]
    fn hotkeys_suspended_flag_swaps_and_reads_cleanly() {
        let state = make_test_state();
        assert!(!state.are_hotkeys_suspended());
        assert!(!state.set_hotkeys_suspended(true));
        assert!(state.are_hotkeys_suspended());
        assert!(state.set_hotkeys_suspended(false));
        assert!(!state.are_hotkeys_suspended());
    }
}
