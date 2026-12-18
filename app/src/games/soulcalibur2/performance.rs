//! Presentation is read-only with respect to the bout. In particular a
//! skipped entrance cannot spend a tick of the timer or advance a CPU.
use super::{Fight, Mode};
use glam::{Mat4, Vec3};
use kumite_game::soulcalibur2::data::Animation;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Shot {
    Arena,
    Entrance(usize),
    Victory(usize),
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
    pub shot: Shot,
    pub tick: usize,
    pub take: usize,
}
impl Cut {
    pub fn opening(mode: Mode, take: usize) -> Option<Self> {
        (mode != Mode::Practice).then_some(Self { shot: Shot::Arena, tick: 0, take })
    }
    pub fn winner(side: usize, take: usize) -> Self {
        Self { shot: Shot::Victory(side), tick: 0, take }
    }
    pub fn clip(self, fight: &Fight) -> Option<(usize, &Animation)> {
        let (seat, clips) = match self.shot {
            Shot::Arena => return None,
            Shot::Entrance(i) => (i, &fight.actors[i].style.entrances),
            Shot::Victory(i) => (i, &fight.actors[i].style.victories),
        };
        Some((seat, clips.get(self.take % clips.len().max(1))?))
    }
    pub fn duration(self, fight: &Fight) -> usize {
        if self.shot == Shot::Arena {
            150
        } else {
            self.clip(fight).map_or(1, |(_, clip)| clip.ticks)
        }
    }
    /// Estimated camera paths, expressed relative to the performing
    /// fighter. The first sword draw is seen from behind the right arm.
    /// Taki's third entrance ends with a high view across the floor.
    pub fn angles(self, fight: &Fight, progress: f32) -> (f32, f32) {
        let Some((seat, _)) = self.clip(fight) else { return (0., 0.) };
        let actor = &fight.actors[seat];
        let side = if actor.yaw.sin() >= 0. { 1. } else { -1. };
        let take = self.take % actor.style.entrances.len().max(1);
        let (turn, pitch) = match (self.shot, actor.style.owner, take) {
            (Shot::Entrance(_), 0, 0) => (0.18 + 0.65 * progress, -0.31 + 0.62 * progress),
            // Taki lands facing across the stage before turning away.
            // Travel around the outside of her sword arm on the first take.
            (Shot::Entrance(_), 2, 0) => (1.42 + 1.04 * progress, -0.22 + 0.27 * progress),
            (Shot::Entrance(_), 2, 2) => (1.15 - 0.32 * progress, 0.01 + 0.26 * progress),
            (Shot::Entrance(_), 8, 0) => (0.89 - 0.58 * progress, -0.35 + 0.06 * progress),
            _ => (0.49 + progress * 0.76, 0.07 - 0.14 * progress),
        };
        (side * turn, pitch)
    }
    pub fn holding(self, fight: &Fight) -> bool {
        matches!(self.shot, Shot::Victory(_)) && self.tick + 1 >= self.duration(fight)
    }
    pub fn step(self, fight: &Fight) -> Option<Self> {
        if self.holding(fight) {
            return Some(self);
        }
        if self.tick + 1 < self.duration(fight) {
            return Some(Self { tick: self.tick + 1, ..self });
        }
        let shot = match self.shot {
            Shot::Arena => Shot::Entrance(0),
            Shot::Entrance(0) => Shot::Entrance(1),
            _ => return None,
        };
        Some(Self { shot, tick: 0, ..self })
    }
}

/// Core body joints only. A raised weapon or a long ponytail should
/// not cause the camera to zoom out. Include the feet in inverted poses.
pub(super) struct Framing {
    center: Vec3,
    points: [Vec3; 21],
    pub head: Vec3,
    pub ground: Vec3,
}
impl Framing {
    pub fn new(bones: &[Mat4], ground: Vec3) -> Self {
        let head = bones.get(3).map_or(Vec3::Y, |bone| bone.w_axis.truncate());
        let points = std::array::from_fn(|i| bones.get(i).map_or(head, |bone| bone.w_axis.truncate()));
        let mut low = head - Vec3::splat(0.18);
        let mut high = head + Vec3::splat(0.23);
        for point in points {
            low = low.min(point);
            high = high.max(point);
        }
        Self { center: (low + high) * 0.5, points, head, ground }
    }
    pub(super) fn fight_height(bodies: &[Self; 2], focus: f32) -> (f32, f32) {
        let mut top = focus + 1.08;
        let mut bottom = focus - 1.08;
        for point in bodies.iter().flat_map(|body| &body.points) {
            top = top.max(point.y + 0.32);
            bottom = bottom.min(point.y - 0.16);
        }
        // Ease in clearance for the life bars as a fighter rises. Leave
        // the normal camera alone when a planted foot shifts slightly.
        let lift = top - (focus + 1.08);
        bottom = bottom.max(focus - 1.08 - lift);
        top += (lift * 0.65).min((top - bottom) * 0.17);
        ((top + bottom) * 0.5, (top - bottom) * 0.5)
    }
    pub fn camera(&self, turn: f32, pitch: f32, progress: f32, aspect: f32, entrance: bool) -> (Vec3, Vec3, f32) {
        // A narrow view needs a longer camera arm. Reduce the tilt
        // before fitting the pose to keep the lens above the stage.
        let tilt = pitch * aspect.clamp(0.25, 1.);
        let toward = Vec3::new(turn.sin(), tilt, turn.cos()).normalize();
        let right = Vec3::Y.cross(toward).normalize();
        let up = toward.cross(right);
        // The US Arcade entrances cut to a waist-up shot. Ease back to
        // a full silhouette as a fighter crouches or turns upside down.
        let close = if entrance { ((self.head.y - self.ground.y - 0.85) / 0.55).clamp(0., 1.) } else { 0. };
        // Anchor close shots to the hips and head. Raised arms must
        // not lift the whole view and make the torso drift out of frame.
        let torso = self.points[12].lerp(self.head, 0.44);
        let target = self.center.lerp(self.head, 0.16).lerp(torso, close);
        // Each point sets a lower bound on the lens distance. Account for
        // its actual depth, including limbs that reach towards the lens.
        let mut distance = 3.88 - 0.57 * progress - close * (1.35 - 0.12 * progress);
        for (i, point) in self.points.iter().enumerate() {
            let p = *point - target;
            let margin = if i == 3 { 0.265 } else { 0.10 };
            let h = p.dot(up);
            let height = (h.abs() + margin)
                / if h < 0. {
                    0.83 + 1.65 * close
                } else if (4..12).contains(&i) {
                    1. + 0.42 * close
                } else {
                    1.
                };
            let width = (p.dot(right).abs() + margin) / aspect.max(0.1);
            distance = distance.max(p.dot(toward) + height.max(width) / 0.315_f32.tan());
        }
        let eye = target + toward * distance;
        (eye, target, distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elevated_reaction_keeps_the_head_below_the_hud_and_the_opponents_feet_visible() {
        let mut bones = [Mat4::IDENTITY; 21];
        bones[3] = Mat4::from_translation(Vec3::Y * 1.65);
        let standing = || Framing::new(&bones, Vec3::ZERO);
        let focus = 1.08;
        let (rest, _) = Framing::fight_height(&[standing(), standing()], focus);
        assert!((rest - focus).abs() < 0.001);
        // Voldo's authored reaction to Cassandra on the bridge lifts
        // his hips by a metre and can freeze there during a ring-out.
        let raised = bones.map(|m| Mat4::from_translation(Vec3::Y * 1.06) * m);
        let elevated = Framing::new(&raised, Vec3::ZERO);
        let head = elevated.head.y;
        let (target, extent) = Framing::fight_height(&[elevated, standing()], focus);
        assert!(target - extent < 0.);
        assert!(head + 0.2 < target + extent * 0.76);
    }

    #[test]
    fn upright_entrance_closes_in_without_cutting_off_the_face() {
        let mut bones = [Mat4::IDENTITY; 21];
        bones[3] = Mat4::from_translation(Vec3::Y * 1.65);
        let f = Framing::new(&bones, Vec3::ZERO);
        let (eye, goal, d) = f.camera(0.8, 0.0, 0.4, 1.78, true);
        assert!(d < f.camera(0.8, 0.0, 0.4, 1.78, false).2);
        let toward = (eye - goal).normalize();
        let up = toward.cross(Vec3::Y.cross(toward)).normalize();
        assert!((f.head - eye).dot(up) + 0.25 < (eye - f.head).dot(toward) * 0.315_f32.tan());
    }

    #[test]
    fn the_wrist_can_rise_without_lifting_the_camera_target() {
        let mut b = [Mat4::IDENTITY; 21];
        b[3] = Mat4::from_translation(Vec3::Y * 1.55);
        b[12] = Mat4::from_translation(Vec3::Y);
        let a = Framing::new(&b, Vec3::ZERO);
        b[7] = Mat4::from_translation(Vec3::new(0.21, 2.1, 0.13));
        let raised = Framing::new(&b, Vec3::ZERO);
        for aspect in [0.55, 4. / 3., 16. / 9.] {
            let (eye, target, _) = raised.camera(0.32, -0.32, 0.26, aspect, true);
            let (_, rest, _) = a.camera(0.32, -0.32, 0.26, aspect, true);
            assert!(eye.y > 0. && target.abs_diff_eq(rest, 0.0001));
        }
    }

    #[test]
    fn inverted_fighters_remain_in_the_shot() {
        let mut bones = [Mat4::IDENTITY; 21];
        bones[3] = Mat4::from_translation(Vec3::new(1.5, 0.21, 0.));
        bones[19] = Mat4::from_translation(Vec3::new(1.1, 2.4, 0.4));
        let framing = Framing::new(&bones, Vec3::ZERO);
        for aspect in [0.6, 4. / 3., 16. / 9.] {
            let (eye, goal, _) = framing.camera(-0.7, 0.1, 0.9, aspect, true);
            let look = (goal - eye).normalize();
            let side = look.cross(Vec3::Y).normalize();
            let up = side.cross(look);
            for m in bones {
                let v = m.w_axis.truncate() - eye;
                let height = v.dot(look) * (0.315_f32).tan();
                assert!(v.dot(up).abs() < height);
                assert!(v.dot(side).abs() < height * aspect);
            }
        }
    }
}
