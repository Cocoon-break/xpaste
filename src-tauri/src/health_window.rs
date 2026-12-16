//! 健康管家浮层窗口（M35 规则 10、12）：铺满选中那块屏的可用区域，透明、置顶、不激活、不进截屏；
//! 平时整块点击穿透，只有页面报上来的牌子、水洼、芽、水珠能点。
//!
//! ponytail: 点击穿透复用 `line::hit_test` / `line::pass_through` 与 `trcard::click_through`，指针线程照
//! `mixer_window.rs` 抄了一份简化的（没有拖动换位置、没有键盘、不收拖放）。晾衣绳、传送带、搅拌机和这里已是第四个浮层，
//! 再改这几份指针循环里的任一处（或加第五个）时把它们合并成一个。
//!
//! 线程约定：`sync` 在 health 的 FLUSH 锁里调，`check` 在计时线程上调，都不能阻塞：窗口操作一律经
//! `panel::on_main` 投递，不取 health 的 STATE 锁。显隐与摆放只在主线程上做（`apply`），`SHOWN`、`AT` 由它维护。
//! 设置里的样式预览（`preview` / `preview_end`，设计 4.7）照同样的规矩：只投递，不取 STATE / FLUSH。
//! macOS 上浮层建好就改成永远成不了 key window（`never_key`，只在主线程上、`build` 里做）：点它键盘不动。
//! `hand_back` 留着兜底（正常情况下浮层没拿键盘，交还什么都不做），也只投递。

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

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

/// 上一次 `sync` 收到的视图里窗口关心的那几样。提醒只在到点时出来（M35 规则 4），有就是到点了
#[derive(Clone, Copy, Default, PartialEq)]
struct Seen {
    rest: bool,
    water: bool,
}

impl Seen {
    fn of(v: &View) -> Self {
        Seen {
            rest: v.rest.is_some(),
            water: v.water.is_some(),
        }
    }

    /// 有东西要画
    fn drawn(self) -> bool {
        self.rest || self.water
    }
}

/// 这次刚到点：休息或喝水从无到有
fn due_edge(old: Seen, new: Seen) -> bool {
    (new.rest && !old.rest) || (new.water && !old.water)
}

static LAST: Mutex<Seen> = Mutex::new(Seen {
    rest: false,
    water: false,
});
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
/// 正画在哪块屏：显示器左上角（物理像素，认屏用）和它的可用区域（逻辑像素）；收起（没东西画）后为 None，下次跟光标
static AT: Mutex<Option<((i32, i32), Rect)>> = Mutex::new(None);
/// 这一次出现（从显示到真正收起、忘掉画在哪块屏）里，到点跟光标换屏做过没有（M35 规则 10）
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Follow {
    /// 还没到过点
    #[default]
    Wait,
    /// 第一次到点时窗口藏着（前台全屏、截图录屏、预览中）：重新显示时再跟
    Pending,
    /// 跟过了：之后再到点（另一种提醒到点、牌子“10 分钟后”后回来）不再换屏
    Done,
}
static FOLLOW: Mutex<Follow> = Mutex::new(Follow::Wait);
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

/// 这次要不要跟光标换屏（`showing`：这次是按真实视图显示，不藏、不在预览）。一次出现里只在第一次到点时跟，
/// 到点时藏着就留到重新显示时（M35 规则 10：之后不再跟着光标换屏，后出现的跟着先出现的）
fn follow(state: Follow, due: bool, showing: bool) -> (Follow, bool) {
    match (state, due || state == Follow::Pending, showing) {
        (Follow::Done, _, _) => (Follow::Done, false),
        (_, true, true) => (Follow::Done, true),
        (_, true, false) => (Follow::Pending, false),
        (s, false, _) => (s, false),
    }
}

/// 收起了（没东西画）：忘掉画在哪块屏，下次出现跟光标，到点跟光标也重新算
fn forget_screen() {
    *lock(&AT) = None;
    *lock(&FOLLOW) = Follow::Wait;
}

/// 选哪块屏：当前那块不在了 → 光标那块；这次出现第一次到点（`follow`）且光标在别的屏 → 光标那块；否则不动（M35 规则 10，设计 4 “只在一块屏上”）
pub fn pick_screen(current: Option<usize>, screens: usize, cursor: usize, due_edge: bool) -> usize {
    match current {
        Some(c) if c < screens && !(due_edge && c != cursor) => c,
        _ => cursor,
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
        apply(app, true, false);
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
        let drawn = lock(&LAST).drawn();
        apply(app, drawn, false);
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
    let (drawn, due) = {
        let mut last = lock(&LAST);
        let new = Seen::of(view);
        let due = due_edge(*last, new);
        *last = new;
        (new.drawn(), due)
    };
    on_main(app, move |app| apply(app, drawn, due));
}

/// 该藏的条件（前台全屏, 截图录屏）从 `old` 变成 `new`：要按哪个“有没有东西画”重新定显隐，没变为 None。
/// 按这一轮要发的视图 `will` 算：`check` 在 flush 之前调，`LAST` 此刻还是上一轮的，按它会在全屏应用上闪一下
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
    let was = lock(&LAST).drawn();
    let will = next.map_or(was, |v| Seen::of(v).drawn());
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
        on_main(app, move |app| apply(app, drawn, false));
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
fn apply(app: &AppHandle, drawn: bool, due: bool) {
    let g = GRACE.fetch_add(1, Ordering::SeqCst) + 1;
    let preview = lock(&PREVIEW).is_some();
    let (drawn, suppressed) = with_preview(
        drawn,
        FULLSCREEN.load(Ordering::SeqCst),
        captured(CAPTURE.load(Ordering::SeqCst), || capturing(app)),
        preview,
    );
    let how = hide_how(SHOWN.load(Ordering::SeqCst), drawn, suppressed);
    let due = {
        let mut f = lock(&FOLLOW);
        let (next, go) = follow(*f, due, how == Hide::No && !preview);
        *f = next;
        go
    };
    match how {
        Hide::No => {}
        Hide::Now => {
            if !drawn {
                forget_screen();
            }
            return hide(app);
        }
        Hide::Later => return hide_later(app, g),
    }
    let Some(w) = app.get_webview_window(LABEL).or_else(|| build(app)) else {
        return;
    };
    if let Err(e) = show(app, &w, due, preview) {
        log::warn!("显示健康管家浮层失败：{e}");
    }
}

/// 过 `HIDE_GRACE` 再藏（期间点击穿透、指针线程照旧，页面还报着的地方能点）。不在主线程上等：起个线程睡，到点投递。
/// 期间又定过显隐（新视图、该藏）就作废；藏的时候忘掉画在哪块屏，下次跟光标
fn hide_later(app: &AppHandle, g: u64) {
    let a = app.clone();
    let spawned = std::thread::Builder::new()
        .name("health-grace".into())
        .spawn(move || {
            std::thread::sleep(HIDE_GRACE);
            on_main(&a, move |app| {
                if grace_due(g, GRACE.load(Ordering::SeqCst)) {
                    forget_screen();
                    hide(app);
                }
            });
        });
    if let Err(e) = spawned {
        log::warn!("健康管家延时收起线程启动失败：{e}");
        forget_screen();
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

/// `preview`：摆到设置（面板）所在的屏，取不到就光标那块（设计 4.7）
fn show(app: &AppHandle, w: &WebviewWindow, due: bool, preview: bool) -> tauri::Result<()> {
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
        let current = at.and_then(|(p, _)| mons.iter().position(|m| pos(m) == p));
        let i = if preview {
            crate::panel::window(app)
                .and_then(|p| p.current_monitor().ok().flatten())
                .and_then(|pm| mons.iter().position(|m| pos(m) == pos(&pm)))
                .unwrap_or(cursor)
        } else {
            pick_screen(current, mons.len(), cursor, due)
        };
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
    fn pick_screen_keeps_current() {
        assert_eq!(pick_screen(Some(1), 2, 0, false), 1);
    }
    #[test]
    fn pick_screen_follows_cursor_on_due() {
        assert_eq!(pick_screen(Some(1), 2, 0, true), 0);
    }
    #[test]
    fn pick_screen_current_gone() {
        assert_eq!(pick_screen(Some(2), 2, 1, false), 1);
    }
    #[test]
    fn pick_screen_first_time() {
        assert_eq!(pick_screen(None, 3, 2, false), 2);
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
    fn follows_cursor_only_on_first_due() {
        use Follow::*;
        // 这次出现里第一次到点：跟光标
        assert_eq!(follow(Wait, true, true), (Done, true));
        // 没到点：不动
        assert_eq!(follow(Wait, false, true), (Wait, false));
        // 已跟过一次：休息到点后喝水牌子再出来、“10 分钟后”后牌子回来、休息推迟后再到点，都不换屏
        assert_eq!(follow(Done, true, true), (Done, false));
        assert_eq!(follow(Done, false, true), (Done, false));
    }
    #[test]
    fn first_due_while_hidden_waits_for_show() {
        use Follow::*;
        // 第一次到点时正因全屏、截图藏着（或在预览）：记下，重新显示时再跟光标
        assert_eq!(follow(Wait, true, false), (Pending, false));
        assert_eq!(follow(Pending, false, false), (Pending, false));
        assert_eq!(follow(Pending, false, true), (Done, true));
        assert_eq!(follow(Pending, true, true), (Done, true));
    }
    #[test]
    fn due_edge_only_on_rise() {
        let rest = Seen {
            rest: true,
            water: false,
        };
        assert!(due_edge(Seen::default(), rest));
        assert!(!due_edge(rest, rest));
        let both = Seen {
            water: true,
            ..rest
        };
        assert!(due_edge(rest, both));
        assert!(!due_edge(both, rest));
    }
}
