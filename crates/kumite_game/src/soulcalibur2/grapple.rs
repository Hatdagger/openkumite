//! Directional and command throws. Each successful catch switches both players to
//! synchronized clips in the attacker's bank, with one shared origin.
use super::{
    commands::{Key, Scripts},
    Action, Animation, Fight, Impact, Level, Pad, Vec3,
};
use anyhow::{ensure, Context, Result};
use glam::Quat;
use std::ops::RangeInclusive;

pub(super) struct Throw {
    pub reach: Animation,
    pub(super) start: usize,
    // Some attacks switch into a paired animation only after a clean
    // short-range hit. They cannot be selected as a normal reach.
    capture_range: Option<u16>,
    keys: Vec<Key>,
    escape: u8,
    mask: u32,
    pub active: RangeInclusive<usize>,
    pair: [Animation; 2],
    damage: Vec<(usize, i32)>,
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
        let read = |start: usize, row: usize, keys: Vec<Key>, escape: u8| -> Result<Self> {
            let contact = contact(start).context("missing grab hit record")?;
            let mask = u32::from_le_bytes(contact[..4].try_into()?);
            let active = half(contact, 54)?..=half(contact, 56)?;
            let id = half(&actions[row], 88)?.checked_sub(0x1000).context("throw power index")?;
            let script = scripts.get(row)?;
            let args = script.windows(12).find(|a| a[..4] == [0x8b, 0, 0x1a, 0x8b] && a[6] == 0x8b && a[9..] == [0x25, 3, 3]).context("missing paired animation")?;
            let victim = u16::from_be_bytes([args[7], args[8]]) as usize;
            let pair = [load(half(moves, row * 96)?)?, load(victim)?];
            let damage = amount_schedule(script, half(power, 2 * id)?)?;
            let reach = load(half(moves, start * 96)?)?;
            ensure!(!active.is_empty() && *active.end() < reach.ticks, "invalid grab window");
            Ok(Self { start, reach, mask, active, pair, damage, keys, escape, capture_range: None })
        };
        let mut throws = Vec::new();
        // Record numbers 2 and 6 are the front pair. The flank and back
        // pairs are shared by both arms, selected on contact.
        for (id, hand) in [(2, 0), (6, 1), (3, 0), (4, 0), (5, 0)] {
            let row = actions.iter().position(|act| half(act, 88).ok() == Some(0x1000 + id)).context("missing throw")?;
            throws.push(read(first + hand, row, Vec::new(), 1 << hand).with_context(|| format!("catch {row}"))?);
        }
        // Command reaches dispatch the paired action via a local branch.
        // Keep keys for the same reach together and reject non-pair branches.
        for start in first + 4..actions.len() {
            let Some(contact) = reach(start) else { continue };
            let keys: Vec<_> = selectors.iter().filter_map(|&(key, n)| (n == start).then_some(key)).collect();
            // A stance reach can also dispatch one of the regular paired
            // throws. The reach still has its own animation and active ticks.
            let direct = keys.first().map(|k| k.buttons);
            let Some(row) = scripts.get(start)?.windows(6).find_map(|w| {
                if w[0] != 0x8b || w[3..] != [0x25, 7, 1] {
                    return None;
                }
                let n = usize::from(u16::from_be_bytes([w[1], w[2]]));
                (0x1002..0x1100).contains(&half(actions.get(n)?, 88).ok()?).then_some(n)
            }) else {
                continue;
            };
            let id = half(&actions[row], 88)?;
            if direct.is_none() && (!matches!(id, 0x1002 | 0x1006) || half(contact, 50)? != 0x81) {
                continue;
            }
            let escape = if direct.map_or(id == 0x1006, |buttons| buttons & 2 != 0) { 2 } else { 1 };
            throws.push(read(start, row, keys, escape).with_context(|| format!("special {start} -> {row}"))?);
        }
        // Read only unambiguous hit-confirmed branches. A local action
        // can also dispatch several catches depending on angle or input.
        // Do not guess which of these conditional variants should run.
        for start in 0..actions.len() {
            let Some(hit) = contact(start) else { continue };
            if half(hit, 58)? == 0 || half(hit, 50)? & 0x80 != 0 {
                continue;
            }
            let code = scripts.get(start)?;
            let mut calls = code.windows(6).enumerate().filter_map(|(at, w)| {
                if w[0] != 0x8b || w[3..] != [0x25, 7, 1] {
                    return None;
                }
                let n = usize::from(u16::from_be_bytes([w[1], w[2]]));
                (0x1002..0x1100).contains(&half(actions.get(n)?, 88).ok()?).then_some((at, n))
            });
            let Some((at, row)) = calls.next() else { continue };
            if calls.next().is_some() {
                continue;
            }
            let conditions = &code[at.saturating_sub(280)..at];
            if !conditions.windows(10).any(|w| w == [0x8b, 0, 0xb, 0x8b, 0, 0x22, 0xa5, 1, 2, 0x28]) {
                continue;
            }
            let Some(limit) = conditions.windows(13).rev().find(|w| w[..7] == [0x8b, 0, 0x14, 0x8b, 0x7f, 0xff, 0x89] && w[9..] == [0xa5, 1, 3, 0x28]) else {
                continue;
            };
            let range = u16::from_be_bytes([limit[7], limit[8]]);
            ensure!((1..=10000).contains(&range), "invalid hit throw range");
            let mut paired = read(start, row, Vec::new(), 0).with_context(|| format!("hit throw {start} -> {row}"))?;
            paired.capture_range = Some(range);
            throws.push(paired);
        }
        Ok(throws)
    }
    pub(super) fn resolve(throws: &[Self], key: Key) -> Option<usize> {
        throws.iter().position(|t| t.keys.contains(&key)).or(match key.buttons {
            9 => Some(0),
            10 => Some(1),
            _ => None,
        })
    }
}

pub(super) struct Pair {
    attacker: usize,
    kind: usize,
    escape: u8,
    yaw: f32,
    origin: Vec3,
    tick: usize,
    total: i32,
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
                && target.action != Action::Crouch
                && to.dot(Vec3::new(p.yaw.sin(), 0., p.yaw.cos())) > 0.
                && super::collision::contact(p, target, p.style.throws[kind].mask, [previous[i].as_ref(), previous[1 - i].as_ref()]).is_some()
            {
                let side = super::reaction::direction(target.yaw + target.pose().pose.yaw, to);
                let catch = if side == 0 { kind } else { 1 + side };
                let escape = if side == 3 { 0 } else { p.style.throws[kind].escape };
                attempts[i] = Some((catch, escape));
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
        if target.airborne() || target.downed() || super::reaction::direction(target.yaw, to) != 0 {
            return None;
        }
        self.actors[i].style.throws.iter().position(|t| t.start == row && t.capture_range.is_some_and(|r| to.length() * 1000. <= f32::from(r)))
    }
    pub(super) fn start_pair(&mut self, i: usize, kind: usize, escape: u8, total: i32) {
        let yaw = self.actors[i].yaw + std::f32::consts::PI;
        let root = self.actors[i].style.throws[kind].pair[0].sample(0).pose.root;
        let origin = self.actors[i].position - Quat::from_rotation_y(yaw) * Vec3::new(root.x, 0., root.z);
        self.actors[i].set(Action::Throwing);
        self.actors[1 - i].set(Action::Thrown);
        for actor in &mut self.actors {
            actor.queue = None;
            actor.swing.clear();
        }
        self.pair = Some(Pair { attacker: i, kind, escape, yaw, origin, tick: 0, total });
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
        let throw = &self.actors[i].style.throws[pair.kind];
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
            if self.arena.constrain(prior, &mut after).is_none() && (self.training || n == 0) {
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
        if damage > 0 {
            pair.total += damage;
            let victim = &mut self.actors[1 - i];
            if self.training && i == 0 {
                self.last_damage = damage;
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
        if !self.training && self.arena.height(pos[1]).is_none() && (release || (pair.total > 0 && self.actors[1 - i].pose().pose.root.y < 0.38)) {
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
                f.pair = Some(Pair { attacker: 0, kind, escape: 0, yaw: 0., origin: Vec3::ZERO, tick: 0, total: 0 });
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
