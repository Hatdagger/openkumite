//! Pose the original segmented meshes. The pelvis and four extremity
//! targets are supplied by the motion. Bend planes and secondary joints
//! are estimated until the full PS1 joint solver is ported.
use super::fight::{Fighter, State};
use glam::{Affine3A, Mat3, Vec3};
use ok_tobal2_converter::geometry::Dimensions;

pub type Matrices = [Affine3A; 65];

fn basis(x: Vec3, y: Vec3) -> Mat3 {
    let x = x.try_normalize().unwrap_or(Vec3::NEG_Y);
    let z = x.cross(y).try_normalize().unwrap_or_else(|| x.any_orthonormal_vector());
    Mat3::from_cols(x, z.cross(x), z)
}
fn at(point: Vec3, rotation: Mat3) -> Affine3A {
    Affine3A::from_mat3_translation(rotation, point)
}
fn joint(start: Vec3, end: Vec3, pole: Vec3, a: f32, b: f32) -> Vec3 {
    let delta = end - start;
    let axis = delta.try_normalize().unwrap_or(Vec3::Y);
    let len = delta.length().clamp((a - b).abs() + 0.1, a + b);
    let along = (a * a - b * b + len * len) / (2. * len);
    let bend = (pole - axis * axis.dot(pole)).try_normalize().unwrap_or_else(|| axis.any_orthonormal_vector());
    start + axis * along + bend * (a * a - along * along).max(0.).sqrt()
}
pub fn solve(p: &Fighter, d: &Dimensions) -> Matrices {
    let len = |i: usize| (d[i][0] as f32).clamp(1., 1000.);
    let front = Vec3::new(p.face.x, 0., p.face.y);
    let side = front.cross(Vec3::Y);
    // Local Z points away from the opponent. Disc rotations are applied
    // around X, then Y, then Z. Both feet have independent angle channels.
    let orientation = Mat3::from_cols(side, Vec3::Y, -front);
    let rot = |i: usize| {
        let a = p.pose.angles[i];
        Mat3::from_rotation_z(a.z) * Mat3::from_rotation_y(a.y) * Mat3::from_rotation_x(a.x)
    };
    let target = |i| p.target(i);
    let root = target(0);
    let chest = target(3);
    let down = Vec3::NEG_Y;
    let tilt = if p.state == State::Hit { (p.stun as f32 * 0.19).sin() * 0.38 } else { 0. };
    let up = (chest - root - front * tilt * 350.).try_normalize().unwrap_or(Vec3::Y);
    let twist = |a: usize, b: usize| ((p.target(b) - p.target(a)).dot(front) / 870.).clamp(-0.85, 0.85);

    let body_dir = front - side * (0.41 + twist(4, 5) * 0.31);
    let hip = orientation * rot(1);
    let body = basis(-up, body_dir);
    let mut out = [at(root, hip); 65];
    out[4] = at(root, body);
    let head = root + up * len(11);
    out[45] = at(head, body);
    let head_up = Vec3::Y.lerp(up, if p.state == State::Down { 1. } else { 0.1 }) + side * up.dot(side) * 0.8;
    out[46] = at(head, basis(-head_up, front));
    out[58] = out[4];
    out[59] = out[2];
    for i in 0..2 {
        let sign = if i == 0 { -1. } else { 1. };
        let base = 5 + i * 8;
        let leg = 2 + i * 4;
        let start = root + hip * Vec3::from_array(d[leg].map(|x| x as f32));
        let mut ankle = target(1 + i);
        let foot = orientation * rot(3 + 2 * i);
        if p.state != State::Falling {
            ankle.y = (ankle.y - 12.).max(20.);
        }
        let pole = foot.x_axis.lerp(front, if i == 0 { 0.05 } else { 0.48 });
        let knee = joint(start, ankle, pole, len(leg + 1), len(leg + 2));
        let thigh = basis(knee - start, pole);
        let lower = basis(ankle - knee, pole);
        out[base] = at(start, hip);
        out[base + 1] = at(start, thigh);
        out[base + 2] = at(knee, basis(ankle - start, pole));
        out[base + 3] = at(knee, lower);
        let flat = basis(foot.x_axis * Vec3::new(1., 0., 1.), Vec3::Y);
        let lift = ((ankle.y - 155.) / 90.).clamp(0., 1.);
        let toe_rotation = basis(flat.x_axis.lerp(foot.x_axis, lift), flat.y_axis.lerp(foot.y_axis, lift));
        let toe = ankle + foot * Vec3::from_array(d[leg + 3].map(|x| x as f32));
        out[base + 4] = at(ankle, lower);
        out[base + 5] = at(ankle, foot);
        out[base + 6] = at(toe, basis(foot.x_axis + toe_rotation.x_axis, foot.y_axis + toe_rotation.y_axis));
        out[base + 7] = at(toe, toe_rotation);
        out[63 + i] = out[base + 5];
        let base = 33 + i * 6;
        let arm = 12 + i * 4;
        let shoulder = root + up * len(arm) + body.z_axis * sign * (d[arm][2].unsigned_abs() as f32 + len(arm + 1));
        let mut wrist = target(4 + i);
        if p.state == State::Guard {
            wrist = head + front * 260. + side * sign * 107. + Vec3::Y * 50.;
        }
        let reach = wrist - shoulder;
        let length = len(arm + 2) + len(arm + 3);
        wrist = shoulder + reach.clamp_length_max(length - 0.1);
        let elbow = joint(shoulder, wrist, down + side * sign * 0.45 - front * 0.12, len(arm + 2), len(arm + 3));
        let upper = basis(elbow - shoulder, wrist - elbow);
        let fore = basis(wrist - elbow, shoulder - elbow);
        out[base] = at(shoulder, body);
        out[base + 1] = at(shoulder, upper);
        out[base + 2] = at(elbow, basis(upper.x_axis + fore.x_axis, upper.y_axis + fore.y_axis));
        out[base + 3] = at(elbow, fore);
        out[base + 4] = at(wrist, fore);
        out[base + 5] = at(wrist, fore * rot(10 + 3 * i));
    }
    out
}

/// Root-only clips carry a root and nineteen relative rotations. Walk
/// the leg and arm chains to recover targets for the common pose solver.
pub(super) fn chain_targets(root: Vec3, angles: &[[i16; 3]], d: &Dimensions) -> [Vec3; 6] {
    let rotation = |index: usize| {
        let [x, y, z] = angles[index].map(|v| f32::from(v) * std::f32::consts::TAU / 4096.);
        Mat3::from_rotation_z(z) * Mat3::from_rotation_y(y) * Mat3::from_rotation_x(x)
    };
    let mut points = [root; 20];
    let mut matrices = [rotation(0); 20];
    for joint in 1..20 {
        let parent = match joint {
            1 | 10 => 0,
            2 | 6 => 1,
            12 | 16 => 10,
            _ => joint - 1,
        };
        let basis = matrices[parent];
        points[joint] = points[parent] + basis * Vec3::from_array(d[joint].map(|n| n as f32));
        if joint < angles.len() {
            matrices[joint] = basis * rotation(joint);
        }
    }
    [root, points[4], points[8], points[11], points[15], points[19]]
}
