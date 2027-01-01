//! Beatmap decoding.
//!
//! Port of `osu.Game/Beatmaps/Formats/LegacyBeatmapDecoder.cs` (the `.osu`
//! legacy beatmap format) from ppy/osu.
//!
//! The `.osu` file is a sectioned text format:
//!
//! ```text
//! osu file format, v14
//!
//! [General]
//! AudioFilename: song.mp3
//! Mode: 0
//!
//! [Metadata]
//! Title: ...
//! Artist: ...
//! Version: ...
//!
//! [Difficulty]
//! HPDrainRate: 5
//! CircleSize: 4
//! OverallDifficulty: 5
//! ApproachRate: 5
//! SliderMultiplier: 1.4
//! SliderVelocity: 1
//! SliderTickRate: 1
//!
//! [TimingPoints]
//! 0,500,4,2,0,100,1,0        <- time, beatLength, meter, ..., uninherited
//!
//! [HitObjects]
//! 256,192,1000,1,0           <- x, y, time, type, hitSound
//! 256,192,2000,2,0,L|320:192,1,200
//! 256,192,3000,8,0,5000      <- spinner: endTime is the 6th field
//! ```
//!
//! Hit object type bitflags (from `LegacyBeatmapDecoder` / `HitObjectType`):
//! `1` = circle, `2` = slider, `8` = spinner, `128` = hold (mania only).
//! Only mode 0 (osu! standard) is supported, matching the scope of
//! `osu.Game.Rulesets.Osu` in the original.

/// A single timing point (`[TimingPoints]` section).
#[derive(Debug, Clone, PartialEq)]
pub struct TimingPoint {
    /// Time in milliseconds.
    pub time: f64,
    /// Milliseconds per beat. Negative values mean "inherited" (a
    /// slider-velocity change) in the legacy format.
    pub beat_length: f64,
    /// Beats per bar.
    pub meter: u8,
    /// `1` = uninherited (a real BPM change), `0` = inherited.
    pub uninherited: bool,
}

impl TimingPoint {
    /// Beats per minute for uninherited points.
    pub fn bpm(&self) -> f64 {
        if self.beat_length > 0.0 {
            60000.0 / self.beat_length
        } else {
            0.0
        }
    }
}

/// Raw slider parameters, as written in a `[HitObjects]` line.
#[derive(Debug, Clone, PartialEq)]
pub struct SliderParams {
    /// Curve type letter: `L` linear, `B` bezier, `C` catmull-rom,
    /// `S` perfect circle.
    pub curve_type: char,
    /// Curve control points *excluding* the object's own x/y.
    pub points: Vec<(f64, f64)>,
    /// Number of times the slider repeats (slides).
    pub slides: u32,
    /// Pixel length of one pass.
    pub length: f64,
}

/// Raw hit object kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
    Circle,
    Slider,
    Spinner,
    Hold,
}

/// A hit object exactly as decoded from the file, before ruleset conversion.
#[derive(Debug, Clone, PartialEq)]
pub struct RawHitObject {
    pub x: f64,
    pub y: f64,
    /// Start time in milliseconds.
    pub time: f64,
    pub kind: RawKind,
    pub hit_sound: u8,
    /// End time in milliseconds (spinners only; sliders compute theirs).
    pub end_time: f64,
    pub slider: Option<SliderParams>,
}

/// A decoded beatmap. Port of `osu.Game.Beatmaps.Beatmap<T>` +
/// `osu.Game.Rulesets.Osu.Beatmaps.OsuBeatmap` (standard mode only).
#[derive(Debug, Clone, PartialEq)]
pub struct Beatmap {
    pub title: String,
    pub artist: String,
    pub version: String,
    pub audio_file: String,
    /// 0 = standard, 1 = taiko, 2 = catch, 3 = mania.
    pub mode: u8,
    pub hp_drain: f64,
    pub circle_size: f64,
    pub overall_difficulty: f64,
    pub approach_rate: f64,
    pub slider_multiplier: f64,
    pub slider_velocity: f64,
    pub slider_tick_rate: f64,
    pub timing_points: Vec<TimingPoint>,
    pub hit_objects: Vec<RawHitObject>,
}

impl Beatmap {
    /// BPM of the first uninherited timing point (0.0 if none).
    pub fn bpm(&self) -> f64 {
        self.timing_points
            .iter()
            .filter(|t| t.uninherited)
            .next()
            .map(|t| t.bpm())
            .unwrap_or(0.0)
    }

    /// Milliseconds per beat of the first uninherited timing point.
    pub fn beat_length(&self) -> f64 {
        self.timing_points
            .iter()
            .filter(|t| t.uninherited && t.beat_length > 0.0)
            .next()
            .map(|t| t.beat_length)
            .unwrap_or(500.0)
    }

    /// Time of the last hit object end, in milliseconds.
    pub fn end_time(&self) -> f64 {
        self.hit_objects
            .iter()
            .map(|o| o.end_time.max(o.time))
            .fold(0.0, f64::max)
    }

    /// Number of hit objects by kind: (circles, sliders, spinners).
    pub fn object_counts(&self) -> (usize, usize, usize) {
        let mut c = (0, 0, 0);
        for o in &self.hit_objects {
            match o.kind {
                RawKind::Circle => c.0 += 1,
                RawKind::Slider => c.1 += 1,
                RawKind::Spinner => c.2 += 1,
                RawKind::Hold => {}
            }
        }
        c
    }
}

fn parse_f64(s: &str) -> Result<f64, String> {
    s.trim()
        .parse::<f64>()
        .map_err(|_| format!("expected a number, got `{s}`"))
}

fn parse_u8(s: &str) -> Result<u8, String> {
    s.trim()
        .parse::<u8>()
        .map_err(|_| format!("expected a number, got `{s}`"))
}

/// Parse the text of a `.osu` file. Port of `LegacyBeatmapDecoder.Decode`.
pub fn parse_osu(text: &str) -> Result<Beatmap, String> {
    let mut map = Beatmap {
        title: String::new(),
        artist: String::new(),
        version: String::new(),
        audio_file: String::new(),
        mode: 0,
        hp_drain: 5.0,
        circle_size: 4.0,
        overall_difficulty: 5.0,
        approach_rate: 5.0,
        slider_multiplier: 1.4,
        slider_velocity: 1.0,
        slider_tick_rate: 1.0,
        timing_points: Vec::new(),
        hit_objects: Vec::new(),
    };

    let mut section = "";
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with("osu file format") {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
            continue;
        }

        match section {
            "General" => {
                if let Some((k, v)) = line.split_once(':') {
                    match k.trim() {
                        "AudioFilename" => map.audio_file = v.trim().to_string(),
                        "Mode" => map.mode = parse_u8(v)?,
                        _ => {}
                    }
                }
            }
            "Metadata" => {
                if let Some((k, v)) = line.split_once(':') {
                    match k.trim() {
                        "Title" => map.title = v.trim().to_string(),
                        "Artist" => map.artist = v.trim().to_string(),
                        "Version" => map.version = v.trim().to_string(),
                        _ => {}
                    }
                }
            }
            "Difficulty" => {
                if let Some((k, v)) = line.split_once(':') {
                    let v = v.trim();
                    match k.trim() {
                        "HPDrainRate" => map.hp_drain = parse_f64(v)?,
                        "CircleSize" => map.circle_size = parse_f64(v)?,
                        "OverallDifficulty" => map.overall_difficulty = parse_f64(v)?,
                        "ApproachRate" => map.approach_rate = parse_f64(v)?,
                        "SliderMultiplier" => map.slider_multiplier = parse_f64(v)?,
                        "SliderVelocity" => map.slider_velocity = parse_f64(v)?,
                        "SliderTickRate" => map.slider_tick_rate = parse_f64(v)?,
                        _ => {}
                    }
                }
            }
            "TimingPoints" => {
                let f: Vec<&str> = line.split(',').collect();
                if f.len() < 7 {
                    return Err(format!("bad TimingPoints line: `{line}`"));
                }
                map.timing_points.push(TimingPoint {
                    time: parse_f64(f[0])?,
                    beat_length: parse_f64(f[1])?,
                    meter: parse_u8(f[2]).unwrap_or(4),
                    uninherited: f[6].trim() == "1",
                });
            }
            "HitObjects" => {
                map.hit_objects.push(parse_hit_object(line)?);
            }
            // [Events], [Editor], [Colours], ... are ignored, exactly like
            // the legacy decoder ignores sections it does not understand.
            _ => {}
        }
    }

    if map.mode != 0 {
        return Err(format!(
            "only mode 0 (osu! standard) is supported, this map is mode {}",
            map.mode
        ));
    }
    if map.hit_objects.is_empty() {
        return Err("beatmap contains no hit objects".to_string());
    }
    // The legacy decoder sorts by start time; do the same so hand-written
    // maps do not have to be perfectly ordered.
    map.hit_objects.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap());
    Ok(map)
}

fn parse_hit_object(line: &str) -> Result<RawHitObject, String> {
    let f: Vec<&str> = line.split(',').collect();
    if f.len() < 5 {
        return Err(format!("bad HitObjects line: `{line}`"));
    }
    let x = parse_f64(f[0])?;
    let y = parse_f64(f[1])?;
    let time = parse_f64(f[2])?;
    let type_bits: u32 = f[3]
        .trim()
        .parse()
        .map_err(|_| format!("bad hit object type in `{line}`"))?;
    let hit_sound = parse_u8(f[4]).unwrap_or(0);

    let kind = if type_bits & 1 != 0 {
        RawKind::Circle
    } else if type_bits & 2 != 0 {
        RawKind::Slider
    } else if type_bits & 8 != 0 {
        RawKind::Spinner
    } else if type_bits & 128 != 0 {
        RawKind::Hold
    } else {
        return Err(format!("unknown hit object type {type_bits} in `{line}`"));
    };

    let mut obj = RawHitObject {
        x,
        y,
        time,
        kind,
        hit_sound,
        end_time: time,
        slider: None,
    };

    match kind {
        RawKind::Slider => {
            // x,y,time,type,hitSound,curveType|p1:p2|p3,slides,length,...
            if f.len() < 8 {
                return Err(format!("bad slider line: `{line}`"));
            }
            let mut parts = f[5].split('|');
            let curve_type = parts
                .next()
                .and_then(|s| s.trim().chars().next())
                .unwrap_or('L');
            let mut points = Vec::new();
            for p in parts {
                let p = p.trim();
                if p.is_empty() {
                    continue;
                }
                let mut xy = p.split(':');
                let px = parse_f64(xy.next().unwrap_or("0"))?;
                let py = parse_f64(xy.next().unwrap_or("0"))?;
                points.push((px, py));
            }
            obj.slider = Some(SliderParams {
                curve_type,
                points,
                slides: f[6].trim().parse().unwrap_or(1),
                length: parse_f64(f[7]).unwrap_or(0.0),
            });
        }
        RawKind::Spinner => {
            // x,y,time,type,hitSound,endTime
            if f.len() >= 6 {
                obj.end_time = parse_f64(f[5]).unwrap_or(time);
            }
        }
        RawKind::Hold => {
            if f.len() >= 6 {
                obj.end_time = parse_f64(f[5]).unwrap_or(time);
            }
        }
        RawKind::Circle => {}
    }
    Ok(obj)
}

/// Load and parse a `.osu` file from disk (native builds only; wasm has no
/// filesystem, so web builds use the built-in maps).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_osu_file(path: &str) -> Result<Beatmap, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read `{path}`: {e}"))?;
    parse_osu(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "osu file format, v14\n\
        \n\
        [General]\n\
        AudioFilename: song.mp3\n\
        Mode: 0\n\
        \n\
        [Metadata]\n\
        Title: Test Map\n\
        Artist: rust\n\
        Version: Hard\n\
        \n\
        [Difficulty]\n\
        HPDrainRate: 6\n\
        CircleSize: 4\n\
        OverallDifficulty: 7\n\
        ApproachRate: 8\n\
        SliderMultiplier: 1.4\n\
        SliderVelocity: 1\n\
        SliderTickRate: 1\n\
        \n\
        [TimingPoints]\n\
        0,500,4,2,0,100,1,0\n\
        10000,-100,4,2,0,100,0,0\n\
        \n\
        [HitObjects]\n\
        256,192,1000,1,0\n\
        100,100,2000,2,0,L|200:100,1,150\n\
        256,192,3000,8,0,5000\n";

    #[test]
    fn parses_metadata_and_difficulty() {
        let map = parse_osu(SAMPLE).unwrap();
        assert_eq!(map.title, "Test Map");
        assert_eq!(map.artist, "rust");
        assert_eq!(map.version, "Hard");
        assert_eq!(map.audio_file, "song.mp3");
        assert_eq!(map.hp_drain, 6.0);
        assert_eq!(map.circle_size, 4.0);
        assert_eq!(map.overall_difficulty, 7.0);
        assert_eq!(map.approach_rate, 8.0);
        assert_eq!(map.slider_multiplier, 1.4);
    }

    #[test]
    fn parses_timing_points_and_bpm() {
        let map = parse_osu(SAMPLE).unwrap();
        assert_eq!(map.timing_points.len(), 2);
        assert_eq!(map.bpm(), 120.0);
        assert_eq!(map.beat_length(), 500.0);
        assert!(!map.timing_points[1].uninherited);
    }

    #[test]
    fn parses_all_object_kinds() {
        let map = parse_osu(SAMPLE).unwrap();
        assert_eq!(map.hit_objects.len(), 3);
        assert_eq!(map.object_counts(), (1, 1, 1));
        assert_eq!(map.hit_objects[0].kind, RawKind::Circle);
        let slider = map.hit_objects[1].slider.as_ref().unwrap();
        assert_eq!(slider.curve_type, 'L');
        assert_eq!(slider.points, vec![(200.0, 100.0)]);
        assert_eq!(slider.slides, 1);
        assert_eq!(slider.length, 150.0);
        assert_eq!(map.hit_objects[2].kind, RawKind::Spinner);
        assert_eq!(map.hit_objects[2].end_time, 5000.0);
    }

    #[test]
    fn rejects_non_standard_modes() {
        let bad = SAMPLE.replace("Mode: 0", "Mode: 3");
        assert!(parse_osu(&bad).is_err());
    }

    #[test]
    fn rejects_empty_maps() {
        assert!(parse_osu("[HitObjects]\n").is_err());
    }

    #[test]
    fn parses_bezier_slider_points() {
        let text = "[HitObjects]\n256,192,1000,2,0,B|320:128|320:256,2,200\n";
        let map = parse_osu(text).unwrap();
        let slider = map.hit_objects[0].slider.as_ref().unwrap();
        assert_eq!(slider.curve_type, 'B');
        assert_eq!(slider.points, vec![(320.0, 128.0), (320.0, 256.0)]);
        assert_eq!(slider.slides, 2);
    }
}
