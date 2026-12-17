//! The US OLK group 1 files contain a command directory, timed pad
//! programs and 496-column preference tables. Play inputs through the
//! human controls. The choice of situation and reaction timing are native.
use super::{
    commands::{Input, Motion, GUARD},
    data::{Attack, Level},
    routes::Trigger,
    Action, Actor, Fight, Pad,
};
use anyhow::{ensure, Context, Result};
use ok_soulcalibur2_converter::archive::sections;

const WIDTH: usize = 496;
const PROFILES: usize = 10;

struct Plan {
    inputs: Vec<Pad>,
    weights: [u16; PROFILES],
    chance: u32,
    range: u16,
    startup: u8,
    first: Option<usize>,
}

pub(super) struct Library(Vec<Plan>);

fn pad(word: u16) -> Option<Pad> {
    let dirs = word & 1023;
    if dirs.count_ones() > 1 || word >> 10 > 15 {
        return None;
    }
    let dir = if dirs <= 1 { 5 } else { dirs.trailing_zeros() };
    Some(Pad { left: matches!(dir, 1 | 4 | 7), right: matches!(dir, 3 | 6 | 9), up: dir >= 7, down: dir <= 3, buttons: (word >> 10) as u8, ..Default::default() })
}

fn program(raw: &[u8], state: u16, alternate: bool) -> Option<(Vec<Pad>, u32)> {
    let mut chance = 100;
    let mut words = raw.as_chunks::<4>().0.iter().map(|v| (u16::from_le_bytes([v[0], v[1]]), u16::from_le_bytes([v[2], v[3]])));
    // Skip the parameter types and the four metadata words.
    let (_, 8) = words.next()? else { return None };
    let size = words.by_ref().take(6).position(|pair| pair == (2, 4))?;
    if !(1..=5).contains(&size) {
        return None;
    }
    words.nth(3)?;
    let mut out = vec![];
    match state {
        0 => {}
        1 => out.extend([Pad { buttons: GUARD, down: true, ..Default::default() }; 5]),
        2 => {
            // The run programs assume a direction is already held.
            let mut dir = pad(words.clone().next()?.0)?;
            if !(dir.left || dir.right || dir.down || dir.up) {
                return None;
            }
            dir.buttons = 0;
            out.extend([dir, Pad::default()]);
        }
        _ => return None,
    }
    loop {
        match words.next()? {
            (5, 5) => return (!out.is_empty() && (!alternate || chance != 100)).then_some((out, chance)),
            // A percentage and a forward displacement choose two pad
            // sequences. Only accept distinct, terminated inline branches.
            (6, 5) if chance == 100 => {
                let (percent @ 1..=99, 0) = words.next()? else { return None };
                let (offset @ 2.., 0) = words.next()? else { return None };
                let split = usize::from(offset) - 1;
                if words.clone().nth(split - 1) != Some((5, 5)) || words.len() <= split {
                    return None;
                }
                chance = if alternate {
                    words.nth(split - 1)?;
                    100 - u32::from(percent)
                } else {
                    u32::from(percent)
                };
            }
            (data, 1) => {
                let (ticks, 0) = words.next()? else { return None };
                if !(1..=120).contains(&ticks) || out.len() + usize::from(ticks) > 240 {
                    return None;
                }
                out.extend(std::iter::repeat_n(pad(data)?, usize::from(ticks)));
            }
            // Conditional and recursive scripts need the original
            // branch semantics. Do not play just their first instruction.
            _ => return None,
        }
    }
}

fn half(v: &[u8]) -> usize {
    u16::from_le_bytes([v[0], v[1]]) as usize
}
impl Library {
    pub fn read(bytes: &[u8], commands: &super::commands::Commands, strikes: &[Attack]) -> Result<Self> {
        let parts = sections(bytes);
        let programs = parts.first().context("missing CPU scripts")?;
        let index = parts.get(1).filter(|p| p.len() >= 4).context("missing CPU index")?;
        let weights = parts.get(4).filter(|p| p.len() == 14 * WIDTH * 2).context("missing CPU profiles")?;
        let count = u32::from_le_bytes(index[..4].try_into()?) as usize;
        ensure!(count <= WIDTH && index.len() >= 4 + count * 48, "invalid CPU directory");
        let mut plans = vec![];
        for i in 0..count {
            let entry = &index[4 + 48 * i..];
            let start = half(&entry[2..]) * 4;
            let end = if i + 1 == count { programs.len() } else { half(&entry[50..]) * 4 };
            let raw = programs.get(start..end).context("invalid CPU sequence extent")?;
            let range = half(&entry[40..]) as u16;
            if half(entry) != i || half(&entry[44..]) != 0 || range == 0 || entry[46] == 0 || entry[47] == 0 {
                continue;
            }
            let weights = std::array::from_fn(|p| half(&weights[(WIDTH * p + i) * 2..]) as u16);
            if weights.iter().all(|w| *w == 0) {
                continue;
            }
            for alternate in [false, true] {
                let Some((inputs, chance)) = program(raw, half(&entry[42..]) as u16, alternate) else { continue };
                let mut input = Input::default();
                let Some(key) = inputs.iter().filter_map(|&p| input.read(p, 1.)).find(|k| k.buttons & 7 != 0) else { continue };
                let first = if matches!(key.buttons, 9 | 10) {
                    None
                } else {
                    let Some(id) = commands.resolve(key) else { continue };
                    // A command must really belong to its starting posture.
                    // A generic fallback would attach the wrong reach and timing.
                    if matches!(key.motion, Motion::QuarterForward | Motion::QuarterBack) && !commands.0.iter().any(|&(k, _)| k == key) {
                        continue;
                    }
                    if strikes[id].damage == 0 && !inputs.iter().any(|p| p.buttons != key.buttons && p.buttons & 7 != 0) {
                        continue;
                    }
                    Some(id)
                };
                plans.push(Plan { inputs, weights, chance, range, startup: entry[47], first });
            }
        }
        ensure!(!plans.is_empty(), "no compatible CPU commands");
        Ok(Self(plans))
    }
}

#[derive(Default)]
struct Brain {
    playing: Option<(usize, usize)>,
    recent: [Option<usize>; 2],
    threat: Option<(usize, usize, u32)>,
    seed: u32,
}

impl Brain {
    fn next(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        self.seed
    }
    fn play(&mut self, book: &Library, forward: bool) -> Option<Pad> {
        let (id, tick) = self.playing?;
        let plan = book.0.get(id)?;
        let mut out = *plan.inputs.get(tick)?;
        if !forward {
            std::mem::swap(&mut out.left, &mut out.right);
        }
        self.playing = (tick + 1 < plan.inputs.len()).then_some((id, tick + 1));
        Some(out)
    }
    fn choose(&mut self, actor: &Actor, target: &Actor, distance: u16, profile: usize, close: bool) -> Option<usize> {
        let book = &actor.style.cpu;
        let recent = self.recent;
        let weight = |plan: &Plan| -> u32 {
            let base = u32::from(plan.weights[profile].min(100)) * plan.chance;
            if base == 0 || (distance > plan.range && !close) {
                return 0;
            }
            let Some(i) = plan.first else {
                return if distance <= 1320 && target.action != Action::Crouch { base * if target.action == Action::Guard { 5 } else { 1 } } else { 0 };
            };
            let h = &actor.style.strikes[i];
            if target.action == Action::Crouch && h.level == Level::High {
                return 0;
            }
            let advantage = match (target.action, h.level) {
                (Action::Crouch, Level::Mid) | (Action::Guard, Level::Low) => 3,
                (Action::Hurt, _) if plan.startup <= 16 => 2,
                _ => 1,
            };
            let value = base * advantage;
            if recent.contains(&Some(i)) {
                value / 4
            } else {
                value
            }
        };
        let total: u32 = book.0.iter().map(weight).sum();
        if total == 0 {
            return None;
        }
        let mut roll = self.next() % total;
        let id = book.0.iter().position(|p| {
            let w = weight(p);
            if roll < w {
                true
            } else {
                roll -= w;
                false
            }
        })?;
        self.recent = [book.0[id].first, self.recent[0]];
        Some(id)
    }
    fn react(&mut self, other: &Actor, distance: u16, forward: bool, profile: usize) -> Option<Pad> {
        let hit = match other.action {
            Action::Strike(i) if other.style.strikes[i].damage > 0 && !other.landed => i,
            Action::Reach(_) => usize::MAX,
            _ => {
                self.threat = None;
                return None;
            }
        };
        let roll = match self.threat {
            Some((id, tick, roll)) if id == hit && other.frame >= tick => roll,
            _ => self.next() % 100,
        };
        self.threat = Some((hit, other.frame, roll));
        if roll >= 28 + profile as u32 * 5 || other.frame < 10 - profile / 2 {
            return None;
        }
        if hit == usize::MAX {
            return (distance < 1600).then_some(Pad { down: true, buttons: GUARD, ..Default::default() });
        }
        let attack = &other.style.strikes[hit];
        if distance > 2600 || other.frame > attack.end {
            return None;
        }
        let low = attack.level == Level::Low;
        let mut pad = Pad { buttons: GUARD, down: low, ..Default::default() };
        if roll < profile as u32 * 2 && attack.level != Level::Unknown {
            if other.frame + 5 < attack.start {
                return Some(Pad::default());
            }
            pad.down = false;
            pad.right = forward != low;
            pad.left = !pad.right;
        }
        Some(pad)
    }
}

pub(super) struct Opponents {
    profile: usize,
    brains: [Brain; 2],
}
impl Default for Opponents {
    fn default() -> Self {
        Self { profile: 4, brains: Default::default() }
    }
}

impl Fight {
    /// The interpretation of preference rows as a difficulty ramp is provisional.
    pub fn cpu_profile(&mut self, profile: usize) {
        self.opponents.profile = profile.min(PROFILES - 1);
    }
    pub(super) fn reset_cpu(&mut self) {
        for (i, b) in self.opponents.brains.iter_mut().enumerate() {
            *b = Brain { seed: 0x534332 ^ (self.actors[i].style.owner as u32 * 397) ^ ((i as u32) << 16) ^ u32::from(self.round), ..Default::default() };
        }
    }
    pub fn cpu(&mut self, i: usize) -> Pad {
        let idle = Pad::default();
        let brain = &mut self.opponents.brains[i];
        let profile = self.opponents.profile;
        let me = &self.actors[i];
        let other = &self.actors[1 - i];
        if self.result.is_some() || self.pair.is_some() || matches!(me.action, Action::Reach(_) | Action::Hurt | Action::Repel | Action::Parry | Action::Repelled | Action::Parried | Action::Recover) {
            brain.playing = None;
            return idle;
        }
        if self.freeze > 0 {
            return idle;
        }
        let delta = other.position - me.position;
        let forward = delta.x >= 0.;
        let distance = (delta.length() * 1000.) as u16;
        if let Some(pad) = brain.play(&me.style.cpu, forward) {
            return pad;
        }
        if let Action::Strike(id) = me.action {
            let strike = &me.style.strikes[id];
            if strike.damage == 0 && me.follow.is_none() && me.frame >= 5 {
                let mut choices = strike.links.iter().filter(|l| l.trigger == Trigger::Press && l.button < 8 && (l.from..=l.until).contains(&(me.frame + 1)));
                let count = choices.clone().count();
                if count > 0
                    && let Some(next) = choices.nth(brain.next() as usize % count)
                {
                    return Pad { buttons: next.button, ..idle };
                }
                if me.frame >= 20 {
                    return Pad { buttons: GUARD, ..idle };
                }
            }
            return idle;
        }
        if let Some(pad) = brain.react(other, distance, forward, profile) {
            return pad;
        }
        let approach = Pad { right: forward, left: !forward, ..idle };
        if distance > 3000 && !self.shoe_contact {
            return approach;
        }
        if distance > 1750 && !self.shoe_contact && !brain.next().is_multiple_of(6) {
            return approach;
        }
        if (brain.next() % 12) as usize > profile + 2 {
            return idle;
        }
        let Some(id) = brain.choose(me, other, distance, profile, self.shoe_contact) else { return approach };
        brain.playing = Some((id, 0));
        brain.play(&me.style.cpu, forward).unwrap_or(idle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn xianghua_arcade_chords_and_leaping_strike() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [8, 0], 20)?;
        fight.training = true;
        // The US Arcade CPU played 307 -> 308 -> 309 and 380 against
        // Mitsurugi. Use the actual timed pad programs to reach those rows.
        for (buttons, hold, range, rows, damage) in
            [(3, false, 1.45, &[307, 308, 309][..], &[20, 35][..]), (3, true, 1.45, &[307, 308], &[20, 50]), (6, false, 1.45, &[380], &[]), (6, false, 3.6, &[380], &[45]), (6, false, 5., &[380], &[])]
        {
            fight.reset();
            fight.practice_distance(range)?;
            let chord = Pad { right: buttons == 6, buttons, ..Default::default() };
            let plan = fight.actors[0].style.cpu.0.iter().find(|p| p.inputs.as_slice() == [Pad::default(), chord, Pad::default()]).context("missing Xianghua chord")?;
            let inputs = plan.inputs.clone();
            let mut seen = Vec::new();
            let mut hits = Vec::new();
            for t in 0..130 {
                let pad = if hold && (1..=45).contains(&t) { chord } else { inputs.get(t).copied().unwrap_or_default() };
                fight.step([pad, Pad::default()]);
                let actor = &fight.actors[0];
                if let Action::Strike(i) = actor.action {
                    let row = actor.style.strikes[i].row;
                    if seen.last() != Some(&row) {
                        seen.push(row);
                    }
                }
                if let Some(hit) = &fight.impacts[1]
                    && hit.age == 0
                {
                    hits.push(hit.damage);
                }
            }
            assert_eq!(seen, rows);
            assert_eq!(hits, damage);
        }
        Ok(())
    }

    #[test]
    fn directions_and_attack_bits_are_independent() {
        let diagonal = pad((3 << 10) | (1 << 3)).unwrap();
        assert!(diagonal.down && diagonal.right && !diagonal.up && !diagonal.left);
        assert_eq!(diagonal.buttons, 3);
        assert!(pad(3).is_none());
        assert!(pad(1 << 14).is_none());
        assert!(matches!(pad(1), Some(Pad { left: false, up: false, right: false, down: false, buttons: 0, .. })));
    }
    #[test]
    fn weighted_scripts_respect_split_and_relative_direction() {
        let raw = [0u16, 8, 1, 5, 2, 4, 0, 0, 0, 0, 0, 0, 0, 0, 6, 5, 80, 0, 4, 0, 1088, 1, 2, 0, 5, 5, 1040, 1, 1, 0, 5, 5];
        let mut bytes: Vec<_> = raw.into_iter().flat_map(u16::to_le_bytes).collect();
        let (first, p) = program(&bytes, 0, false).unwrap();
        let (second, q) = program(&bytes, 0, true).unwrap();
        assert_eq!((p, q, first.len(), second.len()), (80, 20, 2, 1));
        assert!(first[0].right && second[0].left);
        bytes[36] = 120;
        assert!(program(&bytes, 0, true).is_none());
    }
    #[test]
    fn reject_unfinished_conditional_or_excessively_long_programs() {
        let raw = [0u16, 8, 1, 5, 2, 4, 0, 0, 0, 0, 0, 0, 0, 0, 1024, 1, 3, 0, 5, 5];
        let mut data: Vec<u8> = raw.into_iter().flat_map(u16::to_le_bytes).collect();
        assert_eq!(program(&data, 0, false).unwrap().0.len(), 3);
        for n in 0..data.len() {
            assert!(program(&data[..n], 0, false).is_none());
        }
        data[32] = 255;
        assert!(program(&data, 0, false).is_none());
        data[32] = 1;
        data[36] = 6;
        assert!(program(&data, 0, false).is_none());
    }
    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn disc_profiles_and_timed_buttons() -> Result<()> {
        use super::super::Style;
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut count = 0;
        let mut damaging = 0;
        for i in (0..24).filter(|i| !matches!(i, 18 | 19)) {
            let style = Style::load(&root, i)?;
            let plans = &style.cpu.0;
            count += plans.len();
            damaging += style.strikes.iter().filter(|a| a.damage > 0).count();
            for level in 0..PROFILES {
                assert!(plans.iter().any(|p| p.first.is_some() && p.weights[level] > 0), "style {i}, profile {level}");
            }
            if i == 0 {
                let aa = plans.iter().find(|p| p.inputs.iter().map(|p| p.buttons).eq([0, 1, 0, 0, 0, 1, 0])).context("missing A,A")?;
                assert_eq!((aa.range, aa.startup, aa.weights[0], aa.weights[1]), (1860, 9, 0, 43));
                assert_eq!(style.strikes[aa.first.unwrap()].row, 191);
            }
        }
        eprintln!("disc plans {count}, damaging actions {damaging}");
        assert!(count > 1000 && damaging > 1903);
        Ok(())
    }
    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn controller_order_does_not_change_a_cpu_match() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut a = Fight::on_stage(&root, [0, 2], 20)?;
        let mut b = Fight::on_stage(&root, [0, 2], 20)?;
        for _ in 0..1250 {
            let ka = [a.cpu(0), a.cpu(1)];
            let p2 = b.cpu(1);
            let kb = [b.cpu(0), p2];
            assert_eq!(ka, kb);
            a.step(ka);
            b.step(kb);
            assert_eq!(a.actors.each_ref().map(|p| (p.position, p.action, p.frame, p.life)), b.actors.each_ref().map(|p| (p.position, p.action, p.frame, p.life)));
        }
        Ok(())
    }
}
