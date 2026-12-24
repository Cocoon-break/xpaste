//! 剪切板监听接线：平台层回调 → 读快照 → 入库 → 事件 → 补全任务。
//! 日志只写字节数、敏感标记、来源应用名与记录 id。

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager};
use xpaste_core::capture::{self, GeneratedKind, Outcome};
use xpaste_core::{Flavor, Kind, Snapshot, detect};

use crate::clock::now_ms;
use crate::enrich::{Job, icon_path};
use crate::error::AppError;
use crate::events::{RECORD_ADDED, RECORD_UPDATED, emit_removed, emit_summary};
use crate::state::AppState;

// 仅记录最近一次应用生成图片的系统序号和种类，不保存剪贴板内容。
static GENERATED: Mutex<Option<(u64, GeneratedKind)>> = Mutex::new(None);

pub fn generated_image(seq: u64, kind: GeneratedKind) {
    *GENERATED.lock().unwrap_or_else(PoisonError::into_inner) = Some((seq, kind));
}

/// 这次变化是否由 xPaste 自己写入引起（M01 规则 5）。
/// `writing`：正在写入中（Windows 上 WM_CLIPBOARDUPDATE 可能早于 last_write 写入到达）；
/// `last_write`：上次写入后的序号，`u64::MAX` 表示从未写过。
pub fn is_self_write(seq: u64, last_write: u64, writing: bool) -> bool {
    writing || seq == last_write
}

/// 最后处理的那次剪切板变化：序号，收下时是记录 id（合并进已有记录的是那一条），没收（暂停、忽略的应用、
/// 敏感内容、过大、空）为 None。自身写入不经过这里，面板写一条记录时由写的一方记上（`seen`）。
/// 表情包制作窗口里按 ⌘V 只认这里收下的那条
static LAST: Mutex<Option<(u64, Option<i64>)>> = Mutex::new(None);

pub fn seen(seq: u64, id: Option<i64>) {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some((seq, id));
}

pub fn last_seen() -> Option<(u64, Option<i64>)> {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn start(app: AppHandle) {
    xpaste_platform::watch(move |seq| {
        // 传送带要看到每一次变化（含自身写入、不进历史的复制），带子没开时立即返回
        crate::belt::on_change(&app, seq);
        crate::mixer::on_change(&app, seq);
        handle_change(&app, seq);
        // 不论记没记进历史，这次变化都读完了：传送带这时才能把剪切板换回“下一件”
        crate::belt::captured(&app, seq);
    });
}

/// 处理一次剪切板变化：跳过自身写入、暂停、忽略的应用，否则读快照入库。
fn handle_change(app: &AppHandle, seq: u64) {
    let state = app.state::<AppState>();
    if is_self_write(
        seq,
        state.last_write_seq.load(Ordering::SeqCst),
        state.writing.load(Ordering::SeqCst),
    ) {
        log::info!("跳过自身写入 seq={seq}");
        return;
    }
    // 先记成没收，入库了再改成那条记录
    seen(seq, None);
    // 暂停或忽略的应用：连剪切板都不读（process 里仍有同样的检查兜底）
    if state.paused.load(Ordering::SeqCst) {
        log::info!("跳过 Paused");
        // 传送带、搅拌机开着时说一声，免得以为没收到
        match crate::collect::taker(crate::belt::open_stamp(), crate::mixer::open_stamp()) {
            Some(crate::collect::Taker::Belt) => crate::belt::paused(app, seq),
            Some(crate::collect::Taker::Mixer) => crate::mixer::paused(app, seq),
            None => {}
        }
        return;
    }
    let (ignored, skip_sensitive) = {
        let s = state.settings();
        (s.ignored_apps.clone(), s.skip_sensitive)
    };
    if xpaste_platform::frontmost_app().is_some_and(|a| capture::is_ignored_app(&a.name, &ignored))
    {
        log::info!("跳过 IgnoredApp");
        return;
    }
    match xpaste_platform::read_snapshot(skip_sensitive) {
        Err(e) => log::warn!("读取剪切板失败：{e}"),
        Ok(None) => log::debug!("剪切板为空"),
        Ok(Some(s)) => {
            let source = s.source.as_ref().map(|a| a.name.as_str());
            log::info!(
                "剪切板变化 bytes={} sensitive={} source={:?}",
                s.text_bytes(),
                s.sensitive,
                source
            );
            ingest(app, s, seq);
        }
    }
}

/// 文件记录里各 PDF 的文字，按顺序读到预算用完（M05 规则 2；只有 macOS 读得出）。
/// ponytail: 在采集线程里同步读，单个 PDF 最多 50 页；大 PDF 拖慢采集时挪到补全线程
fn pdf_texts(
    paths: &[PathBuf],
    read: impl Fn(&std::path::Path, usize) -> Option<String>,
) -> (Vec<String>, bool) {
    let mut failed = false;
    let mut left = capture::FILE_TEXT_BYTES;
    let mut out = Vec::new();
    for p in paths {
        let is_pdf = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if left == 0 || !is_pdf {
            continue;
        }
        // 失败项不占预算，首次采集仍索引后续文件。单独记下失败，防止残缺结果覆盖旧索引。
        let Some(t) = read(p, left) else {
            failed = true;
            continue;
        };
        left -= t.len();
        out.push(t);
    }
    (out, failed)
}

/// `seq`：这次变化的剪切板序号，传送带据此认出 xPaste 自己按普通写入写的内容。
fn ingest(app: &AppHandle, snap: Snapshot, seq: u64) {
    // 读剪切板会让延迟渲染的来源应用（Office、Photoshop）这时才把数据生成出来，Windows 的序号跟着加一：
    // 记读完之后的序号，表情包窗口按 Ctrl+V、改字“用刚复制的图”拿此刻的序号来比才对得上
    let after = xpaste_platform::change_count();
    let generated = GENERATED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .filter(|(id, _)| *id == seq && after == seq)
        .map_or(GeneratedKind::Screenshot, |(_, kind)| kind);
    if let Some((id, kind)) = record_with_kind(app, snap, generated) {
        seen(after, Some(id));
        crate::belt::on_recorded(app, id, kind, seq);
        crate::mixer::on_recorded(app, id, kind, seq);
    }
}

/// 快照按采集规则入库（暂停、敏感、忽略的应用、过大、空的跳过；内容相同的合并进已有记录），
/// 发事件给前端、把补全任务入队。返回记录 id 和类型，跳过或失败时为 None。表情包制作窗口里拖文件进来也走这里。
pub fn record(app: &AppHandle, snap: Snapshot) -> Option<(i64, Kind)> {
    record_with_kind(app, snap, GeneratedKind::Screenshot)
}

fn record_with_kind(
    app: &AppHandle,
    mut snap: Snapshot,
    generated: GeneratedKind,
) -> Option<(i64, Kind)> {
    let state = app.state::<AppState>();
    // process 会消耗快照，先记下补全任务要用的信息
    let kind = detect::kind(&snap);
    let first_path = snap.file_paths.first().cloned();
    // 文件列表里夹着图片的文件记录也识别文字（没有缩略图任务，直接入队）
    let ocr_files = kind == Kind::File && detect::has_image_file(&snap.file_paths);
    let source = snap.source.as_ref().map(|a| a.id.clone());
    let settings = state.settings().clone();
    let paused = state.paused.load(Ordering::SeqCst);
    // 去重合并也会替换整组正文，授权后每次都要重新提取 PDF。
    if settings.search_file_text
        && kind == Kind::File
        && cfg!(target_os = "macos")
        && capture::skip_reason(&snap, &settings, paused).is_none()
    {
        (snap.file_texts, snap.file_texts_failed) =
            pdf_texts(&snap.file_paths, xpaste_platform::pdf_text);
    }
    let outcome = capture::process_localized(
        snap,
        &settings,
        paused,
        &mut state.store(),
        now_ms(),
        crate::locale::english(),
        generated,
    );
    match outcome {
        Err(e) => {
            log::warn!("记录入库失败：{e}");
            None
        }
        Ok(Outcome::Skipped(reason)) => {
            log::info!("跳过 {reason:?}");
            None
        }
        Ok(Outcome::Merged(id, removed)) => {
            log::info!("记录更新 id={id}");
            emit_summary(app, RECORD_UPDATED, id);
            emit_removed(app, &removed);
            // 再次复制还没识别的图片（例如补识别关着）：插队识别，已识别的由识别线程丢弃
            if kind == Kind::Image || ocr_files {
                state.ocr.push_front(id);
            }
            Some((id, kind))
        }
        Ok(Outcome::Added(id, removed)) => {
            log::info!("记录新增 id={id}");
            if !removed.is_empty() {
                log::info!("条数上限清理 {} 条", removed.len());
            }
            emit_summary(app, RECORD_ADDED, id);
            emit_removed(app, &removed);
            enqueue_followups(app, id, kind, first_path, ocr_files);
            if let Some(app_id) = source
                && !icon_path(&state.data_dir, &app_id).exists()
                && state.enrich.send(Job::AppIcon { app_id }).is_err()
            {
                log::warn!("补全线程已退出");
            }
            Some((id, kind))
        }
    }
}

/// 新记录的后台任务：缩略图、视频封面与文字识别入队（不含应用图标）。
pub fn enqueue_followups(
    app: &AppHandle,
    id: i64,
    kind: Kind,
    first_path: Option<PathBuf>,
    ocr_files: bool,
) {
    let state = app.state::<AppState>();
    let job = match (kind, first_path) {
        (Kind::Image, Some(path)) => Some(Job::ImageFile { id, path }),
        (Kind::Image, None)
            if state
                .data_dir
                .join("images")
                .join(format!("{id}.png"))
                .exists() =>
        {
            Some(Job::Bitmap { id })
        }
        (Kind::Video, Some(path)) => Some(Job::Video { id, path }),
        _ => None,
    };
    if ocr_files {
        state.ocr.push_front(id);
    }
    if let Some(job) = job
        && state.enrich.send(job).is_err()
    {
        log::warn!("补全线程已退出");
    }
}

/// 按普通写入写纯文本：截图识别文字、复制译文用，见 `write_own`。
pub fn write_text(state: &AppState, text: &str, what: &str) -> Result<(), AppError> {
    write_own(state, &[xpaste_core::text_flavor(text)], what).map(drop)
}

/// 按普通写入写剪切板（不打自身写入标记）：监听器照常把它收进历史（截图复制、识别文字、译文、录屏复制）。
/// 写入期间置 `own_writing`，写入后的序号记进 `own_write_seq`（先记序号再清标志），传送带据此不把它收上带子、只让出一次。
/// 返回这次写入的序号。失败时日志只记 `what` 与字节数，报“写剪切板失败”。
pub fn write_own(state: &AppState, flavors: &[Flavor], what: &str) -> Result<u64, AppError> {
    write_own_via(state, flavors, what, xpaste_platform::write)
}

pub(crate) fn write_own_via(
    state: &AppState,
    flavors: &[Flavor],
    what: &str,
    write: impl FnOnce(&[Flavor]) -> Result<u64, xpaste_platform::PlatformError>,
) -> Result<u64, AppError> {
    let bytes: usize = flavors.iter().map(|f| f.data.len()).sum();
    state.own_writing.store(true, Ordering::SeqCst);
    let written = write(flavors);
    if let Ok(seq) = written {
        state.own_write_seq.store(seq, Ordering::SeqCst);
    }
    state.own_writing.store(false, Ordering::SeqCst);
    written.map_err(|e| {
        log::warn!("{what}写剪切板失败 {bytes} 字节：{e}");
        AppError::ClipboardWrite
    })
}

#[cfg(test)]
mod tests {
    use super::{is_self_write, write_own_via};
    use crate::state::AppState;
    use std::sync::atomic::Ordering;

    #[test]
    fn failed_pdf_cannot_be_masked_by_a_later_pdf_filling_the_budget() {
        let paths = ["first.pdf".into(), "second.pdf".into()];
        let (texts, failed) = super::pdf_texts(&paths, |path, left| {
            (path == paths[1]).then(|| "x".repeat(left))
        });
        assert!(failed);
        assert_eq!(texts, ["x".repeat(super::capture::FILE_TEXT_BYTES)]);
    }

    #[test]
    fn skips_while_writing_or_on_matching_seq() {
        assert!(is_self_write(5, 1, true));
        assert!(is_self_write(7, 7, false));
    }

    #[test]
    fn never_written_sentinel_does_not_match_seq_zero() {
        assert!(!is_self_write(0, u64::MAX, false));
        assert!(!is_self_write(8, 7, false));
    }

    #[test]
    fn write_own_records_seq() {
        let state = AppState::for_test();
        let seq = write_own_via(
            &state,
            &[xpaste_core::text_flavor("译文")],
            "测试",
            |_| {
                // 写入途中到来的变化（Windows 上通知可能先到）也要认得出
                assert!(state.own_writing.load(Ordering::SeqCst));
                Ok(11)
            },
        )
        .unwrap();
        assert_eq!(seq, 11);
        assert_eq!(state.own_write_seq.load(Ordering::SeqCst), 11);
        assert!(!state.own_writing.load(Ordering::SeqCst));
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), u64::MAX);
    }
}
