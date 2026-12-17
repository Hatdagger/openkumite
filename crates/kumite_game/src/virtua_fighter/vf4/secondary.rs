//! Native secondary-bone simulation using the retail osage chain definitions.
//! Fixed 60 Hz, separate from combat collision; snapshots include its state.
use super::data::{Joint, Sphere};
use anyhow::{ensure, Result};
use glam::{Mat4, Vec3};
use serde::Deserialize;

#[derive(Deserialize)]
struct Root {
    joint: String,
    position: [f32; 3],
    angles: [i16; 3],
}
#[derive(Deserialize)]
struct JointData {
    joint: String,
    length: f32,
    pull: f32,
    drag: f32,
    gravity: f32,
    limits: [i16; 2],
    rest_angles: [i16; 2],
}
#[derive(Deserialize)]
struct ChainData {
    root: Root,
    joints: Vec<JointData>,
}
pub struct Link {
    pub joint: usize,
    pub length: f32,
    pull: f32,
    drag: f32,
    gravity: f32,
    limits: [i16; 2],
    rest_angles: [i16; 2],
}
pub struct Chain {
    pub root: usize,
    pub offset: Mat4,
    pub links: Vec<Link>,
}
#[derive(Default)]
pub struct Rig {
    pub chains: Vec<Chain>,
    gravity: f32,
    colliders: Vec<(usize, Vec3, f32)>,
}
impl Rig {
    pub fn load(root: &std::path::Path, joints: &[Joint], spheres: &[Sphere]) -> Result<Self> {
        let file = root.join("gameplay/secondary.json");
        if !kumite_fs::exists(&file) {
            return Ok(Self::default());
        }
        let value: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&file)?)?;
        ensure!(value["format"] == "vf4evo_secondary", "unknown secondary motion format");
        let code = joints.first().map_or("", |j| j.name.strip_prefix("CH_").unwrap_or(&j.name));
        let Some(data) = value["costumes"].get(code) else {
            return Ok(Self::default());
        };
        let data: Vec<ChainData> = serde_json::from_value(data.clone())?;
        ensure!(data.len() <= 64, "too many secondary chains");
        let mut chains = Vec::new();
        for chain in data {
            let Some(root) = joints.iter().position(|j| j.name == chain.root.joint) else { continue };
            ensure!(chain.root.position.iter().all(|v| v.is_finite() && v.abs() < 10.0), "invalid secondary root");
            let a = chain.root.angles.map(|v| v as f32 * std::f32::consts::TAU / 65536.0);
            let offset = Mat4::from_translation(chain.root.position.into()) * Mat4::from_rotation_z(a[2]) * Mat4::from_rotation_y(a[1]) * Mat4::from_rotation_x(a[0]);
            let mut links = Vec::new();
            for link in chain.joints {
                let Some(joint) = joints.iter().position(|j| j.name == link.joint) else {
                    links.clear();
                    break;
                };
                ensure!(
                    link.length.is_finite()
                        && (0.001..2.0).contains(&link.length)
                        && link.pull.is_finite()
                        && link.pull.abs() < 1024.0
                        && [link.drag, link.gravity].iter().all(|v| v.is_finite() && v.abs() < 10.0),
                    "invalid secondary link"
                );
                ensure!((0..=3).contains(&link.limits[0]) && link.limits[1] >= 0, "invalid secondary axis constraint");
                links.push(Link { joint, length: link.length, pull: link.pull, drag: link.drag.max(0.0), gravity: link.gravity, limits: link.limits, rest_angles: link.rest_angles });
            }
            if !links.is_empty() {
                chains.push(Chain { root, offset, links });
            }
        }
        let colliders = spheres.iter().filter_map(|s| joints.iter().position(|j| j.name == s.joint).map(|i| (i, Vec3::from(s.offset), s.radius))).collect();
        let gravity = value["gravity"].as_f64().unwrap_or(0.003) as f32;
        ensure!(gravity.is_finite() && (0.0..0.1).contains(&gravity), "invalid secondary gravity");
        Ok(Self { chains, gravity, colliders })
    }
}
#[derive(Clone, Debug, Default)]
struct ChainState {
    tips: Vec<Vec3>,
    velocity: Vec<Vec3>,
    worlds: Vec<Mat4>,
    anchor: Vec3,
}
#[derive(Clone, Debug, Default)]
pub struct State {
    chains: Vec<ChainState>,
    frame: Option<u64>,
}
impl State {
    pub fn step(&mut self, rig: &Rig, posed: &[Mat4], floor: f32, frame: u64) {
        if self.frame == Some(frame) {
            return;
        }
        let discontinuity = self.frame.is_some_and(|old| frame != old + 1);
        self.frame = Some(frame);
        self.chains.resize_with(rig.chains.len(), ChainState::default);
        let spheres: Vec<_> = rig.colliders.iter().filter_map(|(i, p, r)| posed.get(*i).map(|m| (*i, m.transform_point3(*p), *r))).collect();
        for (data, state) in rig.chains.iter().zip(&mut self.chains) {
            let root = posed[data.root] * data.offset;
            let anchor = root.w_axis.truncate();
            // A short lock can start so far inside its own head sphere
            // that even a fully extended first link cannot escape. Pushing
            // it to the full radius every iteration makes it stick sideways.
            // Let the hair touch its host at the anchor. Other contacts and
            // every reachable sphere retain their recorded radii.
            let contact = spheres.iter().enumerate().find_map(|(index, &(bone, centre, radius))| {
                if bone != data.root {
                    return None;
                }
                let gap = anchor.distance(centre);
                (gap + data.links.first()?.length < radius).then_some((index, gap))
            });
            let reset = discontinuity || state.tips.len() != data.links.len() || state.anchor.distance_squared(anchor) > 4.0;
            if reset {
                state.tips.clear();
                let mut p = anchor;
                for link in &data.links {
                    let [y, z] = link.rest_angles.map(short_angle);
                    p += root.transform_vector3((Mat4::from_rotation_z(z) * Mat4::from_rotation_y(y)).x_axis.truncate()) * link.length;
                    state.tips.push(p);
                }
                state.velocity = vec![Vec3::ZERO; data.links.len()];
                state.worlds = vec![Mat4::IDENTITY; data.links.len()];
            }
            state.anchor = anchor;
            let before = state.tips.clone();
            for (i, link) in data.links.iter().enumerate() {
                state.tips[i] += state.velocity[i] + root.x_axis.truncate() * link.pull;
            }
            // Bounded position constraints keep links together through kicks,
            // knockdowns and throws. The anchor never leaves the authored body joint.
            for _ in 0..6 {
                let mut parent = anchor;
                for (i, link) in data.links.iter().enumerate() {
                    let p = &mut state.tips[i];
                    *p = parent + (*p - parent).normalize_or(root.x_axis.truncate()) * link.length;
                    for (index, &(_, centre, radius)) in spheres.iter().enumerate() {
                        let radius = match contact {
                            Some((host, gap)) if index == host => gap,
                            _ => radius,
                        };
                        let d = *p - centre;
                        if d.length_squared() < radius * radius && radius > 0.0 {
                            *p = centre + d.normalize_or((*p - parent).normalize_or(Vec3::Y)) * radius;
                        }
                    }
                    p.y = p.y.max(floor + 0.005);
                    parent = *p;
                }
                // Shared chain tension also corrects the parent when a distal
                // contact pulls it away; the subsequent forward pass pins its root.
                for i in (1..data.links.len()).rev() {
                    let delta = state.tips[i] - state.tips[i - 1];
                    state.tips[i - 1] = state.tips[i] - delta.normalize_or(root.x_axis.truncate()) * data.links[i].length;
                }
            }
            let mut parent = anchor;
            let mut basis = root;
            for (i, link) in data.links.iter().enumerate() {
                let local = basis.inverse().transform_vector3(state.tips[i] - parent);
                basis *= axis_rotation(local, link.limits);
                let direction = basis.x_axis.truncate().normalize_or(Vec3::X);
                // Exact link lengths take precedence over an impossible contact
                // (e.g. a short attached link starting inside a body sphere).
                state.tips[i] = parent + direction * link.length;
                basis.w_axis = parent.extend(1.0);
                state.worlds[i] = basis;
                // PBD correction is not physical momentum. Long flexible
                // chains need numerical damping or zero-drag source links
                // keep whipping after the head stops. Keep authored stiffness
                // and limits; bound velocity relative to each segment's length.
                let stabilization = if data.links.len() >= 4 { 0.18 } else { 0.0 };
                state.velocity[i] = ((state.tips[i] - before[i]) / (1.0 + link.drag + stabilization)).clamp_length_max((link.length * 0.35).min(0.15));
                state.velocity[i].y -= rig.gravity + link.gravity;
                parent = state.tips[i];
            }
        }
    }
    pub fn apply(&self, rig: &Rig, posed: &mut [Mat4]) {
        for (data, state) in rig.chains.iter().zip(&self.chains) {
            for (link, world) in data.links.iter().zip(&state.worlds) {
                posed[link.joint] = *world;
            }
        }
    }
}

fn short_angle(value: i16) -> f32 {
    value as f32 * std::f32::consts::TAU / 65536.0
}
// make_axis_matrix3 (0x2b55e0): the first short selects the rotation
// axes/order; the second clamps both angles, with zero meaning unrestricted.
fn axis_rotation(local: Vec3, limits: [i16; 2]) -> Mat4 {
    let clamp = |a: f32| if limits[1] > 0 { a.clamp(-short_angle(limits[1]), short_angle(limits[1])) } else { a };
    let yaw = clamp((-local.z).atan2(local.x));
    let pitch = clamp(local.y.atan2(local.x.hypot(local.z)));
    match limits[0] {
        1 => Mat4::from_rotation_z(clamp(local.y.atan2(local.x))) * Mat4::from_rotation_y(clamp((-local.z).atan2(local.x.hypot(local.y)))),
        2 => Mat4::from_rotation_y(yaw),
        3 => Mat4::from_rotation_z(clamp(local.y.atan2(local.x))),
        _ => Mat4::from_rotation_y(yaw) * Mat4::from_rotation_z(pitch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flexible_ponytail_settles_after_head_movement() {
        let rig = Rig {
            chains: vec![Chain {
                root: 0,
                offset: Mat4::from_rotation_z(0.6),
                links: (1..=8).map(|joint| Link { joint, length: 0.085, pull: 0.018 - joint as f32 * 0.002, drag: 0.0, gravity: 0.0, limits: [0, 0], rest_angles: [0, 0] }).collect(),
            }],
            gravity: f32::from_bits(0x3b443e72),
            colliders: Vec::new(),
        };
        let mut state = State::default();
        let mut pose = vec![Mat4::IDENTITY; 9];
        let mut previous = Vec3::ZERO;
        let mut residual = 0.0f32;
        let mut moving = 0.0f32;
        for frame in 0..480 {
            let x = if frame < 120 { (frame as f32 * 0.12).sin() * 0.2 } else { 0.0 };
            pose[0] = Mat4::from_translation(Vec3::new(x, 2.0, 0.0));
            state.step(&rig, &pose, 0.0, frame);
            let tip = state.chains[0].tips[7];
            if (30..120).contains(&frame) {
                moving = moving.max(tip.distance(previous));
            }
            if frame >= 360 {
                residual = residual.max(tip.distance(previous));
            }
            previous = tip;
        }
        eprintln!("ponytail moving={moving}, settled={residual}");
        assert!(moving > 0.002, "hair must retain visible motion");
        assert!(residual < 0.002, "stationary head must not leave the ponytail whipping: {residual}");
    }

    #[test]
    fn authored_axis_constraints_preserve_rotation_order_and_limits() {
        let local = Vec3::new(0.2, 0.7, -0.6);
        for mode in 0..4 {
            let matrix = axis_rotation(local, [mode, 2048]);
            let d = matrix.x_axis.truncate();
            assert!((matrix.determinant() - 1.0).abs() < 0.00001);
            assert!(d.x > 0.96);
            if mode == 2 {
                assert!(d.y.abs() < 0.00001);
            }
            if mode == 3 {
                assert!(d.z.abs() < 0.00001);
            }
        }
        for mode in [0, 1] {
            assert!(axis_rotation(local, [mode, 0]).x_axis.truncate().abs_diff_eq(local.normalize(), 0.00001));
        }
    }

    #[test]
    fn a_short_lock_can_fall_beside_its_own_head() {
        let rig = Rig {
            chains: vec![Chain {
                root: 0,
                offset: Mat4::from_rotation_translation(glam::Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2), Vec3::X * 0.07),
                links: (1..=2).map(|joint| Link { joint, length: 0.08, pull: 0.003, drag: 0., gravity: 0., limits: [0, 0], rest_angles: [0, 0] }).collect(),
            }],
            colliders: vec![(0, Vec3::ZERO, 0.18)],
            gravity: 0.003,
        };
        let mut state = State::default();
        for frame in 0..90 {
            state.step(&rig, &[Mat4::from_translation(Vec3::Y * 1.6)], 0., frame);
        }
        let chain = &state.chains[0];
        assert!(chain.tips[1].y < chain.anchor.y - 0.15);
        assert!((chain.tips[1].x - chain.anchor.x).abs() < 0.01);
    }

    #[test]
    fn chains_keep_lengths_anchor_and_snapshot_state() {
        let rig = Rig {
            chains: vec![Chain {
                root: 0,
                offset: Mat4::IDENTITY,
                links: (1..=8).map(|joint| Link { joint, length: 0.1, pull: 0.003, drag: 0.08, gravity: 0.0, limits: [0, 0], rest_angles: [0, 0] }).collect(),
            }],
            gravity: 0.003,
            colliders: Vec::new(),
        };
        let mut state = State::default();
        let mut pose = vec![Mat4::IDENTITY; 9];
        let mut max_lag = 0.0f32;
        for frame in 0..1200 {
            let anchor = Vec3::new((frame as f32 * 0.04).sin() * 0.4, 2.0, 0.0);
            pose[0] = Mat4::from_translation(anchor);
            state.step(&rig, &pose, 0.0, frame);
            let points = &state.chains[0].tips;
            let mut parent = anchor;
            for p in points {
                assert!(p.is_finite());
                assert!((p.distance(parent) - 0.1).abs() < 0.00001);
                parent = *p;
            }
            max_lag = max_lag.max((points[7].x - anchor.x - 0.8).abs());
            assert!(state.chains[0].worlds[0].w_axis.truncate().abs_diff_eq(anchor, 0.00001));
        }
        assert!(max_lag > 0.05);
        let frozen = state.chains[0].tips.clone();
        state.step(&rig, &pose, 0.0, 1199);
        assert_eq!(state.chains[0].tips, frozen, "repeated rendering must not advance dynamics");
        let mut restored = state.clone();
        state.step(&rig, &pose, 0.0, 1200);
        restored.step(&rig, &pose, 0.0, 1200);
        assert_eq!(state.chains[0].tips, restored.chains[0].tips);
        pose[0] = Mat4::from_translation(Vec3::new(100.0, 2.0, 0.0));
        state.step(&rig, &pose, 0.0, 1201);
        assert!(state.chains[0].tips.iter().all(|p| p.distance(Vec3::new(100.0, 2.0, 0.0)) <= 0.801));
    }
}
