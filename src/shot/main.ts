// 截图遮罩页面（shot.html），每块显示器一个窗口。结构对照原型 docs/specs/2026-10-28-截图与录屏-原型.html：
// 状态 S、update / place、指针与键盘处理。坐标为本块屏的逻辑像素，冻结帧与标注 canvas 为物理像素。
import './shot.css';
// 拼音原样上屏去掉分隔空格（文字标注、卡片原文框，见 ime.ts）
import '../ime';
import {
  onShotBegin, onShotClaim, onShotEnd, onShotTranslateDelta, recStart, shotAlive, shotCancel, shotClaim, shotCopyText, shotDismiss, shotEditCard, shotEditClip, shotEngines,
  shotFinish, shotFrame, shotLongStart, shotQr, shotReady, shotTranslateAgain, shotTyping, type BeginPayload, type ShotAction, type ShotClip, type ShotOutcome,
} from '../api/shot';
import { copyTextPlain, openUrl } from '../api/commands';
import { error as logError, info } from '../api/log';
import type { AppError, Engines, QrCode } from '../api/types';
import { qrOpenable } from '../qr';
import { cardInner, type CardState } from '../card/view';
import { otherEngine, staleDelta, type Engine } from '../translate';
import { badgePos, hit, loupePos, norm, outputSize, placeBar, placeCard, resize, type Handle, type Rect } from './geom';
import { COLORS, drawObj, FONT, nextStep, type Obj, type Tool } from './ink';
import { cropPixels, loupeTile, type PixelRect, type Size } from './pixels';
import { shotKey } from './keys';

// 遮罩页出错时整个截图会静默失败：报错写进日志（只记消息，不含截图内容）
addEventListener('error', (e) => void logError(`遮罩页错误：${e.message}`));
addEventListener('unhandledrejection', (e) => void logError(`遮罩页未处理的拒绝：${String(e.reason)}`));

const ICON = {
  rect: '<rect x="4" y="5.5" width="16" height="13" rx="2"/>',
  ellipse: '<ellipse cx="12" cy="12" rx="8.5" ry="6.5"/>',
  arrow: '<path d="M5.5 18.5 18 6"/><path d="M10 5.5h8.5V14"/>',
  pen: '<path d="M15.5 4.5l4 4L9 19l-5 1 1-5z"/><path d="M13 7l4 4"/>',
  mosaic: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M4 9.3h16M4 14.6h16M9.3 4v16M14.6 4v16"/><path d="M4.5 4.5h4.8v4.8H4.5zM14.6 9.3h4.9v5.3h-4.9zM9.3 14.6h5.3v4.9H9.3z" fill="currentColor" stroke="none"/>',
  text: '<path d="M5 7V5h14v2"/><path d="M12 5v14"/><path d="M9 19h6"/>',
  step: '<circle cx="12" cy="12" r="8.5"/><path d="M10.6 9.4 12.6 8v8"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
  redo: '<path d="m15 14 5-5-5-5"/><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13"/>',
  translate: '<path d="M3.6 6h8.4M7.8 4.2V6M10.4 6c-.8 3.6-3 6.2-6.2 7.8M6.2 9.1c1.1 2 2.8 3.5 4.8 4.3"/><path d="m12.6 19.8 3.6-9 3.6 9M13.9 16.8h4.6"/>',
  // 改字：T 和一支笔（24 视框，同原型的 20 视框放大）
  edit: '<path d="M4.8 6.6V4.8h10.8v1.8M10.2 4.8v10.8M7.8 15.6h4.8"/><path d="m14.6 19.1 5.6-5.6 1.8 1.8-5.6 5.6-2.4.6z"/>',
  long: '<rect x="6" y="3.5" width="12" height="17" rx="2"/><path d="M12 7.5v9M9.6 9.9 12 7.5l2.4 2.4M9.6 14.1 12 16.5l2.4-2.4"/>',
  ocr: '<path d="M4 8V5.5A1.5 1.5 0 0 1 5.5 4H8M16 4h2.5A1.5 1.5 0 0 1 20 5.5V8M20 16v2.5a1.5 1.5 0 0 1-1.5 1.5H16M8 20H5.5A1.5 1.5 0 0 1 4 18.5V16"/><path d="M8 9h8M8 12h8M8 15h5"/>',
  save: '<path d="M12 4v11"/><path d="m7 10 5 5 5-5"/><path d="M5 20h14"/>',
  close: '<path d="M6 6l12 12M18 6 6 18"/>',
  qr: '<rect x="4" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.2"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.2"/><path d="M13.5 13.5h2.5v2.5M20 13.5V20h-6.5"/>',
  open: '<path d="M13 5h6v6M19 5l-7.5 7.5M17 14v3.5a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 5 17.5v-9A1.5 1.5 0 0 1 6.5 7H10"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2"/><path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2"/>',
  pin: '<path d="M9 3.5h6l-.8 6.2 3.3 3.3h-11l3.3-3.3z"/><path d="M12 13v7.5"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  speaker: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11"/>',
  speakerOff: '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="m16 9.5 5 5M21 9.5l-5 5"/>',
  mic: '<rect x="9" y="3.5" width="6" height="10.5" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>',
  micOff: '<rect x="9" y="3.5" width="6" height="10.5" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/><path d="M4 4l16 16"/>',
};
type Icon = keyof typeof ICON;
const svg = (n: Icon) =>
  `<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON[n]}</svg>`;

const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector<T>(s)!;
const clamp = (v: number, a: number, b: number) => Math.min(Math.max(v, a), b);
const isMac = /Mac/.test(navigator.userAgent);
const MODK = isMac ? '⌘' : 'Ctrl';
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const mk = (w: number, h: number) => Object.assign(document.createElement('canvas'), { width: w, height: h });
const inside = (x: number, y: number, r: Rect | null) => !!r && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;
const restart = (el: HTMLElement, cls: string) => { el.classList.remove(cls); void el.offsetWidth; el.classList.add(cls); };

const ov = $('#ov'), frozen = $<HTMLCanvasElement>('#frozen'), ink = $<HTMLCanvasElement>('#ink'), ic = ink.getContext('2d')!;
const cut = $('#cut'), badge = $('#badge'), loupe = $('#loupe'), lc = $<HTMLCanvasElement>('#lc').getContext('2d')!, linfo = $('#linfo');
const tb = $('#tb'), sub = $('#sub'), busy = $('#busy'), hint = $('#hint'), gx = $('#gx'), gy = $('#gy');
const qrChip = Object.assign(document.createElement('div'), { className: 'qrchip', hidden: true });
ov.append(qrChip);
const toastEl = $('#toast'), toastLead = $('#toastLead'), toastMsg = $('#toastMsg'), count = $('#count');

const tools = (): [Tool, string][] => [['rect', '矩形'], ['ellipse', '椭圆'], ['arrow', '箭头'], ['pen', '画笔'], ['mosaic', '马赛克'], ['text', '文字'], ['step', '序号']];
const colorNames = () => ['红', '橙', '绿', '蓝', '紫', '白'];
/** 动作完成后提示条停留多久再退出截图 */
const TOAST_MS = 1600;

/** `countdown`：录屏倒计时（M24）；倒计时结束到后端结束会话之间为 `done`；`card`：译文卡片（M26 规则 5） */
type Phase = 'off' | 'idle' | 'selected' | 'countdown' | 'busy' | 'card' | 'done';
type Drag =
  | { k: 'new'; x0: number; y0: number; moved: boolean }
  | { k: 'move' | 'resize'; h?: Handle; s: Rect; x0: number; y0: number }
  | { k: 'draw' };
type Editing = { el: HTMLElement; x: number; y: number; color: string; size: 0 | 1 | 2 };

const S = {
  gen: 0, index: 0, scale: 1, rects: [] as Rect[],
  phase: 'off' as Phase,
  /** 光标在这块屏上（其他屏只显示蒙层） */
  here: false,
  snap: null as Rect | null, sel: null as Rect | null, drag: null as Drag | null,
  tool: null as Tool | null, color: 0, size: 1 as 0 | 1 | 2,
  objs: [] as Obj[], redo: [] as Obj[], cur: null as Obj | null, editing: null as Editing | null,
  mx: 0, my: 0, barY: 0,
  /** 设置“保存截图时同时复制”（只影响工具栏提示） */
  saveCopy: true,
  /** 另一块屏正在识别文字：这块屏不能再框选 */
  locked: false,
  /** 截图（M23）、选录屏区域（M24）或框选改字（主按钮是“改字”，其余同截图） */
  mode: 'shot' as BeginPayload['mode'],
  /** 改字可用：有“改字”按钮和 E */
  edit: false,
  /** 框选改字时的“用刚复制的图” */
  clip: null as ShotClip | null,
  /** 本次录屏的系统声音、麦克风开关；麦克风为 null 表示本机不支持（macOS 15 以下） */
  sys: false, mic: null as boolean | null,
  /** 录屏输出缩放与帧率（设置“录屏清晰度”“录屏帧率”），尺寸标签显示输出像素（M24 规则 3） */
  recScale: 1, fps: 30,
};
let W = innerWidth, H = innerHeight, tc = '#FFB84D';
let native = false, pixels: Size = [0, 0];
let tile: { x: number; y: number; canvas: HTMLCanvasElement } | null = null;
let tilePending = false;
type Mosaic = {
  key: string; rect: PixelRect; size: Size; ready: Promise<boolean>;
  finish: (ok: boolean) => void; canvas?: HTMLCanvasElement;
};
let mosaic: Mosaic | null = null, fetching: Mosaic | null = null;
const small = mk(0, 0);
let loadingGen = 0, endedThrough = 0, inkRevision = 0;
let thumbUrl = '', toastT = 0, endT = 0, cdT = 0;
/** 本屏已调用 shot_ready 的代数：只有已上屏的屏发心跳 */
let readyGen = 0;
/** 进行中的截图翻译：kind `done` 收完（可复制）；engine 为翻译方式标签，出第一段前先按设置猜；
 *  seq 每次换用加一，迟到的结果按它丢弃；回到选区或开始新的一次时为 null */
type ShotTr = Exclude<CardState, { kind: 'blocked' }> & { gen: number; seq: number; want?: Engine };
let tr: ShotTr | null = null;
let trSeq = 0;
/** 两种翻译方式能不能用，每次按 T 取一次（M26 规则 16） */
let engines: Engines | null = null;

/* 译文卡片（M26 规则 5、16）：第一段译文到达（或识别后翻译失败）时出现，定一次位置后只变高；内容由 cardInner 生成 */
const card = document.createElement('div');
card.className = 'card';
card.hidden = true;
card.setAttribute('role', 'dialog');
card.setAttribute('aria-label', '译文');
addEventListener('xpaste-language-changed', () => {
  card.setAttribute('aria-label', '译文');
  if (S.phase === 'off') return;
  S.editing?.el.setAttribute('aria-label', '标注文字');
  buildBar();
  paintHint();
  if (S.clip) buildClip(S.clip);
  renderCard();
  update();
});
ov.appendChild(card);
const cardBody = () => card.querySelector<HTMLElement>('.c-body');

async function readRegion(gen: number, rect: PixelRect, size: Size) {
  const f = await shotFrame(gen, size, rect);
  if (!live(gen)) throw new Error('截图已结束');
  return new ImageData(f.rgba, f.w, f.h);
}

async function begin(p: BeginPayload) {
  // 推送与主动拉取都会到；代数单调递增，迟到的旧载荷也不能拿旧帧重开
  if (p.generation <= Math.max(S.gen, endedThrough)) return;
  const gen = (S.gen = p.generation);
  const t0 = performance.now();
  // 旧会话可能在淡出或等待像素，不能让旧画面重新上屏。
  release();
  qrInvalidate();
  loadingGen = gen;
  S.index = p.index;
  S.locked = false;
  const [w, h] = p.pixels;
  native = p.native;
  pixels = p.pixels;
  // 原生底图在事件发出前已装好。Windows 和原生安装失败时仍先画完冻结图再上屏。
  if (!native) {
    const f = await shotFrame(gen, pixels);
    if (gen !== loadingGen) return;
    frozen.width = w;
    frozen.height = h;
    frozen.getContext('2d')!.putImageData(new ImageData(f.rgba, w, h), 0, 0);
  }
  loadingGen = 0;
  const prepared = performance.now();
  W = innerWidth; H = innerHeight;
  // 缩放系数以帧与窗口的实际尺寸为准（窗口摆位与显示器缩放不一致时，坐标仍能对上冻结帧）
  let scale = p.scale;
  if (W > 0 && Math.abs(w / W - p.scale) > 0.01) {
    scale = w / W;
    void info(`shot 屏 ${p.index} 缩放不一致：载荷 ${p.scale}，帧 ${w}×${h} / 窗口 ${W}×${H}`);
  }
  Object.assign(S, {
    scale, saveCopy: p.saveCopy, mode: p.mode, edit: p.edit, clip: null, sys: p.systemAudio, mic: p.microphone, recScale: p.recScale, fps: p.recFps, rects: p.rects, phase: 'idle', here: !!p.cursor, sel: null, drag: null,
    tool: null, color: 0, size: 1, objs: [], redo: [], cur: null, editing: null,
    mx: p.cursor?.[0] ?? 0, my: p.cursor?.[1] ?? 0,
  });
  S.snap = S.here ? hit(S.rects, S.mx, S.my, W, H) : null;
  toastEl.setAttribute('data-instant', ''); toastEl.dataset.open = 'false'; void toastEl.offsetWidth; toastEl.removeAttribute('data-instant');
  document.querySelectorAll('.txt').forEach((el) => el.remove());
  tr = null;
  card.hidden = true;
  ov.dataset.mode = p.mode;
  ov.hidden = false;
  ov.classList.remove('out');
  tc = getComputedStyle(ov).getPropertyValue('--tc').trim() || tc;
  hintKey = null;
  paintHint();
  restart(hint, 'hintbar');
  setCursor();
  update();
  restart(ov, 'in');
  setTimeout(() => { if (S.gen === gen) ov.classList.remove('in'); }, 120);
  readyGen = gen;
  const ready = performance.now();
  if (!await shotReady(gen)) {
    if (gen === S.gen) release();
    return;
  }
  if ('__TAURI_INTERNALS__' in window) void info(`shot 屏 ${p.index} 原生 ${native} 底图 ${Math.round(prepared - t0)}ms 准备 ${Math.round(ready - prepared)}ms 就绪 ${Math.round(performance.now() - ready)}ms`);
  if (!live(gen)) return;
  // 卡片要读文件头，上屏之后再取，不拖慢上屏
  if (p.mode !== 'edit') return;
  const clip = await shotEditCard(gen).catch(() => null);
  if (!live(gen)) return;
  S.clip = clip;
  if (clip) buildClip(clip);
  else {
    hintKey = p.editKey;
    paintHint();
  }
  update();
}
let hintKey: string | null = null;
/** 左下角的操作提示 */
function paintHint() {
  const more = hintKey === null ? '' : `<span>先复制图片再按 ${hintKey.split(' + ').filter(Boolean).map((k) => `<kbd>${k}</kbd>`).join('') || '快捷键'} 能改原图</span>`;
  hint.innerHTML = (S.mode === 'rec' ? '<span><b>选择录制区域</b></span>' : S.mode === 'edit' ? '<span><b>框住要改的图</b></span>' : '')
    + '<span><b>单击</b>选中窗口</span><span><b>拖动</b>框选</span><span><kbd>F</kbd>全屏</span><span><kbd>Esc</kbd>退出</span>' + more;
}

/** 等本屏淡出后再撤原生底图，过期动画不影响下一次截图。 */
async function fadeOverlay(gen: number, peer = false) {
  ov.classList.add('out');
  await Promise.allSettled(ov.getAnimations().map(a => a.finished));
  if (gen !== S.gen || S.phase !== 'done') return;
  ov.hidden = true;
  if (native) void shotDismiss(gen).catch(() => logError('截图底图撤下失败'));
  if (peer) release();
}

function closeOverlay() {
  if (S.phase === 'off') return;
  const gen = S.gen;
  S.phase = 'off';
  S.editing?.el.remove();
  S.editing = null;
  void shotCancel(gen).catch(() => logError('退出截图失败')).finally(() => { if (gen === S.gen) release(); });
}

function watchOutput(gen: number, slow = false) {
  return window.setTimeout(() => {
    if (live(gen) && S.phase === 'busy') {
      void logError('截图输出超时');
      closeOverlay();
    }
  }, slow ? 120_000 : 30_000);
}

/** 遮罩隐藏后留着复用：放掉冻结帧、标注与马赛克底图的像素（5K 屏每张一百多 MB），用户的屏幕画面不留在内存里。 */
function release() {
  S.phase = 'off';
  S.drag = null;
  loadingGen = readyGen = 0;
  clearTimeout(toastT); clearTimeout(endT);
  ov.hidden = true;
  toastEl.dataset.open = 'false';
  tile = null;
  tilePending = false;
  mosaic?.finish(false);
  fetching = mosaic = null;
  small.width = small.height = 0;
  clearTimeout(cdT);
  count.hidden = true;
  for (const c of [frozen, ink]) { c.width = 0; c.height = 0; }
  S.clip = null;
  clipEl.replaceChildren();
  lc.clearRect(0, 0, 122, 122);
  if (thumbUrl) URL.revokeObjectURL(thumbUrl);
  thumbUrl = '';
}

/* 当前显示的框：选区前是吸附的窗口，拖动中和选区后是选区 */
function shownRect() {
  if (S.phase === 'idle') return S.drag?.k === 'new' && S.drag.moved ? S.sel : S.snap;
  return S.sel;
}

function update() {
  if (S.phase === 'off' || (S.phase === 'done' && !S.sel)) return;
  const r = S.scale, rect = shownRect(), d = S.drag;
  ov.dataset.phase = S.phase;
  ov.dataset.tool = S.tool ?? '';
  const c = rect ?? { x: 0, y: 0, w: 0, h: 0 };
  Object.assign(cut.style, { left: c.x + 'px', top: c.y + 'px', width: c.w + 'px', height: c.h + 'px' });
  cut.classList.toggle('none', !rect);
  cut.classList.toggle('snap', S.phase === 'idle' && !(d?.k === 'new' && d.moved));

  // 十字参考线与放大镜：选区前一直跟随光标，选区后只在调整大小时出现
  const dragging = d?.k === 'new' || d?.k === 'resize';
  // 另一块屏正在识别文字（locked）：这块屏只有蒙层
  const live = S.here && !S.locked;
  const showLoupe = live && (S.phase === 'idle' || dragging);
  gx.hidden = gy.hidden = !(live && S.phase === 'idle' && !dragging);
  gx.style.transform = `translateY(${Math.round(S.my)}px)`;
  gy.style.transform = `translateX(${Math.round(S.mx)}px)`;
  loupe.hidden = !showLoupe;
  if (showLoupe) drawLoupe(dragging ? rect : null);

  hint.hidden = S.phase !== 'idle' || !live;
  clipEl.hidden = hint.hidden || !S.clip;
  // 提示条可能折行：卡片贴在它上面
  if (!clipEl.hidden) clipEl.style.bottom = hint.offsetHeight + 26 + 'px';
  const above = place();

  // 尺寸标签：截图为物理像素，录屏为按清晰度换算的输出像素
  badge.hidden = !rect || (S.phase !== 'idle' && S.phase !== 'selected');
  if (rect && !badge.hidden) {
    const [bw, bh] = S.mode === 'rec' ? outputSize(rect.w, rect.h, S.recScale) : [Math.round(rect.w * r), Math.round(rect.h * r)];
    badge.innerHTML = `<i></i>${bw}<span class="x">×</span>${bh}${S.mode === 'rec' ? `<span class="fps">· ${S.fps} fps</span>` : ''}`;
    const b = badgePos(rect, badge.offsetWidth, above, W);
    Object.assign(badge.style, { left: b.x + 'px', top: b.y + 'px' });
  }
}

function drawLoupe(rect: Rect | null) {
  const r = S.scale, N = 15, Z = 122 / N;
  let source = frozen, x = (S.mx - N / 2) * r, y = (S.my - N / 2) * r;
  if (native) {
    // 同时最多一个小块请求。等待期间鼠标移动时只追最新位置，不能显示旧位置的像素。
    if (!tile || tile.x > Math.max(0, x) || tile.y > Math.max(0, y)
      || tile.x + tile.canvas.width < Math.min(pixels[0], x + N * r)
      || tile.y + tile.canvas.height < Math.min(pixels[1], y + N * r)) {
      loupe.hidden = true;
      if (tilePending) return;
      tilePending = true;
      const gen = S.gen, region = loupeTile(S.mx, S.my, r, pixels);
      const [tx, ty, w, h] = region;
      void readRegion(gen, region, [w, h]).then(data => {
        if (!live(gen)) return;
        const canvas = mk(w, h);
        canvas.getContext('2d')!.putImageData(data, 0, 0);
        tile = { x: tx, y: ty, canvas };
        tilePending = false;
        update();
      }).catch(() => { if (live(gen)) tilePending = false; });
      return;
    }
    source = tile.canvas;
    x -= tile.x;
    y -= tile.y;
  }
  lc.imageSmoothingEnabled = false;
  lc.fillStyle = '#000'; lc.fillRect(0, 0, 122, 122);
  lc.drawImage(source, x, y, N * r, N * r, 0, 0, 122, 122);
  lc.strokeStyle = 'rgba(255,255,255,.08)'; lc.lineWidth = 1;
  for (let i = 1; i < N; i++) { lc.beginPath(); lc.moveTo(i * Z, 0); lc.lineTo(i * Z, 122); lc.moveTo(0, i * Z); lc.lineTo(122, i * Z); lc.stroke(); }
  lc.strokeStyle = tc; lc.lineWidth = 1.5;
  lc.beginPath(); lc.moveTo(61, 0); lc.lineTo(61, 122); lc.moveTo(0, 61); lc.lineTo(122, 61); lc.globalAlpha = 0.45; lc.stroke(); lc.globalAlpha = 1;
  lc.strokeRect(7 * Z, 7 * Z, Z, Z);
  linfo.innerHTML = rect
    ? `<span>${Math.round(rect.w * r)} × ${Math.round(rect.h * r)}</span>`
    : `<span>X ${Math.round(S.mx * r)}</span><span>Y ${Math.round(S.my * r)}</span>`;
  const p = loupePos(S.mx, S.my, W, H);
  Object.assign(loupe.style, { left: p.x + 'px', top: p.y + 'px' });
}

/* —— 框选改字：“用刚复制的图”，点它或按空格直接用原图 —— */
const clipEl = document.createElement('button');
clipEl.type = 'button';
clipEl.className = 'just';
clipEl.hidden = true;
ov.appendChild(clipEl);
function buildClip(c: ShotClip) {
  clipEl.innerHTML = `<span class="j-th">${svg('edit')}</span><span class="j-tx"><b>用刚复制的图<kbd>空格</kbd></b><small>原图 ${c.w} × ${c.h}</small></span>`;
  if (!c.thumb) return;
  const img = new Image();
  img.alt = '';
  // 缩略图没了：留着图标
  img.addEventListener('load', () => { if (S.clip === c) clipEl.querySelector('.j-th')?.replaceChildren(img); });
  img.src = c.thumb;
}
clipEl.addEventListener('click', () => void useClip());
async function useClip() {
  if (S.phase !== 'idle' || S.locked || !S.clip) return;
  const gen = S.gen;
  S.phase = 'busy';
  void shotClaim({ generation: gen, index: S.index, state: 'busy' });
  const timer = watchOutput(gen);
  try {
    await shotEditClip(gen);
  } catch (e) {
    if (!live(gen)) return;
    ov.classList.remove('out');
    S.phase = 'idle';
    void shotClaim({ generation: gen, index: S.index, state: 'selected' });
    update();
    toast((e as AppError)?.message || '改字没有打开', { icon: 'close', danger: true });
    toastT = window.setTimeout(() => (toastEl.dataset.open = 'false'), 2800);
    return;
  } finally { clearTimeout(timer); }
  if (live(gen)) release();
}

/* —— 工具栏 —— */
function buildBar() {
  tb.setAttribute('aria-label', S.mode === 'rec' ? '录屏选项' : '截图工具');
  if (S.mode === 'rec') {
    // 录屏：两个声音开关只改本次（rec_start 时写回设置），麦克风在 macOS 15 以下不可用（M24）
    const micOk = S.mic !== null;
    tb.innerHTML = `<button type="button" data-act="sys" aria-pressed="${S.sys}" aria-label="录制系统声音" data-tip="录制系统声音：${S.sys ? '开' : '关'}">${svg(S.sys ? 'speaker' : 'speakerOff')}</button>`
      + `<button type="button" data-act="mic" aria-pressed="${!!S.mic}" ${micOk ? '' : 'aria-disabled="true"'} aria-label="录制麦克风" data-tip="${micOk ? `录制麦克风：${S.mic ? '开' : '关'}` : '麦克风需要 macOS 15'}">${svg(S.mic ? 'mic' : 'micOff')}</button>`
      + '<span class="sep"></span>'
      + `<button type="button" data-act="close" aria-label="取消" data-tip="取消  Esc">${svg('close')}</button>`
      + '<button type="button" class="go" data-act="start"><span class="rd"></span>开始录制<kbd>↩</kbd></button>';
    return;
  }
  tb.innerHTML = tools().map(([t, n], i) => `<button type="button" data-tool="${t}" aria-pressed="false" aria-label="${n}" data-tip="${n}  ${i + 1}">${svg(t)}</button>`).join('')
    + '<span class="sep"></span>'
    + `<button type="button" data-act="undo" aria-label="撤销" data-tip="撤销  ${MODK} Z">${svg('undo')}</button>`
    + `<button type="button" data-act="redo" aria-label="重做" data-tip="重做  ${isMac ? '⇧ ⌘ Z' : 'Ctrl Shift Z'}">${svg('redo')}</button>`
    + '<span class="sep"></span>'
    + `<button type="button" data-act="long" aria-label="长截图" data-tip="长截图  L">${svg('long')}</button>`
    + `<button type="button" data-act="ocr" aria-label="识别文字并复制" data-tip="识别文字并复制  O">${svg('ocr')}</button>`
    + `<button type="button" data-act="translate" aria-label="识别文字并翻译" data-tip="识别文字并翻译  T">${svg('translate')}</button>`
    + (S.edit ? `<button type="button" class="lab" data-act="edit" data-tip="改图上的字  E">${svg('edit')}改字</button>` : '')
    + `<button type="button" data-act="pin" aria-label="钉在屏幕上" data-tip="钉在屏幕上  P">${svg('pin')}</button>`
    + `<button type="button" data-act="save" aria-label="保存" data-tip="保存${S.saveCopy ? '并复制' : ''}  ${MODK} S">${svg('save')}</button>`
    + `<button type="button" data-act="close" aria-label="退出" data-tip="退出  Esc">${svg('close')}</button>`
    + `<button type="button" class="go" data-act="${S.mode === 'edit' ? 'edit' : 'copy'}">${S.mode === 'edit' ? '改字' : '复制'}<kbd>↩</kbd></button>`;
  syncBar();
}

function syncBar() {
  tb.querySelectorAll<HTMLElement>('[data-tool]').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.tool === S.tool)));
  tb.querySelector('[data-act="undo"]')?.setAttribute('aria-disabled', String(!S.objs.length));
  tb.querySelector('[data-act="redo"]')?.setAttribute('aria-disabled', String(!S.redo.length));
  // 长截图截的是滚动中的实时画面，带不上标注（M23 规则 13）
  const long = tb.querySelector<HTMLElement>('[data-act="long"]');
  if (long) {
    long.setAttribute('aria-disabled', String(S.objs.length > 0));
    long.dataset.tip = S.objs.length ? '长截图不带标注，先撤销标注' : '长截图  L';
  }
  if (!S.tool) { sub.innerHTML = ''; return; }
  const names = colorNames();
  const colors = S.tool !== 'mosaic'
    ? COLORS.map((c, i) => `<button type="button" class="sw" data-color="${i}" aria-pressed="${i === S.color}" aria-label="${names[i]}色" style="--c:${c}"><i></i></button>`).join('') + '<span class="sep"></span>'
    : '';
  const sizes = [0, 1, 2].map((i) => {
    const glyph = S.tool === 'text' ? `<b style="--fs:${[11, 14, 18][i]}px">A</b>` : `<i style="width:${[4, 7, 11][i]}px;height:${[4, 7, 11][i]}px"></i>`;
    const name = S.tool === 'text' ? ['小', '中', '大'][i] + '号字' : ['细', '中', '粗'][i];
    return `<button type="button" class="sz" data-size="${i}" aria-pressed="${i === S.size}" aria-label="${name}">${glyph}</button>`;
  }).join('');
  sub.innerHTML = colors + sizes;
}

/** 摆放工具栏、颜色粗细条与识别中提示；返回工具栏是否在选区上方。 */
function place(): boolean {
  const sel = S.sel, show = S.phase === 'selected' && !!sel;
  tb.hidden = !show;
  qrChip.hidden = !(show && qrCode);
  sub.hidden = !(show && S.tool);
  busy.hidden = S.phase !== 'busy';
  if (S.phase === 'busy' && sel) {
    const bw = busy.offsetWidth;
    Object.assign(busy.style, { left: clamp(sel.x + sel.w - bw, 8, W - bw - 8) + 'px', top: S.barY + 'px' });
    return false;
  }
  if (!show) return false;
  const th = tb.offsetHeight, sw = sub.hidden ? 0 : sub.offsetWidth, sh = sub.hidden ? 0 : sub.offsetHeight + 6;
  const p = placeBar(sel, { w: tb.offsetWidth, h: th }, sh, W, H);
  S.barY = p.y;
  Object.assign(tb.style, { left: p.x + 'px', top: p.y + 'px' });
  tb.classList.toggle('below-tips', p.y < 44);
  if (!qrChip.hidden) {
    const cw = qrChip.offsetWidth;
    Object.assign(qrChip.style, { left: clamp(p.x, 8, W - cw - 8) + 'px', top: Math.max(4, p.y - (p.above ? sh : 0) - qrChip.offsetHeight - 6) + 'px' });
  }
  if (!sub.hidden) {
    const btn = tb.querySelector<HTMLElement>(`[data-tool="${S.tool}"]`);
    const bx = btn ? p.x + btn.offsetLeft + btn.offsetWidth / 2 - sw / 2 : p.x;
    Object.assign(sub.style, { left: clamp(bx, 8, W - sw - 8) + 'px', top: (p.above ? p.y - sh : p.y + th + 6) + 'px' });
  }
  return p.above;
}

/** 进入选区后。`animate`：鼠标触发时工具栏浮入，键盘触发（F）即时出现（M20 原则 2）。 */
function enterSelected(animate: boolean) {
  S.phase = 'selected';
  buildBar();
  qrArm();
  update();
  tb.classList.remove('pop-in');
  if (animate) restart(tb, 'pop-in');
  // 选区只能落在一块屏内：其他屏放弃各自的选区
  void shotClaim({ generation: S.gen, index: S.index, state: 'selected' });
}

tb.addEventListener('click', (e) => {
  const b = (e.target as Element).closest<HTMLElement>('button');
  if (!b || b.getAttribute('aria-disabled') === 'true') return;
  if (b.dataset.tool) return toggleTool(b.dataset.tool as Tool, true);
  const a = b.dataset.act;
  if (a === 'undo') undo();
  else if (a === 'redo') redo();
  else if (a === 'close') closeOverlay();
  else if (a === 'sys') { S.sys = !S.sys; buildBar(); }
  else if (a === 'mic') { S.mic = !S.mic; buildBar(); }
  else if (a === 'start') startCountdown();
  else if (a === 'long') void startLong();
  else if (a) void act(a as ShotAction);
});
sub.addEventListener('click', (e) => {
  const b = (e.target as Element).closest<HTMLElement>('button');
  if (!b) return;
  if (b.dataset.color) S.color = +b.dataset.color;
  if (b.dataset.size) S.size = +b.dataset.size as 0 | 1 | 2;
  syncBar();
});
function toggleTool(t: Tool, animate: boolean) {
  commitText();
  S.tool = S.tool === t ? null : t;
  syncBar(); update();
  sub.classList.remove('pop-in');
  if (animate && !sub.hidden) restart(sub, 'pop-in');
}

/* —— 指针 —— */
ov.addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  if ((e.target as Element).closest('.bar, .txt, .card, .just, .qrchip')) return;
  const x = e.clientX, y = e.clientY;
  if (S.editing) { commitText(); if (S.tool === 'text') return; }
  if (S.phase === 'idle') {
    if (S.locked) return;
    Object.assign(S, { here: true, mx: x, my: y, snap: hit(S.rects, x, y, W, H) });
    S.drag = { k: 'new', x0: x, y0: y, moved: false };
  } else if (S.phase === 'selected') {
    const h = (e.target as HTMLElement).dataset?.h as Handle | undefined;
    if (h) S.drag = { k: 'resize', h, s: { ...S.sel! }, x0: x, y0: y };
    else if (inside(x, y, S.sel) && S.tool) { if (S.tool === 'text') e.preventDefault(); startDraw(x, y, e.shiftKey); if (!S.drag) return; }
    else if (inside(x, y, S.sel)) S.drag = { k: 'move', s: { ...S.sel! }, x0: x, y0: y };
    else return;
  } else return;
  ov.setPointerCapture(e.pointerId);
  // 拖动、调整中的选区不断变化：旧结果作废，停下后重新找（M23 规则 14）
  if (S.drag.k !== 'draw') qrInvalidate();
  update();
});

ov.addEventListener('pointermove', (e) => {
  if (S.phase !== 'idle' && S.phase !== 'selected') return;
  const x = e.clientX, y = e.clientY, d = S.drag;
  Object.assign(S, { mx: x, my: y, here: true });
  if (!d) {
    if (S.phase === 'idle' && !S.locked) S.snap = hit(S.rects, x, y, W, H);
    setCursor();
    if (S.phase === 'idle') update();
    return;
  }
  if (d.k === 'draw') return extendDraw(x, y, e.shiftKey);
  const dx = Math.round(x - d.x0), dy = Math.round(y - d.y0);
  if (d.k === 'new') {
    if (!d.moved && Math.hypot(dx, dy) > 3) d.moved = true;
    if (d.moved) S.sel = norm(d.x0, d.y0, x, y, W, H);
  } else if (d.k === 'move') {
    S.sel = { ...d.s, x: clamp(d.s.x + dx, 0, W - d.s.w), y: clamp(d.s.y + dy, 0, H - d.s.h) };
    renderInk();
  } else {
    S.sel = resize(d.s, d.h!, dx, dy, W, H);
    renderInk();
  }
  update();
});

ov.addEventListener('pointerup', () => {
  const d = S.drag;
  if (!d) return;
  S.drag = null;
  if (d.k === 'new') {
    if (!d.moved || !S.sel || S.sel.w < 4 || S.sel.h < 4) S.sel = { ...S.snap! };
    renderInk();
    enterSelected(true);
    return;
  }
  if (d.k === 'draw') finishDraw();
  else qrArm();
  update();
});

// 光标离开这块屏：选区前只留蒙层
document.documentElement.addEventListener('pointerleave', () => {
  if (S.phase !== 'idle' || S.drag) return;
  S.here = false;
  S.snap = null;
  update();
});

ov.addEventListener('dblclick', (e) => {
  if (S.phase !== 'selected' || S.tool || !inside(e.clientX, e.clientY, S.sel) || (e.target as Element).closest('.bar, .qrchip')) return;
  if (S.mode === 'rec') startCountdown();
  else void act(S.mode === 'edit' ? 'edit' : 'copy');
});
ov.addEventListener('contextmenu', (e) => { e.preventDefault(); escape(); });

function setCursor() {
  let c = 'crosshair';
  if (S.phase === 'card') c = 'default';
  else if (S.phase === 'selected') {
    const on = inside(S.mx, S.my, S.sel);
    if (S.tool) c = on ? (S.tool === 'text' ? 'text' : 'crosshair') : 'default';
    else c = on ? 'move' : 'default';
  }
  ov.style.cursor = c;
}

function selectAll() {
  if (S.locked) return;
  S.here = true;
  S.sel = { x: 0, y: 0, w: W, h: H };
  renderInk();
  if (S.phase === 'idle') enterSelected(false);
  else { qrArm(); update(); }
}

/* —— 标注 —— */
function startDraw(x: number, y: number, shift: boolean) {
  const color = COLORS[S.color], size = S.size, t = S.tool!;
  if (t === 'text') return openText(x, y);
  if (t === 'step') {
    S.objs.push({ t, color, size, x, y, n: nextStep(S.objs) });
    S.redo = []; renderInk(); syncBar(); qrArm();
    return;
  }
  S.cur = t === 'pen' || t === 'mosaic'
    ? { t, color, size, pts: [[x, y]] }
    : { t, color, size, x0: x, y0: y, x1: x, y1: y, shift };
  S.drag = { k: 'draw' };
  renderInk();
}
function extendDraw(x: number, y: number, shift: boolean) {
  const o = S.cur;
  if (!o) return;
  if (o.t === 'pen' || o.t === 'mosaic') {
    const last = o.pts[o.pts.length - 1];
    if (Math.hypot(x - last[0], y - last[1]) > 1.5) o.pts.push([x, y]);
  } else if (o.t === 'rect' || o.t === 'ellipse' || o.t === 'arrow') Object.assign(o, { x1: x, y1: y, shift });
  renderInk();
}
function finishDraw() {
  const o = S.cur;
  S.cur = null;
  if (!o) return;
  const keep = o.t === 'pen' || o.t === 'mosaic'
    || ((o.t === 'rect' || o.t === 'ellipse' || o.t === 'arrow') && (Math.abs(o.x1 - o.x0) > 2 || Math.abs(o.y1 - o.y0) > 2));
  if (keep) { S.objs.push(o); S.redo = []; qrArm(); }
  renderInk(); syncBar();
}
/** 马赛克只保留选区的小图，绘制时按物理像素对齐并禁用平滑。 */
function mosaicBase(sel: Rect) {
  const { rect } = cropPixels(sel, S.scale, pixels);
  const key = rect.join(',');
  if (mosaic?.key === key) return mosaic;
  const [, , w, h] = rect, block = 10 * S.scale;
  let finish!: (ok: boolean) => void;
  const ready = new Promise<boolean>(resolve => { finish = resolve; });
  mosaic?.finish(false);
  const job: Mosaic = { key, rect, size: [Math.ceil(w / block), Math.ceil(h / block)], ready, finish };
  mosaic = job;
  if (!fetching) void loadMosaic(job);
  return job;
}

// 一次只读一块，拖动时只保留最后的位置。跨会话的旧响应不能复用新会话的画布。
async function loadMosaic(job: Mosaic) {
  fetching = job;
  try {
    const data = native ? await readRegion(S.gen, job.rect, job.size) : null;
    if (job !== mosaic) return;
    [small.width, small.height] = job.size;
    const ctx = small.getContext('2d')!;
    if (data) ctx.putImageData(data, 0, 0);
    else ctx.drawImage(frozen, ...job.rect, 0, 0, ...job.size);
    if (ctx.isContextLost?.()) throw new Error('马赛克绘制失败');
    job.canvas = small;
    job.finish(true);
    if (data) paintInk();
  } catch {
    job.finish(false);
    if (mosaic === job) mosaic = null;
  } finally {
    if (fetching === job) {
      fetching = null;
      if (mosaic && mosaic !== job) void loadMosaic(mosaic);
    }
  }
}

function hasMosaic() {
  return S.cur?.t === 'mosaic' || S.objs.some(o => o.t === 'mosaic');
}

function renderInk() {
  inkRevision++;
  paintInk();
}

function paintInk(): boolean {
  if (!ink.width) {
    if (!S.objs.length && !S.cur) return true;
    [ink.width, ink.height] = pixels;
  }
  const r = S.scale;
  ic.save();
  try {
    ic.setTransform(1, 0, 0, 1, 0, 0);
    ic.clearRect(0, 0, ink.width, ink.height);
    if (!S.sel) return !hasMosaic();
    ic.setTransform(r, 0, 0, r, 0, 0);
    let pattern: CanvasPattern | null = null;
    if (hasMosaic()) {
      const { rect: [x, y, w, h] } = cropPixels(S.sel, r, pixels);
      const base = mosaicBase(S.sel).canvas;
      // 底图未到或图案创建失败时预览用实色覆盖，禁止导出。
      if (base && !base.getContext('2d')?.isContextLost?.()) {
        try {
          pattern = ic.createPattern(base, 'no-repeat');
          pattern?.setTransform(ic.getTransform().invertSelf().translate(x, y).scale(w / base.width, h / base.height));
        } catch { pattern = null; }
      }
    }
    ic.beginPath(); ic.rect(S.sel.x, S.sel.y, S.sel.w, S.sel.h); ic.clip();
    ic.imageSmoothingEnabled = false;
    for (const o of S.objs) drawObj(ic, o, pattern);
    if (S.cur) drawObj(ic, S.cur, pattern);
    return (!hasMosaic() || !!pattern) && !ic.isContextLost?.();
  } catch {
    // 某个笔迹抛错时，余下的马赛克也可能没有画到。
    if (hasMosaic() && S.sel && !ic.isContextLost?.()) {
      ic.setTransform(r, 0, 0, r, 0, 0);
      ic.fillStyle = '#333';
      ic.fillRect(S.sel.x, S.sel.y, S.sel.w, S.sel.h);
    }
    return false;
  } finally {
    ic.restore();
  }
}
function undo() { commitText(); const o = S.objs.pop(); if (!o) return; S.redo.push(o); renderInk(); syncBar(); qrArm(); }
function redo() { const o = S.redo.pop(); if (!o) return; S.objs.push(o); renderInk(); syncBar(); qrArm(); }

/* 文字标注：单击放置输入框，点别处或 Esc 完成；输入期间全局键位不生效 */
function openText(x: number, y: number) {
  const el = document.createElement('div');
  el.className = 'txt';
  el.contentEditable = 'plaintext-only';
  if (el.contentEditable !== 'plaintext-only') el.contentEditable = 'true';
  const color = COLORS[S.color];
  Object.assign(el.style, { left: x - 5 + 'px', top: y - 3 + 'px', fontSize: FONT[S.size] + 'px', color });
  el.setAttribute('aria-label', '标注文字');
  ov.appendChild(el);
  S.editing = { el, x, y, color, size: S.size };
  el.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Escape' || (e.key === 'Enter' && (isMac ? e.metaKey : e.ctrlKey))) { e.preventDefault(); commitText(); }
  });
  el.addEventListener('pointerdown', (e) => e.stopPropagation());
  // 系统输入法的候选窗在本进程里、组字时才出现，后端每次把它抬到遮罩之上
  el.addEventListener('compositionupdate', () => void shotTyping(true).catch(() => {}));
  el.focus();
  // 输入法候选窗层级低于遮罩，输入期间遮罩让一让；截图中途结束时后端上屏会复位
  void shotTyping(true).catch((e) => logError(`遮罩降层级失败：${String(e)}`));
}
function commitText() {
  const ed = S.editing;
  if (!ed) return;
  S.editing = null;
  void shotTyping(false).catch((e) => logError(`遮罩恢复层级失败：${String(e)}`));
  const text = ed.el.innerText.replace(/\n$/, '');
  ed.el.remove();
  if (text.trim()) { S.objs.push({ t: 'text', x: ed.x, y: ed.y, text, color: ed.color, size: ed.size }); S.redo = []; qrArm(); }
  renderInk(); syncBar();
}

/* —— 输出：选区 × 缩放系数，从冻结帧与标注合成 PNG；maxSide 给了时长边缩到不超过它（只缩不放）—— */
async function exportPng(sel: Rect, maxSide = Infinity): Promise<Blob> {
  const gen = S.gen, revision = inkRevision;
  const { rect, size } = cropPixels(sel, S.scale, pixels, maxSide);
  const [sx, sy, sw, sh] = rect, [dw, dh] = size;
  if (hasMosaic()) {
    const base = mosaicBase(sel);
    if (!await base.ready || !live(gen) || base !== mosaic || !mosaic.canvas) throw new Error('马赛克绘制失败');
  }
  const data = native ? await readRegion(gen, rect, size) : null;
  if (!live(gen)) throw new Error('截图已结束');
  // 最后一次异步读取之后重新绘制，绝不合成一次失败重绘留下的透明图层。
  if (revision !== inkRevision || !paintInk()) throw new Error('标注绘制失败');
  const out = mk(dw, dh), oc = out.getContext('2d')!;
  // 缩小时用高质量插值，码的小格不至于糊掉或丢掉
  oc.imageSmoothingEnabled = true;
  oc.imageSmoothingQuality = 'high';
  if (data) oc.putImageData(data, 0, 0);
  else oc.drawImage(frozen, sx, sy, sw, sh, 0, 0, dw, dh);
  if (ink.width) oc.drawImage(ink, sx, sy, sw, sh, 0, 0, dw, dh);
  const blob = await new Promise<Blob | null>((res) => out.toBlob(res, 'image/png'));
  if (!blob) throw { message: '截图编码失败' };
  return blob;
}

/* —— 选区里的二维码提示（M22、M23 规则 15）—— */
let qrCode: QrCode | null = null, qrT = 0, qrSeq = 0;
const QR_WAIT_MS = 300;
/** 找码用的选区图长边上限（设备像素）：整屏 5K 原尺寸编码、解码要好几秒，缩到这里码仍认得出；
 *  坐标是比例，缩放不影响高亮位置。与后端 shot_qr 的 QR_MAX_SIDE 一致 */
const QR_MAX_SIDE = 1600;

/** 选区停下 300 ms 后在本机找码；期间选区又变了、截图换了一代或已退出，结果丢弃。 */
function qrInvalidate() {
  clearTimeout(qrT);
  qrSeq++;
  qrCode = null;
  qrChip.hidden = true;
}
function qrArm() {
  qrInvalidate();
  const seq = qrSeq;
  if (S.mode !== 'shot') return;
  qrT = window.setTimeout(async () => {
    const gen = S.gen, sel = S.sel;
    if (S.phase !== 'selected' || !sel) return;
    try {
      const [first] = await shotQr(new Uint8Array(await (await exportPng({ ...sel }, QR_MAX_SIDE)).arrayBuffer()));
      if (!first || seq !== qrSeq || gen !== S.gen || S.phase !== 'selected') return;
      qrCode = first;
      const open = qrOpenable(first.text);
      qrChip.innerHTML = `${svg('qr').replace('class="ic"', 'class="ic q"')}<span class="u"></span>`
        + (open ? `<button type="button" data-q="open">${svg('open')}打开</button>` : '')
        + `<button type="button" data-q="copy">${svg('copy')}复制</button>`;
      qrChip.querySelector('.u')!.textContent = first.text.replace(/\s+/g, ' ');
      qrChip.hidden = false;
      restart(qrChip, 'pop-in');
      update();
    } catch (e) { console.debug('shot 选区找码失败', (e as AppError)?.kind); /* 什么都不显示 */ }
  }, QR_WAIT_MS);
}
qrChip.addEventListener('click', async (e) => {
  const b = (e.target as Element).closest<HTMLElement>('button');
  if (!b || !qrCode) return;
  try {
    if (b.dataset.q === 'open') await openUrl(qrCode.text.trim());
    else {
      await copyTextPlain(qrCode.text);
      const label = b.lastChild!;
      label.textContent = '已复制';
      setTimeout(() => { if (label.isConnected) label.textContent = '复制'; }, 1400);
    }
  } catch (err) {
    toast((err as AppError)?.message || '操作失败', { icon: 'close', danger: true });
    toastT = window.setTimeout(() => (toastEl.dataset.open = 'false'), 2800);
  }
});

/** 等待期间没有退出、也没有开始新的一次截图 */
const live = (gen: number) => gen === S.gen && gen > endedThrough && S.phase !== 'off';

/** 复制 / 保存 / 识别文字 / 贴图 / 翻译 / 改字。一次截图只做一个动作；识别文字、翻译期间显示进行中提示。 */
async function act(a: ShotAction) {
  if (S.phase !== 'selected' || !S.sel) return;
  commitText();
  const gen = S.gen, sel = { ...S.sel }, slow = a === 'ocr' || a === 'translate';
  busy.lastChild!.textContent = a === 'translate' ? '正在翻译…' : slow ? '正在识别文字…' : '正在准备截图…';
  if (S.drag?.k === 'draw') finishDraw();
  S.drag = null;
  S.phase = 'busy';
  if (a === 'translate') {
    const t: ShotTr = tr = { gen, seq: ++trSeq, kind: 'busy', source: '', engine: '', text: '', noAccess: false, other: null };
    // 出第一段前就失败时，标题行按设置标出方式；增量、返回值带的是实际用的方式
    void shotEngines().then((e) => { engines = e; if (tr === t) { t.engine ||= e.current; renderCard(); } }, () => {});
  }
  update();
  // 原生底图在网页下方，导出完成前保留标注，不能先淡出马赛克露出原图。
  void shotClaim({ generation: gen, index: S.index, state: 'busy' });
  const timer = watchOutput(gen, slow);
  const seq0 = tr?.seq;
  let out: ShotOutcome, blob: Blob;
  try {
    blob = await exportPng(sel);
    const bytes = new Uint8Array(await blob.arrayBuffer());
    if (!live(gen) || S.phase !== 'busy') return;
    out = await shotFinish(bytes, gen, a, S.index, sel);
  } catch (e) {
    const msg = (e as AppError)?.message || '截图处理失败';
    // 期间已按 Esc 退出；截图结束时后端中止翻译，结果丢弃。翻译中换用了：结果归换用那次
    if (!live(gen) || (e as AppError)?.reason === 'translationCancelled' || (a === 'translate' && tr && tr.seq !== seq0)) return;
    // 译文卡片已出现，或识别出文字后翻译失败：卡片上显示原因（保留已收到的部分），不能复制，
    // 可以换用另一种或关闭；不给下载语言包（M26 规则 5、16）
    if (a === 'translate' && tr && ((S.phase as Phase) === 'card' || TR_FAIL.has((e as AppError)?.kind))) return failTr(tr, e as AppError);
    // 失败：回到选区，可以重试或换个动作
    tr = null;
    ov.classList.remove('out');
    S.phase = 'selected';
    update();
    void shotClaim({ generation: gen, index: S.index, state: 'selected' });
    toast(msg, { icon: 'close', danger: true });
    toastT = window.setTimeout(() => (toastEl.dataset.open = 'false'), 2800);
    return;
  } finally { clearTimeout(timer); }
  if (!live(gen)) return;
  // 后端已结束这次截图、去开改字窗口，没有提示条
  if (a === 'edit') return release();
  if (a === 'translate') {
    // 收完：以完整译文为准（最后一段增量可能晚于返回值到达）；后端不进提示条模式，复制时才进
    if (tr && tr.seq === seq0) doneTr(tr, out);
    return;
  }
  if (a === 'copy' || a === 'save') thumbUrl = URL.createObjectURL(blob);
  const file = out.file ?? '';
  const chars = out.chars ?? 0;
  const [msg, lead]: [string, Lead] =
    a === 'copy' ? ['截图已复制，已加入历史', { thumb: thumbUrl }]
    : a === 'save' ? [out.copied ? `已保存并复制 · ${file}` : `已保存 · ${file}`, { thumb: thumbUrl }]
    : a === 'ocr' ? (chars ? [`已复制图中文字 · ${chars} 字，已加入历史`, { icon: 'check' }] : ['选区里没有识别到文字', { icon: 'ocr' }])
    : ['已钉在屏幕上 · 拖动移动，滚轮缩放，双击关闭', { icon: 'pin' }];
  succeed(gen, msg, lead);
}

/** 动作完成：后端已让遮罩鼠标穿透并交还键盘，其余部分淡出，只留提示条，随后退出。 */
function succeed(gen: number, msg: string, lead: Lead) {
  S.phase = 'done';
  void fadeOverlay(gen);
  void shotClaim({ generation: gen, index: S.index, state: 'done' });
  toast(msg, lead);
  const exit = reduced.matches ? 0 : 160;
  toastT = window.setTimeout(() => (toastEl.dataset.open = 'false'), TOAST_MS - exit);
  endT = window.setTimeout(() => { release(); void shotCancel(gen); }, TOAST_MS);
}

/* —— 译文卡片 —— */
/** 识别出文字后翻译失败时出卡片的错误类别（没配置在识别前就报，仍回到选区） */
const TR_FAIL = new Set(['translate', 'translatePack', 'translateOs']);

/** 按 tr 重画卡片内容；另一种能用时就有换用按钮，翻译中也有（M26 规则 16）。焦点与滚动位置保留。 */
function renderCard() {
  if (!tr || card.hidden) return;
  const other = engines ? otherEngine(tr.engine, engines) : null;
  // 截图遮罩不能挂系统下载确认框。允许手选原文与目标语言，复用已识别的原文重试。
  const focused = (document.activeElement as HTMLElement | null)?.dataset.act;
  const old = cardBody();
  // 原来在底部（翻译中跟着最新一段）的，换成完整译文后仍到底；否则保留滚动位置
  const atEnd = !old || old.scrollTop + old.clientHeight >= old.scrollHeight - 2, top = old?.scrollTop ?? 0;
  card.innerHTML = cardInner({ ...tr, other, shot: true });
  if (focused) card.querySelector<HTMLElement>(`[data-act="${focused}"]`)?.focus();
  const b = cardBody();
  if (b) b.scrollTop = tr.kind === 'busy' || atEnd ? b.scrollHeight : top;
}

/** 第一段译文到达（或识别后翻译失败）：工具栏与进行中提示隐藏，卡片在选区旁出现，位置只定这一次。宽 240–360。 */
function showCard() {
  const sel = S.sel!;
  S.phase = 'card';
  update(); setCursor();
  Object.assign(card.style, { width: clamp(sel.w, 240, 360) + 'px', maxHeight: '' });
  card.hidden = false;
  renderCard();
  const p = placeCard(sel, { w: card.offsetWidth, h: card.offsetHeight }, W, H);
  // 之后随内容变高，最高到屏底，超出时卡片内滚动
  Object.assign(card.style, { left: p.x + 'px', top: p.y + 'px', maxHeight: H - p.y - 8 + 'px' });
  restart(card, 'pop-in');
}

function doneTr(t: ShotTr, out: ShotOutcome) {
  Object.assign(t, { kind: 'done', text: out.text ?? '', engine: out.engine ?? t.engine });
  if (S.phase === 'busy') showCard(); else renderCard();
}

function failTr(t: ShotTr, e: AppError) {
  Object.assign(t, { kind: 'fail', error: e?.message || '翻译失败', errorKind: e?.kind });
  if (S.phase === 'busy') showCard(); else renderCard();
}

void onShotTranslateDelta((d, engine) => {
  if (tr?.kind !== 'busy' || !live(tr.gen) || staleDelta(engine, tr.want)) return;
  const placeholder = !tr.text;
  tr.text += d;
  tr.engine = engine;
  if (S.phase === 'busy') return showCard();
  if (S.phase !== 'card') return;
  if (placeholder) return renderCard();
  const b = cardBody();
  if (b) { b.append(d); b.scrollTop = b.scrollHeight; }
});

/** 用另一种重翻同一段原文，不再识别，翻译中也行（后端中止进行中的请求）；输出仍被这次翻译占着（M26 规则 16） */
async function again(engine: Engine) {
  const t = tr;
  if (!t || S.phase !== 'card') return;
  const gen = S.gen, seq = (t.seq = ++trSeq);
  t.from = card.querySelector<HTMLSelectElement>('[data-act="source"]')?.value ?? t.from;
  t.pick = card.querySelector<HTMLSelectElement>('[data-act="lang"]')?.value ?? t.pick;
  Object.assign(t, { kind: 'busy', text: '', error: undefined, errorKind: undefined, want: engine, engine: engine === 'system' ? 'system' : `openai:${engines?.model ?? ''}` });
  renderCard();
  const stale = () => tr !== t || t.seq !== seq || !live(gen);
  try {
    const out = await shotTranslateAgain(gen, engine, t.from || null, t.pick || null);
    if (!stale()) doneTr(t, out);
  } catch (e) {
    if (!stale()) failTr(t, e as AppError);
  }
}

/** 复制译文（回车或按钮）：写剪切板进历史，然后走成功收尾。 */
async function copyTranslation() {
  if (S.phase !== 'card' || tr?.kind !== 'done') return;
  const gen = S.gen, text = tr.text;
  S.phase = 'busy';
  const timer = watchOutput(gen);
  try {
    await shotCopyText(gen, text);
  } catch (e) {
    if (!live(gen)) return;
    S.phase = 'card';
    toast((e as AppError)?.message || '复制失败', { icon: 'close', danger: true });
    toastT = window.setTimeout(() => (toastEl.dataset.open = 'false'), 2800);
    return;
  } finally { clearTimeout(timer); }
  if (live(gen)) succeed(gen, `已复制译文 · ${[...text].length} 字，已加入历史`, { icon: 'check' });
}

card.addEventListener('click', (e) => {
  const b = (e.target as Element).closest<HTMLElement>('button[data-act]');
  if (!b || b.getAttribute('aria-disabled') === 'true') return;
  switch (b.dataset.act) {
    case 'close': return closeOverlay();
    case 'copy': return void copyTranslation();
    case 'retry': return void again(tr?.engine.startsWith('openai:') ? 'openai' : 'system');
    case 'switch': return void again(b.dataset.engine as Engine);
  }
});

/* —— 录屏：倒计时 3、2、1，数到 0 开始录制（M24） —— */
function startCountdown() {
  if (S.phase !== 'selected' || !S.sel) return;
  S.phase = 'countdown';
  update();
  const gen = S.gen, s = S.sel;
  Object.assign(count.style, { left: s.x + s.w / 2 - 75 + 'px', top: s.y + s.h / 2 - 75 + 'px' });
  count.hidden = false;
  let n = 3;
  const tick = () => {
    if (S.phase !== 'countdown' || gen !== S.gen) return;
    if (n === 0) { count.hidden = true; void startRecording(); return; }
    count.innerHTML = `<svg viewBox="0 0 150 150" aria-hidden="true"><circle cx="75" cy="75" r="68"/><circle class="prg" cx="75" cy="75" r="68"/></svg><b>${n}</b><small>按 Esc 取消</small>`;
    n--;
    cdT = window.setTimeout(tick, 1000);
  };
  tick();
}

/** 后端开始录屏前就结束这次截图、隐藏遮罩；这里同时淡出。失败时只有会话仍在（错误出在结束会话之前）才回到选区并提示，
 * 会话已被后端结束（开始期间按了停止、退出）时静默放掉像素。 */
async function startRecording() {
  const gen = S.gen, sel = { ...S.sel! };
  S.phase = 'done';
  ov.classList.add('out');
  try {
    await recStart({ generation: gen, index: S.index, rect: sel, systemAudio: S.sys, microphone: !!S.mic });
  } catch {
    if (!live(gen)) return;
    if (!(await shotAlive(gen).catch(() => false))) { if (live(gen)) release(); return; }
    if (!live(gen)) return;
    ov.classList.remove('out');
    S.phase = 'selected';
    update();
    toast('录屏没有开始', { icon: 'close', danger: true });
    toastT = window.setTimeout(() => (toastEl.dataset.open = 'false'), 2800);
    return;
  }
  if (live(gen)) release();
}

/* —— 长截图（M23 规则 13）：遮罩撤下，后端在选区四角显示边框、不停截这块区域并拼接，用户自己滚动 —— */
async function startLong() {
  if (S.phase !== 'selected' || !S.sel || S.mode === 'rec' || S.objs.length) return;
  commitText();
  if (S.objs.length) return;
  const gen = S.gen, sel = { ...S.sel };
  S.phase = 'done';
  update();
  ov.classList.add('out');
  try {
    await shotLongStart({ generation: gen, index: S.index, rect: sel });
  } catch (e) {
    if (!live(gen)) return;
    ov.classList.remove('out');
    S.phase = 'selected';
    update();
    toast((e as AppError)?.message || '长截图没有开始', { icon: 'close', danger: true });
    toastT = window.setTimeout(() => (toastEl.dataset.open = 'false'), 2800);
    return;
  }
  if (live(gen)) release();
}

/* —— 提示条 —— */
type Lead = { thumb?: string; icon?: Icon; danger?: boolean };
function toast(msg: string, lead: Lead) {
  clearTimeout(toastT);
  toastLead.innerHTML = lead.thumb
    ? `<img class="t-th" alt="" src="${lead.thumb}">`
    : `<span class="t-ic${lead.danger ? ' danger' : ''}">${svg(lead.icon ?? 'check')}</span>`;
  toastMsg.textContent = msg;
  toastEl.dataset.open = 'true';
}

/* —— Esc / 右键：有选区先取消选区，没有选区退出；识别文字期间也能退出 —— */
function clearSelection() {
  Object.assign(S, { phase: 'idle', sel: null, objs: [], redo: [], tool: null, drag: null, cur: null });
  S.snap = S.here ? hit(S.rects, S.mx, S.my, W, H) : null;
  renderInk(); syncBar(); setCursor(); update();
}
function escape() {
  if (S.editing) return commitText();
  if (S.phase === 'selected') return clearSelection();
  // 倒计时中右键退出遮罩，不回到选区（对计划的裁定 2）
  if (S.phase === 'idle' || S.phase === 'busy' || S.phase === 'countdown' || S.phase === 'card') closeOverlay();
}

/* —— 键盘（键位见 keys.ts） —— */
addEventListener('keydown', (e) => {
  if (e.target instanceof HTMLSelectElement) return;
  const k = shotKey(
    { key: e.key, code: e.code, mod: isMac ? e.metaKey : e.ctrlKey, shift: e.shiftKey },
    { phase: S.phase, mode: S.mode, typing: !!S.editing, edit: S.edit, clip: !!S.clip, onButton: e.target instanceof Element && !!e.target.closest('button') },
  );
  if (!k) return;
  e.preventDefault();
  switch (k.t) {
    case 'commit': return commitText();
    case 'close': return closeOverlay();
    case 'copyTranslation': return void copyTranslation();
    case 'act': return void act(k.a);
    case 'start': return startCountdown();
    case 'all': return selectAll();
    case 'clip': return void useClip();
    case 'undo': return undo();
    case 'redo': return redo();
    case 'long': return void startLong();
    case 'tool': return toggleTool(tools()[k.i][0], false);
    case 'nudge': {
      const s = S.sel;
      if (!s) return;
      S.sel = k.resize ? resize(s, 'se', k.dx, k.dy, W, H) : { ...s, x: clamp(s.x + k.dx, 0, W - s.w), y: clamp(s.y + k.dy, 0, H - s.h) };
      renderInk(); qrArm(); update();
    }
  }
});

/* —— 启动 —— */
// 别的屏有了选区：放弃这块屏的选区；正在识别文字：这块屏先不能框选；动作完成：这块屏的蒙层一起淡出，随后放掉像素
// （只有动作那块屏调 shot_cancel）
void onShotClaim((c) => {
  if (c.state === 'done') {
    endedThrough = Math.max(endedThrough, c.generation);
    if (c.generation !== S.gen || c.index === S.index) return;
    if (loadingGen === c.generation) return release();
    if (S.phase === 'off' || S.phase === 'done') return;
    S.drag = null;
    S.phase = 'done';
    void fadeOverlay(c.generation, true);
    return;
  }
  if (c.generation !== S.gen || c.index === S.index || c.generation <= endedThrough) return;
  S.locked = c.state === 'busy';
  S.here = false;
  if (S.phase === 'selected') clearSelection();
  else if (S.phase === 'idle') { S.snap = null; S.drag = null; update(); }
});
// 后端结束了这次截图（再按截图快捷键、看门狗等）：窗口已隐藏，立即放掉像素
void onShotEnd((gen) => {
  endedThrough = Math.max(endedThrough, gen);
  if (gen === S.gen) release();
});
// 心跳：已上屏期间每秒一次，后端 3 s 收不到就撤下遮罩（M23 规则 1）。事件丢了时靠心跳的返回值兜底放掉像素
setInterval(() => {
  const gen = S.gen;
  if (readyGen !== gen || S.phase === 'off') return;
  void shotAlive(gen).then((ok) => { if (!ok && gen === S.gen && S.phase !== 'off') release(); }, () => {});
}, 1000);
// 底图准备失败时收回同一代的全部遮罩。
void onShotBegin((p) => void begin(p).catch(() => {
  if (p.generation !== S.gen || p.generation <= endedThrough) return;
  void logError('截图遮罩准备失败');
  release();
  void shotCancel(p.generation);
}));
