//! 长截图拼接（M23 规则 13）：同一区域连续截到的帧（RGBA、行紧密排列、宽高不变），逐行比对找出这一帧落在已拼好的
//! 长图的什么位置，把新露出的行接进结果。顶部、底部不随滚动变化的行（吸顶的标题栏、底部工具栏）只保留一份：
//! 标题栏留在结果最上面，底栏留在最下面。每帧底部的几行（窗口圆角、渐隐、没画完的半行）先不接，
//! 等它们滚上来、在下一帧里画好了再接；结束时补上最后一帧的底部。
//!
//! 新帧先和上一帧比（上一帧定位到了时，参考 iShot：相邻两帧重叠最多），对不上再在长图最后几屏里找，再找不到在
//! 整张长图里找：滚得太快接不上时，往回滚到预览里已有的任何位置（包括长图开头）都能接着拼。
//!
//! 先按行哈希精确比对。找不到时退一步，只和上次接上的那帧近似比对（`follow`）：背景图不随文字滚动的终端、
//! 半透明窗口、小数像素滚动，滚过之后没有一行完全相同。近似比对要明显胜出才接（见 `follow`），
//! 一行行很像的内容错开整行时各个位置差不多好，分不出胜负，报没接上，不接错。
//!
//! 自动滚动时知道大约滚了多少（`push_near`）：先只在预期位置附近找，判定规则不变，只是离得远的“像”的位置
//! 不再参与比较；附近找不到再按全范围找。

use std::cell::OnceCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::RangeInclusive;

/// 结果最多这么多像素（约 190 MB 的 RGBA）；行数另有上限。到上限后不再接
pub const MAX_PIXELS: usize = 48_000_000;
pub const MAX_ROWS: usize = 32_000;
/// 新帧先在长图最后这么多屏里找位置，找不到再在整张长图里找
const SEARCH_SCREENS: usize = 4;
/// 近似比对时每行按亮度分成这么多段求和，粗筛位置
const SEGS: usize = 8;
/// 粗筛后逐像素核对的位置数
const PICKS: usize = 6;

#[derive(Debug, Clone, Copy)]
struct Row {
    hash: u64,
    /// 整行同一种颜色（空白处）：能和任何空白行对上，不能作为对齐的依据
    plain: bool,
}

/// `push` 的结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// 没有新内容：画面没动、只有零星几行变化（光标闪烁），或往回滚到了已拼好的位置
    Same,
    /// 长图长高了这么多行
    Added(usize),
    /// 在长图里找不到这一帧：滚得太快（两帧之间超过一屏）、超出了已拼好的部分，或画面整体变了。
    /// 不接，往回滚到已拼好的部分就能接着拼
    Lost,
    /// 已到上限，不再接
    Full,
}

pub struct Stitch {
    w: usize,
    h: usize,
    /// 每行只比第 `from` 到 `cmp_w` 列：右侧的滚动条随滚动移动，整列都会对不上；左右两边不随滚动的列
    /// （吸顶的侧栏）在接不上时找出来，之后一直不比（见 `narrow`）
    from: usize,
    cmp_w: usize,
    /// 每帧底部这么多行先不接，等它们滚上来再接：窗口的圆角、渐隐、还没画完的半行都在这里
    guard: usize,
    /// 上一次送进来的帧（不论接没接上）：看画面动没动、哪些行不随滚动变化
    prev: Vec<Row>,
    prev_px: Vec<u8>,
    /// 还没接上过新内容：第一帧可能是还没淡出完的遮罩，颜色差一点的同一画面来了就换掉它
    fresh: bool,
    /// 上一次接上的那一帧，结束时补上它从 `end` 行起的部分（底部不随滚动变化的行也在里面）
    last: Vec<u8>,
    last_rows: Vec<Row>,
    /// `last` 的横向边缘与分段轮廓（近似比对用）：`last` 换了才重算，没接上的帧接连到来时不必每帧都算
    last_edges: OnceCell<(Vec<i16>, Vec<[u32; SEGS]>)>,
    out: Vec<u8>,
    out_rows: Vec<Row>,
    /// `out` 的最后一行是 `last` 的第 `end - 1` 行
    end: usize,
    max_rows: usize,
    /// 到过上限：之后一律报 `Full`
    full: bool,
    /// 最近一次定位到的帧，第 0 行在长图里的行号
    pos: usize,
    /// 最近一次变了的帧定位到了（见 `located`）
    located: bool,
}

impl Stitch {
    /// 第一帧作为结果的开头。`skip_right`：比对时忽略右侧的像素数（滚动条）；`guard`：每帧底部暂不接的行数，
    /// 最多帧高的 1/4。
    pub fn new(w: usize, h: usize, first: &[u8], skip_right: usize, guard: usize) -> Self {
        assert_eq!(first.len(), w * h * 4, "帧尺寸不符");
        let cmp_w = w.saturating_sub(skip_right).max(w.min(1));
        let guard = guard.min(h / 4);
        let end = h - guard;
        let r = rows(first, w, 0, cmp_w);
        Self {
            w,
            h,
            from: 0,
            cmp_w,
            guard,
            out: first[..end * w * 4].to_vec(),
            out_rows: r[..end].to_vec(),
            prev: r.clone(),
            prev_px: first.to_vec(),
            fresh: true,
            last: first.to_vec(),
            last_rows: r,
            last_edges: OnceCell::new(),
            end,
            max_rows: (MAX_PIXELS / w.max(1)).min(MAX_ROWS).max(h),
            full: false,
            pos: 0,
            located: true,
        }
    }

    /// 最近一次定位到的帧，第 0 行在长图里的行号（Added 与“定位到但没有新内容”的 Same 都更新；Lost、没动不更新）。
    /// 自动滚动据此量出一步实际滚了多少（M23 规则 13）
    pub fn position(&self) -> usize {
        self.pos
    }

    /// 最近一次与上一帧不同的帧定位到了没有（Added、定位到已拼好部分的 Same、Full 为真，Lost 为假；
    /// 与上一帧一样或只有零星几行变化的帧不改）。`position` 只在为真时是当前画面的位置（M23 规则 13）
    pub fn located(&self) -> bool {
        self.located
    }

    /// 结果当前的行数（含结束时才补上的最后一帧底部）
    pub fn height(&self) -> usize {
        self.out_rows.len() + self.h - self.end
    }

    /// 接上一帧；接上时这一帧留作 `last`，不再拷贝。
    pub fn push(&mut self, cur: Vec<u8>) -> Step {
        self.push_near(cur, None)
    }

    /// 同 `push`，另给预期：这一帧第 0 行大约在长图第 `near` 行（自动滚动发出的步长，M23 规则 13）。先在预期附近找
    /// （精确与近似比对都只看 `near` ± `tol` 行，tol = max(4, 选区高度 / 20)），找不到再按全范围规则找。
    /// 附近找时判定规则不变（精确比对要明显胜出，近似比对要只有一个像样的位置），只是范围外“像”的位置不参与比较。
    pub fn push_near(&mut self, cur: Vec<u8>, near: Option<usize>) -> Step {
        assert_eq!(cur.len(), self.w * self.h * 4, "帧尺寸不符");
        if self.full {
            return Step::Full;
        }
        let b = rows(&cur, self.w, self.from, self.cmp_w);
        // 还没接上过新内容时，和第一帧只差一点颜色的同一画面换掉第一帧：遮罩还在淡出时截到的第一帧颜色都差一点，
        // 之后每一帧都和它对不上（M23 规则 13）。滚动过的画面总有整行和第一帧某一行完全相同，淡出的画面一行都没有
        if self.fresh
            && cur != self.last
            && cur.iter().zip(&self.last).all(|(x, y)| x.abs_diff(*y) <= 4)
        {
            let seen: std::collections::HashSet<u64> = self
                .last_rows
                .iter()
                .filter(|r| !r.plain)
                .map(|r| r.hash)
                .collect();
            if !b.iter().any(|r| !r.plain && seen.contains(&r.hash)) {
                let (from, cmp_w, max_rows) = (self.from, self.cmp_w, self.max_rows);
                *self = Self::new(self.w, self.h, &cur, self.w - cmp_w, self.guard);
                (self.from, self.cmp_w, self.max_rows) = (from, cmp_w, max_rows);
                self.rehash();
                return Step::Same;
            }
        }
        let older_px = std::mem::replace(&mut self.prev_px, cur.clone());
        let h = self.h;
        let same = |x: &Row, y: &Row| x.hash == y.hash;
        if self.prev.iter().zip(&b).all(|(x, y)| same(x, y)) {
            return Step::Same;
        }
        // 不随滚动变化的顶部、底部；中间至少留一行
        let top = self
            .prev
            .iter()
            .zip(&b)
            .take_while(|(x, y)| same(x, y))
            .count()
            .min(h - 1);
        let bottom = self
            .prev
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take_while(|(x, y)| same(x, y))
            .count()
            .min(h - top - 1);
        let older = std::mem::replace(&mut self.prev, b.clone());
        let (lo, hi) = (top, h - bottom);
        // 只有零星几行变了（光标闪烁、悬停高亮）：没有滚动
        if hi - lo <= h / 20 {
            return Step::Same;
        }
        let row = self.w * 4;
        // 不动的底部比暂不接的行高（聊天输入框、状态栏）：已接进结果的那几行其实是底栏，退回去，结束时随最后一帧补上
        if self.end > hi {
            let n = (self.end - hi).min(self.out_rows.len());
            self.out_rows.truncate(self.out_rows.len() - n);
            self.out.truncate(self.out.len() - n * row);
            self.end -= n;
        }
        // 已拼好的长图：已接的行，加上上次接上那帧里还没接的行（到不动的底部为止）
        let done = self.out_rows.len();
        let pend = &self.last_rows[self.end..hi.max(self.end)];
        let len = done + pend.len();
        let at = |i: usize| {
            if i < done {
                self.out_rows[i]
            } else {
                pend[i - done]
            }
        };
        // 这一帧第 lo 行落在长图第 p 行
        let window = SEARCH_SCREENS * h;
        let end = self.end;
        let exact = |ps| locate(len, at, &b[lo..hi], window, ps);
        // 整张长图（滚回了 4 屏以外）：判定规则不变，最后 4 屏里的位置照样参与比较。最后 4 屏里分不清时，只有 4 屏以外
        // 某个位置至少是其余所有位置的 2 倍才接；4 屏以外的位置离末尾超过一屏，只会是没有新内容（Same），只更新位置，
        // 不会把内容接错
        let whole = |ps| {
            if len > window {
                locate(len, at, &b[lo..hi], len, ps)
            } else {
                None
            }
        };
        // 这一帧第 lo 行是上次接上那帧的第 lo + d 行，那一行在长图第 done - end + lo + d 行
        let approx = |ds| {
            self.follow(&cur, lo, hi, ds)
                .and_then(|d| (done + lo + d).checked_sub(end))
        };
        // 预期附近：p 在 near + lo ± tol；d 在 near + end - done ± tol。范围有一部分落在能核对的范围外（含负数）时
        // 不用预期：被截掉的那部分里可能就是真实位置，剩下的范围里“像”的位置会不经比较就胜出
        let tol = (h / 20).max(4);
        let around = |c: usize| Some(c.checked_sub(tol)?..=c + tol);
        let near_p = near.and_then(|n| around(n + lo));
        let near_d = near.and_then(|n| around((n + end).checked_sub(done)?));
        // 先精确（预期附近、最后 4 屏），再近似（预期附近、全范围），最后精确比对整张长图（预期附近、不限）：预期偏得远时，
        // 全范围的精确比对比附近的近似比对可靠。整张长图放在最后：只能近似接上的内容（背景图不动的终端）每帧都会走到
        // 近似比对，不必先白扫一遍整张长图；滚回很远的帧近似比对只往下找、要只有一个像样的位置，找不到才落到这里
        // 最先和上一帧比（上一帧定位到了时，M23 规则 13）：相邻两帧重叠最多。上一帧新露出的行还在暂不接的底部里时
        // 没接进长图，只和长图比的话下一帧滚得稍快就重叠不够、此后一直接不上。上一帧的位置是长图里的，
        // 算出的位置超出长图（含待接的行）就不用
        let chain = || {
            if !self.located {
                return None;
            }
            let m = hi - lo;
            let q = locate(m, |i| older[lo + i], &b[lo..hi], m, None)?;
            let p = self.pos + lo + q;
            (p <= len).then_some(p)
        };
        let found = chain()
            .or_else(|| near_p.clone().and_then(|r| exact(Some(r))))
            .or_else(|| exact(None))
            .or_else(|| near_d.and_then(|r| approx(Some(r))))
            .or_else(|| approx(None))
            .or_else(|| near_p.and_then(|r| whole(Some(r))))
            .or_else(|| whole(None));
        let Some(p) = found else {
            // 接不上时看看是不是左右两边有不随滚动的列（页面滚过顶栏后吸顶的侧栏）：有就之后不比这些列，重新接这一帧
            if self.narrow(&older_px, &cur, &older[lo..hi], &b[lo..hi]) {
                self.prev = rows(&older_px, self.w, self.from, self.cmp_w);
                self.prev_px = older_px;
                return self.push_near(cur, near);
            }
            self.located = false;
            return Step::Lost;
        };
        // 这一帧的顶部在截图起点上方（只往下拼接）：报没接上。不能把位置当成 0，之后和它比的帧都会错开这么多行
        if p < lo {
            self.located = false;
            return Step::Lost;
        }
        self.located = true;
        self.pos = p - lo;
        let to = hi.saturating_sub(self.guard).max(lo);
        // 长图的末尾是这一帧的第 lo + len - p 行；这一帧可靠的部分没超出它：没有新内容（往回滚了，或没动）
        if lo + len - p >= to {
            // 新露出的行都还在暂不接的底部里，但比上次接上的那帧往下多露出了：换这一帧补结尾，否则慢慢滚到底时
            // 最后这一段（不到暂不接的行数）会被截掉。这一帧从第 lo 行（长图第 p 行）起才是滚动的内容，上面是吸顶栏：
            // 长图第 p 行以上、已接的行以下的部分先从上次那帧接上，结尾从这一帧的第 lo 行之后接
            if p - lo + hi > len {
                let before = self.height();
                if p > done {
                    let (a, z) = (self.end, self.end + p - done);
                    self.out.extend_from_slice(&self.last[a * row..z * row]);
                    self.out_rows.extend_from_slice(&self.last_rows[a..z]);
                }
                self.end = lo + self.out_rows.len() - p;
                self.last = cur;
                self.last_rows = b;
                self.last_edges = OnceCell::new();
                self.fresh = false;
                return Step::Added(self.height() - before);
            }
            return Step::Same;
        }
        // 从长图的第 max(done, p) 行起换成这一帧的行（还没接的行以这一帧为准）
        let from = lo + done.max(p) - p;
        let grown = done.max(p) + h - from;
        if grown > self.max_rows {
            self.full = true;
            return Step::Full;
        }
        let before = self.height();
        if p > done {
            let (a, z) = (self.end, self.end + p - done);
            self.out.extend_from_slice(&self.last[a * row..z * row]);
            self.out_rows.extend_from_slice(&self.last_rows[a..z]);
        }
        self.out.extend_from_slice(&cur[from * row..to * row]);
        self.out_rows.extend_from_slice(&b[from..to]);
        self.last = cur;
        self.last_rows = b;
        self.last_edges = OnceCell::new();
        self.end = to;
        self.fresh = false;
        Step::Added(self.height().saturating_sub(before))
    }

    /// 精确比对找不到时：这一帧（不动的顶部、底部之间的 `lo..hi` 行）相对上次接上的那帧往下滚了几行。
    /// 比的是横向边缘（每个像素与左边像素的亮度差），不是颜色：文字是锐利的边，背景图平滑，不随文字滚动的背景
    /// 几乎不影响结果。先按每行分段的边缘强度粗筛出几个彼此相隔 3 行以上的位置，再逐像素（每 4 列取 1 列）算平均差；
    /// 最好的位置的差要不到次好的一半，次好的又不能好过毫不相干的位置的一半，才算数：只有一个像样的位置。
    /// 背景不动、文字滚动时，对的位置比错开的位置小得多（真实终端截屏约 0.07–0.23 倍）；内容甩出了上次那帧时
    /// 各个位置差不多（约 0.98 倍）；一行行很像时错开整行的几个位置都不错。这些都报没接上。
    /// 只往下找，往回滚时报没接上，滚回来接着拼。`around`：只在这些位移里挑位置（预期附近），“毫不相干的位置”
    /// 仍按全范围算；`around` 超出能核对的位移（重叠不够）时不找。
    fn follow(
        &self,
        cur: &[u8],
        lo: usize,
        hi: usize,
        around: Option<RangeInclusive<usize>>,
    ) -> Option<usize> {
        let m = hi - lo;
        let min = min_overlap(m);
        if around.as_ref().is_some_and(|r| *r.end() > m - min) {
            return None;
        }
        let cw = self.cmp_w - self.from;
        let (a, pa) = self.last_edges.get_or_init(|| {
            let e = edges(&self.last, self.w, self.from, self.cmp_w);
            let p = profile(&e, cw);
            (e, p)
        });
        let b = edges(cur, self.w, self.from, self.cmp_w);
        let pb = profile(&b, cw);
        let mut rough: Vec<(u64, usize)> = (0..=m - min)
            .map(|d| {
                let n = m - d;
                let s: u64 = (lo..lo + n)
                    .map(|r| {
                        pa[r + d]
                            .iter()
                            .zip(&pb[r])
                            .map(|(x, y)| u64::from(x.abs_diff(*y)))
                            .sum::<u64>()
                    })
                    .sum();
                (s / n as u64, d)
            })
            .collect();
        rough.sort_unstable();
        // 两帧第 r 行对第 r + d 行的平均边缘差，每 4 列取 1 列
        let diff = |d: usize| {
            let (mut s, mut k) = (0u64, 0u64);
            for r in lo..hi - d {
                let (x, y) = (&a[(r + d) * cw..][..cw], &b[r * cw..][..cw]);
                for (p, q) in x.iter().zip(y).step_by(4) {
                    s += u64::from(p.abs_diff(*q));
                    k += 1;
                }
            }
            s as f64 / k.max(1) as f64
        };
        // 粗筛排在正中的位置：当作“错开、毫不相干”的典型差别
        let typical = diff(rough[rough.len() / 2].1);
        let mut picks: Vec<usize> = Vec::new();
        if let Some(r) = &around {
            // 预期附近：每个位移都逐像素核对。范围窄，按粗筛隔 3 行挑会把近处“像”的位置挡掉、不参与比较
            // （不随滚动的背景每隔几行就一样好），那就分不出是不是只有一个像样的位置了
            // ponytail: 范围内逐个核对，约 选区高度 / 10 次 diff；嫌慢时改成粗筛取前若干个、不按间隔挡
            picks.extend(r.clone());
        } else {
            for &(_, d) in &rough {
                if picks.iter().all(|q| q.abs_diff(d) > 3) {
                    picks.push(d);
                    if picks.len() == PICKS {
                        break;
                    }
                }
            }
        }
        let mut fine: Vec<(f64, usize)> = picks.into_iter().map(|d| (diff(d), d)).collect();
        fine.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (best, d) = *fine.first()?;
        // 次好的：离最好的 3 行以外的位置里最好的（不给预期时挑出的位置彼此就隔 3 行以上，即第二个）
        let second = fine.iter().find(|x| x.1.abs_diff(d) > 3)?.0;
        // 次好的也几乎没差别：整片空白，分不出位置。次好的明显好过毫不相干的位置：有不止一个像样的位置
        // （一行行很像的内容错开整行），分不清
        (second >= 1.0 && best * 2.0 < second && second * 2.0 >= typical).then_some(d)
    }

    /// 上一帧 `a` 到这一帧 `b`：左右两边几乎每行都没变的列（吸顶的侧栏、不动的边框）以后不再比，iShot 也这样做。
    /// 每 8 行取 1 行，一列里至少 97% 的取样不变算不动（顶栏的阴影等零星几行会变）；再往里让出 8 列（侧栏的边线、阴影）。
    /// 剩下的列不到帧宽的 2/5 时不算（多半不是滚动，是中间弹出了东西）。只在去掉这些列后两帧能精确对上、
    /// 不去掉对不上（`ra`、`rb` 是两帧按现在的列算的行）时才缩窄：空白的边距也不随滚动变化，不能因为它缩窄。
    /// 缩窄了返回真，已接的行按新的列重算。
    fn narrow(&mut self, a: &[u8], b: &[u8], ra: &[Row], rb: &[Row]) -> bool {
        const MARGIN: usize = 8;
        let (w, from, to) = (self.w, self.from, self.cmp_w);
        let still = |c: usize| {
            let (mut n, mut eq) = (0, 0);
            for r in (0..self.h).step_by(8) {
                let i = (r * w + c) * 4;
                n += 1;
                eq += usize::from(a[i..i + 4] == b[i..i + 4]);
            }
            eq * 100 >= n * 97
        };
        let left = (from..to).take_while(|&c| still(c)).count();
        let right = (from + left..to).rev().take_while(|&c| still(c)).count();
        let nf = if left > 0 { from + left + MARGIN } else { from };
        let nt = if right > 0 {
            (to - right).saturating_sub(MARGIN)
        } else {
            to
        };
        if (nf, nt) == (from, to) || nt <= nf || (nt - nf) * 5 < w * 2 {
            return false;
        }
        if locate(ra.len(), |i| ra[i], rb, ra.len(), None).is_some() {
            return false;
        }
        let (na, nb) = (rows(a, w, nf, nt), rows(b, w, nf, nt));
        if locate(self.h, |i| na[i], &nb, self.h, None).is_none() {
            return false;
        }
        self.from = nf;
        self.cmp_w = nt;
        self.rehash();
        true
    }

    /// 比对的列变了：已接的行、上次接上的那帧按新的列重算哈希与边缘
    fn rehash(&mut self) {
        let (w, from, to) = (self.w, self.from, self.cmp_w);
        self.out_rows = rows(&self.out, w, from, to);
        self.last_rows = rows(&self.last, w, from, to);
        self.prev = rows(&self.prev_px, w, from, to);
        self.last_edges = OnceCell::new();
    }

    /// 长截图期间旁边的预览（M23 规则 13）：把拼好的图缩到宽 `pw`，只取最下面最多 `max_ph` 行（最新接上的部分，
    /// 用户据此看接缝对不对）。每个输出像素取源区域里 2 × 2 个采样点的平均，只碰输出大小的像素，几毫秒。
    /// 返回宽、高、RGBA。
    pub fn preview(&self, pw: usize, max_ph: usize) -> (usize, usize, Vec<u8>) {
        let row = self.w * 4;
        let done = self.out_rows.len();
        let total = self.height();
        let pw = pw.clamp(1, self.w);
        let k = self.w as f64 / pw as f64;
        let ph = ((total as f64 / k).round() as usize).clamp(1, max_ph.max(1));
        // 预览第 0 行对应源图这一行
        let y0 = total as f64 - ph as f64 * k;
        let src = |y: usize| -> &[u8] {
            if y < done {
                &self.out[y * row..(y + 1) * row]
            } else {
                let y = self.end + y - done;
                &self.last[y * row..(y + 1) * row]
            }
        };
        let mut px = Vec::with_capacity(pw * ph * 4);
        for oy in 0..ph {
            let ys = [0.25, 0.75].map(|d| ((y0 + (oy as f64 + d) * k) as usize).min(total - 1));
            for ox in 0..pw {
                let xs = [0.25, 0.75].map(|d| (((ox as f64 + d) * k) as usize).min(self.w - 1));
                let mut sum = [0u32; 4];
                for y in ys {
                    let r = src(y);
                    for x in xs {
                        for (c, v) in sum.iter_mut().zip(&r[x * 4..x * 4 + 4]) {
                            *c += u32::from(*v);
                        }
                    }
                }
                px.extend(sum.map(|c| (c / 4) as u8));
            }
        }
        (pw, ph, px)
    }

    /// 拼好的图：宽、高、RGBA。
    pub fn finish(mut self) -> (usize, usize, Vec<u8>) {
        let row = self.w * 4;
        self.out.extend_from_slice(&self.last[self.end * row..]);
        (self.w, self.out.len() / row, self.out)
    }
}

fn rows(px: &[u8], w: usize, from: usize, to: usize) -> Vec<Row> {
    px.chunks_exact(w * 4)
        .map(|r| {
            let r = &r[from * 4..to * 4];
            let mut s = DefaultHasher::new();
            r.hash(&mut s);
            let px = r.as_chunks::<4>().0;
            Row {
                hash: s.finish(),
                plain: px.windows(2).all(|p| p[0] == p[1]),
            }
        })
        .collect()
}

/// 每个像素与左边像素的亮度差（每行比对宽度内，第 0 列为 0），行紧密排列
fn edges(px: &[u8], w: usize, from: usize, to: usize) -> Vec<i16> {
    let mut e = Vec::with_capacity(px.len() / 4 / w * (to - from));
    for r in px.chunks_exact(w * 4) {
        let mut left = None;
        for c in r[from * 4..to * 4].as_chunks::<4>().0 {
            let l = i16::from(c[0]) + 2 * i16::from(c[1]) + i16::from(c[2]);
            e.push(left.map_or(0, |x| l - x));
            left = Some(l);
        }
    }
    e
}

/// 每行分成 `SEGS` 段，各段的边缘强度和
fn profile(e: &[i16], cmp_w: usize) -> Vec<[u32; SEGS]> {
    e.chunks_exact(cmp_w)
        .map(|r| {
            let mut p = [0u32; SEGS];
            for (x, v) in r.iter().enumerate() {
                p[x * SEGS / cmp_w] += u32::from(v.unsigned_abs());
            }
            p
        })
        .collect()
}

/// 在长图（共 `len` 行，`at(i)` 取第 i 行）最后 `window` 行（整张长图时为 `len`）里找 `band` 的位置：`band[0]` 对应长图第几行。
/// 重叠至少 1/10（不少于 8 行，见 `exact_overlap`），对不上的行不超过重叠的 1/4（帧边上的圆角、渐隐、悬停高亮都会对不上），
/// 至少 4 行非空白行对上；取对上的非空白行最多的位置，一样多取靠后的（离当前滚动位置最近）。
/// 还要明显胜出：对上的非空白行至少是离它 3 行以外的次好位置的 2 倍。一行行很像的内容（代码、表格、
/// 每行只差几个字的列表）错开整行也能对上不少行，重叠又少时分不清，宁可报没接上，不能接错。
/// `around`：只在这些位置里找（预期附近），规则不变；`around` 有一部分超出能找的范围时不找。
/// ponytail: 逐位置比对，每个位置对不上超过 1/4 就停，最坏约 窗口行数 × 帧高 / 4 次比较（整张长图 32000 行时约千万次）；
/// 不够快时先按非空白行的哈希找候选位置。
fn locate(
    len: usize,
    at: impl Fn(usize) -> Row,
    band: &[Row],
    window: usize,
    around: Option<RangeInclusive<usize>>,
) -> Option<usize> {
    let m = band.len();
    let min = exact_overlap(m);
    let (mut a, mut z) = (len.saturating_sub(window), len.saturating_sub(min));
    if let Some(r) = around {
        if *r.start() < a || *r.end() > z {
            return None;
        }
        (a, z) = (*r.start(), *r.end());
    }
    let mut ok = Vec::new();
    for p in a..=z {
        let overlap = m.min(len - p);
        let limit = overlap / 4;
        let (mut miss, mut hits) = (0, 0);
        for (k, y) in band[..overlap].iter().enumerate() {
            let x = at(p + k);
            if x.hash != y.hash {
                miss += 1;
                if miss > limit {
                    break;
                }
            } else if !x.plain {
                hits += 1;
            }
        }
        if miss <= limit && hits >= 4 {
            ok.push((p, hits));
        }
    }
    let &(p, best) = ok.iter().max_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)))?;
    let far = ok
        .iter()
        .filter(|(q, _)| q.abs_diff(p) > 3)
        .map(|s| s.1)
        .max()
        .unwrap_or(0);
    (best >= 2 * far).then_some(p)
}

/// 按行哈希精确比对时要求的最少重叠行数：帧的 1/10，不少于 8 行。精确比对每行都要完全相同，还要明显胜出，
/// 重叠少也不会接错；近似比对不行（重叠少时毫不相干的位置也会“像”），仍按 `min_overlap`
fn exact_overlap(m: usize) -> usize {
    (m / 10).max(8).min(m)
}

/// 近似比对要求的最少重叠行数：帧（去掉不动的顶部、底部）的 1/5，不少于 8 行
fn min_overlap(m: usize) -> usize {
    (m / 5).max(8).min(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 6;

    /// 一张“长页面”：第 i 行每个像素都由 i 编码出颜色，每行都不同，也不是纯色
    fn page(n: usize) -> Vec<[u8; 4]> {
        (0..n)
            .map(|i| [(i % 251) as u8, (i / 251) as u8, 7, 255])
            .collect()
    }

    /// 从页面第 `y` 行起截 `h` 行：`header`、`footer` 行固定为纯色（吸顶、吸底），滚动条在最右一列，
    /// 最下面 `corner` 行最左一个像素是窗口圆角外的黑色
    fn shot(
        p: &[[u8; 4]],
        y: usize,
        h: usize,
        header: usize,
        footer: usize,
        corner: usize,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        for r in 0..h {
            for x in 0..W {
                let px = if x == 0 && r >= h - corner {
                    [0, 0, 0, 255]
                } else if r < header {
                    [200, 0, 0, 255]
                } else if r >= h - footer {
                    [0, 200, 0, 255]
                } else if x == W - 1 {
                    [y as u8, 0, 0, 255]
                } else {
                    let mut c = p[y + r];
                    c[2] = x as u8;
                    c
                };
                out.extend_from_slice(&px);
            }
        }
        out
    }

    /// 去掉滚动条那一列（来自不同的帧）再比
    fn strip(v: &[u8]) -> Vec<u8> {
        v.as_chunks::<{ W * 4 }>()
            .0
            .iter()
            .flat_map(|r| r[..(W - 1) * 4].to_vec())
            .collect()
    }

    #[test]
    fn stitches_scrolling_page_with_sticky_header_footer() {
        let p = page(400);
        let (h, hd, ft) = (40, 5, 3);
        let f = |y| shot(&p, y, h, hd, ft, 0);
        let mut s = Stitch::new(W, h, &f(0), 1, 4);
        assert_eq!(s.push(f(0)), Step::Same);
        assert_eq!(s.push(f(7)), Step::Added(7));
        assert_eq!(s.push(f(30)), Step::Added(23));
        // 往回滚到已拼好的部分：没有新内容；再往下滚接着拼
        assert_eq!(s.push(f(10)), Step::Same);
        assert_eq!(s.push(f(50)), Step::Added(20));
        assert_eq!(s.height(), h + 50);
        let (w, rows, px) = s.finish();
        assert_eq!((w, rows), (W, h + 50));
        // 等于一张高 h + 50 的窗口一次截下：顶栏、页面第 hd..50 + h - ft 行、底栏
        assert_eq!(strip(&px), strip(&shot(&p, 0, h + 50, hd, ft, 0)));
    }

    #[test]
    fn footer_taller_than_guard() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 8, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 4);
        assert_eq!(s.push(f(7)), Step::Added(7));
        assert_eq!(s.push(f(20)), Step::Added(13));
        let (_, rows, px) = s.finish();
        assert_eq!(rows, 60);
        assert_eq!(strip(&px), strip(&shot(&p, 0, 60, 0, 8, 0)));
    }

    #[test]
    fn window_corners_stay_only_at_the_bottom() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 3);
        let mut s = Stitch::new(W, 40, &f(0), 1, 4);
        assert_eq!(s.push(f(12)), Step::Added(12));
        assert_eq!(s.push(f(31)), Step::Added(19));
        let (_, rows, px) = s.finish();
        assert_eq!(rows, 71);
        assert_eq!(strip(&px), strip(&shot(&p, 0, 71, 0, 0, 3)));
    }

    #[test]
    fn preview_shows_the_newest_rows() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 4);
        assert_eq!(s.push(f(30)), Step::Added(30));
        // 原尺寸、最多 10 行：是长图最下面 10 行（含最后一帧暂不接的底部）
        let (w, h, px) = s.preview(W, 10);
        assert_eq!((w, h), (W, 10));
        assert_eq!(strip(&px), strip(&shot(&p, 60, 10, 0, 0, 0)));
        // 缩小一半：高度跟着减半，不超过上限
        let (w, h, _) = s.preview(W / 2, 1000);
        assert_eq!((w, h), (W / 2, 35));
    }

    /// 上一帧定位到了、但新露出的行都在暂不接的底部里（没接进长图）：下一帧和它重叠够就接上，
    /// 不必和更早接上的那帧重叠（以前要和长图重叠 1/5，这里只重叠 8 行）
    #[test]
    fn joins_against_the_previous_frame_even_if_it_was_not_added() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 10);
        assert_eq!(s.push(f(8)), Step::Added(8));
        assert_eq!(s.push(f(40)), Step::Added(32));
        let (_, rows, px) = s.finish();
        assert_eq!(strip(&px), strip(&shot(&p, 0, rows, 0, 0, 0)));
        assert_eq!(rows, 80);
    }

    /// 慢慢滚到底：每步都不超过暂不接的行数，最后一帧仍完整出现在结尾（以前最后这一段会被截掉）
    #[test]
    fn slow_scroll_keeps_the_last_frame_whole() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 10);
        for y in [4, 9, 15, 22] {
            assert!(matches!(s.push(f(y)), Step::Added(_)), "y = {y}");
        }
        assert_eq!(s.height(), 62);
        let (_, rows, px) = s.finish();
        assert_eq!(rows, 62);
        assert_eq!(strip(&px), strip(&shot(&p, 0, 62, 0, 0, 0)));
    }

    /// 带吸顶栏慢慢滚：换帧补结尾时从吸顶栏下面接，吸顶栏不会被夹进长图中间
    #[test]
    fn slow_scroll_with_a_sticky_header_keeps_it_on_top_only() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 5, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 10);
        for y in [3, 6, 30, 33, 36, 60] {
            assert!(matches!(s.push(f(y)), Step::Added(_)), "y = {y}");
        }
        let (_, rows, px) = s.finish();
        assert_eq!(strip(&px), strip(&shot(&p, 0, rows, 5, 0, 0)));
    }

    /// 滚到截图起点上方（带吸顶栏时能部分对上）：报没接上，位置不能当成 0，否则之后和它比的帧全都错开
    #[test]
    fn above_the_start_is_lost_and_does_not_shift_later_frames() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 5, 0, 0);
        let mut s = Stitch::new(W, 40, &f(20), 1, 0);
        assert_eq!(s.push(f(30)), Step::Added(10));
        assert_eq!(s.push(f(15)), Step::Lost);
        assert_eq!(s.push(f(28)), Step::Same);
        assert_eq!(s.position(), 8);
        assert_eq!(s.push(f(31)), Step::Added(1));
        let (_, rows, px) = s.finish();
        let mut want = shot(&p, 15, rows + 5, 5, 0, 0);
        want.drain(5 * W * 4..10 * W * 4);
        assert_eq!(strip(&px), strip(&want));
    }

    /// 页面滚过顶栏后吸顶的侧栏：左边几列不随滚动，整行永远对不上；找出这些列不比，照样接上
    #[test]
    fn a_fixed_sidebar_is_left_out_of_the_comparison() {
        const SW: usize = 40;
        let p = page(400);
        let f = |y: usize| -> Vec<u8> {
            let mut out = Vec::new();
            for r in 0..60 {
                for x in 0..SW {
                    let px = if x < 10 {
                        [r as u8, 99, x as u8, 255]
                    } else {
                        let mut c = p[y + r];
                        c[2] = x as u8;
                        c
                    };
                    out.extend_from_slice(&px);
                }
            }
            out
        };
        let mut s = Stitch::new(SW, 60, &f(0), 0, 0);
        assert_eq!(s.push(f(12)), Step::Added(12));
        assert_eq!(s.push(f(30)), Step::Added(18));
        let (_, rows, px) = s.finish();
        assert_eq!(rows, 90);
        // 滚动的列与一次截下 90 行一样
        let right = |v: &[u8]| -> Vec<u8> {
            v.as_chunks::<{ SW * 4 }>()
                .0
                .iter()
                .flat_map(|r| r[18 * 4..].to_vec())
                .collect()
        };
        let mut want = Vec::new();
        for row in &p[..90] {
            for x in 18..SW {
                let mut c = *row;
                c[2] = x as u8;
                want.extend_from_slice(&c);
            }
        }
        assert_eq!(right(&px), want);
    }

    /// 第一帧截到的是还在淡出的遮罩（同一画面、颜色差一点）：之后的帧都和它对不上。还没接上新内容时换掉它
    #[test]
    fn a_first_frame_still_fading_is_replaced() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let dim: Vec<u8> = f(0).iter().map(|v| v.saturating_sub(2)).collect();
        let mut s = Stitch::new(W, 40, &dim, 1, 0);
        assert_eq!(s.push(f(0)), Step::Same);
        assert_eq!(s.push(f(10)), Step::Added(10));
        let (_, rows, px) = s.finish();
        assert_eq!(strip(&px), strip(&shot(&p, 0, rows, 0, 0, 0)));
    }

    /// 精确比对重叠 1/10 就够（每行都要完全相同、还要明显胜出）
    #[test]
    fn exact_rows_join_with_a_tenth_overlap() {
        let p = page(400);
        let f = |y| shot(&p, y, 100, 0, 0, 0);
        let mut s = Stitch::new(W, 100, &f(0), 1, 0);
        assert_eq!(s.push(f(88)), Step::Added(88));
        assert_eq!(s.push(f(200)), Step::Lost, "重叠不到 1/10");
        let (_, rows, px) = s.finish();
        assert_eq!(strip(&px), strip(&shot(&p, 0, rows, 0, 0, 0)));
    }

    #[test]
    fn jump_beyond_one_screen_is_lost_until_scrolled_back() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 4);
        assert_eq!(s.push(f(20)), Step::Added(20));
        assert_eq!(s.push(f(100)), Step::Lost);
        assert_eq!(s.push(f(140)), Step::Lost);
        assert_eq!(s.height(), 60);
        // 滚回到和已拼好的部分有重叠的任何位置（这里比上次接上的还靠上）都能接着拼
        assert_eq!(s.push(f(5)), Step::Same);
        assert_eq!(s.push(f(45)), Step::Added(25));
        let (_, rows, px) = s.finish();
        assert_eq!(rows, 85);
        assert_eq!(strip(&px), strip(&shot(&p, 0, 85, 0, 0, 0)));
    }

    /// 拼出远超 4 屏后滚回开头：最后 4 屏里找不到，在整张长图里找到；之后往下滚照常接上，直到长出新内容
    #[test]
    fn returns_to_the_very_start_after_a_long_stitch() {
        let p = page(1000);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 4);
        for y in (30..=600).step_by(30) {
            assert_eq!(s.push(f(y)), Step::Added(30), "y = {y}");
        }
        let height = s.height();
        assert!(height > 10 * 40);
        assert_eq!(s.push(f(0)), Step::Same);
        assert_eq!(s.position(), 0);
        assert!(s.located());
        for y in (30..=600).step_by(30) {
            assert_eq!(s.push(f(y)), Step::Same, "y = {y}");
            assert_eq!(s.position(), y);
        }
        assert_eq!(s.push(f(630)), Step::Added(30));
        assert_eq!(s.height(), height + 30);
        let (_, rows, px) = s.finish();
        assert_eq!(strip(&px), strip(&shot(&p, 0, rows, 0, 0, 0)));
    }

    #[test]
    fn few_changed_rows_are_not_a_scroll() {
        let blank = vec![255u8; W * 40 * 4];
        let mut other = blank.clone();
        other[..4].copy_from_slice(&[0, 0, 0, 255]);
        let mut s = Stitch::new(W, 40, &blank, 0, 0);
        assert_eq!(s.push(other), Step::Same, "只有一行变化不算滚动");
    }

    #[test]
    fn stops_at_max_rows() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 0);
        s.max_rows = 50;
        assert_eq!(s.push(f(8)), Step::Added(8));
        assert_eq!(s.push(f(11)), Step::Full);
        // 到上限后接着滚过一屏也仍是 Full，不变成对不上
        assert_eq!(s.push(f(200)), Step::Full);
        assert_eq!(s.finish().1, 48);
    }

    /// 模拟别的设备：宽 64，内容在竖直方向平滑（像文字笔画），帧从小数像素位置 `y` 起线性插值（Windows 125% / 150%
    /// 缩放下一个逻辑像素的滚动是小数个物理像素），每个像素再加上 ±`noise` 的抖动（广色域、HDR 换算与抖色）。
    struct Dev {
        rows: Vec<[f32; 64]>,
    }

    impl Dev {
        fn new(n: usize, seed: u32) -> Self {
            let mut x = seed;
            let mut rnd = move || {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 8) as f32 / (1 << 24) as f32
            };
            let raw: Vec<[f32; 64]> = (0..n + 8)
                .map(|_| std::array::from_fn(|_| rnd() * 255.0))
                .collect();
            // 竖直方向 5 行平均
            let rows = (0..n)
                .map(|i| std::array::from_fn(|c| (0..5).map(|k| raw[i + k][c]).sum::<f32>() / 5.0))
                .collect();
            Self { rows }
        }

        fn shot(&self, y: f32, h: usize, noise: u8, seed: u32) -> Vec<u8> {
            let mut x = seed;
            let mut out = Vec::with_capacity(64 * h * 4);
            for r in 0..h {
                let f = y + r as f32;
                let (i, t) = (f.floor() as usize, f.fract());
                for c in 0..64 {
                    let v = self.rows[i][c] * (1.0 - t) + self.rows[i + 1][c] * t;
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let j = if noise == 0 {
                        0.0
                    } else {
                        (x >> 24) as f32 % (2.0 * f32::from(noise) + 1.0) - f32::from(noise)
                    };
                    let v = (v + j).clamp(0.0, 255.0) as u8;
                    out.extend_from_slice(&[v, v, v, 255]);
                }
            }
            out
        }
    }

    /// 小数像素滚动、每帧带噪点时精确比对接不上，近似比对按最近的整行接上
    #[test]
    fn fractional_or_noisy_frames_join_at_the_nearest_row() {
        let d = Dev::new(600, 7);
        let mut s = Stitch::new(64, 60, &d.shot(0.0, 60, 0, 1), 0, 4);
        for (i, y) in [13.5, 37.25, 61.75].into_iter().enumerate() {
            assert!(
                matches!(s.push(d.shot(y, 60, 0, 2)), Step::Added(_)),
                "y = {y}"
            );
            // 每次只能接到相邻的整行上（差不到 1 行），相对上次那帧，会累积
            assert!(
                (s.height() as f32 - 60.0 - y).abs() <= (i + 1) as f32,
                "y = {y}"
            );
        }
        let mut s = Stitch::new(64, 60, &d.shot(0.0, 60, 2, 1), 0, 4);
        assert_eq!(s.push(d.shot(10.0, 60, 2, 10)), Step::Added(10));
        assert_eq!(s.push(d.shot(30.0, 60, 2, 11)), Step::Added(20));
        assert_eq!(s.height(), 90);
    }

    /// 背景图不随文字滚动（终端的背景图、半透明窗口）：没有一行完全相同，近似比对接上；甩出上次那帧时报没接上
    #[test]
    fn text_over_a_fixed_background() {
        let (text, bg) = (Dev::new(600, 5), Dev::new(70, 6).shot(0.0, 60, 0, 1));
        let shot = |y: f32| -> Vec<u8> {
            let t = text.shot(y, 60, 0, 1);
            t.iter()
                .zip(&bg)
                .map(|(a, b)| ((u16::from(*a) * 3 + u16::from(*b)) / 4) as u8)
                .collect()
        };
        let mut s = Stitch::new(64, 60, &shot(0.0), 0, 4);
        assert_eq!(s.push(shot(15.0)), Step::Added(15));
        assert_eq!(s.push(shot(33.0)), Step::Added(18));
        assert_eq!(s.push(shot(200.0)), Step::Lost);
        assert_eq!(s.push(shot(50.0)), Step::Added(17));
        assert_eq!(s.height(), 110);
    }

    #[test]
    fn unrelated_content_is_lost_not_misjoined() {
        let (a, b) = (Dev::new(600, 3), Dev::new(600, 4));
        let mut s = Stitch::new(64, 60, &a.shot(0.0, 60, 2, 1), 0, 4);
        assert_eq!(s.push(b.shot(20.0, 60, 2, 2)), Step::Lost);
        assert_eq!(s.height(), 60);
    }

    /// 一行行几乎一样的内容：每行 8 像素高，只有最左两列编码行号，其余是同一行“文字”；宽 64、高 60
    fn lines_shot(y: usize, noise: bool) -> Vec<u8> {
        let glyph: [u8; 8] = [0, 200, 60, 200, 120, 30, 200, 0];
        let mut out = Vec::new();
        for r in 0..60 {
            let (line, k) = ((y + r) / 8, (y + r) % 8);
            for c in 0..64u8 {
                let v = if c < 2 {
                    (line * 37 % 251) as u8
                } else {
                    glyph[k].wrapping_add(c % 3)
                };
                let v = if noise {
                    v.saturating_add(((r + usize::from(c)) % 3) as u8)
                } else {
                    v
                };
                out.extend_from_slice(&[v, v, v, 255]);
            }
        }
        out
    }

    /// 每行完全一样（`lines_shot` 去掉最左两列的行号），每 8 行一个周期；宽 64、高 `h`
    fn same_lines(y: usize, h: usize) -> Vec<u8> {
        let glyph: [u8; 8] = [0, 200, 60, 200, 120, 30, 200, 0];
        let mut out = Vec::new();
        for r in 0..h {
            for c in 0..64u8 {
                let v = if c < 2 {
                    0
                } else {
                    glyph[(y + r) % 8].wrapping_add(c % 3)
                };
                out.extend_from_slice(&[v, v, v, 255]);
            }
        }
        out
    }

    /// 甩过已拼好的部分时不能错开整行接上，滚回来后正常接
    #[test]
    fn repetitive_lines_never_misjoin() {
        let shot = lines_shot;
        let mut s = Stitch::new(64, 60, &shot(0, false), 0, 4);
        assert_eq!(s.push(shot(20, false)), Step::Added(20));
        for y in [90, 130, 170] {
            assert_eq!(
                s.push(shot(y, false)),
                Step::Lost,
                "y = {y} 已超出拼好的部分"
            );
        }
        assert_eq!(s.height(), 80);
        assert_eq!(s.push(shot(40, false)), Step::Added(20));
        // 带噪点：一帧也接不上（已知限制），但不接错
        let mut s = Stitch::new(64, 60, &shot(0, true), 0, 4);
        for y in [20, 90, 130, 40] {
            assert_eq!(s.push(shot(y, true)), Step::Lost, "噪点下 y = {y}");
        }
    }

    /// 整张长图里找（拼出超过 4 屏后）也不能把一行行完全一样的内容错开接上：滚回很远、甩过末尾几行都不接进内容
    #[test]
    fn whole_image_search_never_misjoins_repetitive_lines() {
        let f = |y| same_lines(y, 60);
        // 给预期一步步拼到 6 屏多：每步 44 行（不是周期 8 的整数倍，画面每步都变）
        let mut s = Stitch::new(64, 60, &f(0), 0, 4);
        for k in 1..=6 {
            assert_eq!(
                s.push_near(f(44 * k), Some(44 * k)),
                Step::Added(44),
                "k = {k}"
            );
        }
        let height = s.height();
        assert!(height > 4 * 60);
        // (a) 滚回很远：错开一个周期的位置都一样好，分不清，报没接上
        assert_eq!(s.push(f(4)), Step::Lost);
        // 给了预期（远在最后 4 屏以外；换一个相位，与上一帧不同）：范围内只有一个位置，定位到，没有新内容
        assert_eq!(s.push_near(f(10), Some(10)), Step::Same);
        assert_eq!(s.position(), 10);
        // (b) 甩过末尾几行（与已拼好的部分没有重叠，预期范围超出能核对的部分不用）：报没接上，不接进内容
        let past = height + 4;
        assert_eq!(s.push(f(past)), Step::Lost);
        // 与上一帧相同的帧不比对，换一个相位
        assert_eq!(s.push_near(f(past + 2), Some(past + 2)), Step::Lost);
        assert_eq!(s.height(), height);
    }

    #[test]
    fn position_follows_located_frames() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 5, 3, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 4);
        assert_eq!(s.position(), 0);
        assert_eq!(s.push(f(7)), Step::Added(7));
        assert_eq!(s.position(), 7);
        assert_eq!(s.push(f(30)), Step::Added(23));
        assert_eq!(s.position(), 30);
        // 往回滚：没有新内容，但位置跟着回去
        assert_eq!(s.push(f(10)), Step::Same);
        assert_eq!(s.position(), 10);
        // 没接上：位置不变
        assert_eq!(s.push(f(200)), Step::Lost);
        assert_eq!(s.position(), 10);
    }

    #[test]
    fn located_tracks_the_latest_changed_frame() {
        let p = page(400);
        let f = |y| shot(&p, y, 40, 0, 0, 0);
        let mut s = Stitch::new(W, 40, &f(0), 1, 4);
        assert!(s.located(), "第一帧就是定位");
        assert_eq!(s.push(f(10)), Step::Added(10));
        assert!(s.located());
        assert_eq!(s.push(f(200)), Step::Lost);
        assert!(!s.located());
        // 和上一帧完全一样：不改
        assert_eq!(s.push(f(200)), Step::Same);
        assert!(!s.located());
        // 回到同一位置：Same 且位置没变，但已定位（自动滚动据此不把这一步报成没接上）
        assert_eq!(s.push(f(10)), Step::Same);
        assert_eq!(s.position(), 10);
        assert!(s.located());
    }

    /// 每行完全一样（去掉 `lines_shot` 最左两列的行号）：错开整行的位置都对得上、分不出明显胜者，不给预期时报没接上；
    /// 给了预期，范围内只剩一个对得上的位置，按同样的规则接上，结果与一次截下相同
    #[test]
    fn hint_disambiguates_repetitive_lines() {
        let same_lines = |y| same_lines(y, 60);
        let mut s = Stitch::new(64, 60, &same_lines(0), 0, 4);
        assert_eq!(s.push(same_lines(44)), Step::Lost);
        assert_eq!(s.height(), 60);
        let mut s = Stitch::new(64, 60, &same_lines(0), 0, 4);
        assert_eq!(s.push_near(same_lines(44), Some(44)), Step::Added(44));
        assert_eq!(s.position(), 44);
        let (_, rows, px) = s.finish();
        assert_eq!(rows, 104);
        // 等于一次截下第 0..104 行
        let whole: Vec<u8> = (0..13)
            .flat_map(|i| same_lines(i * 8)[..8 * 64 * 4].to_vec())
            .collect();
        assert_eq!(px, whole);
    }

    /// 预期指向一个“像”的位置、真实位置已超出拼好的部分：仍报没接上，不接错
    #[test]
    fn wrong_hint_never_misjoins() {
        // 预期本身对，但真实位置刚好超出能核对的范围（重叠不够）：预期附近有一部分核对不了，剩下部分里错开一个周期的
        // 位置“像”。不给预期报没接上，给了也要报没接上（高 200，tol = 10，周期 8 落在范围内）
        for y in [164, 166] {
            let mut s = Stitch::new(64, 200, &same_lines(0, 200), 0, 4);
            assert_eq!(s.push(same_lines(y, 200)), Step::Lost, "y = {y}");
            let mut s = Stitch::new(64, 200, &same_lines(0, 200), 0, 4);
            assert_eq!(
                s.push_near(same_lines(y, 200), Some(y)),
                Step::Lost,
                "y = {y}"
            );
            assert_eq!(s.height(), 200);
            assert_eq!(s.position(), 0);
        }
        // 带噪点（噪点不随内容滚动，每隔 3 行就一样好）：预期附近有好几个像样的位置，分不清，不接错
        for (y, near) in [(20, 20), (44, 44), (40, 43)] {
            let mut s = Stitch::new(64, 60, &lines_shot(0, true), 0, 4);
            assert_eq!(
                s.push_near(lines_shot(y, true), Some(near)),
                Step::Lost,
                "噪点下 y = {y}"
            );
        }
    }
}
