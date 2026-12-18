//! List the commands that this style can actually enter. Frame numbers
//! use the simulation clock, independent of the display refresh rate.
use super::{commands::Motion, data::Style, Pad};
impl super::Actor {
    /// Current action and reaction table rows for numeric training traces.
    pub fn motion_rows(&self) -> [Option<usize>; 2] {
        let attack = if let super::Action::Strike(id) = self.action { Some(self.style.strikes[id].row) } else { None };
        [attack, self.response.row]
    }
    pub fn joint_position(&self, index: usize) -> anyhow::Result<glam::Vec3> {
        let matrices = self.pose().joint_matrices(&self.style.rig, self.world())?;
        let joint = matrices.get(index).ok_or_else(|| anyhow::anyhow!("unknown joint {index}"))?;
        Ok(joint.w_axis.truncate())
    }
}

/// One ordered entry in a disc menu. A move can also feature in a
/// curated category, so the number of entries is not a move count.
pub struct Technique {
    pub name: String,
    pub command: String,
    pub inputs: Vec<Pad>,
    start: Start,
}

#[derive(Clone, Copy)]
enum Start {
    Normal,
    Close,
    Right,
    Left,
    Behind,
    Crouching,
    Down(usize),
    DownedTarget,
}
impl Technique {
    pub fn needs_crouching_dummy(&self) -> bool {
        matches!(self.start, Start::Crouching)
    }

    /// Apply the menu's spacing and facing to a fresh Practice round.
    /// The dummy is free to move or defend as soon as playback starts.
    pub fn position(&self, fight: &mut super::Fight) -> anyhow::Result<()> {
        use std::f32::consts::{FRAC_PI_2, PI};
        fight.practice_distance(match self.start {
            Start::Normal => 1.16,
            // US Practice places Voldo closer for Grave Robber.
            Start::DownedTarget if fight.actors[0].style.owner == 4 => 1.31,
            Start::Down(0) | Start::DownedTarget => 1.72,
            Start::Down(_) => 1.08,
            _ => 0.8,
        })?;
        if let Start::Down(side) = self.start {
            fight.actors[0].start_prone(side);
        }
        if matches!(self.start, Start::DownedTarget) {
            fight.actors[1].start_prone(0);
            fight.actors[1].response.wait = 32;
        }
        fight.actors[1].yaw += match self.start {
            Start::Right => FRAC_PI_2,
            Start::Left => -FRAC_PI_2,
            Start::Behind => PI,
            Start::Normal | Start::Close | Start::Crouching | Start::Down(_) | Start::DownedTarget => 0.,
        };
        Ok(())
    }
}

pub const CATEGORIES: [&str; 8] = ["A", "B", "K", "Throws", "Misc.", "Signature", "Quick", "Power"];
pub type Guide = [Vec<Technique>; CATEGORIES.len()];

fn half(bytes: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(i * 2..i * 2 + 2)?.try_into().ok()?) as usize)
}

fn label(text: &[u8], offset: usize) -> Option<String> {
    let tail = text.get(offset..)?;
    let end = tail.iter().take(256).position(|&b| b == 0)?;
    let s = std::str::from_utf8(&tail[..end]).ok()?;
    let s = s.replace("$r220", " ").replace("$r120", " ").replace(';', " ");
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    (!s.is_empty()).then_some(s)
}

pub(super) fn guide(bytes: &[u8]) -> Option<Guide> {
    use ok_soulcalibur2_converter::archive::sections;
    let sections1 = sections(bytes);
    let programs = super::cpu::Programs::read(&sections1).ok()?;
    let strings = sections(sections1.get(5)?);
    let menus = sections(sections1.get(6)?);
    let (positions, pool, commands, names) = (strings.get(6)?, strings.get(7)?, strings.get(8)?, strings.get(9)?);
    let mut guide = Guide::default();
    for (category, entries) in guide.iter_mut().enumerate() {
        let menu = menus.get(category)?;
        let count = u32::from_le_bytes(menu.get(..4)?.try_into().ok()?) as usize;
        if count > 496 {
            return None;
        }
        for row in menu.get(4..4 + count * 4)?.as_chunks::<4>().0 {
            let setup = half(row, 0)?;
            let id = half(row, 1)?;
            let name = half(names, id)?;
            // Unused rows and bonus styles alias the first input string.
            if name == 0 {
                continue;
            }
            let name = label(pool, name)?;
            let command = label(pool, half(commands, id)?)?;
            // The optional prefix already supplies the approach or stance.
            // Don't add the CPU's synthetic crouch / run a second time.
            let mut inputs = (|| {
                let mut pads = if setup == 0 { vec![] } else { programs.inputs(setup)? };
                pads.extend(programs.inputs(id)?);
                Some(pads)
            })()
            .unwrap_or_default();
            // The position table follows the command ID even for
            // repeated entries in the curated lists.
            let start = match half(positions, id)? {
                0 => Start::Normal,
                1 => Start::Close,
                2 => Start::Right,
                3 => Start::Left,
                4 => Start::Behind,
                5 if category == 3 => Start::Crouching,
                9 if category == 3 => Start::DownedTarget,
                side @ (11 | 12) => Start::Down(side - 11),
                _ if category == 3 => Start::Close,
                _ => Start::Normal,
            };
            // These programs wait for a knockdown before the first
            // direction or chord. Positioning already starts on the floor.
            if matches!(start, Start::Down(_) | Start::DownedTarget)
                && let Some(first) = inputs.iter().position(|p| *p != Pad::default())
            {
                inputs.drain(..first);
            }
            entries.push(Technique { name, command, inputs, start });
        }
    }
    Some(guide)
}

pub struct Entry {
    pub input: String,
    pub first: usize,
    pub last: usize,
    pub duration: usize,
    pub damage: i32,
    pub row: usize,
}
fn notation(direction: u8, buttons: u8) -> String {
    let mut keys = match direction {
        1 => "DB",
        2 => "D",
        3 => "DF",
        4 => "BCK",
        6 => "F",
        7 => "UB",
        8 => "U",
        9 => "UF",
        _ => "",
    }
    .to_owned();
    for (bit, name) in [(1, "A"), (2, "B"), (4, "K"), (8, "G")] {
        if buttons & bit != 0 {
            if !keys.is_empty() {
                keys.push('+');
            }
            keys.push_str(name);
        }
    }
    keys
}
pub fn pad_label(p: Pad, facing: f32) -> String {
    let right = i8::from(p.right) - i8::from(p.left);
    let forward = if facing < 0. { -right } else { right };
    let vertical = i8::from(p.up) - i8::from(p.down);
    notation((5 + forward + 3 * vertical) as u8, p.buttons)
}
impl Style {
    pub fn command_list(&self) -> Vec<Entry> {
        self.commands
            .0
            .iter()
            .map(|&(key, id)| {
                let attack = &self.strikes[id];
                let lead = match key.motion {
                    Motion::Standing => "",
                    Motion::Running => "Run ",
                    Motion::LateJump => "Air ",
                    Motion::QuarterForward => "D DF ",
                    Motion::QuarterBack => "D DB ",
                    Motion::Crouching if key.buttons == 0 => "Crouch DB D ",
                    Motion::Crouching => "Crouch ",
                    Motion::Rising => "Rise ",
                };
                Entry { input: format!("{lead}{}", notation(key.direction, key.buttons)), first: attack.start, last: attack.end, duration: attack.duration, damage: attack.damage, row: attack.row }
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_directories_and_unterminated_labels_are_rejected() {
        assert!(guide(&[0; 32]).is_none());
        assert!(label(&[b'A'; 256], 0).is_none());
        assert!(label(b"\0", 1).is_none());
        assert_eq!(label(b"X;$r220[6A]\0", 0).as_deref(), Some("X [6A]"));
    }

    #[test]
    #[ignore = "requires a US disc export in OK_SC2"]
    fn play_disc_commands_through_both_sides() -> anyhow::Result<()> {
        use super::super::{Action, Fight};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut count = 0;
        for slot in (0..24).filter(|n| !matches!(n, 18 | 19)) {
            let mut fight = Fight::on_stage(&root, [slot, 2], 20)?;
            fight.training = true;
            let style = fight.actors[0].style.clone();
            assert_eq!(style.guide.iter().all(Vec::is_empty), matches!(slot, 20..=22));
            for (tab, entries) in style.guide.iter().enumerate() {
                for (index, row) in entries.iter().enumerate() {
                    count += 1;
                    assert!(!row.name.is_empty() && !row.command.is_empty() && !row.inputs.is_empty());
                    assert!(row.inputs.len() <= 600);
                    // Only compare sequences independently observed in
                    // US Practice. Other entries exercise the controller,
                    // movement and recovery paths without claiming parity.
                    let expected: &[usize] = match (slot, tab, index) {
                        (0, 0, 0) => &[191, 300],
                        (2, 0, 24) => &[330],
                        (2, 1, 27) => &[404],
                        (2, 4, 2) => &[442, 441, 352],
                        (2, 4, 3) => &[442, 356],
                        (2, 4, 4) => &[442, 359],
                        (2, 4, 5) => &[442, 452],
                        (2, 4, 6) => &[442, 360],
                        (2, 4, 8) => &[442, 355],
                        (2, 4, 10) => &[442, 463, 464],
                        (2, 4, 12) => &[442, 456],
                        (2, 4, 14) => &[388],
                        (2, 4, 19) => &[445],
                        (3, 0, 0) => &[176, 269, 335],
                        (3, 0, 17) => &[273, 274],
                        (3, 0, 19) => &[273, 275, 335],
                        (3, 4, 0) => &[179, 368, 369, 370],
                        (3, 4, 2) => &[179, 371, 372, 390, 391, 392],
                        (3, 4, 4) => &[179, 373, 298, 299],
                        (3, 4, 6) => &[179, 373, 441],
                        (3, 4, 7) => &[183, 383],
                        (3, 4, 8) => &[183, 384, 442, 364, 365],
                        (3, 4, 10) => &[183, 385, 313],
                        (3, 4, 11) => &[176, 269, 375, 376],
                        (3, 4, 12) => &[176, 269, 375, 433],
                        (3, 4, 15) => &[176, 269, 377, 378, 379, 380],
                        (3, 4, 18) => &[176, 269, 381, 374],
                        (3, 4, 19) => &[184, 386, 388, 389],
                        (3, 4, 20) => &[184, 390, 391, 367],
                        (3, 4, 22) => &[184, 390, 391, 392],
                        (3, 4, 24) => &[184, 393],
                        (3, 4, 25) => &[350, 395],
                        (3, 4, 27) => &[350, 397, 443, 398, 337],
                        (3, 4, 29) => &[350, 400, 405],
                        (4, 4, 41) => &[437],
                        (6, 1, 31) => &[296],
                        (6, 1, 20) => &[389],
                        (6, 1, 21) => &[386, 388],
                        (6, 1, 24) => &[331, 332],
                        (6, 1, 27) => &[356],
                        (6, 4, 0) => &[463],
                        (7, 0, 14) => &[355, 356, 357, 358, 359],
                        (14, 0, 15) => &[346],
                        (14, 0, 17) => &[355],
                        (14, 0, 19) => &[350, 351],
                        (14, 0, 20) => &[349],
                        (14, 0, 21) => &[348],
                        (14, 0, 22) => &[353, 354],
                        (14, 0, 30) => &[342, 343],
                        (16, 4, 3) => &[307, 316],
                        _ => &[],
                    };
                    for side in [1., -1.] {
                        fight.reset();
                        row.position(&mut fight)?;
                        for a in &mut fight.actors {
                            a.position.x *= side;
                            if side < 0. {
                                a.yaw += std::f32::consts::PI;
                            }
                        }
                        let mut rows = vec![];
                        let mut started = false;
                        // Play through the final stance as well as the attack.
                        let full_route = slot == 3 && !expected.is_empty();
                        let tail = if full_route { 240 } else { 105 };
                        for mut p in row.inputs.iter().copied().chain(std::iter::repeat_n(Pad::default(), tail)) {
                            if side < 0. {
                                std::mem::swap(&mut p.left, &mut p.right);
                            }
                            fight.step([p, Pad::default()]);
                            started |= matches!(fight.actors[0].action, Action::Strike(_) | Action::Reach(_) | Action::Throwing);
                            if let Some(r) = fight.actors[0].motion_rows()[0]
                                && rows.last() != Some(&r)
                            {
                                rows.push(r);
                            }
                            assert!(fight.actors.iter().all(|a| a.position.is_finite() && a.yaw.is_finite()));
                        }
                        assert!(started, "no action for slot {slot} tab {tab} index {index} side {side}");
                        if full_route {
                            assert_eq!(rows, expected, "Maxi tab {tab} index {index} side {side}");
                        } else {
                            assert!(rows.starts_with(expected), "slot {slot} tab {tab} index {index} side {side} observed {rows:?} expected {expected:?}");
                        }
                    }
                }
            }
        }
        assert_eq!(count, 2530);
        Ok(())
    }
    #[test]
    fn opposing_inputs_use_the_same_notation() {
        let input = Pad { buttons: 3, down: true, left: true, ..Default::default() };
        assert_eq!(pad_label(input, -1.), "DF+A+B");
        assert_eq!(pad_label(input, 1.), "DB+A+B");
        assert_eq!(pad_label(Pad::default(), 1.), "");
    }
}
