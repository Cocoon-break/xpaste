//! 拼接：把多张图排成一张（M09 规则 8）。
//! `layout` 只算位置，前端预览与 `compose` 共用同一份结果。

use image::{Rgba, RgbaImage, imageops};
use serde::{Deserialize, Serialize};

pub const MAX_PIXELS: u64 = 48_000_000;
pub const MAX_SIDE: u32 = 32_000;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Debug)]
pub enum Layout {
    #[serde(rename = "v")]
    Vertical,
    #[serde(rename = "h")]
    Horizontal,
    #[serde(rename = "g")]
    Grid2,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Bg {
    White,
    Black,
    /// 透明（alpha 0）
    None,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CollageOpts {
    pub layout: Layout,
    pub gap: u32,
    pub fit: bool,
    pub bg: Bg,
}

impl CollageOpts {
    /// 间距只允许 0 / 8 / 24，命令层据此拒绝非法入参。
    pub fn valid(&self) -> bool {
        matches!(self.gap, 0 | 8 | 24)
    }
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Serialize, PartialEq, Eq, Debug)]
pub struct Plan {
    pub w: u32,
    pub h: u32,
    pub boxes: Vec<Rect>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CollageError {
    Empty,
    TooLarge,
}

fn clamp32(v: u64) -> u32 {
    v.min(u32::MAX as u64) as u32
}

/// 等比缩放：v × num / den，四舍五入，至少 1。
fn scaled(v: u32, num: u32, den: u32) -> u32 {
    let den = den.max(1) as u64;
    clamp32((v as u64 * num as u64 + den / 2) / den).max(1)
}

pub fn layout(sizes: &[(u32, u32)], o: &CollageOpts) -> Plan {
    let gap = o.gap as u64;
    let n = sizes.len();
    // 画布尺寸用 u64 累加，最后夹到 u32，免得极端输入溢出。
    let mut boxes = Vec::with_capacity(n);
    let max_w = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    let max_h = sizes.iter().map(|s| s.1).max().unwrap_or(0);
    let trim = if n == 0 { 0 } else { gap };
    let (cw, ch);
    match o.layout {
        Layout::Vertical => {
            let mut y = 0u64;
            for &(w, h) in sizes {
                let (bw, bh) = if o.fit {
                    (max_w, scaled(h, max_w, w))
                } else {
                    (w, h)
                };
                boxes.push(Rect {
                    x: 0,
                    y: clamp32(y),
                    w: bw,
                    h: bh,
                });
                y += bh as u64 + gap;
            }
            cw = max_w as u64;
            ch = y - trim;
        }
        Layout::Horizontal => {
            let mut x = 0u64;
            for &(w, h) in sizes {
                let (bw, bh) = if o.fit {
                    (scaled(w, max_h, h), max_h)
                } else {
                    (w, h)
                };
                boxes.push(Rect {
                    x: clamp32(x),
                    y: 0,
                    w: bw,
                    h: bh,
                });
                x += bw as u64 + gap;
            }
            cw = x - trim;
            ch = max_h as u64;
        }
        Layout::Grid2 => {
            let cols = n.min(2) as u64;
            let mut y = 0u64;
            for row in sizes.chunks(2) {
                let cells: Vec<(u32, u32)> = row
                    .iter()
                    .map(|&(w, h)| {
                        if o.fit {
                            (max_w, scaled(h, max_w, w))
                        } else {
                            (w, h)
                        }
                    })
                    .collect();
                let rh = cells.iter().map(|c| c.1).max().unwrap_or(0);
                for (i, &(bw, bh)) in cells.iter().enumerate() {
                    let x = i as u64 * (max_w as u64 + gap);
                    boxes.push(Rect {
                        x: clamp32(x),
                        y: clamp32(y),
                        w: bw,
                        h: bh,
                    });
                }
                y += rh as u64 + gap;
            }
            cw = (cols * max_w as u64 + cols.saturating_sub(1) * gap).min(u32::MAX as u64);
            ch = y - trim;
        }
    }
    Plan {
        w: clamp32(cw),
        h: clamp32(ch),
        boxes,
    }
}

pub fn compose(images: &[RgbaImage], o: &CollageOpts) -> Result<RgbaImage, CollageError> {
    if images.is_empty() {
        return Err(CollageError::Empty);
    }
    let sizes: Vec<_> = images.iter().map(|i| i.dimensions()).collect();
    let p = layout(&sizes, o);
    // 先查上限再分配画布
    if p.w > MAX_SIDE || p.h > MAX_SIDE || p.w as u64 * p.h as u64 > MAX_PIXELS {
        return Err(CollageError::TooLarge);
    }
    let fill = match o.bg {
        Bg::White => Rgba([255, 255, 255, 255]),
        Bg::Black => Rgba([0, 0, 0, 255]),
        Bg::None => Rgba([0, 0, 0, 0]),
    };
    let mut out = RgbaImage::from_pixel(p.w, p.h, fill);
    for (img, b) in images.iter().zip(&p.boxes) {
        if img.dimensions() == (b.w, b.h) {
            imageops::overlay(&mut out, img, b.x as i64, b.y as i64);
        } else {
            let r = imageops::resize(img, b.w, b.h, imageops::FilterType::Lanczos3);
            imageops::overlay(&mut out, &r, b.x as i64, b.y as i64);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(layout: Layout, gap: u32, fit: bool) -> CollageOpts {
        CollageOpts {
            layout,
            gap,
            fit,
            bg: Bg::White,
        }
    }

    #[test]
    fn vertical_fit_scales_to_widest() {
        let p = layout(
            &[(1280, 760), (900, 1120), (1280, 640)],
            &opts(Layout::Vertical, 0, true),
        );
        assert_eq!((p.w, p.h), (1280, 760 + 1593 + 640)); // 1120 × 1280 / 900 = 1592.9 → 1593
        assert_eq!(
            p.boxes[1],
            Rect {
                x: 0,
                y: 760,
                w: 1280,
                h: 1593
            }
        );
    }
    #[test]
    fn horizontal_raw_with_gap() {
        let p = layout(&[(100, 50), (40, 80)], &opts(Layout::Horizontal, 8, false));
        assert_eq!((p.w, p.h), (148, 80));
        assert_eq!(
            p.boxes[1],
            Rect {
                x: 108,
                y: 0,
                w: 40,
                h: 80
            }
        );
    }
    #[test]
    fn grid2_rows_take_tallest() {
        let p = layout(
            &[(100, 50), (100, 80), (100, 30)],
            &opts(Layout::Grid2, 24, true),
        );
        assert_eq!((p.w, p.h), (224, 80 + 24 + 30));
        assert_eq!(
            p.boxes[1],
            Rect {
                x: 124,
                y: 0,
                w: 100,
                h: 80
            }
        );
        assert_eq!(
            p.boxes[2],
            Rect {
                x: 0,
                y: 104,
                w: 100,
                h: 30
            }
        );
    }
    #[test]
    fn compose_rejects_over_limit_before_allocating() {
        let big = RgbaImage::new(8000, 4000); // 3200 万像素
        assert!(matches!(
            compose(&[big.clone(), big], &opts(Layout::Vertical, 0, true)),
            Err(CollageError::TooLarge)
        ));
    }
    #[test]
    fn compose_fills_gap_with_background() {
        let a = RgbaImage::from_pixel(2, 2, Rgba([255, 0, 0, 255]));
        let o = CollageOpts {
            layout: Layout::Vertical,
            gap: 8,
            fit: true,
            bg: Bg::Black,
        };
        let out = compose(&[a.clone(), a.clone()], &o).unwrap();
        assert_eq!(out.get_pixel(0, 4), &Rgba([0, 0, 0, 255]));
        let o = CollageOpts { bg: Bg::None, ..o };
        assert_eq!(compose(&[a.clone(), a], &o).unwrap().get_pixel(0, 4)[3], 0);
    }
    #[test]
    fn empty_gap_validation_and_serde() {
        assert_eq!(
            compose(&[], &opts(Layout::Grid2, 0, true)),
            Err(CollageError::Empty)
        );
        assert!(!opts(Layout::Vertical, 5, true).valid());
        assert!(opts(Layout::Vertical, 24, true).valid());
        assert_eq!(serde_json::to_string(&Layout::Grid2).unwrap(), "\"g\"");
        assert_eq!(serde_json::to_string(&Bg::None).unwrap(), "\"none\"");
    }
}
