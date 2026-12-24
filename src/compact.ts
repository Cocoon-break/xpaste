// 精简模式（M27）：单行列表每行显示什么、怎么分组。纯函数，不碰 DOM。
import type { RecordSummary } from './api/types';
import { esc, matchRanges, searchKey, type SearchStyle, fmtDur, hl, host, isHttpUrl, isMeme, isSnip, type Filter } from './format.ts';

/** 地址里原样的域名与其余部分：`URL.host` 会转小写、把中文域名转成 xn--，拿它去切原文会切错 */
const splitUrl = (url: string): [string, string] => {
  const rest = url.replace(/^https?:\/\//i, '');
  const i = rest.search(/[/?#]/);
  return i < 0 ? [rest, ''] : [rest.slice(0, i), rest.slice(i)];
};
import { snippetHTML } from './ocr-label.ts';
import { kwRank } from './view.ts';

/** “允许自动展开”的闪电（M25 规则 14），同 main.ts 的图标写法 */
export const BOLT = '<path d="M11.2 2.5 4.8 11h4.6l-.6 6.5 6.4-8.5h-4.6z"/>';
const boltSvg = `<svg class="ic" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${BOLT}</svg>`;

/** 片段的关键词标签（M25 规则 12）：完全对上搜索词整枚高亮，前缀对上标出前缀；`bolt` 为假时不画闪电（预览里另起一段说） */
export const kwTag = (r: RecordSummary, q: string, bolt = true, style?: SearchStyle): string => {
  const kw = r.snippetKeyword;
  if (!kw) return '';
  const rank = kwRank(r, q, style), n = rank === 1 ? matchRanges(kw, q, style).next().value?.[1] ?? 0 : 0, auto = r.snippetAuto && bolt;
  const inner = rank === 1 ? `<mark>${esc(kw.slice(0, n))}</mark>${esc(kw.slice(n))}` : esc(kw);
  return `<span class="kw${rank === 0 ? ' hit' : ''}" title="关键词${auto ? '，允许自动展开' : ''}">${inner}${auto ? boltSvg : ''}</span>`;
};

/** 行高、小标题高、置顶后细线占的高（M27 规则 4、6） */
export const COMPACT = { row: 36, label: 24, rule: 9 } as const;

/** `title`、`extra`、`kw` 是已转义、已高亮的 HTML；`kw` 是片段的关键词标签，放在标题与补充之间。`ocr`：标题位置是图中文字的命中片段（调用方在前面加“图中文字”标签）；
 *  `rev`：没有页面标题的链接，标题（域名）不截断、补充（路径）截断。 */
export type RowParts = { title: string; extra: string; ocr: boolean; rev: boolean; kw: string };

/** 补充按类型（M27 规则 4），搜索命中时按命中位置换掉（规则 5）。`mark` 是拼音命中的汉字，`snippet` 是图中文字的命中片段。 */
export const rowParts = (r: RecordSummary, { q, mark, snippet, style }: { style?: SearchStyle; q: string; mark?: string; snippet?: string }): RowParts => {
  // 靠关键词命中的片段：高亮在关键词标签上，名字与补充不标也不换（M25 规则 12）
  const byKw = kwRank(r, q, style) < 2, term = byKw ? '' : (mark ?? q).trim();
  if (snippet) return { title: snippetHTML(snippet, term, style), extra: '', ocr: true, rev: false, kw: '' };
  let title = hl(r.title, term, style), extra = '', rev = false;
  if (isSnip(r)) extra = esc(r.snippetBody!.split('\n')[0]);
  else if (r.meme) extra = r.meme.source === 'ai' ? 'AI 出的' : '做好的';
  else if (r.kind === 'link' && r.url) {
    if (r.title === r.url && isHttpUrl(r.url)) {
      const [h, path] = splitUrl(r.url);
      title = hl(h, term, style);
      extra = hl(path, term, style);
      rev = true;
    } else extra = esc(host(r.url));
  } else if ((r.kind === 'text' || r.kind === 'code') && (r.lines ?? 0) > 1) extra = `${r.lines} 行`;
  else if (r.kind === 'video' && r.durationSec !== null) extra = fmtDur(r.durationSec);
  else if (r.kind === 'file' && (r.fileCount ?? 0) > 1) extra = `等 ${r.fileCount} 个文件`;
  const qq = q.trim(), has = (s: string, n: string) => searchKey(s, style).includes(searchKey(n, style));
  if (qq && !byKw && !has(r.title, term)) {
    const app = r.app?.name;
    extra = app && has(app, qq) ? `来自 ${hl(app, qq, style)}` : `内容含“<mark>${esc(qq)}</mark>”`;
  }
  return { title, extra, ocr: false, rev, kw: kwTag(r, q, true, style) };
};

/** 不按日期分组（M27 规则 6）：片段、置顶、其余记录各一组；“常用”只有一组。`vis` 已按 `visible` 排好序。 */
export const compactGroups = (vis: RecordSummary[], f: Filter): { name: string; rows: RecordSummary[] }[] => {
  if (f === 'fav') return vis.length ? [{ name: '按使用次数排序', rows: vis }] : [];
  const out: { name: string; rows: RecordSummary[] }[] = [];
  for (const r of vis) {
    const name = isSnip(r) ? '片段' : isMeme(r) ? '表情包' : r.pinned ? '置顶' : '记录';
    if (out[out.length - 1]?.name !== name) out.push({ name, rows: [] });
    out[out.length - 1].rows.push(r);
  }
  return out;
};

/** 第 `gi` 组标题的高：有片段组或表情包组时每组都有小标题；否则第一组没有，之后的是一条细线。 */
export const compactHeadH = (gs: { name: string }[], gi: number): number =>
  gs.some((g) => g.name === '片段' || g.name === '表情包') ? COMPACT.label : gi === 0 ? 0 : COMPACT.rule;
