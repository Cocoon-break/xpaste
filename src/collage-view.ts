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

type Icon = (n: 'chevron' | 'check') => string;
type Co = 'layout' | 'gap' | 'fit' | 'bg';

/** 四个选项：名称与可选值 */
export const COLLAGE_CHOICES: Record<Co, { label: string; items: [string, string][] }> = {
  layout: { label: '排列', items: [['v', '竖排'], ['h', '横排'], ['g', '两列']] },
  gap: { label: '间距', items: [['0', '无'], ['8', '小'], ['24', '大']] },
  fit: { label: '尺寸', items: [['fit', '对齐'], ['raw', '原大小']] },
  bg: { label: '底色', items: [['white', '白'], ['black', '黑'], ['none', '透明']] },
};
const cur = (o: CollageOpts, co: Co): string => (co === 'fit' ? (o.fit ? 'fit' : 'raw') : String(o[co]));

/** 排列 / 间距 / 尺寸 / 底色排成一行下拉按钮，点开是和右键菜单同样的弹层；没有间距时底色看不出来，不出 */
export const collageOptsHTML = (o: CollageOpts, icon: Icon = () => ''): string =>
  `<div class="co-tools">${(Object.keys(COLLAGE_CHOICES) as Co[])
    .filter((co) => co !== 'bg' || o.gap)
    .map((co) => {
      const c = COLLAGE_CHOICES[co], v = cur(o, co);
      return `<button type="button" class="btn sm co-chip" data-co="${co}" aria-haspopup="menu" aria-expanded="false"><span>${c.label}</span>${c.items.find(([k]) => k === v)?.[1] ?? ''}${icon('chevron')}</button>`;
    })
    .join('')}</div>`;

/** 某个选项弹层里的几项，当前值打勾 */
export const collageMenuHTML = (o: CollageOpts, co: Co, icon: Icon = () => ''): string =>
  COLLAGE_CHOICES[co].items
    .map(([v, l], i) => `<button type="button" role="menuitemradio" aria-checked="${v === cur(o, co)}" data-v="${v}" style="--i:${i}">${icon('check')}${l}</button>`)
    .join('');

const px = (n: number) => +n.toFixed(2);

/** 按 plan.boxes 等比缩到 maxW × maxH 以内（不放大），绝对定位拼出预览；底色只在有间距时画 */
export const collagePreviewHTML = (plan: CollagePlan, srcs: string[], maxW: number, maxH: number, bg: CollageOpts['bg'] = 'none'): string => {
  const k = Math.min(maxW / plan.w, maxH / plan.h, 1);
  const color = bg === 'white' ? '#fff' : bg === 'black' ? '#000' : '';
  // 取不到预览图的（文件引用的图片第一个文件不在了、别的文件还在，M09 规则 8）画占位框，不放空 src 的 img
  const imgs = plan.boxes
    .map((b, i) => {
      const pos = `style="position:absolute;left:${px(b.x * k)}px;top:${px(b.y * k)}px;width:${px(b.w * k)}px;height:${px(b.h * k)}px"`;
      return srcs[i] ? `<img src="${esc(srcs[i])}" alt="" ${pos}>` : `<span class="co-miss" ${pos}></span>`;
    })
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
