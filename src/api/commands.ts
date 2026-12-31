import { invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { isMas } from '../channel';
import type {
  BeginPayload,
  CollageOpts,
  CollagePlan,
  SplitPlan,
  Bootstrap,
  CopyResult,
  OcrProgress,
  RecordDetail,
  SearchHit,
  Settings,
  Engines,
  TranslateStatus,
  Translated,
  UpdateInfo,
  ExportReport,
  ImportReport,
  AlfredScan,
} from './types';

export const bootstrap = () => invoke<Bootstrap>('bootstrap');
/** `animate`：没有开减少动态效果；macOS 系统材质下后端据此原生淡出整个窗口。 */
export const hidePanel = (animate: boolean) => invoke<void>('hide_panel', { animate });
/** 启动数据已渲染：后端据此放行面板显示，并补发就绪前积压的那次唤起。 */
export const frontendReady = () => invoke<void>('frontend_ready');
/** 有对话框打开时后端不因失焦或快捷键隐藏面板。 */
/** `open`：设置、确认框或片段对话框开着（快捷键不隐藏面板）；`keep`：片段对话框开着或正在选文件夹（失焦也不隐藏，M04 规则 3） */
export const setDialogOpen = (open: boolean, keep: boolean) => invoke<void>('set_dialog_open', { open, keep });
/** 面板停在片段快捷键带进的“片段”分类时为真：此时唤起快捷键切回用户记住的分类、不隐藏（M25 规则 13） */
export const setSnipByHotkey = (on: boolean) => invoke<void>('set_snip_by_hotkey', { on });
/** `plain`：只写回纯文本那一份，去掉字体、颜色等格式（M09 规则 7） */
export const copy = (id: number, paste: boolean, plain = false) => invoke<CopyResult>('copy', { id, paste, plain });
/** 只写纯文本，标记为自身写入，不产生新记录。 */
export const copyTextPlain = (text: string) => invoke<void>('copy_text_plain', { text });
export const requestAccessibility = () => invoke<void>('request_accessibility');
export const accessibilityGranted = () => invoke<boolean>('accessibility_granted');
export const requestScreenCapture = () => invoke<void>('request_screen_capture');
export const screenCaptureGranted = () => invoke<boolean>('screen_capture_granted');
/** 设置开着时按截图或录屏快捷键、焦点不在录制框里：开始截图或录屏（面板与对话框保留）。 */
export const overlayBegin = (mode: BeginPayload['mode']) => invoke<void>('overlay_begin', { mode });
/** 设置开着时按翻译快捷键、焦点不在录制框里：照常弹划词翻译卡片（M15 交互规则 4、M26 规则 18）。 */
export const trcardPress = () => invoke<void>('trcard_press');
/** 系统的选择文件夹对话框；取消返回 null。 */
export const pickFolder = (defaultPath?: string) => open({ directory: true, defaultPath }) as Promise<string | null>;
/** 系统的保存文件对话框；取消返回 null */
export const pickSavePath = (defaultPath: string) => save({ defaultPath, filters: [{ name: 'JSON', extensions: ['json'] }] }) as Promise<string | null>;
/** 系统的打开文件对话框（单个 JSON）；取消返回 null */
export const pickJsonFile = () => open({ multiple: false, directory: false, filters: [{ name: 'JSON', extensions: ['json'] }] }) as Promise<string | null>;
export const exportSnippets = (path: string) => invoke<ExportReport>('export_snippets', { path });
export const importSnippets = (path: string) => invoke<ImportReport>('import_snippets', { path });
/** 本机 Alfred 的片段分组（M25 规则 16）；没装、读不到或在 Windows 上为 null */
export const alfredScan = () => invoke<AlfredScan | null>('alfred_scan');
/** 从 Alfred 导入：`file` 为 null 时导入本机设置里勾选的分组，否则导入这个 .alfredsnippets 文件 */
export const alfredImport = (groups: string[], file: string | null) => invoke<ImportReport>('alfred_import', { groups, file });
/** 系统的打开文件对话框（单个 .alfredsnippets）；取消返回 null */
export const pickAlfredFile = () =>
  open({ multiple: false, directory: false, filters: [{ name: 'Alfred 片段', extensions: ['alfredsnippets'] }] }) as Promise<string | null>;
/** 合并粘贴（M09 规则 8）：按 ids 的顺序用换行连成一段纯文本，粘贴一次 */
export const copyMerged = (ids: number[], paste: boolean) => invoke<CopyResult>('copy_merged', { ids, paste });
/** 图片记录钉到屏幕上（M23 规则 9）：成功后面板已收起 */
export const pinRecord = (id: number) => invoke<void>('pin_record', { id });
/** 拼接预览（M09 规则 8）：只算排版，不解码图片 */
export const collagePlan = (ids: number[], opts: CollageOpts) => invoke<CollagePlan>('collage_plan', { ids, opts });
/** 拼接粘贴：合成一张图写回剪切板（作为新图片记录入库），各源记录使用次数 +1 */
export const collagePaste = (ids: number[], opts: CollageOpts, paste: boolean) =>
  invoke<CopyResult>('collage_paste', { ids, opts, paste });
/** 分割长图（M08）：找空白带；不是长图时报错 */
export const splitPlan = (id: number) => invoke<SplitPlan>('split_plan', { id });
/** 分割粘贴：按切口切成几张，作为多个文件写回剪切板（不进历史）；overlap 只能是 0 / 40 */
export const splitPaste = (id: number, cuts: number[], overlap: 0 | 40, paste: boolean) =>
  invoke<CopyResult>('split_paste', { id, cuts, overlap, paste });
/** 分割存图：存到截图文件夹，返回文件名 */
export const splitSave = (id: number, cuts: number[], overlap: 0 | 40) =>
  invoke<string[]>('split_save', { id, cuts, overlap });
export const openUrl = (url: string) => invoke<void>('open_url', { url });
export const revealFile = (path: string) => invoke<void>('reveal_file', { path });
export const exportLogs = () => invoke<string>('export_logs');
export const updateAvailable = () => isMas ? Promise.resolve(null) : invoke<UpdateInfo | null>('update_available');
/** 打开更新窗口（官方构建设置页“检查更新”按钮） */
export const updateOpen = () => isMas ? Promise.resolve() : invoke<void>('update_open');

/** 来源筛选的建议（M29 规则 1）：`names` 里对得上输入的应用名（名字、全拼、首字母） */
export const matchApps = (q: string, names: string[]) => invoke<string[]>('match_apps', { q, names });

export const getRecord = (id: number) => invoke<RecordDetail | null>('get_record', { id });
export const search = (q: string) => invoke<SearchHit[]>('search', { q });
export const setFavorite = (id: number, on: boolean) => invoke<void>('set_favorite', { id, on });
export const deleteRecords = (ids: number[]) => invoke<void>('delete', { ids });
export const undoDelete = (ids: number[]) => invoke<number>('undo_delete', { ids });
/** `keyword`：null 或空串表示不设；`autoExpand` 只在有关键词的文字类片段上生效（M25 规则 12、14） */
export const saveSnippet = (id: number, name: string, keyword: string | null, autoExpand: boolean) =>
  invoke<number>('save_snippet', { id, name, keyword, autoExpand });
export const createSnippet = (name: string, text: string, keyword: string | null, autoExpand: boolean) =>
  invoke<number>('create_snippet', { name, text, keyword, autoExpand });
export const updateSnippet = (id: number, name: string, text: string | null, keyword: string | null, autoExpand: boolean) =>
  invoke<void>('update_snippet', { id, name, text, keyword, autoExpand });
export const clearHistory = () => invoke<number>('clear_history');
export const countClearable = () => invoke<number>('count_clearable');
/** 只对失败、跳过、本机不支持的记录生效。 */
export const reocr = (id: number) => invoke<boolean>('reocr', { id });
export const ocrProgress = () => invoke<OcrProgress>('ocr_progress');
export const prunePreview = (retentionDays: number | null, maxRecords: number) =>
  invoke<number>('prune_preview', { retentionDays, maxRecords });
export const saveSettings = (settings: Settings) => invoke<void>('save_settings', { settings });
export const setPaused = (on: boolean) => invoke<void>('set_paused', { on });
export const finishOnboarding = (consent?: boolean) => invoke<void>('finish_onboarding', { consent });
export const installedApps = () => invoke<string[]>('installed_apps');
/** 哪些快捷键设了却没注册上（启动时被其他应用占用），打开设置时在录制框下标红 */
export const hotkeyStatus = () =>
  invoke<{
    panel: boolean;
    shot: boolean;
    rec: boolean;
    translate: boolean;
    pins: boolean;
    line: boolean;
    belt: boolean;
    mixer: boolean;
    meme: boolean;
    edit: boolean;
    snippets: boolean;
    /** 片段快捷键是连按两下修饰键、却没有辅助功能权限（M25 规则 13） */
    snippetsPerm: boolean;
  }>('hotkey_status');

/** again 为 false 且已有存库译文时直接返回它，不发请求；只有“重新翻译”传 true（M26 规则 4）。 */
export const translateRecord = (id: number, again: boolean, seq: number, from: string | null, target: string | null, engine?: 'system' | 'openai') =>
  invoke<Translated>('translate_record', { id, again, seq, from, target, engine: engine ?? null });
export const translateEngines = () => invoke<Engines>('translate_engines');
/** 测试翻译：用表单里（未保存）的值翻译固定短句，返回译文。 */
export const translateTest = (engine: string, baseUrl: string, apiKey: string, model: string, lang: string) =>
  invoke<string>('translate_test', { engine, baseUrl, apiKey, model, lang });
export const translateStatus = (lang: string, source: string | null = null) => invoke<TranslateStatus>('translate_status', { lang, source });
/**
 * 在 windowLabel 窗口里弹出系统的下载语言包确认，等下载结束：`installed` 已下载，`download` 取消了（M26 规则 17）。
 * 确认框弹不出时后端打开“语言与地区”并报错说明。
 */
export const translateDownload = (windowLabel: string, source: string, target: string) =>
  invoke<'installed' | 'download'>('translate_download', { windowLabel, source, target });

export const keyboardLayout = () => invoke<Record<string, string>>('keyboard_layout');
