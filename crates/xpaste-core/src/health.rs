//! 健康管家的计时状态机（M35 规则 2–4，设计 4.1）：纯逻辑，不碰系统与 Tauri。
//! 应用层每秒调一次 `tick`，把 `view` 的结果交给浮层。

use chrono::{Duration, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};

use crate::model::Settings;

/// “10 分钟后”与自动收起后再来一次的间隔（M35 规则 4）。
pub const REPEAT_SECS: u64 = 600;
/// 离开满这么久，喝水计时也清零。
pub const WATER_AWAY_SECS: u64 = 3600;
/// 两次 tick 间隔超过它就当进程被挂起过（睡眠），间隔本身算离开。
pub const SUSPEND_GAP_SECS: u64 = 5;

/// 生效的配置，单位秒；None = 这一项关着。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cfg {
    pub rest: Option<u64>,
    pub away: u64,
    pub water: Option<u64>,
    /// 提醒出来后没人理多久自动收起
    pub linger: u64,
    /// 开发构建：“10 分钟后”缩到不超过间隔
    pub short: bool,
}

impl Cfg {
    pub fn rest_repeat(&self) -> u64 {
        self.repeat(self.rest)
    }

    pub fn water_repeat(&self) -> u64 {
        self.repeat(self.water)
    }

    fn repeat(&self, interval: Option<u64>) -> u64 {
        match interval {
            Some(i) if self.short => REPEAT_SECS.min(i),
            _ => REPEAT_SECS,
        }
    }

    /// 总开关关着时为 None。
    pub fn from_settings(s: &Settings) -> Option<Cfg> {
        s.health_enabled.then(|| Cfg {
            rest: s.health_rest.then(|| u64::from(s.health_rest_min) * 60),
            away: u64::from(s.health_away_min) * 60,
            water: s.health_water.then(|| u64::from(s.health_water_min) * 60),
            linger: u64::from(s.health_linger_min) * 60,
            short: cfg!(debug_assertions),
        })
    }
}

/// 要落盘的部分。day = NaiveDate::num_days_from_ce；
/// sprout_x = 芽在可用区域宽度上的比例 0..=1，None = 默认位置。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved {
    pub day: i32,
    pub cups: u32,
    pub paused_until: Option<i64>,
    pub sprout_x: Option<f64>,
}

#[derive(Debug, Default)]
pub struct Health {
    pub saved: Saved,
    last: Option<i64>,
    /// 连续坐了多久（秒）
    sat: u64,
    /// “10 分钟后”后的新到点时刻（以 sat 计）
    rest_snooze: Option<u64>,
    /// 距上次喝水（秒）
    since: u64,
    /// 喝水“10 分钟后”：since 到这个值之前不出提醒
    water_quiet: u64,
    /// 这次出现真被看到了多少秒；没到点为 None，到点从 0 起。只在浮层在屏上、人在电脑前时走，
    /// 没人理的时长、页面的动画都按它；“10 分钟后”后再来、改短间隔后马上出来的那一次都从头演（M35 规则 4）
    rest_seen: Option<u64>,
    water_seen: Option<u64>,
}

impl Health {
    pub fn new(saved: Saved) -> Self {
        Health {
            saved,
            ..Default::default()
        }
    }

    /// seen = 这段时间浮层在屏上（全屏、截图时藏着，睡眠、没有显示器时没画出来都是 false）
    pub fn tick(&mut self, now: i64, idle: u64, today: i32, cfg: &Cfg, seen: bool) {
        if let Some(until) = self.saved.paused_until {
            if now < until {
                self.last = Some(now);
                return;
            }
            self.resume();
        }
        let gap = self.last.map_or(0, |l| (now - l).max(0) as u64);
        self.last = Some(now);
        let away = idle.max(if gap > SUSPEND_GAP_SECS { gap } else { 0 });
        if today != self.saved.day {
            self.saved.day = today;
            self.saved.cups = 0;
        }
        // 关着的那一项不计时（M35 规则 1）：一直停在 0，打开后从 0 开始
        if cfg.rest.is_none() || away >= cfg.away {
            self.sat = 0;
            self.rest_snooze = None;
            self.rest_seen = None;
        } else {
            self.sat += gap;
        }
        if cfg.water.is_none() || away >= WATER_AWAY_SECS {
            self.since = 0;
            self.water_quiet = 0;
            self.water_seen = None;
        } else {
            self.since += gap;
        }
        // 这次出现被看到了多久：浮层在屏上、没被挂起、人在电脑前才算；没到点就清掉，下次出来从 0 起（M35 规则 4）
        let add = if seen && gap <= SUSPEND_GAP_SECS && idle < cfg.away {
            gap
        } else {
            0
        };
        self.rest_seen = self
            .rest_due(cfg)
            .then(|| self.rest_seen.map_or(0, |s| s + add));
        self.water_seen = self
            .water_due(cfg)
            .then(|| self.water_seen.map_or(0, |s| s + add));
        // 看到后没人理满 linger 就自动收起，按“10 分钟后”算下次（M35 规则 4）
        if self.rest_seen.is_some_and(|s| s >= cfg.linger) {
            log::info!("休息提醒没人理，自动收起");
            self.rest_snooze(cfg.rest_repeat());
        }
        if self.water_seen.is_some_and(|s| s >= cfg.linger) {
            log::info!("喝水提醒没人理，自动收起");
            self.water_snooze(cfg.water_repeat());
        }
    }

    /// 休息到点了（或“10 分钟后”后又到点了）；这一项关着为 false。
    /// 已经在屏上的那次一直算到点，改长间隔也留着，直到处理或自动收起（M35 规则 4）
    fn rest_due(&self, cfg: &Cfg) -> bool {
        cfg.rest
            .is_some_and(|i| self.rest_seen.is_some() || self.sat >= self.rest_snooze.unwrap_or(i))
    }

    /// 喝水到点、且不在“10 分钟后”里；这一项关着为 false。已经在屏上的同 `rest_due`
    fn water_due(&self, cfg: &Cfg) -> bool {
        cfg.water.is_some_and(|i| {
            self.water_seen.is_some() || (self.since >= i && self.since >= self.water_quiet)
        })
    }

    pub fn rest_done(&mut self) {
        self.sat = 0;
        self.rest_snooze = None;
        self.rest_seen = None;
    }

    pub fn rest_snooze(&mut self, repeat: u64) {
        self.rest_snooze = Some(self.sat + repeat);
        self.rest_seen = None;
    }

    pub fn drink(&mut self) {
        self.since = 0;
        self.water_quiet = 0;
        self.water_seen = None;
        self.saved.cups += 1;
    }

    pub fn water_snooze(&mut self, repeat: u64) {
        self.water_quiet = self.since + repeat;
        self.water_seen = None;
    }

    /// 改了休息间隔（或刚打开这一项）：等着的“10 分钟后”作废，按新间隔判断；正在屏上的那次不动（M35 规则 4）
    pub fn clear_rest_snooze(&mut self) {
        if self.rest_seen.is_none() {
            self.rest_snooze = None;
        }
    }

    /// 同 `clear_rest_snooze`，喝水那一项
    pub fn clear_water_snooze(&mut self) {
        if self.water_seen.is_none() {
            self.water_quiet = 0;
        }
    }

    pub fn pause(&mut self, until: i64) {
        self.saved.paused_until = Some(until);
    }

    pub fn resume(&mut self) {
        self.saved.paused_until = None;
        self.restart();
    }

    /// 两个计时清零（总开关重新打开、暂停结束时用）。
    pub fn restart(&mut self) {
        self.sat = 0;
        self.rest_snooze = None;
        self.since = 0;
        self.water_quiet = 0;
        self.rest_seen = None;
        self.water_seen = None;
        self.last = None;
    }

    pub fn paused(&self, now: i64) -> bool {
        self.saved.paused_until.is_some_and(|u| now < u)
    }

    pub fn set_sprout_x(&mut self, x: f64) {
        if x.is_finite() {
            self.saved.sprout_x = Some(x.clamp(0.0, 1.0));
        }
    }

    pub fn view(&self, cfg: &Cfg, now: i64) -> View {
        let mut v = View {
            cups: self.saved.cups,
            ..Default::default()
        };
        if self.paused(now) {
            return v;
        }
        // 只在到点那一刻出来，之前什么都不画；over = 这次出现被看到了多久（M35 规则 4）。
        // 还没 tick 过（刚改了间隔）就当这一刻出来
        if self.rest_due(cfg) {
            v.rest = Some(RestView {
                sat: self.sat,
                over: self.rest_seen.unwrap_or(0) as i64,
                linger: cfg.linger,
                repeat: cfg.rest_repeat(),
            });
        }
        if self.water_due(cfg) {
            v.water = Some(WaterView {
                since: self.since,
                over: self.water_seen.unwrap_or(0),
                pill: true,
                linger: cfg.linger,
                repeat: cfg.water_repeat(),
            });
        }
        v
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub rest: Option<RestView>,
    pub water: Option<WaterView>,
    pub cups: u32,
}

/// 到点才有。over = 这次出现被看到了多久（秒，从 0 起，浮层藏着、人走开时不走）；sat 给牌子上的“已经坐了”。linger、repeat 给页面按它们排动画（M35 规则 5–8）
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestView {
    pub sat: u64,
    pub over: i64,
    pub linger: u64,
    pub repeat: u64,
}

/// 到点且不在“10 分钟后”里才有。over = 这次出现被看到了多久（秒，从 0 起），since 给牌子上的“N 分钟没喝水”；
/// pill 有就是 true（牌子随提醒一起出来）
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaterView {
    pub since: u64,
    pub over: u64,
    pub pill: bool,
    pub linger: u64,
    pub repeat: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PauseKind {
    Hour,
    Tomorrow,
}

/// 暂停到哪：一小时后，或 now 之后最近的 06:00。
pub fn pause_end(now: NaiveDateTime, kind: PauseKind) -> NaiveDateTime {
    match kind {
        PauseKind::Hour => now + Duration::hours(1),
        PauseKind::Tomorrow => {
            let six = NaiveTime::from_hms_opt(6, 0, 0).unwrap();
            let day = if now.time().hour() < 6 {
                now.date()
            } else {
                now.date() + Duration::days(1)
            };
            day.and_time(six)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn cfg() -> Cfg {
        Cfg {
            rest: Some(3600),
            away: 300,
            water: Some(2700),
            linger: 180,
            short: false,
        }
    }

    fn rv(sat: u64, over: i64) -> Option<RestView> {
        Some(RestView {
            sat,
            over,
            linger: 180,
            repeat: 600,
        })
    }

    /// over = 这次出现了多久
    fn wv(since: u64, over: u64) -> Option<WaterView> {
        Some(WaterView {
            since,
            over,
            pill: true,
            linger: 180,
            repeat: 600,
        })
    }

    /// 从 from 走到 to，每 step 秒 tick 一次，浮层一直在屏上；返回最后的时刻。
    fn run(h: &mut Health, from: i64, to: i64, step: i64, idle: u64, c: &Cfg) -> i64 {
        run_seen(h, from, to, step, idle, c, true)
    }

    /// 同 `run`，seen = 浮层这段时间在不在屏上
    fn run_seen(
        h: &mut Health,
        from: i64,
        to: i64,
        step: i64,
        idle: u64,
        c: &Cfg,
        seen: bool,
    ) -> i64 {
        let mut t = from;
        while t < to {
            t += step;
            h.tick(t, idle, 1, c, seen);
        }
        t
    }

    fn started() -> Health {
        let mut h = Health::default();
        h.tick(0, 0, 1, &cfg(), true);
        h
    }

    fn at(h: u32, m: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 16)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn sits_until_due() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3600, 60, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(3600, 0));
    }

    #[test]
    fn rest_appears_only_at_due() {
        // 到点前什么都没有，没有水线阶段（M35 规则 4）
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3599, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        let t = run(&mut h, t, 3600, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(3600, 0));
    }

    #[test]
    fn idle_below_threshold_keeps_counting() {
        let (mut h, c) = (started(), cfg());
        run(&mut h, 0, 600, 60, 299, &c);
        assert_eq!(h.sat, 600);
    }

    #[test]
    fn idle_at_threshold_resets() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 4000, 100, 0, &c);
        let since = h.since;
        h.tick(t + 1, 300, 1, &c, true);
        assert_eq!(h.sat, 0);
        assert_eq!(h.view(&c, t + 1).rest, None);
        assert_eq!(h.since, since + 1);
    }

    #[test]
    fn sleep_gap_counts_as_away() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 1000, 100, 0, &c) + 8 * 3600;
        h.tick(t, 0, 1, &c, true);
        assert_eq!((h.sat, h.since), (0, 0));
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_none());
    }

    #[test]
    fn short_suspend_resets_rest_only() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 1000, 100, 0, &c);
        h.tick(t + 600, 0, 1, &c, true);
        assert_eq!(h.sat, 0);
        assert_eq!(h.since, 1600);
    }

    #[test]
    fn snooze_moves_due() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3600, 60, 0, &c);
        h.rest_snooze(c.rest_repeat());
        assert_eq!(h.view(&c, t).rest, None);
        let t = run(&mut h, t, t + 599, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest.unwrap().over, 0);
    }

    #[test]
    fn rest_done_clears() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3720, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest.unwrap().over, 120);
        h.rest_done();
        assert_eq!(h.view(&c, t).rest, None);
        assert_eq!(h.sat, 0);
    }

    #[test]
    fn interval_change_applies_now() {
        let (mut h, mut c) = (started(), cfg());
        let t = run(&mut h, 0, 2400, 60, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        c.rest = Some(1800);
        assert_eq!(h.view(&c, t).rest, rv(2400, 0));
        c.rest = Some(3600);
        assert_eq!(h.view(&c, t).rest, None);
    }

    #[test]
    fn lengthen_interval_keeps_visible() {
        // 正在屏上的那次，改长间隔也留着，直到处理或自动收起；没出来的按新间隔判断（M35 规则 4）
        let (mut h, mut c) = (started(), cfg());
        let t = run(&mut h, 0, 3600, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(3600, 0));
        let t = run(&mut h, t, 2700 + 2700, 1, 0, &c);
        assert!(h.view(&c, t).water.is_none());
        h.drink();
        let t = run(&mut h, t, t + 2700, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(2700, 0));
        c.rest = Some(7200);
        c.water = Some(5400);
        let t = run(&mut h, t, t + 60, 1, 0, &c);
        let v = h.view(&c, t);
        assert_eq!(v.water, wv(2760, 60));
        assert_eq!(v.rest, None, "休息已经自动收起过，按新间隔还没到");
        // 正在屏上的休息：改长间隔也留着，满 linger 才收
        let (mut h, mut c) = (started(), cfg());
        let t = run(&mut h, 0, 3660, 1, 0, &c);
        c.rest = Some(7200);
        let t = run(&mut h, t, t + 60, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(3720, 120));
        let t = run(&mut h, t, t + 60, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        // 关掉这一项：照样收起
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3660, 1, 0, &c);
        let off = Cfg { rest: None, ..c };
        let t = run(&mut h, t, t + 1, 1, 0, &off);
        assert_eq!(h.view(&off, t).rest, None);
    }

    #[test]
    fn away_clears_visible_rest() {
        // 离开满“离开多久算休息过”：屏上的休息提醒收起（M35 规则 2），不因为正在屏上就留着
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3660, 1, 0, &c);
        let t = run(&mut h, t, t + 1, 1, 300, &c);
        assert_eq!(h.view(&c, t).rest, None);
    }

    #[test]
    fn shorten_interval_past_due_shows_now() {
        // 改短间隔时已经超过新间隔、也超过 linger：马上提醒，从这一刻算 linger（M35 规则 4）
        let mut c = Cfg {
            water: Some(5400),
            ..cfg()
        };
        let mut h = started();
        let t = run(&mut h, 0, 3000, 1, 0, &c);
        c.rest = Some(1800);
        c.water = Some(1800);
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        let v = h.view(&c, t);
        assert_eq!(v.rest, rv(3001, 0));
        assert_eq!(v.water.unwrap().over, 0);
        let t = run(&mut h, t, t + 179, 1, 0, &c);
        let v = h.view(&c, t);
        assert_eq!(v.rest, rv(3180, 179));
        assert_eq!(v.water.unwrap().over, 179);
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_none());
    }

    #[test]
    fn water_second_appearance_starts_fresh() {
        // 第二次出现从这次出现算：芽不蔫、只掉一颗（over = 0），不是从第一次到点算
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2880, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
        let t = run(&mut h, t, 3480, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(3480, 0));
        let t = run(&mut h, t, 3570, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(3570, 90));
    }

    #[test]
    fn rest_re_due_after_snooze_starts_at_zero() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3700, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(3700, 100));
        h.rest_snooze(c.rest_repeat());
        let t = run(&mut h, t, t + 600, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(4300, 0));
        let t = run(&mut h, t, t + 60, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(4360, 60));
    }

    #[test]
    fn water_appears_only_at_due() {
        // 到点前什么都没有，没有早期阶段；到点就带牌子（M35 规则 4）
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2699, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
        let t = run(&mut h, t, 2700, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(2700, 0));
    }

    #[test]
    fn water_snooze_retracts_all() {
        // “10 分钟后”整个收起（芽、水洼都不留），10 分钟后再来（M35 规则 4）
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2700, 10, 0, &c);
        h.water_snooze(c.water_repeat());
        assert_eq!(h.view(&c, t).water, None);
        let t = run(&mut h, t, t + 599, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(3300, 0));
    }

    #[test]
    fn equal_intervals_appear_together() {
        let c = Cfg {
            rest: Some(2700),
            ..cfg()
        };
        let mut h = started();
        let t = run(&mut h, 0, 2699, 1, 0, &c);
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_none());
        let t = run(&mut h, t, 2700, 1, 0, &c);
        let v = h.view(&c, t);
        assert!(v.rest.is_some() && v.water.is_some());
    }

    #[test]
    fn rest_auto_dismiss() {
        // 没人理满“没人理多久收起”自动收起，按“10 分钟后”算下次（M35 规则 4）
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3779, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(3779, 179));
        let t = run(&mut h, t, 3780, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        let t = run(&mut h, t, t + 599, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(4380, 0));
        // 再来的这次也是到 linger 收起
        let t = run(&mut h, t, t + 180, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
    }

    #[test]
    fn water_auto_dismiss() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2879, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(2879, 179));
        let t = run(&mut h, t, 2880, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
        let t = run(&mut h, t, 3480, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(3480, 0));
        // 再来后从再来那一刻算 linger
        let t = run(&mut h, t, 3659, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(3659, 179));
        let t = run(&mut h, t, 3660, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
        // 手动“10 分钟后”之后再来，也从再来那一刻算
        let mut h = started();
        let t = run(&mut h, 0, 2700, 1, 0, &c);
        h.water_snooze(c.water_repeat());
        let t = run(&mut h, t, 3479, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(3479, 179));
        let t = run(&mut h, t, 3480, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
    }

    #[test]
    fn unseen_never_dismisses() {
        // 浮层不在屏上（全屏、截图、睡眠、没有显示器）：没人理的时长不走，不自动收起，over 停在 0（M35 规则 4）
        let (mut h, c) = (started(), cfg());
        let t = run_seen(&mut h, 0, 3600 + 2000, 1, 0, &c, false);
        assert_eq!(h.view(&c, t).rest, rv(5600, 0));
        assert_eq!(h.view(&c, t).water, wv(5600, 0));
        // 回来看到了：从这一刻起满 linger 才收起
        let t = run(&mut h, t, t + 179, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(5779, 179));
        assert_eq!(h.view(&c, t).water, wv(5779, 179));
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_none());
    }

    #[test]
    fn seen_gap_not_counted() {
        // 在屏上但两次 tick 隔得太久（进程被挂起、睡眠）：这段不算看到
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2700, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(2700, 0));
        let t = t + 60;
        h.tick(t, 0, 1, &c, true);
        assert_eq!(h.view(&c, t).water, wv(2760, 0));
        let t = run(&mut h, t, t + 179, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(2939, 179));
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
    }

    #[test]
    fn away_not_counted() {
        // 人走开了（空闲满“离开多久算休息过”）：喝水提醒等着人回来，不算看到
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2700, 1, 0, &c);
        let t = run(&mut h, t, t + 1000, 1, 300, &c);
        assert_eq!(h.view(&c, t).water, wv(3700, 0));
        let t = run(&mut h, t, t + 179, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, wv(3879, 179));
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
    }

    #[test]
    fn clear_snooze_rejudges_now() {
        // 改了间隔按新间隔判断：等着的“10 分钟后”作废，已经够了就马上再来（M35 规则 4）
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2880, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
        let short = Cfg {
            water: Some(60),
            ..c
        };
        h.clear_water_snooze();
        let t = run(&mut h, t, t + 1, 1, 0, &short);
        assert_eq!(h.view(&short, t).water, wv(2881, 0));
        let t = run(&mut h, t, 3780, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        h.clear_rest_snooze();
        let t = run(&mut h, t, t + 1, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(3781, 0));
        // 正在屏上的那次不动
        h.rest_snooze(c.rest_repeat());
        let t = run(&mut h, t, t + 600, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, rv(4381, 0));
        h.clear_rest_snooze();
        assert_eq!(h.rest_snooze, Some(4381));
    }

    #[test]
    fn short_repeat_only_in_dev() {
        // 开发构建：“10 分钟后”缩到不超过间隔（设计 §8）；正式构建一直 10 分钟
        let dev = Cfg {
            rest: Some(120),
            water: Some(60),
            short: true,
            ..cfg()
        };
        assert_eq!((dev.rest_repeat(), dev.water_repeat()), (120, 60));
        let rel = Cfg {
            short: false,
            ..dev
        };
        assert_eq!((rel.rest_repeat(), rel.water_repeat()), (600, 600));
        let long = Cfg {
            short: true,
            ..cfg()
        };
        assert_eq!((long.rest_repeat(), long.water_repeat()), (600, 600));
        // 视图里带上 repeat，页面按它排呼吸轮次、水珠
        let mut h = started();
        let t = run(&mut h, 0, 120, 1, 0, &dev);
        assert_eq!(h.view(&dev, t).rest.unwrap().repeat, 120);
        assert_eq!(h.view(&dev, t).water.unwrap().repeat, 60);
    }

    #[test]
    fn drink_resets_and_counts() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 2700, 10, 0, &c);
        h.drink();
        h.drink();
        let v = h.view(&c, t);
        assert_eq!((v.cups, h.since, v.water), (2, 0, None));
    }

    #[test]
    fn day_rollover_resets_cups() {
        let (mut h, c) = (started(), cfg());
        h.saved.cups = 8;
        h.tick(1, 0, 1, &c, true);
        assert_eq!(h.saved.cups, 8);
        h.tick(2, 0, 2, &c, true);
        assert_eq!((h.saved.cups, h.saved.day), (0, 2));
    }

    #[test]
    fn pause_hides_and_resume_restarts() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 1000, 100, 0, &c);
        h.pause(t + 3600);
        assert!(h.paused(t + 1));
        let v = h.view(&c, t + 1);
        assert!(v.rest.is_none() && v.water.is_none());
        run(&mut h, t, t + 3000, 100, 0, &c);
        assert_eq!((h.sat, h.since), (1000, 1000));
        h.tick(t + 3600, 0, 1, &c, true);
        assert_eq!(h.saved.paused_until, None);
        assert_eq!((h.sat, h.since), (0, 0));
        assert!(!h.paused(t + 3600));
    }

    #[test]
    fn off_items_stay_none() {
        let mut h = started();
        let c = Cfg {
            rest: None,
            ..cfg()
        };
        let t = run(&mut h, 0, 2800, 100, 0, &c);
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_some());
        let c = Cfg {
            water: None,
            ..cfg()
        };
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_none());
    }

    #[test]
    fn off_item_does_not_count() {
        // 关着的那一项不计时（M35 规则 1）：关着坐了 5000 秒，打开后从 0 开始
        let mut h = started();
        let off = Cfg {
            rest: None,
            water: None,
            ..cfg()
        };
        let t = run(&mut h, 0, 5000, 100, 0, &off);
        let on = cfg();
        let t = run(&mut h, t, t + 60, 60, 0, &on);
        assert_eq!((h.sat, h.since), (60, 60));
        let v = h.view(&on, t);
        assert!(v.rest.is_none() && v.water.is_none());
    }

    #[test]
    fn cfg_from_settings() {
        let mut s = Settings::default();
        assert_eq!(Cfg::from_settings(&s), None);
        s.health_enabled = true;
        assert_eq!(
            Cfg::from_settings(&s),
            Some(Cfg {
                short: cfg!(debug_assertions),
                ..cfg()
            })
        );
        s.health_linger_min = 10;
        assert_eq!(Cfg::from_settings(&s).unwrap().linger, 600);
        s.health_rest = false;
        assert_eq!(Cfg::from_settings(&s).unwrap().rest, None);
    }

    #[test]
    fn sprout_x_clamped() {
        let mut h = Health::default();
        h.set_sprout_x(-0.2);
        assert_eq!(h.saved.sprout_x, Some(0.0));
        h.set_sprout_x(1.5);
        assert_eq!(h.saved.sprout_x, Some(1.0));
        h.set_sprout_x(0.3);
        assert_eq!(h.saved.sprout_x, Some(0.3));
        h.set_sprout_x(f64::NAN);
        assert_eq!(h.saved.sprout_x, Some(0.3));
    }

    #[test]
    fn pause_end_values() {
        let next = NaiveDate::from_ymd_opt(2026, 12, 17)
            .unwrap()
            .and_hms_opt(6, 0, 0)
            .unwrap();
        assert_eq!(pause_end(at(23, 0), PauseKind::Tomorrow), next);
        assert_eq!(pause_end(at(10, 0), PauseKind::Tomorrow), next);
        assert_eq!(pause_end(at(5, 0), PauseKind::Tomorrow), at(6, 0));
        assert_eq!(pause_end(at(14, 20), PauseKind::Hour), at(15, 20));
    }
}
