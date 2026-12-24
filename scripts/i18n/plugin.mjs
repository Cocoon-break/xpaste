// 仅处理源码中的界面文案。启动后不监听 DOM，不把剪贴板、笔记或用户输入送进词典。
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { literals, htmlKeys } from './extract.mjs';

const quote = JSON.stringify;
const token = /\$\{(\d+)\}/g;
const tags = /<\/?[a-z][\w-]*[ >]/i;
const slots = s => [...s.matchAll(token)].map(m => m[1]).sort().join(',');
const lookup = (dict, s) => Object.hasOwn(dict, s) ? dict[s] : s;

// 处理模板里的 HTML 文本与可见属性，保留标签、选择器和事件参数。
export function translateLiteral(s, dict) {
  if (!tags.test(s)) return lookup(dict, s);
  return s.replace(/(^|>)([^<>]+)(?=<|$)|((?:title|placeholder|aria-label|alt|data-tip|data-title|data-verb)=")([^"]+)"/g,
    (_, start, body, attr, value) => {
      if (attr) return attr + lookup(dict, value).replaceAll('"', '&quot;') + '"';
      const key = body.trim();
      return start + (key ? body.replace(key, () => lookup(dict, key)) : body);
    });
}

export function localizeTS(code, id, dict) {
  const edits = [];
  literals(code, id, (node, text, spans) => {
    const en = translateLiteral(text, dict);
    if (en === text) return;
    if (slots(text) !== slots(en)) throw Error('翻译占位符不一致：' + text);
    edits.push({ start: node.getStart(), end: node.end, en, spans });
  });
  // 从内向外替换。中英文共用一组按原顺序求值的插值表达式，避免重复执行副作用。
  const changes = [];
  function render(start, end) {
    let s = code.slice(start, end);
    for (const c of changes) if (c.start >= start && c.end <= end)
      s = s.slice(0, c.start-start) + c.value + s.slice(c.end-start);
    return s;
  }
  for (const {start, end, en, spans} of edits.reverse()) {
    let value;
    if (spans.length) {
      const expr = spans.map(({expression:e}) => '('+render(e.getStart(), e.end)+')');
      const zh = spans.map(({literal:l})=>l.text);
      const head = spans[0].parent.head.text;
      value = '__xpFormat('+quote([head,...zh])+','+quote(en)+',['+expr.join(',')+'])';
    } else value = '(__xpEnglish?'+quote(en)+':'+code.slice(start,end)+')';
    while (changes.length && changes.at(-1).start >= start && changes.at(-1).end <= end) changes.pop();
    changes.push({ start, end, value });
  }
  return render(0,code.length);
}

export async function storeI18n(withPro) {
  const read = name => JSON.parse(fs.readFileSync('scripts/i18n/'+name+'.json','utf8'));
  const base = {...read('html'), ...read('ts'), ...read('extra')};
  const pro = withPro ? {...base,...(await import(pathToFileURL(path.resolve('pro/web/en.ts')).href)).default} : base;
  const page = {};
  for (const file of ['index','card','health','pin','rec-frame','shot',...(withPro ? ['line','belt','meme','textedit'].map(k=>'pro/web/'+k) : [])]) {
    const dict = file.startsWith('pro/') ? pro : base;
    const keys = htmlKeys(fs.readFileSync(file+'.html','utf8'));
    page[file+'.html'] = Object.fromEntries(keys.map(k=>[k,lookup(dict,k)]));
  }
  const runtime = 'virtual:xpaste-locale';
  return {
    name:'xpaste-store-locales', enforce:'pre',
    resolveId(id) { if(id===runtime) return '\0'+runtime; },
    load(id) {
      if(id==='\0'+runtime) return `import {english,format,initPage,applyLanguage} from '/src/locale.ts';
        import {onUiLanguage} from '/src/api/language.ts';
        if(typeof document!=='undefined') {
          initPage(${quote(page)});
          if(location.pathname !== '/' && location.pathname !== '/index.html') void onUiLanguage(applyLanguage);
        }
        export {english,format};`;
    },
    transform(code,id) {
      const file = path.relative(process.cwd(),id).split(path.sep).join('/');
      if (!/^(src|pro\/web)\/.*\.ts$/.test(file) || file==='src/api/language.ts' || file==='src/locale.ts' || file==='src/channel.ts' || file==='pro/web/en.ts') return;
      const out = localizeTS(code,id,file.startsWith('pro/') ? pro : base);
      return {code: `import {english as __xpEnglish,format as __xpFormat} from '${runtime}';\n` + out, map:null};
    }
  };
}
