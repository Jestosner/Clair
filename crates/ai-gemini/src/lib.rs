//! AI provider implementations for Clair (`GeminiProvider`, `GroqProvider`, and `FallbackAiProvider`).

pub mod fallback;
pub mod groq;
mod prompt;
mod schema;

use std::time::Duration;

use clair_core::{
    AiProvider, BoxFuture, CoreError, DEFAULT_GEMINI_MODEL, ExplainRequest, Explanation,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use fallback::{FallbackAiProvider, ProviderEntry};
pub use groq::{DEFAULT_GROQ_BASE_URL, GroqConfig, GroqProvider, list_groq_chat_models};

/// Official Google Gemini REST API host.
pub const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com";

/// Runtime configuration for [`GeminiProvider`].
#[derive(Debug, Clone)]
pub struct GeminiConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
    pub timeout: Duration,
}

impl GeminiConfig {
    #[must_use]
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            model: DEFAULT_GEMINI_MODEL.to_owned(),
            base_url: DEFAULT_BASE_URL.to_owned(),
            timeout: Duration::from_secs(20),
        }
    }

    #[must_use]
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }
}

/// Async Google Gemini client implementing [`AiProvider`].
///
/// Sends the API key strictly in the `x-goog-api-key` HTTP header (never in the URL)
/// and enforces structured JSON output via `responseSchema`.
#[derive(Debug, Clone)]
pub struct GeminiProvider {
    client: Client,
    config: GeminiConfig,
}

impl GeminiProvider {
    pub fn new(config: GeminiConfig) -> Result<Self, CoreError> {
        let client = Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(|err| CoreError::AiProvider(format!("failed to build HTTP client: {err}")))?;

        Ok(Self { client, config })
    }

    async fn explain_inner(&self, request: &ExplainRequest) -> Result<Explanation, CoreError> {
        let api_key = self.config.api_key.trim();
        if api_key.is_empty() {
            return Err(CoreError::AiAuthMissing);
        }

        let model = self.config.model.trim();
        if model.is_empty() {
            return Err(CoreError::AiProvider(
                "Gemini model ID cannot be empty".to_owned(),
            ));
        }

        let endpoint = format!(
            "{}/v1beta/models/{model}:generateContent",
            self.config.base_url.trim_end_matches('/')
        );

        let body = GenerateContentRequest {
            system_instruction: Content {
                parts: vec![Part {
                    text: prompt::build_system_instruction(
                        &request.source_lang,
                        &request.target_lang,
                    ),
                }],
            },
            contents: vec![Content {
                parts: vec![Part {
                    text: prompt::build_user_prompt(request),
                }],
            }],
            generation_config: GenerationConfig {
                temperature: 0.2,
                response_mime_type: "application/json",
                response_schema: schema::explanation_response_schema(),
            },
        };

        self.send_generate_content(&endpoint, api_key, &body).await
    }

    async fn send_generate_content(
        &self,
        endpoint: &str,
        api_key: &str,
        body: &GenerateContentRequest,
    ) -> Result<Explanation, CoreError> {
        let response = self
            .client
            .post(endpoint)
            .header("x-goog-api-key", api_key)
            .json(body)
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    CoreError::AiProvider(
                        "request timed out — check your internet connection and retry".to_owned(),
                    )
                } else {
                    CoreError::AiProvider(format!("network error contacting Gemini: {err}"))
                }
            })?;

        let status = response.status();
        let retry_after_secs = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());

        if !status.is_success() {
            let err_body = response.text().await.unwrap_or_default();
            return Err(classify_http_error(status, retry_after_secs, &err_body));
        }

        let parsed: GenerateContentResponse = response.json().await.map_err(|err| {
            CoreError::AiProvider(format!("failed to decode Gemini response envelope: {err}"))
        })?;

        let raw_text = parsed
            .candidates
            .into_iter()
            .next()
            .and_then(|c| c.content)
            .and_then(|c| c.parts.into_iter().next())
            .and_then(|p| p.text)
            .ok_or_else(|| {
                CoreError::AiProvider("Gemini returned an empty response candidate".to_owned())
            })?;

        parse_explanation_json(&raw_text)
    }
}

impl AiProvider for GeminiProvider {
    fn explain<'a>(
        &'a self,
        request: &'a ExplainRequest,
    ) -> BoxFuture<'a, Result<Explanation, CoreError>> {
        Box::pin(self.explain_inner(request))
    }
}

pub(crate) fn classify_http_error(
    status: StatusCode,
    retry_after_secs: Option<u64>,
    body: &str,
) -> CoreError {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => CoreError::AiAuthInvalid,
        StatusCode::TOO_MANY_REQUESTS => CoreError::AiRateLimited { retry_after_secs },
        _ => {
            let detail = extract_api_error_message(body).unwrap_or_else(|| {
                let snippet: String = body.chars().take(180).collect();
                if snippet.is_empty() {
                    status.to_string()
                } else {
                    format!("{status}: {snippet}")
                }
            });
            CoreError::AiProvider(detail)
        }
    }
}

fn extract_api_error_message(body: &str) -> Option<String> {
    let val: Value = serde_json::from_str(body).ok()?;
    val.get("error")?
        .get("message")?
        .as_str()
        .map(str::to_owned)
}

pub(crate) fn parse_explanation_json(raw: &str) -> Result<Explanation, CoreError> {
    let without_think = strip_think_block(raw.trim());
    let cleaned = strip_markdown_fence(without_think.trim());
    if let Ok(parsed) = serde_json::from_str::<Explanation>(cleaned) {
        return Ok(parsed);
    }

    if let Some(sliced) = extract_outer_json_object(cleaned)
        && let Ok(parsed) = serde_json::from_str::<Explanation>(sliced)
    {
        return Ok(parsed);
    }

    serde_json::from_str(cleaned).map_err(|err| {
        CoreError::AiProvider(format!(
            "AI provider returned invalid explanation JSON ({err}); try refreshing"
        ))
    })
}

fn strip_think_block(text: &str) -> &str {
    if let Some(after_open) = text.strip_prefix("<think>")
        && let Some(end_idx) = after_open.find("</think>")
    {
        return after_open[end_idx + "</think>".len()..].trim();
    }
    text
}

fn extract_outer_json_object(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (end > start).then_some(&text[start..=end])
}

fn strip_markdown_fence(text: &str) -> &str {
    let Some(without_prefix) = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
    else {
        return text;
    };

    without_prefix
        .trim_start()
        .strip_suffix("```")
        .map_or(text, str::trim)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerateContentRequest {
    system_instruction: Content,
    contents: Vec<Content>,
    generation_config: GenerationConfig,
}

#[derive(Serialize)]
struct Content {
    parts: Vec<Part>,
}

#[derive(Serialize)]
struct Part {
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerationConfig {
    temperature: f32,
    response_mime_type: &'static str,
    response_schema: Value,
}

#[derive(Deserialize)]
struct GenerateContentResponse {
    #[serde(default)]
    candidates: Vec<ResponseCandidate>,
}

#[derive(Deserialize)]
struct ResponseCandidate {
    content: Option<ResponseContent>,
}

#[derive(Deserialize)]
struct ResponseContent {
    #[serde(default)]
    parts: Vec<ResponsePart>,
}

#[derive(Deserialize)]
struct ResponsePart {
    text: Option<String>,
}

#[cfg(test)]
mod tests {
    use clair_core::{LanguageCode, Register};
    use serde_json::json;
    use wiremock::matchers::{body_string_contains, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    fn sample_request() -> ExplainRequest {
        ExplainRequest {
            phrase: "Il m'a posé un lapin".to_owned(),
            source_lang: LanguageCode::french(),
            target_lang: LanguageCode::english(),
            context: Some("On devait dîner ensemble hier soir.".to_owned()),
            follow_up_question: None,
            previous_explanation: None,
        }
    }

    #[tokio::test]
    async fn explains_french_idiom_and_sends_key_in_header_not_url() {
        let server = MockServer::start().await;
        let explanation_json = json!({
            "meaning": "He stood me up",
            "literal_translation": "He put down a rabbit on me",
            "idioms": [
                {
                    "expression": "poser un lapin",
                    "literal": "to put down a rabbit",
                    "meaning": "to stand someone up"
                }
            ],
            "register": "casual",
            "grammar_notes": ["Passé composé with indirect object pronoun `m'` (à moi)."],
            "examples": [
                {
                    "source": "Ne me pose pas un lapin demain !",
                    "translation": "Don't stand me up tomorrow!"
                }
            ]
        })
        .to_string();

        Mock::given(method("POST"))
            .and(path("/v1beta/models/gemini-4-hydrogen:generateContent"))
            .and(header("x-goog-api-key", "test-secret-key"))
            .and(body_string_contains("On devait dîner ensemble hier soir."))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "candidates": [{
                    "content": {
                        "parts": [{ "text": explanation_json }]
                    }
                }]
            })))
            .mount(&server)
            .await;

        let provider =
            GeminiProvider::new(GeminiConfig::new("test-secret-key").with_base_url(server.uri()))
                .expect("provider");

        let explanation = provider
            .explain(&sample_request())
            .await
            .expect("valid explanation");

        assert_eq!(explanation.meaning, "He stood me up");
        assert_eq!(explanation.register, Register::Casual);
        assert_eq!(explanation.idioms.len(), 1);
        assert_eq!(explanation.idioms[0].expression, "poser un lapin");
    }

    #[tokio::test]
    async fn maps_missing_key_auth_failure_and_rate_limit_cleanly() {
        // Empty API key fails fast without network call.
        let empty_provider = GeminiProvider::new(GeminiConfig::new("   ")).expect("provider");
        assert_eq!(
            empty_provider.explain(&sample_request()).await,
            Err(CoreError::AiAuthMissing)
        );

        let server = MockServer::start().await;

        // 401 -> AiAuthInvalid
        Mock::given(method("POST"))
            .and(path("/v1beta/models/gemini-4-hydrogen:generateContent"))
            .respond_with(ResponseTemplate::new(401))
            .up_to_n_times(1)
            .mount(&server)
            .await;

        let provider =
            GeminiProvider::new(GeminiConfig::new("bad-key").with_base_url(server.uri()))
                .expect("provider");
        assert_eq!(
            provider.explain(&sample_request()).await,
            Err(CoreError::AiAuthInvalid)
        );

        // 429 with Retry-After -> AiRateLimited
        Mock::given(method("POST"))
            .and(path("/v1beta/models/gemini-4-hydrogen:generateContent"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "15"))
            .mount(&server)
            .await;

        assert_eq!(
            provider.explain(&sample_request()).await,
            Err(CoreError::AiRateLimited {
                retry_after_secs: Some(15)
            })
        );
    }

    #[test]
    fn strips_accidental_markdown_code_fences() {
        let fenced = "```json\n{\"meaning\":\"ok\",\"literal_translation\":null,\"idioms\":[],\"register\":\"neutral\",\"grammar_notes\":[],\"examples\":[]}\n```";
        let parsed = parse_explanation_json(fenced).expect("fenced JSON should still parse");
        assert_eq!(parsed.meaning, "ok");
        assert_eq!(parsed.register, Register::Neutral);

        let with_think = "<think>Analyzing the idiom...</think>\n```json\n{\"detected_language\":\"fr\",\"meaning\":\"deal\",\"literal_translation\":null,\"idioms\":[],\"register\":\"casual\",\"grammar_notes\":[],\"examples\":[]}\n```";
        let parsed_think =
            parse_explanation_json(with_think).expect("think-prefixed JSON should parse");
        assert_eq!(parsed_think.meaning, "deal");
        assert_eq!(parsed_think.register, Register::Casual);
    }

    #[tokio::test]
    async fn groq_qwen_sends_reasoning_none_and_retries_json_mode_400() {
        let server = MockServer::start().await;
        let explanation_json = json!({
            "detected_language": "fr",
            "meaning": "He stood me up",
            "literal_translation": "He put down a rabbit on me",
            "idioms": [],
            "register": "casual",
            "grammar_notes": [],
            "examples": []
        })
        .to_string();

        // First call with json_object returns 400 json_validate_failed -> retry without response_format succeeds.
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_string_contains("\"model\":\"qwen/qwen3.8-27b\""))
            .and(body_string_contains("\"reasoning_effort\":\"none\""))
            .and(body_string_contains("\"json_object\""))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": {
                    "message": "Failed to generate JSON",
                    "code": "json_validate_failed"
                }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(body_string_contains("\"model\":\"qwen/qwen3.8-27b\""))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{
                    "message": { "content": format!("Here is the JSON:\n{explanation_json}") }
                }]
            })))
            .expect(1)
            .mount(&server)
            .await;

        let provider = GroqProvider::new(
            GroqConfig::new("gsk_test_key")
                .with_model("qwen3.8-27b")
                .with_base_url(server.uri()),
        )
        .expect("groq provider");

        let explanation = provider
            .explain(&sample_request())
            .await
            .expect("retry should succeed");
        assert_eq!(explanation.meaning, "He stood me up");
    }

    #[tokio::test]
    async fn lists_active_groq_chat_models_with_qwen_first() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("authorization", "Bearer gsk_list_key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [
                    { "id": "whisper-large-v3", "active": true },
                    { "id": "meta-llama/llama-prompt-guard-2-22m", "active": true },
                    { "id": "openai/gpt-oss-20b", "active": true },
                    { "id": "qwen/qwen3.8-27b", "active": true },
                    { "id": "openai/gpt-oss-120b", "active": true },
                    { "id": "retired-model", "active": false }
                ]
            })))
            .mount(&server)
            .await;

        let models = list_groq_chat_models("gsk_list_key", &server.uri())
            .await
            .expect("models list");
        assert_eq!(
            models,
            vec![
                "qwen/qwen3.8-27b",
                "openai/gpt-oss-120b",
                "openai/gpt-oss-20b"
            ]
        );
    }

    #[tokio::test]
    async fn falls_back_from_rate_limited_gemini_to_gemini_3_8_and_groq() {
        use std::sync::Arc;

        let server = MockServer::start().await;
        let explanation_json = json!({
            "meaning": "It works / sounds good",
            "literal_translation": "It walks",
            "idioms": [{
                "expression": "ça marche",
                "literal": "it walks",
                "meaning": "sounds good / deal"
            }],
            "register": "casual",
            "grammar_notes": ["Super common conversational agreement in French."],
            "examples": [{
                "source": "On se voit à 19h ? — Ça marche !",
                "translation": "See you at 7pm? — Sounds good!"
            }]
        })
        .to_string();

        // 1. Primary gemini-4-hydrogen hits 429 rate limit
        Mock::given(method("POST"))
            .and(path("/v1beta/models/gemini-4-hydrogen:generateContent"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "30"))
            .mount(&server)
            .await;

        // 2. Secondary gemini-3.8-flash hits 503 high traffic
        Mock::given(method("POST"))
            .and(path("/v1beta/models/gemini-3.8-flash:generateContent"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;

        // 3. Groq qwen/qwen3.8-27b catches the failover cleanly!
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(header("authorization", "Bearer gsk_test_key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{
                    "message": { "content": explanation_json }
                }]
            })))
            .mount(&server)
            .await;

        let p1 = Arc::new(
            GeminiProvider::new(
                GeminiConfig::new("gem-key")
                    .with_model("gemini-4-hydrogen")
                    .with_base_url(server.uri()),
            )
            .expect("p1"),
        );
        let p2 = Arc::new(
            GeminiProvider::new(
                GeminiConfig::new("gem-key")
                    .with_model("gemini-3.8-flash")
                    .with_base_url(server.uri()),
            )
            .expect("p2"),
        );
        let p3 = Arc::new(
            GroqProvider::new(
                GroqConfig::new("gsk_test_key")
                    .with_model("qwen/qwen3.8-27b")
                    .with_base_url(server.uri()),
            )
            .expect("p3"),
        );

        let chain = FallbackAiProvider::new(vec![
            ProviderEntry {
                label: "gemini-4-hydrogen".to_owned(),
                provider: p1,
            },
            ProviderEntry {
                label: "gemini-3.8-flash".to_owned(),
                provider: p2,
            },
            ProviderEntry {
                label: "groq:qwen/qwen3.8-27b".to_owned(),
                provider: p3,
            },
        ]);

        let (explanation, used) = chain
            .explain_with_source(&sample_request())
            .await
            .expect("groq failover should succeed");

        assert_eq!(used, "groq:qwen/qwen3.8-27b");
        assert_eq!(explanation.meaning, "It works / sounds good");
        assert_eq!(explanation.register, Register::Casual);
    }
}
