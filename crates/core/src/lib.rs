//! Pure domain types, core traits, and spaced-repetition logic for Clair.
//!
//! This crate intentionally has zero OS, database, HTTP, or GUI dependencies.

pub mod error;
pub mod flashcard;
pub mod models;
pub mod scheduler;
pub mod traits;

pub use error::CoreError;
pub use flashcard::{
    AppSettings, CardId, CardState, DEFAULT_GEMINI_FALLBACK_MODELS, DEFAULT_GEMINI_MODEL,
    DEFAULT_GROQ_FALLBACK_MODELS, DEFAULT_GROQ_MODEL, DEFAULT_HOTKEY, DEFAULT_OCR_HOTKEY,
    ExportBundle, Flashcard, ImportSummary, LookupHistoryEntry, MAX_CARD_TAGS, MAX_TAG_LEN,
    NewFlashcard, PrimaryAiProvider, RatingPreview, ReviewRating, ReviewRecord, SrsState,
    StudyStats, UpdateFlashcard, normalize_groq_model, normalize_tags,
};
pub use models::{
    ChatRole, DEFAULT_MAX_SELECTION_CHARS, ExampleSentence, Explanation, FollowUpMessage,
    IdiomNote, LanguageCode, Register, SavedFollowUpChat, SentenceCorrection,
    detect_script_language, normalize_phrase, resolve_detected_language, validate_selection,
};
pub use scheduler::{FsrsScheduler, ScheduleOutcome, Scheduler, format_interval};
pub use traits::{
    AiProvider, BoxFuture, CapturedSelection, ExplainRequest, FollowUpRequest, NewLookupRecord,
    SecretStore, SelectionCapturer, Storage,
};
