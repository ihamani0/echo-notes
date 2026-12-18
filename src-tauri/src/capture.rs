//! Primary display capture and PNG encoding for Screen Assist.

use crate::error::AppError;
use base64::Engine as _;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, RgbaImage};

/// Max edge length for the image sent to OpenAI. The full-resolution frame is
/// kept locally for the overlay so word highlights line up with the pixels.
pub const VISION_MAX_EDGE: u32 = 1600;

/// A raw BGRA8 frame captured from the primary display (top-down rows).
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl CapturedFrame {
    fn to_rgba(&self) -> Result<Vec<u8>, AppError> {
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
        let mut rgba = Vec::with_capacity(expected);
        for pixel in self.bgra.chunks_exact(4) {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
        Ok(rgba)
    }

    /// Encode the full-resolution frame as a PNG.
    pub fn png(&self) -> Result<Vec<u8>, AppError> {
        let rgba = self.to_rgba()?;
        encode_rgba_png(&rgba, self.width, self.height)
    }

    /// Encode a downscaled PNG for the vision model (capped at `max_edge`).
    pub fn vision_png(&self, max_edge: u32) -> Result<Vec<u8>, AppError> {
        let rgba = self.to_rgba()?;
        let largest = self.width.max(self.height);
        if max_edge == 0 || largest <= max_edge {
            return encode_rgba_png(&rgba, self.width, self.height);
        }
        let image = RgbaImage::from_raw(self.width, self.height, rgba).ok_or_else(|| {
            AppError::message("The captured display data could not be loaded for scaling.")
        })?;
        let scale = max_edge as f64 / largest as f64;
        let width = ((self.width as f64 * scale).round() as u32).max(1);
        let height = ((self.height as f64 * scale).round() as u32).max(1);
        let resized = image::imageops::resize(
            &image,
            width,
            height,
            image::imageops::FilterType::Triangle,
        );
        encode_rgba_png(resized.as_raw(), width, height)
    }
}

fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, AppError> {
    let mut bytes = Vec::new();
    let encoder = PngEncoder::new_with_quality(
        &mut bytes,
        CompressionType::Fast,
        FilterType::Adaptive,
    );
    encoder
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|err| AppError::message(format!("Could not encode the capture as PNG: {err}")))?;
    Ok(bytes)
}

/// Encode a captured frame as a full-resolution PNG.
pub fn encode_png(cap: &CapturedFrame) -> Result<Vec<u8>, AppError> {
    cap.png()
}

/// Encode PNG bytes as a `data:image/png;base64,...` URL.
pub fn png_data_url(png: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(png);
    format!("data:image/png;base64,{encoded}")
}

/// Set process DPI awareness before any window is created so captured pixels,
/// monitor bounds and WebView coordinates agree on high-DPI displays.
pub fn init_dpi_awareness() {
    #[cfg(windows)]
    {
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        // Ignoring a failure here keeps startup resilient when awareness was
        // already configured by the manifest or host environment.
        let _ = unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        };
    }
}

/// Capture the primary display into a top-down BGRA8 buffer with opaque alpha.
#[cfg(windows)]
pub fn capture_primary() -> Result<CapturedFrame, AppError> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HBITMAP, HDC, HGDIOBJ, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
    };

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
            // Captured desktop pixels are opaque; normalize the unused alpha byte.
            for pixel in pixels.chunks_exact_mut(4) {
                pixel[3] = 255;
            }
            Ok(pixels)
        })();

        let _ = SelectObject(memory_dc.0, previous);

        result.map(|bgra| CapturedFrame {
            width: width as u32,
            height: height as u32,
            bgra,
        })
    }
}

#[cfg(not(windows))]
pub fn capture_primary() -> Result<CapturedFrame, AppError> {
    Err(AppError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_png_produces_valid_bgra_to_rgba_png() {
        // 2x2 BGRA: top-left blue, top-right green, bottom-left red, bottom-right white.
        let cap = CapturedFrame {
            width: 2,
            height: 2,
            bgra: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        };
        let png = encode_png(&cap).expect("encode png");
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        let decoded = image::load_from_memory(&png).expect("decode png").to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 2));
        assert_eq!(decoded.get_pixel(0, 0).0, [0, 0, 255, 255]);
        assert_eq!(decoded.get_pixel(1, 0).0, [0, 255, 0, 255]);
        assert_eq!(decoded.get_pixel(0, 1).0, [255, 0, 0, 255]);
        assert_eq!(decoded.get_pixel(1, 1).0, [255, 255, 255, 255]);
    }

    #[test]
    fn vision_png_downscales_to_max_edge() {
        let cap = CapturedFrame {
            width: 4,
            height: 2,
            bgra: vec![10, 20, 30, 255].repeat(8),
        };
        let png = cap.vision_png(2).expect("scaled png");
        let decoded = image::load_from_memory(&png).expect("decode png").to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 1));
    }

    #[test]
    fn rgba_conversion_rejects_wrong_buffer_size() {
        let cap = CapturedFrame {
            width: 2,
            height: 2,
            bgra: vec![0; 4],
        };
        assert!(cap.to_rgba().is_err());
    }
}
