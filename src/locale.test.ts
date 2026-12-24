import test from 'node:test';
import assert from 'node:assert/strict';
import { languageOf, localeContext, preferredTarget } from './locale.ts';

test('界面不改地区、小时制和翻译目标', () => {
  const preferred = ['xx-ZZ', 'ja-JP', 'en-US'];
  const os = { preferred, region: 'zh_CN', hour12: false };
  const before = structuredClone(os);
  for (const ui of ['en-US', 'zh-CN', 'en-US'] as const) {
    const locale = localeContext(ui, os);
    assert.deepEqual(locale, { ...os, region: 'zh-CN', ui });
    assert.equal(preferredTarget(locale.preferred), 'ja');
  }
  assert.deepEqual(os, before);
  assert.deepEqual(localeContext('zh-CN', { preferred: ['en-GB'], region: 'en_GB', hour12: true }),
    { ui: 'zh-CN', preferred: ['en-GB'], region: 'en-GB', hour12: true });
  assert.equal(languageOf(null), 'system');
  assert.equal(languageOf('en-US'), 'en-US');
});

test('按系统顺序匹配简繁、地区变体与回退语言', () => {
  assert.equal(preferredTarget(['zh-Hant-CN']), 'zh-Hant');
  assert.equal(preferredTarget(['zh_HK']), 'zh-Hant');
  assert.equal(preferredTarget(['zh-Hans-TW']), 'zh-Hans');
  assert.equal(preferredTarget(['ko-KR']), 'ko');
  assert.equal(preferredTarget([]), 'en');
  assert.equal(preferredTarget(['xx']), 'en');
});
