//! The fight camera, as Evolution's `calc_rob_camera` (SLUS_206.16 0x215960) runs it in the normal case: the
//! fighters' places 11 frames old (`get_rob_cam_work` 0x217650 keeps 12), the look-at eased to their midpoint and
//! raised with the camera's distance (`calc_rc_view_pos` 0x217430), the eye at a distance from the fighters'
//! separation and turned toward the side of their line (`calc_rc_camera_pos` 0x216fb0, `rot_2DR` 0x2ed770), level
//! with the look-at. Angles s16 (65536 a turn). Paired motions hold the orbit until the shorter recovery's last
//! 20 frames; authored throw and winner shots use exported curves. Full K.O./replay direction remains incomplete.

use crate::virtua_fighter::vf4;
use glam::Vec3;
use libm::{atan2f, cosf, fabsf, sinf, sqrtf};

/// 0x43ac90..0x43acb0
const MIN_DIST: f32 = 3.45;
const DIST_MUL: f32 = 1.45;
const HEIGHT_BASE: f32 = 1.45;
const HEIGHT_MUL: f32 = 1.45;
const DIST_EASE: f32 = 0.32;
/// the frames of the fighters' places the camera is behind
const DELAY: usize = 11;

fn s16(a: f32) -> i32 {
    (a / core::f32::consts::TAU * 65536.0) as i32 as i16 as i32
}

fn rad(a: i32) -> f32 {
    a as i16 as f32 / 65536.0 * core::f32::consts::TAU
}

/// dkAtan2 (0x222cd0): an s16 angle.
fn atan2(y: f32, x: f32) -> i32 {
    s16(atan2f(y, x))
}

/// An authored throw-camera request keeps its side choice while the bodies
/// cross. The receiving fighter can own the event and its model anchor.
#[derive(Default)]
pub struct MotionCamera {
    request: Option<(usize, u32, i32, usize)>,
    previous_flags: [u32; 2],
}

impl MotionCamera {
    pub fn step(&mut self, setup: &vf4::fight::Setup, fight: &vf4::fight::Fight, view: &Camera) -> Option<(Vec3, Vec3, f32, f32)> {
        use crate::virtua_fighter::vf4::fight::State;
        let previous = self.previous_flags;
        self.previous_flags = [0, 1].map(|i| setup.info(i, &fight.f[i].mot.name).map_or(0, |m| m.flags));
        let subjects = [0, 1].map(|i| setup.hips(i, &fight.f[i]));
        let mut shot = None;
        for i in 0..2 {
            let f = &fight.f[i];
            if !matches!(f.state, State::Throw | State::Thrown) {
                continue;
            }
            let Some(info) = setup.info(i, &f.mot.name) else { continue };
            let frame = (f.mot.f - 1.0).max(0.0);
            // Motion events use the one-based counter; curve samples use counter - 1.
            // Retail BLK_MI2_NA changes camera mode at counter 15, not 16.
            let Some(event) = info.cameras.iter().rev().find(|e| e.frame as f32 <= f.mot.f) else { continue };
            if event.camera < 0 || event.bank != 1 {
                continue;
            }
            let key = (i, info.id, event.frame);
            let index = match self.request {
                Some((actor, motion, frame, index)) if (actor, motion, frame) == key => index,
                _ => {
                    let parity = f.mot.mirror ^ (info.flags & 0x40_0000 != 0 && previous[1 - i] & 0x40_0000 != 0);
                    let right = (subjects[i] - subjects[1 - i]).dot((view.target - view.eye).cross(Vec3::Y)) > 0.0;
                    let index = event.camera as usize * 2 + usize::from(right == parity);
                    self.request = Some((i, info.id, event.frame, index));
                    index
                }
            };
            shot = setup.cameras.grapple(index, frame, setup.model_transform(i, f), f.mot.mirror, setup.stage.floor_y);
        }
        if shot.is_none() {
            self.request = None;
        }
        shot
    }
}

#[derive(Clone, Debug)]
pub struct Camera {
    /// +0xc, +0x18: the eye and the look-at (metres)
    pub eye: Vec3,
    pub target: Vec3,
    /// +0x3a: the eye's angle about the look-at
    yaw: i32,
    /// the fighters' places, newest first (0x736018, 0x736138)
    history: Vec<[Vec3; 2]>,
    /// 0x736010: the separation, kept within 0.05 m
    sep: f32,
    /// the field of view (degrees, 0x736384)
    pub fov: f32,
}

impl Camera {
    /// camera_req_pos_set: change the initial view without carrying a
    /// previous exercise's orbit into the new demonstration.
    pub fn reset_view(&mut self, eye: Vec3, target: Vec3) {
        self.eye = eye;
        self.target = target;
        self.yaw = atan2(eye.x - target.x, eye.z - target.z);
    }

    /// At the round's start, on the fighters `a`, `b` (hips heights `hips`) over the floor at `floor`: eased at once
    /// (flag 0x40: k = 1).
    pub fn new(a: Vec3, b: Vec3, hips: [f32; 2], floor: f32) -> Self {
        let mut c = Self { eye: Vec3::ZERO, target: (a + b) * 0.5, yaw: 0, history: vec![[a, b]; DELAY + 1], sep: (a - b).length(), fov: 45.0 };
        // (init_rob_camera's own place: the side of the fighters' line, as the step would turn to)
        let d = b - a;
        c.yaw = 0x8000 - (atan2(d.x, -d.z) + 0x4000);
        c.target.y = floor + 1.0;
        c.eye = c.target + Vec3::new(0.0, 0.0, 1.0);
        c.step(a, b, hips, floor, 1.0);
        c.step(a, b, hips, floor, 1.0);
        c
    }

    /// Hold the finishing shot's eye instead of orbiting as the defeated body
    /// crosses the winner. The stay-camera's target tracking (0x215750) uses
    /// a 0.8 m dead zone and 0.02 easing; the next round creates a fresh camera.
    pub fn finish(&mut self, subject: Vec3) {
        if (subject - self.target).length() > 0.8 {
            self.target = self.target.lerp(subject, 0.02);
        }
    }

    /// One frame with the fighters at `a`, `b` (F+0x98: the hips over the floor, in the air the root), their hips'
    /// heights now `hips` (F+0x90) and the floor at `floor`; `k` the ease (0.1 in a fight).
    pub fn step(&mut self, a: Vec3, b: Vec3, hips: [f32; 2], floor: f32, k: f32) {
        self.step_orbit(a, b, hips, floor, k, None);
    }

    /// calc_rc_camera_pos 0x217128: paired motions hold the orbit until
    /// twenty frames before the shorter recovery ends, then face the pair.
    pub fn step_fight(&mut self, setup: &vf4::fight::Setup, fight: &vf4::fight::Fight, k: f32) {
        let infos = [0, 1].map(|i| setup.info(i, &fight.f[i].mot.name));
        let paired = infos.iter().flatten().any(|m| m.flags & 0x30_0000 != 0);
        let recovery = [0, 1].map(|i| infos[i].and_then(|m| m.recovery_end).filter(|&f| f >= 0).unwrap_or(fight.f[i].mot.len));
        let shorter = usize::from(recovery[1] < recovery[0]);
        let orbit = paired.then_some(fight.f[shorter].mot.f < (recovery[shorter] - 20) as f32);
        self.step_orbit(fight.f[0].pos, fight.f[1].pos, [0, 1].map(|i| setup.hips(i, &fight.f[i]).y), setup.stage.floor_y, k, orbit);
    }

    fn step_orbit(&mut self, a: Vec3, b: Vec3, hips: [f32; 2], floor: f32, k: f32, paired: Option<bool>) {
        // (the first the one further left on the screen: +0xc8, its projected x)
        let right = (self.target - self.eye).cross(Vec3::Y);
        let (a, b) = if (a - b).dot(right) <= 0.0 { (a, b) } else { (b, a) };
        self.history.rotate_right(1);
        if let Some(h) = self.history.first_mut() {
            *h = [a, b];
        }
        let [pa, pb] = self.history.get(DELAY).copied().unwrap_or([a, b]);
        let snap = fabsf(k - 1.0) < 1.2e-7;
        let d = (self.eye - self.target).length();
        // calc_rc_view_pos: the look-at toward the midpoint, raised with the camera's distance
        let want = pa * 0.5 + pb * 0.5;
        self.target = if snap { want } else { want * k + self.target * (1.0 - k) };
        let y = 0.009_471 + 0.285_714 * d + floor;
        self.target.y = if fabsf(self.target.y - y) > 0.005 { y } else { self.target.y };
        self.target.y = self.target.y.max(floor + 1.0);
        // calc_rc_camera_pos: the distance from the separation (and the heights apart), the angle eased to the side
        let v = Vec3::new(pb.x - pa.x, 0.0, pb.z - pa.z);
        let sep = sqrtf(v.x * v.x + v.z * v.z);
        if fabsf(sep - self.sep) >= 0.05 {
            self.sep = sep;
        }
        // (the heights apart: the fighters' hips now, F+0x90, not the places kept: PCSX2, a launched Brad's 0x98 is 1.25 m
        // up, the camera stays at 3.45)
        let dh = fabsf(hips[1].max(floor) - hips[0].max(floor));
        let dist = (HEIGHT_BASE + dh * HEIGHT_MUL).max(self.sep) * DIST_MUL;
        let dist = dist.max(MIN_DIST);
        let s4 = (0x8000 - self.yaw) as i16 as i32;
        let ang = (atan2(v.x, -v.z) + 0x4000) as i16 as i32;
        let diff = (ang - s4) as i16 as i32;
        let mut s3 = if (-0x7ff..0x800).contains(&diff) {
            (diff as f32 * 0.05) as i32
        } else if diff > 0 {
            diff - 0x800
        } else {
            diff + 0x800
        };
        let f2 = (DIST_EASE * fabsf(d - dist)).min(1.0);
        s3 += (f2 * (diff - s3) as f32) as i32;
        let a0 = match paired {
            Some(true) => s4,
            Some(false) => ang,
            None => (s4 + s3) as i16 as i32,
        };
        // rot_2DR: the eye `dist` from the look-at at the angle a0
        let r = rad(a0);
        let want = Vec3::new(self.target.x + sinf(r) * dist, self.target.y, self.target.z - cosf(r) * dist);
        self.eye = if snap { want } else { want * k + self.eye * (1.0 - k) };
        self.eye.y = self.target.y;
        self.yaw = atan2(self.eye.x - self.target.x, self.eye.z - self.target.z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finishing_shot_keeps_its_eye_when_the_fighters_cross() {
        let a = Vec3::new(-1.0, 4.0, 0.0);
        let b = Vec3::new(1.0, 4.0, 0.0);
        let mut c = Camera::new(a, b, [5.0; 2], 4.0);
        let eye = c.eye;
        for frame in 0..150 {
            c.finish(Vec3::new(frame as f32 * 0.01, 4.7, 0.2));
            assert_eq!(c.eye, eye);
            assert!((c.eye - c.target).length() > 3.0);
        }
        let next = Camera::new(a, b, [5.0; 2], 4.0);
        assert_eq!(next.fov, 45.0);
        assert!((next.eye - eye).length() < 0.001);
    }

    /// PCSX2 (training, save state 16: Akira at x -0.99, Brad at 1.006 on the floor at 4 m): the eye (0, 5, 3.45),
    /// the look-at (0, 5, 0), the field of view 45.
    #[test]
    fn the_round_starts_as_on_the_ps2() {
        let c = Camera::new(Vec3::new(-0.99, 4.0, 0.0), Vec3::new(1.006, 4.0, 0.0), [5.0, 5.03], 4.0);
        assert!((c.eye - Vec3::new(0.0, 5.0, 3.45)).length() < 0.01, "{}", c.eye);
        assert!((c.target - Vec3::new(0.0, 5.0, 0.0)).length() < 0.01, "{}", c.target);
        assert_eq!(c.fov, 45.0);
    }
}

/// Authored winner camera data exported from Evolution's executable.
#[derive(Default, serde::Deserialize)]
pub struct Cameras {
    pub winners: Vec<Vec<WinnerPose>>,
    #[serde(default)]
    pub intros: Vec<Vec<WinnerPose>>,
    cameras: Vec<Track>,
    #[serde(default)]
    throws: Vec<Track>,
}

#[derive(serde::Deserialize)]
pub struct WinnerPose {
    pub motion: u32,
    camera: i16,
}

#[derive(serde::Deserialize)]
struct Track {
    start: f32,
    end: f32,
    flags: u32,
    channels: [Curve; 8],
}

#[derive(serde::Deserialize)]
struct Curve {
    default: f32,
    /// Frame, incoming tangent, outgoing tangent, value.
    keys: Vec<[f32; 4]>,
}

impl Curve {
    fn sample(&self, frame: f32) -> f32 {
        let Some(first) = self.keys.first() else { return self.default };
        if frame <= first[0] {
            return first[3];
        }
        for pair in self.keys.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if frame <= b[0] {
                let u = (frame - a[0]) / (b[0] - a[0]);
                let u2 = u * u;
                let u3 = u2 * u;
                // Camera tangents use seconds (60 frames), unlike MOTDAT's /30.
                let span = (b[0] - a[0]) / 60.0;
                return (2.0 * u3 - 3.0 * u2 + 1.0) * a[3] + (u3 - 2.0 * u2 + u) * span * a[2] + (-2.0 * u3 + 3.0 * u2) * b[3] + (u3 - u2) * span * b[1];
            }
        }
        self.keys.last().map_or(self.default, |k| k[3])
    }
}

impl Cameras {
    pub fn load(root: &std::path::Path) -> anyhow::Result<Self> {
        let path = root.join("gameplay/cameras.json");
        let Ok(bytes) = kumite_fs::read(&path) else { return Ok(Self::default()) };
        let data: Self = serde_json::from_slice(&bytes)?;
        for t in data.cameras.iter().chain(&data.throws) {
            anyhow::ensure!(t.start.is_finite() && t.end.is_finite() && t.start >= 0.0 && t.end >= t.start, "invalid camera duration");
            for c in &t.channels {
                anyhow::ensure!(c.default.is_finite() && c.keys.iter().flatten().all(|v| v.is_finite()), "invalid camera key");
                anyhow::ensure!(c.keys.windows(2).all(|p| p[1][0] > p[0][0]), "unordered camera keys");
            }
        }
        Ok(data)
    }

    /// calc_si_camera's winner branch: curves in the model's anchor frame,
    /// mirrored before the world transform. Return roll separately for rendering.
    pub fn winner(&self, character: usize, motion: u32, frame: f32, model: glam::Mat4, mirror: bool) -> Option<(Vec3, Vec3, f32, f32)> {
        let pose = self.winners.get(character)?.iter().find(|p| p.motion == motion)?;
        self.sample_pose(pose, frame, model, mirror)
    }

    /// The entrance table uses the same authored model-relative camera curves.
    pub fn intro(&self, character: usize, motion: u32, frame: f32, model: glam::Mat4, mirror: bool) -> Option<(Vec3, Vec3, f32, f32)> {
        let pose = self.intros.get(character)?.iter().find(|p| p.motion == motion)?;
        self.sample_pose(pose, frame, model, mirror)
    }

    fn sample_pose(&self, pose: &WinnerPose, frame: f32, model: glam::Mat4, mirror: bool) -> Option<(Vec3, Vec3, f32, f32)> {
        let track = self.cameras.get(usize::try_from(pose.camera).ok()?)?;
        Self::sample_track(track, frame, model, mirror)
    }

    /// pp_si_camera bank 1 uses paired entries in nagerare_sicam_tbl.
    /// calc_si_camera transforms through the victim's model and clamps the
    /// look-at to the floor and the eye at least one metre above it.
    pub fn grapple(&self, index: usize, frame: f32, model: glam::Mat4, mirror: bool, floor: f32) -> Option<(Vec3, Vec3, f32, f32)> {
        let track = self.throws.get(index)?;
        // The source advances elapsed time before deciding whether the shot
        // has ended, then samples the preceding time if it remains active.
        if frame + 1.0 > (track.end - track.start) * 60.0 && track.flags & 0x40 == 0 {
            return None;
        }
        let (mut eye, mut target, roll, fov) = Self::sample_track(track, frame, model, mirror)?;
        eye.y = eye.y.max(floor + 1.0);
        target.y = target.y.max(floor);
        Some((eye, target, roll, fov))
    }

    fn sample_track(track: &Track, frame: f32, model: glam::Mat4, mirror: bool) -> Option<(Vec3, Vec3, f32, f32)> {
        let duration = (track.end - track.start) * 60.0;
        let elapsed = if track.flags & 0x40 != 0 && duration > 0.0 { frame.rem_euclid(duration) } else { frame.clamp(0.0, duration) };
        let values = track.channels.each_ref().map(|c| c.sample(elapsed + track.start * 60.0));
        let sign = if mirror { -1.0 } else { 1.0 };
        let eye = model.transform_point3(Vec3::new(values[0] * sign, values[1], values[2]));
        let target = model.transform_point3(Vec3::new(values[3] * sign, values[4], values[5]));
        Some((eye, target, values[6].to_radians(), values[7]))
    }
}
