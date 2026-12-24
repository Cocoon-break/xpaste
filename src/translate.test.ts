import { test } from 'node:test';
import assert from 'node:assert/strict';
import { invalidateRecordTranslation, requestLanguages, retrySource, targetFields, acceptsDelta, sameLanguage, canRetryPack, engineLabel, otherEngine, staleDelta, translatable, trAfterDelta, trAfterEnd, trBlockHTML } from './translate.ts';

test('可翻译的类型', () => {
  const r = (kind: string, ocrState = 0) => ({ kind, ocrState }) as any;
  assert.deepEqual(['text', 'code', 'link', 'video', 'image', 'file'].map((k) => translatable(r(k))), [true, true, false, false, false, false]);
  assert.equal(translatable(r('image', 1)), true);
  assert.equal(translatable(r('file', 1)), true);
  assert.equal(translatable(r('image', 3)), false);
});

test('增量与结束', () => {
  let t = trAfterDelta(undefined, 'zh-Hans', 'system', '构建');
  t = trAfterDelta(t, 'zh-Hans', 'system', '失败');
  assert.deepEqual(t, { text: '构建失败', lang: 'zh-Hans', engine: 'system', state: 'busy' });
  const done = trAfterEnd(t, { ok: true, text: '构建失败。', lang: 'zh-Hans', engine: 'system' });
  assert.deepEqual(done, { text: '构建失败。', lang: 'zh-Hans', engine: 'system', state: 'done' });
  assert.deepEqual(trAfterEnd(t, { ok: false, error: '翻译超时', engine: 'system' }), { text: '构建失败', lang: 'zh-Hans', engine: 'system', state: 'cut', error: '翻译超时' });
  assert.equal(trAfterEnd(undefined, { ok: false, error: '翻译超时', engine: 'system' }).state, 'fail');
  const f = trAfterEnd({ text: '', lang: '', engine: 'system', state: 'busy' }, { ok: false, error: '翻译超时', engine: 'openai:m' });
  assert.equal(f.state, 'fail');
  assert.equal(f.engine, 'openai:m');
});

test('区块标题、按钮与转义', () => {
  const h = trBlockHTML({ text: '<b>', lang: 'en', engine: 'system', state: 'done' }, false, null);
  assert.match(h, /^<section class="tr-block" data-state="done"/);
  assert.match(h, /译文 · English/);
  assert.match(h, /data-tr="copy"/);
  assert.match(h, /data-tr="again"/);
  assert.match(h, /&lt;b&gt;/);
  const busy = trBlockHTML({ text: '', lang: 'en', engine: 'system', state: 'busy' }, false, null);
  assert.match(busy, /翻译中…/);
  assert.doesNotMatch(busy, /data-tr=/);
  // 翻译中也能换用（M26 规则 16）：只有换用按钮
  const busySw = trBlockHTML({ text: '', lang: 'en', engine: 'system', state: 'busy' }, false, 'openai');
  assert.match(busySw, /<div class="tr-actions"><button class="btn sm" type="button" data-tr="switch" data-engine="openai">换用 AI 翻译<\/button><\/div>/);
  assert.doesNotMatch(busySw, /data-tr="(copy|again)"/);
  const f = trBlockHTML({ text: '半', lang: 'en', engine: 'system', state: 'cut', error: '翻译超时' }, true, null);
  assert.match(f, /翻译中断/); assert.match(f, /翻译超时/); assert.match(f, /class="tr-text mono"/);
  assert.doesNotMatch(f, /data-tr="copy"/);
  assert.match(f, /data-tr="again"/);
  const x = trBlockHTML({ text: '', lang: '', engine: 'system', state: 'fail', error: '<x>' }, false, null);
  assert.match(x, /翻译失败/); assert.match(x, /&lt;x&gt;/); assert.match(x, /data-tr="again"/);
});

test('翻译中换用：被接替的请求迟到的增量按方式丢掉', () => {
  assert.equal(staleDelta('openai:m', undefined), false);
  assert.equal(staleDelta('system', undefined), false);
  assert.equal(staleDelta('openai:m', 'system'), true);
  assert.equal(staleDelta('system', 'system'), false);
  assert.equal(staleDelta('system', 'openai'), true);
  assert.equal(staleDelta('openai:m', 'openai'), false);
});

test('翻译方式标注', () => {
  assert.equal(engineLabel('system'), '系统翻译');
  assert.equal(engineLabel('openai:gpt-4o-mini'), 'AI（gpt-4o-mini）');
  assert.equal(engineLabel('openai:'), 'AI');
  assert.equal(engineLabel(''), '');
});
test('换用另一种只在可用时', () => {
  const a = { system: true, openai: true, model: 'm', current: 'system' };
  assert.equal(otherEngine('system', a), 'openai');
  assert.equal(otherEngine('openai:m', a), 'system');
  assert.equal(otherEngine('system', { ...a, openai: false }), null);
  assert.equal(otherEngine('openai:m', { ...a, system: false }), null);
  assert.equal(otherEngine('', a), null);
});
test('标题行与换用按钮', () => {
  const done = trBlockHTML({ text: '你好', lang: 'zh-Hans', engine: 'system', state: 'done' }, false, 'openai');
  assert.match(done, /译文 · 简体中文 · 系统翻译/);
  assert.match(done, /data-tr="switch"[^>]*data-engine="openai"[^>]*>换用 AI 翻译/);
  const busy = trBlockHTML({ text: '', lang: '', engine: 'openai:m', state: 'busy' }, false, 'system');
  assert.match(busy, /翻译中… · AI（m）/);
  assert.match(busy, /data-tr="switch" data-engine="system">换用系统翻译/); // 翻译中也能换用
  assert.match(trBlockHTML({ text: '', lang: '', engine: 'system', state: 'fail', error: 'x' }, false, 'openai'), /翻译失败 · 系统翻译[\s\S]*换用 AI 翻译/);
  assert.match(trBlockHTML({ text: '半', lang: 'en', engine: 'openai:m', state: 'cut', error: 'x' }, false, 'system'), /翻译中断 · AI（m）[\s\S]*data-engine="system"[^>]*>换用系统翻译/);
  // 模型 ID 太长截断，完整值放 title；没有标签时不加“ · ”
  const long = 'x'.repeat(30);
  const h = trBlockHTML({ text: 'a', lang: 'en', engine: `openai:${long}`, state: 'done' }, false, null);
  assert.match(h, new RegExp(`title="AI（${long}）"`));
  assert.match(h, new RegExp(`AI（${'x'.repeat(24)}…）`));
  assert.match(trBlockHTML({ text: 'a', lang: 'en', engine: '', state: 'done' }, false, null), /<span>译文 · English<\/span>/);
});

test('系统目标与旧字段同步，切换界面不影响手选', () => {
  assert.deepEqual(targetFields('system', 'ja', ['en-GB']), {translatePrimary:'system', translateLang:'en', translateSecondary:'ja'});
  assert.equal(targetFields('ja', '', ['en-GB']).translateLang, 'ja');
});
test('同条日文切换到中文时丢弃旧英文增量和不匹配的语言对', () => {
  const req = {n: 2, source:'ja', target:'zh-Hans'};
  assert.equal(acceptsDelta(req, 1, 'ja', 'en'), false);
  assert.equal(acceptsDelta(req, 2, 'ja', 'en'), false);
  assert.equal(acceptsDelta(req, 2, 'ja', 'zh-Hans'), true);
  assert.equal(acceptsDelta(undefined, 2, 'ja', 'zh-Hans'), false);
});

test('法语目标在设备不可用时仍保留，卡片与面板可手选近似语言', () => {
  assert.equal(targetFields('system', 'en', ['fr-CA']).translateLang, 'fr');
  assert.equal(targetFields('fr', 'en', ['en-US']).translateLang, 'fr');
  const h = trBlockHTML({text: '', lang: '', engine: 'system', state: 'fail'}, false, null);
  for (const code of ['fr','es','pt','it','de']) assert.equal(h.split(`value="${code}"`).length, 3);
});

test('简繁视作同类，未指定第二语言允许保存', () => {
  assert.ok(sameLanguage('zh-Hans', 'zh-Hant'));
  assert.ok(!sameLanguage('en', ''));
});
test('缺包提示只允许原请求和当前选择重试', () => {
  assert.ok(canRetryPack(9, 9, 'es', 'en', 'es', 'en'));
  assert.ok(!canRetryPack(9, 10, 'es', 'en', 'es', 'en'));
  assert.ok(!canRetryPack(9, 9, 'es', 'en', 'pt', 'en'));
});

test('下载后内置来源沿用已识别的代码，其他来源保持系统自动识别', () => {
  assert.equal(retrySource('fr'), 'fr');
  assert.equal(retrySource('pl'), '');
});

test('翻译中换引擎沿用手选语言，控件存在时允许改回自动', () => {
  const pending = { source: 'fr', target: 'ja' };
  assert.deepEqual(requestLanguages(undefined, undefined, pending), pending);
  assert.deepEqual(requestLanguages('', 'en', pending), { source: '', target: 'en' });
});

test('重识别保留同文的翻译请求，原文变化只作废自己的下载重试', () => {
  const requests = new Map([[1, 'in flight'], [2, 'other']]);
  const translations = new Map([[1, 'busy'], [2, 'done']]);
  assert.equal(invalidateRecordTranslation(1, false, requests, translations, 1), false);
  assert.equal(requests.get(1), 'in flight');
  assert.equal(translations.get(1), 'busy');
  assert.equal(invalidateRecordTranslation(1, true, requests, translations, 2), false);
  assert.deepEqual([...requests.keys()], [2]);
  assert.deepEqual([...translations.keys()], [2]);
  assert.equal(invalidateRecordTranslation(2, true, requests, translations, 2), true);
});
