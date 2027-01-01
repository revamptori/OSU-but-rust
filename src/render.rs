//! Rendering. Port of `osu.Game.Rulesets.Osu/Objects/Drawables/*`,
//! `.../Skinning/` and the HUD in `.../HUD/` from ppy/osu.
//!
//! The original draws textured skin sprites (`hitcircle.png`,
//! `approachcircle.png`, `reversearrow.png`, ...). This port draws the
//! same shapes procedurally with macroquad primitives — white circles
//! with a dark ring and number, pink approach rings, slider bodies with
//! reverse arrows, a follow ball, and a spinner disc — so no skin assets
//! are needed. Colours follow the default osu! look: pink `#ED4B9E` on
//! a dark background.

use crate::game::{Player, PLAYFIELD_H, PLAYFIELD_W};
use crate::hitobject::{PlayKind, PlayObject};
use macroquad::prelude::*;

pub const OSU_PINK: Color = Color { r: 0.929, g: 0.294, b: 0.620, a: 1.0 };
pub const OSU_PINK_DARK: Color = Color { r: 0.55, g: 0.12, b: 0.35, a: 1.0 };
pub const BG_TOP: Color = Color { r: 0.16, g: 0.03, b: 0.10, a: 1.0 };
pub const BG_BOTTOM: Color = Color { r: 0.02, g: 0.01, b: 0.03, a: 1.0 };
pub const PLAYFIELD_BG: Color = Color { r: 0.07, g: 0.07, b: 0.09, a: 1.0 };
pub const WHITE_SOFT: Color = Color { r: 0.95, g: 0.95, b: 0.97, a: 1.0 };

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: 1.0,
    }
}

/// Maps the 512x384 playfield onto the window, preserving aspect ratio.
/// Port of the playfield scaling in `OsuPlayfield`.
#[derive(Debug, Clone, Copy)]
pub struct Playfield {
    pub scale: f32,
    pub offset_x: f32,
    pub offset_y: f32,
}

impl Playfield {
    pub fn from_screen(w: f32, h: f32) -> Playfield {
        let scale = (w / PLAYFIELD_W as f32).min(h / PLAYFIELD_H as f32);
        Playfield {
            scale,
            offset_x: (w - PLAYFIELD_W as f32 * scale) / 2.0,
            offset_y: (h - PLAYFIELD_H as f32 * scale) / 2.0,
        }
    }

    pub fn to_screen(&self, x: f64, y: f64) -> (f32, f32) {
        (
            self.offset_x + x as f32 * self.scale,
            self.offset_y + y as f32 * self.scale,
        )
    }

    pub fn to_playfield(&self, x: f32, y: f32) -> (f64, f64) {
        (
            ((x - self.offset_x) / self.scale) as f64,
            ((y - self.offset_y) / self.scale) as f64,
        )
    }

    pub fn radius(&self, r: f64) -> f32 {
        r as f32 * self.scale
    }

    pub fn rect(&self) -> (f32, f32, f32, f32) {
        (
            self.offset_x,
            self.offset_y,
            PLAYFIELD_W as f32 * self.scale,
            PLAYFIELD_H as f32 * self.scale,
        )
    }
}

/// Draw text centred at (cx, cy). macroquad's default font has no
/// metrics API we want to depend on, so width is estimated.
pub fn draw_text_centered(text: &str, cx: f32, cy: f32, font_size: f32, color: Color) {
    let width = text.len() as f32 * font_size * 0.58;
    draw_text(text, cx - width / 2.0, cy + font_size * 0.35, font_size, color);
}

pub fn draw_background(time_ms: f64, beat_ms: f64) {
    let w = screen_width();
    let h = screen_height();
    // Vertical gradient in bands.
    let bands = 24;
    for i in 0..bands {
        let t = i as f32 / (bands - 1) as f32;
        let y = h * i as f32 / bands as f32;
        draw_rectangle(0.0, y, w, h / bands as f32 + 1.0, lerp_color(BG_TOP, BG_BOTTOM, t));
    }
    // Beat pulse: a faint expanding ring from the centre each beat.
    if beat_ms > 0.0 {
        let phase = (time_ms % beat_ms) / beat_ms;
        let r = (phase as f32) * w * 0.6;
        let a = (1.0 - phase as f32) * 0.10;
        draw_circle_lines(w / 2.0, h / 2.0, r, 2.0, with_alpha(OSU_PINK, a));
    }
}

fn draw_hit_circle(obj: &PlayObject, time: f64, pf: &Playfield, number: usize, hidden: bool) {
    let alpha = obj.alpha(time) as f32;
    if alpha <= 0.0 {
        return;
    }
    let (cx, cy) = pf.to_screen(obj.x, obj.y);
    let r = pf.radius(obj.radius);

    // Approach circle: shrinks from 4x to 1x as the hit time approaches.
    if !hidden {
        let progress = obj.approach_progress(time) as f32;
        let approach_r = r * (4.0 - 3.0 * progress);
        draw_circle_lines(cx, cy, approach_r, 2.0 * pf.scale, with_alpha(OSU_PINK, alpha * 0.9));
    }

    // Body: white disc, dark ring, pink inner ring, number.
    draw_circle(cx, cy, r, with_alpha(WHITE_SOFT, alpha));
    draw_circle_lines(cx, cy, r, 3.0 * pf.scale, with_alpha(BLACK, alpha));
    draw_circle_lines(cx, cy, r * 0.82, 2.0 * pf.scale, with_alpha(OSU_PINK, alpha));
    draw_text_centered(
        &format!("{}", number),
        cx,
        cy,
        r * 0.9,
        with_alpha(BLACK, alpha),
    );
}

fn draw_slider(obj: &PlayObject, time: f64, pf: &Playfield, hidden: bool) {
    let path = match &obj.path {
        Some(p) => p,
        None => return,
    };
    let alpha = obj.alpha(time) as f32;
    if alpha <= 0.0 {
        return;
    }
    let r = pf.radius(obj.radius);

    // Approach circle on the head.
    if !hidden {
        let progress = obj.approach_progress(time) as f32;
        let (hx, hy) = pf.to_screen(obj.x, obj.y);
        draw_circle_lines(
            hx,
            hy,
            r * (4.0 - 3.0 * progress),
            2.0 * pf.scale,
            with_alpha(OSU_PINK, alpha * 0.9),
        );
    }

    // Body: thick polyline along the sampled path.
    let body = with_alpha(OSU_PINK, alpha * 0.55);
    let edge = with_alpha(WHITE_SOFT, alpha * 0.9);
    for w in path.points.windows(2) {
        let (x1, y1) = pf.to_screen(w[0].0, w[0].1);
        let (x2, y2) = pf.to_screen(w[1].0, w[1].1);
        draw_line(x1, y1, x2, y2, r * 2.0, body);
    }
    for w in path.points.windows(2) {
        let (x1, y1) = pf.to_screen(w[0].0, w[0].1);
        let (x2, y2) = pf.to_screen(w[1].0, w[1].1);
        draw_line(x1, y1, x2, y2, r * 2.0, body);
        let _ = edge;
    }
    // Outline: two thin lines offset along the path is expensive; draw
    // the head and tail rings instead, like the default skin.
    let (hx, hy) = pf.to_screen(obj.x, obj.y);
    draw_circle_lines(hx, hy, r, 2.5 * pf.scale, with_alpha(WHITE_SOFT, alpha));
    let tail = path.points.last().copied().unwrap_or((obj.x, obj.y));
    let (tx, ty) = pf.to_screen(tail.0, tail.1);
    draw_circle_lines(tx, ty, r, 2.5 * pf.scale, with_alpha(WHITE_SOFT, alpha));

    // Reverse arrows at each repeat point (small triangles).
    for pass in 1..obj.slides {
        let d = pass as f64 * path.total_length;
        let (px, py) = path.sample(d);
        let (sx, sy) = pf.to_screen(px, py);
        let rr = r * 0.55;
        let col = with_alpha(WHITE_SOFT, alpha);
        draw_line(sx, sy - rr, sx + rr, sy + rr, 2.0 * pf.scale, col);
        draw_line(sx + rr, sy + rr, sx - rr, sy + rr, 2.0 * pf.scale, col);
        draw_line(sx - rr, sy + rr, sx, sy - rr, 2.0 * pf.scale, col);
    }
}

fn draw_spinner(player: &Player, obj: &PlayObject, time: f64, pf: &Playfield) {
    let alpha = obj.alpha(time) as f32;
    if alpha <= 0.0 {
        return;
    }
    let (cx, cy) = pf.to_screen(256.0, 192.0);
    let r = pf.radius(100.0);

    draw_circle(cx, cy, r, with_alpha(PLAYFIELD_BG, alpha));
    draw_circle_lines(cx, cy, r, 3.0 * pf.scale, with_alpha(OSU_PINK, alpha));
    draw_circle_lines(cx, cy, r * 0.6, 2.0 * pf.scale, with_alpha(WHITE_SOFT, alpha * 0.7));

    // Rotating spokes.
    let rot = player.spinner_rotation as f32;
    for i in 0..4 {
        let a = rot + i as f32 * std::f32::consts::PI / 2.0;
        draw_line(
            cx,
            cy,
            cx + (r * 0.6) * a.cos(),
            cy + (r * 0.6) * a.sin(),
            2.0 * pf.scale,
            with_alpha(WHITE_SOFT, alpha * 0.8),
        );
    }

    // Progress arc.
    let progress = player.spinner_progress as f32;
    let steps = 40;
    let done = (progress * steps as f32) as usize;
    for i in 0..done {
        let a1 = -std::f32::consts::PI / 2.0 + (i as f32 / steps as f32) * std::f32::consts::PI * 2.0;
        let a2 = -std::f32::consts::PI / 2.0 + ((i + 1) as f32 / steps as f32) * std::f32::consts::PI * 2.0;
        draw_line(
            cx + r * 1.08 * a1.cos(),
            cy + r * 1.08 * a1.sin(),
            cx + r * 1.08 * a2.cos(),
            cy + r * 1.08 * a2.sin(),
            4.0 * pf.scale,
            with_alpha(OSU_PINK, alpha),
        );
    }
    draw_text_centered("SPIN!", cx, cy - r * 1.25, r * 0.35, with_alpha(WHITE_SOFT, alpha));
}

/// Draw the whole playfield for the current frame.
pub fn draw_game(player: &Player, pf: &Playfield) {
    let time = player.time;
    let (px, py, pw, ph) = pf.rect();
    draw_rectangle(px, py, pw, ph, PLAYFIELD_BG);
    draw_rectangle_lines(px, py, pw, ph, 2.0, OSU_PINK_DARK);

    // Object numbers (combo-order numbers on circles, like the skin).
    let mut number = 0usize;
    for obj in &player.objects {
        if obj.judged {
            // Hit/miss effect: expanding ring that fades out.
            if let Some(at) = obj.judged_at {
                let dt = time - at;
                if dt < 300.0 {
                    let t = (dt / 300.0) as f32;
                    let (cx, cy) = pf.to_screen(obj.x, obj.y);
                    let col = if obj.was_hit { OSU_PINK } else { GRAY };
                    draw_circle_lines(
                        cx,
                        cy,
                        pf.radius(obj.radius) * (1.0 + t * 1.5),
                        3.0 * pf.scale,
                        with_alpha(col, 1.0 - t),
                    );
                }
            }
            continue;
        }
        if time < obj.spawn_time() {
            continue;
        }
        number += 1;
        match obj.kind {
            PlayKind::Circle => draw_hit_circle(obj, time, pf, number, player.mods.hidden),
            PlayKind::Slider => draw_slider(obj, time, pf, player.mods.hidden),
            PlayKind::Spinner => draw_spinner(player, obj, time, pf),
        }
    }

    // Follow ball for the active slider.
    if let Some(idx) = player.active_slider {
        if let Some((ball, _)) = player.objects[idx].slider_ball(time) {
            let (bx, by) = pf.to_screen(ball.0, ball.1);
            let r = pf.radius(player.objects[idx].radius);
            let col = if player.slider_broken { GRAY } else { WHITE };
            draw_circle(bx, by, r, col);
            draw_circle_lines(bx, by, r, 3.0 * pf.scale, OSU_PINK);
        }
    }

    draw_hud(player, pf);
}

fn draw_hud(player: &Player, pf: &Playfield) {
    let w = screen_width();
    let h = screen_height();
    let fs = 28.0;

    // Health bar (top centre).
    let bar_w = w * 0.4;
    let bar_x = (w - bar_w) / 2.0;
    let bar_y = 16.0;
    draw_rectangle(bar_x, bar_y, bar_w, 18.0, with_alpha(BLACK, 0.6));
    draw_rectangle(bar_x, bar_y, bar_w * player.health.health as f32 / 100.0, 18.0, OSU_PINK);
    draw_rectangle_lines(bar_x, bar_y, bar_w, 18.0, 2.0, WHITE_SOFT);

    // Score (top right), accuracy (top left), combo (bottom right).
    draw_text(&format!("{:08}", player.score.score), w - 190.0, 40.0, fs, WHITE_SOFT);
    draw_text(
        &format!("{:.2}%", player.accuracy()),
        20.0,
        40.0,
        fs,
        WHITE_SOFT,
    );
    if player.score.combo > 1 {
        let combo_fs = 44.0;
        let text = format!("{}x", player.score.combo);
        draw_text(&text, w - 120.0, h - 30.0, combo_fs, OSU_PINK);
    }

    // Song progress bar (bottom).
    draw_rectangle(0.0, h - 6.0, w, 6.0, with_alpha(BLACK, 0.6));
    draw_rectangle(0.0, h - 6.0, w * player.progress() as f32, 6.0, OSU_PINK);

    // Key flash lights (bottom left): Z and X.
    let flash = player.key_flash as f32;
    let lit = with_alpha(OSU_PINK, 0.3 + 0.7 * flash);
    draw_rectangle(20.0, h - 70.0, 60.0, 50.0, lit);
    draw_rectangle_lines(20.0, h - 70.0, 60.0, 50.0, 2.0, WHITE_SOFT);
    draw_text_centered("Z", 50.0, h - 45.0, 28.0, WHITE_SOFT);
    draw_rectangle(90.0, h - 70.0, 60.0, 50.0, lit);
    draw_rectangle_lines(90.0, h - 70.0, 60.0, 50.0, 2.0, WHITE_SOFT);
    draw_text_centered("X", 120.0, h - 45.0, 28.0, WHITE_SOFT);

    // Playfield border pulse when the player is failing.
    if player.health.health < 25.0 {
        let (px, py, pw, ph) = pf.rect();
        let a = 0.4 + 0.3 * ((player.time / 200.0).sin() as f32);
        draw_rectangle_lines(px, py, pw, ph, 3.0, with_alpha(RED, a));
    }
}

/// The custom cursor: pink ring + dot, expanding on click.
/// Port of `OsuCursor` / the default skin cursor.
pub fn draw_cursor(mouse: (f32, f32), pressed: bool, pf: &Playfield) {
    let r = (14.0 + if pressed { 4.0 } else { 0.0 }) * pf.scale.max(0.7);
    draw_circle_lines(mouse.0, mouse.1, r, 2.5, OSU_PINK);
    draw_circle(mouse.0, mouse.1, 3.0, WHITE_SOFT);
}

/// A clickable button. Returns true when clicked this frame.
pub fn draw_button(
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    mouse: (f32, f32),
    clicked: bool,
    active: bool,
) -> bool {
    let hover = mouse.0 >= x && mouse.0 <= x + w && mouse.1 >= y && mouse.1 <= y + h;
    let bg = if active {
        OSU_PINK
    } else if hover {
        OSU_PINK_DARK
    } else {
        with_alpha(BLACK, 0.55)
    };
    draw_rectangle(x, y, w, h, bg);
    draw_rectangle_lines(x, y, w, h, 2.0, WHITE_SOFT);
    draw_text_centered(label, x + w / 2.0, y + h / 2.0, 24.0, WHITE_SOFT);
    hover && clicked
}
