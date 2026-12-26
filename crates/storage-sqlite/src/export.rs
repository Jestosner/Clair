use std::fmt::Write as _;

use chrono::{DateTime, Utc};
use clair_core::{CoreError, ExportBundle, Flashcard, Storage, normalize_tags};

/// Safety guardrail capping the maximum number of flashcards imported from one JSON bundle.
pub const MAX_IMPORT_CARDS: usize = 50_000;

/// Exports every saved flashcard as a formatted JSON backup bundle.
pub fn export_json(storage: &dyn Storage, now: DateTime<Utc>) -> Result<String, CoreError> {
    let cards = storage.list_cards(None, None, None)?;
    let bundle = ExportBundle {
        exported_at: now,
        schema_version: 1,
        cards,
    };

    serde_json::to_string_pretty(&bundle)
        .map_err(|err| CoreError::Storage(format!("failed to serialize export JSON: {err}")))
}

/// Parses and validates a portable JSON backup bundle prior to transactional restore.
pub fn parse_import_json(raw: &str) -> Result<ExportBundle, CoreError> {
    let bundle: ExportBundle = serde_json::from_str(raw)
        .map_err(|err| CoreError::Storage(format!("invalid backup JSON file: {err}")))?;

    if bundle.schema_version != 1 {
        return Err(CoreError::Storage(format!(
            "unsupported backup schema version {} (expected 1)",
            bundle.schema_version
        )));
    }

    if bundle.cards.len() > MAX_IMPORT_CARDS {
        return Err(CoreError::Storage(format!(
            "backup contains {} cards (max supported is {MAX_IMPORT_CARDS})",
            bundle.cards.len()
        )));
    }

    for (idx, card) in bundle.cards.iter().enumerate() {
        if card.phrase.trim().is_empty() {
            return Err(CoreError::Storage(format!(
                "backup card #{} has an empty phrase",
                idx + 1
            )));
        }
        if card.meaning.trim().is_empty() {
            return Err(CoreError::Storage(format!(
                "backup card #{} ('{}') has an empty meaning",
                idx + 1,
                card.phrase.trim()
            )));
        }
    }

    Ok(bundle)
}

/// Exports every saved flashcard as an Anki-importable UTF-8 CSV file.
///
/// Columns: `Front,Back,Literal,Context,Example,Tags`
pub fn export_anki_csv(storage: &dyn Storage) -> Result<String, CoreError> {
    let cards = storage.list_cards(None, None, None)?;
    let mut csv = String::from("Front,Back,Literal,Context,Example,Tags\n");

    for card in &cards {
        write_card_row(&mut csv, card);
    }

    Ok(csv)
}

fn write_card_row(out: &mut String, card: &Flashcard) {
    let example = card
        .example
        .as_ref()
        .map(|ex| format!("{} — {}", ex.source, ex.translation))
        .unwrap_or_default();

    let register_tag = serde_json::to_string(&card.register)
        .unwrap_or_else(|_| "neutral".to_owned())
        .trim_matches('"')
        .to_owned();
    let mut all_tags = vec![
        "clair".to_owned(),
        format!("lang::{}", card.source_lang),
        format!("register::{register_tag}"),
    ];
    for tag in normalize_tags(&card.tags) {
        if !all_tags.contains(&tag) {
            all_tags.push(tag);
        }
    }
    let tags = all_tags.join(" ");

    let back = match &card.notes {
        Some(notes) if !notes.is_empty() => format!("{}\n\nNotes: {}", card.meaning, notes),
        _ => card.meaning.clone(),
    };

    let fields = [
        card.phrase.as_str(),
        back.as_str(),
        card.literal_translation.as_deref().unwrap_or(""),
        card.context_sentence.as_deref().unwrap_or(""),
        example.as_str(),
        tags.as_str(),
    ];

    for (idx, field) in fields.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let _ = write!(out, "{}", escape_csv_field(field));
    }
    out.push('\n');
}

fn escape_csv_field(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}
