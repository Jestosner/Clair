-- Clair SQLite schema v1: multi-language flashcards, FSRS memory, review logs,
-- lookup cache, lookup history, and settings.

CREATE TABLE IF NOT EXISTS flashcards (
    id                  TEXT PRIMARY KEY,
    source_lang         TEXT NOT NULL,
    target_lang         TEXT NOT NULL,
    phrase              TEXT NOT NULL,
    normalized_phrase   TEXT NOT NULL,
    context_sentence    TEXT,
    meaning             TEXT NOT NULL,
    literal_translation TEXT,
    register            TEXT NOT NULL,
    notes               TEXT,
    example_source      TEXT,
    example_translation TEXT,
    srs_due             TEXT NOT NULL,
    srs_stability       REAL NOT NULL,
    srs_difficulty      REAL NOT NULL,
    srs_elapsed_days    INTEGER NOT NULL,
    srs_scheduled_days  INTEGER NOT NULL,
    srs_reps            INTEGER NOT NULL,
    srs_lapses          INTEGER NOT NULL,
    srs_state           INTEGER NOT NULL,
    srs_last_review     TEXT,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL,
    UNIQUE (source_lang, normalized_phrase)
);

CREATE INDEX IF NOT EXISTS idx_flashcards_due
    ON flashcards (srs_due ASC);

CREATE INDEX IF NOT EXISTS idx_flashcards_lang_due
    ON flashcards (source_lang, srs_due ASC);

CREATE TABLE IF NOT EXISTS review_logs (
    id              TEXT PRIMARY KEY,
    card_id         TEXT NOT NULL,
    rating          INTEGER NOT NULL,
    elapsed_days    INTEGER NOT NULL,
    scheduled_days  INTEGER NOT NULL,
    previous_state  INTEGER NOT NULL,
    reviewed_at     TEXT NOT NULL,
    FOREIGN KEY (card_id) REFERENCES flashcards(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_review_logs_reviewed_at
    ON review_logs (reviewed_at DESC);

CREATE TABLE IF NOT EXISTS lookup_cache (
    source_lang       TEXT NOT NULL,
    target_lang       TEXT NOT NULL,
    normalized_phrase TEXT NOT NULL,
    explanation_json  TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    PRIMARY KEY (source_lang, target_lang, normalized_phrase)
);

CREATE TABLE IF NOT EXISTS lookup_history (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    source_lang       TEXT NOT NULL,
    target_lang       TEXT NOT NULL,
    phrase            TEXT NOT NULL,
    normalized_phrase TEXT NOT NULL,
    context           TEXT,
    explanation_json  TEXT NOT NULL,
    created_at        TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_lookup_history_created_at
    ON lookup_history (created_at DESC, id DESC);

CREATE TABLE IF NOT EXISTS app_settings (
    key           TEXT PRIMARY KEY,
    settings_json TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);
