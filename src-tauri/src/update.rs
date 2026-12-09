//! 检查更新（规格说明 M28）：官方构建经站点查、在应用内更新；源码构建查 GitHub、打开 Release 页。

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

use crate::state::AppState;

/// 网页地址而不是 api.github.com：API 不登录时每个出口 IP 每小时只有 60 次，公司网络、代理后面的用户会一直被限流
const LATEST: &str = "https://github.com/Cocoon-break/xpaste/releases/latest";
const FIRST_DELAY: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(24 * 3600);

/// 更新窗口的标签
pub const LABEL: &str = "update";

/// 本次运行发现的新版本号
static FOUND: Mutex<Option<String>> = Mutex::new(None);
/// 官方构建最近一次查到的更新，“更新”按钮安装它
static PENDING: Mutex<Option<Update>> = Mutex::new(None);

/// `x.y.z` 拆成三个数；别的格式（预发布、`nightly`）为 None。
fn parse(v: &str) -> Option<[u64; 3]> {
    let mut it = v.split('.').map(|p| p.parse().ok());
    let r = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(r)
}

/// 站点宣告的版本不是严格的 `x.y.z` 时当没有更新：插件按 semver 收版本号，预发布、构建后缀里能放任意文字，
/// 被攻破的站点就能借它往系统通知、托盘菜单里塞字。自动检查和更新窗口的检查都经过这里。
pub fn announced(u: Option<Update>) -> Option<Update> {
    u.filter(|u| {
        let ok = parse(&u.version).is_some();
        if !ok {
            log::warn!("检查更新：站点宣告的版本号不是 x.y.z，当作没有更新");
        }
        ok
    })
}

/// `tag`（如 `v0.8.0`）比当前版本新时返回去掉 `v` 的版本号；格式不是 `x.y.z` 的不算新版本。
pub fn newer(current: &str, tag: &str) -> Option<String> {
    let v = tag.strip_prefix('v').unwrap_or(tag);
    (parse(v)? > parse(current)?).then(|| v.to_string())
}

/// 官方构建 = CI 正式版合并了 `tauri.updater.conf.json`、编译进了站点地址（M28 规则 7）；源码构建里没有这份配置。
pub fn official(app: &AppHandle) -> bool {
    official_from(
        app.config().plugins.0.contains_key("updater"),
        crate::license::site().as_deref(),
    )
}

fn official_from(has_updater_config: bool, site: Option<&str>) -> bool {
    has_updater_config && site.is_some()
}

/// 站点的检查地址；`{{target}}` 等占位符由更新插件填。
pub fn endpoint(site: &str) -> String {
    format!("{site}/v1/update/xpaste/{{{{target}}}}-{{{{arch}}}}/{{{{current_version}}}}")
}

#[derive(Debug, PartialEq)]
pub enum Found {
    /// 用户点过“忽略这个版本”
    Ignored,
    /// 本次运行已经加过托盘项
    Shown,
    /// 新发现；`notify` 为这个版本还没发过系统通知（M28 规则 5）
    New { notify: bool },
}

/// 发现版本 `v` 后怎么办：`ignored`、`shown`、`notified` 分别是忽略的版本、本次运行已显示的版本、已通知过的版本。
pub fn on_found(
    v: &str,
    ignored: Option<&str>,
    shown: Option<&str>,
    notified: Option<&str>,
) -> Found {
    if ignored == Some(v) {
        Found::Ignored
    } else if shown == Some(v) {
        Found::Shown
    } else {
        Found::New {
            notify: notified != Some(v),
        }
    }
}

/// 买断授权不覆盖新版本的大版本时的提示（M28 规则 9）。判断与授权校验的规则一致：
/// 应用大版本按 max(1) 算，所以买断 1.x 覆盖 0.x 和 1.x；订阅没有 major，不提示。
pub fn cross_major(pro: &xpaste_pro::Pro, new_version: &str) -> Option<String> {
    let xpaste_pro::Pro::Licensed { major: Some(m), .. } = pro else {
        return None;
    };
    let n = parse(new_version)?[0];
    (u64::from(*m) < n.max(1)).then(|| {
        format!("{m}.x 的买断授权不覆盖 {n}.x。更新后 Pro 功能需要重新购买；不更新可以继续用现在的版本。")
    })
}

/// `releases/latest` 跳转到的地址里取标签名；还没有正式版时跳到 Release 列表页，取不到。
pub fn tag_from_location(loc: &str) -> Option<&str> {
    let (_, tag) = loc.split_once("/releases/tag/")?;
    (!tag.is_empty()).then_some(tag)
}

pub fn release_url(v: &str) -> String {
    format!("https://github.com/Cocoon-break/xpaste/releases/tag/v{v}")
}

pub fn found() -> Option<String> {
    FOUND.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn pending() -> Option<Update> {
    PENDING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

pub fn set_pending(u: Option<Update>) {
    *PENDING.lock().unwrap_or_else(PoisonError::into_inner) = u;
}

/// 清掉“本次运行发现的新版本”并拿掉托盘项；`only` 给出时只在发现的正是它时清。
fn clear_found(only: Option<&str>) {
    let mut f = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
    if f.is_some() && only.is_none_or(|v| f.as_deref() == Some(v)) {
        *f = None;
        drop(f);
        crate::tray::hide_update();
    }
}

/// 用户忽略了 `v`：本次运行发现的就是它时拿掉托盘项（M28 规则 8）。
pub fn forget(v: &str) {
    clear_found(Some(v));
}

/// 检查结果是“已是最新”（站点撤回了版本等）：不再有待装的更新，托盘项也拿掉。检查失败时不调。
pub fn no_update() {
    set_pending(None);
    clear_found(None);
}

/// 查站点的更新器，只在官方构建里调（源码构建没注册插件）。版本比较用插件默认的：只认比当前新的，不会给出降级。
pub fn updater(app: &AppHandle) -> Result<Updater, String> {
    let site = crate::license::site().ok_or("没有站点地址")?;
    let url = endpoint(&site)
        .parse::<tauri::Url>()
        .map_err(|e| e.to_string())?;
    let a = app.clone();
    app.updater_builder()
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?
        .timeout(Duration::from_secs(30))
        // 只在 Windows 起作用：插件启动安装程序后直接 `process::exit(0)`，不经过 ExitRequested，贴图要先存盘；
        // 这会换掉插件默认的钩子，它做的 cleanup_before_exit 照样调
        .on_before_exit(move || {
            save_pins(&a);
            a.cleanup_before_exit();
        })
        .build()
        .map_err(|e| e.to_string())
}

/// 退出安装前存贴图。这里在异步线程上，`pins::save` 要在主线程跑（和 `schedule_save` 的延迟存盘同一线程，
/// 不会两处同时写 `index.json`）：派到主线程，最多等 2 s，不让安装卡住。
fn save_pins(app: &AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel();
    crate::panel::on_main(app, move |app| {
        crate::pins::save(app);
        let _ = tx.send(());
    });
    if rx.recv_timeout(Duration::from_secs(2)).is_err() {
        log::warn!("安装更新前存贴图超时");
    }
}

/// 打开更新窗口（托盘、设置页）；已开着就提到前面。普通带标题栏的窗口，关掉即销毁，下次打开重新检查。
pub fn open_window(app: &AppHandle) {
    crate::panel::on_main(app, |app| {
        // 激活前记下前台应用，关窗时交还，否则粘贴的 ⌘V 会发给 xPaste 自己。要在建窗之前：新建窗口默认 focused，建好时已激活应用
        remember_front();
        let w = match app.get_webview_window(LABEL) {
            Some(w) => Ok(w),
            None => WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("update.html".into()))
                .title("xPaste 更新")
                .inner_size(440.0, 400.0)
                .resizable(false)
                .minimizable(false)
                .maximizable(false)
                .center()
                .theme(crate::panel::current_theme(app))
                .build()
                .inspect(|w| {
                    w.on_window_event(|e| {
                        if matches!(e, tauri::WindowEvent::Destroyed) {
                            give_back_front();
                        }
                    })
                }),
        };
        // 普通窗口不是 NSPanel，不能用 trcard::front（它不激活应用，窗口会压在前台应用下面）：
        // 窗口级 set_focus 在 macOS 上 makeKeyAndOrderFront 并激活应用，Accessory 应用也能提到最前、拿键盘
        if let Err(e) = w.and_then(|w| w.show().and_then(|()| w.set_focus())) {
            log::warn!("打开更新窗口失败：{e}");
        }
    });
}

/// 打开更新窗口前的前台应用（pid）。xPaste 是 Accessory 应用，别的窗口都不激活应用，粘贴、自动展开、忽略应用
/// 都按“前台应用不是自己”来；更新窗口激活了应用，关掉时要把前台还回去。
#[cfg(target_os = "macos")]
static PREV_FRONT: Mutex<Option<i32>> = Mutex::new(None);

/// 记下前台应用；已是自己（更新窗口开着时再点一次）时保留上次记的。主线程调用。
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)] // 同 shot::raise_ime_windows
fn remember_front() {
    use tauri_nspanel::cocoa::base::{id, nil};
    use tauri_nspanel::objc::{class, msg_send, sel, sel_impl};
    let pid: i32 = unsafe {
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let front: id = msg_send![ws, frontmostApplication];
        if front == nil {
            return;
        }
        msg_send![front, processIdentifier]
    };
    if i64::from(pid) != i64::from(std::process::id()) {
        *PREV_FRONT.lock().unwrap_or_else(PoisonError::into_inner) = Some(pid);
    }
}

/// 更新窗口关掉：xPaste 还是前台时激活打开前的那个应用（`NSApp deactivate` 在新系统上不交还前台，实测；
/// 也不用 `hide:`，会把贴图、浮层一起藏掉）。用户中途切去了别的应用时 xPaste 已不在前台，什么也不做。主线程调用。
#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)] // 同 shot::raise_ime_windows
fn give_back_front() {
    use tauri_nspanel::cocoa::base::{id, nil};
    use tauri_nspanel::objc::runtime::{BOOL, NO};
    use tauri_nspanel::objc::{class, msg_send, sel, sel_impl};
    let Some(pid) = PREV_FRONT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    else {
        return;
    };
    unsafe {
        let ns_app: id = msg_send![class!(NSApplication), sharedApplication];
        let active: BOOL = msg_send![ns_app, isActive];
        if active == NO {
            return;
        }
        let prev: id = msg_send![
            class!(NSRunningApplication),
            runningApplicationWithProcessIdentifier: pid
        ];
        if prev != nil {
            let _: BOOL = msg_send![prev, activateWithOptions: 0usize];
        }
    }
}

/// Windows 关窗时系统自己把前台交给下一个窗口
#[cfg(not(target_os = "macos"))]
fn remember_front() {}

#[cfg(not(target_os = "macos"))]
fn give_back_front() {}

/// 浏览器打开新版本的 Release 页（源码构建托盘“下载新版本…”）。
pub fn open(app: &AppHandle) {
    if let Some(v) = found()
        && let Err(e) = app.opener().open_url(release_url(&v), None::<&str>)
    {
        log::warn!("打开 Release 页失败：{e}");
    }
}

pub fn start(app: AppHandle) {
    crate::housekeeping::spawn("xpaste-update", move || {
        std::thread::sleep(FIRST_DELAY);
        loop {
            check(&app);
            std::thread::sleep(EVERY);
        }
    });
}

/// 设置里打开“自动检查更新”后立刻查一次。
pub fn check_now(app: &AppHandle) {
    let app = app.clone();
    crate::housekeeping::spawn("xpaste-update-now", move || check(&app));
}

fn check(app: &AppHandle) {
    if !app.state::<AppState>().settings().update_check {
        return;
    }
    let official = official(app);
    let current = app.package_info().version.to_string();
    let v = match latest(app, official, &current) {
        Ok(Some(f)) => f,
        Ok(None) => {
            log::info!("检查更新：{current} 已是最新");
            no_update();
            return;
        }
        // 断网、限流、服务出错都不打扰用户（M28 规则 3）
        Err(e) => {
            log::info!("检查更新失败：{e}");
            return;
        }
    };
    let state = app.state::<AppState>();
    let kv = |k| state.store().kv_get(k).ok().flatten();
    // 持锁判断并记下，两次检查同时发现时只通知一次
    let found = {
        let mut f = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
        let r = on_found(
            &v,
            kv("update_ignored").as_deref(),
            f.as_deref(),
            kv("update_notified").as_deref(),
        );
        if matches!(r, Found::New { .. }) {
            *f = Some(v.clone());
        }
        r
    };
    let notify = match found {
        Found::Ignored => return log::info!("检查更新：{v} 已被忽略"),
        Found::Shown => return,
        Found::New { notify } => notify,
    };
    log::info!("检查更新：发现新版本 {v}");
    crate::tray::show_update(&v, official);
    // 同一版本只通知一次，重启也不再通知（M28 规则 5）
    if notify {
        let place = if cfg!(target_os = "macos") {
            "菜单栏"
        } else {
            "托盘"
        };
        let body = if official {
            format!("新版本 {v} 可以更新了，在{place}菜单里打开“新版本 {v} 可更新…”")
        } else {
            format!("新版本 {v} 已发布，可在{place}菜单里下载")
        };
        crate::notify(app, &body);
        if let Err(e) = state.store().kv_set("update_notified", &v) {
            log::warn!("记录已通知的版本失败：{e}");
        }
    }
}

/// 比当前版本新的版本，没有为 None；官方构建经站点查，源码构建查 GitHub。
/// 自动检查不记 `PENDING`：更新窗口打开时自己查一次再记，“更新”装的总是窗口里显示的那个版本。
fn latest(app: &AppHandle, official: bool, current: &str) -> Result<Option<String>, String> {
    tauri::async_runtime::block_on(async {
        if official {
            let u = updater(app)?.check().await.map_err(|e| e.to_string())?;
            Ok(announced(u).map(|u| u.version))
        } else {
            Ok(newer(current, &latest_tag(current).await?))
        }
    })
}

/// 只发 User-Agent 里的版本号，不带剪切板内容、设置或任何标识（M28 规则 2）；跟随系统代理。
/// 不跟随跳转，从 `Location` 读出最新正式版的标签名。
async fn latest_tag(current: &str) -> Result<String, String> {
    let r = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent(format!("xPaste/{current}"))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?
        .head(LATEST)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !r.status().is_redirection() {
        return Err(format!("HTTP {}", r.status()));
    }
    r.headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .and_then(tag_from_location)
        .map(str::to_string)
        .ok_or_else(|| "跳转地址里没有版本号".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_update_clears_found_only() {
        *FOUND.lock().unwrap() = Some("9.9.9".into());
        forget("1.0.0");
        assert_eq!(found().as_deref(), Some("9.9.9"));
        no_update();
        assert_eq!(found(), None);
    }

    #[test]
    fn newer_compares_numerically() {
        assert_eq!(newer("0.7.0", "v0.8.0").as_deref(), Some("0.8.0"));
        assert_eq!(newer("0.7.0", "0.7.1").as_deref(), Some("0.7.1"));
        assert_eq!(newer("0.9.0", "v0.10.0").as_deref(), Some("0.10.0"));
        assert_eq!(newer("0.7.0", "v1.0.0").as_deref(), Some("1.0.0"));
        assert_eq!(newer("0.7.0", "v0.7.0"), None);
        assert_eq!(newer("0.10.0", "v0.9.9"), None);
        assert_eq!(newer("0.7.0", "v0.8.0-beta.1"), None);
        assert_eq!(newer("0.7.0", "nightly"), None);
        assert_eq!(newer("0.7.0", "v0.8"), None);
    }

    #[test]
    fn announced_version_must_be_plain() {
        assert!(parse("0.9.0").is_some());
        assert!(parse("10.0.12").is_some());
        assert!(parse("0.9.0-点这里下载").is_none());
        assert!(parse("0.9.0+build.1").is_none());
        assert!(parse("0.9").is_none());
        assert!(parse("0.9.0.1").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn tag_from_redirect() {
        assert_eq!(
            tag_from_location("https://github.com/Cocoon-break/xpaste/releases/tag/v0.7.1"),
            Some("v0.7.1")
        );
        // 还没有任何正式版时跳到 Release 列表页
        assert_eq!(
            tag_from_location("https://github.com/Cocoon-break/xpaste/releases"),
            None
        );
        assert_eq!(
            tag_from_location("https://github.com/Cocoon-break/xpaste/releases/tag/"),
            None
        );
    }

    #[test]
    fn official_needs_config_and_site() {
        assert!(official_from(true, Some("https://xpaste.example.com")));
        assert!(!official_from(false, Some("https://xpaste.example.com")));
        assert!(!official_from(true, None));
    }

    #[test]
    fn endpoint_keeps_placeholders() {
        assert_eq!(
            endpoint("https://xpaste.example.com"),
            "https://xpaste.example.com/v1/update/xpaste/{{target}}-{{arch}}/{{current_version}}"
        );
    }

    #[test]
    fn on_found_ignored_seen_and_notify_once() {
        assert_eq!(on_found("0.9.0", Some("0.9.0"), None, None), Found::Ignored);
        assert_eq!(on_found("0.9.0", None, Some("0.9.0"), None), Found::Shown);
        assert_eq!(
            on_found("0.9.0", None, None, None),
            Found::New { notify: true }
        );
        assert_eq!(
            on_found("0.9.0", None, None, Some("0.9.0")),
            Found::New { notify: false }
        );
        // 忽略了旧的，新出的照常通知
        assert_eq!(
            on_found("0.9.1", Some("0.9.0"), Some("0.9.0"), Some("0.9.0")),
            Found::New { notify: true }
        );
    }

    #[test]
    fn cross_major_only_for_perpetual_below_new_major() {
        use xpaste_pro::Pro;
        let lic = |major| Pro::Licensed {
            email: "a@b.c".into(),
            major,
            until: None,
        };
        assert_eq!(
            cross_major(&lic(Some(1)), "2.0.0").as_deref(),
            Some(
                "1.x 的买断授权不覆盖 2.x。更新后 Pro 功能需要重新购买；不更新可以继续用现在的版本。"
            )
        );
        assert_eq!(
            cross_major(&lic(Some(0)), "1.0.0").as_deref(),
            Some(
                "0.x 的买断授权不覆盖 1.x。更新后 Pro 功能需要重新购买；不更新可以继续用现在的版本。"
            )
        );
        // 与授权校验的规则一致：0.x 应用按 1 算，买断 1.x 覆盖 0.x 和 1.x
        assert_eq!(cross_major(&lic(Some(1)), "1.3.0"), None);
        assert_eq!(cross_major(&lic(Some(1)), "0.10.0"), None);
        assert_eq!(cross_major(&lic(Some(2)), "2.0.0"), None);
        // 订阅、试用、到期、没有 Pro 都不提示
        assert_eq!(cross_major(&lic(None), "2.0.0"), None);
        assert_eq!(cross_major(&Pro::Trial { days_left: 3 }, "2.0.0"), None);
        assert_eq!(cross_major(&Pro::Expired { reason: None }, "2.0.0"), None);
        assert_eq!(cross_major(&Pro::Unavailable, "2.0.0"), None);
        assert_eq!(cross_major(&lic(Some(1)), "nightly"), None);
    }

    #[test]
    fn release_url_points_at_tag() {
        assert_eq!(
            release_url("0.8.0"),
            "https://github.com/Cocoon-break/xpaste/releases/tag/v0.8.0"
        );
    }
}
