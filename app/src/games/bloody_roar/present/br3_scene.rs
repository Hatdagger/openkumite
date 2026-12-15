//! The PS2 game on screen (engine addition, its first milestone): a stage and two fighters facing each
//! other in the ring, posed by their clips, seen by an orbiting camera, with a 2D layer of text.
//!
//! State: presentation (reads the state, never writes it)
//!
//! A `Shown` model is the file's `Br3Model` (its clips, for the pose), its GPU copy and an instance. `Br3Scene::draw`
//! places the stage at the origin and the fighters at `FIGHTER_X` either side (P1 on the left facing +X, P2 on the
//! right facing −X; the converter's models face +Z), poses each with its clip at its time (the stage with all its
//! "ambient:" clips), and draws them with the 2D layer through `ConsolePass::frame_ps2`. `text` lays out the engine's
//! bitmap font as rectangles.

use crate::games::bloody_roar::formats::br3_model::Br3Model;
use crate::games::bloody_roar::output::tiny_font;
use crate::games::bloody_roar::render::ps2::{Ps2Instance, Ps2Light, Ps2Model, Rect};
use crate::games::bloody_roar::render::ConsolePass;
use glam::{Mat4, Quat, Vec3};

/// The fighters' distance from the ring's centre (metres).
pub const FIGHTER_X: f32 = 0.95;

pub struct Shown {
    pub model: Br3Model,
    gpu: Ps2Model,
    inst: Ps2Instance,
}

impl Shown {
    /// A glb's model on the GPU with an instance of its own.
    pub fn load(r: &mut ConsolePass, bytes: &[u8]) -> Result<Shown, String> {
        let model = Br3Model::from_glb(bytes)?;
        let gpu = r.upload_ps2(&model);
        let inst = r.ps2_instance();
        Ok(Shown { model, gpu, inst })
    }

    /// The clips a viewer can step through: every clip but the face expressions, in file order.
    pub fn body_clips(&self) -> Vec<&str> {
        self.model.clip_names.iter().map(String::as_str).filter(|n| !n.starts_with("face:")).collect()
    }

    /// The first clip whose name has `word` (the idle: "stand").
    pub fn clip_with(&self, word: &str) -> Option<usize> {
        self.body_clips().iter().position(|n| n.contains(word))
    }
}

/// The orbiting camera: around `target`, `yaw` from +Z (radians), `pitch` up, `dist` metres away.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: Vec3,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { yaw: 0.0, pitch: 0.12, dist: 4.2, target: Vec3::new(0.0, 0.95, 0.0) }
    }
}

impl Camera {
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let dir = Vec3::new(self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), self.yaw.cos() * self.pitch.cos());
        let eye = self.target + dir * self.dist;
        glam::camera::rh::proj::directx::perspective(36f32.to_radians(), aspect.max(0.1), 0.05, 600.0) * glam::camera::rh::view::look_at_mat4(eye, self.target, Vec3::Y)
    }
}

/// A fighter as drawn this frame: its clip (by name; None: the rest pose) and the clip's time in seconds.
pub struct FighterPose<'a> {
    pub clip: Option<&'a str>,
    pub t: f32,
}

#[derive(Default)]
pub struct Br3Scene {
    pub stage: Option<Shown>,
    pub fighters: [Option<Shown>; 2],
}

impl Br3Scene {
    /// One frame (module header); false when the window had no surface texture.
    pub fn draw(&self, r: &mut ConsolePass, cam: &Camera, stage_t: f32, poses: [FighterPose; 2], rects: &[Rect]) -> bool {
        let size = [r.size()[0].max(1) as f32, r.size()[1].max(1) as f32];
        let vp = cam.view_proj(size[0] / size[1]);
        let mut items = Vec::new();
        if let Some(s) = &self.stage {
            let clips: Vec<_> = s.model.clips_with("ambient:").into_iter().map(|c| (c, stage_t)).collect();
            r.set_ps2_instance(&s.inst, vp, Mat4::IDENTITY, &s.model.pose(&clips), Ps2Light { ambient: 1.0, diffuse: 0.0, ..Default::default() });
            items.push((&s.gpu, &s.inst));
        }
        for (side, (f, pose)) in self.fighters.iter().zip(&poses).enumerate() {
            let Some(f) = f else { continue };
            let (x, turn) = if side == 0 { (-FIGHTER_X, 1.0) } else { (FIGHTER_X, -1.0) };
            let place = Mat4::from_rotation_translation(Quat::from_rotation_y(turn * std::f32::consts::FRAC_PI_2), Vec3::new(x, 0.0, 0.0));
            let clip = pose.clip.and_then(|c| f.model.clips.get(c));
            let joints = f.model.pose(&clip.map(|c| vec![(c, pose.t)]).unwrap_or_default());
            r.set_ps2_instance(&f.inst, vp, place, &joints, Ps2Light::default());
            items.push((&f.gpu, &f.inst));
        }
        r.frame_ps2(&items, rects, [0.02, 0.02, 0.03])
    }
}

/// `s` in the engine's bitmap font at window pixel (x, y) (its top left), `px` window pixels per font pixel; with a
/// one-pixel shadow under it.
pub fn text(out: &mut Vec<Rect>, s: &str, x: f32, y: f32, px: f32, col: [f32; 4]) {
    for (shadow, c) in [(true, [0.0, 0.0, 0.0, col[3] * 0.7]), (false, col)] {
        let o = if shadow { px } else { 0.0 };
        for (i, ch) in s.chars().enumerate() {
            let cx = x + o + (i as u32 * tiny_font::ADVANCE) as f32 * px;
            for (gx, gy, n) in tiny_font::runs(ch) {
                let (x0, y0) = (cx + gx as f32 * px, y + o + gy as f32 * px);
                out.push(Rect { r: [x0, y0, x0 + n as f32 * px, y0 + px], col: c });
            }
        }
    }
}

/// The width of `s` in window pixels at `px`.
pub fn text_width(s: &str, px: f32) -> f32 {
    tiny_font::width(s) as f32 * px
}

/// A filled panel.
pub fn panel(out: &mut Vec<Rect>, r: [f32; 4], col: [f32; 4]) {
    out.push(Rect { r, col });
}
