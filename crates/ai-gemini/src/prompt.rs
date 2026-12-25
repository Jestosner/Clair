use std::fmt::Write as _;

use clair_core::{ExplainRequest, FollowUpRequest, LanguageCode};

/// Builds the system instruction guiding the AI provider to act as an automatic multilingual linguist.
#[must_use]
pub fn build_system_instruction(source_lang: &LanguageCode, target_lang: &LanguageCode) -> String {
    let target_name = language_display_name(target_lang);
    let source_clause = if source_lang.is_auto() {
        "real-world conversational expressions in ANY language".to_owned()
    } else {
        format!(
            "real-world conversational {} (or whatever language is actually highlighted)",
            language_display_name(source_lang)
        )
    };
    let example_lang = if source_lang.is_auto() {
        "the detected source language".to_owned()
    } else {
        language_display_name(source_lang)
    };

    format!(
        "You are Clair, an expert multilingual linguist specializing in {source_clause}, \
         explained clearly in {target_name}.\n\
         Your job is to decode highlighted text from real conversations, chats, articles, or videos.\n\
         Rules:\n\
         1. Automatically detect the primary language of the excerpt and set `detected_language` to its \
            strict ISO 639-1 2-letter lowercase code (e.g. \"fr\", \"ar\", \"es\", \"de\", \"it\", \"pt\", \"en\", \"ja\", \"ko\", \"zh\"). \
            If the text mixes a primary dialect/language (such as Egyptian Arabic) with a loanword, return the primary language (\"ar\").\n\
         2. Give the natural, contextual meaning in {target_name} first (never robotic word-for-word translation).\n\
         3. Whenever an idiom, metaphor, slang term, dialect expression, or spoken contraction appears, \
            provide `literal_translation` and break each expression down in `idioms`.\n\
         4. Set `literal_translation` to null if the phrase is already completely literal.\n\
         5. Classify `register` strictly as one of: \"formal\", \"neutral\", \"casual\", or \"slang\".\n\
         6. Keep `grammar_notes` concise (1-3 practical bullets covering dialect, tense, pronouns, gender, or tone).\n\
         7. Check the highlighted excerpt for genuine spelling, accent, conjugation, agreement, word-order, \
            punctuation, or grammar mistakes (do NOT flag valid casual speech, dialect, or slang as errors). \
            If mistakes exist, set `corrected_sentence` to the full corrected version of the excerpt \
            (preserving its natural tone and register) and list each mistake in `corrections` with the \
            EXACT verbatim `original` substring from the excerpt, its `corrected` replacement, and a concise `reason`. \
            If there are no mistakes, set `corrected_sentence` to null and `corrections` to [].\n\
         8. Provide 1-2 short, natural `examples` in {example_lang} with {target_name} translations.\n\
         9. Return ONLY valid JSON with this exact shape:\n\
            {{\"detected_language\": string, \"meaning\": string, \"literal_translation\": string|null, \
              \"idioms\": [{{\"expression\": string, \"literal\": string, \"meaning\": string}}], \
              \"register\": \"formal\"|\"neutral\"|\"casual\"|\"slang\", \
              \"grammar_notes\": [string], \
              \"corrected_sentence\": string|null, \
              \"corrections\": [{{\"original\": string, \"corrected\": string, \"reason\": string}}], \
              \"examples\": [{{\"source\": string, \"translation\": string}}]}}"
    )
}

/// Builds the user prompt for either an initial highlighted lookup or a follow-up question.
#[must_use]
pub fn build_user_prompt(request: &ExplainRequest) -> String {
    let target_name = language_display_name(&request.target_lang);
    let mut prompt = if request.source_lang.is_auto() {
        format!(
            "Automatically detect the language and explain this excerpt in {target_name}:\n\"\"\"\n{}\n\"\"\"",
            request.phrase.trim()
        )
    } else {
        format!(
            "Detect the actual language and explain this {} excerpt in {target_name}:\n\"\"\"\n{}\n\"\"\"",
            language_display_name(&request.source_lang),
            request.phrase.trim()
        )
    };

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

/// Builds the system instruction for a conversational follow-up chat turn grounded in the
/// original highlighted phrase and explanation.
#[must_use]
pub fn build_follow_up_system_instruction(request: &FollowUpRequest) -> String {
    let target_name = language_display_name(&request.target_lang);
    let source_name = if request.source_lang.is_auto() {
        "the detected source language".to_owned()
    } else {
        language_display_name(&request.source_lang)
    };
    let exp = &request.original_explanation;

    let mut prompt = format!(
        "You are Clair, a concise, helpful multilingual language tutor answering follow-up questions in {target_name}.\n\
         Stay focused on the highlighted {source_name} excerpt below and answer directly in clear, natural plain text \
         (short paragraphs or brief bullets; do NOT return JSON).\n\n\
         Highlighted excerpt:\n\"\"\"\n{}\n\"\"\"",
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
            "\n\nSurrounding context:\n\"\"\"\n{context}\n\"\"\""
        );
    }

    let _ = write!(
        prompt,
        "\n\nOriginal explanation summary:\n- Meaning: {}\n- Register: {:?}",
        exp.meaning, exp.register
    );

    if let Some(lit) = exp
        .literal_translation
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let _ = write!(prompt, "\n- Literal: {lit}");
    }

    if let Some(corrected) = exp
        .corrected_sentence
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let _ = write!(prompt, "\n- Corrected sentence: {corrected}");
    }

    if !exp.corrections.is_empty() {
        let _ = write!(prompt, "\n- Corrections:");
        for c in &exp.corrections {
            let _ = write!(
                prompt,
                "\n  * \"{}\" -> \"{}\" ({})",
                c.original, c.corrected, c.reason
            );
        }
    }

    if !exp.grammar_notes.is_empty() {
        let _ = write!(prompt, "\n- Grammar notes:");
        for note in &exp.grammar_notes {
            let _ = write!(prompt, "\n  * {note}");
        }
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
        "ru" => "Russian".to_owned(),
        "tr" => "Turkish".to_owned(),
        "nl" => "Dutch".to_owned(),
        "pl" => "Polish".to_owned(),
        "el" => "Greek".to_owned(),
        "he" => "Hebrew".to_owned(),
        "hi" => "Hindi".to_owned(),
        "th" => "Thai".to_owned(),
        other => other.to_uppercase(),
    }
}
