//! 截图会话与每屏遮罩窗口（M23 规则 1、4）。
//!
//! 流程：快捷键 → `begin` 在后台线程冻结所有显示器 → 给每块屏的遮罩 `shot-<i>` 发 `shot-begin`
//! → 原生底图安装完成或网页画好冻结图后用 `shot_ready` 上屏 → 全部就绪后光标所在屏拿键盘焦点
//! → 遮罩合成 PNG 交给 `shot_finish` 做复制 / 保存 / 识别文字 / 贴图（M23 规则 7）→ 提示条 → `shot_cancel`。

mod pixels;
use pixels::Pixels;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use xpaste_platform::{Frame, WinRect};

use crate::error::AppError;
use crate::events;
use crate::panel::{Rect, on_main};
use crate::state::AppState;
use crate::textedit::Source;
use crate::translate::{self, Delta, Fail};

const LABEL_PREFIX: &str = "shot-";
/// 按下快捷键后这么久还没全部上屏，视为卡住（某块屏的遮罩出错或没收到载荷），下次快捷键重新开始
const STALE: Duration = Duration::from_secs(3);
/// 原生单位：macOS 为点，Windows 为物理像素
pub(crate) const POINTS: bool = cfg!(target_os = "macos");
/// 截图识别文字交给引擎前缩到的长边。历史图片识别缩到 2000 px（`ocr.rs`），整屏截图（5K 屏 5120 px）
/// 缩那么多会丢掉界面上的小字；这里取历史识别的跳过阈值。Windows 另受引擎上限 `MaxImageDimension` 限制。
const SHOT_OCR_SIDE: u32 = 8000;

/// 逻辑像素换成原生单位的倍数：`points`（macOS）为 1，否则（Windows 物理像素）为该屏缩放。
pub(crate) fn native_per_logical(scale: f64, points: bool) -> f64 {
    if points { 1.0 } else { scale }
}

/// 显示器内的逻辑像素矩形（左上为原点）。
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct LRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// 窗口外框与该屏相交的部分，换成该屏的逻辑像素；不相交为 `None`。
/// `points`：原生单位已是点（macOS），否则是物理像素（Windows），要按该屏缩放换算。
pub fn to_local(r: &WinRect, f: &Frame, points: bool) -> Option<LRect> {
    let (x0, y0) = (r.x.max(f.origin.0), r.y.max(f.origin.1));
    let x1 = (r.x + r.w).min(f.origin.0 + f.size.0);
    let y1 = (r.y + r.h).min(f.origin.1 + f.size.1);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let k = native_per_logical(f.scale, points);
    Some(LRect {
        x: (x0 - f.origin.0) / k,
        y: (y0 - f.origin.1) / k,
        w: (x1 - x0) / k,
        h: (y1 - y0) / k,
    })
}

/// 光标（原生单位）落在哪块屏，以及在该屏内的逻辑像素坐标。
pub fn cursor_on(frames: &[Frame], c: (f64, f64), points: bool) -> Option<(usize, (f64, f64))> {
    frames.iter().enumerate().find_map(|(i, f)| {
        let (dx, dy) = (c.0 - f.origin.0, c.1 - f.origin.1);
        let k = native_per_logical(f.scale, points);
        (dx >= 0.0 && dy >= 0.0 && dx < f.size.0 && dy < f.size.1).then_some((i, (dx / k, dy / k)))
    })
}

/// 一块屏的冻结结果：原生底图保留像素到动作完成，网页底图只取走一次。
pub struct Screen {
    /// 显示器 id（macOS 为 `CGDirectDisplayID`），录屏用
    id: u32,
    origin: (f64, f64),
    size: (f64, f64),
    scale: f64,
    pixels: Option<Pixels>,
}

impl From<Frame> for Screen {
    fn from(f: Frame) -> Self {
        Self {
            id: f.id,
            origin: f.origin,
            size: f.size,
            scale: f.scale,
            pixels: Some(Pixels::new(f.px, f.rgba)),
        }
    }
}

/// 一次截图的状态：从按下快捷键到遮罩全部隐藏。
#[derive(Default)]
pub struct Session {
    frames: Vec<Screen>,
    payloads: Vec<BeginPayload>,
    active: bool,
    /// 提示条仍占用本代，不能再接收迟到的底图、就绪或输出。
    toast: bool,
    /// 每次开始加一，后台冻结线程据此认出自己是否已过期
    generation: u64,
    started: Option<Instant>,
    /// 各屏遮罩是否已上屏
    ready: Vec<bool>,
    /// 光标所在屏，全部就绪后它拿键盘焦点
    pub cursor: Option<usize>,
    /// 截图前的前台窗口（Windows HWND），动作完成后把键盘还给它；macOS 恒为 `None`
    pub previous_window: Option<isize>,
    /// 某个动作正在执行（识别文字可能要几秒），同一次截图里的第二个动作被拒绝
    finishing: bool,
    /// 遮罩页最后一次心跳（`shot_alive`，就绪也算一次），看门狗据此判断页面是否卡死
    alive: Option<Instant>,
    /// 截图翻译识别出的原文，换用另一种翻译方式时重翻，不再识别（M26 规则 16）；截图结束或复制译文后清掉
    tr_text: Option<String>,
    /// 框选改字时“用刚复制的图”是哪条记录
    clip: Option<i64>,
    /// 这次截图里第几次翻译：翻译中“换用…”加一，旧请求见它变了就中止、不再发增量（M26 规则 16）
    tr_seq: u64,
}

impl Session {
    /// 开始一次翻译（识别后首次或换用），返回它的序号。
    fn next_tr(&mut self) -> u64 {
        self.tr_seq += 1;
        self.tr_seq
    }
}

/// 按下截图快捷键时怎么处理（M23 规则 1）。
#[derive(Debug, PartialEq)]
pub enum Press {
    /// 开始新的一次（含重置卡住的旧会话）
    Begin,
    /// 上一次还在冻结或提示条里，忽略本次按键
    Ignore,
    /// 遮罩已全部上屏：再按一次快捷键退出截图，同 Esc
    Exit,
}

impl Session {
    /// 开始一次截图；已在进行中返回 false（连按快捷键只认第一次）。
    #[cfg(test)]
    pub fn try_begin(&mut self) -> bool {
        self.try_begin_at(Instant::now(), false) == Press::Begin
    }

    /// 按下截图快捷键（M23 规则 1）。进行中的会话在两种情况下视为已结束，重置后开始新的：
    /// 超过 `STALE` 仍未全部上屏；已全部上屏但遮罩丢了（`lost`：某块屏的遮罩已不在或已隐藏）。
    /// 已全部上屏、遮罩都在时返回 `Exit`，会话不动，由调用方结束；冻结中、未全部上屏或提示条模式里忽略。
    pub fn try_begin_at(&mut self, now: Instant, lost: bool) -> Press {
        if self.active {
            if self.all_ready() {
                if !lost {
                    return Press::Exit;
                }
            } else if !self
                .started
                .is_some_and(|t| now.saturating_duration_since(t) > STALE)
            {
                return Press::Ignore;
            }
            self.end();
        }
        self.active = true;
        self.generation += 1;
        self.started = Some(now);
        Press::Begin
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 后台线程开始时记下的代数仍是当前这次截图。
    pub fn is_current(&self, generation: u64) -> bool {
        self.active && self.generation == generation
    }

    fn capturing(&self, generation: u64) -> bool {
        self.is_current(generation) && !self.toast
    }

    fn showing_toast(&self, generation: u64) -> bool {
        self.is_current(generation) && self.toast
    }

    fn toast_expired(&self, now: Instant) -> bool {
        self.toast
            && self
                .started
                .is_some_and(|t| now.saturating_duration_since(t) > STALE)
    }

    pub fn set_frames(&mut self, f: Vec<Screen>) {
        self.ready = vec![false; f.len()];
        self.frames = f;
    }

    /// 第 `i` 块屏的位置与缩放；冻结图已释放时为 `None`。
    pub fn screen(&self, i: usize) -> Option<((f64, f64), f64)> {
        self.frames.get(i).map(|f| (f.origin, f.scale))
    }

    /// 第 `i` 块屏的显示器 id 与缩放（录屏）；冻结图已释放时为 `None`。
    pub fn screen_target(&self, i: usize) -> Option<(u32, f64)> {
        self.frames.get(i).map(|f| (f.id, f.scale))
    }

    /// 第 `i` 块屏的位置与尺寸（原生单位，同 `place`）：录屏边框铺满该屏。
    pub fn screen_bounds(&self, i: usize) -> Option<((f64, f64), (f64, f64))> {
        self.frames.get(i).map(|f| (f.origin, f.size))
    }

    /// 原生底图和局部读取共享同一份只读像素。旧请求不能读取下一次截图。
    fn pixels(&self, generation: u64, i: usize) -> Option<Pixels> {
        if !self.is_current(generation) || !self.payloads.get(i)?.native {
            return None;
        }
        self.frames.get(i)?.pixels.clone()
    }

    /// 网页底图直接移交原始缓冲区，尺寸由启动载荷携带。
    pub fn take_frame(&mut self, generation: u64, i: usize) -> Option<Vec<u8>> {
        if !self.is_current(generation) || self.payloads.get(i).is_some_and(|p| p.native) {
            return None;
        }
        Some(self.frames.get_mut(i)?.pixels.take()?.into_bytes())
    }

    /// 已全部上屏的遮罩个数；没有全部上屏时为 0（`begin` 据此检查遮罩是否还在）。
    pub fn shown_overlays(&self) -> usize {
        if self.all_ready() {
            self.ready.len()
        } else {
            0
        }
    }

    pub fn set_payloads(&mut self, p: Vec<BeginPayload>) {
        self.payloads = p;
    }

    /// 第 `i` 块屏的 `shot-begin` 载荷；已上屏的屏返回 `None`，免得前端推拉两路各处理一次。
    pub fn payload(&self, i: usize) -> Option<BeginPayload> {
        if self.ready.get(i).copied().unwrap_or(true) {
            return None;
        }
        self.payloads.get(i).cloned()
    }

    /// 结束并释放冻结图（每屏几十 MB）；代数保留。返回还没交还键盘的截图前前台窗口。
    pub fn end(&mut self) -> Option<isize> {
        let previous = self.previous_window;
        *self = Self {
            generation: self.generation,
            ..Self::default()
        };
        previous
    }

    /// 只结束 `generation` 这一次截图，返回值同 `end`；不是当前这次（上一次截图迟到的退出）时什么也不做，返回 `Err`。
    pub fn end_if_current(&mut self, generation: u64) -> Result<Option<isize>, ()> {
        if self.is_current(generation) {
            Ok(self.end())
        } else {
            Err(())
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// 遮罩页心跳；不是当前这次截图（上一次的页面迟到的心跳）时忽略。
    pub fn alive(&mut self, generation: u64, now: Instant) {
        if self.is_current(generation) {
            self.alive = Some(now);
        }
    }

    /// 看门狗：`generation` 这次截图已有屏上屏（不在提示条模式）、距最后一次心跳超过 `STALE`，
    /// 视为遮罩页卡死或崩溃（M23 规则 1）。提示条模式已释放就绪状态，不判。
    pub fn unresponsive_at(&self, generation: u64, now: Instant) -> bool {
        self.is_current(generation)
            && self.ready.iter().any(|r| *r)
            && self
                .alive
                .is_some_and(|t| now.saturating_duration_since(t) > STALE)
    }

    fn all_ready(&self) -> bool {
        !self.ready.is_empty() && self.ready.iter().all(|r| *r)
    }

    /// 只接受当前截图中每块屏第一次就绪。返回是否刚好全部就绪。
    pub fn mark_ready(&mut self, generation: u64, i: usize) -> Option<bool> {
        if !self.capturing(generation) || *self.ready.get(i)? {
            return None;
        }
        self.ready[i] = true;
        Some(self.all_ready())
    }

    /// 认领本次截图的输出；已有动作在执行或已完成时返回 false。
    pub fn claim_finish(&mut self) -> bool {
        !std::mem::replace(&mut self.finishing, true)
    }

    /// 动作失败：放开认领，用户可以重试。
    pub fn release_finish(&mut self) {
        self.finishing = false;
    }

    /// 动作已完成，遮罩进入提示条模式：释放冻结图，会话保持进行中，提示条期间按快捷键不会把提示条截进去。
    /// 计时从现在重新算：前端没调 `shot_cancel` 时，`STALE` 之后的快捷键照常开始新的一次。
    /// 返回截图前的前台窗口并清掉它：键盘只还一次，之后 `shot_cancel` 不会把用户已切去的应用又切回来。
    pub fn finish(&mut self, now: Instant) -> Option<isize> {
        self.toast = true;
        self.frames.clear();
        self.payloads.clear();
        self.ready.clear();
        self.started = Some(now);
        // 冻结图已释放，之后的 shot_finish 因取不到帧被拒绝
        self.finishing = false;
        self.tr_text = None;
        self.previous_window.take()
    }
}

/// `shot-begin` 的载荷，前端 `src/api/types.ts` 与之对应。
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BeginPayload {
    index: usize,
    /// 本次截图的代数，前端调 `shot_ready` 时带回
    generation: u64,
    /// 取帧前就能校准选区坐标。
    pixels: (u32, u32),
    native: bool,
    /// 与该屏相交的窗口，由前到后，供吸附
    rects: Vec<LRect>,
    /// 只有光标所在那块屏有值
    cursor: Option<(f64, f64)>,
    scale: f64,
    /// 设置“保存截图时同时复制”，工具栏提示用
    save_copy: bool,
    /// `"shot"` 截图 / `"rec"` 录屏（M24）/ `"edit"` 框选改字
    mode: &'static str,
    /// 设置“录制系统声音”，录屏工具栏开关的初值
    system_audio: bool,
    /// 设置“录制麦克风”；本机不支持（macOS 15 以下）为 `None`，开关不可用
    microphone: Option<bool>,
    /// 录屏输出缩放（按设置“录屏清晰度”与该屏缩放），尺寸标签按它显示输出像素（M24 规则 3）
    rec_scale: f64,
    /// 设置“录屏帧率”，尺寸标签后缀用
    rec_fps: u32,
    /// 改字可用：工具条有“改字”，按 E 也行
    edit: bool,
    /// 改字快捷键的显示（框选改字的提示用；没设为空）
    edit_key: String,
}

/// 框选改字的“用刚复制的图”卡片：缩略图（asset URL）和原图尺寸。是哪条记录只记在会话里
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Clip {
    thumb: Option<String>,
    w: u32,
    h: u32,
}

/// 遮罩用途：截图（M23）、选录屏区域（M24）或框选改字（主按钮是“改字”，其余同截图）。
#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Shot,
    Rec,
    Edit,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Shot => "shot",
            Mode::Rec => "rec",
            Mode::Edit => "edit",
        }
    }
}

/// 麦克风开关的载荷：只在 macOS 15 及以上可用（`captureMicrophone`），否则为 `None`（M24）。
pub fn mic_option(macos_major: Option<u32>, setting: bool) -> Option<bool> {
    macos_major.is_some_and(|v| v >= 15).then_some(setting)
}

/// `shot-need-permission` 的载荷，发给面板：系统设置那一页的名字与遮罩用途（权限框标题按它选）。
#[derive(Serialize, Clone)]
struct NeedPermission {
    pane: &'static str,
    mode: &'static str,
}

pub fn overlay_index(label: &str) -> Option<usize> {
    label.strip_prefix(LABEL_PREFIX)?.parse().ok()
}

fn label(i: usize) -> String {
    format!("{LABEL_PREFIX}{i}")
}

pub fn session(app: &AppHandle) -> MutexGuard<'_, Session> {
    app.state::<AppState>()
        .inner()
        .shot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// 系统设置“隐私与安全性”里屏幕录制那一页的名字：macOS 15 起改叫“录屏与系统录音”。
pub fn screen_capture_pane(macos_major: Option<u32>) -> &'static str {
    if macos_major.is_some_and(|v| v >= 15) {
        crate::locale::text("录屏与系统录音", "Screen & System Audio Recording")
    } else {
        crate::locale::text("屏幕录制", "Screen Recording")
    }
}

/// 快捷键入口。主线程调用。
pub fn begin(app: &AppHandle, mode: Mode) {
    // 健康管家的浮层先藏起来，不进冻结的画面（M35 规则 11）
    crate::health_window::hide_now(app);
    // 长截图进行中：截图（录屏）快捷键等同回车，完成长截图（M23 规则 13）
    if crate::longshot::active() {
        return crate::longshot::stop(true);
    }
    // 录制中不开遮罩（M24）：录屏快捷键在录制中已改为停止，到这里的只有截图快捷键
    if crate::rec::is_recording(app) {
        log::info!("{} 录屏中，不开始", mode.as_str());
        crate::rec::frame_note(
            app,
            crate::locale::text(
                "正在录屏，停止录制后再截图",
                "Stop recording before taking a screenshot.",
            ),
        );
        return;
    }
    let granted = xpaste_platform::screen_capture_granted();
    let panel_shown = app
        .get_webview_window("panel")
        .is_some_and(|w| w.is_visible().unwrap_or(false));
    // 截图时面板不隐藏，跟屏上其他内容一样截进去，截完键盘回到面板（M23 规则 1）；
    // 录屏照旧先藏起面板，设置或确认框开着时除外（M15 交互规则 4）
    let hide_panel = panel_shown && mode == Mode::Rec && !keeps_panel(app);
    // 截完只在开始时键盘就在面板上才还给面板：对话框开着、用户已切到别的应用时不把键盘抢回来
    PANEL_HAD_KEY.store(
        panel_shown
            && app
                .get_webview_window("panel")
                .is_some_and(|w| crate::panel::has_key(&w)),
        Ordering::SeqCst,
    );
    // 已全部上屏的遮罩被关掉或隐藏了（Windows 上 Alt+F4 已拦下，这里兜底）：会话不会再结束，重新开始
    let shown = session(app).shown_overlays();
    let lost = (0..shown).any(|i| {
        !app.get_webview_window(&label(i))
            .is_some_and(|w| w.is_visible().unwrap_or(false))
    });
    let (generation, stale) = {
        let mut s = session(app);
        let was_active = s.is_active();
        match s.try_begin_at(Instant::now(), lost) {
            Press::Begin => {}
            Press::Ignore => {
                log::info!("shot 上一次截图仍在进行，忽略本次按键");
                return;
            }
            // 先于权限检查：截图期间权限被撤销，快捷键也能退出屏上的遮罩
            Press::Exit => {
                let generation = s.generation();
                let previous = s.end();
                drop(s);
                log::info!("shot 再按快捷键，退出截图");
                return after_end(app, generation, previous);
            }
        }
        // 没有屏幕录制权限：不显示遮罩，改由面板提示授权（M23 规则 2）。刚开始的会话撤掉，卡住的旧遮罩一并撤下
        if !granted {
            let generation = s.generation();
            s.end();
            drop(s);
            if was_active {
                hide_overlays(app, generation);
            }
            // 改字还能拖图、粘贴、挑最近的图：直接开空白窗口
            if mode == Mode::Edit {
                log::info!("edit 缺少屏幕录制权限，打开空白窗口");
                return crate::textedit::open_bg(app, Source::Blank);
            }
            log::info!("{} 缺少屏幕录制权限，提示授权", mode.as_str());
            crate::panel::show(app, None, crate::panel::Trigger::Hotkey);
            events::emit_to(
                app,
                "panel",
                events::SHOT_NEED_PERMISSION,
                NeedPermission {
                    pane: screen_capture_pane(xpaste_platform::macos_version()),
                    mode: mode.as_str(),
                },
            );
            return;
        }
        // Windows 上本进程窗口（面板、刚点过的贴图）在前台时，foreground_window 取最后一个外部前台窗口；
        // 取不到时（前台切换钩子没装上）面板开着就用面板唤起时记下的那个，面板没开时那个值可能早已过期，不用
        #[cfg(target_os = "macos")]
        let previous = xpaste_platform::current_paste_window();
        #[cfg(windows)]
        let previous = xpaste_platform::foreground_window();
        s.previous_window = previous.or_else(|| {
            Some(
                app.state::<AppState>()
                    .previous_window
                    .load(Ordering::Relaxed),
            )
            .filter(|&h| panel_shown && h != 0)
        });
        (s.generation(), was_active)
    };
    // 上一次卡住的会话：已上屏的遮罩还盖在屏上，先撤下，不然会被截进去
    if stale {
        log::info!(
            "shot 上次截图卡住（遮罩丢失或 {}s 内未全部上屏），重新开始",
            STALE.as_secs()
        );
        hide_overlays(app, generation);
    }
    // 面板不能被截进去
    if hide_panel {
        crate::panel::hide(app);
    }
    // 菜单开着时按的快捷键：菜单留着一起截进去，冻结完再关（M17 规则 7）
    xpaste_platform::hold_menus();
    // 晾衣绳、传送带、搅拌机照常截进去：屏幕上看到什么就截到什么（同系统截图）
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        freeze(&app, generation, hide_panel || stale, mode)
    });
}

/// 每个进程首次上屏后在后台预加载系统识别模型（首次加载要几秒），之后第一次按 O 不再等。
/// 只识别一张内存里生成的白图，不碰屏幕像素；不在启动时做，不截图的人不付这个开销。
fn warm_ocr() {
    static WARMED: std::sync::Once = std::sync::Once::new();
    WARMED.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("shot-ocr-warm".into())
            .spawn(|| {
                xpaste_platform::lower_thread_priority();
                if !xpaste_platform::ocr_available() {
                    return;
                }
                let mut png = Vec::new();
                if let Err(e) = image::RgbaImage::from_pixel(8, 8, image::Rgba([255; 4]))
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                {
                    return log::debug!("shot 预加载识别模型：生成白图失败：{e}");
                }
                let t = Instant::now();
                if let Err(e) = xpaste_platform::ocr_png_bytes(&png, 64) {
                    log::debug!("shot 预加载识别模型失败：{e:?}");
                }
                log::info!("shot 预加载识别模型 {}ms", t.elapsed().as_millis());
            });
        if let Err(e) = spawned {
            log::debug!("shot 预加载识别模型：启动线程失败：{e}");
        }
    });
}

/// `settle`：刚隐藏过窗口（面板或上次的遮罩），冻结前先等它们撤下。
fn freeze(app: &AppHandle, generation: u64, settle: bool, mode: Mode) {
    if settle {
        // ponytail: 固定等 50 ms 让窗口服务器撤下窗口；冻结图里仍出现面板时改为等隐藏生效的回调
        std::thread::sleep(Duration::from_millis(50));
    }
    let t = Instant::now();
    let frozen = xpaste_platform::freeze_displays();
    #[cfg(target_os = "macos")]
    xpaste_platform::close_menus();
    // Windows 上菜单属于主线程，切过去关
    #[cfg(windows)]
    let _ = app.run_on_main_thread(xpaste_platform::close_menus);
    let frames = match frozen {
        Ok(f) if !f.is_empty() => f,
        Ok(_) => {
            log::warn!("截图时没有可冻结的显示器");
            return end_if_current(app, generation);
        }
        Err(e) => {
            log::warn!("冻结屏幕失败：{e}");
            return end_if_current(app, generation);
        }
    };
    let rects = xpaste_platform::window_rects();
    log::info!(
        "shot 冻结 {} 屏 {}ms",
        frames.len(),
        t.elapsed().as_millis()
    );
    let points = POINTS;
    // macOS 上 tao 的光标按主屏缩放成物理像素（见 panel::monitor_contains），除以主屏（frames[0]）缩放换回点
    let k = if points { frames[0].scale } else { 1.0 };
    let cursor = app
        .cursor_position()
        .ok()
        .and_then(|c| cursor_on(&frames, (c.x / k, c.y / k), points));
    let (save_copy, system_audio, microphone, rec_quality, rec_fps) = {
        let st = app.state::<AppState>();
        let s = st.settings();
        (
            s.shot_save_copy,
            s.rec_system_audio,
            mic_option(xpaste_platform::macos_version(), s.rec_microphone),
            s.rec_quality,
            s.rec_fps,
        )
    };
    let edit = crate::textedit::on(app);
    let edit_key = if mode == Mode::Edit {
        crate::hotkey::label(&app.state::<AppState>().settings().edit_hotkey)
    } else {
        String::new()
    };
    let payloads: Vec<BeginPayload> = frames
        .iter()
        .enumerate()
        .map(|(i, f)| BeginPayload {
            index: i,
            generation,
            pixels: f.px,
            native: false,
            rects: rects
                .iter()
                .filter_map(|r| to_local(r, f, points))
                .collect(),
            cursor: cursor.filter(|(j, _)| *j == i).map(|(_, p)| p),
            scale: f.scale,
            save_copy,
            mode: mode.as_str(),
            system_audio,
            microphone,
            rec_scale: xpaste_platform::record::output_scale(rec_quality, f.scale),
            rec_fps,
            edit,
            edit_key: edit_key.clone(),
        })
        .collect();
    // 显示器比遮罩多（启动后接了新屏）：补建，等页面加载完。新遮罩仍可能赶不上下面推送的事件
    // （前端注册监听要走一次 IPC），所以载荷也存进会话，由前端注册好监听后用 `shot_begin_payload` 拉取。
    // 显示器变少时多出来的遮罩留着不用：tauri-nspanel 按标签持有 NSPanel，销毁后同名重建会重复释放
    for rx in ensure_overlays(app, frames.len()) {
        let _ = rx.recv_timeout(Duration::from_secs(5));
    }
    // 摆位、安装底图和发布载荷在主线程按顺序完成，避免旧任务重排新的窗口。
    on_main(app, move |app| {
        if !session(app).is_current(generation) {
            return;
        }
        let screens: Vec<Screen> = frames.into_iter().map(Screen::from).collect();
        let mut payloads = payloads;
        let setup = Instant::now();
        for (p, f) in payloads.iter_mut().zip(&screens) {
            let Some(w) = app.get_webview_window(&label(p.index)) else {
                return end_if_current(app, generation);
            };
            if let Err(e) = place(&w, f.origin, f.size) {
                log::warn!("摆放遮罩失败：{e}");
                return end_if_current(app, generation);
            }
            #[cfg(target_os = "macos")]
            {
                p.native = f
                    .pixels
                    .as_ref()
                    .is_some_and(|pixels| pixels::native::install(&w, pixels));
                if !p.native {
                    log::warn!("shot 原生底图不可用，使用网页画布");
                }
            }
        }
        {
            let mut s = session(app);
            if !s.is_current(generation) {
                return;
            }
            s.cursor = cursor.map(|(i, _)| i);
            s.set_frames(screens);
            s.set_payloads(payloads.clone());
        }
        log::info!(
            "shot 推送载荷 {} 屏 代 {generation} 原生 {} 屏 摆位及底图 {}ms",
            payloads.len(),
            payloads.iter().filter(|p| p.native).count(),
            setup.elapsed().as_millis()
        );
        for p in payloads {
            events::emit_to(app, &label(p.index), events::SHOT_BEGIN, p);
        }
    });
}

/// 在锁外读选区。耗时的缩小期间如果用户已退出，丢弃结果。
pub fn read_pixels(
    app: &AppHandle,
    generation: u64,
    i: usize,
    rect: [u32; 4],
    size: [u32; 2],
) -> Option<Vec<u8>> {
    let pixels = session(app).pixels(generation, i)?;
    let bytes = pixels.read(rect, size)?;
    session(app).capturing(generation).then_some(bytes)
}

/// 框选改字的“用刚复制的图”卡片，遮罩上屏后才来取（读文件头可能慢）；顺便在会话里记下是哪条记录。
/// 剪切板里不是图片、采集管道没收下、读不出尺寸的没有卡片。
pub fn edit_card(app: &AppHandle, generation: u64) -> Option<Clip> {
    if !session(app).is_current(generation) || !crate::textedit::on(app) {
        return None;
    }
    let key = crate::meme::clip_image(app)?;
    let state = app.state::<AppState>();
    let path = crate::record_image::path_of(&state, key.id, key.file)?;
    let (w, h) = crate::textedit::dims(&path)?;
    let thumb = clip_thumb(key.file, state.store().live_summary(key.id).ok()??.thumb);
    let mut s = session(app);
    if !s.is_current(generation) {
        return None;
    }
    s.clip = Some(key.id);
    Some(Clip { thumb, w, h })
}

/// 记录的缩略图是它的第一个文件的：要打开的是后面的文件（第一个不是图片）时不用它。
fn clip_thumb(file: Option<u32>, thumb: Option<String>) -> Option<String> {
    let thumb = thumb.filter(|_| file.unwrap_or(0) == 0)?;
    Some(crate::assets::asset_url(Path::new(&thumb)))
}

/// 只结束 `generation` 这一次截图（`shot_cancel`、冻结失败）：上一次截图迟到的退出（提示条、淡出计时）
/// 不能结束新的一次。其余同 `end`。
pub fn end_if_current(app: &AppHandle, generation: u64) {
    let Ok(previous) = session(app).end_if_current(generation) else {
        return;
    };
    after_end(app, generation, previous);
}

/// 遮罩铺满整块屏（含菜单栏）。录屏边框、贴图、表情包、改字、翻译卡片等也用：`origin`、`size` 是内容区（客户区）
/// 在屏幕上的位置和尺寸，Windows 上带系统阴影的窗口由 `set_window_rect` 补上看不见的阴影边，不会小一圈、也不偏。
/// 在主线程上调用时当场摆好并返回失败（调用方据此清理）；在别的线程调用时排进事件循环、不等它，失败只记日志。
pub(crate) fn place(w: &WebviewWindow, origin: (f64, f64), size: (f64, f64)) -> tauri::Result<()> {
    // 位置和尺寸一次改完（贴图滚轮缩放时先改尺寸、再挪位置会看到窗口跳一下，M23 规则 9）。
    // 句柄在主线程上取：在别的线程取要同步等主线程，主线程正等这个线程时会卡死
    let win = w.clone();
    let set = move || -> tauri::Result<()> {
        #[cfg(target_os = "macos")]
        set_frame_top_left(win.ns_window()? as usize, origin, size);
        #[cfg(not(target_os = "macos"))]
        {
            let h = win.hwnd()?;
            let (x, y) = (origin.0 as i32, origin.1 as i32);
            let (cx, cy) = (size.0 as u32 as i32, size.1 as u32 as i32);
            xpaste_platform::set_window_rect(h.0 as isize, x, y, cx, cy);
        }
        Ok(())
    };
    // tauri 的事件循环跑在进程主线程上，Rust 给主线程起名 "main"
    if std::thread::current().name() == Some("main") {
        return set();
    }
    let label = w.label().to_string();
    w.run_on_main_thread(move || {
        if let Err(e) = set() {
            log::warn!("摆放窗口 {label} 失败：{e}");
        }
    })
}

/// macOS：按左上角原点的全局坐标（点，y 向下，原点在主屏左上角，与 tauri 的 LogicalPosition 相同）
/// 一次设好窗口框。Cocoa 的屏幕坐标原点在主屏左下角、y 向上，用主屏（`screens[0]`，带菜单栏的那块）高度翻转。
/// 用到它的窗口都没有标题栏（decorations(false)），窗口框即内容区。只在主线程调用。
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)] // 同 panel::animate_alpha
fn set_frame_top_left(ns: usize, origin: (f64, f64), size: (f64, f64)) {
    use tauri_nspanel::cocoa::base::{YES, id, nil};
    use tauri_nspanel::cocoa::foundation::{NSPoint, NSRect, NSSize};
    use tauri_nspanel::objc::{class, msg_send, sel, sel_impl};
    unsafe {
        let screens: id = msg_send![class!(NSScreen), screens];
        let primary: id = msg_send![screens, firstObject];
        if primary == nil {
            return;
        }
        let screen: NSRect = msg_send![primary, frame];
        let rect = NSRect::new(
            NSPoint::new(origin.0, screen.size.height - origin.1 - size.1),
            NSSize::new(size.0, size.1),
        );
        let _: () = msg_send![ns as id, setFrame: rect display: YES];
    }
}

/// 遮罩与录屏边框的层级：在菜单栏之上
#[cfg(target_os = "macos")]
pub(crate) const NS_SCREEN_SAVER_WINDOW_LEVEL: i32 = 1000;

/// 文字标注输入期间遮罩的层级（`NSStatusWindowLevel`）：仍压住菜单栏（24）和 Dock（20），
/// 第三方输入法在自己进程里画的、层级更高的候选窗能露出来（M23 规则 6）。
#[cfg(target_os = "macos")]
const NS_STATUS_WINDOW_LEVEL: i32 = 25;

/// 文字标注开始、组字更新（`typing`）与结束输入时调：输入期间把这块遮罩降到 `NS_STATUS_WINDOW_LEVEL`，
/// 再把本进程里的输入法窗口抬到遮罩之上（系统拼音的候选窗就在本进程里），结束时遮罩升回。
/// Windows 上遮罩是普通置顶窗口，没有这么高的层级，暂不处理；候选窗是否被盖住待真机确认。
pub fn typing(app: &AppHandle, i: usize, typing: bool) {
    #[cfg(target_os = "macos")]
    on_main(app, move |app| {
        use tauri_nspanel::ManagerExt;
        if let Ok(p) = app.get_webview_panel(&label(i)) {
            p.set_level(if typing {
                NS_STATUS_WINDOW_LEVEL
            } else {
                NS_SCREEN_SAVER_WINDOW_LEVEL
            });
            // 同层级里排到最前，压住同为 25 的状态栏图标
            p.order_front_regardless();
        }
        if typing {
            raise_ime_windows(app);
        }
    });
    #[cfg(not(target_os = "macos"))]
    let _ = (app, i, typing);
}

/// 系统自带的输入法（拼音等）把候选窗画在打字的应用自己的进程里，层级只有 20，比菜单栏还低，
/// 遮罩降到 25 也盖得住它（真机实测）。这里把本进程里不是 Tauri 窗口、层级低于遮罩的窗口抬到遮罩之上。
/// 候选窗在第一个按键时才建、每次选字可能复位层级，所以组字的每次更新都调一遍。主线程调用。
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)] // 同 panel::animate_alpha
fn raise_ime_windows(app: &AppHandle) {
    use tauri_nspanel::cocoa::base::id;
    use tauri_nspanel::objc::{class, msg_send, sel, sel_impl};
    let ours: Vec<usize> = app
        .webview_windows()
        .values()
        .filter_map(|w| w.ns_window().ok())
        .map(|p| p as usize)
        .collect();
    unsafe {
        let ns_app: id = msg_send![class!(NSApplication), sharedApplication];
        let windows: id = msg_send![ns_app, windows];
        let n: usize = msg_send![windows, count];
        for k in 0..n {
            let w: id = msg_send![windows, objectAtIndex: k];
            let level: isize = msg_send![w, level];
            let visible: bool = msg_send![w, isVisible];
            // 状态栏图标的窗口是 25，不在此列
            if ours.contains(&(w as usize)) || level >= NS_STATUS_WINDOW_LEVEL as isize || !visible
            {
                continue;
            }
            let _: () = msg_send![w, setLevel: (NS_STATUS_WINDOW_LEVEL + 1) as isize];
            let name: id = msg_send![w, className];
            let name: *const std::os::raw::c_char = msg_send![name, UTF8String];
            log::info!(
                "shot 抬高输入法窗口 {} 层级 {level}",
                std::ffi::CStr::from_ptr(name).to_string_lossy()
            );
        }
    }
}

/// 补齐 `shot-0` … `shot-<n-1>`；返回新建窗口的页面加载完成信号。
fn ensure_overlays(app: &AppHandle, n: usize) -> Vec<mpsc::Receiver<()>> {
    (0..n)
        .filter(|&i| app.get_webview_window(&label(i)).is_none())
        .filter_map(|i| {
            let (tx, rx) = mpsc::channel();
            match build_overlay(app, i, tx) {
                Ok(()) => Some(rx),
                Err(e) => {
                    log::warn!("创建遮罩 {i} 失败：{e}");
                    None
                }
            }
        })
        .collect()
}

fn build_overlay(app: &AppHandle, i: usize, loaded: mpsc::Sender<()>) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::new(app, label(i), WebviewUrl::App("shot.html".into()))
        // 平台层 window_rects 按标题排除本进程窗口
        .title("xpaste-shot")
        .theme(crate::panel::current_theme(app))
        .visible(false)
        .focused(false)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        // Windows：Win+↑ 最大化会把客户区缩到工作区、坐标对不上冻结的画面；Win+↓ 最小化后截图还在进行
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        // 非键盘焦点屏上的第一下点击也要生效
        .accept_first_mouse(true)
        // 页面在隐藏时接收启动事件，保持响应直到窗口上屏。
        .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
        .on_page_load(move |_, p| {
            if p.event() == PageLoadEvent::Finished {
                let _ = loaded.send(());
            }
        })
        .build()?;
    #[cfg(target_os = "macos")]
    on_main(app, move |_| {
        if let Err(e) = to_overlay_panel(&w, NS_SCREEN_SAVER_WINDOW_LEVEL) {
            log::warn!("遮罩转换 NSPanel 失败：{e}");
        }
    });
    #[cfg(not(target_os = "macos"))]
    crate::trcard::off_alt_tab(app, &w);
    Ok(())
}

/// 不激活应用的 NSPanel，进入任何空间与全屏应用；`level` 为窗口层级：遮罩与录屏边框在菜单栏之上
/// （`NS_SCREEN_SAVER_WINDOW_LEVEL`），划词卡片同贴图（`NSFloatingWindowLevel`，3）。主线程调用；每个窗口只能调一次。
#[cfg(target_os = "macos")]
#[allow(deprecated)] // cocoa 已弃用，但 tauri-nspanel 公开的就是它的类型
pub(crate) fn to_overlay_panel(w: &WebviewWindow, level: i32) -> tauri::Result<()> {
    use tauri_nspanel::WebviewWindowExt;
    use tauri_nspanel::cocoa::{
        appkit::{NSWindow, NSWindowCollectionBehavior as B},
        base::id,
    };
    let mask = unsafe { (w.ns_window()? as id).styleMask() }.bits() as i32;
    let panel = w.to_panel()?;
    panel.set_style_mask(mask | crate::panel::NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL);
    panel.set_level(level);
    panel.set_collection_behaviour(
        B::NSWindowCollectionBehaviorCanJoinAllSpaces
            | B::NSWindowCollectionBehaviorFullScreenAuxiliary
            | B::NSWindowCollectionBehaviorStationary,
    );
    Ok(())
}

/// 启动时为每块显示器建好隐藏的遮罩，免得截图时现建 webview。
pub fn prewarm(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = pixels::native::pressure();
    let n = app.available_monitors().map_or(1, |m| m.len().max(1));
    let made = ensure_overlays(app, n).len();
    log::info!("shot 预建遮罩 {made} 个");
}

/// 遮罩可以框选（`shot_ready`）：上屏；第一屏启动看门狗，全部就绪后光标所在屏拿键盘焦点。
pub fn ready(app: &AppHandle, generation: u64, i: usize) -> bool {
    let (first, all, key, started, preload) = {
        let mut s = session(app);
        let first = !s.ready.iter().any(|r| *r);
        let Some(all) = s.mark_ready(generation, i) else {
            log::info!("shot 遮罩 {i} 就绪但不是当前这次（代 {generation}），忽略");
            return false;
        };
        s.alive(generation, Instant::now());
        (
            first,
            all,
            s.cursor.unwrap_or(0),
            s.started,
            s.payloads.first().is_some_and(|p| p.mode != "rec"),
        )
    };
    if first {
        watch(app, generation);
    }
    on_main(app, move |app| {
        if !session(app).capturing(generation) {
            return;
        }
        show_overlay(app, i, false);
        if all {
            show_overlay(app, key, true);
            if let Some(t) = started {
                log::info!("shot 上屏 {}ms", t.elapsed().as_millis());
            }
            #[cfg(target_os = "macos")]
            let preload = {
                let pressure = pixels::native::pressure();
                log::info!("shot 内存压力 {pressure}");
                preload && !matches!(pressure, "warning" | "critical")
            };
            if preload {
                warm_ocr();
            }
        }
    });
    true
}

/// `shot_alive`：遮罩页心跳。返回本次截图是否仍在进行；已结束（再按快捷键、看门狗）时前端放掉像素、停止心跳。
pub fn alive(app: &AppHandle, generation: u64) -> bool {
    let mut s = session(app);
    s.alive(generation, Instant::now());
    s.is_current(generation)
}

/// 第一屏就绪后开始计时。部分或全部上屏后心跳停止、提示条未关闭时回收窗口。
fn watch(app: &AppHandle, generation: u64) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("shot-watch".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let previous = {
                    let mut s = session(&app);
                    if !s.is_current(generation) {
                        return;
                    }
                    let now = Instant::now();
                    if s.toast_expired(now) {
                        let previous = s.end();
                        drop(s);
                        return after_end(&app, generation, previous);
                    }
                    if !s.unresponsive_at(generation, now) {
                        continue;
                    }
                    s.end()
                };
                log::warn!("shot 遮罩页 3 s 无响应，撤下遮罩");
                after_end(&app, generation, previous);
                // 卡死的页面不会再回应 shot-begin，还拿着冻结帧（M23 规则 11）：重新加载，下次截图照常。
                // 窗口与标签不变，NSPanel 不重建（同 overlay_crashed）
                return on_main(&app, move |app| {
                    if session(app).generation() != generation {
                        return;
                    }
                    for (l, w) in app.webview_windows() {
                        if let Some(i) = overlay_index(&l)
                            && let Err(e) = w.reload()
                        {
                            log::warn!("重新加载遮罩 {i} 失败：{e}");
                        }
                    }
                });
            }
        });
    if let Err(e) = spawned {
        log::warn!("shot 启动看门狗失败：{e}");
    }
}

/// 主线程调用。macOS 上不激活应用，前台应用保持不变。
fn show_overlay(app: &AppHandle, i: usize, focus: bool) {
    let Some(w) = app.get_webview_window(&label(i)) else {
        return;
    };
    let shown = (|| -> tauri::Result<()> {
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            let panel = app.get_webview_panel(&label(i));
            // 上一次截图在文字输入中途结束时，层级还停在 `typing` 降下的那档
            if let Ok(p) = &panel {
                p.set_level(NS_SCREEN_SAVER_WINDOW_LEVEL);
            }
            match panel {
                // orderFrontRegardless + makeKeyWindow
                Ok(p) if focus => p.show(),
                Ok(p) => p.order_front_regardless(),
                Err(_) => w.show()?,
            }
            if focus {
                w.as_ref().set_focus()?;
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            w.show()?;
            if focus {
                w.set_focus()?;
            }
        }
        Ok(())
    })();
    if let Err(e) = shown {
        log::warn!("显示遮罩 {i} 失败：{e}");
    }
}

/// 隐藏全部遮罩并释放冻结图。Windows 上把键盘还给截图前的前台窗口（Esc / 右键 / 工具栏退出），
/// 不然系统按 z 序交给下一个窗口，可能是贴图；macOS 只记录窗口编号，不主动激活。
pub fn end(app: &AppHandle) {
    let (generation, previous) = {
        let mut s = session(app);
        (s.generation(), s.end())
    };
    after_end(app, generation, previous);
}

/// 遮罩页面的内容进程崩溃（macOS）：页面不会再上屏或退出，会话会一直进行中、截图快捷键失灵。
/// 结束本次截图，并重新加载页面供下次使用（M23 规则 1）。
#[cfg(target_os = "macos")]
pub fn overlay_crashed(w: &tauri::Webview) {
    // 沙盒里 WebKit 服务启动失败会在一秒内反复重载，甚至阻塞退出。
    #[cfg(feature = "mas")]
    if !crate::panel::page_ready() {
        static RETRIES: AtomicU64 = AtomicU64::new(0);
        let attempts = RETRIES.fetch_add(1, Ordering::Relaxed);
        if attempts >= 6 {
            if attempts == 6 {
                log::error!("WebKit 启动连续失败，停止重载并退出");
                w.app_handle().exit(1);
            }
            return;
        }
    }
    let Some(i) = overlay_index(w.label()) else {
        // 注册了这个回调后 tauri 不再替别的窗口重新加载：面板、划词卡片、晾衣绳、贴图也在这里重载。
        // 晾衣绳只有页面会要求收起，页面没了就先收起，免得透明窗口一直挡在屏幕边上
        log::warn!("{} 页面进程退出，重新加载", w.label());
        if w.label() == crate::line::LABEL {
            crate::line::hidden(w.app_handle());
        }
        if let Err(e) = w.reload() {
            log::warn!("重新加载 {} 失败：{e}", w.label());
        }
        return;
    };
    log::warn!("遮罩 {i} 页面进程退出，结束截图并重新加载");
    end(w.app_handle());
    if let Err(e) = w.reload() {
        log::warn!("重新加载遮罩 {i} 失败：{e}");
    }
}

/// 这次截图开始时键盘在面板上
static PANEL_HAD_KEY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `generation`：刚结束的那一次截图，在结束它的同一次加锁里取，不会误报给之后开始的新一次。
fn after_end(app: &AppHandle, generation: u64, previous: Option<isize>) {
    hide_overlays(app, generation);
    if panel_takes_key(app) {
        // 截图时没隐藏的面板：键盘回到面板（开着对话框就回到对话框），不还给原来的应用
        crate::panel::refocus(app);
    } else if let Some(h) = previous {
        // 排在 hide_overlays 之后：遮罩还拿着前台，本进程此刻是前台进程，系统允许切
        on_main(app, move |app| {
            if session(app).generation() == generation {
                xpaste_platform::activate_window(h);
            }
        });
    }
    // 后端结束的截图（再按快捷键、看门狗、Alt+F4）页面不知道：通知遮罩立即放掉冻结帧，
    // 不然马上再按快捷键时旧画面可能闪一下（M23 规则 11）。页面自己退出的（Esc）已放掉，收到后忽略
    for l in app.webview_windows().into_keys() {
        if overlay_index(&l).is_some() {
            events::emit_to(app, &l, events::SHOT_END, generation);
        }
    }
}

/// 截图（含录屏的选区与倒计时）进行中：期间面板失焦不隐藏（设置开着时面板留着，M15 交互规则 4）。
pub fn active(app: &AppHandle) -> bool {
    session(app).is_active()
}

/// 截完键盘回到面板：面板还在屏上，截图开始时键盘就在面板上
fn panel_takes_key(app: &AppHandle) -> bool {
    PANEL_HAD_KEY.load(Ordering::SeqCst)
        && app
            .get_webview_window("panel")
            .is_some_and(|w| w.is_visible().unwrap_or(false))
}

/// 从截图遮罩进长截图：面板（没开对话框时）收起，不拼进长图、不挡自动滚动，结束后键盘还给原应用（长截图全局占着回车、Esc、空格，
/// 留在屏上的面板也操作不了）
pub fn release_panel(app: &AppHandle) {
    if keeps_panel(app) {
        return;
    }
    PANEL_HAD_KEY.store(false, Ordering::SeqCst);
    if crate::panel::visible(app) {
        crate::panel::hide(app);
    }
}

/// 面板上开着设置或确认框：录屏也不隐藏面板。
fn keeps_panel(app: &AppHandle) -> bool {
    app.state::<AppState>().dialog_open.load(Ordering::SeqCst)
}

/// 隐藏全部遮罩，并撤销提示条模式的鼠标穿透，下次截图能点。
fn hide_overlays(app: &AppHandle, generation: u64) {
    on_main(app, move |app| {
        {
            let s = session(app);
            // 新会话仍在抓屏时也要撤掉旧窗口；已安装新底图则不能再清理。
            if s.generation() != generation && (s.toast || !s.frames.is_empty()) {
                return;
            }
        }
        for (l, w) in app.webview_windows() {
            if overlay_index(&l).is_none() {
                continue;
            }
            if let Err(e) = w.hide() {
                log::warn!("隐藏遮罩失败：{e}");
            }
            #[cfg(target_os = "macos")]
            pixels::native::clear(&w);
            if let Err(e) = w.set_ignore_cursor_events(false) {
                log::warn!("撤销遮罩鼠标穿透失败：{e}");
            }
        }
    });
}

/// 遮罩的输出（M23 规则 7）；翻译见 M26 规则 5；改字撤掉遮罩、带着图打开改字窗口。
#[derive(Debug, Clone, Copy)]
pub enum Action {
    Copy,
    Save,
    Ocr,
    Pin,
    Translate,
    Edit,
}

pub fn parse_action(h: &str) -> Option<Action> {
    Some(match h {
        "copy" => Action::Copy,
        "save" => Action::Save,
        "ocr" => Action::Ocr,
        "pin" => Action::Pin,
        "translate" => Action::Translate,
        "edit" => Action::Edit,
        _ => return None,
    })
}

/// `x-rect` 请求头：`x,y,w,h`，显示器内逻辑像素；宽高须为正。
pub fn parse_rect(h: &str) -> Option<LRect> {
    let v: Vec<f64> = h
        .split(',')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    match v[..] {
        [x, y, w, h] if v.iter().all(|n| n.is_finite()) && w > 0.0 && h > 0.0 => {
            Some(LRect { x, y, w, h })
        }
        _ => None,
    }
}

/// `<prefix> <stamp>.<ext>`，重名依次加 ` 2`、` 3`。截图与录屏共用。
pub fn unique_file_name(
    prefix: &str,
    stamp: &str,
    ext: &str,
    exists: impl Fn(&str) -> bool,
) -> String {
    (1..)
        .map(|k| match k {
            1 => format!("{prefix} {stamp}.{ext}"),
            _ => format!("{prefix} {stamp} {k}.{ext}"),
        })
        .find(|n| !exists(n))
        .expect("总有不重名的序号")
}

/// 设置里的截图 / 录屏文件夹（M23 规则 7、M24 规则 9）：绝对路径照用；空或不是绝对路径（会落到进程工作目录）
/// 时用默认的 `<base>/xPaste`（截图为“图片”、录屏为“影片”文件夹），取不到 `base` 时 `<数据目录>/<fallback>`。
/// `what` 只用于日志。
pub fn resolve_dir(
    setting: &str,
    base: Option<PathBuf>,
    data_dir: &Path,
    fallback: &str,
    what: &str,
) -> PathBuf {
    let p = Path::new(setting);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    if !setting.is_empty() {
        log::warn!("{what}文件夹不是绝对路径，改用默认文件夹");
    }
    base.map_or_else(|| data_dir.join(fallback), |b| b.join("xPaste"))
}

/// 在 `dir` 里新建不重名的截图文件并写入，返回文件名。用 `create_new`，
/// 检查与写入之间有别人建了同名文件时换下一个序号，不会覆盖。
pub fn write_unique(dir: &Path, prefix: &str, stamp: &str, png: &[u8]) -> std::io::Result<String> {
    write_named(dir, png, |taken| {
        unique_file_name(prefix, stamp, "png", taken)
    })
}

/// 分割存图：文件名 `<base>-<k>.png`，重名依次加 ` 2`、` 3`（M08）。
pub fn write_unique_named(dir: &Path, base: &str, k: usize, png: &[u8]) -> std::io::Result<String> {
    write_named(dir, png, |taken| {
        (1..)
            .map(|n| match n {
                1 => format!("{base}-{k}.png"),
                _ => format!("{base}-{k} {n}.png"),
            })
            .find(|f| !taken(f))
            .expect("总有不重名的序号")
    })
}

/// 在 `dir` 里按 `pick` 挑的名字新建文件写入 `png`，返回文件名（`pick` 拿到“这个名字是否已被占用”的判断）。
fn write_named(
    dir: &Path,
    png: &[u8],
    pick: impl Fn(&dyn Fn(&str) -> bool) -> String,
) -> std::io::Result<String> {
    use std::io::Write;
    let path = write_new(
        // symlink_metadata：失效的符号链接也算占用，否则 create_new 会一直撞上它
        || dir.join(pick(&|n| dir.join(n).symlink_metadata().is_ok())),
        |f| f.write_all(png),
    )?;
    Ok(path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()))
}

/// 新建 `next` 给的文件并写入，返回路径。用 `create_new`，挑名字与写入之间有别人建了同名文件时再要一个，
/// 不会覆盖；写失败时不留下写了一半的文件。
pub fn write_new(
    next: impl Fn() -> PathBuf,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<PathBuf> {
    let mut tries = 0;
    loop {
        let path = next();
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                return match write(&mut f) {
                    Ok(()) => Ok(path),
                    Err(e) => {
                        drop(f);
                        let _ = std::fs::remove_file(&path);
                        Err(e)
                    }
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 10 => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

/// 返回给遮罩 / 贴图，用于提示条。
#[derive(Serialize, Debug)]
pub struct ShotOutcome {
    pub action: &'static str,
    /// 识别出的字数；没识别到文字为 0
    pub chars: Option<usize>,
    /// 保存的文件名（不含目录）
    pub file: Option<String>,
    /// 是否写了剪切板（保存时看“保存截图时同时复制”，识别没有文字时为 false）
    pub copied: bool,
    /// 完整译文，只有翻译动作有值（M26 规则 5）
    pub text: Option<String>,
    /// 翻译方式标签（`Cfg::tag`），只有翻译动作有值（M26 规则 16）
    pub engine: Option<String>,
}

/// 贴图图片目录；启动时（不恢复贴图时）清空，并清掉贴图状态。
pub fn clear_pins(dir: &Path) -> std::io::Result<()> {
    pin_state().clear();
    clear_dir(dir)
}

/// 清空 `dir`（`pins/`、`split/` 这类只在本次运行内有效的目录），没有就建。逐项删：有删不掉的
/// （Windows 上被别的应用打开着的分割文件）跳过、接着删别的，最后返回第一个错误，由调用方记日志后照常启动（M08 规则 6）。
pub fn clear_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut first = None;
    for e in std::fs::read_dir(dir)?.flatten() {
        // file_type 不跟随符号链接：指向目录的链接只删链接本身
        let r = if e.file_type().is_ok_and(|t| t.is_dir()) {
            std::fs::remove_dir_all(e.path())
        } else {
            std::fs::remove_file(e.path())
        };
        if let Err(err) = r {
            first.get_or_insert(err);
        }
    }
    first.map_or(Ok(()), Err)
}

const PIN_PREFIX: &str = "pin-";
/// 贴图序号只增不复用：tauri-nspanel 按标签存指针，同名重建有重复释放的风险
static PIN_SEQ: AtomicU64 = AtomicU64::new(1);

/// 贴图的原始逻辑尺寸与透明度（M23 规则 9）；`open_pin` 写入，`pin_close` 删除，供保存贴图读取。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinMeta {
    pub w0: f64,
    pub h0: f64,
    pub alpha: f64,
}

pub static PIN_STATE: std::sync::Mutex<std::collections::BTreeMap<u64, PinMeta>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn pin_state() -> MutexGuard<'static, std::collections::BTreeMap<u64, PinMeta>> {
    PIN_STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 贴图此刻是否被“隐藏全部”藏起来（M23 规则 9）。
static PINS_HIDDEN: AtomicBool = AtomicBool::new(false);
/// 每次隐藏 / 显示加一：130 ms 后的隐藏只认发起它的那一代，隐藏→显示→隐藏时前一次的定时不会截断后一次的淡出。
static PINS_GEN: AtomicU64 = AtomicU64::new(0);

/// 重启恢复沿用保存的序号：后续新贴图从 `min` 起，不与恢复的撞名。
pub(crate) fn reserve_pin_seq(min: u64) {
    PIN_SEQ.fetch_max(min, Ordering::Relaxed);
}

/// 屏幕上的贴图张数。
pub fn pin_count() -> usize {
    pin_state().len()
}

fn pin_windows(app: &AppHandle) -> Vec<WebviewWindow> {
    let keys: Vec<u64> = pin_state().keys().copied().collect();
    keys.into_iter()
        .filter_map(|n| app.get_webview_window(&format!("{PIN_PREFIX}{n}")))
        .collect()
}

/// 贴图张数或隐藏状态变了：刷新托盘菜单文字（`n == 0` 时回到未隐藏）。
pub(crate) fn refresh_pins_tray() {
    let n = pin_count();
    if n == 0 {
        PINS_HIDDEN.store(false, Ordering::SeqCst);
    }
    crate::tray::set_pins(n, PINS_HIDDEN.load(Ordering::SeqCst));
}

/// 隐藏或显示全部贴图（M23 规则 9）：隐藏时先让每张页面淡出 120 ms，130 ms 后窗口 `hide()`；
/// 显示时先把窗口放回原位（位置、大小、透明度、层次都没动过），再让页面淡入 200 ms（页面用自己的 `--a`，透明度不丢）。
pub fn set_pins_hidden(app: &AppHandle, hidden: bool) {
    PINS_HIDDEN.store(hidden, Ordering::SeqCst);
    let generation = PINS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let wins = pin_windows(app);
    let count = wins.len();
    if hidden {
        for w in &wins {
            events::emit_to(app, w.label(), events::PINS_FADE, true);
        }
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(130));
            on_main(&app.clone(), move |app| {
                // 130 ms 内又显示或又隐藏过：这一次作废
                if PINS_GEN.load(Ordering::SeqCst) == generation {
                    pin_windows(app).iter().for_each(hide_pin);
                }
            });
        });
    } else {
        let app = app.clone();
        on_main(&app.clone(), move |app| {
            for w in &wins {
                reveal_pin(w);
                events::emit_to(app, w.label(), events::PINS_FADE, false);
            }
        });
    }
    refresh_pins_tray();
    log::info!(
        "shot {}全部贴图 {} 张",
        if hidden { "隐藏" } else { "显示" },
        count
    );
}

/// 托盘、贴图右键菜单与全局快捷键共用。
pub fn toggle_pins(app: &AppHandle) {
    if pin_count() == 0 {
        return;
    }
    set_pins_hidden(app, !PINS_HIDDEN.load(Ordering::SeqCst));
}

/// 透明度只接受 20%–100%。
fn valid_alpha(a: f64) -> Result<f64, AppError> {
    if (0.2..=1.0).contains(&a) {
        Ok(a)
    } else {
        Err(AppError::Invalid("透明度要在 20% 到 100% 之间".into()))
    }
}

pub fn pin_set_opacity(w: &WebviewWindow, alpha: f64) -> Result<(), AppError> {
    let app = w.app_handle().clone();
    let n = pin_n(w)?;
    let alpha = valid_alpha(alpha)?;
    if let Some(m) = pin_state().get_mut(&n) {
        m.alpha = alpha;
    }
    crate::pins::schedule_save(&app);
    Ok(())
}

pub fn pin_index(label: &str) -> Option<u64> {
    label.strip_prefix(PIN_PREFIX)?.parse().ok()
}

fn pin_path(app: &AppHandle, n: u64) -> PathBuf {
    app.state::<AppState>()
        .data_dir
        .join("pins")
        .join(format!("{n}.png"))
}

/// 贴图窗口的位置与尺寸（原生单位，同 `place`）：该屏 origin 加选区。
pub fn pin_bounds(
    origin: (f64, f64),
    scale: f64,
    r: LRect,
    points: bool,
) -> ((f64, f64), (f64, f64)) {
    let k = native_per_logical(scale, points);
    let ((x, y), (w, h)) = ((origin.0 + r.x * k, origin.1 + r.y * k), (r.w * k, r.h * k));
    if points {
        return ((x, y), (w, h));
    }
    // 物理像素：四舍五入，和前端导出 PNG 的 Math.round 一致（`place` 里转整数是截断，125%、150% 时窗口会比图小 1 px、图被缩放）
    ((x.round(), y.round()), (w.round(), h.round()))
}

/// `shot_finish`：在后台线程执行。成功后遮罩进入提示条模式，前端显示提示条后调 `shot_cancel`；
/// 翻译例外，成功后停在译文卡片，复制译文时（`copy_text`）才进入（M26 规则 5）。`label` 为发起的遮罩窗口。
pub fn finish(
    app: &AppHandle,
    action: Action,
    expected: u64,
    i: usize,
    label: &str,
    rect: Option<LRect>,
    png: Vec<u8>,
) -> Result<ShotOutcome, AppError> {
    let (generation, origin, scale) = {
        let mut s = session(app);
        // 取到帧并认领输出要在同一次加锁里：识别文字要几秒，连按 O / 回车不能跑出两个动作
        match s.screen(i).filter(|_| s.is_current(expected)) {
            Some((origin, scale)) if s.claim_finish() => (s.generation(), origin, scale),
            _ => return Err(AppError::Invalid("截图已结束".into())),
        }
    };
    log::info!("shot 输出 {action:?} 屏 {i} {} 字节", png.len());
    let r = match action {
        Action::Translate => run_translate(app, generation, label, &png),
        Action::Edit => run_edit(app, generation, origin, scale, rect, png),
        _ => run_action(app, generation, action, origin, scale, rect, png)
            .inspect(|_| enter_toast(app, generation)),
    };
    // 失败一律交还输出：卡片还没出现的遮罩回到选区可以重试；已出现的卡片上只能关闭，由遮罩自己挡住第二个动作
    // （增量与失败返回到达遮罩的先后不定，后端判断不了卡片是否已出现）。被换用接替的不算：接替的翻译还占着输出
    if r.as_ref().is_err_and(|e| !translate::is_superseded(e)) {
        let mut s = session(app);
        if s.is_current(generation) {
            s.release_finish();
        }
    }
    r
}

fn run_action(
    app: &AppHandle,
    generation: u64,
    action: Action,
    origin: (f64, f64),
    scale: f64,
    rect: Option<LRect>,
    png: Vec<u8>,
) -> Result<ShotOutcome, AppError> {
    Ok(match action {
        Action::Copy => {
            copy_png(app, png)?;
            ShotOutcome {
                action: "copy",
                chars: None,
                file: None,
                copied: true,
                text: None,
                engine: None,
            }
        }
        Action::Save => save(app, png)?,
        Action::Ocr => ocr(app, generation, png)?,
        // 翻译、改字在 finish 里单独处理，走不到这里
        Action::Translate | Action::Edit => return Err(AppError::Invalid("截图处理中断".into())),
        Action::Pin => {
            let r = rect.ok_or_else(|| AppError::Invalid("贴图缺少选区".into()))?;
            open_pin(app, origin, scale, r, &png)?;
            ShotOutcome {
                action: "pin",
                chars: None,
                file: None,
                copied: false,
                text: None,
                engine: None,
            }
        }
    })
}

/// 改字：那块图直接交给改字窗口，不写剪切板、不进历史。位置留给“钉回原处”。
fn run_edit(
    app: &AppHandle,
    generation: u64,
    origin: (f64, f64),
    scale: f64,
    rect: Option<LRect>,
    png: Vec<u8>,
) -> Result<ShotOutcome, AppError> {
    let r = rect.ok_or_else(|| AppError::Invalid("改字缺少选区".into()))?;
    let ((x, y), (w, h)) = pin_bounds(origin, scale, r, POINTS);
    let rect = Rect { x, y, w, h };
    to_edit(app, generation, Source::Shot { rect, png })?;
    Ok(ShotOutcome {
        action: "edit",
        chars: None,
        file: None,
        copied: false,
        text: None,
        engine: None,
    })
}

/// 框选改字时“用刚复制的图”。
pub fn edit_clip(app: &AppHandle, generation: u64) -> Result<(), AppError> {
    let record = {
        let s = session(app);
        s.clip.filter(|_| s.is_current(generation) && !s.finishing)
    };
    let record = record.ok_or_else(|| AppError::Invalid("截图已结束".into()))?;
    to_edit(app, generation, Source::Clip { record })
}

/// 结束这次截图、撤掉遮罩，再打开改字窗口；打不开的先报出来，遮罩留着。键盘不还给原来的应用，也不还给截图时开着的面板：
/// 改字窗口接着就要拿（面板由打开改字窗口收起）。截图前的前台窗口交给改字窗口：撤了遮罩再问就不是它了。
fn to_edit(app: &AppHandle, generation: u64, src: Source) -> Result<(), AppError> {
    crate::textedit::check(app, &src)?;
    let previous = session(app)
        .end_if_current(generation)
        .map_err(|()| AppError::Invalid("截图已结束".into()))?;
    let front = crate::meme::foreground_of(previous);
    PANEL_HAD_KEY.store(false, Ordering::SeqCst);
    after_end(app, generation, None);
    crate::textedit::open_bg_from(app, src, front);
    Ok(())
}

/// 写 PNG 到剪切板，不标记为自身写入：监听器照常把它作为图片记录入库（M23 规则 7、M01 规则 5）。
pub(crate) fn copy_png(app: &AppHandle, png: Vec<u8>) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    crate::clipboard::write_own(&state, &xpaste_platform::png_flavors(png), "截图").map(drop)
}

/// 截图文件夹（已创建）与“保存截图时同时复制”。分割存图共用。
pub(crate) fn shot_dir(app: &AppHandle) -> Result<(PathBuf, bool), AppError> {
    let state = app.state::<AppState>();
    let (dir, also_copy) = {
        let s = state.settings();
        (s.shot_dir.clone(), s.shot_save_copy)
    };
    let dir = resolve_dir(
        &dir,
        app.path().picture_dir().ok(),
        &state.data_dir,
        "shots",
        "截图",
    );
    std::fs::create_dir_all(&dir)?;
    Ok((dir, also_copy))
}

/// 保存到截图文件夹；“保存截图时同时复制”开着时也写剪切板。截图、贴图、改字共用。
pub(crate) fn save(app: &AppHandle, png: Vec<u8>) -> Result<ShotOutcome, AppError> {
    save_generated(app, png, xpaste_core::capture::GeneratedKind::Screenshot)
}

pub(crate) fn save_generated(
    app: &AppHandle,
    png: Vec<u8>,
    kind: xpaste_core::capture::GeneratedKind,
) -> Result<ShotOutcome, AppError> {
    let (dir, also_copy) = shot_dir(app)?;
    let stamp = xpaste_core::capture::local_stamp(crate::clock::now_ms());
    let name = write_unique(&dir, crate::locale::generated(kind), &stamp, &png)?;
    // 文件已存好，复制失败不算整次失败（已记日志），提示条按“已保存”显示
    let copied = also_copy
        && crate::clipboard::write_own(
            &app.state::<AppState>(),
            &xpaste_platform::png_flavors(png),
            crate::locale::generated(kind),
        )
        .inspect(|seq| crate::clipboard::generated_image(*seq, kind))
        .is_ok();
    Ok(ShotOutcome {
        action: "save",
        chars: None,
        file: Some(name),
        copied,
        text: None,
        engine: None,
    })
}

/// 识别选区文字：PNG 字节直接交给系统识别（不落盘），长边缩到 `SHOT_OCR_SIDE`；没有文字为 `None`。
fn ocr_text(png: &[u8], preference: &str) -> Result<Option<String>, AppError> {
    let t = Instant::now();
    let text = match xpaste_platform::OcrLanguages::new(preference).text(png, SHOT_OCR_SIDE) {
        Ok(Some(t)) if !t.text.trim().is_empty() => Some(t.text),
        Ok(_) => None,
        Err(e) => {
            // 真机偶发 CRImageReaderError（读图阶段），没能复现：记下选区尺寸供排查
            let dims = image::ImageReader::new(std::io::Cursor::new(png))
                .with_guessed_format()
                .ok()
                .and_then(|r| r.into_dimensions().ok());
            log::warn!(
                "截图识别文字失败 {dims:?} {}ms：{e:?}",
                t.elapsed().as_millis()
            );
            return Err(AppError::Invalid("识别文字失败".into()));
        }
    };
    let chars = text.as_ref().map_or(0, |t| t.chars().count());
    log::info!("shot 识别 {chars} 字 {}ms", t.elapsed().as_millis());
    Ok(text)
}

/// 识别文字：有文字就按普通写入写纯文本，由监听器作为文字记录入库（M23 规则 7）。
fn ocr(app: &AppHandle, generation: u64, png: Vec<u8>) -> Result<ShotOutcome, AppError> {
    let preference = app.state::<AppState>().settings().ocr_language.clone();
    let text = ocr_text(&png, &preference)?;
    let chars = text.as_ref().map_or(0, |t| t.chars().count());
    // 识别期间用户已按 Esc 关掉遮罩：不再写剪切板
    if !session(app).is_current(generation) {
        return Err(AppError::Invalid("截图已结束".into()));
    }
    if let Some(text) = &text {
        // 不经过 write_marked：同“复制截图”，要进历史
        crate::clipboard::write_text(&app.state::<AppState>(), text, "识别文字")?;
    }
    Ok(ShotOutcome {
        action: "ocr",
        chars: Some(chars),
        file: None,
        copied: text.is_some(),
        text: None,
        engine: None,
    })
}

/// 截图翻译（M26 规则 5）：识别 → 翻译，增量合并后只发给发起的遮罩 `label`。不写剪切板、不进提示条模式。
/// 识别后与每段增量发出前都看一次截图是否已结束（Esc、快捷键），已结束就中止请求、不再发事件。
fn run_translate(
    app: &AppHandle,
    generation: u64,
    label: &str,
    png: &[u8],
) -> Result<ShotOutcome, AppError> {
    // 先看配置：没配置时不必等识别文字（M26 规则 5）
    let (cfg, preference) = {
        let state = app.state::<AppState>();
        let settings = state.settings();
        (translate::cfg(&settings), settings.ocr_language.clone())
    };
    if translate::unconfigured(&cfg) {
        log::info!("translate shot 失败 config");
        return Err(Fail::Config.into());
    }
    let Some(text) = ocr_text(png, &preference)? else {
        return Err(AppError::Invalid("选区里没有识别到文字".into()));
    };
    let tr = {
        let mut s = session(app);
        if !s.is_current(generation) {
            return Err(AppError::Invalid("截图已结束".into()));
        }
        s.tr_text = Some(text.clone());
        s.next_tr()
    };
    stream(app, generation, tr, label, &cfg, &text)
}

/// 译文卡片“换用…”（M26 规则 16）：用会话里的原文按 `engine`（None 按设置）重翻，不再识别；翻译中换用时旧请求中止；
/// 增量照旧只发给第 `i` 块屏的遮罩。输出保持认领（卡片上失败后放开过的也重新认领），不能出第二个动作。
/// 不是当前这次截图时报“截图已结束”。
pub fn translate_again(
    app: &AppHandle,
    generation: u64,
    i: usize,
    engine: Option<translate::Engine>,
    from: Option<translate::Lang>,
    target: Option<translate::Lang>,
) -> Result<ShotOutcome, AppError> {
    let (text, tr) = {
        let mut s = session(app);
        let Some(t) = s.tr_text.clone().filter(|_| s.is_current(generation)) else {
            return Err(AppError::Invalid("截图已结束".into()));
        };
        s.finishing = true;
        (t, s.next_tr())
    };
    let mut cfg = translate::cfg_for(&app.state::<AppState>().settings(), engine);
    cfg.from = from;
    cfg.explicit = target;
    stream(app, generation, tr, &label(i), &cfg, &text)
}

/// 翻译 `text`，增量合并后发给 `label` 遮罩；每段发出前看一次截图是否已结束、这次翻译是否已被换用（`tr`），
/// 是就中止请求、不再发事件；被换用的报“已换用”，前端忽略。
fn stream(
    app: &AppHandle,
    generation: u64,
    tr: u64,
    label: &str,
    cfg: &translate::Cfg,
    text: &str,
) -> Result<ShotOutcome, AppError> {
    let t0 = Instant::now();
    let tag = cfg.tag();
    let live = || {
        let s = session(app);
        s.is_current(generation) && s.tr_seq == tr
    };
    let emit = |p: Delta| events::emit_to(app, label, events::TRANSLATE_DELTA, p);
    let r =
        tauri::async_runtime::block_on(translate::exec_streamed(cfg, text, None, None, live, emit));
    let ms = t0.elapsed().as_millis();
    let chars = text.chars().count();
    if session(app).is_current(generation) && !live() {
        log::info!("translate shot 已换用 chars={chars} ms={ms}");
        return Err(translate::superseded());
    }
    match r {
        Ok((_, out)) => {
            log::info!(
                "translate shot engine={} chars={chars} ms={ms} ok",
                cfg.engine.name()
            );
            Ok(ShotOutcome {
                action: "translate",
                chars: Some(out.chars().count()),
                file: None,
                copied: false,
                text: Some(out),
                engine: Some(tag),
            })
        }
        Err(f) => {
            log::info!("translate shot 失败 {} chars={chars} ms={ms}", f.tag());
            Err(f.into())
        }
    }
}

/// 译文卡片“复制译文”：按普通写入写纯文本，进历史（同识别文字，M26 规则 5），然后进入提示条模式。
pub fn copy_text(app: &AppHandle, generation: u64, text: &str) -> Result<(), AppError> {
    if !session(app).is_current(generation) {
        return Err(AppError::Invalid("截图已结束".into()));
    }
    crate::clipboard::write_text(&app.state::<AppState>(), text, "译文")?;
    log::info!("shot 复制译文 {} 字", text.chars().count());
    enter_toast(app, generation);
    Ok(())
}

/// 各屏网页完成淡出后再移除对应底图，迟到的回调不能清除下一代底图。
#[cfg(target_os = "macos")]
pub fn dismiss(app: &AppHandle, generation: u64, i: usize) {
    on_main(app, move |app| {
        if session(app).showing_toast(generation)
            && let Some(w) = app.get_webview_window(&label(i))
        {
            pixels::native::clear(&w);
        }
    });
}

/// 提示条模式：遮罩鼠标穿透、交出键盘焦点，提示条照常显示；`shot_cancel` 时撤销。
/// 截图时开着、拿着键盘的面板（M23 规则 1）：键盘直接回到面板，不先还给原应用再被 `after_end` 抢回来
fn enter_toast(app: &AppHandle, generation: u64) {
    let previous = {
        let mut s = session(app);
        if !s.capturing(generation) {
            return;
        }
        s.finish(Instant::now())
    };
    if panel_takes_key(app) {
        on_main(app, move |app| {
            if !session(app).showing_toast(generation) {
                return;
            }
            for (l, w) in app.webview_windows() {
                if overlay_index(&l).is_some()
                    && let Err(e) = w.set_ignore_cursor_events(true)
                {
                    log::warn!("遮罩鼠标穿透失败：{e}");
                }
            }
        });
        return crate::panel::refocus(app);
    }
    on_main(app, move |app| {
        if !session(app).showing_toast(generation) {
            return;
        }
        for (l, w) in app.webview_windows() {
            if overlay_index(&l).is_none() {
                continue;
            }
            if let Err(e) = w.set_ignore_cursor_events(true) {
                log::warn!("遮罩鼠标穿透失败：{e}");
            }
            // 键盘还给截图前的前台应用：不激活 xPaste 的 NSPanel 撤下（orderOut）时，系统把键盘交回
            // 仍处于激活状态的前台应用；随后不抢键盘地重新摆上来（orderFrontRegardless），提示条还在。
            #[cfg(target_os = "macos")]
            if crate::panel::has_key(&w) {
                use tauri_nspanel::ManagerExt;
                if let Ok(p) = app.get_webview_panel(&l) {
                    p.order_out(None);
                    p.order_front_regardless();
                }
            }
        }
        // Windows：遮罩拿着前台，直接把前台切回截图前的窗口（本进程此刻是前台进程，系统允许）；
        // 记不到时等 shot_cancel 隐藏遮罩后由系统按 z 序交还
        if let Some(h) = previous {
            xpaste_platform::activate_window(h);
        }
    });
}

/// 选区原地变成贴图窗口 `pin-<n>`（M23 规则 7、9），图片存 `pins/<n>.png`。
fn open_pin(
    app: &AppHandle,
    origin: (f64, f64),
    scale: f64,
    r: LRect,
    png: &[u8],
) -> Result<u64, AppError> {
    let ((x, y), (w, h)) = pin_bounds(origin, scale, r, POINTS);
    new_pin(
        app,
        Rect { x, y, w, h },
        native_per_logical(scale, POINTS),
        png,
    )
}

/// 在屏幕上的 `rect`（原生单位，同 `Source::Shot` 记下的）放一张贴图，返回它的号；那块屏不在了挪到还在的屏上。
pub fn pin_at(app: &AppHandle, rect: Rect, png: &[u8]) -> Result<u64, AppError> {
    let screens: Vec<_> = app
        .available_monitors()?
        .iter()
        .map(|m| {
            // 显示器是物理像素；macOS 的原生单位是点
            let k = if POINTS { m.scale_factor() } else { 1.0 };
            let (p, s) = (m.position(), m.size());
            let r = Rect {
                x: f64::from(p.x) / k,
                y: f64::from(p.y) / k,
                w: f64::from(s.width) / k,
                h: f64::from(s.height) / k,
            };
            (r, native_per_logical(m.scale_factor(), POINTS))
        })
        .collect();
    let (rect, k) = on_screen(rect, &screens);
    new_pin(app, rect, k, png)
}

/// `rect` 的中心落在哪块屏就用哪块屏的换算系数；都不在时挪到第一块屏的左上。
fn on_screen(rect: Rect, screens: &[(Rect, f64)]) -> (Rect, f64) {
    let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let has = |s: &Rect| cx >= s.x && cx < s.x + s.w && cy >= s.y && cy < s.y + s.h;
    if let Some((_, k)) = screens.iter().find(|(s, _)| has(s)) {
        return (rect, *k);
    }
    match screens.first() {
        Some((s, k)) => {
            let (x, y) = (s.x + 40.0 * k, s.y + 40.0 * k);
            (Rect { x, y, ..rect }, *k)
        }
        None => (rect, 1.0),
    }
}

/// `k`：逻辑像素换成原生单位的倍数。
fn new_pin(app: &AppHandle, rect: Rect, k: f64, png: &[u8]) -> Result<u64, AppError> {
    let n = PIN_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = pin_path(app, n);
    write_pin_file(&path, png)?;
    open_pin_window(
        app,
        n,
        &path,
        (rect.w / k, rect.h / k),
        ((rect.x, rect.y), (rect.w, rect.h)),
        k,
        1.0,
    )
    .inspect_err(|_| drop(std::fs::remove_file(&path)))?;
    Ok(n)
}

/// 建 `pins/` 目录并写入图片字节；写不进（磁盘满、没有权限）时不留半张图，错误给用户看（`AppError::Io`）。
fn write_pin_file(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    write_pin_file_via(path, bytes, |p, b| std::fs::write(p, b))
}

fn write_pin_file_via(
    path: &Path,
    bytes: &[u8],
    write: impl FnOnce(&Path, &[u8]) -> std::io::Result<()>,
) -> Result<(), AppError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_whole(path, bytes, write)?;
    Ok(())
}

/// 用 `write` 写整个文件；失败时删掉写了一半的文件。`write` 注入以便单测磁盘满之类写到一半的失败。
pub(crate) fn write_whole(
    path: &Path,
    bytes: &[u8],
    write: impl FnOnce(&Path, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    write(path, bytes).inspect_err(|_| drop(std::fs::remove_file(path)))
}

/// 工作区 `work` 内按 `img_logical`（逻辑尺寸）摆一张图：超过工作区 60% 时等比缩小，居中；返回 `(x, y, w, h)`。
pub fn fit_center(img_logical: (f64, f64), work: crate::panel::Rect) -> (f64, f64, f64, f64) {
    let (iw, ih) = img_logical;
    let (mw, mh) = (work.w * 0.6, work.h * 0.6);
    let (w, h) = if iw <= mw && ih <= mh {
        (iw, ih)
    } else if iw * mh > ih * mw {
        (mw, ih * mw / iw)
    } else {
        (iw * mh / ih, mh)
    };
    (
        work.x + (work.w - w) / 2.0,
        work.y + (work.h - h) / 2.0,
        w,
        h,
    )
}

/// 窗口宽 `size_w`（原生单位）相对 100% 宽 `w0`（逻辑）的缩放。
fn pin_zoom(size_w: f64, w0: f64, per_logical: f64) -> f64 {
    size_w / (w0 * per_logical)
}

/// 历史里的图片记录钉到屏幕上（M23 规则 9、M13）：图片落成 `pins/<n>.png`，
/// 按面板所在屏 100% 显示（逻辑尺寸 = 像素 / 该屏缩放），超过工作区 60% 时等比缩小，居中。
pub fn pin_record_image(
    app: &AppHandle,
    src: &Path,
    before_open: impl FnOnce(),
) -> Result<u64, AppError> {
    // 尺寸与像素都按 EXIF 方向摆正，同面板预览（照片类 JPEG 常带方向）
    let (iw, ih) = xpaste_core::orient::oriented_dimensions(src)
        .filter(|&(w, h)| w > 0 && h > 0)
        .ok_or_else(|| AppError::Invalid("图片已损坏，读不出尺寸".into()))?;
    let bytes = std::fs::read(src).map_err(|_| AppError::FileMissing)?;
    // 页面按 PNG 路径加载：其他格式（文件记录里的 jpg 等）转成 PNG 再存
    let png = if bytes.starts_with(b"\x89PNG") {
        bytes
    } else {
        let mut out = Vec::new();
        xpaste_core::orient::load_oriented(&bytes)
            .and_then(|i| i.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png))
            .map_err(|_| AppError::Invalid("图片已损坏，读不出内容".into()))?;
        out
    };
    let m = crate::panel::window(app)
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .ok_or_else(|| AppError::Invalid("找不到显示器".into()))?;
    let sf = m.scale_factor();
    let wa = m.work_area();
    let work = crate::panel::Rect {
        x: wa.position.x as f64 / sf,
        y: wa.position.y as f64 / sf,
        w: wa.size.width as f64 / sf,
        h: wa.size.height as f64 / sf,
    };
    let full = (iw as f64 / sf, ih as f64 / sf);
    let (x, y, w, h) = fit_center(full, work);
    let k = native_per_logical(sf, POINTS);
    let n = PIN_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = pin_path(app, n);
    write_pin_file(&path, &png)?;
    // 图片写不进时到这里已经返回：面板不收起、不开窗口。面板先收起再上屏（M23 规则 9）；
    // 100% 尺寸是 full，窗口按适配后的尺寸打开，页面据此得初始缩放
    before_open();
    open_pin_window(
        app,
        n,
        &path,
        full,
        ((x * k, y * k), (w * k, h * k)),
        k,
        1.0,
    )
    .inspect_err(|_| drop(std::fs::remove_file(&path)))?;
    log::info!("shot 历史贴图 {n} {iw}x{ih}");
    Ok(n)
}

/// 截图贴图与历史钉图（以及重启恢复）共用：建窗口 `pin-<n>`、摆位置、记 `PIN_STATE`、显示并刷新托盘。
/// `w0`/`h0`（逻辑）是 100% 尺寸，`(o, size)`（原生单位的窗口左上角与尺寸，同 `pin_bounds`）是窗口此刻的尺寸，`per_logical` 是该屏原生单位与逻辑像素的倍数
/// （`native_per_logical`）；页面的初始缩放 = `pin_zoom`（截图贴图为 1，缩小适配的历史贴图小于 1，重启恢复的缩放贴图同理）。
/// `alpha` 为初始透明度。失败时不删图片：新钉的由调用方删（`open_pin`、`pin_record_image`），
/// 重启恢复开不出来的要留到下次再试（`pins::restore`）。
pub(crate) fn open_pin_window(
    app: &AppHandle,
    n: u64,
    path: &Path,
    (w0, h0): (f64, f64),
    (o, size): ((f64, f64), (f64, f64)),
    per_logical: f64,
    alpha: f64,
) -> Result<(), AppError> {
    let r = LRect {
        x: 0.0,
        y: 0.0,
        w: w0,
        h: h0,
    };
    // 建窗口时的近似位置只需要原生单位与逻辑单位的倍数；正式位置由下面的 place 校正
    let k = per_logical;
    // src：图片的 asset URL，前端（URLSearchParams）解码后直接给 <img>
    let url = format!(
        "pin.html?n={n}&w={}&h={}&src={}",
        r.w,
        r.h,
        crate::assets::encode_component(&crate::assets::asset_url(path))
    ) + &format!("&alpha={alpha}&k={}", pin_zoom(size.0, w0, per_logical));
    let w = WebviewWindowBuilder::new(app, format!("{PIN_PREFIX}{n}"), WebviewUrl::App(url.into()))
        // 平台层 window_rects 只保留本进程里标题以此开头的窗口：再次截图时贴图可被吸附
        .title("xpaste-pin")
        .theme(crate::panel::current_theme(app))
        // macOS 换成 NSPanel 后再上屏。Windows 建窗口时直接可见：tao 只在创建时按 focused(false)
        // 用 SW_SHOWNOACTIVATE，之后的 show() 一律 SW_SHOW 会激活贴图、抢走原应用的键盘；
        // 先按选区的逻辑坐标大致摆好，下面 place 再按物理像素校正
        .visible(cfg!(windows))
        .position(o.0 / k, o.1 / k)
        .inner_size(size.0 / k, size.1 / k)
        .focused(false)
        .transparent(true)
        .decorations(false)
        .resizable(false)
        // Windows：拖到屏幕顶会被系统最大化成拉伸的整屏图，Win+↓ 最小化后没有任务栏按钮找回
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .accept_first_mouse(true)
        .build()?;
    crate::trcard::off_alt_tab(app, &w);
    if let Err(e) = place(&w, o, size) {
        let _ = w.destroy();
        return Err(e.into());
    }
    // 隐藏期间新钉的贴图照常显示，并把其他贴图一起显示出来（M23 规则 9）
    if PINS_HIDDEN.load(Ordering::SeqCst) {
        set_pins_hidden(app, false);
    }
    pin_state().insert(
        n,
        PinMeta {
            w0: r.w,
            h0: r.h,
            alpha,
        },
    );
    refresh_pins_tray();
    crate::pins::schedule_save(app);
    on_main(app, move |_| show_pin(&w));
    log::info!("shot 贴图 {n}");
    Ok(())
}

/// 换掉贴图 `n` 的图片，窗口的位置和缩放不动；贴图已经关了返回 false。
pub fn pin_replace(app: &AppHandle, n: u64, png: &[u8]) -> Result<bool, AppError> {
    let label = format!("{PIN_PREFIX}{n}");
    if app.get_webview_window(&label).is_none() || !replace_png(&pin_path(app, n), png)? {
        return Ok(false);
    }
    log::info!("shot 换掉贴图 {n}");
    events::emit_to(app, &label, events::PIN_REPLACED, ());
    Ok(true)
}

/// 换掉 `path` 的 PNG：原来那张没了返回 false；尺寸不同的不换（窗口的缩放按原来的尺寸算）。
fn replace_png(path: &Path, png: &[u8]) -> Result<bool, AppError> {
    let size = |b: &[u8]| {
        image::ImageReader::with_format(std::io::Cursor::new(b), image::ImageFormat::Png)
            .into_dimensions()
            .ok()
    };
    let old = match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        r => r?,
    };
    if size(png).is_none() || size(png) != size(&old) {
        return Err(AppError::Invalid("和贴图的尺寸不同".into()));
    }
    // 先写好再换上，页面不会读到一半
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, png)
        .and_then(|()| std::fs::rename(&tmp, path))
        .inspect_err(|_| drop(std::fs::remove_file(&tmp)))?;
    Ok(true)
}

/// 贴图换成 NSPanel 前的类，按序号记下。建窗口时 WKWebView 已在窗口上挂了 KVO（类是 `NSKVONotifying_` 派生类），
/// 换类后 WebKit 拆 webview 时按新类注销对不上，抛 ObjC 异常、整个进程 abort；所以销毁前要换回来（见 `pin_close`）
#[cfg(target_os = "macos")]
static PIN_CLASS: std::sync::Mutex<Vec<(u64, usize)>> = std::sync::Mutex::new(Vec::new());

/// 主线程调用。macOS：不激活应用的 NSPanel，层级 `NSFloatingWindowLevel`，低于遮罩；点它不带出面板、不抢前台应用。
#[cfg(target_os = "macos")]
#[allow(deprecated)] // cocoa 已弃用，但 tauri-nspanel 公开的就是它的类型
fn show_pin(w: &WebviewWindow) {
    use tauri_nspanel::cocoa::{
        appkit::{NSWindow, NSWindowCollectionBehavior as B},
        base::id,
    };
    use tauri_nspanel::raw_nspanel::RawNSPanel;
    const NS_FLOATING_WINDOW_LEVEL: i32 = 3;
    let Ok(ns) = w.ns_window() else {
        log::warn!("贴图取不到 NSWindow");
        return;
    };
    let mask = unsafe { (ns as id).styleMask() }.bits() as i32;
    if let Some(n) = pin_index(w.label()) {
        let cls = unsafe { tauri_nspanel::objc::runtime::object_getClass(ns as _) } as usize;
        PIN_CLASS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((n, cls));
    }
    // 不用 to_panel：插件会按标签一直持有指针，贴图销毁后那条记录悬空。from_window 只换类、不登记；
    // 它返回的 Id 没有自己的引用计数（from_retained_ptr），所以不能 drop
    let panel = std::mem::ManuallyDrop::new(RawNSPanel::from_window(w.clone()));
    panel.set_style_mask(mask | crate::panel::NS_WINDOW_STYLE_MASK_NONACTIVATING_PANEL);
    panel.set_level(NS_FLOATING_WINDOW_LEVEL);
    panel.set_collection_behaviour(
        B::NSWindowCollectionBehaviorCanJoinAllSpaces
            | B::NSWindowCollectionBehaviorFullScreenAuxiliary,
    );
    panel.order_front_regardless();
}

/// 把隐藏的贴图放回屏幕，不激活。主线程调用。macOS 已是 NSPanel，只 orderFront，不能再走 `show_pin`（会重复登记类、重复换类）。
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)] // 同 panel::animate_alpha
fn reveal_pin(w: &WebviewWindow) {
    use tauri_nspanel::objc::{msg_send, sel, sel_impl};
    let Ok(ns) = w.ns_window() else { return };
    unsafe {
        let _: () = msg_send![ns as tauri_nspanel::cocoa::base::id, orderFrontRegardless];
    }
}

/// Windows：tao 的 show() 是会激活窗口的 SW_SHOW，会抢走原应用的键盘；
/// 显示与隐藏都绕开 tao，成对用 `show_no_activate` / `hide_window`（否则 tao 的可见标记对不上，第二次隐藏不生效）。
#[cfg(not(target_os = "macos"))]
fn reveal_pin(w: &WebviewWindow) {
    if let Ok(h) = w.hwnd() {
        xpaste_platform::show_no_activate(h.0 as isize);
    }
}

#[cfg(target_os = "macos")]
fn hide_pin(w: &WebviewWindow) {
    let _ = w.hide();
}

#[cfg(not(target_os = "macos"))]
fn hide_pin(w: &WebviewWindow) {
    if let Ok(h) = w.hwnd() {
        xpaste_platform::hide_window(h.0 as isize);
    }
}

/// Windows 的贴图建窗口时已不激活地上屏，这里不再 show（会激活它）。
#[cfg(not(target_os = "macos"))]
fn show_pin(_w: &WebviewWindow) {}

pub fn pin_n(w: &WebviewWindow) -> Result<u64, AppError> {
    pin_index(w.label()).ok_or_else(|| AppError::Invalid("不是贴图窗口".into()))
}

/// 关闭贴图：删图片、销毁窗口。
pub fn pin_close(app: &AppHandle, w: &WebviewWindow) -> Result<(), AppError> {
    let n = pin_n(w)?;
    match std::fs::remove_file(pin_path(app, n)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            log::warn!("删除贴图 {n} 图片失败：{e}")
        }
        _ => {}
    }
    pin_state().remove(&n);
    refresh_pins_tray();
    crate::pins::schedule_save(app);
    log::info!("shot 关闭贴图 {n}");
    // macOS：先在主线程把类换回去再销毁，同一轮里做完，中间不会有别的代码看到换回的窗口（见 PIN_CLASS）
    #[cfg(target_os = "macos")]
    {
        let cls = {
            let mut v = PIN_CLASS.lock().unwrap_or_else(PoisonError::into_inner);
            v.iter().position(|e| e.0 == n).map(|i| v.swap_remove(i).1)
        };
        let w = w.clone();
        on_main(app, move |_| {
            use tauri_nspanel::objc::runtime::{Class, object_getClass};
            let Ok(ns) = w.ns_window() else { return };
            let now = unsafe { object_getClass(ns as _) };
            let panel = Class::get("RawNSPanel").map_or(std::ptr::null(), |c| c as *const Class);
            match (cls, now == panel) {
                (Some(cls), true) => unsafe {
                    tauri_nspanel::raw_nspanel::object_setClass(ns as _, cls as _);
                },
                // 没换过类（show_pin 取不到窗口），照常销毁
                (None, false) => {}
                // 换类后又被挂了 KVO（类变成 NSKVONotifying_RawNSPanel）：换回旧快照照样对不上，
                // 以 RawNSPanel 身份释放又会跳过 NSWindow 的 dealloc。只隐藏、不销毁，漏一个窗口
                _ => {
                    log::warn!("贴图 {n} 的窗口类已变，只隐藏不销毁");
                    let _ = w.hide();
                    return;
                }
            }
            if let Err(e) = w.destroy() {
                log::warn!("销毁贴图 {n} 失败：{e}");
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    w.destroy()?;
    Ok(())
}

/// 贴图窗口每边的上限（物理像素），前端 `src/pin/zoom.ts` 的 `MAX_PX` 与之相同
const MAX_PIN_PX: f64 = 16384.0;

/// 贴图滚轮缩放、恢复原始大小、拖回屏内：逻辑坐标，位置和尺寸一起改。`place` 一次设好窗口框
/// （macOS `setFrame:display:`，Windows 一次 `SetWindowPos`），以光标为锚的缩放不会先跳一下。
/// 返回实际用的缩小系数（≤ 1，没超上限时为 1），前端据此算当前缩放（M23 规则 9）。
pub fn pin_set_bounds(
    w: &WebviewWindow,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<f64, AppError> {
    pin_n(w)?;
    if ![x, y, width, height].iter().all(|v| v.is_finite()) || width < 1.0 || height < 1.0 {
        return Err(AppError::Invalid("贴图尺寸无效".into()));
    }
    let s = w.scale_factor()?;
    // 整屏贴图放大到 400% 会超出 webview 的纹理上限：等比缩到每边不超过 16384 物理像素。
    // 前端已按同一上限夹住缩放，这里兜底（窗口刚换到缩放不同的屏等）
    let f = pin_shrink(width.max(height), s);
    let k = native_per_logical(s, POINTS);
    place(w, (x * k, y * k), (width * f * k, height * f * k))?;
    Ok(f)
}

/// 长边 `side`（逻辑像素）在缩放 `scale` 的屏上不超过 `MAX_PIN_PX` 物理像素要乘的系数，≤ 1。
fn pin_shrink(side: f64, scale: f64) -> f64 {
    (MAX_PIN_PX / scale / side).min(1.0)
}

/// 贴图右键“复制”：原图写剪切板，进入历史（同截图的复制）。
pub fn pin_copy(app: &AppHandle, w: &WebviewWindow) -> Result<ShotOutcome, AppError> {
    copy_png(app, std::fs::read(pin_path(app, pin_n(w)?))?)?;
    Ok(ShotOutcome {
        action: "copy",
        chars: None,
        file: None,
        copied: true,
        text: None,
        engine: None,
    })
}

/// 贴图右键“保存”：原图，同截图的保存规则。
pub fn pin_save(app: &AppHandle, w: &WebviewWindow) -> Result<ShotOutcome, AppError> {
    save(app, std::fs::read(pin_path(app, pin_n(w)?))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use xpaste_platform::{Frame, WinRect};

    #[test]
    fn opacity_out_of_range_is_rejected() {
        assert!(valid_alpha(0.19).is_err() && valid_alpha(1.0).is_ok());
        assert!(
            valid_alpha(0.2).is_ok()
                && valid_alpha(1.01).is_err()
                && valid_alpha(f64::NAN).is_err()
        );
    }

    #[test]
    fn screen_capture_pane_renamed_since_macos_15() {
        assert_eq!(screen_capture_pane(Some(15)), "录屏与系统录音");
        assert_eq!(screen_capture_pane(Some(26)), "录屏与系统录音");
        assert_eq!(screen_capture_pane(Some(14)), "屏幕录制");
        assert_eq!(screen_capture_pane(None), "屏幕录制");
    }

    #[test]
    fn rec_payload_hides_mic_below_15() {
        assert_eq!(mic_option(Some(14), true), None);
        assert_eq!(mic_option(Some(15), true), Some(true));
        assert_eq!(mic_option(Some(15), false), Some(false));
        assert_eq!(mic_option(Some(26), true), Some(true));
        assert_eq!(mic_option(None, true), None);
    }

    #[test]
    fn mode_serializes_for_front_end() {
        assert_eq!(Mode::Shot.as_str(), "shot");
        assert_eq!(Mode::Rec.as_str(), "rec");
    }

    #[test]
    fn parse_action_edit() {
        assert!(matches!(parse_action("edit"), Some(Action::Edit)));
        assert!(parse_action("Edit").is_none());
    }

    /// 框选改字：遮罩收到的模式、卡片；面板转回来的模式按同一个名字认
    #[test]
    fn edit_mode_serializes() {
        assert_eq!(Mode::Edit.as_str(), "edit");
        for m in [Mode::Shot, Mode::Rec, Mode::Edit] {
            let back: Mode = serde_json::from_value(m.as_str().into()).unwrap();
            assert_eq!(back, m);
        }
        let p = BeginPayload {
            index: 0,
            generation: 1,
            pixels: (20, 20),
            native: false,
            rects: vec![],
            cursor: None,
            scale: 2.0,
            save_copy: false,
            mode: Mode::Edit.as_str(),
            system_audio: false,
            microphone: None,
            rec_scale: 1.0,
            rec_fps: 30,
            edit: true,
            edit_key: "⌥ + Shift + G".into(),
        };
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["mode"], "edit");
        assert_eq!(v["edit"], true);
        assert_eq!(v["editKey"], "⌥ + Shift + G");
        let (thumb, w, h) = (None, 640, 480);
        assert_eq!(
            serde_json::to_value(Clip { thumb, w, h }).unwrap(),
            serde_json::json!({ "thumb": null, "w": 640, "h": 480 })
        );
    }

    /// 卡片上的缩略图就是要打开的那张
    #[test]
    fn clip_thumb_is_the_one_opened() {
        let t = |file| clip_thumb(file, Some("/t/1.png".into()));
        let url = crate::assets::asset_url(Path::new("/t/1.png"));
        assert_eq!(t(None), Some(url.clone()));
        assert_eq!(t(Some(0)), Some(url));
        assert_eq!(t(Some(1)), None);
        assert_eq!(clip_thumb(None, None), None);
    }

    /// 换掉贴图：只换文件，尺寸不同的不换（窗口的位置和缩放都不动）；贴图已经关了的不写回来
    #[test]
    fn pin_replace_keeps_bounds() {
        let dir = std::env::temp_dir().join(format!("xpaste-pin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = |w: u32, c: u8| {
            crate::img_meta::encode_png(w, 2, &vec![c; (w * 8) as usize], None).unwrap()
        };
        let path = dir.join("1.png");
        assert!(!replace_png(&path, &png(4, 9)).unwrap(), "贴图已经关了");
        assert!(!path.exists());
        std::fs::write(&path, png(4, 1)).unwrap();
        assert!(replace_png(&path, &png(4, 9)).unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), png(4, 9));
        assert!(replace_png(&path, &png(5, 9)).is_err(), "尺寸不同");
        assert!(replace_png(&path, b"x").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), png(4, 9));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "没有残留");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 钉回原处：那块屏还在就原样，不在了挪到第一块屏上
    #[test]
    fn pin_back_on_screen() {
        let r = |x, y, w, h| crate::panel::Rect { x, y, w, h };
        let screens = [
            (r(0.0, 0.0, 1000.0, 800.0), 1.0),
            (r(1000.0, 0.0, 1000.0, 800.0), 2.0),
        ];
        let at = |q: crate::panel::Rect| {
            let (p, k) = on_screen(q, &screens);
            (p.x, p.y, p.w, p.h, k)
        };
        assert_eq!(
            at(r(1100.0, 50.0, 300.0, 200.0)),
            (1100.0, 50.0, 300.0, 200.0, 2.0)
        );
        assert_eq!(
            at(r(10.0, 20.0, 300.0, 200.0)),
            (10.0, 20.0, 300.0, 200.0, 1.0)
        );
        assert_eq!(
            at(r(2500.0, 50.0, 300.0, 200.0)),
            (40.0, 40.0, 300.0, 200.0, 1.0)
        );
        let (p, k) = on_screen(r(5.0, 6.0, 7.0, 8.0), &[]);
        assert_eq!((p.x, p.y, k), (5.0, 6.0, 1.0));
    }

    fn frame(origin: (f64, f64), size: (f64, f64), scale: f64) -> Frame {
        Frame {
            id: 0,
            origin,
            size,
            scale,
            px: (0, 0),
            rgba: Vec::new(),
        }
    }

    fn screens(f: Vec<Frame>) -> Vec<Screen> {
        f.into_iter().map(Screen::from).collect()
    }

    #[test]
    fn to_local_mixed_scale_macos_points() {
        let main = frame((0.0, 0.0), (1512.0, 982.0), 2.0);
        let ext = frame((1512.0, 0.0), (1920.0, 1080.0), 1.0);
        let w = WinRect {
            x: 1600.0,
            y: 100.0,
            w: 800.0,
            h: 600.0,
        };
        assert_eq!(
            to_local(&w, &ext, true),
            Some(LRect {
                x: 88.0,
                y: 100.0,
                w: 800.0,
                h: 600.0
            })
        );
        assert_eq!(to_local(&w, &main, true), None);
    }

    #[test]
    fn to_local_windows_physical() {
        let f = frame((-2880.0, 0.0), (2880.0, 1800.0), 1.5);
        let w = WinRect {
            x: -2730.0,
            y: 150.0,
            w: 1500.0,
            h: 900.0,
        };
        assert_eq!(
            to_local(&w, &f, false),
            Some(LRect {
                x: 100.0,
                y: 100.0,
                w: 1000.0,
                h: 600.0
            })
        );
        // 跨到右边主屏的窗口：只留左屏内的 300 物理像素
        let across = WinRect {
            x: -300.0,
            y: 0.0,
            w: 900.0,
            h: 300.0,
        };
        assert_eq!(
            to_local(&across, &f, false),
            Some(LRect {
                x: 1720.0,
                y: 0.0,
                w: 200.0,
                h: 200.0
            })
        );
    }

    #[test]
    fn cursor_hits_screen_in_native_units() {
        let frames = [
            frame((0.0, 0.0), (1512.0, 982.0), 2.0),
            frame((1512.0, 0.0), (1920.0, 1080.0), 1.0),
        ];
        assert_eq!(
            cursor_on(&frames, (1600.0, 50.0), true),
            Some((1, (88.0, 50.0)))
        );
        assert_eq!(cursor_on(&frames, (-1.0, 50.0), true), None);
        let win = [frame((-2880.0, 0.0), (2880.0, 1800.0), 1.5)];
        assert_eq!(
            cursor_on(&win, (-2730.0, 150.0), false),
            Some((0, (100.0, 100.0)))
        );
    }

    #[test]
    fn second_begin_is_ignored_until_end() {
        let mut s = Session::default();
        assert!(s.try_begin());
        assert!(!s.try_begin());
        assert!(s.is_active());
        s.end();
        assert!(!s.is_active());
        assert!(s.try_begin());
    }

    #[test]
    fn end_drops_frames() {
        let mut s = Session::default();
        s.try_begin();
        s.set_frames(screens(vec![
            frame((0.0, 0.0), (10.0, 10.0), 1.0),
            frame((10.0, 0.0), (10.0, 10.0), 1.0),
        ]));
        assert!(s.screen(1).is_some());
        s.end();
        assert!(s.screen(0).is_none());
    }

    #[test]
    fn all_ready_fires_once() {
        let mut s = Session::default();
        s.try_begin();
        s.set_frames(screens(vec![
            frame((0.0, 0.0), (10.0, 10.0), 1.0),
            frame((10.0, 0.0), (10.0, 10.0), 1.0),
        ]));
        let g = s.generation();
        assert_eq!(s.mark_ready(g, 1), Some(false));
        assert_eq!(s.mark_ready(g, 1), None, "重复就绪不算数");
        assert_eq!(s.mark_ready(g, 5), None, "越界序号忽略");
        assert_eq!(s.mark_ready(g, 0), Some(true));
        assert_eq!(s.mark_ready(g, 0), None);
    }

    #[test]
    fn stale_session_is_replaced_after_3s() {
        let t0 = Instant::now();
        let mut s = Session::default();
        assert_eq!(s.try_begin_at(t0, false), Press::Begin);
        let g1 = s.generation();
        s.set_frames(screens(vec![
            frame((0.0, 0.0), (10.0, 10.0), 1.0),
            frame((10.0, 0.0), (10.0, 10.0), 1.0),
        ]));
        s.mark_ready(g1, 0);
        assert_eq!(
            s.try_begin_at(t0 + Duration::from_secs(2), false),
            Press::Ignore
        );
        assert_eq!(
            s.try_begin_at(t0 + STALE, false),
            Press::Ignore,
            "正好 3 s 还不算卡住"
        );
        assert_eq!(
            s.try_begin_at(t0 + Duration::from_millis(3001), false),
            Press::Begin
        );
        assert!(s.screen(0).is_none(), "旧冻结图已释放");
        assert!(s.generation() > g1);
        // 冻结还没回来（尚无帧）也算未就绪
        assert_eq!(
            s.try_begin_at(t0 + Duration::from_secs(7), false),
            Press::Begin
        );
    }

    #[test]
    fn all_ready_session_exits_or_restarts_when_overlay_lost() {
        let t0 = Instant::now();
        let mut s = Session::default();
        s.try_begin_at(t0, false);
        s.set_frames(screens(vec![
            frame((0.0, 0.0), (10.0, 10.0), 1.0),
            frame((10.0, 0.0), (10.0, 10.0), 1.0),
        ]));
        let g = s.generation();
        assert_eq!(s.shown_overlays(), 0, "还没全部上屏");
        s.mark_ready(g, 0);
        s.mark_ready(g, 1);
        assert_eq!(s.shown_overlays(), 2);
        // 遮罩都在：再按一次快捷键退出截图（由调用方 end），会话本身不动
        assert_eq!(
            s.try_begin_at(t0 + Duration::from_secs(60), false),
            Press::Exit
        );
        assert!(s.is_current(g));
        // 遮罩被关掉或隐藏（Alt+F4 等）：重新开始
        assert_eq!(
            s.try_begin_at(t0 + Duration::from_secs(61), true),
            Press::Begin
        );
        assert!(s.generation() > g);
        assert!(s.screen(0).is_none(), "旧冻结图已释放");
        // 未全部上屏时只看 3 秒超时，lost 不算数，也不退出
        assert_eq!(
            s.try_begin_at(t0 + Duration::from_secs(62), true),
            Press::Ignore
        );
    }

    #[test]
    fn unresponsive_overlay_detected_after_3s_without_heartbeat() {
        let t0 = Instant::now();
        let mut s = Session::default();
        s.try_begin_at(t0, false);
        let g = s.generation();
        s.set_frames(screens(vec![
            frame((0.0, 0.0), (10.0, 10.0), 1.0),
            frame((10.0, 0.0), (10.0, 10.0), 1.0),
        ]));
        s.mark_ready(g, 0);
        s.alive(g, t0);
        let late = t0 + Duration::from_secs(10);
        assert!(
            s.unresponsive_at(g, late),
            "部分屏上屏后也要在失去心跳时回收"
        );
        s.alive(g, late);
        assert!(!s.unresponsive_at(g, late), "慢屏不能打断仍有心跳的屏");
        s.mark_ready(g, 1);
        let t1 = t0 + Duration::from_secs(1);
        s.alive(g, t1);
        assert!(!s.unresponsive_at(g, t1 + STALE), "3 s 内不判");
        assert!(s.unresponsive_at(g, t1 + Duration::from_millis(3001)));
        assert!(!s.unresponsive_at(g + 1, late), "代数不符不判");
        // 上一次截图迟到的心跳不算数
        s.alive(g - 1, late);
        assert!(s.unresponsive_at(g, late));
        // 任一屏的心跳续上即可
        s.alive(g, late);
        assert!(!s.unresponsive_at(g, late + Duration::from_secs(2)));
        // 提示条模式不判（已有 shot_cancel 与 3 s 卡住兜底）
        s.finish(late);
        assert!(!s.unresponsive_at(g, late + Duration::from_secs(60)));
        s.end();
        assert!(
            !s.unresponsive_at(g, late + Duration::from_secs(60)),
            "会话已结束"
        );
    }

    #[test]
    fn stale_cancel_does_not_end_new_session() {
        let mut s = Session::default();
        s.try_begin();
        let g1 = s.generation();
        s.previous_window = Some(7);
        assert_eq!(s.end_if_current(g1), Ok(Some(7)));
        s.try_begin();
        s.previous_window = Some(9);
        // 上一次截图的提示条计时迟到的退出
        assert_eq!(s.end_if_current(g1), Err(()));
        assert!(s.is_active(), "新的一次截图不受影响");
        assert_eq!(s.end_if_current(s.generation()), Ok(Some(9)));
        assert!(!s.is_active());
    }

    #[test]
    fn old_freeze_generation_is_not_current() {
        let mut s = Session::default();
        s.try_begin();
        let g1 = s.generation();
        assert!(s.is_current(g1));
        s.end();
        assert!(!s.is_current(g1));
        s.try_begin();
        assert!(!s.is_current(g1), "begin → end → begin 后旧线程不能写入");
        assert!(s.is_current(s.generation()));
    }

    #[test]
    fn payload_until_ready() {
        let mut s = Session::default();
        s.try_begin();
        assert_eq!(s.payload(0), None, "冻结完成前没有载荷");
        s.set_frames(screens(vec![
            frame((0.0, 0.0), (10.0, 10.0), 1.0),
            frame((10.0, 0.0), (10.0, 10.0), 2.0),
        ]));
        let generation = s.generation();
        let p = |index, scale| BeginPayload {
            index,
            generation,
            pixels: (20, 20),
            native: false,
            rects: vec![],
            cursor: None,
            scale,
            save_copy: true,
            mode: "rec",
            system_audio: true,
            microphone: None,
            rec_scale: 1.0,
            rec_fps: 60,
            edit: false,
            edit_key: String::new(),
        };
        let mut native = p(0, 1.0);
        native.native = true;
        s.set_payloads(vec![native.clone(), p(1, 2.0)]);
        assert!(s.pixels(generation, 0).is_some());
        assert!(s.pixels(generation - 1, 0).is_none());
        assert!(s.pixels(generation, 1).is_none());
        assert!(s.take_frame(generation, 0).is_none());
        assert_eq!(s.payload(1), Some(p(1, 2.0)));
        let json = serde_json::to_value(p(1, 2.0)).unwrap();
        assert_eq!(json["mode"], "rec");
        assert_eq!(json["systemAudio"], true);
        assert!(json["microphone"].is_null(), "不支持麦克风时为 null");
        assert_eq!(
            (json["recScale"].as_f64(), json["recFps"].as_u64()),
            (Some(1.0), Some(60))
        );
        s.mark_ready(generation, 1);
        assert_eq!(s.payload(1), None, "已上屏不再给");
        assert_eq!(s.payload(0), Some(native));
        s.end();
        assert!(s.pixels(generation, 0).is_none());
        assert_eq!(s.payload(0), None);
    }

    #[test]
    fn late_request_cannot_consume_next_frame() {
        let mut s = Session::default();
        s.try_begin();
        let old = s.generation();
        s.end();
        s.try_begin();
        s.set_frames(screens(vec![frame((0.0, 0.0), (1.0, 1.0), 1.0)]));
        assert!(s.take_frame(old, 0).is_none());
        assert!(s.take_frame(s.generation(), 0).is_some());
    }

    #[test]
    fn fallback_moves_original_bytes_once() {
        let mut f = frame((5.0, 0.0), (1.0, 1.0), 2.0);
        f.px = (258, 1);
        f.rgba = vec![9; 258 * 4];
        let ptr = f.rgba.as_ptr();
        let mut s = Session::default();
        s.try_begin();
        s.set_frames(vec![f.into()]);
        let b = s.take_frame(s.generation(), 0).unwrap();
        assert_eq!(b.as_ptr(), ptr);
        assert_eq!(b.len(), 258 * 4);
        assert_eq!(s.take_frame(s.generation(), 0), None, "每屏只取一次");
        assert_eq!(s.take_frame(s.generation(), 1), None);
        assert_eq!(
            s.screen(0),
            Some(((5.0, 0.0), 2.0)),
            "取走像素后位置与缩放仍在，供动作使用"
        );
    }

    #[test]
    fn unique_file_name_appends_counter() {
        let taken = ["截图 2026-10-28 14.32.png", "截图 2026-10-28 14.32 2.png"];
        assert_eq!(
            unique_file_name("截图", "2026-10-28 14.32", "png", |n| taken.contains(&n)),
            "截图 2026-10-28 14.32 3.png"
        );
        assert_eq!(
            unique_file_name("截图", "2026-10-28 14.32", "png", |_| false),
            "截图 2026-10-28 14.32.png"
        );
    }

    #[test]
    fn parse_action_rejects_unknown() {
        assert!(matches!(parse_action("copy"), Some(Action::Copy)));
        assert!(matches!(parse_action("pin"), Some(Action::Pin)));
        assert!(matches!(parse_action("translate"), Some(Action::Translate)));
        assert!(parse_action("rm").is_none());
    }

    #[test]
    fn parse_rect_needs_four_numbers() {
        assert_eq!(
            parse_rect("10,20.5,300,200"),
            Some(LRect {
                x: 10.0,
                y: 20.5,
                w: 300.0,
                h: 200.0
            })
        );
        assert_eq!(parse_rect("1,2,3"), None);
        assert_eq!(parse_rect("1,2,3,x"), None);
        assert_eq!(parse_rect("1,2,0,4"), None, "空选区");
    }

    #[test]
    fn pins_dir_cleared_on_start() {
        let dir = std::env::temp_dir().join(format!("xpaste-pins-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1.png"), b"a").unwrap();
        std::fs::write(dir.join("2.png"), b"b").unwrap();
        clear_pins(&dir).unwrap();
        assert!(dir.is_dir());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir(&dir).unwrap();
    }

    /// 启动清空时有删不掉的（Windows 上被别的应用打开着的分割文件，这里用只读目录模拟）：
    /// 其余照删，目录还在，报错交给调用方记日志后继续启动（M08 规则 6）
    #[cfg(unix)]
    #[test]
    fn clear_dir_skips_entries_it_cannot_delete() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("xpaste-clear-locked-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        let locked = dir.join("7-1");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("1.png"), b"a").unwrap();
        std::fs::create_dir_all(dir.join("8-2")).unwrap();
        std::fs::write(dir.join("8-2").join("1.png"), b"b").unwrap();
        std::fs::write(dir.join("loose.png"), b"c").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = clear_dir(&dir);
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(r.is_err());
        let mut left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["7-1"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 历史钉图写 pins/<n>.png 写到一半失败（磁盘满）：不留半张图，错误是给用户看的中文；
    /// 目录建不出来（上一级是个文件）同样报错（M23 规则 9）
    #[test]
    fn pin_file_write_failure_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("xpaste-pin-write-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        let path = dir.join("pins").join("3.png");
        let e = write_pin_file_via(&path, b"0123456789", |p, b| {
            std::fs::write(p, &b[..4])?;
            Err(std::io::ErrorKind::StorageFull.into())
        })
        .unwrap_err();
        assert_eq!(e.to_string(), "磁盘空间不足，文件没能写进去");
        assert!(!path.exists());
        std::fs::remove_dir_all(dir.join("pins")).unwrap();
        std::fs::write(dir.join("pins"), b"not a dir").unwrap();
        assert!(write_pin_file(&path, b"png").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn previous_window_handed_back_once() {
        let mut s = Session::default();
        s.try_begin();
        s.previous_window = Some(7);
        // 动作完成（提示条）时交还；之后 shot_cancel 结束会话时不再切回
        assert_eq!(s.finish(Instant::now()), Some(7));
        assert_eq!(s.end(), None);
        // Esc 直接退出：结束会话时交还
        s.try_begin();
        s.previous_window = Some(9);
        assert_eq!(s.end(), Some(9));
        assert_eq!(s.end(), None);
    }

    #[test]
    fn pin_zoom_is_window_over_full_size() {
        assert_eq!(pin_zoom(300.0, 300.0, 1.0), 1.0);
        assert_eq!(pin_zoom(450.0, 1500.0, 1.5), 0.2); // Windows 150%：窗口 450 物理像素 = 300 逻辑
    }

    #[test]
    fn fit_center_caps_at_sixty_percent() {
        let work = crate::panel::Rect {
            x: 0.0,
            y: 25.0,
            w: 1440.0,
            h: 875.0,
        };
        assert_eq!(
            fit_center((640.0, 400.0), work),
            (400.0, 262.5, 640.0, 400.0)
        );
        let (_, _, w, h) = fit_center((3000.0, 1000.0), work);
        assert_eq!((w, h), (864.0, 288.0)); // 宽到 60% 为止，等比
    }

    #[test]
    fn pin_bounds_in_native_units() {
        let r = LRect {
            x: 10.0,
            y: 20.0,
            w: 300.0,
            h: 200.0,
        };
        // macOS：原生单位就是点
        assert_eq!(
            pin_bounds((1512.0, 0.0), 2.0, r, true),
            ((1522.0, 20.0), (300.0, 200.0))
        );
        // Windows：物理像素
        assert_eq!(
            pin_bounds((-2880.0, 0.0), 1.5, r, false),
            ((-2865.0, 30.0), (450.0, 300.0))
        ); // 125% 时选区换成物理像素带小数：四舍五入（和前端导出的 PNG 一样大），不截断
        let f = LRect {
            x: 10.5,
            y: 20.5,
            w: 300.5,
            h: 200.5,
        };
        assert_eq!(
            pin_bounds((0.0, 0.0), 1.25, f, false),
            ((13.0, 26.0), (376.0, 251.0))
        );
    }

    #[test]
    fn pin_shrinks_to_texture_limit() {
        assert_eq!(pin_shrink(1000.0, 2.0), 1.0);
        // 5K 屏整屏贴图（2560 点，2 倍）放大到 400%：长边 10240 点 = 20480 物理像素
        assert_eq!(pin_shrink(10240.0, 2.0), 0.8);
        assert_eq!(pin_shrink(8192.0, 2.0), 1.0, "正好 16384 不缩");
    }

    #[test]
    fn pin_index_from_label() {
        assert_eq!(pin_index("pin-12"), Some(12));
        assert_eq!(pin_index("shot-1"), None);
    }

    #[test]
    fn stale_generation_ready_is_ignored() {
        let mut s = Session::default();
        s.try_begin();
        let g1 = s.generation();
        s.end();
        s.try_begin();
        s.set_frames(screens(vec![frame((0.0, 0.0), (10.0, 10.0), 1.0)]));
        assert_eq!(s.mark_ready(g1, 0), None, "上一次截图的遮罩迟到的就绪不算");
        assert_eq!(s.payload(0).map(|p| p.index), None, "还没有载荷");
        assert_eq!(s.mark_ready(s.generation(), 0), Some(true));
    }

    #[test]
    fn finish_drops_frames_and_blocks_begin_until_stale() {
        let t0 = Instant::now();
        let mut s = Session::default();
        s.try_begin_at(t0, false);
        let g = s.generation();
        s.set_frames(screens(vec![frame((0.0, 0.0), (10.0, 10.0), 1.0)]));
        s.mark_ready(g, 0);
        let t1 = t0 + Duration::from_secs(10);
        s.finish(t1);
        assert!(s.screen(0).is_none(), "动作完成即释放冻结图");
        assert!(s.is_current(g), "提示条期间会话仍在");
        assert_eq!(s.mark_ready(g, 0), None, "提示条期间不能再上屏");
        assert!(!s.capturing(g));
        assert!(s.showing_toast(g));
        assert!(!s.toast_expired(t1 + STALE));
        assert!(s.toast_expired(t1 + STALE + Duration::from_millis(1)));
        assert_eq!(
            s.try_begin_at(t1 + Duration::from_secs(1), false),
            Press::Ignore,
            "提示条期间按快捷键忽略，不退出"
        );
        // 前端没调 shot_cancel 时，下次快捷键照常开始
        assert_eq!(
            s.try_begin_at(t1 + Duration::from_millis(3001), false),
            Press::Begin
        );
    }

    #[test]
    fn second_finish_is_refused_until_released() {
        let mut s = Session::default();
        s.try_begin();
        assert!(s.claim_finish());
        assert!(!s.claim_finish(), "识别文字还在跑，第二个动作被拒绝");
        s.release_finish();
        assert!(s.claim_finish(), "上一个动作失败后可以重试");
        s.finish(Instant::now());
        s.end();
        s.try_begin();
        assert!(s.claim_finish(), "新的一次截图重新可认领");
    }

    #[test]
    fn tr_text_cleared_on_end() {
        let mut s = Session::default();
        s.try_begin();
        s.tr_text = Some("原文".into());
        s.end();
        assert_eq!(s.tr_text, None, "截图结束后不再留着原文");
        s.try_begin();
        s.tr_text = Some("原文".into());
        s.finish(Instant::now());
        assert_eq!(s.tr_text, None, "复制译文后进入提示条模式，不能再换用");
    }

    /// 翻译中换用：序号加一，旧请求据此中止（M26 规则 16）。
    #[test]
    fn next_tr_supersedes() {
        let mut s = Session::default();
        let a = s.next_tr();
        let b = s.next_tr();
        assert_ne!(a, b);
        assert_eq!(s.tr_seq, b);
    }

    #[test]
    fn parse_rect_rejects_non_finite() {
        assert_eq!(parse_rect("NaN,0,10,10"), None);
        assert_eq!(parse_rect("0,0,inf,10"), None);
    }

    #[test]
    fn save_dir_falls_back_to_default() {
        let d = Path::new("/d");
        let shot = |s: &str, base: Option<&str>| {
            resolve_dir(s, base.map(PathBuf::from), d, "shots", "截图")
        };
        // Windows 上 `/mine` 不是绝对路径
        let mine = if cfg!(windows) { r"C:\mine" } else { "/mine" };
        assert_eq!(shot(mine, Some("/p")), PathBuf::from(mine));
        assert_eq!(shot("", Some("/p")), PathBuf::from("/p/xPaste"));
        assert_eq!(shot("", None), PathBuf::from("/d/shots"));
        assert_eq!(shot("shots", Some("/p")), PathBuf::from("/p/xPaste"));
        // 录屏：影片文件夹取不到时落到 recordings
        assert_eq!(
            resolve_dir("recs", None, d, "recordings", "录屏"),
            PathBuf::from("/d/recordings")
        );
    }

    #[test]
    fn write_unique_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("xpaste-shot-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("截图 s.png"), b"old").unwrap();
        assert_eq!(
            write_unique(&dir, "截图", "s", b"new").unwrap(),
            "截图 s 2.png"
        );
        assert_eq!(std::fs::read(dir.join("截图 s.png")).unwrap(), b"old");
        assert_eq!(std::fs::read(dir.join("截图 s 2.png")).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 写到一半失败（磁盘满）：不留半截文件，别的文件不动
    #[test]
    fn write_new_removes_half_file() {
        use std::io::{Error, ErrorKind, Write};
        let dir = std::env::temp_dir().join(format!("xpaste-shot-half-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let r = write_new(
            || dir.join("a.png"),
            |f| {
                f.write_all(b"half")?;
                Err(Error::from(ErrorKind::StorageFull))
            },
        );
        assert_eq!(r.unwrap_err().kind(), ErrorKind::StorageFull);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        // 一直撞名：报错，不动占着名字的那个
        std::fs::write(dir.join("a.png"), b"mine").unwrap();
        let r = write_new(|| dir.join("a.png"), |f| f.write_all(b"x"));
        assert_eq!(r.unwrap_err().kind(), ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), b"mine");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_unique_named_skips_existing() {
        let dir = std::env::temp_dir().join(format!("xpaste-shot-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x-1.png"), b"old").unwrap();
        assert_eq!(
            write_unique_named(&dir, "x", 1, b"new").unwrap(),
            "x-1 2.png"
        );
        assert_eq!(write_unique_named(&dir, "x", 2, b"n2").unwrap(), "x-2.png");
        assert_eq!(std::fs::read(dir.join("x-1.png")).unwrap(), b"old");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn overlay_index_from_label() {
        assert_eq!(overlay_index("shot-2"), Some(2));
        assert_eq!(overlay_index("panel"), None);
        assert_eq!(overlay_index("shot-x"), None);
    }
}
