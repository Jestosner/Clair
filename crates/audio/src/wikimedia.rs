use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use clair_core::{CoreError, LanguageCode, normalize_phrase};
use reqwest::Client;
use serde::Deserialize;

use crate::AudioSource;

/// Official Wikimedia Commons API host (Lingua Libre CC-licensed native human recordings).
pub const DEFAULT_WIKIMEDIA_BASE_URL: &str = "https://commons.wikimedia.org";

const USER_AGENT: &str = concat!(
    "ClairLanguageApp/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Jestosner/Clair)"
);
const MAX_AUDIO_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB guardrail per clip

/// A freshly fetched native human recording from Wikimedia Commons.
#[derive(Debug, Clone)]
pub struct FetchedAudio {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub source: AudioSource,
    pub attribution: Option<String>,
}

/// Fetches CC-licensed real native-speaker recordings from Wikimedia Commons / Lingua Libre.
///
/// Zero API keys, zero LLM tokens, supports French (`LL-Q150 (fra)`) and 9+ additional languages.
#[derive(Debug, Clone)]
pub struct WikimediaHumanAudio {
    client: Client,
    base_url: String,
}

impl WikimediaHumanAudio {
    pub fn new(base_url: impl Into<String>) -> Result<Self, CoreError> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(8))
            .build()
            .map_err(|err| {
                CoreError::Platform(format!("failed to build Wikimedia HTTP client: {err}"))
            })?;

        Ok(Self {
            client,
            base_url: base_url.into(),
        })
    }

    /// Searches Wikimedia Commons for an exact native-speaker recording of `phrase` in `source_lang`.
    /// Returns `Ok(None)` cleanly if no exact human recording exists.
    pub async fn fetch_exact(
        &self,
        phrase: &str,
        source_lang: &LanguageCode,
    ) -> Result<Option<FetchedAudio>, CoreError> {
        let query_phrase = clean_for_dictionary_lookup(phrase);
        if query_phrase.is_empty()
            || query_phrase.split_whitespace().count() > 6
            || query_phrase.chars().count() > 64
        {
            return Ok(None);
        }

        let Some(prefix) = lingua_libre_prefix(source_lang) else {
            return Ok(None);
        };

        let api_url = format!("{}/w/api.php", self.base_url.trim_end_matches('/'));
        let titles = self.search_titles(&api_url, prefix, &query_phrase).await?;
        let title_refs: Vec<&str> = titles.iter().map(String::as_str).collect();

        let Some(best_title) = pick_best_matching_title(&title_refs, &query_phrase) else {
            return Ok(None);
        };

        let Some(info) = self.fetch_image_info(&api_url, best_title).await? else {
            return Ok(None);
        };

        if info.size.is_some_and(|sz| sz > MAX_AUDIO_BYTES) {
            return Ok(None);
        }

        let Some(bytes) = self.download_audio(&info.url).await? else {
            return Ok(None);
        };

        let mime = info
            .mime
            .filter(|m| m.starts_with("audio/") || m == "application/ogg")
            .unwrap_or_else(|| "audio/wav".to_owned());

        Ok(Some(FetchedAudio {
            bytes,
            mime_type: mime,
            source: AudioSource::WikimediaHuman,
            attribution: Some(extract_speaker_attribution(best_title)),
        }))
    }

    async fn search_titles(
        &self,
        api_url: &str,
        prefix: &str,
        query_phrase: &str,
    ) -> Result<Vec<String>, CoreError> {
        let srsearch = format!("intitle:\"{prefix}\" intitle:\"{query_phrase}\"");
        let resp: SearchApiResponse = self
            .client
            .get(api_url)
            .query(&[
                ("action", "query"),
                ("list", "search"),
                ("srnamespace", "6"),
                ("srlimit", "12"),
                ("format", "json"),
                ("srsearch", srsearch.as_str()),
            ])
            .send()
            .await
            .map_err(|err| CoreError::Platform(format!("Wikimedia audio search failed: {err}")))?
            .error_for_status()
            .map_err(|err| CoreError::Platform(format!("Wikimedia API returned error: {err}")))?
            .json()
            .await
            .map_err(|err| CoreError::Platform(format!("invalid Wikimedia search JSON: {err}")))?;

        Ok(resp
            .query
            .map(|q| q.search.into_iter().map(|item| item.title).collect())
            .unwrap_or_default())
    }

    async fn fetch_image_info(
        &self,
        api_url: &str,
        title: &str,
    ) -> Result<Option<ImageInfoItem>, CoreError> {
        let resp: ImageInfoApiResponse = self
            .client
            .get(api_url)
            .query(&[
                ("action", "query"),
                ("prop", "imageinfo"),
                ("iiprop", "url|mime|size"),
                ("format", "json"),
                ("titles", title),
            ])
            .send()
            .await
            .map_err(|err| CoreError::Platform(format!("Wikimedia imageinfo failed: {err}")))?
            .error_for_status()
            .map_err(|err| CoreError::Platform(format!("Wikimedia imageinfo HTTP error: {err}")))?
            .json()
            .await
            .map_err(|err| {
                CoreError::Platform(format!("invalid Wikimedia imageinfo JSON: {err}"))
            })?;

        Ok(resp
            .query
            .and_then(|q| q.pages.into_values().next())
            .and_then(|page| page.imageinfo)
            .and_then(|mut list| list.drain(..).next()))
    }

    async fn download_audio(&self, url: &str) -> Result<Option<Vec<u8>>, CoreError> {
        let bytes = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|err| {
                CoreError::Platform(format!("failed to download Wikimedia audio: {err}"))
            })?
            .error_for_status()
            .map_err(|err| {
                CoreError::Platform(format!("Wikimedia audio download HTTP error: {err}"))
            })?
            .bytes()
            .await
            .map_err(|err| {
                CoreError::Platform(format!("failed to read Wikimedia audio bytes: {err}"))
            })?;

        if bytes.is_empty() || (bytes.len() as u64) > MAX_AUDIO_BYTES {
            return Ok(None);
        }
        Ok(Some(bytes.to_vec()))
    }
}

/// Strips outer punctuation, French guillemets, and surrounding whitespace while preserving
/// internal apostrophes and accents.
#[must_use]
pub fn clean_for_dictionary_lookup(raw: &str) -> String {
    let trimmed = raw.trim_matches(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '«' | '»' | '“' | '”' | '.' | ',' | '!' | '?' | ';' | ':' | '(' | ')'
            )
    });
    normalize_phrase(trimmed)
}

/// Maps Clair language codes to their Lingua Libre Wikimedia Commons filename prefixes.
#[must_use]
pub fn lingua_libre_prefix(lang: &LanguageCode) -> Option<&'static str> {
    match lang.as_str() {
        "fr" => Some("LL-Q150 (fra)"),
        "en" => Some("LL-Q1860 (eng)"),
        "es" => Some("LL-Q1321 (spa)"),
        "de" => Some("LL-Q188 (deu)"),
        "it" => Some("LL-Q652 (ita)"),
        "pt" => Some("LL-Q5146 (por)"),
        "ar" => Some("LL-Q13955 (ara)"),
        "ja" => Some("LL-Q5287 (jpn)"),
        "ko" => Some("LL-Q9176 (kor)"),
        "zh" => Some("LL-Q7850 (zho)"),
        _ => None,
    }
}

/// Picks the best exact-match Lingua Libre recording title for `target_normalized`.
///
/// Lingua Libre filenames follow `File:LL-Q150 (fra)-<Speaker>-<Phrase>.wav`.
/// Matching strictly on the final segment guarantees `"bonjour"` never plays
/// `"Mbalatsara (Bonjour).wav"` or `"simple comme bonjour.wav"`.
#[must_use]
pub fn pick_best_matching_title<'a>(
    titles: &[&'a str],
    target_normalized: &str,
) -> Option<&'a str> {
    let mut best: Option<(&'a str, u8)> = None;

    for &title in titles {
        let Some(ext) = Path::new(title).extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let ext_score = if ext.eq_ignore_ascii_case("wav") {
            3
        } else if ext.eq_ignore_ascii_case("ogg") || ext.eq_ignore_ascii_case("oga") {
            2
        } else if ext.eq_ignore_ascii_case("mp3") {
            1
        } else {
            continue;
        };

        let Some(recorded_phrase) = extract_recorded_phrase(title) else {
            continue;
        };

        if normalize_phrase(recorded_phrase) != target_normalized {
            continue;
        }

        if best.is_none_or(|(_, score)| ext_score > score) {
            best = Some((title, ext_score));
        }
    }

    best.map(|(title, _)| title)
}

fn extract_recorded_phrase(title: &str) -> Option<&str> {
    let without_ns = title.strip_prefix("File:").unwrap_or(title);
    let dot_idx = without_ns.rfind('.')?;
    let stem = &without_ns[..dot_idx];

    // Format: `LL-Q150 (fra)-SpeakerName-recorded phrase`
    // Speaker names occasionally contain hyphens, so take everything after the speaker separator
    // following `)-` if there are multiple segments; otherwise take after the last `-`.
    let after_lang = stem.split_once(")-").map_or(stem, |(_, rest)| rest);
    let (_, phrase) = after_lang.rsplit_once('-')?;
    Some(phrase)
}

fn extract_speaker_attribution(title: &str) -> String {
    let without_ns = title.strip_prefix("File:").unwrap_or(title);
    let stem = without_ns
        .rfind('.')
        .map_or(without_ns, |idx| &without_ns[..idx]);

    let speaker = stem
        .split_once(")-")
        .and_then(|(_, rest)| rest.rsplit_once('-'))
        .map(|(spk, _)| spk.trim())
        .filter(|s| !s.is_empty());

    match speaker {
        Some(name) => format!("Native speaker ({name}) · Lingua Libre / Wikimedia"),
        None => "Native speaker · Wikimedia Commons".to_owned(),
    }
}

#[derive(Deserialize)]
struct SearchApiResponse {
    query: Option<SearchQuery>,
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    search: Vec<SearchEntry>,
}

#[derive(Deserialize)]
struct SearchEntry {
    title: String,
}

#[derive(Deserialize)]
struct ImageInfoApiResponse {
    query: Option<ImageInfoQuery>,
}

#[derive(Deserialize)]
struct ImageInfoQuery {
    #[serde(default)]
    pages: HashMap<String, ImageInfoPage>,
}

#[derive(Deserialize)]
struct ImageInfoPage {
    imageinfo: Option<Vec<ImageInfoItem>>,
}

#[derive(Deserialize)]
struct ImageInfoItem {
    url: String,
    mime: Option<String>,
    size: Option<u64>,
}
