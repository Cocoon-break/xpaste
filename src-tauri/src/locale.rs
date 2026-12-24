//! 商店版默认跟随系统，面板启动或用户切换语言时同步偏好。官网版保留中文。
use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "mas")]
fn system_english() -> bool {
    #[cfg(target_os = "macos")]
    {
        !xpaste_platform::prefers_chinese()
    }
    #[cfg(not(target_os = "macos"))]
    false
}

pub fn init() {
    #[cfg(feature = "mas")]
    ENGLISH.store(system_english(), Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn generated(kind: xpaste_core::capture::GeneratedKind) -> &'static str {
    xpaste_core::capture::generated_label(kind, english())
}

pub fn text(zh: &'static str, en: &'static str) -> &'static str {
    if english() { en } else { zh }
}

#[cfg(any(feature = "mas", test))]
fn resolve(language: &str, system: impl FnOnce() -> bool) -> Option<bool> {
    match language {
        "system" => Some(system()),
        "zh-CN" => Some(false),
        "en-US" => Some(true),
        _ => None,
    }
}

#[cfg(all(feature = "mas", target_os = "macos"))]
#[tauri::command]
pub fn system_locale() -> serde_json::Value {
    let (preferred, region, hour12) = xpaste_platform::system_locale();
    serde_json::json!({ "preferred": preferred, "region": region, "hour12": hour12 })
}

#[cfg(feature = "mas")]
#[tauri::command]
pub fn set_ui_language(window: tauri::WebviewWindow, language: String) -> Result<(), &'static str> {
    use tauri::Manager;
    if window.label() != "panel" {
        return Err(text(
            "请在主面板中切换语言",
            "Change the language in the main panel.",
        ));
    }
    let next = resolve(&language, system_english)
        .ok_or_else(|| text("不支持的语言", "Unsupported language."))?;
    let app = window.app_handle();
    if ENGLISH.swap(next, Ordering::Relaxed) != next {
        crate::tray::refresh_language(app);
        // 预热窗口可能早于面板读到语言偏好。同步原生标题，供窗口切换器和读屏使用。
        for (label, title) in [
            (crate::meme::LABEL, crate::meme_window::title()),
            (crate::textedit::LABEL, crate::textedit_window::title()),
        ] {
            if let Some(window) = app.get_webview_window(label)
                && let Err(e) = window.set_title(title)
            {
                log::warn!("更新窗口标题失败 label={label} {e}");
            }
        }
    }
    // 显示语言相同时偏好也可能变化（例如从英语切到跟随系统）。
    crate::events::emit(app, "ui-language-changed", language);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn language_overrides_and_fallback() {
        for system in [true, false] {
            assert_eq!(resolve("system", || system), Some(system));
            assert_eq!(resolve("zh-CN", || system), Some(false));
            assert_eq!(resolve("en-US", || system), Some(true));
            assert_eq!(resolve("fr", || system), None);
        }
    }
}
