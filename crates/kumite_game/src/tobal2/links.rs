//! Action links initialized by the static part of a fighter script.
//! Timed commands and conditional state changes are a separate pass.
use super::action::Playback;
use anyhow::{bail, Context, Result};

#[derive(Default, Copy, Clone)]
struct Link {
    target: u16,
    start: u8,
    end: u8,
    deferred: u8,
}

const SLOTS: usize = 115;
pub struct Links {
    slots: [Link; SLOTS],
    frames: u8,
}

/// Result after the caller has matched a command to a slot. The decision
/// uses the current action frame, before the next simulation tick.
#[derive(Debug, PartialEq, Eq)]
pub enum FollowUp {
    Start(u16),
    Buffer { action: u16, delay: i16 },
}

impl Playback<'_> {
    /// Read once on action entry. Slots with a target but no input
    /// window can still be referenced by the move script.
    pub fn links(&self) -> Result<Links> {
        Links::read(self.action().script, self.frames())
    }
}

impl Links {
    pub(super) fn read(mut script: &[u8], frames: u8) -> Result<Self> {
        let mut slots = [Link::default(); SLOTS];
        while let Some(&op) = script.first() {
            // Initializers end at a terminator or the first timed event.
            let size = match op {
                0 | 0x80.. => break,
                2 | 3 | 5..=8 | 10 | 12 | 14 | 0x11 | 0x12 | 0x14..=0x16 | 0x1f | 0x23 | 0x27 | 0x28 | 0x2c | 0x2f => 4,
                1 | 4 | 9 | 11 | 13 | 0x10 | 0x13 | 0x1a | 0x1e | 0x24 | 0x25 | 0x2b => 8,
                15 | 0x1c | 0x22 | 0x2d => 12,
                0x1b | 0x20 => 20,
                _ => bail!("unknown Tobal 2 action initializer {op:#x}"),
            };
            let (cmd, rest) = script.split_at_checked(size).context("short Tobal 2 action initializer")?;
            script = rest;
            if matches!(op, 7 | 9 | 0x22) {
                let slot = slots.get_mut(usize::from(cmd[1])).context("bad Tobal 2 input slot")?;
                slot.target = u16::from_le_bytes([cmd[2], cmd[3]]);
                if op == 9 {
                    slot.start = cmd[4];
                    slot.end = cmd[5];
                    slot.deferred = cmd[6];
                } else if op == 0x22 {
                    slot.start = cmd[4];
                    slot.end = cmd[6];
                }
            }
        }
        Ok(Self { slots, frames })
    }

    pub fn target(&self, slot: u8) -> Option<u16> {
        let id = self.slots.get(usize::from(slot))?.target;
        (id != 0).then_some(id)
    }

    /// Evaluate an unconditional input link. Early inputs are buffered
    /// until the opening frame. The closing frame itself is too late.
    pub fn follow_up(&self, slot: u8, frame: u8) -> Option<FollowUp> {
        let link = self.slots.get(usize::from(slot))?;
        if frame == 0 || frame > self.frames || frame >= link.end || link.target == 0 {
            return None;
        }
        let next = i16::from(frame) + 1;
        let delay = if link.deferred != 0 {
            if next < i16::from(link.start) {
                return None;
            }
            i16::from(link.deferred) - next
        } else if next < i16::from(link.start) {
            i16::from(link.start) - next
        } else {
            return Some(FollowUp::Start(link.target));
        };
        Some(FollowUp::Buffer { action: link.target, delay })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn reaction_initializer_covers_two_words() -> Result<()> {
        // Entry 0x1e in the size table at 0x800c595f.
        let record = [0x1e, 0, 1, 2, 3, 4, 5, 6, 7, 3, 42, 0];
        assert_eq!(Links::read(&record, 20)?.target(3), Some(42));
        assert!(Links::read(&record[..7], 20).is_err());
        Ok(())
    }
    #[test]
    fn buffer_before_window_and_expire_at_end() -> Result<()> {
        let links = Links::read(&[9, 1, 46, 1, 5, 8, 0, 0, 0x80, 0, 0, 0, 7, 1, 0, 0], 10)?;
        assert_eq!(links.follow_up(1, 0), None);
        assert_eq!(links.follow_up(1, 1), Some(FollowUp::Buffer { action: 302, delay: 3 }));
        assert_eq!(links.follow_up(1, 4), Some(FollowUp::Start(302)));
        assert_eq!(links.follow_up(1, 7), Some(FollowUp::Start(302)));
        assert_eq!(links.follow_up(1, 8), None);
        assert_eq!(links.follow_up(115, 7), None);
        Ok(())
    }

    #[test]
    fn deferred_commands_and_target_overrides() -> Result<()> {
        let links = Links::read(&[9, 1, 10, 0, 4, 8, 6, 0, 7, 1, 11, 0], 9)?;
        assert_eq!(links.follow_up(1, 2), None);
        assert_eq!(links.follow_up(1, 3), Some(FollowUp::Buffer { action: 11, delay: 2 }));
        assert!(Links::read(&[7, 115, 1, 0], 1).is_err());
        assert!(Links::read(&[9, 0, 0, 0], 1).is_err());
        assert!(Links::read(&[0x7f], 1).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "needs a converted SLPM-86033 archive with action tables"]
    fn disc_follow_ups() -> Result<()> {
        use super::super::action::Moves;
        use std::fs::read;
        let root = std::path::PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("OK_TOBAL2_EXPORT")?).join("parts");
        let tables = read(root.join("actions.bin"))?;
        let mut decisions = Sha256::new();
        let mut counts = [0usize; 3];
        for id in [616, 618] {
            let directory = read(root.join(format!("{id:04}_001.bin")))?;
            let motions = read(root.join(format!("{id:04}_002.bin")))?;
            let bank = Moves::read(&directory, &motions, &tables)?;
            for key in bank.ids() {
                let play = bank.select(key)?;
                let links = play.links()?;
                for (slot, link) in links.slots.iter().enumerate() {
                    decisions.update(link.target.to_le_bytes());
                    if link.target == 0 || link.end == 0 {
                        continue;
                    }
                    for frame in 1..=play.frames() {
                        let (kind, action, delay) = match links.follow_up(slot as u8, frame) {
                            None => (0, 0, 0),
                            Some(FollowUp::Start(action)) => (1, action, 0),
                            Some(FollowUp::Buffer { action, delay }) => (2, action, delay),
                        };
                        counts[kind as usize] += 1;
                        decisions.update([slot as u8, frame, kind]);
                        decisions.update(action.to_le_bytes());
                        decisions.update(delay.to_le_bytes());
                    }
                }
            }
        }
        assert_eq!(counts, [6425, 1474, 3222]);
        assert_eq!(format!("{:x}", decisions.finalize()), "932f5801def996358a8638bdd775a004c769efa3e863f6bab7455ffc7d43e422");
        Ok(())
    }
}
