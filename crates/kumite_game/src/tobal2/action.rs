//! One-based action IDs and phase timing. An action selects the clip, so
//! the caller cannot accidentally advance the hit window on a different clock.
use super::motion::{self, Bank, Clip};
use anyhow::{ensure, Result};
use ok_tobal2_converter::action::{Action, Directory, Tables};

pub struct Moves<'a> {
    directory: Directory<'a>,
    clips: Bank<'a>,
    tables: Tables<'a>,
}

impl<'a> Moves<'a> {
    /// The second and third blocks of one bundle and the shared table from
    /// the same export. No file-system or platform-specific loading here.
    pub fn read(directory: &'a [u8], motions: &'a [u8], tables: &'a [u8]) -> Result<Self> {
        let clips = Bank::read(motions)?;
        let directory = Directory::read(directory, clips.count())?;
        Ok(Self { directory, clips, tables: Tables::read(tables)? })
    }
    pub fn ids(&self) -> std::ops::Range<u16> {
        self.directory.ids()
    }
    pub fn select(&self, id: u16) -> Result<Playback<'a>> {
        let action = self.directory.action(id, &self.tables)?;
        let clip = self.clips.clip(action.clip)?;
        Ok(Playback::new(action, clip))
    }
}

/// A phase describes the base action timeline. Resolving a hit still requires
/// the script, the current fighter flags and a valid contact.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Phase {
    Unphased = 0,
    Startup,
    Active,
    Recovery,
    Complete,
}

#[derive(Debug, Copy, Clone)]
struct Timing([u8; 3]);
impl Timing {
    fn new(markers: [u8; 3], frames: u8) -> Self {
        Self(markers.map(|v| if v == u8::MAX { v } else { v.min(frames) }))
    }
    fn phase(self, frame: u8) -> Phase {
        let [start, stop, end] = self.0;
        if self.0 == [0; 3] {
            Phase::Unphased
        } else if frame < start {
            Phase::Startup
        } else if frame < stop {
            Phase::Active
        } else if frame < end {
            Phase::Recovery
        } else {
            Phase::Complete
        }
    }
}

pub struct Playback<'a> {
    clip: Clip<'a>,
    action: Action<'a>,
    timing: Timing,
}
pub struct Frame<'a> {
    pub phase: Phase,
    pub pose: Pose<'a>,
}
/// The first triplets are spatial targets in disc coordinates, including
/// the root. A different layout is used by clips without limb targets.
/// Angles are in units of 1/4096 of a full turn.
pub struct Pose<'a> {
    pub positions: &'a [[i16; 3]],
    pub angles: &'a [[i16; 3]],
    pub auxiliary: &'a [i16],
}

impl<'a> Pose<'a> {
    fn read(flags: u8, values: &'a [i16]) -> Result<Self> {
        let (points, rotations) = match flags & 15 {
            0 => (6, 14),
            1 => (1, 19),
            2 => (6, 16),
            _ => anyhow::bail!("unknown pose layout"),
        };
        ensure!(values.len() >= 3 * (points + rotations), "incomplete Tobal 2 pose");
        let (targets, rest) = values.split_at(points * 3);
        let (angles, auxiliary) = rest.split_at(rotations * 3);
        Ok(Self { positions: targets.as_chunks::<3>().0, angles: angles.as_chunks::<3>().0, auxiliary })
    }
}

impl<'a> Playback<'a> {
    fn new(action: Action<'a>, clip: Clip<'a>) -> Self {
        let timing = Timing::new(action.markers, clip.end_tick + 1);
        Self { clip, action, timing }
    }
    pub fn action(&self) -> &Action<'a> {
        &self.action
    }
    pub fn frames(&self) -> u8 {
        self.clip.end_tick + 1
    }
    /// The fight advances from frame 1. Motion data begins at tick 0.
    pub fn frame<'b>(&self, frame: u8, out: &'b mut [i16]) -> Result<Frame<'b>> {
        ensure!((1..=self.frames()).contains(&frame), "action frame outside clip");
        Ok(Frame { phase: self.timing.phase(frame), pose: Pose::read(self.clip.flags, motion::sample(&self.clip, frame - 1, out)?)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    #[test]
    fn transitions_use_half_open_intervals_and_allow_empty_windows() {
        let t = Timing::new([2, 4, 6], 6);
        assert_eq!([1, 2, 3, 4, 5, 6].map(|i| t.phase(i)), [Phase::Startup, Phase::Active, Phase::Active, Phase::Recovery, Phase::Recovery, Phase::Complete]);
        assert_eq!(Timing::new([2, 2, 9], 5).phase(2), Phase::Recovery);
        assert_eq!(Timing::new([0, 0, 0], 5).phase(5), Phase::Unphased);
        assert_eq!(Timing::new([2, 8, 9], 5).phase(5), Phase::Complete);
        assert_eq!(Timing::new([1, 255, 255], 5).phase(5), Phase::Active);
    }
    #[test]
    fn positioning_and_angle_layouts_stay_separate() -> Result<()> {
        let values = std::array::from_fn::<_, 73, _>(|i| i as i16);
        for (flags, points, rotations) in [(0, 6, 14), (0x11, 1, 19), (0x12, 6, 16)] {
            let pose = Pose::read(flags, &values)?;
            assert_eq!(pose.positions.len(), points);
            assert_eq!(pose.angles.len(), rotations);
            assert_eq!(pose.angles[0][0], (points * 3) as i16);
            assert_eq!(pose.auxiliary[0], ((points + rotations) * 3) as i16);
        }
        assert!(Pose::read(0, &values[..12]).is_err());
        Ok(())
    }
    #[test]
    fn frame_and_pose_use_one_timebase() -> Result<()> {
        let timeline = [0, 4, 2, 4, 12, 0, 0, 5, 20, 0, 0, 0, 1, 0, 0, 0, 2, 4, 5, 0];
        let mut data = vec![1, 0, 0, 0, 8, 0, 0, 0, 5, 30, 30, 0, 0, 5];
        data.resize(38, 0);
        data.extend([0, 0, 40, 0]);
        let tables = [0; ok_tobal2_converter::action::TABLE_SIZE];
        let bank = Moves::read(&timeline, &data, &tables)?;
        assert!(bank.select(1024).is_err());
        let play = bank.select(1025)?;
        let mut pose = [0; motion::MAX_CHANNELS];
        for (i, p) in [Phase::Startup, Phase::Active, Phase::Active, Phase::Recovery, Phase::Complete].into_iter().enumerate().rev() {
            let tick = play.frame(i as u8 + 1, &mut pose)?;
            assert_eq!((tick.phase, tick.pose.positions[0][0]), (p, i as i16 * 10));
        }
        assert!(play.frame(0, &mut pose).is_err());
        assert!(play.frame(6, &mut pose).is_err());
        Ok(())
    }
    #[test]
    #[ignore = "needs a converted SLPM-86033 archive with action tables"]
    fn reference_action_headers_and_fighter_phases() -> Result<()> {
        use anyhow::Context;
        use std::fs::read;
        let root = std::path::PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("OK_TOBAL2_EXPORT")?);
        let tables = read(root.join("parts/actions.bin"))?;
        let ids = super::super::exported_banks(&root)?;
        let mut records = Sha256::new();
        let mut phases = Sha256::new();
        let mut targets = Sha256::new();
        let mut frame_index = 0;
        let mut buffer = [0; motion::MAX_CHANNELS];
        for id in ids {
            let directory = read(root.join(format!("parts/{id:04}_001.bin")))?;
            let motions = read(root.join(format!("parts/{id:04}_002.bin")))?;
            let bank = Moves::read(&directory, &motions, &tables)?;
            for key in bank.ids() {
                let play = bank.select(key)?;
                let a = play.action();
                let start = a.script.as_ptr().addr() - directory.as_ptr().addr();
                let end = start + a.script.len();
                records.update(a.flags.to_le_bytes());
                records.update([play.frames(), u8::from(play.timing.0 != [0; 3])]);
                records.update(play.timing.0);
                records.update(a.pair);
                records.update(u16::try_from(start)?.to_le_bytes());
                records.update(u16::try_from(end)?.to_le_bytes());
                if matches!(id, 616 | 618) {
                    for t in 1..=play.frames() {
                        use super::super::placement::Anchor;
                        let frame = play.frame(t, &mut buffer)?;
                        phases.update([frame.phase as u8]);
                        let yaw = ((frame_index * 571) & 4095) as i16;
                        for anchor in [Anchor::Origin, Anchor::Root] {
                            for v in frame.pose.stage_targets([2845, -279, -4118], yaw, anchor).flatten() {
                                targets.update(v.to_le_bytes());
                            }
                        }
                        frame_index += 1;
                    }
                }
            }
        }
        assert_eq!(format!("{:x}", records.finalize()), "192ee2e7f00c53adec6cdbc9c2ad337a6196de1a18d8b82b59c208fa4a5687ba");
        assert_eq!(frame_index, 23_223);
        assert_eq!(format!("{:x}", targets.finalize()), "c07dc372a9d7f722bc94b70efac17b25908779da0d69990f3a9fe949764916ea");
        assert_eq!(format!("{:x}", phases.finalize()), "800175dba35f01c6a9fec614077dc4a5de125765d146bba489b7579e00bc82e4");
        Ok(())
    }
}
