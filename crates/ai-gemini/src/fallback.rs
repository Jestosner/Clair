use std::sync::Arc;

use clair_core::{AiProvider, BoxFuture, CoreError, ExplainRequest, Explanation, FollowUpRequest};
use tracing::{info, warn};

/// A single provider entry inside [`FallbackAiProvider`].
pub struct ProviderEntry {
    pub label: String,
    pub provider: Arc<dyn AiProvider>,
}

/// Ordered failover chain across multiple models/providers (e.g. `gemini-4-hydrogen` ->
/// `gemini-3.8-flash` -> `gemini-3.5-flash-lite` -> `groq:qwen/qwen3.8-27b`).
///
/// Whenever a provider hits `429` rate limits, `503` high traffic, timeouts, or model errors,
/// Clair logs the failover and immediately tries the next provider in the chain.
pub struct FallbackAiProvider {
    chain: Vec<ProviderEntry>,
}

impl FallbackAiProvider {
    #[must_use]
    pub fn new(chain: Vec<ProviderEntry>) -> Self {
        Self { chain }
    }

    /// Executes the failover chain and returns both the [`Explanation`] and the winning provider's label.
    pub async fn explain_with_source(
        &self,
        request: &ExplainRequest,
    ) -> Result<(Explanation, String), CoreError> {
        if self.chain.is_empty() {
            return Err(CoreError::AiAuthMissing);
        }

        let mut last_error = CoreError::AiAuthMissing;
        let total = self.chain.len();

        for (idx, entry) in self.chain.iter().enumerate() {
            match entry.provider.explain(request).await {
                Ok(explanation) => {
                    if idx > 0 {
                        info!(
                            provider = %entry.label,
                            attempt = idx + 1,
                            "fallback AI provider succeeded"
                        );
                    }
                    return Ok((explanation, entry.label.clone()));
                }
                Err(err) => {
                    let has_next = idx + 1 < total;
                    if has_next {
                        warn!(
                            provider = %entry.label,
                            error = %err,
                            next_provider = %self.chain[idx + 1].label,
                            "AI provider failed; failing over to next provider"
                        );
                    }
                    last_error = err;
                }
            }
        }

        Err(last_error)
    }

    /// Executes a follow-up chat turn across the failover chain, returning `(reply, provider_label)`.
    pub async fn follow_up_with_source(
        &self,
        request: &FollowUpRequest,
    ) -> Result<(String, String), CoreError> {
        if self.chain.is_empty() {
            return Err(CoreError::AiAuthMissing);
        }

        let mut last_error = CoreError::AiAuthMissing;
        let total = self.chain.len();

        for (idx, entry) in self.chain.iter().enumerate() {
            match entry.provider.follow_up(request).await {
                Ok(reply) => {
                    if idx > 0 {
                        info!(
                            provider = %entry.label,
                            attempt = idx + 1,
                            "fallback AI provider answered follow-up"
                        );
                    }
                    return Ok((reply, entry.label.clone()));
                }
                Err(err) => {
                    let has_next = idx + 1 < total;
                    if has_next {
                        warn!(
                            provider = %entry.label,
                            error = %err,
                            next_provider = %self.chain[idx + 1].label,
                            "AI provider failed follow-up; failing over to next provider"
                        );
                    }
                    last_error = err;
                }
            }
        }

        Err(last_error)
    }
}

impl AiProvider for FallbackAiProvider {
    fn explain<'a>(
        &'a self,
        request: &'a ExplainRequest,
    ) -> BoxFuture<'a, Result<Explanation, CoreError>> {
        Box::pin(async move {
            let (explanation, _) = self.explain_with_source(request).await?;
            Ok(explanation)
        })
    }

    fn follow_up<'a>(
        &'a self,
        request: &'a FollowUpRequest,
    ) -> BoxFuture<'a, Result<String, CoreError>> {
        Box::pin(async move {
            let (reply, _) = self.follow_up_with_source(request).await?;
            Ok(reply)
        })
    }
}
