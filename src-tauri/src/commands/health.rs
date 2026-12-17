//! 健康管家（M35 规则 7、12、15）的命令：浮层按钮、页面就绪、芽拖完松手、能点的地方、设置里的样式预览。

use tauri::AppHandle;

use crate::health::Action;
use crate::health_window::PreviewKind;

#[tauri::command]
pub fn health_action(app: AppHandle, action: Action) {
    crate::health::act(&app, action);
    crate::health_window::hand_back(&app);
}

/// 页面就绪后要一次当前载荷
#[tauri::command]
pub fn health_ready(app: AppHandle) {
    crate::health::ready(&app);
    crate::health_window::replay_preview(&app);
    crate::health_window::replay_shown(&app);
}

/// 拖完松手：写进 health.json，不重发载荷。按钮与拖芽之后浮层交还键盘（M35 规则 12）
#[tauri::command]
pub fn health_sprout_x(app: AppHandle, x: f64) {
    crate::health::set_sprout_x(&app, x);
    crate::health_window::hand_back(&app);
}

/// 页面报能点的地方（牌子、水洼、芽、水珠）：`[x, y, w, h]`，窗口内逻辑像素；变了才报
#[tauri::command]
pub fn health_hit_rects(rects: Vec<[f64; 4]>) {
    crate::health_window::set_hits(rects);
}

/// 设置里点“预览”（设计 4.7）：在设置所在的屏上把这个样式压缩着演一遍；不改真实计时和杯数，总开关关着也能预览
#[tauri::command]
pub fn health_preview(app: AppHandle, kind: PreviewKind, style: String) {
    crate::health_window::preview(&app, kind, style);
}

/// 页面演完（点了牌子上的按钮或满 15 秒）：按真实视图显示或收起
#[tauri::command]
pub fn health_preview_end(app: AppHandle) {
    crate::health_window::preview_end(&app);
}
