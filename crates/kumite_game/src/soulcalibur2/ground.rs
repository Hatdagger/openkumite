//! Commands entered while lying on the ground. The two get-up
//! programs belong to the equipped style, including on a mimic.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soulcalibur2::{Fight, Pad};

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
