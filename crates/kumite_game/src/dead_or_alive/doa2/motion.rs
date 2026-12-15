//! The motion task (SLUS_200.71 0x29AA40, per player each frame): when a move starts (+0x3C) it sets the move's motion
//! and script (0x28D820), then runs the script on to the motion's frame and counts the frames. Read op by op from the
//! executable (doa2core RE.md "Session 8"); fields as crate::dead_or_alive::doa2::script's.

use super::action::Ac;
use super::chooser::{Common, Fighter};
use super::commands::Fight;
use super::mot::{self, Mot, Pose};
use super::script::{self, At};
use super::vmath::{atan2, cos16, euler_turned, sin16, Mat};
use crate::dead_or_alive::doa2;

/// 0x29A7F0's round start: [64F0D0] 1 after a frame of a fight phase; in a round's start ([64E4E1] 0, or 5, or
/// [64F0D0] 2) with it set the motions, scripts and looks reset (0x295158) and [64F0D0] / [64F0D1] 0. shortcut: 0x29AE58
/// and [64F0FC] (the intros' looks: 0x29AF18 in place of 0x295158) and the costume change 0x295618 are not ported.
/// Then in phase 4, once ([64F3F4]) the side [64E4E4] has +0x3C 1: the effects kept (0x23BC68: a starting one goes
/// on, Zack's kind 9 starting stays, the others end); [64F3F4] 0 out of phase 4.
pub fn prep(f: &mut Fight, c: &Common) {
    if f.f0d0 != 2 && !matches!(f.e4e1, 0 | 5) {
        f.f0d0 = 1;
    } else if f.f0d0 != 0 {
        reset(f, c);
        (f.f0d0, f.f0d1) = (0, 0);
    }
    if f.e4e1 != 4 {
        f.f3f4 = 0;
    } else if f.f3f4 == 0 && f.sides.get(usize::from(f.e4e4)).is_some_and(|s| s.b3c == 1) {
        for e in &mut f.effects {
            if e.on == 2 {
                e.on = 1;
            } else if !(e.kind == 9 && e.start == 2) {
                (e.on, e.kind, e.start) = (0, 0, 0);
            }
        }
        f.f3f4 = 1;
    }
}

/// 0x295158: per player the script's, motion's and look's state reset, [64F314] 0, [64E440] 1, the effects (0x23BC60)
/// and the replay ring (0x29B430). shortcut: 0x23F550 (0x4898F0) and [48B0F0] (by [64E4B8] / [64E4BC]) are not held.
fn reset(f: &mut Fight, c: &Common) {
    f.f314 = 0;
    for s in &mut f.sides {
        let height = c.head.get(usize::from(s.chr)).map_or(0.0, |h| h.k);
        (s.f0f0, s.f0e8) = (0, 0);
        let k = &mut s.sk;
        (k.mirror, k.nudged, k.yaw, k.kept_yaw, k.f118) = (0, 0, 0, 0, 0);
        for v in [&mut k.fwd, &mut k.up] {
            v[..3].fill(0.0);
        }
        let sc = &mut s.sc;
        sc.e440 = 1;
        (sc.f100, sc.f128, sc.f108, sc.f288, sc.f2f0, sc.f318, sc.f160, sc.f2c0, sc.f2b0, sc.f138, sc.f2d8, sc.f2b8, sc.f2f8) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        (sc.f338, sc.f380, sc.f320, sc.f130, sc.f0d8, sc.f340, sc.f330, sc.f2a0, sc.f1a8, sc.f298, sc.f328, sc.f310) = (0, 0, 1.0, 1, 0, 0, 0, 0.0, 0, 5, 0, 0);
        (sc.f2c8, sc.f290, sc.f2d0, sc.f280, sc.f268, sc.f270, sc.f278, sc.f258, sc.f250, sc.f240, sc.f220, sc.f1d0) = (1.0, 0, 0.0, 0, 0, 0, 0, 0, 0, 0, 0, 1.0);
        (sc.f260, sc.f248, sc.f210, sc.f1e0, sc.f1e8, sc.f1f0, sc.f1a0, sc.f200, sc.f208, sc.f218) = (0, 0, 1, 0.0, 0, 0, 0, 0xFFFF, -1, 0);
        (sc.f300, sc.f1c8, sc.f1c0, sc.f398, sc.f3a0) = ([0; 2], 0, 0, 0, 0);
        // 0x2959B8: the look (with [64F0FC] 0 its angles 0..5 too), its height the character's
        let l = &mut s.sk.look;
        l.ang = [0; 10];
        (l.target, l.dist, l.height, l.on, l.pc, l.src, l.h4c, l.kind, l.side, l.held) = ([0.0; 3], 0.0, height, false, None, [(0, None); 2], 0, -1, 0, 0);
        // 0x2958C8: the motion's pose buffers
        let sc = &mut s.sc;
        (sc.f2e8, sc.f2e0, sc.f178, sc.e590, sc.f0f8, sc.f110, sc.f308) = (0xFF, 0xFF, 0, 0, 0, 0, 0);
        s.sk.f118 = 0;
        (s.mp.cur, s.mp.slots) = (0, [0, 1, 2]);
        for q in &mut s.mp.poses {
            q.frame = -1;
        }
    }
    // 0x23BC60: the effects' slots
    for e in &mut f.effects {
        (e.on, e.kind, e.start) = (0, 0, 0);
    }
    doa2::replay::reset(f);
}

/// 0x28D820: player `p`'s move (+0x2C) starts: the motion clock restarts, 0x28E800 points the script at the move's,
/// and the frames the move's start is drawn out over (slow frames [64F1A0 + 2p], counted by the mode [64F318 + p])
/// by the move, the action and the action before.
pub fn set(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    (sc.f3b0, sc.f3b8) = (sc.e440, sc.f1f0);
    (sc.m8, sc.m2c, sc.f318, sc.m0, sc.m4, sc.mc, sc.m10, sc.m30) = (1.0, 0, 0, 1.0, 1.0, 1, 1, 0);
    (sc.m14, sc.m1c, sc.m18, sc.m20, sc.m22, sc.f160) = (1, 1, 1, 0, 0, 0);
    script_set(f, d, c, p);
    let sc = &mut f.sides[p].sc;
    (sc.f260, sc.f3c0) = (0, 0);
    let n = waits(f, c, p);
    let (f0d2, foe, slow_fall) = (f.f0d2, f.sides[p ^ 1].chr, doa2::action::slow_fall(f));
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    sc.f1a0 = n as u16;
    if f0d2 != 0 {
        (sc.f1a0, sc.f220, sc.f380) = (0, 0, 0);
    }
    if sc.f220 == 0 && sc.f1a0 != 0 {
        sc.f338 = sc.f210 as u16;
        let n = sc.f1a0 as i16;
        sc.f160 = u8::from(n >= 0);
        if n < 0 {
            sc.f1a0 = n.wrapping_neg() as u16;
        }
        sc.f210 = sc.f210.wrapping_add(sc.f1a0 as i16).wrapping_sub(1);
        if s.action == 3 && sc.f2e0 == 3 {
            sc.f210 = 9;
        }
        (sc.f328, sc.f318) = (sc.f210 as u16, 2);
    }
    sc.f378 = 0;
    if sc.f380 != 0 {
        (sc.f1a0, sc.f378, sc.f368, sc.f380) = (sc.f380, sc.f370, sc.f370, 0);
    }
    let (chr, state, action, foe) = (s.chr, s.state, s.action, foe);
    // slow frames by kind: (frames [64F1A0], the frame [64F210] / [64F328] the waits run to, the count mode)
    let slow = |sc: &mut script::Script, n: u16, at: i16, mode: u8| {
        (sc.f338, sc.f328, sc.f318, sc.f160, sc.f1a0) = (sc.f210 as u16, at as u16, mode, 1, n);
        sc.f210 = at;
    };
    if chr == 4 && action == 0xE4 && state == 0 && (0xE9..=0xEB).contains(&sc.f2e0) {
        let at = sc.f210;
        slow(sc, 7, at, 2);
    }
    // a tumble off a danger zone's edge (state 9, 0x200..0x203) that the stage drags out (0x2BC0B0): 10 slow frames
    // counted from [64F210] (mode 1), [64F1C8] 1 turned from the way [64F1C0], the root's step's y dropped from the
    // drawn pose (0x28E688)
    if state == 9 && (0x200..=0x203).contains(&action) && slow_fall {
        (sc.f328, sc.f338, sc.f318, sc.f160) = (sc.f210 as u16, sc.f210 as u16, 1, 1);
        if (s.b14.wrapping_sub(u32::from(sc.f1c0)) & 0xFFFF).wrapping_sub(0x4001) < 0x7FFF {
            sc.f1c8 = 1;
        }
        let mp = &mut s.mp;
        let y = mp.delta[1];
        let pose = &mut mp.poses[usize::from(mp.cur) % 3];
        pose.root[1] = 0.0;
        mp.delta[1] = 0.0;
        for l in &mut pose.limbs {
            l.pos[1] -= y;
        }
        (sc.f330, sc.f1a0) = (10, 10);
    }
    if state == 0xD && (0x12..=0x13).contains(&action) {
        slow(sc, 3, 4, 2);
    }
    // 0x2C6088: the foe's character's action + 1
    if state == 0xA && c.script.action_2c6088.get(usize::from(foe)).is_some_and(|&a| action == a.wrapping_add(1)) {
        let k = c.script.slow_frames.get(usize::from(foe)).copied().unwrap_or(0);
        (sc.f320, sc.f160, sc.f340, sc.f1a0, sc.f330) = (sc.f1d0, 1, k.into(), k.into(), k.into());
        (sc.f338, sc.f328, sc.f318) = (sc.f210 as u16, sc.f210 as u16, 1);
        sc.f210 = sc.f210.wrapping_add((f32::from(k) * sc.f1d0 - 1.0) as i32 as i16);
    }
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    if state == 3 && (0xA4..=0xA5).contains(&action) {
        slow(sc, 2, 3, 2);
        sc.m22 = -2;
    }
    if state == 0xD && action == 0xD1 {
        slow(sc, 0xA, 0xB, 2);
    }
    if sc.f2e8 != 4 && state == 4 && sc.fcb0 == 0 {
        (sc.x2fe38, sc.x2fe3a) = (0xA, 1);
    }
    if let Some(t) = f.trails.get_mut(p).filter(|t| t.b12 != 0) {
        if [4, 6, 0xA, 0xB].contains(&state) && t.h10 != 0 {
            (s.sc.f1a0, s.sc.f160) = (5, 1);
        } else {
            t.b12 = 0;
        }
        s.sc.f138 = 0;
    }
    let sc = &mut s.sc;
    if s.b3b == 3 && sc.f138 == 3 {
        f.f35b = 1;
        s.b3a = sc.f130 as u8 as i8;
        if sc.f128 == 1 {
            sc.f1c8 = 1;
        }
    }
    (s.b3b, sc.f138, sc.f128) = (0, 0, 0);
    if state == 0 && (action == 0 || action == 0xA) && sc.f308 != 0 {
        sc.f1a0 = if sc.f308 == 1 { 7 } else { 0xE };
    }
    if state == 1 {
        if sc.f2e0 == 0x31 && (action == 0x30 || action == 0x38) {
            let at = sc.f3b8 as i16;
            slow(sc, 3, at.wrapping_add(3), 4);
            sc.f338 = at as u16;
        } else if (0x30..=0x32).contains(&action) || action == 0x38 {
            slow(sc, 3, 4, 4);
        }
    }
    // 0x28F438: from neutral into a step, a move or states 5 / 0xE / 0x10 the move's frame data says the frames
    if sc.f2e8 == 0 && ((2..=3).contains(&state) || [5, 0xE, 0x10].contains(&state)) {
        sc.f338 = sc.f210 as u16;
        f.f35a = 1;
        Ac { f, d, c }.frames_of(action, p);
        let at = if f.e51[3] == 0 { 1 } else { f.e51[3] as i16 };
        let sc = &mut f.sides[p].sc;
        sc.f210 = at;
        (sc.f1a0, sc.f328, sc.f318, sc.f160) = ((at as u16).wrapping_sub(sc.f338), at as u16, 2, 1);
        if (0xC8..=0xC9).contains(&sc.f2e0) {
            sc.f1c8 = 1;
        }
    }
}

/// 0x28E800: the move's script and its header; the move's flags in the player struct and the gp block cleared.
fn script_set(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let (e4e2, e4e4) = (f.e4e2, f.e4e4);
    let s = &mut f.sides[p];
    (s.sc.f340, s.sc.f0d8) = (0, 0);
    // 0x28EF58: a reaction stops the player's sounds
    if (e4e2 == 0 || usize::from(e4e4) != p ^ 1) && ((8..=0xB).contains(&s.state) || s.state == 0xF) {
        // shortcut: 0x2B0F28 stops the sound engine's voices; the sound phase adds it
        (s.sc.s4, s.sc.e590, s.sc.f0f8) = (1, 0, 0);
    }
    clear(f, p);
    hit_parts(f, d, c, p);
    let foe = f.sides[p ^ 1].b18;
    let s = &mut f.sides[p];
    s.sc.f218 = 0;
    (s.b39, s.b48, s.b49, s.b65, s.b56, s.b4b, s.b35, s.b36, s.b63) = (0, 0, 0, 0, 0, 0, 0, 0, 0);
    s.b4a = u8::from(s.state == 0xC || s.state == 0xF || (s.state == 9 && (0x1DC..0x1FD).contains(&s.action)));
    let sc = &mut s.sc;
    (sc.f3e8, sc.f3f0, sc.f1d8) = ([0; 2], [0; 2], 0);
    let bin = if s.b2c >= 0x2000 {
        2
    } else if s.b32 == 1 {
        (p ^ 1) as u8
    } else {
        p as u8
    };
    sc.at = At { bin, id: s.b2c & 0x3FF, word: 0 };
    let w = |sc: &script::Script, k| script::word(d, c, sc.at, k);
    if w(sc, 0) == 0x6666 {
        sc.at.word = 1;
    }
    (sc.f228, sc.f220, sc.f238) = (sc.f220, 0, 0.0);
    let (mut header, mut guard) = (false, false);
    match w(sc, 0) {
        0 => {
            (sc.f200, sc.m10, sc.f210) = (w(sc, 1) as u16, w(sc, 2).into(), w(sc, 2));
            sc.at.word += 3;
        }
        0x1E => {
            (sc.f200, sc.m10, sc.f210) = (w(sc, 2) as u16, w(sc, 3).into(), w(sc, 3));
            sc.at.word += 4;
            header = true;
        }
        0x7777 => {
            sc.f200 = w(sc, 2) as u16;
            sc.at.word += 4;
            guard = true;
        }
        _ => {}
    }
    if guard {
        s.sc.f220 = guard_kind(s);
    }
    s.b3c = 0;
    if s.state == 0 && matches!((s.action, s.b34), (0xC6 | 0xC8, 1) | (0xC7 | 0xC9, 0)) {
        s.sc.f220 = guard_kind(s);
    }
    let sc = &mut s.sc;
    if !header {
        sc.e440 = if s.b3a != 0 { -1 } else { 1 };
    } else {
        if f.e3c8 != 0 && sc.f3e0[2] != 0 {
            s.b3a ^= 1;
        }
        sc.e440 = sc.f3b0;
    }
    let sc = &mut s.sc;
    sc.f3e0[2] = 0;
    // shortcut: with [64E4E1] 2 / 4 character 0's voice (0x23BE28 / 0x23BEB0 / 0x29CAA0) is the sound phase's
    sc.f140 = 0;
    if s.chr == 5 && s.b2c == 0x101 && s.b32 == 0 {
        (sc.f140, sc.f148) = (1, foe as u16);
        s.b14 = s.b14.wrapping_add(0x8000);
    }
    if s.state == 3 && (0xA4..=0xA5).contains(&s.action) {
        // shortcut: the actions before past the table (0x40..0x67) turn by 0
        let t = c.script.turns_a4.get(usize::from(s.sc.f2e0.wrapping_sub(0x40))).copied().unwrap_or(0);
        let t = if s.sc.e440 == 1 { u32::from(t) } else { u32::from(t).wrapping_neg() };
        turn_pose(&mut s.mp, t as i32);
        s.b14 = s.b14.wrapping_add(t);
    }
    (s.b18, s.b1c) = (s.b14, s.b14);
}

/// 0x28F0F0: the gp block's move flags cleared (Tengu's [64E258 / 260] by op 0x53's 0, 0x14).
fn clear(f: &mut Fight, p: usize) {
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    sc.f358 = 1;
    let keep = s.state == 0 && ([0, 0xA, 2, 0xC, 0xC6, 0xC7].contains(&s.action) || ((s.chr == 4 || s.chr == 7) && s.action == 0xE4));
    if !keep {
        (sc.f368, sc.f380) = (0, 0);
    }
    if s.state == 0xC || s.state == 0 {
        f.trails.iter_mut().for_each(|t| t.b12 = 0);
    }
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    (sc.x2fe3a, sc.f300, sc.f398, sc.f360, sc.f3a0, sc.f388, sc.f160) = (0, [0; 2], 0, 0xFFFF, 0, 0, 0);
    (sc.f2c8, sc.f2f0, sc.f2f8, sc.f2a0, sc.f178, sc.f100, sc.f108, sc.f2b8, sc.f2a8) = (1.0, 0, 0, 0.0, 0, 0, 0, 0, 0);
    (sc.f258, sc.f240, sc.f350, sc.f288, sc.f390, sc.f2c0, sc.f2d0) = (0, 0, 0, 0, 0, 0, 0.0);
    if sc.f0f8 == 0 {
        // the voice request 0x23B090 (p, 0)
        sc.f310 = 0;
        s.voice(0);
    }
    if s.chr == 0x11 && (s.state != 0 || !(0x15..0x30).contains(&s.action)) {
        script::op_53(f, p, 0, 0x14);
    }
    // 0x28F280: both hands back (0x23B738)
    doa2::face::hand_ask(f, p, 2, 0, -1);
}

/// 0x291BF0: the hit parts a move starts with (0x291E80's list by the state, the action and the character).
fn hit_parts(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let s = f.sides[p];
    // the character's list in table `t` (0x52CD68 + 0x20 t)
    let by_chr = |t: usize| c.script.start_hit_parts.get(t).and_then(|v| v.get(usize::from(s.chr))).map_or(-1, |&k| i16::from(k));
    let k = match s.state {
        0 => by_chr(0),
        0xC => 0x3F + i16::from(s.b35 != 0),
        0xD if (0x40..0x68).contains(&s.action) => by_chr(2),
        9 => {
            // 0x2C0860: the move ends in neutral / crouching (0x5B1A18 by 0x2C35F0's index)
            let i = usize::from(Ac { f, d, c }.end_index(p));
            let ends = c.fight.move_ends.get(i).is_some_and(|&(r, a)| r == 0 && (a == 0 || a == 0xA));
            by_chr(if ends { 1 } else { 3 })
        }
        5 if (0x6A..0x76).contains(&s.action) => by_chr(0),
        8 if (0x38..=0x39).contains(&s.action) => 0x3C,
        3 if s.action == 0xA5 => 1,
        _ => by_chr(1),
    };
    let s = &mut f.sides[p];
    s.e310 = u8::from(k == 0);
    script::hit_parts(&mut s.sc.hp20, c.script.hit_parts_20.get(usize::from(k as u16)));
    s.sc.f3a8 = 0;
}

/// 0x28E6E8: in neutral, the guard's kind (1, or 2: 0xC6 / 0xC8 and the actions 0xD..0xF) and the frames it turns
/// over ([64F230 + 2p], by [64F228]'s kind and [64F1F0] before the set); 0 elsewhere.
fn guard_kind(s: &mut doa2::commands::Side) -> u8 {
    if s.state != 0 {
        return 0;
    }
    let sc = &mut s.sc;
    (sc.f210, sc.f380) = (0xA, 0);
    let kind = match s.action {
        0xC6 | 0xC8 => {
            sc.f210 = 1;
            2
        }
        0xC7 | 0xC9 => {
            sc.f210 = 1;
            1
        }
        a if a.wrapping_sub(0xD) <= 2 => 2,
        _ => 1,
    };
    let n = if sc.f3b8 < 0xB { sc.f3b8 as i16 } else { 0xA };
    sc.f230 = if sc.f228 == 0 {
        0xA
    } else if sc.f228 == kind {
        if n > 0 {
            0xB - n
        } else {
            0
        }
    } else if n > 0 {
        n
    } else {
        0xA
    } as u16;
    kind
}

/// 0x28F4B0: the slow frames of the move's start (negative: [64F160] stays 0); with a guard's turn [64F220] its
/// frames [64F230] (count mode 3).
fn waits(f: &mut Fight, c: &Common, p: usize) -> i16 {
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    if sc.f220 != 0 {
        if sc.f230 != 0 {
            (sc.f338, sc.f328, sc.f318, sc.f160) = (0xBu16.wrapping_sub(sc.f230), sc.f210 as u16, 3, 1);
        }
        return sc.f230 as i16;
    }
    let (was, was_state, a, state) = (sc.f2e0, sc.f2e8, s.action, s.state);
    if state == 0 {
        if was_state == 0 {
            return neutral_waits(s, c);
        }
        if was_state == 7 {
            return 7;
        }
        if (0xC6..=0xC7).contains(&a) && sc.f380 == 0 {
            return 5;
        }
        if was_state == 0xD && (0x40..0x68).contains(&was) && a.wrapping_sub(0x1D) < 8 {
            return 7;
        }
        if was_state == 1 && ((0x30..=0x31).contains(&was) || was == 0x38) && a.wrapping_sub(0x1D) < 8 {
            return 3;
        }
    }
    match (s.chr, state, a) {
        (0xD, 0xD, 0xEA) | (7, 0xD, 0xF1) => 5,
        (7, 0xD, 0xF5) | (9, 0xD, 0xE8) => 3,
        _ => 0,
    }
}

/// 0x28F4B0 from neutral to neutral: by the action before `was` and the action.
fn neutral_waits(s: &doa2::commands::Side, c: &Common) -> i16 {
    let (was, a) = (s.sc.f2e0, s.action);
    if was == 0xA6 {
        return 4;
    }
    match a {
        0xC6 => return if was.wrapping_sub(0x25) < 8 { 3 } else { 5 },
        0xC7 => return 5,
        0xC8 => return 3,
        _ => {}
    }
    if (0xC6..=0xC7).contains(&was) {
        return 5;
    }
    // one of the two is action `x`: (only the action, only the one before) -> the frames
    let one = |x: u16| (a == x) != (was == x);
    if s.chr == 0xD && ((a == 0xE2 && was == 0xE2) || one(0xE7)) {
        return 3;
    }
    if s.chr == 7 {
        if (a == 0xED && was == 0xED) || one(0xF2) {
            return 3;
        }
        if one(0xE9) {
            return if a == 0xE9 { 3 } else { 7 };
        }
        if one(0xEA) {
            return 3;
        }
    }
    if a.wrapping_sub(0x1D) < 8 {
        return 3;
    }
    if a.wrapping_sub(0x15) < 8 {
        if was == a + 8 {
            return 0;
        }
        if a != was {
            return 3;
        }
    }
    if a.wrapping_sub(0x25) < 8 || was.wrapping_sub(0x25) < 8 {
        return 7;
    }
    if one(0x14) {
        return 3;
    }
    if was < 0x12 && a < 0x12 {
        return c.script.start_waits.get(usize::from(was)).and_then(|r| r.get(usize::from(a))).map_or(0, |&n| i16::from(n));
    }
    0
}

/// 0x2930B8 (the motion task's while slow frames [64F1A0] run): the motion's time [64F3D0] goes on by the game speed
/// [64E3CC] (by the player's speed +0x10 in a guard's turn, its fraction kept in [64F238]); per whole step passed the
/// wait step runs (crate::dead_or_alive::doa2::script::step) while the slow frames last.
pub fn steps(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let speed = f.e3cc;
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    let mut n = if sc.f220 != 0 {
        let k = s.f10 * speed;
        sc.f3d0 += k;
        let x = k + sc.f238;
        // 0x371AA8: the fraction
        sc.f238 = x - (x as i32) as f32;
        (x + 0.5) as i32
    } else {
        let was = sc.f3d0 as i32;
        // [64B430]: 1e-5
        sc.f3d0 += speed + f32::from_bits(0x3727_C5AC);
        (sc.f3d0 as i32).wrapping_sub(was)
    };
    while n > 0 && f.sides[p].sc.f1a0 as i16 > 0 {
        script::step(f, d, c, p);
        n -= 1;
    }
    steps_pose(&mut f.sides[p]);
}

/// 0x2931E8: the slow frames' pose, the cache's two newest blended by [64F3D0] / [64F3C8] into its oldest, and the
/// root's step from 0x52FEC0 (z held by op 0x45's planted limb [64F368]).
fn steps_pose(s: &mut doa2::commands::Side) {
    let (sc, mp) = (&s.sc, &mut s.mp);
    let [o, b, a] = mp.slots.map(usize::from);
    mp.poses[o].frame = 0;
    let limb = planted(sc, sc.f368);
    let held = if limb >= 0 { mp.poses[usize::from(mp.cur)].limbs[limb as usize].pos[2] } else { 0.0 };
    mp.cur = o as u8;
    let q = blend(&mp.poses[a], &mp.poses[b], sc.f3d0 / sc.f3c8);
    mp.poses[o] = q;
    (mp.delta[0], mp.from[0], mp.delta[1]) = (q.root[0] - mp.from[0], q.root[0], q.root[1]);
    if limb >= 0 {
        mp.delta[2] = held - q.limbs[limb as usize].pos[2];
    } else {
        (mp.delta[2], mp.from[1]) = (q.root[2] - mp.from[1], q.root[2]);
    }
}

/// 0x28EDA8 + 0x28EEA8 (with a turn of the yaw by `by`): the drawn pose turned back by it about y: the pelvis
/// rotation A, each limb's end and rotation, the hinges' azimuths.
pub(super) fn turn_pose(mp: &mut mot::Play, by: i32) {
    let q = &mut mp.poses[usize::from(mp.cur)];
    let mut y = Mat::IDENTITY;
    y.rot_y(by.wrapping_neg());
    let turned = |[x, ry, z]: [i32; 3]| {
        let mut m = y;
        m.rot_z(z);
        m.rot_y(ry);
        m.rot_x(x);
        euler_turned(&m)
    };
    q.rot[2] = turned(q.rot[2]);
    for l in &mut q.limbs {
        (l.pos, l.rot, l.hinge[1]) = (y.point(l.pos), turned(l.rot), l.hinge[1].wrapping_sub(by));
    }
}

/// 0x297E58: pose `a` blended `t` of the way to `b` (positions straight, rotations through their matrices, hinges
/// through their directions), of no frame.
fn blend(a: &Pose, b: &Pose, t: f32) -> Pose {
    let w = [1.0 - t, t];
    let lerp = |x: [f32; 3], y: [f32; 3]| std::array::from_fn(|k| x[k] * w[0] + y[k] * w[1]);
    let mut q = Pose { root: lerp(a.root, b.root), ..Pose::default() };
    for g in 0..3 {
        q.rot[g] = turn_towards(t, a.rot[g], b.rot[g]);
    }
    for (l, (x, y)) in q.limbs.iter_mut().zip(a.limbs.iter().zip(&b.limbs)) {
        (l.pos, l.rot, l.hinge) = (lerp(x.pos, y.pos), turn_towards(t, x.rot, y.rot), hinge_towards(w, x.hinge, y.hinge));
    }
    q
}

/// 0x2417E8: rotation `a` turned `t` of the way to `b`: the turn between them (the shorter of its two angle triples)
/// scaled, as angles (0..0xFFFF).
fn turn_towards(t: f32, a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    turn_towards_by(t, a, b, None)
}

/// 0x2417E8, or (`by` given) 0x298B00: `b` turned by `by` about y first.
pub(super) fn turn_towards_by(t: f32, a: [i32; 3], b: [i32; 3], by: Option<i32>) -> [i32; 3] {
    let rot = |m: &mut Mat, [x, y, z]: [i32; 3]| {
        m.rot_z(z);
        m.rot_y(y);
        m.rot_x(x);
    };
    let mut ma = Mat::IDENTITY;
    rot(&mut ma, a);
    let mut m = ma.transpose();
    if let Some(by) = by {
        m.rot_y(by);
    }
    rot(&mut m, b);
    let signed = |v: i32| if v > 0x7FFF { v - 0x10000 } else { v };
    let [x, y, z] = m.euler().map(|v| signed(v.into()));
    let alt = [x + 0x8000, 0x8000 - y, z + 0x8000].map(|v| signed(v & 0xFFFF));
    let far = |v: [i32; 3]| v.iter().map(|v| v.abs()).sum::<i32>();
    let d = if far([x, y, z]) > far(alt) { alt } else { [x, y, z] };
    rot(&mut ma, d.map(|v| (v as f32 * t) as i32));
    ma.euler().map(i32::from)
}

/// 0x2981D0: op 0x4D's blend of the drawn pose to its target pose ([64F178] 2: 0x298498 reads the target first),
/// by [64F188] (+= [64F190] per frame, to 1; below 0 it ends), the target turned by how far the pose's heading is
/// from its own ([64F170]); the root's y goes to the target's too.
fn to_target(f: &mut Fight, c: &Common, p: usize, n: i32) {
    let (slow_all, speed) = (f.e3c8, f.e3cc);
    let s = &mut f.sides[p];
    if s.sc.f178 == 2 {
        target(s, c);
        s.sc.f178 = 1;
    }
    if n == 0 && slow_all == 0 {
        return;
    }
    let (sc, mp) = (&mut s.sc, &mut s.mp);
    let q = &mut mp.poses[usize::from(mp.cur)];
    q.frame = 0;
    let by = i32::from(heading(q.rot[2], q.rot[0])) - i32::from(sc.f170);
    let mut t = sc.f188 + sc.f190 * if slow_all != 0 { speed } else { n as f32 };
    if 1.0 < t {
        t = 1.0;
    } else if t < 0.0 {
        (t, sc.f178) = (0.0, 0);
    }
    sc.f188 = t;
    let g = &mp.target;
    // (0x298B00 turns B and C by 0)
    for (r, by) in [(2, by), (0, 0), (1, 0)] {
        q.rot[r] = turn_towards_by(t, q.rot[r], g.rot[r], Some(by));
    }
    for (l, g) in q.limbs.iter_mut().zip(&g.limbs) {
        // 0x298D00, 0x298B00, 0x298980
        l.hinge = hinge_towards([1.0 - t, t], l.hinge, [g.hinge[0], by.wrapping_add(g.hinge[1])]);
        l.rot = turn_towards_by(t, l.rot, g.rot, Some(by));
        let (x, z) = if by != 0 {
            let (c, s) = (cos16(by), sin16(by));
            (c * g.pos[0] + s * g.pos[2], -s * g.pos[0] + c * g.pos[2])
        } else {
            (g.pos[0], g.pos[2])
        };
        let u = 1.0 - t;
        l.pos = [l.pos[0] * u + x * t, l.pos[1] * u + g.pos[1] * t, l.pos[2] * u + z * t];
    }
    mp.delta[1] += (g.root[1] - mp.delta[1]) * t;
}

/// 0x298498: op 0x4D's target pose, the first keys of common motion [64F168] (mirrored when [64E440] is not 1), and
/// its heading.
fn target(s: &mut doa2::commands::Side, c: &Common) {
    let (mf, mirror) = (&c.mot, s.sc.e440 != 1);
    let m = mf.u32(4 * u32::from(s.sc.f168));
    let first = |k: u8| mf.value(mf.track(m, k));
    let angles = |k: u8| -> [i32; 3] { std::array::from_fn(|j| mot::angle(first(k + j as u8))) };
    let g = &mut s.mp.target;
    for (r, k) in [(2, 3), (0, 6), (1, 9)] {
        g.rot[r] = angles(k);
        if mirror {
            (g.rot[r][1], g.rot[r][2]) = (g.rot[r][1].wrapping_neg(), g.rot[r][2].wrapping_neg());
        }
    }
    for (l, t) in g.limbs.iter_mut().zip(LIMB_TRACKS[usize::from(mirror)]) {
        (l.pos, l.rot) = (std::array::from_fn(|j| first(t[0] + j as u8)), angles(t[1]));
        l.hinge = [mot::angle(first(t[2])), mot::angle(first(t[2] + 1))];
        if mirror {
            (l.pos[0], l.rot[1], l.rot[2]) = (-l.pos[0], l.rot[1].wrapping_neg(), l.rot[2].wrapping_neg());
            l.hinge[1] = -(l.hinge[1] & 0xFFFF);
        }
    }
    g.root[1] = first(1);
    s.sc.f170 = heading(g.rot[2], g.rot[0]);
}

/// The heading of a pose with rotations A and B (0x2981D0 / 0x298498): the point 0x52EC60 through B, the offset
/// 0x52EC50 and A; atan2(x, z).
fn heading(a: [i32; 3], b: [i32; 3]) -> u16 {
    let mut m = Mat::IDENTITY;
    let rot = |m: &mut Mat, [x, y, z]: [i32; 3]| {
        m.rot_z(z);
        m.rot_y(y);
        m.rot_x(x);
    };
    rot(&mut m, a);
    // 0x52EC50 (0, 0.2058, 0), 0x52EC60 (0, 0.2921, -0.024)
    m.translate([0.0, f32::from_bits(0x3E52_BD3C), 0.0]);
    rot(&mut m, b);
    let v = m.point([0.0, f32::from_bits(0x3E95_8E22), f32::from_bits(0xBCC4_9BA6)]);
    atan2(v[0], v[2])
}

/// 0x241A70: hinge angles `a` and `b` (elevation, azimuth) weighted `w` through their directions.
pub(super) fn hinge_towards(w: [f32; 2], a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    let dir = |h: [i32; 2], k: f32| {
        let c = cos16(h[0]) * k;
        [c * sin16(h[1]), -sin16(h[0]) * k, c * cos16(h[1])]
    };
    let (u, v) = (dir(a, w[0]), dir(b, w[1]));
    let (x, y, z) = (u[0] + v[0], u[1] + v[1], u[2] + v[2]);
    [atan2(-y, (x * x + z * z).sqrt()).into(), atan2(x, z).into()]
}

/// The limbs' tracks (position, rotation, hinge) by [64E440] (0x52FD68 / 0x52FD78: at -1 the sides swap).
const LIMB_TRACKS: [[[u8; 3]; 4]; 2] = [[[12, 15, 18], [20, 23, 26], [28, 31, 34], [36, 39, 42]], [[20, 23, 26], [12, 15, 18], [36, 39, 42], [28, 31, 34]]];

/// The motion file `file` (crate::dead_or_alive::doa2::mot::Play's).
fn file<'a>(d: [&'a Fighter; 2], c: &'a Common, file: u8) -> &'a Mot {
    match file {
        0 => &d[0].mot,
        1 => &d[1].mot,
        _ => &c.mot,
    }
}

/// 0x29AA40: player `p`'s motion task for a frame: a new move sets its motion and script, the clock goes on, the
/// script runs to the frame, a motion the script asked for starts, then the slow frames or the motion's frames go on
/// and the pose follows.
pub fn frame(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    (f.f35b, f.f35a) = (0, 0);
    if f.sides[p].b3c != 0 || f.sides[p].sc.f288 != 0 {
        set(f, d, c, p);
    } else {
        f.sides[p].sc.m0 += f.e3cc;
    }
    let (speed, slow_all) = (f.e3cc, f.e3c8);
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    if sc.f260 != 0 {
        if sc.f260 as i16 > 0 {
            sc.f260 -= 1;
            // 0x29A570
            if sc.f260 == 0 && sc.f1f0 == 0 {
                script::stop(s);
            }
        }
        return end(s);
    }
    if sc.m10 != 0 {
        (sc.m4, sc.m10) = (sc.m10 as f32, 0);
    } else if sc.f1a0 == 0 && sc.f3c0 == 0 {
        // [64B4A4]: 1e-5
        sc.m4 += sc.m8 * speed * s.f10 * sc.f1d0 + f32::from_bits(0x3727_C5AC);
    }
    let m4 = sc.m4;
    (sc.mc, sc.m24) = (m4 as i32, m4);
    if slow_all != 0 {
        // 0x2C6028: a step, a move or states 5 / 0xE / 0x10 with +0x39 < 2 round at a half, the rest at 0.7 ([64B4A8])
        let half = ([2, 3, 5, 0xE, 0x10].contains(&s.state)) && s.b39 < 2;
        sc.m14 = (m4 + if half { 0.5 } else { 0.7 }) as i32;
    } else {
        sc.m14 = (m4 + 0.5) as i32;
        sc.m24 = sc.m14 as f32;
    }
    if sc.f0d8 as i8 != 0 {
        sc.m14 = sc.m14.wrapping_add(sc.m22.into());
    }
    sc.f3c0 = sc.f1a0;
    if s.b3b == 2 && sc.f138 == 0 {
        s.b3b = 0;
    }
    s.sc.m20 = 0;
    if s.sc.f1a0 != 0 && s.sc.f0d8 as i8 != 0 {
        steps(f, d, c, p);
        return end(&mut f.sides[p]);
    }
    let sc = &f.sides[p].sc;
    if !(sc.f208 == -1 && sc.f2d8 == 0 && sc.f0d8 as i8 != 0) {
        script::start(f, d, c, p);
    }
    let sc = &mut f.sides[p].sc;
    if sc.f388 > 0 && sc.f1f0 as i16 == -2 && sc.f200 == 0xFFFF {
        (sc.f210, sc.f200) = (sc.f388, sc.f1f8);
    }
    if sc.f200 != 0xFFFF {
        if sc.f318 == 0 {
            script::catch_up(f, d, c, p);
        }
        let m = f.sides[p].sc.f200;
        start(f, d, c, p, m);
    }
    script::commit(&mut f.sides[p]);
    if f.sides[p].sc.f1a0 != 0 {
        slow(f, d, c, p);
        steps(f, d, c, p);
    } else if f.sides[p].sc.f388 != -3 {
        motion_end(f, d, c, p);
    }
    end(&mut f.sides[p]);
}

/// 0x292DD0 (after both motion frames): unless a script chose them (op 0x34, [64F3A8]), each player's hurt parts
/// (0x292630: op 0x34's lists) by its state: 0 the stance's (neutral 0 / crouch 0xA) 0 else 5; 1 / 5 / 7 5 (stepping
/// 0x39..0x3F / 0xA0..0xA3) or 2; 2 / 3 / 0x10 2 when +0x4B is 3, else 1 (5 when free (+0x39 2, nothing next) and the
/// foe's +0x4B is not 3); 8 / 9 8 on a move that ends in neutral / crouch (0x2C0860), else 4; 0xC 3; 0xE 1 with +0x4B
/// 0; else 4; then +0x4B 3 with test 0xC (0x2BDED8) 4.
pub fn hurt_parts(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    for p in 0..2 {
        let (s, foe) = (f.sides[p], f.sides[p ^ 1]);
        if s.sc.f3a8 != 0 {
            continue;
        }
        let a = s.action;
        let k = match s.state {
            0 if a == 0 || a == 0xA => 0,
            0 | 5 | 7 => 5,
            1 if (0x39..0x40).contains(&a) || (0xA0..0xA4).contains(&a) => 5,
            1 => 2,
            2 | 3 | 0x10 if s.b4b == 3 => 2,
            2 | 3 | 0x10 if s.b39 != 2 || s.next != doa2::commands::NONE || foe.b4b == 3 => 1,
            2 | 3 | 0x10 => 5,
            8 | 9 => {
                let ac = Ac { f: &mut *f, d, c };
                let (ret, to) = c.fight.move_ends.get(usize::from(ac.end_index(p))).copied().unwrap_or_default();
                if ret == 0 && (to == 0 || to == 0xA) {
                    8
                } else {
                    4
                }
            }
            0xC => 3,
            0xE if s.b4b == 0 => 1,
            _ => 4,
        };
        script::hit_parts(&mut f.sides[p].sc.hp34, c.script.hit_parts_34.get(k));
        if s.b4b == 3 && (Ac { f: &mut *f, d, c }).test(p, 0xC) {
            script::hit_parts(&mut f.sides[p].sc.hp34, c.script.hit_parts_34.get(4));
        }
    }
}

/// 0x29A948: the motion task's frame end (unless [64E452]): per player [64E590] and [64F0F8] count down, the motion's
/// end 0x294258, [64F1C0] keeps +0x14; [64F0D1] counts to 0x40; then [64F0D2] = 0. Before them with [64E4E1] below 3
/// the replay's record (0x29BDA0). shortcut: [652E1C] is not kept
pub fn task_end(f: &mut Fight, c: &Common) {
    if f.e452 == 0 {
        if f.e4e1 < 3 {
            for p in 0..2 {
                doa2::replay::record(f, p);
            }
        }
        for p in 0..2 {
            let sc = &mut f.sides[p].sc;
            (sc.e590, sc.f0f8) = (sc.e590.saturating_sub(1), sc.f0f8.saturating_sub(1));
            frame_end(f, c, p);
            f.sides[p].sc.f1c0 = f.sides[p].b14 as u16;
        }
        if f.f0d1 < 0x40 {
            f.f0d1 += 1;
        }
    }
    f.f0d2 = 0;
}

/// 0x294258: player `p`'s motion at the frame's end: the turn its end takes (0x294340, not in the K.O.'s phases 3 / 4
/// unless..), which way up it lies (0x294968), [64F0D8] = 1, the action and state kept.
fn frame_end(f: &mut Fight, c: &Common, p: usize) {
    let sc = &mut f.sides[p].sc;
    (sc.f1c8, sc.f308, sc.f280) = (0, 0, 0);
    if (f.e4e1 < 3 && f.e4e0 != 2 && f.e4e0 != 3) || (f.e4e1 == 4 && !doa2::skeleton::story_hold(f, p)) {
        end_turn(f, c, p);
    }
    let s = &mut f.sides[p];
    // 0x294968: face up (+0x35 0) when the pelvis's z axis is above the pelvis
    s.b35 = u8::from(!(0.0 < s.sk.fwd[1] - s.sk.joints[2][1]));
    (s.sc.f0d8, s.sc.f2e0, s.sc.f2e8) = (1, s.action, s.state);
}

/// 0x294340: when a motion has ended ([64F1F0] 0, [64F248] 0) in a fight phase that draws ([64E4DF] 1 / 2), not in
/// guard: its kind of end (a stance, lying face up / down, ...) and the yaw: by the script's turn [64F360] in degrees
/// (then once more by it, the pose turned back), or from the drawn body (bones 3 -> 9) less the kind's turn
/// (common.json end_turns); [64F248] = 1; a half turn or more sets [64F1C8].
fn end_turn(f: &mut Fight, c: &Common, p: usize) {
    let (ef60, ef62, e4df) = (f.ef60, f.ef62, f.e4df);
    let s = &mut f.sides[p];
    let sc = &s.sc;
    if sc.f258 >= 3 || sc.f2b8 != 0 || s.state == 7 || (ef60 != 0 && ef62 == 0) || e4df == 0 || e4df == 3 || sc.f1f0 != 0 || sc.f248 != 0 {
        return;
    }
    let up = |a: u16, b: u16| if s.b35 == 0 { a } else { b };
    let mut kind: u16 = if s.chr == 7 && s.state == 0 && (0xE4..0xF0).contains(&s.action) && s.action != 0xED {
        6
    } else if sc.f258 == 2 || sc.f178 as i8 != 0 {
        up(8, 9)
    } else if s.state == 0 && s.action == 0xC8 {
        0xA
    } else if s.state == 0 && (s.action == 0xC9 || (s.chr == 7 && s.action == 0xF1)) {
        0xB
    } else if sc.f258 == 0 {
        u16::from(s.b34 != 0)
    } else if sc.f110 as i8 != 0 {
        up(4, 5)
    } else {
        up(2, 3)
    };
    let fix = |v: i16| (f64::from(v) * 65536.0 / 360.0) as i32;
    let turn = s.sc.f360 as i16;
    let yaw = if turn != -1 {
        let by = fix(turn);
        s.b14.wrapping_add_signed(if s.sc.e440 == 1 { by } else { -by })
    } else {
        let thrown = stance_kind(s, kind) != 0;
        let t = if thrown { &c.end_turns_thrown } else { c.end_turns.get(usize::from(s.chr)).unwrap_or(&[0; 12]) };
        kind = t.get(usize::from(kind)).copied().unwrap_or(0);
        let [a, b] = [s.sk.joints[3], s.sk.joints[9]];
        if s.b3a == 0 {
            u32::from(atan2(-(a[2] - b[2]), a[0] - b[0])).wrapping_sub(kind.into())
        } else {
            u32::from(atan2(-(b[2] - a[2]), b[0] - a[0])).wrapping_add(kind.into())
        }
    };
    (s.b14, s.b18, s.b1c, s.sc.f248) = (yaw, yaw, yaw, 1);
    let half = ((yaw.wrapping_sub(u32::from(s.sc.f1c0)) & 0xFFFF).wrapping_sub(0x31C8)) <= 0x9C6F;
    if turn == -1 {
        if half {
            s.sc.f1c8 = 1;
        }
        return;
    }
    if half && turn == 0xB4 {
        s.sc.f1c8 = 1;
    }
    if s.sc.f380 == 0 {
        stance_kind(s, kind);
        return;
    }
    if turn == 0 || turn == 0xB4 {
        return;
    }
    let by = if s.sc.e440 == 1 { fix(turn) } else { fix(turn).wrapping_neg() & 0xFFFF };
    s.sk.kept_yaw = s.sk.kept_yaw.wrapping_add(by);
    turn_pose(&mut s.mp, by);
}

/// 0x294888: [64F308] by the state (3: actions 0xA4 / 0xA5; holds 4 / 6 / 10 / 11 thrown (+0x32) with `kind` < 2;
/// 7 / 9 / 15 the same on action 0x25D; 8 `kind` < 2; 0xD 1 on 0xB1, 2 on 0x40..0x67).
fn stance_kind(s: &mut doa2::commands::Side, kind: u16) -> u8 {
    let a = s.action;
    let k = match s.state {
        3 => u8::from((0xA4..=0xA5).contains(&a)),
        4 | 6 | 10 | 11 => u8::from(s.b32 == 1 && kind < 2),
        7 | 9 | 15 => u8::from(a == 0x25D && kind < 2 && s.b32 == 1),
        8 => u8::from(kind < 2),
        13 if a == 0xB1 => 1,
        13 if (0x40..0x68).contains(&a) => 2,
        _ => 0,
    };
    s.sc.f308 = k as i8;
    k
}

/// The motion task's end: unless [64F2F0] with [64F0D8], [64F1A8] keeps the yaw.
fn end(s: &mut doa2::commands::Side) {
    if s.sc.f2f0 == 0 || s.sc.f0d8 as i8 == 0 {
        s.sc.f1a8 = s.b14;
    }
}

/// 0x298F00: player `p` starts motion `m`: from its own motion file (the foe's when thrown, +0x32), the common one for
/// motions or moves >= 0x2000; then 0x299020: the curves start, the clock at the motion's first frame [64F210], the
/// root's x / z there (0x298E30) to step from.
pub fn start(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize, m: u16) {
    let s = &mut f.sides[p];
    s.sc.f1f8 = m;
    let fl = if s.b2c >= 0x2000 || m >= 0x2000 {
        2
    } else if s.b32 == 1 {
        (p ^ 1) as u8
    } else {
        p as u8
    };
    s.b55 = 0;
    if s.sc.f250 != 0 {
        (s.sc.f250, s.b34) = (0, 1);
    } else if s.action != 0xC7 {
        s.b34 = 0;
    }
    (s.sc.e438, s.sc.f248, s.sc.f200) = (0, 0, 0xFFFF);
    let mf = file(d, c, fl);
    let at = mf.motion(m);
    let sc = &mut s.sc;
    sc.f120 = 0;
    sc.f1f0 = if sc.f318 != 0 { 1 } else { sc.f210 as u16 };
    let mp = &mut s.mp;
    mp.file = fl;
    mp.poses.iter_mut().for_each(|q| q.frame = 0);
    mp.root.iter_mut().zip(0..).for_each(|(k, t)| k.start(mf.track(at, t)));
    for (g, k) in [(2, 3), (0, 6), (1, 9)] {
        mot::start_rotation(&mut mp.rot[g], mf, at, k);
    }
    for (i, t) in LIMB_TRACKS[usize::from(sc.e440 != 1)].iter().enumerate() {
        mp.limb_pos[i].iter_mut().zip(t[0]..).for_each(|(k, t)| k.start(mf.track(at, t)));
        mot::start_rotation(&mut mp.limb_rot[i], mf, at, t[1]);
        mp.hinge[i].iter_mut().zip(t[2]..).for_each(|(k, t)| k.start(mf.track(at, t)));
    }
    let n = sc.f210;
    let x = f32::from(n);
    (sc.m4, sc.m24, sc.f1e8, sc.mc, sc.f1e0) = (x, x, n as u16, n.into(), x);
    if sc.f318 >= 2 && sc.f338 as i16 >= 3 {
        root_at(mp, mf, sc.e440, sc.f338 as i16);
        mp.last = mp.from;
    } else if n >= 2 {
        root_at(mp, mf, sc.e440, n);
        (mp.last, mp.from) = (mp.from, [0.0; 2]);
    } else {
        (mp.from, mp.last) = ([0.0; 2], [0.0; 2]);
    }
    sc.f210 = 1;
}

/// 0x298E30: the root's x / z at frame `n` - 1 into 0x52FEC0 (x turned with [64E440]).
fn root_at(mp: &mut mot::Play, m: &Mot, e440: i16, n: i16) {
    let t = i32::from(n) - 1;
    mp.root[0].go(m, t);
    mp.root[2].go(m, t);
    mp.from = [mp.root[0].value(t as f32), mp.root[2].value(t as f32)];
    if e440 != 1 {
        mp.from[0] = -mp.from[0];
    }
}

/// 0x298000: pose `k` of player `p` at frame `t` from the curves (turned with [64E440]: x, the rotations' y / z, the
/// second hinge angle negated).
fn pose_at(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize, k: usize, t: i32) {
    let s = &mut f.sides[p];
    let (mp, turn) = (&mut s.mp, s.sc.e440 != 1);
    let m = file(d, c, mp.file);
    let mut q = Pose { frame: t, ..Pose::default() };
    q.root = mot::position(&mut mp.root, m, t);
    for (r, g) in q.rot.iter_mut().zip(&mut mp.rot) {
        *r = mot::rotation(g, m, t);
    }
    for (i, l) in q.limbs.iter_mut().enumerate() {
        (l.pos, l.rot, l.hinge) = (mot::position(&mut mp.limb_pos[i], m, t), mot::rotation(&mut mp.limb_rot[i], m, t), mot::hinge(&mut mp.hinge[i], m, t));
    }
    if turn {
        q.root[0] = -q.root[0];
        for r in &mut q.rot {
            (r[1], r[2]) = (r[1].wrapping_neg(), r[2].wrapping_neg());
        }
        for l in &mut q.limbs {
            (l.pos[0], l.rot[1], l.rot[2], l.hinge[1]) = (-l.pos[0], l.rot[1].wrapping_neg(), l.rot[2].wrapping_neg(), l.hinge[1].wrapping_neg());
        }
    }
    s.mp.poses[k] = q;
}

/// 0x297D18: the pose buffer for frame `t` (the cache's newest, then the one before; else the oldest is reused) as
/// the newest.
fn cached(mp: &mut mot::Play, t: i32) -> usize {
    let [a, b, n] = mp.slots;
    if mp.poses[usize::from(n)].frame == t {
        return n.into();
    }
    mp.slots = if mp.poses[usize::from(b)].frame == t { [a, n, b] } else { [b, n, a] };
    mp.slots[2].into()
}

/// 0x297FA8: the pose at frame `t`, evaluated unless cached.
fn pose(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize, t: i32) -> usize {
    let k = cached(&mut f.sides[p].mp, t);
    if f.sides[p].mp.poses[k].frame != t {
        pose_at(f, d, c, p, k, t);
    }
    k
}

/// 0x297750: the motion's frames go on by [64F1D0] * +0x10 * [64E3CC] (one at a time at [64F1F0] 1); [64F2D8] once
/// the frame reaches the script's wait [64F208]; the frames passed.
fn frames(f: &mut Fight, p: usize) -> i32 {
    let speed = f.e3cc;
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    if sc.f1f0 as i16 == 1 {
        sc.f1e0 += speed;
        (sc.f1f0, sc.f1e8) = (sc.f1f0.wrapping_add(1), sc.f1e8.wrapping_add(1));
        return 1;
    }
    sc.f1e0 += sc.f1d0 * s.f10 * speed;
    let t = (sc.f1e0 + 0.5) as i32;
    let mut n = 0;
    while i32::from(sc.f1e8 as i16) < t {
        n += 1;
        (sc.f1f0, sc.f1e8) = (sc.f1f0.wrapping_add(1), sc.f1e8.wrapping_add(1));
        if sc.f208 == sc.f1f0 as i16 {
            sc.f2d8 = 1;
        }
    }
    n
}

/// 0x2974E0: the motion's frames go on and the pose follows; op 0x2F's / 0x40's end ([64F390] 1 ends the motion, 3
/// waits), op 7's ([64F218]: the motion set again) and [64F388]'s (-2: the motion holds).
fn motion_end(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let sc = &f.sides[p].sc;
    if sc.f1f0 != 0 || sc.f390 != 0 {
        let mut n = if sc.f120 != 0x7777 { frames(f, p) } else { 0 };
        let sc = &mut f.sides[p].sc;
        if sc.f390 == 1 {
            (sc.f390, sc.f120, sc.f208) = (0, 0x7777, -1);
            if n == 0 {
                n = 1;
            }
        }
        follow(f, d, c, p);
        if f.sides[p].sc.f178 != 0 {
            to_target(f, c, p, n);
        }
        let slow_all = f.e3c8;
        let s = &mut f.sides[p];
        if s.sc.f110 as i8 == 1 && (slow_all != 0 || n != 0) {
            s.sc.f110 = 2;
        }
        if s.sc.f120 == 0x7777 && s.sc.f208 == -1 {
            script::stop(s);
        }
    }
    let s = &mut f.sides[p];
    let sc = &mut s.sc;
    if sc.f1f0 == 0 {
        if sc.f390 == 3 {
            sc.f1f0 = 0xFFFE;
        } else if sc.f218 != 0 {
            (sc.f288, sc.f1f0, s.b3b, sc.f218) = (1, 1, 0, 0);
        } else if sc.f388 != 0 {
            (sc.f1f0, s.b3b) = (0xFFFE, 0);
        }
    }
    if s.sc.f388 == -2 {
        s.sc.f388 = -3;
    }
    s.f10 = 1.0;
}

/// The limb whose z holds the root ([64F378] / [64F368] `k` 1..4, by [64E440]), -1 none.
fn planted(sc: &script::Script, k: u8) -> i32 {
    match (sc.e440 == 1, k) {
        (true, 1) | (false, 2) => 3,
        (true, 2) | (false, 1) => 2,
        (true, 3) | (false, 4) => 1,
        (true, 4) | (false, 3) => 0,
        _ => -1,
    }
}

/// 0x297890: the pose of the motion's time [64F3D8] (the clock's +0x24), [64F120] 0x7777 once the root's curve ended
/// before it, the root's step into 0x52FEA0 (z held by a planted limb), then 0x297B90.
fn follow(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let s = &mut f.sides[p];
    let (mut limb, mut held) = (-1, 0.0);
    if s.sc.f378 as i8 != 0 && s.sc.f1a0 == 0 {
        limb = planted(&s.sc, s.sc.f378);
        if limb >= 0 {
            held = s.mp.poses[usize::from(s.mp.cur)].limbs[limb as usize].pos[2];
        }
        s.sc.f378 = 0;
    }
    // shortcut: between frames (the slow-motion [64E3C8] or op 0x37's [64F1D8] with a fraction > 0.001) the game
    // blends two poses (0x297D90); lockstep skips it
    let t = s.sc.m24 as i32;
    let k = pose(f, d, c, p, t);
    let slow_all = f.e3c8;
    let s = &mut f.sides[p];
    s.mp.cur = k as u8;
    let t = (s.sc.m24 + if slow_all != 0 { 0.7 } else { 0.5 }) as i32;
    if s.mp.root[0].on == 0 && t >= i32::from(s.mp.root[0].t0) {
        s.sc.f120 = 0x7777;
    }
    let q = s.mp.poses[k];
    let mp = &mut s.mp;
    mp.delta[0] += q.root[0] - mp.last[0];
    mp.delta[1] = q.root[1];
    mp.delta[2] += q.root[2] - mp.last[1];
    mp.last = [q.root[0], q.root[2]];
    if limb >= 0 {
        mp.delta[2] -= q.limbs[limb as usize].pos[2] - held;
    }
    tengu(s, k);
}

/// 0x297B90: Tengu's (character 0x11) feet rise with the root in the air; in his state 2 actions 0xD9 / 0xDA the
/// root steps 0.1 more.
fn tengu(s: &mut doa2::commands::Side, k: usize) {
    if s.chr != 0x11 {
        return;
    }
    if s.b32 != 1 && s.b2c < 0x2000 {
        if s.state == 2 && s.sc.f0d8 as i8 == 0 && (0xD9..=0xDA).contains(&s.action) {
            s.mp.delta[2] += 0.1;
        }
        return;
    }
    let y = s.mp.delta[1];
    let q = &mut s.mp.poses[k];
    for l in &mut q.limbs[2..] {
        let v = l.pos[1];
        // [64B44C] 0x3F970A3E: a hair over 1.18
        if y <= 0.0 || f32::from_bits(0x3F97_0A3E) <= y || v < 0.0 || 0.36 < v {
            continue;
        }
        let a = if 0.18 < v { (0.36 - v) / 0.18 } else { 1.0 };
        let up = if y <= 0.6 { a * y / 0.6 * 0.18 } else { a * 0.18 };
        q.frame = 0;
        l.pos[1] = v + up;
    }
}

/// 0x293980: the slow frames' pose ([64F1A0] counted, the cache turned): a turned or fixed stance, the head's look,
/// then the motion's frame [64F1E8] with the root's x / z moved by the slow frames' step.
fn slow(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let s = &mut f.sides[p];
    let (sc, mp) = (&mut s.sc, &mut s.mp);
    sc.f3c8 = f32::from(sc.f1a0 as i16);
    (sc.f1a0, sc.f3d0) = (sc.f1a0.wrapping_add(1), 0.0);
    let cur = mp.cur;
    if cur == mp.slots[0] {
        mp.slots = [mp.slots[1], mp.slots[2], cur];
    }
    let q = &mut mp.poses[usize::from(cur)];
    if sc.f308 != 0 {
        // 0x2937A8 (in state 0): a fixed stance
        if s.state == 0 {
            let k = if sc.f308 == 2 { 0 } else { 1 + usize::from(s.b34 != 0) };
            if let Some((rot, limbs)) = c.script.stances.get(2 * k + usize::from(sc.e440 != 1)) {
                (q.frame, q.rot[2], q.limbs) = (0, *rot, *limbs);
                if s.chr == 0x11 {
                    for l in &mut q.limbs[2..] {
                        l.pos[1] += c.script.tengu_leg_up;
                    }
                }
            }
        }
    } else if sc.f1c8 != 0 {
        for l in &mut q.limbs {
            (l.pos[0], l.pos[2]) = (-l.pos[0], -l.pos[2]);
            (l.rot[1], l.rot[2], l.hinge[1]) = (l.rot[1].wrapping_add(0x8000), l.rot[2].wrapping_neg(), l.hinge[1].wrapping_add(0x8000));
        }
        (q.rot[2][1], q.rot[2][2]) = (q.rot[2][1].wrapping_add(0x8000), q.rot[2][2].wrapping_neg());
    }
    // 0x295C58: a head that looked (kind 1 / 3) keeps the angles it has on the chest (last frame's bones) as rotation B
    let lk = s.sk.look.kind;
    if sc.f398 as i8 != 3 && !(s.action == 0x8D && s.state == 3 && s.chr == 5) && (lk == 1 || lk == 3) {
        let m = s.sk.bones[1].mul(&s.sk.bones[0].transpose()).0;
        let h = (m[1][2] * m[1][2] + m[2][2] * m[2][2]).abs().sqrt();
        q.rot[1] = [atan2(m[1][2], m[2][2]), atan2(-m[0][2], h), atan2(m[0][1], m[0][0])].map(i32::from);
    }
    (q.root[0], q.root[2]) = (0.0, 0.0);
    let k = usize::from(mp.slots[1]);
    let t = i32::from(sc.f1e8 as i16);
    pose_at(f, d, c, p, k, t);
    let trail = f.trails.get_mut(p).filter(|t| t.b12 != 0).map(|t| {
        t.b12 = 0;
        [f32::from_bits(t.w[0]), f32::from_bits(t.w[2])]
    });
    let s = &mut f.sides[p];
    tengu(s, k);
    let (sc, mp) = (&mut s.sc, &mut s.mp);
    let q = &mut mp.poses[k];
    q.frame = 0;
    mp.slow = match trail {
        Some(v) => v,
        None if sc.f160 != 0 => [q.root[0] - mp.from[0], q.root[2] - mp.from[1]],
        None => [0.0; 2],
    };
    let n = f32::from(sc.f1a0 as i16);
    let r = n / (n + 1.0);
    mp.from = [0.0; 2];
    mp.slow = mp.slow.map(|v| v * r);
    (q.root[0], q.root[2]) = (mp.slow[0], mp.slow[1]);
    sc.f1a0 = sc.f3c8 as i32 as u16;
}
