import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatCount, clockFormatter, canInlinePlay, esc, FILTERS, fmtBytes, fmtDur, fmtFps, hl, isFav, isHttpUrl, rel, truncate, videoChips } from './format.ts';

test('hl 转义正则元字符并高亮', () => {
  assert.equal(hl('a.b c++ (x)', 'c++'), 'a.b <mark>c++</mark> (x)');
  assert.equal(hl('axb', '.'), 'axb'); // 不把 . 当通配
  assert.equal(hl('<b>', ''), '&lt;b&gt;'); // 空查询只转义
});

test('esc 转义五个字符', () =>
  assert.equal(esc(`<img onerror="x" src='y'>&`), '&lt;img onerror=&quot;x&quot; src=&#39;y&#39;&gt;&amp;'));

// Intl.RelativeTimeFormat('zh-CN') 的实际输出不带空格；跨日按本地日历日差
test('rel 的边界', () => {
  const now = new Date(2026, 9, 19, 10).getTime();
  assert.equal(rel(now - 44_000, now), '刚刚');
  assert.equal(rel(now - 2 * 60_000, now), '2分钟前');
  assert.equal(rel(now - 59 * 60_000 - 45_000, now), '59分钟前'); // 不四舍五入成“60分钟前”
  assert.equal(rel(now - 50_000, now), '1分钟前');
  assert.equal(rel(now - 3 * 3_600_000, now), '3小时前');
  assert.equal(rel(now - 3 * 3_600_000 - 59 * 60_000, now), '3小时前'); // 同日按整小时截断
  assert.equal(rel(new Date(2026, 9, 18, 10, 6).getTime(), now), '昨天'); // 不足 24 小时但跨日
  assert.equal(rel(new Date(2026, 9, 17, 22).getTime(), now), '前天'); // 36 小时，日历日差 2
  assert.equal(rel(new Date(2026, 9, 14, 23).getTime(), now), '5天前');
});

test('fmtBytes / fmtDur', () => {
  assert.equal(fmtBytes(999), '999 B');
  assert.equal(fmtBytes(486912), '475.5 KB');
  assert.equal(fmtBytes(50541363), '48.2 MB');
  assert.equal(fmtDur(83), '01:23');
  assert.equal(fmtDur(3661), '1:01:01');
});

test('truncate 按码点', () => assert.equal(truncate('😀😀😀', 2), '😀😀…'));

test('isHttpUrl 区分大小写、拒绝伪协议', () => {
  assert.ok(isHttpUrl('https://a.b'));
  assert.ok(!isHttpUrl('javascript:alert(1)'));
  assert.ok(!isHttpUrl('HTTPS://a.b'));
});

test('FILTERS 为 全部、常用、片段、表情包 加 6 种类型（表情包分类按开关显示）', () =>
  assert.deepEqual(
    FILTERS.map(([k]) => k),
    ['all', 'fav', 'snip', 'meme', 'text', 'link', 'code', 'image', 'video', 'file'],
  ));

test('videoChips_skips_unknown', () => {
  assert.deepEqual(videoChips({ w: 1920, h: 1080, fps: 60, codec: 'H.264' }), ['H.264', '1920 × 1080', '60 fps']);
  assert.deepEqual(videoChips({ w: 1080, h: 1920, fps: 29.97, codec: 'HEVC' }), ['HEVC', '1080 × 1920', '29.97 fps']);
  assert.deepEqual(videoChips({ w: 0, h: 0, fps: 0, codec: '' }), []);
});
test('canInlinePlay_only_webview_containers', () => {
  for (const e of ['mp4', 'MOV', 'm4v', 'webm']) assert.equal(canInlinePlay(e), true);
  for (const e of ['mkv', 'avi', 'wmv', 'flv', '']) assert.equal(canInlinePlay(e), false);
});
test('fmtFps 去掉多余的小数', () => assert.equal(fmtFps(30), '30 fps'));

test('FILTERS 顺序：片段在常用之后', () =>
  assert.deepEqual(FILTERS.map((f) => f[0]).slice(0, 3), ['all', 'fav', 'snip']));

test('移出常用后，继续使用或调低阈值不会自动加回，手动添加仍然有效', () => {
  const removed = { uses: 3, snippetBody: null, favoriteOverride: false };
  assert.equal(isFav(removed, 3), false);
  assert.equal(isFav({ ...removed, uses: 4 }, 2), false);
  assert.equal(isFav({ ...removed, favoriteOverride: true }, 99), true);
  assert.equal(isFav({ ...removed, favoriteOverride: true, meme: {} }, 3), false);
});

test('isFav 对片段恒为 false', () => {
  assert.equal(isFav({ uses: 99, snippetBody: 'x' }, 3), false);
  assert.equal(isFav({ uses: 3, snippetBody: null }, 3), true);
});

test('数量按完整短语变形，数字沿用用户地区', () => {
  const ctx = { ui: 'en-US' as const, region: 'en-US', preferred: [], hour12: true };
  assert.equal(formatCount('exported', 1, ctx) + 'A.B', 'Exported 1 snippet to A.B');
  assert.equal(formatCount('imported', 2, ctx), 'Imported 2 snippets');
  assert.deepEqual([0, 1, 2, 1000].map(n => formatCount('items', n, ctx)), ['0 items', '1 item', '2 items', '1,000 items']);
  assert.equal(formatCount('used', 1, ctx), 'Used once');
  assert.equal(formatCount('used', 2, ctx), 'Used 2 times');
  assert.equal(formatCount('minutes', 1, ctx), '1 minute');
  assert.equal(formatCount('remaining', 1, ctx), '1 day remaining');
  assert.equal(formatCount('items', 1000, { ...ctx, region: 'de-DE' }), '1.000 items');
  assert.equal(formatCount('used', 1, { ...ctx, ui: 'zh-CN' }), '用过 1 次');
});

test('时钟尊重地区和小时制覆盖', () => {
  for (const region of ['en-US', 'en-GB', 'en-AU', 'zh-CN']) {
    for (const hour12 of [true, false]) {
      const clock = clockFormatter({ region, hour12 });
      assert.equal(clock.resolvedOptions().hour12, hour12);
      for (const h of [0, 12, 23]) {
        const parts = clock.formatToParts(new Date(2026, 2, 8, h));
        assert.equal(parts.some(p => p.type === 'dayPeriod'), hour12);
        assert.equal(Number(parts.find(p => p.type === 'hour')!.value), hour12 ? h % 12 || 12 : h);
      }
    }
  }
});

test('英文批量提示与设置说明在单数和复数之间切换', () => {
  const ctx = { ui: 'en-US' as const, region: 'en-US', hour12: false, preferred: [] };
  for (const key of ['recipes', 'cannotMerge', 'enabledSnippets'] as const) {
    for (const n of [0, 1, 2, 1000]) {
      const result = formatCount(key, n, ctx);
      assert.ok(result.includes(n.toLocaleString('en-US')));
      assert.doesNotMatch(result, /#|\$\{|\b1 (recipes|items|enabled snippets)\b/);
    }
  }
});

test('大小写转换扩大字符时高亮完整原字，偏移不影响后续命中', () => {
  assert.equal(hl('İstanbul', 'i'), '<mark>İ</mark>stanbul');
  assert.equal(hl('😀İİi', 'i'), '😀<mark>İ</mark><mark>İ</mark><mark>i</mark>');
  assert.equal(hl('AİB', '\u0307'), 'A<mark>İ</mark>B');
  assert.equal(hl('İstanbul', 'i', { searchMatchCase: true, searchFoldAccents: false }), 'İstanbul');
});
