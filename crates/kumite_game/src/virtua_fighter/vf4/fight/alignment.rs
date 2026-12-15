//! Evolution's opponent-height adjustment (mot_leaf_data_make 0x2a5a30).
//! This changes pose targets before IK; it does not scale the fighter.
use super::{rig, Move};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub(super) struct Alignment {
    active: bool,
    strength: f32,
    amplitude: f32,
    target: [f32; 5],
    weights: [f32; 5],
}

impl Alignment {
    pub fn start(&mut self, motion: Option<&Move>, basic: &Value, mirror: bool, limbs: &[(u32, usize)]) {
        if let Some(attack) = motion.filter(|m| m.flags & 0x4000 != 0).and_then(|m| m.attack) {
            let table = &basic["attack_alignment"];
            let reaction = usize::from(attack.reaction);
            let reaction = if mirror { limbs.get(reaction).map_or(reaction, |limb| limb.1) } else { reaction };
            let row = table["reactions"][reaction].as_u64().unwrap_or(0) as usize;
            self.target = std::array::from_fn(|i| table["weights"][row][i].as_f64().unwrap_or(0.0) as f32);
        }
    }

    pub fn update(&mut self, motion: Option<&Move>, frame: f32, difference: f32, opponent_flags: u32) {
        if difference <= 0.01 {
            self.active = false;
            self.strength = 0.0;
            self.amplitude = 0.0;
            return;
        }
        self.amplitude = difference * 0.75;
        let strike = motion.filter(|m| m.flags & 0x4000 != 0 && m.attack.is_some_and(|a| matches!(a.hit_level, 1 | 2 | 4 | 7 | 8 | 9 | 10)));
        if let Some(m) = strike {
            let first = m.hit_start.unwrap_or(0) as f32;
            let last = m.hit_end.unwrap_or(0) as f32;
            let recovery = m.recovery_end.unwrap_or(-1) as f32;
            let adjust = opponent_flags & 0x40 == 0 || opponent_flags & 0x20_0000 != 0;
            if frame < first {
                if adjust {
                    self.strength += (1.0 - self.strength) / (first - frame);
                }
                self.active = true;
            } else if frame < last {
                if adjust {
                    self.strength = 1.0;
                }
            } else if frame < recovery {
                self.strength -= self.strength / (recovery - frame);
            } else {
                self.strength = 0.0;
                self.active = false;
            }
        } else if motion.is_some_and(|m| m.flags & 0x200 != 0) {
            self.strength = 0.0;
            self.active = false;
        } else if self.active {
            self.strength *= 0.85;
            if self.strength < 0.01 {
                self.strength = 0.0;
                self.active = false;
            }
        }
        for (weight, target) in self.weights.iter_mut().zip(self.target) {
            *weight = if self.active { *weight + (target - *weight) * 0.5 } else { 0.0 };
        }
    }

    pub fn apply(&self, pose: &mut rig::Sampled, hip_offset: f32, character: usize) {
        let amount = self.amplitude * self.strength;
        // mot_recalc_rot_loop shifts the motion frame before the limb
        // targets are transformed. In the rig's node-0-space channels this
        // moves all targets together, including the torso and head.
        let translation = hip_offset + self.weights[0] * amount;
        for channel in &mut pose[40..=46] {
            channel.0[1] += translation;
        }
        // 0x2a6c70: shorter characters also raise the leg IK targets, with
        // Shun/Aoi's additional foot corrections from the original routine.
        if hip_offset < 0.0 {
            let correction = -hip_offset
                + match character {
                    3 => -0.02,
                    10 => 0.025,
                    _ => 0.0,
                };
            for node in [42, 43] {
                pose[node].0[1] += correction;
            }
        }
        // 0x2a6d10 maps the four limb roots to their hand/foot targets.
        for (node, weight) in [40, 41, 42, 43].into_iter().zip(&self.weights[1..]) {
            pose[node].0[1] += weight * amount;
        }
    }
}
