//! 重启后恢复贴图（M23 规则 9、M15“重启后恢复贴图”）：退出时把屏幕上的贴图写进 `pins/index.json`，
//! 下次启动放回原处。位置与尺寸用全局原生单位（macOS 为点，Windows 为物理像素，同 `shot::native_per_logical`），
//! 显示器矩形也换成同一单位再比较：Windows 上各屏缩放不同时，按各屏缩放除出来的“逻辑坐标”不在同一个坐标系里，会重叠。

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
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
#[derive(Serialize, Deserialize, PartialEq, Debug)]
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
    std::fs::write(&tmp, json)?;
    std::fs::rename(tmp, path)
}

/// 存盘（主线程）。变化后由 `schedule_save` 延迟调用，退出请求时再存一次兜底：隐藏中的贴图照样保存，恢复时显示出来。
/// 关掉“重启后恢复贴图”时不保存；本次启动没能恢复（取不到显示器）时也不保存，留着上次的。
pub fn save(app: &AppHandle) {
    if SAVE_OFF.load(Ordering::SeqCst) || !app.state::<AppState>().settings().restore_pins {
        return;
    }
    let dir = app.state::<AppState>().data_dir.join("pins");
    let metas = PIN_STATE.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
    let len = out.len();
    match write_index(&dir, out) {
        Ok(()) => log::info!("shot 保存贴图 n={len}"),
        Err(e) => log::warn!("保存贴图失败：{e}"),
    }
}

/// 恢复期间不存盘：恢复时开窗口引起的变化不能和恢复自己的清理抢 `index.json`。
static RESTORING: AtomicBool = AtomicBool::new(false);
/// 启动时取不到显示器、没有恢复：本次运行不再存盘，免得新贴图覆盖 `index.json` 和同序号的图片
static SAVE_OFF: AtomicBool = AtomicBool::new(false);
/// 已有一次延迟存盘在等
static SAVE_PENDING: AtomicBool = AtomicBool::new(false);

/// 贴图开、关、改透明度、移动、缩放之后调用：500 ms 内的多次变化合成一次存盘（主线程执行，窗口接口在那里读最稳）。
/// 这样关机、重启、注销、崩溃（不经过 `RunEvent::ExitRequested`）也留得住贴图，只丢最后 0.5 秒内的变化（M23 规则 9）。
pub fn schedule_save(app: &AppHandle) {
    if RESTORING.load(Ordering::SeqCst) || SAVE_PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        SAVE_PENDING.store(false, Ordering::SeqCst);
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

/// 每块屏的原生矩形与缩放，加主屏工作区（原生）与缩放；取不到显示器时为 `None`。
#[allow(clippy::type_complexity)]
fn screens(app: &AppHandle) -> Option<(Vec<(Rect, f64)>, Rect, f64)> {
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
    Some((frames, rect(wa.position, wa.size, sf), sf))
}

/// 启动时调用（应用与显示器都就绪之后）：把 `index.json` 里的贴图放回屏幕，
/// 用完删掉 `index.json`，并删除 `pins/` 里没被恢复的图片。取不到显示器时什么都不删、本次不再存盘，留到下次启动。
pub fn restore(app: &AppHandle) {
    let dir = app.state::<AppState>().data_dir.join("pins");
    let saved = load_index(&dir);
    // 先占住序号：没恢复时新贴图也不会写到已存的 <n>.png 上
    shot::reserve_pin_seq(saved.iter().map(|p| p.n).max().unwrap_or(0) + 1);
    let Some((frames, work, sf)) = screens(app) else {
        SAVE_OFF.store(true, Ordering::SeqCst);
        log::warn!("恢复贴图：取不到显示器，保留已保存的贴图留到下次启动");
        return;
    };
    RESTORING.store(true, Ordering::SeqCst);
    let rects: Vec<Rect> = frames.iter().map(|f| f.0).collect();
    let mut kept = Vec::new();
    for p in &saved {
        let r = restore_rect((p.x, p.y, p.w, p.h), &rects, work);
        let (_, msf) = best_monitor(r, &rects).map_or((work, sf), |i| frames[i]);
        let k = shot::native_per_logical(msf, shot::POINTS);
        let path = dir.join(format!("{}.png", p.n));
        let res = shot::open_pin_window(
            app,
            p.n,
            &path,
            (p.w0, p.h0),
            ((r.0, r.1), (r.2, r.3)),
            k,
            p.alpha.clamp(0.2, 1.0),
        );
        match res {
            Ok(()) => kept.push(p.n),
            Err(e) => log::warn!("恢复贴图 {} 失败：{e}", p.n),
        }
    }
    drop(std::fs::remove_file(dir.join(INDEX)));
    purge_unkept(&dir, &kept);
    log::info!("shot 恢复贴图 n={}", kept.len());
    RESTORING.store(false, Ordering::SeqCst);
    // 恢复完存一次：index.json 已删，之后崩溃也不丢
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
}
