#![allow(clippy::needless_pass_by_value)]

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::Utc;
use clair_ai::{DEFAULT_GROQ_BASE_URL, list_groq_chat_models_with_client};
use clair_audio::{AudioCacheStats, AudioClip, PiperStatus};
use clair_core::{
    AppSettings, CardId, ChatRole, CoreError, Flashcard, FollowUpMessage, FollowUpRequest,
    ImportSummary, LanguageCode, LookupHistoryEntry, NewFlashcard, RatingPreview, ReviewRating,
    SavedFollowUpChat, StudyStats, UpdateFlashcard, normalize_groq_model, normalize_phrase,
};
use clair_ocr::{OcrScript, OcrStatus};
use clair_platform_win::{
    GEMINI_API_KEY_SECRET, GROQ_API_KEY_SECRET, capture_active_monitor, crop_monitor_region,
    encode_rgba_to_jpeg,
};
use clair_storage_sqlite::export::{export_anki_csv, export_json, parse_import_json};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, State, Url,
    WebviewUrl, WebviewWindowBuilder,
};
use tauri_plugin_autostart::ManagerExt as _;
use tracing::info;

use crate::error::CommandError;
use crate::hotkey::{self, register_hotkeys};
use crate::service::{LookupOptions, perform_follow_up, perform_lookup};
use crate::state::{AppState, LookupResult, LookupSnapshot, OcrSession, PopupChatState};
use crate::tray::refresh_tray_due_count;
use crate::updater::{self, UpdateStatus};
use crate::windows;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainCommandInput {
    pub phrase: String,
    pub context: Option<String>,
    #[serde(default)]
    pub force_refresh: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUpCommandInput {
    pub question: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowUpReply {
    pub reply: String,
    pub provider_used: String,
    pub chat: PopupChatState,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyStatus {
    pub configured: bool,
    pub masked_preview: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatus {
    pub cache: AudioCacheStats,
    pub piper: PiperStatus,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearOcrResult {
    pub status: OcrStatus,
    pub runtime_locked_until_restart: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    pub running: bool,
    pub pid: u32,
    pub autostart_enabled: bool,
    pub start_minimized: bool,
    pub hotkey: String,
    pub ocr_hotkey: String,
}

#[tauri::command]
pub fn get_latest_lookup(state: State<'_, AppState>) -> LookupSnapshot {
    state.get_latest_lookup()
}

#[tauri::command]
pub fn get_popup_chat(state: State<'_, AppState>) -> PopupChatState {
    state.get_popup_chat()
}

#[tauri::command]
pub async fn explain_text(
    state: State<'_, AppState>,
    input: ExplainCommandInput,
) -> Result<LookupResult, CommandError> {
    let result = perform_lookup(
        &state,
        LookupOptions {
            raw_phrase: input.phrase,
            context: input.context,
            force_refresh: input.force_refresh,
        },
    )
    .await
    .map_err(CommandError::from)?;

    state.clear_popup_chat();
    state.set_latest_lookup(LookupSnapshot::Ready {
        result: Box::new(result.clone()),
    });
    Ok(result)
}

#[tauri::command]
pub async fn ask_follow_up(
    state: State<'_, AppState>,
    input: FollowUpCommandInput,
) -> Result<FollowUpReply, CommandError> {
    let LookupSnapshot::Ready { result: active } = state.get_latest_lookup() else {
        return Err(CommandError::internal(
            "No active lookup to ask a follow-up question about.",
        ));
    };

    let question = input.question.trim().to_owned();
    let existing_chat = state.get_popup_chat();

    let request = FollowUpRequest {
        phrase: active.phrase.clone(),
        source_lang: active.source_lang.clone(),
        target_lang: active.target_lang.clone(),
        context: active.context.clone(),
        original_explanation: active.explanation.clone(),
        history: existing_chat.messages.clone(),
        question: question.clone(),
    };

    let (reply, provider_used) = perform_follow_up(&state, request)
        .await
        .map_err(CommandError::from)?;

    // Guard against a slow follow-up finishing after the user switched to a new lookup.
    let active_norm = normalize_phrase(&active.phrase);
    let still_same_lookup = matches!(
        state.get_latest_lookup(),
        LookupSnapshot::Ready { result } if result.normalized_phrase == active_norm
    );

    let mut updated_chat = if still_same_lookup {
        state.get_popup_chat()
    } else {
        PopupChatState::default()
    };
    updated_chat.messages.push(FollowUpMessage {
        role: ChatRole::User,
        content: question,
    });
    updated_chat.messages.push(FollowUpMessage {
        role: ChatRole::Assistant,
        content: reply.clone(),
    });

    if still_same_lookup {
        state.set_popup_chat(updated_chat.clone());
    }

    Ok(FollowUpReply {
        reply,
        provider_used,
        chat: updated_chat,
    })
}

#[tauri::command]
pub fn trigger_hotkey_lookup_now(app: AppHandle) {
    hotkey::trigger_selection_lookup(app);
}

#[tauri::command]
pub fn set_hotkeys_suspended(app: AppHandle, suspended: bool) {
    if suspended {
        hotkey::suspend_global_hotkeys(&app);
    } else {
        hotkey::resume_global_hotkeys(&app);
    }
}

#[tauri::command]
pub fn set_popup_pinned(state: State<'_, AppState>, pinned: bool) {
    state.set_popup_pinned(pinned);
}

#[tauri::command]
pub fn hide_popup(app: AppHandle) {
    windows::hide_popup_and_schedule_eviction(&app);
}

#[tauri::command]
pub fn hide_companion_window(app: AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.close();
    }
}

#[tauri::command]
pub fn minimize_companion_window(app: AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.minimize();
    }
}

#[tauri::command]
pub fn toggle_maximize_companion_window(app: AppHandle) -> bool {
    let Some(main) = app.get_webview_window("main") else {
        return false;
    };
    let currently_max = main.is_maximized().unwrap_or(false);
    if currently_max {
        let _ = main.unmaximize();
        false
    } else {
        let _ = main.maximize();
        true
    }
}

#[tauri::command]
pub fn is_companion_maximized(app: AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_maximized().ok())
        .unwrap_or(false)
}

pub const EVENT_NAVIGATE_TAB: &str = "clair://navigate-tab";
pub const EVENT_CARDS_CHANGED: &str = "clair://cards-changed";
pub const EVENT_CHATS_CHANGED: &str = "clair://chats-changed";
pub const EVENT_THEME_CHANGED: &str = "clair://theme-changed";
pub const EVENT_VOICE_INSTALL_PROGRESS: &str = "clair://voice-install-progress";
pub const EVENT_OCR_INSTALL_PROGRESS: &str = "clair://ocr-install-progress";
pub const EVENT_OCR_SESSION_READY: &str = "clair://ocr-session-ready";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrPreviewPayload {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

#[allow(clippy::unused_async)]
#[tauri::command]
pub async fn open_companion_window(app: AppHandle) {
    windows::ensure_companion_window(&app, None);
}

#[allow(clippy::unused_async)]
#[tauri::command]
pub async fn open_companion_tab(app: AppHandle, tab: String) {
    windows::ensure_companion_window(&app, Some(&tab));
}

#[allow(clippy::unused_async)]
#[tauri::command]
pub async fn open_popup_window(app: AppHandle) {
    let state = app.state::<AppState>();
    if matches!(state.get_latest_lookup(), LookupSnapshot::Error { .. }) {
        hotkey::publish_lookup(&app, &LookupSnapshot::Idle);
    }
    windows::ensure_popup_window(&app, None);
}

#[tauri::command]
pub fn resize_popup(app: AppHandle, height: f64) {
    let Some(popup) = app.get_webview_window("popup") else {
        return;
    };
    let clamped_height = height.clamp(440.0, 760.0);
    let scale = popup.scale_factor().unwrap_or(1.0);
    let current_width = popup
        .inner_size()
        .map_or(432.0, |sz| f64::from(sz.width) / scale)
        .clamp(380.0, 580.0);

    let _ = popup.set_size(LogicalSize::new(current_width, clamped_height));

    // Keep popup inside current monitor vertical bounds after expanding.
    if let (Ok(pos), Ok(size), Ok(Some(monitor))) = (
        popup.outer_position(),
        popup.outer_size(),
        popup.current_monitor(),
    ) {
        let m_pos = monitor.position();
        let m_size = monitor.size();
        let max_y = m_pos.y + i32::try_from(m_size.height).unwrap_or(1080)
            - i32::try_from(size.height).unwrap_or(670)
            - 12;
        let min_y = m_pos.y + 12;
        let clamped_y = pos.y.clamp(min_y, max_y.max(min_y));
        if clamped_y != pos.y {
            let _ = popup.set_position(PhysicalPosition::new(pos.x, clamped_y));
        }
    }
}

#[tauri::command]
pub fn broadcast_theme(app: AppHandle, theme: String) {
    let normalized = if theme.eq_ignore_ascii_case("dark") {
        "dark"
    } else {
        "light"
    };
    let _ = app.emit(EVENT_THEME_CHANGED, normalized);
}

#[tauri::command]
pub fn get_service_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ServiceStatus, CommandError> {
    let settings = state.get_settings().map_err(CommandError::from)?;
    let autostart_enabled = app
        .autolaunch()
        .is_enabled()
        .unwrap_or(settings.launch_at_startup);
    Ok(ServiceStatus {
        running: true,
        pid: std::process::id(),
        autostart_enabled,
        start_minimized: settings.start_minimized,
        hotkey: settings.hotkey,
        ocr_hotkey: settings.ocr_hotkey,
    })
}

const CLIPS_BACK_NAV_HOST: &str = "clair-return.local";

const CLIPS_TOOLBAR_INIT_SCRIPT: &str = r#"
(() => {
  if (window.top !== window.self || window.location.href === 'about:blank') return;
  const mount = () => {
    if (document.getElementById('clair-clips-bar-host')) return;
    if (!document.body) return;
    const host = document.createElement('div');
    host.id = 'clair-clips-bar-host';
    host.style.cssText = 'position:fixed;top:0;left:0;right:0;height:42px;z-index:2147483647;';
    const shadow = host.attachShadow({ mode: 'open' });
    shadow.innerHTML = `
      <style>
        .bar {
          box-sizing: border-box;
          display: flex;
          align-items: center;
          justify-content: space-between;
          height: 42px;
          padding: 0 14px;
          background: #151821;
          border-bottom: 1px solid #353947;
          font-family: Inter, "Segoe UI", system-ui, sans-serif;
          color: #f4f2ec;
          user-select: none;
        }
        .left { display: flex; align-items: center; gap: 10px; }
        .btn {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          border: 0;
          border-radius: 8px;
          padding: 6px 12px;
          font-size: 12px;
          font-weight: 600;
          cursor: pointer;
          transition: background 120ms ease;
        }
        .back-clair {
          background: #6d54f0;
          color: #ffffff;
        }
        .back-clair:hover { background: #7c66fa; }
        .nav-btn {
          background: #252936;
          color: #f4f2ec;
          padding: 6px 10px;
        }
        .nav-btn:hover { background: #353947; }
        .title {
          font-size: 12px;
          font-weight: 600;
          color: #9a9589;
          letter-spacing: 0.2px;
        }
        .hint {
          font-size: 11px;
          color: #9a9589;
        }
      </style>
      <div class="bar">
        <div class="left">
          <button class="btn back-clair" id="clair-back" type="button">← Back to Clair</button>
          <button class="btn nav-btn" id="page-back" type="button" title="Previous page">◀</button>
          <span class="title">Clair · Real Clips (YouGlish)</span>
        </div>
        <span class="hint">Esc to return</span>
      </div>
    `;
    shadow.getElementById('clair-back')?.addEventListener('click', () => {
      window.location.href = 'https://clair-return.local/back';
    });
    shadow.getElementById('page-back')?.addEventListener('click', () => {
      window.history.back();
    });
    document.documentElement.style.paddingTop = '42px';
    document.body.prepend(host);
  };

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      window.location.href = 'https://clair-return.local/back';
    }
  });

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', mount);
  } else {
    mount();
  }
  const obs = new MutationObserver(mount);
  obs.observe(document.documentElement, { childList: true, subtree: false });
})();
"#;

/// Destroys the `clips` window to immediately free its `WebView2` renderer and stop playback,
/// then returns focus to whichever Clair window (`popup` or `main`) opened it.
pub fn close_clips_and_return(app: &AppHandle) {
    if let Some(clips) = app.get_webview_window("clips") {
        let _ = clips.destroy();
    }
    windows::return_after_clips_closed(app);
}

/// Opens (or reuses) a dedicated first-party `WebView2` window directly on `YouGlish` with an
/// injected Clair `← Back to Clair` toolbar so users can return effortlessly without closing Clair.
///
/// MUST be `async fn` on Windows: Tauri executes sync commands on the main UI thread, where
/// `WebviewWindowBuilder::build()` deadlocks `WebView2` initialization (freezing the window).
#[allow(clippy::unused_async)]
#[tauri::command]
pub async fn open_real_clips(
    app: AppHandle,
    state: State<'_, AppState>,
    phrase: String,
    source_lang: String,
    return_to: Option<String>,
) -> Result<(), CommandError> {
    state.set_clips_return_target(return_to.as_deref().unwrap_or("main"));

    let url_str = build_youglish_url(&phrase, &source_lang);
    let url = Url::parse(&url_str)
        .map_err(|err| CommandError::internal(format!("invalid YouGlish URL: {err}")))?;

    let title = format!("Clair: Real Clips ({})", phrase.trim());

    if let Some(existing) = app.get_webview_window("clips") {
        let _ = existing.set_title(&title);
        existing.navigate(url).map_err(|err| {
            CommandError::internal(format!("failed to navigate clips window: {err}"))
        })?;
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let nav_app = app.clone();
    WebviewWindowBuilder::new(&app, "clips", WebviewUrl::External(url))
        .title(&title)
        .inner_size(920.0, 700.0)
        .min_inner_size(520.0, 460.0)
        .center()
        .initialization_script(CLIPS_TOOLBAR_INIT_SCRIPT)
        .on_navigation(move |target_url| {
            if target_url.host_str() == Some(CLIPS_BACK_NAV_HOST) {
                let handle = nav_app.clone();
                tauri::async_runtime::spawn(async move {
                    close_clips_and_return(&handle);
                });
                return false;
            }
            true
        })
        .build()
        .map_err(|err| {
            CommandError::internal(format!("failed to open Real Clips window: {err}"))
        })?;

    Ok(())
}

#[tauri::command]
pub fn save_flashcard(
    app: AppHandle,
    state: State<'_, AppState>,
    draft: NewFlashcard,
) -> Result<Flashcard, CommandError> {
    let card = Flashcard::from_draft(draft, Utc::now()).map_err(CommandError::from)?;
    state
        .storage
        .insert_card(&card)
        .map_err(CommandError::from)?;
    refresh_tray_due_count(&app);
    let _ = app.emit(EVENT_CARDS_CHANGED, ());
    Ok(card)
}

#[tauri::command]
pub fn update_flashcard(
    app: AppHandle,
    state: State<'_, AppState>,
    update: UpdateFlashcard,
) -> Result<Flashcard, CommandError> {
    let updated = state
        .storage
        .update_card(&update, Utc::now())
        .map_err(CommandError::from)?;
    let _ = app.emit(EVENT_CARDS_CHANGED, ());
    Ok(updated)
}

#[tauri::command]
pub fn delete_flashcard(
    app: AppHandle,
    state: State<'_, AppState>,
    card_id: String,
) -> Result<(), CommandError> {
    let id = CardId::parse(&card_id).map_err(CommandError::from)?;
    state.storage.delete_card(id).map_err(CommandError::from)?;
    refresh_tray_due_count(&app);
    let _ = app.emit(EVENT_CARDS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn list_flashcards(
    state: State<'_, AppState>,
    source_lang: Option<String>,
    search: Option<String>,
    tag: Option<String>,
) -> Result<Vec<Flashcard>, CommandError> {
    let lang = source_lang
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(LanguageCode::new)
        .transpose()
        .map_err(CommandError::from)?;

    state
        .storage
        .list_cards(lang.as_ref(), search.as_deref(), tag.as_deref())
        .map_err(CommandError::from)
}

#[tauri::command]
pub fn list_due_flashcards(
    state: State<'_, AppState>,
    source_lang: Option<String>,
    limit: Option<usize>,
    tag: Option<String>,
) -> Result<Vec<Flashcard>, CommandError> {
    let lang = source_lang
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(LanguageCode::new)
        .transpose()
        .map_err(CommandError::from)?;

    state
        .storage
        .list_due_cards(
            Utc::now(),
            lang.as_ref(),
            tag.as_deref(),
            limit.unwrap_or(50),
        )
        .map_err(CommandError::from)
}

#[tauri::command]
pub fn list_flashcard_tags(state: State<'_, AppState>) -> Result<Vec<String>, CommandError> {
    state.storage.list_tags().map_err(CommandError::from)
}

#[tauri::command]
pub fn preview_card_ratings(
    state: State<'_, AppState>,
    card_id: String,
) -> Result<RatingPreview, CommandError> {
    let id = CardId::parse(&card_id).map_err(CommandError::from)?;
    let card = state
        .storage
        .get_card(id)
        .map_err(CommandError::from)?
        .ok_or_else(|| CommandError::from(clair_core::CoreError::NotFound(card_id)))?;

    Ok(state.scheduler.preview(&card.srs, Utc::now()))
}

#[tauri::command]
pub fn submit_review(
    app: AppHandle,
    state: State<'_, AppState>,
    card_id: String,
    rating: ReviewRating,
) -> Result<Flashcard, CommandError> {
    let id = CardId::parse(&card_id).map_err(CommandError::from)?;
    let now = Utc::now();
    let card = state
        .storage
        .get_card(id)
        .map_err(CommandError::from)?
        .ok_or_else(|| CommandError::from(clair_core::CoreError::NotFound(card_id.clone())))?;

    let outcome = state.scheduler.schedule(id, &card.srs, rating, now);
    state
        .storage
        .record_review(id, &outcome.next_srs, &outcome.review_record, now)
        .map_err(CommandError::from)?;

    refresh_tray_due_count(&app);
    let _ = app.emit(EVENT_CARDS_CHANGED, ());

    state
        .storage
        .get_card(id)
        .map_err(CommandError::from)?
        .ok_or_else(|| CommandError::from(clair_core::CoreError::NotFound(card_id)))
}

#[tauri::command]
pub fn get_study_stats(state: State<'_, AppState>) -> Result<StudyStats, CommandError> {
    state
        .storage
        .study_stats(Utc::now())
        .map_err(CommandError::from)
}

#[tauri::command]
pub fn list_lookup_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<LookupHistoryEntry>, CommandError> {
    state
        .storage
        .list_history(limit.unwrap_or(100))
        .map_err(CommandError::from)
}

#[tauri::command]
pub fn clear_lookup_history(state: State<'_, AppState>) -> Result<(), CommandError> {
    state.storage.clear_history().map_err(CommandError::from)
}

#[tauri::command]
pub fn save_followup_chat(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SavedFollowUpChat, CommandError> {
    let LookupSnapshot::Ready { result: active } = state.get_latest_lookup() else {
        return Err(CommandError::internal(
            "No active lookup available to save this chat.",
        ));
    };

    let mut chat_state = state.get_popup_chat();
    if chat_state.messages.is_empty() {
        return Err(CommandError::internal(
            "Ask at least one follow-up question before saving the chat.",
        ));
    }

    let now = Utc::now();
    let chat_id = chat_state
        .saved_chat_id
        .clone()
        .unwrap_or_else(SavedFollowUpChat::new_id);

    let saved = state
        .storage
        .save_followup_chat(&SavedFollowUpChat {
            id: chat_id,
            source_lang: active.source_lang,
            target_lang: active.target_lang,
            phrase: active.phrase,
            normalized_phrase: active.normalized_phrase,
            context: active.context,
            explanation: active.explanation,
            messages: chat_state.messages.clone(),
            created_at: now,
            updated_at: now,
        })
        .map_err(CommandError::from)?;

    chat_state.saved_chat_id = Some(saved.id.clone());
    chat_state.saved_message_count = saved.messages.len();
    state.set_popup_chat(chat_state);

    let _ = app.emit(EVENT_CHATS_CHANGED, ());
    Ok(saved)
}

#[tauri::command]
pub fn list_followup_chats(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<SavedFollowUpChat>, CommandError> {
    state
        .storage
        .list_followup_chats(limit.unwrap_or(100))
        .map_err(CommandError::from)
}

#[tauri::command]
pub fn delete_followup_chat(
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: String,
) -> Result<(), CommandError> {
    state
        .storage
        .delete_followup_chat(&chat_id)
        .map_err(CommandError::from)?;

    let mut chat_state = state.get_popup_chat();
    if chat_state.saved_chat_id.as_deref() == Some(chat_id.as_str()) {
        chat_state.saved_chat_id = None;
        chat_state.saved_message_count = 0;
        state.set_popup_chat(chat_state);
    }

    let _ = app.emit(EVENT_CHATS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn clear_followup_chats(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    state
        .storage
        .clear_followup_chats()
        .map_err(CommandError::from)?;

    let mut chat_state = state.get_popup_chat();
    chat_state.saved_chat_id = None;
    chat_state.saved_message_count = 0;
    state.set_popup_chat(chat_state);

    let _ = app.emit(EVENT_CHATS_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, CommandError> {
    state.get_settings().map_err(CommandError::from)
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, CommandError> {
    let trimmed_hotkey = settings.hotkey.trim().to_owned();
    let trimmed_ocr_hotkey = settings.ocr_hotkey.trim().to_owned();
    settings.hotkey = trimmed_hotkey;
    settings.ocr_hotkey = trimmed_ocr_hotkey;
    settings.groq_model = normalize_groq_model(&settings.groq_model);
    settings.max_selection_chars = settings.max_selection_chars.clamp(100, 10_000);
    settings.daily_reminder_hour = settings.daily_reminder_hour.min(23);

    let previous = state.get_settings().map_err(CommandError::from)?;
    let hotkeys_changed =
        settings.hotkey != previous.hotkey || settings.ocr_hotkey != previous.ocr_hotkey;
    let was_suspended = state.set_hotkeys_suspended(false);

    if hotkeys_changed || was_suspended {
        register_hotkeys(
            &app,
            &settings.hotkey,
            &settings.ocr_hotkey,
            Some(&previous.hotkey),
            Some(&previous.ocr_hotkey),
        )
        .map_err(CommandError::from)?;
    }

    if settings.launch_at_startup != previous.launch_at_startup {
        let autolaunch = app.autolaunch();
        let res = if settings.launch_at_startup {
            autolaunch.enable()
        } else {
            autolaunch.disable()
        };
        if let Err(err) = res {
            if hotkeys_changed {
                let _ = register_hotkeys(&app, &previous.hotkey, &previous.ocr_hotkey, None, None);
            }
            return Err(CommandError::internal(format!(
                "failed to update Windows startup entry: {err}"
            )));
        }
    }

    state
        .storage
        .save_settings(&settings)
        .map_err(CommandError::from)?;
    state.set_cached_settings(settings.clone());
    if hotkeys_changed {
        refresh_tray_due_count(&app);
    }
    Ok(settings)
}

#[tauri::command]
pub fn get_gemini_api_key_status(state: State<'_, AppState>) -> Result<ApiKeyStatus, CommandError> {
    let secret = state
        .secrets
        .get_secret(GEMINI_API_KEY_SECRET)
        .map_err(CommandError::from)?;

    let masked = secret.as_deref().map(mask_api_key);
    Ok(ApiKeyStatus {
        configured: masked.is_some(),
        masked_preview: masked,
    })
}

#[tauri::command]
pub fn set_gemini_api_key(
    state: State<'_, AppState>,
    api_key: String,
) -> Result<ApiKeyStatus, CommandError> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err(CommandError::from(clair_core::CoreError::AiAuthMissing));
    }

    state
        .secrets
        .set_secret(GEMINI_API_KEY_SECRET, trimmed)
        .map_err(CommandError::from)?;

    Ok(ApiKeyStatus {
        configured: true,
        masked_preview: Some(mask_api_key(trimmed)),
    })
}

#[tauri::command]
pub fn delete_gemini_api_key(state: State<'_, AppState>) -> Result<ApiKeyStatus, CommandError> {
    state
        .secrets
        .delete_secret(GEMINI_API_KEY_SECRET)
        .map_err(CommandError::from)?;

    Ok(ApiKeyStatus {
        configured: false,
        masked_preview: None,
    })
}

#[tauri::command]
pub fn get_groq_api_key_status(state: State<'_, AppState>) -> Result<ApiKeyStatus, CommandError> {
    let secret = state
        .secrets
        .get_secret(GROQ_API_KEY_SECRET)
        .map_err(CommandError::from)?;

    let masked = secret.as_deref().map(mask_api_key);
    Ok(ApiKeyStatus {
        configured: masked.is_some(),
        masked_preview: masked,
    })
}

#[tauri::command]
pub fn set_groq_api_key(
    state: State<'_, AppState>,
    api_key: String,
) -> Result<ApiKeyStatus, CommandError> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err(CommandError::from(clair_core::CoreError::AiAuthMissing));
    }

    state
        .secrets
        .set_secret(GROQ_API_KEY_SECRET, trimmed)
        .map_err(CommandError::from)?;

    Ok(ApiKeyStatus {
        configured: true,
        masked_preview: Some(mask_api_key(trimmed)),
    })
}

#[tauri::command]
pub fn delete_groq_api_key(state: State<'_, AppState>) -> Result<ApiKeyStatus, CommandError> {
    state
        .secrets
        .delete_secret(GROQ_API_KEY_SECRET)
        .map_err(CommandError::from)?;

    Ok(ApiKeyStatus {
        configured: false,
        masked_preview: None,
    })
}

/// Lists active Groq chat models available for the user's stored Groq API key.
#[tauri::command]
pub async fn list_groq_models(state: State<'_, AppState>) -> Result<Vec<String>, CommandError> {
    let key = state
        .secrets
        .get_secret(GROQ_API_KEY_SECRET)
        .map_err(CommandError::from)?
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
        .ok_or_else(|| CommandError::from(clair_core::CoreError::AiAuthMissing))?;

    list_groq_chat_models_with_client(&state.http_client, &key, DEFAULT_GROQ_BASE_URL)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
pub fn export_cards_json(state: State<'_, AppState>) -> Result<String, CommandError> {
    export_json(state.storage.as_ref(), Utc::now()).map_err(CommandError::from)
}

#[tauri::command]
pub fn import_cards_json(
    app: AppHandle,
    state: State<'_, AppState>,
    json: String,
    overwrite_existing: Option<bool>,
) -> Result<ImportSummary, CommandError> {
    let bundle = parse_import_json(&json).map_err(CommandError::from)?;
    let summary = state
        .storage
        .import_cards(&bundle.cards, overwrite_existing.unwrap_or(false))
        .map_err(CommandError::from)?;

    refresh_tray_due_count(&app);
    let _ = app.emit(EVENT_CARDS_CHANGED, ());
    info!(
        imported = summary.imported,
        updated = summary.updated,
        skipped = summary.skipped,
        total = summary.total_in_file,
        "restored flashcards from JSON backup"
    );
    Ok(summary)
}

#[tauri::command]
pub fn export_cards_anki_csv(state: State<'_, AppState>) -> Result<String, CommandError> {
    export_anki_csv(state.storage.as_ref()).map_err(CommandError::from)
}

#[tauri::command]
pub fn reset_local_data(
    app: AppHandle,
    state: State<'_, AppState>,
    include_api_keys: Option<bool>,
) -> Result<(), CommandError> {
    state.storage.reset_all_data().map_err(CommandError::from)?;
    let _ = state.audio.clear_cache();
    state.invalidate_settings_cache();

    if include_api_keys.unwrap_or(false) {
        let _ = state.secrets.delete_secret(GEMINI_API_KEY_SECRET);
        let _ = state.secrets.delete_secret(GROQ_API_KEY_SECRET);
    }

    hotkey::publish_lookup(&app, &LookupSnapshot::Idle);
    state.clear_popup_chat();
    refresh_tray_due_count(&app);
    let _ = app.emit(EVENT_CARDS_CHANGED, ());
    let _ = app.emit(EVENT_CHATS_CHANGED, ());
    info!(
        cleared_api_keys = include_api_keys.unwrap_or(false),
        "reset local Clair user data"
    );
    Ok(())
}

#[tauri::command]
pub async fn resolve_pronunciation(
    state: State<'_, AppState>,
    phrase: String,
    source_lang: String,
) -> Result<Option<AudioClip>, CommandError> {
    let lang = LanguageCode::new(&source_lang).map_err(CommandError::from)?;
    let clip = state
        .audio
        .resolve_pronunciation(&phrase, &lang)
        .await
        .map_err(CommandError::from)?;

    if let Some(ref resolved) = clip {
        info!(
            source = ?resolved.source,
            from_cache = resolved.from_cache,
            lang = %lang,
            "resolved pronunciation audio"
        );
    }

    Ok(clip)
}

#[tauri::command]
pub fn get_audio_status(
    state: State<'_, AppState>,
    source_lang: Option<String>,
) -> Result<AudioStatus, CommandError> {
    let lang = match source_lang.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(raw) => LanguageCode::new(raw).map_err(CommandError::from)?,
        None => LanguageCode::auto(),
    };
    Ok(AudioStatus {
        cache: state.audio.cache_stats().map_err(CommandError::from)?,
        piper: state.audio.piper_status(&lang),
    })
}

#[tauri::command]
pub fn clear_audio_cache(state: State<'_, AppState>) -> Result<AudioCacheStats, CommandError> {
    state.audio.clear_cache().map_err(CommandError::from)?;
    state.audio.cache_stats().map_err(CommandError::from)
}

/// Downloads and installs the offline Piper neural TTS engine (if missing) + the selected
/// language's voice model directly inside `%APPDATA%\Clair\voices\`, emitting live progress
/// events over `clair://voice-install-progress`.
#[tauri::command]
pub async fn install_voice_model(
    app: AppHandle,
    state: State<'_, AppState>,
    lang: String,
) -> Result<AudioStatus, CommandError> {
    let Some(_guard) = state.try_begin_voice_install() else {
        return Err(CommandError::internal(
            "A voice download is already in progress. Please wait for it to finish.",
        ));
    };

    let progress_app = app.clone();
    let model_id = state
        .audio
        .install_voice(&lang, move |progress| {
            let _ = progress_app.emit(EVENT_VOICE_INSTALL_PROGRESS, &progress);
        })
        .await
        .map_err(CommandError::from)?;

    info!(lang = %lang, model_id = %model_id, "installed offline Piper neural voice");

    Ok(AudioStatus {
        cache: state.audio.cache_stats().map_err(CommandError::from)?,
        piper: state.audio.piper_status(&LanguageCode::auto()),
    })
}

/// Removes an installed offline Piper neural voice model while keeping the engine for others.
#[tauri::command]
pub fn remove_voice_model(
    state: State<'_, AppState>,
    lang: String,
) -> Result<AudioStatus, CommandError> {
    state
        .audio
        .remove_voice(&lang)
        .map_err(CommandError::from)?;

    info!(lang = %lang, "removed offline Piper neural voice");

    Ok(AudioStatus {
        cache: state.audio.cache_stats().map_err(CommandError::from)?,
        piper: state.audio.piper_status(&LanguageCode::auto()),
    })
}

/// Returns live local OCR runtime, detector, disk usage, and per-script installation status.
#[tauri::command]
pub fn get_ocr_status(state: State<'_, AppState>) -> OcrStatus {
    state.ocr.status()
}

/// Downloads and installs the shared local OCR engine (if missing) plus the requested script pack
/// into `%APPDATA%\Clair\ocr\`, emitting live progress over `clair://ocr-install-progress`.
#[tauri::command]
pub async fn install_ocr_language(
    app: AppHandle,
    state: State<'_, AppState>,
    lang: String,
) -> Result<OcrStatus, CommandError> {
    let Some(_guard) = state.try_begin_ocr_install() else {
        return Err(CommandError::internal(
            "An OCR download is already in progress. Please wait for it to finish.",
        ));
    };

    let script = OcrScript::parse(&lang).ok_or_else(|| {
        CommandError::internal(format!(
            "Unsupported OCR language pack '{lang}'; choose latin, arabic, cjk, cyrillic, or korean."
        ))
    })?;

    let progress_app = app.clone();
    let status = state
        .ocr
        .install_language(script, move |progress| {
            let _ = progress_app.emit(EVENT_OCR_INSTALL_PROGRESS, &progress);
        })
        .await
        .map_err(CommandError::from)?;

    info!(script = script.label(), "installed local OCR language pack");
    Ok(status)
}

/// Unloads and deletes an individual local OCR language pack to reclaim disk space.
#[tauri::command]
pub async fn remove_ocr_language(
    state: State<'_, AppState>,
    lang: String,
) -> Result<OcrStatus, CommandError> {
    let Some(_guard) = state.try_begin_ocr_install() else {
        return Err(CommandError::internal(
            "An OCR download is currently in progress. Please wait for it to finish.",
        ));
    };

    let script = OcrScript::parse(&lang).ok_or_else(|| {
        CommandError::internal(format!("Unsupported OCR language pack '{lang}'."))
    })?;

    let status = state
        .ocr
        .remove_language(script)
        .await
        .map_err(CommandError::from)?;

    info!(script = script.label(), "removed local OCR language pack");
    Ok(status)
}

/// Unloads and deletes all local OCR language packs, detector, and (when unlocked) the ONNX runtime.
#[tauri::command]
pub async fn clear_ocr_models(state: State<'_, AppState>) -> Result<ClearOcrResult, CommandError> {
    let Some(_guard) = state.try_begin_ocr_install() else {
        return Err(CommandError::internal(
            "An OCR download is currently in progress. Please wait for it to finish.",
        ));
    };

    let (status, runtime_locked_until_restart) = state
        .ocr
        .remove_all_models()
        .await
        .map_err(CommandError::from)?;

    info!(
        runtime_locked_until_restart,
        "cleared local OCR models and runtime"
    );
    Ok(ClearOcrResult {
        status,
        runtime_locked_until_restart,
    })
}

const OCR_HOTKEY_DEBOUNCE: Duration = Duration::from_millis(350);

/// Captures the active monitor and opens a fullscreen borderless Screen OCR selection overlay.
///
/// MUST be `async fn` on Windows because `WebviewWindowBuilder::build()` deadlocks on the main thread.
pub async fn launch_screen_ocr(app: AppHandle) -> Result<(), CommandError> {
    let state = app.state::<AppState>();
    let Some(_ocr_guard) = state.try_begin_ocr_capture(OCR_HOTKEY_DEBOUNCE) else {
        return Ok(());
    };

    let mut hid_popup = false;
    if let Some(popup) = app.get_webview_window("popup")
        && popup.is_visible().unwrap_or(false)
    {
        state.clear_popup_focus_guard();
        let _ = popup.hide();
        hid_popup = true;
    }

    // Allow Windows DWM to finish hiding the popup before snapping the screen buffer.
    if hid_popup {
        tokio::time::sleep(Duration::from_millis(140)).await;
    }

    let session = tauri::async_runtime::spawn_blocking(|| -> Result<OcrSession, CoreError> {
        let monitor = capture_active_monitor()?;
        let jpeg = encode_rgba_to_jpeg(&monitor.rgba, monitor.width, monitor.height, 88)?;
        let preview_data_url = format!("data:image/jpeg;base64,{}", BASE64.encode(jpeg));
        Ok(OcrSession {
            monitor,
            preview_data_url,
        })
    })
    .await
    .map_err(|err| CommandError::internal(format!("screen capture task failed: {err}")))?
    .map_err(CommandError::from)?;

    let mon_x = session.monitor.x;
    let mon_y = session.monitor.y;
    let mon_w = session.monitor.width;
    let mon_h = session.monitor.height;

    app.state::<AppState>().set_ocr_session(Some(session));

    if let Some(existing) = app.get_webview_window("ocr") {
        let _ = existing.set_position(PhysicalPosition::new(mon_x, mon_y));
        let _ = existing.set_size(PhysicalSize::new(mon_w, mon_h));
        let _ = app.emit_to("ocr", EVENT_OCR_SESSION_READY, ());
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let overlay =
        WebviewWindowBuilder::new(&app, "ocr", WebviewUrl::App("index.html?window=ocr".into()))
            .title("Clair Screen OCR")
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .visible(false)
            .focused(false)
            .build()
            .map_err(|err| {
                CommandError::internal(format!("failed to create Screen OCR overlay: {err}"))
            })?;

    let _ = overlay.set_position(PhysicalPosition::new(mon_x, mon_y));
    let _ = overlay.set_size(PhysicalSize::new(mon_w, mon_h));
    let _ = overlay.show();
    let _ = overlay.set_focus();

    Ok(())
}

#[tauri::command]
pub async fn start_screen_ocr(app: AppHandle) -> Result<(), CommandError> {
    launch_screen_ocr(app).await
}

#[tauri::command]
pub fn get_ocr_screenshot(state: State<'_, AppState>) -> Option<OcrPreviewPayload> {
    state
        .ocr_preview_info()
        .map(|(data_url, width, height)| OcrPreviewPayload {
            data_url,
            width,
            height,
        })
}

#[tauri::command]
pub fn cancel_screen_ocr(app: AppHandle, state: State<'_, AppState>) {
    state.set_ocr_session(None);
    if let Some(popup) = app.get_webview_window("popup") {
        let _ = state.bump_popup_idle_gen();
        state.arm_popup_focus_guard(windows::WARM_POPUP_FOCUS_GUARD);
        let _ = popup.show();
        let _ = popup.set_focus();
    }
    if let Some(overlay) = app.get_webview_window("ocr") {
        let _ = overlay.close();
    }
}

#[tauri::command]
pub async fn submit_ocr_region(
    app: AppHandle,
    state: State<'_, AppState>,
    x_frac: f64,
    y_frac: f64,
    w_frac: f64,
    h_frac: f64,
) -> Result<(), CommandError> {
    let Some(session) = state.take_ocr_session() else {
        destroy_ocr_overlay(&app);
        return Err(CommandError::internal(
            "Screen OCR session expired. Click Scan screen (OCR) again.",
        ));
    };

    let crop_res = tauri::async_runtime::spawn_blocking(move || {
        crop_monitor_region(&session.monitor, x_frac, y_frac, w_frac, h_frac)
    })
    .await
    .map_err(|err| {
        destroy_ocr_overlay(&app);
        CommandError::internal(format!("image crop task failed: {err}"))
    })?;

    let region = match crop_res {
        Ok(res) => res,
        Err(CoreError::EmptySelection) => {
            hotkey::publish_lookup(
                &app,
                &LookupSnapshot::Error {
                    phrase: None,
                    error: CommandError::internal(
                        "Selection was too small. Drag a box around the text you want Clair to read.",
                    ),
                },
            );
            hotkey::show_popup_near(&app, None);
            destroy_ocr_overlay(&app);
            return Ok(());
        }
        Err(err) => {
            destroy_ocr_overlay(&app);
            return Err(CommandError::from(err));
        }
    };

    let target_lang = state
        .get_settings()
        .map_or_else(|_| LanguageCode::english(), |s| s.target_lang);

    let initial_status = if state.ocr.is_ready() {
        "Extracting text locally…".to_owned()
    } else if state.ocr.status().installed_languages.is_empty() {
        "Preparing local OCR engine & Latin pack (first-time setup)…".to_owned()
    } else {
        "Preparing local OCR runtime…".to_owned()
    };
    hotkey::publish_lookup(
        &app,
        &LookupSnapshot::Loading {
            phrase: initial_status,
            source_lang: LanguageCode::auto(),
            target_lang: target_lang.clone(),
        },
    );
    // Show & focus the Lookup Popup BEFORE destroying the OCR overlay so Clair keeps Win32
    // foreground ownership and transfers focus cleanly without bouncing back to the app below.
    hotkey::show_popup_near(&app, Some((region.anchor_x, region.anchor_y)));
    destroy_ocr_overlay(&app);

    let task_app = app.clone();
    tauri::async_runtime::spawn(async move {
        run_ocr_and_lookup(
            task_app,
            region.rgba,
            region.width,
            region.height,
            target_lang,
        )
        .await;
    });

    Ok(())
}

fn destroy_ocr_overlay(app: &AppHandle) {
    if let Some(overlay) = app.get_webview_window("ocr") {
        let _ = overlay.destroy();
    }
}

async fn run_ocr_and_lookup(
    app: AppHandle,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    target_lang: LanguageCode,
) {
    let state = app.state::<AppState>();
    let progress_app = app.clone();
    let progress_target = target_lang.clone();

    // Step 1: Extract text 100% locally on our compute (never send images to AI APIs).
    let extraction = match state
        .ocr
        .extract_text_from_rgba(rgba, width, height, move |progress| {
            hotkey::publish_lookup(
                &progress_app,
                &LookupSnapshot::Loading {
                    phrase: format!("{} ({}%)", progress.stage, progress.percent),
                    source_lang: LanguageCode::auto(),
                    target_lang: progress_target.clone(),
                },
            );
        })
        .await
    {
        Ok(extracted) => extracted,
        Err(CoreError::EmptySelection) => {
            hotkey::publish_lookup(
                &app,
                &LookupSnapshot::Error {
                    phrase: None,
                    error: CommandError::internal(
                        "No readable text was found in that screen region. Try dragging a tighter box, or install additional OCR language packs in Extras.",
                    ),
                },
            );
            return;
        }
        Err(err) => {
            hotkey::publish_lookup(
                &app,
                &LookupSnapshot::Error {
                    phrase: None,
                    error: CommandError::from(err),
                },
            );
            return;
        }
    };

    // Immediately display the locally extracted phrase in the popup while AI explains it.
    let extracted_phrase = extraction.text;
    hotkey::publish_lookup(
        &app,
        &LookupSnapshot::Loading {
            phrase: extracted_phrase.clone(),
            source_lang: LanguageCode::auto(),
            target_lang: target_lang.clone(),
        },
    );

    // Step 2: Send ONLY the locally extracted text to our standard text AI lookup pipeline.
    match perform_lookup(
        &state,
        LookupOptions {
            raw_phrase: extracted_phrase.clone(),
            context: None,
            force_refresh: false,
        },
    )
    .await
    {
        Ok(result) => {
            hotkey::publish_lookup(
                &app,
                &LookupSnapshot::Ready {
                    result: Box::new(result),
                },
            );
        }
        Err(err) => {
            hotkey::publish_lookup(
                &app,
                &LookupSnapshot::Error {
                    phrase: Some(extracted_phrase),
                    error: CommandError::from(err),
                },
            );
        }
    }
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[tauri::command]
pub fn get_update_status(state: State<'_, AppState>) -> UpdateStatus {
    state.get_update_status()
}

#[tauri::command]
pub async fn check_for_update(
    app: AppHandle,
    install_if_found: Option<bool>,
) -> Result<UpdateStatus, CommandError> {
    updater::check_and_maybe_install(&app, install_if_found.unwrap_or(false), false).await
}

/// Opens strictly allowlisted HTTPS learning & release resources (`YouGlish`, Google AI Studio,
/// Groq, or Clair GitHub Releases) in the user's browser.
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), CommandError> {
    let allowed = url.starts_with("https://youglish.com/")
        || url.starts_with("https://aistudio.google.com/")
        || url.starts_with("https://console.groq.com/")
        || url.starts_with("https://github.com/Jestosner/Clair/");
    if !allowed {
        return Err(CommandError::internal(
            "blocked external URL outside Clair's allowlist",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&url)
            .spawn()
            .map_err(|err| CommandError::internal(format!("failed to open browser: {err}")))?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
    }

    Ok(())
}

fn build_youglish_url(phrase: &str, source_lang: &str) -> String {
    let yg_lang = match source_lang.trim().to_ascii_lowercase().as_str() {
        "fr" => "french",
        "es" => "spanish",
        "de" => "german",
        "it" => "italian",
        "pt" => "portuguese",
        "ar" => "arabic",
        "ja" => "japanese",
        "ko" => "korean",
        "zh" => "chinese",
        "ru" => "russian",
        "tr" => "turkish",
        "nl" => "dutch",
        "pl" => "polish",
        "el" => "greek",
        "he" => "hebrew",
        "sv" => "swedish",
        // English and any other language not mapped explicitly above.
        _ => "english",
    };

    let cleaned = phrase.trim().trim_matches(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '«' | '»' | '“' | '”' | '.' | ',' | '!' | '?' | ';' | ':' | '(' | ')'
            )
    });

    let encoded = percent_encode_path_segment(cleaned);
    format!("https://youglish.com/pronounce/{encoded}/{yg_lang}")
}

fn percent_encode_path_segment(input: &str) -> String {
    use std::fmt::Write as _;

    let mut out = String::with_capacity(input.len() * 2);
    for &byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn mask_api_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_owned();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars
        .iter()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}••••{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_clean_encoded_youglish_urls_for_french_and_accents() {
        assert_eq!(
            build_youglish_url("« Poser un lapin ! »", "fr"),
            "https://youglish.com/pronounce/Poser%20un%20lapin/french"
        );
        assert_eq!(
            build_youglish_url("ça va ?", "fr"),
            "https://youglish.com/pronounce/%C3%A7a%20va/french"
        );
        assert_eq!(
            build_youglish_url("hola", "es"),
            "https://youglish.com/pronounce/hola/spanish"
        );
        assert!(build_youglish_url("أنا شفته بالأمس", "ar").ends_with("/arabic"));
    }
}
