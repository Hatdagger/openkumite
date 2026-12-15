//! Tekken 4's rules: its own move system, apart from Tekken 3's and Tekken Tag's (the Tekken 4 work's t4core/FORMATS.md,
//! RE.md; ok_tekken4_converter's moves.rs walker, checked against PCSX2 on the COMMAND LIST rows of Steve, Paul,
//! Christie and Jin). A fighter's move list is the pack's `t4/fighters/NN.json` ([`MoveList`]): each frame the pad is
//! encoded (0x19DBE0) into the history (0x19DA70), the current move's cancel list walked (0x1A0658: windows, the input
//! test 0x19DEA0, the requirement codes 0x1B5300, the effects 0x1C15A8), a taken entry waits for its frame (+0x12), a
//! move ends at its motion's length into the next one (0x1A1D90).
//!
//! Two fighters ([`Fight`], the converter's row player and fight.rs, each rule checked against PCSX2 there): both
//! posed each frame (the motions' bones by the model's percent), pushed apart (0x1BF680), their attack volumes (move
//! +0x2C bones) tested against the other's hurt spheres (0x1C0FA0), a hit's record, damage, reaction move and pushback.
//!
//! The frame in the PS2's order (0x19ABE0, ok_tekken4_converter job t4core12): the move steps at its start (the pending
//! entry, the early end 0x1A1D90, class 0x800 starts, a throw's partner 0x1A19B8), the timed commands (0x1C2B70), the
//! updates (turn modes, homing, pushback, the juggle's height 0x1AFB20), the poses, push-out and hits (the launch
//! 0x1B17C8, the throws' classes by the side +0x88), the walks at its end (the break presses).
//!
//! shortcut: no chip or start-up damage bonus;
//! the trigonometry in host f32 through `detmath` (the PS2's FPU rounds toward zero: within 0.05 mm on the converter's
//! traces). Upgrade with the rules the Tekken 4 RE decodes (PLAN.md phase 3).

pub mod cpu;
pub mod face;
mod ps2;

use crate::detmath::DetMath;
use serde::Deserialize;
pub mod crossover;
pub mod melee;

use std::collections::{BTreeMap, VecDeque};

/// The move list's tables (ok_tekken4_converter `moves::tables`), indexed as the PS2's blocks.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Tables {
    /// The 33 shortcuts (header +0x14; 1 is the stance).
    pub aliases: Vec<u32>,
    /// Block 8: 13 words a move (+0x00 the motion word, +0x0C the cancel list, +0x10 the next move, +0x18 the hit
    /// records, +0x30 the active frames).
    pub moves: Vec<[u32; 13]>,
    /// Block 5: command, requirement list, destination, option, window.
    pub cancels: Vec<[u32; 5]>,
    /// Block 6: the group lists 0x8003 entries name, up to an 0x8004.
    pub groups: Vec<[u32; 5]>,
    /// Block 1: code, parameter; a list ends at code 0x107.
    pub requirements: Vec<[u16; 2]>,
    /// Block 2: requirement list, damage, reaction.
    pub hits: Vec<[u32; 3]>,
    /// Block 10: frames, steps, first step (in [`Tables::steps`]).
    pub inputs: Vec<(u16, u16, u32)>,
    pub steps: Vec<u32>,
    /// Block 0: the reaction records (80 bytes: pushback records +0x00.., directions +0x1C.., turns +0x28.., moves
    /// +0x34..).
    #[serde(default)]
    pub reactions: Vec<Vec<u8>>,
    /// Block 3: frames, speed, values, first value (in [`Tables::pushback_values`], block 4).
    #[serde(default)]
    pub pushbacks: Vec<(u16, i16, u16, u32)>,
    #[serde(default)]
    pub pushback_values: Vec<i16>,
    /// Block 9: the moves' sound lists (move +0x20: kind << 12 | id, up to 0xFFFF).
    #[serde(default)]
    pub sound_lists: Vec<u16>,
    /// Block 7: the moves' timed commands (move +0x24: frame, 0x8000 | code, parameter; a list ends at frame 0).
    #[serde(default)]
    pub commands: Vec<[u16; 3]>,
    /// Header +0x98: the front's half width and the widths of sides 1, 2, 3 (+0x88, 0x1A5660).
    #[serde(default)]
    pub bounds: Vec<u16>,
    /// Header +0x13C from 0x1A0: the move numbers the parries' requirements 0xF1 / 0xF8 read (0x1B5138) and practice's
    /// move names' sequences.
    #[serde(default)]
    pub numbers: Vec<u16>,
    /// Practice's move names' matcher (none in an older pack).
    #[serde(default)]
    pub names: Names,
}

/// PRACTICE's combo counter ([`Fight::combo`]): the chain runs, my throw move counts its partner's damage once, the hits
/// and damage so far, and the line shown (hits, damage) with its frames left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Combo {
    live: bool,
    throw: bool,
    hits: u32,
    sum: u32,
    pub shown: (u32, u32),
    pub frames: u32,
}

/// Practice's move names (0x1B26B0, ok_tekken4_converter `moves::tables`): from `base` (+0xDA) a number is group
/// `n - base`; each COMMAND LIST row's pair index (+0x2E), pair count (+0x30) and type (+0x32); the pairs (+0x164: steps,
/// first number of a sequence newest first up to a 0) and the groups (+0x15C: first number of a list up to a 0, 1 = the
/// moves not in it).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Names {
    pub base: u16,
    pub rows: Vec<[i16; 3]>,
    pub pairs: Vec<[u16; 2]>,
    pub groups: Vec<[u16; 2]>,
}

impl Names {
    /// The rows whose name shows (0x1AAC20: not type 7) when the moves entered `said` (+0xD88, its newest at `at`: the
    /// moves' +0x14, 0 where a chain broke) end as one of the row's sequences; `prev` the entry `at` held before.
    /// Each sequence is walked newest first (0x1B26B0): a move's number takes the entry and steps back, a group the
    /// same (0x1B2628), 0xFFFF skips entries up to the next number's, a group of the moves not in it skips one or two
    /// entries up to the next number's; at most the pair's steps.
    /// shortcut: types 1 and 2 (Combot's forms, 0x1B7580 / 0x1B7608 by 0x1E3310) name nothing but character 0x12's type
    /// 1; upgrade with Combot.
    fn matched(&self, numbers: &[u16], said: &[u16; 16], at: usize, prev: u16, character: u16) -> Vec<usize> {
        let num = |k: usize| numbers.get(k).copied().unwrap_or(0);
        let group = |g: u16, id: u16| {
            let Some(&[first, not]) = self.groups.get(usize::from(g)) else { return false };
            (usize::from(first)..).map(num).take_while(|&v| v != 0).take(4096).any(|v| v == id) != (not != 0)
        };
        let test = |v: u16, id: u16| if v >= self.base { group(v - self.base, id) } else { v == id };
        let back = |k: usize| (k + 15) % 16;
        let run = |steps: u16, first: u16| {
            let (mut t, mut s3, mut k, mut id, mut misses) = (i32::from(steps), usize::from(first), at, said[at % 16], 0);
            loop {
                let v = num(s3);
                if v == 0 {
                    return true;
                }
                if v == 0xFFFF {
                    let next = num(s3 + 1);
                    if test(next, id) {
                        s3 += 1;
                    } else {
                        k = back(k);
                        id = said[k];
                        s3 += usize::from(test(next, id));
                    }
                } else if v < self.base || self.groups.get(usize::from(v - self.base)).is_none_or(|g| g[1] == 0) {
                    if !test(v, id) {
                        return false;
                    }
                    k = back(k);
                    id = said[k];
                    s3 += 1;
                } else {
                    let first_step = t == i32::from(steps);
                    if first_step && prev == 0 || !test(v, id) {
                        return false;
                    }
                    let next = num(s3 + 1);
                    if !first_step && (next == 0 || test(next, id)) {
                        s3 += 1;
                    } else {
                        k = back(k);
                        id = said[k];
                        let s = if test(next, id) { s3 } else { s3.wrapping_sub(1) };
                        misses += 1;
                        if misses >= 2 && s == usize::from(first) {
                            return false;
                        }
                        s3 = s.wrapping_add(1);
                    }
                }
                t -= 1;
                if t < 0 {
                    return false;
                }
            }
        };
        let mut out = Vec::new();
        for (i, &[k, count, kind]) in self.rows.iter().enumerate() {
            if matches!(kind, 5 | 6 | 8 | 9 | 10) || k < 0 || kind == 1 && character != 0x12 || kind == 2 {
                continue;
            }
            let hit = (0..count.max(0)).filter_map(|j| self.pairs.get(usize::try_from(k + j).ok()?)).any(|&[steps, first]| run(steps, first));
            if hit && kind != 7 {
                out.push(i);
            }
        }
        out
    }
}

/// A motion: its frames, and per frame its root track (track 0's x, z, mm, the model's axes).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Motion {
    pub frames: u32,
    pub root: Vec<[i32; 2]>,
    /// Track 1's (the pelvis) x, z per frame, as `root`.
    #[serde(default)]
    pub pelvis: Vec<[i32; 2]>,
    /// Tracks 0 and 1's heights per frame, and track 3's words (the global root's turn the glb's file roots carry).
    #[serde(default)]
    pub y: Vec<[i32; 2]>,
    #[serde(default)]
    pub turn: Vec<[i16; 3]>,
    /// Its first frame in the fighter's channels ([`MoveList::channels`]).
    #[serde(default)]
    pub at: Option<usize>,
}

/// A COMMAND LIST row: its demonstration (the pad each frame) and the moves it enters (the converter's walker).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Row {
    pub name: String,
    pub command: String,
    pub demo: Vec<u16>,
    pub moves: Vec<u32>,
    /// The command as the COMMAND LIST draws it (0xF0 xx its pictures) and the row's type (+0x32: 8 the sample combos,
    /// 10 the dummy's, not shown); none in an older pack.
    #[serde(default)]
    pub icons: String,
    #[serde(default, rename = "type")]
    pub kind: u16,
}

/// A fighter's move list (the pack's `t4/fighters/NN.json`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MoveList {
    pub name: String,
    /// Its roster index (the HUD's name plate), if the pack has it.
    #[serde(default)]
    pub roster: Option<usize>,
    /// The move list's own number for itself (requirement 0x77: slot / 4).
    pub character: u16,
    /// The model's percent (its tracks are scaled by it: Steve 105).
    pub scale: f32,
    pub moves: Tables,
    /// By motion word (0x4000 | k the fighter's bank, 0x8000 | n the common bank).
    pub motions: BTreeMap<u32, Motion>,
    pub rows: Vec<Row>,
    /// TRAINING's drills and the rows' move patterns (none in an older pack: no row is ever recognised).
    #[serde(default)]
    pub training: Training,
    /// The select screen's costumes (none in an older pack: the first alone).
    #[serde(default)]
    pub costumes: Vec<Costume>,
    /// Its hand poses (the motion bank's section 1): the left hand's 15 finger bones' local turns (x, y, z, w) each;
    /// none in an older pack.
    #[serde(default)]
    pub hands: Vec<Vec<[f32; 4]>>,
    /// Converted expression and speech banks (absent in older packs).
    #[serde(default)]
    pub faces: face::Data,
    /// The model's file bones (from its glb): parent, place under it (mm) and bind turn.
    #[serde(skip)]
    pub skeleton: Vec<(Option<usize>, [f32; 3], M3)>,
    /// Every motion's frames, each its channels (the pack's `NN.channels`: ok_tekken4_converter's `motion::sample`), for
    /// the rules' own pose.
    #[serde(skip)]
    pub channels: Vec<[i16; CHANNELS]>,
    /// A lent list's ([`MoveList::lent`]) borrower's own: its shortcuts are the borrower's moves ([`OWN`]).
    #[serde(skip)]
    pub home: Option<std::sync::Arc<MoveList>>,
}

/// TRAINING's drills and the COMMAND LIST rows' move patterns (header +0x13C block 12, +0x15C 16, +0x164 17, +0x16C 18).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Training {
    /// Header +0xDA: a pattern's element from it on names group `element - base`.
    pub base: u16,
    /// The patterns' elements (move ids +0x14, 0 ending one, 0xFFFF skipping history), the drills' and chains' row lists.
    pub seq: Vec<u16>,
    /// Each group's start in `seq` and 1 when it takes any move but its own.
    pub groups: Vec<[u16; 2]>,
    /// Each pattern's steps allowed and its start in `seq`.
    pub patterns: Vec<[u16; 2]>,
    /// Each drill's start in `seq` and its rows.
    pub drills: Vec<[u16; 2]>,
    /// Each row's +0x2C (its chain's start in `seq`), +0x2E (its first pattern) and +0x30 (its patterns); -1 none.
    pub rows: Vec<[i16; 3]>,
}

impl Training {
    /// Element `k` of `seq` (0 past its end).
    pub fn at(&self, k: usize) -> u16 {
        self.seq.get(k).copied().unwrap_or(0)
    }

    /// Element `e` takes move id `id`: itself, or its group (0x1B2628: a flagged group any move but its own).
    fn takes(&self, e: u16, id: u16) -> bool {
        let Some(g) = e.checked_sub(self.base) else { return e == id };
        let Some(&[start, not]) = self.groups.get(usize::from(g)) else { return false };
        self.seq.iter().skip(usize::from(start)).take_while(|&&v| v != 0).any(|&v| v == id) != (not != 0)
    }
}

/// A move of the borrower's own list where a lent list names one ([`MoveList::home`]).
const OWN: u32 = 0x4000_0000;

/// The list move `to` is in: a lent list's [`OWN`] move is its borrower's.
fn resolve(l: &MoveList, to: u32) -> (&MoveList, u32) {
    match (&l.home, to & OWN != 0) {
        (Some(h), true) => (h, to & !OWN),
        _ => (l, to & !OWN),
    }
}

/// A costume: its model's glb (None: never offered), its percent and its roster index (another character's: Miharu,
/// Eddy, Panda, Lee; older packs have none).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Costume {
    pub file: Option<String>,
    pub scale: Option<f32>,
    #[serde(default)]
    pub roster: Option<usize>,
}

impl MoveList {
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        use anyhow::Context;
        let mut l: Self = crate::data::load(path)?;
        let file = path.with_extension("channels");
        let b = kumite_fs::read(&file).with_context(|| format!("opening {} (a pack from before the rules' own pose: convert it again)", file.display()))?;
        l.channels = b.as_chunks::<{ 2 * CHANNELS }>().0.iter().map(|c| std::array::from_fn(|k| c.as_chunks::<2>().0.get(k).map_or(0, |v| i16::from_le_bytes(*v)))).collect();
        Ok(l)
    }

    /// This list as `home`'s fighter plays it after the opponent's hit, throw or effect 0x69 (+0xB8 = the opponent's
    /// list, 0x1A6588 / 0x1A19E4 / 0x1A1D40, the move 0x1A03E8 from it): its moves and motions, `home`'s body (model,
    /// percent, bones, hands) and shortcuts (0x1A03E8's bit 15: the own list, +0xB8 back to +0x54 at 0x1A2EAC).
    pub fn lent(&self, home: std::sync::Arc<MoveList>) -> MoveList {
        MoveList {
            name: home.name.clone(),
            roster: home.roster,
            character: home.character,
            scale: home.scale,
            costumes: home.costumes.clone(),
            hands: home.hands.clone(),
            faces: home.faces.clone(),
            skeleton: home.skeleton.clone(),
            home: Some(home),
            ..self.clone()
        }
    }

    /// Move `m`'s motion's channels at sample `k` (the last past its end; none without the motion).
    fn sample(&self, m: u32, k: u32) -> [i16; CHANNELS] {
        let at = |x: &Motion| Some(x.at? + (k as usize).min(x.frames.max(1) as usize - 1));
        self.motion(m).and_then(at).and_then(|i| self.channels.get(i)).copied().unwrap_or([0; CHANNELS])
    }

    /// Move `m`'s motion at the float frame `x` as a fight samples it (0x1847D0 / 0x184D30): under 1e-5 past sample k
    /// sample k, else k and k + 1 mixed: tracks 0, 1 and 6 (the places) by their share, the turns slerped.
    fn sample_at(&self, m: u32, x: f32) -> ([f32; 9], [M3; 23]) {
        let (k, w) = (x.trunc().max(0.0) as u32, x - x.trunc());
        let a = self.sample(m, k);
        let places = |b: &[i16; CHANNELS], w: f32| [0, 1, 2, 3, 4, 5, 18, 19, 20].map(|c| f32::from(a[c]) * (1.0 - w) + f32::from(b[c]) * w);
        if w < 1e-5 {
            return (places(&a, 0.0), turns(&a));
        }
        let b = self.sample(m, k + 1);
        (places(&b, w), turns_between(&a, &b, w))
    }

    /// Word `k` of move `m`.
    pub fn word(&self, m: u32, k: usize) -> Option<u32> {
        self.moves.moves.get(m as usize)?.get(k).copied()
    }

    /// TEKKEN FORCE's flying bodies (0x19FBA0 at the list's load while 0x25CB18): each airborne move (+4 >> 11 & 0x1F
    /// 0xE / 0xF) with no hit level (+8) and +0x28 & 0x10020 = 0x20 hits as shortcut 0x20's move does (its +8, hit
    /// records +0x18, bones +0x2C), active from frame 1 to half its motion's frames (+0x1C).
    pub fn force_bodies(&mut self) {
        let t = self.dest(0x8020);
        let Some(&tm) = self.moves.moves.get(t as usize).filter(|w| w[6] != 0) else { return };
        for m in 0..self.moves.moves.len() as u32 {
            let half = (self.len(m) & 0xFF) >> 1;
            let Some(w) = self.moves.moves.get_mut(m as usize) else { continue };
            if w[2] == 0 && matches!(w[1] >> 11 & 0x1F, 0xE | 0xF) && w[10] & 0x10020 == 0x20 {
                (w[2], w[6], w[11], w[12]) = (tm[2], tm[6], tm[11], 1 | half << 8);
            }
        }
    }

    /// Move `m`'s sound list (+0x20 into block 9, up to its 0xFFFF; 0x226318).
    pub fn sound_list(&self, m: u32) -> &[u16] {
        let l = self.word(m, 8).and_then(|i| self.moves.sound_lists.get(i as usize..)).unwrap_or_default();
        &l[..l.iter().position(|&v| v == 0xFFFF).unwrap_or(l.len())]
    }

    /// Does move `m` hit by a hand: its attack's end bone (+0x2C) 0 in table 0x2C16C8 (0x2009F0)?
    pub fn hand(&self, m: u32) -> bool {
        matches!(self.word(m, 11).unwrap_or(0) & 0xFF, 6..=8 | 10..=12 | 40 | 46 | 55..=84)
    }

    /// Move `m`'s motion word (its clip's name).
    pub fn motion_of(&self, m: u32) -> u32 {
        self.word(m, 0).unwrap_or(0) & 0xFFFF
    }

    fn motion(&self, m: u32) -> Option<&Motion> {
        self.motions.get(&self.motion_of(m))
    }

    /// Move `m`'s motion's frames.
    fn len(&self, m: u32) -> u32 {
        self.motion(m).map_or(0, |x| x.frames)
    }

    /// Move `m`'s timed commands (block 7 from +0x24 up to a frame 0).
    pub fn commands(&self, m: u32) -> &[[u16; 3]] {
        let l = self.word(m, 9).filter(|&j| j != u32::MAX).and_then(|j| self.moves.commands.get(j as usize..)).unwrap_or_default();
        &l[..l.iter().position(|c| c[0] == 0).unwrap_or(l.len())]
    }

    fn alias(&self, k: u32) -> u32 {
        match &self.home {
            Some(h) => h.alias(k) | OWN,
            None => self.moves.aliases.get(k as usize).copied().unwrap_or(0),
        }
    }

    /// The stance (shortcut 1).
    pub fn stance(&self) -> u32 {
        self.alias(1)
    }

    fn dest(&self, t: u32) -> u32 {
        if t & 0x8000 != 0 {
            self.alias(t & 0x7FFF)
        } else {
            t & 0xFFFF
        }
    }

    /// Requirement list `j` up to its 0x107.
    fn reqs(&self, j: usize) -> Vec<(u16, u16)> {
        self.moves.requirements.iter().skip(j).take(33).map_while(|r| (r[0] != 0x107).then_some((r[0], r[1]))).collect()
    }

    /// The hit record of move `m` that lands (0x1A4458): the first of its chain (block 2 from move +0x18:
    /// requirements, damage, reaction in block 0) whose requirements `pass`; whether its list tests the counter hit
    /// (0xE9, kept in the defender's +0x32C).
    fn hit_record(&self, m: u32, pass: impl Fn(u16, u16) -> bool) -> Option<(u32, u32, bool, bool)> {
        let first = self.word(m, 6).filter(|&h| h != 0)? as usize;
        self.moves.hits.iter().skip(first).take(16).find_map(|&[rq, damage, rx]| {
            let r = self.reqs(rq as usize);
            let has = |c| r.iter().any(|r| r.0 == c);
            r.iter().all(|&(c, p)| c & 0x8000 != 0 || pass(c, p)).then_some((damage, rx, has(0xE9), has(0x18)))
        })
    }

    /// Move `m`'s cancel entries in walk order, each 0x8003 replaced by its group list; the 0x8000 end last.
    fn cancels(&self, m: u32) -> Vec<[u32; 5]> {
        let mut out = Vec::new();
        let Some(first) = self.word(m, 3) else { return out };
        for e in self.moves.cancels.iter().skip(first as usize).take(4000) {
            if e[0] == 0x8003 {
                out.extend(self.moves.groups.iter().skip(e[2] as usize).take_while(|c| c[0] != 0x8004).take(4000));
            } else {
                out.push(*e);
            }
            if e[0] == 0x8000 {
                break;
            }
        }
        out
    }
}

/// The PS2 pad's bits (P1's side: right is forward), as the move lists' demonstrations hold them.
pub const UP: u16 = 0x1000;
pub const FORWARD: u16 = 0x2000;
pub const DOWN: u16 = 0x4000;
pub const BACK: u16 = 0x8000;
/// Buttons 1-4: square, triangle, cross, circle.
pub const BUTTONS: [u16; 4] = [0x80, 0x10, 0x40, 0x20];

/// The pad as Tekken 4 reads it, from the engine's: its directions to the fighter's facing.
pub fn pad_bits(pad: crate::input::Pad, facing_right: bool) -> u16 {
    let (fwd, back) = if facing_right { (pad.right, pad.left) } else { (pad.left, pad.right) };
    let dirs = [(pad.up, UP), (pad.down, DOWN), (fwd, FORWARD), (back, BACK)];
    let b = (0..4).filter(|k| pad.buttons & 1 << k != 0).fold(0, |b, k| b | BUTTONS[k]);
    dirs.iter().filter(|d| d.0).fold(b, |b, d| b | d.1)
}

/// One frame of input as the fighter keeps it (+0x6CA buttons: new 1/2/4/8, held 0x10.., up 0x100..; +0x6CC the
/// held direction 1 << numpad; +0x6CE the direction entered this frame, 1 = none).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
struct Input {
    buttons: u32,
    held: u32,
    new: u32,
}

/// The pad as 0x19DBE0 encodes it, `prev` the frame before.
fn encode(p: u16, prev: u16) -> Input {
    let new = p & !prev;
    let mut buttons = 0;
    for (k, v) in [(0x80, 1), (0x10, 2), (0x40, 4), (0x20, 8)] {
        buttons |= if p & k != 0 { v * 0x10 } else { v * 0x100 } | if new & k != 0 { v } else { 0 };
    }
    let numpad = |p: u16| match p & 0xF000 {
        0xC000 => 1,
        0x4000 => 2,
        0x6000 => 3,
        0x8000 => 4,
        0x2000 => 6,
        0x9000 => 7,
        0x1000 => 8,
        0x3000 => 9,
        _ => 5,
    };
    let held = 1 << numpad(p);
    Input { buttons, held, new: if p & 0xF000 != prev & 0xF000 { held } else { 1 } }
}

/// Does `cmd` (not a dash or motion input) take the frame `i`? (0x19DEA0's plain commands.)
fn command(cmd: u32, i: Input) -> bool {
    let (lo, hi) = (cmd & 0xFFFF, cmd >> 16);
    let d = lo & 0x87FF;
    if d != 0 && (d & 0x400 != 0 && d & i.new == 0 || d & i.held == 0) {
        return false;
    }
    let b = i.buttons;
    match hi {
        _ if b == 0x4004 => return hi == 0,
        0 => return true,
        0x4000 => return b & 0xF == 0,
        0x4001 => return b & 0xF0 == 0,
        0x4002 => return b & 0xF != 0,
        0x4003 => return b & 0xF0 != 0,
        _ => {}
    }
    let (mut new, mut hold, up) = (hi & 0xF, hi & 0xF0, hi & 0xF00);
    for (bit, n, h) in [(0x800, 0x1000, 0), (0x1000, 0x2000, 0), (0x2000, 0, 0x4000), (0x4000, 0, 0x8000)] {
        if lo & bit != 0 {
            (new, hold) = (new | n, hold | h);
        }
    }
    let b = (0..4).filter(|k| i.held & (0x800 << k) != 0).fold(b, |b, k| b | 0x1000 << k);
    if new != 0 {
        if hi & 0x1000 != 0 {
            if b & new == 0 {
                return false;
            }
        } else if hi & 0x2000 != 0 {
            hold |= (new & 0xF) << 4 | (new & 0x3000) << 2;
            if b & new == 0 {
                return false;
            }
        } else if b & new != new {
            return false;
        }
    }
    b & hold == hold && b & up == up
}

/// The history's length (0x19DA70: 256 frames).
const HISTORY: usize = 256;

/// A 3 x 3 turn (rows).
pub type M3 = [[f32; 3]; 3];

/// The motion blend (0x253F30 -> 0x254390, used by the pose 0x1833D0 / 0x183170): mode +0xE74 (1 out of the last pose
/// after a switch, 2 toward a pending entry's move, 3 toward the end's move), weight +0xE98 of +0xE90 (4096 a frame),
/// the pelvis offset +0xE7C and the bones' differences (model +0x1AC); the last pose's local turns (+0x1A8) and pelvis
/// (+0xE60), and the move it showed (+0xE78).
#[derive(Clone, Debug, Default, PartialEq)]
struct Blend {
    mode: u8,
    w: i32,
    of: i32,
    pelvis: [f32; 3],
    delta: Vec<M3>,
    shown: Vec<M3>,
    shown_pelvis: [f32; 3],
    was: u32,
    /// The root's height a switch out of a move of +0x28 bit 27 dropped (the hips ease down from it).
    dropped: f32,
}

/// Bones of the 14 hurt spheres +0x39C (table 0x2B0A08); 0x1B47B0 lifts the head's 120 and the hips' 60.
const HURT_BONES: [usize; 14] = [20, 16, 12, 8, 19, 15, 11, 7, 3, 10, 6, 0, 18, 14];
/// Their radii (0x2B0A70[+0x42]).
/// Kuma (11) and Marduk (17) have their own (t4core16).
const HURT_RADII: [[i32; 14]; 4] = [
    [200, 200, 120, 120, 300, 300, 100, 100, 250, 300, 300, 200, 400, 400],
    [200, 200, 150, 150, 300, 300, 150, 150, 350, 300, 300, 500, 400, 400],
    [200, 200, 150, 150, 300, 300, 100, 100, 250, 300, 300, 400, 400, 400],
    [500; 14],
];
/// Bones of the 8 push-out spheres +0x4B4 (table 0x2B0990): head, arms, hips, knees, feet.
const PUSH_BONES: [usize; 8] = [3, 11, 7, 0, 19, 15, 20, 16];
/// Their radii by the character +0x42 (0x2B09B0: Kuma 11 and Marduk 17 their own, the others the first).
const PUSH_RADII: [[f32; 8]; 3] =
    [[240.0, 96.0, 96.0, 300.0, 120.0, 120.0, 120.0, 120.0], [400.0, 96.0, 96.0, 375.0, 120.0, 120.0, 120.0, 120.0], [300.0, 96.0, 96.0, 375.0, 120.0, 120.0, 120.0, 120.0]];

/// Which of the radii tables character `c` (+0x42) takes; 3: TEKKEN FORCE's soldier (character 20, +0x4C 6: hurt
/// radii all 500, 0x1AEDB0; push-out radii all 300, 0x1AED2C).
fn body_type(c: u16) -> usize {
    match c {
        11 => 1,
        17 => 2,
        20 => 3,
        _ => 0,
    }
}

/// The look-at's globals of player p (0x18B5E8; 0x18B410 clears them).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    /// The body's turn (gp-0x5000, radians from +0x7E), its target (gp-0x4FF8) and side (gp-0x4FF0).
    body: (f32, f32, u8),
    /// +0x78, the last posed body's absolute yaw (0x18C074).
    bearing: f32,
    /// The neck's (game bone 3) and the head's (4) yaw, pitch and side (gp-0x5028 / -0x5020 / -0x5018, gp-0x5040 /
    /// -0x5038 / -0x5030).
    head: [(f32, f32, u8); 2],
    /// Continuous neck and face aim for display only, saved with the fighter for replays.
    gaze: Option<[[f32; 2]; 2]>,
    /// How far the head looks, 0-6 (gp-0x5048).
    weight: i32,
    /// Game bone 2's y row: its yaw less +0x7E's integer (gp-0x4FE0: the PS2 subtracts it unconverted) and its pitch
    /// (gp-0x4FD0), and their steps from the frame before (gp-0x4FE8 / -0x4FD8).
    own: [f32; 2],
    step: [f32; 2],
}

/// An effect the fight asks for this frame (0x23CAF8(kind, at)): the kind (a row of table 0x322A80), the place (mm) and the
/// strike's direction (the attack's segment, last frame's point to this one; 0 for a move's effect at a bone).
/// [`Spark::DUST`] is 0x242458's six puffs on the floor under `at` (their kinds by the arena), [`Spark::ATTACK`] the
/// attacker's own effect (0x23C978: the other fighter's pictures and curves) at the place along the strike,
/// [`Spark::WALL`] 0x242628's six puffs about the hips `at` across the touched wall (its angle +0x290 in `dir[0]`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spark {
    pub kind: u8,
    pub at: [i32; 3],
    pub dir: [i32; 3],
    /// The hit test's (0x1A46D0: practice's level mark 0x1AC2C0 follows), not a move's effect.
    pub hit: bool,
}

impl Spark {
    pub const DUST: u8 = 0xFF;
    pub const ATTACK: u8 = 0xFE;
    pub const WALL: u8 = 0xFD;
    /// A move's effect 0xA8 (0x1AC720): practice's WALL HIT line.
    pub const WALL_HIT: u8 = 0xFC;
}

/// A mist particle (0x241160, updated by 0x240FD0): a segment from `start` (+0x20) to `tip` (+0x50), both moving by
/// `vel` (+0x40); `age` +0x84, `dur` +0x86; `live` its flag 0x10 (hits).
#[derive(Clone, Debug, Default, PartialEq)]
struct Mist {
    start: [f32; 3],
    tip: [f32; 3],
    vel: [f32; 3],
    age: i16,
    dur: i16,
    live: bool,
}

/// What a parry's or reversal's requirements read of the attacker (0x1B70EC..0x1B7540's s2): its hit level +0x154,
/// +0x189 (effect 0x4F: not to be parried), its bearing +0x80, its move's limb bytes +0x2C and number +0x14, its +0x152.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Att {
    level: u16,
    no_parry: bool,
    off: i16,
    limbs: u32,
    id: u32,
    dmg: u32,
}

/// A Tekken 4 fighter (the fighter struct, 0x2AA2C0 / + 0xF20): its move state and its body as the fight places it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fighter {
    /// Present only for cross-engine strikes; native fights keep their original force.
    pub(crate) crossover_impact: Option<crate::crossover::Impact>,
    /// A foreign blow's push turn off straight away (radians about +Y), for its reaction's pushback.
    pub(crate) crossover_turn: Option<f32>,
    /// The effects my hits and moves asked for this frame (drawn only: [`Spark`]).
    pub sparks: Vec<Spark>,
    /// The moves I entered (+0xD88: their +0x14, 0 where a chain broke; +0xD84 the newest) and the COMMAND LIST rows
    /// they named this frame ([`Names::matched`]: practice shows them, 0x1AAC20).
    said: ([u16; 16], usize),
    pub named: Vec<usize>,
    /// The move (+0x400) and its frame (+0xA8).
    pub mv: u32,
    /// It plays the opponent's list (+0xB8, [`MoveList::lent`]).
    pub borrowed: bool,
    pub frame: u32,
    /// The taken entry waiting for its frame (+0x328 / +0x334): destination, option, frame; the option an early end
    /// keeps for it (+0x178 = 3, 0x1A21B4) and whether my move ends by its end entry (+0x178: 3 early, 4 at the motion's
    /// end; only these set +0x199, 0x1A2260); the end entry's window while its list is walked early (gp-0x6AA4 /
    /// gp-0x6AA0, requirements 0x6B-0x6D).
    pend: Option<(u32, u32, u32)>,
    pend_end: Option<u32>,
    by_end: u8,
    early: Option<(u32, u32)>,
    /// The variables +0x2D6, +0x2D8, +0x2DA, +0x2DC, +0x2DE, +0x16A, +0x2E0 the effects set.
    var: [u16; 7],
    /// My attack hit this frame (+0x258), and whom this move already hit (+0x104: three kept, 0x1A4E08 / 0x1A4E50).
    hit: bool,
    /// +0x2AC. A damaging contact suppresses further contacts until
    /// the next move switch or four updates, whichever comes first.
    pub hit_lock: u8,
    done: [Option<u8>; 3],
    /// +0x174 with the defender's +0x175 guard excluded, until this move ends.
    landed: bool,
    ring: VecDeque<Input>,
    prev: u16,
    /// The distance to the opponent (+0x20C: hips to hips in x / z, mm).
    pub dist: f32,
    /// Root (x, z: +0, +8, mm), facing +0x0E (65536 a turn, 0 toward +z), the hips +0xE00, their copy before the pose
    /// +0x538, where the pose put track 0 (+0x14: x, z).
    pub root: [f32; 2],
    pub facing: u16,
    pub hips: [f32; 3],
    /// The body's turn +0x7E (the bones turn by it, the root's motion by the facing), where the opponent was seen
    /// +0x8A, the turn mode +0x182, its total so far, the frames left of +0x2C0 a frame (+0x2BE), the re-root on the
    /// hips at the pose (+0x198), the pose's track 0 (x, z, scaled) and tracks 0 + 1 (x, z: the motion's side).
    pub yaw: u16,
    seen: u16,
    /// +0x19E: on the screen's right (the side's mirrored entries, requirements 0x60-0x65).
    pub right: bool,
    turn: u8,
    turned: i16,
    turn_left: i16,
    turn_step: i16,
    reroot: bool,
    pub track0: [f32; 2],
    local: [f32; 2],
    before: [f32; 3],
    /// +0x14 (x, z): where the last pose put track 0.
    pub anchor: [f32; 2],
    /// The pose's places by game bone (0 the hips, g the file's g - 1), turned to the facing and moved to the root.
    bones: Vec<[f32; 3]>,
    spheres: [[f32; 4]; 8],
    hurt: [[i32; 3]; 14],
    /// The attack volumes +0x33C (a segment each: start x, y, z, end x, y, z) and how many are live (+0x26B).
    attack: [[i32; 6]; 2],
    live: usize,
    /// A move whose first volume end is 0x73 (Yoshimitsu's Poison Breath) hits with its mist instead (0x1C1318): the
    /// particles and their segments of this frame (0x1CE1E38 + 0x188 x player, up to 16).
    mist: Vec<Mist>,
    mist_segs: Vec<[i32; 6]>,
    /// Inside my move's counter-hit window +0x1D..+0x1E (+0x261).
    counter: bool,
    /// The reaction the hit chose (0x1A5F68 -> 0x1A2368: move, class +0x324) for each side +0x88, taken by my move step
    /// in the walk by the side 0x1A5660 gives there (after the push-out) as a pending entry, and the hit's reaction
    /// record (+0x338, block 0).
    react: Option<[Option<(u32, u32)>; 4]>,
    rec: Vec<u8>,
    /// Where the opponent is (+0x7C: from my hips to its hips, 65536 a turn).
    pub to: u16,
    /// My body's turn +0x20 (radians: +0x7E plus the yaw of the motion's root after the hand-off, 0x183500), which
    /// +0x80 measures from.
    turn20: f32,
    /// The pushback left (per frame, last first: +0x2AE frames of +0x2E8 plus +0x2B0 values of block 4) and its
    /// direction +0x2B2.
    pushback: Vec<f32>,
    /// The block 4 values of it left (+0x2B0), and repeated side reactions (0x1A0B48): their count +0x2CC, the frames
    /// they last +0x2CE and the last one's option +0x31E.
    push_values: usize,
    /// The block 3 record of the last pushback (+0x314) effect 0x7A hands to the opponent.
    push_rec: Option<u32>,
    sides: (u16, i16, u16),
    /// My move's damage +0x152: its hit record's at a switch (0x1A2AE0, 0 for a grab), the record's that hit at a hit
    /// (0x1A4538).
    /// shortcut: +0x288 (0x1A1AE0) in its place at a switch is left out
    dmg: u32,
    push_dir: u16,
    /// The direction the last hit or launch pushed me (+0x2B4: the walls' contact reads it; effect 0x74 turns only +0x2B2).
    pushed_to: u16,
    /// Homing (+0x172: 1 armed by an entry of class 7, 2 moving) and its velocity +0xD0 / +0xD4.
    homing: u8,
    /// +0x181: 1 by a launch's entry (class 0x2000, 0x1A3174), 2 by homing's move (0x1AF564), 0 by every switch
    /// (0x1A29DC): the pose (0x183840) leaves +0x14 and the root's matrix on the root, track 0 and the pelvis' x / z
    /// not added (1: its y neither) (ok_tekken4_converter ae2499a)
    rooted: u8,
    /// The opponent's +0x170 (its move's +0x08 bits 8-15 at the switch, 0x1A2B54).
    opp_kind: u32,
    /// Grounded foe with no takeoff frame (0x1B6420).
    opp_grounded: bool,
    vel: [i32; 2],
    /// Health +0x6BC (points; 16.16 on the PS2).
    pub health: i32,
    /// A Force soldier's spawn +0x16 (its entrance's number, requirement 0x84 by 0x25D010; u16::MAX none: -1).
    pub spawn: u16,
    /// Full health +0x6C0 (0x1972D8: [`HEALTH`] x the mode's percent; a Force soldier's its spawn's, 0x25F638).
    pub max_health: i32,
    /// The posture +0xC8 (the move's +0x04 at a switch, 0x1A2740) and the guard +0x156 it gives (bits 0x10 standing,
    /// 0x08 crouching: the attack's +0x154 bits it takes).
    c8: u32,
    guard: u16,
    /// +0x1A1: a player's (1; the practice dummy's by its setting, 0x1AC5B8): with it a move's +0x04 bit 0x100 keeps the
    /// guard (the stance's: guarding standing still).
    pub auto_guard: bool,
    /// Every game bone's matrix this pose (model +0x18C + 0x90 g: the helper points the volumes and 0xD7 take).
    mats: Vec<M>,
    /// The destination as the pending entry wrote it (+0x328: a move or 0x8000 | shortcut) and the one my move was
    /// entered by (+0x15C); the option word of that entry (+0x324).
    code: u32,
    came: u32,
    opt: u32,
    /// A throw's damage this frame (effects 0x22-0x24: kind +0x26C, amount +0x28A), I took a throw this frame (class
    /// 0x1800: the partner follows, 0x1A6BD8) and I am a throw's partner (+0x14C < 0: class 0x1C00).
    throw_dmg: (u8, u16),
    thrown: bool,
    /// A throw's count (+0x14C: 1, 2.. the thrower's moves, -1, -2.. the partner's), the opponent's root, anchor,
    /// facing, count and body's turn at the frame's start, and a thrower's drift (+0x2BC frames of x, z: 0x1AF820).
    pair: i16,
    opp_place: ([f32; 2], [f32; 2], u16, i16, u16, [u8; 2]),
    drift: (u16, [f32; 2]),
    /// The push-out moved me this frame (+0x6B0 not 0), and none this frame (+0x25E: the timed effect 0x56 with 0).
    pushed: bool,
    no_push: bool,
    /// I was hit (+0x173: until a move switch on a frame without a hit), hit this frame (+0x257 / +0x254).
    struck: bool,
    struck_now: bool,
    /// Moves entered by a class 0x2000 entry since the last switch without a hit (+0x15A: 40 % damage).
    juggle: u16,
    /// The opponent's hips at the frame's start, (+0xE0 / +0xE4, whole mm) where they were at my last switch, its side
    /// +0x88 and posture +0xC8.
    opp_hips: [f32; 3],
    mark: [i32; 2],
    /// This frame's move step switched to another motion (+0x25F, 0x1A2CE0), switched moves (the walls' re-walk) and
    /// the update's down bit (0x1AF308: +0xC8 |= 4 in a move of kind 14 from its +0x1D on, to the next switch).
    new_motion: bool,
    switched: bool,
    down: bool,
    /// My body's turn off the opponent (+0x80: +0x7E less +0x7C).
    off: i16,
    /// The move whose motion mine plays (effect 0x6E, 0x1C2534: move p's record takes a copy of my move's but its motion
    /// and becomes my move, +0xBC / +0xC0), to the next switch.
    motion: Option<u32>,
    /// The camera's mode +0x168 (effect 0xBD; a switch clears it, 0x1A2A48): its weights 0x31A1F0.
    view: u16,
    opp_side: u16,
    opp_state: u32,
    /// The opponent's move's first and last active frames (+0x30 / +0x31) and its frame +0x94; its entry class (+0x324 &
    /// 0x3C00, requirement 0x21), hit level (+0x154), move id (its +0x14) and +0x16A.
    opp_act: [u32; 3],
    /// Not to be parried (+0x189: effect 0x4F, cleared by a switch 0x1A2A40); the attacker while my list is walked for a
    /// parry (0x1A1AE0); a reversal's damage +0x288 (the attacker's +0x152 / 2 + 25), my +0x152 at the next switch.
    no_parry: bool,
    att: Option<Att>,
    reversal: u16,
    opp_class: u32,
    opp_level: u16,
    opp_id: u32,
    opp_16a: u16,
    opp_char: u16,
    /// Where the opponent is (+0x88 by 0x1A5660: 0 in front, 1, 2 behind, 3).
    side: u16,
    /// The root's height (+4) and the juggle (0x1B17C8): airborne +0x26F, a float +0x270 (its height +0x304), the speed
    /// up +0x2F0 and the fall so far +0x2EC (6 more a frame); the launch's speed up (+0x2F4) and away (+0x2F8).
    y: f32,
    air: bool,
    float: bool,
    vy: f32,
    fall: f32,
    float_y: f32,
    /// +0x300. The initial upward speed used in the landing prediction.
    float_start: f32,
    launched: (f32, f32),
    /// The last frame whose timed commands ran (+0x98), the move's time (+0x9C) and its value before (+0x9E).
    timed: u32,
    time: (u32, u32),
    /// The frames since the switch (+0xA2: 1 at a switch, one more each step: 0x1A2860).
    ticks: u32,
    /// The motion speed +0xCC (4096 a frame a step; 0x1000 at a switch, effects 0x6A / 0x6B) and what it sums: the frame
    /// +0xAC, the time +0xB4 and the motion's frame +0xB0 (0x1A281C, 0x1A28F0: the frame, time and +0x9A their whole
    /// part; +0x9A is 1 at a switch to another motion, else the frame: 0x1A42C8); the way the motion plays (+0x14A: -1
    /// backward from a class 0xC00 / 0x1000 switch, 0x1A3054 / 0x1A3074).
    speed: i32,
    clock: [i32; 3],
    dir: i32,
    /// The move to blend into (effect 0x70: +0xC4 = move p, +0x17C my frame then), its frame + 1 (+0x17A, effect 0x6F)
    /// and the blend's frames (+0x17B, 0x71); a switch clears +0xC4 and sets both to 1 (0x1A2A74..0x1A2A8C).
    other: (Option<(u32, u32)>, u16, u16),
    /// The look-at's state (0x18B5E8) and the opponent's game bone 3 it turns to.
    look: Look,
    opp_head: [f32; 3],
    /// The attack aim (0x187808's start, 0x1CE9400 + 0x70 p): per volume its offset, whether it runs and its limb; the
    /// frame it was taken; each limb's offset (0x1CE8DB0 + 0x310 p + 0x70 k + 0x50: the feet 0 / 1, the hands 2 / 3);
    /// the opponent's height for it ([`aim_height`]).
    aim: [([f32; 4], bool, usize); 2],
    aim_start: f32,
    limb_aim: [[f32; 4]; 4],
    opp_height: f32,
    /// My hit level +0x154 (the move's +0x08 at a switch, 0x1A2B60; effect 0x54), my hit guarded (the opponent's
    /// +0x256), my body type (+0x42's radii).
    level: u16,
    blocked: bool,
    body: usize,
    /// Frames I cannot guard (+0x2C8: effect 0x49; 0x1B0D10 counts it down, an unguarded hit ends it); I was hit on the
    /// strong side this frame (+0x25A), and the opponent was, out of its counter window (requirement 0x59).
    nog: u16,
    /// Frames an attacker's turn follows me (+0x2C6: effect 0x4A, counted down by the update 0x1B0860; Xiaoyu's Rain
    /// Dance 525 / 526 give 9), and the opponent's as my update reads it.
    evade: u16,
    opp_evade: u16,
    pub strong: bool,
    /// The record that hit me had a clean hit's requirement 0x18 (+0x32E, 0x1A4458).
    pub clean: bool,
    opp_strong: bool,
    /// The move effect 0x69 gives the opponent (0x1A1D28) and the effects on its variables (0x29-0x2B, 0x3E-0x45).
    gives: Option<u16>,
    gives_var: Vec<(u16, u16)>,
    /// What a launch reads: my hips' rise this frame (+0x644; +0x630 their height then), the rise of the attack volume
    /// that hit me (+0x690), the hit's damage (+0x286), the side shortcut last taken (+0x158) and whether the hit's
    /// record was the chain's counter-hit one (+0x32C).
    rise: f32,
    was_y: f32,
    swing: i32,
    struck_by: i16,
    /// The stun +0x2C2 and the recovery +0x2C4 (requirements 0x51 / 0x52: both 0 / not): set by the reactions' and the
    /// launch's switch (0x1A0DC0) and a throw partner's (0x1A0E20), counted down by the update (0x1B0A18).
    stun: i16,
    recover: i16,
    shortcut: u16,
    counter_rec: bool,
    /// The start frame +0x326 of a class 0x800 entry (effects 0x5D-0x62), the frames a launch holds my move at its
    /// +0x1F (+0x148: -1 from a switch).
    start: u16,
    hold: i16,
    /// The break presses (0x19DBE0): 1 (+0x268), 2 (+0x269), 1 + 2 (+0x26A), kept while +0x179 (a list tested them,
    /// until the next switch) and one is set.
    breaks: [bool; 3],
    latch: bool,
    blend: Blend,
    /// What the CPU reads besides (0x1C3D90): my move was entered on a hit (+0x176, = +0x257 at the switch, 0x1A2C94), a
    /// move's guard window (+0x17F: effect 0x47, a switch clears it, a class 0x1400 entry sets 1; while not 0 the update
    /// takes my state from the held direction, 0x1B0AD4), my attack at its last active frame without its hit
    /// (+0x259, 0x1A5EA8) and my attack's last frames before it is active (+0x267, 0x1B0A90).
    /// shortcut: +0x267's set by +0x18A is left out; upgrade with it
    reacting: bool,
    guard_win: u8,
    late: bool,
    landing: bool,
    /// The arena's walls ([`Fight::set_walls`]), the six body points' places last frame (+0x5B0), their contact bits
    /// this frame (+0x280.., requirements 0x6F-0x75), the touched wall's angle (+0x290) and what the walls moved the
    /// hips' point in the last pose (+0x650: 0x1B8F00 moves the root and the hips by it).
    walls: std::sync::Arc<[Wall]>,
    wall_last: Vec<[f32; 3]>,
    contact: [u8; 6],
    wall: u16,
    wall_off: [f32; 2],
    /// The breakable object each wall quad stands for ([`Fight::set_breaks`], `walls`' order), how head-on this pose's
    /// contacts came (+0x208, 0x1B8668), the objects my move already broke into (+0xE8 / +0xEC: 3 kept, a switch
    /// clears them), the damage my last hit took (+0x166), effect 0x5C's break at once (+0x192) and what this pose
    /// gave the objects (0x1B7AB0: object, frames).
    wall_brk: std::sync::Arc<[Option<usize>]>,
    head_on: f32,
    broke: Vec<usize>,
    took: u16,
    smash: bool,
    brk_hits: Vec<(usize, u32)>,
    /// The walls move me with my throw's partner (+0x188: set by each switch 0x1A2A2C, effect 0x4D), or with the
    /// opponent whatever the throw (+0x193: cleared by each switch 0x1A2A9C, effect 0x4E).
    with_pair: (bool, bool),
    /// The hands (0x184028; commands 0xAD-0xB0, 0x1C27E8): each hand's (left, right) finger turns as shown, the pose
    /// they blend to and the frames of the blend left (each frame 1 / n of the way).
    pub hand: [[[f32; 4]; 15]; 2],
    /// Native facial animation, kept with the replay snapshot.
    pub face: face::Face,
    hand_to: [(u8, u8); 2],
    /// My last 16 moves' ids (+0xD88: each switch's taken move +0x14, 0 without one; the newest at +0xD84), the
    /// COMMAND LIST row they last finished (+0x2D4, -1 none) and my costume (+0x48 & 3: Violet's rows of types 1 / 2).
    seen_moves: [u16; 16],
    seen_at: u8,
    pub row: i16,
    pub costume: u8,
    /// 0x187808's body on the floor: the arena's floor (fight space, mm: the camera events', [`Fight::step_lent`]), the
    /// limbs' springs (0x1CE8DB0 + 0x310 p + 0x70 k: the feet 0 / 1, the hands 2 / 3) and the ground record (0x1CE93D0 +
    /// 0x14 p: the body's drop and its speed; None until the first pose on a floor, gp-0x5738).
    floor: Option<std::sync::Arc<crate::Floor>>,
    springs: [Spring; 4],
    ground: Option<[f32; 2]>,
    /// The drop as the stage's height (0x1CE93D0 + 0x14 p +0), for the opponent's attack aim (TEKKEN FORCE only).
    pub drop: f32,
    /// In TEKKEN FORCE (0x25CB18: mode 9 and 0x1979A0 4).
    pub force: bool,
    /// +0x6D0. Round input phase, used by the wall transitions.
    pub input_phase: u32,
    /// +0x19D: the game plays it (TEKKEN FORCE's soldiers, its boss, a CPU's seat), as TEKKEN FORCE's requirements read it.
    pub cpu: bool,
    /// +0x27E: the frames ended with no health (0x1A6234, after the hits; 0 at placing, 0x19A2C0).
    pub lain: u16,
    /// The floor under my hips at my last pose (0x189D18): my bones, volumes and hurt spheres stand over it.
    base: f32,
    /// [`Self::base`] when the hips' copy `before` was taken (+0x538 holds the stage's height).
    before_base: f32,
    /// TEKKEN FORCE: 1P's pending foe's place, taken at a switch to a move without +0x28's 0x80000 (0x1A2E7C ->
    /// 0x1B3F90, before 0x1A5660 and the facing).
    pub foe_switch: Option<([f32; 3], OppPlace)>,
}

/// A limb's record of 0x187808 (0x1CE8DB0 + 0x310 p + 0x70 k): the spring offset +0x00 and its step +0x10, where its end
/// was last (+0x40 x / z, +0x44 its floor) and the toe's floor (+0x4C).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring {
    off: [f32; 4],
    vel: [f32; 4],
    last: [f32; 4],
    toe: f32,
}

/// The hands' poses at a fight's start and after command 0xB0: left 2, right 1.
const HANDS: [u8; 2] = [2, 1];

/// A wall quad of the arena (MHO, the pack's `t4_quads`: fight space, mm): its corners and outward normal.
pub type Wall = ([[f32; 3]; 4], [f32; 3]);

/// The game bones the walls hold off (0x2B0A40: the hips' root, the toes, the pelvis, a shoulder, the head) and their
/// radii (0x2B0A58).
const WALL_POINTS: [usize; 6] = [0, 20, 16, 12, 8, 3];
const WALL_RADII: [f32; 6] = [150.0, 150.0, 150.0, 150.0, 150.0, 225.0];

/// What a body point's wall test (0x1B86C8) found: the point put back out of the walls, its contact bits (+0x280 + k)
/// and the first wall it registered (+0x294: its normal's angle, 65536 a turn from +z toward +x).
struct WallHit {
    point: [f32; 3],
    bits: u8,
    wall: Option<u16>,
}

/// Body point `p` (radius `r`, at `last` a frame ago: +0x5B0) against `walls` (0x1B86C8 -> 0x1B7E28 per quad, again
/// while any moved it, 100 passes at most): a point that crossed a quad moved out by `r` (in x / z, at the height 100
/// whatever its own) between last frame and now, within the quad widened by `r`, goes back onto it 1 mm out. A contact
/// counts (0x1B8534) when the hips moved by the same are within the widened quad and the fighter heads into the wall
/// (`heading` - 0x8000 within 50 degrees of the normal): bits 1, 2, 4, 8 by the wall's angle to the body turn `yaw` in
/// quarters of [-5, 95], [85, 185], [175, 275], [265, 365] degrees. None: no wall moved it (ok_tekken4_converter's
/// `fight::wall_point`).
/// A contact raises `head_on` (+0x208) to 1.3 less the heading's angle off the wall / 9104, 1 at most (0x1B85FC);
/// the breakable objects (`brk`: each quad's) whose quads moved the point in a pass go to `touched` with `head_on` as
/// it was then (0x1B8924: 0x1B7AB0 after each object's quads).
/// shortcut: every quad is tested (the PS2 picks them by 0x1952B0 round the path first) and the lying fighter's test
/// (0x1B8C40) is left out, the hips' height is taken within the quad; upgrade with arenas that have them.
fn wall_point(
    walls: &[Wall],
    brk: &[Option<usize>],
    p: [f32; 3],
    last: [f32; 3],
    r: f32,
    hips: [f32; 3],
    yaw: u16,
    heading: u16,
    head_on: &mut f32,
    touched: &mut Vec<(usize, f32)>,
) -> Option<WallHit> {
    use std::f32::consts::TAU;
    let units = |a: f32| (a.rem_euclid(TAU) * 65535.0 / TAU) as i32 as i16;
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (mut out, mut hit) = (WallHit { point: p, bits: 0, wall: None }, false);
    for _ in 0..100 {
        let mut moved = false;
        // (the object whose quads come now, and whether they moved the point this pass)
        let mut object: (Option<usize>, bool) = (None, false);
        for (k, (q, normal)) in walls.iter().enumerate() {
            let rec = brk.get(k).copied().flatten();
            if rec != object.0 {
                if let (Some(o), true) = object {
                    touched.push((o, *head_on));
                }
                object = (rec, false);
            }
            let (now, was) = ([out.point[0], 100.0, out.point[2]], [last[0], 100.0, last[2]]);
            // (0x1B7E28) n into the wall; the quad moved out by r
            let len = (normal[0] * normal[0] + normal[2] * normal[2]).sqrt();
            if len == 0.0 {
                continue;
            }
            let n = [-normal[0] / len, 0.0, -normal[2] / len];
            let moved_q = q.map(|c| [c[0] - n[0] * r, c[1], c[2] - n[2] * r]);
            let plane = dot(n, moved_q[0]);
            let (d_now, d_was) = (plane - dot(n, now), plane - dot(n, was));
            if d_now * d_was > 0.0 || d_now > 0.0 {
                continue;
            }
            let path = [was[0] - now[0], 0.0, was[2] - now[2]];
            let pl = dot(path, path).sqrt();
            let onto = |v: [f32; 3]| {
                let t = plane - dot(n, v);
                [v[0] + n[0] * t, v[1], v[2] + n[2] * t]
            };
            let cross = if pl == 0.0 || dot(n, path) == 0.0 {
                onto(now)
            } else {
                let d = path.map(|v| v / pl);
                let t = (plane - dot(n, was)) / dot(n, d);
                [was[0] + d[0] * t, was[1], was[2] + d[2] * t]
            };
            // the quad widened by r from its box's middle in x / z
            let (lo, hi) = q.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(lo, hi), c| ([lo[0].min(c[0]), lo[1].min(c[2])], [hi[0].max(c[0]), hi[1].max(c[2])]));
            let mid = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
            let mut wide = moved_q;
            for (w, c) in wide.iter_mut().zip(q) {
                let (dx, dz) = (c[0] - mid[0], c[2] - mid[1]);
                let l = (dx * dx + dz * dz).sqrt();
                if l > 0.0 {
                    (w[0], w[2]) = (w[0] + dx / l * r, w[2] + dz / l * r);
                }
            }
            if !in_quad(&wide, n, cross) {
                continue;
            }
            let x = onto(now);
            let x = [x[0] - n[0], x[1], x[2] - n[2]];
            let delta = [x[0] - now[0], 0.0, x[2] - now[2]];
            // the angles (0x1B8228..): the wall's to my body turn, the normal's, and my heading's off it
            let side = (-i32::from(yaw as i16) - i32::from(units(normal[2].datan2(normal[0]))) - 0x2000) % 65535;
            let side = if side < 0 { side + 65535 } else { side };
            let wall = units((-normal[2]).datan2(normal[0])).wrapping_add(0x4000);
            let off = (heading.wrapping_sub(0x8000) as i16).wrapping_sub(wall);
            let off = if off < 0 { !off } else { off };
            // (the hips' height within the quad: the game's fighter heights always are (MHO's walls span +-5000 mm
            // of the arena's space); the fight's space lowers them by the start's floor, Parking Area's 4 m)
            let mid = (q.iter().map(|c| c[1]).fold(f32::MAX, f32::min) + q.iter().map(|c| c[1]).fold(f32::MIN, f32::max)) * 0.5;
            let inside = in_quad(&wide, n, [hips[0] + delta[0], mid, hips[2] + delta[2]]);
            if inside && (off as u16) < 0x2390 {
                let s = side as u32;
                let within = |lo: u32, w: u32| s.wrapping_sub(lo) < w;
                out.bits |= u8::from(!(0x4390..=0xFC6F).contains(&s)) | u8::from(within(0x3C71, 0x471F)) << 1 | u8::from(within(0x7C71, 0x471F)) << 2 | u8::from(!(0x390..=0xBC70).contains(&s)) << 3;
                out.wall.get_or_insert(wall as u16);
                *head_on = head_on.max((1.3 - off as f32 / 9104.0).min(1.0));
            }
            out.point = [x[0], out.point[1], x[2]];
            (moved, object.1) = (true, true);
        }
        if let (Some(o), true) = object {
            touched.push((o, *head_on));
        }
        hit |= moved;
        if !moved {
            break;
        }
    }
    hit.then_some(out)
}

/// Is `p` within quad `q` seen from its face (0x1B7770: turned so `n` is +z, every edge's cross product >= 0 in x / y)?
fn in_quad(q: &[[f32; 3]; 4], n: [f32; 3], p: [f32; 3]) -> bool {
    use std::f32::consts::PI;
    let a = n[2].datan2(n[0]) - PI / 2.0;
    let a = if a > PI {
        a - 2.0 * PI
    } else if a < -PI {
        a + 2.0 * PI
    } else {
        a
    };
    let (s, c) = a.dsin_cos();
    let flat = |v: [f32; 3]| [v[0] * c + v[2] * s, v[1]];
    let (q, p) = (q.map(flat), flat(p));
    q.iter().zip(q.iter().cycle().skip(1)).all(|(a, b)| (a[0] - b[0]) * (p[1] - b[1]) - (a[1] - b[1]) * (p[0] - b[0]) >= 0.0)
}

/// Full health (+0x6C0: 165 << 16, t4conv's fight_ui `max_hp`).
pub const HEALTH: i32 = 165;

impl Fighter {
    /// Sweep a guest throw's two roots through the arena together. The
    /// same translation must be used for the captured pose and the release.
    pub fn pair_correction(&self, before: [[f32; 3]; 2], after: [[f32; 3]; 2]) -> [f32; 2] {
        let mut d = [0.0; 2];
        for _ in 0..4 {
            let was = d;
            for (old, at) in before.into_iter().zip(after) {
                let next = [at[0] + d[0], at[1], at[2] + d[1]];
                if let Some(h) = wall_point(&self.walls, &[], next, old, WALL_RADII[0], at, 0, 0, &mut 0.0, &mut Vec::new()) {
                    d[0] += h.point[0] - next[0];
                    d[1] += h.point[2] - next[2];
                }
            }
            if was == d {
                break;
            }
        }
        d
    }

    /// The walls' quads I stand against now ([`Fight::set_walls`] less the broken objects').
    pub fn walls_len(&self) -> usize {
        self.walls.len()
    }

    /// Active collision geometry for the frame being drawn, including during replays.
    pub fn active_walls(&self) -> &[Wall] {
        &self.walls
    }

    /// `o`'s walls mine (a fighter made outside [`Fight`]'s two: Force's soldiers and co-op players).
    pub fn walls_of(&mut self, o: &Fighter) {
        (self.walls, self.wall_brk, self.wall_last) = (std::sync::Arc::clone(&o.walls), std::sync::Arc::clone(&o.wall_brk), Vec::new());
    }

    /// The camera's mode +0x168 (its event cameras' code).
    pub fn camera_code(&self) -> u16 {
        self.view
    }

    /// In the stance at its first frame, its root at `root` facing `facing`; `auto_guard` +0x1A1.
    pub fn new(l: &MoveList, root: [f32; 2], facing: u16, auto_guard: bool) -> Self {
        let c8 = l.word(l.stance(), 1).unwrap_or(0);
        let c8 = if c8 & 0x100 != 0 && !auto_guard { c8 & !0x18 } else { c8 };
        let mut f = Fighter {
            mv: l.stance(),
            frame: 1,
            dist: 900.0,
            root,
            facing,
            yaw: facing,
            seen: facing,
            health: HEALTH,
            max_health: HEALTH,
            spawn: u16::MAX,
            c8,
            auto_guard,
            time: (0, 1),
            ticks: 1,
            speed: 0x1000,
            clock: [0x1000; 3],
            dir: 1,
            other: (None, 1, 1),
            body: body_type(l.character),
            with_pair: (true, false),
            row: -1,
            // (in the stance as entered by its own end, +0x15C = its +0x10 [V PCSX2 s1_start: 1P's 0x8001])
            came: l.word(l.stance(), 4).unwrap_or(0) & 0xFFFF,
            ..Default::default()
        };
        f.pose(l);
        f.blend = Blend { was: f.mv, ..std::mem::take(&mut f.blend) };
        f.hand = HANDS.map(|p| hand_pose(l, p));
        f.face = face::Face::new(&l.faces, u32::from(l.character));
        f
    }

    /// Track 0 (x, z) of move `m` at sample `k`, and track 1's, by the model's percent.
    fn tracks(l: &MoveList, m: u32, k: u32) -> [f32; 4] {
        let fr = l.sample(m, k);
        [fr[0], fr[2], fr[3], fr[5]].map(|v| f32::from(v) * l.scale / 100.0)
    }

    /// The move whose motion I play: effect 0x6E's, else my move (the record +0xC0 points at).
    pub fn motion_move(&self) -> u32 {
        self.motion.unwrap_or(self.mv)
    }

    /// The game bones' matrices of the last pose (mm, the fight's frame; columns: x, y, z axes and the place).
    pub fn mats(&self) -> &[[[f32; 4]; 4]] {
        &self.mats
    }

    /// The game bones' matrices as drawn: [`Self::mats`] with each limb's attack aim reached by its two bones (0x187808:
    /// 0x1873B8's end plus the aim, 0x186D78 bending thigh and shin, upper and lower arm; the hand's and foot's turn kept).
    /// (the springs and the floor are in [`Self::mats`] already: [`Self::on_floor`])
    pub fn drawn_mats(&self, l: &MoveList) -> Vec<M> {
        self.posed_mats(l, false)
    }

    /// The visible head follows the opponent even when the move's turn flag is clear.
    /// Keep the collision pose, limb aim and wall probes on their original matrices.
    pub fn facing_mats(&self, l: &MoveList) -> Vec<M> {
        self.posed_mats(l, true)
    }

    fn posed_mats(&self, l: &MoveList, display: bool) -> Vec<M> {
        let mut parent = vec![None];
        parent.extend(l.skeleton.iter().enumerate().take(self.mats.len().saturating_sub(1)).map(|(i, b)| Some(b.0.filter(|&p| p < i).map_or(0, |p| p + 1))));
        let world = self.mats.clone();
        let local = (0..world.len()).map(|k| parent[k].and_then(|p| world.get(p)).map_or(world[k], |w| mul4(&inverse(w), &world[k]))).collect();
        let mut bones = Bones { local, world, parent, base: UNIT };
        let len = |g: usize| l.skeleton.get(g - 1).map_or(0.0, |b| b.1[0]);
        // (limbs 0-3: the feet under bone 13, bent as legs; the hands under 9 and 5)
        for (limb, top, up, bend, lens) in [(0, 14, 13, true, (15, 16)), (1, 18, 13, true, (15, 16)), (2, 6, 5, false, (7, 8)), (3, 10, 9, false, (7, 8))] {
            let aim = self.limb_aim[limb];
            let end = top + 2;
            if dot4(aim, aim) < 1.0 || end >= bones.world.len() {
                continue;
            }
            let old = bones.world(end);
            let target = [old[3][0] + aim[0], old[3][1] + aim[1], old[3][2] + aim[2], 1.0];
            let (mut a, mut b) = (bones.local(top), bones.local(top + 1));
            two_bone(&bones.world(up), &mut a, &mut b, target, bend, len(lens.0), len(lens.1));
            bones.set_local(top, a);
            bones.set_local(top + 1, b);
            bones.update(top);
            bones.update(top + 1);
            let mut f = bones.local(end);
            let inv = inverse(&bones.world(top + 1));
            for (o, r) in f.iter_mut().zip(old).take(3) {
                *o = apply(&inv, [r[0], r[1], r[2], 0.0]);
            }
            bones.set_local(end, f);
            for k in 0..bones.world.len() {
                bones.update(k);
            }
        }
        if let Some(angles) = self.look.gaze.filter(|_| display && self.health > 0) {
            for (g, [yaw, pitch]) in [3, 4].into_iter().zip(angles) {
                let mut m = head_turn(g, yaw, pitch);
                m[3] = bones.local(g)[3];
                bones.set_local(g, m);
            }
            // Carry the face, jaw and attached bones with the new pose. Leave unrelated
            // branches untouched, including the limb solutions above.
            for k in 3..bones.world.len() {
                let mut a = k;
                while a > 4 {
                    let Some(p) = bones.parent[a] else { break };
                    a = p;
                }
                if matches!(a, 3 | 4) {
                    bones.update(k);
                }
            }
        }
        bones.world
    }

    /// Track the current opponent's head (mm relative to this fighter's floor).
    /// This runs once per game step, before recording, never during drawing. The target
    /// can be on the ground or knocked out. Only the observer needs to be conscious.
    pub fn track_head(&mut self, target: Option<[f32; 3]>) {
        let old = self.look.gaze.take();
        let Some(target) = target.filter(|t| self.health > 0 && t.iter().all(|x| x.is_finite())) else { return };
        let [_, _, chest, neck, face, ..] = self.mats.as_slice() else { return };
        let mut parent = *chest;
        let mut angles = [[0.0; 2]; 2];
        // The neck shares the turn. Aim the face from the displaced head pivot,
        // so an opponent lying close to the feet still gets the right pitch.
        for (i, pivot) in [neck[3], apply(&inverse(neck), face[3])].into_iter().enumerate() {
            let at = if i == 0 { pivot } else { apply(&parent, pivot) };
            let d = [target[0] - at[0], target[1] - at[1], target[2] - at[2], 0.0];
            if dot3(d, d) < 1.0 {
                self.look.gaze = old;
                return;
            }
            let [x, y, z] = [0, 1, 2].map(|j| dot3(d, parent[j]));
            let horizontal = (y * y + z * z).sqrt();
            let previous = old.map(|a| a[i]);
            // Keep the side through the rear seam and the straight-down singularity.
            let last = previous.map_or(0.0, |a| a[0]);
            let mut yaw = if horizontal < 1.0 { last } else { z.datan2(y) };
            if yaw.abs() > 160f32.to_radians() && last.abs() > 0.01 {
                yaw = yaw.abs().copysign(last);
            }
            let pitch = (-x).datan2(horizontal);
            let share = if i == 0 { 0.5 } else { 1.0 };
            let clamp = |a: f32, low: f32, high: f32| (a * share).clamp(low.to_radians(), high.to_radians());
            let desired = [clamp(yaw, -40.0, 40.0), clamp(pitch, -32.5, 35.0)];
            let turn = previous.map_or(desired, |p| {
                let limit = 8f32.to_radians();
                [0, 1].map(|axis| p[axis] + ((desired[axis] - p[axis]) * 0.4).clamp(-limit, limit))
            });
            angles[i] = turn;
            if i == 0 {
                parent = mul4(chest, &head_turn(3, turn[0], turn[1]));
                parent[3] = at;
            }
        }
        self.look.gaze = Some(angles);
    }

    /// The floor's height under `p` (x, z) on `fl`: TEKKEN FORCE's the highest polygon there (0x189D18); VS and TAG
    /// BRAWL keep main's pick by height (unproven against PCSX2's VS; upgrade with a VS measurement on a floor's step).
    pub fn floor_at(&self, fl: &crate::Floor, p: crate::Vec3) -> f32 {
        if self.force {
            fl.top(p).unwrap_or(0.0)
        } else {
            fl.under(p, 0.0)
        }
    }

    /// Game bone `g`'s place (the hips if none).
    pub fn bone(&self, g: usize) -> [f32; 3] {
        self.bones.get(g).copied().unwrap_or(self.hips)
    }

    /// The float frame +0xA8 (0x1A2960: +0xAC / 4096, at most the motion's length).
    fn frame_f(&self, l: &MoveList) -> f32 {
        (self.clock[0] as f32 * (1.0 / 4096.0)).min(l.len(self.mv) as f32)
    }

    /// The pose (0x1833D0): the motion at +0xA8 - 1 (ok_tekken4_converter ae2499a) with the blend (0x253F30) on the pelvis and the bones' turns
    /// (0x183170), the look-at's body turn, the hips +0xE00 and +0x14 (the root plus track 0).
    /// The walls (0x1B8A10) hold the body off after the look-at ([`Fighter::hold_off`]).
    /// The body on the floor (0x187808) after the walls ([`Self::on_floor`]).
    pub fn pose(&mut self, l: &MoveList) {
        let (fr, turns) = l.sample_at(self.motion_move(), self.frame_f(l) - 1.0);
        let s = l.scale / 100.0;
        let t1 = [fr[3], fr[4], fr[5]].map(|v| v * s);
        self.local = [fr[0] + fr[3], fr[2] + fr[5]];
        // (re-rooted on the hips when the turn modes turned me: 0x183514 with +0x198): the move at the frame before
        // (+0xA8 - 1 - 1, at least 0), its tracks 0 + 1 and the blend's pelvis offset as far as it is shown, by the facing
        if std::mem::take(&mut self.reroot) {
            // (+0xA8 less +0xCC / 4096 less 1, at least 0: played backward, the frame after; ok_tekken4_converter b4ffc11)
            let (was, _) = l.sample_at(self.motion_move(), (self.frame_f(l) - self.speed as f32 / 4096.0 - 1.0).max(0.0));
            let b = &self.blend;
            let w = if b.mode != 0 && b.of > 0 { b.w as f32 / b.of as f32 } else { 0.0 };
            let t = [(was[0] + was[3]) * s + b.pelvis[0] * w, (was[2] + was[5]) * s + b.pelvis[2] * w];
            let t = turn(t, self.facing);
            self.root = [self.hips[0] - t[0], self.hips[2] - t[1]];
        }
        // (0x1834E8) +0x20: +0x7E and track 2's yaw (0x1844D8)
        self.turn20 = wrap_pi(angle(self.yaw) + Self::track2_yaw(l, self.motion_move(), self.frame.saturating_sub(1)));
        self.blend_step(l);
        self.blend.dropped = 0.0;
        let flags = l.word(self.mv, 10).unwrap_or(0);
        let opt = self.opt;
        let b = &mut self.blend;
        let on = b.mode != 0 && b.of > 0;
        // +0xE88: the share of the difference still shown (1 while a blend has no frames)
        let w = if on { b.w as f32 / b.of as f32 } else { 1.0 };
        if on && flags & 0x800_0000 != 0 {
            b.pelvis[1] = 0.0;
        } else if on && opt & 0x2_0000 != 0 {
            b.pelvis = [0.0; 3];
        }
        let mut pelvis = t1;
        if on {
            pelvis.iter_mut().zip(b.pelvis).for_each(|(p, o)| *p += o * w);
        }
        b.shown_pelvis = pelvis;
        let mut locals = locals_of(l, &turns, fr[6], flags & 0x8000_0000 != 0);
        if b.mode != 0 {
            for (r, d) in locals.iter_mut().zip(&b.delta).skip(1) {
                *r = if l.character == 20 { slerp3(r, d, w) } else { blend_turn(*r, *d, w) };
            }
        }
        // (0x183840) the root's matrix: the root, track 0 turned by the facing, the body by its turn +0x7E
        // its place the root plus the pelvis and track 0 turned, summed in the PS2's order on its FPU (+0x14: the root
        // and track 0; ok_tekken4_converter a34188b)
        self.track0 = [fr[0], fr[2]].map(|v| v * s);
        let (p, t, m, d) = (ps2::add, self.track0, ps2::mul, ps2::sub);
        let [ay, af] = [self.yaw, self.facing].map(ps2::angle);
        let ([cy, sy], [cf, sf]) = ([ps2::cos(ay), ps2::sin(ay)], [ps2::cos(af), ps2::sin(af)]);
        // (the game's z is ours negated)
        // (+0x181: on the root, track 0 and the pelvis' x / z not added, 1: its y neither)
        let (place, y, up) = if self.rooted != 0 {
            (self.root, self.y, if self.rooted == 1 { 0.0 } else { pelvis[1] })
        } else {
            let place =
                [p(self.root[0], p(p(p(m(pelvis[0], cy), m(t[0], cf)), m(-pelvis[2], sy)), m(-t[1], sf))), p(self.root[1], d(d(p(m(pelvis[0], sy), m(t[0], sf)), m(-pelvis[2], cy)), m(-t[1], cf)))];
            (place, fr[1] * s + self.y, pelvis[1])
        };
        self.anchor = if self.rooted != 0 { self.root } else { [p(self.root[0], p(m(t[0], cf), m(-t[1], sf))), p(self.root[1], d(m(t[0], sf), m(-t[1], cf)))] };
        let mut bones = game_bones(&l.skeleton, &locals, [0.0, up, 0.0], base(place, y, self.yaw));
        b.shown = locals;
        // (TEKKEN FORCE's soldier's pose 0x25B0xx has no look-at 0x18B5E8 and no limbs' aim)
        if l.character != 20 {
            self.look_body(l, &mut bones, flags);
            self.aim_step(l, y);
        }
        self.wall_off = self.hold_off(l, &bones);
        self.on_floor(l, &mut bones);
        self.bones = bones.world.iter().take(22).map(|m| [m[3][0], m[3][1], m[3][2]]).collect();
        self.hips = self.bone(0);
        self.mats = bones.world;
    }

    /// The body held off the walls (0x1B8A10 in the pose, before the floor): the six points ([`WALL_POINTS`]) of
    /// `bones` one by one against the walls ([`wall_point`]), each one's correction moving all six, until none moves
    /// (100 passes at most); the contact bits by point, the wall, the places kept for the next frame and what the hips'
    /// point moved (x, z: 0x1B8F00 moves the root and the hips by it after the poses). The heading is the body's turn
    /// while my move deals damage (+0x152, not a throw's partner nor a flying body, +0x170 10), else the pushback's
    /// direction +0x2B4.
    // (k < 6: the six points' arrays)
    #[allow(clippy::indexing_slicing)]
    fn hold_off(&mut self, l: &MoveList, bones: &Bones) -> [f32; 2] {
        (self.contact, self.head_on) = ([0; 6], 0.0);
        if self.walls.is_empty() {
            return [0.0; 2];
        }
        let at = |g: usize| bones.world.get(g).map_or([0.0; 3], |m| [m[3][0], m[3][1], m[3][2]]);
        // (TEKKEN FORCE's soldier, +0x4C 6: 0x1B8C40 at its pose's end tests only points 0 and 5, the others moved along;
        // its pool's bones by 0x1B5180 are ours' game bones)
        let soldier = l.character == 20;
        let start = WALL_POINTS.map(at);
        // (the first pose: no path to test yet)
        let Ok(last) = <[[f32; 3]; 6]>::try_from(self.wall_last.as_slice()) else {
            self.wall_last = start.to_vec();
            return [0.0; 2];
        };
        let damage = l.hit_record(self.mv, |c, p| self.test(l, c, p)).is_some_and(|h| h.0 & 0x3FFF != 0);
        // (+0x170 = 10, a flying body: the pushback's too)
        let flying = l.word(self.mv, 2).is_some_and(|w| w >> 8 & 0xFF == 0x0A);
        let heading = if damage && !self.thrown && !flying { self.yaw } else { self.pushed_to };
        let (walls, brk) = (std::sync::Arc::clone(&self.walls), std::sync::Arc::clone(&self.wall_brk));
        let (mut p, mut first) = (start, true);
        let mut touched = vec![];
        for _ in 0..100 {
            let mut moved = false;
            for k in (0..6).filter(|&k| !soldier || k == 0 || k == 5) {
                let h = wall_point(&walls, &brk, p[k], last[k], WALL_RADII[k], start[0], self.yaw, heading, &mut self.head_on, &mut touched);
                for (o, head_on) in touched.drain(..) {
                    if let Some(f) = self.wall_break(l, o, head_on) {
                        self.brk_hits.push((o, f));
                    }
                }
                let Some(h) = h else { continue };
                moved = true;
                self.contact[k] |= h.bits;
                if let Some(w) = h.wall.filter(|_| first) {
                    (self.wall, first) = (w, false);
                }
                let d = [h.point[0] - p[k][0], h.point[2] - p[k][2]];
                p.iter_mut().for_each(|q| (q[0], q[2]) = (q[0] + d[0], q[2] + d[1]));
            }
            if !moved {
                break;
            }
        }
        self.wall_last = p.to_vec();
        [p[0][0] - start[0][0], p[0][2] - start[0][2]]
    }

    /// The body on the arena's floor (0x187808 after the aim, ok_tekken4_converter `ik::State::run`): the body dropped
    /// onto the floor under its lowest points (the feet, hands and chest within 150 mm of the lowest; the root's in my
    /// counter window) with gravity (6.53 mm a frame faster) or eased 0.8 up, held 140 over the floor under the hips;
    /// each foot (with its toe and heel) and hand (|its x row's y| x 100 + 50 over it) kept on / above the floor by its
    /// two-bone limb (0x1873B8, 0x186D78) with a spring that gives 0.3 back a frame, the toes bent up a slope (0x188FE4).
    /// In a move of +0x28 bit 27 (in the air) the body is not dropped. Heights are the floor's less the floor under the
    /// hips (the fight's frame stands each fighter on that, as it is drawn).
    /// shortcut: the limbs' aim (`limb_aim`) is tested with the floor but left to [`Self::drawn_mats`] / [`Self::point`];
    /// the tilt while down, limbs 4 / 5 and the flag 0x400 floors are left out, as in the converter.
    // (k < 4, the limbs')
    #[allow(clippy::indexing_slicing)]
    fn on_floor(&mut self, l: &MoveList, bones: &mut Bones) {
        let Some(floor) = self.floor.clone() else { return };
        let v = |p: [f32; 4]| crate::Vec3::new(p[0], 0.0, p[2]);
        let place = |b: &Bones, k: usize| b.world(k)[3];
        let hips = place(bones, 0);
        // (the floor under the hips: the highest polygon there, 0x189D18)
        let base = self.floor_at(&floor, v(hips));
        self.base = base;
        if l.character == 20 {
            // (TEKKEN FORCE's soldier, 0x25AF88 in its pose 0x25B0xx in place of 0x187808: its height f0c+0x58 eased to
            // the floor under the hips f0c+0x60 (at least 0); in a move of +0x28 bit 27 set to it and not added; rising,
            // halfway a frame; falling, at 6.53 mm a frame faster (f0c+0x5C, gp-0x6D4C) to it at most)
            // shortcut: 0x1A9130's frozen frame (the height kept) and 0x197EC8 (set at once) are not read, false in a
            // stage's play as PCSX2 shows; upgrade when a frozen frame's soldier is traced.
            let fl = base.max(0.0);
            // (placed at its point's y + the floor there, 0x25AB28; the stages' points have y 0)
            // shortcut: 0x25A980's placing at 0 (by f0c+0x4C) is not read, none of stage 1's soldiers (PCSX2); upgrade with it.
            let g = self.ground.get_or_insert([fl, 0.0]);
            let up = if l.word(self.mv, 10).unwrap_or(0) & 0x800_0000 != 0 {
                g[0] = fl;
                0.0
            } else {
                if fl < g[0] {
                    g[1] -= 6.533_333_3;
                    if g[0] + g[1] < fl {
                        g[1] = fl - g[0];
                    }
                    g[0] += g[1];
                } else {
                    (g[0], g[1]) = (fl * 0.5 + g[0] * 0.5, 0.0);
                }
                g[0]
            };
            // (heights here are over the floor under the hips, which the drawing adds)
            bones.base[3][1] += up - base;
            for k in 0..bones.world.len() {
                bones.update(k);
            }
            return;
        }
        let under = |p: [f32; 4]| floor.top(v(p)).map_or(f32::MIN, |y| y - base);
        let len = |g: usize| l.skeleton.get(g - 1).map_or(0.0, |b| b.1[0]);
        let drop = if l.word(self.mv, 10).unwrap_or(0) & 0x800_0000 != 0 {
            0.0
        } else {
            let mut h = if self.counter {
                under([self.anchor[0], 0.0, self.anchor[1], 1.0])
            } else {
                let mut pts = [16, 20, 8, 12, 3].map(|k| place(bones, k));
                pts.sort_by(|a, b| a[1].total_cmp(&b[1]));
                let mut h = under(pts[0]);
                for p in &pts[1..4] {
                    if p[1] - pts[0][1] < 150.0 {
                        h = h.min(under(*p));
                    }
                }
                h
            };
            if h == f32::MIN {
                h = under(place(bones, 16));
                if h == f32::MIN {
                    h = under(place(bones, 20)).max(0.0);
                }
            }
            let g = self.ground.get_or_insert([h, 0.0]);
            if h < g[0] {
                g[1] -= 6.533_333_3;
                if g[0] + g[1] < h {
                    g[1] = h - g[0];
                }
                g[0] += g[1];
            } else {
                // (TEKKEN FORCE eases it halfway, 0x1887A8)
                (g[0], g[1]) = (if self.force { g[0] * 0.5 + h * 0.5 } else { g[0] * 0.2 + h * 0.8 }, 0.0);
            }
            let need = under(hips) - hips[1] + 140.0;
            if 0.0 < need && g[0] < need {
                (g[0], g[1]) = (need, -6.533_333_3);
            }
            g[0]
        };
        self.drop = if self.force { base + drop } else { 0.0 };
        bones.base[3][1] += drop;
        for k in 0..bones.world.len() {
            bones.update(k);
        }
        let turn_rows = |b: &mut Bones, k: usize, rows: M, of: M| {
            let mut m = b.local(k);
            let inv = inverse(&of);
            for (o, r) in m.iter_mut().zip(rows).take(3) {
                *o = apply(&inv, [r[0], r[1], r[2], 0.0]);
            }
            b.set_local(k, m);
        };
        // the legs: each foot (b16 / b20, toe b24 / b26, heel b23 / b25) on the floor by thigh and shin
        for (limb, (top, foot, toe, heel, next)) in [(14, 16, 24, 23, 17), (18, 20, 26, 25, 21)].into_iter().enumerate() {
            if bones.world.len() <= toe {
                continue;
            }
            let old = place(bones, foot);
            let mut p = old;
            if self.spring(limb, &mut p, place(bones, toe), Some(place(bones, heel)), 0.0, &under) {
                bones.world[foot][3] = p;
                let (mut a, mut b) = (bones.local(top), bones.local(top + 1));
                two_bone(&bones.world(13), &mut a, &mut b, p, true, len(15), len(16));
                bones.set_local(top, a);
                bones.set_local(top + 1, b);
                bones.update(top);
                bones.update(top + 1);
                let w = bones.world(foot);
                turn_rows(bones, foot, w, bones.world(top + 1));
                for k in [next, toe] {
                    let q = place(bones, k);
                    bones.world[k][3] = [q[0] - old[0] + p[0], q[1] - old[1] + p[1], q[2] - old[2] + p[2], q[3]];
                }
            }
            // the toe bent up where its point (120, 0, +-60 in the toe's frame) would go under the floor
            let mut tw = bones.world(toe);
            tw[3][1] += place(bones, foot)[1] - old[1];
            bones.world[toe] = tw;
            let mut q = apply(&tw, [120.0, 0.0, if limb == 0 { 60.0 } else { -60.0 }, 1.0]);
            let h = under(q);
            if q[1] < h {
                q[1] = h;
                let t = apply(&inverse(&tw), q);
                let a = (t[1] / -bones.world(foot)[0][1]).datan2((t[0] * t[0] + t[2] * t[2]).sqrt());
                let (s, c) = a.dsin_cos();
                let n = bones.local(next);
                bones.set_local(next, mul4(&n, &[[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]));
            }
        }
        // the arms: each hand (b8 / b12) kept over the floor
        for k in 1..13 {
            bones.update(k);
        }
        for (limb, top, hand) in [(3, 10, 12), (2, 6, 8)] {
            let clear = bones.world(hand)[0][1].abs() * 100.0 + 50.0;
            let mut p = place(bones, hand);
            if self.spring(limb, &mut p, place(bones, hand), None, clear, &under) {
                bones.world[hand][3] = p;
                let (mut a, mut b) = (bones.local(top), bones.local(top + 1));
                two_bone(&bones.world(top - 1), &mut a, &mut b, p, false, len(7), len(8));
                bones.set_local(top, a);
                bones.set_local(top + 1, b);
                bones.update(top);
                bones.update(top + 1);
                let w = bones.world(hand);
                turn_rows(bones, hand, w, bones.world(top + 1));
            }
        }
    }

    /// 0x1873B8: limb `k`'s end `p` (its toe / heel points `a`, `b`) moved by its spring and kept `clear` mm over the
    /// floor (`under`), its aim's place tested too; whether the end moved 1 mm or more (then `p` holds its new place).
    #[allow(clippy::indexing_slicing)]
    fn spring(&mut self, k: usize, p: &mut [f32; 4], a: [f32; 4], b: Option<[f32; 4]>, clear: f32, under: &dyn Fn([f32; 4]) -> f32) -> bool {
        let add = |x: [f32; 4], y: [f32; 4]| [x[0] + y[0], x[1] + y[1], x[2] + y[2], x[3] + y[3]];
        let aim = self.limb_aim[k];
        let s = &mut self.springs[k];
        let t = *p;
        let save = [t[0] + aim[0], t[1] + aim[1], t[2] + aim[2], t[3]];
        let mut q = add(save, s.off);
        let a = add(a, s.off);
        let mut b = b.map(|b| add(b, s.off));
        s.vel = scale4(s.off, -0.3);
        s.off = add(s.off, s.vel);
        let mut h = under(a) + clear;
        // (the end stayed within 10 mm and its floor moved more than 10 mm: the last floor is kept)
        let held = (q[0] - s.last[0]).powi(2) + (q[2] - s.last[2]).powi(2) < 100.0 && 10.0 < (h - s.last[1]).abs();
        if held {
            h = s.last[1];
        } else {
            (s.last[0], s.last[2], s.last[1]) = (q[0], q[2], h);
        }
        let back = |q: [f32; 4]| [(q[0] - save[0]) * 0.4, (q[1] - save[1]) * 0.4, (q[2] - save[2]) * 0.4, (q[3] - save[3]) * 0.4];
        if a[1] < h {
            q[1] += h - a[1];
            if let Some(b) = &mut b {
                b[1] += h - a[1];
            }
            s.vel[1] = 0.0;
            s.off = back(q);
        }
        if let Some(b) = b {
            let mut h2 = under(b) + clear;
            if held && 10.0 < (h2 - s.last[1]).abs() {
                h2 = s.toe;
            } else {
                s.toe = h2;
            }
            if b[1] < h2 {
                q[1] += h2 - b[1];
                s.vel[1] = 0.0;
                s.off = back(q);
            }
        }
        // (the aim is the drawn limbs' and the volumes' own)
        let q = [q[0] - aim[0], q[1] - aim[1], q[2] - aim[2], q[3]];
        if (t[0] - q[0]).powi(2) + (t[1] - q[1]).powi(2) + (t[2] - q[2]).powi(2) < 1.0 {
            return false;
        }
        *p = q;
        true
    }

    /// What breakable object `o`'s walls moving me give it (0x1B7AB0, `head_on` my +0x208 then): with my move's damage
    /// (+0x152) x 1.5 or my last hit's (+0x166), whichever is larger, 4 x that x `head_on`, less as my reaction goes on
    /// (frames 10-40: by (frame - 10) / 30), none while my own move is active; once a move for each object (+0xEC, 3
    /// kept). Effect 0x5C's break at once (+0x192) gives 100000 when the rest gives none. None: nothing given.
    /// shortcut: the log of its hits (0x1B7A30: +0x110) and the sound 0x700D (gp-0x6A9C) are left out; upgrade with them.
    fn wall_break(&mut self, l: &MoveList, o: usize, head_on: f32) -> Option<u32> {
        let at_once = self.smash.then_some(100_000);
        let d = ((self.dmg as f32 * 1.5) as i32).max(i32::from(self.took));
        if d == 0 || self.broke.contains(&o) {
            return at_once;
        }
        let frames = (d as f32 * 4.0 * head_on) as u32;
        let act = l.word(self.mv, 12).unwrap_or(0);
        let k = if self.took != 0 {
            (self.frame as f32 - 10.0) / 30.0
        } else if (act & 0xFF..=act >> 8 & 0xFF).contains(&self.frame) {
            1.0
        } else {
            0.0
        };
        if self.broke.len() < 3 {
            self.broke.push(o);
        }
        Some((frames as f32 * (1.0 - k.clamp(0.0, 1.0))) as u32)
    }

    /// The attack aim (0x187808's start, ok_tekken4_converter `ik::State::run`): the limbs' offsets fade (x 0.9); a move's
    /// first frames (+0x9C < 2) with active frames aim its volumes' end bones 8 / 12 / 16 / 20 (limbs 2 / 3 / 0 / 1, from
    /// bones 6 / 10 / 14 / 18) of a high level (+0x154 0x412 / 0x706 / 0x800) as the motion poses them at its last active
    /// frame - 1 (0x254918 / 0x254A28, on my anchor): turned about (v x up) by atan2(my height - the opponent's, 1200)
    /// within 30 degrees (gp-0x5068, each plus its drop: in TEKKEN FORCE mine the floor under that pose's root, 0x189D18,
    /// the opponent's [`Self::drop`]); the offset eased in to the first active frame (from 0 by a class
    /// 0x400 entry), held to the last, then 1 mm a frame out. `y`: the pose's height.
    /// shortcut: the drops (the floor under each, 0x1CE93D0) are the rules' floor 0 outside TEKKEN FORCE; upgrade with a VS measurement.
    fn aim_step(&mut self, l: &MoveList, y: f32) {
        for a in &mut self.limb_aim {
            *a = scale4(*a, 0.9);
        }
        let act = l.word(self.mv, 12).unwrap_or(0);
        let (first, last) = ((act & 0xFF) as u8, (act >> 8 & 0xFF) as u8);
        if first == 0 {
            self.aim[0].1 = false;
            self.aim[1].1 = false;
            return;
        }
        let class = self.opt & 0x3C00;
        let frame = self.frame as f32;
        let mut go = true;
        if self.frame < 2 {
            let fr = l.sample(self.motion_move(), u32::from(last).saturating_sub(1));
            let s = l.scale / 100.0;
            let pelvis = [fr[3], fr[4], fr[5]].map(|v| f32::from(v) * s);
            let flags = l.word(self.mv, 10).unwrap_or(0);
            let pose = game_bones(&l.skeleton, &locals(l, &fr, flags & 0x8000_0000 != 0), pelvis, base(self.anchor, y, self.yaw));
            let place = |k: usize| pose.world.get(k).map_or([0.0, 0.0, 0.0, 1.0], |m| m[3]);
            let vol = l.word(self.mv, 11).unwrap_or(0);
            // shortcut: VS's drops stay 0 (unproven against PCSX2's VS); upgrade with a VS measurement on a slope.
            let under = self.floor.as_ref().filter(|_| self.force).and_then(|f| f.top(crate::Vec3::new(place(0)[0], 0.0, place(0)[2]))).unwrap_or(0.0);
            let a = (aim_height(l) + under - self.opp_height).datan2(1200.0).clamp(-std::f32::consts::FRAC_PI_6, std::f32::consts::FRAC_PI_6);
            for (aim, end) in self.aim.iter_mut().zip([vol & 0xFF, vol >> 16 & 0xFF]) {
                let (from, limb) = match end {
                    12 => (10, 3),
                    8 => (6, 2),
                    16 => (14, 0),
                    20 => (18, 1),
                    _ => {
                        aim.1 = false;
                        continue;
                    }
                };
                if !matches!(self.level, 0x706 | 0x412 | 0x800) {
                    aim.1 = false;
                    continue;
                }
                self.aim_start = frame;
                let (tip, root) = (place(end as usize), place(from));
                let v = [tip[0] - root[0], tip[1] - root[1], tip[2] - root[2], 0.0];
                let len = dot3(v, v).sqrt();
                let v = normalize(v);
                let v = scale4(apply(&axis_turn(cross(v, [0.0, 1.0, 0.0, 0.0]), a), v), len);
                *aim = ([root[0] + v[0] - tip[0], root[1] + v[1] - tip[1], root[2] + v[2] - tip[2], 0.0], true, limb);
            }
            go = class == 0x400;
        }
        if !go {
            return;
        }
        let (first, last) = (f32::from(first), f32::from(last));
        for &(off, on, k) in &self.aim {
            let Some(a) = self.limb_aim.get_mut(k).filter(|_| on) else { continue };
            let lerp = |x: [f32; 4], y: [f32; 4], t: f32| [0, 1, 2, 3].map(|i| x[i] * t + y[i] * (1.0 - t));
            *a = if frame < first {
                if class == 0x400 {
                    lerp(off, [0.0; 4], frame / first)
                } else if 1e-5 < first - self.aim_start {
                    lerp(off, *a, (frame - self.aim_start) / (first - self.aim_start))
                } else {
                    off
                }
            } else if frame < last {
                off
            } else if 1.0 < dot3(*a, *a) {
                let n = normalize(*a);
                [a[0] - n[0], a[1] - n[1], a[2] - n[2], a[3] - n[3]]
            } else {
                [0.0; 4]
            };
        }
    }

    /// The look-at (0x18B5E8, in the pose before the walls; game modes 4-6, 8, 9, 0xE-0x10, 0x12-0x14, 0x18). The head
    /// looks while my move turns to the opponent (+0x28 bit 29, after its active frames and within 17 frames of +0x1C):
    /// at the opponent's game bone 3 turned 10 degrees up about my head's point (15 for characters 5, 7, 16), else ahead.
    /// The body (game bone 0) eases toward that point as seen from the pelvis (b13), relative to the pelvis' own turn
    /// (its y row, within 90 degrees of +0x7E), at 1/16 a frame while it looks too (b1's x row up within 45 degrees,
    /// within 7 frames of +0x1C), else back to +0x7E at 1/2; within +-30 degrees (0x1D44EE0); the side kept over +-160
    /// degrees; the legs keep the feet ([`turn_body`]). Then the neck (game bone 3, under b2) and the head (4, under 3)
    /// turn toward their points by a yaw and pitch each (+-40 degrees, -32.5 to 15), eased 1/8 (twice that while game
    /// bone 2's own step runs against it), the pitch held within 5 degrees while the head looks, and blended in by the
    /// weight / 6 (0x18B260 / 0x18B320).
    /// A knocked-out fighter stops tracking its opponent. The freeze gate 0x1A9130 and gp-0x4FC8 remain unverified. (TEKKEN FORCE's point is the melee's, 0x18B6C4.)
    fn look_body(&mut self, l: &MoveList, bones: &mut Bones, flags: u32) {
        use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};
        let me = angle(self.yaw);
        let lk = &mut self.look;
        // (0x18B7A0) game bone 2's own turn and its step
        let y2 = bones.world(2)[1];
        let own = [wrap_pi(y2[0].datan2(y2[2]) - f32::from(self.yaw as i16)), (-y2[1]).clamp(-1.0, 1.0).dasin()];
        lk.step = [wrap_pi(own[0] - lk.own[0]), wrap_pi(own[1] - lk.own[1])];
        lk.own = own;
        let act = l.word(self.mv, 12).unwrap_or(0);
        // (+0x1C: the motion's frames, which the loader writes over the file's byte; ok_tekken4_converter 6a01b6d)
        let (first, last, end) = (act & 0xFF, act >> 8 & 0xFF, l.len(self.mv));
        let f = self.frame;
        let looks = |late: i32| flags & 0x2000_0000 != 0 && (first == 0 || f >= last && f as i32 >= end as i32 - late);
        let head = self.health > 0 && looks(17);
        let at = self.health > 0 && looks(7) && bones.world(1)[0][1] >= FRAC_1_SQRT_2;
        // (0x18B734) my head's point: game bone 3 moved along b2's x by the head's length and helper 100's z, on b2 as
        // the frame before left it (the records' world matrices are refreshed only after, 0x182A28)
        let t3 = bones.local(3)[3];
        let ext = l.skeleton.get(3).map_or(0.0, |b| b.1[0]) + l.skeleton.get(99).map_or(0.0, |b| b.1[2]);
        let h = apply(&self.mats.get(2).copied().unwrap_or_else(|| bones.world(2)), [t3[0] + ext, t3[1], t3[2], 1.0]);
        let ahead = |m: M, v: [f32; 4]| apply(&[m[0], m[1], m[2], h], v);
        let points = if head {
            // (0x18BA5C) the opponent's b3 turned about my head's point, up about (it - head) x y (0x18B410: gp-0x5010)
            let o = self.opp_head;
            let d = [o[0] - h[0], o[1] - h[1], o[2] - h[2], 0.0];
            let a = if matches!(l.character, 5 | 7 | 16) { 15f32 } else { 10.0 }.to_radians();
            let d = apply(&axis_turn(normalize(cross(d, [0.0, 1.0, 0.0, 1.0])), a), d);
            let p = [h[0] + d[0], h[1] + d[1], h[2] + d[2], 1.0];
            lk.weight = (lk.weight + 1).min(6);
            [p, p]
        } else {
            // (0x18B9D0) 1000 mm along b3's y and b4's x from the head's point
            lk.weight = (lk.weight - 2).max(0);
            [ahead(bones.world(3), [0.0, 1000.0, 0.0, 1.0]), ahead(bones.world(4), [1000.0, 0.0, 0.0, 1.0])]
        };
        // the body: the pelvis' own turn, the target from the pelvis (2000 mm ahead along +0x7E when not looking)
        let pelvis = bones.world(13);
        let mut own = wrap_pi((-pelvis[1][0]).datan2(-pelvis[1][2]) - me);
        if own.abs() > FRAC_PI_2 {
            own = 0.0;
        }
        let (to, ease) = if at {
            let o = points[1];
            ((o[0] - pelvis[3][0]).datan2(o[2] - pelvis[3][2]) - me, 1.0 / 16.0)
        } else {
            (0.0, 0.5)
        };
        let mut a = wrap_pi(wrap_pi(to) - own);
        let side = |a: f32| match a {
            a if a < -2.7925268 => 4,
            a if a > 2.7925268 => 3,
            a if a > 0.0 => 1,
            _ => 2,
        };
        let s = side(a);
        if matches!((s, lk.body.2), (3, 4) | (4, 3)) {
            a = wrap_pi(lk.body.0 - own);
        }
        let lim = 30f32.to_radians();
        a = a.max(-lim - own).min(lim - own);
        lk.body.1 = wrap_pi(a + own);
        let was = wrap_pi(lk.body.0 - own);
        lk.body.0 = wrap_pi(was + (a - was) * ease + own);
        if s < 3 || lk.body.2 < 3 {
            lk.body.2 = s;
        }
        let len = |g: usize| l.skeleton.get(g - 1).map_or(0.0, |b| b.1[0]);
        lk.bearing = wrap_pi(me + lk.body.0);
        turn_body(bones, lk.body.0, len(15), len(16));
        // the neck and the head (0x18C0CC, 0x18C5FC), each in its parent's frame from the head's point
        let (aim, pitch_lim, dead) = (40f32.to_radians(), ((-32.5f32).to_radians(), 15f32.to_radians()), 5f32.to_radians());
        // (0x18C338) eased by 1/8, by 2/8 while b2's own step runs against the change and is the larger
        let eased = |new: f32, old: f32, step: f32| {
            let d = new - old;
            old + d * if step * d < 0.0 && d.abs() * 0.125 < step.abs() { 0.25 } else { 0.125 }
        };
        for (k, (g, p)) in [3, 4].into_iter().zip(points).enumerate() {
            let m = bones.world(g - 1);
            let d = [p[0] - h[0], p[1] - h[1], p[2] - h[2], 0.0];
            let v = [dot3(d, m[0]), dot3(d, m[1]), dot3(d, m[2])];
            let (old_yaw, old_pitch, old_side) = lk.head.get(k).copied().unwrap_or_default();
            let mut yaw = v[2].datan2(v[1]);
            let pitch = (-v[0]).datan2((v[2] * v[2] + v[1] * v[1]).sqrt());
            let s = side(yaw);
            let turn = if lk.weight <= 0 {
                (yaw, pitch)
            } else {
                if at && lk.body.1 * yaw < 0.0 {
                    yaw += lk.body.1 - lk.body.0;
                }
                let (mut yaw, mut pitch) = if matches!((s, old_side), (3, 4) | (4, 3)) { (old_yaw, old_pitch) } else { (yaw, pitch) };
                if s >= 3 {
                    pitch = 0.0;
                    if s == old_side {
                        yaw = if s == 3 { aim } else { -aim };
                    }
                }
                let yaw = eased(yaw.clamp(-aim, aim), old_yaw, lk.step[0]);
                if !(head && ((yaw - old_yaw).abs() > dead || (pitch - old_pitch).abs() < dead)) {
                    pitch = eased(pitch.clamp(pitch_lim.0, pitch_lim.1), old_pitch, lk.step[1]);
                } else {
                    pitch = old_pitch;
                }
                // (0x18B260 / 0x18B320) the bone's local turn toward rows (cp, sp cy, sp sy), (-sp, cp cy, cp sy),
                // (0, -sy, cy) by weight / 6; the head's rows in the order 1, 2, 0
                let r = head_turn(g, yaw, pitch);
                bones.set_local(g, slerp_turn(&bones.local(g), &r, lk.weight as f32 / 6.0));
                for b in 0..bones.world.len() {
                    bones.update(b);
                }
                (yaw, pitch)
            };
            if let Some(o) = lk.head.get_mut(k) {
                *o = (turn.0, turn.1, if s < 3 || old_side < 3 { s } else { old_side });
            }
        }
    }

    /// The blend's step in the pose (0x253F30): end the running one (mode 1 when its weight is out or I am hit, 2 / 3
    /// when it is in or the move may not blend), start one (0x254140 at a switch, 0x254218 toward the pending entry,
    /// 0x254330 near the motion's end) and take its differences (0x254390), else move the weight a frame (0x254840).
    /// shortcut: +0x25F, +0x257 and +0x15A (throws) are left out; upgrade with the throws.
    fn blend_step(&mut self, l: &MoveList) {
        let w = |m: u32, k: usize| {
            let (l, m) = resolve(l, m);
            l.word(m, k).unwrap_or(0)
        };
        let (flags, act) = (w(self.mv, 10), w(self.mv, 12));
        let (first, last, f) = ((act & 0xFF) as i32, (act >> 8 & 0xFF) as i32, self.frame as i32);
        let len = l.len(self.mv) as i32;
        // a1: no blend out of a switch; s1: no blend toward the next move
        let a1 = flags & 1 != 0 || self.struck || self.struck_now;
        let s1 = flags & 2 != 0 || self.opt & 0x4000 != 0 || first != 0 && f <= last || self.counter && self.struck || self.struck_now;
        let new_motion = self.new_motion;
        let b = &mut self.blend;
        match b.mode {
            1 if b.w <= 0 || a1 => b.mode = 0,
            // (0x25408C: toward the end's move, a new motion this frame ends it too)
            3 if new_motion => b.mode = 0,
            2 | 3 if b.w >= b.of || s1 => b.mode = 0,
            _ => {}
        }
        // 0x254140: N = the frames to the first active one (at most 16), or 4; at most the frames left
        let mut set = None;
        if !a1 && b.was != self.mv {
            let left = (len - f).max(0);
            let n = match (left, first) {
                (0, _) => 0,
                (_, 0) => 4,
                _ if f < first - 1 => (first - f - 1).min(16),
                _ => 0,
            };
            set = Some((1, n.min(left))).filter(|s| s.1 >= 2);
        }
        if set.is_none() && b.mode != 1 && !s1 && b.mode != 2 {
            // shortcut: outside TEKKEN FORCE an early end's pending move still blends (VS / brawl kept as main, unproven
            // against PCSX2's VS); upgrade with a VS measurement.
            if let Some((to, opt, pf)) = self.pend.filter(|p| f < p.2 as i32 && !(self.force && self.by_end == 3)) {
                // 0x254218: over the frames to the pending one (not an early end's, +0x178 3 [V PCSX2 r3_walk 351]),
                // none while my attack is live or when the next move starts inside its own
                let pf = pf as i32;
                let (dfirst, dlast) = ((w(to, 12) & 0xFF) as i32, (w(to, 12) >> 8 & 0xFF) as i32);
                let st = start_frame(opt, pf) + 1;
                let n = if last >= f || dfirst != 0 && dfirst <= st && st <= dlast { 0 } else { pf - f + 1 };
                set = Some((2, n));
            } else if let (Some(_), _, n) = self.other {
                // 0x2542E8: toward the move of effect 0x70 over +0x17B frames
                set = Some((4, i32::from(n)));
            } else if b.mode == 0 && self.pend.is_none() && len - f < 16 && len - f + 1 >= 2 {
                // 0x254330: over the frames left
                set = Some((3, len - f + 1));
            }
        }
        match set {
            Some((mode, n)) => self.blend_from(l, mode, n),
            None => {
                let b = &mut self.blend;
                match b.mode {
                    0 => (b.w, b.of) = (0, 0),
                    1 => b.w = if b.w > 0 { b.w - 4096 } else { b.w.max(0) },
                    2 | 3 => b.w = if b.w < b.of { b.w + 4096 } else { b.of },
                    _ => {}
                }
            }
        }
        self.blend.was = self.mv;
    }

    /// 0x254390: blend `mode` over `n` frames — 1 from the last pose to this move (the difference shown less a frame
    /// at once), 2 / 3 from this move at the pending frame (the motion's end) to the next move's start (weight from 0),
    /// 4 (as 2) from my frame at effect 0x70 to its move.
    fn blend_from(&mut self, l: &MoveList, mode: u8, n: i32) {
        // (a lent list's end or pending move may be the borrower's own: its stance after a reaction)
        let (mv, motion) = (self.mv, self.motion_move());
        let at = |m: u32, k: i32| {
            let (l, m) = resolve(l, m);
            let fr = l.sample(if m == mv { motion } else { m }, k.max(0) as u32);
            let keep = l.word(m, 10).unwrap_or(0) & 0x8000_0000 != 0;
            (locals(l, &fr, keep), [fr[3], fr[4], fr[5]].map(|v| f32::from(v) * l.scale / 100.0))
        };
        let (old, new, w) = match (mode, self.pend) {
            (1, _) => {
                let new = at(self.mv, self.frame as i32 - 1);
                let b = &self.blend;
                let old = (b.shown.clone(), b.shown_pelvis);
                // the pelvis from the shown one in the frame of the shown root's turn
                let p = root_turned(old.0.first().copied().unwrap_or_default(), new.1);
                // (out of a move of +0x28 bit 27 the root's height went to 0 at the switch: the hips ease down from it,
                // Christie's 1014 -> 1015 as PCSX2)
                // (TEKKEN FORCE's soldier drops at once [V PCSX2 mash 531: 936 -> 937, its hips 1625 -> 844])
                let dropped = if l.character == 20 { 0.0 } else { self.blend.dropped };
                self.blend.pelvis = [old.1[0] - p[0], old.1[1] - p[1] + dropped, old.1[2] - p[2]];
                (old, new, (n << 12) - 4096)
            }
            (2, Some((to, opt, pf))) => (at(self.mv, pf as i32), at(to, start_frame(opt, pf as i32)), 0),
            // (0x254498) from my frame at effect 0x70 + the blend's frames - 1 to that move's +0x17A - 1
            (4, _) => {
                let (Some((to, at_f)), to_f, _) = self.other else { return };
                (at(self.mv, (at_f as i32) + n - 1), at(to, i32::from(to_f) - 1), 0)
            }
            _ => {
                let end = l.dest(l.word(self.mv, 4).unwrap_or(0x8001) & 0xFFFF);
                (at(self.mv, l.len(self.mv) as i32), at(end, 0), 0)
            }
        };
        let sub = |a: &M3, b: &M3| -> M3 { [0, 1, 2].map(|i| [0, 1, 2].map(|j| a[i][j] - b[i][j])) };
        let b = &mut self.blend;
        if l.character == 20 {
            // (TEKKEN FORCE's soldier, 0x256FB0 / 0x25B590: the other pose's turns themselves, slerped toward)
            b.delta = if mode == 1 { old.0.clone() } else { new.0.clone() };
            if mode != 1 {
                let p = root_turned(old.0.first().copied().unwrap_or_default(), new.1);
                b.pelvis = [p[0] - old.1[0], p[1] - old.1[1], p[2] - old.1[2]];
            }
        } else if mode == 1 {
            b.delta = old.0.iter().zip(&new.0).map(|(o, n)| sub(o, n)).collect();
        } else {
            let p = root_turned(old.0.first().copied().unwrap_or_default(), new.1);
            b.pelvis = [p[0] - old.1[0], p[1] - old.1[1], p[2] - old.1[2]];
            b.delta = new.0.iter().zip(&old.0).map(|(n, o)| sub(n, o)).collect();
        }
        (b.mode, b.w, b.of) = (if mode == 4 { 2 } else { mode }, w, n << 12);
    }

    /// The move's attack volumes (+0x17D, 0x1A42A0: none without active frames +0x30, two with a second end bone
    /// +0x2E): (end bone, start bone or 0 = the end's place the frame before) from +0x2C.
    fn volumes(&self, l: &MoveList) -> Vec<(u8, u8)> {
        let [e0, s0, e1, s1] = l.word(self.mv, 11).unwrap_or(0).to_le_bytes();
        match l.word(self.mv, 12).unwrap_or(0) & 0xFF {
            0 => Vec::new(),
            _ if e1 != 0 => vec![(e0, s0), (e1, s1)],
            _ if e0 != 0 => vec![(e0, s0)],
            _ => Vec::new(),
        }
    }

    /// A bone's place as the volumes keep it (integers, toward zero). `last`: the point read before (bone 0 first):
    /// 0x6F and 0x72 on leave the pointer where it was. Bones 8, 12, 16, 20 are where 0x187808's hand and foot took
    /// them, by their limb's aim (the hands' and feet's IK reach it), then 0x1B4488 takes the aim's x / z back off when it
    /// points up, else on again: a point aimed up only rises.
    /// (the springs and the floor are in the bones already: [`Self::on_floor`])
    pub fn point(&self, l: &MoveList, b: u8, last: [i32; 3]) -> [i32; 3] {
        let place = |p: [f32; 3]| p.map(|v| v as i32);
        match b {
            8 | 12 | 16 | 20 => {
                let p = self.at(l, u16::from(b)).unwrap_or(self.hips);
                let a = self.limb_aim[match b {
                    8 => 2,
                    12 => 3,
                    16 => 0,
                    _ => 1,
                }];
                let ik = [p[0] + a[0], p[1] + a[1], p[2] + a[2]];
                let back = if a[1] > 0.0 { -1.0 } else { 1.0 };
                // (0x1B4488: the aim's x / z as integers)
                [ik[0] + back * (a[0] as i32) as f32, ik[1], ik[2] + back * (a[2] as i32) as f32].map(|v| v as i32)
            }
            // (game bones past the posed ones: helper points by their parent, e.g. Marduk's 801 ends on 0x6E by the head)
            _ if b < 0x6F => place(self.at(l, u16::from(b)).unwrap_or(self.hips)),
            // (0x1B47B0 with +0x40 = 4: +0x610 / +0x620 are Yoshimitsu's sword, (100, 0, 720) / (100, 0, 400) in game
            // bone 12's frame, tables 0x30C0B0 / 0x30C0C0; nobody else writes them)
            0x70 | 0x71 => self.mats.get(12).filter(|_| l.character == 4).map_or([0; 3], |m| {
                let p = apply(m, [100.0, 0.0, if b == 0x70 { 720.0 } else { 400.0 }, 1.0]);
                place([p[0], p[1], p[2]])
            }),
            _ => last,
        }
    }

    /// 0x1B45B8 (before the update): a one-bone volume starts where its bone was.
    fn start_points(&mut self, l: &MoveList) {
        let mut last = self.point(l, 0, [0; 3]);
        for (k, (e, s)) in self.volumes(l).into_iter().enumerate() {
            if s == 0 {
                last = self.point(l, e, last);
                if let Some(a) = self.attack.get_mut(k) {
                    a[..3].copy_from_slice(&last);
                }
            }
        }
    }

    /// 0x1B47B0 (after the pose): the volumes' ends (and two-bone starts), the hurt spheres, the push-out spheres.
    fn end_points(&mut self, l: &MoveList) {
        let mut last = self.point(l, 0, [0; 3]);
        for (k, (e, s)) in self.volumes(l).into_iter().enumerate() {
            let end = self.point(l, e, last);
            last = if s != 0 { self.point(l, s, end) } else { end };
            if let Some(a) = self.attack.get_mut(k) {
                a[3..].copy_from_slice(&end);
                if s != 0 {
                    a[..3].copy_from_slice(&last);
                }
            }
        }
        // (TEKKEN FORCE: the hurt and push-out spheres on the bones as 0x187808 left them, the limbs at their aim: both
        // read the model's pool +0xF08 -> +0x18C, 0x1B4A24 / 0x1B4AAC [V PCSX2 mash 304: 1P's kicking foot's +0x4B4 at
        // the aimed place])
        // shortcut: VS keeps the un-aimed bones (unproven against PCSX2's VS); upgrade with a VS measurement.
        let drawn = if self.force { self.drawn_mats(l) } else { Vec::new() };
        let at = |g: usize| drawn.get(g).map_or(self.bone(g), |m| [m[3][0], m[3][1], m[3][2]]);
        let hurt = HURT_BONES.map(|g| {
            let p = at(g).map(|v| v as i32);
            [
                p[0],
                p[1] + if g == 3 {
                    120
                } else if g == 0 {
                    60
                } else {
                    0
                },
                p[2],
            ]
        });
        let mut spheres = [[0.0; 4]; 8];
        for ((s, g), r) in spheres.iter_mut().zip(PUSH_BONES).zip(self.radii(l)) {
            let p = at(g);
            *s = [p[0], p[1], p[2], r];
        }
        (self.hurt, self.spheres) = (hurt, spheres);
    }

    /// The push-out radii by the move's +0x32 (0x1AE870; body type 0), then (0x1AEC74) a move with active frames leaves
    /// out the arms' spheres (1, 2), else I leave out the feet's (6, 7) while hit (+0x173) or in my counter window
    /// (+0x261) with the hips not falling (+0x644), and the knees' and feet's (4-7) in a move of +0x28 bit 4.
    fn radii(&self, l: &MoveList) -> [f32; 8] {
        if self.body == 3 {
            return [300.0; 8];
        }
        let mut r = self.move_radii(l);
        let out: &[usize] = if l.word(self.mv, 12).unwrap_or(0) & 0xFF != 0 {
            &[1, 2]
        } else if self.struck || self.counter && self.rise >= 0.0 {
            &[6, 7]
        } else if l.word(self.mv, 10).unwrap_or(0) & 0x10 != 0 {
            &[4, 5, 6, 7]
        } else {
            &[]
        };
        for &k in out {
            if let Some(r) = r.get_mut(k) {
                *r = 0.0;
            }
        }
        r
    }

    fn move_radii(&self, l: &MoveList) -> [f32; 8] {
        let base = PUSH_RADII[body_type(l.character)];
        let a = l.word(self.mv, 12).unwrap_or(0);
        let w = a >> 16;
        let some = |f: &dyn Fn(usize, f32) -> f32| {
            let mut r = base;
            r.iter_mut().enumerate().for_each(|(k, r)| *r = f(k, *r));
            r
        };
        match w & 0xF {
            0 => {
                let (first, last, f) = ((a & 0xFF) as i32, (a >> 8 & 0xFF) as i32, self.frame as i32);
                // bit 12: the spheres of bits 4-11 are left out only from 8 frames before the active ones to the last
                let gate = w & 0x1000 == 0 || first == 0 || first - 8 < f && f < last;
                some(&|k, r| if gate && w >> (k + 4) & 1 != 0 { 0.0 } else { r })
            }
            1 => some(&|k, r| if k == 0 || k == 3 { r } else { 1.0 }),
            2 => [1.0; 8],
            3 => base.map(|r| r * 0.5),
            4 => [0.0; 8],
            5 | 6 => some(&|k, r| if k == 0 || k == 3 { r * 0.5 } else { 1.0 }),
            7 => some(&|k, r| match k {
                0 => r + 60.0,
                4.. => 1.0,
                _ => r,
            }),
            8 => base.map(|r| r + 100.0),
            9 => some(&|k, r| if k == 0 { r + 60.0 } else { 0.0 }),
            _ => base,
        }
    }

    /// The update 0x1AF3E0: where the opponent at `opp` (its hips the frame began with) is, the hit flag cleared, the
    /// live volumes (+0x26B) and the counter window (+0x261) of this frame, homing (+0x172), the move's own movement
    /// (+0x16), the pushback (+0x2BC), the juggle's height (0x1AFB20), then the hips' copy and the pose.
    fn update(&mut self, l: &MoveList, opp: [f32; 3]) {
        // (0x1B1138 / 0x1B12C0: no face for TEKKEN FORCE's soldier, +0x4C)
        if l.character != 20 {
            self.face.step(&l.faces, self.speed as f32 / 4096.0);
        }
        if self.mv == l.stance() && !self.air && self.pushback.is_empty() {
            (self.crossover_impact, self.crossover_turn) = (None, None);
        }
        let off = self.look(l, opp);
        let from = l.word(self.mv, 7).unwrap_or(0) >> 8 & 0xFF;
        self.down |= self.state() >> 11 & 0x1F == 14 && from != 0 && self.frame >= from;
        let to = self.to;
        let a = l.word(self.mv, 12).unwrap_or(0);
        let w = l.word(self.mv, 7).unwrap_or(0);
        let f = self.frame;
        self.nog = self.nog.saturating_sub(1);
        self.hit_lock = self.hit_lock.saturating_sub(1);
        (self.hit, self.blocked) = (false, false);
        // (+0x267: my attack's +0x152 damage (its hit record's, a grab's 0) from its first active frame - 3)
        let first = (a & 0xFF) as i32;
        let dealing = l.hit_record(self.mv, |c, p| self.test(l, c, p)).is_some_and(|h| h.0 & 0x3FFF != 0 && h.0 >> 14 != 1);
        self.landing = dealing && (if first >= 3 { first - 3 } else { 1 }..=first).contains(&(f as i32));
        self.live = if a & 0xFF != 0 && (a & 0xFF..=a >> 8 & 0xFF).contains(&f) { self.volumes(l).len() } else { 0 };
        // (0x1B0A18) the recovery counts down (0 on a hit), then the stun while the recovery is under 31
        if self.recover != 0 {
            self.recover = if self.struck_now { 0 } else { (self.recover - 1).max(0) };
        }
        if self.recover < 31 && self.stun != 0 {
            self.stun = (self.stun - 1).max(0);
        }
        // (0x1B0998 -> 0x1B0DB4) a fall's landing: at my move's +0x1E (not frame 1), no launch hold (+0x148 -1), not
        // homing (+0x181 2), hit (+0x173) not by side shortcut 5 (+0x158), my move of kind 14 or down: +0x263, dust at
        // my hips (0x242458)
        // shortcut: its gate 0x2167A0(0x40, side) (on for a plugged pad, 0x216248) is taken as on and the camera's
        // shake 0x216E78 is left out
        let kind = self.state() >> 11 & 0x1F;
        if f != 1 && f == w >> 16 & 0xFF && self.hold == -1 && self.rooted != 2 && self.struck && self.shortcut != 5 && (kind == 14 || self.state() & 4 != 0) {
            self.sparks.push(Spark { kind: Spark::DUST, at: [self.hips[0] as i32, 0, self.hips[2] as i32], ..Spark::default() });
        }
        // (0x1B095C: +0x261 is set after the turn, 0x1AFBD0, which reads the frame before's; always with +0x15A)
        let counter = self.juggle != 0 || (w >> 8 & 0xFF..=w >> 16 & 0xFF).contains(&f);
        // 0x1B0B8C (+0x17F 0): a move of +0x28 bit 8 guards by the held direction, back (or neutral with +0x1A1)
        // standing, down-back (or down) crouching; the guard +0x156 none in the counter window or with the back to the
        // opponent (+0x82 >= 0x4000)
        // (0x1B0AD4) with +0x17F my state by the held direction +0x6CC: back 0x4072, down-back 0x5029 / 0x4832 by the
        // opponent's +0x170, down / down-forward 0x5822, else the move's +0x04 as a signed half (3: 0x1052 / 0x2821 by the
        // opponent's +0x170); a state of bit 8 does not guard unless +0x1A1 (ok_tekken4_converter 3695f7f)
        if self.guard_win != 0 {
            let held = self.ring.back().map_or(0, |i| i.held);
            self.c8 = if self.guard_win == 3 {
                if matches!(self.opp_kind, 2 | 3) {
                    0x1052
                } else {
                    0x2821
                }
            } else if held & 0x10 != 0 {
                0x4072
            } else if held & 2 != 0 {
                if self.opp_kind == 1 {
                    0x5029
                } else {
                    0x4832
                }
            } else if held & 0xC != 0 {
                0x5822
            } else {
                let st = (l.word(self.mv, 1).unwrap_or(0) as i16) as u32;
                if st & 0x100 != 0 && !self.auto_guard {
                    st & !0x18
                } else {
                    st
                }
            };
        } else if l.word(self.mv, 10).unwrap_or(0) & 8 != 0 {
            let held = self.ring.back().map_or(0, |i| i.held);
            let (stand, crouch) = if self.auto_guard { (0x30, 6) } else { (0x10, 2) };
            if held & stand != 0 {
                self.c8 = 0x1052;
            } else if held & crouch != 0 {
                self.c8 = 0x3029;
            }
        }
        let fo = self.facing.wrapping_sub(self.to) as i16;
        let back = if fo < 0 { -i32::from(fo) - 1 } else { i32::from(fo) } >= 0x4000;
        self.guard = if counter || back { 0 } else { (self.c8 & 0x18) as u16 };
        let (start, end) = (w >> 8 & 0xFF, w >> 16 & 0xFF);
        // homing (0x1AF450): from +0x1D, (the distance up to 3072, less 500) over the frames left to +0x1E, toward the
        // opponent; at +0x1E the root goes to the hips
        if self.homing == 1 && f >= start {
            let left = end.wrapping_sub(f) as i32;
            let s = ((self.dist.min(3072.0) as i32) - 500).checked_div(if left == 0 { 1 } else { left }).unwrap_or(0);
            let (sn, cs) = angle(self.to).dsin_cos();
            (self.homing, self.vel, self.rooted) = (2, [(s as f32 * sn) as i32, (s as f32 * cs) as i32], 2);
        } else if self.homing == 2 {
            self.root = [self.root[0] + self.vel[0] as f32, self.root[1] + self.vel[1] as f32];
            if f >= end {
                (self.root, self.homing, self.vel) = ([self.hips[0], self.hips[2]], 0, [0; 2]);
            }
        }
        // the move's own movement +0x16 (1/256 mm a frame, negative forward) from +0x1D - 1 to +0x1E
        let speed = (l.word(self.mv, 5).unwrap_or(0) >> 16) as i16;
        if speed != 0 && start != 0 && (start - 1..=end).contains(&f) {
            let (sn, cs) = angle(self.facing).dsin_cos();
            let v = f32::from(speed) / 256.0;
            self.root = [self.root[0] - sn * v, self.root[1] - cs * v];
        }
        // a thrower's drift (0x1AF820: +0x2BC frames, root and hips)
        if self.drift.0 > 0 {
            let v = self.drift.1;
            self.drift.0 -= 1;
            self.root = [self.root[0] + v[0], self.root[1] + v[1]];
            self.hips = [self.hips[0] + v[0], self.hips[1], self.hips[2] + v[1]];
        }
        // +0x2BE frames of +0x2C0 on the body's turn (0x1AF8D0)
        if self.turn_left != 0 {
            self.turn_left -= 1;
            self.yaw = self.yaw.wrapping_add(self.turn_step as u16);
            // (a thrower's first throw move: the facing with it)
            if self.pair == 1 {
                self.facing = self.yaw;
            }
        }
        // the pushback along +0x2B2 (0x1AF9E0), root and hips
        // (0x1AFA30: while block 4's values run, 40 n + 10 more after n repeated side reactions)
        let side = if self.push_values > 0 && self.sides.0 > 0 { 40.0 * f32::from(self.sides.0) + 10.0 } else { 0.0 };
        self.push_values = self.push_values.saturating_sub(1);
        if let Some(v) = self.pushback.pop().map(|v| v + side).filter(|&v| v != 0.0) {
            let v = self.crossover_impact.as_mut().map_or(v, |impact| impact.step(v));
            let (s, c) = angle(self.push_dir).dsin_cos();
            self.root = [self.root[0] + v * s, self.root[1] + v * c];
            self.hips = [self.hips[0] + v * s, self.hips[1], self.hips[2] + v * c];
        }
        // airborne (0x1AFB20): a float rises by its speed, 6 less each frame, from +0x304; else the root by the speed
        // less the fall, 6 more each frame; on the ground (height 0) both end
        if self.air {
            if self.float {
                self.vy -= 6.0;
                self.float_y = (self.float_y + self.vy).max(0.0);
                self.y = self.float_y;
            } else {
                self.fall += 6.0;
                self.y -= self.fall - self.vy;
            }
            if self.y <= 0.0 {
                (self.y, self.air, self.float) = (0.0, false, false);
            }
        }
        self.turn_body(l, to, off);
        self.evade = self.evade.saturating_sub(1);
        self.counter = counter;
        // (0x1B0D5C) repeated side reactions end with my counter window or their frames
        self.sides.1 = if counter { 0 } else { (self.sides.1 - 1).max(0) };
        if self.sides.1 == 0 {
            self.sides.0 = 0;
        }
        (self.before, self.before_base) = (self.hips, self.base);
        self.pose(l);
    }

    /// The body's turn by its mode +0x182 (0x1AFBD0; `to` = +0x7C, `off` = +0x82; ok_tekken4_converter's `turn_body`,
    /// checked against PCSX2): 0 keeps it on the facing; 1 turns both to where the opponent was seen, 2-6 the body to
    /// the opponent (5, 6 away), 4 to it, each by the frames to the first active one at most some degrees a frame and
    /// a total, then 7: every 5 frames of the active ones a turn to where it was seen over the next ones (0x1B014C); 8
    /// (a guarded reaction) toward it by the counter window's end; 9 (the stance's class 0xF) a share of the way to
    /// where it was seen; 11 (sidesteps, 0x1B0478) and 14-25 (sidewalks, 0x1B0534..) the facing too, re-rooted.
    /// An attack before its motion's frame 9 against an opponent with +0x2C6 turns over the frames to its first active
    /// one instead (mode 13), mode 4 not at all.
    /// shortcut: the CPU's mode 9 and the pivot on bone +0x160 are left out.
    fn turn_body(&mut self, l: &MoveList, to: u16, off: i16) {
        let a = l.word(self.mv, 12).unwrap_or(0);
        let (first, last, f) = ((a & 0xFF) as i32, (a >> 8 & 0xFF) as i32, self.frame as i32);
        // (+0x9A: the frame in this motion, 0x1B00A8 / 0x1B02C0)
        let k = self.clock[2] / 0x1000;
        let len = l.motion(self.mv).map_or(0, |m| m.frames) as i32;
        let deg = |d: i32| (d * 0xFFFF / 360) as i16;
        let n = |k: i32| if k > 0 { k } else { 1 };
        // 0x1AEF88: what is left of the total `max` when this frame's `s` would pass it
        let (yaw, turned) = (self.yaw, self.turned);
        let left = |s: i16, max: i32| {
            let (t, a) = (i32::from(turned).abs(), i32::from(s).abs());
            (t + a > max).then(|| if s >= 0 { (max - t) as i16 } else { (t - max) as i16 })
        };
        let toward = |target: u16, k: i32, cap: i16| ((i32::from(target.wrapping_sub(yaw) as i16) / k) as i16).clamp(-cap, cap);
        // (the side the motion goes, tracks 0 + 1)
        let side = (self.local[0].datan2(self.local[1]) * 10430.378) as i32 as i16;
        match self.turn {
            0 | 26.. => self.yaw = self.facing,
            // (0x1B0374) beyond 1200 mm the facing turns toward where the opponent's hips were at my switch (+0xE0 /
            // +0xE4; the other way when that is more than 90 degrees off) by frame / the motion's length of the way, 8
            // degrees at most, the body with it; re-rooted on the hips
            10 if self.dist >= 1200.0 => {
                let (dx, dz) = (self.mark[0] - self.hips[0] as i32, self.mark[1] - self.hips[2] as i32);
                let mut t = ((dx as f32).datan2(dz as f32) * 10430.378) as i32 as i16;
                let o = self.facing.wrapping_sub(t as u16) as i16;
                if (if o < 0 { -i32::from(o) - 1 } else { i32::from(o) }) >= 0x4000 {
                    t = t.wrapping_sub(i16::MIN);
                }
                let d = i32::from(t.wrapping_sub(self.facing as i16)) * f / n(len);
                self.facing = self.facing.wrapping_add((d as i16).clamp(-0x5B0, 0x5B0) as u16);
                (self.yaw, self.reroot) = (self.facing, true);
            }
            10 => {}
            // (re-rooted unless the step took another motion this frame: +0x25F)
            14..=25 => {
                let m = self.turn - 14;
                let k = match m % 6 {
                    5 => 50000 / (self.dist as i32 + 5000),
                    i => [40, 30, 20, 10, 5].get(usize::from(i)).copied().unwrap_or(5),
                };
                let target = if m < 6 { to } else { to.wrapping_sub(if side > -1 { 0x71C } else { 0xF8E4 }) };
                self.facing = self.facing.wrapping_add((i32::from(target.wrapping_sub(self.facing) as i16) / k.max(1)) as u16);
                self.yaw = self.facing;
                self.reroot |= !self.new_motion;
            }
            // shortcut: character +0x42 = 7's 10 degrees the other way at side 2 is left out
            11 if f <= len => {
                let t = if side < 0 { -0x11C7 } else { 0x11C7 };
                self.facing = self.seen.wrapping_sub((t * f / n(len)) as u16);
                self.yaw = self.yaw.wrapping_add((i32::from(self.facing.wrapping_sub(yaw) as i16) / 5) as u16);
                self.reroot = true;
            }
            1 => {
                let mut s = toward(self.seen, n(first + 1 - f), 0x1555);
                if let Some(l) = left(s, 0x7FFF) {
                    (s, self.turn) = (l, 7);
                }
                self.turned = self.turned.wrapping_add(s);
                self.yaw = self.yaw.wrapping_add(s as u16);
                self.facing = self.yaw;
                if f >= first {
                    self.turn = 7;
                }
            }
            // (0x1AFCA0) an attack (+0x17D) before its motion's frame 9 against an opponent with +0x2C6: the body turns
            // to it over the frames to the first active one, 14 degrees a frame at most (+0x2BE / +0x2C0), mode 13
            2 | 3 | 5 | 6 if self.opp_evade != 0 && !self.volumes(l).is_empty() && k < 9 => {
                let target = if matches!(self.turn, 5 | 6) { to.wrapping_add(0x8000) } else { to };
                self.turn_left = (first - f).max(1) as i16;
                self.turn_step = (target.wrapping_sub(yaw) as i16 / self.turn_left).clamp(-0x9F4, 0x9F4);
                self.turn = 13;
            }
            // (0x1B0034) mode 4 does not turn then
            4 if self.opp_evade != 0 && !self.volumes(l).is_empty() => {}
            2..=6 if self.turn != 4 || self.turn_left == 0 => {
                let target = if matches!(self.turn, 5 | 6) { to.wrapping_add(0x8000) } else { to };
                let d = |near: i32, far: i32| {
                    if self.counter {
                        1
                    } else if k < 8 {
                        near
                    } else {
                        far
                    }
                };
                let (mut s, max) = if self.turn == 4 {
                    (toward(target, n(first + 1 - f), deg(d(2, 3))), 0xE38)
                } else {
                    let cap = if matches!(self.turn, 3 | 6) { deg(d(3, 14)) >> 1 } else { deg(d(3, 14)) };
                    (toward(target, n(first + 1 - f), cap), 0x5555)
                };
                if let Some(l) = left(s, max) {
                    (s, self.turn) = (l, 7);
                }
                self.turned = self.turned.wrapping_add(s);
                self.yaw = self.yaw.wrapping_add(s as u16);
                if f >= first {
                    self.turn = 7;
                }
            }
            9 => {
                // (0x1B028C, a human's) k / 8 of the way to where the opponent was seen, k the motion's frame +0x9A up to
                // 8 (Christie's 122 -> 335 at 74: 1), at most 10 degrees
                let s = (i32::from(self.seen.wrapping_sub(yaw) as i16) * k.clamp(0, 8) / 8).clamp(-0x71C, 0x71C);
                self.yaw = self.yaw.wrapping_add(s as u16);
            }
            8 => {
                // (0x1B023C) toward +0x8A by frame / the counter window's end (+0x1E, else the motion's +0x1C, which the
                // loader writes: the file's byte is 0), 5 degrees at most, until then
                let end = match l.word(self.mv, 7).unwrap_or(0) >> 16 & 0xFF {
                    0 => l.len(self.mv) as i32,
                    e => e as i32,
                };
                if f <= end {
                    let s = (i32::from(self.seen.wrapping_sub(yaw) as i16) * f / end.max(1)).clamp(-0x38E, 0x38E);
                    self.yaw = self.yaw.wrapping_add(s as u16);
                }
            }
            7 => {
                // an attack's turn stops after its active frames (outside its counter window)
                let w = l.word(self.mv, 7).unwrap_or(0);
                if first != 0 && w >> 8 & 0xFF != 0 && !self.counter && f >= last {
                    (self.turn_left, self.turn_step) = (0, 0);
                } else if f > first && (f - first) % 5 == 0 && off < 0x5556 {
                    self.turn_left = if len - f < 6 { 5 } else { (len - f) as i16 };
                    if self.turn_left < 0 {
                        self.turn_left = 0;
                    } else {
                        self.turn_step = toward(self.seen, i32::from(self.turn_left.max(1)), 0x222);
                    }
                }
            }
            _ => {}
        }
    }

    /// The posture +0xC8 (the move's +0x04: 2 standing, 4 down, 0x200 airborne).
    fn state(&self) -> u32 {
        self.c8 | if self.down { 4 } else { 0 }
    }

    fn body(&self) -> Body {
        Body { spheres: self.spheres, before: self.before, root: self.root, facing: self.facing }
    }

    /// The way from my hips to `to` crosses a wall (0x1B9E78: the walls round the way, 0x1B9960).
    pub fn blocked(&self, to: [f32; 3]) -> bool {
        self.walls.iter().any(|w| cpu::crosses(w, self.hips, to))
    }

    /// My move entered by its own end destination (+0x15C = move +0x10).
    pub fn settled(&self, l: &MoveList) -> bool {
        self.came == l.word(self.mv, 4).unwrap_or(0) & 0xFFFF
    }

    /// Hit this frame (its reaction still to come).
    pub fn struck_now(&self) -> bool {
        self.struck_now
    }

    /// A new damaging motion eligible for the attack voice (0x22697c).
    pub fn voice_attack(&self, l: &MoveList) -> bool {
        self.new_motion && self.dmg != 0 && self.pair == 0 && l.word(self.mv, 2).unwrap_or(0) >> 8 & 255 != 10
    }

    /// My hit level +0x154 (0x412 high, 0x217 mid, 0x10F low).
    pub fn level(&self) -> u16 {
        self.level
    }

    /// My move on from frame `f` (its frame clocks +0xAC / +0x9A with it): a trace's first frame of the stance.
    pub fn at_frame(&mut self, f: u32) {
        self.frame = f;
        (self.clock[0], self.clock[2]) = (f as i32 * 0x1000, f as i32 * 0x1000);
    }

    /// Into round move `m` (an intro, win or loss move of the round's flow, 0x1BC888) at its first frame, nothing
    /// pending.
    pub fn play(&mut self, l: &MoveList, m: u32) {
        (self.pend, self.pend_end, self.by_end, self.react, self.borrowed) = (None, None, 0, None, false);
        self.enter(l, l, m, 0, 1);
        self.pose(l);
    }

    /// In shortcut 0 as TEKKEN FORCE places a soldier (0x25F298 -> 0x19A3E0): its eyes' draws, its frame-1 entries
    /// walked at once (they pick the entrance by the spawn, requirement 0x84) and no blend from the pose before.
    pub fn place_in(&mut self, l: &MoveList, rand: &mut cpu::Rand) {
        self.face.place(rand);
        let m = l.alias(0);
        self.play(l, m);
        if let Some((to, ..)) = self.walk(l, m, 1) {
            self.play(l, to);
        }
        self.blend.mode = 0;
    }

    /// Moved by `d` (x, z, mm): its root, hips and bones.
    pub fn shift(&mut self, d: [f32; 2]) {
        self.root = [self.root[0] + d[0], self.root[1] + d[1]];
        self.anchor = [self.anchor[0] + d[0], self.anchor[1] + d[1]];
        self.hips = [self.hips[0] + d[0], self.hips[1], self.hips[2] + d[1]];
        self.bones.iter_mut().for_each(|b| (b[0], b[2]) = (b[0] + d[0], b[2] + d[1]));
        self.mats.iter_mut().for_each(|m| (m[3][0], m[3][2]) = (m[3][0] + d[0], m[3][2] + d[1]));
    }

    /// The body moved `dy` up (mm): a copy put on another floor's level (TEKKEN FORCE's camera frames its pair over
    /// the floor at 0, as the fight camera's frame).
    pub fn lift(&mut self, dy: f32) {
        self.hips[1] += dy;
        self.bones.iter_mut().for_each(|b| b[1] += dy);
        self.mats.iter_mut().for_each(|m| m[3][1] += dy);
    }

    /// The yaw of move `m`'s track 2 at frame `f` - 1 (0x1A0ED8: 0x184A98 turns X by channel 6, Y by 7, then about the
    /// result's z row by 8; 0x1844D8 atan2(-m02, m00)).
    /// shortcut: +0x4C (1-5, 7: 0) is always 0 here; upgrade with +0x4C
    fn track2_yaw(l: &MoveList, m: u32, f: u32) -> f32 {
        let fr = l.sample(m, f.max(1) - 1);
        let r = rot_of([fr[6], fr[7], fr[8]]);
        (-r[2][0]).datan2(r[0][0])
    }

    /// Enter move `to` at `frame` by an entry of option word `opt` (0x1A2740): backward from the end (classes 0xC00 /
    /// 0x1000), turned round (option bit 15, +0x199), the body by the motions' track 2 (0x1A0ED8), the facing by its bits
    /// 6-9 (0x1A3308, throws 0x240 / 0x2C0), the root by [`switch_root`] (a throw's by the opponent), a launch (class
    /// 0x2000), the root's height, the turn mode by its class (0x1A3A40), the class's pushback.
    /// A wall transition takes both angles from the contacted quad (+0x290).
    /// `was`: the list my move is in (a lent reaction's leaving into my own reads the reaction's words there).
    /// 0x1B26B0: move number `id` entered (0: a chain broke; a 0 over a 0 is kept once) and the rows of my own list
    /// it names.
    fn say(&mut self, l: &MoveList, id: u16) {
        let own = l.home.as_deref().unwrap_or(l);
        let (said, at) = &mut self.said;
        let prev = said[*at % 16];
        if prev != 0 {
            *at = (*at + 1) % 16;
        }
        said[*at % 16] = id;
        if prev != 0 || id != 0 {
            let named = own.moves.names.matched(&own.moves.numbers, said, *at, prev, own.character);
            self.named.extend(named);
        }
    }

    fn enter(&mut self, was: &MoveList, l: &MoveList, to: u32, opt: u32, frame: u32) {
        let (l, to) = self.home(l, to);
        // (0x1A2E94: the move switched to, its +0x14)
        self.say(l, (l.word(to, 5).unwrap_or(0) & 0xFFFF) as u16);
        let (old, old_motion) = (self.mv, self.motion_move());
        if l.character != 20 {
            self.face.enter(l.word(to, 10).unwrap_or(0), l.word(to, 1).unwrap_or(0));
        }
        self.motion = None;
        // (0x1A4288) a switch clears the pending entry +0x334, the motion's end's too: one waiting for a later frame of
        // the old move does not fire in the new one
        self.pend = None;
        // (0x1A2AB8: a reversal's +0x288 instead of the hit record's; 0x1A2A40 clears +0x189)
        self.dmg = if self.reversal != 0 { u32::from(self.reversal) } else { l.hit_record(to, |c, p| self.test(l, c, p)).map_or(0, |h| if h.0 >> 14 == 1 { 0 } else { h.0 & 0x3FFF }) };
        self.no_parry = false;
        self.hit_lock = 0;
        self.landed = false;
        // (0x1A3054 / 0x1A3074) class 0xC00 plays the move backward from its end, 0x1000 from my frame - 1
        let (frame, dir) = match opt & 0x3C00 {
            0xC00 => (l.len(to).max(1), -1),
            0x1000 => (self.frame.saturating_sub(1).max(1), -1),
            _ => (frame, 1),
        };
        let tracks = Self::tracks(l, to, frame.saturating_sub(2));
        let by_end = std::mem::take(&mut self.by_end);
        // the re-root at the pose (+0x198, 0x183514) takes the hips less the blend's pelvis offset
        let b = &self.blend;
        let off = if b.mode != 0 && b.of > 0 { b.pelvis.map(|v| v * b.w as f32 / b.of as f32) } else { [0.0; 3] };
        // (class 0x400 taken by a move's early end, +0x178 = 3, keeps track 0 as class 0 does: no re-root at the pose)
        let class0 = if opt & 0x3C00 == 0x400 && by_end == 3 { opt & !0x3C00 } else { opt };
        let reroot = class0 & 0x1_0000 == 0 && matches!(class0 & 0x3C00, 0x400 | 0xC00 | 0x1000);
        let off = if reroot { turn([off[0], off[2]], self.facing) } else { [0.0; 2] };
        let hips = [self.hips[0] - off[0], self.hips[2] - off[1]];
        // (0x1A2CE8) option bit 15 (+0x331) turns me round; leaving a move of +0x28 bit 30 by its end (+0x199: 0x1A2260 /
        // 0x1A2330) the body turns back by its +0x12 and the facing with it, unless into class 0x1C00
        // (+0x20 turned with them: 0x1A2D18 / 0x1A2E0C)
        if opt & 0x8000 != 0 {
            (self.yaw, self.facing) = (self.yaw.wrapping_sub(0x8000), self.facing.wrapping_sub(0x8000));
            self.turn20 = wrap_pi(self.turn20 + std::f32::consts::PI);
        }
        let back = matches!(by_end, 3 | 4) && was.word(old, 10).unwrap_or(0) & 0x4000_0000 != 0;
        if back && opt & 0x3C00 != 0x1C00 {
            let t = (was.word(old, 4).unwrap_or(0) >> 16) as u16;
            self.yaw = self.yaw.wrapping_sub(t);
            self.facing = self.yaw;
            self.turn20 = wrap_pi(self.turn20 - wrap_pi(f32::from(t as i16) * std::f32::consts::TAU / 65535.0));
        }
        // (0x1A2E7C: TEKKEN FORCE's 1P takes its pending foe first [V PCSX2 mash 284: the facing toward the new one])
        if let Some(p) = self.foe_switch.take().filter(|_| self.pair == 0 && l.word(to, 10).unwrap_or(0) & 0x80000 == 0) {
            (self.opp_hips, self.opp_place) = p;
        }
        // (0x1A2E88) where the opponent is, again (0x1A5660) from the body those turned: +0x8A behind me after a turn round
        self.look(l, self.opp_hips);
        // (0x1A3238 -> 0x1A0ED8) the body turns by the old motion's track 2 yaw at the old frame - 1 less the new one's at
        // frame - 2, unless class 0x240 / 0x2C0, +0x199 or the new move's +0x28 & 0x200
        if !matches!(opt & 0x3C0, 0x240 | 0x2C0) && !back && l.word(to, 10).unwrap_or(0) & 0x200 == 0 {
            // (wrapped into 0..2 pi, 65535 a turn)
            let tau = std::f32::consts::TAU;
            let d = (Self::track2_yaw(was, old_motion, self.frame) - Self::track2_yaw(l, to, frame.saturating_sub(1))).rem_euclid(tau);
            self.yaw = self.yaw.wrapping_add((d * 65535.0 / tau) as i32 as u16);
        }
        // the facing by the option's bits 6-9 (0x1A3308), before the root
        let off = self.yaw.wrapping_sub(self.to) as i16;
        let (flags, o_facing, o_pair) = (l.word(to, 10).unwrap_or(0), self.opp_place.2, self.opp_place.3);
        let off = if off < 0 { -off - 1 } else { off };
        match opt & 0x3C0 {
            0x40 => self.facing = self.yaw,
            0x80 => (self.facing, self.yaw) = (self.to, self.to),
            0xC0 => self.facing = self.to,
            0x100 => self.facing = if off < 0x4FA4 { self.to } else { self.seen },
            0x140 => (self.facing, self.yaw) = (self.seen, self.seen),
            0x180 => self.facing = self.seen,
            // 0x1A340C / 0x1A348C take the last pose's bearing, before any
            // change of facing on this step. Only the first also turns the body.
            0x1C0 | 0x200 => {
                let a = self.look.bearing;
                let a = if a < 0.0 { a + std::f32::consts::TAU } else { a };
                self.facing = (a * 65536.0 / std::f32::consts::TAU) as i32 as u16;
                if opt & 0x3C0 == 0x1C0 {
                    self.yaw = self.facing;
                }
            }
            0x280 => (self.facing, self.yaw) = (self.wall, self.wall),
            // a throw's (0x1A3508): the first turns to the opponent by its side, or both to the opponent's facing with
            // +0x28 bit 7; a partner and a later one of bit 6 take the opponent's facing
            0x240 if self.pair == 0 => {
                let side = [0, 0xC000, 0x8000, 0x4000].get(usize::from(self.opp_side)).copied().unwrap_or(0);
                self.yaw = self.to.wrapping_add(side);
                self.facing = if flags & 0x80 != 0 { o_facing } else { self.yaw };
                self.yaw = self.facing;
            }
            0x240 if self.pair < 0 || flags & 0x40 != 0 => (self.facing, self.yaw) = (o_facing, o_facing),
            // a throw's partner (0x1A35AC): turned round at the throw's start, or by the old move's +0x12 in a move of +0x28
            // bit 6
            0x2C0 if self.pair == 0 || o_pair == 0 || self.pair > 0 => {
                self.yaw = self.yaw.wrapping_sub(0x8000);
                self.facing = self.yaw;
            }
            0x2C0 if flags & 0x40 != 0 => {
                self.yaw = self.yaw.wrapping_sub((was.word(old, 4).unwrap_or(0) >> 16) as u16);
                self.facing = self.yaw;
            }
            _ => {}
        }
        // (0x1A3994) a partner already (+0x14C < 0) of a throw still going (the opponent's +0x14C) keeps its root into
        // class 0x1C00 unless the new move has +0x28 bit 6 or the old one bit 8; the others clear +0x2BC
        let chain = opt & 0x3C00 == 0x1C00 && self.pair < 0 && o_pair != 0;
        if opt & 0x3C00 == 0x1C00 && !chain {
            self.drift.0 = 0;
        }
        if !chain || flags & 0x40 != 0 || was.word(old, 10).unwrap_or(0) & 0x100 != 0 {
            self.root = switch_root(class0, self.root, self.anchor, hips, tracks, frame, self.facing);
        }
        // (0x1A3924) a throw's class 0x1800 entry, the first or one into a move of +0x28 bit 6: 0x1A1320 puts the root by
        // the opponent: on its anchor with the move's +0x28 bit 7, else track 0 of the move's first sample where the
        // opponent's facing turns it from my anchor, then 16 frames toward the opponent's root
        // shortcut: +0x4C taken as 0 (1-5: the opponent's hips); upgrade with throws of lying fighters
        if opt & 0x3C00 == 0x1800 && (self.pair <= 0 || flags & 0x40 != 0) {
            let (o_root, o_anchor, o_facing, ..) = self.opp_place;
            self.root = if flags & 0x80 != 0 {
                o_anchor
            } else {
                let t0 = l.sample(to, 0);
                let t = turn([t0[0], t0[2]].map(|v| f32::from(v) * l.scale / 100.0), o_facing);
                let root = [self.anchor[0] - t[0], self.anchor[1] - t[1]];
                self.drift = (16, [(o_root[0] - root[0]) * 0.0625, (o_root[1] - root[1]) * 0.0625]);
                root
            };
        }
        (self.mv, self.frame, self.done, self.opt, self.hold, self.came) = (to, frame, [None; 3], opt, -1, self.code);
        (self.timed, self.time, self.ticks, self.switched, self.down) = (frame - 1, (0, 1), 1, true, false);
        self.level = l.word(to, 2).unwrap_or(0) as u16;
        (self.other, self.view, self.with_pair) = ((None, 1, 1), 0, (true, false));
        // (0x1A2A7C, 0x1A2A94)
        (self.broke, self.smash) = (vec![], false);
        // (0x1A4360) +0xAC / +0xB4 from the frame and the time, +0xCC = +0x14A x 4096
        (self.dir, self.speed, self.clock[0], self.clock[1]) = (dir, dir * 0x1000, frame as i32 * 0x1000, 0x1000);
        self.mark = [self.opp_hips[0] as i32, self.opp_hips[2] as i32];
        // (0x1A2CB0) +0x25F: another motion, or taken by a reaction (+0x178 = 1) or an early end (3); kept from the last
        // switch when no frame step came between (0x1A2878 clears it)
        self.new_motion |= matches!(by_end, 1 | 3) || was.word(old, 0) != l.word(to, 0);
        self.clock[2] = if self.new_motion { 0x1000 } else { frame as i32 * 0x1000 };
        // (0x1A3880..0x1A390C) classes 0x400 (not taken by a move's early end) / 0xC00 / 0x1000 without bit 16 re-root at
        // the pose (+0x198)
        self.reroot |= reroot;
        (self.latch, self.thrown) = (false, opt & 0x3C00 == 0x1C00);
        self.reacting = self.struck_now;
        // +0x173 and +0x15A last until a switch on a frame without a hit (0x1A2BF0); class 0x2000 counts +0x15A
        if !self.struck_now {
            (self.struck, self.juggle, self.took) = (false, 0, 0);
        }
        // (+0x17F: 1 by a class 0x1400 entry, 0x1A30F8)
        (self.rooted, self.guard_win) = (u8::from(opt & 0x3C00 == 0x2000), u8::from(opt & 0x3C00 == 0x1400));
        if opt & 0x3C00 == 0x2000 {
            self.juggle = self.juggle.wrapping_add(1);
            self.stunned(was, l, old, to);
            self.launch(was, l, old);
        }
        // (0x1A37A4, after the launch) facing class 0x300: where the opponent was seen (+0x8A), less the reaction
        // record's direction (+0x338 +0x1C) when the old move has +0x28 bit 2; the body keeps its turn
        if opt & 0x3C0 == 0x300 {
            let dir = self.rec.get(0x1C..0x1E).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            let down = was.word(old, 10).unwrap_or(0) & 4 != 0;
            self.facing = self.seen.wrapping_sub(if down { dir } else { 0 });
        }
        // the root's height (0x1A3198): into a move of +0x28 bit 27 (in the air) it is the hips', out of one 0
        let air = |m: u32| l.word(m, 10).unwrap_or(0) & 0x800_0000 != 0;
        if air(to) {
            // (TEKKEN FORCE's soldier: in the air its pose adds no floor, 0x25AF88, so its root's height is the stage's
            // [V PCSX2 mash 522: 936's root y 1889 = the hips' over stage 1's ramp])
            self.y = self.hips[1] + if l.character == 20 { self.base } else { 0.0 };
        } else if air(old) {
            // shortcut: +0x4C (0: the floor's 0) taken as 0; with 1-5 the root goes onto the floor under the hips
            (self.blend.dropped, self.y) = (self.y, 0.0);
        }
        // the turn mode +0x182 by the class (0x1A3A40, table 0x30AF40): 1 none (12); 2-4 to the opponent (modes 4, 3, 2)
        // and 5-7 likewise by +0x86 (7 when it is more than 112 degrees off); 8-0xD modes 4, 3, 2, 1, 6, 5; 0xF 9; 0xE
        // homing (+0x172) with the body turned over the frames to the first active one; 0x10 / 0x11 11 (sidesteps), 0x12
        // 10, the guarded reaction 0x17 8, 0x20-0x2B 14-25 (PCSX2: +0x182 per frame)
        (self.turned, self.homing) = (0, 0);
        // (+0x2BE / +0x2C0 are left running by classes 0, 1, 0xF, 0x12, 0x20-0x2B, a throw's later 0x14 / 0x15 and 0x16:
        // Jin's 514 -> 515 / 516 turn on; the others end or set them)
        let c = opt & 0x3F;
        if !(matches!(c, 0 | 1 | 0xF | 0x12 | 0x16 | 0x20..=0x2B) || matches!(c, 0x14 | 0x15) && self.pair != 0) {
            (self.turn_left, self.turn_step) = (0, 0);
        }
        let first = (l.word(to, 12).unwrap_or(0) & 0xFF) as i16;
        self.turn = match opt & 0x3F {
            1 => 12,
            2..=7 if off >= 0x4FA4 => 7,
            2 | 5 | 8 => 4,
            3 | 6 | 9 => 3,
            4 | 7 | 0xA => 2,
            0xB => 1,
            0xC => 6,
            0xD => 5,
            0xF => 9,
            0x10 | 0x11 => 11,
            0x12 => 10,
            // (0x1A3D88) the body to +0x8A over the frames to the first active one (else the old motion's, 16 at most)
            0x13 => {
                let n = if first != 0 { first - 1 } else { (l.len(old) as i16).min(16) };
                self.turn_left = n.max(1);
                self.seen = if off < 0x4000 { self.to } else { self.to.wrapping_sub(0x8000) };
                self.turn_step = (self.seen.wrapping_sub(self.yaw) as i16) / self.turn_left;
                12
            }
            // (0x1A3E28) a throw's first: the body to the partner's over 16 frames; later ones and 0x16 (0x1A3E60) only end
            // the pushback
            0x14 | 0x15 if self.pair == 0 => {
                (self.pushback, self.push_values) = (Vec::new(), 0);
                (self.turn_left, self.turn_step) = (16, (self.opp_place.4.wrapping_sub(self.yaw) as i16) / 16);
                0
            }
            0x14..=0x16 => {
                (self.pushback, self.push_values) = (Vec::new(), 0);
                0
            }
            // (0x1A40C8) the reactions: no turn of their own (+0x2BE / +0x2C0 = 0), the record's turned the facing and body
            0x18..=0x1E => {
                self.stunned(was, l, old, to);
                // (0x1A3FAC) class 0x19 then clears the stun
                if opt & 0x3F == 0x19 {
                    self.stun = 0;
                }
                self.side_reaction(l, opt, to);
                12
            }
            0x17 => 8,
            c @ 0x20..=0x2B => c as u8 - 0x12,
            0xE => {
                self.homing = 1;
                self.turn_left = (first - 1).max(1);
                self.turn_step = (self.to.wrapping_sub(self.yaw) as i16) / self.turn_left;
                12
            }
            _ => 0,
        };
        // (0x1A40FC) class 0x1F
        if opt & 0x3F == 0x1F {
            self.stunned(was, l, old, to);
        }
        // (0x1A4234) a throw partner's recovery (0x1A0E20): the thrower's taken move's +0x1F and my move's frames, or
        // its frames, at most 300; the stun kept within 0x22..0x42
        if opt & 0x3C00 == 0x1C00 {
            let [hold, n] = self.opp_place.5;
            let r = if hold != 0 { i16::from(hold) + i16::from(l.len(to) as u8) } else { i16::from(n) };
            (self.recover, self.stun) = (r.min(300), self.stun.clamp(0x22, 0x42));
        }
        // (0x1A41D4, after the turn) a throw's count
        self.pair = match opt & 0x3C00 {
            0x1800 => self.pair.max(0) + 1,
            0x1C00 => self.pair.min(0) - 1,
            _ => 0,
        };
        // 0x1A2B30: the posture and its guard; bit 0x100 drops the guard without +0x1A1
        self.c8 = l.word(to, 1).unwrap_or(0);
        if self.c8 & 0x100 != 0 && !self.auto_guard {
            self.c8 &= !0x18;
        }
        // the class's pushback and turn from the last hit's reaction record (0x1A2740 / 0x1A1568)
        if let Some((b3, dir, spin)) = pushback(&self.rec, opt) {
            self.push_from(l, b3, dir, spin);
        }
    }

    /// The launch of a class 0x2000 entry (0x1B17C8, `old` the move before): the speed up +0x2F0 from my hips' and the
    /// attack's rise, the damage and the juggle's count +0x15A, cut so that I come down to the side's height (table
    /// 0x30B550 over the floor) in its frames (0x30B560) or later; airborne +0x26F; with the counter-hit record
    /// (+0x32C) the record's pushback and turn, else a float (+0x270) pushed straight away (table 0x30B540).
    /// shortcut: the floor's height under the hips taken as 0 (the fight's floor is the game's); upgrade with it.
    fn launch(&mut self, was: &MoveList, l: &MoveList, old: u32) {
        const HEIGHT: [i32; 6] = [440, 550, 436, 436, 436, 436];
        const FRAMES: i32 = 37;
        let n = f32::from(self.juggle as i16) - 1.0;
        let dmg = f32::from(self.struck_by);
        let ahead = (dmg + 10.0 + n * 7.0).clamp(0.0, 100.0);
        let up = ((self.rise + self.swing as f32) * 0.125 + dmg * 4.0 + 40.0 - n * 7.0).clamp(-100.0, 100.0);
        let (v, hips) = (up as i32, self.hips[1] as i32);
        let low = HEIGHT.get(usize::from(self.shortcut)).copied().unwrap_or(436);
        let drop = low - hips;
        // the frames to come down to it: v t - 3 t^2 = drop
        let root = ((v * v + drop.abs() * 12).abs() as f32).sqrt() as i32;
        let mut t = ((v + root) / 6).max(1);
        let mut f = (FRAMES - t + 1).max(1);
        if self.c8 & 4 == 0 && f != 1 {
            t += f - 1;
            f = 1;
        }
        if n == 0.0 {
            t += 10;
            f = (FRAMES - t + 1).max(1);
        }
        // the same motion: from the frame (1) on
        if was.word(old, 0) == l.word(self.mv, 0) && (1 - f).abs() < 10 {
            t += f - 1;
            f = 1;
        }
        let a = t + 1;
        self.vy = up;
        if v * a - 3 * a * a + hips < low {
            self.vy = ((drop + 3 * a * a) / a) as f32;
        }
        let a = FRAMES - f + 4;
        if a < t {
            self.vy = ((3 * a * a + drop) / a) as f32;
        }
        (self.air, self.fall, self.hold, self.launched) = (true, 0.0, 0xFF, (self.vy, ahead));
        if self.counter_rec {
            self.float = false;
            let u = |o: usize| self.rec.get(o..o + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            let b3 = self.rec.get(..4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let (dir, spin) = (u(0x1C), u(0x28) as i16);
            self.push_from(l, b3, dir, spin);
        } else {
            (self.float, self.float_y, self.float_start) = (true, self.hips[1], 78.0);
            self.float_push(ahead, 0);
            self.push_dir = self.to.wrapping_add(0x8000);
            self.pushed_to = self.push_dir;
        }
    }

    /// A float's pushback straight away (0x1AF9E0): `ahead` mm a frame for 255 frames (+0x2E8, +0x2AE) plus table
    /// 0x30B540 from its entry `k` on (+0x2B8, +0x2B0: its own count).
    fn float_push(&mut self, ahead: f32, k: usize) {
        const AWAY: [f32; 3] = [100.0, 50.0, 10.0];
        self.push_values = 0;
        self.pushback = (k..k + 255).rev().map(|i| ahead + AWAY.get(i).copied().unwrap_or(0.0)).collect();
    }

    /// The pushback of block 3 record `b3` along `dir` (0x8000 = straight away from the opponent) and both turns less
    /// `spin` (0x1A41B4).
    fn push_from(&mut self, l: &MoveList, b3: u32, dir: u16, spin: i16) {
        self.push_record(l, b3);
        // (a foreign blow's own turn, not the stand-in record's direction)
        let dir = self.crossover_turn.take().map_or(dir, |t| (-t * 65536.0 / std::f32::consts::TAU) as i32 as u16);
        self.push_dir = self.to.wrapping_sub(dir.wrapping_sub(0x8000));
        self.pushed_to = self.push_dir;
        self.facing = self.yaw.wrapping_sub(spin as u16);
        self.yaw = self.facing;
    }

    /// Repeated side reactions (0x1A0B48, options 0x5C-0x5E): one more when the last one's frames still run and it was
    /// the same, none when they ran out; then this one's option and the frames of its motion (move +0x1C) + 10.
    /// shortcut: the reaction path 0x1A40FC (hit record +0x338) calls it too; not met in the traced rows.
    fn side_reaction(&mut self, l: &MoveList, opt: u32, to: u32) {
        let o = opt as u16;
        if !(0x5C..=0x5E).contains(&o) {
            return;
        }
        if self.sides.1 == 0 {
            self.sides.0 = 0;
        } else if self.sides.2 == o {
            self.sides.0 += 1;
        }
        self.sides = (self.sides.0, (l.len(to) & 0xFF) as i16 + 10, o);
    }

    /// The pushback of block 3 record `b3` (+0x2AE frames of +0x2E8, then +0x2B0 values of block 4 from +0x2B8).
    fn push_record(&mut self, l: &MoveList, b3: u32) {
        if l.moves.pushbacks.get(b3 as usize).is_none() {
            return;
        }
        self.push_rec = Some(b3);
        (self.pushback, self.push_values) = record(l, b3);
    }

    /// The move's timed commands (block 7 from move +0x24: u16 frame, u16 0x8000 | code, u16 parameter) of the frames
    /// the last move step went through (0x1C2E90 -> 0x1C2B70 at the frame's start, before the update): frame 0x4000 | f
    /// from f on, 0x2000 | f up to f, else f; then 0x8000 | t by the move's time +0x9C from +0x9E on; their effects.
    fn timed_effects(&mut self, l: &MoveList) {
        let (from, to) = (self.timed, self.frame);
        self.timed = to;
        let list = l.commands(self.mv).to_vec();
        for f in from + 1..=to {
            for &[w, c, p] in &list {
                let due = match w {
                    _ if w & 0x4000 != 0 => f >= u32::from(w & 0xBFFF),
                    _ if w & 0x2000 != 0 => f <= u32::from(w & 0xDFFF),
                    _ if w & 0x8000 != 0 => false,
                    _ => f == u32::from(w & 0x1FFF),
                };
                if due && c & 0x8000 != 0 {
                    self.effect(l, c & 0x7FFF, p);
                }
            }
        }
        let (was, now) = self.time;
        for t in was + 1..=now {
            for &[w, c, p] in &list {
                if w & 0x8000 != 0 && u32::from(w & 0x7FFF) == t && c & 0x8000 != 0 {
                    self.effect(l, c & 0x7FFF, p);
                }
            }
        }
        for (hand, to) in self.hand.iter_mut().zip(&mut self.hand_to) {
            if to.1 > 0 {
                let goal = hand_pose(l, to.0);
                let t = 1.0 / f32::from(to.1);
                hand.iter_mut().zip(goal).for_each(|(q, g)| *q = slerp_q(*q, g, t));
                to.1 -= 1;
            }
        }
    }

    /// Where the opponent at `opp` (its hips) is (0x1A5660, run by the update and the walk: +0x7C from my hips, +0x8A
    /// beyond 512 mm, +0x88); +0x82 back.
    fn look(&mut self, l: &MoveList, opp: [f32; 3]) -> i16 {
        self.to = angle_to(self.hips, opp);
        // (0x1A568C) +0x80 = +0x20 in [0, 2 pi) as whole units less +0x7C
        let t = if self.turn20 < 0.0 { self.turn20 + std::f32::consts::TAU } else { self.turn20 };
        self.off = ((t * 10430.378) as i32 as u16).wrapping_sub(self.to) as i16;
        let off = if self.off < 0 { -self.off - 1 } else { self.off };
        if self.dist > 512.0 {
            self.seen = if off < 0x4000 { self.to } else { self.to.wrapping_add(0x8000) };
        }
        self.side = self.quadrant(l);
        off
    }

    /// Where the opponent is from my body (+0x88, 0x1A5660): my body's turn less +0x7C against the move list's bounds
    /// (header +0x98: the front's half width, then the widths of sides 1, 2, 3).
    /// shortcut: the bounds' set +0x18C taken as 0.
    fn quadrant(&self, l: &MoveList) -> u16 {
        crossover::quadrant(l, self.off as u16)
    }

    /// The opponent's class for the throws (0x1B538C): in front of me (+0x82 < 0x2AAA) by its posture +0xC8 (0x80: 0xA,
    /// with 0x200 0xE; 0x40: 2; 0x20: 6), behind me (+0x82 >= 0x5556) and standing 0x12 (0x13 off its front); the base
    /// plus 0, 2, 3, 1 for its +0x88 = 0, 1, 3, 2.
    fn class(&self) -> Option<u16> {
        let off = self.facing.wrapping_sub(self.to) as i16;
        let off = if off < 0 { -off - 1 } else { off };
        let st = self.opp_state;
        let base = if off < 0x2AAA {
            match () {
                _ if st & 0x80 != 0 => {
                    if st & 0x200 != 0 {
                        0xE
                    } else {
                        0xA
                    }
                }
                _ if st & 0x40 != 0 => 2,
                _ if st & 0x20 != 0 => 6,
                _ => return None,
            }
        } else if off >= 0x5556 && st & 2 != 0 {
            return Some(if self.opp_side != 0 { 0x13 } else { 0x12 });
        } else {
            return None;
        };
        Some(base + [0, 2, 1, 3].get(usize::from(self.opp_side)).copied().unwrap_or(0))
    }

    /// My height's change next frame (0x1AF370): a float's from +0x304, the next velocity scaled by 0.1 and +0x300, else
    /// the speed less the fall.
    fn next_rise(&self) -> f32 {
        if self.float {
            self.float_y + (self.vy - 6.0) * 0.1 + self.float_start - self.y
        } else {
            self.vy - self.fall - 6.0
        }
    }

    /// The place of game bone `g` (model +0x18C + 0x90 g, +0x70): a pose's bone, or a helper point by its parent.
    fn at(&self, l: &MoveList, g: u16) -> Option<[f32; 3]> {
        self.mat(l, usize::from(g)).map(|m| [m[3][0], m[3][1], m[3][2]])
    }

    /// Game bone `g`'s matrix: the pose's, or past the posed ones its parent's with the bone's rest turn and place
    /// (0x1B47B0: the whole chain of helpers).
    fn mat(&self, l: &MoveList, g: usize) -> Option<M> {
        if let Some(m) = self.mats.get(g) {
            return Some(*m);
        }
        let b = l.skeleton.get(g.checked_sub(1)?)?;
        let p = b.0.map(|p| p + 1).filter(|&p| p < g)?;
        Some(mul4(&self.mat(l, p)?, &turn_place(&b.2, b.1)))
    }

    /// Does any live attack volume of mine touch a hurt sphere of `o` (0x1C1318 -> 0x1C0FA0)?
    /// The levels of my attack (+0x154 & 7) and those `o` can be hit at (+0xC8 & 7 with the down bit 4, 0x1A5C08) must
    /// meet: a lying fighter is hit by the levels of bit 4 alone.
    /// PAL 0x1A5D64: guard window 2 adds the low bit. Jump kind 19
    /// clears lows from takeoff through five frames before landing.
    fn can_touch(&self, o: &Fighter, lo: &MoveList) -> bool {
        if o.hit_lock != 0 {
            return false;
        }
        if self.level == 0x10F && (lo.word(o.mv, 1).unwrap_or(o.c8) >> 11) & 31 == 19 {
            let window = lo.word(o.mv, 7).unwrap_or(0);
            let start = (window >> 8) & 255;
            let end = (window >> 16) & 255;
            if o.counter || (start <= o.frame && o.frame.saturating_add(5) <= end) {
                return false;
            }
        }
        (u32::from(self.level) | u32::from(o.guard_win == 2)) & o.state() & 7 != 0
    }

    /// The first of my attack's segments touching one of `o`'s hurt spheres (0x1C1318: the hit's point is its end).
    fn touches(&self, l: &MoveList, o: &Fighter, lo: &MoveList) -> Option<[i32; 6]> {
        if !self.can_touch(o, lo) {
            return None;
        }
        // (a move of volume end 0x73 tests its mist's segments instead, 0x1C1318)
        let segs = if l.word(self.mv, 11).unwrap_or(0) & 0xFF == 0x73 { &self.mist_segs[..] } else { self.attack.get(..self.live.min(2)).unwrap_or_default() };
        // (TEKKEN FORCE: 0x1C1318 tests in the stage's space, each one over the floor under its hips [V PCSX2 walk 427:
        // a soldier 140 mm up the ramp misses 1P by 47 mm, over the hips' floors both])
        // shortcut: each floor is truncated apart from its point (1 mm at most); VS keeps one floor (unproven on PCSX2).
        let (up, oup) = if self.force { (self.base as i32, o.base as i32) } else { (0, 0) };
        segs.iter().copied().find(|&[a, b, c, d, e, f]| o.hurt.iter().zip(HURT_RADII[o.body.min(3)]).any(|(&[x, y, z], r)| hits([a, b + up, c, d, e + up, f], [x, y + oup, z], r)))
    }

    /// The mist of a move whose first volume end is 0x73: spawned at its first active frame +0x30 (0x2429C4 ->
    /// 0x241160: at game bone 90's (100, 0, 0), moving by its (148, 0, 0) less that a frame, for +0x31 - +0x30 frames);
    /// then the particles' frame (0x2340E8: the lists cleared 0x240EB0, each update 0x240FD0): a live one lists its
    /// segment and stays live while my move is one of 0x73 at or past +0x30 (0x240F90); the tip moves for 22 frames, the
    /// start too from `dur` on, gone at `dur` + 21.
    fn mist_step(&mut self, l: &MoveList) {
        let [e0, ..] = l.word(self.mv, 11).unwrap_or(0).to_le_bytes();
        let [first, last, ..] = l.word(self.mv, 12).unwrap_or(0).to_le_bytes();
        let ours = e0 == 0x73;
        if let Some(m) = self.mat(l, 90).filter(|_| ours && self.frame == u32::from(first)) {
            let at = |x: f32| {
                let p = apply(&m, [x, 0.0, 0.0, 1.0]);
                [p[0], p[1], p[2]]
            };
            let (a, b) = (at(100.0), at(148.0));
            let vel = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            self.mist.push(Mist { start: a, tip: a, vel, age: 0, dur: i16::from(last) - i16::from(first), live: true });
        }
        self.mist_segs.clear();
        let keep = ours && self.frame >= u32::from(first);
        let add = |p: &mut [f32; 3], v: [f32; 3]| p.iter_mut().zip(v).for_each(|(p, v)| *p += v);
        for m in &mut self.mist {
            if m.live {
                if self.mist_segs.len() < 16 {
                    let i = |p: [f32; 3]| p.map(|v| v as i32);
                    let (a, b) = (i(m.start), i(m.tip));
                    self.mist_segs.push([a[0], a[1], a[2], b[0], b[1], b[2]]);
                }
                m.live = keep;
            }
            if m.age < 0x16 {
                add(&mut m.tip, m.vel);
            }
            m.age += 1;
            if m.age >= m.dur && m.age < m.dur + 0x15 {
                add(&mut m.start, m.vel);
            }
        }
        self.mist.retain(|m| m.age < m.dur + 0x15);
    }

    /// Does my guard take an attack of +0x154 `bits` (the move's +0x08: 0x10 guarded standing, 0x08 crouching), facing
    /// it (0x1A48F8)?
    fn guards(&self, bits: u32) -> bool {
        let off = self.facing.wrapping_sub(self.to);
        self.nog == 0 && u32::from(self.guard) & bits != 0 && !(0x4000..0xC000).contains(&off)
    }

    /// The end of the frame (0x1A6508): the pad `pad` (PS2 bits, [`pad_bits`]) into the history and the break presses,
    /// the reaction (0x1A2368) and the walk (0x1A1D90) leave the pending entry.
    fn step(&mut self, l: &MoveList, pad: u16) {
        let prev = std::mem::replace(&mut self.prev, pad);
        self.ring.push_back(encode(pad, prev));
        if self.ring.len() > HISTORY {
            self.ring.pop_front();
        }
        // the break presses (0x19DBE0): 1 + 2 held with one of them new, else 1 new, else 2 new, else none
        let new = pad & !prev;
        if !(self.latch && self.breaks.contains(&true)) {
            match (pad & 0x90 == 0x90 && new & 0x90 != 0, new & 0x80 != 0, new & 0x10 != 0) {
                (true, ..) => self.breaks[2] = true,
                (_, true, _) => self.breaks[0] = true,
                (_, _, true) => self.breaks[1] = true,
                _ => self.breaks = [false; 3],
            }
        }
        // 0x1A2368 (the move step, before the walk): the reaction as the taken entry, due now
        if let Some((r, mut class)) = self.react.take().and_then(|r| r.get(usize::from(self.side)).copied().flatten()) {
            // (a launch's inputs: the side shortcut 0x801A + k sets +0x158 = k; 0x1B1C30: an airborne one, k 2 / 5, turns
            // me round (+0x331) before the juggle's count +0x15A)
            if let Some(k) = r.checked_sub(0x801A).filter(|&k| k < 6) {
                self.shortcut = k as u16;
                if matches!(k, 2 | 5) && self.juggle == 0 {
                    class |= 0x8000;
                }
            }
            self.code = r;
            // (0x1A65F4: +0x178 = 1)
            (self.pend, self.pend_end, self.by_end) = (Some((l.dest(r), class, self.frame)), None, 1);
        }
        if self.pend.is_none() {
            // (0x1A1E08: every entry's window passed, gp-0x5398 from 0x1A0658, breaks the chain)
            let f = self.frame;
            if l.cancels(self.mv).iter().take_while(|e| e[0] != 0x8000).all(|e| e[4] >> 8 & 0xFF < f) {
                self.say(l, 0);
            }
            self.pend = self.walk(l, self.mv, self.frame);
            // (0x1A1E08: gp-0x5398, no entry of the walk's with its window's end +0x11 still to come) a history break
            let (lm, m) = resolve(l, self.mv);
            if !lm.cancels(m).iter().any(|e| e[0] != 0x8000 && (e[4] >> 8 & 0xFF) >= self.frame) {
                self.seen(lm, 0);
            }
        }
    }

    /// The move step at the next frame's start (0x1A6B50 -> 0x1A2740): the pending entry when its frame is due, else the
    /// next frame (held at +0x1F by a launch; at the motion's end the end entry).
    /// `given`: a throw's move for its partner (0x1A19B8) and the list it is in, waiting at frame 1 as an entry of class
    /// 0x1ED6.
    fn advance(&mut self, l: &MoveList, given: Option<(&MoveList, u16)>) {
        // +0x2E0 counts frames (PCSX2); the effects 0x8037.. set it; +0x2D6 counts up, +0x2D8 / +0x2DA down to 0
        // (0x1B0888)
        self.var[6] = self.var[6].wrapping_add(1);
        self.var[0] = self.var[0].saturating_add(1);
        self.var[1] = self.var[1].saturating_sub(1);
        self.var[2] = self.var[2].saturating_sub(1);
        self.clock[1] = self.clock[1].wrapping_add(self.speed);
        self.clock[2] = self.clock[2].wrapping_add(self.speed);
        // (0x1A279C) due at its frame, backward at or before it; the frame step alone clears +0x25F (0x1A2878)
        let given = given.map(|(gl, m)| {
            (self.pend, self.pend_end, self.by_end, self.code) = (None, None, 0, u32::from(m));
            (gl, gl.dest(u32::from(m)))
        });
        let due = given.map(|(_, to)| (to, 0x1ED6, 1)).or(self.pend.filter(|p| if self.dir < 0 { self.frame <= p.2 } else { self.frame >= p.2 }));
        (self.time, self.new_motion, self.switched) = ((self.time.1, (self.clock[1] >> 12).max(0) as u32), self.new_motion && due.is_some(), false);
        self.ticks += 1;
        match due {
            Some((to, opt, _)) if given.is_some() => self.enter(l, given.map_or(l, |g| g.0), to, opt, 1),
            Some((to, opt, wait)) => self.take(l, to, opt, wait),
            None if self.hold > 0 && self.frame == l.word(self.mv, 7).unwrap_or(0) >> 24 => self.hold -= 1,
            None => {
                // (0x1A28F0) the frame by the speed, within 1 ..= the motion's length; at the length the end comes next
                let n = l.len(self.mv);
                let end = if self.dir < 0 { self.frame <= 1 } else { n != 0 && self.frame >= n };
                self.clock[0] = self.clock[0].wrapping_add(self.speed);
                self.frame = ((self.clock[0] >> 12).max(1) as u32).min(if n != 0 { n } else { u32::MAX });
                if end {
                    // the end: the end entry's move and option taken as the pending move (0x1A2264; else the move's
                    // +0x10), with its effects and a class 0x800 option's start frame from the last frame (0x1A05E0)
                    let end = l.cancels(self.mv).into_iter().find(|e| e[0] == 0x8000);
                    let (to, opt) = end.map_or((l.word(self.mv, 4).unwrap_or(0x8001) & 0xFFFF, 0), |e| (e[2], e[3]));
                    let effects = end.filter(|e| e[1] != 0).map(|e| l.reqs(e[1] as usize)).unwrap_or_default();
                    for (c, p) in effects.into_iter().filter(|r| r.0 & 0x8000 != 0) {
                        self.effect(l, c & 0x7FFF, p);
                    }
                    self.code = to;
                    let (h, to) = self.home(l, l.dest(to));
                    let at = if opt & 0x3C00 == 0x800 { self.start_at(h, to, n) } else { 1 };
                    // (0x1A22CC: the end entry's bits 14-17 kept)
                    self.by_end = 4;
                    self.enter(l, h, to, self.option(h, to, opt, n), at);
                    // (0x1A2E94: the end's move is the taken one, +0x334 by 0x1A2264)
                    self.seen(h, (h.word(to, 5).unwrap_or(0) & 0xFFFF) as u16);
                }
            }
        }
    }

    /// 0x1A0DC0 at a reaction's or a launch's switch: the stun +0x2C2 = half of it plus the hit's damage +0x286, 0x42 at
    /// most (0 when the old move has +0x28 bit 2), the recovery +0x2C4 = the new move's frame count (a byte).
    fn stunned(&mut self, was: &MoveList, l: &MoveList, old: u32, to: u32) {
        let down = was.word(old, 10).unwrap_or(0) & 4 != 0;
        self.stun = if down { 0 } else { (self.stun / 2).wrapping_add(self.struck_by).min(0x42) };
        self.recover = i16::from(l.len(to) as u8);
    }

    /// The taken entry's move +0x334 (a due throw's, the pending entry's, else my move): its +0x1F and its frame count
    /// +0x1C (a byte), for a throw partner's recovery (0x1A0E20).
    fn taken(&self, l: &MoveList, due: Option<u32>) -> [u8; 2] {
        let m = due.or(self.pend.map(|p| p.0)).unwrap_or(self.mv);
        [(l.word(m, 7).unwrap_or(0) >> 24) as u8, l.len(m) as u8]
    }

    /// The move a class 0x1800 entry due at this step goes to: the pending entry's, or at the motion's end its end entry's
    /// (as [`Self::advance`] takes them).
    fn throw_due(&self, l: &MoveList) -> Option<u32> {
        if let Some((to, opt, at)) = self.pend {
            return (self.frame >= at && opt & 0x3C00 == 0x1800).then_some(to);
        }
        let n = l.len(self.mv);
        let end = if self.dir < 0 { self.frame <= 1 } else { n != 0 && self.frame >= n };
        if !end || self.hold > 0 && self.frame == l.word(self.mv, 7).unwrap_or(0) >> 24 {
            return None;
        }
        let e = l.cancels(self.mv).into_iter().find(|e| e[0] == 0x8000)?;
        (e[3] & 0x3C00 == 0x1800).then(|| l.dest(e[2]))
    }

    /// The pending entry due (0x1A2740): option 0x400 (0x800 on the same motion) goes on from this move's frame, class
    /// 0x800 at its start frame (an early end's too), else frame 1.
    fn take(&mut self, l: &MoveList, to: u32, opt: u32, wait: u32) {
        let was = l;
        let (l, to) = self.home(l, to);
        let same = l.word(to, 0) == was.word(self.mv, 0);
        let keep = opt & 0x400 != 0 || opt & 0x800 != 0 && same;
        let end = self.pend_end.take().is_some();
        self.pend = None;
        let at = if opt & 0x3C00 == 0x800 || end {
            self.start_at(l, to, self.frame)
        } else if opt & 0x3C00 == 0x400 {
            // (0x1A2F5C -> 0x1A0C68) on from my frame unless taken by a move's early end (+0x178 = 3, 0x1A2254) or into a
            // move whose active frames are over (its last before my frame, or its motion shorter than its first); at most
            // its motion's length (+0x1C)
            let act = l.word(to, 12).unwrap_or(0);
            let (first, last, len) = (act & 0xFF, act >> 8 & 0xFF, l.len(to));
            let on = self.by_end != 3 && (first == 0 || len >= first && last >= self.frame);
            (if on { self.frame + 1 } else { 1 }).min(len.max(1))
        } else if keep {
            self.frame + 1
        } else {
            1
        };
        let o = self.option(l, to, opt, wait);
        self.enter(was, l, to, if end { o & !0x3FFF | o & 0x3FF | 0x800 } else { o }, at);
        // (0x1A2E94) the switch's taken move +0x334 into the history
        self.seen(l, (l.word(to, 5).unwrap_or(0) & 0xFFFF) as u16);
    }

    /// The option +0x324 a taken entry leaves (0x1A0D00; `wait` +0x322, the frame the entry waits for): a class 0x400
    /// entry turns by class 2 when the next move `to` has active frames still to come (0x1A0CC0: after `wait` + 1,
    /// within its motion) and its own class is not 2-4, else by 0x193 when its class is 2-4; other classes 2-4 and 0xB
    /// become 0x193 when `to` has no active frames.
    fn option(&self, l: &MoveList, to: u32, opt: u32, wait: u32) -> u32 {
        let act = l.word(to, 12).unwrap_or(0);
        let (first, last) = (act & 0xFF, act >> 8 & 0xFF);
        let o = opt & 0x3FFF;
        let c = o & 0x3F;
        let o = if o & 0x3C00 == 0x400 {
            match (first != 0 && wait + 1 < last && last <= l.len(to), c) {
                (true, 2..=4) => o,
                (true, _) => o & !0x3F | 2,
                (false, 2..=4) => 0x193,
                (false, _) => o,
            }
        } else if matches!(c, 2..=4 | 0xB) && first == 0 {
            0x193
        } else {
            o
        };
        opt & !0x3FFF | o
    }

    /// Where a class 0x800 entry starts move `to` (0x1A2FC0) from my frame `f`: +0x326's low byte, my frame + or - it
    /// (0x1000 / 0x2000; with the held frames 0x4000 / 0x8000), within the motion.
    fn start_at(&self, l: &MoveList, to: u32, f: u32) -> u32 {
        let (v, n) = (self.start, u32::from(self.start & 0xFF));
        // (0x1A0BA8; 0x4000 / 0x8000 also add the held frames: the move's time +0x9C less its frame +0x94)
        let held = self.time.1.saturating_sub(self.frame);
        let at = match v {
            _ if v & 0x1000 != 0 => f + n,
            _ if v & 0x2000 != 0 => f.saturating_sub(n),
            _ if v & 0x4000 != 0 => f + held + n,
            _ if v & 0x8000 != 0 => (f + held).saturating_sub(n),
            _ => n,
        };
        let len = l.len(to);
        if len != 0 && at > len {
            at % len
        } else {
            at
        }
    }

    /// 0x1B26B0 at a switch: move id `id` (the taken move's +0x14; 0 for a switch without one, or once my move's entries'
    /// windows are all past: 0x1A1E08 / 0x1A2124; command 0xA4's move: 0x1C29E8) into my last 16, then each COMMAND LIST row's patterns tried on them
    /// from the newest back; the last row one fits is +0x2D4 (its use count +0x19C is left out).
    fn seen(&mut self, l: &MoveList, id: u16) {
        let t = &l.training;
        if t.patterns.is_empty() {
            return;
        }
        let was = self.seen_moves[usize::from(self.seen_at)];
        if was != 0 {
            self.seen_at = (self.seen_at + 1) % 16;
        }
        self.seen_moves[usize::from(self.seen_at)] = id;
        if was == 0 && id == 0 {
            return;
        }
        for (i, row) in l.rows.iter().enumerate() {
            let Some(&[_, first, n]) = t.rows.get(i) else { break };
            // (types 5 / 6 / 8-10 never; 1 Violet's costumes 3 / 4 and Combot's, 2 Violet's 1 / 2: 0x1B7580 / 0x1B7608)
            let violet = l.character == 15;
            let tried = match row.kind {
                5 | 6 | 8..=10 => false,
                1 => violet && self.costume >= 2 || l.character == 18,
                2 => violet && self.costume < 2,
                _ => true,
            };
            if tried && first >= 0 && (0..n).any(|k| self.fits(t, (first + k) as usize, was)) {
                self.row = i as i16;
            }
        }
    }

    /// Pattern `p` on my last moves (0x1B2840..0x1B2B80), `was` the slot's id before the newest: each element against a
    /// move from the newest back, 0xFFFF skipping moves till the next element's, a flagged group's moves allowed between
    /// two (twice at most); all within its steps + 1.
    fn fits(&self, t: &Training, p: usize, was: u16) -> bool {
        let Some(&[steps, start]) = t.patterns.get(p) else { return false };
        let back = |at: usize| (at + 15) % 16;
        let (mut k, mut at, mut tries, mut left) = (usize::from(start), usize::from(self.seen_at), 0, i32::from(steps));
        let mut id = self.seen_moves[at];
        loop {
            let e = t.at(k);
            if e == 0 {
                return true;
            }
            let first = left == i32::from(steps);
            let not = e.checked_sub(t.base).and_then(|g| t.groups.get(usize::from(g))).is_some_and(|g| g[1] != 0);
            let next = t.at(k + 1);
            if e == 0xFFFF {
                // (0x1B2898) the next element on this move, else this move skipped (the next tried on the one before)
                if t.takes(next, id) {
                    k += 1;
                } else {
                    at = back(at);
                    id = self.seen_moves[at];
                    k += usize::from(t.takes(next, id));
                }
            } else if not {
                // (0x1B2998) not on the newest when the slot was empty; past it when the next element takes this move
                if first && was == 0 || !t.takes(e, id) {
                    return false;
                }
                if !first && (next == 0 || t.takes(next, id)) {
                    k += 1;
                } else {
                    at = back(at);
                    id = self.seen_moves[at];
                    let fit = t.takes(next, id);
                    tries += 1;
                    if tries >= 2 && k.wrapping_sub(usize::from(!fit)) == usize::from(start) {
                        return false;
                    }
                    k += usize::from(fit);
                }
            } else {
                if !t.takes(e, id) {
                    return false;
                }
                at = back(at);
                id = self.seen_moves[at];
                k += 1;
            }
            left -= 1;
            if left < 0 {
                return false;
            }
        }
    }

    /// The first entry of `m`'s list taken at frame `f` (0x1A0658): destination, option, the frame it waits for.
    fn walk(&mut self, l: &MoveList, m: u32, f: u32) -> Option<(u32, u32, u32)> {
        self.walk_in(l, m, f, true)
    }

    /// As [`Self::walk`]; at the end entry, within its window (or 5 frames before it with a button pressed now) the move
    /// may end early (0x1A1D90, `early`): the end's move's list walked at frame 1, its entry taken at the window's start.
    /// shortcut: +0x14A taken as positive and the body's turn by the move's +0x12 during that walk left out.
    fn walk_in(&mut self, l: &MoveList, m: u32, f: u32, early: bool) -> Option<(u32, u32, u32)> {
        // (a lent list's own move: the own list walked, its moves the own list's)
        let (lm, m2) = resolve(l, m);
        let own = if std::ptr::eq(lm, l) { 0 } else { OWN };
        self.walk_list(lm, m2, f, early, false).map(|(to, o, w)| (to | own, o, w))
    }

    /// The list move `to` is in, as [`resolve`]; my own: I play my own list again.
    fn home<'a>(&mut self, l: &'a MoveList, to: u32) -> (&'a MoveList, u32) {
        let (h, to) = resolve(l, to);
        if !std::ptr::eq(h, l) {
            self.borrowed = false;
        }
        (h, to)
    }

    /// The walk of move `m`'s list at frame `f`; `walls`: only the entries whose list has code 0x76 (0x1A09D8, the wall
    /// reactions).
    fn walk_list(&mut self, l: &MoveList, m: u32, f: u32, early: bool, walls: bool) -> Option<(u32, u32, u32)> {
        let mut to_end = false;
        for [cmd, rq, dst, opt, win] in l.cancels(m) {
            if to_end && cmd != 0x8000 {
                continue;
            }
            if cmd == 0x8000 {
                let (lo, hi) = (win & 0xFF, win >> 8 & 0xFF);
                let pressed = self.ring.back().is_some_and(|i| i.buttons & 0xF != 0);
                if early && (lo != 0 && (lo..=hi).contains(&f) || f + 5 >= lo && f < lo && pressed) {
                    // (0x1A2138) an entry found: its effects (in the walk), then the end entry's; due at the window's start
                    self.early = Some((lo, hi));
                    // (0x1A1F88..0x1A2118) walked with my body turned back by the move's +0x12 and round by the end
                    // entry's option bit 15 (+0x7E by 0x7FFF), 0x1A5660 before and after, then turned as it was
                    let (yaw, turn20) = (self.yaw, self.turn20);
                    let t = (l.word(m, 4).unwrap_or(0) >> 16) as u16;
                    self.yaw = self.yaw.wrapping_sub(t);
                    self.turn20 = wrap_pi(self.turn20 - wrap_pi(f32::from(t as i16) * std::f32::consts::TAU / 65535.0));
                    if opt & 0x8000 != 0 {
                        self.yaw = self.yaw.wrapping_add(0x7FFF);
                        self.turn20 = wrap_pi(self.turn20 + std::f32::consts::PI);
                    }
                    self.look(l, self.opp_hips);
                    let found = self.walk_in(l, l.dest(dst), 1, false);
                    (self.yaw, self.turn20) = (yaw, turn20);
                    self.look(l, self.opp_hips);
                    // (0x1A2124) a history break
                    self.seen(l, 0);
                    self.early = None;
                    // (0x1A2124: the early end breaks the chain)
                    self.say(l, 0);
                    let found = found?;
                    let effects = if rq != 0 { l.reqs(rq as usize) } else { Vec::new() };
                    for (c, p) in effects.into_iter().filter(|r| r.0 & 0x8000 != 0) {
                        self.effect(l, c & 0x7FFF, p);
                    }
                    // (0x1A21B4) its option's bits 14, 16, 17 are the end entry's, bit 15 both's exclusive or
                    let flags = opt & 0x3_4000 | (opt ^ found.1) & 0x8000;
                    let o = found.1 & !0x3_C000 | flags;
                    self.pend_end = (opt & 0x3C00 == 0x800 && matches!(o & 0x3C00, 0x400 | 0x800)).then_some(o);
                    self.by_end = 3;
                    return Some((found.0, o, lo));
                }
                return None;
            }
            let r = if rq != 0 { l.reqs(rq as usize) } else { Vec::new() };
            if walls && !r.iter().any(|&(c, _)| c == 0x76) {
                continue;
            }
            if !(win & 0xFF..=(win >> 8) & 0xFF).contains(&f) || win >> 24 == 0 && !self.input(l, cmd) {
                continue;
            }
            // (testing the break presses 0x5A-0x5C keeps them: +0x179)
            self.latch |= r.iter().any(|&(c, _)| (0x5A..=0x5C).contains(&c));
            // 0x1B51B0: lists with a code 0xEB-0x7FFF are for the parry's walker (0x1A0888: `att`) only
            if r.iter().any(|&(c, _)| (0xEB..0x8000).contains(&c)) != self.att.is_some() || !r.iter().all(|&(c, p)| c & 0x8000 != 0 || self.test(l, c, p)) {
                continue;
            }
            for &(c, p) in r.iter().filter(|r| r.0 & 0x8000 != 0) {
                self.effect(l, c & 0x7FFF, p);
            }
            // (0x1A07F4) an entry of option 0x3FFF takes nothing: the walk goes on at the list's end entry
            if opt == 0x3FFF {
                to_end = true;
            } else if opt & 0x3C00 != 0x2400 {
                self.code = dst & 0xFFFF;
                // (0x1B51F8) a parry's entry without a code 0xF9-0x7FFF is a reversal's
                if let Some(a) = self.att.filter(|_| !r.iter().any(|&(c, _)| (0xF9..0x8000).contains(&c))) {
                    self.reversal = (a.dmg / 2 + 25) as u16;
                }
                // (0x1A1E44: the frame it waits for, +0x11 backward)
                return Some((l.dest(dst), opt, (win >> if self.dir < 0 { 8 } else { 16 }) & 0xFF));
            }
        }
        None
    }

    /// The input test 0x19DEA0 of command `cmd` (low half directions, high half buttons; 0x8001 / 0x8002 dashes,
    /// from 0x8005 the motion inputs of block 10).
    fn input(&self, l: &MoveList, cmd: u32) -> bool {
        // (no input yet, a placed soldier's first walk: none held)
        let now = self.ring.back().copied().unwrap_or_default();
        let lo = cmd & 0xFFFF;
        if lo & 0x8000 == 0 {
            return command(cmd, now);
        }
        let dirs = |k: usize| self.ring.iter().rev().nth(k).map_or(0, |i| i.held & 0x87FF);
        if let 0x8001 | 0x8002 = lo {
            // f (b) entered now after neutral, before that f (b): one count of 19 down through the neutral frames past
            // the first and the earlier f's frames past its last (0x19E124 / 0x19E264), so a long hold is no dash
            let d = if lo == 0x8001 { 0x40 } else { 0x10 };
            let gap = (1..300).take_while(|&k| dirs(k) == 0x20).count();
            let held = (gap + 1..300).take_while(|&k| dirs(k) == d).count();
            return now.new & 0x87FF == d && gap > 0 && held > 0 && gap - 1 + held <= 19;
        }
        let Some(&(frames, n, first)) = lo.checked_sub(0x8005).and_then(|k| l.moves.inputs.get(k as usize)) else { return false };
        let steps: Vec<u32> = l.moves.steps.iter().skip(first as usize).take(usize::from(n)).copied().collect();
        let mut want = steps.iter().rev();
        let Some(mut step) = want.next() else { return false };
        let mut ring = self.ring.iter().rev();
        // a last step with a button is this frame's input; the others are found back through the history
        if step >> 16 != 0 {
            if !command(*step, now) {
                return false;
            }
            let Some(s) = want.next() else { return true };
            step = s;
            ring.next();
        }
        for x in ring.take(usize::from(frames.saturating_sub(1))) {
            if command(*step, *x) {
                let Some(s) = want.next() else { return true };
                step = s;
            } else if x.buttons & 0xF != 0 {
                return false;
            }
        }
        false
    }

    /// What the requirements read of the opponent `o` playing `lo` (0x1B5300's s2) besides its side and state.
    fn see(&mut self, o: &Fighter, lo: &MoveList) {
        let a = lo.word(o.mv, 12).unwrap_or(0);
        self.opp_act = [a & 0xFF, a >> 8 & 0xFF, o.frame];
        (self.opp_class, self.opp_level, self.opp_id, self.opp_16a, self.opp_char) = (o.opt & 0x3C00, o.level, lo.word(o.mv, 5).unwrap_or(0) & 0xFFFF, o.var[5], lo.character);
        self.opp_kind = lo.word(o.mv, 2).unwrap_or(0) >> 8 & 0xFF;
        self.opp_grounded = o.state() & 4 != 0 && lo.word(o.mv, 7).unwrap_or(0) & 0xFF00 == 0;
    }

    /// Requirement code `c` with parameter `p` (0x1B5300, jump table 0x30C130): the codes the walker reads so far;
    /// situations not decoded yet are false.
    fn test(&self, l: &MoveList, c: u16, p: u16) -> bool {
        let v = |k: u16| self.var.get(usize::from(k)).copied().unwrap_or(0);
        let me = l.character;
        match c {
            0 | 0x5D | 0x76 | 0xD2 | 0xBC..=0xC2 => true,
            0x51 => self.stun == 0 && self.recover == 0,
            0x52 => self.stun != 0 || self.recover != 0,
            // the early end's walk (0x1A20E0: gp-0x6AA4 = 1, gp-0x6AA0 = the end entry) or not; my frame from the end
            // entry's window start - p to its end, playing forward (0x1B7294; true outside that walk)
            0x6B => self.early.is_some(),
            0x6C => self.early.is_none(),
            0x6D => self.early.is_none_or(|(lo, hi)| self.frame + u32::from(p) >= lo && self.frame <= hi && self.dir > 0),
            // (0x1B5FB8) the opponent not entered by a class 0x1800 entry (a chain throw's next part)
            0x21 => self.opp_class != 0x1800,
            // (0x1B6194) the opponent's high (0x412) not past its last active frame, within 1792 mm
            0x40 => self.opp_level == 0x412 && self.opp_act[2] <= self.opp_act[1] && self.dist < 1792.0,
            // (0x1B7268) the opponent's move id; (0x1B7084) its +0x16A
            0x69 => self.opp_id == u32::from(p),
            // (0x1B6728) my Force spawn's entrance (0x25D010)
            0x84 => self.spawn == p,
            0xB0 => self.opp_16a == p,
            // (0x1B6FDC) my own +0x16A
            0x9D => v(5) == p,
            0x78 => me != p,
            // the opponent standing (+0xC8 & 0x407 == 2, 0x1B601C), down (& 4, 0x1B6400)
            0x26 => self.opp_state & 0x407 == 2,
            0x55 => self.opp_state & 4 != 0,
            0x56 => self.opp_state & 4 == 0,
            0x57 => self.opp_grounded && self.dist <= f32::from(p),
            0x58 => self.opp_state & 4 != 0 && self.off.unsigned_abs() >= 0x4000,
            // the opponent's frame against its move's first / last active frame (0x1B61CC..0x1B6264): to the first under /
            // at least / exactly p, to the last likewise; 0x47 not past the last by more than p (or no active frames)
            0x41..=0x46 => {
                let [first, last, f] = self.opp_act;
                let d = (if c < 0x44 { first } else { last }).wrapping_sub(f) as i16;
                [d < p as i16, d >= p as i16, d == p as i16].get(usize::from((c - 0x41) % 3)) == Some(&true)
            }
            0x47 => {
                let [first, last, f] = self.opp_act;
                f as i32 <= last as i32 + i32::from(p as i16) || first == 0
            }
            // the motion speed +0xCC at least / at most / p (0x1B708C..): Jin's 440 slows while 2 is held
            0xB1 => self.speed >= i32::from(p as i16),
            0xB2 => self.speed <= i32::from(p as i16),
            0xB3 => self.speed == i32::from(p as i16),
            // my attack connected (+0x258) and the opponent's class ([`Self::class`]) within p (+0x1C4); 0x14-0x17 take
            // class 2 / 6 .. 5 / 9 (0x1B55D0)
            2..=0x13 => self.hit && self.class() == Some(c) && self.dist <= f32::from(p),
            0x14..=0x17 => self.hit && self.class().is_some_and(|k| k == c - 0x12 || k == c - 0xE) && self.dist <= f32::from(p),
            0x18 | 0x1A => self.dist <= f32::from(p),
            0x19 | 0x1C => self.dist >= f32::from(p),
            // my hit connected (+0x258) and was not guarded (0x1B5F88), or was (0x1B5FA8); the opponent hit on the strong
            // side out of its counter window (0x1B6470)
            0x1E => self.hit && !self.blocked,
            0x1F => self.hit && self.blocked,
            0x59 => self.opp_strong,
            // my health +0x6BC is out: a K.O.'s reaction ends in its fall
            0x5E => self.health <= 0,
            // +0x88 (where the opponent is: 0 in front, 1, 3, 2) and the opponent's
            0x37..=0x3A => [0, 1, 3, 2].get(usize::from(c - 0x37)) == Some(&self.side),
            0x3B..=0x3E => [0, 1, 3, 2].get(usize::from(c - 0x3B)) == Some(&self.opp_side),
            // the push-out moved me (+0x6B0)
            0x53 => self.pushed,
            // the break presses: 1, 2, 1 + 2
            0x5A..=0x5C => self.breaks.get(usize::from(c - 0x5A)).copied().unwrap_or(false),
            // a point next frame on the floor or under it (0x1AF370 my rise then): game bone p; the hips within p of
            // the floor while they fall (+0x644)
            // shortcut: the floor's height taken as 0 (the fight's floor is the game's)
            0xD7 => self.at(l, p).is_some_and(|b| b[1] + self.next_rise() <= 0.0),
            0xD8 => self.hips[1] + self.next_rise() <= f32::from(p) && self.rise < 0.0,
            // the move's time +0x9C, the frames since the switch +0xA2 (0x1B62C0..): at least, under, p
            0x4B..=0x50 => {
                let (n, k) = if c < 0x4E { (self.time.1, c - 0x4B) } else { (self.ticks, c - 0x4E) };
                [n >= u32::from(p), n < u32::from(p), n == u32::from(p)].get(usize::from(k)) == Some(&true)
            }
            0x49 => true,
            // +0x19E == 0 / != 0: the screen's left / right side (the lists' paired entries: Paul held down on the right
            // takes 983 as the PS2, 984 on the left), with the back not turned
            // (0x1B64E0..) and with my back to the opponent (+0x82 > 0x4000) or not
            0x60..=0x65 => {
                let back = (if self.off < 0 { -self.off - 1 } else { self.off }) > 0x4000;
                self.right == (c & 1 != 0) && (c < 0x62 || back == (c < 0x64))
            }
            // my body's turn off the opponent (0x1B6098..: +0x80 signed, +0x82 its size): my back to it, not, one side,
            // the other, at least / under p, the sides beyond 90 and 110 degrees
            0x2D..=0x36 => {
                let (o, size) = (self.off, if self.off < 0 { -self.off - 1 } else { self.off });
                match c {
                    0x2D => size > 0x4000,
                    0x2E => size <= 0x4000,
                    0x2F => o < 0,
                    0x30 => o >= 0,
                    0x31 => size >= p as i16,
                    0x32 => size < p as i16,
                    0x33 => o >= 0x3FFF,
                    0x34 => o < 0 && o as u16 <= 0xBFFF,
                    0x35 => o >= 0x4E38,
                    _ => o < 0 && o as u16 <= 0xB1C6,
                }
            }
            // parries and reversals, read only by their walk (0x1A1AE0 with `att`, the attacker; 0x1B70EC..0x1B7540):
            // both facing (my +0x82 and the attacker's under 0x2AAA) or it turned away (its +0x82 at least 0x5556); 0xEB /
            // 0xF2 my hit this frame (+0x254: this walk's own); 0xEC-0xEF / 0xF3-0xF6 not +0x189, its hit level high,
            // mid, low, high or mid and its limbs (0x1B4ED8); 0xF0 / 0xF7 its move number p; 0xF1 / 0xF8 its move number
            // in my list from p (0x1B5138); 0xF9-0x106 as 0xEB-0xF8 (no +0x288)
            0xEB..=0x106 => self.att.is_some_and(|a| {
                let size = |o: i16| if o < 0 { -o - 1 } else { o };
                let c = if c >= 0xF9 { c - 0xE } else { c };
                let mine = size(self.off) < 0x2AAA;
                let at = if c >= 0xF2 { mine && size(a.off) >= 0x5556 } else { mine && size(a.off) < 0x2AAA };
                let level = |lv: &[u16]| !a.no_parry && lv.contains(&a.level) && limbs(a.limbs, p);
                at && match if c >= 0xF2 { c - 7 } else { c } {
                    0xEC => level(&[0x412]),
                    0xED => level(&[0x217]),
                    0xEE => level(&[0x10F]),
                    0xEF => level(&[0x412, 0x217]),
                    0xF0 => a.id == u32::from(p),
                    0xF1 => l.moves.numbers.iter().skip(usize::from(p)).take(256).take_while(|&&n| n != 0).any(|&n| u32::from(n) == a.id),
                    _ => true,
                }
            }),
            // the hips under / at least p over the floor (0x1B6DEC / 0x1B6E1C)
            // shortcut: the floor's height taken as 0 (the fight's floor is the game's)
            0xE5 => self.hips[1] < f32::from(p),
            0xE6 => self.hips[1] >= f32::from(p),
            // the walls' contact bits (0x1B6E54..): any point's, then point k's; 0x10 any bit
            0x6F => self.contact.iter().any(|&b| if p == 0x10 { b != 0 } else { u16::from(b) & p != 0 }),
            0x70..=0x75 => self.contact.get(usize::from(c - 0x70)).is_some_and(|&b| if p == 0x10 { b != 0 } else { u16::from(b) & p != 0 }),
            // (0x1B65FC) my +0x40: p 7 also 0x12, p 0x13 also 8
            0x77 => me == p || p == 7 && me == 0x12 || p == 0x13 && me == 8,
            // (0x1B6658..) the opponent's +0x40 == / != p; my / the opponent's +0x42 == / != p (+0x42 taken as +0x40: they
            // differ for Miharu 0x12 / 7, Eddy 0x13 / 8 and Combot 0 / 0x12 only, none of them the lists' p 4 / 0xE)
            0x79 | 0x7D => self.opp_char == p,
            0x7A | 0x7E => self.opp_char != p,
            0x7B => me == p,
            0x7C => me != p,
            // (0x1B6698) my +0x19D == p, the game's mode (0x1979A0, 4 in TEKKEN FORCE) and the round's state (gp-0x5340,
            // 18 while TEKKEN FORCE plays [V PCSX2 t4force3 #14]): the boss's intro 0x8000 picks its waiting move by them
            // (Heihachi's 1017 -> 1019 [V PCSX2 boss.p2s: motion 0x9FFC at placing])
            0x7F => p == u16::from(self.cpu),
            0xEA => self.input_phase == u32::from(p),
            0xC4 => self.force && p == 4,
            0xC5 => self.force && p == 18,
            0xC6 | 0xC7 => p == 0,
            0x8A..=0x90 => v(c - 0x8A) >= p,
            0x91..=0x97 => v(c - 0x91) <= p,
            0x98..=0x9E => v(c - 0x98) == p,
            0xA6 => true,
            0xAD => p == 0,
            _ => false,
        }
    }

    /// Effect `c` (a 0x8000 | c requirement, run by 0x1C15A8 when the entry is taken) on the variables.
    fn effect(&mut self, l: &MoveList, c: u16, p: u16) {
        // (0x1A1D28) the opponent's move; its variables (0x1C1FF0..); frames I cannot guard (+0x2C8); my hit level
        match c {
            0x69 => return self.gives = Some(p),
            // the camera's mode +0x168, kept at 1 through a throw (0x1C1E98)
            0xBD if self.pair == 0 || self.view != 1 => return self.view = p,
            0x29..=0x2B | 0x3E..=0x45 | 0x79 => return self.gives_var.push((c, p)),
            // the opponent's pushback: my last record (0x1C26E8, as it is now: a 0x73 after it changes mine only)
            0x7A => return self.gives_var.extend(self.push_rec.and_then(|r| u16::try_from(r).ok()).map(|r| (c, r))),
            0x49 => return self.nog = p,
            0x4A => return self.evade = p,
            // (0x1C23C8) the walls' heading +0x2B4 = my body turn +0x20 (as 0x1A568C reads it) + p: King's 1070 (0x8000)
            // takes 1071 at the wall it is swung into
            // (0x1C2450) +0x192: a wall breaks at once
            0x5C => return self.smash = p as u8 != 0,
            0x5B => {
                let t = if self.turn20 < 0.0 { self.turn20 + std::f32::consts::TAU } else { self.turn20 };
                return self.pushed_to = ((t * 10430.378) as i32 as u16).wrapping_add(p);
            }
            0x54 => return self.level = p,
            0xA8 => return self.sparks.push(Spark { kind: Spark::WALL_HIT, ..Spark::default() }),
            // (0x1C29D8) move p (0x1A03E8) into the move history, as a switch's
            0xA4 => {
                let m = l.dest(u32::from(p));
                return self.seen(l, (l.word(m, 5).unwrap_or(0) & 0xFFFF) as u16);
            }
            // the hands: 0xAD both, 0xAE the right, 0xAF the left to pose p >> 8 over p & 0xFF frames; 0xB0 both back
            0xB7 | 0xB8 => return self.face.command(c, p),
            0xAD..=0xB0 => {
                for (k, to) in self.hand_to.iter_mut().enumerate() {
                    if c == 0xAD || c == 0xB0 || c == 0xAE && k == 1 || c == 0xAF && k == 0 {
                        *to = (if c == 0xB0 { HANDS[k] } else { (p >> 8) as u8 }, (p as u8).max(1));
                    }
                }
                return;
            }
            _ => {}
        }
        let (f, t) = (self.frame as u16, self.time.1 as u16);
        let v = &mut self.var;
        match c {
            0x26..=0x28 => v.get_mut(usize::from(c - 0x26)).into_iter().for_each(|x| *x = p),
            0x2C => v[3] = p,
            0x2D => v[3] = v[3].wrapping_add(p),
            0x2E => v[3] = v[3].wrapping_sub(p),
            0x32 => v[4] = p,
            0x33 => v[4] = v[4].wrapping_add(p),
            0x34 => v[4] = v[4].wrapping_sub(p),
            0x35 => v[4] |= p,
            0x36 => v[4] &= p,
            0x2F => v[5] = p,
            0x30 => v[5] = v[5].wrapping_add(p),
            0x31 => v[5] = v[5].wrapping_sub(p),
            0x37 => v[6] = p,
            0x38 => v[6] = v[6].wrapping_add(p),
            0x39 => v[6] = v[6].wrapping_sub(p),
            // (0x1C20E8..) p with the move's time +0x9C, then with its frame +0x94
            0x3A => v[6] = p.wrapping_add(t),
            0x3B => v[6] = p.wrapping_sub(t),
            0x3C => v[6] = p.wrapping_add(f),
            0x3D => v[6] = p.wrapping_sub(f),
            // a throw's damage: 1 the partner's, 2 my own, 3 healed (0x1C1FB8)
            0x22..=0x24 => self.throw_dmg = (c as u8 - 0x21, p),
            // the turn mode +0x182 (0x1C21F8); the state +0xC8 (0x1C21B0)
            0x51 => self.turn = p as u8,
            0x53 => self.c8 = u32::from(p),
            0x47 => self.guard_win = p as u8,
            // the motion to blend into (0x1C25C0..0x1C25E8); the motion speed +0xCC (0x1C25EC)
            0x6F => self.other.1 = p,
            0x70 => self.other.0 = Some((l.dest(u32::from(p)), self.frame)),
            0x6E => self.motion = Some(l.dest(u32::from(p))),
            0x71 => self.other.2 = p,
            0x6A => self.speed = i32::from(p as i16),
            0x6B => self.speed = self.speed.wrapping_add(i32::from(p as i16)),
            // no push-out this frame (0x1C21C8: both fighters' +0x25E = p == 0)
            0x56 => self.no_push = p == 0,
            // the start frame +0x326 of a class 0x800 entry: p, my frame + p, - p, 0x1000 + p, 0x2000 + p, the move's
            // time +0x9C + p
            0x5D => self.start = p,
            0x5E => self.start = f.wrapping_add(p),
            0x5F => self.start = f.wrapping_sub(p),
            0x60 => self.start = 0x1000 + p,
            0x61 => self.start = 0x2000 + p,
            0x62 => self.start = p.wrapping_add(t),
            // the speed up +0x2F0 = p, or the launch's + p (0x1C278C / 0x1C279C); a float's speed away the launch's + p
            0x7E | 0x80 => {
                self.vy = if c == 0x80 { self.launched.0 } else { 0.0 } + f32::from(p as i16);
                self.float_start = self.vy;
            }
            0x81 if self.float => self.float_push(self.launched.1 + f32::from(p as i16), 255 - self.pushback.len().min(255)),
            // the hold +0x148 (0x1C2190); a pushback by block 3 record p (0x1C2638), along the touched wall's angle + p
            // (0x1C267C: +0x2B2 only); airborne +0x26F = p with the juggle's speeds cleared (0x1C2770); the root p over
            // the floor under the hips, the hips with it (0x1C280C)
            // shortcut: the floor's height 0 (the fight's floor is the game's)
            0x4B => self.hold = p as i16,
            0x4D => self.with_pair.0 = p as u8 != 0,
            0x4E => self.with_pair.1 = p as u8 != 0,
            0x4F => self.no_parry = p as u8 != 0,
            0x73 => self.push_record(l, u32::from(p)),
            0x74 => self.push_dir = self.wall.wrapping_add(p),
            0x76 => (self.air, self.float, self.vy, self.fall) = (p != 0, false, 0.0, 0.0),
            0x8A => {
                let y = f32::from(p);
                (self.hips[1], self.y) = (self.hips[1] + y - self.y, y);
            }
            // dust about my hips on the floor (0x1C1F60: 0x242458; the sound 0x221880 not yet)
            0x09 => self.sparks.push(Spark { kind: Spark::DUST, at: [self.hips[0] as i32, 0, self.hips[2] as i32], ..Spark::default() }),
            // a wall's dust across it about my hips (0x1C1FA0: 0x242628 by the touched wall's angle +0x290)
            0x0A => self.sparks.push(Spark { kind: Spark::WALL, at: self.hips.map(|v| v as i32), dir: [i32::from(self.wall), 0, 0], ..Spark::default() }),
            // the effects at bone p (0x1C1770..0x1C18F0, table 0x30C970): 0x0E a hit's (kinds 0, 1), 0x0F kinds 7, 8,
            // 0x10 kind 9 (the dust), 0x11 kind 5 (a guard's); 0x1B kind p & 0xFF at bone p >> 8; no direction
            // shortcut: 0x10's floor test (0x186C28 by the bone 0x10 / 0x14), 0x1A's point (0x1A8B88) and 0x0C / 0x0D's
            // character effects (0x23C978) are left out
            0x0E | 0x0F | 0x10 | 0x11 | 0x1B => {
                let (bone, kinds): (u16, &[u8]) = match c {
                    0x0E => (p, &[0, 1]),
                    0x0F => (p, &[7, 8]),
                    0x10 => (p, &[9]),
                    0x11 => (p, &[5]),
                    _ => (p >> 8, &[p as u8]),
                };
                // (a move effect's bone: past the helper points none)
                if bone < 0x6F {
                    let at = self.point(l, bone as u8, [0; 3]);
                    self.sparks.extend(kinds.iter().map(|&kind| Spark { kind, at, ..Spark::default() }));
                }
            }
            _ => {}
        }
    }
}

/// Two fighters, a frame as 0x19ABE0 runs it (t4core/RE.md, job t4core4): each one's update and pose, the push-out
/// (0x1A59A0), the hit test both ways (0x1A6F80 -> 0x1A5C08), the hit record (0x1A4458), damage (0x1A4A18) and the
/// reaction (0x1A2368), then the move steps by the frame's parity (0x1A6970).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fight {
    pub p: [Fighter; 2],
    /// The game's frame count (gp-0x6B54): its parity orders the move steps.
    count: u32,
    /// P2 is practice's dummy, its pad its own (0x19F704 -> 0x19E960): it gets up when down.
    pub dummy: bool,
    /// The dummy's pad is its guard (STAND GUARD 0x19EBC4, GUARD ALL 0x19ECD0): held only over P1's attack.
    pub dummy_guards: bool,
    /// The fight camera ([`Camera`], from practice's restart 62 frames before the start) and whether its screen side
    /// mirrors P1's pad (practice's rows: P1's side's pads, right is forward); else the caller gives each side's pad and
    /// screen side ([`Fighter::right`]) by its own camera.
    cam: Camera,
    sides: bool,
    /// The CPU (0x1C3D90) and the sides it plays: it runs every frame of the fight, its pad taken while `cpu_control`
    /// (the walks' input step, 0x197F28, after the hits); the game's mode for its rules (0x2A9878).
    pub cpu: Option<Box<cpu::Cpu>>,
    pub cpu_sides: [bool; 2],
    pub cpu_control: bool,
    pub cpu_mode: i32,
    /// The game's one rand() (0x2A3178): the CPU's and the event cameras' draws.
    pub rand: cpu::Rand,
    /// The event cameras' table and the one running ([`EventCamera`]).
    pub camera_events: std::sync::Arc<CameraEvents>,
    event: Option<EventCamera>,
    /// Each side's damage taken this frame (+0x29A: the hits' dealt and the throws') and the same undiluted (+0x298:
    /// the hits' slot damage +0x24), both cleared every frame (0x1A6E60): practice's DAMAGE line (0x1ACBA0).
    pub taken: [[i32; 2]; 2],
    /// The arena's walls whole ([`Fight::set_walls`]) and its breakable objects ([`Fight::set_breaks`]).
    walls: std::sync::Arc<[Wall]>,
    pub breaks: crate::breaks::Breaks,
    /// GAME OPTIONS' GUARD DAMAGE (0x35A46C, 0x197C28 from the save's +3 at the mode's start).
    pub guard_damage: bool,
}

impl Fight {
    /// Both in the stance face to face, P1's root at `at` facing `facing`, P2's hips `dist` mm before P1's (practice
    /// puts its dummy so, ok_tekken4_converter's row player too); `players`: both guard as players (+0x1A1), else P2
    /// as practice's dummy, which does not. Each is posed again over the stance's last 64 frames, as the look-at's body
    /// turn eases 1/16 a frame.
    pub fn new(l: [&MoveList; 2], at: [f32; 2], facing: u16, dist: f32, players: bool) -> Self {
        let mut a = Fighter::new(l[0], at, facing, true);
        let mut b = Fighter::new(l[1], [0.0; 2], facing.wrapping_add(0x8000), players);
        let ahead = turn([0.0, dist], facing);
        b.root = [a.hips[0] + ahead[0] - b.hips[0], a.hips[2] + ahead[1] - b.hips[2]];
        b.pose(l[1]);
        b.blend.mode = 0;
        let back = |f: &Fighter, l: &MoveList, k: u32| {
            let n = l.len(f.mv).max(1);
            (f.frame + n * 64 - 1 - k) % n + 1
        };
        let settle = |f: &mut Fighter, l: &MoveList, k: u32, head: [f32; 3]| {
            let (fr, clock) = (f.frame, f.clock[0]);
            (f.frame, f.opp_head) = (back(f, l, k), head);
            f.clock[0] = f.frame as i32 * 0x1000;
            f.pose(l);
            (f.frame, f.clock[0], f.blend.mode) = (fr, clock, 0);
        };
        let mut cam = Camera { w: 0.06, ..Camera::default() };
        for k in (0..64).rev() {
            settle(&mut a, l[0], k, b.bone(3));
            settle(&mut b, l[1], k, a.bone(3));
            if k < 62 {
                cam.step((&a, l[0]), (&b, l[1]), k == 61, None);
            }
        }
        // (where each sees the other from the start: the turn modes' +0x7C)
        (a.to, b.to) = (angle_to(a.hips, b.hips), angle_to(b.hips, a.hips));
        Fight {
            p: [a, b],
            count: 0,
            dummy: false,
            dummy_guards: false,
            cam,
            sides: false,
            cpu: None,
            cpu_sides: [false; 2],
            cpu_control: false,
            cpu_mode: 0,
            rand: cpu::Rand::default(),
            camera_events: Default::default(),
            event: None,
            taken: [[0; 2]; 2],
            walls: std::sync::Arc::new([]),
            breaks: crate::breaks::Breaks::default(),
            guard_damage: false,
        }
    }

    /// The arena's walls (fight space, mm) for both fighters.
    pub fn set_walls(&mut self, walls: std::sync::Arc<[Wall]>) {
        for f in &mut self.p {
            f.wall_last = Vec::new();
        }
        self.walls = walls;
        self.stand_walls();
    }

    /// The arena's breakable objects (`t4_breaks`): their quads in the walls till they break.
    pub fn set_breaks(&mut self, breaks: crate::breaks::Breaks) {
        self.breaks = breaks;
        self.stand_walls();
    }

    /// Both fighters' walls: the arena's, less the quads of the objects broken (0x206D28: their walls' +0x5C &= ~1).
    fn stand_walls(&mut self) {
        let mut of = vec![None; self.walls.len()];
        for (k, r) in self.breaks.records.iter().enumerate() {
            for &q in &r.quads {
                if let Some(o) = of.get_mut(q) {
                    *o = Some(k);
                }
            }
        }
        let (walls, brk): (Vec<Wall>, Vec<Option<usize>>) = (self.walls.iter().zip(of)).filter(|(_, o)| !o.is_some_and(|k| self.breaks.ended(k))).map(|(w, o)| (*w, o)).unzip();
        let (walls, brk): (std::sync::Arc<[Wall]>, std::sync::Arc<[Option<usize>]>) = (walls.into(), brk.into());
        for f in &mut self.p {
            (f.walls, f.wall_brk) = (std::sync::Arc::clone(&walls), std::sync::Arc::clone(&brk));
        }
    }

    /// The fight camera runs ([`Fight::cam`]) and the players' pads are read by its screen side (each pad as given
    /// on its side of the start, P1's on the left: practice's rows), as the PS2's every fight.
    pub fn practice_camera(&mut self) {
        self.sides = true;
    }

    /// The fight camera started again where the two stand now (0x2182E0's restart and the 61 frames after it, as
    /// [`Fight::new`]'s), the floor `under` its eye as [`Fight::eye_floor`]'s: after they were moved onto their
    /// area's spots.
    pub fn restart_camera(&mut self, l: [&MoveList; 2], under: impl Fn([f32; 3], f32) -> f32) {
        let mut cam = Camera { w: 0.06, ..Camera::default() };
        for k in 0..62 {
            cam.step((&self.p[0], l[0]), (&self.p[1], l[1]), k == 0, None);
            cam.eye_floor = under(cam.place, cam.eye_floor);
        }
        self.cam = cam;
    }

    /// No event camera running (TEKKEN FORCE's start: the fight's intro camera dropped).
    pub fn end_event(&mut self) {
        self.event = None;
    }

    /// The fight camera's frame on the two as they stand (TEKKEN FORCE's: the player and a point ahead, 0x25CC18).
    pub fn step_camera(&mut self, l: [&MoveList; 2]) {
        self.cam.step((&self.p[0], l[0]), (&self.p[1], l[1]), false, None);
    }

    /// The fight camera as a PCSX2 state has it (0x1CCC040: place, look-at, yaw +0x2C, pitch +0x28, rise +0x38), past its first 60
    /// frames (+0x48 = 120) at the weight 0.06.
    pub fn set_camera(&mut self, place: [f32; 3], at: [f32; 3], yaw: u16, pitch: i32, rise: f32) {
        self.cam = Camera { place, at, yaw, pitch, rise, w: 0.06, frames: 120, ..std::mem::take(&mut self.cam) };
    }

    /// The floor under the fight camera's eye (+0x44, 0x218F10) its pitch looks over: `under` the floor's height under
    /// the place (mm) given the last (kept where there is none).
    /// shortcut: under the place of the frame before, not this frame's eye; upgrade with 0x218F10's point.
    pub fn eye_floor(&mut self, under: impl FnOnce([f32; 3], f32) -> f32) {
        self.cam.eye_floor = under(self.cam.place, self.cam.eye_floor);
    }

    /// The camera's place and the point it looks at (mm, the fight's floor at 0): the fight camera's under an event
    /// camera's share.
    pub fn camera(&self) -> ([f32; 3], [f32; 3]) {
        let (place, at, _) = self.view();
        (place, at)
    }

    /// [`Fight::camera`] and its field of view (degrees across).
    pub fn view(&self) -> ([f32; 3], [f32; 3], f32) {
        let fight = (self.cam.place, self.cam.at, FIGHT_FOV);
        self.event.as_ref().map_or(fight, |e| e.over(fight))
    }

    /// The camera manager's event slot a frame (0x21EFC0: the slot's mode, then the director 0x21F998 while none runs
    /// or it ends).
    /// shortcut: one slot (the PS2 keeps three, the older fading out under the newer)
    fn events(&mut self, l: [&MoveList; 2]) {
        let mut rand = std::mem::take(&mut self.rand);
        let mut ev = self.event.take();
        // 0x21FAC4 checks the slot before starting a distance shot. A
        // throw handing back to the fight must finish its last frame.
        let free = ev.is_none();
        if let Some(e) = ev.as_mut() {
            let on = e.step(self, l, self.cam.eye_floor, &mut rand);
            self.cam.cut |= std::mem::take(&mut e.restart);
            if !on {
                ev = None;
            }
        }
        // A new move camera takes precedence over the proximity shot.
        // A proximity shot easing out must not select itself again on every frame.
        let proximity = ev.as_ref().is_some_and(|e| matches!(e.director, Some(DirectorShot::Close { .. } | DirectorShot::Vertical)));
        let action = self.p.iter().any(|p| p.pair > 0 || (4..=9).contains(&p.view) && p.landed || (10..=13).contains(&p.view));
        if free || action && (proximity || ev.as_ref().is_none_or(|e| e.director.is_none() && e.ending != 0)) {
            if let Some(n) = EventCamera::pick(self, l, &mut rand) {
                ev = Some(n);
            }
        }
        // (a scripted camera running places the fight camera at once each frame, 0x217D58)
        self.cam.cut |= ev.as_ref().is_some_and(|e| e.script.is_some());
        (self.event, self.rand) = (ev, rand);
    }

    /// An event camera runs (the camera manager's slot mode not 0), shown or not (its share 0 at its end's last frames
    /// while a fighter is still in the throw).
    pub fn event_camera(&self) -> bool {
        self.event.is_some()
    }

    /// The wall and impact shots can put the eye outside a confined arena.
    pub fn needs_camera_clearance(&self) -> bool {
        self.event.as_ref().is_some_and(|e| e.w > 0.0 && matches!(e.director, Some(DirectorShot::Wall | DirectorShot::Impact { .. })))
    }

    /// The running event camera's id (+0x04: a shot under 30, from 30 scripted camera id - 30) and its share of the
    /// picture (+0x88).
    pub fn event_id(&self) -> Option<(u16, f32)> {
        self.event.as_ref().filter(|e| e.director.is_none()).map(|e| (e.id, e.w))
    }

    /// PRACTICE's combo counter a frame (0x1ACBA0, P1 on the dummy; 0x2AFC78 +0x2DC..+0x320): the chain runs (+0x320)
    /// from a hit of mine until the dummy stands in its shortcut 1, 2, 4 or 9 again; while it runs each frame the dummy
    /// takes damage counts a hit (as a throw's partner only once per throw move of mine, +0x2E4, or in a move of +0x28
    /// bit 24) and adds the damage; from 2 hits, or in a throw without +0x28 bit 25 on either move, the line shows the
    /// hits (99 at most) and the damage (999 at most) for 180 frames (+0x2E8 / +0x2F0 / +0x2EC). Outside a chain a
    /// throw's first move (+0x14C 1 against -1) counts too; else the counts start over.
    /// shortcut: the chain's other ends (move +0x28 bit 20 with shortcuts 7 / 10, +0x15C, +0x178 = 3) and the dummy's
    /// +0x256 / +0x257 / +0x27A are left out; upgrade with their traces.
    pub fn combo(&self, own: [&MoveList; 2], lent: [&MoveList; 2], c: &mut Combo) {
        let [a, d] = &self.p;
        let list = |k: usize| if self.p[k].borrowed { lent[k] } else { own[k] };
        let flags = |k: usize| {
            let (l, m) = resolve(list(k), self.p[k].mv);
            l.word(m, 10).unwrap_or(0)
        };
        if a.new_motion {
            c.throw = a.pair > 0;
        }
        let ends = [1, 2, 4, 9].map(|k| own[1].alias(k));
        if flags(0) & 0x10_0000 == 0 && !d.borrowed && ends.contains(&d.mv) {
            c.live = false;
        }
        if a.hit {
            c.live = true;
        }
        let dmg = self.taken[1][0].unsigned_abs();
        let show = |c: &mut Combo| {
            c.shown = (c.hits.min(99), c.sum.min(999));
            c.frames = 180;
        };
        if c.live {
            if dmg != 0 {
                if d.pair >= 0 || std::mem::take(&mut c.throw) || flags(1) & 0x100_0000 != 0 {
                    c.hits += 1;
                }
                c.sum += dmg;
                if c.hits >= 2 || (a.pair != 0 || d.pair != 0) && (flags(0) | flags(1)) & 0x200_0000 == 0 {
                    show(c);
                } else {
                    c.frames = 0;
                }
            }
        } else if a.pair == 1 && d.pair == -1 && dmg != 0 {
            c.hits += 1;
            c.sum += dmg;
            show(c);
        } else {
            (c.hits, c.sum) = (0, 0);
        }
        (c.hits, c.sum) = (c.hits.min(99), c.sum.min(999));
        c.frames = c.frames.saturating_sub(1);
    }

    /// The frames run since the fight started.
    pub fn frames(&self) -> u32 {
        self.count
    }

    /// One frame: each side's pad (PS2 bits, [`pad_bits`]). Each side's hit this frame: the damage it dealt and whether
    /// it was guarded.
    pub fn step(&mut self, l: [&MoveList; 2], pads: [u16; 2]) -> [Option<(u32, bool)>; 2] {
        self.step_lent(l, [l[1], l[0]], pads)
    }

    /// As [`Fight::step`], `lent` each side's opponent's list as it plays it ([`MoveList::lent`]).
    pub fn step_lent(&mut self, own: [&MoveList; 2], lent: [&MoveList; 2], pads: [u16; 2]) -> [Option<(u32, bool)>; 2] {
        // (the list each one plays now)
        let lists = |p: &[Fighter; 2]| [0, 1].map(|i| if p[i].borrowed { lent[i] } else { own[i] });
        self.count = self.count.wrapping_add(1);
        for (i, f) in self.p.iter_mut().enumerate() {
            f.cpu = self.cpu_sides[i] || (i == 1 && self.dummy);
            f.sparks.clear();
            f.named.clear();
            f.floor.clone_from(&self.camera_events.floor);
        }
        let l0 = lists(&self.p);
        // the cameras (0x217268, before the move steps): the fight camera on the points of the frame before, then the
        // event cameras
        if self.sides {
            // (a running scripted camera places it: its eye while it shows whole)
            let shown = self.event.as_ref().filter(|e| e.w > 0.99).map(|_| self.camera().0);
            self.cam.step((&self.p[0], l0[0]), (&self.p[1], l0[1]), false, shown);
            self.events(l0);
        }
        let due = [0, 1].map(|i| self.p[i].throw_due(l0[i]));
        let places = [0, 1].map(|i| {
            let f = &self.p[i];
            (f.hips, (f.root, f.anchor, f.facing, f.pair, f.yaw, f.taken(l0[i], due[i])))
        });
        // the move steps at the frame's start (0x1A6B50 -> 0x1A2740); a throw: a due class 0x1800 entry first gives the
        // partner the reaction move (+0x34) of the throw move's hit record, by an entry of class 0x1ED6 at frame 1
        // (0x1A19B8), and the partner's move step runs before the thrower's
        // (a chain throw's: the motion's end entry, ok_tekken4_converter 34651b9)
        let thrower = due.iter().position(Option::is_some);
        for i in if thrower == Some(0) { [1, 0] } else { [0, 1] } {
            let l = lists(&self.p);
            let [a, b] = &mut self.p;
            let (f, o, lf, lo) = if i == 0 { (a, b, l[0], l[1]) } else { (b, a, l[1], l[0]) };
            move_step(f, o, [lf, lo], own[i], lent[i], places.get(1 - i).copied().unwrap_or_default(), [thrower == Some(i), thrower == Some(1 - i)], due[1 - i]);
        }
        let l = lists(&self.p);
        // the updates (0x1B0E78: P1's, then P2's, which reads P1's hips as P1's update moved them, before its pose); then
        // each pose (0x197FF0), the look-at taking the opponent's head as it stands
        let mut hips = [self.p[1].hips, self.p[0].hips];
        for k in 0..2 {
            if k == 1 {
                hips[1] = self.p[0].before;
            }
            let (head, evade) = (self.p[1 - k].bone(3), self.p[1 - k].evade);
            let f = &mut self.p[k];
            (f.opp_head, f.opp_evade, f.opp_height) = (head, evade, aim_height(l[1 - k]));
            // (0x1A58E0 clears +0x25E before the timed effects)
            f.no_push = false;
            f.timed_effects(l[k]);
            f.update(l[k], hips[k]);
        }
        {
            let [a, b] = &mut self.p;
            give(a, b, own[1], l[0]);
            give(b, a, own[0], l[1]);
        }
        // (0x197FF0 -> 0x1A6430 after both poses) a fighter whose move step switched moves takes the new move's wall
        // entries at once (0x1A1C28 -> 0x1A09D8: the entries whose list has 0x76, by this pose's contacts): due at frame
        // 1, the move step, its timed effects, the update and the pose again
        let hips = [self.p[1].hips, self.p[0].hips];
        for k in 0..2 {
            let f = &mut self.p[k];
            if !f.switched {
                continue;
            }
            if let Some((to, opt, _)) = f.walk_list(l[k], f.mv, f.frame, false, true) {
                f.frame = 1;
                f.take(l[k], to, opt, 1);
                f.timed_effects(l[k]);
                f.update(l[k], hips[k]);
            }
        }
        // then the walls move the roots and the hips (0x1B8F00); a pair, a throw's (+0x14C) with both +0x188 or either's
        // +0x193, both by the larger correction
        let [a, b] = &mut self.p;
        if (a.pair != 0 || b.pair != 0) && a.with_pair.0 && b.with_pair.0 || a.with_pair.1 || b.with_pair.1 {
            let len = |o: [f32; 2]| o[0] * o[0] + o[1] * o[1];
            let o = if len(b.wall_off) < len(a.wall_off) { a.wall_off } else { b.wall_off };
            (a.wall_off, b.wall_off) = (o, o);
        }
        for f in &mut self.p {
            let o = std::mem::take(&mut f.wall_off);
            f.root = [f.root[0] + o[0], f.root[1] + o[1]];
            f.hips = [f.hips[0] + o[0], f.hips[1], f.hips[2] + o[1]];
            // (the body with them: PCSX2's push-out spheres +0x4B4 are where the walls held the body)
            f.bones.iter_mut().for_each(|b| (b[0], b[2]) = (b[0] + o[0], b[2] + o[1]));
            f.mats.iter_mut().for_each(|m| (m[3][0], m[3][2]) = (m[3][0] + o[0], m[3][2] + o[1]));
        }
        // the frames the walls gave the breakable objects (0x1B7AB0: +0x10, the last write wins), their scripts
        // (0x20D6F8) and the walls of those that broke (0x206D28)
        for f in &mut self.p {
            for (o, frames) in std::mem::take(&mut f.brk_hits) {
                log::debug!(target: "t4brk", "frame {}: object {o} takes {frames} (move {} frame {}, +0x166 {}, +0x208 {:.3})", self.count, f.mv, f.frame, f.took, f.head_on);
                self.breaks.hit(o, frames);
            }
        }
        let broken = |b: &crate::breaks::Breaks| (0..b.records.len()).filter(|&k| b.ended(k)).count();
        let was = broken(&self.breaks);
        self.breaks.step();
        if broken(&self.breaks) != was {
            self.stand_walls();
        }
        // 0x1B0FE0: the hips' rise since the last frame (+0x644)
        for f in &mut self.p {
            (f.rise, f.was_y) = (f.hips[1] - f.was_y, f.hips[1]);
        }
        // 0x1A4FA0, 0x1B4E40, the push-out 0x1A59A0
        let [a, b] = &mut self.p;
        let d = ((a.hips[0] - b.hips[0]).powi(2) + (a.hips[2] - b.hips[2]).powi(2)).sqrt();
        (a.dist, b.dist) = (d, d);
        (a.opp_side, b.opp_side) = (b.side, a.side);
        (a.opp_state, b.opp_state) = (b.state(), a.state());
        a.see(b, l[1]);
        b.see(a, l[0]);
        a.end_points(l[0]);
        b.end_points(l[1]);
        let attacking = l.iter().zip([&*a, &*b]).all(|(l, f)| l.word(f.mv, 12).unwrap_or(0) & 0xFF != 0);
        // (none while either's +0x25E: the effect 0x56, or a throw's +0x14C)
        let push = if [&*a, &*b].iter().any(|f| f.no_push || f.thrown) { ([0.0; 2], [0.0; 2]) } else { push_out(&a.body(), &b.body(), attacking) };
        for (f, p) in [(&mut *a, push.0), (&mut *b, push.1)] {
            f.pushed = p != [0.0; 2];
            // (the anchor +0x14 stays where the pose put it: a switch's root is from it before the push-out)
            f.root = [f.root[0] + p[0], f.root[1] + p[1]];
            f.hips = [f.hips[0] + p[0], f.hips[1], f.hips[2] + p[1]];
        }
        // (the particles' frame: before the hit test, as PCSX2's mist hits)
        for (f, l) in self.p.iter_mut().zip(l) {
            f.mist_step(l);
        }
        // 0x1A6DD8 clears last frame's hit flags; the hit test per pair 0x1A6F80 -> 0x1A5C08, the hit record 0x1A4458
        // and the reaction 0x1A2368
        for f in &mut self.p {
            (f.struck_now, f.strong, f.late, f.reversal) = (false, false, false, 0);
        }
        let mut dealt = [None; 2];
        self.taken = [[0; 2]; 2];
        for i in [0, 1] {
            let [a, b] = &mut self.p;
            let (s, o, ls, lo) = if i == 0 { (a, b, l[0], l[1]) } else { (b, a, l[1], l[0]) };
            if let Some((d, guarded, raw)) = strike(s, o, 1 - i, ls, lo, self.guard_damage) {
                dealt[i] = Some((d, guarded));
                self.taken[1 - i][0] += d as i32;
                self.taken[1 - i][1] += raw as i32;
            }
        }
        // a throw's damage (0x1A5F68 -> 0x1A4880): my own (kind 2) less what heals me (3), as a partner the thrower's
        // kind 1; an amount of 0 is +0x152
        let mut thrown = [0i32; 2];
        for i in [0, 1] {
            let [a, b] = &self.p;
            let (s, o) = if i == 0 { (a, b) } else { (b, a) };
            let amount = |f: &Fighter| if f.throw_dmg.1 != 0 { u32::from(f.throw_dmg.1) } else { f.dmg };
            let mut d = match s.throw_dmg.0 {
                2 => amount(s) as i32,
                3 => -(amount(s) as i32),
                _ => 0,
            };
            if s.thrown && o.throw_dmg.0 == 1 {
                d += amount(o) as i32;
            }
            thrown[i] = d;
        }
        for ((f, d), t) in self.p.iter_mut().zip(thrown).zip(&mut self.taken) {
            f.health -= d;
            t.iter_mut().for_each(|t| *t += d);
        }
        let mut pads = pads;
        if let Some(cpu) = self.cpu.as_mut() {
            for k in (0..2).filter(|&k| self.cpu_sides[k]) {
                let pad = cpu.pad(&mut self.rand, k, [&self.p[0], &self.p[1]], l, self.count, self.cpu_mode);
                pads[k] = if self.cpu_control { pad } else { 0 };
            }
        }
        self.walks_lent(own, lent, pads);
        dealt
    }

    /// The walks 0x1A6970 (0x1A6508: 0x1A5660 from the hips after the push-out) with each side's pad, P1 first on odd
    /// frames: the frame's end (practice takes a row's first pad so before its first frame).
    pub fn walks(&mut self, l: [&MoveList; 2], pads: [u16; 2]) {
        self.walks_lent(l, [l[1], l[0]], pads);
    }

    /// As [`Fight::walks`], with the lists lent ([`Fight::step_lent`]).
    fn walks_lent(&mut self, own: [&MoveList; 2], lent: [&MoveList; 2], mut pads: [u16; 2]) {
        let l = [0, 1].map(|i| if self.p[i].borrowed { lent[i] } else { own[i] });
        // the practice dummy's pad: down (+0xC8 & 4) it holds up, which gets it up; by default (behaviour 4) only in a
        // move it entered by its own end destination (+0x15C = move +0x10: it lies there)
        // STAND GUARD / GUARD ALL hold their guard from P1's first active frame - 1 (- 2 for moves +0x14 0x250B, 0x2565,
        // 0x61CC) to its last
        // shortcut: GUARD ALL's frames 9 / 15 of a move without active frames (back off its side, forward past 2 m) are
        // left out
        let (a, act) = (&self.p[0], l[0].word(self.p[0].mv, 12).unwrap_or(0));
        let early = u32::from(matches!(l[0].word(a.mv, 5).unwrap_or(0) & 0xFFFF, 0x250B | 0x2565 | 0x61CC));
        if self.dummy && self.dummy_guards && !(act & 0xFF != 0 && a.frame + 1 + early >= act & 0xFF && a.frame <= act >> 8 & 0xFF) {
            pads[1] = 0;
        }
        let b = &self.p[1];
        if self.dummy && b.state() & 4 != 0 && (b.guard != 0 || b.came == l[1].word(b.mv, 4).unwrap_or(0) & 0xFFFF) {
            pads[1] = 0x1000;
        }
        // the practice camera's yaw (0x217C20 at 0x218134..0x2182CC): toward the line from the left fighter to the right
        // one, left where it is while that is within 25 degrees of it (x 1 + 2.6 (1 - d / 800) under 800 mm apart) and
        // under 300 mm apart; then P1's screen side (0x216E30: pelvis b13's screen x +0xDA8 against the opponent's), by
        // which 0x19DBE0 reads the pad (table 0x30AF10 + 18: on the right, left is forward)
        // shortcut: the camera's own points (0x21E0B0) are taken as the pelvis, the screen x as along the yaw (no
        // perspective) and its other rules (+0x48 < 60 frames, +0x168 0x13 / 0x16) are left out
        // P1's screen side by the camera the frame's start stepped (0x216E30 after 0x217268)
        // (each player's pad as given on its side of the start, P1 on the left; the CPU's its own)
        if self.sides {
            let [a, b] = &self.p;
            let right = Camera::right(self.camera(), a.bone(13), b.bone(13));
            let was = std::mem::replace(&mut self.cam.side, right);
            let mirror = |p: u16| p & !0xA000 | (p & 0x2000) << 2 | (p & 0x8000) >> 2;
            for k in (0..2).filter(|&k| !self.cpu_sides[k]) {
                if right {
                    pads[k] = mirror(pads[k]);
                }
                // (the frame before's pad, as the player gave it, read by this side too)
                if was != right {
                    self.p[k].prev = mirror(self.p[k].prev);
                }
            }
            (self.p[0].right, self.p[1].right) = (right, !right);
        }
        let order = if self.count & 1 == 1 { [0, 1] } else { [1, 0] };
        for i in order {
            let [a, b] = &mut self.p;
            let (s, o) = if i == 0 { (a, b) } else { (b, a) };
            let lent_o = o.borrowed;
            walk(s, o, [own[i], own[1 - i]], [lent[i], lent[1 - i]], pads.get(i).copied().unwrap_or(0), lent_o);
        }
    }
}

/// The fight camera (0x217C20, state 0x1CCC040; ok_tekken4_converter's row player, job t4core19): its place +0x00 and the
/// point it looks at +0x10, its yaw +0x2C (65536 a turn), its pitch +0x28, the rise +0x38, the floor under its eye +0x44
/// and its frames +0x48; and P1's screen side (+0x19F: 1 on the right) its yaw target follows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Camera {
    place: [f32; 3],
    at: [f32; 3],
    yaw: u16,
    pitch: i32,
    rise: f32,
    eye_floor: f32,
    /// The ease's weight +0x24.
    w: f32,
    frames: u32,
    side: bool,
    /// An event camera cut in or out (+0x3C, 0x2178E0): the next frame starts again (0x217C20's restart).
    cut: bool,
}

/// The fight camera's distance (0x21EC50): both points pushed 500 mm out from the look-at `at` along the floor, seen
/// from `eye` toward `at` (0x2167C8 -> 0x1D6178, up (0, -1, 0)) in 16 mm steps; 4000 x their x apart / 270 + 1120
/// or 40 x their y apart, the more, 4 m at the least (100 m at most).
fn far(a: [f32; 3], b: [f32; 3], at: [f32; 3], eye: [f32; 3]) -> f32 {
    let out = |p: [f32; 3]| {
        let (dx, dz) = (p[0] - at[0], p[2] - at[2]);
        let n = (dx * dx + dz * dz).sqrt();
        if n > 0.0 {
            [p[0] + dx / n * 500.0, p[1], p[2] + dz / n * 500.0]
        } else {
            p
        }
    };
    let f = normalize([at[0] - eye[0], at[1] - eye[1], at[2] - eye[2], 0.0]);
    let x = normalize(cross([0.0, -1.0, 0.0, 0.0], f));
    let y = cross(f, x);
    let seen = |p: [f32; 3]| {
        let q = [p[0] - eye[0], p[1] - eye[1], p[2] - eye[2], 0.0];
        [(dot3(x, q) * 0.0625) as i32, (dot3(y, q) * 0.0625) as i32]
    };
    let (sa, sb) = (seen(out(a)), seen(out(b)));
    let w = ((sb[0] - sa[0]).abs() as f32 * 4000.0 / 270.0 + 1120.0).max((sb[1] - sa[1]).abs() as f32 * 4000.0 / 100.0);
    w.clamp(4000.0, 100000.0)
}

/// `a` + (`b` - `a`) `t`.
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let mut o = a;
    o.iter_mut().zip(b).for_each(|(x, y)| *x += (y - *x) * t);
    o
}

/// The heights over the floor of a stance's camera point, by character +0x40 (0x31A3C8).
const STANCE_Y: [f32; 20] = [1007.5, 1074.5, 950.5, 1061.0, 1029.0, 951.5, 1052.5, 955.5, 1026.0, 1042.5, 924.0, 985.5, 1011.5, 951.5, 1039.0, 1094.0, 1088.0, 1201.0, 955.5, 1026.0];

impl Camera {
    /// A player's point (0x21DE88 -> 0x2CB280 + 0x10 + 16 +0x3C, before the frame's steps): game bone 0, or in the stance
    /// the root at the floor's height + its character's (0x31A3C8); Christie (8), Steve (16) and Marduk (17) the anchor
    /// +0x14 (track 0) instead (Christie's at bone 0's height, theirs from the stance's). Then at least 970 over its floor
    /// (0x21E980).
    /// shortcut: the floor's height taken as 0 (the fight's floor is the game's); the table 0x31A418 of characters +0x42
    /// = 0x12 is left out (no PAL fighter has it)
    pub fn point(f: &Fighter, l: &MoveList) -> [f32; 3] {
        let b = f.bone(0);
        let stance = f.mv == l.stance();
        let tall = STANCE_Y.get(usize::from(l.character)).copied().unwrap_or(1000.0);
        let p = match l.character {
            8 => [f.anchor[0], b[1], f.anchor[1]],
            16 | 17 => [f.anchor[0], if stance { tall } else { b[1] }, f.anchor[1]],
            _ if stance => [f.root[0], tall, f.root[1]],
            _ => b,
        };
        [p[0], p[1].max(970.0), p[2]]
    }

    /// Both players' [`Camera::point`]s, each over its own floor (0x21E0C8: 0x187808's floor under the hips +0x4C,
    /// 0x1CE9520 + 0x54 p) less the lower one (the fight's floor at 0, as the camera's frame).
    pub fn points(a: (&Fighter, &MoveList), b: (&Fighter, &MoveList)) -> [[f32; 3]; 2] {
        let h = [a.0, b.0].map(|f| f.floor.as_ref().map_or(0.0, |fl| f.floor_at(fl, crate::Vec3::new(f.hips[0], 0.0, f.hips[2]))));
        let low = h[0].min(h[1]);
        let mut p = [Self::point(a.0, a.1), Self::point(b.0, b.1)];
        p[0][1] += h[0] - low;
        p[1][1] += h[1] - low;
        p
    }

    /// One frame of 0x217C20 on the players' points (`snap` the restart's at 0x2182E0): the yaw toward the line between
    /// them (0x21E2E0) turned by P1's screen side, the nearest of the two while the frames +0x48 < 60, else kept within 25
    /// degrees x (1 + 2.6 (1 - d / 800)) under 800 mm apart and held under 300 mm; the look-at between the points by their
    /// distances from the camera (0x21EAB0), the eye 4 m off it along the yaw, pitched toward 1 m over the floor (+0x28 by
    /// 0.05 a frame, at most 15 degrees down: 0x2186AC), risen 1.5 mm a unit the yaw is past 25 degrees off the line (+0x38:
    /// 15 up / 5 down a frame, not past 195; down while a throw pairs them, +0x14C) and both eased by the weight of the
    /// camera modes +0x168 (0x31A1F0; 0.06, 0x21E320).
    /// The event director runs after this step. Camera codes 0x13 and 0x16 affect yaw here.
    fn step(&mut self, a: (&Fighter, &MoveList), b: (&Fighter, &MoveList), snap: bool, event: Option<[f32; 3]>) {
        const U: f32 = std::f32::consts::TAU / 65536.0;
        // (0x217C20's restart flag places the camera at once, 0x2182E0: a restart, a cut (+0x3C) or a scripted camera
        // running (the slots' modes 2, 0x217D58); the yaw's rules do not read it)
        let placed = snap || std::mem::take(&mut self.cut);
        let s16 = |v: u16| i32::from(v as i16);
        let ((a, la), (b, lb)) = (a, b);
        let [pa, pb] = Self::points((a, la), (b, lb));
        let (dx, dz) = (pb[0] - pa[0], pb[2] - pa[2]);
        let d = (dx * dx + dz * dz).sqrt();
        let mut line = 0u16.wrapping_sub((dz.datan2(dx) * 10430.378) as i32 as u16);
        let old = self.yaw;
        // (0x217FDC..0x2180A8) the view of the frame before (place to look-at, flat) within 15 degrees of the line either
        // way (one before the other): the nearer of the two too
        let unit = |x: f32, z: f32| {
            let n = (x * x + z * z).sqrt();
            if n > 0.0 {
                [x / n, z / n]
            } else {
                [0.0; 2]
            }
        };
        let (v, u) = (unit(self.at[0] - self.place[0], self.at[2] - self.place[2]), unit(dx, dz));
        let along = (v[0] * u[0] + v[1] * u[1]).abs() > 0.261_799_4f32.dcos();
        if snap || self.frames < 60 || a.view == 0x16 || b.view == 0x16 || along {
            if !snap && !(-0x3FFF..0x4000).contains(&s16(line.wrapping_sub(old))) {
                line = line.wrapping_add(0x8000);
            }
        } else if self.side {
            line = line.wrapping_add(0x8000);
        }
        let k = if d < 800.0 { (1.0 - d / 800.0) * 2.6 + 1.0 } else { 1.0 };
        let zone = if snap || self.frames < 60 { 0 } else { (k * 25.0 * 65536.0 / 360.0) as i32 };
        let off = s16(line.wrapping_sub(old));
        if let Some(eye) = event {
            self.yaw = Self::beside(pa, pb, eye, self.side);
        } else if snap || d >= 300.0 && a.view != 0x13 && b.view != 0x13 && off.abs() > zone {
            self.yaw = line.wrapping_sub((zone * off.signum()) as u16);
        }
        let (da, db) = if placed { (1.0, 1.0) } else { (dist3(pa, self.place), dist3(pb, self.place)) };
        let at = mix(pa, pb, da / (da + db));
        let (s, c) = (f32::from(self.yaw) * U).dsin_cos();
        // the distance (0x21EC50) seen from the place of the frame before; at the restart from one guessed along the
        // yaw, 4 m and 4.5 m more per 5.4 m the points stand past 2 m apart (0x2182E0..0x218410)
        let from = if placed {
            let g = if d < 2000.0 { 4000.0 } else { (d - 2000.0) * 4500.0 / 5400.0 + 4000.0 };
            [at[0] + g * s, at[1], at[2] + g * c]
        } else {
            self.place
        };
        let f21 = far(pa, pb, at, from);
        let want = (-s16(((self.eye_floor + 1000.0 - at[1]).datan2(f21) * 10430.378) as i32 as u16)).min(0xAAA);
        self.pitch = if placed { want } else { ((want - self.pitch) as f32 * 0.05 + self.pitch as f32) as i32 };
        let (ps, pc) = (-(self.pitch as f32) * U).dsin_cos();
        let mut eye = [at[0] + f21 * pc * s, at[1] + f21 * ps, at[2] + f21 * pc * c];
        let past = ((s16(line.wrapping_sub(old)).abs() - 0x11C7) as f32 * 1.5).max(0.0);
        if a.pair != 0 || b.pair != 0 {
            self.rise = (self.rise - 5.0).max(0.0);
        } else if self.rise < past && self.rise < 195.0 {
            self.rise = past.min(self.rise + 15.0);
        } else if past < self.rise {
            self.rise = past.max(self.rise - 5.0);
        }
        eye[1] += self.rise;
        let n = dist3(eye, at);
        eye = mix(at, eye, f21 / n);
        // the weight: 0.06 or the most of either's mode +0x168 (0x31A1F0; x 1.6 when both are 0x15; 0.06 in the first 60
        // frames), reached by 0.003 a frame up and 0.002 down (+0x24)
        let by = |v: u16| [(0x15, 0.09), (0x16, 0.09), (0xE, 0.18), (0xF, 0.12), (0x10, 0.09), (0x11, 0.03), (0x12, 0.015)].iter().filter(|e| e.0 == v).map(|e| e.1).fold(0.0f32, f32::max);
        let mut w = by(a.view).max(by(b.view)).max(0.06);
        if a.view == 0x15 && b.view == 0x15 {
            w *= 1.6;
        }
        if self.frames < 60 {
            w = 0.06;
        }
        if self.w < w {
            w = self.w + 0.003;
        } else if w < self.w {
            w = self.w - 0.002;
        }
        self.w = w;
        if placed {
            (self.place, self.at) = (eye, at);
        } else {
            let dd = f21 * w + dist3(self.place, self.at) * (1.0 - w);
            let (place, look) = (mix(self.place, eye, w), mix(self.at, at, w));
            self.place = mix(look, place, dd / dist3(place, look));
            self.at = look;
        }
        self.frames = (self.frames + 1).min(120);
    }

    /// The yaw while an event camera is shown (0x217D2C..0x217F70: a slot's +0x18, its share past 0.99): the points' line
    /// P1 -> P2 turned by where the shown camera's `eye` stands against P1 seen flat from between the points: 25 degrees
    /// (0x11C7) on P1's screen side `right` (+0x19F), or 90 degrees less that angle when it is 65 to 90 (0x4000 - a;
    /// on the right 0x8000 + those, and past 90 degrees the other way, 0x8000 - 0x11C7).
    fn beside(pa: [f32; 3], pb: [f32; 3], eye: [f32; 3], right: bool) -> u16 {
        let mid = mix(pa, pb, 0.5);
        let flat = |p: [f32; 3]| normalize([p[0] - mid[0], 0.0, p[2] - mid[2], 1.0]);
        let c = dot3(flat(pa), flat(eye)).clamp(-1.0, 1.0);
        // (acos by atan2: detmath has no acos)
        let a = ((1.0 - c * c).max(0.0).sqrt().datan2(c) * 65536.0 * 0.5 / std::f32::consts::PI) as i32;
        let near = 1.134_464_f32.dcos();
        let off = match (right, c > 0.0) {
            (false, true) if c <= near => 0x4000 - a,
            (false, _) => 0x11C7,
            (true, true) if c <= near => 0xC000 - a,
            (true, true) => 0x91C7,
            (true, false) => 0x6E39,
        };
        let line = 0u16.wrapping_sub(((pb[2] - pa[2]).datan2(pb[0] - pa[0]) * 10430.378) as i32 as u16);
        line.wrapping_add(off as u16)
    }

    /// P1's screen side (0x216E30: its pelvis b13's screen x +0xDA8 at least the opponent's, 0x182A80: the camera's
    /// matrix, the picture's, x / w), by which 0x19DBE0 reads the pad (table 0x30AF10 + 18: on the right, left is
    /// forward).
    fn right((place, at): ([f32; 3], [f32; 3]), a: [f32; 3], b: [f32; 3]) -> bool {
        let ([cx, cy, cz], [lx, ly, lz]) = (place, at);
        let (fx, fy, fz) = (lx - cx, ly - cy, lz - cz);
        let x = |[px, py, pz]: [f32; 3]| {
            let (qx, qy, qz) = (px - cx, py - cy, pz - cz);
            (qz * fx - qx * fz) / (qx * fx + qy * fy + qz * fz)
        };
        x(a) >= x(b)
    }
}

/// The K.O. replay's camera (0x2CB280 + 0x270 in mode 6: set as the replay starts, 0x1BD368 -> 0x21F1D8 -> 0x21B6D0,
/// run a frame by 0x21B760): its place +0x60 and look-at +0x70 as shown (+0x90 / +0xA0), the turn the replay's start
/// left in the ring +0x44 (0x21FD28), the round's winner (+0x90 = 1), +0x2C (the eye kept at the winner's point) and
/// its frames +0x08.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplayCamera {
    place: [f32; 3],
    at: [f32; 3],
    turn: u16,
    winner: Option<usize>,
    level: bool,
    frames: u32,
}

/// The replay camera's horizontal field of view (+0x80 = 37 degrees at its step's end; the fight camera's is 50).
pub const REPLAY_FOV: f32 = 37.0;

impl ReplayCamera {
    /// The camera as the replay of fight `f` starts on arena `stage` (0x35A45C), `winner` the side with more health
    /// (0x1BC234): the ring's 0x8000 - the winner's facing, its low bit the winner's screen side (0x21FD28; 0x2400
    /// without one); +0x2C on Building (1), and on Beach (5) with a point inside x -12000..10800, z -33000..26400
    /// (0x21D8F0 / 0x21D918).
    /// shortcut: Beach's further test of both points (0x18A228) is left out; upgrade with its floor lookup.
    pub fn new(f: &Fight, l: [&MoveList; 2], winner: Option<usize>, stage: usize) -> Self {
        Self::for_pair(f.p.each_ref(), l, winner, stage)
    }

    /// Frame a pair even when the last strike in a brawl crossed the two render groups.
    pub fn for_pair(pair: [&Fighter; 2], l: [&MoveList; 2], winner: Option<usize>, stage: usize) -> Self {
        let turn = winner.and_then(|w| pair.get(w)).map_or(0x2400, |p| (0x8000u16.wrapping_sub(p.facing) & 0xFFFE) | u16::from(p.right));
        let inside = |p: [f32; 3]| (-12000.0..=10800.0).contains(&p[0]) && (-33000.0..=26400.0).contains(&p[2]);
        let level = stage == 1 || stage == 5 && (inside(Camera::point(pair[0], l[0])) || inside(Camera::point(pair[1], l[1])));
        Self { turn, winner, level, ..Self::default() }
    }

    /// One frame of 0x21B760 on the fight as the replay shows it, `floor` the camera floor under a place
    /// ([`camera_floor`], the fight's floor at 0): the winner's camera point turned by the ring's turn to (+-2500, 3000)
    /// off it (x negated by the turn's low bit), below +0x2C down by 3.4 x its pelvis's height less 2900 (all under 2500 mm apart, none past 5000); without a
    /// winner 4 m off the look-at at sin / cos 60 and 2 m up. The look-at between the two points by their distances from
    /// it (0x21EAB0), the eye put at the fight camera's distance (0x21EC50) from it, at least 200 mm over its camera
    /// floor (0x21E6E8), then eased: the eye 0.028 and the look-at 0.2 a frame after the first (0x21E320).
    /// shortcut: the ceiling 0x21DBF8 over the eye is left out (Tekken 4's arenas are open); upgrade with its table.
    pub fn step(&mut self, f: &Fight, l: [&MoveList; 2], floor: impl Fn([f32; 3]) -> f32) {
        self.step_pair(f.p.each_ref(), l, floor);
    }

    /// Follow the same two actors on every replay frame, even if their targets change.
    pub fn step_pair(&mut self, pair: [&Fighter; 2], l: [&MoveList; 2], floor: impl Fn([f32; 3]) -> f32) {
        const U: f32 = std::f32::consts::TAU / 65536.0;
        let [pa, pb] = Camera::points((pair[0], l[0]), (pair[1], l[1]));
        let between = |place: [f32; 3]| {
            let (da, db) = (dist3(pa, place), dist3(pb, place));
            mix(pa, pb, da / (da + db))
        };
        let mut place = match self.winner {
            Some(w) => {
                let mut p = if w == 0 { pa } else { pb };
                let (s, c) = (f32::from(self.turn) * U).dsin_cos();
                let x = if self.turn & 1 != 0 { -2500.0 } else { 2500.0 };
                p[0] += x * c - 3000.0 * s;
                p[2] += x * s + 3000.0 * c;
                if !self.level {
                    let d = ((pb[0] - pa[0]).powi(2) + (pb[2] - pa[2]).powi(2)).sqrt();
                    let lift = pair[w].bone(0)[1] * -3.4 + 2900.0;
                    if d < 2500.0 {
                        p[1] += lift;
                    } else if d <= 5000.0 {
                        p[1] += lift * (1.0 - (d - 2500.0) / 2500.0);
                    }
                }
                p
            }
            None => {
                let (s, c) = 60.0f32.dsin_cos();
                let at = between(self.place);
                [at[0] + s * 4000.0, at[1] + 2000.0, at[2] + c * 4000.0]
            }
        };
        let at = between(place);
        let dir = normalize([place[0] - at[0], place[1] - at[1], place[2] - at[2], 0.0]);
        let d = far(pa, pb, at, place);
        place = [at[0] + dir[0] * d, at[1] + dir[1] * d, at[2] + dir[2] * d];
        place[1] = place[1].max(floor(place) + 200.0);
        if self.frames == 0 {
            (self.place, self.at) = (place, at);
        } else {
            let w = 0.028;
            let (p, a) = (mix(self.place, place, w), mix(self.at, at, w));
            let dd = dist3(place, at) * w + dist3(self.place, self.at) * (1.0 - w);
            let n = normalize([p[0] - a[0], p[1] - a[1], p[2] - a[2], 0.0]);
            self.place = [a[0] + n[0] * dd, a[1] + n[1] * dd, a[2] + n[2] * dd];
            self.at = mix(self.at, at, 0.2);
        }
        self.frames += 1;
    }

    /// The place and the point it looks at (mm, the fight's floor at 0).
    pub fn view(&self) -> ([f32; 3], [f32; 3]) {
        (self.place, self.at)
    }
}

/// The event cameras' table (`t4/camera.json`, 0x31A4C0 as 0x21F6D0 reads it): by a fighter's camera code +0x168 its
/// entries `[flags, weight, id with the thrower on the left, on the right]`; `scripts[k]` scripted camera k's (id k + 30)
/// tracks per frame `[place x, y, z, look-at x, y, z, field of view, share]` (none in an older pack: its cameras do not
/// run).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CameraEvents {
    pub events: Vec<Vec<[u16; 4]>>,
    #[serde(default)]
    pub scripts: BTreeMap<u16, Vec<[i16; 8]>>,
    /// The arena (0x35A45C) and its floor, for the entries' tests (flags 0x10 / 0x20).
    #[serde(skip)]
    pub stage: usize,
    #[serde(skip)]
    pub floor: Option<std::sync::Arc<crate::Floor>>,
    /// The round result camera's tables (none in an older pack: [`ResultCamera::pick`] picks nothing).
    #[serde(default)]
    pub result: ResultTables,
}

/// The round result camera's tables (`t4/camera.json`'s `result`): its shots' 9 key tables (0x31C688 + 0x40 k: 10
/// keys x, y, z mm), the held shots' place and look-at offsets (0x31C2E8 + 0x18 k), the win poses by character
/// (0x31C400: a move's +0x14, -1 none) and each arena's word +4 of 0x31ABB0 (bit k: fight area k has the win poses' shots).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ResultTables {
    pub keys: Vec<[[i16; 3]; 10]>,
    pub offsets: Vec<[f32; 6]>,
    pub wins: Vec<u32>,
    pub stages: Vec<u16>,
    /// Each arena's word +6 of 0x31ABB0 (bit k: fight area k's round start shot 1 is shot 2; none in an older pack).
    #[serde(default)]
    pub ready_stages: Vec<u16>,
}

/// The round result camera: the camera manager's slot in mode 7 (0x2CB280 + 0x270, picked by 0x21FE90, run a frame by
/// 0x2201A0): its shot id +0x04, frames +0x08 of +0x0C, the side it turns with (s3) and the side whose point it looks
/// at (s6, none: between the two), its key table, its turn +0x50 (the side's body turn +0x20 on the first frame), its
/// place +0x60 and look-at +0x70 as shown the frame before (+0x90 / +0xA0) and its share of the picture +0x88.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultCamera {
    id: u16,
    frames: u32,
    count: u32,
    turn_by: Option<usize>,
    at_by: Option<usize>,
    table: usize,
    turn: u16,
    place: [f32; 3],
    at: [f32; 3],
    shown: ([f32; 3], [f32; 3]),
    share: f32,
    /// Shots 0-2 and 0x11 end at their last frame (+0x00 = 0: the fight camera again).
    pub over: bool,
}

impl ResultCamera {
    /// 0x21FE90's pick for scene state `case` (0x198F68: 6 a round's result with the match going on, 7 the match won,
    /// 8 / 0x15 SURVIVAL's win; 2 / 3 a side's shot), `player` the human's side (0x2A98A4 - 1), `area` the arena's fight
    /// area (0x1A7430): ids 3 / 4 by side, 5, 6, and for 8 / 0x15 on an arena whose word +4 of 0x31ABB0 has the area's
    /// bit, the player's win pose found in 0x31C400 (by its move +0x14): its index % 9 picks shot 8 + that, else 7;
    /// `winner` the side whose +0x90 is 1.
    /// shortcut: the other cases (0x11, 0x12 / 0x14, 0x16; the round start's 4 / 5 are [`Self::ready`]) are left out; upgrade
    /// with their scene states.
    pub fn pick(case: u8, f: &Fight, l: [&MoveList; 2], stage: usize, area: usize, player: Option<usize>, won: Option<usize>) -> Option<Self> {
        let r = &f.camera_events.result;
        if r.keys.len() < 9 || r.offsets.len() < 5 {
            return None;
        }
        let id = match case {
            2 => 3,
            3 => 4,
            6 => 5,
            7 => 6,
            8 | 0x15 => {
                let bit = r.stages.get(stage).is_some_and(|&b| b >> area.min(15) & 1 != 0);
                match player.filter(|_| bit) {
                    Some(s) => {
                        let m = l[s].word(f.p[s].mv, 5).unwrap_or(0) & 0xFFFF;
                        8 + (r.wins.iter().position(|&w| w == m).unwrap_or(r.wins.len()) % 9) as u16
                    }
                    None => 7,
                }
            }
            _ => return None,
        };
        Some(Self::shot(id, f, l, won))
    }

    /// 0x21FE90's round start shots (case 4 at each round's READY?, scene state 4; case 5 the next): case 4 draws the
    /// shot `next` (gp-0x5E60) = rand() x 2^-31 x 3, case 5 takes it as it stands; shot 1 is shot 2 on an arena whose
    /// word +6 of 0x31ABB0 has the fight area's bit; `next` goes on to the shot after (mod 3, after shot 2 0).
    pub fn ready(rand: Option<i32>, next: &mut i32, f: &Fight, l: [&MoveList; 2], stage: usize, area: usize) -> Option<Self> {
        let r = &f.camera_events.result;
        if r.keys.len() < 9 || r.offsets.len() < 5 {
            return None;
        }
        if let Some(v) = rand {
            *next = (v as f32 * 2f32.powi(-31) * 3.0) as i32;
        }
        let id = match *next {
            1 if r.ready_stages.get(stage).is_some_and(|&b| b >> area.min(15) & 1 != 0) => 2,
            s @ 0..=2 => s as u16,
            // (rand() 0x7FFFFFFF draws 3: no shot, the next 1)
            s => {
                *next = (s + 1) % 3;
                return None;
            }
        };
        *next = (i32::from(id) + 1) % 3;
        Some(Self::shot(id, f, l, None))
    }

    /// Shot `id` (0x2201A0's head: the side it turns with, the side it looks at, the key table, the frames).
    fn shot(id: u16, f: &Fight, l: [&MoveList; 2], won: Option<usize>) -> Self {
        // shortcut: +0x19B (the winner's side before 0x2A98A4's) is taken as the winner flag +0x90
        let len = |s: usize| f32::from(l[s].len(f.p[s].mv) as u8);
        let (turn_by, table, count) = match id {
            0..=2 => (Some(1), usize::from(id), 60),
            3 | 4 => (Some(usize::from(id - 3)), 5, (len(usize::from(id - 3)) * 250.0 / 150.0) as u32),
            5 => match won {
                Some(w) => (Some(1 - w), 4 - w, (len(1 - w) * 200.0 / 150.0) as u32),
                None => (None, 3, 200),
            },
            6 => match won {
                Some(w) => (Some(w), 5, (len(w) * 300.0 / 250.0) as u32),
                None => (Some(0), 5, 300),
            },
            _ => (Some(won.unwrap_or(1)), if matches!(id, 9 | 0xA | 0xF | 0x10) { 8 } else { 7 }, 1500),
        };
        let at_by = if id <= 2 || id == 5 && won.is_none() { None } else { turn_by };
        Self { id, count, turn_by, at_by, table, share: 1.0, ..Self::default() }
    }

    /// One frame of 0x2201A0 on the fight, `floor` the camera floor under a place ([`camera_floor`], the fight's
    /// floor at 0): t = frames / count on the 9th degree curve of its 10 keys (0x21D610 / 0x21D6E8), turned by
    /// 0x8000 - the turn about its point (0x21E0B0: the side's camera point, 300 up for shots 3, 4 and 6; between the
    /// two, 0x21EBC0) and put by height (shots 3 / 4 / 6: the key's y + the point's - 400; 5 / 7 the key's y + the
    /// point's, 7's point halfway from the side's (at least 968) to 1000); at least 200 over it (0x21E6E8; 7 at
    /// most 4280, 0x21E8B0; none for shot 1 off arena 10, shot 0 on arena 6), eased 0.05 a frame after the first
    /// (0x21E320); shots 9, 0xA, 0xF and 0x10 look 1 m over the eye; 8, 0xB-0xE hold their first frame's camera moved
    /// by their offsets (0x31C2E8); shots 0-2 fade out of the picture over their 60 frames (0x21D508: 1 - sin t 90).
    /// shortcut: the ceiling (0x21DBF8) is left out, as the replay's
    pub fn step(&mut self, f: &Fight, l: [&MoveList; 2], stage: usize, floor: impl Fn([f32; 3]) -> f32) {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let r = &f.camera_events.result;
        let (Some(keys), Some(_)) = (r.keys.get(self.table), r.offsets.get(4)) else { return };
        // (0x21E008: the points, character 4's at most 1000 over its floor)
        let up = Camera::points((&f.p[0], l[0]), (&f.p[1], l[1]));
        let pt = |s: usize| {
            let mut p = Camera::point(&f.p[s], l[s]);
            let lift = up[s][1] - p[1];
            if l[s].character == 4 {
                p[1] = p[1].min(1000.0);
            }
            p[1] += lift;
            p
        };
        let pts = [pt(0), pt(1)];
        let t = self.frames as f32 / self.count.max(1) as f32;
        let (mut b, u) = ([0.0f32; 10], 1.0 - t);
        for (i, w) in b.iter_mut().enumerate() {
            *w = [1.0, 9.0, 36.0, 84.0, 126.0, 126.0, 84.0, 36.0, 9.0, 1.0][i] * (0..i).fold(1.0, |a, _| a * t) * (i..9).fold(1.0, |a, _| a * u);
        }
        let k = [0, 1, 2].map(|c| keys.iter().zip(b).map(|(key, w)| f32::from(key[c]) * w).sum::<f32>());
        if self.frames == 0 {
            if let Some(s) = self.turn_by {
                self.turn = (f.p[s].turn20 * 65536.0 / TAU) as i32 as u16;
            }
        }
        let mut base = match self.at_by {
            Some(s) => pts[s],
            None => mix(pts[0], pts[1], 0.5),
        };
        if self.at_by.is_some() && matches!(self.id, 3 | 4 | 6) {
            base[1] += 300.0;
        }
        if self.id == 5 {
            base[1] = mix(pts[0], pts[1], 0.5)[1];
        }
        if let (7, Some(s)) = (self.id, self.at_by) {
            base[1] = (pts[s][1].max(968.0) + 1000.0) * 0.5;
        }
        let (sn, cs) = if self.turn_by.is_some() { angle(0x8000u16.wrapping_sub(self.turn)).dsin_cos() } else { (1.0, 0.0) };
        let mut place = [base[0] + k[0] * cs - k[2] * sn, k[1] + 500.0, base[2] + k[0] * sn + k[2] * cs];
        if self.turn_by.is_some() && matches!(self.id, 3 | 4 | 6) {
            place[1] += base[1] - 900.0;
        } else if matches!(self.id, 5 | 7) {
            place[1] += base[1] - 500.0;
        }
        self.share = if self.id <= 2 { 1.0 - (t * FRAC_PI_2).dsin() } else { 1.0 };
        if !(self.id == 1 && stage != 10 || self.id == 0 && stage == 6) {
            if self.id == 7 && self.turn_by.is_some() {
                place[1] = place[1].min(4280.0);
            }
            place[1] = place[1].max(floor(place) + 200.0);
        }
        let (mut place, mut at) = if self.frames > 0 {
            let (p, a, _) = blend((self.shown.0, self.shown.1, 0.0), (place, base, 0.0), 0.05);
            (p, a)
        } else {
            (place, base)
        };
        if matches!(self.id, 9 | 0xA | 0xF | 0x10) {
            at[1] = place[1] + 1000.0;
        }
        let held = (8..=0xE).contains(&self.id) && !matches!(self.id, 9 | 0xA);
        if held && self.frames > 0 {
            (place, at) = self.shown;
        }
        self.shown = (place, at);
        if held {
            let o = r.offsets[if self.id == 8 { 0 } else { usize::from(self.id) - 0xA }];
            let (sn, cs) = angle(0x8000u16.wrapping_sub(self.turn)).dsin_cos();
            place = [place[0] + o[0] * cs - o[2] * sn, place[1] + o[1], place[2] + o[0] * sn + o[2] * cs];
            at = [at[0] + o[3] * cs - o[5] * sn, at[1] + o[4], at[2] + o[3] * sn + o[5] * cs];
        }
        (self.place, self.at) = (place, at);
        self.frames += 1;
        if matches!(self.id, 0..=2 | 0x11) {
            self.over = self.frames >= self.count;
        } else {
            self.frames = self.frames.min(self.count);
        }
    }

    /// The place, the point it looks at (mm, the fight's floor at 0) and its share of the picture over the fight
    /// camera's (0x2191C8; the field of view the fight's 50).
    pub fn view(&self) -> ([f32; 3], [f32; 3], f32) {
        (self.place, self.at, self.share)
    }
}

/// Extra modes of the PAL camera director (0x21F998). Modes 4 and 5
/// generate their shots directly, without the throw camera's script bank.
#[derive(Clone, Copy, Debug, PartialEq)]
enum DirectorShot {
    Close { down: bool },
    Vertical,
    Wall,
    Impact { duration: u32 },
}

/// A throw's event camera: the camera manager's slot in mode 3 (0x2CB280 + 0x270, set by 0x219B18, run a frame by
/// 0x21A198): its shot id +0x04 and flags +0x28, the thrower +0x30 and its camera code then +0x34, both sides' throw
/// counts then (+0x38 / +0x3C, 0x218E28), the frames to the shot +0x24, the frames shown +0x08, the end's frames
/// +0x1C, the cut +0x20 (a scripted camera's ease-in), the turn +0x50, its place +0x60, look-at +0x70 and field of view +0x80 (as shown the frame
/// before: +0x90 / +0xA0 / +0xB0), and its share of the picture +0x88.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventCamera {
    director: Option<DirectorShot>,
    id: u16,
    flags: u16,
    thrower: usize,
    view: u16,
    pairs: [i16; 2],
    wait: u32,
    frames: u32,
    ending: u32,
    cut: bool,
    turn: i32,
    place: [f32; 3],
    at: [f32; 3],
    fov: f32,
    w: f32,
    /// A scripted camera's motion (id - 30) and its share +0x88 the frame before (+0xB8); its base +0x40 (the partner's
    /// root at its floor) its tracks turn about by `turn` (+0x50).
    script: Option<(u16, f32)>,
    base: [f32; 3],
    /// This frame cut in or out (0x2178E0): the fight camera starts again next frame.
    restart: bool,
}

/// The shots' kinds by id % 15 (0x31A268): the low nibble the eye's height rule, the next the side.
/// The arenas (0x35A45C) whose events skip the entries of flag 0x10 (0x31ABB0 + 8 k, bit 0: Stage 0, 2 and 7).
const ENTRY_STAGES: u32 = 1 | 1 << 2 | 1 << 7;

const SHOTS: [u8; 15] = [0, 1, 0x10, 0x20, 0x21, 2, 3, 0x12, 0x22, 0x23, 4, 5, 0x14, 0x24, 0x25];

/// The fight camera's field of view (degrees across; the replay's [`REPLAY_FOV`]).
pub const FIGHT_FOV: f32 = 50.0;

/// 0x21DA58: the floor a camera's eye stays 200 over (0x21E6E8) at `p` (x, z) on arena `stage` (0x197B98), `eye` the
/// floor under it (0x218F10): fixed on some arenas, a line along x (6) or z (10) on others, Jungle's at least 400 and
/// 500 up.
/// shortcut: the floor-mode word gp-0x5F30 (0x215ED8, 1: no floor) is taken as 0, as the event cameras'.
pub fn camera_floor(stage: usize, p: [f32; 3], eye: impl Fn() -> f32) -> f32 {
    // (0x21D788: held past the ends)
    let line = |t: f32, ts: &[f32], ys: &[f32]| {
        let i = ts.iter().rposition(|&a| a <= t).unwrap_or(0).min(ts.len() - 2);
        ys[i] + (ys[i + 1] - ys[i]) * ((t - ts[i]) / (ts[i + 1] - ts[i])).clamp(0.0, 1.0)
    };
    match stage {
        0 => 4481.0,
        2 => eye().max(400.0),
        3 => eye().max(400.0) + 500.0,
        4 => 471.0,
        5 => 487.0,
        6 => line(p[0], &[-4810.0, -3500.0, -2000.0, 2000.0, 4810.0], &[1375.0, 1075.0, 500.0, 500.0, 1375.0]),
        7 => eye().max(4100.0),
        8 => 232.0,
        9 => 178.0,
        10 => line(p[2], &[6000.0, 16720.0], &[700.0, 0.0]),
        11 => 177.0,
        _ => eye(),
    }
}

/// 0x21D5B0: `a` to `b` by `t` (0..1) on half a cosine.
fn ease(t: f32, a: f32, b: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    (b - a) * 0.5 * (1.0 - (t * PI + FRAC_PI_2).dsin()) + a
}

/// 0x21E320 with its distance kept: `from` toward `to` by `k` (places, look-ats, fields of view), the place then put
/// at the eased distance from the eased look-at.
fn blend(from: ([f32; 3], [f32; 3], f32), to: ([f32; 3], [f32; 3], f32), k: f32) -> ([f32; 3], [f32; 3], f32) {
    let (p, a) = (mix(from.0, to.0, k), mix(from.1, to.1, k));
    let d = dist3(to.0, to.1) * k + dist3(from.0, from.1) * (1.0 - k);
    let n = normalize([p[0] - a[0], p[1] - a[1], p[2] - a[2], 0.0]);
    ([a[0] + n[0] * d, a[1] + n[1] * d, a[2] + n[2] * d], a, from.2 + (to.2 - from.2) * k)
}

/// 0x1C3000: no throw damage of my move (its timed commands 0x8022-0x8025) still to come by its frame +0x94, the way
/// its motion plays (+0x14A); true out of a throw (+0x14C 0).
fn damage_done(f: &Fighter, l: &MoveList) -> bool {
    f.pair == 0 || !l.commands(f.mv).iter().any(|&[w, c, _]| (0x8022..=0x8025).contains(&c) && if f.dir >= 0 { f.frame < u32::from(w) } else { u32::from(w) < f.frame })
}

fn flat_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

impl EventCamera {
    /// Mode 5 (0x21B3C8) cuts on the fourth step after an unguarded hit and holds
    /// the picture. Mode 4 (0x21AAD0) follows the fight aim from a fixed bearing.
    /// The engine keeps one slot, so an incoming action replaces a fading close shot.
    fn step_director(&mut self, shot: DirectorShot, f: &Fight, l: [&MoveList; 2], floor: f32, rand: &mut cpu::Rand) -> bool {
        let n = self.frames;
        self.frames += 1;
        let k = self.thrower;
        if let DirectorShot::Impact { duration } = shot {
            let (s, o) = (&f.p[k], &f.p[1 - k]);
            if n < 2 && (!s.landed || s.struck || !o.struck) {
                return false;
            }
            if n >= duration {
                self.w = 0.;
                return f.p.iter().any(|p| p.view == self.view);
            }
            self.restart = n == 2 || n + 1 == duration;
            if n == 3 {
                let [a, b] = Camera::points((s, l[k]), (o, l[1 - k]));
                let pick = (rand.rand() as u32) >> 29;
                let off = match (s.right, pick) {
                    (false, 0) => 0x2AAA,
                    (false, 1) => 0xD556,
                    (false, _) => 0,
                    (true, 0) => 0xAAAA,
                    (true, 1) => 0x5555,
                    (true, _) => 0x8000,
                };
                let yaw = ((b[2] - a[2]).datan2(b[0] - a[0]) * 10430.378) as i32;
                let (sn, cs) = angle((off - yaw) as u16).dsin_cos();
                self.at = f.cam.at;
                self.place = [self.at[0] + 4000. * sn, f.cam.place[1].max(floor + 200.), self.at[2] + 4000. * cs];
                self.fov = 35.;
                self.w = 1.;
            }
            return true;
        }
        let [a, b] = Camera::points((&f.p[0], l[0]), (&f.p[1], l[1]));
        let distance = flat_distance(a, b);
        let (time, hold) = match shot {
            DirectorShot::Close { down } => (15, distance <= if down { 500. } else { 400. }),
            DirectorShot::Vertical => (30, (a[1] - b[1]).abs() >= 2000.),
            DirectorShot::Wall => (60, f.p.iter().any(|p| matches!(p.view, 1 | 10..=13))),
            DirectorShot::Impact { .. } => return false,
        };
        if hold {
            self.ending = self.ending.saturating_sub(1)
        } else {
            self.ending += 1
        }
        if self.ending >= time {
            return false;
        }
        self.w = ease((n as f32 / time as f32).min(1.), 0., 1.) * ease(self.ending as f32 / time as f32, 1., 0.);
        let delta = normalize([self.base[0], self.base[1], self.base[2], 0.]);
        let d = dist3(f.cam.at, f.cam.place);
        let mut eye = std::array::from_fn(|i| f.cam.at[i] + d * delta[i]);
        eye[1] = eye[1].max(floor + 200.);
        let target = (eye, f.cam.at, self.fov);
        (self.place, self.at, self.fov) = if n == 0 { target } else { blend((self.place, self.at, self.fov), target, 0.8) };
        true
    }

    /// The director's throw rule (0x21F998 from 0x21FBA4, each frame no event camera runs or the one running ends): the
    /// thrower (+0x14C > 0) at a camera code of 1 or 4 and more (0x17 none), while either has a throw damage to come,
    /// picks an entry of its code's by weight (0x21F6D0, rand() 0x2A3178; none: id 0) and the id by its own screen
    /// side (0x21F924: the thrower's +0x19F; on the left flags 0x100 / 0x200 cleared); ids under 30 are this camera's shots (0x21F1D8
    /// type 3 -> 0x219B18: 15 frames to the shot with flag 4), the others scripted cameras (type 2 -> 0x2192B8).
    /// The fixed Beach shot (0x21D918) and floor-mode override gp-0x5F30 are unverified.
    fn pick(f: &Fight, l: [&MoveList; 2], rand: &mut cpu::Rand) -> Option<Self> {
        if let Some(k) = (0..2).rev().find(|&k| (4..=9).contains(&f.p[k].view) && f.p[k].landed) {
            let view = f.p[k].view;
            // 0x21B338, jump table at 0x31A2F0.
            let duration = match view {
                4 | 7 => 13,
                5 | 8 => 18,
                _ => 23,
            };
            return Some(Self { director: Some(DirectorShot::Impact { duration }), thrower: k, view, ..Default::default() });
        }
        if let Some(k) = f.p.iter().position(|p| (0xA..=0xD).contains(&p.view)) {
            // 0x21A7F8. Rotate (1000,1000) by the move's quarter turn,
            // facing and screen side, retaining the PS2's three random draws.
            let p = &f.p[k];
            let mut draw = || rand.rand() as f32 * (1.0 / 2_147_483_648.0);
            let bias = match p.view {
                10 => 45.0f32,
                11 => 225.,
                12 => 315.,
                _ => 135.,
            };
            let offset = (18. + draw() * 15.) * if p.right { -1. } else { 1. };
            let (s, c) = ((bias + offset).to_radians() - angle(p.facing)).dsin_cos();
            let base = [1000. * (c - s), 500. * draw(), 1000. * (s + c)];
            return Some(Self { director: Some(DirectorShot::Wall), thrower: k, view: p.view, base, fov: 44. - draw() * 3., ..Default::default() });
        }
        let Some(t) = (0..2).rev().find(|&k| f.p[k].pair > 0) else {
            let [a, b] = Camera::points((&f.p[0], l[0]), (&f.p[1], l[1]));
            let down = f.p.iter().any(|p| p.counter || p.c8 & 4 != 0);
            let director = if flat_distance(a, b) < if down { 450. } else { 350. } {
                DirectorShot::Close { down }
            } else if (a[1] - b[1]).abs() > 2000. {
                DirectorShot::Vertical
            } else {
                return None;
            };
            let base = std::array::from_fn(|i| f.cam.place[i] - f.cam.at[i]);
            return Some(Self { director: Some(director), base, fov: FIGHT_FOV, ..Default::default() });
        };
        let (s, o) = (&f.p[t], &f.p[1 - t]);
        if matches!(s.view, 0 | 2 | 3 | 0x17) || s.view >= 0xD6 || damage_done(o, l[1 - t]) && damage_done(s, l[t]) {
            return None;
        }
        let entries = f.camera_events.events.get(usize::from(s.view)).map_or(&[][..], Vec::as_slice);
        let e = if entries.is_empty() {
            [0; 4]
        } else {
            let r = rand.rand() as f32 * (1.0 / 2_147_483_648.0) * entries.iter().map(|e| f32::from(e[1])).sum::<f32>();
            let mut acc = 0.0;
            entries.iter().copied().find(|e| {
                acc += f32::from(e[1]);
                r < acc
            })?
        };
        // (0x21F824: the first entry instead where the entry's tests fail: flag 0x10 off the arenas of 0x31ABB0's bit 0
        // (0x218D88), then flag 0x20 unless the fight camera's place is over a floor of list 3 and neither it nor the
        // points (0x21E0B0) over one of list 2 (0x18A228); an arena without a floor given is not tested)
        let first = entries.first().copied().unwrap_or_default();
        let e = if e[0] & 0x10 != 0 && ENTRY_STAGES >> f.camera_events.stage.min(31) & 1 != 0 { first } else { e };
        let e = match &f.camera_events.floor {
            Some(fl) if e[0] & 0x20 != 0 => {
                let v = |p: [f32; 3]| crate::Vec3::from_array(p);
                let pts = [f.cam.place, Camera::point(&f.p[0], l[0]), Camera::point(&f.p[1], l[1])];
                if fl.over_cam(v(f.cam.place)) && !pts.iter().any(|&p| fl.over_rise(v(p))) {
                    e
                } else {
                    first
                }
            }
            _ => e,
        };
        let (flags, id) = if s.right { (e[0], e[3]) } else { (e[0] & 0xFCFF, e[2]) };
        let script = (id >= 30).then_some((id - 30, 0.0));
        if script.is_some_and(|(k, _)| !f.camera_events.scripts.contains_key(&k)) {
            return None;
        }
        // (0x2192B8: the partner's root at its floor, its facing turned)
        // shortcut: the floor's height taken as 0 (the fight's floor is the game's), as the players' points
        let (base, turn) = ([o.root[0], o.y, o.root[1]], i32::from(0x4000u16.wrapping_sub(o.facing)));
        Some(Self { id, flags, thrower: t, view: s.view, pairs: [f.p[0].pair, f.p[1].pair], wait: if flags & 4 != 0 { 15 } else { 0 }, script, base, turn, ..Self::default() })
    }

    /// The shot (0x219BB0) of thrower `s` with `o`: the look-at between their points (0x21EBC0), 3 m off it at the
    /// line's turn (0x21EF00) turned by the shot's side and a random 28-69 degrees (20-30 with flag 8), the eye's height
    /// by its kind, the field of view 41-44 (+5 with flag 8); a cut (id 15 on, +0x20) unless it looks within acos 0.705
    /// of the camera `shown` or the thrower's count is past 1.
    fn shot(&mut self, s: (&Fighter, &MoveList), o: (&Fighter, &MoveList), shown: ([f32; 3], [f32; 3]), rand: &mut cpu::Rand) {
        const R: f32 = 1.0 / 2_147_483_648.0;
        let (ps, po) = (Camera::point(s.0, s.1), Camera::point(o.0, o.1));
        self.turn = i32::from(0u16.wrapping_sub(((po[2] - ps[2]).datan2(po[0] - ps[0]) * 10430.378) as i32 as u16));
        self.cut = self.id >= 15;
        let kind = SHOTS[usize::from(self.id % 15)];
        self.fov = rand.rand() as f32 * R * -3.0 + 44.0 + if self.flags & 8 != 0 { 5.0 } else { 0.0 };
        self.at = mix(ps, po, 0.5);
        let (k, plus) = if self.flags & 8 != 0 { (10.0, 20.0) } else { (41.0, 28.0) };
        let a = rand.rand() as f32 * R * k + plus;
        let odd = (a as i32) & 1 != 0;
        let deg = match (s.0.right, kind >> 4) {
            (false, 0) => Some(90.0 - a),
            (false, 1) => Some(if odd { a } else { -a }),
            (false, 2) => Some(270.0 + a),
            (true, 0) => Some(90.0 + a),
            (true, 1) => Some(180.0 + if odd { a } else { -a }),
            (true, 2) => Some(270.0 - a),
            _ => None,
        };
        if let Some(d) = deg {
            self.turn += (d * 65536.0 / 360.0) as i32;
        }
        let (sn, cs) = angle(self.turn as u16).dsin_cos();
        self.place = [self.at[0] + sn * 3000.0, self.at[1], self.at[2] + cs * 3000.0];
        let mut r = || rand.rand() as f32 * R;
        self.place[1] += match kind & 0xF {
            0 => r() * 400.0 - 200.0,
            2 => -(r() * 1000.0 + 500.0),
            3 => -(r() * 300.0 + 200.0),
            4 => r() * 1800.0 + 1000.0,
            5 => r() * 800.0 + 200.0,
            _ => 0.0,
        };
        let dir = |p: [f32; 3], a: [f32; 3]| normalize([a[0] - p[0], a[1] - p[1], a[2] - p[2], 0.0]);
        if self.cut && (dot3(dir(shown.0, shown.1), dir(self.place, self.at)) > 0.705 || s.0.pair >= 2) {
            self.cut = false;
        }
    }

    /// One frame of 0x21A198 (a shot, `floor` the floor under the fight camera's eye) or 0x219398 (a scripted camera);
    /// false when it is over. A shot: 16 frames to the shot (at once when neither is in a throw, a camera code or a throw
    /// damage to come), then each frame its share eased in over 45 frames (at once with a cut, 0x2178E0 starting the
    /// fight camera again) and out over 50 once it ends; the look-at between the points by their distances from its
    /// place before (0x21EAB0; the shot's first frame halfway), the eye at the fight camera's distance (0x21EC50) along
    /// its view before seen flat, 200 over the floor (0x21E6E8), all eased 0.35 (0.7 drawing back) toward that
    /// (0x21E320). A scripted camera: its share 1 - track 3's x / 8000 at its frame +0x08 (one a frame, over at its
    /// motion's last), out over 60 once it ends; a share that jumps past 0.99 from under 0.01, or back, starts the fight
    /// camera again (0x21986C -> 0x2178E0). Either ends (+0x1C) when the thrower's throw or camera code is over and the
    /// points stand past 600 mm apart flat (shots), when the counts stepped on (0x218EC0) or the code changed; a shot at
    /// once when the throw turned round (0x218E58), a scripted camera then ends too (0x219A38), or after its end with
    /// neither in a throw.
    /// A scripted camera on its first frame with the thrower's count past 1 that looks the fight camera's way eases
    /// in over 60 frames (+0x20).
    /// shortcut: the floor is the fight camera's eye's; a scripted camera's picture is left out; upgrade with tracks 0-2
    fn step(&mut self, f: &Fight, l: [&MoveList; 2], floor: f32, rand: &mut cpu::Rand) -> bool {
        if let Some(shot) = self.director {
            return self.step_director(shot, f, l, floor, rand);
        }
        let (a, b) = (&f.p[0], &f.p[1]);
        let s7 = if self.pairs[1] > 0 {
            Some(1)
        } else if self.pairs[0] > 0 {
            Some(0)
        } else {
            None
        };
        let turned = self.pairs[0] > 0 && a.pair < 0 && self.pairs[1] < 0 && b.pair > 0 || self.pairs[0] < 0 && a.pair > 0 && self.pairs[1] > 0 && b.pair < 0;
        if let Some((k, before)) = self.script {
            let track = f.camera_events.scripts.get(&k).map_or(&[][..], Vec::as_slice);
            let v = track.get(self.frames as usize).or(track.last()).copied().unwrap_or_default();
            // (0x219398: the partner's root and facing again while it is in the throw; tracks 0 / 1 x 2.5, x / z turned
            // over by flags 0x100 / 0x200, about the base by +0x50; flag 0x80 without 0x40 looks between the points by
            // their distances, the partner's code 1 halfway to there; the field of view track 2 x 0.95 / 100)
            let ko = 1 - s7.unwrap_or(self.thrower);
            let o = &f.p[ko];
            if o.pair != 0 {
                (self.base[0], self.base[2], self.turn) = (o.root[0], o.root[1], i32::from(0x4000u16.wrapping_sub(o.facing)));
            }
            let (sn, cs) = angle(self.turn as u16).dsin_cos();
            let at_base = |t: &[i16]| {
                let g = |i: usize| f32::from(t.get(i).copied().unwrap_or(0)) * 2.5;
                let (x, z) = (if self.flags & 0x100 != 0 { -g(0) } else { g(0) }, if self.flags & 0x200 != 0 { -g(2) } else { g(2) });
                [self.base[0] + x * cs - z * sn, self.base[1] + g(1), self.base[2] + x * sn + z * cs]
            };
            let was = (self.place, self.at, self.fov);
            self.place = at_base(&v[0..3]);
            let [pa, pb] = Camera::points((a, l[0]), (b, l[1]));
            let between = || {
                let (da, db) = (dist3(pa, self.place), dist3(pb, self.place));
                mix(pa, pb, da / (da + db))
            };
            self.at = if self.flags & 0x80 != 0 && self.flags & 0x40 == 0 {
                between()
            } else if o.view == 1 {
                mix(at_base(&v[3..6]), between(), 0.5)
            } else {
                at_base(&v[3..6])
            };
            self.fov = f32::from(v[6]) * 0.95 * 0.01;
            // (then eased a tenth of the way from where it stood, its distance kept: 0x21E320) [V PCSX2 hei43, slot +0x60 /
            // +0x70 within 0.01 mm]
            if self.frames > 0 {
                (self.place, self.at, self.fov) = blend(was, (self.place, self.at, self.fov), 0.1);
            }
            let mut share = 1.0 - f32::from(v[7]) * 0.000_125;
            // (0x219710: on its first frame with the thrower's count past 1, a camera looking the fight camera's way
            // (+0x20) eases in over 60 frames)
            if self.frames == 0 && s7.is_some_and(|t| f.p[t].pair >= 2) {
                let dir = |p: [f32; 3], a: [f32; 3]| normalize([a[0] - p[0], a[1] - p[1], a[2] - p[2], 0.0]);
                self.cut = dot3(dir(self.place, self.at), dir(f.cam.place, f.cam.at)) > 0.0;
            }
            if self.cut && self.frames < 60 {
                share *= self.frames as f32 / 60.0;
            }
            if self.ending != 0 {
                share *= 1.0 - self.ending as f32 / 60.0;
            }
            self.restart = share > 0.99 && before < 0.01 || share < 0.01 && before > 0.99;
            (self.script, self.w) = (Some((k, share)), share);
            self.frames += 1;
            if self.ending != 0 {
                self.ending += 1;
                return self.ending < 0x3D;
            }
            let stepped = |d: i16| self.pairs[0] == a.pair + d && self.pairs[1] == b.pair - d;
            if turned || s7.is_some_and(|t| (stepped(-1) || stepped(1)) && f.p[t].view != 2 || f.p[t].view != self.view && f.p[t].view >= 4) {
                self.ending = 1;
            }
            return (self.frames as usize) < track.len();
        }
        if self.wait < 16 {
            self.wait += 1;
            if a.view == 0 && b.view == 0 && a.pair == 0 && b.pair == 0 && damage_done(a, l[0]) && damage_done(b, l[1]) {
                self.wait = 16;
            }
            if turned {
                return false;
            }
            if self.wait == 16 {
                let t = s7.unwrap_or(self.thrower);
                self.shot((&f.p[t], l[t]), (&f.p[1 - t], l[1 - t]), f.camera(), rand);
                self.restart = self.cut;
            }
            return true;
        }
        let t = self.frames as f32;
        let came = if self.cut || t >= 45.0 { 1.0 } else { ease(t / 45.0, 0.0, 1.0) };
        self.w = if self.ending == 0 { came } else { (if t >= 45.0 { 1.0 } else { came }) * ease(self.ending as f32 / 50.0, 1.0, 0.0) };
        if self.ending != 0 {
            self.ending += 1;
            if self.ending >= 50 {
                if a.pair == 0 && b.pair == 0 {
                    return false;
                }
                self.w = 0.0;
            }
        }
        let [pa, pb] = Camera::points((a, l[0]), (b, l[1]));
        let at = if self.frames != 0 {
            let (da, db) = (dist3(pa, self.place), dist3(pb, self.place));
            mix(pa, pb, da / (da + db))
        } else {
            mix(pa, pb, 0.5)
        };
        let d = far(pa, pb, at, self.place);
        let v = [self.place[0] - self.at[0], self.place[2] - self.at[2]];
        let n = (v[0] * v[0] + v[1] * v[1]).sqrt().max(f32::MIN_POSITIVE);
        let mut place = [at[0] + v[0] / n * d, at[1] + self.place[1] - self.at[1], at[2] + v[1] / n * d];
        place[1] = place[1].max(floor + 200.0);
        let to = (place, at, self.fov);
        let k = if dist3(self.place, self.at) < dist3(place, at) { 0.7 } else { 0.35 };
        (self.place, self.at, self.fov) = if self.frames != 0 { blend((self.place, self.at, self.fov), to, k) } else { to };
        self.frames += 1;
        if self.ending == 0 {
            let both = damage_done(a, l[0]) && damage_done(b, l[1]);
            let over = match s7 {
                Some(k) if f.p[k].pair == 0 => true,
                Some(k) => matches!(f.p[k].view, 0 | 3) || both && f.p[k].view != 0x4E,
                // (0x21A644 reads +0x168 of no fighter: taken as 0)
                None => true,
            };
            // (+0x3C: the points apart flat, 0x21E210)
            if over && (pa[0] - pb[0]).hypot(pa[2] - pb[2]) > 600.0 {
                self.ending = 1;
            }
            let stepped = |d: i16| self.pairs[0] == a.pair + d && self.pairs[1] == b.pair - d;
            let Some(k) = s7 else { return true };
            let code = f.p[k].view;
            if (stepped(-1) || stepped(1)) && code != 2 || code != self.view && code >= 4 {
                self.ending = 1;
            }
        }
        true
    }

    /// The picture over the fight camera's `under` (place, look-at, field of view): eased toward its own by its share.
    fn over(&self, under: ([f32; 3], [f32; 3], f32)) -> ([f32; 3], [f32; 3], f32) {
        if self.w == 0.0 || self.director.is_none() && self.script.is_none() && (self.wait < 16 || self.frames == 0) {
            return under;
        }
        blend(under, (self.place, self.at, self.fov), self.w)
    }
}

/// Block 3 record `b3`'s pushback per frame (last first) and its count of block 4 values.
fn record(l: &MoveList, b3: u32) -> (Vec<f32>, usize) {
    let Some(&(n, speed, count, first)) = l.moves.pushbacks.get(b3 as usize) else { return (Vec::new(), 0) };
    let value = |i: usize| l.moves.pushback_values.get(first as usize + i).copied().unwrap_or(0);
    let pushback = (0..usize::from(n.max(count)))
        .rev()
        .map(|i| {
            let s = if i < usize::from(n) { f32::from(speed) } else { 0.0 };
            s + if i < usize::from(count) { f32::from(value(i)) } else { 0.0 }
        })
        .collect();
    (pushback, usize::from(count))
}

/// What a fighter keeps of its opponent's place (+0x7C..): root, anchor, facing, throw count, yaw, taken frames.
type OppPlace = ([f32; 2], [f32; 2], u16, i16, u16, [u8; 2]);

/// Side `f`'s move step at the frame's start (0x1A6B50 -> 0x1A2740) against `o` (`l` their lists as played now; `own` /
/// `lent` mine): `place` the opponent's hips and place before the steps, `throws` whether I / it throw this step, `due`
/// its throw's move.
#[allow(clippy::too_many_arguments)]
fn move_step(f: &mut Fighter, o: &Fighter, [lf, lo]: [&MoveList; 2], own: &MoveList, lent: &MoveList, place: ([f32; 3], OppPlace), throws: [bool; 2], due: Option<u32>) {
    (f.opp_hips, f.opp_place) = place;
    // (the thrower sees its partner as the partner's step left it)
    if throws[0] {
        f.opp_place = (o.root, o.anchor, o.facing, o.pair, o.yaw, o.taken(lo, None));
    }
    f.start_points(lf);
    // (the partner's given move, in its own step before its motion's end entry: King 133's dummy takes 1070, not
    // its 1068's end entry first, ok_tekken4_converter 9203bd7)
    let (lo, to) = resolve(lo, due.unwrap_or(0));
    let throw = throws[1].then(|| lo.hit_record(to, |c, p| o.test(lo, c, p))).flatten();
    let given = throw.and_then(|h| lo.moves.reactions.get(h.1 as usize)).and_then(|r| r.get(0x34..0x36)).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let given = given.map(|m| {
        // (0x1A19E4: a move of the thrower's list, a shortcut my own)
        f.borrowed = m & 0x8000 == 0 && !o.borrowed;
        (
            if m & 0x8000 != 0 {
                own
            } else if f.borrowed {
                lent
            } else {
                lf
            },
            m,
        )
    });
    f.advance(lf, given);
}

/// Side `s`'s walk (0x1A6970's per side, 0x1A6508 / 0x1A5660) against `o` with its pad: `own` / `lent` its lists then
/// the opponent's; `lent_o`: `o` played my list as it struck (its +borrowed now in a fight of two).
fn walk(s: &mut Fighter, o: &mut Fighter, own: [&MoveList; 2], lent: [&MoveList; 2], pad: u16, lent_o: bool) {
    // (0x1A6508: the throw damage's kind +0x26C cleared, so the walk's entries set next frame's)
    s.throw_dmg = (0, 0);
    // (0x1A6588: the reaction a move of the hitter's list, a shortcut my own)
    // (the side the walk picks it by: 0x1A5660 after the push-out)
    s.look(if s.borrowed { lent[0] } else { own[0] }, o.hips);
    if let Some((r, _)) = s.react.and_then(|r| r.get(usize::from(s.side)).copied().flatten()) {
        s.borrowed = r & 0x8000 == 0 && !lent_o;
    }
    let ls = if s.borrowed { lent[0] } else { own[0] };
    s.look(ls, o.hips);
    (s.opp_side, s.opp_state, s.opp_strong) = (o.side, o.state(), o.strong && !o.counter);
    s.see(o, if o.borrowed { lent[1] } else { own[1] });
    s.step(ls, pad);
    give(s, o, own[1], ls);
}

/// Attacker `s`'s hit test on `o` (0x1A6F80 -> 0x1A5C08), the hit record (0x1A4458), the damage (0x1A4A18) and the
/// reaction (0x1A2368): the damage dealt, whether it was guarded and the undiluted damage (+0x24).
fn strike(s: &mut Fighter, o: &mut Fighter, oi: usize, ls: &MoveList, lo: &MoveList, guard_damage: bool) -> Option<(u32, bool, u32)> {
    let id = Some(oi as u8);
    // (TEKKEN FORCE: up to three defenders a move; VS and TAG BRAWL keep main's one, unproven against PCSX2's VS)
    let open = if s.force { !s.done.contains(&id) } else { s.done[0].is_none() };
    let seg = open.then(|| s.touches(ls, o, lo)).flatten();
    if let Some(e) = s.done.iter_mut().find(|e| e.is_none()).filter(|_| seg.is_some()) {
        *e = id;
    }
    // (0x1A5EA8, every test's end: my attack at its last active frame and this move's hit not landed (+0x174), +0x259)
    // shortcut: VS keeps its landed-hit rule below (unproven against PCSX2's VS); upgrade with a VS measurement of a whiff.
    let last = s.frame == ls.word(s.mv, 12).unwrap_or(0) >> 8 & 0xFF;
    if s.force {
        s.late |= s.done[0].is_none() && last;
    }
    let seg = seg?;
    s.hit = true;
    if s.dmg != 0 || o.counter {
        o.hit_lock = 4;
    }
    let (counter, state) = (o.counter, o.state());
    let pass = |c: u16, p: u16| if matches!(c, 0xE8 | 0xE9) { counter || state & 0x400 != 0 } else { s.test(ls, c, p) };
    let (damage, rx, counter_record, clean) = ls.hit_record(s.mv, pass)?;
    s.dmg = damage & 0x3FFF;
    let guarded = o.guards(u32::from(s.level));
    let at = [seg[3], seg[4], seg[5]];
    // a hit of no damage (+0x2F, the attacker's +0x152 = 0: a grab's): kinds 7 and 8 at the segment's end, along
    // the attacker's body (0x1A479C: its turn +0x20 on (0, 0, 1000)); 0x1A4914 tests +0x152 before the guard, so a
    // standing (guarding) defender takes them too
    if damage & 0x3FFF == 0 {
        let (sn, cs) = angle(s.yaw).dsin_cos();
        o.sparks.extend([7, 8].map(|kind| Spark { kind, at, dir: [(sn * 1000.0) as i32, 0, (cs * 1000.0) as i32], hit: true }));
    }
    // (a grab, 0x4000: the throw's own moves and their damage effects follow)
    if damage == 0x4000 {
        return None;
    }
    // (0x1A63B8 -> 0x1A1AE0, after the hit tests, before the reactions and the damage) the defender's parry or
    // reversal: the first entry of its move with a code 0xEB-0x7FFF at its frame (0x1A0888) waits as its entry
    // and cancels the hit (+0x254 .. and my +0x258, 0x1A4DD8)
    // (each hit's defender walks at its hit, not both after all hit tests: the same, as no move of any list
    // parries while it attacks, the converter's `no_parry_while_attacking`)
    o.att = Some(Att { level: s.level, no_parry: s.no_parry, off: s.off, limbs: ls.word(s.mv, 11).unwrap_or(0), id: ls.word(s.mv, 5).unwrap_or(0) & 0xFFFF, dmg: s.dmg });
    let parry = o.walk_list(lo, o.mv, o.frame, false, false);
    o.att = None;
    if parry.is_some() {
        (o.pend, o.pend_end, s.hit) = (parry, None, false);
        return None;
    }
    if !s.force {
        s.late = last;
    }
    s.blocked = guarded;
    s.landed = !guarded;
    // the damage 0x1A4A18 (slot flags 0x1A48F8): the defender inside its counter window (+0x261) or with +0xC8 &
    // 0x400 takes 80 % (+0x2E), 40 % after a class 0x2000 entry (+0x15A); the 1.5 of +0x2D is never set by
    // 0x1A48F8; guarded: the chip only with +0x2A; the strong side (+0x2C -> +0x25A: the defender in its attack's
    // start-up, or either one's +0x2C8) deals d x 12 / 10 plus 3 / 10 of the defender's own damage, that x 3 / 10
    // by its frame over its first active one (or the frame past it) without a +0x2C8 (DIV1 at 0x1A4B64)
    let d = damage & 0x3FFF;
    let act = lo.word(o.mv, 12).unwrap_or(0) & 0xFF;
    let own = o.dmg;
    let strong = !guarded && (own != 0 && o.frame < act || o.nog > 0 || s.nog > 0);
    let d = if strong {
        let fr = if act == 0 || act < o.frame { o.frame } else { act };
        let b = own * 3 / 10;
        d * 12 / 10 + if o.nog > 0 || s.nog > 0 { b } else { b * 3 / 10 * o.frame / fr.max(1) }
    } else {
        d
    };
    let k = if o.juggle != 0 { 40 } else { 80 };
    // (guarded: the chip +0x2A with GUARD DAMAGE (0x197C38) or the attacker's +0x2C8, d / 10 + 2, 0x1A4A5C; PCSX2
    // t4eng34: Kazuya's 30 guarded took 5)
    let d = if guarded {
        if guard_damage || s.nog > 0 {
            d / 10 + 2
        } else {
            0
        }
    } else if counter || state & 0x400 != 0 {
        d * k / 100
    } else {
        d
    };
    o.health -= d as i32;
    // (0x1A61D4: +0x166, what the walls I am thrown into take)
    o.took = d as u16;
    // the effects (0x1A46D0): a hit kinds 0 and 1, then at 21 damage or more (the larger of the slot's +0x24,
    // the attacker's +0x152 (0x1A4A58), and its +0x26, the damage dealt (0x1A4C48, summed by 0x1A60D4): a strong
    // side's x 1.2 reaches it) the attacker's own (0x23C978) and 2; guarded 5 and 6; at the segment's end, along it
    let kinds: &[u8] = if guarded {
        &[5, 6]
    } else if (damage & 0x3FFF).max(d) >= 21 {
        &[0, 1, Spark::ATTACK, 2]
    } else if damage & 0x3FFF != 0 {
        &[0, 1]
    } else {
        &[]
    };
    let dir = [seg[3].wrapping_sub(seg[0]), seg[4].wrapping_sub(seg[1]), seg[5].wrapping_sub(seg[2])];
    o.sparks.extend(kinds.iter().map(|&kind| Spark { kind, at, dir, hit: true }));
    if o.down {
        log::debug!(target: "t4hit", "move {} hits one lying (move {}): {d}", s.mv, o.mv);
    }
    // the reaction record is the attacker's (block 0 of its list); its moves and pushbacks the defender's (the
    // lists share their low reaction moves and the pushbacks' first records)
    let rec = ls.moves.reactions.get(rx as usize).cloned().unwrap_or_default();
    if !guarded && d != 0 {
        (s.nog, o.nog) = (0, 0);
    }
    (o.strong, o.clean) = (strong, clean);
    // (each side's: the walk picks by its side then; the slot's damage +0x286, the attack's rise +0x690)
    let react = [0, 1, 2, 3].map(|side| reaction(&rec, guarded, strong, counter, state, side, counter_record).map(|(r, class)| (u32::from(r), u32::from(class))));
    // (0x1A68A0: a hit leaving no health takes shortcut 25, class 0x40 (0x1A1A60), unless the reaction's record (0x1A03E8:
    // a shortcut my list's, else the hitter's) has +0x28 & 0x800, or does not end in 0x8001 / 0x8002 and has +4 & 4 or a
    // +0x1D) [V PCSX2 r3_mash 198 / 304]
    // shortcut: TEKKEN FORCE only; VS keeps main's, unproven against PCSX2's VS.
    let ko = |r: u32| {
        let (rl, m) = if r & 0x8000 != 0 { (lo, lo.dest(r)) } else { (ls, r) };
        let w = |k: usize| rl.word(m, k).unwrap_or(0);
        w(10) & 0x800 == 0 && (matches!(w(4) & 0xFFFF, 0x8001 | 0x8002) || w(1) & 4 == 0 && w(7) >> 8 & 0xFF == 0)
    };
    let react = if s.force && o.health <= 0 && !guarded { react.map(|e| e.map(|(r, c)| if ko(r) { (0x8019, 0x40) } else { (r, c) })) } else { react };
    o.struck_by = d as i16;
    o.swing = s.attack[0][4] - s.attack[0][1];
    o.counter_rec = counter_record;
    o.react = Some(react);
    o.rec = rec;
    (o.struck, o.struck_now) = (true, true);
    Some((d, guarded, damage & 0x3FFF))
}

/// Effects 0x29-0x2B (0x1C1FF0..) set the opponent's +0x2D6 / +0x2D8 / +0x2DA, 0x3E-0x40 its +0x2DC (= += -=), 0x41-0x45
/// its +0x2DE (= += -= |= &=); effect 0x69 (0x1A1D28): the opponent's pending entry is move p of my list, class 0x40, due
/// at once at frame 1.
fn give(s: &mut Fighter, o: &mut Fighter, lo: &MoveList, ls: &MoveList) {
    for (c, p) in std::mem::take(&mut s.gives_var) {
        // its pushback's direction my +0x7C + p - 0x8000 (0x1C2758), and record p of my list (0x1C26E8): the wall
        // reactions' entry hands the pushback that put me against the wall to the attacker
        if c == 0x79 {
            o.push_dir = s.to.wrapping_add(p).wrapping_sub(0x8000);
            continue;
        }
        if c == 0x7A {
            (o.pushback, o.push_values) = record(ls, u32::from(p));
            o.push_rec = Some(u32::from(p));
            continue;
        }
        let k = match c {
            0x29..=0x2B => usize::from(c - 0x29),
            0x3E..=0x40 => 3,
            _ => 4,
        };
        if let Some(v) = o.var.get_mut(k) {
            *v = match c {
                0x3F | 0x42 => v.wrapping_add(p),
                0x40 | 0x43 => v.wrapping_sub(p),
                0x44 => *v | p,
                0x45 => *v & p,
                _ => p,
            };
        }
    }
    if let Some(p) = s.gives.take() {
        // (0x1A1D40: the opponent plays my list's move, a shortcut its own list's)
        o.borrowed = p & 0x8000 == 0 && !s.borrowed;
        (o.pend, o.pend_end, o.by_end, o.code, o.frame) = (Some((lo.dest(u32::from(p)), 0x40, 1)), None, 0, u32::from(p), 1);
    }
}

/// A fighter as the push-out sees it: its 8 spheres +0x4B4 (x, y, z, radius) from this frame's pose, the hips the
/// frame began with (+0x538, copied by 0x1BFE90 before the pose), its root (x, z) and facing +0x0E (65536 a turn).
struct Body {
    spheres: [[f32; 4]; 8],
    before: [f32; 3],
    root: [f32; 2],
    facing: u16,
}

impl Body {
    fn hips(&self) -> [f32; 3] {
        let s = self.spheres[3];
        [s[0], s[1], s[2]]
    }
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// 65536 a turn in radians.
/// 0x1A5660: the angle from hips `s` to hips `o` (the x / z differences cut to integers, 65536 a turn).
fn angle_to(s: [f32; 3], o: [f32; 3]) -> u16 {
    let (x, z) = (((o[0] - s[0]) as i32) as f32, ((o[2] - s[2]) as i32) as f32);
    (x.datan2(z) * 65536.0 / std::f32::consts::TAU) as i32 as u16
}

fn angle(a: u16) -> f32 {
    f32::from(a as i16) * std::f32::consts::TAU / 65536.0
}

/// Whether a move's limb bytes `limbs` (+0x2C..+0x2F) have one of kind `p` (0x1B4ED8, table 0x30C0D0; p 0: any).
fn limbs(limbs: u32, p: u16) -> bool {
    p == 0
        || limbs.to_le_bytes().into_iter().map(u16::from).any(|b| match p {
            1 => matches!(b, 1 | 2 | 0x1B..=0x22),
            3 => matches!(b, 3 | 4 | 0x16 | 0x55..=0x59 | 0x5C..=0x6E),
            7 => matches!(b, 7 | 0x28),
            8 => matches!(b, 8 | 0x37..=0x45),
            0xB => matches!(b, 7 | 0xB | 0x28 | 0x2E),
            0xC => matches!(b, 0xC | 0x46..=0x54),
            0xD => b == 0xD,
            0xE => matches!(b, 0xE | 0x31),
            0xF => matches!(b, 0xF | 0x32),
            0x10 => matches!(b, 0x10 | 0x11 | 0x17 | 0x18),
            0x12 => matches!(b, 0x12 | 0x35),
            0x13 => matches!(b, 0x13 | 0x36),
            0x14 => matches!(b, 0x14 | 0x15 | 0x19 | 0x1A),
            _ => b == p,
        })
}

/// `a` wrapped into -pi..pi (0x252430: fmod, then a turn off past either end).
fn wrap_pi(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let w = a % TAU;
    if w > PI {
        w - TAU
    } else if w < -PI {
        w + TAU
    } else {
        w
    }
}

fn dot3(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// 0x1D52E0: a x b (w kept from a).
fn cross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0], a[3]]
}

/// 0x1D5218: x, y, z by 1 / sqrt, w = 0.
fn normalize(a: [f32; 4]) -> [f32; 4] {
    let k = 1.0 / dot3(a, a).sqrt();
    [a[0] * k, a[1] * k, a[2] * k, 0.0]
}

/// 0x253678 + 0x253718: the turn of quaternion (axis sin a / 2, cos a / 2) about `axis` (not made unit).
fn axis_turn(axis: [f32; 4], a: f32) -> M {
    let (s, w) = (a * 0.5).dsin_cos();
    quat_turn([axis[0] * s, axis[1] * s, axis[2] * s, w])
}

/// 0x253718: quaternion `q` (x, y, z, w) as a turn.
fn quat_turn(q: [f32; 4]) -> M {
    let [x, y, z, _] = q;
    let (xx, xy, xz, xw) = (q[0] * x, q[1] * x, q[2] * x, q[3] * x);
    let (yy, yz, yw) = (q[1] * y, q[2] * y, q[3] * y);
    let (zz, zw) = (q[2] * z, q[3] * z);
    [
        [1.0 - (yy + zz) - (yy + zz), (xy - zw) + (xy - zw), (xz + yw) + (xz + yw), 0.0],
        [(xy + zw) + (xy + zw), 1.0 - (xx + zz) - (xx + zz), (yz - xw) + (yz - xw), 0.0],
        [(xz - yw) + (xz - yw), (yz + xw) + (yz + xw), 1.0 - (xx + yy) - (xx + yy), 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// The unit quaternion (x, y, z, w) of turn rows `m` (ok_tekken4_converter gltf::quat).
fn quat(m: &M) -> [f32; 4] {
    let tr = m[0][0] + m[1][1] + m[2][2];
    let [x, y, z, w] = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, 0.25 * s]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        [0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        [(m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        [(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s, (m[1][0] - m[0][1]) / s]
    };
    let n = (x * x + y * y + z * z + w * w).sqrt().max(1e-9);
    [x / n, y / n, z / n, w / n]
}

/// 0x253AD0 -> 0x253828 -> 0x253718: the turn of `a` moved toward turn `b` by `t` along the shortest arc (the
/// quaternions' slerp); `a`'s place kept.
fn slerp_turn(a: &M, b: &M, t: f32) -> M {
    let mut m = quat_turn(slerp_q(quat(a), quat(b), t));
    m[3] = a[3];
    m
}

/// Hand pose `k` of the list's (the rest turn when it has none).
fn hand_pose(l: &MoveList, k: u8) -> [[f32; 4]; 15] {
    let mut out = [[0.0, 0.0, 0.0, 1.0]; 15];
    if let Some(p) = l.hands.get(usize::from(k)) {
        out.iter_mut().zip(p).for_each(|(o, q)| *o = *q);
    }
    out
}

/// Quaternion `p` moved toward `r` by `t` along the shortest arc (0x253828).
fn slerp_q(p: [f32; 4], mut r: [f32; 4], t: f32) -> [f32; 4] {
    let mut c: f32 = p.iter().zip(&r).map(|(x, y)| x * y).sum();
    if c < 0.0 {
        (c, r) = (-c, r.map(|v| -v));
    }
    let c = c.min(1.0);
    // (acos by atan2: detmath has no acos)
    let th = (1.0 - c * c).max(0.0).sqrt().datan2(c);
    let (u, v) = if th.dsin().abs() < 1e-5 { (1.0 - t, t) } else { (((1.0 - t) * th).dsin() / th.dsin(), (t * th).dsin() / th.dsin()) };
    let mut q = p.map(|x| x * u);
    q.iter_mut().zip(r).for_each(|(x, y)| *x += y * v);
    q
}

/// The push-out of `a` and `b` (0x1BF680) when both moves are attacks (`attacking`: both moves' +0x30 non-zero):
/// what is added to each one's root and hips (+0x6B0: x, z). The deepest overlap of any two spheres; two attacks whose
/// points 200 ahead of the hips crossed push 400 at least, at once; else half of it a frame, each fighter along its
/// facing (turned back when the other is more than 90 degrees off it), the one whose hips moved more this frame
/// pushed more, and each carried along by the other's movement.
fn push_out(a: &Body, b: &Body, attacking: bool) -> ([f32; 2], [f32; 2]) {
    let mut depth = 0.0f32;
    for s in &a.spheres {
        for t in &b.spheres {
            let r = s[3] + t[3];
            if s[3] == 0.0 || t[3] == 0.0 || t.iter().zip(s).take(3).any(|(t, s)| (t - s).abs() >= r) {
                continue;
            }
            depth = depth.max(r - dist3([s[0], s[1], s[2]], [t[0], t[1], t[2]]));
        }
    }
    let (ha, hb) = (a.hips(), b.hips());
    // 0x1000 units: 0x400 - facing / 16 (signed, toward zero)
    let turn = |f: u16| 0x400 - i32::from(f as i16) / 16;
    let rad = |t: i32| t as f32 * std::f32::consts::TAU / 4096.0;
    let mut whole = false;
    if attacking && (depth > 0.0 || (ha[1] - hb[1]).abs() < 300.0) {
        let ahead = |h: [f32; 3], f: u16| [h[0] + rad(turn(f)).dcos() * 200.0, h[2] + rad(turn(f)).dsin() * 200.0];
        let (pa, pb) = (ahead(ha, a.facing), ahead(hb, b.facing));
        let d = [pb[0] - pa[0], pb[1] - pa[1]];
        let r = [b.root[0] - a.root[0], b.root[1] - a.root[1]];
        if d[0].abs() < 500.0 && d[1].abs() < 500.0 && r[0] * d[0] + r[1] * d[1] < 0.0 {
            depth = depth.max(400.0);
            whole = true;
        }
    }
    if depth <= 0.0 {
        return ([0.0; 2], [0.0; 2]);
    }
    let (na, nb) = shove(a, b, depth);
    // shortcut: the 16-frame +0x14C weighting (gp-0x5324) of throws is left out
    let k = if whole { 1.0 } else { 0.5 };
    (na.map(|v| v * k), nb.map(|v| v * k))
}

/// Two TEKKEN FORCE soldiers' push-out (0x1C06B0): their hips' spheres (3) as 800 together, each moved as by
/// [`shove`], the one nearer the player `at` (0x25CB58, 3D 0x1D4B28) by 0.1 of it and the other by 0.9.
/// shortcut: 0x25CB58's other choice (the boss' slot while 1P's +0x19D) is left out.
fn crowd(a: &Body, b: &Body, at: [f32; 3]) -> ([f32; 2], [f32; 2]) {
    let (s, t) = (a.spheres[3], b.spheres[3]);
    if t.iter().zip(&s).take(3).any(|(t, s)| (t - s).abs() >= 800.0) {
        return ([0.0; 2], [0.0; 2]);
    }
    let depth = 800.0 - dist3([s[0], s[1], s[2]], [t[0], t[1], t[2]]);
    if depth <= 0.0 {
        return ([0.0; 2], [0.0; 2]);
    }
    let (na, nb) = shove(a, b, depth);
    let (ka, kb) = if dist3(b.hips(), at) < dist3(a.hips(), at) { (0.9, 0.1) } else { (0.1, 0.9) };
    (na.map(|v| v * ka), nb.map(|v| v * kb))
}

/// Push-out `depth` parted by how far each one's hips moved since their copy (both still: halves), each along its
/// facing, or its back when the other is more than 90 degrees off it (0x1BFF18, 0x1C06B0): x, z of each.
fn shove(a: &Body, b: &Body, depth: f32) -> ([f32; 2], [f32; 2]) {
    let (ha, hb) = (a.hips(), b.hips());
    let turn = |f: u16| 0x400 - i32::from(f as i16) / 16;
    let rad = |t: i32| t as f32 * std::f32::consts::TAU / 4096.0;
    let (ma, mb) = (dist3(ha, a.before), dist3(hb, b.before));
    let to = ((hb[0] - ha[0]).datan2(hb[2] - ha[2]) * (65536.0 / std::f32::consts::TAU)) as i32 & 0xFFFF;
    let to = 0x400 - (to >> 4);
    // each pushes along its facing, or its back when the other is more than 90 degrees off it
    let side = |t: i32, to: i32| {
        let d = (t - to) & 0xFFF;
        if d.min(0x1000 - d) > 0x400 {
            t + 0x800
        } else {
            t
        }
    };
    let (sa, sb) = (rad(side(turn(a.facing), to)), rad(side(turn(b.facing), to + 0x800)));
    let (wa, wb) = if ma == 0.0 && mb == 0.0 { (1.0, 1.0) } else { (ma, mb) };
    let s = if wa + wb == 0.0 { 1.0 } else { wa + wb };
    let (fa, fb) = (depth * wa / s, depth * wb / s);
    let na = [sb.dcos() * mb - sa.dcos() * fa, sb.dsin() * mb - sa.dsin() * fa];
    let nb = [sa.dcos() * ma - sb.dcos() * fb, sa.dsin() * ma - sb.dsin() * fb];
    (na, nb)
}

/// `v` (x, z in the fighter's frame) turned to facing `f` (+0x0E, 65536 a turn) as the game turns motion tracks.
/// A rotation track's turn (ok_tekken4_converter `export_motion::rot_of`): axis Ry(ay) Rx(ax) (0, 0, 1), angle -a.
fn rot_of(v: [i16; 3]) -> M3 {
    let k = std::f32::consts::TAU / 65536.0;
    let (ax, ay, a) = (f32::from(v[0]) * k, f32::from(v[1]) * k, -f32::from(v[2]) * k);
    let ((sx, cx), (sy, cy)) = (ax.dsin_cos(), ay.dsin_cos());
    let d = [cx * sy, -sx, cx * cy];
    let (s, c) = a.dsin_cos();
    let v = 1.0 - c;
    [
        [c + d[0] * d[0] * v, d[0] * d[1] * v - d[2] * s, d[0] * d[2] * v + d[1] * s],
        [d[1] * d[0] * v + d[2] * s, c + d[1] * d[1] * v, d[1] * d[2] * v - d[0] * s],
        [d[2] * d[0] * v - d[1] * s, d[2] * d[1] * v + d[0] * s, c + d[2] * d[2] * v],
    ]
}

fn mul3(a: M3, b: M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j]))
}

fn transpose(m: M3) -> M3 {
    [0, 1, 2].map(|i| [m[0][i], m[1][i], m[2][i]])
}

/// The game's matrix (VU0, ok_tekken4_converter's ik.rs): rows x, y, z axes and the place; a point is row 0 x + row 1
/// y + row 2 z + row 3.
type M = [[f32; 4]; 4];
const UNIT: M = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn dot4(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn scale4(a: [f32; 4], s: f32) -> [f32; 4] {
    a.map(|v| v * s)
}

/// 0x1D5AD8: m applied to (x, y, z, w).
fn apply(m: &M, v: [f32; 4]) -> [f32; 4] {
    let [a, b, c, d] = m;
    let [x, y, z, w] = v;
    [0, 1, 2, 3].map(|k| a[k] * x + b[k] * y + c[k] * z + d[k] * w)
}

/// 0x1D5B48: a then b (a's rows apply b's).
fn mul4(a: &M, b: &M) -> M {
    b.map(|r| apply(a, r))
}

/// 0x1D5C78: the inverse of a turn and a place.
fn inverse(m: &M) -> M {
    let [a, b, c, t] = m;
    [[a[0], b[0], c[0], 0.0], [a[1], b[1], c[1], 0.0], [a[2], b[2], c[2], 0.0], [-dot4(*a, *t), -dot4(*b, *t), -dot4(*c, *t), t[3]]]
}

/// Game bones of the 0x90 records (model +0x18C): their local and world matrices and parents (`None`: the base).
struct Bones {
    local: Vec<M>,
    world: Vec<M>,
    parent: Vec<Option<usize>>,
    base: M,
}

/// The neck faces along its Y axis, the head along X (0x18B260 / 0x18B320).
fn head_turn(g: usize, yaw: f32, pitch: f32) -> M {
    let ((sy, cy), (sp, cp)) = (yaw.dsin_cos(), pitch.dsin_cos());
    let r = [[cp, sp * cy, sp * sy, 0.0], [-sp, cp * cy, cp * sy, 0.0], [0.0, -sy, cy, 0.0], [0.0; 4]];
    if g == 3 {
        r
    } else {
        [r[1], r[2], r[0], r[3]]
    }
}

impl Bones {
    fn update(&mut self, k: usize) {
        let p = self.parent.get(k).copied().flatten().and_then(|p| self.world.get(p)).copied().unwrap_or(self.base);
        if let (Some(w), Some(l)) = (self.world.get_mut(k), self.local.get(k)) {
            *w = mul4(&p, l);
        }
    }

    fn world(&self, k: usize) -> M {
        self.world.get(k).copied().unwrap_or(UNIT)
    }

    fn local(&self, k: usize) -> M {
        self.local.get(k).copied().unwrap_or(UNIT)
    }

    fn set_local(&mut self, k: usize, m: M) {
        if let Some(l) = self.local.get_mut(k) {
            *l = m;
        }
    }
}

/// The look-at's body turn (0x18B5E8 from 0x18BE60): game bone 0 turned by `a` (radians, as the facing turns), the
/// bones under it with it, and the legs bent again (0x186D78, thigh / shin `l1` / `l2`) so each foot keeps its place
/// and turn.
fn turn_body(bones: &mut Bones, a: f32, l1: f32, l2: f32) {
    let (s, c) = a.dsin_cos();
    let r = [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let feet = [bones.world(16), bones.world(20)];
    bones.set_local(0, mul4(&bones.local(0), &r));
    for k in 0..bones.world.len() {
        bones.update(k);
    }
    for ((top, foot), old) in [(14, 16), (18, 20)].into_iter().zip(feet) {
        let (mut a, mut b) = (bones.local(top), bones.local(top + 1));
        two_bone(&bones.world(13), &mut a, &mut b, old[3], true, l1, l2);
        bones.set_local(top, a);
        bones.set_local(top + 1, b);
        bones.update(top);
        bones.update(top + 1);
        // (0x18DE08: the foot's turn rows from its old world ones, under the new shin)
        let mut f = bones.local(foot);
        let inv = inverse(&bones.world(top + 1));
        for (o, r) in f.iter_mut().zip(old).take(3) {
            *o = apply(&inv, [r[0], r[1], r[2], 0.0]);
        }
        bones.set_local(foot, f);
    }
    for k in 0..bones.world.len() {
        bones.update(k);
    }
}

/// 0x186D78: the two-bone limb under `parent` (its upper `a` and lower `b` local matrices, lengths `l1`, `l2` along
/// their x) bent so its end reaches `target` (world); `bend` the knee's side (1 the legs).
fn two_bone(parent: &M, a: &mut M, b: &mut M, target: [f32; 4], bend: bool, l1: f32, l2: f32) {
    let sub = |x: [f32; 4], y: [f32; 4]| [x[0] - y[0], x[1] - y[1], x[2] - y[2], x[3] - y[3]];
    let scale3 = |x: [f32; 4], s: f32| [x[0] * s, x[1] * s, x[2] * s, x[3]];
    // (0x186CB8) the target in the parent's frame
    let d = sub(target, parent[3]);
    let t = [dot4(d, parent[0]), dot4(d, parent[1]), dot4(d, parent[2]), 1.0];
    let phi = (-b[0][1]).datan2(b[0][0]);
    let k = l1 * l1 - l2 * l2;
    // (the end where the limb now puts it, from the upper bone's rows)
    let w = sub(scale4(a[0], l2 * phi.dcos() + l1), scale3(a[1], l2 * phi.dsin()));
    let mut frame = UNIT;
    if dot4(w, w) < 1e-5 {
        (frame[0], frame[1]) = if bend { (scale4(a[0], -1.0), a[1]) } else { (a[0], scale4(a[1], -1.0)) };
        frame[2] = a[2];
    } else {
        let r0 = scale3(w, 1.0 / dot4(w, w).sqrt());
        frame[0] = [r0[0], r0[1], r0[2], frame[0][3]];
        let q2 = a[2];
        frame[1] = [q2[1] * r0[2] - q2[2] * r0[1], q2[2] * r0[0] - q2[0] * r0[2], q2[0] * r0[1] - q2[1] * r0[0], frame[1][3]];
        frame[2] = a[2];
    }
    let v = [t[0] - a[3][0], t[1] - a[3][1], t[2] - a[3][2], t[3]];
    let dd = dot4(v, v);
    let dist;
    if dd < 1e-5 {
        (a[0], a[1], a[2]) = (frame[0], frame[1], frame[2]);
        (b[0], b[1], b[2]) = (frame[0], frame[1], frame[2]);
        dist = 0.0;
    } else {
        dist = dd.sqrt();
        let v = scale4(v, 1.0 / dist);
        let r = frame[0];
        let u = [r[1] * v[2] - r[2] * v[1], r[2] * v[0] - r[0] * v[2], r[0] * v[1] - r[1] * v[0], 0.0];
        let uu = dot4(u, u);
        if uu < 1e-5 {
            (a[0], a[1], a[2]) = (frame[0], frame[1], frame[2]);
        } else {
            let s = uu.sqrt();
            let c = dot4(frame[0], v);
            let u = scale4(u, 1.0 / s);
            let k1 = scale4(u, 1.0 - c);
            let rot = [
                [u[0] * k1[0] + c, u[0] * k1[1] + u[2] * s, u[2] * k1[0] - u[1] * s, 0.0],
                [u[0] * k1[1] - u[2] * s, u[1] * k1[1] + c, u[1] * k1[2] + u[0] * s, 0.0],
                [u[2] * k1[0] + u[1] * s, u[1] * k1[2] - u[0] * s, u[2] * k1[2] + c, 0.0],
                a[3],
            ];
            *a = mul4(&rot, &frame);
        }
        (b[0], b[1], b[2]) = ([1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]);
    }
    if l1 + l2 <= dist {
        return;
    }
    if dist <= (l1 - l2).abs() {
        b[0] = scale4(b[0], -1.0);
        b[1] = scale4(b[1], -1.0);
        return;
    }
    let cs = |c: f32| -> (f32, f32) {
        if 1.0 < c {
            (1.0, 0.0)
        } else if c < -1.0 {
            (-1.0, 0.0)
        } else {
            (c, (1.0 - c * c).sqrt())
        }
    };
    let (ca, mut sa) = cs((dd + k) / (2.0 * dist * l1));
    if bend {
        sa = -sa;
    }
    let m1 = [[ca, sa, 0.0, 0.0], [-sa, ca, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    *a = mul4(a, &m1);
    let (cb, mut sb) = cs((dd - k) / (2.0 * dist * l2));
    if bend {
        sb = -sb;
    }
    let (s, c) = (sa * cb + ca * sb, ca * cb - sa * sb);
    let m2 = [[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    *b = mul4(b, &m2);
}

/// The motions' channels a frame (ok_tekken4_converter's `motion::CHANNELS`: 23 tracks of 3).
pub const CHANNELS: usize = 69;

/// The file bones the turn tracks drive (ok_tekken4_converter's `export_motion::TRACK_BONE`: track, file bone).
const TRACK_BONE: [(usize, usize); 18] =
    [(4, 0), (5, 12), (7, 2), (8, 3), (9, 4), (10, 5), (11, 6), (12, 7), (13, 8), (14, 9), (15, 10), (16, 11), (17, 13), (18, 14), (19, 15), (20, 17), (21, 18), (22, 19)];

fn track_rot(fr: &[i16; CHANNELS], t: usize) -> M3 {
    rot_of([fr[3 * t], fr[3 * t + 1], fr[3 * t + 2]])
}

/// Each track's turn in frame `fr`.
fn turns(fr: &[i16; CHANNELS]) -> [M3; 23] {
    std::array::from_fn(|t| track_rot(fr, t))
}

/// The turns between frames `a` and `b` at `w` (0 < w < 1) as 0x184D30 samples a fractional frame: each track's
/// quaternion slerped (0x253828: the shorter way; under 1e-5 radians apart `a`'s; ok_tekken4_converter ae2499a).
fn turns_between(a: &[i16; CHANNELS], b: &[i16; CHANNELS], w: f32) -> [M3; 23] {
    let quat = |t: usize, v: &[i16; CHANNELS]| {
        let k = std::f32::consts::TAU / 65536.0;
        let (ax, ay, h) = (f32::from(v[3 * t]) * k, f32::from(v[3 * t + 1]) * k, -f32::from(v[3 * t + 2]) * k / 2.0);
        let ((sx, cx), (sy, cy), (s, c)) = (ax.dsin_cos(), ay.dsin_cos(), h.dsin_cos());
        [cx * sy * s, -sx * s, cx * cy * s, c]
    };
    std::array::from_fn(|t| {
        let (p, q) = (quat(t, a), quat(t, b));
        let d = (0..4).map(|i| p[i] * q[i]).sum::<f32>().clamp(-1.0, 1.0);
        // (acos |d| as atan2 of its sine and cosine: the deterministic maths has no acos)
        let th = (1.0 - d * d).max(0.0).sqrt().datan2(d.abs());
        let r = if th < 1e-5 {
            p
        } else {
            let (k0, k1, n) = (((1.0 - w) * th).dsin(), (w * th).dsin() * d.signum(), th.dsin());
            [0, 1, 2, 3].map(|i| (p[i] * k0 + q[i] * k1) / n)
        };
        let [x, y, z, qw] = r;
        [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * qw), 2.0 * (x * z + y * qw)],
            [2.0 * (x * y + z * qw), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * qw)],
            [2.0 * (x * z - y * qw), 2.0 * (y * z + x * qw), 1.0 - 2.0 * (x * x + y * y)],
        ]
    })
}

/// The turns of tracks 3, 4, 5 (global root, upper body, pelvis) as 0x1852E0 leaves them (0x185168): unless the move
/// keeps them (`keep`: its +0x28 bit 31) or the root tilts more than 45 degrees (|m11| < gp-0x7020), the root keeps only
/// track 2's yaw (0x1844D8) and hands the rest of its turn to the upper body and the pelvis.
fn roots(r: &[M3; 23], keep: bool) -> [M3; 3] {
    let (m3, m4, m5) = (r[3], r[4], r[5]);
    if keep || m3[1][1].abs() < std::f32::consts::FRAC_1_SQRT_2 {
        return [m3, m4, m5];
    }
    let r2 = r[2];
    let (s, c) = (-r2[2][0]).datan2(r2[0][0]).dsin_cos();
    let y = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
    let q = mul3(transpose(y), m3);
    [y, mul3(q, m4), mul3(q, m5)]
}

/// The spine as the game computes it after setting the tracks (0x182E28..0x183138): the pelvis M5 (file bone 12) and
/// the upper body M4 (file bone 0), constant points (0x32A520..0x32A550, mm) and channel 18 (a point up the spine in
/// the pelvis' frame): the lower spine's turn (in track 4's place) and the upper spine's local one.
fn spine(x6: f32, [_, m4, m5]: [M3; 3], t0: [f32; 3], t12: [f32; 3]) -> (M3, M3) {
    let add = |a: [f32; 3], b: [f32; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |a: [f32; 3]| {
        let l = dot(a, a).sqrt().max(1e-9);
        a.map(|x| x / l)
    };
    let at = |m: M3, t: [f32; 3], p: [f32; 3]| [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + t[i]);
    // (libvu0's two-step frame: x from a, y = b made orthogonal to it, z = x * y; then on x2 = c: z2 = z orthogonal
    // to x2, y2 = z2 * x2; columns x2, y2, z2)
    let frame = |a: [f32; 3], b: [f32; 3], c: [f32; 3]| -> M3 {
        let x = unit(a);
        let y = unit(sub(b, x.map(|v| v * dot(b, x))));
        let z = cross(x, y);
        let x2 = unit(c);
        let z2 = unit(sub(z, x2.map(|v| v * dot(z, x2))));
        let y2 = cross(z2, x2);
        [[x2[0], y2[0], z2[0]], [x2[1], y2[1], z2[1]], [x2[2], y2[2], z2[2]]]
    };
    let p0 = at(m5, t12, [-130.0, 400.0, 0.0]);
    let p1 = at(m5, t12, [x6, 0.0, 0.0]);
    let b = at(m4, t0, [130.0, -400.0, 0.0]);
    let c = at(m4, t0, [400.0, 0.0, 0.0]);
    let f1 = frame(add(b, p0), c, add(p1, c));
    let d = at(f1, t0, [130.0, 0.0, 0.0]);
    let f2 = frame(sub(b, d), sub(c, d), sub(c, d));
    (f1, mul3(transpose(f1), f2))
}

/// The local turns the FK 0x182D28 leaves in the bone matrices (+0x18C, the first 0x40 of each 0x90) for frame `fr`
/// (ok_tekken4_converter's `export_motion::locals`): game bone 0 the global root, game bone g the file's g - 1 (its
/// track, the spine's rebuild, or the bind); `keep` the move's +0x28 bit 31 ([`roots`]).
fn locals(l: &MoveList, fr: &[i16; CHANNELS], keep: bool) -> Vec<M3> {
    locals_of(l, &turns(fr), f32::from(fr[18]), keep)
}

/// [`locals`] of each track's turn `r` and track 6's x `x6`. TEKKEN FORCE's soldier (0x25B5F4) has no spine rebuild: its
/// upper body turns by track 4 itself (its 18 bones' turns are tracks 3, 4, 7 x 8, 9-16, 5, 17-22: table 0x2DCC78).
fn locals_of(l: &MoveList, r: &[M3; 23], x6: f32, keep: bool) -> Vec<M3> {
    let skel = &l.skeleton;
    let nb = skel.len().min(21);
    let turns = roots(r, keep);
    let sp = match (skel.first(), skel.get(12)) {
        (Some(b0), Some(b12)) if l.character != 20 => Some(spine(x6, turns, b0.1, b12.1)),
        _ => None,
    };
    let own = skel.iter().enumerate().take(nb).map(|(i, bone)| {
        let tracked = TRACK_BONE.iter().find(|&&(_, fb)| fb == i).map(|&(t, _)| t);
        match (tracked, sp) {
            (Some(_), Some(s)) if i == 0 => s.0,
            (Some(t @ (4 | 5)), _) => turns.get(t - 3).copied().unwrap_or(bone.2),
            (Some(t), _) => r.get(t).copied().unwrap_or(bone.2),
            (None, Some(s)) if i == 1 => s.1,
            _ => bone.2,
        }
    });
    std::iter::once(turns[0]).chain(own).collect()
}

/// The root's matrix (0x183840): its place over the floor at `y`, turned by the body's turn `yaw`.
fn base(anchor: [f32; 2], y: f32, yaw: u16) -> M {
    let (s, c) = angle(yaw).dsin_cos();
    [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [anchor[0], y, anchor[1], 1.0]]
}

/// A bone's local matrix from its turn `m` (columns = the game's rows) and place `t`.
fn turn_place(m: &M3, t: [f32; 3]) -> M {
    let [a, b, c] = m;
    [[a[0], b[0], c[0], 0.0], [a[1], b[1], c[1], 0.0], [a[2], b[2], c[2], 0.0], [t[0], t[1], t[2], 1.0]]
}

/// The game bones' matrices (0x182D28's 0x90 records: game bone 0 the global root at the pelvis, g the file's g - 1 up
/// to the helper points 22-26 by their bind) from the motion's local turns `locals` ([`locals`], columns = the game's
/// rows), the pelvis and the root's matrix.
fn game_bones(skel: &[(Option<usize>, [f32; 3], M3)], locals: &[M3], pelvis: [f32; 3], base: M) -> Bones {
    let n = skel.len().min(26);
    let mut local = vec![turn_place(locals.first().unwrap_or(&[[0.0; 3]; 3]), pelvis)];
    let mut parent = vec![None];
    for (i, bone) in skel.iter().enumerate().take(n) {
        let p = bone.0.filter(|&p| p < i);
        let turn = locals.get(i + 1).copied().unwrap_or(bone.2);
        local.push(turn_place(&turn, if p.is_some() { bone.1 } else { [0.0; 3] }));
        parent.push(Some(p.map_or(0, |p| p + 1)));
    }
    let mut bones = Bones { world: local.clone(), local, parent, base };
    for k in 0..bones.world.len() {
        bones.update(k);
    }
    bones
}

/// TEKKEN FORCE's soldier's blend (0x25B590 -> 0x253828): turn `a` slerped toward `b` by `w`.
fn slerp3(a: &M3, b: &M3, w: f32) -> M3 {
    let m4 = |m: &M3| [[m[0][0], m[0][1], m[0][2], 0.0], [m[1][0], m[1][1], m[1][2], 0.0], [m[2][0], m[2][1], m[2][2], 0.0], [0.0, 0.0, 0.0, 1.0]];
    let m = quat_turn(slerp_q(quat(&m4(a)), quat(&m4(b)), w));
    [0, 1, 2].map(|i| [m[i][0], m[i][1], m[i][2]])
}

/// A bone's local turn `m` plus `w` of the difference `d` (0x254840): its x and y columns moved and made a turn again.
fn blend_turn(m: M3, d: M3, w: f32) -> M3 {
    let ([[a0, a1, _], [b0, b1, _], [c0, c1, _]], [[e0, e1, _], [f0, f1, _], [g0, g1, _]]) = (m, d);
    let unit = |v: [f32; 3]| {
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if l == 0.0 {
            v
        } else {
            v.map(|x| x / l)
        }
    };
    let x @ [x0, x1, x2] = unit([a0 + w * e0, b0 + w * f0, c0 + w * g0]);
    let b = [a1 + w * e1, b1 + w * f1, c1 + w * g1];
    let k: f32 = x.iter().zip(b).map(|(x, b)| x * b).sum();
    let [y0, y1, y2] = unit([b[0] - x0 * k, b[1] - x1 * k, b[2] - x2 * k]);
    let [z0, z1, z2] = [x1 * y2 - x2 * y1, x2 * y0 - x0 * y2, x0 * y1 - x1 * y0];
    [[x0, y0, z0], [x1, y1, z1], [x2, y2, z2]]
}

/// The pelvis place `t` as 0x254390 takes it into the frame of the global root's turn `r` (x / z).
fn root_turned(r: M3, t: [f32; 3]) -> [f32; 3] {
    [r[0][0] * t[0] + r[2][0] * t[2], t[1], r[0][2] * t[0] + r[2][2] * t[2]]
}

/// The frame a pending entry of option `opt` starts its move at (0x254390 with 0x1A0BA8), its waiting frame `pf`:
/// 0x400 the waiting frame, 0x800 that frame moved by the option's byte 2 (bits 28-31: +, -, + from +0x9C, - from
/// +0x9C) or the byte itself, others 0.
/// shortcut: +0x9C (the frame of the move before) is taken as the waiting frame's; upgrade when a row needs it.
fn start_frame(opt: u32, pf: i32) -> i32 {
    let (hi, n) = (opt >> 16, (opt >> 16 & 0xFF) as i32);
    match opt & 0x3C00 {
        0x400 => pf,
        0x800 if hi & 0x1000 != 0 => pf + n,
        0x800 if hi & 0x2000 != 0 => pf - n,
        0x800 if hi & 0x4000 != 0 => pf + n,
        0x800 if hi & 0x8000 != 0 => pf - n,
        0x800 => n,
        _ => 0,
    }
}

fn turn(v: [f32; 2], f: u16) -> [f32; 2] {
    let (s, c) = (f32::from(f) * std::f32::consts::TAU / 65536.0).dsin_cos();
    [v[0] * c + v[1] * s, v[1] * c - v[0] * s]
}

/// The root (x, z) a move switch leaves, by the taken entry's option word (+0x0C; 0x1A2740 keeps it in +0x324, bit 16
/// in +0x332, bit 17 in +0x333): `anchor` is +0x14, where the last pose put track 0 (the root plus track 0 turned by
/// the facing, before the frame's push-out), `hips` +0xE00, `tracks` the new move's tracks 0 and 1 (x, z, by the
/// character's scale +0xDB4) at its `frame` - 2 (at least 0), `facing` the new facing. 0x1A0F78 keeps track 0 where
/// it was (bit 17: the hips) as the new motion goes on from its frame (from nothing at frame 1); classes 0x400 /
/// 0xC00 / 0x1000 then re-root on the hips at the pose (+0x198, 0x1833D0), 0x1C00 puts the root on the anchor
/// (0x1A14E8), bit 16 and the other classes leave it.
/// shortcut: class 0x1800 (0x1A1320: a throw's partner put against the thrower's track 0 over 16 frames) leaves it;
/// upgrade with the throws.
fn switch_root(option: u32, root: [f32; 2], anchor: [f32; 2], hips: [f32; 2], tracks: [f32; 4], frame: u32, facing: u16) -> [f32; 2] {
    let less = |a: [f32; 2], v: [f32; 2]| {
        let t = turn(v, facing);
        [a[0] - t[0], a[1] - t[1]]
    };
    let both = [tracks[0] + tracks[2], tracks[1] + tracks[3]];
    let from = |v: [f32; 2]| if frame > 1 { v } else { [0.0; 2] };
    match option & 0x3C00 {
        _ if option & 0x1_0000 != 0 => root,
        0x400 | 0xC00 | 0x1000 => less(hips, both),
        0 | 0x800 | 0x2000 if option & 0x2_0000 != 0 => less(hips, from(both)),
        0 | 0x800 | 0x2000 => less(anchor, from([tracks[0], tracks[1]])),
        0x1C00 => anchor,
        _ => root,
    }
}

/// The move the defender reacts with (0x1A2368; 0x8000 | k = shortcut k) and the class it is entered by (+0x324, set by
/// 0x1A0D00: which pushback and turn of the record 0x1A2740 takes, [`pushback`]) from the landing hit's reaction record
/// (block 0, 80 bytes: u16 moves +0x34..+0x4E): guarded (+0x256) +0x48 / +0x4A; a counter hit (`counter` +0x261, or
/// +0xC8 & 0x400) by the side +0x88 from +0x34 / +0x3C / +0x44 / +0x40 (the pair's second when airborne, +0xC8 & 0x200),
/// or shortcuts 26-31 (0x1B1C30) when the record was not the chain's counter-hit one (`counter_record`, +0x32C);
/// airborne +0x4E; down (+0xC8 & 4) +0x4C; else by the side again (+0x38 at the front with +0x25A `strong`), the pair's
/// first when standing (+0xC8 & 2).
fn reaction(rec: &[u8], guarded: bool, strong: bool, counter: bool, state: u32, side: u16, counter_record: bool) -> Option<(u16, u16)> {
    let u = |o: usize| Some(u16::from_le_bytes(*rec.get(o..)?.first_chunk()?));
    let (air, standing) = (state & 0x200 != 0, state & 2 != 0);
    let pair = |o: usize, second: bool| u(if second { o + 2 } else { o });
    // by side: the front's pair, then 1, 2, 3 (side 3's second is +0x42)
    let by_side = |front: usize, second: bool| match side {
        0 => pair(front, second),
        1 => pair(0x3C, second),
        2 => pair(0x44, second),
        3 => pair(0x40, second),
        _ => None,
    };
    let with = |class: u16| move |m: u16| (m, class);
    if guarded {
        pair(0x48, !standing).map(with(0x17))
    } else if counter || state & 0x400 != 0 {
        if !counter_record {
            let k = match (air, side) {
                (false, 1) => 4,
                (false, 3) => 3,
                (false, _) => 0,
                (true, 1 | 2) => 5,
                (true, _) => 2,
            };
            return Some((0x801A + k, 0x2318));
        }
        by_side(0x34, air).map(with(0x2318))
    } else if air {
        u(0x4E).map(with(0x19))
    } else if state & 4 != 0 {
        u(0x4C).map(with(0x19))
    } else if strong {
        by_side(0x38, !standing).map(with([0x1A, 0x5D, 0x5C, 0x5E].get(usize::from(side)).copied().unwrap_or(0)))
    } else {
        by_side(0x34, !standing).map(with([0x5B, 0x5D, 0x5C, 0x5E].get(usize::from(side)).copied().unwrap_or(0)))
    }
}

/// The pushback a move entered by class `class` (+0x324 & 0x3F; 0x1A2740 / 0x1A1568) takes from the last hit's reaction
/// record `rec` (+0x338): the block 3 record (its index at +0x00 / +0x04 / +0x08 / +0x0C / +0x10 / +0x14 / +0x18), the
/// direction (u16 at +0x1C..+0x26, 0x8000 = straight away from the opponent) and the turn of the facing (s16 at
/// +0x28..+0x32); `None` for the classes without one.
fn pushback(rec: &[u8], class: u32) -> Option<(u32, u16, i16)> {
    let u = |o: usize| Some(u16::from_le_bytes(*rec.get(o..)?.first_chunk()?));
    let w = |o: usize| Some(u32::from_le_bytes(*rec.get(o..)?.first_chunk()?));
    let (r, d, t) = match class & 0x3F {
        0x17 => (0x18, 0x1C, 0x28),
        0x19 => (0x14, 0x26, 0x32),
        0x1A => (0x10, 0x1C, 0x30),
        0x1B | 0x1F => (0x00, 0x1C, 0x28),
        0x1C => (0x04, 0x1E, 0x2A),
        0x1D => (0x08, 0x20, 0x2C),
        0x1E => (0x0C, 0x22, 0x2E),
        _ => return None,
    };
    Some((w(r)?, u(d)?, u(t)? as i16))
}

/// A fighter's height for the attack aim (gp-0x5068, 0x1866D8 at the fight's start): its percent x 1150 plus game bones
/// 2's and 3's places on their parents (x).
fn aim_height(l: &MoveList) -> f32 {
    let len = |g: usize| l.skeleton.get(g - 1).map_or(0.0, |b| b.1[0]);
    l.scale / 100.0 * 1150.0 + len(2) + len(3)
}

/// Integer division as the R5900 does it (toward zero; 0 when dividing by 0).
fn div(a: i32, b: i32) -> i32 {
    a.checked_div(b).unwrap_or(0)
}

/// Does attack segment `seg` (+0x33C: last frame's point x, y, z, this frame's x, y, z) touch the hurt sphere at `c`
/// of radius `r` (0x1C0FA0)? A box test, the segment cut to the sphere's height, then the nearest point in x / z.
fn hits(seg: [i32; 6], c: [i32; 3], r: i32) -> bool {
    let [x0, y0, z0, x1, y1, z1] = seg;
    let (dx, dy, dz) = (x1.wrapping_sub(x0), y1.wrapping_sub(y0), z1.wrapping_sub(z0));
    let far = |c: i32, d: i32, sum: i32| div(d, 2).abs() + r < c.wrapping_sub(div(sum, 2)).abs();
    if far(c[0], dx, x0.wrapping_add(x1)) || far(c[2], dz, z0.wrapping_add(z1)) || far(c[1], dy, y0.wrapping_add(y1)) {
        return false;
    }
    // the point at height y (12-bit fixed point, shifts rounding toward zero)
    let at = |y: i32| {
        let f = div(y.wrapping_sub(y0) << 12, dy);
        (x0.wrapping_add(div(f.wrapping_mul(dx), 4096)), z0.wrapping_add(div(f.wrapping_mul(dz), 4096)))
    };
    let (mut a, mut b) = ((x0, z0), (x1, z1));
    if y0 != y1 {
        let (top, bottom) = (c[1] + r, c[1] - r);
        if y1 < y0 {
            if top < y0 {
                a = at(top);
            }
            if y1 < bottom {
                b = at(bottom);
            }
        } else {
            if top < y1 {
                b = at(top);
            }
            if y0 < bottom {
                a = at(bottom);
            }
        }
    }
    let (ax, az) = (a.0.wrapping_sub(c[0]), a.1.wrapping_sub(c[2]));
    let (ux, uz) = (b.0.wrapping_sub(a.0), b.1.wrapping_sub(a.1));
    // The last projection multiplies the segment length by a dot
    // product. Even a two-metre sweep can overflow a 32-bit product.
    // Keep the game's integer division toward zero on both axes.
    let (ax, az, ux, uz, r) = (i64::from(ax), i64::from(az), i64::from(ux), i64::from(uz), i64::from(r));
    let t = -(ux * ax + uz * az);
    let len = ux * ux + uz * uz;
    let sq = |x: i64, z: i64| x * x + z * z;
    let d2 = if len == 0 || t < 0 {
        sq(ax, az)
    } else if len < t {
        sq(ax + ux, az + uz)
    } else {
        sq(ax + ux * t / len, az + uz * t / len)
    };
    d2 <= r * r
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;

    #[test]
    fn vertical_and_rear_targets_keep_the_head_stable_without_moving_hitboxes() {
        // A simple chain with the chest's X axis up and Y forward, plus a jaw and an arm.
        let mut l = MoveList::default();
        for p in [None, Some(0), Some(1), Some(2), Some(3), Some(1)] {
            l.skeleton.push((p, [0.0; 3], Default::default()));
        }
        let mut f = Fighter { health: HEALTH, mats: vec![UNIT; 7], ..Default::default() };
        f.mats[5][3][1] = 100.0;
        let original = f.drawn_mats(&l);
        f.track_head(Some([-1500.0, 0.0, 0.0]));
        let pose = f.facing_mats(&l);
        assert!(pose[4][0][0] < -0.9);
        assert_ne!(pose[5], original[5]);
        assert_eq!(pose[6], original[6]);
        f.track_head(None);
        for z in [1.0, -1.0, 0.0, 1.0] {
            f.track_head(Some([0.0, -1000.0, z]));
            assert!(f.facing_mats(&l)[4][0][2] > 0.9);
            assert_eq!(f.drawn_mats(&l), original);
        }
        f.health = 0;
        f.track_head(Some([-1500.0, 0.0, 0.0]));
        assert_eq!(f.facing_mats(&l), original);
    }

    #[test]
    fn camera_director_tracks_walls_impacts_and_separation() {
        let l = MoveList::default();
        let lists = [&l; 2];
        let mut f = Fight::default();
        f.cam.at = [0., 1000., 0.];
        f.cam.place = [0., 1000., 4000.];
        // Non-stance points use the hips rather than the stance root.
        f.p[0].mv = l.stance() + 1;
        f.p[1].mv = l.stance() + 1;
        f.p[0].hips = [-900., 1000., 0.];
        f.p[1].hips = [900., 1000., 0.];
        for k in 0..2 {
            for view in 10..=13 {
                let mut wall = f.clone();
                wall.p[k].view = view;
                let mut copy = wall.clone();
                for _ in 0..62 {
                    wall.events(lists);
                    copy.events(lists);
                    assert_eq!(wall.view(), copy.view());
                }
                let (e, t, v) = wall.view();
                assert!(wall.needs_camera_clearance());
                assert!((41.0..=44.0).contains(&v) && dist3(e, t) > 3999.);
                wall.p[k].view = 0;
                for _ in 0..61 {
                    wall.events(lists);
                }
                assert!(!wall.event_camera());
            }
        }
        for (view, duration) in [(4, 13), (5, 18), (6, 23), (7, 13), (8, 18), (9, 23)] {
            let mut hit = f.clone();
            hit.p[1].view = view;
            hit.events(lists);
            assert!(!hit.event_camera());
            hit.p[1].landed = true;
            hit.p[0].struck = true;
            hit.events(lists);
            for frame in 0..=duration {
                hit.events(lists);
                assert_eq!(hit.view().2, if (3..duration).contains(&frame) { 35. } else { FIGHT_FOV });
            }
            hit.p[1].view = 0;
            hit.events(lists);
            assert!(!hit.event_camera());
        }
        f.p[0].hips[0] = 650.;
        f.events(lists);
        assert!(matches!(f.event.as_ref().and_then(|e| e.director), Some(DirectorShot::Close { down: false })));
        f.p[0].hips[0] = -900.;
        for _ in 0..16 {
            f.events(lists);
        }
        assert!(!f.event_camera());
        f.p[1].hips[1] = 3100.;
        f.events(lists);
        assert!(matches!(f.event.as_ref().and_then(|e| e.director), Some(DirectorShot::Vertical)));
    }

    #[test]
    fn transitions_take_the_posed_body_or_wall_bearing() {
        let mut l = MoveList::default();
        l.moves.moves.push([0; 13]);
        for (class, expected) in [(0x1C0, [0xC000, 0xC000]), (0x200, [0xC000, 0]), (0x280, [0x2345, 0x2345])] {
            let mut f = Fighter { wall: 0x2345, ..Default::default() };
            f.look.bearing = -std::f32::consts::FRAC_PI_2;
            f.enter(&l, &l, 0, class, 1);
            assert_eq!([f.facing, f.yaw], expected);
        }
    }

    /// A fractional frame's turns are each track's slerp (ok_tekken4_converter ae2499a): halfway between a tilted axis
    /// turned 0 and 90 degrees is the same axis turned 45; a track the same both ends stays.
    #[test]
    fn turns_between_slerps_each_track() {
        let (mut a, mut b, mut half) = ([0i16; CHANNELS], [0i16; CHANNELS], [0i16; CHANNELS]);
        a[21..24].copy_from_slice(&[3000, -2000, 0]);
        b[21..24].copy_from_slice(&[3000, -2000, 16384]);
        half[21..24].copy_from_slice(&[3000, -2000, 8192]);
        for f in [&mut a, &mut b, &mut half] {
            f[24..27].copy_from_slice(&[-500, 7000, 12000]);
        }
        let (got, want) = (turns_between(&a, &b, 0.5), turns(&half));
        let off = got.iter().zip(&want).flat_map(|(g, w)| (0..9).map(move |i| (g[i / 3][i % 3] - w[i / 3][i % 3]).abs()));
        assert!(off.fold(0.0, f32::max) < 1e-5);
    }

    /// A wall along x = -1000 facing +x (ok_tekken4_converter's case): a hips' point crossing it goes back 1 mm outside
    /// its radius, a contact behind the body (bit 4: the wall's angle to a body turned to +x) while pushed into it; not
    /// heading into it, put back without one; already past its face, or moving along it outside, left alone.
    #[test]
    fn the_walls_hold_a_point_off() {
        let wall: Wall = ([[-1000.0, -500.0, -2000.0], [-1000.0, -500.0, 2000.0], [-1000.0, 3000.0, 2000.0], [-1000.0, 3000.0, -2000.0]], [1.0, 0.0, 0.0]);
        let walls = [wall, (wall.0.map(|c| [c[0], c[1], -c[2]]), wall.1)];
        let hips = [-800.0, 900.0, 0.0];
        let test = |p: [f32; 3], last: [f32; 3], heading: u16| walls.iter().find_map(|w| wall_point(std::slice::from_ref(w), &[], p, last, 150.0, hips, 0x4000, heading, &mut 0.0, &mut vec![]));
        let hit = test([-900.0, 900.0, 0.0], [-800.0, 900.0, 0.0], 0xC000).unwrap();
        // (a breakable object's quad: what moved the point, head-on; 0x1B8668 / 0x1B8924)
        let (mut head_on, mut touched) = (0.0, vec![]);
        wall_point(&walls, &[Some(3), Some(3)], [-900.0, 900.0, 0.0], [-800.0, 900.0, 0.0], 150.0, hips, 0x4000, 0xC000, &mut head_on, &mut touched);
        assert_eq!((head_on, touched), (1.0, vec![(3, 1.0)]));
        assert!((hit.point[0] + 849.0).abs() < 0.01 && hit.point[2].abs() < 0.01, "{:?}", hit.point);
        assert_eq!((hit.bits, hit.wall), (4, Some(0x4000)));
        assert!(test([-900.0, 900.0, 0.0], [-800.0, 900.0, 0.0], 0x4000).is_some_and(|h| h.bits == 0 && h.wall.is_none()));
        assert!(test([-900.0, 900.0, 0.0], [-880.0, 900.0, 0.0], 0xC000).is_none());
        assert!(test([-800.0, 900.0, 100.0], [-800.0, 900.0, 0.0], 0xC000).is_none());
    }

    #[test]
    fn the_pad_turns_with_the_facing() {
        let pad = crate::input::Pad { left: true, buttons: 1 | 8, ..Default::default() };
        assert_eq!(pad_bits(pad, true), BACK | 0x80 | 0x20);
        assert_eq!(pad_bits(pad, false), FORWARD | 0x80 | 0x20);
        // (square pressed with f held: button 1 new and held)
        let i = encode(0x2080, 0x2000);
        assert!(command(0x0001_0040, i) && command(0x0010_0040, i) && !command(0x0001_0010, i));
    }

    /// Heihachi's Left Right Combo and Jumping Powerbomb as PCSX2 named them (t4fx15 hei1 / hei43: +0xD88 and +0x2D4):
    /// the combo once the chain breaks after 1, 2; the throw at once.
    #[test]
    fn names_match_as_pcsx2s() {
        let mut numbers = vec![0u16; 2060];
        numbers[1901..1904].copy_from_slice(&[43009, 40245, 0]);
        numbers[1905..1907].copy_from_slice(&[40104, 0]);
        numbers[2057] = 40844;
        let n = Names { base: 43009, rows: vec![[-1, 0, 10], [0, 1, 0], [1, 1, 0]], pairs: vec![[2, 1901], [1, 2057]], groups: vec![[1905, 1]] };
        let said = |h: &[u16]| std::array::from_fn::<u16, 16, _>(|k| h.get(k).copied().unwrap_or(0));
        assert_eq!(n.matched(&numbers, &said(&[40244, 40245]), 1, 40244, 13), Vec::<usize>::new(), "not while 2 can go on");
        assert_eq!(n.matched(&numbers, &said(&[40244, 40245, 0]), 2, 40245, 13), [1], "the chain broke after 1, 2");
        assert_eq!(n.matched(&numbers, &said(&[40483, 40844]), 1, 40483, 13), [2], "the throw");
    }

    #[test]
    fn long_sweeps_reach_the_middle_from_both_sides() {
        for x in [-1000, 1000] {
            let strike = [x, 950, 0, -x, 950, 0];
            assert!(hits(strike, [0, 950, 0], 120));
            assert!(hits(strike, [0, 950, 120], 120));
            assert!(!hits(strike, [0, 950, 121], 120));
            assert!(!hits(strike, [0, 1100, 0], 120));
        }
    }

    #[test]
    fn a_guest_throw_carries_the_grip_away_from_the_wall() {
        let wall = ([[0., -500., -2000.], [0., -500., 2000.], [0., 3000., 2000.], [0., 3000., -2000.]], [1., 0., 0.]);
        let p = Fighter { walls: [wall, (wall.0.map(|c| [c[0], c[1], -c[2]]), wall.1)].into(), ..Default::default() };
        let start = [[900., 0., 0.], [400., 0., 0.]];
        let end = [[400., 0., 0.], [-100., 0., 0.]];
        assert_eq!(p.pair_correction(start, end), [251., 0.]);
        assert_eq!(p.pair_correction(start, start), [0.; 2]);
    }

    #[test]
    fn jumping_guard_and_contact_windows() {
        let mut l = MoveList::default();
        let mut movement = [0; 13];
        movement[1] = 19 << 11 | 2;
        movement[7] = 4 << 8 | 22 << 16;
        l.moves.moves.push(movement);
        let mut s = Fighter { level: 0x10F, ..Default::default() };
        let mut v = Fighter { c8: 2, ..Default::default() };
        for (frame, allow) in [(3, true), (4, false), (17, false), (18, true)] {
            v.frame = frame;
            assert_eq!(s.can_touch(&v, &l), allow);
        }
        v.counter = true;
        assert!(!s.can_touch(&v, &l));
        s.level = 0x412;
        v.c8 = 1;
        assert!(!s.can_touch(&v, &l));
        v.guard_win = 2;
        assert!(s.can_touch(&v, &l));
        v.hit_lock = 1;
        assert!(!s.can_touch(&v, &l));
    }

    #[test]
    fn a_sweep_hits_the_sphere_it_crosses() {
        // a sweep beside a sphere, above it, through it (0x1C0FA0)
        assert!(!hits([0, 1000, 500, 0, 1000, -500], [300, 1000, 0], 250));
        assert!(!hits([0, 1600, 500, 0, 1600, -500], [0, 1000, 0], 250));
        assert!(hits([0, 1600, 500, 0, 800, -500], [0, 1000, 0], 250));
        // the facing turns (x, z) as glam's turn about y
        let t = turn([0.0, 1000.0], 0x4000);
        assert!((t[0] - 1000.0).abs() < 0.01 && t[1].abs() < 0.01, "{t:?}");
    }

    /// Each point over its own floor less the lower one (PCSX2 Jungle, t4fx23: P1 on the bed at 3, P2 on the bank at
    /// 187, its point 184 higher); one floor for both, none raised.
    #[test]
    fn points_stand_on_their_floors() {
        let v = |x, y, z| crate::Vec3::new(x, y, z);
        let floor = |y: f32| {
            std::sync::Arc::new(crate::Floor {
                triangles: vec![[v(-5000.0, y, -5000.0), v(-5000.0, y, 5000.0), v(0.0, y, 0.0)], [v(0.0, 187.0, 0.0), v(5000.0, 187.0, 5000.0), v(5000.0, 187.0, -5000.0)]],
                ..Default::default()
            })
        };
        let l = MoveList::default();
        let at = |x: f32, fl: &std::sync::Arc<crate::Floor>| Fighter { hips: [x, 1000.0, 0.0], floor: Some(fl.clone()), ..Default::default() };
        let fl = floor(3.0);
        let [a, b] = Camera::points((&at(-2000.0, &fl), &l), (&at(2000.0, &fl), &l));
        assert_eq!((b[1] - a[1], a[1]), (184.0, Camera::point(&at(-2000.0, &fl), &l)[1]));
        let [a, b] = Camera::points((&at(2000.0, &fl), &l), (&at(3000.0, &fl), &l));
        assert_eq!(a[1], b[1]);
    }

    /// The round start's shots (0x21FE90 case 4): rand() picks one of three, shot 1 is shot 2 where the arena's word +6
    /// has the area's bit, the next goes on (PCSX2 t4eng31: ARCADE on Beach drew 1 then 2, SURVIVAL 0 twice).
    #[test]
    fn round_start_shots() {
        let mut f = Fight::default();
        let mut ev = CameraEvents::default();
        (ev.result.keys, ev.result.offsets, ev.result.ready_stages) = (vec![[[0; 3]; 10]; 9], vec![[0.0; 6]; 5], vec![5]);
        f.camera_events = std::sync::Arc::new(ev);
        let l = MoveList::default();
        let mut next = 0;
        let shot = |c: Option<ResultCamera>| c.map(|c| (c.id, c.count));
        assert_eq!(shot(ResultCamera::ready(Some(0x3000_0000), &mut next, &f, [&l, &l], 1, 0)), Some((1, 60)));
        assert_eq!(next, 2);
        assert_eq!(shot(ResultCamera::ready(Some(0x3000_0000), &mut next, &f, [&l, &l], 0, 0)), Some((2, 60)));
        assert_eq!(next, 0);
        assert_eq!(shot(ResultCamera::ready(None, &mut next, &f, [&l, &l], 0, 1)), Some((0, 60)));
        assert_eq!(shot(ResultCamera::ready(Some(0x7FFF_FFFF), &mut next, &f, [&l, &l], 0, 1)), None);
        assert_eq!(next, 1);
    }
}
