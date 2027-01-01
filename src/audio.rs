//! Audio: hitsounds and music, generated procedurally.
//!
//! The original client ships with skin hitsounds (`hit300.wav`, ...) and
//! each beatmap carries its own song file. This port cannot redistribute
//! copyrighted songs or skins, so both are synthesised in code:
//! - hitsounds are short sine blips with an exponential decay envelope,
//! - the "song" is a chiptune loop generated from the beatmap's BPM and
//!   length (kick on beats, hats off-beat, bass + lead in A minor).
//!
//! Sounds are encoded as 16-bit PCM WAV in memory and loaded with
//! macroquad's `load_sound_from_bytes`, which works on native and wasm.

use crate::beatmap::Beatmap;
use crate::game::SoundEvent;
use macroquad::audio::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
};

pub const SAMPLE_RATE: u32 = 22050;

/// Encode mono 16-bit PCM samples as a WAV file.
pub fn encode_wav(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

fn sine(phase: f64) -> f64 {
    (phase * 2.0 * std::f64::consts::PI).sin()
}

/// A short pitched blip with exponential decay, for hitsounds.
pub fn make_blip(freq: f32, duration_ms: f64, volume: f32) -> Vec<u8> {
    let n = (SAMPLE_RATE as f64 * duration_ms / 1000.0) as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let env = (-t * 18.0).exp();
        let v = sine(freq as f64 * t) * 0.7 + sine(freq as f64 * 2.0 * t) * 0.3;
        samples.push((v * env * volume as f64 * 32767.0).clamp(-32767.0, 32767.0) as i16);
    }
    encode_wav(&samples, SAMPLE_RATE)
}

/// A low thud for misses and slider breaks.
pub fn make_thud() -> Vec<u8> {
    let n = (SAMPLE_RATE as f64 * 0.18) as usize;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let freq = 160.0 - 80.0 * t / 0.18;
        let env = (-t * 22.0).exp();
        samples.push((sine(freq * t) * env * 0.8 * 32767.0).clamp(-32767.0, 32767.0) as i16);
    }
    encode_wav(&samples, SAMPLE_RATE)
}

/// A tiny click for slider ticks.
pub fn make_tick() -> Vec<u8> {
    make_blip(1800.0, 30.0, 0.35)
}

/// A higher click for spinner ticks.
pub fn make_spinner_tick() -> Vec<u8> {
    make_blip(2400.0, 25.0, 0.4)
}

/// Generate the chiptune "song" for a beatmap: kick on every beat, hats
/// on off-beats, a bass line and a pentatonic lead, all in A minor and
/// locked to the map's BPM. Length matches the map (+2s tail).
pub fn make_music(beatmap: &Beatmap) -> Vec<u8> {
    let bpm = if beatmap.bpm() > 20.0 { beatmap.bpm() } else { 120.0 };
    let beat_ms = 60000.0 / bpm;
    let duration_ms = beatmap.end_time() + 2000.0;
    let total = (SAMPLE_RATE as f64 * duration_ms / 1000.0) as usize;
    let mut samples = vec![0f64; total];

    // A minor pentatonic, two octaves. Frequencies in Hz.
    let scale = [
        220.0, 261.63, 293.66, 329.63, 392.0, 440.0, 523.25, 587.33, 659.25, 783.99, 880.0,
    ];
    // Lead melody: scale degrees over 16 beats, looped.
    let melody = [0usize, 2, 4, 4, 5, 4, 2, 1, 0, 2, 4, 6, 5, 4, 2, 1];
    // Bass: root notes per 4 beats (A, F, C, G in scale degrees).
    let bass_roots = [0usize, 5, 2, 4];

    let mut noise_state: u32 = 0x12345678;
    let mut next_noise = move || {
        noise_state ^= noise_state << 13;
        noise_state ^= noise_state >> 17;
        noise_state ^= noise_state << 5;
        (noise_state as f64 / u32::MAX as f64) * 2.0 - 1.0
    };

    for i in 0..total {
        let t_ms = i as f64 / SAMPLE_RATE as f64 * 1000.0;
        let beat = t_ms / beat_ms;
        let beat_phase = beat.fract();
        let mut v = 0.0;

        // Kick: pitch-dropping sine at the start of each beat.
        if beat_phase < 0.25 {
            let t = beat_phase * beat_ms / 1000.0;
            let freq = 150.0 - 100.0 * (t / (beat_ms / 1000.0 * 0.25));
            v += sine(freq * t) * (-t * 14.0).exp() * 0.9;
        }
        // Hat: noise burst on off-beats.
        let off = (beat + 0.5).fract();
        if off < 0.08 {
            let t = off * beat_ms / 1000.0;
            v += next_noise() * (-t * 60.0).exp() * 0.18;
        }
        // Bass: square-ish wave, eighth notes, root per bar.
        let bar = (beat / 4.0).floor() as usize;
        let root = bass_roots[bar % bass_roots.len()];
        let bass_freq = scale[root] / 2.0;
        let eighth_phase = (beat * 2.0).fract();
        if eighth_phase < 0.9 {
            let t = eighth_phase * (beat_ms / 2.0) / 1000.0;
            let s = sine(bass_freq * t);
            v += s.signum() * 0.12 * (-t * 6.0).exp();
        }
        // Lead: triangle wave on beats, melody pattern.
        let step = (beat.floor() as usize) % melody.len();
        let lead_freq = scale[melody[step]];
        if beat_phase < 0.95 {
            let t = beat_phase * beat_ms / 1000.0;
            let tri = (sine(lead_freq * t) * 2.0 / std::f64::consts::PI)
                .asin()
                .clamp(-1.0, 1.0);
            v += tri * 0.22 * (-t * 3.0).exp();
        }

        samples[i] = v.clamp(-1.0, 1.0);
    }

    let pcm: Vec<i16> = samples
        .iter()
        .map(|s| (s * 32767.0 * 0.7) as i16)
        .collect();
    encode_wav(&pcm, SAMPLE_RATE)
}

/// All sounds for a play, loaded once. Port of the original's
/// `AudioManager` + skin hitsound lookup.
pub struct SoundBank {
    pub hit300: Sound,
    pub hit100: Sound,
    pub hit50: Sound,
    pub miss: Sound,
    pub tick: Sound,
    pub spinner_tick: Sound,
    pub music: Sound,
}

impl SoundBank {
    pub async fn load(beatmap: &Beatmap) -> SoundBank {
        let hit300 = load_sound_from_bytes(&make_blip(880.0, 120.0, 0.8))
            .await
            .expect("hit300 sound");
        let hit100 = load_sound_from_bytes(&make_blip(660.0, 120.0, 0.7))
            .await
            .expect("hit100 sound");
        let hit50 = load_sound_from_bytes(&make_blip(440.0, 120.0, 0.6))
            .await
            .expect("hit50 sound");
        let miss = load_sound_from_bytes(&make_thud()).await.expect("miss sound");
        let tick = load_sound_from_bytes(&make_tick()).await.expect("tick sound");
        let spinner_tick = load_sound_from_bytes(&make_spinner_tick())
            .await
            .expect("spinner tick sound");
        let music = load_sound_from_bytes(&make_music(beatmap))
            .await
            .expect("music sound");
        set_sound_volume(&music, 0.5);
        SoundBank {
            hit300,
            hit100,
            hit50,
            miss,
            tick,
            spinner_tick,
            music,
        }
    }

    pub fn play(&self, event: SoundEvent) {
        let params = || PlaySoundParams {
            looped: false,
            volume: 1.0,
        };
        match event {
            SoundEvent::Hit300 => play_sound(&self.hit300, params()),
            SoundEvent::Hit100 => play_sound(&self.hit100, params()),
            SoundEvent::Hit50 => play_sound(&self.hit50, params()),
            SoundEvent::Miss | SoundEvent::SliderBreak => play_sound(&self.miss, params()),
            SoundEvent::SliderTick | SoundEvent::SliderRepeat => play_sound(&self.tick, params()),
            SoundEvent::SpinnerTick => play_sound(&self.spinner_tick, params()),
        }
    }

    pub fn play_music(&self) {
        play_sound(
            &self.music,
            PlaySoundParams {
                looped: true,
                volume: 1.0,
            },
        );
    }

    pub fn stop_music(&self) {
        stop_sound(&self.music);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_is_valid() {
        let wav = encode_wav(&[0, 1000, -1000], 22050);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 6);
    }

    #[test]
    fn blip_has_expected_length() {
        let wav = make_blip(880.0, 100.0, 0.8);
        // 100ms at 22050Hz = 2205 samples = 4410 bytes + 44 header.
        assert_eq!(wav.len(), 44 + 2205 * 2);
    }

    #[test]
    fn music_length_matches_map() {
        use crate::beatmap::parse_osu;
        let map = parse_osu(
            "[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n256,192,1000,1,0\n",
        )
        .unwrap();
        let wav = make_music(&map);
        // end_time 1000 + 2000 tail = 3s of audio.
        assert!(wav.len() > 44 + 22050 * 3 * 2 / 2);
    }
}
