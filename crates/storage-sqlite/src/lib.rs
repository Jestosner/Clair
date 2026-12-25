//! SQLite persistence, migrations, lookup cache, and export adapters for Clair.

pub mod export;
mod migrations;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use chrono::{DateTime, TimeZone, Utc};
use clair_core::{
    AppSettings, CardId, CardState, CoreError, ExampleSentence, Explanation, Flashcard,
    FollowUpMessage, ImportSummary, LanguageCode, LookupHistoryEntry, NewLookupRecord, Register,
    ReviewRecord, SavedFollowUpChat, SrsState, Storage, StudyStats, UpdateFlashcard,
    normalize_phrase,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

const SETTINGS_KEY: &str = "default";
const MAX_LOOKUP_CACHE_ROWS: usize = 2_000;
const MAX_LOOKUP_HISTORY_ROWS: usize = 1_000;

/// Thread-safe SQLite implementation of [`Storage`].
///
/// Wraps a `rusqlite::Connection` in a `Mutex` so `Arc<SqliteStorage>` can be shared
/// across Tauri commands and background tasks without external connection pools.
pub struct SqliteStorage {
    conn: Mutex<Connection>,
}

impl SqliteStorage {
    /// Opens (or creates) a SQLite database at `path`, creates parent folders if needed,
    /// configures WAL & foreign keys, and runs pending schema migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, CoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|err| {
                CoreError::Storage(format!(
                    "failed to create database directory '{}': {err}",
                    parent.display()
                ))
            })?;
        }

        let conn = Connection::open(path).map_err(|err| {
            CoreError::Storage(format!(
                "failed to open SQLite database '{}': {err}",
                path.display()
            ))
        })?;
        Self::init(conn)
    }

    /// Opens an isolated in-memory SQLite database (ideal for fast integration tests).
    pub fn open_in_memory() -> Result<Self, CoreError> {
        let conn = Connection::open_in_memory().map_err(|err| {
            CoreError::Storage(format!("failed to open in-memory SQLite database: {err}"))
        })?;
        Self::init(conn)
    }

    fn init(mut conn: Connection) -> Result<Self, CoreError> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA busy_timeout = 5000;",
        )
        .map_err(|err| CoreError::Storage(format!("failed to configure SQLite pragmas: {err}")))?;

        migrations::run_migrations(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>, CoreError> {
        self.conn
            .lock()
            .map_err(|_| CoreError::Storage("SQLite connection mutex was poisoned".to_owned()))
    }
}

impl Storage for SqliteStorage {
    fn get_cached_explanation(
        &self,
        normalized_phrase: &str,
        source_lang: &LanguageCode,
        target_lang: &LanguageCode,
    ) -> Result<Option<Explanation>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT explanation_json
                 FROM lookup_cache
                 WHERE source_lang = ?1 AND target_lang = ?2 AND normalized_phrase = ?3",
            )
            .map_err(map_db_err)?;
        let json: Option<String> = stmt
            .query_row(
                params![
                    source_lang.as_str(),
                    target_lang.as_str(),
                    normalized_phrase
                ],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_db_err)?;

        json.map(|raw| deserialize_explanation(&raw)).transpose()
    }

    fn put_cached_explanation(&self, entry: &NewLookupRecord<'_>) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let json = serde_json::to_string(entry.explanation)
            .map_err(|err| CoreError::Storage(format!("failed to serialize explanation: {err}")))?;
        let ts = entry.now.to_rfc3339();

        let tx = conn.transaction().map_err(map_db_err)?;
        tx.execute(
            "INSERT INTO lookup_cache (
                 source_lang, target_lang, normalized_phrase, explanation_json, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(source_lang, target_lang, normalized_phrase)
             DO UPDATE SET explanation_json = excluded.explanation_json,
                           updated_at = excluded.updated_at",
            params![
                entry.source_lang.as_str(),
                entry.target_lang.as_str(),
                entry.normalized_phrase,
                &json,
                &ts,
            ],
        )
        .map_err(map_db_err)?;

        let history_lang = entry
            .explanation
            .detected_language
            .as_ref()
            .filter(|lang| !lang.is_auto())
            .unwrap_or(entry.source_lang);

        tx.execute(
            "INSERT INTO lookup_history (
                 source_lang, target_lang, phrase, normalized_phrase, context,
                 explanation_json, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                history_lang.as_str(),
                entry.target_lang.as_str(),
                entry.phrase,
                entry.normalized_phrase,
                entry.context,
                &json,
                &ts,
            ],
        )
        .map_err(map_db_err)?;

        prune_lookup_tables(&tx, MAX_LOOKUP_CACHE_ROWS, MAX_LOOKUP_HISTORY_ROWS)?;

        tx.commit().map_err(map_db_err)?;
        Ok(())
    }

    fn list_history(&self, limit: usize) -> Result<Vec<LookupHistoryEntry>, CoreError> {
        let conn = self.lock_conn()?;
        let limit_i64 = i64::try_from(limit).unwrap_or(100);
        let mut stmt = conn
            .prepare_cached(
                "SELECT id, source_lang, target_lang, phrase, normalized_phrase,
                        context, explanation_json, created_at
                 FROM lookup_history
                 ORDER BY created_at DESC, id DESC
                 LIMIT ?1",
            )
            .map_err(map_db_err)?;

        let rows = stmt
            .query_map(params![limit_i64], row_to_history_entry)
            .map_err(map_db_err)?;

        let mut entries = Vec::new();
        for row in rows {
            entries.push(row.map_err(map_db_err)??);
        }
        Ok(entries)
    }

    fn clear_history(&self) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM lookup_history", [])
            .map_err(map_db_err)?;
        Ok(())
    }

    fn save_followup_chat(&self, chat: &SavedFollowUpChat) -> Result<SavedFollowUpChat, CoreError> {
        let conn = self.lock_conn()?;
        let explanation_json = serde_json::to_string(&chat.explanation)
            .map_err(|err| CoreError::Storage(format!("failed to serialize explanation: {err}")))?;
        let messages_json = serde_json::to_string(&chat.messages).map_err(|err| {
            CoreError::Storage(format!("failed to serialize follow-up messages: {err}"))
        })?;
        let created_ts = chat.created_at.to_rfc3339();
        let updated_ts = chat.updated_at.to_rfc3339();

        conn.execute(
            "INSERT INTO followup_chats (
                 id, source_lang, target_lang, phrase, normalized_phrase, context,
                 explanation_json, messages_json, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                 messages_json = excluded.messages_json,
                 updated_at = excluded.updated_at",
            params![
                &chat.id,
                chat.source_lang.as_str(),
                chat.target_lang.as_str(),
                &chat.phrase,
                &chat.normalized_phrase,
                &chat.context,
                &explanation_json,
                &messages_json,
                &created_ts,
                &updated_ts,
            ],
        )
        .map_err(map_db_err)?;

        let saved_created_at: String = conn
            .query_row(
                "SELECT created_at FROM followup_chats WHERE id = ?1",
                params![&chat.id],
                |row| row.get(0),
            )
            .map_err(map_db_err)?;

        let mut persisted = chat.clone();
        persisted.created_at = parse_utc(&saved_created_at)?;
        Ok(persisted)
    }

    fn list_followup_chats(&self, limit: usize) -> Result<Vec<SavedFollowUpChat>, CoreError> {
        let conn = self.lock_conn()?;
        let limit_i64 = i64::try_from(limit).unwrap_or(100);
        let mut stmt = conn
            .prepare_cached(
                "SELECT id, source_lang, target_lang, phrase, normalized_phrase, context,
                        explanation_json, messages_json, created_at, updated_at
                 FROM followup_chats
                 ORDER BY updated_at DESC, id DESC
                 LIMIT ?1",
            )
            .map_err(map_db_err)?;

        let rows = stmt
            .query_map(params![limit_i64], row_to_followup_chat)
            .map_err(map_db_err)?;

        let mut chats = Vec::new();
        for row in rows {
            chats.push(row.map_err(map_db_err)??);
        }
        Ok(chats)
    }

    fn delete_followup_chat(&self, id: &str) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;
        let affected = conn
            .execute("DELETE FROM followup_chats WHERE id = ?1", params![id])
            .map_err(map_db_err)?;
        if affected == 0 {
            return Err(CoreError::NotFound(format!("follow-up chat {id}")));
        }
        Ok(())
    }

    fn clear_followup_chats(&self) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM followup_chats", [])
            .map_err(map_db_err)?;
        Ok(())
    }

    fn find_card_by_normalized(
        &self,
        normalized_phrase: &str,
        source_lang: &LanguageCode,
    ) -> Result<Option<Flashcard>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached(&format!(
                "SELECT {FLASHCARD_COLUMNS} FROM flashcards
                 WHERE source_lang = ?1 AND normalized_phrase = ?2"
            ))
            .map_err(map_db_err)?;
        let row = stmt
            .query_row(
                params![source_lang.as_str(), normalized_phrase],
                row_to_flashcard,
            )
            .optional()
            .map_err(map_db_err)?;

        row.transpose()
    }

    fn get_card(&self, id: CardId) -> Result<Option<Flashcard>, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached(&format!(
                "SELECT {FLASHCARD_COLUMNS} FROM flashcards WHERE id = ?1"
            ))
            .map_err(map_db_err)?;
        let row = stmt
            .query_row(params![id.to_string()], row_to_flashcard)
            .optional()
            .map_err(map_db_err)?;

        row.transpose()
    }

    fn insert_card(&self, card: &Flashcard) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;

        // Check explicitly so we can return the existing card ID for the UI duplicate dialog.
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM flashcards WHERE source_lang = ?1 AND normalized_phrase = ?2",
                params![card.source_lang.as_str(), &card.normalized_phrase],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_db_err)?;

        if let Some(existing_id) = existing {
            return Err(CoreError::DuplicateCard { existing_id });
        }

        let register = serialize_register(card.register)?;
        let (example_source, example_translation) = match &card.example {
            Some(ex) => (Some(ex.source.as_str()), Some(ex.translation.as_str())),
            None => (None, None),
        };

        conn.execute(
            "INSERT INTO flashcards (
                 id, source_lang, target_lang, phrase, normalized_phrase, context_sentence,
                 meaning, literal_translation, register, notes, example_source, example_translation,
                 srs_due, srs_stability, srs_difficulty, srs_elapsed_days, srs_scheduled_days,
                 srs_reps, srs_lapses, srs_state, srs_last_review, created_at, updated_at
             ) VALUES (
                 ?1, ?2, ?3, ?4, ?5, ?6,
                 ?7, ?8, ?9, ?10, ?11, ?12,
                 ?13, ?14, ?15, ?16, ?17,
                 ?18, ?19, ?20, ?21, ?22, ?23
             )",
            params![
                card.id.to_string(),
                card.source_lang.as_str(),
                card.target_lang.as_str(),
                &card.phrase,
                &card.normalized_phrase,
                &card.context_sentence,
                &card.meaning,
                &card.literal_translation,
                &register,
                &card.notes,
                example_source,
                example_translation,
                card.srs.due.to_rfc3339(),
                card.srs.stability,
                card.srs.difficulty,
                card.srs.elapsed_days,
                card.srs.scheduled_days,
                card.srs.reps,
                card.srs.lapses,
                card.srs.state.as_i32(),
                card.srs.last_review.map(|dt| dt.to_rfc3339()),
                card.created_at.to_rfc3339(),
                card.updated_at.to_rfc3339(),
            ],
        )
        .map_err(map_db_err)?;

        Ok(())
    }

    fn update_card(
        &self,
        update: &UpdateFlashcard,
        now: DateTime<Utc>,
    ) -> Result<Flashcard, CoreError> {
        let trimmed_phrase = update.phrase.trim();
        if trimmed_phrase.is_empty() {
            return Err(CoreError::EmptySelection);
        }

        let normalized = normalize_phrase(trimmed_phrase);
        let register = serialize_register(update.register)?;
        let (example_source, example_translation) = match &update.example {
            Some(ex) => (Some(ex.source.as_str()), Some(ex.translation.as_str())),
            None => (None, None),
        };

        let conn = self.lock_conn()?;
        let id_str = update.id.to_string();

        // Guard against renaming onto another existing card in the same language.
        let source_lang: Option<String> = conn
            .query_row(
                "SELECT source_lang FROM flashcards WHERE id = ?1",
                params![&id_str],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_db_err)?;

        let Some(source_lang) = source_lang else {
            return Err(CoreError::NotFound(format!("card {id_str}")));
        };

        let conflict: Option<String> = conn
            .query_row(
                "SELECT id FROM flashcards
                 WHERE source_lang = ?1 AND normalized_phrase = ?2 AND id != ?3",
                params![&source_lang, &normalized, &id_str],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_db_err)?;

        if let Some(existing_id) = conflict {
            return Err(CoreError::DuplicateCard { existing_id });
        }

        let context_sentence = clean_opt(update.context_sentence.as_deref());
        let literal_translation = clean_opt(update.literal_translation.as_deref());
        let notes = clean_opt(update.notes.as_deref());

        conn.execute(
            "UPDATE flashcards
             SET phrase = ?1,
                 normalized_phrase = ?2,
                 context_sentence = ?3,
                 meaning = ?4,
                 literal_translation = ?5,
                 register = ?6,
                 notes = ?7,
                 example_source = ?8,
                 example_translation = ?9,
                 updated_at = ?10
             WHERE id = ?11",
            params![
                trimmed_phrase,
                &normalized,
                context_sentence,
                update.meaning.trim(),
                literal_translation,
                &register,
                notes,
                example_source,
                example_translation,
                now.to_rfc3339(),
                &id_str,
            ],
        )
        .map_err(map_db_err)?;

        drop(conn);
        self.get_card(update.id)?
            .ok_or_else(|| CoreError::NotFound(format!("card {id_str}")))
    }

    fn delete_card(&self, id: CardId) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;
        let affected = conn
            .execute(
                "DELETE FROM flashcards WHERE id = ?1",
                params![id.to_string()],
            )
            .map_err(map_db_err)?;

        if affected == 0 {
            return Err(CoreError::NotFound(format!("card {id}")));
        }
        Ok(())
    }

    fn list_cards(
        &self,
        source_lang: Option<&LanguageCode>,
        search_query: Option<&str>,
    ) -> Result<Vec<Flashcard>, CoreError> {
        let conn = self.lock_conn()?;
        let lang_filter = source_lang.map(LanguageCode::as_str);
        let search_pattern = search_query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", escape_like_pattern(&s.to_lowercase())));

        let mut stmt = conn
            .prepare_cached(&format!(
                "SELECT {FLASHCARD_COLUMNS} FROM flashcards
                 WHERE (?1 IS NULL OR source_lang = ?1)
                   AND (?2 IS NULL
                        OR normalized_phrase LIKE ?2 ESCAPE '\\'
                        OR lower(phrase) LIKE ?2 ESCAPE '\\'
                        OR lower(meaning) LIKE ?2 ESCAPE '\\'
                        OR lower(COALESCE(notes, '')) LIKE ?2 ESCAPE '\\')
                 ORDER BY created_at DESC"
            ))
            .map_err(map_db_err)?;

        let rows = stmt
            .query_map(params![lang_filter, search_pattern], row_to_flashcard)
            .map_err(map_db_err)?;

        let mut cards = Vec::new();
        for row in rows {
            cards.push(row.map_err(map_db_err)??);
        }
        Ok(cards)
    }

    fn list_due_cards(
        &self,
        now: DateTime<Utc>,
        source_lang: Option<&LanguageCode>,
        limit: usize,
    ) -> Result<Vec<Flashcard>, CoreError> {
        let conn = self.lock_conn()?;
        let lang_filter = source_lang.map(LanguageCode::as_str);
        let limit_i64 = i64::try_from(limit).unwrap_or(50);

        let mut stmt = conn
            .prepare_cached(&format!(
                "SELECT {FLASHCARD_COLUMNS} FROM flashcards
                 WHERE srs_due <= ?1
                   AND (?2 IS NULL OR source_lang = ?2)
                 ORDER BY srs_due ASC
                 LIMIT ?3"
            ))
            .map_err(map_db_err)?;

        let rows = stmt
            .query_map(
                params![now.to_rfc3339(), lang_filter, limit_i64],
                row_to_flashcard,
            )
            .map_err(map_db_err)?;

        let mut cards = Vec::new();
        for row in rows {
            cards.push(row.map_err(map_db_err)??);
        }
        Ok(cards)
    }

    fn count_due_cards(&self, now: DateTime<Utc>) -> Result<u64, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached("SELECT COUNT(*) FROM flashcards WHERE srs_due <= ?1")
            .map_err(map_db_err)?;
        let count: i64 = stmt
            .query_row(params![now.to_rfc3339()], |row| row.get(0))
            .map_err(map_db_err)?;

        Ok(u64::try_from(count).unwrap_or(0))
    }

    fn record_review(
        &self,
        card_id: CardId,
        next_srs: &SrsState,
        record: &ReviewRecord,
        now: DateTime<Utc>,
    ) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_db_err)?;

        let updated = tx
            .execute(
                "UPDATE flashcards
                 SET srs_due = ?1,
                     srs_stability = ?2,
                     srs_difficulty = ?3,
                     srs_elapsed_days = ?4,
                     srs_scheduled_days = ?5,
                     srs_reps = ?6,
                     srs_lapses = ?7,
                     srs_state = ?8,
                     srs_last_review = ?9,
                     updated_at = ?10
                 WHERE id = ?11",
                params![
                    next_srs.due.to_rfc3339(),
                    next_srs.stability,
                    next_srs.difficulty,
                    next_srs.elapsed_days,
                    next_srs.scheduled_days,
                    next_srs.reps,
                    next_srs.lapses,
                    next_srs.state.as_i32(),
                    next_srs.last_review.map(|dt| dt.to_rfc3339()),
                    now.to_rfc3339(),
                    card_id.to_string(),
                ],
            )
            .map_err(map_db_err)?;

        if updated == 0 {
            return Err(CoreError::NotFound(format!("card {card_id}")));
        }

        tx.execute(
            "INSERT INTO review_logs (
                 id, card_id, rating, elapsed_days, scheduled_days, previous_state, reviewed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.id.to_string(),
                record.card_id.to_string(),
                record.rating.as_i32(),
                record.elapsed_days,
                record.scheduled_days,
                record.previous_state.as_i32(),
                record.reviewed_at.to_rfc3339(),
            ],
        )
        .map_err(map_db_err)?;

        tx.commit().map_err(map_db_err)?;
        Ok(())
    }

    fn study_stats(&self, now: DateTime<Utc>) -> Result<StudyStats, CoreError> {
        let conn = self.lock_conn()?;
        let now_rfc = now.to_rfc3339();
        let start_of_day = Utc
            .from_utc_datetime(&now.date_naive().and_hms_opt(0, 0, 0).unwrap_or_default())
            .to_rfc3339();

        let mut card_stmt = conn
            .prepare_cached(
                "SELECT
                     COUNT(*),
                     COALESCE(SUM(CASE WHEN srs_due <= ?1 THEN 1 ELSE 0 END), 0),
                     COALESCE(SUM(CASE WHEN srs_state = 0 THEN 1 ELSE 0 END), 0),
                     COALESCE(SUM(CASE WHEN srs_state = 2 AND srs_stability >= 21.0 THEN 1 ELSE 0 END), 0)
                 FROM flashcards",
            )
            .map_err(map_db_err)?;
        let (total_cards, due_now, new_cards, mastered_cards): (i64, i64, i64, i64) = card_stmt
            .query_row(params![&now_rfc], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .map_err(map_db_err)?;

        let mut rev_stmt = conn
            .prepare_cached("SELECT COUNT(*) FROM review_logs WHERE reviewed_at >= ?1")
            .map_err(map_db_err)?;
        let reviewed_today: i64 = rev_stmt
            .query_row(params![&start_of_day], |row| row.get(0))
            .map_err(map_db_err)?;

        Ok(StudyStats {
            total_cards: u64::try_from(total_cards).unwrap_or(0),
            due_now: u64::try_from(due_now).unwrap_or(0),
            reviewed_today: u64::try_from(reviewed_today).unwrap_or(0),
            new_cards: u64::try_from(new_cards).unwrap_or(0),
            mastered_cards: u64::try_from(mastered_cards).unwrap_or(0),
        })
    }

    fn load_settings(&self) -> Result<AppSettings, CoreError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare_cached("SELECT settings_json FROM app_settings WHERE key = ?1")
            .map_err(map_db_err)?;
        let json: Option<String> = stmt
            .query_row(params![SETTINGS_KEY], |row| row.get(0))
            .optional()
            .map_err(map_db_err)?;

        match json {
            Some(raw) => {
                let mut settings: AppSettings = serde_json::from_str(&raw)
                    .map_err(|err| CoreError::Storage(format!("corrupt settings JSON: {err}")))?;
                settings.groq_model = clair_core::normalize_groq_model(&settings.groq_model);
                Ok(settings)
            }
            None => Ok(AppSettings::default()),
        }
    }

    fn save_settings(&self, settings: &AppSettings) -> Result<(), CoreError> {
        let conn = self.lock_conn()?;
        let json = serde_json::to_string(settings)
            .map_err(|err| CoreError::Storage(format!("failed to serialize settings: {err}")))?;

        conn.execute(
            "INSERT INTO app_settings (key, settings_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                 settings_json = excluded.settings_json,
                 updated_at = excluded.updated_at",
            params![SETTINGS_KEY, &json, Utc::now().to_rfc3339()],
        )
        .map_err(map_db_err)?;
        Ok(())
    }

    fn import_cards(
        &self,
        cards: &[Flashcard],
        overwrite_existing: bool,
    ) -> Result<ImportSummary, CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_db_err)?;
        let mut summary = ImportSummary {
            total_in_file: u64::try_from(cards.len()).unwrap_or(0),
            ..ImportSummary::default()
        };

        for card in cards {
            match import_single_card(&tx, card, overwrite_existing)? {
                ImportOutcome::Imported => summary.imported += 1,
                ImportOutcome::Updated => summary.updated += 1,
                ImportOutcome::Skipped => summary.skipped += 1,
            }
        }

        tx.commit().map_err(map_db_err)?;
        Ok(summary)
    }

    fn reset_all_data(&self) -> Result<(), CoreError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(map_db_err)?;
        tx.execute_batch(
            "DELETE FROM review_logs;
             DELETE FROM flashcards;
             DELETE FROM lookup_cache;
             DELETE FROM lookup_history;
             DELETE FROM followup_chats;",
        )
        .map_err(map_db_err)?;
        tx.commit().map_err(map_db_err)?;
        Ok(())
    }
}

enum ImportOutcome {
    Imported,
    Updated,
    Skipped,
}

fn import_single_card(
    tx: &rusqlite::Transaction<'_>,
    card: &Flashcard,
    overwrite_existing: bool,
) -> Result<ImportOutcome, CoreError> {
    let phrase = card.phrase.trim();
    if phrase.is_empty() {
        return Err(CoreError::EmptySelection);
    }
    let normalized = normalize_phrase(phrase);
    let existing_id: Option<String> = tx
        .query_row(
            "SELECT id FROM flashcards WHERE source_lang = ?1 AND normalized_phrase = ?2",
            params![card.source_lang.as_str(), &normalized],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_db_err)?;

    if let Some(target_id) = existing_id {
        if !overwrite_existing {
            return Ok(ImportOutcome::Skipped);
        }
        update_imported_card(tx, &target_id, card, phrase, &normalized)?;
        return Ok(ImportOutcome::Updated);
    }

    insert_imported_card(tx, card, phrase, &normalized)?;
    Ok(ImportOutcome::Imported)
}

fn update_imported_card(
    tx: &rusqlite::Transaction<'_>,
    target_id: &str,
    card: &Flashcard,
    phrase: &str,
    normalized: &str,
) -> Result<(), CoreError> {
    let register = serialize_register(card.register)?;
    let (example_source, example_translation) = match &card.example {
        Some(ex) => (Some(ex.source.as_str()), Some(ex.translation.as_str())),
        None => (None, None),
    };
    tx.execute(
        "UPDATE flashcards
         SET target_lang = ?1, phrase = ?2, normalized_phrase = ?3,
             context_sentence = ?4, meaning = ?5, literal_translation = ?6,
             register = ?7, notes = ?8, example_source = ?9, example_translation = ?10,
             srs_due = ?11, srs_stability = ?12, srs_difficulty = ?13,
             srs_elapsed_days = ?14, srs_scheduled_days = ?15, srs_reps = ?16,
             srs_lapses = ?17, srs_state = ?18, srs_last_review = ?19, updated_at = ?20
         WHERE id = ?21",
        params![
            card.target_lang.as_str(),
            phrase,
            normalized,
            clean_opt(card.context_sentence.as_deref()),
            card.meaning.trim(),
            clean_opt(card.literal_translation.as_deref()),
            &register,
            clean_opt(card.notes.as_deref()),
            example_source,
            example_translation,
            card.srs.due.to_rfc3339(),
            card.srs.stability,
            card.srs.difficulty,
            card.srs.elapsed_days,
            card.srs.scheduled_days,
            card.srs.reps,
            card.srs.lapses,
            card.srs.state.as_i32(),
            card.srs.last_review.map(|dt| dt.to_rfc3339()),
            card.updated_at.to_rfc3339(),
            target_id,
        ],
    )
    .map_err(map_db_err)?;
    Ok(())
}

fn insert_imported_card(
    tx: &rusqlite::Transaction<'_>,
    card: &Flashcard,
    phrase: &str,
    normalized: &str,
) -> Result<(), CoreError> {
    let id_in_use: Option<String> = tx
        .query_row(
            "SELECT id FROM flashcards WHERE id = ?1",
            params![card.id.to_string()],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_db_err)?;
    let insert_id = if id_in_use.is_some() {
        CardId::new()
    } else {
        card.id
    };
    let register = serialize_register(card.register)?;
    let (example_source, example_translation) = match &card.example {
        Some(ex) => (Some(ex.source.as_str()), Some(ex.translation.as_str())),
        None => (None, None),
    };
    tx.execute(
        "INSERT INTO flashcards (
             id, source_lang, target_lang, phrase, normalized_phrase, context_sentence,
             meaning, literal_translation, register, notes, example_source, example_translation,
             srs_due, srs_stability, srs_difficulty, srs_elapsed_days, srs_scheduled_days,
             srs_reps, srs_lapses, srs_state, srs_last_review, created_at, updated_at
         ) VALUES (
             ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
             ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23
         )",
        params![
            insert_id.to_string(),
            card.source_lang.as_str(),
            card.target_lang.as_str(),
            phrase,
            normalized,
            clean_opt(card.context_sentence.as_deref()),
            card.meaning.trim(),
            clean_opt(card.literal_translation.as_deref()),
            &register,
            clean_opt(card.notes.as_deref()),
            example_source,
            example_translation,
            card.srs.due.to_rfc3339(),
            card.srs.stability,
            card.srs.difficulty,
            card.srs.elapsed_days,
            card.srs.scheduled_days,
            card.srs.reps,
            card.srs.lapses,
            card.srs.state.as_i32(),
            card.srs.last_review.map(|dt| dt.to_rfc3339()),
            card.created_at.to_rfc3339(),
            card.updated_at.to_rfc3339(),
        ],
    )
    .map_err(map_db_err)?;
    Ok(())
}

fn prune_lookup_tables(
    tx: &rusqlite::Transaction<'_>,
    max_cache_rows: usize,
    max_history_rows: usize,
) -> Result<(), CoreError> {
    let cache_limit = i64::try_from(max_cache_rows).unwrap_or(2_000);
    let history_limit = i64::try_from(max_history_rows).unwrap_or(1_000);

    tx.execute(
        "DELETE FROM lookup_cache
         WHERE rowid IN (
             SELECT rowid FROM lookup_cache
             ORDER BY updated_at DESC, rowid DESC
             LIMIT -1 OFFSET ?1
         )",
        params![cache_limit],
    )
    .map_err(map_db_err)?;

    tx.execute(
        "DELETE FROM lookup_history
         WHERE id IN (
             SELECT id FROM lookup_history
             ORDER BY created_at DESC, id DESC
             LIMIT -1 OFFSET ?1
         )",
        params![history_limit],
    )
    .map_err(map_db_err)?;

    Ok(())
}

const FLASHCARD_COLUMNS: &str = "
    id, source_lang, target_lang, phrase, normalized_phrase, context_sentence,
    meaning, literal_translation, register, notes, example_source, example_translation,
    srs_due, srs_stability, srs_difficulty, srs_elapsed_days, srs_scheduled_days,
    srs_reps, srs_lapses, srs_state, srs_last_review, created_at, updated_at
";

fn row_to_flashcard(row: &Row<'_>) -> rusqlite::Result<Result<Flashcard, CoreError>> {
    let id_str: String = row.get(0)?;
    let source_lang_str: String = row.get(1)?;
    let target_lang_str: String = row.get(2)?;
    let phrase: String = row.get(3)?;
    let normalized_phrase: String = row.get(4)?;
    let context_sentence: Option<String> = row.get(5)?;
    let meaning: String = row.get(6)?;
    let literal_translation: Option<String> = row.get(7)?;
    let register_str: String = row.get(8)?;
    let notes: Option<String> = row.get(9)?;
    let example_source: Option<String> = row.get(10)?;
    let example_translation: Option<String> = row.get(11)?;
    let srs_due_str: String = row.get(12)?;
    let srs_stability: f64 = row.get(13)?;
    let srs_difficulty: f64 = row.get(14)?;
    let srs_elapsed_days: i64 = row.get(15)?;
    let srs_scheduled_days: i64 = row.get(16)?;
    let srs_reps: i32 = row.get(17)?;
    let srs_lapses: i32 = row.get(18)?;
    let srs_state_i32: i32 = row.get(19)?;
    let srs_last_review_str: Option<String> = row.get(20)?;
    let created_at_str: String = row.get(21)?;
    let updated_at_str: String = row.get(22)?;

    let parsed = (|| -> Result<Flashcard, CoreError> {
        let id = CardId::parse(&id_str)?;
        let source_lang = LanguageCode::new(&source_lang_str)?;
        let target_lang = LanguageCode::new(&target_lang_str)?;
        let register = deserialize_register(&register_str)?;
        let state = CardState::from_i32(srs_state_i32).ok_or_else(|| {
            CoreError::Storage(format!("unknown card state integer: {srs_state_i32}"))
        })?;
        let example = match (example_source, example_translation) {
            (Some(source), Some(translation)) => Some(ExampleSentence {
                source,
                translation,
            }),
            _ => None,
        };

        Ok(Flashcard {
            id,
            source_lang,
            target_lang,
            phrase,
            normalized_phrase,
            context_sentence,
            meaning,
            literal_translation,
            register,
            notes,
            example,
            srs: SrsState {
                due: parse_utc(&srs_due_str)?,
                stability: srs_stability,
                difficulty: srs_difficulty,
                elapsed_days: srs_elapsed_days,
                scheduled_days: srs_scheduled_days,
                reps: srs_reps,
                lapses: srs_lapses,
                state,
                last_review: srs_last_review_str.as_deref().map(parse_utc).transpose()?,
            },
            created_at: parse_utc(&created_at_str)?,
            updated_at: parse_utc(&updated_at_str)?,
        })
    })();

    Ok(parsed)
}

fn row_to_history_entry(row: &Row<'_>) -> rusqlite::Result<Result<LookupHistoryEntry, CoreError>> {
    let id: i64 = row.get(0)?;
    let source_lang_str: String = row.get(1)?;
    let target_lang_str: String = row.get(2)?;
    let phrase: String = row.get(3)?;
    let normalized_phrase: String = row.get(4)?;
    let context: Option<String> = row.get(5)?;
    let explanation_json: String = row.get(6)?;
    let created_at_str: String = row.get(7)?;

    let parsed = (|| -> Result<LookupHistoryEntry, CoreError> {
        Ok(LookupHistoryEntry {
            id,
            source_lang: LanguageCode::new(&source_lang_str)?,
            target_lang: LanguageCode::new(&target_lang_str)?,
            phrase,
            normalized_phrase,
            context,
            explanation: deserialize_explanation(&explanation_json)?,
            created_at: parse_utc(&created_at_str)?,
        })
    })();

    Ok(parsed)
}

fn row_to_followup_chat(row: &Row<'_>) -> rusqlite::Result<Result<SavedFollowUpChat, CoreError>> {
    let id: String = row.get(0)?;
    let source_lang_str: String = row.get(1)?;
    let target_lang_str: String = row.get(2)?;
    let phrase: String = row.get(3)?;
    let normalized_phrase: String = row.get(4)?;
    let context: Option<String> = row.get(5)?;
    let explanation_json: String = row.get(6)?;
    let messages_json: String = row.get(7)?;
    let created_at_str: String = row.get(8)?;
    let updated_at_str: String = row.get(9)?;

    let parsed = (|| -> Result<SavedFollowUpChat, CoreError> {
        let messages: Vec<FollowUpMessage> =
            serde_json::from_str(&messages_json).map_err(|err| {
                CoreError::Storage(format!("corrupt follow-up messages JSON in SQLite: {err}"))
            })?;
        Ok(SavedFollowUpChat {
            id,
            source_lang: LanguageCode::new(&source_lang_str)?,
            target_lang: LanguageCode::new(&target_lang_str)?,
            phrase,
            normalized_phrase,
            context,
            explanation: deserialize_explanation(&explanation_json)?,
            messages,
            created_at: parse_utc(&created_at_str)?,
            updated_at: parse_utc(&updated_at_str)?,
        })
    })();

    Ok(parsed)
}

fn parse_utc(raw: &str) -> Result<DateTime<Utc>, CoreError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| CoreError::Storage(format!("invalid RFC3339 timestamp '{raw}': {err}")))
}

fn deserialize_explanation(raw: &str) -> Result<Explanation, CoreError> {
    serde_json::from_str(raw)
        .map_err(|err| CoreError::Storage(format!("corrupt explanation JSON in SQLite: {err}")))
}

fn serialize_register(register: Register) -> Result<String, CoreError> {
    serde_json::to_string(&register)
        .map(|s| s.trim_matches('"').to_owned())
        .map_err(|err| CoreError::Storage(format!("failed to serialize register: {err}")))
}

fn deserialize_register(raw: &str) -> Result<Register, CoreError> {
    serde_json::from_str(&format!("\"{raw}\""))
        .map_err(|err| CoreError::Storage(format!("unknown register '{raw}': {err}")))
}

fn clean_opt(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

fn escape_like_pattern(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

#[allow(clippy::needless_pass_by_value)]
fn map_db_err(err: rusqlite::Error) -> CoreError {
    CoreError::Storage(err.to_string())
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use clair_core::{
        FsrsScheduler, IdiomNote, NewFlashcard, ReviewRating, Scheduler, normalize_phrase,
    };

    use super::*;

    fn sample_explanation() -> Explanation {
        Explanation {
            detected_language: Some(LanguageCode::french()),
            meaning: "To stand someone up".to_owned(),
            literal_translation: Some("To put down a rabbit".to_owned()),
            idioms: vec![IdiomNote {
                expression: "poser un lapin".to_owned(),
                literal: "to put down a rabbit".to_owned(),
                meaning: "to stand someone up".to_owned(),
            }],
            register: Register::Casual,
            grammar_notes: vec![
                "Often takes an indirect pronoun: il m'a posé un lapin.".to_owned(),
            ],
            corrected_sentence: None,
            corrections: vec![],
            examples: vec![ExampleSentence {
                source: "Elle m'a posé un lapin !".to_owned(),
                translation: "She stood me up!".to_owned(),
            }],
        }
    }

    fn sample_draft(phrase: &str, lang: LanguageCode) -> NewFlashcard {
        NewFlashcard {
            source_lang: lang,
            target_lang: LanguageCode::english(),
            phrase: phrase.to_owned(),
            context_sentence: Some("Hier soir au café.".to_owned()),
            meaning: "To stand someone up".to_owned(),
            literal_translation: Some("To put down a rabbit".to_owned()),
            register: Register::Casual,
            notes: Some("Very common in spoken French".to_owned()),
            example: Some(ExampleSentence {
                source: "Il m'a posé un lapin.".to_owned(),
                translation: "He stood me up.".to_owned(),
            }),
        }
    }

    #[test]
    fn cache_and_history_roundtrip_and_refresh() {
        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let fr = LanguageCode::french();
        let en = LanguageCode::english();
        let norm = normalize_phrase("Poser un lapin");
        let t0 = Utc::now();

        assert_eq!(
            storage
                .get_cached_explanation(&norm, &fr, &en)
                .expect("cache lookup"),
            None
        );

        let exp = sample_explanation();
        storage
            .put_cached_explanation(&NewLookupRecord {
                phrase: "Poser un lapin",
                normalized_phrase: &norm,
                source_lang: &fr,
                target_lang: &en,
                context: Some("Tu m'as posé un lapin !"),
                explanation: &exp,
                now: t0,
            })
            .expect("insert cache");

        assert_eq!(
            storage
                .get_cached_explanation(&norm, &fr, &en)
                .expect("cache hit"),
            Some(exp.clone())
        );

        let history = storage.list_history(10).expect("list history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].phrase, "Poser un lapin");
        assert_eq!(history[0].explanation, exp);

        storage.clear_history().expect("clear history");
        assert_eq!(storage.list_history(10).expect("empty history").len(), 0);
    }

    #[test]
    fn flashcards_detect_duplicates_per_language_and_schedule_reviews() {
        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let scheduler = FsrsScheduler::new();
        let t0 = DateTime::parse_from_rfc3339("2026-12-11T10:00:00Z")
            .expect("valid time")
            .with_timezone(&Utc);

        let card =
            Flashcard::from_draft(sample_draft("Poser un lapin", LanguageCode::french()), t0)
                .expect("draft");
        storage.insert_card(&card).expect("insert card");

        // Same phrase in French (different capitalization/spacing) must be rejected as duplicate.
        let dup = Flashcard::from_draft(
            sample_draft("  POSER   un  lapin ", LanguageCode::french()),
            t0,
        )
        .expect("dup draft");
        assert!(matches!(
            storage.insert_card(&dup),
            Err(CoreError::DuplicateCard { existing_id }) if existing_id == card.id.to_string()
        ));

        // Same phrase in a DIFFERENT language is allowed (multi-language schema!).
        let es_card = Flashcard::from_draft(
            sample_draft("Poser un lapin", LanguageCode::new("es").expect("es")),
            t0,
        )
        .expect("es draft");
        storage.insert_card(&es_card).expect("insert es card");

        assert_eq!(storage.count_due_cards(t0).expect("due count"), 2);

        // Review French card as Easy -> due date moves into the future & stats increment.
        let outcome = scheduler.schedule(card.id, &card.srs, ReviewRating::Easy, t0);
        storage
            .record_review(card.id, &outcome.next_srs, &outcome.review_record, t0)
            .expect("record review");

        assert_eq!(storage.count_due_cards(t0).expect("due after review"), 1);
        let stats = storage.study_stats(t0).expect("stats");
        assert_eq!(stats.total_cards, 2);
        assert_eq!(stats.due_now, 1);
        assert_eq!(stats.reviewed_today, 1);

        // Fast-forward past the next due date -> card becomes due again.
        let future = outcome.next_srs.due + Duration::seconds(1);
        assert_eq!(storage.count_due_cards(future).expect("future due"), 2);
    }

    #[test]
    fn settings_and_exports_work_end_to_end() {
        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let defaults = storage.load_settings().expect("default settings");
        assert_eq!(defaults, AppSettings::default());

        let mut custom = defaults;
        custom.hotkey = "Alt+Shift+D".to_owned();
        custom.daily_reminder_enabled = true;
        storage.save_settings(&custom).expect("save settings");
        assert_eq!(storage.load_settings().expect("reload settings"), custom);

        let now = Utc::now();
        let card = Flashcard::from_draft(
            sample_draft("Ça marche, \"ouais\"", LanguageCode::french()),
            now,
        )
        .expect("draft");
        storage.insert_card(&card).expect("insert card");

        let json = export::export_json(&storage, now).expect("export json");
        assert!(json.contains("Ça marche"));

        let csv = export::export_anki_csv(&storage).expect("export csv");
        assert!(csv.starts_with("Front,Back,Literal,Context,Example,Tags\n"));
        // Commas and quotes must be RFC-4180 escaped!
        assert!(csv.contains("\"Ça marche, \"\"ouais\"\"\""));
        assert!(csv.contains("lang::fr register::casual"));
    }

    #[test]
    fn search_escapes_wildcards_matches_french_accents_and_update_trims_optionals() {
        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let now = Utc::now();

        let card = Flashcard::from_draft(
            sample_draft("À l'école, ça va", LanguageCode::french()),
            now,
        )
        .expect("draft");
        storage.insert_card(&card).expect("insert");

        // Unicode uppercase French accent search matches normalized_phrase cleanly.
        let accented = storage
            .list_cards(None, Some("ÉCOLE"))
            .expect("accented search");
        assert_eq!(accented.len(), 1);
        assert_eq!(accented[0].id, card.id);

        // Literal LIKE wildcards (`%`, `_`) must NOT match unrelated cards.
        let wildcard = storage
            .list_cards(None, Some("100%"))
            .expect("wildcard search");
        assert_eq!(wildcard.len(), 0);

        // update_card normalizes whitespace-only optional fields to None.
        let updated = storage
            .update_card(
                &UpdateFlashcard {
                    id: card.id,
                    phrase: "  À l'école  ".to_owned(),
                    context_sentence: Some("   ".to_owned()),
                    meaning: "  At school  ".to_owned(),
                    literal_translation: Some("   ".to_owned()),
                    register: Register::Neutral,
                    notes: Some(String::new()),
                    example: None,
                },
                now,
            )
            .expect("update");
        assert_eq!(updated.phrase, "À l'école");
        assert_eq!(updated.meaning, "At school");
        assert_eq!(updated.context_sentence, None);
        assert_eq!(updated.literal_translation, None);
        assert_eq!(updated.notes, None);
    }

    #[test]
    fn followup_chats_save_update_delete_and_stay_isolated_from_lookup_history() {
        use clair_core::ChatRole;

        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let fr = LanguageCode::french();
        let en = LanguageCode::english();
        let norm = normalize_phrase("Poser un lapin");
        let t0 = DateTime::parse_from_rfc3339("2026-12-25T10:00:00Z")
            .expect("t0")
            .with_timezone(&Utc);
        let t1 = t0 + Duration::minutes(5);
        let exp = sample_explanation();

        storage
            .put_cached_explanation(&NewLookupRecord {
                phrase: "Poser un lapin",
                normalized_phrase: &norm,
                source_lang: &fr,
                target_lang: &en,
                context: None,
                explanation: &exp,
                now: t0,
            })
            .expect("seed history");

        let chat = SavedFollowUpChat {
            id: "chat-1".to_owned(),
            source_lang: fr.clone(),
            target_lang: en.clone(),
            phrase: "Poser un lapin".to_owned(),
            normalized_phrase: norm.clone(),
            context: None,
            explanation: exp.clone(),
            messages: vec![
                FollowUpMessage {
                    role: ChatRole::User,
                    content: "Why 'posé' instead of 'mis'?".to_owned(),
                },
                FollowUpMessage {
                    role: ChatRole::Assistant,
                    content: "`Poser` emphasizes placing something down and leaving it there."
                        .to_owned(),
                },
            ],
            created_at: t0,
            updated_at: t0,
        };

        let saved = storage.save_followup_chat(&chat).expect("save chat");
        assert_eq!(saved.created_at, t0);
        assert_eq!(storage.list_history(10).expect("history").len(), 1);
        assert_eq!(storage.list_followup_chats(10).expect("chats").len(), 1);

        // Updating the same chat id preserves `created_at` and updates messages + `updated_at`.
        let mut updated_chat = chat.clone();
        updated_chat.messages.push(FollowUpMessage {
            role: ChatRole::User,
            content: "Is it rude?".to_owned(),
        });
        updated_chat.messages.push(FollowUpMessage {
            role: ChatRole::Assistant,
            content: "Yes, standing someone up is definitely inconsiderate.".to_owned(),
        });
        updated_chat.created_at = t1;
        updated_chat.updated_at = t1;

        let re_saved = storage
            .save_followup_chat(&updated_chat)
            .expect("update chat");
        assert_eq!(re_saved.created_at, t0);
        assert_eq!(re_saved.updated_at, t1);
        assert_eq!(re_saved.messages.len(), 4);

        // Clearing lookup history must NOT touch saved follow-up chats.
        storage.clear_history().expect("clear history");
        assert_eq!(storage.list_history(10).expect("empty history").len(), 0);
        assert_eq!(
            storage.list_followup_chats(10).expect("chats intact").len(),
            1
        );

        // Delete missing chat returns NotFound; deleting existing removes it.
        assert!(matches!(
            storage.delete_followup_chat("missing"),
            Err(CoreError::NotFound(_))
        ));
        storage
            .delete_followup_chat("chat-1")
            .expect("delete chat-1");
        assert_eq!(
            storage.list_followup_chats(10).expect("empty chats").len(),
            0
        );

        // clear_followup_chats works cleanly.
        storage.save_followup_chat(&chat).expect("re-insert");
        storage.clear_followup_chats().expect("clear chats");
        assert_eq!(storage.list_followup_chats(10).expect("cleared").len(), 0);
    }

    #[test]
    fn json_backup_export_and_restore_preserves_fsrs_state_and_handles_duplicates() {
        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let scheduler = FsrsScheduler::new();
        let t0 = DateTime::parse_from_rfc3339("2026-12-01T09:00:00Z")
            .expect("t0")
            .with_timezone(&Utc);

        let card =
            Flashcard::from_draft(sample_draft("Poser un lapin", LanguageCode::french()), t0)
                .expect("draft");
        storage.insert_card(&card).expect("insert");
        let outcome = scheduler.schedule(card.id, &card.srs, ReviewRating::Good, t0);
        storage
            .record_review(card.id, &outcome.next_srs, &outcome.review_record, t0)
            .expect("review");
        let original = storage
            .get_card(card.id)
            .expect("get")
            .expect("card exists");

        // Export JSON backup, wipe database completely, then restore and assert exact SRS fidelity.
        let backup_json = export::export_json(&storage, t0).expect("export");
        storage.reset_all_data().expect("reset");
        assert_eq!(storage.list_cards(None, None).expect("empty").len(), 0);

        let parsed = export::parse_import_json(&backup_json).expect("parse backup");
        let summary = storage
            .import_cards(&parsed.cards, false)
            .expect("restore cards");
        assert_eq!(summary.imported, 1);
        assert_eq!(summary.updated, 0);
        assert_eq!(summary.skipped, 0);

        let restored = storage
            .get_card(original.id)
            .expect("get restored")
            .expect("restored exists");
        assert_eq!(restored.phrase, original.phrase);
        assert_eq!(restored.meaning, original.meaning);
        assert_eq!(restored.srs, original.srs);

        // Re-importing with overwrite=false skips duplicates.
        let skipped = storage
            .import_cards(&parsed.cards, false)
            .expect("skip duplicates");
        assert_eq!(skipped.skipped, 1);
        assert_eq!(skipped.imported, 0);

        // Re-importing with overwrite=true updates existing card preserving ID.
        let mut modified = parsed.cards;
        modified[0].meaning = "Updated meaning".to_owned();
        let updated = storage
            .import_cards(&modified, true)
            .expect("overwrite duplicate");
        assert_eq!(updated.updated, 1);
        assert_eq!(
            storage
                .get_card(original.id)
                .expect("get updated")
                .expect("exists")
                .meaning,
            "Updated meaning"
        );
    }

    #[test]
    fn prune_lookup_tables_caps_cache_and_history_to_newest_rows() {
        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let fr = LanguageCode::french();
        let en = LanguageCode::english();
        let exp = sample_explanation();
        let base = DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
            .expect("base")
            .with_timezone(&Utc);

        for i in 0..5 {
            let phrase = format!("phrase-{i}");
            storage
                .put_cached_explanation(&NewLookupRecord {
                    phrase: &phrase,
                    normalized_phrase: &phrase,
                    source_lang: &fr,
                    target_lang: &en,
                    context: None,
                    explanation: &exp,
                    now: base + Duration::seconds(i),
                })
                .expect("insert lookup");
        }

        let mut conn = storage.lock_conn().expect("lock");
        let tx = conn.transaction().expect("tx");
        prune_lookup_tables(&tx, 2, 3).expect("prune");
        tx.commit().expect("commit");
        drop(conn);

        assert!(
            storage
                .get_cached_explanation("phrase-0", &fr, &en)
                .expect("check 0")
                .is_none()
        );
        assert!(
            storage
                .get_cached_explanation("phrase-4", &fr, &en)
                .expect("check 4")
                .is_some()
        );
        let history = storage.list_history(10).expect("history");
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].phrase, "phrase-4");
        assert_eq!(history[2].phrase, "phrase-2");
    }

    #[test]
    fn parse_import_json_rejects_bad_schema_and_empty_fields() {
        assert!(export::parse_import_json("not json").is_err());
        assert!(
            export::parse_import_json(
                r#"{"exported_at":"2026-12-01T00:00:00Z","schema_version":99,"cards":[]}"#
            )
            .is_err()
        );
    }

    #[test]
    fn reset_all_data_clears_user_content_and_preserves_settings() {
        let storage = SqliteStorage::open_in_memory().expect("in-memory DB");
        let custom = AppSettings {
            hotkey: "Alt+Shift+Z".to_owned(),
            ..AppSettings::default()
        };
        storage.save_settings(&custom).expect("save settings");

        let now = Utc::now();
        let card =
            Flashcard::from_draft(sample_draft("Ça va", LanguageCode::french()), now).expect("c");
        storage.insert_card(&card).expect("insert card");
        let fr = LanguageCode::french();
        let en = LanguageCode::english();
        storage
            .put_cached_explanation(&NewLookupRecord {
                phrase: "Ça va",
                normalized_phrase: "ça va",
                source_lang: &fr,
                target_lang: &en,
                context: None,
                explanation: &sample_explanation(),
                now,
            })
            .expect("seed cache");

        storage.reset_all_data().expect("reset");
        assert_eq!(storage.list_cards(None, None).expect("cards").len(), 0);
        assert_eq!(storage.list_history(10).expect("history").len(), 0);
        assert_eq!(
            storage
                .get_cached_explanation("ça va", &fr, &en)
                .expect("cache"),
            None
        );
        assert_eq!(storage.load_settings().expect("settings"), custom);
    }
}
