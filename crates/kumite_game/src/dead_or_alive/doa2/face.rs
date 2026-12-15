//! The voice task 0x2381A0 (SLUS_200.71; 0x235D18's, after the stage task): per player the voice requested
//! (0x23B090) taken (0x23B1F0), and in state 0 without one the idle voice (kind 7) every 60..239 frames.
//! The voice taken starts its faces: channel 0's keys (the brows and eyes) and channel 2's (the mouth), played each
//! frame into weights per expression slot (`Morph`; the renderer adds the costume's targets by them, 0x236880).
//! The hands (channels 5 and 6: the costume's poses, each a run of targets eased through by +8; 7 and 8 the same for
//! their normals): asked by the scripts (0x23B738), taken by 0x23B850, played by 0x239A60 / 0x239C58.
//! The chest (channel 3): a spring (0x234320) on the chest bone's motion, its weight moving the costume's two targets
//! (up or down).
//! Channels 9, 10 and 12 draw nothing in a fight: 9 and 10 are off (their .apv header words below 0), and no costume's
//! .apv has 12's block (+0x34: its header ends before 0x30).
//! shortcut: the sound itself, the faces set apart (0x23BA38: no
//! caller found), the channels' resets by [64E349] / [64E34A] (0 in the traces), the third record (the announcer),
//! [64EF60] and the record's +0x24 (1 in the traces) are not ported; 0x23B130 (faces by the action) is not: its tables
//! 0x479A68 are empty in SLUS_200.71; the record's +0xC is taken as +0x53 now (the task copies it at its end for the next
//! frame; it does not change in a fight).

use super::chooser::{Common, Fighter};
use super::commands::{Effect, Fight};
use super::vmath::Mat;
use serde_json::Value;

/// A face key (8 bytes): the expression slot, its frames and weight.
pub type Key = (i16, i16, f32);
/// A voice's faces: channel 0's keys and channel 2's (empty: none), to one of 0 frames.
pub type Voice = [Vec<Key>; 2];

/// The voice task's face tables ([64E2B0]; common.json "faces"): the voices 0.., 0x2F00.., 0x3F00.. and 0x7F00.. (by
/// the voice language [491158]).
#[derive(Debug, Default)]
pub struct Tables {
    pub common: Vec<Voice>,
    pub x2f00: Vec<Voice>,
    pub x3f00: Vec<Voice>,
    pub x7f00: Vec<[Voice; 2]>,
}

impl Tables {
    pub fn from_json(v: &Value) -> Option<Tables> {
        let x7f00 = v["x7f00"].as_array()?.iter().map(|l| Some([voice(l.get(0)?)?, voice(l.get(1)?)?])).collect::<Option<_>>()?;
        Some(Tables { common: voices(&v["common"])?, x2f00: voices(&v["x2f00"])?, x3f00: voices(&v["x3f00"])?, x7f00 })
    }
}

/// A list of voices' faces (`[keys | null, keys | null]` each, keys `[slot, frames, weight]`).
pub fn voices(v: &Value) -> Option<Vec<Voice>> {
    v.as_array()?.iter().map(voice).collect()
}

fn voice(v: &Value) -> Option<Voice> {
    let keys = |k: &Value| -> Option<Vec<Key>> {
        if k.is_null() {
            return Some(Vec::new());
        }
        let num = |x: &Value| i16::try_from(x.as_i64()?).ok();
        k.as_array()?.iter().map(|k| Some((num(k.get(0)?)?, num(k.get(1)?)?, k.get(2)?.as_f64()? as f32))).collect()
    };
    Some([keys(v.get(0)?)?, keys(v.get(1)?)?])
}

/// 0x23B1F0: voice `v`'s faces by its range: the common voices, the fighter's own from their end (0x2AEC10's bin [24]),
/// 0x2F00.., 0x3F00.., 0x7F00.. (the second language's when [491158] is 1).
fn faces<'a>(c: &'a Common, d: &'a Fighter, lang: u8, v: u16) -> Option<&'a Voice> {
    let t = &c.faces;
    let v = v as i16;
    let at = |base: i16| usize::try_from(v - base).ok();
    match v {
        0x7F00.. => t.x7f00.get(at(0x7F00)?).map(|l| &l[usize::from(lang == 1)]),
        0x3F00.. => t.x3f00.get(at(0x3F00)?),
        0x2F00.. => t.x2f00.get(at(0x2F00)?),
        _ => {
            let v = usize::try_from(v).ok()?;
            t.common.get(v).or_else(|| d.faces.get(v.checked_sub(t.common.len())?))
        }
    }
}

/// shortcut: a key's frames are taken times [64EE00] + 1 as 1 (0 in the traces); upgrade: when a mode sets it
const KEY_FRAMES: f32 = 1.0;

/// A face channel's player (0x667EB8 + 0x154p channel 0, 0x6682B8 + 0x138p channel 2): the voice it plays and its next
/// key (+0), the frames played (+8) of the key's (+0xC), the weights per expression slot from (+0x10) to (+0x70) and now
/// (+0xD0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Morph {
    pub keys: Option<(u16, u16)>,
    pub played: f32,
    pub length: f32,
    pub from: [f32; 24],
    pub to: [f32; 24],
    pub weights: [f32; 24],
}

impl Default for Morph {
    /// 0x2388A8 / 0x238FB8: slot 0 (the face at rest) whole.
    fn default() -> Morph {
        let mut one = [0.0; 24];
        one[0] = 1.0;
        Morph { keys: None, played: 0.0, length: 1.0, from: one, to: one, weights: one }
    }
}

impl Morph {
    /// 0x23B3C8 / 0x23B4CC: voice `v`'s keys started from the weights now.
    fn start(&mut self, v: u16, keys: &[Key]) {
        let Some(&(slot, frames, weight)) = keys.first() else { return };
        self.played = 0.0;
        self.next(slot, frames, weight);
        self.keys = Some((v, 1));
        if frames == 0 {
            (self.played, self.keys) = (self.length, None);
        }
    }

    /// A key taken: its length, the weights from now to its slot's (one past 23 or below 0: slot 0).
    fn next(&mut self, slot: i16, frames: i16, weight: f32) {
        self.length = f32::from(frames) * KEY_FRAMES;
        self.from = self.weights;
        self.to = [0.0; 24];
        self.to[usize::try_from(slot).ok().filter(|&s| s < 24).unwrap_or(0)] = weight;
    }

    /// 0x2389C8 / 0x239098: a frame of `keys` (the voice's; `step` the game's speed [64E3CC]): the weights eased
    /// linearly to the key's, the next key at its end (none after one of 0 frames).
    fn frame(&mut self, keys: &[Key], step: f32) {
        let Some((v, at)) = self.keys else { return };
        self.played += step;
        if self.length <= 0.0 {
            self.length = 1.0;
        }
        let t = (self.played / self.length).clamp(0.0, 1.0);
        for k in 0..24 {
            self.weights[k] = self.from[k] * (1.0 - t) + self.to[k] * t;
        }
        if self.length <= self.played {
            match keys.get(usize::from(at)) {
                Some(&(slot, frames, weight)) if frames != 0 => {
                    self.played -= self.length;
                    self.next(slot, frames, weight);
                    self.keys = Some((v, at + 1));
                }
                _ => (self.played, self.keys) = (self.length, None),
            }
        }
    }
}

/// A hand's player (0x668670 + 0x50p channel 5, + 0x28 channel 6): its pose (+0x18; 0: easing back), the pose next
/// after easing back (+0x1A), the pose last frame (+0x1C), the way along its targets (+8, 0..1) and its step (+0xC);
/// the frames it has waited to be drawn (0x667C80 + 0x78p, +0x44 / +0x48) and the pose and way it was drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hand {
    pub pose: i16,
    pub next: i16,
    pub last: i16,
    pub t: f32,
    pub rate: f32,
    pub wait: i32,
    pub drawn: (i16, f32),
}

impl Hand {
    /// 0x239858 / 0x239948 (then 0x239838): pose 1 at its start (the last too); characters 0 and 3 with it whole,
    /// 0x11's second hand with pose 0x14 whole.
    pub fn new(chr: u8, second: bool) -> Hand {
        let mut h = Hand { pose: 1, ..Default::default() };
        if chr == 0 || chr == 3 || second && chr == 0x11 {
            (h.t, h.rate) = (1.0, 1.0);
        }
        if second && chr == 0x11 {
            h.pose = 0x14;
        }
        // (0x239838 leaves the last pose 0: its first frame waits to be drawn, m10's Lei.) shortcut: taken as drawn
        // at its start
        h.drawn = (h.pose, h.t);
        h
    }

    /// The hand as last drawn (the part's buffer has this).
    pub fn shown(&self) -> Hand {
        Hand { pose: self.drawn.0, t: self.drawn.1, ..Default::default() }
    }

    /// 0x239A60 / 0x239C58: a frame: the way on by the step (past 0 when easing back to a next pose: that pose, turned
    /// forward), kept in 0..1; waiting to be drawn one frame more when it moved, changed pose or `force`d, or already
    /// waits; then (0x23A080's) a pose past 22 or below 0 taken as 0.
    /// While a stage effect is busy, the pose still advances. Only queued
    /// and forced redraws continue to compete for the next draw slot.
    fn frame(&mut self, force: bool, busy: bool) {
        let t0 = self.t;
        let t = self.t + self.rate;
        self.t = t;
        if t < 0.0 && self.rate < 0.0 && self.next != 0 {
            (self.pose, self.next, self.t, self.rate) = (self.next, 0, 0.0 - t, 0.0 - self.rate);
        }
        self.t = self.t.clamp(0.0, 1.0);
        if !busy && (self.t != t0 || self.pose != self.last) || force || self.wait != 0 {
            self.wait += 1;
        }
        self.last = self.pose;
        if !(0..0x17).contains(&self.pose) {
            self.pose = 0;
        }
    }
}

/// 0x238410..0x238670: the hands that waited drawn. In the win (e4e1 4) all; else only the one waiting the longest (the
/// first: player 0's first hand, its second, player 1's...), and all waiting of a player forced.
/// shortcut: the win's modes [64E54D] 9, 0xB, 0xD, 0xF, 0x12 (one at a time there too) and [64EF60] / [64EF62] (0 in a
/// fight) are not ported.
fn hands_drawn(f: &mut Fight) {
    let all = f.e4e1 == 4;
    // (only the sides on the stage at their set up: +0xC, 0x238410)
    let on: [bool; 2] = std::array::from_fn(|p| f.sides[p].face_c != 0);
    let most = (0..2).filter(|&p| on[p]).flat_map(|p| f.hands[p]).map(|h| h.wait).fold(1, i32::max);
    for p in (0..2).filter(|&p| on[p]) {
        for h in &mut f.hands[p] {
            if all && h.wait > 0 || !all && (h.wait == most || h.wait > 0 && f.hands_force[p]) {
                (h.drawn, h.wait) = ((h.pose, h.t), 0);
                if !all && !f.hands_force[p] {
                    return;
                }
            }
        }
    }
}

/// 0x23B738: player `p`'s hands asked for pose `pose` over `frames` (below 0: the game's own; times [64E3D0] / 60):
/// `k` 0 the second hand (channel 6), 1 the first, 2 both; characters 0 and 3 take pose 0 as 1, 0x11's second hand
/// as 0x14.
pub fn hand_ask(f: &mut Fight, p: usize, k: i16, pose: i16, frames: i32) {
    let frames = if frames > 0 { frames * i32::from(f.e3d0) / 60 } else { frames };
    let chr = f.sides[p].chr;
    for (h, ask) in f.hand_asks[p].iter_mut().enumerate() {
        if (k + 1) & (2 - h as i16) == 0 {
            continue;
        }
        let pose = match (chr, h, pose) {
            (0 | 3, _, 0) => 1,
            (0x11, 1, 0) => 0x14,
            _ => pose,
        };
        *ask = Some((pose, frames));
    }
}

/// 0x23B850: player `p`'s hands' asks taken: pose 2 eases back (as 0), else to the pose over the frames (below 0: 25
/// easing back, else 10; one more); a hand showing another pose eases back first (a step to cover both ways).
/// shortcut: the ask's character and costume are not checked against the player's (the same in a fight).
fn hands_taken(f: &mut Fight, p: usize) {
    for (h, ask) in f.hands[p].iter_mut().zip(&mut f.hand_asks[p]) {
        let Some((pose, frames)) = ask.take() else { continue };
        let was = h.pose;
        h.pose = if pose == 2 { 0 } else { pose };
        // (times [64EE00] + 1: as KEY_FRAMES)
        let frames = (if frames >= 0 {
            frames
        } else if h.pose == 0 {
            25
        } else {
            10
        }) + 1;
        let t = h.t;
        if 0.0 < t && h.pose != 0 && h.pose != was {
            (h.next, h.pose) = (h.pose, 0);
            h.rate = 0.0 - (t + 1.0) / frames as f32;
        } else {
            h.next = 0;
            h.rate = if h.pose == 0 { 0.0 - t } else { 1.0 - t } / frames as f32;
        }
        if h.pose == 0 {
            h.pose = if was != 0 { was } else { 1 };
        }
    }
}

/// The chest's rest point in its bone's space ([652970 - 0x79F0], - 0x79E0, - 0x79D8: the same 0.2, 0.3).
const CHEST_AT: [f32; 3] = [0.0, 0.2, 0.3];

/// The chest's spring (0x667900 + 0x80p; its costume's coefficients `Fighter::chest`, +0..+0xC): the rest point
/// placed by the chest bone now (+0x10) and before (+0x20), the before's in the bone's space now from the rest point
/// (+0x30), that a frame before (+0x40) and its change (+0x50), the bone's y axis's drop (+0x64), the weight's speed
/// (+0x68) and the weight (+0x6C, -1..1), the frames still settling (+0x70) and the weight drawn ([668660 + 4p]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chest {
    pub at: [f32; 3],
    pub at_was: [f32; 3],
    pub off: [f32; 3],
    pub off_was: [f32; 3],
    pub d: [f32; 3],
    pub drop: f32,
    pub vel: f32,
    pub w: f32,
    pub settle: u8,
    pub out: f32,
}

impl Chest {
    /// The rest point placed by the chest bone `m`, the drop of its y axis (its origin's y less its y axis' end's) and
    /// the weight at rest by it (`k` the costume's coefficients: the drop times half +0xC, plus that half).
    fn place(&mut self, m: &Mat, k: &[f32; 4]) -> f32 {
        self.at = m.point(CHEST_AT);
        self.drop = m.point([0.0; 3])[1] - m.point([0.0, 1.0, 0.0])[1];
        let half = k[3] * 0.5;
        self.drop * half + half
    }

    /// 0x234178: set up (all 0 but the rest point now and before, the drop and the weight at rest; 2 frames settling).
    fn new(m: &Mat, k: &[f32; 4]) -> Chest {
        let mut c = Chest::default();
        c.w = c.place(m, k);
        (c.at_was, c.settle) = (c.at, 2);
        c
    }

    /// 0x234320 (with [64E368 + p] 1 and [64EE00] 0: as in a fight): 0x234600's motion, 0x2343C0's spring, the weight
    /// drawn. `held` the win pose held (0x2C76E8), `action` +0x2E, `f2a8` [64F2A8 + 2p].
    fn frame(&mut self, m: &Mat, k: &[f32; 4], held: bool, action: u16, f2a8: u16) {
        // 0x234600: settling, the points kept at rest; else the rest point before seen from the bone now
        (self.off_was, self.at_was) = (self.off, self.at);
        if self.settle == 0 {
            self.place(m, k);
            let q = m.rigid_inverse().point(self.at_was);
            self.off = [0, 1, 2].map(|i| CHEST_AT[i] - q[i]);
            self.d = [0, 1, 2].map(|i| self.off[i] - self.off_was[i]);
        } else {
            (self.off, self.off_was) = ([0.0; 3], [0.0; 3]);
            self.w = self.place(m, k);
            self.at_was = self.at;
            self.settle -= 1;
        }
        // 0x2343C0: the change's y (in the win pose, by its x when that is the larger: y times |x| / |y|), halved in
        // actions 0..2 and 0xA..0xC, quartered in 0x15..0x1C; the damping by [64F2A8] 1..5
        let half = k[3] * 0.5;
        let rest = self.drop * half + half;
        let mut push = self.d[1];
        let (ax, ay) = (self.d[0].abs(), self.d[1].abs());
        if held && ay != 0.0 && ay < ax {
            push = push * ax / ay;
        }
        if action < 3 || (0xA..=0xC).contains(&action) {
            push *= 0.5;
        }
        if (0x15..0x1D).contains(&action) {
            push *= 0.25;
        }
        let damp = match f2a8.wrapping_sub(1) {
            0 | 1 => 0.5,
            2 => 0.571_428_6,
            3 => 0.333_333_34,
            4 => 0.25,
            _ => 1.0,
        };
        let vel = self.vel * (damp * k[1]) - (self.w - rest) * k[0] - push * k[2];
        (self.vel, self.w) = (vel, self.w + vel);
        if 1.0 < self.w {
            self.w = 1.0;
            if 0.0 < vel {
                self.vel = 0.0;
            }
        } else if self.w < -1.0 {
            self.w = -1.0;
            if vel < 0.0 {
                self.vel = 0.0;
            }
        }
        self.out = self.w;
    }
}

/// 0x23BEB0: the script's effect `k` started in `p`'s slot (+0x61): 4 runs as 3, 9 again as 0xA; the kind started
/// is returned (negative with `k`); 7 on stages 1 / 0x13 is 0x10 but with [64E4DF] 3, 0x10 is 7 with it.
/// shortcut: only the slot's kind and start are kept (no place, side or character).
pub fn start(f: &mut Fight, p: usize, k: i16) -> i16 {
    let (stage, e4df) = (f.e2e0, f.e4df);
    let Some(e) = f.effects.get_mut(usize::from(f.sides[p].b61)) else { return k };
    e.kind = match k.unsigned_abs() as u8 {
        4 => 3,
        7 if matches!(stage, 1 | 0x13) && e4df != 3 => 0x10,
        0x10 if e4df == 3 => 7,
        9 if e.kind == 9 => 0xA,
        a => a,
    };
    (e.on, e.start) = (2, 1);
    if k < 0 {
        -i16::from(e.kind)
    } else {
        i16::from(e.kind)
    }
}

/// 0x23BCC8: player `p`'s slot's effect stopped (0x23BD58 with [652D90] 0: off, no kind).
pub fn stop(f: &mut Fight, p: usize) {
    if let Some(e) = f.effects.get_mut(usize::from(f.sides[p].b61)) {
        (e.on, e.kind, e.start) = (0, 0, 0);
    }
}

/// 0x23C090 (0x235D18's after the voice task, per player): its slot's effect run; kinds 1..4 put out 16 particles at
/// the start (0x23CEB0, drawing 3 / 2 / 2 / 0 random numbers each) and end when none is left (0x23D6D0); kind 3 counts
/// its frames.
/// Kind 0x10: sixteen. shortcut: the particles' places (0x23D2F0, 0x23C218; no random numbers), the kinds 5, 6 and 9..15 and the
/// slot's owner check (0x466448) are not ported.
pub fn effects(f: &mut Fight) {
    f.x081e = 0;
    for p in 0..2 {
        slot(f, p);
        tengu(f, p);
    }
}

fn slot(f: &mut Fight, p: usize) {
    let i = usize::from(f.sides[p].b61);
    let Some(&e) = f.effects.get(i) else { return };
    if !(1..=2).contains(&e.on) {
        return;
    }
    f.effects[i].on = 1;
    if e.kind == 0x10 {
        sixteen(f, i);
        return;
    }
    if matches!(e.kind, 7 | 8) {
        paired_effect(f, i);
        return;
    }
    if !(1..=4).contains(&e.kind) {
        return;
    }
    if e.start == 1 {
        // 0x23CEB0: kind 1 waits 100 + rand & 15 frames, 2 and 3 by the particle (3 by the table 0x487D50)
        const WAIT3: [u8; 16] = [4, 7, 8, 10, 11, 12, 15, 19, 25, 28, 31, 34, 37, 40, 43, 46];
        for k in 0..16u8 {
            let part = match e.kind {
                1 => [1, 100, (f.rand() & 0xF) as u8, 0],
                2 => [3, 0x5F - 5 * k, 3 * k, 0],
                3 => [3, 0x20 - 2 * k, WAIT3[usize::from(k)], 0],
                _ => [0; 4],
            };
            for _ in 0..[2, 2, 2, 0][usize::from(e.kind - 1)] {
                f.rand();
            }
            f.effects[i].parts[usize::from(k)] = part;
        }
        (f.effects[i].start, f.effects[i].frames) = (2, 0);
    }
    let e = &mut f.effects[i];
    e.on = 1;
    if f.e452 == 0 {
        parts(e);
    }
}

/// 0x23C5D0 and 0x23CB10. Eight particles share a timer in the first
/// phase, expire in pairs of ticks, then restart one tick apart. Each
/// allocation draws one random number even when the effect is paused.
fn paired_effect(f: &mut Fight, i: usize) {
    if f.effects[i].start == 1 {
        let e = &mut f.effects[i];
        e.start = 2;
        for (n, part) in e.parts[..8].iter_mut().enumerate() {
            *part = if e.kind == 7 { [2, 15, 0, 0] } else { [7, 20, n as u8, 0] };
        }
        for _ in 0..8 {
            f.rand();
        }
    }
    if f.e452 != 0 {
        return;
    }
    let e = &mut f.effects[i];
    for (n, [state, ticks, delay, _]) in e.parts[..8].iter_mut().enumerate() {
        if *state == 0 {
            continue;
        }
        if *delay != 0 {
            *delay -= 1;
            continue;
        }
        *ticks = ticks.wrapping_sub(1);
        if *ticks as i8 <= 0 {
            (*state, *ticks) = match *state {
                2 => (5, 35),
                5 => (9, 2 * n as u8),
                7 => (8, 20),
                _ => (0, *ticks),
            };
        }
    }
    if e.parts[..8].iter().all(|part| part[0] == 0) {
        if e.kind == 7 {
            (e.kind, e.start) = (8, 1);
        } else {
            e.on = 0;
        }
    }
}

/// 0x23DC88: kind 0x10 (stages 1 / 0x13 only, else off): at the start a random number and the 16 particles waiting
/// 2 frames apart; then (but paused) each, done waiting (+2), steps: 0 (two random numbers) on, 1 for 10 frames, 2 for
/// a random 0..3 + 0x32 - 2k, 3 for 0x14, then off; the slot off after 0x83 frames.
/// shortcut: the particles' places, sizes and draws are not kept.
fn sixteen(f: &mut Fight, i: usize) {
    if !matches!(f.e2e0, 1 | 0x13) {
        (f.effects[i].on, f.effects[i].start) = (0, 0);
        return;
    }
    let pause = f.e452 != 0;
    if f.effects[i].start == 1 {
        (f.effects[i].frames, f.effects[i].start) = (0, 2);
        f.rand();
        for (k, q) in f.effects[i].parts.iter_mut().enumerate() {
            (q[0], q[2], q[3]) = (0, 2 * k as u8, 0);
        }
    } else if !pause {
        for k in 0..16 {
            let mut q = f.effects[i].parts[k];
            if q[2] as i8 > 0 {
                q[2] -= 1;
            } else {
                match q[3] as i8 {
                    0 => {
                        f.rng_f();
                        f.rand();
                        q = [1, 0, q[2], 1];
                    }
                    1 => {
                        q[1] = q[1].wrapping_add(1);
                        if q[1] as i8 >= 10 {
                            let r = f.rand() % 4;
                            (q[1], q[3]) = ((r as u8).wrapping_sub(2 * k as u8).wrapping_add(0x32), 2);
                        }
                    }
                    2 => {
                        q[1] = q[1].wrapping_sub(1);
                        if q[1] as i8 <= 0 {
                            (q[1], q[3]) = (0x14, 3);
                        }
                    }
                    3 => {
                        q[1] = q[1].wrapping_sub(1);
                        if q[1] == 0 {
                            (q[0], q[3]) = (0, 0xFF);
                        }
                    }
                    _ => {}
                }
            }
            f.effects[i].parts[k] = q;
        }
    }
    if !pause {
        let e = &mut f.effects[i];
        e.frames = e.frames.wrapping_add(1);
        if e.frames as i16 >= 0x83 {
            (e.on, e.start) = (0, 0);
        }
    }
}

/// 0x243428 (after the slot's effect, per player): Tengu's (0x11) gust, by the record 0x668FC0 + 0x3C p (+0x36 its
/// frames, +0x38 the phase, +0x39 stage 0x12's kind), [652DB0 + 2p] the move the frame before, [652DB8 + p] [64E4E1]
/// the frame before (back to 0: all reset). Its move (+0x2C: the CPU's 0x6F, else 0xD9) starting sets phase 1 for
/// 0x52 / 0x1B frames (0x243760 / 0x244850), then phase 2 for 0x5A; its frames 0x55 / 0x53 / 0x51 put out 3 bits
/// each (0x243F50 -> 0x243E74: two float and three integer random numbers a bit).
/// shortcut: the gust's places and draws, the replay's (0x244C28) and the story's (0x244658) are not ported.
fn tengu(f: &mut Fight, p: usize) {
    let e4e1 = f.e4e1;
    let s = &mut f.sides[p];
    if e4e1 == 0 && s.tg_e4e1 != 0 {
        (s.tg_move, s.tg38, f.x2da8) = (0, 0, 0);
    }
    s.tg_e4e1 = e4e1;
    if s.chr != 0x11 || e4e1 == 3 {
        return;
    }
    s.tg39 = 0;
    let (mv, frames) = if s.b0 == 0 {
        s.tg39 = u8::from(f.e2e0 == 0x12);
        (0x6F, 0x52)
    } else {
        (0xD9, 0x1B)
    };
    if mv != s.b2c {
        (s.tg_move, s.tg38) = (0, 0);
    }
    if mv == s.b2c && mv != s.tg_move {
        (s.tg38, s.tg36, f.x2da8) = (1, frames, 1);
    }
    let pause = f.e452 != 0;
    match s.tg38 {
        1 => {
            if !pause {
                s.tg36 = s.tg36.wrapping_sub(1);
            }
            if s.tg36 == 0 {
                (s.tg38, s.tg36) = (2, 0x5A);
            }
        }
        2 => {
            if s.tg36 != 0 && !pause {
                let n = 0x5A - i32::from(s.tg36);
                if (0..10).contains(&n) && n & 1 == 1 && n >= 4 {
                    for _ in 0..3 {
                        f.rng_f();
                        f.rng_f();
                        f.rand();
                        f.rand();
                        f.rand();
                    }
                }
            }
            let s = &mut f.sides[p];
            if !pause {
                s.tg36 = s.tg36.wrapping_sub(1);
            }
            if s.tg36 == 0 {
                s.tg38 = 0;
            }
        }
        _ => {}
    }
    let s = &mut f.sides[p];
    s.tg_move = s.b2c;
    if f.x2da8 != 0 {
        f.x081e = 1;
    }
}

/// 0x23D6D0: the particles' timers (states 1 / 3 wait, then fly: 2, 4 or 5 by the kind; 5 then 2; 2 ends; 4 turns back
/// once (kind 3 twice) and ends); the effect is off when none is left; kind 3 counts its frames.
fn parts(e: &mut Effect) {
    let fly = match e.kind {
        1 => 2,
        2 => 5,
        3 => 4,
        _ => 0,
    };
    let mut done = true;
    for (k, q) in e.parts.iter_mut().enumerate() {
        let k = k as u8;
        let tick = |t: &mut u8| {
            *t = t.wrapping_sub(1);
            *t as i8 > 0
        };
        match q[0] {
            1 | 3 => {
                done = false;
                if q[2] as i8 > 0 {
                    q[2] -= 1;
                } else if !tick(&mut q[1]) {
                    q[0] = fly;
                    match e.kind {
                        1 => q[1] = 0x28,
                        2 => q[1] = 2 * k + 0x37,
                        3 => (q[1], q[3]) = ([0xA, 2][usize::from(k & 1)] + k, [0, 2][usize::from(k & 1)]),
                        _ => {}
                    }
                }
            }
            2 => {
                if tick(&mut q[1]) {
                    done = false;
                } else {
                    q[0] = 0;
                }
            }
            4 => {
                if tick(&mut q[1]) {
                    done = false;
                } else if q[3] == 0 {
                    done = false;
                    q[3] = 1;
                    match e.kind {
                        2 => q[1] = 0x28,
                        3 => q[1] = 2 * k + 0xA,
                        _ => {}
                    }
                } else if e.kind == 3 && q[3] == 1 {
                    done = false;
                    (q[3], q[1]) = (2, k);
                } else if e.kind == 3 {
                    q[0] = 0;
                }
            }
            5 => {
                done = false;
                if !tick(&mut q[1]) {
                    q[0] = 2;
                    if k == 15 {
                        (q[0], q[1], q[3]) = (4, 0x32, 0);
                    } else {
                        q[1] = if k & 1 != 0 { 0x14 - k } else { k + 0x14 };
                    }
                }
            }
            _ => {}
        }
    }
    if done {
        e.on = 0;
    }
    if e.kind == 3 {
        e.frames = e.frames.wrapping_add(1);
    }
}

/// A morph channel's data (`<id>.face.json`): its number (0, 2: the face's; 3 the chest; 5, 6 the hands; 7, 8 the
/// hands' normals), its part's bind frame (x, y, z axes, origin), the target per expression slot (0, 2; -1: none) or
/// the poses' targets in turn and their count (5..8), the base's and each target's i16 x, y, z a vertex (1/32768,
/// the part's space), and per vertex the model's vertices it is.
#[derive(Debug, Default)]
struct Channel {
    channel: u8,
    frame: [[f32; 3]; 4],
    slots: Vec<i16>,
    poses: Vec<Vec<i16>>,
    count: i16,
    base: Vec<[i16; 3]>,
    targets: Vec<Vec<[i16; 3]>>,
    places: Vec<Vec<usize>>,
}

/// A costume's morph targets (the pack's `<id>.face.json`).
#[derive(Debug, Default)]
pub struct Targets {
    channels: Vec<Channel>,
    /// the chest spring's coefficients (chooser::Fighter::chest)
    pub chest: [f32; 4],
}

/// The VU's float ops round toward zero: `x` (exact in f64) chopped to f32.
fn chop(x: f64) -> f32 {
    let r = x as f32;
    if f64::from(r).abs() > x.abs() {
        f32::from_bits(r.to_bits() - 1)
    } else {
        r
    }
}

impl Targets {
    /// From `<id>.face.json` (none, or not that shape: no targets).
    pub fn from_json(v: &Value) -> Targets {
        let xyz = |v: &Value| -> Option<Vec<[i16; 3]>> {
            let n: Vec<i16> = v.as_array()?.iter().map(|x| i16::try_from(x.as_i64()?).ok()).collect::<Option<_>>()?;
            Some(n.as_chunks::<3>().0.to_vec())
        };
        let i16s = |v: &Value| -> Option<Vec<i16>> { v.as_array()?.iter().map(|s| s.as_i64().and_then(|s| i16::try_from(s).ok())).collect() };
        let ch = |c: &Value| -> Option<Channel> {
            let f: Vec<f32> = c["frame"].as_array()?.iter().map(|x| Some(x.as_f64()? as f32)).collect::<Option<_>>()?;
            let f = f.get(..12)?;
            let ch = Channel {
                channel: u8::try_from(c["channel"].as_u64()?).ok()?,
                frame: [0, 1, 2, 3].map(|k| [f[3 * k], f[3 * k + 1], f[3 * k + 2]]),
                slots: i16s(&c["slots"]).unwrap_or_default(),
                poses: c["poses"].as_array().map(|p| p.iter().map(i16s).collect::<Option<_>>()).unwrap_or(Some(Vec::new()))?,
                count: c["count"].as_i64().and_then(|n| i16::try_from(n).ok()).unwrap_or(0),
                base: xyz(&c["base"])?,
                targets: c["targets"].as_array()?.iter().map(xyz).collect::<Option<_>>()?,
                places: c["places"].as_array()?.iter().map(|p| p.as_array()?.iter().map(|i| usize::try_from(i.as_u64()?).ok()).collect()).collect::<Option<_>>()?,
            };
            (ch.targets.iter().all(|t| t.len() == ch.base.len()) && ch.places.len() == ch.base.len()).then_some(ch)
        };
        let chest = std::array::from_fn(|i| v["chest"].get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32);
        Targets { channels: v["channels"].as_array().into_iter().flatten().filter_map(ch).collect(), chest }
    }

    /// The model's vertices these targets move.
    pub fn moved(&self) -> impl Iterator<Item = usize> + '_ {
        self.channels.iter().flat_map(|c| c.places.iter().flatten().copied())
    }

    /// The VU0 program 0x3B18FC: channel `ch`'s vertices in its part's space by the faces' weights (0, 2: 0x236880, per
    /// slot 1.. with a target and a weight clamped to 0..1 not 0) or the hands' poses (5..8: 0x239E78 / 0x23A210 by
    /// 0x23A080's key and fraction: the key's first target by the fraction, 0x236688; or the one before it by 1 - the
    /// fraction and it by the fraction, each unless 0, 0x236AA8) or the chest's weight (3); the base (ITOF15) and each
    /// target (ITOF15) times its weight added (MUL, ADD: VU floats, chopped). None without the channel. (The game keeps its part's own bit 0 of
    /// y, 0x2365E4.)
    pub fn local(&self, ch: u8, faces: &[Morph; 2], hands: &[Hand; 2], chest: f32) -> Option<Vec<[f32; 3]>> {
        let c = self.channels.iter().find(|c| c.channel == ch)?;
        let target = |t: i16| usize::try_from(t).ok().filter(|_| t < c.count).and_then(|t| c.targets.get(t));
        let mut add: Vec<(&Vec<[i16; 3]>, f32)> = Vec::new();
        match ch {
            0 | 2 => {
                for (slot, &w) in faces[usize::from(ch / 2)].weights.iter().enumerate().skip(1) {
                    let w = w.clamp(0.0, 1.0);
                    if let Some(t) = c.slots.get(slot).and_then(|&t| usize::try_from(t).ok()).and_then(|t| c.targets.get(t)) {
                        if w != 0.0 {
                            add.push((t, w));
                        }
                    }
                }
            }
            5..=8 => {
                let h = hands[usize::from(ch.is_multiple_of(2))];
                let keys = c.poses.get(usize::try_from(h.pose).unwrap_or(0)).map_or(&[][..], |k| &k[..]);
                let n = keys.len() as i32;
                let x = h.t * n as f32;
                let (key, frac) = if x as i32 >= n { (n - 1, 1.0) } else { (x as i32, x - x as i32 as f32) };
                match (key, keys.get(key.max(0) as usize).copied().and_then(target)) {
                    (0, Some(t)) => add.push((t, frac)),
                    (1.., Some(b)) => {
                        if let Some(a) = keys.get(key as usize - 1).copied().and_then(target) {
                            add.extend([(a, 1.0 - frac), (b, frac)].into_iter().filter(|w| w.1 != 0.0));
                        }
                    }
                    _ => {}
                }
            }
            // 0x239698: the chest's first target by its weight, the second by minus it below 0 (shortcut: the draw's skips by
            // [64E343], [64E32C], [64EF60] and [64E348], 0 in a fight, are not ported)
            3 => {
                let (t, w) = if chest < 0.0 { (1, 0.0 - chest) } else { (0, chest) };
                if let (Some(t), true) = (c.targets.get(t), w != 0.0) {
                    add.push((t, w));
                }
            }
            _ => {}
        }
        let mut out: Vec<[f32; 3]> = c.base.iter().map(|v| v.map(|x| f32::from(x) / 32768.0)).collect();
        for (t, w) in add {
            for (o, t) in out.iter_mut().zip(t) {
                for i in 0..3 {
                    let d = chop(f64::from(f32::from(t[i]) / 32768.0) * f64::from(w));
                    o[i] = chop(f64::from(o[i]) + f64::from(d));
                }
            }
        }
        Some(out)
    }

    /// The model's vertices `pos` and normals `nrm` moved to their places by `faces`, `hands` and the chest's weight
    /// `chest` (each channel's, placed
    /// by its part's bind frame; 7 and 8 are normals).
    pub fn apply(&self, faces: &[Morph; 2], hands: &[Hand; 2], chest: f32, pos: &mut [[f32; 3]], nrm: &mut [[f32; 3]]) {
        for c in &self.channels {
            let Some(local) = self.local(c.channel, faces, hands, chest) else { continue };
            let [x, y, z, o] = c.frame;
            let normal = c.channel >= 7;
            let out = if normal { &mut *nrm } else { &mut *pos };
            for (v, at) in local.iter().zip(&c.places) {
                let p: [f32; 3] = [0, 1, 2].map(|i| x[i] * v[0] + y[i] * v[1] + z[i] * v[2] + if normal { 0.0 } else { o[i] });
                for &i in at {
                    if let Some(q) = out.get_mut(i) {
                        *q = p;
                    }
                }
            }
        }
    }
}

/// One frame of the voice task.
pub fn frame(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    frame_with_lamp(f, d, c, lamp_busy(f));
}

pub(super) fn lamp_busy(f: &Fight) -> bool {
    f.spray_pause >= 18 || f.e2e0 == 5 && f.sides.iter().any(|s| s.b40 == 4 || s.b63 == 2) || f.e2e0 == 9 && f.lamps.iter().any(|&(s, t)| s == 2 || s == 3 && t >= 0x3D)
}

pub(super) fn frame_with_lamp(f: &mut Fight, d: [&Fighter; 2], c: &Common, lamp: bool) {
    // 0x2381F0 (both sides, first): all redrawn the frame the round's fight (e4e1 1, 2) ends
    let fight = (1..=2).contains(&f.e4e1);
    for p in 0..2 {
        if f.hands_fight[p] && !fight {
            f.hands_force[p] = true;
        }
        f.hands_fight[p] = fight;
    }
    set_up(f, d);
    // 0x23B700: a pending request's frames
    for s in f.sides.iter_mut().filter(|s| s.voice.is_some()) {
        s.voice_age = s.voice_age.wrapping_add(1);
    }
    if f.e452 != 0 {
        return;
    }
    // 0x23B1F0: the request taken, its faces started; then the face channels' frames (0x238320)
    for p in 0..2 {
        if f.sides[p].b53 == 0 {
            continue;
        }
        let faces = &mut f.faces[p];
        if let Some(k) = f.sides[p].voice.take() {
            f.sides[p].face = if k == 7 { 0 } else { k as i16 as u32 };
            if let Some(v) = self::faces(c, d[p], f.lang, k) {
                for (m, keys) in faces.iter_mut().zip(v) {
                    m.start(k, keys);
                }
            }
        }
        hands_taken(f, p);
        let faces = &mut f.faces[p];
        for (ch, m) in faces.iter_mut().enumerate() {
            let keys = m.keys.and_then(|(k, _)| self::faces(c, d[p], f.lang, k)).and_then(|v| v.get(ch));
            m.frame(keys.map_or(&[][..], |k| &k[..]), f.e3cc);
        }
        // the chest only with the costume's .apv channel 3 (its coefficients 0 without: 0x667900's record stays 0, m10's
        // Bayman). shortcut: the hands play whether or not the costume has them (the game: when its .apv does)
        let (held, s) = (crate::dead_or_alive::doa2::skeleton::story_hold(f, p), &f.sides[p]);
        if d[p].chest != [0.0; 4] {
            f.chests[p].frame(&s.sk.bones[0], &d[p].chest, held, s.action, s.sc.f2a8);
        }
        let force = f.hands_force[p];
        // 0x239BFC / 0x239E0C. Stage 9 writes [64E32C] during the
        // initial lamp blast (0x328974, 0x328A4C).
        let busy = (f.ef60 == 0 || f.ef62 != 0) && (f.e343 != 0 || lamp && f.hands_fight[p]);
        f.hands[p].iter_mut().for_each(|h| h.frame(force, busy));
    }
    hands_drawn(f);
    // 0x2387C4: the redraws asked taken (a side on the stage at its set up, +0xC)
    for p in (0..2).filter(|&p| f.sides[p].face_c != 0) {
        f.hands_force[p] = false;
    }
    for p in 0..2 {
        let s = f.sides[p];
        if s.b53 == 0 || s.state != 0 || s.face != 0 {
            continue;
        }
        let mut t = s.idle;
        if t <= 0 {
            f.sides[p].voice(7);
            t = if f.rand() == 0 { 0x10 } else { i32::from(f.rand()) % 180 + 0x3C };
        } else if t >= 0x259 {
            t = 0x258;
        }
        f.sides[p].idle = t - 1;
    }
    // the task's end: the phase and +0x53 kept for the next frame
    let e4e1 = f.e4e1;
    for s in &mut f.sides {
        if s.face_c != 0 {
            s.face_e = e4e1.into();
        }
        s.face_c = s.b53;
    }
}

/// 0x237ED0 (per player, before the rest): the face set up again (the morph taken 0) when the player comes on
/// (+0x53 newly, not with [64E4E0] 2), on a round's start ([64E4E1] 0 newly), the replay's start or jump, or when the
/// win pose is newly held (0x2C76E8). shortcut: the morphs themselves (the records +0x64.., their functions 0x4799F8)
/// and the changes of character, costume, slot or stage (none in a fight) are not ported.
fn set_up(f: &mut Fight, d: [&Fighter; 2]) {
    let (e4e1, e4e0, f400) = (f.e4e1, f.e4e0, f.replay.f400);
    for p in 0..2 {
        let held = crate::dead_or_alive::doa2::skeleton::story_hold(f, p);
        let s = &mut f.sides[p];
        let replay = e4e1 == 3 && (f400 != 0 || s.face_e != 3);
        let again = s.face_c == 0 && e4e0 != 2 || e4e1 == 0 && s.face_e != 0 || replay || held && !s.face_1a;
        (s.face_1a, s.face_c) = (held, s.b53);
        if s.b53 != 0 && again {
            s.face = 0;
            f.faces[p] = Default::default();
            f.hands[p] = [false, true].map(|second| Hand::new(s.chr, second));
            // (0x2380F0: +0x28, all its hands drawn this frame)
            f.hands_force[p] = true;
            // (0x234178 is the .apv channel 3's set up: none without it)
            if d[p].chest != [0.0; 4] {
                f.chests[p] = Chest::new(&s.sk.bones[0], &d[p].chest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_particles_only_draw_random_numbers_on_allocation() {
        let mut f = Fight { e452: 1, ..Fight::default() };
        let e = &mut f.effects[0];
        (e.kind, e.start, e.on) = (7, 1, 1);
        let mut expected = Fight::default();
        for _ in 0..8 {
            expected.rand();
        }
        for _ in 0..4 {
            paired_effect(&mut f, 0);
        }
        assert_eq!(f.rng, expected.rng);
        assert_eq!(f.effects[0].parts[0], [2, 15, 0, 0]);
        f.e452 = 0;
        for _ in 0..64 {
            paired_effect(&mut f, 0);
        }
        assert_eq!((f.effects[0].kind, f.effects[0].start), (8, 1));
        for _ in 0..8 {
            expected.rand();
        }
        for _ in 0..46 {
            paired_effect(&mut f, 0);
        }
        assert_eq!(f.effects[0].on, 1);
        paired_effect(&mut f, 0);
        assert_eq!(f.effects[0].on, 0);
        assert_eq!(f.rng, expected.rng);
    }

    #[test]
    fn lamp_releases_the_hands_after_the_blast() {
        let mut f = Fight::default();
        f.lamps[1] = (2, 1);
        assert!(!lamp_busy(&f));
        f.e2e0 = 9;
        assert!(lamp_busy(&f));
        f.lamps[1] = (3, 61);
        assert!(lamp_busy(&f));
        f.lamps[1] = (3, 60);
        assert!(!lamp_busy(&f));
    }

    #[test]
    fn targets_add_by_clamped_weights_and_rest_adds_none() {
        let v = serde_json::json!({"channels": [{"channel": 2, "frame": [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0], "slots": [0, 1, -1],
            "base": [16384, 0, 0, 0, 0, 0], "targets": [[100, 0, 0, 0, 0, 0], [0, 0, 0, 0, 16384, 0]], "places": [[0], [1, 2]]}]});
        let t = Targets::from_json(&v);
        let mut m = [Morph::default(); 2];
        m[1].weights[1] = 1.5;
        let mut pos = [[9.0; 3]; 3];
        t.apply(&m, &[Hand::default(); 2], 0.0, &mut pos, &mut [[0.0; 3]; 3]);
        assert_eq!(pos, [[0.5, 1.0, 0.0], [0.0, 1.5, 0.0], [0.0, 1.5, 0.0]]);
    }

    #[test]
    fn vu_floats_chop() {
        assert_eq!(chop(1.0 / 3.0), f32::from_bits(0x3EAA_AAAA));
        assert_eq!(chop(-1.0 / 3.0), f32::from_bits(0xBEAA_AAAA));
        assert_eq!(chop(0.5), 0.5);
    }
}
