//! Tekken 4's CPU (PAL 0x1C3D90; the Tekken 4 work's t4core/AI.md): the input of a fighter the game plays (+0x19D 1
//! out of practice's dummy, 0x19F9F4; TRAINING DUMMY 11 in practice), a pad a frame through the same input path as a
//! player's (0x19DBE0 with side 0: right is forward).
//!
//! Each frame the CPU's state (0x480 bytes a side at 0x363760, kept here byte for byte so PCSX2's traces compare) is
//! updated from both fighters (0x1C41E8: the moves, the walls around, the distance classes by the body's reach
//! 0x2B5A08), then the first of 23 behaviours that acts sets the pad (the picks gp-0x69fc: 0 a motion input still
//! playing, 1 the perception 0x1C6588, 2 throw breaks, ... 99 the default 0x1D0FC0). The behaviours weigh the
//! difficulty's parameters (0x2B3398: 5 levels x 8 stages of 120 bytes, the 4096ths of rand() & 0xFFF they test) and
//! pick moves from the fighter's own cancel lists (the candidates 0x3683E0, filtered by the move's reach bits and hit
//! level), whose command the pad then plays.
//!
//! Randomness is the game's rand() (0x2A3178) and its second draw gp-0x6198 (0x20E888): [`Rand`], shared by both
//! sides as on the PS2.

use super::{Fighter, MoveList};
use crate::detmath::DetMath;

/// The game's rand() (0x2A3178: newlib's LCG) and the second draw 0x20E888 adds to it (gp-0x6198: 5 x + 3 a draw).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rand {
    pub seed: u32,
    pub g2: u32,
    /// A PCSX2 trace's draws (value, gp-0x6198 then) to replay instead, oldest first (tests).
    pub replay: std::collections::VecDeque<(u32, u32)>,
}

impl Rand {
    /// rand() (0x2A3178): 0..0x7FFFFFFF.
    pub fn rand(&mut self) -> i32 {
        if let Some((v, g2)) = self.replay.pop_front() {
            self.g2 = g2;
            return v as i32;
        }
        self.seed = self.seed.wrapping_mul(0x41C6_4E6D).wrapping_add(0x3039);
        (self.seed & 0x7FFF_FFFF) as i32
    }

    /// 0..n (0x20E888 and its inlined copies: n x ((rand() + gp-0x6198) & 0x7FFF) / 32768, gp-0x6198 = 5 x + 3).
    pub fn below(&mut self, n: i32) -> i32 {
        let r = (self.rand() as u32).wrapping_add(self.g2) & 0x7FFF;
        self.g2 = self.g2.wrapping_mul(5).wrapping_add(3);
        n.wrapping_mul(r as i32) / 32768
    }

    /// rand() & 0xFFF < p: the parameters' 4096ths.
    fn chance(&mut self, p: i16) -> bool {
        (self.rand() & 0xFFF) < i32::from(p)
    }
}

/// The CPU's data (the pack's `t4/cpu.json`: ok_tekken4_converter's cpu.rs from the executable): the difficulty's
/// parameters (0x2B3398: 5 levels x 8 stages of 60 i16, the CPU's +0x334..+0x3AC; `demo` ATTRACT's 0x2B5990), the
/// bodies' reach (0x2B5A08 by +0x42: the distance classes' bounds), the moves' reach bits by class (0x2B5C00: the
/// CPU's own, the opponent's), the characters' own inputs (0x30CD50 +0xC: character, chances by level, the motion,
/// steps) and flags / step inputs (+0, +4, +8), the built-in step inputs; TEKKEN FORCE's own parameters (0x2B4658,
/// as `params`) and its boss's level and stage by difficulty and Force stage (0x30CEA0, 0x30CEF0).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Deserialize)]
pub struct Data {
    pub params: Vec<Vec<Vec<i16>>>,
    pub demo: Vec<i16>,
    #[serde(default)]
    pub force: Vec<Vec<Vec<i16>>>,
    #[serde(default)]
    pub force_levels: Vec<Vec<Vec<u32>>>,
    pub reach: Vec<Vec<i16>>,
    pub masks: Vec<Vec<u32>>,
    pub own: Vec<(i16, Vec<i16>, u16, Vec<u32>)>,
    pub chr: Vec<(u32, Option<Vec<u32>>, Option<Vec<u32>>)>,
    pub inputs: Inputs,
}

/// The built-in step inputs: the dash (gp-0x69e0), back dash (gp-0x69d8), step in (gp-0x69d0), sidesteps down / up
/// (0x30D4A0 / 0x30D4A8).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Deserialize)]
pub struct Inputs {
    pub dash: Vec<u32>,
    pub back_dash: Vec<u32>,
    pub step_in: Vec<u32>,
    pub sidesteps: Vec<Vec<u32>>,
}

impl Data {
    /// The pack's `t4/cpu.json`.
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        crate::data::load(path)
    }
    fn reach(&self, body: i16) -> [i16; 6] {
        let r = self.reach.get(body.max(0) as usize).map_or(&[][..], Vec::as_slice);
        std::array::from_fn(|k| r.get(k).copied().unwrap_or(0))
    }
}
/// The pad of a numpad direction (0x30D450 / 0x30D488: 1..9, 5 and 0 none).
const DIRS: [u16; 10] = [0, 0xC000, 0x4000, 0x6000, 0x8000, 0, 0x2000, 0x9000, 0x1000, 0x3000];
/// The pad of buttons 1-4 (gp-0x69e8).
const BUTTONS: [u16; 4] = [0x80, 0x10, 0x40, 0x20];
/// The candidates' table (0x3683E0: 180 of 12 bytes).
const CANDIDATES: usize = 180;

/// A move as the CPU keeps it (the PS2's record pointers +0xC0..): its index in its list, tagged (0 stays "none"); the
/// opponent's list's moves carry [`OPP_LIST`].
const MOVE: i32 = 0x4000_0000;
const OPP_LIST: i32 = 0x2000_0000;
/// A cancel entry (block 5, or block 6 with [`GROUP`]) and a motion input (block 10; [`DASHES`] + 1 / 2 the dashes).
const ENTRY: i32 = 0x1000_0000;
const GROUP: i32 = 0x0800_0000;
const INPUT: i32 = 0x0100_0000;
const DASHES: i32 = 0x0200_0000;
/// A lent list's borrower's own list ([`super::OWN`]): its moves, entries and inputs.
const HOME: i32 = 0x0400_0000;

/// One candidate (0x3683E0: +0 its flag: 1 live, 0 out but restorable, -1 struck; +4 the move it leads to; +8 the
/// cancel entry).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cand {
    flag: i16,
    mv: i32,
    entry: i32,
}

/// One side's CPU (its 0x480 bytes at 0x363760 + 0x480 side, kept byte for byte; 8 more for the pick history's
/// shift past its end, 0x1C47BC).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State(Vec<u8>);

impl Default for State {
    fn default() -> Self {
        State(vec![0; 0x488])
    }
}

impl State {
    pub fn w(&self, o: usize) -> i32 {
        self.0.get(o..o + 4).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn h(&self, o: usize) -> i16 {
        self.0.get(o..o + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))
    }
    fn hu(&self, o: usize) -> u16 {
        self.h(o) as u16
    }
    pub fn set(&mut self, o: usize, v: i32) {
        if let Some(b) = self.0.get_mut(o..o + 4) {
            b.copy_from_slice(&v.to_le_bytes());
        }
    }
    fn seth(&mut self, o: usize, v: i32) {
        if let Some(b) = self.0.get_mut(o..o + 2) {
            b.copy_from_slice(&(v as i16).to_le_bytes());
        }
    }
    fn add(&mut self, o: usize, d: i32) {
        self.set(o, self.w(o).wrapping_add(d));
    }
    fn addh(&mut self, o: usize, d: i32) {
        self.seth(o, i32::from(self.h(o)).wrapping_add(d));
    }
    /// A countdown (-1: off): one less a frame down to -1.
    fn tick(&mut self, o: usize) {
        if self.w(o) >= 0 {
            self.add(o, -1);
        }
    }
    /// The pad it plays (+6).
    pub fn pad(&self) -> u16 {
        self.hu(6)
    }
    /// The bytes as PCSX2's 0x480.
    pub fn bytes(&self) -> &[u8] {
        &self.0[..0x480]
    }
    pub fn from_bytes(b: &[u8]) -> Self {
        let mut s = State::default();
        s.0[..b.len().min(0x480)].copy_from_slice(&b[..b.len().min(0x480)]);
        s
    }
}

/// Both sides' CPUs and what they share: the candidates (0x3683E0) and the last pick (gp-0x69fc); rand() is the
/// fight's ([`crate::t4::Fight::rand`]: the camera draws from it too).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cpu {
    pub data: std::sync::Arc<Data>,
    pub side: [State; 2],
    pub cand: Vec<Cand>,
    pub pick: i32,
    /// A PCSX2 trace's requirement results (0x1A4620 from the CPU's code) to replay instead, oldest first, and the walls
    /// it sensed (+0x3CC..+0x40C, +0x414) (tests).
    pub reqs: std::collections::VecDeque<bool>,
    pub sensed: Option<Vec<i32>>,
    /// TEKKEN FORCE (0x25CB18): what its rules read of the fight this frame (the caller's).
    pub force: Option<ForceSeat>,
}

/// A CPU in TEKKEN FORCE: a soldier's (input 4) or the boss's; the one the player faces or the soldier nearest its
/// foe (0x1B41F8: 1P's +0x68, gp-0x5378 from 0x1B40B8), whether its foe faces it (+0x68), the frames since it was
/// placed (+0x2E4) and the game's difficulty (0x197C18).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ForceSeat {
    pub soldier: bool,
    pub targeted: bool,
    pub faced: bool,
    pub age: u32,
    pub difficulty: u32,
}

/// Where the game is, for the parameters (0x1C30E8): the mode (0x2A9878), the difficulty (0x197C18) and the stage
/// (0x2A9878 + 0x30).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub mode: i32,
    pub difficulty: usize,
    pub stage: usize,
}

/// A move record's bytes (block 8, 52; its pointer fields hold the list's indices).
#[derive(Clone, Copy)]
struct Rec([u32; 13]);

impl Rec {
    fn u8(&self, o: usize) -> u8 {
        (self.0[o / 4 % 13] >> (8 * (o % 4))) as u8
    }
    fn u16(&self, o: usize) -> u16 {
        (self.0[o / 4 % 13] >> (8 * (o % 4))) as u16
    }
    fn u32(&self, o: usize) -> u32 {
        self.0[o / 4 % 13]
    }
}

/// A cancel entry's bytes (block 5 / 6, 20: +0 the command, +4 its requirements, +8 the destination, +0xC the option,
/// +0x10 / +0x11 the window, +0x12 the frame (a group's count), +0x13 no input).
#[derive(Clone, Copy, Default)]
struct Ent([u32; 5], i32);

impl Ent {
    fn u8(&self, o: usize) -> u8 {
        (self.0[o / 4 % 5] >> (8 * (o % 4))) as u8
    }
    fn u16(&self, o: usize) -> u16 {
        (self.0[o / 4 % 5] >> (8 * (o % 4))) as u16
    }
    fn cmd(&self) -> u16 {
        self.u16(0)
    }
    fn dest(&self) -> u16 {
        self.u16(8)
    }
}

/// The special moves' gate (the switch 0x1C759C and its eight copies, on the destination + 0xC00 x character + 1): a
/// throw-like or unblockable move a CPU tries only by chance (some only above the lowest difficulty), others never.
fn special(id: u16, r: &mut Rand, difficulty: i32) -> bool {
    match id {
        0xFC | 0x3D61 | 0x9D1B => false,
        0x310F => r.rand() & 0x70 != 0,
        0xF7..=0xF9 | 0x18A | 0x9D0C | 0x9D19..=0x9D1A | 0x9D28 | 0xA8F7 => r.rand() & 0xA0 == 0,
        0x126 | 0x138 | 0xD44 | 0x193B | 0x251A | 0x312F | 0x3D24 | 0x491E | 0x5531 | 0x559E | 0x6119 | 0x6D6A | 0x7927 | 0x8528 | 0x9160 | 0x9D44 | 0x9D55 | 0xA914 | 0xA91F | 0xB528 | 0xC16A
        | 0xC17A | 0xCD2D | 0xD3A | 0x1923 | 0x252F | 0x3147 | 0x3D38 | 0x492D | 0x6129 | 0x6D4F | 0x7916 | 0x8524 | 0x914F | 0xB531 | 0xCD40 => difficulty != 0 && r.chance(0x400),
        0xE8..=0xEA
        | 0xCDC..=0xCDE
        | 0x18D2..=0x18D4
        | 0x24DD..=0x24DF
        | 0x2597
        | 0x2599..=0x259A
        | 0x30EE..=0x30F0
        | 0x3CE1..=0x3CE3
        | 0x48D8..=0x48DA
        | 0x54DD..=0x54DF
        | 0x60D0..=0x60D2
        | 0x6CE9..=0x6CEE
        | 0x84D8..=0x84DA
        | 0x90E3..=0x90E5
        | 0x9D07..=0x9D09
        | 0xA8D7..=0xA8D9
        | 0xB4DB..=0xB4DD
        | 0xC0F1..=0xC0F3
        | 0xCCD8..=0xCCDA
        | 0xCD72..=0xCD73
        | 0xCD75 => r.chance(0xCC),
        0x306 | 0xF8F | 0x1C04 | 0x274C | 0x385F | 0x3F34 | 0x4B85 | 0x5801 | 0x6351 | 0x6F91 | 0x86E5 | 0x934C | 0x9F80 | 0xAB02 | 0xB752 | 0xC34E | 0xCEE1 => r.chance(0x199),
        _ => true,
    }
}

/// The opponent's motions (move +0x14) some behaviours wait out: 0x1C5410 .. 0x1C58C0 (read out of their compiled
/// switches by running them).
fn motion_1c5410(m: u16) -> bool {
    matches!(m, 0xAA9D..=0xAA9F)
}
fn motion_1c5440(m: u16) -> bool {
    matches!(m, 0x3F0..=0x3F1 | 0x3F4..=0x3F5 | 0x103D..=0x103E | 0x1041..=0x1042 | 0x1CB0..=0x1CB1 | 0x1CB4..=0x1CB5
        | 0x295C..=0x295D | 0x2960..=0x2961 | 0x38CF..=0x38D0 | 0x38D3..=0x38D4 | 0x404E..=0x404F | 0x4052..=0x4053
        | 0x4C34..=0x4C35 | 0x4C38..=0x4C39 | 0x589D..=0x589E | 0x58A1..=0x58A2 | 0x63F7..=0x63F8 | 0x63FB..=0x63FC
        | 0x7068..=0x7069 | 0x706C..=0x706D | 0x7BA1..=0x7BA2 | 0x7BA5..=0x7BA6 | 0x8790..=0x8791 | 0x8794..=0x8795
        | 0x93E8..=0x93E9 | 0x93EC..=0x93ED | 0xA031..=0xA032 | 0xA035..=0xA036 | 0xAA9D..=0xAA9F | 0xABA9..=0xABAA
        | 0xABAD..=0xABAE | 0xB7F0..=0xB7F1 | 0xB7F4..=0xB7F5 | 0xC408..=0xC409 | 0xC40C..=0xC40D | 0xCFCD..=0xCFCE
        | 0xCFD1..=0xCFD2)
}
fn motion_1c5750(m: u16) -> bool {
    matches!(m, 0xB4 | 0xB7)
}
/// Throws (0x1C5840) and of them the ones broken by 1 + 2 (0x1C58C0).
/// The opponent's motions TEKKEN FORCE's CPU meets apart (0x1C57F8; 0x1C5780 of a move of +0x28 bit 0x800000).
fn motion_1c57f8(m: u16) -> bool {
    matches!(m, 0xA95B | 0xA95E | 0xA95F | 0x9DD4 | 0x9DD6)
}
fn motion_1c5780(m: u16) -> bool {
    matches!(m, 0x13C..=0x13D | 0xB7 | 0x163 | 0x9E0E..=0x9E0F | 0x91B3..=0x91B4 | 0x3D70..=0x3D71 | 0x3685)
}
fn motion_1c5840(m: u16) -> bool {
    matches!(m, 0xCF3F | 0xCF41..=0xCF53 | 0xCF75 | 0xCF77..=0xCF89)
}
fn motion_1c58c0(m: u16) -> bool {
    matches!(m, 0xCF3F | 0xCF45 | 0xCF4A | 0xCF4F | 0xCF75 | 0xCF7B | 0xCF80 | 0xCF85)
}

/// One side's turn: its state, the shared parts, both fighters and their lists.
struct Run<'a> {
    d: &'a Data,
    s: &'a mut State,
    cand: &'a mut Vec<Cand>,
    pick: &'a mut i32,
    r: &'a mut Rand,
    reqs: &'a mut std::collections::VecDeque<bool>,
    sensed: Option<&'a [i32]>,
    me: &'a Fighter,
    ml: &'a MoveList,
    op: &'a Fighter,
    ol: &'a MoveList,
    /// The game's frame (gp-0x6b54) and mode (0x2A9878).
    frame: u32,
    mode: i32,
    force: Option<ForceSeat>,
}

impl<'a> Run<'a> {
    /// A move's record by the CPU's tagged index.
    fn rec(&self, p: i32) -> Rec {
        Rec(self.list(p).moves.moves.get((p & 0xFFFF) as usize).copied().unwrap_or_default())
    }
    /// The list a tag names: the opponent's, my own under a lent one ([`HOME`]), else mine.
    fn list(&self, p: i32) -> &'a MoveList {
        let ml: &'a MoveList = self.ml;
        if p & OPP_LIST != 0 {
            self.ol
        } else if p & HOME != 0 {
            ml.home.as_deref().unwrap_or(ml)
        } else {
            ml
        }
    }
    /// My move (+0xC0) and the opponent's.
    fn my_move(&self) -> i32 {
        MOVE | self.me.mv as i32
    }
    fn its_move(&self) -> i32 {
        self.opp_list() | self.op.mv as i32
    }
    /// The opponent's list's tag: none when it is my character's (one list in the PS2's memory: its moves are mine).
    fn opp_list(&self) -> i32 {
        if self.ol.character == self.ml.character {
            MOVE
        } else {
            MOVE | OPP_LIST
        }
    }
    /// Entry `e`'s destination's move (0x1A03E8: 0x8000 | k shortcut k of its list, a lent one's my own list's; past
    /// its list's end the opponent's, a throw's moves).
    fn to(&self, e: Ent) -> i32 {
        let (l, d) = (self.list(e.1), e.dest());
        let own = l.moves.moves.len();
        if d & 0x8000 != 0 {
            let a = l.alias(u32::from(d & 0x7FFF));
            // (TEKKEN FORCE [V PCSX2 walk 361]; VS keeps the lent list's, unproven against PCSX2's VS)
            MOVE | (a & !super::OWN) as i32 | if a & super::OWN != 0 && self.force.is_some() { HOME } else { e.1 }
        } else if usize::from(d) < own || self.ol.moves.moves.len() < own {
            MOVE | e.1 | i32::from(d)
        } else {
            self.opp_list() | i32::from(d)
        }
    }
    /// A cancel entry by the CPU's tag.
    fn ent(&self, p: i32) -> Ent {
        let l = self.list(p & HOME);
        let t = if p & GROUP != 0 { &l.moves.groups } else { &l.moves.cancels };
        Ent(t.get((p & 0xFFFF) as usize).copied().unwrap_or_default(), p & HOME)
    }
    /// The requirements of an entry pass for me (0x1A4620 through 0x1B5300; effects pass).
    fn passes(&mut self, e: Ent) -> bool {
        if let Some(v) = self.reqs.pop_front() {
            return v;
        }
        let l = self.list(e.1);
        e.0[1] == 0 || l.reqs(e.0[1] as usize).iter().all(|&(c, p)| c & 0x8000 != 0 || self.me.test(l, c, p))
    }
    /// An entry's requirements hold code `c` (0x1B5240).
    fn has_code(&self, e: Ent, c: u16) -> bool {
        e.0[1] != 0 && self.list(e.1).reqs(e.0[1] as usize).iter().any(|r| r.0 == c)
    }
    /// The distance (gp-0x5318, the fighters' +0x20C) in whole mm (0x29FD50 truncates).
    fn dist(&self) -> i32 {
        self.me.dist as i32
    }
    fn chance(&mut self, o: usize) -> bool {
        let p = self.s.h(o);
        self.r.chance(p)
    }
}

impl Cpu {
    /// A round's start for both sides (0x1C3800, from the round's restart 0x198F68): the state, the difficulty's
    /// parameters (0x1C30E8), the bodies' reach, the first timers.
    pub fn start(&mut self, rand: &mut Rand, f: [&Fighter; 2], l: [&MoveList; 2], at: Level) {
        self.cand = vec![Cand { flag: -1, ..Cand::default() }; CANDIDATES];
        for k in 0..2 {
            let mut s = State::default();
            s.set(0, (k > 0) as i32);
            s.seth(4, k as i32);
            s.set(0x38, f[k].health << 16);
            for o in [0x3C, 0x68, 0xC4, 0x64, 0x44, 0x7C, 0x60, 0x5C, 0x70, 0x58, 0xC8, 0x310, 0x94, 0x2B0, 0x11C] {
                s.set(o, -1);
            }
            // the parameters (0x1C30E8: ATTRACT and mode 10 one record; mode 5 MEDIUM; else the difficulty by the
            // stage)
            // shortcut: mode 6's table 0x2B5918 (by its wins) is left out; upgrade with that mode
            let (d, st) = (at.difficulty.min(4), at.stage.min(7));
            let (d, st) = if at.mode == 5 { (1, st) } else { (d, st) };
            // (TEKKEN FORCE its own table, 0x1C3578)
            let table = if at.mode == 9 { &self.data.force } else { &self.data.params };
            let p = if matches!(at.mode, 1 | 10) { &self.data.demo[..] } else { table.get(d).and_then(|x| x.get(st)).map_or(&[][..], Vec::as_slice) };
            for (i, v) in p.iter().enumerate() {
                s.seth(0x334 + 2 * i, i32::from(*v));
            }
            s.set(0x3C4, d as i32);
            s.set(0x3C8, st as i32);
            s.set(0x254, i32::from(s.h(0x36C).max(s.h(0x370))));
            for (i, v) in self.data.reach(l[k].body()).into_iter().chain(self.data.reach(l[1 - k].body())).enumerate() {
                s.seth(0x3AC + 2 * i, i32::from(v));
            }
            // (+0xAC / +0xB0: the hooks 0x1D4160 / 0x1D4168 returning -1, from table 0x30D8D0 (characters 0..19) by
            // 0x1D4170: +0xB0 by my own character (TEKKEN FORCE's soldiers, 20: none), +0xAC by one always there)
            s.set(0xAC, 1);
            s.set(0xB0, i32::from(l[k].character < 20));
            let r = (rand.rand() as u32).wrapping_add(rand.g2) & 0x7FFF;
            rand.g2 = rand.g2.wrapping_mul(5).wrapping_add(3);
            s.set(0x8C, i32::from(s.h(0x33E)) * ((r << 7) as i32 >> 15) / 256 + 0x3C);
            s.set(0x54, rand.below(0x30) + 0x32);
            for o in (0x430..0x480).step_by(4) {
                s.set(o, -1);
            }
            self.side[k] = s;
        }
    }

    /// Side `k`'s pad this frame (0x1C3D90): the PS2's bits, right forward (0x19DBE0 with side 0).
    pub fn pad(&mut self, rand: &mut Rand, k: usize, f: [&Fighter; 2], l: [&MoveList; 2], frame: u32, mode: i32) -> u16 {
        // (a TEKKEN FORCE soldier's input, 0x19FABC: its CPU each frame while 0x1B41F8 or placed under 90 frames ago,
        // else on a sixth of the frames while it has health; none with no health, 0x19FB50)
        if let Some(g) = self.force.filter(|g| g.soldier) {
            if !(g.targeted || g.age < 90) && (f[k].health <= 0 || rand.rand() % 6 != 0) {
                return 0;
            }
        }
        let [a, b] = &mut self.side;
        let s = if k == 0 { a } else { b };
        let mut run = Run {
            d: &self.data,
            s,
            cand: &mut self.cand,
            pick: &mut self.pick,
            r: rand,
            reqs: &mut self.reqs,
            sensed: self.sensed.as_deref(),
            me: f[k],
            ml: l[k],
            op: f[1 - k],
            ol: l[1 - k],
            frame,
            mode,
            force: self.force,
        };
        run.main();
        let held = run.s.hu(6);
        run.s.seth(8, i32::from(held));
        if f[k].health > 0 {
            held
        } else {
            0
        }
    }

    /// A placed soldier's parameters by its level (0x1D3CD0, the rest of its state kept from the soldier before):
    /// TEKKEN FORCE's table (the arcade's at the lowest difficulty), its level 0..2 at row 0, 3..7 at row 1.
    pub fn level(&mut self, level: usize, difficulty: usize) {
        let l = level.min(7);
        let d = usize::from(l >= 3);
        let table = if difficulty == 0 { &self.data.params } else { &self.data.force };
        let p = table.get(d).and_then(|x| x.get(l)).map_or(&[][..], Vec::as_slice);
        let s = &mut self.side[0];
        for (i, v) in p.iter().enumerate() {
            s.seth(0x334 + 2 * i, i32::from(*v));
        }
        s.set(0x3C4, d as i32);
        s.set(0x3C8, l as i32);
        s.set(0x254, i32::from(s.h(0x36C).max(s.h(0x370))));
    }

    /// Side 0's 8 bytes past its end as the next slot's +0 / +4 (`next`'s), before this one thinks.
    pub(super) fn tail_from(&mut self, next: &Cpu) {
        if let (Some(t), Some(h)) = (self.side[0].0.get_mut(0x480..0x488), next.side[0].0.get(..8)) {
            t.copy_from_slice(h);
        }
    }

    /// The next slot's +0 / +4 as this one left them past its end (the picks' history shift 0x1C47BC writes one word
    /// past +0x480).
    pub(super) fn tail_to(&self, next: &mut Cpu) {
        if let (Some(t), Some(h)) = (self.side[0].0.get(0x480..0x488), next.side[0].0.get_mut(..8)) {
            h.copy_from_slice(t);
        }
    }

    /// Side 0 as fighter `i`'s (0x1C3800's loop over TEKKEN FORCE's fighters: +0 not 1P's, +4 its index).
    pub fn seat(&mut self, i: usize) {
        self.side[0].set(0, i32::from(i > 0));
        self.side[0].seth(4, i as i32);
    }
}

impl MoveList {
    /// The body (+0x42) a character's reach is read by (0x1C3A98; the move list's own number, Kuma's / Panda's 3).
    fn body(&self) -> i16 {
        self.character as i16
    }
}

impl Run<'_> {
    /// The frame (0x1C41E8): what changed, the walls around (0x1B9B10), the behaviours in order (the first that acts
    /// is the pick), then the timers (0x1C3DB0) and the picks' history (+0x430: 20, a new pick other than 9 first).
    fn main(&mut self) {
        self.s.set(0x84, 0);
        let f = i32::from(self.me.frame as i16);
        if f != self.s.w(0x3C) {
            self.s.addh(4, 1);
        }
        self.s.set(0x3C, f);
        let (m, o) = (self.rec(self.my_move()), self.rec(self.its_move()));
        self.s.set(0x31C, m.u32(8) as i32);
        self.s.set(0x320, m.u32(4) as i32);
        self.s.set(0x324, i32::from(m.u16(8)));
        self.s.set(0x328, o.u32(8) as i32);
        self.s.set(0x32C, o.u32(4) as i32);
        self.s.set(0x330, i32::from(o.u16(8)));
        self.walls();
        // (+0x40C: a wall near; +0x418..+0x426 the walls in 8 directions' sums)
        self.s.set(0x40C, 0);
        self.s.set(0x410, 0);
        for o in (0x418..0x428).step_by(2) {
            self.s.seth(o, 0);
        }
        let near = (0x3CC..0x40C).step_by(4).any(|o| self.s.w(o) != 0);
        self.s.set(0x40C, near as i32);
        let sums: [(usize, [usize; 3]); 8] = [
            (0x418, [0x3CC, 0x3E8, 0x3D0]),
            (0x41A, [0x3E0, 0x3DC, 0x3D8]),
            (0x41C, [0x3E8, 0x3E4, 0x3E0]),
            (0x41E, [0x3D0, 0x3D4, 0x3D8]),
            (0x420, [0x408, 0x3EC, 0x3F0]),
            (0x422, [0x408, 0x404, 0x400]),
            (0x424, [0x408, 0x404, 0x400]),
            (0x426, [0x3F0, 0x3F4, 0x3F8]),
        ];
        for (sum, of) in sums {
            // (TEKKEN FORCE's ahead only straight ahead, 0x1C4340)
            let of = if sum == 0x418 && self.force.is_some() { &of[..1] } else { &of[..] };
            let n = of.iter().filter(|&&o| self.s.w(o) != 0).count();
            self.s.addh(sum, n as i32);
        }
        if self.seq() {
            *self.pick = 0;
        } else {
            let behaviours: [(fn(&mut Self) -> bool, i32); 24] = [
                (Self::b1c6588, 1),
                (Self::b1c41b0, 0x18),
                (Self::b1c62f0, 2),
                (Self::b1d0ff8, 3),
                (Self::b1c4a48, 5),
                (Self::b1d1158, 4),
                (Self::b1d2be8, 6),
                (Self::b1d3948, 0x16),
                (Self::b1d2ce0, 7),
                (Self::b1d3848, 0x17),
                (Self::b1d0268, 8),
                (Self::b1cc2d8, 0xA),
                (Self::b1d37f0, 0x16),
                (Self::b1cd5f0, 0xB),
                (Self::b1d2290, 0xC),
                (Self::b1d2518, 0xD),
                (Self::b1ce708, 0xE),
                (Self::b1cf008, 0xF),
                (Self::b1cf950, 0x10),
                (Self::b1d3050, 0x15),
                (Self::b1d03b0, 0x11),
                (Self::b1ce288, 0x12),
                (Self::b1d0978, 0x13),
                (Self::b1d0fc0, 0x63),
            ];
            if let Some(&(_, id)) = behaviours.iter().find(|(b, _)| b(self)) {
                *self.pick = id;
            }
        }
        self.timers();
        let p = *self.pick;
        if self.s.w(0x430) != p && p != 9 {
            for o in (0x430..=0x480).rev().step_by(4) {
                let v = self.s.w(o);
                self.s.set(o + 4, v);
            }
            self.s.set(0x430, p);
        }
    }

    /// The timers after the pick (0x1C3DB0): the move being input's +0x1D countdown, the countdowns, hits taken (the
    /// guard parameters +0x356 / +0x35A grow by 10 a hit, up to +0x358 / +0x35C), the moves that cost me health.
    fn timers(&mut self) {
        let posture = self.s.w(0x320);
        self.s.set(0x4C, (posture & 0x205 == 1) as i32);
        let m = self.s.w(0x84);
        if m != 0 && self.s.w(0x64) < 0 {
            let r = self.rec(m).u8(0x1D);
            if r != 0 {
                self.s.set(0x64, i32::from(r));
            }
        }
        for o in [0x64, 0x44, 0x54, 0x7C, 0x60, 0x5C, 0x58, 0xC4, 0xC8, 0x310] {
            self.s.tick(o);
        }
        let low = posture & 0xFFFF;
        self.s.set(0x2A8, self.s.w(0x29C));
        if self.s.w(0x9C) != 0 && self.s.w(0xA0) != self.my_move() {
            self.s.set(0x9C, 0);
            self.s.set(0xA0, 0);
        }
        let crouched = (low == 0x1052 || low == 0x3029) as i32;
        if self.s.w(0x50) != 0 {
            self.s.set(0x50, crouched);
            if crouched == 0 && self.s.w(0xEC) != 0 {
                self.s.set(0xEC, 0);
            }
        } else {
            self.s.set(0x50, crouched);
            self.s.set(0xEC, 0);
        }
        if self.me.struck_now {
            for (o, v) in [(0x54, 0x28), (0x64, -1), (0xF8, 0), (0x48, 0), (0x44, 0), (0x218, 0), (0x124, 0), (0x144, 0)] {
                self.s.set(o, v);
            }
        }
        if self.me.late && self.s.w(0x1C) < 3 {
            self.s.set(0x7C, 0x1E);
        }
        if self.op.late && self.s.w(0x18) < 2 && self.chance(0x35A) {
            self.s.add(0x8C, -3);
        }
        let health = self.me.health << 16;
        if !self.chance(0x380) && health < self.s.w(0x38) {
            self.s.add(0x8C, -3);
            for o in [0x288, 0x284, 0x280] {
                let v = self.s.w(o - 4);
                self.s.set(o, v);
            }
            let t = self.its_move();
            self.s.set(0x27C, t);
            self.s.set(0x288, (t == self.s.w(0x280) && t == self.s.w(0x284)) as i32);
        }
        self.s.set(0x38, health);
        if self.me.struck_now && self.mode != 1 && self.mode != 10 {
            for (o, v) in [(0x54, 0x28), (0x64, -1), (0x48, 0), (0x44, 0)] {
                self.s.set(o, v);
            }
            let (a, b) = (i32::from(self.s.h(0x356)) + 10, i32::from(self.s.h(0x35A)) + 10);
            self.s.seth(0x356, a.min(i32::from(self.s.h(0x358))));
            self.s.seth(0x35A, b.min(i32::from(self.s.h(0x35C))));
            if self.s.w(0x2B0) > 0 {
                let (a, b) = (i32::from(self.s.h(0x364)) + 0x28, i32::from(self.s.h(0x360)) + 0x14);
                self.s.seth(0x364, a.min(i32::from(self.s.h(0x366))));
                self.s.seth(0x360, b.min(i32::from(self.s.h(0x362))));
            }
        }
    }

    /// A motion input still playing (0x1C4A58: its next step, +0xC the input, +0x10 the step).
    fn seq(&mut self) -> bool {
        let p = self.s.w(0xC);
        if p == 0 {
            return false;
        }
        let n = self.s.h(0x10);
        self.s.seth(0x10, i32::from(n) + 1);
        let steps = self.steps(p);
        if i32::from(n) + 1 >= steps.len() as i32 {
            self.s.set(0xC, 0);
        }
        let step = steps.get(n.max(0) as usize).copied().unwrap_or(0);
        self.s.seth(6, i32::from(step_pad(step)));
        true
    }

    /// A motion input's steps (block 10 / 11, or a dash's).
    fn steps(&self, p: i32) -> Vec<u32> {
        if p & OWN != 0 {
            return self.d.own.get((p & 0xFF) as usize).map_or(Vec::new(), |x| x.3.clone());
        }
        if p & CHR != 0 {
            let chr = ((p >> 1) & 0x1F) as usize;
            return self.d.chr.get(chr).and_then(|c| if p & 1 == 0 { c.1.clone() } else { c.2.clone() }).unwrap_or_default();
        }
        if p & SIDESTEPS != 0 {
            return self.d.inputs.sidesteps.get((p & 1) as usize).cloned().unwrap_or_default();
        }
        if p & STEP != 0 {
            return self.d.inputs.step_in.clone();
        }
        if p & DASHES != 0 {
            return if p & 3 == 1 { self.d.inputs.dash.clone() } else { self.d.inputs.back_dash.clone() };
        }
        let l = self.list(p & HOME);
        let Some(&(_, n, first)) = l.moves.inputs.get((p & 0xFFFF) as usize) else { return Vec::new() };
        l.moves.steps.iter().skip(first as usize).take(usize::from(n)).copied().collect()
    }

    /// Start playing a motion input (0x1C47E0): its first step now, the rest by [`Self::seq`].
    fn play(&mut self, p: i32) {
        self.s.seth(0x10, 1);
        let steps = self.steps(p);
        self.s.set(0xC, if steps.len() == 1 { 0 } else { p });
        self.s.seth(6, i32::from(step_pad(steps.first().copied().unwrap_or(0))));
    }

    /// Input command `cmd` (an entry's: low half the directions, high half the buttons) for move `m` (0x1C48D0): the
    /// dashes and motion inputs play their steps, else the pad of the highest direction bit and the buttons.
    fn input(&mut self, cmd: u16, buttons: u16, m: i32) -> u16 {
        let pad = match cmd {
            0x8001 | 0x8002 => {
                self.play(DASHES | i32::from(cmd - 0x8000));
                0xFFFF
            }
            0x8005.. => {
                self.play(INPUT | m & HOME | i32::from(cmd - 0x8005));
                0xFFFF
            }
            _ => {
                let k = if cmd & 0x200 != 0 { 9 } else { (1..9).rev().find(|&k| cmd & (1 << k) != 0).unwrap_or(0) };
                let b = (0..4).filter(|&k| buttons & (1 << k) != 0).fold(0, |b, k| b | BUTTONS[k]);
                let pad = DIRS[k] | b;
                self.s.seth(6, i32::from(pad));
                pad
            }
        };
        self.s.set(0x84, m);
        pad
    }
}

/// A motion input step's pad (0x1C47E0: the highest direction bit, buttons 1-4).
fn step_pad(step: u32) -> u16 {
    let dirs = step as u16;
    let k = (1..10).rev().find(|&k| dirs & (1 << k) != 0).unwrap_or(0);
    let hi = (step >> 16) as u16;
    let b = (0..4).filter(|&k| hi & (1 << k) != 0).fold(0, |b, k| b | BUTTONS[k]);
    DIRS[k] | b
}

impl Run<'_> {
    /// The perception (0x1C6588, pick 1, never acts): the distance classes (+0x18 by my reach, +0x1C by the opponent's,
    /// both with a wobble +0x20), my and the opponent's attacks' frames, the guard it wants (+0x90), the crouch timer.
    fn b1c6588(&mut self) -> bool {
        let (m, o) = (self.rec(self.my_move()), self.rec(self.its_move()));
        let (my_f, op_f) = (i32::from(self.me.frame as i16), i32::from(self.op.frame as i16));
        self.s.set(0xB4, 0);
        if m.u32(0x28) & 0x7FF_FFFF & 0x10_0000 == 0 {
            self.s.set(0x13C, 0);
        }
        self.s.set(0xDC, self.s.w(0xD8));
        self.s.set(0xE4, self.s.w(0xE0));
        self.s.set(0xD8, 0);
        self.s.set(0xE0, 0);
        // (TEKKEN FORCE reads its full health +0x6C0; VS and TAG BRAWL keep main's constant, unproven against PCSX2's VS)
        let full = if self.force.is_some() { self.op.max_health } else { super::HEALTH };
        if (full << 16) / 10 >= self.op.health << 16 {
            for o in [0x35C, 0x352, 0x354, 0x35A] {
                self.s.seth(o, 0);
            }
        }
        if !self.chance(0x380) && self.me.off_size() >= 0x2000 && self.op.off_size() < 0x6001 && self.s.w(0x1C) < 3 {
            self.s.set(0xDC, 1);
        }
        let restarted = self.my_move() != self.s.w(0x80) || my_f < self.s.w(0x70);
        self.s.set(0x14, restarted as i32);
        let its = self.its_move() != self.s.w(0x278) || op_f < self.s.w(0x290);
        self.s.set(0x28C, its as i32);
        if self.s.w(0x80) != self.my_move() {
            self.s.set(0x34, 0);
        } else {
            self.s.add(0x34, 1);
        }
        self.s.set(0x80, self.my_move());
        self.s.set(0x70, my_f);
        if self.s.w(0x320) & 0x40_0000 != 0 {
            for (o, v) in [(0x64, -1), (0x54, 0x28), (0x48, 0), (0x44, 0)] {
                self.s.set(o, v);
            }
        }
        // my attacks begun (+0x250) and the opponent's (+0x2B0)
        let first = i32::from(m.u8(0x30));
        if first != 0 {
            if first == my_f {
                self.s.add(0x250, 1);
            }
        } else if self.s.w(0x31C) & 0x8_0000 == 0 && !self.op.struck {
            self.s.set(0x250, 0);
        }
        let first = i32::from(o.u8(0x30));
        if first != 0 {
            if first == op_f {
                self.s.add(0x2B0, 1);
            }
        } else if self.s.w(0x328) & 0x8_0000 == 0 && !self.me.struck {
            self.s.set(0x2B0, -1);
        }
        // the wobble +0x20 (a phase +0x24 stepped by rand() & 0x3F: sin x 192)
        let r = self.r.rand() & 0x3F;
        self.s.add(0x24, r);
        let a = self.s.w(0x24) as i16;
        let x = f32::from(a) * 9.587_38e-5;
        let sin = (x.dsin() * 4096.0) as i32 as i16;
        self.s.set(0x20, i32::from(sin) * 0xC0 / 4096);
        // the distance classes
        let d = self.dist();
        self.s.set(0x2C, d - self.s.w(0x28));
        self.s.set(0x28, d);
        let a2 = d - i32::from(self.s.h(0x3C2)) + self.s.w(0x20) - 0x80;
        if a2 < i32::from(self.s.h(0x3AC)) {
            let still = self.me.pushed_by() == [0.0; 3] && self.op.pushed_by() == [0.0; 3];
            self.s.set(0x18, still as i32);
            if !still && self.s.w(0x74) == 0 {
                self.s.add(0x8C, -1);
            }
            if self.s.w(0x74) == 0 {
                self.s.add(0x8C, -1);
            }
            self.s.set(0x30, 0);
        } else if a2 < i32::from(self.s.h(0x3AE)) {
            self.s.set(0x30, 0);
            self.s.set(0x18, 2);
        } else if a2 < i32::from(self.s.h(0x3B0)) {
            self.s.set(0x30, 0);
            self.s.set(0x18, 3);
        } else if a2 < i32::from(self.s.h(0x3B2)) {
            self.s.set(0x18, 4);
            let b = self.r.below(2);
            self.s.add(0x30, 4 + b);
        } else {
            self.s.set(0x18, 5);
            let b = self.r.below(3);
            self.s.add(0x30, 5 + b);
        }
        if self.s.w(0x74) == 0 || self.op.counter {
            self.s.add(0x8C, -1);
        }
        let closing = self.s.w(0x2C);
        let a2 = d - i32::from(self.s.h(0x3B6)) + self.s.w(0x20) + if closing < 0 { closing } else { 0 };
        let class = [(0x3B8, 0x80), (0x3BA, 0x100), (0x3BC, 0x200), (0x3BE, 0x280)].iter().position(|&(o, k)| a2 < i32::from(self.s.h(o)) + k).map_or(5, |k| k as i32 + 1);
        self.s.set(0x1C, class);
        if motion_1c5750(o.u16(0x14)) && class >= 2 {
            self.s.set(0x1C, class - 1);
        }
        // the opponent's attack: its frames to come (+0x298), recovering (+0x2A0), not yet past (+0x29C)
        if o.u8(0x30) != 0 || self.s.w(0x32C) & 0x8_0000 == 0 {
            self.s.set(0x2A0, 0);
        } else {
            self.s.add(0x2A0, 1);
        }
        // (0x1C6BD0: recovering counts as coming too [V PCSX2 Force walk]; VS keeps its rule, unproven against PCSX2's VS)
        let coming = if self.force.is_some() {
            self.s.w(0x2A0) > 0 || o.u8(0x30) != 0 && op_f <= i32::from(o.u8(0x31)) + 1
        } else {
            self.s.w(0x2A0) <= 0 && o.u8(0x30) != 0 && op_f <= i32::from(o.u8(0x31)) + 1
        };
        self.s.set(0x29C, coming as i32);
        if coming && op_f < i32::from(o.u8(0x30)) - 3 {
            self.s.add(0xB8, 1);
        } else {
            self.s.set(0xB8, 0);
        }
        if m.u8(0x30) != 0 && i32::from(o.u8(0x31)) + 1 < op_f {
            self.s.add(0xBC, 1);
        } else {
            self.s.set(0xBC, 0);
        }
        if self.s.w(0x29C) == 0 {
            self.s.set(0x94, -1);
        } else if self.s.w(0x94) > 0 {
            self.s.add(0x94, -1);
        }
        if self.s.w(0x29C) == 0 && self.s.w(0x32C) & 0x20_0000 != 0 {
            self.s.set(0x29C, 1);
        }
        if self.s.w(0x32C) & 0x8_0000 != 0 {
            self.s.add(0x2A4, 1);
        } else {
            self.s.set(0x2A4, 0);
        }
        let throw = self.s.w(0x328) & 0x40_0000 != 0 && (o.u8(0x30) == 0 || op_f <= i32::from(o.u8(0x31)));
        self.s.set(0x2AC, throw as i32);
        if self.s.w(0x29C) != 0 || self.s.w(0x2AC) != 0 {
            if o.u8(0x30) == 0 {
                let end = self.op_cancel0_end(o);
                self.s.set(0x298, end - op_f + 1);
            } else if i32::from(o.u8(0x31)) < op_f {
                self.s.set(0x2AC, 0);
                self.s.set(0x298, 0x3E5);
                self.s.set(0x29C, 0);
            } else {
                let k = i32::from(o.u8(0x30)) - op_f;
                self.s.set(0x298, k);
                if k >= 0x65 {
                    self.s.set(0x2AC, 0);
                    self.s.set(0x298, 0x3E6);
                    self.s.set(0x29C, 0);
                }
            }
        } else {
            self.s.set(0xE8, 0);
            self.s.set(0x298, 0x3E7);
        }
        // (the opponent's game bone 4's place, model +0x18C + 0x2B0; +0x4C 0 in a fight)
        let y = self.op.bone(4)[1];
        self.s.set(0x2BC, (y <= -3100.0) as i32);
        self.s.set(0x2B4, y as i32);
        let keep = self.op.off_size() < 0x3001 && (self.s.w(0x32C) & 0x20_0000 != 0 || self.s.w(0x330) == 0x607 || self.s.w(0x330) == 0x706);
        if !keep {
            self.s.set(0xF0, 0);
        }
        if self.s.w(0x7C) >= 0 && self.s.w(0x1C) < 2 && !self.chance(0x380) {
            self.s.set(0xE8, 1);
        }
        let v = self.s.w(0x32C);
        let open = v & 0x204 != 0 && v & 0xFFFF != 0x7402 && !self.op.counter;
        self.s.set(0x294, open as i32);
        let parry = o.u16(0x14) == 0x3187;
        self.s.set(0xC0, parry as i32);
        if parry {
            self.s.set(0x2B0, -1);
        }
        // the guard posture it wants (+0x90): mine (+0x320) against the opponent's coming hit level (+0x330)
        let low = self.s.w(0x320) & 0xFFFF;
        let guard = if d >= 0xB87 || self.s.w(0xC0) != 0 {
            false
        } else if self.s.w(0x2AC) != 0 {
            self.s.w(0x330) != 0x217 && (low == 0x2821 || low == 0x3029)
        } else if self.s.w(0x29C) == 0 || self.me.off_size() >= 0x3001 {
            false
        } else {
            match self.s.w(0x330) {
                0x412 => matches!(low, 0x2821 | 0x3029 | 0x1052),
                0x217 => low == 0x1052,
                0x10F => low == 0x3029,
                0x31F => matches!(low, 0x3029 | 0x1052),
                0x706 => matches!(low, 0x3029 | 0x2821),
                _ => false,
            }
        };
        self.s.set(0x90, guard as i32);
        // crouching (+0x320 bit 1): the frames left (+0x68)
        if self.s.w(0x320) & 1 == 0 {
            self.s.set(0x68, -1);
        } else if self.s.w(0x4C) > 0 {
            self.s.add(0x68, -1);
        } else if m.u32(0x28) & 4 == 0 {
            let (a, b, c) = (self.r.rand(), self.r.rand(), self.r.rand());
            self.s.set(0x68, (a & 7) + (b & 7) + (c & 0xF) + 0x14);
        }
        self.s.set(0x74, (m.u8(0x30) != 0) as i32);
        let thrown = m.u32(4) & 0x20_0000 != 0 && m.u32(8) & 0x20_0000 != 0 && my_f <= i32::from(m.u8(0x31));
        self.s.set(0x78, thrown as i32);
        if self.s.w(0x28C) != 0 && o.u8(0x30) != 0 && o.u32(8) & 0x40_0000 == 0 {
            for k in (1..=20).rev() {
                let v = self.s.w(0x2C0 + 4 * (k - 1));
                self.s.set(0x2C0 + 4 * k, v);
            }
            self.s.set(0x2C0, self.its_move());
        }
        self.s.set(0x278, self.its_move());
        if self.me.struck {
            self.s.set(0x268, 0);
        }
        self.s.seth(0x42A, 0);
        self.s.seth(0x428, 0);
        // (TEKKEN FORCE, 0x1C7214: +0x428 how far off the opponent's facing I stand (65536 a turn), none while it stands
        // (its moves 1, 4..14) facing me)
        // shortcut: its foe's hits taken down for good (+0x27D >= 10: none either) are left out; upgrade with +0x27D
        if let Some(g) = self.force {
            let (pi, tau) = (std::f32::consts::PI, std::f32::consts::TAU);
            let mut t = self.op.turn20;
            if pi < t {
                t -= tau;
            } else if t < -pi {
                t += tau;
            }
            if t < 0.0 {
                t += tau;
            }
            let at = (t * 65535.0 / tau) as i32 as i16;
            let (dx, dz) = ((self.me.hips[0] - self.op.hips[0]) as i32 as f32, (self.me.hips[2] - self.op.hips[2]) as i32 as f32);
            let off = at.wrapping_sub((dx.datan2(dz) * 10430.378) as i32 as i16);
            let stands = [1, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14].iter().any(|&k| self.ol.alias(k) == self.op.mv);
            if !(stands && g.faced) {
                self.s.seth(0x42A, i32::from(off));
                self.s.seth(0x428, i32::from(if off < 0 { !off } else { off }));
            }
        }
        false
    }

    /// TEKKEN FORCE's hold on attacks, follow-ups and defences (0x1CE288, 0x1CE708, 0x1CF008, 0x1CF950, 0x1D16E8,
    /// 0x1D2290): none 40 degrees off the opponent's facing (+0x428) or while it throws (+0x14C); in my first 90 frames
    /// (+0x2E4) only as 0x1B41F8's.
    fn held(&self) -> bool {
        self.force.is_some_and(|g| self.s.h(0x428) >= 0x1C71 && self.s.w(0x42C) == 0 || self.op.pair != 0 || g.age < 90 && !g.targeted)
    }

    /// The opponent's move's first cancel entry's window end (+0x0C -> +0x11).
    fn op_cancel0_end(&self, o: Rec) -> i32 {
        let first = o.u32(0xC) as usize;
        i32::from(Ent(self.ol.moves.cancels.get(first).copied().unwrap_or_default(), 0).u8(0x11))
    }
}

impl Fighter {
    /// +0x82: my body's turn off the opponent, its size (+0x80 with its sign's bits flipped: -3 is 2).
    fn off_size(&self) -> i32 {
        i32::from(self.off ^ (self.off >> 15))
    }
    /// +0x6B0: what the push-out moved me this frame.
    fn pushed_by(&self) -> [f32; 3] {
        if self.pushed {
            [1.0, 0.0, 0.0]
        } else {
            [0.0; 3]
        }
    }
}

/// The candidates' filters (0x1CA658 .. 0x1CB280: the restore 0x1CA4F0 and strike 0x1CA5A0 callbacks), by address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    All,
    F1ca660,
    F1ca680,
    F1ca740,
    F1ca800,
    F1ca838,
    F1ca918,
    F1caa40,
    F1caa78,
    F1cab10,
    F1cabb8,
    F1cac80,
    F1cace0,
    F1cad18,
    F1cad50,
    F1cad90,
    F1cadd8,
    F1cae30,
    F1caf00,
    F1cafc0,
    F1cb020,
    F1cb050,
    F1cb080,
    Dash,
    BackDash,
    F1cb0e8,
    Never,
    F1cb110,
    F1cb168,
    F1cb1b8,
    F1cb200,
    F1cb280,
}

impl Run<'_> {
    /// A move reaches distance class `row` (0x1CA2E0: its +8 bits 0x1C0000, none of them meaning 0xC0000).
    fn reaches(&self, m: Rec, row: i32, col: usize) -> bool {
        let mut bits = m.u32(8) & 0xFFFF_0000;
        if bits & 0x1C_0000 == 0 {
            bits |= 0xC_0000;
        }
        bits & self.d.masks.get(col.min(1)).and_then(|m| m.get(row.clamp(0, 5) as usize)).copied().unwrap_or(0) != 0
    }

    /// A move can meet the opponent's posture (0x1CA330: its hit level +8 against the opponent's +4, `which` 0 or 1).
    fn meets(&self, m: Rec, which: i32) -> bool {
        let lv = m.u16(8);
        let v = self.s.w(0x32C);
        if which > 1 {
            return false;
        }
        if v & 0xFFFF == 0x7402 {
            return true;
        }
        if v & 0x400 != 0 {
            return matches!(lv, 0x412 | 0x217 | 0x31F);
        }
        if v & 4 != 0 {
            return matches!(lv, 0x10F | 0x51F);
        }
        match (which, v & 1 != 0, v & 2 != 0) {
            (0, true, _) => lv == 0x217,
            (0, false, true) => lv == 0x10F,
            (1, true, _) => matches!(lv, 0x217 | 0x10F),
            (1, false, true) => matches!(lv, 0x10F | 0x217 | 0x412),
            _ => false,
        }
    }

    /// The opponent's attack reaches me at my class +0x1C (0x1CA468: a coming attack within 2951 mm, facing me).
    fn threat(&self, col: usize) -> bool {
        self.s.w(0x29C) != 0 && (self.dist() as u32) < 0xB87 && self.op.off_size() < 0x5000 && self.s.w(0x90) == 0 && self.reaches(self.rec(self.its_move()), self.s.w(0x1C), col)
    }

    /// A move's damage (0x1A4560: the first hit record whose requirements pass for me; +4's low half).
    fn damage(&self, m: i32) -> i32 {
        let l = if m & OPP_LIST != 0 { self.ol } else { self.ml };
        l.hit_record((m & 0xFFFF) as u32, |c, p| self.me.test(self.ml, c, p)).map_or(0, |h| i32::from(h.0 as i16))
    }

    fn filter(&self, f: Filter, c: &Cand) -> bool {
        let (m, e) = (self.rec(c.mv), self.ent(c.entry));
        let (m4, m8) = (m.u32(4), m.u32(8));
        let row = self.s.w(0x18);
        // (the common tail: no 0x20000, then the reach or 0x10000)
        let tail = |m4: u32| m4 & 0x2_0000 == 0 && (self.reaches(m, row, 0) || m4 & 0x1_0000 != 0);
        let recovers = || m.u8(0x1D) == 0 || m4 & 0x8_0000 != 0 || m8 & 0x20_0000 != 0;
        match f {
            Filter::All => true,
            Filter::F1ca660 => m.u32(0x28) & 0x7FF_FFFF & 0x10_0000 != 0,
            Filter::F1ca680 => recovers() && (e.cmd() == 0x8001 || m.u8(0x30) != 0 && m8 & 0x40_0000 == 0 && tail(m4)),
            Filter::F1ca740 => recovers() && m.u8(0x30) != 0 && !matches!(m.u16(8), 0x412 | 0x706) && m8 & 0x40_0000 == 0 && tail(m4),
            Filter::F1ca800 => m.u16(8) == 0x10F || m8 & 0x1_0000 != 0,
            Filter::F1ca838 => self.damage(c.mv) > 0 && m4 & 0x80_0000 == 0 && m.u8(0x30) != 0 && m.u8(0x1D) == 0 && m8 & 0x40_0000 == 0 && m.u8(0x30) < 0xC && tail(m4),
            Filter::F1ca918 => {
                if m4 & 0x2_0000 != 0 || m8 & 0x40_0000 != 0 || m.u8(0x30) == 0 || m.u8(0x1D) != 0 {
                    return false;
                }
                if self.damage(c.mv) < 0 || m4 & 0x80_0000 != 0 || !self.reaches(m, row, 0) {
                    return false;
                }
                let v = self.s.w(0x32C);
                let lv = m.u16(8);
                if v & 2 != 0 {
                    lv != 0x412
                } else if v & 1 != 0 {
                    lv != 0x412 && lv != 0x10F
                } else if v & 4 != 0 {
                    lv != 0x412 && lv != 0x217
                } else {
                    true
                }
            }
            Filter::F1caa40 => m4 & 0x8_0000 != 0 && m.u8(0x1D) == 0 && m4 & 0x2_0000 == 0,
            Filter::F1caa78 => m.u8(0x30) != 0 && m.u8(0x1D) == 0 && m8 & 0x40_0000 == 0 && m4 & 0x2_0000 == 0 && self.reaches(m, row, 0) && self.meets(m, 1),
            Filter::F1cab10 => m.u8(0x30) != 0 && m.u8(0x1D) == 0 && m.u16(8) != 0x412 && m8 & 0x40_0000 == 0 && m4 & 0x2_0000 == 0 && self.reaches(m, row, 0) && self.meets(m, 1),
            Filter::F1cabb8 => {
                m.u8(0x30) != 0 && m4 & 0x2_0000 == 0 && self.damage(c.mv) >= 0 && m4 & 0x80_0000 == 0 && m8 & 0x40_0000 == 0 && m.u8(0x1D) == 0 && self.reaches(m, row, 0) && e.cmd() & 0x3FE0 == 0
            }
            Filter::F1cac80 => e.cmd() == 0x8001 || m4 & 0x8_0000 != 0 && m8 & 0x60_0000 == 0 && m4 & 0x2_0000 == 0,
            Filter::F1cace0 => m8 & 0x40_0000 != 0 && e.0[0] & 0xBFE0 == 0,
            Filter::F1cad18 => m8 & 0x40_0000 != 0 && e.0[0] & 0x8200 != 0x200,
            Filter::F1cad50 => (m8 & 0x1_0000 != 0 || m8 & 0xFFFF == 0x51F) && m8 & 0x40_0000 == 0,
            Filter::F1cad90 => (m8 & 0x1_0000 != 0 || matches!(m8 & 0xFFFF, 0x51F | 0x10F)) && m8 & 0x40_0000 == 0,
            Filter::F1cadd8 => {
                let first = self.ml.moves.cancels.get(m.u32(0xC) as usize).copied().unwrap_or_default();
                self.has_code(Ent(first, 0), 0x55) && m8 & 0x40_0000 == 0
            }
            Filter::F1cae30 | Filter::F1caf00 => {
                let first = i32::from(m.u8(0x30));
                if m8 & 0x40_0000 != 0 || self.damage(c.mv) <= 0 || m4 & 0x80_0000 != 0 || first == 0 {
                    return false;
                }
                let ok = if f == Filter::F1cae30 { m.u8(0x1D) == 0 || m4 & 0x8_0000 != 0 } else { m.u16(8) != 0x412 };
                ok && first < self.s.w(0x298) && m4 & 0x2_0000 == 0 && self.reaches(m, row, 0)
            }
            Filter::F1cafc0 => m.u8(0x30) != 0 && m4 & 1 != 0 && m4 & 0x2_0000 == 0 && self.reaches(m, row, 0),
            Filter::F1cb020 => e.cmd() != 0x8002 && m4 & 0xFFFF == 0x1052,
            Filter::F1cb050 => m4 & 1 != 0 && m.u8(0x30) == 0,
            Filter::F1cb080 => m8 & 0x1_0000 != 0 && m.u8(0x1D) == 0 && m.u8(0x30) == 0,
            Filter::Dash => e.cmd() == 0x8001,
            Filter::BackDash => e.cmd() == 0x8002,
            Filter::F1cb0e8 => m4 & 0x2_0000 != 0,
            Filter::Never => false,
            Filter::F1cb110 => m.u8(0x30) == 0 && m.u8(0x1D) == 0 && m4 & 0x2_0000 == 0,
            Filter::F1cb168 => m.u8(0x1D) != 0 && m4 & 0x2_0000 == 0 && (m4 & 0x8_0000 != 0 || m8 & 0x20_0000 != 0),
            Filter::F1cb1b8 => m.u8(0x30) != 0 && (m4 & 0x8_0000 != 0 || m8 & 0x20_0000 != 0) && m4 & 0x2_0000 == 0,
            Filter::F1cb200 => e.0[3] & 0x400 != 0,
            Filter::F1cb280 => e.0[3] & 0x1400 != 0,
        }
    }

    /// Restore the out candidates a filter takes (0x1CA4F0: flag 0 -> 1; +0xA8 counts the live ones).
    fn restore(&mut self, f: Filter) -> i32 {
        let n = self.s.w(0xA4).clamp(0, CANDIDATES as i32) as usize;
        let mut k = 0;
        for i in 0..n {
            let c = self.cand[i];
            if c.flag == 0 && self.filter(f, &c) {
                self.cand[i].flag = 1;
                k += 1;
            }
        }
        self.s.add(0xA8, k);
        k
    }

    /// Strike the candidates a filter takes (0x1CA5A0: flag -> -1; the live ones struck leave +0xA8).
    fn strike(&mut self, f: Filter) -> i32 {
        let n = self.s.w(0xA4).clamp(0, CANDIDATES as i32) as usize;
        let mut k = 0;
        for i in 0..n {
            let c = self.cand[i];
            if c.flag >= 0 && self.filter(f, &c) {
                k += (c.flag > 0) as i32;
                self.cand[i].flag = -1;
            }
        }
        self.s.add(0xA8, -k);
        k
    }
}

impl Run<'_> {
    /// The candidates (0x1C74B8 `next`: also the moves my end entry leads to, their entries open from frame 0 / 1,
    /// skipping the last pick +0x88 once by chance; else 0x1C9330): every entry of my move's cancel list open now
    /// whose special gate and requirements pass and whose move isn't +4 0x800000. Each starts out (flag 0).
    fn build(&mut self, next: bool) -> i32 {
        let mut skip = if next { self.r.rand() & 7 } else { 0 };
        let mut n = 0usize;
        let f = i32::from(self.me.frame as i16);
        let first = self.rec(self.s.w(0x80)).u32(0xC) as usize;
        let mut full = self.scan(first, 0, &mut n, &mut skip, |e| (i32::from(e.u8(0x10))..=i32::from(e.u8(0x11))).contains(&f));
        if next && !full {
            // (0x1C83D4) the end entry, open now, to another move: that move's entries open at its start
            let end = self.ml.moves.cancels.iter().skip(first).take(4000).position(|e| e[0] as u16 == 0x8000);
            if let Some(end) = end.map(|k| Ent(self.ml.moves.cancels[first + k], 0)) {
                // (a lent list's end leads to my own list's move: its entries are my own list's, 0x1A03E8 bit 15)
                let to = self.to(end);
                if (i32::from(end.u8(0x10))..=i32::from(end.u8(0x11))).contains(&f) && to != self.my_move() {
                    let list = self.rec(to).u32(0xC) as usize;
                    full = self.scan(list, to & HOME, &mut n, &mut skip, |e| e.u8(0x10) < 2);
                }
            }
        }
        let _ = full;
        let mut n = n as i32;
        let f = self.s.w(0xB4);
        if f != 0 {
            self.s.set(0xA4, n);
            n -= self.strike(filter_at(f));
        }
        n
    }

    /// One list's entries into the candidates (from `first` to its 0x8000; 0x8003 its group's +0x12 entries): true when
    /// the table is full.
    fn scan(&mut self, first: usize, home: i32, n: &mut usize, skip: &mut i32, open: impl Fn(Ent) -> bool) -> bool {
        let chr = i32::from(self.ml.character);
        let difficulty = self.s.w(0x3C4);
        let l = self.list(home);
        for i in first..first + 4000 {
            let Some(&e) = l.moves.cancels.get(i) else { break };
            let e = Ent(e, home);
            if e.cmd() == 0x8000 {
                break;
            }
            let entries: Vec<(i32, Ent)> = if e.cmd() == 0x8003 {
                let g = usize::from(e.dest());
                (0..usize::from(e.u8(0x12))).filter_map(|k| l.moves.groups.get(g + k).map(|&x| (ENTRY | GROUP | home | (g + k) as i32, Ent(x, home)))).collect()
            } else {
                vec![(ENTRY | home | i as i32, e)]
            };
            for (tag, e) in entries {
                if !open(e) {
                    continue;
                }
                let id = (i32::from(e.dest()) + chr * 0xC00 + 1) as u16;
                if !special(id, self.r, difficulty) || !self.passes(e) {
                    continue;
                }
                if *n >= CANDIDATES {
                    return true;
                }
                let m = self.to(e);
                self.cand[*n].mv = m;
                if self.rec(m).u32(4) & 0x80_0000 != 0 {
                    continue;
                }
                if *skip != 0 && m == self.s.w(0x88) {
                    *skip = 0;
                    continue;
                }
                self.cand[*n] = Cand { flag: 0, mv: m, entry: tag };
                *n += 1;
            }
        }
        false
    }

    /// Commit to a move (0x1CB938): throws counted (+0xF4), an attack's wait (+0x8C) drawn anew, the timers reset.
    fn commit(&mut self, m: i32) {
        let r = self.rec(m);
        if r.u32(8) & 0x40_0000 != 0 {
            self.s.add(0xF4, 1);
        }
        if r.u8(0x30) == 0 {
            return;
        }
        let k = (self.r.rand() & 3) as usize + 1;
        self.s.set(0x8C, i32::from(self.s.h(0x33C)) + i32::from(self.s.h(0x33C + 2 * k)));
        self.s.set(0x5C, -1);
        if self.s.w(0x60) > 0 {
            self.s.set(0x60, -1);
        }
        for (o, v) in [(0x64, -1), (0x54, 0x28), (0x48, 0), (0x44, 0)] {
            self.s.set(o, v);
        }
    }

    /// The k-th live candidate (0x1CB9D8: forward or backward by +4's parity against the side flag +0).
    fn nth(&self, mut k: i32) -> i32 {
        let n = self.s.w(0xA4).clamp(0, CANDIDATES as i32);
        let forward = i32::from(self.s.hu(4) & 1) == self.s.w(0);
        let order: Box<dyn Iterator<Item = i32>> = if forward { Box::new(0..n) } else { Box::new((0..n).rev()) };
        for i in order {
            if self.cand[i as usize].flag > 0 {
                k -= 1;
                if k < 0 {
                    return i;
                }
            }
        }
        -1
    }

    /// Input candidate `i` now and commit to it.
    fn take(&mut self, i: i32) {
        let c = self.cand[i as usize];
        let e = self.ent(c.entry);
        self.input(e.cmd(), e.u16(2), c.mv);
        self.commit(c.mv);
    }

    /// A live candidate at random, input now (0x1CBAA8); its index or -1.
    fn any(&mut self) -> i32 {
        let n = self.s.w(0xA8);
        if n <= 0 {
            return -1;
        }
        let k = self.r.below(n);
        let i = self.nth(k);
        if i >= 0 {
            self.take(i);
        }
        i
    }

    /// A live candidate at random (0x1CBB70): one whose entry opens later in a window from frame 1 may wait for it by
    /// chance (+0x3A6: +0x258 on, +0x264 the frames, +0x25C / +0x260 the entry and move); else input now.
    fn any_late(&mut self) -> i32 {
        let n = self.s.w(0xA8);
        if n <= 0 {
            return -1;
        }
        let k = self.r.below(n);
        let i = self.nth(k);
        if i < 0 {
            return -1;
        }
        let c = self.cand[i as usize];
        if !self.late(&c) || !self.chance(0x3A6) {
            self.take(i);
            return i;
        }
        let e = self.ent(c.entry);
        let (end, at, f) = (i32::from(e.u8(0x11)), i32::from(e.u8(0x12)), i32::from(self.me.frame as i16));
        let wait = if at >= f {
            let half = (end - at) >> 1;
            let b = self.r.below(half);
            at - f + 1 + half + b
        } else {
            self.r.below(end - f)
        };
        self.s.set(0x258, 1);
        self.s.seth(6, 0);
        self.s.set(0x264, wait);
        self.s.set(0x25C, c.entry);
        self.s.set(0x260, c.mv);
        i
    }

    /// An entry whose window starts at 1 and opens (+0x12) later, to an attack that reaches (0x1CB218 / 0x1CB290).
    fn late(&self, c: &Cand) -> bool {
        let e = self.ent(c.entry);
        let (lo, hi, at) = (e.u8(0x10), e.u8(0x11), e.u8(0x12));
        if lo != 1 || at >= hi || at == 1 || hi == 0xFF {
            return false;
        }
        let m = self.rec(self.to(e));
        let (m4, m8) = (m.u32(4), m.u32(8));
        (m.u8(0x1D) == 0 || m4 & 0x8_0000 != 0 || m8 & 0x20_0000 != 0) && m.u8(0x30) != 0 && m8 & 0x40_0000 == 0 && m4 & 0x2_0000 == 0 && (self.reaches(m, self.s.w(0x18), 0) || m4 & 0x1_0000 != 0)
    }
}

/// A filter by its PS2 address (the CPU keeps +0xB4's as the address).
fn filter_at(a: i32) -> Filter {
    match a {
        0x1CA660 => Filter::F1ca660,
        0x1CA680 => Filter::F1ca680,
        0x1CA740 => Filter::F1ca740,
        0x1CA800 => Filter::F1ca800,
        0x1CA838 => Filter::F1ca838,
        0x1CA918 => Filter::F1ca918,
        0x1CAA40 => Filter::F1caa40,
        0x1CAA78 => Filter::F1caa78,
        0x1CAB10 => Filter::F1cab10,
        0x1CABB8 => Filter::F1cabb8,
        0x1CAC80 => Filter::F1cac80,
        0x1CACE0 => Filter::F1cace0,
        0x1CAD18 => Filter::F1cad18,
        0x1CAD50 => Filter::F1cad50,
        0x1CAD90 => Filter::F1cad90,
        0x1CADD8 => Filter::F1cadd8,
        0x1CAE30 => Filter::F1cae30,
        0x1CAF00 => Filter::F1caf00,
        0x1CAFC0 => Filter::F1cafc0,
        0x1CB020 => Filter::F1cb020,
        0x1CB050 => Filter::F1cb050,
        0x1CB080 => Filter::F1cb080,
        0x1CB0B8 => Filter::Dash,
        0x1CB0D0 => Filter::BackDash,
        0x1CB0E8 => Filter::F1cb0e8,
        0x1CB100 | 0x1CB108 | 0x1CB210 => Filter::Never,
        0x1CB110 => Filter::F1cb110,
        0x1CB168 => Filter::F1cb168,
        0x1CB1B8 => Filter::F1cb1b8,
        0x1CB200 => Filter::F1cb200,
        0x1CB280 => Filter::F1cb280,
        _ => Filter::All,
    }
}

/// A throw's motions broken by button 1 (+ 1 + 3 by chance) and by 2 (0x1C5978's table 0x30D190).
fn break_with(m: u16) -> Option<bool> {
    match m {
        0xCF41 | 0xCF43 | 0xCF46 | 0xCF48 | 0xCF4B | 0xCF4D | 0xCF50 | 0xCF51 | 0xCF77 | 0xCF79 | 0xCF7C | 0xCF7E | 0xCF81 | 0xCF83 | 0xCF86 | 0xCF87 => Some(true),
        0xCF42 | 0xCF44 | 0xCF47 | 0xCF49 | 0xCF4C | 0xCF4E | 0xCF52 | 0xCF53 | 0xCF78 | 0xCF7A | 0xCF7D | 0xCF7F | 0xCF82 | 0xCF84 | 0xCF88 | 0xCF89 => Some(false),
        _ => None,
    }
}

impl Run<'_> {
    /// Pick 0x18 (0x1C41B0): +0x6D0 1, every 24th frame.
    fn b1c41b0(&mut self) -> bool {
        self.me.input_phase == 1 && self.frame.is_multiple_of(24)
    }

    /// Pick 5 (0x1C4A48): a taken entry waits for its frame (+0x334): the pad holds.
    fn b1c4a48(&mut self) -> bool {
        self.me.pend.is_some()
    }

    /// Picks 6, 7, 0x16 (0x1D2BE8, 0x1D2CE0, 0x1D3948): the characters' own hooks (+0xAC / +0xB0, by chance +0x374
    /// while +0xC4 is off); every character's returns -1 (0x1D4160 / 0x1D4168 / 0x1C30E0): nothing, but the draw.
    fn b1d2be8(&mut self) -> bool {
        if self.s.w(0xC4) < 0 && self.s.w(0xAC) != 0 {
            self.chance(0x374);
        }
        false
    }
    fn b1d2ce0(&mut self) -> bool {
        if self.s.w(0xC4) < 0 && self.s.w(0xB0) != 0 {
            self.chance(0x374);
        }
        false
    }
    fn b1d3948(&mut self) -> bool {
        self.b1d2be8()
    }

    /// Pick 0x16 (0x1D37F0): with +0x176, a candidate whose option has 0x1400 (restored), input.
    fn b1d37f0(&mut self) -> bool {
        if self.me.b176() == 0 || self.s.w(0xA4) <= 0 || self.restore(Filter::F1cb280) <= 0 {
            return false;
        }
        self.any();
        true
    }

    /// Pick 0x17 (0x1D3848): a guard on a timer (+0x268 on, +0x26C the frames): the guard pad when it runs out.
    fn b1d3848(&mut self) -> bool {
        if self.s.w(0x268) == 0 {
            return false;
        }
        let t = self.s.w(0x26C) - 1;
        self.s.set(0x26C, t);
        if t == -1 {
            let g = self.guard();
            self.s.set(0x268, 0);
            if g == 0 {
                return false;
            }
            self.s.seth(6, g);
        } else if t < 0 {
            self.s.set(0x268, 0);
        }
        true
    }

    /// The guard pad (0x1CD530: the opponent in front; back against hit level 0x217, else down-back), the timers
    /// reset.
    fn guard(&mut self) -> i32 {
        if self.me.side != 0 {
            return 0;
        }
        for (o, v) in [(0x54, 0x28), (0x64, -1), (0x48, 0), (0x44, 0)] {
            self.s.set(o, v);
        }
        if self.s.w(0x330) != 0x217 {
            0xC000
        } else {
            0x8000
        }
    }

    /// The guard pad by the coming hit level (0x1CD578: back against 0x31F, 0x217, 0x412, else down-back).
    fn guard2(&mut self) -> i32 {
        if self.me.side != 0 {
            return 0;
        }
        for (o, v) in [(0x54, 0x28), (0x64, -1), (0x48, 0), (0x44, 0)] {
            self.s.set(o, v);
        }
        if matches!(self.s.w(0x330), 0x31F | 0x217 | 0x412) {
            0x8000
        } else {
            0xC000
        }
    }

    /// Pick 8 (0x1D0268): guard a coming attack (+0x9C from 0x1CE288's choice; +0x17F a move's own guard window by
    /// chance +0x356 / +0x3A4), or hold the crouch the guard posture wants (+0x90).
    fn b1d0268(&mut self) -> bool {
        if self.s.w(0x94) < 0 {
            let o = self.rec(self.its_move());
            let first = i32::from(o.u8(0x30));
            if first != 0 && first - 0x1E >= i32::from(self.op.frame as i16) {
                return false;
            }
        }
        if self.s.w(0x9C) != 0 && self.s.w(0x90) == 0 {
            let g = self.guard();
            if g == 0 {
                return false;
            }
            self.s.seth(6, g);
            return true;
        }
        if self.me.b17f() != 0 {
            let g = self.guard2();
            let p = if self.s.w(0x320) & 0x100_0000 != 0 { 0x356 } else { 0x3A4 };
            if g == 0 || !self.chance(p) {
                return false;
            }
            self.s.seth(6, g);
            return true;
        }
        if self.s.w(0x90) != 0 {
            let p = self.s.hu(8) & 0xF000;
            self.s.seth(6, i32::from(p));
            return true;
        }
        false
    }

    /// Pick 0xB (0x1CD5F0): thrown-out (+0x78): a candidate (all restored) when its first frame comes before the
    /// opponent's attack, or it is near / at my side.
    fn b1cd5f0(&mut self) -> bool {
        if self.s.w(0x78) == 0 || self.s.w(0xA4) == 0 {
            return false;
        }
        let m = self.rec(self.my_move());
        let sooner = self.s.w(0x298) < i32::from(m.u8(0x30)) - i32::from(self.me.frame as i16);
        if !sooner && self.s.w(0x18) < 3 && self.me.side != 2 {
            return true;
        }
        if self.restore(Filter::All) <= 0 {
            return true;
        }
        if self.any() >= 0 {
            self.s.set(0x8C, -1);
        }
        true
    }

    /// Pick 0x11 (0x1D03B0): not attacking: step aside or back from the opponent's attack, back off, or stand
    /// (+0x382 / +0x380 chances; Xiaoyu (7) turns her back).
    fn b1d03b0(&mut self) -> bool {
        if self.s.w(0x74) != 0 {
            return false;
        }
        let o = self.rec(self.its_move());
        let my_off = self.me.off_size();
        if o.u8(0x1D) != 0 && self.s.w(0x1C) < 2 && self.chance(0x382) {
            if my_off < 0x4000 && self.s.w(0x2C) < -0xA {
                self.s.seth(6, 0x6000);
                return true;
            }
            if i32::from(o.u8(0x1E)) - i32::from(self.op.frame as i16) >= 0x15 && my_off >= 0x4001 {
                self.s.seth(6, 0x2000);
                return true;
            }
        }
        if my_off < 0x6001 || self.s.w(0x1C) >= 2 {
            if my_off < 0x1001 || self.r.rand() >= my_off || self.chance(0x380) {
                return false;
            }
            self.away(8);
            if self.ml.character == 7 {
                let p = if self.me.off_size() < 0x4000 { 0x2000 } else { 0x8000 };
                self.s.seth(6, p);
                return true;
            }
            if self.s.w(0x29C) != 0 && self.r.rand() & 7 == 0 {
                let g = self.guard();
                self.s.seth(6, g);
                return true;
            }
            let p = if self.s.w(0x1C) < 3 && self.r.rand() & 1 != 0 { 0x8000 } else { 0x2000 };
            self.s.seth(6, p);
            return true;
        }
        if self.op.counter {
            self.s.seth(6, 0);
            return true;
        }
        if self.s.w(0x294) != 0 {
            let p = if i32::from(self.s.hu(4) & 1) != self.s.w(0) { 0x4020 } else { 0x4040 };
            self.s.seth(6, p);
            return true;
        }
        if self.chance(0x380) {
            let p = if self.ml.character == 7 && self.me.off_size() >= 0x4000 { 0x8000 } else { 0x2000 };
            self.s.seth(6, p);
            return true;
        }
        self.s.set(0x8C, -2);
        false
    }

    /// Set the walk-away timer (0x1C37E0: +0x44 = n, +0x48 = 0, +0x54 = n + 0x28).
    fn away(&mut self, n: i32) {
        self.s.set(0x54, n + 0x28);
        self.s.set(0x48, 0);
        self.s.set(0x44, n);
    }

    /// Set the walk timer with a direction (0x1C37C8: +0x44 = n, +0x48 = d, +0x54 = n + 0x3C).
    fn walk(&mut self, n: i32, d: i32) {
        self.s.set(0x54, n + 0x3C);
        self.s.set(0x48, d);
        self.s.set(0x44, n);
    }

    /// Pick 99 (0x1D0FC0): crouch while +0x68 runs, else hold the direction while +0x64 runs, else nothing.
    fn b1d0fc0(&mut self) -> bool {
        let p = if self.s.w(0x68) >= 0 {
            0x4000
        } else if self.s.w(0x64) < 0 {
            0
        } else {
            i32::from(self.s.hu(8) & 0xF000)
        };
        self.s.seth(6, p);
        true
    }
}

impl Fighter {
    /// +0x176 (my move entered on a hit) and +0x17F (a move's guard window).
    fn b176(&self) -> u8 {
        self.reacting as u8
    }
    fn b17f(&self) -> u8 {
        self.guard_win
    }
}

impl Run<'_> {
    /// My move's entries (0x8003 groups by their +0x12 count), with their tags, up to its 0x8000.
    fn entries(&self, m: i32) -> Vec<(i32, Ent)> {
        let first = self.rec(m).u32(0xC) as usize;
        let mut out = Vec::new();
        for i in first..first + 4000 {
            let Some(&e) = self.ml.moves.cancels.get(i) else { break };
            let e = Ent(e, 0);
            if e.cmd() == 0x8000 {
                break;
            }
            if e.cmd() == 0x8003 {
                let g = usize::from(e.dest());
                out.extend((0..usize::from(e.u8(0x12))).filter_map(|k| self.ml.moves.groups.get(g + k).map(|&x| (ENTRY | GROUP | (g + k) as i32, Ent(x, 0)))));
            } else {
                out.push((ENTRY | i as i32, e));
            }
        }
        out
    }

    /// The special gate of an entry (its destination + 0xC00 x my character + 1).
    fn gate(&mut self, e: Ent) -> bool {
        let id = (i32::from(e.dest()) + i32::from(self.ml.character) * 0xC00 + 1) as u16;
        let d = self.s.w(0x3C4);
        special(id, self.r, d)
    }

    /// Any entry of my move holds requirement code `c` (0x1CD430).
    fn has_entry_code(&self, c: u16) -> bool {
        self.entries(self.my_move()).iter().any(|&(_, e)| self.has_code(e, c))
    }

    /// A throw's break (0x1C4B68): of my move's entries open now, through their gate, one testing a break code
    /// (0x5C 1 + 2, 0x5A 1, 0x5B 2, 0x5D its own buttons or motion input) at random: the buttons to press (0x8005: its
    /// motion input plays).
    fn break_buttons(&mut self) -> i32 {
        let f = i32::from(self.me.frame as i16);
        let mut found = Vec::new();
        for (_, e) in self.entries(self.my_move()) {
            if !(i32::from(e.u8(0x10))..=i32::from(e.u8(0x11))).contains(&f) {
                continue;
            }
            if self.gate(e) && [0x5C, 0x5A, 0x5B, 0x5D].iter().any(|&c| self.has_code(e, c)) {
                found.push(e);
                if found.len() >= 0x10 {
                    break;
                }
            }
        }
        if found.is_empty() {
            return 0;
        }
        let k = self.r.below(found.len() as i32);
        let e = found[k.clamp(0, found.len() as i32 - 1) as usize];
        if self.has_code(e, 0x5C) {
            3
        } else if self.has_code(e, 0x5A) {
            1
        } else if self.has_code(e, 0x5B) {
            2
        } else if self.has_code(e, 0x5D) {
            if e.cmd() > 0x8004 {
                self.play(INPUT | e.1 | i32::from(e.cmd() - 0x8005));
                0x8005
            } else {
                i32::from(e.u16(2) & 0xF)
            }
        } else {
            i32::from(e.cmd())
        }
    }

    /// A throw's follow-up (0x1C61F0: by chance +0x34C, up to +0x346 - 1 of them): one of my move's entries through
    /// their gate and requirements at random, due at its window's start (+0x11C, the entry +0x120).
    fn follow_up(&mut self) {
        let n = self.s.w(0xF4);
        if n < 0 || n >= i32::from(self.s.h(0x346)) - 1 || !self.chance(0x34C) {
            return;
        }
        let mut found = Vec::new();
        for (tag, e) in self.entries(self.my_move()) {
            if self.gate(e) && self.passes(e) {
                found.push((tag, e));
                if found.len() >= 6 {
                    break;
                }
            }
        }
        if found.is_empty() {
            self.s.set(0x11C, -1);
            self.s.set(0x120, 0);
            self.s.set(0xF4, -1);
            return;
        }
        self.s.add(0xF4, 1);
        self.s.set(0x100, self.my_move());
        let k = self.r.below(found.len() as i32);
        let (tag, e) = found[k.clamp(0, found.len() as i32 - 1) as usize];
        self.s.set(0x11C, i32::from(e.u8(0x10)) + 1);
        self.s.set(0x120, tag);
    }

    /// A throw being broken by its motion (0x1C5978): by chance +0x34A / 2 the right buttons (1 or 2; 1 + 3 or 2 + 3
    /// a quarter of the time), else rarely (40 / 4096) 1 or 2 by the frame's parity.
    fn throw_break(&mut self) -> i32 {
        let p = self.s.h(0x34A) / 2;
        if self.r.chance(p) {
            match break_with(self.rec(self.its_move()).u16(0x14)) {
                Some(true) => {
                    if self.r.chance(0x400) {
                        10
                    } else {
                        2
                    }
                }
                Some(false) => {
                    if self.r.chance(0x400) {
                        5
                    } else {
                        1
                    }
                }
                None => 0,
            }
        } else if self.r.chance(0x28) {
            if self.frame & 1 == 0 {
                1
            } else {
                2
            }
        } else {
            0
        }
    }

    /// Pick 2 (0x1C62F0): throws: as the thrower its follow-ups at their frame; thrown, the break (by the motion,
    /// its window 8..16; by chance +0x34A + 0x28 for the 1 + 2 ones; else my entries' break codes by chance +0x34A).
    fn b1c62f0(&mut self) -> bool {
        let its = self.rec(self.its_move()).u16(0x14);
        let mine = self.rec(self.my_move()).u16(0x14);
        if self.me.pair == 0 && !motion_1c5840(its) && !motion_1c58c0(mine) {
            self.s.set(0x11C, -1);
            self.s.set(0x120, 0);
            self.s.set(0x100, 0);
            self.s.set(0xF4, 0);
            return false;
        }
        for (o, v) in [(0x54, 0x28), (0x48, 0), (0x44, 0), (0x64, -1)] {
            self.s.set(o, v);
        }
        let same = self.my_move() == self.s.w(0x100);
        if self.me.pair > 0 {
            if !same {
                self.follow_up();
            }
            if i32::from(self.me.frame as i16) != self.s.w(0x11C) {
                self.s.seth(6, 0);
                return true;
            }
            let e = self.ent(self.s.w(0x120));
            self.input(e.cmd(), e.u16(2), MOVE);
            return true;
        }
        if motion_1c5840(its) {
            let window = (8..=16).contains(&(self.op.frame as u16)) && break_with(its).is_some();
            let k = if window { self.throw_break() } else { 0 };
            if k != 0 {
                self.input(0, k as u16, 0);
            } else {
                self.s.seth(6, 0);
            }
            return true;
        }
        if motion_1c58c0(mine) {
            let p = (i32::from(self.s.h(0x34A)) + 0x28) % 4096;
            if (self.r.rand() & 0xFFF) < p && self.frame & 1 == 0 {
                let b = [1, 5, 2, 6][(self.r.rand() & 3) as usize];
                self.input(0, b, 0);
            }
            return true;
        }
        if same {
            self.s.seth(6, 0);
            return true;
        }
        self.s.add(0xF4, -1);
        self.s.set(0x100, self.my_move());
        if self.chance(0x34A) {
            match self.break_buttons() {
                0x8005 => {}
                0 => self.s.seth(6, 0),
                k => {
                    self.input(0, k as u16, 0);
                }
            }
        }
        true
    }

    /// Pick 3 (0x1D0FF8): airborne (+0x320 0x7402) out of an attack: an input among my candidates by chance (+0x39C:
    /// options 0x400), else nothing.
    fn b1d0ff8(&mut self) -> bool {
        let m = self.rec(self.my_move());
        if self.s.w(0x320) & 0xFFFF != 0x7402 || m.u8(0x30) != 0 || motion_1c5440(m.u16(0x14)) {
            return false;
        }
        for (o, v) in [(0x54, 0x28), (0x48, 0), (0x44, 0), (0x64, -1), (0xA8, 0)] {
            self.s.set(o, v);
        }
        self.s.set(0x80, self.my_move());
        let n = self.build(false);
        self.s.set(0xA4, n);
        if n <= 0 {
            self.s.seth(6, 0);
            return true;
        }
        if self.chance(0x39E) && self.restore(Filter::Never) > 0 {
            self.s.set(0x8C, -1);
            self.s.set(0xDC, 1);
            self.s.set(0xD8, 1);
            self.any();
            return true;
        }
        if self.chance(0x39C) && self.restore(Filter::F1cb200) > 0 {
            self.any();
        } else {
            self.s.seth(6, 0);
        }
        true
    }

    /// Pick 4 (0x1D1158): down (+0x320 0x404): its wake-up: an entry with code 0x51 (a held 2 a while), else by the
    /// opponent's attack and the distance a set of options (1 up, 2 roll by the walls, 4 back, 8 / 16 / 32 the
    /// candidates of filters 0x1CA680 / 0x1CA800 / 0x1CAC80) one at random.
    fn b1d1158(&mut self) -> bool {
        if self.me.counter || self.s.w(0x320) & 0x404 == 0 || motion_1c5440(self.rec(self.my_move()).u16(0x14)) {
            self.s.set(0x318, 0);
            self.s.set(0x40, 0);
            return false;
        }
        if self.s.w(0x310) < 0 {
            self.s.set(0x314, 0);
        } else {
            self.s.add(0x314, 1);
        }
        if self.has_entry_code(0x51) {
            self.s.set(0x40, 1);
            self.s.add(0x98, -1);
            if self.s.w(0x98) >= 0 {
                self.s.seth(6, 0);
            } else {
                let k = (self.r.rand() & 3) as usize;
                self.s.seth(6, 0x10);
                self.s.set(0x98, i32::from(self.s.h(0x334 + 2 * k)));
            }
            return true;
        }
        self.s.set(0xA8, 0);
        self.s.set(0x80, self.my_move());
        let n = self.build(false);
        self.s.set(0xA4, n);
        if n <= 0 {
            self.s.seth(6, 0);
            return true;
        }
        self.s.add(0x318, 1);
        for (o, v) in [(0x40, 1), (0x54, 0x28), (0x64, -1), (0xC4, 0x10), (0x48, 0), (0x44, 0)] {
            self.s.set(o, v);
        }
        let o = self.rec(self.its_move());
        let op_f = i32::from(self.op.frame as i16);
        let parity = i32::from(self.s.hu(4) & 1) == self.s.w(0);
        let opts = 'o: {
            if self.s.w(0x318) >= 0xB4 {
                break 'o 0x3F;
            }
            let coming = self.s.w(0x32C) & 0x20_0000 != 0 && o.u8(0x30) == 0 || self.s.w(0x330) == 0x607 && self.s.w(0x328) & 0x1_0000 == 0;
            if coming && op_f < i32::from(o.u8(0x31)) {
                self.s.seth(6, 0);
                return true;
            }
            if self.s.w(0x32C) & 0x10_0000 != 0 {
                break 'o 0x80;
            }
            if o.u8(0x30) != 0 {
                if self.s.w(0x298) >= 0xC || i32::from(o.u8(0x31)) < op_f {
                    if self.s.w(0x18) < 2 {
                        self.s.set(0x40, 0);
                        break 'o if self.s.w(0x32C) & 2 != 0 { 0x38 } else { 0x28 };
                    }
                    break 'o 0;
                }
                if self.s.w(0x330) == 0x10F || self.s.w(0x328) & 0x1_0000 != 0 {
                    if !parity {
                        break 'o 0;
                    }
                    self.s.set(0x40, 0);
                    if self.r.rand() & 2 != 0 && self.s.w(0x18) < 2 {
                        break 'o 0x38;
                    }
                    if o.u8(0x1D) == 0 && self.me.off_size() < 0x4001 && self.s.w(0x32C) & 0x20_0000 == 0 {
                        break 'o 4;
                    }
                    break 'o if self.r.rand() & 0x3F != 0 { 2 } else { 4 };
                }
                let c = self.s.w(0x1C);
                let opts = if c < 3 && (c < 2 || self.s.w(0x2C) < 0xB) {
                    if self.r.rand() & 0xF == 0 {
                        0
                    } else {
                        3
                    }
                } else {
                    1
                };
                self.s.set(0x40, 0);
                break 'o opts;
            }
            if self.s.w(0x18) < 3 {
                if !parity {
                    break 'o 0;
                }
                self.s.set(0x40, 0);
                if self.s.w(0x8C) < 0 && self.r.rand() & 0x3F == 0 && self.s.w(0x18) < 2 {
                    self.s.set(0x40, 0);
                    break 'o 0x38;
                }
                break 'o if (self.r.rand() & 0xFFF) > 0x198 { 3 } else { 7 };
            }
            let opts = if (self.r.rand() & 0xFFF) > 0x198 { 3 } else { 7 };
            self.s.set(0x40, 0);
            opts
        };
        if opts == 0x80 {
            self.s.seth(6, 0);
            return false;
        }
        if opts & 0x3F == 0 {
            self.s.seth(6, 0);
            return true;
        }
        let pick = loop {
            let k = self.r.below(6).clamp(0, 5);
            if opts & (1 << k) != 0 {
                break 1 << k;
            }
        };
        match pick {
            1 => self.s.seth(6, 0x1000),
            2 => {
                let quiet = self.s.hu(4) & 7 != 0;
                let (a, b) = (self.s.h(0x41C), self.s.h(0x41E));
                let roll = if self.s.h(0x418) == 0 || a == b { quiet } else { b < a };
                self.s.seth(6, if roll { 0x80 } else { 0x4080 });
            }
            4 => self.s.seth(6, 0x8000),
            8 | 16 | 32 => {
                let f = [Filter::F1ca680, Filter::F1ca800, Filter::F1cac80][(pick / 16).min(2) as usize];
                self.restore(f);
                self.wake();
            }
            _ => self.wake(),
        }
        true
    }

    /// The wake-up's end (0x1D1678): a live candidate (+0x310 50 frames), else up after 180 frames down.
    fn wake(&mut self) {
        if self.s.w(0xA8) > 0 {
            if self.any() >= 0 {
                self.s.set(0x310, 0x32);
            }
        } else if self.s.w(0x318) < 0xB4 || (self.s.hu(4) >> 1) & 7 != 0 {
            self.s.seth(6, 0);
        } else {
            self.s.seth(6, 0x1000);
        }
    }
}

impl Run<'_> {
    /// The entries of the move +0x80 whose move has +0x28 bit 0x100000 (0x1CBDE8: up to 4 at +0x12C, +0x128 their
    /// count).
    fn list_12c(&mut self) -> i32 {
        let mut n = 0;
        for (tag, e) in self.entries(self.s.w(0x80)) {
            if self.rec(self.to(e)).u32(0x28) & 0x7FF_FFFF & 0x10_0000 == 0 {
                continue;
            }
            self.s.set(0x12C + 4 * n, tag);
            n += 1;
            if n >= 4 {
                break;
            }
        }
        self.s.set(0x128, n as i32);
        n as i32
    }

    /// The entries of the move +0x80 to throws (+8 0x200000, +4 0x80000; 0x400000 by chance +0x34E; none when +0x294)
    /// that reach (0x1CBF20: up to 48 at +0x14C, +0x148 their count; a recovering move only for characters other
    /// than Paul, or 13 / 4096).
    fn list_14c(&mut self) -> i32 {
        let roll = self.r.rand() & 0xFFF;
        let mut n = 0;
        for (tag, e) in self.entries(self.s.w(0x80)) {
            let m = self.rec(self.to(e));
            let (m4, m8) = (m.u32(4), m.u32(8));
            if self.s.w(0x294) != 0 && m8 & 0x40_0000 != 0 {
                continue;
            }
            if m8 & 0x20_0000 == 0 && m4 & 0x8_0000 == 0 && (m8 & 0x40_0000 == 0 || !self.chance(0x34E)) {
                continue;
            }
            if m4 & 0x2_0000 != 0 {
                continue;
            }
            let ok = m.u8(0x1D) == 0 || self.ml.character != 0 || roll < 0xD;
            if !ok || !self.reaches(m, self.s.w(0x18), 0) {
                continue;
            }
            self.s.set(0x14C + 4 * n, tag);
            n += 1;
            if n >= 0x30 {
                break;
            }
        }
        self.s.set(0x148, n as i32);
        n as i32
    }

    /// The entries of the move +0x80 open at 1 and due at their window's end (0x1CC120: up to 10 at +0x220, +0x21C
    /// their count, +0x24C the latest end under 60; a +0x28 0x100000 move left out by chance +0x380).
    fn list_220(&mut self) -> i32 {
        if self.s.w(0x214) != 0 {
            self.s.set(0x214, 0);
            return 0;
        }
        self.s.set(0x24C, 0);
        let mut n = 0;
        for (tag, e) in self.entries(self.s.w(0x80)) {
            if e.u8(0x10) != 1 || e.u8(0x11) != e.u8(0x12) {
                continue;
            }
            if self.rec(self.to(e)).u32(0x28) & 0x7FF_FFFF & 0x10_0000 != 0 && self.chance(0x380) {
                continue;
            }
            self.s.set(0x220 + 4 * n, tag);
            let end = i32::from(e.u8(0x11));
            if end < 0x3C && self.s.w(0x24C) < end {
                self.s.set(0x24C, end);
            }
            n += 1;
            if n >= 10 {
                break;
            }
        }
        self.s.set(0x21C, n as i32);
        n as i32
    }

    /// Pick 0xA (0x1CC2D8): the candidates, rebuilt each frame (0x1C74B8); at my move's (re)start its lists of
    /// follow-ups (+0x124 / +0x144 / +0x218 on) hold the direction; 221 frames in one move: any candidate.
    fn b1cc2d8(&mut self) -> bool {
        let mut held = false;
        self.s.set(0xA8, 0);
        self.s.set(0xA4, 0);
        if self.s.w(0x14) != 0 {
            self.s.set(0x80, self.my_move());
            for o in [0x258, 0x26C, 0x268] {
                self.s.set(o, 0);
            }
            self.s.set(0x70, i32::from(self.me.frame as i16));
            let hold = |r: &mut Self| {
                let p = r.s.hu(8) & 0xF000;
                r.s.seth(6, i32::from(p));
                true
            };
            if self.s.w(0x124) > 0 {
                if self.list_12c() > 0 {
                    held = hold(self);
                } else {
                    self.s.set(0x124, 0);
                    self.s.set(0x128, 0);
                }
            } else if self.s.w(0x144) > 0 {
                if self.list_14c() > 0 {
                    held = hold(self);
                } else {
                    self.s.set(0x144, 0);
                    self.s.set(0x148, 0);
                }
            } else if self.s.w(0x78) == 0 {
                if self.rec(self.my_move()).u8(0x30) == 0 {
                    self.s.set(0xF8, 0);
                    for o in [0x21C, 0x148, 0x128, 0x218, 0x144, 0x124] {
                        self.s.set(o, 0);
                    }
                } else if self.list_220() > 0 {
                    self.s.add(0x218, 1);
                    held = hold(self);
                } else {
                    self.s.set(0x218, 0);
                    self.s.set(0x21C, 0);
                }
            }
        }
        self.s.set(0x70, i32::from(self.me.frame as i16));
        let n = self.build(true);
        self.s.set(0xA4, n);
        if self.s.w(0x34) >= 0xDD && self.restore(Filter::All) > 0 && ((self.s.w(0x430) - 3) as u32 >= 2 || self.s.w(0x18) <= 0) {
            self.any();
            return true;
        }
        held
    }
}

/// [`Inputs`]' tags for [`Run::play`].
const SIDESTEPS: i32 = 0x0400_0000;
const STEP: i32 = 0x0040_0000;

impl Run<'_> {
    /// The opponent's move has timed command 0x8049 (0x1C30C0 / 0x1C2FC0).
    fn its_0x8049(&self) -> bool {
        self.ol.commands(self.op.mv).iter().any(|c| c[1] == 0x8049)
    }

    /// How often the opponent's current move is in its last 20 attacks (0x1D38B0; none in practice, TEKKEN FORCE or
    /// with no active frames).
    fn repeats(&self) -> i32 {
        if matches!(self.mode, 7 | 8) || self.force.is_some() || self.rec(self.its_move()).u8(0x30) == 0 {
            return 0;
        }
        let t = self.its_move();
        (0..20).filter(|&k| self.s.w(0x2C0 + 4 * k) == t).count() as i32
    }

    /// A side to step to (0x1D2E68 / 0x1D2F40's choice): the walls around, else by the opponent's turn +0x80, else
    /// at random (bit 4).
    fn step_side(&mut self, walls_424: bool) -> i32 {
        let a3 = self.op.off as u16;
        let (w40c, w410) = (self.s.w(0x40C) != 0, self.s.w(0x410) != 0);
        let (h41c, h41e) = (self.s.h(0x41C), self.s.h(0x41E));
        if walls_424 && w40c && h41c == h41e {
            return (self.s.h(0x424) >= self.s.h(0x426)) as i32;
        }
        if w40c || w410 {
            return (h41c >= h41e) as i32;
        }
        if (a3 as u32).wrapping_sub(0x101) < 0x7EFF {
            0
        } else if (a3.wrapping_add(0x7FFF)) < 0x7EFE {
            1
        } else {
            (self.r.rand() >> 4) & 1
        }
    }

    /// Sidestep (0x1D2E68: `side` 0 down, 1 up; -1 chosen, mirrored when I am on the screen's right).
    /// shortcut: the screen sides compare the pelvis' screen x (+0xDA8) as the rules' +0x19E; upgrade with +0xDA8
    fn sidestep(&mut self, side: i32) {
        let side = if side == -1 {
            let k = self.step_side(false);
            if self.me.right {
                1 - k
            } else {
                k
            }
        } else {
            side
        };
        self.play(SIDESTEPS | side.clamp(0, 1));
        for (o, v) in [(0x64, -1), (0x54, 0x28), (0x48, 0), (0x44, 0)] {
            self.s.set(o, v);
        }
    }

    /// Step in or out (0x1D2F40: up or down held; `side` as [`Self::sidestep`], mirrored when not on the right).
    fn step_pad(&mut self, side: i32) {
        let side = if side == -1 {
            let k = self.step_side(true);
            if self.me.right {
                k
            } else {
                1 - k
            }
        } else {
            side
        };
        self.s.seth(6, if side == 1 { 0x1000 } else { 0x4000 });
    }

    /// An entry to a move of motion `m` is open now (0x1CC470: my move's entries through their gate and requirements,
    /// else my end entry's move's from frame 1).
    fn can_reach(&mut self, motion: u16) -> bool {
        let f = i32::from(self.me.frame as i16);
        let open = |e: Ent| (i32::from(e.u8(0x10))..=i32::from(e.u8(0x11))).contains(&f);
        let mut found = false;
        let first = self.rec(self.my_move()).u32(0xC) as usize;
        let groups = |r: &Self, first: usize| -> Vec<Vec<Ent>> {
            let mut out = Vec::new();
            for i in first..first + 4000 {
                let Some(&e) = r.ml.moves.cancels.get(i) else { break };
                let e = Ent(e, 0);
                if e.cmd() == 0x8000 {
                    break;
                }
                out.push(if e.cmd() == 0x8003 {
                    let g = usize::from(e.dest());
                    (0..usize::from(e.u8(0x12))).filter_map(|k| r.ml.moves.groups.get(g + k).map(|&x| Ent(x, 0))).collect()
                } else {
                    vec![e]
                });
            }
            out
        };
        for g in groups(self, first) {
            for e in g {
                if self.rec(self.to(e)).u16(0x14) != motion || !open(e) {
                    continue;
                }
                if self.gate(e) && self.passes(e) {
                    found = true;
                    break;
                }
            }
        }
        if found {
            return true;
        }
        let Some(end) = self.ml.moves.cancels.iter().skip(first).take(4000).find(|e| e[0] as u16 == 0x8000) else { return false };
        let end = Ent(*end, 0);
        let to = self.to(end);
        if to == self.my_move() || !open(end) {
            return false;
        }
        for g in groups(self, self.rec(to).u32(0xC) as usize) {
            for e in g {
                if self.rec(self.to(e)).u16(0x14) != motion || e.u8(0x10) != 1 || !open(e) {
                    continue;
                }
                if self.gate(e) && self.passes(e) {
                    found = true;
                    break;
                }
            }
        }
        found
    }

    /// The opponent attacks low or throws, close: crouch moves or a back dash; or a guard on a timer (0x1CB348, by
    /// the coming hit level +0x330).
    fn defend(&mut self) -> i32 {
        if self.dist() as u32 >= 0xB87 {
            return 0;
        }
        if self.s.w(0x2AC) != 0 {
            let mut n = 0;
            if self.s.w(0x330) != 0x217 && self.s.w(0x3C4) != 0 {
                n = self.restore(Filter::F1cb050);
            }
            if self.s.w(0x1C) >= 3 {
                n += self.restore(Filter::BackDash);
            }
            return n;
        }
        let mut n = 0;
        if self.s.w(0x29C) != 0 {
            match self.s.w(0x330) {
                0x217 => n = self.restore(Filter::F1cb020),
                0x412 => {
                    let p = self.me.c8 & 0xFFFF;
                    if p == 0x2821 || p == 0x3029 {
                        n = self.restore(Filter::F1cb050);
                    } else {
                        n = self.restore(Filter::F1cb020);
                        let r = (self.r.rand() & 0xFFF) % 50;
                        let more = if r != 0 {
                            let seen = self.repeats();
                            let r2 = self.r.rand();
                            (r2 % 2) + 5 - self.s.w(0x3C4) < seen
                        } else {
                            true
                        };
                        if more && self.s.w(0x3C4) != 0 {
                            n += self.restore(Filter::F1cb050);
                        }
                        if self.s.w(0x1C) >= 3 {
                            n += self.restore(Filter::BackDash);
                        }
                    }
                }
                0x31F => {
                    if self.r.below(0x3FFF) != 0 {
                        n = self.restore(Filter::F1cb020);
                    } else {
                        self.guard_timer(false);
                        return -1;
                    }
                }
                0x10F => {
                    if self.s.w(0x1C) >= 3 {
                        n = self.restore(Filter::BackDash);
                    } else {
                        self.guard_timer(true);
                        return -1;
                    }
                }
                0x706 => {
                    n = self.restore(Filter::F1cb050);
                    if self.s.w(0x1C) >= 3 {
                        n += self.restore(Filter::BackDash);
                    }
                }
                _ => {}
            }
        }
        if self.s.w(0x2C) < -0x46 && self.s.w(0x1C) < 3 {
            n = self.restore(Filter::BackDash);
        }
        n
    }

    /// The guard timer (+0x268 on, +0x26C the frames before the opponent's attack's first frame, less 4 to 4 + more).
    fn guard_timer(&mut self, low: bool) {
        self.s.set(0x268, 1);
        let o = self.rec(self.its_move());
        let k = i32::from(o.u8(0x30)) - i32::from(self.op.frame as i16);
        let t = if k - 4 > 0 {
            self.r.below(k - 4) + 4
        } else if k <= 0 {
            0
        } else {
            self.r.below(4)
        };
        self.s.set(0x26C, t);
        // (TEKKEN FORCE: at once by chance against its motions 0x1C57F8, 0x1CB704)
        if self.force.is_some() && motion_1c57f8(o.u16(0x14)) && self.r.rand() & 7 == 0 {
            self.s.set(0x26C, 0);
        }
        let _ = low;
    }

    /// Throws close in by chance (0x1CB7C8: +0x34E those not a plain command 0x400000 / 0x8200 entries, else the
    /// commands without directions 5..13).
    fn throws(&mut self) -> i32 {
        if self.s.w(0x18) >= 2 {
            return 0;
        }
        if self.chance(0x34E) {
            let n = self.restore(Filter::F1cad18);
            if n > 0 {
                self.s.set(0xF8, 1);
                return n;
            }
        }
        self.restore(Filter::F1cace0)
    }

    /// Punish at reach (0x1CB878: a dash at class 2 (32 / 4096) or 3 (1 / 4), then the attacks sooner than the
    /// opponent's (+0x298) by its posture).
    fn punish(&mut self) -> i32 {
        let r = (self.r.rand() >> 1) & 0xFFF;
        let c = self.s.w(0x18);
        let dash = match c {
            2 => r < 0x20,
            3 => r < 0x400,
            _ => false,
        };
        let mut n = if dash { self.restore(Filter::Dash) } else { 0 };
        let f = if self.s.w(0x32C) & 1 != 0 { Filter::F1caf00 } else { Filter::F1cae30 };
        n += self.restore(f);
        n
    }
}

/// [`Data::own`]'s tag for [`Run::play`].
const OWN: i32 = 0x0080_0000;

impl Run<'_> {
    /// The attack's choice (0x1CD6A0, from pick 0x12 with the wait `wait` = +0x8C): the candidates it restores, -1 when
    /// an input is under way, 0 to wait (the opponent's attack's timing +0x94; sidesteps and back dashes from the
    /// opponent's side; dashes at an airborne opponent; punishes; my character's own inputs; then by the parameters
    /// +0x352 / +0x354 / +0x380 the attacks of filters 0x1CA918, 0x1CA838, 0x1CA740, 0x1CABB8, 0x1CB168, 0x1CB110,
    /// 0x1CA680, each with the 0x1CAC80 ones).
    fn attack(&mut self, wait: i32) -> i32 {
        let mut wait = wait;
        if self.s.w(0x13C) != 0 {
            self.strike(Filter::F1ca660);
        }
        if self.s.w(0xB8) >= 0x1A && self.s.w(0x94) < 0 && self.s.w(0x90) == 0 {
            let r = (self.r.rand() & 7) + 4;
            let v = self.s.w(0x298) - r;
            self.s.set(0x94, if v < 4 { 3 } else { v });
        }
        if self.s.w(0x94) > 0 {
            return 0;
        }
        if self.s.w(0xDC) != 0 || self.s.w(0xE4) != 0 {
            wait = -1;
        } else {
            let mut bc = true;
            if self.s.w(0xB8) >= 0x1A && !self.r.chance(self.s.h(0x380) / 2) {
                wait = -1;
                bc = false;
            }
            if bc && (1..=19).contains(&self.s.w(0xBC)) && !self.chance(0x380) {
                wait = -1;
            }
        }
        if self.chance(0x382) && self.op.counter && self.s.w(0x32C) & 0xFFFF != 0x7402 {
            let o = self.rec(self.its_move());
            let (a, b, f) = (i32::from(o.u8(0x1D)), i32::from(o.u8(0x1E)), i32::from(self.op.frame as i16));
            if f >= a + ((b - a) >> 1) && f <= b && self.me.off_size() < 0x4001 && self.s.w(0x18) == 2 {
                self.s.set(0x8C, -1);
            }
        }
        if self.its_0x8049() && self.s.w(0x18) < 3 && self.chance(0x35A) {
            self.s.add(0x8C, -2);
        }
        let quick = self.s.w(0x32C) & 0x605 != 0 || self.op.counter || self.op.b267() || self.s.w(0x298) < 0xA;
        if quick {
            self.s.set(0xE4, 0);
        }
        // the opponent open (+0x294), no parry: step aside, back off, sidestep, dash in
        if self.s.w(0x294) != 0 && self.s.w(0xC0) == 0 {
            if self.s.w(0x74) != 0 {
                return 0;
            }
            let k = if self.chance(0x380) { wait } else { -1 };
            if self.me.off_size() >= 0x4001 && self.r.rand() & 7 == 0 {
                let n = self.restore(Filter::F1cb0e8);
                if n > 0 {
                    return n;
                }
            }
            if k >= 0 {
                return 0;
            }
            let a = self.r.rand() & 0xFFF;
            let n = if a < 0x334 {
                self.restore(Filter::F1cadd8)
            } else if a < 0x3AF {
                let s = self.r.rand() & 1;
                self.sidestep(s);
                -1
            } else if a < 0x6E2 {
                self.restore(Filter::F1cad50)
            } else if a < 0x75D && self.s.w(0x320) & 1 == 0 {
                self.restore(Filter::F1cb050)
            } else if a < 0x829 {
                self.restore(Filter::BackDash)
            } else if ((self.s.w(0x18) - 2) as u32) < 2 && a < 0x9C3 {
                self.play(STEP);
                -1
            } else {
                self.restore(Filter::F1cad90)
            };
            return if n >= 0 { n } else { -1 };
        }
        // the opponent airborne: dash in
        if self.s.w(0x32C) & 0xFFFF == 0x7402 && self.chance(0x376) && self.s.w(0x32C) & 2 == 0 {
            let mut n = 0;
            if self.s.w(0x18) >= 3 {
                let f = if self.s.w(0x2C) < 0x33 && self.r.rand() & 7 == 0 { Filter::F1cb080 } else { Filter::Dash };
                n = self.restore(f);
                if n > 0 {
                    self.walk(0xFA, 2);
                }
            } else if self.s.w(0x18) >= 2 {
                let f = if self.r.rand() & 0xF != 0 { Filter::F1cb080 } else { Filter::Dash };
                n = self.restore(f);
            }
            if self.s.w(0x18) >= 4 || self.s.w(0x2BC) != 0 || self.chance(0x380) {
                return n;
            }
            self.s.set(0x8C, -1);
            let f = if !self.op.counter && self.r.rand() & 0x3F < 0x20 && self.s.w(0xB4) == 0 { Filter::F1cab10 } else { Filter::F1caa78 };
            return n + self.restore(f);
        }
        if self.s.w(0x60) >= 0 {
            let n = self.restore(Filter::F1cb1b8);
            if n > 0 {
                self.s.set(0x60, -1);
            }
            return n;
        }
        // the opponent recovering (+0x2A0) or attacking: punish / counter
        let on = if self.s.w(0x2A0) != 0 { true } else { (self.s.w(0x29C) != 0 || self.s.w(0x2AC) != 0) && self.s.w(0xC0) == 0 };
        if on {
            if self.s.w(0xDC) != 0 || self.chance(0x35A) {
                return self.punish();
            }
            if wait > 0 {
                return 0;
            }
            let f = if self.s.w(0x32C) & 1 != 0 { Filter::F1ca740 } else { Filter::F1ca680 };
            return self.restore(f);
        }
        if wait > 0 {
            if self.s.w(0x18) >= 3 {
                return 0;
            }
            if self.r.rand() & 0xFFF < 4 && self.s.w(0x320) & 1 == 0 {
                let n = self.restore(Filter::F1cb050);
                if n > 0 {
                    return n;
                }
            }
            return 0;
        }
        if self.s.w(0x5C) >= 0 {
            let n = self.restore(Filter::F1caa40);
            self.s.set(0x5C, -1);
            return n;
        }
        if self.s.w(0xE4) != 0 || self.chance(0x350) {
            let n = self.throws();
            if n != 0 {
                return n;
            }
        }
        if self.own_input() {
            return -1;
        }
        if self.s.w(0x18) < 3 && self.r.rand() & 0x3F < 0xA && !self.me.counter && self.s.w(0x320) & 1 == 0 {
            return self.restore(Filter::F1cb050);
        }
        if self.r.rand() & 0x3F < 0x20 {
            let f = if self.r.rand() & 1 != 0 { Filter::F1cac80 } else { Filter::F1caa78 };
            return self.restore(f);
        }
        if self.s.w(0x5C) < 0 && self.s.w(0x60) < 0 && self.s.w(0x320) & 1 == 0 && !self.me.counter && self.r.chance(0x198) {
            let n = self.restore(Filter::F1cb050);
            if n > 0 && self.s.w(0x3C4) != 0 {
                self.s.set(0x8C, -1);
                self.s.set(0x5C, 0x12);
                return n;
            }
        }
        let n = if self.chance(0x352) {
            self.restore(Filter::F1ca918)
        } else if self.chance(0x354) {
            self.restore(Filter::F1ca838)
        } else if self.s.w(0x32C) & 1 != 0 && !self.chance(0x380) {
            self.restore(Filter::F1ca740)
        } else if self.r.rand() & 0x3F < 0xA {
            self.restore(Filter::F1cabb8)
        } else {
            let mut n = None;
            if !self.me.counter && self.s.w(0x60) < 0 && self.r.below(0x1000) < 0x200 {
                let k = self.restore(Filter::F1cb168);
                if k > 0 {
                    self.s.set(0x60, 4);
                    let (a, b, c) = (self.r.below(4), self.r.below(4), self.r.below(4));
                    self.s.set(0x60, a + 1 + b + c);
                    n = Some(k);
                }
            }
            match n {
                Some(k) => k,
                None => {
                    let f = if self.r.below(0x1000) < 0xA { Filter::F1cb110 } else { Filter::F1ca680 };
                    self.restore(f)
                }
            }
        };
        n + self.restore(Filter::F1cac80)
    }

    /// My character's own input by chance (0x1CDDD4..: +0x58 off, not attacking or crouching, facing the opponent
    /// within class 2, not open; the list's first whose difficulty's chance passes, if its motion is reachable now).
    fn own_input(&mut self) -> bool {
        let chr = self.ml.character as i16;
        let own = &self.d.own;
        let list: Vec<usize> = (0..own.len()).filter(|&k| own[k].0 == chr).collect();
        let Some(&first) = list.first() else { return false };
        if self.s.w(0x58) >= 0
            || self.s.w(0x74) != 0
            || self.s.w(0x320) & 1 != 0
            || self.rec(self.my_move()).u16(0x14) == own[first].2
            || self.me.off_size() >= 0x2001
            || self.me.counter
            || self.s.w(0x18) >= 3
            || self.s.w(0x294) != 0
        {
            return false;
        }
        let d = self.s.w(0x3C4).clamp(0, 4) as usize;
        for &k in &list {
            let r = self.r.rand() & 0xFFF;
            if i32::from(self.d.own[k].1.get(d).copied().unwrap_or(-1)) < r {
                continue;
            }
            if !self.can_reach(self.d.own[k].2) {
                return false;
            }
            self.play(OWN | k as i32);
            self.s.set(0x144, 1);
            let r = self.r.rand() & 0xF;
            self.s.set(0x58, r + 0x1C);
            return true;
        }
        false
    }

    /// Pick 0x12 (0x1CE288): attack: hold while +0x6C / +0x5C, then (by class: 1 / 12 at class 3, 1 / 8 at 2..) the
    /// attack's choice (0x1CD6A0) and a live candidate (0x1CBB70); +0x124 / +0x144 its follow-ups, +0x88 the last.
    fn b1ce288(&mut self) -> bool {
        // (out of TEKKEN FORCE +0x2E4, the frames since the round's start (0x19A2C8, 0x1B0900), is past 90 before
        // control)
        if self.held() || ((self.s.w(0x430) - 3) as u32) < 2 && self.s.w(0x18) > 0 {
            return false;
        }
        let hold = i32::from(self.s.hu(8) & 0xF000);
        let t = self.s.w(0x6C);
        if t > 0 {
            self.s.set(0x6C, t - 1);
            self.s.seth(6, hold);
            return true;
        }
        if self.s.w(0x5C) >= 5 {
            self.s.seth(6, hold);
            return true;
        }
        let c = self.s.w(0x18);
        if c >= 4 || self.s.w(0x2BC) != 0 || self.s.w(0x250) >= self.s.w(0x254) {
            return false;
        }
        if c >= 3 && self.r.below(12) != 0 {
            return false;
        }
        if self.s.w(0x18) >= 2 && self.r.below(8) == 0 {
            return false;
        }
        if self.s.w(0x48) != 0 && (self.s.w(0x94) > 0 || self.s.w(0x29C) != 0 && self.s.w(0x1C) < 4) {
            self.s.seth(6, 0x8000);
            return true;
        }
        if self.s.w(0x48) == 0 || self.s.w(0x32C) & 4 == 0 || self.r.below(0x1000) >= 0x100 {
            let w = self.s.w(0x8C);
            if self.attack(w) < 0 {
                for (o, v) in [(0x64, -1), (0x54, 0x28), (0x48, 0), (0x44, 0)] {
                    self.s.set(o, v);
                }
                return true;
            }
            let i = self.any_late();
            if i < 0 {
                return false;
            }
            for (o, v) in [(0x54, 0x28), (0x64, -1), (0x48, 0), (0x44, 0)] {
                self.s.set(o, v);
            }
            let p = self.cand[i as usize].mv;
            let m = self.rec(p);
            if m.u32(0x28) & 0x7FF_FFFF & 0x10_0000 != 0 {
                self.s.set(0x124, 1);
            } else {
                let mut on = self.s.w(0x320) & 0x8_0000 != 0 && self.r.rand() & 0x3F < 0x20;
                if !on && m.u32(4) & 0x8_0000 != 0 {
                    on = self.r.rand() & 0x3F < 0x30;
                }
                if on {
                    self.s.set(0x144, 1);
                }
            }
            let l = self.s.w(0x84);
            let posture = if l != 0 { self.rec(l).u16(4) } else { 0 };
            if posture == 0x2821 || posture == 0x3029 {
                self.s.set(0x6C, 0xC);
            }
            if m.u8(0x30) != 0 || m.u32(4) & 0x8_0000 != 0 {
                self.s.set(0x88, p);
            }
            return true;
        }
        false
    }
}

impl Fighter {
    /// +0x267: my attack about to be active (with +0x261 the opponent's quick-attack check 0x1CD8CC).
    fn b267(&self) -> bool {
        self.landing
    }
}

/// [`Data::chr`]'s step inputs' tag for [`Run::play`].
const CHR: i32 = 0x0020_0000;

/// The opponent's throws that 0x1D16E8 treats apart (its switch at 0x1D1AB0).
fn grab_motion(m: u16) -> bool {
    matches!(m, 0x135 | 0x14D..=0x14E | 0x37E | 0xD53..=0xD54 | 0xFD4 | 0x194C..=0x194D | 0x1C46 | 0x2549..=0x254A
        | 0x28E3 | 0x315B..=0x315C | 0x3899 | 0x3D55..=0x3D56 | 0x3FE4 | 0x493E..=0x493F | 0x4BC2 | 0x555C..=0x555D
        | 0x5839 | 0x613E..=0x613F | 0x6394 | 0x6D58 | 0x6DA9..=0x6DAA | 0x6FFA | 0x7933..=0x7934 | 0x7B3B
        | 0x8537..=0x8538 | 0x871F | 0x916F..=0x9170 | 0x9382 | 0x9D64..=0x9D65 | 0x9FB7 | 0xA91C | 0xA93E..=0xA93F
        | 0xAB36 | 0xB53F..=0xB540 | 0xB78A | 0xC1BF..=0xC1C0 | 0xC3A3 | 0xCD5A..=0xCD5B | 0xCF22..=0xCF23)
}

impl Run<'_> {
    /// The opponent attacks or recovers (0x1D1128: its hit level other than none and 0x607, or +0x2A0).
    fn pressed(&self) -> bool {
        let lv = self.s.w(0x328) & 0xFFFF;
        lv != 0 && lv != 0x607 || self.s.w(0x2A0) > 0
    }

    /// The situation against the opponent's attack (0x1D16E8): 0 none, 1 counter / throw it, 2 guard, 4 footsies
    /// (+0xF0), 5 sidestep, 6 / 7 / 8 / 9 a character's own counter, 10 a low-crush.
    fn situation(&mut self) -> i32 {
        let o = self.rec(self.its_move());
        let op_f = i32::from(self.op.frame as i16);
        if self.held() {
            return 0;
        }
        if (self.s.w(0x2B0) >= 0 || self.s.w(0xC0) != 0) && !motion_1c5750(o.u16(0x14)) && !(self.force.is_some() && motion_1c57f8(o.u16(0x14))) {
            return 0;
        }
        if self.s.w(0x94) == 0 && self.s.w(0x74) == 0 {
            return 2;
        }
        if self.s.w(0xF0) == 0 && (self.s.w(0x29C) == 0 || self.s.w(0x1C) >= 4) {
            return 0;
        }
        if o.u8(0x30) != 0 && i32::from(o.u8(0x31)) < op_f || self.op.side == 2 {
            self.s.set(0xF0, 2);
        }
        if self.s.w(0xF0) == 0 {
            let lv = self.s.w(0x330);
            if (lv == 0x607 || lv == 0x706 || self.s.w(0x32C) & 0x20_0000 != 0 || o.u16(0x14) == 0x6DB9) && self.chance(0x374) {
                self.s.set(0xF0, 1);
            }
        }
        if self.s.w(0xC8) < 0 {
            let f0 = self.s.w(0xF0);
            if f0 != 2 && f0 != 0 {
                return 4;
            }
        }
        let chr = usize::from(self.ml.character).min(23);
        let t = self.s.w(0x298);
        let calm = self.s.w(0x324) == 0 && !self.me.counter;
        let flag = self.d.chr.get(chr).is_some_and(|c| c.0 != 0);
        let inputs = self.d.chr.get(chr).map_or((false, false), |c| (c.1.is_some(), c.2.is_some()));
        if ((t - 8) as u32) < 2 && calm && flag && !self.op.counter && self.threat(0) && self.chance(0x394) {
            return 6;
        }
        if chr == 9 && (0x16..0x1B).contains(&t) && calm && self.threat(0) && self.chance(0x394) {
            return 7;
        }
        if ((t - 4) as u32) < 7 && calm && !self.op.counter && self.threat(0) && self.chance(0x394) {
            let lv = self.s.w(0x330);
            if matches!(lv, 0x412 | 0x217 | 0x607 | 0x706) && inputs.0 {
                return 8;
            }
            if lv == 0x10F && inputs.1 {
                return 9;
            }
        }
        if self.s.w(0x328) & 0x40_0000 != 0 {
            if grab_motion(o.u16(0x14)) && self.chance(0x374) {
                return 1;
            }
            if self.s.w(0x298) < 0x1E && self.chance(0x398) {
                self.s.set(0xE8, 2);
                return 2;
            }
        }
        if self.pressed() {
            if self.s.w(0x90) != 0 || self.s.w(0x74) != 0 {
                return 0;
            }
            if self.s.w(0xE8) != 0 {
                return 2;
            }
            let guard = self.chance(0x356) || self.repeats() >= i32::from(self.s.h(0x3A8)) && self.chance(0x3AA) || self.s.w(0x2A0) >= 0x1F && self.chance(0x358);
            if guard {
                self.s.set(0xE8, 5);
                return 2;
            }
            // (TEKKEN FORCE, 0x1D1F24: the opponent's move of +0x28 bit 0x800000 guarded by chance, 1 / (17 - difficulty)
            // in its motions 0x1C5780, else 1 / (6 - difficulty) or 1 / 4; never at the lowest)
            if let Some(g) = self.force.filter(|_| o.u32(0x28) & 0x80_0000 != 0) {
                let d = g.difficulty;
                let r = self.r.rand() as u32;
                let hit = if motion_1c5780(o.u16(0x14)) {
                    r.is_multiple_of(17 - d.min(4))
                } else if 6 - d.min(4) < 4 {
                    r & 3 == 0
                } else {
                    r.is_multiple_of(6 - d.min(4))
                };
                if hit && d != 0 {
                    return 2;
                }
            }
        }
        if self.s.w(0x94) >= 9 && self.r.rand() & 0x1F == 0 {
            return 1;
        }
        if self.s.w(0x288) != 0 && self.r.rand() & 0xF == 0 {
            return 1;
        }
        let seen = self.repeats();
        let r = self.r.rand();
        if (r % 2) + 5 - self.s.w(0x3C4) < seen {
            return 1;
        }
        let low = |r: &mut Self| if r.s.w(0x330) != 0x412 || r.r.rand() & 0x3F != 0 { 1 } else { 10 };
        if self.its_move() == self.s.w(0x27C) && self.s.w(0xC0) == 0 && self.chance(0x35C) {
            return 1;
        }
        if self.s.w(0xC0) == 0 && self.chance(0x35A) {
            return low(self);
        }
        if self.s.w(0x2A0) >= 0x1F && self.chance(0x35C) {
            return low(self);
        }
        let ok = ((t - 9) as u32) < 3 && self.me.off_size() < 0x4000 && self.s.w(0x320) & 0x40_0000 == 0;
        if ok && self.s.w(0x1C) == 2 && self.s.w(0x320) & 1 == 0 && !self.me.counter && self.s.w(0x74) == 0 && self.s.w(0x330) == 0x412 && self.chance(0x35E) {
            return 5;
        }
        0
    }

    /// Pick 0xC (0x1D2290): the opponent's attack coming at my class: punish first (+0x360, filter 0x1CAE30, 2..29
    /// frames off), else the defence (0x1CB348) or the guard; a sidestep on chance +0x35E.
    fn b1d2290(&mut self) -> bool {
        let o = self.rec(self.its_move()).u16(0x14);
        if self.held() || !(self.s.w(0x29C) != 0 && self.s.w(0x2B0) >= 0 && self.s.w(0x1C) < 4) && !motion_1c5750(o) {
            return false;
        }
        if self.force.is_some() && motion_1c57f8(o) {
            return false;
        }
        if self.s.w(0xDC) != 0 || self.chance(0x360) {
            let t = self.s.w(0x298);
            if (2..0x1E).contains(&t) && self.restore(Filter::F1cae30) > 0 && self.any() >= 0 {
                return true;
            }
        }
        let mut defend = motion_1c5410(self.rec(self.my_move()).u16(0x14));
        if self.s.w(0x74) == 0 && self.pressed() && (self.s.w(0xE8) != 0 || self.chance(0x364)) && self.op.off_size() < 0x5000 {
            defend = true;
        }
        if defend {
            let n = self.defend();
            if n > 0 && self.any() >= 0 {
                return true;
            }
            if n != 0 && self.s.w(0x3C4) < 3 {
                return true;
            }
            let g = self.guard();
            self.s.seth(6, g);
            return true;
        }
        if self.chance(0x35E) {
            let ok = ((self.s.w(0x298) - 9) as u32) < 3 && self.me.off_size() < 0x4000 && self.s.w(0x320) & 0x40_0000 == 0;
            if ok && self.s.w(0x1C) >= 2 {
                self.sidestep(-1);
                self.s.add(0x8C, -10);
                return true;
            }
        }
        false
    }

    /// Pick 0xD (0x1D2518): by the situation (0x1D16E8): counters, the guard, footsies (+0xF0 states 3..8), a
    /// sidestep, the characters' own inputs; then a live candidate.
    fn b1d2518(&mut self) -> bool {
        let mut n = 0;
        let mut acted = false;
        let k = self.situation();
        match k {
            10 => {
                n = self.restore(Filter::F1cb050);
                if n > 0 {
                    acted = true;
                    self.s.set(0x8C, -1);
                    self.s.set(0xD8, 1);
                }
            }
            1 => {
                n = if self.s.w(0x29C) == 0 {
                    self.restore(Filter::F1ca838)
                } else if matches!(self.s.w(0x330), 0x607 | 0x706) || self.s.w(0x32C) & 0x20_0001 != 0 {
                    self.restore(Filter::F1caf00)
                } else {
                    self.restore(Filter::F1cae30)
                };
                if self.s.w(0x330) == 0x412 {
                    n += self.restore(Filter::F1cafc0);
                }
                acted = n > 0;
            }
            2 => {
                n = self.defend();
                if n == 0 {
                    let g = self.guard();
                    self.s.seth(6, g);
                    return true;
                }
                if n == -1 {
                    return true;
                }
                acted = true;
            }
            4 => return self.footsies(),
            5 => {
                self.sidestep(-1);
                self.s.add(0x8C, -10);
                return true;
            }
            6 | 7 => {
                n = self.restore(Filter::Never);
                acted = n > 0;
            }
            8 | 9 => {
                let chr = i32::from(self.ml.character).min(23);
                self.play(CHR | chr << 1 | (k - 8));
                return true;
            }
            _ => {}
        }
        if !acted {
            return false;
        }
        if n > 0 && self.any() >= 0 {
            for (o, v) in [(0x64, -1), (0x54, 0x28), (0x48, 0), (0x44, 0)] {
                self.s.set(o, v);
            }
        }
        true
    }
}

impl Run<'_> {
    /// Footsies (0x1D2650: the state +0xF0 against a throw or an unblockable coming; Yoshimitsu (4) 350 mm nearer):
    /// 3 wait out or meet it, 4 back off, 5 step aside, 6 back off or jump in, 8 my character's own (by +0x30CD50).
    fn footsies(&mut self) -> bool {
        if self.s.w(0x2BC) != 0 {
            return false;
        }
        let mut d = self.dist();
        if self.s.w(0xF0) == 1 {
            if self.rec(self.its_move()).u16(0x14) == 0x6DB9 {
                self.s.set(0xF0, 5);
            } else if self.s.w(0x18) < 3 && !self.chance(0x380) {
                self.s.set(0xF0, 3);
            } else {
                let k = self.r.below(7).clamp(0, 6) as usize;
                self.s.set(0xF0, [5, 3, 5, 4, 3, 4, 3][k]);
            }
        }
        if self.ol.character == 4 {
            d -= 0x15E;
        }
        let state = self.s.w(0xF0);
        let far = d >= 0xB87;
        if !(1..=2).contains(&state) && far {
            self.s.seth(6, 0);
            self.s.set(0xF0, 0);
            return true;
        }
        let reset = |r: &mut Self| {
            for (o, v) in [(0x54, 0x28), (0x48, 0), (0x44, 0), (0x64, -1)] {
                r.s.set(o, v);
            }
        };
        let t = self.s.w(0x298);
        let op_off = self.op.off_size();
        match state {
            3 => {
                reset(self);
                let o = self.rec(self.its_move());
                if o.u8(0x30) != 0 && i32::from(o.u8(0x31)) < i32::from(self.op.frame as i16) {
                    return false;
                }
                if t >= 0x1D {
                    if self.s.w(0x18) >= 3 {
                        let p = self.step_away();
                        self.s.seth(6, p);
                        let r = self.r.rand() & 0xF;
                        self.s.set(0x8C, r);
                        return true;
                    }
                    return self.restore(Filter::F1ca740) <= 0;
                }
                if t >= 9 {
                    if far {
                        self.s.seth(6, 0);
                        return true;
                    }
                    if self.s.w(0x18) < 3 {
                        if self.restore(Filter::F1ca740) <= 0 {
                            return true;
                        }
                        self.s.set(0x8C, -1);
                        return false;
                    }
                    if op_off >= 0x4000 {
                        return false;
                    }
                    self.s.seth(6, 0x8000);
                    self.s.set(0xF0, 4);
                    return true;
                }
                let p = if far || op_off >= 0x4000 { 0 } else { 0x8000 };
                self.s.seth(6, p);
                true
            }
            4 => {
                reset(self);
                if op_off >= 0x4001 && self.s.w(0x1C) >= 2 {
                    self.s.seth(6, 0x2000);
                    return true;
                }
                if far {
                    self.s.seth(6, 0);
                    return true;
                }
                if t >= 9 && self.s.w(0x18) < 2 {
                    if self.restore(Filter::F1ca740) <= 0 {
                        return true;
                    }
                    self.s.set(0x8C, -1);
                    return false;
                }
                self.play(DASHES | 2);
                true
            }
            5 => {
                if self.s.w(0x320) & 0x40_0000 != 0 || self.r.rand() & 7 != 0 || t < 7 {
                    self.s.seth(6, 0x2000);
                    return false;
                }
                if op_off >= 0x4000 {
                    self.s.set(0xF0, 3);
                }
                self.sidestep(-1);
                true
            }
            6 => {
                reset(self);
                if far {
                    self.s.seth(6, 0);
                } else if t >= 0x1D {
                    self.s.seth(6, if self.s.w(0x1C) > 0 { 0x8000 } else { 0 });
                } else if self.s.w(0x1C) >= 2 || t < 8 {
                    self.play(DASHES | 2);
                } else {
                    self.s.set(0x64, 0x14);
                    self.s.seth(6, 0x3000);
                }
                true
            }
            8 => {
                let chr = usize::from(self.ml.character).min(23);
                if !self.d.chr.get(chr).is_some_and(|c| c.0 != 0) {
                    self.s.set(0xF0, 1);
                    return false;
                }
                reset(self);
                if far {
                    self.s.seth(6, 0);
                    return true;
                }
                if t >= 0x1D {
                    self.s.seth(6, if self.s.w(0x1C) > 0 { 0x8000 } else { 0 });
                    return true;
                }
                let f = if self.s.w(0x1C) >= 3 || t >= 8 { Filter::BackDash } else { Filter::Never };
                self.restore(f);
                self.any();
                true
            }
            _ => false,
        }
    }

    /// Walk away by the side flag's parity (0x1D2DD8: forward 0x2000 or nothing), the timers reset.
    fn step_away(&mut self) -> i32 {
        for (o, v) in [(0x64, -1), (0x54, 0x28), (0x48, 0), (0x44, 0)] {
            self.s.set(o, v);
        }
        if i32::from(self.s.hu(4) & 1) != self.s.w(0) {
            0x2000
        } else {
            0
        }
    }
}

impl Run<'_> {
    /// The entries of a kept list (+0x12C / +0x14C / +0x220, `n` of them) open now through their gate and
    /// requirements.
    fn open_of(&mut self, at: usize, n: i32) -> Vec<i32> {
        let f = i32::from(self.me.frame as i16);
        let mut out = Vec::new();
        for k in 0..n.clamp(0, 48) as usize {
            let tag = self.s.w(at + 4 * k);
            let e = self.ent(tag);
            if !(i32::from(e.u8(0x10))..=i32::from(e.u8(0x11))).contains(&f) {
                continue;
            }
            if self.gate(e) && self.passes(e) {
                out.push(tag);
            }
        }
        out
    }

    /// One of them at random: its move.
    fn one_of(&mut self, list: &[i32]) -> (i32, i32) {
        let k = self.r.below(list.len() as i32).clamp(0, list.len() as i32 - 1) as usize;
        let tag = list[k];
        (tag, self.to(self.ent(tag)))
    }

    /// Input entry `tag` to move `m` and commit to it.
    fn enter(&mut self, tag: i32, m: i32) {
        let e = self.ent(tag);
        self.input(e.cmd(), e.u16(2), m);
        self.commit(m);
    }

    /// Hold back rather than input `m` (0x1CE620): not by chance +0x380 / 31 in 32, close with the crouch timer +0x7C
    /// on, far, the opponent crouching (+0x32C 4) against a move not low (its +4 low half 0x10F / 0x51F), or my back
    /// turned a lot (+0x82 0x3801).
    fn hold_back(&mut self, m: i32) -> bool {
        if self.chance(0x380) || self.r.rand() & 0x1F == 0 {
            return false;
        }
        let c = self.s.w(0x18);
        if c < 2 && self.s.w(0x7C) >= 0 || c >= 4 {
            return true;
        }
        let r = self.rec(m);
        if self.s.w(0x32C) & 4 != 0 && !self.op.counter && r.u32(8) & 0x1_0000 == 0 && !matches!(r.u16(4), 0x10F | 0x51F) {
            return true;
        }
        self.me.off_size() >= 0x3801
    }

    /// Pick 0xE (0x1CE708): a move's follow-ups (+0x12C, from 0x1CBDE8) while +0x124: by chance +0x36A, up to +0x368
    /// of them, when sooner than the opponent's attack.
    fn b1ce708(&mut self) -> bool {
        if self.s.w(0x124) <= 0 || self.held() {
            return false;
        }
        let list = self.open_of(0x12C, self.s.w(0x128));
        let stop = |r: &mut Self| {
            r.s.set(0x124, 0);
            r.s.set(0x13C, 1);
            r.s.set(0x128, 0);
            false
        };
        if list.is_empty() || self.me.off_size() >= 0x2000 {
            return stop(self);
        }
        if !self.chance(0x36A) {
            let p = self.s.hu(8) & 0xF000;
            self.s.seth(6, i32::from(p));
            return true;
        }
        let (tag, m) = self.one_of(&list);
        let first = i32::from(self.rec(m).u8(0x30));
        if first != 0 {
            self.s.add(0x124, 1);
            if i32::from(self.s.h(0x368)) < self.s.w(0x124) || self.s.w(0x298) < first {
                return stop(self);
            }
        }
        self.enter(tag, m);
        true
    }

    /// Pick 0xF (0x1CF008): throw / grab follow-ups (+0x14C from 0x1CBF20) while +0x144: up to +0x36C attacks, held
    /// back by 0x1CE620; the list kept for a recovering move or by chance +0x36E.
    fn b1cf008(&mut self) -> bool {
        if self.s.w(0x144) <= 0 || self.held() {
            return false;
        }
        let list = self.open_of(0x14C, self.s.w(0x148));
        if list.is_empty() || self.me.off_size() >= 0x2000 {
            self.s.set(0x148, 0);
            self.s.set(0x144, 0);
            return false;
        }
        let (tag, m) = self.one_of(&list);
        let r = self.rec(m);
        if r.u32(8) & 0x20_0000 != 0 {
            self.s.add(0x144, 1);
        }
        let first = i32::from(r.u8(0x30));
        if first != 0 && (self.s.w(0x298) < first || i32::from(self.s.h(0x36C)) < self.s.w(0x144) || self.s.w(0x250) >= self.s.w(0x254) || self.hold_back(m)) {
            let p = self.s.hu(8) & 0xF000;
            self.s.set(0x144, 0);
            self.s.set(0x148, 0);
            self.s.seth(6, i32::from(p));
            return true;
        }
        if r.u32(4) & 0x8_0000 == 0 && !self.chance(0x36E) {
            self.s.set(0x148, 0);
            self.s.set(0x144, 0);
        }
        self.enter(tag, m);
        true
    }

    /// Pick 0x10 (0x1CF950): a move's late entries (+0x220 from 0x1CC120) while +0x218 isn't off: by chance +0x372,
    /// up to +0x370 attacks, held back by 0x1CE620.
    fn b1cf950(&mut self) -> bool {
        if self.s.w(0x218) < 0 || self.held() {
            return false;
        }
        let list = self.open_of(0x220, self.s.w(0x21C));
        let stop = |r: &mut Self| {
            r.s.set(0x21C, 0);
            r.s.set(0x218, 0);
            false
        };
        if list.is_empty() || self.me.off_size() >= 0x2000 {
            return stop(self);
        }
        if !self.chance(0x372) {
            let p = self.s.hu(8) & 0xF000;
            self.s.seth(6, i32::from(p));
            return true;
        }
        let (tag, m) = self.one_of(&list);
        let first = i32::from(self.rec(m).u8(0x30));
        if first != 0 && (self.s.w(0x218) >= i32::from(self.s.h(0x370)) || self.s.w(0x250) >= self.s.w(0x254) || self.s.w(0x298) < first || self.hold_back(m)) {
            return stop(self);
        }
        self.enter(tag, m);
        true
    }
}

impl Run<'_> {
    /// Pick 0x15 (0x1D3050): a deferred input (+0x258 from 0x1CBB70): at its frame (+0x264), while open, facing,
    /// and sooner than the opponent's attack.
    fn b1d3050(&mut self) -> bool {
        if self.s.w(0x258) <= 0 {
            return false;
        }
        let tag = self.s.w(0x25C);
        let e = self.ent(tag);
        let f = i32::from(self.me.frame as i16);
        let open = (i32::from(e.u8(0x10))..=i32::from(e.u8(0x11))).contains(&f) && self.gate(e) && self.passes(e);
        let first = i32::from(self.rec(self.to(e)).u8(0x30));
        if !open || self.me.off_size() >= 0x2000 || first != 0 && self.s.w(0x298) < first {
            self.s.set(0x258, 0);
            return false;
        }
        if f < self.s.w(0x264) {
            return true;
        }
        let m = self.s.w(0x260);
        self.input(e.cmd(), e.u16(2), m);
        self.commit(m);
        self.s.set(0x258, 0);
        true
    }

    /// How to move (0x1D0668): by my class +0x18 (or the opponent's +0x1C with a long wait +0x8C), a 4096th draw:
    /// 0 nothing, 1 dash, 2 walk in, 3 back, 4 dash and walk, 5 walk in, 6 back dash, 8 sidestep / attack, 9 turn, 10
    /// crouch moves; 3 and 6 checked by +0x386 / +0x380.
    fn movement(&mut self) -> i32 {
        let a = self.r.below(0x1000);
        let mut k;
        if 0x23 < self.s.w(0x8C) {
            k = match self.s.w(0x1C) {
                0 | 1 => {
                    if a < 0x199 {
                        6
                    } else if 0x332 < a {
                        0
                    } else {
                        3
                    }
                }
                2 => {
                    if a < 0x28 {
                        2
                    } else if 0x16F < a {
                        0
                    } else {
                        3
                    }
                }
                3 => {
                    if a < 0x1EB {
                        2
                    } else if a < 0x214 {
                        5
                    } else if a < 0x218 {
                        3
                    } else if a < 0x22D {
                        1
                    } else if a < 0x241 {
                        (self.s.w(0x320) << 2) & 8
                    } else {
                        0
                    }
                }
                4 => {
                    if a < 0x80 {
                        2
                    } else if a < 0x90 {
                        5
                    } else if a < 0xC0 {
                        8
                    } else {
                        (a < 0x3C0) as i32
                    }
                }
                5 => {
                    if self.s.w(0x30) >= 0x2D1 || self.s.w(0x294) != 0 || a < 0x51 {
                        4
                    } else if a < 0xCC {
                        2
                    } else if a < 0x400 {
                        1
                    } else if 0x5EA < a {
                        0
                    } else {
                        5
                    }
                }
                _ => 0,
            };
            if (k == 3 || k == 6) && !self.chance(0x386) {
                k = 0;
            }
        } else {
            k = match self.s.w(0x18) {
                0 | 1 => {
                    if 0x13 < a {
                        0
                    } else {
                        3
                    }
                }
                2 => {
                    if a < 0x7A {
                        5
                    } else if a < 0x1EB {
                        1
                    } else if a < 0x214 {
                        3
                    } else {
                        ((a < (i32::from(self.s.h(0x35E)) << 12) / 1000) as i32) << 3
                    }
                }
                3 => {
                    if a < 0x666 {
                        2
                    } else {
                        (a < 0xB33) as i32
                    }
                }
                4 => {
                    if a < 0xCC {
                        2
                    } else if 0x598 < a {
                        1
                    } else {
                        4
                    }
                }
                5 => {
                    if self.s.w(0x30) >= 0x2D1 || self.s.w(0x294) != 0 || a < 0x11E {
                        4
                    } else {
                        1
                    }
                }
                _ => 0,
            };
        }
        if (k == 3 || k == 6) && (self.s.w(0x32C) & 0x8_0000 != 0 || self.s.w(0x330) != 0) && self.chance(0x380) {
            k = 0;
        }
        k
    }

    /// Step in / out and walk (0x1D0E04: 0x1D2F40, then 230..249 frames of walk mode 3).
    fn step_walk(&mut self) -> bool {
        self.step_pad(-1);
        let n = self.r.below(0x14) + 0xE6;
        self.walk(n, 3);
        true
    }

    /// A live candidate (0x1D0FA0: acted when one was input).
    fn any_ok(&mut self) -> bool {
        self.any() >= 0
    }

    /// Pick 0x13 (0x1D0978): moving: while a walk runs (+0x44, mode +0x48: 2 in, 3 step) keep it up (back off a
    /// threat by chance +0x380; at a wall step aside), else by [`Self::movement`].
    fn b1d0978(&mut self) -> bool {
        if self.s.w(0xC4) >= 0 {
            return false;
        }
        let reset = |r: &mut Self| {
            for (o, v) in [(0x64, -1), (0x54, 0x28), (0x48, 0), (0x44, 0)] {
                r.s.set(o, v);
            }
        };
        let hold = |r: &mut Self| {
            let p = r.s.hu(8) & 0xF000;
            r.s.seth(6, i32::from(p));
            true
        };
        let mut fresh = true;
        if self.s.w(0x44) >= 0 {
            let stop = self.s.w(0x18) <= 0 || !self.chance(0x380) && self.threat(1);
            if stop {
                reset(self);
            } else {
                fresh = false;
            }
        } else if self.s.w(0x74) != 0 || self.s.w(0x68) >= 0 || self.s.w(0x64) >= 0 || self.s.w(0x60) >= 0 {
            return false;
        }
        if !fresh {
            match self.s.w(0x48) {
                2 => {
                    if self.s.w(0x3CC) != 0 {
                        return self.step_walk();
                    }
                    if self.s.w(0x1C) < 3 && self.r.rand() & 0xFFF < 0x20 {
                        self.s.seth(6, 0x8000);
                        reset(self);
                        return true;
                    }
                    self.s.seth(6, 0x2000);
                    return true;
                }
                3 => {
                    if self.s.h(0x418) == 0 && self.r.rand() & 0xFFF < 0x20 {
                        reset(self);
                        self.s.seth(6, 0);
                        return true;
                    }
                    if self.s.w(0x44) >= 0x1E {
                        return hold(self);
                    }
                    if self.s.w(0x414) == 0 || self.restore(Filter::F1caa78) <= 0 || self.any() < 0 {
                        return self.step_walk();
                    }
                    self.away(0);
                    return true;
                }
                _ => {
                    if 0x23 < self.s.w(0x8C) || self.s.w(0x1C) != 2 || self.r.rand() & 0xF != 0 {
                        return hold(self);
                    }
                    if self.restore(Filter::Dash) <= 0 || self.any() < 0 {
                        return hold(self);
                    }
                    self.away(0);
                    return true;
                }
            }
        }
        if self.s.w(0x54) >= 0 || self.s.w(0x64) >= 0 {
            return false;
        }
        let forward = |r: &mut Self| {
            let p = if r.s.w(0x4C) > 0 { 0x6000 } else { 0x2000 };
            r.s.seth(6, p);
            true
        };
        let back = |r: &mut Self| {
            let n = r.r.below(5) + 0x14;
            r.away(n);
            let p = if r.s.w(0x4C) > 0 { 0xC000 } else { 0x8000 };
            r.s.seth(6, p);
            true
        };
        let walk_in = |r: &mut Self| {
            let n = match r.s.w(0x18) {
                c if c < 0 => r.r.below(0xF) + 0xF,
                0..=2 => r.r.below(8) + 4,
                3 => r.r.below(0xA) + 0xA,
                _ => r.r.below(0xF) + 0xF,
            };
            r.away(n);
            forward(r)
        };
        let k = self.movement();
        match k {
            1 => {
                let n = self.restore(Filter::Dash);
                if self.s.w(0x3CC) != 0 {
                    return self.step_walk();
                }
                if n > 0 {
                    self.away(0);
                    return self.any_ok();
                }
                walk_in(self)
            }
            2 => {
                if self.s.w(0x3CC) != 0 {
                    return self.step_walk();
                }
                walk_in(self)
            }
            3 => back(self),
            4 | 5 => {
                if k == 4 {
                    let n = self.restore(Filter::Dash);
                    if self.s.w(0x3CC) != 0 {
                        return self.step_walk();
                    }
                    if n > 0 {
                        self.walk(0xFA, 2);
                        return self.any_ok();
                    }
                }
                if self.s.w(0x3CC) != 0 {
                    return self.step_walk();
                }
                let n = self.r.below(0x14) + 0x28;
                self.away(n);
                forward(self)
            }
            6 => {
                if self.restore(Filter::BackDash) > 0 {
                    self.s.set(0x54, 0x3C);
                    return self.any_ok();
                }
                back(self)
            }
            8 => {
                if self.s.w(0x1C) < 3 && self.s.w(0x298) < 0xB {
                    return self.any_ok();
                }
                self.sidestep(-1);
                true
            }
            9 => {
                if self.restore(Filter::F1cb0e8) <= 0 {
                    return false;
                }
                let n = self.r.below(5) + 0x14;
                self.away(n);
                self.any_ok()
            }
            10 => {
                if self.restore(Filter::F1cb110) > 0 {
                    return self.any_ok();
                }
                false
            }
            _ => false,
        }
    }
}

impl Run<'_> {
    /// The walls around me (0x1B9B10): from my hips, 8 directions from my body's turn (+0x20) 45 degrees apart
    /// clockwise, at 1500 and 4000 mm (+0x3CC.., +0x3EC..: 1 where a wall quad crosses the way at the height 100,
    /// 0x1B9960).
    /// shortcut: every quad of the rules' walls is tested (the PS2 picks the stage's objects round me by 0x1952B0, by
    /// their types 0x30C580) and +0x414 (an object's +0x6C ahead) stays 0; upgrade with the stage's objects
    fn walls(&mut self) {
        if let Some(w) = self.sensed {
            for (k, o) in (0x3CC..0x40C).step_by(4).chain([0x414]).enumerate() {
                self.s.set(o, w.get(k).copied().unwrap_or(0));
            }
            return;
        }
        let turn = f32::from(self.me.yaw) * std::f32::consts::TAU / 65536.0;
        for (k, hit) in walls_around(&self.me.walls, self.me.hips, turn).into_iter().enumerate() {
            self.s.set(0x3CC + 4 * k, hit as i32);
        }
        self.s.set(0x414, 0);
    }
}

/// The walls 0x1B9B10 senses round hips `h` facing `turn` (radians: +0x20): 8 directions 45 degrees apart clockwise
/// at 1500 mm, then at 4000 mm.
pub fn walls_around(walls: &[super::Wall], h: [f32; 3], turn: f32) -> [bool; 16] {
    std::array::from_fn(|k| {
        let far = if k < 8 { 1500.0f32 } else { 4000.0 };
        let (sn, cs) = (turn - (k % 8) as f32 * std::f32::consts::FRAC_PI_4).dsin_cos();
        let to = [h[0] + far * sn, 100.0, h[2] + far * cs];
        walls.iter().any(|w| crosses(w, [h[0], 100.0, h[2]], to))
    })
}

/// The way from `a` to `b` crosses wall `w` (0x1B9960: the points on either side of its plane, the crossing within the
/// quad, 0x1B7770).
pub(super) fn crosses((q, normal): &super::Wall, a: [f32; 3], b: [f32; 3]) -> bool {
    let dot = |u: [f32; 3], v: [f32; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let len = (normal[0] * normal[0] + normal[2] * normal[2]).sqrt();
    if len == 0.0 {
        return false;
    }
    let n = [-normal[0] / len, 0.0, -normal[2] / len];
    let rel = |p: [f32; 3]| [p[0] - q[0][0], p[1] - q[0][1], p[2] - q[0][2]];
    let (d0, d1) = (dot(n, rel(a)), dot(n, rel(b)));
    if d0 * d1 > 0.0 {
        return false;
    }
    let way = [b[0] - a[0], 0.0, b[2] - a[2]];
    let along = dot(n, way);
    if along == 0.0 {
        return false;
    }
    let t = -d0 / along;
    super::in_quad(q, n, [a[0] + way[0] * t, a[1], a[2] + way[2] * t])
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::path::Path;

    /// A PS2 struct's bytes.
    struct Ps2(Vec<u8>);
    impl Ps2 {
        fn hex(s: &str) -> Self {
            Ps2((0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect())
        }
        fn u8(&self, o: usize) -> u8 {
            self.0[o]
        }
        fn i16(&self, o: usize) -> i16 {
            i16::from_le_bytes([self.0[o], self.0[o + 1]])
        }
        fn u32(&self, o: usize) -> u32 {
            u32::from_le_bytes([self.0[o], self.0[o + 1], self.0[o + 2], self.0[o + 3]])
        }
        fn f32(&self, o: usize) -> f32 {
            f32::from_bits(self.u32(o))
        }
    }

    /// The step records the characters' own inputs (Data::own, in order) point to in PAL's executable (0x30CD50 +0xC
    /// lists' +0xC; several share one).
    const OWN_RECS: [u32; 28] = [
        0x358918, 0x358918, 0x358920, 0x358920, 0x358928, 0x358928, 0x358908, 0x358910, 0x358918, 0x358918, 0x3588e8, 0x3588f0, 0x3588e0, 0x3588e8, 0x358900, 0x358918, 0x358918, 0x358920, 0x358920,
        0x3588f8, 0x358918, 0x358918, 0x3588f0, 0x3588e0, 0x3588e8, 0x3588f0, 0x3588e0, 0x3588e8,
    ];

    /// The PS2's pointers as the CPU's tags (move records, cancel entries, motion inputs, the built-in inputs).
    struct Tags {
        /// Per fighter (mine, the opponent's): blocks 5, 6, 8, 10 base and count.
        blocks: [[(u32, u32); 4]; 2],
        chr: usize,
        data: std::sync::Arc<Data>,
    }
    impl Tags {
        fn tag(&self, p: u32) -> Option<i32> {
            let within = |(b, n): (u32, u32), size: u32| (p >= b && p < b + n * size && (p - b).is_multiple_of(size)).then(|| ((p - b) / size) as i32);
            let [me, op] = &self.blocks;
            if let Some(i) = within(me[2], 52) {
                return Some(MOVE | i);
            }
            if let Some(i) = within(op[2], 52) {
                return Some(MOVE | OPP_LIST | i);
            }
            if let Some(i) = within(me[0], 20) {
                return Some(ENTRY | i);
            }
            if let Some(i) = within(me[1], 20) {
                return Some(ENTRY | GROUP | i);
            }
            if let Some(i) = within(me[3], 8) {
                return Some(INPUT | i);
            }
            if let Some(k) = OWN_RECS.iter().position(|&r| r == p) {
                return Some(OWN | k as i32);
            }
            let gp = 0x35F270u32;
            match p {
                _ if p == gp - 0x69E0 => Some(DASHES | 1),
                _ if p == gp - 0x69D8 => Some(DASHES | 2),
                _ if p == gp - 0x69D0 => Some(STEP),
                0x30D4A0 => Some(SIDESTEPS),
                0x30D4A8 => Some(SIDESTEPS | 1),
                0x3588A8..=0x3588D0 => {
                    // (the characters' +4 / +8 inputs: which of mine)
                    let k = [0x3588A8, 0x3588B0, 0x3588B8, 0x3588C0, 0x3588C8, 0x3588D0].iter().position(|&a| a == p)?;
                    let want: &[u32] = [&[0x10, 0x5_0010][..], &[0x20, 0x9_0020], &[0x8], &[0x4, 0x5_0004], &[0x2, 0x9_0002], &[0x2, 0x6_0002]][k];
                    let c = self.data.chr.get(self.chr)?;
                    [&c.1, &c.2].iter().position(|x| x.as_deref() == Some(want)).map(|j| CHR | (self.chr as i32) << 1 | j as i32)
                }
                _ => None,
            }
        }
        /// A state's words that are pointers, as tags.
        fn state(&self, b: &[u8]) -> State {
            let mut s = State::from_bytes(b);
            for o in (0..0x480).step_by(4) {
                if let Some(t) = self.tag(s.w(o) as u32) {
                    s.set(o, t);
                }
            }
            s
        }
    }

    fn fighter(l: &MoveList, f: &Ps2, b8: u32) -> Fighter {
        let mut x = Fighter::new(l, [f.f32(0), f.f32(8)], f.i16(0x0E) as u16, false);
        x.mv = (f.u32(0xC0) - b8) / 52;
        x.frame = f.i16(0x94) as u32;
        x.health = (f.u32(0x6BC) as i32) >> 16;
        x.off = f.i16(0x80);
        x.side = f.i16(0x88) as u16;
        x.c8 = f.u32(0xC8);
        // A requirement is evaluated on the pre-decision fighter, including
        // countdowns, move time and the hit/guard flags on this frame.
        x.var = [0x2D6, 0x2D8, 0x2DA, 0x2DC, 0x2DE, 0x16A, 0x2E0].map(|o| f.i16(o) as u16);
        x.time = (f.i16(0x9E) as u16 as u32, f.i16(0x9C) as u16 as u32);
        x.ticks = f.i16(0xA2) as u16 as u32;
        x.cpu = f.u8(0x19D) == 1;
        x.level = f.i16(0x154) as u16;
        x.hit = f.u8(0x258) != 0;
        x.guard = f.i16(0x156) as u16;
        x.to = f.i16(0x7C) as u16;
        x.strong = f.u8(0x25A) != 0;
        x.rise = f.f32(0x644);
        x.y = f.f32(4);
        // Rooted launch reactions already include the pelvis height in the root.
        x.rooted = f.u8(0x181);
        x.float = f.u8(0x270) != 0;
        x.vy = f.f32(0x2F0);
        x.fall = f.f32(0x2EC);
        x.float_start = f.f32(0x300);
        x.float_y = f.f32(0x304);
        x.input_phase = f.u32(0x6D0);
        // Traces carry the move and its animation clock, not the matrix bank.
        // Repose the falling fighter so bone-based landing gates read the
        // current animation instead of the constructor's idle stance.
        if x.rise < 0.0 {
            x.clock[0] = f.u32(0xAC) as i32;
            x.yaw = f.i16(0x7E) as u16;
            x.pose(l);
        }
        x.contact = std::array::from_fn(|k| f.u8(0x280 + k));
        x.struck_now = f.u8(0x254) != 0;
        x.late = f.u8(0x259) != 0;
        x.reacting = f.u8(0x176) != 0;
        x.guard_win = f.u8(0x17F);
        x.landing = f.u8(0x267) != 0;
        x.counter = f.u8(0x261) != 0;
        x.struck = f.u8(0x173) != 0;
        x.pend = (f.u32(0x334) != 0).then_some((0, 0, 0));
        x.pair = f.i16(0x14C);
        x.dist = f.f32(0x20C);
        x.hips = [f.f32(0xE00), f.f32(0xE04), f.f32(0xE08)];
        x.right = f.u8(0x19E) != 0;
        x.pushed = f.f32(0x6B0) != 0.0 || f.f32(0x6B4) != 0.0 || f.f32(0x6B8) != 0.0;
        x
    }

    /// `OK_T4_PACK` + `OK_T4_CPU_TRACES=<a folder of t4ai_re/trace_ai.py's traces>`: each frame the CPU runs (PCSX2
    /// practice, TRAINING DUMMY = CPU) replayed from its inputs as the game had them at 0x1C3D90 (its state, the
    /// candidates, both fighters, its rand() draws and requirement results): the state after, the pick and the pad
    /// as PCSX2's.
    #[test]
    fn the_cpu_decides_as_pcsx2() {
        let (Some(pack), Some(dir)) = (std::env::var_os("OK_T4_PACK"), std::env::var_os("OK_T4_CPU_TRACES")) else {
            eprintln!("skipped: OK_T4_PACK / OK_T4_CPU_TRACES unset");
            return;
        };
        let data = std::sync::Arc::new(Data::load(&Path::new(&pack).join("assets/t4/cpu.json")).unwrap());
        let pack = Path::new(&pack).join("assets/t4/fighters");
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        files.sort();
        let (mut frames, mut same, mut picks, mut pads) = (0, 0, 0, 0);
        for file in files {
            let t: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            if t["v"] != 3 {
                continue;
            }
            let Some(fr) = t["frames"].as_array() else { continue };
            let Some(first) = fr.first() else { continue };
            let (me0, op0) = (Ps2::hex(first["me"].as_str().unwrap()), Ps2::hex(first["op"].as_str().unwrap()));
            let chr = |f: &Ps2| f.i16(0x40) as usize;
            let load = |c: usize| {
                let mut l = MoveList::load(&pack.join(format!("{c:02}.json"))).unwrap();
                // Landing requirements use helper bones from the model (not in the move JSON).
                l.skeleton = kumite_assets::Character::load(&pack.join(format!("{c:02}.glb"))).unwrap().t4_skeleton();
                l
            };
            let (ml, ol) = (load(chr(&me0)), load(chr(&op0)));
            let blocks = |k: usize, l: &MoveList| {
                let b = |i: usize| t["blocks"][k][i].as_u64().unwrap() as u32;
                let m = &l.moves;
                [(b(5), m.cancels.len() as u32), (b(6), m.groups.len() as u32), (b(8), m.moves.len() as u32), (b(10), m.inputs.len() as u32)]
            };
            // (P2 is the CPU: trace index 1; its opponent P1; one list for both when both are the same character)
            let tags = Tags { blocks: [blocks(1, &ml), blocks(0, &ol)], chr: chr(&me0), data: data.clone() };
            let norm = |s: &State| {
                let mut s = s.clone();
                // (an own input's tag: the first of its record's)
                let own = s.w(0xC);
                if own & !0xFF == OWN {
                    let first = OWN_RECS.iter().position(|&r| Some(&r) == OWN_RECS.get((own & 0xFF) as usize)).unwrap_or(0);
                    s.set(0xC, OWN | first as i32);
                }
                // (+0x2B4: the opponent's bone 4's height, not in the trace's struct; +0x310: a countdown the history's shift
                // overwrites with a move's pointer, 0x1C71B0, then counting down from it: tags and pointers differ there)
                s.set(0x2B4, 0);
                if s.w(0x310) > 0xFFFF {
                    s.set(0x310, 0x10000);
                }
                s
            };
            let (b8me, b8op) = (tags.blocks[0][2].0, tags.blocks[1][2].0);
            let mut bad = 0;
            for f in fr {
                let me = Ps2::hex(f["me"].as_str().unwrap());
                let op = Ps2::hex(f["op"].as_str().unwrap());
                let g = |k: usize| f["glob"][k].as_u64().unwrap() as u32;
                let (mut mf, mut of) = (fighter(&ml, &me, b8me), fighter(&ol, &op, b8op));
                mf.see(&of, &ol);
                of.see(&mf, &ml);
                mf.blocked = op.u8(0x256) != 0;
                of.blocked = me.u8(0x256) != 0;
                (mf.opp_strong, of.opp_strong) = (of.strong && !of.counter, mf.strong && !mf.counter);
                (mf.opp_side, of.opp_side) = (of.side, mf.side);
                (mf.opp_state, of.opp_state) = (of.state(), mf.state());
                let mut cpu = Cpu { data: data.clone(), ..Cpu::default() };
                cpu.side[1] = tags.state(&Ps2::hex(f["ai_in"].as_str().unwrap()).0);
                let cand = Ps2::hex(f["cand_in"].as_str().unwrap());
                cpu.cand = (0..CANDIDATES).map(|i| Cand { flag: cand.i16(12 * i), mv: tags.tag(cand.u32(12 * i + 4)).unwrap_or(0), entry: tags.tag(cand.u32(12 * i + 8)).unwrap_or(0) }).collect();
                cpu.pick = g(0) as i32;
                let after = Ps2::hex(f["ai"].as_str().unwrap());
                cpu.sensed = Some((0x3CC..0x40C).step_by(4).chain([0x414]).map(|o| after.u32(o) as i32).collect());
                let mut rand = Rand { replay: f["rand"].as_array().unwrap().iter().map(|r| (r[1].as_u64().unwrap() as u32, r[3].as_u64().unwrap() as u32)).collect(), ..Rand::default() };
                // (OK_T4_CPU_EVAL: the rules' own requirement test instead of the trace's results)
                if std::env::var_os("OK_T4_CPU_EVAL").is_none() {
                    cpu.reqs = f["req"].as_array().unwrap().iter().map(|r| r[1].as_u64() != Some(0)).collect::<VecDeque<_>>();
                }
                let (n_rand, n_req) = (rand.replay.len(), cpu.reqs.len());
                let pad = cpu.pad(&mut rand, 1, [&of, &mf], [&ol, &ml], g(1), 7);
                let want = norm(&tags.state(&after.0));
                let got = norm(&cpu.side[1]);
                frames += 1;
                let diff: Vec<usize> = (0..0x480).step_by(4).filter(|&o| got.w(o) != want.w(o)).collect();
                same += diff.is_empty() as usize;
                picks += (cpu.pick == g(7) as i32) as usize;
                pads += (pad == want.pad()) as usize;
                if !diff.is_empty() && bad < 12 {
                    bad += 1;
                    eprintln!(
                        "{} k {}: pick {} / {} pad {:#x} / {:#x}, draws left {} of {n_rand}, reqs left {} of {n_req}; words {:?}",
                        file.file_name().unwrap().to_string_lossy(),
                        f["k"],
                        cpu.pick,
                        g(7),
                        pad,
                        want.pad(),
                        rand.replay.len(),
                        cpu.reqs.len(),
                        diff.iter().take(8).map(|&o| format!("{o:#x}: {:#x} / {:#x}", got.w(o), want.w(o))).collect::<Vec<_>>()
                    );
                }
            }
        }
        eprintln!("calls {frames}: states {same}, picks {picks}, pads {pads}");
        if std::env::var_os("OK_T4_CPU_EVAL").is_some() {
            assert!(frames > 0 && same == frames && picks == frames && pads == frames, "CPU states, choices or inputs differed from the PS2 trace");
            return;
        }
        assert!(frames > 0 && same * 100 >= frames * 99 && picks == frames, "states as PCSX2's on {same}, picks on {picks} of {frames} calls");
    }
}
