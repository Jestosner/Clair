use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    CoreError, DEFAULT_MAX_SELECTION_CHARS, ExampleSentence, Explanation, LanguageCode, Register,
    normalize_phrase,
};

/// Default global shortcut (avoids Chrome/Edge/VS Code's `Ctrl+Shift+T` tab-reopen shortcut).
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+T";

/// Default global shortcut for Screen OCR capture (leave empty in Settings to disable).
pub const DEFAULT_OCR_HOTKEY: &str = "Ctrl+Alt+O";

/// Maximum number of tags stored per flashcard.
pub const MAX_CARD_TAGS: usize = 10;

/// Maximum character length of a single normalized flashcard tag.
pub const MAX_TAG_LEN: usize = 32;

/// Default Google Gemini model ID (fast workhorse tier, configurable in Settings).
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-4-hydrogen";

/// Default automatic Gemini fallback models tried if the primary model hits `429` or `503`.
pub const DEFAULT_GEMINI_FALLBACK_MODELS: &[&str] = &["gemini-3.8-flash", "gemini-3.5-flash-lite"];

/// Default Groq model ID (`qwen/qwen3.8-27b`: fast, multilingual, strict structured JSON).
pub const DEFAULT_GROQ_MODEL: &str = "qwen/qwen3.8-27b";

/// Ordered automatic Groq fallback models tried if the selected Groq model fails or rate-limits.
pub const DEFAULT_GROQ_FALLBACK_MODELS: &[&str] = &[
    "qwen/qwen3.8-27b",
    "openai/gpt-oss-120b",
    "openai/gpt-oss-20b",
];

/// Normalizes shorthand or decommissioned Groq model IDs to active models so upgraded users
/// never hit Groq `model_decommissioned` or missing-prefix errors.
#[must_use]
pub fn normalize_groq_model(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        ""
        | "qwen3.8-27b"
        | "qwen-3.8-27b"
        | "qwen3.8-27b-instruct"
        | "qwen/qwen3-32b"
        | "qwen/qwen3.6-27b"
        | "llama-3.3-70b-versatile"
        | "llama-3.1-8b-instant"
        | "mixtral-8x7b-32768"
        | "meta-llama/llama-4-scout-17b-16e-instruct"
        | "meta-llama/llama-4-maverick-17b-128e-instruct" => DEFAULT_GROQ_MODEL.to_owned(),
        _ => trimmed.to_owned(),
    }
}

/// Which AI provider Clair tries first before falling back across the configured chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrimaryAiProvider {
    #[default]
    Gemini,
    Groq,
}

/// Strongly typed unique identifier for a saved flashcard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CardId(Uuid);

impl CardId {
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn parse(raw: &str) -> Result<Self, CoreError> {
        Uuid::parse_str(raw)
            .map(Self)
            .map_err(|_| CoreError::InvalidCardId(raw.to_owned()))
    }

    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }
}

impl Default for CardId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for CardId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// FSRS learning lifecycle state for a flashcard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CardState {
    #[default]
    New,
    Learning,
    Review,
    Relearning,
}

impl CardState {
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        match self {
            Self::New => 0,
            Self::Learning => 1,
            Self::Review => 2,
            Self::Relearning => 3,
        }
    }

    #[must_use]
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::New),
            1 => Some(Self::Learning),
            2 => Some(Self::Review),
            3 => Some(Self::Relearning),
            _ => None,
        }
    }
}

/// Anki-style 4-button review grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewRating {
    Again,
    Hard,
    Good,
    Easy,
}

impl ReviewRating {
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        match self {
            Self::Again => 1,
            Self::Hard => 2,
            Self::Good => 3,
            Self::Easy => 4,
        }
    }

    #[must_use]
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            1 => Some(Self::Again),
            2 => Some(Self::Hard),
            3 => Some(Self::Good),
            4 => Some(Self::Easy),
            _ => None,
        }
    }
}

/// Persisted spaced-repetition memory state (decoupled from any concrete SRS crate).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SrsState {
    pub due: DateTime<Utc>,
    pub stability: f64,
    pub difficulty: f64,
    pub elapsed_days: i64,
    pub scheduled_days: i64,
    pub reps: i32,
    pub lapses: i32,
    pub state: CardState,
    pub last_review: Option<DateTime<Utc>>,
}

impl SrsState {
    /// Creates the initial FSRS state for a brand-new card due immediately.
    #[must_use]
    pub const fn new(now: DateTime<Utc>) -> Self {
        Self {
            due: now,
            stability: 0.0,
            difficulty: 0.0,
            elapsed_days: 0,
            scheduled_days: 0,
            reps: 0,
            lapses: 0,
            state: CardState::New,
            last_review: None,
        }
    }
}

/// A saved vocabulary/expression flashcard ready for spaced repetition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flashcard {
    pub id: CardId,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub phrase: String,
    pub normalized_phrase: String,
    pub context_sentence: Option<String>,
    pub meaning: String,
    pub literal_translation: Option<String>,
    pub register: Register,
    pub notes: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub example: Option<ExampleSentence>,
    pub srs: SrsState,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Editable draft submitted when saving a card from the Lookup Popup or Companion UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewFlashcard {
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub phrase: String,
    pub context_sentence: Option<String>,
    pub meaning: String,
    pub literal_translation: Option<String>,
    pub register: Register,
    pub notes: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub example: Option<ExampleSentence>,
}

/// Editable fields when updating an existing card's content (preserves SRS memory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFlashcard {
    pub id: CardId,
    pub phrase: String,
    pub context_sentence: Option<String>,
    pub meaning: String,
    pub literal_translation: Option<String>,
    pub register: Register,
    pub notes: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub example: Option<ExampleSentence>,
}

/// Normalizes user-entered tags: strips leading `#`, lowercases, collapses whitespace into `-`,
/// truncates each tag to `MAX_TAG_LEN` chars, deduplicates preserving order, and caps at
/// `MAX_CARD_TAGS`.
#[must_use]
pub fn normalize_tags(raw: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(raw.len().min(MAX_CARD_TAGS));
    for item in raw {
        let stripped = item.trim().trim_start_matches('#').trim();
        if stripped.is_empty() {
            continue;
        }
        let collapsed = stripped
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-");
        if collapsed.is_empty() {
            continue;
        }
        let truncated: String = collapsed.chars().take(MAX_TAG_LEN).collect();
        let tag = truncated.trim_end_matches('-').to_owned();
        if tag.is_empty() || out.contains(&tag) {
            continue;
        }
        out.push(tag);
        if out.len() >= MAX_CARD_TAGS {
            break;
        }
    }
    out
}

impl Flashcard {
    /// Builds a validated new `Flashcard` with normalized phrase and initial SRS state.
    pub fn from_draft(draft: NewFlashcard, now: DateTime<Utc>) -> Result<Self, CoreError> {
        let phrase = draft.phrase.trim().to_owned();
        if phrase.is_empty() {
            return Err(CoreError::EmptySelection);
        }

        let normalized = normalize_phrase(&phrase);
        Ok(Self {
            id: CardId::new(),
            source_lang: draft.source_lang,
            target_lang: draft.target_lang,
            phrase,
            normalized_phrase: normalized,
            context_sentence: clean_optional(draft.context_sentence),
            meaning: draft.meaning.trim().to_owned(),
            literal_translation: clean_optional(draft.literal_translation),
            register: draft.register,
            notes: clean_optional(draft.notes),
            tags: normalize_tags(&draft.tags),
            example: draft.example,
            srs: SrsState::new(now),
            created_at: now,
            updated_at: now,
        })
    }
}

fn clean_optional(value: Option<String>) -> Option<String> {
    value.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}

/// Immutable log of a single completed flashcard review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRecord {
    pub id: Uuid,
    pub card_id: CardId,
    pub rating: ReviewRating,
    pub elapsed_days: i64,
    pub scheduled_days: i64,
    pub previous_state: CardState,
    pub reviewed_at: DateTime<Utc>,
}

/// Preview of the next review interval for each Anki-style rating button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatingPreview {
    pub again: String,
    pub hard: String,
    pub good: String,
    pub easy: String,
}

/// A historical AI lookup stored in SQLite for instant browsing and re-opening.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookupHistoryEntry {
    pub id: i64,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub phrase: String,
    pub normalized_phrase: String,
    pub context: Option<String>,
    pub explanation: Explanation,
    pub created_at: DateTime<Utc>,
}

/// Aggregated study dashboard counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StudyStats {
    pub total_cards: u64,
    pub due_now: u64,
    pub reviewed_today: u64,
    pub new_cards: u64,
    pub mastered_cards: u64,
    pub streak_days: u64,
}

/// User-configurable application settings (persisted in SQLite; API keys live in Credential Manager).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub hotkey: String,
    #[serde(default = "default_ocr_hotkey")]
    pub ocr_hotkey: String,
    #[serde(default)]
    pub primary_provider: PrimaryAiProvider,
    pub gemini_model: String,
    #[serde(default = "default_gemini_fallback_models")]
    pub gemini_fallback_models: Vec<String>,
    #[serde(default = "default_groq_model")]
    pub groq_model: String,
    pub max_selection_chars: usize,
    pub launch_at_startup: bool,
    #[serde(default)]
    pub start_minimized: bool,
    pub daily_reminder_enabled: bool,
    pub daily_reminder_hour: u8,
    #[serde(default = "default_true")]
    pub auto_update_enabled: bool,
}

const fn default_true() -> bool {
    true
}

fn default_ocr_hotkey() -> String {
    DEFAULT_OCR_HOTKEY.to_owned()
}

fn default_gemini_fallback_models() -> Vec<String> {
    DEFAULT_GEMINI_FALLBACK_MODELS
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}

fn default_groq_model() -> String {
    DEFAULT_GROQ_MODEL.to_owned()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            source_lang: LanguageCode::french(),
            target_lang: LanguageCode::english(),
            hotkey: DEFAULT_HOTKEY.to_owned(),
            ocr_hotkey: default_ocr_hotkey(),
            primary_provider: PrimaryAiProvider::Gemini,
            gemini_model: DEFAULT_GEMINI_MODEL.to_owned(),
            gemini_fallback_models: default_gemini_fallback_models(),
            groq_model: default_groq_model(),
            max_selection_chars: DEFAULT_MAX_SELECTION_CHARS,
            launch_at_startup: false,
            start_minimized: false,
            daily_reminder_enabled: false,
            daily_reminder_hour: 20,
            auto_update_enabled: true,
        }
    }
}

/// Full portable JSON backup structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportBundle {
    pub exported_at: DateTime<Utc>,
    pub schema_version: u32,
    pub cards: Vec<Flashcard>,
}

/// Summary returned after restoring flashcards from a portable JSON backup bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub imported: u64,
    pub updated: u64,
    pub skipped: u64,
    pub total_in_file: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flashcard_draft_normalizes_and_cleans_optional_fields() {
        let now = Utc::now();
        let card = Flashcard::from_draft(
            NewFlashcard {
                source_lang: LanguageCode::french(),
                target_lang: LanguageCode::english(),
                phrase: "  Avoir   le CAFARD ".to_owned(),
                context_sentence: Some("   ".to_owned()),
                meaning: "  To feel down / blue ".to_owned(),
                literal_translation: Some("To have the cockroach".to_owned()),
                register: Register::Casual,
                notes: None,
                tags: vec![
                    "  #Slang ".to_owned(),
                    "Work Trips".to_owned(),
                    "slang".to_owned(),
                ],
                example: None,
            },
            now,
        )
        .expect("valid draft");

        assert_eq!(card.phrase, "Avoir   le CAFARD");
        assert_eq!(card.normalized_phrase, "avoir le cafard");
        assert_eq!(card.context_sentence, None);
        assert_eq!(card.meaning, "To feel down / blue");
        assert_eq!(card.tags, vec!["slang", "work-trips"]);
        assert_eq!(card.srs.state, CardState::New);
        assert_eq!(card.srs.due, now);
    }

    #[test]
    fn normalize_tags_handles_prefixes_whitespace_dupes_and_caps() {
        let raw: Vec<String> = vec![
            "   ".to_owned(),
            "###".to_owned(),
            "  #French  Slang  ".to_owned(),
            "french-slang".to_owned(),
            "t1".to_owned(),
            "t2".to_owned(),
            "t3".to_owned(),
            "t4".to_owned(),
            "t5".to_owned(),
            "t6".to_owned(),
            "t7".to_owned(),
            "t8".to_owned(),
            "t9".to_owned(),
            "t10-overflow".to_owned(),
        ];
        let normalized = normalize_tags(&raw);
        assert_eq!(normalized.len(), MAX_CARD_TAGS);
        assert_eq!(normalized[0], "french-slang");
        assert_eq!(normalized[9], "t9");

        let long = vec![format!("{}   tail", "é".repeat(40))];
        let truncated = normalize_tags(&long);
        assert_eq!(truncated[0].chars().count(), MAX_TAG_LEN);
    }

    #[test]
    fn legacy_settings_json_defaults_ocr_hotkey_and_preserves_empty() {
        let legacy = r#"{
            "source_lang": "fr",
            "target_lang": "en",
            "hotkey": "Ctrl+Alt+T",
            "gemini_model": "gemini-4-hydrogen",
            "max_selection_chars": 1500,
            "launch_at_startup": false,
            "daily_reminder_enabled": false,
            "daily_reminder_hour": 20
        }"#;
        let loaded: AppSettings = serde_json::from_str(legacy).expect("legacy settings");
        assert_eq!(loaded.ocr_hotkey, "Ctrl+Alt+O");

        let disabled = legacy.replace(
            r#""hotkey": "Ctrl+Alt+T","#,
            r#""hotkey": "Ctrl+Alt+T", "ocr_hotkey": "","#,
        );
        let loaded_disabled: AppSettings =
            serde_json::from_str(&disabled).expect("disabled ocr hotkey");
        assert_eq!(loaded_disabled.ocr_hotkey, "");
    }

    #[test]
    fn default_settings_match_settled_blueprint() {
        let settings = AppSettings::default();
        assert_eq!(settings.source_lang, LanguageCode::french());
        assert_eq!(settings.target_lang, LanguageCode::english());
        assert_eq!(settings.hotkey, "Ctrl+Alt+T");
        assert_eq!(settings.ocr_hotkey, "Ctrl+Alt+O");
        assert_eq!(settings.gemini_model, "gemini-4-hydrogen");
        assert_eq!(settings.groq_model, "qwen/qwen3.8-27b");
        assert_eq!(settings.max_selection_chars, 1_500);
        assert!(!settings.daily_reminder_enabled);
        assert!(settings.auto_update_enabled);
    }

    #[test]
    fn normalizes_shorthand_and_decommissioned_groq_models() {
        assert_eq!(normalize_groq_model(""), "qwen/qwen3.8-27b");
        assert_eq!(normalize_groq_model("qwen3.8-27b"), "qwen/qwen3.8-27b");
        assert_eq!(
            normalize_groq_model("llama-3.3-70b-versatile"),
            "qwen/qwen3.8-27b"
        );
        assert_eq!(
            normalize_groq_model("llama-3.1-8b-instant"),
            "qwen/qwen3.8-27b"
        );
        assert_eq!(
            normalize_groq_model("openai/gpt-oss-120b"),
            "openai/gpt-oss-120b"
        );
    }
}
