//! The PS2 game's fight (engine addition): its start as the game makes it after the character select (the fighters'
//! scripts and objects, the fight's common script), the fight then running from the game's own scripts on the
//! script VM and the program's code they call, ported (`ops`, `vm`).
//!
//! State: in the RAM (the fighters' objects are their scripts' work areas, at `FIGHTERS`)
//!
//! The game's start of a fight (0x12aedc): each side's fighter script `CHR/<code>/0000` at priority 0x13 (0x136ad4
//! for a player's side from its record, 0x136b78 for the computer's), its object initialised (0x1369d0), then the
//! common script `cmn/001/0000` at priority 3 run once at once (0x12fc74).

use super::title::FightChoice;
use super::Machine;

/// The fighters' objects (4 slots, the fighters' work areas), the program's characters' codes (by number, 0 the
/// common one), the players' records (0x58 bytes each), the mode words' flags.
const FIGHTERS: u32 = 0x001f_54f8;
const CHARACTER_CODES: u32 = 0x001f_8de0;
const PLAYERS: u32 = 0x001f_5394;
const MODE_FLAGS: u32 = 0x001f_5288;

impl Machine {
    /// A fighter's script for character `ch` (`CHR/<code>/0000`) started at priority 0x13: (its task, its object).
    fn fighter_script(&mut self, ch: u32) -> (u32, u32) {
        let at = self.ram.r32(CHARACTER_CODES + 4 * ch.min(15));
        let code = self.ram.cstr(at);
        let t = self.run_script(&format!("chr/{}/0000", code.to_ascii_lowercase()), 0x13, 0);
        if t == 0 {
            return (0, 0);
        }
        let v = self.ram.r32(t + 0x18);
        (t, self.ram.r32(v + 0x50))
    }

    /// A fighter's object made (0x1369d0): its state, its task `t`, and (for a player's side) its record's fields.
    fn fighter_init(&mut self, f: u32, rec: u32, t: u32) {
        self.ram.w32(f, 1);
        for (o, v) in [(6u32, 0u16), (8, 0), (0x12, 0), (0x16, 100)] {
            self.ram.w16(f + o, v);
        }
        for o in [0x18u32, 0x20, 0x24, 0x28] {
            self.ram.w32(f + o, 0);
        }
        self.ram.w32(f + 0x1c, t);
        if rec != 0 {
            let h = |m: &Self, o: u32| m.ram.r16(rec + o);
            let pairs = [(4u32, 4u32), (8, 8), (0xa, 0xe), (0xc, 4), (0xe, 0xa), (0x10, 0xc), (0x16, 0x2c)];
            for (to, from) in pairs {
                let v = h(self, from);
                self.ram.w16(f + to, v);
            }
            self.ram.w32(f + 0x124, self.ram.r32(rec + 0x1c));
            self.ram.w32(f + 0x18, rec);
        }
        for k in 0..4u32 {
            for w in 0xcu32..=0x13 {
                self.ram.w32(f + 4 * (k * 0xe + w), 0);
            }
        }
        self.ram.w32(f + 4 * 0x206, 0);
        for w in [0x43u32, 0x44, 0x45] {
            self.ram.w32(f + 4 * w, 0);
        }
    }

    /// A computer fighter of character `ch` (costume `costume`) made in the fighter table's slot `slot` (0..4) by the
    /// game's own 0x136b78 (its script, its play block, strength 0x4b): its task, 0 when none. (Engine: the 4-fighter
    /// modes' third and fourth fighters; the game's table has four slots, its fighters' code looks through all.)
    pub fn battle_add_fighter(&mut self, slot: u32, ch: u32, costume: u32) -> u32 {
        self.f_136b78(slot, 0x10, ch, costume, 0, 0x4b, 0)
    }

    /// The fight the select chose started (0x12aedc for an arcade game: player 1 from its record, the computer's
    /// side from the ladder), then the common script.
    pub fn battle_start(&mut self, choice: FightChoice) -> u32 {
        // (engine: the C library's seed drawn when the app asks for randomness, `cpu`)
        self.cpu_seed_fight();
        let rec = PLAYERS;
        if self.ram.r16(rec + 0xa) == 0 {
            self.ram.w16(rec + 0xa, 1);
        }
        let (t, f) = self.fighter_script(choice.fighters[0].0);
        if f != 0 {
            self.ram.w32(FIGHTERS, f);
            self.ram.w32(rec + 0x28, f);
            self.fighter_init(f, rec, t);
            // the record's round counters (0x12e8b0)
            self.ram.w32(rec + 0x3c, 0);
            self.ram.w32(rec + 0x44, self.ram.r32(rec + 0x44).wrapping_add(1));
            self.ram.w32(rec + 0x54, 0);
        }
        let (t, f) = self.fighter_script(choice.fighters[1].0);
        if f != 0 {
            self.ram.w32(FIGHTERS + 4, f);
            self.fighter_init(f, 0, t);
            self.ram.w16(f + 4, 1);
            self.ram.w16(f + 8, 0);
            self.ram.w16(f + 10, self.ram.r16(0x001f_52ac));
            self.ram.w16(f + 0xc, 1);
            self.ram.w16(f + 0xe, choice.fighters[1].0 as u16);
            self.ram.w16(f + 0x10, choice.fighters[1].1 as u16);
        }
        // the common script, run once at once (0x12fc74)
        self.ram.w32(MODE_FLAGS, self.ram.r32(MODE_FLAGS) | 0x80);
        let c = self.run_script("cmn/001/0000", 3, 0);
        if c != 0 {
            self.task_update(c, 0);
        }
        c
    }
}

impl Machine {
    /// Op 26: the fighters' frame, step by step (the program's fighter code, 0x136c78..0x13d150); the steps the port
    /// has: 4 the pose (0x136fe0: the fighter's model object at +0x110 posed; what follows it is not ported yet), 9 /
    /// 0xa the n-th other fighter (0x137438 / 0x1374b0), 0xb the fighter's target (0x137534).
    pub(super) fn op_fighter(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let (f, arg) = (self.ram.r32(a), self.ram.r32(b));
        match sub {
            // the fighter's model posed, then 0x1376b4 and 0x13bf40 (0x136fe0)
            4 => {
                let o = self.ram.r32(f + 0x110);
                if o != 0 {
                    self.pose(o);
                }
                self.f_1376b4(f);
                self.f_13bf40(f);
            }
            9 | 0xa => {
                let v = self.other_fighter(f, arg as i32, sub == 0xa);
                self.ram.w32(regs + super::vm::T_R19, v);
                self.ram.w32(regs + super::vm::T_RESULT, v);
            }
            0xb => {
                self.ram.w32(f + 0x24, arg);
                let w = if arg == 0 { 0 } else { self.ram.r32(arg + 0x1c) };
                self.ram.w32(f + 0x20, w);
            }
            _ => return None,
        }
        Some(next)
    }

    /// The `n`-th live fighter other than `f` (0x137438; `targeting`: only those whose target is `f`, 0x1374b0).
    fn other_fighter(&self, f: u32, n: i32, targeting: bool) -> u32 {
        let mut seen = 0;
        for k in 0..4u32 {
            let o = self.ram.r32(FIGHTERS + 4 * k);
            if o == 0 || o == f || self.ram.r32(o) & 1 == 0 {
                continue;
            }
            if targeting && self.ram.r32(o + 0x24) != f {
                continue;
            }
            seen += 1;
            if n == 0 || seen >= n {
                return o;
            }
        }
        0
    }
}
