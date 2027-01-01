import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { RecordSummary } from './api/types.ts';
import { hl, rel, type Filter } from './format.ts';
import {
  armUndo, canUndo, collageable, counts, cycleFilter, ensureSelection, filterMemo, groupOf, groups, inFilter, isStale, isTextKind, extendRange, memeCategory, mergeable, nextSelection, kwRank, pruneMulti, putOrder, rangeIds, snippetTextChange, tabFilters, visible,
} from './view.ts';

const mk = (id: number, over: Partial<RecordSummary>): RecordSummary => ({
  id, kind: 'text', title: '', app: null, copiedAt: 0, uses: 0, favoriteOverride: null,
  size: 0, lang: null, thumb: null, durationSec: null, ocrState: 0, snippetBody: null, snippetKeyword: null, snippetAuto: false, lines: null, url: null, fileCount: null, meme: null, qrCount: 0, ...over,
});

test('visible：分类 ∩ 搜索 → 常用和普通记录一起按时间倒序', () => {
  const m = new Map([mk(1, { copiedAt: 10 }), mk(2, { copiedAt: 20, favoriteOverride: true }), mk(3, { copiedAt: 30, kind: 'code' })].map((r) => [r.id, r]));
  assert.deepEqual(visible(m, 'all', null, 3).map((r) => r.id), [3, 2, 1]);
  assert.deepEqual(visible(m, 'code', null, 3).map((r) => r.id), [3]);
  assert.deepEqual(visible(m, 'all', new Set([1]), 3).map((r) => r.id), [1]);
});

test('常用视图按次数降序', () => {
  const m = new Map([mk(1, { uses: 3, copiedAt: 1 }), mk(2, { uses: 5 }), mk(3, { uses: 2 })].map((r) => [r.id, r]));
  assert.deepEqual(visible(m, 'fav', null, 3).map((r) => r.id), [2, 1]);
});

test('手动加入和移出优先于使用次数，分类计数、搜索和排序保持一致', () => {
  const items = [
    mk(1, { favoriteOverride: true }), mk(2, { uses: 3 }),
    mk(3, { uses: 99, favoriteOverride: false }), mk(4, { uses: 8, favoriteOverride: true }),
    mk(5, { snippetBody: 'x', favoriteOverride: true }),
  ];
  const m = new Map(items.map(r => [r.id, r]));
  assert.deepEqual(visible(m, 'fav', null, 3).map(r => r.id), [4, 2, 1]);
  assert.deepEqual(visible(m, 'fav', new Set([1, 3]), 3).map(r => r.id), [1]);
  assert.equal(counts(m, 3).fav, 3);
  assert.equal(counts(m, 99).fav, 2);
  assert.deepEqual(visible(m, 'fav', null, 99).map(r => r.id), [4, 1]);
});

test('常用阈值可配置：阈值 2 时 uses = 2 进入常用，阈值 3 时不进入', () => {
  const m = new Map([mk(1, { uses: 2 }), mk(2, { uses: 1 })].map((r) => [r.id, r]));
  assert.deepEqual(visible(m, 'fav', null, 2).map((r) => r.id), [1]);
  assert.deepEqual(visible(m, 'fav', null, 3).map((r) => r.id), []);
  assert.equal(counts(m, 2).fav, 1);
  assert.equal(counts(m, 3).fav, 0);
});

test('groupOf 今天/昨天/更早，常用也按日期分组', () => {
  const now = new Date(2026, 9, 19, 12).getTime();
  assert.equal(groupOf(mk(1, { copiedAt: now - 3_600_000 }), 'all', now), '今天');
  assert.equal(groupOf(mk(1, { copiedAt: new Date(2026, 9, 18, 23).getTime() }), 'all', now), '昨天');
  assert.equal(groupOf(mk(1, { copiedAt: now - 3 * 86_400_000 }), 'all', now), '更早');
  assert.equal(groupOf(mk(1, { favoriteOverride: true, copiedAt: 0 }), 'all', now), '更早');
  assert.equal(groupOf(mk(1, {}), 'fav', now), '按使用次数排序');
});

test('rel 与 groupOf 对同一条记录不矛盾', () => {
  const now = new Date(2026, 9, 19, 10).getTime();
  const older = new Date(2026, 9, 17, 22).getTime();
  const yday = new Date(2026, 9, 18, 10, 6).getTime();
  assert.equal(groupOf(mk(1, { copiedAt: older }), 'all', now), '更早');
  assert.equal(rel(older, now), '前天');
  assert.equal(groupOf(mk(1, { copiedAt: yday }), 'all', now), '昨天');
  assert.equal(rel(yday, now), '昨天');
});

test('groups 按 groupOf 切成连续分组', () => {
  const now = new Date(2026, 9, 19, 12).getTime();
  const vis = [mk(1, { favoriteOverride: true, copiedAt: now }), mk(2, { copiedAt: now }), mk(3, { copiedAt: now - 1 })];
  assert.deepEqual(groups(vis, 'all', now).map((g) => [g.name, g.rows.map((r) => r.id)]), [['今天', [1, 2, 3]]]);
});

test('counts 不受搜索影响且常用按阈值', () => {
  const m = new Map([mk(1, { uses: 3 }), mk(2, { kind: 'code' })].map((r) => [r.id, r]));
  assert.deepEqual(counts(m, 3), { all: 2, fav: 1, snip: 0, meme: 0, text: 1, link: 0, code: 1, image: 0, video: 0, file: 0 });
});

test('nextSelection 下一条、否则上一条、否则 null', () => {
  const vis = [mk(1, {}), mk(2, {}), mk(3, {})];
  assert.equal(nextSelection(vis, 2), 3);
  assert.equal(nextSelection(vis, 3), 2);
  assert.equal(nextSelection([mk(1, {})], 1), null);
});

test('ensureSelection 选中项被过滤掉时回到第一条', () => {
  assert.equal(ensureSelection([mk(5, {})], 9), 5);
  assert.equal(ensureSelection([mk(5, {})], 5), 5);
  assert.equal(ensureSelection([], 5), null);
});

test('filterMemo：片段快捷键带进的“片段”不记住，用户自己切分类才记住（M25 规则 13）', () => {
  const m0 = { remembered: 'all' as Filter, byHotkey: false };
  const m1 = filterMemo(m0, 'snip', true);
  assert.deepEqual(m1, { remembered: 'all', byHotkey: true });
  // 用户自己切走又点回“片段”：这时是用户的选择，记住
  const m2 = filterMemo(m1, 'text', false);
  assert.deepEqual(m2, { remembered: 'text', byHotkey: false });
  assert.deepEqual(filterMemo(m2, 'snip', false), { remembered: 'snip', byHotkey: false });
});

test('cycleFilter 循环 9 个分类（没有表情包分类时）', () => {
  let f: Filter = 'all';
  for (let i = 0; i < 8; i++) f = cycleFilter(f, 1, false);
  assert.equal(f, 'file');
  assert.equal(cycleFilter('code', 1, false), 'image');
  assert.equal(cycleFilter('file', 1, false), 'all');
  assert.equal(cycleFilter('all', -1, false), 'file');
});

test('isStale', () => {
  assert.ok(isStale(1, 2));
  assert.ok(!isStale(2, 2));
});

test('undo 只保留最后一条且 5 秒后失效', () => {
  const u1 = armUndo(null, [1], 'a', 0);
  const u2 = armUndo(u1, [2], 'b', 1000);
  assert.deepEqual(u2?.ids, [2]);
  assert.ok(canUndo(u2, 5999));
  assert.ok(!canUndo(u2, 6000));
  assert.ok(!canUndo(null, 0));
});

test('片段只在“片段”分类、或“全部”且在搜索时可见', () => {
  const s = mk(1, { kind: 'code', snippetBody: 'x' }), h = mk(2, { kind: 'code' });
  assert.equal(inFilter(s, 'all', 3, false), false);
  assert.equal(inFilter(s, 'all', 3, true), true);
  assert.equal(inFilter(s, 'code', 3, true), false);
  assert.equal(inFilter(s, 'fav', 3, true), false);
  assert.equal(inFilter(s, 'snip', 3, false), true);
  assert.equal(inFilter(h, 'snip', 3, true), false);
});
test('搜索结果里片段排在最前、分组名为“片段”', () => {
  const m = new Map([mk(1, { snippetBody: 'x', copiedAt: 1 }), mk(2, { copiedAt: 9, favoriteOverride: true })].map((r) => [r.id, r]));
  const v = visible(m, 'all', new Set([1, 2]), 3);
  assert.equal(v[0].id, 1);
  assert.equal(groups(v, 'all', 10)[0].name, '片段');
});
test('counts 的“全部”与各类型不算片段', () => {
  const m = new Map([mk(1, { kind: 'code', snippetBody: 'x' }), mk(2, { kind: 'code' })].map((r) => [r.id, r]));
  const c = counts(m, 3);
  assert.deepEqual([c.all, c.code, c.snip], [1, 1, 1]);
});
test('armUndo 记下全部 id', () => assert.deepEqual(armUndo(null, [1, 2], 't', 0)?.ids, [1, 2]));
test('pruneMulti 去掉已删的 id，不足 2 条时清空', () => {
  const m = new Map([1, 2, 3].map((i) => [i, mk(i, {})]));
  assert.deepEqual([...pruneMulti(new Set([1, 2, 9]), m)], [1, 2]);
  assert.equal(pruneMulti(new Set([1, 9]), m).size, 0);
});
test('rangeIds 包含两端且与方向无关', () => {
  const v = [1, 2, 3, 4].map((i) => mk(i, {}));
  assert.deepEqual(rangeIds(v, 2, 4), [2, 3, 4]);
  assert.deepEqual(rangeIds(v, 4, 2), [2, 3, 4]);
});
test('snippetTextChange：没动过的内容不算改（换行被输入框归一也不算），只读时一律不改', () => {
  assert.equal(snippetTextChange('a\nb', 'a\r\nb', false), null);
  assert.equal(snippetTextChange('a\nb', 'a\rb', false), null);
  assert.equal(snippetTextChange('a\nb', 'a\nb', false), null);
  assert.equal(snippetTextChange('改过', 'a\nb', true), null);
  assert.equal(snippetTextChange('a\nbc', 'a\r\nb', false), 'a\nbc');
});

test('mergeable：都是文本、代码、链接（含这几类的片段）才能合并粘贴（M09 规则 8）', () => {
  assert.equal(mergeable([mk(1, {}), mk(2, { kind: 'code' }), mk(3, { kind: 'link', snippetBody: '' })]), true);
  assert.equal(mergeable([mk(1, {}), mk(2, { kind: 'image' })]), false);
  assert.equal(mergeable([mk(1, { kind: 'file' })]), false);
});

test('extendRange：Shift 连选从锚点到当前行，往回按会收回（M25 规则 6）', () => {
  const v = [1, 2, 3, 4, 5].map((id) => mk(id, {}));
  assert.deepEqual(extendRange(v, 1, 4), [1, 2, 3, 4]);
  assert.deepEqual(extendRange(v, 1, 3), [1, 2, 3]);
  // 往上连选：顺序从锚点往上，就是合并粘贴的先后
  assert.deepEqual(extendRange(v, 4, 2), [4, 3, 2]);
  assert.deepEqual(extendRange(v, 9, 2), []);
});

test('isTextKind：文本、代码、链接', () => {
  assert.deepEqual((['text', 'code', 'link', 'image', 'video', 'file'] as const).map(isTextKind), [true, true, true, false, false, false]);
});

test('putOrder：有多选按选中的先后，否则只放当前选中的', () => {
  assert.deepEqual(putOrder(5, [9, 3, 5]), [9, 3, 5]);
  assert.deepEqual(putOrder(5, []), [5]);
  assert.deepEqual(putOrder(null, []), []);
});

const meme = (id: number, over: Partial<RecordSummary> = {}) =>
  mk(id, { kind: 'image', meme: { source: 'final', name: '无语', style: null, gif: true, set: null }, ...over });

test('meme filter and search group', () => {
  const now = new Date(2026, 10, 21, 12).getTime();
  const m = new Map([mk(1, { snippetBody: 'x', title: '无语' }), meme(2, { copiedAt: now, uses: 9 }), mk(3, { kind: 'image', copiedAt: now, uses: 9 })].map((r) => [r.id, r]));
  // 不搜索：“全部”和“图片”“常用”都不含表情包，“表情包”只含表情包
  assert.deepEqual(visible(m, 'all', null, 3).map((r) => r.id), [3]);
  assert.deepEqual(visible(m, 'image', null, 3).map((r) => r.id), [3]);
  assert.deepEqual(visible(m, 'fav', null, 3).map((r) => r.id), [3]);
  assert.deepEqual(visible(m, 'meme', null, 3).map((r) => r.id), [2]);
  assert.equal(inFilter(meme(9), 'meme', 3, true), true);
  assert.equal(inFilter(mk(9, {}), 'meme', 3, true), false);
  const c = counts(m, 3);
  assert.deepEqual([c.all, c.image, c.fav, c.snip, c.meme], [1, 1, 1, 1, 1]);
  // 搜“无语”：片段一组、表情包一组排在片段后面，再是历史
  const v = visible(m, 'all', new Set([1, 2, 3]), 3);
  assert.deepEqual(v.map((r) => r.id), [1, 2, 3]);
  assert.deepEqual(groups(v, 'all', now).map((g) => g.name), ['片段', '表情包', '今天']);
});

test('表情包分类按用过次数、再按上次使用排', () => {
  const m = new Map([meme(1, { uses: 1, copiedAt: 9 }), meme(2, { uses: 3, copiedAt: 1 }), meme(3, { uses: 1, copiedAt: 20 })].map((r) => [r.id, r]));
  assert.deepEqual(visible(m, 'meme', null, 3).map((r) => r.id), [2, 3, 1]);
});

test('meme category hidden when off', () => {
  // 试用过期不是这里的输入：只看 Pro 在不在这个构建里、开关、精简模式
  assert.equal(memeCategory(true, true, false), true);
  assert.equal(memeCategory(true, false, false), false);
  assert.equal(memeCategory(false, true, false), false);
  assert.equal(memeCategory(true, true, true), false);
  assert.deepEqual(tabFilters(true).slice(0, 5), ['all', 'fav', 'snip', 'meme', 'text']);
  assert.equal(tabFilters(true).length, 10);
  assert.ok(!tabFilters(false).includes('meme'));
  assert.equal(cycleFilter('snip', 1, true), 'meme');
  assert.equal(cycleFilter('text', -1, true), 'meme');
  assert.equal(cycleFilter('snip', 1, false), 'text');
  assert.equal(cycleFilter('text', -1, false), 'snip');
});

test('collageable：至少两条且全是图片（M09 规则 8）', () => {
  const img = (id: number) => mk(id, { kind: 'image' });
  assert.equal(collageable([img(1), img(2)]), true);
  assert.equal(collageable([img(1)]), false);
  assert.equal(collageable([img(1), mk(2, {})]), false);
});

test('关键词完全匹配排第一、前缀其次，不分大小写（M25 规则 12）', () => {
  const a = mk(1, { snippetBody: 'x', snippetKeyword: 'hsnf', copiedAt: 9 });
  const b = mk(2, { snippetBody: 'x', snippetKeyword: 'hsn', copiedAt: 1 });
  const c = mk(3, { snippetBody: 'x', snippetKeyword: null, copiedAt: 99 });
  const out = visible(new Map([[1, a], [2, b], [3, c]]), 'snip', new Set([1, 2, 3]), 0, 'HSN').map((r) => r.id);
  assert.deepEqual(out, [2, 1, 3]);
  assert.equal(kwRank(b, 'hsn'), 0); assert.equal(kwRank(a, 'hs'), 1); assert.equal(kwRank(c, 'hs'), 2); assert.equal(kwRank(a, ''), 2);
  // 没有搜索词时照旧按时间
  assert.deepEqual(visible(new Map([[1, a], [2, b], [3, c]]), 'snip', null, 0).map((r) => r.id), [3, 1, 2]);
});

test('夏令时开始和结束均按日历分组', () => {
  const previous = process.env.TZ;
  try {
    process.env.TZ = 'America/New_York';
    for (const [month, day, hours] of [[2, 8, 23], [10, 1, 25]]) {
      const yesterday = new Date(2026, month, day).getTime();
      const now = new Date(2026, month, day + 1).getTime();
      assert.equal(now - yesterday, hours * 3600000);
      assert.equal(groupOf(mk(1, { copiedAt: yesterday }), 'all', now), '昨天');
      assert.equal(rel(yesterday, now), '昨天');
    }
  } finally {
    if (previous === undefined) delete process.env.TZ;
    else process.env.TZ = previous;
  }
});

test('搜索只在同组按匹配等级排序，清空后恢复时间顺序', () => {
  const now = Date.now();
  const rows = ['js', 'JS Guide', 'node.js', '技术', '星标', '更早'].map((title, i) =>
    mk(i, { title, copiedAt: i === 5 ? 0 : now + i, favoriteOverride: i === 4 ? true : null }));
  const m = new Map(rows.map(r => [r.id, r]));
  const ranks = new Map([0, 1, 2, 3, 3, 0].map((v, i) => [i, v]));
  assert.deepEqual(visible(m, 'all', ranks, 3, 'js').map(r => r.id), [0, 1, 2, 4, 3, 5]);
  assert.deepEqual(visible(m, 'all', null, 3).map(r => r.id), [4, 3, 2, 1, 0, 5]);
});

test('搜索高亮保留原文和组合重音，区分大小写，不剥离其他文字的标记', () => {
  const options = { searchMatchCase: true, searchFoldAccents: true };
  assert.equal(hl('Café Cafe\u0301 café <', 'Cafe', options), '<mark>Café</mark> <mark>Cafe\u0301</mark> café &lt;');
  assert.equal(hl('ά', 'α', options), 'ά');
});

test('全部中的表情包按匹配等级排，表情包专页仍按使用次数排', () => {
  const rows = [meme(1, { uses: 4 }), meme(2, { uses: 1 })];
  const m = new Map(rows.map(r => [r.id, r]));
  const ranks = new Map([[1, 3], [2, 0]]);
  assert.deepEqual(visible(m, 'all', ranks, 3, 'js').map(r => r.id), [2, 1]);
  assert.deepEqual(visible(m, 'meme', ranks, 3, 'js').map(r => r.id), [1, 2]);
});
