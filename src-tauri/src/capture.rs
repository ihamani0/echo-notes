//! Primary display capture and JPEG encoding for the Screen Assist Vision pipeline.

use crate::error::AppError;
use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};

/// Max edge length for the image sent to OpenAI.
pub const VISION_MAX_EDGE: u32 = 1600;

/// Default JPEG quality for vision images (target ≤ 250KB for 1080p).
pub const DEFAULT_JPEG_QUALITY: u8 = 70;

/// A raw BGRA8 frame captured from the primary display (top-down rows).
#[derive(Debug, Clone)]
pub struct ScreenCapture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl ScreenCapture {
    fn to_rgb(&self) -> Result<Vec<u8>, AppError> {
        let expected = self
            .width
            .checked_mul(self.height)
            .and_then(|px| px.checked_mul(4))
            .map(|n| n as usize)
            .ok_or_else(|| AppError::message("The captured display is too large to process."))?;
        if self.width == 0 || self.height == 0 || self.bgra.len() != expected {
            return Err(AppError::message(
                "The captured display data has an unexpected size.",
            ));
        }
        let mut rgb = Vec::with_capacity(self.width as usize * self.height as usize * 3);
        for pixel in self.bgra.chunks_exact(4) {
            rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
        Ok(rgb)
    }

    /// Encode a downscaled JPEG for the vision model (capped at `max_edge`).
    pub fn vision_jpeg(&self, max_edge: u32, quality: u8) -> Result<Vec<u8>, AppError> {
        let rgb = self.to_rgb()?;
        let largest = self.width.max(self.height);
        if max_edge == 0 || largest <= max_edge {
            return encode_rgb_jpeg(&rgb, self.width, self.height, quality);
        }
        let (scaled, width, height) = resize_rgb(&rgb, self.width, self.height, max_edge)?;
        encode_rgb_jpeg(&scaled, width, height, quality)
    }

    /// Encode a small JPEG data URL thumbnail (capped at `max_edge`) for the Pages popover.
    pub fn thumbnail_jpeg_data_url(&self, max_edge: u32, quality: u8) -> Result<String, AppError> {
        let rgb = self.to_rgb()?;
        let (scaled, width, height) = resize_rgb(&rgb, self.width, self.height, max_edge)?;
        let jpeg = encode_rgb_jpeg(&scaled, width, height, quality)?;
        Ok(jpeg_data_url(&jpeg))
    }

    /// Encode a small PNG data URL thumbnail (capped at `max_edge`) for the card header.
    pub fn thumbnail_png_data_url(&self, max_edge: u32) -> Result<String, AppError> {
        let rgb = self.to_rgb()?;
        let (scaled, width, height) = resize_rgb(&rgb, self.width, self.height, max_edge)?;
        let mut bytes = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
        encoder
            .write_image(&scaled, width, height, ExtendedColorType::Rgb8)
            .map_err(|err| {
                AppError::message(format!("Could not encode the capture thumbnail: {err}"))
            })?;
        Ok(png_data_url(&bytes))
    }
}

/// Downscale packed RGB pixels so the longest edge is at most `max_edge`.
fn resize_rgb(
    rgb: &[u8],
    width: u32,
    height: u32,
    max_edge: u32,
) -> Result<(Vec<u8>, u32, u32), AppError> {
    let image = image::RgbImage::from_raw(width, height, rgb.to_vec())
        .ok_or_else(|| AppError::message("The captured display data could not be loaded for scaling."))?;
    let largest = width.max(height);
    if max_edge == 0 || largest <= max_edge {
        return Ok((image.into_raw(), width, height));
    }
    let scale = max_edge as f64 / largest as f64;
    let target_width = ((width as f64 * scale).round() as u32).max(1);
    let target_height = ((height as f64 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(
        &image,
        target_width,
        target_height,
        image::imageops::FilterType::Triangle,
    );
    Ok((resized.into_raw(), target_width, target_height))
}

fn encode_rgb_jpeg(rgb: &[u8], width: u32, height: u32, quality: u8) -> Result<Vec<u8>, AppError> {
    let mut bytes = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut bytes, quality);
    encoder
        .write_image(rgb, width, height, ExtendedColorType::Rgb8)
        .map_err(|err| AppError::message(format!("Could not encode the capture as JPEG: {err}")))?;
    Ok(bytes)
}

/// Wrap encoded JPEG bytes as a data URL for the vision request and selftest.
pub fn jpeg_data_url(jpeg: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(jpeg);
    format!("data:image/jpeg;base64,{encoded}")
}

/// Encode a captured frame as PNG for the overlay backdrop.
pub fn encode_png(cap: &ScreenCapture) -> Result<Vec<u8>, AppError> {
    let rgb = cap.to_rgb()?;
    let mut bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    encoder
        .write_image(&rgb, cap.width, cap.height, ExtendedColorType::Rgb8)
        .map_err(|err| AppError::message(format!("Could not encode the capture as PNG: {err}")))?;
    Ok(bytes)
}

/// Encode a captured frame as a PNG data URL.
pub fn png_data_url(png: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(png);
    format!("data:image/png;base64,{encoded}")
}

/// Compute a 64-bit difference hash (dhash) of the capture.
/// Downscale to 9x8 grayscale, compare adjacent pixels horizontally.
pub fn dhash(cap: &ScreenCapture) -> u64 {
    const TARGET_W: u32 = 9;
    const TARGET_H: u32 = 8;

    let w = cap.width as usize;
    let h = cap.height as usize;
    let mut gray = [[0u8; TARGET_W as usize]; TARGET_H as usize];

    for y in 0..TARGET_H as usize {
        let src_y_start = (y * h) / TARGET_H as usize;
        let src_y_end = ((y + 1) * h) / TARGET_H as usize;
        for x in 0..TARGET_W as usize {
            let src_x_start = (x * w) / TARGET_W as usize;
            let src_x_end = ((x + 1) * w) / TARGET_W as usize;

            let mut sum = 0u32;
            let mut count = 0u32;
            for sy in src_y_start..src_y_end {
                let row_offset = sy * w * 4;
                for sx in src_x_start..src_x_end {
                    let idx = row_offset + sx * 4;
                    if idx + 2 < cap.bgra.len() {
                        let b = cap.bgra[idx] as u32;
                        let g = cap.bgra[idx + 1] as u32;
                        let r = cap.bgra[idx + 2] as u32;
                        sum += (r * 299 + g * 587 + b * 114) / 1000;
                        count += 1;
                    }
                }
            }
            gray[y][x] = if count > 0 { (sum / count) as u8 } else { 0 };
        }
    }

    let mut hash = 0u64;
    for y in 0..TARGET_H as usize {
        for x in 0..(TARGET_W as usize - 1) {
            hash <<= 1;
            if gray[y][x] > gray[y][x + 1] {
                hash |= 1;
            }
        }
    }
    hash
}

/// Hamming distance between two 64-bit dhashes.
pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Set process DPI awareness before any window is created so captured pixels,
/// monitor bounds and WebView coordinates agree on high-DPI displays.
pub fn init_dpi_awareness() {
    #[cfg(windows)]
    {
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        let _ = unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        };
    }
}

#[cfg(windows)]
pub fn capture_primary() -> Result<ScreenCapture, AppError> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HBITMAP, HDC, HGDIOBJ, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    struct ScreenDc(HDC);
    impl Drop for ScreenDc {
        fn drop(&mut self) {
            unsafe {
                ReleaseDC(HWND(std::ptr::null_mut()), self.0);
            }
        }
    }

    struct MemoryDc(HDC);
    impl Drop for MemoryDc {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }

    struct BitmapHandle(HBITMAP);
    impl Drop for BitmapHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0 .0));
            }
        }
    }

    unsafe {
        let width = GetSystemMetrics(SM_CXSCREEN);
        let height = GetSystemMetrics(SM_CYSCREEN);
        if width <= 0 || height <= 0 {
            return Err(AppError::message(
                "Could not determine the primary display size.",
            ));
        }

        let screen_dc = ScreenDc(GetDC(HWND(std::ptr::null_mut())));
        if screen_dc.0 .0.is_null() {
            return Err(AppError::message(
                "Could not access the primary display for capture.",
            ));
        }

        let memory_dc = MemoryDc(CreateCompatibleDC(screen_dc.0));
        if memory_dc.0 .0.is_null() {
            return Err(AppError::message(
                "Could not prepare the screen capture surface.",
            ));
        }

        let bitmap = BitmapHandle(CreateCompatibleBitmap(screen_dc.0, width, height));
        if bitmap.0 .0.is_null() {
            return Err(AppError::message(
                "Could not allocate a bitmap for the screen capture.",
            ));
        }

        let previous = SelectObject(memory_dc.0, HGDIOBJ(bitmap.0 .0));
        let result = (|| -> Result<Vec<u8>, AppError> {
            BitBlt(
                memory_dc.0,
                0,
                0,
                width,
                height,
                screen_dc.0,
                0,
                0,
                SRCCOPY,
            )
            .map_err(|err| AppError::message(format!("Could not capture the screen: {err}")))?;

            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };

            let mut pixels = vec![0u8; width as usize * height as usize * 4];
            let lines = GetDIBits(
                memory_dc.0,
                bitmap.0,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast::<c_void>()),
                &mut info,
                DIB_RGB_COLORS,
            );
            if lines == 0 {
                return Err(AppError::message(
                    "Could not read the captured screen pixels.",
                ));
            }
            for pixel in pixels.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
            Ok(pixels)
        })();

        let _ = SelectObject(memory_dc.0, previous);

        result.map(|bgra| ScreenCapture {
            width: width as u32,
            height: height as u32,
            bgra,
        })
    }
}

#[cfg(not(windows))]
pub fn capture_primary() -> Result<ScreenCapture, AppError> {
    Err(AppError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u32, height: u32) -> ScreenCapture {
        // Left half dark blue, right half bright red in BGRA order.
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let idx = ((y * width + x) * 4) as usize;
                if x < width / 2 {
                    bgra[idx] = 60;
                    bgra[idx + 1] = 30;
                    bgra[idx + 2] = 10;
                } else {
                    bgra[idx] = 20;
                    bgra[idx + 1] = 40;
                    bgra[idx + 2] = 220;
                }
                bgra[idx + 3] = 255;
            }
        }
        ScreenCapture {
            width,
            height,
            bgra,
        }
    }

    #[test]
    fn jpeg_encoding_produces_a_jpeg_and_data_url() {
        let frame = sample(64, 48);
        let jpeg = frame.vision_jpeg(64, 70).expect("jpeg");
        assert!(jpeg.len() > 2);
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
        let url = jpeg_data_url(&jpeg);
        assert!(url.starts_with("data:image/jpeg;base64,"));
    }

    #[test]
    fn vision_jpeg_caps_the_long_edge() {
        let frame = sample(3200, 1800);
        let jpeg = frame.vision_jpeg(VISION_MAX_EDGE, 70).expect("vision jpeg");
        let decoded = image::load_from_memory(&jpeg).expect("decode");
        assert_eq!(decoded.width().max(decoded.height()), VISION_MAX_EDGE);
    }

    #[test]
    fn dhash_identical_frames_have_zero_distance() {
        let a = sample(160, 90);
        let b = sample(160, 90);
        assert_eq!(hamming(dhash(&a), dhash(&b)), 0);
    }

    #[test]
    fn dhash_detects_a_different_layout() {
        let a = sample(160, 90);
        let mut other = sample(160, 90);
        // Invert the frame by swapping halves: dark and bright sides trade places.
        for y in 0..other.height {
            for x in 0..other.width {
                let idx = ((y * other.width + x) * 4) as usize;
                let r = other.bgra[idx + 2];
                other.bgra[idx + 2] = 255 - r;
            }
        }
        assert!(hamming(dhash(&a), dhash(&other)) > 0);
    }

    #[test]
    fn png_encoding_starts_with_png_signature() {
        let frame = sample(32, 32);
        let png = encode_png(&frame).expect("png");
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert!(png_data_url(&png).starts_with("data:image/png;base64,"));
    }

    #[test]
    fn thumbnails_are_small_data_urls() {
        let frame = sample(640, 360);
        let png_url = frame.thumbnail_png_data_url(32).expect("png thumb");
        assert!(png_url.starts_with("data:image/png;base64,"));
        let png_bytes = base64::engine::general_purpose::STANDARD
            .decode(png_url.trim_start_matches("data:image/png;base64,"))
            .expect("base64 png");
        let decoded = image::load_from_memory(&png_bytes).expect("decode png");
        assert!(decoded.width().max(decoded.height()) <= 32);
        assert_eq!((decoded.width(), decoded.height()), (32, 18));

        let jpeg_url = frame.thumbnail_jpeg_data_url(160, 60).expect("jpeg thumb");
        assert!(jpeg_url.starts_with("data:image/jpeg;base64,"));
        let jpeg_bytes = base64::engine::general_purpose::STANDARD
            .decode(jpeg_url.trim_start_matches("data:image/jpeg;base64,"))
            .expect("base64 jpeg");
        let decoded = image::load_from_memory(&jpeg_bytes).expect("decode jpeg");
        assert_eq!(decoded.width().max(decoded.height()), 160);
    }
}
