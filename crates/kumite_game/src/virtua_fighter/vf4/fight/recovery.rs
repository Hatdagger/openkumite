//! Evolution's final nine-frame recovery blend (mot_calc_ctrl 0x2ac330,
//! make_rsmooth_data 0x2ab230). These are authored poses, not an idle-motion
//! crossfade. The pose stores local rotations and character-space IK targets.

use super::{smooth_node, Fighter, Setup};
use glam::{EulerRot, Mat4, Vec3};
use ok_vf4_converter::rig;

pub(super) fn apply(s: &Setup, i: usize, f: &Fighter, channels: &rig::Sampled) -> Option<rig::Posed> {
    let data = s.fighters[i].recovery_poses.as_ref()?;
    let m = s.info(i, &f.mot.name)?;
    let frames = data.blend_frames;
    let entry = f.mot.blend.as_ref().map_or(7.0, |b| b.frames);
    if f.mot.looped || f.air || m.smooth_flags & 0x100 != 0 || frames <= 0.0 || (f.mot.len as f32) < frames + entry || f.mot.f <= f.mot.len as f32 - frames {
        return None;
    }
    // The entry and recovery blends are mutually exclusive in the original.
    if f.mot.blend.as_ref().is_some_and(|b| b.w < 1.0) {
        return None;
    }
    // Special wall/down recoveries reorient their targets and the torso's
    // local matrices in make_rsmooth_data. Keep their authored animation
    // until those separate transforms have reference coverage.
    if m.smooth_flags & 0xd440 != 0 {
        return None;
    }
    let kind = (m.flags2 >> 8) as u8 & !0x40;
    let offense = s.fighters[i].char_id == 12 && f.style != 0;
    let index = match (kind, offense) {
        (0, false) => 0,
        (0x80, false) => 2,
        (1, false) => 4,
        (0x81, false) => 6,
        (3, _) => {
            if m.flags & 0x80_0000 == 0 {
                8
            } else {
                10
            }
        }
        (0, true) => 12,
        (0x80, true) => 14,
        _ => return None,
    };
    // smd_init latches the recovery side at entry. A later pp_mirror changes
    // the next stance, not this motion's saved recovery pose.
    let mirrored = f.mot.mirror ^ (m.flags2 & 0x4000 != 0);
    let pose = data.poses.get(index + usize::from(mirrored)).and_then(Option::as_ref)?;
    let w = (1.0 - (f.mot.len as f32 - f.mot.f) / frames).clamp(0.0, 1.0);
    // Motion targets are exported on the common skeleton. The original
    // recovery pass works on this fighter's skeleton (the saved pose's
    // shoulder and limb offsets already belong to this character).
    let skeleton = s.fighters[i].skeleton;
    let current = rig::pose_sampled(skeleton, channels);
    let mut v = *channels;
    let root_inverse = Mat4::from_cols_array(&current.nodes[0]).inverse();
    for (node, channel) in v.iter_mut().enumerate().skip(40) {
        channel.0 = root_inverse.transform_point3(Mat4::from_cols_array(&current.nodes[node]).w_axis.truncate()).to_array();
    }
    // The recovery targets follow the motion's horizontal root. Keeping that
    // root separate preserves the displacement already integrated by tick().
    let root = Vec3::from(v[46].0) * Vec3::new(1.0, 0.0, 1.0);
    let orientation = Mat4::from_cols_array(&rig::euler(v[1].1));
    let old_hips = Vec3::from(v[46].0);
    for (&node, matrix) in data.nodes.iter().zip(&pose.matrices) {
        if node >= v.len() {
            continue;
        }
        let target = Mat4::from_cols_array(matrix);
        if node == 1 || node >= 40 {
            let n = if node == 1 { 46 } else { node };
            // mot_recalc_rot_loop builds the limb targets after the hips
            // have blended; the unblended target therefore rides that delta.
            let shift = if node == 1 { Vec3::ZERO } else { Vec3::from(v[46].0) - old_hips };
            v[n].0 = (Vec3::from(v[n].0) + shift).lerp(root + orientation.transform_vector3(target.w_axis.truncate()), w).to_array();
        }
        // The root's rotation is retained by mot_calc_khara. Other authored
        // rotations are blended before the limbs' IK is solved.
        if node != 1 && node < 40 {
            let current = Mat4::from_cols_array(&rig::euler(v[node].1));
            let blended = smooth_node(&current, &target, w);
            let (z, y, x) = blended.to_scale_rotation_translation().1.to_euler(EulerRot::ZYX);
            v[node].1 = [x, y, z];
        }
    }
    for (node, scalar) in [13, 21].into_iter().zip(pose.scalars) {
        v[node].0[0] += (scalar - v[node].0[0]) * w;
    }
    Some(pose_character(skeleton, &v))
}

// Solve the blended targets on the character's own bone lengths. This is
// the same two-bone IK used by the motion rig, without its common-skeleton
// retarget pass: applying that pass twice shifts the hands during recovery.
fn pose_character(skeleton: usize, v: &rig::Sampled) -> rig::Posed {
    let d = &rig::SKELETON_T[skeleton.min(rig::SKELETON_T.len() - 1)];
    let mut p = [Mat4::IDENTITY; 47];
    let rotation = |n: usize| Mat4::from_cols_array(&rig::euler(v[n].1));
    let offset = |n: usize| Mat4::from_translation(Vec3::from(d[n]));
    p[0] = Mat4::from_translation(Vec3::from(v[0].0)) * rotation(0);
    p[46] = p[0] * Mat4::from_translation(Vec3::from(v[46].0));
    p[1] = p[46] * rotation(1);
    let root = p[0];
    let target = |n: usize| root.transform_point3(Vec3::from(v[n].0));
    let aim = |v: Vec3| Mat4::from_rotation_z(libm::atan2f(v.y, v.x)) * Mat4::from_rotation_y(libm::atan2f(-v.z, libm::sqrtf(v.x * v.x + v.y * v.y)));
    let cosine = |a: f32, b: f32, c: f32| if a * b <= 1e-12 { 1.0 } else { ((a * a + b * b - c * c) / (2.0 * a * b)).clamp(-1.0, 1.0) };
    let ik = |p: &mut [Mat4; 47], parent: usize, upper: usize, lower: usize, end: usize, sign: f32| {
        let local = p[parent].inverse().transform_point3(target(end));
        let (a, b, length) = (d[lower][0], d[end][0], local.length());
        let ca = cosine(a, length, b);
        let sa = libm::sqrtf((1.0 - ca * ca).max(0.0)) * sign;
        p[upper] = p[parent] * aim(local) * Mat4::from_rotation_z(libm::atan2f(sa, ca));
        let cb = cosine(a, b, length);
        let sb = -libm::sqrtf((1.0 - cb * cb).max(0.0)) * sign;
        p[lower] = p[upper] * offset(lower) * Mat4::from_rotation_z(libm::atan2f(sb, -cb));
        p[end] = p[lower] * offset(end);
    };
    p[2] = p[1] * rotation(2);
    p[3] = p[2] * aim(p[2].inverse().transform_point3(target(44)));
    p[44] = p[3] * offset(44);
    p[4] = p[44] * offset(4) * rotation(4);
    p[5] = p[4] * aim(p[4].inverse().transform_point3(target(45)));
    p[45] = p[5] * offset(45);
    p[7] = p[44] * rotation(7);
    let mut wrists = [Mat4::IDENTITY; 2];
    for (k, (shoulder, arm, upper, lower, hand, end)) in [(8, 9, 10, 11, 12, 41), (16, 17, 18, 19, 20, 40)].into_iter().enumerate() {
        p[shoulder] = p[44] * offset(shoulder) * rotation(shoulder);
        p[arm] = p[shoulder] * offset(arm) * rotation(arm);
        ik(&mut p, arm, upper, lower, end, -1.0);
        let wrist = p[lower] * offset(hand);
        let r = rotation(hand);
        p[hand] = wrist * r;
        wrists[k] = wrist * Mat4::from_rotation_x(libm::atan2f(r.z_axis.z.abs(), r.z_axis.y) - core::f32::consts::FRAC_PI_2);
    }
    p[25] = p[1] * rotation(25);
    for (hip, upper, lower, foot, toe, end) in [(26, 27, 28, 30, 31, 43), (33, 34, 35, 37, 38, 42)] {
        p[hip] = p[25] * offset(hip) * rotation(hip);
        ik(&mut p, hip, upper, lower, end, 1.0);
        p[foot] = p[lower] * offset(foot) * rotation(foot);
        p[toe] = p[foot] * offset(toe) * rotation(toe);
    }
    rig::Posed { nodes: p.map(|m| m.to_cols_array()), tekubi_l: wrists[0].to_cols_array(), tekubi_r: wrists[1].to_cols_array() }
}
