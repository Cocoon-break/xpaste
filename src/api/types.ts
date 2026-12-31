// 与 crates/xpaste-core/src/model.rs、src-tauri/src/commands/*.rs 对应，改字段时同步两边
import type { LineView } from './line';

export type Kind = 'text' | 'link' | 'code' | 'image' | 'video' | 'file';

export type Appearance = 'system' | 'light' | 'dark';

/** 休息提醒样式：涨潮 | 呼吸（M35 规则 5、6） */
export type RestStyle = 'tide' | 'breath';
/** 喝水提醒样式：芽 | 水珠（M35 规则 7、8） */
export type WaterStyle = 'sprout' | 'drop';
/** 录屏清晰度（M24 规则 6） */
export type RecQuality = 'high' | 'standard' | 'small';

/** 面板样式（M27 规则 1） */
export type PanelStyle = 'full' | 'compact';

export interface Settings {
  hotkey: string;
  retentionDays: number | null;
  maxRecords: number;
  ignoredApps: string[];
  skipSensitive: boolean;
  moveToTop: boolean;
  launchAtLogin: boolean;
  /** 每天查一次有没有新版本（M28）：官方构建问站点，源码构建问 GitHub */
  updateCheck: boolean;
  appearance: Appearance;
  panelSize: [number, number];
  panelStyle: PanelStyle;
  /** 精简面板的尺寸，与完整面板各自记住（M27 规则 2） */
  compactSize: [number, number];
  lastFilter: string;
  spectrumCollapsed: boolean;
  frequentMinUses: number;
  ocrEnabled: boolean;
  ocrBackfill: boolean;
  searchFileText: boolean;
  shotHotkey: string;
  shotDir: string;
  shotSaveCopy: boolean;
  /** 长截图按 L 直接自动滚动；关着时手动滚、按空格才自动滚（M23 规则 13） */
  longAutoScroll: boolean;
  recHotkey: string;
  recDir: string;
  recSystemAudio: boolean;
  recMicrophone: boolean;
  recCopy: boolean;
  recQuality: RecQuality;
  /** 30 | 60 */
  recFps: number;
  /** '' 表示还没选 | 'system' | 'openai' */
  translateEngine: string;
  translateBaseUrl: string;
  translateApiKey: string;
  translateModel: string;
  /** zh-Hans | zh-Hant | en | ja | ko | es | fr | de | it | pt */
  translateLang: string;
  translatePrimary: string;
  translateSecondary: string | null;
  ocrLanguage: string;
  pinyinMode: 'auto' | 'on' | 'off';
  searchMatchCase: boolean;
  searchFoldAccents: boolean;
  expansionMatchCase: boolean;
  snippetDateFormat: 'iso' | 'system';
  /** 划词翻译全局快捷键；'' 表示不启用（M15、M26 规则 18） */
  translateHotkey: string;
  /** 隐藏 / 显示全部贴图的全局快捷键；'' 表示不启用，默认不设（M23 规则 9） */
  pinsHotkey: string;
  /** 退出时保存屏幕上的贴图、下次启动恢复，默认 true（M23 规则 9） */
  restorePins: boolean;
  /** 把最近复制或面板选中的记录挂上晾衣绳的全局快捷键；'' 表示不启用 */
  lineHotkey: string;
  /** 晾衣绳样式，各项是选项键 */
  lineStyle: LineStyle;
  /** 晾衣绳总开关 */
  lineEnabled: boolean;
  lineSide: LineSide;
  /** 一直显示晾衣绳：空白处点击穿透 */
  linePinned: boolean;
  /** 晾衣绳碰边出现、离开收起的快慢 */
  lineAppear: Pace;
  lineLeave: Pace;
  /** 传送带总开关 */
  beltEnabled: boolean;
  /** 开启方式为自动：30 秒内复制满 3 次时带子探出一截，问要不要按顺序贴 */
  beltAuto: boolean;
  /** 打开或关闭传送带的全局快捷键（面板开着时放上选中的）；'' 表示不启用 */
  beltHotkey: string;
  /** 退回上一条的全局快捷键；'' 表示不启用 */
  beltBackHotkey: string;
  /** 搅拌机总开关 */
  mixerEnabled: boolean;
  /** 打开或关闭搅拌机的全局快捷键；'' 表示不启用 */
  mixerHotkey: string;
  /** 配方列表；空表示还没存过，运行时补齐自带配方 */
  mixerRecipes: Recipe[];
  /** 表情包制作总开关 */
  memeEnabled: boolean;
  /** 打开表情包制作窗口的全局快捷键；'' 表示不启用 */
  memeHotkey: string;
  /** 改字（Pro）总开关 */
  editEnabled: boolean;
  /** 打开改字窗口的全局快捷键；'' 表示不启用 */
  editHotkey: string;
  /** 怎么改：先在本机改 | 直接用 AI */
  editMode: 'local' | 'ai';
  /** 生图服务商预设键名，或 custom */
  memeImageProvider: string;
  memeImageFormat: 'openai' | 'ark' | 'gemini';
  memeImageBaseUrl: string;
  memeImageApiKey: string;
  memeImageModel: string;
  memeStylesUsed: string[];
  memeStylesCustom: string[];
  memeLastStyle: string;
  memeLastTextStyle: string;
  memeLastTextPos: string;
  memeMoreOpen: boolean;
  /** 打开面板并切到“片段”的全局快捷键；'' 表示不启用，默认不设（M25 规则 13） */
  snippetHotkey: string;
  /** 允许自动展开片段关键词的总开关，默认关（M25 规则 14） */
  autoExpand: boolean;
  /** 健康管家总开关，默认关（M35 规则 1） */
  healthEnabled: boolean;
  healthRest: boolean;
  /** 30 | 45 | 60 | 90 | 120；开发构建另有 1 | 2 | 5（设计 §8） */
  healthRestMin: number;
  /** 离开多久算休息过：3 | 5 | 10；开发构建另有 1 */
  healthAwayMin: number;
  healthRestStyle: RestStyle;
  healthWater: boolean;
  /** 30 | 45 | 60 | 90；开发构建另有 1 | 2 | 5 */
  healthWaterMin: number;
  healthWaterStyle: WaterStyle;
  /** 提醒出来后没人理多久自动收起：1 | 3 | 5 | 10，默认 3（M35 规则 4） */
  healthLingerMin: number;
}

/** 搅拌机的配方；builtin 是自带配方的键名，自定义的为 null */
export interface Recipe { name: string; prompt: string; show: boolean; builtin: string | null }

export type LineSide = 'top' | 'left' | 'right';
export type Pace = 'fast' | 'normal' | 'slow';

export interface LineStyle { rope: string; thick: string; peg: string; paper: string; edge: string }

export interface PlatformInfo {
  os: 'macos' | 'windows';
  material: 'glass' | 'opaque';
  /** macOS 主版本号；Windows 为 null */
  macosMajor: number | null;
  ocrLanguages: string[];
}

export interface Bootstrap {
  settings: Settings;
  /** 晾衣绳：这个构建带不带、Pro 状态、已挂的记录 */
  line: LineView;
  platform: PlatformInfo;
  records: RecordSummary[];
  firstRun: boolean;
  paused: boolean;
}

/** `icon`、`thumb`、`image.src` 为 asset 协议 URL，可直接用作 `<img src>`。 */
export interface AppSummary {
  name: string;
  icon: string | null;
}

export interface RecordSummary {
  id: number;
  kind: Kind;
  title: string;
  app: AppSummary | null;
  /** Unix 毫秒 */
  copiedAt: number;
  uses: number;
  /** 手动加入或移出常用。null 时按使用次数判断。 */
  favoriteOverride: boolean | null;
  size: number;
  lang: string | null;
  thumb: string | null;
  durationSec: number | null;
  /** 0 待识别 1 有文字 2 无文字 3 失败 4 跳过 5 本机不支持（crates/xpaste-core `ocr_state`） */
  ocrState: number;
  /** 不为 null 即片段，值是列表第二行的摘要（M25 规则 10） */
  snippetBody: string | null;
  snippetKeyword: string | null;
  snippetAuto: boolean;
  /** 文本、代码的行数；链接的地址；文件记录的文件个数（M27 规则 4 的单行补充）。
   *  文件个数不叫 files：`RecordDetail.files` 是文件列表 */
  lines: number | null;
  url: string | null;
  fileCount: number | null;
  /** 图片里识别出的二维码个数 */
  qrCount: number;
  /** 不为 null 即表情包；source 为 final（成品）或 ai（生成），style 是风格的显示名，gif 是动图；
   *  set 是套编号（AI 一次出的一套共用一个，面板里叠成一格），不是一套（和旧数据）时为 null */
  meme: { source: string; name: string; style: string | null; gif: boolean; set: string | null } | null;
}

/** 已识别（有文字或无文字）的图片数 / 图片总数；`supported` 为本机是否有可用识别引擎。 */
export interface OcrProgress {
  done: number;
  total: number;
  supported: boolean;
}

/** `snippet` 只在命中来自识别文字时出现；`mark` 只在按拼音命中时出现（命中的原汉字）。 */
export interface SearchHit {
  rank: number;
  id: number;
  snippet: string | null;
  mark: string | null;
  /** 片段来自二维码内容 */
  qr: boolean;
}

/** 图片里识别出的二维码；坐标是相对图片宽高的 0–1 比例，原点在左上角 */
export interface QrCode {
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface FileEntry {
  path: string;
  name: string;
  ext: string;
  size: number;
  exists: boolean;
}

export interface ImageInfo {
  src: string;
  w: number;
  h: number;
}

export interface VideoInfo {
  src: string | null;
  w: number;
  h: number;
  fps: number;
  codec: string;
}

export interface RecordDetail extends RecordSummary {
  text: string | null;
  truncated: boolean;
  linkTitle: string | null;
  files: FileEntry[];
  image: ImageInfo | null;
  video: VideoInfo | null;
  ocrText: string | null;
  /** 识别出的二维码，从上到下、同一行从左到右 */
  qr: QrCode[];
  /** 最新一份译文及其目标语言代码 */
  translation: string | null;
  translationLang: string | null;
  translationSource?: string | null;
  /** 翻译方式标签：`system` 或 `openai:{模型 ID}` */
  translationEngine: string | null;
}

export interface AppError {
  /** 与界面语言无关的请求状态或校验失败的控件。 */
  reason?: string;
  kind:
    | 'fileMissing'
    | 'clipboardWrite'
    | 'hotkeyTaken'
    | 'shotHotkeyTaken'
    | 'recHotkeyTaken'
    | 'translateHotkeyTaken'
    | 'pinsHotkeyTaken'
    | 'snippetHotkeyTaken'
    | 'lineHotkeyTaken'
    | 'beltHotkeyTaken'
    | 'mixerHotkeyTaken'
    | 'memeHotkeyTaken'
    | 'editHotkeyTaken'
    | 'invalidSettings'
    | 'invalid'
    | 'internal'
    | 'translateConfig'
    | 'translatePack'
    | 'translateOs'
    | 'translate'
    | 'update'
    | 'line'
    | 'deviceLimit'
    | 'lineExpired'
    | 'duplicate';
  message: string;
  pair?: TranslationPair;
  /** 只有 translatePack：识别出的源语言代码与目标语言代码，下载语言包并重试时用（M26 规则 17） */
  source?: string;
  target?: string;
  /** 只有 duplicate：已经挂着的那张便签的 id */
  id?: number;
  /** 只有 deviceLimit：授权码当前绑定着的设备，解绑一台后才能激活这台 */
  devices?: BoundDevice[];
}

/** 授权码绑定着的一台设备（对应 `license::Device`） */
export interface BoundDevice {
  id: number;
  /** 激活时上报的电脑名 */
  name: string;
  /** 激活时间，RFC 3339 */
  activatedAt: string;
}

/** `translate_record` 的结果：去掉首尾空白的译文与实际翻成的语言代码（M26 规则 8、9）。 */
export type TranslationPair = { source: string; target: string; state: 'ready' | 'download' | 'unsupported' };

export interface Translated {
  pair?: TranslationPair | null;
  text: string;
  lang: string;
  /** 翻译方式标签：`system` 或 `openai:{模型 ID}` */
  engine: string;
}

/** `translate_engines`：两种翻译方式各自能不能用；`model` 为去掉首尾空白的模型 ID。 */
export interface Engines {
  system: boolean;
  openai: boolean;
  model: string;
  /** 按设置会用的翻译方式标签：`system` 或 `openai:{模型 ID}` */
  current: string;
}

/** 系统翻译可用性；`pair` 为实际语言对的语言包状态，不支持系统翻译时为 null。 */
export interface TranslateStatus {
  supported: boolean;
  pair: TranslationPair | null;
}

/** `translate-delta` 载荷：`id` 为记录 id，截图翻译时为 null；`text` 是本次新增的部分。 */
export interface TranslateDelta {
  seq: number;
  source: string | null;
  id: number | null;
  lang: string;
  /** 翻译方式标签 */
  engine: string;
  text: string;
}

export type CopyResult =
  | { result: 'copied' }
  | { result: 'copiedOnly'; reason: 'needAccessibility' | 'elevated' | 'pasteFailed' | 'clipboardChanged' }
  | { result: 'pasted' };

/** 拼接参数，对应 `collage::CollageOpts`；gap 只能是 0 / 8 / 24 */
export type CollageOpts = { layout: 'v' | 'h' | 'g'; gap: 0 | 8 | 24; fit: boolean; bg: 'white' | 'black' | 'none' };
/** 拼接排版，对应 `collage::Plan` */
export type CollagePlan = { w: number; h: number; boxes: { x: number; y: number; w: number; h: number }[] };

/** 分割预览，对应 `records::SplitPlan`；bands 为空白带 [起, 止)（像素行） */
export type SplitPlan = { w: number; h: number; bands: [number, number][] };

/** 显示器内的逻辑像素矩形（左上为原点）。对应 `shot::LRect`。 */
export type LRect = { x: number; y: number; w: number; h: number };
/** `shot-begin` 的载荷，对应 `shot::BeginPayload`。 */
export type BeginPayload = {
  pixels: [number, number];
  native: boolean;
  index: number;
  generation: number;
  /** 与该屏相交的窗口，由前到后 */
  rects: LRect[];
  /** 只有光标所在那块屏有值 */
  cursor: [number, number] | null;
  scale: number;
  /** 设置“保存截图时同时复制” */
  saveCopy: boolean;
  /** 截图（M23）、选录屏区域（M24）或框选改字 */
  mode: 'shot' | 'rec' | 'edit';
  /** 设置“录制系统声音”，录屏开关的初值 */
  systemAudio: boolean;
  /** 设置“录制麦克风”；本机不支持（macOS 15 以下）为 null */
  microphone: boolean | null;
  /** 录屏输出缩放（按清晰度与该屏缩放），尺寸标签显示输出像素 */
  recScale: number;
  /** 设置“录屏帧率” */
  recFps: number;
  /** 改字可用 */
  edit: boolean;
  /** 改字快捷键的显示（框选改字的提示用，没设为空） */
  editKey: string;
};
/** 框选改字的“用刚复制的图”卡片：缩略图和原图尺寸，对应 `shot::Clip`。 */
export type ShotClip = { thumb: string | null; w: number; h: number };
export type ShotAction = 'copy' | 'save' | 'ocr' | 'pin' | 'translate' | 'edit';
/** 对应 `shot::ShotOutcome`；`text` 为完整译文、`engine` 为翻译方式标签，只有翻译动作有值。 */
export type ShotOutcome = { action: ShotAction; chars: number | null; file: string | null; copied: boolean; text: string | null; engine: string | null };

/** 划词卡片 `trcard-show`，对应 `trcard::Show`（M26 规则 19）。`seq` 之后的命令都带它；
 *  `source` / `engine` / `noAccess` 只对 `text` 有意义，`hotkey` 只对 `empty`。 */
export type CardShow = {
  kind: 'text' | 'input' | 'blocked';
  seq: number;
  /** 完整原文（卡片显示前 40 个字，展开对照时整段） */
  source: string | null;
  /** 翻译方式标签：`system` 或 `openai:{模型 ID}` */
  engine: string | null;
  /** 没有辅助功能权限，翻译的是剪切板里的文字 */
  noAccess: boolean;
  /** Windows：前台窗口以管理员身份运行，取不到选中的文字，翻译的是剪切板里的文字 */
  elevated: boolean;
};
/** 划词卡片 `trcard-done`，对应 `trcard::Done`。已被取代或关闭的请求不发。 */
export type CardDone = { pair?: TranslationPair | null; seq: number; ok: boolean; text: string | null; lang: string | null; engine: string; error: AppError | null };
/** `trcard_translate` 的结果：新序号（恒为传入的 + 1）与这次用的翻译方式标签，对应 `trcard::Again`。 */
export type CardAgain = { seq: number; engine: string };

/** 设置“检查更新”一行（M28 规则 4、8）：`version` 为本次运行发现的新版本；`url` 是它的 Release 页，官方构建为 null（按钮打开更新窗口） */
export type UpdateInfo = { version: string | null; current: string; url: string | null };
/** 更新窗口的 `update_check` 结果；`notes` 只当纯文本显示，`warning` 为跨大版本提示（M28 规则 8、9） */
export type UpdateView = { version: string; current: string; notes: string; warning: string | null };

/** 片段导出、导入的结果（M25 规则 11） */
export type ExportReport = { exported: number; skipped: number };
/** `cleared`：关键词不合规或重名、被清空的片段名字；`invalidKeywords`：其中因不合规清空的个数（M25 规则 12） */
export type ImportReport = { imported: number; skipped: number; invalid: number; cleared: string[]; invalidKeywords: number };
/** 本机 Alfred 的片段分组（M25 规则 16）；`autoCount` 是勾了自动展开的个数 */
export type AlfredGroup = { name: string; count: number; autoCount: number; prefix: string; suffix: string };
export type AlfredScan = { path: string; groups: AlfredGroup[] };

/** 健康管家视图（M35 规则 4），与 xpaste_core::health::View 对应。提醒只在到点时有；over = 这次出现被看到了多久（从 0 起，
 * 浮层藏着、人走开时不走，“10 分钟后”后再来也重新算），sat / since 只给牌子上的字；linger = 没人理多久自动收起，repeat = “10 分钟后”的间隔（开发构建可能更短），都是秒 */
export type HealthView = {
  rest: { sat: number; over: number; linger: number; repeat: number } | null;
  water: { since: number; over: number; pill: boolean; linger: number; repeat: number } | null;
  cups: number;
};
/** `health-view` 事件载荷 */
export type HealthPayload = {
  view: HealthView;
  restStyle: RestStyle;
  waterStyle: WaterStyle;
  /** 芽在可用区域宽度上的比例 0..1，null = 默认位置 */
  sproutX: number | null;
};
