//! The privacy screen's picture as the desktop viewers save it: small enough to go over the
//! session's control connection without holding up the input behind it (it is sent there each
//! time the privacy screen goes on with a new picture). The phones do the same in their own code.

use std::borrow::Cow;
use std::io::Cursor;
use std::path::Path;
use uulan_core::config;

/// Longer side of the picture: the host's screens are 4K at most.
const MAX_SIDE: u32 = 3840;
/// A picture up to this size (and MAX_SIDE) is kept as it is, else it becomes a JPEG.
const KEEP_BYTES: usize = 4 << 20;
const JPEG_QUALITY: u8 = 88;

/// Uses the picture at `path` for the privacy screen: checked, scaled down to MAX_SIDE and made a
/// JPEG if it is big, saved where the viewer sends it from. Blocks (a large picture takes a
/// second or so): not on a UI thread. The error is for the user.
pub fn set_privacy_image_file(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("读不了 {}：{e}", path.display()))?;
    if meta.len() > config::PRIVACY_IMAGE_MAX {
        return Err("图片太大了（超过 64 MB）".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("读不了 {}：{e}", path.display()))?;
    if config::picture_kind(&bytes).is_none() {
        return Err("这不是能用的图片：请选 PNG、JPEG、BMP、GIF 或 TIFF".into());
    }
    let small = shrink(&bytes)?;
    config::set_privacy_image_bytes(Some(&small))
}

fn shrink(bytes: &[u8]) -> Result<Cow<'_, [u8]>, String> {
    let unreadable = |e: image::ImageError| format!("读不出这张图片（{e}）：请换一张");
    let (w, h) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("读不出这张图片（{e}）：请换一张"))?
        .into_dimensions()
        .map_err(unreadable)?;
    if bytes.len() <= KEEP_BYTES && w.max(h) <= MAX_SIDE {
        return Ok(Cow::Borrowed(bytes));
    }
    let mut img = image::load_from_memory(bytes).map_err(unreadable)?;
    if w.max(h) > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
    }
    // JPEG has no transparency: transparent parts over black, as the hosts show them.
    let rgba = img.to_rgba8();
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (d, s) in rgb.pixels_mut().zip(rgba.pixels()) {
        let a = s[3] as u16;
        *d = image::Rgb([0, 1, 2].map(|i| ((s[i] as u16 * a + 127) / 255) as u8));
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
        .encode_image(&rgb)
        .map_err(|e| format!("转换图片失败：{e}"))?;
    Ok(Cow::Owned(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 200, 128]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img).write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    #[test]
    fn small_pictures_stay_as_they_are() {
        let b = png(64, 32);
        assert!(matches!(shrink(&b).unwrap(), Cow::Borrowed(_)));
    }

    #[test]
    fn large_pictures_become_a_4k_jpeg() {
        let b = png(5000, 1000);
        let out = shrink(&b).unwrap();
        assert_eq!(config::picture_kind(&out), Some("jpeg"));
        let (w, h) = image::ImageReader::new(Cursor::new(&out[..])).with_guessed_format().unwrap().into_dimensions().unwrap();
        assert_eq!((w, h), (3840, 768));
    }

    #[test]
    fn garbage_is_refused() {
        assert!(shrink(b"\x89PNG not really").is_err());
    }
}
