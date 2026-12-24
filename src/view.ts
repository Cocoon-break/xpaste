// 视图状态：过滤、排序、分组、选中、撤销。纯函数，不碰 DOM。
import type { RecordSummary } from './api/types';
import { FILTERS, searchKey, type SearchStyle, isFav, isMeme, isSnip, type Filter } from './format.ts';
import { memeOrder } from './meme-grid.ts';

const isHist = (r: RecordSummary) => !isSnip(r) && !isMeme(r);

/** `min`：进入“常用”的使用次数（设置 frequentMinUses）。`searching`：有搜索词时“全部”才包含片段和表情包（M25 规则 2）。 */
export const inFilter = (r: RecordSummary, f: Filter, min: number, searching: boolean): boolean =>
  f === 'snip' ? isSnip(r) : f === 'meme' ? isMeme(r) : f === 'all' ? isHist(r) || searching : f === 'fav' ? isFav(r, min) : isHist(r) && r.kind === f;

/** 表情包分类只在 Pro 在这个构建里、开着表情包制作、不是精简模式时出现；试用过期照常出现（库是用户自己的数据） */
export const memeCategory = (available: boolean, enabled: boolean, compact: boolean): boolean => available && enabled && !compact;

/** 分类栏上的分类：全部、常用、片段、表情包 ｜ 文本……；没有表情包分类时去掉它 */
export const tabFilters = (meme: boolean): Filter[] => FILTERS.map(([k]) => k).filter((k) => meme || k !== 'meme');

/** 片段关键词对搜索词的档次（M25 规则 12，采用搜索偏好）：0 完全一样，1 以搜索词开头，2 其他（含没有关键词、没有搜索词） */
export const kwRank = (r: RecordSummary, q: string, style?: SearchStyle): 0 | 1 | 2 => {
  if (!r.snippetKeyword || !q) return 2;
  const k = searchKey(r.snippetKeyword, style), t = searchKey(q.trim(), style);
  return !k || !t ? 2 : k === t ? 0 : k.startsWith(t) ? 1 : 2;
};

/** 分类 ∩ 搜索结果（`null` 表示无搜索），常用按次数排，表情包按用过次数、上次使用排，其余片段、表情包在前，
 *  片段里关键词完全对上、前缀对上的依次在前（`q` 为搜索词），置顶优先，日期分组内按命中等级、原有次序排序。 */
export const visible = (
  records: Map<number, RecordSummary>,
  f: Filter,
  matchIds: Set<number> | Map<number, number> | null,
  min: number,
  q = '',
  style?: SearchStyle,
): RecordSummary[] => {
  const rows = [...records.values()]
    .filter((r) => inFilter(r, f, min, matchIds !== null) && (matchIds === null || matchIds.has(r.id)));
  if (f === 'fav') return rows.sort((a, b) => b.uses - a.uses || b.copiedAt - a.copiedAt);
  if (f === 'meme') return rows.sort(memeOrder);

  const now = Date.now();
  const ranks = q.trim() && matchIds instanceof Map ? matchIds : null;
  const group = ranks && new Map(rows.map(r => [r.id, groupOf(r, f, now)]));
  return rows.sort((a, b) =>
    Number(isSnip(b)) - Number(isSnip(a)) || Number(isMeme(b)) - Number(isMeme(a))
    || kwRank(a, q, style) - kwRank(b, q, style) || Number(b.pinned) - Number(a.pinned)
    || (ranks && group && group.get(a.id) === group.get(b.id) ? (ranks.get(a.id) ?? 3) - (ranks.get(b.id) ?? 3) : 0)
    || (isMeme(a) && isMeme(b) ? memeOrder(a, b) : 0)
    || b.copiedAt - a.copiedAt || b.id - a.id,
  );
};

const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();

export const groupOf = (r: RecordSummary, f: Filter, now = Date.now()): string => {
  if (isSnip(r)) return '片段';
  if (isMeme(r)) return '表情包';
  if (f === 'fav') return '按使用次数排序';
  if (r.pinned) return '置顶';
  const t = new Date(r.copiedAt), d = new Date(now);
  if (sameDay(t, d)) return '今天';
  d.setDate(d.getDate() - 1);
  return sameDay(t, d) ? '昨天' : '更早';
};

/** 按 `groupOf` 把已排序的 `vis` 切成连续分组。 */
export const groups = (vis: RecordSummary[], f: Filter, now = Date.now()): { name: string; rows: RecordSummary[] }[] => {
  const out: { name: string; rows: RecordSummary[] }[] = [];
  for (const r of vis) {
    const name = groupOf(r, f, now);
    if (out[out.length - 1]?.name !== name) out.push({ name, rows: [] });
    out[out.length - 1].rows.push(r);
  }
  return out;
};

/** 各分类条数，基于全部记录，不受搜索影响。 */
export const counts = (records: Map<number, RecordSummary>, min: number): Record<Filter, number> => {
  const c = Object.fromEntries(FILTERS.map(([f]) => [f, 0])) as Record<Filter, number>;
  for (const r of records.values()) {
    if (isSnip(r) || isMeme(r)) {
      c[isSnip(r) ? 'snip' : 'meme']++;
      continue;
    }
    c.all++;
    c[r.kind]++;
    if (isFav(r, min)) c.fav++;
  }
  return c;
};

/** 删除 `removedId` 后应选中的：下一条，否则上一条，否则 `null`。 */
export const nextSelection = (vis: RecordSummary[], removedId: number): number | null => {
  const i = vis.findIndex((r) => r.id === removedId);
  if (i < 0) return null;
  return vis[i + 1]?.id ?? vis[i - 1]?.id ?? null;
};

export const ensureSelection = (vis: RecordSummary[], sel: number | null): number | null =>
  vis.some((r) => r.id === sel) ? sel : (vis[0]?.id ?? null);

/** Mod+←/→ 循环切换；`meme` 为假时跳过表情包分类 */
export const cycleFilter = (f: Filter, dir: 1 | -1, meme: boolean): Filter => {
  const fs = tabFilters(meme), i = fs.indexOf(f);
  return fs[(i + dir + fs.length) % fs.length];
};

/** 记住的分类：`remembered` 是用户自己选的（持久化成 lastFilter）；`byHotkey` 表示当前分类是片段快捷键带进来的 */
export type FilterMemo = { remembered: Filter; byHotkey: boolean };
/** 切到分类 `k` 后的记忆（M25 规则 13）：片段快捷键带进的“片段”不记住，用户自己切分类才记住（包括自己点回“片段”）。
 * 调用方只在分类真的变了时调用 */
export const filterMemo = (m: FilterMemo, k: Filter, byHotkey: boolean): FilterMemo =>
  byHotkey ? { ...m, byHotkey: true } : { remembered: k, byHotkey: false };

/** 异步结果的序号早于最新请求时丢弃。 */
export const isStale = (seq: number, latest: number): boolean => seq < latest;

export const UNDO_MS = 5000;
export type UndoState = { ids: number[]; title: string; expiresAt: number } | null;

/** 只保留最后一次删除：总是替换 `prev`。 */
export const armUndo = (_prev: UndoState, ids: number[], title: string, now: number): UndoState => ({
  ids,
  title,
  expiresAt: now + UNDO_MS,
});

export const canUndo = (u: UndoState, now: number): boolean => u !== null && now < u.expiresAt;

/** 去掉已不存在的 id；剩不到 2 个时不算多选，返回空集合。 */
export const pruneMulti = (multi: Set<number>, records: Map<number, RecordSummary>): Set<number> => {
  const kept = new Set([...multi].filter((id) => records.has(id)));
  return kept.size < 2 ? new Set() : kept;
};

/** 放上传送带的顺序：有多选按选中的先后，否则只放当前选中的；都没有返回空。 */
export const putOrder = (sel: number | null, multi: number[]): number[] =>
  multi.length ? multi : sel === null ? [] : [sel];

/** Shift 点击连选：`from`、`to` 在 `vis` 中的闭区间，与方向无关；找不到端点时返回空。 */
export const rangeIds = (vis: RecordSummary[], from: number, to: number): number[] => {
  const a = vis.findIndex((r) => r.id === from), b = vis.findIndex((r) => r.id === to);
  if (a < 0 || b < 0) return [];
  return vis.slice(Math.min(a, b), Math.max(a, b) + 1).map((r) => r.id);
};

/**
 * 片段对话框要不要改内容（M25）：只读（超长文字只预览了前 200 KB）一律不改；
 * 输入框会把 CRLF、单独的 CR 归一成 LF，比较前两边都归一，没动过就返回 null，免得改名也把富文本、链接摘要冲掉。
 */
export const snippetTextChange = (current: string, baseline: string, readOnly: boolean): string | null => {
  const nl = (s: string) => s.replace(/\r\n?/g, '\n');
  return readOnly || nl(current) === nl(baseline) ? null : current;
};

/** 文字类记录：能粘贴为纯文本（M09 规则 7）、能合并粘贴（规则 8）。后端 plain_flavors / merged_text 用同一组类型 */
export const isTextKind = (k: RecordSummary['kind']): boolean => k === 'text' || k === 'code' || k === 'link';

/** 选中的这几条能不能合并粘贴（M09 规则 8）：都是文字类（含这几类的片段），图片、视频、文件不行 */
export const mergeable = (rs: RecordSummary[]): boolean => rs.length > 0 && rs.every((r) => isTextKind(r.kind));

/** 选中的这几条能不能拼成一张图（M09 规则 8）：至少 2 条，且全是图片 */
export const collageable = (rs: RecordSummary[]): boolean => rs.length >= 2 && rs.every((r) => r.kind === 'image');

/** Shift 连选（M25 规则 6）：从锚点到 `to` 的连续几行，顺序从锚点往 `to`（就是合并粘贴的先后）；往回按会收回 */
export const extendRange = (vis: RecordSummary[], anchor: number, to: number): number[] => {
  const ids = rangeIds(vis, anchor, to);
  return vis.findIndex((r) => r.id === anchor) <= vis.findIndex((r) => r.id === to) ? ids : ids.reverse();
};
