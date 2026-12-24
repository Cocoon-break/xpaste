use serde::ser::{Serialize, SerializeStruct, Serializer};
use xpaste_core::CoreError;
use xpaste_pro::{LicenseError, LineError};

/// 命令返回给前端的错误，序列化为 `{ kind, message }`（`translatePack` 另带 `source`、`target`，`deviceLimit` 另带 `devices`）。
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("原文件已移动或删除，无法粘贴")]
    FileMissing,
    #[error("写入剪切板失败，请重试")]
    ClipboardWrite,
    #[error("该快捷键已被其他应用占用，请换一个")]
    HotkeyTaken,
    #[error("截图快捷键已被其他应用占用，请换一个")]
    ShotHotkeyTaken,
    #[error("录屏快捷键已被其他应用占用，请换一个")]
    RecHotkeyTaken,
    #[error("翻译快捷键已被其他应用占用，请换一个")]
    TranslateHotkeyTaken,
    #[error("便签快捷键已被其他应用占用，请换一个")]
    LineHotkeyTaken,
    #[error("传送带快捷键已被其他应用占用，请换一个")]
    BeltHotkeyTaken,
    #[error("搅拌机快捷键已被其他应用占用，请换一个")]
    MixerHotkeyTaken,
    #[error("表情包快捷键已被其他应用占用，请换一个")]
    MemeHotkeyTaken,
    #[error("改字快捷键已被其他应用占用，请换一个")]
    EditHotkeyTaken,
    #[error("贴图快捷键已被其他应用占用，请换一个")]
    PinsHotkeyTaken,
    #[error("片段快捷键已被其他应用占用，请换一个")]
    SnippetHotkeyTaken,
    /// 参数不合法（非 http 链接、记录不存在等）
    #[error("{0}")]
    Invalid(String),
    /// 翻译接口未配置（M26 规则 13）
    #[error("请先在设置的“翻译”里配置接口")]
    TranslateConfig,
    /// 系统翻译缺语言包，消息为拼好的提示（M26 规则 13）；`from` / `to` 为源、目标语言代码，
    /// 序列化为 `source` / `target`，面板据此下载语言包并重试（M26 规则 17）。字段不叫 source：thiserror 会当成错误源
    #[error("{msg}")]
    TranslatePack {
        msg: String,
        from: String,
        to: String,
    },
    #[error("系统翻译不支持 {from} → {to}")]
    TranslateUnsupported { from: String, to: String },
    #[error("系统翻译需要 macOS 26 或更高版本")]
    TranslateOs,
    /// 其余翻译错误，消息见 M26 规则 13
    #[error("{0}")]
    Translate(String),
    #[error(transparent)]
    Core(#[from] CoreError),
    #[error(transparent)]
    Tauri(#[from] tauri::Error),
    #[error(transparent)]
    Opener(#[from] tauri_plugin_opener::Error),
    /// 晾衣绳的错误，消息见 `From<LineError>`
    #[error("{0}")]
    Line(&'static str),
    /// 授权的错误：本机的见 `LicenseError::message`，授权服务的见 `license::Fail`
    #[error("{0}")]
    License(String),
    /// 激活时设备满员，带已绑定的设备，序列化为 `devices`：设置里列出来让用户解绑一台
    #[error("设备数量已达上限，先解绑一台不用的")]
    #[cfg(feature = "direct")]
    DeviceLimit(Vec<crate::license::Device>),
    /// 试用已结束：面板据 `kind` 在提示条上带“输入授权码”按钮
    #[error("试用已结束，挂新便签要 xPaste Pro")]
    LineExpired,
    /// 同一条内容已挂着，带已有便签的 id，序列化为 `id`：前端让那张便签轻摆一下
    #[error("已经挂着了")]
    LineDuplicate(u64),
    /// 截图、贴图、分割读写文件；消息给用户看（`io_text`），`io::Error` 的消息不含路径
    #[error("{}", io_text(.0))]
    Io(#[from] std::io::Error),
    /// 应用内更新失败（M28 规则 8）
    #[error("{0}")]
    #[cfg(feature = "direct")]
    Update(String),
}

/// 读写文件失败时给用户看的话：磁盘满、没有权限单独说，其余带上系统给的原因。
fn io_text(e: &std::io::Error) -> String {
    use std::io::ErrorKind as K;
    match e.kind() {
        K::StorageFull | K::QuotaExceeded => "磁盘空间不足，文件没能写进去".into(),
        K::PermissionDenied | K::ReadOnlyFilesystem => "没有权限写入这个位置".into(),
        _ => format!("读写文件失败：{e}"),
    }
}

impl AppError {
    // 保留原始日志和错误类型。仅在向商店前端发送消息时本地化。
    fn display_message(&self, english: bool) -> String {
        if !english {
            return self.to_string();
        }
        if let Self::Core(CoreError::InvalidSettings(message)) = self {
            if let Some(keys) = message.strip_prefix("自动展开关键词冲突：") {
                return format!("Conflicting snippet keywords: {keys}");
            }
            if message.starts_with("关键词“") {
                return "Another snippet already uses this keyword.".into();
            }
        }
        use std::io::ErrorKind as K;
        let shortcut = match self {
            Self::HotkeyTaken => Some("Open xPaste"),
            Self::ShotHotkeyTaken => Some("Screenshot"),
            Self::RecHotkeyTaken => Some("Screen Recording"),
            Self::TranslateHotkeyTaken => Some("Translate"),
            Self::LineHotkeyTaken => Some("Quick Notes"),
            Self::BeltHotkeyTaken => Some("Paste Queue"),
            Self::MixerHotkeyTaken => Some("Mixer"),
            Self::MemeHotkeyTaken => Some("Meme Maker"),
            Self::EditHotkeyTaken => Some("Edit Text in Images"),
            Self::PinsHotkeyTaken => Some("Floating Images"),
            Self::SnippetHotkeyTaken => Some("Snippets"),
            _ => None,
        };
        if let Some(name) = shortcut {
            return format!("Another app uses the {name} shortcut. Choose a different shortcut.");
        }
        match self {
            Self::FileMissing => "The original file was moved or deleted and cannot be pasted.",
            Self::ClipboardWrite => "Could not copy to the clipboard. Try again.",
            Self::TranslateConfig => "Configure translation in Settings first.",
            Self::TranslatePack { from, to, .. } => {
                return format!(
                    "Download the language packs for {from} and {to} to use system translation."
                );
            }
            Self::TranslateUnsupported { from, to } => {
                return format!("System translation does not support {from} → {to}.");
            }
            Self::TranslateOs => "System translation requires macOS 26 or later.",
            Self::Translate(msg) => match msg.as_str() {
                "翻译语言已更改，请重新翻译" => "The language changed. Translate again.",
                "请选择原文语言" => "Choose the source language.",
                "请选择不同的目标语言，可在设置中保存第二语言" => {
                    "Choose another target language. You can save a second language in Settings."
                }
                "系统翻译不支持这种语言" => {
                    "System translation does not support this language pair."
                }
                "旧译文的语言对不同或不完整，请重新翻译" => {
                    "The previous translation has a different or incomplete language pair. Translate again."
                }

                "原文已改动，请重新翻译" => {
                    "The original text changed. Translate it again."
                }
                "沙盒测试版仅支持系统翻译" => {
                    "Only system translation is available in this build."
                }
                _ => "Translation failed. Check your language settings and try again.",
            },
            Self::LineExpired => "Your trial has ended. Adding notes requires xPaste Pro.",
            Self::LineDuplicate(_) => "This item is already in Quick Notes.",
            Self::Line(msg) => match *msg {
                "这个版本不含晾衣绳" => "Quick Notes is unavailable in this version.",
                "绳子挂满了（12 张），先摘下几张" => {
                    "Quick Notes holds up to 12 notes. Remove a note first."
                }
                "内容太大，便签里放不下" => "This content is too large for a note.",
                "这张便签已经摘下了" => "This note was already removed.",
                "便签有变动，已刷新" => "The note changed and has been refreshed.",
                _ => "Could not save the note. Try again.",
            },
            Self::License(_) => "Could not verify xPaste Pro. Try Restore Purchases.",
            Self::Io(e) | Self::Core(CoreError::Io(e)) => match e.kind() {
                K::StorageFull | K::QuotaExceeded => {
                    "There is not enough disk space to save the file."
                }
                K::PermissionDenied | K::ReadOnlyFilesystem => {
                    "You do not have write access to this location. Choose another folder."
                }
                K::NotFound => "The file or folder could not be found.",
                _ => return format!("Could not read or write the file. {e}"),
            },
            Self::Core(CoreError::InvalidSettings(_)) => {
                "Check the values in Settings and try again."
            }
            Self::Core(_) => "Could not read or save the data. Try again.",
            Self::Invalid(msg) => match msg.as_str() {
                "记录不存在" => "This item no longer exists.",
                "截图已结束" => "The screenshot session ended.",
                "长截图已结束" => "The scrolling screenshot session ended.",
                "截图处理中断" => "Screenshot processing was interrupted.",
                "选区里没有识别到文字" => "No text was found in the selection.",
                "识别文字失败" => "Could not recognize the text.",
                "录屏失败" => "Screen recording failed.",
                "正在录屏" => "Screen recording is in progress.",
                "正在长截图或录屏" => "A scrolling screenshot or recording is in progress.",
                "录屏已停止" => "Screen recording stopped.",
                "录屏区域无效" => "Select a valid recording area.",
                "正在翻译" => "Translation is in progress.",
                "正在下载语言包" => "Language packs are downloading.",
                "没有可翻译的文字" | "这条记录不能翻译" => {
                    "There is no text to translate."
                }
                "目标语言不对" => "Select a valid target language.",
                "翻译已取消" => "Translation cancelled.",
                "选中的记录有的已被删除，请重新选择" => {
                    "Some items were deleted. Select the items again."
                }
                "只能打开 http/https 链接" => "Only HTTP and HTTPS links can be opened.",
                "至少选两条才能合并粘贴" => {
                    "Select at least two items to paste together."
                }
                "至少选两张图片才能拼接" => "Select at least two images to combine.",
                "图片已损坏，读不出内容" | "有图片已损坏，读不出内容" => {
                    "A damaged image could not be opened."
                }
                "粘贴的不是图片" => "The clipboard does not contain an image.",
                "片段不存在" => "This snippet no longer exists.",
                "这不是 xPaste 导出的片段文件" => {
                    "Choose a snippet file exported from xPaste."
                }
                "这不是 Alfred 导出的片段文件" => {
                    "Choose a snippet file exported from Alfred."
                }
                "没有找到本机的 Alfred" => "Alfred was not found on this Mac.",
                "透明度要在 20% 到 100% 之间" => "Set opacity between 20% and 100%.",
                "这张便签没有可打开的文件" => "There is no file to open on this note.",
                "没有可撤销的便签" => "There are no notes to restore.",
                _ if msg.is_ascii() => msg,
                _ => "Could not complete this action. Check your selection and try again.",
            },
            _ => return self.to_string(),
        }
        .to_owned()
    }

    // 消息本地化之前确定请求状态和错误控件。不要对外发送含用户输入的原始错误。
    fn reason(&self) -> Option<&'static str> {
        let m = match self {
            Self::Invalid(m) | Self::Core(CoreError::InvalidSettings(m)) => m.as_str(),
            _ => return None,
        };
        match m {
            "正在翻译" => Some("translating"),
            "已换用" => Some("superseded"),
            "正在下载语言包" => Some("downloadingPack"),
            "翻译已取消" => Some("translationCancelled"),
            _ => {
                let controls = [
                    ("截图快捷键", "shotHotkey"),
                    ("录屏快捷键", "recHotkey"),
                    ("翻译快捷键", "trHotkey"),
                    ("贴图快捷键", "pinsHotkey"),
                    ("便签快捷键", "lineHotkey"),
                    ("传送带快捷键", "beltHotkey"),
                    ("退回快捷键", "beltBackHotkey"),
                    ("搅拌机快捷键", "mixerHotkey"),
                    ("表情包快捷键", "memeHotkey"),
                    ("改字快捷键", "editHotkey"),
                    ("片段快捷键", "snippetHotkey"),
                ];
                if let Some((_, id)) = controls
                    .into_iter()
                    .find(|(prefix, _)| m.starts_with(prefix))
                {
                    return Some(id);
                }
                if m.starts_with("关键词") {
                    Some("kw")
                } else if m.contains("自动展开") {
                    Some("auto")
                } else if m.contains("名字") {
                    Some("name")
                } else if m.contains("内容") {
                    Some("text")
                } else {
                    None
                }
            }
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::FileMissing => "fileMissing",
            Self::ClipboardWrite => "clipboardWrite",
            Self::HotkeyTaken => "hotkeyTaken",
            Self::ShotHotkeyTaken => "shotHotkeyTaken",
            Self::RecHotkeyTaken => "recHotkeyTaken",
            Self::TranslateHotkeyTaken => "translateHotkeyTaken",
            Self::LineHotkeyTaken => "lineHotkeyTaken",
            Self::BeltHotkeyTaken => "beltHotkeyTaken",
            Self::MixerHotkeyTaken => "mixerHotkeyTaken",
            Self::MemeHotkeyTaken => "memeHotkeyTaken",
            Self::EditHotkeyTaken => "editHotkeyTaken",
            Self::PinsHotkeyTaken => "pinsHotkeyTaken",
            Self::SnippetHotkeyTaken => "snippetHotkeyTaken",
            Self::Invalid(_) => "invalid",
            Self::TranslateConfig => "translateConfig",
            Self::TranslatePack { .. } => "translatePack",
            Self::TranslateOs => "translateOs",
            Self::Translate(_) | Self::TranslateUnsupported { .. } => "translate",
            #[cfg(feature = "direct")]
            Self::Update(_) => "update",
            Self::Line(_) | Self::License(_) => "line",
            #[cfg(feature = "direct")]
            Self::DeviceLimit(_) => "deviceLimit",
            Self::LineExpired => "lineExpired",
            Self::LineDuplicate(_) => "duplicate",
            Self::Core(CoreError::InvalidSettings(_)) => "invalidSettings",
            Self::Core(_) | Self::Tauri(_) | Self::Opener(_) | Self::Io(_) => "internal",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("AppError", 4)?;
        s.serialize_field("kind", self.kind())?;
        if let Some(reason) = self.reason() {
            s.serialize_field("reason", reason)?;
        }
        s.serialize_field("message", &self.display_message(crate::locale::english()))?;
        if let Self::TranslatePack { from, to, .. } | Self::TranslateUnsupported { from, to } = self
        {
            use xpaste_platform::PackStatus;
            let state = if matches!(self, Self::TranslatePack { .. }) {
                PackStatus::Download
            } else {
                PackStatus::Unsupported
            };
            s.serialize_field(
                "pair",
                &crate::translate::TranslationPair::new(from, to, state),
            )?;
        }
        if let Self::TranslatePack { from, to, .. } = self {
            s.serialize_field("source", from)?;
            s.serialize_field("target", to)?;
        }
        if let Self::LineDuplicate(id) = self {
            s.serialize_field("id", id)?;
        }
        #[cfg(feature = "direct")]
        if let Self::DeviceLimit(devices) = self {
            s.serialize_field("devices", devices)?;
        }
        s.end()
    }
}

impl From<LineError> for AppError {
    fn from(e: LineError) -> Self {
        match e {
            LineError::Unavailable => Self::Line("这个版本不含晾衣绳"),
            LineError::Expired => Self::LineExpired,
            LineError::Full => Self::Line("绳子挂满了（12 张），先摘下几张"),
            LineError::Duplicate(id) => Self::LineDuplicate(id),
            LineError::TooLarge => Self::Line("内容太大，便签里放不下"),
            LineError::NotFound => Self::Line("这张便签已经摘下了"),
            LineError::Stale => Self::Line("便签有变动，已刷新"),
            // 只带 io 错误类型，不含路径
            LineError::Io(kind) => {
                log::warn!("便签保存失败：{kind}");
                Self::Line("便签保存失败，请重试")
            }
        }
    }
}

impl From<LicenseError> for AppError {
    fn from(e: LicenseError) -> Self {
        if let LicenseError::Io(kind) = &e {
            log::warn!("授权码保存失败：{kind}");
        }
        Self::License(e.message())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn english_errors_keep_types_and_permission_guidance() {
        for (error, kind, hint) in [
            (AppError::ShotHotkeyTaken, "shotHotkeyTaken", "Screenshot"),
            (AppError::LineHotkeyTaken, "lineHotkeyTaken", "Quick Notes"),
            (AppError::BeltHotkeyTaken, "beltHotkeyTaken", "Paste Queue"),
            (AppError::MemeHotkeyTaken, "memeHotkeyTaken", "Meme Maker"),
            (
                AppError::EditHotkeyTaken,
                "editHotkeyTaken",
                "Edit Text in Images",
            ),
            (
                AppError::PinsHotkeyTaken,
                "pinsHotkeyTaken",
                "Floating Images",
            ),
            (
                AppError::License("授权".into()),
                "line",
                "Restore Purchases",
            ),
            (AppError::LineDuplicate(3), "duplicate", "already"),
            (
                AppError::Io(std::io::ErrorKind::PermissionDenied.into()),
                "internal",
                "write access",
            ),
            (
                AppError::TranslatePack {
                    msg: "语言包".into(),
                    from: "en".into(),
                    to: "zh-Hans".into(),
                },
                "translatePack",
                "en and zh-Hans",
            ),
        ] {
            assert_eq!(error.kind(), kind);
            assert!(error.display_message(true).contains(hint));
            assert_eq!(error.display_message(false), error.to_string());
        }
    }

    #[test]
    fn serializes_as_kind_and_message() {
        assert_eq!(
            serde_json::to_value(AppError::FileMissing).unwrap(),
            json!({"kind": "fileMissing", "message": "原文件已移动或删除，无法粘贴"})
        );
        assert_eq!(
            serde_json::to_value(AppError::HotkeyTaken).unwrap()["kind"],
            "hotkeyTaken"
        );
        assert_eq!(
            serde_json::to_value(AppError::ShotHotkeyTaken).unwrap(),
            json!({"kind": "shotHotkeyTaken", "message": "截图快捷键已被其他应用占用，请换一个"})
        );
        assert_eq!(
            serde_json::to_value(AppError::RecHotkeyTaken).unwrap(),
            json!({"kind": "recHotkeyTaken", "message": "录屏快捷键已被其他应用占用，请换一个"})
        );
        assert_eq!(
            serde_json::to_value(AppError::TranslateHotkeyTaken).unwrap(),
            json!({"kind": "translateHotkeyTaken", "message": "翻译快捷键已被其他应用占用，请换一个"})
        );
        assert_eq!(
            serde_json::to_value(AppError::ClipboardWrite).unwrap()["message"],
            "写入剪切板失败，请重试"
        );
    }

    /// 磁盘满、没有权限等读写失败给用户看中文原因
    #[test]
    fn io_errors_have_user_facing_text() {
        use std::io::{Error, ErrorKind};
        let msg =
            |k| serde_json::to_value(AppError::from(Error::from(k))).unwrap()["message"].clone();
        assert_eq!(msg(ErrorKind::StorageFull), "磁盘空间不足，文件没能写进去");
        assert_eq!(msg(ErrorKind::PermissionDenied), "没有权限写入这个位置");
        assert!(
            msg(ErrorKind::NotFound)
                .as_str()
                .unwrap()
                .starts_with("读写文件失败：")
        );
    }

    /// 缺语言包带回源、目标语言代码，面板据此下载并重试（M26 规则 17）。
    #[test]
    fn translate_pack_serializes_languages() {
        let e = AppError::TranslatePack {
            msg: "系统翻译还没有English和简体中文的语言包".into(),
            from: "en".into(),
            to: "zh-Hans".into(),
        };
        assert_eq!(
            serde_json::to_value(e).unwrap(),
            json!({"kind": "translatePack", "message": "系统翻译还没有English和简体中文的语言包", "source": "en", "target": "zh-Hans","pair":{"source":"en","target":"zh-Hans","state":"download"}})
        );
        assert!(
            serde_json::to_value(AppError::TranslateOs)
                .unwrap()
                .get("source")
                .is_none()
        );
    }

    #[test]
    fn localized_errors_keep_control_codes() {
        for (msg, code) in [
            ("正在翻译", "translating"),
            ("已换用", "superseded"),
            ("正在下载语言包", "downloadingPack"),
            ("翻译已取消", "translationCancelled"),
            ("关键词与片段“自动展开”重名", "kw"),
        ] {
            let e = AppError::Invalid(msg.into());
            assert_ne!(e.display_message(true), msg);
            assert_eq!(serde_json::to_value(e).unwrap()["reason"], code);
        }
        let e = AppError::Core(CoreError::InvalidSettings(
            "退回快捷键不能与传送带快捷键相同".into(),
        ));
        assert_eq!(serde_json::to_value(e).unwrap()["reason"], "beltBackHotkey");
    }

    #[test]
    fn invalid_serializes_with_kind() {
        assert_eq!(
            serde_json::to_value(AppError::Invalid("x".into())).unwrap(),
            json!({"kind": "invalid", "message": "x"})
        );
    }

    #[test]
    fn core_invalid_settings_keeps_its_kind() {
        let e: AppError =
            xpaste_core::CoreError::InvalidSettings("至少需要包含 Mod 或 Alt".into()).into();
        assert_eq!(
            serde_json::to_value(e).unwrap(),
            json!({"kind": "invalidSettings", "message": "至少需要包含 Mod 或 Alt"})
        );
    }

    #[test]
    fn core_error_other_maps_to_internal() {
        let e: AppError = CoreError::Db(rusqlite::Error::QueryReturnedNoRows).into();
        let v = serde_json::to_value(e).unwrap();
        assert_eq!(v["kind"], "internal");
        assert!(!v["message"].as_str().unwrap().is_empty());
    }
}
