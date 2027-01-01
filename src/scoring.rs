//! Score and health processors.
//!
//! Port of `osu.Game.Rulesets.Osu/Scoring/OsuScoreProcessor.cs`,
//! `.../OsuHealthProcessor.cs` and the judgement result types in
//! `.../Judgements/` from ppy/osu.
//!
//! Score values (legacy/V2-style, see `OsuScoreProcessor`):
//! hit circle 300/100/50 by timing, slider tick 10, slider repeat 30,
//! slider tail 50, spinner tick 100. Each hit is multiplied by
//! `1 + combo * (1 + 0.1*OD) / 25` (see `ruleset::score_multiplier`).
//!
//! Health: starts at 100, drains over time at a rate scaled by the map's
//! HP drain setting, hits restore health, misses cost health. The exact
//! drain curve in the original is a complex function of time and combo;
//! this port uses a tuned linear approximation (documented in the README).

use crate::ruleset;

/// A single judgement result. Port of `osu.Game.Rulesets.Judgements.HitResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitResult {
    Hit300,
    Hit100,
    Hit50,
    Miss,
}

impl HitResult {
    /// Base score value before the combo multiplier.
    pub fn score_value(&self) -> u64 {
        match self {
            HitResult::Hit300 => 300,
            HitResult::Hit100 => 100,
            HitResult::Hit50 => 50,
            HitResult::Miss => 0,
        }
    }

    pub fn is_hit(&self) -> bool {
        *self != HitResult::Miss
    }
}

/// Counts of each judgement, for accuracy and the results screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub c300: u32,
    pub c100: u32,
    pub c50: u32,
    pub miss: u32,
}

impl Counts {
    pub fn total(&self) -> u32 {
        self.c300 + self.c100 + self.c50 + self.miss
    }
}

/// Port of `OsuScoreProcessor`.
#[derive(Debug, Clone, Default)]
pub struct ScoreProcessor {
    pub score: u64,
    pub combo: u32,
    pub max_combo: u32,
    pub counts: Counts,
    pub slider_breaks: u32,
}

impl ScoreProcessor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Apply a judgement for a full object (circle, slider head/tail,
    /// spinner). Updates score, combo and accuracy counts.
    pub fn apply(&mut self, result: HitResult, od: f64) {
        match result {
            HitResult::Hit300 => self.counts.c300 += 1,
            HitResult::Hit100 => self.counts.c100 += 1,
            HitResult::Hit50 => self.counts.c50 += 1,
            HitResult::Miss => self.counts.miss += 1,
        }
        if result.is_hit() {
            self.combo += 1;
            self.max_combo = self.max_combo.max(self.combo);
            let mult = ruleset::score_multiplier(self.combo, od);
            self.score += (result.score_value() as f64 * mult) as u64;
        } else {
            self.combo = 0;
        }
    }

    /// Apply a small judgement (slider tick / repeat / spinner tick):
    /// score and combo, but no accuracy count.
    pub fn apply_small(&mut self, base_value: u64, od: f64) {
        self.combo += 1;
        self.max_combo = self.max_combo.max(self.combo);
        let mult = ruleset::score_multiplier(self.combo, od);
        self.score += (base_value as f64 * mult) as u64;
    }

    /// A slider break: combo resets, no score, counted for rank.
    pub fn apply_slider_break(&mut self) {
        self.combo = 0;
        self.slider_breaks += 1;
    }

    pub fn accuracy(&self) -> f64 {
        ruleset::accuracy(
            self.counts.c300,
            self.counts.c100,
            self.counts.c50,
            self.counts.miss,
        )
    }
}

/// Port of `OsuHealthProcessor` (linear approximation of the drain curve).
#[derive(Debug, Clone)]
pub struct HealthProcessor {
    /// 0..100. Starts full, like the original.
    pub health: f64,
    pub no_fail: bool,
}

impl HealthProcessor {
    pub fn new(no_fail: bool) -> Self {
        Self {
            health: 100.0,
            no_fail,
        }
    }

    pub fn is_failed(&self) -> bool {
        self.health <= 0.0 && !self.no_fail
    }

    /// Continuous drain. `hp_drain` is the map's 0..10 setting; the rate
    /// is tuned so a HP5 map drains ~1.2% per second while playing.
    pub fn drain(&mut self, dt_ms: f64, hp_drain: f64) {
        if self.no_fail {
            return;
        }
        let rate_per_sec = 0.4 + 0.16 * hp_drain; // HP5 -> 1.2%/s
        self.health = (self.health - rate_per_sec * dt_ms / 1000.0).max(0.0);
    }

    pub fn apply_hit(&mut self, result: HitResult) {
        let delta = match result {
            HitResult::Hit300 => 2.0,
            HitResult::Hit100 => 1.0,
            HitResult::Hit50 => 0.5,
            HitResult::Miss => -6.0,
        };
        self.health = (self.health + delta).clamp(0.0, 100.0);
    }

    pub fn apply_small_hit(&mut self) {
        self.health = (self.health + 0.2).min(100.0);
    }

    pub fn apply_slider_break(&mut self) {
        self.health = (self.health - 2.0).max(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_and_combo() {
        let mut s = ScoreProcessor::new();
        s.apply(HitResult::Hit300, 5.0);
        assert_eq!(s.combo, 1);
        assert!(s.score > 0);
        s.apply(HitResult::Miss, 5.0);
        assert_eq!(s.combo, 0);
        assert_eq!(s.max_combo, 1);
        assert_eq!(s.counts.miss, 1);
    }

    #[test]
    fn accuracy_delegates_to_ruleset() {
        let mut s = ScoreProcessor::new();
        s.apply(HitResult::Hit300, 5.0);
        s.apply(HitResult::Hit100, 5.0);
        // (6 + 2) / 12 = 66.6%
        assert!((s.accuracy() - 66.666).abs() < 0.01);
    }

    #[test]
    fn health_drains_and_fails() {
        let mut h = HealthProcessor::new(false);
        h.drain(10_000.0, 5.0); // 10s at HP5 -> ~12% drained
        assert!(h.health < 100.0 && h.health > 80.0);
        h.health = 1.0;
        h.apply_hit(HitResult::Miss);
        assert!(h.is_failed());
    }

    #[test]
    fn no_fail_never_fails() {
        let mut h = HealthProcessor::new(true);
        h.health = 0.0;
        assert!(!h.is_failed());
        h.drain(60_000.0, 10.0);
        assert_eq!(h.health, 0.0);
    }

    #[test]
    fn hits_restore_health() {
        let mut h = HealthProcessor::new(false);
        h.health = 50.0;
        h.apply_hit(HitResult::Hit300);
        assert_eq!(h.health, 52.0);
    }
}
