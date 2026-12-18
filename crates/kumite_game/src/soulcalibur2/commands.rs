//! Resolve the US pack's command scripts once at style load. The action
//! headers are little endian. The embedded instruction operands are big endian.
//! Read only recognized predicates and branches, never execute pack code.
use super::routes;
use anyhow::{ensure, Context, Result};
use kumite_sim::input::Pad;

pub(super) const GUARD: u8 = 8;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum Motion {
    #[default]
    Standing,
    Running,
    LateJump,
    QuarterForward,
    QuarterBack,
    Crouching,
    Rising,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    // Keypad relative to the opponent. 5 is neutral, 6 is forward.
    pub direction: u8,
    pub buttons: u8,
    pub motion: Motion,
}
#[derive(Clone, Default, Hash)]
pub(super) struct Input {
    buttons: u8,
    buffered: Option<Key>,
    held_ticks: [u8; 4],
    pub(super) direction: u8,
    previous: u8,
    age: u8,
    held: u8,
    running: bool,
    crouch: u8,
    jump: u8,
    arc: [u8; 2],
    arc_age: u8,
    special: Option<Motion>,
}

impl Input {
    // A quarter circle can enter a stance without an attack button.
    // Issue it on the final direction edge only. Keep the short buffer
    // for styles whose command requires an attack on a later tick.
    pub(super) fn motion_entry(&self) -> Option<Key> {
        if self.held != 1 || self.buttons != 0 || self.arc_age != 0 {
            return None;
        }
        Some(Key { direction: self.direction, buttons: 0, motion: self.special? })
    }

    pub(super) fn direction_changed(&self) -> bool {
        self.held == 1
    }
    pub(super) fn buttons(&self) -> u8 {
        self.buttons
    }
    // The most recently pressed member of a chord limits its charge.
    pub(super) fn charged(&self, mask: u8, ticks: u8) -> bool {
        self.buttons & mask == mask && self.held_ticks.iter().enumerate().all(|(i, &age)| mask & (1 << i) == 0 || age >= ticks)
    }
    // Sample the button edge even while the pose and motion clocks are stopped.
    // Remember its direction. A tap released before play resumes still counts,
    // but a held button must never generate a second edge on the next tick.
    pub(super) fn during_stop(&mut self, pad: Pad, facing: f32) {
        let buttons = pad.buttons & 15;
        if buttons == self.buttons {
            return;
        }
        if let Some(key) = self.clone().sample(pad, facing) {
            self.buffered = Some(key);
        }
        self.buttons = buttons;
        for (i, age) in self.held_ticks.iter_mut().enumerate() {
            if buttons & (1 << i) == 0 {
                *age = 0;
            }
        }
    }
    pub fn read(&mut self, pad: Pad, facing: f32) -> Option<Key> {
        let buffered = self.buffered.take();
        self.sample(pad, facing).or(buffered)
    }
    fn sample(&mut self, pad: Pad, facing: f32) -> Option<Key> {
        let buttons = pad.buttons & 15;
        let pressed = buttons & !self.buttons;
        self.buttons = buttons;
        for (i, age) in self.held_ticks.iter_mut().enumerate() {
            *age = if buttons & (1 << i) == 0 { 0 } else { age.saturating_add(1) };
        }
        let forward = (pad.right as i8 - pad.left as i8) * if facing < 0. { -1 } else { 1 };
        let dir = (5 + forward + 3 * (pad.up as i8 - pad.down as i8)) as u8;
        self.age = self.age.saturating_add(1);
        self.arc_age = self.arc_age.saturating_add(1);
        if self.arc_age > 12 {
            self.arc = [0; 2];
            self.special = None;
        }
        if dir != self.direction && dir != 5 {
            self.special = match (self.arc, dir) {
                ([2, 3], 6) => Some(Motion::QuarterForward),
                ([2, 1], 4) => Some(Motion::QuarterBack),
                ([1, 2], 3) if self.crouch > 0 => Some(Motion::Crouching),
                _ => None,
            };
            self.arc = [self.arc[1], dir];
            self.arc_age = 0;
        }
        if dir != self.direction {
            // 8-way run survives changing the heading without going
            // through neutral. Several Practice scripts turn just before
            // their button edge.
            let turn = self.direction != 5 && self.held >= 18 && self.crouch == 0;
            self.held = 0;
            self.running = dir != 5 && (turn || self.previous == dir && self.age <= 12 && self.direction == 5);
            self.direction = dir;
            if dir != 5 {
                self.previous = dir;
                self.age = 0;
            }
        }
        self.held = self.held.saturating_add(1);
        let low = self.crouch > 0;
        // After a crouch guard, holding down maintains the posture even
        // when G is released. A fresh sidestep still becomes an 8-way run.
        if (buttons & GUARD != 0 || low) && dir <= 3 {
            self.crouch = 5;
        } else {
            self.crouch = self.crouch.saturating_sub(1);
        }
        let jumping = self.jump;
        self.jump = if dir >= 7 && buttons == GUARD { self.jump.saturating_add(1) } else { 0 };
        if (1..=23).contains(&jumping) && dir >= 7 && (pressed & 7).count_ones() == 1 {
            return Some(Key { motion: if jumping >= 8 { Motion::LateJump } else { Motion::Standing }, direction: dir, buttons: pressed & 7 });
        }
        if pressed == 0 {
            return None;
        }
        let motion = if let Some(special) = self.special.take().filter(|_| dir != 5 && self.arc_age <= 5) {
            special
        } else if low && (dir <= 3 || buttons.count_ones() >= 2) {
            Motion::Crouching
        } else if low && dir == 5 {
            Motion::Rising
        } else if self.running || (dir != 5 && self.held >= 18) {
            Motion::Running
        } else {
            Motion::Standing
        };
        Some(Key { direction: dir, buttons, motion })
    }
}

pub(super) struct Scripts<'a> {
    moves: &'a [u8],
    code: &'a [u8],
}
impl<'a> Scripts<'a> {
    pub fn new(moves: &'a [u8], code: &'a [u8]) -> Self {
        Self { moves, code }
    }
    pub fn get(&self, id: usize) -> Result<&'a [u8]> {
        let offset = |row: usize| -> Result<usize> {
            if row == self.moves.len() / 96 {
                return Ok(self.code.len());
            }
            let raw = self.moves.get(row * 96 + 80..row * 96 + 84).context("missing action program")?;
            Ok(u32::from_le_bytes(raw.try_into()?) as usize)
        };
        self.code.get(offset(id)?..offset(id + 1)?).context("invalid action program")
    }
    // After the two random-choice predicates, a branch for each take
    // dispatches a 0x1xxx action. Ignore the default branch at the end.
    pub(super) fn performances(&self, base: usize, count: usize) -> Result<[Vec<usize>; 2]> {
        let program = self.get(base)?;
        let rows = |event: u8| {
            let marker = [0x8b, 3, event, 0xa5, 1, 1];
            let mut out = Vec::new();
            if let Some(at) = program.windows(6).position(|chunk| chunk == marker) {
                for chunk in program[at + 6..].windows(6) {
                    if matches!(chunk[..3], [0x8b, 0, 0x10 | 0x15]) {
                        break;
                    }
                    if chunk[0] != 0x8b || chunk[1] != 0x10 || chunk[3..] != [0x25, 6, 1] {
                        continue;
                    }
                    let index = usize::from(chunk[2]);
                    if index < 2 || index >= count {
                        break;
                    }
                    if !out.contains(&(base + index)) {
                        out.push(base + index);
                    }
                }
            }
            out
        };
        Ok([rows(0xe8), rows(0xe9)])
    }

    // The entry block writes the interruptible tail to local 5. In
    // Practice, row 247 runs for 58 frames unchallenged, but accepts the
    // next attack at frame 45 (58 - 13) when an input is buffered.
    pub fn recovery(&self, row: usize) -> Result<usize> {
        let code = self.get(row)?;
        if code.len() < 12 || code[3..10] != [0x8b, 0, 0x10, 0xa5, 1, 1, 0x28] {
            return Ok(0);
        }
        let Some(entry) = code.get(12..be(code, 10)) else { return Ok(0) };
        Ok(entry.windows(6).find(|v| v[0] == 0x89 && v[3..] == [0x19, 0, 5]).map_or(0, |v| be(v, 1)))
    }

    pub fn followups(&self, row: usize, routable: usize, stance: bool, preparation: bool) -> Result<(Vec<routes::Link>, Option<usize>)> {
        let code = self.get(row)?;
        let mut links: Vec<_> = routes::action_links(code, stance, preparation).collect();
        let mut next = None;
        if stance {
            // Stance idle programs call a shared input selector and loop
            // back to themselves. Entry clips end by switching to this idle.
            for w in code.windows(6) {
                if w[0] == 0x8b && w[1] == 0x31 && w[2] >= 0xb5 && w[3..] == [0x25, 0x0d, 1] {
                    let id = routable + 1011 + (be(w, 1) & 0xfff);
                    if let Ok(helper) = self.get(id) {
                        links.extend(routes::links(helper, true).filter(|l| l.trigger == routes::Trigger::Press));
                    }
                }
            }
            if let [.., 0x8b, h, l, 0x25, 7, 1, 8, 2] = code {
                let dest = u16::from_be_bytes([*h, *l]) as usize;
                if (167..routable).contains(&dest) {
                    next = Some(dest);
                }
            }
        }
        links.retain(|l| l.row < routable && l.row >= 167 && l.row != row);
        Ok((links, next))
    }
    // All US disciplines have the same four input programs. Their row
    // numbers and branch destinations vary, even for neutral A, B and K.
    pub fn turned(&self, routable: usize) -> Result<[usize; 12]> {
        // A rear-facing attack selects the turning side, then A/B/K,
        // then crouching or standing. Resolve the local targets per style.
        branches(self.get(routable + 1011 + 162)?)
    }
    pub fn bindings(&self) -> Result<Vec<(Key, usize)>> {
        let mut result = Vec::new();
        let prefix = [1, 0, 0, 0x8b, 0, 6, 0x8b, 0, 1, 0xa5, 1, 2, 0x28];
        let mut start = None;
        for row in 0..self.moves.len() / 96 {
            let prog = self.get(row)?;
            if prog.len() == 715 && prog.starts_with(&prefix) && self.get(row + 1)?.len() == 715 && self.get(row + 2)?.len() == 670 && self.get(row + 3)?.len() == 1135 {
                start = Some(row);
                break;
            }
        }
        let base = start.context("missing US command programs")?;
        let normal = branches::<36>(self.get(base)?)?;
        let crouching = branches::<27>(self.get(base + 2)?)?;
        let running = branches::<24>(self.get(base + 3)?)?;
        let mut bind = |motion, direction, button, row| result.push((Key { motion, direction, buttons: 1u8 << button }, row));
        // Retain indices zero to two for the headless A / B / K drills.
        for (i, group) in normal.as_chunks::<12>().0.iter().enumerate() {
            bind(Motion::Standing, 5, i, group[11]);
        }
        for (i, group) in normal.as_chunks::<12>().0.iter().enumerate() {
            // The kick program tests jumping before crouching. For swords
            // these blocks are reversed. Skip the duplicate jump branches.
            let (low, high) = if i == 2 { (6, 0) } else { (0, 3) };
            for (n, d) in [3, 1, 2].into_iter().enumerate() {
                bind(Motion::Standing, d, i, group[low + n]);
            }
            for (n, d) in [9, 7, 8].into_iter().enumerate() {
                bind(Motion::Standing, d, i, group[high + n]);
            }
            bind(Motion::Standing, 6, i, group[9]);
            bind(Motion::Standing, 4, i, group[10]);
        }
        for (i, group) in crouching.as_chunks::<9>().0.iter().enumerate() {
            for (n, d) in [3, 1, 2].into_iter().enumerate() {
                bind(Motion::Crouching, d, i, group[3 + n]);
            }
            bind(Motion::Rising, 5, i, group[8]);
        }
        for (i, group) in running.as_chunks::<8>().0.iter().enumerate() {
            for (n, d) in [8, 9, 7, 2, 3, 1, 6, 4].into_iter().enumerate() {
                bind(Motion::Running, d, i, group[n]);
            }
        }
        // Rows 35–37 branch to early or late attacks, copying the
        // jump clock (0x6800) into the attack. Some styles have extra
        // transitions before the two ordered A/B/K groups.
        for (n, direction) in [8, 9, 7].into_iter().enumerate() {
            let code = self.get(35 + n)?;
            let destinations: Vec<_> = code.windows(15).filter(|w| w[..7] == [0x8b, 0, 0x31, 0x25, 10, 1, 0x8b] && w[9..] == [0x8b, 0x68, 0, 0x25, 7, 2]).map(|w| be(w, 7)).collect();
            let [.., a, b, k] = destinations.as_slice() else { anyhow::bail!("missing jump selector") };
            for (i, row) in [*a, *b, *k].into_iter().enumerate() {
                bind(Motion::LateJump, direction, i, row);
            }
        }
        // The common dispatchers call the style's own helpers. Most
        // styles use consecutive tables. Others test a second set when
        // entering from neutral (e.g. Talim's A+B and Necrid's 214).
        let mut standing = self.get(base + 281)?;
        for (back, motion) in [(7, Motion::Standing), (6, Motion::Running), (5, Motion::Crouching)] {
            let dispatch = self.get(base.checked_sub(back).context("missing command dispatcher")?)?;
            let helper = dispatch
                .windows(6)
                .rev()
                .find_map(|w| if matches!(w, [0x8b, 0x31, 0xb5..=0xbb, 0x25, 13, 1]) { Some(base + 281 + usize::from(w[2] - 0xb5)) } else { None })
                .context("missing style selector")?;
            let code = self.get(helper)?;
            if motion == Motion::Standing {
                standing = code;
            } else if motion == Motion::Crouching {
                // Voldo can start Caliostro Rush by sweeping across the
                // three low directions after entering full crouch.
                for (pos, w) in code.windows(43).enumerate() {
                    if w[..10] == [0x8b, 0, 0x2b, 0x8b, 0, 0x48, 0xa5, 1, 2, 0x28]
                        && w[12..22] == [0x8b, 0, 12, 0x8b, 0, 10, 0xa5, 1, 2, 0x28]
                        && be(w, 10) == pos + 30
                        && be(w, 22) == pos + 30
                        && w[24..28] == [0x89, 0, 1, 0x2a]
                        && be(w, 28) == pos + 33
                        && w[30..34] == [0x89, 0, 0, 0x28]
                        && be(w, 34) == pos + 43
                        && w[36] == 0x8b
                        && w[39..] == [0x25, 7, 1, 8]
                    {
                        result.push((Key { motion, direction: 3, buttons: 0 }, be(w, 37)));
                    }
                }
            }
            for (key, row) in routes::selectors(code, motion) {
                if !result.iter().any(|&(k, _)| k == key) {
                    result.push((key, row));
                }
            }
        }
        // Some neutral chords resolve during the first two ticks
        // of a primary attack. Select the neutral arm over the
        // corresponding alternate weapon state.
        for (button, row) in [result[0].1, result[1].1, result[2].1].into_iter().enumerate() {
            for w in self.get(row)?.windows(58).rev() {
                if w.starts_with(&[0x8b, 0, 8, 0x89, 0, 0, 0x89, 0, 2, 0xa5, 1, 3, 0x28])
                    && matches!(w[15..21], [0x8b, 0, 5, 0x8b, 3 | 5 | 6, 0])
                    && w[19] & (1 << button) != 0
                    && w[27..33] == [0x8b, 0, 2, 0x8b, 0x10, 0]
                    && w[25..27] == w[37..39]
                    && w[39..43] == [0x89, 0, 1, 0x2a]
                    && w[45..49] == [0x89, 0, 0, 0x28]
                    && w[51] == 0x8b
                    && w[54..] == [0x25, 7, 1, 8]
                {
                    result.push((Key { motion: Motion::Standing, direction: 5, buttons: w[19] }, be(w, 52)));
                }
            }
        }
        // A supplemental selector may omit the default chord. Keep
        // the common program for that case, after the specific controls.
        if standing != self.get(base + 281)? {
            for (key, row) in routes::selectors(self.get(base + 281)?, Motion::Standing) {
                if key.direction == 5 && key.buttons.count_ones() == 2 && key.buttons & GUARD == 0 && key.motion == Motion::Standing {
                    result.push((key, row));
                }
            }
        }
        // A second selector is called for Stalker and Distortion.
        // Follow only the known, local helper with its facing guard.
        if standing.windows(6).any(|w| w == [0x8b, 0x31, 0xb8, 0x25, 13, 1]) {
            let helper = self.get(base + 284)?;
            if helper.starts_with(&[1, 0, 0, 0x8b, 0, 12, 0x8b, 0, 0, 0xa5, 1, 2, 0x28]) {
                result.extend(routes::front_chords(standing, helper));
            }
        }
        // The short standing selector for a backward quarter circle
        // checks the free posture either before or after the motion.
        for w in standing.windows(43) {
            let free = [0x8b, 0, 12, 0x8b, 0, 10];
            let back = [0x8b, 0, 0x2c, 0x8b, 0, 0x57];
            if ((w[..6] == free && w[12..18] == back) || (w[..6] == back && w[12..18] == free))
                && w[6..10] == [0xa5, 1, 2, 0x28]
                && w[18..22] == w[6..10]
                && w[10..12] == w[22..24]
                && w[24..28] == [0x89, 0, 1, 0x2a]
                && w[30..34] == [0x89, 0, 0, 0x28]
                && w[36] == 0x8b
                && w[39..] == [0x25, 7, 1, 8]
            {
                result.push((Key { motion: Motion::QuarterBack, direction: 4, buttons: 0 }, be(w, 37)));
            }
        }
        // The neutral step and the repeated step share two action
        // exclusions. The neutral one names the second exclusion.
        for w in standing.windows(106) {
            if w.starts_with(&[0x8b, 0, 0x2b, 0x8b, 0, 0x47, 0xa5, 1, 2, 0x28])
                && w[24..30] == [0x8b, 0, 11, 0x8b, 0, 10]
                && w[49..52] == [0x8b, 0, 14]
                && w[74..77] == w[49..52]
                && w[99..102] == w[77..80]
                && w[102..] == [0x25, 7, 1, 8]
            {
                result.push((Key { motion: Motion::QuarterForward, direction: 6, buttons: 0 }, be(w, 100)));
            }
        }
        // A dash may test the chord immediately OR with the stick already
        // neutral. Both success paths dispatch the same entry motion.
        for w in standing.windows(78) {
            if w[..10] != [0x8b, 0, 0x2c, 0x8b, 0, 0x4c, 0xa5, 1, 2, 0x28]
                || w[12..16] != [0x8b, 0, 6, 0x8b]
                || !matches!(w[16], 9 | 10)
                || w[17..22] != [0, 0xa5, 1, 2, 0x29]
                || w[24..30] != [0x8b, 0, 0x24, 0x8b, 0x10, 0]
                || w[36..42] != w[12..18]
                || w[72] != 0x8b
                || w[75..] != [0x25, 7, 1]
            {
                continue;
            }
            let key = Key { motion: Motion::QuarterForward, direction: 6, buttons: w[16] };
            if !result.iter().any(|&(k, _)| k == key) {
                result.push((key, be(w, 73)));
            }
        }
        // Some disciplines dispatch the quarter circle to a movement
        // program before testing A / B / K, including the crouch dash.
        for w in standing.windows(43) {
            if w[..10] != [0x8b, 0, 0x2c, 0x8b, 0, 0x4c, 0xa5, 1, 2, 0x28] || w[12..22] != [0x8b, 0, 0xb, 0x8b, 0, 10, 0xa5, 1, 2, 0x96] || !matches!(w[37..], [0x8b, _, _, 0x25, 7, 1]) {
                continue;
            }
            let dash = self.get(be(w, 38))?;
            for link in routes::links(dash, true) {
                let key = Key { motion: Motion::QuarterForward, direction: 6, buttons: link.button };
                if link.trigger == routes::Trigger::Press {
                    result.retain(|&(k, _)| k != key);
                    result.push((key, link.row));
                }
            }
        }
        let primary = [result[0].1, result[1].1, result[2].1];
        for (i, row) in primary.into_iter().enumerate() {
            for link in routes::links(self.get(row)?, false) {
                if link.button.count_ones() == 2 && link.button & (1 << i) != 0 && link.from == 0 && link.until == 1 && routes::matches_dir(link.direction, 5) {
                    let key = Key { motion: Motion::Standing, direction: 5, buttons: link.button };
                    if !result.iter().any(|(k, _)| *k == key) {
                        result.push((key, link.row));
                    }
                }
            }
        }
        let mut keys = std::collections::HashSet::new();
        result.retain(|(key, _)| keys.insert(*key));
        Ok(result)
    }
}

fn be(bytes: &[u8], i: usize) -> usize {
    u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize
}
fn branches<const N: usize>(bytes: &[u8]) -> Result<[usize; N]> {
    // Push local action row, transition to it, then return.
    let mut rows = bytes.windows(7).filter(|w| w[0] == 0x8b && w[3..] == [0x25, 7, 1, 8]).map(|w| be(w, 1));
    let mut out = [0; N];
    for row in &mut out {
        *row = rows.next().context("truncated command program")?;
    }
    ensure!(rows.next().is_none(), "ambiguous command program");
    Ok(out)
}

#[derive(Default)]
pub(super) struct Commands(pub Vec<(Key, usize)>);
impl Commands {
    pub fn resolve(&self, key: Key) -> Option<usize> {
        let lookup = |k| self.0.iter().find(|x| x.0 == k).map(|x| x.1);
        lookup(key).or_else(|| lookup(Key { motion: Motion::Standing, ..key })).or_else(|| {
            if key.buttons.count_ones() == 1 {
                return None;
            }
            lookup(Key { motion: Motion::Standing, direction: 5, ..key })
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_stop_keeps_a_tap_and_does_not_extend_a_charge() {
        for facing in [1., -1.] {
            let mut input = Input::default();
            let press = Pad { buttons: 2, left: facing < 0., right: facing > 0., ..Default::default() };
            input.during_stop(press, facing);
            input.during_stop(Pad::default(), facing);
            assert_eq!(input.read(Pad::default(), facing), Some(Key { direction: 6, buttons: 2, motion: Motion::Standing }));
            assert!(input.read(Pad::default(), facing).is_none());
            assert!(input.read(press, facing).is_some());
            for _ in 0..5 {
                input.during_stop(press, facing);
            }
            assert!(input.read(press, facing).is_none());
            assert!(input.charged(2, 2));
            assert!(!input.charged(2, 3));
            input.during_stop(Pad::default(), facing);
            input.during_stop(press, facing);
            assert!(input.read(press, facing).is_some());
            assert!(input.read(press, facing).is_none());
        }
    }

    #[test]
    fn held_buttons_dont_repeat_and_directions_are_relative() {
        let pad = Pad { buttons: 1, right: true, down: true, ..Default::default() };
        for (side, dir) in [(1., 3), (-1., 1)] {
            let mut input = Input::default();
            assert_eq!(input.read(pad, side), Some(Key { direction: dir, buttons: 1, motion: Motion::Standing }));
            assert_eq!(input.read(pad, side), None);
            input.read(Pad::default(), side);
            assert_eq!(input.read(pad, side).unwrap().motion, Motion::Running);
        }
    }
    #[test]
    fn crouching_and_rising_use_separate_commands() {
        for (down, motion) in [(false, Motion::Rising), (true, Motion::Crouching)] {
            let mut input = Input::default();
            input.read(Pad { buttons: GUARD, down: true, ..Default::default() }, 1.);
            for _ in 0..30 {
                input.read(Pad { down: true, ..Default::default() }, 1.);
            }
            let key = input.read(Pad { down, buttons: 2, ..Default::default() }, 1.).unwrap();
            assert_eq!(key.motion, motion);
        }
    }
    #[test]
    fn a_crouching_chord_can_change_direction() {
        for (up, right) in [(false, false), (true, false), (false, true)] {
            let mut input = Input::default();
            input.read(Pad { down: true, buttons: GUARD, ..Default::default() }, 1.);
            let key = input.read(Pad { buttons: 3, up, right, ..Default::default() }, 1.).unwrap();
            assert_eq!(key.motion, Motion::Crouching);
        }
    }
    fn command_input(key: Key, facing: f32) -> Vec<Pad> {
        let dir = key.direction;
        let mut pad = Pad { buttons: key.buttons, down: dir <= 3, up: dir >= 7, left: matches!(dir, 1 | 4 | 7), right: matches!(dir, 3 | 6 | 9), ..Default::default() };
        if facing < 0. {
            std::mem::swap(&mut pad.left, &mut pad.right);
        }
        let mut pads = match key.motion {
            Motion::Standing => Vec::new(),
            Motion::LateJump => vec![Pad { buttons: GUARD, ..pad }; 10],
            Motion::Running => vec![Pad { buttons: 0, ..pad }, Pad::default()],
            Motion::Crouching if key.buttons == 0 => {
                vec![Pad { down: true, buttons: GUARD, ..Default::default() }, Pad { left: pad.right, right: pad.left, ..pad }, Pad { down: true, ..Default::default() }]
            }
            Motion::Crouching | Motion::Rising => vec![Pad { down: true, buttons: GUARD, ..Default::default() }],
            Motion::QuarterForward | Motion::QuarterBack => vec![Pad { down: true, ..Default::default() }, Pad { down: true, buttons: 0, ..pad }],
        };
        pads.push(pad);
        pads
    }
    fn play_command(key: Key, facing: f32) -> Option<Key> {
        let mut input = Input::default();
        command_input(key, facing).into_iter().fold(None, |_, p| input.read(p, facing).or_else(|| input.motion_entry()))
    }

    #[test]
    fn truncated_or_ambiguous_programs_do_not_choose_an_attack() {
        assert!(Scripts::new(&[0; 96], &[]).bindings().is_err());
        let call = [0x8b, 0, 23, 0x25, 7, 1, 8];
        assert_eq!(branches::<1>(&call).unwrap(), [23]);
        assert!(branches::<1>(&call.repeat(2)).is_err());
        assert!(branches::<2>(&call).is_err());
        for n in 0..call.len() {
            assert!(routes::links(&call[..n], false).next().is_none());
        }
    }
    #[test]
    fn guard_levels_and_impact_windows() {
        use super::super::{defense, Action::*, Level::*};
        assert_eq!(defense(Crouch, 3, High), None);
        assert_eq!(defense(Crouch, 3, Mid), Some((false, false)));
        assert_eq!(defense(Crouch, 3, Low), Some((true, false)));
        assert_eq!(defense(Guard, 3, Low), Some((false, false)));
        assert_eq!(defense(Repel, 8, High), Some((true, true)));
        assert_eq!(defense(Repel, 9, High), Some((false, false)));
        assert_eq!(defense(Repel, 1, Low), Some((false, false)));
        assert_eq!(defense(Parry, 10, Low), Some((true, true)));
        assert_eq!(defense(Parry, 10, High), Some((false, false)));
    }
    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn us_practice_commands_and_followups() -> Result<()> {
        use super::super::{Action, Fight};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        let style = &f.actors[0].style;
        for (direction, expected) in [(5, [191, 192, 193]), (6, [194, 195, 196]), (4, [197, 198, 199]), (2, [243, 244, 245]), (8, [272, 273, 274])] {
            for (i, row) in expected.into_iter().enumerate() {
                let index = style.commands.resolve(Key { buttons: 1 << i, direction, motion: Motion::Standing }).context("missing command")?;
                assert_eq!(style.strikes[index].row, row);
            }
        }
        for (buttons, row) in [(3, 307), (5, 367), (6, 366)] {
            let index = style.commands.resolve(Key { buttons, direction: 5, motion: Motion::Standing }).context("missing chord")?;
            assert_eq!(style.strikes[index].row, row);
        }
        for (direction, row) in [(6, 203), (4, 211), (2, 224), (8, 214)] {
            let index = style.commands.resolve(Key { buttons: 1, direction, motion: Motion::Running }).context("missing run")?;
            assert_eq!(style.strikes[index].row, row);
        }
        // Double-tap then press a chord, sampled from US Practice.
        for (direction, buttons, row) in [(6, 3, 310), (4, 3, 418), (8, 6, 344), (2, 6, 343), (9, 3, 310)] {
            let index = style.commands.resolve(Key { buttons, direction, motion: Motion::Running }).context("missing 8-way run chord")?;
            assert_eq!(style.strikes[index].row, row);
        }
        for (first, next, expected) in [(1, 1, 300), (2, 2, 301), (4, 2, 317)] {
            f.reset();
            let mut observed = false;
            for tick in 0..30 {
                let buttons = match tick {
                    0 => first,
                    5 => next,
                    _ => 0,
                };
                f.step([Pad { buttons, ..Default::default() }, Pad::default()]);
                if let Action::Strike(id) = f.actors[0].action {
                    observed |= f.actors[0].style.strikes[id].row == expected;
                }
            }
            assert!(observed, "missing follow-up row {expected}");
        }
        Ok(())
    }
    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn commands_across_disc_styles() -> Result<()> {
        use super::super::Style;
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let (mut direct, mut follow, mut unique, mut charged) = (0, 0, 0, 0);
        for i in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let style = Style::load(&root, i)?;
            let count = style.commands.0.len();
            let linked: usize = style.strikes.iter().map(|h| h.links.len()).sum();
            eprintln!("style {i}: {count} commands, {linked} links, {} attacks", style.strikes.len());
            for (key, index) in &style.commands.0 {
                for facing in [-1., 1.] {
                    assert_eq!(play_command(*key, facing), Some(*key), "style {i}, facing {facing}");
                }
                assert_eq!(style.commands.resolve(*key), Some(*index));
                assert!(*index < style.strikes.len());
            }
            for hit in &style.strikes {
                charged += hit.links.iter().filter(|link| matches!(link.trigger, routes::Trigger::Charge(_))).count();
                assert!(hit.start <= hit.end && hit.end <= hit.duration);
                assert!(hit.links.iter().all(|l| l.row < if l.grab { style.throws.len() } else { style.strikes.len() }));
            }
            direct += count;
            follow += linked;
            unique += style.strikes.len();
        }
        eprintln!("total: {direct} commands, {follow} links, {unique} actions, {charged} charge transitions");
        assert!(direct >= 2178 && follow >= 3998 && unique >= 3667 && charged >= 109);
        Ok(())
    }

    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn repel_interrupts_a_high_without_damage() -> Result<()> {
        use super::super::{Action, Fight, LIFE};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        f.practice_distance(1.)?;
        for t in 0..25 {
            let input = [Pad { buttons: u8::from(t == 0), ..Default::default() }, Pad { buttons: if t == 6 { GUARD } else { 0 }, left: t == 6, ..Default::default() }];
            f.step(input);
            if let Some(hit) = &f.impacts[1] {
                assert!(hit.deflected && hit.guarded);
                assert_eq!(f.actors[0].action, Action::Hurt);
                assert_eq!(f.actors[1].action, Action::Repelled);
                assert_eq!(f.actors[1].life, LIFE);
                return Ok(());
            }
        }
        anyhow::bail!("no guard impact");
    }

    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn guard_motions_keep_their_posture_and_command_priority() -> Result<()> {
        use super::super::{Action, Fight};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [4, 15], 20)?;
        f.training = true;
        let idle = Pad::default();
        f.step([Pad { buttons: 10, ..idle }, Pad { right: true, buttons: 8, ..idle }]);
        assert_eq!(f.actors[0].action, Action::Reach(1));
        assert_eq!(f.actors[1].action, Action::Parry);
        f.reset();
        f.actors[0].yaw = -std::f32::consts::FRAC_PI_2;
        f.step([Pad { buttons: 10, ..idle }, Pad { down: true, ..idle }]);
        f.step([idle, Pad { down: true, right: true, ..idle }]);
        f.step([idle, Pad { right: true, buttons: 8, ..idle }]);
        for (p, row) in f.actors.iter().zip([397, 454]) {
            let Action::Strike(id) = p.action else { panic!("expected {row}, got {:?}", p.action) };
            assert_eq!(p.style.strikes[id].row, row);
        }
        for _ in 0..18 {
            f.step(Default::default());
        }
        let Action::Reach(id) = f.actors[0].action else { panic!("lost turning throw {:?}", f.actors[0].action) };
        assert_eq!(f.actors[0].style.throws[id].start, 398);
        Ok(())
    }

    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn every_registered_key_starts_its_move_from_both_sides() -> Result<()> {
        use super::super::{Action, Fight};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for slot in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            for (key, id) in f.actors[0].style.commands.0.clone() {
                for facing in [1., -1.] {
                    f.reset();
                    for p in &mut f.actors {
                        p.position.x *= facing;
                        p.yaw *= facing;
                    }
                    if matches!(f.actors[0].style.strikes[id].next, Some(Action::Reach(_))) {
                        f.actors[0].yaw *= -1.;
                    }
                    for p in command_input(key, facing) {
                        f.step([p, Pad::default()]);
                    }
                    assert_eq!(f.actors[0].action, Action::Strike(id), "style {slot}, {key:?}, facing {facing}");
                }
            }
        }
        Ok(())
    }
}
