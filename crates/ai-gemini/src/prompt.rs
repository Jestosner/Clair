use std::fmt::Write as _;

use clair_core::{ExplainRequest, LanguageCode};

/// Builds the system instruction guiding Gemini to act as a nuanced conversational linguist.
#[must_use]
pub fn build_system_instruction(source_lang: &LanguageCode, target_lang: &LanguageCode) -> String {
    let source_name = language_display_name(source_lang);
    let target_name = language_display_name(target_lang);

    format!(
        "You are Clair, an expert bilingual linguist specializing in real-world conversational \
         {source_name} explained clearly in {target_name}.\n\
         Your job is to decode highlighted text from real conversations, chats, articles, or videos.\n\
         Rules:\n\
         1. Give the natural, contextual meaning in {target_name} first (never robotic word-for-word translation).\n\
         2. Whenever an idiom, metaphor, slang term, or spoken contraction (e.g. chuis, t'as, y'a) appears, \
            provide `literal_translation` and break each expression down in `idioms`.\n\
         3. Set `literal_translation` to null if the phrase is already completely literal.\n\
         4. Classify `register` strictly as one of: \"formal\", \"neutral\", \"casual\", or \"slang\".\n\
         5. Keep `grammar_notes` concise (1-3 practical bullets covering tense, pronouns, gender, or tone).\n\
         6. Provide 1-2 short, natural `examples` in {source_name} with {target_name} translations.\n\
         7. Return ONLY valid JSON with this exact shape:\n\
            {{\"meaning\": string, \"literal_translation\": string|null, \
              \"idioms\": [{{\"expression\": string, \"literal\": string, \"meaning\": string}}], \
              \"register\": \"formal\"|\"neutral\"|\"casual\"|\"slang\", \
              \"grammar_notes\": [string], \
              \"examples\": [{{\"source\": string, \"translation\": string}}]}}"
    )
}

/// Builds the user prompt for either an initial highlighted lookup or a follow-up question.
#[must_use]
pub fn build_user_prompt(request: &ExplainRequest) -> String {
    let mut prompt = format!(
        "Explain this {} excerpt in {}:\n\"\"\"\n{}\n\"\"\"",
        language_display_name(&request.source_lang),
        language_display_name(&request.target_lang),
        request.phrase.trim()
    );

    if let Some(context) = request
        .context
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let _ = write!(
            prompt,
            "\n\nSurrounding conversation context:\n\"\"\"\n{context}\n\"\"\""
        );
    }

    if let Some(question) = request
        .follow_up_question
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(prev) = &request.previous_explanation {
            let _ = write!(
                prompt,
                "\n\nPrevious explanation summary:\n- Meaning: {}\n- Register: {:?}",
                prev.meaning, prev.register
            );
        }
        let _ = write!(
            prompt,
            "\n\nUser follow-up question (address this directly inside `meaning` and `grammar_notes`):\n{question}"
        );
    }

    prompt
}

fn language_display_name(code: &LanguageCode) -> String {
    match code.as_str() {
        "fr" => "French".to_owned(),
        "en" => "English".to_owned(),
        "es" => "Spanish".to_owned(),
        "de" => "German".to_owned(),
        "it" => "Italian".to_owned(),
        "pt" => "Portuguese".to_owned(),
        "ar" => "Arabic".to_owned(),
        "ja" => "Japanese".to_owned(),
        "ko" => "Korean".to_owned(),
        "zh" => "Chinese".to_owned(),
        other => other.to_uppercase(),
    }
}
