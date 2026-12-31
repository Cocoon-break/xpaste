import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cropPixels, loupeTile } from './pixels.ts';

test('选区从逻辑坐标换算到物理像素，缩略图只缩不放', () => {
  const sel = { x: 10, y: 20, w: 500, h: 300 };
  assert.deepEqual(cropPixels(sel, 2, [2000, 1600]), { rect: [20, 40, 1000, 600], size: [1000, 600] });
  assert.deepEqual(cropPixels(sel, 2, [2000, 1600], 400).size, [400, 240]);
  assert.deepEqual(cropPixels(sel, 1.25, [2000, 1600], 1600).rect, [13, 25, 625, 375]);
});

test('边沿取整不越界，极窄选区至少一个像素', () => {
  assert.deepEqual(cropPixels({ x: 99.8, y: 99, w: 1, h: 1 }, 2, [200, 200], 10).rect, [199, 198, 1, 2]);
});

test('放大镜只读光标附近，边角裁到显示器内', () => {
  assert.deepEqual(loupeTile(0, 0, 2, [5120,2880]), [0,0,128,128]);
  assert.deepEqual(loupeTile(2560,1440,2,[5120,2880]), [4992,2752,128,128]);
  assert.deepEqual(loupeTile(10,10,1,[42,38]), [0,0,42,38]);
});
