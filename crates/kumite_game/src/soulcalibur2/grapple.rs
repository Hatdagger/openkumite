//! The two front throws. Each successful catch switches both players to
//! synchronized clips in the attacker's bank, with one shared origin.
use super::{commands::Scripts, Action, Animation, Fight, Impact, Level, Pad, Vec3};
use anyhow::{ensure, Context, Result};
use glam::Quat;
use std::ops::RangeInclusive;

pub(super) struct Throw {
    pub reach: Animation,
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
        if w[..4] != [0x8b, 0, 8, 0x89] || w[6..10] != [0xa5, 1, 2, 0x28] || w[12..15] != [0x8b, 0, 0x25] {
            continue;
        }
        let frame = u16::from_be_bytes([w[4], w[5]]) as usize;
        match &script[at + 15..] {
            [0x89, hi, lo, 0x25, 3, 2, ..] => percent += u16::from_be_bytes([*hi, *lo]) as usize,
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
    pub fn read(moves: &[u8], hits: &[u8], power: &[u8], scripts: &Scripts<'_>, load: impl Fn(usize) -> Result<Animation>) -> Result<[Self; 2]> {
        let half = |v: &[u8], at: usize| -> Result<usize> { Ok(u16::from_le_bytes(v.get(at..at + 2).context("throw table")?.try_into()?) as usize) };
        let actions = moves.as_chunks::<96>().0.iter();
        let (reach_row, contact) = actions
            .clone()
            .enumerate()
            .find_map(|(i, row)| {
                let off = half(row, 88).ok()? * 96;
                let data = hits.get(off..off + 96)?;
                (half(data, 50).ok()? == 0x81).then_some((i, data))
            })
            .context("missing throw reach")?;
        let mask = u32::from_le_bytes(contact[..4].try_into()?);
        let active = half(contact, 54)?..=half(contact, 56)?;
        let read = |id: usize| -> Result<Self> {
            let row = actions.clone().position(|act| half(act, 88).ok() == Some(0x1000 + id)).context("missing throw")?;
            let script = scripts.get(row)?;
            let args = script.windows(12).find(|a| a[..4] == [0x8b, 0, 0x1a, 0x8b] && a[6] == 0x8b && a[9..] == [0x25, 3, 3]).context("missing paired animation")?;
            let victim = u16::from_be_bytes([args[7], args[8]]) as usize;
            let pair = [load(half(moves, row * 96)?)?, load(victim)?];
            let damage = amount_schedule(script, half(power, 2 * id)?)?;
            let reach = load(half(moves, reach_row * 96)?)?;
            ensure!(!active.is_empty() && *active.end() < reach.ticks, "invalid grab window");
            Ok(Self { reach, mask, active: active.clone(), pair, damage })
        };
        Ok([read(2)?, read(6)?])
    }
}

pub(super) struct Pair {
    attacker: usize,
    kind: usize,
    yaw: f32,
    origin: Vec3,
    tick: usize,
    total: i32,
}
impl Fight {
    pub(super) fn try_grab(&mut self, input: [Pad; 2], previous: &[Option<super::collision::Pose>; 2]) {
        let mut attempts = [None; 2];
        for (i, p) in self.actors.iter().enumerate() {
            let Action::Reach(kind) = p.action else { continue };
            if !p.style.throws[kind].active.contains(&p.frame) {
                continue;
            }
            let target = &self.actors[1 - i];
            let to = target.position - p.position;
            if target.action != Action::Crouch
                && to.dot(Vec3::new(p.yaw.sin(), 0., p.yaw.cos())) > 0.
                && super::collision::contact(p, target, p.style.throws[kind].mask, [previous[i].as_ref(), previous[1 - i].as_ref()]).is_some()
            {
                attempts[i] = Some(kind);
            }
        }
        if attempts == [None; 2] {
            return;
        }
        let i = usize::from(attempts[0].is_none());
        let Some(kind) = attempts[i] else { return };
        if attempts[1 - i].is_some() || input[1 - i].buttons & (1 << kind) != 0 {
            self.break_hold();
            return;
        }
        let yaw = self.actors[i].yaw + std::f32::consts::PI;
        let root = self.actors[i].style.throws[kind].pair[0].sample(0).pose.root;
        let origin = self.actors[i].position - Quat::from_rotation_y(yaw) * Vec3::new(root.x, 0., root.z);
        self.actors[i].set(Action::Throwing);
        self.actors[1 - i].set(Action::Thrown);
        for actor in &mut self.actors {
            actor.queue = None;
            actor.swing.clear();
        }
        self.pair = Some(Pair { attacker: i, kind, yaw, origin, tick: 0, total: 0 });
        self.advance_pair(input);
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
        if tick < 7 && input[1 - i].buttons & (1 << pair.kind) != 0 {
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
                p.set(Action::Recover);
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
            if self.arena.constrain(prior, &mut after).is_none() {
                after = prior;
            }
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
        let [a, b] = &f.actors[0].style.throws;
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
}
