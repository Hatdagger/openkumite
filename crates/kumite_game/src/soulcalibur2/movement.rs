//! Ground movement from the US action bank. Row numbers are local to
//! the discipline. The first step, the run cycle and the stop are separate
//! clips. A tap commits on release, unless an attack or guard wins the tick.
use super::{commands::Scripts, Action, Actor, Animation, Fight, Vec3};
use anyhow::{ensure, Result};
use std::collections::BTreeMap;

const ONE: i32 = 10000;
const UP: u8 = 68;
const DOWN: u8 = 71;

// Each column is a physical input relative to the camera. The row numbers
// are in the actor's space. Flip the lateral lane when switching sides.
fn entry(direction: u8, screen: f32) -> u8 {
    let direction = if screen < 0. && matches!(direction,1..=3|7..=9) {
        if direction > 6 {
            direction - 6
        } else {
            direction + 6
        }
    } else {
        direction
    };
    match direction {
        6 => 48,
        4 => 49,
        8 => UP,
        9 => UP + 1,
        7 => UP + 2,
        2 => DOWN,
        3 => DOWN + 1,
        1 => DOWN + 2,
        _ => 0,
    }
}
fn run(start: u8) -> u8 {
    match start {
        48 => 61,
        49 => 67,
        UP..=73 => start + 6,
        _ => 0,
    }
}
fn cycle(start: u8) -> u8 {
    match start {
        48 => 62,
        49 => 86,
        UP..=73 => 88 + 2 * (start - UP),
        _ => 0,
    }
}
fn tap(start: u8) -> u8 {
    match start {
        48 | 49 => start + 2,
        UP..=73 => start - 16,
        _ => 0,
    }
}

#[derive(Clone, Copy)]
struct Pace {
    speed: i32,
    angle: i16,
}
impl Default for Pace {
    fn default() -> Self {
        Self { speed: ONE, angle: 0 }
    }
}

// 0x19 takes a big-endian binary16 percentage. Retain fractional
// percentages (e.g. 123.5). Restrict the exponent before shifting.
fn rate(bits: u16) -> Option<i32> {
    let exponent = bits >> 10;
    if !(20..=22).contains(&exponent) {
        return None;
    }
    let mantissa = 1024 + i32::from(bits & 1023);
    let scale = 1 << (25 - exponent);
    let speed = (100 * mantissa + scale / 2) / scale;
    (5000..=20000).contains(&speed).then_some(speed)
}
pub(super) struct Track {
    pub clip: Animation,
    duration: i32,
    normal: Pace,
    close: Option<(u16, Pace)>,
    carry_phase: bool,
}
impl Track {
    fn pace(&self, distance: u16) -> Pace {
        self.close.filter(|(limit, _)| distance <= *limit).map_or(self.normal, |(_, pace)| pace)
    }
    fn decode(&mut self, row: u8, code: &[u8]) {
        // Only the known ground movement rows use these selector layouts.
        // Voldo's rear-facing branches precede the normal facing pair.
        let mut rates = code.windows(9).rev().filter(|w| w[..4] == [0x8b, 0, 0x19, 0x89] && w[6..] == [0x25, 3, 2]).map(|w| rate(u16::from_be_bytes([w[4], w[5]])));
        let mut angles = code
            .windows(18)
            .rev()
            .filter(|w| w[..4] == [0x8b, 0, 0x29, 0x89] && matches!(w[6..], [0x8b, 0, 1 | 3, 0x89, _, _, 0x8b, 0, 1, 0x25, 3, 5]))
            .map(|w| i16::from_be_bytes([w[4], w[5]]).clamp(-90, 90));
        if matches!(row,52..=57|74..=79|88..=98) {
            self.normal.angle = angles.next().unwrap_or(0);
        }
        if matches!(row,74..=79|86..=98|100) {
            self.normal.speed = rates.next().flatten().unwrap_or(ONE);
            // Selector 0x14 compares the separation in millimetres.
            // A backward stride uses a longer range than a sidestep.
            let near = code.windows(12).rev().find(|w| w[..7] == [0x8b, 0, 0x14, 0x8b, 0x7f, 0xff, 0x89] && w[9..] == [0xa5, 1, 3]);
            if let (Some(w), Some(Some(speed))) = (near, rates.next()) {
                let angle = angles.next().unwrap_or(self.normal.angle);
                self.close = Some((u16::from_be_bytes([w[7], w[8]]), Pace { speed, angle }));
            }
        }
    }
}
pub(super) struct Bank(BTreeMap<u8, Track>);
impl Bank {
    pub fn load(scripts: &Scripts<'_>, clip: impl Fn(usize) -> Result<Animation>, header: impl Fn(usize) -> Result<(usize, usize)>) -> Result<Self> {
        let mut tracks = BTreeMap::new();
        for row in (50..=57).chain([61, 62, 63, 64, 65, 67]).chain(68..=79).chain((86..=98).step_by(2)).chain([100, 102, 103, 104, 114]) {
            let animation = clip(usize::from(row))?;
            ensure!((1..=300).contains(&animation.ticks), "invalid locomotion length");
            // The forward stride alternates two half cycles. Where
            // the action requests the entire clip, use its declared length.
            let (clock, length) = header(usize::from(row))?;
            let duration = match length {
                0xfffe => animation.ticks,
                ticks => ticks,
            };
            ensure!((1..=300).contains(&duration), "invalid locomotion duration");
            let mut track = Track { clip: animation, duration: duration as i32 * ONE, normal: Pace::default(), close: None, carry_phase: clock == 0xbf80 };
            track.decode(row, scripts.get(usize::from(row))?);
            tracks.insert(row, track);
        }
        Ok(Self(tracks))
    }
    pub fn clip(&self, row: u8) -> &Animation {
        &self.0[&row].clip
    }
}

impl Action {
    pub(super) fn travel(self) -> Option<u8> {
        match self {
            Self::Advance => Some(48),
            Self::Retreat => Some(49),
            Self::Step(row) => Some(row),
            _ => None,
        }
    }
    pub(super) fn free(self) -> bool {
        matches!(self, Self::Idle | Self::Guard | Self::Crouch) || self.travel().is_some()
    }
}

// Fixed point so rollback, web and native use the same transition tick.
#[derive(Default, Clone, Copy, Hash)]
pub(super) struct Travel {
    lane: u8,
    last: Option<usize>,
    lane_ticks: u8,
    phase: i32,
    speed: i32,
    turn: i32,
    from: i32,
    held: u16,
}
impl Travel {
    fn clock(self, row: u8) -> i32 {
        // The run clock ramps toward a script rate. A separate, capped
        // multiplier drops with held time, even across clip boundaries.
        // Units are 1/40,000. The first stride enables it at phase 9.
        let t = i32::from(self.held);
        let loss = match row {
            67 | 86 => (200 * t).min(10_000),
            74..=79 if self.phase < 9 * ONE => 0,
            74 | 77 | 88 | 94 => (84 * (t + 4)).min(6000),
            75 | 78 | 90 | 96 | 100 => (16 * (t + 4)).min(1600),
            76 | 79 | 92 | 98 => (119 * (t + 4)).min(7000),
            _ => 0,
        };
        (self.speed * (40_000 - loss) + 20_000) / 40_000
    }
    fn ends(self, row: u8, duration: i32) -> bool {
        self.phase + self.clock(row) > duration
    }
    // Heading is relative to the line between the fighters. A new
    // stride carries part of the previous turn into its opening.
    fn steer(&mut self, row: u8, angle: i16, frame: usize) {
        let target = i32::from(angle) * 100;
        self.turn = if matches!(row,74..=79 | 88..=98) {
            // Start clips turn faster at the beginning of the stride.
            // Approximate the measured arc with a quadratic easing.
            let n = frame.min(32) as i32;
            let blend = if row < 86 { (n * (80 - n) - 40).clamp(0, 1536) } else { (n * 2 - 1) * 24 };
            self.from + (target - self.from) * blend / 1536
        } else {
            target
        };
    }

    pub fn sample(self) -> usize {
        (self.phase / 100) as usize
    }
}
impl Actor {
    fn next_step(&self, lane: u8) -> u8 {
        let Some(row) = self.action.travel() else { return lane };
        let start = self.travel.lane;
        let elapsed = self.frame;
        let end = self.style.movement.0.get(&row).is_some_and(|track| self.travel.ends(row, track.duration));
        if lane != 0 && lane != start {
            return match row {
                61..=63 | 67 | 74..=79 | 86..=98 | 100 => match lane {
                    48 => 100,
                    49 => 67,
                    _ => cycle(lane),
                },
                _ => lane,
            };
        }
        match row {
            48 | 49 | 68..=73 => {
                if lane == 0 {
                    tap(start)
                } else if elapsed >= if row < 50 { 12 } else { 5 } {
                    run(start)
                } else {
                    row
                }
            }
            50..=57 if lane != 0 => run(lane),
            61..=63 if lane == 0 => {
                if row == 63 {
                    64
                } else {
                    65
                }
            }
            67 if lane == 0 => 114,
            74..=79 if lane == 0 && self.travel.phase < 9 * ONE => tap(start),
            74..=79 | 88..=98 if lane == 0 => {
                if start < DOWN {
                    103
                } else {
                    104
                }
            }
            86 if lane == 0 => 102,
            100 if lane == 0 => 64,
            // The turn into a forward run can wrap the clip mid-turn.
            100 if self.travel.lane_ticks >= 13 => 61,
            100 => 100,
            62 if end => 63,
            61 | 63 | 67 | 74..=79 | 86..=98 if end => cycle(start),
            64 | 65 | 102..=104 | 114 if lane != 0 => lane,
            _ if end => 0,
            _ => row,
        }
    }
    /// Called only after checking attacks, throws, jumps and defense.
    pub(super) fn locomotion(&mut self, axis: Vec3, screen: f32, distance: u16) {
        let lane = entry(self.input.direction, screen);
        let row = self.next_step(lane);
        let old = self.action.travel();
        if row == 0 {
            self.set(Action::Idle);
            if self.frame >= self.clip().ticks {
                self.frame = 0;
            }
            return;
        }
        let prior = self.travel;
        let track = self.style.movement.0.get(&row);
        let looping = old == Some(row) && matches!(row, 86..=98 | 100) && track.is_some_and(|t| prior.ends(row, t.duration));
        if old != Some(row) || looping {
            let next = match row {
                48 => Action::Advance,
                49 => Action::Retreat,
                _ => Action::Step(row),
            };
            let continuing = matches!(row, 86..=98 | 100);
            // A -1 clock in the action header keeps the same foot phase
            // when steering partway through a compatible run cycle.
            let carry = match (old, track) {
                (Some(id), Some(to)) if id != row && to.carry_phase => self.style.movement.0.get(&id).is_some_and(|from| from.duration == to.duration && !prior.ends(id, from.duration)),
                _ => false,
            };
            self.set(next);
            self.frame = 0;
            self.travel = Travel {
                lane: if lane != 0 { lane } else { prior.lane },
                phase: if carry { prior.phase } else { 0 },
                last: if carry { prior.last } else { None },
                lane_ticks: if looping { prior.lane_ticks.saturating_add(1) } else { 1 },
                speed: if continuing { prior.speed } else { ONE },
                turn: 0,
                from: if continuing { prior.turn / 2 } else { 0 },
                held: if continuing { prior.held.saturating_add(1) } else { 0 },
            };
            return;
        }
        let pace = track.map_or_else(Pace::default, |t| t.pace(distance));
        let state = &mut self.travel;
        state.held = state.held.saturating_add(1);
        state.lane_ticks = state.lane_ticks.saturating_add(1);
        // Measured easing in US Practice. A 160% start advances the
        // clock by 1.15, 1.2625 and 1.346875 on its first three ticks.
        if matches!(row,74..=79|86..=98|100) {
            state.speed += (pace.speed - state.speed) / 4;
        } else {
            state.speed = ONE;
        }
        let phase = state.phase;
        state.phase += state.clock(row);
        state.steer(row, pace.angle, self.frame);
        // Samples contain the travel of the first frame too. Starting
        // every row at sample(1)-sample(0) loses the lead foot's motion.
        let clip = self.clip();
        let pos = clip.root_at((phase / 100) as usize);
        let prev = self.travel.last.map_or(Vec3::ZERO, |last| clip.root_at(last));
        let delta = pos - prev;
        self.travel.last = Some((phase / 100) as usize);
        let (s, c) = (self.travel.turn as f32 / 100.).to_radians().sin_cos();
        let side = Vec3::new(axis.z, 0., -axis.x);
        self.position += axis * (c * delta.z - s * delta.x).clamp(-0.3, 0.3) + side * (c * delta.x + s * delta.z).clamp(-0.3, 0.3);
    }
}

impl Fight {
    /// Horizontal screen axis in arena coordinates. Keep the nearest
    /// orientation as the fighters circle. A real pass can swap sides.
    pub fn screen_right(&self) -> Vec3 {
        let current = if self.pair.is_some() {
            let yaw = self.actors[0].yaw;
            Vec3::new(yaw.sin(), 0., yaw.cos())
        } else {
            let delta = (self.actors[1].position - self.actors[0].position).with_y(0.);
            // During a launch or pass the centres can overlap. Rotating
            // the camera around that tiny separation reverses the controls.
            if delta.length_squared() < 0.5 * 0.5 {
                return self.right;
            }
            delta.normalize()
        };
        if current.dot(self.right) < 0. {
            -current
        } else {
            current
        }
    }
    pub fn facing_sign(&self) -> f32 {
        if (self.actors[1].position - self.actors[0].position).dot(self.screen_right()) < 0. {
            -1.
        } else {
            1.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kumite_sim::input::Pad;

    #[test]
    fn rates_and_input_lanes() {
        assert_eq!(rate(0x5900), Some(16_000));
        assert_eq!(rate(0x57b8), Some(12_350));
        assert_eq!(rate(0x7c00), None);
        assert_eq!(rate(0xbc00), None);
        assert_eq!(rate(0), None);
        for (key, opposite, first, short, long, stride) in [
            (6, 6, 48, 50, 61, 62),
            (4, 4, 49, 51, 67, 86),
            (8, 2, 68, 52, 74, 88),
            (9, 3, 69, 53, 75, 90),
            (7, 1, 70, 54, 76, 92),
            (2, 8, 71, 55, 77, 94),
            (3, 9, 72, 56, 78, 96),
            (1, 7, 73, 57, 79, 98),
        ] {
            assert_eq!(entry(key, 1.), first);
            assert_eq!(entry(opposite, -1.), first);
            assert_eq!((tap(first), run(first), cycle(first)), (short, long, stride));
        }
    }

    fn practice() -> Result<Fight> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        f.practice_distance(1.77)?;
        Ok(f)
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn all_eight_opening_strides() -> Result<()> {
        let mut f = practice()?;
        // Eight ticks into the run clip, relative to the first input.
        for (dir, row, phase, metres) in
            [(6, 61, 8.0, 1.019), (4, 67, 7.82, 0.448), (8, 74, 11.1414, 0.702), (2, 77, 11.1414, 0.700), (9, 75, 12.232, 0.761), (3, 78, 12.232, 0.759), (7, 76, 8.265, 0.520), (1, 79, 8.265, 0.514)]
        {
            f.reset();
            f.practice_distance(1.77)?;
            let start = f.actors[0].position;
            let pad = Pad { up: dir >= 7, down: dir <= 3, right: matches!(dir, 3 | 6 | 9), left: matches!(dir, 1 | 4 | 7), ..Default::default() };
            let lead = if matches!(dir, 4 | 6) { 12 } else { 5 };
            for _ in 0..lead + 9 {
                f.step([pad, Pad::default()]);
            }
            let a = &f.actors[0];
            assert_eq!((a.action, a.frame), (Action::Step(row), 8));
            let clock = a.travel.phase as f32 / ONE as f32;
            let path = a.position.distance(start);
            assert!((clock - phase).abs() < 0.002, "row {row}, phase {clock}");
            assert!((path - metres).abs() < 0.02, "row {row}, distance {path}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn us_practice_side_run_clock_and_distance() -> Result<()> {
        let mut f = practice()?;
        let [a, b] = &f.actors;
        assert_eq!(a.style.movement.0[&74].normal.speed, 16_000);
        assert_eq!(b.style.movement.0[&74].normal.speed, 15_150);
        assert_eq!(a.style.movement.0[&74].pace(1400).speed, 12_350);
        assert_eq!(a.style.movement.0[&74].pace(1401).speed, 16_000);
        assert_eq!(a.style.movement.0[&86].pace(2500).speed, 15_000);
        assert_eq!(a.style.movement.0[&86].pace(2501).speed, 10_500);
        let start = a.position;
        for tick in 1..=28 {
            f.step([Pad { up: true, ..Default::default() }, Pad::default()]);
            let [a, b] = &f.actors;
            let row = match tick {
                1..=5 => 68,
                6..=27 => 74,
                _ => 88,
            };
            assert_eq!(a.action, Action::Step(row));
            if tick <= 6 {
                assert_eq!(a.position, start);
            }
            // PS2 US, Shrine. Compare both the motion clock and the
            // actual world-space path, including the first root sample.
            let (phase, travel, gap) = match tick {
                7 => (1.15, 0.011, 1.772),
                10 => (5.17, 0.225, 1.782),
                14 => (11.14, 0.707, 1.824),
                18 => (17.23, 1.068, 1.862),
                27 => (30.94, 1.623, 1.940),
                _ => continue,
            };
            assert!((a.travel.phase as f32 / ONE as f32 - phase).abs() < 0.01, "tick {tick}");
            assert!((a.position.distance(start) - travel).abs() < 0.015, "tick {tick}");
            assert!((a.position.distance(b.position) - gap).abs() < 0.015, "tick {tick}");
        }
        let mut replay = f.clone();
        for tick in 0..135 {
            let keep = [Pad { up: true, ..Default::default() }, Pad::default()];
            let right = f.screen_right();
            f.step(keep);
            replay.step(keep);
            assert!(right.dot(f.screen_right()) > 0.95, "tick {tick}");
            assert_eq!(f.facing_sign(), 1.);
            assert_eq!(f.checksum(0), replay.checksum(0));
        }
        f.step([Pad::default(); 2]);
        assert_eq!(f.actors[0].action, Action::Step(103));
        Ok(())
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn tap_reversal_and_interruptions() -> Result<()> {
        let mut f = practice()?;
        let idle = Pad::default();
        let up = Pad { up: true, ..idle };
        for (pad, opening, tapped, run) in [(up, 68, 52, 74), (Pad { down: true, ..idle }, 71, 55, 77), (Pad { right: true, ..idle }, 48, 50, 61), (Pad { left: true, ..idle }, 49, 51, 67)] {
            f.reset();
            for _ in 0..4 {
                f.step([pad, idle]);
            }
            assert_eq!(f.actors[0].action.travel(), Some(opening));
            f.step([idle; 2]);
            assert_eq!(f.actors[0].action.travel(), Some(tapped));
            f.step([pad, idle]);
            assert_eq!(f.actors[0].action.travel(), Some(run));
        }
        f.reset();
        f.step([up, idle]);
        let start = f.actors[0].position;
        for _ in 0..17 {
            f.step([idle; 2]);
        }
        assert!(f.actors[0].position.distance(start) > 1.);
        f.reset();
        for _ in 0..30 {
            f.step([up, idle]);
        }
        let phase = f.actors[0].travel.phase;
        assert!(phase > 0);
        f.step([Pad { down: true, ..idle }, idle]);
        assert_eq!(f.actors[0].action, Action::Step(94));
        assert_eq!(f.actors[0].travel.phase, phase);
        let before = f.actors[0].position;
        f.step([Pad { down: true, ..idle }, idle]);
        assert!(f.actors[0].position.distance(before) < 0.1);
        for _ in 0..13 {
            f.step([Pad { right: true, ..idle }, idle]);
            assert_eq!(f.actors[0].action, Action::Step(100));
        }
        f.step([Pad { right: true, ..idle }, idle]);
        assert_eq!(f.actors[0].action, Action::Step(61));
        f.step([Pad { buttons: 8, ..idle }, idle]);
        assert_eq!(f.actors[0].action, Action::Guard);
        f.reset();
        for _ in 0..20 {
            f.step([up, idle]);
        }
        f.step([Pad { buttons: 2, ..up }, idle]);
        assert!(matches!(f.actors[0].action, Action::Strike(_)));
        assert_eq!(f.actors[0].travel.phase, 0);
        Ok(())
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn orbit_and_cross_under() -> Result<()> {
        let mut f = practice()?;
        f.actors[0].position = Vec3::ZERO;
        for i in 0..=72 {
            let (s, c) = (i as f32 * 5.).to_radians().sin_cos();
            f.actors[1].position = Vec3::new(c, 0., s);
            assert!(f.right.dot(f.screen_right()) > 0.99);
            assert_eq!(f.facing_sign(), 1.);
            f.right = f.screen_right();
        }
        for delta in [Vec3::Z * 0.2, Vec3::ZERO, -Vec3::X * 0.1, -Vec3::X] {
            f.actors[1].position = delta;
            f.right = f.screen_right();
            assert!(f.right.x > 0.99);
        }
        assert_eq!(f.facing_sign(), -1.);
        Ok(())
    }
}
