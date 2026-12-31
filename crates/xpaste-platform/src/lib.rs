//! xPaste 平台层：macOS / Windows 系统接口。不依赖 Tauri。

pub mod decode;
pub mod error;
pub mod record;
#[cfg(all(target_os = "macos", feature = "storekit"))]
pub mod storekit;
pub mod stream;
pub mod winfmt;
pub use error::PlatformError;
pub use stream::{AreaOptions, AreaStream, StreamFrame, start_area_stream};

use std::path::Path;

/// 模拟粘贴前的检查结果：不是 `None` 时只复制，提示用户手动粘贴。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteBlock {
    None,
    /// macOS 未授予辅助功能权限
    NeedAccessibility,
    /// Windows 目标窗口权限高于本进程（UIPI 会丢弃模拟按键）
    Elevated,
}

/// 冻结的一块显示器。坐标为原生单位：macOS 全局点（主屏左上为原点），Windows 虚拟桌面物理像素。
/// `rgba` 非预乘、行紧密排列（`px.0 * px.1 * 4` 字节）。
pub struct Frame {
    /// macOS 为 `CGDirectDisplayID`（录屏按它找显示器），Windows 为显示器序号（主屏为 0）
    pub id: u32,
    pub origin: (f64, f64),
    pub size: (f64, f64),
    pub scale: f64,
    pub px: (u32, u32),
    pub rgba: Vec<u8>,
}

/// 窗口外框，单位同 `Frame`。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WinRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// 程序坞 / 任务栏停在屏幕哪一边。Windows 任务栏在顶部时不算（`dock()` 返回 None）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockEdge {
    Left,
    Right,
    Bottom,
}

/// 程序坞 / 任务栏露出来的矩形，坐标与 `pointer_position()` 同一空间。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockFrame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub edge: DockEdge,
    pub autohide: bool,
}

/// 本进程窗口里只有贴图（标题以此开头）参与窗口吸附；遮罩（`xpaste-shot…`）与面板都不算。
const PIN_TITLE_PREFIX: &str = "xpaste-pin";

/// 视频编码的显示名：macOS 传 FourCC（`avc1`），Windows 传子类型名（`H264`）。不区分大小写、去首尾空白；
/// 不认识的大写原样返回。
pub fn codec_label(fourcc: &str) -> String {
    let code = fourcc.trim().to_ascii_lowercase();
    let label = match code.as_str() {
        "avc1" | "avc3" | "h264" | "x264" => "H.264",
        "hvc1" | "hev1" | "hevc" | "h265" => "HEVC",
        "apcn" | "apch" | "apcs" | "apco" | "ap4h" | "ap4x" => "ProRes",
        "vp08" | "vp80" => "VP8",
        "vp09" | "vp90" => "VP9",
        "av01" => "AV1",
        "mp4v" => "MPEG-4",
        "jpeg" | "mjpg" | "mjpa" => "Motion JPEG",
        "wmv3" => "WMV",
        _ => return code.to_ascii_uppercase(),
    };
    label.into()
}

/// 图片文字识别结果：按阅读顺序以 `'\n'` 连接的行，`confidence` 为各行置信度均值（0–1）。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OcrText {
    pub text: String,
    pub confidence: f32,
}

#[derive(Debug)]
pub enum OcrError {
    /// 文件不存在或解码失败
    Decode,
    /// 预留：超时由调用方线程计时
    Timeout,
    /// 引擎异常；消息不含路径
    Engine(String),
}

/// UI 偏好与系统语言标签归一。明确脚本优先于地区。
fn ocr_key(tag: &str) -> Option<&'static str> {
    let normalized = tag.to_ascii_lowercase();
    let mut parts = normalized.split(['-', '_']);
    match parts.next()? {
        "en" => Some("en"),
        "ja" => Some("ja"),
        "ko" => Some("ko"),
        "zh" => Some(match parts.next() {
            Some("hant" | "tw" | "mo" | "hk") => "zh-Hant",
            _ => "zh-Hans",
        }),
        _ => None,
    }
}

/// 返回引擎报告的原始标签。只补中英混排需要的语言，空列表沿用引擎默认值。
pub fn recognition_order(
    preference: &str,
    preferred: &[String],
    supported: &[String],
) -> Vec<String> {
    let mut order = Vec::new();
    for key in std::iter::once(preference)
        .chain(preferred.iter().map(String::as_str))
        .chain(["en", "zh-Hans", "zh-Hant"])
        .filter_map(ocr_key)
    {
        if let Some(code) = supported.iter().find(|s| ocr_key(s) == Some(key))
            && !order.contains(code)
        {
            order.push(code.clone());
        }
    }
    order
}

/// macOS 按请求版本查询。Windows 仍使用 WinRT 原有的语言包策略。
pub fn ocr_languages() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        let supported = macos::supported_ocr();
        ["en", "zh-Hans", "zh-Hant", "ja", "ko"]
            .into_iter()
            .filter(|&key| supported.iter().any(|code| ocr_key(code) == Some(key)))
            .map(String::from)
            .collect()
    }
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

/// 一次任务内的所有图片、行框、重试与子进程共用同一份语言顺序。
pub struct OcrLanguages {
    #[cfg(target_os = "macos")]
    codes: Vec<String>,
}

impl OcrLanguages {
    pub fn new(preference: &str) -> Self {
        #[cfg(target_os = "macos")]
        return Self {
            codes: recognition_order(
                preference,
                &macos::preferred_languages(),
                &macos::supported_ocr(),
            ),
        };
        #[cfg(not(target_os = "macos"))]
        {
            let _ = preference;
            Self {}
        }
    }

    pub fn text(&self, png: &[u8], side: u32) -> Result<Option<OcrText>, OcrError> {
        #[cfg(target_os = "macos")]
        return macos::ocr_text_with(png, side, &self.codes);
        #[cfg(not(target_os = "macos"))]
        ocr_png_bytes(png, side)
    }

    pub fn lines(&self, png: &[u8], side: u32) -> Result<Option<Vec<OcrLine>>, OcrError> {
        #[cfg(target_os = "macos")]
        return macos::ocr_lines_with(png, side, &self.codes);
        #[cfg(not(target_os = "macos"))]
        ocr_lines(png, side)
    }
}

/// 识别图片文件里的文字：读文件后交给 `ocr_png_bytes`（两端各自实现）。阻塞，只在工作线程调用。
pub fn ocr_png(path: &Path, max_side_px: u32) -> Result<Option<OcrText>, OcrError> {
    let bytes = std::fs::read(path).map_err(|_| OcrError::Decode)?;
    ocr_png_bytes(&bytes, max_side_px)
}

/// 解码图片字节（按内容识别格式，按 EXIF 方向摆正：识别结果与二维码框对得上预览）并把长边缩到 `max_side` 以内（不放大），RGBA8。
fn load_rgba(bytes: &[u8], max_side: u32) -> Result<image::RgbaImage, OcrError> {
    let img = xpaste_core::orient::load_oriented(bytes).map_err(|_| OcrError::Decode)?;
    Ok(shrink(img, max_side, max_side))
}

/// 等比缩到 `max_w`×`max_h` 以内（不放大），RGBA8。
fn shrink(img: image::DynamicImage, max_w: u32, max_h: u32) -> image::RgbaImage {
    if img.width() > max_w || img.height() > max_h {
        img.resize(max_w, max_h, image::imageops::FilterType::Triangle)
            .to_rgba8()
    } else {
        img.to_rgba8()
    }
}

/// 识别选区或图片 PNG 里的二维码：长边缩到 `max_side` 以内整张找（截图找码用）。阻塞，只在工作线程调用；返回的码未排序（M22）。
pub fn detect_qr(png: &[u8], max_side_px: u32) -> Result<Vec<xpaste_core::QrCode>, OcrError> {
    Ok(qr_batch(vec![load_rgba(png, max_side_px)?])?
        .pop()
        .unwrap_or_default())
}

/// 一批图（一张图的各块）找码，结果与输入一一对应。macOS 逐张走 Vision；Windows 整批交给一个子进程
/// 用 rqrr 解（`windows::decode_qr_in_child`），解码崩溃只算这张图失败，不带走应用（M22 规则 13）。
#[cfg(not(windows))]
fn qr_batch(imgs: Vec<image::RgbaImage>) -> Result<Vec<Vec<xpaste_core::QrCode>>, OcrError> {
    imgs.iter().map(detect_qr_rgba).collect()
}

#[cfg(windows)]
fn qr_batch(imgs: Vec<image::RgbaImage>) -> Result<Vec<Vec<xpaste_core::QrCode>>, OcrError> {
    windows::decode_qr_in_child(imgs.iter().map(image::imageops::grayscale).collect())
}

/// 长图：长边超过短边 2 倍
fn qr_long(w: u32, h: u32) -> bool {
    w.max(h) > w.min(h).saturating_mul(2)
}

/// 一张长图最多分几块找码
const QR_MAX_TILES: u32 = 12;

/// 长图分块找码的块（`[x, y, 宽, 高]`，像素），不是长图时为整张一块。块沿长边排、宽（或高）同短边，
/// 长约为短边的 1.5 倍、相邻重叠至少 1/4（码落在接缝上也有一块整个包住它）；块数超过 `QR_MAX_TILES` 时加长每块。
pub fn qr_tiles(w: u32, h: u32) -> Vec<[u32; 4]> {
    if w == 0 || h == 0 || !qr_long(w, h) {
        return vec![[0, 0, w, h]];
    }
    let (short, long) = (w.min(h), w.max(h));
    // 块长 ≥ 长边 / 9 时，步长取块长 3/4 最多 12 块
    let tile = (short + short / 2).max(long.div_ceil(9)).min(long);
    let step = (tile * 3 / 4).max(1);
    let n = ((long - tile).div_ceil(step) + 1).min(QR_MAX_TILES);
    (0..n)
        .map(|i| {
            let p = if n == 1 {
                0
            } else {
                (u64::from(long - tile) * u64::from(i) / u64::from(n - 1)) as u32
            };
            if w > h {
                [p, 0, tile, h]
            } else {
                [0, p, w, tile]
            }
        })
        .collect()
}

/// 块内相对块宽高的码位置换成相对整张图（`whole` 为整张宽高）。
fn tile_to_whole(c: xpaste_core::QrCode, t: [u32; 4], whole: (u32, u32)) -> xpaste_core::QrCode {
    let (tx, ty, tw, th) = (t[0] as f32, t[1] as f32, t[2] as f32, t[3] as f32);
    let (w, h) = (whole.0 as f32, whole.1 as f32);
    xpaste_core::QrCode {
        x: (tx + c.x * tw) / w,
        y: (ty + c.y * th) / h,
        w: c.w * tw / w,
        h: c.h * th / h,
        text: c.text,
    }
}

/// 图片记录找二维码（文字识别线程用，M22 规则 13）。普通图片长边缩到 `max_side` 以内整张找；
/// 长图（长边超过短边 2 倍，如长截图）改为短边缩到 `max_side` 以内、按 `qr_tiles` 分块逐块找，
/// 免得整张按长边缩小后码的小格只剩一两个像素；坐标换回整张图的 0–1 比例，内容相同的只留第一个。
/// 阻塞，只在工作线程调用；返回的码未排序。
pub fn detect_qr_tiled(bytes: &[u8], max_side: u32) -> Result<Vec<xpaste_core::QrCode>, OcrError> {
    let img = xpaste_core::orient::load_oriented(bytes).map_err(|_| OcrError::Decode)?;
    let img = if qr_long(img.width(), img.height()) {
        let k = f64::from(max_side) / f64::from(img.width().min(img.height()));
        let fit = |v: u32| ((f64::from(v) * k).round() as u32).max(1);
        if k < 1.0 {
            let (w, h) = (fit(img.width()), fit(img.height()));
            shrink(img, w, h)
        } else {
            img.to_rgba8()
        }
    } else {
        shrink(img, max_side, max_side)
    };
    let whole = img.dimensions();
    let tiles = qr_tiles(whole.0, whole.1);
    let found = if tiles.len() == 1 {
        qr_batch(vec![img])?.concat()
    } else {
        let parts = tiles
            .iter()
            .map(|t| image::imageops::crop_imm(&img, t[0], t[1], t[2], t[3]).to_image())
            .collect();
        qr_batch(parts)?
            .into_iter()
            .zip(&tiles)
            .flat_map(|(codes, &t)| codes.into_iter().map(move |c| tile_to_whole(c, t, whole)))
            .collect()
    };
    let mut out: Vec<xpaste_core::QrCode> = Vec::new();
    for c in found {
        if !out.iter().any(|o| o.text == c.text) {
            out.push(c);
        }
    }
    Ok(out)
}

/// 纯 Rust 二维码解码（rqrr）：Windows 在找码子进程里用它（`qr_child_main`），macOS 也编译以便单测。
/// 坐标为 `grid.bounds` 四个角点的外接矩形，换算成相对图片宽高的 0–1 比例（M22）。
pub fn decode_qr_rqrr(img: &image::RgbaImage) -> Vec<xpaste_core::QrCode> {
    rqrr_codes(&image::imageops::grayscale(img))
}

fn rqrr_codes(gray: &image::GrayImage) -> Vec<xpaste_core::QrCode> {
    let (w, h) = (gray.width() as f32, gray.height() as f32);
    rqrr::PreparedImage::prepare(gray.clone())
        .detect_grids()
        .into_iter()
        .filter_map(|g| {
            let (_, text) = g.decode().ok()?;
            let xs = g.bounds.map(|p| p.x as f32);
            let ys = g.bounds.map(|p| p.y as f32);
            let (x0, x1) = (
                xs.into_iter().fold(f32::MAX, f32::min),
                xs.into_iter().fold(f32::MIN, f32::max),
            );
            let (y0, y1) = (
                ys.into_iter().fold(f32::MAX, f32::min),
                ys.into_iter().fold(f32::MIN, f32::max),
            );
            Some(xpaste_core::QrCode {
                text,
                x: (x0 / w).clamp(0.0, 1.0),
                y: (y0 / h).clamp(0.0, 1.0),
                w: ((x1 - x0) / w).clamp(0.0, 1.0),
                h: ((y1 - y0) / h).clamp(0.0, 1.0),
            })
        })
        .collect()
}

/// 找码子进程的命令行参数：应用的 `main` 见到它就只跑 `qr_child_main`，不起界面、日志、数据库（M22 规则 13）。
/// 发布版 `panic = "abort"`，rqrr 在进程内崩溃接不住，所以 Windows 把它放进子进程跑。
pub const QR_CHILD_ARG: &str = "--xpaste-qr-decode";

/// 找码子进程的输入：`u32` 图片张数，每张 `u32` 宽、`u32` 高（小端）后接宽×高字节灰度像素，行紧密排列。
/// 输出：每张图的码（`Vec<Vec<QrCode>>`）的 JSON，顺序与输入一致。
pub fn write_qr_frames(
    w: &mut impl std::io::Write,
    imgs: &[image::GrayImage],
) -> std::io::Result<()> {
    w.write_all(&(imgs.len() as u32).to_le_bytes())?;
    for img in imgs {
        w.write_all(&img.width().to_le_bytes())?;
        w.write_all(&img.height().to_le_bytes())?;
        w.write_all(img.as_raw())?;
    }
    w.flush()
}

fn read_u32(r: &mut impl std::io::Read) -> std::io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

/// 一批最多几张图（长图最多 `QR_MAX_TILES` 块，留余量）
const QR_CHILD_MAX_FRAMES: u32 = 64;
/// 一张图最多多少像素
const QR_CHILD_MAX_PIXELS: u64 = 50_000_000;

/// 读 `write_qr_frames` 写的图；张数超过 `QR_CHILD_MAX_FRAMES`、单张超过 `QR_CHILD_MAX_PIXELS`、
/// 像素不够或尺寸不对时报错。按实际读到的字节分配内存，不信头里的大小。
pub fn read_qr_frames(r: &mut impl std::io::Read) -> std::io::Result<Vec<image::GrayImage>> {
    use std::io::{Error, ErrorKind, Read};
    let n = read_u32(r)?;
    if n > QR_CHILD_MAX_FRAMES {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut out = Vec::new();
    for _ in 0..n {
        let (w, h) = (read_u32(r)?, read_u32(r)?);
        let len = u64::from(w) * u64::from(h);
        if len > QR_CHILD_MAX_PIXELS {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut px = Vec::new();
        r.by_ref().take(len).read_to_end(&mut px)?;
        if px.len() as u64 != len {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        out.push(
            image::GrayImage::from_raw(w, h, px)
                .ok_or_else(|| Error::from(ErrorKind::InvalidData))?,
        );
    }
    Ok(out)
}

/// 找码子进程本体：读 `input` 里的图，逐张 rqrr 解码，码的 JSON 写到 `output`。
pub fn qr_child(
    input: &mut impl std::io::Read,
    output: &mut impl std::io::Write,
) -> std::io::Result<()> {
    let codes: Vec<Vec<xpaste_core::QrCode>> =
        read_qr_frames(input)?.iter().map(rqrr_codes).collect();
    serde_json::to_writer(&mut *output, &codes)?;
    output.flush()
}

/// 找码子进程入口（`QR_CHILD_ARG`）：标准输入读图、标准输出写结果，返回进程退出码。
/// rqrr 崩溃时这个子进程退出，父进程只当这张图没找到码。
pub fn qr_child_main() -> i32 {
    match qr_child(&mut std::io::stdin().lock(), &mut std::io::stdout().lock()) {
        Ok(()) => 0,
        Err(_) => 2,
    }
}

/// 找码子进程启动的余量（含杀毒软件扫描本程序），另加每张图（块）`QR_CHILD_WAIT`
const QR_CHILD_START: std::time::Duration = std::time::Duration::from_secs(3);
/// 找码子进程每张图（块）最多等多久
const QR_CHILD_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
/// 子进程输出最多收多少字节；正常一批的 JSON 远小于此，超了算输出不对（M22 规则 13）
pub const QR_CHILD_MAX_OUTPUT: u64 = 4 << 20;

/// 一批 `n` 张图（块）的找码子进程总限时（含启动）：`QR_CHILD_START` 加每张 `QR_CHILD_WAIT`（M22 规则 13）。
pub fn qr_child_timeout(n: usize) -> std::time::Duration {
    QR_CHILD_WAIT
        .saturating_mul(u32::try_from(n).unwrap_or(u32::MAX))
        .saturating_add(QR_CHILD_START)
}

/// 跑一次子进程（M22 规则 13、16）：`input` 写进它的标准输入，标准输出最多收 `max_output` 字节。
/// 读写各放一个线程，本线程按 `timeout` 等它退出，到点结束并回收（不留僵尸进程）。
/// 成功退出且输出没超上限时为 `Some(输出)`；启动失败、超时、退出码非 0、被信号结束或崩溃、输出超限
/// 都记一行 `{label}{原因}` 并返回 `None`。子进程提前关掉输入（写端 broken pipe）只是写失败，不 panic。
/// 日志只记退出状态与字节数。两端都编译，macOS 上用 /bin/sh 单测各种失败。
pub fn run_child(
    mut cmd: std::process::Command,
    input: Vec<u8>,
    timeout: std::time::Duration,
    max_output: u64,
    label: &str,
) -> Option<Vec<u8>> {
    use std::io::{Read, Write};
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let fail = |what: String| log::warn!("{label}{what}");
    let mut child = match cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            fail(format!("启动失败：{:?}", e.kind()));
            return None;
        }
    };
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        fail("没有管道".into());
        return None;
    };
    // 子进程卡住时本线程照样能按时结束它
    let writer = std::thread::spawn(move || stdin.write_all(&input).and_then(|()| stdin.flush()));
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        stdout.by_ref().take(max_output + 1).read_to_end(&mut out)?;
        // 超出上限的部分读掉丢弃：不读的话子进程写满管道会卡到超时
        std::io::copy(&mut stdout, &mut std::io::sink())?;
        Ok::<_, std::io::Error>(out)
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    // 超时不等读写线程：管道关掉后它们自己结束（子进程留下的孙进程占着管道时 join 会一直等）
    let Some(status) = status else {
        fail(format!("超时（{} s，含启动），已结束", timeout.as_secs()));
        return None;
    };
    let _ = writer.join();
    match reader.join().ok().and_then(Result::ok) {
        Some(out) if status.success() && out.len() as u64 <= max_output => Some(out),
        Some(out) if status.success() => {
            fail(format!("输出超过 {} 字节", out.len() - 1));
            None
        }
        _ => {
            fail(format!("退出：{status}"));
            None
        }
    }
}

/// 跑一次找码子进程（M22 规则 13）：标准输入按 `write_qr_frames` 写入整批图，标准输出读回 JSON（经 `run_child`）。
/// 退出码非 0、被信号结束或崩溃、超时、输出超过 `QR_CHILD_MAX_OUTPUT`、不是 JSON 或张数对不上都只算这批图识别失败。
/// Windows 用它跑本程序（`windows::decode_qr_in_child`）。
pub fn run_qr_child(
    cmd: std::process::Command,
    imgs: Vec<image::GrayImage>,
    timeout: std::time::Duration,
) -> Result<Vec<Vec<xpaste_core::QrCode>>, OcrError> {
    let err = || OcrError::Engine("qr child".into());
    let n = imgs.len();
    let mut input = Vec::new();
    write_qr_frames(&mut input, &imgs).map_err(|_| err())?;
    let out =
        run_child(cmd, input, timeout, QR_CHILD_MAX_OUTPUT, "二维码子进程").ok_or_else(err)?;
    match serde_json::from_slice::<Vec<Vec<xpaste_core::QrCode>>>(&out) {
        Ok(codes) if codes.len() == n => Ok(codes),
        _ => {
            log::warn!("二维码子进程输出不对：{} 字节", out.len());
            Err(err())
        }
    }
}

/// 带位置的一行识别结果。含用户文字，所以不派生 `Debug`。
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OcrLine {
    pub text: String,
    /// 左上、右上、右下、左下（沿文字方向），单位是原图像素
    pub quad: [[f32; 2]; 4],
    pub confidence: f32,
    /// 每个字位簇沿行方向的起止（0–1）；取不到时为空
    pub chars: Vec<[f32; 2]>,
}

/// 系统识别给空格的框是空的（macOS 是 [0, 0]）：补成前后两个字之间的空隙，不然按框算的范围会跑到行头
pub fn fill_blank_chars(chars: &mut [[f32; 2]]) {
    for i in 0..chars.len() {
        if chars[i][1] > chars[i][0] {
            continue;
        }
        let prev = if i == 0 { 0.0 } else { chars[i - 1][1] };
        let next = chars[i + 1..]
            .iter()
            .find(|c| c[1] > c[0])
            .map_or(prev, |c| c[0].max(prev));
        chars[i] = [prev, next];
    }
}

/// `ocr_lines` 识别前的放大倍数：短边不到 1000 时为 `min(3, 1000/短边)`，否则 1。
pub fn ocr_scale(w: u32, h: u32) -> f32 {
    let short = w.min(h).max(1) as f32;
    if short < 1000.0 {
        (1000.0 / short).min(3.0)
    } else {
        1.0
    }
}

/// 解码并按 `ocr_scale` 放大（长边仍不超过 `max_side`），连同原图尺寸一起返回。
fn load_scaled(bytes: &[u8], max_side: u32) -> Result<(image::RgbaImage, (u32, u32)), OcrError> {
    let img = image::load_from_memory(bytes).map_err(|_| OcrError::Decode)?;
    let orig = (img.width(), img.height());
    let k = ocr_scale(orig.0, orig.1).min(max_side as f32 / orig.0.max(orig.1) as f32);
    let size = |v: u32| ((v as f32 * k).round() as u32).max(1);
    let img = if k == 1.0 {
        img
    } else {
        img.resize_exact(
            size(orig.0),
            size(orig.1),
            image::imageops::FilterType::CatmullRom,
        )
    };
    Ok((img.to_rgba8(), orig))
}

/// 行文本与置信度拼成结果；没有行时置信度为 0。
fn ocr_text(lines: Vec<(String, f32)>) -> OcrText {
    let confidence = if lines.is_empty() {
        0.0
    } else {
        lines.iter().map(|l| l.1).sum::<f32>() / lines.len() as f32
    };
    let text = lines
        .into_iter()
        .map(|l| l.0)
        .collect::<Vec<_>>()
        .join("\n");
    OcrText { text, confidence }
}

/// 系统翻译语言包状态（M26 规则 7）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackStatus {
    /// 已下载
    Installed,
    /// 支持，需要用户在系统设置里下载
    Download,
    /// 不支持（含系统低于 macOS 26、Windows）
    Unsupported,
}

/// 系统翻译失败原因（M26 规则 7、13）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SysTranslateError {
    /// 系统低于 macOS 26
    OsTooOld,
    /// 缺语言包；`source` 为识别出的源语言代码，用来拼提示文案
    NotInstalled { source: String },
    /// 语言不支持或识别不出源语言
    Unsupported,
    /// 30 秒内没有结果
    Timeout,
    /// 其他失败；不带消息，日志另记错误码
    Failed,
}

/// 每 `step_ms` 查一次 `done`，为真立即返回 true；累计等满 `max_ms` 后最后查一次仍为假返回 false。
pub(crate) fn wait_until(mut done: impl FnMut() -> bool, step_ms: u64, max_ms: u64) -> bool {
    let mut waited = 0;
    loop {
        if done() {
            return true;
        }
        if waited >= max_ms {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(step_ms));
        waited += step_ms;
    }
}

/// 模拟一次“复制”（macOS ⌘C，Windows Ctrl+Insert），返回剪切板有没有变（M26 规则 18）。
/// 先等修饰键松开（最多 500 ms，否则按快捷键的 ⌥⇧ 会叠进去），再发按键，最多等 400 ms 看剪切板序号。
/// macOS 没有辅助功能权限时返回 `NoAccessibility`，调用方改为翻译剪切板。
/// 阻塞最多约 900 ms，只在后台线程调用，不要在主线程上调。
pub fn copy_selection() -> Result<bool, PlatformError> {
    // Windows：前台是管理员窗口时模拟复制会被悄悄丢掉，卡片翻的是剪切板里的旧内容，要告诉用户
    match can_paste(foreground_window()) {
        PasteBlock::NeedAccessibility => return Err(PlatformError::NoAccessibility),
        PasteBlock::Elevated => return Err(PlatformError::Elevated),
        PasteBlock::None => {}
    }
    // 等不到松开就不发：Windows 会变成 Ctrl+Alt+Shift+Insert（Shift+Insert 在有的应用里是粘贴），
    // 注入的 Ctrl 松开还会把用户按着的 Ctrl 在逻辑上松掉。返回“没变”，调用方翻译剪切板
    if !wait_until(|| !modifiers_down(), 10, 500) {
        return Ok(false);
    }
    let before = change_count();
    send_copy()?;
    Ok(wait_until(|| change_count() != before, 20, 400))
}

/// 按键那一刻按着的修饰键。`cmd` 在 macOS 是 ⌘，在 Windows 是 Win 键。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub cmd: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// 自动展开监听到的一次输入（M25 规则 14）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyInput {
    /// 打出的字（可能不止一个）
    Chars(String),
    /// 退格，删掉记着的最后一个字
    Backspace,
    /// 光标可能挪了（方向键、回车、快捷键、鼠标点击等），记着的字作废
    Reset,
    /// 与打字无关（修饰键本身、我们自己发的按键等）
    Ignore,
}

/// 键帽只显示一个可见字符。大写扩展成多个字母时（如 ß）保留原字。
fn keycap(cap: &str) -> Option<String> {
    let ch = cap.chars().next()?;
    if cap.chars().count() != 1
        || ch.is_control()
        || ch.is_whitespace()
        || ('\u{f700}'..='\u{f8ff}').contains(&ch)
    {
        return None;
    }
    let upper = cap.to_uppercase();
    Some(if upper.chars().count() == 1 {
        upper
    } else {
        cap.to_string()
    })
}

/// 去掉控制字符和 AppKit 功能键私用区（U+F700–U+F8FF，方向键、F1 之类），剩下的才算打出的字。
fn typed_chars(s: impl Iterator<Item = char>) -> KeyInput {
    let t: String = s
        .filter(|c| !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(c))
        .collect();
    if t.is_empty() {
        KeyInput::Ignore
    } else {
        KeyInput::Chars(t)
    }
}

/// macOS 按键（`keyCode`、是否按着 ⌘ 或 ⌃、是否按着 ⌥、`characters`）映射成 `KeyInput`（M25 规则 14）。
/// 带修饰键的退格（⌥⌫ 删词、⌘⌫ 删行）删的不止一个字，记着的字作废；⌥ 打出的字照常算。
pub fn mac_key_input(key_code: u16, cmd_or_ctrl: bool, alt: bool, chars: &str) -> KeyInput {
    match key_code {
        51 if cmd_or_ctrl || alt => KeyInput::Reset,
        51 => KeyInput::Backspace,
        // 方向键、Home、End、PageUp、PageDown、Esc、Tab、Return、Enter、向前删除
        123..=126 | 115 | 119 | 116 | 121 | 53 | 48 | 36 | 76 | 117 => KeyInput::Reset,
        _ if cmd_or_ctrl => KeyInput::Reset,
        54..=63 => KeyInput::Ignore,              // 修饰键
        _ if chars.is_empty() => KeyInput::Reset, // 死键不能跨过重音继续拼关键词
        _ => typed_chars(chars.chars()),
    }
}

/// Windows 低级键盘钩子的按键（虚拟键码、是否注入、是否按着 Ctrl 或 Win、是否按着 Alt、
/// `ToUnicodeEx` 取到的字）映射成 `KeyInput`（M25 规则 14）。注入的按键是我们自己（或别的程序）发的，
/// 不算用户打字。带修饰键的退格（Ctrl+⌫ 删词、Alt+⌫ 撤销）记着的字作废。
pub fn windows_key_input(
    vk: u16,
    injected: bool,
    ctrl_or_win: bool,
    alt: bool,
    ch: Option<char>,
) -> KeyInput {
    match vk {
        _ if injected => KeyInput::Ignore,
        0x08 if ctrl_or_win || alt => KeyInput::Reset,
        0x08 => KeyInput::Backspace,
        // 方向键、Home、End、PageUp、PageDown、Esc、Tab、Return；Insert（Shift+Insert 粘贴）、
        // Delete（删光标后的字，Shift+Delete 剪切）
        0x25..=0x28 | 0x24 | 0x23 | 0x21 | 0x22 | 0x1B | 0x09 | 0x0D | 0x2D | 0x2E => {
            KeyInput::Reset
        }
        // 修饰键本身：Shift / Ctrl / Alt、左右各一的、左右 Win
        0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C => KeyInput::Ignore,
        _ if ctrl_or_win => KeyInput::Reset,
        _ if ch.is_none() => KeyInput::Reset,
        _ => typed_chars(ch.into_iter()),
    }
}

/// macOS 当前输入源算不算输入法的组字模式（M25 规则 14）：类型是 `kTISTypeKeyboardInputMode`，
/// 且模式 ID 不以 `.Roman` 或 `.ABC` 结尾。系统拼音的 ID 是 `com.apple.inputmethod.SCIM.ITABC`，
/// 所以不能按“含 ABC”排除；ABC 键盘本身是键盘布局（`com.apple.keylayout.ABC`），类型就不对。
#[cfg(any(target_os = "macos", test))]
pub(crate) fn ime_mode_composing(is_input_mode: bool, mode_id: &str) -> bool {
    is_input_mode && !mode_id.ends_with(".Roman") && !mode_id.ends_with(".ABC")
}

/// Windows 焦点窗口是不是密码框（M25 规则 14）：样式带 `ES_PASSWORD`（0x20），且窗口类是编辑框——
/// `Edit`、`RichEdit20W` / `RICHEDIT50W` 等、WinForms 的 `WindowsForms10.EDIT.…`（不分大小写）。
/// 0x20 在别的窗口类上是别的意思，所以必须同时看类名。UI Automation 认不出时的兜底。
#[cfg(any(windows, test))]
pub(crate) fn is_password_edit(style: u32, class: &str) -> bool {
    const ES_PASSWORD: u32 = 0x20;
    let c = class.to_ascii_lowercase();
    style & ES_PASSWORD != 0
        && (c == "edit" || c.starts_with("richedit") || c.starts_with("windowsforms10.edit."))
}

/// 只认普通的粘贴组合：macOS 是 ⌘ 单独加 V，Windows 是 Ctrl 单独加 V；键盘连发不算。
pub fn is_paste_chord(m: Mods, key_is_v: bool, repeat: bool, mac: bool) -> bool {
    let primary = if mac {
        m.cmd && !m.ctrl
    } else {
        m.ctrl && !m.cmd
    };
    key_is_v && !repeat && primary && !m.shift && !m.alt
}

/// 按下与松开的配对：按下 V 那一刻是粘贴组合就记下当时的剪切板序号（目标应用按下时就读剪切板），
/// 松开 V 时算贴出一次、交出这个序号。中间按了别的键就作废（比如漏掉了松开），连发的按下不改状态。
/// 只记序号，不记是哪个键。
#[derive(Clone, Copy, Default)]
pub(crate) struct PasteArm {
    armed: Option<u64>,
}

impl PasteArm {
    /// `seq` 只在按下的是粘贴组合时才调，取此刻的剪切板序号。
    pub(crate) fn key_down(
        &mut self,
        m: Mods,
        key_is_v: bool,
        repeat: bool,
        mac: bool,
        seq: impl FnOnce() -> u64,
    ) {
        if !repeat {
            self.armed = is_paste_chord(m, key_is_v, repeat, mac).then(seq);
        }
    }

    /// 这次松开算贴出一次时，返回按下那一刻的剪切板序号。
    pub(crate) fn key_up(&mut self, key_is_v: bool) -> Option<u64> {
        if key_is_v { self.armed.take() } else { None }
    }
}

/// 连按两下修饰键：第一下最多按住这么久（毫秒）。建议值，真机调（M25 规则 13）
pub const DOUBLE_TAP_HOLD_MS: u64 = 300;
/// 连按两下修饰键：第一下松开到第二下按下最多隔这么久（毫秒）。建议值，真机调；前端录制框用同一个值
pub const DOUBLE_TAP_GAP_MS: u64 = 350;

impl From<xpaste_core::TapMod> for Mods {
    fn from(k: xpaste_core::TapMod) -> Self {
        use xpaste_core::TapMod::*;
        Mods {
            cmd: k == Command,
            ctrl: k == Control,
            shift: k == Shift,
            alt: k == Alt,
        }
    }
}

#[derive(Clone, Copy)]
enum TapPhase {
    Idle,
    /// 第一下按下的时刻
    Down(u64),
    /// 第一下松开的时刻
    Up(u64),
}

/// 连按两下修饰键的判定（M25 规则 13），两端共用：只按着这一个修饰键 → 300 ms 内松开 → 350 ms 内再按下，
/// 在第二次按下时触发。中间按了别的键（含别的修饰键）、按得太久、间隔太长都作废，从头算。不记是哪些键。
pub(crate) struct DoubleTap {
    want: Mods,
    held: Mods,
    phase: TapPhase,
}

impl DoubleTap {
    pub(crate) fn new(key: xpaste_core::TapMod) -> Self {
        DoubleTap {
            want: key.into(),
            held: Mods::default(),
            phase: TapPhase::Idle,
        }
    }

    /// 修饰键变了：`held` 是此刻按着的修饰键（左右两侧合并），`now` 是事件时刻（毫秒）。
    /// 没变时（Windows 按住时的自动重复）不改状态。返回 true 表示触发。
    pub(crate) fn mods(&mut self, held: Mods, now: u64) -> bool {
        let prev = std::mem::replace(&mut self.held, held);
        if prev == held {
            return false;
        }
        let none = Mods::default();
        let (pressed, released) = (
            prev == none && held == self.want,
            prev == self.want && held == none,
        );
        let (phase, fired) = match self.phase {
            TapPhase::Up(t) if pressed && now.saturating_sub(t) <= DOUBLE_TAP_GAP_MS => {
                (TapPhase::Idle, true)
            }
            _ if pressed => (TapPhase::Down(now), false),
            TapPhase::Down(t) if released && now.saturating_sub(t) <= DOUBLE_TAP_HOLD_MS => {
                (TapPhase::Up(now), false)
            }
            _ => (TapPhase::Idle, false),
        };
        self.phase = phase;
        fired
    }

    /// 按下了修饰键以外的键：作废。
    pub(crate) fn other(&mut self) {
        self.phase = TapPhase::Idle;
    }
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

/// None 只用于平台已确认的文档开头。空范围或损坏的 UTF-16 不能证明存在边界。
fn keyword_boundary(left: Option<&str>) -> bool {
    left.is_none_or(|s| {
        s.chars()
            .next_back()
            .is_some_and(|c| c != '�' && !c.is_alphanumeric())
    })
}

/// Ctrl + 数字选片段时，给用户两秒松开 Ctrl，超时仍不发键。
#[cfg(any(windows, test))]
fn paste_release_timeout_ms(ctrl_down: bool) -> u64 {
    if ctrl_down { 2_000 } else { 500 }
}

/// 手动粘贴必须仍在同一原生控件，密码样式也不能变化。UIA 明确报告失焦时不能退回 HWND。
#[cfg(any(windows, test))]
fn manual_focus_matches<T: Eq>(
    initial: (T, bool),
    current: Option<(T, bool)>,
    automation: Option<bool>,
) -> bool {
    current == Some(initial) && automation != Some(false)
}

#[cfg(any(windows, test))]
fn manual_paste_checked(
    verified: impl Fn() -> bool,
    wait_released: impl FnOnce() -> bool,
    still_current: impl FnOnce() -> bool,
    send: impl FnOnce() -> Result<(), PlatformError>,
) -> Result<(), PlatformError> {
    let ready = verified() && wait_released() && verified();
    if !still_current() {
        return Err(PlatformError::ClipboardChanged);
    }
    if !ready {
        return Err(PlatformError::Input("粘贴目标或按键状态无法核验".into()));
    }
    send()
}

fn keyword_matches(text: &str, keyword: &str, exact: bool) -> bool {
    text == keyword || (!exact && text.eq_ignore_ascii_case(keyword))
}

/// 只在仍然持有同一控件的同一选区时粘贴或还原。用户的新选区不能被回滚。
fn replace_checked(
    valid: impl Fn() -> bool,
    select: impl FnOnce() -> bool,
    owns_selection: impl Fn() -> bool,
    paste: impl FnOnce() -> Result<(), PlatformError>,
    restore: impl FnOnce(),
) -> Result<(), PlatformError> {
    let changed = || PlatformError::Input("关键词或输入环境已变化".into());
    if !valid() || !select() {
        return Err(changed());
    }
    let result = if owns_selection() && valid() {
        paste()
    } else {
        Err(changed())
    };
    if result.is_err() && owns_selection() {
        restore();
    }
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn expansion_checks_actual_boundary_after_buffer_reset() {
        use super::keyword_boundary;
        let mut buffer = xpaste_core::expand::TypeBuffer::new();
        buffer.push("1");
        buffer.reset(); // 按住 1 触发连发，输入控件里仍然保留 111
        buffer.push("sig");
        let (_, n) = buffer.find(&[(42, "sig".into())]).unwrap();
        let actual = "111sig";
        assert!(!keyword_boundary(Some(&actual[..actual.len() - n])));
        assert!(keyword_boundary(None));
        for left in [" ", ";", "😀", "\r\n"] {
            assert!(keyword_boundary(Some(left)));
        }
        for left in ["", "111", "x", "汉", "𐐀", "�"] {
            assert!(!keyword_boundary(Some(left)));
        }
    }

    #[test]
    fn manual_paste_allows_slow_ctrl_release_for_number_shortcuts() {
        assert_eq!(super::paste_release_timeout_ms(true), 2_000);
        assert_eq!(super::paste_release_timeout_ms(false), 500);
    }

    #[test]
    fn manual_paste_accepts_a_stable_password_field() {
        assert!(super::manual_focus_matches(
            (7, true),
            Some((7, true)),
            Some(true)
        ));
        assert!(!super::manual_focus_matches(
            (7, true),
            Some((7, false)),
            Some(true)
        ));
    }

    #[test]
    fn missing_automation_requires_stable_native_focus() {
        for password in [true, false] {
            let focus = (7, password);
            assert!(super::manual_focus_matches(focus, Some(focus), None));
            assert!(!super::manual_focus_matches(focus, None, None));
            assert!(!super::manual_focus_matches(
                focus,
                Some((8, password)),
                None
            ));
            assert!(!super::manual_focus_matches(
                focus,
                Some(focus),
                Some(false)
            ));
        }
    }

    #[test]
    fn manual_paste_requires_verified_focus_before_and_after_wait() {
        use std::cell::Cell;
        for (first, released, last, current) in [
            (false, true, true, true),
            (true, false, true, true),
            (true, true, false, true),
            (true, true, true, false),
            (true, true, false, false),
            (true, true, true, true),
        ] {
            let preflight = Cell::new(true);
            let sent = Cell::new(false);
            let result = super::manual_paste_checked(
                || {
                    if preflight.replace(false) {
                        first
                    } else {
                        last
                    }
                },
                || released,
                || current,
                || {
                    sent.set(true);
                    Ok(())
                },
            );
            assert_eq!(sent.get(), first && released && last && current);
            assert_eq!(result.is_ok(), sent.get());
            assert_eq!(
                matches!(result, Err(super::PlatformError::ClipboardChanged)),
                !current
            );
        }
    }

    #[test]
    fn expansion_checks_ownership_and_restores_only_our_selection() {
        use std::cell::Cell;
        for (preflight, owned, interrupted, paste_ok, expected) in [
            (false, true, false, true, ""),
            (true, false, false, true, "S"),
            (true, true, true, true, "SR"),
            (true, true, false, false, "SPR"),
            (true, true, false, true, "SP"),
        ] {
            let trace = Cell::new(String::new());
            let selected = Cell::new(false);
            let log = |c| {
                let mut t = trace.take();
                t.push(c);
                trace.set(t);
            };
            let result = super::replace_checked(
                || preflight && !(interrupted && selected.get()),
                || {
                    selected.set(true);
                    log('S');
                    true
                },
                || owned,
                || {
                    log('P');
                    if paste_ok {
                        Ok(())
                    } else {
                        Err(super::PlatformError::Input("failed".into()))
                    }
                },
                || log('R'),
            );
            assert_eq!(result.is_ok(), expected == "SP");
            assert_eq!(trace.take(), expected);
        }
    }

    #[test]
    fn expansion_rejects_extra_characters_and_non_ascii_case_folding() {
        assert!(super::keyword_matches(";SIG", ";sig", false));
        assert!(!super::keyword_matches(";SIG", ";sig", true));
        assert!(!super::keyword_matches("xe\u{301}", "e\u{301}", false));
        assert!(!super::keyword_matches("É", "é", false));
    }

    #[test]
    fn blank_chars_fill_the_gap() {
        // “ab cd”：空格的框是 [0, 0]，行头、行尾的也补
        let mut c = [[0.0, 0.2], [0.2, 0.4], [0.0, 0.0], [0.5, 0.7], [0.7, 1.0]];
        super::fill_blank_chars(&mut c);
        assert_eq!(c[2], [0.4, 0.5]);
        let mut c = [[0.0, 0.0], [0.1, 0.5], [0.0, 0.0]];
        super::fill_blank_chars(&mut c);
        assert_eq!(c, [[0.0, 0.1], [0.1, 0.5], [0.5, 0.5]]);
    }

    #[test]
    fn mac_key_mapping() {
        use super::{KeyInput, mac_key_input};
        assert_eq!(
            mac_key_input(51, false, false, "\u{7f}"),
            KeyInput::Backspace
        );
        assert_eq!(
            mac_key_input(123, false, false, "\u{f702}"),
            KeyInput::Reset
        );
        assert_eq!(mac_key_input(4, true, false, "h"), KeyInput::Reset); // ⌘H
        assert_eq!(
            mac_key_input(4, false, false, "h"),
            KeyInput::Chars("h".into())
        );
        assert_eq!(mac_key_input(36, false, false, "\r"), KeyInput::Reset);
        assert_eq!(mac_key_input(56, false, false, ""), KeyInput::Ignore);
        // 带修饰键的退格删一个词或一整行，记着的字跟屏幕对不上，作废
        assert_eq!(mac_key_input(51, true, false, "\u{7f}"), KeyInput::Reset); // ⌘⌫ / ⌃⌫
        assert_eq!(mac_key_input(51, false, true, "\u{7f}"), KeyInput::Reset); // ⌥⌫
        assert_eq!(
            mac_key_input(117, false, false, "\u{f728}"),
            KeyInput::Reset
        ); // 向前删除
        // ⌥ 打出的字照常算（⌥2 是 ™，有的布局 ⌥L 是 @）
        assert_eq!(
            mac_key_input(19, false, true, "™"),
            KeyInput::Chars("™".into())
        );
    }

    #[test]
    fn windows_key_mapping() {
        // 带修饰键的退格：Ctrl+⌫ 删一个词，Alt+⌫ 是撤销，记着的字作废
        assert_eq!(
            super::windows_key_input(0x08, false, true, false, None),
            super::KeyInput::Reset
        );
        assert_eq!(
            super::windows_key_input(0x08, false, false, true, None),
            super::KeyInput::Reset
        );
        use super::{KeyInput, windows_key_input};
        assert_eq!(
            windows_key_input(0x48, true, false, false, Some('h')),
            KeyInput::Ignore
        ); // 注入的按键（我们自己发的）
        assert_eq!(
            windows_key_input(0x08, false, false, false, None),
            KeyInput::Backspace
        );
        assert_eq!(
            windows_key_input(0x25, false, false, false, None),
            KeyInput::Reset
        );
        assert_eq!(
            windows_key_input(0x48, false, true, false, Some('h')),
            KeyInput::Reset
        ); // Ctrl+H
        assert_eq!(
            windows_key_input(0x10, false, false, false, None),
            KeyInput::Ignore
        );
        assert_eq!(
            windows_key_input(0x48, false, false, false, Some('h')),
            KeyInput::Chars("h".into())
        );
        // Shift+Insert 粘贴、Shift+Delete 剪切，单按 Delete 删光标后的字：记着的字都对不上屏幕了
        for alt in [false, true] {
            assert_eq!(
                windows_key_input(0x2D, false, false, alt, None),
                KeyInput::Reset
            );
            assert_eq!(
                windows_key_input(0x2E, false, false, alt, None),
                KeyInput::Reset
            );
        }
    }

    #[test]
    fn ime_mode_detection() {
        use super::ime_mode_composing as f;
        assert!(f(true, "com.apple.inputmethod.SCIM.ITABC")); // 系统拼音（本机实测的 ID）
        assert!(!f(true, "com.apple.inputmethod.Japanese.Roman"));
        assert!(!f(false, "com.apple.keylayout.ABC"));
    }

    #[test]
    fn password_edit_detection() {
        use super::is_password_edit as f;
        assert!(f(0x20, "Edit"));
        assert!(f(0x20, "edit"));
        assert!(!f(0, "Edit"));
        assert!(!f(0x20, "Button"));
        assert!(f(0x20, "RICHEDIT50W"));
        assert!(f(0x20 | 0x5000_0000, "RichEdit20W"));
        assert!(f(0x20, "WindowsForms10.EDIT.app.0.141b42a_r9_ad1"));
        assert!(!f(0x20, "Editor"));
    }

    #[test]
    fn os_is_a_supported_platform() {
        assert!(matches!(super::OS, "macos" | "windows"));
    }

    #[test]
    fn ocr_text_joins_lines_and_averages() {
        let r = super::ocr_text(vec![("a".into(), 0.5), ("b".into(), 1.0)]);
        assert_eq!((r.text.as_str(), r.confidence), ("a\nb", 0.75));
        let empty = super::ocr_text(vec![]);
        assert_eq!((empty.text.as_str(), empty.confidence), ("", 0.0));
    }

    #[test]
    fn wait_until_stops_at_max() {
        let mut calls = 0;
        assert!(!super::wait_until(
            || {
                calls += 1;
                false
            },
            5,
            15
        ));
        // 0、5、10、15 ms 各查一次
        assert_eq!(calls, 4);
    }

    #[test]
    fn wait_until_returns_early() {
        let mut calls = 0;
        assert!(super::wait_until(
            || {
                calls += 1;
                calls == 2
            },
            5,
            1000
        ));
        assert_eq!(calls, 2);
    }

    #[test]
    fn qr_tiles_single_tile_unless_long() {
        assert_eq!(super::qr_tiles(1000, 1500), vec![[0, 0, 1000, 1500]]);
        assert_eq!(super::qr_tiles(2000, 1000), vec![[0, 0, 2000, 1000]]);
        assert_eq!(super::qr_tiles(0, 50), vec![[0, 0, 0, 50]]);
    }

    /// 相邻块至少重叠 1/4，首块从 0 开始、末块到边
    fn assert_covers(t: &[[u32; 4]], long: u32, axis: usize) {
        let len = t[0][axis + 2];
        assert!(t.len() > 1 && t.len() <= 12, "{}", t.len());
        assert_eq!(t[0][axis], 0);
        assert_eq!(t.last().unwrap()[axis] + len, long);
        for p in t.windows(2) {
            assert!((p[1][axis] - p[0][axis]) * 4 <= len * 3, "{p:?}");
        }
    }

    #[test]
    fn qr_tiles_cover_long_images_with_overlap() {
        let tall = super::qr_tiles(1080, 7900);
        assert!(
            tall.iter()
                .all(|r| r[0] == 0 && r[2] == 1080 && r[3] == 1620)
        );
        assert_covers(&tall, 7900, 1);
        let wide = super::qr_tiles(7900, 1080);
        assert!(
            wide.iter()
                .all(|r| r[1] == 0 && r[3] == 1080 && r[2] == 1620)
        );
        assert_covers(&wide, 7900, 0);
        // 极窄的图块数到上限：块加长，仍重叠
        let thin = super::qr_tiles(100, 8000);
        assert!(thin[0][3] > 150);
        assert_covers(&thin, 8000, 1);
    }

    #[test]
    fn tile_code_maps_back_to_whole_image() {
        let c = xpaste_core::QrCode {
            text: "a".into(),
            x: 0.5,
            y: 0.25,
            w: 0.1,
            h: 0.2,
        };
        let m = super::tile_to_whole(c, [0, 1000, 1000, 2000], (1000, 4000));
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(near(m.x, 0.5) && near(m.y, 0.375), "{m:?}");
        assert!(near(m.w, 0.1) && near(m.h, 0.1), "{m:?}");
    }

    #[test]
    fn codec_label_maps_fourcc_and_windows_names() {
        use super::codec_label;
        assert_eq!(codec_label("avc1"), "H.264");
        assert_eq!(codec_label("H264"), "H.264");
        assert_eq!(codec_label("hvc1"), "HEVC");
        assert_eq!(codec_label("hev1"), "HEVC");
        assert_eq!(codec_label("apch"), "ProRes");
        assert_eq!(codec_label("vp09"), "VP9");
        assert_eq!(codec_label("VP80"), "VP8");
        assert_eq!(codec_label("VP90"), "VP9");
        assert_eq!(codec_label(" xyz "), "XYZ");
        assert_eq!(codec_label(""), "");
    }

    fn mods(cmd: bool, ctrl: bool, shift: bool, alt: bool) -> super::Mods {
        super::Mods {
            cmd,
            ctrl,
            shift,
            alt,
        }
    }

    #[test]
    fn mac_cmd_v_is_paste() {
        assert!(super::is_paste_chord(
            mods(true, false, false, false),
            true,
            false,
            true
        ));
    }

    #[test]
    fn win_ctrl_v_is_paste() {
        assert!(super::is_paste_chord(
            mods(false, true, false, false),
            true,
            false,
            false
        ));
    }

    #[test]
    fn paste_chord_rejects_extra_modifiers() {
        use super::is_paste_chord;
        // macOS：⌘⇧V、⌥⇧⌘V、⌃⌘V，以及只按 ⌃V
        assert!(!is_paste_chord(
            mods(true, false, true, false),
            true,
            false,
            true
        ));
        assert!(!is_paste_chord(
            mods(true, false, true, true),
            true,
            false,
            true
        ));
        assert!(!is_paste_chord(
            mods(true, true, false, false),
            true,
            false,
            true
        ));
        assert!(!is_paste_chord(
            mods(false, true, false, false),
            true,
            false,
            true
        ));
        // Windows：Ctrl+Shift+V、Ctrl+Alt+V、Win+Ctrl+V，以及不按 Ctrl
        assert!(!is_paste_chord(
            mods(false, true, true, false),
            true,
            false,
            false
        ));
        assert!(!is_paste_chord(
            mods(false, true, false, true),
            true,
            false,
            false
        ));
        assert!(!is_paste_chord(
            mods(true, true, false, false),
            true,
            false,
            false
        ));
        assert!(!is_paste_chord(
            mods(false, false, false, false),
            true,
            false,
            false
        ));
    }

    #[test]
    fn repeat_is_not_a_paste() {
        use super::is_paste_chord;
        assert!(!is_paste_chord(
            mods(true, false, false, false),
            true,
            true,
            true
        ));
        assert!(!is_paste_chord(
            mods(false, true, false, false),
            true,
            true,
            false
        ));
    }

    #[test]
    fn other_key_is_not_a_paste() {
        use super::is_paste_chord;
        assert!(!is_paste_chord(
            mods(true, false, false, false),
            false,
            false,
            true
        ));
        assert!(!is_paste_chord(
            mods(false, true, false, false),
            false,
            false,
            false
        ));
    }

    #[test]
    fn paste_arm_fires_once_on_release_of_v() {
        let cmd = mods(true, false, false, false);
        let mut a = super::PasteArm::default();
        a.key_down(cmd, true, false, true, || 7);
        // 按住连发不改状态（序号仍是按下时的 7），松开别的键不算
        a.key_down(cmd, true, true, true, || 9);
        assert_eq!(a.key_up(false), None);
        assert_eq!(a.key_up(true), Some(7));
        assert_eq!(a.key_up(true), None);
        // 按下的不是粘贴组合、或中间按了别的键，都作废；不是粘贴组合时不取序号
        a.key_down(mods(true, false, true, false), true, false, true, || {
            panic!("不该取序号")
        });
        assert_eq!(a.key_up(true), None);
        a.key_down(cmd, true, false, true, || 7);
        a.key_down(cmd, false, false, true, || 8);
        assert_eq!(a.key_up(true), None);
    }

    // 连按两下修饰键（M25 规则 13）
    #[test]
    fn double_tap_fires_on_second_press() {
        use super::{DOUBLE_TAP_GAP_MS as GAP, DOUBLE_TAP_HOLD_MS as HOLD, DoubleTap};
        use xpaste_core::TapMod;
        let none = mods(false, false, false, false);
        let alt = mods(false, false, false, true);
        let cmd = mods(true, false, false, false);
        // 轻点两下：第二次按下时触发一次，松开不再触发
        let mut t = DoubleTap::new(TapMod::Alt);
        assert!(!t.mods(alt, 0));
        assert!(!t.mods(none, 80));
        assert!(t.mods(alt, 200));
        assert!(!t.mods(none, 260));
        // 第三下重新算第一下
        assert!(!t.mods(alt, 300));
        // 第二下来得太晚
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        t.mods(none, 80);
        assert!(!t.mods(alt, 80 + GAP + 1));
        // 太晚的那下算新的第一下
        t.mods(none, 80 + GAP + 50);
        assert!(t.mods(alt, 80 + GAP + 100));
        // 中间夹了别的键（含按住 ⌥ 打字）
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        t.other();
        t.mods(none, 80);
        assert!(!t.mods(alt, 150));
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        t.mods(none, 80);
        t.other();
        assert!(!t.mods(alt, 150));
        // 按住太久
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        t.mods(none, HOLD + 1);
        assert!(!t.mods(alt, HOLD + 50));
        // ⌥ 之后按 ⌘，或 ⌥ 和 ⌘ 一起按
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        t.mods(none, 80);
        assert!(!t.mods(cmd, 150));
        t.mods(none, 200);
        assert!(!t.mods(alt, 250));
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        t.mods(mods(true, false, false, true), 40);
        t.mods(none, 80);
        assert!(!t.mods(alt, 150));
        // 要的是 ⌘：轻点两下 ⌥ 不触发
        let mut t = DoubleTap::new(TapMod::Command);
        t.mods(alt, 0);
        t.mods(none, 80);
        assert!(!t.mods(alt, 150));
        // 左 ⌥ 一下、右 ⌥ 一下：左右算同一个键（调用方合并成同一个 Mods）
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        t.mods(none, 80);
        assert!(t.mods(alt, 150));
        // Windows 按住时自动重复的按下：修饰键没变，不算新按下
        let mut t = DoubleTap::new(TapMod::Alt);
        t.mods(alt, 0);
        assert!(!t.mods(alt, 30));
        t.mods(none, 80);
        assert!(t.mods(alt, 100));
        assert!(!t.mods(alt, 130));
        assert!(!t.mods(alt, 210));
    }
}
