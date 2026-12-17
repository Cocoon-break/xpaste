//! 清理：启动时清掉残留的软删除并按保留时长清理，之后每小时一次；删除 5 秒后彻底清除。

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::clock::now_ms;
use crate::events::emit_removed;
use crate::state::AppState;

const PRUNE_EVERY: Duration = Duration::from_secs(3600);
pub(crate) const UNDO_WINDOW: Duration = Duration::from_secs(5);

pub fn start(app: AppHandle) {
    let purged = app.state::<AppState>().store().purge_all_soft_deleted();
    match purged {
        Ok(ids) => log::info!("启动清除软删除记录 {} 条", ids.len()),
        Err(e) => log::warn!("清除软删除记录失败：{e}"),
    }
    prune(&app);
    spawn("xpaste-housekeeping", move || {
        loop {
            std::thread::sleep(PRUNE_EVERY);
            prune(&app);
        }
    });
}

/// 撤销窗口过后，仍是这次软删除的记录彻底删除。一次删除只起一个线程，批量删除也一样（M25 规则 6）。
pub fn schedule_purge(app: &AppHandle, ids: &[i64], deleted_at: i64) {
    let (app, ids) = (app.clone(), ids.to_vec());
    spawn("xpaste-purge", move || {
        std::thread::sleep(UNDO_WINDOW);
        let state = app.state::<AppState>();
        for id in ids {
            if let Err(e) = state.store().purge_if_deleted_at(id, deleted_at) {
                log::warn!("清除记录 {id} 失败：{e}");
            }
        }
    });
}

fn prune(app: &AppHandle) {
    let state = app.state::<AppState>();
    let days = state.settings().retention_days;
    let removed = state.store().prune_retention(days, now_ms());
    match removed {
        Ok(ids) => {
            if !ids.is_empty() {
                log::info!("保留时长清理 {} 条", ids.len());
            }
            emit_removed(app, &ids);
        }
        Err(e) => log::warn!("保留时长清理失败：{e}"),
    }
    // 排查“片段消失”：库里的片段数随时间应只因用户新建、删除而变
    match state.store().count_snippets() {
        Ok(n) => log::info!("片段 库里 {n} 个"),
        Err(e) => log::warn!("片段计数失败：{e}"),
    }
}

/// 起不来时只记日志，返回起来了没有
pub(crate) fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    let r = std::thread::Builder::new().name(name.into()).spawn(f);
    if let Err(e) = &r {
        log::warn!("线程 {name} 启动失败：{e}");
    }
    r.is_ok()
}
