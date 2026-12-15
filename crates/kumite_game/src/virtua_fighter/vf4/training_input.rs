//! Training input displays, sampled at simulation frequency rather than redraw frequency.
//! The event list and 49-frame strip follow frtrTrainingCommandInfo / frtrInputKeyDisp.
use super::fight::Buttons;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Off,
    Events,
    Timeline,
    Controller,
}

impl Display {
    pub fn cycle(self, direction: i32) -> Self {
        [Self::Off, Self::Events, Self::Timeline, Self::Controller][(self as i32 + direction).rem_euclid(4) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub pad: u16,
    /// Frames since the preceding input event, including neutral frames.
    pub frames: u16,
}

#[derive(Clone, Debug)]
pub struct History {
    pub events: VecDeque<Event>,
    pub elapsed: u16,
    samples: [u16; 49],
    next: usize,
    tail: u8,
    pub pad: u16,
    /// Remaining ticks of the controller's press rings and repeating held cues.
    pub press: [u8; 3],
    pub held: [u8; 3],
    pub directions: [u8; 9],
    pub previous_direction: usize,
    pub pulse: f32,
    pulse_velocity: f32,
}

impl Default for History {
    fn default() -> Self {
        Self {
            events: VecDeque::with_capacity(11),
            elapsed: 0,
            samples: [0; 49],
            next: 0,
            tail: 0,
            pad: 0,
            press: [0; 3],
            held: [0; 3],
            directions: [0; 9],
            previous_direction: 5,
            pulse: 0.0,
            pulse_velocity: 0.01,
        }
    }
}

/// Screen-relative directions, as shown on the original training controller.
pub fn pad(buttons: Buttons) -> u16 {
    [(buttons.g, 1), (buttons.p, 2), (buttons.k, 4), (buttons.right, 16), (buttons.left, 32), (buttons.down, 64), (buttons.up, 128)]
        .into_iter()
        .fold(0, |bits, (on, bit)| bits | if on { bit } else { 0 })
}

pub fn direction(pad: u16) -> usize {
    match pad & 0xf0 {
        0x60 => 1,
        0x40 => 2,
        0x50 => 3,
        0x20 => 4,
        0x10 => 6,
        0xa0 => 7,
        0x80 => 8,
        0x90 => 9,
        _ => 5,
    }
}

impl History {
    pub fn tick(&mut self, buttons: Buttons, display: Display, event_rows: usize) {
        let value = pad(buttons);
        let pressed = value & !self.pad & 7;
        match display {
            Display::Events => {
                self.elapsed = self.elapsed.saturating_add(1).min(999);
                let changed = if value & 0xf0 != self.pad & 0xf0 { value & 0xf0 } else { 0 };
                if pressed | changed != 0 {
                    self.events.push_front(Event { pad: pressed | changed, frames: self.elapsed });
                    self.events.truncate(event_rows.clamp(1, 11));
                    self.elapsed = 0;
                }
            }
            Display::Timeline => {
                self.samples[self.next] = value;
                if value != 0 {
                    self.tail = 3;
                }
                self.tail = self.tail.saturating_sub(1);
                if self.tail > 0 {
                    self.next = (self.next + 1) % self.samples.len();
                }
            }
            Display::Controller => {
                self.pulse += self.pulse_velocity;
                if self.pulse >= 1.0 {
                    self.pulse = 1.0;
                    self.pulse_velocity = -0.01;
                }
                if self.pulse_velocity < 0.0 && self.pulse < 0.3 {
                    self.pulse = 0.3;
                    self.pulse_velocity = 0.01;
                }
                for (i, bit) in [1, 2, 4].into_iter().enumerate() {
                    if pressed & bit != 0 {
                        self.press[i] = 16;
                    }
                    if value & bit != 0 && self.held[i] == 0 {
                        self.held[i] = 16;
                    }
                    self.press[i] = self.press[i].saturating_sub(1);
                    self.held[i] = self.held[i].saturating_sub(1);
                }
                let dir = direction(value);
                if dir != 5 && self.directions[dir - 1] == 0 {
                    self.directions[dir - 1] = 16;
                }
                for left in &mut self.directions {
                    *left = left.saturating_sub(1);
                }
                self.previous_direction = direction(self.pad);
            }
            Display::Off => {}
        }
        self.pad = value;
    }

    /// Leftmost is newest; each sample also supplies its preceding pad for hold bars.
    pub fn timeline(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        (0..49).map(|age| {
            let i = (self.next + 48 - age) % 49;
            (self.samples[i], self.samples[(i + 48) % 49])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_history_matches_original_command_training_capture() {
        let data: serde_json::Value = serde_json::from_str(include_str!("../../../tests/vf4/evo_ps2_training_input_events.json")).unwrap();
        let mut h = History::default();
        let mut previous = Buttons::default();
        for row in data["rows"].as_array().unwrap() {
            // PINE writes are asynchronous; the captured interval exposes
            // any old-pad tick between the preceding read and the write.
            for _ in 0..row["prior_pad_frames"].as_u64().unwrap_or(0) {
                h.tick(previous, Display::Events, 7);
            }
            let p = row["pad"].as_u64().unwrap();
            let b = Buttons { g: p & 1 != 0, p: p & 2 != 0, k: p & 4 != 0, right: p & 16 != 0, left: p & 32 != 0, down: p & 64 != 0, up: p & 128 != 0 };
            for _ in 0..row["frames"].as_u64().unwrap() {
                h.tick(b, Display::Events, 7);
            }
            previous = b;
            assert_eq!(u64::from(h.elapsed), row["age"].as_u64().unwrap(), "{}", row["input"]);
            let next = row["next"].as_u64().unwrap() as usize;
            for (i, entry) in h.events.iter().enumerate() {
                let original = &row["entries"][(next + 6 - i) % 7];
                assert_eq!(serde_json::json!([entry.pad, entry.frames]), *original, "{}", row["input"]);
            }
        }
    }

    #[test]
    fn event_history_tracks_edges_and_intervals_not_held_repeats_or_release() {
        let mut h = History::default();
        let right = Buttons { right: true, ..Default::default() };
        h.tick(right, Display::Events, 7);
        for _ in 0..4 {
            h.tick(right, Display::Events, 7);
        }
        h.tick(Buttons { p: true, ..right }, Display::Events, 7);
        h.tick(Buttons::default(), Display::Events, 7);
        h.tick(right, Display::Events, 7);
        assert_eq!(h.events.iter().copied().collect::<Vec<_>>(), [Event { pad: 16, frames: 2 }, Event { pad: 2, frames: 5 }, Event { pad: 16, frames: 1 }]);
        for _ in 0..1100 {
            h.tick(right, Display::Events, 7);
        }
        assert_eq!(h.elapsed, 999);
        for _ in 0..10 {
            h.tick(Buttons::default(), Display::Events, 7);
            h.tick(right, Display::Events, 7);
        }
        assert_eq!(h.events.len(), 7);
    }

    #[test]
    fn timeline_preserves_idle_history_then_wraps_and_resumes() {
        let mut h = History::default();
        let p = Buttons { p: true, ..Default::default() };
        for _ in 0..60 {
            h.tick(p, Display::Timeline, 7);
        }
        assert!(h.timeline().all(|(pad, _)| pad == 2));
        for _ in 0..2 {
            h.tick(Buttons::default(), Display::Timeline, 7);
        }
        let held: Vec<_> = h.timeline().collect();
        for _ in 0..600 {
            h.tick(Buttons::default(), Display::Timeline, 7);
        }
        assert_eq!(h.timeline().collect::<Vec<_>>(), held);
        h.tick(p, Display::Timeline, 7);
        assert_eq!(h.timeline().next(), Some((2, 0)));
    }

    #[test]
    fn controller_press_is_an_edge_but_held_cue_repeats() {
        let mut h = History::default();
        let p = Buttons { p: true, down: true, right: true, ..Default::default() };
        h.tick(p, Display::Controller, 7);
        assert_eq!((h.press[1], h.held[1], h.directions[2]), (15, 15, 15));
        for _ in 0..16 {
            h.tick(p, Display::Controller, 7);
        }
        assert_eq!((h.press[1], h.held[1]), (0, 15));
        h.tick(Buttons::default(), Display::Off, 7);
        h.tick(p, Display::Controller, 7);
        assert_eq!(h.press[1], 15);
    }
}
