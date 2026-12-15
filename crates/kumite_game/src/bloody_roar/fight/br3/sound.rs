//! The program's sound requests (engine addition): its request queue and the sound library's calls to the IOP's
//! sound driver, ported; what the driver receives is handed to the engine's audio as `SoundCmd`s.
//!
//! State: `Machine::sound_cmds` (taken by the engine each frame)
//!
//! The game's code asks for sounds through the queue 0x1c5128 (64 entries of 16 bytes at 0x210fc8: +0 the request,
//! 0x1xx music / 0x3xx effect with the request's kind in the low byte, +2 its argument, +6 a delay in frames, +8 a
//! word the queue does not read; the count at gp - 0x6228). The frame's end (0x11e788) runs it (0x1c5250, `prog`):
//! the effects' requests go to 0x1c4fd4 (kind 0 play: 0x1c8d44, the sound RPC 0x300 with the number and a request
//! naming the bank slot; 3 stop: 0x1c8df0 / 0x1c8dc4), the music's to 0x1c4f30 (0 the stream of a track, 1 / 2 pause
//! and resume, 3 / 4 stop). The sound RPC (0x1c9040) is the boundary: the IOP module (SSM, "Spu_Sound_Manager"
//! 1.42) plays it all, so the commands it receives are recorded here (`sound_rpc`) for the engine's model of that
//! driver (`audio::br3`).

use super::Machine;

pub use crate::bloody_roar::output::br3_sound::{MovieFile, SeParam, SoundCmd};

/// The queue's entries, their count.
const QUEUE: u32 = 0x0021_0fc8;
const QUEUE_COUNT: u32 = 0x0020_dcc8;
/// The sound flags (gp - 0x5ef0: 1 bank 0's effects on, 2 the other banks', 0x10 the music on; 4 / 0x20 the
/// options' effects / music off).
const SOUND_FLAGS: u32 = 0x0020_e000;

impl Machine {
    /// 0x1c5128 as the most callers use it: the request a0 with the argument a1, the word 0x7f00, no delay.
    pub(crate) fn f_1c5128(&mut self, a0: u32, a1: u32) -> u32 {
        self.f_1c5128_4(a0, a1, 0x7f00, 0)
    }

    /// 0x1c5128: a sound request queued (a0 the request, a1 its argument, a2 a word kept at +8, a3 the delay in
    /// frames). A request of kind 0 with a negative argument does nothing; request 0 empties the queue (0x1c5218);
    /// a request with 0x1000 removes the queued entries of its request (0xfff) and argument; else the first free
    /// entry takes it when the queue has room. The program's v0 is what it left there: 0.
    pub(crate) fn f_1c5128_4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if a0 & 0xff == 0 && (a1 as i32) < 0 {
            return 0;
        }
        if a0 == 0 {
            self.f_1c5218();
            return 0;
        }
        if a0 & 0x1000 != 0 {
            for i in 0..0x40u32 {
                let e = QUEUE + 16 * i;
                if (self.ram.r16(e) as u32 & 0xfff) == (a0 & 0xfff) && self.ram.ri16(e + 2) as i32 == a1 as i32 {
                    self.ram.w16(e, 0);
                    let c = self.ram.r32(QUEUE_COUNT).wrapping_sub(1);
                    self.ram.w32(QUEUE_COUNT, c);
                }
            }
            return 0;
        }
        if self.ram.ri32(QUEUE_COUNT) >= 0x40 {
            return 0;
        }
        let mut e = QUEUE;
        for i in 0..0x40u32 {
            e = QUEUE + 16 * i;
            if self.ram.ri16(e) == 0 {
                break;
            }
        }
        self.ram.w16(e, a0 as u16);
        self.ram.w16(e + 2, a1 as u16);
        self.ram.w16(e + 6, a3 as u16);
        self.ram.w16(e + 8, a2 as u16);
        let c = self.ram.r32(QUEUE_COUNT).wrapping_add(1);
        self.ram.w32(QUEUE_COUNT, c);
        0
    }

    /// 0x1c3fe8: the sound's start at boot (a0 < 0: the word gp - 0x6220 0x6000, else a0): the bank slots emptied
    /// (0x1c4044), the common banks loaded into slots 0 and 1 (0x1c467c), the reverb on (0x1c4830).
    pub(crate) fn f_1c3fe8(&mut self, a0: u32) {
        self.f_1c4044();
        self.ram.w32(0x0020_dcd0, if (a0 as i32) < 0 { 0x6000 } else { a0 });
        self.f_1c467c(0, 0);
        self.f_1c467c(0, 1);
        self.f_1c4830();
    }

    /// 0x1c50c8: the sound flags set to a0 (the boot gives 0x13: both banks' effects and the music on).
    pub(crate) fn f_1c50c8(&mut self, a0: u32) {
        self.ram.w32(SOUND_FLAGS, a0);
    }

    /// The sound RPC `cmd` with its marshalled buffer at `b` (0x1c9040, just before the call): what the IOP's driver
    /// receives, recorded for the engine (`sound_cmds`). The stream's start is recorded by 0x1c8e44 (the request
    /// carries the file's place on the disc, the engine needs its name).
    pub(crate) fn sound_rpc(&mut self, cmd: u32, b: u32) {
        let r = |m: &Self, o: u32| m.ram.r32(b + o);
        let c = match cmd {
            0x100 => {
                // the driver's configuration: +0x18 / +0x20 the CFG's buffer and size, +0x60 / +0x68 the WFP's
                let (cfg, wfp) = (self.sound_file(r(self, 0x18), r(self, 0x20)), self.sound_file(r(self, 0x60), r(self, 0x68)));
                SoundCmd::LoadBank { slot: 0, cfg, wfp }
            }
            0x10a => {
                let (cfg, wfp) = (self.sound_file(r(self, 8), r(self, 0x10)), self.sound_file(r(self, 0x50), r(self, 0x58)));
                SoundCmd::LoadBank { slot: r(self, 0), cfg, wfp }
            }
            0x300 => {
                let p = b + 4;
                // the driver reads the parameters when their first word (the flags) is set (0x9d0)
                let param = (r(self, 4) != 0).then(|| SeParam {
                    flags: self.ram.r32(p),
                    volume: self.ram.r8(p + 4),
                    pan: self.ram.r8(p + 5),
                    pitch: self.ram.ri16(p + 6),
                    reverb: self.ram.r8(p + 8),
                    bank: self.ram.ri8(p + 9),
                });
                SoundCmd::Play { number: r(self, 0), bank: 0, param }
            }
            0x310 => {
                for k in 0..r(self, 0).min(0x40) {
                    let w = r(self, 4 + 4 * k);
                    self.sound_cmds.push(SoundCmd::Play { number: w & 0xffff, bank: (w as i32 >> 16) as u32, param: None });
                }
                return;
            }
            0x303 => SoundCmd::StopEntry { number: r(self, 0), bank: r(self, 4) },
            0x301 if r(self, 0) == 0 => SoundCmd::StopAll,
            0x30e => SoundCmd::SeVolume(r(self, 0)),
            0x105 => SoundCmd::SoundMode(r(self, 0)),
            // the driver passes the bytes when their word is nonzero (its RPC handler, SSM 0x63c)
            0x104 => SoundCmd::Effect { mask: r(self, 0), param: (r(self, 4) != 0).then(|| r(self, 4).to_le_bytes()) },
            0x10b => match r(self, 4) {
                1 => SoundCmd::EffectSwitch { mask: r(self, 0), on: true },
                2 => SoundCmd::EffectSwitch { mask: r(self, 0), on: false },
                _ => return,
            },
            0x401 => SoundCmd::MusicStop { fade: r(self, 4) },
            0x405 => SoundCmd::MusicVolume(r(self, 0)),
            0x406 => match r(self, 4) {
                1 => SoundCmd::MusicPause(true),
                2 => SoundCmd::MusicPause(false),
                _ => return,
            },
            // the others the game sends only ask (nothing audible): 0x102 `sysGetStatus`, 0x107 `sysGetVersion`,
            // 0x108 `sysGetMemInfo`, 0x302 `seGetStatus`, 0x407 `pcmGetTransStatus`; 0x400 is recorded by 0x1c8e44
            _ => return,
        };
        self.sound_cmds.push(c);
    }

    /// A bank file the program read into its buffer for the driver: its bytes.
    fn sound_file(&self, at: u32, size: u32) -> Vec<u8> {
        if at == 0 || size == 0 || size > 0x0100_0000 {
            return Vec::new();
        }
        self.ram.slice(at, size as usize).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoFiles;
    impl super::super::GameFiles for NoFiles {
        fn read(&self, _: &str) -> Option<Vec<u8>> {
            None
        }
    }

    fn machine() -> Machine {
        // no executable: the RAM as the boot leaves the words these functions read (zero)
        let mut m = Machine::with_ram(super::super::ram::Ram::default(), Box::new(NoFiles));
        m.ram.w32(QUEUE_COUNT, 0);
        m
    }

    #[test]
    fn queued_effect_plays_after_its_delay() {
        let mut m = machine();
        m.f_1c50c8(0x13);
        m.f_1c5128_4(0x300, 0x204, 0x7f00, 2);
        m.f_1c5128(0x300, 9);
        assert_eq!(m.ram.r32(QUEUE_COUNT), 2);
        // a frame plays one request: the undelayed one (bank 0, number 9); the delayed one counts down
        m.f_1c5250();
        let plays: Vec<_> = m.sound_cmds.drain(..).filter(|c| matches!(c, SoundCmd::Play { .. })).collect();
        assert_eq!(plays.len(), 1);
        assert!(matches!(&plays[0], SoundCmd::Play { number: 9, param: Some(p), .. } if p.bank == 0 && p.flags == 0x20));
        m.f_1c5250();
        assert!(m.sound_cmds.drain(..).all(|c| !matches!(c, SoundCmd::Play { .. })));
        m.f_1c5250();
        let plays: Vec<_> = m.sound_cmds.drain(..).filter(|c| matches!(c, SoundCmd::Play { .. })).collect();
        assert!(matches!(&plays[..], [SoundCmd::Play { number: 4, param: Some(p), .. }] if p.bank == 2));
        assert_eq!(m.ram.r32(QUEUE_COUNT), 0);
    }

    #[test]
    fn effects_off_drop_the_request() {
        let mut m = machine();
        m.f_1c50c8(0x13 | 4);
        m.f_1c5128(0x300, 9);
        m.f_1c5250();
        assert!(m.sound_cmds.iter().all(|c| !matches!(c, SoundCmd::Play { .. })));
        // the request is done (dropped), not kept
        assert_eq!(m.ram.r32(QUEUE_COUNT), 0);
    }
}
