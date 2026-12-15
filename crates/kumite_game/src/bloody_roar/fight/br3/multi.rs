//! The 4-fighter fights (engine addition): 2 VS 2 (the table's slots 0 + 2 against 1 + 3) and FREE FOR ALL with 3
//! or 4 fighters, each fighter a human (a pad) or the computer. The game's program has four fighter slots (the
//! table at 0x1f54f8) and its fighters' code runs on any of them; what it only has for two is kept as the game's and
//! the engine's rules are added here:
//!
//! - the start (`multi_fight_start`): the game's fighters made as 0x12aedc makes them, a human's from its player
//!   record (0x136ad4: record k for slot k, its pad k), the computer's by 0x136b78;
//! - the fighters' contact stage (op 26.05, the game's 0x137020 handles one pair, the fighter and its opponent +0x24,
//!   once a frame): every fighter's ground and turn (0x1380fc, 0x1384e0) and attack spheres (0x13a5f4) once, the
//!   attacks between every two enemies (0x13bc1c's body), the bodies of every two fighters pushed apart (0x13c0c4),
//!   the stage's walls by pairs of fighters facing each other (0x13cde0) or alone; then each fighter's opponent the
//!   nearest live enemy (0x137534, and the fighter script's own copy of it, its VM's word 0xf);
//! - a human of slot 2 / 3 plays its own pad (the game's brain script gives any side but 0 pad 1);
//! - an effect asking for more copies of a model set than are free is not made (`ops_more::fx_collect`: the common
//!   sets are sized for two fighters' effects; the effect's script would address copies it did not get);
//! - the rounds (op 25's 0x12fd00 / 0x130944 / 0x130e30 / 0x130788): a fighter knocked out (flag 0x10, or its
//!   damage -1 after a ring out) is out until the round ends; the round ends when one team (2 VS 2) or one fighter
//!   (FREE FOR ALL) is left, or at the time out (the most health left wins). 2 VS 2 is decided on the game's own
//!   sides (0x200 / 0x400 in the round record: team 1 + 3 / team 2 + 4 won), the game counting the rounds on slots
//!   0 and 1 (+0x14, the rounds lost, copied to their team mates). FREE FOR ALL keeps each fighter's round wins in
//!   `MultiState::wins`; its round and match results are given to the game as the side of the winner's slot (0 / 2:
//!   side 0, 1 / 3: side 1), so the game's round end, win pose and match end run as for a two-fighter fight.
//!
//! State: in the RAM (the fighters' objects, the round record) and `Machine::multi`

use super::title::FightChoice;
use super::Machine;

/// The fighters' table (4 slots), the battle manager (its +0x270.. the same table), the players' records (0x58
/// bytes each), the rounds to win (h), the computer's strength word (h).
const FIGHTERS: u32 = 0x001f_54f8;
const BM: u32 = 0x001f_5288;
const PLAYERS: u32 = 0x001f_5394;
const ROUNDS: u32 = 0x001f_52c2;
const STRENGTH: u32 = 0x001f_52b4;

/// The round record's flags: a knock out of both (0x100), side 0 won (0x200), side 1 won (0x400), the time out
/// (0x800), a draw (0x80), a perfect (0x2000), the match won by side 0 (0x4000) / side 1 (0x8000).
const DOUBLE: u32 = 0x100;
const SIDE0_WON: u32 = 0x200;
const SIDE1_WON: u32 = 0x400;
const TIME_OUT: u32 = 0x800;

/// The kind of 4-fighter fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiMode {
    /// fighters 1 + 3 against 2 + 4 (the table's slots 0 + 2 against 1 + 3)
    Team2v2,
    /// everyone against everyone
    FreeForAll,
}

/// A 4-fighter fight to start: the mode, each slot's fighter (the game's character number 1..=14, costume) or
/// none, whether a pad plays it (slot k: pad k) or the computer, the stage's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiFight {
    pub mode: MultiMode,
    pub fighters: [Option<(u32, u8)>; 4],
    pub human: [bool; 4],
    pub stage: u32,
}

/// A 4-fighter fight's rules while it runs (`Machine::multi`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiState {
    pub mode: MultiMode,
    /// FREE FOR ALL: each slot's rounds won (2 VS 2 counts on the fighters' +0x14, the rounds lost, as the game)
    pub wins: [u16; 4],
    /// the round number (the round record's +0x18) whose fighters were placed (`multi_place`), None yet
    placed_round: Option<i32>,
    /// FREE FOR ALL: the slot that won the round being decided
    round_winner: Option<usize>,
    /// by slot: the frames its fighter keeps its opponent after a hit between the two (`multi_retarget`)
    engaged: [u16; 4],
    /// by slot: a pad plays it (the target switch's buttons are read for it)
    human: [bool; 4],
    /// by slot: the target its player chose with the switch (`multi_target_switch`), kept until it is out
    locked: [Option<u32>; 4],
    /// the fight's fighters by slot (character, costume), as started
    pub(super) fighters: [Option<(u32, u8)>; 4],
    /// the HUD of slots 2 and 3 (`multi_hud`): the game's gauge tasks copied (the game's, the copy) and the engine's
    /// task drawing the rest (0 none yet)
    pub(super) hud_gauges: Vec<(u32, u32)>,
    pub(super) hud_task: u32,
    /// 2 VS 2: the teams' rounds won (the round record's side flags when a round is counted), for the result
    pub(super) team_wins: [u16; 2],
}

/// The frames two fighters stay each other's opponents after a hit between them (a hit's reaction, a combo).
const ENGAGED_FRAMES: u16 = 90;

impl Machine {
    /// A 4-fighter fight started on the fight screen (as `fight_start`: the arcade's state when no player is in
    /// yet, the stage): the common script (0x12fc74), then each slot's fighter as 0x12aedc makes them: a human's
    /// from its player record (0x136ad4 with record k, its pad k; the record playing, +6 = 2), the computer's by
    /// 0x136b78 (strength the options' 0x1f52b4); records of slots without a human are not playing. Gives the
    /// first fighter's task (0 none made).
    pub fn multi_fight_start(&mut self, mf: MultiFight) -> u32 {
        let pick = |k: usize| mf.fighters[k].unwrap_or((1, 0));
        let choice = FightChoice { fighters: [pick(0), pick(1)], stage: mf.stage };
        self.fight_screen_enter(choice);
        let strength = self.ram.r16(STRENGTH) as u32;
        // the players: record k for slot k (its pad k), playing (+6 2) only when a human plays the slot
        let mut players = 0;
        for k in 0..4u32 {
            let r = PLAYERS + 0x58 * k;
            let human = mf.human[k as usize] && mf.fighters[k as usize].is_some();
            self.ram.w16(r + 4, k as u16);
            if human {
                self.ram.w16(r, self.ram.r16(r) | 1 | 2);
                self.ram.w16(r + 6, 2);
                self.ram.w16(r + 0x10, 1);
                self.ram.w16(r + 0xe, 0);
                self.ram.w16(r + 0x2c, strength as u16);
                players += 1;
            } else {
                self.ram.w16(r, self.ram.r16(r) & !6);
                self.ram.w16(r + 6, 0);
            }
        }
        self.ram.w16(0x001f_5298, players);
        // the table emptied first (a slot without a fighter must not keep an old one)
        for k in 0..4u32 {
            self.ram.w32(FIGHTERS + 4 * k, 0);
        }
        self.f_12fc74();
        let mut first = 0;
        for k in 0..4u32 {
            let Some((ch, costume)) = mf.fighters[k as usize] else { continue };
            let r = PLAYERS + 0x58 * k;
            let t = if self.ram.r16(r + 6) == 2 {
                self.ram.w16(r + 0xa, ch as u16);
                self.ram.w16(r + 0xc, costume as u16);
                let t = self.f_136ad4(r, 0);
                self.f_12e8b0(r);
                t
            } else {
                self.f_136b78(k, 0x10, ch, costume as u32, 0, strength, 0)
            };
            if first == 0 {
                first = t;
            }
        }
        self.screen_shown();
        self.multi = Some(MultiState {
            mode: mf.mode,
            wins: [0; 4],
            placed_round: None,
            round_winner: None,
            engaged: [0; 4],
            human: mf.human,
            locked: [None; 4],
            fighters: mf.fighters,
            hud_gauges: Vec::new(),
            hud_task: 0,
            team_wins: [0; 2],
        });
        first
    }

    /// Whether a 4-fighter fight's rules apply (one runs, on the fight screen).
    pub(super) fn multi_on(&self) -> bool {
        self.multi.is_some() && self.screen == super::title::Screen::Fight
    }

    /// FREE FOR ALL's round wins by slot (2 VS 2: the teams' rounds lost are the fighters' +0x14), None outside a
    /// 4-fighter fight.
    pub fn multi_round_wins(&self) -> Option<[u16; 4]> {
        self.multi.as_ref().map(|m| m.wins)
    }

    /// The fighter in slot `k` when it is active (flag 1), else 0.
    fn multi_fighter(&self, k: usize) -> u32 {
        let f = self.ram.r32(FIGHTERS + 4 * k as u32);
        if f != 0 && self.ram.r32(f) & 1 != 0 {
            f
        } else {
            0
        }
    }

    /// The active fighters with their slots.
    fn multi_fighters(&self) -> Vec<(usize, u32)> {
        (0..4).map(|k| (k, self.multi_fighter(k))).filter(|&(_, f)| f != 0).collect()
    }

    /// Whether a fighter is out of the round: knocked out (flag 0x10) or its damage -1 (a ring out, 0x1312ec).
    fn multi_out(&self, f: u32) -> bool {
        self.ram.r32(f) & 0x10 != 0 || self.ram.ri32(f + 0x244) < 0
    }

    /// Whether the fighters of slots `a` and `b` fight each other (2 VS 2: the slots' parity is the team).
    fn multi_enemies(&self, a: usize, b: usize) -> bool {
        match self.multi.as_ref().map(|m| m.mode) {
            Some(MultiMode::Team2v2) => a % 2 != b % 2,
            _ => a != b,
        }
    }

    /// The ground distance between two fighters (their positions +0x180).
    fn multi_distance(&self, a: u32, b: u32) -> f32 {
        let (p, q) = (self.ram.rv4(a + 0x180), self.ram.rv4(b + 0x180));
        ((p[0] - q[0]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    }

    /// Op 26.05 in a 4-fighter fight, for the fighter `f`: the contact of all the fighters (the game's stages run
    /// the fighters in step, so every one has moved when the first gets here) when `f` has not had it this frame
    /// (flag 0x400, as 0x137020 marks it; the motion stage clears it), then `f`'s place against the stage and its
    /// bounds (0x1376f8, 0x133570) as 0x137020 ends.
    pub(super) fn multi_contact(&mut self, f: u32) {
        if self.ram.r32(f) & 0x400 == 0 && self.ram.r32(f + 0x110) != 0 {
            self.multi_contact_all();
        }
        self.f_1376f8(f);
        self.f_133570(f);
    }

    /// The contact of every fighter not marked yet (0x137020's steps for all pairs): each one's ground and turn
    /// (0x1380fc, 0x1384e0) and attack spheres (0x13a5f4), the attacks between every two live enemies (0x13bc1c's
    /// body), the bodies of every two pushed apart (0x13c0c4), the stage's walls (0x13cde0 for two opponents of
    /// each other, alone otherwise); then the opponents chosen again.
    fn multi_contact_all(&mut self) {
        let fs: Vec<(usize, u32)> = self.multi_fighters().into_iter().filter(|&(_, f)| self.ram.r32(f) & 0x400 == 0 && self.ram.r32(f + 0x110) != 0).collect();
        for &(_, f) in &fs {
            self.ram.w32(f, self.ram.r32(f) | 0x400);
        }
        let targets: Vec<u32> = fs.iter().map(|&(_, f)| self.ram.r32(f + 0x24)).collect();
        for &(_, f) in &fs {
            self.f_1380fc(f);
        }
        for &(_, f) in &fs {
            if self.ram.r32(f + 0x24) != 0 {
                self.f_1384e0(f);
            }
        }
        for &(_, f) in &fs {
            self.f_13a5f4(f);
        }
        let mut targets = targets;
        for i in 0..fs.len() {
            for j in i + 1..fs.len() {
                let ((ka, a), (kb, b)) = (fs[i], fs[j]);
                if !self.multi_enemies(ka, kb) || self.multi_out(a) || self.multi_out(b) {
                    continue;
                }
                self.multi_pair_targets(a, b);
                let (sa, sb) = (self.ram.ri32(a + 0x144), self.ram.ri32(b + 0x144));
                self.attacks_between(a, b, false);
                // a hit (0x13aab4 marks the attack spent, +0x144 -1): the two engaged, each the other's opponent
                // (the victim's reaction runs code of its opponent's script, op 27.0f) for a while
                let hit_a = sa != -1 && self.ram.ri32(a + 0x144) == -1;
                let hit_b = sb != -1 && self.ram.ri32(b + 0x144) == -1;
                if hit_a || hit_b {
                    targets[i] = b;
                    targets[j] = a;
                    if let Some(m) = self.multi.as_mut() {
                        m.engaged[ka] = ENGAGED_FRAMES;
                        m.engaged[kb] = ENGAGED_FRAMES;
                    }
                }
            }
        }
        for i in 0..fs.len() {
            for j in i + 1..fs.len() {
                let (a, b) = (fs[i].1, fs[j].1);
                self.multi_pair_targets(a, b);
                self.multi_bodies(a, b, &fs);
            }
        }
        for (&(_, f), &t) in fs.iter().zip(&targets) {
            self.multi_set_target(f, t);
        }
        // the walls: two fighters opponents of each other together (0x13cde0 sums their pushes when one holds the
        // other), the others alone
        let mut done: Vec<u32> = Vec::new();
        for &(_, f) in &fs {
            if done.contains(&f) {
                continue;
            }
            let t = self.ram.r32(f + 0x24);
            if t != 0 && t != f && !done.contains(&t) && fs.iter().any(|&(_, g)| g == t) && self.ram.r32(t + 0x24) == f {
                self.f_13cde0(f);
                done.push(t);
            } else {
                self.stage_contact_alone(f);
            }
            done.push(f);
        }
        self.multi_retarget();
    }

    /// Op 26.01 in a 4-fighter fight, before the input stage: a human fighter's pad buttons (the pad +0xc, its
    /// held half +0xa) into its brain's buttons (+0x28's +0x14, what 0x139964 reads). The game's brain script
    /// copies pad 0 for side 0 and pad 1 for any other side; a human of slot 2 / 3 plays its own pad.
    pub(super) fn multi_pad(&mut self, f: u32) {
        let brain = self.ram.r32(f + 0x28);
        if brain == 0 || self.ram.ri16(f + 0xa) != 0 || self.ram.r32(f) & 2 != 0 || self.ram.ri16(f + 4) < 2 {
            return;
        }
        let pad = 0x001f_4c30u32.wrapping_add(((self.ram.ri16(f + 0xc) as i32) << 6) as u32);
        let held = if self.ram.ri16(pad) < 0 { 0 } else { self.ram.r16(pad + 0xa) };
        self.ram.w16(brain + 0x14, held);
    }

    /// The fighter `f`'s opponent made `t`: its +0x24 / +0x20 (0x137534) and its script's copy (the fighter
    /// script keeps the opponent it took at its start, 26.09 / 26.0b, in its VM's word 0xf, and reads the opponent's
    /// data through it, e.g. the reactions' table +0x214 for code it runs in the opponent's script, 27.0f).
    fn multi_set_target(&mut self, f: u32, t: u32) {
        self.f_137534(f, t);
        let task = self.ram.r32(f + 0x1c);
        let v = if task != 0 { self.ram.r32(task + 0x18) } else { 0 };
        if v != 0 && self.ram.r32(v + 0x38) == f {
            self.ram.w32(v + 0x3c, t);
        }
    }

    /// The fighters `a` and `b` made each other's opponent for a pair's step (0x137534).
    fn multi_pair_targets(&mut self, a: u32, b: u32) {
        self.f_137534(a, b);
        self.f_137534(b, a);
    }

    /// The bodies of `a` and `b` pushed apart (0x13c0c4 for `a`, its opponent `b`): while it runs only the two's
    /// body sets (+0x158) are of the body class 0x40 and neither has a side's class (0x200 / 0x400: 0x13bfd0 leaves
    /// out the bodies of its own side's), so the depth is the two's.
    fn multi_bodies(&mut self, a: u32, b: u32, fs: &[(usize, u32)]) {
        let saved: Vec<(u32, u32)> = fs.iter().map(|&(_, f)| self.ram.r32(f + 0x158)).filter(|&g| g != 0).map(|g| (g, self.ram.r32(g + 0x30))).collect();
        for &(_, f) in fs {
            let g = self.ram.r32(f + 0x158);
            if g == 0 {
                continue;
            }
            let c = self.ram.r32(g + 0x30);
            let c = if f == a || f == b { c & !0x600 } else { c & !0x40 };
            self.ram.w32(g + 0x30, c);
        }
        self.f_13c0c4(a);
        for (g, c) in saved {
            self.ram.w32(g + 0x30, c);
        }
    }

    /// Each live fighter's opponent (0x137534) the nearest live enemy: a new one only when the current one is not
    /// a live enemy, or when another is nearer by a quarter and the fighter is free (not attacking, +0x288; not
    /// holding or held, +0x128 0x40000000 / 0x100000; not guarding or hit, +0x128 0x30000 / 0x8000000); never
    /// while engaged (`ENGAGED_FRAMES` after a hit between it and its opponent: its reaction may run its
    /// opponent's code); a fighter out keeps its opponent (the program reads it).
    fn multi_retarget(&mut self) {
        self.multi_target_switch();
        let fs = self.multi_fighters();
        for &(k, f) in &fs {
            // a target its player chose: kept while it is in the round (the lock let go when it is out)
            let locked = self.multi.as_ref().and_then(|m| m.locked[k]);
            if let Some(t) = locked {
                if self.multi_out(t) || self.multi_out(f) {
                    if let Some(m) = self.multi.as_mut() {
                        m.locked[k] = None;
                    }
                } else {
                    if self.ram.r32(f + 0x24) != t {
                        self.multi_set_target(f, t);
                    }
                    continue;
                }
            }
            let engaged = self.multi.as_mut().map(|m| {
                let e = m.engaged[k];
                m.engaged[k] = e.saturating_sub(1);
                e > 0
            });
            if self.multi_out(f) || engaged == Some(true) {
                continue;
            }
            let cur = self.ram.r32(f + 0x24);
            let enemies: Vec<(u32, f32)> = fs.iter().filter(|&&(j, g)| self.multi_enemies(k, j) && !self.multi_out(g)).map(|&(_, g)| (g, self.multi_distance(f, g))).collect();
            let Some(&(best, d)) = enemies.iter().min_by(|x, y| x.1.total_cmp(&y.1)) else { continue };
            let current = enemies.iter().find(|&&(g, _)| g == cur).map(|&(_, d)| d);
            let busy = |m: &Self, g: u32| m.ram.r32(g + 0x128) & 0x4810_0000 != 0 || m.ram.r32(g + 0x128) & 0x3_0000 != 0;
            let switch = match current {
                None => true,
                Some(_) if best == cur => false,
                Some(dc) => d < dc * 0.75 && self.ram.r32(f + 0x288) == 0 && !busy(self, f) && !(cur != 0 && busy(self, cur) && self.ram.r32(cur + 0x24) == f),
            };
            if switch {
                self.multi_set_target(f, best);
            }
        }
    }

    /// The fighters placed for a round in a 4-fighter fight (as the game puts sides 0 / 1 at x -100 / 100): 2 VS 2
    /// the teams on either side, FREE FOR ALL around the centre, each turned toward its opponent (0x170454,
    /// 0x1702bc, the position read back into +0x180).
    fn multi_place(&mut self) {
        let fs = self.multi_fighters();
        let team = matches!(self.multi.as_ref().map(|m| m.mode), Some(MultiMode::Team2v2));
        let spots: [[f32; 2]; 4] = if team || fs.len() > 3 { [[-110.0, -70.0], [110.0, 70.0], [-110.0, 70.0], [110.0, -70.0]] } else { [[-110.0, -70.0], [110.0, -70.0], [0.0, 110.0], [0.0, -110.0]] };
        let sp = self.multi_frame_enter(0x10);
        for &(k, f) in &fs {
            let m = self.ram.r32(f + 0x110);
            if m == 0 {
                continue;
            }
            let [x, z] = spots[k];
            self.ram.wv4(sp, [x, 0.0, z, 1.0]);
            self.f_170454(m, sp);
            self.f_170540(m, f + 0x180);
        }
        for &(_, f) in &fs {
            let (m, t) = (self.ram.r32(f + 0x110), self.ram.r32(f + 0x24));
            if m == 0 || t == 0 || t == f {
                continue;
            }
            let (p, q) = (self.ram.rv4(f + 0x180), self.ram.rv4(t + 0x180));
            self.ram.wv4(sp, [q[0] - p[0], 0.0, q[2] - p[2], 0.0]);
            let a = self.f_137638(sp);
            self.f_1702bc(m, a);
            let h = self.f_1704f4(m);
            self.ram.w32(f + 0x194, h);
        }
        self.multi_frame_leave(sp, 0x10);
    }

    /// A 16-byte aligned buffer of `n` bytes on the stack buffers' stack (the word 0x1ffffff0, as `prog` uses it).
    fn multi_frame_enter(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    fn multi_frame_leave(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// Op 25 in a 4-fighter fight: the sub-ops the engine's rules replace (1: the round's step 0x12fd00; 2 / 4 / 5
    /// in FREE FOR ALL: the match's decision 0x130e30, a draw's count 0x130788, the round's winner 0x130944; in 2 VS
    /// 2 the game's own, its +0x14 then copied to the team mates), the result to store; None: the game's own.
    pub(super) fn multi_round_op(&mut self, sub: u8, rec: u32) -> Option<u32> {
        if !self.multi_on() {
            return None;
        }
        let ffa = matches!(self.multi.as_ref().map(|m| m.mode), Some(MultiMode::FreeForAll));
        match sub {
            1 => Some(self.multi_round_step(rec)),
            2 if ffa => Some(self.multi_match_ffa(rec)),
            4 if ffa => Some(0),
            5 if ffa => {
                self.multi_round_win_ffa(rec);
                Some(0)
            }
            4 | 5 => {
                let v = self.call_prog(if sub == 4 { 0x130788 } else { 0x130944 }, [rec, 0, 0, 0, 0, 0, 0, 0], [0.0; 8]);
                log::info!(
                    "br3 multi: op 25.{sub:x}: round flags {:#x}, rounds lost {} / {}",
                    self.ram.r32(rec),
                    self.ram.r16(self.ram.r32(FIGHTERS) + 0x14),
                    self.ram.r16(self.ram.r32(FIGHTERS + 4) + 0x14)
                );
                // the round's winning team counted (the result screen's)
                let flags = self.ram.r32(rec);
                if sub == 5
                    && let Some(m) = self.multi.as_mut()
                {
                    if flags & SIDE0_WON != 0 {
                        m.team_wins[0] += 1;
                    } else if flags & SIDE1_WON != 0 {
                        m.team_wins[1] += 1;
                    }
                }
                // the team mates' rounds lost as their side's (+0x14)
                for k in 2..4 {
                    let (f, side) = (self.ram.r32(FIGHTERS + 4 * k), self.ram.r32(FIGHTERS + 4 * (k - 2)));
                    if f != 0 && side != 0 {
                        self.ram.w16(f + 0x14, self.ram.r16(side + 0x14));
                    }
                }
                Some(v)
            }
            _ => None,
        }
    }

    /// 0x12fd00 for a 4-fighter fight: the round record's phase (+8): 3 / 4 the fight (`multi_round_fight`), 5 the
    /// round intro (the game's 0x12fee8; the fighters placed on its first frame of each round), 6 the time out's
    /// check. 5 when the round is decided, else -1.
    fn multi_round_step(&mut self, rec: u32) -> u32 {
        match self.ram.r32(rec + 8) {
            3 | 4 => self.multi_round_fight(rec, false),
            5 => {
                let round = self.ram.ri32(rec + 0x18);
                if self.multi.as_ref().is_some_and(|m| m.placed_round != Some(round)) {
                    self.multi_place();
                    if let Some(m) = self.multi.as_mut() {
                        m.placed_round = Some(round);
                    }
                }
                self.f_12fee8(rec);
                u32::MAX
            }
            6 => {
                self.multi_round_fight(rec, true);
                u32::MAX
            }
            _ => u32::MAX,
        }
    }

    /// The sides' state in a 4-fighter fight: per side (2 VS 2: the teams; FREE FOR ALL: each slot) whether a
    /// fighter of it is still in, and its health left (the sum of its fighters' (health - damage) / health).
    fn multi_sides(&self) -> Vec<(usize, bool, f32)> {
        let team = matches!(self.multi.as_ref().map(|m| m.mode), Some(MultiMode::Team2v2));
        let mut sides: Vec<(usize, bool, f32)> = Vec::new();
        for (k, f) in self.multi_fighters() {
            let side = if team { k % 2 } else { k };
            let out = self.multi_out(f);
            let max = self.ram.ri32(f + 0x254);
            let left = if out || max <= 0 { 0.0 } else { max.wrapping_sub(self.ram.ri32(f + 0x244)) as f32 / max as f32 };
            match sides.iter_mut().find(|s| s.0 == side) {
                Some(s) => {
                    s.1 |= !out;
                    s.2 += left;
                }
                None => sides.push((side, !out, left)),
            }
        }
        sides
    }

    /// The flag of the side that won (side 0: 0x200, side 1: 0x400; FREE FOR ALL: the side of the winner's slot,
    /// kept as the round's winner).
    fn multi_won(&mut self, side: usize) -> u32 {
        if let Some(m) = self.multi.as_mut()
            && m.mode == MultiMode::FreeForAll
        {
            m.round_winner = Some(side);
        }
        if side.is_multiple_of(2) {
            SIDE0_WON
        } else {
            SIDE1_WON
        }
    }

    /// Every active fighter not out stopped (flag 8), as 0x130404 stops the fighters when the round is decided.
    fn multi_stop_all(&mut self) {
        for (_, f) in self.multi_fighters() {
            if !self.multi_out(f) {
                self.ram.w32(f, self.ram.r32(f) | 8);
            }
        }
    }

    /// 0x130404 for a 4-fighter fight (the round record `rec`): the timer counted down (0x12fcd8) unless a fighter
    /// is in its beast form's group 3; `check` (phase 6): the overlay word 0x1f4268 from pad 1, everyone stopped
    /// when the time is out or a side is out; else the players' counters (+0x50 / +0x54 of the playing records,
    /// as the game), the hit-pause bits (+0x134 bit 0) cleared on all with 0x140af4(6), the time out decided by the
    /// health left (0x800 with the winner's side, 0x880 a draw), the knock out by the sides left (none: 0x100,
    /// one: its side). 5 when the round is decided, else -1.
    fn multi_round_fight(&mut self, rec: u32, check: bool) -> u32 {
        let fs = self.multi_fighters();
        if !fs.iter().any(|&(_, f)| self.multi_group3(f)) {
            self.f_12fcd8(rec);
        }
        let sides = self.multi_sides();
        let left = sides.iter().filter(|s| s.1).count();
        if check {
            let v = ((self.ram.r16(0x001f_4d3a) & 0xe8) == 0xe0) as u32;
            self.ram.w32(0x001f_4268, v);
            if self.ram.r32(rec + 0x10) == 0 || left <= 1 {
                self.multi_stop_all();
            }
            return 0;
        }
        let p = self.ram.r32(rec);
        let (f0, f1) = (self.ram.r32(BM + 0x270), self.ram.r32(BM + 0x274));
        let inc = |m: &mut Machine, a: u32| m.ram.w32(a, m.ram.r32(a).wrapping_add(1));
        if p & 0x20 != 0 && p & 0x40 == 0 && f0 != 0 && self.ram.r32(f0 + 0x18) != 0 {
            let r = self.ram.r32(f0 + 0x18);
            inc(self, r + 0x54);
            inc(self, r + 0x50);
        }
        if p & 0x40 != 0 && p & 0x20 == 0 && f1 != 0 && self.ram.r32(f1 + 0x18) != 0 {
            let r = self.ram.r32(f1 + 0x18);
            inc(self, r + 0x54);
            inc(self, r + 0x50);
        }
        if fs.iter().any(|&(_, f)| self.ram.r32(f + 0x134) & 1 != 0) {
            for &(_, f) in &fs {
                self.ram.w32(f + 0x134, self.ram.r32(f + 0x134) & !1);
            }
            self.f_140af4(6);
        }
        let mut res = u32::MAX;
        if self.ram.r32(rec + 0x10) == 0 {
            self.multi_stop_all();
            let best = sides.iter().map(|s| s.2).fold(f32::MIN, f32::max);
            let top: Vec<usize> = sides.iter().filter(|s| s.2 == best).map(|s| s.0).collect();
            let v = self.ram.r32(rec) | TIME_OUT;
            let v = if top.len() == 1 { v | self.multi_won(top[0]) } else { v | 0x80 };
            self.ram.w32(rec, v);
            res = 5;
            log::info!("br3 multi: round {} time out: {:#x} (sides in, health left: {sides:?})", self.ram.ri32(rec + 0x18), self.ram.r32(rec));
        }
        if left > 1 {
            return res;
        }
        self.multi_stop_all();
        let v = self.ram.r32(rec) & !(TIME_OUT | 0x80 | SIDE0_WON | SIDE1_WON);
        let v = match sides.iter().find(|s| s.1) {
            Some(s) => v | self.multi_won(s.0),
            None => v | DOUBLE,
        };
        self.ram.w32(rec, v);
        log::info!("br3 multi: round {} decided: {v:#x} (sides in, health left: {sides:?})", self.ram.ri32(rec + 0x18));
        5
    }

    /// Whether the fighter is in its beast form's group 3 (+0x12 / 16 == 3; the timer stops then).
    fn multi_group3(&self, f: u32) -> bool {
        (self.ram.ri16(f + 0x12) as i32) / 16 == 3
    }

    /// 0x130944 for FREE FOR ALL: the round's winner (`MultiState::round_winner`) counted (`wins`), a perfect
    /// (0x2000) when it took no damage; then the game's end-of-round call (0x13086c).
    fn multi_round_win_ffa(&mut self, rec: u32) {
        let w = self.multi.as_mut().and_then(|m| m.round_winner.take());
        if let Some(k) = w
            && self.ram.r32(rec) & (SIDE0_WON | SIDE1_WON) != 0
        {
            if let Some(m) = self.multi.as_mut() {
                m.wins[k] += 1;
            }
            let f = self.ram.r32(FIGHTERS + 4 * k as u32);
            if f != 0 && self.ram.r32(f + 0x244) == 0 {
                self.ram.w32(rec, self.ram.r32(rec) | 0x2000);
            }
        }
        log::info!("br3 multi: round won by slot {w:?}, wins {:?}", self.multi.as_ref().map(|m| m.wins));
        self.f_13086c(rec);
    }

    /// 0x130e30 for FREE FOR ALL: the match won by the first fighter with the rounds to win (0x1f52c2): the side
    /// of its slot as the game's (0x4000 side 0, 0x8000 side 1), the playing records of slots 0 / 1 given their
    /// match's win or loss as the game does (0x130c00 / 0x130d70), phase 9, 1; nobody yet: phase 8, 0.
    fn multi_match_ffa(&mut self, rec: u32) -> u32 {
        let wins = self.multi.as_ref().map(|m| m.wins).unwrap_or_default();
        let need = self.ram.ri16(ROUNDS).max(1) as u16;
        let Some(k) = (0..4).filter(|&k| wins[k] >= need).max_by_key(|&k| wins[k]) else {
            self.ram.w32(rec + 8, 8);
            return 0;
        };
        let (f0, f1) = (self.ram.r32(BM + 0x270), self.ram.r32(BM + 0x274));
        let cpu = (self.ram.r32(rec) & 0x40000 == 0) as u32;
        let (won, lost, bit, won_flag, lost_flag) = if k % 2 == 0 { (f0, f1, 0x4000, 0x20, 0x40) } else { (f1, f0, 0x8000, 0x40, 0x20) };
        let v = self.ram.r32(rec) | bit;
        self.ram.w32(rec, v);
        if v & won_flag != 0 && won != 0 && self.ram.r32(won + 0x18) != 0 {
            let r = self.ram.r32(won + 0x18);
            self.f_130c00(rec, r, won, lost, cpu);
        }
        if self.ram.r32(rec) & lost_flag != 0 && lost != 0 && self.ram.r32(lost + 0x18) != 0 {
            let r = self.ram.r32(lost + 0x18);
            self.f_130d70(rec, r, lost, cpu);
        }
        self.ram.w32(rec + 8, 9);
        log::info!("br3 multi: match won by slot {k} (wins {wins:?}), flags {:#x}", self.ram.r32(rec));
        1
    }

    /// The VS screen (0x1af68c's state 0) of a 4-fighter fight: every fighter's portrait (0x1afe78) and name
    /// (0x1aff88) at about half the size, four across (2 VS 2: the slots 0 and 2 on the left, 1 and 3 on the right;
    /// FREE FOR ALL: 0, 2 left, 3, 1 right), the right ones turned (flag 0x20) as the program turns side 1's. The
    /// program's own two task slots (+0x38.. +0x44) take the first two; the rest are kept to end with the screen.
    pub(crate) fn vs_portraits_multi(&mut self, task: u32) {
        let z = |m: &Self, a: u32| m.ram.rf32(a);
        let fs = self.multi_fighters();
        let n = fs.len();
        // the columns left to right and whether each is on the right side
        // (the VS emblem keeps the middle, 256..384: the inner columns clear it; three: two left, one right)
        let order: Vec<usize> = if n >= 4 { vec![0, 2, 3, 1] } else { vec![0, 2, 1] };
        let xs: Vec<f32> = if order.len() == 4 { vec![76.0, 196.0, 444.0, 564.0] } else { vec![76.0, 196.0, 512.0] };
        let mut slot_words = [0x38u32, 0x40, 0x3c, 0x44].into_iter();
        self.vs_extra_sprites.clear();
        for (col, &k) in order.iter().enumerate() {
            let f = self.multi_fighter(k);
            if f == 0 {
                continue;
            }
            let ch = self.ram.ri16(f + 0xe) as i32 as u32;
            let right = xs[col] > 320.0;
            self.menu2_block(xs[col], 200.0, z(self, 0x0020_c2d8), 0.55, 0.55);
            let p = self.f_1afe78(task, 3, ch);
            if right && p != 0 {
                self.ram.w32(p + 0x34, self.ram.r32(p + 0x34) | 0x20);
            }
            self.menu2_block(xs[col], 330.0, z(self, 0x0020_c2dc), 0.5, 0.5);
            let t = self.f_1aff88(task, 3, ch);
            for s in [p, t] {
                match slot_words.next() {
                    Some(w) => self.ram.w32(task + w, s),
                    None => self.vs_extra_sprites.push(s),
                }
            }
        }
    }

    /// The fight camera's two points in a 4-fighter fight (0x141e34, engine addition), into `fr` and `fr` + 0x10:
    /// along the line of the two live fighters farthest apart on the ground (their focus points, 0x141c74),
    /// centred on everyone and spread by everyone's extent along it and across it (the camera frames its two points
    /// and pulls back by their spacing, so depth counts too); the lowest focus height; the knocked-out kept in view
    /// only when fewer than two stand.
    /// False when not a 4-fighter fight (the program's own two fighters kept).
    pub(crate) fn multi_camera_points(&mut self, fr: u32) -> bool {
        if self.multi.is_none() {
            return false;
        }
        let all = self.multi_fighters();
        let live: Vec<u32> = all.iter().map(|&(_, f)| f).filter(|&f| !self.multi_out(f)).collect();
        let pool: Vec<u32> = if live.len() >= 2 { live } else { all.iter().map(|&(_, f)| f).collect() };
        if pool.len() < 2 {
            return false;
        }
        let sp = self.multi_frame_enter(0x10 * pool.len() as u32);
        let mut pts = Vec::with_capacity(pool.len());
        for (k, &f) in pool.iter().enumerate() {
            let at = sp + 0x10 * k as u32;
            self.f_141c74(f, at);
            pts.push(self.ram.rv4(at));
        }
        self.multi_frame_leave(sp, 0x10 * pool.len() as u32);
        let mut best = (0usize, 1usize, -1.0f32);
        for a in 0..pts.len() {
            for b in a + 1..pts.len() {
                let d = (pts[a][0] - pts[b][0]).powi(2) + (pts[a][2] - pts[b][2]).powi(2);
                if d > best.2 {
                    best = (a, b, d);
                }
            }
        }
        // the spread along that pair's line (u) and across it (v, the camera's depth): two points centred on
        // everyone, as far apart as the line's spread plus the depth's, so no one stands nearer the lens than the
        // camera allows for
        let (pa, pb) = (pts[best.0], pts[best.1]);
        let len = best.2.sqrt().max(1.0);
        let (ux, uz) = ((pb[0] - pa[0]) / len, (pb[2] - pa[2]) / len);
        let (vx, vz) = (-uz, ux);
        let proj = |p: &[f32; 4], ax: f32, az: f32| (p[0] - pa[0]) * ax + (p[2] - pa[2]) * az;
        let (mut u0, mut u1, mut v0, mut v1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &pts {
            let (u, v) = (proj(p, ux, uz), proj(p, vx, vz));
            (u0, u1, v0, v1) = (u0.min(u), u1.max(u), v0.min(v), v1.max(v));
        }
        let (um, vm) = ((u0 + u1) / 2.0, (v0 + v1) / 2.0);
        let half = (u1 - u0) / 2.0 + (v1 - v0) / 2.0;
        let y = pts.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        let at = |u: f32| [pa[0] + ux * u + vx * vm, y, pa[2] + uz * u + vz * vm, 1.0];
        self.ram.wv4(fr, at(um - half));
        self.ram.wv4(fr + 0x10, at(um + half));
        true
    }

    /// The players' target switch (engine addition): in a 4-fighter fight a human fighter's L2 (pressed) locks
    /// onto the next live enemy in slot order after its current target, R2 the previous one; the lock holds over
    /// the nearest-enemy choice (`multi_retarget`) until that enemy is out of the round. Its pad is its slot's
    /// (pad k for slot k). The game's default layout leaves L2 and R2 without an action.
    fn multi_target_switch(&mut self) {
        let fs = self.multi_fighters();
        for &(k, f) in &fs {
            let human = self.multi.as_ref().is_some_and(|m| m.human[k]);
            if !human || self.multi_out(f) {
                continue;
            }
            let pressed = self.ram.r16(super::ram_map::PADS + 0x40 * k as u32 + 0xc);
            let step: i32 = if pressed & super::menu::button::L2 != 0 {
                1
            } else if pressed & super::menu::button::R2 != 0 {
                -1
            } else {
                continue;
            };
            let enemies: Vec<(usize, u32)> = fs.iter().copied().filter(|&(j, g)| self.multi_enemies(k, j) && !self.multi_out(g)).collect();
            if enemies.is_empty() {
                continue;
            }
            let cur = self.ram.r32(f + 0x24);
            let n = enemies.len() as i32;
            let at = enemies.iter().position(|&(_, g)| g == cur).map_or(if step > 0 { -1 } else { 0 }, |i| i as i32);
            let (_, t) = enemies[(at + step).rem_euclid(n) as usize];
            self.multi_set_target(f, t);
            if let Some(m) = self.multi.as_mut() {
                m.locked[k] = Some(t);
                m.engaged[k] = 0;
            }
            log::debug!("br3: multi slot {k} targets {t:#x}");
        }
    }
}
