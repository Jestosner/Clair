use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clair_core::{AiProvider, BoxFuture, CoreError, ExplainRequest, Explanation, FollowUpRequest};
use tracing::{info, warn};

const DEFAULT_RATE_LIMIT_COOLDOWN_SECS: u64 = 30;
const MIN_COOLDOWN_SECS: u64 = 5;
const MAX_COOLDOWN_SECS: u64 = 300;

/// Thread-safe circuit-breaker tracking active `429` rate-limit cooldowns per model label.
///
/// Sharing one instance in `AppState` lets subsequent lookups skip recently rate-limited models
/// immediately instead of wasting a round-trip on a model that just returned `429`.
#[derive(Debug, Clone, Default)]
pub struct ProviderCooldowns {
    until: Arc<Mutex<HashMap<String, Instant>>>,
}

impl ProviderCooldowns {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_rate_limit(&self, label: &str, retry_after_secs: Option<u64>) {
        let secs = retry_after_secs
            .unwrap_or(DEFAULT_RATE_LIMIT_COOLDOWN_SECS)
            .clamp(MIN_COOLDOWN_SECS, MAX_COOLDOWN_SECS);
        let deadline = Instant::now() + Duration::from_secs(secs);
        if let Ok(mut guard) = self.until.lock() {
            guard.insert(label.to_owned(), deadline);
        }
    }

    pub fn clear(&self, label: &str) {
        if let Ok(mut guard) = self.until.lock() {
            guard.remove(label);
        }
    }

    /// Returns the remaining cooldown duration if `label` is currently rate-limited.
    #[must_use]
    pub fn remaining(&self, label: &str) -> Option<Duration> {
        let mut guard = self.until.lock().ok()?;
        let deadline = guard.get(label).copied()?;
        let now = Instant::now();
        if deadline > now {
            Some(deadline.duration_since(now))
        } else {
            guard.remove(label);
            None
        }
    }
}

/// A single provider entry inside [`FallbackAiProvider`].
pub struct ProviderEntry {
    pub label: String,
    /// Provider family identifier (e.g. `"gemini"` or `"groq"`). On `AiAuthInvalid`, remaining
    /// models sharing the same family are skipped because they share the same rejected API key.
    pub family: &'static str,
    pub provider: Arc<dyn AiProvider>,
}

/// Ordered failover chain across multiple models/providers (e.g. `gemini-4-hydrogen` ->
/// `gemini-3.8-flash` -> `gemini-3.5-flash-lite` -> `groq:qwen/qwen3.8-27b`).
///
/// Whenever a provider hits `429` rate limits, `503` high traffic, timeouts, or model errors,
/// Clair records cooldowns, logs the failover, and immediately tries the next eligible provider.
pub struct FallbackAiProvider {
    chain: Vec<ProviderEntry>,
    cooldowns: ProviderCooldowns,
}

impl FallbackAiProvider {
    #[must_use]
    pub fn new(chain: Vec<ProviderEntry>) -> Self {
        Self {
            chain,
            cooldowns: ProviderCooldowns::new(),
        }
    }

    #[must_use]
    pub fn with_cooldowns(chain: Vec<ProviderEntry>, cooldowns: ProviderCooldowns) -> Self {
        Self { chain, cooldowns }
    }

    /// Returns ordered indices to attempt: active (non-cooled-down) entries first, or the single
    /// soonest-expiring cooled-down entry if every provider in the chain is currently cooled down.
    fn ordered_candidates(&self) -> Vec<usize> {
        let mut active = Vec::with_capacity(self.chain.len());
        let mut soonest_cooled: Option<(usize, Duration)> = None;

        for (idx, entry) in self.chain.iter().enumerate() {
            if let Some(rem) = self.cooldowns.remaining(&entry.label) {
                if soonest_cooled.is_none_or(|(_, best)| rem < best) {
                    soonest_cooled = Some((idx, rem));
                }
            } else {
                active.push(idx);
            }
        }

        if active.is_empty()
            && let Some((idx, _)) = soonest_cooled
        {
            active.push(idx);
        }

        active
    }

    fn handle_failure(
        &self,
        entry: &ProviderEntry,
        err: &CoreError,
        failed_auth_families: &mut Vec<&'static str>,
    ) {
        match err {
            CoreError::AiRateLimited { retry_after_secs } => {
                self.cooldowns
                    .record_rate_limit(&entry.label, *retry_after_secs);
            }
            CoreError::AiAuthInvalid
                if !entry.family.is_empty() && !failed_auth_families.contains(&entry.family) =>
            {
                failed_auth_families.push(entry.family);
            }
            _ => {}
        }
    }

    /// Executes the failover chain and returns both the [`Explanation`] and the winning provider's label.
    pub async fn explain_with_source(
        &self,
        request: &ExplainRequest,
    ) -> Result<(Explanation, String), CoreError> {
        if self.chain.is_empty() {
            return Err(CoreError::AiAuthMissing);
        }

        let candidates = self.ordered_candidates();
        let mut failed_auth_families: Vec<&'static str> = Vec::new();
        let mut last_error = CoreError::AiAuthMissing;
        let mut attempted = 0usize;

        for idx in candidates {
            let entry = &self.chain[idx];
            if !entry.family.is_empty() && failed_auth_families.contains(&entry.family) {
                continue;
            }
            attempted += 1;

            match entry.provider.explain(request).await {
                Ok(explanation) => {
                    self.cooldowns.clear(&entry.label);
                    if attempted > 1 || idx > 0 {
                        info!(
                            provider = %entry.label,
                            attempt = attempted,
                            "fallback AI provider succeeded"
                        );
                    }
                    return Ok((explanation, entry.label.clone()));
                }
                Err(err) => {
                    self.handle_failure(entry, &err, &mut failed_auth_families);
                    warn!(
                        provider = %entry.label,
                        error = %err,
                        "AI provider failed; checking next eligible provider"
                    );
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

        let candidates = self.ordered_candidates();
        let mut failed_auth_families: Vec<&'static str> = Vec::new();
        let mut last_error = CoreError::AiAuthMissing;
        let mut attempted = 0usize;

        for idx in candidates {
            let entry = &self.chain[idx];
            if !entry.family.is_empty() && failed_auth_families.contains(&entry.family) {
                continue;
            }
            attempted += 1;

            match entry.provider.follow_up(request).await {
                Ok(reply) => {
                    self.cooldowns.clear(&entry.label);
                    if attempted > 1 || idx > 0 {
                        info!(
                            provider = %entry.label,
                            attempt = attempted,
                            "fallback AI provider answered follow-up"
                        );
                    }
                    return Ok((reply, entry.label.clone()));
                }
                Err(err) => {
                    self.handle_failure(entry, &err, &mut failed_auth_families);
                    warn!(
                        provider = %entry.label,
                        error = %err,
                        "AI provider failed follow-up; checking next eligible provider"
                    );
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
