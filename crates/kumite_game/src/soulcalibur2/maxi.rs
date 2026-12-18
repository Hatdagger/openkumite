// Maxi changes loop stance through a family of timed A/B/K selectors.
// The caller supplies register 7, the tick for the pending transition.
// Only decode the known US layouts, never execute a helper program.
use super::commands::{Key, Scripts};
use super::routes::{Link, Trigger};

pub(super) const STYLE: usize = 3;

fn be(bytes: &[u8], i: usize) -> usize {
    u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize
}

fn window(row: usize, code: &[u8], pos: usize) -> Option<(usize, usize, usize)> {
    let base = pos.checked_sub(21)?;
    let w = code.get(base..pos)?;
    let clock = if w[15] == 0x89 && w[18..] == [0x19, 0, 7] {
        if row == 183 && w[0] != 0x8b {
            // Nunchaku Slap checks a state flag after the time test.
            let t = code.get(pos.checked_sub(43)?..pos)?;
            if t[15..22] != [0x8b, 0, 0x41, 0xa5, 1, 1, 0x96] || t[22] != 0x28 || be(t, 23) != be(t, 13) || be(t, 35) != pos + 6 {
                return None;
            }
            t
        } else {
            w
        }
    } else if matches!(w[12..], [0x8b, 0, 3, 0x8b, 0, 0x3a | 0x3c, 0x25, 0x14, 2]) {
        // Left Inner and Right Cross set a stance flag just before the call.
        code.get(pos.checked_sub(30)?..pos)?
    } else {
        return None;
    };
    if clock.len() == 30 && (clock[15] != 0x89 || clock[18..21] != [0x19, 0, 7]) {
        return None;
    }
    if clock[..4] != [0x8b, 0, 8, 0x89] || clock[6] != 0x89 || clock[9..13] != [0xa5, 1, 3, 0x28] {
        return None;
    }
    if clock.len() != 43 && be(clock, 13) != pos + 6 {
        return None;
    }
    let from = be(clock, 4);
    let until = be(clock, 7);
    let switch = be(clock, if clock.len() == 43 { 38 } else { 16 });
    (from <= until && until <= 300 && switch <= until).then_some((from, until, switch))
}

pub(super) fn calls(scripts: &Scripts<'_>, row: usize, code: &[u8], routable: usize, links: &mut Vec<Link>) {
    // Nunchaku Slap's B branch finishes before the late Behind Lower
    // input in the Practice demo. The native hit pause can put that
    // input inside the earlier branch. This two-tick adjustment is
    // an estimate for the native simulation.
    if row == 183 {
        for l in links.iter_mut().filter(|l| l.row == 180 && l.button == 2 && l.until == 28) {
            l.until = 26;
        }
    }
    for (pos, w) in code.windows(6).enumerate() {
        if w[..2] != [0x8b, 0x31] || !matches!(w[2], 0xb9 | 0xbb | 0xbd | 0xbf | 0xc1) || w[3..] != [0x25, 0x0d, 1] {
            continue;
        }
        let Some((from, until, switch)) = window(row, code, pos) else { continue };
        let helper = routable + 1011 + (be(w, 1) & 0xfff);
        let Ok(program) = scripts.get(helper) else { continue };
        let Some(rows) = stance_attacks(program) else { continue };
        for (button, target) in [1, 2, 4].into_iter().zip(rows) {
            if (167..routable).contains(&target) && target != row {
                links.push(Link { from, until, switch, button, row: target, stance: true, ..Default::default() });
            }
        }
        let Some(exit) = code.get(pos + 6..pos + 30) else { continue };
        if exit[..4] != [0x8b, 0, 8, 0x89]
            || be(exit, 4) != until
            || exit[6..10] != [0xa5, 1, 2, 0x28]
            || be(exit, 10) != pos + 30
            || exit[12] != 0x89
            || exit[15..] != [0x19, 0, 7, 0x8b, 0x31, w[2] + 1, 0x25, 0xd, 1]
        {
            continue;
        }
        if let Ok(neutral) = scripts.get(helper + 1)
            && let [.., 0x8b, 0, 0x24, 0x8b, 0x10, 0, 0xa5, 1, 2, 0x28, _, _, 0x8b, hi, lo, 0x89, 0, 0, 0x8a, 0, 7, 0x25, 7, 3, 8, 2] = neutral
        {
            let dest = usize::from(u16::from_be_bytes([*hi, *lo]));
            neutral_exit(links, until, dest, routable);
        }
    }
    // Some openers use a local neutral exit before the shared selector.
    if matches!(row, 177 | 183 | 184) {
        for (pos, w) in code.windows(31).enumerate() {
            if w[..10] == [0x8b, 0, 0x24, 0x8b, 0x10, 0, 0xa5, 1, 2, 0x28]
                && be(w, 10) == pos + 19
                && w[12] == 0x8b
                && w[15..23] == [0x25, 7, 1, 8, 0x8b, 0, 8, 0x89]
                && w[25..29] == [0xa5, 1, 2, 0x28]
            {
                neutral_exit(links, be(w, 23), be(w, 13), routable);
            }
        }
    }
}
fn neutral_exit(links: &mut Vec<Link>, at: usize, row: usize, routable: usize) {
    if (167..routable).contains(&row) && at <= 300 {
        links.push(Link { from: at, until: at, switch: at, trigger: Trigger::Direction, direction: 0x1000, row, ..Default::default() });
    }
}

// The selector tests the three attack edges in order. Each target
// enters at frame zero, waiting for the caller's local switch tick.
fn stance_attacks(program: &[u8]) -> Option<[usize; 3]> {
    if program.len() != 129 || program[..3] != [1, 0, 0] || program[128] != 2 {
        return None;
    }
    let mut rows = [0; 3];
    for (i, (start, target)) in [(3, 40), (53, 65), (78, 115)].into_iter().enumerate() {
        if program[start..start + 10] != [0x8b, 0, 6, 0x8b, 0, 1 << i, 0xa5, 1, 2, 0x28] || program[target] != 0x8b || program[target + 3..target + 13] != [0x89, 0, 0, 0x8a, 0, 7, 0x25, 7, 3, 8] {
            return None;
        }
        rows[i] = be(program, target + 1);
    }
    Some(rows)
}

impl super::Actor {
    pub(super) fn buffer_loop_input(&mut self, i: usize, key: Option<Key>, distance: u16) {
        let hit = &self.style.strikes[i];
        if let Some(link) = self.follow
            && link.stance
        {
            // Before a loop stance commits, an early button can replace
            // the pending attack. In the final ticks the disc demos put a
            // second input in the next move's opening window.
            if self.frame.saturating_add(10) < link.switch {
                if let Some(branch) = hit.links.iter().find(|l| l.stance && l.matches(self.frame, key, &self.input, distance)) {
                    self.follow = Some(*branch);
                }
            } else if self.stance_follow.is_none() {
                self.stance_follow = self.style.strikes[link.row]
                    .links
                    .iter()
                    .find(|l| {
                        (l.trigger == Trigger::Press || (l.trigger == Trigger::Hold && l.button == super::commands::GUARD))
                            && l.contact.is_none()
                            && l.from <= 3
                            && l.matches(l.from.max(1), key, &self.input, distance)
                    })
                    .copied();
            }
        }
        // Pass an early K through the release into the faster Wing Slice.
        if hit.row == 390
            && self.frame <= 3
            && self.input.buttons() & 2 == 0
            && let Some(release) = hit.links.iter().find(|l| l.trigger == Trigger::Release && l.button == 2)
            && let Some(kick) = self.style.strikes[release.row].links.iter().find(|l| l.trigger == Trigger::Press && l.button == 4)
            && (self.follow.is_some_and(|l| l.row == kick.row) || kick.matches(1, key, &self.input, distance))
        {
            self.follow = Some(*release);
            self.stance_follow = Some(*kick);
            self.queue = None;
        }
    }
    pub(super) fn release_on_entry(&self, target: usize, distance: u16) -> usize {
        // Falling Dragon samples A on entry. The tapped version
        // starts on the release clip, without a frame of charge.
        let attack = &self.style.strikes[target];
        if self.style.owner == STYLE && attack.row == 382 {
            attack.links.iter().find(|l| l.trigger == Trigger::Release && l.matches(0, None, &self.input, distance)).map_or(target, |l| l.row)
        } else {
            target
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soulcalibur2::{Action, Fight};
    use kumite_sim::input::Pad;

    #[test]
    fn reject_partial_selector_and_out_of_range_window() {
        assert!(window(183, &[], 42).is_none());
        let blank = [0; 129];
        for len in 0..=blank.len() {
            assert!(stance_attacks(&blank[..len]).is_none());
            assert!(window(183, &blank, len).is_none());
        }
    }

    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn cancel_from_both_sides_and_continue_after_rollback() -> anyhow::Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [STYLE, 2], 20)?;
        f.training = true;
        for side in [1., -1.] {
            for d in 1..=9 {
                f.reset();
                f.practice_distance(1.15)?;
                for a in &mut f.actors {
                    a.position.x *= side;
                    a.yaw *= side;
                }
                let mut rows = Vec::new();
                for t in 0..100 {
                    let pad = match t {
                        0 => Pad { buttons: 3, ..Default::default() },
                        5 => Pad { down: d <= 3, up: d >= 7, left: matches!(d, 1 | 4 | 7), right: matches!(d, 3 | 6 | 9), ..Default::default() },
                        _ => Pad::default(),
                    };
                    f.step([pad, Pad::default()]);
                    if let Some(row) = f.actors[0].motion_rows()[0]
                        && rows.last() != Some(&row)
                    {
                        rows.push(row);
                    }
                }
                if d == 5 {
                    assert_eq!(rows, [273, 274]);
                } else {
                    assert_eq!(rows, [273, 275, 335]);
                }
            }
        }
        f.reset();
        let style = f.actors[0].style.clone();
        let demo = &style.guide[4][4];
        demo.position(&mut f)?;
        let mut restored: Option<Fight> = None;
        for pad in demo.inputs.iter().copied().chain(std::iter::repeat_n(Pad::default(), 180)) {
            f.step([pad, Pad::default()]);
            if let Some(snapshot) = &mut restored {
                snapshot.step([pad, Pad::default()]);
                assert_eq!(f.checksum(0), snapshot.checksum(0));
            } else if f.actors[0].stance_follow.is_some() {
                let mut changed = f.clone();
                changed.actors[0].stance_follow = None;
                assert_ne!(f.checksum(0), changed.checksum(0));
                restored = Some(f.clone());
            }
        }
        assert!(restored.is_some());
        f.reset();
        assert_eq!(f.actors[0].action, Action::Idle);
        assert!(f.actors[0].stance_follow.is_none());
        Ok(())
    }
}
