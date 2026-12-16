//! 健康管家的计时状态机（M35 规则 2–4，设计 4.1）：纯逻辑，不碰系统与 Tauri。
//! 应用层每秒调一次 `tick`，把 `view` 的结果交给浮层。

use chrono::{Duration, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};

use crate::model::Settings;

/// 休息到点前多少秒出水线。
pub const LEAD_SECS: i64 = 300;
/// “10 分钟后”与“没理会再来一次”的间隔。
pub const REPEAT_SECS: u64 = 600;
/// 喝水计时到间隔的这个比例就出早期阶段。
pub const WATER_SHOW: f64 = 0.6;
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
}

impl Cfg {
    /// 总开关关着时为 None。
    pub fn from_settings(s: &Settings) -> Option<Cfg> {
        s.health_enabled.then(|| Cfg {
            rest: s.health_rest.then(|| u64::from(s.health_rest_min) * 60),
            away: u64::from(s.health_away_min) * 60,
            water: s.health_water.then(|| u64::from(s.health_water_min) * 60),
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
    /// 喝水“稍后”：since 到这个值之前不出水珠
    water_quiet: u64,
}

impl Health {
    pub fn new(saved: Saved) -> Self {
        Health {
            saved,
            ..Default::default()
        }
    }

    pub fn tick(&mut self, now: i64, idle: u64, today: i32, cfg: &Cfg) {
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
        } else {
            self.sat += gap;
        }
        if cfg.water.is_none() || away >= WATER_AWAY_SECS {
            self.since = 0;
            self.water_quiet = 0;
        } else {
            self.since += gap;
        }
    }

    pub fn rest_done(&mut self) {
        self.sat = 0;
        self.rest_snooze = None;
    }

    pub fn rest_snooze(&mut self) {
        self.rest_snooze = Some(self.sat + REPEAT_SECS);
    }

    pub fn drink(&mut self) {
        self.since = 0;
        self.water_quiet = 0;
        self.saved.cups += 1;
    }

    pub fn water_snooze(&mut self) {
        self.water_quiet = self.since + REPEAT_SECS;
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
        if let Some(interval) = cfg.rest {
            let due = self.rest_snooze.unwrap_or(interval);
            let over = self.sat as i64 - due as i64;
            if over >= -LEAD_SECS {
                v.rest = Some(RestView {
                    sat: self.sat,
                    over,
                });
            }
        }
        if let Some(interval) = cfg.water
            && self.since as f64 >= WATER_SHOW * interval as f64
        {
            v.water = Some(WaterView {
                since: self.since,
                interval,
                pill: self.since >= interval && self.since >= self.water_quiet,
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

/// over = sat − 到点；≥ −300 才有。
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestView {
    pub sat: u64,
    pub over: i64,
}

/// since ≥ 0.6 × interval 才有。
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaterView {
    pub since: u64,
    pub interval: u64,
    pub pill: bool,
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
        }
    }

    /// 从 from 走到 to，每 step 秒 tick 一次；返回最后的时刻。
    fn run(h: &mut Health, from: i64, to: i64, step: i64, idle: u64, c: &Cfg) -> i64 {
        let mut t = from;
        while t < to {
            t += step;
            h.tick(t, idle, 1, c);
        }
        t
    }

    fn started() -> Health {
        let mut h = Health::default();
        h.tick(0, 0, 1, &cfg());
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
        assert_eq!(h.view(&c, t).rest, Some(RestView { sat: 3600, over: 0 }));
    }

    #[test]
    fn lead_shows_waterline() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3299, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest, None);
        let t = run(&mut h, t, 3300, 1, 0, &c);
        assert_eq!(h.view(&c, t).rest.unwrap().over, -300);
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
        h.tick(t + 1, 300, 1, &c);
        assert_eq!(h.sat, 0);
        assert_eq!(h.view(&c, t + 1).rest, None);
        assert_eq!(h.since, since + 1);
    }

    #[test]
    fn sleep_gap_counts_as_away() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 1000, 100, 0, &c) + 8 * 3600;
        h.tick(t, 0, 1, &c);
        assert_eq!((h.sat, h.since), (0, 0));
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_none());
    }

    #[test]
    fn short_suspend_resets_rest_only() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 1000, 100, 0, &c);
        h.tick(t + 600, 0, 1, &c);
        assert_eq!(h.sat, 0);
        assert_eq!(h.since, 1600);
    }

    #[test]
    fn snooze_moves_due() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3600, 60, 0, &c);
        h.rest_snooze();
        // over = -600 低于水线范围（-300），所以暂不显示
        assert_eq!(h.view(&c, t).rest, None);
        let t = run(&mut h, t, t + 300, 60, 0, &c);
        assert_eq!(h.view(&c, t).rest.unwrap().over, -300);
        let t = run(&mut h, t, t + 300, 60, 0, &c);
        assert_eq!(h.view(&c, t).rest.unwrap().over, 0);
    }

    #[test]
    fn rest_done_clears() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 3720, 60, 0, &c);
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
        assert_eq!(h.view(&c, t).rest.unwrap().over, 600);
        c.rest = Some(3600);
        assert_eq!(h.view(&c, t).rest, None);
    }

    #[test]
    fn water_stages() {
        let (mut h, c) = (started(), cfg());
        let t = run(&mut h, 0, 1619, 1, 0, &c);
        assert_eq!(h.view(&c, t).water, None);
        let t = run(&mut h, t, 1620, 1, 0, &c);
        assert_eq!(
            h.view(&c, t).water,
            Some(WaterView {
                since: 1620,
                interval: 2700,
                pill: false
            })
        );
        let t = run(&mut h, t, 2700, 10, 0, &c);
        assert!(h.view(&c, t).water.unwrap().pill);
        h.water_snooze();
        assert!(!h.view(&c, t).water.unwrap().pill);
        let t = run(&mut h, t, t + 600, 10, 0, &c);
        assert!(h.view(&c, t).water.unwrap().pill);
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
        h.tick(1, 0, 1, &c);
        assert_eq!(h.saved.cups, 8);
        h.tick(2, 0, 2, &c);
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
        h.tick(t + 3600, 0, 1, &c);
        assert_eq!(h.saved.paused_until, None);
        assert_eq!((h.sat, h.since), (0, 0));
        assert!(!h.paused(t + 3600));
    }

    #[test]
    fn off_items_stay_none() {
        let mut h = started();
        let c = Cfg {
            rest: None,
            away: 300,
            water: Some(2700),
        };
        let t = run(&mut h, 0, 5000, 100, 0, &c);
        let v = h.view(&c, t);
        assert!(v.rest.is_none() && v.water.is_some());
        let c = Cfg {
            rest: Some(3600),
            away: 300,
            water: None,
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
            away: 300,
            water: None,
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
        assert_eq!(Cfg::from_settings(&s), Some(cfg()));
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
