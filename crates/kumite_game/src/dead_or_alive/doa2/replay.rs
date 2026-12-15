//! The replay (SLUS_200.71): the motion task's prep 0x29B4C0 counts a ring of [64F428] records (300; 0x100000 +
//! 0x190 i in the modes 2..4 / 0xE), the motion task's end 0x29A948 records both players into the frame's (0x29BDE0),
//! and while [64E4E1] is 3 (scene 3, 0x2687B8) the prep times the playback (0x29B638) and the motion task plays the
//! records back in place of the motions (0x29C128), blending two records by the replay time's fraction.
//! The camera (crate::dead_or_alive::doa2::camera) and stage 9's clock add their parts of the records. shortcut: the sounds a record holds
//! (+0x80.., +0x8C / +0x8E, +0x94) are not recorded: the sound phase adds them.

use super::commands::Fight;
use crate::dead_or_alive::doa2;

/// The ring's records (0x100000 + 0x190 i). The fixtures' hash leaves it out (their first RAM does not hold it);
/// the trace test compares it whole (a NaN as equal to itself: the ring's unused records hold any bytes).
#[derive(Clone, Default)]
pub struct Ring(pub Vec<Rec>);

impl PartialEq for Ring {
    fn eq(&self, o: &Self) -> bool {
        self.0.len() == o.0.len() && self.0.iter().zip(&o.0).all(|(a, b)| a == b || format!("{a:?}") == format!("{b:?}"))
    }
}

impl std::fmt::Debug for Ring {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ring(..)")
    }
}

/// One frame's record (0x29BB98 / 0x29BDE0): +0 the stage slot [64E34E], +1 / +2 [64E312] / [64E313], +3 / +4 the
/// players' +0x61, +0xF [64E343], +6..+0xE the camera's (crate::dead_or_alive::doa2::camera); per player its part; +0x30 stage 9's
/// clock [6530E8] (0x328504), +0x32 its lamps' flash [6530F2], +0x49 / +0x4A the lamp it hit and the side that did (+ 1;
/// 0 none); +0x38 / +0x39 stage 37's blast and the place it faces (0x35F250); on stage 19 +0x30 its breaking's frames
/// left, +0x32.. its fences' record bytes, +0x4A [64E32D] and the falls, +0x4B the side breaking + 1 (0x335378).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rec {
    pub head: [u8; 16],
    pub sides: [Part; 2],
    pub stage: u16,
    pub flash: u16,
    pub lamp: [u8; 2],
    pub fire: [u8; 2],
    pub fence: [u8; 26],
}

/// A player's part of a record: at +0x1C + 16p +0x4C, +0x40, +0x63 and +0x20 != 0; at +0x50 + 0xA0p the position
/// (+0), the root's rise [52FEA4] (+0xC), the limbs' IK ends (0x530D50 +0x50, +0x10), the limbs' rotations and hinges
/// of the pose (+0x40, 5 x i16 each), its rotations A and C (+0x68), the look's angles (+0x74: look +0x34, +0x36,
/// +0x32, +0x30), the scale (+0x7C, 1.0 without [64F2C0]), the kept yaw [64F1B8] (+0x88), [64F310] (+0x8A),
/// [64F300] (+0x90), the flags +0x92 (1: [64E440] -1, 2: +0x3A, 4: [64F118]), the sound queue's +0x24 (+0x93, a
/// shake), [64FCB0] (+0x96), op 0x53's pair (+0x8E its first | 0x2000, +0x8C its second; shortcut: the effects' records
/// (+0x8E the sound record's +0x1C | 0x1000) kept as none; else +0x8C 0x23E240's).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    pub b4c: u8,
    pub b40: u8,
    pub b63: u8,
    pub alive: u8,
    pub pos: [f32; 3],
    pub rise: f32,
    pub ends: [[f32; 3]; 4],
    pub limbs: [[i16; 5]; 4],
    pub rot: [[i16; 3]; 2],
    pub look: [i16; 4],
    pub scale: f32,
    pub yaw: u16,
    pub voice: u16,
    pub f300: [u8; 2],
    pub flags: u8,
    pub s24: u8,
    pub fcb0: u8,
    pub x8e: u16,
    pub x8c: u16,
}

/// The replay's globals: the ring; [64F402] the newest record, [64F404] its copy, [64F406] the oldest, [64F408] /
/// [64F40A] the two records played, f32 [64F410] the time's fraction between them, [64F428] the ring's size, [64E3C5]
/// 1 once it wrapped; the flags [64F3F8 + p] (the record's +3 + p changes: no blend), [64F3FC] (all again),
/// [64F3FD] (a whole frame on), [64F3FE] (back), [64F3FF] / [64F400] (jumped to the oldest); the time f32 [64E2F4]
/// and its int [64E4F6], the time and int the frame before [652E20] / [652E24], [652E26] [64E4E1] the frame before;
/// scene 3's left frames, speed and skip (its thread's s3, f20, s5)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Replay {
    pub ring: Ring,
    pub newest: i16,
    pub f404: i16,
    pub oldest: i16,
    pub cur: i16,
    pub next: i16,
    pub frac: f32,
    pub size: i16,
    pub wrapped: u8,
    pub same: [u8; 3],
    pub f3fc: u8,
    pub f3fd: u8,
    pub f3fe: u8,
    pub f3ff: u8,
    pub f400: u8,
    pub time: f32,
    pub int: u16,
    pub time_was: f32,
    pub int_was: u16,
    pub phase_was: u8,
    pub left: i32,
    pub speed: f32,
    pub skip: u8,
}

impl Replay {
    /// The record being written in phase `phase` of mode `mode` (none: the scratch record).
    pub fn newest_mut(&mut self, phase: u8, mode: u8) -> Option<&mut Rec> {
        let i = self.slot(phase, mode, self.newest)?;
        self.ring.0.get_mut(i)
    }

    /// The record played ([64F418]).
    pub fn played(&self) -> Option<&Rec> {
        self.ring.0.get(usize::try_from(self.cur).ok()?)
    }

    /// The record ring index `i` (0x29B590), none (the scratch record 0x531910) outside the ring's modes.
    fn slot(&self, phase: u8, mode: u8, i: i16) -> Option<usize> {
        let ring = !matches!(phase, 4 | 5) && matches!(mode, 2..=4 | 0xE);
        // shortcut: the modes 9 / 0xF (0x230-byte records) and 0x11 / 0x12 with [64E4E1] 3 are not ported
        (ring && i >= 0).then_some(i as usize)
    }
}

/// 0x29B4C0 (the motion task's prep): [64E4E1] turning 3 starts the playback (0x29B8F8), leaving it ends it
/// (0x29BA08); then the playback's timing (0x29B638) or the next record (0x29B7E8).
pub fn prep(f: &mut Fight) {
    let phase = f.e4e1;
    if f.replay.phase_was != phase {
        if phase == 3 {
            start(f);
        } else if f.replay.phase_was == 3 {
            // 0x29BA08: per player (0x29BA40) the pose's limbs' hinges back by the kept yaw [64F1B8] and the voice
            // [64F310] again (0x23B090) and the hands' poses [64F300] at once (0x23B738)
            for p in 0..2 {
                let s = &mut f.sides[p];
                let y = s.sk.kept_yaw;
                for l in &mut s.mp.poses[usize::from(s.mp.cur) % 3].limbs {
                    l.hinge[1] = l.hinge[1].wrapping_sub(y);
                }
                s.voice(s.sc.f310);
                let hands = s.sc.f300;
                for (k, h) in hands.into_iter().enumerate() {
                    doa2::face::hand_ask(f, p, k as i16, h.into(), 0);
                }
            }
        }
    }
    f.replay.phase_was = phase;
    if phase == 3 {
        timing(f);
    } else {
        next(f);
    }
}

/// 0x29B8F8: the playback starts after the newest record (out of scene 3 / [64E4DF] 3: one on).
/// Per player 0x29B998: its effect stopped (the sounds and chains are not kept here).
fn start(f: &mut Fight) {
    for p in 0..2 {
        // 0x29B9C4: reset Tengu's wing controller before the replay applies
        // any recorded commands. Unlike script op 53 this writes no sound record.
        let s = &f.sides[p];
        if s.chr == 0x11 {
            let slot = usize::from(s.b61);
            if let (Some(mode), Some(speed)) = (f.e258.get_mut(slot), f.e260.get_mut(slot)) {
                (*mode, *speed) = (0, 20);
            }
        }
        doa2::face::stop(f, p);
    }
    let r = &mut f.replay;
    let n = r.size.max(1);
    if f.e4df == 3 {
        r.newest = r.f404;
        r.oldest = (r.f404 + 0x12B) % 0x12C;
    } else {
        r.oldest = r.newest % n;
        r.newest = (r.newest + 1) % n;
    }
    (r.time_was, r.int_was) = (0.0, 0xFFFF);
}

/// 0x29B430 (a round's start): the ring's size by the mode (0xA3D in 0xE / 0x11, 0x750 in 0xF / 0x12, else 300),
/// emptied unless [64E4DF] 3, [652E26] 0xFF, not wrapped, the flags and the sound queues cleared. shortcut: [64F424],
/// [64F414], [64F40C] and [64F420] are not held.
pub(super) fn reset(f: &mut Fight) {
    let r = &mut f.replay;
    if f.e4df != 3 {
        (r.newest, r.oldest) = (0, 0);
    }
    r.size = match f.e2e2 {
        0xE | 0x11 => 0xA3D,
        0xF | 0x12 => 0x750,
        _ => 0x12C,
    };
    (r.phase_was, r.wrapped) = (0xFF, 0);
    clear(r);
    doa2::script::empty_sounds(f);
}

/// 0x29B868: the playback's flags cleared.
fn clear(r: &mut Replay) {
    (r.f400, r.f3fc, r.f3fd, r.f3fe, r.f3ff) = (0, 0, 0, 0, 0);
}

/// 0x29B7E8 (out of the playback): unless [64E452] the next record (not with [64E4E1] 4) and its head (0x29BB98).
fn next(f: &mut Fight) {
    clear(&mut f.replay);
    if f.e452 != 0 {
        return;
    }
    let r = &mut f.replay;
    if r.ring.0.len() < r.size.max(0) as usize {
        r.ring.0.resize(r.size as usize, Rec::default());
    }
    if f.e4e1 != 4 {
        let i = r.newest + 1;
        r.newest = if i < r.size { i } else { 0 };
        if i >= r.size {
            r.wrapped = 1;
        }
        r.f404 = r.newest;
    }
    doa2::script::reset_sounds(f);
    let r = &mut f.replay;
    if let Some(rec) = r.slot(f.e4e1, f.e2e2, r.newest).and_then(|i| r.ring.0.get_mut(i)) {
        rec.head[0] = f.e34e;
        (rec.head[1], rec.head[2], rec.head[0xF]) = (f.e312, f.e313, f.e343);
        (rec.head[3], rec.head[4], rec.head[5]) = (f.sides[0].b61, f.sides[1].b61, 0xFF);
    }
}

/// 0x29B638 (the playback's timing): the records at the time's int after the oldest and the one after, the
/// fraction; flags by how the time moved since the frame before; a record's +3.. change stops the blend.
fn timing(f: &mut Fight) {
    let r = &mut f.replay;
    let n = r.size.max(1);
    let at = i32::from(r.int) + i32::from(r.newest);
    (r.next, r.cur) = (((at + 1) % i32::from(n)) as i16, (at % i32::from(n)) as i16);
    r.frac = r.time - (r.time as i32) as f32;
    let back_was = r.f3fe;
    clear(r);
    let moved = r.cur != r.oldest;
    if r.int_was == 0xFFFF {
        (r.f3fd, r.f3fc) = (1, 1);
    } else if i32::from(r.int_was) + 1 < i32::from(r.int) {
        // 0x29BAF8: the effects stopped (shortcut: the tag partners' slots 2 / 3 are not kept)
        for p in 0..2 {
            doa2::face::stop(f, p);
        }
        let r = &mut f.replay;
        r.f3ff = 1;
        if r.cur == r.oldest {
            r.f400 = 1;
        }
    } else if r.time_was < r.time {
        if i32::from(r.int) == i32::from(r.int_was) + 1 {
            r.f3fd = 1;
        }
    } else if r.time < r.time_was {
        // shortcut: 0x29BB60 (the sounds stopped going back) is not ported
        let _ = back_was;
        r.f3fe = 1;
    }
    if !same(f, moved) {
        let r = &mut f.replay;
        (r.next, r.frac) = (r.cur, 0.0);
    }
    let r = &mut f.replay;
    (r.int_was, r.time_was) = (r.int, r.time);
}

/// 0x29BBE0 (modes 2..4 / 0xE / 0x11): the stage of the record played ([64E34E] and [64E313] kept; a change would load
/// the stage again: shortcut, not ported, a replay never changes it in these modes), [64E312] and [64E343] from it,
/// and per +3.. byte whether the next record differs. Whether the blend goes on.
fn same(f: &mut Fight, mut on: bool) -> bool {
    let r = &f.replay;
    let (Some(a), Some(b)) = (r.slot(3, f.e2e2, r.cur), r.slot(3, f.e2e2, r.next)) else { return on };
    let (Some(a), Some(b)) = (r.ring.0.get(a).copied(), r.ring.0.get(b).copied()) else { return on };
    if matches!(f.e2e2, 2..=4 | 0xE | 0x11) {
        if a.head[0] != f.e34e || a.head[2] != f.e313 {
            on = false;
        }
        if b.head[0] != a.head[0] || b.head[2] != a.head[2] {
            on = false;
        }
        if matches!(f.e2e0, 12 | 13) && f.e34e != a.head[0] {
            f.e2e0 = if a.head[0] == 0 { 12 } else { 13 };
        }
        (f.e34e, f.e313, f.e312) = (a.head[0], a.head[2], a.head[1]);
    }
    f.e343 = a.head[0xF];
    for i in 0..3 {
        f.replay.same[i] = u8::from(a.head[3 + i] != b.head[3 + i]);
    }
    // shortcut: the tag modes 9 / 0xF / 0x12 (a character's change, 0x295618) are not ported
    on
}

/// 0x23E240: player `p`'s effect for the record: Zack's (character 0) slot (+0x61) with kind 9 starting (+0x2C 9,
/// +0x2D 2) 9, else 0xA; other characters 0.
fn effect_kept(f: &Fight, p: usize) -> u16 {
    let s = &f.sides[p];
    let e = f.effects.get(usize::from(s.b61)).copied().unwrap_or_default();
    match s.chr {
        0 if e.kind == 9 && e.start == 2 => 9,
        0 => 0xA,
        _ => 0,
    }
}

/// 0x29A948's 0x29BDE0 (the motion task's end, [64E4E1] below 3, not [64E452]): player `p` into the record.
pub fn record(f: &mut Fight, p: usize) {
    let r = &f.replay;
    let Some(i) = r.slot(f.e4e1, f.e2e2, r.newest) else { return };
    let s = &f.sides[p];
    let (sc, mp, sk) = (&s.sc, &s.mp, &s.sk);
    let q = &mp.poses[usize::from(mp.cur)];
    let h = |v: i32| v as i16;
    let part = Part {
        b4c: s.b4c,
        b40: s.b40,
        b63: s.b63,
        alive: u8::from(s.health != 0),
        pos: s.pos,
        rise: mp.delta[1],
        ends: sk.limbs.map(|l| [l.end[0], l.end[1], l.end[2]]),
        limbs: q.limbs.map(|l| [h(l.rot[0]), h(l.rot[1]), h(l.rot[2]), h(l.hinge[0]), h(l.hinge[1])]),
        rot: [q.rot[0], q.rot[2]].map(|v| v.map(h)),
        look: [2, 3, 1, 0].map(|k| sk.look.ang[k] as i16),
        scale: if sc.f2c0 != 0 { sc.f2c8 } else { 1.0 },
        yaw: sk.kept_yaw as u16,
        voice: sc.f310,
        f300: sc.f300,
        flags: u8::from(sc.e440 == -1) | if s.b3a != 0 { 2 } else { 0 } | if sk.f118 != 0 { 4 } else { 0 },
        s24: sc.s24,
        fcb0: sc.fcb0,
        x8e: match (sc.s20, sc.s1c) {
            (0xFFFF, 0xFF) => 0,
            (0xFFFF, k) => k | 0x1000,
            (s, _) => s | 0x2000,
        },
        x8c: if sc.s20 != 0xFFFF { sc.s22 } else { effect_kept(f, p) },
    };
    if let Some(rec) = f.replay.ring.0.get_mut(i) {
        rec.sides[p] = part;
    }
}

/// 0x29C128 (the motion task with [64E4E1] 3, per player): player `p` from the records played, blended by the
/// fraction (none when [64F3F8 + p]): +0x4C, +0x40, +0x63 (0 unless a whole frame on), the kept yaw, the position,
/// the scale, the rise, the limbs' IK ends, the pose's limbs (turned by the yaw's change 0x298B00 / 0x298D00) and
/// rotations A and C, the look's angles (0x29C7E0), [64E440], +0x3A, [64F118], [64FCB0], the voice [64F310] (asked
/// again 0x23B090 when it changes or all again), the hands' poses [64F300] (asked 0x23B738 likewise).
/// shortcut: the sounds (0x2B0F28 / 0x2B0A88 / 0x21DF90) and the effects' +1 (the character) are not ported.
pub fn play(f: &mut Fight, p: usize) {
    let r = &f.replay;
    let (Some(a), Some(b)) = (r.slot(3, f.e2e2, r.cur), r.slot(3, f.e2e2, r.next)) else { return };
    let (Some(a), Some(b)) = (r.ring.0.get(a).copied(), r.ring.0.get(b).copied()) else { return };
    let alone = r.same.get(p).is_some_and(|&x| x != 0);
    let (t, u) = if alone { (0.0, 1.0) } else { (r.frac, 1.0 - r.frac) };
    let (whole, again) = (r.f3fd, r.f3fc);
    let (a, b) = (a.sides[p], if alone { a.sides[p] } else { b.sides[p] });
    let lerp = |x: f32, y: f32| x * u + y * t;
    let s = &mut f.sides[p];
    (s.b4c, s.b40, s.b63) = (a.b4c, a.b40, if whole != 0 { a.b63 } else { 0 });
    let yaw = i32::from(a.yaw);
    let by = i32::from(b.yaw.wrapping_sub(a.yaw));
    s.sk.kept_yaw = yaw;
    s.pos = std::array::from_fn(|i| lerp(a.pos[i], b.pos[i]));
    let scale = lerp(a.scale, b.scale);
    (s.sc.f2c8, s.sc.f2c0) = (scale, u8::from(scale != 1.0));
    s.mp.delta[1] = lerp(a.rise, b.rise);
    let q = &mut s.mp.poses[usize::from(s.mp.cur) % 3];
    for i in 0..4 {
        let e = &mut s.sk.limbs[i].end;
        for k in 0..3 {
            e[k] = lerp(a.ends[i][k], b.ends[i][k]);
        }
        let (x, y) = (a.limbs[i].map(i32::from), b.limbs[i].map(i32::from));
        let l = &mut q.limbs[i];
        l.rot = doa2::motion::turn_towards_by(t, [x[0], x[1], x[2]], [y[0], y[1], y[2]], Some(by));
        l.hinge = doa2::motion::hinge_towards([u, t], [x[3], x[4] + yaw], [y[3], y[4] + yaw + by]);
    }
    for (k, (j, by)) in [(0, 0), (2, by)].into_iter().enumerate() {
        let (x, y) = (a.rot[k].map(i32::from), b.rot[k].map(i32::from));
        q.rot[j] = doa2::motion::turn_towards_by(t, x, y, Some(by));
    }
    let ang = look(t, a.look, b.look);
    for (k, v) in [2, 3, 1, 0].into_iter().zip(ang) {
        s.sk.look.ang[k] = v as u16;
    }
    s.sc.e440 = if a.flags & 1 != 0 { -1 } else { 1 };
    (s.b3a, s.sk.f118, s.sc.fcb0) = (((a.flags >> 1) & 1) as i8, ((a.flags >> 2) & 1) as i8, a.fcb0);
    if s.sc.f310 != a.voice || again != 0 {
        s.sc.f310 = a.voice;
        s.voice(a.voice);
    }
    // the hands' poses asked when they change or all again (0x23B738: at once unless neither [64F3FE] nor
    // [64F3FF])
    let frames = if f.replay.f3fe == 0 && again == 0 && f.replay.f3ff == 0 { -1 } else { 0 };
    for k in 0..2 {
        let s = &mut f.sides[p];
        if s.sc.f300[k] != a.f300[k] || again != 0 {
            s.sc.f300[k] = a.f300[k];
            doa2::face::hand_ask(f, p, k as i16, a.f300[k].into(), frames);
        }
    }
    // 0x29C740: op 0x53's pair again (0x231A70)
    if a.x8e & 0x2000 != 0 && whole != 0 {
        let slot = usize::from(f.sides[p].b61);
        if let (Some(x), Some(y)) = (f.e258.get_mut(slot), f.e260.get_mut(slot)) {
            (*x, *y) = ((a.x8e & 0xF) as u8, a.x8c as u8);
        }
    }
    // 0x29C750: op 0x49's effect started again (0x23BEB0)
    if a.x8e & 0x3000 == 0x1000 && whole != 0 {
        doa2::face::start(f, p, (a.x8e ^ 0x1000) as i16);
    }
    // 0x23E2C8: the record's effect again (9: starting again, 0xA: off with that kind)
    if a.x8e & 0x2000 == 0 {
        if let Some(e) = f.effects.get_mut(usize::from(f.sides[p].b61)) {
            match a.x8c {
                9 => (e.on, e.start, e.kind) = (1, 2, 9),
                0xA => (e.on, e.kind, e.start) = (0, 0xA, 0),
                _ => {}
            }
        }
    }
    if a.s24 != 0xFF && whole != 0 {
        f.cam.shake(a.s24.into());
    }
}

/// 0x29C7E0: the look's angles `a` turned `t` of the way to `b`: the first three as a rotation (the shorter of the
/// two angle triples' ways), the fourth alone.
fn look(t: f32, a: [i16; 4], b: [i16; 4]) -> [i16; 4] {
    let way = |v: i32| if v > 0x8000 { 0x10000 - v } else { v };
    let d = [0, 1, 2].map(|i| (i32::from(b[i]) - i32::from(a[i])) & 0xFFFF);
    let alt = [(0x8000 - i32::from(a[0]) - i32::from(b[0])) & 0xFFFF, (i32::from(b[1]) - (i32::from(a[1]) - 0x8000)) & 0xFFFF, (i32::from(b[2]) - (i32::from(a[2]) - 0x8000)) & 0xFFFF];
    let d = if d.iter().map(|&v| way(v)).sum::<i32>() - alt.iter().map(|&v| way(v)).sum::<i32>() > 0 { alt } else { d };
    let signed = |v: i32| if v > 0x7FFF { v - 0x10000 } else { v };
    let d3 = signed((i32::from(b[3]) - i32::from(a[3])) & 0xFFFF);
    let d = [signed(d[0]), signed(d[1]), signed(d[2]), d3];
    std::array::from_fn(|i| (f32::from(a[i]) + d[i] as f32 * t) as i32 as i16)
}
