//! 健康管家浮层窗口（M30）：铺满选中那块屏的可用区域，透明、置顶、不激活、不进截屏；
//! 平时整块点击穿透，只有页面报上来的牌子、水洼、芽、水珠能点。
//!
//! ponytail: 点击穿透复用 `line::hit_test` / `line::pass_through` 与 `trcard::click_through`，指针线程照
//! `mixer_window.rs` 抄了一份简化的（没有拖动换位置、没有键盘、不收拖放）。晾衣绳、传送带、搅拌机和这里已是第四个浮层，
//! 再改这几份指针循环里的任一处（或加第五个）时把它们合并成一个。
//!
//! 线程约定：`sync` 在 health 的 FLUSH 锁里调，`check` 在计时线程上调，都不能阻塞：窗口操作一律经
//! `panel::on_main` 投递，不取 health 的 STATE 锁。显隐与摆放只在主线程上做（`apply`），`SHOWN`、`AT` 由它维护。

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use xpaste_core::health::View;

use crate::line::{hit_test, pass_through};
use crate::panel::{Rect, on_main};

pub const LABEL: &str = "health";
pub const PAGE: &str = "health.html";

const TICK: Duration = Duration::from_millis(50);
/// 视图变空后窗口再留这么久，让页面播完收起动画（潮水退下、呼吸光淡掉、浇水与“+1”、芽停 6 s 再缩回、水洼蒸发）
const HIDE_GRACE: Duration = Duration::from_secs(8);

/// 上一次 `sync` 收到的视图里窗口关心的那几样
#[derive(Clone, Copy, Default, PartialEq)]
struct Seen {
    /// 有东西要画
    drawn: bool,
    /// 休息到点（over ≥ 0）
    rest_due: bool,
    /// 喝水牌子出来了
    pill: bool,
}

impl Seen {
    fn of(v: &View) -> Self {
        Seen {
            drawn: v.rest.is_some() || v.water.is_some(),
            rest_due: v.rest.is_some_and(|r| r.over >= 0),
            pill: v.water.is_some_and(|w| w.pill),
        }
    }
}

/// 这次刚到点：休息 over 从 <0 变 ≥0，或喝水牌子从无到有
fn due_edge(old: Seen, new: Seen) -> bool {
    (new.rest_due && !old.rest_due) || (new.pill && !old.pill)
}

static LAST: Mutex<Seen> = Mutex::new(Seen {
    drawn: false,
    rest_due: false,
    pill: false,
});
/// 前台全屏、截图 / 录屏中：有东西要画也先藏（M30）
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
/// 窗口左上角和换成逻辑像素要除的系数，在 `pointer_position` 的坐标空间里（同 mixer_window）
static FRAME: Mutex<((f64, f64), f64)> = Mutex::new(((0.0, 0.0), 1.0));
/// 页面报的能点的矩形（窗口内逻辑像素）
static HITS: Mutex<Vec<Rect>> = Mutex::new(Vec::new());

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 选哪块屏：当前那块不在了 → 光标那块；这次刚到点且光标在别的屏 → 光标那块；否则不动（M30，设计 4 “只在一块屏上”）
pub fn pick_screen(current: Option<usize>, screens: usize, cursor: usize, due_edge: bool) -> usize {
    match current {
        Some(c) if c < screens && !(due_edge && c != cursor) => c,
        _ => cursor,
    }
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
        (new.drawn, due)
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
/// 前台全屏只在有东西要画时查：刚要出现时当场查，之后每 2 轮（约 2 s）查一次（M30）。
pub fn check(app: &AppHandle, next: Option<&View>) {
    static ROUND: AtomicU32 = AtomicU32::new(0);
    let was = lock(&LAST).drawn;
    let will = next.map_or(was, |v| Seen::of(v).drawn);
    let fs = if !will {
        false
    } else if !was || ROUND.fetch_add(1, Ordering::Relaxed).is_multiple_of(2) {
        crate::line::fullscreen_front(app)
    } else {
        FULLSCREEN.load(Ordering::SeqCst)
    };
    let cap = crate::shot::active(app) || crate::rec::is_busy(app);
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
        if let Err(e) = crate::shot::to_overlay_panel(&w, 1) {
            log::warn!("健康管家浮层转换 NSPanel 失败：{e}");
        }
        match w.ns_window() {
            Ok(p) => xpaste_platform::exclude_from_capture(p),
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
    let suppressed = FULLSCREEN.load(Ordering::SeqCst) || CAPTURE.load(Ordering::SeqCst);
    match hide_how(SHOWN.load(Ordering::SeqCst), drawn, suppressed) {
        Hide::No => {}
        Hide::Now => {
            if !drawn {
                *lock(&AT) = None;
            }
            return hide(app);
        }
        Hide::Later => return hide_later(app, g),
    }
    let Some(w) = app.get_webview_window(LABEL).or_else(|| build(app)) else {
        return;
    };
    if let Err(e) = show(app, &w, due) {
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
                    *lock(&AT) = None;
                    hide(app);
                }
            });
        });
    if let Err(e) = spawned {
        log::warn!("健康管家延时收起线程启动失败：{e}");
        *lock(&AT) = None;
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

fn show(app: &AppHandle, w: &WebviewWindow, due: bool) -> tauri::Result<()> {
    let mons = app.available_monitors()?;
    if mons.is_empty() {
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
        let m = &mons[pick_screen(current, mons.len(), cursor, due)];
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
        // Windows 只上屏、不提到置顶窗口的最上面（`trcard::front` 会 raise）：要在面板、遮罩、贴图、晾衣绳下面（M30 层级）；
        // macOS 的 orderFrontRegardless 只在同层里往前，层级 1 本来就在晾衣绳（2）和贴图（3）下面
        #[cfg(windows)]
        xpaste_platform::show_no_activate(w.hwnd()?.0 as isize);
        #[cfg(not(windows))]
        crate::trcard::front(app, w, false)?;
        SHOWN.store(true, Ordering::SeqCst);
        GEN.fetch_add(1, Ordering::SeqCst);
        if !RUNNING.swap(true, Ordering::SeqCst) {
            spawn_pointer(app);
        }
        log::info!("健康管家浮层显示");
    }
    Ok(())
}

/// 主线程调用
fn hide(app: &AppHandle) {
    if !SHOWN.swap(false, Ordering::SeqCst) {
        return;
    }
    log::info!("健康管家浮层收起");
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
    fn due_edge_only_on_rise() {
        let due = Seen {
            drawn: true,
            rest_due: true,
            pill: false,
        };
        assert!(due_edge(Seen::default(), due));
        assert!(!due_edge(due, due));
        let pill = Seen { pill: true, ..due };
        assert!(due_edge(due, pill));
    }
}
