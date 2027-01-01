# OSU-but-rust

**osu! standard, ported from [ppy/osu](https://github.com/ppy/osu) (C#) to Rust.**

A playable rhythm game: hit circles, sliders and spinners on a 512×384
playfield, with the original client's timing windows, scoring, health
drain, accuracy and ranks — plus real `.osu` beatmap support, so you can
play actual osu! maps.

![CI](https://github.com/revamptori/OSU-but-rust/actions/workflows/rust.yml/badge.svg)

## Run it

```sh
cargo run --release
```

Play a real beatmap downloaded from the osu! website:

```sh
cargo run --release -- --map path/to/map.osu
# or the bundled sample:
cargo run --release -- --map maps/sample.osu
```

Prebuilt Linux binaries (`osu-but-rust-linux` for x86-64 and
`osu-but-rust-linux-arm64` for ARM64/aarch64) are available as GitHub
Actions artifacts. To cross-build ARM64 from an x86-64 host yourself:

```sh
sudo apt-get install gcc-aarch64-linux-gnu
rustup target add aarch64-unknown-linux-gnu
CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
  cargo build --release --target aarch64-unknown-linux-gnu
```

Web build (wasm): see the `osu-but-rust-web` artifact in GitHub Actions,
or build it yourself:

```sh
rustup target add wasm32-unknown-unknown
cargo build --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/debug/osu-but-rust.wasm web/index.wasm
cp index.html web/
# serve web/ over HTTP (e.g. python3 -m http.server -d web)
```

## Controls

| Input | Action |
|---|---|
| Mouse | Aim |
| Click / `Z` / `X` | Hit circles, slider heads |
| Hold + rotate mouse | Spin spinners |
| `Enter` | Play / retry |
| `Esc` | Back to menu |

## How it maps to ppy/osu

| ppy/osu (C#) | This port (Rust) |
|---|---|
| `osu.Game/Beatmaps/Formats/LegacyBeatmapDecoder.cs` | `src/beatmap.rs` — `.osu` parser (General/Metadata/Difficulty/TimingPoints/HitObjects) |
| `osu.Game.Rulesets.Osu/Objects/{HitCircle,Slider,Spinner}.cs` | `src/hitobject.rs` — `PlayObject`, slider paths (`L`/`B`/`C`/`S` curves, bezier/catmull-rom/perfect-circle sampling) |
| `osu.Game/Rulesets/Objects/.../SliderPath` | `SliderPath::sample` / `point_at_progress` |
| `osu.Game.Rulesets.Osu/OsuRuleset.cs` | `src/ruleset.rs` — CS→radius, AR→preempt, OD→hit windows |
| `.../Scoring/OsuHitWindows.cs` | `hit_windows`: `80-6·OD`, `140-8·OD`, `200-10·OD` |
| `.../Scoring/OsuScoreProcessor.cs` + `OsuScoreMultiplierCalculatorV2` | `src/scoring.rs` — 300/100/50, ticks 10, repeats 30, combo multiplier `1 + combo·(1+0.1·OD)/25` |
| `.../Scoring/OsuHealthProcessor.cs` | `HealthProcessor` (linear drain approximation, see below) |
| `.../Judgements/*` | `HitResult`, `Counts`, accuracy `(6·300+2·100+50)/(6·total)` |
| `.../Mods/OsuMod{HardRock,Easy,Hidden,NoFail}.cs` | `src/mods.rs` — HR/EZ scale CS/AR/OD/HP, HD hides approach circles, NF disables failing |
| `osu.Game/Screens/Play/Player.cs` + `OsuDrawableRuleset` | `src/game.rs` — `Player::update`, hit detection, slider follow/break, spinner rotation |
| `.../Objects/Drawables/*`, `.../Skinning/`, `.../HUD/` | `src/render.rs` — procedural skin (no `hitcircle.png` etc. needed) |
| `osu.Game/Audio` + skin hitsounds + map song | `src/audio.rs` — hitsounds and a chiptune "song" synthesised from the map's BPM |
| `osu.Game.Rulesets.Osu` (standard only) | mode 0 only; taiko/catch/mania maps are rejected at parse time |

## What's intentionally simplified

A faithful oneshot port, not a 1:1 clone of a ~10M-line codebase:

- **Health drain** is a tuned linear approximation of the original's
  time/combo-based drain curve.
- **Slider accuracy** counts head + tail (ticks/repeats give score and
  combo but no accuracy count); a completed slider counts as a 300.
- **Stacking** (v1 stack leniency for overlapping objects) is not
  implemented; objects are judged in time order.
- **Mods** are HR/EZ/HD/NF only. DT/HT/NC/DC need playback-rate control,
  which macroquad's audio backend doesn't expose.
- **Skins, storyboards, videos, replays, online scores** are out of
  scope. Rendering is procedural, in the default skin's style.
- **Music** is generated in code (kick/hats/bass/lead at the map's BPM)
  because copyrighted songs can't be redistributed. Timing is driven by
  the game clock, so it stays in sync with the beatmap.
- **Pause** quits to the menu (the generated song can't be seeked).

## Tests

All game logic is pure Rust (no window needed) and unit-tested:

```sh
cargo test
```

Parser, slider-curve math, ruleset formulas, scoring/health, mods, and
full simulated plays (hit, miss, slider follow/break, spinner, complete)
are covered.
