import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  blooms, breathRound, dropRadius, dropRange, droop, fmtDur, frameRate, leaves, puddleDrops, sproutFrac, sproutPx, tideLevel,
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
