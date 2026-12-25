use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, WebviewWindow};

use crate::error::AppError;
use crate::{rec, shot};

fn index_of(window: &WebviewWindow) -> Result<usize, AppError> {
    shot::overlay_index(window.label()).ok_or_else(|| AppError::Invalid("不是截图遮罩".into()))
}

/// 网页底图只取一次完整 RGBA；尺寸由 shot-begin 提供。
#[tauri::command(async)]
pub fn shot_frame(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
) -> Result<Response, AppError> {
    let i = index_of(&window)?;
    let bytes = shot::session(&app)
        .take_frame(generation, i)
        .ok_or_else(|| AppError::Invalid("截图已结束".into()))?;
    Ok(Response::new(bytes))
}

/// 原生底图仅按需读取本屏选区，物理像素坐标；缩小在传输前完成。
#[tauri::command]
pub async fn shot_pixels(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
    rect: [u32; 4],
    size: [u32; 2],
) -> Result<Response, AppError> {
    let i = index_of(&window)?;
    tauri::async_runtime::spawn_blocking(move || shot::read_pixels(&app, generation, i, rect, size))
        .await
        .ok()
        .flatten()
        .map(Response::new)
        .ok_or_else(|| AppError::Invalid("截图已结束或选区无效".into()))
}

/// 调用方遮罩本次截图的 `shot-begin` 载荷；没有进行中的截图或这块屏已上屏时为 `null`。
/// 推送的 `shot-begin` 可能早于前端注册好监听（刚建的遮罩），所以前端在 `await listen('shot-begin')`
/// 之后调一次，两路先到者生效。后端先存载荷再推送，监听注册之后再拉就不会两头落空。
#[tauri::command]
pub fn shot_begin_payload(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<shot::BeginPayload>, AppError> {
    Ok(shot::session(&app).payload(index_of(&window)?))
}

/// 遮罩已能框选，可以上屏。`generation` 取自 `shot-begin` 载荷；不是当前这次截图时忽略。
#[tauri::command]
pub fn shot_ready(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
) -> Result<bool, AppError> {
    Ok(shot::ready(&app, generation, index_of(&window)?))
}

#[tauri::command]
pub fn shot_dismiss(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
) -> Result<(), AppError> {
    let i = index_of(&window)?;
    #[cfg(target_os = "macos")]
    shot::dismiss(&app, generation, i);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, generation, i);
    Ok(())
}

/// 文字标注开始（`true`）/ 结束（`false`）输入：输入期间降低遮罩层级，让输入法候选窗露出来（M23 规则 6）。
#[tauri::command]
pub fn shot_typing(app: AppHandle, window: WebviewWindow, typing: bool) -> Result<(), AppError> {
    shot::typing(&app, index_of(&window)?, typing);
    Ok(())
}

/// 遮罩页心跳：已上屏的遮罩每秒调一次，后端 3 s 收不到就撤下遮罩（M23 规则 1）。
/// 返回这次截图是否仍在进行；`false` 时前端放掉像素、停止心跳。
/// 不走主线程：只量页面是否还活着。
#[tauri::command(async)]
pub fn shot_alive(app: AppHandle, generation: u64) -> bool {
    shot::alive(&app, generation)
}

/// 设置或确认框开着时按了截图、录屏或改字快捷键、焦点不在快捷键录制框里：面板转回来开始（M15 交互规则 3、4）。
#[tauri::command]
pub fn overlay_begin(app: AppHandle, mode: shot::Mode) {
    shot::begin(&app, mode);
}

/// 框选改字的“用刚复制的图”卡片，没有为 `null`。
#[tauri::command(async)]
pub fn shot_edit_card(app: AppHandle, generation: u64) -> Option<shot::Clip> {
    shot::edit_card(&app, generation)
}

/// 框选改字时的“用刚复制的图”：结束这次截图，带着那条记录的原图打开改字窗口。
#[tauri::command(async)]
pub fn shot_edit_clip(app: AppHandle, generation: u64) -> Result<(), AppError> {
    shot::edit_clip(&app, generation)
}

/// 退出截图：Esc / 右键，或提示条显示完后。隐藏全部遮罩、释放冻结图、撤销鼠标穿透。
/// `generation` 取自 `shot-begin` 载荷；不是当前这次截图时忽略（上一次截图迟到的退出不能结束新的一次）。
#[tauri::command]
pub fn shot_cancel(app: AppHandle, generation: u64) {
    shot::end_if_current(&app, generation);
}

/// 遮罩合成好的 PNG（请求体原始字节）。请求头：`x-action`（copy / save / ocr / pin / translate / edit）、
/// `x-index`（显示器序号，须与调用方遮罩一致）、`x-rect`（`x,y,w,h`，显示器内逻辑像素，贴图、改字用）。
/// 成功后遮罩进入提示条模式（鼠标穿透、键盘已还给原应用），前端显示提示条后调 `shot_cancel`；改字例外，后端直接结束这次截图。
#[tauri::command]
pub async fn shot_finish(
    app: AppHandle,
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<shot::ShotOutcome, AppError> {
    let invalid = |m: &str| AppError::Invalid(m.into());
    let header = |k| request.headers().get(k).and_then(|v| v.to_str().ok());
    let generation = header("x-generation")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| invalid("截图已结束"))?;
    let action = header("x-action")
        .and_then(shot::parse_action)
        .ok_or_else(|| invalid("未知的截图动作"))?;
    // 显示器序号以调用方遮罩为准，请求头只做核对
    let index = index_of(&window)?;
    if header("x-index").is_some_and(|v| v.parse() != Ok(index)) {
        return Err(invalid("显示器序号与遮罩不符"));
    }
    let rect = header("x-rect").and_then(shot::parse_rect);
    let InvokeBody::Raw(png) = request.body() else {
        return Err(invalid("请求体应为 PNG 字节"));
    };
    let png = png.clone();
    let label = window.label().to_string();
    // 编码、写文件、识别文字、等翻译都是阻塞调用
    tauri::async_runtime::spawn_blocking(move || {
        shot::finish(&app, action, generation, index, &label, rect, png)
    })
    .await
    .map_err(|_| invalid("截图处理中断"))?
}

/// 找码时选区图的长边上限（像素）。前端已按这个尺寸缩好再发，这里兜底，大图不按原尺寸解码（M23 规则 14）。
const QR_MAX_SIDE: u32 = 1600;

/// 选区 PNG 的体积上限：超过的不解码（M23 规则 15）。
fn qr_body_ok(len: usize) -> bool {
    len <= 40 * 1024 * 1024
}

/// 选区里的二维码（M22、M23 规则 15）：请求体是选区 PNG，返回按识别顺序的码；截图已结束、
/// 体积超限或解码失败时返回空数组，不报错（只是不显示提示条）。日志不记内容。
#[tauri::command]
pub async fn shot_qr(
    app: AppHandle,
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<Vec<xpaste_core::QrCode>, AppError> {
    index_of(&window)?;
    let InvokeBody::Raw(png) = request.body() else {
        return Err(AppError::Invalid("请求体应为 PNG 字节".into()));
    };
    if !qr_body_ok(png.len()) || !shot::session(&app).is_active() {
        return Ok(Vec::new());
    }
    let png = png.clone();
    let codes =
        tauri::async_runtime::spawn_blocking(move || xpaste_platform::detect_qr(&png, QR_MAX_SIDE))
            .await
            .map_err(|_| AppError::Invalid("二维码识别中断".into()))?;
    Ok(codes.unwrap_or_else(|e| {
        log::debug!("shot 选区找码失败：{e:?}");
        Vec::new()
    }))
}

/// 译文卡片“复制译文”（M26 规则 5）：写剪切板（进历史）后进入提示条模式；不是当前这次截图时报“截图已结束”。
#[tauri::command(async)]
pub fn shot_copy_text(app: AppHandle, generation: u64, text: String) -> Result<(), AppError> {
    shot::copy_text(&app, generation, &text)
}

/// 译文卡片“换用…”（M26 规则 16）：用本次截图识别出的原文按 `engine`（`system` / `openai`，
/// 为空按设置）重翻，增量发给调用方遮罩；不是当前这次截图时报“截图已结束”。
#[tauri::command]
pub async fn shot_translate_again(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
    engine: Option<String>,
    from: Option<String>,
    target: Option<String>,
) -> Result<shot::ShotOutcome, AppError> {
    let from = crate::commands::translate::parse_language(from)?;
    let target = crate::commands::translate::parse_language(target)?;
    let i = index_of(&window)?;
    let engine = crate::commands::translate::parse_engine(engine.as_deref())?;
    // 等翻译是阻塞调用（block_on）
    tauri::async_runtime::spawn_blocking(move || {
        shot::translate_again(&app, generation, i, engine, from, target)
    })
    .await
    .map_err(|_| AppError::Invalid("截图处理中断".into()))?
}

/// 倒计时结束，开始录屏（M24）。`generation` 与 `index` 取自 `shot-begin` 载荷：只接受当前这一次截图、
/// 由该序号遮罩发起的调用。`rect` 为该屏内逻辑像素；两个声音开关与设置不同时写回设置。
#[tauri::command]
pub async fn rec_start(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
    index: usize,
    rect: shot::LRect,
    system_audio: bool,
    microphone: bool,
) -> Result<(), AppError> {
    if index_of(&window)? != index {
        return Err(AppError::Invalid("显示器序号与遮罩不符".into()));
    }
    // 取屏幕、申请麦克风权限、开始录制都是阻塞调用
    tauri::async_runtime::spawn_blocking(move || {
        rec::start(&app, generation, index, rect, system_audio, microphone)
    })
    .await
    .map_err(|_| AppError::Invalid("录屏开始中断".into()))?
}

/// 录屏边框页注册好监听后拉一次当前位置（刚建的窗口可能错过推送）；不在录制、长截图时为 `null`。
#[tauri::command]
pub fn rec_frame(app: AppHandle) -> Option<shot::LRect> {
    rec::frame_rect(&app).or_else(crate::longshot::frame_rect)
}

/// 长截图拼接结果的预览：宽 `width`、最多高 `height`（物理像素），响应体为小端宽高各四字节和 RGBA
/// （前 8 字节宽、高，其后 RGBA）。不在长截图时报错。
#[tauri::command(async)]
pub fn long_preview(width: u32, height: u32) -> Result<Response, AppError> {
    crate::longshot::preview(width, height)
        .map(Response::new)
        .ok_or_else(|| AppError::Invalid("长截图已结束".into()))
}

/// 开始长截图（M23 规则 13）。`generation`、`index` 取自 `shot-begin` 载荷，`rect` 为该屏内逻辑像素。
/// 成功时后端已结束这次截图、隐藏遮罩。
#[tauri::command]
pub async fn shot_long_start(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
    index: usize,
    rect: shot::LRect,
) -> Result<(), AppError> {
    if index_of(&window)? != index {
        return Err(AppError::Invalid("显示器序号与遮罩不符".into()));
    }
    // 要等主线程显示边框
    tauri::async_runtime::spawn_blocking(move || {
        crate::longshot::start(&app, generation, index, rect)
    })
    .await
    .map_err(|_| AppError::Invalid("长截图开始中断".into()))?
}

/// 贴图右键菜单的“隐藏全部贴图”。
#[tauri::command]
pub fn pins_toggle(app: AppHandle) {
    shot::toggle_pins(&app);
}

/// 关闭调用方贴图（双击、Esc、右键“关闭”）。
#[tauri::command(async)]
pub fn pin_close(app: AppHandle, window: WebviewWindow) -> Result<(), AppError> {
    shot::pin_close(&app, &window)
}

/// 调用方贴图的原图写剪切板，进入历史。
#[tauri::command(async)]
pub fn pin_copy(app: AppHandle, window: WebviewWindow) -> Result<shot::ShotOutcome, AppError> {
    shot::pin_copy(&app, &window)
}

/// 保存调用方贴图的原图，规则同截图的保存。
#[tauri::command(async)]
pub fn pin_save(app: AppHandle, window: WebviewWindow) -> Result<shot::ShotOutcome, AppError> {
    shot::pin_save(&app, &window)
}

/// 调用方贴图换位置和尺寸（逻辑坐标）：滚轮缩放、恢复原始大小、拖出屏后拉回。
/// 返回尺寸实际乘上的系数（≤ 1，超过窗口尺寸上限时小于 1）。
#[tauri::command]
pub fn pin_set_bounds(
    window: WebviewWindow,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> Result<f64, AppError> {
    shot::pin_set_bounds(&window, x, y, w, h)
}

/// 贴图透明度（0.2–1），记下来供保存贴图用；窗口的视觉透明由页面做。
#[tauri::command]
pub fn pin_set_opacity(window: WebviewWindow, alpha: f64) -> Result<(), AppError> {
    shot::pin_set_opacity(&window, alpha)
}

/// 鼠标主键是否按着：贴图被系统拖动时，松开后才把拖出屏的拉回来。
#[tauri::command]
pub fn pin_button_down() -> bool {
    xpaste_platform::mouse_button_down()
}

#[cfg(test)]
mod tests {
    use super::qr_body_ok;

    #[test]
    fn qr_png_limit_rejects_oversized_body() {
        assert!(!qr_body_ok(41 * 1024 * 1024));
        assert!(qr_body_ok(1024 * 1024));
    }
}

/// 历史里的图片记录钉到屏幕上（M23 规则 9、M13）：先收起面板再上屏，计一次使用。
/// 记录已删除、不是图片或原文件不在时报错，面板不收起。
#[tauri::command(async)]
pub fn pin_record(
    app: AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    id: i64,
) -> Result<(), AppError> {
    let src = crate::commands::records::live_image(&state, id)?;
    // 先按面板所在屏算好位置，再收起面板、上屏
    shot::pin_record_image(&app, &src, || crate::panel::hide(&app))?;
    let move_to_top = state.settings().move_to_top;
    state
        .store()
        .bump_use(id, move_to_top, crate::clock::now_ms())?;
    crate::events::emit_summary(&app, crate::events::RECORD_UPDATED, id);
    log::info!("钉图 id={id}");
    Ok(())
}
