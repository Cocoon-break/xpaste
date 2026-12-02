//! 重启后恢复贴图（M23 规则 9、M15“重启后恢复贴图”）：退出时把屏幕上的贴图写进 `pins/index.json`，
//! 下次启动放回原处。坐标是全局逻辑坐标（窗口物理坐标除以窗口所在屏的缩放）。

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::panel::Rect;
use crate::shot::{self, PIN_STATE};
use crate::state::AppState;

const INDEX: &str = "index.json";
/// 贴图与任何一块屏的交集小于这个尺寸（逻辑像素）就当作“在屏幕外”
const MIN_VISIBLE: f64 = 40.0;

/// 保存的一张贴图；数组按层次从下到上排（序号小的先建，在下面）。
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

/// 读 `index.json`；图片已不在、数值不合法的条目丢弃，文件不存在或损坏当作空。
pub fn load_index(dir: &Path) -> Vec<SavedPin> {
    let Ok(raw) = std::fs::read(dir.join(INDEX)) else {
        return Vec::new();
    };
    let all: Vec<SavedPin> = serde_json::from_slice(&raw).unwrap_or_default();
    all.into_iter()
        .filter(|p| valid(p) && dir.join(format!("{}.png", p.n)).is_file())
        .collect()
}

fn write_index(dir: &Path, pins: &[SavedPin]) -> std::io::Result<()> {
    let path = dir.join(INDEX);
    if pins.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec(pins).map_err(std::io::Error::other)?;
    std::fs::write(path, json)
}

/// 退出时调用（主线程，窗口销毁之前）：隐藏中的贴图照样保存，恢复时显示出来。
/// 关掉“重启后恢复贴图”时不保存。
pub fn save(app: &AppHandle) {
    if !app.state::<AppState>().settings().restore_pins {
        return;
    }
    let dir = app.state::<AppState>().data_dir.join("pins");
    let metas = PIN_STATE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut out = Vec::new();
    for (n, m) in metas {
        let Some(w) = app.get_webview_window(&format!("pin-{n}")) else {
            continue;
        };
        let (Ok(p), Ok(s), Ok(sf)) = (w.outer_position(), w.outer_size(), w.scale_factor()) else {
            continue;
        };
        out.push(SavedPin {
            n,
            x: p.x as f64 / sf,
            y: p.y as f64 / sf,
            w: s.width as f64 / sf,
            h: s.height as f64 / sf,
            w0: m.w0,
            h0: m.h0,
            alpha: m.alpha,
        });
    }
    match write_index(&dir, &out) {
        Ok(()) => log::info!("shot 保存贴图 n={}", out.len()),
        Err(e) => log::warn!("保存贴图失败：{e}"),
    }
}

/// 启动时调用（应用与显示器都就绪之后）：把 `index.json` 里的贴图放回屏幕，
/// 用完删掉 `index.json`，并删除 `pins/` 里没被恢复的图片。
pub fn restore(app: &AppHandle) {
    let dir = app.state::<AppState>().data_dir.join("pins");
    let saved = load_index(&dir);
    let monitors = app.available_monitors().unwrap_or_default();
    // 每块屏：逻辑矩形、缩放
    let frames: Vec<(Rect, f64)> = monitors
        .iter()
        .map(|m| {
            let sf = m.scale_factor();
            let (p, s) = (m.position(), m.size());
            let r = Rect {
                x: p.x as f64 / sf,
                y: p.y as f64 / sf,
                w: s.width as f64 / sf,
                h: s.height as f64 / sf,
            };
            (r, sf)
        })
        .collect();
    let primary = app
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.first().cloned());
    let mut kept = Vec::new();
    if let Some(pm) = primary
        && !frames.is_empty()
    {
        let sf = pm.scale_factor();
        let (p, s) = (pm.work_area().position, pm.work_area().size);
        let work = Rect {
            x: p.x as f64 / sf,
            y: p.y as f64 / sf,
            w: s.width as f64 / sf,
            h: s.height as f64 / sf,
        };
        let rects: Vec<Rect> = frames.iter().map(|f| f.0).collect();
        shot::reserve_pin_seq(saved.iter().map(|p| p.n).max().unwrap_or(0) + 1);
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
                ((r.0 * k, r.1 * k), (r.2 * k, r.3 * k)),
                k,
                p.alpha.clamp(0.2, 1.0),
            );
            match res {
                Ok(()) => kept.push(p.n),
                Err(e) => log::warn!("恢复贴图 {} 失败：{e}", p.n),
            }
        }
    }
    drop(std::fs::remove_file(dir.join(INDEX)));
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for f in rd.flatten() {
            let n = f
                .path()
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<u64>().ok());
            if f.path().extension().is_some_and(|e| e == "png")
                && !n.is_some_and(|n| kept.contains(&n))
            {
                drop(std::fs::remove_file(f.path()));
            }
        }
    }
    log::info!("shot 恢复贴图 n={}", kept.len());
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
        write_index(&dir, &[mk(3), mk(7)]).unwrap();
        std::fs::write(dir.join("3.png"), b"a").unwrap();
        std::fs::write(dir.join("7.png"), b"b").unwrap();
        assert_eq!(load_index(&dir), vec![mk(3), mk(7)]);
        std::fs::remove_file(dir.join("3.png")).unwrap();
        assert_eq!(load_index(&dir), vec![mk(7)]);
        std::fs::write(dir.join(INDEX), b"not json").unwrap();
        assert!(load_index(&dir).is_empty());
        write_index(&dir, &[]).unwrap();
        assert!(!dir.join(INDEX).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
