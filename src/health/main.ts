// 健康管家浮层页面（M30）：收视图、跑帧、按钮与点击、拖芽、把能点的矩形报给后端。画面在 scene.ts。
// 没有东西可画、也没有动画在跑时停掉 requestAnimationFrame，下一次视图来了再开；帧率按 draw.ts 的 frameRate 两档节流。
import './health.css';
import { healthAction, healthHitRects, healthReady, healthSproutX, onHealthView } from '../api/health';
import { error as logError } from '../api/log';
import { DRAG_PX, frameRate, sproutFrac } from './draw';
import { apply, current, drink, env, frame, plant, resize, restCleared } from './scene';

addEventListener('error', (e) => void logError(`健康管家浮层页错误：${e.message}`));
addEventListener('unhandledrejection', (e) => void logError(`健康管家浮层页未处理的拒绝：${String(e.reason)}`));

const $ = (id: string) => document.getElementById(id) as HTMLElement;

/* ---------- 深浅色、减少动态效果：跟着窗口与系统变 ---------- */
const darkQ = matchMedia('(prefers-color-scheme: dark)'), reduceQ = matchMedia('(prefers-reduced-motion: reduce)');
const syncEnv = () => { env.dark = darkQ.matches; env.reduce = reduceQ.matches; wake(); };
darkQ.addEventListener('change', syncEnv);
reduceQ.addEventListener('change', syncEnv);
addEventListener('resize', () => { resize(); wake(); });

/* ---------- 帧 ---------- */
let raf = 0, lastDraw = 0, busy = false;
function loop(now: number) {
  const fps = frameRate(current(), busy);
  // 留 4 ms 余量：60 Hz 屏上 30 fps 隔一帧画一次，不会被抖动挤成 20
  if (now - lastDraw < 1000 / fps - 4) { raf = requestAnimationFrame(loop); return; }
  const dt = Math.min(0.15, (now - lastDraw) / 1000);
  lastDraw = now;
  const f = frame(dt);
  busy = f.busy;
  reportHits();
  raf = f.drawn || f.busy ? requestAnimationFrame(loop) : 0;
}
function wake() {
  if (raf) return;
  lastDraw = performance.now() - 1000 / 30;
  raf = requestAnimationFrame(loop);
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

/* ---------- 按钮与点击 ---------- */
function rest(a: 'restDone' | 'restSnooze') { restCleared(); wake(); void healthAction(a); }
function drinkAt(x: number, y: number) { drink(x, y); wake(); void healthAction('drink'); }
$('restDone').onclick = () => rest('restDone');
$('restSnooze').onclick = () => rest('restSnooze');
$('waterDone').onclick = () => { const r = $('waterPill').getBoundingClientRect(); drinkAt(r.left + r.width / 2, r.top); };
$('waterSnooze').onclick = () => void healthAction('waterSnooze');
$('hitDrop').onclick = (e) => drinkAt(e.clientX, e.clientY);
$('hitPuddle').onclick = (e) => drinkAt(e.clientX, e.clientY);

/* 芽：点一下 = 喝了；按住拖超过 DRAG_PX = 沿底边挪（只横向），松手记住。按着键时后端保持这扇窗接收指针，拖出芽外也不断 */
{
  const hp = $('hitPlant');
  let down: { x: number; from: number; moved: boolean } | null = null;
  const end = () => { down = null; hp.classList.remove('grabbing'); };
  hp.addEventListener('pointerdown', (e) => { down = { x: e.clientX, from: plant.x, moved: false }; hp.setPointerCapture(e.pointerId); });
  hp.addEventListener('pointermove', (e) => {
    if (!down) return;
    if (!down.moved && Math.abs(e.clientX - down.x) > DRAG_PX) { down.moved = true; hp.classList.add('grabbing'); }
    if (down.moved) { plant.drag(down.from + e.clientX - down.x); wake(); }
  });
  hp.addEventListener('pointerup', (e) => {
    if (down?.moved) void healthSproutX(sproutFrac(plant.drop(), plant.width()));
    else if (down) drinkAt(e.clientX, e.clientY);
    end();
  });
  hp.addEventListener('pointercancel', () => { if (down?.moved) void healthSproutX(sproutFrac(plant.drop(), plant.width())); end(); });
}

resize();
syncEnv();
void onHealthView((p) => { apply(p); wake(); }).then(() => healthReady());
