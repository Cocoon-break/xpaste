//! 健康管家（M35 规则 2–4）的计时线程：每 1 s 醒一次，读系统空闲时间推进 `xpaste_core::health::Health`，
//! 视图变了就发 `health-view` 给浮层窗口；杯数、暂停、芽的位置落盘到 `<数据目录>/health.json`。
//! 总开关关着时线程停着（不空转），`reconfigure` 叫醒。日志只记状态变化和分钟数。

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{Datelike, Local, TimeZone};
use serde::Deserialize;
use tauri::{AppHandle, Manager};
use xpaste_core::health::{Cfg, Health, PauseKind, REPEAT_SECS, Saved, View, pause_end};

use crate::events::{HEALTH_VIEW, HealthPayload, emit_to};
use crate::state::AppState;

const FILE: &str = "health.json";

/// 浮层上的按钮
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    RestDone,
    RestSnooze,
    Drink,
    WaterSnooze,
}

struct State {
    h: Health,
    /// 上一次配置（总开关从关到开要重新计时）
    was: Option<Cfg>,
    /// 上一次发出的载荷，没变不发
    last: Option<HealthPayload>,
    /// 已落盘的内容
    disk: Saved,
    /// 每次 `plan` 加一，给锁外的 `flush` 判断先后
    seq: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// 已经落到窗口和文件的最大序号；`flush` 只做比它新的，免得慢的线程把旧状态盖在新状态上
#[derive(Default)]
struct Flushed {
    emit: u64,
    save: u64,
}
static FLUSH: Mutex<Flushed> = Mutex::new(Flushed { emit: 0, save: 0 });
/// 上一轮 `step` 看到的暂停状态：到点自动恢复时据此刷新托盘
static WAS_PAUSED: AtomicBool = AtomicBool::new(false);
static KICK: Mutex<bool> = Mutex::new(false);
static WAKE: Condvar = Condvar::new();

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 读不到、坏了都当作没存过
pub fn load_saved(path: &Path) -> Saved {
    match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
            log::warn!("健康管家存档损坏，按没存过处理：{e}");
            Saved::default()
        }),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("读取健康管家存档失败：{e}");
            }
            Saved::default()
        }
    }
}

/// 先写临时文件再改名，写到一半断电不会留下截断的文件
pub fn store_saved(path: &Path, s: &Saved) -> std::io::Result<()> {
    let json = serde_json::to_vec(s).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| drop(std::fs::remove_file(&tmp)))
}

/// 配置变了：总开关从关到开重新计时；开到关不动（关着时线程不 tick，浮层由视图置空收起）。
/// 某一项改了间隔（或刚打开）：等着的“10 分钟后”作废，按新间隔判断；正在屏上的那次不动（M35 规则 4）
fn on_reconfigure(h: &mut Health, was: Option<Cfg>, now: Option<Cfg>) {
    match (was, now) {
        (None, Some(_)) => h.restart(),
        (Some(w), Some(n)) => {
            if w.rest != n.rest {
                h.clear_rest_snooze();
            }
            if w.water != n.water {
                h.clear_water_snooze();
            }
        }
        _ => {}
    }
}

fn path(app: &AppHandle) -> std::path::PathBuf {
    app.state::<AppState>().data_dir.join(FILE)
}

fn cfg_of(app: &AppHandle) -> Option<Cfg> {
    Cfg::from_settings(&app.state::<AppState>().settings())
}

fn now_ts() -> (i64, i32) {
    let n = Local::now();
    (n.timestamp(), n.date_naive().num_days_from_ce())
}

fn mins(s: u64) -> u64 {
    s / 60
}

/// 这一轮的视图；总开关关着时什么都不画，但杯数照带：设置里预览芽按它长叶子，
/// 重新打开时页面看到的杯数不会从 0 涨上来，被当成刚喝了一口（M35 规则 7、15）
fn view_of(h: &Health, cfg: Option<Cfg>, now: i64) -> View {
    cfg.map_or_else(
        || View {
            cups: h.saved.cups,
            ..View::default()
        },
        |c| h.view(&c, now),
    )
}

/// 锁里算出来、锁外要做的事
#[derive(Default)]
struct Out {
    emit: Option<(u64, HealthPayload)>,
    save: Option<(u64, Saved)>,
}

/// 序号比已经做完的更新才做
fn fresh(seq: u64, flushed: u64) -> bool {
    seq > flushed
}

/// 算当前视图，记状态变化，更新 `last`/`disk`，返回要发的载荷和要写的存档。
/// 只在 STATE 锁里算：STATE 不能跨窗口操作（主线程）或文件 IO 持有，否则主线程调进来会死锁。
fn plan(app: &AppHandle, st: &mut State, cfg: Option<Cfg>) -> Out {
    let now = Local::now().timestamp();
    let (rest_style, water_style) = {
        let state = app.state::<AppState>();
        let s = state.settings();
        (s.health_rest_style, s.health_water_style)
    };
    let view = view_of(&st.h, cfg, now);
    let payload = HealthPayload {
        view,
        rest_style,
        water_style,
        sprout_x: st.h.saved.sprout_x,
    };
    st.seq += 1;
    let seq = st.seq;
    let mut out = Out::default();
    if st.last.as_ref() != Some(&payload) {
        let old = st.last.as_ref().map(|p| &p.view);
        // 提醒只在到点时出来（M35 规则 4）：出现就是到点
        match (old.and_then(|v| v.rest).is_some(), payload.view.rest) {
            (false, Some(r)) => log::info!("休息提醒到点：已连续坐 {} 分钟", mins(r.sat)),
            (true, None) => log::info!("休息提醒收起"),
            _ => {}
        }
        match (old.and_then(|v| v.water).is_some(), payload.view.water) {
            (false, Some(w)) => log::info!("喝水提醒到点：距上次 {} 分钟", mins(w.since)),
            (true, None) => log::info!("喝水提醒收起"),
            _ => {}
        }
        st.last = Some(payload.clone());
        out.emit = Some((seq, payload));
    }
    if st.h.saved != st.disk {
        out.save = Some((seq, st.h.saved.clone()));
    }
    out
}

/// 锁外：通知窗口、发事件、写存档。FLUSH 串行化这三件事并挡掉过期的（序号比已做完的旧）；
/// `sync` 不能阻塞主线程、不能取 STATE（见 health_window::sync）。`disk` 在写成功后、仍持 FLUSH 时更新。
/// 写失败 `disk` 不变，下次再试。锁序只有 FLUSH -> STATE。
fn flush(app: &AppHandle, out: Out) {
    let mut f = lock(&FLUSH);
    if let Some((seq, p)) = out.emit
        && fresh(seq, f.emit)
    {
        f.emit = seq;
        crate::health_window::sync(app, &p.view);
        emit_to(app, crate::health_window::LABEL, HEALTH_VIEW, p);
    }
    if let Some((seq, saved)) = out.save
        && fresh(seq, f.save)
    {
        match store_saved(&path(app), &saved) {
            Ok(()) => {
                f.save = seq;
                if let Some(st) = lock(&STATE).as_mut() {
                    st.disk = saved;
                }
            }
            Err(e) => log::warn!("写健康管家存档失败：{e}"),
        }
    }
}

/// 读存档、起线程
pub fn start(app: &AppHandle) {
    let saved = load_saved(&path(app));
    *lock(&STATE) = Some(State {
        h: Health::new(saved.clone()),
        was: None,
        last: None,
        disk: saved,
        seq: 0,
    });
    let app = app.clone();
    if let Err(e) = std::thread::Builder::new()
        .name("health".into())
        .spawn(move || run(&app))
    {
        log::warn!("健康管家线程启动失败：{e}");
    }
}

fn run(app: &AppHandle) {
    loop {
        let cfg = step(app);
        let k = lock(&KICK);
        // 总开关关着：一直停着，等 reconfigure 叫醒；开着：1 s 一醒
        let mut k = if cfg.is_some() {
            WAKE.wait_timeout_while(k, Duration::from_secs(1), |k| !*k)
                .unwrap_or_else(PoisonError::into_inner)
                .0
        } else {
            WAKE.wait_while(k, |k| !*k)
                .unwrap_or_else(PoisonError::into_inner)
        };
        *k = false;
    }
}

/// 提醒这一秒算不算被看到：浮层在屏上、主显示器没睡（合盖、显示器关了都不算）、不在预览（预览时屏上演的是样式，
/// 不是真提醒）（M35 规则 4）
fn seen_now(shown: bool, asleep: bool, preview: bool) -> bool {
    shown && !asleep && !preview
}

fn step(app: &AppHandle) -> Option<Cfg> {
    let cfg = cfg_of(app);
    // 系统调用放在锁外；浮层在不在屏上也在锁外读（原子量，不碰窗口）：不在屏上没人理的时长不走（M35 规则 4）
    let idle = cfg.map_or(0, |_| xpaste_platform::idle_seconds());
    // PREVIEW 是叶子锁，这里什么锁都没拿
    let seen = seen_now(
        crate::health_window::is_shown(),
        xpaste_platform::displays_asleep(),
        crate::health_window::previewing(),
    );
    let out = {
        let mut g = lock(&STATE);
        let st = g.as_mut()?;
        on_reconfigure(&mut st.h, st.was, cfg);
        st.was = cfg;
        if let Some(c) = &cfg {
            let (now, today) = now_ts();
            st.h.tick(now, idle, today, c, seen);
        }
        plan(app, st, cfg)
    };
    // 截图 / 录屏、前台全屏时浮层藏起来（计时照走）；要等主线程，放在两把锁外
    crate::health_window::check(app, out.emit.as_ref().map(|(_, p)| &p.view));
    flush(app, out);
    // 暂停到点自动恢复（或从别处变了）：托盘跟着换
    if WAS_PAUSED.swap(is_paused(), Ordering::Relaxed) != is_paused() {
        refresh_tray(app);
    }
    cfg
}

fn wake() {
    *lock(&KICK) = true;
    WAKE.notify_one();
}

/// 设置保存后调：叫醒线程，开着时顺手预建浮层（只投递，已建好的不再建）。下一轮 `step` 读到新配置：
/// 总开关关了就推一个空视图（浮层随即收起，毫秒级），从关到开则重新计时
pub fn reconfigure(app: &AppHandle) {
    if cfg_of(app).is_some() {
        crate::health_window::prewarm(app);
    }
    wake();
}

/// 页面就绪：重发一次当前载荷
pub fn ready(app: &AppHandle) {
    let cfg = cfg_of(app);
    let out = lock(&STATE).as_mut().map(|st| {
        st.last = None;
        plan(app, st, cfg)
    });
    flush(app, out.unwrap_or_default());
}

/// 在状态上做点什么，随后立即推一次视图并落盘
fn with(app: &AppHandle, f: impl FnOnce(&mut Health, i64)) {
    let cfg = cfg_of(app);
    let out = lock(&STATE).as_mut().map(|st| {
        f(&mut st.h, Local::now().timestamp());
        plan(app, st, cfg)
    });
    flush(app, out.unwrap_or_default());
}

/// 托盘“暂停 / 继续健康提醒”随暂停状态换；菜单只能在主线程改，调用方不能握着 STATE / FLUSH
fn refresh_tray(app: &AppHandle) {
    crate::panel::on_main(app, crate::tray::refresh_menu);
}

pub fn act(app: &AppHandle, a: Action) {
    // 总开关关着时浮层上没有按钮可点；真来了也按正式的 10 分钟算
    let c = cfg_of(app);
    let repeat = |f: fn(&Cfg) -> u64| c.as_ref().map_or(REPEAT_SECS, f);
    with(app, |h, _| match a {
        Action::RestDone => h.rest_done(),
        Action::RestSnooze => h.rest_snooze(repeat(Cfg::rest_repeat)),
        Action::Drink => h.drink(),
        Action::WaterSnooze => h.water_snooze(repeat(Cfg::water_repeat)),
    });
}

pub fn pause(app: &AppHandle, kind: PauseKind) {
    with(app, |h, now| {
        let until = Local
            .from_local_datetime(&pause_end(Local::now().naive_local(), kind))
            .earliest()
            .map_or(now + 3600, |t| t.timestamp());
        h.pause(until);
        log::info!("健康管家暂停 {} 分钟", mins((until - now).max(0) as u64));
    });
    refresh_tray(app);
}

pub fn resume(app: &AppHandle) {
    with(app, |h, _| {
        h.resume();
        log::info!("健康管家恢复");
    });
    refresh_tray(app);
}

pub fn is_paused() -> bool {
    let now = Local::now().timestamp();
    lock(&STATE).as_ref().is_some_and(|st| st.h.paused(now))
}

/// 拖完松手：记下芽的位置并落盘，不重发载荷（浮层自己已经在那儿了）
pub fn set_sprout_x(app: &AppHandle, x: f64) {
    let save = lock(&STATE).as_mut().and_then(|st| {
        st.h.set_sprout_x(x);
        // 载荷里的 sprout_x 同步，免得下次比较时被当成变化重发
        if let Some(p) = st.last.as_mut() {
            p.sprout_x = st.h.saved.sprout_x;
        }
        st.seq += 1;
        (st.h.saved != st.disk).then(|| (st.seq, st.h.saved.clone()))
    });
    flush(app, Out { emit: None, save });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("xpaste-health-{}-{name}", std::process::id()))
    }

    #[test]
    fn stale_flush_is_skipped() {
        assert!(fresh(1, 0));
        assert!(fresh(5, 4));
        // 序号 5 已经做完，迟到的 4 与重复的 5 都不再做
        assert!(!fresh(4, 5));
        assert!(!fresh(5, 5));
    }

    #[test]
    fn saved_roundtrip() {
        let p = tmp("rt.json");
        let s = Saved {
            day: 739000,
            cups: 3,
            paused_until: Some(99),
            sprout_x: Some(0.25),
        };
        store_saved(&p, &s).unwrap();
        assert_eq!(load_saved(&p), s);
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn saved_corrupt_is_default() {
        let p = tmp("bad.json");
        std::fs::write(&p, "{oops").unwrap();
        assert_eq!(load_saved(&p), Saved::default());
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn saved_missing_is_default() {
        assert_eq!(load_saved(&tmp("none.json")), Saved::default());
    }

    #[test]
    fn disable_then_enable_restarts() {
        let cfg = Cfg {
            rest: Some(3600),
            away: 300,
            water: None,
            linger: 180,
            short: false,
        };
        let mut h = Health::new(Saved::default());
        // 到点后 99 秒，还没到自动收起
        for t in 0..3700 {
            h.tick(1000 + t, 0, 1, &cfg, true);
        }
        assert!(h.view(&cfg, 4700).rest.is_some());
        on_reconfigure(&mut h, Some(cfg), None);
        on_reconfigure(&mut h, None, Some(cfg));
        h.tick(5001, 0, 1, &cfg, true);
        assert_eq!(h.view(&cfg, 5001).rest, None);
        // 总开关开着，只关休息这一项坐够 4000 秒再打开：也从 0 开始（M35 规则 1）
        let off = Cfg { rest: None, ..cfg };
        for t in 0..4000 {
            h.tick(5002 + t, 0, 1, &off, true);
        }
        on_reconfigure(&mut h, Some(off), Some(cfg));
        h.tick(9002, 0, 1, &cfg, true);
        assert_eq!(h.view(&cfg, 9002).rest, None);
    }

    #[test]
    fn seen_needs_lit_screen_and_no_preview() {
        // 浮层在屏上、主显示器没睡、不在预览，才算提醒被看到（M35 规则 4）
        assert!(seen_now(true, false, false));
        assert!(!seen_now(false, false, false));
        assert!(!seen_now(true, true, false));
        assert!(!seen_now(true, false, true));
    }

    #[test]
    fn interval_change_clears_snooze() {
        // 真机：喝水没人理自动收起（下次按 600 秒），随后把间隔改成 1 分钟，要马上再来，不再等 10 分钟（M35 规则 4）
        let cfg = Cfg {
            rest: Some(1800),
            away: 300,
            water: Some(1800),
            linger: 180,
            short: false,
        };
        let mut h = Health::new(Saved::default());
        let mut t = 1000;
        for _ in 0..1981 {
            t += 1;
            h.tick(t, 0, 1, &cfg, true);
        }
        let v = h.view(&cfg, t);
        assert!(v.rest.is_none() && v.water.is_none());
        // 只改了“没人理多久收起”：间隔没变，等着的“10 分钟后”照旧
        let lin = Cfg { linger: 300, ..cfg };
        on_reconfigure(&mut h, Some(cfg), Some(lin));
        h.tick(t + 1, 0, 1, &lin, true);
        let v = h.view(&lin, t + 1);
        assert!(v.rest.is_none() && v.water.is_none());
        let short = Cfg {
            rest: Some(60),
            water: Some(60),
            ..lin
        };
        on_reconfigure(&mut h, Some(lin), Some(short));
        h.tick(t + 2, 0, 1, &short, true);
        let v = h.view(&short, t + 2);
        assert_eq!(v.rest.map(|r| r.over), Some(0));
        assert_eq!(v.water.map(|w| w.over), Some(0));
    }

    #[test]
    fn off_view_keeps_cups() {
        let mut h = Health::new(Saved {
            cups: 9,
            ..Saved::default()
        });
        // 总开关关着：不画，但杯数照带，预览的芽叶子数对，重新打开时页面不把杯数从 0 涨回来当成刚喝了一口
        assert_eq!(
            view_of(&h, None, 0),
            View {
                cups: 9,
                ..View::default()
            }
        );
        h.saved.cups = 3;
        let cfg = Cfg {
            rest: Some(3600),
            away: 300,
            water: None,
            linger: 180,
            short: false,
        };
        assert_eq!(view_of(&h, Some(cfg), 0).cups, 3);
    }
}
