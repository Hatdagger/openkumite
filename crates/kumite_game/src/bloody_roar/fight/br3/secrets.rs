//! The game's secrets open (engine addition): what BR3 opens as it is played, open from the start unless the
//! player asks for the original's progression (`Machine::secrets_open`, the app's `--locked`). The game keeps them
//! in its options block (saved with it on the memory card):
//! - 0x1f4bd4 bits 0 / 1: the hidden characters (0xd Kohryu after clearing the arcade, 0xe Uranus after him; the
//!   select and the menus offer 13 / 14 characters, 0x1babf8);
//! - 0x1f4bd0: a bit per character that cleared the arcade (bit = the character's number; the Pictures' endings);
//! - 0x1f4bdc and its copy 0x20d5f4 (the game's word the title script asks, op 22.16 sub 3): the extra modes'
//!   bits 0x4 .. 0x200 (the options' extra settings the title script offers once opened).
//!
//! They are set at the boot (after the options' defaults) and after a save is loaded (0x12d3e8), so a save made
//! with them open keeps them, and a save made locked opens with them too; with `secrets_open` false the save's own
//! (or the defaults) stay.
//!
//! State: in the RAM (the options block)

use super::Machine;

/// The options' unlock words.
const CLEARED: u32 = 0x001f_4bd0;
const HIDDEN: u32 = 0x001f_4bd4;
const EXTRAS: u32 = 0x001f_4bdc;
/// The game's copy of the extra modes' word (gp - 0x68fc).
const EXTRAS_COPY: u32 = 0x0020_d5f4;
/// Every character's clear bit (1..=14), both hidden characters, every extra mode the title script asks for.
const ALL_CLEARED: u32 = 0x7ffe;
const ALL_HIDDEN: u32 = 3;
const ALL_EXTRAS: u32 = 0x3fc;

impl Machine {
    /// The secrets opened when `secrets_open`.
    pub(crate) fn secrets_apply(&mut self) {
        if !self.secrets_open {
            return;
        }
        for (at, bits) in [(CLEARED, ALL_CLEARED), (HIDDEN, ALL_HIDDEN), (EXTRAS, ALL_EXTRAS), (EXTRAS_COPY, ALL_EXTRAS)] {
            let v = self.ram.r32(at);
            self.ram.w32(at, v | bits);
        }
    }

    /// The original's progression asked for (`--locked`): nothing opened past what the save has. At the start the
    /// options are the defaults again (the boot opened the secrets), so the unlock words are cleared.
    pub fn secrets_lock(&mut self) {
        self.secrets_open = false;
        for at in [CLEARED, HIDDEN, EXTRAS, EXTRAS_COPY] {
            self.ram.w32(at, 0);
        }
    }
}
