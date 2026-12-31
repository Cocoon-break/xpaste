use std::collections::HashSet;
use std::sync::atomic::Ordering;
#[cfg(target_os = "macos")]
use std::sync::mpsc;
use std::sync::{LazyLock, Mutex, PoisonError};
#[cfg(target_os = "macos")]
use std::time::Duration;

use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use xpaste_core::collage::{self, CollageOpts, MAX_PIXELS, MAX_SIDE, Plan};
use xpaste_core::expand::{Filled, fill, has_placeholder};
use xpaste_core::{
    Flavor, ImageInfo, Kind, RecordDetail, SearchHit, SnippetMeta, ocr_state, snippet_keyword,
    snippet_name, text_flavor,
};
use xpaste_platform::{PasteBlock, PlatformError};

use crate::clock::now_ms;
use crate::enrich::Job;
use crate::error::AppError;
use crate::events::{RECORD_ADDED, RECORD_UPDATED, emit_removed, emit_summary};
use crate::state::AppState;

/// 图片文件引用（不是位图）与视频的预览：只授权这一个源文件给 asset 协议（设计 9.5）。
#[tauri::command(async)]
pub fn get_record(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<Option<RecordDetail>, AppError> {
    let Some(mut d) = state.store().detail(id)?.map(crate::assets::detail_dto) else {
        return Ok(None);
    };
    if d.image.is_none()
        && let Some(f) = crate::assets::preview_image_file(d.summary.kind, &d.files)
    {
        let path = std::path::Path::new(&f.path);
        app.asset_protocol_scope().allow_file(path)?;
        // 补全线程只给位图写尺寸，文件引用读文件头（按 EXIF 方向摆正）；HEIC 等读不出时为 0
        let (w, h) = xpaste_core::orient::oriented_dimensions(path).unwrap_or((0, 0));
        d.image = Some(ImageInfo {
            src: crate::assets::asset_url(path),
            w,
            h,
        });
    }
    // 视频同理：只授权该视频源文件，供详情 <video> 播放
    if d.video.as_ref().is_some_and(|v| v.src.is_some()) {
        app.asset_protocol_scope()
            .allow_file(std::path::Path::new(&d.files[0].path))?;
    }
    // 每个 id 每次运行最多补跑一次：AVFoundation 读不了的格式不会写 meta，否则每次选中都会重排
    static BACKFILLED: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Default::default);
    if needs_video_backfill(&d)
        && BACKFILLED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id)
    {
        let path = d.files[0].path.clone().into();
        if state.enrich.send(Job::Video { id, path }).is_err() {
            log::warn!("补全线程已退出");
        }
    }
    Ok(Some(d))
}

/// 阶段 7 之前采集或去重命中的视频没有补全过：源文件还在、还没有时长（`meta.duration`）时补跑。
fn needs_video_backfill(d: &RecordDetail) -> bool {
    d.summary.kind == Kind::Video
        && d.summary.duration_sec.is_none()
        && d.files.first().is_some_and(|f| f.exists)
}

#[tauri::command(async)]
pub fn search(state: State<'_, AppState>, q: String) -> Result<Vec<SearchHit>, AppError> {
    let options = xpaste_core::SearchOptions::from(&*state.settings());
    Ok(state.store().search_with_options(&q, options)?)
}

/// 来源筛选的建议（M29 规则 1）：`names` 里对得上输入的应用名，顺序不变。
/// 应用名由前端从已加载的记录里给，这里只做名字、拼音与首字母的比对。
#[tauri::command]
pub fn match_apps(state: State<'_, AppState>, q: String, names: Vec<String>) -> Vec<String> {
    let options = xpaste_core::SearchOptions::from(&*state.settings());
    names
        .into_iter()
        .filter(|n| options.name_matches(n, &q))
        .collect()
}

#[tauri::command(async)]
pub fn set_favorite(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    on: bool,
) -> Result<(), AppError> {
    state.store().set_favorite(id, on)?;
    emit_summary(&app, RECORD_UPDATED, id);
    Ok(())
}

/// 软删除，5 秒内可撤销，之后彻底删除。
#[tauri::command(async)]
pub fn delete(app: AppHandle, state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), AppError> {
    let now = now_ms();
    state.store().soft_delete(&ids, now)?;
    crate::housekeeping::schedule_purge(&app, &ids, now);
    emit_removed(&app, &ids);
    crate::expand::refresh(&app);
    log::info!("删除 n={}", ids.len());
    Ok(())
}

/// 返回实际恢复的条数。
#[tauri::command(async)]
pub fn undo_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
) -> Result<u32, AppError> {
    let restored = state.store().undo_delete(&ids)?;
    for &id in &restored {
        emit_summary(&app, RECORD_ADDED, id);
    }
    crate::expand::refresh(&app);
    Ok(restored.len() as u32)
}

/// 前端传来的关键词与勾选；关键词的校验（空白、长度）在 `snippet_keyword`，唯一性与“只有文字类能勾”在 store。
fn snippet_meta(keyword: Option<String>, auto_expand: bool) -> Result<SnippetMeta, AppError> {
    let keyword = match keyword {
        Some(k) => snippet_keyword(&k)?,
        None => None,
    };
    Ok(SnippetMeta {
        keyword,
        auto_expand,
    })
}

/// 把历史记录存为片段（M25 规则 10）。
#[tauri::command(async)]
pub fn save_snippet(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    name: String,
    keyword: Option<String>,
    auto_expand: bool,
) -> Result<i64, AppError> {
    let name = snippet_name(&name)?;
    let meta = snippet_meta(keyword, auto_expand)?;
    let (saved, kind, first_path) = {
        let mut store = state.store();
        let saved = store.save_snippet(id, &name, &meta, now_ms())?;
        let d = store.detail(saved.id)?;
        let kind = d.as_ref().map_or(Kind::Text, |d| d.summary.kind);
        let first = d.and_then(|d| d.files.first().map(|f| std::path::PathBuf::from(&f.path)));
        (saved, kind, first)
    };
    emit_summary(&app, RECORD_ADDED, saved.id);
    crate::expand::refresh(&app);
    if saved.needs_thumb {
        crate::clipboard::enqueue_followups(&app, saved.id, kind, first_path, false);
    }
    if saved.needs_ocr {
        state.ocr.push_front(saved.id);
    }
    log::info!("片段 存入 id={} 源={id} kind={kind:?}", saved.id);
    Ok(saved.id)
}

#[tauri::command(async)]
pub fn create_snippet(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    text: String,
    keyword: Option<String>,
    auto_expand: bool,
) -> Result<i64, AppError> {
    let name = snippet_name(&name)?;
    let meta = snippet_meta(keyword, auto_expand)?;
    let (id, kind) = {
        let mut store = state.store();
        let id = store.create_snippet(&name, &text, &meta, now_ms())?;
        (id, store.summary(id)?.map(|s| s.kind))
    };
    emit_summary(&app, RECORD_ADDED, id);
    crate::expand::refresh(&app);
    log::info!("片段 新建 id={id} kind={kind:?} bytes={}", text.len());
    Ok(id)
}

#[tauri::command(async)]
pub fn update_snippet(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    name: String,
    text: Option<String>,
    keyword: Option<String>,
    auto_expand: bool,
) -> Result<(), AppError> {
    let name = snippet_name(&name)?;
    let meta = snippet_meta(keyword, auto_expand)?;
    let (old, kind) = {
        let mut store = state.store();
        let old = store.summary(id)?;
        store.update_snippet(id, &name, text.as_deref(), &meta)?;
        (old, store.summary(id)?.map(|s| s.kind))
    };
    emit_summary(&app, RECORD_UPDATED, id);
    crate::expand::refresh(&app);
    // 排查“片段消失”：内容整个换掉（bytes > 0）同时改名、改关键词，就是把这个片段改成了另一个
    log::info!(
        "片段 修改 id={id} kind={kind:?} bytes={} 原bytes={} 改名={} 改关键词={}",
        text.as_ref().map_or(0, String::len),
        old.as_ref().map_or(0, |o| o.size),
        old.as_ref().is_some_and(|o| o.title != name),
        old.as_ref()
            .is_some_and(|o| o.snippet_keyword != meta.keyword)
    );
    Ok(())
}

/// 清空可清理的历史记录，返回删除条数。
#[tauri::command(async)]
pub fn clear_history(app: AppHandle, state: State<'_, AppState>) -> Result<u32, AppError> {
    let ids = state.store().clear_history()?;
    emit_removed(&app, &ids);
    Ok(ids.len() as u32)
}

#[tauri::command(async)]
pub fn count_clearable(state: State<'_, AppState>) -> Result<u32, AppError> {
    Ok(state.store().count_clearable()?)
}

/// 有过结果的图片重新识别前不置回待识别，失败或未读到文字时保留原文、译文与索引。
#[tauri::command(async)]
pub fn reocr(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<bool, AppError> {
    let _guard = state.ocr.try_reocr(id).ok_or_else(|| {
        AppError::Invalid(
            crate::locale::text(
                "这条记录正在识别中",
                "Recognition is already in progress for this record.",
            )
            .into(),
        )
    })?;
    let prior = state.store().ocr_state(id)?;
    if matches!(prior, Some(ocr_state::TEXT | ocr_state::EMPTY)) {
        let preference = state.settings().ocr_language.clone();
        let languages = xpaste_platform::OcrLanguages::new(&preference);
        let (status, text, _) =
            crate::ocr::recognize(&state, id, &languages, crate::ocr::Scan::Replace);
        let changed = if status == ocr_state::TEXT {
            state.store().set_ocr_result(id, status, text.as_deref())?
        } else {
            None
        };
        let Some(changed) = changed else {
            return Err(AppError::Invalid(
                crate::locale::text(
                    "未识别到新文字，已保留原结果",
                    "No new text found. The previous result was kept.",
                )
                .into(),
            ));
        };
        if changed {
            emit_summary(&app, RECORD_UPDATED, id);
        }
        return Ok(changed);
    }
    let reset = {
        let store = state.store();
        matches!(
            store.ocr_state(id)?,
            Some(ocr_state::FAILED | ocr_state::SKIPPED | ocr_state::UNSUPPORTED)
        ) && store.set_ocr(id, ocr_state::PENDING, None)?
    };
    if reset {
        emit_summary(&app, RECORD_UPDATED, id);
        state.ocr.push_front(id);
    }
    Ok(false)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrProgress {
    pub done: u32,
    pub total: u32,
    pub supported: bool,
}

#[tauri::command(async)]
pub fn ocr_progress(state: State<'_, AppState>) -> Result<OcrProgress, AppError> {
    let (done, total) = state.store().ocr_progress()?;
    Ok(OcrProgress {
        done,
        total,
        supported: state.ocr.supported,
    })
}

#[derive(Debug, Serialize)]
#[serde(tag = "result", rename_all = "camelCase")]
pub enum CopyResult {
    Copied,
    CopiedOnly { reason: &'static str },
    Pasted,
}

/// 写回记录的原始 flavor；`paste` 时能模拟粘贴就隐藏面板并粘贴到上一个应用，
/// 否则只复制并说明原因。返回 `CopiedOnly` 时面板必须可见，用户才能看到降级提示（设计 8.5）。
#[tauri::command(async)]
pub async fn copy(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    paste: bool,
    plain: bool,
) -> Result<CopyResult, AppError> {
    // 纯文本能由正文生成时不必读原有 flavor（长富文本的 RTF / HTML 可能有几 MB）
    let plain = if plain {
        let store = state.store();
        let kind = store.live_summary(id)?.map(|s| s.kind);
        kind.and_then(|k| plain_flavors(k, store.text(id).ok().flatten()))
    } else {
        None
    };
    // 含占位符的片段按纯文本替换后粘贴（M25 规则 15）
    let filled = snippet_fill(&state, id)?;
    let flavors = match (&filled, plain) {
        (Some(f), _) => vec![text_flavor(&f.text)],
        (None, Some(f)) => f,
        (None, None) => precheck(&state, id)?,
    };
    let cursor_back = filled.as_ref().map_or(0, |f| f.cursor_back);
    write_with(&app, &state, &flavors, &[id], paste, true, cursor_back).await
}

/// macOS 粘贴后等目标应用吃完粘贴，再到主线程发 ← 键。
#[cfg(target_os = "macos")]
fn move_cursor_back(
    app: &AppHandle,
    n: usize,
    target: isize,
    seq: u64,
    focus: xpaste_platform::CursorFocus,
) {
    std::thread::sleep(Duration::from_millis(50));
    let (tx, rx) = mpsc::channel();
    let sent = app.run_on_main_thread(move || {
        if target == 0
            || !focus.still_focused()
            || xpaste_platform::current_paste_window() != Some(target)
            || xpaste_platform::change_count() != seq
            || xpaste_platform::secure_input_on()
            || xpaste_platform::can_paste(Some(target)) != PasteBlock::None
        {
            let _ = tx.send(Ok(()));
            return;
        }
        let _ = tx.send(xpaste_platform::send_left(n));
    });
    match sent.map_err(|e| e.to_string()).and_then(|()| {
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }) {
        Ok(()) => {}
        Err(e) => log::warn!("移动光标失败 n={n}：{e}"),
    }
}

/// 本地时间的 `YYYY-MM-DD` 与 `HH:mm`（`{date}`、`{time}`）。
pub fn now_date_time(state: &AppState) -> (String, String) {
    let system = state.settings().snippet_date_format == "system";
    snippet_date_time(chrono::Local::now(), system)
}

fn snippet_date_time(now: chrono::DateTime<chrono::Local>, system: bool) -> (String, String) {
    #[cfg(all(feature = "mas", target_os = "macos"))]
    if system {
        return xpaste_platform::local_date_time(now.timestamp() as f64);
    }
    #[cfg(not(all(feature = "mas", target_os = "macos")))]
    let _ = system;
    (
        now.format("%Y-%m-%d").to_string(),
        now.format("%H:%M").to_string(),
    )
}

/// 文字类片段且含占位符时替换占位符（M25 规则 15），`{clipboard}` 取当前剪切板文字（敏感内容换成空）；否则 None，走原来的流程。
fn snippet_fill(state: &AppState, id: i64) -> Result<Option<Filled>, AppError> {
    let text = state.store().snippet_text(id)?;
    let Some(text) = text.filter(|t| has_placeholder(t)) else {
        return Ok(None);
    };
    // 密码管理器标记的敏感内容不填（只读标记、不读内容，text 为空）
    let clip = if text.contains("{clipboard}") {
        xpaste_platform::read_snapshot(true)
            .ok()
            .flatten()
            .and_then(|s| s.text)
    } else {
        None
    };
    let (date, time) = now_date_time(state);
    Ok(Some(fill(&text, clip.as_deref(), &date, &time)))
}

/// 合并粘贴（M09 规则 8）：把几条文字按给的顺序用换行连成一段，作为纯文本写回并粘贴一次；每条的使用次数各 +1。
#[tauri::command(async)]
pub async fn copy_merged(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    paste: bool,
) -> Result<CopyResult, AppError> {
    let text = merged_text(&state, &ids)?;
    write_then_paste(&app, &state, &[text_flavor(&text)], &ids, paste).await
}

/// 几条文本、代码、链接记录的正文按顺序以换行连接；少于 2 条、有图片 / 文件 / 不存在的记录时报错。
fn merged_text(state: &AppState, ids: &[i64]) -> Result<String, AppError> {
    if ids.len() < 2 {
        return Err(AppError::Invalid("至少选两条才能合并粘贴".into()));
    }
    let mut parts = Vec::with_capacity(ids.len());
    for &id in ids {
        let kind = live_kind(state, id)?;
        if !matches!(kind, Kind::Text | Kind::Code | Kind::Link) {
            return Err(AppError::Invalid(
                "选中的里有图片或文件，不能合并粘贴".into(),
            ));
        }
        // 片段先替换占位符，`{cursor}` 删掉、不移光标（M25 规则 15）
        parts.push(match snippet_fill(state, id)? {
            Some(f) => f.text,
            None => state.store().text(id)?.ok_or_else(gone)?,
        });
    }
    Ok(parts.join("\n"))
}

fn gone() -> AppError {
    AppError::Invalid("选中的记录有的已被删除，请重新选择".into())
}

fn live_kind(state: &AppState, id: i64) -> Result<Kind, AppError> {
    Ok(state.store().live_summary(id)?.ok_or_else(gone)?.kind)
}

/// 单条图片记录的图片文件（M09 规则 8）：位图取 `images/<id>.png`，文件引用取第一个存在的图片文件。
/// 不是图片记录报“不能拼接图片”，没有可用文件报 `FileMissing`。
pub(crate) fn live_image(state: &AppState, id: i64) -> Result<PathBuf, AppError> {
    if live_kind(state, id)? != Kind::Image {
        return Err(AppError::Invalid(
            "选中的里有文本或文件，不能拼接图片".into(),
        ));
    }
    let bitmap = state.data_dir.join("images").join(format!("{id}.png"));
    if bitmap.exists() {
        return Ok(bitmap);
    }
    let detail = state.store().detail(id)?.ok_or_else(gone)?;
    detail
        .files
        .into_iter()
        .filter(|f| f.exists)
        .map(|f| PathBuf::from(f.path))
        .find(|p| xpaste_core::detect::is_image_file(p))
        .ok_or(AppError::FileMissing)
}

/// 拼接要用的图片路径：至少 2 条，每条都是仍可用的图片记录。
fn live_images(state: &AppState, ids: &[i64]) -> Result<Vec<PathBuf>, AppError> {
    if ids.len() < 2 {
        return Err(AppError::Invalid("至少选两张图片才能拼接".into()));
    }
    ids.iter().map(|&id| live_image(state, id)).collect()
}

/// 读各图尺寸（只读文件头，不解码；按 EXIF 方向摆正，同预览）并排版；有边长为 0 的图报损坏，超出上限报太大。
fn collage_layout(
    state: &AppState,
    ids: &[i64],
    opts: &CollageOpts,
) -> Result<(Vec<PathBuf>, Plan), AppError> {
    if !opts.valid() {
        return Err(AppError::Invalid("拼接参数不对".into()));
    }
    let paths = live_images(state, ids)?;
    let sizes = paths
        .iter()
        .map(|p| {
            xpaste_core::orient::oriented_dimensions(p)
                .filter(|&(w, h)| w > 0 && h > 0)
                .ok_or_else(|| AppError::Invalid("有图片已损坏，读不出尺寸".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let plan = collage::layout(&sizes, opts);
    if too_large(&plan) {
        return Err(too_large_error());
    }
    Ok((paths, plan))
}

fn too_large(p: &Plan) -> bool {
    p.w > MAX_SIDE || p.h > MAX_SIDE || p.w as u64 * p.h as u64 > MAX_PIXELS
}

fn too_large_error() -> AppError {
    AppError::Invalid("拼出来太大（超过 4800 万像素），少选几张或改成原大小".into())
}

/// 拼接预览：只返回排版（总尺寸与各图位置），不解码图片。
#[tauri::command(async)]
pub fn collage_plan(
    state: State<'_, AppState>,
    ids: Vec<i64>,
    opts: CollageOpts,
) -> Result<Plan, AppError> {
    collage_layout(&state, &ids, &opts).map(|(_, plan)| plan)
}

/// 拼接粘贴（M09 规则 8）：合成一张 PNG 写回剪切板，不标记为自身写入，监听器把它当新图片入库；
/// 各源记录使用次数 +1，之后与其他粘贴相同。
#[tauri::command(async)]
pub async fn collage_paste(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    opts: CollageOpts,
    paste: bool,
) -> Result<CopyResult, AppError> {
    let (paths, _) = collage_layout(&state, &ids, &opts)?;
    let png = tauri::async_runtime::spawn_blocking(move || compose_png(&paths, &opts))
        .await
        .map_err(|e| AppError::Invalid(format!("拼接任务失败：{e}")))??;
    log::info!("拼接 n={} bytes={}", ids.len(), png.len());
    write_with(
        &app,
        &state,
        &xpaste_platform::png_flavors(png),
        &ids,
        paste,
        false,
        0,
    )
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitPlan {
    pub w: u32,
    pub h: u32,
    pub bands: Vec<(u32, u32)>,
}

/// 解码并按 EXIF 方向摆正（同预览里看到的方向）。
fn open_rgba(path: &Path) -> Result<image::RgbaImage, AppError> {
    xpaste_core::orient::open_oriented(path)
        .map(|i| i.to_rgba8())
        .map_err(|_| AppError::Invalid("图片已损坏，读不出内容".into()))
}

/// 分割长图（M08）：找空白行，给预览用。不是长图报错。
#[tauri::command(async)]
pub async fn split_plan(state: State<'_, AppState>, id: i64) -> Result<SplitPlan, AppError> {
    let path = live_image(&state, id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let img = open_rgba(&path)?;
        let (w, h) = img.dimensions();
        if !xpaste_core::split::is_long(w, h) {
            return Err(AppError::Invalid("这张图不够长，不用分割".into()));
        }
        Ok(SplitPlan {
            w,
            h,
            bands: xpaste_core::split::blank_bands(&img),
        })
    })
    .await
    .map_err(|e| AppError::Invalid(format!("分割任务失败：{e}")))?
}

/// 按切口切成几张 PNG；`overlap` 只允许 0 或 40，切口为空或不合法报错。
fn split_pngs(path: &Path, cuts: &[u32], overlap: u32) -> Result<Vec<Vec<u8>>, AppError> {
    let bad = || AppError::Invalid("切口不对，请重新分割".into());
    if cuts.is_empty() || !matches!(overlap, 0 | 40) {
        return Err(bad());
    }
    let img = open_rgba(path)?;
    let ranges = xpaste_core::split::pieces(img.height(), cuts, overlap);
    if ranges.is_empty() {
        return Err(bad());
    }
    ranges
        .into_iter()
        .map(|(y0, y1)| {
            // crop_png 编码失败时也返回空
            Some(xpaste_core::split::crop_png(&img, y0, y1))
                .filter(|p| !p.is_empty())
                .ok_or_else(|| AppError::Invalid("编码 PNG 失败".into()))
        })
        .collect()
}

/// 分割粘贴：切好的几张写到这次粘贴自己的目录 `split/<id>-<毫秒>/<k>.png`，作为多个文件写剪切板（标记为自身写入，不进历史）。
/// 每次新目录：之前粘贴出去的文件可能还被别的应用引用或打开着（Windows 上打开着的文件写不进去），不覆盖它们；
/// `split/` 在启动时清空（M08 规则 6）。
#[tauri::command(async)]
pub async fn split_paste(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    cuts: Vec<u32>,
    overlap: u32,
    paste: bool,
) -> Result<CopyResult, AppError> {
    let path = live_image(&state, id)?;
    let parent = state.data_dir.join("split");
    let files = tauri::async_runtime::spawn_blocking(move || {
        let pngs = split_pngs(&path, &cuts, overlap)?;
        let dir = new_split_dir(&parent, id, now_ms())?;
        Ok::<_, AppError>(write_split_files(&dir, &pngs, |f, b| std::fs::write(f, b))?)
    })
    .await
    .map_err(|e| AppError::Invalid(format!("分割任务失败：{e}")))??;
    log::info!("分割 id={id} n={}", files.len());
    write_with(
        &app,
        &state,
        &xpaste_platform::files_flavors(&files),
        &[id],
        paste,
        true,
        0,
    )
    .await
}

/// 分割粘贴这次的目录 `parent/<id>-<毫秒>/`，同一毫秒撞上时加 `-2`、`-3`…：总是新建的空目录，
/// 不碰之前粘贴出去的文件（M08 规则 6）。
fn new_split_dir(parent: &Path, id: i64, ms: i64) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(parent)?;
    let mut k = 1;
    loop {
        let dir = parent.join(match k {
            1 => format!("{id}-{ms}"),
            _ => format!("{id}-{ms}-{k}"),
        });
        match std::fs::create_dir(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && k < 100 => k += 1,
            r => return r.map(|()| dir),
        }
    }
}

/// 切好的几张写成 `dir/<k>.png`；有一张写不进（磁盘满等）就删掉这次的整个目录，不留半套、不写剪切板。
/// `write` 注入以便单测。
fn write_split_files(
    dir: &Path,
    pngs: &[Vec<u8>],
    mut write: impl FnMut(&Path, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<Vec<PathBuf>> {
    pngs.iter()
        .enumerate()
        .map(|(i, png)| {
            let f = dir.join(format!("{}.png", i + 1));
            write(&f, png).map(|()| f)
        })
        .collect::<Result<Vec<_>, _>>()
        .inspect_err(|_| drop(std::fs::remove_dir_all(dir)))
}

/// 分割存图逐张写进 `dir`（`write` 给出写成的文件名，注入以便单测）；有一张写不进（文件夹不可写、磁盘满）
/// 就删掉这次已写的几张，不留半套，错误给用户看（M08 规则 6）。
fn save_split_files(
    dir: &Path,
    pngs: &[Vec<u8>],
    mut write: impl FnMut(usize, &[u8]) -> std::io::Result<String>,
) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for (i, png) in pngs.iter().enumerate() {
        match write(i + 1, png) {
            Ok(n) => names.push(n),
            Err(e) => {
                for n in &names {
                    drop(std::fs::remove_file(dir.join(n)));
                }
                return Err(e);
            }
        }
    }
    Ok(names)
}

/// 分割存图的文件名前缀上限（字节），后面还要接 `-k n.png`
const SPLIT_BASE_MAX: usize = 150;

/// 记录标题做分割存图的文件名前缀（M08 规则 6）：去掉扩展名，两端文件名里不能用的 `\ / : * ? " < > |` 换成 `_`、
/// 控制字符去掉，末尾的点和空格去掉（Windows 会悄悄去掉，名字就对不上了），第一段是 Windows 设备名
/// （CON、PRN、AUX、NUL、COM1–9、LPT1–9，不分大小写，带扩展名也算）时前面加 `_`，按字符截到 150 字节以内；
/// 什么都不剩时用“长图”。
fn split_base(title: &str) -> String {
    let clean: String = title
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let mut base = match clean.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 5 => stem.to_string(),
        _ => clean,
    };
    if base.len() > SPLIT_BASE_MAX {
        let mut end = SPLIT_BASE_MAX;
        while !base.is_char_boundary(end) {
            end -= 1;
        }
        base.truncate(end);
    }
    let base = base.trim_end_matches(['.', ' ']);
    if base.is_empty() {
        return "长图".into();
    }
    let first = base
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (first.len() == 4
            && (first.starts_with("COM") || first.starts_with("LPT"))
            && matches!(first.as_bytes()[3], b'1'..=b'9'));
    if device {
        format!("_{base}")
    } else {
        base.into()
    }
}

/// 分割存图：存到截图文件夹，返回文件名（不含目录）。
#[tauri::command(async)]
pub async fn split_save(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    cuts: Vec<u32>,
    overlap: u32,
) -> Result<Vec<String>, AppError> {
    let path = live_image(&state, id)?;
    let title = state.store().live_summary(id)?.ok_or_else(gone)?.title;
    let base = split_base(&title);
    let (dir, _) = crate::shot::shot_dir(&app)?;
    let names = tauri::async_runtime::spawn_blocking(move || {
        let pngs = split_pngs(&path, &cuts, overlap)?;
        Ok::<_, AppError>(save_split_files(&dir, &pngs, |k, png| {
            crate::shot::write_unique_named(&dir, &base, k, png)
        })?)
    })
    .await
    .map_err(|e| AppError::Invalid(format!("分割任务失败：{e}")))??;
    log::info!("分割 id={id} n={}", names.len());
    Ok(names)
}

fn compose_png(paths: &[PathBuf], opts: &CollageOpts) -> Result<Vec<u8>, AppError> {
    let open = |p: &Path| {
        xpaste_core::orient::open_oriented(p)
            .map(|i| i.to_rgba8())
            .map_err(|_| AppError::Invalid("有图片已损坏，读不出内容".into()))
    };
    let imgs = paths
        .iter()
        .map(|p| open(p))
        .collect::<Result<Vec<_>, _>>()?;
    let out = collage::compose(&imgs, opts).map_err(|_| too_large_error())?;
    log::info!("拼接 n={} {}x{}", imgs.len(), out.width(), out.height());
    let mut png = Vec::new();
    out.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| AppError::Invalid(format!("编码 PNG 失败：{e}")))?;
    Ok(png)
}

/// 写入剪切板（标记为自身写入）、给 `ids` 各记一次使用，再按 `paste` 决定只复制还是隐藏面板去粘贴。
pub(crate) async fn write_then_paste(
    app: &AppHandle,
    state: &AppState,
    flavors: &[Flavor],
    ids: &[i64],
    paste: bool,
) -> Result<CopyResult, AppError> {
    write_with(app, state, flavors, ids, paste, true, 0).await
}

fn if_latest_paste(state: &AppState, generation: u64, action: impl FnOnce()) {
    if state.paste_generation.load(Ordering::SeqCst) == generation {
        action();
    }
}

/// `marked` 为 false 时不标记自身写入，监听器会把内容当新记录入库（拼接、分割用）。
async fn write_with(
    app: &AppHandle,
    state: &AppState,
    flavors: &[Flavor],
    ids: &[i64],
    paste: bool,
    marked: bool,
    cursor_back: usize,
) -> Result<CopyResult, AppError> {
    let generation = paste.then(|| {
        state
            .paste_generation
            .fetch_add(1, Ordering::SeqCst)
            .wrapping_add(1)
    });
    let target = Some(state.previous_window.load(Ordering::Relaxed)).filter(|&h| h != 0);
    let bytes: usize = flavors.iter().map(|f| f.data.len()).sum();
    let label = if ids.len() == 1 {
        format!("id={}", ids[0])
    } else {
        format!("n={}", ids.len())
    };
    // 使用时间取在写剪切板之前、再早 1 ms：拼接写回后监听器入库的新记录（时间在写之后）总排在各源记录前面，
    // 不论入库和下面的 bump_use 谁先跑（M09 规则 8）
    let used_at = now_ms() - 1;
    // 拼接结果也要保留本次写入序号供回贴核验，但不标记为自身写入。
    let written = if marked {
        write_marked(state, || xpaste_platform::write(flavors))
    } else {
        xpaste_platform::write(flavors)
            .inspect(|seq| {
                crate::clipboard::generated_image(
                    *seq,
                    xpaste_core::capture::GeneratedKind::Collage,
                );
            })
            .map_err(|e| {
                log::warn!("写剪切板出错：{e}");
                AppError::ClipboardWrite
            })
    };
    let seq = written.inspect_err(|_| {
        log::warn!("写入剪切板失败 {label} bytes={bytes}");
    })?;
    // 采集管道跳过自身写入：剪切板里此刻是这一条，替它记上（表情包制作窗口里按 ⌘V 认它）
    if marked && let [id] = ids {
        crate::clipboard::seen(seq, Some(*id));
    }
    let move_to_top = state.settings().move_to_top;
    for &id in ids {
        state.store().bump_use(id, move_to_top, used_at)?;
        emit_summary(app, RECORD_UPDATED, id);
    }
    let Some(generation) = generation else {
        return Ok(CopyResult::Copied);
    };
    let (a, label) = (app.clone(), format!("{label} bytes={bytes}"));
    tauri::async_runtime::spawn_blocking(move || {
        paste_or_degrade(
            xpaste_platform::can_paste(target),
            target,
            &label,
            || paste_sequence_current(seq),
            || {
                crate::panel::on_main(&a, move |app| {
                    if_latest_paste(&app.state::<AppState>(), generation, || {
                        // Windows：面板还在前台时先把目标窗口切到前台（本进程是前台进程，系统允许），再隐藏面板。
                        // 先隐藏的话系统按上下顺序激活别的窗口、本进程不再是前台，切回目标可能被拒，粘贴超时、面板弹回来
                        #[cfg(windows)]
                        if let Some(h) = target
                            && xpaste_platform::frontmost_is_self()
                        {
                            xpaste_platform::activate_window(h);
                        }
                        crate::panel::hide(app)
                    });
                })
            },
            || paste_blocking(&a, target, seq, cursor_back, Some(generation)),
            || {
                crate::panel::on_main(&a, move |app| {
                    if_latest_paste(&app.state::<AppState>(), generation, || {
                        if may_reshow_after_paste(target) {
                            crate::panel::reshow(app);
                        }
                    });
                })
            },
        )
    })
    .await
    .map_err(|e| AppError::Invalid(format!("阻塞任务失败：{e}")))
}

/// 剪切板写好之后去粘贴（面板的 Enter、表情包制作窗口的“贴到…”共用）：做不了模拟粘贴时直接退成只复制（不收起窗口）；
/// 能做就先 `hide` 收起窗口，再 `paste`（阻塞：等焦点回到目标、核验后按键），失败时 `reshow` 让用户看到降级提示。
pub(crate) fn paste_or_degrade(
    block: PasteBlock,
    target: Option<isize>,
    label: &str,
    current: impl FnOnce() -> bool,
    hide: impl FnOnce(),
    paste: impl FnOnce() -> Result<(), PlatformError>,
    reshow: impl FnOnce(),
) -> CopyResult {
    // 安全检查或失焦可能早于平台发键前的序号核验。所有降级提示都要再验证一次。
    let copied_only = |reason| CopyResult::CopiedOnly {
        reason: if current() {
            reason
        } else {
            "clipboardChanged"
        },
    };
    match plan_paste(block, target) {
        PastePlan::CopyOnly(reason) => {
            if reason == REASON_PASTE_FAILED {
                // 从托盘打开后按 Enter 是正常路径，不算警告
                log::info!("模拟粘贴跳过：没有记录到目标窗口");
            }
            copied_only(reason)
        }
        PastePlan::Paste => {
            hide();
            match paste() {
                Ok(()) => {
                    log::info!("已模拟粘贴 {label}");
                    CopyResult::Pasted
                }
                Err(e) => {
                    log::warn!("模拟粘贴失败 {label}：{e}");
                    reshow();
                    copied_only(if matches!(e, PlatformError::ClipboardChanged) {
                        "clipboardChanged"
                    } else {
                        REASON_PASTE_FAILED
                    })
                }
            }
        }
    }
}

/// 粘贴为纯文本（M09 规则 7）：文本、代码、链接记录只写一份由正文生成的纯文本，富文本、HTML 等格式不写回。
/// 不按格式名从原有 flavor 里挑：各应用放纯文本的格式名不一样，挑不到时会悄悄带着格式粘贴出去。
/// 其余类型或没有正文时为 None，照常写回原格式。
fn plain_flavors(kind: Kind, text: Option<String>) -> Option<Vec<Flavor>> {
    let text = text.filter(|t| !t.is_empty())?;
    matches!(kind, Kind::Text | Kind::Code | Kind::Link).then(|| vec![text_flavor(&text)])
}

/// 预览“复制文字”：只写一份纯文本，标记为自身写入（不入库、不计使用次数）。
#[tauri::command(async)]
pub fn copy_text_plain(state: State<'_, AppState>, text: String) -> Result<(), AppError> {
    write_text_plain(&state, &text).map(drop)
}

/// 写一份纯文本并标记为自身写入；截图的识别文字也走这里。返回写入后的剪切板序号（同 `write_marked`）。
pub(crate) fn write_text_plain(state: &AppState, text: &str) -> Result<u64, AppError> {
    write_text_plain_via(state, text, xpaste_platform::write)
}

fn write_text_plain_via(
    state: &AppState,
    text: &str,
    write: impl FnOnce(&[Flavor]) -> Result<u64, PlatformError>,
) -> Result<u64, AppError> {
    write_marked(state, || write(&[text_flavor(text)]))
}

/// 设计 8.5 第 1–2 步：记录存在、文件都在、有可写回的 flavor。任何一步不满足都不碰剪切板。
pub(crate) fn precheck(state: &AppState, id: i64) -> Result<Vec<Flavor>, AppError> {
    let store = state.store();
    let detail = store
        .detail(id)?
        .ok_or_else(|| AppError::Invalid("记录不存在".into()))?;
    if detail.files.iter().any(|f| !f.exists) {
        return Err(AppError::FileMissing);
    }
    // 表情包不存剪切板格式：按文件现拼（数据目录换了也对）
    let flavors = match detail.files.first() {
        Some(f) if detail.summary.meme.is_some() => {
            crate::meme_store::flavors(std::path::Path::new(&f.path))
        }
        _ => store.flavors(id)?,
    };
    if flavors.is_empty() {
        return Err(AppError::ClipboardWrite);
    }
    Ok(flavors)
}

/// 写剪切板期间置 `writing`，成功后记下序号，让监听线程跳过这次自身写入。
/// 返回这次写入的序号：调用方要认自己的写入时用它，别再读 `last_write_seq`（别的线程可能已经又写了一次）。
pub(crate) fn write_marked(
    state: &AppState,
    f: impl FnOnce() -> Result<u64, PlatformError>,
) -> Result<u64, AppError> {
    state.writing.store(true, Ordering::SeqCst);
    let written = f();
    if let Ok(seq) = written {
        state.last_write_seq.store(seq, Ordering::SeqCst);
    }
    state.writing.store(false, Ordering::SeqCst);
    written.map_err(|e| {
        log::warn!("写剪切板出错：{e}");
        AppError::ClipboardWrite
    })
}

const REASON_PASTE_FAILED: &str = "pasteFailed";

/// 写入剪切板之后的决定：直接降级（面板保持可见），还是隐藏面板去粘贴。
#[derive(Debug, PartialEq, Eq)]
enum PastePlan {
    CopyOnly(&'static str),
    Paste,
}

fn plan_paste(block: PasteBlock, target: Option<isize>) -> PastePlan {
    match block {
        PasteBlock::NeedAccessibility => PastePlan::CopyOnly("needAccessibility"),
        PasteBlock::Elevated => PastePlan::CopyOnly("elevated"),
        // 面板及制作窗口均须明确目标（M09 失败处理：不粘贴到错误位置）
        PasteBlock::None if target.is_none() => PastePlan::CopyOnly(REASON_PASTE_FAILED),
        PasteBlock::None => PastePlan::Paste,
    }
}

// Windows 读不到序号时返回 0，MAX 是应用的未写入标记。不能证明仍是本次复制就不发键。
fn paste_sequence_matches(written: u64, current: u64) -> bool {
    written != 0 && written != u64::MAX && written == current
}

pub(crate) fn paste_sequence_current(seq: u64) -> bool {
    paste_sequence_matches(seq, xpaste_platform::change_count())
}

/// 用户已切到第三个窗口时，失败提示也不能把键盘焦点抢回面板。
pub(crate) fn may_reshow_after_paste(target: Option<isize>) -> bool {
    target.is_none()
        || xpaste_platform::frontmost_is_self()
        || xpaste_platform::current_paste_window() == target
}

/// 仅在焦点尚未交还时重查。按键已发、目标变化、剪切板变化或发送失败都不重试。
/// 在阻塞线程等待，让 AppKit 主线程继续处理窗口事件。
#[cfg(target_os = "macos")]
fn with_paste_focus<T>(
    mut attempt: impl FnMut() -> Result<std::task::Poll<T>, PlatformError>,
) -> Result<T, PlatformError> {
    let deadline = std::time::Instant::now() + Duration::from_millis(200);
    loop {
        if let std::task::Poll::Ready(value) = attempt()? {
            return Ok(value);
        }
        if std::time::Instant::now() >= deadline {
            return Err(PlatformError::Input("等待粘贴焦点恢复超时".into()));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Windows 的 UIA 与 SendInput 都在阻塞线程执行；macOS 的前台查询留在主线程。
pub(crate) fn paste_blocking(
    app: &AppHandle,
    target: Option<isize>,
    seq: u64,
    cursor_back: usize,
    generation: Option<u64>,
) -> Result<(), PlatformError> {
    let owner = app.clone();
    let current = move || {
        generation.is_none_or(|g| {
            owner
                .state::<AppState>()
                .paste_generation
                .load(Ordering::SeqCst)
                == g
        }) && paste_sequence_current(seq)
    };
    #[cfg(windows)]
    {
        xpaste_platform::paste_with_cursor(target, cursor_back, current)
    }
    #[cfg(target_os = "macos")]
    {
        use std::task::Poll;
        let focus = with_paste_focus(|| {
            let (tx, rx) = mpsc::channel();
            let a = app.clone();
            let current = current.clone();
            app.run_on_main_thread(move || {
                let result = if !current() {
                    Err(PlatformError::ClipboardChanged)
                } else if crate::panel::holds_key(&a) || xpaste_platform::frontmost_is_self() {
                    Ok(Poll::Pending)
                } else {
                    // 取不到控件只跳过定位。平台层在发键前再次核验窗口与剪切板。
                    let focus = if cursor_back > 0 && !xpaste_platform::secure_input_on() {
                        xpaste_platform::CursorFocus::capture()
                    } else {
                        None
                    };
                    xpaste_platform::try_paste(target, current).map(|sent| sent.map(|()| focus))
                };
                let _ = tx.send(result);
            })
            .map_err(|e| PlatformError::Input(format!("切换到主线程失败：{e}")))?;
            rx.recv()
                .map_err(|_| PlatformError::Input("主线程未返回结果".into()))?
        })?;
        if let (Some(focus), Some(window)) = (focus, target) {
            move_cursor_back(app, cursor_back, window, seq, focus);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_date_and_time_use_same_instant() {
        use chrono::TimeZone;
        let before = chrono::Local
            .with_ymd_and_hms(2026, 12, 31, 23, 59, 59)
            .unwrap();
        let after = before + chrono::Duration::seconds(1);
        assert_eq!(
            snippet_date_time(before, false),
            ("2026-12-31".into(), "23:59".into())
        );
        assert_eq!(
            snippet_date_time(after, false),
            ("2027-01-01".into(), "00:00".into())
        );
        let (date, time) = snippet_date_time(after, true);
        assert!(!date.is_empty() && !time.is_empty());
        assert_ne!(snippet_date_time(before, true).0, date);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xpaste-{name}-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&d));
        d
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        v.sort();
        v
    }

    /// 同一条记录再分割粘贴一次（连同一毫秒也算）：进新目录，上次粘贴出去的文件一点不动（M08 规则 6）
    #[test]
    fn split_paste_twice_keeps_first_run_files() {
        let parent = tmp("split-twice");
        let pngs = vec![b"a".to_vec(), b"b".to_vec()];
        let d1 = new_split_dir(&parent, 7, 1000).unwrap();
        let f1 = write_split_files(&d1, &pngs, |f, b| std::fs::write(f, b)).unwrap();
        let d2 = new_split_dir(&parent, 7, 1000).unwrap();
        assert_ne!(d1, d2);
        write_split_files(&d2, &[b"x".to_vec(), b"y".to_vec()], |f, b| {
            std::fs::write(f, b)
        })
        .unwrap();
        assert_eq!(std::fs::read(&f1[0]).unwrap(), b"a");
        assert_eq!(std::fs::read(&f1[1]).unwrap(), b"b");
        assert_eq!(names(&parent), ["7-1000", "7-1000-2"]);
        std::fs::remove_dir_all(&parent).unwrap();
    }

    /// 分割粘贴写到第 2 张时磁盘满：这次的目录整个删掉，不留半套，之前的目录不动
    #[test]
    fn split_paste_write_failure_removes_this_run() {
        let parent = tmp("split-fail");
        let old = new_split_dir(&parent, 7, 1).unwrap();
        std::fs::write(old.join("1.png"), b"a").unwrap();
        let dir = new_split_dir(&parent, 7, 2).unwrap();
        let r = write_split_files(
            &dir,
            &[b"a".to_vec(), b"b".to_vec(), b"c".to_vec()],
            |f, b| {
                if f.ends_with("2.png") {
                    std::fs::write(f, &b[..0])?;
                    return Err(std::io::ErrorKind::StorageFull.into());
                }
                std::fs::write(f, b)
            },
        );
        assert!(r.is_err());
        assert!(!dir.exists());
        assert_eq!(names(&parent), ["7-1"]);
        std::fs::remove_dir_all(&parent).unwrap();
    }

    /// 分割存图：文件夹写不进时报错、什么都不留；写到一半失败时删掉这次已写的几张，文件夹里原有的不动
    #[test]
    fn split_save_failure_leaves_no_partial_set() {
        let dir = tmp("split-save");
        let pngs = vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec()];
        // 文件夹不存在（被删了或盘拔了）
        let r = save_split_files(&dir, &pngs, |k, png| {
            crate::shot::write_unique_named(&dir, "长图", k, png)
        });
        assert!(r.is_err());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("早先的.png"), b"z").unwrap();
        let r = save_split_files(&dir, &pngs, |k, png| {
            if k == 3 {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            crate::shot::write_unique_named(&dir, "长图", k, png)
        });
        assert_eq!(
            AppError::from(r.unwrap_err()).to_string(),
            "磁盘空间不足，文件没能写进去"
        );
        assert_eq!(names(&dir), ["早先的.png"]);
        let ok = save_split_files(&dir, &pngs, |k, png| {
            crate::shot::write_unique_named(&dir, "长图", k, png)
        })
        .unwrap();
        assert_eq!(ok, ["长图-1.png", "长图-2.png", "长图-3.png"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn split_file_base_is_safe() {
        assert_eq!(
            split_base("长截图 2026-12-02 11.20.png"),
            "长截图 2026-12-02 11.20"
        );
        assert_eq!(split_base("a/b\\c:\u{7}.png"), "a_b_c_");
        assert_eq!(split_base("<a>|b?*\"c"), "_a__b___c");
    }

    #[test]
    fn split_file_base_trims_trailing_dots_and_spaces() {
        assert_eq!(split_base("名字. .png"), "名字");
        assert_eq!(split_base("名字 ..."), "名字");
    }

    #[test]
    fn split_file_base_falls_back_when_empty() {
        assert_eq!(split_base(""), "长图");
        assert_eq!(split_base("   "), "长图");
        assert_eq!(split_base("..."), "长图");
        assert_eq!(split_base("\u{1}.png"), "长图");
    }

    #[test]
    fn split_file_base_avoids_windows_device_names() {
        assert_eq!(split_base("CON"), "_CON");
        assert_eq!(split_base("con.png"), "_con");
        assert_eq!(split_base("nul.tar.gz"), "_nul.tar");
        assert_eq!(split_base("Com1"), "_Com1");
        assert_eq!(split_base("lpt9 .x.png"), "_lpt9 .x");
        assert_eq!(split_base("COM10"), "COM10");
        assert_eq!(split_base("CONSOLE"), "CONSOLE");
    }

    #[test]
    fn split_file_base_truncates_on_char_boundary() {
        let b = split_base(&"字".repeat(100));
        assert_eq!(b, "字".repeat(50));
        let b = split_base(&format!("{} bbbb", "a".repeat(149)));
        assert_eq!(b, "a".repeat(149));
    }
    use serde_json::json;
    use xpaste_core::{Snapshot, capture::build_record, detect};

    fn insert(state: &AppState, snap: Snapshot) -> i64 {
        let kind = detect::kind(&snap);
        let (up, _) = state
            .store()
            .insert_or_merge(&build_record(snap, kind, 0), 0, 500)
            .unwrap();
        match up {
            xpaste_core::store::Upsert::Added(id) | xpaste_core::store::Upsert::Merged(id) => id,
        }
    }

    fn insert_file_record(state: &AppState, path: &str) -> i64 {
        insert(
            state,
            Snapshot {
                file_paths: vec![path.into()],
                ..Default::default()
            },
        )
    }

    /// 平台层采集时总带 flavor；这里只给文本，入库后没有 flavor 行。
    fn insert_text_record_without_flavors(state: &AppState) -> i64 {
        insert(
            state,
            Snapshot {
                text: Some("x".into()),
                ..Default::default()
            },
        )
    }

    #[test]
    fn merged_text_joins_in_given_order_and_refuses_media() {
        let state = AppState::for_test();
        let a = insert(
            &state,
            Snapshot {
                text: Some("收件人：王小明".into()),
                flavors: vec![text_flavor("收件人：王小明")],
                ..Default::default()
            },
        );
        let b = insert(
            &state,
            Snapshot {
                text: Some("电话 138".into()),
                flavors: vec![text_flavor("电话 138")],
                ..Default::default()
            },
        );
        // 按给的顺序连，各条之间一个换行（M09 规则 8）
        assert_eq!(
            merged_text(&state, &[b, a]).unwrap(),
            "电话 138\n收件人：王小明"
        );
        // 图片、文件不能合并；不存在的记录也不行
        let f = insert_file_record(&state, "/nonexistent/a.png");
        assert!(matches!(
            merged_text(&state, &[a, f]),
            Err(AppError::Invalid(_))
        ));
        // 已删除、不存在的记录不说成“有图片或文件”
        let gone = |r: Result<String, AppError>| matches!(r, Err(AppError::Invalid(m)) if m.contains("已被删除"));
        assert!(gone(merged_text(&state, &[a, 999])));
        state.store().soft_delete(&[b], 1).unwrap();
        assert!(gone(merged_text(&state, &[a, b])));
        assert!(matches!(
            merged_text(&state, &[a]),
            Err(AppError::Invalid(_))
        ));
    }

    fn bitmap_record(state: &AppState, tag: &str) -> i64 {
        let id = insert(
            state,
            Snapshot {
                bitmap: Some(tag.as_bytes().to_vec()),
                ..Default::default()
            },
        );
        let dir = state.data_dir.join("images");
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::new(4, 3)
            .save(dir.join(format!("{id}.png")))
            .unwrap();
        id
    }

    #[test]
    fn live_images_rejects_text_deleted_and_missing() {
        let state = AppState::for_test();
        let t = insert(
            &state,
            Snapshot {
                text: Some("x".into()),
                ..Default::default()
            },
        );
        let (a, b) = (bitmap_record(&state, "a"), bitmap_record(&state, "b"));
        let msg = |r: Result<Vec<PathBuf>, AppError>| match r {
            Err(AppError::Invalid(m)) => m,
            other => panic!("{other:?}"),
        };
        assert!(msg(live_images(&state, &[a])).contains("至少选两张"));
        assert!(msg(live_images(&state, &[a, t])).contains("不能拼接图片"));
        assert_eq!(live_images(&state, &[a, b]).unwrap().len(), 2);
        // 来自文件的图片：文件在则取文件，不在报 FileMissing
        let f = std::env::temp_dir().join(format!("xpaste-collage-{}.png", std::process::id()));
        image::RgbaImage::new(2, 2).save(&f).unwrap();
        let fid = insert_file_record(&state, f.to_str().unwrap());
        assert_eq!(live_images(&state, &[a, fid]).unwrap()[1], f);
        std::fs::remove_file(&f).unwrap();
        assert!(matches!(
            live_images(&state, &[a, fid]),
            Err(AppError::FileMissing)
        ));
        state.store().soft_delete(&[b], 1).unwrap();
        assert!(msg(live_images(&state, &[a, b])).contains("已被删除"));
        assert!(msg(live_images(&state, &[a, 999])).contains("已被删除"));
    }

    #[test]
    fn collage_layout_rejects_bad_opts_and_oversize() {
        use xpaste_core::collage::{Bg, Layout};
        let state = AppState::for_test();
        let (a, b) = (bitmap_record(&state, "c"), bitmap_record(&state, "d"));
        let mut o = CollageOpts {
            layout: Layout::Vertical,
            gap: 8,
            fit: false,
            bg: Bg::White,
        };
        assert_eq!(
            collage_layout(&state, &[a, b], &o).unwrap().1.boxes.len(),
            2
        );
        o.gap = 5;
        assert!(collage_layout(&state, &[a, b], &o).is_err());
    }

    #[test]
    fn copy_refuses_when_a_file_is_missing() {
        let state = AppState::for_test();
        let id = insert_file_record(&state, "/nonexistent/xpaste-missing.txt");
        assert!(matches!(precheck(&state, id), Err(AppError::FileMissing)));
    }

    #[test]
    fn copy_refuses_record_without_flavors() {
        let state = AppState::for_test();
        let id = insert_text_record_without_flavors(&state);
        assert!(matches!(
            precheck(&state, id),
            Err(AppError::ClipboardWrite)
        ));
    }

    #[test]
    fn video_backfill_only_for_existing_videos_without_duration() {
        let state = AppState::for_test();
        let f = std::env::temp_dir().join(format!("xpaste-backfill-{}.mp4", std::process::id()));
        std::fs::write(&f, b"x").unwrap();
        let id = insert_file_record(&state, f.to_str().unwrap());
        let d = |id| state.store().detail(id).unwrap().unwrap();
        assert!(needs_video_backfill(&d(id)));
        state
            .store()
            .set_meta(id, &json!({"duration": 3.0}))
            .unwrap();
        assert!(!needs_video_backfill(&d(id)));
        assert!(!needs_video_backfill(&d(insert_file_record(
            &state,
            "/definitely/missing.mp4"
        ))));
        assert!(!needs_video_backfill(&d(
            insert_text_record_without_flavors(&state)
        )));
        std::fs::remove_file(&f).unwrap();
    }

    #[test]
    fn plain_flavors_only_for_text_kinds_with_text() {
        let plain = text_flavor("x").format;
        for kind in [Kind::Text, Kind::Code, Kind::Link] {
            let got = plain_flavors(kind, Some("x".into())).unwrap();
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].format, plain);
        }
        // 图片、视频、文件照常写回原格式；没有正文的也是
        assert!(plain_flavors(Kind::File, Some("a.txt".into())).is_none());
        assert!(plain_flavors(Kind::Image, None).is_none());
        assert!(plain_flavors(Kind::Text, Some(String::new())).is_none());
        assert!(plain_flavors(Kind::Text, None).is_none());
    }

    #[test]
    fn copy_refuses_unknown_record() {
        let state = AppState::for_test();
        assert!(matches!(precheck(&state, 999), Err(AppError::Invalid(_))));
    }

    #[test]
    fn write_marked_sets_sequence_and_clears_writing_on_error() {
        let state = AppState::for_test();
        let r = write_marked(&state, || Err(PlatformError::Unsupported));
        assert!(matches!(r, Err(AppError::ClipboardWrite)));
        assert!(!state.writing.load(Ordering::SeqCst));
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), u64::MAX);
        assert_eq!(write_marked(&state, || Ok(7)).unwrap(), 7);
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 7);
    }

    #[test]
    fn write_text_plain_marks_self_write() {
        let state = AppState::for_test();
        let mut seen = Vec::new();
        write_text_plain_via(&state, "图中文字", |f| {
            seen = f.to_vec();
            Ok(9)
        })
        .unwrap();
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 9);
        assert!(!state.writing.load(Ordering::SeqCst));
        assert_eq!(seen.len(), 1);
        if cfg!(windows) {
            assert_eq!(seen[0].format, "CF_UNICODETEXT");
        } else {
            assert_eq!(seen[0].format, "public.utf8-plain-text");
            assert_eq!(seen[0].data, "图中文字".as_bytes());
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn paste_waits_for_focus_but_never_retries_an_error() {
        use std::task::Poll;
        let mut attempts = 0;
        let sent = with_paste_focus(|| {
            attempts += 1;
            Ok(if attempts < 3 {
                Poll::Pending
            } else {
                Poll::Ready(42)
            })
        });
        assert_eq!(sent.unwrap(), 42);
        assert_eq!(attempts, 3);
        let mut calls = 0;
        let failure = with_paste_focus::<()>(|| {
            calls += 1;
            Err(PlatformError::ClipboardChanged)
        });
        assert!(matches!(failure, Err(PlatformError::ClipboardChanged)));
        assert_eq!(calls, 1);
        assert!(with_paste_focus::<()>(|| Ok(Poll::Pending)).is_err());
    }

    #[test]
    fn older_failure_does_not_reopen_panel_over_next_paste() {
        let state = AppState::for_test();
        let generation = state.paste_generation.load(Ordering::SeqCst);
        let mut reopened = false;
        let r = paste_or_degrade(
            PasteBlock::None,
            Some(42),
            "test",
            || false,
            || {},
            || {
                state.paste_generation.fetch_add(1, Ordering::SeqCst);
                Err(PlatformError::ClipboardChanged)
            },
            || if_latest_paste(&state, generation, || reopened = true),
        );
        assert!(matches!(
            r,
            CopyResult::CopiedOnly {
                reason: "clipboardChanged"
            }
        ));
        assert!(!reopened);
        if_latest_paste(&state, generation + 1, || reopened = true);
        assert!(reopened);
    }

    #[test]
    fn paste_sequence_must_be_known_and_unchanged_after_focus_wait() {
        assert!(paste_sequence_matches(42, 42));
        for (written, current) in [(42, 43), (42, 0), (0, 0), (u64::MAX, u64::MAX)] {
            assert!(!paste_sequence_matches(written, current));
        }
    }

    #[test]
    fn blocked_paste_degrades_with_matching_reason() {
        // AC-M09-05 / AC-M09-06：权限不足时只复制，原因与前端 CopyResult.reason 一致
        assert_eq!(
            plan_paste(PasteBlock::NeedAccessibility, None),
            PastePlan::CopyOnly("needAccessibility")
        );
        assert_eq!(
            plan_paste(PasteBlock::Elevated, Some(1)),
            PastePlan::CopyOnly("elevated")
        );
    }

    #[test]
    fn hotkey_editor_requires_explicit_target() {
        assert_eq!(
            plan_paste(PasteBlock::None, None),
            PastePlan::CopyOnly("pasteFailed")
        );
        assert_eq!(plan_paste(PasteBlock::None, Some(42)), PastePlan::Paste);
    }

    #[test]
    fn changed_clipboard_takes_priority_over_focus_failure_or_block() {
        for block in [PasteBlock::None, PasteBlock::Elevated] {
            let r = paste_or_degrade(
                block,
                Some(1),
                "id=1",
                || false,
                || {},
                || Err(PlatformError::Input("焦点已变化".into())),
                || {},
            );
            assert!(matches!(
                r,
                CopyResult::CopiedOnly {
                    reason: "clipboardChanged"
                }
            ));
        }
    }

    #[test]
    fn changed_clipboard_reshows_with_distinct_reason() {
        let mut back = false;
        let r = paste_or_degrade(
            PasteBlock::None,
            Some(1),
            "id=1",
            || true,
            || {},
            || Err(PlatformError::ClipboardChanged),
            || back = true,
        );
        assert!(back);
        assert!(matches!(
            r,
            CopyResult::CopiedOnly {
                reason: "clipboardChanged"
            }
        ));
    }

    #[test]
    fn panel_hotkey_missing_target_preserves_copy() {
        let outcome = paste_or_degrade(
            PasteBlock::None,
            None,
            "id=1",
            || true,
            || panic!("不应隐藏窗口"),
            || panic!("不能盲发粘贴"),
            || panic!("不应重开窗口"),
        );
        assert!(matches!(
            outcome,
            CopyResult::CopiedOnly {
                reason: "pasteFailed"
            }
        ));
    }

    /// 模拟粘贴失败：已收起的窗口重新显示，退成只复制；做不了模拟粘贴时窗口不动、不按键
    #[test]
    fn paste_failure_degrades_and_reshows() {
        let (mut hid, mut back) = (false, false);
        let r = paste_or_degrade(
            PasteBlock::None,
            Some(1),
            "id=1",
            || true,
            || hid = true,
            || Err(PlatformError::Input("目标窗口没了".into())),
            || back = true,
        );
        assert!(matches!(r, CopyResult::CopiedOnly { reason } if reason == REASON_PASTE_FAILED));
        assert!(hid && back);
        let r = paste_or_degrade(
            PasteBlock::NeedAccessibility,
            Some(1),
            "id=1",
            || true,
            || panic!("不该收起"),
            || panic!("不该粘贴"),
            || panic!("不该重新显示"),
        );
        assert!(matches!(r, CopyResult::CopiedOnly { reason } if reason == "needAccessibility"));
        let r = paste_or_degrade(
            PasteBlock::None,
            Some(1),
            "id=1",
            || true,
            || {},
            || Ok(()),
            || panic!("粘贴成功不重新显示"),
        );
        assert!(matches!(r, CopyResult::Pasted));
    }

    #[test]
    fn copy_result_matches_frontend_type() {
        let v = |r| serde_json::to_value(r).unwrap();
        assert_eq!(v(CopyResult::Copied), json!({"result": "copied"}));
        assert_eq!(v(CopyResult::Pasted), json!({"result": "pasted"}));
        assert_eq!(
            v(CopyResult::CopiedOnly {
                reason: "needAccessibility"
            }),
            json!({"result": "copiedOnly", "reason": "needAccessibility"})
        );
    }
}
