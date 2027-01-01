#[cfg(all(feature = "direct", feature = "mas"))]
compile_error!("官网版和商店版不能同时启用，请用 --no-default-features --features mas");
#[cfg(not(any(feature = "direct", feature = "mas")))]
compile_error!("请选择 direct 或 mas 构建渠道");

mod alfred;
mod assets;
mod belt;
mod belt_window;
mod clipboard;
mod clock;
mod collect;
mod commands;
mod diag;
mod enrich;
pub mod error;
mod events;
mod expand;
mod float_drag;
mod float_hide;
#[cfg(debug_assertions)]
mod focus_check;
mod gen_slots;
mod health;
mod health_window;
mod hotkey;
mod housekeeping;
mod imagegen;
mod img_meta;
#[cfg(feature = "direct")]
mod license;
mod line;
mod locale;
mod longshot;
mod meme;
mod meme_gen;
mod meme_gif;
mod meme_store;
mod meme_tasks;
mod meme_window;
mod mixer;
mod mixer_window;
mod ocr;
mod panel;
mod pins;
mod rec;
mod record_image;
mod remind;
mod shot;
pub mod state;
mod textedit;
mod textedit_finish;
mod textedit_job;
mod textedit_store;
mod textedit_tasks;
mod textedit_window;
mod translate;
mod tray;
mod trcard;
#[cfg(feature = "direct")]
mod update;

use state::AppState;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_log::{Target, TargetKind};
use tauri_plugin_notification::NotificationExt;
use xpaste_core::Store;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    log_panics();
    gen_slots::on_free(meme_tasks::pump);
    gen_slots::on_free(textedit_tasks::pump);
    #[cfg(feature = "mas")]
    let override_: Option<PathBuf> = None;
    #[cfg(feature = "direct")]
    let override_ = data_dir_override(std::env::var_os("XPASTE_DATA_DIR"));
    let timing = timing_enabled(std::env::var_os("XPASTE_TIMING"));
    let builder = tauri::Builder::default();
    // 单实例插件必须第一个注册：再次启动时切换已运行实例的面板。
    // 它按 bundle id 加锁，隔离数据目录的开发版不注册，否则会和正在运行的发布版互相切换
    #[cfg(feature = "direct")]
    let builder = if override_.is_some() {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            // 第二个进程是被 xpaste:// 链接拉起的（Windows）：链接已转给 deep-link 插件处理，这里不再切换面板
            if argv.iter().any(|a| a.starts_with("xpaste://")) {
                return;
            }
            // 第二个进程是用“打开方式”打开图片拉起的（Windows）
            let files = textedit::argv_files(&argv);
            let files = files.iter().map(|p| std::path::Path::new(&cwd).join(p));
            if textedit::opened(app, files.collect()) {
                return;
            }
            panel::toggle(app, None, panel::Trigger::Relaunch)
        }))
    };
    #[cfg(target_os = "macos")]
    let builder = builder
        .plugin(tauri_nspanel::init())
        // 遮罩页面的内容进程崩溃：会话不会再结束，结束它并重新加载页面（M23 规则 1）
        .on_web_content_process_terminate(shot::overlay_crashed);
    #[cfg(feature = "direct")]
    let builder =
        builder
            .plugin(tauri_plugin_deep_link::init())
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ));
    builder
        .setup(move |app| {
            locale::init();
            let isolated = override_.is_some() || cfg!(feature = "mas");
            let data_dir = match override_ {
                Some(d) => d,
                // 以标识符隔离测试包，即使误跑未签名程序也不会打开官网版的库。
                None if cfg!(feature = "mas") => app.path().app_data_dir()?,
                None => app.path().data_dir()?.join("xPaste"),
            };
            // 官网插件在 /tmp 创建套接字。沙盒里用容器内的文件锁，随进程退出释放。
            #[cfg(feature = "mas")]
            {
                std::fs::create_dir_all(&data_dir)?;
                let lock = std::fs::File::options()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(data_dir.join("instance.lock"))?;
                match lock.try_lock() {
                    Ok(()) => {
                        app.manage(lock);
                    }
                    Err(std::fs::TryLockError::WouldBlock) => {
                        app.handle().exit(0);
                        return Ok(());
                    }
                    Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
                }
            }
            let logs = data_dir.join("logs");
            // Builder::new() 自带 Stdout + LogDir，先清掉，只留下面显式加的目标
            let builder = tauri_plugin_log::Builder::new()
                .clear_targets()
                .level(log::LevelFilter::Info)
                .max_file_size(1_000_000)
                .target(Target::new(TargetKind::Folder {
                    path: logs,
                    file_name: None,
                }));
            // 开发构建额外输出到终端和 WebView 控制台
            let builder = if cfg!(debug_assertions) {
                builder
                    .target(Target::new(TargetKind::Stdout))
                    .target(Target::new(TargetKind::Webview))
            } else {
                builder
            };
            app.handle().plugin(builder.build())?;
            log::info!("xPaste 启动，平台 {}", xpaste_platform::OS);
            if timing {
                log::info!("唤起计时已由 XPASTE_TIMING 开启");
            }
            // 分割粘贴用的临时文件，同样只在本次运行内有效（M08）
            if let Err(e) = shot::clear_dir(&data_dir.join("split")) {
                log::warn!("清空分割目录失败：{e}");
            }
            textedit_store::clean(&data_dir.join("textedit"));
            if isolated {
                log::info!("使用隔离数据目录");
                // tauri.conf.json 的 assetProtocol.scope 只覆盖默认数据目录
                for sub in [
                    "images", "thumbs", "icons", "pins", "split", "line", "memes",
                ] {
                    if let Err(e) = app
                        .asset_protocol_scope()
                        .allow_directory(data_dir.join(sub), true)
                    {
                        log::warn!("放行隔离数据目录 {sub} 失败");
                        log::debug!("asset 作用域错误：{e}");
                    }
                }
            }
            // setup 出错时 tauri 直接 panic，panic 钩子不写格式化的消息，原因在这里先记下
            let store =
                Store::open(&data_dir).inspect_err(|e| log::error!("打开数据库失败：{e}"))?;
            #[cfg(feature = "direct")]
            let first_run = matches!(store.kv_get("onboarded"), Ok(None));
            #[cfg(feature = "mas")]
            let first_run = commands::settings::needs_onboarding(&store)?;
            let mut settings = store.load_settings();
            #[cfg(feature = "mas")]
            commands::settings::apply_mas_defaults(&mut settings);
            mixer::normalize_settings(&mut settings);
            meme::normalize_settings(&mut settings);
            let (
                hotkey,
                shot_hotkey,
                rec_hotkey,
                tr_hotkey,
                pins_hotkey,
                line_hotkey,
                belt_hotkey,
                mixer_hotkey,
                meme_hotkey,
                edit_hotkey,
                snippet_hotkey,
                appearance,
            ) = (
                settings.hotkey.clone(),
                settings.shot_hotkey.clone(),
                settings.rec_hotkey.clone(),
                settings.translate_hotkey.clone(),
                settings.pins_hotkey.clone(),
                settings.effective_line_hotkey().to_owned(),
                settings.effective_belt_hotkey().to_owned(),
                settings.effective_mixer_hotkey().to_owned(),
                settings.effective_meme_hotkey().to_owned(),
                settings.effective_edit_hotkey().to_owned(),
                settings.snippet_hotkey.clone(),
                settings.appearance,
            );
            line::configure(
                settings.line_enabled,
                settings.line_side,
                settings.line_pinned,
            );
            line::set_pace(settings.line_appear, settings.line_leave);
            let (belt_on, belt_auto) = (settings.belt_enabled, settings.belt_auto);
            let mixer_on = settings.mixer_enabled;
            let health_on = settings.health_enabled;
            let enrich = enrich::start(app.handle().clone());
            let ocr = ocr::start(app.handle().clone());
            app.manage(AppState::new(
                settings,
                store,
                enrich,
                ocr.clone(),
                data_dir,
            ));
            ocr.schedule_backfill(app.handle(), ocr::BACKFILL_DELAY);
            housekeeping::start(app.handle().clone());
            health::start(app.handle());
            if health_on {
                health_window::prewarm(app.handle());
            }
            // 应用内更新只在官方构建里打开（M28 规则 7）：源码构建没有 plugins.updater 配置，注册了会在初始化时报错
            #[cfg(feature = "direct")]
            if update::official(app.handle()) {
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            #[cfg(feature = "direct")]
            update::start(app.handle().clone());
            #[cfg(feature = "direct")]
            license::start(app.handle().clone());
            #[cfg(feature = "mas-store")]
            commands::store::start(app.handle().clone());
            #[cfg(target_os = "macos")]
            panel::setup_macos(app).inspect_err(|e| log::error!("面板初始化失败：{e}"))?;
            #[cfg(windows)]
            panel::setup_windows(app);
            panel::apply_theme(app.handle(), appearance);
            hotkey::keyboard_layout(app.handle().clone());
            #[cfg(target_os = "macos")]
            {
                let handle = app.handle().clone();
                xpaste_platform::watch_keyboard_layout(move || {
                    expand::layout_changed();
                    panel::on_main(&handle, |app| {
                        hotkey::keyboard_layout(app.clone());
                        events::emit_to(app, "panel", "keyboard-layout-changed", ());
                    });
                });
            }
            if let Err(e) = tray::setup(app) {
                log::warn!("托盘图标创建失败：{e}");
            }
            // 菜单开着时按全局快捷键当场生效，不等菜单关上（M17 规则 7）
            #[cfg(target_os = "macos")]
            xpaste_platform::hotkeys_in_menus();
            if let Err(e) = hotkey::register(
                app.handle(),
                &hotkey::Keys {
                    panel: &hotkey,
                    shot: &shot_hotkey,
                    rec: &rec_hotkey,
                    translate: &tr_hotkey,
                    pins: &pins_hotkey,
                    line: &line_hotkey,
                    belt: &belt_hotkey,
                    mixer: &mixer_hotkey,
                    meme: &meme_hotkey,
                    edit: &edit_hotkey,
                    snippets: &snippet_hotkey,
                },
            ) {
                log::warn!("快捷键注册失败：{e}");
                // register 只报第一个失败，截图、录屏、翻译、便签、传送带、搅拌机是否注册上另查；它们失败只提示，不标记托盘
                let panel_failed = matches!(e, error::AppError::HotkeyTaken);
                let (
                    shot_failed,
                    rec_failed,
                    tr_failed,
                    pins_failed,
                    line_failed,
                    belt_failed,
                    mixer_failed,
                    meme_failed,
                    edit_failed,
                    snippets_failed,
                ) = hotkey::unregistered(
                    app.handle(),
                    &shot_hotkey,
                    &rec_hotkey,
                    &tr_hotkey,
                    &pins_hotkey,
                    &line_hotkey,
                    &belt_hotkey,
                    &mixer_hotkey,
                    &meme_hotkey,
                    &edit_hotkey,
                    &snippet_hotkey,
                );
                if let Some(body) = hotkey::failure_notice(
                    panel_failed,
                    shot_failed,
                    rec_failed,
                    tr_failed,
                    pins_failed,
                    line_failed,
                    belt_failed,
                    mixer_failed,
                    meme_failed,
                    edit_failed,
                    snippets_failed,
                ) {
                    notify(app.handle(), &body);
                }
                if panel_failed {
                    tray::mark_hotkey_failed();
                }
            }
            textedit_tasks::remember(app.handle());
            // 商店版首次启动等用户确认后再监听，初次引导期间的复制不入库。
            if !cfg!(feature = "mas") || !first_run {
                clipboard::start(app.handle().clone());
            }
            shot::prewarm(app.handle());
            trcard::prewarm(app.handle());
            belt::configure(app.handle(), belt_on, belt_auto);
            expand::configure(app.handle());
            if crate::belt::enabled() {
                belt::start(app.handle());
            }
            mixer::configure(app.handle(), mixer_on);
            if mixer::enabled() {
                mixer::start(app.handle());
            }
            if meme::enabled() {
                meme_window::prewarm(app.handle());
            }
            if hotkey::edit_enabled() {
                textedit_window::prewarm(app.handle());
            }
            // 表情包：删掉没有记录、也没有草稿指向的文件（不占启动时间）
            {
                let h = app.handle().clone();
                std::thread::spawn(move || meme_store::clean_orphans(&h.state::<AppState>()));
            }
            if crate::line::enabled() {
                line::start(app.handle());
                #[cfg(debug_assertions)]
                focus_check::start(app.handle());
            }
            // xpaste://activate?code=…（官网付款成功页拉起）。应用已在运行时：macOS 由系统把链接交过来，
            // Windows 靠单实例插件把第二个进程的参数转过来。Windows 上被链接冷启动时链接在命令行参数里，
            // 插件初始化时已经读过，这里补取一次。开发版没有安装，系统里注册不上这个协议
            #[cfg(feature = "direct")]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let handle = app.handle().clone();
                app.deep_link()
                    .on_open_url(move |event| license::opened(&handle, &event.urls()));
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    license::opened(app.handle(), &urls);
                }
            }
            // 被图片文件拉起的（“打开方式”）
            textedit::start(app.handle());
            // 首次启动直接显示面板与引导（AC-M18-01）
            if first_run {
                app.state::<AppState>()
                    .onboarding
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                panel::show(app.handle(), None, panel::Trigger::Relaunch);
            }
            // 贴图：打开“重启后恢复贴图”时放回上次退出时的位置，否则清空（M23 规则 9）
            if app.state::<AppState>().settings().restore_pins {
                pins::restore(app.handle());
            } else {
                let dir = app.state::<AppState>().data_dir.join("pins");
                if let Err(e) = shot::clear_pins(&dir) {
                    log::warn!("清空贴图目录失败：{e}");
                }
            }
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // 设置里选截图文件夹
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    // 长截图期间临时注册的回车、Esc（M23 规则 13）
                    if longshot::key(shortcut) {
                        return;
                    }
                    // 传送带开着或刚贴完时临时注册的退回快捷键
                    if belt::back_pressed(app, shortcut) {
                        return;
                    }
                    let (p, s, r, t, k, l, b, m, e, g, n) = {
                        let st = app.state::<AppState>();
                        let s = st.settings();
                        (
                            s.hotkey.clone(),
                            s.shot_hotkey.clone(),
                            s.rec_hotkey.clone(),
                            s.translate_hotkey.clone(),
                            s.pins_hotkey.clone(),
                            s.effective_line_hotkey().to_owned(),
                            s.effective_belt_hotkey().to_owned(),
                            s.effective_mixer_hotkey().to_owned(),
                            s.effective_meme_hotkey().to_owned(),
                            s.effective_edit_hotkey().to_owned(),
                            s.snippet_hotkey.clone(),
                        )
                    };
                    match hotkey::role_of(shortcut, &p, &s, &r, &t, &k, &l, &b, &m, &e, &g, &n) {
                        Some(hotkey::Role::Panel) => {
                            panel::toggle(app, timing.then(now_unix_ms), panel::Trigger::Hotkey)
                        }
                        Some(hotkey::Role::Shot) => hotkey::shot_pressed(app),
                        Some(hotkey::Role::Rec) => hotkey::rec_pressed(app),
                        Some(hotkey::Role::Translate) => hotkey::translate_pressed(app),
                        Some(hotkey::Role::Pins) => hotkey::pins_pressed(app),
                        Some(hotkey::Role::Line) => line::hotkey_pressed(app),
                        Some(hotkey::Role::Belt) => belt::hotkey_pressed(app),
                        Some(hotkey::Role::Mixer) => mixer::hotkey_pressed(app),
                        Some(hotkey::Role::Meme) => meme::hotkey_pressed(app),
                        Some(hotkey::Role::Edit) => hotkey::edit_pressed(app),
                        Some(hotkey::Role::Snippets) => hotkey::snippets_pressed(app),
                        None => {}
                    }
                })
                .build(),
        )
        .on_window_event(|window, event| {
            // 遮罩不能被关掉（Windows 上 Alt+F4）：关掉后会话不会再结束、截图快捷键失灵，当作退出截图（M23 规则 8）
            if shot::overlay_index(window.label()).is_some()
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                shot::end(window.app_handle());
            }
            // 贴图按 Alt+F4（Windows）：当作点关闭，连图片文件一起删；放行的话窗口没了、pins/ 里的图留到下次启动
            if let WindowEvent::CloseRequested { api, .. } = event
                && let Some(w) = window.app_handle().get_webview_window(window.label())
                && shot::pin_n(&w).is_ok()
            {
                api.prevent_close();
                if let Err(e) = shot::pin_close(window.app_handle(), &w) {
                    log::warn!("关闭贴图失败：{e}");
                }
            }
            // 长截图边框不能被关掉：关掉后再截长图就没有边框窗口了
            if window.label() == rec::FRAME
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
            }
            // 卡片同理不能被关掉（Windows 上 Alt+F4），否则之后按翻译快捷键没有窗口可用：当作 Esc
            if window.label() == trcard::LABEL
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                let app = window.app_handle();
                trcard::close(app, trcard::current(app));
            }
            // 表情包制作窗口同理，Alt+F4 当作 Esc：关掉，窗口留着下次用
            if window.label() == meme::LABEL
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                meme::close(window.app_handle());
            }
            // 改字窗口同理
            if window.label() == textedit::LABEL
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                textedit::close(window.app_handle());
            }
            // 晾衣绳同理，Alt+F4 当作 Esc：收起；一直显示时不收，只交还键盘
            if window.label() == line::LABEL
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                if line::pinned() {
                    line::keyboard(window.app_handle(), false);
                } else {
                    line::hide(window.app_handle());
                }
            }
            // 传送带、搅拌机同理：Alt+F4 当作点关闭，不销毁窗口（销毁后再也打不开，直到重启）
            if window.label() == belt::LABEL
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                belt::close_now(window.app_handle());
            }
            if window.label() == mixer::LABEL
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                mixer::close_now(window.app_handle());
            }
            // 面板同理：Alt+F4 当作 Esc，只隐藏。放行就销毁了预建的面板，之后快捷键、托盘都打不开，直到重启
            if window.label() == "panel"
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                panel::hide(window.app_handle());
            }
            // 排查“面板挂完便签后点外面、按 Esc 都不收起”：记下面板与晾衣绳的焦点变化（只有窗口名）
            if (window.label() == "panel"
                || window.label() == line::LABEL
                || window.label() == mixer::LABEL)
                && let WindowEvent::Focused(f) = event
            {
                log::info!(
                    "焦点 {} {}",
                    window.label(),
                    if *f { "获得" } else { "失去" }
                );
            }
            // 面板开着时点到晾衣绳：macOS 有时不给面板发失焦（两块 NSPanel 之间切换键盘时），面板就一直挂着、
            // 键盘也不在它身上，点外面、按 Esc 都收不掉。晾衣绳拿到键盘时按面板失焦的规则替它收起
            if window.label() == line::LABEL && matches!(event, WindowEvent::Focused(true)) {
                // 页面没申请键盘时（点按钮、拖木珠）也记下，交还时切回原来的窗口
                line::focused();
            }
            // 划词卡片、贴图同理（遮罩除外：遮罩期间面板按规则留着，结束后把键盘还给它）
            if window.label() != "panel"
                && shot::overlay_index(window.label()).is_none()
                && matches!(event, WindowEvent::Focused(true))
            {
                panel::other_took_key(window.app_handle());
            }
            // 晾衣绳失焦（点了别的应用）：收起时不再把键盘切回拿键盘前的窗口
            if window.label() == line::LABEL && matches!(event, WindowEvent::Focused(false)) {
                line::blur();
            }
            // 搅拌机失焦（点了别的应用、本应用别的窗口拿走了键盘）：补一句收起时不再把键盘切回拿键盘前的窗口；
            // 页面把展开着的补一句收起，写了一半的字留着
            if window.label() == mixer::LABEL && matches!(event, WindowEvent::Focused(false)) {
                mixer_window::blur();
                events::emit_to(window.app_handle(), mixer::LABEL, events::MIXER_BLUR, ());
            }
            // 贴图移动或缩放（窗口大小变了）：延迟存盘，关机、崩溃也留得住（M23 规则 9）
            if shot::pin_index(window.label()).is_some()
                && matches!(event, WindowEvent::Moved(_) | WindowEvent::Resized(_))
            {
                pins::schedule_save(window.app_handle());
            }
            // 截图遮罩（shot-*）与贴图（pin-*）失焦不处理
            if window.label() != "panel" {
                return;
            }
            match event {
                // 失焦即隐藏，设置、确认框开着也一样；例外见 panel::blur_hides（M04 规则 3）
                WindowEvent::Focused(false) => {
                    let app = window.app_handle();
                    let hides = panel::blur_hides(app);
                    log::info!("面板失焦，按规则{}", if hides { "隐藏" } else { "保留" });
                    if hides {
                        panel::hide(app);
                    }
                }
                WindowEvent::Resized(_) => panel::remember_size(window.app_handle()),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::bootstrap,
            #[cfg(feature = "mas")]
            locale::set_ui_language,
            #[cfg(all(feature = "mas", target_os = "macos"))]
            locale::system_locale,
            commands::settings::save_settings,
            hotkey::keyboard_layout,
            commands::settings::hotkey_status,
            commands::settings::prune_preview,
            commands::settings::set_paused,
            commands::settings::finish_onboarding,
            commands::settings::installed_apps,
            #[cfg(feature = "direct")]
            commands::settings::update_available,
            #[cfg(feature = "direct")]
            commands::update::update_check,
            #[cfg(feature = "direct")]
            commands::update::update_install,
            #[cfg(feature = "direct")]
            commands::update::update_dismiss,
            #[cfg(feature = "direct")]
            commands::update::update_open,
            commands::panel::hide_panel,
            commands::panel::frontend_ready,
            commands::panel::set_dialog_open,
            commands::panel::set_snip_by_hotkey,
            commands::panel::accessibility_granted,
            commands::panel::request_accessibility,
            commands::panel::screen_capture_granted,
            commands::panel::request_screen_capture,
            commands::panel::open_url,
            commands::panel::reveal_file,
            commands::panel::export_logs,
            commands::panel::open_panel_settings,
            commands::records::get_record,
            commands::records::search,
            commands::records::match_apps,
            commands::records::set_favorite,
            commands::records::delete,
            commands::records::undo_delete,
            commands::records::save_snippet,
            commands::records::create_snippet,
            commands::records::update_snippet,
            commands::records::clear_history,
            commands::records::count_clearable,
            commands::records::copy,
            commands::records::copy_merged,
            commands::records::collage_plan,
            commands::records::collage_paste,
            commands::records::split_plan,
            commands::records::split_paste,
            commands::records::split_save,
            commands::snippets::export_snippets,
            commands::snippets::import_snippets,
            commands::snippets::alfred_scan,
            commands::snippets::alfred_import,
            commands::records::copy_text_plain,
            commands::records::reocr,
            commands::records::ocr_progress,
            commands::shot::shot_frame,
            commands::shot::shot_pixels,
            commands::shot::shot_begin_payload,
            commands::shot::shot_ready,
            commands::shot::shot_dismiss,
            commands::shot::shot_alive,
            commands::shot::shot_typing,
            commands::shot::shot_cancel,
            commands::shot::overlay_begin,
            commands::shot::shot_edit_card,
            commands::shot::shot_edit_clip,
            commands::shot::shot_finish,
            commands::shot::pin_record,
            commands::shot::shot_qr,
            commands::shot::shot_copy_text,
            commands::shot::shot_translate_again,
            commands::shot::pin_close,
            commands::shot::pin_copy,
            commands::shot::pin_save,
            commands::shot::pin_set_bounds,
            commands::shot::pin_set_opacity,
            commands::shot::pins_toggle,
            commands::shot::pin_button_down,
            commands::shot::rec_start,
            commands::shot::rec_frame,
            commands::shot::shot_long_start,
            commands::shot::long_preview,
            commands::translate::translate_record,
            commands::translate::translate_test,
            commands::translate::translate_status,
            commands::translate::translate_download,
            commands::translate::translate_engines,
            commands::translate::open_translation_settings,
            commands::translate::trcard_press,
            commands::translate::trcard_translate,
            commands::translate::trcard_copy,
            commands::translate::trcard_close,
            commands::translate::trcard_blur,
            commands::translate::trcard_focus,
            commands::translate::trcard_resize,
            commands::health::health_action,
            commands::health::health_ready,
            commands::health::health_sprout_x,
            commands::health::health_hit_rects,
            commands::health::health_preview,
            commands::health::health_preview_end,
            commands::line::line_view,
            commands::line::line_hang_record,
            commands::line::line_hang_from_panel,
            commands::line::line_drag_hover,
            commands::line::line_drag_drop,
            commands::line::line_hang_paths,
            commands::line::line_add,
            commands::line::line_edit,
            commands::line::line_paste_image,
            commands::line::line_reorder,
            commands::line::line_place,
            commands::line::line_hook,
            commands::line::line_remind,
            commands::line::line_remove,
            commands::line::line_restore,
            commands::line::line_copy,
            commands::line::line_open,
            commands::line::line_preview_src,
            commands::line::line_ready,
            commands::line::line_resize,
            commands::line::line_side_hint,
            commands::line::line_hit_rects,
            commands::line::line_hide,
            commands::line::line_hidden,
            commands::line::line_keyboard,
            #[cfg(feature = "mas-store")]
            commands::store::store_status,
            #[cfg(feature = "mas-store")]
            commands::store::store_buy,
            #[cfg(feature = "mas-store")]
            commands::store::store_restore,
            commands::line::pro_status,
            #[cfg(feature = "direct")]
            commands::line::pro_activate,
            #[cfg(feature = "direct")]
            commands::line::pro_unbind,
            #[cfg(feature = "direct")]
            commands::line::pro_deactivate,
            #[cfg(feature = "direct")]
            commands::line::pro_buy,
            #[cfg(feature = "direct")]
            commands::line::pro_site,
            #[cfg(feature = "direct")]
            commands::line::pro_renew,
            #[cfg(feature = "direct")]
            commands::line::pro_take_link,
            commands::belt::belt_state,
            commands::belt::belt_ready,
            commands::belt::belt_hits,
            commands::belt::belt_drag,
            commands::belt::belt_front,
            commands::belt::belt_resize,
            commands::belt::belt_put,
            commands::belt::belt_pick,
            commands::belt::belt_reorder,
            commands::belt::belt_remove,
            commands::belt::belt_undo_remove,
            commands::belt::belt_split,
            commands::belt::belt_back,
            commands::belt::belt_close,
            commands::belt::belt_mini,
            commands::belt::belt_undo_clear,
            commands::belt::belt_start,
            commands::belt::belt_release,
            commands::mixer::mixer_state,
            commands::mixer::mixer_ready,
            commands::mixer::mixer_hits,
            commands::mixer::mixer_put,
            commands::mixer::mixer_drop,
            commands::mixer::mixer_recent,
            commands::mixer::mixer_remove,
            commands::mixer::mixer_undo_remove,
            commands::mixer::mixer_close,
            commands::mixer::mixer_mini,
            commands::mixer::mixer_undo_clear,
            commands::mixer::mixer_release,
            commands::mixer::mixer_keyboard,
            commands::mixer::mixer_drag,
            commands::mixer::mixer_front,
            commands::mixer::mixer_defaults,
            commands::mixer::mixer_blend,
            commands::mixer::mixer_stop,
            commands::mixer::mixer_reblend,
            commands::mixer::mixer_retry,
            commands::mixer::mixer_dump,
            commands::mixer::mixer_put_back,
            commands::mixer::mixer_again,
            commands::mixer::mixer_save_recipe,
            commands::mixer::mixer_settings,
            commands::meme::meme_open,
            commands::meme::meme_close,
            commands::meme::meme_back,
            commands::meme::meme_set_refs,
            commands::meme::meme_ref_image,
            commands::meme::meme_styles,
            commands::meme::meme_styles_touch,
            commands::meme::meme_prefs_set,
            commands::meme::meme_base_emotion,
            commands::meme::meme_recent_images,
            commands::meme::meme_paste_image,
            commands::meme::meme_add_files,
            commands::meme::meme_test_image,
            commands::meme::meme_library_stats,
            commands::meme::meme_captions,
            commands::meme::meme_task_start,
            commands::meme::meme_task_cancel,
            commands::meme::meme_task_retry,
            commands::meme::meme_task_drop,
            commands::meme::meme_task_open,
            commands::meme::meme_tasks,
            commands::meme::meme_target,
            commands::meme::meme_task_reserve,
            commands::meme::meme_refs_alive,
            commands::meme::meme_ready,
            commands::meme::meme_gen_info,
            commands::meme::meme_cutout,
            commands::meme::meme_save_sketch,
            commands::meme::meme_frame,
            commands::meme::meme_names,
            commands::meme::meme_encode,
            commands::meme::meme_store,
            commands::meme::meme_copy,
            commands::meme::meme_open_scene,
            commands::meme::meme_draft_set,
            commands::meme::meme_sketch_image,
            commands::textedit::te_open,
            commands::textedit::te_open_record,
            commands::textedit::te_open_pin,
            commands::textedit::te_open_files,
            commands::textedit::te_on,
            commands::textedit::te_open_recent,
            commands::textedit::te_ready,
            commands::textedit::te_close,
            commands::textedit::te_back,
            commands::textedit::te_target,
            commands::textedit::te_config,
            commands::textedit::te_image,
            commands::textedit::te_render,
            commands::textedit::te_cand,
            commands::textedit::te_job,
            commands::textedit::te_lines,
            commands::textedit::te_ranges,
            commands::textedit::te_strip,
            commands::textedit::te_plan,
            commands::textedit::te_run,
            commands::textedit::te_local_patch,
            commands::textedit::te_pick,
            commands::textedit::te_undo,
            commands::textedit::te_tasks,
            commands::textedit::te_cancel,
            commands::textedit::te_retry,
            commands::textedit::te_drop,
            commands::textedit::te_finish,
            commands::textedit::te_recent,
            commands::textedit::te_thumb,
            commands::textedit::te_recent_remove,
            commands::textedit::te_recent_restore,
            commands::textedit::te_recent_stats,
            commands::textedit::te_recent_clear
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| match event {
            // macOS 重开已运行的 .app（Finder / Spotlight）不起第二个进程，而是发 Reopen
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => panel::toggle(app, None, panel::Trigger::Relaunch),
            // 访达的“打开方式”；xpaste:// 链接也从这里来，由 deep-link 插件处理
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => {
                let files = urls.iter().filter(|u| u.scheme() == "file");
                let files = files.filter_map(|u| u.to_file_path().ok());
                textedit::opened(app, files.collect());
            }
            // 录制、开始或停止进行中时拦下这次退出（托盘“退出”也走这里）：rec 先停止、把文件写完再退出，
            // 不然 mp4 打不开（M24 规则 8）。守卫里的 hold_exit 每次都会执行
            tauri::RunEvent::ExitRequested { api, .. } if rec::hold_exit(app) => api.prevent_exit(),
            // 贴图平时已延迟存盘（pins::schedule_save，⌘Q、关机不经过这里）；退出请求时再存一次兜底。录制拦下的那次不存（M23 规则 9）
            tauri::RunEvent::ExitRequested { .. } => pins::save(app),
            tauri::RunEvent::Exit => hotkey::unwatch_double_tap(),
            _ => {}
        });
}

/// panic 写进日志：发布版 panic=abort，不记就只剩“突然退出”（5.3 第 4 条）。位置总记；消息只记字面量
/// （`panic!("…")`、`expect("…")`），格式化出来的消息可能带剪切板内容（如字符串切片越界会附上原文），只进 debug。
fn log_panics() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map_or("?".into(), |l| format!("{}:{}", l.file(), l.line()));
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        match info.payload().downcast_ref::<&'static str>() {
            Some(msg) => log::error!("panic 线程 {thread} 位置 {at}：{msg}"),
            None => {
                log::error!("panic 线程 {thread} 位置 {at}");
                log::debug!("panic 消息：{info}");
            }
        }
        log::logger().flush();
        prev(info);
    }));
}

/// 系统通知，标题“xPaste”；发送失败只记日志。
pub(crate) fn notify(app: &AppHandle, body: &str) {
    if let Err(e) = app
        .notification()
        .builder()
        .title("xPaste")
        .body(body)
        .show()
    {
        log::warn!("发送系统通知失败：{e}");
    }
}

/// 环境变量非空（去首尾空白后）时用它作数据目录，否则用默认目录；开发版隔离真实数据用。
pub fn data_dir_override(v: Option<std::ffi::OsString>) -> Option<PathBuf> {
    v.filter(|s| !s.to_string_lossy().trim().is_empty())
        .map(PathBuf::from)
}

/// 同 `data_dir_override` 的口径：XPASTE_TIMING 去首尾空白后非空才开启唤起与搜索计时。
pub fn timing_enabled(v: Option<std::ffi::OsString>) -> bool {
    v.is_some_and(|s| !s.to_string_lossy().trim().is_empty())
}

/// 收到快捷键时的 Unix 毫秒，前端据此算唤起耗时。
fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_override_wins_only_when_non_empty() {
        assert_eq!(
            data_dir_override(Some("/tmp/xp".into())),
            Some(PathBuf::from("/tmp/xp"))
        );
        assert_eq!(data_dir_override(Some("".into())), None);
        assert_eq!(data_dir_override(Some("  ".into())), None);
        assert_eq!(data_dir_override(None), None);
    }

    #[test]
    fn timing_enabled_only_when_non_empty() {
        assert!(timing_enabled(Some("1".into())));
        assert!(!timing_enabled(Some("".into())));
        assert!(!timing_enabled(Some("  ".into())));
        assert!(!timing_enabled(None));
    }
}
