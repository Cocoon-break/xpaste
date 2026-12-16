import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  blooms, breathRound, dropRadius, dropRange, droop, fmtDur, frameRate, keepDrawing, leaves, previewView, puddleDrops, sproutFrac, sproutPx, stale, tideLevel,
} from './draw.ts';

test('tideLevel', () => {
  assert.equal(tideLevel(-301), 0);
  assert.equal(tideLevel(-300), 0);
  assert.ok(Math.abs(tideLevel(0) - 0.012) < 1e-9);
  assert.ok(Math.abs(tideLevel(2400) - 0.562) < 1e-9);
  assert.ok(Math.abs(tideLevel(9999) - 0.562) < 1e-9);
});
test('breathRound', () => { assert.equal(breathRound(-1), -1); assert.equal(breathRound(0), 0); assert.equal(breathRound(599), 0); assert.equal(breathRound(600), 1); });
test('dropRadius', () => { assert.equal(dropRadius(1620, 2700), 2.5); assert.equal(dropRadius(2700, 2700), 13); });
test('puddleDrops', () => { assert.equal(puddleDrops(2699, 2700), 0); assert.equal(puddleDrops(2700, 2700), 1); assert.equal(puddleDrops(3300, 2700), 2); assert.equal(puddleDrops(99999, 2700), 5); });
test('droop', () => { assert.equal(droop(1485, 2700), 0); assert.equal(droop(3510, 2700), 1); });
test('leaves and blooms', () => { assert.equal(leaves(0), 2); assert.equal(leaves(30), 12); assert.equal(blooms(7), false); assert.equal(blooms(8), true); });
test('frameRate', () => {
  assert.equal(frameRate({ rest: { sat: 3300, over: -300 }, water: null, cups: 0 }, false), 10);
  assert.equal(frameRate({ rest: { sat: 3700, over: 100 }, water: null, cups: 0 }, false), 30);
  assert.equal(frameRate({ rest: { sat: 6100, over: 2500 }, water: null, cups: 0 }, false), 10);
  assert.equal(frameRate({ rest: null, water: { since: 1700, interval: 2700, pill: false }, cups: 0 }, true), 30);
});
test('sprout position', () => {
  assert.equal(sproutPx(null, 1440), 150);
  assert.equal(sproutPx(0.5, 1440), 720);
  assert.equal(sproutPx(0, 1440), 60);
  assert.equal(sproutPx(1, 1440), 1380);
  assert.equal(sproutFrac(720, 1440), 0.5);
  assert.equal(sproutFrac(-10, 1440), 0);
  assert.deepEqual(dropRange(150, 1440), [0.15, 0.45]);
  assert.deepEqual(dropRange(1000, 1440), [0.55, 0.85]);
});
test('fmtDur', () => { assert.equal(fmtDur(4320), '1 小时 12 分'); assert.equal(fmtDur(3600), '1 小时'); assert.equal(fmtDur(2700), '45 分钟'); });
test('previewView：约 10 秒演到到点之后，然后停住', () => {
  assert.deepEqual(previewView('rest', 0, 2), { rest: { sat: 3300, over: -300 }, water: null, cups: 2 });
  const r = previewView('rest', 10, 0).rest!;
  // 到点之后、还在第 0 轮（呼吸只带一轮）
  assert.ok(r.over > 500 && breathRound(r.over) === 0);
  assert.deepEqual(previewView('rest', 99, 0), previewView('rest', 10, 0));
  assert.deepEqual(previewView('water', 0, 3), { rest: null, water: { since: 1620, interval: 2700, pill: false }, cups: 3 });
  const w = previewView('water', 10, 0).water!;
  assert.ok(w.pill && w.since > 3200);
  assert.equal(previewView('water', 5, 0).water!.pill, false);
});
test('stale：点了“喝了”之后杯数没跟上的旧视图跳过，3 秒后认', () => {
  const p = { cups: 4, at: 1000 };
  assert.equal(stale(null, 3, 1500), false);
  assert.equal(stale(p, 3, 1500), true);
  assert.equal(stale(p, 4, 1500), false);
  assert.equal(stale(p, 0, 4000), false);
});
test('keepDrawing', () => {
  // 窗口在屏上：有东西画或在动就接着画
  assert.equal(keepDrawing({ drawn: true, busy: false }, true), true);
  assert.equal(keepDrawing({ drawn: false, busy: true }, true), true);
  assert.equal(keepDrawing({ drawn: false, busy: false }, true), false);
  // 前台全屏、截图时窗口藏着：动画没演完也停（M35 规则 16）
  assert.equal(keepDrawing({ drawn: true, busy: true }, false), false);
});
