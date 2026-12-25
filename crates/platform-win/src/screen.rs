//! Safe screen capture, DPI-independent fractional cropping, and fast PNG encoding for Screen OCR.

use clair_core::CoreError;

use crate::win32::{self, RawMonitorCapture};

const MIN_CROP_PIXELS: u32 = 8;
const MAX_OCR_EDGE_PIXELS: u32 = 1_600;

/// A captured physical monitor frame ready for overlay display and subsequent cropping.
#[derive(Debug, Clone)]
pub struct CapturedMonitor {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Captures the active monitor under the current Windows cursor at full physical resolution.
pub fn capture_active_monitor() -> Result<CapturedMonitor, CoreError> {
    let (cx, cy) = win32::cursor_position();
    let RawMonitorCapture {
        x,
        y,
        width,
        height,
        rgba,
    } = win32::capture_monitor_at(cx, cy)?;
    Ok(CapturedMonitor {
        x,
        y,
        width,
        height,
        rgba,
    })
}

/// A cropped RGBA8 selection rectangle extracted from a [`CapturedMonitor`], plus the physical
/// desktop anchor `(anchor_x, anchor_y)` near the bottom-right corner of the selection box.
#[derive(Debug, Clone)]
pub struct CroppedRegion {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub anchor_x: i32,
    pub anchor_y: i32,
}

/// Crops a fractional `[0.0..=1.0]` selection rectangle from `monitor` into a crisp RGBA8 buffer
/// (automatically downscaling huge captures above `1600px` for fast local OCR).
pub fn crop_monitor_region(
    monitor: &CapturedMonitor,
    x_frac: f64,
    y_frac: f64,
    w_frac: f64,
    h_frac: f64,
) -> Result<CroppedRegion, CoreError> {
    let x0_f = x_frac.clamp(0.0, 1.0);
    let y0_f = y_frac.clamp(0.0, 1.0);
    let x1_f = (x0_f + w_frac.max(0.0)).clamp(0.0, 1.0);
    let y1_f = (y0_f + h_frac.max(0.0)).clamp(0.0, 1.0);

    let left_px = fraction_to_pixel(x0_f, monitor.width);
    let top_px = fraction_to_pixel(y0_f, monitor.height);
    let right_px = fraction_to_pixel(x1_f, monitor.width);
    let bottom_px = fraction_to_pixel(y1_f, monitor.height);

    let crop_w = right_px.saturating_sub(left_px);
    let crop_h = bottom_px.saturating_sub(top_px);

    if crop_w < MIN_CROP_PIXELS || crop_h < MIN_CROP_PIXELS {
        return Err(CoreError::EmptySelection);
    }

    let mut cropped = Vec::with_capacity((crop_w as usize) * (crop_h as usize) * 4);
    let stride = (monitor.width as usize) * 4;
    let row_start = (left_px as usize) * 4;
    let row_bytes = (crop_w as usize) * 4;

    for row in top_px..bottom_px {
        let offset = (row as usize) * stride + row_start;
        let Some(slice) = monitor.rgba.get(offset..offset + row_bytes) else {
            return Err(CoreError::Platform(
                "screen crop bounds exceeded captured frame".to_owned(),
            ));
        };
        cropped.extend_from_slice(slice);
    }

    let (final_rgba, final_w, final_h) = downscale_if_large(cropped, crop_w, crop_h);

    let anchor_x = monitor
        .x
        .saturating_add(i32::try_from(right_px).unwrap_or(0));
    let anchor_y = monitor
        .y
        .saturating_add(i32::try_from(bottom_px).unwrap_or(0));

    Ok(CroppedRegion {
        rgba: final_rgba,
        width: final_w,
        height: final_h,
        anchor_x,
        anchor_y,
    })
}

/// Crops a fractional `[0.0..=1.0]` selection rectangle from `monitor` into a crisp PNG.
pub fn crop_monitor_region_to_png(
    monitor: &CapturedMonitor,
    x_frac: f64,
    y_frac: f64,
    w_frac: f64,
    h_frac: f64,
) -> Result<(Vec<u8>, i32, i32), CoreError> {
    let region = crop_monitor_region(monitor, x_frac, y_frac, w_frac, h_frac)?;
    let png_bytes = encode_rgba_to_png(&region.rgba, region.width, region.height)?;
    Ok((png_bytes, region.anchor_x, region.anchor_y))
}

/// Encodes an RGBA8 pixel buffer into a fast, lossless PNG byte vector.
pub fn encode_rgba_to_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, CoreError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| CoreError::Platform("PNG dimensions overflow".to_owned()))?;
    if rgba.len() != expected {
        return Err(CoreError::Platform(
            "RGBA buffer length did not match PNG dimensions".to_owned(),
        ));
    }

    let mut out = Vec::with_capacity(expected / 8);
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|err| CoreError::Platform(format!("failed writing PNG header: {err}")))?;
        writer
            .write_image_data(rgba)
            .map_err(|err| CoreError::Platform(format!("failed encoding PNG pixels: {err}")))?;
    }
    Ok(out)
}

/// Encodes an RGBA8 monitor capture into a compact RGB JPEG preview for the Screen OCR overlay.
///
/// Lossless RGBA remains in `CapturedMonitor` for exact OCR cropping, while JPEG cuts the IPC
/// overlay payload by roughly 10-20x on 1440p/4K displays.
pub fn encode_rgba_to_jpeg(
    rgba: &[u8],
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, CoreError> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| CoreError::Platform("JPEG dimensions overflow".to_owned()))?;
    let expected = pixels
        .checked_mul(4)
        .ok_or_else(|| CoreError::Platform("JPEG buffer length overflow".to_owned()))?;
    if rgba.len() != expected {
        return Err(CoreError::Platform(
            "RGBA buffer length did not match JPEG dimensions".to_owned(),
        ));
    }

    let mut rgb = Vec::with_capacity(pixels.saturating_mul(3));
    for px in rgba.as_chunks::<4>().0 {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }

    let mut out = Vec::with_capacity(expected / 16);
    let mut encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(40, 95));
    encoder
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .map_err(|err| CoreError::Platform(format!("failed encoding JPEG preview: {err}")))?;
    Ok(out)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn fraction_to_pixel(frac: f64, total: u32) -> u32 {
    let clamped = frac.clamp(0.0, 1.0);
    let scaled = (clamped * f64::from(total)).round();
    (scaled as u32).min(total)
}

fn downscale_if_large(mut rgba: Vec<u8>, mut width: u32, mut height: u32) -> (Vec<u8>, u32, u32) {
    while (width > MAX_OCR_EDGE_PIXELS || height > MAX_OCR_EDGE_PIXELS) && width >= 2 && height >= 2
    {
        let next_w = width / 2;
        let next_h = height / 2;
        let mut next = Vec::with_capacity((next_w as usize) * (next_h as usize) * 4);
        let stride = (width as usize) * 4;

        for y in 0..next_h {
            let sy = (y as usize) * 2;
            for x in 0..next_w {
                let sx = (x as usize) * 2;
                let i00 = sy * stride + sx * 4;
                let i01 = i00 + 4;
                let i10 = (sy + 1) * stride + sx * 4;
                let i11 = i10 + 4;
                for ch in 0..3 {
                    let sum = u16::from(rgba[i00 + ch])
                        + u16::from(rgba[i01 + ch])
                        + u16::from(rgba[i10 + ch])
                        + u16::from(rgba[i11 + ch]);
                    next.push(u8::try_from(sum / 4).unwrap_or(255));
                }
                next.push(255);
            }
        }

        rgba = next;
        width = next_w;
        height = next_h;
    }

    (rgba, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_monitor(w: u32, h: u32) -> CapturedMonitor {
        let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for y in 0..h {
            for x in 0..w {
                rgba.push(u8::try_from(x % 256).unwrap_or(0));
                rgba.push(u8::try_from(y % 256).unwrap_or(0));
                rgba.push(180);
                rgba.push(255);
            }
        }
        CapturedMonitor {
            x: 100,
            y: 50,
            width: w,
            height: h,
            rgba,
        }
    }

    #[test]
    fn crops_fractional_region_and_encodes_valid_png() {
        let mon = sample_monitor(200, 100);
        let (png_bytes, anchor_x, anchor_y) =
            crop_monitor_region_to_png(&mon, 0.25, 0.20, 0.50, 0.40).expect("valid crop");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(anchor_x, 100 + 150);
        assert_eq!(anchor_y, 50 + 60);
    }

    #[test]
    fn rejects_tiny_accidental_clicks() {
        let mon = sample_monitor(200, 100);
        let err = crop_monitor_region_to_png(&mon, 0.1, 0.1, 0.01, 0.01).unwrap_err();
        assert_eq!(err, CoreError::EmptySelection);
    }

    #[test]
    fn downscales_oversized_4k_crops() {
        let rgba = vec![120u8; 2000 * 1000 * 4];
        let (scaled, w, h) = downscale_if_large(rgba, 2000, 1000);
        assert_eq!((w, h), (1000, 500));
        assert_eq!(scaled.len(), 1000 * 500 * 4);
    }

    #[test]
    fn encodes_compact_jpeg_preview_smaller_than_png() {
        // Use a deterministic photographic/noisy buffer (unlike a repeating sawtooth ramp) so
        // PNG cannot trivially deflate identical rows away.
        let (w, h) = (320u32, 180u32);
        let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
        let mut seed = 0x1234_5678u32;
        for y in 0..h {
            for x in 0..w {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let jitter = u8::try_from(seed >> 24).unwrap_or(0);
                rgba.push(
                    u8::try_from((x * 255) / w)
                        .unwrap_or(0)
                        .wrapping_add(jitter % 16),
                );
                rgba.push(
                    u8::try_from((y * 255) / h)
                        .unwrap_or(0)
                        .wrapping_add((jitter >> 4) % 16),
                );
                rgba.push(128u8.wrapping_add(jitter % 24));
                rgba.push(255);
            }
        }
        let png = encode_rgba_to_png(&rgba, w, h).expect("png");
        let jpg = encode_rgba_to_jpeg(&rgba, w, h, 88).expect("jpeg");
        assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert!(
            jpg.len() < png.len(),
            "expected JPEG ({}) smaller than PNG ({})",
            jpg.len(),
            png.len()
        );
    }
}
