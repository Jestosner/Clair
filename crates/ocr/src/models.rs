//! Catalog and atomic on-demand installer for Clair's local ONNX Runtime and `PaddleOCR` PP-OCRv5
//! mobile language packs.
//!
//! Layout under `%APPDATA%\Clair\ocr\`:
//! - `runtime/onnxruntime.dll` (+ `onnxruntime_providers_shared.dll`) — shared CPU ONNX Runtime (~15 MB on disk, ~12 MB download)
//! - `det/inference.onnx` — shared universal `DBNet` text detector (~5 MB)
//! - `rec-<script>/inference.onnx` + `dict.txt` — individual per-script language packs (~8–16 MB each)

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use clair_core::CoreError;
use reqwest::Client;
use serde::Serialize;
use tokio::task::spawn_blocking;
use zip::ZipArchive;

/// Official Hugging Face base URL for `PaddlePaddle` PP-OCRv5 ONNX exports (Apache 2.0).
pub const DEFAULT_HF_BASE_URL: &str = "https://huggingface.co";

/// Official Microsoft ONNX Runtime v1.24.4 Windows x64 wheel (~12 MB) from `PyPI`'s immutable CDN.
///
/// We extract strictly the native C/C++ runtime DLLs (`onnxruntime.dll` and
/// `onnxruntime_providers_shared.dll`) and discard all Python files immediately, avoiding the
/// 71 MB GitHub zip (which bundles a 66 MB `.pdb` debug symbol file) and keeping Clair's installer
/// free of any embedded ONNX Runtime or `DirectML.dll`.
pub const DEFAULT_ORT_ARCHIVE_URL: &str = "https://files.pythonhosted.org/packages/8b/f4/6b89e297b93704345f0f3f8c62229bee323ef25682a3f9b4f89a39324950/onnxruntime-1.24.4-cp312-cp312-win_amd64.whl";

/// Approximate download size (MB) of the shared ONNX Runtime package.
pub const RUNTIME_APPROX_MB: u32 = 12;

const USER_AGENT: &str = concat!(
    "ClairLanguageApp/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Jestosner/Clair)"
);
const PROGRESS_EMIT_STEP_BYTES: u64 = 256 * 1024;
const RUNTIME_DIR_NAME: &str = "runtime";

/// Recognition script family supported by Clair's auto-language-detecting local OCR engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OcrScript {
    /// 32 Latin-script languages (French, English, Spanish, German, Italian, Portuguese, etc.).
    Latin,
    /// Arabic, Persian/Farsi, and Urdu.
    Arabic,
    /// Chinese (Simplified & Traditional), Japanese (Kanji/Hiragana/Katakana), and English.
    Cjk,
    /// Russian, Ukrainian, Bulgarian, Belarusian, and other Cyrillic scripts.
    Cyrillic,
    /// Korean (Hangul) and English.
    Korean,
}

impl OcrScript {
    /// Ordered list of all supported OCR script packs.
    pub const ALL: &'static [Self] = &[
        Self::Latin,
        Self::Arabic,
        Self::Cjk,
        Self::Cyrillic,
        Self::Korean,
    ];

    /// Parses a script slug (`latin`, `arabic`, `cjk`, `cyrillic`, `korean`) case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "latin" => Some(Self::Latin),
            "arabic" | "ar" => Some(Self::Arabic),
            "cjk" | "zh" | "ja" => Some(Self::Cjk),
            "cyrillic" | "ru" => Some(Self::Cyrillic),
            "korean" | "ko" => Some(Self::Korean),
            _ => None,
        }
    }

    /// Short canonical identifier slug used in IPC, logs, and diagnostics.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Latin => "latin",
            Self::Arabic => "arabic",
            Self::Cjk => "cjk",
            Self::Cyrillic => "cyrillic",
            Self::Korean => "korean",
        }
    }

    /// Directory slug under `%APPDATA%\Clair\ocr\`.
    #[must_use]
    pub const fn dir_name(self) -> &'static str {
        match self {
            Self::Latin => "rec-latin",
            Self::Arabic => "rec-arabic",
            Self::Cjk => "rec-cjk",
            Self::Cyrillic => "rec-cyrillic",
            Self::Korean => "rec-korean",
        }
    }

    /// Static model specification for this script pack.
    #[must_use]
    pub const fn spec(self) -> &'static OcrModelSpec {
        match self {
            Self::Latin => &REC_MODEL_SPECS[0].1,
            Self::Arabic => &REC_MODEL_SPECS[1].1,
            Self::Cjk => &REC_MODEL_SPECS[2].1,
            Self::Cyrillic => &REC_MODEL_SPECS[3].1,
            Self::Korean => &REC_MODEL_SPECS[4].1,
        }
    }
}

/// Static specification for one `PaddleOCR` ONNX model directory (`inference.onnx` + `dict.txt`).
#[derive(Debug, Clone, Copy)]
pub struct OcrModelSpec {
    pub dir_name: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub hf_repo: &'static str,
    pub approx_mb: u32,
}

/// Shared universal `DBNet` text detector (works across all languages and scripts).
pub const DET_MODEL_SPEC: OcrModelSpec = OcrModelSpec {
    dir_name: "det",
    label: "Universal text detector",
    description: "Shared text region detector for all languages",
    hf_repo: "PaddlePaddle/PP-OCRv5_mobile_det_onnx",
    approx_mb: 5,
};

/// Ordered multilingual PP-OCRv5 mobile recognition models.
pub const REC_MODEL_SPECS: &[(OcrScript, OcrModelSpec)] = &[
    (
        OcrScript::Latin,
        OcrModelSpec {
            dir_name: "rec-latin",
            label: "Latin & European",
            description: "French, English, Spanish, German, Italian, Portuguese & 26 more",
            hf_repo: "PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx",
            approx_mb: 8,
        },
    ),
    (
        OcrScript::Arabic,
        OcrModelSpec {
            dir_name: "rec-arabic",
            label: "Arabic",
            description: "Arabic, Persian (Farsi), and Urdu",
            hf_repo: "PaddlePaddle/arabic_PP-OCRv5_mobile_rec_onnx",
            approx_mb: 8,
        },
    ),
    (
        OcrScript::Cjk,
        OcrModelSpec {
            dir_name: "rec-cjk",
            label: "Chinese & Japanese",
            description: "Simplified & Traditional Chinese, Kanji, Hiragana, Katakana",
            hf_repo: "PaddlePaddle/PP-OCRv5_mobile_rec_onnx",
            approx_mb: 16,
        },
    ),
    (
        OcrScript::Cyrillic,
        OcrModelSpec {
            dir_name: "rec-cyrillic",
            label: "Cyrillic",
            description: "Russian, Ukrainian, Bulgarian, Serbian & more",
            hf_repo: "PaddlePaddle/cyrillic_PP-OCRv5_mobile_rec_onnx",
            approx_mb: 8,
        },
    ),
    (
        OcrScript::Korean,
        OcrModelSpec {
            dir_name: "rec-korean",
            label: "Korean",
            description: "Hangul and mixed Korean text",
            hf_repo: "PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx",
            approx_mb: 13,
        },
    ),
];

/// UI-facing OCR language pack entry with live installation status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrLanguageEntry {
    pub id: String,
    pub label: String,
    pub description: String,
    pub size_mb: u32,
    pub installed: bool,
}

/// Complete local OCR runtime & language-pack installation status shown in Extras.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrStatus {
    pub runtime_installed: bool,
    pub detector_installed: bool,
    pub engine_ready: bool,
    pub models_dir: String,
    pub installed_bytes: u64,
    pub installed_languages: Vec<String>,
    pub available_languages: Vec<OcrLanguageEntry>,
}

/// Live progress snapshot emitted during local OCR runtime or language-pack downloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrDownloadProgress {
    pub lang: String,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
}

/// Expected path to the dynamically loaded ONNX Runtime shared library under `models_dir`.
#[must_use]
pub fn runtime_library_path(models_dir: &Path) -> PathBuf {
    let filename = format!(
        "{}onnxruntime{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    models_dir.join(RUNTIME_DIR_NAME).join(filename)
}

/// Returns `true` when the shared ONNX Runtime DLL is installed locally.
#[must_use]
pub fn is_runtime_installed(models_dir: &Path) -> bool {
    runtime_library_path(models_dir).is_file()
}

/// Returns `true` when the shared universal `DBNet` detector is installed locally.
#[must_use]
pub fn is_detector_installed(models_dir: &Path) -> bool {
    is_model_installed(models_dir, &DET_MODEL_SPEC)
}

/// Checks whether a single model directory already contains all required local files
/// (`inference.onnx` + `dict.txt` for recognizers, or `inference.onnx` for the detector).
#[must_use]
pub fn is_model_installed(models_dir: &Path, spec: &OcrModelSpec) -> bool {
    let dir = models_dir.join(spec.dir_name);
    if spec.dir_name == DET_MODEL_SPEC.dir_name {
        dir.join("inference.onnx").is_file()
    } else {
        dir.join("inference.onnx").is_file() && dir.join("dict.txt").is_file()
    }
}

/// Checks whether a specific OCR script pack is installed locally.
#[must_use]
pub fn is_script_installed(models_dir: &Path, script: OcrScript) -> bool {
    is_model_installed(models_dir, script.spec())
}

/// Lists all currently installed OCR script packs in canonical order.
#[must_use]
pub fn installed_scripts(models_dir: &Path) -> Vec<OcrScript> {
    OcrScript::ALL
        .iter()
        .copied()
        .filter(|&script| is_script_installed(models_dir, script))
        .collect()
}

/// Returns `true` when the shared OCR runtime, detector, and at least one script pack are cached.
#[must_use]
pub fn is_ocr_ready(models_dir: &Path) -> bool {
    is_runtime_installed(models_dir)
        && is_detector_installed(models_dir)
        && !installed_scripts(models_dir).is_empty()
}

/// Builds the full UI status snapshot for the local OCR directory.
#[must_use]
pub fn ocr_status(models_dir: &Path) -> OcrStatus {
    let runtime_installed = is_runtime_installed(models_dir);
    let detector_installed = is_detector_installed(models_dir);
    let available_languages: Vec<OcrLanguageEntry> = REC_MODEL_SPECS
        .iter()
        .map(|(script, spec)| OcrLanguageEntry {
            id: script.label().to_owned(),
            label: spec.label.to_owned(),
            description: spec.description.to_owned(),
            size_mb: spec.approx_mb,
            installed: is_model_installed(models_dir, spec),
        })
        .collect();
    let installed_languages = available_languages
        .iter()
        .filter(|entry| entry.installed)
        .map(|entry| entry.id.clone())
        .collect();

    OcrStatus {
        runtime_installed,
        detector_installed,
        engine_ready: runtime_installed && detector_installed,
        models_dir: models_dir.display().to_string(),
        installed_bytes: dir_size_bytes(models_dir),
        installed_languages,
        available_languages,
    }
}

/// Ensures the shared OCR runtime (`onnxruntime.dll`) and universal text detector (`det`) are
/// installed locally without downloading any extra language packs.
pub async fn ensure_engine_installed<F>(models_dir: &Path, on_progress: F) -> Result<(), CoreError>
where
    F: FnMut(OcrDownloadProgress),
{
    install_components_from_urls(
        models_dir,
        None,
        DEFAULT_ORT_ARCHIVE_URL,
        DEFAULT_HF_BASE_URL,
        on_progress,
    )
    .await
}

/// Downloads and installs the shared OCR engine (if missing) plus the requested script pack
/// atomically under `models_dir`.
pub async fn install_ocr_language_with_progress<F>(
    models_dir: &Path,
    script: OcrScript,
    on_progress: F,
) -> Result<(), CoreError>
where
    F: FnMut(OcrDownloadProgress),
{
    install_ocr_language_from_urls(
        models_dir,
        script,
        DEFAULT_ORT_ARCHIVE_URL,
        DEFAULT_HF_BASE_URL,
        on_progress,
    )
    .await
}

/// Testable installer accepting custom `ort_archive_url` and `hf_base_url`.
pub async fn install_ocr_language_from_urls<F>(
    models_dir: &Path,
    script: OcrScript,
    ort_archive_url: &str,
    hf_base_url: &str,
    on_progress: F,
) -> Result<(), CoreError>
where
    F: FnMut(OcrDownloadProgress),
{
    install_components_from_urls(
        models_dir,
        Some(script),
        ort_archive_url,
        hf_base_url,
        on_progress,
    )
    .await
}

async fn install_components_from_urls<F>(
    models_dir: &Path,
    target_script: Option<OcrScript>,
    ort_archive_url: &str,
    hf_base_url: &str,
    mut on_progress: F,
) -> Result<(), CoreError>
where
    F: FnMut(OcrDownloadProgress),
{
    let need_runtime = !is_runtime_installed(models_dir);
    let need_detector = !is_detector_installed(models_dir);
    let need_script = target_script.filter(|&s| !is_script_installed(models_dir, s));
    let lang_slug = target_script.map_or("engine", OcrScript::label);

    if !need_runtime && !need_detector && need_script.is_none() {
        on_progress(OcrDownloadProgress {
            lang: lang_slug.to_owned(),
            stage: "Local OCR ready".to_owned(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: 100,
        });
        return Ok(());
    }

    fs::create_dir_all(models_dir).map_err(|err| {
        CoreError::Platform(format!(
            "failed to create local OCR directory '{}': {err}",
            models_dir.display()
        ))
    })?;

    let client = build_ocr_http_client()?;

    let mut specs_to_download: Vec<&OcrModelSpec> = Vec::with_capacity(2);
    if need_detector {
        specs_to_download.push(&DET_MODEL_SPEC);
    }
    if let Some(script) = need_script {
        specs_to_download.push(script.spec());
    }

    let models_mb: u32 = specs_to_download.iter().map(|s| s.approx_mb).sum();
    let total_mb = (if need_runtime { RUNTIME_APPROX_MB } else { 0 })
        .saturating_add(models_mb)
        .max(1);
    let mut completed_mb: u32 = 0;

    // Step 1: Shared ONNX Runtime DLL (~12 MB download, ~15 MB extracted on disk).
    if need_runtime {
        let start_pct = ratio_percent(completed_mb, total_mb);
        let end_pct = ratio_percent(completed_mb.saturating_add(RUNTIME_APPROX_MB), total_mb)
            .min(98)
            .max(start_pct.saturating_add(1));
        download_and_extract_runtime(
            &client,
            models_dir,
            ort_archive_url,
            lang_slug,
            start_pct,
            end_pct,
            &mut on_progress,
        )
        .await?;
        completed_mb = completed_mb.saturating_add(RUNTIME_APPROX_MB);
    }

    // Step 2: Missing model specs (shared DBNet detector and/or requested script recognizer).
    let base = hf_base_url.trim_end_matches('/');
    for spec in specs_to_download {
        let start_pct = ratio_percent(completed_mb, total_mb);
        let end_pct = ratio_percent(completed_mb.saturating_add(spec.approx_mb), total_mb).min(99);
        download_model_spec(
            &client,
            models_dir,
            base,
            spec,
            lang_slug,
            start_pct,
            end_pct,
            &mut on_progress,
        )
        .await?;
        completed_mb = completed_mb.saturating_add(spec.approx_mb);
    }

    let ready_stage = target_script.map_or_else(
        || "Local OCR engine ready".to_owned(),
        |s| format!("{} OCR pack ready", s.spec().label),
    );
    on_progress(OcrDownloadProgress {
        lang: lang_slug.to_owned(),
        stage: ready_stage,
        downloaded_bytes: 0,
        total_bytes: None,
        percent: 100,
    });

    Ok(())
}

fn build_ocr_http_client() -> Result<Client, CoreError> {
    Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(90))
        .build()
        .map_err(|err| {
            CoreError::Platform(format!("failed to build local OCR download client: {err}"))
        })
}

#[allow(clippy::too_many_arguments)]
async fn download_and_extract_runtime<F>(
    client: &Client,
    models_dir: &Path,
    ort_archive_url: &str,
    lang_slug: &str,
    start_pct: u8,
    end_pct: u8,
    on_progress: &mut F,
) -> Result<(), CoreError>
where
    F: FnMut(OcrDownloadProgress),
{
    let extract_pct = end_pct.saturating_sub(2).max(start_pct);
    let runtime_dir = models_dir.join(RUNTIME_DIR_NAME);
    fs::create_dir_all(&runtime_dir).map_err(|err| {
        CoreError::Platform(format!(
            "failed creating OCR runtime folder '{}': {err}",
            runtime_dir.display()
        ))
    })?;

    let archive_path = runtime_dir.join("ort-runtime.zip");
    download_file_atomic(
        client,
        ort_archive_url,
        &archive_path,
        lang_slug,
        "Downloading local OCR runtime…",
        start_pct,
        extract_pct,
        on_progress,
    )
    .await?;

    on_progress(OcrDownloadProgress {
        lang: lang_slug.to_owned(),
        stage: "Extracting local OCR runtime…".to_owned(),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: extract_pct,
    });

    let extract_archive = archive_path.clone();
    let extract_dir = runtime_dir.clone();
    let extract_res =
        spawn_blocking(move || extract_ort_runtime_dlls(&extract_archive, &extract_dir)).await;
    let _ = fs::remove_file(&archive_path);
    match extract_res {
        Ok(Ok(())) => {}
        Ok(Err(err)) => return Err(err),
        Err(join_err) => {
            return Err(CoreError::Platform(format!(
                "OCR runtime extraction worker failed: {join_err}"
            )));
        }
    }

    if !is_runtime_installed(models_dir) {
        return Err(CoreError::Platform(
            "downloaded ONNX Runtime archive did not contain onnxruntime library".to_owned(),
        ));
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn download_model_spec<F>(
    client: &Client,
    models_dir: &Path,
    hf_base: &str,
    spec: &OcrModelSpec,
    lang: &str,
    start_pct: u8,
    end_pct: u8,
    on_progress: &mut F,
) -> Result<(), CoreError>
where
    F: FnMut(OcrDownloadProgress),
{
    let target_dir = models_dir.join(spec.dir_name);
    fs::create_dir_all(&target_dir).map_err(|err| {
        CoreError::Platform(format!(
            "failed to create OCR model folder '{}': {err}",
            target_dir.display()
        ))
    })?;

    let stage = format!("Downloading {} OCR…", spec.label);
    let onnx_path = target_dir.join("inference.onnx");
    let onnx_end = if spec.dir_name == DET_MODEL_SPEC.dir_name {
        end_pct
    } else {
        end_pct.saturating_sub(1).max(start_pct)
    };

    if !onnx_path.is_file() {
        let onnx_url = format!("{hf_base}/{}/resolve/main/inference.onnx", spec.hf_repo);
        download_file_atomic(
            client,
            &onnx_url,
            &onnx_path,
            lang,
            &stage,
            start_pct,
            onnx_end,
            on_progress,
        )
        .await?;
    }

    let dict_path = target_dir.join("dict.txt");
    if spec.dir_name != DET_MODEL_SPEC.dir_name && !dict_path.is_file() {
        let yml_path = target_dir.join("inference.yml");
        let yml_url = format!("{hf_base}/{}/resolve/main/inference.yml", spec.hf_repo);
        download_file_atomic(
            client,
            &yml_url,
            &yml_path,
            lang,
            &stage,
            onnx_end,
            end_pct,
            on_progress,
        )
        .await?;

        let yml_text = fs::read_to_string(&yml_path).map_err(|err| {
            let _ = fs::remove_file(&yml_path);
            CoreError::Platform(format!(
                "failed reading OCR config '{}': {err}",
                yml_path.display()
            ))
        })?;
        let tokens = parse_character_dict_from_yaml(&yml_text)?;
        write_dict_atomic(&dict_path, &tokens)?;
        // Remove the raw YAML config once `dict.txt` is extracted to keep disk footprint minimal.
        let _ = fs::remove_file(&yml_path);
    }

    Ok(())
}

/// Deletes a single installed OCR script pack directory (`rec-<slug>/`) while keeping the shared
/// runtime, detector, and any other installed script packs intact.
pub fn remove_ocr_language(models_dir: &Path, script: OcrScript) -> Result<(), CoreError> {
    let dir = models_dir.join(script.dir_name());
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|err| {
            CoreError::Platform(format!(
                "failed removing {} OCR pack '{}': {err}",
                script.spec().label,
                dir.display()
            ))
        })?;
    }
    Ok(())
}

/// Deletes all installed OCR script packs, the shared detector, and (best-effort) the shared
/// ONNX Runtime DLL directory.
///
/// Returns `Ok(true)` if the ONNX Runtime DLL is currently loaded by this process on Windows and
/// cannot be deleted until Clair restarts, or `Ok(false)` when every file was removed cleanly.
pub fn remove_all_ocr_files(models_dir: &Path) -> Result<bool, CoreError> {
    for &script in OcrScript::ALL {
        remove_ocr_language(models_dir, script)?;
    }

    let det_dir = models_dir.join(DET_MODEL_SPEC.dir_name);
    if det_dir.exists() {
        fs::remove_dir_all(&det_dir).map_err(|err| {
            CoreError::Platform(format!(
                "failed removing shared OCR detector '{}': {err}",
                det_dir.display()
            ))
        })?;
    }

    let runtime_dir = models_dir.join(RUNTIME_DIR_NAME);
    let mut runtime_locked = false;
    if runtime_dir.exists() && fs::remove_dir_all(&runtime_dir).is_err() {
        // On Windows, a DLL already loaded into the running process via LoadLibrary stays locked
        // until process exit; report this cleanly instead of failing the cleanup.
        runtime_locked = is_runtime_installed(models_dir);
    }

    Ok(runtime_locked)
}

fn extract_ort_runtime_dlls(archive_path: &Path, runtime_dir: &Path) -> Result<(), CoreError> {
    let file = File::open(archive_path)
        .map_err(|err| CoreError::Platform(format!("failed opening OCR runtime archive: {err}")))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|err| CoreError::Platform(format!("corrupt OCR runtime archive: {err}")))?;

    let target_dll = format!(
        "{}onnxruntime{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let shared_dll = format!(
        "{}onnxruntime_providers_shared{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );

    let mut extracted_primary = false;
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).map_err(|err| {
            CoreError::Platform(format!(
                "failed reading entry {idx} in OCR runtime archive: {err}"
            ))
        })?;
        if entry.is_dir() {
            continue;
        }
        // `enclosed_name` protects strictly against Zip Slip (`../`) traversal.
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let Some(file_name) = rel_path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        let is_primary = file_name.eq_ignore_ascii_case(&target_dll);
        let is_shared = file_name.eq_ignore_ascii_case(&shared_dll);
        if !is_primary && !is_shared {
            continue;
        }

        let dest = runtime_dir.join(if is_primary { &target_dll } else { &shared_dll });
        let part = temp_part_path(&dest);
        let mut out_file = File::create(&part).map_err(|err| {
            CoreError::Platform(format!(
                "failed creating temp OCR runtime file '{}': {err}",
                part.display()
            ))
        })?;
        let copied = io::copy(&mut entry, &mut out_file).map_err(|err| {
            let _ = fs::remove_file(&part);
            CoreError::Platform(format!(
                "failed extracting OCR runtime '{}': {err}",
                dest.display()
            ))
        })?;
        out_file.flush().map_err(|err| {
            let _ = fs::remove_file(&part);
            CoreError::Platform(format!(
                "failed flushing OCR runtime '{}': {err}",
                dest.display()
            ))
        })?;
        drop(out_file);

        if copied == 0 {
            let _ = fs::remove_file(&part);
            return Err(CoreError::Platform(format!(
                "extracted OCR runtime file '{}' was empty",
                dest.display()
            )));
        }
        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }
        fs::rename(&part, &dest).map_err(|err| {
            let _ = fs::remove_file(&part);
            CoreError::Platform(format!(
                "failed finalizing OCR runtime '{}': {err}",
                dest.display()
            ))
        })?;

        if is_primary {
            extracted_primary = true;
        }
    }

    if !extracted_primary {
        return Err(CoreError::Platform(format!(
            "OCR runtime archive did not contain {target_dll}"
        )));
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
    F: FnMut(OcrDownloadProgress),
{
    let mut response =
        client.get(url).send().await.map_err(|err| {
            CoreError::Platform(format!("failed downloading local OCR file: {err}"))
        })?;

    let status = response.status();
    if !status.is_success() {
        return Err(CoreError::Platform(format!(
            "local OCR download failed with HTTP {status} for {url}"
        )));
    }

    let total_bytes = response.content_length();
    let part_path = temp_part_path(dest);
    let mut file = File::create(&part_path).map_err(|err| {
        CoreError::Platform(format!(
            "failed creating temp OCR file '{}': {err}",
            part_path.display()
        ))
    })?;

    let mut downloaded: u64 = 0;
    let mut last_emitted: u64 = 0;

    on_progress(OcrDownloadProgress {
        lang: lang.to_owned(),
        stage: stage.to_owned(),
        downloaded_bytes: 0,
        total_bytes,
        percent: start_pct,
    });

    while let Some(chunk) = response.chunk().await.map_err(|err| {
        let _ = fs::remove_file(&part_path);
        CoreError::Platform(format!("OCR download interrupted: {err}"))
    })? {
        if let Err(err) = file.write_all(&chunk) {
            let _ = fs::remove_file(&part_path);
            return Err(CoreError::Platform(format!(
                "failed writing OCR data to disk: {err}"
            )));
        }

        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded.saturating_sub(last_emitted) >= PROGRESS_EMIT_STEP_BYTES {
            last_emitted = downloaded;
            let pct = scale_percent(downloaded, total_bytes, start_pct, end_pct);
            on_progress(OcrDownloadProgress {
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
        CoreError::Platform(format!("failed flushing OCR file: {err}"))
    })?;
    drop(file);

    if downloaded == 0 {
        let _ = fs::remove_file(&part_path);
        return Err(CoreError::Platform(format!(
            "downloaded OCR file was empty for {url}"
        )));
    }

    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part_path, dest).map_err(|err| {
        let _ = fs::remove_file(&part_path);
        CoreError::Platform(format!(
            "failed finalizing OCR file '{}': {err}",
            dest.display()
        ))
    })?;

    on_progress(OcrDownloadProgress {
        lang: lang.to_owned(),
        stage: stage.to_owned(),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.or(Some(downloaded)),
        percent: end_pct,
    });

    Ok(())
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total = total.saturating_add(dir_size_bytes(&path));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn temp_part_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

fn ratio_percent(part: u32, whole: u32) -> u8 {
    if whole == 0 {
        return 0;
    }
    let pct = (u64::from(part).saturating_mul(100)) / u64::from(whole);
    u8::try_from(pct.min(100)).unwrap_or(100)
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

/// Parses `PostProcess.character_dict` entries from a `PaddleOCR` 3.x `inference.yml`.
pub fn parse_character_dict_from_yaml(yaml: &str) -> Result<Vec<String>, CoreError> {
    let mut in_dict = false;
    let mut dict_indent = 0usize;
    let mut tokens = Vec::new();

    for raw_line in yaml.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();

        if !in_dict {
            if trimmed == "character_dict:" {
                in_dict = true;
                dict_indent = indent;
            }
            continue;
        }

        if indent < dict_indent || (!trimmed.starts_with('-') && indent == dict_indent) {
            break;
        }

        if let Some(rest) = trimmed.strip_prefix('-') {
            let item = rest.trim_start();
            tokens.push(unescape_yaml_scalar(item));
        }
    }

    if tokens.is_empty() {
        return Err(CoreError::Platform(
            "OCR model inference.yml did not contain a character_dict section".to_owned(),
        ));
    }

    Ok(tokens)
}

fn unescape_yaml_scalar(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return raw[1..raw.len() - 1].replace("''", "'");
    }
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('\\') | None => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        if let Ok(code) = u32::from_str_radix(&hex, 16)
                            && let Some(decoded) = char::from_u32(code)
                        {
                            out.push(decoded);
                        }
                    }
                    Some(other) => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        return out;
    }
    raw.to_owned()
}

fn write_dict_atomic(dest: &Path, tokens: &[String]) -> Result<(), CoreError> {
    let part = temp_part_path(dest);
    let mut content = String::with_capacity(tokens.len() * 4);
    for token in tokens {
        content.push_str(token);
        content.push('\n');
    }
    fs::write(&part, content.as_bytes()).map_err(|err| {
        CoreError::Platform(format!(
            "failed writing OCR dictionary '{}': {err}",
            part.display()
        ))
    })?;
    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part, dest).map_err(|err| {
        let _ = fs::remove_file(&part);
        CoreError::Platform(format!(
            "failed finalizing OCR dictionary '{}': {err}",
            dest.display()
        ))
    })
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

    fn build_fake_ort_wheel() -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            let dll = format!(
                "onnxruntime/capi/{}onnxruntime{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            );
            let shared = format!(
                "onnxruntime/capi/{}onnxruntime_providers_shared{}",
                std::env::consts::DLL_PREFIX,
                std::env::consts::DLL_SUFFIX
            );
            zip.start_file(&dll, opts).expect("start primary dll");
            zip.write_all(b"fake-onnxruntime-dll").expect("write dll");
            zip.start_file(&shared, opts).expect("start shared dll");
            zip.write_all(b"fake-shared-dll").expect("write shared");
            zip.start_file("onnxruntime/capi/onnxruntime_pybind11_state.pyd", opts)
                .expect("start pyd");
            zip.write_all(b"ignored-python-binary").expect("write pyd");
            zip.finish().expect("finish zip");
        }
        buf.into_inner()
    }

    #[tokio::test]
    async fn installs_individual_ocr_packs_reusing_shared_engine_and_removes_cleanly() {
        let server = MockServer::start().await;
        let temp = TempDir::new().expect("temp dir");
        let sample_yml = "PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n  - 'a'\n  - ''''\n  - \"\\\"\"\n  - é\n";

        Mock::given(method("GET"))
            .and(path("/ort.whl"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(build_fake_ort_wheel()))
            .expect(1)
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path(format!(
                "/{}/resolve/main/inference.onnx",
                DET_MODEL_SPEC.hf_repo
            )))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"fake-det-onnx".to_vec()))
            .expect(1)
            .mount(&server)
            .await;

        for script in [OcrScript::Latin, OcrScript::Arabic] {
            let spec = script.spec();
            Mock::given(method("GET"))
                .and(path(format!(
                    "/{}/resolve/main/inference.onnx",
                    spec.hf_repo
                )))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(b"fake-rec-onnx".to_vec()))
                .expect(1)
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .and(path(format!(
                    "/{}/resolve/main/inference.yml",
                    spec.hf_repo
                )))
                .respond_with(
                    ResponseTemplate::new(200).set_body_bytes(sample_yml.as_bytes().to_vec()),
                )
                .expect(1)
                .mount(&server)
                .await;
        }

        assert!(!is_ocr_ready(temp.path()));

        // Install Latin only -> downloads runtime + detector + Latin (NOT Arabic/CJK/etc.).
        let mut progress = Vec::new();
        install_ocr_language_from_urls(
            temp.path(),
            OcrScript::Latin,
            &format!("{}/ort.whl", server.uri()),
            &server.uri(),
            |p| progress.push(p),
        )
        .await
        .expect("latin install should succeed");

        assert!(is_ocr_ready(temp.path()));
        assert_eq!(installed_scripts(temp.path()), vec![OcrScript::Latin]);
        assert!(!temp.path().join("rec-latin").join("inference.yml").exists());
        assert!(
            !temp
                .path()
                .join(RUNTIME_DIR_NAME)
                .join("onnxruntime_pybind11_state.pyd")
                .exists()
        );
        assert_eq!(progress.last().map(|p| p.percent), Some(100));

        // Install Arabic -> reuses runtime + detector (wiremock `.expect(1)` proves 0 re-downloads!).
        install_ocr_language_from_urls(
            temp.path(),
            OcrScript::Arabic,
            &format!("{}/ort.whl", server.uri()),
            &server.uri(),
            |_| {},
        )
        .await
        .expect("arabic install should succeed");

        assert_eq!(
            installed_scripts(temp.path()),
            vec![OcrScript::Latin, OcrScript::Arabic]
        );

        let status = ocr_status(temp.path());
        assert!(status.engine_ready);
        assert_eq!(status.installed_languages, vec!["latin", "arabic"]);
        assert!(status.installed_bytes > 0);

        // Remove Latin -> keeps Arabic & shared engine intact.
        remove_ocr_language(temp.path(), OcrScript::Latin).expect("remove latin");
        assert_eq!(installed_scripts(temp.path()), vec![OcrScript::Arabic]);
        assert!(is_runtime_installed(temp.path()));
        assert!(is_detector_installed(temp.path()));

        // Remove all -> cleans everything including runtime & detector.
        let locked = remove_all_ocr_files(temp.path()).expect("remove all");
        assert!(!locked);
        assert!(!is_ocr_ready(temp.path()));
        assert!(!is_runtime_installed(temp.path()));
        assert!(!is_detector_installed(temp.path()));
        assert_eq!(installed_scripts(temp.path()), Vec::<OcrScript>::new());
    }
}
