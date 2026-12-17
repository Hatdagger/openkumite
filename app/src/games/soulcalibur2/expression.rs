//! Visual-only face controllers on the shared human rig. The head's +X
//! points forward, +Z up. Rotate the whole jaw subtree about its own hinge.
use glam::{Mat4, Vec3};
use ok_soulcalibur2_converter::model::Joint;
pub(super) fn apply(joints: &[Joint], bones: &mut [Mat4], tick: usize, speech: f32, pain: f32) {
    if bones.len() < 86 || joints.get(79).is_none_or(|j| j.name != "AGO") || joints.get(85).is_none_or(|j| j.name != "BERO2") {
        return;
    }
    let head = bones[3];
    let inverse = head.inverse();
    if !inverse.is_finite() {
        return;
    }
    let phase = (tick % 193) as f32;
    let blink = (1. - (phase - 121.).abs() * 0.25).max(pain * 0.72).clamp(0., 1.);
    for side in [0, 8] {
        let shift = |z: f32| head.transform_vector3(Vec3::Z * z).extend(0.);
        bones[60 + side].w_axis += shift(-0.0025 * pain);
        bones[61 + side].w_axis += shift(0.0015 * speech);
        bones[63 + side].w_axis += shift(-0.006 * blink);
        bones[64 + side].w_axis += shift(0.002 * blink);
        bones[65 + side].w_axis += shift(0.0015 * pain);
    }
    let open = speech.max(pain * 0.58).clamp(0., 1.);
    if open > 0. {
        let pivot = inverse.transform_point3(bones[79].w_axis.truncate());
        let hinge = head * Mat4::from_translation(pivot) * Mat4::from_rotation_y(0.105 * open) * Mat4::from_translation(-pivot) * inverse;
        for bone in &mut bones[79..=85] {
            *bone = hinge * *bone;
        }
        bones[76].w_axis += head.transform_vector3(Vec3::Z * (0.001 * open)).extend(0.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jaw_moves_in_head_space_without_detaching_the_tongue() {
        let mut rig = vec![Joint { name: String::new(), translation: Vec3::ZERO, rotation: Vec3::ZERO, parent: None }; 86];
        rig[79].name = "AGO".into();
        rig[85].name = "BERO2".into();
        let head = Mat4::from_translation(Vec3::ONE) * Mat4::from_rotation_x(1.1);
        let mut bones = [head; 86];
        bones[85] *= Mat4::from_translation(Vec3::X * 0.1);
        apply(&rig, &mut bones, 121, 1., 0.);
        assert_eq!(bones[3], head);
        assert!((head.inverse() * bones[85]).w_axis.z < -0.008);
        assert!((bones[79].inverse() * bones[85]).w_axis.truncate().abs_diff_eq(Vec3::X * 0.1, 1e-5));
        assert!((head.inverse() * bones[63]).w_axis.z < -0.005);
    }
}
