use clair_core::{CoreError, SecretStore};
use keyring::{Entry, Error as KeyringError};

/// Service identifier registered in Windows Credential Manager.
pub const CREDENTIAL_SERVICE: &str = "dev.clair.desktop";

/// Canonical key name for the user's Google Gemini API key.
pub const GEMINI_API_KEY_SECRET: &str = "gemini_api_key";

/// Canonical key name for the user's Groq API key.
pub const GROQ_API_KEY_SECRET: &str = "groq_api_key";

/// Windows Credential Manager implementation of [`SecretStore`].
///
/// Secrets are encrypted by Windows DPAPI under the current user's login profile
/// and never written to SQLite or plaintext config files.
#[derive(Debug, Default, Clone)]
pub struct WindowsSecretStore {
    service: String,
}

impl WindowsSecretStore {
    #[must_use]
    pub fn new() -> Self {
        Self {
            service: CREDENTIAL_SERVICE.to_owned(),
        }
    }

    #[must_use]
    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, key: &str) -> Result<Entry, CoreError> {
        Entry::new(&self.service, key).map_err(|err| {
            CoreError::Platform(format!("failed to open credential entry '{key}': {err}"))
        })
    }
}

impl SecretStore for WindowsSecretStore {
    fn get_secret(&self, key: &str) -> Result<Option<String>, CoreError> {
        let entry = self.entry(key)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(err) => Err(CoreError::Platform(format!(
                "failed to read secret '{key}' from Credential Manager: {err}"
            ))),
        }
    }

    fn set_secret(&self, key: &str, value: &str) -> Result<(), CoreError> {
        let entry = self.entry(key)?;
        entry.set_password(value).map_err(|err| {
            CoreError::Platform(format!(
                "failed to store secret '{key}' in Credential Manager: {err}"
            ))
        })
    }

    fn delete_secret(&self, key: &str) -> Result<(), CoreError> {
        let entry = self.entry(key)?;
        match entry.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(err) => Err(CoreError::Platform(format!(
                "failed to delete secret '{key}' from Credential Manager: {err}"
            ))),
        }
    }
}
