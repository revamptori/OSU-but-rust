//! The osu! standard ruleset: difficulty formulas, hit windows, scoring
//! multiplier and rank calculation.
//!
//! Port of `osu.Game.Rulesets.Osu/OsuRuleset.cs`,
//! `.../Scoring/OsuHitWindows.cs`, `.../Scoring/OsuScoreProcessor.cs`
//! and `.../Scoring/OsuScoreMultiplierCalculatorV2.cs` from ppy/osu.
//!
//! The formulas below are the ones documented on the osu! wiki
//! ("Beatmap", "Score", "Accuracy", "Rank") and used by the original
//! client. Where the original has versioned score multipliers (V1/V2),
//! this port uses V2-style values.

/// Timing windows for a hit circle, in milliseconds.
/// Port of `OsuHitWindows`:
/// `hit300 = 80 - 6*OD`, `hit100 = 140 - 8*OD`, `hit50 = 200 - 10*OD`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitWindows {
    pub hit300: f64,
    pub hit100: f64,
    pub hit50: f64,
}

pub fn hit_windows(od: f64) -> HitWindows {
    HitWindows {
        hit300: (80.0 - 6.0 * od).max(20.0),
        hit100: (140.0 - 8.0 * od).max(40.0),
        hit50: (200.0 - 10.0 * od).max(60.0),
    }
}

/// Hit circle radius in osu! pixels (playfield is 512x384).
/// `radius = 54.4 - 4.48 * CS`. CS4 -> 36.48, CS5 -> 32.
pub fn circle_radius(cs: f64) -> f64 {
    54.4 - 4.48 * cs
}

/// Approach time (how long an object is visible before its hit time), ms.
/// `AR <= 5: 1800 - 120*AR`, `AR > 5: 1200 - 150*(AR-5)`.
/// AR0 -> 1800, AR5 -> 1200, AR10 -> 450.
pub fn preempt(ar: f64) -> f64 {
    if ar <= 5.0 {
        1800.0 - 120.0 * ar
    } else {
        1200.0 - 150.0 * (ar - 5.0)
    }
}

/// Fade-in duration of an object, ms. The original fades objects in over
/// the first 40% of their approach time.
pub fn fade_in(ar: f64) -> f64 {
    preempt(ar) * 0.4
}

/// Slider ball speed in osu! pixels per millisecond.
/// `SliderMultiplier * 100 * SliderVelocity / 1000`.
pub fn slider_velocity_px_per_ms(slider_multiplier: f64, slider_velocity: f64) -> f64 {
    slider_multiplier * 100.0 * slider_velocity / 1000.0
}

/// Score multiplier for a hit at the given combo.
/// V2-style: `1 + combo * (1 + 0.1*OD) / 25`.
pub fn score_multiplier(combo: u32, od: f64) -> f64 {
    1.0 + combo as f64 * (1.0 + 0.1 * od) / 25.0
}

/// Accuracy in percent: `(6*c300 + 2*c100 + 1*c50) / (6*total) * 100`.
pub fn accuracy(c300: u32, c100: u32, c50: u32, miss: u32) -> f64 {
    let total = c300 + c100 + c50 + miss;
    if total == 0 {
        return 100.0;
    }
    let weighted = 6.0 * c300 as f64 + 2.0 * c100 as f64 + c50 as f64;
    weighted / (6.0 * total as f64) * 100.0
}

/// Letter rank. Port (simplified) of the rank logic in
/// `osu.Game.Scoring.ScoreProcessor` / the osu! wiki:
/// S needs >= 90% accuracy with no misses and no slider breaks,
/// A >= 80%, B >= 70%, C >= 60%, D >= 50%, F below that.
/// X is a perfect play (100% accuracy, no misses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    XH,
    X,
    SH,
    S,
    A,
    B,
    C,
    D,
    F,
}

impl Rank {
    pub fn letter(&self) -> &'static str {
        match self {
            Rank::XH => "XH",
            Rank::X => "X",
            Rank::SH => "SH",
            Rank::S => "S",
            Rank::A => "A",
            Rank::B => "B",
            Rank::C => "C",
            Rank::D => "D",
            Rank::F => "F",
        }
    }

    /// Gold ranks are earned with no mods (or NoFail only); any other mod
    /// makes the rank silver, exactly like the original client.
    pub fn is_silver(&self, has_mods: bool) -> bool {
        has_mods && matches!(self, Rank::XH | Rank::X | Rank::SH | Rank::S)
    }
}

pub fn rank(acc: f64, miss: u32, slider_breaks: u32, has_mods: bool) -> Rank {
    let perfect = acc >= 99.99 && miss == 0;
    let s = acc >= 90.0 && miss == 0 && slider_breaks == 0;
    if perfect {
        if has_mods {
            Rank::XH
        } else {
            Rank::X
        }
    } else if s {
        if has_mods {
            Rank::SH
        } else {
            Rank::S
        }
    } else if acc >= 80.0 {
        Rank::A
    } else if acc >= 70.0 {
        Rank::B
    } else if acc >= 60.0 {
        Rank::C
    } else if acc >= 50.0 {
        Rank::D
    } else {
        Rank::F
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_radius_matches_wiki() {
        assert!((circle_radius(4.0) - 36.48).abs() < 1e-9);
        assert!((circle_radius(5.0) - 32.0).abs() < 1e-9);
        assert!((circle_radius(0.0) - 54.4).abs() < 1e-9);
    }

    #[test]
    fn preempt_matches_wiki() {
        assert_eq!(preempt(0.0), 1800.0);
        assert_eq!(preempt(5.0), 1200.0);
        assert_eq!(preempt(10.0), 450.0);
        assert_eq!(preempt(2.5), 1500.0);
        assert_eq!(preempt(7.5), 825.0);
    }

    #[test]
    fn hit_windows_match_wiki() {
        let w = hit_windows(5.0);
        assert_eq!(w.hit300, 50.0);
        assert_eq!(w.hit100, 100.0);
        assert_eq!(w.hit50, 150.0);
        let w = hit_windows(0.0);
        assert_eq!(w.hit300, 80.0);
        assert_eq!(w.hit100, 140.0);
        assert_eq!(w.hit50, 200.0);
    }

    #[test]
    fn accuracy_formula() {
        assert_eq!(accuracy(10, 0, 0, 0), 100.0);
        assert_eq!(accuracy(0, 0, 0, 10), 0.0);
        // 5x300 + 5x100 out of 10 objects: (30+10)/60 = 66.6%
        assert!((accuracy(5, 5, 0, 0) - 66.666).abs() < 0.01);
        assert_eq!(accuracy(0, 0, 0, 0), 100.0);
    }

    #[test]
    fn rank_thresholds() {
        assert_eq!(rank(100.0, 0, 0, false), Rank::X);
        assert_eq!(rank(100.0, 0, 0, true), Rank::XH);
        assert_eq!(rank(95.0, 0, 0, false), Rank::S);
        assert_eq!(rank(95.0, 0, 0, true), Rank::SH);
        assert_eq!(rank(95.0, 1, 0, false), Rank::A);
        assert_eq!(rank(95.0, 0, 1, false), Rank::A);
        assert_eq!(rank(85.0, 3, 0, false), Rank::A);
        assert_eq!(rank(75.0, 0, 0, false), Rank::B);
        assert_eq!(rank(65.0, 0, 0, false), Rank::C);
        assert_eq!(rank(55.0, 0, 0, false), Rank::D);
        assert_eq!(rank(40.0, 0, 0, false), Rank::F);
    }

    #[test]
    fn score_multiplier_grows_with_combo() {
        assert_eq!(score_multiplier(0, 5.0), 1.0);
        assert!(score_multiplier(100, 5.0) > score_multiplier(10, 5.0));
    }
}
