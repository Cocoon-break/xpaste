use std::collections::HashSet;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::task::Poll;
use std::thread;
use std::time::Duration;

use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, ProtocolObject};
use objc2::{AllocAnyThread, ClassType, msg_send};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard,
    NSPasteboardItem, NSPasteboardNameDrag, NSPasteboardTypeFileURL, NSPasteboardTypeHTML,
    NSPasteboardTypeString, NSRunningApplication, NSWorkspace,
};
use objc2_av_foundation::{AVAssetImageGenerator, AVAssetTrack, AVMediaTypeVideo, AVURLAsset};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFData, CFPreferencesCopyAppValue, CFPreferencesGetAppBooleanValue,
    CFRetained, CFString, CFType, CGPoint, CGSize, Type,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapInfo, CGBlendMode, CGColorRenderingIntent, CGColorSpace,
    CGContext, CGDataProvider, CGDirectDisplayID, CGDisplayBounds, CGDisplayMirrorsDisplay,
    CGError, CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID,
    CGEventTapLocation, CGEventType, CGGetActiveDisplayList, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGMainDisplayID, CGPreflightScreenCaptureAccess,
    CGRequestScreenCaptureAccess, CGScrollEventUnit, CGWindowListCopyWindowInfo,
    CGWindowListOption, kCGColorSpaceSRGB, kCGNullWindowID,
};
use objc2_core_media::{CMFormatDescription, CMTime};
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{
    NSArray, NSData, NSDictionary, NSFileManager, NSIndexSet, NSLocale, NSNumber,
    NSOperatingSystemVersion, NSPoint, NSProcessInfo, NSRange, NSRect, NSSize, NSString, NSURL,
    ns_string,
};
use objc2_vision::{
    VNBarcodeSymbologyQR, VNDetectBarcodesRequest, VNGenerateForegroundInstanceMaskRequest,
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedTextObservation, VNRequest,
    VNRequestTextRecognitionLevel,
};
use unicode_segmentation::UnicodeSegmentation;
use xpaste_core::{AppInfo, Flavor, Snapshot, VideoMeta};

#[path = "macos_record.rs"]
mod macos_record;
#[path = "macos_stream.rs"]
mod macos_stream;
pub use macos_record::{
    Recorder, file_flavors, files_flavors, microphone_access, request_microphone, start_recording,
    window_number,
};
pub(crate) use macos_stream::start_native_stream;

use crate::{
    Frame, OcrError, OcrLine, OcrText, PIN_TITLE_PREFIX, PackStatus, PasteBlock, PlatformError,
    SysTranslateError, WinRect,
};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    #[cfg(not(feature = "mas"))]
    fn AXIsProcessTrustedWithOptions(options: *const NSDictionary<NSString, NSNumber>) -> u8;
    // 读程序坞的位置和大小；objc2 没有这几个绑定。AXUIElementRef、AXValueRef 都是 CFType
    fn AXUIElementCreateApplication(pid: i32) -> Option<NonNull<CFType>>;
    fn AXUIElementSetMessagingTimeout(element: &CFType, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: &CFType,
        attribute: &CFString,
        value: *mut *const CFType,
    ) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> Option<NonNull<CFType>>;
    fn AXUIElementSetAttributeValue(element: &CFType, name: &CFString, value: &CFType) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(
        element: &CFType,
        name: &CFString,
        param: &CFType,
        value: *mut *const CFType,
    ) -> i32;
    fn AXValueGetValue(value: &CFType, the_type: u32, value_ptr: *mut c_void) -> u8;
}

/// `kAXValueCGPointType`、`kAXValueCGSizeType`
const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;

// HIToolbox（由 Carbon 伞框架导出）：安全输入、当前输入源（M25 规则 14）。TISInputSourceRef 是 CFType
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    static kTISPropertyUnicodeKeyLayoutData: Option<&'static CFString>;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        capacity: u32,
        length: *mut u32,
        chars: *mut u16,
    ) -> i32;
    fn IsSecureEventInputEnabled() -> u8;
    fn TISCopyCurrentKeyboardInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const c_void;
    static kTISPropertyInputSourceType: Option<&'static CFString>;
    static kTISTypeKeyboardInputMode: Option<&'static CFString>;
    static kTISPropertyInputModeID: Option<&'static CFString>;
    static kTISPropertyInputSourceID: Option<&'static CFString>;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceButtonState(state_id: i32, button: u32) -> u8;
    fn CGEventSourceFlagsState(state_id: i32) -> u64;
    fn CGEventSourceSecondsSinceLastEventType(state_id: i32, event_type: u32) -> f64;
    // objc2-core-graphics 的同名封装要开它的 libc 特性，这里直接声明；boolean_t 是 32 位整数
    fn CGDisplayIsAsleep(display: CGDirectDisplayID) -> i32;
}

/// 回调：`code` 0 成功（`out` 为译文），1 缺语言包（`out` 为源语言代码），2 不支持，3 其他失败。
/// 可能在任意线程上调用，`out` 只在回调期间有效。
type TrCallback = extern "C" fn(ctx: *mut c_void, code: i32, out: *const c_char);

// swift/translate.swift 编成的静态库，由 build.rs 链接（M26 规则 7）
unsafe extern "C" {
    fn xp_tr_detect(text: *const c_char, out: *mut c_char, size: usize) -> bool;
    fn xp_tr_pack(source: *const c_char, target: *const c_char) -> i32;
    fn xp_tr_translate(
        text: *const c_char,
        source: *const c_char,
        target: *const c_char,
        ctx: *mut c_void,
        cb: TrCallback,
    );
    fn xp_tr_prepare(
        source: *const c_char,
        target: *const c_char,
        window: *mut c_void,
        ctx: *mut c_void,
        cb: extern "C" fn(ctx: *mut c_void, code: i32),
    );
    fn xp_tr_prepare_cancel(window: usize);
}

// libSystem，总是链接
unsafe extern "C" {
    fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
}

/// `VNRecognizeTextRequestRevision2`（SDK 里标了弃用，值固定）
const TEXT_REVISION_2: usize = 2;

/// `QOS_CLASS_UTILITY`
const QOS_CLASS_UTILITY: u32 = 0x11;

/// `kVK_ANSI_V`
const KEY_V: u16 = 9;
/// `kVK_ANSI_C`
const KEY_C: u16 = 8;

pub const OS: &str = "macos";

pub fn change_count() -> u64 {
    NSPasteboard::generalPasteboard().changeCount() as u64
}

/// 起常驻线程，每 300 ms 比较 `changeCount`，变化时回调新序号。
pub fn watch(on_change: impl Fn(u64) + Send + 'static) {
    let spawned = thread::Builder::new()
        .name("xpaste-clipboard-watch".into())
        .spawn(move || {
            let mut last = autoreleasepool(|_| change_count());
            loop {
                thread::sleep(Duration::from_millis(300));
                autoreleasepool(|_| {
                    let now = change_count();
                    if now != last {
                        last = now;
                        on_change(now);
                    }
                });
            }
        });
    if let Err(e) = spawned {
        log::error!("剪切板监听线程启动失败：{e}");
    }
}

/// `skip_sensitive` 为真时，敏感内容只返回标记、不读取内容；为假时照常读取，仍标记 `sensitive`。
pub fn read_snapshot(skip_sensitive: bool) -> Result<Option<Snapshot>, PlatformError> {
    autoreleasepool(|_| {
        let Some(items) = NSPasteboard::generalPasteboard().pasteboardItems() else {
            return Ok(None);
        };
        if items.is_empty() {
            return Ok(None);
        }
        let source = frontmost_app();
        let sensitive = items.iter().any(|item| {
            item.types()
                .iter()
                .any(|t| crate::decode::is_sensitive_uti(&t.to_string()))
        });
        if sensitive && skip_sensitive {
            return Ok(Some(Snapshot {
                sensitive: true,
                source,
                ..Default::default()
            }));
        }
        let mut snapshot = Snapshot {
            sensitive,
            source,
            ..Default::default()
        };
        let mut seen = HashSet::new();
        for (i, item) in items.iter().enumerate() {
            let types = item.types();
            let names: Vec<String> = types.iter().map(|t| t.to_string()).collect();
            for (uti, format) in types.iter().zip(names.iter().cloned()) {
                // 先按类型名过滤：dataForType 会触发来源应用的延迟渲染
                if crate::decode::should_skip_uti(&format, &names)
                    || !seen.insert((i, format.clone()))
                {
                    continue;
                }
                if let Some(data) = item.dataForType(&uti) {
                    snapshot.flavors.push(Flavor {
                        item: i as u32,
                        format,
                        data: data.to_vec(),
                    });
                }
            }
        }
        let first_string = |uti: &NSString| {
            items
                .iter()
                .find_map(|item| item.stringForType(uti).map(|s| s.to_string()))
        };
        // SAFETY: AppKit 导出的常量，进程内一直有效
        let (text_type, html_type, file_type) = unsafe {
            (
                NSPasteboardTypeString,
                NSPasteboardTypeHTML,
                NSPasteboardTypeFileURL,
            )
        };
        snapshot.text = first_string(text_type).map(|t| crate::decode::normalize_newlines(&t));
        snapshot.html = first_string(html_type);
        snapshot.url_title = first_string(ns_string!("public.url-name"));
        for item in items.iter() {
            let path = item
                .stringForType(file_type)
                .and_then(|s| NSURL::URLWithString(&s))
                .filter(|u| u.isFileURL())
                // 文件引用 URL（file:///.file/id=…）先转成路径 URL
                .and_then(|u| u.filePathURL())
                .and_then(|u| u.path())
                .map(|p| PathBuf::from(p.to_string()));
            if let Some(p) = path
                && !snapshot.file_paths.contains(&p)
            {
                snapshot.file_paths.push(p);
            }
        }
        if snapshot.file_paths.is_empty() {
            snapshot.bitmap = read_bitmap(&snapshot.flavors);
        } else {
            prefer_bitmap_over_unreadable_files(&mut snapshot);
        }
        Ok(Some(snapshot))
    })
}

/// 微信等沙盒应用复制图片时同时给位图和自己容器里的临时文件路径：路径没有权限读，且很快被删掉，
/// 按文件记就预览不了。文件都不可用且有位图时，丢掉路径按位图记（M02 规则 4 补充）。
fn prefer_bitmap_over_unreadable_files(snapshot: &mut Snapshot) {
    // 没有位图就不碰文件：打开 FIFO 会卡住监听线程，打开桌面等目录里的文件可能弹授权框
    let has_bitmap = snapshot
        .flavors
        .iter()
        .any(|f| f.format == "public.png" || f.format == "public.tiff");
    if !has_bitmap || snapshot.file_paths.iter().any(|p| usable_file(p)) {
        return;
    }
    if let Some(bitmap) = read_bitmap(&snapshot.flavors) {
        snapshot.file_paths.clear();
        // 粘贴时不写回已失效的文件引用，目标应用只拿到位图
        snapshot.flavors.retain(|f| f.format != "public.file-url");
        snapshot.bitmap = Some(bitmap);
    }
}

/// 其他应用沙盒容器（`~/Library/Containers/`、`~/Library/Group Containers/`）里的路径不去打开：
/// 读不了，打开还可能弹出“访问其他应用的数据”授权框；即使有完全磁盘访问权限，那也是对方的临时文件，随时会被删掉。
fn usable_file(p: &Path) -> bool {
    let in_container = std::env::var_os("HOME")
        .map(PathBuf::from)
        .is_some_and(|h| {
            p.starts_with(h.join("Library/Containers"))
                || p.starts_with(h.join("Library/Group Containers"))
        });
    !in_container && std::fs::File::open(p).is_ok()
}

/// 已读出的 flavor 中第一个 PNG 原样返回；否则第一个 TIFF 转成 PNG。
fn read_bitmap(flavors: &[Flavor]) -> Option<Vec<u8>> {
    let first = |uti: &str| flavors.iter().find(|f| f.format == uti);
    if let Some(png) = first("public.png") {
        return Some(png.data.clone());
    }
    let tiff = first("public.tiff")?;
    let png = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&tiff.data))
        .and_then(|rep| to_png(&rep));
    if png.is_none() {
        log::debug!("TIFF 转 PNG 失败 bytes={}", tiff.data.len());
    }
    png
}

fn to_png(rep: &NSBitmapImageRep) -> Option<Vec<u8>> {
    // SAFETY: 空字典，类型参数无关
    unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .map(|d| d.to_vec())
}

/// 按 `item` 分组（保持首次出现顺序）写回剪切板，返回写入后的 `changeCount`。
pub fn write(flavors: &[Flavor]) -> Result<u64, PlatformError> {
    if flavors.iter().all(|f| f.format.is_empty()) {
        return Err(PlatformError::Clipboard("没有可写入的格式".into()));
    }
    autoreleasepool(|_| {
        let mut groups: Vec<(u32, Retained<NSPasteboardItem>)> = Vec::new();
        for f in flavors.iter().filter(|f| !f.format.is_empty()) {
            let idx = match groups.iter().position(|(i, _)| *i == f.item) {
                Some(idx) => idx,
                None => {
                    groups.push((f.item, NSPasteboardItem::new()));
                    groups.len() - 1
                }
            };
            groups[idx]
                .1
                .setData_forType(&NSData::with_bytes(&f.data), &NSString::from_str(&f.format));
        }
        let items: Vec<_> = groups
            .into_iter()
            .map(|(_, item)| ProtocolObject::from_retained(item))
            .collect();
        let pb = NSPasteboard::generalPasteboard();
        pb.clearContents();
        if !pb.writeObjects(&NSArray::from_retained_slice(&items)) {
            return Err(PlatformError::Clipboard("writeObjects 失败".into()));
        }
        Ok(change_count())
    })
}

/// 截图写剪切板用的格式：只写 `public.png`。
pub fn png_flavors(png: Vec<u8>) -> Vec<Flavor> {
    vec![Flavor {
        item: 0,
        format: "public.png".into(),
        data: png,
    }]
}

/// 逐块显示器截整屏（主屏在前，镜像屏跳过），像素转成 sRGB。阻塞；2880×1800 实测约 55–75 ms（其中色彩转换约一半），进程内首次约 135 ms。
/// 没有屏幕录制权限时不报错，只截到桌面壁纸和菜单栏，调用方须先查 `screen_capture_granted()`。
/// ponytail: CGDisplayCreateImage 在 macOS 15 SDK 已标记废弃；Apple 真正移除或截图出现异常时换 SCScreenshotManager，平台层签名不变
pub fn freeze_displays() -> Result<Vec<Frame>, PlatformError> {
    let mut ids = [0 as CGDirectDisplayID; 16];
    let mut n = 0u32;
    // SAFETY: 两个输出指针指向本地变量，ids 容量随参数传入
    let e = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) };
    if e != CGError::Success {
        return Err(PlatformError::Capture(format!("取显示器列表失败：{}", e.0)));
    }
    // 第一项即主屏（CGGetActiveDisplayList 的约定）
    ids[..n as usize]
        .iter()
        .filter(|&&id| CGDisplayMirrorsDisplay(id) == 0)
        .map(|&id| freeze_display(id))
        .collect()
}

#[allow(deprecated)] // 见 freeze_displays 的 ponytail 注释
fn freeze_display(id: CGDirectDisplayID) -> Result<Frame, PlatformError> {
    let err = |what: &str| PlatformError::Capture(what.into());
    let bounds = CGDisplayBounds(id);
    let img = objc2_core_graphics::CGDisplayCreateImage(id).ok_or_else(|| err("截屏失败"))?;
    let (w, h) = (CGImage::width(Some(&img)), CGImage::height(Some(&img)));
    let (w32, h32) = match (u32::try_from(w), u32::try_from(h)) {
        (Ok(a), Ok(b)) if a > 0 && b > 0 => (a, b),
        _ => return Err(err("截屏尺寸无效")),
    };
    let rgba = srgb_rgba(&img, w, h).ok_or_else(|| err("像素转换失败"))?;
    let size = (bounds.size.width, bounds.size.height);
    Ok(Frame {
        id,
        origin: (bounds.origin.x, bounds.origin.y),
        size,
        scale: if size.0 > 0.0 { w as f64 / size.0 } else { 1.0 },
        px: (w32, h32),
        rgba,
    })
}

/// 长截图（M23 规则 13）：截屏幕上 `r`（全局点坐标）这块区域，按该屏的物理像素，像素转成 sRGB。
/// `below`：只截这个窗口之下的内容（长截图的边框与提示在它里面，不进截图）。返回宽、高、RGBA。
#[allow(deprecated)] // 同 freeze_displays：CGWindowListCreateImage 在 macOS 14 SDK 起标记废弃，运行时仍可用
pub fn capture_rect(r: WinRect, below: Option<u32>) -> Result<(u32, u32, Vec<u8>), PlatformError> {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGWindowImageOption, CGWindowListCreateImage};
    let err = |what: &str| PlatformError::Capture(what.into());
    let rect = CGRect::new(CGPoint::new(r.x, r.y), CGSize::new(r.w, r.h));
    let (option, id) = match below {
        Some(n) => (CGWindowListOption::OptionOnScreenBelowWindow, n),
        None => (CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID),
    };
    let img = CGWindowListCreateImage(rect, option, id, CGWindowImageOption::BestResolution)
        .ok_or_else(|| err("截屏失败"))?;
    let (w, h) = (CGImage::width(Some(&img)), CGImage::height(Some(&img)));
    let (w32, h32) = match (u32::try_from(w), u32::try_from(h)) {
        (Ok(a), Ok(b)) if a > 0 && b > 0 => (a, b),
        _ => return Err(err("截屏尺寸无效")),
    };
    let rgba = srgb_rgba(&img, w, h).ok_or_else(|| err("像素转换失败"))?;
    Ok((w32, h32, rgba))
}

/// 把图像画进 sRGB、RGBA8 的位图上下文，返回非预乘、行紧密排列的像素。屏幕图带的是显示器的色彩描述
/// （如 P3），前端画布与 PNG 都按 sRGB 解读，不转换的话颜色发灰。任意位深（10 位、HDR）都由 Quartz 转成 8 位。
fn srgb_rgba(img: &CGImage, w: usize, h: usize) -> Option<Vec<u8>> {
    // SAFETY: CoreGraphics 导出的常量，进程内一直有效
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let mut buf = vec![0u8; w.checked_mul(h)?.checked_mul(4)?];
    // SAFETY: buf 正好容纳 h 行 w * 4 字节；上下文在本函数内释放，早于 buf 被移出
    let ctx = unsafe {
        CGBitmapContextCreate(
            buf.as_mut_ptr().cast(),
            w,
            h,
            8,
            w * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0,
        )
    }?;
    // 直接覆盖，不与底色混合
    CGContext::set_blend_mode(Some(&ctx), CGBlendMode::Copy);
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w as f64, h as f64));
    CGContext::draw_image(Some(&ctx), rect, Some(img));
    drop(ctx);
    unpremultiply(&mut buf);
    Some(buf)
}

/// 预乘 RGBA 原地还原成非预乘。屏幕像素都不透明，只有 alpha 不是 255 的像素才计算。
fn unpremultiply(rgba: &mut [u8]) {
    for p in rgba.as_chunks_mut::<4>().0 {
        match p[3] {
            255 => {}
            0 => *p = [0; 4],
            a => {
                let a = u32::from(a);
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
}

/// 屏上窗口外框，由前到后：别的应用只取 layer 0、不透明度大于 0 的普通窗口；本进程只取贴图窗口。
/// 不读其他应用的窗口标题（需要屏幕录制权限，也用不到）。
pub fn window_rects() -> Vec<WinRect> {
    let me = i64::from(std::process::id());
    on_screen_windows(|w| {
        if num(w, "kCGWindowOwnerPID").map(|n| n.longLongValue()) == Some(me) {
            w.objectForKey(ns_string!("kCGWindowName"))
                .and_then(|v| v.downcast::<NSString>().ok())
                .is_some_and(|t| t.to_string().starts_with(PIN_TITLE_PREFIX))
        } else {
            num(w, "kCGWindowLayer").is_some_and(|n| n.longLongValue() == 0)
                && num(w, "kCGWindowAlpha").is_some_and(|n| n.doubleValue() > 0.0)
        }
    })
}

/// 最前面那个应用在屏上、可能是全屏的窗口外框（不透明度大于 0），由前到后。layer 0 以上的都算（放映窗口常在更高的层级）；
/// layer 0 的普通窗口只在这个应用有窗口在全屏空间里时才算：菜单栏自动隐藏时，最大化的窗口也盖满整屏，光看外框分不出来。
/// 读不到 AX 窗口状态时，商店版排除普通窗口，官网版照旧按外框判断。
/// 读不到前台应用、或前台是 xPaste 自己（见 `other_front`）时为空。
pub fn front_app_windows() -> Vec<WinRect> {
    let Some(pid) = autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| a.processIdentifier())
    })
    .and_then(|p| other_front(p, std::process::id())) else {
        return Vec::new();
    };
    let normal = ax_has_fullscreen(pid).unwrap_or(!cfg!(feature = "mas"));
    on_screen_windows(|w| {
        num(w, "kCGWindowOwnerPID").map(|n| n.longLongValue()) == Some(i64::from(pid))
            && num(w, "kCGWindowLayer").is_some_and(|n| {
                let layer = n.longLongValue();
                layer > 0 || (layer == 0 && normal)
            })
            && num(w, "kCGWindowAlpha").is_some_and(|n| n.doubleValue() > 0.0)
    })
}

/// 前台应用不是本进程时才看它（本进程的浮层铺满可用区域，程序坞与菜单栏都自动隐藏时会被当成全屏窗口）
fn other_front(pid: i32, me: u32) -> Option<i32> {
    (i64::from(pid) != i64::from(me)).then_some(pid)
}

/// 这个应用有没有窗口在全屏空间里（`AXFullScreen`）；没有辅助功能权限或读不到窗口列表时为 None。
fn ax_has_fullscreen(pid: i32) -> Option<bool> {
    if !accessibility_trusted() {
        return None;
    }
    // SAFETY: 按 Create 规则返回的引用由 CFRetained 接管
    let app = unsafe { CFRetained::from_raw(AXUIElementCreateApplication(pid)?) };
    ax_timeout(&app);
    let wins = ax_attr(&app, "AXWindows")?.downcast::<CFArray>().ok()?;
    Some((0..wins.count()).any(|i| {
        // SAFETY: 下标在范围内；元素由数组持有，wins 存活期间有效
        let w = unsafe { &*wins.value_at_index(i).cast::<CFType>() };
        ax_timeout(w);
        ax_attr(w, "AXFullScreen")
            .and_then(|v| v.downcast::<CFBoolean>().ok())
            .is_some_and(|b| b.value())
    }))
}

/// 窗口信息字典里的一个数值项
fn num(w: &NSDictionary<NSString, AnyObject>, k: &str) -> Option<Retained<NSNumber>> {
    w.objectForKey(&NSString::from_str(k))
        .and_then(|v| v.downcast::<NSNumber>().ok())
}

/// 屏上（不含桌面）满足 `keep` 的窗口外框，由前到后（全局点，同 `pointer_position`）
fn on_screen_windows(keep: impl Fn(&NSDictionary<NSString, AnyObject>) -> bool) -> Vec<WinRect> {
    with_windows(|list| {
        list.iter()
            .filter(|w| keep(w))
            .filter_map(|w| window_frame(&w))
            .collect()
    })
}

fn window_frame(w: &NSDictionary<NSString, AnyObject>) -> Option<WinRect> {
    let b = w.objectForKey(ns_string!("kCGWindowBounds"))?;
    // SAFETY: kCGWindowBounds 的值是 CGRect 的字典表示（X、Y、Width、Height 为 NSNumber）
    let b: Retained<NSDictionary<NSString, AnyObject>> = unsafe { Retained::cast_unchecked(b) };
    let f = |k: &str| num(&b, k).map(|n| n.doubleValue());
    let r = WinRect {
        x: f("X")?,
        y: f("Y")?,
        w: f("Width")?,
        h: f("Height")?,
    };
    (r.w > 0.0 && r.h > 0.0).then_some(r)
}

fn with_windows<T: Default>(
    read: impl FnOnce(&NSArray<NSDictionary<NSString, AnyObject>>) -> T,
) -> T {
    let option =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(option, kCGNullWindowID) else {
        return T::default();
    };
    autoreleasepool(|_| {
        // SAFETY: CFArray 与 NSArray 免费桥接，元素都是 CFDictionary；list 在闭包内存活
        let list: &NSArray<NSDictionary<NSString, AnyObject>> = unsafe {
            &*(objc2_core_foundation::CFRetained::as_ptr(&list)
                .as_ptr()
                .cast())
        };
        read(list)
    })
}

/// 前台外部应用的粘贴目标，只供比较。浮动窗口与主窗口并存且焦点不明时同时跟踪两个编号。
/// 不读取窗口标题或内容，不激活窗口。
pub fn current_paste_window() -> Option<isize> {
    let pid = external_pid()?;
    let target = with_windows(|list| {
        let target = paste_window(list.iter().filter_map(|w| {
            if num(&w, "kCGWindowOwnerPID")?.intValue() != pid
                || num(&w, "kCGWindowAlpha")?.doubleValue() <= 0.0
            {
                return None;
            }
            Some((
                num(&w, "kCGWindowNumber")?.unsignedIntValue() as isize,
                num(&w, "kCGWindowLayer")?.intValue(),
            ))
        }))?;
        if target >> 32 == 0 || !accessibility_trusted() {
            return Some(target);
        }
        // 工具条和浮动输入框都在浮动层。只在有歧义时向 AX 问焦点窗口的位置。
        let focused = focused_window_frame(pid);
        Some(resolve_pair(target, focused, |id| {
            list.iter().find_map(|w| {
                (num(&w, "kCGWindowNumber")?.unsignedIntValue() == id).then(|| window_frame(&w))?
            })
        }))
    })?;
    (external_pid() == Some(pid)).then_some(target)
}

fn focused_window_frame(pid: i32) -> Option<WinRect> {
    // SAFETY: Create 返回的引用由 CFRetained 接管。只读窗口外框，不访问输入内容。
    let app = unsafe { CFRetained::from_raw(AXUIElementCreateApplication(pid)?) };
    ax_timeout(&app);
    let window = ax_attr(&app, "AXFocusedWindow")?;
    ax_timeout(&window);
    ax_frame(&window)
}

fn resolve_pair(
    pair: isize,
    focused: Option<WinRect>,
    frame: impl Fn(u32) -> Option<WinRect>,
) -> isize {
    let Some(focus) = focused else { return pair };
    let matches = |id| {
        frame(id).is_some_and(|r| {
            (r.x - focus.x).abs() <= 1.0
                && (r.y - focus.y).abs() <= 1.0
                && (r.w - focus.w).abs() <= 1.0
                && (r.h - focus.h).abs() <= 1.0
        })
    };
    let (front, back) = (pair as u32, (pair >> 32) as u32);
    match (matches(front), matches(back)) {
        (true, false) => front as isize,
        (false, true) => back as isize,
        _ => pair,
    }
}

fn paste_window(windows: impl Iterator<Item = (isize, i32)>) -> Option<isize> {
    use objc2_core_graphics::{
        kCGFloatingWindowLevel, kCGModalPanelWindowLevel, kCGNormalWindowLevel,
    };
    // macOS 的窗口编号是 32 位。低位记最前的浮动框，高位记其下的窗口。
    // 浮动框消失或常驻工具条背后的主窗口切换，都必须让发键前的复核失败。
    let mut floating = None;
    for (id, layer) in windows {
        if id == 0 {
            continue;
        }
        if layer == kCGNormalWindowLevel || layer == kCGModalPanelWindowLevel {
            return Some(floating.map_or(id, |front| (id << 32) | front));
        }
        if layer == kCGFloatingWindowLevel && floating.is_none() {
            floating = Some(id);
        }
    }
    floating
}

/// 是否已有屏幕录制权限（只查询，不弹窗）。
pub fn screen_capture_granted() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// 未授权时请求系统授权（无 TCC 记录时弹框），再打开系统设置的“屏幕录制”页，理由同 `request_accessibility`。
/// 须在主线程调用。
pub fn request_screen_capture() {
    if !CGRequestScreenCaptureAccess() {
        open_privacy_pane("Privacy_ScreenCapture");
    }
}

/// macOS 主版本号（如 15）。
pub fn macos_version() -> Option<u32> {
    u32::try_from(
        NSProcessInfo::processInfo()
            .operatingSystemVersion()
            .majorVersion,
    )
    .ok()
}

/// 鼠标主键此刻是否按着（硬件状态，系统拖动窗口期间也准）。贴图据此判断拖动是否结束。
pub fn mouse_button_down() -> bool {
    // kCGEventSourceStateCombinedSessionState = 0，kCGMouseButtonLeft = 0
    // SAFETY: 纯查询，无指针参数
    unsafe { CGEventSourceButtonState(0, 0) != 0 }
}

/// 主显示器睡着了（显示器关了、合盖）：健康管家浮层就算还标着在屏上，也没人看得到（M35 规则 4）
pub fn displays_asleep() -> bool {
    // SAFETY: 纯查询，参数是显示器编号
    unsafe { CGDisplayIsAsleep(CGMainDisplayID()) != 0 }
}

/// 系统键鼠空闲秒数；读不到为 0（当作在电脑前，宁可多提醒）（M35 规则 2）
pub fn idle_seconds() -> u64 {
    // kCGEventSourceStateCombinedSessionState = 0，kCGAnyInputEventType = ~0
    // SAFETY: 纯查询，无指针参数
    let s = unsafe { CGEventSourceSecondsSinceLastEventType(0, u32::MAX) };
    // 负数、NaN 一律当 0；f64 转 u64 向下取整
    if s.is_finite() && s > 0.0 {
        s as u64
    } else {
        0
    }
}

/// 窗口不进截图、录屏、屏幕共享（尽力而为）：`sharingType = NSWindowSharingNone`（M35 规则 11）。
/// `ns_window` 是 NSWindow 指针，空指针什么都不做。必须在主线程调用（AppKit 窗口属性）。
pub fn exclude_from_capture(ns_window: *mut c_void) {
    if ns_window.is_null() {
        return;
    }
    // SAFETY: 调用方保证指针是存活的 NSWindow 且在主线程；NSWindowSharingNone = 0
    unsafe {
        let w = &*(ns_window as *mut AnyObject);
        let _: () = msg_send![w, setSharingType: 0usize];
    }
}

/// 让窗口永远成不了 key / main window（健康管家浮层，M35 规则 12）：点它时键盘留在原来的应用，
/// 不用事后交还（交还要撤下再上屏，会闪一下、打断浇水动画）。鼠标事件照常进 webview（`acceptsFirstMouse`）。
/// 做法：给窗口当前的类（tauri-nspanel 的 RawNSPanel）派生一个子类，覆写 `canBecomeKeyWindow` /
/// `canBecomeMainWindow` 返回 NO，再把窗口换成这个子类。子类按父类名建一次，之后复用。主线程调用。
/// 假定窗口没被 KVO 观察：被观察时它的类是系统动态生成的 NSKVONotifying_*，再换类会把 KVO 弄坏。
pub fn never_key(ns_window: *mut c_void) {
    use objc2::ffi::object_setClass;
    use objc2::runtime::{Bool, ClassBuilder, Sel};
    use objc2::sel;

    extern "C-unwind" fn no(_: &AnyObject, _: Sel) -> Bool {
        Bool::NO
    }

    if ns_window.is_null() {
        return;
    }
    // SAFETY: 调用方保证指针是存活的 NSWindow 且在主线程；子类只加两个不碰实例变量的方法，换类不改对象布局
    unsafe {
        let w = &*(ns_window as *mut AnyObject);
        let parent = w.class();
        const PREFIX: &str = "XPasteNeverKey_";
        let parent_name = parent.name().to_string_lossy();
        if parent_name.starts_with(PREFIX) {
            return;
        }
        let Ok(name) = std::ffi::CString::new(format!("{PREFIX}{parent_name}")) else {
            return;
        };
        let cls = AnyClass::get(&name).or_else(|| {
            let mut b = ClassBuilder::new(&name, parent)?;
            b.add_method(
                sel!(canBecomeKeyWindow),
                no as extern "C-unwind" fn(_, _) -> _,
            );
            b.add_method(
                sel!(canBecomeMainWindow),
                no as extern "C-unwind" fn(_, _) -> _,
            );
            Some(b.register())
        });
        match cls {
            Some(c) => {
                object_setClass(ns_window as *mut AnyObject, c);
            }
            None => log::warn!("浮层设为不拿键盘失败：建不了子类"),
        }
    }
}

/// 拖拽剪切板的 `changeCount`：拖文件、拖文字开始时系统往这块剪切板写内容，按下鼠标后它变了才是真在拖东西。
pub fn drag_count() -> Option<i64> {
    autoreleasepool(|_| {
        // SAFETY: 系统常量，进程内一直有效
        let name = unsafe { NSPasteboardNameDrag };
        Some(NSPasteboard::pasteboardWithName(name).changeCount() as i64)
    })
}

/// 拖拽剪切板里的文字（从浏览器、编辑器拖文字进来时）；没有文字为 None
pub fn drag_text() -> Option<String> {
    autoreleasepool(|_| {
        // SAFETY: 系统常量，进程内一直有效
        let (name, ty) = unsafe { (NSPasteboardNameDrag, NSPasteboardTypeString) };
        NSPasteboard::pasteboardWithName(name)
            .stringForType(ty)
            .map(|s| crate::decode::normalize_newlines(&s.to_string()))
    })
}

/// 系统正在拖动、缩放窗口：macOS 读不到，算不是（按下后拖拽剪切板没变就已经不算在拖东西）
pub fn moving_window() -> bool {
    false
}

/// 应用图标转 PNG：取 64 pt 对应的那档图像（Retina 屏上为 128×128 px），不重新绘制。
pub fn app_icon(app_id: &str) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let ws = NSWorkspace::sharedWorkspace();
        let path = ws
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(app_id))?
            .path()?;
        let image = ws.iconForFile(&path);
        let mut rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(64.0, 64.0));
        // SAFETY: rect 是有效的栈上变量；不传 context 与 hints
        let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
        to_png(&NSBitmapImageRep::initWithCGImage(
            NSBitmapImageRep::alloc(),
            &cg,
        ))
    })
}

fn video_asset(path: &Path) -> Retained<AVURLAsset> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    // SAFETY: 不传选项
    unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) }
}

/// 有限的秒数，否则 0。
fn seconds(t: CMTime) -> f64 {
    // SAFETY: 纯计算
    let s = unsafe { t.seconds() };
    if s.is_finite() { s } else { 0.0 }
}

/// 首条视频轨。同步接口会阻塞，只在补全线程调用。
#[allow(deprecated)] // 异步的 loadTracksWithMediaType 要回调，补全线程本来就可以阻塞
fn first_video_track(asset: &AVURLAsset) -> Option<Retained<AVAssetTrack>> {
    // SAFETY: AVFoundation 导出的常量，进程内一直有效
    let video = unsafe { AVMediaTypeVideo }?;
    // SAFETY: video 是有效的媒体类型
    unsafe { asset.tracksWithMediaType(video) }.firstObject()
}

// PDFKit 没有引入绑定库，按类名取 PDFDocument，只用到三个只读方法
#[link(name = "PDFKit", kind = "framework")]
unsafe extern "C" {}

/// PDF 最多读前这么多页
const PDF_MAX_PAGES: usize = 50;

/// 用系统的 PDFKit 读 PDF 里的文字（各页以换行连接），最多 `max_bytes` 字节、前 `PDF_MAX_PAGES` 页。
/// 打不开、加密未解锁时返回 None。成功读取但没有文字层时返回空字符串。
pub fn pdf_text(path: &Path, max_bytes: usize) -> Option<String> {
    autoreleasepool(|_| {
        let cls = AnyClass::get(c"PDFDocument")?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        // SAFETY: PDFDocument 的 alloc / initWithURL:，url 在调用期间有效；打不开时 init 返回 nil
        let doc: Retained<AnyObject> = unsafe {
            let obj: Allocated<AnyObject> = msg_send![cls, alloc];
            let doc: Option<Retained<AnyObject>> = msg_send![obj, initWithURL: &*url];
            doc?
        };
        // SAFETY: PDFDocument 的 isLocked 为只读 BOOL 属性。
        let locked: bool = unsafe { msg_send![&*doc, isLocked] };
        if locked {
            return None;
        }
        // SAFETY: pageCount 是只读属性（NSUInteger）
        let pages: usize = unsafe { msg_send![&*doc, pageCount] };
        let mut out = String::new();
        for i in 0..pages.min(PDF_MAX_PAGES) {
            if out.len() >= max_bytes {
                break;
            }
            // SAFETY: i 小于 pageCount；pageAtIndex: 返回 PDFPage 或 nil，string 返回 NSString 或 nil
            let text: Option<Retained<NSString>> = unsafe {
                let page: Option<Retained<AnyObject>> = msg_send![&*doc, pageAtIndex: i];
                let page = page?;
                msg_send![&*page, string]
            };
            if let Some(t) = text {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&t.to_string());
            }
        }
        let mut end = max_bytes.min(out.len());
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
        Some(out.trim().to_string())
    })
}

/// 读时长、方向校正后的分辨率、帧率与编码。无视频轨或 AVFoundation 打不开（如 mkv）时返回 None。
pub fn video_meta(path: &Path) -> Option<VideoMeta> {
    autoreleasepool(|_| {
        let asset = video_asset(path);
        let track = first_video_track(&asset)?;
        // SAFETY: 以下都是只读属性
        let (size, t, fps, formats) = unsafe {
            (
                track.naturalSize(),
                track.preferredTransform(),
                track.nominalFrameRate(),
                track.formatDescriptions(),
            )
        };
        let (w, h) = oriented_size(size.width, size.height, t.a, t.b);
        let codec = formats.firstObject().map_or_else(String::new, |f| {
            let f: *const AnyObject = &*f;
            // SAFETY: formatDescriptions 的元素都是 CMFormatDescriptionRef（CF 对象与 Objective-C 对象免费桥接）
            let sub = unsafe { (*f.cast::<CMFormatDescription>()).media_sub_type() };
            crate::codec_label(&String::from_utf8_lossy(&sub.to_be_bytes()))
        });
        Some(VideoMeta {
            // SAFETY: 只读属性
            duration_sec: seconds(unsafe { asset.duration() }),
            w,
            h,
            fps: round_fps(fps),
            codec,
        })
    })
}

/// 封面：第 min(1 s, 时长 × 10%) 处的一帧，按拍摄方向转正，长边不超过 `max_px`，PNG。
pub fn video_poster(path: &Path, max_px: u32) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let asset = video_asset(path);
        // SAFETY: 以下调用参数都是有效值；actual_time 传 null
        let cg = unsafe {
            let at = (seconds(asset.duration()) * 0.1).min(1.0);
            let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
            generator.setAppliesPreferredTrackTransform(true);
            generator.setMaximumSize(NSSize::new(f64::from(max_px), f64::from(max_px)));
            #[allow(deprecated)] // 异步接口要回调，补全线程本来就可以阻塞
            generator.copyCGImageAtTime_actualTime_error(
                CMTime::with_seconds(at, 600),
                std::ptr::null_mut(),
            )
        }
        .ok()?;
        to_png(&NSBitmapImageRep::initWithCGImage(
            NSBitmapImageRep::alloc(),
            &cg,
        ))
    })
}

/// 方向校正：`preferredTransform` 的 `|b| > |a|` 视为四分之一转（90° / 270°），交换宽高。
fn oriented_size(w: f64, h: f64, a: f64, b: f64) -> (u32, u32) {
    let (w, h) = if b.abs() > a.abs() { (h, w) } else { (w, h) };
    (w.abs().round() as u32, h.abs().round() as u32)
}

/// 可变帧率等情况下 `nominalFrameRate` 可能为 0 或非有限，记 0（界面不显示）；否则保留两位小数。
fn round_fps(f: f32) -> f64 {
    if !f.is_finite() || f <= 0.0 {
        return 0.0;
    }
    (f64::from(f) * 100.0).round() / 100.0
}

/// Vision 文字识别 macOS 10.15 起恒有。
pub fn ocr_available() -> bool {
    true
}

fn text_request() -> Retained<VNRecognizeTextRequest> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(true);
    // 固定第 2 版模型（macOS 11+，含简繁中英）：默认的第 3 版在 macOS 27.0.1（M1）上首次识别要 30 s 以上，
    // 之后同进程内每次都报 e5rt 错误；不支持第 2 版的旧系统用默认版本
    // SAFETY: 无参数的类方法，返回 NSIndexSet
    let revisions: Retained<NSIndexSet> =
        unsafe { msg_send![VNRecognizeTextRequest::class(), supportedRevisions] };
    if revisions.containsIndex(TEXT_REVISION_2) {
        // SAFETY: 系统声明支持的版本号
        unsafe { request.setRevision(TEXT_REVISION_2) };
    }
    request
}

fn allowed_ocr_code(code: &str) -> bool {
    matches!(
        code,
        "en-US" | "en-GB" | "zh-Hans" | "zh-Hant" | "ja-JP" | "ko-KR" | "en" | "ja" | "ko"
    )
}

pub(super) fn supported_ocr() -> Vec<String> {
    autoreleasepool(|_| {
        let request = text_request();
        // SAFETY: 只读查询，必须在设定模型版本和精度之后。
        unsafe { request.supportedRecognitionLanguagesAndReturnError() }
            .map(|langs| {
                langs
                    .iter()
                    .map(|s| s.to_string())
                    .filter(|s| allowed_ocr_code(s))
                    .collect()
            })
            .unwrap_or_default()
    })
}

pub(super) fn preferred_languages() -> Vec<String> {
    autoreleasepool(|_| {
        NSLocale::preferredLanguages()
            .iter()
            .map(|s| s.to_string())
            .collect()
    })
}

// Vision 第 2 版把英文排在第一位时会把“预算 Budget”读成“ІЛ# Budget”。
// 补读中文，仅替换位置相同且读出汉字的行。整条观察一起换，逐字框仍对应原文。
type TextRow = Retained<VNRecognizedTextObservation>;

fn restore_chinese(rows: &mut Vec<TextRow>, chinese: Vec<TextRow>) {
    // SAFETY: 只读 Vision 返回的归一化坐标。
    let rect = |row: &TextRow| unsafe { row.boundingBox() };
    for row in chinese {
        let Some(candidate) = row.topCandidates(1).firstObject() else {
            continue;
        };
        if !candidate
            .string()
            .to_string()
            .chars()
            .any(|c| matches!(c, '\u{3400}'..='\u{9fff}'))
        {
            continue;
        }
        let r = rect(&row);
        let overlaps =
            |a: f64, w: f64, b: f64, h: f64| (a + w).min(b + h) - a.max(b) > w.min(h) * 0.5;
        if let Some(i) = rows.iter().position(|original| {
            let b = rect(original);
            overlaps(r.origin.x, r.size.width, b.origin.x, b.size.width)
                && overlaps(r.origin.y, r.size.height, b.origin.y, b.size.height)
        }) {
            rows[i] = row;
        } else {
            let at = rows
                .iter()
                .position(|original| rect(original).origin.y < r.origin.y)
                .unwrap_or(rows.len());
            rows.insert(at, row);
        }
    }
}

/// 建好 Vision 文字识别请求并执行，识别完把请求交给 `read` 取结果。
/// accurate、语言校正、任务的语言快照；固定第 2 版模型。阻塞，只在工作线程调用。
fn run_text_request<T>(
    img: &image::RgbaImage,
    codes: &[String],
    read: impl FnOnce(&[TextRow]) -> T,
) -> Result<T, OcrError> {
    let engine = |what: &str| OcrError::Engine(what.into());
    autoreleasepool(|_| {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(img.as_raw())))
            .ok_or_else(|| engine("CGDataProvider 创建失败"))?;
        let space = CGColorSpace::new_device_rgb().ok_or_else(|| engine("色彩空间创建失败"))?;
        // SAFETY: 尺寸与 RGBA8 缓冲一致；decode 传 null
        let cg = unsafe {
            CGImage::new(
                w,
                h,
                8,
                32,
                w * 4,
                Some(&space),
                CGBitmapInfo(CGImageAlphaInfo::Last.0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
        .ok_or_else(|| engine("CGImage 创建失败"))?;
        // SAFETY: 空选项字典
        let handler = unsafe {
            VNImageRequestHandler::initWithCGImage_options(
                VNImageRequestHandler::alloc(),
                &cg,
                &NSDictionary::new(),
            )
        };
        let recognize = |order: &[String]| -> Result<Vec<TextRow>, OcrError> {
            let request = text_request();
            if !order.is_empty() {
                let langs: Vec<_> = order.iter().map(|s| NSString::from_str(s)).collect();
                request.setRecognitionLanguages(&NSArray::from_retained_slice(&langs));
            }
            let base: &VNRequest = &request;
            handler
                .performRequests_error(&NSArray::from_slice(&[base]))
                .map_err(|e| OcrError::Engine(e.localizedDescription().to_string()))?;
            Ok(request
                .results()
                .map(|obs| obs.iter().collect())
                .unwrap_or_default())
        };
        let mut rows = recognize(codes)?;
        if codes.first().is_some_and(|s| s.starts_with("en"))
            && let Some(pos) = codes.iter().position(|s| s.starts_with("zh-"))
        {
            let mut chinese = codes.to_vec();
            chinese[..=pos].rotate_right(1);
            // 补读失败不丢弃已成功的英文结果。
            if let Ok(other) = recognize(&chinese) {
                restore_chinese(&mut rows, other);
            }
        }
        Ok(read(&rows))
    })
}

/// 文字识别子进程的命令行参数（M22 规则 16），后接模式 `text` | `lines` 、长边上限与可选的语言代码：
/// 应用的 `main` 见到它就只跑 `ocr_child_main`，不起界面、日志、数据库。
pub const OCR_CHILD_ARG: &str = "--xpaste-ocr";

/// 文字识别子进程本体（M22 规则 16）：`args` 为 `OCR_CHILD_ARG` 之后的模式、长边上限及可选的语言代码；从 `input` 读图，
/// 在本进程识别（不走兜底，不会再起子进程），结果的 JSON 写到 `output`：`text` 为 `Option<OcrText>`，
/// `lines` 为 `Option<Vec<OcrLine>>`，外面再包一层 `Result`：成功为 `{"Ok":…}`，图解不开为 `{"Err":"decode"}`
/// （父进程据此还原成解码失败，不当引擎错误）。参数不对、引擎报错返回错误，不写输出。
/// 输入不另设上限：只有本程序会启动它，调用方已各自限过大小（规则 6、改字的像素上限、屏幕尺寸）。
/// 参数与结果的 JSON 跨版本要保持兼容（只加字段）：`brew upgrade` 换掉程序后，没重启的旧进程会拿新版当子进程。
pub fn ocr_child(
    args: &[String],
    input: &mut impl std::io::Read,
    output: &mut impl std::io::Write,
) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    let bad = || Error::from(ErrorKind::InvalidData);
    let [mode, side, codes @ ..] = args else {
        return Err(bad());
    };
    if codes.len() > 5 || !codes.iter().all(|code| allowed_ocr_code(code)) {
        return Err(bad());
    }
    let side: u32 = side.parse().map_err(|_| bad())?;
    let mut png = Vec::new();
    input.read_to_end(&mut png)?;
    fn write<T: serde::Serialize>(
        out: &mut impl std::io::Write,
        r: Result<T, OcrError>,
    ) -> std::io::Result<()> {
        let r = match r {
            Ok(v) => Ok(v),
            Err(OcrError::Decode) => Err("decode"),
            Err(e) => return Err(Error::other(format!("{e:?}"))),
        };
        serde_json::to_writer(&mut *out, &r)?;
        out.flush()
    }
    match mode.as_str() {
        "text" => write(output, ocr_png_bytes_local(&png, side, codes)),
        "lines" => write(output, ocr_lines_local(&png, side, codes)),
        _ => Err(bad()),
    }
}

/// 文字识别子进程入口（`OCR_CHILD_ARG`）：标准输入读图、标准输出写结果，返回进程退出码（成功 0，失败 2）。
pub fn ocr_child_main() -> i32 {
    let args: Vec<String> = std::env::args().skip(2).collect();
    match ocr_child(
        &args,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
    ) {
        Ok(()) => 0,
        Err(_) => 2,
    }
}

/// 本进程的 Vision 文字识别已失效（M22 规则 16）：系统清理磁盘缓存删掉了编译好的模型，
/// 已加载过模型的进程此后每次都报 e5rt 错误（`CRImageReaderError error 1`），进程内恢复不了。
static LOCAL_BROKEN: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// 本线程降过优先级（`lower_thread_priority`）：后台识别与截图预加载，没人等着
    static BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 文字识别子进程限时（含启动与加载模型；M22 规则 12 实测首次最长约 13 秒），只防卡死（M22 规则 16）：
/// 后台线程 60 秒；有人等着的（截图识字、改字）20 秒，免得卡住时一直转圈
fn child_timeout() -> std::time::Duration {
    let secs = if BACKGROUND.get() { 60 } else { 20 };
    std::time::Duration::from_secs(secs)
}
/// 文字识别子进程输出最多收多少字节
const OCR_CHILD_MAX_OUTPUT: u64 = 4 << 20;

/// 兜底决策（M22 规则 16）：`broken` 已设时只调 `child`；否则先调 `local`，报引擎错误时调 `child`，
/// 子进程成功则认定本进程失效（第一次时记日志）并返回子进程结果，子进程也失败则返回本进程原错误
/// （多半是图本身的问题，不认定失效）。解码失败、超时不起子进程。
fn with_fallback<T>(
    broken: &AtomicBool,
    local: impl FnOnce() -> Result<T, OcrError>,
    child: impl FnOnce() -> Result<T, OcrError>,
) -> Result<T, OcrError> {
    if broken.load(Ordering::Relaxed) {
        return child();
    }
    match local() {
        Err(e @ OcrError::Engine(_)) => match child() {
            Ok(r) => {
                if !broken.swap(true, Ordering::Relaxed) {
                    log::warn!("ocr 本进程识别失效，改走子进程");
                }
                Ok(r)
            }
            Err(_) => Err(e),
        },
        r => r,
    }
}

/// 以 `OCR_CHILD_ARG` 启动本程序识别 `png`（M22 规则 16）：子进程失败、超时或输出不对都是引擎错误。
/// 截图预加载（`shot.rs` 用小图调 `ocr_png_bytes`）在本进程失效后也会走到这里，空跑一次子进程，无害。
fn ocr_in_child<T: serde::de::DeserializeOwned>(
    mode: &str,
    png: &[u8],
    max_side_px: u32,
    codes: &[String],
) -> Result<T, OcrError> {
    let err = || OcrError::Engine("ocr child".into());
    let exe = std::env::current_exe().map_err(|e| {
        log::warn!("ocr 子进程找不到本程序：{:?}", e.kind());
        err()
    })?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args([OCR_CHILD_ARG, mode, &max_side_px.to_string()])
        .args(codes);
    let out = crate::run_child(
        cmd,
        png.to_vec(),
        child_timeout(),
        OCR_CHILD_MAX_OUTPUT,
        "ocr 子进程",
    )
    .ok_or_else(err)?;
    from_child(&out)
}

/// 子进程输出（`ocr_child` 写的 JSON）还原成识别结果：`decode` 还原成解码失败，其余都是引擎错误（M22 规则 16）
fn from_child<T: serde::de::DeserializeOwned>(out: &[u8]) -> Result<T, OcrError> {
    match serde_json::from_slice::<Result<T, String>>(out) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) if e == "decode" => Err(OcrError::Decode),
        _ => {
            log::warn!("ocr 子进程输出不对：{} 字节", out.len());
            Err(OcrError::Engine("ocr child".into()))
        }
    }
}

/// Vision 文字识别。`png` 为图片文件字节（按内容识别格式）。本进程识别失效时改由子进程识别（M22 规则 16）。
/// 阻塞，只在工作线程调用。
pub fn ocr_png_bytes(png: &[u8], max_side_px: u32) -> Result<Option<OcrText>, OcrError> {
    crate::OcrLanguages::new("auto").text(png, max_side_px)
}

pub(super) fn ocr_text_with(
    png: &[u8],
    max_side_px: u32,
    codes: &[String],
) -> Result<Option<OcrText>, OcrError> {
    with_fallback(
        &LOCAL_BROKEN,
        || ocr_png_bytes_local(png, max_side_px, codes),
        || ocr_in_child("text", png, max_side_px, codes),
    )
}

/// 带四角与逐字位置的识别，见 `ocr_lines_local`。本进程识别失效时改由子进程识别（M22 规则 16）。
/// 阻塞，只在工作线程调用。
pub fn ocr_lines(png: &[u8], max_side_px: u32) -> Result<Option<Vec<OcrLine>>, OcrError> {
    crate::OcrLanguages::new("auto").lines(png, max_side_px)
}

pub(super) fn ocr_lines_with(
    png: &[u8],
    max_side_px: u32,
    codes: &[String],
) -> Result<Option<Vec<OcrLine>>, OcrError> {
    with_fallback(
        &LOCAL_BROKEN,
        || ocr_lines_local(png, max_side_px, codes),
        || ocr_in_child("lines", png, max_side_px, codes),
    )
}

/// 在本进程用 Vision 识别文字。`png` 为图片文件字节（按内容识别格式）。阻塞，只在工作线程调用。
pub(crate) fn ocr_png_bytes_local(
    png: &[u8],
    max_side_px: u32,
    codes: &[String],
) -> Result<Option<OcrText>, OcrError> {
    let img = crate::load_rgba(png, max_side_px)?;
    let lines = run_text_request(&img, codes, |obs| {
        obs.iter()
            .filter_map(|o| o.topCandidates(1).firstObject())
            .map(|t| (t.string().to_string(), t.confidence()))
            .collect()
    })?;
    Ok(Some(crate::ocr_text(lines)))
}

/// 在本进程识别，带四角与逐字位置。Vision 坐标是 0–1、y 朝上：翻转后乘原图尺寸（识别用的放大图只影响精度）。
/// 阻塞，只在工作线程调用。
pub(crate) fn ocr_lines_local(
    png: &[u8],
    max_side_px: u32,
    codes: &[String],
) -> Result<Option<Vec<OcrLine>>, OcrError> {
    let (img, (ow, oh)) = crate::load_scaled(png, max_side_px)?;
    let px = |p: NSPoint| [p.x as f32 * ow as f32, (1.0 - p.y as f32) * oh as f32];
    let lines = run_text_request(&img, codes, |obs| {
        obs.iter()
            .filter_map(|o| {
                let cand = o.topCandidates(1).firstObject()?;
                // SAFETY: 只读属性
                let quad =
                    unsafe { [o.topLeft(), o.topRight(), o.bottomRight(), o.bottomLeft()] }.map(px);
                let text = cand.string().to_string();
                let (a, d) = (quad[0], [quad[1][0] - quad[0][0], quad[1][1] - quad[0][1]]);
                let len2 = (d[0] * d[0] + d[1] * d[1]).max(f32::EPSILON);
                let t = |p: [f32; 2]| {
                    (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
                };
                // 每个字位簇取 boundingBoxForRange（UTF-16 范围）四角在行方向上的投影
                let mut at = 0;
                // 任何一个字取不到框就整行不给 chars（空）
                let mut chars = text
                    .graphemes(true)
                    .map(|g| {
                        let n = g.encode_utf16().count();
                        // SAFETY: 范围在候选字符串内
                        let b =
                            unsafe { cand.boundingBoxForRange_error(NSRange::new(at, n)) }.ok()?;
                        at += n;
                        // SAFETY: 只读属性
                        let ts =
                            unsafe { [b.topLeft(), b.topRight(), b.bottomRight(), b.bottomLeft()] }
                                .map(|p| t(px(p)));
                        Some([
                            ts.iter().copied().fold(1.0, f32::min),
                            ts.iter().copied().fold(0.0, f32::max),
                        ])
                    })
                    .collect::<Option<Vec<_>>>()
                    .unwrap_or_default();
                crate::fill_blank_chars(&mut chars);
                Some(OcrLine {
                    text,
                    quad,
                    confidence: cand.confidence(),
                    chars,
                })
            })
            .collect()
    })?;
    Ok(Some(lines))
}

/// 前景分割（`VNGenerateForegroundInstanceMaskRequest`）要 macOS 14。
pub fn foreground_supported() -> bool {
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
        majorVersion: 14,
        minorVersion: 0,
        patchVersion: 0,
    })
}

/// 抠主体：返回与输入同尺寸的 RGBA，背景 alpha=0，主体 alpha 取自 Vision 的软边掩码。
/// 系统低于 14、解码失败、没抠到主体都返回 `None`。阻塞，只在工作线程调用。
pub fn foreground_cutout(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if !foreground_supported() {
        return None;
    }
    let mut img = crate::load_rgba(png, u32::MAX).ok()?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let alpha = autoreleasepool(|_| {
        let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(img.as_raw())))?;
        let space = CGColorSpace::new_device_rgb()?;
        // SAFETY: 尺寸与 RGBA8 缓冲一致；decode 传 null
        let cg = unsafe {
            CGImage::new(
                w,
                h,
                8,
                32,
                w * 4,
                Some(&space),
                CGBitmapInfo(CGImageAlphaInfo::Last.0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }?;
        // SAFETY: 空选项字典
        let handler = unsafe {
            VNImageRequestHandler::initWithCGImage_options(
                VNImageRequestHandler::alloc(),
                &cg,
                &NSDictionary::new(),
            )
        };
        // SAFETY: 无参数构造
        let request = unsafe { VNGenerateForegroundInstanceMaskRequest::new() };
        let base: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[base]))
            .ok()?;
        // SAFETY: 请求已 perform，只读结果
        let obs = unsafe { request.results() }?.firstObject()?;
        // SAFETY: obs 来自本次请求；allInstances 不含背景，空集合时直接返回 None
        let all = unsafe { obs.allInstances() };
        if all.count() == 0 {
            return None;
        }
        // 与原图同分辨率的 OneComponent32Float 掩码，值域 0..1
        // SAFETY: handler 就是产生 obs 的那个
        let buf = unsafe {
            obs.generateScaledMaskForImageForInstances_fromRequestHandler_error(&all, &handler)
        }
        .ok()?;
        // SAFETY: 加锁后按 bytesPerRow 读 w×h 个 f32，读完解锁；尺寸先校验
        unsafe {
            if CVPixelBufferGetWidth(&buf) != w || CVPixelBufferGetHeight(&buf) != h {
                return None;
            }
            CVPixelBufferLockBaseAddress(&buf, CVPixelBufferLockFlags::ReadOnly);
            let base = CVPixelBufferGetBaseAddress(&buf).cast::<u8>();
            let stride = CVPixelBufferGetBytesPerRow(&buf);
            let out = (!base.is_null()).then(|| {
                let mut a = Vec::with_capacity(w * h);
                for y in 0..h {
                    let row = base.add(y * stride).cast::<f32>();
                    a.extend((0..w).map(|x| {
                        (row.add(x).read_unaligned().clamp(0.0, 1.0) * 255.0).round() as u8
                    }));
                }
                a
            });
            CVPixelBufferUnlockBaseAddress(&buf, CVPixelBufferLockFlags::ReadOnly);
            out
        }
    })?;
    if alpha.iter().all(|&a| a == 0) {
        return None;
    }
    for (px, a) in img.pixels_mut().zip(alpha) {
        px.0[3] = a;
    }
    Some((w as u32, h as u32, img.into_raw()))
}

/// Vision `VNDetectBarcodesRequest`（只认 QR）。`boundingBox` 是左下原点的比例，这里换成左上原点。
/// 阻塞，只在工作线程调用；返回的码未排序（M22）。
pub fn detect_qr_rgba(img: &image::RgbaImage) -> Result<Vec<xpaste_core::QrCode>, OcrError> {
    let engine = |what: &str| OcrError::Engine(what.into());
    autoreleasepool(|_| {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(img.as_raw())))
            .ok_or_else(|| engine("CGDataProvider 创建失败"))?;
        let space = CGColorSpace::new_device_rgb().ok_or_else(|| engine("色彩空间创建失败"))?;
        // SAFETY: 尺寸与 RGBA8 缓冲一致；decode 传 null
        let cg = unsafe {
            CGImage::new(
                w,
                h,
                8,
                32,
                w * 4,
                Some(&space),
                CGBitmapInfo(CGImageAlphaInfo::Last.0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
        .ok_or_else(|| engine("CGImage 创建失败"))?;
        // SAFETY: 空选项字典
        let handler = unsafe {
            VNImageRequestHandler::initWithCGImage_options(
                VNImageRequestHandler::alloc(),
                &cg,
                &NSDictionary::new(),
            )
        };
        // SAFETY: 无参数构造
        let request = unsafe { VNDetectBarcodesRequest::new() };
        // SAFETY: 系统导出的 QR 符号常量
        if let Some(qr) = unsafe { VNBarcodeSymbologyQR } {
            // SAFETY: 数组元素类型与 setter 一致
            unsafe { request.setSymbologies(&NSArray::from_slice(&[qr])) };
        }
        let base: &VNRequest = &request;
        handler
            .performRequests_error(&NSArray::from_slice(&[base]))
            .map_err(|e| OcrError::Engine(e.localizedDescription().to_string()))?;
        // SAFETY: 只读属性，元素类型由系统保证
        let codes = unsafe { request.results() }
            .map(|obs| {
                obs.iter()
                    .filter_map(|o| {
                        // SAFETY: 只读属性
                        let text = unsafe { o.payloadStringValue() }?.to_string();
                        let b = unsafe { o.boundingBox() };
                        Some(xpaste_core::QrCode {
                            text,
                            x: b.origin.x as f32,
                            y: (1.0 - b.origin.y - b.size.height) as f32,
                            w: b.size.width as f32,
                            h: b.size.height as f32,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(codes)
    })
}

/// 系统翻译（`TranslationSession(installedSource:target:)`）需要 macOS 26（M26 规则 7）。
pub fn translate_supported() -> bool {
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
        majorVersion: 26,
        minorVersion: 0,
        patchVersion: 0,
    })
}

pub fn translate_detect(text: &str) -> Option<String> {
    let text = CString::new(text).ok()?;
    let mut buf = [0; 64];
    // SAFETY: 同步写入给定长度的缓冲区；成功时为 NUL 结尾的 UTF-8。
    unsafe {
        xp_tr_detect(text.as_ptr(), buf.as_mut_ptr(), buf.len())
            .then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }
}

/// 实际语言对的语言包状态。阻塞（本机查询，很快）。
/// Translation 框架要靠主队列回调：只在工作线程调用，且主线程在跑事件循环；在主线程上调用会等 10 秒后返回 `Unsupported`。
pub fn translate_pack(source: &str, target: &str) -> PackStatus {
    let Ok(source) = CString::new(source) else {
        return PackStatus::Unsupported;
    };
    let Ok(target) = CString::new(target) else {
        return PackStatus::Unsupported;
    };
    if !translate_supported() {
        return PackStatus::Unsupported;
    }
    // SAFETY: 以 NUL 结尾的字符串，调用期间有效
    match unsafe { xp_tr_pack(source.as_ptr(), target.as_ptr()) } {
        0 => PackStatus::Installed,
        1 => PackStatus::Download,
        _ => PackStatus::Unsupported,
    }
}

/// 系统翻译超时（M26 规则 10）
const TRANSLATE_TIMEOUT: Duration = Duration::from_secs(30);

type TrSender = mpsc::Sender<Result<String, SysTranslateError>>;

extern "C" fn on_translated(ctx: *mut c_void, code: i32, out: *const c_char) {
    // SAFETY: ctx 是 translate_text 里 Box::into_raw 的发送端，Swift 侧恰好回调一次，这里收回所有权
    let tx = unsafe { Box::from_raw(ctx.cast::<TrSender>()) };
    // SAFETY: out 非空时为回调期间有效的 C 字符串
    let s = || {
        unsafe { CStr::from_ptr(out) }
            .to_string_lossy()
            .into_owned()
    };
    let r = match code {
        0 if !out.is_null() => Ok(s()),
        1 if !out.is_null() => Err(SysTranslateError::NotInstalled { source: s() }),
        2 => Err(SysTranslateError::Unsupported),
        _ => Err(SysTranslateError::Failed),
    };
    // 已超时则接收端已丢弃，send 失败忽略
    let _ = tx.send(r);
}

/// 用系统翻译把 `text` 译成 `target`；`source` 为空串时源语言由系统识别。阻塞，最多 30 秒。
/// 同 `translate_pack`，只在工作线程调用且主线程在跑事件循环，否则只会等到 `Timeout`。
pub fn translate_text(text: &str, source: &str, target: &str) -> Result<String, SysTranslateError> {
    if !translate_supported() {
        return Err(SysTranslateError::OsTooOld);
    }
    let (Ok(text), Ok(source), Ok(target)) = (
        CString::new(text),
        CString::new(source),
        CString::new(target),
    ) else {
        return Err(SysTranslateError::Failed);
    };
    let (tx, rx) = mpsc::channel();
    let ctx = Box::into_raw(Box::new(tx)).cast::<c_void>();
    // SAFETY: 字符串在调用期间有效（Swift 侧同步复制）；ctx 由 on_translated 收回
    unsafe {
        xp_tr_translate(
            text.as_ptr(),
            source.as_ptr(),
            target.as_ptr(),
            ctx,
            on_translated,
        )
    };
    rx.recv_timeout(TRANSLATE_TIMEOUT)
        .unwrap_or(Err(SysTranslateError::Timeout))
}

extern "C" fn on_prepared(ctx: *mut c_void, code: i32) {
    // SAFETY: ctx 是 translate_prepare 里 Box::into_raw 的发送端，Swift 侧恰好回调一次，这里收回所有权
    let tx = unsafe { Box::from_raw(ctx.cast::<mpsc::Sender<i32>>()) };
    let _ = tx.send(code);
}

/// 弹出系统“下载翻译语言”确认，等用户选择及下载结束（M26 规则 17）。
/// `window` 是正在显示的 xPaste 窗口的 `NSWindow` 指针：确认框靠挂进它的 SwiftUI 视图弹出，隐藏窗口弹不出来。
/// 阻塞、不设超时（下载时长由系统决定）；视图在主队列上挂，所以**只在工作线程调用**，且主线程在跑事件循环。
/// 返回下载后的状态：装好了为 `Installed`，取消为 `Download`；确认框弹不出来为 `Err(Failed)`。
///
/// # Safety
/// `window` 为空或是有效的 `NSWindow` 指针，且在本函数返回前窗口不被释放。
pub unsafe fn translate_prepare(
    source: &str,
    target: &str,
    window: *mut c_void,
) -> Result<PackStatus, SysTranslateError> {
    if !translate_supported() {
        return Err(SysTranslateError::OsTooOld);
    }
    let (Ok(source), Ok(target)) = (CString::new(source), CString::new(target)) else {
        return Err(SysTranslateError::Failed);
    };
    let (tx, rx) = mpsc::channel::<i32>();
    let ctx = Box::into_raw(Box::new(tx)).cast::<c_void>();
    // SAFETY: 字符串在调用期间有效（Swift 侧同步复制）；window 见函数的 Safety；ctx 由 on_prepared 收回
    unsafe { xp_tr_prepare(source.as_ptr(), target.as_ptr(), window, ctx, on_prepared) };
    prepare_status(rx.recv().ok())
}

/// Swift 回调码 → 结果：0 装好了；1 用户取消、仍未下载或窗口隐藏时被取消；2 或收不到回调为失败。
fn prepare_status(code: Option<i32>) -> Result<PackStatus, SysTranslateError> {
    match code {
        Some(0) => Ok(PackStatus::Installed),
        Some(1) => Ok(PackStatus::Download),
        _ => Err(SysTranslateError::Failed),
    }
}

/// 隐藏窗口前调用（M26 规则 17）：`window`（`NSWindow` 指针的数值）里有进行中的 `translate_prepare` 时取消它，
/// 那边按用户取消返回 `Download`。隐藏的窗口里确认框不弹也不返回，不取消就会一直等。只比较数值、不解引用；
/// 任意线程可调，没有进行中的下载时什么都不做。
pub fn translate_prepare_cancel(window: usize) {
    if translate_supported() {
        // SAFETY: 只传一个整数，Swift 侧派到主队列处理
        unsafe { xp_tr_prepare_cancel(window) };
    }
}

/// 同一时刻生成两个占位符，避免跨午夜时日期和时间不一致。
#[cfg(feature = "mas")]
pub fn local_date_time(timestamp: f64) -> (String, String) {
    use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle as Style};
    autoreleasepool(|_| {
        let date = NSDate::dateWithTimeIntervalSince1970(timestamp);
        let format = |d, t| {
            NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(&date, d, t).to_string()
        };
        (
            format(Style::ShortStyle, Style::NoStyle),
            format(Style::NoStyle, Style::ShortStyle),
        )
    })
}

/// 每次取当前地区与用户的小时制覆盖值，不从界面语言推断。
#[cfg(feature = "mas")]
pub fn system_locale() -> (Vec<String>, String, bool) {
    autoreleasepool(|_| {
        let preferred = preferred_languages();
        let locale = NSLocale::currentLocale();
        let region = locale.localeIdentifier().to_string();
        let hour12 = objc2_foundation::NSDateFormatter::dateFormatFromTemplate_options_locale(
            &NSString::from_str("j"),
            0,
            Some(&locale),
        )
        .is_some_and(|s| s.to_string().contains(['h', 'K']));
        (preferred, region, hour12)
    })
}

/// 商店版菜单跟随 macOS 为当前应用选定的首选语言。
#[cfg(feature = "mas")]
pub fn prefers_chinese() -> bool {
    autoreleasepool(|_| {
        NSLocale::preferredLanguages()
            .firstObject()
            .is_some_and(|language| language.to_string().split('-').next() == Some("zh"))
    })
}

/// 语言代码按系统语言的本地化名（如 `fr` → “法语”），认不出时为 None。
pub fn language_name(code: &str) -> Option<String> {
    autoreleasepool(|_| {
        NSLocale::currentLocale()
            .localizedStringForLanguageCode(&NSString::from_str(code))
            .map(|s| s.to_string())
    })
}

/// 当前线程降到 utility QoS（后台识别用）。尽力而为。也让本线程的文字识别子进程用后台的长限时（M22 规则 16）。
pub fn lower_thread_priority() {
    BACKGROUND.set(true);
    // SAFETY: 只改本线程的 QoS
    unsafe { pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0) };
}

pub fn frontmost_app() -> Option<AppInfo> {
    autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let name = app.localizedName().map(|s| s.to_string());
        let id = app
            .bundleIdentifier()
            .map(|s| s.to_string())
            .or(name.clone())?;
        Some(AppInfo {
            name: name.unwrap_or_else(|| id.clone()),
            id,
        })
    })
}

/// 前台应用是不是本进程（比如 xPaste 的设置窗口拿着键盘）
pub fn frontmost_is_self() -> bool {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|a| i64::from(a.processIdentifier()) == i64::from(std::process::id()))
    })
}

/// 选择器候选：前台类（Regular）运行中应用的 `localizedName`，加上常见应用目录下一层 `*.app` 的显示名
///（去掉 `.app`）。与 `frontmost_app().name` 同口径；可重复、无序，由前端去重。
pub fn installed_apps() -> Vec<String> {
    const DIRS: [&str; 5] = [
        "/Applications",
        "/Applications/Utilities",
        "/System/Applications",
        "/System/Applications/Utilities",
        "/System/Library/CoreServices/Applications",
    ];
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"));
    let bundles: Vec<PathBuf> = DIRS
        .iter()
        .map(PathBuf::from)
        .chain(home)
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "app"))
        .collect();
    autoreleasepool(|_| {
        let running = NSWorkspace::sharedWorkspace().runningApplications();
        let fm = NSFileManager::defaultManager();
        running
            .iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .filter_map(|a| a.localizedName().map(|s| s.to_string()))
            .chain(bundles.iter().filter_map(|p| {
                let name = fm
                    .displayNameAtPath(&NSString::from_str(p.to_str()?))
                    .to_string();
                Some(name.strip_suffix(".app").map(str::to_owned).unwrap_or(name))
            }))
            .filter(|n| !n.trim().is_empty())
            .collect()
    })
}

/// macOS 忽略 `target`。沙盒里即使读不到其他应用的窗口，也可能允许投递按键。
pub fn can_paste(_target: Option<isize>) -> PasteBlock {
    #[cfg(feature = "mas")]
    let allowed = objc2_core_graphics::CGPreflightPostEventAccess();
    #[cfg(not(feature = "mas"))]
    let allowed = accessibility_trusted();
    if allowed {
        PasteBlock::None
    } else {
        PasteBlock::NeedAccessibility
    }
}

/// 手动粘贴后定位光标时复核同一个 AX 控件。只在主线程访问和释放 AX 对象。
pub struct CursorFocus(dispatch2::MainThreadBound<CFRetained<CFType>>);

impl CursorFocus {
    pub fn capture() -> Option<Self> {
        let marker = objc2::MainThreadMarker::new()?;
        let pid = external_pid()?;
        // SAFETY: Create 返回的引用只交给 CFRetained 一次。
        let app = unsafe { CFRetained::from_raw(AXUIElementCreateApplication(pid)?) };
        ax_timeout(&app);
        let field = ax_attr(&app, "AXFocusedUIElement")?;
        Some(Self(dispatch2::MainThreadBound::new(field, marker)))
    }

    pub fn still_focused(&self) -> bool {
        let Some(marker) = objc2::MainThreadMarker::new() else {
            return false;
        };
        Self::capture().is_some_and(|now| self.0.get(marker) == now.0.get(marker))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PasteSource {
    Manual,
    Expansion,
}

fn check_paste_target(
    source: PasteSource,
    target: Option<isize>,
    current: Option<isize>,
    secure: bool,
) -> Result<(), PlatformError> {
    if target.is_none() || target != current {
        return Err(PlatformError::Input("粘贴目标已变化".into()));
    }
    // 安全输入时禁止后台展开。用户主动选中的记录仍可向原窗口发送一次 ⌘V。
    if source == PasteSource::Expansion && secure {
        return Err(PlatformError::Input("安全输入期间不展开片段".into()));
    }
    Ok(())
}

/// 向当前前台应用发 ⌘V，不等待焦点。须在主线程调用。
pub fn paste(
    target: Option<isize>,
    still_current: impl FnOnce() -> bool,
) -> Result<(), PlatformError> {
    match try_paste(target, still_current)? {
        Poll::Ready(()) => Ok(()),
        Poll::Pending => Err(PlatformError::Input("粘贴焦点未恢复".into())),
    }
}

/// 尚无外部窗口时才返回 Pending，保证此时一个按键也没发。
pub fn try_paste(
    target: Option<isize>,
    still_current: impl FnOnce() -> bool,
) -> Result<Poll<()>, PlatformError> {
    let current = current_paste_window();
    if target.is_some() && current.is_none() {
        return Ok(Poll::Pending);
    }
    paste_from(PasteSource::Manual, target, current, still_current).map(Poll::Ready)
}

fn paste_from(
    source: PasteSource,
    target: Option<isize>,
    current: Option<isize>,
    still_current: impl FnOnce() -> bool,
) -> Result<(), PlatformError> {
    if can_paste(target) != PasteBlock::None {
        return Err(PlatformError::NoAccessibility);
    }
    check_paste_target(source, target, current, secure_input_on())?;
    if !still_current() {
        return Err(PlatformError::ClipboardChanged);
    }
    for down in [true, false] {
        let event = CGEvent::new_keyboard_event(None, KEY_V, down)
            .ok_or_else(|| PlatformError::Clipboard("创建按键事件失败".into()))?;
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
        CGEvent::set_integer_value_field(
            Some(&event),
            CGEventField::EventSourceUserData,
            EXPAND_MARK,
        );
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
    Ok(())
}

/// 实体键盘上 Command、Option、Shift、Control 中有没有按着的（M26 规则 18、M25 规则 14）。
/// 只看硬件状态：合并的会话状态会带上我们刚发出的 ⌘V 的 Command，粘贴后等它松开会一直等到超时。
pub fn modifiers_down() -> bool {
    let mask = CGEventFlags::MaskCommand
        | CGEventFlags::MaskAlternate
        | CGEventFlags::MaskShift
        | CGEventFlags::MaskControl;
    // kCGEventSourceStateHIDSystemState = 1
    // SAFETY: 纯查询，无指针参数
    unsafe { CGEventSourceFlagsState(1) & mask.0 != 0 }
}

/// 向前台应用发 ⌘C，标志显式只带 Command（不叠上还按着的 ⌥⇧）。调用方已查过辅助功能权限。
pub(crate) fn send_copy() -> Result<(), PlatformError> {
    for down in [true, false] {
        let event = CGEvent::new_keyboard_event(None, KEY_C, down)
            .ok_or_else(|| PlatformError::Clipboard("创建按键事件失败".into()))?;
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
    }
    Ok(())
}

/// 本进程发的滚动事件带的标记（`kCGEventSourceUserData`，"xpas"），事件监听方据此认出不是用户滚的（M23 规则 13）
const SCROLL_MARK: i64 = 0x7870_6173;

/// 滚动是否只作用于指针下的窗口（M23 规则 13）。事件带了位置，先按“按位置投递、不跟指针”处理；
/// 尚未实测：须在真机验收里确认，若带位置的滚动仍只作用于指针下的窗口，改为 true。
pub const SCROLL_FOLLOWS_POINTER: bool = false;
/// 滚动单位的初始像素猜测：像素单位的滚轮事件一个单位约一点（M23 规则 13）
pub const PX_PER_SCROLL_UNIT: f64 = 1.0;

/// 在全局坐标 (x, y)（点，主屏左上为原点）处发一次像素单位的滚动，`amount` 为正时露出下面的内容（M23 规则 13）。
/// 用私有事件源发到会话：不并入 HID 系统状态，`InputWatch::age` 不把它算作用户输入；不移动指针。
/// 需要辅助功能权限（调用方先查 `can_auto_scroll`），没有时系统静默丢弃。
pub fn scroll_at(x: f64, y: f64, amount: i32) -> Result<(), PlatformError> {
    let source = CGEventSource::new(CGEventSourceStateID::Private)
        .ok_or_else(|| PlatformError::Input("创建事件源失败".into()))?;
    // 合成事件默认会让本地硬件事件被压住约 0.25 秒：设为 0，自动滚动时用户的指针不卡顿
    CGEventSource::set_local_events_suppression_interval(Some(&source), 0.0);
    // 滚轮增量为正是往上滚（露出上面的内容），所以取反
    let event = CGEvent::new_scroll_wheel_event2(
        Some(&source),
        CGScrollEventUnit::Pixel,
        1,
        amount.saturating_neg(),
        0,
        0,
    )
    .ok_or_else(|| PlatformError::Input("创建滚动事件失败".into()))?;
    CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, SCROLL_MARK);
    CGEvent::set_location(Some(&event), CGPoint { x, y });
    CGEvent::post(CGEventTapLocation::SessionEventTap, Some(&event));
    Ok(())
}

/// 长截图期间观察用户输入（M23 规则 13）。macOS 直接查 HID 系统状态，不用装钩子，所以是空结构。
pub struct InputWatch;

pub fn watch_user_input() -> InputWatch {
    InputWatch
}

impl InputWatch {
    /// 距用户最近一次滚动、按键或鼠标按下过了多久；单纯移动指针不算（M23 规则 13）
    pub fn age(&self) -> Option<Duration> {
        input_age(
            [
                CGEventType::ScrollWheel,
                CGEventType::KeyDown,
                CGEventType::LeftMouseDown,
                CGEventType::RightMouseDown,
                CGEventType::OtherMouseDown,
            ]
            .map(|t| {
                CGEventSource::seconds_since_last_event_type(
                    CGEventSourceStateID::HIDSystemState,
                    t,
                )
            }),
        )
    }
}

/// 各类事件距今的秒数取最小；系统对“从没有过”报一个极大值，超过一天或不是有效数时当作不知道。
fn input_age(secs: impl IntoIterator<Item = f64>) -> Option<Duration> {
    secs.into_iter()
        .filter(|s| s.is_finite() && (0.0..86_400.0).contains(s))
        .reduce(f64::min)
        .map(Duration::from_secs_f64)
}

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn ReceiveNextEvent(
        n: u32,
        list: *const EventTypeSpec,
        timeout: f64,
        pull: u8,
        out: *mut *mut c_void,
    ) -> i32;
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn SendEventToEventTarget(ev: *mut c_void, target: *mut c_void) -> i32;
    fn ReleaseEvent(ev: *mut c_void);
}

/// 取出队列里排着的一个全局快捷键事件并派发（快捷键回调当场执行）；没有时返回 false。
fn dispatch_hotkey() -> bool {
    // kEventClassKeyboard、kEventHotKeyPressed
    let spec = EventTypeSpec {
        class: u32::from_be_bytes(*b"keyb"),
        kind: 5,
    };
    let mut ev = std::ptr::null_mut();
    // SAFETY: 只在主线程调用；取出的事件由我们持有，派发后释放
    unsafe {
        if ReceiveNextEvent(1, &spec, 0.0, 1, &mut ev) != 0 || ev.is_null() {
            return false;
        }
        SendEventToEventTarget(ev, GetEventDispatcherTarget());
        ReleaseEvent(ev);
    }
    true
}

static MENU_HOLD: AtomicBool = AtomicBool::new(false);
static MENU_CLOSE: AtomicBool = AtomicBool::new(false);

/// 快捷键回调里调用：这次要截屏，菜单先留着，好一起截进去，截完调 `close_menus`（M17 规则 7）。
pub fn hold_menus() {
    MENU_HOLD.store(true, Ordering::SeqCst);
}

/// 关掉正在跟踪的菜单（20 毫秒内生效）。任何线程都可调用；没有菜单开着时不做事。
pub fn close_menus() {
    MENU_CLOSE.store(true, Ordering::SeqCst);
}

/// 菜单开着时按全局快捷键（M17 规则 7）：菜单开着时（菜单栏菜单、右键菜单）主线程在菜单的跟踪循环里，
/// 全局快捷键事件要等菜单关上才送达，菜单开着按截图等快捷键就没反应。跟踪期间每 20 毫秒看一眼队列，
/// 有快捷键事件就当场派发，然后关掉菜单；要截屏的（回调里调了 `hold_menus`）等冻结完再关，菜单一起截进去。
/// 启动时在主线程调一次，不在主线程时不做事。
pub fn hotkeys_in_menus() {
    use block2::RcBlock;
    use objc2_app_kit::{
        NSEventTrackingRunLoopMode, NSMenu, NSMenuDidBeginTrackingNotification,
        NSMenuDidEndTrackingNotification,
    };
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSRunLoop, NSTimer};
    use std::cell::RefCell;

    thread_local! {
        static TRACKING: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
    }
    if objc2::MainThreadMarker::new().is_none() {
        return;
    }
    let begin = RcBlock::new(|n: NonNull<NSNotification>| {
        let menu = unsafe { n.as_ref() }
            .object()
            .and_then(|o| o.downcast::<NSMenu>().ok());
        MENU_HOLD.store(false, Ordering::SeqCst);
        MENU_CLOSE.store(false, Ordering::SeqCst);
        TRACKING.set(menu);
    });
    let end = RcBlock::new(|_: NonNull<NSNotification>| TRACKING.set(None));
    let tick = RcBlock::new(|_: NonNull<NSTimer>| {
        // 先拿出来再关：关菜单会同步发结束跟踪通知
        let Some(menu) = TRACKING.with_borrow(Clone::clone) else {
            return;
        };
        if dispatch_hotkey() {
            log::info!("菜单开着时按了全局快捷键");
            if !MENU_HOLD.load(Ordering::SeqCst) {
                close_menus();
            }
        }
        if MENU_CLOSE.swap(false, Ordering::SeqCst) {
            MENU_HOLD.store(false, Ordering::SeqCst);
            menu.cancelTrackingWithoutAnimation();
        }
    });
    let center = NSNotificationCenter::defaultCenter();
    unsafe {
        // 观察者和定时器随进程一直在，不注销
        for (name, block) in [
            (NSMenuDidBeginTrackingNotification, &begin),
            (NSMenuDidEndTrackingNotification, &end),
        ] {
            std::mem::forget(center.addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                None,
                block,
            ));
        }
        // 只挂在跟踪模式上：平时不触发
        let timer = NSTimer::timerWithTimeInterval_repeats_block(0.02, true, &tick);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSEventTrackingRunLoopMode);
    }
}

/// 屏幕顶端被刘海挡住的高度（点）：菜单栏自动隐藏或全屏时工作区从屏幕最顶上开始，刘海会盖住那一条。
/// `x`、`w` 是这块屏的全局横坐标与宽（点），按它们找对应的 NSScreen；没有刘海、找不到或不在主线程时为 0。
pub fn notch_inset(x: f64, w: f64) -> f64 {
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return 0.0;
    };
    objc2_app_kit::NSScreen::screens(mtm)
        .iter()
        .find(|s| {
            let f = s.frame();
            (f.origin.x - x).abs() < 1.0 && (f.size.width - w).abs() < 1.0
        })
        .map_or(0.0, |s| s.safeAreaInsets().top)
}

/// 指针的全局坐标（点，主屏左上为原点）。
pub fn pointer_position() -> Option<(f64, f64)> {
    let event = CGEvent::new(None)?;
    let p = CGEvent::location(Some(&event));
    Some((p.x, p.y))
}

/// 程序坞停在哪一边、是否自动隐藏（读 `com.apple.dock` 的偏好），以及露出来的矩形（全局点，同 `pointer_position`）。
/// 停在左右两侧且常驻时，有辅助功能权限就读程序坞那一排图标（`AXList`）的位置和大小；没有权限或读不到为 None
/// （当作没占那一侧：宁可碰到程序坞旁边的屏幕边时放下，也不把整条边都当成占满）。
/// 停在底部、自动隐藏（这两种用不到矩形）时，按占满主屏那一整条边算。
pub fn dock() -> Option<crate::DockFrame> {
    use crate::{DockEdge, DockFrame};
    let app = CFString::from_static_str("com.apple.dock");
    let edge = match CFPreferencesCopyAppValue(&CFString::from_static_str("orientation"), &app)
        .and_then(|v| v.downcast::<CFString>().ok())
        .map(|v| v.to_string())
        .as_deref()
    {
        Some("left") => DockEdge::Left,
        Some("right") => DockEdge::Right,
        // 没写过这一项就是默认的底部
        _ => DockEdge::Bottom,
    };
    // SAFETY: 第三个参数可以为空
    let autohide = unsafe {
        CFPreferencesGetAppBooleanValue(
            &CFString::from_static_str("autohide"),
            &app,
            std::ptr::null_mut(),
        )
    };
    let main = CGDisplayBounds(CGMainDisplayID());
    let full = WinRect {
        x: if edge == DockEdge::Right {
            main.origin.x + main.size.width - 1.0
        } else {
            main.origin.x
        },
        y: main.origin.y,
        w: 1.0,
        h: main.size.height,
    };
    let r = if edge != DockEdge::Bottom && !autohide {
        dock_list_frame()?
    } else {
        full
    };
    Some(DockFrame {
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
        edge,
        autohide,
    })
}

/// 程序坞那一排图标的矩形；没有辅助功能权限、程序坞没在跑或读不到时为 None。
fn dock_list_frame() -> Option<WinRect> {
    if !accessibility_trusted() {
        return None;
    }
    autoreleasepool(|_| {
        let pid = NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!(
            "com.apple.dock"
        ))
        .firstObject()?
        .processIdentifier();
        // SAFETY: 按 Create 规则返回的引用由 CFRetained 接管
        let dock = unsafe { CFRetained::from_raw(AXUIElementCreateApplication(pid)?) };
        ax_timeout(&dock);
        let kids = ax_attr(&dock, "AXChildren")?.downcast::<CFArray>().ok()?;
        let list = (0..kids.count()).find_map(|i| {
            // SAFETY: 下标在范围内；元素由数组持有，kids 存活期间有效
            let el = unsafe { &*kids.value_at_index(i).cast::<CFType>() };
            // 后面读 list 的位置和大小也走这个元素（list 是它多持有的一份引用）
            ax_timeout(el);
            let role = ax_attr(el, "AXRole")?.downcast::<CFString>().ok()?;
            (role.to_string() == "AXList").then(|| el.retain())
        })?;
        ax_frame(&list)
    })
}

fn ax_frame(element: &CFType) -> Option<WinRect> {
    let (pos, size) = (ax_attr(element, "AXPosition")?, ax_attr(element, "AXSize")?);
    let (mut p, mut s) = (CGPoint::ZERO, CGSize::ZERO);
    // SAFETY: 两个属性的值是对应类型的 AXValue，p、s 是本地变量
    let ok = unsafe {
        AXValueGetValue(&pos, AX_POINT, (&raw mut p).cast()) != 0
            && AXValueGetValue(&size, AX_SIZE, (&raw mut s).cast()) != 0
    };
    ok.then_some(WinRect {
        x: p.x,
        y: p.y,
        w: s.width,
        h: s.height,
    })
}

/// 程序坞卡住时，对这个元素的每次查询最多等 0.1 s，不拖住调用线程（超时只对设过的那个元素生效，子元素要各设一次）。
fn ax_timeout(el: &CFType) {
    // SAFETY: el 是有效的 AX 元素
    unsafe { AXUIElementSetMessagingTimeout(el, 0.1) };
}

/// 取 AX 元素的一个属性；失败为 None。
fn ax_attr(el: &CFType, name: &'static str) -> Option<CFRetained<CFType>> {
    let mut v: *const CFType = std::ptr::null();
    // SAFETY: el 是有效的 AX 元素，v 是本地变量；按 Copy 规则，成功时返回的引用由 CFRetained 接管
    unsafe {
        if AXUIElementCopyAttributeValue(el, &CFString::from_static_str(name), &mut v) != 0 {
            return None;
        }
        NonNull::new(v.cast_mut()).map(|v| CFRetained::from_raw(v))
    }
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(main_port: u32, matching: *mut c_void) -> u32;
    fn IORegistryEntryCreateCFProperty(
        entry: u32,
        key: &CFString,
        allocator: *const c_void,
        options: u32,
    ) -> Option<NonNull<CFType>>;
    fn IOObjectRelease(object: u32) -> i32;
}

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    fn SCDynamicStoreCopyComputerName(
        store: *const c_void,
        encoding: *mut u32,
    ) -> Option<NonNull<CFString>>;
}

/// 这台电脑的硬件标识（`IOPlatformUUID`），授权绑定设备用；读不到为 None。
/// 重装应用、重装系统都不变。调用方只拿它算哈希，原值不上传、不落盘、不进日志。
pub fn hardware_id() -> Option<String> {
    // SAFETY: 名字是以 NUL 结尾的常量；IOServiceGetMatchingService 消耗匹配字典；
    // 拿到的服务用完释放；属性按 Create 规则返回，由 CFRetained 接管
    let v = unsafe {
        let service =
            IOServiceGetMatchingService(0, IOServiceMatching(c"IOPlatformExpertDevice".as_ptr()));
        if service == 0 {
            return None;
        }
        let v = IORegistryEntryCreateCFProperty(
            service,
            &CFString::from_static_str("IOPlatformUUID"),
            std::ptr::null(),
            0,
        );
        IOObjectRelease(service);
        CFRetained::from_raw(v?)
    };
    let id = v.downcast::<CFString>().ok()?.to_string();
    (!id.is_empty()).then_some(id)
}

/// 电脑名（系统设置“共享”里的那个），用户在已绑定设备的列表里靠它认设备；读不到为 None。
pub fn device_name() -> Option<String> {
    // SAFETY: 两个参数都可以为空；按 Copy 规则返回的引用由 CFRetained 接管
    let name = unsafe {
        CFRetained::from_raw(SCDynamicStoreCopyComputerName(
            std::ptr::null(),
            std::ptr::null_mut(),
        )?)
    };
    let name = name.to_string();
    (!name.trim().is_empty()).then_some(name)
}

/// 能否自动滚动：要辅助功能权限，同模拟粘贴（M23 规则 13）。
pub fn can_auto_scroll() -> bool {
    can_paste(None) == PasteBlock::None
}

/// 监听按键和查询窗口仍单独检查 AX 信任，不能用事件发送权限推断。
pub fn accessibility_trusted() -> bool {
    // SAFETY: 无参数的只读查询
    unsafe { AXIsProcessTrusted() != 0 }
}

/// 监听别的应用里的 ⌘V，丢弃时卸掉。卸监听要在主线程，在别的线程丢弃时转到主线程去卸。
pub struct PasteKeyWatch(Retained<AnyObject>);

// SAFETY: 里面只是监听的句柄，本身不在别的线程上用；卸掉监听（Drop）总在主线程执行
unsafe impl Send for PasteKeyWatch {}

impl Drop for PasteKeyWatch {
    fn drop(&mut self) {
        struct Token(Retained<AnyObject>);
        // SAFETY: 同 PasteKeyWatch，句柄只在主线程上交给 removeMonitor
        unsafe impl Send for Token {}
        fn remove(t: Token) {
            // SAFETY: t.0 是 addGlobalMonitorForEventsMatchingMask:handler: 返回的句柄，只卸一次，在主线程上
            unsafe { objc2_app_kit::NSEvent::removeMonitor(&t.0) };
        }
        let token = Token(self.0.clone());
        if objc2::MainThreadMarker::new().is_some() {
            remove(token);
        } else {
            dispatch2::DispatchQueue::main().exec_async(move || remove(token));
        }
    }
}

/// 松开 V 时调 `on_paste`，前提是按下 V 那一刻是 ⌘V（不带别的修饰键、不是连发）。
/// 参数是按下 V 那一刻的剪切板序号（`change_count`）：目标应用按下时就读剪切板，贴出去的是那时的内容。
/// 全局监听收不到发给 xPaste 自己窗口的事件，所以在 xPaste 里按 ⌘V 不算。
/// 必须在主线程调，回调也在主线程上来；没有辅助功能权限或不在主线程时返回 None。
/// 只判断是不是 ⌘V，不记录任何按键。
pub fn watch_paste_key(on_paste: impl Fn(u64) + Send + Sync + 'static) -> Option<PasteKeyWatch> {
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
    objc2::MainThreadMarker::new()?;
    if !accessibility_trusted() {
        return None;
    }
    let arm = std::cell::RefCell::new(crate::PasteArm::default());
    let handler = block2::RcBlock::new(move |event: NonNull<NSEvent>| {
        // SAFETY: AppKit 传来的事件在回调期间有效
        let event = unsafe { event.as_ref() };
        let is_v = is_v_key(event);
        let fired = match event.r#type() {
            NSEventType::KeyDown => {
                let f = event.modifierFlags();
                let m = crate::Mods {
                    cmd: f.contains(NSEventModifierFlags::Command),
                    ctrl: f.contains(NSEventModifierFlags::Control),
                    shift: f.contains(NSEventModifierFlags::Shift),
                    alt: f.contains(NSEventModifierFlags::Option),
                };
                arm.borrow_mut()
                    .key_down(m, is_v, event.isARepeat(), true, change_count);
                None
            }
            NSEventType::KeyUp => arm.borrow_mut().key_up(is_v),
            _ => None,
        };
        if let Some(seq) = fired {
            on_paste(seq);
        }
    });
    let token = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
        NSEventMask::KeyDown | NSEventMask::KeyUp,
        &handler,
    );
    if token.is_none() {
        log::warn!("粘贴键监听安装失败");
    }
    token.map(PasteKeyWatch)
}

/// 按字符认 V（Dvorak 等布局里 V 不在 QWERTY 的位置）；字符不是拉丁字母时（俄文等布局）
/// 按 QWERTY 的 V 键位（`kVK_ANSI_V` = 9）认，系统在这些布局里匹配 ⌘V 也是这样。
fn is_v_key(event: &objc2_app_kit::NSEvent) -> bool {
    const KVK_ANSI_V: u16 = 9;
    let Some(chars) = event.charactersIgnoringModifiers() else {
        return false;
    };
    let chars = chars.to_string();
    chars.eq_ignore_ascii_case("v") || (!chars.is_ascii() && event.keyCode() == KVK_ANSI_V)
}

/// 连按两下修饰键的监听（M25 规则 13）：全局监听加本进程的本地监听，丢弃时都卸掉。
pub struct DoubleTapWatch {
    _global: PasteKeyWatch,
    _local: Option<PasteKeyWatch>,
}

/// 连按两下 `key` 时调 `on_tap`（第二次按下时）。全局监听收不到发给 xPaste 自己窗口的事件，
/// 再装一个本地监听，事件原样放行。左右两侧算同一个键；按下别的键作废。只判断修饰键，不记录任何按键。
/// 必须在主线程调，回调也在主线程上来；没有辅助功能权限或不在主线程时返回 None。
pub fn watch_double_tap(
    key: xpaste_core::TapMod,
    on_tap: impl Fn() + Send + Sync + 'static,
) -> Option<DoubleTapWatch> {
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
    objc2::MainThreadMarker::new()?;
    if !accessibility_trusted() {
        return None;
    }
    let tap = std::rc::Rc::new(std::cell::RefCell::new(crate::DoubleTap::new(key)));
    let on_tap = std::rc::Rc::new(on_tap);
    let feed = move |event: &NSEvent| {
        // ⌘ 右左、⇧ 左右、⌥ 左右、⌃ 左右的 keyCode；Caps Lock、Fn 也走 FlagsChanged，当作别的键
        const MOD_KEYS: [u16; 8] = [54, 55, 56, 60, 58, 61, 59, 62];
        let mut tap = tap.borrow_mut();
        let fired = match event.r#type() {
            NSEventType::FlagsChanged if MOD_KEYS.contains(&event.keyCode()) => {
                let f = event.modifierFlags();
                let held = crate::Mods {
                    cmd: f.contains(NSEventModifierFlags::Command),
                    ctrl: f.contains(NSEventModifierFlags::Control),
                    shift: f.contains(NSEventModifierFlags::Shift),
                    alt: f.contains(NSEventModifierFlags::Option),
                };
                tap.mods(held, (event.timestamp() * 1000.0) as u64)
            }
            _ => {
                tap.other();
                false
            }
        };
        drop(tap);
        if fired {
            on_tap();
        }
    };
    let feed = std::rc::Rc::new(feed);
    let mask = NSEventMask::FlagsChanged | NSEventMask::KeyDown;
    let f = feed.clone();
    let global = block2::RcBlock::new(move |event: NonNull<NSEvent>| {
        // SAFETY: AppKit 传来的事件在回调期间有效
        f(unsafe { event.as_ref() });
    });
    let Some(global) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global) else {
        log::warn!("连按修饰键全局监听安装失败");
        return None;
    };
    let local = block2::RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit 传来的事件在回调期间有效
        feed(unsafe { event.as_ref() });
        // 原样交还，不吞掉事件
        event.as_ptr()
    });
    // SAFETY: 处理块总是返回传进来的有效事件
    let local = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local) };
    if local.is_none() {
        log::warn!("连按修饰键本地监听安装失败");
    }
    Some(DoubleTapWatch {
        _global: PasteKeyWatch(global),
        _local: local.map(PasteKeyWatch),
    })
}

/// 自动展开的打字监听句柄，丢弃时卸掉；和粘贴键监听是同一种全局监听（M25 规则 14）。
pub type TypingWatch = PasteKeyWatch;

/// 本进程发的退格、方向键带的标记（`kCGEventSourceUserData`，"xpex"），打字监听据此认出不是用户按的
const EXPAND_MARK: i64 = 0x7870_6578;

/// 监听别的应用里的打字（M25 规则 14）：按键映射成 `KeyInput` 交给 `on_key`，鼠标按下给 `Reset`。
/// 全局监听收不到发给 xPaste 自己窗口的事件；开了安全输入（密码框）时也收不到按键。
/// 必须在主线程调，回调也在主线程上来；没有辅助功能权限或不在主线程时返回 None。
pub fn watch_typing(
    on_key: impl Fn(crate::KeyInput) + Send + Sync + 'static,
) -> Option<TypingWatch> {
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
    objc2::MainThreadMarker::new()?;
    if !accessibility_trusted() {
        return None;
    }
    // 直接使用事件携带的窗口号，避免每键扫描 WindowServer 窗口列表。
    let last_window = std::cell::Cell::new(None);
    let handler = block2::RcBlock::new(move |event: NonNull<NSEvent>| {
        // SAFETY: AppKit 传来的事件在回调期间有效
        let event = unsafe { event.as_ref() };
        let input = if event.r#type() != NSEventType::KeyDown {
            crate::KeyInput::Reset
        } else if event.CGEvent().is_some_and(|e| {
            CGEvent::integer_value_field(Some(&e), CGEventField::EventSourceUserData) == EXPAND_MARK
        }) {
            crate::KeyInput::Ignore
        } else {
            let window = event.windowNumber();
            if last_window
                .replace(Some(window))
                .is_some_and(|old| old != window)
            {
                on_key(crate::KeyInput::Reset);
            }
            if event.isARepeat() || secure_input_on() || ime_composing_likely() {
                on_key(crate::KeyInput::Reset);
                return;
            }
            let f = event.modifierFlags();
            let chars = event
                .characters()
                .map(|s| s.to_string())
                .unwrap_or_default();
            crate::mac_key_input(
                event.keyCode(),
                f.intersects(NSEventModifierFlags::Command | NSEventModifierFlags::Control),
                f.contains(NSEventModifierFlags::Option),
                &chars,
            )
        };
        on_key(input);
    });
    let token = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(
        NSEventMask::KeyDown
            | NSEventMask::LeftMouseDown
            | NSEventMask::RightMouseDown
            | NSEventMask::OtherMouseDown,
        &handler,
    );
    if token.is_none() {
        log::warn!("打字监听安装失败");
    }
    token.map(PasteKeyWatch)
}

/// 向前台应用连发 `n` 次某个键（按下、松开），不带修饰键（用户还按着 Shift 也不叠上），带上本进程的标记。
/// 须在主线程调用。
fn send_marked_key(key: u16, n: usize, flags: CGEventFlags) -> Result<(), PlatformError> {
    for _ in 0..n {
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(None, key, down)
                .ok_or_else(|| PlatformError::Clipboard("创建按键事件失败".into()))?;
            CGEvent::set_flags(Some(&event), flags);
            CGEvent::set_integer_value_field(
                Some(&event),
                CGEventField::EventSourceUserData,
                EXPAND_MARK,
            );
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
    }
    Ok(())
}

/// AX 以 UTF-16 偏移描述选区。只读取光标前与关键词等长的文本，不读取整个控件。
pub fn replace_keyword(
    keyword: &str,
    exact: bool,
    target: isize,
    valid: impl Fn() -> bool,
) -> Result<(), PlatformError> {
    use objc2_core_foundation::CFRange;
    const AX_RANGE: u32 = 4; // kAXValueCFRangeType
    let unavailable = || PlatformError::Input("无法核验关键词范围".into());
    let pid = external_pid().ok_or_else(unavailable)?;
    // SAFETY: Create/Copy 结果各交给 CFRetained 一次，范围读写指针指向对应的 CFRange。
    unsafe {
        let app = CFRetained::from_raw(AXUIElementCreateApplication(pid).ok_or_else(unavailable)?);
        ax_timeout(&app);
        let field = ax_attr(&app, "AXFocusedUIElement").ok_or_else(unavailable)?;
        ax_timeout(&field);
        let selection = || ax_attr(&field, "AXSelectedTextRange");
        let original = selection().ok_or_else(unavailable)?;
        let mut caret = CFRange {
            location: 0,
            length: 0,
        };
        let length = keyword.encode_utf16().count() as isize;
        if length == 0
            || AXValueGetValue(&original, AX_RANGE, (&raw mut caret).cast()) == 0
            || caret.length != 0
            || caret.location < length
        {
            return Err(unavailable());
        }
        let range = CFRange {
            location: caret.location - length,
            length,
        };
        let expected = CFRetained::from_raw(
            AXValueCreate(AX_RANGE, (&raw const range).cast()).ok_or_else(unavailable)?,
        );
        let read_range = |r: &CFRange| {
            let requested =
                CFRetained::from_raw(AXValueCreate(AX_RANGE, (r as *const CFRange).cast())?);
            let mut value = std::ptr::null();
            if AXUIElementCopyParameterizedAttributeValue(
                &field,
                &CFString::from_static_str("AXStringForRange"),
                &requested,
                &mut value,
            ) != 0
            {
                return None;
            }
            let text = CFRetained::from_raw(NonNull::new(value.cast_mut())?);
            let s = text.downcast::<CFString>().ok()?.to_string();
            (s.encode_utf16().count() as isize == r.length).then_some(s)
        };
        let boundary = || {
            if range.location == 0 {
                return crate::keyword_boundary(None);
            }
            // AX 使用 UTF-16 索引。向左读两个码元以覆盖代理对。
            let n = range.location.min(2);
            read_range(&CFRange {
                location: range.location - n,
                length: n,
            })
            .is_some_and(|s| crate::keyword_boundary(Some(&s)))
        };
        if !read_range(&range).is_some_and(|s| crate::keyword_matches(&s, keyword, exact))
            || !boundary()
        {
            return Err(unavailable());
        }
        let same_field = || {
            external_pid() == Some(pid)
                && ax_attr(&app, "AXFocusedUIElement").as_ref() == Some(&field)
        };
        let at = |wanted: &CFRange| {
            let mut actual = CFRange {
                location: 0,
                length: 0,
            };
            selection().is_some_and(|v| {
                AXValueGetValue(&v, AX_RANGE, (&raw mut actual).cast()) != 0
                    && actual.location == wanted.location
                    && actual.length == wanted.length
            })
        };
        let set = |v: &CFType| {
            AXUIElementSetAttributeValue(
                &field,
                &CFString::from_static_str("AXSelectedTextRange"),
                v,
            ) == 0
        };
        crate::replace_checked(
            || {
                same_field()
                    && !secure_input_on()
                    && current_paste_window() == Some(target)
                    && valid()
            },
            || at(&caret) && valid() && set(&expected),
            || same_field() && at(&range),
            || {
                if !boundary()
                    || !ax_attr(&field, "AXSelectedText")
                        .and_then(|t| t.downcast::<CFString>().ok())
                        .is_some_and(|t| crate::keyword_matches(&t.to_string(), keyword, exact))
                    || !same_field()
                    || !at(&range)
                    || !valid()
                {
                    return Err(unavailable());
                }
                paste_from(
                    PasteSource::Expansion,
                    Some(target),
                    current_paste_window(),
                    &valid,
                )
            },
            || {
                set(&original);
            },
        )
    }
}

/// 发 `n` 次左方向键（`kVK_LeftArrow` = 123），把光标挪到 `{cursor}` 处（M25 规则 15）。须在主线程调用。
pub fn send_left(n: usize) -> Result<(), PlatformError> {
    send_marked_key(123, n, CGEventFlags(0))
}

/// 用户按着修饰键时发 ← 是否照样只是 ←（M25 规则 15）：`send_marked_key` 把标志显式设成 0，按着的键不叠上。
/// 2026-12-16 真机：文本编辑里按着 ⌘、Shift 各发一次，光标都只左移（没跳到行首、没选中），所以不用等修饰键松开
pub const PLAIN_KEYS_IGNORE_HELD_MODIFIERS: bool = true;

/// 安全输入（密码框等）开着没有：开着时不展开（M25 规则 14）。
pub fn secure_input_on() -> bool {
    // SAFETY: 无参数的只读查询
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// 应用运行期间持续接收输入源切换，切回原布局时也要打断尚未完成的关键词。
pub fn watch_keyboard_layout(on_change: impl Fn() + Send + Sync + 'static) {
    use objc2_foundation::{NSNotification, NSNotificationCenter};
    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        static NSTextInputContextKeyboardSelectionDidChangeNotification: &'static NSString;
    }
    let block = block2::RcBlock::new(move |_: NonNull<NSNotification>| on_change());
    // SAFETY: 只在启动时安装一次，通知与观察者均在应用生命周期内有效。
    unsafe {
        std::mem::forget(
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSTextInputContextKeyboardSelectionDidChangeNotification),
                None,
                None,
                &block,
            ),
        );
    }
}

/// 与全局快捷键插件的 Carbon 键码一致，空位是 ISO 附加键、Return、Tab 和 Space。
const CARBON_KEYS: &str = r#"ASDFHGZXCV BQWERYT123465=97-80]OU[IP LJ'K;\,/NM.  `"#;

/// 取未按修饰键时的键帽。使用独立的死键状态，不消费用户尚未完成的重音。
pub fn keyboard_layout() -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    if objc2::MainThreadMarker::new().is_none() {
        return map;
    }
    // SAFETY: TIS 只在主线程查询，Copy 引用持有布局数据直到遍历结束。
    unsafe {
        let Some(source) = TISCopyCurrentKeyboardLayoutInputSource() else {
            return map;
        };
        let source = CFRetained::from_raw(source);
        let Some(prop) = kTISPropertyUnicodeKeyLayoutData else {
            return map;
        };
        let data = TISGetInputSourceProperty(&source, prop).cast::<CFData>();
        let Some(data) = data.as_ref() else {
            return map;
        };
        let ptr = data.byte_ptr();
        if ptr.is_null() {
            return map;
        }
        let keyboard = u32::from(LMGetKbdType());
        for (code, key) in CARBON_KEYS.chars().enumerate() {
            if key == ' ' {
                continue;
            }
            let mut buf = [0u16; 8];
            let (mut dead, mut len) = (0, 0);
            // kUCKeyActionDisplay，kUCKeyTranslateNoDeadKeysMask
            if UCKeyTranslate(
                ptr,
                code as u16,
                3,
                0,
                keyboard,
                1,
                &mut dead,
                buf.len() as u32,
                &mut len,
                buf.as_mut_ptr(),
            ) == 0
                && let Some(slice) = buf.get(..len as usize)
                && let Ok(cap) = String::from_utf16(slice)
                && let Some(label) = crate::keycap(&cap)
            {
                map.insert(key.to_string(), label);
            }
        }
    }
    map
}

/// 主线程上的全局打字回调和发键前复核共用。只记录进程和输入源，不查询用户内容。
pub fn typing_context() -> Option<(isize, String)> {
    Some((external_pid()? as isize, input_mode_id()?))
}

fn external_pid() -> Option<i32> {
    let pid = autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| a.processIdentifier())
    })?;
    other_front(pid, std::process::id())
}

/// 读当前键盘输入源的一个字符串属性。TIS 要在主线程上调（macOS 14 起在别的线程上调会断言），
/// 不在主线程时返回 None。
fn input_source_prop(key: Option<&'static CFString>) -> Option<String> {
    objc2::MainThreadMarker::new()?;
    // SAFETY: Copy 规则返回 +1 引用，交给 CFRetained 释放
    let src = unsafe { CFRetained::from_raw(TISCopyCurrentKeyboardInputSource()?) };
    // SAFETY: Get 规则，返回值由 src 持有，src 存活期间有效；这几个属性都是 CFString
    let v = unsafe { TISGetInputSourceProperty(&src, key?) };
    // SAFETY: 同上，v 非空时是 CFStringRef
    (!v.is_null()).then(|| unsafe { &*v.cast::<CFString>() }.to_string())
}

/// 当前输入源是不是中文等输入法的“组字”模式（M25 规则 14）：组字时打的字母不是最终的字，不展开。
/// 判断规则见 `ime_mode_composing`。须在主线程调用（打字监听的回调就在主线程），不在主线程时返回 false。
/// 中文输入法里按 Shift 切成的英文模式，模式 ID 可能不变，区分不出来，待真机验收。
pub fn ime_composing_likely() -> bool {
    // SAFETY: 读 HIToolbox 导出的常量
    let (ty_key, mode_ty, mode_key) = unsafe {
        (
            kTISPropertyInputSourceType,
            kTISTypeKeyboardInputMode,
            kTISPropertyInputModeID,
        )
    };
    let is_mode =
        mode_ty.is_some_and(|m| input_source_prop(ty_key).is_some_and(|t| t == m.to_string()));
    is_mode && input_source_prop(mode_key).is_some_and(|id| crate::ime_mode_composing(true, &id))
}

/// 当前输入源的模式 ID（没有就用输入源 ID），给调试日志看输入法检测对不对。不是用户内容。
/// 须在主线程调用，不在主线程时返回 None。
pub fn input_mode_id() -> Option<String> {
    // SAFETY: 读 HIToolbox 导出的常量
    let (mode_key, id_key) = unsafe { (kTISPropertyInputModeID, kTISPropertyInputSourceID) };
    input_source_prop(mode_key).or_else(|| input_source_prop(id_key))
}

/// 未授权时先请求系统授权对话框（无 TCC 记录时弹出并把本应用加入列表），再打开系统设置的
/// 辅助功能页：拒绝过或在设置里撤销过时对话框通常不再弹出，只靠前者按钮会没反应。
/// 已授权时无操作。须在主线程调用。
pub fn request_accessibility() {
    #[cfg(feature = "mas")]
    let trusted = objc2_core_graphics::CGRequestPostEventAccess();
    #[cfg(not(feature = "mas"))]
    let trusted = autoreleasepool(|_| {
        // `kAXTrustedCheckOptionPrompt` 的值
        let key = NSString::from_str("AXTrustedCheckOptionPrompt");
        let yes = NSNumber::new_bool(true);
        let options = NSDictionary::from_slices(&[&*key], &[&*yes]);
        // SAFETY: NSDictionary 与 CFDictionaryRef 免费桥接，options 在调用期间存活
        unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options)) != 0 }
    });
    if !trusted {
        open_accessibility_settings();
    }
}

pub fn open_accessibility_settings() {
    open_privacy_pane("Privacy_Accessibility");
}

/// 打开系统设置“隐私与安全性”下的某一页。
fn open_privacy_pane(pane: &str) {
    autoreleasepool(|_| {
        let url = NSString::from_str(&format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ));
        match NSURL::URLWithString(&url) {
            Some(url) if NSWorkspace::sharedWorkspace().openURL(&url) => {}
            _ => log::warn!("打开系统设置 {pane} 失败"),
        }
    })
}

/// macOS 粘贴发给当前前台应用，不需要记录窗口。
pub fn foreground_window() -> Option<isize> {
    None
}

/// Windows 上把窗口切到前台；macOS 没有窗口句柄的概念（`foreground_window` 恒为 `None`），无操作。
pub fn activate_window(_hwnd: isize) {}

/// Windows 上显示窗口但不激活；macOS 上不激活应用的 NSPanel 用 `orderFrontRegardless` 即可，无操作。
pub fn show_no_activate(_hwnd: isize) {}

/// Windows 上收起经 `show_no_activate` 显示的窗口；macOS 无操作。
pub fn hide_window(_hwnd: isize) {}

/// Windows 上看前台是不是全屏应用；macOS 的全屏应用在自己的空间里，由窗口的空间规则让开，恒为 false。
pub fn fullscreen_app() -> bool {
    false
}
/// Windows 上一次改窗口的位置和大小；macOS 由应用层用 `setFrame:display:` 做，无操作。
pub fn set_window_rect(_hwnd: isize, _x: i32, _y: i32, _cx: i32, _cy: i32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_paste_in_secure_input_requires_the_same_window() {
        use PasteSource::{Expansion, Manual};
        let window = Some(42);
        assert!(check_paste_target(Manual, window, window, true).is_ok());
        assert!(check_paste_target(Expansion, window, window, true).is_err());
        assert!(check_paste_target(Expansion, window, window, false).is_ok());
        for source in [Manual, Expansion] {
            for secure in [true, false] {
                assert!(check_paste_target(source, window, Some(43), secure).is_err());
                assert!(check_paste_target(source, window, None, secure).is_err());
                assert!(check_paste_target(source, None, None, secure).is_err());
            }
        }
    }

    #[test]
    fn focus_switch_without_closing_floating_window_changes_target() {
        let pair = paste_window([(23, 3), (22, 0)].into_iter()).unwrap();
        let main = WinRect {
            x: 0.,
            y: 0.,
            w: 800.,
            h: 600.,
        };
        let floating = WinRect {
            x: 20.,
            y: 100.,
            w: 300.,
            h: 120.,
        };
        let frame = |id| Some(if id == 22 { main } else { floating });
        assert_eq!(resolve_pair(pair, Some(floating), frame), 23);
        assert_eq!(resolve_pair(pair, Some(main), frame), 22);
        assert_eq!(resolve_pair(pair, None, frame), pair);
    }

    #[test]
    fn paste_window_recognizes_authentication_panels() {
        // 前台应用可见窗口，按从前到后的顺序。模态框关闭后不能把内容发给底下的窗口。
        assert_eq!(paste_window([(21, 8), (22, 0)].into_iter()), Some(21));
        assert_eq!(paste_window([(23, 3)].into_iter()), Some(23));
        let pair = paste_window([(23, 3), (22, 0)].into_iter()).unwrap();
        assert_eq!(pair as u32, 23, "浮动密码框在前，不能只记下面的主窗口");
        assert_ne!(Some(pair), paste_window([(22, 0)].into_iter()));
        assert_ne!(Some(pair), paste_window([(23, 3), (24, 0)].into_iter()));
        assert_eq!(
            paste_window([(24, 103), (25, 0), (26, 0)].into_iter()),
            Some(25)
        );
        assert_eq!(paste_window([(27, 24), (28, 101)].into_iter()), None);
    }

    /// 兜底决策（M22 规则 16）：本进程报引擎错误才交给子进程；子进程成功才认定本进程失效，之后只走子进程
    #[test]
    fn fallback_decisions() {
        use std::cell::Cell;
        let engine = |m: &str| Err::<u32, _>(OcrError::Engine(m.into()));
        let calls = Cell::new(0);
        let child = |r: Result<u32, OcrError>| {
            calls.set(calls.get() + 1);
            r
        };

        // 本进程成功：不起子进程
        let flag = AtomicBool::new(false);
        calls.set(0);
        assert!(matches!(
            with_fallback(&flag, || Ok(1), || child(Ok(9))),
            Ok(1)
        ));
        assert_eq!(calls.get(), 0);
        assert!(!flag.load(Ordering::Relaxed));

        // 本进程引擎错误、子进程成功：返回子进程结果，认定失效
        assert!(matches!(
            with_fallback(&flag, || engine("a"), || Ok(2)),
            Ok(2)
        ));
        assert!(flag.load(Ordering::Relaxed));

        // 子进程也失败：返回本进程原错误，不认定失效
        let flag = AtomicBool::new(false);
        let r = with_fallback(&flag, || engine("a"), || engine("b"));
        assert!(matches!(r, Err(OcrError::Engine(m)) if m == "a"));
        assert!(!flag.load(Ordering::Relaxed));

        // 解不开的图：不起子进程
        calls.set(0);
        let r = with_fallback(&flag, || Err::<u32, _>(OcrError::Decode), || child(Ok(9)));
        assert!(matches!(r, Err(OcrError::Decode)));
        assert_eq!(calls.get(), 0);

        // 已认定失效：本进程不再识别，直接走子进程
        let flag = AtomicBool::new(true);
        let local = Cell::new(0);
        let r = with_fallback(
            &flag,
            || {
                local.set(local.get() + 1);
                Ok(1)
            },
            || Ok(3),
        );
        assert!(matches!(r, Ok(3)));
        assert_eq!(local.get(), 0);
    }

    /// 子进程限时（M22 规则 16）：降过优先级的后台线程等 60 秒，有人等着的（截图识字、改字）等 20 秒
    #[test]
    fn child_timeout_by_thread() {
        let waited = std::thread::spawn(child_timeout).join().unwrap();
        assert_eq!(waited, std::time::Duration::from_secs(20));
        let background = std::thread::spawn(|| {
            lower_thread_priority();
            child_timeout()
        })
        .join()
        .unwrap();
        assert_eq!(background, std::time::Duration::from_secs(60));
    }

    /// 子进程输出还原成识别结果（M22 规则 16）：decode 还原成解码失败，其余错误与看不懂的输出都是引擎错误
    #[test]
    fn child_output_maps_errors() {
        let r = from_child::<Option<OcrText>>(br#"{"Err":"decode"}"#);
        assert!(matches!(r, Err(OcrError::Decode)));
        let r = from_child::<Option<OcrText>>(br#"{"Err":"other"}"#);
        assert!(matches!(r, Err(OcrError::Engine(_))));
        let r = from_child::<Option<OcrText>>(b"garbage");
        assert!(matches!(r, Err(OcrError::Engine(_))));
        let r = from_child::<Option<OcrText>>(br#"{"Ok":null}"#);
        assert!(matches!(r, Ok(None)));
    }

    #[test]
    fn front_app_skips_self() {
        // 前台是 xPaste 自己（更新窗口、文件框、Pro 窗口）：不看它的窗口，健康管家、晾衣绳的浮层会被当成全屏窗口
        assert_eq!(other_front(42, 42), None);
        assert_eq!(other_front(42, 7), Some(42));
    }

    #[test]
    fn idle_seconds_is_sane() {
        assert!(idle_seconds() < 365 * 24 * 3600);
    }

    #[test]
    fn hardware_id_is_stable_uuid() {
        let id = hardware_id().expect("读得到 IOPlatformUUID");
        assert_eq!(id.len(), 36);
        assert_eq!(hardware_id().as_deref(), Some(id.as_str()));
        assert!(device_name().is_none_or(|n| !n.trim().is_empty()));
    }
    use objc2_core_graphics::kCGColorSpaceLinearSRGB;

    /// 取各类事件里最近的一次；从没有过（系统报极大值）或无效值不算（M23 规则 13）
    #[test]
    fn input_age_takes_the_most_recent_valid() {
        assert_eq!(
            input_age([5.0, 1e10, 0.5, f64::NAN, -1.0]),
            Some(Duration::from_millis(500))
        );
        assert_eq!(input_age([1e10, f64::INFINITY]), None);
    }

    /// 隐藏窗口时取消（code 1）与用户取消一样返回 Download：命令照常结束、下载标记经守卫复位，前端按取消处理（M26 规则 17）。
    #[test]
    fn prepare_cancel_maps_to_download() {
        assert_eq!(prepare_status(Some(0)), Ok(PackStatus::Installed));
        assert_eq!(prepare_status(Some(1)), Ok(PackStatus::Download));
        assert_eq!(prepare_status(Some(2)), Err(SysTranslateError::Failed));
        assert_eq!(prepare_status(None), Err(SysTranslateError::Failed));
        // 没有进行中的下载时取消什么都不做
        translate_prepare_cancel(0);
    }

    #[test]
    fn unreadable_file_paths_fall_back_to_bitmap() {
        let png = Flavor {
            item: 0,
            format: "public.png".into(),
            data: vec![1, 2, 3],
        };
        let gone = PathBuf::from("/nonexistent/wechat-temp.jpg");
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        assert!(!usable_file(
            &home.join("Library/Containers/com.tencent.xinWeChat/Data/a.jpg")
        ));
        assert!(!usable_file(&home.join(
            "Library/Group Containers/5A4RE8SF68.com.tencent.xinWeChat/a.jpg"
        )));
        let file_url = Flavor {
            item: 0,
            format: "public.file-url".into(),
            data: b"file:///nonexistent/wechat-temp.jpg".to_vec(),
        };
        let mut s = Snapshot {
            flavors: vec![png.clone(), file_url],
            file_paths: vec![gone.clone()],
            ..Default::default()
        };
        prefer_bitmap_over_unreadable_files(&mut s);
        assert!(s.file_paths.is_empty());
        assert_eq!(s.bitmap, Some(vec![1, 2, 3]));
        // 失效的文件引用不随记录写回剪切板
        assert_eq!(s.flavors, vec![png.clone()]);
        // 有一个能读就按文件记
        let readable = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let mut s = Snapshot {
            flavors: vec![png],
            file_paths: vec![gone.clone(), readable],
            ..Default::default()
        };
        prefer_bitmap_over_unreadable_files(&mut s);
        assert_eq!(s.file_paths.len(), 2);
        assert!(s.bitmap.is_none());
        // 没有位图时保留路径
        let mut s = Snapshot {
            file_paths: vec![gone],
            ..Default::default()
        };
        prefer_bitmap_over_unreadable_files(&mut s);
        assert_eq!(s.file_paths.len(), 1);
    }

    #[test]
    fn oriented_size_swaps_on_quarter_turn() {
        assert_eq!(oriented_size(1920.0, 1080.0, 1.0, 0.0), (1920, 1080));
        assert_eq!(oriented_size(1920.0, 1080.0, 0.0, 1.0), (1080, 1920)); // 竖拍 90°
        assert_eq!(oriented_size(1920.0, 1080.0, 0.0, -1.0), (1080, 1920)); // 270°
        assert_eq!(oriented_size(1920.0, 1080.0, -1.0, 0.0), (1920, 1080)); // 180°
    }

    #[test]
    fn png_flavors_is_public_png() {
        let f = png_flavors(vec![1, 2, 3]);
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].item, f[0].format.as_str()), (0, "public.png"));
        assert_eq!(f[0].data, [1, 2, 3]);
    }

    #[test]
    fn srgb_rgba_converts_colour_space_and_unpremultiplies() {
        // 线性 sRGB 的 50% 灰转到 sRGB 约为 188；半透明纯红线性与 sRGB 相同，还原预乘后不变
        let src = [128u8, 128, 128, 255, 255, 0, 0, 128];
        let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&src))).unwrap();
        // SAFETY: AppKit 导出的常量，进程内一直有效
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceLinearSRGB })).unwrap();
        // SAFETY: 尺寸与 RGBA8 缓冲一致；decode 传 null
        let img = unsafe {
            CGImage::new(
                2,
                1,
                8,
                32,
                8,
                Some(&space),
                CGBitmapInfo(CGImageAlphaInfo::Last.0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
        .unwrap();
        let out = srgb_rgba(&img, 2, 1).unwrap();
        assert!((186..=190).contains(&out[0]), "{out:?}");
        assert_eq!((out[0], out[3]), (out[1], 255));
        assert!(
            out[4] >= 253 && out[5] <= 1 && out[6] <= 1 && out[7] == 128,
            "{out:?}"
        );
    }

    #[test]
    fn installed_apps_lists_display_names() {
        let apps = installed_apps();
        assert!(
            apps.iter().any(|n| n == "Safari"),
            "{} 项里没有 Safari",
            apps.len()
        );
        assert!(apps.iter().all(|n| !n.is_empty() && !n.ends_with(".app")));
    }

    #[test]
    fn round_fps_drops_non_finite() {
        assert_eq!(round_fps(29.970_03), 29.97);
        assert_eq!(round_fps(60.0), 60.0);
        assert_eq!(round_fps(f32::NAN), 0.0);
        assert_eq!(round_fps(0.0), 0.0);
    }

    #[test]
    #[ignore = "需要 XPASTE_SAMPLE_VIDEO（见执行说明的 ffmpeg 命令）"]
    fn reads_sample_video() {
        let p = std::path::PathBuf::from(std::env::var("XPASTE_SAMPLE_VIDEO").unwrap());
        let m = video_meta(&p).unwrap();
        assert!((m.duration_sec - 3.0).abs() < 0.1);
        assert_eq!(
            (m.w, m.h, m.fps, m.codec.as_str()),
            (640, 360, 30.0, "H.264")
        );
        let png = video_poster(&p, 320).unwrap();
        let wh = |o: usize| u32::from_be_bytes(png[o..o + 4].try_into().unwrap());
        assert_eq!((wh(16), wh(20)), (320, 180)); // PNG IHDR 宽高
        assert!(video_meta(std::path::Path::new("/definitely/missing.mp4")).is_none());
    }
}
