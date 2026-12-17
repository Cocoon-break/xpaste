// 涨潮里的鱼（M35 规则 5，设计 4.2）：潮位到 8% 游进来 2–3 条大的，到 18% 从一侧游进来一群 10–14 条小的；退潮时往下游、跟着水淡掉。
// 不用图片，canvas 上逐帧画：纺锤形的身子（背深腹浅、侧线、鳞光）、半透明分叉的尾鳍、背鳍 / 胸鳍 / 腹鳍 / 臀鳍、带虹膜和高光的眼睛。
// 动作：从头到尾传过去的身体波（不是整条僵着只摆尾巴），速度有快有慢；掉头是绕竖直轴转过去的（头先转、身子跟着弯过来），不会一下子翻面。
// 镜头略微俯视（BETA）：掉头时头先转过来、身子跟着弯，看着是一条变短、弯成 C 形的鱼；身体左右摆动投到屏上看得出起伏（SWAY）。
// 鱼群是轻量的 boids（聚拢、对齐、分开，跟着一个四处游的目标），隔一阵从某条鱼起有一圈“惊一下”的波纹传过整群。
// 鱼一直在水面（scene 的 waveY）下至少 MARGIN、在底边以上；水面降到鱼身上时鱼往下潜。纯逻辑可在 node 里测，不碰 DOM。
import { clamp, lerp } from './draw.ts';

type Rgb = number[];
/** 潮位（占窗口高度的比例）到这里放单条、放鱼群 */
export const SINGLES_AT = 0.08, SCHOOL_AT = 0.18;
export const MAX_FISH = 18;
/** 鱼背离水面至少这么远（px） */
export const MARGIN = 12;
/** 鱼群里鱼头之间至少隔这么远（px） */
const SEP = 20;
/** 很小的俯视角：鱼身横向（垂直于屏幕的方向）投到屏上 y 的比例；大了掉头时整条鱼会竖起来。
 * 身体波的横摆另用 SWAY 投到屏上，才看得出从头传到尾 */
const BETA = 0.16, CB = Math.cos(BETA), SB = Math.sin(BETA), SWAY = 0.7;
/** 身子分几节；越靠头越密，鼻子圆 */
const N = 14;
const P = Math.PI;

/** 0：没有鱼；1：单条；2：单条 + 鱼群 */
export const fishStage = (level: number): 0 | 1 | 2 => (level >= SCHOOL_AT ? 2 : level >= SINGLES_AT ? 1 : 0);

/** 鱼背不高过水面下 `margin`，不低过 `floorY`；两头冲突（水快退光了）时留在水下 */
export const depthClamp = (y: number, surfaceY: number, floorY: number, margin = MARGIN): number =>
  Math.max(surfaceY + margin, Math.min(y, floorY));

/** 挨得比 `min` 近的两两推开，各让一半；重合的按序号定方向，结果确定 */
export function separate(fs: { x: number; y: number }[], min: number) {
  for (let i = 0; i < fs.length; i++) for (let j = i + 1; j < fs.length; j++) {
    const a = fs[i], b = fs[j];
    const d = Math.hypot(b.x - a.x, b.y - a.y);
    if (d >= min) continue;
    const k = (i * 7 + j) * 2.39996, dx = d < 1e-9 ? Math.cos(k) : (b.x - a.x) / d, dy = d < 1e-9 ? Math.sin(k) : (b.y - a.y) / d;
    const push = (min - d) / 2;
    a.x -= dx * push; a.y -= dy * push; b.x += dx * push; b.y += dy * push;
  }
}

/** 带种子的随机数（mulberry32），测试可复现 */
export function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export type Bounds = {
  w: number; h: number;
  /** 潮位，占窗口高度的比例 */
  level: number;
  /** 在退潮：鱼往下游、淡掉 */
  leaving: boolean;
  /** x 处的水面 y（就是画浪尖的那条线） */
  surface: (x: number) => number;
};

export type Fish = {
  kind: 'single' | 'school';
  /** 全长、身子最高处的一半 */
  len: number; ht: number;
  /** 鼻尖位置 */
  x: number; y: number;
  /** 偏航（0 朝右、π 朝左，绕竖直轴连续转，不回绕）、要转到的偏航、俯仰（正 = 头朝下） */
  psi: number; aim: number; phi: number;
  /** 当前速度、巡游速度（px/s） */
  sp: number; base: number;
  /** 摆尾相位 */
  ph: number;
  /** 每一节的偏航、俯仰：从头往后一节节跟上，掉头时身子弯过来 */
  yaw: Float64Array; pit: Float64Array;
  /** 淡入淡出 0..1；在走 */
  a: number; out: boolean;
  /** 单条自己的目标点、换目标的倒计时 */
  gx: number; gy: number; gt: number;
  /** 掉头往哪边转（±1），各条不一样 */
  turn: number;
  /** 速度起伏的相位偏移 */
  seed: number;
  /** 被波纹惊到的程度，慢慢回落 */
  kick: number;
  /** 屏上的速度方向（对齐用） */
  vx: number; vy: number;
};

/** 屏上一节朝前的方向（偏航 th、俯仰 ph） */
const fwdX = (th: number, ph: number) => Math.cos(ph) * Math.cos(th);
const fwdY = (th: number, ph: number) => Math.sin(ph) * CB + Math.cos(ph) * Math.sin(th) * SB;

export class Pond {
  fish: Fish[] = [];
  private r: () => number;
  private t = 0;
  /** 鱼群跟着的目标点、换目标倒计时、掉头方向 */
  private goal = { x: 0, y: 0, t: 0, turn: 1 };
  /** 最近一圈波纹：起点、开始时刻 */
  private ripple = { x: 0, y: 0, t0: -99, next: 5 };
  private school: Fish[] = [];

  constructor(seed = 1) { this.r = rng(seed); }

  clear() { this.fish.length = 0; }

  /** 窗口尺寸变了（浮层跟光标换到别的屏，M35 规则 10）：鱼、目标点、波纹按比例挪进新范围，贴水面、底边的由 keepIn 下一帧收 */
  fit(kx: number, ky: number) {
    for (const f of this.fish) { f.x *= kx; f.y *= ky; f.gx *= kx; f.gy *= ky; }
    this.goal.x *= kx; this.goal.y *= ky;
    this.ripple.x *= kx; this.ripple.y *= ky;
  }

  private make(kind: Fish['kind'], len: number, x: number, y: number, facing: number, base: number): Fish {
    const r = this.r, psi = facing > 0 ? 0 : P;
    return {
      kind, len, ht: len * (kind === 'single' ? 0.125 : 0.1), x, y, psi, aim: psi, phi: 0, sp: base, base,
      ph: r() * P * 2, yaw: new Float64Array(N).fill(psi), pit: new Float64Array(N), a: 1, out: false,
      gx: x, gy: y, gt: 0, turn: r() < 0.5 ? -1 : 1, seed: r() * 100, kick: 0, vx: facing, vy: 0,
    };
  }

  /** 水下能待的 y 区间（鱼头）：按水面最高处粗算，放鱼、挑目标用 */
  private band(b: Bounds, ht: number): [number, number] {
    const top = b.h * (1 - b.level) + 10 + MARGIN + ht, bot = b.h - 10 - ht;
    return top < bot ? [top, bot] : [bot, bot];
  }

  private spawnSingles(b: Bounds) {
    const r = this.r, n = r() < 0.5 ? 2 : 3;
    for (let i = 0; i < n; i++) {
      const side = r() < 0.5 ? -1 : 1, len = 70 + 40 * r(), [y0, y1] = this.band(b, len * 0.125);
      // 后面的晚一点进来
      const off = len * (0.2 + i * 2.5 + r());
      this.fish.push(this.make('single', len, side < 0 ? -off : b.w + off, lerp(y0, y1, 0.3 + 0.6 * r()), -side, 42 + 24 * r()));
    }
  }

  private spawnSchool(b: Bounds) {
    const r = this.r, n = 10 + Math.floor(r() * 5), side = r() < 0.5 ? -1 : 1, [y0, y1] = this.band(b, 5);
    const cy = lerp(y0, y1, 0.25 + 0.5 * r());
    for (let i = 0; i < n; i++) {
      const len = 35 + 15 * r(), dx = 30 + (i % 4) * 24 + r() * 18, dy = (Math.floor(i / 4) - 1.5) * 20 + (r() - 0.5) * 12;
      const f = this.make('school', len, side < 0 ? -dx : b.w + dx, clamp(cy + dy, y0, y1), -side, 80 + 14 * r());
      f.turn = 1;
      this.fish.push(f);
    }
    this.goal = { x: side < 0 ? b.w * (0.55 + 0.25 * r()) : b.w * (0.2 + 0.25 * r()), y: cy, t: 8, turn: r() < 0.5 ? -1 : 1 };
    this.ripple.next = this.t + 4 + 4 * r();
  }

  update(dt: number, b: Bounds) {
    if (dt <= 0) return;
    this.t += dt;
    const r = this.r, stage = b.leaving ? 0 : fishStage(b.level);
    let singles = 0, school = 0;
    for (const f of this.fish) {
      if ((f.kind === 'single' ? stage < 1 : stage < 2) && !f.out) f.out = true;
      if (!f.out) f.kind === 'single' ? singles++ : school++;
    }
    if (stage >= 1 && !singles) this.spawnSingles(b);
    if (stage >= 2 && !school) this.spawnSchool(b);

    // 鱼群：目标点四处游，到了或到时就换；隔一阵起一圈波纹
    const sc = this.school; sc.length = 0;
    for (const f of this.fish) if (f.kind === 'school' && !f.out) sc.push(f);
    if (sc.length) {
      let cx = 0, cy = 0;
      for (const f of sc) { cx += f.x; cy += f.y; }
      cx /= sc.length; cy /= sc.length;
      const g = this.goal;
      g.t -= dt;
      if (g.t < 0 || Math.hypot(g.x - cx, g.y - cy) < 90) {
        const [y0, y1] = this.band(b, 5);
        g.x = b.w * (0.12 + 0.76 * r()); g.y = lerp(y0, y1, 0.15 + 0.7 * r()); g.t = 7 + 6 * r();
        if (r() < 0.3) g.turn = -g.turn;
      }
      if (this.t > this.ripple.next) {
        const o = sc[Math.floor(r() * sc.length)];
        this.ripple = { x: o.x, y: o.y, t0: this.t, next: this.t + 5 + 6 * r() };
      }
    }

    for (const f of this.fish) {
      let dx = 0, dy = 0;
      if (f.kind === 'single') {
        f.gt -= dt;
        if (f.gt < 0 || Math.hypot(f.gx - f.x, f.gy - f.y) < 60) {
          const [y0, y1] = this.band(b, f.ht);
          f.gx = b.w * (0.12 + 0.76 * r()); f.gy = lerp(y0, y1, 0.1 + 0.8 * r()); f.gt = 6 + 8 * r();
        }
        const d = Math.hypot(f.gx - f.x, f.gy - f.y) || 1;
        dx = (f.gx - f.x) / d; dy = ((f.gy - f.y) / d) * 0.6;
      } else if (!f.out) this.boids(f, sc, dt);
      if (f.kind === 'school' && !f.out) { dx = f.vx; dy = f.vy; } // boids 把想去的方向写在 vx、vy 里
      // 左右边缘：掉头回来；离水面、底太近：往回偏
      if (f.x < 110) dx += 1.4; else if (f.x > b.w - 110) dx -= 1.4; // 右边还有潮位刻度
      const room = f.y - f.ht - b.surface(f.x) - MARGIN;
      if (room < 25) dy += (25 - room) / 25;
      if (f.y + f.ht > b.h - 40) dy -= 0.8;
      if (f.out) { dy = 1.6; dx *= 0.5; }
      this.steer(f, dx, dy, dt);
      this.move(f, dt);
    }
    if (sc.length > 1) separate(sc, SEP);
    for (const f of this.fish) this.keepIn(f, b);
    // 走完了的拿掉
    let k = 0;
    for (const f of this.fish) if (!(f.out && (f.a <= 0 || f.y - f.ht * 3 > b.h))) this.fish[k++] = f;
    this.fish.length = k;
  }

  /** 鱼群里一条想去的方向：分开、对齐、聚拢、跟着目标，写进 vx、vy */
  private boids(f: Fish, sc: Fish[], dt: number) {
    let sx = 0, sy = 0, ax = 0, ay = 0, cx = 0, cy = 0, n = 0;
    for (const o of sc) {
      if (o === f) continue;
      const dx = o.x - f.x, dy = o.y - f.y, d = Math.hypot(dx, dy);
      if (d > 130) continue;
      n++; cx += dx; cy += dy; ax += o.vx; ay += o.vy;
      if (d < SEP * 1.8 && d > 1e-6) { const k = (SEP * 1.8 - d) / (SEP * 1.8) / d; sx -= dx * k; sy -= dy * k; }
    }
    const g = this.goal, gd = Math.hypot(g.x - f.x, g.y - f.y) || 1;
    let dx = ((g.x - f.x) / gd) * 0.7, dy = ((g.y - f.y) / gd) * 0.7;
    if (n) {
      const al = Math.hypot(ax, ay) || 1;
      dx += (ax / al) * 0.9 + (cx / n) / 60 + sx * 2.2;
      dy += (ay / al) * 0.9 + (cy / n) / 60 + sy * 2.2;
    }
    // 波纹：传到这条鱼时惊一下，加速、头一歪
    const e = (this.t - this.ripple.t0) * 170 - Math.hypot(f.x - this.ripple.x, f.y - this.ripple.y);
    f.kick = Math.max(f.kick * Math.exp(-2.5 * dt), Math.exp(-(e * e) / 900));
    dy += f.kick * 0.5 * Math.sin(f.seed);
    const l = Math.hypot(dx, dy) || 1;
    f.vx = dx / l; f.vy = dy / l;
  }

  /** 转向：偏航只在想去的方向明显反过来时才掉头，绕竖直轴转过去；俯仰慢慢跟上 */
  private steer(f: Fish, dx: number, dy: number, dt: number) {
    const d = Math.hypot(dx, dy) || 1, facing = Math.cos(f.aim) > 0 ? 1 : -1;
    if (dx * facing < -0.3 * d) f.aim += (f.kind === 'school' ? this.goal.turn : f.turn) * P;
    const rate = f.kind === 'school' ? 3.4 : 2.4, e = f.aim - f.psi;
    f.psi += clamp(e * 4 * dt, -rate * dt, rate * dt);
    if (Math.abs(f.aim - f.psi) < 1e-3) { f.psi = f.aim; if (f.kind === 'single') f.turn = this.r() < 0.5 ? -1 : 1; }
    const maxP = f.out ? 0.6 : f.kind === 'school' ? 0.36 : 0.28, want = clamp(Math.atan2(dy, Math.abs(dx)), -maxP, maxP);
    f.phi += (want - f.phi) * Math.min(1, dt * (f.kind === 'school' ? 2.6 : 1.6));
  }

  private move(f: Fish, dt: number) {
    // 速度：慢慢起伏，掉头时慢下来，惊一下时快一截；走的时候快一点
    const vary = 1 + 0.16 * Math.sin(this.t * 0.37 + f.seed) + 0.09 * Math.sin(this.t * 1.13 + f.seed * 2.1);
    const turning = Math.abs(Math.cos(f.psi));
    const tgt = f.base * vary * (0.55 + 0.45 * turning) * (f.out ? 1.3 : 1) + f.kick * f.base * 0.9;
    f.sp += (tgt - f.sp) * Math.min(1, dt * 1.8);
    // 摆尾频率跟着速度走
    f.ph += dt * P * 2 * (0.7 + f.sp / (f.len * 0.55));
    f.x += fwdX(f.psi, f.phi) * f.sp * dt;
    f.y += fwdY(f.psi, f.phi) * f.sp * dt;
    // 每一节跟上前一节：总共约 0.3 秒的滞后
    const k = 1 - Math.exp(-dt * N / 0.3);
    f.yaw[0] = f.psi; f.pit[0] = f.phi;
    for (let i = 1; i < N; i++) { f.yaw[i] += (f.yaw[i - 1] - f.yaw[i]) * k; f.pit[i] += (f.pit[i - 1] - f.pit[i]) * k; }
    if (f.out) f.a = Math.max(0, f.a - dt * 0.55);
    else f.a = Math.min(1, f.a + dt);
  }

  /** 头、身子中间、尾巴三处都在水面下 MARGIN（连背鳍、身体波一起算）、底边以上；退潮时不管底边（往下游出去） */
  private keepIn(f: Fish, b: Bounds) {
    const m = N >> 1, L = f.len * 0.8;
    const mx = f.x - fwdX(f.yaw[m], f.pit[m]) * L * 0.5, my = f.y - fwdY(f.yaw[m], f.pit[m]) * L * 0.5;
    const tx = f.x - fwdX(f.yaw[N - 1], f.pit[N - 1]) * L, ty = f.y - fwdY(f.yaw[N - 1], f.pit[N - 1]) * L;
    const top = Math.max(b.surface(f.x), b.surface(mx) - (my - f.y), b.surface(tx) - (ty - f.y)) + f.ht * 1.9;
    const floor = f.out ? Infinity : b.h - f.ht - Math.max(0, my - f.y, ty - f.y);
    const y = depthClamp(f.y, top, floor);
    if (y > f.y && f.phi < 0) f.phi *= 0.8; // 顶到水面就别再往上拱
    f.y = y;
  }

  /** 画在水里（scene 在水面填色之后、浪尖之前调）。`water`：水的颜色，鱼往它染一点、越深越蓝越暗 */
  draw(ctx: CanvasRenderingContext2D, b: Bounds, dark: boolean, water: Rgb) {
    const lv = b.h * (1 - b.level);
    for (let pass = 0; pass < 2; pass++) for (const f of this.fish) {
      if ((f.kind === 'school') !== (pass === 0) || f.a <= 0) continue;
      const depth = clamp((f.y - lv) / Math.max(1, b.h - lv), 0, 1);
      drawFish(ctx, f, depth, dark, water);
    }
  }
}

/* ================= 画一条鱼 ================= */
// 复用的数组：每节的屏上位置、身子上下的边、背向（屏上“上”）、半高
const px = new Float64Array(N), py = new Float64Array(N), ax = new Float64Array(N), ay = new Float64Array(N);
const bx = new Float64Array(N), by = new Float64Array(N), ux = new Float64Array(N), uy = new Float64Array(N), hh = new Float64Array(N);
/** 每节在身长上的位置 0（鼻尖）..1（尾柄）：头部密 */
const U = Float64Array.from({ length: N }, (_, i) => Math.pow(i / (N - 1), 1.35));
/** 侧面轮廓：圆钝的头，最高处在 1/3，往尾柄收成凹的线 */
const profile = (u: number, neck: number) => {
  if (u < 0.32) { const k = (0.32 - u) / 0.32; return Math.pow(Math.max(0, 1 - k * k), 0.85); }
  const g = (u - 0.32) / 0.68;
  return neck + (1 - neck) * Math.pow(0.5 + 0.5 * Math.cos(P * g), 0.9);
};
/** 横向摆幅（占全长）：头部一点点、身子前 1/3 几乎不动、往尾巴越来越大 */
const swing = (u: number) => 0.02 - 0.1 * u + 0.19 * u * u;

const SPECIES = {
  // 鲻鱼一类：灰蓝的背、银灰的侧面、发白的肚子，几条淡淡的纵纹，金色虹膜
  single: { back: [34, 52, 66], side: [176, 190, 198], belly: [236, 238, 236], fin: [92, 112, 126], iris: [178, 150, 86], dorsal: 2, neck: 0.13 },
  // 沙丁鱼一类：蓝绿的背、亮银的侧面、一排小黑点
  school: { back: [22, 62, 92], side: [196, 212, 222], belly: [242, 245, 246], fin: [84, 112, 132], iris: [200, 206, 210], dorsal: 1, neck: 0.2 },
};

const rgba = (c: Rgb, a: number) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${clamp(a, 0, 1)})`;
const mix = (a: Rgb, b: Rgb, t: number) => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];

function drawFish(ctx: CanvasRenderingContext2D, f: Fish, depth: number, dark: boolean, water: Rgb) {
  const sp = SPECIES[f.kind], L = f.len * 0.8, amp = f.len * (1 + f.kick * 0.6);
  // 透过水看：越深越蓝越暗、越淡
  const tint = 0.1 + 0.3 * depth, dim = 1 - 0.2 * depth;
  const tone = (c: Rgb) => mix(c, water, tint).map((v) => v * dim);
  const back = tone(sp.back), side = tone(sp.side), belly = tone(sp.belly), fin = tone(sp.fin);
  ctx.globalAlpha = f.a * (dark ? 0.9 - 0.14 * depth : 0.86 - 0.12 * depth);

  // 脊柱：从鼻尖往后一节节接上去，每节用自己的偏航 / 俯仰（掉头时身子弯过来）；再加横向的身体波
  let x = f.x, y = f.y, prevU = 0;
  for (let i = 0; i < N; i++) {
    const u = U[i], th = f.yaw[i], pi = f.pit[i];
    if (i) { const ds = (u - prevU) * L; x -= fwdX(th, pi) * ds; y -= fwdY(th, pi) * ds; }
    prevU = u;
    // 横向摆：从头往尾传过去的波；横向（L 轴）投到屏上本是 (−sinθ, cosθ·SB)，屏上起伏再放大一点（SWAY）才看得出身体波
    const s = amp * swing(u) * Math.sin(f.ph - u * P * 1.8);
    px[i] = x - Math.sin(th) * s; py[i] = y + Math.cos(th) * SWAY * s;
    // 背向（U 轴）投到屏上，永远朝上；横向（身子厚度）
    ux[i] = Math.sin(pi) * Math.cos(th); uy[i] = -Math.cos(pi) * CB + Math.sin(pi) * Math.sin(th) * SB;
    hh[i] = f.ht * profile(u, sp.neck);
  }
  // 轮廓：法线方向上的截面椭圆（高 hh、厚 0.55 hh）的支撑半径
  for (let i = 0; i < N; i++) {
    const a = Math.max(0, i - 1), c = Math.min(N - 1, i + 1);
    let tx = px[a] - px[c], ty = py[a] - py[c];
    const tl = Math.hypot(tx, ty) || 1; tx /= tl; ty /= tl;
    let nx = -ty, ny = tx;
    if (nx * ux[i] + ny * uy[i] < 0) { nx = -nx; ny = -ny; } // 法线朝背
    const th = f.yaw[i], lx = -Math.sin(th), ly = Math.cos(th) * SB;
    const r = Math.hypot(hh[i] * (nx * ux[i] + ny * uy[i]), hh[i] * 0.55 * (nx * lx + ny * ly));
    const rr = Math.max(r, hh[i] * 0.45);
    ax[i] = px[i] + nx * rr * 0.95; ay[i] = py[i] + ny * rr * 0.95; // 背
    bx[i] = px[i] - nx * rr * 1.08; by[i] = py[i] - ny * rr * 1.08; // 腹：略鼓
  }
  const ph = f.ph, m = Math.round(N * 0.4);

  // ---- 身子后面的鳍：背鳍、腹鳍、臀鳍、尾鳍 ----
  ctx.lineJoin = 'round'; ctx.lineCap = 'round';
  const finFill = rgba(fin, 0.55), finRay = rgba(back, f.kind === 'single' ? 0.22 : 0.14);
  const node = (u: number) => { let i = 0; while (i < N - 2 && U[i + 1] < u) i++; return i; };
  // 背鳍：一片（沙丁鱼）或前后两片（鲻鱼）
  const dorsals = sp.dorsal === 2 ? [[0.34, 0.45, 0.62], [0.58, 0.69, 0.48]] : [[0.4, 0.55, 0.6]];
  for (const [u0, u1, hgt] of dorsals) {
    const i0 = node(u0), i1 = node(u1), sway = Math.sin(ph * 0.5 + u0 * 6) * 0.15;
    const h = f.ht * hgt;
    ctx.beginPath(); ctx.moveTo(ax[i0], ay[i0]);
    const tipX = ax[i0] + ux[i0] * h + (px[i1] - px[i0]) * (0.35 + sway), tipY = ay[i0] + uy[i0] * h + (py[i1] - py[i0]) * (0.35 + sway);
    ctx.quadraticCurveTo(ax[i0] + ux[i0] * h * 0.7, ay[i0] + uy[i0] * h * 0.7, tipX, tipY);
    ctx.quadraticCurveTo(lerp(tipX, ax[i1], 0.5) + ux[i1] * h * 0.1, lerp(tipY, ay[i1], 0.5) + uy[i1] * h * 0.1, ax[i1], ay[i1]);
    ctx.closePath(); ctx.fillStyle = finFill; ctx.fill();
    ctx.beginPath();
    for (let k = 0; k <= 3; k++) { const t = k / 3, bxk = lerp(ax[i0], ax[i1], t), byk = lerp(ay[i0], ay[i1], t); ctx.moveTo(bxk, byk); ctx.lineTo(lerp(bxk, tipX, 0.85 - t * 0.4), lerp(byk, tipY, 0.85 - t * 0.4)); }
    ctx.strokeStyle = finRay; ctx.lineWidth = 0.6; ctx.stroke();
  }
  // 腹鳍、臀鳍：肚子下面的小三角，轻轻扇
  for (const [u0, u1, hgt, fq] of [[0.44, 0.52, 0.42, 0.7], [0.7, 0.8, 0.34, 0.5]]) {
    const i0 = node(u0), i1 = node(u1), h = f.ht * hgt * (1 + 0.15 * Math.sin(ph * fq + u0 * 9));
    const tipX = bx[i1] - ux[i1] * h + (px[i1] - px[i0]) * 0.4, tipY = by[i1] - uy[i1] * h + (py[i1] - py[i0]) * 0.4;
    ctx.beginPath(); ctx.moveTo(bx[i0], by[i0]); ctx.quadraticCurveTo(bx[i0] - ux[i0] * h * 0.6, by[i0] - uy[i0] * h * 0.6, tipX, tipY); ctx.lineTo(bx[i1], by[i1]); ctx.closePath();
    ctx.fillStyle = finFill; ctx.fill();
  }
  // 尾鳍：竖着的一片，跟着尾巴摆、绕竖直轴转时变窄；分叉
  {
    const e = N - 1, th = f.yaw[e] + 0.62 * (amp / f.len) * Math.sin(ph - 1.15 * P * 1.8 - 0.5), pi = f.pit[e];
    const fx = -fwdX(th, pi), fy = -fwdY(th, pi), cl = f.len * 0.24, ch = f.ht * 1.25;
    const ox = px[e], oy = py[e], vx = ux[e], vy = uy[e];
    const pt = (a: number, b: number): [number, number] => [ox + fx * cl * a + vx * ch * b, oy + fy * cl * a + vy * ch * b];
    const r0 = pt(0, 0.32), r1 = pt(0, -0.32), up = pt(1.02, 1), lo = pt(1.02, -1), notch = pt(0.52, 0), c1 = pt(0.35, 0.62), c2 = pt(0.35, -0.62);
    const n1 = pt(0.8, 0.3), n2 = pt(0.8, -0.3);
    ctx.beginPath(); ctx.moveTo(...r0); ctx.quadraticCurveTo(...c1, ...up); ctx.quadraticCurveTo(...n1, ...notch); ctx.quadraticCurveTo(...n2, ...lo); ctx.quadraticCurveTo(...c2, ...r1); ctx.closePath();
    const g = ctx.createLinearGradient(ox, oy, ox + fx * cl, oy + fy * cl);
    g.addColorStop(0, rgba(fin, 0.82)); g.addColorStop(1, rgba(fin, 0.45));
    ctx.fillStyle = g; ctx.fill();
    ctx.beginPath();
    for (let k = -3; k <= 3; k++) { if (!k) continue; const t = k / 3, [ex, ey] = pt(Math.abs(t) > 0.5 ? 0.95 : 0.6 + 0.3 * Math.abs(t), t * 0.92); ctx.moveTo(...pt(0, t * 0.25)); ctx.lineTo(ex, ey); }
    ctx.strokeStyle = finRay; ctx.lineWidth = 0.55; ctx.stroke();
  }

  // ---- 身子 ----
  const bodyPath = () => {
    ctx.beginPath(); ctx.moveTo(px[0], py[0]);
    for (let i = 1; i < N - 1; i++) ctx.quadraticCurveTo(ax[i], ay[i], (ax[i] + ax[i + 1]) / 2, (ay[i] + ay[i + 1]) / 2);
    ctx.lineTo(ax[N - 1], ay[N - 1]); ctx.lineTo(bx[N - 1], by[N - 1]);
    for (let i = N - 2; i > 0; i--) ctx.quadraticCurveTo(bx[i], by[i], (bx[i] + bx[i - 1]) / 2, (by[i] + by[i - 1]) / 2);
    ctx.closePath();
  };
  bodyPath();
  // 背深腹浅：沿背向（屏上朝上）的渐变
  const hm = f.ht * 1.05;
  const g = ctx.createLinearGradient(px[m] + ux[m] * hm, py[m] + uy[m] * hm, px[m] - ux[m] * hm, py[m] - uy[m] * hm);
  g.addColorStop(0, rgba(back, 1)); g.addColorStop(0.22, rgba(back, 1)); g.addColorStop(0.4, rgba(mix(back, side, 0.7), 1)); g.addColorStop(0.5, rgba(side, 1));
  g.addColorStop(0.72, rgba(belly, 1)); g.addColorStop(0.9, rgba(belly, 1)); g.addColorStop(1, rgba(mix(belly, back, 0.35), 1));
  ctx.fillStyle = g; ctx.fill();
  ctx.strokeStyle = rgba(back, 0.3); ctx.lineWidth = 0.6; ctx.stroke();

  ctx.save(); ctx.clip();
  // 鳞光：侧面一条亮带，亮处顺着身体波往后走（侧面转向光时一闪）
  for (let i = 2; i < N - 1; i++) {
    const glint = Math.max(0, Math.sin(ph - U[i] * P * 1.8 + 0.6));
    ctx.beginPath(); ctx.moveTo(px[i - 1] + ux[i - 1] * hh[i - 1] * 0.08, py[i - 1] + uy[i - 1] * hh[i - 1] * 0.08); ctx.lineTo(px[i] + ux[i] * hh[i] * 0.08, py[i] + uy[i] * hh[i] * 0.08);
    ctx.strokeStyle = `rgba(255,255,255,${(0.07 + 0.2 * glint) * (1 - depth * 0.5)})`; ctx.lineWidth = Math.max(1, hh[i] * 0.55); ctx.stroke();
  }
  // 鳞片：几排很淡的小弧（只画大鱼）
  if (f.kind === 'single') {
    ctx.beginPath();
    for (let i = 3; i < N - 2; i++) for (let row = -2; row <= 2; row++) {
      const o = row * 0.3 + (i % 2 ? 0.15 : 0), cx = px[i] + ux[i] * hh[i] * o, cy = py[i] + uy[i] * hh[i] * o, rad = hh[i] * 0.17;
      const ang = Math.atan2(py[i - 1] - py[i + 1], px[i - 1] - px[i + 1]);
      ctx.moveTo(cx + Math.cos(ang - 1.2) * rad, cy + Math.sin(ang - 1.2) * rad); ctx.arc(cx, cy, rad, ang - 1.2, ang + 1.2);
    }
    ctx.strokeStyle = rgba(back, 0.1); ctx.lineWidth = 0.5; ctx.stroke();
    // 鲻鱼的几条淡纵纹
    for (const o of [0.32, 0.55]) {
      ctx.beginPath();
      for (let i = 2; i < N - 1; i++) { const X = px[i] + ux[i] * hh[i] * o, Y = py[i] + uy[i] * hh[i] * o; if (i === 2) ctx.moveTo(X, Y); else ctx.lineTo(X, Y); }
      ctx.strokeStyle = rgba(back, 0.22); ctx.lineWidth = 0.8; ctx.stroke();
    }
  } else {
    // 沙丁鱼侧面一排小黑点
    ctx.beginPath();
    for (let k = 0; k < 5; k++) { const i = node(0.26 + k * 0.07), o = 0.3; ctx.moveTo(px[i] + ux[i] * hh[i] * o + 0.9, py[i] + uy[i] * hh[i] * o); ctx.arc(px[i] + ux[i] * hh[i] * o, py[i] + uy[i] * hh[i] * o, Math.max(0.6, f.ht * 0.13), 0, P * 2); }
    ctx.fillStyle = rgba(back, 0.55); ctx.fill();
  }
  // 侧线
  ctx.beginPath();
  for (let i = 2; i < N - 1; i++) { const o = 0.42 - 0.3 * U[i], X = px[i] + ux[i] * hh[i] * o, Y = py[i] + uy[i] * hh[i] * o; if (i === 2) ctx.moveTo(X, Y); else ctx.lineTo(X, Y); }
  ctx.strokeStyle = rgba(back, 0.35); ctx.lineWidth = 0.6; ctx.stroke();
  // 鳃盖：头后一道弧
  {
    const i = node(0.2), j = node(0.15);
    ctx.beginPath(); ctx.moveTo(ax[j], ay[j]); ctx.quadraticCurveTo(px[i], py[i], bx[j], by[j]);
    ctx.strokeStyle = rgba(back, 0.4); ctx.lineWidth = Math.max(0.6, f.ht * 0.08); ctx.stroke();
    // 鳃盖上一块淡淡的反光
    ctx.beginPath(); ctx.moveTo(ax[j], ay[j]); ctx.quadraticCurveTo(px[j], py[j], bx[j], by[j]); ctx.quadraticCurveTo(px[i] , py[i], ax[j], ay[j]);
    ctx.fillStyle = 'rgba(255,255,255,.08)'; ctx.fill();
  }
  ctx.restore();

  // ---- 胸鳍：贴着身子、在鳃盖后面，慢慢扇 ----
  {
    const i = node(0.22), a = 0.5 + 0.3 * Math.sin(ph * 0.55 + f.seed);
    const bx0 = px[i] - ux[i] * hh[i] * 0.35, by0 = py[i] - uy[i] * hh[i] * 0.35;
    const bk = Math.hypot(px[i] - px[i + 2], py[i] - py[i + 2]) || 1, kx = (px[i + 2] - px[i]) / bk, ky = (py[i + 2] - py[i]) / bk;
    const l = f.len * 0.16, dxp = kx * Math.cos(a) - ux[i] * Math.sin(a), dyp = ky * Math.cos(a) - uy[i] * Math.sin(a);
    ctx.beginPath(); ctx.moveTo(bx0 + ux[i] * f.ht * 0.12, by0 + uy[i] * f.ht * 0.12);
    ctx.quadraticCurveTo(bx0 + dxp * l * 0.8 + ux[i] * f.ht * 0.2, by0 + dyp * l * 0.8 + uy[i] * f.ht * 0.2, bx0 + dxp * l, by0 + dyp * l);
    ctx.quadraticCurveTo(bx0 + dxp * l * 0.5 - ux[i] * f.ht * 0.1, by0 + dyp * l * 0.5 - uy[i] * f.ht * 0.1, bx0, by0);
    ctx.fillStyle = rgba(mix(fin, belly, 0.3), 0.55); ctx.fill();
  }

  // ---- 眼睛：深色眼眶、虹膜、瞳孔、高光；转身时跟着压扁 ----
  {
    const i = node(0.075), o = 0.22, ex = px[i] + ux[i] * hh[i] * o, ey = py[i] + uy[i] * hh[i] * o;
    const r = Math.max(1.4, f.len * 0.027), sq = 0.45 + 0.55 * Math.abs(Math.cos(f.yaw[i]));
    const ang = Math.atan2(py[i] - py[i + 1], px[i] - px[i + 1]);
    ctx.save(); ctx.translate(ex, ey); ctx.rotate(ang); ctx.scale(sq, 1);
    ctx.beginPath(); ctx.arc(0, 0, r, 0, P * 2); ctx.fillStyle = rgba(tone(sp.iris), 1); ctx.fill();
    ctx.lineWidth = 0.5; ctx.strokeStyle = rgba(back, 0.6); ctx.stroke();
    ctx.beginPath(); ctx.arc(r * 0.06, r * 0.04, r * 0.7, 0, P * 2); ctx.fillStyle = '#06090c'; ctx.fill();
    ctx.restore();
    ctx.beginPath(); ctx.arc(ex - r * 0.25, ey - r * 0.3, Math.max(0.45, r * 0.22), 0, P * 2); ctx.fillStyle = 'rgba(255,255,255,.85)'; ctx.fill();
    // 嘴：鼻尖一小道
    ctx.beginPath(); ctx.moveTo(px[0], py[0]); ctx.lineTo(lerp(px[0], px[1], 0.9) - ux[1] * hh[1] * 0.15, lerp(py[0], py[1], 0.9) - uy[1] * hh[1] * 0.15);
    ctx.strokeStyle = rgba(back, 0.5); ctx.lineWidth = 0.6; ctx.stroke();
  }
  ctx.globalAlpha = 1;
}
