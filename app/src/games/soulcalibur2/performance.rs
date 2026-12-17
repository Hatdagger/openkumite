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
    pub fn camera(&self, turn: f32, progress: f32, aspect: f32, entrance: bool) -> (Vec3, Vec3, f32) {
        let toward = Vec3::new(turn.sin(), 0.07 - 0.14 * progress, turn.cos()).normalize();
        let right = Vec3::Y.cross(toward).normalize();
        let up = toward.cross(right);
        // The US Arcade entrances cut to a waist-up shot. Ease back to
        // a full silhouette as a fighter crouches or turns upside down.
        let close = if entrance { ((self.head.y - self.ground.y - 0.85) / 0.55).clamp(0., 1.) } else { 0. };
        let target = self.center.lerp(self.head, 0.16 + 0.38 * close);
        // Each point sets a lower bound on the lens distance. Account for
        // its actual depth, including limbs that reach towards the lens.
        let mut distance = 3.88 - 0.57 * progress - close * (1.30 - 0.23 * progress);
        for (i, point) in self.points.iter().enumerate() {
            let p = *point - target;
            let margin = if i == 3 { 0.29 } else { 0.13 };
            let h = p.dot(up);
            let height = (h.abs() + margin) / if h < 0. { 0.83 + 1.4 * close } else { 1. };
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
    fn upright_entrance_closes_in_without_cutting_off_the_face() {
        let mut bones = [Mat4::IDENTITY; 21];
        bones[3] = Mat4::from_translation(Vec3::Y * 1.65);
        let f = Framing::new(&bones, Vec3::ZERO);
        let (eye, goal, d) = f.camera(0.8, 0.4, 1.78, true);
        assert!(d < f.camera(0.8, 0.4, 1.78, false).2);
        let toward = (eye - goal).normalize();
        let up = toward.cross(Vec3::Y.cross(toward)).normalize();
        assert!((f.head - eye).dot(up) + 0.25 < (eye - f.head).dot(toward) * 0.315_f32.tan());
    }

    #[test]
    fn inverted_fighters_remain_in_the_shot() {
        let mut bones = [Mat4::IDENTITY; 21];
        bones[3] = Mat4::from_translation(Vec3::new(1.5, 0.21, 0.));
        bones[19] = Mat4::from_translation(Vec3::new(1.1, 2.4, 0.4));
        let framing = Framing::new(&bones, Vec3::ZERO);
        for aspect in [0.6, 4. / 3., 16. / 9.] {
            let (eye, goal, _) = framing.camera(-0.7, 0.9, aspect, true);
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
