//! Dead or Alive 2's enclosed cage and the two storm rigs.
use super::{doa2front, Camera, Match, Renderer, Vec3};
use anyhow::{Context, Result};
use kumite_assets::Stage;
use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::{commands::Fight, ground::Ground, light, stage, vmath};
use kumite_render::{Shadow, StaticMesh};
use std::{collections::VecDeque, path::Path, sync::Arc};

// Early DOA2 conversions can include the mesh without the storm tables.
pub(super) fn night_rig_available(root: &Path) -> bool {
    kumite_fs::exists(&root.join("models/stage/stage44.glb"))
        && kumite_fs::exists(&root.join("stage_data/s44_dat.bin"))
        && kumite_fs::read(&root.join("stage_data/index.json"))
            .ok()
            .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
            .and_then(|index| stage::StormTables::from_json(&index["stage44"]["storm"]))
            .is_some()
}

pub(super) struct Arena {
    scenery: doa2front::Scenery,
    lights: light::Tables,
    ground: Arc<Ground>,
    fight: Box<Fight>,
    storm: Option<stage::StormTables>,
    bolts: [(u16, i32); 6],
    tick: u32,
    history: VecDeque<RigFrame>,
    replaying: bool,
}

// Store only the changing draw data. The live RNG, contacts and timers
// stay at the end of the knockout while the replay camera moves.
struct RigFrame {
    tick: u32,
    storm: doa2::camera::Storm,
    water: doa2::camera::Water,
    rig: doa2::camera::RigMotion,
    bolts: [(u16, i32); 6],
}

fn stage_fight(number: u8) -> Box<Fight> {
    let mut fight = Box::new(Fight { e2e0: number, e4df: 1, ..Default::default() });
    if matches!(number, 38 | 44) {
        for i in 0..6 {
            fight.s38.bolts[i].1 = i32::from(fight.rand() % 90);
        }
        fight.s38.flash = (1, 0, 0, 3);
    }
    fight
}

/// Keep the fighters inside the viewport on narrow screens and at opposite
/// walls. During a lift the throw partner's actual pose can be metres above
/// the root used by the source game's camera.
pub(super) fn frame_duel(cam: &mut Camera, aspect: f32, pair: [Vec3; 2], height: f32, partner: Option<&[glam::Mat4]>) {
    let view = cam.view();
    let mut half = (cam.fov_y * 0.5).tan();
    for p in pair {
        let v = view.transform_point3(p);
        half = half.max((v.x.abs() + 0.7) / (-v.z * aspect * 0.92).max(0.1));
    }
    cam.fov_y = 2.0 * half.atan();
    let (mut top, mut bottom) = (0.0f32, 0.0f32);
    if let Some(pose) = partner {
        for m in pose {
            let v = view.transform_point3(m.w_axis.truncate());
            top = top.max(v.y + 0.18 + 0.60 * v.z * half);
            bottom = bottom.max(-v.y + 0.18 + 0.85 * v.z * half);
        }
    } else if height > 0.0 {
        let v = view.transform_point3(pair[1] + Vec3::Y * height);
        top = (v.y + 0.6 * v.z * half).max(0.0);
    }
    if top > 0.0 || bottom > 0.0 {
        // Split the extra room between moving the view vertically and
        // pulling back. Leave space above the lift for the HUD and below
        // the landing for the partner's feet.
        let up = view.row(1).truncate();
        let back = view.row(2).truncate();
        let offset = up * ((top - bottom) * 0.5) + back * ((top / 0.60 + bottom / 0.85) * 0.5 / half);
        cam.eye += offset;
        cam.target += offset;
    }
}

/// The Tag root stays close to the ground through some somersaults.
/// Use the actual joints, also during replay, and allow extra space at
/// the bottom for the winner banner when the fighter kneels.
pub(super) fn frame_fighter(cam: &mut Camera, points: impl Iterator<Item = Vec3>, winner: bool) {
    let view = cam.view();
    let half = (cam.fov_y * 0.5).tan();
    let (upper, lower) = if winner { (0.88, 0.51) } else { (0.66, 0.88) };
    let (mut top, mut bottom) = (0f32, 0f32);
    for p in points {
        let v = view.transform_point3(p);
        top = top.max(v.y + 0.14 + upper * v.z * half);
        bottom = bottom.max(-v.y + 0.09 + lower * v.z * half);
    }
    // At the new depth both projected limits must be satisfied at once.
    let extra = (top + bottom) / (upper + lower);
    let offset = view.row(1).truncate() * (top - upper * extra) + view.row(2).truncate() * (extra / half);
    cam.eye += offset;
    cam.target += offset;
}

// Some native shots set the target just one metre from the eye. When
// clearing a slope, pivot about the fighter's depth to preserve framing.
fn clear_deck(cam: &mut Camera, focus: Vec3, min_y: f32) {
    if cam.eye.y < min_y {
        let axis = (cam.target - cam.eye).normalize();
        cam.target = cam.eye + axis * (focus - cam.eye).dot(axis).max(1.);
        cam.eye.y = min_y;
    }
}

impl Arena {
    pub(super) fn load(r: &Renderer, root: &Path, game: &mut Match, number: u8) -> Result<Self> {
        let index: serde_json::Value =
            serde_json::from_slice(&kumite_fs::read(&root.join("stage_data/index.json")).context("DOA2 stages require a converted Dead or Alive 2 Hardcore pack in Game data")?)?;
        let st = &index[format!("stage{number}")];
        let bytes = kumite_fs::read(&root.join(format!("stage_data/s{number}_dat.bin")))?;
        let ground = Arc::new(Ground::new(&st["ground"][0], &bytes).context("missing DOA2 ground")?);
        let fight = stage_fight(number);
        let (boundary, storm) = if number == 36 {
            (ground.cage(0.45), None)
        } else {
            let storm = stage::StormTables::from_json(&st["storm"]).context("missing DOA2 storm tables")?;
            (ground.rig(0.45), Some(storm))
        };
        game.doa2_cage = Some(boundary.context("incomplete DOA2 stage boundary")?);
        game.doa2_ground = Some(ground.clone());
        let model = Stage::load(&root.join(format!("models/stage/stage{number}.glb")))?;
        let scenery = doa2front::stage(r, &model, &stage::walls(&st["walls"]), number);
        let common: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/common.json"))?)?;
        let lights = light::Tables::from_json(&common["light"]).context("missing DOA2 lights")?;
        Ok(Self { scenery, lights, ground, fight, storm, bolts: [(0, 0); 6], tick: 0, history: VecDeque::new(), replaying: false })
    }

    pub(super) fn restart(&mut self) {
        self.fight = stage_fight(self.fight.e2e0);
        self.bolts = [(0, 0); 6];
        self.tick = 0;
        self.history.clear();
        self.replaying = false;
    }

    fn restore(&mut self, age: usize) {
        if let Some(s) = self.history.iter().rev().nth(age) {
            self.tick = s.tick;
            self.bolts = s.bolts;
            self.fight.s38 = s.storm;
            self.fight.rig = s.rig;
            self.fight.water.clone_from(&s.water);
        }
    }

    // Run on simulation ticks even if no frame is captured. The DOA2 task
    // has its own RNG and cannot change the crossover's CPU decisions.
    pub(super) fn step(&mut self, game: &Match) {
        use super::CrossPhase;
        if game.phase == CrossPhase::Over {
            return;
        }
        if let Some(age) = game.replay_age() {
            self.restore(age);
            self.replaying = true;
            return;
        }
        if self.replaying {
            self.restore(0);
            self.replaying = false;
        }
        self.tick = self.tick.wrapping_add(1);
        if self.storm.is_none() {
            return;
        }
        let f = &mut self.fight;
        self.bolts = f.s38.bolts;
        f.e308 = game.intro_focus().map_or(0, |s| s as u8 + 1);
        f.e4e1 = match game.phase {
            CrossPhase::Intro | CrossPhase::Ready => 0,
            CrossPhase::Fight => 1,
            CrossPhase::Ko | CrossPhase::Replay => 2,
            CrossPhase::Result | CrossPhase::Over => 4,
        };
        // A camera cut to a new solo pose must not leave spray from the outgoing fighter.
        let cut = f.e308 != f.s38.was_e308 || (f.e4e1 != f.x081d && matches!(f.e4e1, 0 | 4));
        if cut {
            f.water = Default::default();
            f.s38.splash = Default::default();
        }
        let focus = game.intro_focus().or_else(|| game.result_focus());
        for (p, side) in f.sides.iter_mut().enumerate() {
            let visible = focus.is_none_or(|s| s == p) || game.result_paired();
            let cut = cut || side.b53 == 0 || f.e4e1 != f.x081d;
            side.b53 = u8::from(visible);
            if visible {
                for (slot, joint) in [2, 1, 3, 9, 5, 11].into_iter().zip(game.water_joints(p)) {
                    let current = joint.extend(1.).to_array();
                    let sample = &mut side.sk.joints_was[slot];
                    *sample = [current, if cut { current } else { sample[0] }];
                }
            }
        }
        doa2::camera::stage_task(f, &self.ground);
        if matches!(game.phase, CrossPhase::Fight | CrossPhase::Ko | CrossPhase::Replay) {
            if self.history.len() == Match::REPLAY_CAPACITY {
                self.history.pop_front();
            }
            self.history.push_back(RigFrame { tick: self.tick, storm: f.s38, rig: f.rig, water: f.water.clone(), bolts: self.bolts });
        } else {
            self.history.clear();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn report(&self) -> serde_json::Value {
        let f = &self.fight;
        serde_json::json!({ "tick": self.tick, "spin": f.s38.spin, "clouds": f.rig.clouds, "arm_y": f.rig.arm_y, "wheel_y": f.rig.wheel_y, "flash": f.s38.flash, "bolts": f.s38.bolts, "rings": f.water.rings.len(), "splashes": f.water.order.len() })
    }

    pub(super) fn camera(&self, cam: &mut Camera, pair: [Vec3; 2], focus: Vec3) {
        let l = light::stage(&self.lights, &self.fight);
        let mut light = doa2front::fighter_light(&l);
        if self.fight.e2e0 == 38 {
            // The sunset key comes from behind. Foreign materials need a
            // little warm fill to keep the shaded side of a move legible.
            light.ambient = light.ambient.max(Vec3::new(0.68, 0.60, 0.55));
        }
        cam.light = Some(light);
        doa2front::set_fog(cam, &self.lights, &self.fight);
        let floor = |p: Vec3| self.ground.height(p.x, p.z);
        if self.storm.is_some() {
            clear_deck(cam, focus, floor(cam.eye) + 0.35);
        }
        cam.background = Some([0, 0, 0]);
        cam.gamma = true;
        cam.clip = Some(stage::CLIP);
        cam.strips_depth = true;
        cam.shadow = Some(Shadow {
            toward: Vec3::new(0.25, 1.0, -0.35).normalize(),
            floor: floor(pair[0].midpoint(pair[1])),
            colour: Vec3::ZERO,
            alpha: Some(0.28),
            around: Some(pair.map(|p| p.with_y(floor(p)))),
        });
    }

    pub(super) fn meshes(&mut self, r: &Renderer, cam: &Camera, names: [&str; 2], age: Option<usize>) -> Vec<&StaticMesh> {
        let d = cam.eye - cam.target;
        let tick = self.tick.saturating_sub(1);
        if let Some(storm) = &self.storm {
            let f = &mut self.fight;
            f.cam.e480 = cam.eye.to_array();
            f.cam.e490 = cam.target.to_array();
            f.cam.e46c = i32::from(vmath::atan2(d.x, d.z));
            f.cam.e468 = i32::from(vmath::atan2(d.y, d.with_y(0.).length()));
            self.scenery.place_rig(r, storm, f, &self.bolts, &self.ground);
        } else {
            let view = stage::ThirtySix {
                eye: cam.eye.to_array(),
                to: cam.target.to_array(),
                yaw: i32::from(vmath::atan2(d.x, d.z)),
                // Use simulation time for the closing gate, including skipped draws and pauses.
                door: (tick as f32 * 0.75).min(90.0),
            };
            self.scenery.notice(r, names, tick.saturating_sub(age.unwrap_or(0) as u32));
            self.scenery.place_cage(r, &view);
        }
        self.scenery.flip(|c| stage::flips(self.fight.e2e0, tick, c));
        self.scenery.shown(r, cam.eye.to_array())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raised_deck_preserves_the_winner_shot() {
        let eye = Vec3::new(0., 2.92, -4.);
        let focus = Vec3::Y * 3.79;
        let mut cam = Camera::new(eye, eye + (focus - eye).normalize(), 32f32.to_radians());
        let hair = Vec3::Y * 4.96;
        let feet = Vec3::Y * 2.79;
        frame_fighter(&mut cam, [hair, feet].into_iter(), true);
        clear_deck(&mut cam, focus, 3.25);
        let vp = cam.projection(16. / 9.) * cam.view();
        assert!(cam.eye.y >= 3.25);
        assert!(vp.project_point3(hair).y < 0.9);
        assert!(vp.project_point3(feet).y > -0.55);
    }

    #[test]
    fn aerial_attack_and_crouched_winner_clear_the_hud() {
        for winner in [false, true] {
            let mut cam = Camera::new(Vec3::new(0., 1.65, 3.2), Vec3::Y * 1.3, 40f32.to_radians());
            let top = Vec3::Y * if winner { 1.1 } else { 3.4 };
            frame_fighter(&mut cam, [Vec3::ZERO, top].into_iter(), winner);
            let vp = cam.projection(16. / 9.) * cam.view();
            assert!(vp.project_point3(top).y < if winner { 0.88 } else { 0.66 });
            assert!(vp.project_point3(Vec3::ZERO).y > if winner { -0.51 } else { -0.88 });
        }
    }

    #[test]
    fn tall_beast_stays_below_health_bar() {
        let mut cam = Camera::new(Vec3::new(0., 1.55, 4.2), Vec3::Y * 0.9, 40f32.to_radians());
        let pair = [Vec3::NEG_X * 0.8, Vec3::X * 0.8];
        frame_duel(&mut cam, 4. / 3., pair, 3., None);
        let vp = cam.projection(4. / 3.) * cam.view();
        assert!(vp.project_point3(pair[1] + Vec3::Y * 3.).y < 0.601);
        assert!(vp.project_point3(pair[0]).y > -1.);
    }

    #[test]
    fn both_walls_and_lifted_partner_fit_below_the_hud() {
        let pair = [Vec3::NEG_X * 6.37, Vec3::X * 6.37];
        for aspect in [1.0, 4.0 / 3.0, 16.0 / 9.0] {
            let mut cam = Camera::new(Vec3::new(0., 1.55, 12.), Vec3::Y * 0.9, 40f32.to_radians());
            frame_duel(&mut cam, aspect, pair, 0., None);
            let vp = cam.projection(aspect) * cam.view();
            for p in pair {
                assert!(vp.project_point3(p).x.abs() < 0.92);
            }
            let mut cam = Camera::new(Vec3::new(0., 1., 4.), Vec3::Y, 40f32.to_radians());
            let lift = Vec3::Y * 3.4;
            frame_duel(&mut cam, aspect, [Vec3::ZERO, Vec3::X * 0.5], 0., Some(&[glam::Mat4::from_translation(lift)]));
            let vp = cam.projection(aspect) * cam.view();
            assert!(vp.project_point3(lift).y < 0.6);
            assert!(vp.project_point3(Vec3::ZERO).y > -1.0);

            let mut cam = Camera::new(Vec3::new(0., 1., 4.), Vec3::Y * 1.65, 40f32.to_radians());
            let landing = Vec3::Z;
            frame_duel(&mut cam, aspect, [Vec3::ZERO, Vec3::X * 0.5], 0., Some(&[glam::Mat4::from_translation(landing)]));
            let vp = cam.projection(aspect) * cam.view();
            assert!(vp.project_point3(landing).y > -0.85);
        }
    }
}
