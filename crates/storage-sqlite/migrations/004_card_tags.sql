-- Clair SQLite schema v4: optional user tags per flashcard for topic/deck filtering.
ALTER TABLE flashcards ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]';
