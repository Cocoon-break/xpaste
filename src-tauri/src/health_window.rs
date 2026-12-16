//! 健康管家浮层窗口（M30）。
pub const LABEL: &str = "health";

/// 浮层窗口的显隐与摆放，Task 5 填。约定：不能阻塞主线程（只用 `panel::on_main` 投递），也不能取 health 的 STATE 锁。
pub fn sync(_app: &tauri::AppHandle, _view: &xpaste_core::health::View) {}
