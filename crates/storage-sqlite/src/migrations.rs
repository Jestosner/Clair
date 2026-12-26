use clair_core::CoreError;
use rusqlite::Connection;

struct Migration {
    version: u32,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: include_str!("../migrations/001_init.sql"),
    },
    Migration {
        version: 2,
        sql: include_str!("../migrations/002_followup_chats.sql"),
    },
    Migration {
        version: 3,
        sql: include_str!("../migrations/003_cache_indexes.sql"),
    },
    Migration {
        version: 4,
        sql: include_str!("../migrations/004_card_tags.sql"),
    },
];

/// Applies all pending SQL migrations atomically using SQLite's `PRAGMA user_version`.
pub fn run_migrations(conn: &mut Connection) -> Result<(), CoreError> {
    let current_version: u32 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(|err| CoreError::Storage(format!("failed to read schema version: {err}")))?;

    for migration in MIGRATIONS {
        if migration.version > current_version {
            let tx = conn.transaction().map_err(|err| {
                CoreError::Storage(format!(
                    "failed to begin migration v{}: {err}",
                    migration.version
                ))
            })?;

            tx.execute_batch(migration.sql).map_err(|err| {
                CoreError::Storage(format!("migration v{} failed: {err}", migration.version))
            })?;

            tx.pragma_update(None, "user_version", migration.version)
                .map_err(|err| {
                    CoreError::Storage(format!(
                        "failed to update schema version to v{}: {err}",
                        migration.version
                    ))
                })?;

            tx.commit().map_err(|err| {
                CoreError::Storage(format!(
                    "failed to commit migration v{}: {err}",
                    migration.version
                ))
            })?;
        }
    }

    Ok(())
}
