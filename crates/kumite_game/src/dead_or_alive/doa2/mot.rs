//! The motion files (the pack's `motion/<file>.mot`: the disc's own bytes, ok_doa2_converter docs/formats/motion.md)
//! and their curves as the game evaluates them: SLUS_200.71 0x2410D8 (start), 0x2410F8 (on to a frame; the key modes'
//! segment set-ups 0x4898D0: 0x241248, 0x2413B8, 0x2413E8, 0x241318), 0x241208 (the value). A motion is 44 tracks:
//! the root's position, three body rotations, per limb its end's position and rotation and the hinge's two angles.

/// A motion file's bytes. Every read is bounds-checked: past the end reads 0 (a key of 0 ends its curve), so a bad
/// file gives still poses, never a panic or an endless loop.
#[derive(Default, Clone)]
pub struct Mot(pub Vec<u8>);

impl std::fmt::Debug for Mot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mot({} bytes)", self.0.len())
    }
}

impl Mot {
    fn u16(&self, at: u32) -> u16 {
        let a = at as usize;
        self.0.get(a..a.wrapping_add(2)).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
    }

    pub(super) fn u32(&self, at: u32) -> u32 {
        u32::from(self.u16(at)) | u32::from(self.u16(at.wrapping_add(2))) << 16
    }

    /// The offset of motion `id`'s (& 0x3FF) 44 track offsets (the file's table: 0x298F00).
    pub fn motion(&self, id: u16) -> u32 {
        self.u32(4 * u32::from(id & 0x3FF))
    }

    /// Track `k`'s keys of the motion at `m`.
    pub fn track(&self, m: u32, k: u8) -> u32 {
        self.u32(m.wrapping_add(4 * u32::from(k)))
    }

    /// A key's value: 20 bits (the word's top 4 over the next word's 16) / 10000.
    pub(super) fn value(&self, key: u32) -> f32 {
        let hi = ((u32::from(self.u16(key) & 0xF000) << 16) as i32) >> 12;
        (hi | i32::from(self.u16(key.wrapping_add(2)))) as f32 / 10000.0
    }
}

/// A curve channel (0x1C bytes): +0 1 while keys follow (0 at the last; 2 marks a rotation group read raw), +2 / +4
/// the frames its segment starts / ends, +6 the segment's frames, +8 the next key, +0xC.. the segment's cubic.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Curve {
    pub on: i16,
    pub t0: i16,
    pub t1: i16,
    pub dt: i16,
    pub at: u32,
    pub c: [f32; 4],
}

/// The key sizes by mode (0x4898D0).
const KEY: [u32; 4] = [10, 4, 6, 8];

impl Curve {
    /// 0x2410D8: the curve from the keys at `at`, before its first frame (1).
    pub fn start(&mut self, at: u32) {
        (self.at, self.t1, self.on, self.t0, self.dt) = (at, 1, 1, 0, 0);
    }

    /// 0x2410F8: on to frame `t` (the keys before it skipped), the segment's cubic set up.
    pub fn go(&mut self, m: &Mot, t: i32) {
        let mut end = i32::from(self.t1);
        if t < end {
            return;
        }
        let (mut key, mut dt);
        loop {
            key = self.at;
            let w = m.u16(key);
            dt = i32::from((w >> 2) & 0x3FF);
            if w & 0xFFF == 0 {
                break;
            }
            end += dt;
            self.at = key.wrapping_add(KEY[usize::from(w & 3)]);
            if t < end {
                break;
            }
        }
        (self.t1, self.t0, self.dt) = (end as i16, (end - dt) as i16, dt as i16);
        let p0 = m.value(key);
        if dt == 0 {
            (self.c, self.on) = ([p0, 0.0, 0.0, 0.0], 0);
            return;
        }
        let (p1, d) = (m.value(self.at), f32::from(self.dt));
        let s = (p1 - p0) / d;
        let s16 = |o: u32| f32::from(m.u16(key.wrapping_add(o)) as i16);
        // the Hermite modes: slopes at both ends
        let hermite = |t0: f32, t1: f32| [p0, t0, (s * 3.0 - (t0 + t0 + t1)) / d, (s * -2.0 + (t0 + t1)) / (d * d)];
        self.c = match m.u16(key) & 3 {
            1 => [p0, s, 0.0, 0.0],
            2 => {
                let k = s16(4) * f32::from_bits(0x3800_0000);
                [p0, s + k * d, -k, 0.0]
            }
            3 => hermite(s16(4) * f32::from_bits(0x3700_0000), s16(6) * f32::from_bits(0x3700_0000)),
            _ => {
                let lo = |o: u32| i32::from(m.u16(key.wrapping_add(o)));
                let hi = |o: u32| i32::from((m.u16(key.wrapping_add(o)) >> 8) as u8 as i8) << 16;
                let (a, b) = ((i32::from(m.u16(key.wrapping_add(6)) as u8 as i8) << 16) | lo(4), hi(6) | lo(8));
                hermite(a as f32 / 1_000_000.0, b as f32 / 1_000_000.0)
            }
        };
    }

    /// 0x241208: the value at frame `t`.
    pub fn value(&self, t: f32) -> f32 {
        let u = t - f32::from(self.t0);
        ((self.c[3] * u + self.c[2]) * u + self.c[1]) * u + self.c[0]
    }
}

/// Radians to the game's angle units (65536 a turn; [64B438] = 6.28318), as the pose's ints.
pub(super) fn angle(v: f32) -> i32 {
    // (the game's 6.28318, not TAU: the angles must round as its do)
    (v * 65536.0 / f32::from_bits(0x40C9_0FD0)) as i32
}

/// 0x293CF8: three position curves on to frame `t`, their values.
pub fn position(c: &mut [Curve; 3], m: &Mot, t: i32) -> [f32; 3] {
    c.iter_mut().for_each(|c| c.go(m, t));
    c.map(|c| c.value(t as f32))
}

/// 0x293DA8: a rotation group from tracks `k` of motion `at` (raw when its first two tracks share their keys: per frame
/// three u16 angles, m_ files only).
pub fn start_rotation(c: &mut [Curve; 3], m: &Mot, at: u32, k: u8) {
    let (x, y) = (m.track(at, k), m.track(at, k + 1));
    if x == y {
        (c[0].on, c[0].at, c[0].t0, c[1].on, c[2].on) = (2, x, 1, 0, 0);
    } else {
        c.iter_mut().zip(k..).for_each(|(c, k)| c.start(m.track(at, k)));
    }
}

/// 0x293E30: a rotation group on to frame `t`, its angles.
pub fn rotation(c: &mut [Curve; 3], m: &Mot, t: i32) -> [i32; 3] {
    if c[0].on == 2 {
        let at = c[0].at.wrapping_add(6u32.wrapping_mul(t.wrapping_sub(i32::from(c[0].t0)) as u32));
        (c[0].t0, c[0].at) = (t as i16, at);
        return [0, 2, 4].map(|o| i32::from(m.u16(at.wrapping_add(o))));
    }
    c.iter_mut().for_each(|c| c.go(m, t));
    c.map(|c| angle(c.value(t as f32)))
}

/// 0x293FD8: a limb's hinge angles on to frame `t`.
pub fn hinge(c: &mut [Curve; 2], m: &Mot, t: i32) -> [i32; 2] {
    c.iter_mut().for_each(|c| c.go(m, t));
    c.map(|c| angle(c.value(t as f32)))
}

/// A pose (0x110 bytes: 0x5311F0 + 0x330 p + 0x110 k): the root's position, the rotations B (chest), C (head), A
/// (pelvis) in angle units, per limb its end's position and rotation and its hinge's angles; +0x100 the frame it is
/// of (0: none).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub root: [f32; 3],
    pub rot: [[i32; 3]; 3],
    pub limbs: [Limb; 4],
    pub frame: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limb {
    pub pos: [f32; 3],
    pub rot: [i32; 3],
    pub hinge: [i32; 2],
}

/// A player's motion playback: the curves (0x530340 + 0x1A4 p the limbs' positions then the root's, 0x530688 + 0x24C p
/// the rotations B, C, A then the limbs', 0x530B20 + 0xE0 p the hinges), the file they read (0 / 1 that player's, 2
/// the common one), the pose buffers and the cache's order of them (0x5311D0 + 12p), the pose drawn ([64F3D8 + 4p]),
/// the root's steps (0x52FEA0 + 16p) and the root's x / z it steps from (0x52FEE0 + 12p; 0x52FEC0 + 16p the slow
/// frames', 0x52FF60 + 16p their step), op 0x4D's target pose (0x298498: 0x5300A0 + 0xF0p the limbs' rotations, then
/// A, B, C; 0x530280 + 0x40p the limbs' positions, 0x530300 + 0x20p their hinges; [64F198 + 4p] the root's y).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Play {
    pub file: u8,
    pub root: [Curve; 3],
    pub rot: [[Curve; 3]; 3],
    pub limb_pos: [[Curve; 3]; 4],
    pub limb_rot: [[Curve; 3]; 4],
    pub hinge: [[Curve; 2]; 4],
    pub poses: [Pose; 3],
    pub slots: [u8; 3],
    pub cur: u8,
    pub delta: [f32; 3],
    pub last: [f32; 2],
    pub from: [f32; 2],
    pub slow: [f32; 2],
    pub target: Pose,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Keys as the disc has them: linear 0 -> 1.0 over 4 frames, then the end at 1.0; a bad file reads as an ended curve.
    #[test]
    fn curves_step_through_keys_and_bad_data_ends_them() {
        let key = |mode: u16, dt: u16, v: i32| {
            let w = mode | dt << 2 | ((v >> 16) as u16 & 0xF) << 12;
            [w.to_le_bytes(), (v as u16).to_le_bytes()].concat()
        };
        let m = Mot([key(1, 4, 0), key(0, 0, 10000)].concat());
        let mut c = Curve::default();
        c.start(0);
        let v: Vec<f32> = (1..=6)
            .map(|t| {
                c.go(&m, t);
                c.value(t as f32)
            })
            .collect();
        assert_eq!(v, [0.0, 0.25, 0.5, 0.75, 1.0, 1.0]);
        assert_eq!(c.on, 0);
        let bad = Mot(vec![0xFF; 3]);
        let mut c = Curve::default();
        c.start(1);
        c.go(&bad, 5000);
        assert!(c.value(5000.0).is_finite());
        c.start(3);
        c.go(&bad, 50);
        assert_eq!((c.on, c.value(50.0)), (0, 0.0));
        assert_eq!(bad.motion(5), 0);
    }
}
