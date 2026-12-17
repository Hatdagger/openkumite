//! Costume helpers read the final limb pose, including planted feet and
//! wrist targets. They only deform the render mesh, never collision bones.
use glam::{EulerRot, Mat4, Quat, Vec3};
use ok_soulcalibur2_converter::model::Joint;

pub(super) struct Correctives {
    helpers: Vec<Helper>,
    plates: Vec<Plate>,
}

// The shoulder guard is articulated in short overlapping rows. Swing
// records in the US joint table store signed stops in 1/254 turns.
struct Plate {
    joint: usize,
    parent: usize,
    rest: Mat4,
    min: f32,
    max: f32,
}
impl Plate {
    fn read(data: &[u8], joints: &[Joint], joint: usize) -> Option<Self> {
        let j = &joints[joint];
        let name = j.name.strip_suffix("__swing")?;
        let name = name.strip_prefix('T').unwrap_or(name);
        if !name.starts_with("kataarm") {
            return None;
        }
        let parent = j.parent?;
        let offset = u32::from_le_bytes(data.get(16..20)?.try_into().ok()?) as usize;
        let start = offset.checked_add(64 * joint)?;
        let row = data.get(start..)?.get(..64)?;
        if row[63] != 11 {
            return None;
        }
        let radians = |v: u8| f32::from(v as i8) * (std::f32::consts::PI / 127.);
        let (mut min, mut max) = (radians(row[55]), radians(row[54]));
        // The first row rests against the upper arm. Estimate its contact
        // angle from the measured sword draw. Outer rows use both stops.
        if joints[parent].name.contains("__slerp_KATA_") {
            let contact = 0.304;
            if j.rotation.y > 0. {
                max = max.min(contact);
            } else {
                min = min.max(-contact);
            }
        }
        (min <= max).then(|| Self { joint, parent, rest: j.local(), min, max })
    }

    fn pose(&self, bones: &mut [Mat4]) {
        let base = bones[self.parent] * self.rest;
        let down = (-base.y_axis.y).atan2((-base.x_axis.y).max(0.01));
        bones[self.joint] = base * Mat4::from_rotation_z(down.clamp(self.min, self.max));
    }
}

enum Motion {
    Swing(f32),
    Hinge,
    Untwist(f32),
}
struct Helper {
    parent: usize,
    source: usize,
    rest: Quat,
    motion: Motion,
    // Joint and its rigid attachments, in parent order.
    branch: Vec<usize>,
}

fn controller(joints: &[Joint], root: usize) -> Option<Helper> {
    let joint = &joints[root];
    let parent = joint.parent?;
    let (_, rule) = joint.name.split_once("__")?;
    let (source, motion) = if let Some(rule) = rule.strip_prefix("slerp_") {
        let (name, percent) = rule.strip_suffix("_x0")?.split_once("__i")?;
        let amount = percent.parse::<u8>().ok()?;
        if amount > 100 {
            return None;
        }
        (name, Motion::Swing(f32::from(amount) * 0.01))
    } else if let Some(name) = rule.strip_prefix("rot_").and_then(|s| s.strip_suffix("__z50")) {
        (name, Motion::Hinge)
    } else {
        let amount = match rule {
            "prot_x0" => 1.,
            "prot_x50" => 0.5,
            _ => return None,
        };
        (joints.get(parent)?.name.as_str(), Motion::Untwist(amount))
    };
    let source = joints[..root].iter().position(|j| j.name == source)?;
    let base = joints[source].parent?;
    let expected_parent = if matches!(motion, Motion::Untwist(_)) { source } else { base };
    if parent != expected_parent {
        return None;
    }
    let rest = Quat::from_mat4(&joints[source].local());
    let mut branch = vec![root];
    for (child, j) in joints.iter().enumerate().skip(root + 1) {
        if j.parent.is_some_and(|p| branch.contains(&p)) {
            branch.push(child);
        }
    }
    Some(Helper { parent: base, source, rest, motion, branch })
}

impl Correctives {
    pub(super) fn new(joints: &[Joint], data: &[u8]) -> Self {
        let helpers = (0..joints.len()).filter_map(|i| controller(joints, i)).collect();
        let plates = (0..joints.len()).filter_map(|i| Plate::read(data, joints, i)).collect();
        Self { helpers, plates }
    }

    pub(super) fn pose(&self, bones: &mut [Mat4]) {
        for helper in &self.helpers {
            let parent = Quat::from_mat4(&bones[helper.parent]);
            let limb = Quat::from_mat4(&bones[helper.source]);
            let local = (helper.rest.conjugate() * parent.conjugate() * limb).normalize();
            let rotation = match helper.motion {
                Motion::Swing(amount) => {
                    // Interpolate in bind space, then discard roll. Doing
                    // this in parent space twists the shoulder plates.
                    let axis = Quat::IDENTITY.slerp(local, amount) * Vec3::X;
                    Quat::from_euler(EulerRot::ZYX, axis.y.atan2(axis.x), (-axis.z).clamp(-1., 1.).asin(), 0.)
                }
                Motion::Hinge => {
                    let axis = local * Vec3::X;
                    Quat::from_rotation_z(0.5 * axis.y.atan2(axis.x))
                }
                // Blend out the parent's axial twist along the upper limb.
                // Near a full reversal the twist is indeterminate.
                Motion::Untwist(amount) => {
                    if local.w * local.w + local.x * local.x < 1e-6 {
                        continue;
                    }
                    let q = if local.w < 0. { -local } else { local };
                    Quat::from_rotation_x(-2. * amount * q.x.atan2(q.w))
                }
            };
            let base = bones[helper.branch[0]];
            let delta = base * Mat4::from_quat(rotation) * base.inverse();
            for &joint in &helper.branch {
                bones[joint] = delta * bones[joint];
            }
        }
        for plate in &self.plates {
            plate.pose(bones);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ok_soulcalibur2_converter::model;

    #[test]
    fn hinge_carries_attachments_and_preserves_the_arm() -> anyhow::Result<()> {
        let joint = |name: &str, parent| Joint { name: name.to_owned(), parent, rotation: Vec3::ZERO, translation: Vec3::X };
        let joints = [joint("KATA_R", None), joint("UDE_R", Some(0)), joint("HIJI_R__rot_UDE_R__z50", Some(0)), joint("plate", Some(2))];
        let mut pose = model::world(&joints)?;
        pose[1] *= Mat4::from_rotation_z(-1.);
        let arm = pose[1];
        Correctives::new(&joints, &[]).pose(&mut pose);
        assert_eq!(arm, pose[1]);
        assert!(pose[2].x_axis.truncate().abs_diff_eq(Quat::from_rotation_z(-0.5) * Vec3::X, 1e-5));
        assert!((pose[2].inverse() * pose[3]).abs_diff_eq(joints[3].local(), 1e-5));
        Ok(())
    }

    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn costume_helpers_follow_the_limbs_without_moving_the_fighter() -> anyhow::Result<()> {
        use kumite_game::soulcalibur2::data::{record, Style};
        use ok_soulcalibur2_converter::{archive::sections, fighter_slot, texture};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let style = Style::load(&root, 0)?;
        let intro = &style.entrances[0];
        let mut count = 0;
        for fighter in 0..24 {
            for outfit in 0..8 {
                let slot = fighter_slot(fighter) + outfit;
                if !root.join(format!("olk/4-{slot}.bin")).is_file() {
                    break;
                }
                let bytes = record(&root, 4, slot)?;
                let data = sections(&bytes)[0];
                let mesh = model::read(data, &texture::textures(data)?)?;
                let helpers = Correctives::new(&mesh.joints, data);
                let mut pose = intro.sample(84).matrices(&mesh, Mat4::IDENTITY)?;
                intro.place_wrists(84, &mesh.joints, &mut pose);
                let before = pose.clone();
                helpers.pose(&mut pose);
                assert_eq!(&pose[..60], &before[..60]);
                assert!(pose.iter().all(|m| m.is_finite()));
                if (fighter, outfit) == (0, 0) {
                    assert_eq!(helpers.plates.len(), 20);
                    // Local X axes of the shoulder, hip, elbow, knee and armor in the PS2 sword draw.
                    for (joint, parent, axis) in [
                        (116, 4, [0.9038, 0.3785, 0.1998]),
                        (86, 12, [0.981, -0.1422, -0.132]),
                        (134, 5, [0.8879, -0.460, 0.]),
                        (107, 13, [0.9553, 0.2957, 0.]),
                        (138, 116, [0.998, 0., 0.0639]),
                        (162, 138, [0.9696, 0.2449, 0.]),
                        (192, 188, [0.9850, 0.1723, 0.]),
                    ] {
                        let v = (pose[parent].inverse() * pose[joint]).x_axis.truncate();
                        assert!(v.abs_diff_eq(Vec3::from_array(axis), 0.01), "joint {joint} axis {v}");
                    }
                }
                count += 1;
            }
        }
        assert_eq!(count, 71);
        Ok(())
    }
}
