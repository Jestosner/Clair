use clair_core::CoreError;
use serde::Serialize;

/// Structured IPC error returned from Tauri commands so the React frontend can render
/// tailored UX states (e.g., "Add Gemini API Key" CTA, rate-limit countdown, duplicate dialog).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_secs: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing_card_id: Option<String>,
}

impl CommandError {
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            code: "internal",
            message: message.into(),
            retry_after_secs: None,
            existing_card_id: None,
        }
    }
}

impl From<CoreError> for CommandError {
    fn from(err: CoreError) -> Self {
        let message = err.to_string();
        match err {
            CoreError::EmptySelection => Self {
                code: "empty_selection",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::SelectionTooLong { .. } => Self {
                code: "selection_too_long",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::InvalidLanguageCode(_) | CoreError::InvalidCardId(_) => Self {
                code: "invalid_input",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::DuplicateCard { existing_id } => Self {
                code: "duplicate_card",
                message,
                retry_after_secs: None,
                existing_card_id: Some(existing_id),
            },
            CoreError::NotFound(_) => Self {
                code: "not_found",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::AiAuthMissing => Self {
                code: "ai_auth_missing",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::AiAuthInvalid => Self {
                code: "ai_auth_invalid",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::AiRateLimited { retry_after_secs } => Self {
                code: "ai_rate_limited",
                message,
                retry_after_secs,
                existing_card_id: None,
            },
            CoreError::AiProvider(_) => Self {
                code: "ai_provider",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::Storage(_) => Self {
                code: "storage",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
            CoreError::Platform(_) => Self {
                code: "platform",
                message,
                retry_after_secs: None,
                existing_card_id: None,
            },
        }
    }
}
