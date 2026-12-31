use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, PhysicalPosition,
    PhysicalSize, Theme, WebviewWindow,
};
use xpaste_core::{Appearance, PanelStyle, Settings};

use crate::state::AppState;

const LABEL: &str = "panel";

/// 面板材质：系统毛玻璃生效时为 `"glass"`，否则 `"opaque"`。
static MATERIAL: OnceLock<&'static str> = OnceLock::new();

pub fn material() -> &'static str {
    MATERIAL.get().copied().unwrap_or("opaque")
}

/// AppKit 常量，cocoa 未导出；截图遮罩也用
#[cfg(target_os = "macos")]
pub const NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL: i32 = 1 << 7;

/// 无 Dock 图标；把面板窗口换成不激活应用的 NSPanel，浮在全屏应用之上；铺系统毛玻璃。
/// 只有激活策略失败才返回错误，NSPanel / 毛玻璃失败只记日志。
/// 隐藏期间网页进程不让 WebKit 挂起在 tauri.conf.json 的 `backgroundThrottling`（M04 规则 8）。
#[cfg(target_os = "macos")]
#[allow(deprecated)] // cocoa 已弃用，但 tauri-nspanel 公开的就是它的类型
pub fn setup_macos(app: &tauri::App) -> Result<(), crate::error::AppError> {
    use tauri_nspanel::WebviewWindowExt;
    use tauri_nspanel::cocoa::{
        appkit::{NSWindow, NSWindowCollectionBehavior as B},
        base::id,
    };
    use window_vibrancy::{NSVisualEffectMaterial, NSVisualEffectState};
    const NS_FLOATING_WINDOW_LEVEL: i32 = 3;

    app.handle()
        .set_activation_policy(tauri::ActivationPolicy::Accessory)?;
    let Some(w) = window(app.handle()) else {
        return Ok(());
    };
    let to_panel = || -> tauri::Result<()> {
        let mask = unsafe { (w.ns_window()? as id).styleMask() }.bits() as i32;
        // to_panel 只能调一次；setup 只跑一次
        let panel = w.to_panel()?;
        panel.set_style_mask(mask | NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL);
        panel.set_level(NS_FLOATING_WINDOW_LEVEL);
        panel.set_collection_behaviour(
            B::NSWindowCollectionBehaviorCanJoinAllSpaces
                | B::NSWindowCollectionBehaviorFullScreenAuxiliary,
        );
        Ok(())
    };
    if let Err(e) = to_panel() {
        log::warn!("转换 NSPanel 失败：{e}");
    }
    match window_vibrancy::apply_vibrancy(
        &w,
        NSVisualEffectMaterial::HudWindow,
        Some(NSVisualEffectState::Active),
        Some(16.0),
    ) {
        Ok(()) => {
            let _ = MATERIAL.set("glass");
        }
        Err(e) => log::warn!("毛玻璃不可用：{e}"),
    }
    Ok(())
}

/// Windows 材质选择：Mica 成功即毛玻璃；Windows 10 不支持 Mica 时直接不透明
/// （Acrylic 在 Windows 10 上拖动缩放会卡顿）；其他错误再试 Acrylic，仍失败则不透明。
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_material(
    mica: Result<(), window_vibrancy::Error>,
    acrylic: impl FnOnce() -> Result<(), window_vibrancy::Error>,
) -> &'static str {
    match mica {
        Ok(()) => "glass",
        Err(window_vibrancy::Error::UnsupportedPlatformVersion(_)) => "opaque",
        Err(e) => {
            log::debug!("Mica 不可用：{e}");
            match acrylic() {
                Ok(()) => "glass",
                Err(e) => {
                    log::debug!("Acrylic 不可用：{e}");
                    "opaque"
                }
            }
        }
    }
}

/// 铺 Windows 系统材质。`dark: None` 跟随窗口主题，`apply_theme` 的 `set_theme` 会同步 Mica 明暗。
#[cfg(windows)]
pub fn setup_windows(app: &tauri::App) {
    use window_vibrancy::{apply_acrylic, apply_mica};
    let Some(w) = window(app.handle()) else {
        return;
    };
    // 不进 Alt+Tab（tao 给它加了 WS_EX_APPWINDOW；setup 在主线程上）
    match w.hwnd() {
        Ok(h) => xpaste_platform::hide_from_alt_tab(h.0 as isize),
        Err(e) => log::warn!("面板取不到窗口句柄：{e}"),
    }
    let m = windows_material(apply_mica(&w, None), || apply_acrylic(&w, None));
    if m == "opaque" {
        log::info!("系统材质不可用，使用不透明背景");
    }
    let _ = MATERIAL.set(m);
}

/// 逻辑像素的矩形区域。
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// 窗口左上角：水平居中、顶边在工作区 1/6 处，并钳制在工作区内。
pub fn place_in_work_area(work: Rect, (w, h): (f64, f64)) -> (f64, f64) {
    // 先 min 后 max（不用 f64::clamp）：窗口比工作区大时贴左上而不是 panic
    let x = (work.x + (work.w - w) / 2.0)
        .min(work.x + work.w - w)
        .max(work.x);
    let y = (work.y + work.h / 6.0).min(work.y + work.h - h).max(work.y);
    (x, y)
}

pub(crate) fn window(app: &AppHandle) -> Option<WebviewWindow> {
    let w = app.get_webview_window(LABEL);
    if w.is_none() {
        log::warn!("找不到面板窗口");
    }
    w
}

/// 光标是否落在显示器内。macOS 上 tao 的光标按主屏缩放、显示器按各自缩放换算成物理像素，
/// 两者不在同一空间，所以都换回点（`points_space`）再比；其他平台物理对物理。
fn monitor_contains(
    cursor_phys: (f64, f64),
    primary_sf: f64,
    pos_phys: (f64, f64),
    size_phys: (f64, f64),
    sf: f64,
    points_space: bool,
) -> bool {
    let (cs, ms) = if points_space {
        (primary_sf, sf)
    } else {
        (1.0, 1.0)
    };
    let (cx, cy) = (cursor_phys.0 / cs, cursor_phys.1 / cs);
    let (x0, y0) = (pos_phys.0 / ms, pos_phys.1 / ms);
    let (x1, y1) = (
        (pos_phys.0 + size_phys.0) / ms,
        (pos_phys.1 + size_phys.1) / ms,
    );
    cx >= x0 && cx < x1 && cy >= y0 && cy < y1
}

/// 鼠标所在显示器；找不到时用主显示器。
pub(crate) fn cursor_monitor(app: &AppHandle) -> tauri::Result<Option<Monitor>> {
    let c = app.cursor_position()?;
    let primary = app.primary_monitor()?;
    let primary_sf = primary.as_ref().map_or(1.0, |m| m.scale_factor());
    let hit = app.available_monitors()?.into_iter().find(|m| {
        let (p, s) = (m.position(), m.size());
        monitor_contains(
            (c.x, c.y),
            primary_sf,
            (p.x as f64, p.y as f64),
            (s.width as f64, s.height as f64),
            m.scale_factor(),
            cfg!(target_os = "macos"),
        )
    });
    Ok(hit.or(primary))
}

/// 移到鼠标所在屏的工作区；失败只记日志，不影响显示。
fn place(app: &AppHandle, w: &WebviewWindow) -> tauri::Result<()> {
    // 尺寸与最小尺寸按面板样式（M27 规则 2）
    let (style, size) = {
        let state = app.state::<AppState>();
        let s = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        (s.panel_style, style_size(&s))
    };
    let min = min_size(style);
    let Some(m) = cursor_monitor(app)? else {
        return Ok(());
    };
    let (sf, wa) = (m.scale_factor(), m.work_area());
    let work = Rect {
        x: wa.position.x as f64 / sf,
        y: wa.position.y as f64 / sf,
        w: wa.size.width as f64 / sf,
        h: wa.size.height as f64 / sf,
    };
    let (x, y) = place_in_work_area(work, size);
    // 先放宽或收紧最小尺寸再定尺寸：完整 → 精简时窗口才缩得下去
    w.set_min_size(Some(LogicalSize::new(min.0, min.1)))?;
    if cfg!(target_os = "macos") {
        // macOS 的逻辑坐标就是点，与显示器缩放无关
        w.set_size(LogicalSize::new(size.0, size.1))?;
        w.set_position(LogicalPosition::new(x, y))
    } else {
        // tao 把 Logical* 按窗口“当前”所在显示器的缩放换回物理像素，而上面按“目标”显示器换算；
        // 混合 DPI（如主屏 150%、外接 100%）下会落到屏外，所以这里自己按目标缩放换算后传物理值。
        // 先移后定尺寸：跨缩放比例移动会触发 WM_DPICHANGED，tao 按系统建议矩形缩放窗口，最终尺寸以这里为准
        w.set_position(PhysicalPosition::new(
            (x * sf).round() as i32,
            (y * sf).round() as i32,
        ))?;
        w.set_size(PhysicalSize::new(
            (size.0 * sf).round() as u32,
            (size.1 * sf).round() as u32,
        ))
    }
}

fn try_show(
    app: &AppHandle,
    w: &WebviewWindow,
    t0: Option<u64>,
    trigger: Trigger,
) -> tauri::Result<()> {
    if let Err(e) = place(app, w) {
        log::warn!("面板定位失败：{e}");
    }
    // 隐藏状态下唤起（系统材质）：先把 alpha 置 0 再上屏，上屏后淡入；已可见（淡出途中重新唤起）立即不透明，
    // 同时打断进行中的淡出。隐藏时 hide() 已在 orderOut 后把 alpha 复位为 1，这里在上屏前覆盖，不会闪一帧
    let hidden = !w.is_visible().unwrap_or(true);
    let fade_in = fade_in_ms(
        cfg!(target_os = "macos"),
        material(),
        hidden && !reduce_motion(),
        trigger,
    );
    let start = if fade_in.is_some() { 0.0 } else { 1.0 };
    if let Err(e) = animate_alpha(w, start, 0.0) {
        log::warn!("复位面板透明度失败：{e}");
    }
    // 键盘在本应用别的窗口上时先让它交出，否则两边都自认为拿着键盘，对方一撤下面板的键盘跟着没了
    others_yield(app);
    front_and_focus(app, w)?;
    UP.store(true, Ordering::SeqCst);
    watch(app);
    if let Some(ms) = fade_in
        && let Err(e) = animate_alpha(w, 1.0, ms as f64 / 1000.0)
    {
        log::warn!("面板淡入失败：{e}");
        let _ = animate_alpha(w, 1.0, 0.0);
    }
    app.state::<AppState>().ocr.set_paused(true);
    w.emit(
        crate::events::PANEL_SHOWN,
        serde_json::json!({ "t0": t0, "trigger": trigger }),
    )
}

/// 经动画代理把窗口 alpha 改到 `alpha`，`secs` 秒内完成；`secs = 0` 立即生效并打断进行中的动画。
/// 只在主线程调用。
#[cfg(target_os = "macos")]
// cocoa 已弃用，但 tauri-nspanel 公开的就是它的类型；objc 0.2 的 sel! 展开里有 cfg(feature = "cargo-clippy")
#[allow(deprecated, unexpected_cfgs)]
fn animate_alpha(w: &WebviewWindow, alpha: f64, secs: f64) -> tauri::Result<()> {
    use tauri_nspanel::cocoa::base::id;
    use tauri_nspanel::objc::{class, msg_send, sel, sel_impl};
    let ns = w.ns_window()? as id;
    unsafe {
        let _: () = msg_send![class!(NSAnimationContext), beginGrouping];
        let ctx: id = msg_send![class!(NSAnimationContext), currentContext];
        let _: () = msg_send![ctx, setDuration: secs];
        let animator: id = msg_send![ns, animator];
        let _: () = msg_send![animator, setAlphaValue: alpha];
        let _: () = msg_send![class!(NSAnimationContext), endGrouping];
    }
    Ok(())
}

/// 其他平台不做原生淡入淡出（`fade_out_ms` / `fade_in_ms` 恒为 `None`），alpha 始终为 1。
#[cfg(not(target_os = "macos"))]
fn animate_alpha(_: &WebviewWindow, _: f64, _: f64) -> tauri::Result<()> {
    Ok(())
}

/// 系统设置“减弱动态效果”（与网页的 prefers-reduced-motion 同源）。只在主线程调用。
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)] // 同 animate_alpha
pub(crate) fn reduce_motion() -> bool {
    use tauri_nspanel::cocoa::base::{BOOL, YES, id};
    use tauri_nspanel::objc::{class, msg_send, sel, sel_impl};
    unsafe {
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let r: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
        r == YES
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn reduce_motion() -> bool {
    false
}

/// 上屏并取得键盘焦点；macOS 上不激活应用，前台应用保持不变。主线程调用。
fn front_and_focus(app: &AppHandle, w: &WebviewWindow) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::ManagerExt;
        match app.get_webview_panel(LABEL) {
            // orderFrontRegardless + makeKeyWindow
            Ok(p) => p.show(),
            Err(_) => w.show()?,
        }
        // 键盘交给 WKWebView（只设 first responder，不激活应用）
        w.as_ref().set_focus()?;
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        w.show()?;
        w.set_focus()?;
    }
    Ok(())
}

/// AppKit 只能在主线程调用；已在主线程时同步执行（hide_panel 命令跑在异步线程上）。
pub fn on_main(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let a = app.clone();
    if let Err(e) = app.run_on_main_thread(move || f(&a)) {
        log::warn!("切换到主线程失败：{e}");
    }
}

/// 网页已把启动数据渲染好（`frontend_ready` 命令）。之前不上屏：启动后 1–3 s 内网页还在加载，
/// 这时按快捷键会先看到空面板、等数据到了列表才出现；改为记下这次唤起，就绪时再显示。
static READY: AtomicBool = AtomicBool::new(false);
/// 就绪前积压的唤起来源，只记最后一次；就绪时补显示一次
static PENDING_SHOW: Mutex<Option<Trigger>> = Mutex::new(None);

/// 就绪前的显示请求是否先积压：返回 true 表示现在显示；false 表示已记入 `pending`，等 `frontend_ready` 再显示
pub fn gate_show(ready: bool, pending: &mut Option<Trigger>, trigger: Trigger) -> bool {
    if !ready {
        *pending = Some(trigger);
    }
    ready
}

/// 网页就绪：放行显示，并补上就绪前积压的那次唤起（首次启动的引导、启动后立刻按的快捷键）。
/// 开发时页面重载会再调一次，这时已就绪且没有积压，什么也不做
pub fn frontend_ready(app: &AppHandle) {
    READY.store(true, Ordering::SeqCst);
    let pending = PENDING_SHOW.lock().map(|mut p| p.take()).unwrap_or(None);
    if let Some(trigger) = pending {
        log::info!("网页就绪，补显示就绪前的唤起（{trigger:?}）");
        show(app, None, trigger);
    }
    crate::textedit::panel_ready(app);
}

/// 面板页面把事件都听上、列表画好了没有
pub fn page_ready() -> bool {
    READY.load(Ordering::SeqCst)
}

/// `trigger` 随 `panel-shown` 发给前端，决定进入动效的时长（托盘单击用鼠标时长）。
/// 网页未就绪时只记下来源，`frontend_ready` 时再显示（见 `READY`）。
pub fn show(app: &AppHandle, t0: Option<u64>, trigger: Trigger) {
    if under_overlay(app) {
        return;
    }
    let ready = READY.load(Ordering::SeqCst);
    let now = PENDING_SHOW
        .lock()
        .map(|mut p| gate_show(ready, &mut p, trigger))
        .unwrap_or(true);
    if !now {
        log::info!("网页未就绪，唤起（{trigger:?}）等就绪后显示");
        return;
    }
    #[cfg(target_os = "macos")]
    let foreground = xpaste_platform::current_paste_window();
    #[cfg(windows)]
    let foreground = xpaste_platform::foreground_window();
    app.state::<AppState>().previous_window.store(
        paste_target(trigger, foreground),
        std::sync::atomic::Ordering::Relaxed,
    );
    show_panel(app, t0, trigger);
}

/// macOS 菜单栏可保留当前外部窗口，发键前还会复核。Windows 托盘可能返回缓存的上一个
/// 外部窗口，不能作为本次目标。0 表示没有可核验的窗口。
pub fn paste_target(trigger: Trigger, foreground: Option<isize>) -> isize {
    if cfg!(windows) && trigger == Trigger::Tray {
        0
    } else {
        foreground.unwrap_or(0)
    }
}

/// 截图、录屏遮罩或长截图进行中：这时唤起面板，它在遮罩下面看不见，却会拿走键盘，遮罩里按 Esc 就失效了；
/// 长截图还全局占着回车、Esc、空格，面板里这三个键不起作用。快捷键、托盘、再次启动都不唤起也不切换
pub(crate) fn under_overlay(app: &AppHandle) -> bool {
    crate::shot::active(app) || crate::longshot::active()
}

/// 粘贴失败后重新显示面板给出降级提示；不覆盖 `previous_window`（此时前台可能已是别的窗口）。
/// 粘贴由 Enter 发起，按键盘时长进入。
pub fn reshow(app: &AppHandle) {
    show_panel(app, None, Trigger::Hotkey);
}

pub(crate) fn show_panel(app: &AppHandle, t0: Option<u64>, trigger: Trigger) {
    app.state::<AppState>()
        .paste_generation
        .fetch_add(1, Ordering::SeqCst);
    HIDE_REQ.store(0, Ordering::Relaxed);
    FADING.store(0, Ordering::Relaxed);
    on_main(app, move |app| {
        if let Some(w) = window(app)
            && let Err(e) = try_show(app, &w, t0, trigger)
        {
            log::warn!("显示面板失败：{e}");
        }
    });
}

/// 前端发起的隐藏是否由原生把整个窗口淡出（毫秒）：只有 macOS 系统材质、且没有开减少动态效果。
/// 系统材质的底板不归网页画，网页淡不掉它；这时网页内容只位移、不自己变透明（`data-native-fade`），
/// 整个面板由窗口 alpha 淡出。不透明材质的底板由网页画，随内容一起淡出，不需要。
pub fn fade_out_ms(macos: bool, material: &str, animate: bool) -> Option<u64> {
    (macos && material != "opaque" && animate).then_some(160)
}

/// 唤起时是否由窗口 alpha 0 → 1 淡入（毫秒），与 `fade_out_ms` 对称：只在隐藏状态下唤起时
/// （`animate` 已含“隐藏中”与减少动态效果）。键盘唤起 90 ms（M20“90 ms enter”），托盘单击 240 ms（鼠标时长）。
pub fn fade_in_ms(macos: bool, material: &str, animate: bool, trigger: Trigger) -> Option<u64> {
    fade_out_ms(macos, material, animate).map(|_| if trigger == Trigger::Tray { 240 } else { 90 })
}

/// 前端发起的隐藏（`hide_panel`）。macOS 系统材质下前端不等、立即调到这里：网页内容只下移，
/// 窗口 alpha 在 160 ms 内把整个面板淡到 0，播完再隐藏；其他情况前端已播完内容淡出，直接隐藏。
pub fn hide_animated(app: &AppHandle, animate: bool) {
    let Some(ms) = fade_out_ms(cfg!(target_os = "macos"), material(), animate) else {
        return hide(app);
    };
    let seq = REQ_SEQ.fetch_add(1, Ordering::Relaxed);
    // 已在淡出（再按一次 Esc）：不重新开始
    if FADING
        .compare_exchange(0, seq, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    on_main(app, move |app| {
        // 排队期间被重新唤起或直接隐藏过
        if FADING.load(Ordering::Relaxed) != seq {
            return;
        }
        let Some(w) = window(app) else { return };
        if let Err(e) = animate_alpha(&w, 0.0, ms as f64 / 1000.0) {
            log::warn!("面板淡出失败：{e}");
            return hide(app);
        }
        // 动画与计时同时开始，到点时 alpha 已是 0。检查放在主线程闭包里，与 show_panel 的主线程任务串行，
        // 期间重新唤起或直接隐藏过就不再动。
        // ponytail: 用计时线程代替 NSAnimationContext 的 completionHandler（免写 ObjC block）；
        // 主线程卡顿时动画会落后于计时，orderOut 可能早于 alpha 到 0（提前消失），但不会卡在可见；需要逐帧对齐再改用 completionHandler
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            on_main(&app, move |app| {
                if FADING.load(Ordering::Relaxed) == seq {
                    hide(app);
                }
            });
        });
    });
}

/// 直接隐藏（失焦、粘贴前、兜底线程、淡出播完）。打断进行中的淡出，隐藏后把 alpha 复位为 1 供下次显示。
pub fn hide(app: &AppHandle) {
    // 隐藏时前端会关掉所有对话框；这里先复位，前端漏发（例如开发时重载页面）也不会卡住失焦隐藏
    let state = app.state::<AppState>();
    state.dialog_open.store(false, Ordering::SeqCst);
    state.blur_keeps.store(false, Ordering::SeqCst);
    // 隐藏后下次打开是普通打开，前端隐藏时也会切回用户记住的分类（M25 规则 13）
    state.snip_by_hotkey.store(false, Ordering::SeqCst);
    HIDE_REQ.store(0, Ordering::Relaxed);
    FADING.store(0, Ordering::Relaxed);
    UP.store(false, Ordering::SeqCst);
    on_main(app, |app| {
        // NSPanel 上 hide 即 orderOut:
        let Some(w) = window(app) else { return };
        // 隐藏前取消挂在面板里的语言包下载，否则那边一直等、下载标记卡住（M26 规则 17）
        #[cfg(target_os = "macos")]
        if let Ok(ns) = w.ns_window() {
            xpaste_platform::translate_prepare_cancel(ns as usize);
        }
        match w.hide() {
            Ok(()) => {
                if let Err(e) = animate_alpha(&w, 1.0, 0.0) {
                    log::warn!("复位面板透明度失败：{e}");
                }
                LAST_HIDE_MS.store(crate::clock::now_ms(), Ordering::Relaxed);
                app.state::<AppState>().ocr.set_paused(false);
                crate::events::emit(app, crate::events::PANEL_HIDDEN, ());
            }
            Err(e) => log::warn!("隐藏面板失败：{e}"),
        }
    });
}

/// 窗口拿着键盘。Windows 上看它是不是前台窗口：键盘焦点在 WebView2 的子窗口里，顶层窗口跟着收到 WM_KILLFOCUS，
/// tao 的 `is_focused` 在用户正对着窗口打字时也是 false（面板存完片段、选完文件夹就自己收起，快捷键录制框收不到按键）
pub fn has_key(w: &WebviewWindow) -> bool {
    #[cfg(windows)]
    return w
        .hwnd()
        .is_ok_and(|h| xpaste_platform::is_foreground(h.0 as isize));
    #[cfg(not(windows))]
    w.is_focused().unwrap_or(false)
}

/// 面板此刻是否拿着键盘（macOS 看 isKeyWindow，其他平台看窗口焦点）。主线程调用。
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)] // 同 animate_alpha
pub fn holds_key(app: &AppHandle) -> bool {
    use tauri_nspanel::cocoa::base::{BOOL, YES, id};
    use tauri_nspanel::objc::{msg_send, sel, sel_impl};
    let Some(ns) = window(app).and_then(|w| w.ns_window().ok()) else {
        return false;
    };
    let key: BOOL = unsafe { msg_send![ns as id, isKeyWindow] };
    key == YES
}

#[cfg(not(target_os = "macos"))]
pub fn holds_key(app: &AppHandle) -> bool {
    window(app).is_some_and(|w| crate::panel::has_key(&w))
}

/// 等 `ms` 毫秒后回主线程执行。从别的线程投递，主线程处理完手上的窗口事件才轮到它
/// （在主线程上直接 on_main 会同步执行，窗口还在交接键盘的半途）
fn later(app: &AppHandle, ms: u64, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        on_main(&app, f);
    });
}

// —— 面板与本应用其他窗口之间的键盘 ——
// 面板、晾衣绳都是不激活应用的 NSPanel。macOS 在它们之间换键盘时，常常不给面板发失焦，
// 面板“失焦即隐藏”的规则就落空：面板留在屏上、键盘不在它身上，Esc 到不了、点外面也没有失焦可收。
// 这里守住一条：面板在屏上就得拿着键盘，否则按失焦收起。分三处：
// 划词卡片、贴图也是这种窗口，同样处理。
// 1. 面板唤起前，本应用别的窗口拿着键盘 → `others_yield`：先让它们交出，面板是唯一拿键盘的；
// 2. 面板开着时本应用别的窗口拿到键盘（用户点了晾衣绳、贴图，弹了划词卡片）→ `other_took_key`：
//    面板交出键盘，按失焦规则收起（规则不让收时留着，之后由 `hide_if_unfocused` 或看门收）；
// 3. 晾衣绳撤下时把面板的键盘连带收走 → `regain_key`：还给面板；
// 4. 其余没想到的路径 → `watch`：面板拿到过键盘、之后在屏上却连续两次查到没有键盘，按失焦收起。

/// 面板要拿键盘了：本应用别的窗口拿着键盘的先交出来。主线程调用。
fn others_yield(app: &AppHandle) {
    crate::line::yield_keyboard(app);
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::ManagerExt;
        for (label, w) in app.webview_windows() {
            if label != LABEL
                && crate::shot::overlay_index(&label).is_none()
                && crate::panel::has_key(&w)
                && let Ok(p) = app.get_webview_panel(&label)
            {
                p.resign_key_window();
            }
        }
    }
}

/// 面板开着时本应用别的窗口拿到了键盘：替面板补上没收到的失焦。这时两边可能都自认为拿着键盘，
/// 先让面板交出（之后 `is_focused` 才准），按规则该隐藏就隐藏。不在对方拿键盘的那次回调里做，推到下一轮事件循环
pub fn other_took_key(app: &AppHandle) {
    later(app, 0, |app| {
        if !visible(app) {
            return;
        }
        resign_key(app);
        if blur_hides(app) {
            log::info!("本应用别的窗口拿到键盘，面板没收到失焦，替它隐藏");
            hide(app);
        }
    });
}

/// 晾衣绳撤下前面板拿着键盘（`line::take_down` 查的），撤下后却没了：键盘被系统连带收走，还给面板。
/// 健康管家预览时点了浮层、键盘被浮层拿走，也用它还给面板（`health_window::preview_end`）。
pub fn regain_key(app: &AppHandle) {
    later(app, 50, |app| {
        let Some(w) = window(app) else { return };
        if !UP.load(Ordering::SeqCst) || !visible(app) || holds_key(app) {
            return;
        }
        log::info!("面板的键盘被本应用的浮层带走，还给面板");
        if let Err(e) = front_and_focus(app, &w) {
            log::warn!("面板取回键盘失败：{e}");
        }
    });
}

/// 面板还占着键盘时让它交出（发失焦）。主线程调用。
#[cfg(target_os = "macos")]
fn resign_key(app: &AppHandle) {
    use tauri_nspanel::ManagerExt;
    if holds_key(app)
        && let Ok(p) = app.get_webview_panel(LABEL)
    {
        p.resign_key_window();
    }
}

#[cfg(not(target_os = "macos"))]
fn resign_key(_: &AppHandle) {}

/// 看门收起过几次（开发版自检用：靠它兜住的场景不算通过）
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // 看门只在 macOS 上，Windows 的发布构建里没人读
pub static WATCH_HITS: AtomicU64 = AtomicU64::new(0);
/// 面板已唤起、还没隐藏
static UP: AtomicBool = AtomicBool::new(false);
/// `watch` 的线程在跑
#[cfg(target_os = "macos")]
static WATCHING: AtomicBool = AtomicBool::new(false);
/// 连续几次查到面板在屏上却没有键盘
#[cfg(target_os = "macos")]
static NO_KEY: AtomicU64 = AtomicU64::new(0);
/// 这次唤起后面板拿到过键盘。从没拿到过的不管（首次运行的引导面板可见但没有焦点是正常的）
#[cfg(target_os = "macos")]
static HAD_KEY: AtomicBool = AtomicBool::new(false);

/// 看门：面板在屏上期间每 300 ms 查一次，连续两次没有键盘、按规则又该失焦隐藏，就当作漏掉的失焦收起。
/// 只在 macOS 上做：Windows 的失焦事件可靠，而且前台被系统拦下时面板可以没有焦点地留着。面板隐藏后线程退出
#[cfg(target_os = "macos")]
fn watch(app: &AppHandle) {
    NO_KEY.store(0, Ordering::SeqCst);
    HAD_KEY.store(false, Ordering::SeqCst);
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(300));
            if !UP.load(Ordering::SeqCst) {
                WATCHING.store(false, Ordering::SeqCst);
                // 刚好又唤起了、对方看到 WATCHING 还是 true 没起线程：接着跑
                if UP.load(Ordering::SeqCst) && !WATCHING.swap(true, Ordering::SeqCst) {
                    continue;
                }
                break;
            }
            on_main(&app, |app| {
                if UP.load(Ordering::SeqCst) && holds_key(app) {
                    HAD_KEY.store(true, Ordering::SeqCst);
                }
                let lost = UP.load(Ordering::SeqCst)
                    && HAD_KEY.load(Ordering::SeqCst)
                    && FADING.load(Ordering::Relaxed) == 0
                    && visible(app)
                    && !holds_key(app)
                    && blur_hides(app);
                if !lost {
                    NO_KEY.store(0, Ordering::SeqCst);
                } else if NO_KEY.fetch_add(1, Ordering::SeqCst) >= 1 {
                    NO_KEY.store(0, Ordering::SeqCst);
                    log::warn!("面板在屏上却没有键盘，按失焦收起");
                    WATCH_HITS.fetch_add(1, Ordering::SeqCst);
                    hide(app);
                }
            });
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn watch(_: &AppHandle) {}

/// 面板失焦时能不能隐藏（M04 规则 3）：设置、确认框开着照常隐藏；片段对话框开着或正在选文件夹、
/// 下载语言包期间（系统确认框会抢焦点）、划词卡片拿着键盘时（M26 规则 18）、截图或录屏遮罩进行中
/// （M15 交互规则 4：面板留着一起截进去）、健康管家预览中（点浮层、拖芽时设置不关，M35 规则 15，预览结束时补上）不隐藏。失焦事件与所有补隐藏的路径都按它判断。
pub fn blur_hides(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    !state.blur_keeps.load(Ordering::SeqCst)
        && !state.tr_download_panel.load(Ordering::SeqCst)
        && !crate::trcard::has_keyboard(app)
        && !crate::shot::active(app)
        && !crate::health_window::previewing()
}

/// 面板可见。
pub fn visible(app: &AppHandle) -> bool {
    window(app).is_some_and(|w| w.is_visible().unwrap_or(false))
}

/// 可见但已失焦、且 `blur_hides` 时隐藏：补上期间被忽略的失焦（片段对话框关闭、选完文件夹、下载语言包结束、
/// 划词卡片失焦关闭）。
pub fn hide_if_unfocused(app: &AppHandle) {
    let Some(w) = window(app) else { return };
    if blur_hides(app) && w.is_visible().unwrap_or(false) && !crate::panel::has_key(&w) {
        hide(app);
    }
}

/// 待处理的隐藏请求编号，0 表示没有；`show_panel` / `hide` 时清零。
static HIDE_REQ: AtomicU64 = AtomicU64::new(0);
static REQ_SEQ: AtomicU64 = AtomicU64::new(1);
/// 正在原生淡出的隐藏编号，0 表示没有；`show_panel` / `hide` 时清零即取消。
static FADING: AtomicU64 = AtomicU64::new(0);
/// 前端淡出 160 ms 后调 `hide_panel`（macOS 系统材质下立即调，原生淡出 160 ms）；超过这个时间窗口仍可见，说明前端没响应。
const HIDE_FALLBACK: Duration = Duration::from_millis(400);

/// 最近一次成功隐藏的时间（Unix 毫秒）；`i64::MIN` 表示从未隐藏。
static LAST_HIDE_MS: AtomicI64 = AtomicI64::new(i64::MIN);
/// 隐藏后这段时间内的托盘单击不再唤起：这次按下已让面板失焦隐藏。
pub const TRAY_AFTER_HIDE_MS: u64 = 300;

/// `toggle` / `show` 的来源；随 `panel-shown` 以小写字符串发给前端。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    Hotkey,
    Tray,
    /// 再次启动（第二实例 / macOS 重开 .app）
    Relaunch,
    /// 片段快捷键（M25 规则 13）：显示面板并切到“片段”；除前端切分类外行为同 `Hotkey`
    Snippets,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ToggleAction {
    /// `then_hotkey`：显示后再通知前端“快捷键已按下”（引导中按快捷键唤起）
    Show {
        then_hotkey: bool,
    },
    /// 淡出途中重新唤起，不重记目标窗口（此时前台是面板自己）
    Reshow,
    RequestHide,
    /// 引导中或设置 / 确认框打开时面板不隐藏：有焦点（或引导中）时通知前端“快捷键已按下”，失焦时只把面板取回焦点
    HotkeyPressed,
    /// 停在片段快捷键带进的“片段”时按唤起快捷键：不隐藏，请前端切回用户记住的分类（M25 规则 13）
    Back,
    Ignore,
}

/// 淡出途中再按一次视为重新唤起；引导中或对话框打开时（`keep_visible`）可见时快捷键不隐藏，托盘与再次启动不算试按；
/// 停在片段快捷键带进的“片段”（`snip_back`）时唤起快捷键改为切回用户记住的分类；托盘单击刚让面板失焦隐藏时不再唤起。
pub fn toggle_action(
    visible: bool,
    hide_pending: bool,
    keep_visible: bool,
    snip_back: bool,
    trigger: Trigger,
    ms_since_hide: u64,
) -> ToggleAction {
    if visible && hide_pending {
        ToggleAction::Reshow
    } else if visible && keep_visible && matches!(trigger, Trigger::Hotkey | Trigger::Snippets) {
        ToggleAction::HotkeyPressed
    } else if visible && snip_back && trigger == Trigger::Hotkey {
        ToggleAction::Back
    } else if visible {
        ToggleAction::RequestHide
    } else if trigger == Trigger::Tray && ms_since_hide < TRAY_AFTER_HIDE_MS {
        ToggleAction::Ignore
    } else {
        ToggleAction::Show {
            then_hotkey: keep_visible && matches!(trigger, Trigger::Hotkey | Trigger::Snippets),
        }
    }
}

/// 有待处理的隐藏：前端淡出中（`HIDE_REQ`），或原生淡出中（`FADING`，窗口仍可见）。
fn hide_pending(req: u64, fading: u64) -> bool {
    req != 0 || fading != 0
}

/// 此刻有没有待处理的隐藏（见 `hide_pending`）。
pub fn hiding() -> bool {
    hide_pending(
        HIDE_REQ.load(Ordering::Relaxed),
        FADING.load(Ordering::Relaxed),
    )
}

/// 片段快捷键（M25 规则 13）走和唤起快捷键同一套判断：淡出途中重新显示（停在“片段”）、不可见时显示；
/// 可见且没在隐藏时一律交给前端（`HotkeyPressed`，由前端按录制框、对话框、当前分类决定）。
pub fn snippets_action(visible: bool, hide_pending: bool) -> ToggleAction {
    match toggle_action(
        visible,
        hide_pending,
        false,
        false,
        Trigger::Snippets,
        u64::MAX,
    ) {
        ToggleAction::RequestHide => ToggleAction::HotkeyPressed,
        a => a,
    }
}

/// 以窗口实际可见性为准切换。可见时不直接隐藏，请前端先播淡出再调 `hide_panel`；
/// 前端失效时由兜底线程隐藏。
pub fn toggle(app: &AppHandle, t0: Option<u64>, trigger: Trigger) {
    if under_overlay(app) {
        return;
    }
    let Some(w) = window(app) else { return };
    let visible = match w.is_visible() {
        Ok(v) => v,
        Err(e) => return log::warn!("读取面板可见性失败：{e}"),
    };
    let state = app.state::<AppState>();
    let keep_visible =
        state.onboarding.load(Ordering::SeqCst) || state.dialog_open.load(Ordering::SeqCst);
    // 时钟回拨（差为负）当作很久以前隐藏，宁可漏挡一次也不让托盘失灵
    let since = crate::clock::now_ms().saturating_sub(LAST_HIDE_MS.load(Ordering::Relaxed));
    let since = u64::try_from(since).unwrap_or(u64::MAX);
    let snip_back = state.snip_by_hotkey.load(Ordering::SeqCst);
    match toggle_action(visible, hiding(), keep_visible, snip_back, trigger, since) {
        ToggleAction::Show { then_hotkey } => {
            show(app, t0, trigger);
            // 引导中先切到别的应用（面板失焦隐藏）再按快捷键，也算试按成功。
            // 排在 show 的主线程任务之后发，前端先收到 panel-shown、重新打开引导，再收到这个
            if then_hotkey {
                on_main(app, |app| {
                    crate::events::emit(app, crate::events::HOTKEY_PRESSED, "panel")
                });
            }
        }
        ToggleAction::Reshow => show_panel(app, t0, trigger),
        ToggleAction::RequestHide => request_hide(app),
        ToggleAction::HotkeyPressed => {
            // 对话框开着、面板却已失焦（用户点去了别的应用）：这次按键只把面板拉回焦点，不发 hotkey-pressed，
            // 免得录制框把它当成按下了当前快捷键。引导中照发：首次运行面板可见但未取得焦点时试按也算成功
            let focused = crate::panel::has_key(&w);
            if !focused {
                refocus(app);
            }
            if focused || state.onboarding.load(Ordering::SeqCst) {
                crate::events::emit(app, crate::events::HOTKEY_PRESSED, "panel")
            }
        }
        ToggleAction::Back => crate::events::emit(app, crate::events::HOTKEY_PRESSED, "back"),
        ToggleAction::Ignore => {}
    }
}

/// 把可见的面板拉回前台并取得键盘焦点（对话框开着、面板失焦时按快捷键）。
pub fn refocus(app: &AppHandle) {
    on_main(app, |app| {
        if let Some(w) = window(app)
            && let Err(e) = front_and_focus(app, &w)
        {
            log::warn!("面板取得焦点失败：{e}");
        }
    });
}

fn request_hide(app: &AppHandle) {
    let req = REQ_SEQ.fetch_add(1, Ordering::Relaxed);
    HIDE_REQ.store(req, Ordering::Relaxed);
    crate::events::emit(app, crate::events::PANEL_HIDE_REQUESTED, ());
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(HIDE_FALLBACK);
        // 期间隐藏过或重新唤起过（编号已变）就不再动
        if HIDE_REQ.load(Ordering::Relaxed) == req {
            log::warn!("前端未响应隐藏请求，后端直接隐藏");
            hide(&app);
        }
    });
}

pub fn theme_of(a: Appearance) -> Option<Theme> {
    match a {
        Appearance::System => None,
        Appearance::Light => Some(Theme::Light),
        Appearance::Dark => Some(Theme::Dark),
    }
}

/// 窗口外观跟随设置（毛玻璃明暗随之变化）：面板、截图遮罩与贴图一起换；失败只记日志。
pub fn apply_theme(app: &AppHandle, a: Appearance) {
    on_main(app, move |app| {
        for (label, w) in app.webview_windows() {
            if let Err(e) = w.set_theme(theme_of(a)) {
                log::warn!("设置窗口 {label} 外观失败：{e}");
            }
        }
    });
}

/// 新建遮罩 / 贴图窗口时用的外观，与 `apply_theme` 一致。
pub fn current_theme(app: &AppHandle) -> Option<Theme> {
    theme_of(app.state::<AppState>().settings().appearance)
}

/// 面板最小尺寸：完整 720 × 520，精简 360 × 400（M04 规则 5、M27 规则 2）。
pub fn min_size(style: PanelStyle) -> (f64, f64) {
    match style {
        PanelStyle::Full => (720.0, 520.0),
        PanelStyle::Compact => (360.0, 400.0),
    }
}

/// 当前样式要用的尺寸。
fn style_size(s: &Settings) -> (f64, f64) {
    match s.panel_style {
        PanelStyle::Full => s.panel_size,
        PanelStyle::Compact => s.compact_size,
    }
}

/// 物理尺寸换成逻辑像素；不可见或小于 `min` 时不记。
pub fn size_to_remember(
    phys: (u32, u32),
    sf: f64,
    visible: bool,
    min: (f64, f64),
) -> Option<(f64, f64)> {
    let size = (phys.0 as f64 / sf, phys.1 as f64 / sf);
    (visible && size.0 >= min.0 && size.1 >= min.1).then_some(size)
}

/// 把拖出来的尺寸记进当前样式那一项（两种样式各自记住，M27 规则 2）；没变返回 false。
fn remembered(s: &mut Settings, size: (f64, f64)) -> bool {
    let slot = match s.panel_style {
        PanelStyle::Full => &mut s.panel_size,
        PanelStyle::Compact => &mut s.compact_size,
    };
    // 显示时 place() 按设置改尺寸也会触发 Resized，尺寸没变就不写
    if same_size(*slot, size) {
        return false;
    }
    *slot = size;
    true
}

/// 保存设置时面板样式变了：面板开着就当场按新样式重新定尺寸与位置；隐藏时等下次唤起的 place()（M27 规则 1）。
pub fn apply_style(app: &AppHandle) {
    on_main(app, |app| {
        let Some(w) = window(app) else { return };
        if !w.is_visible().unwrap_or(false) {
            return;
        }
        if let Err(e) = place(app, &w) {
            log::warn!("按面板样式调整窗口失败：{e}");
        }
    });
}

/// 最近一次尺寸变化的编号；防抖期间又变了就放弃这次。
static RESIZE_SEQ: AtomicU64 = AtomicU64::new(0);
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(300);

/// 用户拖动改变面板尺寸后记住它；300 ms 防抖，失败只记日志。
pub fn remember_size(app: &AppHandle) {
    let seq = RESIZE_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(RESIZE_DEBOUNCE);
        if RESIZE_SEQ.load(Ordering::Relaxed) != seq {
            return;
        }
        let Some(w) = window(&app) else { return };
        let style = app.state::<AppState>().settings().panel_style;
        let read = || -> tauri::Result<_> {
            let p = w.inner_size()?;
            Ok(size_to_remember(
                (p.width, p.height),
                w.scale_factor()?,
                w.is_visible()?,
                min_size(style),
            ))
        };
        let size = match read() {
            Ok(Some(size)) => size,
            Ok(None) => return,
            Err(e) => return log::warn!("读取面板尺寸失败：{e}"),
        };
        let state = app.state::<AppState>();
        // 持 settings 锁写库，并发的 save_settings 不会被这里的旧字段覆盖（锁序 settings → store，无反向路径）
        let mut s = state.settings();
        // 防抖期间样式被保存改了：这次的尺寸属于旧样式，不记
        if s.panel_style != style || !remembered(&mut s, size) {
            return;
        }
        if let Err(e) = state.store().save_settings(&s) {
            log::warn!("保存面板尺寸失败：{e}");
        }
    });
}

/// 逻辑尺寸相差不超过 1 px 视为相同（分数缩放下物理像素换算有舍入）。
fn same_size(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() <= 1.0 && (a.1 - b.1).abs() <= 1.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn tray_open_keeps_only_a_real_macos_target() {
        use super::{Trigger, paste_target};
        assert_eq!(
            paste_target(Trigger::Tray, Some(7)),
            if cfg!(target_os = "macos") { 7 } else { 0 }
        );
        assert_eq!(paste_target(Trigger::Tray, None), 0);
        assert_eq!(paste_target(Trigger::Hotkey, Some(7)), 7);
        assert_eq!(paste_target(Trigger::Relaunch, Some(7)), 7);
        assert_eq!(paste_target(Trigger::Hotkey, None), 0);
    }

    #[test]
    fn show_waits_for_frontend_ready_and_keeps_last_trigger() {
        use super::{Trigger, gate_show};
        let mut pending = None;
        assert!(!gate_show(false, &mut pending, Trigger::Relaunch));
        assert!(!gate_show(false, &mut pending, Trigger::Hotkey));
        assert_eq!(pending, Some(Trigger::Hotkey));
        let mut none = None;
        assert!(gate_show(true, &mut none, Trigger::Tray));
        assert_eq!(none, None);
    }

    use super::*;
    const SIZE: (f64, f64) = (960.0, 640.0);

    #[test]
    fn size_to_remember_ignores_hidden_and_too_small() {
        let full = min_size(PanelStyle::Full);
        assert_eq!(full, (720.0, 520.0));
        assert_eq!(
            size_to_remember((1920, 1280), 2.0, true, full),
            Some((960.0, 640.0))
        );
        assert_eq!(size_to_remember((1920, 1280), 2.0, false, full), None);
        assert_eq!(size_to_remember((1400, 1000), 2.0, true, full), None); // 700 × 500 < 720 × 520
        // 精简面板最小 360 × 400（M27 规则 2）
        let compact = min_size(PanelStyle::Compact);
        assert_eq!(
            size_to_remember((720, 800), 2.0, true, compact),
            Some((360.0, 400.0))
        );
        assert_eq!(size_to_remember((720, 798), 2.0, true, compact), None);
        assert!(same_size(SIZE, (960.5, 639.5)));
        assert!(!same_size(SIZE, (962.0, 640.0)));
    }

    #[test]
    fn remember_size_picks_field_by_style() {
        let mut s = xpaste_core::Settings {
            panel_style: PanelStyle::Compact,
            ..Default::default()
        };
        assert!(remembered(&mut s, (380.0, 450.0)));
        assert_eq!((s.compact_size, s.panel_size), ((380.0, 450.0), SIZE));
        // 与现值相差不超过 1 px 不算变化
        assert!(!remembered(&mut s, (380.5, 449.5)));
        s.panel_style = PanelStyle::Full;
        assert!(remembered(&mut s, (1000.0, 700.0)));
        assert_eq!(
            (s.compact_size, s.panel_size),
            ((380.0, 450.0), (1000.0, 700.0))
        );
    }

    #[test]
    fn toggle_action_keeps_panel_while_dialog_open() {
        use Trigger::*;
        assert_eq!(
            toggle_action(true, false, true, false, Hotkey, 9999),
            ToggleAction::HotkeyPressed
        );
        assert_eq!(
            toggle_action(true, false, false, false, Hotkey, 9999),
            ToggleAction::RequestHide
        );
    }

    #[test]
    fn toggle_action_by_trigger() {
        use Trigger::*;
        let show = |then_hotkey| ToggleAction::Show { then_hotkey };
        assert_eq!(
            toggle_action(true, false, true, false, Hotkey, 9999),
            ToggleAction::HotkeyPressed
        );
        assert_eq!(
            toggle_action(true, false, true, false, Tray, 9999),
            ToggleAction::RequestHide
        ); // 托盘不算试按
        assert_eq!(
            toggle_action(true, false, true, false, Relaunch, 9999),
            ToggleAction::RequestHide
        );
        assert_eq!(
            toggle_action(true, true, false, false, Hotkey, 9999),
            ToggleAction::Reshow
        );
        assert_eq!(
            toggle_action(false, false, false, false, Tray, 120),
            ToggleAction::Ignore
        );
        assert_eq!(
            toggle_action(false, false, false, false, Tray, 300),
            show(false)
        );
        assert_eq!(
            toggle_action(false, false, false, false, Hotkey, 120),
            show(false)
        );
        assert_eq!(
            toggle_action(false, false, true, false, Hotkey, 9999),
            show(true)
        );
        assert_eq!(
            toggle_action(false, false, true, false, Tray, 9999),
            show(false)
        );
    }
    #[test]
    fn hotkey_goes_back_from_snippets_brought_by_snippet_hotkey() {
        use Trigger::*;
        // 片段快捷键带进“片段”后按唤起快捷键：不隐藏，交给前端切回用户记住的分类（M25 规则 13）
        assert_eq!(
            toggle_action(true, false, false, true, Hotkey, 9999),
            ToggleAction::Back
        );
        // 对话框开着时仍按对话框处理；淡出途中仍是重新唤起；托盘、再次启动照常隐藏；不可见时照常显示
        assert_eq!(
            toggle_action(true, false, true, true, Hotkey, 9999),
            ToggleAction::HotkeyPressed
        );
        assert_eq!(
            toggle_action(true, true, false, true, Hotkey, 9999),
            ToggleAction::Reshow
        );
        assert_eq!(
            toggle_action(true, false, false, true, Tray, 9999),
            ToggleAction::RequestHide
        );
        assert_eq!(
            toggle_action(true, false, false, true, Relaunch, 9999),
            ToggleAction::RequestHide
        );
        assert_eq!(
            toggle_action(false, false, false, true, Hotkey, 9999),
            ToggleAction::Show { then_hotkey: false }
        );
    }

    #[test]
    fn snippets_hotkey_reshows_while_hiding() {
        // 淡出途中（Esc / 点外面以后）按片段快捷键：重新显示并停在“片段”，不发给正在隐藏的前端
        assert_eq!(snippets_action(true, true), ToggleAction::Reshow);
        // 可见且没在隐藏：交给前端（切到“片段”或隐藏）
        assert_eq!(snippets_action(true, false), ToggleAction::HotkeyPressed);
        assert_eq!(
            snippets_action(false, false),
            ToggleAction::Show { then_hotkey: false }
        );
    }

    #[test]
    fn reshow_during_native_fade() {
        assert!(!hide_pending(0, 0));
        assert!(hide_pending(7, 0));
        assert!(hide_pending(0, 9)); // Esc 后原生淡出途中（没有 HIDE_REQ）
        assert_eq!(
            toggle_action(true, hide_pending(0, 9), false, false, Trigger::Hotkey, 0),
            ToggleAction::Reshow
        );
    }

    #[test]
    fn native_fade_in_mirrors_fade_out() {
        use Trigger::*;
        assert_eq!(fade_in_ms(true, "glass", true, Hotkey), Some(90));
        assert_eq!(fade_in_ms(true, "glass", true, Relaunch), Some(90));
        assert_eq!(fade_in_ms(true, "glass", true, Tray), Some(240));
        assert_eq!(fade_in_ms(true, "glass", false, Hotkey), None); // 已可见（淡出途中重新唤起）或减少动态效果
        assert_eq!(fade_in_ms(true, "opaque", true, Hotkey), None);
        assert_eq!(fade_in_ms(false, "glass", true, Hotkey), None);
    }

    #[test]
    fn native_fade_only_for_macos_system_material() {
        assert_eq!(fade_out_ms(true, "glass", true), Some(160));
        assert_eq!(fade_out_ms(true, "opaque", true), None); // 底板随网页内容淡出
        assert_eq!(fade_out_ms(true, "glass", false), None); // 减少动态效果
        assert_eq!(fade_out_ms(false, "glass", true), None); // Windows 不做
    }

    #[test]
    fn snippets_trigger_serializes() {
        assert_eq!(
            serde_json::to_string(&Trigger::Snippets).unwrap(),
            "\"snippets\""
        );
    }

    #[test]
    fn trigger_serializes_lowercase_for_panel_shown() {
        let j = |t| serde_json::to_value(t).unwrap();
        assert_eq!(j(Trigger::Hotkey), "hotkey");
        assert_eq!(j(Trigger::Tray), "tray");
        assert_eq!(j(Trigger::Relaunch), "relaunch");
    }

    #[test]
    fn windows_material_falls_back_but_win10_stays_opaque() {
        use window_vibrancy::Error as E;
        let never = || -> Result<(), E> { panic!("Windows 10 不试 Acrylic") };
        assert_eq!(windows_material(Ok(()), never), "glass");
        assert_eq!(
            windows_material(Err(E::UnsupportedPlatformVersion("win10")), never),
            "opaque"
        );
        assert_eq!(
            windows_material(Err(E::NotMainThread("x")), || Ok(())),
            "glass"
        );
        assert_eq!(
            windows_material(Err(E::NotMainThread("x")), || Err(E::NotMainThread("y"))),
            "opaque"
        );
    }

    #[test]
    fn theme_of_maps_appearance() {
        assert_eq!(theme_of(Appearance::System), None);
        assert_eq!(theme_of(Appearance::Light), Some(tauri::Theme::Light));
        assert_eq!(theme_of(Appearance::Dark), Some(tauri::Theme::Dark));
    }

    #[test]
    fn centered_horizontally_top_at_one_sixth() {
        let work = Rect {
            x: 0.0,
            y: 0.0,
            w: 1920.0,
            h: 1080.0,
        };
        assert_eq!(place_in_work_area(work, SIZE), (480.0, 180.0));
    }

    #[test]
    fn respects_monitor_origin() {
        let work = Rect {
            x: 1920.0,
            y: 0.0,
            w: 1920.0,
            h: 1080.0,
        };
        assert_eq!(place_in_work_area(work, SIZE), (2400.0, 180.0));
    }

    #[test]
    fn clamps_into_small_work_area() {
        let work = Rect {
            x: 0.0,
            y: 25.0,
            w: 1280.0,
            h: 695.0,
        }; // 1280 × 720 减去 25 px 菜单栏
        let (x, y) = place_in_work_area(work, SIZE);
        assert_eq!(x, 160.0);
        assert_eq!(y, 80.0); // 25 + 695 − 640，贴底而不是出屏
    }

    #[test]
    fn mixed_dpi_macos_hits_external_monitor() {
        let cursor = (5000.0, 100.0);
        // 1x 外接屏在 Retina 主屏（1512 pt 宽）右侧
        assert!(monitor_contains(
            cursor,
            2.0,
            (1512.0, 0.0),
            (1920.0, 1080.0),
            1.0,
            true
        ));
        assert!(!monitor_contains(
            cursor,
            2.0,
            (0.0, 0.0),
            (3024.0, 1964.0),
            2.0,
            true
        ));
    }

    #[test]
    fn physical_space_hit_test_windows() {
        let (pos, size) = ((1920.0, 0.0), (1920.0, 1080.0));
        assert!(monitor_contains(
            (2500.0, 100.0),
            1.5,
            pos,
            size,
            1.0,
            false
        ));
        assert!(!monitor_contains(
            (1000.0, 100.0),
            1.5,
            pos,
            size,
            1.0,
            false
        ));
    }
}
