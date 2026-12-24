// 健康管家浮层页面（M35 规则 7、12）：收视图、跑帧、按钮与点击、拖芽、把能点的矩形报给后端。画面在 scene.ts。
// 没有东西可画、也没有动画在跑、或窗口藏着（前台全屏、截图）时停掉 requestAnimationFrame，下一次视图来了或重新上屏再开；帧率按 draw.ts 的 frameRate 两档节流。
import './health.css';
import { healthAction, healthHitRects, healthPreviewEnd, healthReady, healthSproutX, onHealthPreview, onHealthShown, onHealthView, type HealthPreview } from '../api/health';
import type { HealthPayload, RestStyle, WaterStyle } from '../api/types';
import { error as logError } from '../api/log';
import { DRAG_PX, frameRate, frameWait, keepDrawing, PREVIEW_MAX, previewView, sproutFrac } from './draw';
import { apply, current, drink, env, frame, plant, resize, restCleared } from './scene';

addEventListener('error', (e) => void logError(`健康管家浮层页错误：${e.message}`));
addEventListener('unhandledrejection', (e) => void logError(`健康管家浮层页未处理的拒绝：${String(e.reason)}`));

const $ = (id: string) => document.getElementById(id) as HTMLElement;

/* ---------- 深浅色、减少动态效果：跟着窗口与系统变 ---------- */
const darkQ = matchMedia('(prefers-color-scheme: dark)'), reduceQ = matchMedia('(prefers-reduced-motion: reduce)');
const syncEnv = () => { env.dark = darkQ.matches; env.reduce = reduceQ.matches; wake(); };
darkQ.addEventListener('change', syncEnv);
reduceQ.addEventListener('change', syncEnv);
addEventListener('xpaste-language-changed', redraw);
addEventListener('resize', () => { resize(); redraw(); });
/** 跟光标换到缩放不同、逻辑尺寸一样的屏（M35 规则 10）不一定有 resize：DPR 变了也重设画布 */
const watchDpr = () => matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener('change', () => { resize(); redraw(); watchDpr(); }, { once: true });
watchDpr();

/* ---------- 帧 ---------- */
let raf = 0, lastDraw = 0, busy = false;
/** 窗口在屏上（只听后端 `health-shown`，就绪前当作在）：前台全屏、截图时藏着就不画，重新上屏接着画（M35 规则 16）。
 * 不看 document.visibilityState：系统万一把显示着的浮层报成 hidden，提醒就永远不画了 */
let shown = true;
function loop(now: number) {
  if (!shown) { raf = 0; return; }
  const fps = frameRate(current(), busy);
  const wait = frameWait(now, lastDraw, fps);
  if (wait > 0) { raf = window.setTimeout(() => { raf = requestAnimationFrame(loop); }, wait); return; }
  const dt = Math.min(0.15, (now - lastDraw) / 1000);
  lastDraw = now;
  const f = frame(dt);
  busy = f.busy;
  reportHits();
  raf = keepDrawing(f, shown) ? requestAnimationFrame(loop) : 0;
}
function wake() {
  if (raf || !shown) return;
  lastDraw = performance.now() - 1000 / 30;
  raf = requestAnimationFrame(loop);
}
/** resize 清空了画布：等着的那一帧（rAF 或 frameWait 的定时器，`raf` 是哪种都有可能）作废，当场重画，免得空白近 100 ms */
function redraw() {
  clearTimeout(raf); cancelAnimationFrame(raf); raf = 0;
  wake();
}

/* ---------- 能点的矩形：变了才报 ---------- */
type R = [number, number, number, number];
let sent: R[] = [];
/** 芽随风摆、牌子贴着水面走，差这点不重报 */
const EPS = 4;
function reportHits() {
  const rects: R[] = [];
  for (const id of ['restPill', 'waterPill', 'hitDrop', 'hitPuddle', 'hitPlant']) {
    const el = $(id);
    if (el.hidden || (el.classList.contains('pill') && !el.classList.contains('on'))) continue;
    const b = el.getBoundingClientRect();
    rects.push([b.left, b.top, b.width, b.height]);
  }
  const same = rects.length === sent.length && rects.every((r, i) => r.every((v, k) => Math.abs(v - sent[i][k]) < EPS));
  if (same) return;
  sent = rects;
  void healthHitRects(rects);
}

/* ---------- 样式预览（设计 4.7）：本地演一段，不调 healthAction，不改真实计时和杯数 ---------- */
/** 最近一次真实载荷：预览期间照收，结束时摆回去 */
let real: HealthPayload = { view: { rest: null, water: null, cups: 0 }, restStyle: 'tide', waterStyle: 'sprout', sproutX: null };
/** 正在预览：演了几秒（拖芽时不走） */
let pv: (HealthPreview & { t: number }) | null = null, pvTimer = 0, pvAt = 0;
/** 拖芽中：预览的 15 秒不计 */
let held = false;
/** 预览盖在真实画面上：只换掉预览的那一种，另一种照真实的画 */
function previewPayload(p: HealthPreview & { t: number }): HealthPayload {
  const v = previewView(p.kind, p.t, real.view.cups);
  return p.kind === 'rest'
    ? { ...real, view: { ...real.view, rest: v.rest }, restStyle: p.style as RestStyle }
    : { ...real, view: { ...real.view, water: v.water }, waterStyle: p.style as WaterStyle };
}
function previewTick() {
  if (!pv) return;
  const now = performance.now();
  if (!held) pv.t += (now - pvAt) / 1000;
  pvAt = now;
  if (pv.t >= PREVIEW_MAX) return endPreview();
  apply(previewPayload(pv));
  wake();
}
function startPreview(p: HealthPreview) {
  pv = { ...p, t: 0 };
  pvAt = performance.now();
  clearInterval(pvTimer);
  pvTimer = window.setInterval(previewTick, 100);
  previewTick();
}
/** 点了牌子上任一按钮、点了水珠 / 水洼 / 芽或满 15 秒：摆回真实视图，后端按真实视图定显隐 */
function endPreview() {
  if (!pv) return;
  pv = null;
  clearInterval(pvTimer);
  apply(real);
  wake();
  void healthPreviewEnd();
}

/* ---------- 按钮与点击：预览中一律只结束预览 ---------- */
function rest(a: 'restDone' | 'restSnooze') { if (pv) return endPreview(); restCleared(); wake(); void healthAction(a); }
function drinkAt(x: number, y: number) { if (pv) return endPreview(); drink(x, y); wake(); void healthAction('drink'); }
$('restDone').onclick = () => rest('restDone');
$('restSnooze').onclick = () => rest('restSnooze');
$('waterDone').onclick = () => { const r = $('waterPill').getBoundingClientRect(); drinkAt(r.left + r.width / 2, r.top); };
$('waterSnooze').onclick = () => (pv ? endPreview() : void healthAction('waterSnooze'));
$('hitDrop').onclick = (e) => drinkAt(e.clientX, e.clientY);
$('hitPuddle').onclick = (e) => drinkAt(e.clientX, e.clientY);

/* 芽：点一下 = 喝了；按住拖超过 DRAG_PX = 沿底边挪（只横向），松手记住。按着键时后端保持这扇窗接收指针，拖出芽外也不断。
 * 预览里拖动照样保存（摆位置的主要入口） */
{
  const hp = $('hitPlant');
  let down: { x: number; from: number; moved: boolean } | null = null;
  const end = () => { down = null; held = false; hp.classList.remove('grabbing'); };
  const save = () => {
    const x = sproutFrac(plant.drop(), plant.width());
    real = { ...real, sproutX: x };
    void healthSproutX(x);
  };
  hp.addEventListener('pointerdown', (e) => { down = { x: e.clientX, from: plant.x, moved: false }; hp.setPointerCapture(e.pointerId); });
  hp.addEventListener('pointermove', (e) => {
    if (!down) return;
    if (!down.moved && Math.abs(e.clientX - down.x) > DRAG_PX) { down.moved = held = true; hp.classList.add('grabbing'); }
    if (down.moved) { plant.drag(down.from + e.clientX - down.x); wake(); }
  });
  hp.addEventListener('pointerup', (e) => {
    if (down?.moved) save();
    else if (down) drinkAt(e.clientX, e.clientY);
    end();
  });
  // 指针被系统收走（pointercancel），或捕获丢了（lostpointercapture，pointerup 之后也会来一次，那时 down 已清）：拖着的就地放下，别卡在拖动里
  const cancel = () => { if (down?.moved) save(); end(); };
  hp.addEventListener('pointercancel', cancel);
  hp.addEventListener('lostpointercapture', cancel);
}

resize();
syncEnv();
void Promise.all([
  onHealthView((p) => {
    real = p;
    if (pv) previewTick();
    else { apply(p); wake(); }
  }),
  onHealthPreview(startPreview),
  onHealthShown((s) => { shown = s; wake(); }),
]).then(() => healthReady());
