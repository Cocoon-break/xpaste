use std::cell::{Cell, OnceCell};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{
    CloseHandle, GlobalFree, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, PROPERTYKEY,
    RECT, RPC_E_CHANGED_MODE, SIZE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC,
    GetDIBits, GetMonitorInfoW, GetObjectW, HBITMAP, HDC, HMONITOR, MONITORINFO, ROP_CODE,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::Storage::EnhancedStorage::{
    PKEY_Media_Duration, PKEY_Video_Compression, PKEY_Video_FourCC, PKEY_Video_FrameHeight,
    PKEY_Video_FrameRate, PKEY_Video_FrameWidth, PKEY_Video_Orientation,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32,
    PropVariantToUInt64,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoIncrementMTAUsage,
    CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, EnumClipboardFormats,
    GetClipboardData, GetClipboardFormatNameW, GetClipboardOwner, GetClipboardSequenceNumber,
    OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW,
};
use windows::Win32::System::SystemInformation::{GetTickCount, OSVERSIONINFOW};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, GetThreadId, OpenProcess,
    OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::System::Variant::VT_EMPTY;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::Ime::{IME_CMODE_NATIVE, ImmGetDefaultIMEWnd};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, GetLastInputInfo, INPUT, INPUT_0,
    INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, LASTINPUTINFO, MAPVK_VK_TO_VSC, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW,
    SendInput, ToUnicodeEx, VIRTUAL_KEY, VK_CAPITAL, VK_CONTROL, VK_INSERT, VK_LBUTTON,
    VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RBUTTON, VK_RCONTROL, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::Shell::PropertiesSystem::{
    GPS_DEFAULT, IPropertyStore, SHGetPropertyStoreFromParsingName,
};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA,
    IShellItemImageFactory, IShellLinkW, SHAppBarMessage, SHCreateItemFromParsingName,
    SHDefExtractIconW, SIIGBF_THUMBNAILONLY, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyIcon, DispatchMessageW,
    EVENT_SYSTEM_FOREGROUND, EnumWindows, GWL_EXSTYLE, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetIconInfo, GetMessageW, GetWindowLongW, GetWindowTextLengthW,
    GetWindowThreadProcessId, HC_ACTION, HICON, HOOKPROC, HWND_MESSAGE, ICONINFO,
    InternalGetWindowText, IsIconic, IsWindow, IsWindowVisible, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
    LLMHF_INJECTED, MONITORINFOF_PRIMARY, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, RegisterClassW, SMTO_ABORTIFHUNG, SW_HIDE, SW_SHOWNOACTIVATE,
    SendMessageTimeoutW, SetForegroundWindow, SetWindowDisplayAffinity, SetWindowsHookExW,
    ShowWindow, UnhookWindowsHookEx, WDA_EXCLUDEFROMCAPTURE, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWS_HOOK_ID, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    WM_CLIPBOARDUPDATE, WM_IME_CONTROL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_USER, WM_XBUTTONDOWN, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, Error, HSTRING, Interface, PCWSTR, PWSTR, w};
use xpaste_core::capture::MAX_FLAVOR_BYTES;
use xpaste_core::{AppInfo, Flavor, Snapshot};

#[path = "windows_stream.rs"]
mod windows_stream;
pub(crate) use windows_stream::start_native_stream;

use crate::decode::normalize_newlines;
use crate::record::{MicAccess, RecordOptions, RecordOutcome};
use crate::winfmt::{
    Foreground, SCROLL_MARK, VideoProps, bgra_to_opaque_rgba, bgra_to_png, bgra_to_png_within,
    bitmap_from_flavors, cf_html_fragment, file_description_query, foreground_target,
    formats_to_read, is_desktop_class, is_shell_tray_class, is_user_input, join_ocr_words,
    parse_hdrop, png_to_dib, rotate_rect, standard_format_id, standard_format_name,
    video_meta_from_props, words_to_line, write_bytes,
};
use crate::{
    Frame, OcrError, OcrLine, OcrText, PIN_TITLE_PREFIX, PackStatus, PasteBlock, PlatformError,
    SysTranslateError, WinRect,
};

pub const OS: &str = "windows";

thread_local! {
    /// 只在监听线程里设置一次，供窗口过程回调。
    static ON_CHANGE: OnceCell<Box<dyn Fn(u64)>> = const { OnceCell::new() };
}

pub fn change_count() -> u64 {
    // SAFETY: 无参数、无副作用
    unsafe { GetClipboardSequenceNumber() as u64 }
}

/// 起常驻线程：message-only 窗口 + `AddClipboardFormatListener`，收到 `WM_CLIPBOARDUPDATE` 时回调。
pub fn watch(on_change: impl Fn(u64) + Send + 'static) {
    let spawned = thread::Builder::new()
        .name("xpaste-clipboard-watch".into())
        .spawn(move || {
            ON_CHANGE.with(|c| {
                let _ = c.set(Box::new(on_change));
            });
            if let Err(e) = listen() {
                log::error!("剪切板监听启动失败：{e}");
            }
        });
    if let Err(e) = spawned {
        log::error!("剪切板监听线程启动失败：{e}");
    }
}

fn listen() -> windows::core::Result<()> {
    let class = w!("XPasteClipboardWatch");
    // SAFETY: 参数都是本函数内的有效值；窗口与消息循环属于当前线程
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(PCWSTR::null())?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            PCWSTR::null(),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )?;
        AddClipboardFormatListener(hwnd)?;
        // 前台切换钩子借用本线程的消息循环（WINEVENT_OUTOFCONTEXT 的回调由它分发），不另起线程
        if let Some(h) = foreground_window() {
            LAST_EXTERNAL.store(h, Ordering::Relaxed);
        }
        if SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
        .is_invalid()
        {
            log::warn!("前台切换钩子安装失败");
        }
        let mut msg = MSG::default();
        // GetMessageW 出错返回 -1，只有 > 0 才继续
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

thread_local! {
    /// 监听线程上最后处理过的剪切板序号
    static HANDLED: std::cell::Cell<u64> = const { std::cell::Cell::new(u64::MAX) };
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        // Office、远程桌面等一次复制分几轮写，连发几次通知：等一下再读序号，排着的几条读到的是同一个，只处理一次
        // （不然使用次数虚高、传送带收两件、昂贵的读取跑几遍）
        thread::sleep(Duration::from_millis(40));
        let seq = change_count();
        if HANDLED.with(|h| h.replace(seq)) == seq {
            return LRESULT(0);
        }
        ON_CHANGE.with(|c| {
            if let Some(f) = c.get() {
                f(seq);
            }
        });
        // 读的时候来源应用才渲染出延迟的格式，序号又加了一：这一下不是新的复制，跟着来的通知不再处理
        HANDLED.with(|h| h.set(change_count()));
        return LRESULT(0);
    }
    // SAFETY: 原样转发给系统默认窗口过程
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// 打开剪切板期间持有；离开作用域时一定 `CloseClipboard`。
struct ClipboardGuard;

impl ClipboardGuard {
    fn open() -> Result<Self, PlatformError> {
        // 复制的那一刻系统的剪切板历史（Win+V）、远程桌面、别的剪切板工具都在开剪切板：逐次加长间隔，
        // 最多约 0.7 s（原来 5 × 20 ms 常常错过，这次复制就丢了）
        for attempt in 0..8u64 {
            // SAFETY: 不关联窗口打开剪切板，成功后由 Drop 关闭
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Self);
            }
            if attempt < 7 {
                thread::sleep(Duration::from_millis(20 * (attempt + 1)));
            }
        }
        Err(PlatformError::Clipboard("剪切板被其他程序占用".into()))
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: 只有 open 成功才会构造本结构
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// 读取某格式的全局内存块。调用方必须持有 `ClipboardGuard`。
fn with_global<R>(_guard: &ClipboardGuard, format: u32, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    // SAFETY: 剪切板已打开；锁定期间内存有效，读完立即解锁
    unsafe {
        let handle = GetClipboardData(format).ok()?;
        if handle.is_invalid() {
            return None;
        }
        let hglobal = HGLOBAL(handle.0);
        let ptr = GlobalLock(hglobal) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let out = f(std::slice::from_raw_parts(ptr, GlobalSize(hglobal)));
        // 锁计数归零时也返回 Err（错误码 NO_ERROR），忽略
        let _ = GlobalUnlock(hglobal);
        Some(out)
    }
}

/// 文件还在、且不在系统临时目录里（别的应用随手放、很快会删的）
fn usable_file(p: &std::path::Path) -> bool {
    !p.starts_with(std::env::temp_dir()) && p.exists()
}

/// `skip_sensitive` 为真时，敏感内容只返回标记、不读取内容；为假时照常读取，仍标记 `sensitive`。
///
/// 读取全部格式（`winfmt::formats_to_read` 筛过的）会触发来源应用的延迟渲染；
/// 卡顿明显时改为白名单（设计 §15），观测点是超过 100 ms 时的 info 日志。
pub fn read_snapshot(skip_sensitive: bool) -> Result<Option<Snapshot>, PlatformError> {
    let started = Instant::now();
    let source = frontmost_app();
    let guard = ClipboardGuard::open()?;
    // SAFETY: 参数为静态宽字符串
    let (exclude, history) = unsafe {
        (
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
        )
    };
    // SAFETY: 参数为静态宽字符串。KeePass 一类老的密码工具只放这个标记
    let viewer_ignore = unsafe { RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")) };
    let mut formats = Vec::new();
    let mut format = 0;
    loop {
        // SAFETY: 剪切板已打开
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        formats.push(format);
    }
    if formats.is_empty() {
        return Ok(None);
    }
    let sensitive = formats.contains(&exclude)
        || formats.contains(&viewer_ignore)
        || (formats.contains(&history)
            && with_global(&guard, history, crate::decode::dword_is_zero) == Some(true));
    if sensitive && skip_sensitive {
        return Ok(Some(Snapshot {
            sensitive: true,
            source,
            ..Default::default()
        }));
    }
    let named: Vec<(u32, String)> = formats
        .iter()
        .filter_map(|&id| Some((id, format_name(id)?)))
        .collect();
    let mut flavors = Vec::new();
    for (id, name) in formats_to_read(&named) {
        let data = with_global(&guard, id, |b| {
            if b.len() > MAX_FLAVOR_BYTES {
                log::debug!("跳过过大的格式 {name} {} 字节", b.len());
                None
            } else if id == u32::from(CF_UNICODETEXT.0) {
                Some(crate::decode::utf16le_cstr(b).1)
            } else {
                Some(b.to_vec())
            }
        });
        if let Some(Some(data)) = data {
            flavors.push(Flavor {
                item: 0,
                format: name,
                data,
            });
        }
    }
    drop(guard);
    let first = |name: &str| flavors.iter().find(|f| f.format == name);
    let text = first("CF_UNICODETEXT")
        .map(|f| normalize_newlines(&crate::decode::utf16le_cstr(&f.data).0));
    let html = first("HTML Format").and_then(|f| cf_html_fragment(&f.data));
    let mut file_paths = Vec::new();
    for p in first("CF_HDROP")
        .map(|f| parse_hdrop(&f.data))
        .unwrap_or_default()
    {
        if !file_paths.contains(&p) {
            file_paths.push(p);
        }
    }
    // Firefox“复制图片”、聊天软件复制图片时同时给位图和一个临时文件路径：临时文件很快被删，按文件记就预览、粘贴不了。
    // 有位图且路径都不可用（不存在，或在系统临时目录里）时丢掉路径按位图记（同 macOS，M02 规则 4 补充）。
    // 没有位图就不碰文件：网络盘上的路径查一次可能很慢
    if !file_paths.is_empty()
        && flavors
            .iter()
            .any(|f| matches!(f.format.as_str(), "PNG" | "CF_DIB" | "CF_DIBV5"))
        && !file_paths.iter().any(|p| usable_file(p))
    {
        file_paths.clear();
        flavors.retain(|f| !matches!(f.format.as_str(), "CF_HDROP" | "FileNameW" | "FileName"));
    }
    let bitmap = file_paths
        .is_empty()
        .then(|| bitmap_from_flavors(&flavors))
        .flatten();
    let ms = started.elapsed().as_millis();
    if ms > 100 {
        let total: usize = flavors.iter().map(|f| f.data.len()).sum();
        log::info!("读取剪切板 formats={} bytes={total} ms={ms}", flavors.len());
    }
    Ok(Some(Snapshot {
        flavors,
        text,
        html,
        file_paths,
        bitmap,
        sensitive,
        source,
        ..Default::default()
    }))
}

/// 格式 id 对应的名字：预定义格式查表，注册格式问系统；私有 / GDI 对象区间取不到名字，返回 `None`。
fn format_name(id: u32) -> Option<String> {
    if let Some(name) = standard_format_name(id) {
        return Some(name.into());
    }
    let mut buf = [0u16; 256];
    // SAFETY: buf 是本地缓冲区，长度随切片传入
    let len = unsafe { GetClipboardFormatNameW(id, &mut buf) };
    (len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

/// 剪切板所有者窗口所属进程；取不到时用前台窗口。
pub fn frontmost_app() -> Option<AppInfo> {
    // SAFETY: 只读查询
    let owner = unsafe { GetClipboardOwner() }
        .ok()
        .filter(|h| !h.is_invalid());
    owner
        .and_then(app_of_window)
        .or_else(|| app_of_window(unsafe { GetForegroundWindow() }))
}

/// 窗口所属应用的名称（同 `frontmost_app().name` 的口径）；窗口失效、取不到时为 None
pub fn window_app_name(hwnd: isize) -> Option<String> {
    app_of_window(HWND(hwnd as *mut _)).map(|a| a.name)
}

fn app_of_window(hwnd: HWND) -> Option<AppInfo> {
    if hwnd.is_invalid() {
        return None;
    }
    let id = exe_of_pid(window_pid(hwnd)?)?;
    Some(AppInfo {
        name: app_name(&id),
        id,
    })
}

fn window_pid(hwnd: HWND) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: pid 指向本地变量；hwnd 失效时调用失败、pid 保持 0
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32)) };
    (pid != 0).then_some(pid)
}

/// 进程的 exe 完整路径。
fn exe_of_pid(pid: u32) -> Option<String> {
    // SAFETY: 进程句柄用完即关；buf 是本地缓冲区，len 为其容量
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// 应用名称（`frontmost_app().name` 与 `installed_apps` 共用）：`FileDescription`，没有时用不带扩展名的文件名。
fn app_name(exe: &str) -> String {
    file_description(exe).unwrap_or_else(|| {
        Path::new(exe)
            .file_stem()
            .map_or_else(|| exe.to_owned(), |s| s.to_string_lossy().into_owned())
    })
}

/// exe 版本资源里的 `FileDescription`（按第一个语言 / 代码页取）；没有或为空时返回 `None`。
fn file_description(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let path = PCWSTR(wide.as_ptr());
    // SAFETY: path 以 NUL 结尾，调用期间有效；VerQueryValueW 返回的指针指向 data 内部，
    // 只在 data 存活期间按其返回的长度读取
    unsafe {
        let size = GetFileVersionInfoSizeW(path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(path, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |sub: PCWSTR| {
            let mut ptr = std::ptr::null_mut();
            let mut len = 0u32;
            (VerQueryValueW(data.as_ptr().cast(), sub, &mut ptr, &mut len).as_bool()
                && !ptr.is_null())
            .then_some((ptr, len as usize))
        };
        let translation = query(w!(r"\VarFileInfo\Translation")).map_or(&[][..], |(p, len)| {
            std::slice::from_raw_parts(p as *const u8, len)
        });
        let sub: Vec<u16> = file_description_query(translation)
            .encode_utf16()
            .chain([0])
            .collect();
        // 字符串值的长度按 WCHAR 计，可能含结尾 NUL
        let (p, len) = query(PCWSTR(sub.as_ptr()))?;
        let chars = std::slice::from_raw_parts(p as *const u16, len);
        let end = chars.iter().position(|&c| c == 0).unwrap_or(len);
        let name = String::from_utf16_lossy(&chars[..end]).trim().to_owned();
        (!name.is_empty()).then_some(name)
    }
}

/// 清空剪切板后按 `format` 名逐个写回，返回写入后的序号；`item` 在 Windows 上忽略
/// （多文件本来就在一个 `CF_HDROP` 里）。只写 `read_snapshot` 存下的 HGLOBAL 格式，GDI 句柄格式读时已滤掉。
///
/// `OpenClipboard(None)` 后 `EmptyClipboard` 会把剪切板所有者设为空，文档说此时 `SetClipboardData`
/// 可能失败；若 Windows 上往返验收（`阶段6-W1`）失败，改为用监听线程的 message-only 窗口作所有者。
/// 一个格式都没写成时返回错误，但剪切板已经清空（与 macOS 的 `clearContents` 相同），原有内容不会恢复。
pub fn write(flavors: &[Flavor]) -> Result<u64, PlatformError> {
    if flavors.iter().all(|f| f.format.is_empty()) {
        return Err(PlatformError::Clipboard("没有可写入的格式".into()));
    }
    // 有 PNG 的记录不存位图（`formats_to_read`）：写回时补一份，只认位图的老应用照样能贴
    let dib = (!flavors
        .iter()
        .any(|f| matches!(f.format.as_str(), "CF_DIB" | "CF_DIBV5")))
    .then(|| flavors.iter().find(|f| f.format == "PNG"))
    .flatten()
    .and_then(|f| crate::winfmt::png_to_dib(&f.data))
    .map(|data| Flavor {
        item: 0,
        format: "CF_DIB".into(),
        data,
    });
    let flavors: Vec<&Flavor> = flavors.iter().chain(dib.as_ref()).collect();
    let guard = ClipboardGuard::open()?;
    // SAFETY: 剪切板已打开
    unsafe { EmptyClipboard() }
        .map_err(|e| PlatformError::Clipboard(format!("清空剪切板失败：{e}")))?;
    let mut written = 0;
    for f in flavors
        .iter()
        .filter(|f| !f.format.is_empty() && f.format != crate::winfmt::DROP_EFFECT)
    {
        let id = standard_format_id(&f.format).unwrap_or_else(|| {
            let wide: Vec<u16> = f.format.encode_utf16().chain([0]).collect();
            // SAFETY: wide 以 NUL 结尾，调用期间有效
            unsafe { RegisterClipboardFormatW(PCWSTR(wide.as_ptr())) }
        });
        if id == 0 {
            log::debug!("跳过无法注册的格式 {}", f.format);
            continue;
        }
        match set_global(&guard, id, &write_bytes(id, &f.data)) {
            Ok(()) => written += 1,
            Err(e) => log::debug!("写入格式 {} 失败：{e}", f.format),
        }
    }
    drop(guard);
    if written == 0 {
        return Err(PlatformError::Clipboard("写入剪切板失败".into()));
    }
    Ok(change_count())
}

/// 把 `bytes` 拷进新分配的全局内存块并 `SetClipboardData`。调用方必须持有 `ClipboardGuard` 且已 `EmptyClipboard`。
/// 补 NUL、空数据补 1 字节由调用方经 `winfmt::write_bytes` 处理；这里的 `max(1)` 只是兜底，0 字节的块锁不住。
fn set_global(_guard: &ClipboardGuard, id: u32, bytes: &[u8]) -> Result<(), PlatformError> {
    let err = |what: &str, e: Error| PlatformError::Clipboard(format!("{what}：{e}"));
    // SAFETY: 剪切板已打开；内存块不小于拷贝长度；SetClipboardData 成功后所有权归系统，失败时自行释放
    unsafe {
        let hglobal = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len().max(1))
            .map_err(|e| err("分配内存失败", e))?;
        let ptr = GlobalLock(hglobal) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hglobal));
            return Err(PlatformError::Clipboard("锁定内存失败".into()));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(hglobal);
        if let Err(e) = SetClipboardData(id, Some(HANDLE(hglobal.0))) {
            let _ = GlobalFree(Some(hglobal));
            return Err(err("写入剪切板失败", e));
        }
    }
    Ok(())
}

/// `app_id` 是 exe 路径：取 64 px 图标转 PNG；单色图标（无彩色位图）返回 `None`。
/// ponytail: alpha 全零的老图标按不透明处理，有反馈再按 hbmMask 抠图
pub fn app_icon(app_id: &str) -> Option<Vec<u8>> {
    let wide: Vec<u16> = app_id.encode_utf16().chain([0]).collect();
    let mut icon = HICON::default();
    // SAFETY: wide 以 NUL 结尾；icon 指向本地变量，成功后由下面 DestroyIcon 释放
    let hr = unsafe { SHDefExtractIconW(PCWSTR(wide.as_ptr()), 0, 0, Some(&mut icon), None, 64) };
    if hr.is_err() || icon.is_invalid() {
        return None;
    }
    let mut info = ICONINFO::default();
    // SAFETY: icon 有效；GetIconInfo 成功时创建的两张位图由本函数 DeleteObject，图标最后 DestroyIcon
    unsafe {
        let png = GetIconInfo(icon, &mut info)
            .ok()
            .and_then(|()| bitmap_bgra(info.hbmColor))
            .and_then(|(w, h, px)| bgra_to_png(w, h, &px));
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask.into());
        }
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor.into());
        }
        let _ = DestroyIcon(icon);
        png
    }
}

/// 位图读成自上而下的 32 位 BGRA，返回（宽，高，像素）。位图由调用方释放。
fn bitmap_bgra(color: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    if color.is_invalid() {
        return None;
    }
    let mut bm = BITMAP::default();
    // SAFETY: bm 是本地变量，大小随参数传入
    let got = unsafe {
        GetObjectW(
            color.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast()),
        )
    };
    let (w, h) = (
        u32::try_from(bm.bmWidth).ok()?,
        u32::try_from(bm.bmHeight).ok()?,
    );
    if got == 0 || w == 0 || h == 0 {
        return None;
    }
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bm.bmWidth,
            biHeight: -bm.bmHeight, // 负高度：自上而下
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; w as usize * h as usize * 4];
    // SAFETY: 屏幕 DC 用完即释放；bgra 正好容纳 h 行 32 位像素（32 位行天然 4 字节对齐）；
    // 32 位 BI_RGB 不写颜色表，BITMAPINFO 里的一项 bmiColors 足够
    let lines = unsafe {
        let dc = GetDC(None);
        let n = GetDIBits(
            dc,
            color,
            0,
            h,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        n
    };
    (lines == h as i32).then_some((w, h, bgra))
}

/// 进程是否以提升权限运行；读不到令牌时返回 `None`。
fn is_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    // SAFETY: 输出参数都指向本地变量；令牌句柄用完即关
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut core::ffi::c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        ok.ok()?;
    }
    Some(elevation.TokenIsElevated != 0)
}

/// 目标窗口进程权限高于本进程时 `Elevated`（读不到目标令牌也按提升处理）。
pub fn can_paste(target: Option<isize>) -> PasteBlock {
    let Some(hwnd) = target.map(|h| HWND(h as *mut _)) else {
        return PasteBlock::None;
    };
    // SAFETY: 伪句柄，无需关闭
    if is_elevated(unsafe { GetCurrentProcess() }) == Some(true) {
        return PasteBlock::None;
    }
    let mut pid = 0u32;
    // SAFETY: pid 指向本地变量；进程句柄用完即关
    let target_elevated = unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32));
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(process) if pid != 0 => {
                let e = is_elevated(process);
                let _ = CloseHandle(process);
                e
            }
            Ok(process) => {
                let _ = CloseHandle(process);
                None
            }
            Err(_) => None,
        }
    };
    if target_elevated == Some(false) {
        PasteBlock::None
    } else {
        PasteBlock::Elevated
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                ..Default::default()
            },
        },
    }
}

/// 把窗口切到前台；本进程须是前台进程（系统的前台锁规则），hwnd 失效时什么也不做。
pub fn activate_window(hwnd: isize) {
    // SAFETY: hwnd 失效时调用失败而不会崩溃
    unsafe {
        let _ = SetForegroundWindow(HWND(hwnd as *mut _));
    }
}

/// 显示窗口但不激活它，前台窗口与键盘不变（划词卡片的提示，M26 规则 19）。
/// tao 只在建窗口时按 `focused(false)` 用 SW_SHOWNOACTIVATE，之后的 `show()` 都是会激活的 SW_SHOW。hwnd 失效时什么也不做。
pub fn show_no_activate(hwnd: isize) {
    // SAFETY: hwnd 失效时调用失败而不会崩溃；返回值是之前是否可见，不是错误
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut _), SW_SHOWNOACTIVATE);
    }
}

/// 隐藏窗口。经 `show_no_activate` 显示的窗口要用它收起：tao 不知道窗口已显示，`hide()` 比对自己的可见标记后什么也不做。
/// hwnd 失效时什么也不做。
pub fn hide_window(hwnd: isize) {
    // SAFETY: 同 show_no_activate
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut _), SW_HIDE);
    }
}

/// 窗口客户区在屏幕上的矩形 (x, y, w, h)，物理像素（同 `pointer_position`）。只读查询，不发消息，任何线程都能调；hwnd 失效时为 None。
pub fn client_screen_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let h = HWND(hwnd as *mut _);
    let mut r = RECT::default();
    let mut p = POINT::default();
    // SAFETY: r、p 是本地变量；hwnd 失效时调用失败
    unsafe {
        GetClientRect(h, &mut r).ok()?;
        ClientToScreen(h, &mut p).ok().ok()?;
    }
    Some((p.x, p.y, r.right - r.left, r.bottom - r.top))
}

/// 窗口此刻的缩放（DPI / 96），页面的 devicePixelRatio 跟着它。只读查询，任何线程都能调；hwnd 失效时为 None。
pub fn window_scale(hwnd: isize) -> Option<f64> {
    // SAFETY: 只读查询；hwnd 失效时返回 0
    let dpi = unsafe { GetDpiForWindow(HWND(hwnd as *mut _)) };
    (dpi > 0).then(|| f64::from(dpi) / 96.0)
}

/// 把已经显示着的窗口提到同一层（置顶窗口在置顶的那些里）最上面，不激活、不动位置尺寸。
/// `ShowWindow(SW_SHOWNOACTIVATE)` 不改已显示窗口的上下顺序。hwnd 失效时什么也不做。
pub fn raise_no_activate(hwnd: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    // SAFETY: hwnd 失效时调用失败而不会崩溃
    unsafe {
        let _ = SetWindowPos(
            HWND(hwnd as *mut _),
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// 把窗口的客户区一次摆到屏幕上 (x, y)、大小 `cx`×`cy`（物理像素，同 `pointer_position`），不分两步（先挪再改尺寸时
/// 贴图滚轮缩放、贴着屏幕右边改宽都会跳一下），不激活、不动层级（M23 规则 9）。没关阴影的无边框窗口（贴图、表情包、改字，tao 默认）
/// 外框比客户区大一圈看不见的阴影边，按此刻外框与客户区四边之差补上，否则窗口小一圈、内容也偏开阴影边那么宽；
/// 关了阴影的窗口外框即客户区。挪到 DPI 不同的屏时系统发 WM_DPICHANGED，tao 会按新 DPI 把窗口尺寸再缩放一遍，
/// 阴影边宽度也随 DPI 变：这时重新量、按同一矩形再设一次（同屏不走第二次）。只在窗口所属线程（主线程）调用；hwnd 失效时什么也不做。
pub fn set_window_rect(hwnd: isize, x: i32, y: i32, cx: i32, cy: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    };
    let h = HWND(hwnd as *mut _);
    let set = || {
        let mut win = RECT::default();
        // SAFETY: win 是本地变量；hwnd 失效时调用失败
        let win = unsafe { GetWindowRect(h, &mut win) }
            .is_ok()
            .then_some([win.left, win.top, win.right, win.bottom]);
        let cli = client_screen_rect(hwnd).map(|(l, t, w, h)| [l, t, l + w, t + h]);
        let (x, y, w, h2) = crate::winfmt::window_rect_for_client(win, cli, x, y, cx, cy);
        // SAFETY: hwnd 失效时调用失败而不会崩溃；失败时窗口保持原样，不是要上报的错误
        unsafe {
            let _ = SetWindowPos(h, None, x, y, w, h2, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    };
    // SAFETY: 只读查询；hwnd 失效时返回 0
    let dpi = unsafe { GetDpiForWindow(h) };
    set();
    if unsafe { GetDpiForWindow(h) } != dpi {
        set();
    }
}

/// 浮层窗口（晾衣绳、传送带、搅拌机）不进 Alt+Tab：扩展样式补上 WS_EX_TOOLWINDOW、去掉 WS_EX_APPWINDOW；
/// 点它不激活（WS_EX_NOACTIVATE，同 macOS 不激活的面板）：点便签、卡片不抢走用户应用的前台和键盘，要键盘时由
/// `SetForegroundWindow` 明确去拿（M31 技术注意、M32）。tao 每次改窗口状态（显示、点穿）
/// 都按自己的标记整个重写扩展样式，所以另挂一个窗口子类，在 WM_STYLECHANGING 里每次改回来。窗口还没显示时、在它所在的线程（主线程）调用。
pub fn tool_window(hwnd: isize) {
    set_tool_style(hwnd, THROUGH_UNSET);
}

/// 子类的参考数据：点击穿透没经 `click_through` 设过（不动 tao 设的）、穿透、接收
const THROUGH_UNSET: usize = 0;
const THROUGH_ON: usize = 1;
const THROUGH_OFF: usize = 2;
const SEE_THROUGH: u32 = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;

/// 浮层窗口的扩展样式：带 WS_EX_TOOLWINDOW、WS_EX_NOACTIVATE，不带 WS_EX_APPWINDOW，点击穿透按 `through`（同 tao：分层 + 透明两位一起）
fn tool_ex_style(ex: u32, through: usize) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{WS_EX_APPWINDOW, WS_EX_NOACTIVATE};
    let ex = (ex | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) & !WS_EX_APPWINDOW.0;
    match through {
        THROUGH_ON => ex | SEE_THROUGH,
        THROUGH_OFF => ex & !SEE_THROUGH,
        _ => ex,
    }
}

/// 浮层窗口的点击穿透，不经 tao 的 `set_ignore_cursor_events`：浮层经 `show_no_activate` 上屏，tao 的可见标记仍是隐藏，
/// 它改任何窗口标记都会先 `ShowWindow(SW_HIDE)`，光标一碰到便签、按钮窗口就没了，点击落到下面的应用。
/// 记在子类里，之后 tao 重写扩展样式（显示、隐藏）时也保持。在窗口所在的线程（主线程）调用，同时带上 `tool_window` 的样式。
pub fn click_through(hwnd: isize, on: bool) {
    set_tool_style(hwnd, if on { THROUGH_ON } else { THROUGH_OFF });
}

fn set_tool_style(hwnd: isize, through: usize) {
    use windows::Win32::UI::Shell::SetWindowSubclass;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowLongW;
    let h = HWND(hwnd as *mut _);
    // SAFETY: hwnd 失效时调用失败而不会崩溃；子类回调是静态函数，随窗口销毁；同一子类再挂一次只换参考数据
    unsafe {
        let _ = SetWindowSubclass(h, Some(keep_tool_window), 1, through);
        let ex = tool_ex_style(GetWindowLongW(h, GWL_EXSTYLE) as u32, through);
        SetWindowLongW(h, GWL_EXSTYLE, ex as i32);
    }
}

/// 窗口不进 Alt+Tab（面板、划词卡片、截图遮罩、贴图、长截图边框）：同 `tool_window`，但不加 WS_EX_NOACTIVATE，
/// 这些窗口要拿前台和键盘。tao 给没有父窗口的窗口都加 WS_EX_APPWINDOW，`skip_taskbar` 只删任务栏按钮，Alt+Tab 里照样有。
/// 窗口所在的线程（主线程）调用。
pub fn hide_from_alt_tab(hwnd: isize) {
    use windows::Win32::UI::Shell::SetWindowSubclass;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowLongW, WS_EX_APPWINDOW};
    let h = HWND(hwnd as *mut _);
    // SAFETY: hwnd 失效时调用失败而不会崩溃；子类回调是静态函数，随窗口销毁
    unsafe {
        let _ = SetWindowSubclass(h, Some(keep_off_alt_tab), 2, 0);
        let ex = (GetWindowLongW(h, GWL_EXSTYLE) as u32 | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
        SetWindowLongW(h, GWL_EXSTYLE, ex as i32);
    }
}

unsafe extern "system" fn keep_off_alt_tab(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    use windows::Win32::UI::Shell::DefSubclassProc;
    use windows::Win32::UI::WindowsAndMessaging::{STYLESTRUCT, WM_STYLECHANGING, WS_EX_APPWINDOW};
    if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_EXSTYLE.0 {
        // SAFETY: WM_STYLECHANGING 的 lparam 指向系统给的 STYLESTRUCT，回调返回前有效
        let s = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
        s.styleNew = (s.styleNew | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
    }
    // SAFETY: 参数原样交给下一个处理者
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

unsafe extern "system" fn keep_tool_window(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    through: usize,
) -> LRESULT {
    use windows::Win32::UI::Shell::DefSubclassProc;
    use windows::Win32::UI::WindowsAndMessaging::{STYLESTRUCT, WM_STYLECHANGING};
    if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_EXSTYLE.0 {
        // SAFETY: WM_STYLECHANGING 的 lparam 指向系统给的 STYLESTRUCT，回调返回前有效
        let s = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
        s.styleNew = tool_ex_style(s.styleNew, through);
    }
    // SAFETY: 参数原样交给下一个处理者
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// 前台是全屏应用（全屏的视频、游戏、演示，或开着演示设置）：按系统决定要不要弹通知时的判断，不分哪块屏。读不到算不是。
pub fn fullscreen_app() -> bool {
    use windows::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };
    // SAFETY: 只读查询
    matches!(
        unsafe { SHQueryUserNotificationState() },
        Ok(s) if s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE
    )
}

/// 调用方在隐藏自有窗口之前已请求激活目标。这里仅等待，绝不再次抢回前台。
/// UIA 仅在阻塞线程调用，焦点对象不跨线程传递。
pub fn paste_with_cursor(
    target: Option<isize>,
    cursor_back: usize,
    still_current: impl Fn() -> bool,
) -> Result<(), PlatformError> {
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomation2};
    let unavailable = || PlatformError::Input("无法核验粘贴目标".into());
    let window = target.filter(|h| *h != 0).ok_or_else(unavailable)?;
    if !crate::wait_until(|| current_paste_window() == target, 10, 150) {
        return Err(unavailable());
    }
    let focus = native_focus().ok_or_else(unavailable)?;
    let com = ComGuard::init();
    // SAFETY: 所有 UIA 对象都在本线程创建并先于 _com 销毁。
    unsafe {
        // 自绘控件可能不支持 UIA。缺失时仍核验前台窗口、原生焦点和权限。
        let automation = com.as_ref().and_then(|_| {
            let uia =
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                    .ok()?;
            if let Ok(u2) = uia.cast::<IUIAutomation2>() {
                let _ = u2.SetConnectionTimeout(200);
                let _ = u2.SetTransactionTimeout(200);
            }
            let field = uia.GetFocusedElement().ok()?;
            Some((uia, field))
        });
        let same_field = || {
            let (uia, field) = automation.as_ref()?;
            if field.CurrentIsEnabled().is_ok_and(|b| !b.as_bool())
                || field.CurrentHasKeyboardFocus().is_ok_and(|b| !b.as_bool())
            {
                return Some(false);
            }
            let now = uia.GetFocusedElement().ok()?;
            uia.CompareElements(field, &now).ok().map(|b| b.as_bool())
        };
        let verified = |require_automation: bool| {
            let matches = same_field();
            (!require_automation || matches == Some(true))
                && crate::manual_focus_matches(focus, native_focus(), matches)
                && can_paste(Some(window)) == PasteBlock::None
                && current_paste_window() == target
        };
        // 只有确认不是密码框且能复核 UIA 元素时，才允许片段粘贴后的附加方向键。
        let can_move = || {
            !focus.1
                && automation
                    .as_ref()
                    .is_some_and(|(_, field)| field.CurrentIsPassword().is_ok_and(|b| !b.as_bool()))
        };
        let move_cursor = cursor_back > 0 && can_move();
        crate::manual_paste_checked(
            || verified(false),
            || {
                let ctrl_down = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
                crate::wait_until(
                    || !modifiers_down(),
                    10,
                    crate::paste_release_timeout_ms(ctrl_down),
                )
            },
            &still_current,
            || {
                if modifiers_down()
                    || current_paste_window() != target
                    || native_focus() != Some(focus)
                {
                    return Err(unavailable());
                }
                let v = VIRTUAL_KEY(u16::from(b'V'));
                send_ctrl(key(v, false), key(v, true))
            },
        )?;
        // 粘贴已成功，光标定位失败不能提示用户重复粘贴。沿用同一 UIA 控件核验。
        if move_cursor {
            thread::sleep(Duration::from_millis(50));
            if can_move() && verified(true) && !modifiers_down() && still_current() {
                let _ = send_left(cursor_back);
            }
        }
        Ok(())
    }
}

/// 发 Ctrl 按下、`down`、`up`、Ctrl 松开。
fn send_ctrl(down: INPUT, up: INPUT) -> Result<(), PlatformError> {
    send_inputs(&[key(VK_CONTROL, false), down, up, key(VK_CONTROL, true)])
}

/// 一次 `SendInput` 发出全部按键，没全发出去时报错。
fn send_inputs(inputs: &[INPUT]) -> Result<(), PlatformError> {
    // SAFETY: inputs 在调用期间有效，cbsize 为单个 INPUT 大小
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(PlatformError::Clipboard(format!(
            "模拟按键只发出 {sent}/{} 个：{}",
            inputs.len(),
            Error::from_thread()
        )));
    }
    Ok(())
}

/// 向前台窗口发 Ctrl+Insert（M26 规则 18）。不用 Ctrl+C：终端里没有选区时 Ctrl+C 是中断。
pub(crate) fn send_copy() -> Result<(), PlatformError> {
    send_ctrl(ext_key(VK_INSERT, false), ext_key(VK_INSERT, true))
}

/// 导航区的键（Insert、方向键等）：扫描码与扩展键标志一起带。只带扫描码会被当成小键盘上的键
///（Ctrl+小键盘 0 在浏览器里是重置缩放）。
fn ext_key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // SAFETY: 纯查询
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: if up {
                    KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_EXTENDEDKEY
                },
                ..Default::default()
            },
        },
    }
}

/// 在展开线程上用 UIA 的独立范围预览关键词，避免按码点模拟 Shift+Left 误选前文。
pub fn replace_keyword(
    keyword: &str,
    exact: bool,
    target: isize,
    valid: impl Fn() -> bool,
) -> Result<(), PlatformError> {
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationTextPattern,
        TextPatternRangeEndpoint_End as End, TextPatternRangeEndpoint_Start as Start,
        TextUnit_Character, UIA_TextPatternId,
    };
    let unavailable = || PlatformError::Input("无法核验关键词范围".into());
    let _com = ComGuard::init().ok_or_else(unavailable)?;
    // SAFETY: 对象在同一个 COM 线程内使用，先于 _com 释放。只读取光标前的候选范围。
    unsafe {
        let uia = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| unavailable())?;
        if let Ok(u2) = uia.cast::<IUIAutomation2>() {
            let _ = u2.SetConnectionTimeout(200);
            let _ = u2.SetTransactionTimeout(200);
        }
        let field = uia.GetFocusedElement().map_err(|_| unavailable())?;
        if !field.CurrentIsPassword().is_ok_and(|v| !v.as_bool()) {
            return Err(unavailable());
        }
        let pattern: IUIAutomationTextPattern = field
            .GetCurrentPatternAs(UIA_TextPatternId)
            .map_err(|_| unavailable())?;
        let selection = || {
            let ranges = pattern.GetSelection().ok()?;
            if ranges.Length().ok()? != 1 {
                return None;
            }
            ranges.GetElement(0).ok()
        };
        let original = selection().ok_or_else(unavailable)?;
        if original.CompareEndpoints(Start, &original, End).ok() != Some(0) {
            return Err(unavailable());
        }
        let candidate = original.Clone().map_err(|_| unavailable())?;
        let n = keyword.chars().count() as i32;
        let boundary = || {
            let document = pattern.DocumentRange().ok()?;
            if candidate.CompareEndpoints(Start, &document, Start).ok()? == 0 {
                return Some(crate::keyword_boundary(None));
            }
            let left = candidate.Clone().ok()?;
            left.MoveEndpointByRange(End, &candidate, Start).ok()?;
            if left
                .MoveEndpointByUnit(Start, TextUnit_Character, -1)
                .ok()?
                != -1
            {
                return None;
            }
            let text = left.GetText(-1).ok()?.to_string();
            Some(crate::keyword_boundary(Some(&text)))
        };
        let matches = || {
            boundary() == Some(true)
                && candidate
                    .GetText(keyword.encode_utf16().count() as i32 + 1)
                    .is_ok_and(|t| crate::keyword_matches(&t.to_string(), keyword, exact))
        };
        if n == 0
            || candidate
                .MoveEndpointByUnit(Start, TextUnit_Character, -n)
                .ok()
                != Some(-n)
            || !matches()
        {
            return Err(unavailable());
        }
        let same_field = || {
            uia.GetFocusedElement()
                .and_then(|f| uia.CompareElements(&field, &f))
                .is_ok_and(|b| b.as_bool())
        };
        crate::replace_checked(
            || {
                same_field()
                    && field.CurrentIsPassword().is_ok_and(|v| !v.as_bool())
                    && current_paste_window() == Some(target)
                    && !modifiers_down()
                    && valid()
            },
            || {
                selection().is_some_and(|r| r.Compare(&original).is_ok_and(|b| b.as_bool()))
                    && valid()
                    && candidate.Select().is_ok()
            },
            || {
                same_field()
                    && selection().is_some_and(|r| r.Compare(&candidate).is_ok_and(|b| b.as_bool()))
            },
            || {
                if !matches()
                    || !same_field()
                    || !selection()
                        .is_some_and(|r| r.Compare(&candidate).is_ok_and(|b| b.as_bool()))
                    || !valid()
                {
                    return Err(unavailable());
                }
                paste_selection(target)
            },
            || {
                let _ = original.Select();
            },
        )
    }
}

/// 自动展开不主动切换窗口。调用方已等修饰键松开，此处再次核对，避免等待中切换目标。
pub fn paste_selection(target: isize) -> Result<(), PlatformError> {
    if modifiers_down() || current_paste_window() != Some(target) {
        return Err(PlatformError::Input("粘贴目标或修饰键已变化".into()));
    }
    send_ctrl(key(VK_V, false), key(VK_V, true))
}

/// 用户按着修饰键时发 ← 是否照样只是 ←（M25 规则 15）：`SendInput` 注入的键会和按着的 Ctrl、Shift 合起来，
/// 变成按词跳或选中，所以要等修饰键松开
pub const PLAIN_KEYS_IGNORE_HELD_MODIFIERS: bool = false;

/// 发 `n` 次左方向键，把光标挪到 `{cursor}` 处（M25 规则 15）。
pub fn send_left(n: usize) -> Result<(), PlatformError> {
    let inputs: Vec<_> = (0..n)
        .flat_map(|_| [ext_key(VK_LEFT, false), ext_key(VK_LEFT, true)])
        .collect();
    send_inputs(&inputs)
}

/// 当前键盘焦点是不是密码框（M25 规则 14，对应 macOS 的安全输入）。前台是本进程时返回 false（调用方另按“self”跳过）。
/// 先看前台线程的焦点窗口：样式带 `ES_PASSWORD` 的编辑框（`is_password_edit`，不向窗口发消息）；
/// 再问 UI Automation 焦点元素的 `IsPassword`（浏览器、WPF 等自绘控件靠这个）。任何一步失败都算 false，不挡展开。
/// 在展开线程上调（不在钩子回调里，也不在界面线程上）；UIA 对象在本次调用里建、用完即放，不缓存、不跨线程；
/// 超时压到 200 ms，目标应用挂起也不会久等。个别不报告密码属性的应用认不出（待真机验证）。
pub fn secure_input_on() -> bool {
    native_focus().is_some_and(|(_, password)| password) || uia_focus_is_password()
}

/// 焦点句柄与 Win32 密码样式。手动回贴遇到查询失败时须停止。
fn native_focus() -> Option<(HWND, bool)> {
    use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GWL_STYLE, GetGUIThreadInfo};
    // SAFETY: 纯查询；pid、info、类名缓冲区都是本地变量，cbSize 已填。GetClassNameW 只读窗口类，不向窗口发消息
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(fg, Some(&mut pid as *mut u32));
        if tid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let mut class = [0u16; 256];
        GetGUIThreadInfo(tid, &mut info).ok()?;
        if info.hwndFocus.is_invalid() {
            return None;
        }
        let len = GetClassNameW(info.hwndFocus, &mut class);
        if len <= 0 {
            return None;
        }
        let style = GetWindowLongW(info.hwndFocus, GWL_STYLE) as u32;
        let password =
            crate::is_password_edit(style, &String::from_utf16_lossy(&class[..len as usize]));
        Some((info.hwndFocus, password))
    }
}

/// UI Automation 焦点元素是不是密码框；失败算 false。COM 对象先于 `ComGuard` 释放。
fn uia_focus_is_password() -> bool {
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomation2};
    let Some(_com) = ComGuard::init() else {
        return false;
    };
    // SAFETY: 标准 COM 调用；对象都在本线程创建，离开作用域时先于 _com 释放
    unsafe {
        let Ok(uia) =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        // 默认连接超时 2 s、事务超时 20 s，太长；IUIAutomation2 从 Windows 8 起有
        if let Ok(u2) = uia.cast::<IUIAutomation2>() {
            let _ = u2.SetConnectionTimeout(200);
            let _ = u2.SetTransactionTimeout(200);
        }
        uia.GetFocusedElement()
            .and_then(|e| e.CurrentIsPassword())
            .is_ok_and(|b| b.as_bool())
    }
}

/// 前台窗口的输入法是不是开着、处在中文等本地语言模式（M25 规则 14）：组字时打的字母不是最终的字，不展开。
/// 问前台窗口的默认输入法窗口，每次最多等 50 ms，超时或问不到算 false。
/// 会跨进程发消息，不要在低层钩子的回调里调。
pub fn ime_composing_likely() -> bool {
    /// `IMC_GETCONVERSIONMODE`、`IMC_GETOPENSTATUS`（imm.h，windows crate 没导出）
    const IMC_GETCONVERSIONMODE: usize = 1;
    const IMC_GETOPENSTATUS: usize = 5;
    // SAFETY: 纯查询；前台窗口为空时 ImmGetDefaultIMEWnd 返回空
    let ime = unsafe { ImmGetDefaultIMEWnd(GetForegroundWindow()) };
    if ime.is_invalid() {
        return false;
    }
    let ask = |cmd: usize| {
        let mut out = 0usize;
        // SAFETY: out 是本地变量；SMTO_ABORTIFHUNG + 50 ms 超时，目标挂起也不会卡住
        let ok = unsafe {
            SendMessageTimeoutW(
                ime,
                WM_IME_CONTROL,
                WPARAM(cmd),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut out),
            )
        };
        (ok.0 != 0).then_some(out)
    };
    ask(IMC_GETOPENSTATUS).is_some_and(|open| open != 0)
        && ask(IMC_GETCONVERSIONMODE).is_some_and(|m| m as u32 & IME_CMODE_NATIVE.0 != 0)
}

/// 发键前必须核对真实前台窗口，不取缓存的最后一个外部窗口。
pub fn current_paste_window() -> Option<isize> {
    // SAFETY: 只读系统查询。
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.is_invalid()).then_some(hwnd.0 as isize)
}

/// 取前台线程而非钩子线程的输入布局。钩子内部只做本地查询。
pub fn typing_context() -> Option<(isize, String)> {
    // SAFETY: 前台窗口句柄只用于系统查询。
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(hwnd, None));
        Some((hwnd.0 as isize, format!("{:p}", layout.0)))
    }
}

/// RegisterHotKey 以 VK 注册；OEM 虚拟键的键帽随布局变化。
pub fn keyboard_layout() -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    // SAFETY: 仅查询前台布局；0x4 使 ToUnicodeEx 不改变死键状态。
    unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        for (vk, key) in (0x30..=0x39)
            .chain(0x41..=0x5a)
            .chain(0xba..=0xc0)
            .chain(0xdb..=0xde)
            .zip(r#"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ;=,-./`[\]'"#.chars())
        {
            let mut buf = [0u16; 8];
            let n = ToUnicodeEx(vk, 0, &[0; 256], &mut buf, 0x4, Some(layout));
            if let Some(slice) = buf.get(..n.unsigned_abs() as usize)
                && let Ok(cap) = String::from_utf16(slice)
                && let Some(label) = crate::keycap(&cap)
            {
                map.insert(key.to_string(), label);
            }
        }
    }
    map
}

/// Windows 不给模式 ID。
pub fn input_mode_id() -> Option<String> {
    None
}

/// Alt、Shift、Ctrl、Win 中有没有按着的（M26 规则 18、M25 规则 14）。
pub fn modifiers_down() -> bool {
    // SAFETY: 纯查询；最高位为 1 表示按着
    [VK_MENU, VK_SHIFT, VK_CONTROL, VK_LWIN, VK_RWIN]
        .iter()
        .any(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0)
}

pub fn request_accessibility() {}

pub fn open_accessibility_settings() {}

/// 最后一个成为前台的外部窗口（不含本进程与任务栏），0 为还没有。由剪切板监听线程上的前台切换钩子更新。
static LAST_EXTERNAL: AtomicIsize = AtomicIsize::new(0);

/// `EVENT_SYSTEM_FOREGROUND` 回调（`WINEVENT_SKIPOWNPROCESS`：本进程窗口成为前台时不来）。
unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if let Foreground::Other(h) = classify_foreground(hwnd) {
        LAST_EXTERNAL.store(h, Ordering::Relaxed);
    }
}

fn classify_foreground(hwnd: HWND) -> Foreground {
    if hwnd.is_invalid() {
        return Foreground::None;
    }
    // SAFETY: 只读查询；pid 与类名缓冲区都是本地变量
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32));
        if pid == GetCurrentProcessId() {
            return Foreground::Own;
        }
        let mut class = [0u16; 256];
        let len = GetClassNameW(hwnd, &mut class);
        if len > 0 && is_shell_tray_class(&String::from_utf16_lossy(&class[..len as usize])) {
            return Foreground::Tray;
        }
    }
    Foreground::Other(hwnd.0 as isize)
}

/// 粘贴目标窗口：前台窗口无效或是任务栏 / 托盘溢出窗口时返回 `None`，应用层随之只复制不粘贴
/// （从托盘打开面板就是这种情况）；本进程窗口（如刚点过的贴图）在前台时取最后一个外部前台窗口（`foreground_target`）。
/// 系统设置的双击间隔（毫秒）。
pub fn double_click_ms() -> u64 {
    // SAFETY: 只读查询
    u64::from(unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() })
}

/// `hwnd` 此刻就是前台窗口（拿着键盘）。只读查询。
pub fn is_foreground(hwnd: isize) -> bool {
    // SAFETY: 只读查询
    unsafe { GetForegroundWindow() }.0 as isize == hwnd
}

pub fn foreground_window() -> Option<isize> {
    // SAFETY: 只读查询
    let fg = classify_foreground(unsafe { GetForegroundWindow() });
    let last = LAST_EXTERNAL.load(Ordering::Relaxed);
    // SAFETY: 只读查询；句柄失效时返回 false
    let alive = last != 0 && unsafe { IsWindow(Some(HWND(last as *mut _))) }.as_bool();
    foreground_target(fg, if alive { last } else { 0 })
}

/// 当前线程的 COM 初始化（MTA）。线程已是 STA（`RPC_E_CHANGED_MODE`）时 COM 照样可用，但不归本对象配对；
/// 只有本次 `CoInitializeEx` 成功（含 `S_FALSE`）才在离开作用域时 `CoUninitialize`。
/// 必须先于任何 COM 对象声明，让 COM 对象先释放。
struct ComGuard(bool);

impl ComGuard {
    fn init() -> Option<Self> {
        // 进程级保住 MTA：否则最后一个 MTA 线程 CoUninitialize 时整个 COM 被拆掉，windows crate 缓存的
        // WinRT 工厂（如 OcrEngine）成了悬垂指针，下一次调用访问违例。cookie 故意不归还，随进程结束
        static MTA: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        MTA.get_or_init(|| {
            // SAFETY: 无参数；失败时退回旧行为（只是不保活）
            if let Err(e) = unsafe { CoIncrementMTAUsage() } {
                log::debug!("CoIncrementMTAUsage 失败：{e:?}");
            }
        });
        // SAFETY: 保留参数传 None
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Some(Self(true))
        } else if hr == RPC_E_CHANGED_MODE {
            Some(Self(false))
        } else {
            log::debug!("COM 初始化失败：{hr:?}");
            None
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: 与本线程上成功的 CoInitializeEx 配对
            unsafe { CoUninitialize() }
        }
    }
}

/// 以 NUL 结尾的宽字符路径（按 OsStr 原样转换，不经 UTF-8）。
fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// 读一个属性并交给 `f` 转换；属性不存在或为 `VT_EMPTY` 时返回 `None`。PROPVARIANT 用完即清。
fn prop<T>(
    store: &IPropertyStore,
    key: &PROPERTYKEY,
    f: impl FnOnce(&PROPVARIANT) -> Option<T>,
) -> Option<T> {
    // SAFETY: GetValue 成功后 PROPVARIANT 归本函数所有，读完 PropVariantClear；
    // vt 是联合体里所有变体共有的头部字段
    unsafe {
        let mut v = store.GetValue(key).ok()?;
        let out = (v.Anonymous.Anonymous.vt != VT_EMPTY)
            .then(|| f(&v))
            .flatten();
        let _ = PropVariantClear(&mut v);
        out
    }
}

fn prop_u32(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
    // SAFETY: v 由 prop 保证有效
    prop(store, key, |v| unsafe { PropVariantToUInt32(v) }.ok())
}

/// Windows 没有系统自带的 PDF 文字接口（Windows.Data.Pdf 只能渲染），PDF 内容不进搜索（M05 规则 2）。
pub fn pdf_text(_path: &Path, _max_bytes: usize) -> Option<String> {
    None
}

/// 属性库读时长、尺寸、方向、帧率与编码，换算见 `winfmt::video_meta_from_props`。
/// 打不开或没有视频尺寸时返回 None。
pub fn video_meta(path: &Path) -> Option<xpaste_core::VideoMeta> {
    let _com = ComGuard::init()?;
    let wide = wide_path(path);
    // SAFETY: wide 以 NUL 结尾，调用期间有效
    let store: IPropertyStore =
        unsafe { SHGetPropertyStoreFromParsingName(PCWSTR(wide.as_ptr()), None, GPS_DEFAULT) }
            .ok()?;
    // SAFETY: v 由 prop 保证有效；PropVariantToStringAlloc 分配的字符串读完 CoTaskMemFree
    let compression = prop(&store, &PKEY_Video_Compression, |v| unsafe {
        let p = PropVariantToStringAlloc(v).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    });
    video_meta_from_props(&VideoProps {
        // SAFETY: v 由 prop 保证有效
        duration_100ns: prop(&store, &PKEY_Media_Duration, |v| {
            unsafe { PropVariantToUInt64(v) }.ok()
        }),
        w: prop_u32(&store, &PKEY_Video_FrameWidth),
        h: prop_u32(&store, &PKEY_Video_FrameHeight),
        frame_rate_milli: prop_u32(&store, &PKEY_Video_FrameRate),
        orientation: prop_u32(&store, &PKEY_Video_Orientation),
        compression: compression.as_deref(),
        fourcc: prop_u32(&store, &PKEY_Video_FourCC),
    })
}

/// 封面：系统缩略图（`SIIGBF_THUMBNAILONLY`，取帧位置由系统决定），长边不超过 `max_px`，PNG。
/// 没有缩略图处理程序的格式（系统不认识的编码）返回 None。
pub fn video_poster(path: &Path, max_px: u32) -> Option<Vec<u8>> {
    let _com = ComGuard::init()?;
    let wide = wide_path(path);
    let side = i32::try_from(max_px).ok()?;
    // SAFETY: wide 以 NUL 结尾，调用期间有效
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    // SAFETY: GetImage 成功返回的位图归本函数所有，读完 DeleteObject
    unsafe {
        let bitmap = factory
            .GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY)
            .ok()?;
        let png = bitmap_bgra(bitmap).and_then(|(w, h, px)| bgra_to_png_within(w, h, &px, max_px));
        let _ = DeleteObject(bitmap.into());
        png
    }
}

/// 依次试简体、繁体中文、用户语言、美式英语；系统没有对应 OCR 语言包时 None。
/// 中文先于用户语言：英文界面的系统上用英文引擎识别中文截图只出乱码，还进了搜索；中文引擎也认得英文
fn ocr_engine() -> Option<OcrEngine> {
    let by_tag = |tag: &str| {
        let lang = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
        OcrEngine::TryCreateFromLanguage(&lang).ok()
    };
    ["zh-Hans-CN", "zh-Hant-TW"]
        .into_iter()
        .find_map(by_tag)
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
        .or_else(|| by_tag("en-US"))
}

pub fn ocr_available() -> bool {
    let _com = ComGuard::init();
    ocr_engine().is_some()
}

/// 二维码识别（rqrr）放在子进程里跑（M22 规则 13）：发布版 `panic = "abort"`，rqrr 在本进程崩溃会带走整个应用。
/// 以 `QR_CHILD_ARG` 启动本程序（`main` 最先识别它，不起界面与单实例），不弹控制台窗口；
/// 启动、读写、限时与结束子进程都在两端共用的 `run_qr_child` 里（macOS 上也有单测）。
/// 阻塞，只在工作线程调用；结果与输入一一对应，码未排序。
pub(crate) fn decode_qr_in_child(
    imgs: Vec<image::GrayImage>,
) -> Result<Vec<Vec<xpaste_core::QrCode>>, OcrError> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe().map_err(|e| {
        log::warn!("二维码子进程找不到本程序：{:?}", e.kind());
        OcrError::Engine("qr child".into())
    })?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(crate::QR_CHILD_ARG)
        .creation_flags(CREATE_NO_WINDOW);
    let timeout = crate::qr_child_timeout(imgs.len());
    crate::run_qr_child(cmd, imgs, timeout)
}

/// `Windows.Media.Ocr`。阻塞（`RecognizeAsync` 在本线程 `join`），只在工作线程调用。
/// WinRT 不给行置信度，固定 1.0。行由 `Words()` 按 `join_ocr_words` 拼接：`Text()` 在中文词之间也插空格。
/// `png` 为图片文件字节（按内容识别格式）；长边另受引擎上限 `MaxImageDimension` 限制。
pub fn ocr_png_bytes(png: &[u8], max_side_px: u32) -> Result<Option<OcrText>, OcrError> {
    // COM 失败时后续 WinRT 调用自会报错，这里不单独处理
    let _com = ComGuard::init();
    let max = OcrEngine::MaxImageDimension().map_or(max_side_px, |m| m.min(max_side_px));
    let mut img = crate::load_rgba(png, max)?;
    let Some(engine) = ocr_engine() else {
        return Ok(None);
    };
    let err = |e: Error| OcrError::Engine(e.message());
    let (w, h) = img.dimensions();
    for px in img.pixels_mut() {
        px.0.swap(0, 2); // RGBA → BGRA
    }
    let writer = DataWriter::new().map_err(err)?;
    writer.WriteBytes(img.as_raw()).map_err(err)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer().map_err(err)?,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
    )
    .map_err(err)?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(err)?
        .join()
        .map_err(err)?;
    let lines = result
        .Lines()
        .map_err(err)?
        .into_iter()
        .map(|l| {
            let words = l
                .Words()?
                .into_iter()
                .map(|w| w.Text().map(|t| t.to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((join_ocr_words(&words), 1.0))
        })
        .collect::<Result<Vec<_>, Error>>()
        .map_err(err)?;
    Ok(Some(crate::ocr_text(lines)))
}

/// 带四角与逐字位置的识别。只用中文引擎（简体、繁体台湾、繁体香港），都没有时 `Ok(None)`。
/// 行框取各词框之并，再按 `TextAngle` 转回图上；识别用的放大图只影响精度，坐标除回原图像素。
/// 阻塞，只在工作线程调用。
pub fn ocr_lines(png: &[u8], max_side_px: u32) -> Result<Option<Vec<OcrLine>>, OcrError> {
    let _com = ComGuard::init();
    let max = OcrEngine::MaxImageDimension().map_or(max_side_px, |m| m.min(max_side_px));
    let (mut img, (ow, oh)) = crate::load_scaled(png, max)?;
    let Some(engine) = ["zh-Hans-CN", "zh-Hant-TW", "zh-Hant-HK"]
        .into_iter()
        .find_map(|tag| {
            let lang = Language::CreateLanguage(&HSTRING::from(tag)).ok()?;
            OcrEngine::TryCreateFromLanguage(&lang).ok()
        })
    else {
        return Ok(None);
    };
    let err = |e: Error| OcrError::Engine(e.message());
    let (w, h) = img.dimensions();
    for px in img.pixels_mut() {
        px.0.swap(0, 2); // RGBA → BGRA
    }
    let writer = DataWriter::new().map_err(err)?;
    writer.WriteBytes(img.as_raw()).map_err(err)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer().map_err(err)?,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
    )
    .map_err(err)?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(err)?
        .join()
        .map_err(err)?;
    let angle = result
        .TextAngle()
        .and_then(|a| a.Value())
        .map_or(0.0, |a| a as f32);
    let (kx, ky) = (ow as f32 / w as f32, oh as f32 / h as f32);
    let lines = result
        .Lines()
        .map_err(err)?
        .into_iter()
        .map(|l| {
            let mut y = (f32::MAX, f32::MIN);
            let words = l
                .Words()?
                .into_iter()
                .map(|w| {
                    let r = w.BoundingRect()?;
                    y = (y.0.min(r.Y), y.1.max(r.Y + r.Height));
                    Ok((w.Text()?.to_string(), r.X, r.Width))
                })
                .collect::<Result<Vec<_>, Error>>()?;
            let Some((text, chars, x0, width)) = words_to_line(&words) else {
                return Ok(None); // 空行不产出
            };
            let quad = rotate_rect(x0, y.0, width, y.1 - y.0, angle, (w as f32, h as f32))
                .map(|[x, y]| [x * kx, y * ky]);
            // WinRT 不给行置信度，固定 1.0
            Ok(Some(OcrLine {
                text,
                quad,
                confidence: 1.0,
                chars,
            }))
        })
        .collect::<Result<Vec<_>, Error>>()
        .map(|v| v.into_iter().flatten().collect::<Vec<_>>())
        .map_err(err)?;
    Ok(Some(lines))
}

/// 系统翻译只在 macOS 26 及以上提供（M26 规则 7）。
pub fn translate_supported() -> bool {
    false
}

pub fn translate_detect(_text: &str) -> Option<String> {
    None
}

pub fn translate_pack(_source: &str, _target: &str) -> PackStatus {
    PackStatus::Unsupported
}

pub fn translate_text(
    _text: &str,
    _source: &str,
    _target: &str,
) -> Result<String, SysTranslateError> {
    Err(SysTranslateError::Unsupported)
}

/// 系统翻译只在 macOS 上有。
///
/// # Safety
/// 同 macOS：`window` 为空或是有效的窗口指针（这里不用它）。
pub unsafe fn translate_prepare(
    _source: &str,
    _target: &str,
    _window: *mut std::ffi::c_void,
) -> Result<PackStatus, SysTranslateError> {
    Err(SysTranslateError::Unsupported)
}

pub fn translate_prepare_cancel(_window: usize) {}

pub fn language_name(_code: &str) -> Option<String> {
    None
}

/// 当前线程降到低于正常优先级（后台识别用）。尽力而为。
pub fn lower_thread_priority() {
    // SAFETY: 当前线程伪句柄，只改本线程
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// 选择器候选：有可见（未被 DWM 隐藏）、带标题顶层窗口的进程（本进程除外），加上开始菜单快捷方式指向的 exe，
/// 名称与 `frontmost_app().name` 同口径。可重复、无序，由前端去重。
pub fn installed_apps() -> Vec<String> {
    let mut pids: Vec<u32> = Vec::new();
    // SAFETY: 回调只在 EnumWindows 返回前经 lparam 访问 pids
    let _ = unsafe {
        EnumWindows(
            Some(push_window_pid),
            LPARAM(&mut pids as *mut Vec<u32> as isize),
        )
    };
    pids.sort_unstable();
    pids.dedup();
    let linked = ComGuard::init().map_or_else(Vec::new, |_com| start_menu_targets());
    // 同一个 exe 只读一次版本资源
    let mut exes: Vec<String> = pids
        .into_iter()
        .filter_map(exe_of_pid)
        .chain(linked)
        .collect();
    exes.sort_unstable();
    exes.dedup();
    exes.iter()
        .map(|exe| app_name(exe))
        .filter(|n| !n.trim().is_empty())
        .collect()
}

extern "system" fn push_window_pid(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam 是 installed_apps 传入的 &mut Vec<u32>，EnumWindows 返回前一直有效
    unsafe {
        // 先排除本进程：对本进程 UI 线程的窗口取标题会跨线程发 WM_GETTEXTLENGTH，没有超时；
        // 再排除被 DWM 隐藏（cloaked）的窗口，如其他虚拟桌面上的、挂起的 UWP 窗口
        if IsWindowVisible(hwnd).as_bool()
            && let Some(pid) = window_pid(hwnd)
            && pid != GetCurrentProcessId()
            && !is_cloaked(hwnd)
            && GetWindowTextLengthW(hwnd) > 0
        {
            (*(lparam.0 as *mut Vec<u32>)).push(pid);
        }
    }
    true.into()
}

/// 被 DWM 隐藏（cloaked）：其他虚拟桌面上的、挂起的 UWP 窗口等。
fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: cloaked 是本地变量，大小随参数传入
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && cloaked != 0
}

/// 截图写剪切板用的格式：`PNG` 加 `CF_DIB`（不认 PNG 的老程序也能粘贴）。
pub fn png_flavors(png: Vec<u8>) -> Vec<Flavor> {
    let flavor = |format: &str, data| Flavor {
        item: 0,
        format: format.into(),
        data,
    };
    let dib = png_to_dib(&png);
    let mut out = vec![flavor("PNG", png)];
    out.extend(dib.map(|d| flavor("CF_DIB", d)));
    out
}

/// 逐块显示器截整屏（主屏在前）。坐标为虚拟桌面物理像素，`scale` 为 DPI / 96。阻塞。
///
/// 前提：进程是 Per-Monitor-v2 DPI 感知（tao 在事件循环建立后设置）。否则显示器矩形与 `BitBlt`
/// 按缩放后的逻辑坐标计算，而 `window_rects` 的 DWM 边框仍是物理像素，两者对不上。
pub fn freeze_displays() -> Result<Vec<Frame>, PlatformError> {
    let monitors = monitors()?;
    // SAFETY: 屏幕 DC 用完即释放
    let screen = unsafe { GetDC(None) };
    if screen.is_invalid() {
        return Err(PlatformError::Capture("取屏幕 DC 失败".into()));
    }
    let frames = monitors
        .iter()
        .zip(0u32..)
        .map(|(&(m, r), id)| freeze_monitor(screen, id, m, r))
        .collect();
    // SAFETY: 上面取得的屏幕 DC
    unsafe { ReleaseDC(None, screen) };
    frames
}

/// 显示器及其矩形（虚拟桌面物理像素），主屏在前；下标即 `Frame.id`（`AreaOptions::display`）。
fn monitors() -> Result<Vec<(HMONITOR, RECT)>, PlatformError> {
    let mut monitors: Vec<(HMONITOR, RECT)> = Vec::new();
    // SAFETY: 回调只在 EnumDisplayMonitors 返回前经 lparam 访问 monitors
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(push_monitor),
            LPARAM(&mut monitors as *mut Vec<(HMONITOR, RECT)> as isize),
        )
    }
    .ok()
    .map_err(|e| PlatformError::Capture(format!("枚举显示器失败：{e}")))?;
    monitors.sort_by_key(|&(m, _)| !is_primary(m));
    Ok(monitors)
}

extern "system" fn push_monitor(m: HMONITOR, _dc: HDC, rect: *mut RECT, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam 是 monitors() 传入的 &mut Vec，rect 由系统给出，都在回调期间有效
    unsafe { (*(lparam.0 as *mut Vec<(HMONITOR, RECT)>)).push((m, *rect)) };
    true.into()
}

fn is_primary(m: HMONITOR) -> bool {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: info 是本地变量，cbSize 已填
    unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() && info.dwFlags & MONITORINFOF_PRIMARY != 0
}

/// 一块屏 `BitBlt` 到自上而下的 32 位 DIB section，再转 RGBA。
/// `CAPTUREBLT` 把分层窗口（贴图）一起截进来。
fn freeze_monitor(screen: HDC, id: u32, m: HMONITOR, r: RECT) -> Result<Frame, PlatformError> {
    let err = |what: &str| PlatformError::Capture(what.into());
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (pw, ph) = match (u32::try_from(w), u32::try_from(h)) {
        (Ok(pw), Ok(ph)) if pw > 0 && ph > 0 => (pw, ph),
        _ => return Err(err("显示器尺寸无效")),
    };
    let (mut dpi, mut dpi_y) = (96u32, 96u32);
    // SAFETY: 输出参数指向本地变量；失败时保持 96（100%）
    let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) };
    let rgba =
        blit(screen, r.left, r.top, w, h, SRCCOPY | CAPTUREBLT).ok_or_else(|| err("截屏失败"))?;
    Ok(Frame {
        id,
        origin: (f64::from(r.left), f64::from(r.top)),
        size: (f64::from(w), f64::from(h)),
        scale: f64::from(dpi) / 96.0,
        px: (pw, ph),
        rgba,
    })
}

/// 把屏幕上 `(x, y)` 起 `w` × `h`（物理像素）`BitBlt` 到自上而下的 32 位 DIB section，再转 RGBA。
fn blit(screen: HDC, x: i32, y: i32, w: i32, h: i32, rop: ROP_CODE) -> Option<Vec<u8>> {
    let (pw, ph) = (u32::try_from(w).ok()?, u32::try_from(h).ok()?);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // 负高度：自上而下
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: 内存 DC、DIB section 都在本块内创建并释放；BitBlt 完成并 GdiFlush 后 bits 指向
    // pw * ph * 4 字节的像素，在 DeleteObject 之前读完
    unsafe {
        let mem = CreateCompatibleDC(Some(screen));
        if mem.is_invalid() {
            return None;
        }
        let rgba = match CreateDIBSection(Some(screen), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bmp) => {
                let old = SelectObject(mem, bmp.into());
                let blt = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, rop);
                let _ = GdiFlush();
                let rgba = blt.ok().and_then(|()| {
                    let len = pw as usize * ph as usize * 4;
                    let px = std::slice::from_raw_parts(bits as *const u8, len);
                    bgra_to_opaque_rgba(px, pw, ph)
                });
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                rgba
            }
            Err(_) => None,
        };
        let _ = DeleteDC(mem);
        rgba
    }
}

/// 长截图（M23 规则 13）：截虚拟桌面上 `r`（物理像素）这块区域。不带 `CAPTUREBLT`：每秒截好几次，带上它光标会闪；
/// 长截图的边框窗口另用 `WDA_EXCLUDEFROMCAPTURE` 排除，`below` 在 Windows 上不用。返回宽、高、RGBA。
pub fn capture_rect(r: WinRect, _below: Option<u32>) -> Result<(u32, u32, Vec<u8>), PlatformError> {
    let (x, y, w, h) = (r.x as i32, r.y as i32, r.w as i32, r.h as i32);
    if w <= 0 || h <= 0 {
        return Err(PlatformError::Capture("区域尺寸无效".into()));
    }
    // SAFETY: 屏幕 DC 用完即释放
    let screen = unsafe { GetDC(None) };
    if screen.is_invalid() {
        return Err(PlatformError::Capture("取屏幕 DC 失败".into()));
    }
    let rgba = blit(screen, x, y, w, h, SRCCOPY);
    // SAFETY: 上面取得的屏幕 DC
    unsafe { ReleaseDC(None, screen) };
    let rgba = rgba.ok_or_else(|| PlatformError::Capture("截屏失败".into()))?;
    Ok((w as u32, h as u32, rgba))
}

/// 屏上窗口外框（DWM 扩展边框，不含阴影），由前到后：别的进程取可见、未最小化、非 cloaked、非工具窗口、非桌面、非鼠标穿透的分层窗口；
/// 本进程只取贴图窗口。前提同 `freeze_displays`（Per-Monitor-v2 DPI 感知）。
pub fn window_rects() -> Vec<WinRect> {
    let mut out: Vec<WinRect> = Vec::new();
    // SAFETY: 回调只在 EnumWindows 返回前经 lparam 访问 out
    let _ = unsafe {
        EnumWindows(
            Some(push_window_rect),
            LPARAM(&mut out as *mut Vec<WinRect> as isize),
        )
    };
    out
}

extern "system" fn push_window_rect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if let Some(r) = window_rect(hwnd) {
        // SAFETY: lparam 是 window_rects 传入的 &mut Vec，EnumWindows 返回前一直有效
        unsafe { (*(lparam.0 as *mut Vec<WinRect>)).push(r) };
    }
    true.into()
}

fn window_rect(hwnd: HWND) -> Option<WinRect> {
    // SAFETY: 只读查询；buf、rect 是本地变量，大小随参数传入
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        if window_pid(hwnd)? == GetCurrentProcessId() {
            // InternalGetWindowText 直接读标题，不向本进程 UI 线程发 WM_GETTEXT
            let mut buf = [0u16; 32];
            let n = InternalGetWindowText(hwnd, &mut buf).max(0) as usize;
            if !String::from_utf16_lossy(&buf[..n]).starts_with(PIN_TITLE_PREFIX) {
                return None;
            }
        } else {
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            // 鼠标穿透的分层窗口（屏幕标注、悬浮层等）对应 macOS 的 alpha 为 0：看不见，不吸附
            let see_through = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
            let mut class = [0u16; 256];
            // GetClassNameW 只读窗口类，不向窗口发消息
            let len = GetClassNameW(hwnd, &mut class).max(0) as usize;
            if ex & WS_EX_TOOLWINDOW.0 != 0
                || ex & see_through == see_through
                || is_desktop_class(&String::from_utf16_lossy(&class[..len]))
                || is_cloaked(hwnd)
            {
                return None;
            }
        }
        let mut rect = RECT::default();
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        (w > 0 && h > 0).then(|| WinRect {
            x: f64::from(rect.left),
            y: f64::from(rect.top),
            w: f64::from(w),
            h: f64::from(h),
        })
    }
}

/// Windows 截屏不需要授权。
pub fn screen_capture_granted() -> bool {
    true
}

pub fn request_screen_capture() {}

/// 不是 macOS。
pub fn macos_version() -> Option<u32> {
    None
}

/// Windows 内部版本号（如 22631）；读不到时为 0。`RtlGetVersion` 不受兼容性清单影响，`GetVersionExW` 会。
pub fn windows_build() -> u32 {
    let mut v = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: v 是本地变量，大小已填
    if unsafe { RtlGetVersion(&mut v) }.is_ok() {
        v.dwBuildNumber
    } else {
        0
    }
}

/// 录屏（M24）只做了 macOS；以下是同名桩，让应用层两端都能编译。
pub struct Recorder;

impl Recorder {
    pub fn failed(&self) -> bool {
        false
    }

    pub fn stop(self) -> Result<RecordOutcome, PlatformError> {
        Err(PlatformError::Unsupported)
    }
}

pub fn start_recording(_opts: RecordOptions) -> Result<Recorder, PlatformError> {
    Err(PlatformError::Unsupported)
}

pub fn microphone_access() -> MicAccess {
    MicAccess::Denied
}

pub fn request_microphone() -> bool {
    false
}

pub fn window_number(_ns_window: *mut std::ffi::c_void) -> Option<u32> {
    None
}

/// 复制文件：一个 `CF_HDROP`（`write` 按格式名写回）
pub fn file_flavors(path: &Path) -> Vec<Flavor> {
    vec![Flavor {
        item: 0,
        format: "CF_HDROP".into(),
        data: crate::winfmt::encode_hdrop(&[path.to_path_buf()]),
    }]
}

/// 抠主体只有 macOS 14+ 有
pub fn foreground_supported() -> bool {
    false
}

pub fn foreground_cutout(_png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    None
}

/// 多个文件一次写入：一个 `CF_HDROP`（HGLOBAL 格式，`write` 按名映射到 15）。
pub fn files_flavors(paths: &[PathBuf]) -> Vec<Flavor> {
    vec![Flavor {
        item: 0,
        format: "CF_HDROP".into(),
        data: crate::winfmt::encode_hdrop(paths),
    }]
}

/// 鼠标主键此刻是否按着。贴图据此判断拖动是否结束。
pub fn mouse_button_down() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // GetAsyncKeyState 查的是物理键：左右键互换时主键是物理右键
    // SAFETY: 纯查询；最高位为 1 表示按着
    unsafe {
        let vk = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        GetAsyncKeyState(vk.0 as i32) < 0
    }
}

/// 拖拽剪切板的计数：Windows 没有这一项，为 None（调用方只看 `moving_window`）
pub fn drag_count() -> Option<i64> {
    None
}

/// 拖拽剪切板里的文字：Windows 上拖放只给文件路径，读不到，为 None
pub fn drag_text() -> Option<String> {
    None
}

/// 前台线程正在拖动、缩放窗口（拖标题栏贴顶最大化也是）。读不到算不是。
pub fn moving_window() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GUI_INMOVESIZE, GUITHREADINFO, GetGUIThreadInfo,
    };
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: info 是本地变量，cbSize 已填；线程 0 表示前台线程
    unsafe { GetGUIThreadInfo(0, &mut info) }.is_ok() && info.flags.contains(GUI_INMOVESIZE)
}

// 长截图自动滚动（M23 规则 13）

/// Windows 的滚轮作用于指针下的窗口：`scroll_at` 的 (x, y) 只供调用方判断指针在不在选区里
pub const SCROLL_FOLLOWS_POINTER: bool = true;
/// 一格（120）约滚 100 像素，只是初始猜测
pub const PX_PER_SCROLL_UNIT: f64 = 100.0 / 120.0;

/// 发一次滚轮事件，`amount` 是滚轮增量（120 为一格），为正时露出下面的内容（M23 规则 13）。
/// 作用于指针下的窗口，(x, y) 不用；不移动指针。带 `SCROLL_MARK`，`InputWatch` 不把它算作用户输入。
/// 目标窗口权限高于本进程时系统照样报发出但丢弃事件（UIPI），由调用方按“画面不动”处理。
pub fn scroll_at(_x: f64, _y: f64, amount: i32) -> Result<(), PlatformError> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                // 滚轮增量为正是往上滚（露出上面的内容），所以取反；字段是 DWORD，按位存有符号数
                mouseData: amount.saturating_neg() as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                dwExtraInfo: SCROLL_MARK,
                ..Default::default()
            },
        },
    };
    // SAFETY: input 是本地值，cbsize 为单个 INPUT 大小
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    if sent != 1 {
        return Err(PlatformError::Input(format!(
            "滚动事件没有发出：{}",
            Error::from_thread()
        )));
    }
    Ok(())
}

thread_local! {
    /// 用户最近一次输入的时刻。只在 `InputWatch` 的钩子线程里设置一次，供低层钩子回调写入（M23 规则 13）。
    static INPUT_LAST: OnceCell<Arc<Mutex<Option<Instant>>>> = const { OnceCell::new() };
}

/// 长截图期间观察用户输入（M23 规则 13）。专用线程装低层鼠标、键盘钩子并跑消息循环（低层钩子的回调
/// 在装它的线程上、由消息循环分发），记下用户最近一次滚动、按键或鼠标按下的时刻。
/// 每个 `InputWatch` 各有线程、钩子和时刻，同时存在几个也互不影响。丢弃时让线程卸钩退出，最多等 500 ms。
pub struct InputWatch {
    last: Arc<Mutex<Option<Instant>>>,
    thread: Option<thread::JoinHandle<()>>,
}

pub fn watch_user_input() -> InputWatch {
    let last = Arc::new(Mutex::new(None));
    let shared = Arc::clone(&last);
    let (ready_tx, ready) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("xpaste-input-watch".into())
        .spawn(move || hook_input(shared, ready_tx))
        .inspect_err(|e| log::warn!("用户输入观察线程启动失败：{e}"))
        .ok();
    // 等钩子装好再返回，免得紧接着的输入漏记；装不上或线程没起来时发送端已丢弃，这里立刻返回
    let _ = ready.recv_timeout(Duration::from_millis(500));
    InputWatch { last, thread }
}

impl InputWatch {
    /// 距用户最近一次滚动、按键或鼠标按下过了多久；单纯移动指针不算（M23 规则 13）。
    /// 观察开始后还没有过、或钩子没装上时为 None。
    pub fn age(&self) -> Option<Duration> {
        self.last.lock().ok()?.map(|t| t.elapsed())
    }
}

impl Drop for InputWatch {
    fn drop(&mut self) {
        if let Some(handle) = self.thread.take()
            && !quit_hook_thread(handle)
        {
            // 放手不等：线程若之后退出会自己卸钩，最坏是钩子留到进程结束，只记时刻、原样放行，不影响输入
            log::warn!("用户输入观察线程没有按时退出，不再等待");
        }
    }
}

/// 让钩子线程退出：反复投 `WM_QUIT`，最多等 500 ms。返回线程有没有按时退出。
fn quit_hook_thread(handle: thread::JoinHandle<()>) -> bool {
    // SAFETY: JoinHandle 持有线程句柄，join 或丢弃前一直有效
    let tid = unsafe { GetThreadId(HANDLE(handle.as_raw_handle())) };
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        // 线程的消息队列可能还没建好（投递失败），没退出就隔一会儿再投
        // SAFETY: 只向本模块起的线程投递 WM_QUIT；线程已退出时投递失败而不会崩溃
        let _ = unsafe { PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if handle.is_finished() {
            let _ = handle.join();
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

/// 观察线程主体（M23 规则 13）。
fn hook_input(last: Arc<Mutex<Option<Instant>>>, ready: mpsc::Sender<()>) {
    INPUT_LAST.with(|c| {
        let _ = c.set(last);
    });
    run_hooks(
        &[
            (WH_MOUSE_LL, Some(mouse_hook as HookFn)),
            (WH_KEYBOARD_LL, Some(keyboard_hook as HookFn)),
        ],
        ready,
        "用户输入",
    );
}

type HookFn = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

/// 钩子线程的公共部分：装低层钩子、建消息队列、通知就绪，跑消息循环直到 `WM_QUIT`，最后卸钩。
/// 低层钩子的回调在装它的线程上、由消息循环分发。装不上时不通知就绪，直接返回。
fn run_hooks(hooks: &[(WINDOWS_HOOK_ID, HOOKPROC)], ready: mpsc::Sender<()>, label: &str) {
    // 回调屡次超过 LowLevelHooksTimeout 时系统会悄悄摘掉低层钩子：拼接吃满 CPU 时也要及时响应，先提优先级。
    // 线程几乎总睡在 GetMessageW 里，回调只做一次判断，提高优先级不占 CPU
    // SAFETY: 只改当前线程的优先级，伪句柄无需关闭
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) } {
        log::warn!("{label}钩子线程提优先级失败：{e}");
    }
    // SAFETY: 钩子过程是本模块的函数，进程存活期间有效；钩子句柄只在本线程使用、退出前卸掉；msg 是本地变量
    unsafe {
        let instance: Option<HINSTANCE> = GetModuleHandleW(PCWSTR::null()).ok().map(Into::into);
        let hooks: Vec<_> = hooks
            .iter()
            .map(|&(id, proc)| SetWindowsHookExW(id, proc, instance, 0))
            .collect();
        if let Some(Err(e)) = hooks.iter().find(|h| h.is_err()) {
            log::warn!("{label}钩子安装失败：{e}");
        } else {
            let mut msg = MSG::default();
            // 先建好本线程的消息队列，Drop 投递的 WM_QUIT 才有处可去
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let _ = ready.send(());
            // 低层钩子的回调在 GetMessageW 里分发；收到 WM_QUIT 返回 0，出错返回 -1
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
        }
        for h in hooks.into_iter().flatten() {
            let _ = UnhookWindowsHookEx(h);
        }
    }
}

/// 是用户输入就记下此刻（只在钩子线程里调用）。回调里不能 panic：锁中毒时跳过。
fn note_input(msg: u32, injected: bool, extra_info: usize) {
    if !is_user_input(msg, injected, extra_info) {
        return;
    }
    INPUT_LAST.with(|c| {
        if let Some(last) = c.get()
            && let Ok(mut t) = last.lock()
        {
            *t = Some(Instant::now());
        }
    });
}

/// 低层鼠标钩子：只记时刻，事件一律放行（M23 规则 13）
extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: code 为 HC_ACTION 时 lparam 指向系统提供的 MSLLHOOKSTRUCT，回调期间有效
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        note_input(
            wparam.0 as u32,
            (info.flags & LLMHF_INJECTED) != 0,
            info.dwExtraInfo,
        );
    }
    // SAFETY: 参数原样交给下一个钩子
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// 低层键盘钩子：只记时刻，事件一律放行（M23 规则 13）
extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: code 为 HC_ACTION 时 lparam 指向系统提供的 KBDLLHOOKSTRUCT，回调期间有效
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        note_input(
            wparam.0 as u32,
            info.flags.contains(LLKHF_INJECTED),
            info.dwExtraInfo,
        );
    }
    // SAFETY: 参数原样交给下一个钩子
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub fn accessibility_trusted() -> bool {
    true
}

thread_local! {
    /// `PasteKeyWatch` 钩子线程上的回调和按键配对状态（只在钩子线程里设置、读写）。
    static PASTE_CB: OnceCell<Box<dyn Fn(u64)>> = const { OnceCell::new() };
    /// 配对状态，以及 V 是否按着（同一个键连着收到按下、中间没有松开，算连发）
    static PASTE_ARM: Cell<(crate::PasteArm, bool)> = Cell::new(Default::default());
}

/// 监听 Ctrl+V。专用线程装低层键盘钩子并跑消息循环；丢弃时让线程卸钩退出，最多等 500 ms。
pub struct PasteKeyWatch {
    thread: Option<thread::JoinHandle<()>>,
}

/// 松开 V 时调 `on_paste`，前提是按下 V 那一刻是 Ctrl+V（不带别的修饰键、不是连发），
/// 而且前台窗口不是 xPaste 自己的。参数是按下 V 那一刻的剪切板序号（`change_count`）：
/// 目标应用按下时就读剪切板，贴出去的是那时的内容。回调在钩子线程上来，要很快返回。钩子装不上时返回 None。
/// 只判断是不是 Ctrl+V，不记录任何按键。
pub fn watch_paste_key(on_paste: impl Fn(u64) + Send + Sync + 'static) -> Option<PasteKeyWatch> {
    hook_watch(
        "xpaste-paste-key",
        "粘贴键",
        vec![(WH_KEYBOARD_LL, Some(paste_key_hook as HookFn))],
        move || {
            PASTE_CB.with(|c| {
                let _ = c.set(Box::new(on_paste));
            })
        },
    )
}

/// 起专用线程：先跑 `init`（在线程上放好回调），再 `run_hooks` 装钩子跑消息循环。等就绪最多 500 ms，
/// 装不上或超时返回 None（丢弃句柄时让线程退出）。
fn hook_watch(
    name: &str,
    label: &'static str,
    hooks: Vec<(WINDOWS_HOOK_ID, HOOKPROC)>,
    init: impl FnOnce() + Send + 'static,
) -> Option<PasteKeyWatch> {
    let (ready_tx, ready) = mpsc::channel();
    let thread = thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            init();
            run_hooks(&hooks, ready_tx, label);
        })
        .inspect_err(|e| log::warn!("{label}监听线程启动失败：{e}"))
        .ok()?;
    let watch = PasteKeyWatch {
        thread: Some(thread),
    };
    // 装不上或超时都返回 None，丢弃 watch 时让线程退出
    ready.recv_timeout(Duration::from_millis(500)).ok()?;
    Some(watch)
}

impl Drop for PasteKeyWatch {
    fn drop(&mut self) {
        if let Some(handle) = self.thread.take()
            && !quit_hook_thread(handle)
        {
            // 钩子只做判断、原样放行，留到进程结束也不影响输入
            log::warn!("键盘监听线程没有按时退出，不再等待");
        }
    }
}

/// 低层键盘钩子：只判断是不是 Ctrl+V，事件一律放行
extern "system" fn paste_key_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: code 为 HC_ACTION 时 lparam 指向系统提供的 KBDLLHOOKSTRUCT，回调期间有效
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let is_v = info.vkCode == u32::from(VK_V.0);
        let (mut arm, mut v_held) = PASTE_ARM.get();
        let mut fired = None;
        match wparam.0 as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let repeat = is_v && v_held;
                v_held |= is_v;
                // SAFETY: 纯查询；最高位为 1 表示按着
                let down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0;
                let m = crate::Mods {
                    cmd: down(VK_LWIN) || down(VK_RWIN),
                    ctrl: down(VK_CONTROL),
                    shift: down(VK_SHIFT),
                    alt: down(VK_MENU),
                };
                // 落在 xPaste 自己窗口里的 V 当作别的键
                let v = is_v && !repeat && !foreground_is_own();
                arm.key_down(m, v, repeat, false, change_count);
            }
            WM_KEYUP | WM_SYSKEYUP => {
                v_held &= !is_v;
                fired = arm.key_up(is_v);
            }
            _ => {}
        }
        PASTE_ARM.set((arm, v_held));
        if let Some(seq) = fired {
            PASTE_CB.with(|c| {
                if let Some(f) = c.get() {
                    f(seq);
                }
            });
        }
    }
    // SAFETY: 参数原样交给下一个钩子
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

thread_local! {
    /// `watch_double_tap` 钩子线程上的回调（只在钩子线程里设置、读）。
    static TAP_CB: OnceCell<Box<dyn Fn()>> = const { OnceCell::new() };
    /// 判定状态，和左右 Alt、Ctrl、Shift 六个键是否按着（只在钩子线程里读写）
    static TAP: std::cell::RefCell<Option<(crate::DoubleTap, [bool; 6])>> =
        const { std::cell::RefCell::new(None) };
}

/// 连按两下修饰键的监听句柄（M25 规则 13），丢弃时卸钩；和粘贴键监听是同一种钩子线程。
pub type DoubleTapWatch = PasteKeyWatch;

/// 连按两下 `key`（Alt、Ctrl 或 Shift，左右算同一个；不支持 Win 键）时调 `on_tap`（第二次按下时）。
/// 专用线程装低层键盘钩子；注入的按键不算，按住时的自动重复不算新按下，按下别的键作废。
/// 回调在钩子线程上来，要很快返回。钩子装不上时返回 None。只判断修饰键，不记录任何按键。
pub fn watch_double_tap(
    key: xpaste_core::TapMod,
    on_tap: impl Fn() + Send + Sync + 'static,
) -> Option<DoubleTapWatch> {
    hook_watch(
        "xpaste-double-tap",
        "连按修饰键",
        vec![(WH_KEYBOARD_LL, Some(double_tap_hook as HookFn))],
        move || {
            TAP_CB.with(|c| {
                let _ = c.set(Box::new(on_tap));
            });
            TAP.with(|t| *t.borrow_mut() = Some((crate::DoubleTap::new(key), [false; 6])));
        },
    )
}

/// 低层键盘钩子：只喂连按判定，事件一律放行。不做耗时的事。
extern "system" fn double_tap_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    const VKS: [VIRTUAL_KEY; 6] = [
        VK_LMENU,
        VK_RMENU,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_LSHIFT,
        VK_RSHIFT,
    ];
    if code == HC_ACTION as i32 {
        // SAFETY: code 为 HC_ACTION 时 lparam 指向系统提供的 KBDLLHOOKSTRUCT，回调期间有效
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let msg = wparam.0 as u32;
        let down = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
        let up = matches!(msg, WM_KEYUP | WM_SYSKEYUP);
        let fired = (down || up)
            && !info.flags.contains(LLKHF_INJECTED)
            && TAP.with(|t| {
                let mut t = t.borrow_mut();
                let Some((tap, held)) = t.as_mut() else {
                    return false;
                };
                match VKS.iter().position(|v| u32::from(v.0) == info.vkCode) {
                    Some(i) => {
                        held[i] = down;
                        let m = crate::Mods {
                            cmd: false,
                            alt: held[0] || held[1],
                            ctrl: held[2] || held[3],
                            shift: held[4] || held[5],
                        };
                        tap.mods(m, u64::from(info.time))
                    }
                    None => {
                        if down {
                            tap.other();
                        }
                        false
                    }
                }
            });
        if fired {
            TAP_CB.with(|c| {
                if let Some(f) = c.get() {
                    f();
                }
            });
        }
    }
    // SAFETY: 参数原样交给下一个钩子
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

thread_local! {
    /// `watch_typing` 钩子线程上的回调（只在钩子线程里设置、读）。
    static TYPING_CB: OnceCell<Box<dyn Fn(crate::KeyInput)>> = const { OnceCell::new() };
}

/// 自动展开的打字监听句柄，丢弃时卸钩；和粘贴键监听是同一种钩子线程（M25 规则 14）。
pub type TypingWatch = PasteKeyWatch;

/// 监听打字（M25 规则 14）：专用线程装低层键盘、鼠标钩子，按键映射成 `KeyInput` 交给 `on_key`，
/// 鼠标按下、前台是 xPaste 自己的窗口时给 `Reset`。回调在钩子线程上来，要很快返回（超过
/// LowLevelHooksTimeout 系统会摘掉钩子）。钩子装不上时返回 None。不记录任何按键。
pub fn watch_typing(
    on_key: impl Fn(crate::KeyInput) + Send + Sync + 'static,
) -> Option<TypingWatch> {
    hook_watch(
        "xpaste-typing",
        "打字",
        vec![
            (WH_KEYBOARD_LL, Some(typing_key_hook as HookFn)),
            (WH_MOUSE_LL, Some(typing_mouse_hook as HookFn)),
        ],
        move || {
            TYPING_CB.with(|c| {
                let _ = c.set(Box::new(on_key));
            })
        },
    )
}

fn emit_typing(input: crate::KeyInput) {
    TYPING_CB.with(|c| {
        if let Some(f) = c.get() {
            f(input);
        }
    });
}

/// 低层键盘钩子：按下的键映射成 `KeyInput`，事件一律放行。只做映射和回调，不做耗时的事。
extern "system" fn typing_key_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: code 为 HC_ACTION 时 lparam 指向系统提供的 KBDLLHOOKSTRUCT，回调期间有效
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let injected = info.flags.contains(LLKHF_INJECTED);
        let input = if !injected && foreground_is_own() {
            crate::KeyInput::Reset
        } else {
            // SAFETY: 纯查询；最高位为 1 表示按着
            let down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0;
            // AltGr 在系统里是 Ctrl+Alt，用它打的字（如德语键盘的 @）不能当成快捷键
            let alt = down(VK_MENU);
            let ctrl_or_win = (down(VK_CONTROL) && !alt) || down(VK_LWIN) || down(VK_RWIN);
            let ch = if injected {
                None
            } else {
                typed_char(info.vkCode, info.scanCode, &down)
            };
            crate::windows_key_input(info.vkCode as u16, injected, ctrl_or_win, alt, ch)
        };
        emit_typing(input);
    }
    // SAFETY: 参数原样交给下一个钩子
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// 这个键在前台窗口的键盘布局下打出的字。低层钩子线程自己的键盘状态不跟着用户输入走，
/// 按 `GetAsyncKeyState` 拼出 Shift / Ctrl / Alt，Caps Lock 用 `GetKeyState` 的开关位。
/// `ToUnicodeEx` 带 0x4（不改变键盘状态），死键不会被吞掉；死键、组合出多个字时返回 None。
fn typed_char(vk: u32, scan: u32, down: &dyn Fn(VIRTUAL_KEY) -> bool) -> Option<char> {
    let mut state = [0u8; 256];
    for vk in [VK_SHIFT, VK_CONTROL, VK_MENU] {
        if down(vk) {
            state[usize::from(vk.0)] = 0x80;
        }
    }
    // SAFETY: 纯查询
    if unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) } & 1 != 0 {
        state[usize::from(VK_CAPITAL.0)] = 0x01;
    }
    let mut buf = [0u16; 4];
    // SAFETY: 纯查询；GetWindowThreadProcessId 对空窗口返回 0，GetKeyboardLayout(0) 取本线程的布局
    let n = unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        ToUnicodeEx(vk, scan, &state, &mut buf, 0x4, Some(layout))
    };
    let n = usize::try_from(n).ok().filter(|&n| n > 0)?;
    let mut chars = char::decode_utf16(buf[..n.min(buf.len())].iter().copied());
    match (chars.next(), chars.next()) {
        (Some(Ok(c)), None) => Some(c),
        _ => None,
    }
}

/// 低层鼠标钩子：任一键按下给 `Reset`（光标可能挪了），移动、滚动不管，事件一律放行。
extern "system" fn typing_mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(
            wparam.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
    {
        emit_typing(crate::KeyInput::Reset);
    }
    // SAFETY: 参数原样交给下一个钩子
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// 前台窗口是不是 xPaste 自己的（M25 规则 14）。
pub fn frontmost_is_self() -> bool {
    foreground_is_own()
}

/// 前台窗口属于本进程。
fn foreground_is_own() -> bool {
    // SAFETY: 两个都是无参数的只读查询
    let (hwnd, own) = unsafe { (GetForegroundWindow(), GetCurrentProcessId()) };
    window_pid(hwnd) == Some(own)
}

/// Windows 屏幕没有刘海。
/// Windows 上托盘菜单的循环照常转发快捷键消息，菜单开着时快捷键本来就当场生效，不用留菜单（M17 规则 7）。
pub fn hold_menus() {}

/// 冻结完关掉开着的托盘菜单（M17 规则 7），否则菜单留在遮罩底下占着键盘和鼠标。菜单属于主线程，须在主线程调用。
pub fn close_menus() {
    // 没有菜单开着时返回错误，不用管
    // SAFETY: 无参数的系统调用
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::EndMenu() };
}

pub fn notch_inset(_x: f64, _w: f64) -> f64 {
    0.0
}

/// 指针的屏幕坐标（物理像素，与 `capture_rect` 同一坐标系：进程是 Per-Monitor-v2）。
pub fn pointer_position() -> Option<(f64, f64)> {
    let mut p = POINT::default();
    // SAFETY: p 是本地变量
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((f64::from(p.x), f64::from(p.y)))
}

/// 任务栏停在哪一边、是否自动隐藏，以及它的矩形（物理像素，同 `pointer_position`）。任务栏总是占满那一整条边。
/// 读不到或停在顶部时为 None。
pub fn dock() -> Option<crate::DockFrame> {
    use crate::{DockEdge, DockFrame};
    let mut abd = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    // SAFETY: abd 是本地变量，cbSize 已填
    if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) } == 0 {
        return None;
    }
    let edge = match abd.uEdge {
        ABE_LEFT => DockEdge::Left,
        ABE_RIGHT => DockEdge::Right,
        ABE_BOTTOM => DockEdge::Bottom,
        _ => return None,
    };
    // SAFETY: 同上；ABM_GETSTATE 只读 cbSize
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) } as u32;
    let rc = abd.rc;
    Some(DockFrame {
        x: f64::from(rc.left),
        y: f64::from(rc.top),
        w: f64::from(rc.right - rc.left),
        h: f64::from(rc.bottom - rc.top),
        edge,
        autohide: state & ABS_AUTOHIDE != 0,
    })
}

/// 这台电脑的硬件标识（注册表 `MachineGuid`），授权绑定设备用；读不到为 None。
/// 重装应用不变，重装系统会变。调用方只拿它算哈希，原值不上传、不落盘、不进日志。
pub fn hardware_id() -> Option<String> {
    // GUID 是 36 个字符，留足余量；RRF_RT_REG_SZ 保证读回的是以 NUL 结尾的字符串
    let mut buf = [0u16; 128];
    let mut bytes = size_of_val(&buf) as u32;
    // SAFETY: buf 和 bytes 是本地变量，bytes 是 buf 的字节数；64 位视图，32 位进程读到的也是同一个值
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Cryptography"),
            w!("MachineGuid"),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if r.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let id = String::from_utf16(&buf[..len]).ok()?;
    (!id.trim().is_empty()).then_some(id)
}

/// 电脑名，用户在已绑定设备的列表里靠它认设备；读不到为 None。
pub fn device_name() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|n| !n.trim().is_empty())
}

/// Windows 发滚动不需要权限（M23 规则 13）
pub fn can_auto_scroll() -> bool {
    true
}

/// 开始菜单（全体用户与当前用户）里 `.lnk` 指向的、存在的 `.exe`。调用方已初始化 COM。
fn start_menu_targets() -> Vec<String> {
    let mut links = Vec::new();
    for var in ["ProgramData", "APPDATA"] {
        if let Some(root) = std::env::var_os(var) {
            collect_links(
                &PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"),
                &mut links,
            );
        }
    }
    links.iter().filter_map(|l| link_target(l)).collect()
}

/// 递归收集 `.lnk`；不跟随符号链接与联接点，避免循环。
fn collect_links(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            collect_links(&path, out);
        } else if path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
        {
            out.push(path);
        }
    }
}

/// 快捷方式的目标；不是存在的 `.exe`（帮助文档、网址、安装程序公告的快捷方式等）时返回 None。
fn link_target(lnk: &Path) -> Option<String> {
    let wide = wide_path(lnk);
    let mut buf = [0u16; 1024];
    // SAFETY: wide 以 NUL 结尾、buf 是本地缓冲区，调用期间有效；不要 WIN32_FIND_DATAW，传 null；
    // 两个 COM 对象在本函数返回前释放
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(PCWSTR(wide.as_ptr()), STGM_READ)
            .ok()?;
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let target = String::from_utf16_lossy(&buf[..end]);
    let path = Path::new(&target);
    (path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
        && path.is_file())
    .then_some(target)
}

/// 由两个 32 位毫秒计数算空闲秒数；计数约 49.7 天回绕，用 `wrapping_sub`
fn idle_from_ticks(now: u32, last: u32) -> u64 {
    (now.wrapping_sub(last) / 1000) as u64
}

/// 显示器睡着了没有。ponytail: Windows 上不检测显示器睡眠（要订阅电源通知），一直 false，记在已知限制里
pub fn displays_asleep() -> bool {
    false
}

/// 系统键鼠空闲秒数；读不到为 0（当作在电脑前，宁可多提醒）（M35 规则 2）
pub fn idle_seconds() -> u64 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: info 是有效的本地结构，cbSize 已填
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return 0;
    }
    idle_from_ticks(unsafe { GetTickCount() }, info.dwTime)
}

/// 窗口不进截图、录屏、屏幕共享（尽力而为）；失败只记日志（M35 规则 11）
pub fn exclude_from_capture(hwnd: isize) {
    // SAFETY: HWND 只是句柄值，无效时系统返回错误
    if let Err(e) =
        unsafe { SetWindowDisplayAffinity(HWND(hwnd as *mut _), WDA_EXCLUDEFROMCAPTURE) }
    {
        log::warn!("窗口防截屏设置失败：{e}");
    }
}

#[cfg(test)]
mod tool_style_tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
    };

    #[test]
    fn click_through_survives_tao_rewrites() {
        let tao = WS_EX_APPWINDOW.0 | WS_EX_TOPMOST.0;
        let base = WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0;
        // 没设过：只换成工具窗口，点穿照 tao 的
        assert_eq!(
            tool_ex_style(tao | SEE_THROUGH, THROUGH_UNSET),
            base | SEE_THROUGH
        );
        // tao 显示、隐藏时按自己的标记重写（不带点穿）：仍穿透
        assert_eq!(tool_ex_style(tao, THROUGH_ON), base | SEE_THROUGH);
        // 设成接收：两位都去掉
        assert_eq!(tool_ex_style(tao | SEE_THROUGH, THROUGH_OFF), base);
    }
}

#[cfg(test)]
mod idle_tests {
    use super::*;

    #[test]
    fn idle_seconds_is_sane() {
        assert!(idle_seconds() < 365 * 24 * 3600);
    }

    #[test]
    fn idle_ticks_wrap() {
        assert_eq!(idle_from_ticks(5_000, 2_000), 3);
        assert_eq!(idle_from_ticks(1_000, u32::MAX - 999), 2);
    }
}
