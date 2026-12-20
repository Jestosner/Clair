//! Multi-script auto-language-detecting local OCR engine powered by `rapidocr-core` (ONNX Runtime).
//!
//! Architecture:
//! 1. Dynamically load `%APPDATA%\Clair\ocr\runtime\onnxruntime.dll` once via `OcrRuntime::load_from`.
//! 2. Preprocess the cropped RGBA screenshot region (gentle upscaling for tiny UI fonts + border
//!    padding filled with the perimeter color so `DBNet` never clips edge characters).
//! 3. Run the shared `DBNet` detector (`PP-OCRv5_mobile_det`) in detection-only mode ONCE so text
//!    boxes are never discarded regardless of script (Arabic, CJK, Cyrillic, Korean, or Latin).
//! 4. Run installed script recognizers lazily in recognition-only mode on the cropped text strips:
//!    - If `Latin` is installed and returns high-confidence clean Latin text (`>= 0.88`), return
//!      immediately on the fast path without loading or executing other scripts.
//!    - Otherwise compete across any other installed script packs (`Arabic`, `Cjk`, `Cyrillic`,
//!      `Korean`), scoring each by CTC confidence + native-script coherence.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use clair_core::CoreError;
use image::{ImageBuffer, Rgb, RgbImage, imageops};
use rapidocr_core::config::{DetConfig, InferenceOptions, LimitType, RapidOcrConfig, RecConfig};
use rapidocr_core::types::{OcrLine, Quad};
use rapidocr_core::{OcrRuntime, RapidOcr};
use tracing::{debug, info, warn};

use crate::models::{DET_MODEL_SPEC, OcrScript, installed_scripts, runtime_library_path};

/// Minimum Latin mean CTC confidence required to fast-path without invoking non-Latin scripts.
const LATIN_FAST_PATH_CONFIDENCE: f32 = 0.88;

/// Minimum confidence to keep a recognized line (filters background artifacts).
const MIN_LINE_CONFIDENCE: f32 = 0.35;

/// Padding (px) added around cropped regions so `DBNet` detects tight single-word crops cleanly.
const CROP_PADDING_PX: u32 = 24;

/// If the crop height is smaller than this threshold, gently upscale before detection.
const SMALL_CROP_HEIGHT_THRESHOLD: u32 = 64;

/// Structured result returned by Clair's local on-device OCR engine.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrExtraction {
    pub text: String,
    pub script: OcrScript,
    pub confidence: f32,
}

/// One detected text line strip along with its layout bounds for LTR/RTL reading-order sorting.
#[derive(Debug, Clone)]
struct DetectedStrip {
    crop: RgbImage,
    min_x: f32,
    center_y: f32,
    height: f32,
}

/// Stateful, lazily initialized local multi-script OCR engine kept warm in memory across scans.
pub struct MultiScriptOcrEngine {
    models_dir: PathBuf,
    inference: InferenceOptions,
    runtime: Option<OcrRuntime>,
    detector: Option<RapidOcr>,
    recognizers: HashMap<OcrScript, RapidOcr>,
}

impl MultiScriptOcrEngine {
    #[must_use]
    pub fn new(models_dir: PathBuf) -> Self {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(1, 6));
        let inference = InferenceOptions::new()
            .with_intra_threads(threads)
            .with_inter_threads(1);
        Self {
            models_dir,
            inference,
            runtime: None,
            detector: None,
            recognizers: HashMap::new(),
        }
    }

    /// Drops a single script recognizer session from memory so its model files can be removed.
    pub fn unload_script(&mut self, script: OcrScript) {
        self.recognizers.remove(&script);
    }

    /// Drops the detector and every loaded script recognizer session from memory.
    pub fn unload_all(&mut self) {
        self.detector = None;
        self.recognizers.clear();
    }

    /// Returns `true` when at least one ONNX Runtime session (detector or script recognizer) is
    /// currently resident in memory.
    #[must_use]
    pub fn has_loaded_sessions(&self) -> bool {
        self.detector.is_some() || !self.recognizers.is_empty()
    }

    /// Runs local `DBNet` detection + auto-language-detecting multi-script recognition on an RGBA8
    /// screenshot crop using only currently installed script packs.
    pub fn extract_from_rgba(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Result<OcrExtraction, CoreError> {
        let rgb = rgba_to_rgb_image(rgba, width, height)?;
        self.extract_from_rgb(&rgb)
    }

    /// Runs local `DBNet` detection + auto-language-detecting multi-script recognition on an `RgbImage`.
    pub fn extract_from_rgb(&mut self, rgb: &RgbImage) -> Result<OcrExtraction, CoreError> {
        let installed = installed_scripts(&self.models_dir);
        if installed.is_empty() {
            return Err(CoreError::Platform(
                "No OCR language pack is installed — download one in Extras → Screen OCR Languages."
                    .to_owned(),
            ));
        }

        let strips = self.detect_strips(rgb)?;
        let ltr_order = strip_reading_order(&strips, false);
        let mut best: Option<ScriptCandidate> = None;

        // 2. If Latin is installed, evaluate it first for the instant fast path on Latin text.
        if installed.contains(&OcrScript::Latin) {
            let latin_lines = self.recognize_strips(OcrScript::Latin, &strips, &ltr_order)?;
            let latin_candidate = evaluate_candidate(OcrScript::Latin, &latin_lines);
            debug!(
                text = %latin_candidate.text,
                confidence = latin_candidate.confidence,
                score = latin_candidate.score,
                lines = strips.len(),
                "local OCR Latin pass complete"
            );

            if latin_candidate.confidence >= LATIN_FAST_PATH_CONFIDENCE
                && is_clean_latin_hit(&latin_candidate.text)
            {
                info!(
                    script = "latin",
                    confidence = latin_candidate.confidence,
                    chars = latin_candidate.text.chars().count(),
                    "local OCR fast-path matched Latin script"
                );
                return Ok(OcrExtraction {
                    text: latin_candidate.text,
                    script: OcrScript::Latin,
                    confidence: latin_candidate.confidence,
                });
            }

            best = Some(latin_candidate);
        }

        // 3. Auto multi-script competition across all other installed script recognizers on the
        //    EXACT same cropped text strips (zero repeated DBNet detection!).
        for &script in &installed {
            if script == OcrScript::Latin {
                continue;
            }
            let order = if script == OcrScript::Arabic {
                strip_reading_order(&strips, true)
            } else {
                ltr_order.clone()
            };
            match self.recognize_strips(script, &strips, &order) {
                Ok(lines) => {
                    let candidate = evaluate_candidate(script, &lines);
                    debug!(
                        script = script.label(),
                        text = %candidate.text,
                        confidence = candidate.confidence,
                        score = candidate.score,
                        "local OCR script candidate evaluated"
                    );
                    if best.as_ref().is_none_or(|b| candidate.score > b.score) {
                        best = Some(candidate);
                    }
                    // Early stop if a non-Latin specialist nails its native script cleanly.
                    if let Some(ref current) = best
                        && current.script != OcrScript::Latin
                        && current.confidence >= 0.90
                        && current.native_hits >= 2
                    {
                        break;
                    }
                }
                Err(err) => {
                    warn!(
                        script = script.label(),
                        error = %err,
                        "secondary local OCR script recognizer failed; skipping"
                    );
                }
            }
        }

        let Some(best) = best else {
            return Err(CoreError::EmptySelection);
        };
        if best.text.trim().is_empty() || best.confidence < MIN_LINE_CONFIDENCE {
            return Err(CoreError::EmptySelection);
        }

        info!(
            script = best.script.label(),
            confidence = best.confidence,
            chars = best.text.chars().count(),
            "local OCR auto-detected script and extracted text"
        );

        Ok(OcrExtraction {
            text: best.text,
            script: best.script,
            confidence: best.confidence,
        })
    }

    fn detect_strips(&mut self, rgb: &RgbImage) -> Result<Vec<DetectedStrip>, CoreError> {
        let prepared = prepare_for_detection(rgb);

        // Run shared DBNet detector ONCE in detection-only mode (never drops non-Latin boxes!).
        let det_output = {
            let detector = self.get_or_load_detector()?;
            detector
                .run_image(&prepared)
                .map_err(|err| CoreError::Platform(format!("local OCR detection failed: {err}")))?
        };

        if det_output.lines.is_empty() {
            // Ultra-tight single-word crops can occasionally miss DBNet contours; recognize the
            // raw crop directly so single words still extract cleanly.
            #[allow(clippy::cast_precision_loss)]
            let h = rgb.height().max(1) as f32;
            Ok(vec![DetectedStrip {
                crop: rgb.clone(),
                min_x: 0.0,
                center_y: h * 0.5,
                height: h,
            }])
        } else {
            Ok(crop_detected_strips(&prepared, &det_output.lines))
        }
    }

    fn ensure_runtime(&mut self) -> Result<(), CoreError> {
        if self.runtime.is_none() {
            let lib_path = runtime_library_path(&self.models_dir);
            let rt = OcrRuntime::load_from(&lib_path).map_err(|err| {
                CoreError::Platform(format!(
                    "failed loading ONNX OCR runtime from '{}': {err}",
                    lib_path.display()
                ))
            })?;
            self.runtime = Some(rt);
        }
        Ok(())
    }

    fn get_or_load_detector(&mut self) -> Result<&mut RapidOcr, CoreError> {
        if self.detector.is_none() {
            self.ensure_runtime()?;
            let det_path = self
                .models_dir
                .join(DET_MODEL_SPEC.dir_name)
                .join("inference.onnx");
            info!(
                det = %det_path.display(),
                "loading shared local PP-OCRv5 DBNet detector"
            );

            let det_cfg = DetConfig::new(
                det_path,
                960,
                LimitType::Max,
                [0.485, 0.456, 0.406],
                [0.229, 0.224, 0.225],
                0.25,
                0.45,
                1000,
                1.6,
                3,
            );
            let cfg = RapidOcrConfig::new(Some(det_cfg), None, None)
                .with_inference_options(self.inference);

            let runtime = self.runtime.as_ref().ok_or_else(|| {
                CoreError::Platform("ONNX runtime failed to initialize".to_owned())
            })?;
            let engine = RapidOcr::new_with_runtime(cfg, runtime).map_err(|err| {
                CoreError::Platform(format!("failed loading local OCR detector: {err}"))
            })?;
            self.detector = Some(engine);
        }

        self.detector
            .as_mut()
            .ok_or_else(|| CoreError::Platform("local OCR detector unavailable".to_owned()))
    }

    fn recognize_strips(
        &mut self,
        script: OcrScript,
        strips: &[DetectedStrip],
        order: &[usize],
    ) -> Result<Vec<(String, f32)>, CoreError> {
        if !self.recognizers.contains_key(&script) {
            self.ensure_runtime()?;
            let model_dir = self.models_dir.join(script.dir_name());
            info!(
                script = script.label(),
                dir = %model_dir.display(),
                "loading local PP-OCRv5 script recognizer"
            );

            let rec_cfg = build_rec_config(&model_dir);
            let mut cfg = RapidOcrConfig::new(None, None, Some(rec_cfg))
                .with_inference_options(self.inference);
            cfg.text_score = 0.0;

            let runtime = self.runtime.as_ref().ok_or_else(|| {
                CoreError::Platform("ONNX runtime failed to initialize".to_owned())
            })?;
            let recognizer = RapidOcr::new_with_runtime(cfg, runtime).map_err(|err| {
                CoreError::Platform(format!(
                    "failed loading {} OCR recognizer: {err}",
                    script.label()
                ))
            })?;
            self.recognizers.insert(script, recognizer);
        }

        let recognizer = self.recognizers.get_mut(&script).ok_or_else(|| {
            CoreError::Platform(format!(
                "local OCR recognizer unavailable for {}",
                script.label()
            ))
        })?;

        let mut out = Vec::with_capacity(order.len());
        for &idx in order {
            let res = recognizer.run_image(&strips[idx].crop).map_err(|err| {
                CoreError::Platform(format!("{} OCR recognition failed: {err}", script.label()))
            })?;
            if let Some(line) = res.lines.into_iter().next() {
                out.push((line.text, line.score));
            }
        }
        Ok(out)
    }
}

fn build_rec_config(model_dir: &Path) -> RecConfig {
    RecConfig::new(
        model_dir.join("inference.onnx"),
        model_dir.join("dict.txt"),
        [3, 48, 320],
        6,
    )
}

#[derive(Debug, Clone)]
struct ScriptCandidate {
    script: OcrScript,
    text: String,
    confidence: f32,
    native_hits: usize,
    score: f32,
}

fn evaluate_candidate(script: OcrScript, lines: &[(String, f32)]) -> ScriptCandidate {
    let mut kept_lines = Vec::new();
    let mut weighted_conf = 0.0f32;
    let mut total_weight = 0.0f32;

    for (raw_text, conf) in lines {
        let cleaned = normalize_recognized_line(script, raw_text);
        if cleaned.is_empty() || *conf < MIN_LINE_CONFIDENCE {
            continue;
        }
        let char_count = cleaned.chars().filter(|c| !c.is_whitespace()).count();
        if char_count == 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let w = (char_count as f32).max(1.0);
        weighted_conf += conf * w;
        total_weight += w;
        kept_lines.push(cleaned);
    }

    let separator = match script {
        OcrScript::Cjk => "",
        _ => " ",
    };
    let text = kept_lines.join(separator).trim().to_owned();
    let confidence = if total_weight > 0.0 {
        weighted_conf / total_weight
    } else {
        0.0
    };

    let (native_hits, total_non_space) = count_native_script_chars(script, &text);
    let score = compute_candidate_score(script, confidence, native_hits, total_non_space);

    ScriptCandidate {
        script,
        text,
        confidence,
        native_hits,
        score,
    }
}

fn compute_candidate_score(
    script: OcrScript,
    confidence: f32,
    native_hits: usize,
    total_non_space: usize,
) -> f32 {
    if total_non_space == 0 || confidence <= 0.0 {
        return 0.0;
    }

    #[allow(clippy::cast_precision_loss)]
    let native_ratio = (native_hits as f32) / (total_non_space as f32);

    match script {
        OcrScript::Latin => {
            if native_hits == 0 {
                confidence * 0.30
            } else {
                confidence * (0.65 + 0.35 * native_ratio)
            }
        }
        OcrScript::Arabic | OcrScript::Cyrillic | OcrScript::Korean => {
            if native_hits == 0 {
                confidence * 0.45
            } else {
                confidence * (0.85 + 0.25 * native_ratio)
            }
        }
        OcrScript::Cjk => {
            if native_hits == 0 {
                confidence * 0.80
            } else {
                confidence * (0.88 + 0.22 * native_ratio)
            }
        }
    }
}

fn count_native_script_chars(script: OcrScript, text: &str) -> (usize, usize) {
    let mut native = 0usize;
    let mut total = 0usize;

    for ch in text.chars() {
        if ch.is_whitespace() {
            continue;
        }
        total += 1;
        let is_native = match script {
            OcrScript::Latin => is_latin_letter_or_digit(ch),
            OcrScript::Arabic => is_arabic_char(ch),
            OcrScript::Cjk => is_cjk_or_kana_char(ch),
            OcrScript::Cyrillic => matches!(ch, '\u{0400}'..='\u{04FF}'),
            OcrScript::Korean => {
                matches!(ch, '\u{AC00}'..='\u{D7AF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}')
            }
        };
        if is_native {
            native += 1;
        }
    }

    (native, total)
}

fn is_clean_latin_hit(text: &str) -> bool {
    let (native, total) = count_native_script_chars(OcrScript::Latin, text);
    if total == 0 || native == 0 {
        return false;
    }
    native.saturating_mul(10) >= total.saturating_mul(6)
}

fn is_latin_letter_or_digit(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '\u{00C0}'..='\u{024F}' | '\u{1E00}'..='\u{1EFF}')
}

fn is_arabic_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{0600}'..='\u{06FF}'
            | '\u{0750}'..='\u{077F}'
            | '\u{08A0}'..='\u{08FF}'
            | '\u{FB50}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFF}'
    )
}

fn is_cjk_or_kana_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{3040}'..='\u{30FF}'
            | '\u{31F0}'..='\u{31FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
    )
}

/// Normalizes a raw CTC-decoded line for the given script.
///
/// `PaddleOCR`'s `arabic_PP-OCRv5_mobile_rec` outputs characters in visual LTR order; reversing
/// Arabic runs restores exact logical RTL Unicode reading order while preserving embedded LTR
/// numbers and Latin words.
pub(crate) fn normalize_recognized_line(script: OcrScript, raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    if script == OcrScript::Arabic && trimmed.chars().any(is_arabic_char) {
        return reverse_arabic_visual_line(trimmed);
    }

    trimmed.to_owned()
}

fn reverse_arabic_visual_line(input: &str) -> String {
    let reversed: String = input.chars().rev().collect();
    let chars: Vec<char> = reversed.chars().collect();
    let mut out = String::with_capacity(reversed.len());
    let mut idx = 0;

    while idx < chars.len() {
        if chars[idx].is_ascii_alphanumeric() {
            let start = idx;
            while idx < chars.len()
                && (chars[idx].is_ascii_alphanumeric()
                    || matches!(chars[idx], '.' | '-' | '_' | '/' | ':')
                        && idx + 1 < chars.len()
                        && chars[idx + 1].is_ascii_alphanumeric())
            {
                idx += 1;
            }
            for ch in chars[start..idx].iter().rev() {
                out.push(*ch);
            }
        } else {
            out.push(chars[idx]);
            idx += 1;
        }
    }

    out
}

fn rgba_to_rgb_image(rgba: &[u8], width: u32, height: u32) -> Result<RgbImage, CoreError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| CoreError::Platform("OCR image dimensions overflow".to_owned()))?;
    if rgba.len() != expected || width == 0 || height == 0 {
        return Err(CoreError::EmptySelection);
    }

    let mut rgb_bytes = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for px in rgba.as_chunks::<4>().0 {
        rgb_bytes.push(px[0]);
        rgb_bytes.push(px[1]);
        rgb_bytes.push(px[2]);
    }

    ImageBuffer::from_raw(width, height, rgb_bytes)
        .ok_or_else(|| CoreError::Platform("failed constructing RGB buffer for OCR".to_owned()))
}

fn prepare_for_detection(rgb: &RgbImage) -> RgbImage {
    let working = if rgb.height() < SMALL_CROP_HEIGHT_THRESHOLD {
        let scale = if rgb.height() < 32 { 3 } else { 2 };
        imageops::resize(
            rgb,
            rgb.width().saturating_mul(scale),
            rgb.height().saturating_mul(scale),
            imageops::FilterType::Triangle,
        )
    } else {
        rgb.clone()
    };

    let bg = average_border_color(&working);
    let padded_w = working.width().saturating_add(CROP_PADDING_PX * 2);
    let padded_h = working.height().saturating_add(CROP_PADDING_PX * 2);
    let mut canvas = RgbImage::from_pixel(padded_w, padded_h, bg);
    imageops::overlay(
        &mut canvas,
        &working,
        i64::from(CROP_PADDING_PX),
        i64::from(CROP_PADDING_PX),
    );
    canvas
}

fn average_border_color(img: &RgbImage) -> Rgb<u8> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Rgb([255, 255, 255]);
    }
    let mut sum = [0u64; 3];
    let mut count = 0u64;

    for x in 0..w {
        for y in [0, h - 1] {
            let p = img.get_pixel(x, y);
            sum[0] += u64::from(p[0]);
            sum[1] += u64::from(p[1]);
            sum[2] += u64::from(p[2]);
            count += 1;
        }
    }
    for y in 1..h.saturating_sub(1) {
        for x in [0, w - 1] {
            let p = img.get_pixel(x, y);
            sum[0] += u64::from(p[0]);
            sum[1] += u64::from(p[1]);
            sum[2] += u64::from(p[2]);
            count += 1;
        }
    }

    if count == 0 {
        return Rgb([255, 255, 255]);
    }
    Rgb([
        u8::try_from(sum[0] / count).unwrap_or(255),
        u8::try_from(sum[1] / count).unwrap_or(255),
        u8::try_from(sum[2] / count).unwrap_or(255),
    ])
}

fn strip_reading_order(strips: &[DetectedStrip], rtl_within_line: bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..strips.len()).collect();
    order.sort_by(|&a, &b| {
        let sa = &strips[a];
        let sb = &strips[b];
        let line_tol = sa.height.max(sb.height) * 0.5;
        if (sa.center_y - sb.center_y).abs() <= line_tol {
            if rtl_within_line {
                sb.min_x.total_cmp(&sa.min_x)
            } else {
                sa.min_x.total_cmp(&sb.min_x)
            }
        } else {
            sa.center_y.total_cmp(&sb.center_y)
        }
    });
    order
}

fn quad_bounds(quad: &Quad) -> (f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for [x, y] in quad.points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    if !min_x.is_finite() || !min_y.is_finite() || !max_y.is_finite() {
        return (0.0, 0.0, 1.0);
    }
    let center_y = f32::midpoint(min_y, max_y);
    let height = (max_y - min_y).max(1.0);
    (min_x, center_y, height)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn crop_detected_strips(rgb: &RgbImage, lines: &[OcrLine]) -> Vec<DetectedStrip> {
    let (img_w, img_h) = rgb.dimensions();
    lines
        .iter()
        .map(|line| {
            let (min_x_b, center_y, height) = quad_bounds(&line.bbox);
            let mut min_x = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for [x, y] in line.bbox.points {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            let x1 = (min_x.floor().max(0.0) as u32).min(img_w.saturating_sub(1));
            let y1 = (min_y.floor().max(0.0) as u32).min(img_h.saturating_sub(1));
            let x2 = (max_x.ceil().max(x1 as f32 + 1.0) as u32).min(img_w);
            let y2 = (max_y.ceil().max(y1 as f32 + 1.0) as u32).min(img_h);
            let w = x2.saturating_sub(x1).max(1);
            let h = y2.saturating_sub(y1).max(1);
            DetectedStrip {
                crop: imageops::crop_imm(rgb, x1, y1, w, h).to_image(),
                min_x: min_x_b,
                center_y,
                height,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverses_arabic_visual_order_while_preserving_embedded_latin_and_digits() {
        let visual_arabic = "هيفاكلا يف سمألاب هتفش انأ";
        assert_eq!(
            normalize_recognized_line(OcrScript::Arabic, visual_arabic),
            "أنا شفته بالأمس في الكافيه"
        );

        let mixed = "2026 ماع انأ";
        assert_eq!(
            normalize_recognized_line(OcrScript::Arabic, mixed),
            "أنا عام 2026"
        );

        let mixed_en = "overnight هتفش";
        assert_eq!(
            normalize_recognized_line(OcrScript::Arabic, mixed_en),
            "شفته overnight"
        );
    }

    #[test]
    fn sorts_same_line_strips_ltr_or_rtl_while_preserving_top_to_bottom_lines() {
        let dummy = RgbImage::new(10, 10);
        let strips = vec![
            DetectedStrip {
                crop: dummy.clone(),
                min_x: 10.0,
                center_y: 20.0,
                height: 18.0,
            },
            DetectedStrip {
                crop: dummy.clone(),
                min_x: 140.0,
                center_y: 22.0,
                height: 18.0,
            },
            DetectedStrip {
                crop: dummy,
                min_x: 50.0,
                center_y: 80.0,
                height: 18.0,
            },
        ];

        assert_eq!(strip_reading_order(&strips, false), vec![0, 1, 2]);
        assert_eq!(strip_reading_order(&strips, true), vec![1, 0, 2]);
    }

    #[test]
    fn scoring_prefers_native_script_specialist_over_misread_symbols() {
        let latin_noise = evaluate_candidate(OcrScript::Latin, &[("I-il | _".to_owned(), 0.52)]);
        let arabic_clean = evaluate_candidate(
            OcrScript::Arabic,
            &[("هيفاكلا يف سمألاب هتفش انأ".to_owned(), 0.94)],
        );
        assert!(arabic_clean.score > latin_noise.score);
        assert_eq!(arabic_clean.text, "أنا شفته بالأمس في الكافيه");

        let latin_fr = evaluate_candidate(
            OcrScript::Latin,
            &[("Il m'a posé un lapin. Ça marche !".to_owned(), 0.95)],
        );
        let cjk_fr = evaluate_candidate(
            OcrScript::Cjk,
            &[("Il m'a pose un lapin. Ca marche !".to_owned(), 0.95)],
        );
        assert!(latin_fr.score > cjk_fr.score);
        assert!(is_clean_latin_hit(&latin_fr.text));
    }

    #[test]
    fn prepares_tiny_crops_with_upscaling_and_perimeter_padding() {
        let tiny = RgbImage::from_pixel(100, 20, Rgb([24, 28, 36]));
        let prepared = prepare_for_detection(&tiny);
        assert_eq!(prepared.dimensions(), (348, 108));
        assert_eq!(*prepared.get_pixel(0, 0), Rgb([24, 28, 36]));
    }

    #[tokio::test]
    #[ignore = "live ONNX runtime/model download and multi-language OCR benchmark"]
    async fn live_local_ocr_benchmark() {
        let models_dir = std::env::var_os("CLAIR_OCR_TEST_MODELS_DIR").map_or_else(
            || std::env::temp_dir().join("clair-ocr-live-models"),
            PathBuf::from,
        );
        let samples_dir = std::env::var_os("CLAIR_OCR_TEST_SAMPLES_DIR")
            .map(PathBuf::from)
            .expect("CLAIR_OCR_TEST_SAMPLES_DIR must be set");

        let service = crate::LocalOcrService::new(models_dir);
        for &script in OcrScript::ALL {
            service
                .install_language(script, |p| {
                    println!("  [install {} {}%] {}", p.lang, p.percent, p.stage);
                })
                .await
                .expect("installing benchmark script pack should succeed");
        }

        let mut entries: Vec<PathBuf> = std::fs::read_dir(&samples_dir)
            .expect("read samples dir")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "png"))
            .collect();
        entries.sort();

        for path in entries {
            let img = image::open(&path).expect("open sample png").to_rgba8();
            let (w, h) = img.dimensions();
            let start = std::time::Instant::now();
            let extracted = service
                .extract_text_from_rgba(img.into_raw(), w, h, |p| {
                    println!("  [download {}%] {}", p.percent, p.stage);
                })
                .await
                .expect("live OCR should succeed");
            println!(
                "FILE={:?} | script={} | conf={:.3} | elapsed={}ms | text={}",
                path.file_name().unwrap_or_default(),
                extracted.script.label(),
                extracted.confidence,
                start.elapsed().as_millis(),
                extracted.text
            );
        }
    }
}
