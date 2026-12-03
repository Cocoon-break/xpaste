// 长图分割的纯逻辑（M08 分割）：切口的自动排布、吸附与夹住；界面接线在 main.ts
export const RATIO = 1.8, SNAP_PX = 5, MIN_GAP = 120, OVERLAP = 40;
type Bands = [number, number][];

/** 入口门槛，与后端 `is_long` 一致：高至少是宽的 2.5 倍，且至少 2 × MIN_GAP 高（切得出两张）；宽为 0（尺寸未知）不算 */
export const isLong = (w: number, h: number) => w > 0 && h >= 2 * MIN_GAP && h * 2 >= w * 5;
/** 张数上限：最多 12 张，且每张至少 MIN_GAP 高（否则切口会违反拖动时的夹住规则） */
export const maxCount = (h: number) => Math.max(2, Math.min(12, Math.floor(h / MIN_GAP)));
/** 默认张数：每张不超过宽的 1.8 倍，至少两张，不超过上限 */
export const defaultCount = (w: number, h: number) => Math.min(maxCount(h), Math.max(2, Math.ceil(h / (w * RATIO))));

const mid = ([a, b]: [number, number]) => Math.floor((a + b) / 2);
const nearest = (y: number, bands: Bands): number | null =>
  bands.reduce<number | null>((best, b) => (best === null || Math.abs(mid(b) - y) < Math.abs(best - y) ? mid(b) : best), null);

/** 第 i 道切口取等分点最近的空白带中点；中点越出 [上一道 + MIN_GAP, 底边 - MIN_GAP × 剩余张数] 时改用夹进这个范围的等分点。
 *  张数不超过 maxCount 时，切口严格递增，相邻与离上下边都至少 MIN_GAP */
export function autoCuts(h: number, bands: Bands, n: number): number[] {
  const cuts: number[] = [];
  for (let i = 1; i < n; i++) {
    const lo = (i > 1 ? cuts[i - 2] : 0) + MIN_GAP, hi = h - MIN_GAP * (n - i);
    const ideal = Math.round((h * i) / n), m = nearest(ideal, bands);
    cuts.push(m !== null && m >= lo && m <= hi ? m : Math.max(lo, Math.min(hi, ideal)));
  }
  return cuts;
}
/** 离空白带中点不到 SNAP_PX 个屏幕像素时吸过去；scale 是原图像素到屏幕像素的比例 */
export function snapCut(y: number, bands: Bands, scale: number): number {
  const m = nearest(y, bands);
  return m !== null && Math.abs(m - y) * scale < SNAP_PX ? m : y;
}
export const isClean = (y: number, bands: Bands) => bands.some(([a, b]) => y >= a && y < b);
/** 与相邻切口、图片顶边和底边都至少保持 MIN_GAP */
export function clampCut(i: number, y: number, cuts: number[], h: number): number {
  const lo = (i > 0 ? cuts[i - 1] : 0) + MIN_GAP, hi = (i < cuts.length - 1 ? cuts[i + 1] : h) - MIN_GAP;
  return Math.max(lo, Math.min(hi, y));
}
/** 每张的起止行（重叠时从第二张起上延 overlap 行）；有一端切口落在文字上即 bad */
export function pieces(h: number, cuts: number[], overlap: number, bands: Bands) {
  const ys = [0, ...cuts, h];
  return ys.slice(0, -1).map((y, i) => ({
    y0: i && overlap ? y - overlap : y,
    y1: ys[i + 1],
    bad: (i > 0 && !isClean(y, bands)) || (i < cuts.length && !isClean(ys[i + 1], bands)),
  }));
}
