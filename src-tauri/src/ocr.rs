//! Windows built-in text recognition (WinRT OCR) over a captured frame.

use crate::capture::CapturedFrame;
use crate::error::AppError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OcrWord {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OcrResult {
    pub text: String,
    pub lines: Vec<String>,
    pub words: Vec<OcrWord>,
}

/// Convert a WinRT OCR bounding box (DIPs) to physical pixels in the capture.
pub fn scale_rect(x: f32, y: f32, w: f32, h: f32, scale: f32) -> (i32, i32, i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let width = if w.is_finite() && w > 0.0 {
        ((w * scale).round() as i32).max(1)
    } else {
        0
    };
    let height = if h.is_finite() && h > 0.0 {
        ((h * scale).round() as i32).max(1)
    } else {
        0
    };
    let left = if x.is_finite() {
        ((x * scale).round() as i32).max(0)
    } else {
        0
    };
    let top = if y.is_finite() {
        ((y * scale).round() as i32).max(0)
    } else {
        0
    };
    (left, top, width, height)
}

fn clamp_word_to_frame(word: &mut OcrWord, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    word.x = word.x.clamp(0, width - 1);
    word.y = word.y.clamp(0, height - 1);
    word.w = word.w.max(1).min(width - word.x);
    word.h = word.h.max(1).min(height - word.y);
}

/// Run Windows OCR over a captured primary-display frame.
/// The configured language is preferred, then the user's profile languages,
/// then `en-US`.
pub async fn recognize(cap: CapturedFrame, language: &str) -> Result<OcrResult, AppError> {
    #[cfg(windows)]
    {
        let language = language.to_string();
        tokio::task::spawn_blocking(move || recognize_blocking(&cap, &language))
            .await
            .map_err(|err| {
                AppError::message(format!(
                    "Windows screen text recognition stopped unexpectedly: {err}"
                ))
            })?
    }

    #[cfg(not(windows))]
    {
        let _ = (cap, language);
        Err(AppError::Unsupported)
    }
}

#[cfg(windows)]
fn recognize_blocking(cap: &CapturedFrame, language: &str) -> Result<OcrResult, AppError> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    use windows::Win32::UI::HiDpi::GetDpiForSystem;

    struct RoGuard;
    impl Drop for RoGuard {
        fn drop(&mut self) {
            unsafe {
                RoUninitialize();
            }
        }
    }

    let ro_guard = match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        Ok(()) => Some(RoGuard),
        Err(err) => {
            // RPC_E_CHANGED_MODE: the worker thread was already initialized in
            // another apartment; WinRT can still be used without uninitializing.
            if err.code().0 as u32 == 0x8001_0106 {
                None
            } else {
                return Err(AppError::message(format!(
                    "Windows screen text recognition could not start: {err}"
                )));
            }
        }
    };

    let engine = create_engine(language)?;

    let writer = DataWriter::new().map_err(|err| {
        AppError::message(format!(
            "Windows screen text recognition could not prepare the capture: {err}"
        ))
    })?;
    writer.WriteBytes(&cap.bgra).map_err(|err| {
        AppError::message(format!(
            "Windows screen text recognition could not read the capture: {err}"
        ))
    })?;
    let buffer = writer.DetachBuffer().map_err(|err| {
        AppError::message(format!(
            "Windows screen text recognition could not read the capture: {err}"
        ))
    })?;
    let _ = writer.Close();

    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        cap.width as i32,
        cap.height as i32,
    )
    .map_err(|err| {
        AppError::message(format!(
            "Windows screen text recognition could not read the capture: {err}"
        ))
    })?;

    let result = engine
        .RecognizeAsync(&bitmap)
        .and_then(|operation| operation.get())
        .map_err(|err| {
            AppError::message(format!(
                "Windows could not read text on the screen: {err}"
            ))
        })?;

    let dpi = unsafe { GetDpiForSystem() };
    let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
    let width = cap.width as i32;
    let height = cap.height as i32;

    let mut lines_out: Vec<String> = Vec::new();
    let mut words_out: Vec<OcrWord> = Vec::new();
    let lines = result.Lines().map_err(|err| {
        AppError::message(format!("Windows could not read the recognized text: {err}"))
    })?;
    let line_count = lines.Size().map_err(|err| {
        AppError::message(format!("Windows could not read the recognized text: {err}"))
    })?;
    for index in 0..line_count {
        let line = lines.GetAt(index).map_err(|err| {
            AppError::message(format!("Windows could not read the recognized text: {err}"))
        })?;
        let line_text = line
            .Text()
            .map_err(|err| {
                AppError::message(format!("Windows could not read the recognized text: {err}"))
            })?
            .to_string_lossy();
        lines_out.push(line_text);

        let words = line.Words().map_err(|err| {
            AppError::message(format!("Windows could not read the recognized text: {err}"))
        })?;
        let word_count = words.Size().map_err(|err| {
            AppError::message(format!("Windows could not read the recognized text: {err}"))
        })?;
        for word_index in 0..word_count {
            let word = words.GetAt(word_index).map_err(|err| {
                AppError::message(format!(
                    "Windows could not read the recognized text: {err}"
                ))
            })?;
            let text = word
                .Text()
                .map_err(|err| {
                    AppError::message(format!(
                        "Windows could not read the recognized text: {err}"
                    ))
                })?
                .to_string_lossy();
            if text.trim().is_empty() {
                continue;
            }
            let rect = word.BoundingRect().map_err(|err| {
                AppError::message(format!(
                    "Windows could not read the recognized text: {err}"
                ))
            })?;
            let (x, y, w, h) = scale_rect(rect.X, rect.Y, rect.Width, rect.Height, scale);
            let mut entry = OcrWord { text, x, y, w, h };
            clamp_word_to_frame(&mut entry, width, height);
            words_out.push(entry);
        }
    }

    let text = lines_out.join("\n").trim().to_string();
    drop(ro_guard);

    Ok(OcrResult {
        text,
        lines: lines_out,
        words: words_out,
    })
}

#[cfg(windows)]
fn create_engine(language: &str) -> Result<windows::Media::Ocr::OcrEngine, AppError> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Media::Ocr::OcrEngine;

    let configured = language.trim();
    if !configured.is_empty() {
        let tag = HSTRING::from(configured);
        if let Ok(lang) = Language::CreateLanguage(&tag) {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok(engine);
            }
        }
    }

    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }

    if !configured.eq_ignore_ascii_case("en-US") {
        let tag = HSTRING::from("en-US");
        if let Ok(lang) = Language::CreateLanguage(&tag) {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok(engine);
            }
        }
    }

    let requested = if configured.is_empty() {
        "en-US"
    } else {
        configured
    };
    Err(AppError::message(format!(
        "Windows screen text recognition is not available for `{requested}`. Install the language pack in Windows Settings and try again."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_rect_converts_dips_to_physical_pixels() {
        assert_eq!(scale_rect(10.0, 20.0, 100.0, 30.0, 1.5), (15, 30, 150, 45));
        assert_eq!(scale_rect(1.2, 2.6, 10.4, 9.5, 1.25), (2, 3, 13, 12));
    }

    #[test]
    fn scale_rect_handles_invalid_values() {
        assert_eq!(scale_rect(5.0, 6.0, 7.0, 8.0, f32::NAN), (5, 6, 7, 8));
        assert_eq!(scale_rect(-4.0, -9.0, 0.0, -2.0, 2.0), (0, 0, 0, 0));
    }

    #[test]
    fn clamp_word_keeps_box_inside_frame() {
        let mut word = OcrWord {
            text: "x".into(),
            x: 190,
            y: 1070,
            w: 40,
            h: 30,
        };
        clamp_word_to_frame(&mut word, 200, 1080);
        assert_eq!((word.x, word.y, word.w, word.h), (190, 1070, 10, 10));
    }

    #[tokio::test]
    async fn recognize_is_unsupported_off_windows() {
        #[cfg(not(windows))]
        {
            let frame = CapturedFrame {
                width: 1,
                height: 1,
                bgra: vec![0, 0, 0, 255],
            };
            let err = recognize(frame, "en-US").await.unwrap_err();
            assert_eq!(err, AppError::Unsupported);
        }
    }
}
