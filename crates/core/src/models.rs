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
    pub fn auto() -> Self {
        Self("auto".to_owned())
    }

    #[must_use]
    pub fn is_auto(&self) -> bool {
        self.0 == "auto"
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Register {
    Formal,
    #[default]
    Neutral,
    Casual,
    Slang,
}

/// Breakdown of an idiom, contraction, or figurative expression inside the selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdiomNote {
    pub expression: String,
    #[serde(default, deserialize_with = "deserialize_string_or_null")]
    pub literal: String,
    pub meaning: String,
}

/// A short natural example sentence demonstrating the phrase in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExampleSentence {
    pub source: String,
    pub translation: String,
}

/// A specific grammar, spelling, accent, or phrasing mistake found in the highlighted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentenceCorrection {
    pub original: String,
    pub corrected: String,
    pub reason: String,
}

/// Speaker role inside a contextual follow-up chat thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Assistant,
}

/// Single turn in a follow-up chat thread attached to a highlighted lookup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpMessage {
    pub role: ChatRole,
    pub content: String,
}

/// A saved follow-up chat session stored separately from plain lookup history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedFollowUpChat {
    pub id: String,
    pub source_lang: LanguageCode,
    pub target_lang: LanguageCode,
    pub phrase: String,
    pub normalized_phrase: String,
    pub context: Option<String>,
    pub explanation: Explanation,
    pub messages: Vec<FollowUpMessage>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl SavedFollowUpChat {
    /// Generates a new UUID v4 identifier for a saved follow-up chat session.
    #[must_use]
    pub fn new_id() -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

/// Structured AI explanation returned by any `AiProvider` (matching our 5-section popup).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    #[serde(default, deserialize_with = "deserialize_optional_lang")]
    pub detected_language: Option<LanguageCode>,
    pub meaning: String,
    #[serde(default)]
    pub literal_translation: Option<String>,
    #[serde(default, deserialize_with = "deserialize_vec_or_null")]
    pub idioms: Vec<IdiomNote>,
    #[serde(default, deserialize_with = "deserialize_register")]
    pub register: Register,
    #[serde(default, deserialize_with = "deserialize_vec_or_null")]
    pub grammar_notes: Vec<String>,
    #[serde(default)]
    pub corrected_sentence: Option<String>,
    #[serde(default, deserialize_with = "deserialize_vec_or_null")]
    pub corrections: Vec<SentenceCorrection>,
    #[serde(default, deserialize_with = "deserialize_vec_or_null")]
    pub examples: Vec<ExampleSentence>,
}

/// Fast, zero-dependency Unicode script detector for non-Latin scripts (Arabic, Japanese,
/// Korean, Chinese, Cyrillic, Greek, Hebrew, Devanagari, Thai).
///
/// Returns `None` for Latin-script text so the AI provider distinguishes French/Spanish/German/etc.
#[must_use]
pub fn detect_script_language(text: &str) -> Option<LanguageCode> {
    let mut arabic = 0usize;
    let mut kana = 0usize;
    let mut hangul = 0usize;
    let mut han = 0usize;
    let mut cyrillic = 0usize;
    let mut greek = 0usize;
    let mut hebrew = 0usize;
    let mut devanagari = 0usize;
    let mut thai = 0usize;

    for ch in text.chars() {
        match ch {
            '\u{0600}'..='\u{06FF}'
            | '\u{0750}'..='\u{077F}'
            | '\u{08A0}'..='\u{08FF}'
            | '\u{FB50}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFF}' => arabic += 1,
            '\u{3040}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' => kana += 1,
            '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' => {
                hangul += 1;
            }
            '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}' => han += 1,
            '\u{0400}'..='\u{04FF}' => cyrillic += 1,
            '\u{0370}'..='\u{03FF}' => greek += 1,
            '\u{0590}'..='\u{05FF}' => hebrew += 1,
            '\u{0900}'..='\u{097F}' => devanagari += 1,
            '\u{0E00}'..='\u{0E7F}' => thai += 1,
            _ => {}
        }
    }

    if kana > 0 {
        return LanguageCode::new("ja").ok();
    }
    if hangul > 0 {
        return LanguageCode::new("ko").ok();
    }

    let scores = [
        (arabic, "ar"),
        (han, "zh"),
        (cyrillic, "ru"),
        (greek, "el"),
        (hebrew, "he"),
        (devanagari, "hi"),
        (thai, "th"),
    ];

    scores
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .max_by_key(|(count, _)| *count)
        .and_then(|(_, code)| LanguageCode::new(code).ok())
}

/// Resolves the best source language for a phrase + explanation, combining AI detection
/// with deterministic Unicode script detection so non-Latin languages (e.g. Arabic)
/// are never mislabeled as French/English.
#[must_use]
pub fn resolve_detected_language(phrase: &str, explanation: &Explanation) -> LanguageCode {
    if let Some(script_lang) = detect_script_language(phrase) {
        return script_lang;
    }

    if let Some(ai_lang) = explanation
        .detected_language
        .as_ref()
        .filter(|lang| !lang.is_auto())
    {
        return ai_lang.clone();
    }

    LanguageCode::auto()
}

fn normalize_detected_lang(raw: &str) -> Option<LanguageCode> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "auto" || trimmed == "unknown" {
        return None;
    }

    let mapped = match trimmed.as_str() {
        "french" | "français" | "francais" => "fr",
        "english" => "en",
        "arabic" | "egyptian arabic" | "levantine arabic" | "msa" => "ar",
        "spanish" | "español" | "espanol" => "es",
        "german" | "deutsch" => "de",
        "italian" | "italiano" => "it",
        "portuguese" | "português" | "portugues" => "pt",
        "japanese" => "ja",
        "korean" => "ko",
        "chinese" | "mandarin" | "cantonese" => "zh",
        "russian" => "ru",
        "turkish" => "tr",
        "dutch" => "nl",
        "polish" => "pl",
        "greek" => "el",
        "hebrew" => "he",
        "hindi" => "hi",
        "thai" => "th",
        other => other.split(['-', '_']).next().unwrap_or(other),
    };

    LanguageCode::new(mapped)
        .ok()
        .filter(|lang| !lang.is_auto())
}

fn deserialize_optional_lang<'de, D>(deserializer: D) -> Result<Option<LanguageCode>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(raw.as_deref().and_then(normalize_detected_lang))
}

fn deserialize_vec_or_null<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_string_or_null<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_register<'de, D>(deserializer: D) -> Result<Register, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    let Some(text) = raw else {
        return Ok(Register::Neutral);
    };
    let normalized = text.trim().to_ascii_lowercase();
    let register = match normalized.as_str() {
        "formal" | "polite" | "literary" | "academic" | "elevated" | "professional" => {
            Register::Formal
        }
        "casual" | "informal" | "colloquial" | "conversational" | "familiar" | "everyday" => {
            Register::Casual
        }
        "slang" | "vulgar" | "argot" | "street" | "taboo" => Register::Slang,
        _ => Register::Neutral,
    };
    Ok(register)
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

    #[test]
    fn detects_arabic_and_other_scripts_even_with_code_switching() {
        assert_eq!(
            detect_script_language("انت بتتكلم علي واحد شيفته overnight زي حالاتي كده 😂"),
            Some(LanguageCode::new("ar").expect("ar"))
        );
        assert_eq!(
            detect_script_language("おつかれさまです"),
            Some(LanguageCode::new("ja").expect("ja"))
        );
        assert_eq!(detect_script_language("Il m'a posé un lapin"), None);

        let exp = Explanation {
            detected_language: Some(LanguageCode::french()),
            meaning: "test".to_owned(),
            literal_translation: None,
            idioms: vec![],
            register: Register::Casual,
            grammar_notes: vec![],
            corrected_sentence: None,
            corrections: vec![],
            examples: vec![],
        };
        // Even if a stale cache or model said "fr", Arabic script takes precedence.
        assert_eq!(
            resolve_detected_language("أنا شفته بالأمس", &exp),
            LanguageCode::new("ar").expect("ar")
        );
        // For Latin script, AI-detected language is respected.
        assert_eq!(
            resolve_detected_language("Il m'a posé un lapin", &exp),
            LanguageCode::french()
        );
    }

    #[test]
    fn explanation_deserializes_leniently_for_open_weight_models() {
        let json = r#"{
            "detected_language": "Egyptian Arabic",
            "meaning": "Sounds good!",
            "literal_translation": null,
            "idioms": null,
            "register": "Informal",
            "grammar_notes": null,
            "examples": null
        }"#;

        let parsed: Explanation = serde_json::from_str(json).expect("lenient JSON should parse");
        assert_eq!(
            parsed.detected_language.as_ref().map(LanguageCode::as_str),
            Some("ar")
        );
        assert_eq!(parsed.register, Register::Casual);
        assert_eq!(parsed.idioms.len(), 0);
        assert_eq!(parsed.grammar_notes.len(), 0);
        assert_eq!(parsed.corrected_sentence, None);
        assert_eq!(parsed.corrections.len(), 0);
        assert_eq!(parsed.examples.len(), 0);
    }

    #[test]
    fn explanation_deserializes_sentence_corrections() {
        let json = r#"{
            "detected_language": "fr",
            "meaning": "He stood me up",
            "literal_translation": "He put down a rabbit on me",
            "idioms": [],
            "register": "casual",
            "grammar_notes": ["Past participle agrees with nothing here since the direct object follows."],
            "corrected_sentence": "Il m'a posé un lapin",
            "corrections": [
                {
                    "original": "ma",
                    "corrected": "m'a",
                    "reason": "Contracted indirect object pronoun `m'` + auxiliary `a` (avoir), not possessive `ma`."
                },
                {
                    "original": "poser",
                    "corrected": "posé",
                    "reason": "Use the past participle `posé` in passé composé, not the infinitive."
                }
            ],
            "examples": []
        }"#;

        let parsed: Explanation = serde_json::from_str(json).expect("valid corrections JSON");
        assert_eq!(
            parsed.corrected_sentence.as_deref(),
            Some("Il m'a posé un lapin")
        );
        assert_eq!(parsed.corrections.len(), 2);
        assert_eq!(parsed.corrections[0].original, "ma");
        assert_eq!(parsed.corrections[0].corrected, "m'a");
    }
}
