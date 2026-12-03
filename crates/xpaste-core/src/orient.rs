//! 按 EXIF 方向摆正图片：面板里的 `<img>` 按 EXIF 方向显示照片，拼接（M09 规则 8）、分割（M08 规则 6）、
//! 钉图（M23 规则 9）、缩略图与二维码坐标（M22）都按摆正后的样子算，和看到的一致。

use std::io::{BufRead, Cursor, Seek};
use std::path::Path;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, ImageResult};

fn decode<R: BufRead + Seek>(r: ImageReader<R>) -> ImageResult<DynamicImage> {
    let mut d = r.with_guessed_format()?.into_decoder()?;
    let o = d.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(d)?;
    img.apply_orientation(o);
    Ok(img)
}

/// 按内容识别格式解码图片文件并按 EXIF 方向摆正。
pub fn open_oriented(path: &Path) -> ImageResult<DynamicImage> {
    decode(ImageReader::open(path)?)
}

/// 同 `open_oriented`，输入为内存里的图片字节。
pub fn load_oriented(bytes: &[u8]) -> ImageResult<DynamicImage> {
    decode(ImageReader::new(Cursor::new(bytes)))
}

/// 摆正后的宽高，只读文件头不解码；读不出时为 `None`。
pub fn oriented_dimensions(path: &Path) -> Option<(u32, u32)> {
    let mut d = ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let (w, h) = d.dimensions();
    let o = d.orientation().unwrap_or(Orientation::NoTransforms);
    Some(if swaps(o) { (h, w) } else { (w, h) })
}

/// 转 90° / 270° 的方向摆正后宽高互换。
fn swaps(o: Orientation) -> bool {
    use Orientation::*;
    matches!(o, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::jpeg::JpegEncoder;
    use image::{ImageEncoder, Rgb, RgbImage};

    /// 16×8 的 JPEG：左半红、右半蓝，EXIF 方向 6（顺时针转 90° 才是正的）。
    fn rotated_jpeg() -> Vec<u8> {
        let img = RgbImage::from_fn(16, 8, |x, _| {
            if x < 8 {
                Rgb([255, 0, 0])
            } else {
                Rgb([0, 0, 255])
            }
        });
        // TIFF 头（小端）+ 一个 IFD，只有 Orientation(0x0112) = 6
        let exif = vec![
            b'I', b'I', 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0,
            0,
        ];
        let mut out = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut out, 95);
        enc.set_exif_metadata(exif).unwrap();
        enc.write_image(img.as_raw(), 16, 8, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }

    #[test]
    fn exif_rotation_is_applied_to_pixels_and_dimensions() {
        let jpg = rotated_jpeg();
        let img = load_oriented(&jpg).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (8, 16));
        // 顺时针转 90°：原来的左半（红）到了上面
        let (top, bottom) = (img.get_pixel(4, 2), img.get_pixel(4, 13));
        assert!(top[0] > 200 && top[2] < 60, "{top:?}");
        assert!(bottom[2] > 200 && bottom[0] < 60, "{bottom:?}");
        let path = std::env::temp_dir().join(format!("xpaste-orient-{}.jpg", std::process::id()));
        std::fs::write(&path, &jpg).unwrap();
        assert_eq!(oriented_dimensions(&path), Some((8, 16)));
        assert_eq!(open_oriented(&path).unwrap().width(), 8);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn only_quarter_turns_swap_sides() {
        use Orientation::*;
        for o in [Rotate90, Rotate270, Rotate90FlipH, Rotate270FlipH] {
            assert!(swaps(o));
        }
        for o in [NoTransforms, Rotate180, FlipHorizontal, FlipVertical] {
            assert!(!swaps(o));
        }
    }
}
