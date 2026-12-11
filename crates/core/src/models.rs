use std::fmt;

use serde::{Deserialize, Serialize};

use crate::CoreError;

/// Default guardrail cap for a single highlighted lookup (in Unicode scalar chars, not bytes).
pub const DEFAULT_MAX_SELECTION_CHARS: usize = 1_500;

/// An ISO-style language code (e.g. `"fr"`, `"en"`, `"es"`), normalized to lowercase.
///
/// Wrapping `String` in a *newtype* prevents accidentally swapping a language code
/// with a phrase or note at compile time.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LanguageCode(String);

impl LanguageCode {
    /// Creates a validated, lowercase `LanguageCode` (2–8 ASCII alphabetic chars or `-`).
    pub fn new(raw: &str) -> Result<Self, CoreError> {
        let trimmed = raw.trim().to_ascii_lowercase();
        let is_valid = (2..=8).contains(&trimmed.len())
            && trimmed.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');

        if is_valid {
            Ok(Self(trimmed))
        } else {
            Err(CoreError::InvalidLanguageCode(raw.to_owned()))
        }
    }

    #[must_use]
    pub fn french() -> Self {
        Self("fr".to_owned())
    }

    #[must_use]
    pub fn english() -> Self {
        Self("en".to_owned())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LanguageCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Sociolinguistic register / tone of a phrase in context.
///
/// `Copy` is derived because this fieldless enum is just 1 byte — no heap allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Register {
    Formal,
    Neutral,
    Casual,
    Slang,
}

/// Breakdown of an idiom, contraction, or figurative expression inside the selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdiomNote {
    pub expression: String,
    pub literal: String,
    pub meaning: String,
}

/// A short natural example sentence demonstrating the phrase in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleSentence {
    pub source: String,
    pub translation: String,
}

/// Structured AI explanation returned by any `AiProvider` (matching our 5-section popup).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    pub meaning: String,
    pub literal_translation: Option<String>,
    pub idioms: Vec<IdiomNote>,
    pub register: Register,
    pub grammar_notes: Vec<String>,
    pub examples: Vec<ExampleSentence>,
}

/// Normalizes a phrase for cache lookups and duplicate-card detection:
/// trims edges, collapses internal whitespace runs to a single space, and lowercases Unicode.
#[must_use]
pub fn normalize_phrase(input: &str) -> String {
    let mut normalized = String::with_capacity(input.len());
    for (idx, word) in input.split_whitespace().enumerate() {
        if idx > 0 {
            normalized.push(' ');
        }
        normalized.extend(word.chars().flat_map(char::to_lowercase));
    }
    normalized
}

/// Validates and trims user-highlighted text against our character-count guardrail.
pub fn validate_selection(input: &str, max_chars: usize) -> Result<String, CoreError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(CoreError::EmptySelection);
    }

    let actual = trimmed.chars().count();
    if actual > max_chars {
        return Err(CoreError::SelectionTooLong {
            actual,
            max: max_chars,
        });
    }

    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_code_normalizes_and_validates() {
        let fr = LanguageCode::new(" FR ").expect("valid language code");
        assert_eq!(fr.as_str(), "fr");
        assert_eq!(fr, LanguageCode::french());

        let invalid = LanguageCode::new("123!");
        assert!(matches!(invalid, Err(CoreError::InvalidLanguageCode(_))));
    }

    #[test]
    fn normalize_phrase_handles_french_accents_and_whitespace() {
        assert_eq!(
            normalize_phrase("  Ça   VA,\n\tÉcoute\u{00A0}!  "),
            "ça va, écoute !"
        );
        assert_eq!(normalize_phrase("   "), "");
        assert_eq!(normalize_phrase("POSER UN LAPIN"), "poser un lapin");
    }

    #[test]
    fn validate_selection_rejects_empty_and_whitespace() {
        assert_eq!(validate_selection("", 10), Err(CoreError::EmptySelection));
        assert_eq!(
            validate_selection("  \n\t  ", 10),
            Err(CoreError::EmptySelection)
        );
    }

    #[test]
    fn validate_selection_counts_unicode_chars_not_bytes() {
        // "é" is 2 UTF-8 bytes, so 5 "é" chars = 10 bytes, 5 chars.
        let five_accents = "é".repeat(5);
        assert_eq!(five_accents.len(), 10);

        // Must PASS when max_chars == 5 (would fail if we mistakenly used `.len()`).
        assert_eq!(validate_selection(&five_accents, 5), Ok(five_accents));

        // Must FAIL with `actual: 6` when 6 accented chars exceed `max_chars == 5`.
        let six_accents = format!("  {}  ", "é".repeat(6));
        assert_eq!(
            validate_selection(&six_accents, 5),
            Err(CoreError::SelectionTooLong { actual: 6, max: 5 })
        );
    }

    #[test]
    fn explanation_roundtrips_expected_json_contract() {
        let json = r#"{
            "meaning": "To stand someone up (not show up for a date or meeting)",
            "literal_translation": "To put down a rabbit",
            "idioms": [
                {
                    "expression": "poser un lapin",
                    "literal": "to put down a rabbit",
                    "meaning": "to stand someone up"
                }
            ],
            "register": "casual",
            "grammar_notes": ["Used with an indirect object: poser un lapin à quelqu'un."],
            "examples": [
                {
                    "source": "Il m'a posé un lapin hier soir.",
                    "translation": "He stood me up last night."
                }
            ]
        }"#;

        let parsed: Explanation = serde_json::from_str(json).expect("valid Explanation JSON");
        assert_eq!(parsed.register, Register::Casual);
        assert_eq!(parsed.idioms.len(), 1);
        assert_eq!(
            parsed.literal_translation.as_deref(),
            Some("To put down a rabbit")
        );

        let serialized = serde_json::to_string(&parsed).expect("serialize Explanation");
        let reparsed: Explanation =
            serde_json::from_str(&serialized).expect("re-parse serialized Explanation");
        assert_eq!(parsed, reparsed);
    }
}
