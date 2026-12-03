//! 重启后恢复贴图（M23 规则 9、M15“重启后恢复贴图”）：退出时把屏幕上的贴图写进 `pins/index.json`，
//! 下次启动放回原处。位置与尺寸用全局原生单位（macOS 为点，Windows 为物理像素，同 `shot::native_per_logical`），
//! 显示器矩形也换成同一单位再比较：Windows 上各屏缩放不同时，按各屏缩放除出来的“逻辑坐标”不在同一个坐标系里，会重叠。

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::panel::{Rect, on_main};
use crate::shot::{self, PIN_STATE};
use crate::state::AppState;

const INDEX: &str = "index.json";
/// `index.json` 的格式版本；版本不同（含本分支早先的逻辑坐标数组）当作空，图片随后清掉
const VERSION: u32 = 2;
/// 贴图与任何一块屏的交集小于这个尺寸（原生单位）就当作“在屏幕外”
const MIN_VISIBLE: f64 = 40.0;

/// 保存的一张贴图：`x`/`y`/`w`/`h` 是窗口外框（全局原生单位），`w0`/`h0` 是 100% 逻辑尺寸。
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct SavedPin {
    pub n: u64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub w0: f64,
    pub h0: f64,
    pub alpha: f64,
}

/// `index.json` 的内容；`pins` 按层次从下到上排（序号小的先建，在下面）。
#[derive(Serialize, Deserialize)]
struct Index {
    v: u32,
    pins: Vec<SavedPin>,
}

/// Tauri 给的物理像素换成原生单位：macOS 除以该窗口 / 该屏的缩放得到点，Windows 原样。
fn native(v: f64, sf: f64) -> f64 {
    v / sf * shot::native_per_logical(sf, shot::POINTS)
}

fn overlap(a: (f64, f64, f64, f64), b: Rect) -> (f64, f64) {
    let w = (a.0 + a.2).min(b.x + b.w) - a.0.max(b.x);
    let h = (a.1 + a.3).min(b.y + b.h) - a.1.max(b.y);
    (w.max(0.0), h.max(0.0))
}

/// 与 `r` 交集面积最大且不小于 40×40 的屏的下标。
fn best_monitor(r: (f64, f64, f64, f64), monitors: &[Rect]) -> Option<usize> {
    monitors
        .iter()
        .enumerate()
        .map(|(i, m)| (i, overlap(r, *m)))
        .filter(|(_, (w, h))| *w >= MIN_VISIBLE && *h >= MIN_VISIBLE)
        .max_by(|a, b| (a.1.0 * a.1.1).total_cmp(&(b.1.0 * b.1.1)))
        .map(|(i, _)| i)
}

/// 保存的位置还在某块屏上就原样用；否则放到主屏工作区中间，超过工作区时等比缩到工作区以内（重点检查 4）。
/// 全部是全局原生单位。
pub fn restore_rect(
    saved: (f64, f64, f64, f64),
    monitors: &[Rect],
    primary_work: Rect,
) -> (f64, f64, f64, f64) {
    if best_monitor(saved, monitors).is_some() {
        return saved;
    }
    let (_, _, mut w, mut h) = saved;
    let s = (primary_work.w / w).min(primary_work.h / h).min(1.0);
    w *= s;
    h *= s;
    (
        primary_work.x + (primary_work.w - w) / 2.0,
        primary_work.y + (primary_work.h - h) / 2.0,
        w,
        h,
    )
}

fn valid(p: &SavedPin) -> bool {
    [p.x, p.y, p.w, p.h, p.w0, p.h0, p.alpha]
        .iter()
        .all(|v| v.is_finite())
        && p.w > 0.0
        && p.h > 0.0
        && p.w0 > 0.0
        && p.h0 > 0.0
}

/// 读 `index.json`；图片已不在、数值不合法的条目丢弃，文件不存在、损坏或版本不同当作空。
pub fn load_index(dir: &Path) -> Vec<SavedPin> {
    let Ok(raw) = std::fs::read(dir.join(INDEX)) else {
        return Vec::new();
    };
    let all = match serde_json::from_slice::<Index>(&raw) {
        Ok(i) if i.v == VERSION => i.pins,
        _ => Vec::new(),
    };
    all.into_iter()
        .filter(|p| valid(p) && dir.join(format!("{}.png", p.n)).is_file())
        .collect()
}

/// 先写 `index.json.tmp` 再改名：写到一半断电不会留下截断的 `index.json`（否则下次启动当作空、删光贴图）。
fn write_index(dir: &Path, pins: Vec<SavedPin>) -> std::io::Result<()> {
    let path = dir.join(INDEX);
    if pins.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec(&Index { v: VERSION, pins }).map_err(std::io::Error::other)?;
    let tmp = dir.join(format!("{INDEX}.tmp"));
    // 写失败（磁盘满、没有权限）或改名失败：原来的 index.json 不动，删掉写了一半的临时文件
    std::fs::write(&tmp, json)
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| drop(std::fs::remove_file(&tmp)))
}

/// 存盘（主线程）。变化后由 `schedule_save` 延迟调用，退出请求时再存一次兜底：隐藏中的贴图照样保存，恢复时显示出来。
/// 关掉“重启后恢复贴图”时不保存；本次启动没能恢复（取不到显示器）时也不保存，留着上次的。
pub fn save(app: &AppHandle) {
    if !GATE.may_save() || !app.state::<AppState>().settings().restore_pins {
        return;
    }
    let dir = app.state::<AppState>().data_dir.join("pins");
    let metas = PIN_STATE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let expected = metas.len();
    let mut out = Vec::new();
    for (n, m) in metas {
        let Some(w) = app.get_webview_window(&format!("pin-{n}")) else {
            continue;
        };
        // 位置取外框左上角、尺寸取客户区，与恢复时 `shot::place` 的口径一致（Windows 上外框带看不见的阴影边，
        // 存外框尺寸会让贴图每次重启都大一圈、页面缩放也算偏，M23 规则 9）
        let (Ok(p), Ok(s), Ok(sf)) = (w.outer_position(), w.inner_size(), w.scale_factor()) else {
            continue;
        };
        out.push(SavedPin {
            n,
            x: native(p.x as f64, sf),
            y: native(p.y as f64, sf),
            w: native(s.width as f64, sf),
            h: native(s.height as f64, sf),
            w0: m.w0,
            h0: m.h0,
            alpha: m.alpha,
        });
    }
    let carry = CARRY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(out) = index_to_write(expected, out, &carry) else {
        log::info!("shot 贴图窗口已在销毁，不保存，留着上次的");
        return;
    };
    let len = out.len();
    match write_index(&dir, out) {
        Ok(()) => log::info!("shot 保存贴图 n={len}"),
        Err(e) => log::warn!("保存贴图失败：{e}"),
    }
}

/// 要写进 `index.json` 的贴图：屏幕上的 `live` 加上次没恢复出来、留到下次再试的 `carry`。
/// 状态里有 `expected` 张、窗口却少了（应用正在退出，窗口先于状态销毁）时为 `None`，不写：
/// 否则会把好的 `index.json` 写少甚至删掉。只有用户关掉最后一张（状态里已经没有）才写空、删掉 `index.json`。
fn index_to_write(
    expected: usize,
    mut live: Vec<SavedPin>,
    carry: &[SavedPin],
) -> Option<Vec<SavedPin>> {
    if live.len() < expected {
        return None;
    }
    live.extend_from_slice(carry);
    Some(live)
}

/// 存盘的开关与延迟合并（M23 规则 9）。关机、注销、强退、崩溃都不经过 `RunEvent::ExitRequested`，
/// 平时的延迟存盘才是 `index.json` 的依据。
struct SaveGate {
    /// 恢复期间不存盘：恢复时开窗口引起的变化不能和恢复自己的清理抢 `index.json`
    restoring: AtomicBool,
    /// 启动时取不到显示器、没有恢复：本次运行不再存盘，免得新贴图覆盖 `index.json` 和同序号的图片
    off: AtomicBool,
    /// 已有一次延迟存盘在等
    pending: AtomicBool,
    /// 每次变化加一：等的这段时间里又变了就再等一轮
    generation: AtomicU64,
}

impl SaveGate {
    const fn new() -> Self {
        Self {
            restoring: AtomicBool::new(false),
            off: AtomicBool::new(false),
            pending: AtomicBool::new(false),
            generation: AtomicU64::new(0),
        }
    }

    /// 记一次变化；返回 true 时调用方起一个延迟存盘，已有一个在等时合进它。恢复期间与放弃恢复后不记。
    fn request(&self) -> bool {
        if self.restoring.load(Ordering::SeqCst) || self.off.load(Ordering::SeqCst) {
            return false;
        }
        self.generation.fetch_add(1, Ordering::SeqCst);
        !self.pending.swap(true, Ordering::SeqCst)
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// 延迟存盘等够之后调用，`seen` 是开始等时的 `generation`：这期间又变了返回 false（再等一轮）；
    /// 否则放开等待标记、返回 true（该存了）。之后的变化起新的一轮，存盘时读的是那一刻的窗口，不会漏。
    fn quiet(&self, seen: u64) -> bool {
        if self.generation() != seen {
            return false;
        }
        self.pending.store(false, Ordering::SeqCst);
        true
    }

    fn set_restoring(&self, on: bool) {
        self.restoring.store(on, Ordering::SeqCst);
    }

    fn turn_off(&self) {
        self.off.store(true, Ordering::SeqCst);
    }

    fn may_save(&self) -> bool {
        !self.off.load(Ordering::SeqCst)
    }
}

static GATE: SaveGate = SaveGate::new();
/// 上次没恢复出来的贴图：图片留着，存盘时照样写进 `index.json`，下次启动再试
static CARRY: Mutex<Vec<SavedPin>> = Mutex::new(Vec::new());
/// 最后一次变化之后静这么久才存盘
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// 贴图开、关、改透明度、移动、缩放之后调用：静下来 500 ms 后合成一次存盘（主线程执行，窗口接口在那里读最稳）。
/// 这样关机、重启、注销、崩溃（不经过 `RunEvent::ExitRequested`）也留得住贴图，只丢最后 0.5 秒内的变化（M23 规则 9）。
pub fn schedule_save(app: &AppHandle) {
    if !GATE.request() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let seen = GATE.generation();
            std::thread::sleep(SAVE_DELAY);
            if GATE.quiet(seen) {
                break;
            }
        }
        on_main(&app.clone(), save);
    });
}

/// 删掉 `dir` 里序号不在 `kept` 中的 png。
fn purge_unkept(dir: &Path, kept: &[u64]) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for f in rd.flatten() {
        let path = f.path();
        let n = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<u64>().ok());
        if path.extension().is_some_and(|e| e == "png") && !n.is_some_and(|n| kept.contains(&n)) {
            drop(std::fs::remove_file(path));
        }
    }
}

/// 显示器：每块屏的原生矩形与缩放，加主屏工作区（原生）与缩放。
pub struct Screens {
    pub frames: Vec<(Rect, f64)>,
    pub work: Rect,
    pub sf: f64,
}

/// 一张要放回的贴图：序号、放回的矩形（全局原生单位）、所在屏的缩放。
#[derive(Debug, PartialEq)]
pub struct Placed {
    pub n: u64,
    pub rect: (f64, f64, f64, f64),
    pub sf: f64,
}

#[derive(Debug, PartialEq)]
pub enum RestorePlan {
    /// 取不到显示器：什么都不删、本次不再存盘，留到下次启动
    Bail,
    /// 与保存的条目一一对应、顺序相同
    Open(Vec<Placed>),
}

/// 恢复怎么做（M23 规则 9）。第一项是新贴图的起始序号（保存的最大序号 + 1）：没恢复时也占住，
/// 新贴图不会写到已存的 `<n>.png` 上。还在某块屏上的原样放回、带那块屏的缩放（各屏缩放不同、负坐标的屏都按原生单位比）；
/// 所在的屏没了的放到主屏工作区中间，比工作区大时等比缩小（`restore_rect`）。
pub fn plan_restore(saved: &[SavedPin], screens: Option<&Screens>) -> (u64, RestorePlan) {
    let seq = saved.iter().map(|p| p.n).max().unwrap_or(0) + 1;
    let Some(s) = screens.filter(|s| !s.frames.is_empty()) else {
        return (seq, RestorePlan::Bail);
    };
    let rects: Vec<Rect> = s.frames.iter().map(|f| f.0).collect();
    let placed = saved
        .iter()
        .map(|p| {
            let rect = restore_rect((p.x, p.y, p.w, p.h), &rects, s.work);
            let sf = best_monitor(rect, &rects).map_or(s.sf, |i| s.frames[i].1);
            Placed { n: p.n, rect, sf }
        })
        .collect();
    (seq, RestorePlan::Open(placed))
}

/// 按计划逐张开窗口（`open` 注入以便单测），返回没开出来的条目。开出来的和没开出来的图片都留着，
/// 其余 png 删掉：没开出来的不能因为这次失败就丢了，存盘时带上（`CARRY`），下次启动再试。
fn open_restored(
    dir: &Path,
    saved: &[SavedPin],
    placed: &[Placed],
    mut open: impl FnMut(&SavedPin, &Placed) -> Result<(), crate::error::AppError>,
) -> Vec<SavedPin> {
    let mut failed = Vec::new();
    for (p, pl) in saved.iter().zip(placed) {
        if let Err(e) = open(p, pl) {
            log::warn!("恢复贴图 {} 失败：{e}", p.n);
            failed.push(p.clone());
        }
    }
    let kept: Vec<u64> = saved.iter().map(|p| p.n).collect();
    purge_unkept(dir, &kept);
    failed
}

/// 取显示器；取不到时为 `None`。
fn screens(app: &AppHandle) -> Option<Screens> {
    let monitors = app.available_monitors().unwrap_or_default();
    let primary = app
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.first().cloned())?;
    if monitors.is_empty() {
        return None;
    }
    let rect = |p: tauri::PhysicalPosition<i32>, s: tauri::PhysicalSize<u32>, sf: f64| Rect {
        x: native(p.x as f64, sf),
        y: native(p.y as f64, sf),
        w: native(s.width as f64, sf),
        h: native(s.height as f64, sf),
    };
    let frames = monitors
        .iter()
        .map(|m| {
            let sf = m.scale_factor();
            (rect(*m.position(), *m.size(), sf), sf)
        })
        .collect();
    let sf = primary.scale_factor();
    let wa = primary.work_area();
    Some(Screens {
        frames,
        work: rect(wa.position, wa.size, sf),
        sf,
    })
}

/// 启动时调用（应用与显示器都就绪之后）：把 `index.json` 里的贴图放回屏幕（`plan_restore`），删除 `pins/` 里
/// 不在 `index.json` 里的图片，再按屏幕上的贴图重写 `index.json`（开不出来的条目带着）。
/// 取不到显示器时什么都不删、本次不再存盘，留到下次启动。
pub fn restore(app: &AppHandle) {
    let dir = app.state::<AppState>().data_dir.join("pins");
    let saved = load_index(&dir);
    let (seq, plan) = plan_restore(&saved, screens(app).as_ref());
    shot::reserve_pin_seq(seq);
    let RestorePlan::Open(placed) = plan else {
        GATE.turn_off();
        log::warn!("恢复贴图：取不到显示器，保留已保存的贴图留到下次启动");
        return;
    };
    GATE.set_restoring(true);
    let failed = open_restored(&dir, &saved, &placed, |p, pl| {
        let (x, y, w, h) = pl.rect;
        shot::open_pin_window(
            app,
            p.n,
            &dir.join(format!("{}.png", p.n)),
            (p.w0, p.h0),
            ((x, y), (w, h)),
            shot::native_per_logical(pl.sf, shot::POINTS),
            p.alpha.clamp(0.2, 1.0),
        )
    });
    log::info!(
        "shot 恢复贴图 n={} 失败={}",
        saved.len() - failed.len(),
        failed.len()
    );
    *CARRY.lock().unwrap_or_else(|e| e.into_inner()) = failed;
    GATE.set_restoring(false);
    // 恢复完存一次（原子改名覆盖，不先删 index.json：这里写失败时上次的还在）
    save(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_rect_moves_offscreen_pin_to_primary() {
        let primary = Rect {
            x: 0.0,
            y: 25.0,
            w: 1440.0,
            h: 875.0,
        };
        assert_eq!(
            restore_rect((3000.0, 200.0, 400.0, 300.0), &[primary], primary),
            (520.0, 312.5, 400.0, 300.0)
        );
        assert_eq!(
            restore_rect((100.0, 100.0, 400.0, 300.0), &[primary], primary),
            (100.0, 100.0, 400.0, 300.0)
        );
        // 只露出 30 像素：算在屏幕外
        assert_eq!(
            restore_rect((1410.0, 100.0, 400.0, 300.0), &[primary], primary).0,
            520.0
        );
        // 比工作区大且在屏幕外：等比缩小
        let r = restore_rect((5000.0, 0.0, 2880.0, 1750.0), &[primary], primary);
        assert_eq!((r.2, r.3), (1440.0, 875.0));
        assert_eq!((r.0, r.1), (0.0, 25.0));
    }

    /// Windows 左屏 100%、右屏 200%（物理 x 从 1920 起）：按原生单位（物理像素）比较，
    /// 物理 x=2600 的贴图落在右屏，原样放回；按各屏缩放除成“逻辑坐标”时右屏从 960 起，与左屏重叠、分不清。
    #[test]
    fn restore_rect_mixed_dpi_native_units() {
        let left = Rect {
            x: 0.0,
            y: 0.0,
            w: 1920.0,
            h: 1080.0,
        };
        let right = Rect {
            x: 1920.0,
            y: 0.0,
            w: 3840.0,
            h: 2160.0,
        };
        let pin = (2600.0, 100.0, 400.0, 300.0);
        assert_eq!(best_monitor(pin, &[left, right]), Some(1));
        assert_eq!(restore_rect(pin, &[left, right], left), pin);
        // 右屏拔掉后：放到主屏工作区中间
        assert_eq!(
            restore_rect(pin, &[left], left),
            (760.0, 390.0, 400.0, 300.0)
        );
    }

    #[test]
    fn purge_unkept_keeps_only_restored_pngs() {
        let dir = std::env::temp_dir().join(format!("xpaste-pins-purge-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["1.png", "2.png", "x.png", "note.txt"] {
            std::fs::write(dir.join(f), b"a").unwrap();
        }
        purge_unkept(&dir, &[2]);
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["2.png", "note.txt"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saved_pins_round_trip_and_drop_missing_images() {
        let dir = std::env::temp_dir().join(format!("xpaste-pins-idx-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        let mk = |n| SavedPin {
            n,
            x: 1.0,
            y: 2.0,
            w: 300.0,
            h: 200.0,
            w0: 600.0,
            h0: 400.0,
            alpha: 0.8,
        };
        write_index(&dir, vec![mk(3), mk(7)]).unwrap();
        assert!(!dir.join("index.json.tmp").exists());
        std::fs::write(dir.join("3.png"), b"a").unwrap();
        std::fs::write(dir.join("7.png"), b"b").unwrap();
        assert_eq!(load_index(&dir), vec![mk(3), mk(7)]);
        std::fs::remove_file(dir.join("3.png")).unwrap();
        assert_eq!(load_index(&dir), vec![mk(7)]);
        std::fs::write(dir.join(INDEX), b"not json").unwrap();
        assert!(load_index(&dir).is_empty());
        // 旧格式（不带版本的数组）与别的版本：当作空
        std::fs::write(dir.join(INDEX), serde_json::to_vec(&[mk(7)]).unwrap()).unwrap();
        assert!(load_index(&dir).is_empty());
        std::fs::write(dir.join(INDEX), br#"{"v":1,"pins":[]}"#).unwrap();
        assert!(load_index(&dir).is_empty());
        write_index(&dir, vec![]).unwrap();
        assert!(!dir.join(INDEX).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn pin(n: u64, x: f64, y: f64, w: f64, h: f64) -> SavedPin {
        SavedPin {
            n,
            x,
            y,
            w,
            h,
            w0: w,
            h0: h,
            alpha: 1.0,
        }
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn opened(plan: RestorePlan) -> Vec<Placed> {
        match plan {
            RestorePlan::Open(v) => v,
            RestorePlan::Bail => panic!("不该放弃恢复"),
        }
    }

    /// 取不到显示器：放弃恢复（什么都不删、本次不存盘），序号照样占到保存的最大序号之后
    #[test]
    fn plan_restore_bails_without_monitors() {
        let saved = [
            pin(3, 0.0, 0.0, 100.0, 100.0),
            pin(9, 0.0, 0.0, 100.0, 100.0),
        ];
        assert_eq!(plan_restore(&saved, None), (10, RestorePlan::Bail));
        let none = Screens {
            frames: vec![],
            work: rect(0.0, 0.0, 1440.0, 900.0),
            sf: 2.0,
        };
        assert_eq!(plan_restore(&saved, Some(&none)), (10, RestorePlan::Bail));
        assert_eq!(plan_restore(&[], None), (1, RestorePlan::Bail));
    }

    #[test]
    fn plan_restore_empty_index_opens_nothing() {
        let one = Screens {
            frames: vec![(rect(0.0, 0.0, 1440.0, 900.0), 2.0)],
            work: rect(0.0, 25.0, 1440.0, 875.0),
            sf: 2.0,
        };
        assert_eq!(
            plan_restore(&[], Some(&one)),
            (1, RestorePlan::Open(vec![]))
        );
    }

    /// Windows 左屏 100%、右屏 200% 并排，另有一块在主屏左上方（负坐标）：各自放回原处、带所在屏的缩放；
    /// 所在的屏拔掉了的放到主屏工作区中间，比工作区大的等比缩小
    #[test]
    fn plan_restore_places_each_pin_on_its_monitor() {
        let screens = Screens {
            frames: vec![
                (rect(0.0, 0.0, 1920.0, 1080.0), 1.0),
                (rect(1920.0, 0.0, 3840.0, 2160.0), 2.0),
                (rect(-1280.0, -1024.0, 1280.0, 1024.0), 1.25),
            ],
            work: rect(0.0, 0.0, 1920.0, 1040.0),
            sf: 1.0,
        };
        let saved = [
            pin(1, 100.0, 100.0, 400.0, 300.0),
            pin(2, 2600.0, 100.0, 800.0, 600.0),
            pin(3, -1000.0, -900.0, 400.0, 300.0),
            // 原来在拔掉的屏上（x 7000）
            pin(4, 7000.0, 100.0, 400.0, 300.0),
            // 拔掉的屏上、比主屏工作区还大
            pin(5, 7000.0, 0.0, 3840.0, 2080.0),
        ];
        let (seq, plan) = plan_restore(&saved, Some(&screens));
        assert_eq!(seq, 6);
        let placed = opened(plan);
        assert_eq!(
            placed,
            vec![
                Placed {
                    n: 1,
                    rect: (100.0, 100.0, 400.0, 300.0),
                    sf: 1.0
                },
                Placed {
                    n: 2,
                    rect: (2600.0, 100.0, 800.0, 600.0),
                    sf: 2.0
                },
                Placed {
                    n: 3,
                    rect: (-1000.0, -900.0, 400.0, 300.0),
                    sf: 1.25
                },
                Placed {
                    n: 4,
                    rect: (760.0, 370.0, 400.0, 300.0),
                    sf: 1.0
                },
                Placed {
                    n: 5,
                    rect: (0.0, 0.0, 1920.0, 1040.0),
                    sf: 1.0
                },
            ]
        );
    }

    /// 恢复到一半有贴图开不出来：开不出的图片留着（下次启动再试），开出来的也留着，别的 png 清掉
    #[test]
    fn open_restored_keeps_images_of_failed_pins() {
        let dir = std::env::temp_dir().join(format!("xpaste-pins-partial-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["1.png", "2.png", "3.png", "8.png"] {
            std::fs::write(dir.join(f), b"a").unwrap();
        }
        let saved = [
            pin(1, 0.0, 0.0, 10.0, 10.0),
            pin(2, 0.0, 0.0, 10.0, 10.0),
            pin(3, 0.0, 0.0, 10.0, 10.0),
        ];
        let placed: Vec<Placed> = saved
            .iter()
            .map(|p| Placed {
                n: p.n,
                rect: (0.0, 0.0, 10.0, 10.0),
                sf: 1.0,
            })
            .collect();
        let failed = open_restored(&dir, &saved, &placed, |p, _| {
            if p.n == 2 {
                Err(crate::error::AppError::Invalid("建窗口失败".into()))
            } else {
                Ok(())
            }
        });
        assert_eq!(failed, vec![pin(2, 0.0, 0.0, 10.0, 10.0)]);
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["1.png", "2.png", "3.png"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 一次拖动发来 200 个 Moved：只起一个延迟存盘，静下来之后存一次；存盘之后的变化再起一个
    #[test]
    fn save_gate_coalesces_bursts() {
        let g = SaveGate::new();
        let mut timers = 0;
        let seen = g.generation();
        for _ in 0..200 {
            timers += usize::from(g.request());
        }
        assert_eq!(timers, 1);
        // 等的这段时间里又有变化：再等一轮
        assert!(!g.quiet(seen));
        let seen = g.generation();
        assert!(g.quiet(seen));
        // 存盘期间（或之后）又变了：再起一个
        assert!(g.request());
        assert!(!g.request());
        assert!(g.quiet(g.generation()));
    }

    /// 恢复期间不起存盘；取不到显示器放弃恢复后本次运行一直不存
    #[test]
    fn save_gate_suppressed_while_restoring_and_after_bail() {
        let g = SaveGate::new();
        g.set_restoring(true);
        assert!(!g.request());
        g.set_restoring(false);
        assert!(g.request() && g.may_save());
        let g = SaveGate::new();
        g.turn_off();
        assert!(!g.request());
        assert!(!g.may_save());
    }

    /// 状态里还有贴图、窗口却少了（应用正在退出、窗口先销毁）：不写，留着好的 index.json；
    /// 用户关掉最后一张（状态里已经没有）才写空、删掉 index.json。上次没恢复出来的条目一直带着
    #[test]
    fn index_to_write_never_clears_during_teardown() {
        let a = pin(1, 0.0, 0.0, 10.0, 10.0);
        let carry = [pin(7, 0.0, 0.0, 10.0, 10.0)];
        assert_eq!(index_to_write(2, vec![a.clone()], &[]), None);
        assert_eq!(index_to_write(1, vec![], &carry), None);
        assert_eq!(index_to_write(0, vec![], &[]), Some(vec![]));
        assert_eq!(
            index_to_write(1, vec![a.clone()], &carry),
            Some(vec![a, carry[0].clone()])
        );
    }

    /// 写 index.json 失败（改名失败、目录只读）：原来的 index.json 不动，不留 .tmp
    #[test]
    fn write_index_failure_keeps_old_index_and_no_tmp() {
        let dir = std::env::temp_dir().join(format!("xpaste-pins-wfail-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        // index.json 是个非空目录：临时文件写好了、改名失败
        std::fs::create_dir_all(dir.join(INDEX).join("x")).unwrap();
        assert!(write_index(&dir, vec![pin(1, 0.0, 0.0, 10.0, 10.0)]).is_err());
        assert!(!dir.join("index.json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::create_dir_all(&dir).unwrap();
            write_index(&dir, vec![pin(1, 0.0, 0.0, 10.0, 10.0)]).unwrap();
            let good = std::fs::read(dir.join(INDEX)).unwrap();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
            let r = write_index(&dir, vec![pin(2, 0.0, 0.0, 10.0, 10.0)]);
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(r.is_err());
            assert_eq!(std::fs::read(dir.join(INDEX)).unwrap(), good);
            assert!(!dir.join("index.json.tmp").exists());
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
