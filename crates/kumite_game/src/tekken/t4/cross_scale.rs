//! Convert T4's authored body units to the shared crossover metre.
//! The controller, converted packs and standalone T4 mode stay in native units.
use super::*;
use crate::tekken;
use kumite_sim::crossover::{Contact, Grab, Sweep, View};

// Cross-fight can load T4 without mounting Tag. These are head-to-ankle
// distances in metres measured on the shared Tag rigs, rounded to 0.01 mm.
// The pack test checks them against the original model records. Keeping them
// independent of locally installed games also keeps rollback deterministic.
pub(super) fn tag_span(character: u16, costume: u8) -> Option<f32> {
    Some(match character {
        0 | 2 => 1.462,              // Paul, Lei
        1 | 6 | 9 => 1.442,          // Law, Hwoarang, Jin
        3 => 1.54972,                // King
        4 => 1.48715,                // Yoshimitsu
        5 => 1.43892,                // Nina
        7 => 1.36246,                // Xiaoyu
        8 if costume == 2 => 1.5351, // Eddy, only on Christie's third model
        10 => 1.3754,                // Julia
        12 => 1.49124,               // Bryan
        13 | 15 => 1.41316,          // Heihachi, Lee / Violet
        14 => 1.45012,               // Kazuya
        _ => return None,
    })
}

fn stature(c: &Character, names: [&str; 3]) -> Option<f32> {
    let joint = |name| {
        let j = c.joints.iter().position(|&n| c.nodes[n].name == name)?;
        let m = c.inverse_bind.get(j)?;
        (m.is_finite() && m.determinant().abs() > f32::EPSILON).then(|| m.inverse().w_axis.y)
    };
    Some(joint(names[0])? - (joint(names[1])? + joint(names[2])?) * 0.5)
}

fn sweeps(volumes: &mut [Sweep], scale: f32) {
    for v in volumes {
        v.from *= scale;
        v.to *= scale;
        v.radius *= scale;
    }
}

impl T4Fight {
    /// Match the same fighter's standing head-to-ankle span in the metre-based
    /// TTT roster. Hair, footwear and animated crouching never affect this ratio.
    pub fn crossover_calibrate(&mut self) {
        let previous = self.crossover_scale;
        let target = tag_span(self.lists[0].character, self.costume[0]);
        let source = stature(&self.characters[0], ["bone_003", "bone_015", "bone_019"]);
        self.crossover_scale = target.zip(source).map_or(1.0, |(a, b)| a / (b / tekken::UNITS));
        if !self.crossover_scale.is_finite() || !(0.75..=1.25).contains(&self.crossover_scale) {
            log::warn!("Invalid crossover body calibration; retaining native T4 units");
            self.crossover_scale = 1.0;
        }
        // T4/TTT's diffuse pass deliberately keeps the authored normal length.
        // Compensate the placement scale so stature does not dim the fighter.
        if previous != self.crossover_scale {
            for character in &mut self.characters {
                for v in &mut Arc::make_mut(character).vertices {
                    v.normal = v.normal.map(|n| n * previous / self.crossover_scale);
                }
            }
        }
    }

    pub fn crossover_scale(&self) -> f32 {
        self.crossover_scale
    }

    pub fn crossover_pose(&self, seat: usize) -> (Vec<Mat4>, Mat4) {
        let (pose, place) = self.pose(seat);
        (pose, Mat4::from_scale(Vec3::splat(self.crossover_scale)) * place)
    }

    pub fn crossover_camera(&self) -> (Vec3, Vec3, Option<f32>) {
        let (eye, target, fov) = self.camera();
        (eye * self.crossover_scale, target * self.crossover_scale, fov)
    }

    pub fn crossover_shot_view(&self) -> Option<(Vec3, Vec3, f32)> {
        self.shot_view().map(|(eye, target, fov)| (eye * self.crossover_scale, target * self.crossover_scale, fov))
    }

    pub fn crossover_view(&self, seat: usize) -> View {
        let mut v = self.fight.p[seat].crossover_view(self.list(seat), self.crossover_floor / tekken::UNITS);
        v.position *= self.crossover_scale;
        v.head = v.head.map(|h| h * self.crossover_scale);
        sweeps(&mut v.hurt, self.crossover_scale);
        if let Some(a) = &mut v.attack {
            sweeps(&mut a.volumes, self.crossover_scale);
        }
        v
    }

    pub fn crossover_position(&self) -> Vec3 {
        let h = self.fight.p[0].hips;
        Vec3::new(h[0], self.crossover_floor, h[2]) * (self.crossover_scale / tekken::UNITS)
    }

    pub(crate) fn crossover_body(&self) -> Vec<Sweep> {
        let mut v = self.fight.p[0].crossover_body(self.crossover_floor / tekken::UNITS);
        sweeps(&mut v, self.crossover_scale);
        v
    }

    pub(crate) fn crossover_grab(&self) -> Option<Grab> {
        let mut g = self.fight.p[0].crossover_grab(&self.lists[0], self.crossover_floor / tekken::UNITS)?;
        sweeps(&mut g.volumes, self.crossover_scale);
        Some(g)
    }

    pub(crate) fn crossover_shift(&mut self, seat: usize, delta: Vec3) {
        let delta = delta * (tekken::UNITS / self.crossover_scale);
        self.fight.p[seat].crossover_shift([delta.x, delta.z]);
    }

    /// `contact` on side `seat`: 0 the fighter, 1 the CPU's stand-in for the foreign fighter.
    pub(crate) fn crossover_hit(&mut self, seat: usize, contact: &Contact) {
        let mut local = contact.clone();
        local.point /= self.crossover_scale;
        if let Some(impulses) = &mut local.attack.impulses {
            for i in impulses {
                i.speed /= self.crossover_scale;
                i.travel /= self.crossover_scale;
            }
        }
        if seat == 1 {
            self.fight.crossover_stand_in_hit(&self.lists[1], &local);
        } else {
            self.fight.p[0].crossover_hit(&self.lists[0], &local);
        }
    }
}
