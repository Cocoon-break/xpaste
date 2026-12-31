use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Link,
    Code,
    Image,
    Video,
    File,
}

const KINDS: [(Kind, &str); 6] = [
    (Kind::Text, "text"),
    (Kind::Link, "link"),
    (Kind::Code, "code"),
    (Kind::Image, "image"),
    (Kind::Video, "video"),
    (Kind::File, "file"),
];

impl Kind {
    /// 与 serde 一致的小写名，用于入库。
    pub fn as_str(&self) -> &'static str {
        KINDS.iter().find(|(k, _)| k == self).map_or("", |(_, s)| s)
    }

    pub fn parse(s: &str) -> Option<Kind> {
        KINDS.iter().find(|(_, n)| *n == s).map(|(k, _)| *k)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// 面板样式（M27 规则 1）：完整面板，或只有搜索栏和列表的精简面板。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelStyle {
    #[default]
    Full,
    Compact,
}

/// 录屏清晰度（M24 规则 6）：高按屏幕实际像素，标准按逻辑尺寸，小文件在标准上再压低码率。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecQuality {
    High,
    #[default]
    Standard,
    Small,
}

/// 休息提醒的样式（M35 规则 5、6）：涨潮（默认）| 呼吸。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RestStyle {
    #[default]
    Tide,
    Breath,
}

/// 喝水提醒的样式（M35 规则 7、8）：芽（默认）| 水珠。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WaterStyle {
    #[default]
    Sprout,
    Drop,
}

/// 不能出现在日志与调试输出里的设置值（翻译的 API Key 与接口地址，5.2 第 3 条）：`{:?}` 只显示是否为空，
/// 序列化与普通字符串相同，读取当作 `String`。
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_empty() {
            "Secret(空)"
        } else {
            "Secret(..)"
        })
    }
}

impl std::ops::Deref for Secret {
    type Target = String;
    fn deref(&self) -> &String {
        &self.0
    }
}

impl From<&str> for Secret {
    fn from(s: &str) -> Self {
        Self(s.into())
    }
}

impl From<String> for Secret {
    fn from(s: String) -> Self {
        Self(s)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Tauri 快捷键格式
    pub hotkey: String,
    /// 7 | 30 | 90，None 表示永久
    pub retention_days: Option<u32>,
    /// 50..=5000，步长 50
    pub max_records: u32,
    pub ignored_apps: Vec<String>,
    pub skip_sensitive: bool,
    pub move_to_top: bool,
    pub launch_at_login: bool,
    /// 每天向 GitHub 查一次有没有新版本（M28）
    pub update_check: bool,
    pub appearance: Appearance,
    /// 逻辑像素
    pub panel_size: (f64, f64),
    pub panel_style: PanelStyle,
    /// 精简面板的尺寸，逻辑像素；与完整面板各自记住（M27 规则 2）
    pub compact_size: (f64, f64),
    pub last_filter: String,
    /// 复制频谱收起（只剩标题行）
    pub spectrum_collapsed: bool,
    /// 使用次数达到它即进入“常用”，2..=99
    pub frequent_min_uses: u32,
    /// 识别图片中的文字（本机离线）
    pub ocr_enabled: bool,
    /// 为已有图片补识别
    pub ocr_backfill: bool,
    /// 复制文件时把文本类文件的内容读进搜索文本（每条最多 64 KB）；默认关：大库里的大段文本多半来自它
    pub search_file_text: bool,
    /// 截图全局快捷键；空字符串表示不启用
    pub shot_hotkey: String,
    /// 截图保存文件夹；空字符串表示平台默认（图片/xPaste）
    pub shot_dir: String,
    /// 保存截图时同时复制到剪切板
    pub shot_save_copy: bool,
    /// 长截图按 L 直接自动滚动（M23 规则 13）；默认关：自动滚动不知道用户想停在哪，关着时手动滚、按空格才自动滚
    pub long_auto_scroll: bool,
    /// 录屏全局快捷键；空字符串表示不启用（M24）
    pub rec_hotkey: String,
    /// 录屏保存文件夹；空字符串表示平台默认（影片/xPaste）
    pub rec_dir: String,
    /// 录制系统声音
    pub rec_system_audio: bool,
    /// 录制麦克风
    pub rec_microphone: bool,
    /// 录完把视频文件复制到剪切板
    pub rec_copy: bool,
    /// 录屏清晰度（M24 规则 6）
    pub rec_quality: RecQuality,
    /// 录屏帧率，30 | 60（M24 规则 6）
    pub rec_fps: u32,
    /// 翻译引擎：`""`（还没选，由应用层按平台决定）| `"system"` | `"openai"`（M26 规则 6）
    pub translate_engine: String,
    /// OpenAI 兼容接口的 Base URL
    pub translate_base_url: Secret,
    pub translate_api_key: Secret,
    pub translate_model: String,
    /// 目标语言代码，见 `translate::Lang`
    pub translate_lang: String,
    pub translate_primary: String,
    pub translate_secondary: Option<String>,
    pub ocr_language: String,
    pub pinyin_mode: String,
    pub search_match_case: bool,
    pub search_fold_accents: bool,
    pub expansion_match_case: bool,
    pub snippet_date_format: String,
    /// 划词翻译全局快捷键；空字符串表示不启用（M15、M26 规则 18）
    pub translate_hotkey: String,
    /// 把最近复制或面板选中的记录挂上晾衣绳的全局快捷键；空字符串表示不启用
    pub line_hotkey: String,
    /// 晾衣绳的样式（绳子、粗细、夹子、纸张、边缘）
    #[serde(deserialize_with = "tolerant_line_style")]
    pub line_style: LineStyle,
    /// 晾衣绳总开关；关掉后不检测边缘、便签快捷键不注册、提醒不触发，挂着的便签与提醒都留着
    pub line_enabled: bool,
    /// 晾衣绳挂在屏幕哪一侧
    #[serde(deserialize_with = "tolerant_line_side")]
    pub line_side: LineSide,
    /// 一直显示晾衣绳：总开关开着时绳子和便签一直留在屏幕上，空白处点击穿透
    pub line_pinned: bool,
    /// 晾衣绳碰边出现的快慢
    #[serde(deserialize_with = "tolerant_default")]
    pub line_appear: Pace,
    /// 晾衣绳离开后收起的快慢
    #[serde(deserialize_with = "tolerant_default")]
    pub line_leave: Pace,
    /// 传送带总开关；关掉并保存后带子清空、收起，传送带快捷键不注册
    pub belt_enabled: bool,
    /// 开启方式为自动：带子没开时 30 秒内复制满 3 次，带子从底边探出一截，问要不要按顺序贴（否则只用快捷键或面板打开）
    pub belt_auto: bool,
    /// 打开或关闭传送带的全局快捷键（面板开着时放上选中的）；空字符串表示不启用
    pub belt_hotkey: String,
    /// 退回上一条的全局快捷键；空字符串表示不启用
    pub belt_back_hotkey: String,
    /// 搅拌机总开关；关掉后搅拌机快捷键不注册
    pub mixer_enabled: bool,
    /// 打开或关闭搅拌机的全局快捷键；空字符串表示不启用
    pub mixer_hotkey: String,
    /// 配方列表；空表示还没存过，运行时补齐自带配方。解析不了的项逐个丢掉
    #[serde(deserialize_with = "tolerant_recipes")]
    pub mixer_recipes: Vec<Recipe>,
    /// 表情包制作总开关；关掉后表情包快捷键不注册、托盘入口不显示
    pub meme_enabled: bool,
    /// 打开表情包制作窗口的全局快捷键；空字符串表示不启用
    pub meme_hotkey: String,
    /// 改字（Pro）总开关；关掉后改字快捷键不注册，数据保留
    pub edit_enabled: bool,
    /// 打开改字窗口的全局快捷键；空字符串表示不启用
    pub edit_hotkey: String,
    /// 怎么改：local（先在本机改）| ai（直接用 AI）
    pub edit_mode: String,
    /// 生图服务商：预设键名（openai | gemini | ark | qwen）或 custom；只影响设置页的显示，请求只看格式、地址和模型 ID
    pub meme_image_provider: String,
    /// 生图接口格式：openai | ark | gemini
    pub meme_image_format: String,
    pub meme_image_base_url: Secret,
    pub meme_image_api_key: Secret,
    pub meme_image_model: String,
    /// 风格库“一次用过的”与“自定义的”，整理规则在应用层（Pro）
    pub meme_styles_used: Vec<String>,
    pub meme_styles_custom: Vec<String>,
    /// 制作窗口上次用的风格（内置键名或自定义文字）、文字样式、文字位置、“更多调整”是否展开
    pub meme_last_style: String,
    pub meme_last_text_style: String,
    pub meme_last_text_pos: String,
    pub meme_more_open: bool,
    /// 隐藏 / 显示全部贴图的全局快捷键；空字符串表示不启用，默认不设（M23 规则 9、M15）
    pub pins_hotkey: String,
    /// 退出时保存屏幕上的贴图、下次启动恢复，默认开（M23 规则 9、M15）
    pub restore_pins: bool,
    /// 打开面板并切到“片段”的全局快捷键；空字符串表示不启用，默认不设（M25 规则 13）。免费功能，不受 Pro 影响
    pub snippet_hotkey: String,
    /// 允许自动展开片段关键词的总开关，默认关（M25 规则 14）
    pub auto_expand: bool,
    /// 健康管家总开关，默认关（M35 规则 1）
    pub health_enabled: bool,
    /// 休息提醒开关，默认开（M35 规则 1）
    pub health_rest: bool,
    /// 休息间隔分钟，30 | 45 | 60 | 90 | 120（M35 规则 4）
    pub health_rest_min: u32,
    /// 离开多久算休息过，分钟，3 | 5 | 10（M35 规则 2）
    pub health_away_min: u32,
    /// 休息提醒样式（M35 规则 5、6）
    #[serde(deserialize_with = "tolerant_default")]
    pub health_rest_style: RestStyle,
    /// 喝水提醒开关，默认开（M35 规则 1）
    pub health_water: bool,
    /// 喝水间隔分钟，30 | 45 | 60 | 90（M35 规则 4）
    pub health_water_min: u32,
    /// 喝水提醒样式（M35 规则 7、8）
    #[serde(deserialize_with = "tolerant_default")]
    pub health_water_style: WaterStyle,
    /// 提醒出来后没人理多久自动收起，分钟，1 | 3 | 5 | 10，默认 3（M35 规则 4）
    pub health_linger_min: u32,
}

/// 搅拌机的配方：名字、提示词、是否在杯口显示；`builtin` 是自带配方的键名，自定义的为空
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub name: String,
    pub prompt: String,
    pub show: bool,
    pub builtin: Option<String>,
}

// 提示词是用户写的，不能进日志：手写 Debug，不打印内容
impl fmt::Debug for Recipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Recipe(..)")
    }
}

/// 数组里解析不了的项逐个丢掉；整段不是数组时为空
fn tolerant_recipes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Recipe>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(match v {
        serde_json::Value::Array(a) => a
            .into_iter()
            .filter_map(|x| serde_json::from_value(x).ok())
            .collect(),
        _ => Vec::new(),
    })
}

/// 晾衣绳挂的位置
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineSide {
    #[default]
    Top,
    Left,
    Right,
}

/// 晾衣绳出现、收起的快慢档
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Fast,
    #[default]
    Normal,
    Slow,
}

/// 未知值或类型不对只让这一项退回默认，不连累其他设置
fn tolerant_default<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(
    d: D,
) -> Result<T, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

/// 未知值或类型不对（如 `lineSide: "bottom"`）只让这一项退回顶部，不连累其他设置
fn tolerant_line_side<'de, D: serde::Deserializer<'de>>(d: D) -> Result<LineSide, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

impl Settings {
    /// 实际该注册的传送带快捷键：总开关关着时为空串（不注册）
    pub fn effective_belt_hotkey(&self) -> &str {
        if self.belt_enabled {
            &self.belt_hotkey
        } else {
            ""
        }
    }

    /// 实际该注册的搅拌机快捷键：总开关关着时为空串（不注册）
    pub fn effective_mixer_hotkey(&self) -> &str {
        if self.mixer_enabled {
            &self.mixer_hotkey
        } else {
            ""
        }
    }

    /// 记住制作窗口的选择：风格不校验（自定义风格是任意文字），只截到 44 字（“自定义：”4 字加最多 40 字的描述）；样式、位置不认识的按默认存
    pub fn set_meme_prefs(&mut self, style: &str, ts: &str, pos: &str, more: bool) {
        let style: String = style.trim().chars().take(44).collect();
        self.meme_last_style = if style.is_empty() { "q".into() } else { style };
        self.meme_last_text_style = match ts {
            "color" | "bubble" => ts,
            _ => "stroke",
        }
        .into();
        self.meme_last_text_pos = match pos {
            "top" | "mid" => pos,
            _ => "bottom",
        }
        .into();
        self.meme_more_open = more;
    }

    /// 实际该注册的表情包快捷键：总开关关着时为空串（不注册）
    pub fn effective_meme_hotkey(&self) -> &str {
        if self.meme_enabled {
            &self.meme_hotkey
        } else {
            ""
        }
    }

    /// 实际该注册的改字快捷键：总开关关着时为空串（不注册）
    pub fn effective_edit_hotkey(&self) -> &str {
        if self.edit_enabled {
            &self.edit_hotkey
        } else {
            ""
        }
    }

    /// 实际该注册的便签快捷键：总开关关着时为空串（不注册）
    pub fn effective_line_hotkey(&self) -> &str {
        if self.line_enabled {
            &self.line_hotkey
        } else {
            ""
        }
    }
}

/// 晾衣绳样式，各项存选项键；不认识的键由前端按默认处理
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LineStyle {
    pub rope: String,
    pub thick: String,
    pub peg: String,
    pub paper: String,
    pub edge: String,
}

impl Default for LineStyle {
    fn default() -> Self {
        Self {
            rope: "jute".into(),
            thick: "mid".into(),
            peg: "plastic".into(),
            paper: "parch".into(),
            edge: "auto".into(),
        }
    }
}

/// 类型坏了（如 `lineStyle: 42`）只让这一项退回默认，不连累其他设置
fn tolerant_line_style<'de, D: serde::Deserializer<'de>>(d: D) -> Result<LineStyle, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

impl Default for Settings {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        let ignored_apps = vec!["1Password".into(), "钥匙串访问".into()];
        #[cfg(windows)]
        let ignored_apps = vec!["1Password".into(), "KeePass".into(), "Bitwarden".into()];
        #[cfg(not(any(target_os = "macos", windows)))]
        let ignored_apps = Vec::new();

        Self {
            hotkey: "CommandOrControl+Shift+V".into(),
            retention_days: Some(30),
            max_records: 500,
            ignored_apps,
            skip_sensitive: true,
            move_to_top: true,
            launch_at_login: true,
            update_check: true,
            appearance: Appearance::Dark,
            panel_size: (960.0, 640.0),
            panel_style: PanelStyle::Full,
            compact_size: (400.0, 520.0),
            last_filter: "all".into(),
            spectrum_collapsed: false,
            frequent_min_uses: 3,
            ocr_enabled: true,
            ocr_backfill: true,
            search_file_text: false,
            shot_hotkey: "Alt+Shift+A".into(),
            shot_dir: String::new(),
            shot_save_copy: true,
            long_auto_scroll: false,
            rec_hotkey: "Alt+Shift+R".into(),
            rec_dir: String::new(),
            rec_system_audio: false,
            rec_microphone: false,
            rec_copy: true,
            rec_quality: RecQuality::Standard,
            rec_fps: 30,
            translate_engine: String::new(),
            translate_base_url: "https://api.openai.com/v1".into(),
            translate_api_key: Secret::default(),
            translate_model: String::new(),
            translate_lang: "zh-Hans".into(),
            translate_primary: "system".into(),
            translate_secondary: None,
            ocr_language: "auto".into(),
            pinyin_mode: "auto".into(),
            search_match_case: false,
            search_fold_accents: false,
            expansion_match_case: true,
            snippet_date_format: "iso".into(),
            translate_hotkey: "Alt+Shift+T".into(),
            line_hotkey: "Alt+Shift+N".into(),
            line_style: LineStyle::default(),
            line_enabled: true,
            line_side: LineSide::Top,
            line_pinned: false,
            line_appear: Pace::Normal,
            line_leave: Pace::Normal,
            belt_enabled: true,
            belt_auto: false,
            belt_hotkey: "Alt+Shift+B".into(),
            belt_back_hotkey: "Alt+Shift+Z".into(),
            mixer_enabled: true,
            mixer_hotkey: "Alt+Shift+M".into(),
            mixer_recipes: Vec::new(),
            meme_enabled: true,
            meme_hotkey: "Alt+Shift+E".into(),
            edit_enabled: true,
            edit_hotkey: "Alt+Shift+G".into(),
            edit_mode: "local".into(),
            meme_image_provider: "openai".into(),
            meme_image_format: "openai".into(),
            meme_image_base_url: "https://api.openai.com/v1".into(),
            meme_image_api_key: Secret::default(),
            meme_image_model: "gpt-image-2".into(),
            meme_styles_used: Vec::new(),
            meme_styles_custom: Vec::new(),
            meme_last_style: "q".into(),
            meme_last_text_style: "stroke".into(),
            meme_last_text_pos: "bottom".into(),
            meme_more_open: false,
            pins_hotkey: String::new(),
            restore_pins: true,
            snippet_hotkey: String::new(),
            auto_expand: false,
            health_enabled: false,
            health_rest: true,
            health_rest_min: 60,
            health_away_min: 5,
            health_rest_style: RestStyle::default(),
            health_water: true,
            health_water_min: 45,
            health_water_style: WaterStyle::default(),
            health_linger_min: 3,
        }
    }
}

const MODIFIERS: [&str; 12] = [
    "commandorcontrol",
    "cmdorctrl",
    "cmdorcontrol",
    "commandorctrl",
    "cmd",
    "command",
    "control",
    "ctrl",
    "alt",
    "option",
    "super",
    "meta",
];

/// 片段快捷键可以设成连按两下的修饰键（M25 规则 13）。macOS 的 Option 记作 Alt；Windows 没有 Command。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapMod {
    Alt,
    Command,
    Control,
    Shift,
}

/// `Double+Alt` / `Double+Command` / `Double+Control` / `Double+Shift`（不分大小写）是连按两下哪个修饰键；
/// 别的形式返回 None。这种形式不交给全局快捷键插件，也不和任何组合键冲突（M25 规则 13）。
pub fn double_tap(s: &str) -> Option<TapMod> {
    let (d, m) = s.split_once('+')?;
    if !d.trim().eq_ignore_ascii_case("double") {
        return None;
    }
    match m.trim().to_ascii_lowercase().as_str() {
        "alt" => Some(TapMod::Alt),
        "command" => Some(TapMod::Command),
        "control" => Some(TapMod::Control),
        "shift" => Some(TapMod::Shift),
        _ => None,
    }
}

fn has_modifier(s: &str) -> bool {
    s.split('+')
        .any(|part| MODIFIERS.contains(&part.trim().to_lowercase().as_str()))
}

/// 按 `+` 切分、trim、小写、修饰键别名归一、排序去重，用来比较两个快捷键是否是同一组合（M15）。
fn hotkey_key(s: &str) -> Vec<String> {
    hotkey_key_on(s, cfg!(target_os = "macos"))
}

/// 别名同全局快捷键插件的解析：`CommandOrControl` 在 macOS 上是 ⌘，在 Windows 上是 Ctrl。
fn hotkey_key_on(s: &str, mac: bool) -> Vec<String> {
    let mut parts: Vec<String> = s
        .split('+')
        .map(|p| {
            let p = p.trim().to_lowercase();
            match p.as_str() {
                "commandorcontrol" | "cmdorctrl" | "cmdorcontrol" | "commandorctrl" if mac => {
                    "super".into()
                }
                "commandorcontrol" | "cmdorctrl" | "cmdorcontrol" | "commandorctrl" => {
                    "control".into()
                }
                "cmd" | "command" | "super" | "meta" => "super".into(),
                "ctrl" | "control" => "control".into(),
                "option" | "alt" => "alt".into(),
                _ => p,
            }
        })
        .collect();
    parts.sort();
    parts.dedup();
    parts
}

impl Settings {
    /// 逐项读出已保存的设置（M15）：某一项读不出（类型不对、降级后遇到新版本加的取值）或使读出的设置
    /// 通不过校验时，只把这一项回落到默认值，其余保留；返回设置与回落了的字段名。整段不是 JSON 对象时报错。
    /// ponytail: 每项都整份反序列化加校验一次，字段数平方级，几十项无所谓
    pub fn from_json_lenient(raw: &str) -> Result<(Self, Vec<String>), serde_json::Error> {
        use serde_json::{Map, Value};
        let stored: Map<String, Value> = serde_json::from_str(raw)?;
        let Value::Object(mut merged) = serde_json::to_value(Self::default())? else {
            unreachable!("Settings 序列化为对象");
        };
        let usable = |m: &Map<String, Value>| {
            serde_json::from_value::<Self>(Value::Object(m.clone())).is_ok_and(|mut s| {
                s.disable_clashing_hotkeys();
                s.validate().is_ok()
            })
        };
        let mut dropped = Vec::new();
        let old_translation =
            !stored.contains_key("translatePrimary") && !stored.contains_key("translateSecondary");
        let old_pinyin = !stored.contains_key("pinyinMode");
        for (k, v) in stored {
            // 新版本才有的字段：旧版不认识，照旧忽略
            let Some(old) = merged.insert(k.clone(), v) else {
                merged.remove(&k);
                continue;
            };
            if !usable(&merged) {
                merged.insert(k.clone(), old);
                dropped.push(k);
            }
        }
        let mut s: Self = serde_json::from_value(Value::Object(merged))?;
        if old_translation {
            s.translate_primary.clone_from(&s.translate_lang);
            s.translate_secondary = Some(
                if s.translate_lang == "en" {
                    "zh-Hans"
                } else {
                    "en"
                }
                .into(),
            );
        }
        if old_pinyin {
            s.pinyin_mode = "on".into();
        }
        s.disable_clashing_hotkeys();
        Ok((s, dropped))
    }

    /// 截图、录屏快捷键与别的快捷键是同一组合时停用它（M15、M24）：升级前把唤起设成了 `Alt+Shift+A`
    /// 或 `Alt+Shift+R` 的用户读出时会撞上新功能的默认值，不处理的话整份设置校验不过、回落到默认值。
    pub fn disable_clashing_hotkeys(&mut self) {
        if !self.shot_hotkey.is_empty() && hotkey_key(&self.shot_hotkey) == hotkey_key(&self.hotkey)
        {
            self.shot_hotkey.clear();
        }
        if !self.rec_hotkey.is_empty() {
            let rec = hotkey_key(&self.rec_hotkey);
            if rec == hotkey_key(&self.hotkey)
                || (!self.shot_hotkey.is_empty() && rec == hotkey_key(&self.shot_hotkey))
            {
                self.rec_hotkey.clear();
            }
        }
        // 翻译快捷键同理（M15）：升级前唤起、截图、录屏已用了 Alt+Shift+T 的，读出为不启用
        if self.translate_hotkey_clash().is_some() {
            self.translate_hotkey.clear();
        }
        if self.pins_hotkey_clash().is_some() {
            self.pins_hotkey.clear();
        }
        // 便签快捷键同理：升级前别的快捷键已用了 Alt+Shift+N 的，读出为不启用
        self.yield_line_hotkey();
        self.yield_belt_hotkeys();
        self.yield_mixer_hotkey();
        self.yield_meme_hotkey();
        self.yield_edit_hotkey();
        self.yield_snippet_hotkey();
    }

    /// 便签快捷键与别的快捷键冲突时停用它（读出设置时用；不含晾衣绳的版本保存设置时也用，用户看不到这一项）。
    pub fn yield_line_hotkey(&mut self) {
        if self.line_hotkey_clash().is_some() {
            self.line_hotkey.clear();
        }
    }

    /// 传送带的两个快捷键与别的快捷键（含便签、彼此）冲突时停用冲突的那个（读出设置时用）。
    pub fn yield_belt_hotkeys(&mut self) {
        if self.belt_hotkey_clash(&self.belt_hotkey, false).is_some() {
            self.belt_hotkey.clear();
        }
        if self
            .belt_hotkey_clash(&self.belt_back_hotkey, true)
            .is_some()
        {
            self.belt_back_hotkey.clear();
        }
    }

    /// 搅拌机快捷键与别的快捷键冲突时停用它（读出设置时用）。
    pub fn yield_mixer_hotkey(&mut self) {
        if self.mixer_hotkey_clash().is_some() {
            self.mixer_hotkey.clear();
        }
    }

    /// 表情包快捷键与别的快捷键冲突时停用它（读出设置时用）。
    pub fn yield_meme_hotkey(&mut self) {
        if self.meme_hotkey_clash().is_some() {
            self.meme_hotkey.clear();
        }
    }

    /// 改字快捷键与别的快捷键冲突时停用它（读出设置时用）。
    pub fn yield_edit_hotkey(&mut self) {
        if self.edit_hotkey_clash().is_some() {
            self.edit_hotkey.clear();
        }
    }

    /// 片段快捷键与别的快捷键冲突时停用它（读出设置时用）。
    pub fn yield_snippet_hotkey(&mut self) {
        if self.snippet_hotkey_clash().is_some() {
            self.snippet_hotkey.clear();
        }
    }

    /// 片段快捷键与哪个快捷键是同一组合（链尾，比前面全部）；Pro 的几个也反过来比片段，Pro 不可用时它们先让位（`commit_settings`）。录屏只在 macOS 上比。
    fn snippet_hotkey_clash(&self) -> Option<&'static str> {
        if self.snippet_hotkey.is_empty() {
            return None;
        }
        let key = hotkey_key(&self.snippet_hotkey);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
            ("翻译", self.translate_hotkey.as_str()),
            ("贴图", self.pins_hotkey.as_str()),
            ("便签", self.line_hotkey.as_str()),
            ("传送带", self.belt_hotkey.as_str()),
            ("退回", self.belt_back_hotkey.as_str()),
            ("搅拌机", self.mixer_hotkey.as_str()),
            ("表情包", self.meme_hotkey.as_str()),
            ("改字", self.edit_hotkey.as_str()),
        ]
        .into_iter()
        .find(|(_, c)| !c.is_empty() && hotkey_key(c) == key)
        .map(|(name, _)| name)
    }

    /// 改字快捷键与哪个快捷键是同一组合（含表情包、片段）；录屏只在 macOS 上比。
    fn edit_hotkey_clash(&self) -> Option<&'static str> {
        if self.edit_hotkey.is_empty() {
            return None;
        }
        let key = hotkey_key(&self.edit_hotkey);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
            ("翻译", self.translate_hotkey.as_str()),
            ("贴图", self.pins_hotkey.as_str()),
            ("便签", self.line_hotkey.as_str()),
            ("传送带", self.belt_hotkey.as_str()),
            ("退回", self.belt_back_hotkey.as_str()),
            ("搅拌机", self.mixer_hotkey.as_str()),
            ("表情包", self.meme_hotkey.as_str()),
            ("片段", self.snippet_hotkey.as_str()),
        ]
        .into_iter()
        .find(|(_, c)| !c.is_empty() && hotkey_key(c) == key)
        .map(|(name, _)| name)
    }

    /// 表情包快捷键与哪个快捷键是同一组合（含搅拌机、片段）；录屏只在 macOS 上比。
    fn meme_hotkey_clash(&self) -> Option<&'static str> {
        if self.meme_hotkey.is_empty() {
            return None;
        }
        let key = hotkey_key(&self.meme_hotkey);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
            ("翻译", self.translate_hotkey.as_str()),
            ("贴图", self.pins_hotkey.as_str()),
            ("便签", self.line_hotkey.as_str()),
            ("传送带", self.belt_hotkey.as_str()),
            ("退回", self.belt_back_hotkey.as_str()),
            ("搅拌机", self.mixer_hotkey.as_str()),
            ("片段", self.snippet_hotkey.as_str()),
        ]
        .into_iter()
        .find(|(_, c)| !c.is_empty() && hotkey_key(c) == key)
        .map(|(name, _)| name)
    }

    /// 搅拌机快捷键与哪个快捷键是同一组合（含传送带的两个、片段）；录屏只在 macOS 上比。
    fn mixer_hotkey_clash(&self) -> Option<&'static str> {
        if self.mixer_hotkey.is_empty() {
            return None;
        }
        let key = hotkey_key(&self.mixer_hotkey);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
            ("翻译", self.translate_hotkey.as_str()),
            ("贴图", self.pins_hotkey.as_str()),
            ("便签", self.line_hotkey.as_str()),
            ("传送带", self.belt_hotkey.as_str()),
            ("退回", self.belt_back_hotkey.as_str()),
            ("片段", self.snippet_hotkey.as_str()),
        ]
        .into_iter()
        .find(|(_, c)| !c.is_empty() && hotkey_key(c) == key)
        .map(|(name, _)| name)
    }

    /// 传送带的某个快捷键与哪个快捷键是同一组合（含片段）；`back` 为退回键时还要比放上键，放上键不比退回键（让退回键先让出）。
    fn belt_hotkey_clash(&self, k: &str, back: bool) -> Option<&'static str> {
        if k.is_empty() {
            return None;
        }
        let key = hotkey_key(k);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
            ("翻译", self.translate_hotkey.as_str()),
            ("贴图", self.pins_hotkey.as_str()),
            ("便签", self.line_hotkey.as_str()),
            ("传送带", if back { self.belt_hotkey.as_str() } else { "" }),
            ("片段", self.snippet_hotkey.as_str()),
        ]
        .into_iter()
        .find(|(_, c)| !c.is_empty() && hotkey_key(c) == key)
        .map(|(name, _)| name)
    }

    /// 贴图快捷键与哪个快捷键是同一组合（按唤起、截图、录屏、翻译的顺序）；录屏只在 macOS 上比。
    fn pins_hotkey_clash(&self) -> Option<&'static str> {
        if self.pins_hotkey.is_empty() {
            return None;
        }
        let key = hotkey_key(&self.pins_hotkey);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
            ("翻译", self.translate_hotkey.as_str()),
        ]
        .into_iter()
        .find(|(_, c)| !c.is_empty() && hotkey_key(c) == key)
        .map(|(name, _)| name)
    }

    /// 便签快捷键与哪个快捷键是同一组合（按唤起、截图、录屏、翻译、贴图、片段的顺序）；录屏只在 macOS 上比。
    fn line_hotkey_clash(&self) -> Option<&'static str> {
        if self.line_hotkey.is_empty() {
            return None;
        }
        let key = hotkey_key(&self.line_hotkey);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
            ("翻译", self.translate_hotkey.as_str()),
            ("贴图", self.pins_hotkey.as_str()),
            ("片段", self.snippet_hotkey.as_str()),
        ]
        .into_iter()
        .find(|(_, k)| !k.is_empty() && hotkey_key(k) == key)
        .map(|(name, _)| name)
    }

    /// 翻译快捷键与哪个快捷键是同一组合（按唤起、截图、录屏的顺序）；录屏只在 macOS 上比（M24：别处不注册录屏快捷键）。
    fn translate_hotkey_clash(&self) -> Option<&'static str> {
        if self.translate_hotkey.is_empty() {
            return None;
        }
        let tr = hotkey_key(&self.translate_hotkey);
        [
            ("唤起", self.hotkey.as_str()),
            ("截图", self.shot_hotkey.as_str()),
            (
                "录屏",
                if cfg!(target_os = "macos") {
                    self.rec_hotkey.as_str()
                } else {
                    ""
                },
            ),
        ]
        .into_iter()
        .find(|(_, k)| !k.is_empty() && hotkey_key(k) == tr)
        .map(|(name, _)| name)
    }

    /// 翻译的三个文本字段去首尾空白，Base URL 再去掉末尾的 `/`（M26 规则 6）；保存设置时在 `validate` 之前调用。
    pub fn normalize(&mut self) {
        for f in [
            &mut self.translate_base_url.0,
            &mut self.translate_api_key.0,
            &mut self.translate_model,
        ] {
            *f = f.trim().to_owned();
        }
        self.translate_base_url = self.translate_base_url.trim_end_matches('/').into();
        for f in [
            &mut self.meme_image_base_url.0,
            &mut self.meme_image_api_key.0,
            &mut self.meme_image_model,
        ] {
            *f = f.trim().to_owned();
        }
        self.meme_image_base_url = self.meme_image_base_url.trim_end_matches('/').into();
    }

    /// 按顺序检查，返回第一条不满足的规则。
    pub fn validate(&self) -> Result<(), CoreError> {
        let fail = |m: &str| Err(CoreError::InvalidSettings(m.into()));

        if !has_modifier(&self.hotkey) {
            return fail("至少需要包含 Mod 或 Alt");
        }
        if !self.shot_hotkey.is_empty() {
            if !has_modifier(&self.shot_hotkey) {
                return fail("截图快捷键至少需要包含 Mod 或 Alt");
            }
            if hotkey_key(&self.shot_hotkey) == hotkey_key(&self.hotkey) {
                return fail("截图快捷键不能与唤起快捷键相同");
            }
        }
        // 录屏只在 macOS 上做（M24）：别处不注册录屏快捷键、设置里也没有这一行，不校验，免得占住用户看不到的组合
        if cfg!(target_os = "macos") && !self.rec_hotkey.is_empty() {
            if !has_modifier(&self.rec_hotkey) {
                return fail("录屏快捷键至少需要包含 Mod 或 Alt");
            }
            let rec = hotkey_key(&self.rec_hotkey);
            if rec == hotkey_key(&self.hotkey) {
                return fail("录屏快捷键不能与唤起快捷键相同");
            }
            if !self.shot_hotkey.is_empty() && rec == hotkey_key(&self.shot_hotkey) {
                return fail("录屏快捷键不能与截图快捷键相同");
            }
        }
        if !self.translate_hotkey.is_empty() && !has_modifier(&self.translate_hotkey) {
            return fail("翻译快捷键至少需要包含 Mod 或 Alt");
        }
        if let Some(name) = self.translate_hotkey_clash() {
            return fail(&format!("翻译快捷键不能与{name}快捷键相同"));
        }
        if !self.pins_hotkey.is_empty() && !has_modifier(&self.pins_hotkey) {
            return fail("贴图快捷键至少需要包含 Mod 或 Alt");
        }
        if let Some(name) = self.pins_hotkey_clash() {
            return fail(&format!("贴图快捷键不能与{name}快捷键相同"));
        }
        if !self.line_hotkey.is_empty() && !has_modifier(&self.line_hotkey) {
            return fail("便签快捷键至少需要包含 Mod 或 Alt");
        }
        if let Some(name) = self.line_hotkey_clash() {
            return fail(&format!("便签快捷键不能与{name}快捷键相同"));
        }
        for (label, k, back) in [
            ("传送带", &self.belt_hotkey, false),
            ("退回", &self.belt_back_hotkey, true),
        ] {
            if !k.is_empty() && !has_modifier(k) {
                return fail(&format!("{label}快捷键至少需要包含 Mod 或 Alt"));
            }
            if let Some(name) = self.belt_hotkey_clash(k, back) {
                return fail(&format!("{label}快捷键不能与{name}快捷键相同"));
            }
        }
        if !self.mixer_hotkey.is_empty() && !has_modifier(&self.mixer_hotkey) {
            return fail("搅拌机快捷键至少需要包含 Mod 或 Alt");
        }
        if let Some(name) = self.mixer_hotkey_clash() {
            return fail(&format!("搅拌机快捷键不能与{name}快捷键相同"));
        }
        if !self.meme_hotkey.is_empty() && !has_modifier(&self.meme_hotkey) {
            return fail("表情包快捷键至少需要包含 Mod 或 Alt");
        }
        if let Some(name) = self.meme_hotkey_clash() {
            return fail(&format!("表情包快捷键不能与{name}快捷键相同"));
        }
        if !self.edit_hotkey.is_empty() && !has_modifier(&self.edit_hotkey) {
            return fail("改字快捷键至少需要包含 Mod 或 Alt");
        }
        if let Some(name) = self.edit_hotkey_clash() {
            return fail(&format!("改字快捷键不能与{name}快捷键相同"));
        }
        if !self.snippet_hotkey.is_empty()
            && double_tap(&self.snippet_hotkey).is_none()
            && !has_modifier(&self.snippet_hotkey)
        {
            return fail("片段快捷键至少需要包含 Mod 或 Alt");
        }
        if let Some(name) = self.snippet_hotkey_clash() {
            return fail(&format!("片段快捷键不能与{name}快捷键相同"));
        }
        if !matches!(self.edit_mode.as_str(), "local" | "ai") {
            return fail("改字方式只能是先在本机改或直接用 AI");
        }
        let url = self.meme_image_base_url.to_ascii_lowercase();
        if !url.is_empty() && !url.starts_with("http://") && !url.starts_with("https://") {
            return fail("请输入 http:// 或 https:// 开头的地址");
        }
        if !matches!(self.meme_image_format.as_str(), "openai" | "ark" | "gemini") {
            return fail("生图接口格式只能是 OpenAI 兼容、火山方舟或 Gemini");
        }
        if !matches!(self.translate_engine.as_str(), "" | "system" | "openai") {
            return fail("翻译引擎只能是系统翻译或 OpenAI 兼容接口");
        }
        if crate::translate::Lang::from_code(&self.translate_lang).is_none() {
            return fail("不支持这种翻译目标语言");
        }
        let supported = |code: &str| crate::translate::Lang::from_code(code).is_some();
        if (self.translate_primary != "system" && !supported(&self.translate_primary))
            || self
                .translate_secondary
                .as_deref()
                .is_some_and(|s| !supported(s))
        {
            return fail("不支持这种翻译目标语言");
        }
        if crate::translate::Lang::from_code(&self.translate_primary)
            .zip(
                self.translate_secondary
                    .as_deref()
                    .and_then(crate::translate::Lang::from_code),
            )
            .is_some_and(|(a, b)| a.same_language(b))
        {
            return fail("两种翻译语言不能相同");
        }
        if !matches!(
            self.ocr_language.as_str(),
            "auto" | "en" | "zh-Hans" | "zh-Hant" | "ja" | "ko"
        ) {
            return fail("不支持这种识别语言");
        }
        if !matches!(self.pinyin_mode.as_str(), "auto" | "on" | "off") {
            return fail("拼音搜索选项无效");
        }
        if !matches!(self.snippet_date_format.as_str(), "iso" | "system") {
            return fail("片段日期格式无效");
        }
        // 接口地址不论默认用哪种都校验：设置里两组配置常驻显示（M26 规则 6）
        // 协议名不分大小写（同前端 baseUrlError）
        let url = self.translate_base_url.to_ascii_lowercase();
        if !url.is_empty() && !url.starts_with("http://") && !url.starts_with("https://") {
            return fail("请输入 http:// 或 https:// 开头的地址");
        }
        if !matches!(self.rec_fps, 30 | 60) {
            return fail("录屏帧率只能是 30 或 60");
        }
        if !matches!(self.retention_days, None | Some(7 | 30 | 90)) {
            return fail("历史保留只能是 7 天、30 天、90 天或永久");
        }
        if !(50..=5000).contains(&self.max_records) || !self.max_records.is_multiple_of(50) {
            return fail("请输入 50 到 5000 之间、50 的整数倍");
        }
        if !(2..=99).contains(&self.frequent_min_uses) {
            return fail("请输入 2 到 99 之间的整数");
        }
        let (w, h) = self.panel_size;
        if !(w >= 720.0 && h >= 520.0) {
            return fail("面板尺寸不能小于 720 × 520");
        }
        let (w, h) = self.compact_size;
        if !(w >= 360.0 && h >= 400.0) {
            return fail("精简面板尺寸不能小于 360 × 400");
        }
        // 开发构建多几个短间隔（设计 §8），报错文案只说正式的
        let dev = cfg!(debug_assertions);
        if !health_rest_minutes(dev).contains(&self.health_rest_min) {
            return fail("休息间隔只能是 30、45、60、90 或 120 分钟");
        }
        if !health_away_minutes(dev).contains(&self.health_away_min) {
            return fail("离开时长只能是 3、5 或 10 分钟");
        }
        if !health_water_minutes(dev).contains(&self.health_water_min) {
            return fail("喝水间隔只能是 30、45、60 或 90 分钟");
        }
        if !HEALTH_LINGER_MINUTES.contains(&self.health_linger_min) {
            return fail("提醒停留时长只能是 1、3、5 或 10 分钟");
        }
        Ok(())
    }
}

/// 休息间隔可选的分钟数（M35 规则 4）；`dev` = 开发构建，多 1 / 2 / 5 分钟方便测（设计 §8）。
/// 设置页的选项在 src/settings-form.ts 的 `healthMinutes`，两边一起改
pub fn health_rest_minutes(dev: bool) -> &'static [u32] {
    if dev {
        &[1, 2, 5, 30, 45, 60, 90, 120]
    } else {
        &[30, 45, 60, 90, 120]
    }
}

/// 离开多久算休息过（M35 规则 2）；开发构建多 1 分钟
pub fn health_away_minutes(dev: bool) -> &'static [u32] {
    if dev { &[1, 3, 5, 10] } else { &[3, 5, 10] }
}

/// 喝水间隔（M35 规则 4）；开发构建多 1 / 2 / 5 分钟
pub fn health_water_minutes(dev: bool) -> &'static [u32] {
    if dev {
        &[1, 2, 5, 30, 45, 60, 90]
    } else {
        &[30, 45, 60, 90]
    }
}

/// 没人理多久收起（M35 规则 4）
pub const HEALTH_LINGER_MINUTES: [u32; 4] = [1, 3, 5, 10];

/// 剪切板里一个 item 的一种格式的原始数据。
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Flavor {
    pub item: u32,
    pub format: String,
    pub data: Vec<u8>,
}

/// 不打印原始字节，只打印长度。
impl fmt::Debug for Flavor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Flavor")
            .field("item", &self.item)
            .field("format", &self.format)
            .field("data", &self.data.len())
            .finish()
    }
}

/// 来源应用：macOS 为 bundle id，Windows 为可执行文件完整路径。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
}

/// 平台层读到的一次剪切板内容。`sensitive` 为 true 时不含任何内容。
/// `Debug` 只输出长度与标记，不输出内容、路径、标题。
#[derive(Default, Clone)]
pub struct Snapshot {
    pub flavors: Vec<Flavor>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub file_paths: Vec<PathBuf>,
    pub bitmap: Option<Vec<u8>>,
    pub url_title: Option<String>,
    pub sensitive: bool,
    pub source: Option<AppInfo>,
    /// 应用层用系统接口从文件里读出的文字（PDF）：只进搜索文本，不显示、不参与去重（M05 规则 2）
    pub file_texts: Vec<String>,
    /// 平台提取时至少有一个文件读取失败。预算耗尽而未尝试的文件不算失败。
    pub file_texts_failed: bool,
}

impl fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Snapshot")
            .field("flavors", &self.flavors.len())
            .field("text_bytes", &self.text_bytes())
            .field("html", &self.html.is_some())
            .field("file_paths", &self.file_paths.len())
            .field("bitmap", &self.bitmap.as_ref().map(Vec::len))
            .field("url_title", &self.url_title.is_some())
            .field("sensitive", &self.sensitive)
            .field("source", &self.source.as_ref().map(|a| &a.name))
            .finish()
    }
}

impl Snapshot {
    /// 文本的 UTF-8 字节数，供日志使用（不暴露内容）。
    pub fn text_bytes(&self) -> usize {
        self.text.as_ref().map_or(0, String::len)
    }

    /// 有可展示内容：文本非空、有文件引用或有位图（设计 5.2 第 5 步）。
    pub fn has_presentable_content(&self) -> bool {
        self.text.as_deref().is_some_and(|t| !t.trim().is_empty())
            || !self.file_paths.is_empty()
            || self.bitmap.is_some()
    }
}

/// 待入库的一条记录（设计 5.3）。`Debug` 同 `Snapshot` 脱敏，不输出标题、正文、路径。
pub struct NewRecord {
    pub hash: [u8; 32],
    pub kind: Kind,
    pub title: String,
    pub text: Option<String>,
    pub paths: Vec<PathBuf>,
    pub link_title: Option<String>,
    pub lang: Option<&'static str>,
    pub size: u64,
    pub meta: Option<serde_json::Value>,
    pub search_text: String,
    /// 已获授权读取的文件文本，供区分大小写时核验。
    pub search_original: Option<String>,
    pub app: Option<AppInfo>,
    pub flavors: Vec<Flavor>,
    pub bitmap: Option<Vec<u8>>,
}

impl fmt::Debug for NewRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewRecord")
            .field("kind", &self.kind)
            .field("size", &self.size)
            .field("flavors", &self.flavors.len())
            .field("paths", &self.paths.len())
            .field("text", &self.text.is_some())
            .field("bitmap", &self.bitmap.is_some())
            .field("lang", &self.lang)
            .field("app", &self.app.as_ref().map(|a| &a.name))
            .finish()
    }
}

/// `records.ocr_state` 的取值（设计 §3）。
pub mod ocr_state {
    pub const PENDING: u8 = 0;
    pub const TEXT: u8 = 1;
    pub const EMPTY: u8 = 2;
    pub const FAILED: u8 = 3;
    pub const SKIPPED: u8 = 4;
    pub const UNSUPPORTED: u8 = 5;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum PinyinMode {
    #[default]
    Auto,
    On,
    Off,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SearchOptions {
    pub match_case: bool,
    pub fold_accents: bool,
    pub pinyin: PinyinMode,
}

impl From<&Settings> for SearchOptions {
    fn from(s: &Settings) -> Self {
        Self {
            match_case: s.search_match_case,
            fold_accents: s.search_fold_accents,
            pinyin: match s.pinyin_mode.as_str() {
                "off" => PinyinMode::Off,
                "on" => PinyinMode::On,
                _ => PinyinMode::Auto,
            },
        }
    }
}

/// 搜索命中。`snippet` 只在命中来自识别文字（标题不含关键词）时给出；`mark` 是拼音命中时被匹配到的原汉字（字面命中为 None）。不派生 `Debug`：片段是内容。
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    /// 完全匹配、词首、子串和拼音依次为 0–3。
    pub rank: u8,
    pub id: i64,
    pub snippet: Option<String>,
    pub mark: Option<String>,
    /// 片段来自二维码内容（M22）
    pub qr: bool,
}

/// 图片里识别出的二维码（M22）。坐标是相对图片宽高的 0–1 比例，原点在左上角。
/// `Debug` 只打印坐标：`text` 是内容。
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrCode {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl fmt::Debug for QrCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QrCode")
            .field("x", &self.x)
            .field("y", &self.y)
            .field("w", &self.w)
            .field("h", &self.h)
            .finish()
    }
}

/// 列表项。`thumb`、`app.icon` 为绝对文件路径，应用层再转 asset URL。
/// `Debug` 不输出标题与来源应用。
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordSummary {
    pub id: i64,
    pub kind: Kind,
    pub title: String,
    pub app: Option<AppSummary>,
    pub copied_at: i64,
    pub uses: u32,
    /// 手动加入或移出“常用”。None 时按使用次数判断。
    pub favorite_override: Option<bool>,
    pub size: u64,
    pub lang: Option<String>,
    pub thumb: Option<String>,
    pub duration_sec: Option<f64>,
    /// 见 [`ocr_state`]；非图片记录恒为 0，不被消费
    pub ocr_state: u8,
    /// 不为 None 即片段，值是列表第二行的摘要（M25 规则 10）；前端按它判断
    pub snippet_body: Option<String>,
    /// 片段的关键词（M25 规则 12）；非片段恒为 None
    pub snippet_keyword: Option<String>,
    /// 片段是否允许自动展开（M25 规则 14）；非片段恒为 false
    pub snippet_auto: bool,
    /// 文本、代码的行数（末尾空行不算），精简模式的单行补充用（M27 规则 4）
    pub lines: Option<u32>,
    /// 链接的地址（前 2048 字符）
    pub url: Option<String>,
    /// 文件记录的文件个数；不叫 files：`RecordDetail` 展平摘要后还有文件列表 `files`
    pub file_count: Option<u32>,
    /// 图片里识别出的二维码个数，没有为 0（M22）
    pub qr_count: u32,
    /// 不为 None 即表情包；前端按它判断
    pub meme: Option<MemeInfo>,
}

/// 表情包的展示信息：来源（`final` 成品 / `ai` 生成）、名字、风格、是不是动图（面板格子上的“GIF”角标）、
/// 套编号（AI 一次出的一套 16 张共用一个，面板里叠成一格；其余和旧数据为 None）。`Debug` 脱敏（名字是内容）。
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemeInfo {
    pub source: String,
    pub name: String,
    pub style: Option<String>,
    #[serde(default)]
    pub gif: bool,
    #[serde(default)]
    pub set: Option<String>,
}

impl fmt::Debug for MemeInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemeInfo")
            .field("source", &self.source)
            .finish()
    }
}

/// `Store::add_meme` 的入参。不派生 `Debug`：带名字与路径。
pub struct NewMeme {
    /// `memes/` 下的文件名（不带目录）：读的时候按当前数据目录拼出路径，数据目录换了也找得到
    pub file: String,
    pub info: MemeInfo,
    /// 搜索文本（名字、梗文字等），由调用方拼好
    pub search: String,
    /// 做法 JSON，公开侧不解析
    pub scene: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

impl fmt::Debug for RecordSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordSummary")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("size", &self.size)
            .field("uses", &self.uses)
            .field("favorite_override", &self.favorite_override)
            .field("copied_at", &self.copied_at)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSummary {
    pub name: String,
    pub icon: Option<String>,
}

/// 详情。`text` 超过 200 KB 时截断并置 `truncated`。`Debug` 同 `RecordSummary` 脱敏。
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordDetail {
    #[serde(flatten)]
    pub summary: RecordSummary,
    pub text: Option<String>,
    pub truncated: bool,
    pub link_title: Option<String>,
    pub files: Vec<FileEntry>,
    pub image: Option<ImageInfo>,
    pub video: Option<VideoInfo>,
    /// 识别出的原文（未小写）
    pub ocr_text: Option<String>,
    /// 最新一份译文及其目标语言代码（M26 规则 12）
    pub translation: Option<String>,
    pub translation_lang: Option<String>,
    /// 翻译方式标签：`system` 或 `openai:{模型 ID}`（M26 规则 16）
    pub translation_engine: Option<String>,
    pub translation_source: Option<String>,
    /// 识别出的二维码，从上到下、同一行从左到右（M22）
    pub qr: Vec<QrCode>,
}

impl fmt::Debug for RecordDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.summary.fmt(f)
    }
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: u64,
    pub exists: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub src: String,
    pub w: u32,
    pub h: u32,
}

/// `records.meta` 的视频部分：与图片 `w`/`h` 同层的扁平键 `{duration,w,h,fps,codec}`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct VideoMeta {
    #[serde(rename = "duration")]
    pub duration_sec: f64,
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub codec: String,
}

/// 视频详情。`src` 为源文件绝对路径（文件不存在时为 None），应用层再转 asset URL。
/// 时长、封面、字节数在摘要里，这里不重复。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub src: Option<String>,
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub codec: String,
}

/// 纯文本 flavor。
pub fn text_flavor(text: &str) -> Flavor {
    if cfg!(windows) {
        // 存储口径：UTF-16LE、不带结尾 NUL（写回时 winfmt::write_bytes 补上）。
        // 输入框里的换行是 LF，CF_UNICODETEXT 约定 CRLF：记事本等老程序只认 CRLF
        Flavor {
            item: 0,
            format: "CF_UNICODETEXT".into(),
            data: crlf(text)
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect(),
        }
    } else {
        Flavor {
            item: 0,
            format: "public.utf8-plain-text".into(),
            data: text.as_bytes().to_vec(),
        }
    }
}

/// 换行统一成 CRLF：单独的 LF、CR 都换成 CRLF，已有的 CRLF 不会叠成两个。
fn crlf(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

/// 片段名字：去首尾空白，非空且不超过 100 个字符（M25 规则 10）。
pub fn snippet_name(raw: &str) -> Result<String, CoreError> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(CoreError::InvalidSettings("请填写名字".into()));
    }
    if name.chars().count() > 100 {
        return Err(CoreError::InvalidSettings("名字不能超过 100 个字".into()));
    }
    Ok(name.into())
}

/// 片段关键词：去首尾空白，空串 = 没有；不能含空白，最多 32 个字符（M25 规则 12）。
pub fn snippet_keyword(raw: &str) -> Result<Option<String>, CoreError> {
    let kw = raw.trim();
    if kw.is_empty() {
        return Ok(None);
    }
    if kw.chars().any(char::is_whitespace) {
        return Err(CoreError::InvalidSettings("关键词不能有空格".into()));
    }
    if kw.chars().count() > 32 {
        return Err(CoreError::InvalidSettings(
            "关键词不能超过 32 个字符".into(),
        ));
    }
    Ok(Some(kw.into()))
}

/// 导出用的文字片段（M25 规则 11、12）。
#[derive(Debug, Clone, PartialEq)]
pub struct ExportedSnippet {
    pub name: String,
    pub text: String,
    pub keyword: Option<String>,
    pub auto_expand: bool,
}

/// 片段的关键词与“允许自动展开”（M25 规则 12、14）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SnippetMeta {
    pub keyword: Option<String>,
    pub auto_expand: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_keyword_rules() {
        assert_eq!(snippet_keyword("  ").unwrap(), None);
        assert_eq!(snippet_keyword(" hsn ").unwrap(), Some("hsn".into()));
        assert_eq!(
            snippet_keyword("hs n").unwrap_err().to_string(),
            "关键词不能有空格"
        );
        assert_eq!(
            snippet_keyword(&"a".repeat(33)).unwrap_err().to_string(),
            "关键词不能超过 32 个字符"
        );
        assert!(snippet_keyword(&"字".repeat(32)).is_ok());
    }

    #[test]
    fn line_switch_and_side_defaults_and_tolerance() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V"}"#).unwrap();
        assert!(s.line_enabled);
        assert_eq!(s.line_side, LineSide::Top);
        assert!(!s.line_pinned);
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V","linePinned":true}"#).unwrap();
        assert!(s.line_pinned);
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V","lineSide":"left"}"#).unwrap();
        assert_eq!(s.line_side, LineSide::Left);
        let s: Settings =
            serde_json::from_str(r#"{"hotkey":"Alt+V","lineSide":"bottom"}"#).unwrap();
        assert_eq!((s.hotkey.as_str(), s.line_side), ("Alt+V", LineSide::Top));
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V","lineSide":7}"#).unwrap();
        assert_eq!(s.line_side, LineSide::Top);
        // 快慢档：旧文件没有按标准，认不得的按标准
        let s: Settings =
            serde_json::from_str(r#"{"lineAppear":"slow","lineLeave":"turbo"}"#).unwrap();
        assert_eq!((s.line_appear, s.line_leave), (Pace::Slow, Pace::Normal));
    }

    #[test]
    fn meme_info_without_set_is_none() {
        let m: MemeInfo =
            serde_json::from_str(r#"{"source":"ai","name":"开心","style":null,"gif":false}"#)
                .unwrap();
        assert_eq!(m.set, None);
    }

    #[test]
    fn line_hotkey_is_empty_when_switched_off() {
        let mut s = Settings::default();
        assert_eq!(s.effective_line_hotkey(), "Alt+Shift+N");
        s.line_enabled = false;
        assert_eq!(s.effective_line_hotkey(), "");
    }

    #[test]
    fn line_style_defaults_and_tolerates_bad_values() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V"}"#).unwrap();
        assert_eq!(
            s.line_style,
            LineStyle {
                rope: "jute".into(),
                thick: "mid".into(),
                peg: "plastic".into(),
                paper: "parch".into(),
                edge: "auto".into()
            }
        );
        let s: Settings =
            serde_json::from_str(r#"{"hotkey":"Alt+V","lineStyle":{"rope":"silk"}}"#).unwrap();
        assert_eq!(
            (s.line_style.rope.as_str(), s.line_style.paper.as_str()),
            ("silk", "parch")
        );
        // 类型坏了：只有这一项退回默认，别的设置照留
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V","lineStyle":42}"#).unwrap();
        assert_eq!(
            (s.hotkey.as_str(), s.line_style.clone()),
            ("Alt+V", LineStyle::default())
        );
    }

    #[test]
    fn crlf_normalizes_line_breaks_without_doubling() {
        for (a, b) in [
            ("a\nb", "a\r\nb"),
            ("a\r\nb", "a\r\nb"),
            ("a\rb", "a\r\nb"),
            ("a\n", "a\r\n"),
            ("a\r", "a\r\n"),
            ("\n\r\n\r", "\r\n\r\n\r\n"),
            ("无换行", "无换行"),
        ] {
            assert_eq!(crlf(a), b, "{a:?}");
        }
    }

    #[test]
    fn snapshot_text_bytes_counts_utf8() {
        let s = Snapshot {
            text: Some("你好".into()),
            ..Default::default()
        };
        assert_eq!(s.text_bytes(), 6);
        assert_eq!(Snapshot::default().text_bytes(), 0);
    }

    #[test]
    fn flavor_debug_hides_bytes() {
        let f = Flavor {
            item: 0,
            format: "public.utf8-plain-text".into(),
            data: b"secret-bytes".to_vec(),
        };
        let out = format!("{f:?}");
        // 派生的 Debug 会打印成字节数组 `[115, 101, …]`
        assert!(!out.contains('[') && out.contains("data: 12"), "{out}");
    }

    #[test]
    fn snapshot_debug_hides_content() {
        let s = Snapshot {
            text: Some("secret-xyz".into()),
            file_paths: vec!["/tmp/secret.txt".into()],
            source: Some(AppInfo {
                id: "C:\\Users\\secret-user\\app.exe".into(),
                name: "app".into(),
            }),
            ..Default::default()
        };
        let out = format!("{s:?}");
        assert!(
            !out.contains("secret-xyz") && !out.contains("secret.txt"),
            "{out}"
        );
        assert!(!out.contains("secret-user") && out.contains("app"), "{out}");
    }

    fn invalid(s: &Settings) -> String {
        match s.validate() {
            Err(CoreError::InvalidSettings(m)) => m,
            other => panic!("expected InvalidSettings, got {other:?}"),
        }
    }

    #[test]
    fn translate_settings_are_trimmed_and_validated() {
        assert!(
            Settings {
                translate_primary: "zh-Hant".into(),
                translate_secondary: Some("zh-Hans".into()),
                ..Settings::default()
            }
            .validate()
            .is_err()
        );
        let mut s = Settings {
            translate_api_key: " sk-1\n".into(),
            translate_model: " gpt ".into(),
            translate_base_url: " http://localhost:11434/v1/ ".into(),
            ..Default::default()
        };
        s.normalize();
        assert_eq!(
            (
                s.translate_api_key.as_str(),
                s.translate_model.as_str(),
                s.translate_base_url.as_str()
            ),
            ("sk-1", "gpt", "http://localhost:11434/v1")
        );
        assert!(s.validate().is_ok());
        assert_eq!(
            invalid(&Settings {
                translate_base_url: "api.openai.com".into(),
                ..Default::default()
            }),
            "请输入 http:// 或 https:// 开头的地址"
        );
        // 默认用系统翻译时接口地址照样校验：AI 翻译的配置也显示着，可以换用（M26 规则 6、16）
        assert!(
            Settings {
                translate_engine: "system".into(),
                translate_base_url: "api.openai.com".into(),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        // 协议名不分大小写，同前端
        assert!(
            Settings {
                translate_base_url: "HTTPS://api.openai.com/v1".into(),
                ..Default::default()
            }
            .validate()
            .is_ok()
        );
        // API Key 与接口地址不进调试输出
        let dbg = format!(
            "{:?}",
            Settings {
                translate_api_key: "sk-secret".into(),
                translate_base_url: "https://key.example/v1".into(),
                ..Default::default()
            }
        );
        assert!(!dbg.contains("sk-secret") && !dbg.contains("key.example"));
        // 空 = 未配置，不报错
        assert!(
            Settings {
                translate_base_url: Secret::default(),
                ..Default::default()
            }
            .validate()
            .is_ok()
        );
        assert!(
            Settings {
                translate_lang: "xx".into(),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            Settings {
                translate_engine: "deepl".into(),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn default_settings_match_spec() {
        let s = Settings::default();
        assert_eq!(s.hotkey, "CommandOrControl+Shift+V");
        assert_eq!(s.retention_days, Some(30));
        assert_eq!(s.max_records, 500);
        assert!(s.skip_sensitive && s.move_to_top && s.launch_at_login);
        assert!(s.update_check);
        assert_eq!(s.appearance, Appearance::Dark);
        assert_eq!(s.panel_size, (960.0, 640.0));
        assert_eq!(s.last_filter, "all");
        assert!(!s.spectrum_collapsed);
        assert_eq!(s.frequent_min_uses, 3);
        assert!(s.ocr_enabled && s.ocr_backfill);
        assert!(!s.search_file_text);
        #[cfg(target_os = "macos")]
        assert_eq!(s.ignored_apps, vec!["1Password", "钥匙串访问"]);
        #[cfg(windows)]
        assert_eq!(s.ignored_apps, vec!["1Password", "KeePass", "Bitwarden"]);
        assert!(s.validate().is_ok());
    }

    #[test]
    fn missing_fields_take_defaults() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.max_records, 500);
        assert_eq!(s.frequent_min_uses, 3);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let s: Settings = serde_json::from_str(r#"{"maxRecords":100,"futureField":true}"#).unwrap();
        assert_eq!(s.max_records, 100);
    }

    #[test]
    fn serializes_camel_case() {
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(
            json.contains(r#""maxRecords":500"#)
                && json.contains(r#""retentionDays":30"#)
                && json.contains(r#""appearance":"dark""#)
                && json.contains(r#""frequentMinUses":3"#)
                && json.contains(r#""ocrEnabled":true"#)
                && json.contains(r#""ocrBackfill":true"#)
                && json.contains(r#""searchFileText":false"#)
        );
    }

    #[test]
    fn rejects_max_records_33() {
        let s = Settings {
            max_records: 33,
            ..Default::default()
        };
        assert_eq!(invalid(&s), "请输入 50 到 5000 之间、50 的整数倍");
    }

    #[test]
    fn max_records_boundaries() {
        for ok in [50, 5000] {
            assert!(
                Settings {
                    max_records: ok,
                    ..Default::default()
                }
                .validate()
                .is_ok()
            );
        }
        for bad in [0, 5050] {
            assert!(
                Settings {
                    max_records: bad,
                    ..Default::default()
                }
                .validate()
                .is_err()
            );
        }
    }

    #[test]
    fn frequent_min_uses_boundaries() {
        let with = |n| Settings {
            frequent_min_uses: n,
            ..Default::default()
        };
        assert!(with(2).validate().is_ok() && with(99).validate().is_ok());
        assert_eq!(invalid(&with(1)), "请输入 2 到 99 之间的整数");
        assert_eq!(invalid(&with(100)), "请输入 2 到 99 之间的整数");
    }

    #[test]
    fn rejects_hotkey_without_modifier() {
        let s = Settings {
            hotkey: "C".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "至少需要包含 Mod 或 Alt");
    }

    #[test]
    fn hotkey_modifier_check_is_case_insensitive() {
        for hk in [
            "alt+c",
            "CommandOrControl+Alt+C",
            "Control+Shift+V",
            "Command+Shift+V",
            "CmdOrCtrl+Shift+V",
            "cmd+shift+v",
        ] {
            assert!(
                Settings {
                    hotkey: hk.into(),
                    ..Default::default()
                }
                .validate()
                .is_ok(),
                "{hk}"
            );
        }
        assert!(
            Settings {
                hotkey: "Shift+V".into(),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn default_shot_settings() {
        let s = Settings::default();
        assert_eq!(s.shot_hotkey, "Alt+Shift+A");
        assert_eq!(s.shot_dir, "");
        assert!(s.shot_save_copy);
        // 长截图自动滚动默认关：自动滚动不知道用户想停在哪（M15、M23 规则 13）
        assert!(!s.long_auto_scroll);
    }

    #[test]
    fn old_json_gets_shot_defaults() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+Space"}"#).unwrap();
        let d = Settings::default();
        assert_eq!(s.shot_hotkey, d.shot_hotkey);
        assert_eq!(s.shot_dir, d.shot_dir);
        assert_eq!(s.shot_save_copy, d.shot_save_copy);
        assert_eq!(s.long_auto_scroll, d.long_auto_scroll);
    }

    #[test]
    fn old_json_with_default_shot_combo_disables_shot_hotkey() {
        let mut s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+Shift+A"}"#).unwrap();
        s.disable_clashing_hotkeys();
        assert_eq!(s.shot_hotkey, "");
        assert_eq!(s.hotkey, "Alt+Shift+A");
        assert!(s.validate().is_ok());
        // 不撞时不动
        let mut s = Settings::default();
        s.disable_clashing_hotkeys();
        assert_eq!(s.shot_hotkey, "Alt+Shift+A");
    }

    #[test]
    fn validate_shot_hotkey() {
        let with = |hotkey: &str, shot: &str| Settings {
            hotkey: hotkey.into(),
            shot_hotkey: shot.into(),
            ..Default::default()
        };
        assert!(with("Alt+Space", "").validate().is_ok());
        assert_eq!(
            invalid(&with("Alt+Space", "A")),
            "截图快捷键至少需要包含 Mod 或 Alt"
        );
        assert_eq!(
            invalid(&with("Alt+Shift+A", "alt+shift+a")),
            "截图快捷键不能与唤起快捷键相同"
        );
        assert_eq!(
            invalid(&with("Shift+Alt+A", " Alt + shift+A")),
            "截图快捷键不能与唤起快捷键相同"
        );
        assert_eq!(
            invalid(&with("Option+Shift+A", "Alt+Shift+A")),
            "截图快捷键不能与唤起快捷键相同"
        );
    }

    #[test]
    fn default_rec_settings() {
        let s = Settings::default();
        assert_eq!(s.rec_hotkey, "Alt+Shift+R");
        assert_eq!(s.rec_dir, "");
        assert!(!s.rec_system_audio);
        assert!(!s.rec_microphone);
        assert!(s.rec_copy);
    }

    #[test]
    fn old_json_gets_rec_defaults() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+Space"}"#).unwrap();
        let d = Settings::default();
        assert_eq!(s.rec_hotkey, d.rec_hotkey);
        assert_eq!(s.rec_dir, d.rec_dir);
        assert_eq!(s.rec_system_audio, d.rec_system_audio);
        assert_eq!(s.rec_microphone, d.rec_microphone);
        assert_eq!(s.rec_copy, d.rec_copy);
        assert_eq!(s.rec_quality, d.rec_quality);
        assert_eq!(s.rec_fps, d.rec_fps);
    }

    #[test]
    fn rec_quality_and_fps_defaults_and_serde() {
        let d = Settings::default();
        assert_eq!(d.rec_quality, RecQuality::Standard);
        assert_eq!(d.rec_fps, 30);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""recQuality":"standard""#), "{json}");
        assert!(json.contains(r#""recFps":30"#), "{json}");
        let s: Settings = serde_json::from_str(r#"{"recQuality":"small","recFps":60}"#).unwrap();
        assert_eq!((s.rec_quality, s.rec_fps), (RecQuality::Small, 60));
        let s: Settings = serde_json::from_str(r#"{"recQuality":"high"}"#).unwrap();
        assert_eq!(s.rec_quality, RecQuality::High);
    }

    #[test]
    fn health_defaults() {
        let d = Settings::default();
        assert!(!d.health_enabled);
        assert!(d.health_rest && d.health_water);
        assert_eq!(
            (d.health_rest_min, d.health_away_min, d.health_water_min),
            (60, 5, 45)
        );
        assert_eq!(d.health_linger_min, 3);
        assert_eq!(
            (d.health_rest_style, d.health_water_style),
            (RestStyle::Tide, WaterStyle::Sprout)
        );
    }

    #[test]
    fn validate_health_minutes() {
        for m in [30, 45, 60, 90, 120] {
            assert!(
                Settings {
                    health_rest_min: m,
                    ..Default::default()
                }
                .validate()
                .is_ok()
            );
        }
        for m in [0, 10, 61, 180] {
            assert_eq!(
                invalid(&Settings {
                    health_rest_min: m,
                    ..Default::default()
                }),
                "休息间隔只能是 30、45、60、90 或 120 分钟"
            );
        }
        for m in [3, 5, 10] {
            assert!(
                Settings {
                    health_away_min: m,
                    ..Default::default()
                }
                .validate()
                .is_ok()
            );
        }
        for m in [0, 2, 4, 15] {
            assert_eq!(
                invalid(&Settings {
                    health_away_min: m,
                    ..Default::default()
                }),
                "离开时长只能是 3、5 或 10 分钟"
            );
        }
        for m in [30, 45, 60, 90] {
            assert!(
                Settings {
                    health_water_min: m,
                    ..Default::default()
                }
                .validate()
                .is_ok()
            );
        }
        for m in [0, 20, 120] {
            assert_eq!(
                invalid(&Settings {
                    health_water_min: m,
                    ..Default::default()
                }),
                "喝水间隔只能是 30、45、60 或 90 分钟"
            );
        }
    }

    #[test]
    fn validate_health_linger() {
        for m in [1, 3, 5, 10] {
            assert!(
                Settings {
                    health_linger_min: m,
                    ..Default::default()
                }
                .validate()
                .is_ok()
            );
        }
        for m in [0, 2, 4, 15] {
            assert_eq!(
                invalid(&Settings {
                    health_linger_min: m,
                    ..Default::default()
                }),
                "提醒停留时长只能是 1、3、5 或 10 分钟"
            );
        }
    }

    /// 可选分钟数：开发构建多几个短的（设计 §8）；和 src/settings-form.test.ts 的 healthMinutes 对照着改
    #[test]
    fn health_minute_sets() {
        assert_eq!(health_rest_minutes(false), [30, 45, 60, 90, 120]);
        assert_eq!(health_rest_minutes(true), [1, 2, 5, 30, 45, 60, 90, 120]);
        assert_eq!(health_away_minutes(false), [3, 5, 10]);
        assert_eq!(health_away_minutes(true), [1, 3, 5, 10]);
        assert_eq!(health_water_minutes(false), [30, 45, 60, 90]);
        assert_eq!(health_water_minutes(true), [1, 2, 5, 30, 45, 60, 90]);
        assert_eq!(HEALTH_LINGER_MINUTES, [1, 3, 5, 10]);
    }

    /// 短间隔只在开发构建里放行（测试就是开发构建）
    #[test]
    fn validate_dev_short_minutes() {
        let s = Settings {
            health_rest_min: 1,
            health_away_min: 1,
            health_water_min: 2,
            ..Default::default()
        };
        assert_eq!(s.validate().is_ok(), cfg!(debug_assertions));
    }

    #[test]
    fn health_style_tolerates_unknown() {
        let s: Settings =
            serde_json::from_str(r#"{"healthRestStyle":"sun","healthWaterStyle":7}"#).unwrap();
        assert_eq!(
            (s.health_rest_style, s.health_water_style),
            (RestStyle::Tide, WaterStyle::Sprout)
        );
    }

    #[test]
    fn validate_rec_fps() {
        let with = |fps| Settings {
            rec_fps: fps,
            ..Default::default()
        };
        assert!(with(30).validate().is_ok());
        assert!(with(60).validate().is_ok());
        for fps in [0, 24, 59, 120] {
            assert_eq!(invalid(&with(fps)), "录屏帧率只能是 30 或 60", "{fps}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn validate_rec_hotkey() {
        let with = |hotkey: &str, shot: &str, rec: &str| Settings {
            hotkey: hotkey.into(),
            shot_hotkey: shot.into(),
            rec_hotkey: rec.into(),
            ..Default::default()
        };
        assert!(with("Alt+Space", "Alt+Shift+A", "").validate().is_ok());
        assert_eq!(
            invalid(&with("Alt+Space", "Alt+Shift+A", "R")),
            "录屏快捷键至少需要包含 Mod 或 Alt"
        );
        assert_eq!(
            invalid(&with("Alt+Shift+R", "Alt+Shift+A", " shift+ALT+r")),
            "录屏快捷键不能与唤起快捷键相同"
        );
        assert_eq!(
            invalid(&with("Alt+Space", "Alt+Shift+A", "Option+Shift+A")),
            "录屏快捷键不能与截图快捷键相同"
        );
        assert!(with("Alt+Space", "", "Alt+Shift+A").validate().is_ok());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn validate_ignores_rec_hotkey_off_macos() {
        let with = |hotkey: &str, shot: &str, rec: &str| Settings {
            hotkey: hotkey.into(),
            shot_hotkey: shot.into(),
            rec_hotkey: rec.into(),
            ..Default::default()
        };
        // 默认的 Alt+Shift+R 不占住唤起与截图
        assert!(
            with("Alt+Shift+R", "Alt+Shift+A", "Alt+Shift+R")
                .validate()
                .is_ok()
        );
        assert!(
            with("Alt+Space", "Alt+Shift+R", "Alt+Shift+R")
                .validate()
                .is_ok()
        );
        assert!(with("Alt+Space", "Alt+Shift+A", "R").validate().is_ok());
    }

    #[test]
    fn line_hotkey_conflict_is_invalid() {
        assert_eq!(Settings::default().line_hotkey, "Alt+Shift+N");
        assert!(Settings::default().validate().is_ok());
        let with = |line: &str| Settings {
            hotkey: "Alt+Space".into(),
            line_hotkey: line.into(),
            ..Default::default()
        };
        assert!(with("").validate().is_ok());
        assert_eq!(invalid(&with("N")), "便签快捷键至少需要包含 Mod 或 Alt");
        assert_eq!(
            invalid(&with(" alt+SPACE")),
            "便签快捷键不能与唤起快捷键相同"
        );
        assert_eq!(
            invalid(&with("Option+Shift+A")),
            "便签快捷键不能与截图快捷键相同"
        );
        assert_eq!(
            invalid(&with("Alt+Shift+T")),
            "便签快捷键不能与翻译快捷键相同"
        );
    }

    /// 旧版设置的 JSON 里没有 lineHotkey：读出默认值；唤起已用了 Alt+Shift+N 的读出为不启用。
    #[test]
    fn line_hotkey_defaults_when_missing_and_yields_on_clash() {
        let (s, dropped) = Settings::from_json_lenient(r#"{"maxRecords":1000}"#).unwrap();
        assert_eq!(s.line_hotkey, "Alt+Shift+N");
        assert!(dropped.is_empty());
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+Space"}"#).unwrap();
        assert_eq!(s.line_hotkey, "Alt+Shift+N");
        let (s, dropped) = Settings::from_json_lenient(r#"{"hotkey":"Alt+Shift+N"}"#).unwrap();
        assert_eq!(
            (s.hotkey.as_str(), s.line_hotkey.as_str()),
            ("Alt+Shift+N", "")
        );
        assert!(dropped.is_empty(), "{dropped:?}");
    }

    #[test]
    fn belt_defaults() {
        let s: Settings = serde_json::from_str(r#"{"maxRecords":1000}"#).unwrap();
        assert!(s.belt_enabled);
        assert!(!s.belt_auto);
        assert_eq!(s.belt_hotkey, "Alt+Shift+B");
        assert_eq!(s.belt_back_hotkey, "Alt+Shift+Z");
    }

    #[test]
    fn belt_hotkey_clash_yields() {
        let mut s = Settings {
            belt_hotkey: "Alt+Shift+N".into(),
            ..Default::default()
        };
        s.yield_belt_hotkeys();
        assert_eq!(s.belt_hotkey, "");
        assert_eq!(s.belt_back_hotkey, "Alt+Shift+Z");
        let mut s = Settings {
            belt_back_hotkey: "Alt+Shift+B".into(),
            ..Default::default()
        };
        s.yield_belt_hotkeys();
        assert_eq!(s.belt_back_hotkey, "");
        assert_eq!(s.belt_hotkey, "Alt+Shift+B");
    }

    #[test]
    fn belt_back_needs_modifier() {
        let s = Settings {
            belt_back_hotkey: "Z".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "退回快捷键至少需要包含 Mod 或 Alt");
        let s = Settings {
            belt_hotkey: "B".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "传送带快捷键至少需要包含 Mod 或 Alt");
    }

    #[test]
    fn mixer_defaults() {
        let s: Settings = serde_json::from_str(r#"{"maxRecords":1000}"#).unwrap();
        assert!(s.mixer_enabled);
        assert_eq!(s.mixer_hotkey, "Alt+Shift+M");
        assert!(s.mixer_recipes.is_empty());
    }

    #[test]
    fn recipes_tolerant() {
        let s: Settings = serde_json::from_str(
            r#"{"mixerRecipes":[{"name":"a","prompt":"p","show":true,"builtin":null},42,{"name":"b"}],"maxRecords":1000}"#,
        )
        .unwrap();
        assert_eq!(s.mixer_recipes.len(), 1);
        assert_eq!(s.mixer_recipes[0].name, "a");
        assert_eq!(s.max_records, 1000);
        let s: Settings = serde_json::from_str(r#"{"mixerRecipes":"x"}"#).unwrap();
        assert!(s.mixer_recipes.is_empty());
    }

    #[test]
    fn mixer_hotkey_clash_yields() {
        let mut s = Settings {
            mixer_hotkey: "Alt+Shift+B".into(),
            ..Default::default()
        };
        s.yield_mixer_hotkey();
        assert_eq!(s.mixer_hotkey, "");
        assert_eq!(s.belt_hotkey, "Alt+Shift+B");
    }

    #[test]
    fn mixer_hotkey_needs_modifier() {
        let s = Settings {
            mixer_hotkey: "M".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "搅拌机快捷键至少需要包含 Mod 或 Alt");
    }

    #[test]
    fn meme_defaults_and_old_settings() {
        let s: Settings = serde_json::from_str(r#"{"maxRecords":1000}"#).unwrap();
        assert!(s.meme_enabled);
        assert_eq!(s.meme_hotkey, "Alt+Shift+E");
        assert_eq!(s.meme_image_provider, "openai");
        assert_eq!(s.meme_image_format, "openai");
        assert!(s.meme_styles_used.is_empty() && s.meme_styles_custom.is_empty());
        assert_eq!(s.effective_meme_hotkey(), "Alt+Shift+E");
        let s = Settings {
            meme_enabled: false,
            ..Default::default()
        };
        assert_eq!(s.effective_meme_hotkey(), "");
    }

    #[test]
    fn snippet_hotkey_defaults_and_clash() {
        let s = Settings::default();
        assert_eq!((s.snippet_hotkey.as_str(), s.auto_expand), ("", false));
        let mut s = Settings::default();
        s.snippet_hotkey = s.hotkey.clone();
        assert_eq!(
            s.validate().unwrap_err().to_string(),
            "片段快捷键不能与唤起快捷键相同"
        );
        let s = Settings {
            snippet_hotkey: "S".into(),
            ..Default::default()
        };
        assert_eq!(
            s.validate().unwrap_err().to_string(),
            "片段快捷键至少需要包含 Mod 或 Alt"
        );
        let mut s = Settings::default();
        s.snippet_hotkey = s.shot_hotkey.clone();
        s.disable_clashing_hotkeys();
        assert_eq!(s.snippet_hotkey, ""); // 升级前已被占用的组合：读出时让位
        // 与 Pro 快捷键相同：由先校验的 Pro 快捷键报；Pro 不可用时它先让位（commit_settings）
        for (label, set) in [
            (
                "便签",
                (|s: &mut Settings| s.line_hotkey = "Alt+Shift+K".into()) as fn(&mut Settings),
            ),
            ("传送带", |s| s.belt_hotkey = "Alt+Shift+K".into()),
            ("退回", |s| s.belt_back_hotkey = "Alt+Shift+K".into()),
            ("搅拌机", |s| s.mixer_hotkey = "Alt+Shift+K".into()),
            ("表情包", |s| s.meme_hotkey = "Alt+Shift+K".into()),
            ("改字", |s| s.edit_hotkey = "Alt+Shift+K".into()),
        ] {
            let mut s = Settings {
                snippet_hotkey: "Alt+Shift+K".into(),
                ..Default::default()
            };
            set(&mut s);
            assert_eq!(
                s.validate().unwrap_err().to_string(),
                format!("{label}快捷键不能与片段快捷键相同")
            );
        }
    }

    // 片段快捷键可以是连按两下修饰键（M25 规则 13）：通过校验、不和组合键冲突、读写往返不变
    #[test]
    fn snippet_hotkey_double_tap() {
        assert_eq!(double_tap("Double+Alt"), Some(TapMod::Alt));
        assert_eq!(double_tap("double + command"), Some(TapMod::Command));
        assert_eq!(double_tap("Double+Control"), Some(TapMod::Control));
        assert_eq!(double_tap("Double+Shift"), Some(TapMod::Shift));
        for s in ["Double+K", "Alt+Shift+V", "Double", "Alt+Alt", ""] {
            assert_eq!(double_tap(s), None, "{s}");
        }
        for k in [
            "Double+Alt",
            "Double+Command",
            "Double+Control",
            "Double+Shift",
        ] {
            let mut s = Settings {
                snippet_hotkey: k.into(),
                pins_hotkey: "Alt+Shift+H".into(),
                line_hotkey: "Alt+Shift+N".into(),
                ..Default::default()
            };
            assert!(s.validate().is_ok(), "{k}");
            s.disable_clashing_hotkeys();
            assert_eq!(s.snippet_hotkey, k);
            let json = serde_json::to_string(&s).unwrap();
            let (back, _) = Settings::from_json_lenient(&json).unwrap();
            assert_eq!(back.snippet_hotkey, k);
        }
        let s = Settings {
            snippet_hotkey: "Double+K".into(),
            ..Default::default()
        };
        assert_eq!(
            s.validate().unwrap_err().to_string(),
            "片段快捷键至少需要包含 Mod 或 Alt"
        );
    }

    #[test]
    fn edit_defaults() {
        let s = Settings::default();
        assert!(s.edit_enabled);
        assert_eq!(s.edit_hotkey, "Alt+Shift+G");
        assert_eq!(s.edit_mode, "local");
        assert_eq!(s.effective_edit_hotkey(), "Alt+Shift+G");
    }

    #[test]
    fn edit_mode_rejects_other() {
        let s = Settings {
            edit_mode: "x".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "改字方式只能是先在本机改或直接用 AI");
        let (s, dropped) = Settings::from_json_lenient(r#"{"editMode":"x"}"#).unwrap();
        assert_eq!(s.edit_mode, "local");
        assert_eq!(dropped, ["editMode"]);
        let s = Settings {
            edit_mode: "ai".into(),
            ..Default::default()
        };
        assert!(s.validate().is_ok());
    }

    #[test]
    fn edit_hotkey_yields_to_others() {
        let s = Settings {
            edit_hotkey: "Alt+Shift+E".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "改字快捷键不能与表情包快捷键相同");
        let mut s = s;
        s.yield_edit_hotkey();
        assert_eq!(s.edit_hotkey, "");
        assert_eq!(s.meme_hotkey, "Alt+Shift+E");
        let (s, dropped) = Settings::from_json_lenient(r#"{"editHotkey":"Alt+Shift+E"}"#).unwrap();
        assert_eq!(s.edit_hotkey, "");
        assert!(dropped.is_empty(), "{dropped:?}");
        let s = Settings {
            edit_hotkey: "G".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "改字快捷键至少需要包含 Mod 或 Alt");
    }

    #[test]
    fn edit_hotkey_off_when_disabled() {
        let s = Settings {
            edit_enabled: false,
            ..Default::default()
        };
        assert_eq!(s.effective_edit_hotkey(), "");
        assert_eq!(s.edit_hotkey, "Alt+Shift+G");
    }

    #[test]
    fn settings_language_upgrade() {
        let (s, dropped) = Settings::from_json_lenient(r#"{"translateLang":"ja","hotkey":"Alt+Shift+J","retentionDays":30,"ocrLanguage":"broken"}"#).unwrap();
        assert_eq!(dropped, ["ocrLanguage"]);
        assert_eq!(s.translate_primary, "ja");
        assert_eq!(s.translate_secondary.as_deref(), Some("en"));
        assert_eq!(s.pinyin_mode, "on");
        assert_eq!(s.ocr_language, "auto");
        assert_eq!(s.hotkey, "Alt+Shift+J");
        assert_eq!(s.retention_days, Some(30));
        for cfg in [s, Settings::default()] {
            assert_eq!(
                Settings::from_json_lenient(&serde_json::to_string(&cfg).unwrap())
                    .unwrap()
                    .0,
                cfg
            );
        }
    }

    #[test]
    fn settings_roundtrip_old_json() {
        let (s, dropped) = Settings::from_json_lenient(r#"{"maxRecords":1000}"#).unwrap();
        assert!(dropped.is_empty());
        assert!(s.edit_enabled && s.edit_mode == "local" && s.edit_hotkey == "Alt+Shift+G");
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.edit_hotkey, "Alt+Shift+G");
    }

    #[test]
    fn meme_prefs_defaults_and_set() {
        let mut s: Settings = serde_json::from_str(r#"{"maxRecords":1000}"#).unwrap();
        assert_eq!(s.meme_last_style, "q");
        assert_eq!(s.meme_last_text_style, "stroke");
        assert_eq!(s.meme_last_text_pos, "bottom");
        assert!(!s.meme_more_open);
        s.set_meme_prefs("clay", "color", "top", true);
        let s2: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(
            (
                s2.meme_last_style.as_str(),
                s2.meme_last_text_style.as_str(),
                s2.meme_last_text_pos.as_str(),
                s2.meme_more_open
            ),
            ("clay", "color", "top", true)
        );
        s.set_meme_prefs(&"字".repeat(60), "x", "y", false);
        assert_eq!(s.meme_last_style.chars().count(), 44);
        assert_eq!(
            (
                s.meme_last_text_style.as_str(),
                s.meme_last_text_pos.as_str()
            ),
            ("stroke", "bottom")
        );
    }

    #[test]
    fn meme_url_validation() {
        assert_eq!(
            invalid(&Settings {
                meme_image_base_url: "ftp://x".into(),
                ..Default::default()
            }),
            "请输入 http:// 或 https:// 开头的地址"
        );
        let mut s = Settings {
            meme_image_base_url: " https://a/v1/ ".into(),
            meme_image_api_key: " k ".into(),
            meme_image_model: " m ".into(),
            ..Default::default()
        };
        s.normalize();
        assert_eq!(s.meme_image_base_url.as_str(), "https://a/v1");
        assert_eq!(s.meme_image_api_key.as_str(), "k");
        assert_eq!(s.meme_image_model, "m");
        assert!(s.validate().is_ok());
        let dbg = format!("{s:?}");
        assert!(!dbg.contains("https://a/v1"));
    }

    #[test]
    fn meme_hotkey_clash() {
        let s = Settings {
            meme_hotkey: "Alt+Shift+M".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "表情包快捷键不能与搅拌机快捷键相同");
        let mut s = s;
        s.yield_meme_hotkey();
        assert_eq!(s.meme_hotkey, "");
        assert_eq!(s.mixer_hotkey, "Alt+Shift+M");
        let s = Settings {
            meme_hotkey: "E".into(),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "表情包快捷键至少需要包含 Mod 或 Alt");
    }

    #[test]
    fn effective_mixer_hotkey_off() {
        let mut s = Settings::default();
        assert_eq!(s.effective_mixer_hotkey(), "Alt+Shift+M");
        s.mixer_enabled = false;
        assert_eq!(s.effective_mixer_hotkey(), "");
    }

    #[test]
    fn effective_belt_hotkey_off() {
        let mut s = Settings::default();
        assert_eq!(s.effective_belt_hotkey(), "Alt+Shift+B");
        s.belt_enabled = false;
        assert_eq!(s.effective_belt_hotkey(), "");
    }

    #[test]
    fn validate_translate_hotkey() {
        let with = |tr: &str| Settings {
            hotkey: "Alt+Space".into(),
            shot_hotkey: "Alt+Shift+A".into(),
            rec_hotkey: "Alt+Shift+R".into(),
            translate_hotkey: tr.into(),
            ..Default::default()
        };
        assert_eq!(Settings::default().translate_hotkey, "Alt+Shift+T");
        assert!(with("").validate().is_ok());
        assert!(with("Alt+Shift+T").validate().is_ok());
        assert_eq!(invalid(&with("T")), "翻译快捷键至少需要包含 Mod 或 Alt");
        assert_eq!(
            invalid(&with(" alt+SPACE")),
            "翻译快捷键不能与唤起快捷键相同"
        );
        assert_eq!(
            invalid(&with("Option+Shift+A")),
            "翻译快捷键不能与截图快捷键相同"
        );
        // 录屏只在 macOS 上注册（M24），别处不占组合
        let rec = with("shift+Alt+R").validate();
        if cfg!(target_os = "macos") {
            assert_eq!(
                invalid(&with("shift+Alt+R")),
                "翻译快捷键不能与录屏快捷键相同"
            );
        } else {
            assert!(rec.is_ok());
        }
        // 截图不启用时不比
        assert!(
            Settings {
                shot_hotkey: String::new(),
                translate_hotkey: "Alt+Shift+A".into(),
                ..Default::default()
            }
            .validate()
            .is_ok()
        );
    }

    /// M15 翻译快捷键：升级前截图（或唤起、录屏）已用 Alt+Shift+T 的，翻译快捷键读出为不启用，其余设置保留。
    #[test]
    fn translate_hotkey_upgrade_conflict() {
        let (s, dropped) =
            Settings::from_json_lenient(r#"{"shotHotkey":"Alt+Shift+T","maxRecords":1000}"#)
                .unwrap();
        assert_eq!(s.translate_hotkey, "");
        assert_eq!(s.shot_hotkey, "Alt+Shift+T");
        assert_eq!(s.max_records, 1000);
        assert!(dropped.is_empty(), "{dropped:?}");
        let (s, _) = Settings::from_json_lenient(r#"{"hotkey":"Alt+Shift+T"}"#).unwrap();
        assert_eq!(
            (s.hotkey.as_str(), s.translate_hotkey.as_str()),
            ("Alt+Shift+T", "")
        );
        // 录屏撞上：录屏只在 macOS 上注册，别处不让位
        let (s, _) = Settings::from_json_lenient(r#"{"recHotkey":"Alt+Shift+T"}"#).unwrap();
        let want = if cfg!(target_os = "macos") {
            ""
        } else {
            "Alt+Shift+T"
        };
        assert_eq!(s.translate_hotkey, want);
        // 不撞时不动
        let (s, _) = Settings::from_json_lenient(r#"{"maxRecords":1000}"#).unwrap();
        assert_eq!(s.translate_hotkey, "Alt+Shift+T");
        // 已存的、不撞的翻译快捷键保留
        let (s, dropped) = Settings::from_json_lenient(
            r#"{"shotHotkey":"Alt+Shift+T","translateHotkey":"Alt+Shift+U"}"#,
        )
        .unwrap();
        assert_eq!(s.translate_hotkey, "Alt+Shift+U");
        assert!(dropped.is_empty(), "{dropped:?}");
    }

    /// M23 规则 9：“重启后恢复贴图”默认开；旧设置文件没有这个字段时读出为开。
    #[test]
    fn restore_pins_defaults_on_for_old_files() {
        assert!(Settings::default().restore_pins);
        let (s, _) = Settings::from_json_lenient(r#"{"maxRecords":1000}"#).unwrap();
        assert!(s.restore_pins);
        let (s, _) = Settings::from_json_lenient(r#"{"restorePins":false}"#).unwrap();
        assert!(!s.restore_pins);
    }

    /// M23 规则 9：贴图快捷键默认不设；旧设置文件没有这个字段时读出为空，其余设置保留；撞上别的快捷键时校验不过。
    #[test]
    fn pins_hotkey_default_upgrade_and_validate() {
        assert_eq!(Settings::default().pins_hotkey, "");
        let (s, dropped) = Settings::from_json_lenient(r#"{"maxRecords":1000}"#).unwrap();
        assert_eq!((s.pins_hotkey.as_str(), s.max_records), ("", 1000));
        assert!(dropped.is_empty(), "{dropped:?}");
        let with = |k: &str| Settings {
            pins_hotkey: k.into(),
            ..Default::default()
        };
        assert!(with("Alt+Shift+H").validate().is_ok());
        assert_eq!(invalid(&with("H")), "贴图快捷键至少需要包含 Mod 或 Alt");
        assert_eq!(
            invalid(&with("alt+shift+t")),
            "贴图快捷键不能与翻译快捷键相同"
        );
        assert_eq!(
            invalid(&with("Alt+Shift+A")),
            "贴图快捷键不能与截图快捷键相同"
        );
        // 与 Pro 的快捷键（便签默认 Alt+Shift+N）也比；读出旧设置时让出的是便签
        assert_eq!(
            invalid(&with("Alt+Shift+N")),
            "便签快捷键不能与贴图快捷键相同"
        );
        let (s, _) = Settings::from_json_lenient(r#"{"pinsHotkey":"Alt+Shift+N"}"#).unwrap();
        assert_eq!(
            (s.pins_hotkey.as_str(), s.line_hotkey.as_str()),
            ("Alt+Shift+N", "")
        );
    }

    #[test]
    fn disable_clashing_hotkeys_clears_rec() {
        let mut s = Settings {
            hotkey: "Alt+Shift+R".into(),
            ..Default::default()
        };
        s.disable_clashing_hotkeys();
        assert_eq!(s.rec_hotkey, "");
        assert_eq!(s.shot_hotkey, "Alt+Shift+A");
        let mut s = Settings {
            shot_hotkey: "Alt+Shift+R".into(),
            ..Default::default()
        };
        s.disable_clashing_hotkeys();
        assert_eq!(s.rec_hotkey, "");
        assert_eq!(s.shot_hotkey, "Alt+Shift+R");
        // 不撞时不动
        let mut s = Settings::default();
        s.disable_clashing_hotkeys();
        assert_eq!(s.rec_hotkey, "Alt+Shift+R");
    }

    #[test]
    fn hotkey_key_merges_modifier_aliases_per_platform() {
        use super::hotkey_key_on as key;
        // 两端都一样的别名
        for mac in [true, false] {
            assert_eq!(key("Option+A", mac), key("Alt+A", mac));
            assert_eq!(key("Ctrl+A", mac), key("Control+A", mac));
            assert_eq!(key("Cmd+A", mac), key("Super+A", mac));
            assert_eq!(key("Command+A", mac), key("Meta+A", mac));
            assert_eq!(key("CmdOrCtrl+A", mac), key("CommandOrControl+A", mac));
        }
        // Windows：CommandOrControl 就是 Ctrl，同一个修饰键写两次也只算一次
        assert_eq!(key("CommandOrControl+A", false), key("Ctrl+A", false));
        assert_eq!(
            key("CommandOrControl+Control+A", false),
            key("Ctrl+A", false)
        );
        assert_ne!(key("CommandOrControl+A", false), key("Super+A", false));
        // macOS：CommandOrControl 是 ⌘，与 ⌃ 不同
        assert_eq!(key("CommandOrControl+A", true), key("Cmd+A", true));
        assert_ne!(key("CommandOrControl+A", true), key("Ctrl+A", true));
    }

    #[test]
    fn rejects_unknown_retention() {
        let s = Settings {
            retention_days: Some(10),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "历史保留只能是 7 天、30 天、90 天或永久");
    }

    #[test]
    fn rejects_panel_size_below_minimum() {
        let s = Settings {
            panel_size: (640.0, 400.0),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "面板尺寸不能小于 720 × 520");
    }

    #[test]
    fn panel_style_defaults_and_old_json() {
        let s = Settings::default();
        assert_eq!(s.panel_style, PanelStyle::Full);
        assert_eq!(s.compact_size, (400.0, 520.0));
        // 升级前存的设置没有这两个字段（M27 规则 1）
        let old: Settings = serde_json::from_str(r#"{"maxRecords":1000}"#).unwrap();
        assert_eq!(
            (old.panel_style, old.compact_size, old.max_records),
            (PanelStyle::Full, (400.0, 520.0), 1000)
        );
        let c: Settings = serde_json::from_str(r#"{"panelStyle":"compact"}"#).unwrap();
        assert_eq!(c.panel_style, PanelStyle::Compact);
    }

    #[test]
    fn rejects_compact_size_below_minimum() {
        let s = Settings {
            compact_size: (340.0, 520.0),
            ..Default::default()
        };
        assert_eq!(invalid(&s), "精简面板尺寸不能小于 360 × 400");
        let ok = Settings {
            compact_size: (360.0, 400.0),
            ..Default::default()
        };
        assert!(ok.validate().is_ok());
    }

    #[test]
    fn kind_str_roundtrips_like_serde() {
        for (k, name) in KINDS {
            assert_eq!(k.as_str(), name);
            assert_eq!(Kind::parse(name), Some(k));
            assert_eq!(serde_json::to_string(&k).unwrap(), format!("\"{name}\""));
        }
        assert_eq!(Kind::parse("nope"), None);
    }

    #[test]
    fn parse_rejects_color() {
        assert_eq!(Kind::parse("color"), None);
        assert_eq!(KINDS.len(), 6);
    }

    #[test]
    fn video_meta_uses_flat_meta_keys() {
        let m = VideoMeta {
            duration_sec: 3.0,
            w: 640,
            h: 360,
            fps: 30.0,
            codec: "H.264".into(),
        };
        assert_eq!(
            serde_json::to_value(&m).unwrap(),
            serde_json::json!({"duration": 3.0, "w": 640, "h": 360, "fps": 30.0, "codec": "H.264"})
        );
    }

    #[test]
    fn record_debug_hides_content() {
        let summary = RecordSummary {
            id: 1,
            kind: Kind::Text,
            title: "secret-title".into(),
            app: Some(AppSummary {
                name: "secret-app".into(),
                icon: None,
            }),
            copied_at: 0,
            uses: 0,
            favorite_override: None,
            size: 3,
            lang: None,
            thumb: None,
            duration_sec: None,
            ocr_state: ocr_state::TEXT,
            snippet_body: None,
            snippet_keyword: None,
            snippet_auto: false,
            lines: None,
            url: None,
            file_count: None,
            meme: None,
            qr_count: 0,
        };
        let d = RecordDetail {
            summary,
            text: Some("secret-text".into()),
            truncated: false,
            link_title: None,
            files: vec![],
            image: None,
            video: None,
            ocr_text: Some("secret-ocr".into()),
            translation: None,
            translation_lang: None,
            translation_engine: None,
            translation_source: None,
            qr: vec![],
        };
        let out = format!("{d:?} {:?}", d.summary);
        assert!(!out.contains("secret"), "{out}");
        let json = serde_json::to_string(&d).unwrap();
        assert!(
            json.contains(r#""copiedAt":0"#)
                && json.contains(r#""linkTitle":null"#)
                && json.contains(r#""ocrState":1"#)
                && json.contains(r#""ocrText":"secret-ocr""#),
            "{json}"
        );
    }
}
