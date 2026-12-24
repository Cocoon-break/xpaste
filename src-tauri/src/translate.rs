//! 翻译分发：OpenAI 兼容接口流式请求与系统翻译（M26 规则 7、8）。
//! 日志只记 id、字数、耗时、状态码与错误类别，不写原文、译文、API Key、Base URL。

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Serialize;
pub use xpaste_core::translate::Lang;
use xpaste_core::translate::{
    DirectionError, MAX_CHARS, SseLine, chat_body, completion_text, endpoint, http_error,
    is_loopback, resolve_direction, resolve_target, sse_line,
};
use xpaste_core::{Secret, Settings};

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    System,
    OpenAi,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::System => "system",
            Engine::OpenAi => "openai",
        }
    }

    /// 翻译方式标签（`system` / `openai:{模型}`）对应的方式，M26 规则 16。
    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "system" => Some(Engine::System),
            t if t.starts_with("openai:") => Some(Engine::OpenAi),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Cfg {
    pub engine: Engine,
    pub base_url: Secret,
    pub api_key: Secret,
    pub model: String,
    pub lang: Lang,
    pub secondary: Option<Lang>,
    pub explicit: Option<Lang>,
    pub strict: bool,
    pub seq: u64,
    /// 用户手选优先于本地识别。
    pub from: Option<Lang>,
}

/// 读设置；引擎还没选（`""`）时本机支持系统翻译就用系统翻译，否则用 OpenAI 兼容接口（M26 规则 6）。
pub fn cfg(s: &Settings) -> Cfg {
    // 没选过，或选了系统翻译但本机用不了（换到 macOS 26 以下）：按本机能力选，与设置页显示一致（M26 规则 6）
    let engine = match s.translate_engine.as_str() {
        _ if cfg!(feature = "mas") => Engine::System,
        "openai" => Engine::OpenAi,
        _ if xpaste_platform::translate_supported() => Engine::System,
        _ => Engine::OpenAi,
    };
    Cfg {
        engine,
        base_url: s.translate_base_url.clone(),
        api_key: s.translate_api_key.clone(),
        model: s.translate_model.clone(),
        lang: primary(s),
        secondary: s.translate_secondary.as_deref().and_then(Lang::from_code),
        strict: cfg!(feature = "mas"),
        explicit: None,
        seq: 0,
        from: None,
    }
}

/// 同 `cfg`，`engine` 给了就强制用它，其余字段照设置（M26 规则 16 单次指定）。
pub fn cfg_for(s: &Settings, engine: Option<Engine>) -> Cfg {
    let c = cfg(s);
    match engine {
        Some(e) => Cfg { engine: e, ..c },
        None => c,
    }
}

fn primary(s: &Settings) -> Lang {
    #[cfg(all(feature = "mas", target_os = "macos"))]
    if s.translate_primary == "system" {
        return xpaste_platform::system_locale()
            .0
            .iter()
            .find_map(|s| Lang::from_locale(s))
            .unwrap_or(Lang::En);
    }
    Lang::from_code(if cfg!(feature = "mas") {
        &s.translate_primary
    } else {
        &s.translate_lang
    })
    .unwrap_or(Lang::ZhHans)
}

impl Cfg {
    /// 每次请求只识别一次，缓存检查、增量和实际翻译共用同一结果。
    pub fn resolve(&mut self, text: &str) -> Result<Lang, Fail> {
        if text.chars().count() > MAX_CHARS {
            return Err(Fail::TooLong);
        }
        if self.strict && self.from.is_none() {
            self.from = xpaste_platform::translate_detect(text)
                .as_deref()
                .and_then(Lang::from_locale);
        }
        let target = if !self.strict && self.from.is_none() {
            self.explicit
                .unwrap_or_else(|| resolve_target(text, self.lang))
        } else {
            let primary = self.explicit.unwrap_or(self.lang);
            let secondary = if self.explicit.is_none() {
                self.secondary
            } else {
                None
            };
            resolve_direction(self.from, primary, secondary).map_err(Fail::Direction)?
        };
        self.explicit = Some(target);
        Ok(target)
    }

    /// 存库与增量里标注翻译方式的标签（M26 规则 16）。
    pub fn tag(&self) -> String {
        match self.engine {
            Engine::System => "system".into(),
            Engine::OpenAi => format!("openai:{}", self.model.trim()),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TranslationPair {
    pub source: String,
    pub target: String,
    pub state: &'static str,
}

impl TranslationPair {
    pub fn new(source: &str, target: &str, status: xpaste_platform::PackStatus) -> Self {
        use xpaste_platform::PackStatus::*;
        Self {
            source: source.into(),
            target: target.into(),
            state: match status {
                Installed => "ready",
                Download => "download",
                Unsupported => "unsupported",
            },
        }
    }
}

/// `translate-delta` 的载荷（M26 规则 3、5）。
/// 不派生 Debug：带着译文（日志不能出现剪切板内容）
#[derive(Clone, Serialize)]
pub struct Delta {
    pub id: Option<i64>,
    pub seq: u64,
    pub source: Option<&'static str>,
    pub lang: String,
    /// 翻译方式标签，见 `Cfg::tag`
    pub engine: String,
    pub text: String,
}

/// 增量合并：距上次吐出满 50 ms 才吐一次，结束时 `flush` 发完剩下的（M26 规则 3）。
/// ponytail: 只在新增量到来时检查时间，流停顿期间攒着的部分要等下一段或 flush；本机慢模型一段间隔也远超 50 ms，够用。
#[derive(Debug, Default)]
pub struct Coalescer {
    buf: String,
    last: Option<Instant>,
}

impl Coalescer {
    pub fn push(&mut self, s: &str, now: Instant) -> Option<String> {
        self.buf.push_str(s);
        let last = *self.last.get_or_insert(now);
        if now.duration_since(last) < Duration::from_millis(50) {
            return None;
        }
        self.last = Some(now);
        Some(std::mem::take(&mut self.buf))
    }

    pub fn flush(&mut self) -> Option<String> {
        (!self.buf.is_empty()).then(|| std::mem::take(&mut self.buf))
    }
}

/// 接口回了网页而不是数据时的提示（翻译、搅拌机、生图共用）。
pub const HTML_HINT: &str = "这个地址返回的是网页，不是接口。接口地址是不是少了 /v1？";

/// 失败原因：转成 `AppError` 给前端，`tag` 写日志。
#[derive(Debug)]
pub enum Fail {
    Direction(DirectionError),
    Config,
    TooLong,
    Http(u16),
    Timeout,
    Connect,
    Bad,
    /// 状态码成功但回的是网页（多半接口地址少了 /v1）
    Html,
    /// 系统翻译缺语言包：识别出的源语言代码与目标语言
    Pack {
        source: String,
        target: Lang,
    },
    Os,
    Unsupported,
    System,
    /// `on_delta` 返回 false（截图已结束）
    Aborted,
    Internal(AppError),
}

impl Fail {
    pub fn tag(&self) -> String {
        match self {
            Fail::Http(s) => format!("http={s}"),
            Fail::Direction(_) => "direction".into(),
            Fail::Config => "config".into(),
            Fail::TooLong => "toolong".into(),
            Fail::Timeout => "timeout".into(),
            Fail::Connect => "connect".into(),
            Fail::Bad => "bad".into(),
            Fail::Html => "html".into(),
            // 语言代码不是剪切板内容，记下来便于排查“缺语言包 / 语言包不对”
            Fail::Pack { source, target } => format!("pack {source}→{}", target.code()),
            Fail::Os => "os".into(),
            Fail::Unsupported => "unsupported".into(),
            Fail::System => "system".into(),
            Fail::Aborted => "aborted".into(),
            Fail::Internal(_) => "internal".into(),
        }
    }
}

impl From<Fail> for AppError {
    fn from(f: Fail) -> Self {
        let t = |s: &str| AppError::Translate(s.into());
        match f {
            Fail::Direction(DirectionError::NeedSource) => t("请选择原文语言"),
            Fail::Direction(DirectionError::NeedSecondary) => {
                t("请选择不同的目标语言，可在设置中保存第二语言")
            }
            Fail::Config => AppError::TranslateConfig,
            Fail::TooLong => t("内容太长，最多翻译 10000 字"),
            Fail::Http(s) => AppError::Translate(http_error(s)),
            Fail::Timeout => t("翻译超时"),
            Fail::Connect => t("连不上翻译接口，请检查网络或接口地址"),
            Fail::Bad => t("翻译服务返回的内容无法识别"),
            Fail::Html => t(HTML_HINT),
            Fail::Pack { source, target } => AppError::TranslatePack {
                msg: format!(
                    "系统翻译还没有{}和{}的语言包",
                    lang_name(&source),
                    target.label()
                ),
                from: source,
                to: target.code().into(),
            },
            Fail::Os => AppError::TranslateOs,
            Fail::Unsupported => t("系统翻译不支持这种语言"),
            Fail::System => t("系统翻译失败"),
            Fail::Aborted => AppError::Invalid("翻译已取消".into()),
            Fail::Internal(e) => e,
        }
    }
}

/// 语言代码的显示名：内置语言用 `Lang::label`，其余用系统的本地化名，都认不出时用原代码（M26 规则 13）。
pub fn lang_name(code: &str) -> String {
    Lang::from_code(code)
        .map(|l| l.label().to_string())
        .or_else(|| xpaste_platform::language_name(code))
        .unwrap_or_else(|| code.to_string())
}

/// 翻译 `text`：返回实际翻成的语言与去掉首尾空白的完整译文。
/// 增量经 `on_delta(实际语言, 新增部分)` 交出，它返回 false 时中止（截图已结束时用）。
pub async fn run(
    cfg: &Cfg,
    text: &str,
    on_delta: impl FnMut(Lang, &str) -> bool + Send,
) -> Result<(Lang, String), AppError> {
    Ok(exec(cfg, text, None, on_delta).await?)
}

/// OpenAI 兼容接口的超时：连接 10 秒；读空闲 30 秒，首段与段间都算，没有总时长上限（M26 规则 10）。
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub connect: Duration,
    pub read: Duration,
}

const TIMEOUTS: Timeouts = Timeouts {
    connect: Duration::from_secs(10),
    read: Duration::from_secs(30),
};

/// 未配置：用 OpenAI 兼容接口，且接口地址或模型 ID 为空（M26 规则 6）。
pub fn unconfigured(cfg: &Cfg) -> bool {
    cfg.engine == Engine::OpenAi && (cfg.model.trim().is_empty() || cfg.base_url.trim().is_empty())
}

/// 翻译并把增量合并后（规则 3，约 50 ms 一段）组成 `Delta` 交给 `emit`；面板、截图卡片、划词卡片共用。
/// `live` 为假（已关闭、已被换用接替）时中止请求、不再发增量；结束（含失败，卡片保留已收到的部分）时仍 live 才发完剩下的。
/// 调用方返回后自己再看一次 `live` 决定是否还要交结果。
pub async fn exec_streamed(
    cfg: &Cfg,
    text: &str,
    timeouts: Option<Timeouts>,
    id: Option<i64>,
    live: impl Fn() -> bool + Sync,
    emit: impl Fn(Delta) + Sync,
) -> Result<(Lang, String), Fail> {
    let mut cfg = cfg.clone();
    cfg.resolve(text)?;
    let tag = cfg.tag();
    let send = |l: Lang, text: String| {
        emit(Delta {
            id,
            seq: cfg.seq,
            source: cfg.from.map(Lang::code),
            lang: l.code().into(),
            engine: tag.clone(),
            text,
        })
    };
    let mut co = Coalescer::default();
    let mut lang = None;
    let r = exec(&cfg, text, timeouts, |l, d| {
        if !live() {
            return false;
        }
        lang = Some(l);
        if let Some(s) = co.push(d, Instant::now()) {
            send(l, s);
        }
        true
    })
    .await;
    if let (Some(l), Some(s)) = (lang, co.flush())
        && live()
    {
        send(l, s);
    }
    r
}

/// 翻译中“换用…”后被接替的请求报的错（M26 规则 16）：前端忽略，截图不因它放开输出认领。
pub fn superseded() -> AppError {
    AppError::Invalid(SUPERSEDED.into())
}

pub fn is_superseded(e: &AppError) -> bool {
    matches!(e, AppError::Invalid(m) if m == SUPERSEDED)
}

const SUPERSEDED: &str = "已换用";

/// `run` 的实现；`timeouts` 为 None 时用正式客户端（见 `client`），测试传短超时另建客户端。
pub async fn exec(
    cfg: &Cfg,
    text: &str,
    timeouts: Option<Timeouts>,
    mut on_delta: impl FnMut(Lang, &str) -> bool + Send,
) -> Result<(Lang, String), Fail> {
    if unconfigured(cfg) {
        return Err(Fail::Config);
    }
    let mut resolved = cfg.clone();
    let target = resolved.resolve(text)?;
    let cfg = &resolved;
    let out = match cfg.engine {
        Engine::System => {
            let out = system(text, cfg.from, target).await?;
            if !on_delta(target, &out) {
                return Err(Fail::Aborted);
            }
            out
        }
        Engine::OpenAi => openai(cfg, text, target, timeouts, &mut on_delta).await?,
    };
    let out = out.trim();
    if out.is_empty() {
        return Err(Fail::Bad);
    }
    Ok((target, out.to_string()))
}

/// 系统翻译（整段返回）。macOS Translation 靠主队列回调：不能在主线程上等（会卡死到超时），
/// 也不占 tokio 工作线程，所以放到阻塞线程池（M26 规则 7）。
async fn system(text: &str, from: Option<Lang>, target: Lang) -> Result<String, Fail> {
    use xpaste_platform::SysTranslateError as E;
    let src = text.to_string();
    let r = tauri::async_runtime::spawn_blocking(move || {
        xpaste_platform::translate_text(&src, from.map_or("", Lang::code), target.code())
    })
    .await
    .map_err(|e| Fail::Internal(e.into()))?;
    r.map_err(|e| match e {
        E::OsTooOld => Fail::Os,
        E::NotInstalled { source } => Fail::Pack { source, target },
        E::Unsupported => match from {
            Some(lang) => Fail::Internal(AppError::TranslateUnsupported {
                from: lang.code().into(),
                to: target.code().into(),
            }),
            None => Fail::Unsupported,
        },
        E::Timeout => Fail::Timeout,
        E::Failed => Fail::System,
    })
}

pub(crate) fn build_client(loopback: bool, t: Timeouts) -> Result<reqwest::Client, Fail> {
    // WebKit 启动需要沙盒网络权限。实验包不开放翻译、图片等外部接口。
    // 测试二进制仍可连接单元测试起的本机模拟服务。
    if cfg!(feature = "mas") && !(cfg!(test) && loopback) {
        return Err(Fail::Config);
    }
    let b = reqwest::Client::builder()
        .connect_timeout(t.connect)
        .read_timeout(t.read);
    // 本机地址始终直连；其余跟随系统代理（`system-proxy` feature，M26 规则 11）
    let b = if loopback { b.no_proxy() } else { b };
    b.build().map_err(|e| {
        log::warn!("翻译 HTTP 客户端创建失败：{e}");
        Fail::Connect
    })
}

/// 正式客户端。reqwest 只在 build 时读一次系统代理，所以非本机地址每次现建，
/// 用户中途开关代理也能跟上（M26 规则 11）；翻译由用户触发，建客户端的开销可以忽略。本机地址不走代理，缓存一个。
fn client(loopback: bool) -> Result<reqwest::Client, Fail> {
    static LOOPBACK: OnceLock<reqwest::Client> = OnceLock::new();
    if !loopback {
        return build_client(false, TIMEOUTS);
    }
    if let Some(c) = LOOPBACK.get() {
        return Ok(c.clone());
    }
    let c = build_client(true, TIMEOUTS)?;
    Ok(LOOPBACK.get_or_init(|| c).clone())
}

/// 连接阶段的失败（含 10 秒内连不上的连接超时）算连不上；连上之后的读超时算超时；
/// 其余（DNS 失败、读到一半连接断开）也算连不上（M26 规则 13）。
pub(crate) fn net(e: reqwest::Error) -> Fail {
    if !e.is_connect() && e.is_timeout() {
        Fail::Timeout
    } else {
        Fail::Connect
    }
}

async fn openai(
    cfg: &Cfg,
    text: &str,
    target: Lang,
    timeouts: Option<Timeouts>,
    on_delta: &mut (impl FnMut(Lang, &str) -> bool + Send),
) -> Result<String, Fail> {
    let body = chat_body(cfg.model.trim(), cfg.from, target, text);
    chat_stream(
        &cfg.base_url,
        &cfg.api_key,
        &body,
        timeouts,
        &mut |d: &str| on_delta(target, d),
    )
    .await
}

/// 向 OpenAI 兼容接口发一个流式请求：请求体由调用方给（翻译、搅拌机各拼各的）。
/// 增量交给 `on_delta`，它返回 false 时中止（Fail::Aborted）。返回拼好的完整文本（不去空白）。
pub async fn chat_stream(
    base_url: &str,
    api_key: &str,
    body: &serde_json::Value,
    timeouts: Option<Timeouts>,
    on_delta: &mut (impl FnMut(&str) -> bool + Send),
) -> Result<String, Fail> {
    let loopback = is_loopback(base_url);
    let client = match timeouts {
        Some(t) => build_client(loopback, t)?,
        None => client(loopback)?,
    };
    let mut req = client.post(endpoint(base_url)).json(body);
    let key = api_key.trim();
    if !key.is_empty() {
        req = req.bearer_auth(key);
    }
    let mut resp = req.send().await.map_err(net)?;
    let status = resp.status();
    if !status.is_success() {
        return Err(Fail::Http(status.as_u16()));
    }
    let ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ctype.contains("text/html") {
        return Err(Fail::Html);
    }
    let sse = ctype.contains("text/event-stream");
    if !sse {
        // 忽略 stream 直接回整段 JSON 的兼容服务：当作一段一次性给出
        let body = resp.bytes().await.map_err(net)?;
        let out = completion_text(&String::from_utf8_lossy(&body)).ok_or(Fail::Bad)?;
        if !on_delta(&out) {
            return Err(Fail::Aborted);
        }
        return Ok(out);
    }
    let mut out = String::new();
    // 按字节攒到换行再转 UTF-8，拆在两块里的多字节字符不会乱码
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let chunk = resp.chunk().await.map_err(net)?;
        let eof = chunk.is_none();
        match chunk {
            Some(c) => buf.extend_from_slice(&c),
            None if buf.is_empty() => break,
            None => buf.push(b'\n'), // 最后一行没有换行
        }
        while let Some(i) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            match sse_line(String::from_utf8_lossy(&line).trim_end()) {
                SseLine::Delta(d) => {
                    out.push_str(&d);
                    if !on_delta(&d) {
                        return Err(Fail::Aborted);
                    }
                }
                SseLine::Done => return Ok(out),
                SseLine::Bad => return Err(Fail::Bad),
                SseLine::Skip => {}
            }
        }
        if eof {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;
    use std::time::{Duration, Instant};

    pub(crate) const SSE_HEAD: &str =
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";

    pub(crate) fn delta(s: &str) -> String {
        format!(
            "data: {}\n\n",
            serde_json::json!({"choices": [{"delta": {"content": s}}]})
        )
    }

    #[cfg(feature = "mas")]
    #[test]
    fn mas_rejects_remote_client() {
        assert!(matches!(build_client(false, TIMEOUTS), Err(Fail::Config)));
    }

    /// 假服务：接一个连接，读完请求，按 `parts`（写之前先睡的毫秒数、字节）分几次写回；
    /// `hold` 为真时写完不关连接（睡 2 秒）。返回 Base URL 与收到的请求体。
    pub(crate) fn serve(
        parts: Vec<(u64, Vec<u8>)>,
        hold: bool,
    ) -> (String, thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
        let h = thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            let body_at = loop {
                let n = s.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
                if let Some(i) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                    break i + 4;
                }
            };
            let head = String::from_utf8_lossy(&req[..body_at]).to_ascii_lowercase();
            let len: usize = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .map_or(0, |v| v.trim().parse().unwrap());
            while req.len() < body_at + len {
                let n = s.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
            }
            for (ms, bytes) in parts {
                thread::sleep(Duration::from_millis(ms));
                s.write_all(&bytes).unwrap();
                s.flush().unwrap();
            }
            if hold {
                thread::sleep(Duration::from_secs(2));
            }
            String::from_utf8_lossy(&req[body_at..]).into_owned()
        });
        (url, h)
    }

    pub(crate) fn openai(base_url: &str) -> Cfg {
        Cfg {
            engine: Engine::OpenAi,
            base_url: base_url.into(),
            api_key: "k".into(),
            model: "m".into(),
            lang: Lang::ZhHans,
            strict: false,
            secondary: None,
            explicit: None,
            seq: 0,
            from: None,
        }
    }

    /// 读超时要明显长于用例里分段之间的间隔（最长 100 ms），又要短于 `idle_timeout_and_unreachable` 的 1.5 秒上限：
    /// 300 ms 时 CI 的 macOS 机器偶尔卡顿就把 `stream_survives_split_lines` 判成超时
    pub(crate) const FAST: Timeouts = Timeouts {
        connect: Duration::from_secs(2),
        read: Duration::from_millis(800),
    };

    /// 跑一次翻译，返回结果与 on_delta 收到的各段。
    fn go(cfg: &Cfg, text: &str) -> (Result<(Lang, String), AppError>, Vec<String>) {
        let mut got = Vec::new();
        let r = tauri::async_runtime::block_on(exec(cfg, text, Some(FAST), |_, d| {
            got.push(d.to_string());
            true
        }));
        (r.map_err(AppError::from), got)
    }

    fn err_msg(r: Result<(Lang, String), AppError>) -> String {
        r.unwrap_err().to_string()
    }

    #[test]
    fn chat_stream_passes_body_through() {
        let (url, h) = serve(
            vec![(
                0,
                format!("{SSE_HEAD}{}{}data: [DONE]\n\n", delta("ab"), delta("cd")).into_bytes(),
            )],
            false,
        );
        let body = serde_json::json!({"model":"m","stream":true,"messages":[{"role":"user","content":"hi"}],"x":1});
        let r =
            tauri::async_runtime::block_on(chat_stream(&url, "k", &body, Some(FAST), &mut |_| {
                true
            }));
        assert_eq!(r.unwrap(), "abcd");
        let got: serde_json::Value = serde_json::from_str(&h.join().unwrap()).unwrap();
        assert_eq!(got, body);
    }

    #[test]
    fn chat_stream_html_reply() {
        let (url, _h) = serve(
            vec![(
                0,
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 15\r\nConnection: close\r\n\r\n<!doctype html>"
                    .to_vec(),
            )],
            false,
        );
        let body = serde_json::json!({"model":"m","stream":true});
        let r =
            tauri::async_runtime::block_on(chat_stream(&url, "k", &body, Some(FAST), &mut |_| {
                true
            }));
        assert!(matches!(r, Err(Fail::Html)));
    }

    #[test]
    fn chat_stream_abort_stops() {
        let (url, _h) = serve(
            vec![(
                0,
                format!("{SSE_HEAD}{}{}data: [DONE]\n\n", delta("ab"), delta("cd")).into_bytes(),
            )],
            false,
        );
        let body = serde_json::json!({"model":"m","stream":true});
        let r =
            tauri::async_runtime::block_on(chat_stream(&url, "k", &body, Some(FAST), &mut |_| {
                false
            }));
        assert!(matches!(r, Err(Fail::Aborted)));
    }

    #[test]
    fn streams_deltas_in_order() {
        let body = format!(
            "{SSE_HEAD}: ping\n\n{}{}{}data: [DONE]\n\n",
            delta("构建"),
            delta("失败"),
            delta("。")
        );
        let (url, h) = serve(vec![(0, body.into_bytes())], false);
        let (r, got) = go(&openai(&url), "The build failed");
        assert_eq!(got.concat(), "构建失败。");
        assert_eq!(r.unwrap(), (Lang::ZhHans, "构建失败。".to_string()));
        let req: serde_json::Value = serde_json::from_str(&h.join().unwrap()).unwrap();
        assert_eq!(req["stream"], true);
        assert_eq!(req["model"], "m");
    }

    #[test]
    fn stream_survives_split_lines() {
        let body = format!(
            "{SSE_HEAD}{}{}data: [DONE]\n\n",
            delta("构建"),
            delta("失败")
        );
        let bytes = body.into_bytes();
        let cut = bytes.windows(3).position(|w| w == "败".as_bytes()).unwrap() + 1;
        let (url, _h) = serve(
            vec![(0, bytes[..cut].to_vec()), (100, bytes[cut..].to_vec())],
            false,
        );
        let (r, _) = go(&openai(&url), "The build failed");
        assert_eq!(r.unwrap().1, "构建失败");
    }

    #[test]
    fn non_stream_response_is_accepted() {
        let json = r#"{"choices":[{"message":{"content":"你好"}}]}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
            json.len()
        );
        let (url, _h) = serve(vec![(0, resp.into_bytes())], false);
        let (r, got) = go(&openai(&url), "hello");
        assert_eq!(r.unwrap().1, "你好");
        assert_eq!(got, vec!["你好"]);
    }

    #[test]
    fn http_status_maps_to_message() {
        for status in [401u16, 404, 429, 503] {
            let resp =
                format!("HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            let (url, _h) = serve(vec![(0, resp.into_bytes())], false);
            let (r, _) = go(&openai(&url), "hello");
            let e = r.unwrap_err();
            assert_eq!(e.kind(), "translate");
            assert_eq!(e.to_string(), xpaste_core::translate::http_error(status));
        }
    }

    #[test]
    fn empty_result_is_error() {
        for body in [
            "data: [DONE]\n\n".to_string(),
            "data: {\"error\":{\"message\":\"x\"}}\n\n".to_string(),
        ] {
            let (url, _h) = serve(vec![(0, format!("{SSE_HEAD}{body}").into_bytes())], false);
            let (r, _) = go(&openai(&url), "hello");
            let e = r.unwrap_err();
            assert_eq!(e.kind(), "translate");
            assert_eq!(e.to_string(), "翻译服务返回的内容无法识别");
        }
    }

    #[test]
    fn idle_timeout_and_unreachable() {
        let first = format!("{SSE_HEAD}{}", delta("构建"));
        let (url, _h) = serve(vec![(0, first.into_bytes())], true);
        let t0 = Instant::now();
        let (r, got) = go(&openai(&url), "hello");
        assert_eq!(err_msg(r), "翻译超时");
        assert_eq!(got, vec!["构建"]);
        assert!(t0.elapsed() < Duration::from_millis(1500));

        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        // 读超时要长于连接：Windows 连没人监听的端口会先重试约 2 秒才拒绝，FAST 的 300 ms 读超时会先到
        // （正式的读超时 30 秒、连接 10 秒，不会这样）
        let slow = Timeouts {
            connect: Duration::from_secs(5),
            read: Duration::from_secs(10),
        };
        let cfg = openai(&format!("http://127.0.0.1:{port}/v1"));
        let r = tauri::async_runtime::block_on(exec(&cfg, "hello", Some(slow), |_, _| true));
        assert_eq!(
            err_msg(r.map_err(AppError::from)),
            "连不上翻译接口，请检查网络或接口地址"
        );
    }

    #[test]
    fn over_limit_and_unconfigured() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let url = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
        let (r, _) = go(&openai(&url), &"a".repeat(MAX_CHARS + 1));
        assert_eq!(err_msg(r), "内容太长，最多翻译 10000 字");
        assert!(l.accept().is_err(), "超长不应发请求");

        let mut cfg = openai(&url);
        cfg.model = " ".into();
        let (r, _) = go(&cfg, "hello");
        assert_eq!(r.unwrap_err().kind(), "translateConfig");
        assert!(l.accept().is_err(), "未配置不应发请求");
    }

    #[test]
    fn coalescer_batches_by_50ms() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let mut c = Coalescer::default();
        assert_eq!(c.push("a", t), None);
        assert_eq!(c.push("b", t + ms(10)), None);
        assert_eq!(c.push("c", t + ms(20)), None);
        assert_eq!(c.push("d", t + ms(60)).as_deref(), Some("abcd"));
        assert_eq!(c.push("e", t + ms(70)), None);
        assert_eq!(c.flush().as_deref(), Some("e"));
        assert_eq!(c.flush(), None);
    }

    /// 缺语言包的提示同时点出两种语言，不写成“A→B”（M26 规则 13）。
    #[test]
    fn translate_pair_states_and_manual_source() {
        use xpaste_platform::PackStatus::*;
        for (status, expected) in [
            (Installed, "ready"),
            (Download, "download"),
            (Unsupported, "unsupported"),
        ] {
            let pair = TranslationPair::new("fr", "en", status);
            assert_eq!(pair.state, expected);
            assert_eq!((pair.source.as_str(), pair.target.as_str()), ("fr", "en"));
        }
        let mut cfg = openai("");
        cfg.strict = true;
        cfg.lang = Lang::En;
        cfg.secondary = Some(Lang::Fr);
        for src in [Lang::Fr, Lang::Es, Lang::Pt, Lang::En] {
            cfg.explicit = None;
            cfg.from = Some(src);
            assert_eq!(
                cfg.resolve("Hola").unwrap(),
                if src == Lang::En { Lang::Fr } else { Lang::En }
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn translate_local_recognizer_does_not_assume_english() {
        let mut cfg = openai("");
        cfg.strict = true;
        cfg.lang = Lang::En;
        assert_eq!(
            cfg.resolve("Bonjour, comment allez-vous aujourd’hui ?")
                .unwrap(),
            Lang::En
        );
        assert_eq!(cfg.from, Some(Lang::Fr));
        cfg.from = None;
        assert!(matches!(
            cfg.resolve("123"),
            Err(Fail::Direction(DirectionError::NeedSource))
        ));
    }

    #[test]
    fn pack_message_names_both_languages() {
        let e = AppError::from(Fail::Pack {
            source: "en".into(),
            target: Lang::ZhHans,
        });
        assert_eq!(e.to_string(), "系统翻译还没有English和简体中文的语言包");
        // 不在内置列表的语言：系统本地化名，macOS 以外退回原代码
        let e = AppError::from(Fail::Pack {
            source: "pl".into(),
            target: Lang::Ja,
        });
        let msg = e.to_string();
        assert!(
            msg.starts_with("系统翻译还没有") && msg.ends_with("和日本語的语言包"),
            "{msg}"
        );
        assert!(!cfg!(windows) || msg.contains("pl"));
    }
}
