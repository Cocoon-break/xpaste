// 图中文字：信息栏字段与列表命中片段。纯函数。
import { esc, fmtInt, matchRanges, type SearchStyle } from './format.ts';

const LABELS = ['待识别', '', '无文字', '识别失败', '已跳过', '本机不支持'];

/** 状态见 `RecordSummary.ocrState`；1（有文字）给字数，按字符计。4 不写原因：后端对“图片过大”与“关闭识别”都记跳过 */
export const ocrLabel = (state: number, text?: string | null): string =>
  state === 1 ? `${fmtInt([...(text ?? '')].length)} 字` : (LABELS[state] ?? '');

/** 设置里的进度：`done` 为待识别以外的图片数（含失败、跳过、本机不支持），`total` 为未删除图片数 */
export const ocrProgressLabel = (done: number, total: number): string =>
  `已处理 ${fmtInt(done)} / ${fmtInt(total)}`;

/** 命中前保留的字符数：列表元信息一行放不下整段片段，关键词要落在省略号之前 */
const LEAD = 4;

/** 仅高亮首处，片段中保留原文。 */
export const snippetHTML = (snippet: string, q: string, style?: SearchStyle): string => {
  const match = matchRanges(snippet, q, style).next().value;
  if (!match) return esc(snippet);
  const [start, end] = match;
  const pre = [...snippet.slice(0, start)];
  const head = pre.length > LEAD ? '…' + pre.slice(-LEAD).join('') : pre.join('');
  return `${esc(head)}<mark>${esc(snippet.slice(start, end))}</mark>${esc(snippet.slice(end))}`;
};
