//! Hit objects and slider paths.
//!
//! Port of `osu.Game.Rulesets.Osu/Objects/{HitCircle,Slider,Spinner}.cs`
//! and the slider path code in `osu.Game/Rulesets/Objects/Types/PathType.cs`
//! + `SliderPath` from ppy/osu.
//!
//! Slider curves supported (the legacy `PathType` letters):
//! - `L` linear through all control points
//! - `B` bezier; a repeated consecutive point starts a new bezier segment
//!   (this is how the original encodes multi-segment beziers)
//! - `C` catmull-rom through all control points
//! - `S` perfect circle through exactly 3 points
//!
//! A sampled path is trimmed to the slider's pixel length, exactly like
//! `SliderPath` in the original.

use crate::beatmap::{Beatmap, RawKind};
use crate::mods::Mods;
use crate::ruleset;

/// A sampled slider path with cumulative lengths for distance lookups.
#[derive(Debug, Clone, PartialEq)]
pub struct SliderPath {
    /// Sampled points along the curve, starting at the slider head.
    pub points: Vec<(f64, f64)>,
    /// Cumulative distance from the start to each point.
    pub lengths: Vec<f64>,
    /// Total path length in pixels (after trimming to `length`).
    pub total_length: f64,
}

impl SliderPath {
    /// Point at a given distance along the path (clamped to the ends).
    pub fn sample(&self, distance: f64) -> (f64, f64) {
        if self.points.is_empty() {
            return (0.0, 0.0);
        }
        if distance <= 0.0 {
            return self.points[0];
        }
        if distance >= self.total_length {
            return *self.points.last().unwrap();
        }
        // Binary search for the segment containing `distance`.
        let mut lo = 0;
        let mut hi = self.lengths.len() - 1;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if self.lengths[mid] <= distance {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let seg_len = self.lengths[hi] - self.lengths[lo];
        let t = if seg_len > 0.0 {
            (distance - self.lengths[lo]) / seg_len
        } else {
            0.0
        };
        let (x0, y0) = self.points[lo];
        let (x1, y1) = self.points[hi];
        (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t)
    }

    /// Point at a progress of 0..1 along the whole path.
    pub fn point_at_progress(&self, progress: f64) -> (f64, f64) {
        self.sample(progress.clamp(0.0, 1.0) * self.total_length)
    }
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Build a slider path from its curve type, control points and pixel
/// length. Port of `SliderPath` construction in ppy/osu.
pub fn build_slider_path(
    curve_type: char,
    start: (f64, f64),
    control: &[(f64, f64)],
    length: f64,
) -> SliderPath {
    let mut pts: Vec<(f64, f64)> = vec![start];
    pts.extend_from_slice(control);

    let sampled: Vec<(f64, f64)> = match curve_type {
        'B' => sample_bezier(&pts),
        'C' => sample_catmull_rom(&pts),
        'S' => sample_perfect_circle(&pts),
        _ => pts.clone(), // 'L' and anything unknown: linear
    };

    // Trim to `length` pixels, keeping the exact end point.
    let mut points: Vec<(f64, f64)> = Vec::with_capacity(sampled.len() + 1);
    let mut lengths: Vec<f64> = Vec::with_capacity(sampled.len() + 1);
    let mut travelled = 0.0;
    points.push(sampled[0]);
    lengths.push(0.0);
    for w in sampled.windows(2) {
        let seg = dist(w[0], w[1]);
        if travelled + seg >= length {
            let t = if seg > 0.0 { (length - travelled) / seg } else { 0.0 };
            let end = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
            points.push(end);
            lengths.push(length);
            return SliderPath {
                points,
                lengths,
                total_length: length,
            };
        }
        travelled += seg;
        points.push(w[1]);
        lengths.push(travelled);
    }
    // osu!'s SliderPath extends the final segment when the requested length
    // exceeds the sampled control path (common for short linear sliders).
    if travelled < length && sampled.len() >= 2 {
        let a = sampled[sampled.len() - 2];
        let b = *sampled.last().unwrap();
        let seg = dist(a, b);
        if seg > 0.0 {
            let k = (length - travelled) / seg;
            points.push((b.0 + (b.0 - a.0) * k, b.1 + (b.1 - a.1) * k));
            lengths.push(length);
            return SliderPath {
                points,
                lengths,
                total_length: length,
            };
        }
    }
    SliderPath {
        total_length: travelled,
        points,
        lengths,
    }
}

/// De Casteljau bezier sampling. Repeated consecutive points split the
/// curve into separate bezier segments, as in the original.
fn sample_bezier(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut segment_start = 0;
    for i in 1..pts.len() {
        if pts[i] == pts[i - 1] || i == pts.len() - 1 {
            let seg = &pts[segment_start..=i];
            if seg.len() >= 2 {
                out.extend(sample_single_bezier(seg, 32));
            }
            segment_start = i;
        }
    }
    if out.is_empty() {
        out.push(pts[0]);
    }
    out
}

fn sample_single_bezier(pts: &[(f64, f64)], steps: usize) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        out.push(de_casteljau(pts, t));
    }
    out
}

fn de_casteljau(pts: &[(f64, f64)], t: f64) -> (f64, f64) {
    let mut work: Vec<(f64, f64)> = pts.to_vec();
    while work.len() > 1 {
        for i in 0..work.len() - 1 {
            work[i] = (
                work[i].0 + (work[i + 1].0 - work[i].0) * t,
                work[i].1 + (work[i + 1].1 - work[i].1) * t,
            );
        }
        work.pop();
    }
    work[0]
}

/// Catmull-rom sampling through all points.
fn sample_catmull_rom(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::new();
    let steps = 16;
    for i in 0..pts.len() - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        for j in 0..steps {
            let t = j as f64 / steps as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            out.push((
                0.5 * ((2.0 * p1.0) + (-p0.0 + p2.0) * t
                    + (2.0 * p0.0 - 5.0 * p1.0 + 4.0 * p2.0 - p3.0) * t2
                    + (-p0.0 + 3.0 * p1.0 - 3.0 * p2.0 + p3.0) * t3),
                0.5 * ((2.0 * p1.1) + (-p0.1 + p2.1) * t
                    + (2.0 * p0.1 - 5.0 * p1.1 + 4.0 * p2.1 - p3.1) * t2
                    + (-p0.1 + 3.0 * p1.1 - 3.0 * p2.1 + p3.1) * t3),
            ));
        }
    }
    out.push(*pts.last().unwrap());
    out
}

/// Perfect-circle sampling through exactly 3 points: the arc that passes
/// through the middle point, as in the original `SliderPath`.
fn sample_perfect_circle(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    if pts.len() != 3 {
        return pts.to_vec();
    }
    let (a, b, c) = (pts[0], pts[1], pts[2]);
    // Circumcenter via perpendicular bisectors.
    let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
    if d.abs() < 1e-9 {
        return pts.to_vec(); // collinear: fall back to linear
    }
    let a2 = a.0 * a.0 + a.1 * a.1;
    let b2 = b.0 * b.0 + b.1 * b.1;
    let c2 = c.0 * c.0 + c.1 * c.1;
    let ux = (a2 * (b.1 - c.1) + b2 * (c.1 - a.1) + c2 * (a.1 - b.1)) / d;
    let uy = (a2 * (c.0 - b.0) + b2 * (a.0 - c.0) + c2 * (b.0 - a.0)) / d;
    let radius = dist((ux, uy), a);
    let start = (a.1 - uy).atan2(a.0 - ux);
    let mid = (b.1 - uy).atan2(b.0 - ux);
    let end = (c.1 - uy).atan2(c.0 - ux);

    // Pick the direction (cw/ccw) that passes through the middle point.
    let mut delta = end - start;
    while delta > std::f64::consts::PI {
        delta -= 2.0 * std::f64::consts::PI;
    }
    while delta < -std::f64::consts::PI {
        delta += 2.0 * std::f64::consts::PI;
    }
    let mut mid_delta = mid - start;
    while mid_delta > std::f64::consts::PI {
        mid_delta -= 2.0 * std::f64::consts::PI;
    }
    while mid_delta < -std::f64::consts::PI {
        mid_delta += 2.0 * std::f64::consts::PI;
    }
    if delta != 0.0 && (mid_delta > 0.0) != (delta > 0.0) {
        delta += if delta > 0.0 {
            -2.0 * std::f64::consts::PI
        } else {
            2.0 * std::f64::consts::PI
        };
    }

    let steps = 48;
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let ang = start + delta * i as f64 / steps as f64;
        out.push((ux + radius * ang.cos(), uy + radius * ang.sin()));
    }
    out
}

/// A hit object converted for gameplay. Port of `OsuHitObject` +
/// `HitCircle` / `Slider` / `Spinner` after `ApplyDefaultsToSelf`.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayObject {
    pub kind: PlayKind,
    pub x: f64,
    pub y: f64,
    /// Start time in milliseconds.
    pub time: f64,
    /// End time in milliseconds (sliders/spinners; == time for circles).
    pub end_time: f64,
    /// Hit circle radius in osu! pixels.
    pub radius: f64,
    /// Approach time in milliseconds.
    pub preempt: f64,
    /// Fade-in duration in milliseconds.
    pub fade_in: f64,
    /// Slider path (sliders only).
    pub path: Option<SliderPath>,
    /// Slider duration per pass in milliseconds.
    pub pass_duration: f64,
    /// Number of slider passes (slides).
    pub slides: u32,
    /// Slider tick times in milliseconds (absolute).
    pub ticks: Vec<f64>,
    /// Whether this object has been judged.
    pub judged: bool,
    /// When it was judged (for hit/miss effects in the renderer).
    pub judged_at: Option<f64>,
    /// Whether the judgement was a hit (vs. a miss).
    pub was_hit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayKind {
    Circle,
    Slider,
    Spinner,
}

impl PlayObject {
    /// Time at which the object starts becoming visible.
    pub fn spawn_time(&self) -> f64 {
        self.time - self.preempt
    }

    /// Approach progress 0..1 (0 = just spawned, 1 = hit time).
    pub fn approach_progress(&self, time: f64) -> f64 {
        ((time - self.spawn_time()) / self.preempt).clamp(0.0, 1.0)
    }

    /// Alpha 0..1, fading in over the first `fade_in` ms of approach.
    pub fn alpha(&self, time: f64) -> f64 {
        ((time - self.spawn_time()) / self.fade_in).clamp(0.0, 1.0)
    }

    /// Slider ball position at a given time, and the pass progress.
    /// Progress ping-pongs on each slide, like the original follow ball.
    pub fn slider_ball(&self, time: f64) -> Option<((f64, f64), f64)> {
        let path = self.path.as_ref()?;
        if self.pass_duration <= 0.0 {
            return Some((path.points[0], 0.0));
        }
        let elapsed = (time - self.time).clamp(0.0, self.pass_duration * self.slides as f64);
        let pass = (elapsed / self.pass_duration).floor() as u32;
        let mut progress = (elapsed - pass as f64 * self.pass_duration) / self.pass_duration;
        if pass % 2 == 1 {
            progress = 1.0 - progress;
        }
        Some((path.point_at_progress(progress), progress))
    }
}

/// Convert a decoded beatmap into gameplay objects, applying mods to the
/// difficulty values. Port of `OsuBeatmapConverter` + `ApplyDefaultsToSelf`.
pub fn convert(beatmap: &Beatmap, mods: &Mods) -> Vec<PlayObject> {
    let (cs, ar, _od, _hp) =
        mods.apply_difficulty(beatmap.circle_size, beatmap.approach_rate, beatmap.overall_difficulty, beatmap.hp_drain);
    let radius = ruleset::circle_radius(cs);
    let preempt = ruleset::preempt(ar);
    let fade_in = ruleset::fade_in(ar);
    let velocity = ruleset::slider_velocity_px_per_ms(beatmap.slider_multiplier, beatmap.slider_velocity);

    let mut objects = Vec::new();
    for raw in &beatmap.hit_objects {
        match raw.kind {
            RawKind::Circle => objects.push(PlayObject {
                kind: PlayKind::Circle,
                x: raw.x,
                y: raw.y,
                time: raw.time,
                end_time: raw.time,
                radius,
                preempt,
                fade_in,
                path: None,
                pass_duration: 0.0,
                slides: 0,
                ticks: Vec::new(),
                judged: false,
                judged_at: None,
                was_hit: false,
            }),
            RawKind::Slider => {
                let params = match &raw.slider {
                    Some(p) => p,
                    None => continue,
                };
                let path = build_slider_path(params.curve_type, (raw.x, raw.y), &params.points, params.length);
                let pass_duration = if velocity > 0.0 {
                    path.total_length / velocity
                } else {
                    0.0
                };
                let slides = params.slides.max(1);
                // Ticks every 100 px along each pass (the original spaces
                // ticks by `100 / SliderTickRate` px; tick rate 1 is the
                // default and most common case).
                let tick_spacing = 100.0 / beatmap.slider_tick_rate.max(0.1);
                let mut ticks = Vec::new();
                let mut d = tick_spacing;
                while d < path.total_length {
                    for pass in 0..slides {
                        ticks.push(raw.time + pass as f64 * pass_duration + d / velocity);
                    }
                    d += tick_spacing;
                }
                ticks.sort_by(|a, b| a.partial_cmp(b).unwrap());
                objects.push(PlayObject {
                    kind: PlayKind::Slider,
                    x: raw.x,
                    y: raw.y,
                    time: raw.time,
                    end_time: raw.time + pass_duration * slides as f64,
                    radius,
                    preempt,
                    fade_in,
                    path: Some(path),
                    pass_duration,
                    slides,
                    ticks,
                    judged: false,
                    judged_at: None,
                    was_hit: false,
                });
            }
            RawKind::Spinner => objects.push(PlayObject {
                kind: PlayKind::Spinner,
                x: 256.0,
                y: 192.0,
                time: raw.time,
                end_time: raw.end_time,
                radius: 100.0,
                preempt,
                fade_in,
                path: None,
                pass_duration: 0.0,
                slides: 0,
                ticks: Vec::new(),
                judged: false,
                judged_at: None,
                was_hit: false,
            }),
            RawKind::Hold => {} // mania only; mode 3 is rejected at parse time
        }
    }
    objects.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap());
    objects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_path_length_and_sampling() {
        let path = build_slider_path('L', (0.0, 0.0), &[(100.0, 0.0)], 100.0);
        assert!((path.total_length - 100.0).abs() < 1e-9);
        assert_eq!(path.sample(50.0), (50.0, 0.0));
        assert_eq!(path.sample(0.0), (0.0, 0.0));
        assert_eq!(path.sample(999.0), (100.0, 0.0));
        assert_eq!(path.point_at_progress(0.25), (25.0, 0.0));
    }

    #[test]
    fn path_is_trimmed_to_length() {
        let path = build_slider_path('L', (0.0, 0.0), &[(300.0, 0.0)], 120.0);
        assert!((path.total_length - 120.0).abs() < 1e-9);
        assert_eq!(path.sample(120.0), (120.0, 0.0));
    }

    #[test]
    fn bezier_midpoint_is_on_curve() {
        // Quadratic bezier (0,0) -> (100,100) -> (200,0): midpoint at t=0.5
        // is 0.25*(0,0) + 0.5*(100,100) + 0.25*(200,0) = (100, 50).
        let path = build_slider_path('B', (0.0, 0.0), &[(100.0, 100.0), (200.0, 0.0)], 230.0);
        let mid = path.sample(path.total_length * 0.5);
        assert!((mid.0 - 100.0).abs() < 2.0, "mid x = {}", mid.0);
        assert!((mid.1 - 50.0).abs() < 2.0, "mid y = {}", mid.1);
    }

    #[test]
    fn perfect_circle_passes_through_all_points() {
        // Points on a circle of radius 50 around (100,100).
        let path = build_slider_path(
            'S',
            (150.0, 100.0),
            &[(100.0, 150.0), (50.0, 100.0)],
            1000.0,
        );
        for p in [(150.0, 100.0), (100.0, 150.0), (50.0, 100.0)] {
            let mut best = f64::MAX;
            for q in &path.points {
                best = best.min(dist(p, *q));
            }
            assert!(best < 2.0, "point {p:?} not on path, best {best}");
        }
    }

    #[test]
    fn slider_ball_ping_pongs() {
        let mut obj = PlayObject {
            kind: PlayKind::Slider,
            x: 0.0,
            y: 0.0,
            time: 1000.0,
            end_time: 3000.0,
            radius: 32.0,
            preempt: 1000.0,
            fade_in: 400.0,
            path: Some(build_slider_path('L', (0.0, 0.0), &[(100.0, 0.0)], 100.0)),
            pass_duration: 1000.0,
            slides: 2,
            ticks: Vec::new(),
            judged: false,
            judged_at: None,
            was_hit: false,
        };
        obj.end_time = 3000.0;
        let (p, prog) = obj.slider_ball(1500.0).unwrap();
        assert_eq!(p, (50.0, 0.0));
        assert_eq!(prog, 0.5);
        // Second pass goes backwards.
        let (p, prog) = obj.slider_ball(2500.0).unwrap();
        assert_eq!(p, (50.0, 0.0));
        assert_eq!(prog, 0.5);
        let (p, _) = obj.slider_ball(2900.0).unwrap();
        assert!(p.0 < 50.0);
    }

    #[test]
    fn convert_builds_objects_with_ruleset_values() {
        use crate::beatmap::parse_osu;
        let map = parse_osu(
            "[Difficulty]\nCircleSize: 4\nApproachRate: 5\nSliderMultiplier: 1.4\nSliderVelocity: 1\n\
             [TimingPoints]\n0,500,4,2,0,100,1,0\n\
             [HitObjects]\n256,192,1000,1,0\n100,100,2000,2,0,L|200:100,1,140\n",
        )
        .unwrap();
        let objects = convert(&map, &Mods::default());
        assert_eq!(objects.len(), 2);
        assert!((objects[0].radius - 36.48).abs() < 1e-9);
        assert_eq!(objects[0].preempt, 1200.0);
        // 140px at 140px/s = 1000ms per pass.
        assert!((objects[1].pass_duration - 1000.0).abs() < 1e-6);
        assert_eq!(objects[1].end_time, 3000.0);
        assert_eq!(objects[1].ticks.len(), 1);
    }
}
