//! Cross-fight Arcade's Soulcalibur (Dreamcast) ending, played in the picker's window: the game's own illustrations
//! and pages from the pack's `KENDING.DAT` (ok_soulcalibur_dc_converter::ending). Each page's three lines fade in over
//! the illustration behind it; a new illustration fades through black. A page stays for a time by its length, or
//! until Confirm; Back ends the ending.

use egui::{pos2, vec2, Align2, Color32, ColorImage, FontId, Rect, TextureHandle, TextureOptions};
use ok_soulcalibur_dc_converter::ending::{self, Ending};
use std::path::Path;
use web_time::Instant;

/// Seconds of a page: a base, and more for each letter; the fades (seconds).
const PAGE_BASE: f32 = 3.5;
const PER_LETTER: f32 = 0.045;
const FADE: f32 = 0.6;

pub(crate) struct Story {
    ending: Ending,
    textures: Vec<Option<TextureHandle>>,
    page: usize,
    started: Instant,
}

impl Story {
    /// Fighter group `group`'s ending, from the Soulcalibur pack's folder `dir` (None: the pack has no endings, an
    /// older pack converted without them, or this fighter has none).
    pub fn load(dir: &Path, group: usize) -> Option<Self> {
        let path = dir.join(kumite_game::soulcalibur1::DIR).join("KENDING.DAT");
        let data = kumite_fs::read(&path).ok()?;
        let ending = ending::ending(&data, group).map_err(|e| log::warn!("Soulcalibur ending {group}: {e:#}")).ok()??;
        (!ending.pages.is_empty()).then(|| Self { textures: vec![None; ending.pictures.len()], ending, page: 0, started: Instant::now() })
    }

    fn page_seconds(&self) -> f32 {
        let letters: usize = self.ending.pages.get(self.page).map_or(0, |p| p.lines.iter().map(String::len).sum());
        PAGE_BASE + PER_LETTER * letters as f32
    }

    /// The next page (Confirm, or its time over); false once past the last.
    pub fn next(&mut self) -> bool {
        self.page += 1;
        self.started = Instant::now();
        self.page < self.ending.pages.len()
    }

    /// One frame: false once the ending is over.
    pub fn frame(&mut self, ctx: &egui::Context) -> bool {
        let t = self.started.elapsed().as_secs_f32();
        if t > self.page_seconds() && !self.next() {
            return false;
        }
        let Some(page) = self.ending.pages.get(self.page) else { return false };
        let t = self.started.elapsed().as_secs_f32();
        let left = self.page_seconds() - t;
        // a new illustration fades in from black, one about to change fades out
        let picture = page.picture;
        let first = self.page == 0 || self.ending.pages[self.page - 1].picture != picture;
        let last = self.ending.pages.get(self.page + 1).is_none_or(|p| p.picture != picture);
        let fade = |x: f32| (x / FADE).clamp(0., 1.);
        let shown = (if first { fade(t) } else { 1. }) * (if last { fade(left) } else { 1. });
        let text = fade(t - if first { FADE } else { 0. }) * fade(left);

        let r = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(r, 0., Color32::BLACK);
        if let Some(pic) = self.ending.pictures.get(picture) {
            let tex = self.textures[picture]
                .get_or_insert_with(|| ctx.load_texture(format!("sc1-ending-{picture}"), ColorImage::from_rgba_unmultiplied([pic.width, pic.height], &pic.rgba), TextureOptions::LINEAR));
            // the illustration as wide as the window allows, the lines below it (the game's 640×480 frame)
            let scale = (r.width() / 640.).min(r.height() / 480.);
            let frame = Rect::from_center_size(r.center(), vec2(640., 480.) * scale);
            let at = Rect::from_min_size(frame.min + vec2(0., 24. * scale), vec2(pic.width as f32, pic.height as f32) * scale);
            let tint = Color32::from_white_alpha((shown * 255.) as u8);
            p.image(tex.id(), at, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), tint);
            let size = 19. * scale;
            for (k, line) in page.lines.iter().enumerate() {
                let y = at.bottom() + 22. * scale + k as f32 * size * 1.45;
                p.text(pos2(frame.center().x, y), Align2::CENTER_TOP, line, FontId::proportional(size), Color32::from_rgba_unmultiplied(236, 226, 200, (text * 255.) as u8));
            }
        }
        ctx.request_repaint();
        true
    }
}

/// Pages of an ending drawn as the picker's window shows them, into PNGs (`OK_SC1=<pack folder> OK_SHOTS=<folder>
/// cargo test --release -p openkumite -- --ignored soulcalibur_ending_shots`).
#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
#[ignore = "needs a Soulcalibur pack with KENDING.DAT and a GPU (lavapipe will do)"]
fn soulcalibur_ending_shots() {
    let pack = std::path::PathBuf::from(std::env::var("OK_SC1").unwrap());
    let out = std::path::PathBuf::from(std::env::var("OK_SHOTS").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    for (group, page) in [(0, 0), (0, 5), (5, 3)] {
        let mut s = Story::load(&pack, group).unwrap();
        for _ in 0..page {
            assert!(s.next());
        }
        // (the page's fade done)
        s.started = Instant::now() - std::time::Duration::from_secs_f32(2. * FADE);
        let (w, h) = (1280u32, 720u32);
        let mut r = kumite_render::Renderer::headless(w, h).unwrap();
        let mut egui = crate::debug::EguiLayer::new(r.device(), r.overlay_format(), None);
        for _ in 0..2 {
            let mut frame = egui.run(None, [w, h], |ctx| {
                assert!(s.frame(ctx));
            });
            let cam = kumite_render::Camera::new(glam::Vec3::Z, glam::Vec3::ZERO, 1.0);
            r.render_with(&cam, &[], &[], &[], None, &[], Some(&mut frame)).unwrap();
        }
        crate::write_png(&out.join(format!("sc1-ending-{group}-{page}.png")), &r.capture().unwrap()).unwrap();
    }
}
