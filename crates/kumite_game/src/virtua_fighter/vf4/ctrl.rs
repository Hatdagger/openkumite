//! The command recognizer: a fighter's CTRL bytecode (`gameplay/ctrl_<costume>.bin.json`), run every frame over a
//! 64-frame pad history (interpreter 0x19b168, per-frame pipeline 0x198d80 in SLUS_203.23; docs/ctrl_vm.md; Evolution's handlers
//! `rctc_*`, dispatched by the table at 0x548820 of SLUS_206.16). Its
//! output is a motion request word (F+0x5c). Ported from vf4conv's gallery (ctrl_vm.js); list mode (cancel lists)
//! and some specialised state handlers still need coverage.

use serde_json::Value;
use std::collections::BTreeMap;

const RING: usize = 64;
// pad bits as the game samples them: G 1, P 2, K 4; directions side-relative: forward 0x10, back 0x20, down 0x40,
// up 0x80
const FWD: u32 = 0x10;
const BACK: u32 = 0x20;
const D594: u32 = 0x80;
const D596: u32 = 0x40;
/// hold-counter table 0x390c88 {counter index, acc mask, direction}
const HOLD: [[u32; 3]; 16] = [
    [0, 0, 0],
    [1, 8, 0],
    [2, 32, 0],
    [3, 128, 0],
    [4, 8192, 0],
    [5, 512, 0],
    [6, 2048, 0],
    [7, 32768, 0],
    [0, 2, 128],
    [0, 2, 64],
    [0, 2, 512],
    [0, 2, 256],
    [0, 2, 384],
    [0, 2, 640],
    [0, 2, 320],
    [0, 2, 576],
];

/// Motion-branch conditions from Evolution's executable (rct_select_mhsub).
/// Format-5 packs predate input.json; their fallback is the same SLUS-20616 table,
/// checked in the executable and live PCSX2 memory on 2026-12-05.
pub struct InputRules {
    conditions: Vec<[u32; 3]>,
    holds: Vec<[u32; 3]>,
}

impl Default for InputRules {
    fn default() -> Self {
        let mut conditions = vec![[0, 0, 0]];
        conditions.extend([7, 0x330, 2, 4, 1, 6, 3, 5, 7].into_iter().enumerate().map(|(i, value)| [value, if i == 1 { 0xf0 } else { 0xf }, 0]));
        for kind in [1, 2] {
            conditions.extend([2, 4, 1, 6, 3, 5, 7, 8].map(|value| [value, 0xf, kind]));
            conditions.extend([0x80, 0x40, 0x200, 0x100, 0x180, 0x280, 0x140, 0x240].map(|value| [value, 0x3c0, kind]));
            conditions.extend([0x800, 0x400, 0x900, 0x500, 0xa00, 0x600].map(|value| [value, 0xf00, kind]));
        }
        Self { conditions, holds: HOLD.to_vec() }
    }
}

impl InputRules {
    pub fn from_json(value: Value) -> anyhow::Result<Self> {
        anyhow::ensure!(value["format"] == "vf4evo_input", "unsupported VF4 input rules format");
        let conditions: Vec<[u16; 3]> = serde_json::from_value(value["conditions"].clone())?;
        let holds: Vec<[u16; 3]> = serde_json::from_value(value["holds"].clone())?;
        anyhow::ensure!(conditions.len() == 54 && conditions.iter().all(|r| r[2] <= 2), "invalid VF4 branch conditions");
        anyhow::ensure!(holds.len() == 16 && holds.iter().all(|r| r[0] <= 7), "invalid VF4 branch hold counters");
        Ok(Self { conditions: conditions.into_iter().map(|r| r.map(u32::from)).collect(), holds: holds.into_iter().map(|r| r.map(u32::from)).collect() })
    }
}

/// rc_read_switch keeps horizontal facing and each robot's mirrored
/// stance separately. Inputs here already normalize left/right toward the
/// opponent; up/down remain screen directions.
#[derive(Clone, Copy, Default, Debug)]
struct Directions {
    back: bool,
    side: bool,
    opponent_side: bool,
}

fn expand(m: u32, d: Directions) -> u32 {
    let (forward, back) = if d.back { (BACK, FWD) } else { (FWD, BACK) };
    let (side, other) = if d.side { (D596, D594) } else { (D594, D596) };
    let (opp_side, opp_other) = if d.opponent_side { (D596, D594) } else { (D594, D596) };
    (m & 0xff)
        | if m & 0x100 != 0 { forward } else { 0 }
        | if m & 0x200 != 0 { back } else { 0 }
        | if m & 0x400 != 0 { side } else { 0 }
        | if m & 0x800 != 0 { other } else { 0 }
        | if m & 0x1000 != 0 { opp_side } else { 0 }
        | if m & 0x2000 != 0 { opp_other } else { 0 }
}

fn bit_of(i: u32, d: Directions) -> u32 {
    if i < 14 {
        expand(1 << i, d)
    } else {
        0
    }
}

fn direction_bits(pad: u32, d: Directions) -> u32 {
    (8..14).fold(pad, |bits, i| bits | if pad & bit_of(i, d) != 0 { 1 << i } else { 0 })
}

#[derive(Clone, Copy, Default, Debug)]
struct Entry {
    directions: Directions,
    flags: u32,
    raw: u32,
    rel: u32,
    sticky: u32,
    newp: u32,
    cnt: [i32; 9],
    dir: u32,
    events: u32,
    any_dir: i32,
}

#[derive(Clone, Debug)]
struct Ins {
    op: i32,
    imm: [u32; 3],
    args: Vec<u32>,
}

/// The script (shared by both sides when they are the same character).
#[derive(Clone, Debug, Default)]
pub struct Script {
    code: BTreeMap<u32, Ins>,
    /// Normal, reversal, clinch, clinch-receiver and airborne entries.
    entries: Vec<[Option<u32>; 5]>,
    follows: Vec<Vec<u32>>,
    jump_land_frames: BTreeMap<u32, i32>,
}

impl Script {
    /// Direction-only prefix of a MOTHEAD command list. The original calls
    /// the same history matcher as CTRL (rct_select_mhsub, 0x1eec90).
    pub fn direction_pattern(words: &[[u32; 2]]) -> Option<(Self, usize)> {
        if words.first().is_none_or(|w| w[0] & 0xff != 13) {
            return None;
        }
        let count = words.iter().take_while(|w| matches!(w[0] & 0xff, 4..=9 | 13)).count();
        let mut script = Self::default();
        for (i, &[word, _]) in words[..count].iter().enumerate() {
            script.code.insert(i as u32 * 4, Ins { op: (word & 0xff) as i32, imm: [word >> 8 & 255, word >> 16 & 255, word >> 24], args: Vec::new() });
        }
        script.code.insert(count as u32 * 4, Ins { op: 2, imm: [0; 3], args: vec![1] });
        Some((script, count))
    }

    pub fn new(v: &Value) -> Self {
        let sections = v["sections"].as_array().into_iter().flatten();
        let arg = |a: &Value| a.as_u64().or_else(|| a["target"].as_u64()).or_else(|| a["id"].as_u64()).unwrap_or(0) as u32;
        let code = sections
            .clone()
            .flat_map(|sec| sec["code"].as_array().into_iter().flatten())
            .filter_map(|i| {
                let imm = [0, 1, 2].map(|k| i["imm"][k].as_u64().unwrap_or(0) as u32);
                Some((i["off"].as_u64()? as u32, Ins { op: i["op"].as_i64()? as i32, imm, args: i["args"].as_array().into_iter().flatten().map(arg).collect() }))
            })
            .collect();
        let follows = sections.clone().map(|sec| sec["follow_table"].as_array().into_iter().flatten().filter_map(|v| v.as_u64().map(|v| v as u32)).collect()).collect();
        let entries = sections.map(|sec| [0, 2, 4, 5, 1].map(|i| sec["entries"][i].as_u64().map(|e| e as u32))).collect();
        Self { code, entries, follows, jump_land_frames: BTreeMap::new() }
    }

    pub fn jump_motions(&mut self, moves: impl Iterator<Item = (u32, i32)>) {
        self.jump_land_frames.extend(moves);
    }
}

/// A stage ray from the fighter's hips, in metres and PS2 angle units.
#[derive(Clone, Copy, Debug)]
pub struct WallProbe {
    pub distance: f32,
    pub angle: i16,
}

impl Default for WallProbe {
    fn default() -> Self {
        Self { distance: 20.0, angle: 0 }
    }
}

/// What the scripts read of a fighter (its struct's fields) on this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    pub motion_id: u32,
    /// Most recent command-training move number (different from a motion id).
    pub move_number: u16,
    pub stance: bool,
    /// F+0x306 bit 4 is the current animation's mirror, distinct from
    /// bit 3 (the lead leg that will select the next animation).
    pub motion_mirror: bool,
    pub style: usize,
    pub drinks: u8,
    pub rotation_counter: i8,
    pub frame: i32,
    pub len: i32,
    pub stun: i32,
    pub crouch: bool,
    pub side: usize,
    /// Screen-facing bit F+0x18 & 0x20, independent of the player seat.
    pub facing_left: bool,
    /// Input is normalized toward the opponent by Fight. CTRL's 0x100/0x200
    /// instead follow the fighter's facing (rc_read_switch / rctc_level).
    pub input_reversed: bool,
    pub side_reversed: bool,
    pub opponent_side_reversed: bool,
    pub ko: bool,
    pub female: bool,
    pub char_id: u32,
    pub attacking: bool,
    pub active: bool,
    pub airborne: bool,
    /// act_rc_jump: preparing (0), airborne (1), or landing (2).
    pub jump_phase: Option<u8>,
    pub landing_frames: i32,
    /// rob_info_calc_nage_flag: reachable throw orientations and wall slots.
    pub throw_eligibility: u32,
    pub down: bool,
    pub ground_commands: bool,
    pub face_down: bool,
    pub back_turned: bool,
    pub opponent_down: bool,
    pub hit_start: i32,
    pub hit_end: i32,
    pub recovery_end: i32,
    pub dist: f32,
    /// Forward, right, backward, left relative to the logical facing.
    pub walls: [WallProbe; 4],
    pub throw_hit: bool,
    pub attack_result: u32,
    pub contact_age: u16,
    pub flags_a: u32,
    /// F+0x20 running/back-facing movement bits, from the current motion.
    pub movement_flags: u32,
    /// the opponent stands, walks, guards or attacks (op 48)
    pub upright: bool,
}

impl View {
    fn directions(&self) -> Directions {
        Directions { back: self.input_reversed, side: self.side_reversed, opponent_side: self.opponent_side_reversed }
    }

    pub fn field(&self, off: u32, c197: u32) -> u32 {
        match off {
            8 => self.motion_id,
            10 => self.frame as u32,
            0x12 => self.stun as u32,
            0x2e8 | 0x2f0 => self.len as u32,
            0x18 => (u32::from(self.crouch) * 0x10) | (u32::from(self.facing_left) * 0x20) | (u32::from(self.ko) * 0x400) | (u32::from(self.female) * 0x4000),
            0x20 => {
                u32::from(self.attacking && self.active)
                    | (u32::from(self.attacking && !self.active) * 4)
                    | (u32::from(self.airborne) * 0x40)
                    | (u32::from(self.down) * 0x400)
                    | (u32::from(self.ground_commands) * 0x800)
                    | (u32::from(self.face_down) * 0x80_0000)
                    | (u32::from(self.crouch) * 0x2000)
                    | self.movement_flags
            }
            0x10c => u32::from(self.throw_hit),
            0x114 => self.attack_result,
            0xf8 => u32::from(self.contact_age),
            0x24 => self.flags_a,
            0x197 => c197,
            0x17e => u32::from(self.drinks),
            0x17f => self.rotation_counter as u8 as u32,
            0x53c => self.style as u32,
            0x306 => (u32::from(self.stance) << 3) | (u32::from(self.motion_mirror) << 4),
            // Evolution rob_info_sub (SLUS-20616 0x20e278..0x20e298)
            // writes the back-facing flag to +0x1d0. Converted CTRL scripts
            // test this before VFX_TA_DTURN; +0x1ec is the earlier layout.
            0x1d0 | 0x1ec => u32::from(self.back_turned) | (u32::from(self.opponent_down) << 3),
            0x1d4 | 0x1d8 => self.throw_eligibility,
            // (Evolution's motion fields: F+0x2d4 hit_start, 0x2d6 hit_end, 0x2d8 recovery_end)
            0x2ea | 0x2d4 => self.hit_start as u32,
            0x2d6 => self.hit_end as u32,
            0x2d8 => self.recovery_end as u32,
            0x2ec => self.hit_end as u32,
            0x2ee => self.recovery_end as u32,
            _ => 0,
        }
    }
}

/// A single immutable pad sample used by a motion branch, including its
/// matching counters and direction. Replayed checks must never mix frames.
pub struct BranchInput(Entry, usize);

impl BranchInput {
    pub fn held(&self) -> u32 {
        self.0.raw
    }

    /// A branch condition on this sampled frame (Evolution table 0x548960).
    pub fn input(&self, idx: u8, rules: &InputRules) -> bool {
        let Some(&[value, mask, kind]) = rules.conditions.get(usize::from(idx)) else { return false };
        let e = self.0;
        match kind {
            0 => e.raw & value == 0,
            1 => e.newp & mask == value,
            2 => e.raw & mask == value,
            _ => false,
        }
    }

    /// The direction-only pad comparison used by a motion branch's op 4.
    pub fn branch_direction(&self, mask: u32) -> bool {
        self.0.raw & 0xf0 == expand(mask, self.0.directions)
    }

    /// rctc_last_bit: retain the last direction on either released axis.
    pub fn sticky_direction(&self, bit: u32) -> bool {
        self.0.sticky & bit_of(bit, self.0.directions) != 0
    }

    /// A release must retain the required counter and, for a direction, its last
    /// direction (rct_select_mhsub 0x1eeba0). Thresholds are inclusive.
    pub fn branch_hold(&self, idx: u8, threshold: u16, rules: &InputRules) -> bool {
        if idx == 0 {
            return true;
        }
        let Some(&[counter, mask, direction]) = rules.holds.get(usize::from(idx)) else { return false };
        let e = self.0;
        e.events & mask != 0 && e.cnt.get(counter as usize).is_some_and(|&n| n >= i32::from(threshold)) && (idx < 8 || e.dir == direction)
    }
}

/// One fighter's recognizer state (cloned with the fight: rollback-safe).
#[derive(Clone, Debug)]
pub struct Vm {
    ring: [Entry; RING],
    /// Current combined button trigger; history retains raw press samples.
    branch_buttons: u32,
    head: usize,
    /// Unprocessed samples, bounded by the original 12-frame lookback.
    pending: usize,
    /// Recovery inputs since the last accepted request. Branch matching may
    /// retain that request's press span, but must not execute it a second time.
    buffered: usize,
    /// Only replay buffered commands when a busy motion releases control.
    was_busy: bool,
    /// Historical input currently being interpreted; sampling always uses head.
    read_at: Option<usize>,
    follow: Option<u32>,
    /// RC+0x74 is installed only when the grab connects (RC+0x70).
    throw_follow: Option<u32>,
    resume_at: i32,
    /// Samples not yet consumed while a follow-up waits for its motion frame.
    follow_pending: usize,
    /// rctc_tec: event-gated continuation installed by the next motion.
    timed_next: Option<(u16, u16, u32)>,
    timed_armed: Option<(u16, u16, u32)>,
    /// Active flags, remaining frames and continuation. Bit 0x10 runs once
    /// after contact without waiting for another input (rct_main 0x1f4d08).
    timed_active: Option<(u16, u16, u32)>,
    prev_held: u32,
    /// Oldest sample still available after accepting Guard (RC+0xe).
    guard_floor: Option<usize>,
    stored: u32,
    stored_at: usize,
    span: usize,
    c197: u32,
    /// the throw a grab makes when it connects (F+0x1fc, `rctc_nage_set` 0x1ef970; `rcc_attack_hit_sub_nage`
    /// 0x1f9100 requests it)
    pub nage: u32,
    /// Signed rctc_nage_set slot. Other orientations use the fallback table.
    pub nage_slot: i8,
    /// the reversal a catch keeps (`rctc_kaeshi_set` 0x1efee0: F+0x324)
    pub kaeshi: u32,
    /// Evolution's ctrSetTmpWazaNum; consumed only when a motion actually starts.
    pub move_number: Option<u16>,
    /// Byte written by rctc_store to the grapple counter (F+0x17f).
    pub rotation_write: Option<i8>,
    /// rctc_jump_set: release before takeoff selects its rising attack;
    /// release in flight dispatches through the stance's airborne script.
    jump_pending: Option<(u32, u32)>,
    /// rctc_jump_save: continuation installed when the button is released
    /// before takeoff, not when the preparatory jump motion begins.
    jump_follow: Option<u32>,
}

impl Default for Vm {
    fn default() -> Self {
        Self {
            ring: [Entry::default(); RING],
            branch_buttons: 0,
            head: 0,
            pending: 0,
            buffered: 0,
            was_busy: false,
            read_at: None,
            follow: None,
            throw_follow: None,
            resume_at: 0,
            follow_pending: 0,
            timed_next: None,
            timed_armed: None,
            timed_active: None,
            prev_held: 0,
            guard_floor: None,
            stored: 0,
            stored_at: 0,
            span: 0,
            c197: 0,
            nage: 0,
            nage_slot: -1,
            kaeshi: 0,
            move_number: None,
            rotation_write: None,
            jump_pending: None,
            jump_follow: None,
        }
    }
}

fn s16(v: u32) -> i32 {
    v as u16 as i16 as i32
}

impl Vm {
    pub fn throw_started(&mut self) {
        if let Some(next) = self.throw_follow.take() {
            self.follow = Some(next);
            self.resume_at = 0;
            // A chained throw's next input may arrive during grab startup.
            // rct_sub_normal retains that cursor until act_rc_nage_main
            // installs RC+0x74; replay the still-buffered samples then.
            self.follow_pending = self.buffered;
            self.stored = 0;
        }
    }

    pub fn motion_started(&mut self) {
        // rctc_tec's unconditional continuation is already active when its
        // initiating motion starts. Keep that window; hit/guard/sabaki
        // continuations still wait for their event.
        let next = self.timed_next.take();
        self.timed_armed = next.filter(|v| v.0 != 0);
        // play_motion (0x200468) transfers the armed event but does not
        // clear an already activated window (RC+0x50/0x78). A hit-to-throw
        // can pass through a guard/stance motion while P+G is combined.
        if let Some((0, frames, pc)) = next {
            self.timed_active = Some((0, frames, pc));
        }
    }

    /// A motion branch can cancel the pending command continuation.
    pub fn cancel_follow(&mut self) {
        self.follow = None;
        self.resume_at = 0;
        self.follow_pending = 0;
    }

    /// rcc_attack_hit_sub (0x1f9d20): receiving an unresisted hit clears
    /// both the armed event and the already active special-input window.
    pub fn interrupt_timed(&mut self) {
        self.timed_next = None;
        self.timed_armed = None;
        self.timed_active = None;
    }

    /// rctc_save in a motion branch uses the current stance's follow table,
    /// unlike the direct bytecode offset used by an ordinary CTRL script.
    pub fn save_branch_follow(&mut self, script: &Script, style: usize, index: u32) {
        let table = script.follows.get(style).map(Vec::as_slice).unwrap_or_default();
        self.follow = table.get(index as usize).or_else(|| table.first()).copied().filter(|&pc| pc != 0);
    }

    /// A successful sabaki activates the continuation flagged 0x40 in
    /// rcc_sabaki_check (0x1f7160), for its authored input window.
    pub fn deflection_succeeded(&mut self) {
        self.activate_timed(0x40);
    }

    /// rcc_resist_check activates the defender's resistance continuation.
    pub fn resistance_succeeded(&mut self) {
        self.activate_timed(0x80);
    }

    /// rcc_check_guard_ta / rcc_check_guard_sya activate the attacker's
    /// guard continuation; rcc_attack_hit_sub activates hit/counter gates.
    pub fn attack_connected(&mut self, guarded: bool, counter: bool) {
        self.activate_timed(if guarded { 2 } else { 0x11 | if counter { 0x20 } else { 0 } });
    }

    fn activate_timed(&mut self, events: u16) {
        if let Some((flags, frames, pc)) = self.timed_armed.filter(|v| v.0 & events != 0) {
            self.timed_active = Some((flags, frames, pc));
            // rct_sub_normal (0x1f47d0..0x1f4938) retains the busy
            // motion's input cursor while no continuation can consume it.
            // Opening a hit/deflection window processes those samples;
            // Akira's 6P can precede successful deflection by ten frames.
            if self.follow.is_none() && self.resume_at == 0 {
                self.follow_pending = self.buffered;
                self.stored = 0;
            }
        }
    }

    fn newest(&self) -> usize {
        (self.head + RING - 1) % RING
    }

    /// Sampling (0x198eb0): the pad's held, pressed and released bits, the sticky direction, the hold counters.
    fn sample(&mut self, pad: u32, crouch: bool, directions: Directions) -> Entry {
        if self.guard_floor == Some(self.head) {
            self.guard_floor = None;
        }
        let prev = self.ring[self.newest()];
        let held = direction_bits(pad & 0xff, directions);
        let mut e = Entry { directions, raw: held, newp: held & !self.prev_held, rel: self.prev_held & !held, ..Entry::default() };
        let mut st = held;
        if held & 0x30 == 0 {
            st |= prev.sticky & 0x30;
        }
        if held & 0xc0 == 0 {
            st |= prev.sticky & 0xc0;
        }
        e.sticky = st;
        e.dir = held & 0x3c0;
        let (p, k, g) = (held & 2 != 0, held & 4 != 0, held & 1 != 0);
        // Evolution 0x1f57d0..0x1f5a6c: each subset counts independently.
        let combos = [false, p, k, g, p && k, p && g, k && g, p && k && g];
        e.any_dir = if held & 0x3c0 != 0 { prev.any_dir + 1 } else { 0 };
        e.cnt[0] = if held & 0x3c0 != 0 && held & 0x3c0 == prev.raw & 0x3c0 { prev.cnt[0] + 1 } else { i32::from(held & 0x3c0 != 0) };
        let mut ev = 0;
        if held & 0x3c0 != 0 {
            ev |= 1;
        } else if prev.raw & 0x3c0 != 0 {
            ev |= 2;
        }
        const EVB: [u32; 8] = [0, 4, 0x10, 0x40, 0x1000, 0x100, 0x400, 0x4000];
        for i in 1..8 {
            if combos[i] {
                e.cnt[i] = if prev.events & (EVB[i] << 1) != 0 { 1 } else { (prev.cnt[i] + 1) & 0xffff };
                ev |= EVB[i];
            } else if prev.cnt[i] > 0 && prev.events & EVB[i] != 0 {
                e.cnt[i] = prev.cnt[i];
                ev |= EVB[i] << 1;
            }
        }
        e.events = ev;
        // counters and direction keep their value on the release frame
        if ev & 2 != 0 {
            e.cnt[0] = prev.cnt[0];
            e.dir = prev.dir;
            e.any_dir = prev.any_dir;
        }
        e.flags = if crouch { 0x10 } else { 0 };
        self.prev_held = held;
        self.ring[self.head] = e;
        self.head = (self.head + 1) % RING;
        self.pending = (self.pending + 1).min(13);
        self.buffered = (self.buffered + 1).min(12);
        e
    }

    /// Current input first, then the unprocessed history oldest first. Only
    /// branch records with flag 2 may inspect those historical snapshots.
    pub fn branch_inputs(&self) -> impl Iterator<Item = (bool, BranchInput)> + '_ {
        let mut current = self.ring[self.newest()];
        current.newp = (current.newp & !0xf) | self.branch_buttons;
        std::iter::once((false, BranchInput(current, self.newest()))).chain((1..self.pending).rev().map(|age| {
            let at = (self.newest() + RING - age) % RING;
            (true, BranchInput(self.ring[at], at))
        }))
    }

    pub fn branch_pattern(&self, script: &Script, input: &BranchInput, me: &View) -> bool {
        // Matching a candidate must not consume the live command's buffers or
        // continuations. Only direction instructions and the success sentinel
        // can occur in a compiled prefix.
        let mut probe = self.clone();
        probe.read_at = Some(input.1);
        probe.span = input.1;
        probe.run(script, 0, 0, me, &View::default()) == Some(1)
    }

    pub fn consume_branch_history(&mut self) {
        self.pending = 0;
    }

    /// Free command processing consumes history; a new request retains its
    /// press-combining span as the starting cursor of the newly busy motion.
    pub fn finish_branch_frame(&mut self, free: bool, request: bool) {
        if free || request {
            self.buffered = 0;
        }
        if free {
            self.pending = if request { ((self.head + RING - self.span) % RING).min(13) } else { 0 };
        }
    }

    #[cfg(test)]
    fn input(&self, idx: u8, rules: &InputRules) -> bool {
        BranchInput(self.ring[self.newest()], self.newest()).input(idx, rules)
    }

    #[cfg(test)]
    fn branch_hold(&self, idx: u8, threshold: u16, rules: &InputRules) -> bool {
        BranchInput(self.ring[self.newest()], self.newest()).branch_hold(idx, threshold, rules)
    }

    /// One frame (0x1998b0 / 0x199a18): `pad` side-relative; `busy` in a motion only a follow-up may cancel,
    /// `locked` no command at all. The request word, if one.
    pub fn frame(&mut self, s: &Script, pad: u32, me: &View, opp: &View, busy: bool, locked: bool) -> Option<u32> {
        self.timed_active = self.timed_active.and_then(|(flags, left, pc)| left.checked_sub(1).map(|n| (flags, n, pc)));
        let e = self.sample(pad, me.crouch, me.directions());
        self.branch_buttons = e.newp & 0xf;
        let was_busy = std::mem::replace(&mut self.was_busy, busy || locked);
        // rct_sub_rise 0x1f37c0: class-9 grounded poses with F+0x20
        // bit 11 accept the character's special ground commands.
        if me.down && me.ground_commands {
            return self.commands(s, e, me, opp, true);
        }
        if locked && me.flags_a & 3 == 0 {
            (self.follow, self.resume_at, self.stored) = (None, 0, 0);
            self.follow_pending = 0;
            self.jump_pending = None;
            self.jump_follow = None;
            return None;
        }
        if let Some((_, _, pc)) = self.timed_active.filter(|v| v.0 & 0x10 != 0) {
            // rct_main 0x1f4d18..0x1f4d64 executes an automatic hit
            // continuation before ordinary follows, then consumes it even
            // if its conditions fail. Shun's third back punch needs no
            // fourth button to enter its drink-gated throw.
            let request = self.run(s, pc, 0, me, opp);
            self.timed_active = None;
            return request;
        }
        if me.flags_a & 3 != 0 {
            // rct_sub_tsukami/tsukamare use their current input and pending
            // wait, not rct_sub_normal's replay queue. Replaying the direction
            // which entered a push incorrectly starts another push.
            self.follow_pending = 0;
            return self.commands(s, e, me, opp, busy);
        }
        // rct_sub_normal / rct_select_action_precede retain the input cursor
        // across a wait. In PP2K the K arrives while the second P is still
        // waiting; consuming that sample before the wait ends loses the kick.
        if self.resume_at != 0 || self.follow_pending != 0 {
            // An active wait retains its cursor, unlike an ordinary busy
            // motion's twelve-frame recovery buffer (rct_sub_normal's flag
            // 4 path). Pai's stance follow-ups arrive more than twelve
            // frames before the first attack is allowed to start.
            self.follow_pending = (self.follow_pending + 1).min(RING - 1);
        }
        if self.resume_at == 0 && self.follow_pending != 0 {
            while self.follow_pending != 0 {
                self.follow_pending -= 1;
                let at = (self.newest() + RING - self.follow_pending) % RING;
                self.read_at = Some(at);
                let request = self.commands(s, self.ring[at], me, opp, busy);
                self.read_at = None;
                if request.is_some() || self.resume_at != 0 {
                    return request;
                }
            }
            return None;
        }
        if let Some(phase) = me.jump_phase {
            // rct_sub_jump (0x1f3a58) runs an installed continuation before
            // testing the jump phase or the ordinary command lock.
            if self.follow.is_some() {
                return self.commands(s, e, me, opp, true);
            }
            // rct_sub_jump (0x1f3a20) has its own dispatcher. Direction
            // releases must not run the standing evade/attack script.
            if phase == 0 {
                if let Some((request, buttons)) = self.jump_pending {
                    if e.raw & buttons != buttons {
                        self.jump_pending = None;
                        self.follow = self.jump_follow.take();
                        return Some(request);
                    }
                }
                return None;
            }
            if phase == 2 || busy {
                return None;
            }
            let mut buttons = e.newp & 0xf;
            if buttons == 0 {
                if let Some((_, held)) = self.jump_pending {
                    if e.rel & held != 0 {
                        buttons = held;
                        self.jump_pending = None;
                        self.jump_follow = None;
                    }
                }
            }
            return (buttons != 0).then(|| s.entries.get(me.style).and_then(|e| e[4])).flatten().and_then(|pc| self.run(s, pc, 0x4000_0000 | buttons, me, opp));
        }
        self.jump_pending = None;
        // Evolution rct_select_action_precede: when an ordinary busy motion
        // releases, replay its unprocessed command samples oldest first. The
        // 12-sample window includes the current sample. Branches separately
        // test current input and their 12-frame raw-input lookback.
        // An expired follow-up does not suppress recovery buffering:
        // commands() clears it when the motion becomes actionable.
        if !busy && was_busy && self.buffered > 1 && self.resume_at == 0 {
            self.stored = 0;
            for age in (0..self.buffered).rev() {
                let at = (self.newest() + RING - age) % RING;
                self.read_at = Some(at);
                let request = self.commands(s, self.ring[at], me, opp, false);
                self.read_at = None;
                if request.is_some() {
                    // rct_select_action_precede stops at the accepted
                    // sample. Later inputs belong to the newly armed
                    // continuation, even if they arrived before recovery.
                    // Dropping them loses Lei-Fei's buffered 6K,2K,P.
                    self.follow_pending = if self.follow.is_some() { age } else { 0 };
                    return request;
                }
            }
            return None;
        }
        self.commands(s, e, me, opp, busy)
    }

    fn commands(&mut self, s: &Script, e: Entry, me: &View, opp: &View, busy: bool) -> Option<u32> {
        // Do not consume/merge a new button while this instruction is waiting.
        // Those samples are replayed against the next follow-up script.
        if let (Some(at), true) = (self.follow, self.resume_at != 0) {
            // rctc_wait saves its own instruction, then retries the following
            // conditions each frame until rctc_wait_end clears it. This can
            // span an automatic motion change, as in Shun's 1P+K,P.
            if self.resume_at == 0x7fff {
                return self.run(s, at, 0, me, opp);
            }
            let fr = me.frame + 1;
            if fr < self.resume_at && fr < me.len {
                return None;
            }
            self.follow = None;
            self.resume_at = 0;
            return self.run(s, at, 0, me, opp);
        }
        let at = self.read_at.unwrap_or_else(|| self.newest());
        // press combining: a press is withheld one frame and merged with the next frame's presses
        let mut b = e.newp & 0xf;
        let mut one_frame_release = false;
        self.span = at;
        if self.stored != 0 {
            // rc_sw_withhold 0x1f51c4: releasing G on the second sample
            // distinguishes K+G,G-release from an ordinary combined press.
            // A one-frame G tap has the same special-input flag.
            one_frame_release = matches!((self.stored, e.raw & 0xf), (5, 4) | (1, 0));
            b |= self.stored;
            self.stored = 0;
            self.span = self.stored_at;
        } else if b != 0 && b != 7 && b != 0xf {
            self.stored = b;
            self.stored_at = at;
            b = 0;
        }
        // rct_select_mhsub reads the current combined trigger (0x730c98),
        // unlike raw historical samples. A direction may start a roll on
        // the first frame, then its button selects the attack on the next.
        if self.read_at.is_none() {
            self.branch_buttons = (b & !1) | if b & 6 != 0 { e.raw & 1 } else { e.newp & 1 };
        }
        if me.down {
            return (b != 0).then(|| s.entries.get(me.style).and_then(|e| e[0])).flatten().and_then(|pc| self.run(s, pc, 0x0200_0000 | b, me, opp));
        }
        if !busy && self.resume_at == 0 {
            self.follow = None;
        }
        let clinch = match me.flags_a & 3 {
            1 | 3 => Some(2),
            2 => Some(3),
            _ => None,
        };
        if busy && clinch.is_none() && self.follow.is_none() && self.timed_active.is_none() {
            return None;
        }
        let scr = if let Some(entry) = clinch { s.entries.get(me.style).and_then(|e| e[entry]) } else { self.follow.or_else(|| (!busy).then(|| s.entries.get(me.style).and_then(|e| e[0])).flatten()) };
        // G handling (0x19a458): G alone, and P / K pressed while holding G (throws)
        if b == 1 && !one_frame_release {
            let request = self.select(s, scr, 1, me, opp);
            if request.is_some() || self.resume_at != 0 {
                return request;
            }
            if !busy {
                // rct_guard_ctrl 0x1f40b0 consumes the Guard trigger's
                // span. A later direction release cannot search through
                // that press and reinterpret crouch-guard as an evade.
                self.guard_floor = Some(self.span);
            }
        }
        // rct_guard_ctrl 0x1f4008: a combined G+P/K trigger bypasses
        // the held-Guard dispatcher. Otherwise Vanessa's 1K+G becomes
        // her Guard-then-1K attack before the normal command is tested.
        if e.raw & 1 != 0 && b & 1 == 0 && b & 6 != 0 && !busy {
            let request = self.select(s, scr, (b & 6) | 0x100_0000, me, opp);
            if request.is_some() || self.resume_at != 0 {
                return request;
            }
        }
        // triggers on the newest frame: releases, button presses, direction change (0x19a0d8)
        if e.events & 0xa2aa != 0 {
            let request = self.select(s, scr, e.events | 0x800_0000, me, opp);
            if request.is_some() || self.resume_at != 0 {
                return request;
            }
        }
        if b != 0 {
            // A matched wait is already an accepted command. Dispatching
            // this sample's direction afterward can overwrite its saved
            // continuation (Kage's 41236P+K+G during a forward roll).
            let request = self.select(s, scr, b | if one_frame_release { 0x0400_0000 } else { 0 }, me, opp);
            if request.is_some() || self.resume_at != 0 {
                return request;
            }
        }
        // rct_select_action_button 0x1f4548 uses the held direction,
        // not the last direction retained for release-event matching.
        // Reusing that retained direction restarts Kage's run on release.
        if e.raw & 0x3c0 != 0 && (e.newp | e.rel) & 0xf0 != 0 {
            return scr.and_then(|pc| self.run(s, pc, 0, me, opp));
        }
        None
    }

    /// rct_select (0x1f31d0): try the timed route first, then the
    /// ordinary/follow route if it declined the input. An active empty
    /// window must not swallow buffered attacks after recovery (Lau 8P).
    fn select(&mut self, s: &Script, ordinary: Option<u32>, acc: u32, me: &View, opp: &View) -> Option<u32> {
        if let Some((_, _, pc)) = self.timed_active {
            let request = self.run(s, pc, acc, me, opp);
            if request.is_some() || self.resume_at != 0 || self.follow.is_some_and(|next| Some(next) != ordinary) {
                return request;
            }
        }
        ordinary.and_then(|pc| self.run(s, pc, acc, me, opp))
    }

    /// A caught attack's reversal (`rct_main` 0x1f4ac8): the request the stance's reversal script makes of the
    /// catch's bits (`rcc_kaeshi_check`'s F+0x280).
    pub fn reversal(&mut self, s: &Script, bits: u32, me: &View, opp: &View) -> Option<u32> {
        self.run(s, s.entries.get(me.style)?[1]?, bits, me, opp)
    }

    /// One run of the interpreter (0x19b168) from `pc` with the accumulator `acc`.
    fn run(&mut self, s: &Script, pc: u32, acc: u32, me: &View, opp: &View) -> Option<u32> {
        #[derive(Clone, Copy)]
        struct Snap {
            cur: usize,
            held: u32,
            press: u32,
            last: u32,
            tol: u32,
            tolcnt: i32,
            window: i32,
            flags: u32,
        }
        let newest = self.read_at.unwrap_or_else(|| self.newest());
        let e = self.ring[newest];
        let mut v = Snap { cur: newest, held: e.raw & 0xf0, press: e.newp & 0xf0, last: e.raw & 0xf0, tol: 0, tolcnt: 0, window: 0, flags: e.flags };
        let (mut pc, mut acc) = (pc, acc);
        let mut stack: Vec<(bool, u32, Snap)> = Vec::new();
        let mut req: Option<u32> = None;
        let span_len = (newest + RING - self.span) % RING;
        // 0: go on, 1/2: request made, 3/4: end, 5: request (class 0x12)
        for _ in 0..4000 {
            let ins = s.code.get(&pc)?;
            let (op, im) = (ins.op, ins.imm);
            let a = |i: usize| ins.args.get(i).copied().unwrap_or(0);
            let imm8 = im[0] as u8 as i8 as i32;
            let imm16 = (im[1] | (im[2] << 8)) & 0xffff;
            let mut r = 0;
            // the fail / step / accept moves of the matcher
            macro_rules! fail {
                () => {{
                    match stack.pop() {
                        Some((restore, alt, snap)) => {
                            pc = alt;
                            if restore {
                                v = snap;
                            }
                            0
                        }
                        None => 3,
                    }
                }};
            }
            macro_rules! step {
                () => {{
                    if v.window <= 0 || v.cur == usize::MAX || self.guard_floor == Some(v.cur) {
                        fail!()
                    } else {
                        v.window -= 1;
                        v.cur = (v.cur + RING - 1) % RING;
                        let h = self.ring[v.cur];
                        v.flags = h.flags;
                        v.held = h.raw & 0xf0;
                        let in_span = (newest + RING - v.cur) % RING <= span_len;
                        // a P / K press older than the trigger aborts
                        if !in_span && h.newp & 6 != 0 {
                            fail!()
                        } else {
                            v.press = h.newp & 0xf0;
                            0
                        }
                    }
                }};
            }
            macro_rules! accept {
                ($n:expr) => {{
                    v.last = v.held;
                    v.tol = 0;
                    v.tolcnt = 0;
                    pc += $n;
                    0
                }};
            }
            macro_rules! mismatch {
                () => {{
                    if v.held == v.last {
                        step!()
                    } else if v.tol == 0 {
                        fail!()
                    } else if v.tol == v.last {
                        if v.tolcnt < 1 || v.held & !v.tol != 0 {
                            fail!()
                        } else {
                            v.tolcnt -= 1;
                            v.tol = v.held;
                            v.last = v.held;
                            step!()
                        }
                    } else if v.held == 0 {
                        v.last = 0;
                        step!()
                    } else if v.held & !v.tol != 0 {
                        fail!()
                    } else {
                        v.tol = v.held;
                        v.last = v.held;
                        v.tolcnt -= 1;
                        step!()
                    }
                }};
            }
            let field = |who: &View, off: u32| {
                if off == 0x17f && who.side == me.side {
                    self.rotation_write.unwrap_or(who.rotation_counter) as u8 as u32
                } else {
                    who.field(off, self.c197)
                }
            };
            match op {
                0 => r = 3,
                1 => {
                    self.follow = Some(a(0));
                    self.resume_at = 0;
                    r = 3;
                }
                2 | 3 => {
                    req = Some(a(0));
                    self.resume_at = 0;
                    r = if op == 2 { 1 } else { 2 };
                }
                4 => r = if v.held == expand(imm16, me.directions()) { accept!(4) } else { mismatch!() },
                5 => {
                    v.tol = expand(imm16, me.directions());
                    v.tolcnt = imm8;
                    pc += 4;
                    if !(v.held == v.last || v.held & !v.tol == 0) {
                        r = fail!();
                    }
                }
                6 => r = if v.held & bit_of(im[0], me.directions()) != 0 { accept!(4) } else { mismatch!() },
                7 => r = if v.held & bit_of(im[0], me.directions()) == 0 { accept!(4) } else { mismatch!() },
                8 => {
                    let t = expand(imm16, me.directions());
                    r = if v.press == 0 {
                        step!()
                    } else if v.press == t && v.held == t {
                        accept!(4)
                    } else {
                        fail!()
                    }
                }
                9 => {
                    r = if v.press != 0 && v.press & bit_of(im[0], me.directions()) != 0 { accept!(4) } else { step!() };
                }
                10 | 11 => {
                    if stack.len() < 32 {
                        stack.push((op == 10, a(0), v));
                    }
                    pc += 8;
                }
                12 => {
                    self.follow = Some(a(0));
                    pc += 8;
                }
                13 => {
                    v.window = imm8;
                    pc += 4;
                }
                14 => {
                    self.follow = Some(pc);
                    self.resume_at = 0x7fff;
                    pc += 4;
                }
                15 | 71 | 64 => {
                    self.follow = None;
                    self.resume_at = 0;
                    pc += 4;
                }
                16 => {
                    let val = s16(field(me, a(0)).wrapping_add(imm16));
                    pc += 8;
                    if me.frame + 1 < val {
                        self.follow = Some(pc);
                        self.resume_at = val;
                        r = if req.is_some() { 1 } else { 4 };
                    } else if self.follow == Some(pc) {
                        self.follow = None;
                    }
                }
                17 => {
                    let val = s16(field(me, a(0)).wrapping_add(imm16));
                    pc += 8;
                    if val < me.frame + 1 {
                        r = fail!();
                    }
                }
                18 | 25 | 37 | 58 | 63 => {
                    // (37: a meter's bits the game has none of here; 58, 63: no effect on the request)
                    if op == 37 {
                        r = fail!();
                    } else {
                        if op == 18 {
                            self.timed_next = None;
                            self.timed_armed = None;
                            self.timed_active = None;
                        }
                        pc += 4;
                    }
                }
                19 => pc = a(0),
                20 => {
                    if acc == a(0) {
                        pc += 8;
                    } else {
                        r = fail!();
                    }
                }
                21 => pc = if acc == a(0) { a(1) } else { pc + 12 },
                22 => {
                    if acc < a(0) {
                        r = fail!();
                    } else {
                        pc += 8;
                    }
                }
                23 => {
                    if acc > a(0) {
                        r = fail!();
                    } else {
                        pc += 8;
                    }
                }
                24 => {
                    let st = self.ring[v.cur].sticky;
                    pc = if st & FWD != 0 {
                        a(0)
                    } else if st & BACK != 0 {
                        a(1)
                    } else {
                        a(2)
                    };
                }
                26 => {
                    let (flags, frames, target) = (a(0) as u16, (a(0) >> 16) as u16, a(1));
                    self.timed_next = Some((flags, frames, target));
                    if flags == 0 {
                        self.timed_active = Some((flags, frames, target));
                    }
                    pc += 12;
                }
                27..=30 => {
                    let who = if op >= 29 { opp } else { me };
                    let set = field(who, a(0)) & (1 << (im[0] & 31)) != 0;
                    if (op == 27 || op == 29) == set {
                        pc += 8;
                    } else {
                        r = fail!();
                    }
                }
                31 => {
                    acc = field(me, a(0));
                    pc += 8;
                }
                32 => {
                    if a(0) == 0x197 {
                        self.c197 = acc & 0xff;
                    } else if a(0) == 0x17f {
                        self.rotation_write = Some(acc as i8);
                    }
                    pc += 8;
                }
                33 => {
                    acc = field(opp, a(0));
                    pc += 8;
                }
                34 => pc += 8,
                35 => {
                    if me.dist > f32::from_bits(a(0)) {
                        r = fail!();
                    } else {
                        pc += 8;
                    }
                }
                36 => {
                    if me.dist < f32::from_bits(a(0)) {
                        r = fail!();
                    } else {
                        pc += 8;
                    }
                }
                // rctc_jump_attack (0x1f0990): enough flight remains to
                // reach this move's authored landing frame (setup type 2).
                38 => {
                    if me.airborne && s.jump_land_frames.get(&(a(0) & 0x7fff)).is_some_and(|&n| me.landing_frames >= n) {
                        req = Some(a(0));
                        r = 1;
                    } else {
                        r = fail!();
                    }
                }
                39 => {
                    if acc & (1 << (im[0] & 31)) != 0 {
                        pc += 4;
                    } else {
                        r = fail!();
                    }
                }
                40 => {
                    if acc & (1 << (im[0] & 31)) == 0 {
                        pc += 4;
                    } else {
                        r = fail!();
                    }
                }
                41 => pc = if acc & a(0) != 0 { a(1) } else { pc + 12 },
                42 => pc = if acc & a(0) != 0 { pc + 12 } else { a(1) },
                43 | 44 | 65 => {
                    let t = HOLD.get(im[0] as usize).copied().unwrap_or(HOLD[0]);
                    let h = self.ring[v.cur];
                    let c = h.cnt.get(t[0] as usize).copied().unwrap_or(0);
                    let n = imm16 as i32;
                    let ok = if op == 65 {
                        acc & t[1] != 0 && c > 0 && c <= n && if im[0] < 8 { im[0] != 3 || c >= 2 } else { c + n >= h.any_dir && h.dir == t[2] }
                    } else {
                        acc & t[1] != 0 && n <= c && (im[0] < 8 || h.dir == t[2])
                    };
                    if op == 43 {
                        if ok {
                            pc += 4;
                        } else {
                            r = fail!();
                        }
                    } else {
                        pc = if ok { a(0) } else { pc + 8 };
                    }
                }
                45 => {
                    req = Some(0x1200_0000u32.wrapping_add(a(0)));
                    r = 5;
                }
                46 => {
                    self.jump_pending = Some((a(0), acc & 0xf));
                    req = Some(a(0) & 0x0307_0000);
                    r = 1;
                }
                47 => {
                    self.jump_follow = Some(a(0));
                    pc += 8;
                }
                48 => {
                    if opp.upright {
                        pc += 4;
                    } else {
                        r = fail!();
                    }
                }
                // Evolution's rctc_kaeshi_set (VF4's 49 set F+0x330)
                49 => {
                    self.kaeshi = a(0);
                    r = 1;
                }
                50 => {
                    if self.ring[v.cur].cnt[0] < me.frame {
                        r = fail!();
                    } else {
                        pc += 4;
                    }
                }
                // rctc_drank_limit (0x1efda0), signed byte threshold.
                51 => {
                    if i32::from(me.drinks) >= imm8 {
                        pc += 4;
                    } else {
                        r = fail!();
                    }
                }
                52 => {
                    acc = a(0);
                    pc += 8;
                }
                53 => {
                    acc = acc.wrapping_add(a(0));
                    pc += 8;
                }
                // Evolution rctc_wall_check (0x1efbe0): self/opponent,
                // selected ray, inclusive distance and <=22.5° incidence.
                54..=57 => {
                    let probe = if op >= 56 { opp.walls } else { me.walls }[(im[0] & 3) as usize];
                    let threshold = f32::from_bits(a(0));
                    let distance_ok = if op & 1 == 0 { probe.distance <= threshold } else { probe.distance >= threshold };
                    pc += 8;
                    if !distance_ok || probe.angle > 0x1000 {
                        r = fail!();
                    }
                }
                // rctc_nage_set: the grab (+4) is requested, the throw (+8) kept for its hit (the direct throw when
                // F+0x1d4 has the slot's bit is skipped under 0x747f90 & 0x100, set in every saved state)
                59 => {
                    req = Some(a(0));
                    self.nage_slot = im[0] as u8 as i8;
                    self.nage = a(1);
                    self.throw_follow = (a(2) != 0).then_some(a(2));
                    self.resume_at = 0;
                    r = 1;
                }
                60 | 61 => {
                    if (op == 60) == me.female {
                        req = Some(a(0));
                        r = 1;
                    } else {
                        pc += 8;
                    }
                }
                62 => {
                    if me.char_id == im[0] {
                        req = Some(a(0));
                        r = 1;
                    } else {
                        pc += 8;
                    }
                }
                66 | 67 => {
                    r = if v.flags & (1 << (im[0] & 31)) != 0 {
                        pc += 4;
                        0
                    } else {
                        step!()
                    };
                }
                68 => pc = if me.motion_id as i32 == s16(imm16) { a(0) } else { pc + 8 },
                69 => {
                    if self.ring[v.cur].sticky & bit_of(im[0], me.directions()) != 0 {
                        pc += 4;
                    } else {
                        r = fail!();
                    }
                }
                70 => {
                    if v.held & BACK != 0 {
                        pc += 4;
                    } else {
                        r = fail!();
                    }
                }
                72 => {
                    self.jump_follow = None;
                    pc += 4;
                }
                // rctc_nage_change (0x1ef000) replaces the selected throw
                // during grab startup without requesting a new animation.
                73 => {
                    self.nage = a(0);
                    self.throw_follow = (a(1) != 0).then_some(a(1));
                    return None;
                }
                74 => {
                    self.cancel_follow();
                    pc += 4;
                }
                // Evolution's (SLUS_206.16 table 0x548820): rctc_wazanum 0x1eef80, _if 0x1eeed0, _lr 0x1eee30 note
                // the move's number (0x325520: the CPU's memory, the training lists) and go on
                75 => {
                    self.move_number = Some(imm16 as u16);
                    pc += 4;
                }
                76 => {
                    if me.move_number == a(0) as u16 {
                        self.move_number = Some(imm16 as u16);
                    }
                    pc += 8;
                }
                77 => {
                    self.move_number = Some(if me.stance { a(0) as u16 } else { imm16 as u16 });
                    pc += 8;
                }
                _ => return None,
            }
            match r {
                3 | 4 => return req,
                0 => {}
                _ => return req,
            }
        }
        None
    }
}

/// What a request word (F+0x5c) asks for (docs/move_input.md): high byte the class. Classes 1 stand / crouch and 4
/// guard are the engine's own handling (None); 2 movement (dashes, evades: basic table rows); 3 jump; 0x14 rolls;
/// 0, 5 (throw), 0x0e, 0x12 a global motion id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Basic(usize),
    Motion(u32),
}

pub fn resolve(word: u32) -> Option<Request> {
    let (cls, fl, n) = (word >> 24, (word >> 16) & 0xff, word & 0xffff);
    match cls {
        // set_motion_main 0x2003d0 strips bit 15 before looking up the
        // motion. Lau's 33P,P,P+K+G cancel uses 0x8c02 for motion 3074.
        0 => (n != 0).then_some(Request::Motion(n & 0x7fff)),
        2 => {
            let d = fl & 7;
            if fl & 0x20 != 0 {
                if fl & 8 != 0 {
                    return Some(Request::Basic(if d == 5 { 36 } else { 32 }));
                }
                return Some(Request::Basic(match d {
                    3 => 23,
                    4 => 24,
                    5 => 25,
                    _ => 22,
                }));
            }
            (fl & 0x10 != 0).then_some(Request::Basic(if d == 4 { 27 } else { 26 }))
        }
        3 => Some(if n != 0 { Request::Motion(n & 0x1fff) } else { Request::Basic(if fl & 4 != 0 { 40 } else { 39 }) }),
        0x14 => Some(if n != 0 {
            Request::Motion(n & 0x1fff)
        } else {
            Request::Basic(if fl & 1 != 0 {
                77
            } else if fl & 2 != 0 {
                78
            } else if fl & 4 != 0 {
                79
            } else {
                80
            })
        }),
        5 | 0x0e | 0x12 => Some(Request::Motion(n & 0x1fff)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrored_motion_predicate_does_not_read_the_next_stance() {
        // Jacky's reverse P,K tests F+0x306 bit 4. Timeline pp_mirror
        // can already have toggled the next stance (bit 3).
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":27,"imm":[4,3,0],"args":[0x306]},
            {"off":8,"op":2,"args":[277]}
        ]}]}));
        for stance in [false, true] {
            for motion_mirror in [false, true] {
                let me = View { stance, motion_mirror, ..Default::default() };
                assert_eq!(Vm::default().run(&script, 0, 0, &me, &View::default()), motion_mirror.then_some(277));
            }
        }
    }

    #[test]
    fn motion_branch_requires_a_double_tap_within_its_history_window() {
        // JAC_FAKEBSTEP_NEW: 14-frame lookback, diagonal tolerance,
        // release down, then the preceding down-forward input.
        let words = [[0x00000e0d, 0], [0x01400405, 0], [0x00000807, 0], [0x01400405, 0], [0x01400004, 0], [0x00000210, 0x2d6]];
        let (pattern, count) = Script::direction_pattern(&words).unwrap();
        assert_eq!(count, 5);
        for (pads, expected) in [
            (vec![0x50, 0x50, 0, 0x50], true),
            (vec![0, 0x50], false),
            (vec![0x50; 8], false),
            (vec![0x60, 0, 0x50], false),
            ([vec![0x50], vec![0; 15], vec![0x50]].concat(), false),
            (vec![0x50, 2, 0, 0x50], false),
        ] {
            let mut vm = Vm::default();
            for pad in pads {
                vm.sample(pad, false, Directions::default());
            }
            let (_, input) = vm.branch_inputs().next().unwrap();
            assert_eq!(vm.branch_pattern(&pattern, &input, &View::default()), expected);
        }
    }

    #[test]
    fn a_button_wait_survives_the_same_samples_direction_change() {
        // The follow script accepts P+K+G now, then waits for hit_end.
        // Its neutral/direction path would reinstall the entry point.
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":21,"args":[7,{"target":24}]},
            {"off":12,"op":1,"args":[{"target":0}]},
            {"off":24,"op":16,"args":[0x2d6]},
            {"off":32,"op":17,"args":[0x2d6]},
            {"off":40,"op":2,"args":[2635]}
        ]}]}));
        let mut vm = Vm { follow: Some(0), ..Default::default() };
        let mut me = View { frame: 13, hit_end: 28, len: 46, ..Default::default() };
        let opponent = View::default();
        assert_eq!(vm.frame(&script, 0x17, &me, &opponent, true, false), None);
        for frame in 14..27 {
            me.frame = frame;
            assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), None);
        }
        me.frame = 27;
        assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), Some(2635));
    }

    #[test]
    fn throw_condition_reads_live_eligibility() {
        // Lau's wall branch first requires a standing-front throw (bit 0).
        for offset in [0x1d4, 0x1d8] {
            let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
                {"off":0,"op":27,"imm":[0,0,0],"args":[offset]},
                {"off":8,"op":2,"args":[2820]}
            ]}]}));
            for eligible in [0, 1, 4, 0x100_0001] {
                let mut vm = Vm::default();
                let me = View { throw_eligibility: eligible, ..Default::default() };
                assert_eq!(vm.run(&script, 0, 0, &me, &View::default()), (eligible & 1 != 0).then_some(2820));
            }
        }
    }

    #[test]
    fn released_jump_installs_followup_and_preserves_its_wait() {
        // Lei-Fei's 8K,K saves a continuation before the release request.
        // Its second K waits for the first kick's hit-end frame.
        for reset in [false, true] {
            let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
                {"off":0,"op":47,"args":[{"target":32}]},
                {"off":8,"op":if reset {72} else {25}},
                {"off":12,"op":46,"args":[0x0300_0123u32]},
                {"off":32,"op":20,"args":[4]},
                {"off":40,"op":16,"args":[0x2d6]},
                {"off":48,"op":2,"args":[0x124]}
            ]}]}));
            let mut vm = Vm::default();
            let mut me = View { len: 60, hit_end: 20, ..Default::default() };
            let opponent = View::default();
            assert_eq!(vm.frame(&script, 4, &me, &opponent, false, false), None);
            assert_eq!(vm.frame(&script, 4, &me, &opponent, false, false), Some(0x0300_0000));
            vm.motion_started();
            me.jump_phase = Some(0);
            assert_eq!(vm.frame(&script, 4, &me, &opponent, true, false), None);
            assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), Some(0x0300_0123));
            vm.motion_started();
            me.jump_phase = Some(1);
            me.airborne = true;
            assert_eq!(vm.frame(&script, 4, &me, &opponent, true, false), None);
            assert_eq!(vm.frame(&script, 4, &me, &opponent, true, false), None);
            me.frame = 19;
            assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), (!reset).then_some(0x124));
        }
    }

    #[test]
    fn recovery_buffer_retains_inputs_after_the_accepted_request() {
        // A buffered kick starts at recovery, with a punch already queued
        // behind it. The new kick's continuation must see that later punch.
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":20,"args":[4]},
            {"off":8,"op":12,"args":[{"target":32}]},
            {"off":16,"op":2,"args":[100]},
            {"off":32,"op":20,"args":[2]},
            {"off":40,"op":15},
            {"off":44,"op":2,"args":[101]}
        ]}]}));
        let mut vm = Vm::default();
        let me = View { len: 60, ..Default::default() };
        let opponent = View::default();
        for pad in [4, 4, 0, 0, 2, 2, 0] {
            assert_eq!(vm.frame(&script, pad, &me, &opponent, true, false), None);
        }
        assert_eq!(vm.frame(&script, 0, &me, &opponent, false, false), Some(100));
        vm.motion_started();
        assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), Some(101));
        assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), None);
    }

    #[test]
    fn wall_conditions_use_the_selected_fighter_ray_and_incidence() {
        for op in 54..=57 {
            let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
                {"off":0,"op":op,"imm":[2,0,0],"args":[1.5f32.to_bits()]},
                {"off":8,"op":2,"args":[1234]}
            ]}]}));
            for (distance, angle) in [(1.49, 0), (1.5, 0x1000), (1.51, 0), (1.5, 0x1001)] {
                let mut me = View::default();
                let mut opp = View::default();
                let selected = if op >= 56 { &mut opp } else { &mut me };
                selected.walls[2] = WallProbe { distance, angle };
                let expected = angle <= 0x1000 && if op & 1 == 0 { distance <= 1.5 } else { distance >= 1.5 };
                assert_eq!(Vm::default().run(&script, 0, 0, &me, &opp), expected.then_some(1234), "op {op}, distance {distance}, angle {angle}");
            }
        }
    }

    #[test]
    fn grapple_counter_store_is_visible_to_later_instructions() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":31,"args":[383]},
            {"off":8,"op":53,"args":[1]},
            {"off":16,"op":32,"args":[383]},
            {"off":24,"op":31,"args":[383]},
            {"off":32,"op":21,"args":[3,{"target":48}]},
            {"off":44,"op":0},
            {"off":48,"op":2,"args":[6200]}
        ]}]}));
        let me = View { rotation_counter: 2, ..Default::default() };
        let opponent = View { side: 1, rotation_counter: 7, ..Default::default() };
        let mut vm = Vm::default();
        assert_eq!(vm.run(&script, 0, 0, &me, &opponent), Some(6200));
        assert_eq!(vm.rotation_write, Some(3));
        assert_eq!(opponent.field(0x17f, 0), 7);
    }

    #[test]
    fn releasing_crouch_guard_does_not_reuse_consumed_direction_history() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":41,"args":[0x8000000,{"target":16}]},
            {"off":12,"op":0},
            {"off":16,"op":65,"imm":[9,8,0],"args":[{"target":28}]},
            {"off":24,"op":0},
            {"off":28,"op":13,"imm":[8,0,0]},
            {"off":32,"op":4,"imm":[0,64,0]},
            {"off":36,"op":4},
            {"off":40,"op":2,"args":[123]}
        ]}]}));
        for guard in [false, true] {
            let mut vm = Vm::default();
            let me = View::default();
            let opponent = View::default();
            vm.frame(&script, 0, &me, &opponent, false, false);
            for _ in 0..7 {
                assert_eq!(vm.frame(&script, 0x40 | u32::from(guard), &me, &opponent, false, false), None);
            }
            assert_eq!(vm.frame(&script, 0, &me, &opponent, false, false), (!guard).then_some(123));
            // Once that accepted Guard is older than the ring, it must
            // not block a fresh short tap which legitimately evades.
            for _ in 0..RING {
                vm.frame(&script, 0, &me, &opponent, false, false);
            }
            vm.frame(&script, 0x40, &me, &opponent, false, false);
            assert_eq!(vm.frame(&script, 0, &me, &opponent, false, false), Some(123));
        }
    }

    #[test]
    fn one_frame_guard_release_is_distinct_from_a_held_combination() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":21,"args":[0x04000005,{"target":40}]},
            {"off":12,"op":21,"args":[0x04000001,{"target":48}]},
            {"off":24,"op":0},
            {"off":40,"op":2,"args":[100]},
            {"off":48,"op":2,"args":[101]}
        ]}]}));
        let me = View::default();
        let opponent = View::default();
        for (first, second, expected) in [(5, 4, Some(100)), (5, 5, None), (5, 0, None), (5, 6, None), (1, 0, Some(101)), (1, 1, None), (3, 2, None)] {
            let mut vm = Vm::default();
            assert_eq!(vm.frame(&script, first, &me, &opponent, false, false), None);
            assert_eq!(vm.frame(&script, second, &me, &opponent, false, false), expected, "{first} -> {second}");
        }
    }

    #[test]
    fn throw_followup_replays_input_entered_before_the_grab_connected() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":59,"args":[0x0e000111,0x05000222,{"target":16}]},
            {"off":16,"op":20,"args":[3]},
            {"off":24,"op":2,"args":[0x05000333]}
        ]}]}));
        let mut vm = Vm::default();
        let me = View { len: 60, ..Default::default() };
        let opponent = View::default();
        assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(0x0e000111));
        vm.finish_branch_frame(true, true);
        vm.motion_started();
        for pad in [0, 0, 3, 3, 0] {
            assert_eq!(vm.frame(&script, pad, &me, &opponent, true, false), None);
            vm.finish_branch_frame(false, false);
        }
        vm.throw_started();
        vm.motion_started();
        assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), Some(0x05000333));
    }

    #[test]
    fn throw_selection_changes_during_startup_and_defers_its_followup() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":12,"args":[{"target":24}]},
            {"off":8,"op":59,"args":[0x0e000111,0x05000222,{"target":60}]},
            {"off":24,"op":20,"args":[0]},
            {"off":32,"op":4,"imm":[0,0,1]},
            {"off":36,"op":73,"args":[0x05000333,{"target":60}]},
            {"off":60,"op":20,"args":[2]},
            {"off":68,"op":2,"args":[444]}
        ]}]}));
        let me = View { len: 60, ..Default::default() };
        let opponent = View::default();
        let mut vm = Vm::default();
        assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(0x0e000111));
        vm.finish_branch_frame(true, true);
        vm.motion_started();
        assert_eq!(vm.nage, 0x05000222);
        assert_eq!(vm.frame(&script, 0x10, &me, &opponent, true, false), None);
        assert_eq!(vm.nage, 0x05000333, "direction must replace the future throw without interrupting the grab");
        vm.throw_started();
        vm.motion_started();
        assert_eq!(vm.frame(&script, 2, &me, &opponent, true, false), None);
        assert_eq!(vm.frame(&script, 2, &me, &opponent, true, false), Some(444));
    }

    #[test]
    fn hit_continuation_survives_posture_changes_but_not_expiry_or_a_received_hit() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":20,"args":[7]},
            {"off":8,"op":26,"args":[(12 << 16) | 1,{"target":28}]},
            {"off":20,"op":2,"args":[100]},
            {"off":28,"op":20,"args":[7]},
            {"off":36,"op":18},
            {"off":40,"op":2,"args":[101]}
        ]}]}));
        for (delay, interrupted, expected) in [(5, false, 101), (13, false, 100), (5, true, 100)] {
            let mut vm = Vm::default();
            let me = View { len: 80, ..Default::default() };
            let opponent = View::default();
            assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(100));
            vm.finish_branch_frame(true, true);
            vm.motion_started();
            vm.attack_connected(false, false);
            for _ in 0..delay {
                vm.frame(&script, 0, &me, &opponent, true, false);
            }
            vm.motion_started(); // guard/stance transition before the input
            if interrupted {
                vm.interrupt_timed();
            }
            assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(expected), "delay={delay}, interrupted={interrupted}");
        }
    }

    #[test]
    fn timed_continuations_distinguish_hit_guard_and_counter() {
        for flags in [1, 2, 3, 0x20, 0x40] {
            for event in [None, Some((true, false)), Some((false, false)), Some((false, true))] {
                let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
                    {"off":0,"op":26,"args":[(15 << 16) | flags,{"target":20}]},
                    {"off":12,"op":2,"args":[100]},
                    {"off":20,"op":20,"args":[7]},
                    {"off":28,"op":18},
                    {"off":32,"op":2,"args":[101]}
                ]}]}));
                let mut vm = Vm::default();
                let me = View { len: 48, ..Default::default() };
                assert_eq!(vm.frame(&script, 7, &me, &View::default(), false, false), Some(100));
                vm.motion_started();
                vm.frame(&script, 0, &me, &View::default(), true, false);
                if let Some((guarded, counter)) = event {
                    vm.attack_connected(guarded, counter);
                }
                let succeeds = match event {
                    Some((true, _)) => flags & 2 != 0,
                    Some((false, counter)) => flags & 0x11 != 0 || counter && flags & 0x20 != 0,
                    None => false,
                };
                assert_eq!(vm.frame(&script, 7, &me, &View::default(), true, false), succeeds.then_some(101), "flags={flags:x}, event={event:?}");
            }
        }
    }

    #[test]
    fn declining_timed_window_allows_a_buffered_attack_after_recovery() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":21,"args":[7,{"target":28}]},
            {"off":12,"op":20,"args":[2]},
            {"off":20,"op":2,"args":[101]},
            {"off":28,"op":26,"args":[60 << 16,{"target":48}]},
            {"off":40,"op":2,"args":[100]},
            {"off":48,"op":0}
        ]}]}));
        let mut vm = Vm::default();
        let me = View { len: 80, ..Default::default() };
        let opponent = View::default();
        assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(100));
        vm.finish_branch_frame(true, true);
        vm.motion_started();
        for pad in [0, 2, 2, 0, 0] {
            assert_eq!(vm.frame(&script, pad, &me, &opponent, true, false), None, "ordinary attacks must stay locked during recovery");
            vm.finish_branch_frame(false, false);
        }
        assert_eq!(vm.frame(&script, 0, &me, &opponent, false, false), Some(101));
    }

    #[test]
    fn automatic_hit_continuation_needs_no_input_and_is_consumed_once() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":26,"args":[(1 << 16) | 0x10,{"target":20}]},
            {"off":12,"op":2,"args":[100]},
            {"off":20,"op":2,"args":[101]}
        ]}]}));
        for (guarded, interrupted) in [(false, false), (true, false), (false, true)] {
            let mut vm = Vm::default();
            let me = View { len: 80, ..Default::default() };
            let opponent = View::default();
            assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(100));
            vm.finish_branch_frame(true, true);
            vm.motion_started();
            vm.attack_connected(guarded, false);
            if interrupted {
                vm.interrupt_timed();
            }
            assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), (!guarded && !interrupted).then_some(101));
            assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), None, "the automatic continuation must run only once");
        }
    }

    #[test]
    fn failed_automatic_hit_condition_is_not_retried_with_later_input() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":26,"args":[(15 << 16) | 0x10,{"target":20}]},
            {"off":12,"op":2,"args":[100]},
            {"off":20,"op":51,"imm":[10,0,0]},
            {"off":24,"op":2,"args":[101]}
        ]}]}));
        let mut vm = Vm::default();
        let mut me = View { drinks: 9, len: 80, ..Default::default() };
        let opponent = View::default();
        assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(100));
        vm.finish_branch_frame(true, true);
        vm.motion_started();
        vm.attack_connected(false, false);
        assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), None);
        me.drinks = 10;
        assert_eq!(vm.frame(&script, 7, &me, &opponent, true, false), None);
    }

    #[test]
    fn unconditional_followup_survives_the_motion_that_arms_it() {
        // Kage's Juumonji run arms a 40-frame continuation before issuing
        // its motion request (rctc_tec, 0x1f11c0).
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":26,"args":[40 << 16,{"target":20}]},
            {"off":12,"op":2,"args":[100]},
            {"off":20,"op":20,"args":[4]},
            {"off":28,"op":18},
            {"off":32,"op":2,"args":[101]}
        ]}]}));
        for delay in [0, 45] {
            let mut vm = Vm::default();
            let me = View { len: 80, ..Default::default() };
            let opponent = View::default();
            assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(100));
            vm.motion_started();
            for _ in 0..=delay {
                vm.frame(&script, 0, &me, &opponent, true, false);
            }
            assert_eq!(vm.frame(&script, 4, &me, &opponent, true, false), None);
            assert_eq!(vm.frame(&script, 4, &me, &opponent, true, false), (delay == 0).then_some(101));
            vm.motion_started();
            vm.frame(&script, 0, &me, &opponent, true, false);
            vm.frame(&script, 4, &me, &opponent, true, false);
            assert_eq!(vm.frame(&script, 4, &me, &opponent, true, false), None);
        }
    }

    #[test]
    fn deflection_replays_recent_input_but_not_expired_or_consumed_input() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":26,"args":[983104,{"target":20}]},
            {"off":12,"op":2,"args":[100]},
            {"off":20,"op":20,"args":[2]},
            {"off":28,"op":18},
            {"off":32,"op":2,"args":[101]}
        ]}]}));
        for (age, consumed, expected) in [(2, false, Some(101)), (10, false, Some(101)), (14, false, None), (2, true, None)] {
            let mut vm = Vm::default();
            let me = View { len: 80, ..Default::default() };
            let opponent = View::default();
            assert_eq!(vm.frame(&script, 7, &me, &opponent, false, false), Some(100));
            vm.finish_branch_frame(true, true);
            vm.motion_started();
            vm.frame(&script, 0, &me, &opponent, true, false);
            vm.frame(&script, 2, &me, &opponent, true, false);
            for _ in 0..age {
                vm.frame(&script, 0, &me, &opponent, true, false);
            }
            if consumed {
                vm.finish_branch_frame(false, true);
            }
            vm.deflection_succeeded();
            assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), expected, "age={age}, consumed={consumed}");
            assert_eq!(vm.frame(&script, 0, &me, &opponent, true, false), None);
        }
    }

    #[test]
    fn deflection_followup_requires_success_and_expires() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":26,"args":[983104,{"target":20}]},
            {"off":12,"op":2,"args":[5961]},
            {"off":20,"op":20,"args":[7]},
            {"off":28,"op":18},
            {"off":32,"op":2,"args":[6074]}
        ]}]}));
        for (caught, delay, expected) in [(false, 0, None), (true, 0, Some(6074)), (true, 16, None)] {
            let mut vm = Vm::default();
            let me = View { len: 48, ..Default::default() };
            assert_eq!(vm.frame(&script, 7, &me, &View::default(), false, false), Some(5961));
            vm.finish_branch_frame(true, true);
            vm.motion_started();
            vm.frame(&script, 0, &me, &View::default(), true, false);
            if caught {
                vm.deflection_succeeded();
            }
            for _ in 0..delay {
                vm.frame(&script, 0, &me, &View::default(), true, false);
            }
            assert_eq!(vm.frame(&script, 7, &me, &View::default(), true, false), expected, "caught={caught}, delay={delay}");
            assert_eq!(vm.frame(&script, 7, &me, &View::default(), true, false), None, "follow-up must be consumed");
        }
    }

    #[test]
    fn combined_guard_attack_is_distinct_from_attacking_while_guard_is_held() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":21,"args":[5,{"target":28}]},
            {"off":12,"op":21,"args":[16777220,{"target":36}]},
            {"off":24,"op":0},
            {"off":28,"op":2,"args":[100]},
            {"off":36,"op":2,"args":[200]}
        ]}]}));
        for (pads, expected) in [(&[5, 5][..], 100), (&[1, 5][..], 100), (&[1, 1, 1, 5, 5][..], 200)] {
            let mut vm = Vm::default();
            let requests: Vec<_> = pads.iter().filter_map(|&p| vm.frame(&script, p, &View::default(), &View::default(), false, false)).collect();
            assert_eq!(requests, [expected], "pads {pads:?}");
        }
    }

    #[test]
    fn special_stance_selects_its_command_and_reversal_scripts() {
        let script = Script::new(&serde_json::json!({"sections":[
            {"entries":[0,null,4],"code":[{"off":0,"op":2,"args":[100]},{"off":4,"op":2,"args":[101]}]},
            {"entries":[8,null,12],"code":[{"off":8,"op":2,"args":[200]},{"off":12,"op":2,"args":[201]}]}
        ]}));
        for (style, command, reversal) in [(0, Some(100), Some(101)), (1, Some(200), Some(201)), (2, None, None)] {
            let me = View { style, ..Default::default() };
            let mut vm = Vm::default();
            assert_eq!(vm.frame(&script, 7, &me, &View::default(), false, false), command);
            assert_eq!(vm.reversal(&script, 1, &me, &View::default()), reversal);
        }
    }

    #[test]
    fn evolution_tags_are_conditional_and_stance_dependent() {
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":75,"imm":[0,32,0]},
            {"off":4,"op":76,"imm":[0,33,0],"args":[70]},
            {"off":12,"op":2,"args":[1234]}
        ]}]}));
        for (previous, expected) in [(69, 32), (70, 33)] {
            let mut vm = Vm::default();
            let me = View { move_number: previous, ..Default::default() };
            assert_eq!(vm.run(&script, 0, 0, &me, &View::default()), Some(1234));
            assert_eq!(vm.move_number, Some(expected));
        }
        let script = Script::new(&serde_json::json!({"sections":[{"entries":[0],"code":[
            {"off":0,"op":77,"imm":[0,34,0],"args":[35]},
            {"off":8,"op":2,"args":[1234]}
        ]}]}));
        for (stance, expected) in [(false, 34), (true, 35)] {
            let mut vm = Vm::default();
            vm.run(&script, 0, 0, &View { stance, ..Default::default() }, &View::default());
            assert_eq!(vm.move_number, Some(expected));
        }
    }

    #[test]
    fn branch_directions_distinguish_press_hold_and_diagonals() {
        let rules = InputRules::default();
        let mut vm = Vm::default();
        // Evolution 0x548960: 25/47 = down-back press/hold; 19/41 = down only.
        vm.sample(BACK | D596 | 1, false, Directions::default());
        assert!(vm.input(25, &rules) && vm.input(47, &rules));
        assert!(!vm.input(19, &rules) && !vm.input(41, &rules));
        vm.sample(BACK | D596 | 1, false, Directions::default());
        assert!(!vm.input(25, &rules) && vm.input(47, &rules));
        vm.sample(0, false, Directions::default());
        assert!(!vm.input(47, &rules));
        // Aoi's Tenchi branch 26/27 uses the other direction encoding.
        vm.sample(D596 | 7, false, Directions::default());
        assert!(vm.input(26, &rules) && !vm.input(27, &rules));
        vm.sample(D594 | 7, false, Directions::default());
        assert!(vm.input(27, &rules) && !vm.input(26, &rules));
        assert!(!vm.input(255, &rules));
    }

    #[test]
    fn back_turned_inputs_keep_raw_and_facing_relative_directions_distinct() {
        let rules = InputRules::default();
        let mut vm = Vm::default();
        // Physical away is now the character's forward. Branch conditions
        // use sampled relative bits; command instructions expand against the
        // current facing, including when they search older physical samples.
        vm.sample(BACK | D596, false, Directions { back: true, ..Default::default() });
        let input = BranchInput(vm.ring[vm.newest()], vm.newest());
        assert!(input.input(24, &rules)); // forward-down press
        assert!(!input.input(25, &rules)); // backward-down press
        assert!(input.branch_direction(0x140));
        assert!(!input.branch_direction(0x240));
        assert_eq!(bit_of(8, Directions { back: true, ..Default::default() }), BACK);
        assert_eq!(bit_of(5, Directions { back: true, ..Default::default() }), BACK); // literal direction stays literal
        vm.sample(BACK | D596, false, Directions { back: true, ..Default::default() });
        vm.sample(BACK | D596, false, Directions { back: true, ..Default::default() });
        vm.sample(0, false, Directions { back: true, ..Default::default() });
        assert!(vm.branch_hold(14, 3, &rules));
        assert!(!vm.branch_hold(15, 3, &rules));
        // Screen-facing is not the seat number used for own/opponent fields.
        assert_eq!(View { side: 1, ..Default::default() }.field(0x18, 0) & 0x20, 0);
        assert_eq!(View { facing_left: true, ..Default::default() }.field(0x18, 0) & 0x20, 0x20);
    }

    #[test]
    fn stance_directions_distinguish_each_fighters_lead_leg() {
        // rc_read_switch 0x1f52d0: opponent-relative side aliases are saved
        // before applying the player's own mirrored stance. Brad begins in
        // the mirrored stance, so the two mappings need not agree.
        let d = Directions { side: true, ..Default::default() };
        assert_eq!(expand(0x400, d), D596);
        assert_eq!(expand(0x800, d), D594);
        assert_eq!(expand(0x1000, d), D594);
        assert_eq!(expand(0x2000, d), D596);
        let d = Directions { back: true, side: true, opponent_side: false };
        assert_eq!(expand(0x500, d), BACK | D596);
        assert_eq!(direction_bits(BACK | D596, d) & 0x3f00, 0x2500);
    }

    #[test]
    fn branch_release_requires_the_right_counter_and_threshold() {
        let rules = InputRules::default();
        let mut vm = Vm::default();
        for _ in 0..4 {
            vm.sample(7, false, Directions::default());
            assert!(!vm.branch_hold(7, 4, &rules));
        }
        vm.sample(0, false, Directions::default());
        assert!(vm.branch_hold(7, 4, &rules));
        assert!(!vm.branch_hold(7, 5, &rules));
        assert!(vm.branch_hold(1, 4, &rules));
        vm.sample(0, false, Directions::default());
        assert!(!vm.branch_hold(7, 0, &rules));
        for _ in 0..3 {
            vm.sample(FWD | D596, false, Directions::default());
        }
        vm.sample(0, false, Directions::default());
        assert!(vm.branch_hold(14, 3, &rules));
        assert!(!vm.branch_hold(15, 3, &rules));
        assert!(!vm.branch_hold(14, 4, &rules));
    }

    #[test]
    fn button_hold_timeline_matches_pcsx2() {
        // PCSX2 2.8.2 / SLUS-20616, 2026-12-05. C=0x732500:
        // held +0x26, counters +0x30..0x3e, events +0x42.
        // Hold GPK five frames, release three, hold two, release one,
        // hold two, release three. A one-frame gap must reset the charge.
        let rows = [
            (7, 1, 0x5554),
            (7, 2, 0x5554),
            (7, 3, 0x5554),
            (7, 4, 0x5554),
            (7, 5, 0x5554),
            (0, 5, 0xaaa8),
            (0, 0, 0),
            (0, 0, 0),
            (7, 1, 0x5554),
            (7, 2, 0x5554),
            (0, 2, 0xaaa8),
            (7, 1, 0x5554),
            (7, 2, 0x5554),
            (0, 2, 0xaaa8),
            (0, 0, 0),
            (0, 0, 0),
        ];
        let mut vm = Vm::default();
        for (pad, count, events) in rows {
            let e = vm.sample(pad, false, Directions::default());
            assert_eq!(e.cnt, [0, count, count, count, count, count, count, count, 0]);
            assert_eq!(e.events, events);
        }
    }

    #[test]
    fn broken_input_tables_are_rejected() {
        let r = InputRules::default();
        let mut v = serde_json::json!({"format": "vf4evo_input", "conditions": r.conditions, "holds": r.holds});
        assert!(InputRules::from_json(v.clone()).is_ok());
        v["conditions"][12][2] = serde_json::json!(3);
        assert!(InputRules::from_json(v).is_err());
        assert!(InputRules::from_json(serde_json::json!({"format": "vf4evo_input", "conditions": [], "holds": []})).is_err());
    }
}
