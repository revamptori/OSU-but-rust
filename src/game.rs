//! Gameplay: the `Player` that judges input against hit objects.
//!
//! Port of `osu.Game/Screens/Play/Player.cs` +
//! `osu.Game.Rulesets.Osu/UI/OsuDrawableRuleset.cs` (the per-frame update
//! that checks cursor position, button presses and object timing) from
//! ppy/osu.
//!
//! This module is deliberately free of any windowing/rendering dependency:
//! the host (macroquad in `main.rs`, unit tests here) feeds it an
//! [`InputState`] each frame and drains [`SoundEvent`]s to play hitsounds.
//! That mirrors the original's split between `Player` (logic) and
//! `DrawableRuleset` (drawing).

use crate::beatmap::Beatmap;
use crate::hitobject::{convert, PlayKind, PlayObject};
use crate::mods::Mods;
use crate::ruleset::{self, Rank};
use crate::scoring::{HealthProcessor, HitResult, ScoreProcessor};

/// Playfield size in osu! pixels. Port of `OsuPlayfield` (512x384).
pub const PLAYFIELD_W: f64 = 512.0;
pub const PLAYFIELD_H: f64 = 384.0;

/// One frame of input, in playfield coordinates.
/// Port of `osu.Game.Rulesets.Osu.OsuInputManager` state.
#[derive(Debug, Clone, Copy, Default)]
pub struct InputState {
    /// Cursor position in playfield pixels.
    pub mouse: (f64, f64),
    /// Mouse button (or Z/X key) held down.
    pub mouse_down: bool,
    /// Mouse button (or Z/X key) pressed this frame.
    pub mouse_pressed: bool,
}

/// A sound the host should play this frame. Port of the hitsound playback
/// in `DrawableRuleset` / `HitObjectContainer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundEvent {
    Hit300,
    Hit100,
    Hit50,
    Miss,
    SliderTick,
    SliderRepeat,
    SliderBreak,
    SpinnerTick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameState {
    Playing,
    Failed,
    Complete,
}

/// Distance between two playfield points.
fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Signed angle difference, wrapped to -PI..PI.
fn angle_delta(from: f64, to: f64) -> f64 {
    let mut d = to - from;
    while d > std::f64::consts::PI {
        d -= 2.0 * std::f64::consts::PI;
    }
    while d < -std::f64::consts::PI {
        d += 2.0 * std::f64::consts::PI;
    }
    d
}

/// How many full rotations a spinner needs per second of its duration.
/// Tuned so a 4s spinner needs ~8 rotations of the mouse.
pub const SPINNER_ROTATIONS_PER_SEC: f64 = 2.0;

/// The player. Port of `osu.Game.Screens.Play.Player`.
pub struct Player {
    pub beatmap: Beatmap,
    pub objects: Vec<PlayObject>,
    pub score: ScoreProcessor,
    pub health: HealthProcessor,
    pub mods: Mods,
    /// Overall difficulty after mods (for hit windows / score multiplier).
    pub od: f64,
    /// HP drain after mods.
    pub hp_drain: f64,
    pub windows: ruleset::HitWindows,
    /// Song time in milliseconds.
    pub time: f64,
    pub state: GameState,
    /// Sounds queued by this frame's update.
    pub sounds: Vec<SoundEvent>,
    /// Index of the slider currently being followed, if any.
    pub active_slider: Option<usize>,
    /// Whether the active slider has broken (cursor left the ball).
    pub slider_broken: bool,
    /// Which ticks of the active slider have been judged.
    pub slider_ticks_judged: Vec<bool>,
    /// Whether the active slider's repeat points have been judged.
    pub slider_repeats_judged: Vec<bool>,
    /// Index of the spinner currently being spun, if any.
    pub active_spinner: Option<usize>,
    /// Accumulated spinner rotation in radians.
    pub spinner_rotation: f64,
    /// Last cursor angle around the spinner centre.
    pub spinner_last_angle: Option<f64>,
    /// Spinner progress 0..1.
    pub spinner_progress: f64,
    /// Key-flash timer (0..1, decays) for the Z/X lights.
    pub key_flash: f64,
    /// Cursor position (for the renderer).
    pub cursor: (f64, f64),
    /// Time at which the play finished (for the results delay).
    pub finish_time: f64,
}

impl Player {
    pub fn new(beatmap: Beatmap, mods: Mods) -> Player {
        let (_cs, _ar, od, hp) = mods.apply_difficulty(
            beatmap.circle_size,
            beatmap.approach_rate,
            beatmap.overall_difficulty,
            beatmap.hp_drain,
        );
        let objects = convert(&beatmap, &mods);
        Player {
            beatmap,
            objects,
            score: ScoreProcessor::new(),
            health: HealthProcessor::new(mods.no_fail),
            mods,
            od,
            hp_drain: hp,
            windows: ruleset::hit_windows(od),
            time: 0.0,
            state: GameState::Playing,
            sounds: Vec::new(),
            active_slider: None,
            slider_broken: false,
            slider_ticks_judged: Vec::new(),
            slider_repeats_judged: Vec::new(),
            active_spinner: None,
            spinner_rotation: 0.0,
            spinner_last_angle: None,
            spinner_progress: 0.0,
            key_flash: 0.0,
            cursor: (256.0, 192.0),
            finish_time: 0.0,
        }
    }

    /// The next unjudged object, if any.
    fn next_object(&self) -> Option<usize> {
        self.objects.iter().position(|o| !o.judged)
    }

    /// Judge a press against the earliest active object.
    /// Port of the hit detection in `OsuDrawableRuleset` /
    /// `DrawableHitCircle` (`CheckForHit`).
    fn judge_press(&mut self, input: &InputState) {
        let idx = match self.next_object() {
            Some(i) => i,
            None => return,
        };
        // Copy what we need out first so the borrow ends before judgement.
        let (kind, obj_time, obj_pos, radius) = {
            let obj = &self.objects[idx];
            (obj.kind, obj.time, (obj.x, obj.y), obj.radius)
        };
        // Only circles and slider heads can be pressed. Spinners are held.
        if kind == PlayKind::Spinner {
            return;
        }
        let dt = self.time - obj_time;
        if dt < -self.windows.hit50 {
            return; // too early: the press does nothing, like the original
        }
        if dist(input.mouse, obj_pos) > radius {
            return; // cursor outside the circle: no judgement
        }
        let result = if dt.abs() <= self.windows.hit300 {
            HitResult::Hit300
        } else if dt.abs() <= self.windows.hit100 {
            HitResult::Hit100
        } else {
            HitResult::Hit50
        };
        self.apply_judgement(idx, result);
        if kind == PlayKind::Slider {
            self.start_slider(idx);
        }
    }

    fn apply_judgement(&mut self, idx: usize, result: HitResult) {
        let obj = &mut self.objects[idx];
        obj.judged = true;
        obj.judged_at = Some(self.time);
        obj.was_hit = result.is_hit();
        self.score.apply(result, self.od);
        self.health.apply_hit(result);
        self.sounds.push(match result {
            HitResult::Hit300 => SoundEvent::Hit300,
            HitResult::Hit100 => SoundEvent::Hit100,
            HitResult::Hit50 => SoundEvent::Hit50,
            HitResult::Miss => SoundEvent::Miss,
        });
    }

    fn start_slider(&mut self, idx: usize) {
        let ticks = self.objects[idx].ticks.len();
        let repeats = self.objects[idx].slides.saturating_sub(1) as usize;
        self.active_slider = Some(idx);
        self.slider_broken = false;
        self.slider_ticks_judged = vec![false; ticks];
        self.slider_repeats_judged = vec![false; repeats];
    }

    fn update_slider(&mut self, input: &InputState) {
        let idx = match self.active_slider {
            Some(i) => i,
            None => return,
        };
        let (ball, _progress) = match self.objects[idx].slider_ball(self.time) {
            Some(v) => v,
            None => return,
        };
        let radius = self.objects[idx].radius;
        let end_time = self.objects[idx].end_time;

        // Slider break: cursor left the follow ball.
        if !self.slider_broken && dist(input.mouse, ball) > radius {
            self.slider_broken = true;
            self.score.apply_slider_break();
            self.health.apply_slider_break();
            self.sounds.push(SoundEvent::SliderBreak);
        }

        // Ticks.
        let ticks = self.objects[idx].ticks.clone();
        for (i, tick_time) in ticks.iter().enumerate() {
            if self.time >= *tick_time && !self.slider_ticks_judged[i] {
                self.slider_ticks_judged[i] = true;
                if !self.slider_broken {
                    self.score.apply_small(10, self.od);
                    self.health.apply_small_hit();
                    self.sounds.push(SoundEvent::SliderTick);
                }
            }
        }

        // Repeat points (ends of each pass except the last).
        let pass_duration = self.objects[idx].pass_duration;
        let start = self.objects[idx].time;
        let slides = self.objects[idx].slides;
        for pass in 1..slides {
            let repeat_time = start + pass as f64 * pass_duration;
            let ri = (pass - 1) as usize;
            if self.time >= repeat_time && !self.slider_repeats_judged[ri] {
                self.slider_repeats_judged[ri] = true;
                if !self.slider_broken {
                    self.score.apply_small(30, self.od);
                    self.health.apply_small_hit();
                    self.sounds.push(SoundEvent::SliderRepeat);
                }
            }
        }

        // Slider end: tail judgement.
        if self.time >= end_time {
            self.active_slider = None;
            if self.slider_broken {
                self.apply_judgement(idx, HitResult::Miss);
            } else {
                // Completing a slider counts as a 300 for accuracy in
                // this port (the head was already judged on press).
                self.apply_judgement(idx, HitResult::Hit300);
            }
        }
    }

    fn update_spinner(&mut self, input: &InputState) {
        let idx = match self.active_spinner {
            Some(i) => i,
            None => return,
        };
        let obj = &self.objects[idx];
        let duration = (obj.end_time - obj.time).max(1.0);
        let required = duration / 1000.0 * SPINNER_ROTATIONS_PER_SEC * 2.0 * std::f64::consts::PI;

        if input.mouse_down {
            let angle = (input.mouse.1 - 192.0).atan2(input.mouse.0 - 256.0);
            if let Some(prev) = self.spinner_last_angle {
                let before = self.spinner_rotation;
                self.spinner_rotation += angle_delta(prev, angle).abs();
                // Spinner tick every quarter rotation.
                let ticks_before = (before / (std::f64::consts::PI / 2.0)).floor();
                let ticks_after = (self.spinner_rotation / (std::f64::consts::PI / 2.0)).floor();
                if ticks_after > ticks_before {
                    self.score.apply_small(100, self.od);
                    self.sounds.push(SoundEvent::SpinnerTick);
                }
            }
            self.spinner_last_angle = Some(angle);
        } else {
            self.spinner_last_angle = None;
        }

        self.spinner_progress = (self.spinner_rotation / required).clamp(0.0, 1.0);

        if self.time >= obj.end_time {
            self.active_spinner = None;
            let result = if self.spinner_progress >= 0.9 {
                HitResult::Hit300
            } else if self.spinner_progress >= 0.6 {
                HitResult::Hit100
            } else if self.spinner_progress > 0.0 {
                HitResult::Hit50
            } else {
                HitResult::Miss
            };
            self.apply_judgement(idx, result);
        }
    }

    /// Advance the game by `dt_ms`. Port of `Player.Update`.
    pub fn update(&mut self, dt_ms: f64, input: &InputState) {
        if self.state != GameState::Playing {
            return;
        }
        self.time += dt_ms;
        self.cursor = input.mouse;
        self.key_flash = (self.key_flash - dt_ms / 150.0).max(0.0);
        if input.mouse_pressed {
            self.key_flash = 1.0;
        }

        // Health drain only matters once the map is under way.
        let first_spawn = self.objects.first().map(|o| o.spawn_time()).unwrap_or(0.0);
        if self.time >= first_spawn {
            self.health.drain(dt_ms, self.hp_drain);
        }

        // Start a spinner when we reach it.
        if self.active_spinner.is_none() {
            if let Some(idx) = self.next_object() {
                let obj = &self.objects[idx];
                if obj.kind == PlayKind::Spinner && self.time >= obj.time {
                    self.active_spinner = Some(idx);
                    self.spinner_rotation = 0.0;
                    self.spinner_progress = 0.0;
                    self.spinner_last_angle = None;
                }
            }
        }

        if input.mouse_pressed {
            self.judge_press(input);
        }
        self.update_slider(input);
        self.update_spinner(input);

        // Miss anything whose hit window has passed.
        let mut miss_idx = None;
        for (i, obj) in self.objects.iter().enumerate() {
            if obj.judged {
                continue;
            }
            match obj.kind {
                PlayKind::Circle | PlayKind::Slider => {
                    if self.time > obj.time + self.windows.hit50 {
                        miss_idx = Some(i);
                        break;
                    }
                }
                PlayKind::Spinner => {
                    if self.time > obj.end_time {
                        miss_idx = Some(i);
                        break;
                    }
                }
            }
        }
        if let Some(idx) = miss_idx {
            // A missed slider head also cancels the slider entirely.
            if self.active_slider == Some(idx) {
                self.active_slider = None;
            }
            self.apply_judgement(idx, HitResult::Miss);
        }

        if self.health.is_failed() {
            self.state = GameState::Failed;
            self.finish_time = self.time;
            return;
        }

        // Complete shortly after the last object.
        if self.next_object().is_none() {
            let last_end = self.objects.last().map(|o| o.end_time).unwrap_or(0.0);
            if self.time >= last_end + 1500.0 {
                self.state = GameState::Complete;
                self.finish_time = self.time;
            }
        }
    }

    pub fn accuracy(&self) -> f64 {
        self.score.accuracy()
    }

    pub fn rank(&self) -> Rank {
        ruleset::rank(
            self.accuracy(),
            self.score.counts.miss,
            self.score.slider_breaks,
            self.mods.has_mods(),
        )
    }

    /// Progress 0..1 through the map (for the song progress bar).
    pub fn progress(&self) -> f64 {
        let end = self.beatmap.end_time().max(1.0);
        (self.time / end).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beatmap::parse_osu;

    fn test_map() -> Beatmap {
        parse_osu(
            "[Difficulty]\nHPDrainRate: 5\nCircleSize: 4\nOverallDifficulty: 5\nApproachRate: 5\n\
             SliderMultiplier: 1.4\nSliderVelocity: 1\nSliderTickRate: 1\n\
             [TimingPoints]\n0,500,4,2,0,100,1,0\n\
             [HitObjects]\n\
             256,192,1000,1,0\n\
             100,100,2000,1,0\n\
             300,200,3000,2,0,L|400:200,1,140\n\
             256,192,5000,8,0,7000\n",
        )
        .unwrap()
    }

    fn input_at(x: f64, y: f64, pressed: bool) -> InputState {
        InputState {
            mouse: (x, y),
            mouse_down: true,
            mouse_pressed: pressed,
        }
    }

    fn step_to(player: &mut Player, target: f64, input: &InputState) {
        while player.time < target && player.state == GameState::Playing {
            let dt = (target - player.time).min(16.0);
            player.update(dt, input);
        }
    }

    #[test]
    fn hitting_a_circle_on_time_scores_300() {
        let mut p = Player::new(test_map(), Mods::default());
        step_to(&mut p, 1000.0, &input_at(256.0, 192.0, false));
        p.update(1.0, &input_at(256.0, 192.0, true));
        assert_eq!(p.score.counts.c300, 1);
        assert_eq!(p.score.combo, 1);
        assert!(p.score.score > 0);
        assert_eq!(p.sounds, vec![SoundEvent::Hit300]);
    }

    #[test]
    fn missing_a_circle_breaks_combo() {
        let mut p = Player::new(test_map(), Mods::default());
        step_to(&mut p, 1300.0, &input_at(0.0, 0.0, false));
        assert_eq!(p.score.counts.miss, 1);
        assert_eq!(p.score.combo, 0);
    }

    #[test]
    fn early_press_does_nothing() {
        let mut p = Player::new(test_map(), Mods::default());
        step_to(&mut p, 500.0, &input_at(256.0, 192.0, false));
        p.update(1.0, &input_at(256.0, 192.0, true));
        assert_eq!(p.score.counts.total(), 0);
    }

    #[test]
    fn press_outside_circle_does_nothing() {
        let mut p = Player::new(test_map(), Mods::default());
        step_to(&mut p, 1000.0, &input_at(256.0, 192.0, false));
        p.update(1.0, &input_at(0.0, 0.0, true));
        assert_eq!(p.score.counts.total(), 0);
    }

    #[test]
    fn slider_follow_and_complete() {
        let mut p = Player::new(test_map(), Mods::default());
        // Hit the first two circles.
        step_to(&mut p, 1000.0, &input_at(256.0, 192.0, false));
        p.update(1.0, &input_at(256.0, 192.0, true));
        step_to(&mut p, 2000.0, &input_at(100.0, 100.0, false));
        p.update(1.0, &input_at(100.0, 100.0, true));
        // Slider head at (300,200), time 3000. Follow the ball to (400,200).
        step_to(&mut p, 3000.0, &input_at(300.0, 200.0, false));
        p.update(1.0, &input_at(300.0, 200.0, true));
        assert!(p.active_slider.is_some());
        // Ball moves 140px in 1000ms; keep the cursor on it.
        for t in [3200.0_f64, 3400.0, 3600.0, 3800.0, 3990.0, 4010.0] {
            let x = (300.0 + (t - 3000.0) / 1000.0 * 140.0).min(440.0);
            step_to(&mut p, t, &input_at(x, 200.0, false));
        }
        assert!(p.active_slider.is_none());
        assert!(!p.slider_broken);
        // Head (300) + tail (300) + 2 circles (300) = 4x300.
        assert_eq!(p.score.counts.c300, 4);
    }

    #[test]
    fn slider_breaks_when_cursor_leaves_ball() {
        let mut p = Player::new(test_map(), Mods::default());
        step_to(&mut p, 3000.0, &input_at(300.0, 200.0, false));
        // First two circles will miss; that is fine.
        p.update(1.0, &input_at(300.0, 200.0, true));
        assert!(p.active_slider.is_some());
        // Leave the cursor at the head while the ball moves away.
        step_to(&mut p, 3600.0, &input_at(300.0, 200.0, false));
        assert!(p.slider_broken);
        assert_eq!(p.score.slider_breaks, 1);
    }

    #[test]
    fn spinner_progress_from_rotation() {
        let mut p = Player::new(test_map(), Mods::default());
        step_to(&mut p, 5000.0, &input_at(356.0, 192.0, false));
        assert!(p.active_spinner.is_some());
        // Rotate around (256,192): feed angles 0, 90, 180, 270, 360...
        for i in 0..40 {
            let a = i as f64 * std::f64::consts::PI / 2.0;
            let pos = (256.0 + 100.0 * a.cos(), 192.0 + 100.0 * a.sin());
            p.update(16.0, &input_at(pos.0, pos.1, false));
        }
        assert!(p.spinner_progress > 0.5);
        step_to(&mut p, 7100.0, &input_at(356.0, 192.0, false));
        assert!(p.active_spinner.is_none());
        assert!(p.score.counts.c300 + p.score.counts.c100 + p.score.counts.c50 >= 1);
    }

    #[test]
    fn play_completes() {
        let mut p = Player::new(test_map(), Mods::default());
        step_to(&mut p, 9000.0, &input_at(0.0, 0.0, false));
        assert_eq!(p.state, GameState::Complete);
        assert_eq!(p.score.counts.miss, 4);
    }

    #[test]
    fn angle_delta_wraps() {
        assert!((angle_delta(0.0, std::f64::consts::PI / 2.0) - std::f64::consts::PI / 2.0).abs() < 1e-9);
        assert!(angle_delta(3.0, -3.0).abs() < 0.3);
    }
}
