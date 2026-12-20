//! Clair's 100% local, auto-language-detecting Screen OCR service.
//!
//! Runs official `PaddleOCR` PP-OCRv5 mobile ONNX models purely on local CPU compute via a
//! dynamically loaded ONNX Runtime (`%APPDATA%\Clair\ocr\runtime\onnxruntime.dll`), keeping
//! Clair's installer tiny and never uploading screenshots to external AI APIs. Users can install
//! or remove individual script packs (`latin`, `arabic`, `cjk`, `cyrillic`, `korean`) on demand.

pub mod engine;
pub mod models;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clair_core::CoreError;
use tokio::sync::Mutex as AsyncMutex;
use tracing::info;

pub use engine::{MultiScriptOcrEngine, OcrExtraction};
pub use models::{
    OcrDownloadProgress, OcrLanguageEntry, OcrScript, OcrStatus, ensure_engine_installed,
    install_ocr_language_with_progress, installed_scripts, is_ocr_ready, ocr_status,
    remove_all_ocr_files, remove_ocr_language,
};

/// Thread-safe local OCR service owned by `AppState`.
pub struct LocalOcrService {
    models_dir: PathBuf,
    download_lock: AsyncMutex<()>,
    engine: Arc<Mutex<MultiScriptOcrEngine>>,
    last_used: Arc<Mutex<Option<Instant>>>,
}

impl LocalOcrService {
    /// Creates a new local OCR service storing runtime and language packs under `models_dir`.
    #[must_use]
    pub fn new(models_dir: PathBuf) -> Self {
        let engine = MultiScriptOcrEngine::new(models_dir.clone());
        Self {
            models_dir,
            download_lock: AsyncMutex::new(()),
            engine: Arc::new(Mutex::new(engine)),
            last_used: Arc::new(Mutex::new(None)),
        }
    }

    /// Directory where the ONNX runtime and PP-OCRv5 models are stored locally.
    #[must_use]
    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// Returns `true` when the shared OCR runtime, detector, and at least one language pack are
    /// cached on disk.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        is_ocr_ready(&self.models_dir)
    }

    /// Live installation status and disk usage snapshot for the Extras tab.
    #[must_use]
    pub fn status(&self) -> OcrStatus {
        ocr_status(&self.models_dir)
    }

    /// Downloads and installs the shared OCR engine (if missing) plus the requested script pack.
    pub async fn install_language<F>(
        &self,
        script: OcrScript,
        on_progress: F,
    ) -> Result<OcrStatus, CoreError>
    where
        F: FnMut(OcrDownloadProgress),
    {
        let _guard = self.download_lock.lock().await;
        install_ocr_language_with_progress(&self.models_dir, script, on_progress).await?;
        Ok(self.status())
    }

    /// Unloads a script recognizer from memory and deletes its local pack files to reclaim space.
    pub async fn remove_language(&self, script: OcrScript) -> Result<OcrStatus, CoreError> {
        let _guard = self.download_lock.lock().await;
        {
            let mut engine = self.engine.lock().map_err(|_| {
                CoreError::Platform("local OCR engine lock was poisoned".to_owned())
            })?;
            engine.unload_script(script);
        }
        remove_ocr_language(&self.models_dir, script)?;
        Ok(self.status())
    }

    /// Unloads all OCR sessions and deletes all downloaded OCR language packs, the shared
    /// detector, and (best-effort) the shared ONNX Runtime DLL.
    ///
    /// Returns `(updated_status, runtime_locked_until_restart)`.
    pub async fn remove_all_models(&self) -> Result<(OcrStatus, bool), CoreError> {
        let _guard = self.download_lock.lock().await;
        {
            let mut engine = self.engine.lock().map_err(|_| {
                CoreError::Platform("local OCR engine lock was poisoned".to_owned())
            })?;
            engine.unload_all();
        }
        let runtime_locked = remove_all_ocr_files(&self.models_dir)?;
        if let Ok(mut guard) = self.last_used.lock() {
            *guard = None;
        }
        Ok((self.status(), runtime_locked))
    }

    /// Drops loaded ONNX detector and script recognizer sessions if OCR has been idle for at least
    /// `idle_for`, reclaiming ~80–100 MB of resident RAM while Clair sits in the system tray.
    ///
    /// Returns `true` if resident sessions were unloaded.
    #[must_use]
    pub fn unload_if_idle(&self, idle_for: Duration) -> bool {
        let is_idle = self
            .last_used
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .is_some_and(|last| last.elapsed() >= idle_for);
        if !is_idle {
            return false;
        }

        // Skip if a download/removal currently holds the download lock or inference holds the engine.
        let Ok(_dl_guard) = self.download_lock.try_lock() else {
            return false;
        };
        let Ok(mut engine) = self.engine.try_lock() else {
            return false;
        };
        if !engine.has_loaded_sessions() {
            if let Ok(mut guard) = self.last_used.lock() {
                *guard = None;
            }
            return false;
        }

        engine.unload_all();
        if let Ok(mut guard) = self.last_used.lock() {
            *guard = None;
        }
        info!("unloaded idle local OCR ONNX sessions to reclaim RAM");
        true
    }

    /// Ensures the shared OCR engine and at least one language pack (defaulting to the lightweight
    /// `Latin` pack if none are installed yet) exist locally, then extracts text on local CPU
    /// compute from the cropped `rgba` screenshot pixels.
    pub async fn extract_text_from_rgba<F>(
        &self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
        mut on_download_progress: F,
    ) -> Result<OcrExtraction, CoreError>
    where
        F: FnMut(OcrDownloadProgress),
    {
        if !self.is_ready() {
            let _guard = self.download_lock.lock().await;
            if !self.is_ready() {
                if installed_scripts(&self.models_dir).is_empty() {
                    install_ocr_language_with_progress(
                        &self.models_dir,
                        OcrScript::Latin,
                        &mut on_download_progress,
                    )
                    .await?;
                } else {
                    ensure_engine_installed(&self.models_dir, &mut on_download_progress).await?;
                }
            }
        }

        let engine = Arc::clone(&self.engine);
        let last_used = Arc::clone(&self.last_used);
        tokio::task::spawn_blocking(move || {
            let mut guard = engine.lock().map_err(|_| {
                CoreError::Platform("local OCR engine lock was poisoned".to_owned())
            })?;
            let out = guard.extract_from_rgba(&rgba, width, height);
            if let Ok(mut ts) = last_used.lock() {
                *ts = Some(Instant::now());
            }
            out
        })
        .await
        .map_err(|err| CoreError::Platform(format!("local OCR worker task failed: {err}")))?
    }
}
