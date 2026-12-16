//! 健康管家（M30）的计时线程：每 1 s 醒一次，读系统空闲时间推进 `xpaste_core::health::Health`，
//! 视图变了就发 `health-view` 给浮层窗口；杯数、暂停、芽的位置落盘到 `<数据目录>/health.json`。
//! 总开关关着时线程停着（不空转），`reconfigure` 叫醒。日志只记状态变化和分钟数。

use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{Datelike, Local, TimeZone};
use serde::Deserialize;
use tauri::{AppHandle, Manager};
use xpaste_core::health::{Cfg, Health, PauseKind, Saved, View, pause_end};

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
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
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

/// 配置变了：总开关从关到开重新计时；开到关不动（关着时线程不 tick，浮层由视图置空收起）
fn on_reconfigure(h: &mut Health, was: Option<Cfg>, now: Option<Cfg>) {
    if was.is_none() && now.is_some() {
        h.restart();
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

/// 算当前视图；变了就发给浮层并通知窗口，顺带记状态变化；`saved` 变了就落盘
fn refresh(app: &AppHandle, st: &mut State, cfg: Option<Cfg>) {
    let now = Local::now().timestamp();
    let view = cfg.map_or_else(View::default, |c| st.h.view(&c, now));
    let (rest_style, water_style) = {
        let state = app.state::<AppState>();
        let s = state.settings();
        (s.health_rest_style, s.health_water_style)
    };
    let payload = HealthPayload {
        view,
        rest_style,
        water_style,
        sprout_x: st.h.saved.sprout_x,
    };
    if st.last.as_ref() != Some(&payload) {
        let old = st.last.as_ref().map(|p| &p.view);
        match (old.and_then(|v| v.rest).is_some(), payload.view.rest) {
            (false, Some(r)) => log::info!("休息提醒到点：已连续坐 {} 分钟", mins(r.sat)),
            (true, None) => log::info!("休息提醒收起"),
            _ => {}
        }
        match (old.and_then(|v| v.water).is_some(), payload.view.water) {
            (false, Some(w)) => log::info!("喝水提醒出现：距上次 {} 分钟", mins(w.since)),
            (true, None) => log::info!("喝水提醒收起"),
            _ => {}
        }
        crate::health_window::sync(app, &payload.view);
        emit_to(
            app,
            crate::health_window::LABEL,
            HEALTH_VIEW,
            payload.clone(),
        );
        st.last = Some(payload);
    }
    if st.h.saved != st.disk {
        match store_saved(&path(app), &st.h.saved) {
            Ok(()) => st.disk = st.h.saved.clone(),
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

fn step(app: &AppHandle) -> Option<Cfg> {
    let cfg = cfg_of(app);
    let mut g = lock(&STATE);
    let st = g.as_mut()?;
    on_reconfigure(&mut st.h, st.was, cfg);
    st.was = cfg;
    if let Some(c) = &cfg {
        let (now, today) = now_ts();
        st.h.tick(now, xpaste_platform::idle_seconds(), today, c);
    }
    refresh(app, st, cfg);
    cfg
}

fn wake() {
    *lock(&KICK) = true;
    WAKE.notify_one();
}

/// 设置保存后调：开关变化立即生效（关掉时浮层马上收起），线程被叫醒
pub fn reconfigure(_app: &AppHandle) {
    wake();
}

/// 页面就绪：重发一次当前载荷
pub fn ready(app: &AppHandle) {
    let cfg = cfg_of(app);
    if let Some(st) = lock(&STATE).as_mut() {
        st.last = None;
        refresh(app, st, cfg);
    }
}

/// 在状态上做点什么，随后立即推一次视图并落盘
fn with(app: &AppHandle, f: impl FnOnce(&mut Health, i64)) {
    let cfg = cfg_of(app);
    if let Some(st) = lock(&STATE).as_mut() {
        f(&mut st.h, Local::now().timestamp());
        refresh(app, st, cfg);
    }
}

pub fn act(app: &AppHandle, a: Action) {
    with(app, |h, _| match a {
        Action::RestDone => h.rest_done(),
        Action::RestSnooze => h.rest_snooze(),
        Action::Drink => h.drink(),
        Action::WaterSnooze => h.water_snooze(),
    });
}

#[allow(dead_code)] // 托盘菜单（Task 8）调用
pub fn pause(app: &AppHandle, kind: PauseKind) {
    with(app, |h, now| {
        let until = Local
            .from_local_datetime(&pause_end(Local::now().naive_local(), kind))
            .earliest()
            .map_or(now + 3600, |t| t.timestamp());
        h.pause(until);
        log::info!("健康管家暂停 {} 分钟", mins((until - now).max(0) as u64));
    });
}

#[allow(dead_code)] // 托盘菜单（Task 8）调用
pub fn resume(app: &AppHandle) {
    with(app, |h, _| {
        h.resume();
        log::info!("健康管家恢复");
    });
}

#[allow(dead_code)] // 托盘菜单（Task 8）调用
pub fn is_paused() -> bool {
    let now = Local::now().timestamp();
    lock(&STATE).as_ref().is_some_and(|st| st.h.paused(now))
}

/// 拖完松手：记下芽的位置并落盘，不重发载荷（浮层自己已经在那儿了）
pub fn set_sprout_x(app: &AppHandle, x: f64) {
    if let Some(st) = lock(&STATE).as_mut() {
        st.h.set_sprout_x(x);
        if st.h.saved != st.disk {
            match store_saved(&path(app), &st.h.saved) {
                Ok(()) => st.disk = st.h.saved.clone(),
                Err(e) => log::warn!("写健康管家存档失败：{e}"),
            }
        }
        // 载荷里的 sprout_x 同步，免得下次比较时被当成变化重发
        if let Some(p) = st.last.as_mut() {
            p.sprout_x = st.h.saved.sprout_x;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("xpaste-health-{}-{name}", std::process::id()))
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
        };
        let mut h = Health::new(Saved::default());
        for t in 0..4000 {
            h.tick(1000 + t, 0, 1, &cfg);
        }
        assert!(h.view(&cfg, 5000).rest.is_some());
        on_reconfigure(&mut h, Some(cfg), None);
        on_reconfigure(&mut h, None, Some(cfg));
        h.tick(5001, 0, 1, &cfg);
        assert_eq!(h.view(&cfg, 5001).rest, None);
    }
}
