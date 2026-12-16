// 健康管家浮层（M35 规则 5–8）的纯计算：视图里的秒数换成画面上的量。时间都是秒，位置都是窗口内逻辑像素。
// 画法照设计原型 docs/specs/2026-12-16-健康管家-原型.html，原型里按分钟算的常数这里换成秒。
import type { HealthView } from '../api/types.ts';

export const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
export const easeOut = (t: number) => 1 - Math.pow(1 - t, 3);

/** “没理会再来一次”的间隔（秒） */
export const REPEAT = 600;
/** 涨潮涨到顶要多久（秒）：到点后 40 分钟涨到 55% */
const TIDE_FULL = 2400;

/** 潮水高度（占窗口高度的比例）：到点前 5 分钟出水线，到点后 40 分钟涨到 55% */
export const tideLevel = (over: number): number =>
  over < -300 ? 0 : over < 0 ? 0.012 * (over + 300) / 300 : 0.012 + 0.55 * Math.min(1, over / TIDE_FULL);

/** 第几轮呼吸引导：到点算第 0 轮，之后每 10 分钟一轮；没到点为 -1 */
export const breathRound = (over: number): number => (over < 0 ? -1 : Math.floor(over / REPEAT));

/** 第一颗水珠的半径：间隔的 0.6 起从 2.5 长到 13，到点最大 */
export const dropRadius = (since: number, interval: number): number =>
  lerp(2.5, 13, clamp((since - 0.6 * interval) / (0.4 * interval), 0, 1));

/** 已经掉下去几颗：到点一颗，之后每 10 分钟一颗，最多 5 颗 */
export const puddleDrops = (since: number, interval: number): number =>
  since < interval ? 0 : Math.min(5, 1 + Math.floor((since - interval) / REPEAT));

/** 芽蔫了多少 0..1：间隔的 0.55 开始蔫，1.3 倍完全蔫倒 */
export const droop = (since: number, interval: number): number => easeOut(clamp((since / interval - 0.55) / 0.75, 0, 1));

export const leaves = (cups: number): number => Math.min(2 + cups, 12);
export const blooms = (cups: number): boolean => cups >= 8;

/** 帧率两档（设计 5 性能）：正在动的（呼吸引导、水珠掉落、浇水、退潮）和正在涨的潮水 30，其余 10 */
export const frameRate = (v: HealthView, animating: boolean): 10 | 30 =>
  animating || (v.rest !== null && v.rest.over >= 0 && v.rest.over < TIDE_FULL) ? 30 : 10;

/** 下一帧还画不画：浮层在屏上（`shown`）且这一帧画了东西或有东西在动。前台全屏、截图时窗口藏着，
 * rAF 可能照样跑（浮层关了后台节流），藏着就停（M35 规则 16） */
export const keepDrawing = (f: { drawn: boolean; busy: boolean }, shown: boolean): boolean => shown && (f.drawn || f.busy);

/** 4320 → “1 小时 12 分”，2700 → “45 分钟” */
export const fmtDur = (secs: number): string => {
  const m = Math.floor(secs / 60), h = Math.floor(m / 60), mm = m % 60;
  return h ? `${h} 小时${mm ? ` ${mm} 分` : ''}` : `${mm} 分钟`;
};

/** 按下芽后移动超过它才算拖动 */
export const DRAG_PX = 4;
/** 芽离左右边缘至少这么远 */
const EDGE = 60;

/** 芽的横坐标：存的是宽度比例，没存过离左边 150 */
export const sproutPx = (frac: number | null, width: number): number =>
  clamp(frac === null ? 150 : frac * width, EDGE, width - EDGE);
/** 拖完松手存的比例 */
export const sproutFrac = (px: number, width: number): number => clamp(px / width, 0, 1);
/** 水珠挂在芽同一侧的顶边：在这个宽度比例区间里随机 */
export const dropRange = (sproutX: number, width: number): [number, number] =>
  sproutX / width < 0.5 ? [0.15, 0.45] : [0.55, 0.85];

/** 预览（设计 4.7）：约 10 秒演到“到点”之后，带牌子；满 15 秒收 */
export const PREVIEW_RUN = 10, PREVIEW_MAX = 15;
/** 预览演到第 `t` 秒的视图。休息：over 从 -300 到 590（停在第 0 轮，600 会再带一轮呼吸）；
 * 喝水：按 45 分钟间隔，since 从 0.6 倍到间隔后 10 分钟（掉两颗水珠、芽蔫透）。杯数用真实的，芽的叶子照旧 */
export function previewView(kind: 'rest' | 'water', t: number, cups: number): HealthView {
  const k = clamp(t / PREVIEW_RUN, 0, 1), interval = 2700;
  if (kind === 'rest') {
    const over = Math.round(lerp(-300, 590, k));
    return { rest: { sat: 3600 + over, over }, water: null, cups };
  }
  const since = Math.round(lerp(0.6 * interval, interval + REPEAT, k));
  return { rest: null, water: { since, interval, pill: since >= interval }, cups };
}

/** 本页点了“喝了”后的杯数和时刻（毫秒） */
export type Pending = { cups: number; at: number } | null;
/** 视图的杯数比本页点过的少、且没过 3 秒：是点之前排着的旧视图，跳过；过了 3 秒就认（跨天杯数清零） */
export const stale = (pend: Pending, viewCups: number, now: number): boolean => !!pend && viewCups < pend.cups && now - pend.at < 3000;
