// 健康管家浮层（M35 规则 5–8）的纯计算：视图里的秒数换成画面上的量。时间都是秒，位置都是窗口内逻辑像素。
// 画法照设计原型 docs/specs/2026-12-16-健康管家-原型.html，原型里按分钟算的常数这里换成秒。
import type { HealthView } from '../api/types.ts';

export const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);
export const easeOut = (t: number) => 1 - Math.pow(1 - t, 3);

/** 正式构建“10 分钟后”的间隔（秒）；真实视图带自己的 repeat，这里只给预览用 */
export const REPEAT = 600;
/** 帧率按它分档（设计 5 性能）。ponytail: 帧率策略等量过 CPU 再改，先留着原来的 40 分钟 */
const TIDE_FULL = 2400;

/** 潮水高度（占窗口高度的比例）：到点从底边涨起，没人理到 linger（自动收起那一刻）涨到 55%（M35 规则 5） */
export const tideLevel = (over: number, linger: number): number =>
  over < 0 ? 0 : 0.012 + 0.55 * Math.min(1, over / linger);

/** 两次视图之间（后端每秒发一次）按真实时间往前推这次出现被看到的秒数，最多推 1 秒，免得潮水、芽一秒一跳。
 * `ticking`：上一次视图里它确实在走（比再上一次大）；人走开、屏幕睡着时它停着，就不推（M35 规则 5、7） */
export const overAt = (over: number, ticking: boolean, msSince: number): number =>
  ticking ? over + Math.min(1, Math.max(0, msSince) / 1000) : over;

/** 第几轮呼吸引导：到点算第 0 轮，之后每 repeat 一轮；没到点为 -1（M35 规则 6） */
export const breathRound = (over: number, repeat: number): number => (over < 0 ? -1 : Math.floor(over / repeat));

/** 挂着的水珠半径：`span` 秒里从 2.5 长到 13。到点时页面本地凝 3 秒；掉过之后下一颗在 repeat 里重新长（M35 规则 8） */
export const dropRadius = (e: number, span: number): number => lerp(2.5, 13, clamp(e / span, 0, 1));

/** 已经掉下去几颗：`over` = 这次出现被看到了多久（没被看到时停着，水珠也不长不掉）。出来一颗，之后每 repeat 一颗，最多 5 颗；“10 分钟后”后再来也从一颗起 */
export const puddleDrops = (over: number, repeat: number): number => (over < 0 ? 0 : Math.min(5, 1 + Math.floor(over / repeat)));

/** 芽蔫了多少 0..1：`over` = 这次出现被看到了多久。出来时还精神，没人理到 linger（自动收起那一刻）完全蔫倒（M35 规则 7） */
export const droop = (over: number, linger: number): number => easeOut(clamp(over / linger, 0, 1));

export const leaves = (cups: number): number => Math.min(2 + cups, 12);
export const blooms = (cups: number): boolean => cups >= 8;

/** 帧率两档（设计 5 性能）：正在动的（呼吸引导、水珠掉落、浇水、退潮）和正在涨的潮水 30，其余 10 */
export const frameRate = (v: HealthView, animating: boolean): 10 | 30 =>
  animating || (v.rest !== null && v.rest.over >= 0 && v.rest.over < TIDE_FULL) ? 30 : 10;

/** 离下一帧还要等几毫秒（留 4 ms 余量：60 Hz 屏上 30 fps 隔一帧画一次，不会被抖动挤成 20）；到点了为 0。
 * 等的时候用定时器，不每个屏幕刷新都要一次 requestAnimationFrame 再跳过：那样主进程和页面每秒互相唤醒 60 次（M35 规则 16） */
export const frameWait = (now: number, lastDraw: number, fps: number): number => Math.max(0, 1000 / fps - 4 - (now - lastDraw));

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

/** 预览（设计 4.7）：从到点演起，约 10 秒演到快自动收起；满 15 秒收 */
export const PREVIEW_RUN = 10, PREVIEW_MAX = 15;
/** 预览演到第 `t` 秒的视图，linger、repeat 都按 10 分钟压缩着演，over 从 0 到 590：潮水快涨满、芽快蔫透，
 * 呼吸停在第 0 轮、水珠只掉一颗（600 会再带一轮、再掉一颗）。喝水按 45 分钟间隔算牌子上的分钟数。杯数用真实的，芽的叶子照旧 */
export function previewView(kind: 'rest' | 'water', t: number, cups: number): HealthView {
  const over = Math.round(lerp(0, 590, clamp(t / PREVIEW_RUN, 0, 1))), linger = REPEAT, repeat = REPEAT;
  if (kind === 'rest') return { rest: { sat: 3600 + over, over, linger, repeat }, water: null, cups };
  return { rest: null, water: { since: 2700 + over, over, pill: true, linger, repeat }, cups };
}

/** 本页点了“喝了”后的杯数和时刻（毫秒） */
export type Pending = { cups: number; at: number } | null;
/** 视图的杯数比本页点过的少、且没过 3 秒：是点之前排着的旧视图，跳过；过了 3 秒就认（跨天杯数清零） */
export const stale = (pend: Pending, viewCups: number, now: number): boolean => !!pend && viewCups < pend.cups && now - pend.at < 3000;

/** 画布上的一块 [x, y, w, h]，逻辑像素 */
export type Rect = [number, number, number, number];
/** 一帧里某样东西画到的范围（左上 x0, y0，右下 x1, y1）：外扩 `pad`、往外取整到整像素、裁到窗口里；裁完没面积为 null。
 * 下一帧先清掉上一帧记下的这些块，只重画会变的地方（设计 5 性能） */
export function dirtyRect(x0: number, y0: number, x1: number, y1: number, pad: number, w: number, h: number): Rect | null {
  const l = Math.max(0, Math.floor(x0 - pad)), t = Math.max(0, Math.floor(y0 - pad));
  const r = Math.min(w, Math.ceil(x1 + pad)), b = Math.min(h, Math.ceil(y1 + pad));
  return r > l && b > t ? [l, t, r - l, b - t] : null;
}
/** 潮水那一带的上沿：潮位 `level`（y）、浪高 `amp`。后浪基线高 7，再往上留 12 给浪尖线宽、刻度三角、气泡和鱼鳍 */
export const tideTop = (level: number, amp: number): number => level - amp - 7 - 12;
