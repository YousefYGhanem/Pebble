// PNG in and out with WIC (no image crate): clipboard pictures, thumbnails, snips.
use crate::clip::Picture;
use windows::Win32::Graphics::Gdi::{HBITMAP, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IStream, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Interface, Result};

/// The list's preview size, px.
const THUMB: u32 = 96;

fn factory() -> Result<IWICImagingFactory> {
    // STA, so a later OleInitialize on the UI thread still works; already initialised (any mode) is fine
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

/// The first frame of a PNG (or any picture WIC reads).
pub(crate) fn decode(bytes: &[u8]) -> Result<IWICBitmapSource> {
    unsafe {
        let stream = SHCreateMemStream(Some(bytes)).ok_or_else(windows::core::Error::from_thread)?;
        let dec = factory()?.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        dec.GetFrame(0)?.cast()
    }
}

/// A GDI bitmap (the clipboard's CF_BITMAP) as a picture; its alpha is ignored (DIBs mostly leave it 0).
pub(crate) fn from_hbitmap(bmp: HBITMAP) -> Result<IWICBitmapSource> {
    unsafe { factory()?.CreateBitmapFromHBITMAP(bmp, HPALETTE::default(), WICBitmapIgnoreAlpha)?.cast() }
}

/// The picture as PNG.
pub(crate) fn encode(src: &IWICBitmapSource) -> Result<Vec<u8>> {
    unsafe {
        let f = factory()?;
        let stream: IStream = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let enc = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h)?;
        frame.SetSize(w, h)?;
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut fmt)?;
        frame.WriteSource(src, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
        let mut len = 0u64;
        stream.Seek(0, windows::Win32::System::Com::STREAM_SEEK_END, Some(&mut len))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let len = len as usize;
        let mut out = vec![0u8; len];
        let mut read = 0;
        stream.Read(out.as_mut_ptr().cast(), len as u32, Some(&mut read)).ok()?;
        out.truncate(read as usize);
        Ok(out)
    }
}

/// Size, PNG and a small preview of a picture.
pub(crate) fn picture(src: &IWICBitmapSource) -> Result<Picture> {
    let (mut width, mut height) = (0, 0);
    unsafe { src.GetSize(&mut width, &mut height)? };
    let scale = (THUMB as f64 / width.max(height).max(1) as f64).min(1.0);
    let thumb = if scale < 1.0 {
        let s = unsafe { factory()?.CreateBitmapScaler()? };
        let (tw, th) = (((width as f64 * scale) as u32).max(1), ((height as f64 * scale) as u32).max(1));
        unsafe { s.Initialize(src, tw, th, WICBitmapInterpolationModeFant)? };
        encode(&s.cast()?)?
    } else {
        encode(src)?
    };
    Ok(Picture { png: encode(src)?, width, height, thumb })
}

/// The picture's pixels as 32-bit BGRA, top row first.
pub(crate) fn bgra(src: &IWICBitmapSource) -> Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let conv = factory()?.CreateFormatConverter()?;
        conv.Initialize(src, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        conv.GetSize(&mut w, &mut h)?;
        let mut px = vec![0u8; w as usize * h as usize * 4];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok((w, h, px))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_round_trip_and_thumbnail() {
        let (w, h) = (300u32, 150u32);
        let px: Vec<u8> = (0..w * h).flat_map(|i| [(i % 256) as u8, 40, 200, 255]).collect();
        let src: IWICBitmapSource = unsafe {
            factory().unwrap().CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGRA, w * 4, &px).unwrap().cast().unwrap()
        };
        let p = picture(&src).unwrap();
        assert_eq!((p.width, p.height), (w, h));
        assert_eq!(&p.png[1..4], b"PNG");
        let (tw, th, _) = bgra(&decode(&p.thumb).unwrap()).unwrap();
        assert_eq!((tw, th), (96, 48));
        let (_, _, back) = bgra(&decode(&p.png).unwrap()).unwrap();
        assert_eq!(back, px);
    }
}
