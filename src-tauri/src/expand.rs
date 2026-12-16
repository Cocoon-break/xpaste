//! 自动展开（M25 规则 14）：在别的应用里打出允许自动展开的片段的关键词，删掉关键词、粘贴片段内容、
//! 再把原剪切板放回去；两次写剪切板都不进历史，算这条片段用过一次。
//!
//! 线程：打字回调（macOS 主线程，Windows 钩子线程）只记字、比对关键词，要很快返回；对上了就暂停记字，
//! 交给 `expand-run` 线程做跳过检查（安全输入、前台是自己、输入法组字）和展开。macOS 上的 TIS 查询、
//! 发按键要在主线程，由 `expand-run` 切过去并等结果。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use xpaste_core::expand::{TypeBuffer, fill};
use xpaste_core::{Flavor, Snapshot, text_flavor};
use xpaste_platform::{KeyInput, PlatformError, TypingWatch};

use crate::commands::records::now_date_time;
use crate::error::AppError;
use crate::events::{RECORD_UPDATED, emit_summary};
use crate::state::AppState;

/// 粘贴后等多久再恢复原剪切板（M25 规则 14）。建议值：有应用在恢复之后才读剪切板时调大，见真机验收
const RESTORE_DELAY_MS: u64 = 300;
/// 自动展开发退格、← 前最多等修饰键松开这么久：按着 Shift 时退格、← 会变成选中。等的时候剪切板还是片段内容，不能等太久
const KEYS_UP_MS: u64 = 300;

struct Runtime {
    buf: TypeBuffer,
    /// 允许自动展开的（片段 id，关键词）
    keywords: Vec<(i64, String)>,
    /// 该不该装监听（`want_watch` 的结果）
    want: bool,
    watch: Option<TypingWatch>,
    /// 有线程正在装监听（装的时候不持锁），别的不再重复装
    installing: bool,
}

static RT: LazyLock<Mutex<Runtime>> = LazyLock::new(|| {
    Mutex::new(Runtime {
        buf: TypeBuffer::new(),
        keywords: Vec::new(),
        want: false,
        watch: None,
        installing: false,
    })
});

/// 对上关键词、暂停记字以后，用户又打了字、退格或点了鼠标（M25 规则 14）
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// 展开进行中（写剪切板、粘贴、恢复期间）
static BUSY: AtomicBool = AtomicBool::new(false);

fn rt() -> MutexGuard<'static, Runtime> {
    RT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 展开进行中时为 true：传送带这时不把剪切板的变化当成让出。
pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

/// 总开关开着、有允许自动展开的片段、有辅助功能权限，才装打字监听；否则连监听都不装（M25 规则 14）。
fn want_watch(auto_expand: bool, n_auto: usize, trusted: bool) -> bool {
    auto_expand && n_auto > 0 && trusted
}

/// 片段增删改、导入以后：重读关键词表，按需装卸监听。
pub fn refresh(app: &AppHandle) {
    configure(app);
}

/// 读设置和允许自动展开的片段，按需装上或卸掉打字监听（启动、保存设置、拿到权限时调）。
pub fn configure(app: &AppHandle) {
    let state = app.state::<AppState>();
    let auto = state.settings().auto_expand;
    let keywords = if auto {
        state.store().auto_snippets().unwrap_or_else(|e| {
            log::warn!("自动展开 读关键词失败：{e}");
            Vec::new()
        })
    } else {
        Vec::new()
    };
    let trusted = xpaste_platform::accessibility_trusted();
    let want = want_watch(auto, keywords.len(), trusted);
    if auto && !keywords.is_empty() && !trusted {
        log::info!("expand 跳过 reason=perm");
    }
    let old = {
        let mut rt = rt();
        rt.keywords = keywords;
        rt.want = want;
        if want == rt.watch.is_some() {
            return;
        }
        rt.buf.reset();
        rt.watch.take()
    };
    if let Some(old) = old {
        // 放锁后在别的线程丢：Windows 上要等钩子线程退出（最多 500 ms），钩子回调也要拿这把锁
        spawn(app, "expand-unwatch", move |_| drop(old));
        log::info!("自动展开 停止监听打字");
    } else if want {
        // macOS 必须在主线程装；Windows 装的时候要等钩子线程就绪，在别的线程装
        #[cfg(target_os = "macos")]
        crate::panel::on_main(app, install_watch);
        #[cfg(not(target_os = "macos"))]
        spawn(app, "expand-watch", install_watch);
    }
}

fn install_watch(app: &AppHandle) {
    {
        let mut rt = rt();
        if !rt.want || rt.watch.is_some() || rt.installing {
            return;
        }
        rt.installing = true;
    }
    let a = app.clone();
    let watch = xpaste_platform::watch_typing(move |k| on_key(&a, k));
    let unwanted = {
        let mut rt = rt();
        rt.installing = false;
        match watch {
            Some(w) if rt.want => {
                rt.watch = Some(w);
                log::info!("自动展开 开始监听打字");
                None
            }
            None => {
                log::warn!("自动展开 打字监听装不上");
                None
            }
            // 装的这会儿又不要了：放锁后丢
            other => other,
        }
    };
    drop(unwanted);
}

/// 打字回调：只记字、比对，对上了暂停记字、交给 `expand-run` 线程。不在这里做跨进程、要主线程的查询。
fn on_key(app: &AppHandle, k: KeyInput) {
    if let Some((id, n)) = feed(&k)
        && !spawn(app, "expand-run", move |a| run(a, id, n))
    {
        rt().buf.set_suspended(false);
    }
}

/// 记一次输入；对上关键词时暂停记字，返回（片段 id，关键词字符数）。
fn feed(k: &KeyInput) -> Option<(i64, usize)> {
    let mut rt = rt();
    let Runtime { buf, keywords, .. } = &mut *rt;
    // 对上关键词到删掉它之间又有输入：光标、内容可能变了，退格会删错字（M25 规则 14）
    if buf.suspended() && *k != KeyInput::Ignore {
        INTERRUPTED.store(true, Ordering::SeqCst);
    }
    match k {
        KeyInput::Chars(s) => buf.push(s),
        KeyInput::Backspace => buf.backspace(),
        KeyInput::Reset => buf.reset(),
        KeyInput::Ignore => {}
    }
    // 只在打出字时比对：退格退到关键词上不算打出了它
    let hit = matches!(k, KeyInput::Chars(_))
        .then(|| buf.find(keywords))
        .flatten();
    if hit.is_some() {
        // 清空再暂停：暂停期间打的字不记，也不会再对上同一个关键词
        buf.reset();
        buf.set_suspended(true);
        INTERRUPTED.store(false, Ordering::SeqCst);
    }
    hit
}

/// `expand-run` 线程：跳过检查，过了就展开（见 `run_expansion`）。
fn run(app: &AppHandle, id: i64, kw_chars: usize) {
    let state = app.state::<AppState>();
    let t0 = Instant::now();
    match run_expansion(&state, &Real(app), id, kw_chars) {
        Ok(None) => {}
        Ok(Some(chars)) => {
            emit_summary(app, RECORD_UPDATED, id);
            log::info!(
                "expand id={id} chars={chars} ms={}",
                t0.elapsed().as_millis()
            );
        }
        Err(e) => log::warn!("expand 失败 id={id}：{e}"),
    }
}

/// 展开结束时（成功、跳过、出错、panic 都算）恢复记字（恢复时清空）；这次开了 `writing` 和 `BUSY` 才关，
/// 不替别处（面板粘贴）关掉它们，采集管道也不会一直把变化当成自身写入跳过。
struct Finish<'a> {
    state: &'a AppState,
    /// `writing`、`BUSY` 是这次开的、还没关
    writing: bool,
}

impl Finish<'_> {
    fn begin_write(&mut self) {
        BUSY.store(true, Ordering::SeqCst);
        self.state.writing.store(true, Ordering::SeqCst);
        self.writing = true;
    }

    fn end_write(&mut self) {
        if std::mem::take(&mut self.writing) {
            self.state.writing.store(false, Ordering::SeqCst);
            BUSY.store(false, Ordering::SeqCst);
        }
    }
}

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        self.end_write();
        rt().buf.set_suspended(false);
    }
}

/// 最多等 `ms` 毫秒让修饰键松开，松开了为 true：按着 Shift 时退格、← 会变成选中。
/// macOS 只看实体键（刚发的 ⌘V 不算）；Windows 的 `GetAsyncKeyState` 也算注入的按键，
/// 但我们发的 Ctrl+V 带了 Ctrl 松开，不会留着。
pub(crate) fn wait_keys_up(ms: u64) -> bool {
    let t0 = Instant::now();
    while xpaste_platform::modifiers_down() {
        if t0.elapsed() >= Duration::from_millis(ms) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

/// 展开（M25 规则 14、15）：跳过检查 → 读原剪切板 → 写片段内容 → 退格删关键词 → 粘贴 → 移光标 → 等一会儿
/// → 剪切板没被别人改过就写回原来的 → 算用过一次。两次写入都不进历史：整个过程 `writing` 一直开着，
/// 结束时 `last_write_seq` 记最后一次写入的序号。两端的监听都是处理时才读序号（macOS 300 ms 轮询，
/// Windows 收到通知后等 40 ms 再读并去重），内容那次的变化在 300 ms 等待里就被处理、按 `writing` 跳过；
/// 写回那次靠 `last_write_seq` 跳过。
///
/// 先写内容再删关键词：写不上就直接放弃，关键词留在屏幕上。写上以后发退格失败、或发退格前一刻发现用户
/// 又有输入，都把原剪切板放回去；粘贴失败也照样写回原剪切板，再报错。
/// 返回粘贴出去的字符数；跳过、或因用户又有输入放弃时返回 None。
fn run_expansion(
    state: &AppState,
    p: &impl Platform,
    id: i64,
    kw_chars: usize,
) -> Result<Option<usize>, AppError> {
    // 跳过检查 panic 时也要恢复记字
    let mut done = Finish {
        state,
        writing: false,
    };
    if let Some(reason) = p.skip_reason() {
        log::info!("expand 跳过 reason={reason}");
        return Ok(None);
    }
    let text = state
        .store()
        .snippet_text(id)?
        .ok_or_else(|| AppError::Invalid("片段不存在".into()))?;
    let snap = p.read_snapshot();
    // 密码管理器标记的敏感内容当作空剪切板：不填进 {clipboard}，也不去掉标记写回（M25 规则 14、15）
    let (orig, clip) = if snap.sensitive {
        (Vec::new(), None)
    } else {
        (snap.flavors, snap.text)
    };
    let (date, time) = now_date_time();
    let filled = fill(&text, clip.as_deref(), &date, &time);
    let orig_seq = p.change_count();
    if p.typed_meanwhile() {
        log::info!("expand 跳过 reason=typing");
        return Ok(None);
    }
    // 写回原剪切板，返回写入序号；失败记警告
    let restore = || match p.write(&orig) {
        Ok(s) => {
            crate::belt::restored(orig_seq, s);
            crate::mixer::restored(orig_seq, s);
            Some(s)
        }
        Err(e) => {
            log::warn!("expand 恢复剪切板失败 id={id}：{e}");
            None
        }
    };
    done.begin_write();
    let seq = match p.write(&[text_flavor(&filled.text)]) {
        Ok(s) => s,
        Err(e) => {
            // macOS 先清空再写，写失败时剪切板可能已经空了：变了就尽力放回原来的
            if !orig.is_empty()
                && p.change_count() != orig_seq
                && let Some(s) = restore()
            {
                state.last_write_seq.store(s, Ordering::SeqCst);
            }
            return Err(platform_err(e));
        }
    };
    let pasted = p.send_backspaces(kw_chars).and_then(|sent| {
        if !sent {
            log::info!("expand 跳过 reason=typing");
            return Ok(false);
        }
        let r = p.paste().and_then(|()| match filled.cursor_back {
            0 => Ok(()),
            // Windows 上按着 Shift（等）发 ← 会变成选中：等不到松开就不移光标
            n if p.keys_up() => p.send_left(n),
            n => {
                log::info!("expand 修饰键没松开，不移光标 n={n}");
                Ok(())
            }
        });
        p.sleep(RESTORE_DELAY_MS);
        r.map(|()| true)
    });
    // 等待期间用户又复制了别的：不恢复，留着用户的
    let last = (!orig.is_empty() && p.change_count() == seq)
        .then(restore)
        .flatten()
        .unwrap_or(seq);
    // 先记序号再关 `writing`，中间没有空当
    state.last_write_seq.store(last, Ordering::SeqCst);
    done.end_write();
    if !pasted.map_err(platform_err)? {
        return Ok(None);
    }
    // 和面板粘贴片段一样算用过一次（M25 规则 9），但不挪到最前
    state.store().bump_use(id, false, crate::clock::now_ms())?;
    Ok(Some(filled.text.chars().count()))
}

fn platform_err(e: PlatformError) -> AppError {
    AppError::Invalid(e.to_string())
}

/// 展开用到的系统调用，测试里换成记录调用的假实现。
trait Platform {
    /// 不展开的情况（M25 规则 14）：安全输入开着、前台是 xPaste 自己、输入法正在组字
    fn skip_reason(&self) -> Option<&'static str>;
    /// 发退格前一刻再看用户有没有又输入，有就不发、返回 false（macOS 上和打字回调同在主线程，几乎没有空当：主线程队列里还没交给监听的按键看不到）
    fn send_backspaces(&self, n: usize) -> Result<bool, PlatformError>;
    fn write(&self, flavors: &[Flavor]) -> Result<u64, PlatformError>;
    /// 原剪切板（全部格式和其中的文字，`{clipboard}` 用）；读不到时为空
    fn read_snapshot(&self) -> Snapshot;
    /// 等修饰键松开后，看对上关键词以来用户有没有又打字、退格或点鼠标
    fn typed_meanwhile(&self) -> bool;
    fn paste(&self) -> Result<(), PlatformError>;
    fn send_left(&self, n: usize) -> Result<(), PlatformError>;
    /// 发 ← 前等修饰键松开（见 `wait_keys_up`）；macOS 发的 ← 不带按着的修饰键，直接为 true
    fn keys_up(&self) -> bool;
    fn change_count(&self) -> u64;
    fn sleep(&self, ms: u64);
}

struct Real<'a>(&'a AppHandle);

impl Real<'_> {
    /// macOS 上发按键要在主线程
    fn keys<T: Send + 'static>(
        &self,
        f: impl FnOnce() -> Result<T, PlatformError> + Send + 'static,
    ) -> Result<T, PlatformError> {
        on_main_wait(self.0, f)
            .unwrap_or_else(|| Err(PlatformError::Input("切换到主线程失败".into())))
    }
}

impl Platform for Real<'_> {
    fn skip_reason(&self) -> Option<&'static str> {
        let checks = on_main_wait(self.0, || {
            let ime = xpaste_platform::ime_composing_likely();
            // 调试构建里看输入法检测对不对：只记检测结果和输入法模式 ID，不记打的字
            if cfg!(debug_assertions) {
                log::debug!(
                    "expand ime={ime} mode={:?}",
                    xpaste_platform::input_mode_id()
                );
            }
            (
                xpaste_platform::secure_input_on(),
                xpaste_platform::frontmost_is_self(),
                ime,
            )
        });
        // 切不到主线程时照常展开：发按键同样要切过去，失败了记警告
        match checks.unwrap_or_default() {
            (true, _, _) => Some("secure"),
            (_, true, _) => Some("self"),
            (_, _, true) => Some("ime"),
            _ => None,
        }
    }
    fn send_backspaces(&self, n: usize) -> Result<bool, PlatformError> {
        self.keys(move || {
            if INTERRUPTED.load(Ordering::SeqCst) {
                return Ok(false);
            }
            xpaste_platform::send_backspaces(n).map(|()| true)
        })
    }
    fn write(&self, flavors: &[Flavor]) -> Result<u64, PlatformError> {
        xpaste_platform::write(flavors)
    }
    fn read_snapshot(&self) -> Snapshot {
        // 敏感内容只读标记、不读内容
        xpaste_platform::read_snapshot(true)
            .ok()
            .flatten()
            .unwrap_or_default()
    }
    fn typed_meanwhile(&self) -> bool {
        wait_keys_up(KEYS_UP_MS);
        INTERRUPTED.load(Ordering::SeqCst)
    }
    fn paste(&self) -> Result<(), PlatformError> {
        self.keys(|| xpaste_platform::paste(None))
    }
    fn send_left(&self, n: usize) -> Result<(), PlatformError> {
        self.keys(move || xpaste_platform::send_left(n))
    }
    fn keys_up(&self) -> bool {
        xpaste_platform::PLAIN_KEYS_IGNORE_HELD_MODIFIERS || wait_keys_up(KEYS_UP_MS)
    }
    fn change_count(&self) -> u64 {
        xpaste_platform::change_count()
    }
    fn sleep(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// macOS 切到主线程跑 `f` 并等结果（TIS、发按键要在主线程）；别的平台就地跑。切不过去时为 None。
fn on_main_wait<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    if !cfg!(target_os = "macos") {
        return Some(f());
    }
    let (tx, rx) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .ok()?;
    rx.recv().ok()
}

/// 起一个具名线程；起不来时记警告并返回 false。
fn spawn(app: &AppHandle, name: &str, f: impl FnOnce(&AppHandle) + Send + 'static) -> bool {
    let app = app.clone();
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || f(&app))
        .inspect_err(|e| log::warn!("自动展开线程 {name} 启动失败：{e}"))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::Ordering;
    use xpaste_core::{Flavor, SnippetMeta, text_flavor};

    use crate::state::AppState;

    /// 记下收到的调用；`copy_while_waiting` 时在等待期间把变化计数加 1（用户又复制了别的）。
    struct Fake<'a> {
        state: &'a AppState,
        calls: RefCell<Vec<String>>,
        count: Cell<u64>,
        copy_while_waiting: bool,
        fail_backspaces: bool,
        fail_paste: bool,
        /// 对上关键词以后用户又打了字
        typed: bool,
        /// 原剪切板是密码管理器标记的敏感内容
        sensitive: bool,
        /// 跳过检查的结果（安全输入、输入法组字等）
        skip: Option<&'static str>,
        /// 下一次写剪切板失败，失败前已清空了剪切板（变化计数加 1，像 macOS 的 clearContents）
        fail_write: Cell<bool>,
        /// 发退格前一刻（主线程上）发现用户又有输入
        interrupt_at_backspaces: bool,
        /// 修饰键一直按着不松
        keys_held: bool,
    }

    impl<'a> Fake<'a> {
        fn new(state: &'a AppState) -> Self {
            Self {
                state,
                calls: RefCell::default(),
                count: Cell::new(10),
                copy_while_waiting: false,
                fail_backspaces: false,
                fail_paste: false,
                typed: false,
                sensitive: false,
                skip: None,
                fail_write: Cell::new(false),
                interrupt_at_backspaces: false,
                keys_held: false,
            }
        }
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    fn text_of(f: &[Flavor]) -> String {
        if cfg!(windows) {
            let u: Vec<u16> = f[0]
                .data
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&u)
        } else {
            String::from_utf8_lossy(&f[0].data).into()
        }
    }

    impl Platform for Fake<'_> {
        fn skip_reason(&self) -> Option<&'static str> {
            self.skip
        }
        fn send_backspaces(&self, n: usize) -> Result<bool, PlatformError> {
            if self.interrupt_at_backspaces {
                return Ok(false);
            }
            self.calls.borrow_mut().push(format!("bs{n}"));
            if self.fail_backspaces {
                return Err(PlatformError::Input("假的".into()));
            }
            Ok(true)
        }
        fn write(&self, flavors: &[Flavor]) -> Result<u64, PlatformError> {
            // 两次写入都在 writing 期间：采集线程按自身写入跳过
            assert!(self.state.writing.load(Ordering::SeqCst));
            if self.fail_write.replace(false) {
                self.count.set(self.count.get() + 1);
                return Err(PlatformError::Clipboard("假的".into()));
            }
            self.calls
                .borrow_mut()
                .push(format!("write:{}", text_of(flavors)));
            self.count.set(self.count.get() + 1);
            Ok(self.count.get())
        }
        fn read_snapshot(&self) -> Snapshot {
            Snapshot {
                flavors: vec![text_flavor("原来的")],
                text: Some("原来的".into()),
                sensitive: self.sensitive,
                ..Default::default()
            }
        }
        fn typed_meanwhile(&self) -> bool {
            self.typed
        }
        fn paste(&self) -> Result<(), PlatformError> {
            self.calls.borrow_mut().push("paste".into());
            if self.fail_paste {
                return Err(PlatformError::Input("假的".into()));
            }
            Ok(())
        }
        fn send_left(&self, n: usize) -> Result<(), PlatformError> {
            self.calls.borrow_mut().push(format!("left{n}"));
            Ok(())
        }
        fn keys_up(&self) -> bool {
            !self.keys_held
        }
        fn change_count(&self) -> u64 {
            self.count.get()
        }
        fn sleep(&self, ms: u64) {
            assert_eq!(ms, RESTORE_DELAY_MS);
            if self.copy_while_waiting {
                self.count.set(self.count.get() + 1);
            }
        }
    }

    fn snippet(state: &AppState, text: &str) -> i64 {
        let meta = SnippetMeta {
            keyword: Some("hsn".into()),
            auto_expand: true,
        };
        state
            .store()
            .create_snippet("地址", text, &meta, 1)
            .unwrap()
    }

    /// 结束时会恢复全局的记字状态：用到 `run_expansion` 的测试排队跑，免得互相清掉对方的字
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 记字恢复了：打出关键词能对上
    fn buffer_resumed() -> bool {
        let mut rt = rt();
        rt.buf.push("hsn");
        let hit = rt.buf.find(&[(1, "hsn".into())]).is_some();
        rt.buf.reset();
        hit
    }

    fn uses(state: &AppState, id: i64) -> u32 {
        state.store().live_summary(id).unwrap().unwrap().uses
    }

    #[test]
    fn expansion_does_not_enter_history_and_bumps_use() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "前{clipboard}后");
        let fake = Fake::new(&state);
        run_expansion(&state, &fake, id, 3).unwrap();
        assert_eq!(
            fake.calls(),
            ["write:前原来的后", "bs3", "paste", "write:原来的"]
        );
        // 恢复那次是最后的写入：记下它、清掉 writing
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 12);
        assert!(!state.writing.load(Ordering::SeqCst));
        assert!(!busy());
        assert_eq!(uses(&state, id), 1);
    }

    #[test]
    fn backspace_failure_restores_clipboard_and_resumes() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "内容");
        rt().buf.set_suspended(true);
        let mut fake = Fake::new(&state);
        fake.fail_backspaces = true;
        assert!(run_expansion(&state, &fake, id, 3).is_err());
        // 内容已经写上了：放回原剪切板，不粘贴
        assert_eq!(fake.calls(), ["write:内容", "bs3", "write:原来的"]);
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 12);
        assert!(!state.writing.load(Ordering::SeqCst));
        assert!(!busy());
        assert!(buffer_resumed());
        assert_eq!(uses(&state, id), 0);
    }

    #[test]
    fn paste_failure_still_restores() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "内容");
        let mut fake = Fake::new(&state);
        fake.fail_paste = true;
        assert!(run_expansion(&state, &fake, id, 3).is_err());
        assert_eq!(fake.calls(), ["write:内容", "bs3", "paste", "write:原来的"]);
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 12);
        assert!(!state.writing.load(Ordering::SeqCst));
        assert_eq!(uses(&state, id), 0);
    }

    #[test]
    fn no_restore_when_user_copied_meanwhile() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "内容");
        let mut fake = Fake::new(&state);
        fake.copy_while_waiting = true;
        run_expansion(&state, &fake, id, 3).unwrap();
        assert_eq!(fake.calls(), ["write:内容", "bs3", "paste"]);
        // 自身写入只记内容那次；用户这次复制发生在 writing 期间，同样不进历史（已知限制）
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 11);
        assert!(!state.writing.load(Ordering::SeqCst));
    }

    #[test]
    fn cursor_moves_left() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "a{cursor}bc");
        let fake = Fake::new(&state);
        run_expansion(&state, &fake, id, 3).unwrap();
        assert_eq!(
            fake.calls(),
            ["write:abc", "bs3", "paste", "left2", "write:原来的"]
        );
    }

    #[test]
    fn typing_before_backspaces_cancels() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "内容");
        rt().buf.set_suspended(true);
        let mut fake = Fake::new(&state);
        fake.typed = true;
        // 别处（面板粘贴）正开着 writing：跳过时不能替它关掉
        state.writing.store(true, Ordering::SeqCst);
        assert_eq!(run_expansion(&state, &fake, id, 3).unwrap(), None);
        // 不发退格、不写剪切板
        assert!(fake.calls().is_empty());
        assert!(state.writing.load(Ordering::SeqCst));
        assert!(!busy());
        assert!(buffer_resumed());
        assert_eq!(uses(&state, id), 0);
    }

    #[test]
    fn skip_leaves_others_writing_alone() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "内容");
        for reason in ["secure", "self", "ime"] {
            rt().buf.set_suspended(true);
            let mut fake = Fake::new(&state);
            fake.skip = Some(reason);
            state.writing.store(true, Ordering::SeqCst);
            assert_eq!(run_expansion(&state, &fake, id, 3).unwrap(), None);
            assert!(fake.calls().is_empty());
            // writing 不是这次开的，不关
            assert!(state.writing.load(Ordering::SeqCst), "{reason}");
            assert!(buffer_resumed(), "{reason}");
        }
        assert_eq!(uses(&state, id), 0);
    }

    #[test]
    fn write_failure_keeps_keyword() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "内容");
        rt().buf.set_suspended(true);
        let fake = Fake::new(&state);
        fake.fail_write.set(true);
        assert!(run_expansion(&state, &fake, id, 3).is_err());
        // 没写上就不删关键词；剪切板可能已被清空，尽力放回原来的，这次写入同样不进历史
        assert_eq!(fake.calls(), ["write:原来的"]);
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 12);
        assert!(!state.writing.load(Ordering::SeqCst));
        assert!(!busy());
        assert!(buffer_resumed());
        assert_eq!(uses(&state, id), 0);
        // 敏感的原剪切板不写回
        let mut fake = Fake::new(&state);
        fake.sensitive = true;
        fake.fail_write.set(true);
        assert!(run_expansion(&state, &fake, id, 3).is_err());
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn input_right_before_backspaces_restores_clipboard() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "内容");
        let mut fake = Fake::new(&state);
        fake.interrupt_at_backspaces = true;
        assert_eq!(run_expansion(&state, &fake, id, 3).unwrap(), None);
        // 内容已写上：不发退格、不粘贴，放回原剪切板
        assert_eq!(fake.calls(), ["write:内容", "write:原来的"]);
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 12);
        assert!(!state.writing.load(Ordering::SeqCst));
        assert!(!busy());
        assert_eq!(uses(&state, id), 0);
    }

    #[test]
    fn held_modifier_skips_cursor_move() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "a{cursor}bc");
        let mut fake = Fake::new(&state);
        fake.keys_held = true;
        // 按着 Shift 发 ← 会变成选中：不移光标，其余照常
        assert_eq!(run_expansion(&state, &fake, id, 3).unwrap(), Some(3));
        assert_eq!(fake.calls(), ["write:abc", "bs3", "paste", "write:原来的"]);
    }

    #[test]
    fn sensitive_clipboard_is_neither_filled_nor_restored() {
        let _s = serial();
        let state = AppState::for_test();
        let id = snippet(&state, "前{clipboard}后");
        let mut fake = Fake::new(&state);
        fake.sensitive = true;
        assert_eq!(run_expansion(&state, &fake, id, 3).unwrap(), Some(2));
        // 片段内容留在剪切板上，不把敏感内容去掉标记写回
        assert_eq!(fake.calls(), ["write:前后", "bs3", "paste"]);
        assert_eq!(state.last_write_seq.load(Ordering::SeqCst), 11);
        assert!(!state.writing.load(Ordering::SeqCst));
    }

    #[test]
    fn input_while_suspended_marks_typed() {
        let _s = serial();
        rt().keywords = vec![(7, "hsn".into())];
        rt().buf.reset();
        for c in ["h", "s"] {
            assert_eq!(feed(&KeyInput::Chars(c.into())), None);
        }
        assert_eq!(feed(&KeyInput::Chars("n".into())), Some((7, 3)));
        assert!(!INTERRUPTED.load(Ordering::SeqCst));
        // 自己发的按键、修饰键不算
        feed(&KeyInput::Ignore);
        assert!(!INTERRUPTED.load(Ordering::SeqCst));
        for k in [
            KeyInput::Chars("x".into()),
            KeyInput::Backspace,
            KeyInput::Reset,
        ] {
            INTERRUPTED.store(false, Ordering::SeqCst);
            feed(&k);
            assert!(INTERRUPTED.load(Ordering::SeqCst), "{k:?}");
        }
        // 下一次对上关键词时清零
        rt().buf.set_suspended(false);
        for c in ["h", "s", "n"] {
            feed(&KeyInput::Chars(c.into()));
        }
        assert!(!INTERRUPTED.load(Ordering::SeqCst));
        rt().buf.set_suspended(false);
        rt().keywords.clear();
    }

    #[test]
    fn configure_installs_only_when_needed() {
        assert!(want_watch(true, 1, true));
        assert!(!want_watch(false, 1, true));
        assert!(!want_watch(true, 0, true));
        assert!(!want_watch(true, 1, false));
    }
}
