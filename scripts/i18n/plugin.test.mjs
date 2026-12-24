import { test } from 'node:test';
import assert from 'node:assert/strict';
import { localizeTS, storeI18n } from './plugin.mjs';
import { format, isEnglish } from '../../src/locale.ts';
import { htmlKeys } from './extract.mjs';
import fs from 'node:fs';

test('中文首选语言与英语回退',()=>{
  for(const lang of ['zh','zh-Hans-CN','zh_TW']) assert.equal(isEnglish(lang),false);
  for(const lang of ['en-GB','en-US','fr']) assert.equal(isEnglish(lang),true);
});
test('仅翻译应用源码，动态用户内容不做二次翻译或模板替换',()=>{
  const dict={'你好':'Hello','${0} 来自 ${1}':'From ${1}: ${0}'};
  const src='return `${clip} 来自 ${getApp("你好")}`';
  const code=localizeTS(src,'test.ts',dict);
  for(const en of [true,false]){
    let calls=0;
    const fn=new Function('__xpEnglish','__xpFormat','clip','getApp',code);
    const clip='你好 <img> ${1}';
    const result=fn(en,(...args)=>format(...args,en),clip,x=>{calls++;return x});
    assert.equal(calls,1);
    assert.equal(result,en?'From Hello: '+clip:clip+' 来自 你好');
  }
});
test('模板占位符遗漏阻止构建，属性和文本翻译不更改命令标识',()=>{
  assert.throws(()=>localizeTS('return `删除 ${n}`','test.ts',{'删除 ${0}':'Delete'}),/占位符/);
  const src="return '<button data-action=\"删除\" title=\"删除\">删除</button>'";
  const transformed=localizeTS(src,'test.ts',{'删除':'Delete'});
  assert.equal(new Function('__xpEnglish',transformed)(true),'<button data-action="删除" title="Delete">Delete</button>');
});
test('公开商店静态页面的中文文案有翻译，不依赖私有仓库',async()=>{
  const plugin=await storeI18n(false);
  const code=plugin.load(plugin.resolveId('virtual:xpaste-locale'));
  assert.ok(!code.includes('pro/web/'));
  const dict=Object.assign({},...['html','ts','extra'].map(name=>JSON.parse(fs.readFileSync('scripts/i18n/'+name+'.json'))));
  for(const page of ['index','card','pin','shot','health','rec-frame']){
    const keys=htmlKeys(fs.readFileSync(page+'.html','utf8'));
    assert.deepEqual(keys.filter(s=>!dict[s]),[],page);
  }
});

test('A6 设置、菜单、快捷键和读屏使用同一套功能名', () => {
  const dictionaries = ['html', 'ts', 'extra'].map(name =>
    JSON.parse(fs.readFileSync('scripts/i18n/' + name + '.json', 'utf8')));
  const labels = {
    '剪切板历史': 'Clipboard History', '历史记录': 'Clipboard History',
    '常用': 'Frequently Used', '片段': 'Snippets', '便签': 'Quick Notes',
    '晾衣绳便签': 'Quick Notes', '传送带': 'Paste Queue', '贴图': 'Floating Images',
    '改字': 'Edit Text in Images', '表情包制作': 'Meme Maker',
    '长截图': 'Scrolling Screenshot', '休息提醒': 'Break Reminders',
    '健康管家': 'Wellness Reminders',
  };
  const base = Object.assign({}, ...dictionaries);
  for (const [key, name] of Object.entries(labels)) {
    assert.equal(base[key], name, key);
    for (const dict of dictionaries) {
      if (key in dict) assert.equal(dict[key], name, key);
      if (key + '快捷键' in dict) assert.equal(dict[key + '快捷键'], name + ' shortcut');
    }
  }
  for (const dict of dictionaries) {
    for (const value of Object.values(dict)) {
      assert.doesNotMatch(value, /clothesline|conveyor belt|screen pins|scrolling capture|\bfrequent\b/i);
    }
  }
  const src = 'return \'<button data-action="line" aria-label="已挂在晾衣绳上">挂到晾衣绳</button><button data-action="belt">放上传送带</button>\'';
  const render = new Function('__xpEnglish', localizeTS(src, 'test.ts', base));
  assert.equal(render(true), '<button data-action="line" aria-label="In Quick Notes">Add to Quick Notes</button><button data-action="belt">Add to Paste Queue</button>');
  assert.equal(render(false), new Function(src)());
});

test('A6 同一窗口切换语言后，已注册的快捷键回调按当前语言报告冲突', async () => {
  const { default: ts } = await import('typescript');
  const main = fs.readFileSync('src/main.ts', 'utf8');
  // 只执行真实的快捷键监听和占用检查，避免初始化原生窗口。
  const listener = main.slice(main.indexOf('const hkOpts ='), main.indexOf('\n});', main.indexOf('await onHotkeyPressed(')) + 4);
  const status = main.slice(main.indexOf('void hotkeyStatus()'), main.indexOf('shotDir.pending = st.shotDir'));
  const plugin = await storeI18n(false);
  const code = plugin.transform(listener + '\nfunction checkStatus() {\n' + status + '\n}', 'src/main.ts').code;
  const body = ts.transpileModule(code.slice(code.indexOf('\n')), {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext },
  }).outputText;
  const fields = Object.fromEntries(['shot', 'rec', 'tr', 'pins', 'line', 'belt', 'beltBack', 'mixer', 'meme', 'edit', 'snippet']
    .map(name => [name + 'Key', { input: name }]));
  let message;
  for (const field of Object.values(fields)) field.setHelp = text => { message = text; };
  const load = new Function(...Object.keys(fields), 'format', `return (async () => {
    let __xpEnglish = false, hotkeyGot, press;
    const __xpFormat = (...args) => format(...args, __xpEnglish);
    const onHotkeyPressed = fn => { press = fn; };
    const hotkeyStatus = () => Promise.resolve({ meme: true });
    const hkOn = input => input === 'pins', hotkeyIn = 'panel', isMas = true;
    const S = { settings: {}, line: { available: true } };
    ${body}
    return { press, checkStatus, language: en => { __xpEnglish = en; } };
  })()`);
  const panel = await load(...Object.values(fields), format);
  panel.language(true);
  panel.press('meme');
  assert.equal(message, 'Floating Images and Meme Maker need different shortcuts');
  panel.checkStatus();
  await Promise.resolve();
  assert.equal(message, 'Meme Maker shortcut unavailable. Choose another.');
  panel.language(false);
  panel.press('meme');
  assert.equal(message, '贴图快捷键不能与表情包制作快捷键相同');
});
