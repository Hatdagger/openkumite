//! Render-only secondary motion. A swing chain is posed after the head
//! and before skinning. No hair state enters the fight simulation.
use glam::{Mat4, Quat, Vec3};
use ok_soulcalibur2_converter::model::Model;

#[derive(Default)]
pub(super) struct Hair {
    links: Vec<Link>,
    stamp: Option<(u8, usize)>,
    head: Vec3,
}
struct Link {
    joint: usize,
    parent: usize,
    local: Mat4,
    length: f32,
    gravity: f32,
    tip: Vec3,
    velocity: Vec3,
    rotation: Quat,
}

// Only the swing roots attached to ATAMA. Earrings, helmets and other
// head accessories have their own controllers and must retain their pose.
fn strand(name: &str) -> Option<bool> {
    let name = name.strip_suffix("__swing")?.to_ascii_lowercase();
    if ["poni", "pony", "mage", "osage"].iter().any(|p| name.starts_with(p)) {
        return Some(true);
    }
    ["kam", "gami", "hair", "momi", "maeke", "sideke", "eriasi", "side", "ubuge", "hear", "topke", "teppen", "suso", "toubu"].iter().any(|s| name.contains(s)).then_some(false)
}

impl Hair {
    pub(super) fn new(model: &Model) -> Self {
        let mut links = Vec::<Link>::new();
        let mut index = vec![None::<usize>; model.joints.len()];
        // The next joint is the tip of a segment. For a terminal joint
        // measure its extent along local X in the skinned costume instead.
        let mut reach = vec![0.0_f32; model.joints.len()];
        for w in &model.weights {
            if !w.world_space
                && w.position.w > 0.3
                && let Some(x) = reach.get_mut(w.joint as usize)
            {
                *x = x.max(w.position.x / w.position.w);
            }
        }
        for (joint, bone) in model.joints.iter().enumerate() {
            let Some(parent) = bone.parent else { continue };
            let gravity = if parent == 3 {
                let Some(tied) = strand(&bone.name) else { continue };
                // A tuft can share the base of a topknot while its own
                // joint is named as ordinary hair. Include the whole bundle.
                if !tied && bone.translation.x < -0.12 {
                    0.64
                } else if tied {
                    0.46
                } else {
                    0.045
                }
            } else if let Some(id) = index[parent] {
                let previous = &mut links[id];
                if bone.translation.x > 0.005 {
                    previous.length = bone.translation.x.clamp(0.015, 0.32);
                }
                (previous.gravity * 1.40).min(0.92)
            } else {
                continue;
            };
            index[joint] = Some(links.len());
            links.push(Link { joint, parent, local: bone.local(), length: reach[joint].clamp(0.025, 0.30), gravity, tip: Vec3::ZERO, velocity: Vec3::ZERO, rotation: Quat::IDENTITY });
        }
        // Some tied sections have no intermediate joints. Let the long
        // panels fall as a bundle instead of spreading along their bind axes.
        for link in &mut links {
            if link.parent == 3 && link.gravity > 0.4 && link.length > 0.18 {
                link.gravity = 0.70;
            }
        }
        Self { links, ..Self::default() }
    }
    pub(super) fn pose(&mut self, bones: &mut [Mat4], stamp: (u8, usize), floor: f32) {
        if self.links.is_empty() || bones.len() < 13 {
            return;
        }
        let head = bones[3].transform_point3(Vec3::Z * 0.088);
        let neck = bones[2].w_axis.truncate();
        let torso = bones[12].w_axis.truncate();
        let shoulders = [5, 9].map(|i| bones[i].w_axis.truncate());
        let elapsed = match self.stamp {
            Some((round, time)) if round == stamp.0 && self.head.distance_squared(head) < 0.36 => stamp.1.checked_sub(time).filter(|n| *n <= 4),
            _ => None,
        };
        self.head = head;
        self.stamp = Some(stamp);
        for link in &mut self.links {
            let bind = bones[link.joint].x_axis.truncate().normalize_or_zero();
            let base = bones[link.parent] * link.local;
            let pivot = base.w_axis.truncate();
            let axis = base.x_axis.truncate().normalize_or_zero();
            // A second view, pause or hit stop must not integrate again.
            if elapsed != Some(0) {
                let rest = bind.lerp(Vec3::NEG_Y, link.gravity).try_normalize().unwrap_or(bind);
                let desired = pivot + rest * link.length;
                let flex = link.gravity;
                let prior = link.tip;
                let aim = if let Some(ticks) = elapsed {
                    let momentum = link.velocity * 0.83_f32.powi(ticks as i32);
                    let spring = (0.32 + flex * 0.55).powi(ticks as i32);
                    desired.lerp(prior + momentum * ticks as f32, spring)
                } else {
                    desired
                };
                let mut tip = pivot + (aim - pivot).try_normalize().unwrap_or(rest) * link.length;
                if flex > 0.15 {
                    avoid(&mut tip, head, head, 0.115);
                    avoid(&mut tip, neck, torso, 0.17);
                    avoid(&mut tip, shoulders[0], shoulders[1], 0.092);
                }
                tip.y = tip.y.max(floor + 0.018);
                let direction = (tip - pivot).try_normalize().unwrap_or(rest);
                // Limit bending relative to the strand's natural fall so a
                // sudden reversal cannot flip a fringe through the face.
                let limit = 0.15 + flex * 0.85;
                let turn = Quat::from_rotation_arc(rest, direction);
                let angle = turn.angle_between(Quat::IDENTITY);
                let dir = if angle > limit { Quat::IDENTITY.slerp(turn, limit / angle) * rest } else { direction };
                link.tip = pivot + dir * link.length;
                link.velocity = elapsed.map_or(Vec3::ZERO, |ticks| ((link.tip - prior) / ticks as f32).clamp_length_max(0.085));
                link.rotation = Quat::from_rotation_arc(axis, dir);
            }
            let mut posed = Mat4::from_quat(link.rotation) * base;
            // Rotate the basis only. Preserve the exact shared endpoint
            // even when the fighter is far from the world origin.
            posed.w_axis = base.w_axis;
            bones[link.joint] = posed;
        }
    }
}

fn avoid(point: &mut Vec3, a: Vec3, b: Vec3, radius: f32) {
    let line = b - a;
    let closest = a + line * (((*point - a).dot(line) / line.length_squared().max(1e-8)).clamp(0., 1.));
    let delta = *point - closest;
    if delta.length_squared() < radius * radius {
        *point = closest + delta.try_normalize().unwrap_or(Vec3::NEG_X) * radius;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ok_soulcalibur2_converter::model::Joint;

    fn costume() -> Model {
        let empty = Joint { name: "".into(), parent: None, translation: Vec3::ZERO, rotation: Vec3::ZERO };
        let mut joints = vec![empty; 21];
        for (j, name, parent, offset) in [(13, "PONI1__swing", 3, 0.), (14, "PONI2__swing", 13, 0.1), (15, "PONI3__swing", 14, 0.10), (16, "earringR1__swing", 3, 0.02)] {
            joints[j].name = name.into();
            joints[j].parent = Some(parent);
            joints[j].translation = Vec3::X * offset;
        }
        Model { joints, ..Model::default() }
    }

    #[test]
    fn hair_keeps_its_roots_lengths_and_tick_on_pause() {
        let body = costume();
        let mut hair = Hair::new(&body);
        let mut original = model_pose(&body);
        let mut bones = original.clone();
        hair.pose(&mut bones, (1, 4), 0.);
        assert_eq!(bones[16], original[16]);
        assert_eq!(bones[13].w_axis, original[13].w_axis);
        assert!(bones[15].w_axis.y < bones[13].w_axis.y);
        let mut repeated = original.clone();
        hair.pose(&mut repeated, (1, 4), 0.);
        assert_eq!(repeated, bones);
        let shift = Vec3::Z * 0.06;
        for i in [3, 13, 14, 15, 16] {
            original[i].w_axis += shift.extend(0.);
        }
        let mut moved = original.clone();
        hair.pose(&mut moved, (1, 5), 0.);
        assert!(moved[15].w_axis.z < moved[13].w_axis.z);
        for j in [13, 14] {
            assert!((moved[j + 1].w_axis.distance(moved[j].w_axis) - 0.10).abs() < 1e-5);
        }
        let mut fresh = original.clone();
        Hair::new(&body).pose(&mut fresh, (2, 0), 0.);
        hair.pose(&mut original, (2, 0), 0.);
        assert_eq!(fresh, original);
    }
    fn model_pose(body: &Model) -> Vec<Mat4> {
        let mut pose = ok_soulcalibur2_converter::model::world(&body.joints).unwrap();
        for i in [3, 13, 14, 15, 16] {
            pose[i].w_axis += Vec3::Y.extend(0.);
        }
        pose
    }
    #[test]
    fn collision_moves_a_strand_out_of_the_neck() {
        let mut p = Vec3::new(0.02, 0.3, 0.);
        avoid(&mut p, Vec3::ZERO, Vec3::Y, 0.11);
        assert!((p.x - 0.11).abs() < 1e-6);
        assert_eq!(p.y, 0.3);
    }
}
