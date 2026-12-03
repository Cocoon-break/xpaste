//! 分割长图：找空白行并按切口切成几张（M08）。
//! 只做像素计算，命令层与面板的切口吸附都建立在这里的结果上。

use image::{ImageEncoder, RgbaImage, codecs::png::PngEncoder, imageops};

/// 空白带至少这么多行才算一段。
const MIN_BAND: u32 = 8;
/// 顶部和底部这么多行内不找空白带。
const EDGE: u32 = 40;
/// 一行里每个采样像素与首像素各分量的最大差。
const TOLERANCE: u8 = 6;

/// 每张至少多高（像素），同前端 `src/split.ts` 的 `MIN_GAP`
const MIN_GAP: u32 = 120;

/// 高至少是宽的 2.5 倍、且至少能切成两张各 `MIN_GAP` 高的图才算长图（M08 规则 6）。
pub fn is_long(w: u32, h: u32) -> bool {
    w > 0 && h >= 2 * MIN_GAP && h as u64 * 2 >= w as u64 * 5
}

fn row_blank(img: &RgbaImage, y: u32) -> bool {
    let first = *img.get_pixel(0, y);
    (2..img.width()).step_by(2).all(|x| {
        let p = img.get_pixel(x, y);
        p.0.iter()
            .zip(first.0)
            .all(|(a, b)| a.abs_diff(b) <= TOLERANCE)
    })
}

/// 空白带 `[start, end)`，按 y 升序；每隔 2 列采样，照片之类没有空白行时返回空。
pub fn blank_bands(img: &RgbaImage) -> Vec<(u32, u32)> {
    let (w, h) = img.dimensions();
    let mut out = Vec::new();
    if w == 0 || h <= EDGE * 2 {
        return out;
    }
    let mut start = None;
    // 多走一行（哨兵）用来收尾最后一段
    for y in EDGE..=h - EDGE {
        let blank = y < h - EDGE && row_blank(img, y);
        match (blank, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                if y - s >= MIN_BAND {
                    out.push((s, y));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// 每张的 `[y0, y1)`；第 i > 0 张向上多带 `overlap` 行。
/// 切口须严格递增且都在 `(0, h)` 内，否则返回空。
pub fn pieces(h: u32, cuts: &[u32], overlap: u32) -> Vec<(u32, u32)> {
    let ok = cuts.iter().all(|&c| c > 0 && c < h) && cuts.windows(2).all(|p| p[0] < p[1]);
    if !ok {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(cuts.len() + 1);
    let mut y0 = 0;
    for &c in cuts.iter().chain([&h]) {
        out.push((y0, c));
        y0 = c.saturating_sub(overlap);
    }
    out
}

/// 截取 `[y0, y1)` 行编成 PNG；越界按图高截断，结果为空（y0 >= y1）返回空 Vec。
pub fn crop_png(img: &RgbaImage, y0: u32, y1: u32) -> Vec<u8> {
    let y1 = y1.min(img.height());
    if y0 >= y1 {
        return Vec::new();
    }
    let part = imageops::crop_imm(img, 0, y0, img.width(), y1 - y0).to_image();
    let mut buf = Vec::new();
    PngEncoder::new(&mut buf)
        .write_image(
            part.as_raw(),
            part.width(),
            part.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map(|_| buf)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn fixture() -> RgbaImage {
        let mut img = RgbaImage::from_pixel(600, 2000, Rgba([240, 240, 240, 255]));
        for (a, b) in [(300, 330), (900, 1200)] {
            for y in a..b {
                for x in 50..550 {
                    img.put_pixel(x, y, Rgba([30, 120, 220, 255]));
                }
            }
        }
        img
    }

    fn noisy(w: u32, h: u32) -> RgbaImage {
        // 每行第 2 列与首列相差 14（或 242），必超过容差
        RgbaImage::from_fn(w, h, |x, y| {
            let v = ((x * 7 + y * 13) % 256) as u8;
            Rgba([v, v, v, 255])
        })
    }

    #[test]
    fn bands_found_between_bubbles_not_in_edges() {
        let b = blank_bands(&fixture());
        assert!(b.contains(&(330, 900)));
        assert!(b.iter().all(|&(s, e)| s >= 40 && e <= 1960));
    }

    #[test]
    fn photo_has_no_bands() {
        assert!(blank_bands(&noisy(400, 1500)).is_empty());
    }

    #[test]
    fn short_band_ignored() {
        // 只有 [100,107) 7 行空白，其余行内容不均匀
        let mut img = RgbaImage::from_pixel(100, 400, Rgba([0, 0, 0, 255]));
        for y in (0..400).filter(|y| !(100..107).contains(y)) {
            for x in (0..100).step_by(2) {
                img.put_pixel(x, y, Rgba([(x * 5 + y) as u8, 255, 0, 255]));
            }
        }
        assert!(blank_bands(&img).is_empty());
    }

    #[test]
    fn pieces_with_overlap_and_bad_cuts() {
        assert_eq!(
            pieces(1000, &[400, 700], 40),
            vec![(0, 400), (360, 700), (660, 1000)]
        );
        assert!(pieces(1000, &[700, 400], 0).is_empty());
        assert!(pieces(1000, &[1000], 0).is_empty());
        assert!(pieces(1000, &[0], 0).is_empty());
        assert_eq!(pieces(1000, &[], 0), vec![(0, 1000)]);
        assert_eq!(pieces(1000, &[30], 40), vec![(0, 30), (0, 1000)]);
    }

    #[test]
    fn long_threshold() {
        assert!(is_long(400, 1000));
        assert!(!is_long(400, 999));
        assert!(!is_long(0, 0), "宽为 0（尺寸未知）不算长图");
        assert!(!is_long(0, 500));
        // 太矮的切不出两张各 MIN_GAP 高的图
        assert!(!is_long(10, 239));
        assert!(is_long(96, 240));
    }

    #[test]
    fn crop_png_rows_and_clamp() {
        let img = fixture();
        let dec = |b: &[u8]| image::load_from_memory(b).unwrap().to_rgba8();
        let c = dec(&crop_png(&img, 290, 340));
        assert_eq!(c.dimensions(), (600, 50));
        assert_eq!(c.get_pixel(100, 5), img.get_pixel(100, 295));
        assert_eq!(dec(&crop_png(&img, 1990, 5000)).height(), 10);
        assert!(crop_png(&img, 10, 10).is_empty());
        assert!(crop_png(&img, 5000, 6000).is_empty());
    }
}
