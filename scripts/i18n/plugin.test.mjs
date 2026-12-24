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
