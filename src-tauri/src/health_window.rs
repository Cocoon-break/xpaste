//! 健康管家浮层窗口（M35 规则 10、12）：铺满选中那块屏的可用区域，透明、置顶、不激活、不进截屏；
//! 平时整块点击穿透，只有页面报上来的牌子、水洼、芽、水珠能点。
//!
//! ponytail: 点击穿透复用 `line::hit_test` / `line::pass_through` 与 `trcard::click_through`，指针线程照
//! `mixer_window.rs` 抄了一份简化的（没有拖动换位置、没有键盘、不收拖放）。晾衣绳、传送带、搅拌机和这里已是第四个浮层，
//! 再改这几份指针循环里的任一处（或加第五个）时把它们合并成一个。
//!
//! 线程约定：`sync` 在 health 的 FLUSH 锁里调，`check` 在计时线程上调，都不能阻塞：窗口操作一律经
//! `panel::on_main` 投递，不取 health 的 STATE 锁。显隐与摆放只在主线程上做（`apply`），`SHOWN`、`AT`、`AWAY` 由它维护；显示着时跟光标换屏（M35 规则 10）也在这里，靠视图每秒变一次带着走，不另起线程。
//! 设置里的样式预览（`preview` / `preview_end`，设计 4.7）照同样的规矩：只投递，不取 STATE / FLUSH。
//! macOS 上浮层建好就改成永远成不了 key window（`never_key`，只在主线程上、`build` 里做）：点它键盘不动。
//! `hand_back` 留着兜底（正常情况下浮层没拿键盘，交还什么都不做），也只投递。

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use xpaste_core::health::View;

use crate::events::{HEALTH_PREVIEW, HEALTH_SHOWN, emit_to};

use crate::line::{hit_test, pass_through};
use crate::panel::{Rect, on_main};

pub const LABEL: &str = "health";
pub const PAGE: &str = "health.html";

const TICK: Duration = Duration::from_millis(50);
/// 视图变空后窗口再留这么久，让页面播完收起动画（潮水退下、呼吸光淡掉、浇水与“+1”、芽停 6 s 再缩回、水洼蒸发）
const HIDE_GRACE: Duration = Duration::from_secs(8);

/// 视图里有东西要画。提醒只在到点时出来（M35 规则 4），有就是到点了
fn drawn(v: &View) -> bool {
    v.rest.is_some() || v.water.is_some()
}

/// 上一次 `sync` 收到的视图有没有东西要画
static DRAWN: AtomicBool = AtomicBool::new(false);
/// 前台全屏、截图 / 录屏中：有东西要画也先藏（M35 规则 11）
static FULLSCREEN: AtomicBool = AtomicBool::new(false);
static CAPTURE: AtomicBool = AtomicBool::new(false);
/// 窗口在屏上；指针线程只在这期间跑
static SHOWN: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// 每次显示加一：指针线程发现变了就忘掉上次设下的点击穿透
static GEN: AtomicU64 = AtomicU64::new(0);
/// 每次定显隐（`apply`）加一：延时收起到点时看一眼，之后又定过就作废
static GRACE: AtomicU64 = AtomicU64::new(0);
/// 正画在哪块屏：显示器左上角（物理像素，认屏用）和它的可用区域（逻辑像素）；只在显示着时有意义，重新显示时跟光标
static AT: Mutex<Option<((i32, i32), Rect)>> = Mutex::new(None);
/// 显示着时光标从什么时候起待在别的哪块屏上（显示器左上角，物理像素），没有为 None（M35 规则 10，`pick_screen`）
static AWAY: Mutex<Option<((i32, i32), Instant)>> = Mutex::new(None);
/// 窗口左上角和换成逻辑像素要除的系数，在 `pointer_position` 的坐标空间里（同 mixer_window）
static FRAME: Mutex<((f64, f64), f64)> = Mutex::new(((0.0, 0.0), 1.0));
/// 页面报的能点的矩形（窗口内逻辑像素）
static HITS: Mutex<Vec<Rect>> = Mutex::new(Vec::new());

/// 预览哪一种提醒
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PreviewKind {
    Rest,
    Water,
}

/// `health-preview` 载荷
#[derive(Clone, Serialize)]
struct Preview {
    kind: PreviewKind,
    style: String,
}

/// 正在预览：期间不管总开关、真实视图和前台全屏，窗口一直显示在设置所在的屏上（截图 / 录屏照样藏）
static PREVIEW: Mutex<Option<Preview>> = Mutex::new(None);
/// 每次开始预览加一：兜底收尾的线程到点看一眼，之后又预览过就作废
static PREVIEW_SEQ: AtomicU64 = AtomicU64::new(0);
/// 页面没收尾（出错、没加载出来）时兜底：这么久后按真实视图恢复。页面自己 15 秒收，拖芽时不计
const PREVIEW_MAX: Duration = Duration::from_secs(60);

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 光标在别的屏上待满这么久才跟过去（M35 规则 10“约 1 秒”），划过屏幕边缘不来回跳。`apply` 约每秒一次
/// （牌子上的 sat / since 每秒变），实际 1–2 s；取 800 ms 不取 1 s：两次 `apply` 间隔差几毫秒不到 1 s 时，不拖到第三次（约 3 s）
const FOLLOW_AFTER: Duration = Duration::from_millis(800);

/// 选哪块屏（M35 规则 10，设计 4.6、4.7）。`panel`：预览时设置所在那块，摆在那儿不跟光标；
/// `current`：正画的那块（没在显示为 None）。刚要显示、或正画的那块拔掉了 → 光标那块；
/// 显示着、没按着键（`pressed`：拖芽、选文字时不挪，计时清掉）、光标在别的屏上待满 `FOLLOW_AFTER` → 跟过去；否则不动。
/// `away`：光标从什么时候起待在哪块别的屏上，返回新的（换了一块、回到正画的那块都从头算）
pub fn pick_screen(
    current: Option<usize>,
    screens: usize,
    cursor: usize,
    panel: Option<usize>,
    pressed: bool,
    away: Option<(usize, Instant)>,
    now: Instant,
) -> (usize, Option<(usize, Instant)>) {
    if let Some(p) = panel {
        return (p, None);
    }
    let c = match current {
        Some(c) if c < screens => c,
        _ => return (cursor, None),
    };
    if c == cursor || pressed {
        return (c, None);
    }
    let since = match away {
        Some((s, t)) if s == cursor => t,
        _ => now,
    };
    if now.saturating_duration_since(since) >= FOLLOW_AFTER {
        (cursor, None)
    } else {
        (c, Some((cursor, since)))
    }
}

/// 样式与种类对得上才预览：休息 tide / breath，喝水 sprout / drop
fn style_ok(kind: PreviewKind, style: &str) -> bool {
    match kind {
        PreviewKind::Rest => matches!(style, "tide" | "breath"),
        PreviewKind::Water => matches!(style, "sprout" | "drop"),
    }
}

/// 设置里点“预览”（设计 4.7）：显示浮层，发 `health-preview` 给页面，页面本地演一段，不碰真实计时和杯数。
/// 窗口刚建、页面还没就绪时这次发送会丢，页面就绪后 `replay_preview` 补发。只投递，不等。
pub fn preview(app: &AppHandle, kind: PreviewKind, style: String) {
    if !style_ok(kind, &style) {
        log::warn!("健康管家预览：样式不对，忽略");
        return;
    }
    log::info!("健康管家预览 {kind:?} {style}");
    let p = Preview { kind, style };
    *lock(&PREVIEW) = Some(p.clone());
    let seq = PREVIEW_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    on_main(app, move |app| {
        // 截图开始时 `hide_now` 把 CAPTURE 设上，平时由计时线程的 `check` 清掉；总开关关着时计时线程停着不跑，
        // 截过一次图后 CAPTURE 一直是 true，预览就永远出不来。这里当场重算一次（两个都只取各自的短锁，主线程上能调）
        CAPTURE.store(capturing(app), Ordering::SeqCst);
        apply(app, true);
        emit_to(app, LABEL, HEALTH_PREVIEW, p);
    });
    let a = app.clone();
    let spawned = std::thread::Builder::new()
        .name("health-preview".into())
        .spawn(move || {
            std::thread::sleep(PREVIEW_MAX);
            if PREVIEW_SEQ.load(Ordering::SeqCst) == seq {
                preview_end(&a);
            }
        });
    if let Err(e) = spawned {
        log::warn!("健康管家预览兜底线程启动失败：{e}");
    }
}

/// 页面就绪：还在预览就补发一次
pub fn replay_preview(app: &AppHandle) {
    let p = lock(&PREVIEW).clone();
    if let Some(p) = p {
        emit_to(app, LABEL, HEALTH_PREVIEW, p);
    }
}

/// 页面就绪：补发一次窗口在不在屏上。经主线程发，和 `show` / `hide` 发的排在一起，先后不乱
pub fn replay_shown(app: &AppHandle) {
    on_main(app, |app| {
        emit_to(app, LABEL, HEALTH_SHOWN, SHOWN.load(Ordering::SeqCst));
    });
}

/// 预览结束：按上一次真实视图重定显隐（没东西画就留 `HIDE_GRACE` 播完收起动画再藏）。只投递，不等。
pub fn preview_end(app: &AppHandle) {
    if lock(&PREVIEW).take().is_none() {
        return;
    }
    log::info!("健康管家预览结束");
    on_main(app, |app| {
        let drawn = DRAWN.load(Ordering::SeqCst);
        apply(app, drawn);
        // 预览时点了浮层：键盘还给设置；预览期间被挡下的面板失焦（点了别的应用）这时补上（M35 规则 15）
        if give_back(app, true) != KeyBack::Panel {
            crate::panel::hide_if_unfocused(app);
        }
    });
}

/// 正在预览：面板（设置）失焦不收，点浮层、拖芽时设置不关（M35 规则 15，`panel::blur_hides`）
pub fn previewing() -> bool {
    lock(&PREVIEW).is_some()
}

/// 浮层交还键盘去哪
#[derive(Debug, PartialEq)]
enum KeyBack {
    /// 浮层没拿键盘：不动
    Keep,
    /// 预览中、设置还在屏上：还给设置
    Panel,
    /// 撤下再上屏、不拿键盘，系统把键盘交回原来的应用（同 `mixer_window::keyboard` 的交还）
    Away,
}

fn key_back(has_key: bool, preview: bool, panel_up: bool) -> KeyBack {
    match (has_key, preview && panel_up) {
        (false, _) => KeyBack::Keep,
        (true, true) => KeyBack::Panel,
        (true, false) => KeyBack::Away,
    }
}

/// 浮层上的一次操作做完了（点了牌子按钮、点了或拖完芽）：浮层被点成了 key window 的话交还键盘，
/// 接着打字进原来的应用（M35 规则 12）。macOS 上浮层已 `never_key`，这里只是兜底。预览结束走 `preview_end`。只投递，不等。
pub fn hand_back(app: &AppHandle) {
    let preview = previewing();
    on_main(app, move |app| {
        give_back(app, preview);
    });
}

/// 主线程调用
fn give_back(app: &AppHandle, preview: bool) -> KeyBack {
    let Some(w) = app.get_webview_window(LABEL) else {
        return KeyBack::Keep;
    };
    let back = key_back(
        crate::panel::has_key(&w),
        preview,
        crate::panel::visible(app),
    );
    match back {
        KeyBack::Keep => {}
        KeyBack::Panel => {
            log::info!("健康管家浮层交还键盘给设置");
            crate::panel::regain_key(app);
        }
        KeyBack::Away => {
            log::info!("健康管家浮层交还键盘");
            // nonactivating panel 上 resignKeyWindow 只是通知，不会把键盘交出去；Windows 的浮层不激活（WS_EX_NOACTIVATE），拿不到键盘
            #[cfg(target_os = "macos")]
            if let Err(e) = w.hide().and_then(|()| crate::trcard::front(app, &w, false)) {
                log::warn!("健康管家浮层交还键盘失败：{e}");
            }
        }
    }
    back
}

/// 正在截图、录屏或长截图（M35 规则 11；长截图开始时截图会话已结束，要单独看）。只取各自的短锁，不等主线程
/// （面板失焦、快捷键处理也在主线程上调它们）
fn capturing(app: &AppHandle) -> bool {
    crate::shot::active(app) || crate::rec::is_busy(app) || crate::longshot::active()
}

/// 该不该当截图 / 录屏藏：`CAPTURE` 设着就藏；没设再现查一次（`live`）。截图快捷键的 `hide_now` 先设标志，
/// 截图会话要稍后才开始，这中间计时线程的 `check` 会把标志清回 false 并投递重新显示；投递到主线程时会话已开始，
/// 只看标志就会在冻结的画面上又显示出来（M35 规则 11）
fn captured(flag: bool, live: impl FnOnce() -> bool) -> bool {
    flag || live()
}

/// 预览中：窗口一直显示，不管前台全屏（截图 / 录屏照样藏）
fn with_preview(drawn: bool, fullscreen: bool, capture: bool, preview: bool) -> (bool, bool) {
    (drawn || preview, (fullscreen && !preview) || capture)
}

/// 页面报能点的地方：`[x, y, w, h]`，窗口内逻辑像素；非有限值、宽高不是正数的丢掉（同 `line::set_hits`）
pub fn set_hits(rects: Vec<[f64; 4]>) {
    *lock(&HITS) = rects
        .into_iter()
        .filter(|r| r.iter().all(|v| v.is_finite()) && r[2] > 0.0 && r[3] > 0.0)
        .map(|[x, y, w, h]| Rect { x, y, w, h })
        .collect();
}

/// 视图变了（health 的 FLUSH 锁里调）：有东西要画且不该藏 → 显示；否则隐藏。只投递，不等。
pub fn sync(app: &AppHandle, view: &View) {
    let drawn = drawn(view);
    DRAWN.store(drawn, Ordering::SeqCst);
    on_main(app, move |app| apply(app, drawn));
}

/// 该藏的条件（前台全屏, 截图录屏）从 `old` 变成 `new`：要按哪个“有没有东西画”重新定显隐，没变为 None。
/// 按这一轮要发的视图 `will` 算：`check` 在 flush 之前调，`DRAWN` 此刻还是上一轮的，按它会在全屏应用上闪一下
fn redo(old: (bool, bool), new: (bool, bool), will: bool) -> Option<bool> {
    (old != new).then_some(will)
}

#[derive(Debug, PartialEq)]
enum Hide {
    /// 不藏（该显示）
    No,
    Now,
    /// 过 `HIDE_GRACE` 再藏
    Later,
}

/// 怎么藏：该藏（前台全屏、截图录屏）的当场藏；正显示着、视图变空的等收起动画播完；本来就没显示的不用等
fn hide_how(shown: bool, drawn: bool, suppressed: bool) -> Hide {
    match (drawn, suppressed) {
        (_, true) => Hide::Now,
        (true, false) => Hide::No,
        (false, false) if shown => Hide::Later,
        (false, false) => Hide::Now,
    }
}

/// 延时收起到点：排下时的 `GRACE` 还是现在的才藏
fn grace_due(scheduled: u64, now: u64) -> bool {
    scheduled == now
}

/// 计时线程每轮调一次，在 health 的锁外（`fullscreen_front` 在 macOS 上要等主线程最多 1 s）：
/// 查截图 / 录屏与前台全屏，变了就按这一轮的视图重新定显隐（`redo`）。`next` 是这一轮要发的新视图（没变为 None）。
/// 前台全屏只在有东西要画时查：刚要出现时当场查，之后每 2 轮（约 2 s）查一次（M35 规则 11）。
pub fn check(app: &AppHandle, next: Option<&View>) {
    static ROUND: AtomicU32 = AtomicU32::new(0);
    let was = DRAWN.load(Ordering::SeqCst);
    let will = next.map_or(was, drawn);
    let fs = if !will {
        false
    } else if !was || ROUND.fetch_add(1, Ordering::Relaxed).is_multiple_of(2) {
        crate::line::fullscreen_front(app)
    } else {
        FULLSCREEN.load(Ordering::SeqCst)
    };
    let cap = capturing(app);
    let old = (
        FULLSCREEN.swap(fs, Ordering::SeqCst),
        CAPTURE.swap(cap, Ordering::SeqCst),
    );
    if old.0 != fs && will {
        log::info!("健康管家 前台全屏 {fs}");
    }
    if let Some(drawn) = redo(old, (fs, cap), will) {
        on_main(app, move |app| apply(app, drawn));
    }
}

/// 截图开始（`shot::begin`）：先藏起来。主线程上当场藏，别的线程投递，不等
pub fn hide_now(app: &AppHandle) {
    CAPTURE.store(true, Ordering::SeqCst);
    if std::thread::current().name() == Some("main") {
        hide(app);
    } else {
        on_main(app, hide);
    }
}

/// 总开关开着时启动后预建，免得第一次显示时现建 webview 空白一下
pub fn prewarm(app: &AppHandle) {
    on_main(app, |app| {
        if app.get_webview_window(LABEL).is_none() {
            build(app);
        }
    });
}

/// 建隐藏的窗口，参数同晾衣绳的 `prewarm`。主线程调用。
fn build(app: &AppHandle) -> Option<WebviewWindow> {
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(PAGE.into()))
        .title("xpaste-health")
        .theme(crate::panel::current_theme(app))
        .visible(false)
        .focused(false)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .accept_first_mouse(true)
        .inner_size(800.0, 600.0)
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .build();
    let w = match built {
        Ok(w) => w,
        Err(e) => {
            log::warn!("创建健康管家浮层失败：{e}");
            return None;
        }
    };
    // 在晾衣绳（2）下面、普通窗口上面；所有空间与全屏应用里都在（to_overlay_panel 已带上）
    #[cfg(target_os = "macos")]
    {
        use tauri_nspanel::ManagerExt;
        let panel = crate::shot::to_overlay_panel(&w, 1);
        if let Err(e) = &panel {
            log::warn!("健康管家浮层转换 NSPanel 失败：{e}");
        } else if let Ok(p) = app.get_webview_panel(LABEL) {
            p.set_becomes_key_only_if_needed(true);
        }
        match w.ns_window() {
            Ok(p) => {
                xpaste_platform::exclude_from_capture(p);
                // 点浮层不拿键盘（M35 规则 12）：becomesKeyOnlyIfNeeded 挡不住 WKWebView 要键盘，每点一次都成了 key，
                // `give_back` 撤下再上屏就闪一下、打断浇水动画。要在转成 NSPanel 之后做（子类派生自它的类）
                if panel.is_ok() {
                    xpaste_platform::never_key(p);
                }
            }
            Err(e) => log::warn!("健康管家浮层取不到窗口：{e}"),
        }
    }
    // 不进 Alt+Tab
    #[cfg(windows)]
    match w.hwnd() {
        Ok(h) => {
            xpaste_platform::tool_window(h.0 as isize);
            xpaste_platform::exclude_from_capture(h.0 as isize);
        }
        Err(e) => log::warn!("健康管家浮层取不到窗口句柄：{e}"),
    }
    if let Err(e) = crate::trcard::click_through(&w, true) {
        log::warn!("健康管家浮层设置点击穿透失败：{e}");
    }
    Some(w)
}

/// 定显隐、选屏、摆放。主线程调用。
fn apply(app: &AppHandle, drawn: bool) {
    let g = GRACE.fetch_add(1, Ordering::SeqCst) + 1;
    let preview = lock(&PREVIEW).is_some();
    let (drawn, suppressed) = with_preview(
        drawn,
        FULLSCREEN.load(Ordering::SeqCst),
        captured(CAPTURE.load(Ordering::SeqCst), || capturing(app)),
        preview,
    );
    let how = hide_how(SHOWN.load(Ordering::SeqCst), drawn, suppressed);
    match how {
        Hide::No => {}
        Hide::Now => return hide(app),
        Hide::Later => return hide_later(app, g),
    }
    let Some(w) = app.get_webview_window(LABEL).or_else(|| build(app)) else {
        return;
    };
    if let Err(e) = show(app, &w, preview) {
        log::warn!("显示健康管家浮层失败：{e}");
    }
}

/// 过 `HIDE_GRACE` 再藏（期间点击穿透、指针线程照旧，页面还报着的地方能点）。不在主线程上等：起个线程睡，到点投递。
/// 期间又定过显隐（新视图、该藏）就作废
fn hide_later(app: &AppHandle, g: u64) {
    let a = app.clone();
    let spawned = std::thread::Builder::new()
        .name("health-grace".into())
        .spawn(move || {
            std::thread::sleep(HIDE_GRACE);
            on_main(&a, move |app| {
                if grace_due(g, GRACE.load(Ordering::SeqCst)) {
                    hide(app);
                }
            });
        });
    if let Err(e) = spawned {
        log::warn!("健康管家延时收起线程启动失败：{e}");
        hide(app);
    }
}

/// 一块屏的可用区域（逻辑像素）和 `pointer_position` 坐标空间的换算系数（同 `float_drag::cursor_work`）
fn work_of(m: &Monitor) -> (Rect, f64) {
    let (sf, wa) = (m.scale_factor(), m.work_area());
    let work = Rect {
        x: wa.position.x as f64 / sf,
        y: wa.position.y as f64 / sf,
        w: wa.size.width as f64 / sf,
        h: wa.size.height as f64 / sf,
    };
    (work, if cfg!(target_os = "macos") { 1.0 } else { sf })
}

/// 上屏、选屏、摆放（`pick_screen`）。显示着时每次 `apply`（约每秒）都来，光标换屏满 `FOLLOW_AFTER` 就挪过去：
/// 同一扇窗，页面状态都在，页面按 resize 重排。`preview`：摆到设置（面板）所在的屏，取不到就光标那块（设计 4.7）
fn show(app: &AppHandle, w: &WebviewWindow, preview: bool) -> tauri::Result<()> {
    let mons = app.available_monitors()?;
    if mons.is_empty() {
        // 合盖、显示器都关了：没处画，标成不在屏上，提醒不算被看到（M35 规则 4）；有屏了下一轮 `apply` 再上屏
        hide(app);
        return Ok(());
    }
    let pos = |m: &Monitor| (m.position().x, m.position().y);
    let cursor = crate::panel::cursor_monitor(app)?
        .and_then(|c| mons.iter().position(|m| pos(m) == pos(&c)))
        .unwrap_or(0);
    let shown = SHOWN.load(Ordering::SeqCst);
    {
        let mut at = lock(&AT);
        let find = |p: (i32, i32)| mons.iter().position(|m| pos(m) == p);
        let current = at.filter(|_| shown).and_then(|(p, _)| find(p));
        let panel = preview.then(|| {
            crate::panel::window(app)
                .and_then(|p| p.current_monitor().ok().flatten())
                .and_then(|pm| find(pos(&pm)))
                .unwrap_or(cursor)
        });
        let mut away = lock(&AWAY);
        let since = away.and_then(|(p, t)| Some((find(p)?, t)));
        let (i, next) = pick_screen(
            current,
            mons.len(),
            cursor,
            panel,
            xpaste_platform::mouse_button_down(),
            since,
            Instant::now(),
        );
        *away = next.map(|(j, t)| (pos(&mons[j]), t));
        if shown && !preview && current.is_some_and(|c| c != i) {
            log::info!("健康管家浮层跟光标换屏");
        }
        let m = &mons[i];
        let (work, k) = work_of(m);
        let here = Some((pos(m), work));
        if !shown || *at != here {
            *lock(&FRAME) = ((work.x * k, work.y * k), k);
            crate::shot::place(w, (work.x * k, work.y * k), (work.w * k, work.h * k))?;
            *at = here;
        }
    }
    if !shown {
        crate::trcard::click_through(w, true)?;
        // Windows 只上屏、不提到置顶窗口的最上面（`trcard::front` 会 raise）：要在面板、遮罩、贴图、晾衣绳下面（M35 规则 12 层级）；
        // macOS 的 orderFrontRegardless 只在同层里往前，层级 1 本来就在晾衣绳（2）和贴图（3）下面
        #[cfg(windows)]
        xpaste_platform::show_no_activate(w.hwnd()?.0 as isize);
        #[cfg(not(windows))]
        crate::trcard::front(app, w, false)?;
        SHOWN.store(true, Ordering::SeqCst);
        emit_to(app, LABEL, HEALTH_SHOWN, true);
        GEN.fetch_add(1, Ordering::SeqCst);
        if !RUNNING.swap(true, Ordering::SeqCst) {
            spawn_pointer(app);
        }
        log::info!("健康管家浮层显示");
    }
    Ok(())
}

/// 浮层在屏上：计时线程据此只在提醒真被看到时走“没人理多久收起”（M35 规则 4）。只读原子量，哪个线程都能调
pub fn is_shown() -> bool {
    SHOWN.load(Ordering::SeqCst)
}

/// 主线程调用
fn hide(app: &AppHandle) {
    if !SHOWN.swap(false, Ordering::SeqCst) {
        return;
    }
    log::info!("健康管家浮层收起");
    // 页面停止绘制（M35 规则 16）：藏着时 rAF 可能照跑
    emit_to(app, LABEL, HEALTH_SHOWN, false);
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    if let Err(e) = w.hide() {
        log::warn!("收起健康管家浮层失败：{e}");
    }
    // Windows：经 show_no_activate 上屏时 tao 的标记仍是隐藏，上面的 hide() 不会真的隐藏
    #[cfg(windows)]
    match w.hwnd() {
        Ok(h) => xpaste_platform::hide_window(h.0 as isize),
        Err(e) => log::warn!("健康管家浮层取不到窗口句柄：{e}"),
    }
}

/// 显示期间每 50 ms 采样一次光标，按页面报的能点的矩形切换点击穿透；收起时停下（同 mixer_window，去掉拖动与键盘）。
fn spawn_pointer(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("health-pointer".into())
        .spawn(move || {
            let mut prev: Option<bool> = None;
            let mut seen = GEN.load(Ordering::SeqCst);
            loop {
                std::thread::sleep(TICK);
                if !SHOWN.load(Ordering::SeqCst) {
                    RUNNING.store(false, Ordering::SeqCst);
                    // 停下的瞬间又显示了：接着跑
                    if SHOWN.load(Ordering::SeqCst) && !RUNNING.swap(true, Ordering::SeqCst) {
                        continue;
                    }
                    return;
                }
                let g = GEN.load(Ordering::SeqCst);
                if g != seen {
                    seen = g;
                    prev = None;
                }
                let Some((x, y)) = xpaste_platform::pointer_position() else {
                    continue;
                };
                let ((ox, oy), k) = *lock(&FRAME);
                let hit = hit_test(((x - ox) / k, (y - oy) / k), &lock(&HITS));
                let want = pass_through(hit, xpaste_platform::mouse_button_down(), false, prev);
                if prev != Some(want) {
                    prev = Some(want);
                    on_main(&app, move |app| {
                        if let Some(w) = app.get_webview_window(LABEL)
                            && let Err(e) = crate::trcard::click_through(&w, want)
                        {
                            log::warn!("健康管家浮层设置点击穿透失败：{e}");
                        }
                    });
                }
            }
        });
    if let Err(e) = spawned {
        RUNNING.store(false, Ordering::SeqCst);
        log::warn!("健康管家指针线程启动失败：{e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_screen_same_screen_stays() {
        let now = Instant::now();
        assert_eq!(
            pick_screen(Some(1), 2, 1, None, false, None, now),
            (1, None)
        );
        // 光标回到正画的那块：计时清掉
        let t = now - Duration::from_millis(500);
        assert_eq!(
            pick_screen(Some(1), 2, 1, None, false, Some((0, t)), now),
            (1, None)
        );
    }
    #[test]
    fn pick_screen_other_screen_starts_timer() {
        let now = Instant::now();
        // 光标刚到别的屏：不动，开始计时
        assert_eq!(
            pick_screen(Some(1), 2, 0, None, false, None, now),
            (1, Some((0, now)))
        );
        // 还不满 FOLLOW_AFTER：不动，计时接着走
        let t = now - Duration::from_millis(700);
        assert_eq!(
            pick_screen(Some(1), 2, 0, None, false, Some((0, t)), now),
            (1, Some((0, t)))
        );
    }
    #[test]
    fn pick_screen_follows_after_debounce() {
        let now = Instant::now();
        // 800 ms 而不是 1 s：`apply` 约每秒一次，两次之间差几毫秒不到 1 s 也要在第二次就挪（实际 1–2 s，不拖到第三次）
        assert_eq!(FOLLOW_AFTER, Duration::from_millis(800));
        let t = now - Duration::from_millis(990);
        assert_eq!(
            pick_screen(Some(1), 2, 0, None, false, Some((0, t)), now),
            (0, None)
        );
        let t = now - FOLLOW_AFTER;
        assert_eq!(
            pick_screen(Some(1), 2, 0, None, false, Some((0, t)), now),
            (0, None)
        );
    }
    #[test]
    fn pick_screen_cursor_back_resets_timer() {
        let now = Instant::now();
        let t0 = now - Duration::from_millis(1500);
        // 光标在 0 待了半秒回到 1：清掉
        let (i, away) = pick_screen(
            Some(1),
            3,
            1,
            None,
            false,
            Some((0, t0)),
            now - Duration::from_millis(1000),
        );
        assert_eq!((i, away), (1, None));
        // 再到 0：从头算，不接着上回的
        assert_eq!(
            pick_screen(Some(1), 3, 0, None, false, away, now),
            (1, Some((0, now)))
        );
        // 从 0 挪到 2：换了一块，也从头算
        assert_eq!(
            pick_screen(Some(1), 3, 2, None, false, Some((0, t0)), now),
            (1, Some((2, now)))
        );
    }
    #[test]
    fn pick_screen_current_gone_or_first_show() {
        let now = Instant::now();
        // 正画的那块拔掉了：当场换到光标那块
        assert_eq!(
            pick_screen(Some(2), 2, 1, None, false, None, now),
            (1, None)
        );
        // 刚要显示：光标那块
        assert_eq!(
            pick_screen(None, 3, 2, None, false, Some((0, now)), now),
            (2, None)
        );
    }
    #[test]
    fn pick_screen_preview_never_moves() {
        let now = Instant::now();
        let long_ago = now - Duration::from_secs(10);
        // 预览摆在设置那块，光标在别的屏待多久都不跟
        assert_eq!(
            pick_screen(Some(1), 2, 0, Some(1), false, Some((0, long_ago)), now),
            (1, None)
        );
        assert_eq!(
            pick_screen(None, 2, 0, Some(1), false, None, now),
            (1, None)
        );
    }
    #[test]
    fn sampler_keeps_state_while_pressed() {
        // 光标在潮水上按下（不在能点的地方 → 穿透），按着移到牌子上：仍穿透；松开后在牌子上：接收
        assert!(crate::line::pass_through(false, true, false, None));
        assert!(crate::line::pass_through(true, true, false, Some(true)));
        assert!(!crate::line::pass_through(true, false, false, Some(true)));
    }
    #[test]
    fn set_hits_drops_bad_rects() {
        set_hits(vec![
            [f64::NAN, 0.0, 10.0, 10.0],
            [0.0, 0.0, 0.0, 10.0],
            [0.0, 0.0, 10.0, -1.0],
            [1.0, 2.0, 3.0, 4.0],
        ]);
        let h = HITS.lock().unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!((h[0].x, h[0].y, h[0].w, h[0].h), (1.0, 2.0, 3.0, 4.0));
    }
    #[test]
    fn suppression_flip_with_empty_view_never_shows() {
        // 全屏中视图变空：全屏标志随之清掉，重新定显隐要按这一轮的空视图，不能按上一轮的（会在全屏应用上闪一下）。
        // 全屏时窗口已藏（shown = false）
        let d = redo((true, false), (false, false), false);
        assert_eq!(d, Some(false));
        assert_eq!(hide_how(false, d.unwrap(), false), Hide::Now);
        // 截图结束的同一轮视图变空
        let d = redo((false, true), (false, false), false);
        assert_eq!(hide_how(false, d.unwrap(), false), Hide::Now);
        // 退出全屏、还有东西画：显示
        let d = redo((true, false), (false, false), true);
        assert_eq!(hide_how(false, d.unwrap(), false), Hide::No);
        // 标志没变：不重新定
        assert_eq!(redo((false, false), (false, false), true), None);
    }
    #[test]
    fn empty_view_hides_after_grace() {
        // 正显示着、视图变空：留着播完收起动画
        assert_eq!(hide_how(true, false, false), Hide::Later);
        // 该藏（全屏、截图）的一律当场藏
        assert_eq!(hide_how(true, false, true), Hide::Now);
        assert_eq!(hide_how(true, true, true), Hide::Now);
        // 本来就没显示：不用等
        assert_eq!(hide_how(false, false, false), Hide::Now);
        assert_eq!(hide_how(true, true, false), Hide::No);
    }
    #[test]
    fn stale_grace_is_noop() {
        assert!(grace_due(3, 3));
        // 排下延时收起之后又定过显隐（来了新视图）：这次作废
        assert!(!grace_due(3, 4));
    }
    #[test]
    fn preview_shows_over_fullscreen_but_not_capture() {
        // 预览中：没有真实视图也显示，前台全屏也显示
        assert_eq!(with_preview(false, true, false, true), (true, false));
        // 截图 / 录屏照样藏
        assert_eq!(with_preview(false, false, true, true), (true, true));
        // 总开关关着、截过图：CAPTURE 留着旧的 true 会把预览藏掉；预览开始时重算成 false 后照常显示
        assert!(with_preview(false, false, true, true).1);
        assert_eq!(with_preview(false, false, false, true), (true, false));
        // 不在预览：原样
        assert_eq!(with_preview(false, true, false, false), (false, true));
        assert_eq!(with_preview(true, false, false, false), (true, false));
    }
    #[test]
    fn preview_style_must_match_kind() {
        assert!(style_ok(PreviewKind::Rest, "breath"));
        assert!(style_ok(PreviewKind::Water, "drop"));
        assert!(!style_ok(PreviewKind::Rest, "sprout"));
        assert!(!style_ok(PreviewKind::Water, "x"));
    }
    #[test]
    fn key_back_targets() {
        // 浮层没拿键盘：不动
        assert_eq!(key_back(false, true, true), KeyBack::Keep);
        assert_eq!(key_back(false, false, false), KeyBack::Keep);
        // 预览时点了浮层、设置还开着：还给设置，设置不关
        assert_eq!(key_back(true, true, true), KeyBack::Panel);
        // 真实提醒（或预览时设置已关）：交回原来的应用
        assert_eq!(key_back(true, false, true), KeyBack::Away);
        assert_eq!(key_back(true, true, false), KeyBack::Away);
    }
    #[test]
    fn capture_flag_cleared_early_still_hides() {
        // 截图快捷键：hide_now 设上标志，截图会话还没开始时计时线程的 check 把它清回 false 并投递重新显示；
        // 投递到主线程时会话已开始：现查到在截图，照样藏
        assert!(captured(false, || true));
        assert!(!captured(false, || false));
        // 标志设着就不用现查
        assert!(captured(true, || unreachable!()));
    }
    #[test]
    fn pick_screen_pressed_never_moves() {
        let now = Instant::now();
        let long_ago = now - Duration::from_secs(10);
        // 按着键（拖芽、选文字）时光标在别的屏待多久都不跟，计时清掉：松手后再待满才挪
        assert_eq!(
            pick_screen(Some(1), 2, 0, None, true, Some((0, long_ago)), now),
            (1, None)
        );
        // 按着键也不挡刚要显示、正画的那块拔掉
        assert_eq!(pick_screen(None, 2, 0, None, true, None, now), (0, None));
        assert_eq!(pick_screen(Some(5), 2, 0, None, true, None, now), (0, None));
    }
}
