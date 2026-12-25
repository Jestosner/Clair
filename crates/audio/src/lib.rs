//! Zero-token human-authentic pronunciation pipeline for Clair:
//! 1. Permanent local disk cache (`%APPDATA%\Clair\audio\`) — instant & offline on replay.
//! 2. Real CC-licensed native-speaker recordings from Wikimedia Commons / Lingua Libre.
//! 3. Optional offline neural TTS via locally installed Piper ONNX voice models.

pub mod cache;
pub mod installer;
pub mod piper;
pub mod wikimedia;

use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use clair_core::{CoreError, LanguageCode};
use serde::{Deserialize, Serialize};
use tracing::warn;

pub use cache::{AudioCacheStats, AudioDiskCache, CachedAudioMeta};
pub use installer::{
    VoiceCatalogEntry, VoiceInstallProgress, install_voice_with_progress, remove_voice_model,
    voice_catalog_with_status,
};
pub use piper::{LocalPiperTts, PiperStatus};
pub use wikimedia::{
    DEFAULT_WIKIMEDIA_BASE_URL, WikimediaHumanAudio, clean_for_dictionary_lookup,
    pick_best_matching_title,
};

/// Identifies which backend produced a pronunciation clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    WikimediaHuman,
    PiperNeural,
}

/// Ready-to-play audio payload returned over Tauri IPC to the frontend `<audio>` player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioClip {
    pub audio_base64: String,
    pub mime_type: String,
    pub source: AudioSource,
    pub attribution: Option<String>,
    pub from_cache: bool,
}

/// Coordinates permanent disk caching, Wikimedia Commons native human recordings,
/// and optional offline Piper neural synthesis.
#[derive(Debug, Clone)]
pub struct AudioService {
    cache: AudioDiskCache,
    wikimedia: WikimediaHumanAudio,
    piper: LocalPiperTts,
}

impl AudioService {
    pub fn new(cache_dir: PathBuf, voices_dir: PathBuf) -> Result<Self, CoreError> {
        Self::with_wikimedia_base_url(cache_dir, voices_dir, DEFAULT_WIKIMEDIA_BASE_URL)
    }

    pub fn with_wikimedia_base_url(
        cache_dir: PathBuf,
        voices_dir: PathBuf,
        wikimedia_base_url: impl Into<String>,
    ) -> Result<Self, CoreError> {
        Ok(Self {
            cache: AudioDiskCache::new(cache_dir),
            wikimedia: WikimediaHumanAudio::new(wikimedia_base_url)?,
            piper: LocalPiperTts::new(voices_dir),
        })
    }

    /// Resolves authentic pronunciation audio for `phrase` in `source_lang`.
    ///
    /// Order:
    /// 1. Permanent disk cache (instant, offline, zero bandwidth).
    /// 2. Wikimedia Commons / Lingua Libre real native speaker recording.
    /// 3. Optional local Piper ONNX neural voice.
    /// 4. `Ok(None)` so the UI can cleanly fall back to Web Speech API.
    pub async fn resolve_pronunciation(
        &self,
        phrase: &str,
        source_lang: &LanguageCode,
    ) -> Result<Option<AudioClip>, CoreError> {
        let normalized = clean_for_dictionary_lookup(phrase);
        if normalized.is_empty() {
            return Ok(None);
        }

        let cache_get = self.cache.clone();
        let lang_get = source_lang.clone();
        let norm_get = normalized.clone();
        let cached_hit = tokio::task::spawn_blocking(move || cache_get.get(&lang_get, &norm_get))
            .await
            .map_err(|err| CoreError::Storage(format!("audio cache read task failed: {err}")))??;

        if let Some(hit) = cached_hit {
            return Ok(Some(AudioClip {
                audio_base64: BASE64.encode(&hit.bytes),
                mime_type: hit.meta.mime_type,
                source: hit.meta.source,
                attribution: hit.meta.attribution,
                from_cache: true,
            }));
        }

        // Try real native human speaker from Wikimedia Commons first (non-fatal if offline).
        let fetched = match self.wikimedia.fetch_exact(phrase, source_lang).await {
            Ok(Some(clip)) => Some(clip),
            Ok(None) => None,
            Err(err) => {
                warn!(error = %err, "Wikimedia human audio lookup unavailable; trying local fallback");
                None
            }
        };

        // Fallback to local offline Piper neural voice if available on disk.
        let fetched = match fetched {
            Some(clip) => Some(clip),
            None => match self.piper.synthesize(phrase.trim(), source_lang).await {
                Ok(clip) => clip,
                Err(err) => {
                    warn!(error = %err, "Local Piper TTS failed; falling back to Web Speech");
                    None
                }
            },
        };

        let Some(clip) = fetched else {
            return Ok(None);
        };

        let meta = CachedAudioMeta {
            mime_type: clip.mime_type.clone(),
            source: clip.source,
            attribution: clip.attribution.clone(),
        };
        let cache_put = self.cache.clone();
        let lang_put = source_lang.clone();
        let norm_put = normalized;
        let bytes_put = clip.bytes.clone();
        let meta_put = meta;
        match tokio::task::spawn_blocking(move || {
            cache_put.put(&lang_put, &norm_put, &bytes_put, &meta_put)
        })
        .await
        {
            Ok(Ok(())) => {}
            Ok(Err(err)) => warn!(error = %err, "failed to persist audio clip to local cache"),
            Err(err) => warn!(error = %err, "audio cache write task failed"),
        }

        Ok(Some(AudioClip {
            audio_base64: BASE64.encode(&clip.bytes),
            mime_type: clip.mime_type,
            source: clip.source,
            attribution: clip.attribution,
            from_cache: false,
        }))
    }

    pub fn cache_stats(&self) -> Result<AudioCacheStats, CoreError> {
        self.cache.stats()
    }

    pub fn clear_cache(&self) -> Result<(), CoreError> {
        self.cache.clear()
    }

    #[must_use]
    pub fn piper_status(&self, source_lang: &LanguageCode) -> PiperStatus {
        self.piper.status(source_lang)
    }

    /// Downloads and installs the Piper engine (if missing) + requested offline neural voice.
    pub async fn install_voice<F>(&self, lang: &str, on_progress: F) -> Result<String, CoreError>
    where
        F: FnMut(VoiceInstallProgress),
    {
        install_voice_with_progress(self.piper.voices_dir(), lang, on_progress).await
    }

    /// Removes an installed offline neural voice model (`.onnx` + `.onnx.json`).
    pub fn remove_voice(&self, lang: &str) -> Result<(), CoreError> {
        remove_voice_model(self.piper.voices_dir(), lang)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tempfile::TempDir;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[test]
    fn exact_match_picker_ignores_partial_or_parenthetical_lingua_libre_titles() {
        let candidates = [
            "File:LL-Q150 (fra)-Platinium12-Mbalatsara (Bonjour).wav",
            "File:LL-Q150 (fra)-Jules78120-simple comme bonjour.wav",
            "File:LL-Q150 (fra)-LoquaxFR-bonjour.wav",
        ];
        assert_eq!(
            pick_best_matching_title(&candidates, "bonjour"),
            Some("File:LL-Q150 (fra)-LoquaxFR-bonjour.wav")
        );

        let idiom_candidates = [
            "File:LL-Q150 (fra)-WikiLucas00-poser un lapin.wav",
            "File:LL-Q150 (fra)-Jérémy-Günther-Heinz Jähnick-poser un lapin.wav",
        ];
        assert_eq!(
            pick_best_matching_title(
                &idiom_candidates,
                &clean_for_dictionary_lookup("« Poser un lapin ! »")
            ),
            Some("File:LL-Q150 (fra)-WikiLucas00-poser un lapin.wav")
        );
    }

    #[tokio::test]
    async fn fetches_human_audio_once_then_serves_from_permanent_disk_cache() {
        let server = MockServer::start().await;
        let temp_cache = TempDir::new().expect("temp cache dir");
        let temp_voices = TempDir::new().expect("temp voices dir");

        let fake_wav = b"RIFF\x24\x00\x00\x00WAVEfmt ";

        // Expect search, imageinfo, and binary download to be called AT MOST ONCE.
        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .and(query_param("list", "search"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "query": {
                    "search": [
                        { "title": "File:LL-Q150 (fra)-Platinium12-other.wav" },
                        { "title": "File:LL-Q150 (fra)-WikiLucas00-poser un lapin.wav" }
                    ]
                }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/w/api.php"))
            .and(query_param("prop", "imageinfo"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "query": {
                    "pages": {
                        "123": {
                            "imageinfo": [{
                                "url": format!("{}/audio/poser_un_lapin.wav", server.uri()),
                                "mime": "audio/wav",
                                "size": fake_wav.len()
                            }]
                        }
                    }
                }
            })))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/audio/poser_un_lapin.wav"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(fake_wav.to_vec()))
            .expect(1)
            .mount(&server)
            .await;

        let service = AudioService::with_wikimedia_base_url(
            temp_cache.path().to_path_buf(),
            temp_voices.path().to_path_buf(),
            server.uri(),
        )
        .expect("audio service");

        let fr = LanguageCode::french();

        // First call -> network fetch + cache write.
        let first = service
            .resolve_pronunciation("Poser un lapin !", &fr)
            .await
            .expect("first lookup")
            .expect("human clip found");
        assert!(!first.from_cache);
        assert_eq!(first.source, AudioSource::WikimediaHuman);
        assert_eq!(first.mime_type, "audio/wav");
        assert_eq!(BASE64.decode(&first.audio_base64).expect("b64"), fake_wav);
        assert!(
            first
                .attribution
                .as_deref()
                .is_some_and(|a| a.contains("WikiLucas00"))
        );

        // Second call -> MUST hit disk cache (wiremock `.expect(1)` proves 0 extra HTTP requests!).
        let second = service
            .resolve_pronunciation("  poser   un lapin ", &fr)
            .await
            .expect("cached lookup")
            .expect("cached clip");
        assert!(second.from_cache);
        assert_eq!(second.audio_base64, first.audio_base64);

        let stats = service.cache_stats().expect("stats");
        assert_eq!(stats.clip_count, 1);
        assert_eq!(stats.total_bytes, fake_wav.len() as u64);

        service.clear_cache().expect("clear cache");
        assert_eq!(service.cache_stats().expect("cleared stats").clip_count, 0);
    }

    #[tokio::test]
    #[ignore = "hits live Wikimedia Commons API; run with `cargo test -p clair-audio -- --ignored`"]
    async fn live_wikimedia_fetches_real_french_human_idiom() {
        let temp_cache = TempDir::new().expect("temp cache");
        let temp_voices = TempDir::new().expect("temp voices");
        let service = AudioService::new(
            temp_cache.path().to_path_buf(),
            temp_voices.path().to_path_buf(),
        )
        .expect("service");

        let clip = service
            .resolve_pronunciation("poser un lapin", &LanguageCode::french())
            .await
            .expect("network call")
            .expect("expected a real French human recording for 'poser un lapin'");

        assert_eq!(clip.source, AudioSource::WikimediaHuman);
        assert!(!clip.from_cache);
        let decoded = BASE64.decode(&clip.audio_base64).expect("valid base64");
        assert!(
            decoded.len() > 10_000,
            "expected real audio bytes, got {}",
            decoded.len()
        );

        // Second call must hit permanent local disk cache.
        let cached = service
            .resolve_pronunciation("POSER UN LAPIN !", &LanguageCode::french())
            .await
            .expect("cached lookup")
            .expect("cached clip");
        assert!(cached.from_cache);
    }

    #[tokio::test]
    #[ignore = "uses locally installed Piper voice in %APPDATA%\\Clair\\voices"]
    async fn live_piper_synthesizes_full_french_sentence_offline() {
        let voices_dir = PathBuf::from(std::env::var("APPDATA").expect("APPDATA"))
            .join("Clair")
            .join("voices");
        let piper = LocalPiperTts::new(voices_dir);
        let fr = LanguageCode::french();
        let status = piper.status(&fr);
        assert!(status.binary_found, "piper.exe should be installed");
        assert!(
            status.voice_model_found,
            "French .onnx model should be installed"
        );

        let clip = piper
            .synthesize("Il m'a posé un lapin hier soir, ça alors !", &fr)
            .await
            .expect("piper run")
            .expect("synthesized wav");

        assert_eq!(clip.source, AudioSource::PiperNeural);
        assert_eq!(clip.mime_type, "audio/wav");
        assert!(
            clip.bytes.starts_with(b"RIFF"),
            "expected valid RIFF WAV header"
        );
        assert!(
            clip.bytes.len() > 20_000,
            "expected natural spoken WAV bytes, got {}",
            clip.bytes.len()
        );
    }
}
