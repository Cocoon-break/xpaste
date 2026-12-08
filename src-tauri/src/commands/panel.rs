use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::error::AppError;
use crate::state::AppState;

/// `animate`：前端没有开减少动态效果；macOS 系统材质下据此决定是否原生淡出整个窗口。
#[tauri::command(async)]
pub fn hide_panel(app: AppHandle, animate: bool) -> Result<(), AppError> {
    crate::panel::hide_animated(&app, animate);
    Ok(())
}

/// 网页已渲染好启动数据：放行面板显示并补上积压的唤起（见 `panel::frontend_ready`）。
#[tauri::command]
pub fn frontend_ready(app: AppHandle) {
    crate::panel::frontend_ready(&app);
}

/// 前端在对话框打开 / 全部关闭时同步；只写原子变量，同步命令即可。`open`：设置、确认框或片段对话框开着
/// （快捷键不隐藏面板，M04 规则 3）；`keep`：片段对话框开着或正在选文件夹（失焦也不隐藏）。
///
/// 只在 `keep` true→false 的转变时补一次 `hide_if_unfocused`：片段对话框在用户切走之后才关、选文件夹的窗口关掉时
/// 面板已失焦，当时的失焦被忽略，这里补隐藏，免得面板浮在别的应用上。原本就是 false 时（前端启动时的同步）
/// 不隐藏，否则首次运行时可见但未取得焦点的引导面板会被藏起来。
#[tauri::command]
pub fn set_dialog_open(app: AppHandle, open: bool, keep: bool) {
    let state = app.state::<AppState>();
    state.dialog_open.store(open, Ordering::SeqCst);
    if keep {
        state.blur_keeps.store(true, Ordering::SeqCst);
    } else if state.blur_keeps.swap(false, Ordering::SeqCst) {
        crate::panel::hide_if_unfocused(&app);
    }
}

/// 前端进出“片段快捷键带进的片段分类”时同步（见 `AppState::snip_by_hotkey`，M25 规则 13）；只写原子变量。
#[tauri::command]
pub fn set_snip_by_hotkey(app: AppHandle, on: bool) {
    app.state::<AppState>()
        .snip_by_hotkey
        .store(on, Ordering::SeqCst);
}

/// 请求系统辅助功能授权对话框并打开系统设置的辅助功能页（已授权或非 macOS 无操作）。AppKit 调用切到主线程。
#[tauri::command(async)]
pub fn request_accessibility(app: AppHandle) -> Result<(), AppError> {
    app.run_on_main_thread(xpaste_platform::request_accessibility)?;
    Ok(())
}

/// 是否已获得粘贴所需的辅助功能权限（Windows 恒为 true）。
/// 有权限时顺带重新配置自动展开的打字监听（`expand::configure`）：设置页、引导页查权限时调到它，
/// 用户刚授权就能补装上，不用重启（M25 规则 14）。没变化时 configure 只读一次设置和关键词就返回。
#[tauri::command(async)]
pub fn accessibility_granted(app: AppHandle) -> Result<bool, AppError> {
    let ok = xpaste_platform::can_paste(None) == xpaste_platform::PasteBlock::None;
    if ok {
        crate::expand::configure(&app);
        // 片段快捷键是连按两下修饰键时补装监听（M25 规则 13）
        let key = app.state::<AppState>().settings().snippet_hotkey.clone();
        crate::hotkey::sync_double_tap(&app, &key);
    }
    Ok(ok)
}

/// 请求屏幕录制授权并打开系统设置的对应页（已授权或非 macOS 无操作）。理由与线程要求同 `request_accessibility`。
#[tauri::command(async)]
pub fn request_screen_capture(app: AppHandle) -> Result<(), AppError> {
    app.run_on_main_thread(xpaste_platform::request_screen_capture)?;
    Ok(())
}

/// 是否已有截图所需的屏幕录制权限（Windows 恒为 true）。
#[tauri::command(async)]
pub fn screen_capture_granted() -> Result<bool, AppError> {
    Ok(xpaste_platform::screen_capture_granted())
}

/// 划词卡片“去设置”：唤起面板并打开设置的 `tab` 标签（如 `translate`，M26 规则 19）。同托盘“设置…”，在主线程上跑。
#[tauri::command]
pub fn open_panel_settings(app: AppHandle, tab: Option<String>) {
    crate::panel::show(&app, None, crate::panel::Trigger::Tray);
    crate::events::emit(&app, crate::events::OPEN_SETTINGS, tab);
}

/// 只认小写 http/https 前缀（与 detect 的链接判定一致）。
pub fn url_is_openable(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// 用系统默认浏览器打开链接。
#[tauri::command(async)]
pub fn open_url(app: AppHandle, url: String) -> Result<(), AppError> {
    if !url_is_openable(&url) {
        return Err(AppError::Invalid("只能打开 http/https 链接".into()));
    }
    app.opener().open_url(url, None::<&str>)?;
    Ok(())
}

/// 在访达 / 资源管理器中显示文件。
#[tauri::command(async)]
pub fn reveal_file(app: AppHandle, path: String) -> Result<(), AppError> {
    if !std::path::Path::new(&path).exists() {
        return Err(AppError::FileMissing);
    }
    app.opener().reveal_item_in_dir(path)?;
    Ok(())
}

/// 导出日志到“下载”并选中，返回文件名（M15“日志”）。
#[tauri::command(async)]
pub fn export_logs(app: AppHandle) -> Result<String, AppError> {
    crate::diag::export(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_urls_are_openable() {
        assert!(url_is_openable("https://example.com/a?b=c"));
        assert!(url_is_openable("http://localhost:1420"));
        assert!(!url_is_openable("javascript:alert(1)"));
        assert!(!url_is_openable("file:///etc/passwd"));
        assert!(!url_is_openable("HTTPS://x")); // 规格里链接判定区分大小写前缀，与 detect 一致
    }
}
