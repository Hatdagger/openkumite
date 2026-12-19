//! Character select: each fighter's victory pose on its own, outside a match. The select screen holds a pose's first
//! frame while a player browses and plays it through to its last frame once they are ready.
use super::*;
use std::f32::consts::TAU;

impl Match {
    /// Put the fighter on `seat` back on its spawn and start its victory pose there, showing the first frame.
    /// Returns how many steps the motion plays before its last frame (`u32::MAX`: a pose that holds itself).
    pub fn showcase_pose(&mut self, seat: usize) -> u32 {
        let [a, b] = self.state.spawn;
        let (own_spot, other_spot) = if seat == 0 { (a, b) } else { (b, a) };
        self.fighters[seat].reset(own_spot, other_spot, true);
        self.refresh();
        self.state.result_pair = None;
        self.state.result_contact = None;
        let forward = self.state.screen_right.cross(Vec3::Y);
        let frame = self.state.frame;
        let other = self.state.views[1 - seat].clone();
        let motion = match &mut self.fighters[seat] {
            Fighter::Soul(f) => f.pose(own_spot, forward, true),
            Fighter::Psx(f) => f.pose(own_spot, forward, true),
            Fighter::Tobal(f) => {
                f.pose(own_spot, forward, true);
                u32::MAX
            }
            Fighter::Soul1(f) => {
                f.pose(own_spot, forward, true);
                u32::MAX
            }
            Fighter::BloodyRoar(f) => {
                f.victory(own_spot, forward, true);
                u32::MAX
            }
            Fighter::Doa(f, _) => f.victory(0),
            Fighter::Virtua(v) => v.fight.crossover_victory(&v.setup, 0),
            Fighter::Tekken4(t) => {
                t.crossover_victory(&other);
                u32::MAX
            }
            Fighter::Tekken(_, t) => {
                if let Some(r) = &t.rounds {
                    let alias = r.win_pose(0, t.bodies[0].model_record, frame);
                    t.pose_places(0, false, [alias; 2]);
                    let f = &t.fight.fighters[0];
                    f.current_move(&t.fight.data).frames
                } else {
                    u32::MAX
                }
            }
        };
        self.refresh();
        motion.saturating_sub(1)
    }

    /// One step of `seat`'s victory pose. A Tekken pose stops on its last frame by itself.
    pub fn showcase_step(&mut self, seat: usize) {
        self.state.frame += 1;
        let other = self.state.views[1 - seat].clone();
        let right = self.state.screen_right;
        match &mut self.fighters[seat] {
            Fighter::Soul(f) => f.step(Pad::default(), &other, right, Phase::Result),
            Fighter::Tobal(f) => f.step(Pad::default(), &other, right, Phase::Result),
            Fighter::Soul1(f) => f.step(Pad::default(), &other, right, Phase::Result),
            Fighter::Psx(f) => f.step(Pad::default(), &other, right, Phase::Result),
            Fighter::BloodyRoar(f) => f.pose_step(),
            Fighter::Doa(f, _) => f.pose_step(&other),
            Fighter::Virtua(v) => v.fight.crossover_pose_step(&v.setup),
            Fighter::Tekken4(t) => t.crossover_pose_step(&other, right),
            Fighter::Tekken(_, t) => {
                let f = &t.fight.fighters[0];
                if f.frame + 1 < f.current_move(&t.fight.data).frames {
                    t.crossover_step(Pad::default(), &other);
                }
            }
        }
        self.refresh();
    }

    /// `seat`'s posed skeleton in world space, turned about its own spot to face the camera (`screen_right` x up),
    /// as the bodies draw a paired pose. Each game's victory faces its own camera, not the select screen's.
    pub fn showcase_world_pose(&self, seat: usize) -> Vec<glam::Mat4> {
        let view = &self.state.views[seat];
        let toward = self.state.screen_right.cross(Vec3::Y);
        let facing = view.forward.with_y(0.0).try_normalize().unwrap_or(toward);
        let mut turn = toward.z.atan2(toward.x) - facing.z.atan2(facing.x);
        turn = turn.rem_euclid(TAU);
        // (atan2 runs counter-clockwise seen from above: a rotation about +Y by -angle)
        let spot = view.position.with_y(0.0);
        let r = glam::Mat4::from_translation(spot) * glam::Mat4::from_rotation_y(-turn) * glam::Mat4::from_translation(-spot);
        self.own_world_pose(seat).into_iter().map(|m| if m.x_axis == glam::Vec4::ZERO { m } else { r * m }).collect()
    }

    /// Replace the fighter on `seat` (a new pick on the select screen).
    pub fn showcase_replace(&mut self, seat: usize, fighter: Fighter) {
        self.fighters[seat] = fighter;
    }
}
