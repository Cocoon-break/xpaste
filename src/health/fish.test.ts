import { test } from 'node:test';
import assert from 'node:assert/strict';
import { type Bounds, depthClamp, fishStage, MARGIN, MAX_FISH, Pond, separate } from './fish.ts';

const W = 1440, H = 900;
/** 平的水面，或者和 scene 里一样起伏的水面 */
function bounds(level: number, wavy = false, leaving = false): Bounds {
  const b: Bounds = { w: W, h: H, level, leaving, surface: (x) => H * (1 - b.level) + (wavy ? 8 * Math.sin(x * 0.0055 + t) + 3 * Math.sin(x * 0.0165) : 0) };
  return b;
}
let t = 0;
const run = (p: Pond, b: Bounds, secs: number, each?: () => void) => {
  for (let i = 0; i < secs * 30; i++) { t += 1 / 30; p.update(1 / 30, b); each?.(); }
};
const count = (p: Pond, kind: 'single' | 'school') => p.fish.filter((f) => f.kind === kind && !f.out).length;

test('fishStage：8% 以下没有鱼，8% 起单条，18% 起鱼群', () => {
  assert.equal(fishStage(0), 0);
  assert.equal(fishStage(0.079), 0);
  assert.equal(fishStage(0.08), 1);
  assert.equal(fishStage(0.179), 1);
  assert.equal(fishStage(0.18), 2);
  assert.equal(fishStage(0.56), 2);
});

test('Pond：按潮位放鱼，单条 2–3 条，鱼群 10–14 条，总数不超过 18', () => {
  for (const seed of [1, 2, 3, 4, 5, 6, 7, 8]) {
    const p = new Pond(seed), b = bounds(0.05);
    run(p, b, 2);
    assert.equal(p.fish.length, 0, `seed ${seed}: 5% 不该有鱼`);
    b.level = 0.12; run(p, b, 2);
    const s = count(p, 'single');
    assert.ok(s >= 2 && s <= 3, `seed ${seed}: 单条 ${s}`);
    assert.equal(count(p, 'school'), 0);
    b.level = 0.5; run(p, b, 2);
    const n = count(p, 'school');
    assert.ok(n >= 10 && n <= 14, `seed ${seed}: 鱼群 ${n}`);
    assert.equal(count(p, 'single'), s, '单条不重复放');
    assert.ok(p.fish.length <= MAX_FISH);
  }
});

test('Pond：退潮时鱼往下游、淡掉，最后一条不剩', () => {
  const p = new Pond(3), b = bounds(0.5);
  run(p, b, 4);
  const y0 = p.fish.reduce((s, f) => s + f.y, 0) / p.fish.length;
  b.leaving = true; run(p, b, 0.8);
  assert.ok(p.fish.every((f) => f.out), '都在走');
  assert.ok(p.fish.reduce((s, f) => s + f.y, 0) / p.fish.length > y0, '往下游');
  run(p, b, 4);
  assert.equal(p.fish.length, 0);
});

test('depthClamp：不高过水面下 12 px，不低过底；两头冲突时留在水下', () => {
  assert.equal(depthClamp(100, 200, 800), 200 + MARGIN);
  assert.equal(depthClamp(500, 200, 800), 500);
  assert.equal(depthClamp(900, 200, 800), 800);
  assert.equal(depthClamp(500, 200, 800, 30), 500);
  assert.equal(depthClamp(210, 200, 800, 30), 230);
  // 水退到鱼下面：宁可沉到底边外，也不露出水面
  assert.equal(depthClamp(700, 795, 800), 795 + MARGIN);
});

test('Pond：鱼一直在起伏的水面下至少 12 px、在底边以上', () => {
  for (const seed of [11, 12, 13]) {
    const p = new Pond(seed), b = bounds(0.26, true);
    const check = () => {
      for (const f of p.fish) {
        if (f.out) continue;
        assert.ok(f.y - f.ht >= b.surface(f.x) + MARGIN - 1e-6, `seed ${seed}: 鱼背露出水面 y=${f.y} ht=${f.ht} surf=${b.surface(f.x)}`);
        assert.ok(f.y + f.ht <= H + 1e-6, `seed ${seed}: 鱼沉到底边以下`);
      }
    };
    run(p, b, 8, check);
    b.level = 0.5; run(p, b, 12, check);
  }
});

test('Pond：潮位降到鱼的下面，鱼往下潜，还在水下', () => {
  const p = new Pond(21), b = bounds(0.55);
  run(p, b, 6);
  b.level = 0.3; // 还没退潮，但水面低了一截
  p.update(1 / 30, b);
  for (const f of p.fish) assert.ok(f.y - f.ht >= b.surface(f.x) + MARGIN - 1e-6);
});

test('separate：两条挨得太近的鱼推开到最小间距', () => {
  const a = { x: 100, y: 100 }, c = { x: 103, y: 101 };
  separate([a, c], 20);
  assert.ok(Math.hypot(a.x - c.x, a.y - c.y) >= 20 - 1e-9);
  // 重合的也能分开，且确定
  const p = [{ x: 50, y: 50 }, { x: 50, y: 50 }];
  separate(p, 10);
  assert.ok(Math.hypot(p[0].x - p[1].x, p[0].y - p[1].y) >= 10 - 1e-9);
  // 本来够远的不动
  const q = [{ x: 0, y: 0 }, { x: 30, y: 0 }];
  separate(q, 10);
  assert.deepEqual(q, [{ x: 0, y: 0 }, { x: 30, y: 0 }]);
});

test('鱼群：同一个种子每步都一样；游起来保持间距、不散', () => {
  const a = new Pond(42), b = new Pond(42), ba = bounds(0.5), bb = bounds(0.5);
  let minD = Infinity, maxSpread = 0;
  for (let i = 0; i < 600; i++) {
    a.update(1 / 30, ba); b.update(1 / 30, bb);
    const sa = a.fish.filter((f) => f.kind === 'school');
    for (let k = 0; k < sa.length; k++) for (let j = k + 1; j < sa.length; j++) minD = Math.min(minD, Math.hypot(sa[k].x - sa[j].x, sa[k].y - sa[j].y));
    if (i > 300 && sa.length) {
      const cx = sa.reduce((s, f) => s + f.x, 0) / sa.length, cy = sa.reduce((s, f) => s + f.y, 0) / sa.length;
      maxSpread = Math.max(maxSpread, ...sa.map((f) => Math.hypot(f.x - cx, f.y - cy)));
    }
  }
  assert.deepEqual(a.fish.map((f) => [f.x, f.y, f.psi]), b.fish.map((f) => [f.x, f.y, f.psi]));
  assert.ok(minD >= 14, `鱼群里最近的两条 ${minD.toFixed(1)} px`);
  assert.ok(maxSpread < 260, `鱼群散得太开 ${maxSpread.toFixed(0)} px`);
});

test('Pond.fit：浮层换到别的屏（尺寸变了），鱼按比例挪进新范围，接着在新水里游', () => {
  const p = new Pond(3), b = bounds(0.5);
  run(p, b, 6);
  const inside = p.fish.filter((f) => f.x >= 0 && f.x <= W && f.y <= H);
  assert.ok(inside.length >= 10);
  const w2 = 800, h2 = 600;
  p.fit(w2 / W, h2 / H);
  for (const f of inside) {
    assert.ok(f.x >= 0 && f.x <= w2, `x ${f.x}`);
    assert.ok(f.y <= h2, `y ${f.y}`);
  }
  const b2: Bounds = { w: w2, h: h2, level: 0.5, leaving: false, surface: () => h2 * 0.5 };
  for (let i = 0; i < 30; i++) {
    p.update(1 / 30, b2);
    for (const f of p.fish) assert.ok(f.y > h2 * 0.5 && f.y <= h2, `换屏后鱼在水外 y=${f.y}`);
  }
});
