use std::future::Future;
use std::pin::Pin;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    AppSettings, CardId, CoreError, Explanation, Flashcard, FollowUpMessage, ImportSummary,
    LanguageCode, LookupHistoryEntry, ReviewRecord, SavedFollowUpChat, SrsState, StudyStats,
    UpdateFlashcard,
};

/// Object-safe boxed future alias so async traits work with `Arc<dyn AiProvider>`
/// without requiring any proc-macro crate.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Request payload sent to any `AiProvider` for a highlighted phrase lookup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainRequest {
    pub phrase: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub context: Option<String>,
}

/// Request payload for a conversational follow-up turn attached to an existing lookup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpRequest {
    pub phrase: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub context: Option<String>,
    pub original_explanation: Explanation,
    pub history: Vec<FollowUpMessage>,
    pub question: String,
}

/// Swappable AI provider interface (implemented by `clair-ai`, future Ollama/OpenAI).
pub trait AiProvider: Send + Sync {
    fn explain<'a>(
        &'a self,
        request: &'a ExplainRequest,
    ) -> BoxFuture<'a, Result<Explanation, CoreError>>;

    fn follow_up<'a>(
        &'a self,
        request: &'a FollowUpRequest,
    ) -> BoxFuture<'a, Result<String, CoreError>>;
}

/// Borrowed input bundle for inserting into the lookup cache and history log.
#[derive(Debug, Clone, Copy)]
pub struct NewLookupRecord<'a> {
    pub phrase: &'a str,
    pub normalized_phrase: &'a str,
    pub source_lang: &'a LanguageCode,
    pub target_lang: &'a LanguageCode,
    pub context: Option<&'a str>,
    pub explanation: &'a Explanation,
    pub now: DateTime<Utc>,
}

/// Persistence contract implemented by `clair-storage-sqlite` (or in-memory test fakes).
pub trait Storage: Send + Sync {
    fn get_cached_explanation(
        &self,
        normalized_phrase: &str,
        source_lang: &LanguageCode,
        target_lang: &LanguageCode,
    ) -> Result<Option<Explanation>, CoreError>;

    fn put_cached_explanation(&self, entry: &NewLookupRecord<'_>) -> Result<(), CoreError>;

    fn list_history(&self, limit: usize) -> Result<Vec<LookupHistoryEntry>, CoreError>;

    fn clear_history(&self) -> Result<(), CoreError>;

    fn save_followup_chat(&self, chat: &SavedFollowUpChat) -> Result<SavedFollowUpChat, CoreError>;

    fn list_followup_chats(&self, limit: usize) -> Result<Vec<SavedFollowUpChat>, CoreError>;

    fn delete_followup_chat(&self, id: &str) -> Result<(), CoreError>;

    fn clear_followup_chats(&self) -> Result<(), CoreError>;

    fn find_card_by_normalized(
        &self,
        normalized_phrase: &str,
        source_lang: &LanguageCode,
    ) -> Result<Option<Flashcard>, CoreError>;

    fn get_card(&self, id: CardId) -> Result<Option<Flashcard>, CoreError>;

    fn insert_card(&self, card: &Flashcard) -> Result<(), CoreError>;

    fn update_card(
        &self,
        update: &UpdateFlashcard,
        now: DateTime<Utc>,
    ) -> Result<Flashcard, CoreError>;

    fn delete_card(&self, id: CardId) -> Result<(), CoreError>;

    fn list_cards(
        &self,
        source_lang: Option<&LanguageCode>,
        search_query: Option<&str>,
        tag: Option<&str>,
    ) -> Result<Vec<Flashcard>, CoreError>;

    fn list_due_cards(
        &self,
        now: DateTime<Utc>,
        source_lang: Option<&LanguageCode>,
        tag: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Flashcard>, CoreError>;

    fn list_tags(&self) -> Result<Vec<String>, CoreError>;

    fn count_due_cards(&self, now: DateTime<Utc>) -> Result<u64, CoreError>;

    fn record_review(
        &self,
        card_id: CardId,
        next_srs: &SrsState,
        record: &ReviewRecord,
        now: DateTime<Utc>,
    ) -> Result<(), CoreError>;

    fn study_stats(&self, now: DateTime<Utc>) -> Result<StudyStats, CoreError>;

    fn load_settings(&self) -> Result<AppSettings, CoreError>;

    fn save_settings(&self, settings: &AppSettings) -> Result<(), CoreError>;

    /// Atomically imports flashcards from a backup bundle, preserving full FSRS state.
    /// When `overwrite_existing` is `false`, duplicates matching `(source_lang, normalized_phrase)`
    /// are skipped; when `true`, existing cards are replaced with the backup entry.
    fn import_cards(
        &self,
        cards: &[Flashcard],
        overwrite_existing: bool,
    ) -> Result<ImportSummary, CoreError>;

    /// Atomically deletes all user flashcards, review logs, lookup cache, lookup history,
    /// and saved follow-up chats (leaving settings untouched unless reset separately).
    fn reset_all_data(&self) -> Result<(), CoreError>;
}

/// Highlighted text plus the screen coordinates where the user triggered Clair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedSelection {
    pub text: String,
    pub cursor_x: i32,
    pub cursor_y: i32,
}

/// OS-level selection capture abstraction (Windows clipboard save/restore in `clair-platform-win`).
pub trait SelectionCapturer: Send + Sync {
    fn capture_selection(&self, max_chars: usize) -> Result<CapturedSelection, CoreError>;
}

/// OS keychain / Credential Manager abstraction so API keys never touch plaintext config files.
pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: &str) -> Result<Option<String>, CoreError>;
    fn set_secret(&self, key: &str, value: &str) -> Result<(), CoreError>;
    fn delete_secret(&self, key: &str) -> Result<(), CoreError>;
}
