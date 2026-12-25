use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use clair_core::{CoreError, LanguageCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::AudioSource;

/// Default maximum total size for cached pronunciation audio files on disk (150 MiB).
pub const DEFAULT_MAX_CACHE_BYTES: u64 = 150 * 1024 * 1024;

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

/// Bounded local disk cache for downloaded native recordings and synthesized neural clips.
///
/// Storing audio once under `%APPDATA%\Clair\audio\` makes every subsequent flashcard review
/// instant, offline-capable, and zero-bandwidth while evicting oldest clips above `max_bytes`.
#[derive(Debug, Clone)]
pub struct AudioDiskCache {
    dir: PathBuf,
    max_bytes: u64,
}

impl AudioDiskCache {
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self::with_max_bytes(dir, DEFAULT_MAX_CACHE_BYTES)
    }

    #[must_use]
    pub fn with_max_bytes(dir: PathBuf, max_bytes: u64) -> Self {
        Self { dir, max_bytes }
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
        let write_result = (|| -> Result<(), CoreError> {
            fs::write(&data_tmp, bytes).map_err(|err| {
                CoreError::Storage(format!("failed to write cached audio: {err}"))
            })?;
            fs::write(&meta_tmp, meta_json).map_err(|err| {
                CoreError::Storage(format!("failed to write cached audio meta: {err}"))
            })?;
            fs::rename(&data_tmp, &data_final).map_err(|err| {
                CoreError::Storage(format!("failed to commit cached audio: {err}"))
            })?;
            fs::rename(&meta_tmp, &meta_final)
                .map_err(|err| CoreError::Storage(format!("failed to commit audio meta: {err}")))?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&data_tmp);
            let _ = fs::remove_file(&meta_tmp);
            return Err(err);
        }

        let _ = self.enforce_max_bytes(&key);
        Ok(())
    }

    fn enforce_max_bytes(&self, protected_key: &str) -> Result<(), CoreError> {
        if self.max_bytes == 0 || !self.dir.exists() {
            return Ok(());
        }

        let entries = fs::read_dir(&self.dir)
            .map_err(|err| CoreError::Storage(format!("failed to scan audio cache dir: {err}")))?;

        let mut clips: Vec<(String, PathBuf, u64, SystemTime)> = Vec::new();
        let mut total_bytes: u64 = 0;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("bin") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(meta) = entry.metadata() {
                let len = meta.len();
                let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                total_bytes = total_bytes.saturating_add(len);
                clips.push((stem.to_owned(), path, len, modified));
            }
        }

        if total_bytes <= self.max_bytes {
            return Ok(());
        }

        clips.sort_by_key(|(_, _, _, modified)| *modified);
        for (stem, bin_path, len, _) in clips {
            if total_bytes <= self.max_bytes {
                break;
            }
            if stem == protected_key {
                continue;
            }
            let _ = fs::remove_file(&bin_path);
            let _ = fs::remove_file(self.dir.join(format!("{stem}.json")));
            total_bytes = total_bytes.saturating_sub(len);
        }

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

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn evicts_oldest_audio_clips_when_over_disk_cap() {
        let dir = TempDir::new().expect("temp dir");
        let cache = AudioDiskCache::with_max_bytes(dir.path().to_path_buf(), 20);
        let fr = LanguageCode::french();
        let meta = CachedAudioMeta {
            mime_type: "audio/wav".to_owned(),
            source: AudioSource::WikimediaHuman,
            attribution: None,
        };

        cache.put(&fr, "un", &[1u8; 10], &meta).expect("put un");
        thread::sleep(Duration::from_millis(25));
        cache.put(&fr, "deux", &[2u8; 10], &meta).expect("put deux");
        thread::sleep(Duration::from_millis(25));
        cache
            .put(&fr, "trois", &[3u8; 10], &meta)
            .expect("put trois");

        let stats = cache.stats().expect("stats");
        assert!(
            stats.total_bytes <= 20,
            "cache exceeded 20 bytes: {stats:?}"
        );
        assert!(cache.get(&fr, "un").expect("get un").is_none());
        assert!(cache.get(&fr, "trois").expect("get trois").is_some());
    }
}
