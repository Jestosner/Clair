-- Clair SQLite schema v3: support fast oldest-first lookup cache pruning.

CREATE INDEX IF NOT EXISTS idx_lookup_cache_updated_at
    ON lookup_cache (updated_at ASC);
