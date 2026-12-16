//! Present a single nearest-filtered console frame at 4:3 on all hosts.
use super::{
    frame::MatchScene,
    hud,
    raster::{H, W},
};
use anyhow::Result;
use egui::{pos2, vec2, Color32, ColorImage, Rect, TextureHandle, TextureOptions};
use glam::Vec3;
use kumite_game::tobal2::fight::Fight;
use kumite_render::{Camera, Overlay, Renderer};
use std::path::Path;

pub struct Scene {
    game: MatchScene,
    texture: Option<TextureHandle>,
}
impl Scene {
    pub fn new(root: &Path) -> Result<Self> {
        Ok(Self { game: MatchScene::load(root)?, texture: None })
    }
    pub fn paint(&mut self, ctx: &egui::Context, f: &Fight, vs: bool, paused: bool, ready: bool) {
        let pixels = self.game.render(f, ready);
        let image = ColorImage::from_rgba_unmultiplied([W, H], pixels.as_flattened());
        let opts = TextureOptions::NEAREST;
        let texture = match &mut self.texture {
            None => self.texture.insert(ctx.load_texture("Tobal 2", image, opts)),
            Some(t) => {
                t.set(image, opts);
                t
            }
        };
        let painter = ctx.layer_painter(egui::LayerId::background());
        let view = ctx.content_rect();
        let aspect = 4. / 3.;
        let h = view.height().min(view.width() / aspect);
        let screen = Rect::from_center_size(view.center(), vec2(h * aspect, h));
        painter.rect_filled(view, 0., Color32::BLACK);
        painter.image(texture.id(), screen, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        hud::controls(ctx, f, vs, paused, ready, screen);
    }
    pub fn draw(r: &mut Renderer, hud: &mut dyn Overlay) -> Result<()> {
        r.render_with(&Camera::new(Vec3::Z, Vec3::ZERO, 0.665), &[], &[], &[], None, &[], Some(hud))?;
        Ok(())
    }
}
