import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { RecordSummary } from './api/types.ts';
import { bulkVerb, collageMenuHTML, collageOptsHTML, collagePreviewHTML, DEFAULT_COLLAGE, mixedReason, parseCollageOpts } from './collage-view.ts';

const mk = (id: number, kind: RecordSummary['kind']): RecordSummary => ({
  id, kind, title: '', app: null, copiedAt: 0, uses: 0, favoriteOverride: null,
  size: 0, lang: null, thumb: null, durationSec: null, ocrState: 0, snippetBody: null, snippetKeyword: null, snippetAuto: false, lines: null, url: null, fileCount: null, qrCount: 0, meme: null,
});
const img = mk(1, 'image'), txt = mk(2, 'text'), link = mk(3, 'link');

test('多选的动作按类型分', () => {
  assert.equal(bulkVerb([img, img]), 'collage');
  assert.equal(bulkVerb([txt, link]), 'merge');
  assert.equal(bulkVerb([img, txt]), null);
  assert.equal(bulkVerb([img]), null);
});
test('无间距时不出底色', () => {
  assert.ok(!collageOptsHTML({ layout: 'v', gap: 0, fit: true, bg: 'white' }).includes('data-co="bg"'));
  assert.ok(collageOptsHTML({ layout: 'v', gap: 8, fit: true, bg: 'white' }).includes('data-co="bg"'));
});
test('选项排成一行下拉，按钮上是当前值', () => {
  const h = collageOptsHTML({ layout: 'g', gap: 24, fit: false, bg: 'none' });
  assert.equal(h.match(/co-chip"/g)?.length, 4);
  assert.ok(h.includes('<span>排列</span>两列') && h.includes('<span>间距</span>大') && h.includes('<span>尺寸</span>原大小') && h.includes('<span>底色</span>透明'));
});
test('弹层里当前值打勾', () => {
  const h = collageMenuHTML({ layout: 'v', gap: 8, fit: true, bg: 'white' }, 'gap');
  assert.ok(h.includes('aria-checked="true" data-v="8"') && h.includes('aria-checked="false" data-v="0"'));
  assert.equal(h.match(/role="menuitemradio"/g)?.length, 3);
});
test('预览按最大宽高等比缩放', () => {
  const h = collagePreviewHTML({ w: 1280, h: 2560, boxes: [{ x: 0, y: 0, w: 1280, h: 2560 }] }, ['a.png'], 330, 230);
  assert.ok(h.includes('width:115px') && h.includes('height:230px'));
});
test('预览不放大，底色按选项', () => {
  const h = collagePreviewHTML({ w: 100, h: 50, boxes: [] }, [], 330, 230, 'black');
  assert.ok(h.includes('width:100px') && h.includes('background-color:#000'));
});
test('取不到图的格子画占位框，不放空 src 的 img', () => {
  const plan = { w: 200, h: 100, boxes: [{ x: 0, y: 0, w: 100, h: 100 }, { x: 100, y: 0, w: 100, h: 100 }] };
  const h = collagePreviewHTML(plan, ['a.png', ''], 330, 230);
  assert.equal(h.match(/<img /g)?.length, 1);
  assert.ok(h.includes('class="co-miss"') && h.includes('left:100px'));
  assert.equal(collagePreviewHTML(plan, [], 330, 230).match(/class="co-miss"/g)?.length, 2);
});
test('混选原因', () => {
  assert.match(mixedReason([img, txt]), /^有 1 条文本，不能拼接图片/);
  assert.match(mixedReason([img, txt, link]), /^有 2 条文本或链接，/);
});
test('记住的选项：坏数据回默认', () => {
  assert.deepEqual(parseCollageOpts(null), DEFAULT_COLLAGE);
  assert.deepEqual(parseCollageOpts('{"layout":"x"}'), DEFAULT_COLLAGE);
  const o = { layout: 'g', gap: 8, fit: false, bg: 'black' };
  assert.deepEqual(parseCollageOpts(JSON.stringify(o)), o);
});
test('预览的图片地址要转义', () => {
  const h = collagePreviewHTML({ w: 10, h: 10, boxes: [{ x: 0, y: 0, w: 10, h: 10 }] }, ['a"b.png'], 100, 100);
  assert.ok(h.includes('src="a&quot;b.png"') && !h.includes('a"b'));
});
