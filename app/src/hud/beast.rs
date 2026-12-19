//! Cross-fight bars from BR3's GAGE.TI. Only the presentation is local.
//! Health, round wins, time and Beast energy all come from the match.
use anyhow::{ensure, Context, Result};
use egui::{pos2, vec2, Color32, Painter, Rect, TextureHandle};
use kumite_game::crossover::br3::{Fighter, FULL, READY};
use kumite_game::crossover::{Match, Phase};
use std::path::Path;

#[derive(Clone, Copy, Default)]
struct Life {
    current: i32,
    trail: f32,
    hold: u8,
}

impl Life {
    // BR3 0x14715c. A combo holds the red strip at the first hit's life for
    // 60 ticks after the last hit, then removes 1/16 of the gap each tick.
    fn step(&mut self, hp: i32, reset: bool) {
        let hp = hp.clamp(0, 10000);
        if reset || hp > self.current {
            self.trail = hp as f32;
            self.hold = 0;
        } else if hp < self.current {
            if self.hold == 0 {
                self.trail = self.current as f32;
            }
            self.hold = 60;
        }
        self.current = hp;
        if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.trail += (hp as f32 - self.trail) / 16.;
        }
    }
}

pub struct Gauge {
    sheet: TextureHandle,
    letters: Option<TextureHandle>,
    life: [Life; 2],
}

fn texture(ctx: &egui::Context, path: &Path, size: [usize; 2]) -> Result<TextureHandle> {
    let bytes = kumite_fs::read(path).with_context(|| format!("missing BR3 HUD artwork {}", path.display()))?;
    let mut im = kumite_game::bloody_roar::formats::br3_ti::decode(&bytes, 0).context("invalid BR3 HUD artwork")?;
    ensure!([im.width as usize, im.height as usize] == size, "unexpected BR3 HUD sheet size");
    if size == [256, 256] {
        // The PS2 modulates the silver life strip with 128 as unity. Preserve
        // the bright gold highlights when drawing through egui (255 as unity).
        for pixel in im.rgba[86 * 256 * 4..99 * 256 * 4].as_chunks_mut::<4>().0 {
            for channel in &mut pixel[..3] {
                *channel = channel.saturating_mul(2);
            }
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &im.rgba);
    Ok(ctx.load_texture(path.to_string_lossy(), image, egui::TextureOptions::LINEAR))
}

impl Gauge {
    pub fn load(ctx: &egui::Context, root: &Path) -> Result<Self> {
        let dir = root.join("game/image00/ISSHIKI");
        let sheet = texture(ctx, &dir.join("GAGE.TI"), [256, 256])?;
        let letters = texture(ctx, &dir.join("CMN.TI"), [384, 256]).ok();
        Ok(Self { sheet, letters, life: [Life::default(); 2] })
    }

    pub fn step(&mut self, game: &Match) {
        for (bar, view) in self.life.iter_mut().zip(&game.views) {
            bar.step(view.health, game.phase == Phase::Ready);
        }
    }

    // Names of guest fighters have no baked plate. Typeset both sides with
    // BR3's common character sheet so the two plates match.
    fn name(&self, p: &Painter, center: egui::Pos2, scale: f32, name: &str) {
        let width = (80. / name.chars().count().max(1) as f32).min(10.) * scale;
        if let Some(letters) = &self.letters
            && name.bytes().all(|b| (32..127).contains(&b))
        {
            let start = center - vec2(width * name.len() as f32 * 0.5, 5.5 * scale);
            for (i, b) in name.bytes().enumerate() {
                let glyph = b.to_ascii_uppercase() - 32;
                let uv = pos2(f32::from(glyph % 16) / 16., f32::from(glyph / 16) * 24. / 256.);
                let dst = Rect::from_min_size(start + vec2(i as f32 * width, 0.), vec2(width, 11. * scale));
                p.image(letters.id(), dst, Rect::from_min_size(uv, vec2(1. / 16., 24. / 256.)), Color32::WHITE);
            }
        } else {
            p.text(center, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(width * 1.2), Color32::WHITE);
        }
    }

    pub fn draw(&self, p: &Painter, game: &Match, names: &[String; 2]) {
        for (i, name) in names.iter().enumerate() {
            self.draw_side(p, game, i, name);
        }
        self.draw_centre(p, game);
    }

    /// The 640 x 360 frame the bars are laid out on, centred at the top of the play area.
    fn frame(&self, p: &Painter) -> (Painter, egui::Pos2, f32) {
        let area = super::play_area(p.ctx());
        let scale = (area.width() / 640.).min(area.height() / 360.);
        (p.with_clip_rect(area), area.center_top() - vec2(320., 0.) * scale, scale)
    }

    fn sprite(&self, p: &Painter, origin: egui::Pos2, scale: f32, [x, y, w, h]: [f32; 4], [u, v, du, dv]: [f32; 4], color: Color32) {
        let dst = Rect::from_min_size(origin + vec2(x, y) * scale, vec2(w, h) * scale);
        let uv = Rect::from_min_max(pos2(u / 256., v / 256.), pos2((u + du) / 256., (v + dv) / 256.));
        p.image(self.sheet.id(), dst, uv, color);
    }

    /// One side's frame, life strips, name and round marks. Cross-fight can
    /// draw the other side in its own fighter's style.
    pub fn draw_side(&self, p: &Painter, game: &Match, i: usize, name: &str) {
        let (p, origin, scale) = self.frame(p);
        let sprite = |rect, uv, color| self.sprite(&p, origin, scale, rect, uv, color);
        // Mirror the frame and the cropped texture together. The end
        // facing the timer stays fixed as damage eats into the outside.
        let side = |x: f32, y, w: f32, h, u: f32, v, color| {
            if i == 0 {
                sprite([x, y, w, h], [u, v, w, h], color);
            } else {
                sprite([640. - x - w, y, w, h], [u + w, v, -w, h], color);
            }
        };
        side(16., 22., 256., 32., 0., 0., Color32::WHITE);
        let life = self.life[i];
        for (value, tint) in [(life.trail, Color32::from_rgb(255, 53, 32)), (life.current as f32, Color32::from_rgb(255, 241, 78))] {
            let width = (242. * value / 10000.).floor();
            if width > 0. {
                side(265. - width, 26., width, 13., 249. - width, 86., tint);
            }
        }
        self.name(&p, origin + vec2(if i == 0 { 64. } else { 576. }, 44.) * scale, scale, name);
        for mark in 0..game.rounds {
            let dx = 54. + 16. * mark as f32;
            let u = if mark < game.wins[i] { 192. } else { 160. };
            sprite([312. + if i == 0 { -dx } else { dx }, 48., 16., 16.], [u, 32., 32., 32.], Color32::WHITE);
        }
    }

    /// The timer between the bars and the Beast strip.
    pub fn draw_centre(&self, p: &Painter, game: &Match) {
        let (p, origin, scale) = self.frame(p);
        let sprite = |rect, uv, color| self.sprite(&p, origin, scale, rect, uv, color);
        sprite([272., 12., 96., 48.], [160., 208., 96., 48.], Color32::WHITE);
        let seconds = game.clock.div_ceil(60).min(99);
        for (x, digit) in [(288., seconds / 10), (320., seconds % 10)] {
            sprite([x, 20., 32., 32.], [(digit % 8) as f32 * 32., 120. + (digit / 8) as f32 * 32., 32., 32.], Color32::WHITE);
        }
        if let Some((seat, fighter)) = game.beast() {
            self.energy(&p, fighter, seat);
        }
    }

    fn energy(&self, painter: &Painter, fighter: &Fighter, seat: usize) {
        // 0x146ae8 hides the strip at the Hyper burst and leaves it
        // hidden when the fighter returns with the spent gauge.
        if fighter.spent() || (fighter.hyper() && fighter.gauge_beast()) {
            return;
        }
        let frame = fighter.gauge_frame();
        let area = painter.clip_rect();
        // Keep the original proportions on both 4:3 and wide screens.
        let scale = (area.width() / 640.).min(area.height() / 360.);
        // Cross-fight has at most one Beast strip. Leave the two lower
        // corners for the touch pad and the last line for connection status.
        let touch = super::touch_controls();
        let scale = if touch { scale * 0.83 } else { scale };
        let origin = if touch {
            area.center_bottom() + vec2(-55., -62.) * scale
        } else if seat == 0 {
            area.left_bottom() + vec2(60., -38.) * scale
        } else {
            area.right_bottom() - vec2(196., 38.) * scale
        };
        let sprite = |x, y, [u, v, w, h]: [f32; 4], flip, color| {
            let dst = Rect::from_min_size(origin + vec2(x, y) * scale, vec2(w, h) * scale);
            let (left, right) = if flip { (u + w, u) } else { (u, u + w) };
            let uv = Rect::from_min_max(pos2(left / 256., v / 256.), pos2(right / 256., (v + h) / 256.));
            painter.image(self.sheet.id(), dst, uv, color);
        };
        // 0x14715c. Each human tier occupies the entire strip. The
        // transformed gauge uses the combined energy and a different scale.
        let energy = fighter.energy().max(0);
        let flash = frame & 2 != 0;
        let (fill, denominator, tint) = if fighter.gauge_beast() {
            (energy, FULL, if flash { Color32::WHITE } else { Color32::YELLOW })
        } else if energy >= READY {
            (energy - READY, READY, if energy == FULL && flash { Color32::WHITE } else { Color32::YELLOW })
        } else {
            (energy, READY, Color32::from_rgb(0, 160, 255))
        };
        sprite(0., 0., [0., 32., 156., 24.], true, Color32::WHITE);
        // P2's mirrored strip has an independently truncated U origin and width.
        let width = (128 * fill / denominator) as f32;
        if width > 0. {
            let u = (144. - 128. * fill as f32 / denominator as f32).floor();
            sprite(14., 4., [u, 60., width, 16.], true, tint);
        }
        if energy >= READY && !fighter.gauge_beast() {
            // The announcement slides in, then gives way to the animated
            // Beast button. The original plate and button share GAGE.TI.
            if frame < 180 {
                let x = 38. + 24. * 0.85_f32.powi(frame.min(50) as i32);
                let label = [128., 152., 128., 16.];
                sprite(x + 1., -17., label, false, Color32::BLACK);
                sprite(x, -18., label, false, if frame % 20 < 10 && energy < FULL { Color32::YELLOW } else { Color32::WHITE });
            }
            if frame >= 180 || energy == FULL {
                let pressed = frame % 50 >= 25;
                let v = if pressed { 232. } else { 208. };
                let dst = Rect::from_min_size(origin + vec2(-44., 2.) * scale, vec2(48., 24.) * scale);
                let uv = Rect::from_min_max(pos2(0.5, v / 256.), pos2(160. / 256., (v + 24.) / 256.));
                painter.image(self.sheet.id(), dst, uv, Color32::WHITE);
                if pressed {
                    sprite(-46., -10., [128., 168., 52., 16.], false, Color32::YELLOW);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Life;

    #[test]
    fn combo_holds_the_first_life_then_drains() {
        let mut bar = Life::default();
        bar.step(10000, true);
        bar.step(8000, false);
        for _ in 0..60 {
            bar.step(6000, false);
        }
        assert_eq!((bar.current, bar.trail), (6000, 10000.));
        bar.step(6000, false);
        assert_eq!(bar.trail, 9750.);
        bar.step(5500, false);
        assert_eq!(bar.trail, 6000.);
    }

    #[test]
    fn recovery_and_new_round_clear_the_previous_trail() {
        let mut bar = Life::default();
        bar.step(10000, false);
        bar.step(0, false);
        bar.step(2000, false);
        assert_eq!((bar.trail, bar.hold), (2000., 0));
        bar.step(1000, true);
        assert_eq!((bar.trail, bar.hold), (1000., 0));
    }
}
