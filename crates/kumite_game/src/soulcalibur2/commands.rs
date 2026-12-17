//! Resolve the US pack's command scripts once at style load. The action
//! headers are little endian. The embedded instruction operands are big endian.
//! Read only recognized predicates and branches, never execute pack code.
use super::data::Attack;
use anyhow::{ensure, Context, Result};
use kumite_sim::input::Pad;

pub(super) const GUARD: u8 = 8;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Motion {
    #[default]
    Standing,
    Running,
    Crouching,
    Rising,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    // Keypad relative to the opponent. 5 is neutral, 6 is forward.
    pub direction: u8,
    pub buttons: u8,
    pub motion: Motion,
}
#[derive(Default)]
pub(super) struct Input {
    buttons: u8,
    direction: u8,
    previous: u8,
    age: u8,
    held: u8,
    running: bool,
    crouch: u8,
}

impl Input {
    pub fn read(&mut self, pad: Pad, facing: f32) -> Option<Key> {
        let buttons = pad.buttons & 15;
        let pressed = buttons & !self.buttons;
        self.buttons = buttons;
        let forward = (pad.right as i8 - pad.left as i8) * if facing < 0. { -1 } else { 1 };
        let dir = (5 + forward + 3 * (pad.up as i8 - pad.down as i8)) as u8;
        self.age = self.age.saturating_add(1);
        if dir != self.direction {
            self.held = 0;
            self.running = dir != 5 && self.previous == dir && self.age <= 12 && self.direction == 5;
            self.direction = dir;
            if dir != 5 {
                self.previous = dir;
                self.age = 0;
            }
        }
        self.held = self.held.saturating_add(1);
        let low = self.crouch > 0;
        if buttons & GUARD != 0 && dir <= 3 {
            self.crouch = 5;
        } else {
            self.crouch = self.crouch.saturating_sub(1);
        }
        if pressed == 0 {
            return None;
        }
        let motion = if low && dir <= 3 {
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

#[derive(Debug, Clone, Copy)]
pub(super) struct Link {
    pub button: u8,
    pub from: usize,
    pub until: usize,
    pub switch: usize,
    pub row: usize,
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

    // All US disciplines have the same four input programs. Their row
    // numbers and branch destinations vary, even for neutral A, B and K.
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
        let primary = [result[0].1, result[1].1, result[2].1];
        for (i, row) in primary.into_iter().enumerate() {
            for link in links(self.get(row)?) {
                if link.button.count_ones() == 2 && link.button & (1 << i) != 0 && link.from == 0 && link.until == 1 {
                    let key = Key { motion: Motion::Standing, direction: 5, buttons: link.button };
                    if !result.iter().any(|(k, _)| *k == key) {
                        result.push((key, link.row));
                    }
                }
            }
        }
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

// Read "button edge AND frame in [lo,hi]" and the immediate transition
// on its true branch. Don't mistake a branch after an unrelated test for
// a legal combo. Unknown conditions stay unavailable.
pub(super) fn links(script: &[u8]) -> impl Iterator<Item = Link> + '_ {
    script.windows(39).enumerate().filter_map(move |(pos, w)| {
        if w[..3] != [0x8b, 0, 6] && w[..3] != [0x8b, 0, 5]
            || w[3] != 0x8b
            || w[6..10] != [0xa5, 1, 2, 0x28]
            || w[12..16] != [0x8b, 0, 8, 0x89]
            || w[18] != 0x89
            || w[21..25] != [0xa5, 1, 3, 0x28]
            || w[10..12] != w[25..27]
            || w[27..31] != [0x89, 0, 1, 0x2a]
            || w[33..37] != [0x89, 0, 0, 0x28]
        {
            return None;
        }
        let button = match (w[2], w[4], w[5]) {
            (6, 0, b @ (1 | 2 | 4 | 8)) | (5, b @ (3 | 5 | 6 | 9 | 10), 0) => b,
            _ => return None,
        };
        let (from, until) = (be(w, 16), be(w, 19));
        if from > until || until > 180 {
            return None;
        }
        let mut action = script.get(pos + 39..be(w, 37))?;
        // Bookkeeping that clears buffered input or assigns a stance flag.
        while action.len() >= 6 && (action[..6] == [0x8b, 0, 6, 0x25, 3, 1] || (action[0] == 0x89 && action[3] == 0x19)) {
            action = &action[6..];
        }
        let (row, switch) = match action {
            [0x8b, _, _, 0x25, 7, 1, 8, ..] | [0x8b, _, _, 0x8b, 0x78 | 0x7a, 0, 0x25, 7, 2, 8, ..] => (be(action, 1), 0),
            [0x8b, _, _, 0x89, 0, 0, 0x89, _, _, 0x25, 7, 3, 8, ..] => (be(action, 1), be(action, 7)),
            _ => return None,
        };
        Some(Link { button, from, until, switch, row })
    })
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
    pub fn chain(attacks: &[Attack], index: usize, frame: usize, button: u8) -> Option<(usize, usize)> {
        let link = attacks[index].links.iter().find(|l| l.button == button && (l.from..=l.until).contains(&frame))?;
        Some((link.row, link.switch))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
            let key = input.read(Pad { down, buttons: 2, ..Default::default() }, 1.).unwrap();
            assert_eq!(key.motion, motion);
        }
    }
    #[test]
    fn truncated_or_ambiguous_programs_do_not_choose_an_attack() {
        assert!(Scripts::new(&[0; 96], &[]).bindings().is_err());
        let call = [0x8b, 0, 23, 0x25, 7, 1, 8];
        assert_eq!(branches::<1>(&call).unwrap(), [23]);
        assert!(branches::<1>(&call.repeat(2)).is_err());
        assert!(branches::<2>(&call).is_err());
        for n in 0..call.len() {
            assert!(links(&call[..n]).next().is_none());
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
        let (mut direct, mut follow, mut unique) = (0, 0, 0);
        for i in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let style = Style::load(&root, i)?;
            let count = style.commands.0.len();
            let linked: usize = style.strikes.iter().map(|h| h.links.len()).sum();
            eprintln!("style {i}: {count} commands, {linked} links, {} attacks", style.strikes.len());
            for (key, index) in &style.commands.0 {
                assert_eq!(style.commands.resolve(*key), Some(*index));
                assert!(*index < style.strikes.len());
            }
            for hit in &style.strikes {
                assert!(hit.start <= hit.end && hit.end <= hit.duration);
                assert!(hit.links.iter().all(|l| l.row < style.strikes.len()));
            }
            direct += count;
            follow += linked;
            unique += style.strikes.len();
        }
        eprintln!("total: {direct} commands, {follow} links, {unique} attacks");
        assert!(direct > 1100 && follow > 60);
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
}
