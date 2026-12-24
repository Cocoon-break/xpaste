import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (file: string) => readFileSync(new URL(file, import.meta.url), 'utf8');
const html = read('../index.html');
const main = read('./main.ts');
const privacy = read('./privacy.ts');

test('首次引导和通用设置均可离线查看隐私政策，打开说明不改变同意状态', () => {
  assert.doesNotMatch(html, /测试版/);
  assert.match(html, /id="st-general"[^>]*>[\s\S]*?id="privacyRow"[^>]*hidden>[\s\S]*?id="settingsPrivacy"/);
  assert.match(html, /data-step="privacy"[\s\S]*?id="obPrivacy"/);
  assert.match(html, /<dialog id="privacy" aria-labelledby="privacyTitle">/);
  assert.match(main, /if \(isMas\) \{[^{}]*mountPrivacy\(syncDialogOpen\)/);
  assert.doesNotMatch(main, /pctools\.top\/privacy/);
  for (const id of ['obPrivacy', 'settingsPrivacy'])
    assert.ok(privacy.includes(`querySelector('#${id}')!.addEventListener('click', show)`));
  assert.doesNotMatch(privacy, /\b(?:fetch|openUrl|finishOnboarding)\(/);
  const dict = JSON.parse(read('../scripts/i18n/html.json'));
  const message = html.match(/完成引导后，xPaste [^<]+/)![0];
  assert.match(dict[message], /After setup, xPaste/);
  assert.ok(dict['隐私政策'] && dict['查看隐私说明']);
});

test('内置两种语言的离线政策和反馈地址，正文不依赖外部资源', () => {
  const policies = JSON.parse(read('./mas-privacy.json'));
  assert.ok(privacy.includes("from './mas-privacy.json'"));
  for (const lang of ['zh', 'en']) {
    const { title, date, blocks } = policies[lang];
    assert.match(title, lang === 'zh' ? /隐私政策/ : /privacy/i);
    assert.match(date, /^\d{4}-\d{2}-\d{2}$/);
    assert.ok(blocks.filter(([tag]: string[]) => tag === 'h2').length >= 4);
    for (const [tag, text] of blocks) {
      assert.ok(tag === 'h2' || tag === 'p');
      assert.ok(text.trim());
    }
    assert.match(blocks.at(-1)[1], /^https:\/\/github\.com\//);
  }
});
