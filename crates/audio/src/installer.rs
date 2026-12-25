use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use clair_core::CoreError;
use reqwest::Client;
use serde::Serialize;
use tokio::task::spawn_blocking;
use zip::ZipArchive;

/// Official Windows x64 Piper neural TTS release archive (~22 MB).
pub const DEFAULT_PIPER_ZIP_URL: &str =
    "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip";

/// Official Hugging Face base URL for Piper ONNX neural voices (`v1.0.0` release).
pub const DEFAULT_VOICES_BASE_URL: &str =
    "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0";

const USER_AGENT: &str = concat!(
    "ClairLanguageApp/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Jestosner/Clair)"
);
const PROGRESS_EMIT_STEP_BYTES: u64 = 256 * 1024;

/// Static catalog definition for an installable offline neural voice model.
#[derive(Debug, Clone, Copy)]
pub struct VoiceSpec {
    pub lang: &'static str,
    pub label: &'static str,
    pub model_id: &'static str,
    pub repo_path: &'static str,
    pub size_mb: u32,
}

/// All verified one-click offline Piper neural voices supported by Clair.
pub const VOICE_CATALOG: &[VoiceSpec] = &[
    VoiceSpec {
        lang: "fr",
        label: "French (Siwis)",
        model_id: "fr_FR-siwis-medium",
        repo_path: "fr/fr_FR/siwis/medium/fr_FR-siwis-medium",
        size_mb: 63,
    },
    VoiceSpec {
        lang: "ar",
        label: "Arabic (Kareem)",
        model_id: "ar_JO-kareem-medium",
        repo_path: "ar/ar_JO/kareem/medium/ar_JO-kareem-medium",
        size_mb: 63,
    },
    VoiceSpec {
        lang: "en",
        label: "English (Amy)",
        model_id: "en_US-amy-medium",
        repo_path: "en/en_US/amy/medium/en_US-amy-medium",
        size_mb: 63,
    },
    VoiceSpec {
        lang: "es",
        label: "Spanish (Davefx)",
        model_id: "es_ES-davefx-medium",
        repo_path: "es/es_ES/davefx/medium/es_ES-davefx-medium",
        size_mb: 63,
    },
    VoiceSpec {
        lang: "de",
        label: "German (Thorsten)",
        model_id: "de_DE-thorsten-medium",
        repo_path: "de/de_DE/thorsten/medium/de_DE-thorsten-medium",
        size_mb: 63,
    },
    VoiceSpec {
        lang: "it",
        label: "Italian (Paola)",
        model_id: "it_IT-paola-medium",
        repo_path: "it/it_IT/paola/medium/it_IT-paola-medium",
        size_mb: 64,
    },
];

/// UI-facing catalog entry with live installation status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceCatalogEntry {
    pub lang: String,
    pub label: String,
    pub model_id: String,
    pub size_mb: u32,
    pub installed: bool,
}

/// Live progress snapshot emitted during one-click voice download & installation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInstallProgress {
    pub lang: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
}

/// Looks up a supported voice specification by ISO 639-1 language code.
#[must_use]
pub fn find_voice_spec(lang: &str) -> Option<&'static VoiceSpec> {
    let normalized = lang.trim().to_ascii_lowercase();
    VOICE_CATALOG.iter().find(|spec| spec.lang == normalized)
}

/// Lists all supported voices along with whether each `.onnx` file is already installed.
#[must_use]
pub fn voice_catalog_with_status(voices_dir: &Path) -> Vec<VoiceCatalogEntry> {
    VOICE_CATALOG
        .iter()
        .map(|spec| {
            let onnx_path = voices_dir.join(format!("{}.onnx", spec.model_id));
            VoiceCatalogEntry {
                lang: spec.lang.to_owned(),
                label: spec.label.to_owned(),
                model_id: spec.model_id.to_owned(),
                size_mb: spec.size_mb,
                installed: onnx_path.is_file(),
            }
        })
        .collect()
}

/// Downloads and installs the Piper engine (if missing) and the requested neural voice model
/// directly inside `voices_dir`, streaming live progress updates without any external scripts.
pub async fn install_voice_with_progress<F>(
    voices_dir: &Path,
    lang: &str,
    on_progress: F,
) -> Result<String, CoreError>
where
    F: FnMut(VoiceInstallProgress),
{
    install_voice_from_urls(
        voices_dir,
        lang,
        DEFAULT_PIPER_ZIP_URL,
        DEFAULT_VOICES_BASE_URL,
        on_progress,
    )
    .await
}

/// Testable core installer with injectable `piper_zip_url` and `voices_base_url`.
pub async fn install_voice_from_urls<F>(
    voices_dir: &Path,
    lang: &str,
    piper_zip_url: &str,
    voices_base_url: &str,
    mut on_progress: F,
) -> Result<String, CoreError>
where
    F: FnMut(VoiceInstallProgress),
{
    let spec = find_voice_spec(lang).ok_or_else(|| {
        CoreError::Platform(format!(
            "unsupported offline voice language '{lang}'; choose fr, ar, en, es, de, or it"
        ))
    })?;

    fs::create_dir_all(voices_dir).map_err(|err| {
        CoreError::Platform(format!(
            "failed to create voices folder '{}': {err}",
            voices_dir.display()
        ))
    })?;

    let client = Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(|err| {
            CoreError::Platform(format!("failed to build voice download client: {err}"))
        })?;

    let exe_name = if cfg!(windows) { "piper.exe" } else { "piper" };
    let piper_exe = voices_dir.join("piper").join(exe_name);
    let alt_piper_exe = voices_dir.join(exe_name);

    // Step 1: Install Piper engine once if not already present.
    if !piper_exe.is_file() && !alt_piper_exe.is_file() {
        let zip_dest = voices_dir.join("piper-engine.zip");
        download_file_atomic(
            &client,
            piper_zip_url,
            &zip_dest,
            spec.lang,
            "Downloading Piper engine…",
            0,
            25,
            &mut on_progress,
        )
        .await?;

        on_progress(VoiceInstallProgress {
            lang: spec.lang.to_owned(),
            stage: "Extracting Piper engine…".to_owned(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: 27,
        });

        let extract_zip = zip_dest.clone();
        let extract_dir = voices_dir.to_path_buf();
        let extract_res =
            spawn_blocking(move || extract_zip_archive(&extract_zip, &extract_dir)).await;
        let _ = fs::remove_file(&zip_dest);
        match extract_res {
            Ok(Ok(())) => {}
            Ok(Err(err)) => return Err(err),
            Err(join_err) => {
                return Err(CoreError::Platform(format!(
                    "Piper extraction worker failed: {join_err}"
                )));
            }
        }
    }

    // Step 2: Download neural voice `.onnx` model (~63 MB) atomically.
    let base = voices_base_url.trim_end_matches('/');
    let onnx_dest = voices_dir.join(format!("{}.onnx", spec.model_id));
    if !onnx_dest.is_file() {
        let onnx_url = format!("{base}/{}.onnx", spec.repo_path);
        let stage = format!("Downloading {} voice…", spec.label);
        download_file_atomic(
            &client,
            &onnx_url,
            &onnx_dest,
            spec.lang,
            &stage,
            30,
            95,
            &mut on_progress,
        )
        .await?;
    }

    // Step 3: Download voice metadata `.onnx.json` (~5 KB) atomically.
    let json_dest = voices_dir.join(format!("{}.onnx.json", spec.model_id));
    if !json_dest.is_file() {
        let json_url = format!("{base}/{}.onnx.json", spec.repo_path);
        download_file_atomic(
            &client,
            &json_url,
            &json_dest,
            spec.lang,
            "Finalizing voice configuration…",
            95,
            99,
            &mut on_progress,
        )
        .await?;
    }

    on_progress(VoiceInstallProgress {
        lang: spec.lang.to_owned(),
        stage: format!("{} voice ready", spec.label),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 100,
    });

    Ok(spec.model_id.to_owned())
}

/// Removes an installed voice's `.onnx` and `.onnx.json` files while keeping `piper.exe`
/// intact for any other installed languages.
pub fn remove_voice_model(voices_dir: &Path, lang: &str) -> Result<(), CoreError> {
    let spec = find_voice_spec(lang).ok_or_else(|| {
        CoreError::Platform(format!("unsupported offline voice language '{lang}'"))
    })?;

    for suffix in ["onnx", "onnx.json"] {
        let path = voices_dir.join(format!("{}.{suffix}", spec.model_id));
        if path.is_file() {
            fs::remove_file(&path).map_err(|err| {
                CoreError::Platform(format!(
                    "failed to remove voice file '{}': {err}",
                    path.display()
                ))
            })?;
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn download_file_atomic<F>(
    client: &Client,
    url: &str,
    dest: &Path,
    lang: &str,
    stage: &str,
    start_pct: u8,
    end_pct: u8,
    on_progress: &mut F,
) -> Result<(), CoreError>
where
    F: FnMut(VoiceInstallProgress),
{
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|err| CoreError::Platform(format!("download failed for '{stage}': {err}")))?;

    let status = response.status();
    if !status.is_success() {
        return Err(CoreError::Platform(format!(
            "voice server returned HTTP {status} for {url}"
        )));
    }

    let total_bytes = response.content_length();
    let part_path = temp_part_path(dest);
    let mut file = File::create(&part_path).map_err(|err| {
        CoreError::Platform(format!(
            "failed to create temp file '{}': {err}",
            part_path.display()
        ))
    })?;

    let mut downloaded: u64 = 0;
    let mut last_emitted: u64 = 0;

    on_progress(VoiceInstallProgress {
        lang: lang.to_owned(),
        stage: stage.to_owned(),
        downloaded_bytes: 0,
        total_bytes,
        percent: start_pct,
    });

    while let Some(chunk) = response.chunk().await.map_err(|err| {
        let _ = fs::remove_file(&part_path);
        CoreError::Platform(format!("download interrupted during '{stage}': {err}"))
    })? {
        if let Err(err) = file.write_all(&chunk) {
            let _ = fs::remove_file(&part_path);
            return Err(CoreError::Platform(format!(
                "failed writing voice data to disk: {err}"
            )));
        }

        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded.saturating_sub(last_emitted) >= PROGRESS_EMIT_STEP_BYTES {
            last_emitted = downloaded;
            let pct = scale_percent(downloaded, total_bytes, start_pct, end_pct);
            on_progress(VoiceInstallProgress {
                lang: lang.to_owned(),
                stage: stage.to_owned(),
                downloaded_bytes: downloaded,
                total_bytes,
                percent: pct,
            });
        }
    }

    file.flush().map_err(|err| {
        let _ = fs::remove_file(&part_path);
        CoreError::Platform(format!("failed flushing voice download: {err}"))
    })?;
    drop(file);

    if downloaded == 0 {
        let _ = fs::remove_file(&part_path);
        return Err(CoreError::Platform(format!(
            "downloaded file was empty for '{stage}'"
        )));
    }

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part_path, dest).map_err(|err| {
        let _ = fs::remove_file(&part_path);
        CoreError::Platform(format!(
            "failed finalizing voice file '{}': {err}",
            dest.display()
        ))
    })?;

    on_progress(VoiceInstallProgress {
        lang: lang.to_owned(),
        stage: stage.to_owned(),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.or(Some(downloaded)),
        percent: end_pct,
    });

    Ok(())
}

fn temp_part_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

fn scale_percent(downloaded: u64, total: Option<u64>, start: u8, end: u8) -> u8 {
    let span = u64::from(end.saturating_sub(start));
    let Some(total) = total.filter(|&t| t > 0) else {
        return start;
    };
    let delta = downloaded.saturating_mul(span) / total;
    let delta_u8 = u8::try_from(delta.min(span)).unwrap_or(end.saturating_sub(start));
    start.saturating_add(delta_u8).min(end)
}

fn extract_zip_archive(zip_path: &Path, target_dir: &Path) -> Result<(), CoreError> {
    let file = File::open(zip_path)
        .map_err(|err| CoreError::Platform(format!("failed to open Piper ZIP archive: {err}")))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|err| CoreError::Platform(format!("corrupt Piper ZIP archive: {err}")))?;

    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).map_err(|err| {
            CoreError::Platform(format!(
                "failed reading entry {idx} in Piper archive: {err}"
            ))
        })?;

        // `enclosed_name` protects strictly against Zip Slip (`../`) path traversal.
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let out_path = target_dir.join(rel_path);

        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|err| {
                CoreError::Platform(format!(
                    "failed creating directory '{}': {err}",
                    out_path.display()
                ))
            })?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|err| {
                    CoreError::Platform(format!(
                        "failed creating directory '{}': {err}",
                        parent.display()
                    ))
                })?;
            }
            let mut out_file = File::create(&out_path).map_err(|err| {
                CoreError::Platform(format!("failed extracting '{}': {err}", out_path.display()))
            })?;
            io::copy(&mut entry, &mut out_file).map_err(|err| {
                CoreError::Platform(format!(
                    "failed writing extracted file '{}': {err}",
                    out_path.display()
                ))
            })?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn build_fake_piper_zip() -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            let exe_name = if cfg!(windows) {
                "piper/piper.exe"
            } else {
                "piper/piper"
            };
            zip.start_file(exe_name, opts).expect("start exe");
            zip.write_all(b"fake-piper-binary").expect("write exe");
            zip.finish().expect("finish zip");
        }
        buf.into_inner()
    }

    #[tokio::test]
    async fn downloads_extracts_and_removes_voice_atomically() {
        let server = MockServer::start().await;
        let temp = TempDir::new().expect("temp dir");
        let zip_bytes = build_fake_piper_zip();

        Mock::given(method("GET"))
            .and(path("/piper.zip"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(zip_bytes))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path(
                "/voices/ar/ar_JO/kareem/medium/ar_JO-kareem-medium.onnx",
            ))
            .respond_with(
                ResponseTemplate::new(200).set_body_bytes(b"fake-onnx-model-bytes".to_vec()),
            )
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path(
                "/voices/ar/ar_JO/kareem/medium/ar_JO-kareem-medium.onnx.json",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"{\"audio\":{}}".to_vec()))
            .expect(1)
            .mount(&server)
            .await;

        let mut progress_events = Vec::new();
        let model_id = install_voice_from_urls(
            temp.path(),
            "ar",
            &format!("{}/piper.zip", server.uri()),
            &format!("{}/voices", server.uri()),
            |p| progress_events.push(p),
        )
        .await
        .expect("voice install should succeed");

        assert_eq!(model_id, "ar_JO-kareem-medium");
        assert!(temp.path().join("ar_JO-kareem-medium.onnx").is_file());
        assert!(temp.path().join("ar_JO-kareem-medium.onnx.json").is_file());
        assert_eq!(progress_events.last().map(|p| p.percent), Some(100));

        let catalog = voice_catalog_with_status(temp.path());
        assert!(catalog.iter().any(|c| c.lang == "ar" && c.installed));
        assert!(catalog.iter().any(|c| c.lang == "fr" && !c.installed));

        remove_voice_model(temp.path(), "ar").expect("remove voice");
        assert!(!temp.path().join("ar_JO-kareem-medium.onnx").exists());
        assert!(!temp.path().join("ar_JO-kareem-medium.onnx.json").exists());
    }
}
