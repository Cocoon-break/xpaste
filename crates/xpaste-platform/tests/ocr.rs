use std::path::Path;

use xpaste_platform::{OcrError, ocr_available, ocr_png, ocr_png_bytes};

#[test]
fn ocr_reads_fixture_text() {
    if !ocr_available() {
        eprintln!("skip: no OCR engine");
        return;
    }
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ocr-zh.png");
    let r = ocr_png(Path::new(fixture), 2000).unwrap().unwrap();
    assert!(r.text.contains("2026"), "{}", r.text); // 两端都能认数字
    if cfg!(target_os = "macos") {
        assert!(r.text.contains("预算"), "{}", r.text);
    }
    assert!(r.confidence > 0.0);
    // 缩小后仍可识别：长边 400 px
    let small = ocr_png(Path::new(fixture), 400).unwrap().unwrap();
    assert!(small.text.contains("2026"), "{}", small.text);
}

// Windows：每次调用都初始化又释放 COM；最后一次释放若拆掉整个 COM，windows crate 缓存的 OcrEngine
// 工厂就成了悬垂指针，下一次调用访问违例（CI 实测）。连续调用要能一直工作
#[test]
fn ocr_survives_repeated_calls() {
    for _ in 0..3 {
        let _ = ocr_available();
        let _ = ocr_png(Path::new("/nonexistent.png"), 2000);
        // 解码失败前已初始化 COM
        let _ = ocr_png_bytes(b"not a png", 2000);
    }
}

#[test]
fn ocr_missing_file_is_decode_error() {
    assert!(matches!(
        ocr_png(Path::new("/nonexistent.png"), 2000),
        Err(OcrError::Decode)
    ));
}

// 截图识别文字直接传 PNG 字节，不落临时文件（M23 规则 7）
#[test]
fn ocr_reads_png_bytes() {
    assert!(matches!(
        ocr_png_bytes(b"not a png", 2000),
        Err(OcrError::Decode)
    ));
    if !ocr_available() {
        eprintln!("skip: no OCR engine");
        return;
    }
    let png = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/ocr-zh.png"
    ))
    .unwrap();
    let r = ocr_png_bytes(&png, 8000).unwrap().unwrap();
    assert!(r.text.contains("2026"), "{}", r.text);
}

#[test]
fn ocr_scale_table() {
    assert_eq!(xpaste_platform::ocr_scale(274, 363), 3.0);
    assert_eq!(xpaste_platform::ocr_scale(500, 900), 2.0);
    assert_eq!(xpaste_platform::ocr_scale(1200, 1600), 1.0);
}

/// 黑字的墨迹外框（像素），当作“画字的矩形”。
#[cfg(target_os = "macos")]
fn ink_bbox(png: &[u8]) -> [f32; 4] {
    let img = image::load_from_memory(png).unwrap().to_luma8();
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p.0[0] < 128 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    [x0 as f32, y0 as f32, x1 as f32, y1 as f32]
}

#[cfg(target_os = "macos")]
fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// 带位置的识别。系统识别偶发出错（同一进程里连着几次都见过），出错再试两次，三次都错才算失败
#[cfg(target_os = "macos")]
fn lines_of(png: &[u8]) -> Vec<xpaste_platform::OcrLine> {
    let mut last = None;
    for _ in 0..3 {
        match xpaste_platform::ocr_lines(png, 8000) {
            Ok(r) => return r.expect("macOS 总有识别引擎"),
            Err(e) => last = Some(e),
        }
    }
    panic!("识别连着出错三次：{last:?}")
}

#[cfg(target_os = "macos")]
#[test]
fn lines_have_quads() {
    let png = fixture("ocr-line.png");
    let lines = lines_of(&png);
    assert_eq!(lines.len(), 1);
    let l = &lines[0];
    assert_eq!(l.text, "会议改到三点");
    let [x0, y0, x1, y1] = ink_bbox(&png);
    // 四个角都落在画字矩形（墨迹外框）±8 px 内。本机（macOS 27）实测最多差 3.9 px（行高 73 px），
    // 系统升级会换识别模型、框跟着变，留一倍的余量；8 px 约行高的 11%，偏得更多就框不住字了
    for (q, want) in l.quad.iter().zip([[x0, y0], [x1, y0], [x1, y1], [x0, y1]]) {
        assert!(
            (q[0] - want[0]).abs() <= 8.0 && (q[1] - want[1]).abs() <= 8.0,
            "{:?}",
            l.quad
        );
    }
    assert_eq!(l.chars.len(), 6);
    assert!(
        l.chars
            .windows(2)
            .all(|w| w[0][0] < w[1][0] && w[0][1] <= w[1][1])
    );
    assert!(
        l.chars
            .iter()
            .all(|c| c[0] >= 0.0 && c[1] <= 1.0 && c[0] < c[1])
    );
    assert!(
        l.chars[0][0] <= 0.1 && l.chars[5][1] >= 0.9,
        "{:?}",
        l.chars
    );
    // 相邻两字中心间距彼此相差不超过 35%
    let gaps: Vec<f32> = l
        .chars
        .windows(2)
        .map(|w| (w[1][0] + w[1][1] - w[0][0] - w[0][1]) / 2.0)
        .collect();
    let (lo, hi) = gaps
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &g| (a.min(g), b.max(g)));
    assert!(hi <= lo * 1.35, "{gaps:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn tilted_line_quad() {
    let lines = lines_of(&fixture("ocr-line-tilt.png"));
    assert_eq!(lines.len(), 1);
    let q = lines[0].quad;
    let width = (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1]);
    assert!(q[1][1] - q[0][1] >= 0.15 * width, "{q:?}");
    // 上边长约等于画字宽度（原图水平字宽 / cos12°）。本机实测只差 0.4%，放到 ±15%：
    // 斜行的框比正行的更随模型变；15% 约 71 px，不到一个字宽（约 78 px），差不到一个字还算框住了这行
    let [x0, _, x1, _] = ink_bbox(&fixture("ocr-line.png"));
    let drawn = x1 - x0;
    assert!((width - drawn).abs() <= 0.15 * drawn, "{width} vs {drawn}");
    assert_eq!(lines[0].chars.len(), 6);
}

/// 文字识别子进程（M22 规则 16）：两种模式往返一遍，结果能反序列化
#[cfg(target_os = "macos")]
#[test]
fn ocr_child_round_trip() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/ocr-zh.png");
    let png = std::fs::read(fixture).unwrap();
    let run = |mode: &str| {
        let mut out = Vec::new();
        xpaste_platform::ocr_child(&[mode.into(), "2000".into()], &mut &png[..], &mut out).unwrap();
        out
    };
    let t: Result<Option<xpaste_platform::OcrText>, String> =
        serde_json::from_slice(&run("text")).unwrap();
    let t = t.unwrap().unwrap();
    assert!(t.text.contains("Budget"), "{}", t.text);
    let l: Result<Option<Vec<xpaste_platform::OcrLine>>, String> =
        serde_json::from_slice(&run("lines")).unwrap();
    assert!(!l.unwrap().unwrap().is_empty());
}

/// 解不开的图：子进程照常退出，输出里写明 decode，父进程据此还原成解码失败（M22 规则 16）
#[cfg(target_os = "macos")]
#[test]
fn ocr_child_reports_decode() {
    for mode in ["text", "lines"] {
        let mut out = Vec::new();
        xpaste_platform::ocr_child(
            &[mode.into(), "2000".into()],
            &mut &b"not a png"[..],
            &mut out,
        )
        .unwrap();
        let r: Result<serde_json::Value, String> = serde_json::from_slice(&out).unwrap();
        assert_eq!(r, Err("decode".to_string()));
    }
}

/// 子进程不另设输入上限（M22 规则 16）：改字最多 100 MP 的照片、大屏截图重编码后常超过 20 MB，
/// 调用方已各自限过大小，子进程照常识别
#[cfg(target_os = "macos")]
#[test]
fn ocr_child_accepts_large_png() {
    let mut seed = 1u32;
    let img = image::RgbaImage::from_fn(3000, 2000, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        image::Rgba(seed.to_le_bytes())
    });
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    assert!(png.len() > 20 << 20, "{} 字节", png.len());
    let args = ["text".to_string(), "64".to_string()];
    let mut out = Vec::new();
    xpaste_platform::ocr_child(&args, &mut &png[..], &mut out).unwrap();
    let r: Result<Option<xpaste_platform::OcrText>, String> = serde_json::from_slice(&out).unwrap();
    assert!(r.is_ok());
}

/// 模式不认识、长边上限不是数字都报错，不识别（M22 规则 16）
#[cfg(target_os = "macos")]
#[test]
fn ocr_child_rejects_bad_input() {
    let args = |m: &str, s: &str| [m.to_string(), s.to_string()];
    assert!(
        xpaste_platform::ocr_child(&args("bogus", "2000"), &mut &b"x"[..], &mut Vec::new())
            .is_err()
    );
    assert!(
        xpaste_platform::ocr_child(&args("text", "abc"), &mut &b"x"[..], &mut Vec::new()).is_err()
    );
}

#[test]
fn recognition_order_uses_only_supported_codes_once() {
    let list = |codes: &[&str]| codes.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let supported = list(&["zh-Hans", "zh-Hant", "en-US", "ko-KR", "en-US", "de-DE"]);
    let order = |p, prefs: &[&str]| xpaste_platform::recognition_order(p, &list(prefs), &supported);
    assert_eq!(
        order("auto", &["en-GB", "zh_TW", "en-US"]),
        ["en-US", "zh-Hant", "zh-Hans"]
    );
    assert_eq!(
        order("auto", &["zh-Hans-HK", "zh-HK", "zh-CN"]),
        ["zh-Hans", "zh-Hant", "en-US"]
    );
    assert_eq!(
        order("ko", &["en"]),
        ["ko-KR", "en-US", "zh-Hans", "zh-Hant"]
    );
    assert_eq!(
        order("ja", &["zh-Hant-TW"]),
        ["zh-Hant", "en-US", "zh-Hans"]
    );
    assert!(xpaste_platform::recognition_order("auto", &list(&["en"]), &[]).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn child_rejects_non_allowlisted_language() {
    let args = ["text", "2000", "--other"].map(String::from);
    assert!(xpaste_platform::ocr_child(&args, &mut &b"x"[..], &mut Vec::new()).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn english_first_keeps_mixed_chinese_text_and_lines() {
    let languages = xpaste_platform::OcrLanguages::new("en");
    let png = fixture("ocr-zh.png");
    let text = languages.text(&png, 2000).unwrap().unwrap().text;
    assert!(text.contains("预算") && text.contains("Budget"), "{text}");
    let rows = languages.lines(&png, 2000).unwrap().unwrap();
    assert!(rows.iter().any(|line| line.text.contains("预算")));
    assert!(rows.iter().any(|line| line.text.contains("Budget")));
}
