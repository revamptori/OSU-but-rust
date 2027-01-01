//! Built-in beatmaps.
//!
//! The original ships with no maps of its own (players download them from
//! the osu! website). These two original maps are generated in code so the
//! game is playable out of the box, and `maps/sample.osu` is a real
//! `.osu` file you can load with `--map maps/sample.osu` on native builds.
//!
//! Positions follow a simple star/Lissajous pattern inside the 512x384
//! playfield, the same kind of flow mapping tools produce.

use crate::beatmap::{Beatmap, RawHitObject, RawKind, SliderParams, TimingPoint};

/// A point on a Lissajous curve inside the playfield margins.
fn pattern_point(beat: f64, phase: f64) -> (f64, f64) {
    let t = beat * std::f64::consts::PI / 2.0 + phase;
    let x = 256.0 + 170.0 * (t * 1.0).sin();
    let y = 192.0 + 120.0 * (t * 2.0 + 1.3).sin();
    (x, y)
}

fn circle(x: f64, y: f64, time: f64) -> RawHitObject {
    RawHitObject {
        x,
        y,
        time,
        kind: RawKind::Circle,
        hit_sound: 0,
        end_time: time,
        slider: None,
    }
}

fn slider(x: f64, y: f64, time: f64, curve: char, points: Vec<(f64, f64)>, slides: u32, length: f64) -> RawHitObject {
    RawHitObject {
        x,
        y,
        time,
        kind: RawKind::Slider,
        hit_sound: 0,
        end_time: time,
        slider: Some(SliderParams {
            curve_type: curve,
            points,
            slides,
            length,
        }),
    }
}

fn spinner(time: f64, end_time: f64) -> RawHitObject {
    RawHitObject {
        x: 256.0,
        y: 192.0,
        time,
        kind: RawKind::Spinner,
        hit_sound: 0,
        end_time,
        slider: None,
    }
}

fn base_map(
    title: &str,
    version: &str,
    bpm: f64,
    hp: f64,
    cs: f64,
    od: f64,
    ar: f64,
    objects: Vec<RawHitObject>,
) -> Beatmap {
    Beatmap {
        title: title.to_string(),
        artist: "rust!".to_string(),
        version: version.to_string(),
        audio_file: "(generated)".to_string(),
        mode: 0,
        hp_drain: hp,
        circle_size: cs,
        overall_difficulty: od,
        approach_rate: ar,
        slider_multiplier: 1.4,
        slider_velocity: 1.0,
        slider_tick_rate: 1.0,
        timing_points: vec![TimingPoint {
            time: 0.0,
            beat_length: 60000.0 / bpm,
            meter: 4,
            uninherited: true,
        }],
        hit_objects: objects,
    }
}

/// "First Steps" — 100 BPM, sparse, for learning the ropes.
pub fn first_steps() -> Beatmap {
    let beat = 600.0; // 100 BPM
    let mut objects = Vec::new();
    let mut t = 2000.0;
    // 8 beats of circles on the pattern.
    for i in 0..8 {
        let (x, y) = pattern_point(i as f64, 0.0);
        objects.push(circle(x, y, t));
        t += beat;
    }
    // A slider to the next pattern point.
    let (x, y) = pattern_point(8.0, 0.0);
    let (x2, y2) = pattern_point(9.0, 0.0);
    let len = ((x2 - x).powi(2) + (y2 - y).powi(2)).sqrt();
    objects.push(slider(x, y, t, 'L', vec![(x2, y2)], 1, len));
    t += beat * 2.0;
    // 8 more circles, then a spinner.
    for i in 10..18 {
        let (x, y) = pattern_point(i as f64, 0.7);
        objects.push(circle(x, y, t));
        t += beat;
    }
    objects.push(spinner(t, t + beat * 4.0));
    t += beat * 5.0;
    // Final slider with a repeat.
    let (x, y) = pattern_point(20.0, 0.7);
    let (x2, y2) = pattern_point(21.0, 0.7);
    let len = ((x2 - x).powi(2) + (y2 - y).powi(2)).sqrt();
    objects.push(slider(x, y, t, 'B', vec![(x + 60.0, y - 60.0), (x2, y2)], 2, len));
    base_map("First Steps", "Easy", 100.0, 3.0, 3.0, 3.0, 3.0, objects)
}

/// "Borrow Checker" — 140 BPM, denser, with repeats and a spinner.
pub fn borrow_checker() -> Beatmap {
    let beat = 60000.0 / 140.0;
    let mut objects = Vec::new();
    let mut t = 2000.0;
    // Intro: circles on every beat, then off-beats.
    for i in 0..8 {
        let (x, y) = pattern_point(i as f64, 0.0);
        objects.push(circle(x, y, t));
        t += beat;
    }
    for i in 8..12 {
        let (x, y) = pattern_point(i as f64, 0.4);
        objects.push(circle(x, y, t));
        t += beat / 2.0;
        let (x, y) = pattern_point(i as f64 + 0.5, 0.4);
        objects.push(circle(x, y, t));
        t += beat / 2.0;
    }
    // Slider, then a repeating slider.
    let (x, y) = pattern_point(14.0, 0.4);
    let (x2, y2) = pattern_point(15.0, 0.4);
    let len = ((x2 - x).powi(2) + (y2 - y).powi(2)).sqrt();
    objects.push(slider(x, y, t, 'C', vec![(x + 40.0, y + 80.0), (x2, y2)], 1, len));
    t += beat * 2.0;
    let (x, y) = pattern_point(16.0, 1.1);
    let (x2, y2) = pattern_point(17.0, 1.1);
    let len = ((x2 - x).powi(2) + (y2 - y).powi(2)).sqrt();
    objects.push(slider(x, y, t, 'L', vec![(x2, y2)], 2, len));
    t += beat * 3.0;
    // Spinner, then a final stream.
    objects.push(spinner(t, t + beat * 4.0));
    t += beat * 5.0;
    for i in 22..30 {
        let (x, y) = pattern_point(i as f64, 1.1);
        objects.push(circle(x, y, t));
        t += beat / 2.0;
    }
    base_map("Borrow Checker", "Normal", 140.0, 5.0, 4.0, 6.0, 6.0, objects)
}

/// All built-in maps, for the song select screen.
pub fn builtin_maps() -> Vec<Beatmap> {
    vec![first_steps(), borrow_checker()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hitobject::convert;
    use crate::mods::Mods;

    #[test]
    fn builtin_maps_are_valid_and_convertible() {
        for map in builtin_maps() {
            assert!(!map.hit_objects.is_empty());
            assert!(map.bpm() > 0.0);
            let objects = convert(&map, &Mods::default());
            assert_eq!(objects.len(), map.hit_objects.len());
            // All objects are inside the playfield (with margin).
            for o in &objects {
                assert!(o.x >= 0.0 && o.x <= 512.0, "x={}", o.x);
                assert!(o.y >= 0.0 && o.y <= 384.0, "y={}", o.y);
                assert!(o.end_time >= o.time);
            }
            // Objects are time-ordered.
            for w in objects.windows(2) {
                assert!(w[1].time >= w[0].time);
            }
        }
    }

    #[test]
    fn maps_have_all_object_kinds() {
        for map in builtin_maps() {
            let (c, s, sp) = map.object_counts();
            assert!(c > 0 && s > 0 && sp > 0, "{c} {s} {sp}");
        }
    }
}
