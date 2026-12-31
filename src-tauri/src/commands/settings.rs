use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use xpaste_core::{RecordSummary, Settings};

use crate::clock::now_ms;
use crate::error::AppError;
use crate::events::{PAUSED_CHANGED, emit, emit_removed};
use crate::hotkey::Keys;
use crate::state::AppState;
#[cfg(feature = "direct")]
use tauri_plugin_autostart::ManagerExt;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub os: &'static str,
    pub material: &'static str,
    /// macOS 主版本号；Windows 为 `None`。设置页据此禁用“录制麦克风”（macOS 15 起，M24）
    pub macos_major: Option<u32>,
    pub ocr_languages: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub platform: PlatformInfo,
    pub records: Vec<RecordSummary>,
    pub first_run: bool,
    pub paused: bool,
    /// 晾衣绳：面板据此显示挂钩按钮、已挂刻线与设置里的“Pro”标签
    pub line: crate::commands::line::LineView,
}

/// 商店版只接受明确写入的确认标志，读库失败时由调用方返回错误。
pub(crate) fn needs_onboarding(store: &xpaste_core::Store) -> Result<bool, xpaste_core::CoreError> {
    let value = store.kv_get("onboarded")?;
    Ok(if cfg!(feature = "mas") {
        value.as_deref() != Some("1")
    } else {
        value.is_none()
    })
}

pub fn bootstrap_inner(state: &AppState) -> Result<Bootstrap, AppError> {
    let (records, first_run) = {
        let store = state.store();
        let records: Vec<_> = store
            .list_summaries()?
            .into_iter()
            .map(crate::assets::summary_dto)
            .collect();
        (records, needs_onboarding(&store)?)
    };
    log::info!("bootstrap 返回 {} 条记录", records.len());
    // 先取出设置、放开锁：view 里还要锁 settings
    let settings = state.settings().clone();
    Ok(Bootstrap {
        settings,
        platform: PlatformInfo {
            os: xpaste_platform::OS,
            material: crate::panel::material(),
            macos_major: xpaste_platform::macos_version(),
            ocr_languages: xpaste_platform::ocr_languages(),
        },
        records,
        first_run,
        paused: state.paused.load(Ordering::SeqCst),
        line: crate::commands::line::view(state),
    })
}

#[tauri::command(async)]
pub fn bootstrap(state: State<'_, AppState>) -> Result<Bootstrap, AppError> {
    bootstrap_inner(&state)
}

#[cfg(feature = "direct")]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// 本次运行发现的新版本
    pub version: Option<String>,
    pub current: String,
    /// 新版本的 Release 页；官方构建为 None
    pub url: Option<String>,
}

/// 设置“通用”页“检查更新”一行（M28 规则 4、8）。官方构建总有这一行，`url` 为 None，按钮打开更新窗口；
/// 源码构建只在本次运行发现新版本时有，`url` 是 Release 页
#[cfg(feature = "direct")]
#[tauri::command]
pub fn update_available(app: AppHandle) -> Option<UpdateInfo> {
    let current = app.package_info().version.to_string();
    let found = crate::update::found();
    if crate::update::official(&app) {
        return Some(UpdateInfo {
            version: found,
            current,
            url: None,
        });
    }
    found.map(|v| UpdateInfo {
        url: Some(crate::update::release_url(&v)),
        version: Some(v),
        current,
    })
}

/// 校验、持久化并生效新设置。不处理快捷键、不清理、不发事件。
pub fn save_settings_inner(state: &AppState, mut s: Settings) -> Result<(), AppError> {
    s.normalize();
    s.validate()?;
    let mut cur = state.settings();
    // 面板尺寸只由 panel::remember_size 写：持锁取当前值，不用调用方早先的快照（精简尺寸同理，M27 规则 2）
    s.panel_size = cur.panel_size;
    s.compact_size = cur.compact_size;
    state.store().save_settings(&s)?;
    *cur = s;
    Ok(())
}

/// 按当前设置的保留时长与条数上限清理，返回已删除的 id。设置已生效，失败只记日志。
pub fn prune_to_settings(state: &AppState) -> Vec<i64> {
    let (days, max) = {
        let s = state.settings();
        (s.retention_days, s.max_records)
    };
    let mut store = state.store();
    let mut removed = store.prune_retention(days, now_ms()).unwrap_or_else(|e| {
        log::warn!("保存设置后保留时长清理失败：{e}");
        Vec::new()
    });
    match store.prune_capacity(max) {
        Ok(ids) => removed.extend(ids),
        Err(e) => log::warn!("保存设置后条数上限清理失败：{e}"),
    }
    if !removed.is_empty() {
        log::info!("保存设置后清理 {} 条", removed.len());
    }
    removed
}

/// 与旧设置不同的字段名（camelCase，与 kv.settings 一致），供日志与生效判断；不含字段值。
pub fn changed_fields(old: &Settings, new: &Settings) -> Vec<&'static str> {
    [
        ("hotkey", old.hotkey != new.hotkey),
        ("retentionDays", old.retention_days != new.retention_days),
        ("maxRecords", old.max_records != new.max_records),
        ("ignoredApps", old.ignored_apps != new.ignored_apps),
        ("skipSensitive", old.skip_sensitive != new.skip_sensitive),
        ("moveToTop", old.move_to_top != new.move_to_top),
        ("launchAtLogin", old.launch_at_login != new.launch_at_login),
        ("updateCheck", old.update_check != new.update_check),
        ("appearance", old.appearance != new.appearance),
        ("panelSize", old.panel_size != new.panel_size),
        ("lastFilter", old.last_filter != new.last_filter),
        (
            "spectrumCollapsed",
            old.spectrum_collapsed != new.spectrum_collapsed,
        ),
        ("panelStyle", old.panel_style != new.panel_style),
        ("compactSize", old.compact_size != new.compact_size),
        (
            "frequentMinUses",
            old.frequent_min_uses != new.frequent_min_uses,
        ),
        ("ocrEnabled", old.ocr_enabled != new.ocr_enabled),
        ("ocrBackfill", old.ocr_backfill != new.ocr_backfill),
        (
            "searchFileText",
            old.search_file_text != new.search_file_text,
        ),
        ("shotHotkey", old.shot_hotkey != new.shot_hotkey),
        ("shotDir", old.shot_dir != new.shot_dir),
        ("shotSaveCopy", old.shot_save_copy != new.shot_save_copy),
        (
            "longAutoScroll",
            old.long_auto_scroll != new.long_auto_scroll,
        ),
        ("recHotkey", old.rec_hotkey != new.rec_hotkey),
        ("recDir", old.rec_dir != new.rec_dir),
        (
            "recSystemAudio",
            old.rec_system_audio != new.rec_system_audio,
        ),
        ("recMicrophone", old.rec_microphone != new.rec_microphone),
        ("recCopy", old.rec_copy != new.rec_copy),
        ("recQuality", old.rec_quality != new.rec_quality),
        ("recFps", old.rec_fps != new.rec_fps),
        (
            "translateEngine",
            old.translate_engine != new.translate_engine,
        ),
        (
            "translateBaseUrl",
            old.translate_base_url != new.translate_base_url,
        ),
        (
            "translateApiKey",
            old.translate_api_key != new.translate_api_key,
        ),
        ("translateModel", old.translate_model != new.translate_model),
        ("translateLang", old.translate_lang != new.translate_lang),
        (
            "translatePrimary",
            old.translate_primary != new.translate_primary,
        ),
        (
            "translateSecondary",
            old.translate_secondary != new.translate_secondary,
        ),
        ("ocrLanguage", old.ocr_language != new.ocr_language),
        ("pinyinMode", old.pinyin_mode != new.pinyin_mode),
        (
            "searchMatchCase",
            old.search_match_case != new.search_match_case,
        ),
        (
            "searchFoldAccents",
            old.search_fold_accents != new.search_fold_accents,
        ),
        (
            "expansionMatchCase",
            old.expansion_match_case != new.expansion_match_case,
        ),
        (
            "snippetDateFormat",
            old.snippet_date_format != new.snippet_date_format,
        ),
        (
            "translateHotkey",
            old.translate_hotkey != new.translate_hotkey,
        ),
        ("pinsHotkey", old.pins_hotkey != new.pins_hotkey),
        ("restorePins", old.restore_pins != new.restore_pins),
        ("lineHotkey", old.line_hotkey != new.line_hotkey),
        ("lineStyle", old.line_style != new.line_style),
        ("lineEnabled", old.line_enabled != new.line_enabled),
        ("lineSide", old.line_side != new.line_side),
        ("linePinned", old.line_pinned != new.line_pinned),
        ("lineAppear", old.line_appear != new.line_appear),
        ("lineLeave", old.line_leave != new.line_leave),
        ("beltEnabled", old.belt_enabled != new.belt_enabled),
        ("beltAuto", old.belt_auto != new.belt_auto),
        ("beltHotkey", old.belt_hotkey != new.belt_hotkey),
        ("mixerEnabled", old.mixer_enabled != new.mixer_enabled),
        ("mixerHotkey", old.mixer_hotkey != new.mixer_hotkey),
        ("mixerRecipes", old.mixer_recipes != new.mixer_recipes),
        ("memeEnabled", old.meme_enabled != new.meme_enabled),
        ("memeHotkey", old.meme_hotkey != new.meme_hotkey),
        ("editEnabled", old.edit_enabled != new.edit_enabled),
        ("editHotkey", old.edit_hotkey != new.edit_hotkey),
        ("editMode", old.edit_mode != new.edit_mode),
        ("snippetHotkey", old.snippet_hotkey != new.snippet_hotkey),
        ("autoExpand", old.auto_expand != new.auto_expand),
        ("healthEnabled", old.health_enabled != new.health_enabled),
        ("healthRest", old.health_rest != new.health_rest),
        ("healthRestMin", old.health_rest_min != new.health_rest_min),
        ("healthAwayMin", old.health_away_min != new.health_away_min),
        (
            "healthRestStyle",
            old.health_rest_style != new.health_rest_style,
        ),
        ("healthWater", old.health_water != new.health_water),
        (
            "healthWaterMin",
            old.health_water_min != new.health_water_min,
        ),
        (
            "healthWaterStyle",
            old.health_water_style != new.health_water_style,
        ),
        (
            "healthLingerMin",
            old.health_linger_min != new.health_linger_min,
        ),
        (
            "beltBackHotkey",
            old.belt_back_hotkey != new.belt_back_hotkey,
        ),
    ]
    .into_iter()
    .filter_map(|(name, changed)| changed.then_some(name))
    .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    /// 唤起、截图、录屏、翻译或贴图快捷键改了：先注册新的五个，失败则恢复旧的五个并返回
    /// `HotkeyTaken` / `ShotHotkeyTaken` / `RecHotkeyTaken` / `TranslateHotkeyTaken` / `PinsHotkeyTaken`，不保存
    Register,
    /// 没改但唤起快捷键启动时注册失败过，或截图、录屏、翻译快捷键没注册上：保存之后顺带重试，失败不算保存失败
    RetryBestEffort,
    None,
}

/// 启动时注册失败而组合仍被占用时，不能让每次保存（分类防抖、引导、改其他字段）都因重试失败而保存不了。
/// `others_unregistered`：截图、录屏或翻译快捷键非空却没注册上（托盘只记唤起的失败）。
pub fn hotkey_action(
    hotkey_changed: bool,
    startup_failed: bool,
    others_unregistered: bool,
) -> HotkeyAction {
    match (hotkey_changed, startup_failed || others_unregistered) {
        (true, _) => HotkeyAction::Register,
        (false, true) => HotkeyAction::RetryBestEffort,
        (false, false) => HotkeyAction::None,
    }
}

fn hotkeys_changed(changed: &[&str]) -> bool {
    [
        "hotkey",
        "shotHotkey",
        "recHotkey",
        "translateHotkey",
        "pinsHotkey",
        "lineHotkey",
        "lineEnabled",
        "beltHotkey",
        "beltEnabled",
        "mixerHotkey",
        "mixerEnabled",
        "memeHotkey",
        "memeEnabled",
        "editHotkey",
        "editEnabled",
        "snippetHotkey",
    ]
    .iter()
    .any(|k| changed.contains(k))
}

/// 改了托盘菜单里的“表情包制作…”（开关、快捷键）、改字那两项（开关）或健康提醒的暂停项（总开关）
fn tray_changed(changed: &[&str]) -> bool {
    ["memeEnabled", "memeHotkey", "editEnabled", "healthEnabled"]
        .iter()
        .any(|k| changed.contains(k))
}

/// 开关开机启动；开发构建从不改系统登录项。失败只记日志（错误里可能带路径，只在 debug 级别输出）。
#[cfg(feature = "direct")]
fn set_autostart(app: &AppHandle, on: bool) {
    if cfg!(debug_assertions) {
        log::info!("开发构建不改开机启动项");
        return;
    }
    let al = app.autolaunch();
    let r = if on { al.enable() } else { al.disable() };
    if let Err(e) = r {
        log::warn!("{}开机启动失败", if on { "开启" } else { "关闭" });
        log::debug!("开机启动插件错误：{e}");
    }
}

/// 注册十个快捷键。
type RegisterFn<'a> = dyn FnMut(&Keys) -> Result<(), AppError> + 'a;

/// 沙盒实验阶段不注册登录项，更新由商店管理。加载和保存均应用。
#[cfg(feature = "mas")]
pub(crate) fn apply_mas_defaults(settings: &mut Settings) {
    settings.launch_at_login = false;
    settings.update_check = false;
    settings.translate_engine = "system".into();
    settings.mixer_enabled = false;
    settings.edit_mode = "local".into();
}

/// 校验 → 快捷键改了就注册新的唤起、截图、录屏、翻译、贴图与 Pro 各快捷键（失败恢复旧的）→ 持久化（失败也恢复）；返回变化的字段名。
/// `register(Keys)` 是唯一注入点（正式为 `hotkey::register`），测试借此模拟快捷键被占用。
pub fn commit_settings(
    state: &AppState,
    mut settings: Settings,
    mut register: impl FnMut(&Keys) -> Result<(), AppError>,
) -> Result<Vec<&'static str>, AppError> {
    // 先去空白再校验、比较：粘贴带空格的 Base URL 不该报错，也不该算作改动（M26 规则 6）
    settings.normalize();
    // 不含晾衣绳的版本里设置页没有便签快捷键：撞上了就让出，不能报一个用户看不到的错
    if !crate::line::enabled() {
        settings.yield_line_hotkey();
    }
    // 不含晾衣绳的版本里设置页没有传送带快捷键：撞上了同样让出
    if !crate::belt::enabled() {
        settings.yield_belt_hotkeys();
    }
    // 不含晾衣绳的版本里设置页没有搅拌机快捷键：撞上了同样让出；含的版本整理一下配方列表
    if !crate::mixer::enabled() {
        settings.yield_mixer_hotkey();
    }
    crate::mixer::normalize_settings(&mut settings);
    // 不含晾衣绳的版本里设置页没有表情包快捷键：同样让出
    if !crate::meme::enabled() {
        settings.yield_meme_hotkey();
    }
    crate::meme::normalize_settings(&mut settings);
    // 不含晾衣绳的版本里设置页没有改字快捷键：同样让出
    if !crate::hotkey::edit_enabled() {
        settings.yield_edit_hotkey();
    }
    settings.validate()?;
    let old = state.settings().clone();
    // 面板尺寸只由拖动记忆（panel::remember_size）写；这里只为 changed 不含 panelSize，落库时 save_settings_inner 持锁再取
    settings.panel_size = old.panel_size;
    settings.compact_size = old.compact_size;
    let changed = changed_fields(&old, &settings);
    let hotkey_changed = hotkeys_changed(&changed);
    // register 会先注销全部快捷键，失败时要把旧的五个注册回去
    let restore = |register: &mut RegisterFn| {
        // 截图、录屏、翻译键在被占用时恢复不了很常见（多半正是它被占用），只记 debug
        match register(&Keys::of(&old)) {
            Err(e @ AppError::HotkeyTaken) => log::warn!("恢复原快捷键失败：{e}"),
            Err(e) => log::debug!("恢复原截图、录屏或翻译快捷键失败：{e}"),
            Ok(()) => {}
        }
    };
    // 只打开了开关、便签快捷键没改：它被占用时前四个都已注册上（按顺序取第一个失败），照样保存，走“没注册上”的提示
    let line_switch_only = changed.contains(&"lineEnabled") && !changed.contains(&"lineHotkey");
    // 传送带同理：它排在最后，被占用时前面的都已注册上
    let belt_switch_only = changed.contains(&"beltEnabled") && !changed.contains(&"beltHotkey");
    // 搅拌机同理
    let mixer_switch_only = changed.contains(&"mixerEnabled") && !changed.contains(&"mixerHotkey");
    let meme_switch_only = changed.contains(&"memeEnabled") && !changed.contains(&"memeHotkey");
    // 改字同理，它排在最后
    let edit_switch_only = changed.contains(&"editEnabled") && !changed.contains(&"editHotkey");
    if hotkey_changed
        && let Err(e) = register(&Keys::of(&settings))
        && !(line_switch_only && matches!(e, AppError::LineHotkeyTaken))
        && !(belt_switch_only && matches!(e, AppError::BeltHotkeyTaken))
        && !(mixer_switch_only && matches!(e, AppError::MixerHotkeyTaken))
        && !(meme_switch_only && matches!(e, AppError::MemeHotkeyTaken))
        && !(edit_switch_only && matches!(e, AppError::EditHotkeyTaken))
    {
        restore(&mut register);
        return Err(e);
    }
    if let Err(e) = save_settings_inner(state, settings) {
        if hotkey_changed {
            restore(&mut register);
        }
        return Err(e);
    }
    Ok(changed)
}

#[tauri::command(async)]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<(), AppError> {
    #[cfg(feature = "mas")]
    let settings = {
        let mut s = settings;
        apply_mas_defaults(&mut s);
        s
    };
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
    );
    let (belt_on, belt_auto) = {
        let s = state.settings();
        (s.belt_enabled, s.belt_auto)
    };
    #[cfg(feature = "direct")]
    let (launch, upd_on) = (settings.launch_at_login, settings.update_check);
    let (appearance, ocr_on, restore_pins) = (
        settings.appearance,
        settings.ocr_enabled,
        settings.restore_pins,
    );
    let changed = commit_settings(&state, settings, |k| crate::hotkey::register(&app, k))
        // 注册失败时 register 恢复了旧的快捷键，传送带开着的话把退回快捷键也补回来
        .inspect_err(|_| crate::belt::configure(&app, belt_on, belt_auto))?;
    // 快捷键改了必为 Register，与 commit_settings 内一致；没改时只决定是否尽力重试
    let (
        shot_missing,
        rec_missing,
        tr_missing,
        pins_missing,
        line_missing,
        belt_missing,
        mixer_missing,
        meme_missing,
        edit_missing,
        snippets_missing,
    ) = crate::hotkey::unregistered(
        &app,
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
    let action = hotkey_action(
        hotkeys_changed(&changed),
        crate::tray::hotkey_failed(),
        shot_missing
            || rec_missing
            || tr_missing
            || pins_missing
            || line_missing
            || belt_missing
            || mixer_missing
            || meme_missing
            || edit_missing
            || snippets_missing,
    );
    log::info!("设置已保存 changed=[{}]", changed.join(", "));
    // 设置已持久化并生效：以下步骤失败不回滚、不算保存失败（都只记日志）
    let removed = prune_to_settings(&state);
    emit_removed(&app, &removed);
    if changed.contains(&"appearance") {
        crate::panel::apply_theme(&app, appearance);
    }
    if changed.contains(&"panelStyle") {
        crate::panel::apply_style(&app);
    }
    match action {
        HotkeyAction::Register => crate::tray::set_hotkey_label(&hotkey),
        // 唤起注册上后 set_hotkey_label 清掉失败状态（截图、录屏、翻译失败不算）；唤起失败时原本也没注册上，无需恢复
        HotkeyAction::RetryBestEffort => {
            if !matches!(
                crate::hotkey::register(
                    &app,
                    &Keys {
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
                    }
                ),
                Err(AppError::HotkeyTaken)
            ) {
                crate::tray::set_hotkey_label(&hotkey);
            }
        }
        HotkeyAction::None => {}
    }
    // 传送带：总开关关掉时直接清空收起；register 注销过全部快捷键时补回退回快捷键
    {
        let (on, auto) = {
            let s = state.settings();
            (s.belt_enabled, s.belt_auto)
        };
        crate::belt::configure(&app, on, auto);
    }
    // 自动展开：总开关变了按需装卸打字监听（M25 规则 14）
    crate::expand::configure(&app);
    // 搅拌机：总开关关掉时直接倒掉收起
    {
        let on = state.settings().mixer_enabled;
        crate::mixer::configure(&app, on);
    }
    // 表情包、改字：总开关关掉时托盘入口随即隐藏，窗口开着就关掉
    if tray_changed(&changed) {
        crate::tray::refresh_menu(&app);
    }
    if !state.settings().meme_enabled {
        crate::meme::close(&app);
    }
    if !state.settings().edit_enabled {
        crate::textedit::close(&app);
    }
    // 开关、位置与一直显示先生效，再收起或唤醒；设置锁只在取值时短暂持有
    // 改位置、改一直显示后的放下或收起：等页面拿到新的位置和 pinned 之后再做
    let mut then: Option<fn(&AppHandle)> = None;
    if ["lineEnabled", "lineSide", "linePinned"]
        .iter()
        .any(|k| changed.contains(k))
    {
        let (on, side, pinned) = {
            let s = state.settings();
            (s.line_enabled, s.line_side, s.line_pinned)
        };
        crate::line::configure(on, side, pinned);
        if changed.contains(&"lineEnabled") {
            if on {
                // 补发关着期间错过的提醒
                crate::remind::wake();
            } else {
                crate::line::hide(&app);
            }
        }
        // 关掉时上面已经收起，不再到新位置放下；一直显示时到新位置常驻
        if on && changed.contains(&"lineSide") {
            then = Some(crate::line::relocate);
        } else if on && (changed.contains(&"linePinned") || changed.contains(&"lineEnabled")) {
            then = Some(crate::line::repin);
        }
    }
    if changed.iter().any(|k| k.starts_with("health")) {
        crate::health::reconfigure(&app);
    }
    // 出现、收起的快慢：检测线程下次采样就按新的；页面的收起时间随下面的视图广播换
    {
        let s = state.settings();
        crate::line::set_pace(s.line_appear, s.line_leave);
    }
    // 空绳子的提示里写着便签快捷键；样式、开关、位置、一直显示、收起快慢在面板与晾衣绳页面里都要跟着换
    if [
        "lineHotkey",
        "lineStyle",
        "lineEnabled",
        "lineSide",
        "linePinned",
        "lineLeave",
    ]
    .iter()
    .any(|k| changed.contains(k))
    {
        crate::commands::line::changed(&app);
    }
    // 页面先拿到新的位置和 pinned 再放下或收起：常驻时收着的绳子改了位置直接放下，页面要先换好位置
    if let Some(f) = then {
        f(&app);
    }
    #[cfg(feature = "direct")]
    if changed.contains(&"launchAtLogin") {
        set_autostart(&app, launch);
    }
    // 打开“自动检查更新”后立刻查一次（M28 规则 1）
    #[cfg(feature = "direct")]
    if changed.contains(&"updateCheck") && upd_on {
        crate::update::check_now(&app);
    }
    // 打开“重启后恢复贴图”后立刻存一次屏幕上已有的贴图，不等下次贴图变化（M23 规则 9、M15）
    if changed.contains(&"restorePins") && restore_pins {
        crate::pins::schedule_save(&app);
    }
    // 回填线程自己再看 ocrEnabled 与 ocrBackfill 是否都开着
    if changed.contains(&"ocrEnabled") || changed.contains(&"ocrBackfill") {
        if ocr_on {
            state.ocr.schedule_backfill(&app, Duration::ZERO);
        } else {
            state.ocr.disable(&app);
        }
    }
    Ok(())
}

/// 按给定规则会清理掉的可清理的历史记录数（设置页确认用）。
#[tauri::command(async)]
pub fn prune_preview(
    state: State<'_, AppState>,
    retention_days: Option<u32>,
    max_records: u32,
) -> Result<u32, AppError> {
    Ok(state
        .store()
        .prune_preview(retention_days, max_records, now_ms())?)
}

/// 命令与托盘菜单共用：写暂停标志、记入 kv（跨重启）、更新托盘、通知前端。
pub fn set_paused_inner(app: &AppHandle, on: bool) {
    let state = app.state::<AppState>();
    state.paused.store(on, Ordering::SeqCst);
    // 临时 guard 在语句末释放，托盘与事件不在锁内
    if let Err(e) = state.store().kv_set("paused", if on { "1" } else { "0" }) {
        log::warn!("记录暂停状态失败：{e}");
    }
    crate::tray::set_paused(app, on);
    emit(app, PAUSED_CHANGED, on);
}

#[tauri::command(async)]
pub fn set_paused(app: AppHandle, on: bool) -> Result<(), AppError> {
    set_paused_inner(&app, on);
    Ok(())
}

/// 引导结束：记下已引导、恢复快捷键切换；按设置兜底开启开机启动（前端已先 `save_settings`）。
#[tauri::command(async)]
pub fn finish_onboarding(app: AppHandle, consent: Option<bool>) -> Result<(), AppError> {
    if cfg!(feature = "mas") && consent != Some(true) {
        app.exit(0);
        return Ok(());
    }
    let state = app.state::<AppState>();
    // 先恢复快捷键切换：记 kv 失败也不能让本次运行的快捷键收不起面板
    #[cfg(feature = "direct")]
    state.onboarding.store(false, Ordering::SeqCst);
    state.store().kv_set("onboarded", "1")?;
    #[cfg(feature = "mas")]
    if state.onboarding.swap(false, Ordering::SeqCst) {
        crate::clipboard::start(app.clone());
    }
    #[cfg(feature = "direct")]
    if state.settings().launch_at_login {
        set_autostart(&app, true);
    }
    Ok(())
}

/// 设置里“不记录这些应用”的候选（M15 P1）。日志只记条数，不记名称
#[tauri::command(async)]
pub fn installed_apps() -> Result<Vec<String>, AppError> {
    let apps = xpaste_platform::installed_apps();
    log::info!("应用列表 {} 项", apps.len());
    Ok(apps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xpaste_core::CoreError;

    #[cfg(feature = "mas")]
    #[test]
    fn mas_requires_explicit_consent() {
        let state = AppState::for_test();
        let store = state.store();
        assert!(needs_onboarding(&store).unwrap());
        for (value, expected) in [("0", true), ("", true), ("1", false)] {
            store.kv_set("onboarded", value).unwrap();
            assert_eq!(needs_onboarding(&store).unwrap(), expected);
        }
    }

    #[cfg(feature = "mas")]
    #[test]
    fn mas_disables_login_and_updates() {
        let mut s = Settings {
            launch_at_login: true,
            update_check: true,
            ..Settings::default()
        };
        apply_mas_defaults(&mut s);
        assert!(!s.launch_at_login && !s.update_check && !s.mixer_enabled);
        assert_eq!(s.edit_mode, "local");
        assert_eq!(crate::line::enabled(), cfg!(feature = "mas-store"));
        assert!(!bootstrap_inner(&AppState::for_test()).unwrap().line.can_buy);
    }

    #[test]
    fn bootstrap_returns_defaults_and_platform() {
        let state = AppState::for_test();
        let b = bootstrap_inner(&state).unwrap();
        assert_eq!(b.settings.max_records, 500);
        assert_eq!(b.platform.os, xpaste_platform::OS);
        assert!(matches!(b.platform.material, "glass" | "opaque"));
        assert!(b.records.is_empty());
        assert!(b.first_run);
        assert!(!b.paused);
        assert_eq!(b.line.available, crate::line::enabled());
    }

    #[test]
    fn bootstrap_reports_paused_flag() {
        let state = AppState::for_test();
        state.paused.store(true, Ordering::SeqCst);
        assert!(bootstrap_inner(&state).unwrap().paused);
    }

    #[test]
    fn settings_locale_fields_survive_save() {
        let state = AppState::for_test();
        let settings = Settings {
            translate_primary: "ja".into(),
            translate_secondary: Some("en".into()),
            ocr_language: "ko".into(),
            pinyin_mode: "off".into(),
            search_match_case: true,
            search_fold_accents: true,
            expansion_match_case: false,
            snippet_date_format: "system".into(),
            ..Settings::default()
        };
        let keys = changed_fields(&Settings::default(), &settings);
        assert_eq!(
            keys,
            [
                "translatePrimary",
                "translateSecondary",
                "ocrLanguage",
                "pinyinMode",
                "searchMatchCase",
                "searchFoldAccents",
                "expansionMatchCase",
                "snippetDateFormat"
            ]
        );
        save_settings_inner(&state, settings.clone()).unwrap();
        assert_eq!(state.store().load_settings(), settings);
    }

    #[test]
    fn save_settings_inner_rejects_invalid() {
        let state = AppState::for_test();
        let bad = Settings {
            max_records: 33,
            ..Settings::default()
        };
        let r = save_settings_inner(&state, bad);
        assert!(matches!(
            r,
            Err(AppError::Core(CoreError::InvalidSettings(_)))
        ));
        assert_eq!(*state.settings(), Settings::default());
        assert_eq!(state.store().load_settings(), Settings::default());
    }

    #[test]
    fn save_settings_inner_checks_frequent_min_uses_range() {
        let state = AppState::for_test();
        let with = |n| Settings {
            frequent_min_uses: n,
            ..Settings::default()
        };
        for bad in [1, 100] {
            assert!(matches!(
                save_settings_inner(&state, with(bad)),
                Err(AppError::Core(CoreError::InvalidSettings(_)))
            ));
        }
        assert_eq!(*state.settings(), Settings::default());
        for ok in [2, 99] {
            save_settings_inner(&state, with(ok)).unwrap();
            assert_eq!(state.store().load_settings().frequent_min_uses, ok);
        }
    }

    #[test]
    fn save_settings_inner_persists_valid() {
        let state = AppState::for_test();
        let s = Settings {
            max_records: 1000,
            ..Settings::default()
        };
        save_settings_inner(&state, s.clone()).unwrap();
        assert_eq!(*state.settings(), s);
        assert_eq!(state.store().load_settings(), s);
        assert!(prune_to_settings(&state).is_empty());
    }

    #[test]
    fn save_settings_inner_keeps_live_panel_size() {
        let state = AppState::for_test();
        state.settings().panel_size = (1000.0, 700.0);
        save_settings_inner(&state, Settings::default()).unwrap();
        assert_eq!(state.settings().panel_size, (1000.0, 700.0));
        assert_eq!(state.store().load_settings().panel_size, (1000.0, 700.0));
    }

    #[test]
    fn save_settings_inner_keeps_live_compact_size() {
        let state = AppState::for_test();
        state.settings().compact_size = (420.0, 560.0);
        save_settings_inner(&state, Settings::default()).unwrap();
        assert_eq!(state.settings().compact_size, (420.0, 560.0));
        assert_eq!(state.store().load_settings().compact_size, (420.0, 560.0));
    }

    /// 不含晾衣绳的版本：唤起设成 Alt+Shift+N 照常保存，便签快捷键让出；含晾衣绳的版本照常报冲突。
    #[test]
    fn line_hotkey_clash_yields_only_without_line() {
        let state = AppState::for_test();
        let new = Settings {
            hotkey: "Alt+Shift+N".into(),
            ..Settings::default()
        };
        let r = commit_settings(&state, new, |_| Ok(()));
        if crate::line::enabled() {
            assert!(matches!(
                r,
                Err(AppError::Core(CoreError::InvalidSettings(_)))
            ));
        } else {
            r.unwrap();
            assert_eq!(state.settings().line_hotkey, "");
            assert_eq!(state.store().load_settings().line_hotkey, "");
        }
    }

    /// 片段快捷键是免费功能：不含晾衣绳的版本里设成 Pro 快捷键的默认组合照常保存，隐藏的 Pro 快捷键让出；
    /// 含的版本照常报冲突（由排在前面校验的 Pro 快捷键报）。
    #[test]
    fn snippet_hotkey_takes_hidden_pro_hotkeys() {
        let cases = [
            ("Alt+Shift+N", crate::line::enabled(), "便签"),
            ("Alt+Shift+B", crate::belt::enabled(), "传送带"),
            ("Alt+Shift+Z", crate::belt::enabled(), "退回"),
            ("Alt+Shift+M", crate::mixer::enabled(), "搅拌机"),
            ("Alt+Shift+E", crate::meme::enabled(), "表情包"),
            ("Alt+Shift+G", crate::hotkey::edit_enabled(), "改字"),
        ];
        for (key, pro, label) in cases {
            let state = normalized_state();
            let new = Settings {
                snippet_hotkey: key.into(),
                ..Settings::default()
            };
            let r = commit_settings(&state, new, |_| Ok(()));
            if pro {
                assert_eq!(
                    r.unwrap_err().to_string(),
                    format!("{label}快捷键不能与片段快捷键相同")
                );
            } else {
                r.unwrap();
                let s = state.store().load_settings();
                let pro_key = match label {
                    "便签" => &s.line_hotkey,
                    "传送带" => &s.belt_hotkey,
                    "退回" => &s.belt_back_hotkey,
                    "搅拌机" => &s.mixer_hotkey,
                    "表情包" => &s.meme_hotkey,
                    _ => &s.edit_hotkey,
                };
                assert_eq!((s.snippet_hotkey.as_str(), pro_key.as_str()), (key, ""));
            }
        }
    }

    /// 同真实启动：内存里的设置已整理过配方列表（含 Pro 的构建会补齐自带配方），比较“改了哪些字段”时才不会多出配方
    fn normalized_state() -> AppState {
        let state = AppState::for_test();
        crate::mixer::normalize_settings(&mut state.settings());
        crate::meme::normalize_settings(&mut state.settings());
        state
    }

    #[test]
    fn commit_settings_trims_translate_fields_before_validate() {
        let state = normalized_state();
        let new = Settings {
            translate_base_url: " https://x/v1/ ".into(),
            translate_model: " m ".into(),
            ..Settings::default()
        };
        let changed = commit_settings(&state, new, |_| Ok(())).unwrap();
        assert_eq!(changed, ["translateBaseUrl", "translateModel"]);
        let saved = state.store().load_settings();
        assert_eq!(
            (
                saved.translate_base_url.as_str(),
                saved.translate_model.as_str()
            ),
            ("https://x/v1", "m")
        );
        // 只差空白与末尾斜杠，不算改动
        let same = Settings {
            translate_base_url: "https://x/v1///".into(),
            ..saved
        };
        assert!(
            commit_settings(&state, same, |_| Ok(()))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn tray_follows_edit_switch() {
        let old = Settings::default();
        let tray = |f: fn(&mut Settings)| {
            let mut new = old.clone();
            f(&mut new);
            tray_changed(&changed_fields(&old, &new))
        };
        assert!(tray(|s| s.edit_enabled = false));
        assert!(tray(|s| s.meme_enabled = false));
        assert!(tray(|s| s.meme_hotkey.clear()));
        // 改字的菜单项不带快捷键
        assert!(!tray(|s| s.edit_hotkey.clear()));
        assert!(!tray(|s| s.mixer_enabled = false));
    }

    #[test]
    fn changed_fields_lists_only_differences() {
        let old = Settings::default();
        assert!(changed_fields(&old, &old).is_empty());
        let mut peg = old.clone();
        peg.line_style.peg = "tip".into();
        assert_eq!(changed_fields(&old, &peg), ["lineStyle"]);
        let mut off = old.clone();
        off.line_enabled = false;
        assert_eq!(changed_fields(&old, &off), ["lineEnabled"]);
        let mut side = old.clone();
        side.line_side = xpaste_core::LineSide::Left;
        assert_eq!(changed_fields(&old, &side), ["lineSide"]);
        let mut pin = old.clone();
        pin.line_pinned = true;
        assert_eq!(changed_fields(&old, &pin), ["linePinned"]);
        // 改“没人理多久收起”要叫醒健康管家线程（以 health 开头）
        let mut linger = old.clone();
        linger.health_linger_min = 10;
        assert_eq!(changed_fields(&old, &linger), ["healthLingerMin"]);
        let new = Settings {
            hotkey: "Alt+Space".into(),
            update_check: false,
            appearance: xpaste_core::Appearance::Light,
            panel_size: (1000.0, 700.0),
            spectrum_collapsed: true,
            panel_style: xpaste_core::PanelStyle::Compact,
            frequent_min_uses: 5,
            ocr_enabled: false,
            ocr_backfill: false,
            search_file_text: true,
            shot_hotkey: "Alt+Shift+S".into(),
            shot_dir: "/x".into(),
            shot_save_copy: false,
            long_auto_scroll: true,
            rec_hotkey: "Alt+Shift+Y".into(),
            rec_dir: "/y".into(),
            rec_system_audio: true,
            rec_microphone: true,
            rec_copy: false,
            rec_quality: xpaste_core::RecQuality::High,
            rec_fps: 60,
            translate_hotkey: "Alt+Shift+U".into(),
            pins_hotkey: "Alt+Shift+H".into(),
            restore_pins: false,
            line_hotkey: "Alt+Shift+J".into(),
            ..Settings::default()
        };
        assert_eq!(
            changed_fields(&old, &new),
            [
                "hotkey",
                "updateCheck",
                "appearance",
                "panelSize",
                "spectrumCollapsed",
                "panelStyle",
                "frequentMinUses",
                "ocrEnabled",
                "ocrBackfill",
                "searchFileText",
                "shotHotkey",
                "shotDir",
                "shotSaveCopy",
                "longAutoScroll",
                "recHotkey",
                "recDir",
                "recSystemAudio",
                "recMicrophone",
                "recCopy",
                "recQuality",
                "recFps",
                "translateHotkey",
                "pinsHotkey",
                "restorePins",
                "lineHotkey"
            ]
        );
    }

    #[test]
    fn snippet_fields_are_tracked() {
        let old = Settings::default();
        let new = Settings {
            snippet_hotkey: "Alt+Shift+K".into(),
            auto_expand: true,
            ..Settings::default()
        };
        assert_eq!(changed_fields(&old, &new), ["snippetHotkey", "autoExpand"]);
        assert!(hotkeys_changed(&["snippetHotkey"]));
        assert!(!hotkeys_changed(&["autoExpand"]));
    }

    #[test]
    fn line_switch_counts_as_hotkey_change() {
        assert!(hotkeys_changed(&["lineEnabled"]));
        assert!(!hotkeys_changed(&["lineSide"]));
    }

    #[test]
    fn hotkey_action_retries_only_best_effort_when_unchanged() {
        assert_eq!(hotkey_action(true, false, false), HotkeyAction::Register);
        assert_eq!(hotkey_action(true, true, true), HotkeyAction::Register);
        assert_eq!(
            hotkey_action(false, true, false),
            HotkeyAction::RetryBestEffort
        );
        // 截图快捷键启动时没注册上（托盘不记）也重试
        assert_eq!(
            hotkey_action(false, false, true),
            HotkeyAction::RetryBestEffort
        );
        assert_eq!(hotkey_action(false, false, false), HotkeyAction::None);
    }

    #[test]
    fn hotkey_taken_restores_old_hotkey_and_keeps_settings() {
        let state = AppState::for_test();
        let old = state.settings().clone();
        let new = Settings {
            hotkey: "CommandOrControl+Alt+C".into(),
            max_records: 1000,
            ..Settings::default()
        };
        let mut calls = Vec::new();
        let r = commit_settings(&state, new, |k| {
            let (p, s) = (k.panel, k.shot);
            calls.push((p.to_string(), s.to_string()));
            if p == "CommandOrControl+Alt+C" {
                Err(AppError::HotkeyTaken)
            } else {
                Ok(())
            }
        });
        assert!(matches!(r, Err(AppError::HotkeyTaken)));
        assert_eq!(*state.settings(), old);
        assert_eq!(state.store().load_settings(), old);
        assert_eq!(calls.first().unwrap().0, "CommandOrControl+Alt+C");
        assert_eq!(
            *calls.last().unwrap(),
            (old.hotkey.clone(), old.shot_hotkey.clone())
        );
    }

    #[test]
    fn shot_hotkey_change_restores_pair_on_failure() {
        let state = AppState::for_test();
        let old = state.settings().clone();
        let new = Settings {
            shot_hotkey: "Alt+Shift+S".into(),
            ..Settings::default()
        };
        let mut calls = Vec::new();
        let r = commit_settings(&state, new, |k| {
            let (p, s) = (k.panel, k.shot);
            calls.push((p.to_string(), s.to_string()));
            if s == "Alt+Shift+S" {
                Err(AppError::ShotHotkeyTaken)
            } else {
                Ok(())
            }
        });
        assert!(matches!(r, Err(AppError::ShotHotkeyTaken)));
        assert_eq!(*state.settings(), old);
        assert_eq!(state.store().load_settings(), old);
        assert_eq!(
            calls,
            [
                (old.hotkey.clone(), "Alt+Shift+S".to_string()),
                (old.hotkey.clone(), old.shot_hotkey.clone())
            ]
        );
    }

    #[test]
    fn rec_hotkey_change_restores_all_three_on_failure() {
        let state = AppState::for_test();
        let old = state.settings().clone();
        let new = Settings {
            rec_hotkey: "Alt+Shift+Y".into(),
            ..Settings::default()
        };
        let mut calls = Vec::new();
        let r = commit_settings(&state, new, |k| {
            let (p, s, r) = (k.panel, k.shot, k.rec);
            calls.push([p, s, r].map(String::from));
            if r == "Alt+Shift+Y" {
                Err(AppError::RecHotkeyTaken)
            } else {
                Ok(())
            }
        });
        assert!(matches!(r, Err(AppError::RecHotkeyTaken)));
        assert_eq!(*state.settings(), old);
        assert_eq!(state.store().load_settings(), old);
        let (p, s) = (old.hotkey.clone(), old.shot_hotkey.clone());
        assert_eq!(
            calls,
            [
                [p.clone(), s.clone(), "Alt+Shift+Y".into()],
                [p, s, old.rec_hotkey.clone()]
            ]
        );
    }

    #[test]
    fn translate_hotkey_change_restores_all_four_on_failure() {
        let state = AppState::for_test();
        let old = state.settings().clone();
        let new = Settings {
            translate_hotkey: "Alt+Shift+U".into(),
            ..Settings::default()
        };
        let mut calls = Vec::new();
        let r = commit_settings(&state, new, |k| {
            let (p, s, r, t) = (k.panel, k.shot, k.rec, k.translate);
            calls.push([p, s, r, t].map(String::from));
            if t == "Alt+Shift+U" {
                Err(AppError::TranslateHotkeyTaken)
            } else {
                Ok(())
            }
        });
        assert!(matches!(r, Err(AppError::TranslateHotkeyTaken)));
        assert_eq!(*state.settings(), old);
        assert_eq!(state.store().load_settings(), old);
        let [p, s, r] = [&old.hotkey, &old.shot_hotkey, &old.rec_hotkey].map(Clone::clone);
        assert_eq!(
            calls,
            [
                [p.clone(), s.clone(), r.clone(), "Alt+Shift+U".into()],
                [p, s, r, old.translate_hotkey.clone()]
            ]
        );
    }

    #[test]
    fn line_switch_turns_on_even_when_line_hotkey_taken() {
        let state = normalized_state();
        let off = Settings {
            line_enabled: false,
            ..Settings::default()
        };
        commit_settings(&state, off, |_| Ok(())).unwrap();
        // 便签快捷键被别的应用占着：开关照样打开并保存，没注册上的提示由 hotkey_status 给
        // 保存时会整理配方列表，期望值也先整理，才能整体比较
        let mut on = Settings::default();
        crate::mixer::normalize_settings(&mut on);
        crate::meme::normalize_settings(&mut on);
        let changed = commit_settings(&state, on.clone(), |k| {
            let (l,) = (k.line,);
            if l.is_empty() {
                Ok(())
            } else {
                Err(AppError::LineHotkeyTaken)
            }
        })
        .unwrap();
        assert_eq!(changed, ["lineEnabled"]);
        assert_eq!(*state.settings(), on);
        assert_eq!(state.store().load_settings(), on);
        // 改的是便签快捷键本身时仍报被占用，不保存
        let new = Settings {
            line_hotkey: "Alt+Shift+J".into(),
            ..Settings::default()
        };
        let r = commit_settings(&state, new, |k| {
            let (l,) = (k.line,);
            if l == "Alt+Shift+J" {
                Err(AppError::LineHotkeyTaken)
            } else {
                Ok(())
            }
        });
        assert!(matches!(r, Err(AppError::LineHotkeyTaken)));
        assert_eq!(*state.settings(), on);
    }

    #[test]
    fn pins_hotkey_change_restores_all_five_on_failure() {
        let state = AppState::for_test();
        let old = state.settings().clone();
        let new = Settings {
            pins_hotkey: "Alt+Shift+H".into(),
            ..Settings::default()
        };
        let mut calls = Vec::new();
        let r = commit_settings(&state, new, |k| {
            calls.push([k.panel, k.shot, k.rec, k.translate, k.pins].map(String::from));
            if k.pins == "Alt+Shift+H" {
                Err(AppError::PinsHotkeyTaken)
            } else {
                Ok(())
            }
        });
        assert!(matches!(r, Err(AppError::PinsHotkeyTaken)));
        assert_eq!(*state.settings(), old);
        let [p, s, r, t] = [
            &old.hotkey,
            &old.shot_hotkey,
            &old.rec_hotkey,
            &old.translate_hotkey,
        ]
        .map(Clone::clone);
        assert_eq!(
            calls,
            [
                [
                    p.clone(),
                    s.clone(),
                    r.clone(),
                    t.clone(),
                    "Alt+Shift+H".into()
                ],
                [p, s, r, t, String::new()]
            ]
        );
    }

    #[test]
    fn unchanged_hotkey_is_not_reregistered() {
        let state = normalized_state();
        let new = Settings {
            max_records: 1000,
            ..Settings::default()
        };
        let mut calls = 0;
        let changed = commit_settings(&state, new, |_| {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 0);
        assert_eq!(changed, ["maxRecords"]);
        // 只改了便签快捷键也要重新注册
        let new = Settings {
            max_records: 1000,
            line_hotkey: "Alt+Shift+J".into(),
            ..Settings::default()
        };
        let changed = commit_settings(&state, new, |_| {
            calls += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(changed, ["lineHotkey"]);
    }

    #[test]
    fn app_assembles_with_handlers() {
        tauri::test::mock_builder()
            .manage(AppState::for_test())
            .invoke_handler(tauri::generate_handler![
                // 带 AppHandle 参数的命令（含 get_record、finish_onboarding、set_dialog_open、accessibility_granted）只能用于 Wry 运行时，由 lib.rs 的 generate_handler! 编译覆盖
                bootstrap,
                prune_preview,
                crate::commands::panel::screen_capture_granted,
                crate::commands::records::search,
                crate::commands::records::count_clearable,
                crate::commands::records::ocr_progress,
                crate::commands::records::copy_text_plain,
            ])
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("app should build");
    }
}

/// 哪些快捷键设了却没注册上（启动时被其他应用占用）。打开设置时取，在对应录制框下标红：
/// 启动时只发了系统通知，系统里关掉了 xPaste 的通知时用户不知道快捷键为什么没反应（M15 交互规则 3）。
#[derive(Serialize)]
pub struct HotkeyStatus {
    panel: bool,
    shot: bool,
    rec: bool,
    translate: bool,
    pins: bool,
    line: bool,
    belt: bool,
    mixer: bool,
    meme: bool,
    edit: bool,
    snippets: bool,
    /// 片段快捷键是连按两下修饰键、却没有辅助功能权限（M25 规则 13）
    #[serde(rename = "snippetsPerm")]
    snippets_perm: bool,
}

#[tauri::command]
pub fn hotkey_status(app: AppHandle, state: State<'_, AppState>) -> HotkeyStatus {
    let (shot, rec, tr, pins, line, belt, mixer, meme, edit, snippets) = {
        let s = state.settings();
        (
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
    let snippets_perm = crate::hotkey::double_tap_needs_perm(&snippets);
    let (shot, rec, translate, pins, line, belt, mixer, meme, edit, snippets) =
        crate::hotkey::unregistered(
            &app, &shot, &rec, &tr, &pins, &line, &belt, &mixer, &meme, &edit, &snippets,
        );
    HotkeyStatus {
        panel: crate::tray::hotkey_failed(),
        shot,
        rec,
        translate,
        pins,
        line,
        belt,
        mixer,
        meme,
        edit,
        snippets,
        snippets_perm,
    }
}
