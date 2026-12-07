//! Text recognition (Windows' own OCR) for scoreboards that aren't
//! seven-segment: printed numbers, LED matrices and video boards.

use crate::{com, textprep};
use std::cell::RefCell;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;

thread_local! {
    /// The engine, made once per thread: None when Windows has no OCR language.
    static ENGINE: RefCell<Option<Option<OcrEngine>>> = const { RefCell::new(None) };
}

fn engine() -> Option<OcrEngine> {
    ENGINE.with(|e| {
        e.borrow_mut()
            .get_or_insert_with(|| {
                let made = OcrEngine::TryCreateFromUserProfileLanguages()
                    .or_else(|_| OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&"en-US".into())?))
                    .ok();
                if made.is_none() {
                    log::warn!("text recognition: Windows has no OCR language installed");
                }
                made
            })
            .clone()
    })
}

/// Read the text in a region (fractions of the frame) of a BGRA frame.
pub fn recognize(data: &[u8], width: usize, height: usize, stride: usize, region: (f32, f32, f32, f32)) -> Option<String> {
    let x0 = ((region.0.max(0.0) * width as f32) as usize).min(width.saturating_sub(1));
    let y0 = ((region.1.max(0.0) * height as f32) as usize).min(height.saturating_sub(1));
    let (w, h) = (((region.2 * width as f32) as usize).min(width - x0), ((region.3 * height as f32) as usize).min(height - y0));
    if w < 4 || h < 4 || data.len() < stride * height {
        return None;
    }
    com::mta();
    let engine = engine()?;
    let limit = (OcrEngine::MaxImageDimension().unwrap_or(2600) as usize).max(256);
    let prepared = textprep::prepare(data, stride, x0, y0, w, h, limit);
    let read = || -> windows::core::Result<String> {
        let buffer = CryptographicBuffer::CreateFromByteArray(&prepared.bgra)?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            prepared.width as i32,
            prepared.height as i32,
            BitmapAlphaMode::Ignore,
        )?;
        let result = engine.RecognizeAsync(&bitmap)?.join()?;
        let mut words = Vec::new();
        for line in result.Lines()? {
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                words.push((r.X, r.Width, word.Text()?.to_string_lossy()));
            }
        }
        Ok(textprep::agree(&words, &prepared.copies))
    };
    match read() {
        Ok(t) => Some(t),
        Err(e) => {
            log::debug!("text recognition: {}", e.message());
            None
        }
    }
}
