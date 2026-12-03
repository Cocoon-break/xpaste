//! Windows 平台层的纯函数：格式名映射、读取筛选、CF_HTML / CF_HDROP / DIB 解码、版本资源查询路径、托盘窗口类名、识别结果按词拼行、桌面窗口类名、PNG 转 DIB、BGRA 转不透明 RGBA、低层钩子的用户输入判定。
//! 与 `decode.rs` 一样全平台编译，`windows.rs` 只负责 Win32 调用。

use std::borrow::Cow;
use std::io::Cursor;
use std::path::PathBuf;

use image::codecs::bmp::BmpDecoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, RgbaImage};
use unicode_segmentation::UnicodeSegmentation;
use xpaste_core::capture::MAX_FLAVOR_BYTES;
use xpaste_core::{Flavor, VideoMeta};

/// 系统预定义格式（`CF_*`）：id 与名字。`GetClipboardFormatNameW` 取不到这些名字。
pub const STANDARD_FORMATS: [(u32, &str); 22] = [
    (1, "CF_TEXT"),
    (2, "CF_BITMAP"),
    (3, "CF_METAFILEPICT"),
    (4, "CF_SYLK"),
    (5, "CF_DIF"),
    (6, "CF_TIFF"),
    (7, "CF_OEMTEXT"),
    (8, "CF_DIB"),
    (9, "CF_PALETTE"),
    (10, "CF_PENDATA"),
    (11, "CF_RIFF"),
    (12, "CF_WAVE"),
    (13, "CF_UNICODETEXT"),
    (14, "CF_ENHMETAFILE"),
    (15, "CF_HDROP"),
    (16, "CF_LOCALE"),
    (17, "CF_DIBV5"),
    (0x80, "CF_OWNERDISPLAY"),
    (0x81, "CF_DSPTEXT"),
    (0x82, "CF_DSPBITMAP"),
    (0x83, "CF_DSPMETAFILEPICT"),
    (0x8E, "CF_DSPENHMETAFILE"),
];

pub fn standard_format_name(id: u32) -> Option<&'static str> {
    STANDARD_FORMATS.iter().find(|f| f.0 == id).map(|f| f.1)
}

pub fn standard_format_id(name: &str) -> Option<u32> {
    STANDARD_FORMATS.iter().find(|f| f.1 == name).map(|f| f.0)
}

/// 资源管理器“剪切”文件时带的放下方式（MOVE）。存进历史、再从历史粘贴会把原文件移走（下次再贴就找不到了）。
/// 读的时候不在白名单里，写回时也不写（旧记录里已经存了的），粘贴一律按复制
pub const DROP_EFFECT: &str = "Preferred DropEffect";

/// 要读取内容的格式（保持顺序），白名单：文本（含 `CF_LOCALE`）、HTML、RTF、PNG、位图、文件列表。
/// 读一个格式就会让来源应用把它渲染出来（延迟渲染），期间占着剪切板：Excel、Word 复制大范围时有十几种私有格式，
/// 全读会让来源应用卡几秒、别的程序打不开剪切板（设计 §15 说的“改为白名单”）。代价是 Office 的私有格式不进历史，
/// 从历史贴回 Excel 带数值和格式、不带公式（M01 规则 2 Windows 说明，写进已知限制）。
/// 有 PNG 就不存位图（4K 截图的位图三十多 MB），写回时由 PNG 生成；`CF_DIB` / `CF_DIBV5` 只留先出现的（后者是系统合成的）。
pub fn formats_to_read(all: &[(u32, String)]) -> Vec<(u32, String)> {
    const KEEP_IDS: [u32; 3] = [13, 15, 16]; // CF_UNICODETEXT、CF_HDROP、CF_LOCALE
    const KEEP_NAMES: [&str; 5] = [
        "HTML Format",
        "Rich Text Format",
        "PNG",
        "FileNameW",
        "FileName",
    ];
    let png = all.iter().any(|(_, n)| n == "PNG");
    let mut dib_seen = png;
    all.iter()
        .filter(|(id, name)| {
            if matches!(id, 8 | 17) {
                return !std::mem::replace(&mut dib_seen, true);
            }
            KEEP_IDS.contains(id) || KEEP_NAMES.contains(&name.as_str())
        })
        .cloned()
        .collect()
}

/// `HTML Format`（CF_HTML）：按头部 `StartFragment:` / `EndFragment:` 的字节偏移取出片段。
pub fn cf_html_fragment(bytes: &[u8]) -> Option<String> {
    let offset = |key: &[u8]| -> Option<usize> {
        let at = bytes.windows(key.len()).position(|w| w == key)? + key.len();
        let digits = bytes[at..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        std::str::from_utf8(&bytes[at..at + digits])
            .ok()?
            .parse()
            .ok()
    };
    let start = offset(b"StartFragment:")?;
    let end = offset(b"EndFragment:")?;
    let fragment = bytes.get(start..end)?;
    Some(String::from_utf8_lossy(fragment).into_owned())
}

/// `CF_HDROP`（DROPFILES）：`pFiles` 处起逐个 NUL 结尾的路径，空串结束；`fWide` 决定 UTF-16LE 还是单字节。
pub fn parse_hdrop(bytes: &[u8]) -> Vec<PathBuf> {
    let dword = |at: usize| {
        bytes
            .get(at..at + 4)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let Some(list) = bytes.get(dword(0) as usize..) else {
        return Vec::new();
    };
    let names: Vec<String> = if dword(16) != 0 {
        let wide: Vec<u16> = list
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        wide.split(|&c| c == 0)
            .take_while(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    } else {
        list.split(|&b| b == 0)
            .take_while(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect()
    };
    names.into_iter().map(PathBuf::from).collect()
}

/// `parse_hdrop` 的逆：20 字节 DROPFILES 头（`pFiles = 20`、`fWide = 1`）+ UTF-16LE 路径列表，以空串结尾。
pub fn encode_hdrop(paths: &[PathBuf]) -> Vec<u8> {
    let mut v = Vec::from(20u32.to_le_bytes());
    v.extend([0; 12]); // pt、fNC
    v.extend(1u32.to_le_bytes());
    for p in paths {
        v.extend(
            p.to_string_lossy()
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes),
        );
    }
    v.extend([0, 0]);
    v
}

/// 头部声称解码后超过这个字节数（读取上限的 4 倍，200 MiB）就不解码：
/// `from_decoder` 按头部一次性分配缓冲区，伪造的 65535×65535 头会要十几 GB。
/// 不超过 50 MB 读取上限的未压缩 DIB 解码后最多约 67 MiB，只有 RLE 压缩的头会被这条拦下。
const MAX_DIB_DECODED_BYTES: u64 = 4 * MAX_FLAVOR_BYTES as u64;

/// 写回剪切板前的字节变换：`CF_UNICODETEXT`（13）补结尾 NUL（读取时去掉了，存储的数据不带 NUL，
/// 粘贴方按 NUL 找结尾）；其他格式空数据写 1 个 0 字节（`GlobalAlloc(GMEM_MOVEABLE, 0)` 的块锁不住，
/// 标记类格式只看存在与否）；其余原样。
pub fn write_bytes(id: u32, data: &[u8]) -> Cow<'_, [u8]> {
    match (id, data) {
        (13, _) => Cow::Owned([data, &[0, 0]].concat()),
        (_, []) => Cow::Borrowed(&[0]),
        _ => Cow::Borrowed(data),
    }
}

/// `CF_DIB` / `CF_DIBV5`（无文件头的 BMP）转 PNG。
pub fn dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    let decoder = BmpDecoder::new_without_file_header(Cursor::new(dib)).ok()?;
    if decoder.total_bytes() > MAX_DIB_DECODED_BYTES {
        return None;
    }
    encode_png(DynamicImage::from_decoder(decoder).ok()?.to_rgba8())
}

/// PNG 转 `CF_DIB`：40 字节 `BITMAPINFOHEADER`（32 bpp、`BI_RGB`、高度为正即自下而上）+ BGRA 行。
pub fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory_with_format(png, ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (w, h) = img.dimensions();
    let size = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut v = Vec::with_capacity(40 + size);
    v.extend(40u32.to_le_bytes());
    v.extend(i32::try_from(w).ok()?.to_le_bytes());
    v.extend(i32::try_from(h).ok()?.to_le_bytes());
    v.extend(1u16.to_le_bytes()); // planes
    v.extend(32u16.to_le_bytes());
    v.extend(0u32.to_le_bytes()); // BI_RGB
    v.extend(u32::try_from(size).ok()?.to_le_bytes());
    v.extend([0; 16]); // 分辨率、调色板计数
    // 只认位图的应用（画图、微信等）不管 alpha：透明处会是黑的。合成到白底、alpha 记 255；认 PNG 的应用照样拿到透明
    let over_white = |c: u8, a: u8| {
        ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a)) + 127) / 255) as u8
    };
    for row in img.rows().rev() {
        v.extend(row.flat_map(|p| {
            [
                over_white(p[2], p[3]),
                over_white(p[1], p[3]),
                over_white(p[0], p[3]),
                255,
            ]
        }));
    }
    Some(v)
}

/// 紧密排列的 BGRA 转 RGBA，alpha 一律记 255（GDI `BitBlt` 的 alpha 字节无意义）。
/// 长度不是 `w * h * 4` 时返回 `None`。
pub fn bgra_to_opaque_rgba(bgra: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    if (w as usize).checked_mul(h as usize)?.checked_mul(4)? != bgra.len() {
        return None;
    }
    Some(
        bgra.as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[b, g, r, _]| [r, g, b, 255])
            .collect(),
    )
}

/// 自上而下的 BGRA 像素转 PNG；长度必须正好是 `w * h * 4`。
pub fn bgra_to_png(w: u32, h: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    encode_png(bgra_image(w, h, bgra)?)
}

/// 同 `bgra_to_png`，长边超过 `max_px` 时按比例缩小到不超过 `max_px`。
pub fn bgra_to_png_within(w: u32, h: u32, bgra: &[u8], max_px: u32) -> Option<Vec<u8>> {
    let img = opaque_if_no_alpha(bgra_image(w, h, bgra)?);
    if w.max(h) <= max_px {
        return encode_png(img);
    }
    let max = max_px.max(1);
    encode_png(
        DynamicImage::ImageRgba8(img)
            .resize(max, max, FilterType::Triangle)
            .to_rgba8(),
    )
}

fn bgra_image(w: u32, h: u32, bgra: &[u8]) -> Option<RgbaImage> {
    if (w as usize).checked_mul(h as usize)?.checked_mul(4)? != bgra.len() {
        return None;
    }
    let rgba = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[b, g, r, a]| [r, g, b, a])
        .collect();
    RgbaImage::from_raw(w, h, rgba)
}

/// 已读出的 flavor 中有 `PNG` 时原样返回；否则第一个 `CF_DIBV5` / `CF_DIB` 转成 PNG。
pub fn bitmap_from_flavors(flavors: &[Flavor]) -> Option<Vec<u8>> {
    if let Some(png) = flavors.iter().find(|f| f.format == "PNG") {
        return Some(png.data.clone());
    }
    let dib = flavors
        .iter()
        .find(|f| matches!(f.format.as_str(), "CF_DIBV5" | "CF_DIB"))?;
    let png = dib_to_png(&dib.data);
    if png.is_none() {
        log::debug!("{} 转 PNG 失败 bytes={}", dib.format, dib.data.len());
    }
    png
}

/// 版本资源里 `FileDescription` 的查询路径。`translation` 是 `\VarFileInfo\Translation` 的值，
/// 前 4 字节为（语言 u16 LE，代码页 u16 LE）；不足 4 字节时用美国英语 + Unicode（`040904b0`）。
pub fn file_description_query(translation: &[u8]) -> String {
    let (lang, cp) = match translation {
        [a, b, c, d, ..] => (u16::from_le_bytes([*a, *b]), u16::from_le_bytes([*c, *d])),
        _ => (0x0409, 0x04b0),
    };
    format!(r"\StringFileInfo\{lang:04x}{cp:04x}\FileDescription")
}

/// 任务栏、副屏任务栏与通知区域溢出窗口的类名（区分大小写）：它们成为前台时不作粘贴目标。
pub fn is_shell_tray_class(class: &str) -> bool {
    matches!(
        class,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    )
}

/// 前台窗口的归属，`foreground_window` 用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreground {
    None,
    /// 本进程的窗口（面板、遮罩、贴图）
    Own,
    /// 任务栏与通知区域
    Tray,
    Other(isize),
}

/// 粘贴目标与截图前的前台窗口。本进程窗口在前台时（Windows 上点贴图会激活它）取最后一个成为前台的外部窗口
/// `last`（0 表示没有或已关闭），否则点过贴图后紧接着截图，Esc 交不回键盘，唤起面板后回车也没有粘贴目标
/// （M23 规则 1）。任务栏在前台时仍不作目标（从托盘打开面板只复制）。
pub fn foreground_target(fg: Foreground, last: isize) -> Option<isize> {
    match fg {
        Foreground::Other(h) => Some(h),
        Foreground::Own => (last != 0).then_some(last),
        Foreground::None | Foreground::Tray => None,
    }
}

/// 桌面（壁纸与图标层）窗口的类名（区分大小写）：不参与截图的窗口吸附，对应 macOS 的 `ExcludeDesktopElements`。
pub fn is_desktop_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW")
}

/// 视频文件属性库（`IPropertyStore`）里读到的原始值，读不到的为 `None`。
#[derive(Debug, Clone, Copy, Default)]
pub struct VideoProps<'a> {
    /// `System.Media.Duration`，100 ns 单位
    pub duration_100ns: Option<u64>,
    /// `System.Video.FrameWidth` / `FrameHeight`
    pub w: Option<u32>,
    pub h: Option<u32>,
    /// `System.Video.FrameRate`，每千秒的帧数
    pub frame_rate_milli: Option<u32>,
    /// `System.Video.Orientation`，度
    pub orientation: Option<u32>,
    /// `System.Video.Compression`：子类型 GUID 字符串或编码名
    pub compression: Option<&'a str>,
    /// `System.Video.FourCC`
    pub fourcc: Option<u32>,
}

/// 属性值换算成 `VideoMeta`：时长换成秒，帧率换成帧（两位小数，缺失记 0），
/// 方向为 90° / 270° 时交换宽高，编码经 `codec_label`（`Compression` 认不出时用 `FourCC`，都没有记空串）。没有宽或高（或为 0）视为没有视频轨，返回 `None`。
pub fn video_meta_from_props(p: &VideoProps) -> Option<VideoMeta> {
    let (w, h) = (p.w.filter(|&v| v > 0)?, p.h.filter(|&v| v > 0)?);
    let (w, h) = if matches!(p.orientation, Some(90 | 270)) {
        (h, w)
    } else {
        (w, h)
    };
    let code = p
        .compression
        .map(subtype_fourcc)
        .filter(|s| !s.is_empty())
        .or_else(|| p.fourcc.map(fourcc_text))
        .unwrap_or_default();
    Some(VideoMeta {
        duration_sec: p.duration_100ns.map_or(0.0, |d| d as f64 / 1e7),
        w,
        h,
        fps: p
            .frame_rate_milli
            .map_or(0.0, |f| (f64::from(f) / 10.0).round() / 100.0),
        codec: crate::codec_label(&code),
    })
}

/// FourCC 子类型 GUID（`{XXXXXXXX-0000-0010-8000-00AA00389B71}`）还原成 4 个字符；
/// 其他 GUID 返回空串，不是 GUID 的原样返回（去首尾空白）。
fn subtype_fourcc(s: &str) -> String {
    let s = s.trim();
    let Some(guid) = s.strip_prefix('{').and_then(|g| g.strip_suffix('}')) else {
        return s.to_owned();
    };
    match guid.to_ascii_uppercase().split_once('-') {
        Some((head, "0000-0010-8000-00AA00389B71")) if head.len() == 8 => {
            u32::from_str_radix(head, 16).map_or_else(|_| String::new(), fourcc_text)
        }
        _ => String::new(),
    }
}

/// FourCC 数值（小端，首字符在最低字节）转文本；含不可打印字符时返回空串。
fn fourcc_text(v: u32) -> String {
    let b = v.to_le_bytes();
    if b.iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
        String::from_utf8_lossy(&b).trim().to_owned()
    } else {
        String::new()
    }
}

/// 很多程序写 32 位 DIB 时 alpha 全填 0：全零视为不透明，否则图片整张透明。
fn opaque_if_no_alpha(mut img: RgbaImage) -> RgbaImage {
    if img.pixels().all(|p| p[3] == 0) {
        img.pixels_mut().for_each(|p| p[3] = 255);
    }
    img
}

fn encode_png(img: RgbaImage) -> Option<Vec<u8>> {
    let img = opaque_if_no_alpha(img);
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// 中日韩文字与标点：汉字、假名、谚文、CJK 标点与全角符号。
fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{00B7}'                   // 间隔号
        | '\u{1100}'..='\u{11FF}' // 谚文字母
        | '\u{2010}'..='\u{206F}' // 中文常用的引号、省略号、破折号等通用标点
        | '\u{2E80}'..='\u{9FFF}' // 部首、CJK 标点、假名、注音、汉字
        | '\u{AC00}'..='\u{D7AF}' // 谚文音节
        | '\u{F900}'..='\u{FAFF}' // 兼容汉字
        | '\u{FE10}'..='\u{FE6F}' // 竖排、兼容与小写变体标点
        | '\u{FF00}'..='\u{FFEF}' // 全角与半角形式
        | '\u{20000}'..='\u{3FFFF}') // 扩展汉字
}

/// 把 `OcrLine.Words()` 拼成一行：相邻两字都是中日韩字符时直接相连，否则隔一个空格。
/// （`OcrLine.Text()` 在中文词之间也插空格。）
pub fn join_ocr_words(words: &[String]) -> String {
    let mut out = String::new();
    for w in words.iter().filter(|w| !w.is_empty()) {
        let cjk_pair =
            out.chars().next_back().is_some_and(is_cjk) && w.chars().next().is_some_and(is_cjk);
        if !out.is_empty() && !cjk_pair {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// 矩形 `(x, y, w, h)` 绕图中心顺时针（屏幕 y 向下）转 `angle_deg` 度，返回左上、右上、右下、左下四角。
/// Windows 识别给的词框在“摆正后”的坐标里，`TextAngle` 把它们转回图上。
pub fn rotate_rect(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    angle_deg: f32,
    img: (f32, f32),
) -> [[f32; 2]; 4] {
    let (cx, cy) = (img.0 / 2.0, img.1 / 2.0);
    let (s, c) = angle_deg.to_radians().sin_cos();
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].map(|[px, py]| {
        let (dx, dy) = (px - cx, py - cy);
        [cx + dx * c - dy * s, cy + dx * s + dy * c]
    })
}

/// 一行的词（文字、摆正坐标里的 x 与宽）→ 整行文字，以及每个字位簇沿行方向的起止（0–1）。
/// 词框内字位簇均分；`join_ocr_words` 补的空格宽度为 0，贴在前一个字的末端。
/// 返回 `(文字, chars, 行起点 x, 行宽)`；行起点与行宽是各词框之并。没有词或词都是空文字时返回 `None`。
pub fn words_to_line(words: &[(String, f32, f32)]) -> Option<(String, Vec<[f32; 2]>, f32, f32)> {
    let words: Vec<_> = words.iter().filter(|w| !w.0.is_empty()).collect();
    if words.is_empty() {
        return None;
    }
    let x0 = words.iter().map(|w| w.1).fold(f32::MAX, f32::min);
    let x1 = words.iter().map(|w| w.1 + w.2).fold(f32::MIN, f32::max);
    let width = (x1 - x0).max(f32::EPSILON);
    let text = join_ocr_words(&words.iter().map(|w| w.0.clone()).collect::<Vec<_>>());
    let mut cells = words.iter().flat_map(|(t, x, w)| {
        let g: Vec<&str> = t.graphemes(true).collect();
        let n = g.len() as f32;
        g.into_iter().enumerate().map(move |(i, g)| {
            let at = |k: f32| (x - x0 + w * k / n) / width;
            (g, [at(i as f32), at(i as f32 + 1.0)])
        })
    });
    let mut chars = Vec::new();
    let mut end = 0.0;
    let mut pending = cells.next();
    for g in text.graphemes(true) {
        match pending {
            Some((pg, span)) if pg == g => {
                chars.push(span);
                end = span[1];
                pending = cells.next();
            }
            _ => chars.push([end, end]), // 拼接时插入的空格
        }
    }
    Some((text, chars, x0, width))
}

/// 本进程发的滚动事件带的 `dwExtraInfo` 标记（"xpas"），低层钩子据此认出不是用户滚的（M23 规则 13）
pub const SCROLL_MARK: usize = 0x7870_6173;

/// 低层鼠标、键盘钩子收到的消息算不算用户输入（M23 规则 13）：滚轮（竖、横）、按键按下、鼠标按下算，
/// 移动与松开不算；带本进程标记或被系统标为注入（`LLMHF_INJECTED` / `LLKHF_INJECTED`）的不算。
pub fn is_user_input(msg: u32, injected: bool, extra_info: usize) -> bool {
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_MBUTTONDOWN: u32 = 0x0207;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_XBUTTONDOWN: u32 = 0x020B;
    const WM_MOUSEHWHEEL: u32 = 0x020E;
    !injected
        && extra_info != SCROLL_MARK
        && matches!(
            msg,
            WM_KEYDOWN
                | WM_SYSKEYDOWN
                | WM_LBUTTONDOWN
                | WM_RBUTTONDOWN
                | WM_MBUTTONDOWN
                | WM_MOUSEWHEEL
                | WM_XBUTTONDOWN
                | WM_MOUSEHWHEEL
        )
}

/// 要让客户区落在屏幕上 (x, y)、大小 `cx`×`cy` 时窗口外框该设的矩形 (x, y, w, h)（`set_window_rect`，M23 规则 9）：
/// 外框 `win` 与客户区 `cli` 都是屏幕坐标的 `[left, top, right, bottom]`，四边之差是没关阴影的无边框窗口看不见的阴影边。
/// 量不到或某边差值为负（量的瞬间窗口正在变）时那一边不补。DPI 变了以后用重新量的两个矩形再算一次。
pub fn window_rect_for_client(
    win: Option<[i32; 4]>,
    cli: Option<[i32; 4]>,
    x: i32,
    y: i32,
    cx: i32,
    cy: i32,
) -> (i32, i32, i32, i32) {
    let [l, t, r, b] = match (win, cli) {
        (Some(w), Some(c)) => {
            [c[0] - w[0], c[1] - w[1], w[2] - c[2], w[3] - c[3]].map(|d| d.max(0))
        }
        _ => [0; 4],
    };
    (
        x - l,
        y - t,
        cx.saturating_add(l + r),
        cy.saturating_add(t + b),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 贴图、表情包、改字按客户区摆（M23 规则 9）：外框比客户区多出的阴影边补上，左边、上边的补在位置上；
    /// 量不到、差值为负（量的时候窗口正在变）时不补。DPI 变了以后重新量的两个矩形（阴影边随 DPI 变宽）给出新的外框。
    #[test]
    fn window_rect_adds_measured_insets() {
        // 100%：左右下各 7 px 阴影边（外框 414×307，客户区 400×300）
        let win = Some([100, 100, 514, 407]);
        let cli = Some([107, 100, 507, 400]);
        assert_eq!(
            window_rect_for_client(win, cli, 50, 60, 800, 600),
            (43, 60, 814, 607)
        );
        // 挪到 200% 的屏后重新量：阴影边变成 14 px
        let win = Some([2000, 100, 2828, 714]);
        let cli = Some([2014, 100, 2814, 700]);
        assert_eq!(
            window_rect_for_client(win, cli, 2014, 100, 800, 600),
            (2000, 100, 828, 614)
        );
        // 没有阴影边（关了阴影或系统不画）
        let r = Some([0, 0, 400, 300]);
        assert_eq!(
            window_rect_for_client(r, r, 10, 20, 640, 480),
            (10, 20, 640, 480)
        );
        // 负坐标的屏（主屏左上方）：只看差值
        let win = Some([-1920, -300, -1506, 7]);
        let cli = Some([-1913, -300, -1513, 0]);
        assert_eq!(
            window_rect_for_client(win, cli, -1913, -300, 400, 300),
            (-1920, -300, 414, 307)
        );
        // 外框比客户区小（量的瞬间窗口正在变）：不补，也不缩小
        assert_eq!(
            window_rect_for_client(
                Some([0, 0, 390, 290]),
                Some([0, 0, 400, 300]),
                0,
                0,
                400,
                300
            ),
            (0, 0, 400, 300)
        );
        // 量不到（窗口已失效）
        assert_eq!(
            window_rect_for_client(None, Some([0, 0, 400, 300]), 5, 5, 400, 300),
            (5, 5, 400, 300)
        );
        assert_eq!(
            window_rect_for_client(Some([0, 0, 414, 307]), None, 5, 5, 400, 300),
            (5, 5, 400, 300)
        );
    }

    /// 滚轮与按下算用户输入；移动、松开、注入的、带本进程标记的不算（M23 规则 13）
    #[test]
    fn user_input_is_wheel_or_press_not_injected() {
        for msg in [
            0x020A, 0x020E, 0x0100, 0x0104, 0x0201, 0x0204, 0x0207, 0x020B,
        ] {
            assert!(is_user_input(msg, false, 0), "{msg:#x}");
        }
        assert!(!is_user_input(0x0200, false, 0), "移动");
        assert!(!is_user_input(0x0202, false, 0), "松开");
        assert!(!is_user_input(0x0101, false, 0), "按键松开");
        assert!(!is_user_input(0x020A, true, 0), "注入");
        assert!(!is_user_input(0x020A, false, SCROLL_MARK), "本进程发的");
    }

    #[test]
    fn join_ocr_words_keeps_chinese_punctuation_tight() {
        let w: Vec<String> = ["说", "“", "你好", "”", "…", "再见"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(join_ocr_words(&w), "说“你好”…再见");
    }
    #[test]
    fn ocr_words_join_without_spaces_between_cjk() {
        let j = |ws: &[&str]| join_ocr_words(&ws.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert_eq!(j(&["季", "度", "预", "算"]), "季度预算");
        assert_eq!(j(&["Budget", "2026"]), "Budget 2026");
        assert_eq!(j(&["预算", "Budget", "2026"]), "预算 Budget 2026");
        assert_eq!(
            j(&["こんにちは", "世界", "，", "안녕"]),
            "こんにちは世界，안녕"
        );
        assert_eq!(j(&[]), "");
    }

    /// 40 字节 BITMAPINFOHEADER（BI_RGB）+ 像素
    fn dib(w: i32, h: i32, bpp: u16, px: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend(40u32.to_le_bytes());
        v.extend(w.to_le_bytes());
        v.extend(h.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(bpp.to_le_bytes());
        v.extend(0u32.to_le_bytes()); // BI_RGB
        v.extend((px.len() as u32).to_le_bytes());
        v.extend([0; 16]); // 分辨率、调色板计数
        v.extend(px);
        v
    }

    /// 20 字节 DROPFILES 头 + 逐个 NUL 结尾的路径 + 结尾空串
    fn drop_raw(wide: bool, names: &[&str]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend(20u32.to_le_bytes());
        v.extend([0; 12]); // pt、fNC
        v.extend(u32::from(wide).to_le_bytes());
        for name in names.iter().chain([&""]) {
            if wide {
                v.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
            } else {
                v.extend(name.bytes().chain([0]));
            }
        }
        v
    }

    fn cf_html(fragment: &str) -> Vec<u8> {
        let header = |s: usize, e: usize| {
            format!("Version:0.9\r\nStartFragment:{s:010}\r\nEndFragment:{e:010}\r\n")
        };
        let prefix = "<html><body><!--StartFragment-->";
        let start = header(0, 0).len() + prefix.len();
        let end = start + fragment.len();
        format!(
            "{}{prefix}{fragment}<!--EndFragment--></body></html>",
            header(start, end)
        )
        .into_bytes()
    }

    #[test]
    fn standard_format_names_round_trip() {
        assert_eq!(standard_format_name(13), Some("CF_UNICODETEXT"));
        assert_eq!(standard_format_name(0xC0FE), None);
        assert_eq!(standard_format_id("CF_DIBV5"), Some(17));
        assert_eq!(standard_format_id("HTML Format"), None);
        for (id, name) in STANDARD_FORMATS {
            assert_eq!(standard_format_id(name), Some(id));
        }
    }
    #[test]
    fn formats_to_read_skips_gdi_synthesized_and_ole() {
        let all: Vec<(u32, String)> = [
            (1, "CF_TEXT"),
            (13, "CF_UNICODETEXT"),
            (16, "CF_LOCALE"),
            (7, "CF_OEMTEXT"),
            (17, "CF_DIBV5"),
            (2, "CF_BITMAP"),
            (8, "CF_DIB"),
            (14, "CF_ENHMETAFILE"),
            (3, "CF_METAFILEPICT"),
            (9, "CF_PALETTE"),
            (0xC013, "DataObject"),
            (0xC00E, "Ole Private Data"),
            (0xC0A1, "HTML Format"),
            (0xC0B2, "PNG"),
        ]
        .map(|(i, n)| (i, n.to_string()))
        .into();
        let ids: Vec<u32> = formats_to_read(&all).into_iter().map(|f| f.0).collect();
        // 有 PNG 就不要位图
        assert_eq!(ids, [13, 16, 0xC0A1, 0xC0B2]);
    }

    #[test]
    fn formats_to_read_is_a_whitelist() {
        let all: Vec<(u32, String)> = [
            (13, "CF_UNICODETEXT"),
            (8, "CF_DIB"),
            (17, "CF_DIBV5"),
            (0xC100, "Biff12"),
            (0xC101, "XML Spreadsheet"),
            (0xC102, "Embed Source"),
            (0xC103, "Rich Text Format"),
            (0xC104, "HTML Format"),
            (15, "CF_HDROP"),
            (0xC105, "Preferred DropEffect"),
            (0xC106, "FileNameW"),
        ]
        .map(|(i, n)| (i, n.to_string()))
        .into();
        let ids: Vec<u32> = formats_to_read(&all).into_iter().map(|f| f.0).collect();
        // Office 私有格式、放下方式不读；没有 PNG 时留先出现的位图
        assert_eq!(ids, [13, 8, 0xC103, 0xC104, 15, 0xC106]);
    }

    #[test]
    fn png_to_dib_puts_transparency_on_white() {
        let mut img = image::RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([0, 0, 0, 0])); // 全透明
        img.put_pixel(1, 0, image::Rgba([255, 0, 0, 255])); // 不透明红
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let dib = png_to_dib(&png).unwrap();
        assert_eq!(&dib[40..48], &[255, 255, 255, 255, 0, 0, 255, 255]); // BGRA：白、红
    }
    #[test]
    fn cf_html_fragment_uses_byte_offsets() {
        let frag = r#"<a href="https://a.io">锚文本</a>"#;
        assert_eq!(cf_html_fragment(&cf_html(frag)).as_deref(), Some(frag));
        assert_eq!(cf_html_fragment(b"Version:0.9\r\n"), None);
        assert_eq!(
            cf_html_fragment(b"StartFragment:0000000010\r\nEndFragment:0000009999\r\n"),
            None
        );
    }
    #[test]
    fn encode_hdrop_round_trips_with_parse() {
        let p = PathBuf::from(r"C:\a\表情包.gif");
        assert_eq!(parse_hdrop(&encode_hdrop(std::slice::from_ref(&p))), [p]);
        let p = vec![
            PathBuf::from(r"C:\临时\长截图-1.png"),
            PathBuf::from(r"C:\临时\长截图-2.png"),
        ];
        assert_eq!(parse_hdrop(&encode_hdrop(&p)), p);
    }
    #[test]
    fn parse_hdrop_wide_and_ansi() {
        assert_eq!(
            parse_hdrop(&drop_raw(true, &[r"C:\a b\图.png", r"D:\x"])),
            [PathBuf::from(r"C:\a b\图.png"), PathBuf::from(r"D:\x")]
        );
        assert_eq!(
            parse_hdrop(&drop_raw(false, &[r"C:\a"])),
            [PathBuf::from(r"C:\a")]
        );
        assert!(parse_hdrop(&[0xFF, 0, 0, 0]).is_empty());
    }
    #[test]
    fn dib_to_png_handles_bottom_up_and_zero_alpha() {
        let px = |png: &[u8], x, y| {
            image::load_from_memory(png)
                .unwrap()
                .to_rgba8()
                .get_pixel(x, y)
                .0
        };
        let png = dib_to_png(&dib(1, 2, 24, &[0, 0, 255, 0, 0, 255, 0, 0])).unwrap(); // 第一行在底部
        assert_eq!(
            (px(&png, 0, 1), px(&png, 0, 0)),
            ([255, 0, 0, 255], [0, 255, 0, 255])
        );
        let png = dib_to_png(&dib(2, 1, 32, &[0, 0, 255, 0, 0, 255, 0, 0])).unwrap();
        assert_eq!(px(&png, 1, 0), [0, 255, 0, 255]);
        assert_eq!(dib_to_png(&[1, 2, 3]), None);
    }
    #[test]
    fn png_to_dib_roundtrips() {
        let px = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [9, 8, 7, 255],
        ];
        let img = RgbaImage::from_fn(2, 2, |x, y| image::Rgba(px[(y * 2 + x) as usize]));
        let png = encode_png(img.clone()).unwrap();
        let dib = png_to_dib(&png).unwrap();
        assert_eq!(dib.len(), 40 + 2 * 2 * 4);
        let back = image::load_from_memory(&dib_to_png(&dib).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(back, img);
        assert_eq!(png_to_dib(b"not png"), None);
    }
    #[test]
    fn bgra_to_opaque_rgba_swaps_and_forces_alpha() {
        assert_eq!(
            bgra_to_opaque_rgba(&[1, 2, 3, 0, 4, 5, 6, 7], 2, 1),
            Some(vec![3, 2, 1, 255, 6, 5, 4, 255])
        );
        assert_eq!(bgra_to_opaque_rgba(&[0; 7], 1, 2), None);
    }
    #[test]
    fn write_bytes_terminates_unicode_text() {
        assert_eq!(&*write_bytes(13, &[0x61, 0]), &[0x61, 0, 0, 0]);
        assert_eq!(&*write_bytes(13, &[]), &[0, 0]);
    }
    #[test]
    fn write_bytes_pads_empty_other_formats() {
        assert_eq!(&*write_bytes(49_000, &[]), &[0]);
        assert_eq!(&*write_bytes(15, &[1, 2, 3]), &[1, 2, 3]);
    }
    #[test]
    fn dib_to_png_rejects_huge_header_before_allocating() {
        let huge = dib(65535, 65535, 32, &[]);
        // 头部本身合法，确保是字节上限而不是解析失败让它返回 None
        let decoder = BmpDecoder::new_without_file_header(Cursor::new(&huge)).unwrap();
        assert!(decoder.total_bytes() > MAX_DIB_DECODED_BYTES);
        assert_eq!(dib_to_png(&huge), None);
    }
    #[test]
    fn bgra_to_png_treats_all_zero_alpha_as_opaque() {
        let px = |png: Vec<u8>| {
            image::load_from_memory(&png)
                .unwrap()
                .to_rgba8()
                .get_pixel(0, 0)
                .0
        };
        assert_eq!(
            px(bgra_to_png(2, 1, &[0, 0, 255, 0, 0, 255, 0, 0]).unwrap()),
            [255, 0, 0, 255]
        );
        assert_eq!(
            px(bgra_to_png(1, 1, &[0, 0, 255, 128]).unwrap()),
            [255, 0, 0, 128]
        );
        assert_eq!(bgra_to_png(2, 2, &[0; 4]), None);
    }
    #[test]
    fn bitmap_prefers_png_flavor() {
        let f = |format: &str, data: Vec<u8>| Flavor {
            item: 0,
            format: format.into(),
            data,
        };
        let png = vec![0x89, b'P', b'N', b'G'];
        let red = dib(1, 1, 24, &[0, 0, 255, 0]);
        assert_eq!(
            bitmap_from_flavors(&[f("CF_DIB", red.clone()), f("PNG", png.clone())]),
            Some(png)
        );
        assert!(bitmap_from_flavors(&[f("CF_DIBV5", red)]).is_some());
        assert_eq!(bitmap_from_flavors(&[f("CF_UNICODETEXT", vec![])]), None);
    }
    #[test]
    fn file_description_query_from_translation() {
        assert_eq!(
            file_description_query(&[0x09, 0x04, 0xB0, 0x04]),
            r"\StringFileInfo\040904b0\FileDescription"
        );
        assert_eq!(
            file_description_query(&[0x04, 0x08, 0xA8, 0x03]),
            r"\StringFileInfo\080403a8\FileDescription"
        );
        assert_eq!(
            file_description_query(&[]),
            r"\StringFileInfo\040904b0\FileDescription"
        );
    }
    #[test]
    fn own_foreground_falls_back_to_last_external() {
        use Foreground as F;
        assert_eq!(foreground_target(F::Other(5), 9), Some(5));
        assert_eq!(
            foreground_target(F::Own, 9),
            Some(9),
            "点过贴图：取之前的外部窗口"
        );
        assert_eq!(foreground_target(F::Own, 0), None, "还没有外部窗口或已关闭");
        assert_eq!(foreground_target(F::Tray, 9), None);
        assert_eq!(foreground_target(F::None, 9), None);
    }

    #[test]
    fn shell_tray_classes_are_not_paste_targets() {
        for c in [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "NotifyIconOverflowWindow",
            "TopLevelWindowForOverflowXamlIsland",
        ] {
            assert!(is_shell_tray_class(c), "{c}");
        }
        assert!(!is_shell_tray_class("Notepad"));
        assert!(!is_shell_tray_class("shell_traywnd")); // 类名区分大小写
    }

    #[test]
    fn desktop_classes_are_not_snap_targets() {
        assert!(is_desktop_class("Progman"));
        assert!(is_desktop_class("WorkerW"));
        assert!(!is_desktop_class("workerw")); // 类名区分大小写
        assert!(!is_desktop_class("Notepad"));
    }

    #[test]
    fn video_meta_from_props_converts_units_and_codec() {
        let base = VideoProps {
            duration_100ns: Some(30_000_000),
            w: Some(640),
            h: Some(360),
            frame_rate_milli: Some(30_000),
            compression: Some("{34363248-0000-0010-8000-00AA00389B71}"),
            ..Default::default()
        };
        assert_eq!(
            video_meta_from_props(&base),
            Some(VideoMeta {
                duration_sec: 3.0,
                w: 640,
                h: 360,
                fps: 30.0,
                codec: "H.264".into(),
            })
        );
        // 竖拍：交换宽高；29.97 帧；小写 GUID
        let m = video_meta_from_props(&VideoProps {
            orientation: Some(90),
            frame_rate_milli: Some(29_970),
            compression: Some(" {31435648-0000-0010-8000-00aa00389b71} "),
            ..base
        })
        .unwrap();
        assert_eq!(
            (m.w, m.h, m.fps, m.codec.as_str()),
            (360, 640, 29.97, "HEVC")
        );
        // 没有 Compression 时用 FourCC；非 FourCC 子类型记空串；纯文本照常转换
        let codec = |compression, fourcc| {
            video_meta_from_props(&VideoProps {
                compression,
                fourcc,
                ..base
            })
            .unwrap()
            .codec
        };
        assert_eq!(codec(None, Some(u32::from_le_bytes(*b"WMV3"))), "WMV");
        assert_eq!(
            codec(Some("{00000016-0000-0010-8000-00AA00389B71}"), None),
            ""
        );
        assert_eq!(
            codec(Some("{e06d8026-db46-11cf-b4d1-00805f6cbbea}"), None),
            ""
        );
        let vp90 = Some(u32::from_le_bytes(*b"VP90"));
        assert_eq!(
            codec(Some("{e06d8026-db46-11cf-b4d1-00805f6cbbea}"), vp90),
            "VP9"
        );
        assert_eq!(codec(Some(""), vp90), "VP9");
        assert_eq!(codec(Some("MP4V"), None), "MPEG-4");
        assert_eq!(codec(None, None), "");
        // 时长、帧率缺失记 0；没有尺寸视为没有视频轨
        let m = video_meta_from_props(&VideoProps {
            duration_100ns: None,
            frame_rate_milli: None,
            ..base
        })
        .unwrap();
        assert_eq!((m.duration_sec, m.fps), (0.0, 0.0));
        assert_eq!(video_meta_from_props(&VideoProps { w: None, ..base }), None);
        assert_eq!(
            video_meta_from_props(&VideoProps { h: Some(0), ..base }),
            None
        );
    }

    #[test]
    fn rotate_rect_identity() {
        let q = rotate_rect(10.0, 40.0, 20.0, 10.0, 0.0, (100.0, 100.0));
        assert_eq!(q, [[10.0, 40.0], [30.0, 40.0], [30.0, 50.0], [10.0, 50.0]]);
        let q = rotate_rect(10.0, 40.0, 20.0, 10.0, 90.0, (100.0, 100.0));
        let want = [[60.0, 10.0], [60.0, 30.0], [50.0, 30.0], [50.0, 10.0]];
        for (a, b) in q.iter().zip(want) {
            assert!(
                (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01,
                "{q:?}"
            );
        }
    }

    #[test]
    fn words_to_line_spans() {
        // 两个中文词紧贴；后接英文词，中间补空格
        let w = |t: &str, x, w| (t.to_string(), x, w);
        let (text, chars, x0, width) = words_to_line(&[
            w("会议", 10.0, 40.0),
            w("改", 50.0, 20.0),
            w("ab", 80.0, 20.0),
        ])
        .unwrap();
        assert_eq!(text, "会议改 ab");
        assert_eq!((x0, width), (10.0, 90.0));
        assert_eq!(chars.len(), 6);
        assert_eq!(chars[0], [0.0, 20.0 / 90.0]);
        assert_eq!(chars[3], [60.0 / 90.0; 2]); // 空格：零宽，贴在“改”末端
        assert_eq!(chars[5][1], 1.0);
    }

    #[test]
    fn words_to_line_skips_empty_lines() {
        assert_eq!(words_to_line(&[]), None);
        assert_eq!(words_to_line(&[(String::new(), 1.0, 2.0)]), None);
    }

    #[test]
    fn bgra_to_png_within_caps_long_edge() {
        // 4 × 2 的红色，alpha 全 0（按不透明处理，缩放后颜色不能变黑）
        let px: Vec<u8> = [0, 0, 255, 0].repeat(8);
        let decode = |png: Vec<u8>| image::load_from_memory(&png).unwrap().to_rgba8();
        let small = decode(bgra_to_png_within(4, 2, &px, 2).unwrap());
        assert_eq!(small.dimensions(), (2, 1));
        assert_eq!(small.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(
            decode(bgra_to_png_within(4, 2, &px, 8).unwrap()).dimensions(),
            (4, 2)
        );
        assert_eq!(
            decode(bgra_to_png_within(4, 2, &px, 4).unwrap()).dimensions(),
            (4, 2)
        );
        assert!(bgra_to_png_within(4, 2, &px[4..], 8).is_none());
    }
}
