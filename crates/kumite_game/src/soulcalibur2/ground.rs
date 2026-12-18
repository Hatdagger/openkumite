//! Wake-up commands and attacks against downed opponents. Both use the
//! equipped style, including when a mimic borrows it.
use super::{
    commands::{Key, Scripts},
    Action, Actor,
};
use anyhow::Result;

#[derive(Clone, Copy)]
pub(super) struct GroundMove {
    side: usize,
    buttons: u8,
    back: bool,
    pub attack: usize,
}

impl GroundMove {
    pub fn read(scripts: &Scripts<'_>, local: usize) -> Result<Vec<Self>> {
        let mut moves = vec![];
        for side in 0..2 {
            let code = scripts.get(local + 967 + side)?;
            for (offset, test) in code.windows(12).enumerate() {
                if test[..4] != [0x8b, 0, 5, 0x8b] || !matches!(test[4], 3 | 5 | 6) || test[5..10] != [0, 0xa5, 1, 2, 0x28] {
                    continue;
                }
                // The simple form tests the chord and a frame interval.
                // A second form also tests a posture or a direction.
                let before = &code[..offset];
                let direct = code[offset + 12..].starts_with(&[0x8b, 0, 8]);
                let back = before.len() >= 36 && before[before.len() - 36..].starts_with(&[0x8b, 0, 0x24, 0x8b, 0x10, 2, 0xa5, 1, 2]);
                let posture = before.len() >= 12 && before[before.len() - 12..].starts_with(&[0x8b, 0, 0x0c, 0x8b, 0, 10, 0xa5, 1, 2]);
                if !(direct || back || posture) {
                    // The alternate 0x0b condition is still unknown.
                    continue;
                }
                let pos = offset + if direct { 12 } else { 24 };
                let Some(body) = code.get(pos..pos + 34) else {
                    continue;
                };
                if body[..12] != [0x8b, 0, 8, 0x89, 0, 0, 0x89, 0, 1, 0xa5, 1, 3] || body[27] != 0x8b || body[30..] != [0x25, 7, 1, 8] {
                    continue;
                }
                let attack = usize::from(u16::from_be_bytes([body[28], body[29]]));
                if attack < local && !moves.iter().any(|m: &Self| m.side == side && m.buttons == test[4] && m.back == back) {
                    moves.push(Self { side, buttons: test[4], back, attack });
                }
            }
        }
        Ok(moves)
    }

    // Heihachi's Cross-Chops use a shared roll before switching
    // to the local attack. The roll has a placeholder hit past its end.
    pub fn roll(code: &[u8], local: usize) -> Option<(usize, usize)> {
        let tail = code.last_chunk::<8>()?;
        if tail[0] != 0x8b || tail[3..] != [0x25, 7, 1, 8, 2] {
            return None;
        }
        let target = usize::from(u16::from_be_bytes([tail[1], tail[2]]));
        let branch = code
            .windows(27)
            .find(|w| w[..7] == [0x8b, 0, 8, 0x89, 0, 1, 0x89] && w[9..13] == [0xa5, 1, 3, 0x28] && w[15..18] == tail[..3] && w[18..22] == [0x89, 0, 0, 0x89] && w[24..] == [0x25, 7, 3])?;
        let duration = usize::from(u16::from_be_bytes([branch[7], branch[8]]));
        (target < local && (1..=300).contains(&duration)).then_some((duration, target))
    }
}

pub(super) fn side(row: usize) -> usize {
    usize::from(matches!(row, 2 | 870 | 871 | 273..=276))
}

impl Actor {
    pub(super) fn ground_attack(&mut self, key: Key) -> bool {
        let Some(row) = self.response.row else {
            return false;
        };
        // The backward Cross-Chop program sends back one frame before
        // the chord. The ordinary backward roll has just started.
        let rolling = self.action == Action::GetUp && row == super::reaction::ROLL + 2 && self.frame == 1 && key.direction == 4;
        if (self.action != Action::Down && !rolling) || !matches!(key.direction, 4 | 5) {
            return false;
        }
        let Some(m) = self.style.ground.iter().find(|m| m.side == side(row) && m.buttons == key.buttons && m.back == (key.direction == 4)) else {
            return false;
        };
        self.set(Action::Strike(m.attack));
        self.queue = None;
        true
    }
}

// The downed-target predicate (query 0x1c, value 3) appears both in
// the chord dispatcher and at the start of a normal low strike.
pub(super) struct FloorEntry {
    pub from: Option<usize>,
    pub buttons: u8,
    pub attack: usize,
}
impl FloorEntry {
    pub fn read(scripts: &Scripts<'_>, local: usize, selectors: &[(Key, usize)]) -> Result<Vec<Self>> {
        let mut out = Vec::new();
        for (at, w) in scripts.get(local + 1448)?.windows(67).enumerate() {
            let word = |i: usize| usize::from(u16::from_be_bytes([w[i], w[i + 1]]));
            if w[..10] == [0x8b, 0, 0, 0x8b, 0x20, 2, 0xa5, 1, 2, 0x28]
                && w[12..16] == [0x8b, 0, 6, 0x8b]
                && matches!(w[16], 3 | 6)
                && w[17..22] == [0, 0xa5, 1, 2, 0x28]
                && w[36..46] == [0x8b, 0, 0x1c, 0x8b, 0, 3, 0xa5, 1, 2, 0x28]
                && w[60] == 0x8b
                && w[63..] == [0x25, 7, 1, 8]
                && [(10, 30), (22, 30), (28, 33), (34, 54), (46, 54), (52, 57), (58, 67)].into_iter().all(|(p, d)| word(p) == at + d)
                && word(61) < local
            {
                out.push(Self { from: None, buttons: w[16], attack: word(61) });
            }
        }
        for &(key, from) in selectors {
            if key.buttons != 1 || key.direction != 2 || key.motion != super::commands::Motion::Standing || from >= local {
                continue;
            }
            for (at, w) in scripts.get(from)?.windows(40).enumerate() {
                let word = |i: usize| usize::from(u16::from_be_bytes([w[i], w[i + 1]]));
                if w[..13] == [0x8b, 0, 8, 0x89, 0, 0, 0x89, 0, 2, 0xa5, 1, 3, 0x28]
                    && word(13) == at + 40
                    && w[15..25] == [0x8b, 0, 0x1c, 0x8b, 0, 3, 0xa5, 1, 2, 0x28]
                    && word(25) == at + 40
                    && w[27] == 0x8b
                    && w[30..] == [0x89, 0, 1, 0x89, 0, 1, 0x25, 7, 3, 8]
                    && word(28) < local
                {
                    out.push(Self { from: Some(from), buttons: 1, attack: word(28) });
                }
            }
        }
        Ok(out)
    }
}

// The strike must hit a downed victim before either angle branch.
// The attacker can only catch within 60 degrees of the front or rear.
#[derive(Clone, Copy)]
pub(super) struct FloorCatch {
    pub row: usize,
    rear: bool,
    pub prone_side: usize,
    held: u8,
    start: usize,
    end: usize,
}
impl FloorCatch {
    pub fn read(code: &[u8]) -> Vec<Self> {
        let Some(at) = code.windows(15).position(|w| w[..13] == [0x8b, 0, 0x5d, 0x89, 0xff, 0xc4, 0x89, 0, 0x3c, 0xa5, 1, 3, 0x28]) else { return vec![] };
        let word = |i: usize| usize::from(u16::from_be_bytes([code[i], code[i + 1]]));
        let mut out = Vec::new();
        if at < 63 || code[at - 24..at - 14] != [0x8b, 0, 0x1c, 0x8b, 0, 3, 0xa5, 1, 2, 0x28] || code[at - 48..at - 38] != [0x8b, 0, 11, 0x8b, 0, 0x22, 0xa5, 1, 2, 0x28] {
            return out;
        }
        let held = if code[at - 63..at - 59] == [0x8b, 0, 8, 0x89] {
            0
        } else if at >= 87 && code[at - 72..at - 62] == [0x8b, 0, 5, 0x8b, 0, 2, 0xa5, 1, 2, 0x28] {
            2
        } else {
            return out;
        };
        let test = at - if held == 0 { 63 } else { 87 };
        if code[test..test + 4] != [0x8b, 0, 8, 0x89] || code[test + 6] != 0x89 || code[test + 9..test + 13] != [0xa5, 1, 3, 0x28] {
            return out;
        }
        let (start, end) = (word(test + 4), word(test + 7));
        let finish = word(at - 2);
        let back = word(at + 13);
        if start > end
            || end > 240
            || finish > code.len()
            || back <= at + 15
            || back + 15 >= finish
            || code[back..back + 13] != [0x8b, 0, 0x5d, 0x89, 0, 0x78, 0x89, 0xff, 0x88, 0xa5, 1, 3, 0x28]
            || word(back + 13) != finish
        {
            return out;
        }
        for (rear, branch) in [(false, &code[at + 15..back]), (true, &code[back + 15..finish])] {
            if held == 0 {
                let [0x8b, hi, lo, 0x89, 0, 0, 0x89, _, _, 0x25, 7, 3, 8] = branch else { return vec![] };
                for prone_side in 0..2 {
                    out.push(Self { row: usize::from(u16::from_be_bytes([*hi, *lo])), rear, prone_side, held, start, end });
                }
            } else {
                // Grave Robber chooses a separate pair for each lying pose.
                if branch.len() != 47 || !matches!(branch[..10], [0x8b, 0, 0x1c | 0x1d, 0x8b, 0, 7, 0xa5, 1, 2, 0x28]) {
                    return vec![];
                }
                for pos in [12, 31] {
                    let [0x8b, hi, lo, 0x25, 7, 1, 0x8b, 0, 14, 0x8b, 0, 1 | 2, 0x25, 20, 2, 8] = branch[pos..pos + 16] else { return vec![] };
                    out.push(Self { row: usize::from(u16::from_be_bytes([hi, lo])), rear, prone_side: usize::from((pos == 12) != rear), held, start, end });
                }
            }
        }
        out
    }
    pub fn matches(self, attacker: &Actor, defender: &Actor) -> bool {
        let angle = (attacker.yaw - defender.yaw).cos();
        let tick = attacker.clip().clock.position(attacker.frame) / 100;
        (if self.rear { angle >= 0.5 } else { angle <= -0.5 })
            && (self.start..=self.end).contains(&tick)
            && attacker.input.buttons() & self.held == self.held
            && defender.response.row.is_some_and(|r| side(r) == self.prone_side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soulcalibur2::{Fight, Pad};

    #[test]
    fn truncated_floor_branches_cannot_select_a_pair() {
        let mut program = vec![0; 63];
        program[..13].copy_from_slice(&[0x8b, 0, 8, 0x89, 0, 16, 0x89, 0, 21, 0xa5, 1, 3, 0x28]);
        program[15..25].copy_from_slice(&[0x8b, 0, 11, 0x8b, 0, 0x22, 0xa5, 1, 2, 0x28]);
        program[39..49].copy_from_slice(&[0x8b, 0, 0x1c, 0x8b, 0, 3, 0xa5, 1, 2, 0x28]);
        program[62] = 119;
        for (lo, hi, exit, row) in [(0xffc4u16, 60u16, 91, 10), (120, 0xff88, 119, 11)] {
            program.extend([0x8b, 0, 0x5d, 0x89]);
            program.extend(lo.to_be_bytes());
            program.push(0x89);
            program.extend(hi.to_be_bytes());
            program.extend([0xa5, 1, 3, 0x28, 0, exit, 0x8b, 0, row, 0x89, 0, 0, 0x89, 0, 20, 0x25, 7, 3, 8]);
        }
        for len in 0..program.len() {
            assert!(FloorCatch::read(&program[..len]).is_empty());
        }
        assert_eq!(FloorCatch::read(&program).len(), 4);
        program[77] = u8::MAX;
        assert!(FloorCatch::read(&program).is_empty());
    }

    #[test]
    fn an_incomplete_roll_cannot_switch_actions() {
        let mut raw = [0x8b, 0, 8, 0x89, 0, 1, 0x89, 0, 30, 0xa5, 1, 3, 0x28, 0, 0, 0x8b, 1, 83, 0x89, 0, 0, 0x89, 0, 30, 0x25, 7, 3, 8, 0x8b, 1, 83, 0x25, 7, 1, 8, 2];
        assert_eq!(GroundMove::roll(&raw, 340), Some((30, 339)));
        assert_eq!(GroundMove::roll(&raw, 339), None);
        for n in 0..raw.len() {
            assert_eq!(GroundMove::roll(&raw[..n], 340), None);
        }
        raw[17] = 82;
        assert_eq!(GroundMove::roll(&raw, 340), None);
    }

    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn practice_ground_actions_follow_both_starting_poses() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for (slot, tab, number, expected, damage) in
            [(23, 4, 6, &[337, 339][..], 40), (23, 4, 7, &[338, 339], 40), (23, 4, 8, &[340], 30), (7, 4, 21, &[421], 45), (7, 4, 22, &[417], 35), (8, 0, 25, &[359], 12)]
        {
            let mut fight = Fight::on_stage(&root, [slot, 2], 20)?;
            fight.training = true;
            let style = fight.actors[0].style.clone();
            let technique = &style.guide[tab][number - 1];
            for reverse in [false, true] {
                fight.reset();
                technique.position(&mut fight)?;
                assert!(fight.actors[0].downed() && fight.actors[0].pose().pose.root.y < 0.25);
                if reverse {
                    for p in &mut fight.actors {
                        p.position.x = -p.position.x;
                        p.yaw += std::f32::consts::PI;
                    }
                }
                let mut actions = Vec::new();
                let mut hits = Vec::new();
                for mut pad in technique.inputs.iter().copied().chain(std::iter::repeat_n(Pad::default(), 145)) {
                    if reverse {
                        std::mem::swap(&mut pad.left, &mut pad.right);
                    }
                    fight.step([pad, Pad::default()]);
                    if let Some(row) = fight.actors[0].motion_rows()[0]
                        && actions.last() != Some(&row)
                    {
                        actions.push(row);
                    }
                    if let Some(impact) = &fight.impacts[1]
                        && impact.age == 0
                    {
                        hits.push(impact.damage);
                    }
                }
                assert_eq!(actions, expected, "{}", technique.name);
                assert_eq!(hits, [damage], "{}", technique.name);
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn spring_kick_after_a_live_launch_and_guei_after_cancel() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [0, 23], 20)?;
        fight.training = true;
        fight.practice_distance(1.4)?;
        fight.training = false;
        let none = Pad::default();
        fight.step([Pad { right: true, down: true, buttons: 2, ..none }, none]);
        for _ in 0..150 {
            if fight.actors[1].action == Action::Down {
                break;
            }
            fight.step([none; 2]);
        }
        assert_eq!(fight.actors[1].action, Action::Down);
        fight.step([none, Pad { buttons: 6, ..none }]);
        assert_eq!(fight.actors[1].motion_rows()[0], Some(340));

        let mut fight = Fight::on_stage(&root, [8, 2], 20)?;
        fight.training = true;
        fight.practice_distance(1.16)?;
        fight.training = false;
        for _ in 0..20 {
            fight.step([Pad { left: true, down: true, buttons: 3, ..none }, none]);
        }
        for _ in 0..60 {
            if fight.actors[0].action == Action::Down {
                break;
            }
            fight.step([none; 2]);
        }
        assert_eq!(fight.actors[0].action, Action::Down);
        fight.step([Pad { buttons: 3, ..none }, none]);
        assert_eq!(fight.actors[0].motion_rows()[0], Some(359));
        Ok(())
    }
}
