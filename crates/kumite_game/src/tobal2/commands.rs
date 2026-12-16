//! Fighter-relative directions in the opening attack table. SLPM-86033
//! scans backwards for a non-neutral run (0x8003e894) and separately
//! checks for two runs separated by neutral (0x8003eb80).
use kumite_sim::input::Pad;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Forward,
    Back,
    Up,
    Down,
}

#[derive(Clone, Default)]
pub(super) struct History {
    // The paired scan allows seventeen additional ticks after its two
    // matching samples. The single scan needs one earlier neutral tick.
    samples: [Option<Direction>; 20],
}
impl History {
    pub fn record(&mut self, pad: Pad, reverse: bool) {
        use Direction::*;
        let direction = if pad.left != pad.right {
            Some(if pad.right != reverse { Forward } else { Back })
        } else if pad.up != pad.down {
            Some(if pad.up != reverse { Up } else { Down })
        } else {
            None
        };
        self.samples.rotate_right(1);
        self.samples[0] = direction;
    }
    pub fn row(&self) -> Option<usize> {
        let latest = self.samples.iter().position(Option::is_some)?;
        let direction = self.samples[latest]?;
        let release = latest + self.samples[latest..].iter().position(Option::is_none)?;
        // A held direction doesn't count as repeated taps.
        let paired = self.samples[release + 1..].iter().position(|&v| v == Some(direction)).is_some_and(|offset| {
            let first = release + 1 + offset;
            self.samples[first..].contains(&None)
        });
        if !paired && release > 10 {
            return None;
        }
        Some(2 * (direction as usize) + usize::from(paired))
    }
}

/// Eight groups of high, middle, low commands follow the five ordinary
/// attack rows. Repeated action IDs are intentional.
#[derive(Default)]
pub(super) struct Directional(pub [[u16; 3]; 8]);
impl Directional {
    // Attacks::read checks command block length before this is called.
    pub fn read(data: &[u8]) -> Self {
        Self(std::array::from_fn(|row| {
            std::array::from_fn(|button| {
                let offset = 2 * (0xb2 + row * 3 + button);
                u16::from_le_bytes([data[offset], data[offset + 1]])
            })
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_expires_even_if_held() {
        let forward = Pad { right: true, ..Default::default() };
        for tail in [forward, Pad::default()] {
            let mut h = History::default();
            h.record(forward, false);
            for _ in 1..10 {
                h.record(tail, false);
                assert_eq!(h.row(), Some(0));
            }
            h.record(tail, false);
            assert_eq!(h.row(), None);
        }
    }
    #[test]
    fn double_tap_requires_release_and_expires() {
        for delay in [3, 18, 19] {
            let mut h = History::default();
            for i in 0..=delay {
                h.record(Pad { left: i < 2 || i == delay, ..Default::default() }, true);
            }
            assert_eq!(h.row(), Some(usize::from(delay <= 18)));
        }
        let mut h = History::default();
        for _ in 0..100 {
            h.record(Pad { up: true, ..Default::default() }, false);
        }
        assert_eq!(h.row(), None);
    }
}
