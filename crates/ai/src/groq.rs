use std::time::Duration;

use clair_core::{
    AiProvider, BoxFuture, ChatRole, CoreError, DEFAULT_GROQ_MODEL, ExplainRequest, Explanation,
    FollowUpRequest, normalize_groq_model,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::{
    build_http_client, classify_http_error, parse_explanation_json, prompt, strip_think_block,
};

/// Official Groq OpenAI-compatible REST API host.
pub const DEFAULT_GROQ_BASE_URL: &str = "https://api.groq.com/openai";

const EXPLAIN_MAX_TOKENS: u32 = 1_024;
const FOLLOW_UP_MAX_TOKENS: u32 = 768;

/// Runtime configuration for [`GroqProvider`].
#[derive(Debug, Clone)]
pub struct GroqConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
    pub timeout: Duration,
}

impl GroqConfig {
    #[must_use]
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            model: DEFAULT_GROQ_MODEL.to_owned(),
            base_url: DEFAULT_GROQ_BASE_URL.to_owned(),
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

/// Async Groq Chat Completions client implementing [`AiProvider`].
///
/// Supports `qwen/qwen3.8-27b` (fast instruct mode with `reasoning_effort: "none"`),
/// `openai/gpt-oss-120b` / `openai/gpt-oss-20b` (`reasoning_effort: "low"`), and any
/// active OpenAI-compatible Groq chat model.
#[derive(Debug, Clone)]
pub struct GroqProvider {
    client: Client,
    config: GroqConfig,
}

impl GroqProvider {
    pub fn new(config: GroqConfig) -> Result<Self, CoreError> {
        let client = build_http_client(config.timeout)?;
        Ok(Self::with_client(config, client))
    }

    /// Reuses an existing pooled [`Client`] so TLS sessions and HTTP/2 connections stay warm.
    #[must_use]
    pub fn with_client(config: GroqConfig, client: Client) -> Self {
        Self { client, config }
    }

    async fn explain_inner(&self, request: &ExplainRequest) -> Result<Explanation, CoreError> {
        let api_key = self.config.api_key.trim();
        if api_key.is_empty() {
            return Err(CoreError::AiAuthMissing);
        }

        let model = normalize_groq_model(&self.config.model);
        let endpoint = format!(
            "{}/v1/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );

        let messages = vec![
            ChatMessage {
                role: "system",
                content: prompt::build_system_instruction(
                    &request.source_lang,
                    &request.target_lang,
                ),
            },
            ChatMessage {
                role: "user",
                content: prompt::build_user_prompt(request),
            },
        ];

        self.send_chat_with_json_fallback(&endpoint, api_key, &model, &messages)
            .await
    }

    async fn follow_up_inner(&self, request: &FollowUpRequest) -> Result<String, CoreError> {
        let api_key = self.config.api_key.trim();
        if api_key.is_empty() {
            return Err(CoreError::AiAuthMissing);
        }

        let model = normalize_groq_model(&self.config.model);
        let endpoint = format!(
            "{}/v1/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );

        let trimmed_history = prompt::trim_follow_up_history(
            &request.history,
            prompt::MAX_FOLLOW_UP_TURNS,
            prompt::MAX_FOLLOW_UP_HISTORY_CHARS,
        );

        let mut messages = Vec::with_capacity(trimmed_history.len() + 2);
        messages.push(ChatMessage {
            role: "system",
            content: prompt::build_follow_up_system_instruction(request),
        });
        for turn in trimmed_history {
            messages.push(ChatMessage {
                role: match turn.role {
                    ChatRole::User => "user",
                    ChatRole::Assistant => "assistant",
                },
                content: turn.content,
            });
        }
        messages.push(ChatMessage {
            role: "user",
            content: request.question.trim().to_owned(),
        });

        let body = ChatCompletionRequest {
            model: &model,
            temperature: 0.3,
            max_tokens: FOLLOW_UP_MAX_TOKENS,
            reasoning_effort: reasoning_effort_for_model(&model),
            response_format: None,
            messages: &messages,
        };

        let raw_text = match self.send_chat(&endpoint, api_key, &body).await {
            Ok(text) => text,
            Err(SendChatError::BadRequest(first_err)) => {
                warn!(
                    model = %model,
                    error = %first_err,
                    "Groq rejected reasoning_effort for follow-up; retrying without it"
                );
                let fallback_body = ChatCompletionRequest {
                    model: &model,
                    temperature: 0.3,
                    max_tokens: FOLLOW_UP_MAX_TOKENS,
                    reasoning_effort: None,
                    response_format: None,
                    messages: &messages,
                };
                self.send_chat(&endpoint, api_key, &fallback_body)
                    .await
                    .map_err(SendChatError::into_core)?
            }
            Err(other) => return Err(other.into_core()),
        };

        let cleaned = strip_think_block(raw_text.trim()).trim();
        if cleaned.is_empty() {
            return Err(CoreError::AiProvider(
                "Groq returned an empty follow-up answer".to_owned(),
            ));
        }
        Ok(cleaned.to_owned())
    }

    async fn send_chat_with_json_fallback(
        &self,
        endpoint: &str,
        api_key: &str,
        model: &str,
        messages: &[ChatMessage],
    ) -> Result<Explanation, CoreError> {
        // Attempt 1: structured JSON object mode + optimal fast reasoning effort per model family.
        let primary_body = ChatCompletionRequest {
            model,
            temperature: 0.2,
            max_tokens: EXPLAIN_MAX_TOKENS,
            reasoning_effort: reasoning_effort_for_model(model),
            response_format: Some(ResponseFormat {
                kind: "json_object",
            }),
            messages,
        };

        match self.send_chat(endpoint, api_key, &primary_body).await {
            Ok(raw_text) => parse_explanation_json(&raw_text),
            Err(SendChatError::BadRequest(first_err)) => {
                warn!(
                    model = %model,
                    error = %first_err,
                    "Groq rejected strict JSON/reasoning options; retrying in plain chat mode"
                );
                let fallback_body = ChatCompletionRequest {
                    model,
                    temperature: 0.2,
                    max_tokens: EXPLAIN_MAX_TOKENS,
                    reasoning_effort: None,
                    response_format: None,
                    messages,
                };
                let raw_text = self
                    .send_chat(endpoint, api_key, &fallback_body)
                    .await
                    .map_err(SendChatError::into_core)?;
                parse_explanation_json(&raw_text)
            }
            Err(other) => Err(other.into_core()),
        }
    }

    async fn send_chat(
        &self,
        endpoint: &str,
        api_key: &str,
        body: &ChatCompletionRequest<'_>,
    ) -> Result<String, SendChatError> {
        let response = self
            .client
            .post(endpoint)
            .bearer_auth(api_key)
            .json(body)
            .send()
            .await
            .map_err(|err| {
                let core = if err.is_timeout() {
                    CoreError::AiProvider("Groq request timed out".to_owned())
                } else {
                    CoreError::AiProvider(format!("network error contacting Groq: {err}"))
                };
                SendChatError::Fatal(core)
            })?;

        let status = response.status();
        let retry_after_secs = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());

        if !status.is_success() {
            let err_body = response.text().await.unwrap_or_default();
            let classified = classify_http_error(status, retry_after_secs, &err_body);
            // Retryable 400 only when the model itself exists (don't retry missing/decommissioned models).
            let is_missing_model = err_body.contains("model_not_found")
                || err_body.contains("model_decommissioned")
                || err_body.contains("does not exist");
            if status == StatusCode::BAD_REQUEST && !is_missing_model {
                return Err(SendChatError::BadRequest(classified));
            }
            return Err(SendChatError::Fatal(classified));
        }

        let parsed: ChatCompletionResponse = response.json().await.map_err(|err| {
            SendChatError::Fatal(CoreError::AiProvider(format!(
                "failed to decode Groq response envelope: {err}"
            )))
        })?;

        parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| {
                SendChatError::Fatal(CoreError::AiProvider(
                    "Groq returned an empty completion choice".to_owned(),
                ))
            })
    }
}

impl AiProvider for GroqProvider {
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

/// Fetches live active chat-capable models from Groq (`GET /v1/models`), creating a one-off client.
pub async fn list_groq_chat_models(
    api_key: &str,
    base_url: &str,
) -> Result<Vec<String>, CoreError> {
    let client = build_http_client(Duration::from_secs(10))?;
    list_groq_chat_models_with_client(&client, api_key, base_url).await
}

/// Fetches live active chat-capable models from Groq (`GET /v1/models`) using a shared pooled client.
pub async fn list_groq_chat_models_with_client(
    client: &Client,
    api_key: &str,
    base_url: &str,
) -> Result<Vec<String>, CoreError> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(CoreError::AiAuthMissing);
    }

    let endpoint = format!("{}/v1/models", base_url.trim_end_matches('/'));
    let response = client
        .get(&endpoint)
        .bearer_auth(key)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|err| {
            CoreError::AiProvider(format!("network error listing Groq models: {err}"))
        })?;

    let status = response.status();
    if !status.is_success() {
        let err_body = response.text().await.unwrap_or_default();
        return Err(classify_http_error(status, None, &err_body));
    }

    let payload: GroqModelsResponse = response.json().await.map_err(|err| {
        CoreError::AiProvider(format!("failed to decode Groq models list: {err}"))
    })?;

    let mut models: Vec<String> = payload
        .data
        .into_iter()
        .filter(|entry| entry.active.unwrap_or(true) && is_chat_explanation_model(&entry.id))
        .map(|entry| entry.id)
        .collect();

    models.sort_by(|a, b| {
        model_priority(a)
            .cmp(&model_priority(b))
            .then_with(|| a.cmp(b))
    });
    models.dedup();
    Ok(models)
}

/// Picks the optimal low-latency `reasoning_effort` for Groq reasoning model families.
#[must_use]
pub fn reasoning_effort_for_model(model: &str) -> Option<&'static str> {
    let lower = model.trim().to_ascii_lowercase();
    if lower.starts_with("qwen/qwen3") {
        Some("none")
    } else if lower.starts_with("openai/gpt-oss") {
        Some("low")
    } else {
        None
    }
}

fn is_chat_explanation_model(model_id: &str) -> bool {
    const EXCLUDED_FRAGMENTS: &[&str] = &[
        "whisper",
        "tts",
        "orpheus",
        "playai",
        "prompt-guard",
        "safeguard",
        "llama-guard",
        "compound",
        "embedding",
        "rerank",
        "moderation",
    ];
    let lower = model_id.to_ascii_lowercase();
    !lower.is_empty() && !EXCLUDED_FRAGMENTS.iter().any(|frag| lower.contains(frag))
}

fn model_priority(model_id: &str) -> u8 {
    match model_id {
        "qwen/qwen3.8-27b" => 0,
        "openai/gpt-oss-120b" => 1,
        "openai/gpt-oss-20b" => 2,
        _ => 10,
    }
}

enum SendChatError {
    BadRequest(CoreError),
    Fatal(CoreError),
}

impl SendChatError {
    fn into_core(self) -> CoreError {
        match self {
            Self::BadRequest(err) | Self::Fatal(err) => err,
        }
    }
}

#[derive(Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    temperature: f32,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormat>,
    messages: &'a [ChatMessage],
}

#[derive(Serialize)]
struct ResponseFormat {
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct ChatCompletionResponse {
    #[serde(default)]
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
}

#[derive(Deserialize)]
struct ChatChoiceMessage {
    content: Option<String>,
}

#[derive(Deserialize)]
struct GroqModelsResponse {
    #[serde(default)]
    data: Vec<GroqModelEntry>,
}

#[derive(Deserialize)]
struct GroqModelEntry {
    id: String,
    #[serde(default)]
    active: Option<bool>,
}
