//! A fighter's skeleton posed by a motion frame: the first 18 bones take the frame's rotations, both roots stand at
//! its root position, the rest keep their rest pose. Matrices are for column vectors, in the game's unit (about a
//! metre), Y up.
use glam::{Mat4, Vec3};
use ok_soulcalibur_dc_converter::{
    model::{self, Mat, Model},
    motion::{Frame, BONES},
};

#[derive(Clone)]
pub struct Bone {
    pub parent: Option<usize>,
    /// rest rotation and position (s16 game units as the model stores them)
    pub rotation: [i16; 3],
    pub position: Vec3,
}

#[derive(Clone)]
pub struct Rig {
    pub bones: Vec<Bone>,
    /// inverse bind matrices, for skinning
    pub inverse_bind: Vec<Mat4>,
}

/// A row-vector matrix as glam's column-vector one.
pub fn to_glam(m: &Mat) -> Mat4 {
    Mat4::from_cols_array_2d(m)
}

/// A bone's matrix in its parent's axes. Motion frames turn their bones in another axis order than the model's own
/// rest pose (see `model::motion_rotation`).
fn local(rotation: [i16; 3], position: Vec3, motion: bool) -> Mat4 {
    let [x, y, z] = rotation;
    let r = to_glam(&if motion { model::motion_rotation(x, y, z) } else { model::rotation(x, y, z) });
    Mat4::from_translation(position) * r
}

impl Rig {
    pub fn new(m: &Model) -> Self {
        let bones = m.bones.iter().map(|b| Bone { parent: b.parent, rotation: b.rotation, position: Vec3::from_array(b.position.map(|p| f32::from(p) / model::UNITS)) }).collect();
        let inverse_bind = m.bones.iter().map(|b| to_glam(&b.world).inverse()).collect();
        Self { bones, inverse_bind }
    }

    /// World matrices of every bone for a frame (`None`: the rest pose), placed at `at` facing `yaw` (radians about
    /// +Y; 0 faces +Z).
    pub fn pose(&self, frame: Option<&Frame>, at: Vec3, yaw: f32) -> Vec<Mat4> {
        let place = Mat4::from_translation(at) * Mat4::from_rotation_y(yaw);
        let mut world: Vec<Mat4> = Vec::with_capacity(self.bones.len());
        for (i, b) in self.bones.iter().enumerate() {
            let (rotation, position, motion) = match (frame, b.parent) {
                (Some(f), None) if i < BONES => (f.rotations[i], Vec3::from_array(f.root), true),
                (Some(f), _) if i < BONES => (f.rotations[i], b.position, true),
                _ => (b.rotation, b.position, false),
            };
            let l = local(rotation, position, motion);
            world.push(match b.parent {
                Some(p) => world[p] * l,
                None => place * l,
            });
        }
        world
    }

    /// Skinning matrices for a pose.
    pub fn skin(&self, world: &[Mat4]) -> Vec<Mat4> {
        world.iter().zip(&self.inverse_bind).map(|(w, ib)| *w * *ib).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_matrices_turn_into_column_ones() {
        let m = model::rotation(1234, -20000, 9000);
        let v = [0.3f32, -0.5, 0.8];
        let want = model::apply([v[0], v[1], v[2], 0.0], &m);
        let got = to_glam(&m).transform_vector3(Vec3::from_array(v));
        assert!((Vec3::from_array(want) - got).length() < 1e-5);
    }
}
