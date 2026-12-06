import test from 'node:test';
import assert from 'node:assert/strict';
import { progressText } from './view.ts';

test('下载进度：知道总量给百分比，不知道给已下载多少', () => {
  assert.equal(progressText(0, 10_485_760), '正在下载 0%');
  assert.equal(progressText(5_242_880, 10_485_760), '正在下载 50%');
  assert.equal(progressText(10_485_760, 10_485_760), '正在下载 100%');
  assert.equal(progressText(5_242_880, null), '正在下载 5.0 MB');
  assert.equal(progressText(1, 0), '正在下载 0.0 MB'); // 总量为 0 当作不知道
});
