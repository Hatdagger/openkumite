//! Opponent tracking from Evolution's mot_leaf_data_make (0x2a5860)
//! and kao_ang_check / mot_recalc_main_loop (0x2a3990 / 0x2a68d0).
use super::{smooth_node, Mat4, Vec3};
use core::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Debug, Default)]
pub(super) struct Gaze {
    pub target: Vec3,
    pub weight: f32,
    tracking: bool,
}

/// The torso's forward/up reference used by both range checks. The motion
/// rig aims its +X axis along each bone, rather than using a Y-up neck frame.
fn reference(chest: Mat4) -> Mat4 {
    chest * Mat4::from_rotation_y(FRAC_PI_2) * Mat4::from_rotation_x(FRAC_PI_2)
}

impl Gaze {
    pub fn update(&mut self, chest: Mat4, target: Vec3, enabled: bool, immediate: bool) {
        let v = reference(chest).inverse().transform_point3(target);
        let yaw = v.x.atan2(v.z);
        let pitch = v.y.atan2(v.x.hypot(v.z));
        // Hysteresis: an acquired target can move farther before tracking
        // releases than a new target can before tracking starts.
        let (yaw_max, pitch_min, pitch_max) = if self.tracking { (0x5000, -0x2800, 0x3800) } else { (0x4000, -0x2000, 0x3000) };
        let angle = |n: i32| n as f32 * TAU / 65536.0;
        let in_range = yaw.abs() <= angle(yaw_max) && pitch >= angle(pitch_min) && pitch <= angle(pitch_max);
        let active = enabled && in_range;
        self.weight = if immediate {
            0.0
        } else if active {
            (self.weight + f32::from_bits(0x3dbe_76c9)).min(1.0)
        } else {
            (self.weight - if enabled && !in_range { 0.06 } else { 0.2 }).max(0.0)
        };
        self.target = if self.tracking { self.target * 0.7 + target * 0.3 } else { target };
        self.tracking = active && !immediate;
    }

    pub fn apply(&self, nodes: &mut [super::rig::Mat; 47], place: Mat4) {
        if self.weight <= 0.0 {
            return;
        }
        let parent = Mat4::from_cols_array(&nodes[4]);
        let chest = Mat4::from_cols_array(&nodes[3]);
        let basis = reference(chest);
        let target = place.inverse().transform_point3(self.target);
        let v = basis.inverse().transform_point3(target);
        let yaw = v.x.atan2(v.z).clamp(-TAU * 0x3800 as f32 / 65536.0, TAU * 0x3800 as f32 / 65536.0);
        let pitch = v.y.atan2(v.x.hypot(v.z)).clamp(-TAU * 0x800 as f32 / 65536.0, TAU * 0x3000 as f32 / 65536.0);
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        let limited = basis.transform_point3(Vec3::new(sy * cp, sp, cy * cp) * v.length());
        let local = parent.inverse().transform_point3(limited);
        let aim = Mat4::from_rotation_z(local.y.atan2(local.x)) * Mat4::from_rotation_y((-local.z).atan2(local.x.hypot(local.y)));
        let current = Mat4::from_cols_array(&nodes[5]);
        let head = parent * smooth_node(&(parent.inverse() * current), &aim, self.weight);
        let tip = current.inverse() * Mat4::from_cols_array(&nodes[45]);
        nodes[5] = head.to_cols_array();
        nodes[45] = (head * tip).to_cols_array();
    }
}
