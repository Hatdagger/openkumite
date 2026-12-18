//! Compile a bounded subset of the US action table's conditional branches.
//! Only accept known comparisons with a shared failure target. Never run
//! bytecode or follow arbitrary jumps from a data pack.
use super::commands::{Input, Key, Motion};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Hash, Debug, PartialEq, Eq, Default)]
pub(super) enum Trigger {
    #[default]
    Press,
    Hold,
    Charge(u8),
    Release,
    ReleasedAll,
    Clock,
    Direction,
    DirectionChange,
}

#[derive(Clone, Copy, Hash, Debug, Default)]
pub(super) struct Link {
    pub button: u8,
    pub motion: Option<Motion>,
    pub from: usize,
    pub until: usize,
    pub switch: usize,
    pub row: usize,
    pub grab: bool,
    pub stance: bool,
    pub enter: usize,
    pub carry: bool,
    pub contact: Option<bool>,
    pub trigger: Trigger,
    pub distance: Option<(u16, u16)>,
    pub direction: u16,
}

impl Link {
    pub(super) fn matches_opening(self, input: &Input, distance: u16) -> bool {
        self.trigger == Trigger::Direction && self.direction == 0x100a && self.contact.is_none() && self.matches(0, None, input, distance)
    }
    pub fn matches(self, frame: usize, key: Option<Key>, input: &Input, distance: u16) -> bool {
        let held = input.buttons();
        let direction = input.direction;
        if !(self.from..=self.until).contains(&frame) || self.distance.is_some_and(|(a, b)| !(a..=b).contains(&distance)) {
            return false;
        }
        match self.trigger {
            Trigger::Clock => true,
            Trigger::Charge(ticks) => input.charged(self.button, ticks) && matches_dir(self.direction, direction),
            Trigger::Direction => matches_dir(self.direction, direction),
            Trigger::DirectionChange => input.direction_changed() && matches_dir(self.direction, direction),
            Trigger::Press => key.is_some_and(|k| k.buttons == self.button && self.motion.is_none_or(|m| m == k.motion) && matches_dir(self.direction, k.direction)),
            Trigger::ReleasedAll => held & self.button == 0 && matches_dir(self.direction, direction),
            Trigger::Release => held & self.button != self.button && matches_dir(self.direction, direction),
            Trigger::Hold => held & self.button == self.button && matches_dir(self.direction, direction),
        }
    }
}

fn half(bytes: &[u8], i: usize) -> usize {
    u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize
}

// A fixed simulation tick can cover a fraction of a motion frame. Build
// the conversion once, so contact, recovery, pose and link windows use the
// same clock. Past the last speed change the rate is one frame per tick.
#[derive(Default)]
pub(super) struct MotionClock {
    hundredths: Vec<usize>,
}

impl MotionClock {
    pub(super) fn read(code: &[u8]) -> Self {
        Self::decode(code).unwrap_or_default()
    }

    fn decode(code: &[u8]) -> Option<Self> {
        // Only the contiguous, single-frame 0x18 commands starting at
        // motion entry. Each condition must jump over exactly its own call.
        let mut ops = code.windows(21).enumerate().filter(|(_, w)| w[..3] == [0x8b, 0, 8] && w[6..10] == [0xa5, 1, 2, 0x28] && w[12..16] == [0x8b, 0, 0x18, 0x89] && w[18..] == [0x25, 3, 2]);
        let (first, entry) = ops.next()?;
        let mut phase = 0;
        let mut percent = 100;
        let mut hundredths = vec![0];
        for (i, (offset, w)) in std::iter::once((first, entry)).chain(ops).enumerate() {
            if offset != first + 21 * i || half(w, 10) != offset + 21 {
                return None;
            }
            let frame = match (i, w[3], half(w, 4)) {
                (0, 0x8b, 0x7400) => 0,
                (1.., 0x89, n @ 1..=300) if n * 100 > phase => n,
                _ => return None,
            };
            while phase < frame * 100 {
                phase += percent;
                hundredths.push(phase);
            }
            // The operand is a binary16 percentage. Accept exact whole
            // percentages only, keeping the simulation integer on all hosts.
            let bits = half(w, 16);
            let exponent = bits >> 10;
            if !(18..=22).contains(&exponent) {
                return None;
            }
            let mantissa = 1024 + (bits & 1023);
            let unit = 1 << (25 - exponent);
            percent = mantissa / unit;
            if !mantissa.is_multiple_of(unit) || !(10..=200).contains(&percent) {
                return None;
            }
        }
        (percent == 100 && phase > 0).then_some(Self { hundredths })
    }

    pub fn elapsed(&self, frame: usize) -> usize {
        let Some(&last) = self.hundredths.last() else { return frame };
        if frame > last / 100 {
            return self.hundredths.len() - 1 + (frame - last / 100);
        }
        self.hundredths.partition_point(|&v| v < frame * 100)
    }

    pub fn position(&self, tick: usize) -> usize {
        match self.hundredths.last() {
            None => tick * 100,
            Some(&last) if tick >= self.hundredths.len() => last + (tick + 1 - self.hundredths.len()) * 100,
            Some(_) => self.hundredths[tick],
        }
    }
}

// A bounded 0x3a flag pair marks the circling part of a step.
pub(super) fn orbit(code: &[u8]) -> Option<RangeInclusive<usize>> {
    for (offset, w) in code.windows(30).enumerate() {
        if matches!(w, [0x8b, 0, 8, 0x89, _, _, 0x89, _, _, 0xa5, 1, 3, 0x28, _, _, 0x8b, 0, 0x3a, 0x25, 9, 1, 0x2a, _, _, 0x8b, 0, 0x3a, 0x25, 10, 1])
            && half(w, 13) == offset + 24
            && half(w, 22) == offset + 30
            && half(w, 4) <= half(w, 7)
            && half(w, 7) <= 300
        {
            return Some(half(w, 4)..=half(w, 7));
        }
    }
    None
}

// Timed 0x1d pose turn. Other argument layouts may address different
// transforms. Only the two-tick, actor-local form has been checked.
pub(super) struct PoseTurn {
    start: usize,
    angle: f32,
}
impl PoseTurn {
    pub(super) fn read(code: &[u8]) -> Option<Self> {
        let w = code.windows(27).find(|w| w[..4] == [0x8b, 0, 8, 0x89] && w[6..10] == [0xa5, 1, 2, 0x28] && w[12..16] == [0x8b, 0, 0x1d, 0x89] && w[18..] == [0x8b, 0, 2, 0x8b, 0, 1, 0x25, 3, 4])?;
        let signed = i16::from_be_bytes([w[16], w[17]]);
        Some(Self { start: half(w, 4), angle: f32::from(signed).to_radians() })
    }
    pub(super) fn yaw(&self, tick: usize) -> f32 {
        if tick < self.start {
            0.
        } else if tick == self.start {
            self.angle * 0.5
        } else {
            self.angle
        }
    }
}

fn bounds(a: usize, b: usize) -> RangeInclusive<usize> {
    (if a == 0x7fff { 0 } else { a })..=(if b == 0x7fff { u16::MAX as usize } else { b })
}

pub(super) fn matches_dir(test: u16, d: u8) -> bool {
    match test {
        0 => true,
        0x1000 => d == 5,
        0x1001 => d == 7,
        0x1002 => d == 4,
        0x1003 => d == 1,
        0x1004 => d == 8,
        0x1006 => d == 2,
        0x1007 => d == 9,
        0x1008 => d == 6,
        0x1009 => d == 3,
        // Maxi’s Serpent’s Pleasure branches on any non-neutral
        // direction. The command list shows Down as one example.
        0x100a => matches!(d, 1..=4 | 6..=9),
        0x3004 => matches!(d, 1 | 4 | 7),
        0x3008 => matches!(d, 3 | 6 | 9),
        0x3001 => d >= 7,
        0x3002 => d <= 3,
        0x4004 => d <= 3,
        // Complement of the lower three directions in a follow-up.
        0xc004 => (4..=9).contains(&d),
        0x2002 => d == 2,
        0x2008 => d == 8,
        0x4008 => d >= 7,
        _ => false,
    }
}

fn transition(mut a: &[u8], l: &mut Link) -> Option<()> {
    // Certain rows clear the key buffer or set stance flags before branching.
    while let [0x8b, 0, 6, 0x25, 3, 1, tail @ ..] | [0x89, _, _, 0x19, _, _, tail @ ..] | [0x8b, 0, 0xb, 0x89, _, _, 0x25, 3, 2, tail @ ..] = a {
        a = tail;
    }
    // A stance exit may set its local state, clear the orbit flag
    // and consume the input before jumping into the attack.
    if let [0x8b, 0, 4, 0x89, _, _, 0x25, 12, 2, 0x8b, 0, 0x3a, 0x25, 10, 1, 0x8b, 0, 6, 0x25, 3, 1, rest @ ..] = a {
        a = rest;
    }
    match a {
        [0x8b, _, _, 0x25, 7, 1, 8, ..] => {}
        [0x8b, _, _, 0x89, _, _, 0x25, 7, 2, ..] if l.trigger == Trigger::DirectionChange => l.enter = half(a, 4),
        // A single clock test can jump directly into another clip at a
        // fixed frame (the default continuation of Xianghua's 1kA,A).
        [0x8b, _, _, 0x89, _, _, 0x25, 7, 2, 8] if l.trigger == Trigger::Clock && l.from == l.until => {
            l.enter = half(a, 4);
            l.switch = l.from;
        }
        [0x8b, _, _, 0x8b, 0x78 | 0x7a, 0, 0x25, 7, 2, ..] => l.carry = true,
        [0x8b, _, _, 0x89, _, _, 0x89, _, _, 0x25, 7, 3, ..] => {
            l.enter = half(a, 4);
            l.switch = half(a, 7);
        }
        [0x8b, _, _, 0x8b, 0x78, 0, 0x89, _, _, 0x25, 7, 3, ..] => {
            l.carry = true;
            l.switch = half(a, 7);
        }
        _ => return None,
    }
    l.row = half(a, 1);
    Some(())
}

struct Branch {
    link: Link,
    motion: Option<Motion>,
    timed: bool,
    terms: u8,
}

fn parse(code: &[u8], mut at: usize, preparation: bool) -> Option<Branch> {
    let mut l = Link { until: usize::MAX, trigger: Trigger::Clock, ..Default::default() };
    let mut motion = None;
    let mut timed = false;
    for terms in 1..=5 {
        let tail = code.get(at..)?;
        let [0x8b, 0, op, 0x89 | 0x8b, _, _, ..] = tail else { return None };
        let a = half(tail, 4);
        let (b, size) = match tail {
            [_, _, _, _, _, _, 0xa5, 1, 2, ..] => (None, 9),
            [_, _, _, _, _, _, 0x89 | 0x8b, _, _, 0xa5, 1, 3, ..] => (Some(half(tail, 7)), 12),
            _ => return None,
        };
        let invert = tail.get(size) == Some(&0x96);
        let jump = tail.get(size + usize::from(invert)..)?;
        if !matches!(jump, [0x28, _, _, ..]) {
            return None;
        }
        let target = half(jump, 1);
        at += size + usize::from(invert) + 3;
        if target <= at || target > code.len() {
            return None;
        }
        match (*op, invert) {
            (5 | 6, _) if l.button == 0 && b.is_none() => {
                let button = match a {
                    1 | 2 | 4 | 8 => a,
                    0x300 | 0x500 | 0x600 | 0x700 | 0x900 | 0xa00 | 0xc00 => a >> 8,
                    _ => return None,
                };
                l.button = button as u8;
                l.trigger = match (*op, invert) {
                    (6, false) => Trigger::Press,
                    (5, false) if a > 255 => Trigger::Press,
                    (5, false) => Trigger::Hold,
                    (5, true) => Trigger::Release,
                    _ => return None,
                };
            }
            // K without A can test either held buttons or press edges.
            // The exact chord already excludes A in both cases.
            (5 | 6, true) if l.trigger == Trigger::Press && b.is_none() && matches!(a, 1 | 2 | 4) && a & usize::from(l.button) == 0 => {}
            // A released AND B released differs from releasing either
            // half of a chord. Xianghua's second A+B window uses this.
            (5, true) if b.is_none() && matches!(a, 1 | 2 | 4 | 8) && matches!(l.trigger, Trigger::Release | Trigger::ReleasedAll) => {
                l.button |= a as u8;
                l.trigger = Trigger::ReleasedAll;
            }
            // A duration test counts continuous pad input, independently of
            // the surrounding action clock. Chords store the mask in the high byte.
            (0x20, false) if l.button == 0 && tail[3] == 0x8b && tail[6] == 0x89 => {
                l.button = match a {
                    1 | 2 | 4 | 8 => a as u8,
                    0x300 | 0x500 | 0x600 => (a >> 8) as u8,
                    _ => return None,
                };
                let ticks = u8::try_from(b?).ok().filter(|&n| n > 0)?;
                l.trigger = Trigger::Charge(ticks);
            }
            (8, false) if !timed => {
                // 0x7400 is the start of this motion, including frame zero.
                let a = if a == 0x7400 && tail[3] == 0x8b && tail[6] == 0x89 { 0 } else { a };
                let r = bounds(a, b.unwrap_or(a));
                l.from = *r.start();
                l.until = (*r.end()).min(300);
                if l.from > l.until {
                    return None;
                }
                timed = true;
            }
            // Apply the extra state guard only on the verified stance routes.
            (0xb, true) if a == 10 && (motion.is_some() || (preparation && timed) || (timed && l.direction == 0x1008 && l.until == 300)) => {}
            (0xc, false) if a == 10 && b.is_none() && motion.is_some() => {}
            // The lateral selector uses the opposite vertical masks from 0x24.
            // Holding a direction before entering Preparation does not retrigger.
            (0x25, false) if preparation && l.trigger == Trigger::Clock && b.is_none() && l.direction == 0 => {
                l.direction = match a {
                    0x3002 => 0x3001,
                    0x3001 => 0x3002,
                    _ => return None,
                };
                l.trigger = Trigger::DirectionChange;
            }
            (0x14, false) if l.distance.is_none() => {
                let r = bounds(a, b?);
                l.distance = Some((*r.start() as u16, *r.end() as u16));
            }
            (0x24, true) if a == 0x4004 && l.direction == 0 && b.is_none() => l.direction = 0xc004,
            (0xb, false) if a == 0x22 && b.is_none() && timed && l.contact.is_none() => l.contact = Some(true),
            // A button edge followed by an exact directional test (e.g. 3B,6B).
            (2, false) if matches!(l.trigger, Trigger::Press | Trigger::Clock) && l.direction == 0 && b.is_none() && tail[3] == 0x8b && matches!(a, 0x1000..=0x1004 | 0x1006..=0x1009) => {
                l.direction = a as u16
            }
            (0, false) if terms == 1 && a == 0x2002 && b.is_none() => l.direction = a as u16,
            (1, false) if terms == 1 && matches!(a, 0x4004 | 0x4008) && b.is_none() => l.direction = a as u16,
            (3, false) if b.is_none() && l.trigger == Trigger::Clock => {
                l.direction = match (l.direction, a) {
                    (0, 0x3001..=0x3002 | 0x3004 | 0x3008) => a as u16,
                    (0x4004, 0x3004) => 0x1003,
                    (0x4004, 0x3008) => 0x1009,
                    (0x4008, 0x3004) => 0x1001,
                    (0x4008, 0x3008) => 0x1007,
                    _ => return None,
                };
            }
            (0x24, false) if l.direction == 0 => {
                l.direction = match (a, b) {
                    (_, None) => a as u16,
                    (0x4004, Some(0x3004)) => 0x1003,
                    (0x4004, Some(0x3008)) => 0x1009,
                    (0x4008, Some(0x3004)) => 0x1001,
                    (0x4008, Some(0x3008)) => 0x1007,
                    _ => return None,
                };
            }
            (0x2b | 0x2c, false) if motion.is_none() && b.is_none() => {
                motion = Some(match a {
                    0x37 | 0x4c => Motion::QuarterForward,
                    0x39 | 0x4d => Motion::QuarterBack,
                    0x53 => {
                        l.direction = 0x1008;
                        Motion::Running
                    }
                    0x54 => {
                        l.direction = 0x1002;
                        Motion::Running
                    }
                    _ => return None,
                });
            }
            _ => return None,
        }
        // An AND block emits true, skips the false literal and tests the
        // combined result. The following comparison can form a second AND.
        if at < target && code.get(at..at + 3) == Some(&[0x89, 0, 1]) {
            let fold = code.get(at..at + 12)?;
            if fold[3] != 0x2a || half(fold, 4) != target + 3 || fold[6..10] != [0x89, 0, 0, 0x28] || target != at + 6 {
                return None;
            }
            let stop = half(fold, 10);
            at += 12;
            let action = code.get(at..stop)?;
            if transition(action, &mut l).is_some() {
                return Some(Branch { link: l, motion, timed, terms });
            }
            // A button and its clock window can be followed by a
            // direction check. Accept it only with the same exit.
            if matches!(action, [0x8b, 0, 5, 0x8b, 0, 1 | 2 | 4, 0xa5, 1, 2, 0x96, 0x28, _, _, ..]) {
                if half(action, 11) != stop {
                    return None;
                }
            } else if matches!(action, [0x8b, 0, 2 | 5 | 6 | 0x24, 0x8b, _, _, 0xa5, 1, 2, 0x28, _, _, ..]) {
                if half(action, 10) != stop {
                    return None;
                }
            } else if !matches!(action, [0x8b, 0, 0x14 | 0x20 | 0xb | 8, ..]) {
                return None;
            }
        } else if transition(code.get(at..target)?, &mut l).is_some() {
            return Some(Branch { link: l, motion, timed, terms });
        } else {
            // A comparison is a conjunction only when both failures lead
            // to the same label. A nested conditional has a different label.
            let second = code.get(at..target)?;
            let end = if second.get(6) == Some(&0xa5) { 9 } else { 12 };
            let j = end + usize::from(second.get(end) == Some(&0x96));
            if second.get(j) != Some(&0x28) || second.len() < j + 3 || half(second, j + 1) != target {
                return None;
            }
        }
    }
    None
}

fn branches(code: &[u8], preparation: bool) -> impl Iterator<Item = Branch> + '_ {
    code.windows(3).enumerate().filter_map(move |(i, w)| {
        if w[..2] != [0x8b, 0] || !matches!(w[2], 0..=3 | 5 | 6 | 8 | 0x14 | 0x20 | 0x24 | 0x25 | 0x2b | 0x2c) {
            return None;
        }
        // The true arm of a motion test can start with a button
        // selector and end with a jump past a default stance. Don't
        // promote that button to a standing command (e.g. 214A+B).
        if i >= 12
            && code[i - 12..i - 9] == [0x8b, 0, 0x2c]
            && code[i - 6..i - 2] == [0xa5, 1, 2, 0x28]
            && matches!(half(code, i - 8), 0x4c | 0x4d)
            && let Some(arm) = code.get(i..half(code, i - 2))
            && arm.windows(4).any(|w| w[..2] == [8, 0x2a])
        {
            return None;
        }
        let b = parse(code, i, preparation)?;
        // Reject a suffix of an AND (e.g. don't turn 6+A+B into A+B).
        if i >= 3 && code[i - 3] == 0x28 {
            let j = half(code, i - 2);
            if code[i..].windows(3).take(14).any(|x| x[0] == 0x28 && half(x, 1) == j) {
                return None;
            }
        }
        Some(b)
    })
}

fn run_direction(op: u8, value: usize) -> Option<u8> {
    Some(match (op, value) {
        (0x2b, 5) | (0x2c, 0x1b) => 9,
        (0x2b, 2) | (0x2c, 0x18) => 3,
        (0x2b, 7) | (0x2c, 0x19) => 7,
        (0x2b, 4) | (0x2c, 0x16) => 1,
        (0x2c, 6 | 0x1a) => 8,
        (0x2c, 3 | 0x17) => 2,
        (0x2c, 1 | 0x54) => 4,
        (0x2c, 0 | 0x53) => 6,
        _ => return None,
    })
}

fn nested(code: &[u8], mut pos: usize, end: usize, dir: u8, depth: usize, motion: Motion) -> Option<usize> {
    if depth > 2 {
        return None;
    }
    for _ in 0..10 {
        let block = code.get(pos..end)?;
        match block {
            // A pair of masks in the same AND can narrow the input
            // to a diagonal, followed by further choices on failure.
            [0x8b, 0, 0x24, 0x8b, _, _, 0xa5, 1, 2, 0x28, _, _, 0x8b, 0, 0x24, 0x8b, _, _, 0xa5, 1, 2, 0x28, _, _, 0x89, 0, 1, 0x2a, _, _, 0x89, 0, 0, 0x28, _, _, 0x8b, _, _, 0x25, 7, 1, 8, ..]
                if half(block, 10) == pos + 30 && half(block, 22) == pos + 30 && half(block, 28) == pos + 33 && half(block, 34) == pos + 43 =>
            {
                if matches_dir(half(block, 4) as u16, dir) && matches_dir(half(block, 16) as u16, dir) {
                    return Some(half(block, 37));
                }
                pos += 43;
            }
            [0x8b, 0, op @ (1 | 0x24 | 2 | 3 | 0x2b | 0x2c), 0x8b, _, _, 0xa5, 1, 2, 0x28, _, _, ..] => {
                let stop = half(block, 10);
                if stop <= pos + 12 || stop > end {
                    return None;
                }
                let value = half(block, 4);
                // 8-way run chords have a separate set of motion tests.
                // The same block also appears in the standing program.
                let matches = match op {
                    1 | 2 | 3 | 0x24 => matches_dir(value as u16, dir),
                    _ if motion == Motion::Running => run_direction(*op, value)? == dir,
                    _ => return None,
                };
                if matches {
                    return nested(code, pos + 12, stop, dir, depth + 1, motion);
                }
                pos = stop;
            }
            [0x8b, _, _, 0x25, 7, 1, 8, ..] => return Some(half(block, 1)),
            _ => return None,
        }
    }
    None
}

// Facing the opponent, the helper dispatches A+B after the rear
// section, then B+K. Each ordered directional arm ends with a return.
pub(super) fn front_chords(standing: &[u8], helper: &[u8]) -> Vec<(Key, usize)> {
    let mut out = Vec::new();
    for (at, w) in helper.windows(12).enumerate() {
        if !matches!(w, [0x8b, 0, 6, 0x8b, 3 | 6, 0, 0xa5, 1, 2, 0x28, _, _]) {
            continue;
        }
        let Some(branch) = helper.get(at + 12..half(w, 10)) else { continue };
        let Some(p) = branch.windows(9).rposition(|x| x == [0x8b, 0, 0x13, 0x89, 0xff, 0xa6, 0x89, 0, 90] || x == [0x8b, 0, 0x42, 0x89, 0xff, 0xa6, 0x89, 0, 90]) else { continue };
        let Some(mut tail) = branch.get(p + 15..) else { continue };
        if tail.starts_with(&[0x89, 0, 1, 0x2a]) && tail.len() >= 12 {
            tail = &tail[12..];
        }
        let start = at + 12 + branch.len() - tail.len();
        for direction in 1..=9 {
            let row = nested(helper, start, half(w, 10), direction, 0, Motion::Standing).or_else(|| {
                if let [.., 0x2a, _, _, 0x8b, hi, lo, 0x25, 7, 1, 8] = tail
                    && matches!(direction, 4..=6)
                {
                    return Some(u16::from_be_bytes([*hi, *lo]) as usize);
                }
                None
            });
            if let Some(row) = row {
                out.push((Key { motion: Motion::Standing, direction, buttons: w[4] }, row));
            }
        }
    }
    // The low A+K pair is tested before this helper, front after rear.
    for w in standing.windows(46) {
        if matches!(
            w,
            [
                0x8b,
                0,
                0x24,
                0x8b,
                0x40,
                4,
                0xa5,
                1,
                2,
                0x28,
                _,
                _,
                0x8b,
                0,
                0x13,
                0x89,
                0xff,
                0xa6,
                0x89,
                0,
                90,
                0xa5,
                1,
                3,
                0x28,
                _,
                _,
                0x89,
                0,
                1,
                0x2a,
                _,
                _,
                0x89,
                0,
                0,
                0x28,
                _,
                _,
                0x8b,
                _,
                _,
                0x25,
                7,
                1,
                8
            ]
        ) {
            for direction in 1..=3 {
                out.push((Key { motion: Motion::Standing, direction, buttons: 5 }, half(w, 40)));
            }
        }
    }
    out
}

pub(super) fn selectors(code: &[u8], motion: Motion) -> Vec<(Key, usize)> {
    let mut out = Vec::new();
    // Some selectors test a chord once and then dispatch on direction
    // inside its true block. Read each nested block up to its own end
    // label, including the final unconditional neutral choice.
    for (at, w) in code.windows(12).enumerate() {
        let [0x8b, 0, 6, 0x8b, buttons @ (3 | 5 | 6), 0, 0xa5, 1, 2, 0x28, _, _] = w else { continue };
        let end = half(w, 10);
        let mut start = at + 12;
        if matches!(code.get(start..end), Some([0x8b, 0, 0xb, 0x89, _, _, 0x25, 3, 2, ..])) {
            start += 9;
        }
        let Some(block) = code.get(start..end) else { continue };
        if !matches!(block, [0x8b, 0, 1 | 0x24 | 2 | 3 | 0x2b | 0x2c, ..]) {
            continue;
        }
        for direction in 1..=9 {
            let key = Key { motion, direction, buttons: *buttons };
            if (motion == Motion::Running && direction == 5) || out.iter().any(|&(k, _)| k == key) {
                continue;
            }
            if let Some(row) = nested(code, start, end, direction, 0, motion) {
                out.push((key, row));
            }
        }
    }
    // The quarter circle may have a throw arm followed by a
    // default movement. Both arm exits must agree on its end.
    for (pos, w) in code.windows(22).enumerate() {
        if !matches!(w, [0x8b, 0, 0x2c, 0x8b, 0, 0x4c | 0x4d, 0xa5, 1, 2, 0x28, _, _, ..]) {
            continue;
        }
        let end = half(w, 10);
        if end <= pos + 22 {
            continue;
        }
        if let Some([8, 0x2a, hi, lo, 0x8b, _, _, 0x25, 7, 1, 8]) = code.get(end - 11..end)
            && u16::from_be_bytes([*hi, *lo]) as usize == end
        {
            let (motion, direction) = if w[5] == 0x4c { (Motion::QuarterForward, 6) } else { (Motion::QuarterBack, 4) };
            out.push((Key { motion, direction, buttons: 0 }, half(code, end - 6)));
        }
    }
    for b in branches(code, false) {
        let l = b.link;
        let mode = b.motion.unwrap_or(motion);
        if !b.timed
            && l.trigger == Trigger::Clock
            && l.distance.is_none()
            && let Some(arc @ (Motion::QuarterForward | Motion::QuarterBack)) = b.motion
        {
            let direction = if arc == Motion::QuarterForward { 6 } else { 4 };
            if matches_dir(l.direction, direction) {
                out.push((Key { motion: arc, direction, buttons: 0 }, l.row));
            }
            continue;
        }
        if b.timed || l.trigger != Trigger::Press || l.distance.is_some() || (l.button.count_ones() < 2 && !matches!(mode, Motion::QuarterForward | Motion::QuarterBack)) {
            continue;
        }
        for direction in 1..=9 {
            if !matches_dir(l.direction, direction) || (matches!(mode, Motion::QuarterForward | Motion::QuarterBack) && direction != if mode == Motion::QuarterForward { 6 } else { 4 }) {
                continue;
            }
            if l.direction == 0 && !matches!(mode, Motion::QuarterForward | Motion::QuarterBack) && direction != 5 {
                continue;
            }
            if mode == Motion::Running && direction == 5 {
                continue;
            }
            let key = Key { motion: mode, direction, buttons: l.button };
            if !out.iter().any(|&(k, _)| k == key) {
                out.push((key, l.row));
            }
        }
    }
    out
}

pub(super) fn links(code: &[u8], stance: bool) -> impl Iterator<Item = Link> + '_ {
    action_links(code, stance, false)
}

// A single outer clock check can enclose a list of independent input
// tests (e.g. Voldo A,A / A,B / A,K). Every child must end inside the
// parent and contain just a transition and return. Do not treat an inner
// test as an unconditional command if its parent is unknown.
fn timed_choices(code: &[u8]) -> Vec<Link> {
    let mut choices = Vec::new();
    for (pos, w) in code.windows(15).enumerate() {
        if !matches!(w, [0x8b, 0, 8, 0x89, _, _, 0x89, _, _, 0xa5, 1, 3, 0x28, _, _]) {
            continue;
        }
        let (from, until, end) = (half(w, 4), half(w, 7), half(w, 13));
        if from > until || until > 300 || end.saturating_sub(pos + 15) > 8 * 25 {
            continue;
        }
        let mut at = pos + 15;
        let saved = choices.len();
        while let Some([0x8b, 0, 6, 0x8b, 0, button @ (1 | 2 | 4 | 8), 0xa5, 1, 2, 0x28, _, _, ..]) = code.get(at..end) {
            let next = half(code, at + 10);
            let Some(body) = code.get(at + 12..next).filter(|_| next <= end) else { break };
            let mut l = Link { from, until, button: *button, ..Default::default() };
            if !matches!(body, [0x8b, _, _, 0x25, 7, 1, 8] | [0x8b, _, _, 0x8b, 0x78 | 0x7a, 0, 0x25, 7, 2, 8] | [0x8b, _, _, 0x89, _, _, 0x89, _, _, 0x25, 7, 3, 8])
                || transition(body, &mut l).is_none()
                || l.enter > 300
                || l.switch > 300
            {
                break;
            }
            choices.push(l);
            at = next;
        }
        if at != end || choices.len() < saved + 2 {
            choices.truncate(saved);
        }
    }
    choices
}

// An action can replace a pending automatic transition on contact
// (0 and 1) or on a miss (2). Check that the two contact paths agree.
fn automatic(code: &[u8]) -> Vec<Link> {
    let mut out = Vec::new();
    for (pos, w) in code.windows(15).enumerate() {
        if !matches!(w, [0x8b, 0, 8, 0x89, _, _, 0x89, _, _, 0xa5, 1, 3, 0x28, _, _]) {
            continue;
        }
        // A button test sharing this clock test's failure label
        // belongs to the same condition. Never promote it to automatic.
        if pos >= 3 && code[pos - 3] == 0x28 && half(code, pos - 2) == half(w, 13) {
            continue;
        }
        let (from, until) = (half(w, 4), half(w, 7));
        let Some(body) = code.get(pos + 15..half(w, 13)) else { continue };
        let [0x8b, _, _, 0x89, _, _, 0x89, _, _, 0x25, 7, 3, tail @ ..] = body else { continue };
        let switch = half(body, 7);
        let enter = half(body, 4);
        if switch == 0 || switch > 300 || enter > 300 || from > until || !(until..=until + 1).contains(&switch) || from == switch || (enter != switch && tail != [8]) {
            continue;
        }
        // Defer until the actual change of motion. An earlier cancel can
        // still win, and a hit on the last active tick can change the row.
        let link = Link { from: switch, until: switch, switch, enter, row: half(body, 1), trigger: Trigger::Clock, ..Default::default() };
        match tail {
            [8] => out.push(link),
            [0x8b, 0, 2, 0x8b, _, _, 0x25, 0x21, 2, 8] => {
                out.push(Link { contact: Some(false), row: half(tail, 4), ..link });
                out.push(Link { contact: Some(true), ..link });
            }
            [0x8b, 0, 1, 0x8b, _, _, 0x25, 0x21, 2, 0x8b, 0, 0, 0x8b, _, _, 0x25, 0x21, 2, 8] if half(tail, 4) == half(tail, 13) => {
                out.push(Link { contact: Some(true), row: half(tail, 4), ..link });
                out.push(Link { contact: Some(false), ..link });
            }
            _ => {}
        }
    }
    out
}

// A stance can group two lateral movement choices under one clock
// and posture check. The two directions within a choice form an OR.
// Read only complete blocks with matching success and failure labels.
fn lateral_steps(code: &[u8]) -> Vec<Link> {
    let mut out = vec![];
    for (pos, w) in code.windows(138).enumerate() {
        if !matches!(w, [0x8b, 0, 8, 0x89, _, _, 0x8b, 0x7f, 0xff, 0xa5, 1, 3, 0x28, _, _, 0x8b, 0, 11, 0x8b, 0, 10, 0xa5, 1, 2, 0x96, 0x28, _, _, 0x89, 0, 1, 0x2a, _, _, 0x89, 0, 0, 0x28, _, _, ..])
            || half(w, 13) != pos + 34
            || half(w, 26) != pos + 34
            || half(w, 32) != pos + 37
            || half(w, 38) != pos + 138
            || half(w, 4) > 300
        {
            continue;
        }
        for start in [40, 89] {
            let arm = &w[start..start + 49];
            if !matches!(
                arm,
                [
                    0x8b,
                    0,
                    0x24,
                    0x8b,
                    _,
                    _,
                    0xa5,
                    1,
                    2,
                    0x29,
                    _,
                    _,
                    0x8b,
                    0,
                    0x24,
                    0x8b,
                    _,
                    _,
                    0xa5,
                    1,
                    2,
                    0x28,
                    _,
                    _,
                    0x89,
                    0,
                    1,
                    0x2a,
                    _,
                    _,
                    0x89,
                    0,
                    0,
                    0x28,
                    _,
                    _,
                    0x8b,
                    _,
                    _,
                    0x89,
                    _,
                    _,
                    0x89,
                    _,
                    _,
                    0x25,
                    7,
                    3,
                    8
                ]
            ) {
                continue;
            }
            let base = pos + start;
            if half(arm, 10) != base + 24 || half(arm, 22) != base + 30 || half(arm, 28) != base + 33 || half(arm, 34) != base + 49 {
                continue;
            }
            for offset in [4, 16] {
                let mut l = Link { direction: half(arm, offset) as u16, trigger: Trigger::Direction, from: half(w, 4), until: 300, ..Default::default() };
                if transition(&arm[36..], &mut l).is_some() && l.enter <= 300 && l.switch <= 300 {
                    out.push(l);
                }
            }
        }
    }
    out
}
pub(super) fn action_links(code: &[u8], stance: bool, preparation: bool) -> impl Iterator<Item = Link> + '_ {
    branches(code, preparation)
        .filter_map(move |b| {
            let mut l = b.link;
            if (l.button > 8 && !stance) || l.enter > 300 || l.switch > 300 {
                return None;
            }
            // The motion can begin the dash one tick before the chord.
            // Kilik still needs the quarter circle for the throw.
            if let Some(motion) = b.motion {
                if !stance || !b.timed || !matches!(l.button, 9 | 10) || l.trigger != Trigger::Press || motion != Motion::QuarterForward {
                    return None;
                }
                l.motion = Some(motion);
            }
            match l.trigger {
                Trigger::DirectionChange if preparation && b.timed => Some(l),
                Trigger::Clock if (b.timed || (preparation && l.carry)) && l.direction != 0 => {
                    l.trigger = Trigger::Direction;
                    Some(l)
                }
                Trigger::Press if b.timed || (stance && (b.terms == 1 || l.direction != 0 || l.switch != 0)) => Some(l),
                Trigger::Hold | Trigger::Charge(_) | Trigger::Release | Trigger::ReleasedAll if b.timed => Some(l),
                // A fixed switch frame can start a fresh attack at zero, or
                // continue on the next part of the same animation.
                Trigger::Clock if b.timed && l.contact == Some(true) && (l.until..=l.until + 1).contains(&l.switch) => Some(l),
                Trigger::Clock if b.timed && (l.carry || (l.switch > 0 && l.from == l.switch && (l.from == l.until || l.enter == l.switch))) => Some(l),
                _ => None,
            }
        })
        .chain(timed_choices(code))
        .chain(automatic(code))
        .chain(if stance { lateral_steps(code) } else { Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pose_turn_reads_signed_degrees_at_the_scripted_tick() {
        let mut code = [0x8b, 0, 8, 0x89, 0, 17, 0xa5, 1, 2, 0x28, 0, 0, 0x8b, 0, 0x1d, 0x89, 0xff, 0xec, 0x8b, 0, 2, 0x8b, 0, 1, 0x25, 3, 4];
        let t = PoseTurn::read(&code).unwrap();
        assert_eq!(t.yaw(16), 0.);
        assert_eq!(t.yaw(17), (-10_f32).to_radians());
        assert_eq!(t.yaw(18), (-20_f32).to_radians());
        assert_eq!(t.yaw(42), t.yaw(18));
        assert!(PoseTurn::read(&code[..26]).is_none());
        code[20] = 3;
        assert!(PoseTurn::read(&code).is_none());
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn raphael_preparation_responds_to_the_stick_after_entry() -> anyhow::Result<()> {
        use super::super::Fight;
        use kumite_sim::input::Pad;
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [13, 2], 20)?;
        f.training = true;
        for (delay, direction, button, expected) in [
            (34, 5, 1, &[195, 388, 184][..]),
            (34, 6, 1, &[195, 388, 399]),
            (34, 5, 2, &[195, 388, 361]),
            (34, 5, 4, &[195, 388, 378]),
            (34, 4, 0, &[195, 388, 396]),
            (34, 8, 0, &[195, 388, 180, 189]),
            (34, 2, 0, &[195, 388, 181, 190]),
            // A stick already held before entering the stance is not a new sidestep.
            (22, 8, 0, &[195, 388]),
            (22, 2, 0, &[195, 388]),
        ] {
            f.reset();
            f.practice_distance(0.9882)?;
            let mut seen = Vec::new();
            for tick in 0..145 {
                let mut p = Pad::default();
                if tick < delay {
                    p.right = true;
                    p.buttons = 2;
                } else if button == 0 && tick < delay + 20 {
                    p.left = direction == 4;
                    p.up = direction == 8;
                    p.down = direction == 2;
                    p.buttons = 2;
                } else if (delay + 3..delay + 8).contains(&tick) {
                    p.buttons = button;
                    p.right = direction == 6;
                }
                f.step([p, Pad::default()]);
                if let Some(row) = f.actors[0].motion_rows()[0]
                    && seen.last() != Some(&row)
                {
                    seen.push(row);
                }
            }
            assert_eq!(seen, expected, "delay {delay}, direction {direction}, button {button}");
        }
        Ok(())
    }

    #[test]
    fn charged_chords_require_uninterrupted_overlap() {
        let mut input = Input::default();
        let link = Link { from: 1, until: 8, button: 3, trigger: Trigger::Charge(3), ..Default::default() };
        for (tick, (held, expected)) in [(1, false), (3, false), (3, false), (2, false), (3, false), (3, false), (3, true), (7, true)].into_iter().enumerate() {
            let key = input.read(kumite_sim::input::Pad { buttons: held, ..Default::default() }, 1.);
            assert_eq!(link.matches(tick + 1, key, &input, 0), expected);
        }
    }

    fn pad(buttons: u8, direction: u8) -> Input {
        let mut input = Input::default();
        input.read(kumite_sim::input::Pad { buttons, ..Default::default() }, 1.);
        input.direction = direction;
        input
    }

    #[test]
    fn any_direction_cancel_excludes_neutral_and_respects_the_window() {
        let link = Link { direction: 0x100a, trigger: Trigger::Direction, until: 19, switch: 19, ..Default::default() };
        for direction in 1..=9 {
            let input = pad(0, direction);
            assert_eq!(link.matches(19, None, &input, 0), direction != 5);
            assert!(!link.matches(20, None, &input, 0));
        }
        assert!(!matches_dir(0x100a, 0));
        assert!(!matches_dir(0x100a, 10));
    }

    #[test]
    fn directed_charge_checks_the_current_stick_even_without_a_new_press() {
        let mut link = Link { from: 4, until: 10, direction: 0x1008, button: 2, trigger: Trigger::Hold, ..Default::default() };
        assert!(!link.matches(2, None, &pad(2, 6), 0));
        assert!(link.matches(6, None, &pad(2, 6), 0));
        assert!(!link.matches(6, None, &pad(2, 4), 0));
        link.trigger = Trigger::Release;
        assert!(link.matches(10, None, &pad(0, 6), 0));
        assert!(!link.matches(10, None, &pad(0, 4), 0));
    }
    #[test]
    fn nested_direction_only_selects_inside_the_chord() {
        let mut code = [0x8b, 0, 6, 0x8b, 6, 0, 0xa5, 1, 2, 0x28, 0, 38, 0x8b, 0, 0x24, 0x8b, 0x10, 8, 0xa5, 1, 2, 0x28, 0, 31, 0x8b, 0, 45, 0x25, 7, 1, 8, 0x8b, 0, 38, 0x25, 7, 1, 8];
        let choices = selectors(&code, Motion::Standing);
        assert_eq!(choices.len(), 9);
        for (key, row) in choices {
            assert_eq!(key.buttons, 6);
            assert_eq!(row, if key.direction == 6 { 45 } else { 38 });
        }
        // An exact direction nested inside B+K must leave neutral B+K
        // bound to the fallback stance.
        code[14] = 2;
        code[17] = 4;
        let choices = selectors(&code, Motion::Standing);
        assert_eq!(choices.len(), 9);
        for (key, row) in choices {
            assert_eq!(row, if key.direction == 8 { 45 } else { 38 });
        }
        for end in [12, 24, 27, 39, 255] {
            code[23] = end;
            assert!(selectors(&code, Motion::Standing).is_empty());
        }
    }

    #[test]
    fn releasing_one_button_preserves_a_held_follow_up() {
        let link = Link { trigger: Trigger::ReleasedAll, button: 3, ..Default::default() };
        for held in [1, 2, 3] {
            assert!(!link.matches(0, None, &pad(held, 5), 0));
        }
        assert!(link.matches(0, None, &pad(0, 5), 0));
    }

    #[test]
    fn independent_children_must_fit_their_outer_window() {
        let mut code = vec![0x8b, 0, 8, 0x89, 0, 1, 0x89, 0, 13, 0xa5, 1, 3, 0x28, 0, 65];
        for (button, end) in [(1, 40), (4, 65)] {
            code.extend([0x8b, 0, 6, 0x8b, 0, button, 0xa5, 1, 2, 0x28, 0, end, 0x8b, 1, button, 0x89, 0, 0, 0x89, 0, 13, 0x25, 7, 3, 8]);
        }
        let choices = timed_choices(&code);
        assert_eq!(choices.len(), 2);
        assert_eq!((choices[1].button, choices[1].from, choices[1].until, choices[1].row), (4, 1, 13, 260));
        for n in 0..code.len() {
            assert!(timed_choices(&code[..n]).is_empty());
        }
        code[26] = 41;
        assert!(timed_choices(&code).is_empty());
    }

    #[test]
    fn motion_clock_maps_windows_and_returns_to_real_time() {
        let mut code = vec![];
        for (op, frame, speed) in [(0x8b, 0x7400u16, 0x4e40u16), (0x89, 10, 0x5500), (0x89, 18, 0x5640)] {
            let end = code.len() as u8 + 21;
            code.extend([0x8b, 0, 8, op]);
            code.extend(frame.to_be_bytes());
            code.extend([0xa5, 1, 2, 0x28, 0, end, 0x8b, 0, 0x18, 0x89]);
            code.extend(speed.to_be_bytes());
            code.extend([0x25, 3, 2]);
        }
        let clock = MotionClock::read(&code);
        assert_eq!([clock.position(1), clock.position(39), clock.position(41)], [25, 975, 1080]);
        assert_eq!([clock.elapsed(10), clock.elapsed(18), clock.elapsed(19), clock.elapsed(64)], [40, 50, 51, 96]);
        for end in 0..code.len() {
            assert_eq!(MotionClock::read(&code[..end]).elapsed(19), 19);
        }
        code[11] += 1;
        assert_eq!(MotionClock::read(&code).position(41), 4100);
    }

    #[test]
    fn automatic_second_hit_waits_for_the_first_contact() {
        let mut code = vec![0x8b, 0, 8, 0x89, 0, 18, 0x89, 0, 22, 0xa5, 1, 3, 0x28, 0, 37, 0x8b, 1, 20, 0x89, 0, 23, 0x89, 0, 23, 0x25, 7, 3, 0x8b, 0, 2, 0x8b, 1, 21, 0x25, 0x21, 2, 8];
        let choices = automatic(&code);
        assert_eq!(choices.len(), 2);
        assert_eq!((choices[0].contact, choices[0].row, choices[0].from), (Some(false), 277, 23));
        assert_eq!((choices[1].contact, choices[1].row, choices[1].from), (Some(true), 276, 23));
        for n in 0..code.len() {
            assert!(automatic(&code[..n]).is_empty());
        }
        code[29] = 1;
        assert!(automatic(&code).is_empty());
    }

    #[test]
    fn a_single_tick_switch_can_restart_a_stance_or_strike() {
        let time = [0x8b, 0, 8, 0x89, 0, 7, 0xa5, 1, 2, 0x28, 0, 25];
        let jump = [0x8b, 1, 234, 0x89, 0, 0, 0x89, 0, 7, 0x25, 7, 3, 8];
        let mut code = [&time[..], &jump].concat();
        let l = links(&code, true).next().unwrap();
        assert_eq!((l.from, l.until, l.switch, l.enter, l.row), (7, 7, 7, 0, 490));
        assert_eq!(links(&code, false).next().unwrap().row, 490);
        code[20] = 8;
        assert!(links(&code, false).next().is_none());
        assert!(links(&code, true).next().is_none());
    }

    #[test]
    fn time_first_and_button_first_have_the_same_window() {
        let button = [0x8b, 0, 6, 0x8b, 0, 1, 0xa5, 1, 2, 0x28, 0, 40];
        let time = [0x8b, 0, 8, 0x89, 0, 7, 0x89, 0, 24, 0xa5, 1, 3, 0x28, 0, 40];
        let branch = [0x8b, 1, 234, 0x89, 0, 0, 0x89, 0, 25, 0x25, 7, 3, 8];
        for mut code in [[&button[..], &time, &branch].concat(), [&time[..], &button, &branch].concat()] {
            let all: Vec<_> = links(&code, false).collect();
            assert_eq!(all.len(), 1);
            let l = all[0];
            assert_eq!((l.button, l.from, l.until, l.switch, l.row), (1, 7, 24, 25, 490));
            for n in 0..code.len() {
                assert!(links(&code[..n], false).next().is_none());
            }
            code[0] = 0;
            assert!(links(&code, false).next().is_none());
        }
    }
    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn cancel_and_second_strike_have_separate_contact_windows() -> anyhow::Result<()> {
        use super::super::{Action, Fight, Pad};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [0, 2], 20)?;
        fight.training = true;
        for (first, next, expected) in [(1, 8, 291), (2, 8, 292), (4, 8, 293), (3, 0, 308)] {
            fight.reset();
            fight.practice_distance(1.)?;
            let mut seen = false;
            let mut damage = Vec::new();
            for t in 0..110 {
                let buttons = match t {
                    0 => first,
                    4 => next,
                    _ => 0,
                };
                fight.step([Pad { buttons, ..Default::default() }, Pad::default()]);
                let p = &fight.actors[0];
                if let Action::Strike(id) = p.action {
                    seen |= p.style.strikes[id].row == expected;
                }
                if let Some(hit) = &fight.impacts[1]
                    && hit.age == 0
                {
                    damage.push(hit.damage);
                }
            }
            assert!(seen, "row {expected}");
            if first == 3 {
                assert_eq!(damage, [23, 29]);
            } else {
                assert!(damage.is_empty());
            }
        }
        Ok(())
    }
    #[test]
    fn release_tests_button_and_range() {
        let l = Link { trigger: Trigger::Release, button: 1, from: 1, until: 8, distance: Some((1501, 65535)), ..Default::default() };
        assert!(!l.matches(2, None, &pad(1, 5), 1501));
        assert!(!l.matches(2, None, &pad(0, 5), 1500));
        assert!(!l.matches(9, None, &pad(0, 5), 1501));
        assert!(l.matches(8, None, &pad(0, 5), 1501));
    }
    #[test]
    #[ignore = "requires the US pack in OK_SC2"]
    fn us_practice_routes_from_both_sides() -> anyhow::Result<()> {
        use super::super::{Action, Fight, Pad};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [0, 0], 20)?;
        fight.training = true;
        for player in [0, 1] {
            for (dir, buttons, next, delay, expected) in [
                (2, 3, 0, 0, 326),
                (4, 6, 0, 0, 508),
                (4, 5, 0, 0, 507),
                (3, 3, 0, 0, 376),
                (1, 3, 0, 0, 418),
                (4, 3, 2, 12, 506),
                (6, 3, 1, 12, 406),
                (4, 3, 1, 48, 505),
                (6, 3, 1, 48, 406),
                (2, 6, 1, 10, 348),
                (2, 6, 1, 39, 350),
                (8, 6, 4, 14, 357),
                (2, 6, 2, 12, 355),
                (6, 6, 2, 17, 362),
                (5, 3, 0, 0, 308),
                (1, 2, 0, 0, 251),
                (6, 1, 1, 6, 332),
                (2, 4, 2, 7, 305),
                (0, 1, 1, 13, 490),
                (10, 1, 0, 0, 473),
                (10, 2, 0, 0, 464),
            ] {
                fight.reset();
                fight.practice_distance(4.)?;
                let mut seen = Vec::new();
                for t in 0..90 {
                    let (d, b) = match (dir, t) {
                        (10, 0) => (2, 0),
                        (10, 1) => (3, 0),
                        (10, 2) => (6, buttons),
                        (0, 0) => (6, 0),
                        (0, 3) => (6, buttons),
                        (1..=9, 0) => (dir, buttons),
                        _ if t == delay => (5, next),
                        _ => (5, 0),
                    };
                    let mut pads = [Pad::default(); 2];
                    let pad = &mut pads[player];
                    pad.buttons = b;
                    pad.down = d <= 3;
                    pad.up = d >= 7;
                    pad.right = matches!((d, player), (3 | 6 | 9, 0) | (1 | 4 | 7, 1));
                    pad.left = matches!((d, player), (3 | 6 | 9, 1) | (1 | 4 | 7, 0));
                    fight.step(pads);
                    let p = &fight.actors[player];
                    if let Action::Strike(i) = p.action {
                        let id = p.style.strikes[i].row;
                        if seen.last() != Some(&id) {
                            seen.push(id);
                        }
                    }
                }
                assert!(seen.contains(&expected), "side {player}, dir {dir}, chord {buttons}, next {next}@{delay} expected {expected}, saw {seen:?}");
            }
        }
        Ok(())
    }
}
