//! Shared disc hand motions in ROOT.OLK 4/2. Each digit has a rotating
//! base and two hinges. Both hands share the same right-handed data.
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Quat, Vec3};
use ok_soulcalibur2_converter::{
    archive::sections,
    model::Joint,
    motion::{Bank, Clip},
};
use std::{f32::consts::TAU, path::Path};

use super::data::{record, Animation, Frame};

type Fingers = [Quat; 15];

/// The two translations before the weapon tracks are wrist goals,
/// relative to the clavicles. The PS2 only applies them on selected
/// performances. A motion can carry goals even when they are disabled.
#[derive(Default)]
pub(super) struct Wrists(Vec<[Vec3; 2]>);
impl Wrists {
    pub(super) fn read(clip: &Clip<'_>) -> Result<Self> {
        ensure!(clip.mask & (3 << 23) == (3 << 23), "missing wrist channels");
        let offset = super::data::body_width(clip.mask);
        let mut keys = Vec::new();
        for sample in clip.samples()? {
            let coords = sample.get(offset..offset + 6).context("incomplete wrist keys")?;
            let point = |start: usize| Vec3::new(coords[start] as f32, coords[start + 1] as f32, coords[start + 2] as f32) * clip.translation_scale;
            keys.push([point(0), point(3)]);
        }
        Ok(Self(keys))
    }

    fn pose(&self, anim: &Animation, tick: usize, joints: &[Joint], bones: &mut [Mat4]) {
        if self.0.is_empty() || bones.len() != joints.len() || bones.len() < 12 {
            return;
        }
        let t = tick.min(anim.ticks - 1);
        let (i, f) = (t / anim.step, (t % anim.step) as f32 / anim.step as f32);
        for (side, base) in [4, 8].into_iter().enumerate() {
            let key = self.0[i][side].lerp(self.0[(i + 1).min(self.0.len() - 1)][side], f);
            let target = bones[base].transform_point3(key);
            let arm = [base + 1, base + 2, base + 3];
            let pole = -bones[base + 1].y_axis.truncate();
            crate::ik::solve_chain(bones, arm, target, Quat::IDENTITY, pole, |pose, j, pivot, q| {
                let turn = Mat4::from_rotation_translation(q, pivot - q * pivot);
                // Follow the rig so sleeves and finger roots stay attached.
                for (i, bone) in pose.iter_mut().enumerate().skip(j) {
                    let mut parent = i;
                    while parent > j {
                        let Some(next) = joints[parent].parent.filter(|&p| p < parent) else { break };
                        parent = next;
                    }
                    if parent == j {
                        *bone = turn * *bone;
                    }
                }
            });
        }
    }
}

impl Animation {
    /// Applied only by the presentation renderer, before posing the fingers.
    pub fn place_wrists(&self, tick: usize, joints: &[Joint], bones: &mut [Mat4]) {
        self.wrists.pose(self, tick, joints, bones);
    }
}

struct Motion {
    keys: Vec<Fingers>,
    step: usize,
    ticks: usize,
}
impl Motion {
    fn read(bank: &Bank<'_>, id: usize) -> Result<Self> {
        let clip = bank.clip(id)?;
        ensure!(clip.mask == 0x7fff && clip.frames <= 512, "invalid finger channels");
        let mut keys = Vec::new();
        for key in clip.samples()? {
            ensure!(key.len() == 25, "invalid hand key");
            let mut joints = [Quat::IDENTITY; 15];
            for (digit, raw) in key.as_chunks::<5>().0.iter().enumerate() {
                let [angle, heading, elevation, middle, tip] = raw.map(|v| f32::from(v) * (TAU / 65536.));
                let (sh, ch) = heading.sin_cos();
                let (se, ce) = elevation.sin_cos();
                let start = digit * 3;
                joints[start] = Quat::from_axis_angle(Vec3::new(ch * ce, se, -sh * ce), angle);
                joints[start + 1] = Quat::from_rotation_z(middle);
                joints[start + 2] = Quat::from_rotation_z(tip);
            }
            keys.push(joints)
        }
        ensure!(!keys.is_empty(), "empty hand motion");
        Ok(Self { keys, step: clip.step, ticks: clip.frames })
    }
    fn at(&self, tick: usize) -> Fingers {
        let t = tick % self.ticks;
        let i = t / self.step;
        let a = self.keys[i];
        if t.is_multiple_of(self.step) || i + 1 == self.keys.len() {
            return a;
        }
        let fraction = (t % self.step) as f32 / self.step as f32;
        std::array::from_fn(|j| a[j].slerp(self.keys[i + 1][j], fraction))
    }
}

fn mirror(q: Quat) -> Quat {
    // The costume mirrors translations about local Y. Reflect the
    // rotational axis as an axial vector to preserve the handedness.
    Quat::from_xyzw(-q.x, q.y, -q.z, q.w)
}

pub struct Hands {
    motions: std::collections::BTreeMap<usize, Motion>,
}

impl Hands {
    pub fn load(root: &Path) -> Result<Self> {
        let data = record(root, 4, 2)?;
        let parts = sections(&data);
        let bank = Bank::read(parts.get(1).context("missing hand bank")?)?;
        let mut motions = std::collections::BTreeMap::new();
        for id in [0, 1, 2, 7, 8, 20, 32, 33] {
            motions.insert(id, Motion::read(&bank, id)?);
        }
        Ok(Self { motions })
    }

    fn poses(&self, style: usize, frame: &Frame, tick: usize, performance: Option<&Animation>) -> [Fingers; 2] {
        // Default pairs measured in US builds. For the remaining styles,
        // use attachment parents to decide which hand needs a grip.
        let pair = match style {
            0 => [32, 33],
            2 => [1, 2],
            8 => [7, 8],
            23 => [0, 0],
            _ => [9, 13].map(|parent| if frame.held_by(parent) { 1 } else { 2 }),
        };
        std::array::from_fn(|side| {
            let mut result = self.motions[&pair[side]].at(tick);
            if let Some(anim) = performance
                && let Some((at, id)) = anim.hand_pose(side, tick)
            {
                let amount = ((tick - at + 1) as f32 / 5.).min(1.);
                let gesture = self.motions[&20].at(tick - at);
                let weight = if id == 3 { amount } else { 1. - amount };
                for (key, target) in result.iter_mut().zip(gesture) {
                    *key = key.slerp(target, weight)
                }
            }
            result
        })
    }

    pub fn pose(&self, joints: &[Joint], bones: &mut [Mat4], style: usize, frame: &Frame, tick: usize, performance: Option<&Animation>) {
        if !compatible(joints) || bones.len() < 60 {
            return;
        }
        for (side, hand) in self.poses(style, frame, tick, performance).into_iter().enumerate() {
            for (finger, q) in hand.into_iter().enumerate() {
                let i = 30 + side * 15 + finger;
                let q = if side == 0 { q } else { mirror(q) };
                let parent = if finger % 3 == 0 { 7 + side * 4 } else { i - 1 };
                bones[i] = bones[parent] * Mat4::from_rotation_translation(q, joints[i].translation);
            }
        }
    }
}

fn compatible(joints: &[Joint]) -> bool {
    joints.len() >= 60
        && (30..60).all(|i| {
            joints[i].parent
                == Some(if i % 3 == 0 {
                    if i < 45 {
                        7
                    } else {
                        11
                    }
                } else {
                    i - 1
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn sword_draw_matches_measured_wrists_without_twisting_weapon() -> Result<()> {
        use super::super::data::Style;
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let style = Style::load(&root, 0)?;
        let intro = &style.entrances[0];
        let world = Mat4::from_rotation_translation(Quat::from_rotation_y(1.1), Vec3::new(2., 0.2, -1.));
        // Clavicle-space positions measured from the original PS2 pose.
        for (tick, right, left) in [(45, [0.365, -0.161, 0.386], [0.109, -0.021, 0.500]), (84, [0.239, 0.242, 0.387], [-0.134, -0.305, 0.320]), (123, [0.148, 0.306, 0.409], [0.031, -0.331, 0.337])] {
            let before = intro.sample(tick).joint_matrices(&style.rig, world)?;
            let mut pose = before.clone();
            intro.place_wrists(tick, &style.rig, &mut pose);
            for (base, expected) in [(4, right), (8, left)] {
                let palm = pose[base + 3];
                let rel = pose[base].inverse() * palm;
                assert!(rel.w_axis.truncate().abs_diff_eq(Vec3::from_array(expected), 0.0002), "tick {tick} joint {base} {rel:?}");
                for (old, new) in before[base + 3].to_cols_array()[..12].iter().zip(palm.to_cols_array()) {
                    assert!((*old - new).abs() < 1e-4);
                }
                for j in base + 1..=base + 2 {
                    let length = |b: &[Mat4]| b[j + 1].w_axis.distance(b[j].w_axis);
                    assert!((length(&before) - length(&pose)).abs() < 1e-5);
                }
            }
            let after = pose.clone();
            style.idle.place_wrists(tick, &style.rig, &mut pose);
            assert_eq!(after, pose);
        }
        Ok(())
    }

    #[test]
    fn mirrored_hinges_curl_into_the_opposite_palm() {
        let q = Quat::from_rotation_z(1.);
        let right = q * Vec3::X;
        let left = mirror(q) * Vec3::X;
        assert!(right.y > 0.8 && left.y < -0.8);
        assert!((right.x - left.x).abs() < 1e-6);
        assert_eq!(mirror(mirror(q)), q);
        assert!(!compatible(&[]));
    }

    #[test]
    #[ignore = "needs OK_SC2"]
    fn grip_is_timed_and_does_not_move_the_weapon_parent() -> Result<()> {
        use super::super::data::Style;
        use ok_soulcalibur2_converter::{fighter_slot, model, texture};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let hands = Hands::load(&root)?;
        let style = Style::load(&root, 0)?;
        let intro = &style.entrances[0];
        for side in 0..2 {
            assert_eq!(intro.hand_pose(side, 70), Some((1, 3)));
            assert_eq!(intro.hand_pose(side, 110), Some((100, 0)));
        }
        // Independently measured in the US game. Both hand chains have
        // the same flexion magnitudes with opposite signs.
        let bent = hands.poses(0, &intro.sample(110), 110, Some(intro));
        for hand in bent {
            let curls: Vec<_> = hand.as_chunks::<3>().0.iter().flat_map(|d| [d[1], d[2]]).map(|q| (q.to_scaled_axis().z * (65536. / TAU)).round() as i32).collect();
            assert_eq!(curls, [6025, 6140, 8647, 5188, 11942, 7164, 11686, 7012, 12738, 7643]);
        }
        let mut count = 0;
        for i in 0..24 {
            for outfit in 0..8 {
                let id = fighter_slot(i) + outfit;
                if !root.join(format!("olk/4-{id}.bin")).is_file() {
                    break;
                }
                let bytes = record(&root, 4, id)?;
                let data = sections(&bytes)[0];
                let mesh = model::read(data, &texture::textures(data)?)?;
                assert!(compatible(&mesh.joints), "unexpected hand layout at {id}");
                count += 1;
                let mut bones = model::world(&mesh.joints)?;
                let initial = bones.clone();
                hands.pose(&mesh.joints, &mut bones, 0, &intro.sample(110), 110, Some(intro));
                assert_eq!(bones[..30], initial[..30]);
                assert_ne!(bones[34], initial[34]);
                for j in 30..60 {
                    let parent = bones[mesh.joints[j].parent.unwrap()];
                    let local = parent.inverse() * bones[j];
                    assert!(local.is_finite());
                    assert!(local.w_axis.truncate().distance(mesh.joints[j].translation) < 0.0001);
                }
            }
        }
        assert_eq!(count, 71);
        Ok(())
    }
}
