//! Pose the original segmented meshes. The pelvis and four extremity
//! targets are supplied by the motion. Bend planes and secondary joints
//! are estimated until the full PS1 joint solver is ported.
use super::fight::{Fighter, State};
use glam::{Affine3A, Mat3, Vec3};
use ok_tobal2_converter::geometry::Dimensions;

pub const SCALE: f32 = 1. / 1024.;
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
    let root = p.target(0);
    let chest = p.target(3);
    let down = Vec3::NEG_Y;
    let tilt = if p.state == State::Hit { (p.stun as f32 * 0.19).sin() * 0.38 } else { 0. };
    let up = (chest - root - front * tilt * 350.).try_normalize().unwrap_or(Vec3::Y);
    let twist = |a: usize, b: usize| ((p.target(b) - p.target(a)).dot(front) / 870.).clamp(-0.85, 0.85);
    let hip_dir = front - side * twist(1, 2);
    let body_dir = front - side * twist(4, 5);
    let hip = basis((down - up).normalize_or_zero(), hip_dir);
    let body = basis(-up, body_dir);
    let mut out = [at(root, hip); 65];
    out[4] = at(root, body);
    let head = root + up * len(11);
    out[45] = at(head, body);
    out[46] = at(head, basis(-(up + Vec3::Y * 0.75).normalize_or_zero(), front));
    out[58] = out[4];
    out[59] = out[2];
    for i in 0..2 {
        let sign = if i == 0 { -1. } else { 1. };
        let base = 5 + i * 8;
        let leg = 2 + i * 4;
        let start = root + hip * Vec3::from_array(d[leg].map(|x| x as f32));
        let ankle = p.target(1 + i);
        let knee = joint(start, ankle, front + side * sign * 0.24, len(leg + 1), len(leg + 2));
        let thigh = basis(knee - start, hip_dir);
        let lower = basis(ankle - knee, hip_dir);
        out[base] = at(start, hip);
        out[base + 1] = at(start, thigh);
        out[base + 2] = at(knee, thigh);
        out[base + 3] = at(knee, lower);
        let raising = ((ankle.y - 180.) / 520.).clamp(0., 1.);
        let foot_dir = (front + side * sign * 0.18).lerp(lower.x_axis, raising * 0.8);
        let foot = basis(foot_dir, Vec3::Y.lerp(lower.y_axis, raising));
        let toe = ankle + foot * Vec3::from_array(d[leg + 3].map(|x| x as f32));
        out[base + 4] = at(ankle, lower);
        out[base + 5] = at(ankle, foot);
        out[base + 6] = at(toe, foot);
        out[base + 7] = at(toe, foot);
        out[63 + i] = out[base + 5];
        let base = 33 + i * 6;
        let arm = 12 + i * 4;
        let shoulder = root + up * len(arm) + body.z_axis * sign * (d[arm][2].unsigned_abs() as f32 + len(arm + 1));
        let mut wrist = p.target(4 + i);
        if p.state == State::Guard {
            wrist = head + front * 260. + side * sign * 107. + Vec3::Y * 50.;
        }
        let elbow = joint(shoulder, wrist, down + side * sign * 0.58 - front * 0.28, len(arm + 2), len(arm + 3));
        let upper = basis(elbow - shoulder, front);
        let fore = basis(wrist - elbow, front);
        out[base] = at(shoulder, body);
        out[base + 1] = at(shoulder, upper);
        out[base + 2] = at(elbow, upper);
        out[base + 3] = at(elbow, fore);
        out[base + 4] = at(wrist, fore);
        out[base + 5] = at(wrist, fore);
    }
    out
}
