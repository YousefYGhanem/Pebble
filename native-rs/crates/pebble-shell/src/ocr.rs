// The text in a picture, with Windows' own OCR in the user's languages (native/Ocr.cs).
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::core::{Error, HRESULT, Result};

/// The lines of text OCR reads in a PNG (or any picture Windows decodes). Blocks for a moment: call it off the UI thread.
pub fn ocr_png(bytes: &[u8]) -> Result<String> {
    let stream = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&stream)?;
    w.WriteBytes(bytes)?;
    w.StoreAsync()?.join()?;
    w.DetachStream()?;
    stream.Seek(0)?;
    let dec = BitmapDecoder::CreateAsync(&stream)?.join()?;
    // OCR has a size limit: very large captures (4K screens) shrink to fit
    let (pw, ph) = (dec.PixelWidth()?, dec.PixelHeight()?);
    let scale = (OcrEngine::MaxImageDimension()? as f64 / pw.max(ph).max(1) as f64).min(1.0);
    let t = BitmapTransform::new()?;
    t.SetScaledWidth((pw as f64 * scale) as u32)?;
    t.SetScaledHeight((ph as f64 * scale) as u32)?;
    let bmp = dec
        .GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?
        .join()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| Error::new(HRESULT(0x80004005u32 as i32), "no OCR language installed"))?;
    let lines = engine.RecognizeAsync(&bmp)?.join()?.Lines()?;
    Ok(lines.into_iter().map(|l| l.Text().map(|t| t.to_string_lossy()).unwrap_or_default()).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::w;

    /// "Pebble reads this" drawn black on white, as PNG.
    fn rendered() -> Vec<u8> {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, 600, 120);
            ReleaseDC(None, screen);
            let old = SelectObject(dc, bmp.into());
            FillRect(dc, &RECT { left: 0, top: 0, right: 600, bottom: 120 }, HBRUSH(GetStockObject(WHITE_BRUSH).0));
            let font = CreateFontW(64, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Arial"));
            SelectObject(dc, font.into());
            let _ = TextOutW(dc, 20, 25, &"Pebble reads this".encode_utf16().collect::<Vec<_>>());
            SelectObject(dc, old);
            let png = crate::image::encode(&crate::image::from_hbitmap(bmp).unwrap()).unwrap();
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(dc);
            png
        }
    }

    #[test]
    fn reads_rendered_text() {
        match super::ocr_png(&rendered()) {
            Ok(text) => assert!(text.to_lowercase().contains("pebble"), "{text}"),
            // a PC without an OCR language for its account: nothing to check
            Err(e) if e.message().contains("no OCR language") => {}
            Err(e) => panic!("{e}"),
        }
    }
}
