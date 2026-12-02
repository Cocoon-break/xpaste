// 多选图片拼接的选项条与预览（M09 规则 8）。纯函数，main.ts 只负责接线。
import { esc } from './format.ts';
import type { CollageOpts, CollagePlan, RecordSummary } from './api/types';
import { collageable, isTextKind } from './view.ts';

export const DEFAULT_COLLAGE: CollageOpts = { layout: 'v', gap: 0, fit: true, bg: 'white' };

/** 全是文字类 → 合并粘贴；全是图片 → 拼接；混选（或含文件、视频）→ null */
export const bulkVerb = (rs: RecordSummary[]): 'merge' | 'collage' | null =>
  rs.length && rs.every((r) => isTextKind(r.kind)) ? 'merge' : collageable(rs) ? 'collage' : null;

/** 混选里有图片又有别的：说明为什么不能拼 */
export const mixedReason = (rs: RecordSummary[]): string => {
  const others = rs.filter((r) => r.kind !== 'image');
  const word = others.every((r) => isTextKind(r.kind)) ? (others.some((r) => r.kind === 'link') ? '文本或链接' : '文本') : '非图片内容';
  return `有 ${others.length} 条${word}，不能拼接图片；只选图片时可以拼成一张，只选文本时可以合并粘贴。`;
};

const seg = (co: string, items: [string | number, string][], cur: string | number | boolean) =>
  `<span class="seg text" role="radiogroup">${items
    .map(([v, l]) => `<button type="button" role="radio" tabindex="-1" data-co="${co}" data-v="${v}" aria-checked="${String(v) === String(cur)}">${l}</button>`)
    .join('')}</span>`;

/** 排列 / 间距 / 尺寸 / 底色四行；没有间距时底色看不出来，不出 */
export const collageOptsHTML = (o: CollageOpts): string =>
  `<div class="co-tools"><span>排列</span>${seg('layout', [['v', '竖排'], ['h', '横排'], ['g', '两列']], o.layout)}` +
  `<span>间距</span>${seg('gap', [[0, '无'], [8, '小'], [24, '大']], o.gap)}` +
  `<span>尺寸</span>${seg('fit', [['fit', '对齐'], ['raw', '原大小']], o.fit ? 'fit' : 'raw')}` +
  (o.gap ? `<span>底色</span>${seg('bg', [['white', '白'], ['black', '黑'], ['none', '透明']], o.bg)}` : '') +
  '</div>';

const px = (n: number) => +n.toFixed(2);

/** 按 plan.boxes 等比缩到 maxW × maxH 以内（不放大），绝对定位拼出预览；底色只在有间距时画 */
export const collagePreviewHTML = (plan: CollagePlan, srcs: string[], maxW: number, maxH: number, bg: CollageOpts['bg'] = 'none'): string => {
  const k = Math.min(maxW / plan.w, maxH / plan.h, 1);
  const color = bg === 'white' ? '#fff' : bg === 'black' ? '#000' : '';
  const imgs = plan.boxes
    .map((b, i) => `<img src="${esc(srcs[i] ?? '')}" alt="" style="position:absolute;left:${px(b.x * k)}px;top:${px(b.y * k)}px;width:${px(b.w * k)}px;height:${px(b.h * k)}px">`)
    .join('');
  return `<div class="co-wrap" style="width:${px(plan.w * k)}px;height:${px(plan.h * k)}px${color ? `;background-color:${color}` : ''}">${imgs}</div>`;
};

/** 记住的选项；坏数据回默认 */
export const parseCollageOpts = (raw: string | null): CollageOpts => {
  try {
    const o = JSON.parse(raw ?? '');
    if (['v', 'h', 'g'].includes(o.layout) && [0, 8, 24].includes(o.gap) && typeof o.fit === 'boolean' && ['white', 'black', 'none'].includes(o.bg)) return o;
  } catch { /* 用默认 */ }
  return { ...DEFAULT_COLLAGE };
};
