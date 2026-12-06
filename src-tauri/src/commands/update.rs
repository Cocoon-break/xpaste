//! 更新窗口的命令（M28 规则 8），只在官方构建里用：检查、安装、关掉。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::Error;

use crate::error::AppError;
use crate::events::{UPDATE_PROGRESS, emit_to};
use crate::state::AppState;
use crate::update::{self, LABEL};

const FAILED: &str = "安装失败，请稍后再试或到官网下载安装包";

/// 正在下载、安装：窗口关了重开、再点“更新”不能再装一次（同一个 .app 同时装两次会装坏，Windows 会起两个安装程序）
static INSTALLING: AtomicBool = AtomicBool::new(false);

/// 占住 `flag` 的那一次安装；已被占住时 `begin` 为 None。drop 时放开（失败、出错都放开），装好后 `mem::forget` 不放开。
struct Installing<'a>(&'a AtomicBool);

impl<'a> Installing<'a> {
    fn begin(flag: &'a AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::SeqCst)).then_some(Self(flag))
    }
}

impl Drop for Installing<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    pub version: String,
    pub current: String,
    /// 更新说明，页面只当纯文本显示
    pub notes: String,
    /// 买断授权不覆盖新版本时的提示（M28 规则 9）
    pub warning: Option<String>,
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: Option<u64>,
}

/// 检查、安装失败时给用户看的话；原始错误另记日志（错误里没有用户数据）。
fn install_error(e: &Error) -> &'static str {
    match e {
        Error::Minisign(_)
        | Error::SignatureUtf8(_)
        | Error::Base64(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => "安装包签名校验失败，没有安装",
        Error::Reqwest(_) => "连不上更新服务，请检查网络后重试",
        // 检查时站点回 204 以外的非 2xx（429、5xx、404 等），插件都报这个
        Error::ReleaseNotFound => "更新服务暂时不可用，稍后再试",
        _ => FAILED,
    }
}

/// 打开更新窗口时检查；`None` 为已是最新。手动检查不看“忽略这个版本”（M28 规则 8）。
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateView>, AppError> {
    if !update::official(&app) {
        return Err(AppError::Update("这个版本不支持应用内更新".into()));
    }
    let updater = update::updater(&app).map_err(|e| {
        log::warn!("检查更新失败：{e}");
        AppError::Update(FAILED.into())
    })?;
    let u = match updater.check().await.map(update::announced) {
        Ok(Some(u)) => u,
        Ok(None) => {
            update::no_update();
            return Ok(None);
        }
        Err(e) => {
            log::warn!("检查更新失败：{e}");
            return Err(AppError::Update(install_error(&e).into()));
        }
    };
    let pro = app
        .state::<AppState>()
        .line()
        .status(crate::clock::now_ms() / 1000);
    let view = UpdateView {
        warning: update::cross_major(&pro, &u.version),
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().unwrap_or_default(),
    };
    update::set_pending(Some(u));
    Ok(Some(view))
}

/// 用户点了“更新”：下载、验签、安装，发 `update-progress`，装好后重启。
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), AppError> {
    let guard = Installing::begin(&INSTALLING)
        .ok_or_else(|| AppError::Update("正在更新，请稍候".into()))?;
    let u = update::pending().ok_or_else(|| AppError::Update("请先检查更新".into()))?;
    // 两个回调都要读已下载的字节数，用原子量共享
    let (done, mut sent) = (AtomicU64::new(0), None);
    let on_chunk = |n: usize, total: Option<u64>| {
        let done = done.fetch_add(n as u64, Ordering::Relaxed) + n as u64;
        // 整数百分比变了才发；不知道总量时每满 1 MB 发一次
        let step = match total {
            Some(t) if t > 0 => done * 100 / t,
            _ => done >> 20,
        };
        if sent != Some(step) {
            sent = Some(step);
            emit_to(&app, LABEL, UPDATE_PROGRESS, Progress { done, total });
        }
    };
    // 下载完再发一次 done == total：不知道总量时窗口也能换成“正在安装…”
    let on_finish = || {
        let done = done.load(Ordering::Relaxed);
        emit_to(
            &app,
            LABEL,
            UPDATE_PROGRESS,
            Progress {
                done,
                total: Some(done),
            },
        );
    };
    if let Err(e) = u.download_and_install(on_chunk, on_finish).await {
        log::warn!("安装更新失败：{e}");
        return Err(AppError::Update(install_error(&e).into()));
    }
    log::info!("更新：{} 已安装，重启", u.version);
    // 装好了，等重启：不再放开，之后再点“更新”不会重装
    std::mem::forget(guard);
    // 录屏中先停止、写完文件再重启；重启经过 ExitRequested，贴图存盘。Windows 上走不到这里：安装程序装完自己启动新版本
    crate::rec::restart(&app);
    Ok(())
}

/// “以后再说”“关闭”传 false，什么也不记；“忽略这个版本”传 true（M28 规则 8）。然后关掉更新窗口。
#[tauri::command]
pub fn update_dismiss(app: AppHandle, ignore: bool) {
    if ignore && let Some(u) = update::pending() {
        if let Err(e) = app
            .state::<AppState>()
            .store()
            .kv_set("update_ignored", &u.version)
        {
            log::warn!("记录忽略的版本失败：{e}");
        }
        update::forget(&u.version);
    }
    if let Some(w) = app.get_webview_window(LABEL)
        && let Err(e) = w.close()
    {
        log::warn!("关闭更新窗口失败：{e}");
    }
}

/// 设置页“检查更新”一行的按钮（官方构建）。
#[tauri::command]
pub fn update_open(app: AppHandle) {
    update::open_window(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_error_messages() {
        use tauri_plugin_updater::Error;
        assert_eq!(
            install_error(&Error::SignatureUtf8("x".into())),
            "安装包签名校验失败，没有安装"
        );
        // requireSignedVersion：清单宣告的版本和签名里的对不上（服务器给旧的签名包）也是签名失败
        assert_eq!(
            install_error(&Error::SignedVersionMismatch {
                signed: "0.8.0".into(),
                announced: "0.9.0".into()
            }),
            "安装包签名校验失败，没有安装"
        );
        assert_eq!(
            install_error(&Error::MissingSignedVersion),
            "安装包签名校验失败，没有安装"
        );
        assert_eq!(
            install_error(&Error::ReleaseNotFound),
            "更新服务暂时不可用，稍后再试"
        );
        assert_eq!(
            install_error(&Error::UnsupportedOs),
            "安装失败，请稍后再试或到官网下载安装包"
        );
    }

    #[test]
    fn only_one_install_at_a_time() {
        let flag = AtomicBool::new(false);
        let first = Installing::begin(&flag);
        assert!(first.is_some());
        assert!(Installing::begin(&flag).is_none(), "安装中不能再装");
        drop(first);
        let again = Installing::begin(&flag);
        assert!(again.is_some(), "失败放开后可以重试");
        std::mem::forget(again);
        assert!(Installing::begin(&flag).is_none(), "装好后不放开");
    }
}
