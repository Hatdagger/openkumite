//! Present a single nearest-filtered console frame at 4:3 on all hosts.
use super::{
    art::Art,
    frame::MatchScene,
    hud,
    menu::{Menu, Screen},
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
    art: Art,
    texture: Option<TextureHandle>,
}
impl Scene {
    pub fn new(root: &Path, f: &Fight) -> Result<Self> {
        let mut scene = Self { game: MatchScene::load(root)?, art: Art::load(root)?, texture: None };
        scene.select(root, f, 632)?;
        Ok(scene)
    }
    pub fn select(&mut self, root: &Path, f: &Fight, id: usize) -> Result<()> {
        self.game.environment(root, id)?;
        self.game.select(root, f)
    }
    pub fn field(&mut self, root: &Path, menu: &Menu) -> Result<()> {
        self.game.field(root, menu)
    }
    pub fn paint(&mut self, ctx: &egui::Context, f: &Fight, menu: &Menu, paused: bool, ready: bool, tick: u32) {
        let pixels = if menu.screen == Screen::Battle { self.game.battle(f, menu, ready) } else { self.game.menu(&self.art, menu, f, tick) };
        let screen = Self::present(&mut self.texture, ctx, pixels);
        if menu.screen == Screen::Battle {
            hud::controls(ctx, f, menu, paused, screen);
        }
    }
    pub fn party(&mut self, ctx: &egui::Context, root: &Path, party: &super::party::Party, m: &Menu) -> Result<()> {
        let pixels = self.game.party_frame(root, party, &self.art)?;
        let screen = Self::present(&mut self.texture, ctx, pixels);
        party.overlay(ctx, m, screen);
        Ok(())
    }
    fn present(texture: &mut Option<TextureHandle>, ctx: &egui::Context, pixels: &[[u8; 4]]) -> Rect {
        let image = ColorImage::from_rgba_unmultiplied([W, H], pixels.as_flattened());
        let opts = TextureOptions::NEAREST;
        let texture = match texture {
            None => texture.insert(ctx.load_texture("Tobal 2", image, opts)),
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
        screen
    }
    pub fn draw(r: &mut Renderer, hud: &mut dyn Overlay) -> Result<()> {
        r.render_with(&Camera::new(Vec3::Z, Vec3::ZERO, 0.665), &[], &[], &[], None, &[], Some(hud))?;
        Ok(())
    }
}
