import type { Rect } from './geom';

export type Size = [number, number];
export type PixelRect = [number, number, number, number];
const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

// 原生底图和网页画布共用同一套舍入，输出和标注逐像素对齐。
export function cropPixels(sel: Rect, r: number, [width, height]: Size, maxSide = Infinity): { rect: PixelRect; size: Size } {
  const x = clamp(Math.round(sel.x * r), 0, width - 1), y = clamp(Math.round(sel.y * r), 0, height - 1);
  const w = clamp(Math.round(sel.w * r), 1, width - x), h = clamp(Math.round(sel.h * r), 1, height - y);
  const k = Math.min(1, maxSide / Math.max(w, h));
  return { rect: [x, y, w, h], size: [Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k))] };
}

export function loupeTile(x: number, y: number, r: number, [width, height]: Size): PixelRect {
  const side = Math.max(128, Math.ceil(16 * r));
  const w = Math.min(side, width), h = Math.min(side, height);
  return [clamp(Math.round(x * r - w / 2), 0, width - w), clamp(Math.round(y * r - h / 2), 0, height - h), w, h];
}
