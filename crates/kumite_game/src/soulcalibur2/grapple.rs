//! Directional and command throws. Each successful catch switches both players to
//! synchronized clips in the attacker's bank, with one shared origin.
use super::{
    commands::{Key, Scripts},
    Action, Animation, Fight, Impact, Level, Pad, Vec3,
};
use anyhow::{ensure, Context, Result};
use glam::Quat;
use std::ops::RangeInclusive;

// Two input predicates and a bounded jump to a second paired action.
// The direction test and button test may appear in either order.
#[derive(Clone, Copy)]
struct Chain {
    from: usize,
    until: usize,
    buttons: u8,
    dirs: &'static [u8],
    kind: usize,
    switch: usize,
}
fn continuations(script: &[u8]) -> impl Iterator<Item = Chain> + '_ {
    script.windows(75).enumerate().filter_map(|(at, w)| {
        let be = |n: usize| u16::from_be_bytes([w[n], w[n + 1]]) as usize;
        if w[..4] != [0x8b, 0, 8, 0x89] || w[6] != 0x89 || w[9..13] != [0xa5, 1, 3, 0x28] || w[63] != 0x8b || w[66] != 0x89 || be(67) != 0 || w[69] != 0x89 || w[72..] != [0x25, 7, 3] {
            return None;
        }
        for (pos, offset) in [(13, 33), (25, 33), (31, 36), (37, 57), (49, 57), (55, 60), (61, 75)] {
            if be(pos) != at + offset {
                return None;
            }
        }
        let test = |p: usize| {
            (w[p] == 0x8b && w[p + 3] == 0x8b && w[p + 6..p + 10] == [0xa5, 1, 2, 0x28] && w[p + 12..p + 16] == [0x89, 0, 1, 0x2a] && w[p + 18..p + 22] == [0x89, 0, 0, 0x28])
                .then_some((be(p + 1), be(p + 4)))
        };
        let (button, dir) = match (test(15)?, test(39)?) {
            ((6, b), d) | (d, (6, b)) => (b, d),
            _ => return None,
        };
        let buttons = match button {
            1 | 2 => button as u8,
            0x300 | 0x600 => (button >> 8) as u8,
            _ => return None,
        };
        let dirs: &'static [u8] = match dir {
            (0x24, 0x2002) => &[2],
            (0x2c, 0x33) => &[4, 6],
            (0x2c, 0x3b) => &[4, 1, 2, 3, 6],
            (0x2c, 0x4c) => &[2, 3, 6],
            (0x2c, 0x4d) => &[2, 1, 4],
            _ => return None,
        };
        (be(4) <= be(7) && be(7) <= be(70) && be(70) <= 600).then_some(Chain { from: be(4), until: be(7), buttons, dirs, kind: be(64), switch: be(70) })
    })
}
#[derive(Clone, Default, Hash)]
struct Follow {
    directions: [u8; 5],
    age: u8,
    buttons: u8,
    pending: Option<(usize, usize)>,
}
impl Follow {
    fn read(&mut self, pad: Pad, facing: f32, tick: usize, chain: &[Chain]) -> Option<usize> {
        let forward = (i8::from(pad.right) - i8::from(pad.left)) * if facing < 0. { -1 } else { 1 };
        let d = (5 + forward + 3 * (i8::from(pad.up) - i8::from(pad.down))) as u8;
        self.age = self.age.saturating_add(1);
        if self.age > 12 {
            self.directions = [0; 5];
        }
        if d != 5 && self.directions[4] != d {
            self.directions.rotate_left(1);
            self.directions[4] = d;
            self.age = 0;
        }
        let buttons = pad.buttons & 15;
        if self.pending.is_none() && buttons & !self.buttons != 0 {
            self.pending =
                chain.iter().find(|c| (c.from..=c.until).contains(&tick) && c.buttons == buttons && self.directions.ends_with(c.dirs) && d == c.dirs[c.dirs.len() - 1]).map(|c| (c.switch, c.kind));
        }
        self.buttons = buttons;
        self.pending.filter(|(at, _)| tick >= *at).map(|(_, id)| id)
    }
}
struct Capture {
    air: bool,
    range: u16,
    direction: u16,
}

impl Capture {
    // Read the range and hit-confirm checks for one call only. In the
    // directional form both tests share the same failure destination.
    fn read(conditions: &[u8]) -> Option<Self> {
        if !conditions.windows(10).any(|w| w == [0x8b, 0, 0xb, 0x8b, 0, 0x22, 0xa5, 1, 2, 0x28]) {
            return None;
        }
        let at = conditions.windows(15).rposition(|w| w[..7] == [0x8b, 0, 0x14, 0x8b, 0x7f, 0xff, 0x89] && w[9..13] == [0xa5, 1, 3, 0x28])?;
        let limit = &conditions[at..];
        let range = u16::from_be_bytes([limit[7], limit[8]]);
        let direction = match &conditions[..at] {
            [.., 0x8b, 0, 0x24, 0x8b, hi, lo, 0xa5, 1, 2, 0x28, a, b] if [*a, *b] == limit[13..15] => u16::from_be_bytes([*hi, *lo]),
            _ => 0,
        };
        Some(Self { range, direction, air: false })
    }
}

pub(super) struct Throw {
    row: usize,
    chains: Vec<Chain>,
    pub reach: Animation,
    pub(super) start: usize,
    // Some attacks switch into a paired animation only after a clean
    // short-range hit. They cannot be selected as a normal reach.
    capture: Option<Capture>,
    floor: Option<super::ground::FloorCatch>,
    keys: Vec<Key>,
    escape: u8,
    pub(super) low: bool,
    pub(super) release: Option<super::routes::Link>,
    pub(super) mask: u32,
    pub active: RangeInclusive<usize>,
    pair: [Animation; 2],
    damage: Vec<(usize, i32)>,
}

// Common A+G and B+G programs test the victim's facing (query 0x2a)
// before starting the pair. The two catch windows must agree on each
// destination. Power indices are independent of the choice of throw.
fn catch_rows(script: &[u8]) -> Result<[usize; 4]> {
    let mut rows = [None; 4];
    for (at, w) in script.windows(19).enumerate() {
        if w[..5] != [0x8b, 0, 0x2a, 0x8b, 0] || w[6..10] != [0xa5, 1, 2, 0x28] || w[12] != 0x8b || w[15..] != [0x25, 7, 1, 8] {
            continue;
        }
        ensure!(usize::from(u16::from_be_bytes([w[10], w[11]])) == at + w.len(), "invalid catch branch");
        let dest = usize::from(u16::from_be_bytes([w[13], w[14]]));
        let entry = rows.get_mut(usize::from(w[5])).context("invalid catch side")?;
        ensure!(entry.replace(dest).is_none_or(|old| old == dest), "conflicting catch destinations");
    }
    let [Some(front), Some(right), Some(rear), Some(left)] = rows else { anyhow::bail!("incomplete catch directions") };
    Ok([front, left, right, rear])
}

// A low reach branches to the rear throw only for a back catch.
// The fallthrough is the crouching catch, including from either flank.
fn low_catch(script: &[u8], rear: usize) -> Option<usize> {
    script.windows(29).enumerate().find_map(|(at, w)| {
        let be = |i: usize| usize::from(u16::from_be_bytes([w[i], w[i + 1]]));
        (w[..10] == [0x8b, 0, 0x2a, 0x8b, 0, 2, 0xa5, 1, 2, 0x28]
            && be(10) == at + 22
            && w[12] == 0x8b
            && be(13) == rear
            && w[15..20] == [0x25, 7, 1, 8, 0x2a]
            && be(20) == at + w.len()
            && w[22] == 0x8b
            && w[25..] == [0x25, 7, 1, 8])
        .then(|| be(23))
    })
}

// The optional K+G selector checks that neither A nor B is held,
// and that G has a fresh edge. Its destination is a local reach.
fn kick_guard(code: &[u8]) -> Option<usize> {
    code.windows(105).enumerate().find_map(|(i, w)| {
        let be = |p: usize| usize::from(u16::from_be_bytes([w[p], w[p + 1]]));
        (w[..10] == [0x8b, 0, 6, 0x8b, 12, 0, 0xa5, 1, 2, 0x28]
            && w[24..35] == [0x8b, 0, 5, 0x8b, 0, 1, 0xa5, 1, 2, 0x96, 0x28]
            && w[49..60] == [0x8b, 0, 5, 0x8b, 0, 2, 0xa5, 1, 2, 0x96, 0x28]
            && w[74..84] == [0x8b, 0, 6, 0x8b, 0, 8, 0xa5, 1, 2, 0x28]
            && w[98] == 0x8b
            && w[101..] == [0x25, 7, 1, 8]
            && [(10, 18), (16, 21), (22, 43), (35, 43), (41, 46), (47, 68), (60, 68), (66, 71), (72, 92), (84, 92), (90, 95), (96, 105)].iter().all(|&(pos, target)| be(pos) == i + target))
        .then(|| be(99))
    })
}

// A stance catch also writes the selected angle to the paired controller.
// Use the last front branch, after any conditional variant.
fn stance_pair(code: &[u8]) -> Option<usize> {
    code.windows(28).enumerate().rev().find_map(|(at, w)| {
        (w[..10] == [0x8b, 0, 0x2a, 0x8b, 0, 0, 0xa5, 1, 2, 0x28]
            && usize::from(u16::from_be_bytes([w[10], w[11]])) == at + w.len()
            && w[12] == 0x8b
            && w[15..] == [0x25, 7, 1, 0x8b, 0, 14, 0x8b, 0, 1, 0x25, 20, 2, 8])
        .then(|| usize::from(u16::from_be_bytes([w[13], w[14]])))
    })
}

fn amount_schedule(script: &[u8], power: usize) -> Result<Vec<(usize, i32)>> {
    // A damage event (0x25) following a frame check (0x08) carries a
    // percentage. The no-argument event applies the balance. Round the
    // cumulative amount so long multi-hit throws don't lose damage.
    let mut events = Vec::new();
    let mut percent = 0;
    let mut total = 0;
    for (at, w) in script.windows(18).enumerate() {
        if w[..4] != [0x8b, 0, 8, 0x89] || w[6..10] != [0xa5, 1, 2, 0x28] {
            continue;
        }
        let frame = u16::from_be_bytes([w[4], w[5]]) as usize;
        // Some repeated hits test the paired-player state after
        // testing the frame. Both conditions jump to the same failure label.
        let mut code = &script[at + 12..];
        if let [0x8b, 0, 0x15, 0x8b, 0, 2, 0xa5, 1, 2, 0x28, hi, lo, 0x89, 0, 1, 0x2a, _, _, 0x89, 0, 0, 0x28, _, _, tail @ ..] = code
            && [*hi, *lo] == w[10..12]
        {
            code = tail;
        }
        let [0x8b, 0, 0x25, amount @ ..] = code else { continue };
        match amount {
            [0x89, hi, lo, 0x25, 3, 2, ..] => {
                let part = usize::from(u16::from_be_bytes([*hi, *lo]));
                // Taki's flank throw uses 28 + 28 + 50. Limit the last
                // installment to the damage still left in the power record.
                ensure!(part <= 100, "invalid throw weight");
                percent = (percent + part).min(100);
            }
            [0x25, 3, 1, ..] => percent = 100,
            _ => continue,
        }
        ensure!(percent <= 100 && frame <= 600, "invalid throw damage command");
        let new = percent * power / 100;
        if new > total {
            events.push((frame, (new - total) as i32));
        }
        total = new;
    }
    ensure!(percent == 100 && power > 0 && power <= 200, "incomplete throw damage commands");
    Ok(events)
}
impl Throw {
    pub fn read(moves: &[u8], hits: &[u8], power: &[u8], scripts: &Scripts<'_>, selectors: &[(Key, usize)], load: impl Fn(usize) -> Result<Animation>) -> Result<Vec<Self>> {
        let half = |v: &[u8], at: usize| -> Result<usize> { Ok(u16::from_le_bytes(v.get(at..at + 2).context("throw table")?.try_into()?) as usize) };
        let actions = moves.as_chunks::<96>().0;
        let contact = |row: usize| {
            let off = half(actions.get(row)?, 88).ok()? * 96;
            hits.get(off..off + 96)
        };
        let reach = |row| contact(row).filter(|r| half(r, 50).is_ok_and(|m| m & 0x80 != 0));
        let first = (0..actions.len()).find(|&j| reach(j).is_some()).context("missing throw reach")?;
        let read = |start: usize, row: usize, keys: Vec<Key>, escape: u8, floor: Option<super::ground::FloorCatch>| -> Result<Self> {
            let contact = contact(start).context("missing grab hit record")?;
            let mask = u32::from_le_bytes(contact[..4].try_into()?);
            let active = half(contact, 54)?..=half(contact, 56)?;
            let id = half(actions.get(row).context("invalid throw row")?, 88)?;
            let script = scripts.get(row)?;
            let mut clips = script.windows(12).filter(|a| a[..4] == [0x8b, 0, 0x1a, 0x8b] && a[6] == 0x8b && a[9..] == [0x25, 3, 3]);
            // Ground captures can branch on the victim's lying pose.
            let args = if floor.is_some_and(|f| f.prone_side == 0) { clips.next_back() } else { clips.next() }.context("missing paired animation")?;
            let victim = u16::from_be_bytes([args[7], args[8]]) as usize;
            let pair = [load(half(moves, row * 96)?)?, load(victim)?];
            let damage = if id == 0xffff && floor.is_some() {
                // These pairs have no throw-power record. The initial
                // strike already did damage. A later fixed event is optional.
                script
                    .windows(21)
                    .filter_map(|w| {
                        if w[..4] == [0x8b, 0, 8, 0x89] && w[6..10] == [0xa5, 1, 2, 0x28] && w[12..16] == [0x8b, 0, 0x25, 0x89] && w[18..] == [0x25, 3, 2] {
                            let frame = usize::from(u16::from_be_bytes([w[4], w[5]]));
                            let value = i32::from(u16::from_be_bytes([w[16], w[17]]));
                            return (frame < pair[0].ticks && (1..=200).contains(&value)).then_some((frame, value));
                        }
                        None
                    })
                    .collect()
            } else {
                amount_schedule(script, half(power, 2 * id.checked_sub(0x1000).context("throw power index")?)?)?
            };
            let reach = load(half(moves, start * 96)?)?;
            ensure!(!active.is_empty() && *active.end() < reach.ticks, "invalid grab window");
            Ok(Self { release: None, low: half(contact, 50)? == 0x82, row, chains: Vec::new(), start, reach, mask, active, pair, damage, keys, escape, floor, capture: None })
        };
        let mut throws = Vec::new();
        // Order the shared pairs like reaction::direction (+X, -X, rear)
        // in the victim's local space. Necrid has another pair before A+G.
        let [a, left, right, rear] = catch_rows(scripts.get(actions.len() + 1245)?)?;
        let [b, l, r, back] = catch_rows(scripts.get(actions.len() + 1246)?)?;
        ensure!([left, right, rear] == [l, r, back], "inconsistent side throws");
        for (row, hand) in [(a, 0), (b, 1), (left, 0), (right, 0), (rear, 0)] {
            ensure!(row < actions.len(), "invalid throw destination");
            throws.push(read(first + hand, row, Vec::new(), 1 << hand, None).with_context(|| format!("catch {row}"))?);
        }
        // Command reaches dispatch the paired action via a local branch.
        // Keep keys for the same reach together and reject non-pair branches.
        let kick = kick_guard(scripts.get(actions.len() + 1043)?);
        for start in first + 2..actions.len() {
            let Some(contact) = reach(start) else { continue };
            let mut keys: Vec<_> = selectors.iter().filter_map(|&(key, n)| (n == start).then_some(key)).collect();
            // A stance reach can also dispatch one of the regular paired
            // throws. The reach still has its own animation and active ticks.
            if kick == Some(start) {
                keys.push(Key { direction: 5, buttons: 12, motion: super::commands::Motion::Standing });
            }
            let direct = keys.first().map(|k| k.buttons);
            let code = scripts.get(start)?;
            let stance = stance_pair(code).filter(|&row| actions.get(row).is_some_and(|a| half(a, 88).is_ok_and(|id| (0x1002..0x1100).contains(&id))));
            let row = if let Some(row) = stance {
                row
            } else if half(contact, 50)? == 0x82 {
                let row = low_catch(code, rear).context("missing low catch branch")?;
                ensure!(row < actions.len(), "invalid low catch");
                row
            } else {
                let Some(row) = code.windows(6).find_map(|w| {
                    if w[0] != 0x8b || w[3..] != [0x25, 7, 1] {
                        return None;
                    }
                    let n = usize::from(u16::from_be_bytes([w[1], w[2]]));
                    (0x1002..0x1100).contains(&half(actions.get(n)?, 88).ok()?).then_some(n)
                }) else {
                    continue;
                };
                row
            };
            let id = half(&actions[row], 88)?;
            let chained = continuations(scripts.get(row)?).next().is_some();
            if direct.is_none() && stance.is_none() && (!matches!(id, 0x1002 | 0x1006) && !chained || half(contact, 50)? != 0x81) {
                continue;
            }
            let b_grab = direct.map_or_else(
                || {
                    if stance.is_some() {
                        code.windows(9)
                            .find_map(|w| match w {
                                [0x8b, 0, 15, 0x8b, 0, hand @ (1 | 2), 0x25, 20, 2] => Some(*hand == 2),
                                _ => None,
                            })
                            .unwrap_or(id == 0x1006)
                    } else {
                        id == 0x1006 || id == 0x100c
                    }
                },
                |buttons| buttons & 2 != 0,
            );
            let escape = if b_grab { 2 } else { 1 };
            let mut throw = read(start, row, keys, escape, None).with_context(|| format!("special {start} -> {row}"))?;
            // Ivy's rising weapon strike has a normal damage window
            // plus a paired contact. In US Practice it strikes a standing
            // target (296 -> 157). Only catch an airborne defender.
            if half(contact, 50)? == 0xc9 && half(contact, 58)? != 0 {
                throw.keys.clear();
                throw.capture = Some(Capture { air: true, range: u16::MAX, direction: 0 });
            }
            throws.push(throw);
        }
        // Voldo shortens the rush by releasing both buttons in the
        // opening frames. The shorter reach keeps the motion clock.
        for id in 5..throws.len() {
            let code = scripts.get(throws[id].start)?;
            let release = super::routes::action_links(code, true, false).find_map(|mut link| {
                if link.trigger != super::routes::Trigger::ReleasedAll || !link.carry || !matches!(link.button, 9 | 10) {
                    return None;
                }
                link.row = throws.iter().position(|other| other.reach_for(link.row) && other.row == throws[id].row)?;
                Some(link)
            });
            throws[id].release = release;
        }
        // A clean hit may lead to one throw or to a directional throw
        // followed by its default. Leave other multi-way selectors alone.
        for start in 0..actions.len() {
            let Some(hit) = contact(start) else { continue };
            if half(hit, 58)? == 0 {
                continue;
            }
            let code = scripts.get(start)?;
            if half(hit, 50)? & 0x20 != 0 {
                for floor in super::ground::FloorCatch::read(code) {
                    throws.push(read(start, floor.row, Vec::new(), 0, Some(floor)).with_context(|| format!("floor throw {start} -> {}", floor.row))?);
                }
            }
            if half(hit, 50)? & 0x80 != 0 {
                continue;
            }
            let mut calls = code.windows(6).enumerate().filter_map(|(at, w)| {
                if w[0] != 0x8b || w[3..] != [0x25, 7, 1] {
                    return None;
                }
                let n = usize::from(u16::from_be_bytes([w[1], w[2]]));
                (0x1002..0x1100).contains(&half(actions.get(n)?, 88).ok()?).then_some((at, n))
            });
            let Some((at, row)) = calls.next() else { continue };
            let Some(first) = Capture::read(&code[at.saturating_sub(280)..at]) else { continue };
            let fallback = if let Some((end, other)) = calls.next() {
                if calls.next().is_some() || first.direction == 0 || at + 7 > end {
                    continue;
                }
                let Some(second) = Capture::read(&code[at + 7..end]) else { continue };
                if second.direction != 0 || second.range != first.range {
                    continue;
                }
                Some((other, second))
            } else {
                None
            };
            for (target, condition) in std::iter::once((row, first)).chain(fallback) {
                ensure!((1..=10000).contains(&condition.range), "invalid hit throw range");
                let mut paired = read(start, target, Vec::new(), 0, None).with_context(|| format!("hit throw {start} -> {target}"))?;
                paired.capture = Some(condition);
                throws.push(paired);
            }
        }
        let mut n = 0;
        while n < throws.len() {
            let row = throws[n].row;
            for mut c in continuations(scripts.get(row)?) {
                let Some(action) = actions.get(c.kind) else { continue };
                if c.kind <= row || !(0x1002..0x1100).contains(&half(action, 88)?) {
                    continue;
                }
                let dest = if let Some(id) = throws.iter().position(|t| t.row == c.kind) {
                    id
                } else {
                    let start = throws[n].start;
                    let next = read(start, c.kind, Vec::new(), 0, None).with_context(|| format!("throw chain {row} to {}", c.kind))?;
                    throws.push(next);
                    throws.len() - 1
                };
                c.kind = dest;
                throws[n].chains.push(c);
            }
            n += 1;
        }
        Ok(throws)
    }
    fn catch(&self, kind: usize, side: usize) -> (usize, u8) {
        match side {
            3 => (4, 0),
            1 | 2 if !self.low => (1 + side, self.escape),
            _ => (kind, self.escape),
        }
    }
    pub(super) fn reach_for(&self, row: usize) -> bool {
        self.start == row && self.capture.is_none() && self.floor.is_none()
    }
    pub(super) fn resolve(throws: &[Self], key: Key) -> Option<usize> {
        throws.iter().position(|t| t.keys.contains(&key)).or(match key.buttons {
            9 => Some(0),
            10 => Some(1),
            _ => None,
        })
    }
}

#[derive(Clone)]
pub(super) struct Pair {
    follow: Follow,
    attacker: usize,
    kind: usize,
    escape: u8,
    yaw: f32,
    origin: Vec3,
    tick: usize,
    total: i32,
}
impl Pair {
    // Pick a route from the attacker's existing RNG state, which is stable
    // during capture. Feed its relative directions through Follow::read, so
    // the CPU has exactly the same timing and break windows as a controller.
    pub(super) fn continuation(&self, seat: usize, actor: &super::Actor, seed: u32, profile: usize) -> Option<Pad> {
        if self.attacker != seat || self.follow.pending.is_some() || seed % 100 >= 10 + 10 * profile as u32 {
            return None;
        }
        let chains = &actor.style.throws[self.kind].chains;
        if chains.is_empty() {
            return None;
        }
        let chain = &chains[(seed as usize / 100) % chains.len()];
        let end = chain.from.max(chain.dirs.len());
        if end > chain.until {
            return None;
        }
        let index = self.tick.checked_sub(end + 1 - chain.dirs.len())?;
        let &dir = chain.dirs.get(index)?;
        let mut pad =
            Pad { left: matches!(dir, 1 | 4 | 7), right: matches!(dir, 3 | 6 | 9), down: dir <= 3, up: dir >= 7, buttons: if self.tick == end { chain.buttons } else { 0 }, ..Default::default() };
        if -self.yaw.sin() < 0. {
            std::mem::swap(&mut pad.left, &mut pad.right);
        }
        Some(pad)
    }
    pub(super) fn hash_fields(&self) -> impl std::hash::Hash {
        (self.attacker, self.kind, self.escape, self.yaw.to_bits(), self.origin.to_array().map(f32::to_bits), self.tick, self.total, self.follow.clone())
    }
}
const BREAK_TICKS: usize = 7;
impl Fight {
    /// Normalized time in the paired clips. Keep the lens and turn
    /// continuous across side swaps and finish on the gameplay camera.
    pub fn throw_phase(&self) -> Option<f32> {
        let p = self.pair.as_ref()?;
        let pair = &self.actors[p.attacker].style.throws[p.kind].pair;
        Some(p.tick.saturating_sub(1) as f32 / (pair[0].ticks.max(pair[1].ticks) - 1).max(1) as f32)
    }
    pub(super) fn escape_window(&self, seat: usize) -> Option<(usize, u8)> {
        let p = self.pair.as_ref()?;
        (p.attacker != seat && p.tick < BREAK_TICKS && p.escape != 0).then_some((p.tick, p.escape))
    }
    pub(super) fn begin_guest_grab(&mut self, kind: usize, side: usize) {
        let (chosen, escape) = self.actors[0].style.throws[kind].catch(kind, side);
        self.training = true;
        self.start_pair(0, chosen, escape, 0);
    }
    pub(super) fn shift_pair(&mut self, delta: Vec3) {
        if let Some(p) = &mut self.pair {
            p.origin += delta.with_y(0.);
        }
        for body in &mut self.actors {
            body.position += delta.with_y(0.);
            body.elevation += delta.y;
        }
    }
    pub(super) fn try_grab(&mut self, input: [Pad; 2], previous: &[Option<super::collision::Pose>; 2]) {
        let mut attempts = [None; 2];
        for (i, p) in self.actors.iter().enumerate() {
            let Action::Reach(kind) = p.action else { continue };
            if !p.style.throws[kind].active.contains(&p.frame) {
                continue;
            }
            let target = &self.actors[1 - i];
            let to = target.position - p.position;
            if target.life > 0
                && p.life > 0
                && !target.airborne()
                && !target.downed()
                && (target.action == Action::Crouch) == p.style.throws[kind].low
                && to.dot(Vec3::new(p.yaw.sin(), 0., p.yaw.cos())) > 0.
                && super::collision::contact(p, target, p.style.throws[kind].mask, [previous[i].as_ref(), previous[1 - i].as_ref()]).is_some()
            {
                let side = super::reaction::direction(target.yaw + target.pose().pose.yaw, to);
                attempts[i] = Some(p.style.throws[kind].catch(kind, side));
            }
        }
        if attempts == [None; 2] {
            return;
        }
        let i = usize::from(attempts[0].is_none());
        let Some((kind, escape)) = attempts[i] else { return };
        if attempts[1 - i].is_some() || input[1 - i].buttons & escape != 0 {
            self.break_hold();
            return;
        }
        self.start_pair(i, kind, escape, 0);
    }
    pub(super) fn hit_throw(&self, i: usize, row: usize) -> Option<usize> {
        let target = &self.actors[1 - i];
        let to = target.position - self.actors[i].position;
        if target.downed() {
            let actor = &self.actors[i];
            return actor.style.throws.iter().position(|t| t.start == row && t.floor.is_some_and(|c| c.matches(actor, target)));
        }
        if super::reaction::direction(target.yaw, to) != 0 {
            return None;
        }
        let actor = &self.actors[i];
        let distance = to.length() * 1000.;
        actor.style.throws.iter().position(|t| {
            t.start == row && t.capture.as_ref().is_some_and(|c| c.air == target.airborne() && distance <= f32::from(c.range) && super::routes::matches_dir(c.direction, actor.input.direction))
        })
    }
    pub(super) fn start_pair(&mut self, i: usize, kind: usize, escape: u8, total: i32) {
        let pair = &self.actors[i].style.throws[kind].pair;
        let root = pair[0].sample(0).pose.root;
        let yaw = if matches!(kind, 2..=4) {
            // Side and rear pairs start in the victim's reference frame.
            // Preserve the line of contact instead of moving the victim
            // around or through the attacker when the catch connects.
            let local = pair[1].sample(0).pose.root - root;
            let world = self.actors[1 - i].position - self.actors[i].position;
            world.x.atan2(world.z) - local.x.atan2(local.z)
        } else {
            self.actors[i].yaw + std::f32::consts::PI
        };
        let origin = self.actors[i].position - Quat::from_rotation_y(yaw) * Vec3::new(root.x, 0., root.z);
        self.actors[i].set(Action::Throwing);
        self.actors[1 - i].set(Action::Thrown);
        for actor in &mut self.actors {
            actor.queue = None;
            actor.swing.clear();
        }
        self.pair = Some(Pair { follow: Follow::default(), attacker: i, kind, escape, yaw, origin, tick: 0, total });
        self.advance_pair(Default::default());
    }
    fn break_hold(&mut self) {
        self.pair = None;
        for p in &mut self.actors {
            p.set(Action::Hurt);
            p.paired = None;
            p.queue = None;
        }
        self.freeze = 3;
    }
    pub(super) fn advance_pair(&mut self, input: [Pad; 2]) {
        let Some(pair) = &mut self.pair else {
            return;
        };
        let i = pair.attacker;
        let tick = pair.tick;
        if tick < BREAK_TICKS && input[1 - i].buttons & pair.escape != 0 {
            self.break_hold();
            return;
        }
        let throws = &self.actors[i].style.throws;
        if self.result.is_none()
            && let Some(next) = pair.follow.read(input[i], -pair.yaw.sin(), tick, &throws[pair.kind].chains)
        {
            let root = throws[next].pair[0].sample(0).pose.root.with_y(0.);
            pair.origin = self.actors[i].position - Quat::from_rotation_y(pair.yaw) * root;
            pair.tick = 0;
            pair.escape = 0;
            pair.kind = next;
            pair.follow = Follow { buttons: input[i].buttons, ..Default::default() };
        }
        let tick = pair.tick;
        let throw = &throws[pair.kind];
        if tick >= throw.pair[0].ticks && tick >= throw.pair[1].ticks {
            // Face the opponent after a side swap. Preserve the outgoing
            // orientation in the first recovery pose in the new coordinate system.
            let axis = self.actors[1].position - self.actors[0].position;
            for (n, p) in self.actors.iter_mut().enumerate() {
                let toward = if n == 0 { axis } else { -axis };
                if n != i && p.pose().pose.root.y < 0.45 {
                    p.rise_after_throw();
                } else {
                    p.set(Action::Recover);
                }
                let yaw = toward.x.atan2(toward.z);
                if let Some(last) = &mut p.prev {
                    last.pose.yaw = (last.pose.yaw + p.yaw - yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                }
                p.yaw = yaw;
                p.paired = None;
            }
            self.pair = None;
            return;
        }
        let release = tick + 1 >= throw.pair[1].ticks;
        let frames = throw.pair.each_ref().map(|motion| motion.sample(tick));
        let damage = throw.damage.iter().filter(|(frame, _)| *frame == tick).map(|(_, d)| *d).sum::<i32>();
        let mut pos = frames.each_ref().map(|frame| {
            let root = frame.pose.root;
            pair.origin + Quat::from_rotation_y(pair.yaw) * Vec3::new(root.x, 0., root.z)
        });
        // Move the pair as a unit at walls. A throw must not stretch the
        // grapple because one actor reached the edge before the other.
        for n in 0..2 {
            let before = pos[n];
            let mut after = before;
            let prior = self.actors[i ^ n].position;
            // An external arena applies its own correction to both roles.
            if !self.arena.external() && self.arena.constrain(prior, &mut after).is_none() && (self.training || n == 0) {
                after = prior;
            }
            pair.origin += after - before;
            for point in &mut pos {
                *point += after - before;
            }
        }
        for (n, frame) in frames.into_iter().enumerate() {
            let actor = &mut self.actors[i ^ n];
            actor.position = pos[n];
            actor.elevation = self.arena.height(pos[n]).unwrap_or(actor.elevation);
            actor.yaw = pair.yaw;
            actor.frame = tick;
            actor.paired = Some(frame);
        }
        if damage > 0 && self.result.is_none() {
            pair.total += damage;
            let victim = &mut self.actors[1 - i];
            if self.training && i == 0 {
                self.last_damage = damage;
                self.last_percent = 100;
                self.combo_damage = pair.total;
            }
            victim.life = (victim.life - damage).max(0);
            self.impacts[1 - i] = Some(Impact {
                contact: None,
                pose: victim.pose(),
                world: victim.world(),
                toward_attacker: (pos[0] - pos[1]).normalize_or_zero(),
                level: Level::Unknown,
                damage,
                guarded: false,
                deflected: false,
                age: 0,
            });
        }
        // A lifted victim can pass over a ledge and return. Check for a
        // ring-out at landing or release, never in the middle of a lift.
        if self.result.is_none() && !self.training && self.arena.height(pos[1]).is_none() && (release || (pair.total > 0 && self.actors[1 - i].pose().pose.root.y < 0.38)) {
            self.ring_out[1 - i] = true;
            self.actors[1 - i].life = 0;
        }
        pair.tick += 1;
    }
}
#[cfg(test)]
mod tests {
    use super::super::LIFE;
    use super::*;
    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn burial_continues_the_knockdown_total() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [11, 2], 20)?;
        f.training = true;
        for reverse in [false, true] {
            f.reset();
            f.practice_distance(1.35)?;
            if reverse {
                for a in &mut f.actors {
                    a.position.x *= -1.;
                    a.yaw += std::f32::consts::PI;
                }
            }
            let mut hits = vec![];
            for tick in 0..330 {
                let pad = match tick {
                    0 => Pad { buttons: 1, down: true, left: !reverse, right: reverse, ..Default::default() },
                    91 => {
                        assert!(f.actors[1].downed() && f.actors[1].action == Action::Hurt);
                        Pad { buttons: 3, down: true, ..Default::default() }
                    }
                    _ => Pad::default(),
                };
                f.step([pad, Pad::default()]);
                if let Some(hit) = &f.impacts[1]
                    && hit.age == 0
                {
                    hits.push((hit.damage, f.combo_damage));
                }
            }
            assert_eq!(hits, [(34, 34), (18, 52), (30, 82)]);
            assert!(f.pair.is_none());
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn downed_target_programs_use_the_strike_then_the_pair() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Trial {
            Connect,
            Miss,
            Standing,
            Roll,
            Release,
        }
        use Trial::*;
        for (slot, number, buttons, path, pair, damage) in [(4, 8, 2, &[251][..], 187, 46), (11, 11, 1, &[275, 422], 423, 22), (11, 12, 3, &[399], 190, 48), (11, 12, 6, &[400], 190, 48)] {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            let st = f.actors[0].style.clone();
            let t = &st.guide[3][number - 1];
            for reverse in [false, true] {
                for trial in [Connect, Miss, Standing, Roll, Release] {
                    f.reset();
                    t.position(&mut f)?;
                    assert!(f.actors[1].downed());
                    match trial {
                        Miss => f.practice_distance(3.5)?,
                        Standing => {
                            f.reset();
                            f.practice_distance(1.31)?;
                        }
                        Release if slot != 4 => continue,
                        Connect | Release | Roll => {}
                    }
                    if reverse {
                        for a in &mut f.actors {
                            a.position.x *= -1.;
                            a.yaw += std::f32::consts::PI;
                        }
                    }
                    let mut rows = vec![];
                    let mut paired = None;
                    for (j, mut p) in t.inputs.iter().copied().chain(std::iter::repeat_n(Pad::default(), 240)).enumerate() {
                        if p.buttons != 0 {
                            p.buttons = buttons;
                        }
                        if trial == Release && j > 0 {
                            p = Pad::default();
                        }
                        if reverse {
                            std::mem::swap(&mut p.left, &mut p.right);
                        }
                        let roll = trial == Roll && j == 0;
                        f.step([p, Pad { left: roll && reverse, right: roll && !reverse, ..Default::default() }]);
                        if let Some(row) = f.actors[0].motion_rows()[0]
                            && rows.last() != Some(&row)
                        {
                            rows.push(row);
                        }
                        if let Some(active) = &f.pair {
                            assert_eq!(active.attacker, 0);
                            paired = Some(st.throws[active.kind].row);
                        }
                    }
                    assert!(f.pair.is_none());
                    assert_eq!(paired, (trial == Connect).then_some(pair), "{slot} {number} trial {trial:?}");
                    if trial == Connect {
                        assert_eq!(rows, path);
                        assert_eq!(f.combo_damage, damage);
                    } else if trial == Miss {
                        assert_eq!(f.combo_damage, 0);
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn practice_chords_hold_release_and_chain_into_their_pairs() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for (slot, index, reaches, pairs) in [
            (2, 6, &[172][..], &[180][..]),
            (4, 5, &[457], &[183]),
            (4, 8, &[453, 454], &[185]),
            (4, 9, &[453], &[185]),
            (4, 10, &[455, 456], &[186]),
            (4, 11, &[455], &[186]),
            (7, 5, &[183], &[189, 191, 192]),
            (7, 6, &[184], &[188, 190]),
        ] {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            let style = f.actors[0].style.clone();
            let entry = &style.guide[3][index];
            for reverse in [false, true] {
                f.reset();
                entry.position(&mut f)?;
                if reverse {
                    for actor in &mut f.actors {
                        actor.position.x *= -1.;
                        actor.yaw += std::f32::consts::PI;
                    }
                }
                let mut observed = vec![];
                let mut caught = vec![];
                for mut pad in entry.inputs.iter().copied().chain(std::iter::repeat_n(Pad::default(), 240)) {
                    if reverse {
                        std::mem::swap(&mut pad.left, &mut pad.right);
                    }
                    f.step([pad, Pad::default()]);
                    if let Action::Reach(i) = f.actors[0].action {
                        observed.push(style.throws[i].start);
                    }
                    if let Some(p) = &f.pair {
                        caught.push(style.throws[p.kind].row);
                    }
                }
                observed.dedup();
                caught.dedup();
                assert_eq!(observed, reaches, "{} reverse={reverse}", entry.name);
                assert_eq!(caught, pairs, "{} reverse={reverse}", entry.name);
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn low_grabs_take_the_crouching_branch_only() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for (slot, forward, tick, first) in [(11, false, 14, 184), (11, true, 37, 184), (22, true, 14, 181)] {
            let mut f = Fight::on_stage(&root, [slot, slot], 20)?;
            f.training = true;
            for attacker in 0..2 {
                for hand in 0..2 {
                    for crouch in [false, true] {
                        f.reset();
                        f.practice_distance(0.8)?;
                        let mut caught = None;
                        for t in 0..54 {
                            let mut pads = [Pad::default(); 2];
                            if t < 3 {
                                pads[attacker] = Pad { buttons: 9 + hand, down: true, right: forward && attacker == 0, left: forward && attacker == 1, ..Default::default() };
                            }
                            if crouch {
                                pads[1 - attacker] = Pad { down: true, buttons: 8, ..Default::default() };
                            }
                            f.step(pads);
                            if let Some(pair) = &f.pair {
                                assert_eq!(pair.attacker, attacker);
                                caught = Some((t, f.actors[attacker].style.throws[pair.kind].row));
                                break;
                            }
                        }
                        assert_eq!(caught, crouch.then_some((tick, first + hand as usize)), "{slot} {forward} {hand} {attacker}");
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn reject_partial_ambiguous_and_misdirected_catch_tables() {
        let mut code = vec![];
        for side in [0, 2, 3, 1, 0] {
            let end = code.len() as u8 + 19;
            code.extend_from_slice(&[0x8b, 0, 0x2a, 0x8b, 0, side, 0xa5, 1, 2, 0x28, 0, end, 0x8b, 0, 61 + side, 0x25, 7, 1, 8]);
        }
        assert_eq!(catch_rows(&code).unwrap(), [61, 64, 62, 63]);
        assert!(catch_rows(&code[..75]).is_err());
        code[14] += 1;
        assert!(catch_rows(&code).is_err());
        code[14] -= 1;
        code[10] = 1;
        assert!(catch_rows(&code).is_err());
    }

    #[test]
    #[ignore = "requires an exported US disc in OK_SC2"]
    fn practice_grabs_play_the_selected_pair_on_either_side() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut trials = 0;
        for slot in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            let style = f.actors[0].style.clone();
            if slot == 16 {
                // US Necrid in Practice. 167 -> 172 (A+G), 168 -> 176 (B+G).
                assert_eq!([style.throws[0].row, style.throws[1].row], [172, 176]);
            }
            for entry in style.guide.iter().flatten() {
                let kind = match entry.command.as_str() {
                    "Approach enemy [A+G]" => 0,
                    "Approach enemy [B+G]" => 1,
                    s if s.starts_with("Approach enemy from the left") => 2,
                    s if s.starts_with("Approach enemy from the right") => 3,
                    s if s.starts_with("Approach enemy from behind") => 4,
                    _ => continue,
                };
                for reverse in [false, true] {
                    f.reset();
                    entry.position(&mut f)?;
                    if reverse {
                        for actor in &mut f.actors {
                            actor.position.x *= -1.;
                            actor.yaw += std::f32::consts::PI;
                        }
                    }
                    for p in entry.inputs.iter().copied().chain(std::iter::repeat_n(Pad::default(), 40)) {
                        let before = f.actors[1].position - f.actors[0].position;
                        f.step([p, Pad::default()]);
                        if let Some(pair) = &f.pair {
                            let victim = &f.actors[1];
                            let after = victim.position - f.actors[0].position;
                            assert_eq!(pair.kind, kind, "slot {slot} {}", entry.command);
                            assert!(after.normalize().dot(before.normalize()) > 0.95, "slot {slot} {kind} {before} -> {after}");
                            let actual = super::super::reaction::direction(victim.yaw + victim.pose().pose.yaw, after);
                            assert_eq!(actual, kind.saturating_sub(1), "slot {slot} {kind}");
                            break;
                        }
                    }
                    assert!(f.pair.is_some(), "missed {slot} {}", entry.command);
                    trials += 1;
                }
            }
        }
        assert_eq!(trials, 202);
        Ok(())
    }

    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn two_front_throws_use_matching_motion_and_damage() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        let [a, b, ..] = f.actors[0].style.throws.as_slice() else { panic!("front throws") };
        assert_eq!(a.damage, [(29, 30), (73, 30)]);
        assert_eq!(b.damage, [(36, 18), (56, 18), (75, 24)]);
        for seat in 0..2 {
            for buttons in [9, 10] {
                f.reset();
                f.practice_distance(1.)?;
                let mut connected = false;
                let mut events = Vec::new();
                for t in 0..260 {
                    let mut input = [Pad::default(); 2];
                    if t == 0 {
                        input[seat].buttons = buttons;
                    }
                    f.step(input);
                    if let Some(pair) = &f.pair {
                        assert_eq!(pair.attacker, seat);
                        assert_eq!(f.actors[seat].action, Action::Throwing);
                        assert_eq!(f.actors[1 - seat].action, Action::Thrown);
                        assert!(f.actors.iter().all(|p| p.position.is_finite() && p.pose().pose.root.is_finite()));
                        connected = true;
                    }
                    if let Some(hit) = &f.impacts[1 - seat]
                        && hit.age == 0
                    {
                        events.push((f.actors[seat].frame, hit.damage));
                    }
                }
                assert!(connected && f.pair.is_none());
                assert_eq!(events, f.actors[seat].style.throws[(buttons - 9) as usize].damage);
                assert_eq!(f.actors[seat].life, LIFE);
            }
        }
        Ok(())
    }
    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn break_crouch_whiff_and_reset() {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20).unwrap();
        f.training = true;
        for (distance, defense) in [(3., Pad::default()), (1., Pad { buttons: 8, down: true, ..Default::default() }), (1., Pad { buttons: 1, ..Default::default() })] {
            f.reset();
            f.practice_distance(distance).unwrap();
            for t in 0..80 {
                let defender = if defense.buttons == 1 && t != 16 { Pad::default() } else { defense };
                f.step([Pad { buttons: if t == 0 { 9 } else { 0 }, ..Default::default() }, defender]);
            }
            assert!(f.pair.is_none() && f.actors.iter().all(|p| p.paired.is_none() && p.life == LIFE));
        }
        f.reset();
        f.practice_distance(1.).unwrap();
        for t in 0..25 {
            f.step([Pad { buttons: if t == 0 { 10 } else { 0 }, ..Default::default() }, Pad::default()]);
        }
        assert!(f.pair.is_some());
        f.reset();
        assert!(f.pair.is_none() && f.actors.iter().all(|p| p.paired.is_none()));
    }
    #[test]
    #[ignore = "uses a US pack in OK_SC2"]
    fn all_throw_pairs_complete() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for slot in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            for kind in 0..2 {
                f.reset();
                f.practice_distance(0.95)?;
                let mut events = Vec::new();
                for t in 0..700 {
                    f.step([Pad { buttons: if t == 0 { 9 + kind } else { 0 }, ..Default::default() }, Pad::default()]);
                    if let Some(hit) = &f.impacts[1]
                        && hit.age == 0
                    {
                        events.push((f.actors[0].frame, hit.damage));
                    }
                    if f.pair.as_ref().is_some_and(|p| p.tick == 1) {
                        let [attacker, victim] = &f.actors;
                        let arms = attacker.pose().joint_matrices(&attacker.style.rig, attacker.world())?;
                        let chest = victim.pose().joint_matrices(&victim.style.rig, victim.world())?[2].w_axis;
                        let gap = arms[7].w_axis.distance(chest).min(arms[11].w_axis.distance(chest));
                        assert!(gap < 0.78, "throw begins facing away, {slot}/{kind} gap {gap}");
                    }
                    if t > 30 && f.pair.is_none() {
                        break;
                    }
                }
                let throw = &f.actors[0].style.throws[kind as usize];
                assert_eq!(events, throw.damage, "slot {slot} hand {kind}");
                assert!(f.pair.is_none());
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn rising_weapon_contact_uses_the_standing_reaction() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [6, 2], 20)?;
        fight.training = true;
        for facing in [1., -1.] {
            fight.reset();
            fight.practice_distance(0.775)?;
            for a in &mut fight.actors {
                a.position.x *= facing;
                a.yaw *= facing;
            }
            let mut contacts = vec![];
            for tick in 0..65 {
                let p = if tick < 4 { Pad { up: true, buttons: 6, ..Default::default() } } else { Pad::default() };
                fight.step([p, Pad::default()]);
                assert!(fight.pair.is_none());
                if let Some(hit) = &fight.impacts[1]
                    && hit.age == 0
                {
                    contacts.push((fight.actors[0].motion_rows()[0], fight.actors[1].motion_rows()[1], hit.damage));
                }
            }
            assert_eq!(contacts, [(Some(296), Some(157), 28)]);
        }
        Ok(())
    }
    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn flanks_rear_special_and_escape_windows() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        for (yaw, kind) in [(0., 3), (std::f32::consts::PI, 2), (std::f32::consts::FRAC_PI_2, 4)] {
            for hand in 0..2 {
                f.reset();
                f.practice_distance(0.75)?;
                f.actors[0].set(Action::Reach(hand));
                f.actors[0].frame = *f.actors[0].style.throws[hand].active.start();
                f.actors[1].yaw = yaw;
                f.try_grab(Default::default(), &[None, None]);
                assert_eq!(f.pair.as_ref().map(|p| p.kind), Some(kind), "yaw {yaw}, hand {hand}");
                let break_button = 1 << hand;
                assert_eq!(f.escape_window(1).map(|p| p.1), (kind != 4).then_some(break_button));
                assert!(f.escape_window(0).is_none());
                for tick in 1..=7 {
                    f.step([Pad::default(), Pad { buttons: if tick == 6 { break_button } else { 0 }, ..Default::default() }]);
                }
                assert_eq!(f.pair.is_none(), kind != 4);
            }
        }
        let mut f = Fight::on_stage(&root, [2, 0], 20)?;
        f.training = true;
        f.practice_distance(0.95)?;
        // Taki's forward, forward+B+G reach calls her special front pair.
        for t in 0..36 {
            f.step([Pad { right: matches!(t, 0 | 2), buttons: if t == 2 { 10 } else { 0 }, ..Default::default() }, Pad::default()]);
            if f.pair.is_some() {
                break;
            }
        }
        assert_eq!(f.pair.as_ref().map(|p| p.kind), Some(5));
        for t in 1..=7 {
            f.step([Pad::default(), Pad { buttons: if t == 7 { 2 } else { 1 }, ..Default::default() }]);
        }
        assert!(f.pair.is_some());
        let mut phase = 0.;
        for _ in 0..600 {
            let Some(current) = f.throw_phase() else { break };
            assert!(current >= phase && current <= 1.);
            phase = current;
            f.step(Default::default());
        }
        assert_eq!(phase, 1.);
        assert_eq!(f.combo_damage, 60);
        assert!(f.pair.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn quarter_circle_reaches_start_from_live_inputs() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for (slot, buttons, row) in [(7, 9, 189), (7, 10, 188), (14, 10, 177)] {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            f.practice_distance(0.95)?;
            for tick in 0..48 {
                let input = Pad { down: tick < 2, right: (1..=2).contains(&tick), buttons: if tick == 2 { buttons } else { 0 }, ..Default::default() };
                f.step([input, Pad::default()]);
                if f.pair.is_some() {
                    break;
                }
            }
            let list = &f.actors[0].style.throws;
            assert_eq!(f.pair.as_ref().map(|p| list[p.kind].row), Some(row), "slot {slot} buttons {buttons}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn chain_windows_advance_both_clips_and_expire() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for (slot, row, expected) in [(5, 175, 176), (7, 188, 190), (7, 189, 191), (14, 177, 178)] {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            let list = &f.actors[0].style.throws;
            let id = list.iter().position(|t| t.row == row).with_context(|| format!("slot {slot} missing {row}"))?;
            let c = list[id].chains[0];
            assert_eq!(list[c.kind].row, expected);
            f.start_pair(0, id, 0, 0);
            let mut missed = f.clone();
            let mut cpu = f.clone();
            cpu.cpu_profile(9);
            let mut replay = cpu.clone();
            for tick in 1..=c.switch {
                let mut pad = Pad::default();
                if tick > c.from
                    && let Some(&d) = c.dirs.get(tick - c.from - 1)
                {
                    pad.left = matches!(d, 1 | 4);
                    pad.right = matches!(d, 3 | 6);
                    pad.down = d <= 3;
                    if tick == c.from + c.dirs.len() {
                        pad.buttons = c.buttons;
                    }
                }
                f.step([pad, Pad::default()]);
                missed.step(Default::default());
                let p = cpu.cpu(0);
                let q = replay.cpu(0);
                cpu.step([p, Pad::default()]);
                replay.step([q, Pad::default()]);
            }
            assert_eq!(f.pair.as_ref().map(|p| p.kind), Some(c.kind), "slot {slot} row {row}");
            assert!(f.actors.iter().all(|a| a.paired.is_some() && a.frame == 0));
            assert_ne!(missed.pair.as_ref().map(|p| p.kind), Some(c.kind));
            let next = cpu.pair.as_ref().unwrap().kind;
            assert_ne!(next, id, "CPU failed to chain slot {slot} row {row}");
            assert_eq!(replay.pair.as_ref().unwrap().kind, next);
        }
        Ok(())
    }
    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn every_registered_pair_can_play_to_completion() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut count = 0;
        for slot in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let mut f = Fight::on_stage(&root, [slot, 2], 20)?;
            f.training = true;
            assert!(f.actors[0].style.throws.len() >= 5);
            for kind in 0..f.actors[0].style.throws.len() {
                f.reset();
                let throw = &f.actors[0].style.throws[kind];
                let damage = throw.damage.iter().map(|p| p.1).sum::<i32>();
                let duration = throw.pair[0].ticks.max(throw.pair[1].ticks);
                f.pair = Some(Pair { follow: Follow::default(), attacker: 0, kind, escape: 0, yaw: 0., origin: Vec3::ZERO, tick: 0, total: 0 });
                for _ in 0..=duration {
                    f.advance_pair(Default::default());
                    assert!(f.actors.iter().all(|p| p.position.is_finite() && p.pose().pose.root.is_finite()));
                }
                assert!(f.pair.is_none());
                assert_eq!(f.combo_damage, damage, "slot {slot} catch {kind}");
                count += 1;
            }
        }
        eprintln!("{count} paired throws");
        assert!(count > 110);
        Ok(())
    }

    #[test]
    #[ignore = "uses an exported US disc in OK_SC2"]
    fn mitsurugi_ak_checks_direction_at_contact_on_either_side() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for seat in [0, 1] {
            let mut f = Fight::on_stage(&root, if seat == 0 { [0, 2] } else { [2, 0] }, 20)?;
            f.training = true;
            for (dir, row, damage) in [(0, 188, 58), (-1, 188, 58), (1, 189, 63)] {
                f.reset();
                f.practice_distance(1.7725)?;
                let mut paired = None;
                let mut total = 0;
                for tick in 0..200 {
                    let mut pads = [Pad::default(); 2];
                    let side = if seat == 0 { dir } else { -dir };
                    pads[seat] = Pad { buttons: if tick < 4 { 5 } else { 0 }, left: side < 0 && tick >= 4, right: side > 0 && tick >= 4, ..Default::default() };
                    f.step(pads);
                    if let Some(p) = &f.pair {
                        paired = Some(f.actors[seat].style.throws[p.kind].row);
                    }
                    if let Some(hit) = &f.impacts[1 - seat]
                        && hit.age == 0
                    {
                        total += hit.damage;
                    }
                }
                assert_eq!((paired, total), (Some(row), damage), "P{} direction {dir}", seat + 1);
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires OK_SC2"]
    fn mitsurugi_bk_requires_an_unblocked_close_hit() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        for (distance, guard, catches) in [(1.77, false, true), (1.77, true, false), (4., false, false)] {
            f.reset();
            f.practice_distance(distance)?;
            let mut paired = false;
            let mut events = vec![];
            for t in 0..220 {
                f.step([Pad { buttons: if t == 0 { 6 } else { 0 }, ..Default::default() }, Pad { buttons: if guard { 8 } else { 0 }, ..Default::default() }]);
                paired |= f.pair.is_some();
                if let Some(hit) = &f.impacts[1]
                    && hit.age == 0
                    && !hit.guarded
                {
                    events.push(hit.damage);
                }
            }
            assert_eq!(paired, catches);
            if catches {
                assert_eq!(events, [19, 8, 8, 9, 8, 9]);
                assert_eq!(f.combo_damage, 61);
            } else {
                assert!(events.is_empty());
            }
        }
        let mut f = Fight::on_stage(&root, [0, 0], 20)?;
        f.training = true;
        // Both lunges move forward. Start farther apart so the swords
        // meet on their active ticks instead of passing one another.
        f.practice_distance(2.7)?;
        for t in 0..70 {
            f.step([Pad { buttons: if t == 0 { 6 } else { 0 }, ..Default::default() }; 2]);
            assert!(f.pair.is_none());
        }
        assert!(f.actors.iter().all(|p| p.life < LIFE));
        Ok(())
    }
}
