-- Clair SQLite schema v2: saved follow-up chat threads stored separately from plain lookup history.

CREATE TABLE IF NOT EXISTS followup_chats (
    id                TEXT PRIMARY KEY,
    source_lang       TEXT NOT NULL,
    target_lang       TEXT NOT NULL,
    phrase            TEXT NOT NULL,
    normalized_phrase TEXT NOT NULL,
    context           TEXT,
    explanation_json  TEXT NOT NULL,
    messages_json     TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_followup_chats_updated_at
    ON followup_chats (updated_at DESC, id DESC);
