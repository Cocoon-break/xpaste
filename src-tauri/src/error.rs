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
    #[error("系统翻译需要 macOS 26，请在设置里改用 OpenAI 兼容接口")]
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
            Self::Translate(_) => "translate",
            Self::Update(_) => "update",
            Self::Line(_) | Self::License(_) => "line",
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
        s.serialize_field("message", &self.to_string())?;
        if let Self::TranslatePack { from, to, .. } = self {
            s.serialize_field("source", from)?;
            s.serialize_field("target", to)?;
        }
        if let Self::LineDuplicate(id) = self {
            s.serialize_field("id", id)?;
        }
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
            json!({"kind": "translatePack", "message": "系统翻译还没有English和简体中文的语言包", "source": "en", "target": "zh-Hans"})
        );
        assert!(
            serde_json::to_value(AppError::TranslateOs)
                .unwrap()
                .get("source")
                .is_none()
        );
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
