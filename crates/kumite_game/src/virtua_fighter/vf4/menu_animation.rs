//! Native 60 Hz menu presentation. The cursor's square-root approach and
//! three-pixel settling step follow Console_MoveNearCsr (SLUS-20616 0x25ac30).
//! This is presentation state, independent of the renderer and wall clock.

#[derive(Clone, Debug)]
pub struct Axis {
    pub value: f32,
    pub target: f32,
    direction: f32,
}

impl Axis {
    pub fn new(value: f32) -> Self {
        Self { value, target: value, direction: 0.0 }
    }

    pub fn target(&mut self, target: f32) {
        self.target = target;
        self.direction = if self.value < target { -1.0 } else { 1.0 };
    }

    pub fn settled(&self) -> bool {
        self.value == self.target && self.direction == 0.0
    }

    pub fn step(&mut self) {
        let delta = self.value - self.target;
        if self.direction == 0.0 || delta == 0.0 {
            self.direction = 0.0;
        } else if delta.signum() != self.direction {
            if delta.abs() < 3.0 {
                self.value = self.target + delta.signum() * 3.0;
            } else {
                self.value = self.target;
                self.direction = 0.0;
            }
        } else {
            let distance = if delta.abs() < 4.0 { 3.0 } else { 1.0 + 1.5 * delta.abs().sqrt() };
            self.value -= delta.signum() * distance;
        }
    }
}

#[derive(Clone, Debug)]
pub struct Cursor {
    pub y: Axis,
    pub width: Axis,
    pub phase: i8,
    pub frame: u32,
    destination_width: f32,
    pub ring_angles: [f32; 6],
    ring_speed: f32,
}

impl Cursor {
    pub fn new(y: f32, width: f32) -> Self {
        Self { y: Axis::new(y), width: Axis::new(width), phase: -1, frame: 70, destination_width: width, ring_angles: [0.0; 6], ring_speed: 1.0 }
    }

    pub fn select(&mut self, y: f32, width: f32, submenu: bool) {
        self.ring_speed = if self.y.value < y { -10.0 } else { 10.0 };
        self.y.target(y);
        self.destination_width = width;
        if submenu {
            self.frame = 0;
            self.phase = 0;
        } else {
            self.width.target(width);
        }
    }

    pub fn ready(&self) -> bool {
        self.phase == -1 && self.y.settled() && self.width.settled()
    }

    pub fn step(&mut self) {
        match self.phase {
            0 if self.frame == 10 => {
                self.width.target(2.0);
                self.phase = 1;
            }
            0 => {}
            1 => {
                self.width.step();
                if self.width.settled() {
                    self.phase = 2;
                }
            }
            2 => {
                self.y.step();
                if self.y.settled() {
                    self.width.target(self.destination_width);
                    self.phase = 3;
                }
            }
            3 => {
                self.width.step();
                if self.width.settled() {
                    self.phase = 4;
                }
            }
            _ => {
                self.y.step();
                self.width.step();
                self.phase = -1;
            }
        }
        for (angle, speed) in self.ring_angles.iter_mut().zip([0.7, -0.2, 0.3, -0.6, 0.5, -0.4]) {
            *angle = (*angle + speed * self.ring_speed).rem_euclid(360.0);
        }
        self.ring_speed = self.ring_speed.signum() * (self.ring_speed.abs() * 0.95).max(1.0);
        self.frame = self.frame.saturating_add(1);
    }
}

/// Console_MainSel_UpdatePosition's asymmetric approach, snapped within half a pixel.
pub fn approach(value: &mut f32, target: f32, positive: f32, negative: f32) {
    *value += (target - *value) * if *value < target { positive } else { negative };
    if (*value - target).abs() < 0.5 {
        *value = target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_matches_live_ps2_training_to_replay() {
        // Captured from 0x755c40/0x755c28, SLUS-20616; overshoot is intentional.
        let mut cursor = Cursor::new(108.0, 144.0);
        cursor.select(144.0, 127.0, false);
        for (y, width) in [(118.0, 136.8153), (126.6485, 131.1159), (133.8968, 127.0728), (139.6646, 124.0728), (143.7878, 124.0), (146.7878, 127.0), (147.0, 127.0), (144.0, 127.0)] {
            cursor.step();
            assert!((cursor.y.value - y).abs() < 0.001, "{} != {y}", cursor.y.value);
            assert!((cursor.width.value - width).abs() < 0.001, "{} != {width}", cursor.width.value);
        }
        assert!(cursor.ready());
    }

    #[test]
    fn submenu_collapses_then_moves_then_expands() {
        let mut c = Cursor::new(108.0, 144.0);
        c.select(0.0, 152.0, true);
        for _ in 0..11 {
            c.step();
            assert_eq!(c.y.value, 108.0);
        }
        while c.phase == 1 {
            c.step();
            assert_eq!(c.y.value, 108.0);
        }
        assert_eq!(c.width.value, 2.0);
        while c.phase == 2 {
            c.step();
            assert_eq!(c.width.value, 2.0);
        }
        for _ in 0..80 {
            c.step();
        }
        assert!(c.ready());
        assert_eq!((c.y.value, c.width.value), (0.0, 152.0));
    }
}

/// Fixed 60 Hz presentation clock. A suspended window does not fast-forward
/// through a transition when it is brought back to the foreground.
#[derive(Default)]
pub struct Clock {
    last: Option<f64>,
    fraction: f64,
}

impl Clock {
    pub fn ticks(&mut self, now: f64) -> usize {
        let delta = self.last.replace(now).map_or(0.0, |last| (now - last).clamp(0.0, 0.1));
        self.fraction += delta * 60.0;
        let ticks = (self.fraction + 1e-8).floor() as usize;
        self.fraction = (self.fraction - ticks as f64).max(0.0);
        ticks
    }
}

#[cfg(test)]
mod clock_tests {
    use super::Clock;
    #[test]
    fn presentation_has_the_same_steps_at_different_refresh_rates() {
        for hz in [30, 60, 120, 144] {
            let mut clock = Clock::default();
            let steps: usize = (0..=hz * 3).map(|frame| clock.ticks(frame as f64 / hz as f64)).sum();
            assert_eq!(steps, 180);
            assert_eq!(clock.ticks(100.0), 6, "bounded resume after suspension");
        }
    }
}
