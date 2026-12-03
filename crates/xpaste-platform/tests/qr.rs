//! 二维码解码（M22）：rqrr 两端可测；macOS 另与 Vision 对照。

use image::{DynamicImage, ImageFormat, Luma, Rgba, RgbaImage};
use std::io::Cursor;

fn qr_luma(text: &str) -> image::GrayImage {
    qrcode::QrCode::new(text)
        .unwrap()
        .render::<Luma<u8>>()
        .quiet_zone(false)
        .min_dimensions(200, 200)
        .build()
}

/// 800×500 白底（码本体不带静区，位置即码左上角），码 A 在 (520,80)，码 B 在 (60,260)
fn fixture() -> RgbaImage {
    let mut img = RgbaImage::from_pixel(800, 500, Rgba([255, 255, 255, 255]));
    for (text, x, y) in [
        ("https://a.example/1", 520, 80),
        ("报名编号 A-2026", 60, 260),
    ] {
        let q = DynamicImage::ImageLuma8(qr_luma(text)).to_rgba8();
        image::imageops::overlay(&mut img, &q, x, y);
    }
    img
}

fn png_of(img: RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .unwrap();
    out
}

fn blank(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
}

#[test]
fn rqrr_finds_both_codes_with_relative_boxes() {
    let codes = xpaste_platform::decode_qr_rqrr(&fixture()).unwrap();
    let mut texts: Vec<_> = codes.iter().map(|c| c.text.as_str()).collect();
    texts.sort();
    assert_eq!(texts, ["https://a.example/1", "报名编号 A-2026"]);
    let a = codes.iter().find(|c| c.text.starts_with("https")).unwrap();
    assert!(
        (a.x - 520.0 / 800.0).abs() < 0.02 && (a.y - 80.0 / 500.0).abs() < 0.03,
        "{a:?}"
    );
}

/// 1080×7900 的长截图，两个每小格 3 px 的码：一个落在第 1、2 块的重叠处，一个在底部。
/// 整张缩到长边 2000 px 后小格不到 1 px 认不出；分块按短边算缩放，都找得到，重叠处的只留一个。
#[test]
fn long_image_codes_found_by_tiles() {
    let mut img = blank(1080, 7900);
    for (text, x, y) in [
        ("https://long.example/top", 300, 1200),
        ("WIFI:S:Bottom;T:WPA;P:pw;;", 600, 7600),
    ] {
        let q = qrcode::QrCode::new(text)
            .unwrap()
            .render::<Luma<u8>>()
            .quiet_zone(false)
            .module_dimensions(3, 3)
            .build();
        image::imageops::overlay(&mut img, &DynamicImage::ImageLuma8(q).to_rgba8(), x, y);
    }
    let png = png_of(img);
    assert!(xpaste_platform::detect_qr(&png, 2000).unwrap().is_empty());
    let mut codes = xpaste_platform::detect_qr_tiled(&png, 2000).unwrap();
    codes.sort_by(|a, b| a.y.total_cmp(&b.y));
    let texts: Vec<_> = codes.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        texts,
        ["https://long.example/top", "WIFI:S:Bottom;T:WPA;P:pw;;"]
    );
    let (a, b) = (&codes[0], &codes[1]);
    assert!(
        (a.x - 300.0 / 1080.0).abs() < 0.02 && (a.y - 1200.0 / 7900.0).abs() < 0.005,
        "{a:?}"
    );
    assert!(
        (b.x - 600.0 / 1080.0).abs() < 0.02 && (b.y - 7600.0 / 7900.0).abs() < 0.005,
        "{b:?}"
    );
}

#[test]
fn no_code_is_empty_not_error() {
    assert!(
        xpaste_platform::detect_qr(&png_of(blank(400, 300)), 2000)
            .unwrap()
            .is_empty()
    );
}

#[cfg(target_os = "macos")]
#[test]
fn vision_matches_rqrr_on_fixture() {
    let mut vision = xpaste_platform::detect_qr(&png_of(fixture()), 2000).unwrap();
    let mut rqrr = xpaste_platform::decode_qr_rqrr(&fixture()).unwrap();
    vision.sort_by(|a, b| a.text.cmp(&b.text));
    rqrr.sort_by(|a, b| a.text.cmp(&b.text));
    assert_eq!(vision.len(), 2);
    for (v, r) in vision.iter().zip(&rqrr) {
        assert_eq!(v.text, r.text);
        assert!(
            (v.x - r.x).abs() < 0.02 && (v.y - r.y).abs() < 0.02,
            "{v:?} vs {r:?}"
        );
        assert!(
            (v.w - r.w).abs() < 0.02 && (v.h - r.h).abs() < 0.02,
            "{v:?} vs {r:?}"
        );
    }
}
