import { test } from 'node:test';
import assert from 'node:assert/strict';
import { autoCuts, clampCut, defaultCount, isClean, maxCount, MIN_GAP, isLong, pieces, snapCut } from './split.ts';

test('默认张数', () => assert.equal(defaultCount(1170, 9050), 5));
test('张数上限随图高收紧', () => {
  assert.equal(maxCount(1000), 8);
  assert.equal(maxCount(90000), 12);
  assert.equal(defaultCount(10, 1000), 8);
});
test('切口吸到最近的空白带中点', () => {
  assert.deepEqual(autoCuts(1000, [[300, 340], [680, 700]], 3), [320, 690]);
});
test('没有空白带时等分', () => assert.deepEqual(autoCuts(900, [], 3), [300, 600]));
test('两道切口吸到同一条空白带时后一道改等分', () => {
  assert.deepEqual(autoCuts(900, [[440, 460]], 3), [450, 600]);
});
test('任何张数下切口都递增且至少隔 MIN_GAP，离上下边也是', () => {
  const bands: [number, number][] = [[255, 300], [330, 340], [420, 440], [560, 600], [700, 720]];
  for (const n of [6, 7, 8]) {
    const ys = [0, ...autoCuts(1000, bands, n), 1000];
    ys.slice(1).forEach((y, i) => assert.ok(y - ys[i] >= MIN_GAP, `n=${n} 第 ${i} 段 ${y - ys[i]}`));
  }
});
test('贴着图片边缘的空白带不当切口', () => assert.notEqual(autoCuts(1000, [[50, 70]], 2)[0], 60));
test('拖动吸附与夹住', () => {
  assert.equal(snapCut(318, [[300, 340]], 0.1), 320);
  assert.equal(snapCut(400, [[300, 340]], 0.1), 400);
  assert.equal(isClean(500, [[300, 340]]), false);
  assert.equal(isClean(300, [[300, 340]]), true);
  assert.equal(isClean(340, [[300, 340]]), false);
  assert.equal(clampCut(0, 50, [400, 700], 1000), 120);
  assert.equal(clampCut(1, 990, [400, 700], 1000), 880);
  assert.equal(clampCut(1, 450, [400, 700], 1000), 520);
});
test('长图门槛与后端一致：高至少是宽的 2.5 倍，且至少 2 × MIN_GAP 高', () => {
  assert.equal(isLong(10, 239), false);
  assert.equal(isLong(96, 240), true);
  assert.equal(isLong(400, 1000), true);
  assert.equal(isLong(400, 999), false);
  assert.equal(isLong(0, 0), false, '宽为 0（尺寸未知）不算长图');
  assert.equal(isLong(0, 500), false);
});
test('每张的范围、重叠与是否切开文字', () => {
  const p = pieces(1000, [320, 500], 40, [[300, 340]]);
  assert.deepEqual(p.map((x) => [x.y0, x.y1]), [[0, 320], [280, 500], [460, 1000]]);
  assert.deepEqual(p.map((x) => x.bad), [false, true, true]);
  assert.deepEqual(pieces(1000, [320], 0, [[300, 340]]).map((x) => [x.y0, x.bad]), [[0, false], [320, false]]);
});
