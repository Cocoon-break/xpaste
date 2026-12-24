// 面板译文区块（M26 规则 3）。纯函数，状态由 main.ts 按记录 id 保存。
import type { Engines, RecordSummary, TranslationPair } from './api/types';
import { isMas } from './channel.ts';
import { preferredTarget } from './locale.ts';
import { esc } from './format.ts';

/** engine：翻译方式标签 `system` / `openai:{模型 ID}`（M26 规则 16） */
export type Tr = { from?: string; pick?: string; pair?: TranslationPair; text: string; lang: string; engine: string; state: 'busy' | 'done' | 'cut' | 'fail'; error?: string };
export type Engine = 'system' | 'openai';

export const LANG_LABEL: Record<string, string> = {
  get 'zh-Hans'() { return '简体中文'; },
  get 'zh-Hant'() { return '繁體中文'; },
  get en() { return 'English'; },
  get ja() { return '日本語'; },
  get ko() { return '한국어'; },
  es: 'Español',
  fr: 'Français',
  de: 'Deutsch',
  it: 'Italiano',
  pt: 'Português',
};

export const pairLabel = ({source, target}: Pick<TranslationPair, 'source' | 'target'>) =>
  `${LANG_LABEL[source] ?? source} → ${LANG_LABEL[target] ?? target}`;

export function targetFields(primary: string, secondary: string, preferred: string[]) {
  return {
    translatePrimary: primary,
    translateLang: primary === 'system' ? preferredTarget(preferred) : primary,
    translateSecondary: secondary || null,
  };
}

export const sameLanguage = (a: string, b: string) => !!b && a.split('-')[0] === b.split('-')[0];

// 系统下载支持菜单外来源，重试时这类语言仍交给系统识别。
export const retrySource = (code: string) => Object.prototype.hasOwnProperty.call(LANG_LABEL, code) ? code : '';

export function requestLanguages(source?: string, target?: string, pending?: { source?: string; target?: string }) {
  return { source: source ?? pending?.source, target: target ?? pending?.target };
}

export function canRetryPack(original: number, current: number, source: string, target: string,
  selectedSource: string, selectedTarget: string) {
  return original === current && source === selectedSource && target === selectedTarget;
}

export function acceptsDelta(req: { n: number; source?: string; target?: string } | undefined,
  seq: number, source: string | null, target: string) {
  return req?.n === seq && (!req.source || req.source === source) && (!req.target || req.target === target);
}

export const langOptions = (pick: string) => [['', '自动'], ...Object.entries(LANG_LABEL)]
  .map(([v, l]) => `<option value="${v}"${v === pick ? ' selected' : ''}>${l}</option>`).join('');

/** 文本、代码（含片段）可翻译；图片、文件在「图中文字」有文字时翻译识别文字（M26 规则 1） */
export const translatable = (r: Pick<RecordSummary, 'kind' | 'ocrState'>): boolean =>
  r.kind === 'text' || r.kind === 'code' || ((r.kind === 'image' || r.kind === 'file') && r.ocrState === 1);

/** 翻译方式标注：`system` → 系统翻译，`openai:{模型}` → AI（模型），认不出为空（M26 规则 16） */
export function engineLabel(tag: string): string {
  if (tag === 'system') return '系统翻译';
  if (!tag.startsWith('openai:')) return '';
  const m = tag.slice(7);
  return m ? `AI（${m}）` : 'AI';
}

/** 能换用的另一种：只在另一种能用时给出，否则 null（M26 规则 16） */
export function otherEngine(tag: string, avail: Engines): Engine | null {
  if (tag === 'system') return avail.openai ? 'openai' : null;
  if (tag.startsWith('openai:')) return avail.system ? 'system' : null;
  return null;
}

/** 翻译中换用后，被接替的请求迟到的增量：方式与这次指定的 `want` 不同就丢掉；没指定时都收（M26 规则 16） */
export const staleDelta = (engine: string, want: Engine | undefined): boolean =>
  want !== undefined && (engine === 'system') !== (want === 'system');

const MODEL_MAX = 24;

/** 默认展开、不可折叠；翻译中只有换用按钮。标题行带翻译方式，模型 ID 太长截断、悬停看完整值；
 *  other 为能换用的另一种，有就多一个换用按钮，翻译中也有（中止当前请求，M26 规则 16） */
export function trBlockHTML(tr: Tr, mono: boolean, other: Engine | null): string {
  const full = engineLabel(tr.engine);
  const model = [...tr.engine.slice(7)];
  const label = tr.engine.startsWith('openai:') && model.length > MODEL_MAX ? `AI（${model.slice(0, MODEL_MAX).join('')}…）` : full;
  const TITLE = { busy: '翻译中…', cut: '翻译中断', fail: '翻译失败' };
  const SWITCH = { system: '换用系统翻译', openai: '换用 AI 翻译' };
  const target = tr.pair ? pairLabel(tr.pair) : LANG_LABEL[tr.lang] ?? tr.lang;
  const title = (tr.state === 'done' ? `译文 · ${target}` : TITLE[tr.state]) + (label ? ` · ${label}` : '');
  const tip = label !== full ? ` title="${esc(full)}"` : '';
  const again = '<button class="btn sm" type="button" data-tr="again">重新翻译</button>';
  const sw = other ? `<button class="btn sm" type="button" data-tr="switch" data-engine="${other}">${SWITCH[other]}</button>` : '';
  const acts = tr.state === 'busy' ? (sw && `<div class="tr-actions">${sw}</div>`)
    : `<div class="tr-actions">${tr.state === 'done' ? '<button class="btn sm" type="button" data-tr="copy">复制译文</button>' : ''}${again}${sw}</div>`;
  const body = tr.text ? `<pre class="tr-text${mono ? ' mono' : ''}">${esc(tr.text)}</pre>` : '';
  const err = tr.error ? `<p class="tr-err">${esc(tr.error ?? '')}</p>` : '';
  const choices = tr.state === 'busy' ? '' : `<div class="tr-head">
    <label>原文语言<select data-source>${langOptions(tr.from ?? '')}</select></label>
    <label>目标语言<select data-target>${langOptions(tr.pick ?? '')}</select></label>
    ${isMas ? '<button type="button" class="btn sm" data-tr="settings">设置第二语言</button>' : ''}</div>`;
  return `<section class="tr-block" data-state="${tr.state}"><header class="tr-head"><span${tip}>${esc(title)}</span>${acts}</header>${body}${err}${choices}</section>`;
}

export const trAfterDelta = (prev: Tr | undefined, lang: string, engine: string, piece: string): Tr =>
  ({ text: (prev?.text ?? '') + piece, lang, engine, state: 'busy' });

/** 成功以返回的完整译文为准；失败时已收到文字算中断（保留已收到的部分），否则算失败。失败时 engine 是请求时的方式 */
export function trAfterEnd(prev: Tr | undefined, res: { ok: true; pair?: TranslationPair | null; text: string; lang: string; engine: string } | { ok: false; error: string; engine: string }): Tr {
  if (res.ok) return { ...(res.pair && {pair: res.pair}), text: res.text, lang: res.lang, engine: res.engine, state: 'done' };
  const text = prev?.text ?? '';
  return { text, lang: prev?.lang ?? '', engine: res.engine, state: text ? 'cut' : 'fail', error: res.error };
}

// 原文未变时保留在途请求。返回是否还需作废这条记录的语言包下载重试。
export function invalidateRecordTranslation(id: number, changed: boolean, requests: Map<number, unknown>,
  translations: Map<number, unknown>, packOwner: number | null): boolean {
  if (!changed) return false;
  requests.delete(id);
  translations.delete(id);
  return packOwner === id;
}
