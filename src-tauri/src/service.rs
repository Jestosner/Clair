use std::sync::Arc;

use chrono::Utc;
use clair_ai_gemini::{
    FallbackAiProvider, GeminiConfig, GeminiProvider, GroqConfig, GroqProvider, ProviderEntry,
};
use clair_core::{
    AppSettings, CoreError, ExplainRequest, Explanation, FollowUpRequest, LanguageCode,
    NewLookupRecord, PrimaryAiProvider, normalize_phrase, resolve_detected_language,
    validate_selection,
};
use clair_platform_win::{GEMINI_API_KEY_SECRET, GROQ_API_KEY_SECRET};

use crate::state::{AppState, LookupResult};

/// Parameters for executing a phrase explanation lookup (initial, cached, refreshed, or follow-up).
#[derive(Debug, Clone)]
pub struct LookupOptions {
    pub raw_phrase: String,
    pub context: Option<String>,
    pub follow_up_question: Option<String>,
    pub previous_explanation: Option<Explanation>,
    pub force_refresh: bool,
}

/// Core lookup orchestration shared by the global hotkey handler and manual popup requests.
pub async fn perform_lookup(
    state: &AppState,
    options: LookupOptions,
) -> Result<LookupResult, CoreError> {
    let settings = state.storage.load_settings()?;
    let phrase = validate_selection(&options.raw_phrase, settings.max_selection_chars)?;
    let normalized = normalize_phrase(&phrase);

    let has_extra_context = options
        .context
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_follow_up = options
        .follow_up_question
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let allow_cache = !options.force_refresh && !has_extra_context && !has_follow_up;

    let cache_source_lang = LanguageCode::auto();

    if allow_cache
        && let Some(mut cached) = state.storage.get_cached_explanation(
            &normalized,
            &cache_source_lang,
            &settings.target_lang,
        )?
    {
        let detected_lang = resolve_detected_language(&phrase, &cached);
        if cached.detected_language.is_none() && !detected_lang.is_auto() {
            cached.detected_language = Some(detected_lang.clone());
        }
        let existing_card_id = state
            .storage
            .find_card_by_normalized(&normalized, &detected_lang)?
            .map(|card| card.id.to_string());

        return Ok(LookupResult {
            phrase,
            normalized_phrase: normalized,
            source_lang: detected_lang,
            target_lang: settings.target_lang,
            context: options.context,
            explanation: cached,
            from_cache: true,
            existing_card_id,
            provider_used: None,
        });
    }

    let chain = build_provider_chain(state, &settings)?;
    let request = ExplainRequest {
        phrase: phrase.clone(),
        source_lang: LanguageCode::auto(),
        target_lang: settings.target_lang.clone(),
        context: options.context.clone(),
        follow_up_question: options.follow_up_question,
        previous_explanation: options.previous_explanation,
    };

    let (mut explanation, provider_used) = chain.explain_with_source(&request).await?;
    let detected_lang = resolve_detected_language(&phrase, &explanation);
    if !detected_lang.is_auto() {
        explanation.detected_language = Some(detected_lang.clone());
    }

    let existing_card_id = state
        .storage
        .find_card_by_normalized(&normalized, &detected_lang)?
        .map(|card| card.id.to_string());

    let now = Utc::now();

    // Only overwrite the canonical phrase cache when this isn't a one-off follow-up question.
    if !has_follow_up {
        state.storage.put_cached_explanation(&NewLookupRecord {
            phrase: &phrase,
            normalized_phrase: &normalized,
            source_lang: &cache_source_lang,
            target_lang: &settings.target_lang,
            context: options.context.as_deref(),
            explanation: &explanation,
            now,
        })?;
    }

    Ok(LookupResult {
        phrase,
        normalized_phrase: normalized,
        source_lang: detected_lang,
        target_lang: settings.target_lang,
        context: options.context,
        explanation,
        from_cache: false,
        existing_card_id,
        provider_used: Some(provider_used),
    })
}

/// Answers a conversational follow-up question using the configured AI failover chain
/// without modifying the lookup cache or plain lookup history.
pub async fn perform_follow_up(
    state: &AppState,
    mut request: FollowUpRequest,
) -> Result<(String, String), CoreError> {
    let settings = state.storage.load_settings()?;
    request.question = validate_selection(&request.question, settings.max_selection_chars)?;
    if request.target_lang.is_auto() {
        request.target_lang = settings.target_lang.clone();
    }

    let chain = build_provider_chain(state, &settings)?;
    chain.follow_up_with_source(&request).await
}

/// Builds the ordered failover chain from whichever API keys (Gemini and/or Groq) are stored
/// in Windows Credential Manager, respecting `settings.primary_provider`.
fn build_provider_chain(
    state: &AppState,
    settings: &AppSettings,
) -> Result<FallbackAiProvider, CoreError> {
    let gemini_key = state
        .secrets
        .get_secret(GEMINI_API_KEY_SECRET)?
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty());

    let groq_key = state
        .secrets
        .get_secret(GROQ_API_KEY_SECRET)?
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty());

    let mut gemini_entries = Vec::new();
    if let Some(key) = gemini_key {
        let mut models = Vec::new();
        let primary = settings.gemini_model.trim();
        if !primary.is_empty() {
            models.push(primary.to_owned());
        }
        for fallback in &settings.gemini_fallback_models {
            let m = fallback.trim();
            if !m.is_empty() && !models.iter().any(|existing| existing == m) {
                models.push(m.to_owned());
            }
        }
        for model in models {
            let provider = GeminiProvider::new(GeminiConfig::new(key.clone()).with_model(&model))?;
            gemini_entries.push(ProviderEntry {
                label: model,
                provider: Arc::new(provider),
            });
        }
    }

    let mut groq_entries = Vec::new();
    if let Some(key) = groq_key {
        let mut groq_models = vec![clair_core::normalize_groq_model(&settings.groq_model)];
        for fallback in clair_core::DEFAULT_GROQ_FALLBACK_MODELS {
            if !groq_models.iter().any(|existing| existing == fallback) {
                groq_models.push((*fallback).to_owned());
            }
        }
        for model in groq_models {
            let provider = GroqProvider::new(GroqConfig::new(key.clone()).with_model(&model))?;
            groq_entries.push(ProviderEntry {
                label: format!("groq:{model}"),
                provider: Arc::new(provider),
            });
        }
    }

    let mut ordered = Vec::new();
    match settings.primary_provider {
        PrimaryAiProvider::Gemini => {
            ordered.extend(gemini_entries);
            ordered.extend(groq_entries);
        }
        PrimaryAiProvider::Groq => {
            ordered.extend(groq_entries);
            ordered.extend(gemini_entries);
        }
    }

    if ordered.is_empty() {
        return Err(CoreError::AiAuthMissing);
    }

    Ok(FallbackAiProvider::new(ordered))
}

/// Axis-aligned rectangle in physical desktop coordinates (pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Computes an on-screen `(x, y)` anchor for the floating Lookup Popup near `cursor`,
/// clamping cleanly inside `monitor` bounds so it never clips off-screen.
#[must_use]
pub fn compute_popup_position(
    cursor: (i32, i32),
    popup_size: (i32, i32),
    monitor: ScreenRect,
) -> (i32, i32) {
    const OFFSET: i32 = 16;
    const MARGIN: i32 = 12;

    let (cursor_x, cursor_y) = cursor;
    let (popup_width, popup_height) = popup_size;

    let min_x = monitor.x + MARGIN;
    let max_x = (monitor.x + monitor.width - popup_width - MARGIN).max(min_x);
    let min_y = monitor.y + MARGIN;
    let max_y = (monitor.y + monitor.height - popup_height - MARGIN).max(min_y);

    // Prefer below-right of cursor; flip above/left if near bottom or right screen edge.
    let preferred_x = if cursor_x + OFFSET + popup_width <= monitor.x + monitor.width - MARGIN {
        cursor_x + OFFSET
    } else {
        cursor_x - popup_width - OFFSET
    };

    let preferred_y = if cursor_y + OFFSET + popup_height <= monitor.y + monitor.height - MARGIN {
        cursor_y + OFFSET
    } else {
        cursor_y - popup_height - OFFSET
    };

    (
        preferred_x.clamp(min_x, max_x),
        preferred_y.clamp(min_y, max_y),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use clair_audio::AudioService;
    use clair_core::{
        CapturedSelection, Flashcard, FsrsScheduler, LanguageCode, NewFlashcard, Register,
        SecretStore, SelectionCapturer, Storage,
    };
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

    #[test]
    fn popup_positions_near_cursor_and_flips_away_from_screen_edges() {
        let primary = ScreenRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };

        // Center of 1920x1080 monitor -> below-right of cursor.
        assert_eq!(
            compute_popup_position((500, 400), (440, 480), primary),
            (516, 416)
        );

        // Near bottom-right corner -> flips cleanly above and left of cursor.
        let (x, y) = compute_popup_position((1880, 1040), (440, 480), primary);
        assert!(x >= 12 && x + 440 <= 1908);
        assert!(y >= 12 && y + 480 <= 1068);
        assert!(x < 1880 && y < 1040);

        // Multi-monitor negative-origin secondary monitor (left of primary).
        let secondary = ScreenRect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let (sx, sy) = compute_popup_position((-200, 100), (440, 480), secondary);
        assert!(sx >= -1908 && sx + 440 <= -12);
        assert_eq!(sy, 116);
    }

    fn build_test_state(storage: Arc<SqliteStorage>) -> AppState {
        let audio = Arc::new(
            AudioService::new(
                std::env::temp_dir().join("clair-test-audio"),
                std::env::temp_dir().join("clair-test-voices"),
            )
            .expect("audio service"),
        );
        let ocr = Arc::new(LocalOcrService::new(
            std::env::temp_dir().join("clair-test-ocr"),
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

    #[tokio::test]
    async fn perform_lookup_serves_cache_offline_and_enforces_guardrails() {
        let storage = Arc::new(SqliteStorage::open_in_memory().expect("in-memory sqlite"));
        let now = Utc::now();
        let fr = LanguageCode::french();
        let en = LanguageCode::english();
        let exp = Explanation {
            detected_language: Some(fr.clone()),
            meaning: "To feel down".to_owned(),
            literal_translation: Some("To have the cockroach".to_owned()),
            idioms: vec![],
            register: Register::Casual,
            grammar_notes: vec![],
            corrected_sentence: None,
            corrections: vec![],
            examples: vec![],
        };

        let auto = LanguageCode::auto();
        storage
            .put_cached_explanation(&NewLookupRecord {
                phrase: "Avoir le cafard",
                normalized_phrase: "avoir le cafard",
                source_lang: &auto,
                target_lang: &en,
                context: None,
                explanation: &exp,
                now,
            })
            .expect("seed cache");

        let card = Flashcard::from_draft(
            NewFlashcard {
                source_lang: fr,
                target_lang: en,
                phrase: "Avoir le cafard".to_owned(),
                context_sentence: None,
                meaning: "To feel down".to_owned(),
                literal_translation: Some("To have the cockroach".to_owned()),
                register: Register::Casual,
                notes: None,
                example: None,
            },
            now,
        )
        .expect("draft");
        storage.insert_card(&card).expect("seed card");

        let state = build_test_state(storage);

        // 1. Cached lookup succeeds offline (zero API key!) and links existing card.
        let cached = perform_lookup(
            &state,
            LookupOptions {
                raw_phrase: "  AVOIR  le cafard ".to_owned(),
                context: None,
                follow_up_question: None,
                previous_explanation: None,
                force_refresh: false,
            },
        )
        .await
        .expect("cache hit");
        assert!(cached.from_cache);
        assert_eq!(
            cached.existing_card_id.as_deref(),
            Some(card.id.to_string().as_str())
        );
        assert_eq!(cached.explanation.meaning, "To feel down");

        // 2. Uncached lookup without API key returns AiAuthMissing cleanly.
        let missing_key = perform_lookup(
            &state,
            LookupOptions {
                raw_phrase: "Ça marche".to_owned(),
                context: None,
                follow_up_question: None,
                previous_explanation: None,
                force_refresh: false,
            },
        )
        .await;
        assert_eq!(missing_key.unwrap_err(), CoreError::AiAuthMissing);

        // 3. Oversized selection is blocked by the 1,500-char guardrail.
        let too_long = perform_lookup(
            &state,
            LookupOptions {
                raw_phrase: "é".repeat(1_501),
                context: None,
                follow_up_question: None,
                previous_explanation: None,
                force_refresh: false,
            },
        )
        .await;
        assert_eq!(
            too_long.unwrap_err(),
            CoreError::SelectionTooLong {
                actual: 1_501,
                max: 1_500
            }
        );
    }
}
