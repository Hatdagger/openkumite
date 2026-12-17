//! Sole contacts from the costume's weighted vertices. The motion root
//! and the costume's leg length are independent in the US disc data.
use glam::{Mat4, Quat, Vec3};
use ok_soulcalibur2_converter::model::Model;

struct Leg {
    chain: [usize; 3],
    descendants: [Vec<usize>; 3],
    vertices: Vec<usize>,
}
impl Leg {
    fn new(model: &Model, thigh: usize) -> Self {
        let chain = [thigh, thigh + 1, thigh + 2];
        let descendants = chain.map(|root| {
            let mut branch = vec![false; model.joints.len()];
            for (i, joint) in model.joints.iter().enumerate() {
                branch[i] = i == root || joint.parent.is_some_and(|parent| branch.get(parent) == Some(&true));
            }
            (0..branch.len()).filter(|&i| branch[i]).collect::<Vec<_>>()
        });
        // Include shin helpers. Some boots are skinned entirely to these
        // joints, with no direct ankle or toe weights at all.
        let vertices = model
            .vertices
            .iter()
            .enumerate()
            .filter_map(|(id, v)| {
                let weight: f32 = model.weights[v.weights.clone()].iter().filter(|w| !w.world_space && descendants[1].contains(&(w.joint as usize))).map(|w| w.position.w).sum();
                (weight > 0.5).then_some(id)
            })
            .collect();
        Self { chain, descendants, vertices }
    }
    fn sole(&self, model: &Model, pose: &[Mat4]) -> Option<Vec3> {
        self.vertices
            .iter()
            .filter_map(|&i| {
                let weights = &model.weights[model.vertices.get(i)?.weights.clone()];
                let mut p = Vec3::ZERO;
                for w in weights {
                    p += if w.world_space { w.position } else { *pose.get(w.joint as usize)? * w.position }.truncate();
                }
                p.is_finite().then_some(p)
            })
            .min_by(|a, b| a.y.total_cmp(&b.y))
    }
    fn lift(&self, pose: &mut [Mat4], amount: f32, forward: Vec3) {
        if amount.abs() < 0.0001 || self.chain[2] >= pose.len() {
            return;
        }
        crate::ik::solve_leg(pose, self.chain, Mat4::IDENTITY, amount, Quat::IDENTITY, forward, |bones, j, pivot, q| {
            let change = Mat4::from_rotation_translation(q, pivot - q * pivot);
            for &i in &self.descendants[j - self.chain[0]] {
                bones[i] = change * bones[i];
            }
        });
    }
}

pub struct Feet([Leg; 2]);
impl Feet {
    pub fn new(model: &Model) -> Self {
        Self([Leg::new(model, 13), Leg::new(model, 17)])
    }

    fn soles(&self, model: &Model, pose: &[Mat4]) -> [Option<Vec3>; 2] {
        self.0.each_ref().map(|leg| leg.sole(model, pose))
    }
    // Calibrate once per body/style pair. Kicks, jumps and reactions then
    // keep their authored vertical movement relative to the resting stance.
    pub(super) fn rest_lift(&self, model: &Model, pose: &[Mat4]) -> f32 {
        -self.soles(model, pose).into_iter().flatten().map(|p| p.y).reduce(f32::min).unwrap_or(0.).clamp(-0.24, 0.24)
    }

    /// Solve the support leg(s) against local terrain, keeping an airborne
    /// foot free. The common translation is also used by weapon attachments.
    pub fn plant(&self, model: &Model, pose: &mut [Mat4], floor: f32, forward: Vec3, resting: bool, sample: impl Fn(Vec3) -> Option<f32>) -> f32 {
        let targets = self.soles(model, pose).map(|p| {
            let p = p?;
            let y = sample(Vec3::new(p.x, floor, p.z))?;
            if !y.is_finite() || (y - floor).abs() > 0.4 {
                return None;
            }
            let gap = p.y - y;
            let clearance = if resting { 0.115 } else { 0.022 };
            // A downhill step increases the distance to the terrain even
            // when the animation is still planted. Only fade on actual lift.
            let animated = gap.min(p.y - floor);
            let weight = 1. - ((animated - clearance) / 0.045).clamp(0., 1.);
            (weight > 0.).then_some((((0.002 - gap) * weight).clamp(-0.32, 0.32), y, weight))
        });
        let base = targets.into_iter().flatten().map(|v| v.0).reduce(f32::min).unwrap_or(0.);
        for matrix in pose.iter_mut() {
            matrix.w_axis.y += base;
        }
        for (leg, target) in self.0.iter().zip(targets) {
            if let Some((dy, height, weight)) = target
                && (dy - base).abs() > 0.0001
            {
                // A shoe may span both ankle and shin helpers. Re-evaluate
                // its skinned low point after bending the knee.
                let Some(start) = leg.sole(model, pose) else { continue };
                let mut goal = start.y + dy - base;
                let mut lift = dy - base;
                let mut support = height;
                for _ in 0..4 {
                    leg.lift(pose, lift, forward);
                    let Some(actual) = leg.sole(model, pose) else { break };
                    // The new lowest vertex may be on the other side of a seam.
                    // Keep the higher support under the shoe to avoid alternating
                    // between heel and toe on successive iterations.
                    let y = sample(Vec3::new(actual.x, floor, actual.z)).filter(|y| (y - floor).abs() <= 0.4).unwrap_or(height);
                    if y > support {
                        goal += (y - support) * weight;
                        support = y;
                    }
                    lift = (goal - actual.y).clamp(-0.12, 0.12);
                    if lift.abs() < 0.001 {
                        break;
                    }
                }
            }
        }
        base
    }
}

// Approximate the planted shoe as overlapping heel, midfoot and toe
// spheres. Keep them in world space so sidesteps can pass beside a shoe.
pub(super) fn planted(actor: &super::Actor) -> Vec<Vec3> {
    let Ok(pose) = actor.pose().joint_matrices(&actor.style.rig, actor.world()) else { return Vec::new() };
    let mut points = Vec::with_capacity(6);
    for ankle in [15, 19] {
        let a = pose[ankle].w_axis.truncate();
        let b = pose[ankle + 1].w_axis.truncate();
        if b.y > actor.elevation + 0.12 || a.y > actor.elevation + 0.22 {
            continue;
        }
        let end = b + (b - a).normalize_or_zero() * 0.055;
        points.extend([a, a.lerp(end, 0.5), end]);
    }
    points
}

pub(super) fn separation(left: &[Vec3], right: &[Vec3], direction: Vec3) -> f32 {
    let side = direction.cross(Vec3::Y);
    let mut gap = 0f32;
    for &a in left {
        for &b in right {
            let d = b - a;
            let along = d.dot(direction);
            let across = d.dot(side);
            let overlap = 0.155 * 0.155 - across * across - d.y * d.y;
            if overlap > 0. && along * along < overlap {
                gap = gap.max(overlap.sqrt() - along);
            }
        }
    }
    gap.min(0.22)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planted_shoes_separate_only_on_the_same_path() {
        let heel = Vec3::new(0.32, 0.11, -0.08);
        let toe = heel + Vec3::X * 0.06;
        let push = separation(&[heel], &[toe], Vec3::X);
        assert!((push - 0.095).abs() < 1e-5);
        assert_eq!(push, separation(&[toe], &[heel], Vec3::NEG_X));
        assert_eq!(separation(&[heel], &[toe + Vec3::Z * 0.2], Vec3::X), 0.);
        assert_eq!(separation(&[heel], &[toe + Vec3::Y], Vec3::X), 0.);
        let raised = separation(&[heel], &[toe + Vec3::Y * 0.1], Vec3::X);
        assert!(raised > 0. && raised < push);
        assert_eq!(separation(&[heel], &[toe + Vec3::Y * 0.15], Vec3::X), 0.);
        assert_eq!(separation(&[heel], &[heel - Vec3::X * 0.13 + Vec3::Z * 0.12], Vec3::X), 0.);
    }

    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn costume_soles_follow_the_floor_and_preserve_raised_kicks() -> anyhow::Result<()> {
        use super::super::data::{record, Style};
        use ok_soulcalibur2_converter::{archive::sections, fighter_slot, model, texture, FIGHTER_IDS};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let mut count = 0;
        for i in 0..FIGHTER_IDS.len() {
            let style = Style::for_body(&root, if matches!(i, 18 | 19) { (i + 3) % 18 } else { i }, i)?;
            for n in 0..8 {
                let slot = fighter_slot(i) + n;
                if !root.join(format!("olk/4-{slot}.bin")).is_file() {
                    continue;
                }
                let bytes = record(&root, 4, slot)?;
                let data = sections(&bytes)[0];
                let body = model::read(data, &texture::textures(data)?)?;
                let rig = Feet::new(&body);
                count += 1;
                if i == 0 && n == 0 {
                    // Reproduce the downhill side of stage 214. A shoe can be
                    // 121 mm above its local contact while still planted.
                    let mut pose = style.idle.sample(12).matrices(&body, Mat4::from_translation(Vec3::Y * (0.071 + style.rest_lift)))?;
                    rig.plant(&body, &mut pose, 0.071, Vec3::Z, true, |_| Some(-0.05));
                    for sole in rig.soles(&body, &pose) {
                        assert!((sole.unwrap().y + 0.05).abs() < 0.004);
                    }
                }
                for (motion, clip) in [&style.idle, &style.guard, &style.forward, &style.strikes[2].clip].into_iter().enumerate() {
                    for tick in (0..clip.ticks.min(96)).step_by(3) {
                        let frame = clip.sample(tick);
                        let mut pose = frame.matrices(&body, Mat4::from_translation(Vec3::Y * style.rest_lift))?;
                        let before = rig.soles(&body, &pose);
                        let surface = 0.025;
                        let dy = rig.plant(&body, &mut pose, 0., Vec3::Z, motion < 2, |_| Some(surface));
                        let soles = rig.soles(&body, &pose).map(|p| p.expect("shoe vertices").y);
                        let gap = soles[0].min(soles[1]) - surface;
                        assert!(gap >= -0.004 && (motion == 3 || gap <= 0.009), "slot {slot} clip {motion} tick {tick} gap {gap}");
                        for (start, end) in before.into_iter().zip(soles) {
                            let y = start.unwrap().y;
                            if y > 0.4 {
                                assert!((end - y - dy).abs() < 0.0001, "raised foot moved")
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(count, 71);
        Ok(())
    }
}
