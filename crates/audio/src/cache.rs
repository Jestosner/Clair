use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use clair_core::{CoreError, LanguageCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::AudioSource;

/// Metadata stored alongside each cached audio binary on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedAudioMeta {
    pub mime_type: String,
    pub source: AudioSource,
    pub attribution: Option<String>,
}

/// Raw audio bytes loaded from disk cache.
#[derive(Debug, Clone)]
pub struct CachedAudioEntry {
    pub bytes: Vec<u8>,
    pub meta: CachedAudioMeta,
}

/// Summary stats for the Settings UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioCacheStats {
    pub clip_count: u64,
    pub total_bytes: u64,
}

/// Permanent local disk cache for downloaded native recordings and synthesized neural clips.
///
/// Storing audio once under `%APPDATA%\Clair\audio\` makes every subsequent flashcard review
/// instant, offline-capable, and zero-bandwidth.
#[derive(Debug, Clone)]
pub struct AudioDiskCache {
    dir: PathBuf,
}

impl AudioDiskCache {
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    #[must_use]
    pub fn cache_key(source_lang: &LanguageCode, normalized_phrase: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(source_lang.as_str().as_bytes());
        hasher.update(b":");
        hasher.update(normalized_phrase.as_bytes());
        let digest = hasher.finalize();

        let mut hex = String::with_capacity(digest.len() * 2);
        for byte in digest {
            let _ = write!(hex, "{byte:02x}");
        }
        hex
    }

    pub fn get(
        &self,
        source_lang: &LanguageCode,
        normalized_phrase: &str,
    ) -> Result<Option<CachedAudioEntry>, CoreError> {
        let key = Self::cache_key(source_lang, normalized_phrase);
        let data_path = self.dir.join(format!("{key}.bin"));
        let meta_path = self.dir.join(format!("{key}.json"));

        if !data_path.exists() || !meta_path.exists() {
            return Ok(None);
        }

        let meta_raw = fs::read_to_string(&meta_path)
            .map_err(|err| CoreError::Storage(format!("failed to read audio cache meta: {err}")))?;
        let meta: CachedAudioMeta = serde_json::from_str(&meta_raw).map_err(|err| {
            CoreError::Storage(format!("corrupt audio cache metadata '{key}': {err}"))
        })?;
        let bytes = fs::read(&data_path).map_err(|err| {
            CoreError::Storage(format!("failed to read cached audio clip: {err}"))
        })?;

        if bytes.is_empty() {
            return Ok(None);
        }

        Ok(Some(CachedAudioEntry { bytes, meta }))
    }

    pub fn put(
        &self,
        source_lang: &LanguageCode,
        normalized_phrase: &str,
        bytes: &[u8],
        meta: &CachedAudioMeta,
    ) -> Result<(), CoreError> {
        fs::create_dir_all(&self.dir).map_err(|err| {
            CoreError::Storage(format!(
                "failed to create audio cache directory '{}': {err}",
                self.dir.display()
            ))
        })?;

        let key = Self::cache_key(source_lang, normalized_phrase);
        let data_tmp = self.dir.join(format!("{key}.bin.tmp"));
        let data_final = self.dir.join(format!("{key}.bin"));
        let meta_tmp = self.dir.join(format!("{key}.json.tmp"));
        let meta_final = self.dir.join(format!("{key}.json"));

        let meta_json = serde_json::to_string(meta)
            .map_err(|err| CoreError::Storage(format!("failed to serialize audio meta: {err}")))?;

        // Write to temp files then rename so a crash never leaves a half-written audio clip.
        fs::write(&data_tmp, bytes)
            .map_err(|err| CoreError::Storage(format!("failed to write cached audio: {err}")))?;
        fs::write(&meta_tmp, meta_json).map_err(|err| {
            CoreError::Storage(format!("failed to write cached audio meta: {err}"))
        })?;

        fs::rename(&data_tmp, &data_final)
            .map_err(|err| CoreError::Storage(format!("failed to commit cached audio: {err}")))?;
        fs::rename(&meta_tmp, &meta_final)
            .map_err(|err| CoreError::Storage(format!("failed to commit audio meta: {err}")))?;

        Ok(())
    }

    pub fn stats(&self) -> Result<AudioCacheStats, CoreError> {
        if !self.dir.exists() {
            return Ok(AudioCacheStats::default());
        }

        let mut stats = AudioCacheStats::default();
        let entries = fs::read_dir(&self.dir)
            .map_err(|err| CoreError::Storage(format!("failed to read audio cache dir: {err}")))?;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("bin") {
                stats.clip_count += 1;
                if let Ok(meta) = entry.metadata() {
                    stats.total_bytes += meta.len();
                }
            }
        }
        Ok(stats)
    }

    pub fn clear(&self) -> Result<(), CoreError> {
        if !self.dir.exists() {
            return Ok(());
        }

        let entries = fs::read_dir(&self.dir)
            .map_err(|err| CoreError::Storage(format!("failed to read audio cache dir: {err}")))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let _ = fs::remove_file(path);
            }
        }
        Ok(())
    }
}
