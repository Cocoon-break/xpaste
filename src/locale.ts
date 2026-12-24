import { isMas } from './channel.ts';

export type Language = 'system' | 'zh-CN' | 'en-US';
const preferenceKey = 'xpaste.uiLanguage';
export const languageOf = (value: unknown): Language =>
  value === 'en-US' || value === 'zh-CN' ? value : 'system';
export const isEnglish = (language: string) => !/^zh(?:-|_|$)/i.test(language);
const active = isMas && typeof document !== 'undefined';
export let language = active ? languageOf(localStorage.getItem(preferenceKey)) : 'system';
const useEnglish = () => active && isEnglish(language === 'system' ? navigator.language : language);
export let english = useEnglish();
export let uiLocale = english ? 'en-US' : 'zh-CN';

const bindings: (() => void)[] = [];
// 格式化器和分类名称先于各窗口重绘更新。
export function bindLocale(update: () => void) {
  if (active) bindings.push(update);
}

export function applyLanguage(value: string) {
  language = languageOf(value);
  if (useEnglish() === english) return;
  english = useEnglish();
  uiLocale = english ? 'en-US' : 'zh-CN';
  for (const update of bindings) update();
  window.dispatchEvent(new Event('xpaste-language-changed'));
}

export function rememberLanguage(value: Language) {
  localStorage.setItem(preferenceKey, value);
  applyLanguage(value);
}

export function format(zh: string[], en: string, values: unknown[], useEnglish = english): string {
  if (useEnglish) return en.replace(/\$\{(\d+)\}/g, (_, i) => String(values[Number(i)]));
  return zh.reduce((s, part, i) => s + (i ? String(values[i - 1]) : '') + part, '');
}
export function initPage(pages: Record<string, Record<string, string>>) {
  const path = location.pathname.replace(/^\//, '') || 'index.html';
  const dictionary = pages[path] ?? {};
  // 只绑定首次解析的页面文案。之后插入的剪贴板、笔记和表单输入不会进入词典。
  function bind(original: string, read: () => string | null, write: (s: string) => void) {
    const key = original.trim();
    if (!Object.prototype.hasOwnProperty.call(dictionary, key) || key === dictionary[key]) return;
    const translated = original.replace(key, () => dictionary[key]);
    let previous = original;
    bindings.push(() => {
      if (read() !== previous) return;
      previous = english ? translated : original;
      write(previous);
    });
  }
  bindings.push(() => { document.documentElement.lang = english ? 'en' : 'zh-CN'; });
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const node = n;
    if (node.nodeValue && !node.parentElement?.matches('script,style'))
      bind(node.nodeValue, () => node.nodeValue, s => { node.nodeValue = s; });
  }
  bind(document.title, () => document.title, s => { document.title = s; });
  for (const el of document.querySelectorAll('*')) {
    for (const attr of ['title','aria-label','placeholder','alt','data-tip','data-title','data-verb']) {
      const v = el.getAttribute(attr);
      if (!v) continue;
      // 悬停提示会把 title 移到 data-tip，有时还会补充无障碍名称。
      const current = () => attr === 'title' && !el.hasAttribute('title') ? 'data-tip' : attr;
      bind(v, () => el.getAttribute(current()), s => {
        const name = current();
        if (attr === 'title' && name === 'data-tip' && el.getAttribute('aria-label') === el.getAttribute(name))
          el.setAttribute('aria-label', s);
        el.setAttribute(name, s);
      });
    }
  }
  for (const update of bindings) update();
  window.addEventListener('storage', e => {
    if (e.key === preferenceKey) applyLanguage(languageOf(e.newValue));
  });
  window.addEventListener('languagechange', () => applyLanguage(language));
}

export type LocaleContext = {
  ui: 'zh-CN' | 'en-US';
  preferred: string[];
  region: string;
  hour12: boolean;
};
export type SystemLocale = Omit<LocaleContext, 'ui'>;

export function localeContext(ui: LocaleContext['ui'], os: SystemLocale): LocaleContext {
  // NSLocale 会附带 @calendar 等选项，Intl 需要 BCP 47 标签。
  let region: string;
  try {
    region = new Intl.Locale(os.region.split('@')[0].replace(/_/g, '-')).baseName;
  } catch {
    region = new Intl.DateTimeFormat().resolvedOptions().locale;
  }
  return { ui, preferred: [...os.preferred], region, hour12: os.hour12 };
}

export function preferredTarget(preferred: string[]): string {
  for (const tag of preferred) {
    try {
      const locale = new Intl.Locale(tag.replace(/_/g, '-'));
      if (locale.language === 'zh') return locale.maximize().script === 'Hant' ? 'zh-Hant' : 'zh-Hans';
      if (['en', 'ja', 'ko', 'es', 'fr', 'de', 'it', 'pt'].includes(locale.language)) return locale.language;
    } catch { /* 略过无效标识，继续检查下一种系统语言。 */ }
  }
  return 'en';
}

let system: SystemLocale = {
  preferred: [...(globalThis.navigator?.languages ?? [])],
  region: new Intl.DateTimeFormat().resolvedOptions().locale,
  hour12: new Intl.DateTimeFormat(undefined, { hour: 'numeric' }).resolvedOptions().hour12 ?? false,
};
export const currentLocale = () => localeContext(english ? 'en-US' : 'zh-CN', system);

export function watchSystemLocale(read: () => Promise<SystemLocale>) {
  let request = 0;
  async function refresh() {
    const id = ++request;
    const next = await read().catch(() => null);
    if (!next || id !== request || !Array.isArray(next.preferred) || typeof next.region !== 'string'
      || typeof next.hour12 !== 'boolean' || JSON.stringify(next) === JSON.stringify(system)) return;
    system = next;
    for (const update of bindings) update();
    window.dispatchEvent(new Event('xpaste-region-changed'));
  }
  window.addEventListener('focus', refresh);
  window.addEventListener('languagechange', refresh);
  void refresh();
}
