//! 菜单栏 / 托盘图标（规格说明 M17）。图标由 `make icons` 从 docs/brand 生成。

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
#[cfg(windows)]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry, include_image};

use xpaste_core::health::PauseKind;

use crate::events::{CONFIRM_CLEAR, OPEN_SETTINGS, emit};
use crate::state::AppState;
use crate::{hotkey, panel};

struct Handles {
    menu: Menu<Wry>,
    open: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    /// “停止录制”：只在录制中插在第一项（M24）
    rec_stop: MenuItem<Wry>,
    version: MenuItem<Wry>,
    /// “隐藏 / 显示全部贴图（n）”（M23 规则 9）
    pins: MenuItem<Wry>,
    /// “改字…”“表情包制作…”“改字设置…”：各自开着时依次插在“隐藏全部贴图”后面
    edit: MenuItem<Wry>,
    meme: MenuItem<Wry>,
    edit_settings: MenuItem<Wry>,
    /// “新版本 <版本> 可更新…”（官方构建）或“下载新版本 <版本>…”（源码构建）：发现新版本后插在版本号上面（M28 规则 4、7）
    update: MenuItem<Wry>,
    /// “暂停健康提醒”子菜单 / “继续健康提醒”：紧跟“暂停记录”，总开关开着时二选一显示（健康管家 §4.6）
    health_pause: Submenu<Wry>,
    health_resume: MenuItem<Wry>,
}

static TRAY: OnceLock<Handles> = OnceLock::new();
/// 启动时快捷键注册失败：第一项改为“更换唤起快捷键…”，点击打开设置。
static HOTKEY_FAILED: AtomicBool = AtomicBool::new(false);

pub fn open_label(label: &str) -> String {
    format!("打开 xPaste（{label}）")
}

pub fn pause_label(paused: bool) -> &'static str {
    if paused {
        "继续记录"
    } else {
        "暂停记录"
    }
}

/// 菜单“停止录制（<录屏快捷键>）”；没设录屏快捷键时不带括号。
pub fn rec_stop_label(hotkey_label: &str) -> String {
    if hotkey_label.is_empty() {
        "停止录制".into()
    } else {
        format!("停止录制（{hotkey_label}）")
    }
}

/// 菜单“表情包制作…（<快捷键>）”；没设快捷键时不带括号。
pub fn meme_label(hotkey_label: &str) -> String {
    if hotkey_label.is_empty() {
        "表情包制作…".into()
    } else {
        format!("表情包制作…（{hotkey_label}）")
    }
}

/// 菜单“隐藏全部贴图（n）”或“显示全部贴图（n）”；没有贴图时为“隐藏全部贴图”（菜单项禁用）。
pub fn pins_label(n: usize, hidden: bool) -> String {
    match (n, hidden) {
        (0, _) => "隐藏全部贴图".into(),
        (n, true) => format!("显示全部贴图（{n}）"),
        (n, false) => format!("隐藏全部贴图（{n}）"),
    }
}

pub fn version_label(v: &str) -> String {
    format!("xPaste {v}")
}

/// 官方构建在应用内更新，源码构建去 Release 页下载（M28 规则 7）。
pub fn update_label(v: &str, official: bool) -> String {
    if official {
        format!("新版本 {v} 可更新…")
    } else {
        format!("下载新版本 {v}…")
    }
}

// macOS 用模板图，系统按菜单栏明暗自动反色；Windows 用彩色图
fn icon(paused: bool) -> Image<'static> {
    #[cfg(target_os = "macos")]
    let (normal, dim) = (
        include_image!("icons/tray/macos.png"),
        include_image!("icons/tray/macos-paused.png"),
    );
    #[cfg(not(target_os = "macos"))]
    let (normal, dim) = (
        include_image!("icons/tray/windows.png"),
        include_image!("icons/tray/windows-paused.png"),
    );
    if paused { dim } else { normal }
}

fn set_text(item: impl FnOnce(&Handles) -> &MenuItem<Wry>, text: &str) {
    if let Some(h) = TRAY.get()
        && let Err(e) = item(h).set_text(text)
    {
        log::warn!("更新托盘菜单文字失败：{e}");
    }
}

/// 暂停状态变化：换菜单文字和图标。
pub fn set_paused(app: &AppHandle, on: bool) {
    set_text(|h| &h.pause, pause_label(on));
    if let Some(tray) = app.tray_by_id("main") {
        let r = tray
            .set_icon(Some(icon(on)))
            .and_then(|()| tray.set_icon_as_template(cfg!(target_os = "macos")));
        if let Err(e) = r {
            log::warn!("更新托盘图标失败：{e}");
        }
    }
}

/// 贴图张数或隐藏状态变化：换菜单文字，没有贴图时禁用。
pub fn set_pins(n: usize, hidden: bool) {
    set_text(|h| &h.pins, &pins_label(n, hidden));
    if let Some(h) = TRAY.get()
        && let Err(e) = h.pins.set_enabled(n > 0)
    {
        log::warn!("更新托盘菜单可用状态失败：{e}");
    }
}

/// 录制中的菜单栏标题（`rec::tray_title`）；`None` 清空。
pub fn set_recording(app: &AppHandle, elapsed: Option<std::time::Duration>) {
    if let Some(tray) = app.tray_by_id("main")
        && let Err(e) = tray.set_title(elapsed.map(crate::rec::tray_title))
    {
        log::warn!("更新托盘标题失败：{e}");
    }
}

/// 录制中在菜单第一项插入“停止录制”，停止后移除。重复调用不重复插入。
pub fn show_stop_item(app: &AppHandle, on: bool) {
    let Some(h) = TRAY.get() else {
        return;
    };
    let shown = h.menu.get(h.rec_stop.id()).is_some();
    let r = if on && !shown {
        let key = hotkey::label(&app.state::<AppState>().settings().rec_hotkey);
        h.rec_stop
            .set_text(rec_stop_label(&key))
            .and_then(|()| h.menu.insert(&h.rec_stop, 0))
    } else if !on && shown {
        h.menu.remove(&h.rec_stop)
    } else {
        Ok(())
    };
    if let Err(e) = r {
        log::warn!("更新托盘“停止录制”失败：{e}");
    }
}

/// 发现新版本：在版本号上面插入 `update_label` 的那一项，已插入时只换文字。
pub fn show_update(v: &str, official: bool) {
    let Some(h) = TRAY.get() else {
        return;
    };
    let r = h.update.set_text(update_label(v, official)).and_then(|()| {
        if h.menu.get(h.update.id()).is_some() {
            return Ok(());
        }
        let at = h
            .menu
            .items()?
            .iter()
            .position(|i| i.id() == h.version.id());
        h.menu.insert(&h.update, at.unwrap_or(0))
    });
    if let Err(e) = r {
        log::warn!("更新托盘的新版本项失败：{e}");
    }
}

/// 拿掉新版本那一项（用户忽略了这个版本，M28 规则 8）。
pub fn hide_update() {
    if let Some(h) = TRAY.get()
        && h.menu.get(h.update.id()).is_some()
        && let Err(e) = h.menu.remove(&h.update)
    {
        log::warn!("移除托盘的新版本项失败：{e}");
    }
}

/// 健康提醒的托盘项显隐：（显示“暂停”子菜单，显示“继续”项）
pub fn health_menu_state(enabled: bool, paused: bool) -> (bool, bool) {
    (enabled && !paused, enabled && paused)
}

/// 改字、表情包开着（含此构建带 Pro）时显示它们的菜单项，关着时移除；表情包的带上快捷键。启动和保存设置后调用。
pub fn refresh_menu(app: &AppHandle) {
    let Some(h) = TRAY.get() else {
        return;
    };
    let (edit, meme, key, health) = {
        let state = app.state::<AppState>();
        let s = state.settings();
        (
            hotkey::edit_enabled() && s.edit_enabled,
            crate::meme::enabled() && s.meme_enabled,
            hotkey::label(s.effective_meme_hotkey()),
            s.health_enabled,
        )
    };
    let (show_pause, show_resume) = health_menu_state(health, crate::health::is_paused());
    let update = || -> tauri::Result<()> {
        h.meme.set_text(meme_label(&key))?;
        let items = h.menu.items()?;
        let after = items.iter().position(|i| i.id() == h.pins.id());
        let mut at = after.map_or(0, |i| i + 1);
        for (item, on) in [(&h.edit, edit), (&h.meme, meme), (&h.edit_settings, edit)] {
            let shown = h.menu.get(item.id()).is_some();
            if on && !shown {
                h.menu.insert(item, at)?;
            } else if !on && shown {
                h.menu.remove(item)?;
            }
            at += usize::from(on);
        }
        // 健康提醒：紧跟“暂停记录”
        let mut at = h
            .menu
            .items()?
            .iter()
            .position(|i| i.id() == h.pause.id())
            .map_or(0, |i| i + 1);
        let pause_sub = &h.health_pause;
        let resume = &h.health_resume;
        let rows: [(&dyn tauri::menu::IsMenuItem<Wry>, bool); 2] =
            [(pause_sub, show_pause), (resume, show_resume)];
        for (item, on) in rows {
            let shown = h.menu.get(item.id()).is_some();
            if on && !shown {
                h.menu.insert(item, at)?;
            } else if !on && shown {
                h.menu.remove(item)?;
            }
            at += usize::from(on);
        }
        Ok(())
    };
    if let Err(e) = update() {
        log::warn!("更新托盘“改字”“表情包制作”“健康提醒”失败：{e}");
    }
}

/// 快捷键改成功后更新第一项文字，并恢复“打开 xPaste”的点击行为。
pub fn set_hotkey_label(shortcut: &str) {
    HOTKEY_FAILED.store(false, Ordering::SeqCst);
    set_text(|h| &h.open, &open_label(&hotkey::label(shortcut)));
}

pub fn hotkey_failed() -> bool {
    HOTKEY_FAILED.load(Ordering::SeqCst)
}

pub fn mark_hotkey_failed() {
    HOTKEY_FAILED.store(true, Ordering::SeqCst);
    set_text(|h| &h.open, "更换唤起快捷键…");
}

fn open_settings(app: &AppHandle) {
    panel::show(app, None, panel::Trigger::Tray);
    emit(app, OPEN_SETTINGS, ());
}

pub fn setup(app: &App) -> tauri::Result<()> {
    let official = crate::update::official(app.handle());
    let (open_text, paused) = {
        let state = app.state::<AppState>();
        (
            open_label(&hotkey::label(&state.settings().hotkey)),
            state.paused.load(Ordering::SeqCst),
        )
    };
    let open = MenuItem::with_id(app, "open", open_text, true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", pause_label(paused), true, None::<&str>)?;
    let clear = MenuItem::with_id(app, "clear", "清空历史…", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
    let logs = MenuItem::with_id(app, "logs", "导出日志", true, None::<&str>)?;
    let translate = MenuItem::with_id(app, "translate", "翻译…", true, None::<&str>)?;
    let pins = MenuItem::with_id(app, "pins", pins_label(0, false), false, None::<&str>)?;
    let version = MenuItem::with_id(
        app,
        "version",
        version_label(&app.package_info().version.to_string()),
        false,
        None::<&str>,
    )?;
    let edit = MenuItem::with_id(app, "edit", "改字…", true, None::<&str>)?;
    let meme = MenuItem::with_id(app, "meme", meme_label(""), true, None::<&str>)?;
    let edit_settings = MenuItem::with_id(app, "edit-settings", "改字设置…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 xPaste", true, None::<&str>)?;
    let rec_stop = MenuItem::with_id(app, "rec-stop", rec_stop_label(""), true, None::<&str>)?;
    let update = MenuItem::with_id(
        app,
        "update",
        update_label("", official),
        true,
        None::<&str>,
    )?;
    let health_pause = Submenu::with_id_and_items(
        app,
        "health-pause",
        "暂停健康提醒",
        true,
        &[
            &MenuItem::with_id(app, "health-pause-hour", "1 小时", true, None::<&str>)?,
            &MenuItem::with_id(app, "health-pause-tomorrow", "到明天", true, None::<&str>)?,
        ],
    )?;
    let health_resume =
        MenuItem::with_id(app, "health-resume", "继续健康提醒", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &translate,
            &pins,
            &PredefinedMenuItem::separator(app)?,
            &pause,
            &clear,
            &settings,
            &logs,
            &PredefinedMenuItem::separator(app)?,
            &version,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    // 应用内更新只在官方构建里有（M28 规则 7）：“导出日志”后面加“检查更新…”
    if official {
        let check = MenuItem::with_id(app, "check-update", "检查更新…", true, None::<&str>)?;
        let at = menu.items()?.iter().position(|i| i.id() == logs.id());
        menu.insert(&check, at.map_or(0, |i| i + 1))?;
    }

    TrayIconBuilder::with_id("main")
        .icon(icon(paused))
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip("xPaste")
        .menu(&menu)
        // macOS 点击打开菜单；Windows 左键切换面板、右键打开菜单
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" if HOTKEY_FAILED.load(Ordering::SeqCst) => open_settings(app),
            "open" => panel::show(app, None, panel::Trigger::Tray),
            "pause" => {
                let paused = app.state::<AppState>().paused.load(Ordering::SeqCst);
                crate::commands::settings::set_paused_inner(app, !paused);
            }
            "health-pause-hour" => crate::health::pause(app, PauseKind::Hour),
            "health-pause-tomorrow" => crate::health::pause(app, PauseKind::Tomorrow),
            "health-resume" => crate::health::resume(app),
            "clear" => {
                panel::show(app, None, panel::Trigger::Tray);
                emit(app, CONFIRM_CLEAR, ());
            }
            "settings" => open_settings(app),
            // 成功时访达 / 资源管理器里选中导出的文件，失败发系统通知（M17 规则 2）
            "logs" => {
                if let Err(e) = crate::diag::export(app) {
                    log::warn!("导出日志失败：{e}");
                    crate::notify(app, &format!("导出日志失败：{e}"));
                }
            }
            // 输入卡片（M26 规则 20）
            "translate" => crate::trcard::open_input(app),
            "pins" => crate::shot::toggle_pins(app),
            "rec-stop" => crate::rec::stop(app),
            "meme" => {
                // 空白打开不读库，也不会失败
                let _ = crate::meme::open(app, &[], crate::meme::Entry::Tray);
            }
            "edit" => crate::textedit::open_bg(app, crate::textedit::Source::Blank),
            "edit-settings" => {
                crate::commands::panel::open_panel_settings(app.clone(), Some("edit".into()))
            }
            "update" if crate::update::official(app) => crate::update::open_window(app),
            "update" => crate::update::open(app),
            "check-update" => crate::update::open_window(app),
            // 录制中退出由 ExitRequested 里的 rec::hold_exit 先停止、写完文件再退出（M24 规则 8）
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            #[cfg(windows)]
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // 双击时两次松开都报成单击：第一次打开、第二次又关上。双击间隔内的第二次不算
                static LAST: std::sync::Mutex<Option<std::time::Instant>> =
                    std::sync::Mutex::new(None);
                let mut last = LAST
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let now = std::time::Instant::now();
                let double = last.is_some_and(|t| {
                    now.duration_since(t).as_millis()
                        < u128::from(xpaste_platform::double_click_ms())
                });
                *last = Some(now);
                if !double {
                    panel::toggle(tray.app_handle(), None, panel::Trigger::Tray);
                }
            }
            #[cfg(not(windows))]
            let _ = (tray, event);
        })
        .build(app)?;
    let _ = TRAY.set(Handles {
        menu,
        open,
        pause,
        pins,
        rec_stop,
        version,
        edit,
        meme,
        edit_settings,
        update,
        health_pause,
        health_resume,
    });
    refresh_menu(app.handle());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_menu_state_cases() {
        assert_eq!(health_menu_state(false, false), (false, false));
        assert_eq!(health_menu_state(false, true), (false, false));
        assert_eq!(health_menu_state(true, false), (true, false));
        assert_eq!(health_menu_state(true, true), (false, true));
    }

    #[test]
    fn labels() {
        assert_eq!(open_label("⌘ + Shift + V"), "打开 xPaste（⌘ + Shift + V）");
        assert_eq!(pause_label(true), "继续记录");
        assert_eq!(pause_label(false), "暂停记录");
        assert_eq!(pins_label(2, false), "隐藏全部贴图（2）");
        assert_eq!(pins_label(2, true), "显示全部贴图（2）");
        assert_eq!(pins_label(0, false), "隐藏全部贴图");
        assert_eq!(version_label("0.1.0"), "xPaste 0.1.0");
        assert_eq!(update_label("0.8.0", false), "下载新版本 0.8.0…");
        assert_eq!(update_label("0.8.0", true), "新版本 0.8.0 可更新…");
        assert_eq!(rec_stop_label("⌥ + Shift + R"), "停止录制（⌥ + Shift + R）");
        assert_eq!(rec_stop_label(""), "停止录制");
        assert_eq!(meme_label("⌥ + Shift + E"), "表情包制作…（⌥ + Shift + E）");
        assert_eq!(meme_label(""), "表情包制作…");
    }

    // 托盘未建时 set_text 不做事，只验失败标志；本文件外的测试不碰 HOTKEY_FAILED
    #[test]
    fn hotkey_failed_cleared_by_label() {
        mark_hotkey_failed();
        assert!(hotkey_failed());
        set_hotkey_label("CmdOrCtrl+Shift+V");
        assert!(!hotkey_failed());
    }
}
