//! The active player's BR3 energy gauge. Use the disc's GAGE.TI frame and clipped
//! strip (0x146e5c / 0x14715c) with the native two-stage charge.
use anyhow::{ensure, Context, Result};
use egui::{pos2, vec2, Color32, Painter, Rect, TextureHandle};
use kumite_game::crossover::br3::{Fighter, FULL, READY};
use std::path::Path;

pub struct Gauge(TextureHandle);

impl Gauge {
    pub fn load(ctx: &egui::Context, root: &Path) -> Result<Self> {
        let bytes = kumite_fs::read(&root.join("game/image00/ISSHIKI/GAGE.TI")).context("missing BR3 gauge artwork")?;
        let im = kumite_game::bloody_roar::formats::br3_ti::decode(&bytes, 0).context("invalid BR3 gauge artwork")?;
        ensure!((im.width, im.height) == (256, 256), "unexpected BR3 gauge sheet size");
        let image = egui::ColorImage::from_rgba_unmultiplied([256, 256], &im.rgba);
        Ok(Self(ctx.load_texture("br3_gauge", image, egui::TextureOptions::LINEAR)))
    }

    pub fn draw(&self, painter: &Painter, fighter: &Fighter, seat: usize) {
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
            painter.image(self.0.id(), dst, uv, color);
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
                painter.image(self.0.id(), dst, uv, Color32::WHITE);
                if pressed {
                    sprite(-46., -10., [128., 168., 52., 16.], false, Color32::YELLOW);
                }
            }
        }
    }
}
