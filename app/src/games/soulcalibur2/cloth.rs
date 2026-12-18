//! Secondary motion on costume joints. No simulation or hit-volume transforms
//! are changed. Rebuild from the current pose after a seek or a change of shot.
use glam::{Mat4, Quat, Vec2, Vec3};
use ok_soulcalibur2_converter::model::Joint;

#[derive(Default)]
pub(super) struct Cloth {
    links: Vec<Link>,
    attachments: Vec<(usize, usize, Mat4)>,
    stamp: Option<(u8, usize)>,
    hip: Vec3,
}

struct Link {
    joint: usize,
    parent: usize,
    rest: Mat4,
    length: f32,
    min: Vec2,
    max: Vec2,
    tip: Vec3,
    velocity: Vec3,
    swing: Quat,
    panel: bool,
    open_coat: bool,
}

// Only soft chains with a known attachment. Shoulder armour and the short
// pleated skirts have their own solvers, including the separate SK1 panels.
fn cloth_root(name: &str, parent: usize) -> bool {
    let Some(prefix) = name.strip_suffix("__swing") else { return false };
    let prefix = prefix.to_ascii_lowercase();
    let names: &[&str] = match parent {
        0 | 1 | 12 => &["himo", "obi", "tare", "nuno", "kosinuno", "sku", "coat", "skirt", "jacket", "mant", "uwagi", "fuku", "maedare", "usiro", "chima", "scf", "maehim"],
        5 | 6 | 9 | 10 => &["sode", "nuno", "himo"],
        _ => return false,
    };
    names.iter().any(|s| prefix.starts_with(s))
}

impl Cloth {
    pub(super) fn new(joints: &[Joint], data: &[u8]) -> Self {
        let mut out = Self::default();
        let Some(offset) = data.get(16..20).and_then(|s| s.try_into().ok()).map(u32::from_le_bytes) else { return out };
        let Some(rows) = data.get(offset as usize..) else { return out };
        let mut roots = vec![None; joints.len()];
        for (joint, (bone, record)) in joints.iter().zip(rows.as_chunks::<64>().0).enumerate() {
            let Some(parent) = bone.parent.filter(|&p| p < joint) else { continue };
            if record[63] != 11 || !bone.name.ends_with("__swing") {
                continue;
            }
            let panel = match roots[parent] {
                Some(panel) => panel,
                None if cloth_root(&bone.name, parent) && joints[joint + 1..].iter().any(|j| j.parent == Some(joint) && j.name.ends_with("__swing")) => matches!(parent, 0 | 1 | 12),
                None => continue,
            };
            // Type 11 stores the segment length along local X and two
            // pairs of signed angular stops, just like the armour plates.
            let length = f32::from_le_bytes([record[0], record[1], record[2], record[3]]);
            let angle = |at: usize| f32::from(record[at] as i8) * (std::f32::consts::PI / 127.);
            let min = Vec2::new(angle(53), angle(55));
            let max = Vec2::new(angle(52), angle(54));
            if !(0.01..=0.75).contains(&length) || !min.cmple(max).all() {
                continue;
            }
            roots[joint] = Some(panel);
            let open_coat = bone.name.starts_with("FUKU_");
            out.links.push(Link { joint, parent, rest: bone.local(), length, min, max, panel, open_coat, tip: Vec3::ZERO, velocity: Vec3::ZERO, swing: Quat::IDENTITY });
        }
        // Passive children still need to inherit their panel's rotation.
        let mut moving = roots.iter().map(Option::is_some).collect::<Vec<_>>();
        for (i, joint) in joints.iter().enumerate() {
            if !moving[i]
                && let Some(p) = joint.parent.filter(|&p| p < i && moving[p])
            {
                moving[i] = true;
                out.attachments.push((i, p, joint.local()));
            }
        }
        out
    }

    pub(super) fn pose(&mut self, bones: &mut [Mat4], stamp: (u8, usize), floor: f32) {
        if self.links.is_empty() || bones.len() < 19 {
            return;
        }
        let hip = bones[12].w_axis.truncate();
        let elapsed = self.stamp.filter(|(id, _)| *id == stamp.0 && hip.distance_squared(self.hip) < 0.36).and_then(|(_, t)| stamp.1.checked_sub(t)).filter(|&n| n <= 4);
        self.stamp = Some(stamp);
        self.hip = hip;
        let legs = [13, 17].map(|thigh| [thigh, thigh + 1, thigh + 2].map(|i| bones[i].w_axis.truncate()));
        let support = coat_support(legs);
        for link in &mut self.links {
            let base = bones[link.parent] * link.rest;
            let pivot = base.w_axis.truncate();
            let rest = base.x_axis.truncate();
            if elapsed != Some(0) {
                // Retain the cut of the garment. Only the unsupported end
                // lags behind the fighter and falls under gravity.
                let goal = pivot + (rest - Vec3::Y * 0.21).normalize_or_zero() * link.length;
                let mut tip = match elapsed {
                    Some(n) => goal.lerp(link.tip + link.velocity * 0.72 * n as f32, 0.56_f32.powi(n as i32)),
                    None => goal,
                };
                if link.panel {
                    for [thigh, knee, ankle] in legs {
                        tip = outside(tip, thigh, knee, 0.105);
                        tip = outside(tip, knee, ankle, 0.075);
                    }
                }
                tip.y = tip.y.max(floor + 0.012);
                let local = Quat::from_mat4(&base).conjugate() * (tip - pivot);
                // Z then Y retains the twist of the original panel. Bound
                // each axis independently, even for asymmetric left/right stops.
                let yz = Vec2::new((-local.z).atan2(local.truncate().length()), local.y.atan2(local.x)).clamp(link.min, link.max);
                link.swing = Quat::from_rotation_z(yz.y) * Quat::from_rotation_y(yz.x);
                if link.open_coat {
                    link.swing = link.swing.slerp(Quat::IDENTITY, support);
                }
                let next = base.transform_point3(link.swing * Vec3::X * link.length);
                link.velocity = elapsed.map_or(Vec3::ZERO, |n| ((next - link.tip) / n as f32).clamp_length_max(0.5 * link.length));
                link.tip = next;
            }
            bones[link.joint] = base * Mat4::from_quat(link.swing);
        }
        for &(joint, parent, local) in &self.attachments {
            bones[joint] = bones[parent] * local;
        }
    }
}

// A long, continuous coat rests on the raised thigh during a kick.
// Relax all its neighbouring strips towards the cut of the garment
// together. Pushing individual strips apart lets a leg split the mesh.
fn coat_support(legs: [[Vec3; 3]; 2]) -> f32 {
    let lift = legs.into_iter().map(|[hip, knee, _]| (knee - hip).try_normalize().map_or(-1., |d| d.y)).fold(-1., f32::max);
    let t = ((lift + 0.8) / 0.62).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn outside(tip: Vec3, a: Vec3, b: Vec3, radius: f32) -> Vec3 {
    let axis = b - a;
    let near = a + axis * ((tip - a).dot(axis) / axis.length_squared().max(1e-8)).clamp(0., 1.);
    let delta = tip - near;
    if delta.length_squared() < radius * radius {
        let normal = delta.try_normalize().unwrap_or_else(|| axis.try_normalize().map_or(Vec3::X, Vec3::any_orthonormal_vector));
        near + normal * radius
    } else {
        tip
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ok_soulcalibur2_converter::model;

    fn example() -> (Vec<Joint>, Vec<u8>) {
        let mut joints = vec![Joint { name: String::new(), translation: Vec3::ZERO, rotation: Vec3::ZERO, parent: None }; 24];
        let mut data = vec![0u8; 32 + 64 * joints.len()];
        data[16..20].copy_from_slice(&32u32.to_le_bytes());
        for i in [21, 22] {
            let row = &mut data[32 + 64 * i..][..64];
            row[63] = 11;
            row[..4].copy_from_slice(&0.15f32.to_le_bytes());
            row[52..56].copy_from_slice(&[12, (-8i8) as u8, 4, (-6i8) as u8]);
            joints[i].parent = Some(if i == 21 { 12 } else { 21 });
            joints[i].name = format!("himo{i}__swing");
            joints[i].translation = if i == 21 { Vec3::new(0., 1., 0.) } else { 0.15 * Vec3::X };
        }
        joints[23].parent = Some(22);
        joints[23].translation = 0.07 * Vec3::X;
        (joints, data)
    }

    #[test]
    fn respects_stops_and_pause_and_resets_on_seek() -> anyhow::Result<()> {
        let (joints, data) = example();
        let original = model::world(&joints)?;
        let mut cloth = Cloth::new(&joints, &data);
        let mut bones = original.clone();
        cloth.pose(&mut bones, (1, 4), 0.);
        assert_eq!(cloth.links.len(), 2);
        assert!(bones[22].w_axis.y < 1.);
        let mut translated = original.clone();
        for bone in &mut translated {
            bone.w_axis.z += 0.09;
        }
        let mut moved = translated.clone();
        cloth.pose(&mut moved, (1, 5), 0.);
        assert!(moved[22].w_axis.z < moved[21].w_axis.z);
        assert_eq!(&moved[..21], &translated[..21]);
        for i in 21..=22 {
            let j = &joints[i];
            let base = moved[j.parent.unwrap()] * j.local();
            let (z, y, _) = Quat::from_mat4(&(base.inverse() * moved[i])).to_euler(glam::EulerRot::ZYX);
            let v = Vec2::new(y, z);
            let l = &cloth.links[i - 21];
            assert!(v.abs_diff_eq(v.clamp(l.min, l.max), 0.0001));
            assert_eq!(moved[i].w_axis, base.w_axis);
        }
        assert_eq!(moved[23], moved[22] * joints[23].local());
        cloth.pose(&mut translated, (1, 5), 0.);
        assert_eq!(translated, moved);
        let mut back = original.clone();
        cloth.pose(&mut back, (1, 4), 0.);
        assert_eq!(back, bones);
        Ok(())
    }

    #[test]
    fn raised_leg_supports_the_continuous_coat_on_either_side() {
        let down = [Vec3::ZERO, -Vec3::Y * 0.4, -Vec3::Y * 0.8];
        let up = [Vec3::ZERO, Vec3::Z * 0.4, Vec3::Z * 0.8];
        let bent = [Vec3::ZERO, Vec3::Z * 0.35 - Vec3::Y * 0.20, -Vec3::Y * 0.4];
        assert_eq!(coat_support([down, down]), 0.);
        assert_eq!(coat_support([down, up]), 1.);
        assert_eq!(coat_support([up, down]), 1.);
        assert!((0.1..0.9).contains(&coat_support([down, bent])));
    }

    #[test]
    fn rejects_invalid_controllers_and_handles_axis_contacts() {
        let (joints, mut data) = example();
        assert!(Cloth::new(&joints, &data[..18]).links.is_empty());
        let start = 32 + 21 * 64;
        data[start + 52] = (-12i8) as u8;
        assert!(Cloth::new(&joints, &data).links.is_empty());
        data[start + 52] = 12;
        data[start..start + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Cloth::new(&joints, &data).links.is_empty());
        let mid = Vec3::Y * 0.4;
        let tip = outside(mid, Vec3::ZERO, Vec3::Y, 0.1);
        assert!((tip.distance(mid) - 0.1).abs() < 1e-5);
    }

    #[test]
    #[ignore = "requires a US pack in OK_SC2"]
    fn every_outfit_keeps_its_body_and_finite_mesh_through_a_kick() -> anyhow::Result<()> {
        use kumite_game::soulcalibur2::data::{record, Style};
        use ok_soulcalibur2_converter::{archive::sections, fighter_slot, texture};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut outfits = 0;
        let mut active = 0;
        let mut links = 0;
        for fighter in 0..24 {
            let style = Style::load(&root, if matches!(fighter, 18 | 19) { 0 } else { fighter })?;
            for costume in 0..8 {
                let slot = fighter_slot(fighter) + costume;
                if !root.join(format!("olk/4-{slot}.bin")).is_file() {
                    break;
                }
                let bytes = record(&root, 4, slot)?;
                let data = sections(&bytes)[0];
                let body = model::read(data, &texture::textures(data)?)?;
                let mut cloth = Cloth::new(&body.joints, data);
                outfits += 1;
                if !cloth.links.is_empty() {
                    active += 1;
                }
                links += cloth.links.len();
                let clip = &style.strikes[2].clip;
                for t in 0..clip.ticks.min(40) {
                    let pose = clip.sample(t).matrices(&body, Mat4::IDENTITY)?;
                    let mut moved = pose.clone();
                    cloth.pose(&mut moved, (1, t), 0.);
                    assert_eq!(&pose[..21], &moved[..21]);
                    assert!(moved.iter().all(Mat4::is_finite));
                    for link in &cloth.links {
                        let expect = moved[link.parent].transform_point3(link.rest.w_axis.truncate());
                        assert!(expect.abs_diff_eq(moved[link.joint].w_axis.truncate(), 1e-4));
                    }
                    if t % 10 == 0 {
                        assert!(body.pose(&moved)?.iter().all(|(p, n)| p.is_finite() && n.is_finite()));
                    }
                }
            }
        }
        eprintln!("{active} of {outfits} outfits use {links} cloth links");
        assert_eq!(outfits, 71);
        assert!(active >= 25 && links >= 300);
        Ok(())
    }
}
