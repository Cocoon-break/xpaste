use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::error::AppError;
use crate::state::AppState;

/// 录屏只在 macOS 上做（M24）：Windows 上从不注册录屏快捷键。
const REC_SUPPORTED: bool = cfg!(target_os = "macos");

/// 十一个全局快捷键，空串表示不启用。
#[derive(Clone, Copy)]
pub struct Keys<'a> {
    pub panel: &'a str,
    pub shot: &'a str,
    pub rec: &'a str,
    pub translate: &'a str,
    pub pins: &'a str,
    pub line: &'a str,
    pub belt: &'a str,
    pub mixer: &'a str,
    pub meme: &'a str,
    pub edit: &'a str,
    pub snippets: &'a str,
}

impl<'a> Keys<'a> {
    /// 按设置取：便签、传送带、搅拌机、表情包、改字的总开关关着时为空串
    pub fn of(s: &'a xpaste_core::Settings) -> Self {
        Keys {
            panel: &s.hotkey,
            shot: &s.shot_hotkey,
            rec: &s.rec_hotkey,
            translate: &s.translate_hotkey,
            pins: &s.pins_hotkey,
            line: s.effective_line_hotkey(),
            belt: s.effective_belt_hotkey(),
            mixer: s.effective_mixer_hotkey(),
            meme: s.effective_meme_hotkey(),
            edit: s.effective_edit_hotkey(),
            // 片段快捷键是免费功能，没有总开关（M25 规则 13）
            snippets: &s.snippet_hotkey,
        }
    }
}

/// 改字（Pro）是否可用（与表情包同一个条件，含正版判断），正式构建还要这一端已经发布（`TE_SHIPS`，没过发布门槛前是 false；
/// 开发构建不看它）。不可用时不注册快捷键，托盘、面板、截图、贴图、打开方式和设置页都没有改字。
/// 设置里的总开关由 `effective_edit_hotkey` 体现。改字的入口都经这里，不直接看 `line::enabled`。
pub fn edit_enabled() -> bool {
    ships(
        crate::line::enabled(),
        cfg!(debug_assertions),
        xpaste_pro::TE_SHIPS,
    )
}

fn ships(line: bool, debug: bool, shipped: bool) -> bool {
    line && (debug || shipped)
}

/// 注销全部后注册唤起、截图、录屏、翻译、隐藏全部贴图、便签、传送带、搅拌机、表情包与改字快捷键（后九个为空串表示不启用，跳过；
/// 不含晾衣绳的版本不注册便签、传送带、搅拌机、表情包与改字）；任何失败都视为被占用。
/// 十个都会尝试注册，按唤起、截图、录屏、翻译、贴图、便签、传送带、搅拌机、表情包、改字的顺序返回第一个失败：
/// `HotkeyTaken` / `ShotHotkeyTaken` / `RecHotkeyTaken` / `TranslateHotkeyTaken` / `PinsHotkeyTaken` / `LineHotkeyTaken` /
/// `BeltHotkeyTaken` / `MixerHotkeyTaken` / `MemeHotkeyTaken` / `EditHotkeyTaken`。
pub fn register(app: &AppHandle, k: &Keys) -> Result<(), AppError> {
    let gs = app.global_shortcut();
    let taken = |e: tauri_plugin_global_shortcut::Error| log::debug!("全局快捷键插件错误：{e}");
    let panel_ok = gs
        .unregister_all()
        .and_then(|()| gs.register(k.panel))
        .map_err(taken)
        .is_ok();
    // 传送带的退回快捷键也跟着注销了，它按需另行注册
    crate::belt::forget_back();
    let shot_ok = k.shot.is_empty() || gs.register(k.shot).map_err(taken).is_ok();
    let rec_ok = !REC_SUPPORTED || k.rec.is_empty() || gs.register(k.rec).map_err(taken).is_ok();
    let tr_ok = k.translate.is_empty() || gs.register(k.translate).map_err(taken).is_ok();
    let pins_ok = k.pins.is_empty() || gs.register(k.pins).map_err(taken).is_ok();
    let line_ok =
        !crate::line::enabled() || k.line.is_empty() || gs.register(k.line).map_err(taken).is_ok();
    let belt_ok =
        !crate::belt::enabled() || k.belt.is_empty() || gs.register(k.belt).map_err(taken).is_ok();
    let mixer_ok = !crate::mixer::enabled()
        || k.mixer.is_empty()
        || gs.register(k.mixer).map_err(taken).is_ok();
    let meme_ok =
        !crate::meme::enabled() || k.meme.is_empty() || gs.register(k.meme).map_err(taken).is_ok();
    let edit_ok =
        !edit_enabled() || k.edit.is_empty() || gs.register(k.edit).map_err(taken).is_ok();
    // 连按两下修饰键不交给全局快捷键插件，另装监听；装不上（没有辅助功能权限）由 `double_tap_needs_perm` 报，不算被占用
    let snippets_ok = k.snippets.is_empty()
        || xpaste_core::double_tap(k.snippets).is_some()
        || gs.register(k.snippets).map_err(taken).is_ok();
    sync_double_tap(app, k.snippets);
    first_failure([
        panel_ok,
        shot_ok,
        rec_ok,
        tr_ok,
        pins_ok,
        line_ok,
        belt_ok,
        mixer_ok,
        meme_ok,
        edit_ok,
        snippets_ok,
    ])
}

/// 按唤起、截图、录屏、翻译、贴图、便签、传送带、搅拌机、表情包、改字、片段的顺序取第一个没注册上的。
fn first_failure(ok: [bool; 11]) -> Result<(), AppError> {
    const ERRS: [fn() -> AppError; 11] = [
        || AppError::HotkeyTaken,
        || AppError::ShotHotkeyTaken,
        || AppError::RecHotkeyTaken,
        || AppError::TranslateHotkeyTaken,
        || AppError::PinsHotkeyTaken,
        || AppError::LineHotkeyTaken,
        || AppError::BeltHotkeyTaken,
        || AppError::MixerHotkeyTaken,
        || AppError::MemeHotkeyTaken,
        || AppError::EditHotkeyTaken,
        || AppError::SnippetHotkeyTaken,
    ];
    match ok.iter().position(|&ok| !ok) {
        Some(i) => Err(ERRS[i]()),
        None => Ok(()),
    }
}

/// 截图、录屏、翻译、贴图、便签、传送带、搅拌机、表情包、改字、片段快捷键各自是否该注册却没注册上（空串不启用；Windows 上录屏从不注册，
/// 不含晾衣绳的版本不注册便签、传送带、搅拌机、表情包和改字，不算）。
#[allow(clippy::too_many_arguments)]
pub fn unregistered(
    app: &AppHandle,
    shot: &str,
    rec: &str,
    translate: &str,
    pins: &str,
    line: &str,
    belt: &str,
    mixer: &str,
    meme: &str,
    edit: &str,
    snippets: &str,
) -> (bool, bool, bool, bool, bool, bool, bool, bool, bool, bool) {
    let gs = app.global_shortcut();
    let missing = |s: &str| !s.is_empty() && !gs.is_registered(s);
    (
        missing(shot),
        REC_SUPPORTED && missing(rec),
        missing(translate),
        missing(pins),
        crate::line::enabled() && missing(line),
        crate::belt::enabled() && missing(belt),
        crate::mixer::enabled() && missing(mixer),
        crate::meme::enabled() && missing(meme),
        edit_enabled() && missing(edit),
        xpaste_core::double_tap(snippets).is_none() && missing(snippets),
    )
}

/// 连按两下修饰键的监听（M25 规则 13）
struct Tap {
    /// 片段快捷键是连按两下哪个修饰键
    want: Option<xpaste_core::TapMod>,
    watch: Option<(xpaste_core::TapMod, xpaste_platform::DoubleTapWatch)>,
    /// 有线程正在装监听（装的时候不持锁），别的不再重复装
    installing: bool,
}

static TAP: Mutex<Tap> = Mutex::new(Tap {
    want: None,
    watch: None,
    installing: false,
});

fn tap() -> MutexGuard<'static, Tap> {
    TAP.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 片段快捷键是连按两下修饰键时装上监听，换了键就换，不是这种形式时卸掉（M25 规则 13）。
/// 注册快捷键、拿到辅助功能权限时调；没有权限时装不上，拿到权限后再调就补装上。
pub fn sync_double_tap(app: &AppHandle, snippets: &str) {
    let want = xpaste_core::double_tap(snippets);
    let old = {
        let mut t = tap();
        t.want = want;
        if t.watch.as_ref().map(|w| w.0) == want {
            return;
        }
        t.watch.take()
    };
    if let Some((_, old)) = old {
        // 放锁后在别的线程丢：Windows 上要等钩子线程退出（最多 500 ms），调用方可能是主线程
        spawn(app, "double-tap-unwatch", move |_| drop(old));
        log::info!("片段快捷键 停止监听连按修饰键");
    }
    if want.is_some() {
        // macOS 必须在主线程装；Windows 装的时候要等钩子线程就绪，在别的线程装
        #[cfg(target_os = "macos")]
        crate::panel::on_main(app, install_double_tap);
        #[cfg(not(target_os = "macos"))]
        spawn(app, "double-tap-watch", install_double_tap);
    }
}

fn install_double_tap(app: &AppHandle) {
    let key = {
        let mut t = tap();
        let Some(key) = t.want else { return };
        if t.watch.is_some() || t.installing {
            return;
        }
        t.installing = true;
        key
    };
    let a = app.clone();
    // 回调在主线程（macOS）或钩子线程（Windows）上来：只投到主线程，不在这里做事、不拿锁
    let watch =
        xpaste_platform::watch_double_tap(key, move || crate::panel::on_main(&a, snippets_pressed));
    let (unwanted, retry) = {
        let mut t = tap();
        t.installing = false;
        match watch {
            Some(w) if t.want == Some(key) => {
                t.watch = Some((key, w));
                log::info!("片段快捷键 开始监听连按修饰键");
                (None, false)
            }
            None => {
                if xpaste_platform::accessibility_trusted() {
                    log::warn!("片段快捷键 连按修饰键监听装不上");
                } else {
                    log::info!("片段快捷键 连按修饰键跳过 reason=perm");
                }
                (None, false)
            }
            // 装的这会儿又换了键或不要了：放锁后丢，换了键就再装
            other => (other, t.want.is_some()),
        }
    };
    drop(unwanted);
    if retry {
        install_double_tap(app);
    }
}

/// 片段快捷键是连按两下修饰键、却没有辅助功能权限（装不上监听）：设置里提示授权后生效（M25 规则 13）。
pub fn double_tap_needs_perm(snippets: &str) -> bool {
    xpaste_core::double_tap(snippets).is_some() && !xpaste_platform::accessibility_trusted()
}

/// 退出时卸掉连按两下修饰键的监听。
pub fn unwatch_double_tap() {
    let old = tap().watch.take();
    drop(old);
}

/// 起一个具名线程；起不来时记警告。
fn spawn(app: &AppHandle, name: &str, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let app = app.clone();
    if let Err(e) = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || f(&app))
    {
        log::warn!("片段快捷键线程 {name} 启动失败：{e}");
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Role {
    Panel,
    Shot,
    Rec,
    Translate,
    Pins,
    Line,
    Belt,
    Mixer,
    Meme,
    Edit,
    Snippets,
}

/// 触发的快捷键是哪一个（M23 规则 1、M24、M26 规则 18）：按解析后的组合比较；截图、录屏、翻译、贴图为空串时不认。
/// Windows 上录屏不注册、设置里也不校验，它留着的组合可能正是翻译快捷键，不认录屏。
#[allow(clippy::too_many_arguments)]
pub fn role_of(
    pressed: &Shortcut,
    panel: &str,
    shot: &str,
    rec: &str,
    translate: &str,
    pins: &str,
    line: &str,
    belt: &str,
    mixer: &str,
    meme: &str,
    edit: &str,
    snippets: &str,
) -> Option<Role> {
    let is = |s: &str| !s.is_empty() && s.parse::<Shortcut>().is_ok_and(|k| k == *pressed);
    if is(panel) {
        Some(Role::Panel)
    } else if is(shot) {
        Some(Role::Shot)
    } else if REC_SUPPORTED && is(rec) {
        Some(Role::Rec)
    } else if is(translate) {
        Some(Role::Translate)
    } else if is(pins) {
        Some(Role::Pins)
    } else if crate::line::enabled() && is(line) {
        Some(Role::Line)
    } else if crate::belt::enabled() && is(belt) {
        Some(Role::Belt)
    } else if crate::mixer::enabled() && is(mixer) {
        Some(Role::Mixer)
    } else if crate::meme::enabled() && is(meme) {
        Some(Role::Meme)
    } else if edit_enabled() && is(edit) {
        Some(Role::Edit)
    } else if is(snippets) {
        Some(Role::Snippets)
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ShotRoute {
    /// 交给面板（`hotkey-pressed`，载荷 `"shot"` / `"rec"` / `"edit"` / `"translate"`）：录制框聚焦时写入录制框，
    /// 否则由面板调 `overlay_begin`（截图、录屏、改字）或 `trcard_press`（翻译）开始
    Recorder,
    Begin,
}

/// 设置或确认框开着、面板可见且有焦点时先交给面板（M15 规则 3）：网页收不到被全局注册拦下的按键，录制框只能这样拿到。
/// 其余情况直接开始；对话框开着时面板不隐藏（M15 规则 4，见 `shot::begin`）。
pub fn shot_route(dialog_open: bool, panel_visible: bool, panel_focused: bool) -> ShotRoute {
    if dialog_open && panel_visible && panel_focused {
        ShotRoute::Recorder
    } else {
        ShotRoute::Begin
    }
}

/// 截图快捷键按下：按 `shot_route` 通知面板或开始截图。主线程调用。
pub fn shot_pressed(app: &AppHandle) {
    overlay_pressed(app, crate::shot::Mode::Shot);
}

/// 改字快捷键按下：按 `shot_route` 通知面板或框选要改的图。主线程调用。
pub fn edit_pressed(app: &AppHandle) {
    overlay_pressed(app, crate::shot::Mode::Edit);
}

/// 翻译快捷键按下（M26 规则 18）：设置或确认框开着且面板有焦点时同截图交给面板（M15 规则 3：在录制框里就写入、不翻译，
/// 否则面板调 `trcard_press` 照常弹卡片），其余情况直接弹划词翻译卡片。主线程调用。
pub fn translate_pressed(app: &AppHandle) {
    let route = route_now(app);
    log::info!("translate 快捷键按下 {route:?}");
    match route {
        ShotRoute::Recorder => {
            crate::events::emit_to(app, "panel", crate::events::HOTKEY_PRESSED, "translate")
        }
        // 截图、录屏遮罩或长截图进行中不弹卡片：卡片在遮罩下面看不见，却会拿走键盘
        ShotRoute::Begin if crate::shot::active(app) || crate::longshot::active() => {}
        ShotRoute::Begin => crate::trcard::pressed(app),
    }
}

/// 隐藏 / 显示全部贴图快捷键按下（M23 规则 9）：同翻译，设置或确认框开着且面板有焦点时交给面板
/// （在录制框里就写入、不切换，否则面板调 `pins_toggle`），其余情况直接切换。主线程调用。
pub fn pins_pressed(app: &AppHandle) {
    let route = route_now(app);
    log::info!("pins 快捷键按下 {route:?}");
    match route {
        ShotRoute::Recorder => {
            crate::events::emit_to(app, "panel", crate::events::HOTKEY_PRESSED, "pins")
        }
        ShotRoute::Begin => crate::shot::toggle_pins(app),
    }
}

/// 片段快捷键按下（M25 规则 13）：面板可见且没在隐藏时一律通知面板（录制框聚焦就写入，对话框开着就不动，
/// 否则切到“片段”或隐藏，由前端按当前分类决定）；淡出途中重新显示、不可见时直接显示，都切到“片段”。主线程调用。
pub fn snippets_pressed(app: &AppHandle) {
    use crate::panel::{ToggleAction, Trigger};
    let action = crate::panel::snippets_action(crate::panel::visible(app), crate::panel::hiding());
    log::info!("snippets 快捷键按下 {action:?}");
    match action {
        ToggleAction::HotkeyPressed => {
            crate::events::emit_to(app, "panel", crate::events::HOTKEY_PRESSED, "snippets")
        }
        ToggleAction::Reshow => crate::panel::show_panel(app, None, Trigger::Snippets),
        ToggleAction::Show { .. } => crate::panel::show(app, None, Trigger::Snippets),
        ToggleAction::RequestHide | ToggleAction::Back | ToggleAction::Ignore => {}
    }
}

/// 按面板此刻的状态取 `shot_route`。
fn route_now(app: &AppHandle) -> ShotRoute {
    let (visible, focused) = app.get_webview_window("panel").map_or((false, false), |w| {
        (w.is_visible().unwrap_or(false), crate::panel::has_key(&w))
    });
    let dialog_open = app.state::<AppState>().dialog_open.load(Ordering::SeqCst);
    shot_route(dialog_open, visible, focused)
}

/// 截图或录屏快捷键要开遮罩时：按 `shot_route` 通知面板或开始（遮罩已上屏时退出、冻结中忽略，见 `shot::begin`）。
fn overlay_pressed(app: &AppHandle, mode: crate::shot::Mode) {
    let route = route_now(app);
    log::info!("{} 快捷键按下 {route:?}", mode.as_str());
    match route {
        ShotRoute::Recorder => {
            crate::events::emit_to(app, "panel", crate::events::HOTKEY_PRESSED, mode.as_str())
        }
        ShotRoute::Begin => crate::shot::begin(app, mode),
    }
}

/// 录屏快捷键按下（M24 规则 1）：录制中（含开始中）停止，停止写文件期间忽略，空闲时按截图的规则开遮罩。主线程调用。
pub fn rec_pressed(app: &AppHandle) {
    use crate::rec::Phase;
    match crate::rec::phase(app) {
        Phase::Recording => {
            log::info!("rec 快捷键按下，停止录制");
            crate::rec::stop(app);
        }
        Phase::Stopping => log::info!("rec 快捷键按下，正在停止，忽略"),
        // 遮罩已上屏时再按退出、冻结中忽略，交给 shot_route 与 Session::try_begin_at
        Phase::Idle => overlay_pressed(app, crate::shot::Mode::Rec),
    }
}

/// 启动时注册失败的系统通知文案：被占用的几个一起说，“、”连接，最后两个用“与”。
#[allow(clippy::too_many_arguments)]
pub fn failure_notice(
    panel_failed: bool,
    shot_failed: bool,
    rec_failed: bool,
    translate_failed: bool,
    pins_failed: bool,
    line_failed: bool,
    belt_failed: bool,
    mixer_failed: bool,
    meme_failed: bool,
    edit_failed: bool,
    snippets_failed: bool,
) -> Option<String> {
    let names: Vec<_> = [
        (panel_failed, crate::locale::text("唤起", "Open xPaste")),
        (shot_failed, crate::locale::text("截图", "Screenshot")),
        (rec_failed, crate::locale::text("录屏", "Screen Recording")),
        (translate_failed, crate::locale::text("翻译", "Translate")),
        (pins_failed, crate::locale::text("贴图", "Floating Images")),
        (line_failed, crate::locale::text("便签", "Quick Notes")),
        (belt_failed, crate::locale::text("传送带", "Paste Queue")),
        (mixer_failed, crate::locale::text("搅拌机", "Mixer")),
        (meme_failed, crate::locale::text("表情包", "Meme Maker")),
        (
            edit_failed,
            crate::locale::text("改字", "Edit Text in Images"),
        ),
        (snippets_failed, crate::locale::text("片段", "Snippets")),
    ]
    .into_iter()
    .filter_map(|(failed, name)| failed.then_some(name))
    .collect();
    let (last, rest) = names.split_last()?;
    if crate::locale::english() {
        return Some(format!(
            "Shortcuts already in use for {}. Choose different shortcuts in Settings.",
            names.join(", ")
        ));
    }
    let names = match rest {
        [] => (*last).to_string(),
        _ => format!("{}与{last}", rest.join("、")),
    };
    Some(format!("{names}快捷键被其他应用占用，请在设置中更换"))
}

type Layout = std::collections::BTreeMap<String, String>;
static KEYCAPS: Mutex<Layout> = Mutex::new(Layout::new());

/// TIS 要在主线程上查询。原生菜单和后台生成的提示共享最近一次的键帽。
#[tauri::command]
pub fn keyboard_layout(app: AppHandle) -> Layout {
    let layout = xpaste_platform::keyboard_layout();
    {
        let mut old = KEYCAPS.lock().unwrap_or_else(PoisonError::into_inner);
        if *old == layout {
            return layout;
        }
        old.clone_from(&layout);
    }
    crate::tray::refresh_hotkeys(&app);
    layout
}

/// 快捷键字符串 → 显示标签（如 `⌘ + Shift + V`）；规则与前端 `hotkeyLabel` 一致。
pub fn label(shortcut: &str) -> String {
    let caps = KEYCAPS.lock().unwrap_or_else(PoisonError::into_inner);
    label_in(shortcut, &caps)
}

fn label_in(shortcut: &str, caps: &Layout) -> String {
    let mac = cfg!(target_os = "macos");
    if let Some(tap) = xpaste_core::double_tap(shortcut) {
        use xpaste_core::TapMod;
        let cap = match tap {
            TapMod::Alt => {
                if mac {
                    "⌥"
                } else {
                    "Alt"
                }
            }
            TapMod::Control => {
                if mac {
                    "⌃"
                } else {
                    "Ctrl"
                }
            }
            TapMod::Command => {
                if mac {
                    "⌘"
                } else {
                    "Win"
                }
            }
            TapMod::Shift => {
                if mac {
                    "⇧"
                } else {
                    "Shift"
                }
            }
        };
        return format!("{cap} {cap}");
    }
    let (mut m, mut c, mut a, mut s, mut key) = (false, false, false, false, String::new());
    for t in shortcut.split('+').map(|t| t.trim().to_ascii_lowercase()) {
        match t.as_str() {
            "commandorcontrol" | "cmdorctrl" | "command" | "cmd" | "super" => m = true,
            // 字面的 Control 键：macOS 上是 ⌃，和 ⌘ 不同；Windows 上就是 Ctrl，与 CommandOrControl 合并显示
            "control" | "ctrl" => c = true,
            "alt" => a = true,
            "shift" => s = true,
            "" => {}
            _ => key = t.to_ascii_uppercase(),
        }
    }
    let key = match key.as_str() {
        "SPACE" => "Space",
        "UP" => "↑",
        "DOWN" => "↓",
        "LEFT" => "←",
        "RIGHT" => "→",
        k => caps.get(k).map_or(k, String::as_str),
    };
    let parts = [
        (m, if mac { "⌘" } else { "Ctrl" }),
        (c && (mac || !m), if mac { "⌃" } else { "Ctrl" }),
        (a, if mac { "⌥" } else { "Alt" }),
        (s, "Shift"),
        (!key.is_empty(), key),
    ];
    parts
        .iter()
        .filter(|p| p.0)
        .map(|p| p.1)
        .collect::<Vec<_>>()
        .join(" + ")
}

#[cfg(test)]
mod tests {
    use super::{
        REC_SUPPORTED, Role, ShotRoute, failure_notice, first_failure, label, role_of, shot_route,
    };
    use crate::error::AppError;

    // 先不发：正式构建里没发的一端没有改字，开发构建照常；没有 Pro 的哪种构建都没有
    #[test]
    fn edit_needs_ship_flag_outside_debug() {
        use super::ships;
        assert!(!ships(true, false, false));
        assert!(ships(true, false, true));
        assert!(ships(true, true, false));
        assert!(!ships(false, true, true));
        // 测试是开发构建：只看 Pro 在不在
        assert_eq!(super::edit_enabled(), crate::line::enabled());
    }

    #[test]
    fn shot_goes_to_panel_only_while_dialog_open_and_panel_focused() {
        use ShotRoute::*;
        assert_eq!(shot_route(true, true, true), Recorder);
        // 面板失焦（切去了别的应用）、对话框没开或面板不可见：照常截图
        assert_eq!(shot_route(true, true, false), Begin);
        assert_eq!(shot_route(false, true, true), Begin);
        assert_eq!(shot_route(false, true, false), Begin);
        assert_eq!(shot_route(false, false, false), Begin);
        assert_eq!(shot_route(true, false, false), Begin);
        assert_eq!(shot_route(true, false, true), Begin);
    }

    #[test]
    fn failure_notice_names_every_taken_hotkey() {
        let tail = "快捷键被其他应用占用，请在设置中更换";
        let n = |p, s, r| {
            failure_notice(
                p, s, r, false, false, false, false, false, false, false, false,
            )
        };
        assert_eq!(n(false, false, false), None);
        for (flags, names) in [
            ((true, false, false), "唤起"),
            ((false, true, false), "截图"),
            ((false, false, true), "录屏"),
            ((true, true, false), "唤起与截图"),
            ((true, false, true), "唤起与录屏"),
            ((false, true, true), "截图与录屏"),
            ((true, true, true), "唤起、截图与录屏"),
        ] {
            assert_eq!(n(flags.0, flags.1, flags.2), Some(format!("{names}{tail}")));
        }
        assert_eq!(
            failure_notice(
                false, false, false, true, false, false, false, false, false, false, false
            ),
            Some(format!("翻译{tail}"))
        );
        assert_eq!(
            failure_notice(
                true, true, true, true, false, false, false, false, false, false, false
            ),
            Some(format!("唤起、截图、录屏与翻译{tail}"))
        );
        assert_eq!(
            failure_notice(
                false, false, false, false, false, true, false, false, false, false, false
            ),
            Some(format!("便签{tail}"))
        );
        assert_eq!(
            failure_notice(
                true, true, true, true, false, true, false, false, false, false, false
            ),
            Some(format!("唤起、截图、录屏、翻译与便签{tail}"))
        );
        assert_eq!(
            failure_notice(
                false, false, false, false, false, false, true, false, false, false, false
            ),
            Some(format!("传送带{tail}"))
        );
        assert_eq!(
            failure_notice(
                false, false, false, false, false, true, true, false, false, false, false
            ),
            Some(format!("便签与传送带{tail}"))
        );
        assert_eq!(
            failure_notice(
                false, false, false, false, false, false, true, true, false, false, false
            ),
            Some(format!("传送带与搅拌机{tail}"))
        );
        assert_eq!(
            failure_notice(
                false, false, false, false, false, false, false, false, false, true, false
            ),
            Some(format!("改字{tail}"))
        );
        assert_eq!(
            failure_notice(
                false, false, false, false, true, false, false, false, false, false, false
            ),
            Some(format!("贴图{tail}"))
        );
        assert_eq!(
            failure_notice(
                true, true, true, true, true, false, false, false, false, false, false
            ),
            Some(format!("唤起、截图、录屏、翻译与贴图{tail}"))
        );
    }

    #[test]
    fn role_of_dispatches() {
        let shot = "Alt+Shift+A".parse().unwrap();
        let panel = "CommandOrControl+Shift+V".parse().unwrap();
        let rec = "Alt+Shift+R".parse().unwrap();
        let (p, s, r) = ("CommandOrControl+Shift+V", "Alt+Shift+A", "Alt+Shift+R");
        let t = "Alt+Shift+T";
        let l = "Alt+Shift+N";
        assert_eq!(
            role_of(&shot, p, s, r, t, "", l, "", "", "", "", ""),
            Some(Role::Shot)
        );
        assert_eq!(
            role_of(&panel, p, s, r, t, "", l, "", "", "", "", ""),
            Some(Role::Panel)
        );
        // Windows 不注册录屏快捷键（REC_SUPPORTED），也就不认
        assert_eq!(
            role_of(&rec, p, s, r, t, "", l, "", "", "", "", ""),
            REC_SUPPORTED.then_some(Role::Rec)
        );
        // 截图、录屏为空串表示不启用：不认
        assert_eq!(role_of(&shot, p, "", r, t, "", l, "", "", "", "", ""), None);
        assert_eq!(role_of(&rec, p, s, "", t, "", l, "", "", "", "", ""), None);
        assert_eq!(
            role_of(&panel, p, "", "", "", "", "", "", "", "", "", ""),
            Some(Role::Panel)
        );
    }

    #[test]
    fn role_of_translate() {
        let tr = "Alt+Shift+T".parse().unwrap();
        let (p, s, r) = ("CommandOrControl+Shift+V", "Alt+Shift+A", "Alt+Shift+R");
        assert_eq!(
            role_of(&tr, p, s, r, "alt+shift+t", "", "", "", "", "", "", ""),
            Some(Role::Translate)
        );
        // 为空串表示不启用：不认
        assert_eq!(role_of(&tr, p, s, r, "", "", "", "", "", "", "", ""), None);
        // Windows 上录屏不注册（M24）：翻译用了留着默认值的录屏组合时按翻译认，不能开录屏
        let rec = "Alt+Shift+R".parse().unwrap();
        let want = if cfg!(target_os = "macos") {
            Role::Rec
        } else {
            Role::Translate
        };
        assert_eq!(
            role_of(&rec, p, s, r, r, "", "", "", "", "", "", ""),
            Some(want)
        );
    }

    #[test]
    fn role_of_dispatches_pins() {
        let k = "Alt+Shift+H".parse().unwrap();
        let (p, s, r, t) = (
            "CommandOrControl+Shift+V",
            "Alt+Shift+A",
            "Alt+Shift+R",
            "Alt+Shift+T",
        );
        assert_eq!(
            role_of(&k, p, s, r, t, "alt+shift+h", "", "", "", "", "", ""),
            Some(Role::Pins)
        );
        // 默认不设：空串不认
        assert_eq!(role_of(&k, p, s, r, t, "", "", "", "", "", "", ""), None);
    }

    #[test]
    fn role_of_line() {
        let key = "Alt+Shift+N".parse().unwrap();
        let (p, s, r, t) = (
            "CommandOrControl+Shift+V",
            "Alt+Shift+A",
            "Alt+Shift+R",
            "Alt+Shift+T",
        );
        // 不含晾衣绳的版本不注册便签，也就不认
        assert_eq!(
            role_of(&key, p, s, r, t, "", "alt+shift+n", "", "", "", "", ""),
            crate::line::enabled().then_some(Role::Line)
        );
        // 为空串表示不启用：不认
        assert_eq!(role_of(&key, p, s, r, t, "", "", "", "", "", "", ""), None);
    }

    #[test]
    fn role_of_belt() {
        let key = "Alt+Shift+B".parse().unwrap();
        let (p, s, r, t) = (
            "CommandOrControl+Shift+V",
            "Alt+Shift+A",
            "Alt+Shift+R",
            "Alt+Shift+T",
        );
        assert_eq!(
            role_of(&key, p, s, r, t, "", "", "alt+shift+b", "", "", "", ""),
            crate::belt::enabled().then_some(Role::Belt)
        );
        assert_eq!(role_of(&key, p, s, r, t, "", "", "", "", "", "", ""), None);
    }

    #[test]
    fn role_of_mixer() {
        let key = "Alt+Shift+M".parse().unwrap();
        let (p, s, r, t) = (
            "CommandOrControl+Shift+V",
            "Alt+Shift+A",
            "Alt+Shift+R",
            "Alt+Shift+T",
        );
        assert_eq!(
            role_of(&key, p, s, r, t, "", "", "", "alt+shift+m", "", "", ""),
            crate::mixer::enabled().then_some(Role::Mixer)
        );
        assert_eq!(role_of(&key, p, s, r, t, "", "", "", "", "", "", ""), None);
    }

    #[test]
    fn role_of_meme() {
        let key = "Alt+Shift+E".parse().unwrap();
        let (p, s, r, t) = (
            "CommandOrControl+Shift+V",
            "Alt+Shift+A",
            "Alt+Shift+R",
            "Alt+Shift+T",
        );
        assert_eq!(
            role_of(&key, p, s, r, t, "", "", "", "", "alt+shift+e", "", ""),
            crate::meme::enabled().then_some(Role::Meme)
        );
        assert_eq!(role_of(&key, p, s, r, t, "", "", "", "", "", "", ""), None);
    }

    #[test]
    fn role_of_edit() {
        let key = "Alt+Shift+G".parse().unwrap();
        let (p, s, r, t) = (
            "CommandOrControl+Shift+V",
            "Alt+Shift+A",
            "Alt+Shift+R",
            "Alt+Shift+T",
        );
        assert_eq!(
            role_of(&key, p, s, r, t, "", "", "", "", "", "alt+shift+g", ""),
            super::edit_enabled().then_some(Role::Edit)
        );
        assert_eq!(role_of(&key, p, s, r, t, "", "", "", "", "", "", ""), None);
    }

    #[test]
    fn role_of_snippets() {
        let key = "Alt+Shift+S".parse().unwrap();
        let (p, s, r, t) = (
            "CommandOrControl+Shift+V",
            "Alt+Shift+A",
            "Alt+Shift+R",
            "Alt+Shift+T",
        );
        assert_eq!(
            role_of(&key, p, s, r, t, "", "", "", "", "", "", "alt+shift+s"),
            Some(Role::Snippets)
        );
        // 片段快捷键为空串时不误判
        assert_eq!(role_of(&key, p, s, r, t, "", "", "", "", "", "", ""), None);
    }

    #[test]
    fn failure_notice_names_snippet_hotkey() {
        let n = failure_notice(
            false, false, false, false, false, false, false, false, false, false, true,
        );
        assert_eq!(
            n,
            Some("片段快捷键被其他应用占用，请在设置中更换".to_string())
        );
    }

    #[test]
    fn register_reports_first_failure_in_order() {
        let kind = |f: [bool; 11]| match first_failure(f) {
            Ok(()) => "ok",
            Err(AppError::HotkeyTaken) => "panel",
            Err(AppError::ShotHotkeyTaken) => "shot",
            Err(AppError::RecHotkeyTaken) => "rec",
            Err(AppError::TranslateHotkeyTaken) => "translate",
            Err(AppError::PinsHotkeyTaken) => "pins",
            Err(AppError::LineHotkeyTaken) => "line",
            Err(AppError::BeltHotkeyTaken) => "belt",
            Err(AppError::MixerHotkeyTaken) => "mixer",
            Err(AppError::MemeHotkeyTaken) => "meme",
            Err(AppError::EditHotkeyTaken) => "edit",
            Err(AppError::SnippetHotkeyTaken) => "snippets",
            Err(_) => "other",
        };
        assert_eq!(kind([true; 11]), "ok");
        // 第 i 个起往后都失败时，报的是第 i 个
        let names = [
            "panel",
            "shot",
            "rec",
            "translate",
            "pins",
            "line",
            "belt",
            "mixer",
            "meme",
            "edit",
            "snippets",
        ];
        for (i, name) in names.iter().enumerate() {
            let mut f = [true; 11];
            f[i..].fill(false);
            assert_eq!(kind(f), *name);
        }
    }

    #[test]
    fn hotkey_input_boundaries() {
        use xpaste_platform::{KeyInput, mac_key_input, windows_key_input};
        assert_eq!(
            mac_key_input(16, false, false, "z"),
            KeyInput::Chars("z".into())
        );
        assert_eq!(
            mac_key_input(8, false, true, "ç"),
            KeyInput::Chars("ç".into())
        );
        assert_eq!(mac_key_input(14, false, true, ""), KeyInput::Reset);
        assert_eq!(
            windows_key_input(0xde, false, false, false, None),
            KeyInput::Reset
        );
    }

    #[test]
    fn hotkey_label_respects_layout_without_changing_registration() {
        let de = super::Layout::from([("Y".to_string(), "Z".to_string())]);
        assert_eq!(
            super::label_in("Alt+Y", &de),
            if cfg!(target_os = "macos") {
                "⌥ + Z"
            } else {
                "Alt + Z"
            }
        );
        assert_ne!(
            "Alt+Y"
                .parse::<tauri_plugin_global_shortcut::Shortcut>()
                .unwrap(),
            "Alt+Z".parse().unwrap()
        );
    }

    #[test]
    fn hotkey_double_label() {
        assert_eq!(
            label("Double+Alt"),
            if cfg!(target_os = "macos") {
                "⌥ ⌥"
            } else {
                "Alt Alt"
            }
        );
    }

    #[test]
    fn label_follows_platform() {
        let mac = cfg!(target_os = "macos");
        assert_eq!(
            label("CommandOrControl+Shift+V"),
            if mac {
                "⌘ + Shift + V"
            } else {
                "Ctrl + Shift + V"
            }
        );
        assert_eq!(label("Alt+F2"), if mac { "⌥ + F2" } else { "Alt + F2" });
        assert_eq!(label("Control+Z"), if mac { "⌃ + Z" } else { "Ctrl + Z" });
        assert_eq!(
            label("CommandOrControl+Control+Z"),
            if mac { "⌘ + ⌃ + Z" } else { "Ctrl + Z" }
        );
        assert_eq!(
            label("Alt+Space"),
            if mac { "⌥ + Space" } else { "Alt + Space" }
        );
        assert_eq!(label("Alt+`"), if mac { "⌥ + `" } else { "Alt + `" });
        assert_eq!(label("Alt+Up"), if mac { "⌥ + ↑" } else { "Alt + ↑" });
    }

    #[test]
    fn symbol_and_space_keys_parse() {
        for k in [
            "CommandOrControl+`",
            "CommandOrControl+Shift+Space",
            "Alt+;",
            "Alt+\\",
            "Alt+Left",
            "Alt+F20",
        ] {
            assert!(
                k.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok(),
                "{k}"
            );
        }
    }
}
