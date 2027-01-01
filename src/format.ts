import { isMas } from './channel.ts';
import { bindLocale, uiLocale, currentLocale, type LocaleContext } from './locale.ts';
// 文本格式化与转义：从原型搬运的纯函数，不碰 DOM。
import type { Kind } from './api/types';

const MAP: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
export const esc = (s: unknown): string => String(s).replace(/[&<>"']/g, (c) => MAP[c]);

export type SearchStyle = Pick<import('./api/types').Settings, 'searchMatchCase' | 'searchFoldAccents'>;

// 和核心层一样，只折叠拉丁字母上的组合重音。
const latinCluster = /[a-zA-ZÀ-ÖØ-öø-ɏḀ-ỿ][\u0300-\u036f]*/gu;
const stripAccent = (s: string) => s.normalize('NFD').replace(/[\u0300-\u036f]/gu, '');
export const searchKey = (s: string, style?: SearchStyle) => {
  const key = style?.searchMatchCase ? s : s.toLowerCase();
  return style?.searchFoldAccents ? key.replace(latinCluster, stripAccent) : key;
};

/** 匹配使用规范化文本，返回原文 UTF-16 范围，保留组合重音。 */
export function* matchRanges(str: string, query: string, style?: SearchStyle) {
  const q = searchKey(query.trim(), style);
  if (!q) return;
  const key = searchKey(str, style);
  const starts: number[] = [], ends: number[] = [];
  if (key.length !== str.length) {
    const units = style?.searchFoldAccents ? /[a-zA-ZÀ-ÖØ-öø-ɏḀ-ỿ][\u0300-\u036f]*|./gsu : /./gsu;
    for (const m of str.matchAll(units)) {
      // 例如 İ 转小写后占两码元，命中其中任一部分都应覆盖整个原字。
      const length = searchKey(m[0], style).length;
      for (let i = 0; i < length; i++) {
        starts.push(m.index);
        ends.push(m.index + m[0].length);
      }
    }
  }
  for (let i = key.indexOf(q); i >= 0; i = key.indexOf(q, i + q.length)) {
    yield [starts[i] ?? i, ends[i + q.length - 1] ?? i + q.length] as const;
  }
}

export const hl = (str: string, q: string, style?: SearchStyle): string => {
  let start = 0, html = '';
  for (const [a, b] of matchRanges(str, q, style)) {
    html += esc(str.slice(start, a)) + '<mark>' + esc(str.slice(a, b)) + '</mark>';
    start = b;
  }
  return html + esc(str.slice(start));
};

const counts = {
  clearHistory: ['将删除 # 条历史记录，', 'Delete # clip? ', 'Delete # clips? '],
  imported: ['已导入 # 个片段', 'Imported # snippet', 'Imported # snippets'],
  exported: ['已导出 # 个片段到 ', 'Exported # snippet to ', 'Exported # snippets to '],
  skipped: ['；# 个图片、文件片段没有导出', '. Skipped # image or file snippet', '. Skipped # image or file snippets'],
  existing: ['没有新的片段，# 个都已经有了', 'This snippet already exists', 'All # snippets already exist'],
  duplicates: ['，跳过 # 个已有的', ', skipped # duplicate', ', skipped # duplicates'],
  invalid: ['，# 个名字或内容不合规没有导入', ', skipped # invalid entry', ', skipped # invalid entries'],
  duplicateKeywords: ['# 个关键词重名', '# duplicate keyword', '# duplicate keywords'],
  invalidKeywords: ['# 个关键词不合规', '# invalid keyword', '# invalid keywords'],
  recipes: ['# 个配方', '# recipe', '# recipes'],
  enabledSnippets: ['现在 # 个', 'Replace keywords in any app for # enabled snippet. Typed characters are matched in memory only.', 'Replace keywords in any app for # enabled snippets. Typed characters are matched in memory only.'],
  cannotMerge: ['# 条图片、视频或文件，不能合并粘贴', 'Cannot merge this selection because # item is an image, video or file.', 'Cannot merge this selection because # items are images, videos or files.'],
  items: ['# 条', '# item', '# items'],
  used: ['用过 # 次', 'Used once', 'Used # times'],
  times: ['# 次', '# time', '# times'],
  minutes: ['# 分钟', '# minute', '# minutes'],
  remaining: ['还剩 # 天', '# day remaining', '# days remaining'],
  delete: ['删除 # 条记录', 'Delete # clip', 'Delete # clips'],
  deleted: ['已删除 # 条记录', 'Deleted # clip', 'Deleted # clips'],
  willDelete: ['将删除 # 条记录', 'This will delete # clip', 'This will delete # clips'],
  copies: ['24 小时内复制 # 次', '# copy in 24h', '# copies in 24h'],
} as const;
export type CountKey = keyof typeof counts;
const plural = new Intl.PluralRules('en');
export function formatCount(key: CountKey, n: number, context?: LocaleContext): string {
  const ui = context?.ui ?? uiLocale;
  const template = counts[key][ui === 'zh-CN' ? 0 : plural.select(n) === 'one' ? 1 : 2];
  return template.replace('#', (context ? new Intl.NumberFormat(context.region) : nf).format(n));
}

export function clockFormatter({ region, hour12 }: Pick<LocaleContext, 'region' | 'hour12'>) {
  return new Intl.DateTimeFormat(region, { hour: '2-digit', minute: '2-digit', hourCycle: hour12 ? 'h12' : 'h23' });
}

export const formatRegion = () => isMas ? currentLocale() : { region: 'zh-CN', hour12: false };
function formatters() {
  const { region, hour12 } = formatRegion();
  const nf = new Intl.NumberFormat(region);
  const nf1 = new Intl.NumberFormat(region, { maximumFractionDigits: 1 });
  const rtf = new Intl.RelativeTimeFormat(uiLocale, { numeric: 'auto' });
  const dtf = new Intl.DateTimeFormat(region, { hourCycle: hour12 ? 'h12' : 'h23', month: 'long', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  return { nf, nf1, rtf, dtf };
}
let { nf, nf1, rtf, dtf } = formatters();
bindLocale(() => { ({ nf, nf1, rtf, dtf } = formatters()); });

export const fmtInt = (n: number): string => nf.format(n);
export const fmtDateTime = (t: number): string => dtf.format(t);

const midnight = (t: number) => new Date(t).setHours(0, 0, 0, 0);

/** 与 view.ts 的 groupOf 一致：跨日按本地日历日差（昨天 / 前天 / N天前），同日按整小时。 */
export const rel = (t: number, now = Date.now()): string => {
  const age = now - t;
  if (age < 45_000) return '刚刚';
  if (age < 3_600_000) return rtf.format(-Math.max(1, Math.floor(age / 60_000)), 'minute');
  // 日差四舍五入以吸收夏令时的 23 / 25 小时
  const dayDiff = Math.round((midnight(now) - midnight(t)) / 86_400_000);
  if (dayDiff === 0) return rtf.format(-Math.max(1, Math.trunc(age / 3_600_000)), 'hour');
  return rtf.format(-dayDiff, 'day');
};

const pad = (n: number) => String(n).padStart(2, '0');
export const fmtDur = (sec: number): string => {
  const s = Math.round(sec || 0);
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), ss = pad(s % 60);
  return h ? `${h}:${pad(m)}:${ss}` : `${pad(m)}:${ss}`;
};

export const fmtFps = (fps: number): string => `${Number(fps.toFixed(2))} fps`;

/** 原型顺序：编码、W × H、帧率；未知（0 / ''）的项省略。 */
export const videoChips = (v: { w: number; h: number; fps: number; codec: string }): string[] =>
  [v.codec, v.w && v.h ? `${v.w} × ${v.h}` : '', v.fps ? fmtFps(v.fps) : ''].filter(Boolean);

/** WebView 能内联播放的容器。 */
export const canInlinePlay = (ext: string): boolean => ['mp4', 'mov', 'm4v', 'webm'].includes(ext.toLowerCase());

export const fmtBytes = (n: number): string =>
  n < 1024 ? `${n} B` : n < 1048576 ? `${nf1.format(n / 1024)} KB` : `${nf1.format(n / 1048576)} MB`;

export type Filter = 'all' | 'fav' | 'snip' | 'meme' | Kind;
function labels() {
  const LABEL: Record<Kind, string> = {
    text: '文本', link: '链接', code: '代码', image: '图片', video: '视频', file: '文件',
  };
  const FILTERS: [Filter, string][] = [['all', '全部'], ['fav', '常用'], ['snip', '片段'], ['meme', '表情包'], ...(Object.entries(LABEL) as [Kind, string][])];
  const FL = Object.fromEntries(FILTERS) as Record<Filter, string>;
  return { LABEL, FILTERS, FL };
}
export let { LABEL, FILTERS, FL } = labels();
bindLocale(() => { ({ LABEL, FILTERS, FL } = labels()); });

export const isSnip = (r: { snippetBody: string | null }): boolean => r.snippetBody !== null;
/** 表情包库里的一个：同片段，是用户自己的东西，不算历史 */
export const isMeme = (r: { meme?: unknown }): boolean => r.meme != null;
// 仅历史记录进入“常用”。优先采用用户的选择，否则按设置中的使用次数判断。
export const isFav = (r: { uses: number; snippetBody: string | null; meme?: unknown; favoriteOverride?: boolean | null }, min: number): boolean =>
  !isSnip(r) && !isMeme(r) && (r.favoriteOverride ?? r.uses >= min);

export const truncate = (s: string, n: number): string => {
  const cs = [...s];
  return cs.length > n ? cs.slice(0, n).join('') + '…' : s;
};

export const host = (url: string): string => {
  try {
    return new URL(url).host;
  } catch {
    return '';
  }
};
export const isHttpUrl = (s: string): boolean => /^https?:\/\//.test(s);

export const TOK = /(\/\/.*|--\s.*)|('(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*"|`(?:\\.|[^`\\])*`)|\b(const|let|var|return|function|if|else|for|while|import|from|export|new|class|await|async|SELECT|FROM|WHERE|ORDER|BY|DESC|ASC|AND|OR|LIMIT|git|pnpm|npm|add)\b|\b(\d+(?:\.\d+)?)\b|(=>|>=|<=|[{}()[\];,=+*\/<>!&|?:])/g;

/** 单行代码的轻量高亮：注释 tc、字符串 ts、关键字 tk、数字 tn、标点 tp。 */
export const hlCode = (line: string): string => {
  let out = '', last = 0;
  for (const m of line.matchAll(TOK)) {
    const off = m.index ?? 0;
    const cls = m[1] ? 'tc' : m[2] ? 'ts' : m[3] ? 'tk' : m[4] ? 'tn' : 'tp';
    out += esc(line.slice(last, off)) + `<span class="${cls}">${esc(m[0])}</span>`;
    last = off + m[0].length;
  }
  return out + esc(line.slice(last));
};
