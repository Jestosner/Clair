use serde_json::{Value, json};

/// OpenAPI-style JSON schema passed to Gemini's `generationConfig.responseSchema`
/// so responses strictly conform to `clair_core::Explanation`.
#[must_use]
pub fn explanation_response_schema() -> Value {
    json!({
        "type": "OBJECT",
        "required": [
            "detected_language",
            "meaning",
            "idioms",
            "register",
            "grammar_notes",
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
}
