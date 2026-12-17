// 健康管家浮层（M35 规则 5–8）的画面：canvas 上画涨潮、呼吸、水珠、芽，摆好牌子与能点的块。
// 画法逐段照设计原型（docs/specs/2026-12-16-健康管家-原型.html 的 drawTide / drawBreath / drawDrop / drawSprout / drawParts）；
// 时间换成视图里的秒数：视图每秒来一次，当作目标，画面按真实帧时间追过去（潮位 vt、芽的弹簧 pd / pv、探出 rise）。
// 提醒只在到点时出来（M35 规则 4），涨潮、芽蔫按视图里的 linger 排（自动收起那一刻涨满、蔫透）。
// 视图前后比出来的事：呼吸轮次变大 → 带一轮三次深呼吸；喝水刚出来 → 水珠在顶边凝 3 秒再掉；掉下去的水珠变多 → 抖两下掉下去溅开；
// 杯数变多 → 浇水、飘字；东西没了（处理了、“10 分钟后”、没人理自动收起）→ 退潮、光淡掉、芽缩回、水洼蒸发。
import type { HealthPayload, HealthView, RestStyle, WaterStyle } from '../api/types.ts';
import {
  blooms, breathRound, overAt, type Pending, clamp, dirtyRect, droop, dropRadius, dropRange, ease, easeOut, fmtDur, leaves, lerp, puddleDrops, type Rect, sproutPx, stale,
  tideLevel, tideTop,
} from './draw.ts';
import { type Bounds, Pond } from './fish.ts';

type Rgb = number[];
const P = Math.PI;
const $ = (id: string) => document.getElementById(id) as HTMLElement;
/** 两张画布（设计 5 性能）：wv 按 1 倍（CSS 像素）画柔的东西（潮水的两层浪、呼吸边光的渐变），CSS 拉满整窗；
 * ov 按 devicePixelRatio 画要清楚的（浪尖、碎光、气泡、刻度、鱼、呼吸贴边的细线、水珠、水洼、芽、粒子）。
 * 每帧先清掉上一帧记下的块，再画这一帧、边画边记（mark）：画面之外的地方一帧都不碰 */
type Layer = { cv: HTMLCanvasElement; ctx: CanvasRenderingContext2D; dirty: Rect[] };
const layer = (id: string): Layer => { const cv = $(id) as HTMLCanvasElement; return { cv, ctx: cv.getContext('2d')!, dirty: [] }; };
const soft = layer('wv'), sharp = layer('ov');
const ctx = sharp.ctx, sctx = soft.ctx;
/** 记下这一帧在 `l` 上画到的范围（左上、右下，逻辑像素）；宁大勿小，小了下一帧清不干净会留下拖影 */
function mark(l: Layer, x0: number, y0: number, x1: number, y1: number, pad = 4) {
  const r = dirtyRect(x0, y0, x1, y1, pad, W, H);
  if (r) l.dirty.push(r);
}
/** 窗口铺满可用区域：顶边就是菜单栏下沿，水珠挂在这里 */
const TOP = 0;
let W = 0, H = 0;
/** 真实秒，动画用 */
let T = 0;

/** 深浅色、减少动态效果（main 按 matchMedia 设） */
export const env = { dark: true, reduce: false };
const dark = () => env.dark;

const rgba = (c: Rgb, a: number) => `rgba(${c[0]},${c[1]},${c[2]},${clamp(a, 0, 1)})`;
const mix = (a: Rgb, b: Rgb, t: number) => a.map((v, i) => Math.round(lerp(v, b[i], t)));
function place(el: HTMLElement, x: number, y: number) { el.style.left = x + 'px'; el.style.top = y + 'px'; el.hidden = false; }
function hide(el: HTMLElement) { el.hidden = true; }
function floatText(x: number, y: number, text: string) {
  const f = document.createElement('div'); f.className = 'float'; f.textContent = text;
  place(f, x, y); $('hits').appendChild(f); setTimeout(() => f.remove(), 1900);
}

/** 窗口尺寸、DPR 变了（也包括浮层跟光标换到别的屏，M35 规则 10）：潮位本来就按比例、芽按 sproutX 比例重摆，
 * 鱼、水洼、涟漪按比例挪进新范围；能点的矩形由下一帧报 */
export function resize() {
  const d = devicePixelRatio || 1, kx = W ? innerWidth / W : 1, ky = H ? innerHeight / H : 1;
  W = innerWidth; H = innerHeight;
  if (kx !== 1 || ky !== 1) {
    pond.fit(kx, ky);
    for (const p of puddles) p.x *= kx;
    for (const g of rings) g.x *= kx;
  }
  // 改尺寸会清空画布，上一帧记下的块也就不用清了
  sharp.cv.width = W * d; sharp.cv.height = H * d; ctx.setTransform(d, 0, 0, d, 0, 0);
  soft.cv.width = W; soft.cv.height = H;
  sharp.dirty = []; soft.dirty = [];
  if (!dragging) plantX = sproutPx(plantFrac, W);
}

/* ---------- 视图 ---------- */
let view: HealthView = { rest: null, water: null, cups: 0 };
let restStyle: RestStyle = 'tide', waterStyle: WaterStyle = 'sprout';
let first = true;
/** 上一次看到的呼吸轮次、视图里该掉下去几颗、这次出现里已经掉下去几颗 */
let round = -1, drops = 0, fallen = 0;
/** 本地杯数：点“喝了”先加，视图跟上来时不再重复 */
let cups = 0;
/** 本页点“喝了”后的杯数和时刻：杯数比它少的视图是点之前就排着的旧视图，整个跳过，免得把水珠、牌子摆回来、
 * 后端跟上时再演一遍“+1”；3 秒还没跟上就认（跨天杯数清零） */
let pending: Pending = null;
/** 最近一次喝水提醒被看到了多久（over，从这次出现算）；视图没了也留着，芽缩回去时照着画 */
const water = { over: 0, linger: 180, repeat: 600 };
/** 收到 over 的时刻、它是不是在走：画的时候用 `overAt` 在两次视图之间连续往前推 */
const tick = { rest: { at: 0, ticking: false }, water: { at: 0, ticking: false } };

export const current = () => view;

export function apply(p: HealthPayload) {
  const v = p.view;
  const now = performance.now();
  if (stale(pending, v.cups, now)) return;
  pending = null;
  tick.rest = { at: now, ticking: !!v.rest && !!view.rest && v.rest.over > view.rest.over };
  tick.water = { at: now, ticking: !!v.water && !!view.water && v.water.over > view.water.over };
  const styleChanged = !first && p.waterStyle !== waterStyle;
  if (styleChanged) { pd = 0; pv = 0; puddles = []; D.phase = 'grow'; }
  const restChanged = p.restStyle !== restStyle;
  if (restChanged) breath = null;
  restStyle = p.restStyle; waterStyle = p.waterStyle;
  if (!dragging) { plantFrac = p.sproutX; plantX = sproutPx(plantFrac, W); }
  // 休息：到点算第 0 轮，之后每 repeat 一轮（设计 4.3）
  const r = v.rest ? breathRound(v.rest.over, v.rest.repeat) : -1;
  if (r < 0) breath = null;
  else if ((r > round || restChanged) && restStyle === 'breath') breath = { t0: T };
  round = r;
  // 喝水
  if (v.water) {
    const appeared = !view.water;
    Object.assign(water, { over: v.water.over, linger: v.water.linger, repeat: v.water.repeat });
    const n = puddleDrops(v.water.over, v.water.repeat);
    if (waterStyle === 'drop' && !env.reduce) {
      if (first || styleChanged) {
        // 页面刚起来就已经积了水：直接摆出水洼，不补演凝结和掉落
        if (n > 0) { const x = dropX() * W; puddles.push({ x, w: 0, w2: Math.min(46 + 22 * (n - 1), 150), gone: false }); }
        fallen = n;
      } else if (appeared) {
        // 刚到点：顶边先凝 3 秒，长满了再掉（M35 规则 8）
        D.phase = 'grow'; D.c0 = T; fallen = 0;
      }
    }
    drops = n;
  } else {
    for (const pu of puddles) pu.gone = true;
    drops = 0; fallen = 0; D.phase = 'grow';
  }
  if (!first && v.cups > cups) {
    // 不是在这页点的“喝了”：在牌子上方飘字
    const b = $('waterPill').getBoundingClientRect();
    cups = v.cups - 1;
    drink(b.width ? b.left + b.width / 2 : W / 2, b.width ? b.top : H / 2);
  }
  cups = v.cups;
  view = v;
  first = false;
}

/** 点了“起来了”“10 分钟后”：不等视图，先收起 */
export function restCleared() { breath = null; view = { ...view, rest: null }; }

/* ================= 休息 · 涨潮（设计 4.2） ================= */
let vt = 0;
const bubbles = Array.from({ length: 22 }, () => ({ x: Math.random(), y: Math.random(), s: 0.4 + Math.random() * 0.8, r: 1 + Math.random() * 2.2 }));
const waveY = (x: number, base: number, amp: number, ph: number) =>
  base + amp * (0.62 * Math.sin(x * 0.0055 + T * 0.8 + ph) + 0.38 * Math.sin(x * 0.0165 - T * 1.5 + ph * 2));
/** 水里的鱼（M35 规则 5）：潮位到 8%、18% 游进来，退潮时往下游、淡掉；水面就是浪尖那条线 */
const pond = new Pond((Math.random() * 2 ** 31) | 0);
let tideAmp = 0;
const tideB: Bounds = { w: 0, h: 0, level: 0, leaving: false, surface: (x) => waveY(x, H * (1 - vt), tideAmp, 0) };
function drawTide(dt: number) {
  const now = performance.now();
  const tg = view.rest ? tideLevel(overAt(view.rest.over, tick.rest.ticking, now - tick.rest.at), view.rest.linger) : 0;
  vt = tg > vt ? Math.min(tg, vt + dt * 0.08) : Math.max(tg, vt - dt * 0.16);
  if (vt !== tg) busy = true;
  if (vt < 0.0008) { pond.clear(); return; }
  drawn = true;
  const c = dark() ? [64, 168, 200] : [14, 127, 163];
  const crest = dark() ? [150, 215, 235] : [14, 127, 163];
  const level = H * (1 - vt), amp = env.reduce ? 0 : 2 + 6 * Math.min(1, vt / 0.12);
  // 水面往下这一带：浪在 wv 上（1 倍），其余在 ov 上
  const top = tideTop(level, amp);
  mark(soft, 0, top, W, H, 0); mark(sharp, 0, top, W, H, 0);
  // 后浪：更淡，错开相位，给一点纵深
  for (const [ph, a0, a1, off] of [[2.1, 0.05, 0.1, -7], [0, 0.09, 0.26, 0]]) {
    sctx.beginPath(); sctx.moveTo(0, H);
    for (let x = 0; x <= W + 8; x += 8) sctx.lineTo(x, waveY(x, level + off, amp, ph));
    sctx.lineTo(W, H); sctx.closePath();
    const g = sctx.createLinearGradient(0, level - 12, 0, H);
    g.addColorStop(0, rgba(c, a0)); g.addColorStop(1, rgba(c, a1)); sctx.fillStyle = g; sctx.fill();
  }
  // 鱼：在水里、浪尖下面；减少动态效果时没有。潮位往下退（不是两次视图间的小抖动）就算退潮
  if (env.reduce) pond.clear();
  else {
    Object.assign(tideB, { w: W, h: H, level: vt, leaving: tg < vt - 0.01 }); tideAmp = amp;
    pond.update(dt, tideB); pond.draw(ctx, tideB, dark(), c);
  }
  // 浪尖一条亮线
  ctx.beginPath();
  for (let x = 0; x <= W + 8; x += 8) { const y = waveY(x, level, amp, 0); if (x) ctx.lineTo(x, y); else ctx.moveTo(x, y); }
  ctx.strokeStyle = rgba(crest, dark() ? 0.7 : 0.55); ctx.lineWidth = 1.5; ctx.stroke();
  if (env.reduce) { drawGauge(level, c); return; }
  // 水面上的碎光
  ctx.lineCap = 'round';
  for (let i = 0; i < 18; i++) {
    const x = ((i * 211.3 + T * (14 + (i % 4) * 6) * (i % 2 ? 1 : -1)) % W + W) % W;
    const y = waveY(x, level, amp, 0) + 5 + (i % 3) * 7;
    if (y > H) continue;
    const a = 0.3 * (0.5 + 0.5 * Math.sin(T * 1.7 + i * 1.3));
    ctx.beginPath(); ctx.moveTo(x - 6 - (i % 3) * 4, y); ctx.lineTo(x + 6 + (i % 3) * 4, y);
    ctx.strokeStyle = rgba(crest, a); ctx.lineWidth = 1.2; ctx.stroke();
  }
  // 往上冒的小气泡
  if (vt > 0.04) for (const b of bubbles) {
    b.y -= b.s * 0.0012 * 60 * dt * 6; if (b.y < 0) { b.y = 1; b.x = Math.random(); }
    const y = level + (H - level) * b.y, x = b.x * W + Math.sin(T * 2 + b.x * 30) * 4;
    ctx.beginPath(); ctx.arc(x, y, b.r, 0, P * 2); ctx.strokeStyle = rgba(crest, 0.22 * b.y + 0.06); ctx.lineWidth = 1; ctx.stroke();
  }
  drawGauge(level, c);
}
/** 右边缘的潮位刻度：只画在水下 */
function drawGauge(level: number, c: Rgb) {
  const x = W - 16;
  for (let k = 1, y = H - 24; y > level + 6; k++, y -= 24) {
    const long = k % 5 === 0;
    ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x - (long ? 14 : 7), y);
    ctx.strokeStyle = rgba(dark() ? [210, 235, 245] : c, long ? 0.5 : 0.28); ctx.lineWidth = 1; ctx.stroke();
  }
  ctx.beginPath(); ctx.moveTo(x + 2, level); ctx.lineTo(x - 8, level - 5); ctx.lineTo(x - 8, level + 5); ctx.closePath();
  ctx.fillStyle = rgba(dark() ? [170, 225, 240] : c, 0.8); ctx.fill();
}

/** 休息牌子：到点后一直留着，直到点了按钮或离开电脑 */
const REST_SUB = { tide: '起来走走，潮水就退了', breath: '跟着光深呼吸，再起来走走' };
function restPill() {
  const el = $('restPill'), r = view.rest, show = !!r && r.over >= 0;
  el.classList.toggle('on', show);
  if (!r || !show) return;
  setText('restT', `已经坐了 ${fmtDur(r.sat)}`);
  setText('restS', REST_SUB[restStyle]);
  const w = el.offsetWidth, h = el.offsetHeight;
  const y = restStyle === 'tide' ? clamp(H * (1 - vt) - h - 18, 40, H - h - 20) : H - h - 28;
  place(el, W - w - 40, y);
}
function setText(id: string, s: string) { const el = $(id); if (el.textContent !== s) el.textContent = s; }

/* ================= 休息 · 呼吸（设计 4.3） ================= */
let breath: { t0: number } | null = null, va = 0;
function drawBreath(dt: number) {
  const el = $('breathPill'), due = restStyle === 'breath' && !!view.rest && view.rest.over >= 0;
  const e = breath ? T - breath.t0 : 99, total = 30, guided = !!breath && e < total;
  if (breath && e > total) breath = null;
  const was = va;
  va = clamp(va + (due || guided ? 1 : -1) * dt * 1.2, 0, 1);
  if (guided || va !== was) busy = true;
  el.classList.toggle('on', guided);
  if (va <= 0) return;
  drawn = true;
  let b: number, cyc = 0, ph = 0, inhale = false;
  if (guided) {
    cyc = Math.min(2, Math.floor(e / 10)); ph = e % 10; inhale = ph < 4;
    b = env.reduce ? 0.6 : inhale ? ease(ph / 4) : 1 - ease(clamp((ph - 4) / 6, 0, 1));
  } else b = env.reduce ? 0.2 : 0.14 + 0.1 * Math.sin(T * 0.7); // 等着的时候：很淡、很慢
  const c = dark() ? [96, 196, 222] : [14, 127, 163];
  const d = 26 + 120 * b, a = (0.1 + 0.34 * b) * va;
  // 边光是软的，画在 wv 上（1 倍）；只占四条边
  const edge = (x0: number, y0: number, x1: number, y1: number, rx: number, ry: number, rw: number, rh: number) => {
    const g = sctx.createLinearGradient(x0, y0, x1, y1); g.addColorStop(0, rgba(c, a)); g.addColorStop(1, rgba(c, 0));
    sctx.fillStyle = g; sctx.fillRect(rx, ry, rw, rh); mark(soft, rx, ry, rx + rw, ry + rh, 2);
  };
  edge(0, 0, 0, d, 0, 0, W, d); edge(0, H, 0, H - d, 0, H - d, W, d);
  edge(0, 0, d, 0, 0, 0, d, H); edge(W, 0, W - d, 0, W - d, 0, d, H);
  // 贴边那圈细线要清楚，画在 ov 上
  ctx.strokeStyle = rgba(c, a * 1.4); ctx.lineWidth = 2; ctx.strokeRect(1, 1, W - 2, H - 2);
  mark(sharp, 0, 0, W, 2, 1); mark(sharp, 0, H - 2, W, H, 1); mark(sharp, 0, 0, 2, H, 1); mark(sharp, W - 2, 0, W, H, 1);
  if (!guided) return;
  setText('breathT', env.reduce ? '慢慢深呼吸三次' : inhale ? '吸 气' : '呼 气');
  setText('breathN', String(env.reduce ? Math.ceil(total - e) : inhale ? Math.ceil(4 - ph) : Math.ceil(10 - ph)));
  el.querySelectorAll('.dots i').forEach((dot, i) => dot.classList.toggle('on', i <= cyc));
  el.style.transform = `scale(${1 + 0.05 * b})`;
  place(el, (W - el.offsetWidth) / 2, H - el.offsetHeight - 56);
}

/* ================= 喝水 · 水珠（设计 4.5） ================= */
type Puddle = { x: number; w: number; w2: number; gone: boolean };
type Part = { x: number; y: number; vx: number; vy: number; r: number; life: number; steam?: boolean };
/** c0：这次到点开始凝结的时刻（页面时间） */
const D = { x: 0.3, phase: 'grow' as 'grow' | 'wobble' | 'fall', t0: 0, y: 0, v: 0, c0: -99 };
/** 到点后水珠在顶边凝多久（秒） */
const CONDENSE = 3;
let puddles: Puddle[] = [], parts: Part[] = [], rings: { x: number; t: number }[] = [];
/** 水珠挂在芽同一侧的顶边：返回占宽度的比例（D.x 就存比例），要像素的乘 W */
function dropX() { const [a, b] = dropRange(plantX, W); return a + Math.random() * (b - a); }
D.x = 0.15 + Math.random() * 0.3;
/** 挂着的水珠多大：到点后 3 秒凝满；掉过之后下一颗在 repeat 里重新长，积满 5 颗后就挂着不再掉。减少动态效果时一直是满的 */
function hangR() {
  if (env.reduce) return 13;
  const c = T - D.c0;
  if (c < CONDENSE) return dropRadius(c, CONDENSE);
  if (fallen < drops || fallen >= 5) return 13;
  return dropRadius(water.over % water.repeat, water.repeat);
}
function dropPath(x: number, top: number, r: number, sy: number) {
  const cy = top + r * 1.3 * sy;
  ctx.beginPath(); ctx.moveTo(x - r * 0.3, top);
  ctx.bezierCurveTo(x - r * 0.4, top + r * 0.5 * sy, x - r, cy - r * 0.5, x - r, cy);
  ctx.arc(x, cy, r, P, 0, true);
  ctx.bezierCurveTo(x + r, cy - r * 0.5, x + r * 0.4, top + r * 0.5 * sy, x + r * 0.3, top);
  ctx.closePath(); return cy;
}
function paintDrop(x: number, top: number, r: number, sy: number) {
  const cy = dropPath(x, top, r, sy);
  const g = ctx.createRadialGradient(x - r * 0.35, cy - r * 0.35, 0, x, cy, r * 1.1);
  g.addColorStop(0, 'rgba(255,255,255,.65)'); g.addColorStop(0.35, 'rgba(190,230,245,.28)'); g.addColorStop(1, 'rgba(70,160,195,.5)');
  ctx.fillStyle = g; ctx.fill(); ctx.strokeStyle = 'rgba(255,255,255,.55)'; ctx.lineWidth = 1; ctx.stroke();
  ctx.beginPath(); ctx.arc(x, cy, r * 0.78, P * 0.2, P * 0.8); ctx.strokeStyle = 'rgba(0,50,70,.25)'; ctx.lineWidth = 1.2; ctx.stroke();
  ctx.beginPath(); ctx.ellipse(x - r * 0.38, cy - r * 0.38, r * 0.18, r * 0.28, -0.6, 0, P * 2); ctx.fillStyle = 'rgba(255,255,255,.85)'; ctx.fill();
  mark(sharp, x - r, top, x + r, cy + r);
  return cy;
}
function splash(x: number) {
  for (let i = 0; i < 16; i++) {
    const a = -P / 2 + (Math.random() - 0.5) * 2.2, s = 120 + Math.random() * 220;
    parts.push({ x, y: H - 6, vx: Math.cos(a) * s * 0.6, vy: Math.sin(a) * s, r: 1.2 + Math.random() * 2, life: 1 });
  }
  rings.push({ x, t: 0 }, { x, t: -0.18 });
  const near = puddles.find((p) => !p.gone && Math.abs(p.x - x) < 90);
  if (near) near.w2 = Math.min(near.w2 + 22, 150); else puddles.push({ x, w: 0, w2: 46, gone: false });
}

/** 喝了一口（点水珠、水洼、芽或“喝了”）：本地先演，不等视图 */
export function drink(x: number, y: number) {
  cups++;
  pending = { cups, at: performance.now() };
  floatText(x, y - 24, `喝了一口 · 今天第 ${cups} 杯`);
  if (waterStyle === 'drop' && view.water && D.phase !== 'fall') {
    const r = D.phase === 'wobble' ? 13 : hangR(), cy = TOP + r * 1.3, sx = D.x * W;
    for (let i = 0; i < 12; i++) {
      const a = (i / 12) * P * 2;
      parts.push({ x: sx + Math.cos(a) * r, y: cy + Math.sin(a) * r, vx: Math.cos(a) * 90, vy: Math.sin(a) * 90 - 40, r: 1.5, life: 0.8 });
    }
  }
  for (const p of puddles) p.gone = true;
  D.phase = 'grow'; D.x = dropX(); fallen = 0;
  if (waterStyle === 'sprout') { watering = { t0: T }; leafGrow = 0; wateredAt = T; }
  water.over = 0; drops = 0;
  view = { ...view, water: null, cups };
}

function drawDrop(dt: number) {
  const hd = $('hitDrop'), hp = $('hitPuddle'), w = view.water;
  const sx = D.x * W;
  hide(hd);
  if (D.phase === 'wobble' || D.phase === 'fall') busy = true;
  if (w && D.phase === 'grow') {
    drawn = true;
    const r = hangR();
    const wob = env.reduce ? 0 : Math.sin(T * 2.2) * 0.03 * r / 13;
    paintDrop(sx, TOP, r, 1 + wob);
    Object.assign(hd.style, { width: '40px', height: '44px' }); place(hd, sx - 20, TOP - 4);
    // 凝满了、还欠着没掉的：抖两下掉下去
    if (!env.reduce && fallen < drops && r >= 13) { D.phase = 'wobble'; D.t0 = T; }
    if (!env.reduce && T - D.c0 < CONDENSE) busy = true;
  } else if (D.phase === 'wobble') {
    const e = T - D.t0, sy = 1 + 0.18 * Math.sin(e * 20) * Math.exp(-e * 1.5) + e * 0.35;
    paintDrop(sx, TOP, 13, sy);
    Object.assign(hd.style, { width: '40px', height: '50px' }); place(hd, sx - 20, TOP - 4);
    if (e > 1.3) { D.phase = 'fall'; D.y = TOP + 13 * 1.3 * sy; D.v = 0; }
  } else if (D.phase === 'fall') {
    D.v += 2600 * dt; D.y += D.v * dt;
    ctx.beginPath(); ctx.moveTo(sx, D.y - 10 - D.v * 0.05); ctx.lineTo(sx, D.y - 10);
    ctx.strokeStyle = 'rgba(190,230,245,.35)'; ctx.lineWidth = 3; ctx.lineCap = 'round'; ctx.stroke();
    ctx.save(); ctx.translate(sx, D.y); ctx.scale(0.85, 1.35); ctx.beginPath(); ctx.arc(0, 0, 10, 0, P * 2);
    const g = ctx.createRadialGradient(-3, -3, 0, 0, 0, 11); g.addColorStop(0, 'rgba(255,255,255,.7)'); g.addColorStop(1, 'rgba(70,160,195,.5)');
    ctx.fillStyle = g; ctx.fill(); ctx.restore();
    mark(sharp, sx - 10, D.y - 10 - D.v * 0.05 - 2, sx + 10, D.y + 14);
    if (D.y >= H - 10) { splash(sx); fallen++; D.phase = 'grow'; D.x = dropX(); }
  }
  // 水洼
  const pc = dark() ? [120, 200, 225] : [40, 140, 175];
  let box = null as [number, number] | null;
  puddles = puddles.filter((p) => {
    const to = p.gone ? 0 : p.w2;
    p.w += (to - p.w) * Math.min(1, dt * (p.gone ? 2.2 : 3.5));
    if (Math.abs(to - p.w) > 0.5) busy = true;
    if (p.gone && p.w < 1) return false;
    drawn = true;
    if (p.gone && !env.reduce && Math.random() < 0.5) parts.push({ x: p.x + (Math.random() - 0.5) * p.w * 1.6, y: H - 6, vx: 0, vy: -60 - Math.random() * 60, r: 1.2, life: 0.7, steam: true });
    const g = ctx.createRadialGradient(p.x, H - 3, 0, p.x, H - 3, p.w);
    g.addColorStop(0, rgba(pc, 0.38)); g.addColorStop(1, rgba(pc, 0.12));
    ctx.beginPath(); ctx.ellipse(p.x, H - 3, p.w, 7 + p.w * 0.03, 0, P, 0); ctx.fillStyle = g; ctx.fill();
    ctx.beginPath(); ctx.ellipse(p.x, H - 3, p.w, 7 + p.w * 0.03, 0, P * 1.15, P * 1.85); ctx.strokeStyle = 'rgba(255,255,255,.45)'; ctx.lineWidth = 1; ctx.stroke();
    mark(sharp, p.x - p.w - 2, H - 16, p.x + Math.max(p.w, 13), H);
    if (!env.reduce) { const sh = (Math.sin(T * 1.4 + p.x) * 0.5 + 0.5) * p.w * 0.5; ctx.beginPath(); ctx.moveTo(p.x - sh, H - 6); ctx.lineTo(p.x - sh + 12, H - 6); ctx.strokeStyle = 'rgba(255,255,255,.4)'; ctx.stroke(); }
    if (!p.gone) box = box ? [Math.min(box[0], p.x - p.w), Math.max(box[1], p.x + p.w)] : [p.x - p.w, p.x + p.w];
    return true;
  });
  if (box) { const [l, r] = box; Object.assign(hp.style, { width: r - l + 'px', height: '30px' }); place(hp, l, H - 26); } else hide(hp);
  // 溅开的涟漪
  rings = rings.filter((g) => {
    busy = true;
    g.t += dt; if (g.t < 0) return true; if (g.t > 1) return false;
    mark(sharp, g.x - 14 - g.t * 80, H - 7 - g.t * 8, g.x + 14 + g.t * 80, H);
    ctx.beginPath(); ctx.ellipse(g.x, H - 4, 14 + g.t * 80, 3 + g.t * 8, 0, P, 0);
    ctx.strokeStyle = rgba(pc, 0.55 * (1 - g.t)); ctx.lineWidth = 1.2; ctx.stroke(); return true;
  });
  // 牌子：到点之后挂在水洼上方；减少动态效果时水珠不掉，牌子出在它下面
  const el = $('waterPill'), due = !!w && w.pill && (box !== null || env.reduce);
  el.classList.toggle('on', due);
  if (w && due) {
    setText('waterT', `${fmtDur(w.since)}没喝水了`);
    setText('waterS', '不喝的话，水洼会越积越大');
    const [l, r] = box ?? [sx, sx], ax = (l + r) / 2;
    place(el, clamp(ax - el.offsetWidth / 2, 20, W - el.offsetWidth - 20), env.reduce ? TOP + 50 : H - el.offsetHeight - 40);
  }
}

/* ================= 喝水 · 芽（设计 4.4） ================= */
/** 芽的横坐标：沿底边拖，松手存成宽度比例 */
let plantX = 150, plantFrac: number | null = null, dragging = false;
let pd = 0, pv = 0, leafGrow = 1, watering: { t0: number } | null = null, rise = 0, wateredAt = -99;
export const plant = {
  get x() { return plantX; },
  drag(x: number) { dragging = true; plantX = clamp(x, 60, W - 60); },
  /** 松手：返回要存的像素位置 */
  drop() { dragging = false; plantFrac = plantX / W; return plantX; },
  width: () => W,
};
function drawSprout(dt: number) {
  const el = $('waterPill'), hp = $('hitPlant');
  const tg = droop(overAt(water.over, !!view.water && tick.water.ticking, performance.now() - tick.water.at), water.linger);
  // 弹簧：浇水后挺起来有一点回弹；分小步积分，10 fps 时也稳
  if (env.reduce) { pd = tg; pv = 0; } else for (let s = dt; s > 0; s -= 1 / 60) {
    const h = Math.min(s, 1 / 60); pv += (90 * (tg - pd) - 11 * pv) * h; pd += pv * h;
  }
  if (Math.abs(pv) > 0.002) busy = true;
  leafGrow = Math.min(1, leafGrow + dt * (watering ? 0.9 : 3));
  if (leafGrow < 1) busy = true;
  // 探出 / 缩回：到点才出来；浇完水停 6 秒、“10 分钟后”或没人理收起时缩回去
  const show = !!view.water || T - wateredAt < 6;
  const was = rise;
  rise = env.reduce ? (show ? 1 : 0) : clamp(rise + (show ? 1 : -1) * dt * 0.7, 0, 1);
  if (rise !== was) busy = true;
  // 拖动时芽的块一直留在 DOM 里（不先藏再摆），免得丢了指针捕获
  if (rise <= 0) { el.classList.remove('on'); hide(hp); return; }
  drawn = true;
  const n = leaves(cups), h = 52 + n * 11;
  const bx = plantX, by = H + (1 - ease(rise)) * (h + 50);
  const sway = env.reduce ? 0 : 0.045 * Math.sin(T * 1.2) + 0.02 * Math.sin(T * 2.7);
  const healthy = [111, 195, 160], dry = [196, 168, 98];
  const col = mix(healthy, dry, clamp(pd, 0, 1)), stemC = mix([78, 150, 120], [150, 125, 80], clamp(pd, 0, 1));
  // 沿茎积分出一串点：越往上弯得越厉害（蔫了就往左下垂）
  const pts: [number, number][] = [[bx, by - 6]], N = 24;
  for (let i = 1; i <= N; i++) {
    const s = i / N, th = sway * s - pd * 1.9 * Math.pow(s, 1.6);
    const [px, py] = pts[i - 1]; pts.push([px + Math.sin(th) * h / N, py - Math.cos(th) * h / N]);
  }
  { let x0 = bx, x1 = bx, y0 = by; for (const [x, y] of pts) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); }
    // 叶子最长 29、花瓣 11、土 ±38；浇水的水滴从芽顶上 150 落下来
    mark(sharp, x0 - 40, y0 - 36 - (watering ? 120 : 0), x1 + 40, H); }
  const ang = (i: number) => { const a = pts[Math.max(0, i - 1)], b = pts[Math.min(N, i + 1)]; return Math.atan2(b[0] - a[0], -(b[1] - a[1])); };
  // 土
  ctx.beginPath(); ctx.ellipse(bx, by, 38, 12, 0, P, 0); ctx.fillStyle = dark() ? 'rgba(120,95,70,.75)' : 'rgba(130,100,72,.7)'; ctx.fill();
  // 茎
  ctx.beginPath(); ctx.moveTo(...pts[0]); for (const p of pts) ctx.lineTo(...p);
  ctx.strokeStyle = rgba(stemC, 0.95); ctx.lineWidth = 3.6; ctx.lineCap = 'round'; ctx.lineJoin = 'round'; ctx.stroke();
  // 叶子：交替两侧，蔫了往下耷拉
  for (let i = 0; i < n; i++) {
    const s = 0.22 + 0.7 * (i / Math.max(1, n - 1)), idx = Math.round(s * N), [lx, ly] = pts[idx];
    const side = i % 2 ? 1 : -1, base = ang(idx);
    const a = lerp(base + side * (1.05 - 0.3 * s), side * (P - 0.5), pd * 0.85);
    const L = (20 + 9 * (1 - s)) * (i === n - 1 ? easeOut(leafGrow) : 1);
    if (L < 0.5) continue;
    ctx.save(); ctx.translate(lx, ly); ctx.rotate(a);
    ctx.beginPath(); ctx.moveTo(0, 0); ctx.quadraticCurveTo(L * 0.55, -L * 0.5, 0, -L); ctx.quadraticCurveTo(-L * 0.55, -L * 0.5, 0, 0);
    ctx.fillStyle = rgba(mix(col, [255, 255, 255], i === n - 1 ? 0.12 : 0), 0.95); ctx.fill();
    ctx.beginPath(); ctx.moveTo(0, -1); ctx.lineTo(0, -L * 0.8); ctx.strokeStyle = 'rgba(255,255,255,.35)'; ctx.lineWidth = 1; ctx.stroke();
    ctx.restore();
  }
  // 顶上：花苞；今天喝够 8 杯开花
  const tip = pts[N];
  if (blooms(cups)) {
    for (let k = 0; k < 5; k++) {
      const a = (k / 5) * P * 2 + T * 0.1;
      ctx.beginPath(); ctx.ellipse(tip[0] + Math.cos(a) * 6, tip[1] + Math.sin(a) * 6, 5, 3.5, a, 0, P * 2); ctx.fillStyle = rgba(mix([207, 147, 192], dry, pd * 0.6), 0.95); ctx.fill();
    }
    ctx.beginPath(); ctx.arc(...tip, 3.2, 0, P * 2); ctx.fillStyle = '#E8C46A'; ctx.fill();
  } else { ctx.beginPath(); ctx.ellipse(tip[0], tip[1], 3.5, 5, ang(N), 0, P * 2); ctx.fillStyle = rgba(col, 1); ctx.fill(); }
  // 浇水：一串水滴落到芽上
  if (watering) {
    busy = true;
    const e = T - watering.t0;
    for (let k = 0; k < 9; k++) {
      const ee = e - k * 0.07; if (ee < 0 || ee > 0.7) continue;
      const y = tip[1] - 150 + ee * ee * 600, x = bx - 20 + k * 6 + Math.sin(k) * 4;
      if (y > by) continue;
      ctx.beginPath(); ctx.ellipse(x, y, 2, 3.5, 0, 0, P * 2); ctx.fillStyle = 'rgba(170,220,240,.85)'; ctx.fill();
    }
    if (e > 1.2) watering = null;
  }
  const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
  // 芽能点的那块 [左, 上, 右, 下]
  const plantBox = [Math.min(...xs) - 30, Math.min(...ys) - 20, Math.max(...xs) + 30, Math.min(by, H)];
  if (plantBox[3] - plantBox[1] > 8) {
    Object.assign(hp.style, { width: plantBox[2] - plantBox[0] + 'px', height: plantBox[3] - plantBox[1] + 'px' }); place(hp, plantBox[0], plantBox[1]);
  } else hide(hp);
  // 渴了：芽旁边一块小牌子，右边放不下就放到左边
  const w = view.water, due = !!w && w.pill;
  el.classList.toggle('on', due);
  if (w && due) {
    setText('waterT', `渴了 · ${fmtDur(w.since)}没喝水`);
    setText('waterS', '它也渴得低下头了');
    const right = plantBox[2] + 6 + el.offsetWidth < W - 20;
    place(el, right ? plantBox[2] + 6 : plantBox[0] - el.offsetWidth - 6, Math.max(TOP + 20, plantBox[1] + 10));
  }
}

/* 粒子（溅水、蒸发） */
function drawParts(dt: number) {
  parts = parts.filter((p) => {
    p.life -= dt * (p.steam ? 1.2 : 1.6); if (p.life <= 0) return false;
    if (!p.steam) p.vy += 900 * dt; p.x += p.vx * dt; p.y += p.vy * dt;
    if (p.y > H) return false;
    busy = true;
    ctx.beginPath(); ctx.arc(p.x, p.y, p.r, 0, P * 2); mark(sharp, p.x - p.r, p.y - p.r, p.x + p.r, p.y + p.r, 2);
    ctx.fillStyle = p.steam ? `rgba(220,240,250,${0.4 * p.life})` : `rgba(180,225,242,${0.85 * p.life})`; ctx.fill();
    return true;
  });
}

/* ---------- 一帧 ---------- */
/** 这一帧画了东西；有东西正在动（要高帧率，画完也不能停） */
let drawn = false, busy = false;
export function frame(dt: number): { drawn: boolean; busy: boolean } {
  T += dt; drawn = false; busy = false;
  for (const l of [soft, sharp]) { for (const r of l.dirty) l.ctx.clearRect(...r); l.dirty = []; }
  if (restStyle === 'tide') drawTide(dt); else { vt = 0; pond.clear(); }
  drawBreath(dt); restPill();
  if (waterStyle === 'drop') drawDrop(dt); else { puddles = []; hide($('hitDrop')); hide($('hitPuddle')); }
  if (waterStyle === 'sprout') drawSprout(dt); else { rise = 0; hide($('hitPlant')); }
  drawParts(dt);
  return { drawn, busy };
}
