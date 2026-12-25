use std::sync::LazyLock;

use serde_json::{Value, json};

static EXPLANATION_SCHEMA: LazyLock<Value> = LazyLock::new(|| {
    json!({
        "type": "OBJECT",
        "required": [
            "detected_language",
            "meaning",
            "idioms",
            "register",
            "grammar_notes",
            "corrections",
            "examples"
        ],
        "properties": {
            "detected_language": {
                "type": "STRING",
                "description": "ISO 639-1 2-letter lowercase language code of the highlighted source excerpt (e.g. fr, ar, es, de, en, it, pt, ja, ko, zh)."
            },
            "meaning": {
                "type": "STRING",
                "description": "Natural, contextual meaning in the target explanation language."
            },
            "literal_translation": {
                "type": "STRING",
                "nullable": true,
                "description": "Word-for-word literal meaning if figurative/idiomatic; null otherwise."
            },
            "idioms": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "required": ["expression", "literal", "meaning"],
                    "properties": {
                        "expression": { "type": "STRING" },
                        "literal": { "type": "STRING" },
                        "meaning": { "type": "STRING" }
                    }
                }
            },
            "register": {
                "type": "STRING",
                "enum": ["formal", "neutral", "casual", "slang"]
            },
            "grammar_notes": {
                "type": "ARRAY",
                "items": { "type": "STRING" }
            },
            "corrected_sentence": {
                "type": "STRING",
                "nullable": true,
                "description": "Full corrected version of the highlighted excerpt if it contains genuine mistakes; null if already correct or valid casual speech/dialect."
            },
            "corrections": {
                "type": "ARRAY",
                "description": "Individual spelling, accent, conjugation, agreement, or grammar mistakes found in the highlighted excerpt. Empty when there are no mistakes.",
                "items": {
                    "type": "OBJECT",
                    "required": ["original", "corrected", "reason"],
                    "properties": {
                        "original": { "type": "STRING" },
                        "corrected": { "type": "STRING" },
                        "reason": { "type": "STRING" }
                    }
                }
            },
            "examples": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "required": ["source", "translation"],
                    "properties": {
                        "source": { "type": "STRING" },
                        "translation": { "type": "STRING" }
                    }
                }
            }
        }
    })
});

/// Cached OpenAPI-style JSON schema passed to Gemini's `generationConfig.responseSchema`
/// so responses strictly conform to `clair_core::Explanation` without per-request allocations.
#[must_use]
pub fn explanation_response_schema() -> &'static Value {
    &EXPLANATION_SCHEMA
}
