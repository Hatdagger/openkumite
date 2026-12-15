//! Apply the native facial tracks after the ruled body pose, before attachments.
use glam::{Mat4, Quat, Vec3};
use kumite_assets::Character;
use kumite_sim::t4::face::{Face, BONES};

pub fn apply(ch: &Character, bones: &[usize], face: &Face, pose: &mut [Mat4]) {
    if face.types.iter().all(|&t| t == 0) {
        return;
    }
    let old = pose.to_vec();
    let mut local: Vec<_> = ch
        .nodes
        .iter()
        .enumerate()
        .map(|(n, node)| {
            let m = old.get(n).copied().unwrap_or(Mat4::IDENTITY);
            node.parent.and_then(|p| old.get(p)).map_or(m, |p| p.inverse() * m)
        })
        .collect();
    // Facial bones start from their authored local bind transform every frame.
    for &n in bones.iter().skip(84).take(26) {
        if let (Some(node), Some(m)) = (ch.nodes.get(n), local.get_mut(n)) {
            *m = Mat4::from_rotation_translation(node.rotation, node.translation);
        }
    }
    for ((&bone, &kind), v) in BONES.iter().zip(&face.types).zip(&face.tracks) {
        let Some(m) = bones.get(bone).and_then(|&n| local.get_mut(n)) else { continue };
        match kind {
            1..=4 => {
                if kind == 1 || kind == 4 {
                    m.x_axis *= v[0];
                }
                if kind == 2 || kind == 4 {
                    m.y_axis *= v[1];
                }
                if kind == 3 || kind == 4 {
                    m.z_axis *= v[2];
                }
            }
            5..=8 => {
                *m = Mat4::from_rotation_translation(Quat::from_array(*v).normalize(), m.w_axis.truncate());
            }
            20 => {
                m.w_axis = Vec3::new(v[0], v[1], v[2]).extend(1.0);
            }
            _ => {}
        }
    }
    // Resolve through parents rather than assuming glTF node order. This also
    // carries teeth, eyes and attachments with an animated jaw or eyelid.
    fn world(n: usize, ch: &Character, local: &[Mat4], out: &mut [Mat4], done: &mut [bool]) -> Mat4 {
        if done.get(n).copied().unwrap_or(true) {
            return out.get(n).copied().unwrap_or(Mat4::IDENTITY);
        }
        if let Some(d) = done.get_mut(n) {
            *d = true;
        }
        let parent = ch.nodes.get(n).and_then(|x| x.parent).map_or(Mat4::IDENTITY, |p| world(p, ch, local, out, done));
        let m = parent * local.get(n).copied().unwrap_or(Mat4::IDENTITY);
        if let Some(dst) = out.get_mut(n) {
            *dst = m;
        }
        m
    }
    let mut done = vec![false; pose.len()];
    for n in 0..pose.len() {
        world(n, ch, &local, pose, &mut done);
    }
}
