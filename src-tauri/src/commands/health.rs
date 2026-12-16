//! 健康管家（M30）的命令：浮层按钮、页面就绪、芽拖完松手。

use tauri::AppHandle;

use crate::health::Action;

#[tauri::command]
pub fn health_action(app: AppHandle, action: Action) {
    crate::health::act(&app, action);
}

/// 页面就绪后要一次当前载荷
#[tauri::command]
pub fn health_ready(app: AppHandle) {
    crate::health::ready(&app);
}

/// 拖完松手：写进 health.json，不重发载荷
#[tauri::command]
pub fn health_sprout_x(app: AppHandle, x: f64) {
    crate::health::set_sprout_x(&app, x);
}
