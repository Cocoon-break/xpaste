import { setUiLanguage, systemLocale } from './api/language';
import { currentLocale, preferredTarget, bindLocale, english, language, languageOf, rememberLanguage, watchSystemLocale } from './locale.ts';
import './styles.css';
import { isFreeMas, isMas, isStore } from './channel';
import { mountPrivacy } from './privacy';
import { storeApi } from './api/store';
import { storeMods, type StorePanel } from './store-ui';
import { stylePickerMods, type StylePicker } from './line-style';
import { qrBlockHTML, qrBoxesHTML, qrIcon, qrOpenable, qrWifi } from './qr';
import { attachConsole, info } from './api/log';
import { pinsToggle } from './api/shot';
import {
  accessibilityGranted, alfredImport, alfredScan, bootstrap, clearHistory, exportLogs, exportSnippets, importSnippets, pickAlfredFile, pickJsonFile, pickSavePath, updateAvailable, updateOpen, matchApps, collagePaste, collagePlan, pinRecord, splitPaste, splitPlan, splitSave, copy, copyMerged, copyTextPlain, countUnpinned, createSnippet, deleteRecords, finishOnboarding, frontendReady, getRecord, hidePanel, hotkeyStatus, installedApps, keyboardLayout,
  ocrProgress, openUrl, overlayBegin, pickFolder, prunePreview, reocr, requestAccessibility, requestScreenCapture, revealFile, saveSettings, saveSnippet, screenCaptureGranted, search, trcardPress,
  setDialogOpen, setSnipByHotkey, setPaused, setPinned, translateEngines, translateDownload, translateRecord, translateStatus, translateTest, undoDelete, updateSnippet,
} from './api/commands';
import {
  onConfirmClear,
  onHotkeyPressed,
  onKeyboardLayoutChanged,
  onOpenSettings,
  onPanelHidden,
  onPanelHideRequested,
  onPanelShown,
  type PanelShown,
  onPausedChanged,
  onRecordAdded,
  onRecordsRemoved,
  onRecordUpdated,
  onSettingsChanged,
  onShotNeedPermission,
  onTranslateDelta,
} from './api/events';
import { lineDragDrop, lineDragHover, lineHangFromPanel, lineHide, lineSideHint, onLineChanged, onLineHangSelected, onProLink, proActivate, proBuy, proDeactivate, proRenew, proSite, proStatus, proTakeLink, proUnbind, type LineView } from './api/line';
import { beltPut, onBeltPutSelected } from './api/belt';
import { mixerDefaults, mixerPut, onMixerPutSelected } from './api/mixer';
import { memeLibraryStats, memeOpen, memeOpenScene, memeTaskOpen, memeTasks, memeTestImage, onMemeBack, onMemeReveal, onMemeTasks, type TaskView } from './api/meme';
import { onTeOff, teOpen, teRecentClear, teRecentStats } from './api/textedit';
import { healthPreview } from './api/health';
import { cellClick, cellHTML, foldSets, gridMove, ofSource, previewHTML, restackOnRemove, taskCellHTML, taskTick, type Arrow, type MemeSource } from './meme-grid';
import { mountRecipes } from './recipes';
import { deviceLine, proCard, proControls, proLine } from './pro-status';
import { popSelect } from './select-pop';
import { installTips } from './tip';
import type { AlfredScan, AppError, Appearance, BoundDevice, CollageOpts, CopyResult, Engines, FileEntry, ImportReport, LineSide, LineStyle, Pace, PanelStyle, PlatformInfo, Recipe, RecordDetail, RecordSummary, RestStyle, Settings, WaterStyle } from './api/types';
import { appCounts, bestApp, freshSug, fromApp, type Sug } from './source';
import { autoCuts, clampCut, defaultCount, isClean, isLong, maxCount, OVERLAP, pieces, snapCut } from './split';
import { bulkVerb, COLLAGE_CHOICES, collageMenuHTML, collageOptsHTML, collagePreviewHTML, mixedReason, parseCollageOpts } from './collage-view';
import { BOLT, COMPACT, compactGroups, compactHeadH, kwTag, rowParts } from './compact';
import { clipboardChanged, copyStatus, copyToast, needsAccessibility } from './copy-status';
import {
  clockFormatter, formatRegion, formatCount, canInlinePlay, esc, FILTERS, FL, fmtBytes, fmtDateTime, fmtDur, fmtInt, hl, hlCode, host, isFav, isHttpUrl, isMeme, isSnip, LABEL, rel, truncate, videoChips,
  type Filter,
} from './format';
import { hotkeyFromEvent, hotkeyHint, hotkeyLabel, isDoubleTap, skipRecording, tapStep, type Tap } from './hotkey';
import { keyAction } from './keymap';
import { alfredHead, alfredNote, copyVerb, escHint, keepHelp, keptNote, exportNote, fileTextHelp, importNote, openLabel, snippetExportName } from './labels';
import { ocrLabel, ocrProgressLabel, snippetHTML } from './ocr-label';
import { searchGate } from './search-gate';
import { expansionConflicts, autoNote, insertAt, keywordError, phHelp, prefixClash } from './snippet-form';
import { LANG_LABEL, invalidateRecordTranslation, requestLanguages, retrySource, canRetryPack, sameLanguage, pairLabel, acceptsDelta, targetFields, otherEngine, staleDelta, translatable, trAfterDelta, trAfterEnd, trBlockHTML, type Engine, type Tr } from './translate';
import { languageHint, nextStep, onboardSteps, type Step } from './onboarding';
import { applyAdded, applyRemoved, applyUpdated } from './records';
import {
  centerWin, clampWin, DAY, followNow, HOUR, layoutBars, minorDayTicks, miniWin, panWin, sameColumns, spanOf, spectrumStat, staggerIndex,
  ticks as winTicks, winLabel, xOf, zoomWin, type Layout, type Win,
} from './spectrum';
import { editApiState, imageApiReady, editClearAsk, editRecentText, MEME_PRESETS, memeCaptionState, type MemeField, type MemeFormat, memePreset, memeStatsText, providerAfterEdit, addIgnored, baseUrlError, formToSettings, healthMinutes, optionFromRetention, parseFrequent, parseLimit, pickerOptions, removeIgnored } from './settings-form';
import { composing, justComposed } from './ime';
import { errorControl, revealsFocus, shownTabTarget } from './settings-tabs';
import {
  armUndo, canUndo, collageable, counts, cycleFilter, ensureSelection, filterMemo, groups, inFilter, isStale, isTextKind, extendRange, kwRank, memeCategory, mergeable, nextSelection, pruneMulti, putOrder, snippetTextChange, tabFilters, UNDO_MS, visible, type FilterMemo, type UndoState,
} from './view';
import { layout, range, ROW_H, scrollTo, topOf, type Cell } from './virtual-list';

const I = {
  text: '<path d="M4 5.5h12M4 10h12M4 14.5h7"/>',
  link: '<path d="M8.5 11.5a3 3 0 0 0 4.2 0l2.6-2.6a3 3 0 0 0-4.2-4.2l-.9.9"/><path d="M11.5 8.5a3 3 0 0 0-4.2 0l-2.6 2.6a3 3 0 0 0 4.2 4.2l.9-.9"/>',
  code: '<path d="M7 6 3 10l4 4M13 6l4 4-4 4"/>',
  image: '<rect x="3" y="4" width="14" height="12" rx="2"/><circle cx="7.5" cy="8.5" r="1.5"/><path d="m4 15 4.5-4.5L12 14l2-2 3 3"/>',
  video: '<rect x="2.5" y="5" width="11" height="10" rx="2"/><path d="m13.5 9 4-2.5v7l-4-2.5"/>',
  file: '<path d="M5 3h6.5L15 6.5V17H5z"/><path d="M11 3v4h4"/>',
  star: '<path d="m10 3 2.1 4.4 4.8.6-3.5 3.3.9 4.7L10 13.8 5.7 16l.9-4.7L3.1 8l4.8-.6z"/>',
  play: '<path d="M7 5v10l8-5z" fill="currentColor"/>',
  search: '<circle cx="9" cy="9" r="5.5"/><path d="m13.2 13.2 3.3 3.3"/>',
  sliders: '<path d="M4 6h8M15.5 6h.5M4 14h.5M8 14h8"/><circle cx="13.5" cy="6" r="1.8"/><circle cx="6.5" cy="14" r="1.8"/>',
  pin: '<path d="M7.5 3h5l-.8 5 2.8 3H5.5l2.8-3z"/><path d="M10 11v6"/>',
  pinFill: '<path d="M7.5 3h5l-.8 5 2.8 3H5.5l2.8-3z" fill="currentColor"/><path d="M10 11v6"/>',
  copy: '<rect x="7" y="7" width="9.5" height="9.5" rx="2"/><path d="M13 7V5a1.5 1.5 0 0 0-1.5-1.5h-6A1.5 1.5 0 0 0 4 5v6.5A1.5 1.5 0 0 0 5.5 13H7"/>',
  check: '<path d="m4.5 10.5 3.5 3.5 7.5-8"/>',
  trash: '<path d="M4 6h12M8 6V4h4v2M6 6l.7 10h6.6L14 6"/>',
  x: '<path d="m5.5 5.5 9 9M14.5 5.5l-9 9"/>',
  open: '<path d="M11 4h5v5M16 4l-7 7M14 11.5V16H4V6h4.5"/>',
  plus: '<path d="M10 4v12M4 10h12"/>',
  spark: '<path d="M10 3v3M10 14v3M3 10h3M14 10h3M5.5 5.5l2 2M12.5 12.5l2 2M14.5 5.5l-2 2M7.5 12.5l-2 2"/>',
  inbox: '<path d="M3 11h4l1 2h4l1-2h4"/><path d="M5 5h10l2 6v4H3v-4z"/>',
  sun: '<circle cx="10" cy="10" r="3.2"/><path d="M10 2.5v1.8M10 15.7v1.8M2.5 10h1.8M15.7 10h1.8M4.7 4.7 6 6M14 14l1.3 1.3M15.3 4.7 14 6M6 14l-1.3 1.3"/>',
  moon: '<path d="M15.5 12.2A6 6 0 0 1 7.8 4.5a6 6 0 1 0 7.7 7.7z"/>',
  chevron: '<path d="m6 12 4-4 4 4"/>',
  // 精简模式（M27）：更多、预览、暂停、完整面板
  more: '<circle cx="5" cy="10" r=".9" fill="currentColor"/><circle cx="10" cy="10" r=".9" fill="currentColor"/><circle cx="15" cy="10" r=".9" fill="currentColor"/>',
  eye: '<path d="M2.5 10s2.8-5.2 7.5-5.2 7.5 5.2 7.5 5.2-2.8 5.2-7.5 5.2S2.5 10 2.5 10z"/><circle cx="10" cy="10" r="2.2"/>',
  pause: '<path d="M7.5 5v10M12.5 5v10"/>',
  panel: '<rect x="2.5" y="4" width="15" height="12" rx="2"/><path d="M9 4v12M9 8h8.5"/>',
  monitor: '<rect x="3" y="4" width="14" height="9.5" rx="1.5"/><path d="M7.5 16.5h5M10 13.5v3"/>',
  // 片段：书签与铅笔（M25 规则 2、6）
  snip: '<path d="M6 3.5h8v13l-4-3-4 3z"/>',
  pencil: '<path d="M4 16l1-4 8-8 3 3-8 8z"/><path d="M11.5 5.5l3 3"/>',
  // 允许自动展开：闪电（M25 规则 14）
  bolt: BOLT,
  // 翻译：“文”与“A”（M26 规则 2）
  // 分割长图：一张图中间一道虚线（M08 分割）
  split: '<rect x="4.5" y="2.5" width="11" height="15" rx="2"/><path d="M4.5 10h11" stroke-dasharray="2 1.8"/>',
  // 钉在屏幕上：一张图加右上角的钉点（M23 规则 9）
  pinscreen: '<rect x="3" y="4.5" width="11" height="11" rx="2"/><circle cx="15" cy="5" r="2.2"/>',
  translate: '<path d="M3 5h7M6.5 3.5V5M8.7 5c-.7 3-2.5 5.2-5.2 6.5M5.2 7.6c.9 1.7 2.3 2.9 4 3.6"/><path d="m10.5 16.5 3-7.5 3 7.5M11.6 14h3.8"/>',
  // 挂到晾衣绳：衣架
  hang: '<path d="M8 5.5a2 2 0 1 1 2 2V9"/><path d="M10 9 3 14.5h14z"/>',
  // 放上传送带：带子上两个箱子（同设置里传送带那一行；向下的箭头像下载，不用）
  belt: '<rect x="2.5" y="12.5" width="15" height="4" rx="2"/><rect x="4.5" y="6" width="4.5" height="4" rx="1"/><rect x="11" y="6" width="4.5" height="4" rx="1"/>',
  // 放进搅拌机：量杯
  cup: '<path d="M5.5 4h9l-1.2 8.5H6.7z"/><path d="M6.7 12.5h6.6l.7 3.5H6z"/><path d="M8 8.5h4"/>',
  // 改字：T 和一支笔
  editText: '<path d="M4 5.5V4h9v1.5M8.5 4v9M6.5 13h4"/><path d="m12.2 15.9 4.6-4.6 1.5 1.5-4.6 4.6-2 .5z"/>',
  // 做表情包：笑脸
  smile: '<circle cx="10" cy="10" r="7"/><path d="M7 11.8c.8 1 1.8 1.5 3 1.5s2.2-.5 3-1.5"/><path d="M7.6 8h.01M12.4 8h.01" stroke-width="2.2"/>',
};
const svg = (n: keyof typeof I, cls = '') =>
  `<svg class="ic ${cls}" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${I[n]}</svg>`;
document.querySelectorAll<HTMLElement>('[data-icon]').forEach((el) => {
  el.innerHTML = svg(el.dataset.icon as keyof typeof I);
  el.style.display = 'inline-grid';
});

const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector<T>(s)!;
const root = document.documentElement;
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
installTips();
const EASE_ENTER = 'cubic-bezier(.22,1,.36,1)', EASE_MOVE = 'cubic-bezier(.25,1,.5,1)', EASE_SPRING = 'cubic-bezier(.34,1.56,.64,1)';
const fx = (el: Element | null, kf: Keyframe[], opts: KeyframeAnimationOptions) => {
  if (el && !reduced.matches) el.animate(kf, opts);
};
// 先关过渡再改状态（键盘触发、重建后定位）
const instantly = (el: HTMLElement, on: boolean, fn: () => void) => {
  if (on) el.setAttribute('data-instant', '');
  fn();
  if (on) {
    void el.offsetWidth;
    el.removeAttribute('data-instant');
  }
};
const timeFormatter = () => clockFormatter(formatRegion());
let hf = timeFormatter();
bindLocale(() => { hf = timeFormatter(); });

// —— 元素 ——
const win = $('#win'), list = $('#list'), rowsEl = $('#rows'), ind = $('#ind'), q = $<HTMLInputElement>('#q'), clearQ = $('#clearQ');
const tabs = $('#tabs'), tabsBase = $('#tabsBase'), tabsOver = $('#tabsOver');
const ptype = $('#ptype'), pbody = $('#pbody'), pmeta = $('#pmeta'), countEl = $('#count');
const pinBtn = $<HTMLButtonElement>('#pinBtn'), copyBtn = $<HTMLButtonElement>('#copyBtn'), pactEl = $('.pact');
const trBtn = $<HTMLButtonElement>('#trBtn'), splitBtn = $<HTMLButtonElement>('#splitBtn'), pinScreenBtn = $<HTMLButtonElement>('#pinScreenBtn'), splitBack = $<HTMLButtonElement>('#splitBack');
const delBtn = $<HTMLButtonElement>('#delBtn'), saveSnipBtn = $<HTMLButtonElement>('#saveSnipBtn'), editSnipBtn = $<HTMLButtonElement>('#editSnipBtn');
const snipBar = $('#snipBar');
const moreMenu = $('#moreMenu'), coMenu = $('#coMenu'), moreBtn = $('#moreBtn'), qChip = $('#qChip'), pausedPill = $('#pausedPill');
const menu = $('#menu'), mOpen = $<HTMLButtonElement>('[data-m="open"]'), toastEl = $('#toast'), toastMsg = $('#toastMsg'), undoBtn = $<HTMLButtonElement>('#undoBtn'), toastAct = $<HTMLButtonElement>('#toastAct'), pauseBtn = $('#pauseBtn');
const spBars = $('#spBars'), spTrack = $('#spTrack'), spBeam = $('#spBeam'), spTip = $('#spTip');
const spMini = $('#spMini'), spPresets = $('#spPresets');
// “表情包”分类的网格（列表区换成它）与状态栏
const memesEl = $('#memes'), memeGridEl = $('#memeGrid'), memeAddEl = $<HTMLButtonElement>('#memeAdd'), memeTasksEl = $('#memeTasks'), memeSrcEl = $('#memeSrc'), statusbar = $('.statusbar');

// —— 状态 ——
const S = {
  records: new Map<number, RecordSummary>(),
  filter: 'all' as Filter,
  q: '',
  matchIds: null as Map<number, number> | null,
  /** 命中来自识别文字时的片段：显示在列表元信息行最前 */
  snippets: new Map<number, { text: string; qr: boolean }>(),
  // 拼音命中的原汉字：高亮用它代替查询词
  marks: new Map<number, string>(),
  /** 来源胶囊：只看来自这个应用的记录（M29）；隐藏面板时清空 */
  app: null as string | null,
  /** 搜索框右侧的建议“只看 xx · n 条” */
  sug: null as Sug | null,
  sel: null as number | null,
  /** Shift 连选的锚点：从这一行连到当前行（M25 规则 6）；多选里没有它时以当前选中行为锚点 */
  anchor: null as number | null,
  /** 多选（M25 规则 6，所有分类）：空或至少 2 条，插入顺序就是合并粘贴的先后 */
  multi: new Set<number>(),
  detail: null as RecordDetail | null,
  undo: null as UndoState,
  removing: new Set<number>(),
  menuFor: null as number | null,
  newId: null as number | null,
  shown: false,
  settings: {} as Settings,
  platform: {} as PlatformInfo,
  paused: false,
  /** macOS 已授权辅助功能 / Windows：Enter 直接粘贴 */
  canPaste: false,
  /** 两种翻译方式能不能用：唤起时、保存设置后取（M26 规则 16）；没取到时不显示换用按钮 */
  engines: null as Engines | null,
  cells: [] as Cell[],
  total: 0,
  /** “表情包”网格上方的筛选：全部 / 做好的 / AI 出的 */
  memeSrc: 'all' as MemeSource,
  /** 网格里摊开的那一套（套编号）；点套外的格子、切走分类、面板隐藏时收回 */
  openSet: null as string | null,
  /** AI 任务列表（后端整份发来，新的在前），网格里“＋ 做一个”后面每个一格 */
  memeTasks: [] as TaskView[],
  /** 当前可见条数，供 aria-setsize */
  count: 0,
  /** 晾衣绳：不含晾衣绳的版本 available 为 false，挂钩按钮、已挂刻线与“Pro”标签都不出现 */
  line: { available: false, edit: false, pro: { state: 'unavailable' }, notes: [], hung: [], hotkey: '', style: { rope: 'jute', thick: 'mid', peg: 'plastic', paper: 'parch', edge: 'auto' }, on: true, side: 'top', pinned: false, leaveMs: 350, hookX: null, recovered: false, canBuy: false } as LineView,
};
const menuOpen = () => menu.dataset.open === 'true' || moreMenu.dataset.open === 'true' || coMenu.dataset.open === 'true';

// —— 随状态变化的文案 ——
const undoHint = $('#undoHint'), escHintEl = $('#escHint');
const paintUndoHint = () => (undoHint.hidden = !canUndo(S.undo, Date.now()));
// macOS 看辅助功能权限（bootstrap 后取一次，每次唤起刷新），Windows 恒能粘贴
async function paintVerb() {
  S.canPaste = S.platform.os !== 'macos' || (await accessibilityGranted().catch(() => false));
  paintVerbLabels();
}
function paintVerbLabels() {
  const v = copyVerb(S.canPaste);
  document.querySelectorAll<HTMLElement>('[data-verb]').forEach((e) => (e.textContent = (e.dataset.verb ?? '') + v));
  rowsEl.querySelectorAll<HTMLElement>('[data-qa="copy"]').forEach((b) => (b.title = v));
}

// —— 数据视图 ——
const favMin = () => S.settings.frequentMinUses;
// 关掉表情包制作时表情包整个不出现（搜索里也没有），数据保留；网格里再按“全部 / 做好的 / AI 出的”筛
const memeShown = (r: RecordSummary) => !isMeme(r) || (memeOn() && (S.filter !== 'meme' || ofSource(r, S.memeSrc)));
const listed = () => fromApp(visible(S.records, S.filter, S.matchIds, favMin(), S.q, S.settings), S.app).filter(memeShown);
/** 网格里看得见的格子：一套收成一格（搜索时不叠） */
// 正在删的一叠显示的那一张不画，这一叠立刻换成下一张；别的正在删的格子照常画（带 is-removing 淡出）
const restack = new Set<number>();
const memeCells = (v: RecordSummary[]) =>
  foldSets(v.filter((r) => !restack.has(r.id)).map((r) => ({ id: r.id, set: r.meme?.set ?? null, r })), S.openSet, S.matchIds !== null);
/** 看得见的记录；网格里是看得见的格子（方向键、Mod+1–9、↩ 都按它算，选中一叠就是显示的那一张） */
const vis = () => (memeGrid() ? memeCells(listed()).map((c) => c.item.r) : listed());
/** 当前分类下、不看搜索词的记录：建议的条数与胶囊下的总数都按它算（M29 规则 1、3） */
const inCategory = () => [...S.records.values()].filter((r) => inFilter(r, S.filter, favMin(), false));
const matches = (r: RecordSummary) => memeShown(r) && inFilter(r, S.filter, favMin(), S.matchIds !== null) && (S.matchIds === null || S.matchIds.has(r.id)) && (S.app === null || (r.app?.name === S.app && !isSnip(r)));
const rowEl = (id: number | null) => (id === null ? null : document.getElementById('opt-' + id));
const source = (r: RecordSummary) => r.app?.name || '未知来源';
/** 行、选中光标与预览标签的类型色：片段统一用片段色（M25 规则 2），表情包用同一个品红 */
const typeOf = (r: RecordSummary) => (isSnip(r) ? 'snip' : isMeme(r) ? 'meme' : r.kind);
/** 片段和表情包是用户自己的东西，不算历史：不画在频谱上 */
const isLib = (r: RecordSummary) => isSnip(r) || isMeme(r);
/** 分类栏里有“表情包”；在这个分类里列表区换成网格 */
const memeTab = () => memeCategory(S.line.available, S.settings.memeEnabled, compact());
const memeGrid = () => S.filter === 'meme' && memeTab();
const modKey = () => (S.platform.os === 'macos' ? '⌘' : 'Ctrl');
/** 精简模式（M27）：根元素 data-style 换布局，行更矮 */
const compact = () => S.settings.panelStyle === 'compact';
const rowH = () => (compact() ? COMPACT.row : ROW_H);
// 精简行只有一行：标题加淡色补充，命中图中文字时标题换成命中片段（M27 规则 4、5）
/** 高亮用的词：片段靠关键词命中时名字、内容不标（标在关键词标签上，M25 规则 12） */
const hlTerm = (r: RecordSummary) => (kwRank(r, S.q, S.settings) < 2 ? '' : S.marks.get(r.id) ?? S.q);
const titleHTML = (r: RecordSummary) => {
  const mono = r.kind === 'code' && !isSnip(r) ? ' mono' : '';
  if (!compact()) {
    // 片段名字后面跟关键词标签
    const kw = kwTag(r, S.q, true, S.settings);
    return kw ? `<div class="title kwt"><span class="t">${hl(r.title, hlTerm(r), S.settings)}</span>${kw}</div>` : `<div class="title${mono}">${hl(r.title, hlTerm(r), S.settings)}</div>`;
  }
  const p = rowParts(r, { style: S.settings, q: S.q, mark: S.marks.get(r.id), snippet: S.snippets.get(r.id)?.text });
  return `<div class="title${p.rev ? ' rev' : ''}">${p.ocr ? '<span class="ocr-tag">图中文字</span>' : ''}<span class="t${mono}">${p.title}</span>${p.kw}${p.extra ? `<span class="cx">${p.extra}</span>` : ''}</div>`;
};
const idxLabel = (i: number) => (!compact() ? String(i + 1) : S.platform.os === 'macos' ? `⌘${i + 1}` : `Ctrl+${i + 1}`);
const newSnipHTML = () => `<button class="btn sm new-snip" type="button" data-act="new">${svg('plus')}新建片段<kbd>${modKey()} N</kbd></button>`;

/** 多选里的顺序（1 起），就是合并粘贴的先后（M09 规则 8）；不在多选里为空 */
const multiN = (r: RecordSummary) => (S.multi.has(r.id) ? String([...S.multi].indexOf(r.id) + 1) : '');
const thumb = (r: RecordSummary) =>
  r.kind === 'image' && r.thumb
    ? `<span class="thumb" data-n="${multiN(r)}"><img src="${esc(r.thumb)}" alt="" width="36" height="36">${r.ocrState === 1 ? '<span class="ocr-badge" aria-hidden="true">T</span>' : ''}</span>`
  : r.kind === 'video' && r.thumb ? `<span class="thumb" data-n="${multiN(r)}"><img src="${esc(r.thumb)}" alt="" width="36" height="36"><span class="play">${svg('play')}</span></span>`
  : `<span class="thumb" data-n="${multiN(r)}">${svg(r.kind)}${r.kind === 'file' && r.ocrState === 1 ? '<span class="ocr-badge" aria-hidden="true">T</span>' : ''}</span>`;

const metaLine = (r: RecordSummary) => {
  // 片段：内容摘要 + 用过 N 次，不显示来源与时间（M25 规则 2）
  if (r.meme) return r.meme.source === 'ai' ? 'AI 出的' : '做好的';
  const parts = r.snippetBody !== null ? [`<span class="snip-of">${hl(r.snippetBody, hlTerm(r), S.settings)}</span>`, formatCount('used', r.uses)]
    : [...(S.app === null ? [esc(source(r))] : []), rel(r.copiedAt), r.kind === 'video' && r.durationSec !== null ? fmtDur(r.durationSec) : fmtBytes(r.size)];
  if (isFav(r, favMin())) parts.push(`<span class="uses">${formatCount('used', r.uses)}</span>`);
  // 命中来自图中文字时片段放最前：它是这一行出现在结果里的原因，放末尾在常见宽度下关键词会被省略号截掉
  const snip = S.snippets.get(r.id);
  if (snip) parts.unshift(`<span class="snip">${snip.qr ? '二维码' : '识别文字'}中含“${snippetHTML(snip.text, S.marks.get(r.id) ?? S.q, S.settings)}”</span>`);
  if (r.qrCount > 0) parts.push(`<span class="qrtag">${qrIcon}二维码${r.qrCount > 1 ? ' ' + r.qrCount : ''}</span>`);
  return parts.join(' · ');
};

const rowHTML = (r: RecordSummary, i: number, stagger: boolean, isNew = r.id === S.newId, hung = lineOn() && S.line.hung.includes(r.id)) => `
    <div class="item${isNew ? ' is-new' : ''}${S.removing.has(r.id) ? ' is-removing' : ''}${S.multi.has(r.id) ? ' is-multi' : ''}${stagger && i < 12 ? ' stg' : ''}" data-id="${r.id}" style="--i:${i}">
      <div class="row" role="option" id="opt-${r.id}" aria-selected="false" aria-posinset="${i + 1}" aria-label="${esc(r.title)}，${isSnip(r) ? `片段，${r.snippetKeyword ? `关键词 ${esc(r.snippetKeyword)}，` : ''}` : isMeme(r) ? '表情包，' : ''}${LABEL[r.kind]}${S.snippets.has(r.id) ? `，${S.snippets.get(r.id)!.qr ? '二维码' : '识别文字'}中含“${esc(S.snippets.get(r.id)!.text)}”` : ''}${hung ? '，已挂在晾衣绳上' : ''}" data-type="${typeOf(r)}">
        <div class="row-in">
          ${thumb(r)}
          <div class="main">
            ${titleHTML(r)}
            <div class="meta">${metaLine(r)}</div>
          </div>
          <div class="tail">
            ${hung ? '<span class="hung" role="img" aria-label="已挂在晾衣绳上"></span>' : ''}${r.pinned ? `<span class="pin-mark">${svg('pinFill')}</span>` : ''}${i < 9 ? `<kbd class="idx">${idxLabel(i)}</kbd>` : ''}
            <span class="qa" aria-hidden="true">
              ${isSnip(r) ? `<button type="button" tabindex="-1" data-qa="edit" title="编辑片段">${svg('pencil')}</button>`
                : isMeme(r) ? '' : `<button type="button" tabindex="-1" data-qa="pin" title="${r.pinned ? '取消置顶' : '置顶'}">${svg(r.pinned ? 'pinFill' : 'pin')}</button>`}
              ${lineOn() && !isMeme(r) ? `<button type="button" tabindex="-1" data-qa="hang" title="挂到晾衣绳">${svg('hang')}</button>` : ''}
              ${beltOn() && !isMeme(r) ? `<button type="button" tabindex="-1" data-qa="belt" title="放上传送带">${svg('belt')}</button>` : ''}
              ${mixerOn() && r.kind !== 'video' && !isMeme(r) ? `<button type="button" tabindex="-1" data-qa="mixer" data-tip="放进搅拌机">${svg('cup')}</button>` : ''}
              ${memeOn() && memeable(r) ? `<button type="button" tabindex="-1" data-qa="meme" data-tip="做表情包">${svg('smile')}</button>` : ''}
              ${editOn() && textEditable(r) ? `<button type="button" tabindex="-1" data-qa="editText" data-tip="改字 ${modKey()} G">${svg('editText')}</button>` : ''}
              <button type="button" tabindex="-1" data-qa="copy" title="${copyVerb(S.canPaste)}">${svg('copy')}</button>
            </span>
          </div>
        </div>
      </div>
    </div>`;

/** 总数（M25 规则 2）：“片段”分类是片段数，“全部”搜索时是历史数加片段数，其余是历史数 */
function setCount(n: number) {
  const c = counts(S.records, favMin());
  // 有来源胶囊时分母是这个应用在当前分类下的条数（M29 规则 3）
  const total = S.app !== null ? fromApp(inCategory(), S.app).length : S.filter === 'snip' ? c.snip : S.filter === 'meme' ? c.meme
    : S.filter === 'all' && S.matchIds ? c.all + c.snip + (memeOn() ? c.meme : 0) : c.all;
  // 精简模式只在有搜索词或分类标签时显示“N 条”（M27 规则 7）
  const html = !compact() ? `${fmtInt(n)}<small>/ ${fmtInt(total)}</small>` : S.q.trim() || S.filter !== 'all' || S.app !== null ? formatCount('items', n) : '';
  if (countEl.innerHTML === html) return;
  countEl.innerHTML = html;
  fx(countEl, [{ transform: 'translateY(6px)', opacity: 0, filter: 'blur(3px)' }, { transform: 'none', opacity: 1, filter: 'blur(0)' }], { duration: 260, easing: EASE_ENTER });
}

let bootError = '';
function emptyHTML() {
  if (bootError) return `<div class="empty"><span class="ring">${svg('inbox')}</span><p>无法读取历史记录：${esc(bootError)}</p></div>`;
  const qq = S.q.trim(), f = S.filter;
  // 来源胶囊下搜不到：说明是在哪个应用里没找到，给一个按钮去掉胶囊再搜同一个词（M29 规则 4）
  if (S.app !== null) {
    return qq
      ? `<div class="empty"><span class="ring">${svg('search')}</span><p>${esc(S.app)} 的记录里没有“${esc(qq)}”</p><button class="btn sm" type="button" data-act="widen">在全部来源里搜索“${esc(qq)}”</button></div>`
      : `<div class="empty"><span class="ring">${svg('inbox')}</span><p>没有来自 ${esc(S.app)} 的${f === 'all' ? '' : FL[f]}记录</p><button class="btn sm" type="button" data-act="reset">清除搜索与筛选</button></div>`;
  }
  const msg = qq ? `没有匹配“${esc(qq)}”的${f === 'all' ? '' : FL[f]}记录`
    : f === 'fav' ? `还没有常用记录。同一条内容复制 ${favMin()} 次以上就会出现在这里`
    : f === 'snip' ? '还没有片段。在历史记录上右键“存为片段…”，或在设置里新建'
    : `还没有${f === 'all' ? '' : FL[f]}记录，复制一次就会出现在这里`;
  return `<div class="empty"><span class="ring">${svg(qq ? 'search' : f === 'fav' ? 'star' : 'inbox')}</span><p>${msg}</p>
      ${f === 'snip' && !qq ? newSnipHTML() : qq || f !== 'all' ? '<button class="btn sm" type="button" data-act="reset">清除搜索与筛选</button>' : ''}</div>`;
}

// —— 虚拟列表 ——
// 只渲染 range() 内的 cell；按 key 复用元素，HTML 不变时只改位置，悬停与动画类不闪。
// 一次性的入场类（stg、is-new）不计入比较，之后的重绘不会打断动画
type Painted = { el: HTMLElement; h: string; top: number };
let painted = new Map<string, Painted>();
// cell 的 top 相对 .list-inner，滚动容器还有上内边距（“片段”吸顶栏在滚动区外，不占视口）
const padTop = () => parseFloat(getComputedStyle(list).paddingTop) || 0;
// 正在删除的行收起后，它下方的 cell 显示位置上移一行（设计 9.4）。原型靠 grid 收起把邻居推上去，
// 这里 .vrow 绝对定位，位置显式算：S.cells 不变，删除计时器到点重排时 layout 给出的 top 与这里一致。
// 滚到底时重排会把 scrollTop 夹紧到新的最大值（原型是收起过程中逐渐夹紧）：超出的 over 让所有 cell
// 先下移 over，重排后浏览器夹紧 scrollTop 正好落到同一画面
type Gone = { tops: number[]; over: number };
const goneOf = (): Gone => {
  const tops = [...S.removing].flatMap((id) => topOf(S.cells, id) ?? []);
  // 删除后的最大滚动量不小于 0：不满一屏（或溢出不足）时不夹紧
  const over = tops.length ? Math.max(0, list.scrollTop - Math.max(0, list.scrollHeight - tops.length * rowH() - list.clientHeight)) : 0;
  return { tops, over };
};
const shiftUp = (top: number, g: Gone) => top + g.over - g.tops.filter((t) => t < top).length * rowH();
const shownTop = (id: number) => {
  const t = topOf(S.cells, id);
  return t === undefined ? t : shiftUp(t, goneOf());
};
// 复制光扫：记住开始时间，行被事件重绘整行替换时在新元素上接着扫（负的 animation-delay）
const BEAM_MS = 760;
let beam = { id: -1, t0: 0 };
function paintBeam(row: HTMLElement | null) {
  const left = beam.t0 + BEAM_MS - performance.now();
  if (!row || left <= 0 || reduced.matches) return;
  row.style.setProperty('--beam-at', `${Math.round(left - BEAM_MS)}ms`);
  row.classList.add('beam');
}
/** `glide`：已渲染的元素位置变了就用这条 transition 过去（插入 / 删除时下方的行补位）；transitionend 后清掉。
 *  `glideBusy`：元素正在补位途中（连续删除）时改用它，不再空停一段延迟 */
// 多选时行尾快捷按钮收起、Esc 提示改成取消选择（M25 规则 6）；多选的每次变化都会走 paintRows 或空列表
const multiBar = $('#multiBar'), multiBarText = $('#multiBarText');
/** 多选里的记录，按选中顺序 */
const multiRecords = () => [...S.multi].map((id) => S.records.get(id)).filter((r): r is RecordSummary => !!r);
const multiUnit = (rs: RecordSummary[]) => (rs.length && rs.every(isSnip) ? '个片段' : '条');
function paintMultiUi() {
  list.classList.toggle('multi', S.multi.size >= 2);
  const rs = multiRecords(), bulk = rs.length >= 2;
  multiBar.hidden = !bulk;
  if (bulk) {
    const verb = bulkVerb(rs), ok = verb !== null;
    multiBarText.textContent = verb === 'collage' ? `已选 ${rs.length} 张图片 · ` : ok ? `已选 ${rs.length} ${multiUnit(rs)}` : `已选 ${rs.length} ${multiUnit(rs)}，含图片或文件`;
    const mb = multiBar.querySelector<HTMLButtonElement>('[data-bulk="merge"]')!;
    mb.disabled = !ok;
    mb.firstChild!.textContent = verb === 'collage' ? '拼接' : `合并${copyVerb(S.canPaste)}`;
  }
  escHintEl.textContent = escHint(!!S.q, S.multi.size >= 2, S.app !== null);
}
function paintRows({ stagger = false, glide = '', glideBusy = '' } = {}) {
  paintMultiUi();
  const [a, b] = range(S.cells, list.scrollTop - padTop(), list.clientHeight);
  const next = new Map<string, Painted>();
  const gone = goneOf();
  if (reduced.matches) glide = '';
  for (let i = a; i < b; i++) {
    const c = S.cells[i];
    const r = c.kind === 'row' ? S.records.get(c.id) : undefined;
    if (c.kind === 'row' && !r) continue;
    const key = c.kind === 'head' ? 'h' + c.name : 'r' + c.id;
    const h = r && c.kind === 'row' ? rowHTML(r, c.index, false, false)
      : c.kind === 'head' ? headHTML(c) : '';
    let p = painted.get(key);
    if (!p) {
      const el = document.createElement('div');
      el.className = 'vrow';
      p = { el, h: '', top: NaN };
    }
    const fresh = !!r && (stagger || r.id === S.newId);
    if (r && c.kind === 'row' && fresh) p.el.innerHTML = rowHTML(r, c.index, stagger);
    else if (p.h !== h) p.el.innerHTML = h;
    if (r && (fresh || p.h !== h)) {
      const row = p.el.querySelector<HTMLElement>('.row');
      // 新记录弹入：旧 WebKit 没有 @starting-style，用 WAAPI 兜底
      if (r.id === S.newId) {
        fx(row, [{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: EASE_ENTER, delay: 60, fill: 'backwards' });
        fx(row, [{ transform: 'translateY(-12px) scale(.97)' }, { transform: 'none' }], { duration: 520, easing: EASE_SPRING, delay: 60, fill: 'backwards' });
      }
      if (r.id === beam.id) paintBeam(row);
    }
    p.h = h;
    // 条数一变全部行都会变，放在 HTML 里会让每次增删整表替换
    if (r) p.el.querySelector('.row')?.setAttribute('aria-setsize', String(S.count));
    const y = shiftUp(c.top, gone);
    // 位置不变时不动 transition：不会有 transitionend 来清它；位置变了但这次不补位，清掉残留的过渡
    if (p.top !== y) p.el.style.transition = glide && p.el.isConnected ? (p.el.style.transition && glideBusy) || glide : '';
    p.top = y;
    p.el.style.transform = `translateY(${y}px)`;
    // ponytail: 新元素追加在末尾，DOM 顺序不严格等于视觉顺序；行不可聚焦，读屏走 aria-activedescendant
    if (!p.el.isConnected) rowsEl.append(p.el);
    next.set(key, p);
  }
  for (const [k, p] of painted) if (!next.has(k)) p.el.remove();
  painted = next;
  markSel();
}
rowsEl.addEventListener('transitionend', (e) => {
  const t = e.target as HTMLElement;
  if (t.classList.contains('vrow')) t.style.transition = '';
});

// aria-activedescendant 只指向已渲染的行
function markSel() {
  if (memeGrid()) return markMemeSel();
  rowsEl.querySelectorAll('.row[aria-selected="true"]').forEach((r) => r.setAttribute('aria-selected', 'false'));
  const r = rowEl(S.sel);
  r?.setAttribute('aria-selected', 'true');
  q.setAttribute('aria-activedescendant', r ? r.id : '');
}

// 精简模式的组标题：有片段组时是小标题，否则是置顶后的一条细线（M27 规则 6）
function headHTML(c: Extract<Cell, { kind: 'head' }>) {
  if (!compact()) return `<div class="ghead" role="presentation" id="gh${c.gi}">${esc(c.name)}<span>${c.count}</span></div>`;
  return c.h === COMPACT.label ? `<div class="glabel" role="presentation">${esc(c.name)}</div>` : '<div class="rule" role="presentation"></div>';
}

let paintRaf = 0;
const schedulePaint = () => {
  if (!paintRaf) paintRaf = requestAnimationFrame(() => {
    paintRaf = 0;
    paintRows();
  });
};

function renderList({ scroll = false, stagger = false, base = 0, glide = '' } = {}) {
  if (paintMemeMode()) return renderMemes();
  const v = vis();
  S.count = v.length;
  setCount(v.length);
  // 多选只留可见的（搜索、删除之后）；“片段”分类只有一个分组，组名换成吸顶栏（M25 规则 2）
  if (S.multi.size) S.multi = pruneMulti(S.multi, new Map(v.map((r) => [r.id, r])));
  const snip = S.filter === 'snip';
  snipBar.hidden = !snip || !v.length;
  $('#snipCount').textContent = String(v.length);
  rowsEl.style.setProperty('--base', base + 'ms');
  if (!v.length) {
    S.cells = [];
    S.total = 0;
    painted.clear();
    rowsEl.style.height = '';
    rowsEl.innerHTML = emptyHTML();
    paintMultiUi();
    select(null);
    return;
  }
  if (compact()) {
    const gs = compactGroups(v, S.filter);
    ({ cells: S.cells, total: S.total } = layout(gs, !snip, COMPACT.row, (gi) => compactHeadH(gs, gi)));
  } else ({ cells: S.cells, total: S.total } = layout(groups(v, S.filter), !snip));
  rowsEl.querySelector('.empty')?.remove();
  rowsEl.style.height = S.total + 'px';
  paintRows({ stagger, glide });
  S.sel = ensureSelection(v, S.sel);
  // 补位时选中光标跟着选中行一起滑
  select(S.sel, { scroll, glide: !!glide, fade: false, indDur: 300, indEase: EASE_ENTER });
}
const ENTER_GLIDE = `transform 300ms ${EASE_ENTER}`;

// 选中光标：独立一层滑动，内容即时
let indShown = false;
function moveInd({ instant = false, dur = 130, ease = EASE_MOVE }: { instant?: boolean; dur?: number; ease?: string } = {}) {
  const r = S.sel === null ? undefined : S.records.get(S.sel);
  const t = r ? shownTop(r.id) : undefined;
  if (!r || t === undefined) {
    ind.style.opacity = '0';
    indShown = false;
    return;
  }
  ind.dataset.type = typeOf(r);
  const d = instant || !indShown || reduced.matches ? 0 : dur;
  ind.style.transition = `transform ${d}ms ${ease}, opacity 160ms ease`;
  ind.style.transform = `translateY(${t}px)`;
  ind.style.opacity = '1';
  indShown = true;
}

// pan：用户直接的选中动作（方向键、数字键、点行、点光柱、删除失败回滚）才给，放大态下把窗外的记录移到窗口中间（设计 §4.4）
type SelectOpts = { scroll?: boolean; glide?: boolean; instant?: boolean; fade?: boolean; indDur?: number; indEase?: string; pan?: 'instant' | 'smooth' };
function select(id: number | null, { scroll = false, glide = true, instant = false, fade = true, indDur, indEase, pan }: SelectOpts = {}) {
  const changed = S.sel !== id;
  S.sel = id;
  if (memeGrid()) {
    markMemeSel();
    return renderPreview(changed && fade && !instant);
  }
  // 没有选中项（列表空了）时不留一块空的预览（M27 规则 8）
  if (id === null) setPeek(false);
  const top = id === null ? undefined : shownTop(id);
  if (scroll && top !== undefined) {
    const st = scrollTo(top + padTop(), rowH(), list.scrollTop, list.clientHeight);
    // 先同步滚动并重绘，保证 aria-activedescendant 指向的行已在 DOM 中
    if (st !== list.scrollTop) {
      list.scrollTop = st;
      paintRows();
    }
  }
  markSel();
  moveInd({ instant: !glide || instant, dur: indDur, ease: indEase });
  renderPreview(changed && fade && !instant);
  const r = id === null ? undefined : S.records.get(id);
  // 片段不在频谱上（M25 规则 8），不移窗口。24 小时外的记录不移窗口，光束隐藏。setWin 的重绘已按 smooth 摆好光束：再画一次会让同一帧里先 0ms 后 360ms，键盘出窗也滑
  if (pan && spWin && r && !isLib(r) && r.copiedAt >= spNow - DAY && xOf(spWin, r.copiedAt, spNow) === null) setWin(centerWin(r.copiedAt, spanOf(spWin), spNow), pan === 'smooth');
  else paintSpectrumSel(!instant);
}

// 多选变了：不到 2 条不算多选；重绘行上的勾与预览（批量预览或单条）
function setMulti() {
  if (S.multi.size < 2) S.multi.clear();
  paintRows();
  renderPreview();
}
// 鼠标多选（“片段”分类，M25 规则 6）：Mod 点击切换，Shift 点击从选中行连选到这一行；之后选中跟到这一行
const anchorOf = () => (S.anchor !== null && S.multi.has(S.anchor) ? S.anchor : S.sel);
function multiTo(id: number, range: boolean) {
  const v = vis().filter((r) => !S.removing.has(r.id));
  const anchor = anchorOf();
  if (range && anchor !== null) {
    S.anchor = anchor;
    S.multi = new Set(extendRange(v, anchor, id));
  } else {
    if (!S.multi.size && S.sel !== null) S.multi.add(S.sel);
    if (!S.multi.delete(id)) S.multi.add(id);
    S.anchor = id;
  }
  if (S.multi.size < 2) S.multi.clear();
  paintRows();
  select(id, { indDur: 180 });
}
// 键盘上下移动；extend（“片段”分类里 Shift + ↑ / ↓）把当前行和移到的那行加进多选，不带 Shift 的移动退出多选（M25 规则 6）
function move(d: 1 | -1, instant: boolean, extend = false) {
  if (memeGrid()) return memeStep(d > 0 ? 'ArrowDown' : 'ArrowUp');
  const v = vis().filter((r) => !S.removing.has(r.id));
  if (!v.length) return;
  const i = v.findIndex((r) => r.id === S.sel);
  const n = Math.max(0, Math.min(v.length - 1, i + d));
  const had = S.multi.size;
  if (extend) {
    // 从锚点连到移到的这一行：往回按会把多出来的收回（M25 规则 6）
    const anchor = anchorOf();
    if (anchor !== null) {
      S.anchor = anchor;
      S.multi = new Set(extendRange(v, anchor, v[n].id));
    }
    if (S.multi.size < 2) S.multi.clear();
  } else S.multi.clear();
  if (extend || had) paintRows();
  select(v[n].id, { scroll: true, instant, pan: 'instant' });
}

function setPin(on: boolean, instant: boolean) {
  const sw = pinBtn.querySelector<HTMLElement>('.swap')!, st = on ? 'b' : 'a';
  if (sw.dataset.state === st) return;
  instantly(sw, instant, () => {
    sw.dataset.state = st;
  });
  pinBtn.setAttribute('aria-pressed', String(on));
  pinBtn.setAttribute('aria-label', on ? '取消置顶' : '置顶');
}

// 精简模式的预览盖在列表上（M27 规则 8）：内容就是右侧预览，选中变了它跟着变；没有选中时不开
function setPeek(on: boolean) {
  if (on && S.sel === null) return;
  win.dataset.peek = String(on);
  if (on) $('#peekKey').textContent = q.value ? `${modKey()} Y` : '空格';
  else {
    // 预览里在播的视频跟着停；焦点在预览里时交还搜索框
    pbody.querySelectorAll('video').forEach((v) => v.pause());
    if (pbody.closest('.preview')!.contains(document.activeElement)) q.focus({ preventScroll: true });
  }
}
// 精简搜索框只写“搜索”（M27 规则 3）
const qPlaceholder = (style: PanelStyle = S.settings.panelStyle) =>
  S.app !== null ? ([...S.app].length > 8 ? '只在这个应用里搜索' : `在 ${S.app} 的记录里搜索`)
  : snipMode() ? (style === 'compact' ? '名字或关键词' : '搜索片段名字或关键词…')
  : style === 'compact' ? '搜索' : '搜索内容或来源应用，例如“会议”或 Figma…';
/** 在“片段”分类：搜索框换成片段色、书签图标，占位文字改成搜片段（M25 规则 13） */
const snipMode = (): boolean => S.filter === 'snip';
const qIcon = $('.search > [data-icon]');
function paintSearchMode() {
  const m = snipMode() ? 'snip' : 'search';
  win.dataset.mode = snipMode() ? 'snip' : '';
  if (qIcon.dataset.icon !== m) {
    qIcon.dataset.icon = m;
    qIcon.innerHTML = svg(m);
  }
  q.setAttribute('aria-label', snipMode() ? '搜索片段' : '搜索剪切板历史');
  q.placeholder = qPlaceholder();
}
function setStyleRoot(style: PanelStyle) {
  root.dataset.style = style;
  q.placeholder = qPlaceholder(style);
}

// —— 来源筛选（M29）——
const qApp = $('#qApp'), qSug = $<HTMLButtonElement>('#qSug');
const appIconOf = (name: string) => {
  for (const r of S.records.values()) if (r.app?.name === name && r.app.icon) return r.app.icon;
  return null;
};
const setAppIcon = (host: HTMLElement, name: string) => {
  const img = host.querySelector('img')!, src = appIconOf(name);
  img.hidden = !src;
  if (src) img.src = src;
};
function paintApp() {
  qApp.hidden = S.app === null;
  if (S.app !== null) {
    qApp.title = `只看来自 ${S.app} 的记录`;
    qApp.children[1].textContent = S.app;
    setAppIcon(qApp, S.app);
  }
  qSug.hidden = S.sug === null;
  if (S.sug) {
    qSug.title = `只看来自 ${S.sug.app} 的记录`;
    qSug.querySelector('.nm')!.textContent = `只看 ${S.sug.app}`;
    qSug.querySelector('small')!.textContent = formatCount('items', S.sug.n);
    setAppIcon(qSug, S.sug.app);
  }
  q.placeholder = qPlaceholder();
  escHintEl.textContent = escHint(!!S.q, S.multi.size >= 2, S.app !== null);
}
// 建议：输入对得上某个应用名（名字、全拼、首字母，由后端比对）时，取当前分类下记录最多的一个；序号丢弃先发后到的结果
let sugSeq = 0, sugKey = '';
function updateSug(v: string) {
  const t = v.trim(), key = `${S.app}\n${S.filter}\n${t}`;
  // 输入事件立即调一次（不等搜索节流），随后 runSearch 再调时同一份输入不重发
  if (key === sugKey) return;
  sugKey = key;
  const seq = ++sugSeq;
  const done = (s: Sug | null) => {
    if (seq !== sugSeq) return;
    S.sug = s;
    paintApp();
  };
  if (S.app !== null || !t) return done(null);
  const c = appCounts(inCategory());
  if (!c.size) return done(null);
  matchApps(t, [...c.keys()]).then((names) => {
    const b = bestApp(names, c);
    done(b && { ...b, q: t });
  }, () => done(null));
}
/** 设置或去掉来源胶囊；`clearQuery`：Tab 接受建议、点预览里的来源时，输入的字换成胶囊 */
function setApp(app: string | null, clearQuery: boolean) {
  if (S.app === app) return;
  S.app = app;
  S.sug = null;
  sugKey = '';
  S.multi.clear();
  if (clearQuery) q.value = '';
  paintApp();
  void runSearch(q.value);
  q.focus();
}
// 换面板样式（M27 规则 1）：窗口尺寸由后端 apply_style 改，这里换布局并按新行高重排
function applyStyle(style: PanelStyle) {
  setStyleRoot(style);
  setPeek(false);
  closeMenu(false);
  renderTabs(true);
  renderList({ scroll: true });
  moveInd({ instant: true });
}

// —— 预览 ——
const missingText = () => '原文件已移动或删除';
const unplayableText = () => '无法在预览中播放这个格式';

/** `failed`：WebView 实际播放出错后，按不可播放重绘。 */
function videoHTML(d: RecordDetail, failed = false): string {
  const f = d.files[0], v = d.video, w = v?.w ?? 0, h = v?.h ?? 0, src = v?.src ?? null;
  const playable = !failed && src !== null && canInlinePlay(f.ext);
  const pic = d.thumb
    ? `<img src="${esc(d.thumb)}" alt=""${w && h ? ` width="${w}" height="${h}"` : ''}>`
    : `<span class="poster-blank" style="aspect-ratio:${w && h ? `${w}/${h}` : '16/9'}"></span>`;
  const inner = pic + (playable ? `<span class="play">${svg('play')}</span>` : '')
    + (d.durationSec !== null ? `<span class="dur">${fmtDur(d.durationSec)}</span>` : '');
  const poster = playable
    ? `<button type="button" class="poster" data-play aria-label="播放“${esc(d.title)}”">${inner}</button>`
    : `<div class="poster">${inner}</div>`;
  const chips = v ? videoChips(v).map((c) => `<span class="chip">${esc(c)}</span>`).join('') : '';
  const note = src === null ? missingText() : playable ? '' : unplayableText();
  return `<figure class="p-video">${poster}<figcaption>${esc(f.name)}</figcaption>${chips ? `<div class="chips">${chips}</div>` : ''}${note ? `<div class="fpath">${note}</div>` : ''}</figure>`;
}

/** 所有已处理的图片都可重新识别。结果到达时只替换 .ocr-slot，不重绘图片。 */
function ocrBlockHTML(d: RecordDetail): string {
  const st = d.ocrState;
  if (!st) return '';
  const act = st === 1
    ? '<button class="btn sm" type="button" data-ocr="copy">复制文字</button><button class="btn sm" type="button" data-ocr="translate">翻译</button>'
    : '';
  return `<details class="ocr-block"><summary>图中文字 <span class="muted">${esc(ocrLabel(st, d.ocrText))}</span></summary><div class="ocr-actions">${act}<button class="btn sm" type="button" data-ocr="again">重新识别</button></div>${st === 1 ? `<pre class="ocr-text">${esc(d.ocrText ?? '')}</pre>` : ''}</details>`;
}

// 片段内容里认识的占位符（M25 规则 15）：预览里标出来
const PH = /(\{(?:cursor|clipboard|date|time)\})/;
const phHTML = (t: string, each: (s: string) => string) => t.split(PH).map((p, i) => (i % 2 ? `<span class="ph">${p}</span>` : each(p))).join('');
function bodyHTML(d: RecordDetail, snip = false): string {
  const text = d.text ?? '';
  const ph = (t: string, each: (s: string) => string) => (snip ? phHTML(t, each) : each(t));
  const trunc = d.truncated ? '<p class="trunc">仅显示前 200 KB，复制时为完整内容</p>' : '';
  switch (d.kind) {
    case 'text':
      return `<div class="p-text">${ph(text, esc)}</div>${trunc}`;
    case 'link': {
      const h = host(text);
      // 链接判定按去掉首尾空白的文字，库里存的是原文
      const u = text.trim();
      const href = isHttpUrl(u) ? ` href="${esc(u)}" target="_blank" rel="noopener noreferrer"` : '';
      return `<div class="p-link"><div class="lk-card"><span class="lk-fav">${esc((h.replace(/^www\./, '')[0] || '?').toUpperCase())}</span><div><div class="lk-title">${esc(d.linkTitle || h)}</div><div class="lk-host">${esc(h)}</div></div></div>
          <a${href}>${esc(text)} ${svg('open')}</a>
          <div class="chips">${u.startsWith('https:') ? '<span class="chip ok">HTTPS</span>' : '<span class="chip">HTTP</span>'}<span class="chip">${esc(h)}</span></div></div>`;
    }
    case 'code':
      return `<pre class="p-code" translate="no"><code>${text.split('\n').map((l) => `<span class="ln">${ph(l, hlCode) || ' '}</span>`).join('')}</code></pre>${trunc}`;
    case 'image': {
      const im = d.image;
      if (!im) return `<div class="p-empty">${missingText()}</div>`;
      const wh = im.w && im.h ? ` width="${im.w}" height="${im.h}"` : '';
      // 二维码区块在图片上方：长图时不用滚到底才看到码的内容；文字区块仍在图片下方（M22 规则 14）
      return `<div class="qr-slot">${qrBlockHTML(d.qr, svg)}</div><figure class="p-img"><span class="qr-wrap"><img src="${esc(im.src)}"${wh} alt="${esc(d.title)}"><span class="qr-boxes">${qrBoxesHTML(d.qr)}</span></span></figure><div class="ocr-slot">${ocrBlockHTML(d)}</div>`;
    }
    case 'video':
    case 'file': {
      const reveal = openLabel('file', true, S.platform.os)!;
      const row = (f: FileEntry, i: number) => `<div class="p-file"><span class="big">${svg(d.kind)}</span><div><div class="fname">${esc(f.name)}</div><code class="fpath">${esc(f.path)}</code>
          <div class="chips">${f.ext ? `<span class="chip">${esc(f.ext.toUpperCase())}</span>` : ''}${d.kind === 'video' && d.durationSec !== null ? `<span class="chip">${fmtDur(d.durationSec)}</span>` : ''}<span class="chip">${fmtBytes(f.size)}</span></div>
          ${d.kind === 'file' ? `<div><button class="btn sm" type="button" data-reveal="${i}"${f.exists ? '' : ' disabled'}>${reveal}</button></div>` : ''}
          ${f.exists ? '' : `<div class="fpath">${missingText()}</div>`}</div></div>`;
      // 视频：第一个文件用封面卡片（点击才建 <video>，掠过时不加载），其余沿用文件行
      if (d.kind === 'video' && d.files[0]) return videoHTML(d) + d.files.slice(1).map((f, i) => row(f, i + 1)).join('');
      // 文件列表里的图片也识别文字：区块挂在文件行之后（没识别过的文件记录 ocrBlockHTML 为空）
      return d.files.map(row).join('') + (d.kind === 'file' ? `<div class="ocr-slot">${ocrBlockHTML(d)}</div>` : '');
    }
  }
}

function metaHTML(r: RecordSummary, d: RecordDetail | null) {
  // 片段没有来源与复制时间，换成上次使用（M25 规则 4）
  // 片段有关键词时信息栏第一项是关键词（M25 规则 12）
  const meta: [string, string][] = isSnip(r) ? [...(r.snippetKeyword ? [['关键词', r.snippetKeyword] as [string, string]] : []), ['上次使用', fmtDateTime(r.copiedAt)]] : [['来源', source(r)], ['复制于', fmtDateTime(r.copiedAt)]];
  meta.push(['大小', fmtBytes(r.size)], ['使用', formatCount('times', r.uses)]);
  if (r.kind === 'video' && r.durationSec !== null) meta.push(['时长', fmtDur(r.durationSec)]);
  if (d) {
    const t = d.text ?? '', more = d.truncated ? '+' : '';
    if (r.kind === 'text') meta.push(['字符', fmtInt([...t].length) + more]);
    if (r.kind === 'code') meta.push(['行数', fmtInt(t.split('\n').length) + more]);
    if (r.kind === 'image' && d.image?.w) meta.push(['尺寸', `${d.image.w} × ${d.image.h}`]);
    if (r.kind === 'link') meta.push(['域名', host(t)]);
  }
  // 有文字时字数来自详情：摘要已变成 1 而详情还没重取到时先不显示
  // 重新识别进行中（状态 0 且预览里还留着区块）信息栏与区块标题一致写“识别中…”
  const reocrNow = r.ocrState === 0 && bodyFor === r.id && !!pbody.querySelector('.ocr-block');
  // 文件记录里夹着图片时也识别：不含图片的文件记录状态永远是 0，不显示字段
  const ocrable = r.kind === 'image' || (r.kind === 'file' && r.ocrState !== 0);
  if (ocrable && (r.ocrState !== 1 || d?.ocrText)) meta.push(['文字', reocrNow ? '识别中…' : ocrLabel(r.ocrState, d?.ocrText)]);
  // “来源”可点：只看这个应用（M29 规则 2）
  return meta.map(([k, v]) => k === '来源' && r.app?.name
    ? `<div><dt>${k}</dt><dd><button class="src-btn" type="button" data-act="src" title="只看来自 ${esc(v)} 的记录">${esc(v)}</button></dd></div>`
    : `<div><dt>${k}</dt><dd${k === '关键词' ? ' class="mono"' : ''} title="${esc(v)}">${esc(v)}</dd></div>`).join('');
}

// 摘要立即渲染；正文异步取详情，序号过期的结果丢弃。同一条只取一次（摘要更新只刷新头部与信息栏）
// 最近 20 条详情缓存，命中时同步渲染；记录更新、删除、面板隐藏时作废
let detailSeq = 0, bodyFor: number | null = null;
const details = new Map<number, RecordDetail>();
// 片段的名字大字放在正文最上方，高亮与列表标题一致（M25 规则 4）
// 有关键词时名字下面一行写关键词，允许自动展开的接着写“自动展开”，总开关关着时注明（M25 规则 12、14）
const snipNameHTML = (r: RecordSummary) => `<h3 class="p-snip-name">${hl(r.title, hlTerm(r), S.settings)}</h3>`
  + (r.snippetKeyword ? `<p class="p-snip-kw">关键词 ${kwTag(r, S.q, false, S.settings)}${r.snippetAuto ? ` · <span class="on">${svg('bolt')}自动展开${S.settings.autoExpand ? '' : '（设置里没打开）'}</span>` : ''}</p>` : '');
// 表情包的预览：大图用原文件（会动），按钮在正文里
const memeBodyHTML = (r: RecordSummary, d: RecordDetail | null) =>
  previewHTML(r, { nameHTML: hl(r.title, S.marks.get(r.id) ?? S.q, S.settings), src: d?.image?.src ?? null, w: d?.image?.w ?? 0, h: d?.image?.h ?? 0, verb: copyVerb(S.canPaste), mod: modKey() });
function showBody(d: RecordDetail | null, fade: boolean) {
  S.detail = d;
  pbody.style.opacity = pbody.style.filter = '';
  const cur = d && S.records.get(d.id);
  // 译文区块挂在正文最后：文本、代码在原文之后，图片、文件在图中文字之后（M26 规则 3）
  pbody.innerHTML = d && cur && isMeme(cur) ? memeBodyHTML(cur, d)
    : d ? (cur && isSnip(cur) ? snipNameHTML(cur) : '') + bodyHTML(d, !!cur && isSnip(cur)) + `<div class="tr-slot">${trSlotHTML(d)}</div>` : '';
  pbody.scrollTop = 0;
  if (cur) pmeta.innerHTML = isMeme(cur) ? '' : metaHTML(cur, d);
  paintSplitBtn();
  if (fade) fx(pbody, [{ opacity: 0.35, transform: 'translateY(4px)', filter: 'blur(2px)' }, { opacity: 1, transform: 'none', filter: 'blur(0)' }], { duration: 180, easing: EASE_ENTER });
}
// 多选图片拼接（M09 规则 8）：选项记在本机，预览每次向后端要排版；序号作废过期结果
const COLLAGE_KEY = 'xpaste.collageOpts';
let collageOpts: CollageOpts = (() => { try { return parseCollageOpts(localStorage.getItem(COLLAGE_KEY)); } catch { return parseCollageOpts(null); } })();
let collageSeq = 0;
const imageSrc = (id: number): Promise<string> =>
  Promise.resolve(details.get(id) ?? getRecord(id)).then((d) => d?.image?.src ?? '');
function paintCollage(ids: number[]) {
  const seq = ++collageSeq;
  const stage = $('#coStage'), size = $('#coSize'), go = $<HTMLButtonElement>('#coGo');
  Promise.all([collagePlan(ids, collageOpts), Promise.all(ids.map(imageSrc))]).then(
    ([plan, srcs]) => {
      if (seq !== collageSeq) return;
      stage.innerHTML = collagePreviewHTML(plan, srcs, Math.max(120, pbody.clientWidth - 32), 230, collageOpts.gap ? collageOpts.bg : 'none');
      size.textContent = `拼成 ${plan.w} × ${plan.h} px`;
      go.disabled = false;
    },
    (err: AppError) => {
      if (seq !== collageSeq) return;
      stage.innerHTML = '';
      size.textContent = err.message;
      go.disabled = true;
    },
  );
}
/** 选项条点击：只在拼接预览里出现 */
function setCollageOpt(co: string, v: string) {
  const o = { ...collageOpts };
  if (co === 'layout') o.layout = v as CollageOpts['layout'];
  else if (co === 'gap') o.gap = Number(v) as CollageOpts['gap'];
  else if (co === 'fit') o.fit = v === 'fit';
  else if (co === 'bg') o.bg = v as CollageOpts['bg'];
  collageOpts = o;
  try { localStorage.setItem(COLLAGE_KEY, JSON.stringify(o)); } catch { /* 记不住就算了 */ }
  renderPreview();
}
// 长图分割（M08 分割）：进入后预览区换成切口编辑；切到别的记录、搜索重排选中变了即退出
type SplitState = { id: number; w: number; h: number; src: string; bands: [number, number][]; n: number; cuts: number[]; overlap: 0 | 40; busy: boolean };
let split: SplitState | null = null;
let splitSeq = 0;
const SPLIT_W = 110;
/** 头部“分割”按钮：只对已取到详情、够长的单张图片出现 */
function paintSplitBtn() {
  const d = S.detail, r = S.sel === null ? undefined : S.records.get(S.sel);
  splitBtn.hidden = !(r && S.multi.size < 2 && d && d.id === r.id && d.image && isLong(d.image.w, d.image.h));
}
const setSplitUi = (on: boolean) => {
  $('.preview').toggleAttribute('data-split', on);
  splitBack.hidden = !on;
};
function enterSplit(id: number) {
  const seq = ++splitSeq;
  Promise.resolve(details.get(id) ?? getRecord(id)).then((d) => (d?.image ? splitPlan(id).then((p) => ({ d, p })) : null)).then(
    (x) => {
      if (!x || seq !== splitSeq || S.sel !== id || S.multi.size >= 2) return;
      const n = defaultCount(x.p.w, x.p.h);
      split = { id, w: x.p.w, h: x.p.h, src: x.d.image!.src, bands: x.p.bands, n, cuts: autoCuts(x.p.h, x.p.bands, n), overlap: 0, busy: false };
      setSplitUi(true);
      paintSplit();
    },
    (err: AppError) => toast(err.message, { icon: 'copy' }),
  );
}
function exitSplit() {
  ++splitSeq;
  split = null;
  setSplitUi(false);
  bodyFor = null;
  renderPreview();
}
function paintSplit() {
  const sp = split;
  if (!sp) return;
  const k = SPLIT_W / sp.w, ps = pieces(sp.h, sp.cuts, sp.overlap, sp.bands), bad = ps.some((p) => p.bad), top = pbody.scrollTop;
  const verb = copyVerb(S.canPaste);
  splitBtn.hidden = true;
  ptype.innerHTML = `<span class="tchip" data-type="image">${svg('image')}分割长图</span><span class="chip">${sp.w} × ${sp.h}</span>`;
  pmeta.innerHTML = '';
  pbody.style.opacity = pbody.style.filter = '';
  pbody.innerHTML = `<div class="split"><div class="longimg" id="spImg" style="height:${sp.h * k}px"><img src="${esc(sp.src)}" alt="" draggable="false">
      ${sp.overlap ? sp.cuts.map((y) => `<div class="ov" style="top:${(y - sp.overlap) * k}px;height:${sp.overlap * k}px"></div>`).join('') : ''}
      ${sp.cuts.map((y, i) => `<div class="cut${isClean(y, sp.bands) ? '' : ' bad'}" data-i="${i}" style="top:${y * k}px" title="拖动调整切口"></div>`).join('')}</div>
    <div class="sp-side"><div class="sp-tools"><span>张数</span><span class="stepper"><button type="button" data-sp="dec" aria-label="少一张"${sp.n <= 2 ? ' disabled' : ''}>−</button><span>${sp.n}</span><button type="button" data-sp="inc" aria-label="多一张"${sp.n >= maxCount(sp.h) ? ' disabled' : ''}>+</button></span>
      <span></span><label class="chk"><button type="button" class="sw" role="switch" aria-checked="${!!sp.overlap}" data-sp="ov"></button>相邻两张重叠 ${OVERLAP} px</label></div>
      <div class="pieces">${ps.map((p, i) => `<div class="piece${p.bad ? ' bad' : ''}"><b>${i + 1}</b><div class="pv"><img src="${esc(sp.src)}" alt="" style="top:${(-p.y0 * 40) / sp.w}px"></div><span>${sp.w} × ${Math.round(p.y1 - p.y0)}${p.bad ? '　<span class="warn">会切开文字</span>' : ''}</span></div>`).join('')}</div></div></div>
    <div class="sp-foot"><span class="sp-state${bad ? ' warn' : ''}">${bad ? '有切口会切开文字' : '切口都在空白处'}</span><button class="btn" type="button" data-sp="save"${sp.busy ? ' disabled' : ''}>存到截图文件夹</button><button class="btn primary" type="button" data-sp="paste"${sp.busy ? ' disabled' : ''}>${verb} ${sp.n} 张<kbd>Enter</kbd></button></div>`;
  pbody.scrollTop = top;
}
function splitRun(paste: boolean) {
  const sp = split;
  if (!sp || sp.busy) return;
  sp.busy = true;
  paintSplit();
  const cuts = sp.cuts.map(Math.round), n = sp.n, fin = () => split === sp && ((sp.busy = false), paintSplit());
  if (paste) {
    splitPaste(sp.id, cuts, sp.overlap, true).then(
      (res) => {
        fin();
        const msg = res.result === 'pasted' ? `已粘贴 ${n} 张图片` : res.result === 'copied' ? `已复制 ${n} 张图片` : copyStatus(res, S.platform.os);
        toast(msg, { icon: clipboardChanged(res) ? 'copy' : 'check', action: needsAccessibility(res) ? { label: '前往授权', run: () => void requestAccessibility().catch((e: AppError) => toast(e.message, { icon: 'copy' })) } : undefined });
      },
      (err: AppError) => (fin(), toast(err.message, { icon: 'copy' })),
    );
  } else {
    splitSave(sp.id, cuts, sp.overlap).then(
      (names) => (fin(), toast(`已存到截图文件夹：${names[0]} 等 ${names.length} 张`)),
      // 后端的 FileMissing 文案带“无法粘贴”，存盘时按种类换成规格文案
      (err: AppError) => (fin(), toast(err.kind === 'fileMissing' ? missingText() : err.message, { icon: 'copy' })),
    );
  }
}
pbody.addEventListener('click', (e) => {
  const sp = split, a = (e.target as Element).closest<HTMLElement>('[data-sp]')?.dataset.sp;
  if (!sp || !a) return;
  if (a === 'inc' || a === 'dec') {
    sp.n = Math.max(2, Math.min(maxCount(sp.h), sp.n + (a === 'inc' ? 1 : -1)));
    sp.cuts = autoCuts(sp.h, sp.bands, sp.n);
    paintSplit();
  } else if (a === 'ov') {
    sp.overlap = sp.overlap ? 0 : OVERLAP;
    paintSplit();
  } else splitRun(a === 'paste');
});
// 拖动切口：过程中实时吸附与夹住，只改这一条线；松手后整体重画（每张的范围、红色提示）
pbody.addEventListener('pointerdown', (e) => {
  const sp = split, c = (e.target as Element).closest<HTMLElement>('.cut'), img = $('#spImg');
  if (!sp || !c || !img || e.button !== 0) return;
  e.preventDefault();
  c.setPointerCapture(e.pointerId);
  c.classList.add('drag');
  const i = Number(c.dataset.i), k = SPLIT_W / sp.w, y0 = img.getBoundingClientRect().top;
  const mv = (ev: PointerEvent) => {
    const y = snapCut(clampCut(i, (ev.clientY - y0) / k, sp.cuts, sp.h), sp.bands, k);
    sp.cuts[i] = clampCut(i, y, sp.cuts, sp.h);
    c.style.top = sp.cuts[i] * k + 'px';
    c.classList.toggle('bad', !isClean(sp.cuts[i], sp.bands));
  };
  const up = () => {
    c.removeEventListener('pointermove', mv);
    c.removeEventListener('pointerup', up);
    c.removeEventListener('pointercancel', up);
    if (split === sp) paintSplit();
  };
  c.addEventListener('pointermove', mv);
  c.addEventListener('pointerup', up);
  c.addEventListener('pointercancel', up);
});
pinScreenBtn.addEventListener('click', () => S.sel !== null && pinScreen(S.sel));
splitBtn.addEventListener('click', () => S.sel !== null && enterSplit(S.sel));
splitBack.addEventListener('click', exitSplit);
function renderPreview(fade = false) {
  // 预览重画会换掉拼接选项按钮：开着的选项弹层没了锚点，先收起
  if (coMenu.dataset.open === 'true') closeMenu(false);
  const r = S.sel === null ? undefined : S.records.get(S.sel);
  // 分割中选中的记录没变就不动；变了（切记录、多选、被删）即退出
  if (split) {
    if (S.sel === split.id && S.multi.size < 2) return;
    ++splitSeq;
    split = null;
    setSplitUi(false);
    bodyFor = null;
  }
  // 头部按钮（M25 规则 4）：历史是置顶、存为片段、删除、复制；片段是编辑、删除、复制。多选时只剩删除（规则 6）
  const bulk = S.multi.size >= 2, snip = !!r && isSnip(r);
  const rs = bulk ? multiRecords() : [], canMerge = bulk && bulkVerb(rs) !== null;
  [pinBtn, copyBtn, delBtn, saveSnipBtn, editSnipBtn].forEach((b) => (b.disabled = !r || (bulk && b !== delBtn && !(b === copyBtn && canMerge))));
  pinBtn.hidden = saveSnipBtn.hidden = snip;
  // 表情包的按钮（接着改、删除、粘贴）在预览正文里，没有信息栏；网格里没选中时也不放历史的按钮
  pactEl.hidden = pmeta.hidden = memeGrid() || (!bulk && !!r && isMeme(r));
  // 翻译入口只对可翻译的单条记录出现（M26 规则 1）
  trBtn.hidden = $('#trHint').hidden = !r || bulk || !translatable(r);
  pinScreenBtn.hidden = $('#pinScreenHint').hidden = !r || bulk || r.kind !== 'image';
  editSnipBtn.hidden = !snip;
  paintSplitBtn();
  if (bulk && collageable(rs)) {
    ++detailSeq;
    bodyFor = null;
    S.detail = null;
    $('#selHint').textContent = `已选 ${rs.length} 张图片`;
    ptype.innerHTML = `<span class="tchip" data-type="image">${svg('image')}已选 ${rs.length} 张图片</span>`;
    pbody.style.opacity = pbody.style.filter = '';
    pbody.innerHTML = `<div class="bulk">${collageOptsHTML(collageOpts, svg)}<div class="co-stage" id="coStage"></div>
      <div class="co-foot"><span class="co-size" id="coSize">正在排版…</span><button class="btn danger" type="button" data-bulk="del">${svg('trash')}删除 ${rs.length} 条</button><button class="btn primary" type="button" data-bulk="merge" id="coGo" disabled>拼接并${copyVerb(S.canPaste)}<kbd>Enter</kbd></button></div></div>`;
    pmeta.innerHTML = '';
    paintCollage(rs.map((x) => x.id));
    return;
  }
  if (bulk) {
    // 批量预览：列出名字，删除与取消选择；离开多选时重取正文
    ++detailSeq;
    bodyFor = null;
    S.detail = null;
    // 按选中顺序列出，就是合并粘贴的先后（M09 规则 8）；图片、文件不能合并，列在里面但变淡
    const n = rs.length, unit = multiUnit(rs), allSnip = rs.every(isSnip), bad = rs.filter((x) => !mergeable([x])).length;
    $('#selHint').textContent = `已选 ${n} ${unit}`;
    ptype.innerHTML = `<span class="tchip" data-type="${allSnip ? 'snip' : 'all'}">${svg(allSnip ? 'snip' : 'copy')}已选 ${n} ${unit}</span>`;
    pbody.style.opacity = pbody.style.filter = '';
    pbody.innerHTML = `<div class="bulk"><ol>${rs.map((x) => `<li class="${mergeable([x]) ? '' : 'no'}">${esc(x.title)}${mergeable([x]) ? '' : `（${LABEL[x.kind]}，不能合并）`}</li>`).join('')}</ol>
      <p class="help">${rs.some((x) => x.kind === 'image') && rs.some((x) => isTextKind(x.kind)) ? mixedReason(rs) : bad ? english ? formatCount('cannotMerge', bad) : `选中的 ${n} ${unit}里有 ${bad} 条图片、视频或文件，不能合并粘贴` : `按上面的顺序，每条之间一个换行，作为纯文本${copyVerb(S.canPaste)}一次`}</p>
      <div class="row-act"><button class="btn primary" type="button" data-bulk="merge" ${canMerge ? '' : 'disabled'}>${rs.some((x) => x.kind === 'image') && rs.some((x) => isTextKind(x.kind)) ? '拼接图片' : `合并${copyVerb(S.canPaste)} ${n} ${unit}`}<kbd>Enter</kbd></button><button class="btn danger" type="button" data-bulk="del">${svg('trash')}删除 ${n} ${unit}</button><button class="btn" type="button" data-bulk="clear">取消选择</button></div>
      <p class="help">删除后 5 秒内可以撤销。${allSnip ? '片段只能在这里删除，“清空历史”不会动它们。' : ''}</p></div>`;
    pmeta.innerHTML = '';
    return;
  }
  $('#selHint').textContent = r ? `已选中：${truncate(r.title, 18)}` : '没有选中的记录';
  if (!r) {
    ++detailSeq;
    bodyFor = null;
    S.detail = null;
    ptype.innerHTML = '';
    pmeta.innerHTML = '';
    pbody.style.opacity = pbody.style.filter = '';
    pbody.innerHTML = '<div class="p-empty">在左侧选择一条记录查看完整内容</div>';
    return;
  }
  // 表情包只标“表情包”，不再标“图片”
  ptype.innerHTML = isMeme(r) ? `<span class="tchip" data-type="meme">${svg('smile')}表情包</span>`
    : (snip ? `<span class="tchip" data-type="snip">${svg('snip')}片段</span>` : '')
      + `<span class="tchip" data-type="${r.kind}">${svg(r.kind)}${LABEL[r.kind]}</span>`
      + (isFav(r, favMin()) ? `<span class="tchip" data-type="fav">${svg('star')}常用</span>` : '')
      + (r.lang ? `<span class="chip">${esc(r.lang)}</span>` : '');
  setPin(r.pinned, true);
  pmeta.innerHTML = isMeme(r) ? '' : metaHTML(r, S.detail?.id === r.id ? S.detail : null);
  if (bodyFor === r.id && isMeme(r)) {
    // 搜索词、用过次数变了：只换名字与元信息，大图不重载（动图不从头播）
    const d = S.detail?.id === r.id ? S.detail : null, tmp = document.createElement('div');
    tmp.innerHTML = memeBodyHTML(r, d);
    for (const c of ['.mnm', '.mmt']) pbody.querySelector(c)?.replaceWith(tmp.querySelector(c)!);
    return;
  }
  if (bodyFor === r.id) {
    // 搜索词变了、选中没变：只换名字的高亮
    const nm = pbody.querySelector('.p-snip-name');
    if (nm && snip) {
      pbody.querySelector('.p-snip-kw')?.remove();
      nm.outerHTML = snipNameHTML(r);
    }
    return;
  }
  bodyFor = r.id;
  const seq = ++detailSeq;
  const hit = details.get(r.id);
  if (hit) return showBody(hit, fade);
  S.detail = null;
  // 新头部不配旧正文：旧正文先压暗，详情到达后替换（需要动画时浮入）
  pbody.style.opacity = '.35';
  pbody.style.filter = 'blur(2px)';
  getRecord(r.id).then(
    (d) => {
      if (isStale(seq, detailSeq)) return;
      // 请求途中这条记录更新过，到达的详情可能是旧的：照常显示但不进缓存
      if (d && S.records.get(d.id) === r) {
        details.delete(d.id);
        details.set(d.id, d);
        if (details.size > 20) details.delete(details.keys().next().value!);
      }
      showBody(d, fade);
      // 请求途中识别状态变了（那次 record-updated 因详情未到没能刷新）：补取一次
      if (d && (S.records.get(d.id)?.ocrState !== d.ocrState || S.records.get(d.id)?.qrCount !== d.qr.length)) refreshOcr(d.id);
    },
    (e: AppError) => {
      if (isStale(seq, detailSeq)) return;
      bodyFor = null;
      pbody.style.opacity = pbody.style.filter = '';
      pbody.innerHTML = '<div class="p-empty">在左侧选择一条记录查看完整内容</div>';
      void info(`get_record 失败 id=${r.id} kind=${e.kind}`);
    },
  );
}

// 正在预览的图片识别状态变了：只重取详情，换掉信息栏与图中文字区块，图片元素不动。
// 区块展开状态保留；焦点在区块里时交给新区块的标题，区块没了交还搜索框；待识别（0）时不动已有区块
let ocrSeq = 0;
function refreshOcr(id: number) {
  const seq = ++ocrSeq;
  getRecord(id).then(
    (d) => {
      if (seq !== ocrSeq || !d || bodyFor !== id || S.detail?.id !== id || split) return;
      S.detail = d;
      // 二维码晚于预览识别出来：只换框与区块，保留展开状态与焦点
      const qslot = pbody.querySelector('.qr-slot');
      if (qslot && qslot.querySelectorAll('.qr-item').length !== d.qr.length) {
        const had = qslot.contains(document.activeElement), open = qslot.querySelector('details')?.open ?? true;
        pbody.querySelector('.qr-boxes')!.innerHTML = qrBoxesHTML(d.qr);
        qslot.innerHTML = qrBlockHTML(d.qr, svg);
        const det = qslot.querySelector('details');
        if (det) det.open = open;
        if (had) (det?.querySelector('summary') ?? q).focus({ preventScroll: true });
      }
      const slot = pbody.querySelector('.ocr-slot');
      // 重新识别中（0）：区块已显示“识别中…”并收起了操作，保持原样，展开状态与焦点留到最终结果
      if (slot && !(d.ocrState === 0 && slot.querySelector('.ocr-block'))) {
        const had = slot.contains(document.activeElement), open = !!slot.querySelector('details')?.open;
        slot.innerHTML = ocrBlockHTML(d);
        const det = slot.querySelector('details');
        if (det) det.open = open;
        if (had) (det?.querySelector('summary') ?? q).focus({ preventScroll: true });
      }
      // 识别文字变了，库里的译文已作废：译文区块跟着详情重绘
      paintTr(id);
      const cur = S.records.get(id);
      if (cur) pmeta.innerHTML = metaHTML(cur, d);
    },
    (e: AppError) => void info(`get_record 失败 id=${id} kind=${e.kind}`),
  );
}

// —— 翻译（M26 规则 2–4）——
// 进行中与本次会话的结果按记录 id 存着：切走不取消请求，回来时照常显示；没有时用详情里存库的译文
const trs = new Map<number, Tr>();
// 每条记录最近一次请求的序号与指定的方式：翻译中换用后，被接替的请求迟到的结果与增量据此丢掉（M26 规则 16）
const trReq = new Map<number, { n: number; want?: Engine; source?: string; target?: string }>();
let trN = 0;
function savedTranslation(d?: RecordDetail | null): Tr | undefined {
  if (!d?.translation) return;
  const lang = d.translationLang ?? '';
  const pair = d.translationSource && lang ? { source: d.translationSource, target: lang, state: 'ready' as const } : undefined;
  return {text: d.translation, lang, pair, engine: d.translationEngine ?? '', state: 'done'};
}
const trOf = (id: number, d = S.detail?.id === id ? S.detail : details.get(id)): Tr | undefined =>
  trs.get(id) ?? savedTranslation(d);
function trSlotHTML(d: RecordDetail): string {
  const t = trOf(d.id, d);
  return t ? trBlockHTML(t, d.kind === 'code', S.engines && otherEngine(t.engine, S.engines)) : '';
}
// 取两种方式的可用性；变了才重画译文区块（换用按钮跟着出现或消失）
function refreshEngines() {
  void translateEngines().then(
    (e) => {
      const changed = JSON.stringify(e) !== JSON.stringify(S.engines);
      S.engines = e;
      if (changed && S.detail) paintTr(S.detail.id);
    },
    (e: AppError) => void info(`读取翻译方式失败 kind=${e.kind}`),
  );
}
// 本次请求会用的方式，规则同后端：指定的 > 存库译文的方式 > 设置（设置为系统翻译但本机用不了时用 AI）。
// 只用于翻译中先标出方式与失败时的标注；第一段增量到了以增量为准（M26 规则 16）
function trTagFor(id: number, engine?: Engine): string {
  if (isMas) return 'system';
  const d = S.detail?.id === id ? S.detail : details.get(id);
  const stored = d?.translation ? d.translationEngine : null;
  const sys = S.engines?.system ?? S.platform.os === 'macos';
  const e = engine ?? (stored === 'system' ? 'system' : stored?.startsWith('openai:') ? 'openai'
    : S.settings.translateEngine !== 'openai' && sys ? 'system' : 'openai');
  return e === 'system' ? 'system' : `openai:${S.settings.translateModel.trim()}`;
}
// 只换 .tr-slot，原文与图中文字不动；焦点在区块里时交给新区块的按钮，翻译中没有按钮就交还搜索框
function paintTr(id: number) {
  const d = S.detail;
  const slot = d?.id === id && bodyFor === id ? pbody.querySelector('.tr-slot') : null;
  if (!d || !slot) return;
  const had = slot.contains(document.activeElement);
  slot.innerHTML = trSlotHTML(d);
  if (had) (slot.querySelector<HTMLElement>('[data-tr]') ?? q).focus({ preventScroll: true });
}
// 预览滚到让译文区块可见：区块比可视区高时让顶部可见（减少动态效果时直接跳过去，M20）
function revealTr(id: number) {
  const b = bodyFor === id ? pbody.querySelector('.tr-block') : null;
  if (!b) return;
  const pr = pbody.getBoundingClientRect(), br = b.getBoundingClientRect(), pad = 14;
  const d = br.bottom > pr.bottom - pad ? Math.min(br.bottom - pr.bottom + pad, br.top - pr.top - pad) : br.top < pr.top ? br.top - pr.top - pad : 0;
  if (d) pbody.scrollBy({ top: d, behavior: reduced.matches ? 'auto' : 'smooth' });
}
// 设置已开着时停在原来的标签（M26 规则 19）
const openSettingsAt = (tab: string) => {
  const i = stTabs.findIndex((t) => t.id === tab);
  if (!dlg.classList.contains('is-shown') && i >= 0) stTab = i;
  openSettings();
};
const openTrSettings = () => openSettingsAt('st-tab-translate');
function invalidateTranslations(next: Settings, systemChanged = false) {
  if (!systemChanged && S.settings.translatePrimary === next.translatePrimary && S.settings.translateSecondary === next.translateSecondary
    && S.settings.translateLang === next.translateLang) return;
  ++packSeq;
  for (const id of trReq.keys()) {
    trs.delete(id);
    paintTr(id);
  }
  trReq.clear();
}
// 已有译文也先由后端核对目标，只有显式重新翻译才覆盖。
// engine：换用按钮单次指定的方式，不改设置；翻译中也能换用，后端中止进行中的请求（M26 规则 16）
function doTranslate(id: number, again = false, engine?: Engine, source?: string, target?: string) {
  const r = S.records.get(id);
  if (!r || !translatable(r)) return;
  const cur = trOf(id);
  if (!again && cur?.state === 'busy') return revealTr(id);
  const d = S.detail?.id === id ? S.detail : details.get(id);
  const history = cur?.state === 'done' ? cur : savedTranslation(d);
  const packTicket = ++packSeq;
  packOwner = id;
  const tag = trTagFor(id, engine);
  const n = ++trN;
  trReq.set(id, { n, want: engine, source, target });
  trs.set(id, { text: '', lang: '', engine: tag, state: 'busy' });
  paintTr(id);
  revealTr(id);
  const end = (res: Parameters<typeof trAfterEnd>[1]) => {
    if (trReq.get(id)?.n !== n) return;
    trReq.delete(id);
    const next = !res.ok && history ? { ...history, error: res.error } : trAfterEnd(trs.get(id), res);
    if (!res.ok) Object.assign(next, { from: source, pick: target });
    trs.set(id, next);
    // 成功即已存库：缓存的详情跟着改，下次“重新翻译”按它的方式猜标注
    if (res.ok) for (const d of [S.detail, details.get(id)]) {
      if (d?.id === id) Object.assign(d, { translation: res.text, translationLang: res.lang, translationSource: res.pair?.source ?? null, translationEngine: res.engine });
    }
    paintTr(id);
    // 失败、中断时区块多了原因一行：再滚一次让它可见；成功时不动，免得打断正在读原文的人
    if (!res.ok) revealTr(id);
  };
  // 后端：已存过译文且不是重新翻译时直接返回存库译文（详情还没回来时按 Mod + T 不会覆盖它）；上次失败、中断等同重新翻译
  // 重新翻译不传 engine，后端沿用存库译文的方式
  translateRecord(id, again, n, source || null, target || null, engine).then(
    (t) => end({ ok: true, ...t }),
    (err: AppError) => {
      if (trReq.get(id)?.n !== n) return;
      // 新请求已在上方按序号过滤。仍然对应当前请求的取消必须结束 busy。
      if (err.kind === 'invalid' && err.reason === 'superseded') {
        return end({ ok: false, error: '翻译语言已更改，请重新翻译', engine: tag });
      }
      end({ ok: false, error: err.message, engine: trs.get(id)?.engine ?? tag });
      // 未配置、系统太旧：去设置的“翻译”标签；缺语言包：就地下载，装好后用系统翻译重试（M26 规则 13、17）
      const action = err.kind === 'translateConfig' || err.kind === 'translateOs' ? { label: '去设置', run: openTrSettings }
        : err.kind === 'translatePack' ? { label: '下载语言包', run: () => downloadPack(id, err, packTicket, source ?? '', target ?? '') }
          : undefined;
      if (action) toast(err.message, { action });
    },
  );
}
// 已有一个语言包在下载：后端拒绝第二个，静默忽略
const packBusy = (e: AppError) => e.kind === 'invalid' && e.reason === 'downloadingPack';
// 面板里点“下载语言包”：用那次识别出的源语言和实际目标语言；只有最后一次点的结果触发重试
let packSeq = 0;
let packOwner: number | null = null;
pbody.addEventListener('change', e => {
  if ((e.target as Element).matches('[data-source], [data-target]')) ++packSeq;
});
function downloadPack(id: number, err: AppError, ticket: number, from: string, pick: string) {
  const read = (key: string) => pbody.querySelector<HTMLSelectElement>(`.tr-block [data-${key}]`)?.value ?? '';
  const current = () => S.detail?.id === id && S.sel === id && canRetryPack(ticket, packSeq, from, pick, read('source'), read('target'));
  if (!current()) return;
  const { source, target } = err.pair ?? err;
  if (!source || !target) return;
  void translateDownload('panel', source, target).then(
    (r) => current() && r === 'installed' && doTranslate(id, true, 'system', retrySource(source), target),
    (e: AppError) => current() && !packBusy(e) && toast(e.message),
  );
}

// —— 复制频谱 ——
// 每 2px 一列、一列一根光柱（spectrum.ts）；sp 是当前布局，spNow 是布局用的时刻，光束按同一时刻定位
// spWin：放大后的时间窗（设计 §4.1），null 为 24 小时视图；面板隐藏、收起频谱时清空
let sp: Layout = { bars: [], colOf: new Map() };
let spNow = Date.now();
let spWin: Win | null = null;
let spOn: Element | null = null;
// 收起状态以 data-collapsed 为准：S.settings 要等保存成功才更新，读它会落后 300ms 防抖
const spectrum = $('#spectrum'), spToggle = $('#spToggle');
const spCollapsed = () => spectrum.dataset.collapsed === 'true';
function paintSpCollapsed(c: boolean) {
  spectrum.dataset.collapsed = String(c);
  spToggle.setAttribute('aria-expanded', String(!c));
  spToggle.setAttribute('aria-label', c ? '展开复制频谱' : '收起复制频谱');
}
const spDescText = () => '过去 24 小时';
// stat = false：缩放 / 平移只换时间窗，不重算统计（设计 §4.8）
function renderSpectrum(freshId?: number, stat = true) {
  spNow = Date.now();
  // pinned 窗口跟着时间走；固定窗口随时间流逝会滑出 24 小时，夹回来
  if (spWin) spWin = spWin.pinned ? followNow(spWin, spNow) : clampWin(spWin.start, spWin.end, spNow);
  // 统计不依赖轨道宽度，收起时照常更新
  if (stat) {
    const { count, peak } = spectrumStat([...S.records.values()].filter((r) => !isLib(r)), spNow);
    $('#spStat').textContent = `${formatCount('copies', count)}${peak ? english ? ` · Peak at ${hf.format(new Date(2000, 0, 1, peak.hour))} (${fmtInt(peak.n)})` : ` · 最忙 ${peak.hour} 点（${peak.n} 次）` : ''}`;
  }
  $('#spDesc').textContent = spWin ? winLabel(spWin, hf.format) : spDescText();
  const span = spWin ? spanOf(spWin) : 0;
  for (const b of spPresets.querySelectorAll<HTMLElement>('[data-span]')) b.classList.toggle('on', +b.dataset.span! === span);
  if (spCollapsed()) return;
  // 删除中的记录不参与布局，否则重绘会把正在收起的光柱拉回来
  // 片段、表情包不画（M25 规则 8）
  const recs = [...S.records.values()].filter((r) => !S.removing.has(r.id) && !isLib(r));
  const next = layoutBars(recs, spNow, spTrack.clientWidth, matches, freshId, spWin);
  const base = (b: Layout['bars'][number]) => `bar${b.ids.length > 1 ? ' multi' : ''}${b.dim ? ' dim' : ''}`;
  const n = next.bars.length;
  if (sameColumns(sp, next) && spBars.children.length === n) {
    // 列没变（切分类、搜索、时间小幅流逝）：原地改，.dim/.on 的 200ms 过渡照常播放（原型同样是原地切类）
    next.bars.forEach((b, i) => {
      const el = spBars.children[i] as HTMLElement | undefined;
      if (!el) return;
      el.className = base(b) + (b.fresh ? ' fresh' : '');
      el.dataset.type = b.kind;
      el.style.left = b.x + '%';
      el.style.height = b.h + '%';
      // 撤销删除时光柱还在原列，但 remove() 的收起动画 fill: forwards 仍压着它：取消脚本动画，CSS 过渡照常
      el.getAnimations().forEach((a) => {
        if (!(a instanceof CSSAnimation) && !(a instanceof CSSTransition)) a.cancel();
      });
    });
  } else {
    spBars.innerHTML = next.bars.map((b, i) =>
      `<span class="${base(b)}${b.fresh ? ' fresh' : ''}" data-col="${i}" data-type="${b.kind}" style="left:${b.x}%;height:${b.h}%;--i:${staggerIndex(i, n)}"></span>`).join('');
    // 悬停的光柱已被替换，提示条不再对应
    spTip.classList.remove('show');
  }
  // 点阵每次重绘都画：窗外的新记录、删除、时间流逝都不改列
  if (spWin) paintMiniDots(recs);
  sp = next;
  // className 重写会去掉 .on，两条路径都由 paintSpectrumSel 重新标记
  spOn = null;
  spTrack.classList.toggle('has-early', !spWin);
  spTrack.querySelector<HTMLElement>('.sp-now')!.hidden = !!spWin && !spWin.pinned;
  let tk: { x: number; l: string; c?: string }[];
  if (!spWin) {
    // 每小时一根短刻度（M14）：已有文字标签的位置由 minorDayTicks 剔除
    tk = [{ x: 3, l: '更早', c: 'early' }, ...[18, 12, 6].map((h) => ({ x: 6 + 94 * (1 - h / 24), l: hf.format(spNow - h * HOUR) })), { x: 100, l: '现在', c: 'now' },
      ...minorDayTicks().map((x) => ({ x, l: '', c: 'minor' }))];
  } else {
    const all = winTicks(spWin, spNow), hasNow = all.some((t) => t.now);
    // 离“现在”不到 6% 的主刻度只留刻度线，文字不叠
    tk = all.map((t) => t.now ? { x: 100, l: '现在', c: 'now' }
      : t.major && !(hasNow && 100 - t.x < 6) ? { x: t.x, l: hf.format(t.t) } : { x: t.x, l: '', c: 'minor' });
  }
  $('#spAxis').innerHTML = tk.map(({ x, l, c }) => `<span${c ? ` class="${c}"` : ''} style="left:${x}%">${l}</span>`).join('');
  spMini.classList.toggle('show', !!spWin);
  // 24 小时视图下窗框铺满：下次放大时从全貌收拢过去
  const m = spWin ? miniWin(spWin, spNow) : { left: 0, width: 100 }, mw = spMini.querySelector<HTMLElement>('.win')!;
  mw.style.left = m.left + '%';
  mw.style.width = m.width + '%';
  // 程序触发的换窗（.smooth）光束滑过去，其余直接落位
  paintSpectrumSel(spectrum.classList.contains('smooth'));
}
// 概览条：24 小时内每条记录一根 1 px 竖线（--fg 40%）
function paintMiniDots(recs: RecordSummary[]) {
  const c = spMini.querySelector('canvas')!, dpr = devicePixelRatio || 1, w = c.clientWidth * dpr;
  c.width = Math.round(w);
  c.height = Math.round(8 * dpr);
  const g = c.getContext('2d');
  if (!g) return;
  g.fillStyle = getComputedStyle(spMini).getPropertyValue('--fg').trim();
  g.globalAlpha = 0.4;
  const lw = Math.max(1, Math.round(dpr));
  for (const r of recs) {
    const age = spNow - r.copiedAt;
    if (age <= DAY) g.fillRect(Math.round((1 - age / DAY) * (w - lw)), 0, lw, c.height);
  }
}
// 只换上一根和这一根的 .on；变暗由布局决定，筛选变化时重绘
function paintSpectrumSel(animate = true) {
  if (spCollapsed()) return;
  // 片段不画在频谱上（M25 规则 8）：选中片段时光束隐藏
  const sel = S.sel === null ? undefined : S.records.get(S.sel), r = sel && !isLib(sel) ? sel : undefined;
  const col = r && sp.colOf.get(r.id);
  const b = col === undefined ? null : spBars.children[col] ?? null;
  if (b !== spOn) {
    spOn?.classList.remove('on');
    b?.classList.add('on');
    spOn = b;
  }
  // 用选中记录自己的位置，不用所在列代表记录的；7 天外、放大态的窗外没有位置，光束不指向空处
  const x = r ? xOf(spWin, r.copiedAt, spNow) : null;
  if (!r || x === null) {
    spBeam.classList.remove('show');
    return;
  }
  spBeam.dataset.type = r.kind;
  spBeam.style.transitionDuration = animate && !reduced.matches ? '' : '0ms';
  spBeam.style.transform = `translateX(${(spTrack.clientWidth * x) / 100}px)`;
  spBeam.classList.add('show');
}
// smooth：预设、复位、概览条点击、选中出窗平移，光束与概览条窗框 360 ms 滑过去；手势为 false，即时跟手
function setWin(w: Win | null, smooth: boolean) {
  spWin = w;
  spectrum.classList.toggle('smooth', smooth);
  renderSpectrum(undefined, false);
  if (smooth) setTimeout(() => spectrum.classList.remove('smooth'), 380);
}
const barOf = (e: Event) => {
  const b = (e.target as Element).closest<HTMLElement>('.bar');
  const bar = b ? sp.bars[Number(b.dataset.col)] : undefined;
  const r = bar && S.records.get(bar.id);
  return b && r ? { b, r, n: bar.ids.length } : null;
};
spTrack.addEventListener('pointerover', (e) => {
  const hit = barOf(e);
  if (!hit) return;
  spTip.dataset.type = hit.r.kind;
  spTip.innerHTML = `<i></i>${esc(hit.r.title)}<span>${rel(hit.r.copiedAt)}</span>${hit.n > 1 ? `<span>等 ${hit.n} 条 · 放大可分开</span>` : ''}`;
  spTip.style.left = Math.max(0, Math.min(spTrack.clientWidth - spTip.offsetWidth, hit.b.offsetLeft - spTip.offsetWidth / 2)) + 'px';
  spTip.classList.add('show');
});
spTrack.addEventListener('pointerout', (e) => {
  if (!(e.relatedTarget as Element | null)?.closest?.('.bar')) spTip.classList.remove('show');
});
// 滚轮 / 捏合按帧合并（设计 §4.8）：累计缩放系数与平移量，一帧只换一次窗；先缩放后平移
let spRafGesture = 0, spFactor = 1, spDt = 0, spFracX = 0.5;
// WKWebView 的捏合可能同时派发 GestureEvent 与 ctrlKey 滚轮：手势期间丢掉后者，免得缩放两次
let spGesturing = false;
function queueGesture() {
  if (spRafGesture) return;
  spRafGesture = requestAnimationFrame(() => {
    spRafGesture = 0;
    const f = spFactor, dt = spDt;
    spFactor = 1;
    spDt = 0;
    // 这一帧之前面板被隐藏了：不把窗口带到下次唤起
    if (!S.shown) return;
    // 用上次布局的 spNow：指针下的时间按屏幕上那一版计算
    let w = f === 1 ? spWin : zoomWin(spWin, spFracX, f, spNow);
    if (dt && w) w = panWin(w, dt, spNow);
    // 24 小时视图里继续缩小：窗口不变，不重绘也不去掉 .smooth
    if (!w && !spWin) return;
    setWin(w, false);
  });
}
const fracOf = (clientX: number) => {
  const rect = spTrack.getBoundingClientRect();
  return Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
};
spTrack.addEventListener('wheel', (e) => {
  e.preventDefault();
  if (e.ctrlKey && spGesturing) return;
  spFracX = fracOf(e.clientX);
  // ctrlKey：Chromium 把触控板捏合转成带 ctrlKey 的滚轮；指数夹到 ±0.3，鼠标一格（deltaY≈100）不至于一下放大 2.7 倍
  if (e.ctrlKey || e.metaKey || Math.abs(e.deltaY) >= Math.abs(e.deltaX)) spFactor *= Math.exp(Math.max(-0.3, Math.min(0.3, e.deltaY * (e.ctrlKey ? 0.01 : 0.0025))));
  else if (spWin) spDt += (e.deltaX / spTrack.clientWidth) * spanOf(spWin);
  else return;
  queueGesture();
}, { passive: false });
// WebKit 的触控板捏合不走 ctrlKey 滚轮，走 GestureEvent；WebView2 没有它，靠上面的滚轮兜底
if ('GestureEvent' in window) {
  let prevScale = 1;
  type Gesture = Event & { scale: number; clientX: number };
  spTrack.addEventListener('gesturestart', (e) => {
    e.preventDefault();
    prevScale = 1;
    spGesturing = true;
  });
  spTrack.addEventListener('gestureend', () => (spGesturing = false));
  spTrack.addEventListener('gesturechange', (e) => {
    e.preventDefault();
    const g = e as Gesture;
    spFactor *= prevScale / g.scale;
    prevScale = g.scale;
    spFracX = fracOf(g.clientX);
    queueGesture();
  });
}
spTrack.addEventListener('dblclick', () => setWin(null, true));
// 放大后按住拖动平移；移动超过 2 px 才算拖动（此时才捕获指针，不拖时点击仍落在光柱上），松开后不触发点击
let spDrag: { x: number; w: Win } | null = null, spDragged = false;
spTrack.addEventListener('pointerdown', (e) => {
  spDragged = false;
  spDrag = e.button === 0 && spWin ? { x: e.clientX, w: spWin } : null;
});
spTrack.addEventListener('pointermove', (e) => {
  if (!spDrag || !(e.buttons & 1)) return;
  const dx = e.clientX - spDrag.x;
  if (!spDragged) {
    if (Math.abs(dx) <= 2) return;
    spDragged = true;
    spTrack.setPointerCapture(e.pointerId);
    spTrack.classList.add('panning');
  }
  setWin(panWin(spDrag.w, (-dx / spTrack.clientWidth) * spanOf(spDrag.w), spNow), false);
});
const endDrag = () => {
  spDrag = null;
  spTrack.classList.remove('panning');
};
spTrack.addEventListener('pointerup', endDrag);
spTrack.addEventListener('pointercancel', endDrag);
spTrack.addEventListener('click', (e) => {
  if (spDragged) {
    spDragged = false;
    return;
  }
  const hit = barOf(e);
  if (!hit || S.removing.has(hit.r.id)) return;
  if (!matches(hit.r)) {
    S.filter = 'all';
    persistFilter();
    // 来源胶囊也会把这条筛掉（M29），一起去掉
    S.app = null;
    paintApp();
    q.value = '';
    renderTabs(false);
    runSearch('', { stagger: true });
  }
  select(hit.r.id, { scroll: true, indDur: 260, pan: 'smooth' });
});
// 预设：有 24 小时内的选中记录时以它为中心，否则贴着“现在”；不冒泡到标题行的收起
spPresets.addEventListener('click', (e) => {
  e.stopPropagation();
  const span = Number((e.target as Element).closest<HTMLElement>('[data-span]')?.dataset.span);
  if (Number.isNaN(span)) return;
  if (!span) return setWin(null, true);
  const r = S.sel === null ? undefined : S.records.get(S.sel);
  setWin(centerWin(r && r.copiedAt >= spNow - DAY ? r.copiedAt : spNow - span / 2, span, spNow), true);
});
// 预设按钮不抢焦点：WebView2 点击 <button> 即便 tabindex="-1" 也会聚焦，之后 Enter 不再粘贴、输入不进搜索框
spPresets.addEventListener('pointerdown', (e) => e.preventDefault());
spPresets.addEventListener('mousedown', (e) => e.preventDefault());
// 概览条：把窗口中心挪到点击处；24 小时视图下它是透明的，不响应
spMini.addEventListener('click', (e) => {
  if (!spWin) return;
  const rect = spMini.getBoundingClientRect();
  setWin(centerWin(spNow - DAY + ((e.clientX - rect.left) / rect.width) * DAY, spanOf(spWin), spNow), true);
});

// —— 分类标签 ——
function renderTabs(instant: boolean) {
  const c = counts(S.records, favMin());
  // 关掉表情包制作、换成精简模式后没有“表情包”分类：回到“全部”（调用方随后重绘列表）
  const fs = tabFilters(memeTab());
  if (!fs.includes(S.filter)) S.filter = 'all';
  const html = (real: boolean) => FILTERS.filter(([k]) => fs.includes(k)).map(([k, l]) => {
    const mark = k === 'fav' ? svg('star', 'star') : k === 'snip' ? svg('snip', 'star') : k === 'meme' ? svg('smile', 'star') : '<i class="dot"></i>';
    const tag = real ? `button type="button" class="tab" data-f="${k}" aria-pressed="${S.filter === k}"` : 'span class="tab"';
    return `<${tag} data-type="${k}">${mark}${l}<span class="n">${c[k]}</span></${real ? 'button' : 'span'}>${k === (fs.includes('meme') ? 'meme' : 'snip') ? '<span class="tabs-sep"></span>' : ''}`;
  }).join('');
  const ae = document.activeElement as HTMLElement | null;
  const refocus = ae?.classList.contains('tab') ? ae.dataset.f : undefined;
  tabsBase.innerHTML = html(true);
  tabsOver.innerHTML = html(false);
  if (refocus) tabsBase.querySelector<HTMLElement>(`[data-f="${refocus}"]`)?.focus({ preventScroll: true });
  const b = tabsBase.querySelector<HTMLElement>(`[data-f="${S.filter}"]`)!;
  const l = b.offsetLeft, r = tabs.offsetWidth - l - b.offsetWidth;
  instantly(tabsOver, instant, () => {
    tabsOver.style.clipPath = `inset(0 ${r}px 0 ${l}px round 7px)`;
  });
  if (instant) b.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  // 精简模式没有标签栏：不是“全部”时分类显示在搜索框里（M27 规则 7）
  qChip.hidden = S.filter === 'all';
  qChip.dataset.type = S.filter;
  qChip.lastElementChild!.textContent = FL[S.filter];
  paintSearchMode();
}
// 界面记忆（分类 M06 等）：合并写进 settings，失败不提示。
// 防抖 300ms：按住 Mod+←/→ 连续切换时只写最后落定的值；成功后只合并本次 patch，不回滚同时进行的设置保存
let uiTimer = 0;
let uiPending: Partial<Settings> = {};
function persistUi(patch: Partial<Settings>) {
  uiPending = { ...uiPending, ...patch };
  clearTimeout(uiTimer);
  uiTimer = window.setTimeout(() => {
    const p = uiPending;
    uiPending = {};
    if ((Object.keys(p) as (keyof Settings)[]).every((k) => S.settings[k] === p[k])) return;
    saveSettings({ ...S.settings, ...p }).then(
      () => void (S.settings = { ...S.settings, ...p }),
      (e: AppError) => void info(`保存界面状态失败 kind=${e.kind}`),
    );
  }, 300);
}
/** 用户自己选的分类与“当前分类是不是片段快捷键带进来的”（M25 规则 13）；bootstrap 时取上次记住的 */
let fmemo: FilterMemo = { remembered: 'all', byHotkey: false };
/** 分类已切到 `S.filter` 后调用。`byHotkey`：片段快捷键切到“片段”，不记成用户的分类（M25 规则 13）；
 * 其余切换都是用户自己的，照旧记住。进出“片段快捷键带进的片段”时告诉后端（唤起快捷键据此切回而不隐藏） */
function persistFilter(byHotkey = false) {
  const was = fmemo.byHotkey;
  fmemo = filterMemo(fmemo, S.filter, byHotkey);
  if (fmemo.byHotkey !== was) void setSnipByHotkey(fmemo.byHotkey).catch((e: AppError) => info(`同步片段快捷键分类失败 kind=${e.kind}`));
  persistUi({ lastFilter: fmemo.remembered });
}
function setFilter(k: Filter, instant: boolean, byHotkey = false) {
  if (S.filter === k) return;
  S.filter = k;
  S.multi.clear();
  persistFilter(byHotkey);
  renderTabs(instant);
  updateSug(S.q);
  // M06 规则 6：切换分类后回到顶部并选中第一条
  list.scrollTop = 0;
  S.sel = null;
  // 先重绘频谱（变暗随分类变），再由 renderList 的选中移动光束
  renderSpectrum();
  renderList({ stagger: !instant });
  paintSpectrumSel(!instant);
}

// —— 搜索 ——
// 用户输入经 searchGate 节流（首键立即、80 ms 内合并、查询进行中只留最新）；序号丢弃先发后到的结果
let searchSeq = 0;
// 唤起时后端带了 t0 说明 XPASTE_TIMING 已开启；搜索计时从第一次快捷键唤起之后才开始
let timing = false;
// settled：无论结果是否采用都会调用（节流器据此知道查询已结束）
function fetchMatches(v: string, done: () => void, settled: () => void = () => {}) {
  const seq = ++searchSeq;
  if (!v.trim()) {
    S.matchIds = null;
    S.snippets.clear();
    S.marks.clear();
    done();
    settled();
    return;
  }
  search(v).then(
    (hits) => {
      if (!isStale(seq, searchSeq)) {
        S.matchIds = new Map(hits.map((h) => [h.id, h.rank]));
        S.snippets = new Map(hits.filter((h) => h.snippet).map((h) => [h.id, { text: h.snippet!, qr: h.qr }]));
        S.marks = new Map(hits.filter((h) => h.mark).map((h) => [h.id, h.mark!]));
        done();
      }
      settled();
    },
    (e: AppError) => {
      info(`search 失败 kind=${e.kind}`);
      settled();
    },
  );
}
// 用户搜索：结果回到顶部并选中第一条（唤起时也走这里）
// timed：只有 input / compositionend 路径计时，唤起、清空等程序调用不算搜索样本
// 返回的 Promise 在查询结束时兑现；程序路径调用时丢掉用户输入的待查项
function runSearch(v: string, opts: { stagger?: boolean; base?: number; timed?: boolean } = {}): Promise<void> {
  const t = performance.now();
  typedSearch.cancel();
  S.q = v;
  clearQ.hidden = !v;
  escHintEl.textContent = escHint(!!v, S.multi.size >= 2, S.app !== null);
  updateSug(v);
  return new Promise((settled) =>
    fetchMatches(v, () => {
      list.scrollTop = 0;
      S.sel = null;
      renderSpectrum();
      renderList(opts);
      if (timing && opts.timed) {
        const n = S.matchIds?.size ?? S.records.size;
        requestAnimationFrame(
          () => void info(`搜索耗时 ${Math.round(performance.now() - t)} ms，命中 ${n} 条`),
        );
      }
    }, settled),
  );
}
function acceptSettings(s: Settings) {
  invalidateTranslations(s);
  const old = S.settings;
  S.settings = s;
  if (old.searchMatchCase !== s.searchMatchCase || old.searchFoldAccents !== s.searchFoldAccents || old.pinyinMode !== s.pinyinMode) {
    sugKey = '';
    if (q.value || S.q) void runSearch(q.value);
  }
}
const typedSearch = searchGate((v) => runSearch(v, { timed: true }));

// —— 提示条 ——
// 连续触发时只换文字、不重播弹入；非撤销提示只顶掉撤销按钮，Mod + Z 在撤销期限内仍有效（canUndo 按时间判断）。undo 与 action 不同时出现
type ToastAction = { label: string; run: () => void };
let toastTimer = 0;
let toastRun: (() => void) | null = null;
function toast(msg: string, { undo = false, icon = 'check' as keyof typeof I, action = undefined as ToastAction | undefined } = {}) {
  paintUndoHint();
  $('#toastIc').innerHTML = svg(icon);
  if (toastEl.dataset.open === 'true') fx(toastMsg, [{ opacity: 0, transform: 'translateY(4px)', filter: 'blur(2px)' }, { opacity: 1, transform: 'none', filter: 'blur(0)' }], { duration: 180, easing: EASE_ENTER });
  toastMsg.textContent = msg;
  undoBtn.hidden = !undo;
  toastAct.hidden = !action;
  toastRun = action?.run ?? null;
  if (action) toastAct.textContent = action.label;
  toastEl.dataset.open = 'true';
  if (undo) {
    const ring = $('#ring');
    ring.getAnimations().forEach((a) => a.cancel());
    ring.animate([{ strokeDashoffset: 0 }, { strokeDashoffset: 44 }], { duration: UNDO_MS, fill: 'forwards' });
  }
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toastEl.dataset.open = 'false';
  }, undo || action ? UNDO_MS : 2400);
}

// —— 操作 ——
// 结果以后端事件为准：copy 之后 record-updated 带来新的 uses / copiedAt
let copyTimer = 0;
/** 文本、代码、链接可以只粘贴纯文本那一份（M09 规则 7） */
const plainable = (r: Pick<RecordSummary, 'kind'>) => isTextKind(r.kind);

/** 多选粘贴（M09 规则 8）：都是文字类就合并；都是图片就拼成一张；成功后退出多选 */
function pasteSelection() {
  const ids = [...S.multi], verb = bulkVerb(multiRecords());
  if (ids.length < 2 || !verb) return;
  const done = (res: CopyResult) => {
    const msg = verb === 'collage' && res.result === 'copied' ? '已拼接并复制' : copyToast(res, S.platform.os, null);
    if (msg) toast(msg, { icon: clipboardChanged(res) ? 'copy' : 'check', action: needsAccessibility(res) ? { label: '前往授权', run: () => void requestAccessibility().catch((e: AppError) => toast(e.message, { icon: 'copy' })) } : undefined });
    S.multi.clear();
    setMulti();
  };
  (verb === 'collage' ? collagePaste(ids, collageOpts, true) : copyMerged(ids, true)).then(done, (err: AppError) => toast(err.message, { icon: 'copy' }));
}

function copyRecord(id: number, plain = false) {
  const before = S.records.get(id);
  // 多选时复制不可用（M25 规则 6）
  if (!before || S.removing.has(id) || S.multi.size >= 2) return;
  // 粘贴成功由后端直接隐藏面板（无淡出）；只复制或失败时面板不动
  copy(id, true, plain).then(
    (res) => {
      const cur = S.records.get(id);
      // 事件可能还没到；并发的置顶、补全更新也不会让次数变少
      const uses = Math.max(cur?.uses ?? 0, before.uses + 1);
      const fav = !isFav(before, favMin()) && isFav({ uses, snippetBody: before.snippetBody }, favMin());
      const msg = copyToast(res, S.platform.os, fav ? uses : null);
      if (msg) {
        toast(msg, {
          icon: clipboardChanged(res) ? 'copy' : fav ? 'star' : 'check',
          action: needsAccessibility(res)
            ? { label: '前往授权', run: () => void requestAccessibility().catch((e: AppError) => toast(e.message, { icon: 'copy' })) }
            : undefined,
        });
      }
      if (!S.shown || res.result === 'pasted' || clipboardChanged(res)) return;
      const sw = copyBtn.querySelector<HTMLElement>('.swap')!;
      sw.dataset.state = 'b';
      clearTimeout(copyTimer);
      copyTimer = window.setTimeout(() => (sw.dataset.state = 'a'), 1300);
      beam = { id, t0: performance.now() };
      // “移到最上方”会改变位置，保持选中行可见
      renderList({ scroll: true });
      const r = rowEl(id);
      r?.classList.remove('beam');
      void r?.offsetWidth;
      paintBeam(r);
    },
    (err: AppError) => toast(err.message, { icon: 'copy' }),
  );
}

// 乐观更新，失败回滚；鼠标操作时 FLIP 平移到新分组，起点或终点没渲染就直接到位
/** 图片记录钉到屏幕上（M23 规则 9）：成功后面板已收起，不再提示；失败留在面板里提示。 */
function pinScreen(id: number) {
  if (S.records.get(id)?.kind !== 'image' || S.multi.size >= 2) return;
  pinRecord(id).catch((err: AppError) => toast(err.kind === 'fileMissing' ? '原文件已移动或删除，无法钉到屏幕上' : err.message, { icon: 'pin' }));
}

function togglePin(id: number, animate: boolean) {
  const r = S.records.get(id);
  // 片段、表情包不能置顶（M25 规则 8）
  if (!r || isLib(r) || S.removing.has(id)) return;
  const on = !r.pinned;
  const setLocal = (pinned: boolean) => {
    const cur = S.records.get(id);
    if (cur) S.records.set(id, { ...cur, pinned });
    if (id === S.sel) setPin(pinned, !animate);
  };
  const r0 = animate && !reduced.matches ? rowEl(id)?.getBoundingClientRect() : undefined;
  const indFrom = ind.style.transform;
  setLocal(on);
  renderList({ scroll: id === S.sel });
  const el = rowEl(id), top = topOf(S.cells, id);
  const dy = r0 && el ? r0.top - el.getBoundingClientRect().top : 0;
  if (el && dy) {
    // 抬起的行要压在它滑过的 .vrow 之上，层级给外层定位元素
    const v = el.closest<HTMLElement>('.vrow')!;
    el.classList.add('lift');
    v.style.zIndex = '2';
    el.animate([{ transform: `translateY(${dy}px) scale(1.02)` }, { transform: 'translateY(0) scale(1)' }], { duration: 300, easing: EASE_MOVE })
      .finished.finally(() => {
        el.classList.remove('lift');
        v.style.zIndex = '';
      }).catch(() => {});
    if (id === S.sel && top !== undefined) {
      // 选中光标用同样的时长和曲线跟随
      ind.style.transition = 'none';
      ind.style.transform = indFrom;
      void ind.offsetWidth;
      ind.style.transition = `transform 300ms ${EASE_MOVE}, opacity 160ms ease`;
      ind.style.transform = `translateY(${top}px)`;
    }
  }
  setPinned(id, on).then(
    () => toast(on ? '已置顶，会一直显示在列表最上方' : '已取消置顶', { icon: on ? 'pinFill' : 'pin' }),
    (err: AppError) => {
      setLocal(!on);
      renderList();
      toast(err.message);
    },
  );
}

// 先播放滑出，后端确认后再从列表移除；records-removed 对 S.removing 中的 id 不做处理。
// 批量删除（片段多选，M25 规则 6）一次调用、一次撤销，各行同时收起
function remove(ids: number[]) {
  ids = ids.filter((id) => S.records.has(id) && !S.removing.has(id));
  if (!ids.length) return;
  const rs = ids.map((id) => S.records.get(id)!);
  // 下一个选中：最后一条被删行之后第一条留下的，否则之前最近的一条
  const v = vis().filter((x) => !S.removing.has(x.id));
  const at = new Map(v.map((x, i) => [x.id, i]));
  const last = ids.reduce((a, id) => ((at.get(id) ?? -1) > (at.get(a) ?? -1) ? id : a));
  // 删的是收着的一叠显示的那一张：这一叠换成排在它后面的那张，选中跟过去（只剩两张时剩下那张单独成一格）
  const re = memeGrid() ? restackOnRemove(memeCells(listed()), listed().map((r) => ({ id: r.id, set: r.meme?.set ?? null })), ids, S.removing) : null;
  const keep = re?.keep;
  if (re) restack.add(re.restack);
  const next = keep ?? nextSelection(v.filter((x) => x.id === last || !ids.includes(x.id)), last);
  // 先退出多选再同步 p.h：之后的重绘与之相同，不会整行替换打断滑出
  S.multi.clear();
  for (const [i, id] of ids.entries()) {
    const p = painted.get('r' + id), c = S.cells.find((c) => c.kind === 'row' && c.id === id);
    S.removing.add(id);
    ownEcho.add(id);
    document.getElementById('mc-' + id)?.classList.add('is-removing');
    if (p && c?.kind === 'row') {
      // 直接加类让过渡播放；同步 p.h，避免下一次重绘整行替换
      p.el.querySelector('.item')?.classList.add('is-removing');
      p.h = rowHTML(rs[i], c.index, false, false);
    }
    // 光柱只代表这一条时才收起；同列还有别的记录就等删除后的重绘（片段没有光柱）
    const col = sp.colOf.get(id);
    const one = col !== undefined && sp.bars[col].ids.length === 1;
    fx(one ? spBars.children[col] ?? null : null, [{ transform: 'scaleY(1)', opacity: 1 }, { transform: 'scaleY(0)', opacity: 0 }], { duration: 260, easing: EASE_MOVE, fill: 'forwards' });
  }
  // 下方的行与 .item.is-removing 的收起同步上移（滚到底时整体按夹紧量修正，见 goneOf）
  paintRows({ glide: `transform 240ms ${EASE_MOVE} 100ms`, glideBusy: `transform 240ms ${EASE_MOVE}` });
  // 一叠换代表：立刻重画网格（被删的那张已不画），选中留在原位
  if (keep !== undefined) {
    S.sel = keep;
    renderList();
  }
  // 光标目标是下一条补位后的位置：同组时就是被删行的位置，光标停住、下一条滑进来（原型 1384–1393）
  select(next, { scroll: true, indDur: 340 });
  deleteRecords(ids).then(
    () => {
      setTimeout(() => {
        ids.forEach((id) => restack.delete(id));
        const done = ids.filter((id) => S.removing.delete(id));
        if (!done.length) return;
        done.forEach((id) => S.records.delete(id));
        renderTabs(true);
        renderList();
        renderSpectrum();
      }, reduced.matches ? 0 : 360);
      const r = rs[0];
      toast(ids.length > 1 ? `已删除 ${ids.length} ${multiUnit(rs)}` : isMeme(r) ? '已删除' : `已删除${isSnip(r) ? '片段' : ''}“${truncate(r.title, 14)}”`, { undo: true, icon: 'trash' });
      S.undo = armUndo(S.undo, ids, r.title, Date.now());
      paintUndoHint();
      setTimeout(paintUndoHint, UNDO_MS);
    },
    (err: AppError) => {
      ids.forEach((id) => {
        S.removing.delete(id);
        restack.delete(id);
        ownEcho.delete(id);
      });
      // 重绘把光柱补回来：没重建过时原地路径取消收起动画，删除途中重建过时按新布局补上
      renderSpectrum();
      if (memeGrid()) renderList();
      paintRows({ glide: ENTER_GLIDE });
      select(ids[0], { scroll: true, pan: 'smooth' });
      toast(err.message);
    },
  );
}

// 自己删除后后端回发的 records-removed，收到一次就消掉
const ownEcho = new Set<number>();

// 恢复后后端为每条发一次 record-added，由 handlers.added 插入；批量撤销时第一条到达的被选中并滚到可见（M12）
let restoring = new Set<number>(), restoredSel = false;
function undo() {
  const u = S.undo;
  if (!u || !canUndo(u, Date.now())) return;
  S.undo = null;
  paintUndoHint();
  restoring = new Set(u.ids);
  restoredSel = false;
  undoDelete(u.ids).then(
    (n) => {
      const ok = n > 0;
      if (!ok) restoring.clear();
      toast(ok ? '已恢复' : '已无法恢复');
    },
    (err: AppError) => {
      restoring.clear();
      toast(err.message);
    },
  );
}

// —— 右键菜单 ——
let menuReturn: HTMLElement | null = null;
function openMenu(id: number, x: number, y: number, viaKb: boolean, detail = details.get(id)) {
  const r = S.records.get(id);
  if (!r) return;
  // 在多选中的某一条上右键：只剩“删除 N 个片段”（M25 规则 6）
  const bulk = S.multi.size >= 2 && S.multi.has(id), snip = isSnip(r);
  // 图片是否来自文件只有详情知道：没缓存时先取（本地调用，几毫秒），回来时已隐藏、换了选中或菜单已开就作罢
  if (r.kind === 'image' && !detail && !bulk) {
    getRecord(id).then((d) => d && S.shown && S.sel === id && !menuOpen() && openMenu(id, x, y, viaKb, d), (err: AppError) => toast(err.message));
    return;
  }
  S.menuFor = id;
  $('#mPin').textContent = r.pinned ? '取消置顶' : '置顶';
  const open = openLabel(r.kind, !!detail?.files.length, S.platform.os);
  mOpen.hidden = !open || bulk;
  $('#mOpen').textContent = open ?? '';
  // 历史：粘贴、置顶、按类型的动作、存为片段…；片段：粘贴、编辑片段…、按类型的动作（M25 规则 6）
  $('[data-m="copy"]').hidden = bulk;
  $('[data-m="copyPlain"]').hidden = bulk || !plainable(r);
  $('[data-m="peek"]').hidden = bulk || !compact();
  $('[data-m="pin"]').hidden = $('[data-m="saveSnippet"]').hidden = bulk || isLib(r);
  $('[data-m="editSnippet"]').hidden = bulk || !snip;
  $('[data-m="translate"]').hidden = bulk || !translatable(r);
  $('[data-m="editText"]').hidden = bulk || !editOn() || !textEditable(r);
  $('[data-m="pinScreen"]').hidden = bulk || r.kind !== 'image';
  $('[data-m="split"]').hidden = bulk || compact() || !(detail?.image && isLong(detail.image.w, detail.image.h));
  $('#menu .sep').hidden = bulk;
  $('#mDel').textContent = bulk ? `删除 ${S.multi.size} ${multiUnit(multiRecords())}` : '删除';
  // stagger 序号按可见项重排，隐藏的项不留空拍
  menu.querySelectorAll<HTMLElement>('button:not([hidden])').forEach((b, i) => b.style.setProperty('--i', String(i)));
  menuReturn = document.activeElement as HTMLElement | null;
  const wr = win.getBoundingClientRect(), mw = menu.offsetWidth, mh = menu.offsetHeight;
  let left = x - wr.left, top = y - wr.top, ox = 'left', oy = 'top';
  if (left + mw > wr.width - 8) {
    left = Math.max(8, left - mw);
    ox = 'right';
  }
  if (top + mh > wr.height - 8) {
    top = Math.max(8, top - mh);
    oy = 'bottom';
  }
  menu.style.left = left + 'px';
  menu.style.top = top + 'px';
  menu.style.transformOrigin = `${ox} ${oy}`;
  menu.toggleAttribute('data-instant', viaKb);
  menu.dataset.open = 'true';
  menu.querySelector<HTMLElement>('button:not([hidden])')!.focus({ preventScroll: true });
}
function closeMenu(restore: boolean) {
  if (!menuOpen()) return;
  menu.dataset.open = 'false';
  moreMenu.dataset.open = 'false';
  coMenu.dataset.open = 'false';
  moreBtn.setAttribute('aria-expanded', 'false');
  pbody.querySelector('.co-chip[aria-expanded="true"]')?.setAttribute('aria-expanded', 'false');
  S.menuFor = null;
  const back = restore && menuReturn && document.contains(menuReturn) ? menuReturn : null;
  // 焦点不能留在隐藏的菜单里，否则 Enter 还会触发旧动作
  if (back) back.focus({ preventScroll: true });
  else if (menu.contains(document.activeElement) || moreMenu.contains(document.activeElement) || coMenu.contains(document.activeElement)) q.focus({ preventScroll: true });
}
// 精简模式的“更多”菜单（M27 规则 10）：位置固定在按钮下方，由 CSS 定
function openMore() {
  if (menuOpen()) closeMenu(false);
  $('#mmPause').textContent = S.paused ? '继续记录' : '暂停记录';
  menuReturn = document.activeElement as HTMLElement | null;
  moreMenu.dataset.open = 'true';
  moreBtn.setAttribute('aria-expanded', 'true');
  moreMenu.querySelector<HTMLElement>('button')!.focus({ preventScroll: true });
}
// 拼接选项的下拉（M09 规则 8）：弹层贴在按钮下方左对齐，下面放不下就放到上方
function openCoMenu(chip: HTMLElement, viaKb: boolean) {
  if (menuOpen()) closeMenu(false);
  const co = chip.dataset.co as keyof typeof COLLAGE_CHOICES;
  coMenu.dataset.co = co;
  coMenu.setAttribute('aria-label', COLLAGE_CHOICES[co].label);
  coMenu.innerHTML = collageMenuHTML(collageOpts, co, svg);
  menuReturn = chip;
  const wr = win.getBoundingClientRect(), r = chip.getBoundingClientRect(), mh = coMenu.offsetHeight;
  const below = r.bottom - wr.top + 4, up = below + mh > wr.height - 8;
  coMenu.style.left = `${Math.max(8, Math.min(r.left - wr.left, wr.width - coMenu.offsetWidth - 8))}px`;
  coMenu.style.top = `${up ? Math.max(8, r.top - wr.top - mh - 4) : below}px`;
  coMenu.style.transformOrigin = up ? 'left bottom' : 'left top';
  coMenu.toggleAttribute('data-instant', viaKb);
  chip.setAttribute('aria-expanded', 'true');
  coMenu.dataset.open = 'true';
  (coMenu.querySelector<HTMLElement>('[aria-checked="true"]') ?? coMenu.querySelector<HTMLElement>('button'))!.focus({ preventScroll: true });
}
function moveMenuFocus(d: 1 | -1) {
  const m = moreMenu.dataset.open === 'true' ? moreMenu : coMenu.dataset.open === 'true' ? coMenu : menu;
  const bs = [...m.querySelectorAll<HTMLElement>('button:not([hidden])')];
  const i = bs.indexOf(document.activeElement as HTMLElement);
  bs[(i + d + bs.length) % bs.length].focus();
}
// 菜单的打开动作：链接交给浏览器；文件、视频、文件来源的图片在访达 / 资源管理器中显示第一个文件
function openFromMenu(id: number) {
  const hit = details.get(id);
  (hit ? Promise.resolve(hit) : getRecord(id))
    .then((d) => {
      if (d?.kind === 'link') return openUrl((d.text ?? '').trim());
      if (d?.files[0]) return revealFile(d.files[0].path);
    })
    .catch((err: AppError) => toast(err.kind === 'fileMissing' ? missingText() : err.message));
}

function paintPause() {
  pausedPill.hidden = !S.paused;
  pauseBtn.querySelector('span')!.textContent = S.paused ? '已暂停' : '正在记录';
  pauseBtn.setAttribute('aria-pressed', String(S.paused));
  pauseBtn.dataset.paused = String(S.paused);
}

// —— 后端事件 ——
// 成批的 record-updated（关闭识别、回填）一帧只重绘一次分类、列表与频谱；合并与预览刷新逐条立即做。
// 搜索中有图片识别出文字时，这一帧先重取命中集合（不重置选中）再重绘
let updRaf = 0, updMoved: number | undefined, updSearch = false;
function scheduleUpdatedPaint(moved: number | undefined, research: boolean) {
  if (moved !== undefined) updMoved = moved;
  updSearch ||= research;
  if (updRaf) return;
  updRaf = requestAnimationFrame(() => {
    updRaf = 0;
    const m = updMoved, again = updSearch && !!S.q.trim();
    updMoved = undefined;
    updSearch = false;
    const paint = () => {
      renderTabs(true);
      renderList();
      renderSpectrum(m);
    };
    if (again) fetchMatches(S.q, paint);
    else paint();
  });
}
// 外部新记录（设计 §2 回写项 2）：不改搜索、分类、选中项，不弹提示；只有撤销恢复的那条会被选中
const handlers = {
  added: (s: RecordSummary) => {
    applyAdded(S.records, s);
    S.removing.delete(s.id);
    restack.delete(s.id);
    const restored = restoring.delete(s.id) && !restoredSel;
    if (restored) restoredSel = true;
    const paint = () => {
      // newId 只在插入这一次渲染时有效，之后的重绘不重播动画
      if (S.shown) S.newId = s.id;
      if (restored) S.sel = s.id;
      renderTabs(true);
      // 面板可见时下方的行滑到新位置，新行自己展开弹入
      renderList({ scroll: restored, glide: S.shown ? ENTER_GLIDE : '' });
      renderSpectrum(s.id);
      S.newId = null;
    };
    // 搜索中：新记录可能命中，重新取命中集合但不重置选中
    if (S.q.trim()) fetchMatches(S.q, paint);
    else paint();
  },
  updated: (s: RecordSummary) => {
    const prev = S.records.get(s.id);
    details.delete(s.id);
    applyUpdated(S.records, s);
    // 选中视频的补全到了（时长或封面变了）：正文重取以显示封面与标签；正在播放（已有 <video>）时不打断。
    // 置顶、复制计数、图标等其他更新不重取，免得预览滚动位置与焦点丢失
    if (s.id === bodyFor && s.kind === 'video' && !pbody.querySelector('video')
      && (prev?.durationSec !== s.durationSec || prev?.thumb !== s.thumb)) bodyFor = null;
    if (s.id === bodyFor && (s.kind === 'image' || s.kind === 'file') && (prev?.ocrState !== s.ocrState || prev?.qrCount !== s.qrCount)) refreshOcr(s.id);
    // 片段改了名字或内容（M25 规则 5）：正文重取；搜索中重取命中集合，新名字立即可搜、旧名字搜不到
    const snipEdited = isSnip(s) && (prev?.title !== s.title || prev?.snippetBody !== s.snippetBody || prev?.kind !== s.kind || prev?.size !== s.size);
    if (s.id === bodyFor && snipEdited) bodyFor = null;
    // 识别文字或片段内容变了，库里的译文已清掉（M26 规则 12）；旧请求和下载回调也一并作废
    const sourceChanged = snipEdited || (!!prev && prev.ocrState !== s.ocrState && s.ocrState === 1);
    if (invalidateRecordTranslation(s.id, sourceChanged, trReq, trs, packOwner)) ++packSeq;
    // 文件重采会更新正文索引。置顶记录的 copiedAt 不变，但合并总会增加 uses。
    const fileRecaptured = s.kind === 'file' && prev?.uses !== s.uses;
    // 去重命中会改 copiedAt，需要重新排序；选中项的头部与信息栏随 select 刷新，不重取详情
    scheduleUpdatedPaint(
      prev && prev.copiedAt !== s.copiedAt ? s.id : undefined,
      (s.ocrState === 1 && prev?.ocrState !== 1) || snipEdited || fileRecaptured,
    );
  },
  removed: (ids: number[]) => {
    // 别处的删除（保留时长清理、清空历史）清掉了待撤销的记录：撤销已无意义
    const foreign = ids.filter((id) => !ownEcho.delete(id));
    ids.forEach((id) => {
      details.delete(id);
      trs.delete(id);
    });
    if (S.undo && S.undo.ids.some((id) => foreign.includes(id))) {
      S.undo = null;
      paintUndoHint();
      // 提示条已换成别的提示时不收起它
      if (!undoBtn.hidden) {
        clearTimeout(toastTimer);
        undoBtn.hidden = true;
        toastEl.dataset.open = 'false';
        $('#ring').getAnimations().forEach((a) => a.cancel());
      }
    }
    if (S.menuFor !== null && foreign.includes(S.menuFor)) closeMenu(false);
    // 自己发起的删除由 remove() 的计时器移除，这里跳过
    const gone = ids.filter((id) => S.records.has(id) && !S.removing.has(id));
    if (!gone.length) return;
    // 与 remove() 一致：正在删除的行不作为下一个选中
    const before = vis().filter((r) => !S.removing.has(r.id));
    applyRemoved(S.records, gone);
    // 别处删掉了多选里的片段：不留已不存在的 id（M25 规则 6）
    S.multi = pruneMulti(S.multi, S.records);
    if (S.sel !== null && gone.includes(S.sel)) S.sel = nextSelection(before, S.sel);
    renderTabs(true);
    renderList();
    renderSpectrum();
  },
  paused: (p: boolean) => {
    S.paused = p;
    paintPause();
  },
};

// —— 确认框 ——
// 与设置对话框同一套弹入 / 150ms 收起。Esc / 取消 / 遮罩 → false，#cfOk → true；
// 结果在点击时就交出去（调用方不必等收起动画），面板隐藏时直接 close 也按 false 结算。
// 同一时间只有一个确认框：已有一个在等待时，新的请求直接得到 false
const cfDlg = $<HTMLDialogElement>('#confirm'), cfOk = $<HTMLButtonElement>('#cfOk');
// 设置、确认框、片段对话框（M25 规则 5）或 Alfred 导入对话框（M25 规则 16）打开时后端不因快捷键隐藏面板；
// 失焦时只有片段对话框开着（写了一半的内容不能丢）、Alfred 导入对话框开着或正在选文件夹 / 文件（系统的选择窗口会抢焦点）才不隐藏，
// 设置、确认框开着照常隐藏（M04 规则 3）。
// 每次 showModal 之后与每个 close 事件里按 DOM 实际状态同步。引导不算：其中“授权”要切去系统设置，照旧失焦隐藏
const keepDlgs = [...document.querySelectorAll<HTMLDialogElement>('#settings, #confirm, #snippet, #alfred, #privacy')];
let picking = false;
const syncDialogOpen = () =>
  void setDialogOpen(keepDlgs.some((d) => d.open), picking || $<HTMLDialogElement>('#snippet').open || $<HTMLDialogElement>('#alfred').open)
    .catch((e: AppError) => void info(`同步对话框状态失败 kind=${e.kind}`));
keepDlgs.forEach((d) => d.addEventListener('close', syncDialogOpen));
let cfResolve: ((ok: boolean) => void) | null = null, cfReturn: HTMLElement | null = null, cfTimer = 0;
function confirm({ title, body, ok, cancel = '取消', danger = false }: { title: string; body: string; ok: string; cancel?: string; danger?: boolean }) {
  if (cfResolve) return Promise.resolve(false);
  clearTimeout(cfTimer);
  // 收起途中再次打开：沿用最初的返回焦点
  if (!cfDlg.open) cfReturn = document.activeElement as HTMLElement | null;
  $('#cf-title').textContent = title;
  $('#cfBody').textContent = body;
  cfOk.textContent = ok;
  $('#cfCancel').textContent = cancel;
  cfOk.className = `btn ${danger ? 'danger' : 'primary'}`;
  if (!cfDlg.open) cfDlg.showModal();
  syncDialogOpen();
  void cfDlg.offsetWidth;
  cfDlg.classList.add('is-shown');
  $('#cfCancel').focus();
  return new Promise<boolean>((r) => (cfResolve = r));
}
function settleConfirm(ok: boolean) {
  cfResolve?.(ok);
  cfResolve = null;
}
function closeConfirm(ok: boolean) {
  settleConfirm(ok);
  cfDlg.classList.remove('is-shown');
  clearTimeout(cfTimer);
  cfTimer = window.setTimeout(() => cfDlg.close(), reduced.matches ? 0 : 150);
}
cfDlg.addEventListener('close', () => {
  // 上一次 close 排队的事件到达时已重新打开：不能结算新的确认框
  if (cfDlg.open) return;
  cfDlg.classList.remove('is-shown');
  settleConfirm(false);
  if (S.shown && cfReturn?.isConnected) cfReturn.focus({ preventScroll: true });
  cfReturn = null;
});
// 对话框的 Esc：用来结束输入法选字的那次不关（WebKit 先结束选字再发 Esc，见 ime.ts）
cfDlg.addEventListener('cancel', (e) => {
  e.preventDefault();
  if (!justComposed()) closeConfirm(false);
});
let cfDownOnBackdrop = false;
cfDlg.addEventListener('pointerdown', (e) => (cfDownOnBackdrop = e.target === cfDlg));
cfDlg.addEventListener('click', (e) => {
  const t = e.target as Element;
  if (t.closest('#cfOk')) closeConfirm(true);
  else if (t.closest('#cfCancel') || (t === cfDlg && cfDownOnBackdrop)) closeConfirm(false);
});
// 托盘“清空历史…”：后端已先唤起面板。置顶记录保留；列表由 records-removed 更新，待撤销状态由 removed 处理清掉
// 返回提示文案（取消时为 null），设置对话框里的入口把它写进行内（提示条在对话框下面看不见）
async function confirmClear(): Promise<string | null> {
  let msg: string, icon: keyof typeof I = 'check';
  try {
    const n = await countUnpinned();
    if (n === 0) msg = '没有可删除的记录';
    else if (!(await confirm({ title: '清空历史', body: formatCount('unpinned', n) + keptNote(memeOn()), ok: formatCount('delete', n), danger: true }))) return null;
    else [msg, icon] = [formatCount('deleted', await clearHistory()), 'trash'];
  } catch (e) {
    msg = (e as AppError).message;
  }
  toast(msg, { icon });
  return msg;
}

// —— 设置 ——
const clearNote = $('#clearNote'), logNote = $('#logNote');
const logNoteText = () => '遇到问题时导出，发给开发者协助排查；不含剪切板内容';
const dlg = $<HTMLDialogElement>('#settings'), form = $<HTMLFormElement>('#settingsForm'), hotkeyIn = $<HTMLInputElement>('#hotkey');
const hotkeyHelp = $('#hotkeyHelp'), retainIn = $<HTMLSelectElement>('#retain'), limitIn = $<HTMLInputElement>('#limit'), limitErr = $('#limitErr');
const frequentIn = $<HTMLInputElement>('#frequentIn'), frequentErr = $('#frequentErr');
const ignoreIn = $<HTMLInputElement>('#ignore'), sensitiveIn = $<HTMLInputElement>('#sensitive');
const moveTopIn = $<HTMLInputElement>('#moveTop'), autostartIn = $<HTMLInputElement>('#autostart'), updCheckIn = $<HTMLInputElement>('#updateCheck');
const updRow = $('#updRow'), updVer = $('#updVer'), updCur = $('#updCur'), updBtn = $('#updBtn');
let updUrl = '';
if (isMas) {
  autostartIn.closest('label')!.hidden = true;
  updCheckIn.closest('label')!.hidden = true;
  $('#trApi').hidden = true;
  mountPrivacy(syncDialogOpen);
}
const pinyinIn = $<HTMLSelectElement>('#pinyinMode');
const matchCaseIn = $<HTMLInputElement>('#searchMatchCase');
const foldAccentsIn = $<HTMLInputElement>('#searchFoldAccents');
const ocrOnIn = $<HTMLInputElement>('#ocrOn'), ocrBackfillIn = $<HTMLInputElement>('#ocrBackfill'), fileTextIn = $<HTMLInputElement>('#fileText');
const ocrLanguageIn = $<HTMLSelectElement>('#ocrLanguage');
const ocrProgressEl = $('#ocrProgress'), ocrUnsupportedEl = $('#ocrUnsupported');
const permRow = $('#permRow'), permState = $('#permState'), permBtn = $<HTMLButtonElement>('#permBtn');
const themeSeg = $('#themeSeg'), themePill = themeSeg.querySelector<HTMLElement>('.pill')!;
const themeOpts = [...themeSeg.querySelectorAll<HTMLElement>('[data-theme-opt]')];
const shotSaveCopyIn = $<HTMLInputElement>('#shotSaveCopy'), longAutoIn = $<HTMLInputElement>('#longAutoScroll'), shotPermRow = $('#shotPermRow');
const restorePinsIn = $<HTMLInputElement>('#restorePins');
const recSystemAudioIn = $<HTMLInputElement>('#recSystemAudio'), recMicIn = $<HTMLInputElement>('#recMicrophone'), recCopyIn = $<HTMLInputElement>('#recCopy');
const recQualityIn = $<HTMLSelectElement>('#recQuality'), recFpsIn = $<HTMLSelectElement>('#recFps');
// 设置里的下拉都换成应用样式的弹层，不用系统原生的菜单
function popSel(sel: HTMLSelectElement) {
  popSelect(sel, dlg);
  return sel;
}
for (const sel of [retainIn, recQualityIn, recFpsIn]) popSelect(sel, dlg);
const doublePermText = () => '双击修饰键需要辅助功能权限，授权后生效';
const hotkeyIdleText = () => '点击输入框，然后按下新的组合键';
const optIdle = () => '点击输入框后按下新的组合键；按 ⌫ 清空表示不启用';
let pendingHotkey = '', dlgReturn: HTMLElement | null = null, closeTimer = 0, saving = false;

// 分标签（M15 规则 5）：本次运行内记住上次停留的标签，不落盘。内容即时切换；
// 指示条点击时滑动，键盘与打开时即时（同切换分类，M20）
const stTabs = [...document.querySelectorAll<HTMLElement>('#stTabs [role="tab"]')], stInd = $('#stTabs .st-ind');
const stPanes = stTabs.map((t) => $(`#${t.getAttribute('aria-controls')}`));
let stTab = 0;
function selectStTab(i: number, instant = true) {
  stTab = i;
  stTabs.forEach((t, j) => {
    t.setAttribute('aria-selected', String(j === i));
    t.tabIndex = j === i ? 0 : -1;
    stPanes[j].inert = j !== i;
  });
  instantly(stInd, instant, () => {
    stInd.style.width = `${stTabs[i].offsetWidth}px`;
    stInd.style.transform = `translateX(${stTabs[i].offsetLeft}px)`;
  });
}
// 切到控件所在的标签再聚焦（隐藏的面板里聚焦不了）
function showStControl(el: HTMLElement) {
  const i = stPanes.findIndex((p) => p.contains(el));
  if (i !== stTab) selectStTab(i, false);
  const page = el.closest<HTMLElement>('.pro-page');
  if (page) proGo(page.id, null);
  el.focus();
}
// 出错项所在标签显示红点：跟着行内错误走（.err 显示着），改正或复原后消失
const paintStErr = () => stTabs.forEach((t, j) => t.toggleAttribute('data-err', !!stPanes[j].querySelector('.err:not([hidden])')));

// 截图、录屏、翻译快捷键录制框（M15、M24、M26 规则 18）：同唤起快捷键，另可按不带修饰键的 ⌫ / Delete 清空，表示不启用。
// idle：不在录制时的说明；taps：还能录连按两下修饰键（只有片段快捷键，M25 规则 13）
function optHotkey(id: string, idle = optIdle, taps = false) {
  const input = $<HTMLInputElement>(`#${id}`), help = $(`#${id}Help`);
  const f = {
    input,
    pending: '',
    setHelp(msg: string, err = false) {
      help.textContent = msg;
      help.className = err ? 'err' : 'help';
      input.setAttribute('aria-invalid', String(err));
      paintStErr();
    },
    reset(h: string) {
      f.pending = h;
      input.value = hotkeyLabel(h, S.platform.os, keycaps);
      f.setHelp(idle());
    },
    record(h: string) {
      f.pending = h;
      input.value = hotkeyLabel(h, S.platform.os, keycaps);
      f.setHelp('已记录，保存后生效');
      fx(input, [{ transform: 'scale(.98)' }, { transform: 'scale(1)' }], { duration: 300, easing: EASE_SPRING });
    },
  };
  bindLocale(() => {
    if (!help.classList.contains('err')) f.setHelp(idle());
  });
  const tapHint = () => (S.platform.os === 'macos' ? '⌥ / ⌘ / ⌃ / ⇧' : 'Alt / Ctrl / Shift');
  input.addEventListener('focus', () => f.setHelp(taps ? `请按下组合键，或连按两下 ${tapHint()}；⌫ 清空…` : '请按下组合键，至少包含一个修饰键；⌫ 清空…'));
  input.addEventListener('blur', () => f.setHelp(idle()));
  recordKeys(input, f.setHelp, f.record, () => {
    f.pending = '';
    input.value = '';
    f.setHelp('已清空，保存后不启用');
  }, taps);
  return f;
}
// 所有快捷键录制框共用的按键处理；clear 给了就能按不带修饰键的 ⌫ / Delete 清空。
// 从按下第一个修饰键到全部松开都没收到主键：这组多半已被系统或其他应用的全局快捷键先拿走，网页收不到（M15 交互规则 3）
const MOD_KEYS = ['Control', 'Meta', 'Shift', 'Alt'];
let hotkeyGot = false;
let keycaps: Record<string, string> = {};
let layoutRequest = 0;
async function refreshKeycaps() {
  const request = ++layoutRequest;
  const next = await keyboardLayout().catch(() => null);
  if (!next || request !== layoutRequest || JSON.stringify(next) === JSON.stringify(keycaps)) return;
  keycaps = next;
  if (obDlg.open) $('#obKey').textContent = hotkeyLabel(S.settings.hotkey, S.platform.os, keycaps);
  if (!dlg.open) return;
  // 保留未保存的录制、冲突提示和焦点。
  hotkeyIn.value = hotkeyLabel(pendingHotkey, S.platform.os, keycaps);
  for (const field of [shotKey, recKey, trKey, pinsKey, lineKey, beltKey, beltBackKey, memeKey, editKey, mixerKey, snippetKey]) {
    field.input.value = hotkeyLabel(field.pending, S.platform.os, keycaps);
  }
  if (S.line.available) paintProHome();
}
// taps：还能录连按两下修饰键（M25 规则 13），单按一下修饰键松开时不报“没收到组合键”
function recordKeys(input: HTMLInputElement, help: (msg: string) => void, record: (h: string) => void, clear?: () => void, taps = false) {
  let tap: Tap = null;
  const tapEv = (e: KeyboardEvent, down: boolean) => ({ down, key: e.key, ctrl: e.ctrlKey, meta: e.metaKey, alt: e.altKey, shift: e.shiftKey, repeat: e.repeat });
  input.addEventListener('keydown', (e) => {
    const altGraph = S.platform.os === 'windows' && e.getModifierState('AltGraph');
    if (skipRecording({ key: e.key, keyCode: e.keyCode, isComposing: e.isComposing, altGraph })) {
      tap = null;
      return;
    }
    if (e.key === 'Tab' || e.key === 'Escape') return;
    e.preventDefault();
    if (taps) {
      let h: string | null;
      [tap, h] = tapStep(tap, tapEv(e, true), e.timeStamp, S.platform.os);
      if (h) {
        hotkeyGot = true;
        return record(h);
      }
    }
    if (MOD_KEYS.includes(e.key)) {
      if ([e.metaKey, e.ctrlKey, e.altKey, e.shiftKey].filter(Boolean).length === 1) hotkeyGot = false;
      return;
    }
    hotkeyGot = true;
    // 按住不放的重复事件不重播弹跳与提示
    if (e.repeat) return;
    if (clear && (e.key === 'Backspace' || e.key === 'Delete') && !(e.ctrlKey || e.metaKey || e.altKey || e.shiftKey)) return clear();
    const ev = { key: e.key, code: e.code, keyCode: e.keyCode, ctrl: e.ctrlKey, meta: e.metaKey, alt: e.altKey, shift: e.shiftKey };
    const h = hotkeyFromEvent(ev, S.platform.os);
    if (!h) return help(hotkeyHint(ev, S.platform.os));
    record(h);
  });
  input.addEventListener('keyup', (e) => {
    if (taps) [tap] = tapStep(tap, tapEv(e, false), e.timeStamp, S.platform.os);
    if (MOD_KEYS.includes(e.key) && !(e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) && !hotkeyGot && !tap) help('没收到组合键：可能已被系统或其他应用占用，请换一个');
  });
}
const shotKey = optHotkey('shotHotkey'), recKey = optHotkey('recHotkey');
const trKey = optHotkey('trHotkey', () => '在任何应用里选中文字后按下，译文显示在鼠标旁');
const pinsKey = optHotkey('pinsHotkey', () => '全局快捷键，默认不设；按 ⌫ 清空表示不启用');
const lineKey = optHotkey('lineHotkey', () => '把最近复制的一条挂到晾衣绳上；面板开着时挂选中的那条');
const beltKey = optHotkey('beltHotkey', () => '打开或关闭传送带；面板开着时，把选中的记录放上去（多选则按选中的先后）');
const beltBackKey = optHotkey('beltBackHotkey', () => '退回上一件：带子往回走一格');
const memeKey = optHotkey('memeHotkey', () => '打开空白的表情包制作窗口；面板里选中记录时按 ⌘E 带着它打开');
const editKey = optHotkey('editHotkey', () => '框屏幕上的图，或用刚复制的图');
const mixerKey = optHotkey('mixerHotkey', () => '打开或关闭搅拌机；面板开着时，把选中的记录放进去');
const snippetKey = optHotkey('snippetHotkey', () => '按下直接打开面板的“片段”分类。点击输入框后按下新的组合键，或连按两下同一个修饰键；按 ⌫ 清空表示不启用', true);
// 自动展开（M25 规则 14）：开着但没有辅助功能权限时多一行“前往授权”（Windows 不需要，accessibilityGranted 恒为真）
const ignoreCaseIn = $<HTMLInputElement>('#expansionIgnoreCase');
const systemDateIn = $<HTMLInputElement>('#snippetSystemDate');
$('#expansionCaseRow').hidden = $('#snippetDateRow').hidden = !isMas;
const autoExpandIn = $<HTMLInputElement>('#autoExpand'), autoPermRow = $('#autoPermRow');
const paintAutoHelp = () => {
  const n = [...S.records.values()].filter((r) => isSnip(r) && r.snippetAuto && !S.removing.has(r.id)).length;
  $('#autoExpandHelp').textContent = english ? formatCount('enabledSnippets', n) : `在任何应用里打出片段的关键词，立即换成片段内容；只对勾了“允许自动展开”的片段生效（现在 ${n} 个）。打的字只在内存里比对，不保存`;
};
async function paintAutoPerm() {
  const ok = !autoExpandIn.checked || (await accessibilityGranted().catch(() => false));
  autoPermRow.hidden = ok || !autoExpandIn.checked;
}
autoExpandIn.addEventListener('change', () => void paintAutoPerm());

// “Pro”标签（只在含晾衣绳的版本里显示）：状态行、联网激活、设备满员时解绑、购买入口、在本机停用。
// 出错写在输入框下方（提示条会被设置框盖住）
const proStatusEl = $('#proStatus'), proCodeIn = $<HTMLInputElement>('#proCode'), proCodeErr = $('#proCodeErr'), proActBtn = $<HTMLButtonElement>('#proActBtn');
const proActField = $('#proActField'), proDevicesEl = $('#proDevices'), proBuyBtn = $<HTMLButtonElement>('#proBuyBtn');
const proOffBtn = $<HTMLButtonElement>('#proOffBtn'), proOffErr = $('#proOffErr');
// 激活、解绑、停用进行中：状态行写着在做什么，按钮都不可点
let proBusy = '';
// 状态行是 live region：文字没变就不重写，免得读屏重复播报。没授权时显示输入框和购买入口，已授权时只显示停用
let storePanel: StorePanel | undefined;
function paintProStatus() {
  if (isStore) return paintProHome();
  const t = proBusy || proLine(S.line.pro);
  if (proStatusEl.textContent !== t) proStatusEl.textContent = t;
  const c = proControls(S.line.pro, S.line.canBuy);
  // 焦点所在的控件要藏起来时，挪到换上来的那个上面
  const held = document.activeElement, move = (!c.activate && proActField.contains(held)) || (!c.off && held === proOffBtn);
  proActField.hidden = !c.activate;
  proBuyBtn.hidden = !c.buy;
  proOffBtn.hidden = !c.off;
  if (!c.activate) paintProErr();
  if (!c.off) paintProOffErr();
  if (move) (c.off ? proOffBtn : c.activate ? proCodeIn : $('#st-tab-pro')).focus();
  paintProHome();
}
function setProBusy(text: string) {
  proBusy = text;
  proActBtn.disabled = proOffBtn.disabled = !!text;
  proCodeIn.readOnly = !!text;
  for (const b of proDevicesEl.querySelectorAll('button')) b.disabled = !!text;
  paintProStatus();
}
/** 输入框下方的错误；设备满员时下面列出已绑定的设备，每台一个“解绑” */
function paintProErr(msg = '', devices: BoundDevice[] = []) {
  proCodeErr.textContent = msg;
  proCodeErr.hidden = !msg;
  proCodeIn.setAttribute('aria-invalid', String(!!msg));
  proDevicesEl.replaceChildren(...devices.map((d) => {
    const row = document.createElement('div'), text = document.createElement('span'), name = document.createElement('b'), when = document.createElement('small'), btn = document.createElement('button');
    row.className = 'line';
    name.textContent = d.name || '未命名设备';
    when.textContent = deviceLine(d.activatedAt);
    text.append(name, when);
    btn.type = 'button';
    btn.className = 'btn sm';
    btn.textContent = '解绑';
    btn.setAttribute('aria-label', `解绑 ${name.textContent}`);
    btn.addEventListener('click', () => unbindPro(d.id, devices));
    row.append(text, btn);
    return row;
  }));
  proDevicesEl.hidden = !devices.length;
  paintStErr();
}
function paintProOffErr(msg = '') {
  proOffErr.textContent = msg;
  proOffErr.hidden = !msg;
  paintStErr();
}
/** 激活、停用成功后：换上新状态，样式选择器跟着解锁或锁住 */
function setPro(p: LineView['pro']) {
  S.line.pro = p;
  stylePicker?.set(draftLineStyle, lineLocked());
}
function activatePro() {
  const code = proCodeIn.value.trim();
  if (isMas || !code || proBusy) return;
  setProBusy('正在激活…');
  // 进行中按钮不可点，焦点会丢：结束后放到换上来的“停用”上，没成放回输入框
  void proActivate(code).then((p) => {
    setPro(p);
    proCodeIn.value = '';
    paintProErr();
    setProBusy('');
    proOffBtn.focus();
  }, (err: AppError) => {
    paintProErr(err.message, err.kind === 'deviceLimit' ? err.devices : []);
    setProBusy('');
    proCodeIn.focus();
  });
}
/** 解绑列表里的一台，成了就用同一个授权码重新激活；没成（比如解绑次数用完）写在同一处，列表留着 */
function unbindPro(id: number, devices: BoundDevice[]) {
  const code = proCodeIn.value.trim();
  if (isMas || !code || proBusy) return;
  setProBusy('正在解绑…');
  void proUnbind(code, id).then(() => {
    setProBusy('');
    activatePro();
  }, (err: AppError) => {
    paintProErr(err.message, devices);
    setProBusy('');
    proCodeIn.focus();
  });
}
async function deactivatePro() {
  if (proBusy) return;
  const ok = await confirm({
    title: '在这台设备上停用',
    body: '停用后这台设备不再占用授权名额，之后可以用同一个授权码重新激活。停用前请确认授权码还找得到（在购买时收到的邮件里）',
    ok: '停用',
    danger: true,
  });
  if (!ok || proBusy) return;
  paintProOffErr();
  setProBusy('正在停用…');
  void proDeactivate().then((p) => {
    setPro(p);
    setProBusy('');
    proCodeIn.focus();
  }, (err: AppError) => {
    paintProOffErr(err.message);
    setProBusy('');
    proOffBtn.focus();
  });
}
/** `xpaste://activate?code=…`：打开“Pro”标签，把授权码填进去并激活；已经授权了就只打开标签 */
function activateFromLink() {
  if (!S.line.available) return;
  void proTakeLink().then((code) => {
    if (!code) return;
    openSettingsAt('st-tab-pro');
    if (S.line.pro.state === 'licensed' || proBusy) return;
    showStControl(proCodeIn);
    proCodeIn.value = code;
    paintProErr();
    activatePro();
  }, () => {});
}
if (!isMas) {
  proActBtn.addEventListener('click', activatePro);
  proOffBtn.addEventListener('click', () => void deactivatePro());
  proBuyBtn.addEventListener('click', () => void proBuy().catch((err: AppError) => paintProErr(err.message)));
}

// 草稿只在保存时写回，取消丢弃；试用结束时选择器锁住
let draftLineStyle: LineStyle, stylePicker: StylePicker | undefined, stylePickerLoading = false;
const lineLocked = () => S.line.pro.state === 'expired' || S.line.pro.state === 'notStarted';
/** 打开设置时调：第一次载入选择器挂上去，之后把草稿和锁定状态交给它 */
function paintLineStyle() {
  if (stylePicker) return stylePicker.set(draftLineStyle, lineLocked());
  const load = Object.values(stylePickerMods)[0];
  if (!load || stylePickerLoading) return;
  stylePickerLoading = true;
  void load().then((m) => {
    const el = $('#lineStyleField');
    stylePicker = m.mountStylePicker(el, draftLineStyle, lineLocked(), (v) => void (draftLineStyle = v));
    el.hidden = false;
  }, (e: Error) => void info(`载入晾衣绳样式选择器失败：${e.message}`));
}
// 晾衣绳总开关与位置：草稿只在保存时写回，取消丢弃；开关关着时位置和样式两项变淡，仍可改
const beltOnIn = $<HTMLInputElement>('#beltOn'), beltAutoIn = $<HTMLSelectElement>('#beltAuto');
popSelect(beltAutoIn, dlg);
const lineOnIn = $<HTMLInputElement>('#lineOn'), linePinIn = $<HTMLInputElement>('#linePin'), lineSideEl = $('#lineSide'), lineSideHintEl = $('#lineSideHint');
const lineSideIns = [...lineSideEl.querySelectorAll<HTMLInputElement>('input')];
const LINE_SIDE_HELP = (): Record<LineSide, string> => ({ top: '鼠标碰到屏幕顶端放下', left: '鼠标碰到屏幕左侧边缘放下', right: '鼠标碰到屏幕右侧边缘放下' });
let draftLineEnabled = true, draftLineSide: LineSide = 'top', draftLinePinned = false, lineHintSeq = 0;
function paintLineOn() {
  lineOnIn.checked = draftLineEnabled;
  $('#lineOnHelp').textContent = draftLineEnabled ? '鼠标碰到屏幕边缘、按快捷键时放下晾衣绳'
    : '已关闭：碰边缘不放下，快捷键和面板上的挂钩按钮都不起作用；挂着的便签和提醒都留着，打开后恢复';
  for (const f of ['#lineSideField', '#linePinField', '#linePaceField', '#lineStyleField']) $(f).classList.toggle('line-off', !draftLineEnabled);
}
/** 位置说明下面是程序坞提示：后端按当前屏幕算，为空不显示；连点几下只认最后一次的结果 */
function paintLineSide() {
  for (const i of lineSideIns) i.checked = i.value === draftLineSide;
  $('#lineSideHelp').textContent = LINE_SIDE_HELP()[draftLineSide];
  // 先藏起上一个位置的提示，读到新的再显示；读不到就一直不显示
  lineSideHintEl.hidden = true;
  const seq = ++lineHintSeq;
  void lineSideHint(draftLineSide).then((t) => {
    if (seq !== lineHintSeq) return;
    lineSideHintEl.textContent = t;
    lineSideHintEl.hidden = !t;
  }, (e: AppError) => void info(`读取程序坞提示失败 kind=${e.kind}`));
}
lineOnIn.addEventListener('change', () => {
  draftLineEnabled = lineOnIn.checked;
  paintLineOn();
});
linePinIn.addEventListener('change', () => void (draftLinePinned = linePinIn.checked));
// 晾衣绳出现、收起的快慢：只改表单里的选择，随“保存设置”生效
const PACES: Pace[] = ['fast', 'normal', 'slow'];
const draftPace: Record<'lineAppear' | 'lineLeave', Pace> = { lineAppear: 'normal', lineLeave: 'normal' };
const paceSegs = [...document.querySelectorAll<HTMLElement>('[data-pace-seg]')];
function paintPace() {
  const PACE_HELP: Record<'lineAppear' | 'lineLeave', Record<Pace, string>> = {
    lineAppear: { fast: '鼠标碰到边缘停 0.1 秒就放下', normal: '鼠标碰到边缘停 0.2 秒放下', slow: '停 0.5 秒才放下，鼠标划过边缘不放下' },
    lineLeave: { fast: '鼠标离开 0.25 秒就收起', normal: '鼠标离开 0.35 秒收起', slow: '鼠标离开 0.8 秒才收起' },
  };
  for (const seg of paceSegs) {
    const k = seg.id as keyof typeof draftPace;
    for (const b of seg.querySelectorAll<HTMLElement>('[data-pace]')) {
      const on = b.dataset.pace === draftPace[k];
      b.setAttribute('aria-checked', String(on));
      b.tabIndex = on ? 0 : -1;
    }
    $(`#${k}Help`).textContent = PACE_HELP[k][draftPace[k]];
  }
}
for (const seg of paceSegs) {
  const k = seg.id as keyof typeof draftPace;
  seg.addEventListener('click', (e) => {
    const b = (e.target as Element).closest<HTMLElement>('[data-pace]');
    if (!b) return;
    draftPace[k] = b.dataset.pace as Pace;
    paintPace();
  });
  seg.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    e.stopPropagation();
    const i = PACES.indexOf(draftPace[k]) + (e.key === 'ArrowRight' ? 1 : -1);
    draftPace[k] = PACES[Math.max(0, Math.min(PACES.length - 1, i))];
    paintPace();
    seg.querySelector<HTMLElement>(`[data-pace="${draftPace[k]}"]`)!.focus();
  });
}
// 设置“健康”（M35 规则 15，设计 4.7）：总开关关着时下面都置灰；休息、喝水各自关着时它那几行置灰。样式和“预览”一直能点：开之前也能先看
const healthOnIn = $<HTMLInputElement>('#healthOn'), healthRestIn = $<HTMLInputElement>('#healthRest'), healthWaterIn = $<HTMLInputElement>('#healthWater');
// 分钟数选项只在 healthMinutes 里定义一份；开发构建多 1 / 2 / 5 分钟方便测（设计 §8），后端校验同样只在开发构建放行。
// 看 MODE 不看 DEV：官网演示（scripts/site-demo）为了留着截图遮罩的替身把 DEV 定成了 true，演示里不该有这些短间隔
const healthMin = healthMinutes(import.meta.env.MODE === 'development');
const minuteSel = (id: string, ms: number[]) => {
  const sel = $<HTMLSelectElement>(id);
  const minutes = (m: number) => formatCount('minutes', m);
  sel.replaceChildren(...ms.map((m) => new Option(minutes(m), String(m))));
  bindLocale(() => ms.forEach((m, i) => { sel.options[i].text = minutes(m); }));
  return popSel(sel);
};
const healthRestMinIn = minuteSel('#healthRestMin', healthMin.rest), healthAwayMinIn = minuteSel('#healthAwayMin', healthMin.away);
const healthWaterMinIn = minuteSel('#healthWaterMin', healthMin.water), healthLingerMinIn = minuteSel('#healthLingerMin', healthMin.linger);
const draftHealth: { healthRestStyle: RestStyle; healthWaterStyle: WaterStyle } = { healthRestStyle: 'tide', healthWaterStyle: 'sprout' };
const healthSegs = [$('#healthRestStyle'), $('#healthWaterStyle')];
function paintHealth() {
  const on = healthOnIn.checked;
  for (const el of document.querySelectorAll<HTMLElement>('#st-health [data-health]')) {
    const k = el.dataset.health;
    dimItem(el, !on || (k === 'rest' && !healthRestIn.checked) || (k === 'water' && !healthWaterIn.checked));
  }
  for (const seg of healthSegs)
    for (const b of seg.querySelectorAll<HTMLElement>('[data-v]')) {
      const sel = b.dataset.v === draftHealth[seg.id as keyof typeof draftHealth];
      b.setAttribute('aria-checked', String(sel));
      b.tabIndex = sel ? 0 : -1;
    }
}
for (const el of [healthOnIn, healthRestIn, healthWaterIn]) el.addEventListener('change', paintHealth);
for (const seg of healthSegs) {
  const k = seg.id as keyof typeof draftHealth;
  const pick = (b: HTMLElement | null | undefined) => {
    if (!b) return;
    (draftHealth as Record<string, string>)[k] = b.dataset.v!;
    paintHealth();
  };
  seg.addEventListener('click', (e) => pick((e.target as Element).closest<HTMLElement>('[data-v]')));
  seg.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    e.stopPropagation();
    const bs = [...seg.querySelectorAll<HTMLElement>('[data-v]')];
    const b = bs[e.key === 'ArrowRight' ? 1 : 0];
    pick(b);
    b.focus();
  });
}
$('#healthRestPreview').addEventListener('click', () => void healthPreview('rest', draftHealth.healthRestStyle));
$('#healthWaterPreview').addEventListener('click', () => void healthPreview('water', draftHealth.healthWaterStyle));
lineSideEl.addEventListener('change', (e) => {
  draftLineSide = (e.target as HTMLInputElement).value as LineSide;
  paintLineSide();
});
// 设置“Pro”：概览（授权卡片 + 功能清单）和授权、各功能的子页。切到别的标签再回来停在原来的子页，重新打开设置回到概览。
// focus：undefined 时进子页聚焦“‹ Pro”、回概览聚焦刚才那一行；null 不动焦点（由调用方聚焦具体控件）
const proPages = [...document.querySelectorAll<HTMLElement>('#st-pro .pro-page')];
const proLicEl = $('#proLic'), proLicBuy = $<HTMLButtonElement>('#proLicBuy'), proLicRenew = $<HTMLButtonElement>('#proLicRenew'), proLicCode = $<HTMLButtonElement>('#proLicCode'), proLicManage = $<HTMLButtonElement>('#proLicManage');
const lineOnQuick = $<HTMLInputElement>('#lineOnQuick'), beltOnQuick = $<HTMLInputElement>('#beltOnQuick');
// 搅拌机：总开关、快捷键与配方列表都是草稿，保存时写回。自带配方的默认值第一次打开设置时取
const mixerOnIn = $<HTMLInputElement>('#mixerOn'), mixerOnQuick = $<HTMLInputElement>('#mixerOnQuick');
let draftRecipes: Recipe[] = [];
const mixerDefs: Recipe[] = [];
const recipes = mountRecipes($('#mixerRecipes'), {
  get: () => draftRecipes,
  set: (l) => {
    draftRecipes = l;
    paintMixerSum();
  },
  defaults: mixerDefs,
  composing,
});
// 编辑框里 Esc 只收起编辑（recipes.ts 已拦下）；旧 WebKit 仍会触发对话框的 cancel，按此标记拦下（同应用列表）
$('#mixerRecipes').addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || !e.defaultPrevented) return;
  escClosedList = true;
  setTimeout(() => (escClosedList = false));
});
// 摘要里的配方数是打开的那几个
const paintMixerSum = () => featSummary($('#proSumMixer'), mixerOnIn.checked, mixerKey.pending, formatCount('recipes', draftRecipes.filter((r) => r.show).length));
const LINE_SIDE_NAME = (): Record<LineSide, string> => ({ top: '顶部', left: '左侧', right: '右侧' });
let proPage = 'proHome';
function proGo(id: string, focus?: HTMLElement | null, animate = true) {
  const from = proPage;
  if (from !== id) {
    proPage = id;
    for (const p of proPages) {
      p.hidden = p.id !== id;
      p.classList.remove('in-r', 'in-l');
    }
    const cur = $(`#${id}`);
    if (animate) {
      void cur.offsetWidth;
      cur.classList.add(id === 'proHome' ? 'in-l' : 'in-r');
    }
    $('#st-pro').scrollTop = 0;
    if (id === 'proHome') paintProHome();
    else if (id === 'proEditPage') paintEditApi();
  }
  if (id === 'proEditPage') {
    paintEditClearErr();
    void paintEditRecent();
  }
  if (focus === undefined) focus = id === 'proHome' ? $(`[data-pro-go="${from}"]`) : $(`#${id} .pro-back`);
  focus?.focus({ preventScroll: true });
}
/** 功能行的摘要：快捷键 · 其余设置；关着写“已关闭” */
function featSummary(el: HTMLElement, on: boolean, hotkey: string, rest: string) {
  if (!on) return void (el.textContent = '已关闭');
  const k = document.createElement(hotkey ? 'kbd' : 'span');
  k.textContent = hotkey ? hotkeyLabel(hotkey, S.platform.os, keycaps) : '没有快捷键';
  el.replaceChildren(k, '·', rest);
}
/** 子页里关着时的一项：变淡、不可操作。录制框那一项只变淡：关着时快捷键冲突也写在它下面，要能改 */
function dimItem(el: HTMLElement, off: boolean) {
  el.classList.toggle('line-off', off);
  el.inert = off && !el.querySelector('[id$="Hotkey"]');
}
function paintLicense() {
  const c = proCard(S.line.pro, S.line.canBuy);
  proLicEl.dataset.tone = c.tone;
  $('#proLicTitle').textContent = c.title;
  $('#proLicSub').textContent = c.sub;
  proLicBuy.hidden = !c.buy;
  proLicRenew.hidden = !c.renew;
  proLicCode.hidden = !c.code;
  proLicManage.hidden = !c.manage;
  // 有站点地址就放，授权、试用、过期都一样
  $('#proMore').hidden = !S.line.canBuy;
}
function paintProHome() {
  if (isStore) storePanel?.paint();
  else paintLicense();
  lineOnQuick.checked = draftLineEnabled;
  beltOnQuick.checked = beltOnIn.checked;
  featSummary($('#proSumLine'), draftLineEnabled, lineKey.pending, LINE_SIDE_NAME()[draftLineSide] + (draftLinePinned ? ' · 一直显示' : ''));
  featSummary($('#proSumBelt'), beltOnIn.checked, beltKey.pending, beltAutoIn.value === 'auto' ? '自动开启' : '手动开启');
  mixerOnQuick.checked = mixerOnIn.checked;
  paintMixerSum();
  memeOnQuick.checked = memeOnIn.checked;
  paintMemeSum();
  paintMemeCaption();
  $('#proFeatMeme').classList.toggle('off', !memeOnIn.checked);
  editOnQuick.checked = editOnIn.checked;
  featSummary($('#proSumEdit'), editOnIn.checked, editKey.pending, isStore ? '本机改字' : draftEditMode === 'ai' ? '直接用 AI' : '先在本机改');
  $('#proFeatEdit').classList.toggle('off', !editOnIn.checked);
  $('#proFeatLine').classList.toggle('off', !draftLineEnabled);
  $('#proFeatBelt').classList.toggle('off', !beltOnIn.checked);
  $('#proFeatMixer').classList.toggle('off', !mixerOnIn.checked);
  // 传送带关着时下面几项变淡，仍可改（同晾衣绳）
  for (const el of document.querySelectorAll('#proBeltPage > .line, #proBeltPage > .field')) el.classList.toggle('line-off', !beltOnIn.checked);
  for (const el of document.querySelectorAll<HTMLElement>('#proMixerPage > .line, #proMixerPage > .field, #proMixerPage > .recipes')) dimItem(el, !mixerOnIn.checked);
  // 生图接口和改字共用：表情包制作关着、改字开着时照常能填
  for (const el of document.querySelectorAll<HTMLElement>('#proMemePage > .line, #proMemePage > .field, #proMemePage > .help'))
    dimItem(el, !memeOnIn.checked && !('iface' in el.dataset && S.line.edit && editOnIn.checked));
  // 改字关着时改过的图还在，照样能清空
  for (const el of document.querySelectorAll<HTMLElement>('#proEditPage > .field, #proEditPage > .line:not(#editRecentRow)')) dimItem(el, !editOnIn.checked);
}
$('#st-pro').addEventListener('click', (e) => {
  const t = e.target as Element, go = t.closest<HTMLElement>('[data-pro-go]');
  if (go) proGo(go.dataset.proGo!);
  else if (t.closest('[data-pro-back]')) proGo('proHome');
});
// 概览上的开关和子页里的是同一份草稿
lineOnQuick.addEventListener('change', () => {
  lineOnIn.checked = lineOnQuick.checked;
  lineOnIn.dispatchEvent(new Event('change'));
});
beltOnQuick.addEventListener('change', () => {
  beltOnIn.checked = beltOnQuick.checked;
  paintProHome();
});
lineOnIn.addEventListener('change', paintProHome);
beltOnIn.addEventListener('change', paintProHome);
mixerOnQuick.addEventListener('change', () => {
  mixerOnIn.checked = mixerOnQuick.checked;
  paintProHome();
});
mixerOnIn.addEventListener('change', paintProHome);
$('#mixerTrGo').addEventListener('click', () => showStControl(trBaseIn));
// 表情包制作：开关、快捷键与生图接口都是草稿，保存时写回
const memeOnIn = $<HTMLInputElement>('#memeOn'), memeOnQuick = $<HTMLInputElement>('#memeOnQuick');
const memeProvEl = $('#memeProv'), memeFmtEl = $('#memeFmt');
const memeUrlIn = $<HTMLInputElement>('#memeBaseUrl'), memeKeyIn = $<HTMLInputElement>('#memeApiKey'), memeModelIn = $<HTMLInputElement>('#memeModel');
const memeUrlErr = $('#memeBaseUrlErr'), memeResult = $('#memeTestResult'), memeTestBtn = $<HTMLButtonElement>('#memeTestBtn'), memeImg = $<HTMLImageElement>('#memeTestImg');
let memeProvider = 'openai', memeFormat: MemeFormat = 'openai';
const paintMemeSum = () => featSummary($('#proSumMeme'), memeOnIn.checked, memeKey.pending, isStore ? '本机制作' : memeModelIn.value.trim() ? memeModelIn.value.trim() : '生图接口未配置');
memeProvEl.replaceChildren(...[...MEME_PRESETS.map((p) => [p.key, p.label]), ['custom', '自定义']].map(([k, t]) => {
  const b = document.createElement('button');
  b.type = 'button';
  b.setAttribute('role', 'radio');
  b.dataset.prov = k;
  b.textContent = t;
  return b;
}));
function paintMemeIface() {
  for (const b of memeProvEl.querySelectorAll<HTMLElement>('[data-prov]')) {
    const on = b.dataset.prov === memeProvider;
    b.setAttribute('aria-checked', String(on));
    b.tabIndex = on ? 0 : -1;
  }
  for (const b of memeFmtEl.querySelectorAll<HTMLElement>('[data-fmt]')) {
    const on = b.dataset.fmt === memeFormat;
    b.setAttribute('aria-checked', String(on));
    b.tabIndex = on ? 0 : -1;
  }
}
const memeEdited = (f: MemeField) => {
  memeProvider = providerAfterEdit(memeProvider, f);
  paintMemeIface();
};
const paintMemeUrlErr = (msg: string | null) => {
  memeUrlErr.textContent = msg ?? '';
  memeUrlErr.hidden = !msg;
  memeUrlIn.setAttribute('aria-invalid', String(!!msg));
  paintStErr();
};
memeProvEl.addEventListener('click', (e) => {
  const k = (e.target as Element).closest<HTMLElement>('[data-prov]')?.dataset.prov;
  if (!k) return;
  const p = memePreset(k);
  memeProvider = k;
  if (p) {
    memeFormat = p.format;
    memeUrlIn.value = p.baseUrl;
    memeModelIn.value = p.model;
    paintMemeUrlErr(null);
    paintMemeSum();
  }
  paintMemeIface();
});
memeFmtEl.addEventListener('click', (e) => {
  const f = (e.target as Element).closest<HTMLElement>('[data-fmt]')?.dataset.fmt as MemeFormat | undefined;
  if (!f) return;
  memeFormat = f;
  memeEdited('format');
});
memeUrlIn.addEventListener('input', () => {
  memeEdited('baseUrl');
  if (!memeUrlErr.hidden && baseUrlError(memeUrlIn.value) === null) paintMemeUrlErr(null);
});
memeModelIn.addEventListener('input', () => {
  memeEdited('model');
  paintMemeSum();
});
$('#memeKeyBtn').addEventListener('click', () => {
  const show = memeKeyIn.type === 'password';
  memeKeyIn.type = show ? 'text' : 'password';
  $('#memeKeyBtn').textContent = show ? '隐藏' : '显示';
});
const setMemeResult = (t: string, cls = '') => {
  memeResult.textContent = t;
  memeResult.className = `help tr-result ${cls}`;
  if (memeImg.src.startsWith('blob:')) URL.revokeObjectURL(memeImg.src);
  memeImg.hidden = true;
};
// 用当前（未保存）的接口配置生成一张小图；期间按钮不可再点
memeTestBtn.addEventListener('click', () => {
  const baseUrl = memeUrlIn.value.trim().replace(/\/+$/, ''), model = memeModelIn.value.trim();
  const urlErr = baseUrlError(baseUrl);
  if (urlErr) return paintMemeUrlErr(urlErr);
  if (!baseUrl || !model) return setMemeResult('接口地址和模型 ID 都要填', 'is-err');
  if (!imageApiReady(baseUrl, model, memeKeyIn.value)) return setMemeResult('这个服务商要填 API Key', 'is-err');
  memeTestBtn.disabled = true;
  setMemeResult('测试中…');
  void memeTestImage({ format: memeFormat, baseUrl, apiKey: memeKeyIn.value.trim(), model }).then(
    (png) => {
      setMemeResult('✓ 能生成');
      memeImg.src = URL.createObjectURL(new Blob([png], { type: 'image/png' }));
      memeImg.hidden = false;
    },
    (e: unknown) => setMemeResult(typeof e === 'string' ? e : (e as AppError).message ?? '生成失败', 'is-err'),
  ).finally(() => (memeTestBtn.disabled = false));
});
memeOnQuick.addEventListener('change', () => {
  memeOnIn.checked = memeOnQuick.checked;
  paintProHome();
});
memeOnIn.addEventListener('change', paintProHome);
const paintMemeCaption = () => ($('#memeCaption').textContent = memeCaptionState(trBaseIn.value, trModelIn.value));
$('#memeTrGo').addEventListener('click', () => showStControl(trBaseIn));
// 改字：开关、快捷键、怎么改都是草稿，保存时写回；清空“最近改过”当场生效
const editOnIn = $<HTMLInputElement>('#editOn'), editOnQuick = $<HTMLInputElement>('#editOnQuick'), editModeEl = $('#editMode');
const editClearBtn = $<HTMLButtonElement>('#editClear'), editRecentEl = $('#editRecent'), editClearErr = $('#editClearErr');
let draftEditMode: Settings['editMode'] = 'local';
function paintEditApi() {
  const s = editApiState(draftEditMode, memeUrlIn.value, memeModelIn.value, memeKeyIn.value);
  $('#editApi').textContent = s.text;
  $('#editApiGo').textContent = s.go;
}
function paintEditClearErr(msg = '') {
  editClearErr.textContent = msg;
  editClearErr.hidden = !msg;
  // 在最底下，写出来时滚到看得见
  if (msg) editClearErr.scrollIntoView({ block: 'nearest' });
  paintStErr();
}
/** 取一次“最近改过”的张数和占用，返回张数；读不到返回 null。连着取几次只画最后一次的 */
let editRecentSeq = 0;
async function paintEditRecent(): Promise<number | null> {
  const seq = ++editRecentSeq;
  const got = await teRecentStats().catch((e: AppError) => {
    void info(`读取“最近改过”统计失败 kind=${e.kind}`);
    return null;
  });
  if (seq === editRecentSeq) {
    editRecentEl.textContent = got ? editRecentText(...got) : '读不到有几张，现在不能清空';
    editClearBtn.disabled = !got?.[1];
  }
  return got && got[0];
}
editOnQuick.addEventListener('change', () => {
  editOnIn.checked = editOnQuick.checked;
  paintProHome();
});
editOnIn.addEventListener('change', paintProHome);
// 原生单选：点击与方向键切换都由浏览器处理
editModeEl.addEventListener('change', (e) => {
  draftEditMode = (e.target as HTMLInputElement).value as Settings['editMode'];
  paintEditApi();
});
// 生图接口在“表情包制作”的子页里，从服务商那一项开始
function goImageApi() {
  showStControl(memeProvEl.querySelector<HTMLElement>('[aria-checked="true"]')!);
  memeProvEl.closest('.field')!.scrollIntoView({ block: 'start' });
}
$('#editApiGo').addEventListener('click', goImageApi);
editClearBtn.addEventListener('click', () => void (async () => {
  paintEditClearErr();
  // 张数以点的这一刻为准：设置开着时可能又改好了一张
  const n = await paintEditRecent();
  if (n === null || editClearBtn.disabled || !(await confirm(editClearAsk(n)))) return;
  // 清空后按钮不可点，接不住焦点：确认框关了回到“‹ Pro”
  cfReturn = $('#proEditPage .pro-back');
  const err = await teRecentClear().then(() => null, (e: AppError) => e);
  // 没清成的可能已经删了几张：重新取。清成了、取不到时照样说清空了
  const left = await paintEditRecent();
  if (err) paintEditClearErr(`没清成：${err.message}`);
  else if (left === null) editRecentEl.textContent = '已清空';
})());
if (!isMas) {
  proLicCode.addEventListener('click', () => proGo('proLicPage', proCodeIn));
  proLicManage.addEventListener('click', () => proGo('proLicPage'));
  proLicBuy.addEventListener('click', () => void proBuy().catch((err: AppError) => {
    proGo('proLicPage', null);
    paintProErr(err.message);
  }));
  $('#proMore').addEventListener('click', () => void proSite().catch((err: AppError) => toast(err.message, { icon: 'x' })));
  // 续费：后端带上存着的授权码打开购买页。出错写在授权页：已授权时输入框藏着，写在停用按钮下面
  proLicRenew.addEventListener('click', () => void proRenew().catch((err: AppError) => {
    proGo('proLicPage', null);
    (S.line.pro.state === 'licensed' ? paintProOffErr : paintProErr)(err.message);
  }));
  // 在输入框里按 Enter 是激活，不是保存设置
  proCodeIn.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' || e.isComposing) return;
    e.preventDefault();
    activatePro();
  });
  proCodeIn.addEventListener('input', () => paintProErr());
}

// 截图、录屏文件夹：设置里存空字符串表示默认文件夹，输入框只显示默认路径的写法。
// 取消选择不改；选好的路径只在保存时写回。失败写在这一行下方（提示条会被设置框盖住）
function dirField(id: string, placeholder: () => string) {
  const input = $<HTMLInputElement>(`#${id}`), errEl = $(`#${id}Err`);
  const f = {
    pending: '',
    paint(err = '') {
      errEl.textContent = err;
      errEl.hidden = !err;
      paintStErr();
      input.value = f.pending;
      input.placeholder = placeholder();
    },
  };
  // 系统的选择窗口会抢走面板的焦点：期间失焦不隐藏，关掉后面板没拿回焦点再补隐藏
  $(`#${id}Btn`).addEventListener('click', () => {
    picking = true;
    syncDialogOpen();
    void pickFolder(f.pending || undefined).then((d) => {
      if (!d) return;
      f.pending = d;
      f.paint();
    }, (err) => f.paint(`打开选择文件夹窗口失败：${String(err)}`)).finally(() => {
      picking = false;
      syncDialogOpen();
    });
  });
  return f;
}
const shotDir = dirField('shotDir', () => (S.platform.os === 'macos' ? '~/Pictures/xPaste' : '图片\\xPaste'));
const recDir = dirField('recDir', () => '~/Movies/xPaste');
// 翻译标签（M26 规则 6）：默认翻译方式与“系统翻译”一组只在本机能用系统翻译时出现，“AI 翻译”一组常驻，
// 两组各自配置、互不隐藏。stored 为空串（未选）时按本机能力显示，用户没动就保存时原样写回
const trEngineEl = $('#trEngine'), trEngineIns = [...trEngineEl.querySelectorAll<HTMLInputElement>('input')];
const trBaseIn = $<HTMLInputElement>('#trBaseUrl'), trKeyIn = $<HTMLInputElement>('#trApiKey'), trModelIn = $<HTMLInputElement>('#trModel');
const trLangIn = popSel($<HTMLSelectElement>('#trLang')), trBaseErr = $('#trBaseUrlErr'), trTestBtn = $<HTMLButtonElement>('#trTestBtn'), trResult = $('#trTestResult');
const trPackRow = $('#trPackRow'), trPack = $('#trPack'), trPackBtn = $('#trPackBtn');
// trKnown：本机能否用系统翻译。第一次查到之前按 macOS 能用先画，免得常见情况（macOS 26+）打开时闪一下接口三项；查到后跨打开保留
let trKnown: boolean | null = null, trEngine: 'system' | 'openai' = 'openai', trTouched = false, trSeq = 0, trOpenSeq = 0;
const trSupported = () => mac && (trKnown ?? true);
const trEffective = () => (trSupported() ? trEngine : 'openai');
const trSave = () => (trTouched || !mac ? trEffective() : S.settings.translateEngine);
function showTrPack(t: string, btn = false) {
  trPackRow.hidden = !t;
  trPack.textContent = t;
  trPackBtn.hidden = !btn;
}
const trSecond = $<HTMLSelectElement>('#trSecond');
for (const opt of trLangIn.options) trSecond.add(opt.cloneNode(true) as HTMLOptionElement);
if (isMas) {
  trLangIn.add(new Option('', 'system'), 0);
  popSel(trSecond);
} else $('#trSecondField').hidden = true;
const trFields = () => targetFields(trLangIn.value, trSecond.value, currentLocale().preferred);
const trPair = () => pairLabel({source: trSecond.value, target: trFields().translateLang});
let previousTarget = preferredTarget(currentLocale().preferred);
addEventListener('xpaste-region-changed', () => {
  const next = preferredTarget(currentLocale().preferred);
  if (S.settings?.translatePrimary === 'system' && previousTarget !== next) invalidateTranslations(S.settings, true);
  previousTarget = next;
  if (dlg.open) paintTrPack();
});
const conflictingLanguages = () => isMas && sameLanguage(trFields().translateLang, trSecond.value);
function paintTrPack() {
  const seq = ++trSeq;
  // 第二语言选项是运行时克隆的，界面切换时同步名称，保留表单选择。
  for (const option of [...trSecond.options].slice(1)) option.text = LANG_LABEL[option.value];
  if (isMas) trLangIn.options[0].text = `跟随系统（${LANG_LABEL[preferredTarget(currentLocale().preferred)]}）`;
  const show = showTrPack, pair = trPair();
  if (conflictingLanguages()) return show('请为第二语言选择不同的语言，简繁中文视为同一种语言');
  show('');
  if (!trSupported()) {
    if (isMas) show('系统翻译需要 macOS 26 或更高版本');
    return;
  }
  if (!trSecond.value) return show('翻译时按实际语言对检查语言包');
  void translateStatus(trFields().translateLang, trSecond.value).then(
    (r) => {
      if (seq !== trSeq) return;
      if (r.pair?.state === 'ready') show(`${pair}：已下载`);
      else if (r.pair?.state === 'download') show(`${pair}：未下载`, true);
      else if (r.pair?.state === 'unsupported') show(`${pair}：系统翻译不支持这种语言`);
    },
    (e: AppError) => void info(`读取翻译语言包状态失败 kind=${e.kind}`),
  );
}
function paintTrEngine() {
  $('#trEngineBox').hidden = isMas || !trSupported();
  $('#trSys').hidden = !isMas && !trSupported();
  for (const i of trEngineIns) i.checked = i.value === trEngine;
  setTrResult('');
  paintTrPack();
}
function setTrEngine(e: 'system' | 'openai') {
  trEngine = e;
  trTouched = true;
  paintTrEngine();
}
// 原生单选：点击与方向键切换都由浏览器处理
trEngineEl.addEventListener('change', (e) => setTrEngine((e.target as HTMLInputElement).value as 'system' | 'openai'));
trSecond.addEventListener('change', paintTrPack);
trLangIn.addEventListener('change', () => {
  if (!isMas) trSecond.value = trLangIn.value === 'en' ? '' : 'en';
  paintTrPack();
});
// 下载语言包（M26 规则 17）：系统确认框挂在面板上弹出；结果回来重查。期间换了语言或重画过，结果丢掉
trPackBtn.addEventListener('click', () => {
  const seq = ++trSeq;
  showTrPack(`${trPair()}：下载中…`);
  void translateDownload('panel', trSecond.value, trFields().translateLang).then(
    () => seq === trSeq && paintTrPack(),
    (e: AppError) => {
      if (!packBusy(e)) toast(e.message);
      if (seq === trSeq) paintTrPack();
    },
  );
});
$('#trKeyBtn').addEventListener('click', () => {
  const show = trKeyIn.type === 'password';
  trKeyIn.type = show ? 'text' : 'password';
  $('#trKeyBtn').textContent = show ? '隐藏' : '显示';
});
function paintTrUrlErr(msg: string | null) {
  trBaseErr.textContent = msg ?? '';
  trBaseErr.hidden = !msg;
  trBaseIn.setAttribute('aria-invalid', String(!!msg));
  paintStErr();
}
trBaseIn.addEventListener('input', paintMemeCaption);
trModelIn.addEventListener('input', paintMemeCaption);
trBaseIn.addEventListener('input', () => !trBaseErr.hidden && baseUrlError(trBaseIn.value) === null && paintTrUrlErr(null));
const setTrResult = (t: string, cls = '') => {
  trResult.textContent = t;
  trResult.className = `help tr-result ${cls}`;
};
// 用“AI 翻译”一组当前（未保存）的值测试；系统翻译看语言包一行。期间按钮不可再点
trTestBtn.addEventListener('click', () => {
  trTestBtn.disabled = true;
  setTrResult('测试中…');
  void translateTest('openai', trBaseIn.value.trim().replace(/\/+$/, ''), trKeyIn.value, trModelIn.value.trim(), trFields().translateLang).then(
    (t) => setTrResult(`✓ 可以翻译：${t}`, 'is-ok'),
    (e: AppError) => setTrResult(e.message, 'is-err'),
  ).finally(() => (trTestBtn.disabled = false));
});
// 打开设置时回填并查系统翻译可用性
function openTranslateTab(st: Settings) {
  trBaseIn.value = st.translateBaseUrl;
  trKeyIn.value = st.translateApiKey;
  trKeyIn.type = 'password';
  $('#trKeyBtn').textContent = '显示';
  trModelIn.value = st.translateModel;
  trLangIn.value = isMas ? st.translatePrimary : st.translateLang;
  trSecond.value = st.translateSecondary ?? '';
  // 文案一组的状态读这里刚填好的值（paintProHome 在它之前跑过一次）
  paintMemeCaption();
  trTouched = false;
  paintTrUrlErr(null);
  setTrResult('');
  trTestBtn.disabled = false;
  trEngine = st.translateEngine === 'openai' ? 'openai' : 'system';
  paintTrEngine();
  if (!mac) return;
  const seq = ++trOpenSeq;
  void translateStatus(trFields().translateLang).then(
    (r) => {
      // 上一次打开设置的迟到回复丢掉；结果跨打开保留，只在能力和先前假设不同时重画
      if (seq !== trOpenSeq) return;
      const changed = trSupported() !== r.supported;
      trKnown = r.supported;
      if (changed) paintTrEngine();
    },
    (e: AppError) => void info(`读取翻译状态失败 kind=${e.kind}`),
  );
}

$('#stTabs').addEventListener('click', (e) => {
  const t = (e.target as Element).closest<HTMLElement>('[role="tab"]');
  if (t) selectStTab(stTabs.indexOf(t), false);
});
// WAI-ARIA Tabs：←/→ 循环、Home / End，选中跟随焦点；跳过隐藏的标签（Windows 上的“录屏”）
$('#stTabs').addEventListener('keydown', (e) => {
  const i = shownTabTarget(e.key, stTab, stTabs.map((t) => !t.hidden), { meta: e.metaKey, ctrl: e.ctrlKey, alt: e.altKey });
  if (i === null) return;
  e.preventDefault();
  e.stopPropagation();
  selectStTab(i);
  stTabs[i].focus();
});

// 不记录这些应用：芯片 + 组合框（M15 P1）。草稿只在保存时写回，取消 / Esc / 遮罩丢弃
const ignoreBox = $('#ignoreBox'), ignoreChips = $('#ignoreChips'), ignoreList = $('#ignoreList');
let draftIgnored: string[] = [], allApps: string[] = [], appOpts: string[] = [], appActive = -1, escClosedList = false;
// from 起的芯片是新加的：弹入
function paintChips(from = Infinity) {
  ignoreChips.innerHTML = draftIgnored
    .map((n, i) => `<span class="chip app-chip">${esc(n)}<button type="button" data-rm="${i}" aria-label="移除 ${esc(n)}">${svg('x')}</button></span>`)
    .join('');
  [...ignoreChips.children].slice(from).forEach((c) => fx(c, [{ transform: 'scale(.9)' }, { transform: 'scale(1)' }], { duration: 220, easing: EASE_SPRING }));
}
// 只有键盘移动才滚动：悬停时滚动会让列表在鼠标下面爬
function setAppActive(i: number, scroll = true) {
  appActive = i;
  [...ignoreList.children].forEach((li, j) => li.setAttribute('aria-selected', String(j === i)));
  if (i < 0) return ignoreIn.removeAttribute('aria-activedescendant');
  ignoreIn.setAttribute('aria-activedescendant', `app-opt-${i}`);
  if (scroll) ignoreList.children[i].scrollIntoView({ block: 'nearest' });
}
// 有候选才展开
function paintAppList(open: boolean) {
  const wasHidden = ignoreList.hidden;
  appOpts = open ? pickerOptions(allApps, draftIgnored, ignoreIn.value) : [];
  ignoreList.innerHTML = appOpts.map((n, i) => `<li role="option" id="app-opt-${i}" aria-selected="false">${esc(n)}</li>`).join('');
  ignoreList.hidden = appOpts.length === 0;
  ignoreIn.setAttribute('aria-expanded', String(!ignoreList.hidden));
  setAppActive(-1);
  // 刚展开时整张列表滚入对话框中部滚动区，免得下半截压在页脚下面
  if (wasHidden && !ignoreList.hidden) ignoreList.scrollIntoView({ block: 'nearest' });
}
function addApps(text: string) {
  const from = draftIgnored.length;
  draftIgnored = addIgnored(draftIgnored, text);
  ignoreIn.value = '';
  paintChips(from);
  paintAppList(true);
}
ignoreIn.addEventListener('focus', () => paintAppList(true));
ignoreIn.addEventListener('input', () => paintAppList(true));
ignoreIn.addEventListener('blur', () => paintAppList(false));
ignoreIn.addEventListener('keydown', (e) => {
  // 输入法组字中的回车 / 方向键归输入法
  if (composing(e)) return;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    if (ignoreList.hidden) paintAppList(true);
    const n = appOpts.length, d = e.key === 'ArrowDown' ? 1 : -1;
    if (n) setAppActive(appActive < 0 ? (d > 0 ? 0 : n - 1) : (appActive + d + n) % n);
  } else if (e.key === 'Enter') {
    // 有高亮加高亮项，否则加输入的文字；输入为空且无高亮时照常提交
    if (appActive >= 0) addApps(appOpts[appActive]);
    else if (ignoreIn.value.trim()) addApps(ignoreIn.value);
    else return;
    e.preventDefault();
  } else if (e.key === 'Escape' && !ignoreList.hidden) {
    // 列表展开时 Esc 只收起列表；旧 WebKit 仍会触发对话框的 cancel，在那里按此标记拦下
    e.preventDefault();
    e.stopPropagation();
    paintAppList(false);
    escClosedList = true;
    setTimeout(() => (escClosedList = false));
  } else if (e.key === 'Backspace' && !ignoreIn.value && draftIgnored.length) {
    e.preventDefault();
    draftIgnored = draftIgnored.slice(0, -1);
    paintChips();
    paintAppList(!ignoreList.hidden);
  }
});
// 点候选不抢焦点：输入框不失焦、列表不先收起。Chromium / WebView2 只拦 pointerdown 不够，mousedown 也要拦
ignoreList.addEventListener('pointerdown', (e) => e.preventDefault());
ignoreList.addEventListener('mousedown', (e) => e.preventDefault());
// 悬停即高亮：鼠标与键盘共用一个高亮项，Enter 加的就是看到的那项
ignoreList.addEventListener('pointermove', (e) => {
  const li = (e.target as Element).closest('[role="option"]');
  const i = li ? [...ignoreList.children].indexOf(li) : -1;
  if (i >= 0 && i !== appActive) setAppActive(i, false);
});
ignoreList.addEventListener('click', (e) => {
  const li = (e.target as Element).closest('[role="option"]');
  if (li) addApps(appOpts[[...ignoreList.children].indexOf(li)]);
});
ignoreBox.addEventListener('click', (e) => {
  const b = (e.target as Element).closest<HTMLElement>('[data-rm]');
  if (b) {
    draftIgnored = removeIgnored(draftIgnored, draftIgnored[Number(b.dataset.rm)]);
    paintChips();
  }
  if (b || e.target === ignoreBox) ignoreIn.focus();
});

// 外观：点选即生效并立即保存（不防抖、不预览，关闭对话框不还原）。窗口主题由 save_settings 切换；
// 切到“跟随系统”时 prefers-color-scheme 随窗口主题翻转，由下方 matchMedia 监听整体切换
// 面板样式（M27 规则 1）：只改表单里的选择，随“保存设置”生效
const styleSeg = $('#styleSeg'), styleOpts = [...styleSeg.querySelectorAll<HTMLElement>('[data-style-opt]')];
let draftStyle: PanelStyle = 'full';
function paintStyle() {
  for (const b of styleOpts) {
    const on = b.dataset.styleOpt === draftStyle;
    b.setAttribute('aria-checked', String(on));
    b.tabIndex = on ? 0 : -1;
  }
  $('#styleHelp').textContent = draftStyle === 'compact' ? '只有搜索框和列表，按空格预览' : '分类、复制频谱和右侧预览';
}
styleSeg.addEventListener('click', (e) => {
  const b = (e.target as Element).closest<HTMLElement>('[data-style-opt]');
  if (!b) return;
  draftStyle = b.dataset.styleOpt as PanelStyle;
  paintStyle();
});
styleSeg.addEventListener('keydown', (e) => {
  if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
  e.preventDefault();
  e.stopPropagation();
  draftStyle = draftStyle === 'full' ? 'compact' : 'full';
  paintStyle();
  styleOpts.find((b) => b.dataset.styleOpt === draftStyle)!.focus();
});

const themeMode = () => (root.dataset.theme || 'system') as Appearance;
function paintTheme(instant: boolean) {
  const mode = themeMode();
  themeOpts.forEach((b, i) => {
    const on = b.dataset.themeOpt === mode;
    b.setAttribute('aria-checked', String(on));
    b.tabIndex = on ? 0 : -1;
    if (on) instantly(themePill, instant, () => (themePill.style.transform = `translateX(${i * 32}px)`));
  });
}
// 整体一次切换：两帧内关掉所有过渡，不让各元素按各自的过渡渐变（M16 规则 5）
function setTheme(mode: Appearance) {
  root.setAttribute('data-theme-switching', '');
  if (mode === 'system') delete root.dataset.theme;
  else root.dataset.theme = mode;
  paintTheme(true);
  requestAnimationFrame(() => requestAnimationFrame(() => root.removeAttribute('data-theme-switching')));
}
// save_settings 是异步命令，连点时并发保存可能乱序落盘：串行，上一次结束后再发当时最新的设置。
// savedAppearance 是最近一次确认落盘的外观，保存失败时回到它
let themeSave: Promise<unknown> = Promise.resolve(), savedAppearance: Appearance = 'dark';
async function applyAppearance(mode: Appearance) {
  if (mode === themeMode()) return;
  // 先改本地设置：保存途中 persistUi 落盘或点“保存设置”带上的都是新外观，不会把主题改回去
  S.settings = { ...S.settings, appearance: mode };
  setTheme(mode);
  const save = (themeSave = themeSave.catch(() => {}).then(() => {
    const s = S.settings;
    return saveSettings(s).then(() => void (savedAppearance = s.appearance));
  }));
  try {
    await save;
  } catch (e) {
    void info(`保存外观失败 kind=${(e as AppError).kind}`);
    // 等待期间又点了别的：交给后一次
    if (S.settings.appearance !== mode) return;
    S.settings = { ...S.settings, appearance: savedAppearance };
    setTheme(S.settings.appearance);
    toast('外观未能保存');
  }
}
themeSeg.addEventListener('click', (e) => {
  const b = (e.target as Element).closest<HTMLElement>('[data-theme-opt]');
  if (b) void applyAppearance(b.dataset.themeOpt as Appearance);
});
themeSeg.addEventListener('keydown', (e) => {
  if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
  e.preventDefault();
  e.stopPropagation();
  // 按住不放：只切一次，不每次重复都保存
  if (e.repeat) return;
  const i = themeOpts.findIndex((b) => b.dataset.themeOpt === themeMode());
  const n = themeOpts[(i + (e.key === 'ArrowRight' ? 1 : -1) + themeOpts.length) % themeOpts.length];
  void applyAppearance(n.dataset.themeOpt as Appearance);
  n.focus();
});

const setHotkeyHelp = (msg: string, err = false) => {
  hotkeyHelp.textContent = msg;
  hotkeyHelp.className = err ? 'err' : 'help';
  hotkeyIn.setAttribute('aria-invalid', String(err));
  paintStErr();
};
async function paintPerm() {
  permRow.hidden = shotPermRow.hidden = S.platform.os !== 'macos';
  if (permRow.hidden) return;
  const [ok, shotOk] = await Promise.all([accessibilityGranted().catch(() => false), screenCaptureGranted().catch(() => false)]);
  permState.textContent = ok ? '已授予' : '未授予';
  permBtn.hidden = ok;
  $('#shotPermOk').hidden = !shotOk;
  $('#shotPermBtn').hidden = shotOk;
}
// 识别设置：总开关关闭时子开关置灰（保存时照样带上它的勾选，后端两个都看）
function paintOcrBackfill() {
  ocrBackfillIn.disabled = !ocrOnIn.checked;
  $('#ocrBackfillRow').classList.toggle('is-disabled', !ocrOnIn.checked);
}
ocrOnIn.addEventListener('change', paintOcrBackfill);
// 数字项改正后行内错误随即消失（只清不报，报错仍在保存时）
for (const [inp, err, parse] of [[limitIn, limitErr, parseLimit], [frequentIn, frequentErr, parseFrequent]] as const)
  inp.addEventListener('input', () => {
    if (err.hidden || parse(inp.value) === null) return;
    err.hidden = true;
    inp.removeAttribute('aria-invalid');
    paintStErr();
  });
// 进度只在设置对话框打开时每 2 s 取一次；取不到就保持上一次的显示（纯展示，不提示）
let ocrTimer = 0;
function pollOcr() {
  ocrProgress().then(
    (p) => {
      ocrProgressEl.hidden = p.total === 0;
      ocrProgressEl.textContent = ocrProgressLabel(p.done, p.total);
      ocrUnsupportedEl.hidden = p.supported;
      // 支持时清空：#ocrOn 通过 aria-describedby 指向这里，隐藏元素的文字仍会被读屏念出
      ocrUnsupportedEl.textContent = p.supported ? ''
        : S.platform.os === 'windows'
          ? '当前系统没有可用的文字识别语言，可在“设置 > 时间和语言 > 语言”中为中文添加“光学字符识别”'
          : '需要 macOS 10.15 或更高';
    },
    () => {},
  );
}
function openSettings() {
  // bootstrap 之前没有设置可填；已打开时（托盘再点“设置…”）不重填，保留正在改的内容
  if (!S.settings.hotkey || dlg.classList.contains('is-shown')) return;
  clearTimeout(closeTimer);
  if (!dlg.open) dlgReturn = document.activeElement as HTMLElement | null;
  clearNote.textContent = keptNote(memeOn());
  $('#keepHelp').textContent = keepHelp(memeOn());
  logNote.textContent = logNoteText();
  snipNote.textContent = snipNoteText();
  const hasSnip = counts(S.records, favMin()).snip > 0;
  snipIoNote.textContent = hasSnip ? snipIoNoteText() : '还没有片段可以导出';
  snipExportBtn.disabled = !hasSnip;
  const st = S.settings;
  draftStyle = st.panelStyle;
  paintStyle();
  pendingHotkey = st.hotkey;
  hotkeyIn.value = hotkeyLabel(st.hotkey, S.platform.os, keycaps);
  setHotkeyHelp(hotkeyIdleText());
  shotKey.reset(st.shotHotkey);
  recKey.reset(st.recHotkey);
  trKey.reset(st.translateHotkey);
  pinsKey.reset(st.pinsHotkey);
  restorePinsIn.checked = st.restorePins;
  lineKey.reset(st.lineHotkey);
  beltKey.reset(st.beltHotkey);
  beltBackKey.reset(st.beltBackHotkey);
  beltOnIn.checked = st.beltEnabled;
  beltAutoIn.value = st.beltAuto ? 'auto' : 'manual';
  memeKey.reset(st.memeHotkey);
  memeOnIn.checked = st.memeEnabled;
  memeProvider = st.memeImageProvider;
  memeFormat = st.memeImageFormat;
  memeUrlIn.value = st.memeImageBaseUrl;
  memeKeyIn.value = st.memeImageApiKey;
  memeKeyIn.type = 'password';
  $('#memeKeyBtn').textContent = '显示';
  memeModelIn.value = st.memeImageModel;
  paintMemeUrlErr(null);
  setMemeResult('');
  memeTestBtn.disabled = false;
  paintMemeIface();
  $('#memeStats').textContent = '';
  if (!isFreeMas) void memeLibraryStats().then(([n, b]) => ($('#memeStats').textContent = memeStatsText(n, b)), (e: AppError) => void info(`读取表情包库统计失败 kind=${e.kind}`));
  editKey.reset(st.editHotkey);
  editOnIn.checked = st.editEnabled;
  draftEditMode = isStore ? 'local' : st.editMode;
  for (const i of editModeEl.querySelectorAll('input')) i.checked = i.value === draftEditMode;
  paintEditClearErr();
  mixerKey.reset(st.mixerHotkey);
  snippetKey.reset(st.snippetHotkey);
  ignoreCaseIn.checked = !st.expansionMatchCase;
  systemDateIn.checked = st.snippetDateFormat === 'system';
  autoExpandIn.checked = st.autoExpand;
  paintAutoHelp();
  void paintAutoPerm();
  mixerOnIn.checked = st.mixerEnabled;
  draftRecipes = st.mixerRecipes;
  recipes.reset();
  if (!isMas && S.line.available && !mixerDefs.length)
    void mixerDefaults().then((d) => {
      mixerDefs.push(...d);
      recipes.render();
    }, (e: AppError) => void info(`读取自带配方失败 kind=${e.kind}`));
  paintProStatus();
  draftLineStyle = st.lineStyle;
  paintLineStyle();
  draftLineEnabled = st.lineEnabled;
  paintLineOn();
  draftLineSide = st.lineSide;
  linePinIn.checked = draftLinePinned = st.linePinned;
  draftPace.lineAppear = st.lineAppear;
  draftPace.lineLeave = st.lineLeave;
  paintPace();
  healthOnIn.checked = st.healthEnabled;
  healthRestIn.checked = st.healthRest;
  healthWaterIn.checked = st.healthWater;
  healthRestMinIn.value = String(st.healthRestMin);
  healthAwayMinIn.value = String(st.healthAwayMin);
  healthWaterMinIn.value = String(st.healthWaterMin);
  healthLingerMinIn.value = String(st.healthLingerMin);
  draftHealth.healthRestStyle = st.healthRestStyle;
  draftHealth.healthWaterStyle = st.healthWaterStyle;
  paintHealth();
  if (S.line.available) paintLineSide();
  proGo('proHome', null, false);
  paintProHome();
  // 试用可能在面板开着时到期（没有广播），打开设置时重新取一次
  if (isStore && S.line.available) void storePanel?.refresh();
  if (!isMas && S.line.available)
    void proStatus().then((p) => {
      S.line.pro = p;
      paintProStatus();
      stylePicker?.set(draftLineStyle, lineLocked());
    }, () => {});
  // 激活进行中（激活链接拉起时设置可能已经开着）不清输入框
  if (!proBusy) {
    proCodeIn.value = '';
    paintProErr();
  }
  paintProOffErr();
  // 启动时被其他应用占用、没注册上的快捷键：只发过系统通知（可能被关掉），这里在录制框下标红、标签上出红点
  void hotkeyStatus().then((h) => {
    const taken = (name: string) => `${name}快捷键被其他应用占用，没有生效，请换一个`;
    if (h.panel) setHotkeyHelp(taken('唤起'), true);
    if (h.shot) shotKey.setHelp(taken('截图'), true);
    if (h.rec && S.platform.os === 'macos') recKey.setHelp(taken('录屏'), true);
    if (h.translate) trKey.setHelp(taken('翻译'), true);
    if (h.pins) pinsKey.setHelp(taken('贴图'), true);
    if (h.line && S.line.available) lineKey.setHelp(taken('便签'), true);
    if (h.belt && S.line.available) beltKey.setHelp(taken('传送带'), true);
    if (!isMas && h.mixer && S.line.available) mixerKey.setHelp(taken('搅拌机'), true);
    if (h.meme && S.line.available) memeKey.setHelp(taken('表情包制作'), true);
    if (h.edit && S.line.edit) editKey.setHelp(taken('改字'), true);
    if (h.snippets) snippetKey.setHelp(taken('片段'), true);
    if (h.snippetsPerm) snippetKey.setHelp(doublePermText(), true);
  }, (e: AppError) => void info(`读取快捷键状态失败 kind=${e.kind}`));
  shotDir.pending = st.shotDir;
  shotDir.paint();
  recDir.pending = st.recDir;
  recDir.paint();
  shotSaveCopyIn.checked = st.shotSaveCopy;
  longAutoIn.checked = st.longAutoScroll;
  recSystemAudioIn.checked = st.recSystemAudio;
  recMicIn.checked = st.recMicrophone;
  recCopyIn.checked = st.recCopy;
  recQualityIn.value = st.recQuality;
  recFpsIn.value = String(st.recFps);
  retainIn.value = optionFromRetention(st.retentionDays);
  limitIn.value = String(st.maxRecords);
  limitErr.hidden = true;
  limitIn.removeAttribute('aria-invalid');
  frequentIn.value = String(st.frequentMinUses);
  frequentErr.hidden = true;
  frequentIn.removeAttribute('aria-invalid');
  openTranslateTab(st);
  paintStErr();
  draftIgnored = [...st.ignoredApps];
  ignoreIn.value = '';
  paintChips();
  paintAppList(false);
  // 每次打开都重取（期间可能装了新应用）；取不到只记日志，照样能手输
  void installedApps().then(
    (a) => {
      allApps = a;
      if (document.activeElement === ignoreIn) paintAppList(true);
    },
    (e: AppError) => void info(`读取应用列表失败 kind=${e.kind}`),
  );
  sensitiveIn.checked = st.skipSensitive;
  moveTopIn.checked = st.moveToTop;
  autostartIn.checked = !isMas && st.launchAtLogin;
  updCheckIn.checked = !isMas && st.updateCheck;
  // 官方构建总有这一行，按钮打开更新窗口；源码构建本次运行发现了新版本才有，按钮打开 Release 页（M28 规则 4、8）
  if (!isMas) void updateAvailable().then((u) => {
    updRow.hidden = !u;
    if (!u) return;
    updVer.textContent = u.version ? `新版本 ${u.version}` : '检查更新';
    updCur.textContent = `当前 ${u.current}`;
    updBtn.textContent = u.url ? '前往下载' : u.version ? '更新…' : '检查更新…';
    updUrl = u.url ?? '';
  }, (e: AppError) => void info(`读取新版本失败 kind=${e.kind}`));
  ocrOnIn.checked = st.ocrEnabled;
  // 换机后仍显示已保存但不可用的选项。用户可以明确切回自动，保存其它设置不会改掉原偏好。
  ocrLanguageIn.value = st.ocrLanguage;
  const paintOcrPreference = () => {
    const available = S.platform.ocrLanguages;
    for (const option of ocrLanguageIn.options) {
      option.disabled = option.value !== 'auto' && !available.includes(option.value);
      option.hidden = option.disabled && !option.selected;
    }
    const fallback = mac && ocrLanguageIn.value !== 'auto' && !available.includes(ocrLanguageIn.value);
    $('#ocrLanguageRow').hidden = !available.length && !fallback;
    $('#ocrLanguageFallback').hidden = !fallback;
  };
  paintOcrPreference();
  ocrLanguageIn.onchange = paintOcrPreference;
  ocrBackfillIn.checked = st.ocrBackfill;
  $('#searchOptions').hidden = !isMas;
  pinyinIn.value = st.pinyinMode;
  matchCaseIn.checked = st.searchMatchCase;
  foldAccentsIn.checked = st.searchFoldAccents;
  fileTextIn.checked = st.searchFileText;
  $('#fileTextHelp').textContent = fileTextHelp(S.platform.os);
  paintOcrBackfill();
  pollOcr();
  ocrTimer ||= window.setInterval(pollOcr, 2000);
  paintTheme(true);
  void paintPerm();
  if (!dlg.open) dlg.showModal();
  syncDialogOpen();
  // 回到上次停留的标签（显示后才量得到指示条位置）；关闭时 display:none 不会清掉滚动位置，打开后再回到顶部
  selectStTab(stTab);
  stPanes.forEach((p) => (p.scrollTop = 0));
  void dlg.offsetWidth;
  dlg.classList.add('is-shown');
  // 聚焦标签本身：不让快捷键录制框或下拉框一打开就接按键（否则按截图快捷键会被当成在录制）。
  // 用 ⌘ , 或托盘打开时上一次输入是键盘，WebKit 会给这次程序聚焦画焦点环，看着像选中了什么：先压住，按键后照常显示
  const t = stTabs[stTab];
  t.dataset.quietFocus = '';
  t.focus();
}
const unquietFocus = () => stTabs.forEach((t) => delete t.dataset.quietFocus);
dlg.addEventListener('keydown', (e) => revealsFocus({ key: e.key, meta: e.metaKey, ctrl: e.ctrlKey }) && unquietFocus(), true);
dlg.addEventListener('pointerdown', unquietFocus, true);
function closeSettings() {
  dlg.classList.remove('is-shown');
  clearTimeout(closeTimer);
  closeTimer = window.setTimeout(() => dlg.close(), reduced.matches ? 0 : 150);
}
// 所有关闭路径（含面板隐藏时直接 close）都到这里：清掉弹入状态、焦点回到打开前的元素
dlg.addEventListener('close', () => {
  dlg.classList.remove('is-shown');
  clearInterval(ocrTimer);
  ocrTimer = 0;
  if (S.shown && dlgReturn?.isConnected) dlgReturn.focus({ preventScroll: true });
  dlgReturn = null;
});
dlg.addEventListener('cancel', (e) => {
  e.preventDefault();
  if (escClosedList || justComposed()) return;
  // 在“Pro”的子页里先回概览，再按才关设置
  if (proPage !== 'proHome' && stPanes[stTab]?.id === 'st-pro') return proGo('proHome');
  closeSettings();
});
// 遮罩点击才关：在输入框里拖选文字、松手落到遮罩上不算（那次 click 的目标也是 dialog）
let downOnBackdrop = false;
dlg.addEventListener('pointerdown', (e) => (downOnBackdrop = e.target === dlg));
dlg.addEventListener('click', (e) => {
  if ((e.target as Element).closest('[data-close]') || (e.target === dlg && downOnBackdrop)) closeSettings();
});
hotkeyIn.addEventListener('focus', () => setHotkeyHelp('请按下组合键，至少包含一个修饰键…'));
hotkeyIn.addEventListener('blur', () => setHotkeyHelp(hotkeyIdleText()));
recordKeys(hotkeyIn, setHotkeyHelp, recordHotkey);
function recordHotkey(h: string) {
  pendingHotkey = h;
  hotkeyIn.value = hotkeyLabel(h, S.platform.os, keycaps);
  setHotkeyHelp('已记录，保存后生效');
  fx(hotkeyIn, [{ transform: 'scale(.98)' }, { transform: 'scale(1)' }], { duration: 300, easing: EASE_SPRING });
}
// 授权要切去系统设置：设置框开着时失焦不隐藏，这里主动收起，免得面板盖住系统设置
const grantScreenCapture = () => void requestScreenCapture().then(hide, (err: AppError) => toast(err.message));
permBtn.addEventListener('click', () => void requestAccessibility().then(hide, (err: AppError) => toast(err.message)));
$('#shotPermBtn').addEventListener('click', grantScreenCapture);
$('#autoPermBtn').addEventListener('click', () => void requestAccessibility().then(hide, (err: AppError) => toast(err.message)));
form.addEventListener('submit', (e) => {
  e.preventDefault();
  void submitSettings();
});
async function submitSettings() {
  if (saving) return;
  if (conflictingLanguages()) {
    paintTrPack();
    return showStControl($('#trSecondBtn'));
  }
  const limit = parseLimit(limitIn.value), frequent = parseFrequent(frequentIn.value);
  limitErr.hidden = limit !== null;
  limitIn.setAttribute('aria-invalid', String(limit === null));
  frequentErr.hidden = frequent !== null;
  frequentIn.setAttribute('aria-invalid', String(frequent === null));
  paintStErr();
  // 接口地址不论默认用哪种都校验：“AI 翻译”一组常驻显示（M26 规则 6）
  const urlErr = isMas ? null : baseUrlError(trBaseIn.value);
  paintTrUrlErr(urlErr);
  const memeUrlBad = isMas ? null : baseUrlError(memeUrlIn.value);
  paintMemeUrlErr(memeUrlBad);
  // 切到第一个出错的标签（按标签顺序），聚焦其中出错的控件
  if (limit === null || frequent === null || urlErr || memeUrlBad) return showStControl(stPanes.map((p) => p.querySelector<HTMLElement>('[aria-invalid="true"]')).find(Boolean)!);
  const s = formToSettings(S.settings, {
    hotkey: pendingHotkey, retain: retainIn.value, limit, frequent, ignored: addIgnored(draftIgnored, ignoreIn.value), skipSensitive: sensitiveIn.checked,
    moveToTop: moveTopIn.checked, launchAtLogin: autostartIn.checked, updateCheck: updCheckIn.checked, ocrEnabled: ocrOnIn.checked, ocrLanguage: ocrLanguageIn.value, ocrBackfill: ocrBackfillIn.checked, searchFileText: fileTextIn.checked,
    shotHotkey: shotKey.pending, shotDir: shotDir.pending, shotSaveCopy: shotSaveCopyIn.checked, longAutoScroll: longAutoIn.checked,
    recHotkey: recKey.pending, recDir: recDir.pending, recSystemAudio: recSystemAudioIn.checked, recMicrophone: recMicIn.checked, recCopy: recCopyIn.checked,
    recQuality: recQualityIn.value, recFps: recFpsIn.value, panelStyle: draftStyle, lineHotkey: lineKey.pending,
    beltEnabled: beltOnIn.checked, beltAuto: beltAutoIn.value === 'auto', beltHotkey: beltKey.pending, beltBackHotkey: beltBackKey.pending,
    mixerEnabled: mixerOnIn.checked, mixerHotkey: mixerKey.pending, mixerRecipes: draftRecipes,
    healthEnabled: healthOnIn.checked, healthRest: healthRestIn.checked, healthRestMin: healthRestMinIn.value, healthAwayMin: healthAwayMinIn.value,
    healthWater: healthWaterIn.checked, healthWaterMin: healthWaterMinIn.value, healthLingerMin: healthLingerMinIn.value, ...draftHealth,
  });
  // 翻译字段和晾衣绳的样式、开关、位置不经 SettingsForm；末尾的 / 由后端去掉。engine 没动过就原样写回（可能是空串）
  Object.assign(s, {
    translateEngine: trSave(), translateBaseUrl: trBaseIn.value.trim(), translateApiKey: trKeyIn.value, translateModel: trModelIn.value.trim(), ...trFields(),
    translateHotkey: trKey.pending, pinsHotkey: pinsKey.pending, restorePins: restorePinsIn.checked, lineStyle: draftLineStyle, lineEnabled: draftLineEnabled, lineSide: draftLineSide, linePinned: draftLinePinned,
    lineAppear: draftPace.lineAppear, lineLeave: draftPace.lineLeave,
    memeEnabled: memeOnIn.checked, memeHotkey: memeKey.pending, memeImageProvider: memeProvider, memeImageFormat: memeFormat,
    memeImageBaseUrl: memeUrlIn.value.trim(), memeImageApiKey: memeKeyIn.value, memeImageModel: memeModelIn.value.trim(),
    editEnabled: editOnIn.checked, editHotkey: editKey.pending, editMode: draftEditMode,
    snippetHotkey: snippetKey.pending, autoExpand: autoExpandIn.checked,
  });
  saving = true;
  try {
    // 设置开着时试用可能到期：保存前再取一次 Pro 状态，到期了锁住选择器，样式不改，其余照常保存
    let styleKept = false;
    if (!isFreeMas && S.line.available) {
      if (isStore) await storePanel?.refresh();
      else S.line.pro = await proStatus().catch(() => S.line.pro);
      paintProStatus();
      const old = S.settings.lineStyle;
      if (lineLocked() && (Object.keys(old) as (keyof LineStyle)[]).some((k) => s.lineStyle[k] !== old[k])) {
        s.lineStyle = draftLineStyle = S.settings.lineStyle;
        styleKept = true;
      }
      stylePicker?.set(draftLineStyle, lineLocked());
    }
    // 新的保留时长 / 条数上限会立即清理记录：先告诉用户删几条（设计 §5.5）
    if (s.retentionDays !== S.settings.retentionDays || s.maxRecords !== S.settings.maxRecords) {
      const n = await prunePreview(s.retentionDays, s.maxRecords);
      if (n > 0 && !(await confirm({ title: '保存设置', body: formatCount('willDelete', n), ok: '删除并保存' }))) return;
    }
    if (isMas) {
      s.pinyinMode = pinyinIn.value as Settings['pinyinMode'];
      s.searchMatchCase = matchCaseIn.checked;
      s.searchFoldAccents = foldAccentsIn.checked;
      s.expansionMatchCase = !ignoreCaseIn.checked;
      s.snippetDateFormat = systemDateIn.checked ? 'system' : 'iso';
      const conflicts = s.expansionMatchCase ? [] : expansionConflicts(snipOthers());
      if (conflicts.length) {
        showStControl(ignoreCaseIn);
        toast('关键词冲突，请修改后再保存' + ' · ' + conflicts.join(', '));
        return;
      }
    }
    await saveSettings(s);
    // 表情包制作的开关也改分类栏：关掉时“表情包”分类和搜索里的表情包都不出现；改字的开关改行上的按钮
    const favChanged = s.frequentMinUses !== S.settings.frequentMinUses || s.memeEnabled !== S.settings.memeEnabled || s.editEnabled !== S.settings.editEnabled;
    const styleChanged = s.panelStyle !== S.settings.panelStyle;
    acceptSettings(s);
    refreshEngines();
    if (snipDlg.open) syncSnipKw();
    // 常用阈值只在前端用：立即按新阈值重算分类计数、列表与预览标签
    if (favChanged) {
      renderTabs(true);
      // 先重绘频谱（常用分类下的变暗随阈值变），再 renderList，同 setFilter
      renderSpectrum();
      renderList();
    }
    // 片段快捷键是连按两下修饰键、却没有辅助功能权限：照样保存，提示授权后生效（M25 规则 13）
    const needPerm = isDoubleTap(s.snippetHotkey) && !(await accessibilityGranted().catch(() => true));
    closeSettings();
    if (styleChanged) applyStyle(s.panelStyle);
    if (needPerm) toast(`设置已保存；${doublePermText()}`, { action: { label: '前往授权', run: () => void requestAccessibility().catch((e: AppError) => toast(e.message)) } });
    else toast(styleKept ? (isStore ? '设置已保存，晾衣绳样式需解锁 Pro 才能更改' : '设置已保存；试用已结束，晾衣绳样式没有改') : '设置已保存');
  } catch (e) {
    const err = e as AppError;
    // 快捷键被占用或校验不过（与唤起相同等）写在对应录制框下方；先聚焦再写错误：focus 处理器会改帮助文字
    const at = errorControl(err.kind, err.reason);
    if (at === 'hotkey') {
      showStControl(hotkeyIn);
      setHotkeyHelp(err.message, true);
    } else if (at) {
      const f = { shotHotkey: shotKey, recHotkey: recKey, trHotkey: trKey, pinsHotkey: pinsKey, lineHotkey: lineKey, beltHotkey: beltKey, beltBackHotkey: beltBackKey, mixerHotkey: mixerKey, memeHotkey: memeKey, editHotkey: editKey, snippetHotkey: snippetKey }[at];
      showStControl(f.input);
      f.setHelp(err.message, true);
    } else toast(err.message);
  } finally {
    saving = false;
  }
}
$('#settingsBtn').addEventListener('click', openSettings);

// —— 片段对话框（M25 规则 5） ——
// 存为片段、编辑、新建共用一个对话框，与设置对话框同一套弹入 / 150ms 收起；Esc、点遮罩、取消都关闭且不保存。
// 从设置里新建时叠在设置上方，设置不关闭，结果写进设置“片段”一行的说明（提示条被对话框盖住）
type SnipMode = 'save' | 'edit' | 'new';
const snipDlg = $<HTMLDialogElement>('#snippet'), snipNameIn = $<HTMLInputElement>('#snipName'), snipTextIn = $<HTMLTextAreaElement>('#snipText');
const snipNameErr = $('#snipNameErr'), snipTextErr = $('#snipTextErr'), snipTextField = $('#snipTextField'), snipNote = $('#snipNote');
const snipKwIn = $<HTMLInputElement>('#snipKw'), snipKwErr = $('#snipKwErr'), snipKwHelp = $('#snipKwHelp');
const snipAutoIn = $<HTMLInputElement>('#snipAuto'), snipAutoNote = $('#snipAutoNote'), snipAutoRow = $('#snipAutoRow');
const snipNoteText = () => '搜索名字或关键词就能粘贴出对应的内容；改名、改内容与删除在面板的“片段”分类里';
// text：打开时的内容，提交时没改就不发（改内容会重新识别类型并清掉链接标题）
let snipFor: { mode: SnipMode; id: number | null; text: string } = { mode: 'new', id: null, text: '' };
let snipReturn: HTMLElement | null = null, snipTimer = 0, snipSaving = false, snipOverSettings = false;
function snipErr(el: HTMLInputElement | HTMLTextAreaElement, err: HTMLElement, msg: string) {
  if (msg) err.textContent = msg;
  err.hidden = !msg;
  el.setAttribute('aria-invalid', String(!!msg));
}
// 别的片段的关键词：校验重名、互为开头（后端提交时再校验一遍）
const snipOthers = () => [...S.records.values()].filter((r) => isSnip(r) && !S.removing.has(r.id)).map((r) => ({ id: r.id, name: r.title, kw: r.snippetKeyword, auto: r.snippetAuto }));
// 关键词边打边校验；没填或有错时勾不了“允许自动展开”，旁边的说明随状态变（M25 规则 12、14）
function syncSnipKw() {
  const me = snipFor.mode === 'edit' ? snipFor.id : null, others = snipOthers(), v = snipKwIn.value;
  const err = keywordError(v, others, me);
  snipErr(snipKwIn, snipKwErr, err);
  snipKwHelp.hidden = !!err;
  // 设置里的总开关没开时勾不了（已勾的照样保存，打开总开关后生效），免得以为勾上就能用（M25 规则 5、14）
  snipAutoIn.disabled = !v.trim() || !!err || !S.settings.autoExpand;
  const clash = snipAutoIn.checked && !err ? prefixClash(v, others, me) : null;
  // 从设置里新建时设置就开在下面，不再给“去打开”
  const note = autoNote(v, err, clash, S.settings.autoExpand, !snipOverSettings);
  snipAutoNote.className = note.warn ? 'warn2' : '';
  snipAutoNote.innerHTML = note.html;
}
// via：从哪儿打开的，只记日志（排查“片段消失”）
async function openSnippet(mode: SnipMode, id?: number, via = '?') {
  if (snipDlg.classList.contains('is-shown')) return;
  const r = id === undefined ? undefined : S.records.get(id);
  if (mode !== 'new' && (!r || S.removing.has(r.id) || isMeme(r) || isSnip(r) !== (mode === 'edit'))) return;
  // 文字内容、文件名与尺寸来自详情：没缓存时先取（本地调用，几毫秒），回来时已隐藏或对话框已开就作罢
  let d: RecordDetail | null = null;
  if (r) {
    try {
      d = details.get(r.id) ?? (await getRecord(r.id));
    } catch (e) {
      return toast((e as AppError).message);
    }
    if (!d || !S.shown || snipDlg.classList.contains('is-shown')) return;
  }
  // 图片、视频、文件只能改名字：显示缩略图加文件名
  const fixed = !!r && (r.kind === 'image' || r.kind === 'video' || r.kind === 'file');
  $('#snip-title').textContent = mode === 'edit' ? '编辑片段' : mode === 'new' ? '新建片段' : '存为片段';
  $('#snipSubmit').textContent = mode === 'edit' ? '保存修改' : '保存片段';
  snipTextField.hidden = fixed;
  $('#snipFixedField').hidden = !fixed;
  if (r && d && fixed) {
    // 截图等位图没有文件名：历史记录用标题，片段的标题是名字，用类型名代替
    const label = [d.files[0]?.name ?? (isSnip(r) ? LABEL[r.kind] : r.title), d.image?.w ? `${d.image.w} × ${d.image.h}` : ''].filter(Boolean).join(' · ');
    $('#snipFixed').innerHTML = (r.kind !== 'file' && r.thumb ? `<img src="${esc(r.thumb)}" alt="">` : svg(r.kind)) + esc(label);
  }
  // 名字预填并全选：存为片段取记录标题前 40 个字符，编辑取当前名字，新建为空
  snipNameIn.value = !r ? '' : mode === 'edit' ? r.title : [...r.title].slice(0, 40).join('');
  const text = !fixed && d ? (d.text ?? '') : '';
  snipTextIn.value = text;
  // ponytail: 预览只取到前 200 KB 的超长文字不让改内容，免得保存时截掉后半段；要改再加整段读取
  snipTextIn.readOnly = !!d?.truncated;
  snipDlg.querySelectorAll<HTMLButtonElement>('[data-ph]').forEach((b) => (b.disabled = snipTextIn.readOnly));
  // 基准取输入框实际的值（CRLF、单独的 CR 已归一成 LF），不然没动内容也算改过，富文本会被冲成纯文本（M25 规则 5）
  snipFor = { mode, id: r?.id ?? null, text: snipTextIn.value };
  snipErr(snipNameIn, snipNameErr, '');
  snipErr(snipTextIn, snipTextErr, '');
  // 关键词：编辑取现有的，新建、存为片段为空且不勾自动展开；图片、文件片段只能设关键词，不能自动展开
  snipKwIn.value = mode === 'edit' ? (r?.snippetKeyword ?? '') : '';
  snipAutoIn.checked = mode === 'edit' && !!r?.snippetAuto;
  snipAutoRow.hidden = fixed;
  snipOverSettings = dlg.classList.contains('is-shown');
  $('#snipPhHelp').textContent = phHelp(new Date(), isMas && S.settings.snippetDateFormat === 'system');
  syncSnipKw();
  clearTimeout(snipTimer);
  if (!snipDlg.open) {
    snipReturn = document.activeElement as HTMLElement | null;
    snipDlg.showModal();
  }
  syncDialogOpen();
  void snipDlg.offsetWidth;
  snipDlg.classList.add('is-shown');
  snipNameIn.focus();
  snipNameIn.select();
  void info(`片段对话框 打开 mode=${mode} id=${r?.id ?? '-'} via=${via}`);
}
function closeSnippet() {
  snipDlg.classList.remove('is-shown');
  clearTimeout(snipTimer);
  snipTimer = window.setTimeout(() => snipDlg.close(), reduced.matches ? 0 : 150);
}
snipDlg.addEventListener('close', () => {
  snipDlg.classList.remove('is-shown');
  if (S.shown && snipReturn?.isConnected) snipReturn.focus({ preventScroll: true });
  snipReturn = null;
});
snipDlg.addEventListener('cancel', (e) => {
  e.preventDefault();
  if (!justComposed()) closeSnippet();
});
let snipDownOnBackdrop = false;
snipDlg.addEventListener('pointerdown', (e) => (snipDownOnBackdrop = e.target === snipDlg));
snipDlg.addEventListener('click', (e) => {
  if ((e.target as Element).closest('[data-close]') || (e.target === snipDlg && snipDownOnBackdrop)) closeSnippet();
});
// 改正后行内错误随即消失（只清不报，报错仍在提交时）
for (const [el, err] of [[snipNameIn, snipNameErr], [snipTextIn, snipTextErr]] as const)
  el.addEventListener('input', () => {
    if (!err.hidden && el.value.trim()) snipErr(el, err, '');
  });
// 输入法组字时不校验，组完再算（同搜索框）
snipKwIn.addEventListener('input', (e) => (e as InputEvent).isComposing || syncSnipKw());
snipKwIn.addEventListener('compositionend', syncSnipKw);
snipAutoIn.addEventListener('change', syncSnipKw);
// 占位符按钮：不抢内容框的焦点，点一下插到光标处（替换选中的字）（M25 规则 15）
snipDlg.addEventListener('mousedown', (e) => {
  if ((e.target as Element).closest('[data-ph]')) e.preventDefault();
});
snipDlg.addEventListener('click', (e) => {
  const t = e.target as Element, ph = t.closest<HTMLElement>('[data-ph]')?.dataset.ph;
  if (ph) {
    const r = insertAt(snipTextIn.value, snipTextIn.selectionStart, snipTextIn.selectionEnd, ph);
    snipTextIn.value = r.text;
    snipTextIn.focus();
    snipTextIn.setSelectionRange(r.caret, r.caret);
    snipTextIn.dispatchEvent(new Event('input'));
  }
  // “去打开”：设置叠在对话框上方并切到“片段”标签，保存后回来说明随之更新
  if (t.closest('[data-go]')) openSettingsAt('st-tab-snippets');
});
$('#snipForm').addEventListener('submit', (e) => {
  e.preventDefault();
  void submitSnippet();
});
async function submitSnippet() {
  if (snipSaving) return;
  const name = snipNameIn.value.trim(), text = snipTextIn.value, textual = !snipTextField.hidden;
  const nameMsg = name ? '' : '请填写名字', textMsg = textual && !text.trim() ? '请填写内容' : '';
  snipErr(snipNameIn, snipNameErr, nameMsg);
  snipErr(snipTextIn, snipTextErr, textMsg);
  syncSnipKw();
  const kwBad = !snipKwErr.hidden;
  if (nameMsg || kwBad || textMsg) return (nameMsg ? snipNameIn : kwBad ? snipKwIn : snipTextIn).focus();
  const keyword = snipKwIn.value.trim() || null, auto = !!keyword && textual && snipAutoIn.checked;
  const { mode, id } = snipFor, changed = textual ? snippetTextChange(text, snipFor.text, snipTextIn.readOnly) : null;
  snipSaving = true;
  try {
    if (mode === 'new') await createSnippet(name, text, keyword, auto);
    else if (mode === 'edit') await updateSnippet(id!, name, changed, keyword, auto);
    else {
      // 存为片段复制原记录；内容改过再改一次
      const nid = await saveSnippet(id!, name, keyword, auto);
      // 片段已建好：对话框改为编辑这一条，改内容失败后重试不会再建一条
      snipFor = { mode: 'edit', id: nid, text: snipFor.text };
      $('#snip-title').textContent = '编辑片段';
      $('#snipSubmit').textContent = '保存修改';
      if (changed !== null) {
        try {
          await updateSnippet(nid, name, changed, keyword, auto);
        } catch (e) {
          const err = e as AppError;
          snipErr(snipTextIn, snipTextErr, `片段已存好，但内容没有改成：${err.message}`);
          snipTextIn.focus();
          return;
        }
      }
    }
  } catch (e) {
    // 后端再校验一遍：写在对应控件下方，其余错误走提示条。由后端标识具体字段，避免从翻译后的文案猜测
    const err = e as AppError, m = err.message;
    const at = err.reason;
    if (at === 'auto') {
      snipAutoNote.className = 'err';
      snipAutoNote.textContent = m;
      snipAutoIn.focus();
    } else if (at === 'kw') {
      snipErr(snipKwIn, snipKwErr, m);
      snipKwHelp.hidden = true;
      snipKwIn.focus();
    } else if (at) {
      if (at === 'name') snipErr(snipNameIn, snipNameErr, m);
      else snipErr(snipTextIn, snipTextErr, m);
      (at === 'name' ? snipNameIn : snipTextIn).focus();
    } else toast(m);
    return;
  } finally {
    snipSaving = false;
  }
  closeSnippet();
  if (dlg.open) snipNote.textContent = `已新建片段“${name}”，在面板的“片段”分类里`;
  else {
    const find = keyword ? `搜索名字或关键词 ${keyword} 就能找到` : '搜索这个名字就能找到';
    toast(mode === 'edit' ? '片段已更新' : `${mode === 'new' ? '已新建' : '已存为'}片段“${name}”，${find}`, { icon: 'snip' });
  }
}
$('#stNewSnip').addEventListener('click', () => void openSnippet('new', undefined, 'settings'));
// 片段备份（M25 规则 11）：系统的保存 / 打开窗口会抢走面板的焦点，期间失焦不隐藏（同选文件夹）；结果写在这一行里
const snipIoNote = $('#snipIoNote'), snipExportBtn = $<HTMLButtonElement>('#snipExportBtn');
const snipIoNoteText = () => '导出成一个文件，换电脑或重装后导入；也能导入 Alfred 的片段';
function snipIo(run: () => Promise<string | null>) {
  picking = true;
  syncDialogOpen();
  run().then((msg) => msg && (snipIoNote.textContent = msg), (err: AppError) => (snipIoNote.textContent = `${err.message ?? String(err)}`)).finally(() => {
    picking = false;
    syncDialogOpen();
  });
}
snipExportBtn.addEventListener('click', () => snipIo(async () => {
  const path = await pickSavePath(snippetExportName(new Date()));
  if (!path) return null;
  const r = await exportSnippets(path);
  return exportNote(r, path.split(/[\\/]/).pop() ?? path);
}));
$('#snipImportBtn').addEventListener('click', () => snipIo(async () => {
  const path = await pickJsonFile();
  if (!path) return null;
  const res = await importSnippets(path);
  if (res.imported) snipExportBtn.disabled = false;
  return importNote(res);
}));

// 从 Alfred 导入（M25 规则 16）：叠在设置上方。本机找到 Alfred 就列分组（默认全勾），找不到（Windows 一律）让用户选 .alfredsnippets；
// 选错文件留在“没找到”的样子并写明原因。完成后列出被清空关键词的片段，同一句写进“片段备份”的说明
const alDlg = $<HTMLDialogElement>('#alfred'), alBody = $('#alBody'), alFoot = $('#alFoot'), alfredBtn = $<HTMLButtonElement>('#alfredBtn');
// alGen：每次打开加一，打开前发起的导入回来时不再动新的对话框
let alScan: AlfredScan | null = null, alOff = new Set<string>(), alBusy = false, alScanning = false, alTimer = 0, alGen = 0;
const alSel = () => alScan?.groups.filter((g) => !alOff.has(g.name)) ?? [];
// 只重画页脚：勾选分组、导入开始与结束时不重放正文的弹入动画
function paintAlfredFoot() {
  const sel = alSel(), off = alBusy ? ' disabled' : '';
  alFoot.innerHTML = alScan
    ? `<span class="al-sum">已选 ${sel.length} 个分组</span><button class="btn" type="button" data-close>取消</button><button class="btn primary" type="button" data-a="go"${sel.length ? off : ' disabled'}>导入 ${sel.reduce((a, g) => a + g.count, 0)} 个片段</button>`
    : `<button class="btn" type="button" data-close>取消</button><button class="btn primary" type="button" data-a="file"${off}>选择 .alfredsnippets 文件…</button>`;
}
function paintAlfred() {
  if (alScan) {
    const fix = (p: string, s: string) => (p || s ? `${p ? `前缀 <code>${esc(p)}</code>` : ''}${s ? ` 后缀 <code>${esc(s)}</code>` : ''}` : '关键词原样');
    const auto = (n: number, a: number) => (a ? `${a === n ? '都' : `${a} 个`}允许自动展开` : '都不自动展开');
    // 举例用列表里第一个有前缀或后缀的分组；都没有就不举例
    const ex = alScan.groups.find((g) => g.prefix || g.suffix);
    const exS = ex ? `：“${esc(ex.name)}”里的关键词${[ex.prefix && `前面加 ${esc(ex.prefix)}`, ex.suffix && `后面加 ${esc(ex.suffix)}`].filter(Boolean).join('、')}` : '';
    alBody.innerHTML = `<div class="field" style="--i:0"><p class="help" style="color:var(--muted)">在这台电脑上找到了 Alfred 的片段，勾选要导入的分组：</p><p class="al-path">${esc(alScan.path.replace(/^\/Users\/[^/]+(?=\/)/, '~'))}</p></div>
      <div class="al-groups" role="group" aria-label="Alfred 片段分组" style="--i:1">${alScan.groups.map((g) => `<label class="al-g"><span class="ck"><input type="checkbox" data-g="${esc(g.name)}"${alOff.has(g.name) ? '' : ' checked'}></span><span><b>${esc(g.name)}</b><small>${g.count} 个片段 · ${auto(g.count, g.autoCount)}</small></span><span class="al-fix">${fix(g.prefix, g.suffix)}</span></label>`).join('')}</div>
      <p class="help" style="--i:2">关键词按“前缀 + 关键词 + 后缀”拼起来${exS}；分组名不保留。是否允许自动展开照 Alfred 里的设置。名字和内容都和已有片段一样的跳过；关键词重名的，先来的保留，后面的清空关键词照常导入。</p>`;
  } else {
    alBody.innerHTML = `<div class="al-none" style="--i:0"><div class="ring">${svg('file')}</div><p>没有在这台电脑上找到 Alfred 的片段</p></div>
      <p class="help" style="--i:1">可以在装了 Alfred 的电脑上导出：Alfred 设置 → Features → Snippets，右键一个分组导出成 .alfredsnippets 文件，再在这里选它。</p>`;
  }
  paintAlfredFoot();
}
function paintAlfredDone(r: ImportReport, file?: string) {
  alFoot.innerHTML = '<button class="btn primary" type="button" data-close>完成</button>';
  alFoot.querySelector('button')!.focus();
  // 一个也没导入（都已经有了）：不用成功的绿勾
  if (!r.imported) {
    alBody.innerHTML = `<div class="al-none" style="--i:0"><div class="ring">${svg('inbox')}</div><p>${esc(alfredNote(r, file))}</p></div>`;
    return;
  }
  const head = alfredHead(r, file), tail = alfredNote(r, file).slice(head.length + 1);
  alBody.innerHTML = `<div class="al-done" style="--i:0"><span class="okc">${svg('check')}</span><div><b>${esc(head)}</b>${tail ? `<small>${esc(tail)}</small>` : ''}</div></div>`
    + (r.cleared.length ? `<div class="field" style="--i:1"><span class="lbl">清空了关键词的片段</span><ul class="al-list">${r.cleared.map((n) => `<li>${esc(n)}</li>`).join('')}</ul><p class="help">在面板的“片段”分类里编辑它们，换个关键词</p></div>` : '');
}
alfredBtn.addEventListener('click', async () => {
  if (alScanning || alDlg.open) return;
  alScanning = true;
  alScan = await alfredScan().catch((e: AppError) => (void info(`读取本机 Alfred 失败 kind=${e.kind}`), null));
  alScanning = false;
  alGen += 1;
  alBusy = picking = false;
  alOff = new Set();
  paintAlfred();
  clearTimeout(alTimer);
  if (!alDlg.open) alDlg.showModal();
  syncDialogOpen();
  void alDlg.offsetWidth;
  alDlg.classList.add('is-shown');
  alFoot.querySelector<HTMLButtonElement>('.primary:not(:disabled)')?.focus();
});
function closeAlfred() {
  alDlg.classList.remove('is-shown');
  clearTimeout(alTimer);
  alTimer = window.setTimeout(() => alDlg.close(), reduced.matches ? 0 : 150);
}
alDlg.addEventListener('close', () => {
  alDlg.classList.remove('is-shown');
  if (S.shown && alfredBtn.isConnected) alfredBtn.focus({ preventScroll: true });
});
alDlg.addEventListener('cancel', (e) => {
  e.preventDefault();
  closeAlfred();
});
let alDownOnBackdrop = false;
alDlg.addEventListener('pointerdown', (e) => (alDownOnBackdrop = e.target === alDlg));
alBody.addEventListener('change', (e) => {
  const g = (e.target as HTMLInputElement).dataset.g;
  if (g === undefined) return;
  if ((e.target as HTMLInputElement).checked) alOff.delete(g);
  else alOff.add(g);
  paintAlfredFoot();
});
// 导入勾选的本机分组，或选一个文件导入；选文件、导入期间失焦不隐藏（picking）。失败（如选错文件）留在原状态，正文末尾写明原因
async function runAlfred(file: boolean) {
  const gen = alGen, live = () => gen === alGen;
  alBusy = true;
  paintAlfredFoot();
  alBody.querySelector('.err')?.remove();
  picking = true;
  syncDialogOpen();
  let done = false;
  try {
    const path = file ? await pickAlfredFile() : null;
    if (live() && (!file || path)) {
      const r = await alfredImport(alSel().map((g) => g.name), path);
      const name = path ? (path.split(/[\\/]/).pop() ?? path) : undefined;
      snipIoNote.textContent = alfredNote(r, name);
      if (r.imported) snipExportBtn.disabled = false;
      done = true;
      if (live() && alDlg.open) paintAlfredDone(r, name);
    }
  } catch (e) {
    if (!live()) return;
    const p = document.createElement('p');
    p.className = 'err';
    p.textContent = `导入失败：${(e as AppError).message ?? String(e)}`;
    alBody.append(p);
  } finally {
    if (live()) {
      alBusy = false;
      picking = false;
      syncDialogOpen();
    }
  }
  if (!done && live() && alDlg.open) {
    paintAlfredFoot();
    alFoot.querySelector<HTMLButtonElement>('.primary:not(:disabled)')?.focus();
  }
}
alDlg.addEventListener('click', (e) => {
  const t = e.target as Element, a = t.closest<HTMLElement>('[data-a]')?.dataset.a;
  if (a) void runAlfred(a === 'file');
  else if (t.closest('[data-close]') || (t === alDlg && alDownOnBackdrop)) closeAlfred();
});

// —— 首次启动引导（M18） ——
// 与设置对话框同一套弹入 / 150ms 收起。每步一个 .dlg-body，切步时新显示的那个重放 rowIn。
// 关闭按钮、Esc、“完成”都算结束（不再显示）；点遮罩不关，免得首次使用误点丢掉引导；
// 面板隐藏时直接 close 不算结束，下次唤起从当前步继续
const obDlg = $<HTMLDialogElement>('#onboard'), obNext = $<HTMLButtonElement>('#obNext'), obSkip = $<HTMLButtonElement>('#obSkip');
const obDots = $('#obDots'), obAuto = $<HTMLInputElement>('#obAutostart');
let obSteps: Step[] = [], obStep: Step | null = null, obOk = false, obPoll = 0, obTimer = 0, obReturn: HTMLElement | null = null;
if (isMas) {
  const hint = $('#obLanguage');
  hint.hidden = false;
  hint.textContent = languageHint(true);
  bindLocale(() => { hint.textContent = languageHint(true); });
}
const obSection = () => obDlg.querySelector<HTMLElement>(`[data-step="${obStep}"]`)!;
// 开机启动步没有成功态
function paintObOk(pop: boolean) {
  const sec = obSection(), ok = sec.querySelector<HTMLElement>('[data-ok]');
  if (!ok) return;
  sec.querySelector<HTMLElement>('[data-try]')!.hidden = obOk;
  ok.hidden = !obOk;
  if (!pop || !obOk) return;
  fx(ok, [{ opacity: 0 }, { opacity: 1 }], { duration: 200, easing: 'ease-out' });
  fx(ok.querySelector('.ic'), [{ transform: 'scale(.3)' }, { transform: 'scale(1)' }], { duration: 420, easing: EASE_SPRING });
}
function obSucceed() {
  if (obOk) return;
  obOk = true;
  clearInterval(obPoll);
  void paintVerb();
  paintObOk(true);
  obNext.disabled = false;
  obNext.focus();
}
async function pollAx() {
  if (await accessibilityGranted().catch(() => false)) {
    if (obStep === 'accessibility' && obDlg.open) obSucceed();
  }
}
function paintOb() {
  const step = obStep!, last = nextStep(obSteps, step) === null;
  obDlg.querySelectorAll<HTMLElement>('[data-step]').forEach((el) => (el.hidden = el.dataset.step !== step));
  obDots.querySelectorAll('i').forEach((d, i) => d.classList.toggle('on', obSteps[i] === step));
  obDots.setAttribute('aria-label', `第 ${obSteps.indexOf(step) + 1} 步，共 ${obSteps.length} 步`);
  obNext.textContent = step === 'privacy' ? '同意并继续' : last ? '完成' : '下一步';
  obNext.disabled = step !== 'privacy' && !last && !obOk;
  obSkip.hidden = last;
  obSkip.textContent = step === 'privacy' ? '不同意并退出' : step === 'hotkey' ? '跳过这一步' : '跳过';
  paintObOk(false);
  clearInterval(obPoll);
  if (step === 'accessibility' && !obOk) {
    void pollAx();
    obPoll = window.setInterval(() => void pollAx(), 1000);
  }
  // 热键步没有可用的按钮：聚焦对话框本身，免得 Enter 落到关闭按钮上结束引导
  (step === 'accessibility' && !obOk ? $('#obGrant') : obNext.disabled ? obDlg : obNext).focus();
}
function startOnboarding() {
  obSteps = onboardSteps(S.platform.os, isMas);
  obStep = obSteps[0];
  obOk = false;
  obDots.innerHTML = obSteps.map(() => '<i></i>').join('');
  $('#obKey').textContent = hotkeyLabel(S.settings.hotkey, S.platform.os, keycaps);
  obAuto.checked = !isMas && S.settings.launchAtLogin;
}
function openOnboard() {
  if (!obStep || obDlg.classList.contains('is-shown')) return;
  clearTimeout(obTimer);
  if (!obDlg.open) {
    obReturn = document.activeElement as HTMLElement | null;
    obDlg.showModal();
  }
  void obDlg.offsetWidth;
  obDlg.classList.add('is-shown');
  paintOb();
}
function obAdvance(skip: boolean) {
  // 结束后的 150ms 收起途中还能点到按钮
  if (!obStep) return;
  if (obStep === 'privacy' && skip) return void finishOnboard();
  const n = nextStep(obSteps, obStep);
  if (!n) return void finishOnboard();
  if (obStep !== 'privacy' && !skip && !obOk) return;
  obStep = n;
  obOk = false;
  paintOb();
}
async function finishOnboard() {
  if (!obStep) return;
  if (isMas) {
    const agreed = obStep !== 'privacy';
    try {
      await finishOnboarding(agreed);
    } catch (e) {
      toast((e as AppError).message);
      return;
    }
    if (!agreed) return;
  }
  obStep = null;
  clearInterval(obPoll);
  obDlg.classList.remove('is-shown');
  clearTimeout(obTimer);
  obTimer = window.setTimeout(() => obDlg.close(), reduced.matches ? 0 : 150);
  if (!isMas) {
    const s = { ...S.settings, launchAtLogin: obAuto.checked };
    try {
      await saveSettings(s);
      S.settings = s;
    } catch (e) {
      void info(`引导：保存开机启动失败 kind=${(e as AppError).kind}`);
    }
  }
  if (!isMas) await finishOnboarding().catch((e: AppError) => void info(`引导：结束引导失败 kind=${e.kind}`));
}
obDlg.addEventListener('close', () => {
  if (obDlg.open) return;
  obDlg.classList.remove('is-shown');
  clearInterval(obPoll);
  if (S.shown && obReturn?.isConnected) obReturn.focus({ preventScroll: true });
  obReturn = null;
});
obDlg.addEventListener('cancel', (e) => {
  e.preventDefault();
  void finishOnboard();
});
obDlg.addEventListener('click', (e) => {
  const t = e.target as Element;
  if (t.closest('[data-close]')) void finishOnboard();
  else if (t.closest('#obNext')) obAdvance(false);
  else if (t.closest('#obSkip')) obAdvance(true);
  else if (t.closest('#obGrant')) void requestAccessibility().catch((err: AppError) => toast(err.message));
});

// —— 面板显隐 ——
/** 唤起前选中的那一条：从表情包制作窗口返回面板时选回它（唤起会清空搜索、重置选中） */
let selBeforeShown: number | null = null;
const shown = (t0: number | null, trigger?: PanelShown['trigger']) => {
  S.shown = true;
  selBeforeShown = S.sel;
  // 授权可能在隐藏期间变化；bootstrap 之前平台未知，由 bootstrap 后那一次负责
  if (S.platform.os) void paintVerb();
  refreshEngines();
  // 淡出途中又被唤起：取消待发的隐藏
  clearTimeout(hideTimer);
  // 键盘唤起几乎即时（90 / 120ms）；托盘单击是鼠标唤起，按原型 240 / 320ms 弹性回位
  win.toggleAttribute('data-instant', trigger !== 'tray');
  win.dataset.shown = 'true';
  q.value = '';
  q.focus();
  // 片段快捷键唤起：停在“片段”分类，搜索框清空，不记成用户的分类（M25 规则 13）；
  // 别的方式唤起（含淡出途中重新唤起）回到用户记住的分类
  if (trigger === 'snippets') setFilter('snip', true, true);
  else if (fmemo.byHotkey) setFilter(fmemo.remembered, true);
  // 隐藏期间不刷新相对时间与分组，唤起时补一次。启动后第一次唤起与之后一样即时：列表在启动时已渲染好，
  // 不再播 720 ms 首次编排（原型的首次编排让列表晚 260 ms 才出现，像“先空白再加载”）
  // 空查询同步完成，runSearch 里已按当前宽度与时刻重绘频谱；这里只让光束直接落位、不滑
  runSearch('');
  paintSpectrumSel(false);
  // 排查“片段消失”：与后端每小时记的“片段 库里 N 个”对照，少了就是面板这边丢了
  if (trigger === 'snippets') void info(`片段 面板里 ${counts(S.records, favMin()).snip} 个`);
  // 引导没结束就被隐藏过：从当前步继续
  openOnboard();
  if (t0 !== null) {
    timing = true;
    requestAnimationFrame(() => void info(`唤起耗时 ${Date.now() - t0} ms`));
  }
};
// 一次隐藏可能收到两次 panel-hidden，这里只写状态，重复调用无副作用
const hidden = () => {
  S.shown = false;
  // 片段快捷键带进的“片段”不跨隐藏保留：后端隐藏时已复位标志，这里切回用户记住的分类（M25 规则 13）
  if (fmemo.byHotkey) setFilter(fmemo.remembered, true);
  S.openSet = null;
  syncTaskTimer();
  // 分割状态不跨唤起保留
  ++splitSeq;
  split = null;
  setSplitUi(false);
  // 每次唤起回到 24 小时（设计 §2 非目标）；shown() 的 runSearch('') 会重绘
  spWin = null;
  spectrum.classList.remove('smooth');
  // 概览条直接消失，不带 200ms 淡出，下次唤起不残影
  instantly(spMini, true, () => spMini.classList.remove('show'));
  win.dataset.shown = 'false';
  S.multi.clear();
  // 来源胶囊同搜索词，不跨唤起保留（M29 规则 5）
  S.app = S.sug = null;
  sugKey = '';
  paintApp();
  // 跨隐藏不复用详情（例如文件是否还在）
  bodyFor = null;
  details.clear();
  pbody.querySelectorAll('video').forEach((v) => v.pause());
  pbody.innerHTML = '';
  setPeek(false);
  closeMenu(false);
  // 对话框不播收起动画，直接关（各自的 close 事件里交还焦点、结算确认框并同步后端的对话框标志）
  document.querySelectorAll<HTMLDialogElement>('dialog[open]').forEach((d) => d.close());
  (document.activeElement as HTMLElement | null)?.blur();
};

// 键盘在 bootstrap 之前接线：读取失败的错误页也能按 Esc 收起
// 前端发起的隐藏先播 160ms 淡出；失焦隐藏由后端直接做，没有淡出。
// macOS 系统材质的底板不归网页画：内容只位移（data-native-fade），立即调 hide_panel，后端在 160ms 内把整个窗口 alpha 淡到 0；
// 唤起时后端同样把 alpha 从 0 淡入（90ms，托盘 240ms）
let hideTimer = 0;
const nativeFade = () => S.platform.os === 'macos' && S.platform.material === 'glass';
const hide = () => {
  win.dataset.shown = 'false';
  clearTimeout(hideTimer);
  const animate = !reduced.matches;
  hideTimer = window.setTimeout(() => void hidePanel(animate).catch((err: AppError) => {
    win.dataset.shown = 'true';
    toast(err.message);
  }), animate && !nativeFade() ? 160 : 0);
};

// —— 键盘 ——
// Windows 的 WebView2 另有浏览器快捷键：拦下刷新（F5、Ctrl+R）、查找栏（Ctrl+F、F3、Ctrl+G）、打印（Ctrl+P）和光标浏览（F7）。
// 只拦浏览器的默认动作，面板自己的 Ctrl+P（贴图）、Ctrl+G（改字）照常收到
if (navigator.userAgent.includes('Windows')) {
  addEventListener('keydown', (e) => {
    if (['F3', 'F5', 'F7'].includes(e.key) || (e.ctrlKey && !e.altKey && ['KeyR', 'KeyF', 'KeyP', 'KeyG'].includes(e.code))) e.preventDefault();
  }, true);
}
document.addEventListener('keydown', (e) => {
  // 搜索框里用输入法选字时按 Esc / 回车只收起候选、上屏，不清空搜索、不收起面板、不粘贴
  if (composing(e)) return;
  const t = e.target as Element, inSearch = t === q;
  // 分割中：Esc 回到普通预览，Enter 粘贴切好的几张（焦点在按钮上时回车归按钮）
  if (split && !menuOpen() && !document.querySelector('dialog[open]') && !e.metaKey && !e.ctrlKey && !e.altKey && (e.key === 'Escape' || (e.key === 'Enter' && !t.closest?.('button')))) {
    e.preventDefault();
    if (e.key === 'Escape') exitSplit();
    else if (!e.repeat) splitRun(true);
    return;
  }
  // 其他输入控件（设置里的快捷键、保留时长）自己处理按键
  if (!inSearch && t.closest?.('input, textarea, select')) return;
  const selR = S.sel === null ? undefined : S.records.get(S.sel);
  const a = keyAction(
    // Mod 按平台：macOS 只认 ⌘，⌃ 单独传入只作排除；Windows 只认 Ctrl，Win 键不参与
    // Windows 上 AltGr（德语等键盘打 { [ ] } 用）报成 Ctrl+Alt，不能当 Ctrl：Ctrl+数字会贴第 N 条
    { key: e.key, code: e.code, mod: S.platform.os === 'macos' ? e.metaKey : e.ctrlKey && !e.getModifierState('AltGraph'), ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, repeat: e.repeat },
    {
      inSearch,
      onControl: !inSearch && !!t.closest?.('button, a, video, summary'),
      searchHasText: !!q.value,
      menuOpen: menuOpen(),
      hasSel: S.sel !== null,
      canUndo: canUndo(S.undo, Date.now()),
      dialogOpen: !!document.querySelector('dialog[open]'),
      selIsSnip: S.sel !== null && S.records.get(S.sel)?.snippetBody != null,
      inSnip: S.filter === 'snip',
      multi: S.multi.size,
      selTranslatable: !!selR && translatable(selR),
      selPlain: !!selR && plainable(selR),
      app: S.app !== null,
      sug: freshSug(S.sug, q.value) !== null,
      compact: S.settings.panelStyle === 'compact',
      peek: win.dataset.peek === 'true',
      filtered: S.filter !== 'all',
      meme: memeOn(),
      inMeme: memeGrid(),
      selIsMeme: !!selR && isMeme(selR),
      edit: editOn(),
      selEditable: !!selR && !isLib(selR) && (selR.kind === 'image' || selR.kind === 'file'),
    },
  );
  if (!a) return;
  // 让这个字符照常输入到搜索框
  if (a.t === 'focusSearch') return q.focus();
  // 动作键（回车、方向、删除…）前先把节流中的输入查出去，和未节流时一样只剩 IPC 往返的时间差
  typedSearch.flush();
  e.preventDefault();
  const sel = S.sel;
  switch (a.t) {
    case 'menuClose': return closeMenu(true);
    case 'menuMove': return moveMenuFocus(a.d);
    case 'move': return move(a.d, a.instant);
    case 'copy': return S.multi.size >= 2 ? pasteSelection() : void (sel !== null && copyRecord(sel));
    case 'copyPlain': return void (sel !== null && copyRecord(sel, true));
    case 'copyIndex': {
      // 多选时复制不可用（M25 规则 6）
      const r = S.multi.size >= 2 ? undefined : vis()[a.i];
      if (r && !S.removing.has(r.id)) {
        select(r.id, { pan: 'instant' });
        copyRecord(r.id);
      }
      return;
    }
    case 'pin': return void (sel !== null && togglePin(sel, false));
    case 'pinScreen': return void (sel !== null && pinScreen(sel));
    case 'filter': return setFilter(cycleFilter(S.filter, a.d, memeTab()), true);
    case 'undo': return undo();
    case 'delete': return remove(S.multi.size >= 2 ? [...S.multi] : sel !== null ? [sel] : []);
    case 'clearSearch':
      q.value = '';
      return runSearch('');
    case 'hide': return hide();
    case 'settings': return openSettings();
    // 片段（M25 规则 5、6）
    case 'saveSnippet': return void (sel !== null && openSnippet('save', sel, 'key'));
    case 'editSnippet': return void (sel !== null && openSnippet('edit', sel, 'key'));
    case 'makeMeme': return makeMeme(sel);
    case 'editMeme': return void (sel !== null && editMeme(sel));
    case 'editText': return void (sel !== null && editText(sel));
    case 'editNone': return toast('这条改不了字');
    case 'cell': return memeStep(a.d > 0 ? 'ArrowRight' : 'ArrowLeft');
    case 'newSnippet': return void openSnippet('new', undefined, 'key');
    case 'translate': return void (sel !== null && doTranslate(sel));
    // 精简模式（M27 规则 7–9）
    case 'peek': return setPeek(win.dataset.peek !== 'true');
    case 'peekClose': return setPeek(false);
    case 'peekTranslate':
      setPeek(true);
      return void (sel !== null && doTranslate(sel));
    case 'clearFilter': return setFilter('all', true);
    // 来源筛选（M29 规则 2、5）
    case 'acceptSug': {
      const sug = freshSug(S.sug, q.value);
      return void (sug && setApp(sug.app, true));
    }
    case 'clearApp': return setApp(null, false);
    case 'selectAll': {
      S.multi = new Set(vis().filter((r) => !S.removing.has(r.id)).map((r) => r.id));
      return setMulti();
    }
    case 'extend': return move(a.d, e.repeat, true);
    case 'clearMulti':
      S.multi.clear();
      return setMulti();
    case 'menu': {
      // ponytail: 选中行滚出视口未渲染时不弹菜单；键盘移动总会把选中行滚回视口
      const r = rowEl(sel)?.getBoundingClientRect();
      if (r && sel !== null) openMenu(sel, r.left + 48, r.bottom, true);
      return;
    }
  }
});

await attachConsole();
// 先订阅再 bootstrap，避免两者之间的事件丢失
await onPanelShown(({ t0, trigger }) => shown(t0, trigger));
await onPanelHidden(hidden);
await onPanelHideRequested(hide);
await onRecordAdded((s) => {
  handlers.added(s);
  if (dlg.open) paintAutoHelp();
});
await onRecordUpdated((s) => {
  handlers.updated(s);
  if (dlg.open) paintAutoHelp();
});
await onRecordsRemoved((ids) => {
  handlers.removed(ids);
  if (dlg.open) paintAutoHelp();
});
// 面板翻译的增量（截图翻译的 id 为 null）；只接进行中的那条，结果先于最后一段到达时不把完成态改回翻译中
await onTranslateDelta(({ id, lang, engine, text, seq, source }) => {
  if (id === null || !acceptsDelta(trReq.get(id), seq, source, lang) || trs.get(id)?.state !== 'busy' || staleDelta(engine, trReq.get(id)?.want)) return;
  trs.set(id, trAfterDelta(trs.get(id), lang, engine, text));
  paintTr(id);
});
await onPausedChanged((p) => handlers.paused(p));
// 录屏遮罩的声音开关写回了设置（M24）：换掉手里的副本，之后保存设置或界面状态才不会把它改回去
// 搅拌机“存成配方”也走这里：设置开着时把新加的配方接到正在改的列表末尾，别的没保存的改动不动
await onSettingsChanged((s) => {
  if (dlg.open) {
    const had = (r: Recipe) => S.settings.mixerRecipes.some((x) => x.name === r.name) || draftRecipes.some((x) => x.name === r.name);
    const add = s.mixerRecipes.filter((r) => !had(r));
    if (add.length) {
      draftRecipes = [...draftRecipes, ...add];
      recipes.render();
      paintMixerSum();
    }
  }
  acceptSettings(s);
});
// 托盘“设置…”：后端已先唤起面板
if (isStore) {
  const mod = await Object.values(storeMods)[0]();
  storePanel = await mod.mountStore({ api: storeApi, current: () => S.line.pro, update: setPro, confirm });
}
// 晾衣绳“试用已结束”提示条上的“输入授权码”：载荷 pro，切到“Pro”标签
// 设置已开着也切过去，并聚焦授权码输入框
// 搅拌机 ⋯ 菜单的“编辑配方…”（mixer）、存成配方后的“改名字”（mixer:<名字>）：进 Pro → 搅拌机页，后者展开那个配方
await onOpenSettings((tab) => {
  if (tab === 'translate') return openTrSettings();
  if (!isMas && tab?.startsWith('mixer') && S.line.available) {
    openSettingsAt('st-tab-pro');
    if (!dlg.open) return;
    selectStTab(stTabs.findIndex((t) => t.id === 'st-tab-pro'), false);
    proGo('proMixerPage', tab === 'mixer' ? undefined : null);
    if (tab !== 'mixer') recipes.edit(tab.slice('mixer:'.length));
    return;
  }
  // 表情包制作、改字窗口里的“生图接口还没配好［去设置］”：打开 Pro → 表情包制作；它关着时直接到生图接口
  if (tab === 'meme' && S.line.available) {
    openSettingsAt('st-tab-pro');
    if (!dlg.open) return;
    selectStTab(stTabs.findIndex((t) => t.id === 'st-tab-pro'), false);
    return isStore || memeOnIn.checked ? proGo('proMemePage') : goImageApi();
  }
  // 托盘“改字设置…”、改字窗口里的“去设置”
  if (tab === 'edit' && S.line.edit) return goEditSettings();
  if (tab !== 'pro' || !S.line.available) return openSettings();
  openSettingsAt('st-tab-pro');
  if (isStore) {
    selectStTab(stTabs.findIndex((t) => t.id === 'st-tab-pro'), false);
    proGo('proHome', null);
    return storePanel?.focus();
  }
  showStControl(proActField.hidden ? proOffBtn : proCodeIn);
});
// 官网付款成功页用 xpaste://activate?code=… 拉起：后端已唤起面板
if (!isMas) await onProLink(activateFromLink);
// 设置对话框开着时提示条被它盖住，结果同样写进“历史记录”行内：先切到“记录”标签，
// 如同点了行内的“清空历史…”（确认框关闭后焦点回到这个按钮）
// 制作窗口里点了“存进表情包”（M33 规则 10）：后端已关掉窗口、唤起面板；切到“表情包”分类，选中刚存的
if (!isFreeMas) await onMemeReveal((id) => {
  if (!memeOn()) return;
  S.memeSrc = 'all';
  // 防御：存进表情包的成品没有套编号，这里总是收回；万一刚存的在一套里，摊开它才选得中
  S.openSet = S.records.get(id)?.meme?.set ?? null;
  setFilter('meme', true);
  renderList();
  if (S.records.has(id)) select(id, { scroll: true, instant: true });
});
// AI 任务：先订阅后端发来的整份列表，再取一次当前的；事件先到过就丢掉取回的快照（它可能更旧）。
// Pro 不可用时取不到，不显示任务格（官网演示里没有这个命令，取回空）
let tasksHeard = false;
if (!isMas) await onMemeTasks((ts) => {
  tasksHeard = true;
  setMemeTasks(ts);
});
if (!isMas) void memeTasks().then((ts) => tasksHeard || setMemeTasks(ts ?? []), () => {});
// 制作窗口关掉、后端已唤起面板：返回面板时分类不动、选回原来那一条，留了草稿提示一句；
// 贴过去没成（没有辅助功能权限等）时照面板粘贴的降级提示
if (!isFreeMas) await onMemeBack(({ draft, reason }) => {
  const id = selBeforeShown;
  // 原来选中的在收回去的一套里：摊开它才选得回
  const set = id === null ? null : (S.records.get(id)?.meme?.set ?? null);
  if (memeGrid() && set !== null && !vis().some((r) => r.id === id)) {
    S.openSet = set;
    renderList();
  }
  if (id !== null && S.records.has(id) && vis().some((r) => r.id === id)) select(id, { scroll: true, instant: true });
  if (reason) {
    const res = { result: 'copiedOnly', reason } as const;
    toast(copyToast(res, S.platform.os, null)!, {
      action: needsAccessibility(res)
        ? { label: '前往授权', run: () => void requestAccessibility().catch((e: AppError) => toast(e.message, { icon: 'copy' })) }
        : undefined,
    });
  } else if (draft) toast('刚才的改动留成了草稿，下次空白打开能接着做');
});
// 改字关着时从系统的“打开方式”进来：后端已唤起面板
if (!isFreeMas) await onTeOff(() => toast('改字没有开启', { icon: 'editText', action: { label: '去设置', run: goEditSettings } }));
await onConfirmClear(() => {
  if (dlg.open) showStControl($('#clearBtn'));
  void confirmClear().then((m) => m && dlg.open && (clearNote.textContent = m));
});
// 截图或录屏缺少屏幕录制权限：后端已唤起面板（M18 规则 4、M23 规则 2）
await onShotNeedPermission(({ pane, mode }) =>
  void confirm({
    title: mode === 'rec' ? '录屏需要屏幕录制权限' : '截图需要屏幕录制权限',
    body: `在“系统设置 › 隐私与安全性 › ${pane}”里打开 xPaste，然后退出并重新打开 xPaste。`,
    ok: '前往授权',
    cancel: '以后再说',
  }).then((ok) => ok && grantScreenCapture()),
);
// 引导中按唤起快捷键：可见时面板不隐藏，隐藏时先 panel-shown 再到这里；只在“试按快捷键”这一步算成功
// 设置对话框打开时按唤起快捷键：面板同样不隐藏；录制框有焦点就当作按下了当前快捷键（网页收不到被全局注册拦下的按键）
// 截图、录屏、翻译、贴图快捷键同理：对话框开着且面板有焦点时后端先发到这里（role = shot / rec / translate / pins），
// 焦点不在录制框里时截图、录屏照常开始，翻译照常弹卡片（M15 交互规则 4、M26 规则 18；在录制框里时写入，不翻译）
// 只认面板有焦点时的按键：失焦时后端不发到这里，这里再防一道
const hkOn = (el: Element) => document.activeElement === el && document.hasFocus();
// 功能名称在按键时读取，避免窗口切换语言后冲突提示沿用启动时的译名。
const hkOpts = () => [[shotKey, '截图', 'shot'], [recKey, '录屏', 'rec'], [trKey, '翻译', 'translate'], [pinsKey, '贴图', 'pins'], [lineKey, '便签', 'line'], [beltKey, '传送带', 'belt'],
  [beltBackKey, '退回', 'beltBack'], [mixerKey, '搅拌机', 'mixer'], [memeKey, '表情包制作', 'meme'], [editKey, '改字', 'edit'], [snippetKey, '片段', 'snippets']] as const;
await onHotkeyPressed((role) => {
  // 被自己的全局快捷键拦下的组合也算收到了主键，松开修饰键时不报“没收到组合键”
  hotkeyGot = true;
  // 片段快捷键（M25 规则 13）：面板可见时后端发到这里。录制框聚焦时写入或提示冲突；设置、确认框、片段对话框开着时不动；
  // 已在“片段”分类时隐藏面板（同唤起快捷键是开关），否则切到“片段”，保留已打的字
  if (role === 'snippets') {
    const other = hkOpts().find(([f]) => f !== snippetKey && hkOn(f.input));
    // 录制框聚焦时连按两下修饰键：它自己的 keydown 也录到了同一个值，这里再记一次无妨；别的录制框录不了这种形式，不报相同
    if (hkOn(snippetKey.input)) snippetKey.record(S.settings.snippetHotkey);
    else if (isDoubleTap(S.settings.snippetHotkey) && (hkOn(hotkeyIn) || other)) return;
    else if (hkOn(hotkeyIn)) setHotkeyHelp('不能与片段快捷键相同', true);
    else if (other) other[0].setHelp(`${other[1]}快捷键不能与片段快捷键相同`, true);
    else if (keepDlgs.some((d) => d.open)) return;
    else if (S.filter === 'snip') hide();
    else {
      setFilter('snip', true, true);
      q.focus();
    }
    return;
  }
  // 停在片段快捷键带进的“片段”时按唤起快捷键（M25 规则 13）：切回用户记住的分类，保留已打的字；
  // 前端这边刚由用户换过分类（标志还没同步到后端）就照常隐藏
  if (role === 'back') {
    if (!fmemo.byHotkey) return hide();
    setFilter(fmemo.remembered, true);
    q.focus();
    return;
  }
  if (role !== 'panel') {
    const options = hkOpts();
    const [self, name] = options.find((o) => o[2] === role)!;
    const other = options.find(([f]) => f !== self && hkOn(f.input));
    const pressed = { shot: S.settings.shotHotkey, rec: S.settings.recHotkey, translate: S.settings.translateHotkey, pins: S.settings.pinsHotkey, meme: S.settings.memeHotkey, edit: S.settings.editHotkey }[role];
    if (hkOn(self.input)) self.record(pressed);
    else if (hkOn(hotkeyIn)) setHotkeyHelp(`不能与${name}快捷键相同`, true);
    else if (other) other[0].setHelp(`${other[1]}快捷键不能与${name}快捷键相同`, true);
    // 表情包：焦点不在任何录制框里时带着选中的（多选按先后）打开制作窗口，同 Mod+E；没有选中、选中的都做不了就空白打开
    else if (role === 'meme') makeMeme(S.sel, [...S.multi], true);
    else void (role === 'translate' ? trcardPress() : role === 'pins' ? pinsToggle() : overlayBegin(role)).catch((err: AppError) => toast(err.message));
    return;
  }
  if (hkOn(hotkeyIn)) return recordHotkey(S.settings.hotkey);
  for (const [f, name] of hkOpts()) if (hkOn(f.input)) return f.setHelp(`${name}快捷键不能与唤起快捷键相同`, true);
  if (obStep === 'hotkey' && obDlg.open) obSucceed();
});
// 面板可见时按了便签快捷键（后端只发给面板）：焦点在便签录制框里就写入，在别的录制框里提示冲突，
// 否则挂选中的那条（没有选中挂最新一条）
if (!isFreeMas) await onLineHangSelected(() => {
  // 同 onHotkeyPressed：便签快捷键被自己的全局注册拦下，也算收到了主键
  hotkeyGot = true;
  if (hkOn(lineKey.input)) return lineKey.record(S.settings.lineHotkey);
  if (hkOn(hotkeyIn)) return setHotkeyHelp('不能与便签快捷键相同', true);
  const other = hkOpts().find(([f]) => f !== lineKey && hkOn(f.input));
  if (other) return other[0].setHelp(`${other[1]}快捷键不能与便签快捷键相同`, true);
  hangRecord(S.sel);
});
// 面板可见时按了传送带的“放上”快捷键：焦点在传送带快捷键录制框里就写入，否则放选中的（或多选的）
if (!isFreeMas) await onBeltPutSelected(() => {
  hotkeyGot = true;
  if (hkOn(beltKey.input)) return beltKey.record(S.settings.beltHotkey);
  if (hkOn(hotkeyIn)) return setHotkeyHelp('不能与传送带快捷键相同', true);
  const other = hkOpts().find(([f]) => f !== beltKey && hkOn(f.input));
  if (other) return other[0].setHelp(`${other[1]}快捷键不能与传送带快捷键相同`, true);
  putOnBelt(S.sel);
});
// 面板可见时按了搅拌机快捷键：同传送带，焦点在它的录制框里就写入，否则放选中的（或多选的）进杯子
if (!isMas) await onMixerPutSelected(() => {
  hotkeyGot = true;
  if (hkOn(mixerKey.input)) return mixerKey.record(S.settings.mixerHotkey);
  if (hkOn(hotkeyIn)) return setHotkeyHelp('不能与搅拌机快捷键相同', true);
  const other = hkOpts().find(([f]) => f !== mixerKey && hkOn(f.input));
  if (other) return other[0].setHelp(`${other[1]}快捷键不能与搅拌机快捷键相同`, true);
  putInMixer(S.sel);
});
// 便签或 Pro 状态变了：重画已挂刻线，设置开着时“Pro”状态行跟着变
if (!isFreeMas) await onLineChanged((v) => {
  S.line = v;
  paintRows();
  paintProStatus();
  stylePicker?.set(draftLineStyle, lineLocked());
});

// 页面重载时对话框都已关闭：先复位后端标志（重载前若有对话框开着，它会停在 true；读取失败也照样复位）
syncDialogOpen();
if (isMas) {
  watchSystemLocale(systemLocale);
  const picker = $<HTMLSelectElement>('#uiLanguage');
  $('#languageRow').hidden = false;
  picker.value = language;
  popSelect(picker, dlg);
  let pending = Promise.resolve();
  function syncLanguage() {
    // 按选择顺序同步原生菜单，避免旧请求覆盖较新的选择。
    const next = languageOf(picker.value);
    pending = pending.then(async () => {
      try {
        await setUiLanguage(next);
        if (language !== next) {
          try {
            rememberLanguage(next);
          } catch (error) {
            await setUiLanguage(language);
            throw error;
          }
        }
        picker.value = language;
      } catch {
        picker.value = language;
        toast('无法保存界面语言');
      }
    });
  }
  picker.addEventListener('change', syncLanguage);
  window.addEventListener('languagechange', () => { if (language === 'system') syncLanguage(); });
  syncLanguage();
  window.addEventListener('xpaste-region-changed', () => {
    if (!S.settings.hotkey) return;
    renderList();
    renderPreview();
    renderSpectrum();
  });
  window.addEventListener('xpaste-language-changed', () => {
    picker.value = language;
    if (!S.settings.hotkey) return;
    paintSearchMode();
    paintVerbLabels();
    paintPanelTips();
    renderTabs(true);
    renderList();
    renderPreview();
    // 同一条记录平时只刷新预览头部。切换语言时正文的操作和提示也要更新，保留阅读位置和手选语言。
    if (split) paintSplit();
    else if (S.detail && S.detail.id === bodyFor) {
      const top = pbody.scrollTop;
      const open = [...pbody.querySelectorAll('details')].map(el => el.open);
      const fields = ['[data-source]', '[data-target]'].map(selector =>
        [selector, pbody.querySelector<HTMLSelectElement>(selector)?.value] as const);
      showBody(S.detail, false);
      pbody.querySelectorAll('details').forEach((el, i) => { if (i < open.length) el.open = open[i]; });
      for (const [selector, value] of fields) {
        const field = pbody.querySelector<HTMLSelectElement>(selector);
        if (field && value !== undefined) field.value = value;
      }
      pbody.scrollTop = top;
    }
    renderSpectrum();
    paintPause();
    if (!dlg.open) return;
    selectStTab(stTab);
    paintTheme(true);
    paintStyle();
    paintPace();
    $('#fileTextHelp').textContent = fileTextHelp(S.platform.os);
    pollOcr();
    if (!hotkeyHelp.classList.contains('err')) setHotkeyHelp(hotkeyIdleText());
    paintProHome();
    paintHealth();
    paintAutoHelp();
    if (S.line.available) paintLineSide();
    paintTrEngine();
    shotDir.paint();
    recDir.paint();
    clearNote.textContent = keptNote(memeOn());
    $('#keepHelp').textContent = keepHelp(memeOn());
    logNote.textContent = logNoteText();
    snipNote.textContent = snipNoteText();
    snipIoNote.textContent = snipExportBtn.disabled ? '还没有片段可以导出' : snipIoNoteText();
    void paintPerm();
  });
}
const b = await bootstrap().catch((e: AppError) => {
  // 之后的每次 renderList 都显示这条，不被空列表文案覆盖
  bootError = e?.message || String(e);
  renderList();
  // 错误页已经画好：照样放行面板显示，否则快捷键、托盘都唤不出面板，看上去是应用没反应
  void frontendReady().catch(() => {});
  throw e;
});
S.settings = b.settings;
savedAppearance = b.settings.appearance;
paintSpCollapsed(b.settings.spectrumCollapsed);
S.platform = b.platform;
void refreshKeycaps();
window.addEventListener('focus', refreshKeycaps);
if (S.platform.os === 'macos') {
  await onKeyboardLayoutChanged(refreshKeycaps);
} else {
  window.setInterval(() => {
    if (document.hasFocus() && (dlg.open || obDlg.open)) void refreshKeycaps();
  }, 1000);
}
S.paused = b.paused;
// 订阅后到达的 line-changed 比快照新，快照不覆盖它
if (!isFreeMas && !S.line.available) S.line = b.line;
$('#st-tab-pro').hidden = $('#st-pro').hidden = !S.line.available;
// 改字还没在这一端发布的正式构建：设置页没有改字一行
$('#proFeatEdit').hidden = !S.line.edit;
paintPause();
// 订阅后到达的事件比快照新，快照不覆盖已有条目
// ponytail: 快照之后、返回之前被删除的记录会被快照带回，下次 records-removed 或重启时消失
for (const r of b.records) if (!S.records.has(r.id)) S.records.set(r.id, r);
S.filter = FILTERS.some(([k]) => k === b.settings.lastFilter) ? (b.settings.lastFilter as Filter) : 'all';
fmemo = { remembered: S.filter, byHotkey: false };
if (b.settings.appearance === 'system') delete root.dataset.theme;
else root.dataset.theme = b.settings.appearance;
root.dataset.material = b.platform.material;
setStyleRoot(b.settings.panelStyle);
// 原生淡出时网页内容不再自己淡出（否则内容先消失、只剩底板），整体由窗口 alpha 承担
root.toggleAttribute('data-native-fade', nativeFade());
const mac0 = b.platform.os === 'macos';
const MOD = mac0 ? '⌘' : 'Ctrl';
document.querySelectorAll('.mod').forEach((k) => (k.textContent = MOD));
$('.modp').textContent = `${MOD} P`;
$('.modsp').textContent = `${MOD} ⇧ P`;
function paintPanelTips() {
  const macOS = S.platform.os === 'macos';
  pinScreenBtn.dataset.tip = pinScreenBtn.ariaLabel = `钉在屏幕上 ${macOS ? '⌘⇧P' : 'Ctrl+Shift+P'}`;
  trBtn.dataset.tip = macOS ? '翻译 ⌘T' : '翻译 Ctrl+T';
}
pinScreenBtn.removeAttribute('title');
paintPanelTips();
document.querySelectorAll<HTMLElement>('[data-modk]').forEach((k) => (k.textContent = `${MOD} ${k.dataset.modk}`));
const mac = b.platform.os === 'macos';
// 录屏只在 macOS 上做（M24）；麦克风要 macOS 15 起
document.querySelectorAll<HTMLElement>('.os-mac').forEach((el) => (el.hidden = !mac));
if ((b.platform.macosMajor ?? 0) < 15) {
  recMicIn.disabled = true;
  $('#recMicRow').classList.add('is-disabled');
  $('#recMicNote').textContent = '需要 macOS 15';
}
// macOS 没有 ⌦ 键（MacBook），删除提示写 ⌘ ⌫：状态栏与邻项一样拆成两枚键帽，菜单里是一枚
$('.statusbar .del').textContent = mac ? '⌫' : 'Del';
$('.statusbar .delmod').hidden = !mac;
$('#menu .del').textContent = mac ? '⌘ ⌫' : 'Del';
void paintVerb();
refreshEngines();
await info(`bootstrap 完成，平台 ${b.platform.os}，材质 ${b.platform.material}`);
// 首次启动后端在 setup 里就要显示面板，但会等到下面的 frontendReady() 才真正上屏；
// 随后到的 panel-shown 走 shown()，末尾打开引导
if (b.firstRun) startOnboarding();

// —— 事件 ——
// 按钮在标题行里，点击冒泡到这一个监听，不会切两次
$('.sp-head').addEventListener('click', () => {
  const c = !spCollapsed();
  paintSpCollapsed(c);
  persistUi({ spectrumCollapsed: c });
  // 收起期间没画光柱：展开后立即按当前宽度画（读 clientWidth 会同步排版，轨道已有真实宽度，不闪一帧旧光柱）；
  // renderSpectrum 末尾会重新标记选中光柱与光束
  // 先清空光柱走整组重建：原地改 .dim / .on 会在显示时播 200ms 过渡，违背即时切换
  // 收起清空时间窗；收起时重绘只更新标题行（说明文字、预设、统计）
  spWin = null;
  if (!c) spBars.replaceChildren();
  renderSpectrum();
});
q.addEventListener('input', (e) => {
  if ((e as InputEvent).isComposing) return;
  ++searchSeq;
  updateSug(q.value);
  typedSearch.push(q.value);
});
q.addEventListener('compositionend', () => {
  ++searchSeq;
  updateSug(q.value);
  typedSearch.push(q.value);
});
clearQ.addEventListener('click', () => {
  q.value = '';
  runSearch('');
  q.focus();
});
// 精简模式多选的底部操作栏（M09 规则 8）
multiBar.addEventListener('click', (e) => {
  const bk = (e.target as Element).closest<HTMLElement>('[data-bulk]')?.dataset.bulk;
  if (bk === 'merge') pasteSelection();
  else if (bk === 'clear') {
    S.multi.clear();
    setMulti();
  }
  q.focus({ preventScroll: true });
});
// 来源筛选（M29）：点建议变成胶囊；点胶囊上的 × 去掉胶囊、搜索词保留；点预览信息栏的“来源”只看这个应用
qSug.addEventListener('click', () => S.sug && setApp(S.sug.app, true));
$('#qAppX').addEventListener('click', () => setApp(null, false));
pmeta.addEventListener('click', (e) => {
  const r = S.sel === null ? undefined : S.records.get(S.sel);
  if ((e.target as Element).closest('[data-act="src"]') && r?.app?.name) setApp(r.app.name, true);
});
tabsBase.addEventListener('click', (e) => {
  const t = (e.target as Element).closest<HTMLElement>('[data-f]');
  if (t) setFilter(t.dataset.f as Filter, e.detail === 0);
});
list.addEventListener('scroll', () => {
  schedulePaint();
  closeMenu(false);
}, { passive: true });
// 行不抢焦点，键盘始终留在搜索框
list.addEventListener('mousedown', (e) => {
  if ((e.target as Element).closest('.row')) e.preventDefault();
});
const itemOf = (e: Event) => {
  const it = (e.target as Element).closest<HTMLElement>('.item');
  const id = Number(it?.dataset.id);
  return it && !S.removing.has(id) ? id : null;
};
list.addEventListener('click', (e) => {
  const t = e.target as Element;
  if (t.closest('[data-act="widen"]')) return setApp(null, false);
  if (t.closest('[data-act="reset"]')) {
    q.value = '';
    S.app = null;
    paintApp();
    S.filter = 'all';
    persistFilter();
    renderTabs(false);
    runSearch('', { stagger: true });
    q.focus();
    return;
  }
  if (t.closest('[data-act="new"]')) return void openSnippet('new', undefined, 'list');
  const id = itemOf(e);
  if (id === null) return;
  const qa = t.closest<HTMLElement>('[data-qa]')?.dataset.qa;
  const mod = S.platform.os === 'macos' ? e.metaKey : e.ctrlKey;
  if (!qa && (mod || e.shiftKey)) return multiTo(id, e.shiftKey);
  // 点的是多选里某一行的“放上传送带”“放进搅拌机”“做表情包”：整组按选中的先后放进去，退出多选前先记下
  const group = (qa === 'belt' || qa === 'mixer' || qa === 'meme') && S.multi.has(id) ? [...S.multi] : [];
  // 不带修饰键的单击退出多选（M25 规则 6）
  if (S.multi.size) {
    S.multi.clear();
    paintRows();
  }
  select(id, { indDur: 180, pan: 'smooth' });
  // 精简模式没有预览，单击直接粘贴；双击的第二下不再粘贴一次（M27 规则 13）
  if (compact() && e.detail < 2) copyRecord(id);
  if (qa === 'copy') copyRecord(id);
  if (qa === 'pin') togglePin(id, true);
  if (qa === 'edit') void openSnippet('edit', id, 'row');
  if (qa === 'hang') hangRecord(id);
  if (qa === 'belt') putOnBelt(id, group);
  if (qa === 'mixer') putInMixer(id, group);
  if (qa === 'meme') makeMeme(id, group);
  if (qa === 'editText') editText(id);
});
// 吸顶栏在列表外，上面的列表委托收不到它的点击（空列表里的同名按钮仍走上面）
$('#newSnipBtn').addEventListener('click', () => openSnippet('new', undefined, 'bar'));
list.addEventListener('dblclick', (e) => {
  const id = itemOf(e);
  if (id !== null && !compact() && !(e.target as Element).closest('[data-qa]')) copyRecord(id);
});
list.addEventListener('contextmenu', (e) => {
  const id = itemOf(e);
  if (id === null) return;
  e.preventDefault();
  // 在多选之外的行上右键：先退出多选；在多选之中的行上右键保持多选（菜单只剩批量删除）
  if (S.multi.size && !S.multi.has(id)) {
    S.multi.clear();
    paintRows();
  }
  if (!S.multi.size) select(id, { indDur: 180, pan: 'smooth' });
  openMenu(id, e.clientX, e.clientY, false);
});

// 晾衣绳带在这个构建里、且用户开着：行上才有挂钩按钮、已挂刻线，才能拖行去挂
function lineOn() {
  return S.line.available && S.line.on;
}
// 传送带在这个构建里、且用户开着：行上才有放上带子的按钮
function beltOn() {
  return S.line.available && S.settings.beltEnabled;
}
// 放上传送带：有多选放多选（按选中的先后），否则放 id（没有就放当前选中的）；面板不收起
function putOnBelt(id: number | null, multi = [...S.multi]) {
  const ids = putOrder(id ?? S.sel, multi);
  if (ids.length) void beltPut(ids).catch((err: AppError) => toast(err.message));
}
// 搅拌机在这个构建里、且用户开着：行上才有放进杯子的按钮
function mixerOn() {
  return !isMas && S.line.available && S.settings.mixerEnabled;
}
// 放进搅拌机：同 putOnBelt；放不下的由搅拌机自己提示，搅拌机没开就顺便打开
function putInMixer(id: number | null, multi = [...S.multi]) {
  const ids = putOrder(id ?? S.sel, multi);
  if (ids.length) void mixerPut(ids).catch((err: AppError) => toast(err.message));
}
// 表情包制作在这个构建里、且用户开着：图片、图片文件、文字记录上才有笑脸按钮。试用结束照常显示，点了由后端提示过期
function memeOn() {
  return S.line.available && S.settings.memeEnabled;
}
// 文件记录看有没有图片文件：识别状态不为 0 的文件记录夹着图片（同预览里的“识别文字”）。
// ponytail: 刚复制、还排着队识别的图片文件记录暂时没有按钮；要准时给摘要加一个“有图片文件”的字段
const memeable = (r: RecordSummary) =>
  !isSnip(r) && !r.meme && (r.kind === 'image' || r.kind === 'text' || (r.kind === 'file' && r.ocrState !== 0));
// 做表情包：有多选带多选（按选中的先后），否则带 id；都没有就空白打开。面板由后端收起。
// 全都做不了时提示；`blank`（全局快捷键）时改成空白打开
function makeMeme(id: number | null, multi = [...S.multi], blank = false) {
  const fail = (err: AppError) => toast(err.message);
  void memeOpen(putOrder(id, multi)).catch((err: AppError) => (blank ? memeOpen([]).catch(fail) : fail(err)));
}
// 改字在这个构建里（还要这一端已经发布）、且用户开着：图片、图片文件记录上才有改字按钮。试用结束照常显示，点了由改字窗口提示
function editOn() {
  return S.line.edit && S.settings.editEnabled;
}
// 文件记录看有没有图片文件，同 memeable
function textEditable(r: RecordSummary) {
  return !isLib(r) && (r.kind === 'image' || (r.kind === 'file' && r.ocrState !== 0));
}
// 打开改字窗口，面板由后端收起；改不了的提示原因
function editText(id: number) {
  void teOpen(id).catch((err: AppError) => toast(err.message));
}
function goEditSettings() {
  openSettingsAt('st-tab-pro');
  if (!dlg.open) return;
  selectStTab(stTabs.findIndex((t) => t.id === 'st-tab-pro'), false);
  proGo('proEditPage');
}
// 接着改：按库里的做法打开制作窗口；试用过期时由制作窗口提示
function editMeme(id: number) {
  if (S.records.get(id)?.meme) void memeOpenScene(id).catch((err: AppError) => toast(err.message));
}

// —— “表情包”分类：列表区换成网格，右边预览照常 ——
/** 换到 / 离开网格：列表与网格二选一，状态栏换成网格的按键；返回现在是不是网格 */
function paintMemeMode() {
  const on = memeGrid();
  list.hidden = on;
  memesEl.hidden = !on;
  statusbar.toggleAttribute('data-meme', on);
  q.setAttribute('aria-controls', on ? 'memeGrid' : 'list');
  if (!on) {
    S.openSet = null;
    memeTasksEl.innerHTML = '';
  }
  syncTaskTimer();
  return on;
}
function renderMemes() {
  const all = listed(), searching = S.matchIds !== null;
  // 摊开的那一套删光了（或筛掉了）就不再记着
  if (S.openSet !== null && !all.some((r) => r.meme?.set === S.openSet)) S.openSet = null;
  const cells = memeCells(all), v = cells.map((c) => c.item.r);
  S.count = v.length;
  // 个数是表情包的总个数，不是格子数
  setCount(all.length);
  S.cells = [];
  S.total = 0;
  painted.clear();
  rowsEl.innerHTML = '';
  ind.style.opacity = '0';
  indShown = false;
  S.multi.clear();
  memeSrcEl.querySelectorAll<HTMLElement>('[data-v]').forEach((b) => b.setAttribute('aria-checked', String(b.dataset.v === S.memeSrc)));
  $('#memeN').textContent = `${fmtInt(all.length)} 个`;
  // 有搜索词时不显示“＋ 做一个”和任务格
  memeAddEl.hidden = searching;
  paintTaskCells();
  const hk = S.settings.memeHotkey ? `，或按 ${hotkeyLabel(S.settings.memeHotkey, S.platform.os, keycaps)} 做一个` : '';
  memeGridEl.innerHTML = v.length ? cells.map(({ item: { r }, count, folded, inSet }, i) => cellHTML(r, i, false, S.removing.has(r.id), folded ? count : 0, inSet)).join('')
    : `<p class="mempty">${searching || S.memeSrc !== 'all' ? '没有找到' : `还没有表情包。在图片上点笑脸${hk}`}</p>`;
  S.sel = ensureSelection(v, S.sel);
  markMemeSel();
  renderPreview();
}
function markMemeSel() {
  memeGridEl.querySelector('[aria-selected="true"]')?.setAttribute('aria-selected', 'false');
  const c = S.sel === null ? null : document.getElementById('mc-' + S.sel);
  c?.setAttribute('aria-selected', 'true');
  c?.scrollIntoView({ block: 'nearest' });
  q.setAttribute('aria-activedescendant', c ? c.id : '');
}
// 方向键在网格里移动：↑ / ↓ 按行，← / → 按格；落到“＋ 做一个”或任务格上时停在第一个（它们是按钮，Tab 能到）
function memeStep(key: Arrow) {
  const v = vis().filter((r) => !S.removing.has(r.id));
  if (!v.length) return;
  const lead = (memeAddEl.hidden ? 0 : 1) + memeTasksEl.childElementCount;
  const cols = Math.max(1, getComputedStyle(memesEl.querySelector('.mgrid')!).gridTemplateColumns.split(' ').length);
  const i = gridMove(v.findIndex((r) => r.id === S.sel) + lead, v.length, cols, key, lead);
  select(v[Math.max(0, i - lead)].id, { pan: 'instant' });
}
// —— 任务格：有搜索词时不显示；在画的秒数和尺子由这里每秒走（面板显示着才走），不重画整个网格 ——
const taskThumb = (t: TaskView) => {
  const id = t.ids[0] ?? t.irregular;
  return (id === null || id === undefined ? null : S.records.get(id)?.thumb) ?? null;
};
function paintTaskCells() {
  const on = memeGrid() && S.matchIds === null, now = Date.now();
  memeTasksEl.innerHTML = on ? S.memeTasks.map((t) => taskCellHTML(t, now, taskThumb(t))).join('') : '';
  syncTaskTimer();
}
let taskTimer = 0;
function syncTaskTimer() {
  const want = S.shown && !!memeTasksEl.querySelector('.ruler');
  if (want === !!taskTimer) return;
  if (want) taskTimer = window.setInterval(tickTasks, 1000);
  else {
    clearInterval(taskTimer);
    taskTimer = 0;
  }
}
function tickTasks() {
  const now = Date.now();
  for (const el of memeTasksEl.querySelectorAll<HTMLElement>('.mcell.gen')) {
    const t = S.memeTasks.find((x) => x.id === Number(el.dataset.task));
    const i = el.querySelector<HTMLElement>('.ruler i'), gt = el.querySelector<HTMLElement>('.gt');
    if (!t || t.state !== 'run' || !i || !gt) continue;
    const k = taskTick(t, now);
    gt.innerHTML = k.html;
    i.style.width = k.width;
  }
}
function setMemeTasks(ts: TaskView[]) {
  S.memeTasks = ts;
  if (memeGrid()) paintTaskCells();
}
// 点任务格：回到那次（打开制作窗口，画好的随后从列表里拿掉）
memeTasksEl.addEventListener('click', (e) => {
  const id = Number((e.target as Element).closest<HTMLElement>('[data-task]')?.dataset.task ?? NaN);
  if (!Number.isNaN(id)) void memeTaskOpen(id).catch((err: AppError) => toast(err.message));
});
memeAddEl.addEventListener('click', () => void memeOpen([]).catch((err: AppError) => toast(err.message)));
memeSrcEl.addEventListener('click', (e) => {
  const v = (e.target as Element).closest<HTMLElement>('[data-v]')?.dataset.v as MemeSource | undefined;
  if (!v || v === S.memeSrc) return;
  S.memeSrc = v;
  S.sel = null;
  renderList();
});
const cellOf = (e: Event) => Number((e.target as Element).closest<HTMLElement>('.mcell')?.dataset.id ?? NaN);
// 点一叠摊开这一套，点套外的格子收回。双击的第一下可能重排了网格，第二下落点下面是别的格子：
// 第二下不处理，双击贴第一下点到的那张
let clickedCell: number | null = null;
memeGridEl.addEventListener('click', (e) => {
  const id = cellOf(e);
  if (!S.records.has(id)) return;
  const c = cellClick({ id, set: S.records.get(id)!.meme?.set ?? null }, S.openSet, e.detail, clickedCell);
  clickedCell = c.id;
  if (c.act === 'ignore') return;
  if (c.act !== 'select') {
    S.openSet = c.openSet;
    S.sel = id;
    renderMemes();
  }
  select(id);
});
memeGridEl.addEventListener('dblclick', (e) => {
  if (Number.isNaN(cellOf(e)) || clickedCell === null) return;
  if (S.records.has(clickedCell)) copyRecord(clickedCell);
});
// 预览里的按钮（网格与搜索结果里的表情包行都是这一份）
pbody.addEventListener('click', (e) => {
  const a = (e.target as Element).closest<HTMLElement>('[data-mact]')?.dataset.mact, id = S.sel;
  if (!a || id === null) return;
  if (a === 'edit') editMeme(id);
  if (a === 'del') remove([id]);
  if (a === 'paste') copyRecord(id);
});
// 挂到晾衣绳：绳子放下亮一下；没挂成（重复、挂满、试用结束）的提示在晾衣绳上
function hangRecord(id: number | null) {
  void lineHangFromPanel(id).catch((err: AppError) => toast(err.message));
}
// 把行拖出面板朝绳子那一侧的边（顶部往上，左右两侧往左、往右）：绳子放下，松手挂在落点（落点由晾衣绳页面算）。
// 移动超过 4 px 才算拖动，此时才在列表上捕获指针（行会随重绘换掉）；不拖时点击、双击、右键照旧。
// 指针在那条边之外时每帧最多报一次位置。松手时不在边外不挂；绳子已为这次拖动放下过就让它收起
let lineDrag: { id: number; x: number; y: number; on: boolean; sx: number; sy: number; raf: number; hovered: boolean } | null = null;
const pastLineEdge = (e: PointerEvent) =>
  S.line.side === 'left' ? e.clientX < 0 : S.line.side === 'right' ? e.clientX > innerWidth : e.clientY < 0;
const hoverLine = (d: { id: number; hovered: boolean }, x: number, y: number) => {
  d.hovered = true;
  const r = S.records.get(d.id);
  // 带上记录的样子，晾衣绳上画一张跟手的影子便签；标题只取开头，每帧都发
  const item = { id: d.id, kind: r?.kind ?? 'text', title: (r?.title ?? '').slice(0, 200), thumbUrl: r?.thumb ?? null };
  return lineDragHover(x, y, item).catch((err: AppError) => void info(`拖到晾衣绳失败 kind=${err.kind}`));
};
list.addEventListener('pointerdown', (e) => {
  const id = itemOf(e), t = e.target as Element;
  lineDrag = lineOn() && e.button === 0 && id !== null && t.closest('.row') && !t.closest('[data-qa]')
    ? { id, x: e.clientX, y: e.clientY, on: false, sx: 0, sy: 0, raf: 0, hovered: false } : null;
});
list.addEventListener('pointermove', (e) => {
  const d = lineDrag;
  if (!d || !(e.buttons & 1)) return;
  if (!d.on) {
    if (Math.hypot(e.clientX - d.x, e.clientY - d.y) <= 4) return;
    d.on = true;
    list.setPointerCapture(e.pointerId);
  }
  if (!pastLineEdge(e)) return;
  d.sx = e.screenX;
  d.sy = e.screenY;
  d.raf ||= requestAnimationFrame(() => {
    d.raf = 0;
    if (lineDrag === d) void hoverLine(d, d.sx, d.sy);
  });
});
// 在文档上收尾：指针在列表外松开（没捕获时）也要清掉。同一帧里刚出边就松手时先补一次位置，绳子才会放下
function endLineDrag(e: PointerEvent) {
  const d = lineDrag;
  lineDrag = null;
  if (!d) return;
  cancelAnimationFrame(d.raf);
  if (e.type === 'pointerup' && d.on && pastLineEdge(e)) {
    void (d.hovered ? Promise.resolve() : hoverLine(d, e.screenX, e.screenY))
      .then(() => lineDragDrop(d.id, e.screenX, e.screenY))
      .catch((err: AppError) => toast(err.message));
  } else if (d.hovered) void lineHide().catch((err: AppError) => void info(`收起晾衣绳失败 kind=${err.kind}`));
}
document.addEventListener('pointerup', endLineDrag);
document.addEventListener('pointercancel', endLineDrag);
// 拖到一半面板被收起（Esc、快捷键、失焦）：松手事件不会再送到这里，绳子带着影子便签一直不收。这里按取消收尾
void onPanelHidden(() => {
  const d = lineDrag;
  lineDrag = null;
  if (!d) return;
  cancelAnimationFrame(d.raf);
  if (d.hovered) void lineHide().catch((err: AppError) => void info(`收起晾衣绳失败 kind=${err.kind}`));
});

pinBtn.addEventListener('click', (e) => S.sel !== null && togglePin(S.sel, e.detail !== 0));
copyBtn.addEventListener('click', () => (S.multi.size >= 2 ? pasteSelection() : S.sel !== null && copyRecord(S.sel)));
trBtn.addEventListener('click', () => S.sel !== null && doTranslate(S.sel));
// 设置对话框留在确认框下面；列表与频谱由 records-removed 刷新
$('#clearBtn').addEventListener('click', () => void confirmClear().then((m) => m && (clearNote.textContent = m)));
// 成功时后端已在访达 / 资源管理器里选中文件，面板随之失焦隐藏；结果仍写进行内，下次打开设置时复原
if (!isMas) updBtn.addEventListener('click', () => void (updUrl ? openUrl(updUrl) : updateOpen()).catch((err: AppError) => toast(err.message)));
$('#logBtn').addEventListener('click', () => void exportLogs().then(
  (name) => (logNote.textContent = `已导出到“下载”文件夹：${name}`),
  (e) => (logNote.textContent = `导出失败：${(e as AppError).message}`),
));
delBtn.addEventListener('click', () => (S.multi.size >= 2 ? remove([...S.multi]) : S.sel !== null && remove([S.sel])));
saveSnipBtn.addEventListener('click', () => S.sel !== null && void openSnippet('save', S.sel, 'preview'));
editSnipBtn.addEventListener('click', () => S.sel !== null && void openSnippet('edit', S.sel, 'preview'));
menu.addEventListener('click', (e) => {
  if (!menuOpen()) return;
  const m = (e.target as Element).closest<HTMLElement>('[data-m]')?.dataset.m;
  const id = S.menuFor, mouse = e.detail !== 0;
  if (!m || id === null) return;
  closeMenu(true);
  if (m === 'copy') copyRecord(id);
  if (m === 'copyPlain') copyRecord(id, true);
  if (m === 'peek') setPeek(true);
  if (m === 'pin') togglePin(id, mouse);
  if (m === 'open') openFromMenu(id);
  if (m === 'saveSnippet') void openSnippet('save', id, 'menu');
  if (m === 'editSnippet') void openSnippet('edit', id, 'menu');
  if (m === 'translate') doTranslate(id);
  if (m === 'editText') editText(id);
  if (m === 'pinScreen') pinScreen(id);
  if (m === 'split') enterSplit(id);
  if (m === 'del') remove(S.multi.size >= 2 && S.multi.has(id) ? [...S.multi] : [id]);
});
document.addEventListener('pointerdown', (e) => {
  const t = e.target as Node;
  if (menuOpen() && !menu.contains(t) && !moreMenu.contains(t) && !moreBtn.contains(t) && !coMenu.contains(t) && !(t as Element).closest?.('.co-chip[aria-expanded="true"]')) closeMenu(false);
}, true);
// 选中一项：更新选项、重新排版并记住；鼠标点的焦点交还搜索框（回车即拼接），键盘选的回到同一个选项按钮
coMenu.addEventListener('click', (e) => {
  const v = (e.target as Element).closest<HTMLElement>('[data-v]')?.dataset.v, co = coMenu.dataset.co;
  if (v === undefined || !co) return;
  closeMenu(false);
  setCollageOpt(co, v);
  ((e.detail === 0 && pbody.querySelector<HTMLElement>(`.co-chip[data-co="${co}"]`)) || q).focus({ preventScroll: true });
});
moreBtn.addEventListener('click', () => (moreMenu.dataset.open === 'true' ? closeMenu(true) : openMore()));
moreMenu.addEventListener('click', (e) => {
  const m = (e.target as Element).closest<HTMLElement>('[data-mm]')?.dataset.mm;
  if (!m) return;
  closeMenu(true);
  if (m === 'pause') return void setPaused(!S.paused).catch((err: AppError) => toast(err.message));
  if (m === 'settings') return openSettings();
  // 切换到完整面板：等于把面板样式改成完整并保存（M27 规则 1）
  const next = { ...S.settings, panelStyle: 'full' as const };
  saveSettings(next).then(() => {
    S.settings = next;
    applyStyle('full');
  }, (err: AppError) => toast(err.message));
});
pausedPill.addEventListener('click', () => setPaused(false).catch((err: AppError) => toast(err.message)));
undoBtn.addEventListener('click', undo);
toastAct.addEventListener('click', () => {
  toastRun?.();
  toastRun = null;
  toastEl.dataset.open = 'false';
  clearTimeout(toastTimer);
});
pauseBtn.addEventListener('click', () => setPaused(!S.paused).catch((err: AppError) => toast(err.message)));

// 悬停某条二维码：只亮对应的框，其余压暗（M22）
const qrFocus = (e: Event) => {
  const it = (e.target as HTMLElement).closest<HTMLElement>('.qr-item');
  const wrap = pbody.querySelector<HTMLElement>('.qr-wrap');
  if (!wrap) return;
  const on = !!it && e.type === 'mouseover';
  wrap.classList.toggle('focus', on);
  wrap.querySelectorAll<HTMLElement>('.qr-box').forEach((b) => { b.style.visibility = on && b.dataset.q !== it!.dataset.q ? 'hidden' : ''; });
};
pbody.addEventListener('mouseover', qrFocus);
pbody.addEventListener('mouseout', qrFocus);

pbody.addEventListener('click', (e) => {
  const t = e.target as Element;
  // 拼接选项：点开下拉，再点一次收起
  const co = t.closest<HTMLElement>('.co-chip');
  if (co) {
    if (co.getAttribute('aria-expanded') === 'true') closeMenu(true);
    else openCoMenu(co, e.detail === 0);
    return;
  }
  const bk = t.closest<HTMLElement>('[data-bulk]');
  if (bk) {
    if (bk.dataset.bulk === 'del') remove([...S.multi]);
    else if (bk.dataset.bulk === 'merge') pasteSelection();
    else {
      S.multi.clear();
      setMulti();
    }
    q.focus({ preventScroll: true });
    return;
  }
  const a = t.closest('a');
  if (a) {
    // 链接只交给系统浏览器打开，WebView 不导航
    e.preventDefault();
    const u = a.getAttribute('href');
    if (u && isHttpUrl(u)) openUrl(u).catch((err: AppError) => toast(err.message));
    return;
  }
  const rv = t.closest<HTMLElement>('[data-reveal]');
  if (rv) {
    const f = S.detail?.files[Number(rv.dataset.reveal)];
    // 后端的 fileMissing 文案是“无法粘贴”，这里按 kind 给自己的文案
    if (f) revealFile(f.path).catch((err: AppError) => toast(err.kind === 'fileMissing' ? missingText() : err.message));
    return;
  }
  const qb = t.closest<HTMLElement>('[data-qr]');
  if (qb) {
    const c = S.detail?.qr[Number(qb.dataset.i)];
    if (!c) return;
    if (qb.dataset.qr === 'open') {
      if (qrOpenable(c.text)) openUrl(c.text.trim()).catch((err: AppError) => toast(err.message));
      return;
    }
    const w = qrWifi(c.text);
    copyTextPlain(w?.password || c.text).then(() => toast('已复制二维码里的内容'), (err: AppError) => toast(err.message, { icon: 'copy' }));
    return;
  }
  const oc = t.closest<HTMLElement>('[data-ocr]');
  if (oc) {
    const d = S.detail;
    if (!d) return;
    if (oc.dataset.ocr === 'copy') {
      copyTextPlain(d.ocrText ?? '').then(() => toast('已复制图中文字'), (err: AppError) => toast(err.message, { icon: 'copy' }));
      return;
    }
    if (oc.dataset.ocr === 'translate') return doTranslate(d.id);
    // 先改成“识别中…”并收起操作；之后的 record-updated 按真实状态重绘，失败时重取一次还原
    const block = oc.closest('.ocr-block')!;
    block.querySelector('.muted')!.textContent = '识别中…';
    block.querySelector<HTMLElement>('.ocr-actions')!.hidden = true;
    block.querySelector<HTMLElement>('summary')!.focus({ preventScroll: true });
    const cur = S.records.get(d.id);
    if (cur) pmeta.innerHTML = metaHTML({ ...cur, ocrState: 0 }, d);
    reocr(d.id).then((changed) => {
      if (d.ocrState !== 1 && d.ocrState !== 2) return;
      if (invalidateRecordTranslation(d.id, changed, trReq, trs, packOwner)) ++packSeq;
      if (changed) {
        details.delete(d.id);
        scheduleUpdatedPaint(undefined, true);
      }
      if (bodyFor === d.id) refreshOcr(d.id);
    }).catch((err: AppError) => {
      toast(err.message);
      if (bodyFor === d.id) refreshOcr(d.id);
    });
    return;
  }
  // 译文区块：复制译文不进历史；重新翻译失败时保留旧译文。
  const tb = t.closest<HTMLElement>('[data-tr]'), tid = S.detail?.id;
  if (tb && tid !== undefined) {
    if (tb.dataset.tr === 'settings') return openTrSettings();
    if (tb.dataset.tr === 'again' || tb.dataset.tr === 'switch') {
      const read = (key: string) => tb.closest('.tr-block')?.querySelector<HTMLSelectElement>(`[data-${key}]`)?.value;
      const pair = requestLanguages(read('source'), read('target'), trReq.get(tid));
      return doTranslate(tid, true, tb.dataset.engine as Engine | undefined, pair.source, pair.target);
    }
    const tr = trOf(tid);
    if (tr) copyTextPlain(tr.text).then(() => toast('已复制译文'), (err: AppError) => toast(err.message, { icon: 'copy' }));
    return;
  }
  const play = t.closest<HTMLElement>('[data-play]');
  if (play) {
    const d = S.detail, v = d?.video;
    if (!d || !v?.src) return;
    const wh = v.w && v.h ? ` width="${v.w}" height="${v.h}"` : '';
    play.insertAdjacentHTML('afterend', `<video src="${esc(v.src)}" controls playsinline preload="auto" aria-label="${esc(d.title)}"${wh}></video>`);
    const vid = play.nextElementSibling as HTMLVideoElement;
    play.remove();
    // 容器认得但解码不了（例如 mov 里的 ProRes）：换回封面并说明；已切走的旧正文不管
    vid.addEventListener('error', () => {
      const fig = vid.closest('figure');
      if (!vid.isConnected || !fig) return;
      const had = document.activeElement === vid;
      fig.outerHTML = videoHTML(d, true);
      // 焦点随 <video> 一起消失会落到 body：交还搜索框
      if (had) q.focus({ preventScroll: true });
    }, { once: true });
    // WebKit 在这里不会用空格切换播放；Enter 由 keymap 让给 video，不复制
    vid.addEventListener('keydown', (e) => {
      if (e.key !== ' ') return;
      e.preventDefault();
      // 按住空格不反复切换
      if (e.repeat) return;
      if (vid.paused) vid.play().catch(() => {});
      else vid.pause();
    });
    // 同步调用，仍在用户手势内；被拒绝（自动播放策略等）时留给用户点控件
    vid.play().catch(() => {});
    vid.focus();
    return;
  }
});

// 非行区域不弹 WebView 原生菜单（含“重新加载”）；输入框保留系统的编辑菜单
win.addEventListener('contextmenu', (e) => {
  if (!(e.target as Element).closest('input, textarea')) e.preventDefault();
});
// 跟随系统切深浅色时整体一次切换，不让各元素按各自的过渡渐变（M16 规则 5）
matchMedia('(prefers-color-scheme: light)').addEventListener('change', () => {
  if (root.dataset.theme) return;
  root.setAttribute('data-theme-switching', '');
  // 先让“关过渡”生效，再由新的配色 token 重算样式
  void root.offsetWidth;
  requestAnimationFrame(() => root.removeAttribute('data-theme-switching'));
});
// 列数随轨道宽度变，一帧内的多次 resize 只重排一次频谱
let spRaf = 0;
addEventListener('resize', () => {
  renderTabs(true);
  paintRows();
  paintSpectrumSel(false);
  moveInd({ instant: true });
  if (!spRaf) spRaf = requestAnimationFrame(() => {
    spRaf = 0;
    renderSpectrum();
  });
});
setInterval(() => {
  if (S.shown && !menuOpen() && !S.removing.size) {
    // 跨午夜时分组标题也要更新；选中项不变时 renderPreview 不重取详情（bodyFor）
    renderList();
    renderSpectrum();
  }
}, 60e3);

renderTabs(true);
renderSpectrum();
renderList();
// 面板窗口从没上过屏时 WebKit 不推进动画时钟：启动时设主题、材质、data-native-fade（开发版还有样式表晚到）
// 引起的过渡都停在第 0 帧，第一次唤起才开始播——内容先透明、菜单露出来，看上去是一块白闪一下。
// 这些过渡本来就不该播，就绪前直接走完，首次唤起与之后一致（AC-M04-09）；之后每次唤起的进入过渡在 shown() 里另起，不受影响
for (const a of document.getAnimations()) if (a instanceof CSSTransition) a.finish();
// 列表已渲染好，后端这时才允许面板上屏：启动后网页就绪前按的快捷键 / 托盘 / 首次启动在这里补显示，
// 用户看到的第一帧就是完整列表，不会先空白再出现
void frontendReady().catch((e: AppError) => info(`frontend_ready 失败：${e?.message || e}`));
// 应用是被激活链接拉起来的：那时面板还没订阅事件，这里补取一次
if (!isMas) activateFromLink();
void document.fonts?.ready.then(() => {
  renderTabs(true);
  moveInd({ instant: true });
  paintSpectrumSel(false);
});
