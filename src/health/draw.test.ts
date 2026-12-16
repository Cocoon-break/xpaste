import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  blooms, breathRound, dropRadius, dropRange, droop, fmtDur, frameRate, keepDrawing, leaves, previewView, puddleDrops, sproutFrac, sproutPx, stale, tideLevel,
} from './draw.ts';

const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} ≉ ${b}`);
test('tideLevel：到点才有，按 linger 涨，自动收起那一刻涨满', () => {
  assert.equal(tideLevel(-1, 180), 0);
  near(tideLevel(0, 180), 0.012);
  near(tideLevel(90, 180), 0.012 + 0.275);
  near(tideLevel(180, 180), 0.562);
  near(tideLevel(9999, 180), 0.562);
  near(tideLevel(300, 600), 0.012 + 0.275);
});
test('breathRound：按 repeat 分轮', () => {
  assert.equal(breathRound(-1, 600), -1);
  assert.equal(breathRound(0, 600), 0);
  assert.equal(breathRound(599, 600), 0);
  assert.equal(breathRound(600, 600), 1);
  assert.equal(breathRound(120, 60), 2);
});
test('dropRadius：span 秒里从 2.5 长到 13', () => {
  assert.equal(dropRadius(0, 3), 2.5);
  assert.equal(dropRadius(1.5, 3), 7.75);
  assert.equal(dropRadius(3, 3), 13);
  assert.equal(dropRadius(99, 3), 13);
  assert.equal(dropRadius(-1, 3), 2.5);
});
test('puddleDrops：到点一颗，之后每 repeat 一颗，最多 5 颗', () => {
  assert.equal(puddleDrops(2699, 2700, 600), 0);
  assert.equal(puddleDrops(2700, 2700, 600), 1);
  assert.equal(puddleDrops(3299, 2700, 600), 1);
  assert.equal(puddleDrops(3300, 2700, 600), 2);
  assert.equal(puddleDrops(99999, 2700, 600), 5);
  assert.equal(puddleDrops(180, 60, 60), 3);
});
test('droop：到点不蔫，到 linger（自动收起）蔫透', () => {
  assert.equal(droop(2699, 2700, 180), 0);
  assert.equal(droop(2700, 2700, 180), 0);
  assert.ok(droop(2790, 2700, 180) > 0.5 && droop(2790, 2700, 180) < 1);
  assert.equal(droop(2880, 2700, 180), 1);
  assert.equal(droop(9999, 2700, 180), 1);
});
test('leaves and blooms', () => { assert.equal(leaves(0), 2); assert.equal(leaves(30), 12); assert.equal(blooms(7), false); assert.equal(blooms(8), true); });
test('frameRate', () => {
  const rest = (over: number) => ({ sat: 3600 + over, over, linger: 180, repeat: 600 });
  assert.equal(frameRate({ rest: null, water: null, cups: 0 }, false), 10);
  assert.equal(frameRate({ rest: rest(100), water: null, cups: 0 }, false), 30);
  assert.equal(frameRate({ rest: rest(2500), water: null, cups: 0 }, false), 10);
  assert.equal(frameRate({ rest: null, water: { since: 2700, interval: 2700, pill: true, linger: 180, repeat: 600 }, cups: 0 }, true), 30);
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
test('previewView：从到点演起，约 10 秒演到快自动收起，然后停住', () => {
  // 提醒只在到点时出来（M35 规则 4）：第 0 秒就是到点，带牌子
  assert.deepEqual(previewView('rest', 0, 2), { rest: { sat: 3600, over: 0, linger: 600, repeat: 600 }, water: null, cups: 2 });
  const r = previewView('rest', 10, 0).rest!;
  // 潮水快涨满、还在第 0 轮（呼吸只带一轮）
  assert.ok(r.over > 500 && tideLevel(r.over, r.linger) > 0.5 && breathRound(r.over, r.repeat) === 0);
  assert.deepEqual(previewView('rest', 99, 0), previewView('rest', 10, 0));
  assert.deepEqual(previewView('water', 0, 3), { rest: null, water: { since: 2700, interval: 2700, pill: true, linger: 600, repeat: 600 }, cups: 3 });
  const w = previewView('water', 10, 0).water!;
  // 芽蔫透、掉了两颗水珠
  assert.ok(w.pill && droop(w.since, w.interval, w.linger) === 1 && puddleDrops(w.since, w.interval, w.repeat) === 2);
  assert.equal(previewView('water', 5, 0).water!.pill, true);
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
