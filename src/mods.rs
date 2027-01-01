//! Mods. Port of `osu.Game.Rulesets.Osu/Mods/OsuMod{HardRock,Easy,Hidden,NoFail}.cs`.
//!
//! Only the four mods that do not need audio-rate changes or extra
//! rendering layers are implemented:
//! - **HR** (HardRock): CS/AR/OD/HP x1.4, clamped to 10.
//! - **EZ** (Easy): CS/AR/OD/HP x0.5, clamped to 0..10.
//! - **HD** (Hidden): approach circles are hidden (objects fade in only
//!   during the last 40% of their approach time, no shrinking ring).
//! - **NF** (NoFail): the health bar cannot fail the play.
//!
//! DoubleTime/HalfTime/Nightcore/Daycore from the original need playback
//! rate control, which macroquad's audio backend does not expose, so they
//! are intentionally left out (see README).

/// The set of active mods for a play.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub hard_rock: bool,
    pub easy: bool,
    pub hidden: bool,
    pub no_fail: bool,
}

impl Mods {
    /// Difficulty values after mods are applied: (CS, AR, OD, HP).
    /// Port of `OsuModHardRock.ApplyToDifficulty` / `OsuModEasy`.
    pub fn apply_difficulty(&self, cs: f64, ar: f64, od: f64, hp: f64) -> (f64, f64, f64, f64) {
        let (mut cs, mut ar, mut od, mut hp) = (cs, ar, od, hp);
        if self.hard_rock {
            cs = (cs * 1.4).min(10.0);
            ar = (ar * 1.4).min(10.0);
            od = (od * 1.4).min(10.0);
            hp = (hp * 1.4).min(10.0);
        }
        if self.easy {
            cs = (cs * 0.5).clamp(0.0, 10.0);
            ar = (ar * 0.5).clamp(0.0, 10.0);
            od = (od * 0.5).clamp(0.0, 10.0);
            hp = (hp * 0.5).clamp(0.0, 10.0);
        }
        (cs, ar, od, hp)
    }

    /// Whether the play counts as "modded" for silver ranks.
    /// NoFail alone does not make a rank silver in the original client.
    pub fn has_mods(&self) -> bool {
        self.hard_rock || self.easy || self.hidden
    }

    /// Short codes for the results screen, e.g. `"HRHD"`.
    pub fn codes(&self) -> String {
        let mut s = String::new();
        if self.hard_rock {
            s.push_str("HR");
        }
        if self.easy {
            s.push_str("EZ");
        }
        if self.hidden {
            s.push_str("HD");
        }
        if self.no_fail {
            s.push_str("NF");
        }
        s
    }

    pub fn toggle(&mut self, which: ModKind) {
        match which {
            ModKind::HardRock => {
                self.hard_rock = !self.hard_rock;
                if self.hard_rock {
                    self.easy = false;
                }
            }
            ModKind::Easy => {
                self.easy = !self.easy;
                if self.easy {
                    self.hard_rock = false;
                }
            }
            ModKind::Hidden => self.hidden = !self.hidden,
            ModKind::NoFail => self.no_fail = !self.no_fail,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKind {
    HardRock,
    Easy,
    Hidden,
    NoFail,
}

impl ModKind {
    pub fn code(&self) -> &'static str {
        match self {
            ModKind::HardRock => "HR",
            ModKind::Easy => "EZ",
            ModKind::Hidden => "HD",
            ModKind::NoFail => "NF",
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            ModKind::HardRock => "HardRock",
            ModKind::Easy => "Easy",
            ModKind::Hidden => "Hidden",
            ModKind::NoFail => "NoFail",
        }
    }

    pub const ALL: [ModKind; 4] = [
        ModKind::HardRock,
        ModKind::Easy,
        ModKind::Hidden,
        ModKind::NoFail,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_rock_scales_and_clamps() {
        let mods = Mods {
            hard_rock: true,
            ..Default::default()
        };
        let (cs, ar, od, hp) = mods.apply_difficulty(4.0, 5.0, 5.0, 5.0);
        assert!((cs - 5.6).abs() < 1e-9);
        assert!((ar - 7.0).abs() < 1e-9);
        let (cs, _, _, _) = mods.apply_difficulty(9.0, 5.0, 5.0, 5.0);
        assert_eq!(cs, 10.0);
    }

    #[test]
    fn easy_halves() {
        let mods = Mods {
            easy: true,
            ..Default::default()
        };
        let (cs, ar, od, hp) = mods.apply_difficulty(4.0, 6.0, 8.0, 6.0);
        assert_eq!((cs, ar, od, hp), (2.0, 3.0, 4.0, 3.0));
    }

    #[test]
    fn hr_and_ez_are_mutually_exclusive() {
        let mut mods = Mods::default();
        mods.toggle(ModKind::HardRock);
        mods.toggle(ModKind::Easy);
        assert!(!mods.hard_rock && mods.easy);
    }

    #[test]
    fn no_fail_alone_is_not_a_mod_for_ranks() {
        let mods = Mods {
            no_fail: true,
            ..Default::default()
        };
        assert!(!mods.has_mods());
        assert_eq!(mods.codes(), "NF");
    }
}
