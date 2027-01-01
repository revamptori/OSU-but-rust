//! osu! but rust — the osu! standard ruleset ported from ppy/osu (C#) to Rust.
//!
//! Original: https://github.com/ppy/osu (`osu.Game.Rulesets.Osu`)
//! This port: pure-Rust game logic (`beatmap`, `hitobject`, `ruleset`,
//! `scoring`, `mods`, `game`) + macroquad rendering/audio (`render`, `audio`).
//!
//! Run: `cargo run --release`
//! Load a real beatmap: `cargo run --release -- --map path/to/map.osu`
//! Controls: mouse to aim, click / Z / X to hit, hold + rotate for spinners.

mod audio;
mod beatmap;
mod game;
mod hitobject;
mod maps;
mod mods;
mod render;
mod ruleset;
mod scoring;

use audio::SoundBank;
use beatmap::Beatmap;
use game::{GameState, InputState, Player, PLAYFIELD_H, PLAYFIELD_W};
use macroquad::prelude::*;
use mods::{ModKind, Mods};
use render::{draw_background, draw_button, draw_cursor, draw_game, draw_text_centered, Playfield, OSU_PINK, WHITE_SOFT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Menu,
    Playing,
    Results,
    Failed,
    Help,
}

struct App {
    screen: Screen,
    maps: Vec<Beatmap>,
    map_index: usize,
    mods: Mods,
    player: Option<Player>,
    sounds: Option<SoundBank>,
}

impl App {
    async fn start_play(&mut self) {
        let map = self.maps[self.map_index].clone();
        let player = Player::new(map.clone(), self.mods);
        let sounds = SoundBank::load(&map).await;
        sounds.play_music();
        self.player = Some(player);
        self.sounds = Some(sounds);
        self.screen = Screen::Playing;
    }

    fn stop_play(&mut self) {
        if let Some(sounds) = &self.sounds {
            sounds.stop_music();
        }
        self.player = None;
        self.sounds = None;
    }

    fn to_menu(&mut self) {
        self.stop_play();
        self.screen = Screen::Menu;
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "osu! but rust".to_owned(),
        window_width: 1280,
        window_height: 720,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    #[allow(unused_mut)]
    let mut maps = maps::builtin_maps();

    // Native builds can load a real .osu beatmap from disk:
    // `cargo run -- --map /path/to/map.osu`
    #[cfg(not(target_arch = "wasm32"))]
    {
        let args: Vec<String> = std::env::args().collect();
        let mut i = 0;
        while i < args.len() {
            if args[i] == "--map" {
                if let Some(path) = args.get(i + 1) {
                    match beatmap::load_osu_file(path) {
                        Ok(map) => {
                            eprintln!("loaded beatmap: {} - {}", map.artist, map.title);
                            maps.push(map);
                        }
                        Err(e) => eprintln!("failed to load beatmap `{path}`: {e}"),
                    }
                }
                i += 2;
            } else {
                i += 1;
            }
        }
    }

    let mut app = App {
        screen: Screen::Menu,
        maps,
        map_index: 0,
        mods: Mods::default(),
        player: None,
        sounds: None,
    };

    let mut prev_time = get_time();
    loop {
        let now = get_time();
        let dt_ms = ((now - prev_time) * 1000.0).min(50.0);
        prev_time = now;
        let mouse = mouse_position();
        let clicked = is_mouse_button_pressed(MouseButton::Left);
        let w = screen_width();
        let h = screen_height();
        let pf = Playfield::from_screen(w, h);

        match app.screen {
            Screen::Menu => {
                draw_background(0.0, 0.0);
                draw_text_centered("osu! but rust", w / 2.0, 110.0, 64.0, OSU_PINK);
                draw_text_centered(
                    "the osu! standard ruleset, ported from ppy/osu to Rust",
                    w / 2.0,
                    150.0,
                    22.0,
                    WHITE_SOFT,
                );

                // Map selector.
                let map = &app.maps[app.map_index];
                let (c, s, sp) = map.object_counts();
                draw_text_centered(
                    &format!("{} - {} [{}]", map.artist, map.title, map.version),
                    w / 2.0,
                    220.0,
                    30.0,
                    WHITE_SOFT,
                );
                draw_text_centered(
                    &format!(
                        "{:.0} BPM  CS{:.0} AR{:.0} OD{:.0} HP{:.0}   {} circles, {} sliders, {} spinners",
                        map.bpm(),
                        map.circle_size,
                        map.approach_rate,
                        map.overall_difficulty,
                        map.hp_drain,
                        c,
                        s,
                        sp
                    ),
                    w / 2.0,
                    255.0,
                    20.0,
                    WHITE_SOFT,
                );
                if draw_button("<", w / 2.0 - 330.0, 200.0, 50.0, 50.0, mouse, clicked, false) {
                    app.map_index = (app.map_index + app.maps.len() - 1) % app.maps.len();
                }
                if draw_button(">", w / 2.0 + 280.0, 200.0, 50.0, 50.0, mouse, clicked, false) {
                    app.map_index = (app.map_index + 1) % app.maps.len();
                }

                // Mods.
                draw_text_centered("mods", w / 2.0, 320.0, 24.0, OSU_PINK);
                for (i, kind) in ModKind::ALL.iter().enumerate() {
                    let x = w / 2.0 - 220.0 + i as f32 * 115.0;
                    let active = match kind {
                        ModKind::HardRock => app.mods.hard_rock,
                        ModKind::Easy => app.mods.easy,
                        ModKind::Hidden => app.mods.hidden,
                        ModKind::NoFail => app.mods.no_fail,
                    };
                    if draw_button(kind.code(), x, 335.0, 100.0, 44.0, mouse, clicked, active) {
                        app.mods.toggle(*kind);
                    }
                }

                // Play / Help.
                if draw_button("play", w / 2.0 - 110.0, 420.0, 220.0, 56.0, mouse, clicked, false) {
                    app.start_play().await;
                }
                if draw_button("how to play", w / 2.0 - 110.0, 490.0, 220.0, 44.0, mouse, clicked, false) {
                    app.screen = Screen::Help;
                }
                draw_text_centered(
                    "click / Z / X to hit  -  hold and rotate for spinners  -  Esc to quit",
                    w / 2.0,
                    h - 30.0,
                    18.0,
                    WHITE_SOFT,
                );
                if is_key_pressed(KeyCode::Enter) {
                    app.start_play().await;
                }
            }

            Screen::Help => {
                draw_background(0.0, 0.0);
                draw_text_centered("how to play", w / 2.0, 100.0, 48.0, OSU_PINK);
                let lines = [
                    "Move the mouse to aim. Click, or press Z / X, to hit objects",
                    "when the approach circle closes in on them.",
                    "",
                    "Circles: click them on time (300 / 100 / 50 by timing).",
                    "Sliders: click the head, then follow the ball to the end.",
                    "  Keep the cursor on the ball or the slider breaks.",
                    "Spinners: hold the mouse and rotate around the centre.",
                    "",
                    "Don't let the health bar empty or you fail.",
                    "Esc during a play quits back to the menu.",
                ];
                for (i, line) in lines.iter().enumerate() {
                    draw_text_centered(line, w / 2.0, 180.0 + i as f32 * 34.0, 22.0, WHITE_SOFT);
                }
                if draw_button("back", w / 2.0 - 80.0, h - 110.0, 160.0, 48.0, mouse, clicked, false) {
                    app.screen = Screen::Menu;
                }
                if is_key_pressed(KeyCode::Escape) {
                    app.screen = Screen::Menu;
                }
            }

            Screen::Playing => {
                let pf_mouse = pf.to_playfield(mouse.0, mouse.1);
                let pressed = clicked
                    || is_key_pressed(KeyCode::Z)
                    || is_key_pressed(KeyCode::X);
                let down = is_mouse_button_down(MouseButton::Left)
                    || is_key_down(KeyCode::Z)
                    || is_key_down(KeyCode::X);
                let input = InputState {
                    mouse: pf_mouse,
                    mouse_down: down,
                    mouse_pressed: pressed,
                };

                if is_key_pressed(KeyCode::Escape) {
                    app.to_menu();
                } else if let Some(player) = &mut app.player {
                    player.update(dt_ms, &input);
                    // Drain hitsounds queued by the update.
                    let events: Vec<_> = player.sounds.drain(..).collect();
                    if let Some(sounds) = &app.sounds {
                        for e in events {
                            sounds.play(e);
                        }
                    }
                    match player.state {
                        GameState::Failed => {
                            if let Some(sounds) = &app.sounds {
                                sounds.stop_music();
                            }
                            app.screen = Screen::Failed;
                        }
                        GameState::Complete => {
                            if let Some(sounds) = &app.sounds {
                                sounds.stop_music();
                            }
                            app.screen = Screen::Results;
                        }
                        GameState::Playing => {}
                    }
                }

                if app.screen == Screen::Playing {
                    if let Some(player) = &app.player {
                        let beat_ms = player.beatmap.beat_length();
                        draw_background(player.time, beat_ms);
                        draw_game(player, &pf);
                        draw_cursor(mouse, down, &pf);
                    }
                }
            }

            Screen::Results | Screen::Failed => {
                let failed = app.screen == Screen::Failed;
                draw_background(0.0, 0.0);
                if let Some(player) = &app.player {
                    let rank = player.rank();
                    let rank_color = match rank {
                        ruleset::Rank::XH | ruleset::Rank::X => Color { r: 1.0, g: 0.84, b: 0.0, a: 1.0 },
                        ruleset::Rank::SH | ruleset::Rank::S => Color { r: 1.0, g: 0.75, b: 0.8, a: 1.0 },
                        ruleset::Rank::A => Color { r: 0.4, g: 1.0, b: 0.4, a: 1.0 },
                        ruleset::Rank::B => Color { r: 0.4, g: 0.7, b: 1.0, a: 1.0 },
                        ruleset::Rank::C => Color { r: 1.0, g: 0.6, b: 0.3, a: 1.0 },
                        ruleset::Rank::D | ruleset::Rank::F => Color { r: 0.8, g: 0.3, b: 0.3, a: 1.0 },
                    };
                    draw_text_centered(
                        if failed { "FAILED" } else { "results" },
                        w / 2.0,
                        90.0,
                        48.0,
                        if failed { Color::new(0.9, 0.2, 0.3, 1.0) } else { OSU_PINK },
                    );
                    draw_text_centered(rank.letter(), w / 2.0, 210.0, 110.0, rank_color);
                    let c = player.score.counts;
                    let lines = [
                        format!("score: {:08}", player.score.score),
                        format!("accuracy: {:.2}%", player.accuracy()),
                        format!("max combo: {}x", player.score.max_combo),
                        format!("300: {}   100: {}   50: {}   miss: {}", c.c300, c.c100, c.c50, c.miss),
                        format!("slider breaks: {}", player.score.slider_breaks),
                    ];
                    if !app.mods.codes().is_empty() {
                        // (shown in the mods line below)
                    }
                    for (i, line) in lines.iter().enumerate() {
                        draw_text_centered(line, w / 2.0, 300.0 + i as f32 * 36.0, 26.0, WHITE_SOFT);
                    }
                    let mods_line = if app.mods.codes().is_empty() {
                        "no mods".to_string()
                    } else {
                        format!("mods: {}", app.mods.codes())
                    };
                    draw_text_centered(&mods_line, w / 2.0, 300.0 + 5.0 * 36.0, 22.0, OSU_PINK);
                }
                if draw_button("retry", w / 2.0 - 230.0, h - 110.0, 200.0, 52.0, mouse, clicked, false) {
                    app.start_play().await;
                }
                if draw_button("menu", w / 2.0 + 30.0, h - 110.0, 200.0, 52.0, mouse, clicked, false) {
                    app.to_menu();
                }
                if is_key_pressed(KeyCode::Enter) {
                    app.start_play().await;
                }
                if is_key_pressed(KeyCode::Escape) {
                    app.to_menu();
                }
            }
        }

        next_frame().await;
    }
}

// Keep the playfield constants referenced for documentation purposes.
#[allow(dead_code)]
const _PLAYFIELD_DOC: (f64, f64) = (PLAYFIELD_W, PLAYFIELD_H);
