use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use clair_core::{CoreError, LanguageCode};
use serde::Serialize;
use tokio::io::AsyncWriteExt as _;
use tokio::process::Command;
use tokio::time::timeout;
use tracing::warn;

use crate::AudioSource;
use crate::installer::{VoiceCatalogEntry, voice_catalog_with_status};
use crate::wikimedia::FetchedAudio;

/// Diagnostics exposed to Settings so the user sees whether local Piper neural TTS is active.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PiperStatus {
    pub binary_found: bool,
    pub voice_model_found: bool,
    pub voices_dir: String,
    pub active_model: Option<String>,
    pub installed_voices: Vec<String>,
    pub available_voices: Vec<VoiceCatalogEntry>,
}

/// Optional offline neural TTS backend backed by a locally installed `piper` binary + `.onnx`
/// voice model (e.g. `fr_FR-siwis-medium.onnx` placed in `%APPDATA%\Clair\voices\`).
#[derive(Debug, Clone)]
pub struct LocalPiperTts {
    voices_dir: PathBuf,
}

impl LocalPiperTts {
    #[must_use]
    pub fn new(voices_dir: PathBuf) -> Self {
        Self { voices_dir }
    }

    #[must_use]
    pub fn voices_dir(&self) -> &Path {
        &self.voices_dir
    }

    #[must_use]
    pub fn status(&self, source_lang: &LanguageCode) -> PiperStatus {
        let binary = self.find_piper_binary();
        let model = if source_lang.is_auto() && self.voices_dir.is_dir() {
            find_matching_onnx(&self.voices_dir, "")
        } else {
            self.find_voice_model(source_lang)
        };
        let installed_voices = list_installed_onnx_stems(&self.voices_dir);
        let available_voices = voice_catalog_with_status(&self.voices_dir);
        PiperStatus {
            binary_found: binary.is_some(),
            voice_model_found: model.is_some(),
            voices_dir: self.voices_dir.display().to_string(),
            active_model: model
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
            installed_voices,
            available_voices,
        }
    }

    /// Synthesizes `phrase` to WAV bytes using local Piper if both binary and voice model exist.
    /// Returns `Ok(None)` silently when Piper is not installed so callers can fall back cleanly.
    pub async fn synthesize(
        &self,
        phrase: &str,
        source_lang: &LanguageCode,
    ) -> Result<Option<FetchedAudio>, CoreError> {
        let (Some(binary), Some(model_path)) =
            (self.find_piper_binary(), self.find_voice_model(source_lang))
        else {
            return Ok(None);
        };

        let out_file = std::env::temp_dir().join(format!(
            "clair-piper-{}-{}.wav",
            std::process::id(),
            chrono_free_nonce()
        ));

        let mut cmd = Command::new(&binary);
        cmd.arg("--model")
            .arg(&model_path)
            .arg("--output_file")
            .arg(&out_file)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(bin_dir) = binary.parent() {
            cmd.current_dir(bin_dir);
        }

        // Prevent a transient black console flash when spawning piper.exe from our GUI app.
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|err| CoreError::Platform(format!("failed to launch Piper TTS: {err}")))?;

        if let Some(mut stdin) = child.stdin.take() {
            let line = format!("{phrase}\n");
            stdin.write_all(line.as_bytes()).await.map_err(|err| {
                CoreError::Platform(format!("failed to write to Piper stdin: {err}"))
            })?;
            let _ = stdin.shutdown().await;
        }

        let output = match timeout(Duration::from_secs(10), child.wait_with_output()).await {
            Ok(Ok(out)) => out,
            Ok(Err(err)) => {
                let _ = fs::remove_file(&out_file);
                return Err(CoreError::Platform(format!(
                    "Piper process wait failed: {err}"
                )));
            }
            Err(_) => {
                let _ = fs::remove_file(&out_file);
                return Err(CoreError::Platform("local Piper TTS timed out".to_owned()));
            }
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            warn!(status = ?output.status.code(), stderr = %stderr.trim(), "Piper TTS exited with error");
            let _ = fs::remove_file(&out_file);
            return Ok(None);
        }

        let bytes = fs::read(&out_file).ok();
        let _ = fs::remove_file(&out_file);

        let Some(bytes) = bytes.filter(|b| !b.is_empty()) else {
            return Ok(None);
        };

        let model_name = model_path
            .file_stem()
            .map_or_else(|| "piper".to_owned(), |s| s.to_string_lossy().into_owned());

        Ok(Some(FetchedAudio {
            bytes,
            mime_type: "audio/wav".to_owned(),
            source: AudioSource::PiperNeural,
            attribution: Some(format!("Local Neural Voice ({model_name})")),
        }))
    }

    fn find_piper_binary(&self) -> Option<PathBuf> {
        let exe_name = if cfg!(windows) { "piper.exe" } else { "piper" };
        let nested_exe = self.voices_dir.join("piper").join(exe_name);
        if nested_exe.is_file() {
            return Some(nested_exe);
        }

        let local_exe = self.voices_dir.join(exe_name);
        if local_exe.is_file() {
            return Some(local_exe);
        }

        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|dir| dir.join(exe_name))
                .find(|candidate| candidate.is_file())
        })
    }

    fn find_voice_model(&self, source_lang: &LanguageCode) -> Option<PathBuf> {
        if !self.voices_dir.is_dir() || source_lang.is_auto() {
            return None;
        }
        let lang_prefix = format!("{}_", source_lang.as_str().to_ascii_lowercase());
        find_matching_onnx(&self.voices_dir, &lang_prefix)
    }
}

fn list_installed_onnx_stems(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut stems: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("onnx"))
        .filter_map(|path| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    stems.sort();
    stems
}

fn find_matching_onnx(dir: &Path, lang_prefix: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|path| {
            path.is_file()
                && path.extension().and_then(|e| e.to_str()) == Some("onnx")
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| name.to_ascii_lowercase().starts_with(lang_prefix))
        })
        .collect();
    matches.sort();
    matches.into_iter().next()
}

fn chrono_free_nonce() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}
