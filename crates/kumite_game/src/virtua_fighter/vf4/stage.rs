//! Stage presentation timing, advanced once per simulation frame.

/// Evolution's TTB cursor (effps2_ctrl_trans_texture, SLUS-20616 0x26d1d0).
/// Repeated f32 addition matters: multiplying the tick by the speed changes
/// frame boundaries for sequences running at 0.15 frames per tick.
pub struct TextureClock {
    cursor: f32,
    speed: f32,
    frames: usize,
}

impl TextureClock {
    pub fn new(frames: usize, speed: f32) -> Option<Self> {
        (frames > 0 && frames <= 4096 && speed.is_finite() && speed >= 0.0 && speed <= frames as f32).then_some(Self { cursor: 0.0, speed: if speed == 0.0 { 0.0 } else { speed }, frames })
    }

    pub fn frame(&self) -> usize {
        self.cursor as usize
    }

    pub fn step(&mut self) {
        // The original's add.s discards low bits of the smaller operand before
        // adding and rounds toward zero. Both operands are nonnegative here.
        // Native round-to-nearest advances the 0.15-speed track too early.
        let (large, small) = if self.cursor >= self.speed { (self.cursor, self.speed) } else { (self.speed, self.cursor) };
        let gap = (large.to_bits() >> 23) - (small.to_bits() >> 23);
        let small = if gap >= 25 {
            0.0
        } else if gap > 0 {
            f32::from_bits(small.to_bits() & (u32::MAX << (gap - 1)))
        } else {
            small
        };
        let sum = f64::from(large) + f64::from(small);
        let rounded = sum as f32;
        self.cursor = if f64::from(rounded) > sum { f32::from_bits(rounded.to_bits() - 1) } else { rounded };
        if self.cursor as usize >= self.frames {
            // This subtraction is exact: cursor lies in [frames, 2 * frames].
            self.cursor -= self.frames as f32;
        }
    }
}

/// Dural's platform stays on the collision plane. The four tunnel sections
/// repeat twice along Z (SLUS-20616, efc_dur_stg_move_disp at 0x274f70).
#[derive(Default)]
pub struct DuralTunnel {
    offset: f32,
    first: usize,
    speed: f32,
}

impl DuralTunnel {
    /// efc_dur_stg_move_ctrl (0x275070). The signed difference in life drives
    /// the scenery. A round reset stops it without changing the section order.
    pub fn step(&mut self, hp: [i32; 2], phase: super::fight::Phase) {
        use super::fight::Phase;
        match phase {
            Phase::Ready => {
                self.speed = 0.;
                self.offset = 0.;
            }
            Phase::Fight => self.speed = hp[0].saturating_sub(hp[1]).clamp(-400, 400) as f32 * 0.002,
            Phase::Ko | Phase::Over => {}
        }
        self.offset += self.speed;
        if self.offset >= 25. {
            self.offset -= 50.;
            self.first = (self.first + 3) % 4;
        } else if self.offset <= -25. {
            self.offset += 50.;
            self.first = (self.first + 1) % 4;
        }
    }

    /// The same section occurs twice, 200 m apart. Use the section as
    /// the index so wrapping never needs a different mesh or texture.
    pub fn offsets(&self) -> [[f32; 2]; 4] {
        std::array::from_fn(|group| {
            let z = self.offset + ((group + 4 - self.first) % 4) as f32 * 50.;
            [z - 200., z]
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dural_tunnel_wraps_in_both_directions_without_a_jump() {
        use super::super::fight::Phase;
        let mut tunnel = DuralTunnel::default();
        assert_eq!(tunnel.offsets(), [[-200., 0.], [-150., 50.], [-100., 100.], [-50., 150.]]);
        for (hp, delta) in [([201, 76], 0.25), ([76, 201], -0.25)] {
            for _ in 0..1000 {
                let before = tunnel.offsets();
                tunnel.step(hp, Phase::Fight);
                for (pair, old) in tunnel.offsets().iter().zip(before) {
                    assert_eq!(pair[1] - pair[0], 200.);
                    assert_eq!((pair[0] - old[0] - delta).rem_euclid(200.), 0.);
                }
            }
        }
        tunnel.step([201, 50], Phase::Ready);
        assert_eq!(tunnel.offsets(), DuralTunnel::default().offsets());
    }

    #[test]
    fn texture_cursors_match_live_training_room() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../tests/vf4/evo_ps2_stage_textures.json")).unwrap();
        let rows = v["rows"].as_array().unwrap();
        let count = v["frames"].as_array().unwrap();
        for i in 0..4 {
            let bits = |row: &serde_json::Value, field: usize| row[1 + i * 2 + field].as_u64().unwrap() as u32;
            let speed = f32::from_bits(bits(&rows[0], 1));
            let mut clock = TextureClock::new(count[i].as_u64().unwrap() as usize, speed).unwrap();
            clock.cursor = f32::from_bits(bits(&rows[0], 0));
            for pair in rows.windows(2) {
                let ticks = pair[1][0].as_u64().unwrap() - pair[0][0].as_u64().unwrap();
                assert!((1..=4).contains(&ticks));
                for _ in 0..ticks {
                    clock.step();
                }
                assert_eq!(clock.cursor.to_bits(), bits(&pair[1], 0), "track {i}, tick {}", pair[1][0]);
                assert!(clock.frame() < clock.frames);
            }
        }
    }

    #[test]
    fn invalid_texture_timing_is_rejected() {
        for (count, speed) in [(0, 0.25), (4097, 0.25), (6, f32::NAN), (6, -1.0), (6, 7.0)] {
            assert!(TextureClock::new(count, speed).is_none());
        }
        let mut still = TextureClock::new(6, -0.0).unwrap();
        still.step();
        assert_eq!(still.cursor.to_bits(), 0);
    }
}
