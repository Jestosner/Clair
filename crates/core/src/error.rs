use thiserror::Error;

/// Domain-level errors shared across all Clair crates.
///
/// Library crates define concrete typed errors (`thiserror::Error`) so callers
/// (such as Tauri IPC commands and the popup UI) can `match` on exact failure
/// modes and present helpful recovery actions instead of opaque error strings.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum CoreError {
    #[error("selected text is empty or whitespace-only")]
    EmptySelection,

    #[error("selected text is too long ({actual} chars; max is {max})")]
    SelectionTooLong { actual: usize, max: usize },

    #[error("invalid language code: '{0}'")]
    InvalidLanguageCode(String),

    #[error("invalid card id: '{0}'")]
    InvalidCardId(String),

    #[error("flashcard already exists for this phrase (id: {existing_id})")]
    DuplicateCard { existing_id: String },

    #[error("record not found: {0}")]
    NotFound(String),

    #[error("no AI API key configured — add a Gemini or Groq key in Settings")]
    AiAuthMissing,

    #[error("AI API key was rejected (check your Gemini / Groq keys in Settings)")]
    AiAuthInvalid,

    #[error("AI provider rate limit reached")]
    AiRateLimited { retry_after_secs: Option<u64> },

    #[error("AI request failed: {0}")]
    AiProvider(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("platform error: {0}")]
    Platform(String),
}
