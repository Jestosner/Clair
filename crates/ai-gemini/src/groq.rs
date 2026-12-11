use std::time::Duration;

use clair_core::{
    AiProvider, BoxFuture, CoreError, DEFAULT_GROQ_MODEL, ExplainRequest, Explanation,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::{classify_http_error, parse_explanation_json, prompt};

/// Official Groq OpenAI-compatible REST API host.
pub const DEFAULT_GROQ_BASE_URL: &str = "https://api.groq.com/openai";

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
}

/// Async Groq Chat Completions client implementing [`AiProvider`].
///
/// Uses `response_format: { "type": "json_object" }` so it works reliably across
/// `llama-3.3-70b-versatile`, `llama-3.1-8b-instant`, and newer Groq models.
#[derive(Debug, Clone)]
pub struct GroqProvider {
    client: Client,
    config: GroqConfig,
}

impl GroqProvider {
    pub fn new(config: GroqConfig) -> Result<Self, CoreError> {
        let client = Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(|err| {
                CoreError::AiProvider(format!("failed to build Groq HTTP client: {err}"))
            })?;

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
                "Groq model ID cannot be empty".to_owned(),
            ));
        }

        let endpoint = format!(
            "{}/v1/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );

        let body = ChatCompletionRequest {
            model,
            temperature: 0.2,
            response_format: ResponseFormat {
                kind: "json_object",
            },
            messages: vec![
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
            ],
        };

        let response = self
            .client
            .post(&endpoint)
            .bearer_auth(api_key)
            .json(&body)
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    CoreError::AiProvider("Groq request timed out".to_owned())
                } else {
                    CoreError::AiProvider(format!("network error contacting Groq: {err}"))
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

        let parsed: ChatCompletionResponse = response.json().await.map_err(|err| {
            CoreError::AiProvider(format!("failed to decode Groq response envelope: {err}"))
        })?;

        let raw_text = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .ok_or_else(|| {
                CoreError::AiProvider("Groq returned an empty completion choice".to_owned())
            })?;

        parse_explanation_json(&raw_text)
    }
}

impl AiProvider for GroqProvider {
    fn explain<'a>(
        &'a self,
        request: &'a ExplainRequest,
    ) -> BoxFuture<'a, Result<Explanation, CoreError>> {
        Box::pin(self.explain_inner(request))
    }
}

#[derive(Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    temperature: f32,
    response_format: ResponseFormat,
    messages: Vec<ChatMessage>,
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
