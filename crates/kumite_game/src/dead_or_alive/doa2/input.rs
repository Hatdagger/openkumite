//! The input task's frame (SLUS_200.71: the loop of the task 0x201598, 0x2016F0..0x2016E8): per side the pad's game
//! buttons into the ring (0x201D34), the per-action bookkeeping the command ops read (frames in the action [64DC48],
//! the action before, the hold / throw windows), the set chooser 0x20CEF0, and last the "frame before" copies. Read op
//! by op from the executable (doa2core RE.md "The input step"); `bNN` / `gNNN` / `eNNN` fields are commands::Side's /
//! Fight's.

use super::chooser::{self, Common, Fighter};
use super::commands::{Fight, NONE};
use crate::dead_or_alive::doa2;

/// One side's game buttons this frame (0x201410: F 1, P 2, K 4, down 0x10, up 0x20, right 0x40, left 0x80, L 0x200):
/// held now, pressed this frame, held a frame before, and the pressure nibbles (0x201490; 0 on a digital pad).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    pub held: u16,
    pub pressed: u16,
    pub before: u16,
    pub mash: u16,
}

impl Pad {
    /// 0x201C04: the game buttons of the pad driver's bits (0x5A5AE0 + 0x2C port: +4 `held`, +0xA `before`; +6 = what
    /// is new) by 0x201410: directions 0x8000..0x1000 by [64DB80], buttons 0x80..1 by the side's config 0x3B5358 +
    /// 0x14 side (the defaults). shortcut: the mash 0x201490 is 0 (ee's pad byte +2 is 0); the other config, the
    /// 0x3B7AB0 sources (0 in VERSUS) are not ported; port with the options / a pressure pad
    pub fn from_pad(held: u16, before: u16) -> Pad {
        const DIRS: [u16; 4] = [0x80, 0x10, 0x40, 0x20];
        const KEYS: [u16; 8] = [1, 3, 4, 2, 7, 0x200, 7, 0x200];
        let b = |pad: u16| (0..4).filter(|i| pad & 0x8000 >> i != 0).fold(0, |v, i| v | DIRS[i]) | (0..8).filter(|i| pad & 0x80 >> i != 0).fold(0, |v, i| v | KEYS[i]);
        Pad { held: b(held), pressed: b(held & !before), before: b(before), mash: 0 }
    }
}

/// 0x202A28 (the input task's, after 0x202830; here before the rest of its frame, which reads what it sets): per side
/// the facing [64DCA8] (forward is left: side ^ [64E45A], ^ 1 when 0x2BEC68 says turned away, except on actions
/// 0x8A..0x8F; not in holds 4 / 6), [64DCA0] (0x2BEC68) and [64DCB0] (+0x1C against the way to the foe: 0 towards,
/// 1 away, 0xFF across; a half turn more when Ryu faces back); flipped while the camera's 0x21EA40 is below 15.
/// shortcut: the camera 0 ([446365]) with +0x7C8 set (else 0x7FFF) is the only one held
pub fn facing(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    for side in 0..2 {
        let mut a = doa2::action::Ac { f: &mut *f, d, c };
        a.f.between();
        let s = a.f.sides[side];
        let mut at = s.b1c.wrapping_add(if side == 0 { 0 } else { 0x8000 }).wrapping_sub(u32::from(a.f.e460));
        if a.faces_back(side) {
            at = at.wrapping_add(0x8000);
        }
        if s.state != 4 && s.state != 6 {
            let away = !(0x8A..0x90).contains(&s.action) && a.side_of(side);
            // within 15 frames of the camera's cut to the other side (0x21EA40: its +0x3C0) the facing stays
            let cut = u8::from(a.f.cam.x3c0 < 0xF);
            a.f.sides[side].facing = side as u8 ^ a.f.e45a ^ u8::from(away) ^ cut;
        }
        let ga0 = u8::from(a.side_of(side));
        let m = &mut f.sides[side];
        m.ga0 = ga0;
        m.gcb0 = if (at.wrapping_add(0x2000) & 0xFFFF) < 0x4000 {
            0
        } else if (at.wrapping_sub(0x6000) & 0xFFFF) < 0x4000 {
            1
        } else {
            0xFF
        };
    }
}

/// A frame of the input task for both sides of `f` (fighter tables `d` by side). The facing [64DCA8], [64DCA0] and
/// [64DCB0] (0x202A28, from the positions) must already be this frame's.
pub fn frame(f: &mut Fight, d: [&Fighter; 2], c: &Common, g: &doa2::ground::Ground, pads: [Pad; 2]) {
    // the sides' resets by [64E34D] / [64E358] (the queue, then the CPU's record 0x203F10 unless [64EF60] /
    // [64DB90]) and [64ED7D] (both records)
    if f.e34d != 0 || f.e358 != 0 {
        for side in 0..2 {
            if (f.e358 | f.e34d) & (side as u8 + 1) != 0 {
                clear(f, side);
                if f.ef60 == 0 && f.db90 == 0 {
                    doa2::cpu::reset(f, d, c, side);
                }
            }
        }
        f.e358 = 0;
    }
    if f.ed7d != 0 {
        for side in 0..2 {
            doa2::cpu::reset(f, d, c, side);
        }
    }
    f.ed7d = 0;
    if f.ee28 == -1 {
        f.ee28 = 0;
    } else if f.ee28 != 0 && (f.ef60 != 0 || f.db90 != 0) {
        // shortcut: 0x203758 (the tag battles' change) is not ported; port with tag
        (f.db8c, f.ee28) = (0, 0);
    }
    if f.cpu[0].0[6] | f.cpu[1].0[6] != 0 {
        f.db8c = f.db8c.wrapping_add(1);
    } else if f.db8c != 0 {
        f.ee28 = -1;
    }
    start(f, d, c);
    doa2::cpu::params(f, c);
    for side in 0..2 {
        let s = f.sides[side];
        if (s.state == 4 || s.state == 6) && s.next != NONE {
            f.sides[side ^ 1].gc38 = 0;
        }
        if s.gd60 == 2 && s.b3b == 0 && s.action == s.gd40 {
            if s.state == 4 || s.state == 6 {
                f.sides[0].gc38 = 0;
                f.sides[1].gc38 = 0;
            }
            f.sides[side].gc40 = 0;
        }
        let m = &mut f.sides[side];
        if m.gd80 != 0 {
            m.gd80 = m.gd80.wrapping_sub(1);
        }
    }
    for (side, pad) in pads.iter().enumerate() {
        let m = &mut f.sides[side];
        (m.held, m.before, m.pressed, m.mash) = (pad.held, pad.before, pad.pressed, pad.mash);
        m.ring.push(pad.held, pad.pressed, pad.before, pad.mash);
        action_changes(f, d, side);
    }
    for side in 0..2 {
        f.sides[side].gda0 = 0;
        f.action = NONE;
        let s = f.sides[side];
        // shortcut: [64EF60] / [64DB90] run 0x203688 instead, phase 0's CPU 0x20CD68 and the demo ([64E2E2] 7 / 0xB)
        // 0x372288; port with them
        if f.ef60 == 0 && f.db90 == 0 && (f.e4e1 < 2 || (f.e4e1 == 2 && usize::from(f.e4e4) == side)) {
            if s.b0 == 1 {
                chooser::choose(f, d, c, side);
            } else if f.e2e2 != 7 && f.e2e2 != 0xB && f.e4e1 != 0 {
                doa2::cpu::choose(f, d, c, g, side);
            }
        }
        let s = f.sides[side];
        if (2..=3).contains(&s.state) && 0xC000 < s.gdb0.wrapping_sub(f.e460).wrapping_add(0x6000) {
            // a sidestep turned more than 90 degrees from where it began
            if s.b0 == 1 {
                clear(f, side);
            }
            f.sides[side].next = NONE;
            f.action = NONE;
        }
        f.sides[side].g70 = f.action;
    }
    // the side in a hold or throw (+0x33 4 / 6) and the other
    let (a2, a3) = match (f.sides[0].state, f.sides[1].state) {
        (4 | 6, _) => (0, 1),
        (_, 4 | 6) => (1, 0),
        _ => (0, 0),
    };
    if f.sides[0].gda0 != f.sides[1].gda0 {
        let k = if f.sides[a2].gda0 == 1 { a3 } else { a2 };
        let m = &mut f.sides[k];
        if i32::from(m.gd98) < i32::from(m.g48) {
            m.gd80 = 0;
        }
        if f.sides[a2].gda0 != 1 {
            f.sides[a3].next = NONE;
        }
    }
    // 0x2034C8: the combo throw text (0x24C180: kind 1 while a side throws, state 4, kind 2 while it holds, 6) on for
    // that side in its window ([64DC38] 1, [64DC48] from [64DD98] - 1 to [64DDA2]) while neither has a next action and
    // its action is not 0x7E; started / ended on a change of [64DDA8 + side]
    let (kind, at) = match (f.sides[0].state, f.sides[1].state) {
        (4, _) => (1, Some(0)),
        (6, _) => (2, Some(0)),
        (_, 4) => (1, Some(1)),
        (_, 6) => (2, Some(1)),
        _ => (0, None),
    };
    let mut on = [0u8; 2];
    if let Some(p) = at {
        let s = &f.sides[p];
        let window = i32::from(s.gd98) - 1 <= i32::from(s.g48) && i32::from(s.g48) <= i32::from(f.dda2);
        if f.sides[0].next == NONE && f.sides[1].next == NONE && s.action != 0x7E && s.gc38 == 1 && window {
            on[p] = 1;
        }
    }
    for p in 0..2 {
        if on[p] != f.msgs.was[p] {
            f.msgs.chain(p, kind, on[p] == 1);
        }
        f.msgs.was[p] = on[p];
    }
    for s in &mut f.sides {
        if s.g70 != NONE {
            (s.g80, s.g98) = (s.g70, 0);
        }
        (s.gd30, s.gd38, s.gd40, s.gd48, s.gd50) = (s.state, s.b39, s.action, s.next, s.health);
        (s.gd58, s.gd60, s.gd68, s.gd70) = (s.b48, s.b3b, s.b34, s.b4b);
        (s.gc68, s.gc60) = (s.gc60, s.gc58);
    }
    (f.dd54, f.dd4c) = (f.e4dc, f.e4e1);
}

/// 0x212548 empties a side's queue.
fn clear(f: &mut Fight, side: usize) {
    let m = &mut f.sides[side];
    (m.queue, m.count) = ([NONE; 4], 0);
}

/// 0x202830: the fight start's countdowns [64DD7A] and [64DD7B]; when input opens again ([64DD4C] set, [64E4E1] 0)
/// the free steps end and, a frame later, the queues empty.
fn start(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    if f.e4dc != f.dd54 && f.e4dc == 1 {
        // shortcut: 0x372268 (survival); port with the modes
        f.dd7a = 0;
        let easy = u32::from(f.e4cc < 2 && f.e2e2 == 2 && f.e520 < 2);
        for s in &mut f.sides {
            s.gdd8 = easy;
        }
    }
    if f.dd7a >= 0 {
        f.dd7a = f.dd7a.wrapping_sub(1);
        if f.dd7a < 0 {
            f.sides[1].gcf8 = 0x200;
        }
    }
    let mut a1 = f.dd7b;
    if f.e4e1 == 0 && f.dd4c != 0 {
        // shortcut: also clears 6 u16 at 0x3B8580 (tag); port with tag
        f.dd7b = 0;
        for (s, gbe0) in f.sides.iter_mut().zip([u32::MAX, u32::MAX]) {
            (s.gbd0, s.gbe0, s.gb98) = (0, gbe0, 0);
        }
        a1 = 0;
    }
    if a1 >= 0 {
        f.dd7b = a1.wrapping_sub(1);
        if f.dd7b < 0 {
            for side in 0..2 {
                clear(f, side);
                f.sides[side].next = NONE;
                doa2::cpu::reset(f, d, c, side);
                f.cpu[side].0[0xF1] = 0;
            }
            // 0x20CE48: the rings emptied (the newest 0, the first entry 0, the last one 999 frames old)
            for s in &mut f.sides {
                s.ring.newest = 0;
                s.ring.at[0] = Default::default();
                s.ring.at[15] = doa2::commands::Input { frames: 999, ..Default::default() };
            }
        }
    }
}

/// 0x201E70..0x2023B0: a side's bookkeeping when its action or state changed (frames in the action [64DC48], the action
/// before, the sidestep's start yaw, the hold window by player 1's state, the sidestep's frames [64DD18]).
fn action_changes(f: &mut Fight, d: [&Fighter; 2], side: usize) {
    let frames = |bin: usize, a: u16| d[bin].frames.get(usize::from(a)).copied().unwrap_or_default();
    let s = f.sides[side];
    if s.gd30 != s.state {
        f.sides[side].gd78 = s.gd30;
    }
    if s.gd40 != s.action || (s.state == 9 && s.b5a == 1) || s.fac0 == 1 {
        let m = &mut f.sides[side];
        (m.gdc8, m.b59, m.g78) = (s.gd40, 0, s.action);
        if (13..=14).contains(&s.state) || ((2..=3).contains(&s.state) && !(2..=3).contains(&s.gd30)) {
            (m.gdb0, m.gc40) = (f.e460, 1);
        }
        (m.g50, m.g48) = (m.g48, 0);
        if side == 0 {
            hold_window(f, d);
        }
    }
    let s = f.sides[side];
    if (2..=3).contains(&s.state) || s.state == 0x10 {
        if s.action != s.gd40 {
            f.e51 = frames(side, s.action);
            let m = &mut f.sides[side];
            (m.gd00, m.gd08, m.gd10, m.gd18) = (f.e51[0], f.e51[1], f.e51[2], f.e51[0]);
        }
        let m = &mut f.sides[side];
        if s.b39 != s.gd38 {
            match s.b39 {
                0 => m.gd18 = m.gd00,
                1 => m.gd18 = m.gd08,
                2 => m.gd18 = m.gd10,
                _ => {}
            }
        }
        if f.e452 == 0 {
            m.gd18 = m.gd18.wrapping_sub(1);
        }
    }
    let s = f.sides[side];
    if (s.state == 4 || s.state == 6) && s.b3b == 2 {
        if s.gd60 == 0 {
            f.dd7c = 0;
        }
        f.dd7c = f.dd7c.wrapping_add(1);
    }
    let m = &mut f.sides[side];
    if m.gd68 != m.b34 {
        m.g90 = if m.gb98 != 0 { m.g50 as i16 } else { 0 };
    } else if m.g90 < 999 {
        m.g90 += 1;
    }
    m.gb98 = 0;
    if m.g98 < 999 {
        m.g98 += 1;
    }
    if f.e452 == 0 && m.g48 < 999 {
        m.g48 += 1;
    }
}

/// 0x201FDC..0x202104 (side 0's turn): while player 1 holds or throws (+0x33 4 / 6) or is held / thrown (10 / 11), the
/// window of the move ([64E510..] of its action: the opponent's tables when thrown) for both sides' [64DC38],
/// [64DD80] and [64DD98].
fn hold_window(f: &mut Fight, d: [&Fighter; 2]) {
    let p = match f.sides[0].state {
        4 | 6 => 0,
        10 | 11 => 1,
        _ => return,
    };
    let s = f.sides[p];
    let bin = if s.b32 == 0 { p } else { p ^ 1 };
    let r = d[bin].frames.get(usize::from(s.action)).copied().unwrap_or_default();
    f.e51[..4].copy_from_slice(&r[..4]);
    let (start, kind) = (f.e51[0], f.e51[1]);
    let w = match kind {
        0 => {
            (f.sides[0].gc38, f.sides[1].gc38) = (0, 0);
            10000
        }
        1 => {
            let mine = u8::from(s.action != 0x7E);
            (f.sides[p].gc38, f.sides[p ^ 1].gc38) = (mine, 1 - mine);
            15
        }
        _ => {
            (f.sides[0].gc38, f.sides[1].gc38) = (1, 1);
            (start.wrapping_sub(10) as i16).max(0)
        }
    };
    for m in &mut f.sides {
        (m.gd80, m.gd98) = (w, w);
    }
    f.dda2 = start.wrapping_add(kind) as i16;
    f.dda4 = kind;
}
