use std::time::Duration;

use clair_core::{
    AiProvider, BoxFuture, ChatRole, CoreError, DEFAULT_GEMINI_MODEL, ExplainRequest, Explanation,
    FollowUpRequest,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    build_http_client, classify_http_error, parse_explanation_json, prompt, schema,
    strip_think_block,
};

/// Official Google Gemini REST API host.
pub const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com";

const EXPLAIN_MAX_OUTPUT_TOKENS: u32 = 1_024;
const FOLLOW_UP_MAX_OUTPUT_TOKENS: u32 = 768;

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

    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// Async Google Gemini client implementing [`AiProvider`].
///
/// Sends the API key strictly in the `x-goog-api-key` HTTP header (never in the URL)
/// and enforces structured JSON output via cached `responseSchema`.
#[derive(Debug, Clone)]
pub struct GeminiProvider {
    client: Client,
    config: GeminiConfig,
}

impl GeminiProvider {
    pub fn new(config: GeminiConfig) -> Result<Self, CoreError> {
        let client = build_http_client(config.timeout)?;
        Ok(Self::with_client(config, client))
    }

    /// Reuses an existing pooled [`Client`] so TLS sessions and HTTP/2 connections stay warm.
    #[must_use]
    pub fn with_client(config: GeminiConfig, client: Client) -> Self {
        Self { client, config }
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
                role: None,
                parts: vec![Part {
                    text: prompt::build_system_instruction(
                        &request.source_lang,
                        &request.target_lang,
                    ),
                }],
            },
            contents: vec![Content {
                role: Some("user"),
                parts: vec![Part {
                    text: prompt::build_user_prompt(request),
                }],
            }],
            generation_config: GenerationConfig {
                temperature: 0.2,
                max_output_tokens: EXPLAIN_MAX_OUTPUT_TOKENS,
                response_mime_type: "application/json",
                response_schema: Some(schema::explanation_response_schema()),
            },
        };

        let raw_text = self
            .send_generate_content(&endpoint, api_key, &body)
            .await?;
        parse_explanation_json(&raw_text)
    }

    async fn follow_up_inner(&self, request: &FollowUpRequest) -> Result<String, CoreError> {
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

        let trimmed_history = prompt::trim_follow_up_history(
            &request.history,
            prompt::MAX_FOLLOW_UP_TURNS,
            prompt::MAX_FOLLOW_UP_HISTORY_CHARS,
        );

        let mut contents: Vec<Content> = trimmed_history
            .into_iter()
            .map(|m| Content {
                role: Some(match m.role {
                    ChatRole::User => "user",
                    ChatRole::Assistant => "model",
                }),
                parts: vec![Part { text: m.content }],
            })
            .collect();

        contents.push(Content {
            role: Some("user"),
            parts: vec![Part {
                text: request.question.trim().to_owned(),
            }],
        });

        let body = GenerateContentRequest {
            system_instruction: Content {
                role: None,
                parts: vec![Part {
                    text: prompt::build_follow_up_system_instruction(request),
                }],
            },
            contents,
            generation_config: GenerationConfig {
                temperature: 0.3,
                max_output_tokens: FOLLOW_UP_MAX_OUTPUT_TOKENS,
                response_mime_type: "text/plain",
                response_schema: None,
            },
        };

        let raw_text = self
            .send_generate_content(&endpoint, api_key, &body)
            .await?;
        let cleaned = strip_think_block(raw_text.trim()).trim();
        if cleaned.is_empty() {
            return Err(CoreError::AiProvider(
                "Gemini returned an empty follow-up answer".to_owned(),
            ));
        }
        Ok(cleaned.to_owned())
    }

    async fn send_generate_content(
        &self,
        endpoint: &str,
        api_key: &str,
        body: &GenerateContentRequest,
    ) -> Result<String, CoreError> {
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
                        "Request timed out. Check your internet connection and retry.".to_owned(),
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

        parsed
            .candidates
            .into_iter()
            .next()
            .and_then(|c| c.content)
            .and_then(|c| c.parts.into_iter().next())
            .and_then(|p| p.text)
            .ok_or_else(|| {
                CoreError::AiProvider("Gemini returned an empty response candidate".to_owned())
            })
    }
}

impl AiProvider for GeminiProvider {
    fn explain<'a>(
        &'a self,
        request: &'a ExplainRequest,
    ) -> BoxFuture<'a, Result<Explanation, CoreError>> {
        Box::pin(self.explain_inner(request))
    }

    fn follow_up<'a>(
        &'a self,
        request: &'a FollowUpRequest,
    ) -> BoxFuture<'a, Result<String, CoreError>> {
        Box::pin(self.follow_up_inner(request))
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'static str>,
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
    max_output_tokens: u32,
    response_mime_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_schema: Option<&'static Value>,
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
