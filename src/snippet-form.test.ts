import { test } from 'node:test';
import assert from 'node:assert/strict';
import { expansionConflicts, autoNote, insertAt, keywordError, phHelp, prefixClash } from './snippet-form.ts';

test('关键词校验', () => {
  const others = [{ id: 1, name: '查看 hostname', kw: 'hsn' }];
  assert.equal(keywordError('hsn', others, null), '关键词“hsn”已被片段“查看 hostname”使用');
  assert.equal(keywordError('hsn', others, 1), '');
  assert.equal(keywordError('HSN', others, null), '');
  assert.equal(keywordError('hs n', others, null), '关键词不能有空格');
  assert.equal(keywordError('a'.repeat(33), others, null), '关键词不能超过 32 个字符');
  assert.equal(keywordError('', others, null), '');
  // 首尾空白不算（后端同样先去掉）；按字符数算长度
  assert.equal(keywordError(' hsn ', others, null), '关键词“hsn”已被片段“查看 hostname”使用');
  assert.equal(keywordError('字'.repeat(32), others, null), '');
});

test('互为开头只提醒', () => {
  assert.deepEqual(prefixClash('hsnf', [{ id: 1, kw: 'hsn', auto: true }], null), { short: 'hsn', long: 'hsnf' });
  assert.deepEqual(prefixClash('hs', [{ id: 1, kw: 'hsn', auto: true }], null), { short: 'hs', long: 'hsn' });
  assert.equal(prefixClash('hsnf', [{ id: 1, kw: 'hsn', auto: false }], null), null);
  assert.equal(prefixClash('hsnf', [{ id: 1, kw: 'hsn', auto: true }], 1), null);
  assert.equal(prefixClash('hsn', [{ id: 1, kw: 'hsn', auto: true }], null), null);
  assert.equal(prefixClash('', [{ id: 1, kw: 'hsn', auto: true }], null), null);
});

test('自动展开旁的说明', () => {
  assert.deepEqual(autoNote('', '', null, true), { html: '先填关键词才能自动展开', warn: false });
  assert.deepEqual(autoNote('hs n', '关键词不能有空格', null, true), { html: '', warn: false });
  assert.deepEqual(autoNote('hs', '', { short: 'hs', long: 'hsn' }, true), { html: '打 <code>hsn</code> 时会先展开成 <code>hs</code> 的内容', warn: true });
  // 总开关没开时先说这个：勾选框此时不可用，互为开头的提醒没有意义
  assert.deepEqual(autoNote('hs', '', { short: 'hs', long: 'hsn' }, false, false), { html: '设置里的自动展开还没打开', warn: false });
  assert.deepEqual(autoNote('hsn', '', null, false), { html: '设置里的自动展开还没打开 · <button class="lnk" type="button" data-go>去打开</button>', warn: false });
  assert.deepEqual(autoNote('hsn', '', null, false, false), { html: '设置里的自动展开还没打开', warn: false });
  assert.deepEqual(autoNote('<a>', '', null, true), { html: '在任何应用里打出 <code>&lt;a&gt;</code> 就换成内容', warn: false });
});

test('插入占位符', () => {
  assert.deepEqual(insertAt('grep  | awk', 5, 5, '{cursor}'), { text: 'grep {cursor} | awk', caret: 13 });
  assert.deepEqual(insertAt('abc', 1, 2, '{date}'), { text: 'a{date}c', caret: 7 });
});

test('占位符说明带当天日期与时间', () => {
  assert.match(phHelp(new Date(2026, 0, 5, 9, 7)), /当天日期（2026-01-05）和当时时间（09:07）/);
});

test('仅提示启用自动展开且忽略英文大小写后重名的原始关键词', () => {
  const items = [';sig', ';SIG', ';é', ';É', ';meet'].map(kw => ({ kw, auto: true }));
  assert.deepEqual(expansionConflicts([...items, { kw: ';Meet', auto: false }]), [';sig', ';SIG']);
  assert.match(phHelp(new Date(), true), /系统格式/);
});
