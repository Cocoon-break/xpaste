// 片段对话框的纯逻辑：关键词校验、互为开头的提醒、自动展开旁的说明、插入占位符（M25 规则 12、14、15）
import { esc } from './format.ts';

/** 和后端同一套文案：去掉首尾空白后不能有空白、最多 32 个字符、区分大小写不能和别的片段重名；空串表示没问题。 */
export const keywordError = (v: string, others: { id: number; name: string; kw: string | null }[], selfId: number | null): string => {
  const kw = v.trim();
  if (!kw) return '';
  if (/\s/.test(kw)) return '关键词不能有空格';
  if ([...kw].length > 32) return '关键词不能超过 32 个字符';
  const o = others.find((x) => x.id !== selfId && x.kw === kw);
  return o ? `关键词“${kw}”已被片段“${o.name}”使用` : '';
};

/** 和另一个允许自动展开的关键词互为开头：打长的会先展开成短的，只提醒不拦。 */
export const prefixClash = (v: string, others: { id: number; kw: string | null; auto: boolean }[], selfId: number | null): { short: string; long: string } | null => {
  const kw = v.trim();
  const o = kw ? others.find((x) => x.id !== selfId && x.auto && x.kw && x.kw !== kw && (x.kw.startsWith(kw) || kw.startsWith(x.kw))) : undefined;
  if (!o?.kw) return null;
  return o.kw.length < kw.length ? { short: o.kw, long: kw } : { short: kw, long: o.kw };
};

/** “允许自动展开”旁的说明；link=false 时不带“去打开”（设置已经开在下面）。 */
export const autoNote = (kw: string, err: string, clash: { short: string; long: string } | null, globalOn: boolean, link = true): { html: string; warn: boolean } => {
  const v = kw.trim();
  if (!v) return { html: '先填关键词才能自动展开', warn: false };
  if (err) return { html: '', warn: false };
  if (!globalOn) return { html: `设置里的自动展开还没打开${link ? ' · <button class="lnk" type="button" data-go>去打开</button>' : ''}`, warn: false };
  if (clash) return { html: `打 <code>${esc(clash.long)}</code> 时会先展开成 <code>${esc(clash.short)}</code> 的内容`, warn: true };
  return { html: `在任何应用里打出 <code>${esc(v)}</code> 就换成内容`, warn: false };
};

/** 把占位符插到选区（替换选中的字），光标停在占位符后面。 */
export const insertAt = (text: string, start: number, end: number, token: string): { text: string; caret: number } => ({
  text: text.slice(0, start) + token + text.slice(end),
  caret: start + token.length,
});

const pad = (n: number) => String(n).padStart(2, '0');
/** 占位符按钮下的说明，带当天日期和当时时间作例子。 */
export const phHelp = (d: Date, system = false): string => system
  ? '{cursor} · {clipboard} · {date} · {time} — ' + '日期和时间按系统格式插入'
  :
  `{cursor} 粘贴后光标停在这里，{clipboard} 换成当时剪切板里的文字，{date}、{time} 换成当天日期（${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}）和当时时间（${pad(d.getHours())}:${pad(d.getMinutes())}）；别的花括号原样保留`;


/** 与 SQLite NOCASE 及 Rust eq_ignore_ascii_case 一致，保留冲突关键词的原文。 */
export function expansionConflicts(items: { kw: string | null; auto: boolean }[]): string[] {
  const groups = new Map<string, string[]>();
  for (const { kw, auto } of items) {
    if (!auto || !kw) continue;
    const key = kw.replace(/[A-Z]/g, c => c.toLowerCase());
    const group = groups.get(key) ?? [];
    group.push(kw);
    groups.set(key, group);
  }
  return [...groups.values()].filter(group => group.length > 1).flat();
}
