//! The round task 0x2D4E18 (SLUS_200.71; it runs after the main loop, before the input task): the combo damage shown
//! per side, the damage +0x22 / health +0x24 taken into the health (0x2D56F0), the round timer (0x2D5598).
//! The K.O. (a health at 0: 0x2D51E0.. / 0x2D52B4..), time over (0x2D5430). shortcut: the round's set up
//! ([64E4DC] 1: 0x2D4CC0, [64E4EC] copies 0x2D4FEC..), the modes [64E2E2] 0 / 9 / 0xA / 0xF and
//! [64E4DB] 1 (0x2D554C..) are not ported.

use super::chooser::Common;
use super::commands::Fight;
use super::ground::Ground;
use super::input::Pad;
use crate::dead_or_alive::doa2;
use serde_json::Value;

/// A round's start's tables (the pack's common.json "round"): per stage the count of the places picked at random
/// (0x4F18D0, 0xFF none), per stage the 12 kinds' place records (0x4F11B8), the place records {x, z, way, apart}
/// (0x4F0E38).
#[derive(Debug, Default)]
pub struct Tables {
    pub counts: Vec<u8>,
    pub kinds: Vec<Vec<u8>>,
    pub places: Vec<([f32; 2], u32, f32)>,
}

impl Tables {
    pub fn from_json(v: &Value) -> Option<Tables> {
        let bytes = |v: &Value| v.as_array()?.iter().map(|x| u8::try_from(x.as_u64()?).ok()).collect::<Option<Vec<u8>>>();
        Some(Tables {
            counts: bytes(&v["counts"])?,
            kinds: v["kinds"].as_array()?.iter().map(bytes).collect::<Option<_>>()?,
            places: v["places"]
                .as_array()?
                .iter()
                .map(|r| Some(([r[0].as_f64()? as f32, r[1].as_f64()? as f32], u32::try_from(r[2].as_u64()?).ok()?, r[3].as_f64()? as f32)))
                .collect::<Option<_>>()?,
        })
    }
}

/// 0x267BC8 (the scene [64ED14] 1, the fight; 0x2672A8 runs it after the main loop's random number, before the
/// round task): a round over ([64E4DB]) counts a won round (+3) to the winner [64E4E4] (both down: both, or one when
/// the match would end: the side [64E4D6] with [64E4E0], else the CPU's foe) and goes to scene 2. shortcut: its
/// start (0x273D80, the scene's change 0x30AB50 / 0x273A70), the frames [64C414], the modes 5 / 9 / 0xA / 0xF
/// (0x26D718 / 0x26D498 / 0x26DA38), the effects' 0x276F68 / 0x200770 and scenes 0, 2.. are not ported.
pub fn scene(f: &mut Fight, c: &Common, g: &Ground, pads: [Pad; 2]) {
    match f.ed14 {
        0 => start_scene(f, c, g),
        1 => fight_scene(f),
        2 => ko_scene(f, c, pads),
        3 => replay_scene(f, c, pads),
        4 => win_scene(f),
        _ => {}
    }
}

/// 0x267BC8's frame: the frames counted (0x267C04) and a round over.
fn fight_scene(f: &mut Fight) {
    if u32::from(f.e4e1) != f.ed14 {
        // its start: [64E4E1] 1 (shortcut: [64ED74], the HUD's 0x30AB50 and 0x273A70 are not held)
        (f.e35a, f.e4e1, f.ed7d) = (0, f.ed14 as u8, 0);
    }
    count(f);
    if f.e4db != 1 || matches!(f.e2e2, 5 | 9 | 0xA | 0xF) || f.e4e0 == 4 {
        return;
    }
    f.e4db = 0;
    let last = f.e4e5.wrapping_mul(2);
    match f.e4e4 {
        2 if last.wrapping_sub(2) == f.e4cd => {}
        2 if last.wrapping_sub(1) == f.e4cd => {
            let p = if f.e4e0 != 0 { usize::from(f.e4d6 != 0) } else { usize::from(f.sides[0].b0 == 1) };
            f.sides[p].b3 = f.sides[p].b3.wrapping_add(1);
        }
        2 => {
            for s in &mut f.sides {
                s.b3 = s.b3.wrapping_add(1);
            }
        }
        w => {
            let s = &mut f.sides[usize::from(w & 1)];
            s.b3 = s.b3.wrapping_add(1);
        }
    }
    f.ed14 = 2;
}

/// [64ED84] one more, up to 0xFFFF.
fn count(f: &mut Fight) {
    if f.ed84 <= 0xFFFE {
        f.ed84 += 1;
    }
}

/// 0x267E88 (scene 2, a thread looping on its own yields 0x20044C): the K.O.'s 120 frames ([64ED78]): at its start
/// the kind kept ([64E4F1] = [64E4F3], that 0xFF), the winner and loser, [64E4E1] 2; at their end scene 3. shortcut:
/// modes 2 / 5 / 0xA / 0xE / 0xF, [64E4E0] 1's records ([64E370]), a double K.O., the match's end (0x26822C..), its
/// [64E342], time out at the end (0x26859C) and the scene's flags [64E3C5] / [65081F], the HUD's
/// 0x30AB58 / 0x30AB50 and 0x273780 are not ported.
fn ko_scene(f: &mut Fight, c: &Common, pads: [Pad; 2]) {
    if f.e4e1 != 2 {
        f.ed78 = 0x78;
        (f.e4f1, f.e4f3, f.ed5d, f.ed5c) = (f.e4f3, 0xFF, f.e4cd, f.e4e4);
        if f.e4e4 < 2 {
            let w = u32::from(f.e4e4);
            (f.ed54, f.ed58, f.ed5d) = (0x48C310 + 0x68 * w, 0x48C310 + 0x68 * (w ^ 1), f.ed5d.wrapping_add(1));
            if f.e2e2 != 0xA && f.sides[w as usize].b3 >= f.e4e5 && f.e4e0 == 1 {
                // 0x26833C: the match won: the champion's wins in a row (shortcut: [64E36A], [64E3B8]'s wins not held)
                f.e36b = if f.e4d6 == f.ed5c { f.e4d7.wrapping_add(1) } else { 1 };
            }
        }
        f.e4e1 = 2;
        count(f);
        return;
    }
    f.ed78 -= 1;
    if f.ed78 > 0 {
        count(f);
        return;
    }
    f.ed64 = f.e45c;
    if f.e4e4 == 2 || f.e453 == 0 && f.e454 == 0 {
        // 0x2685A8: no replay after a double K.O. or a time over: the win (shortcut: a double K.O.'s pose, 0x2685C4)
        f.ed14 = 4;
        if f.e4e4 != 2 {
            doa2::action::win_pose(f, c, pads);
        }
        return;
    }
    if f.skip_replay || f.x081e == 1 {
        // 0x268648 / 0x268650: a stage interruption or Tengu's gust skips the replay
        f.ed14 = 4;
        doa2::action::win_pose(f, c, pads);
        return;
    }
    f.ed14 = 3;
}

/// 0x2687B8 (scene 3, the replay; a thread looping on its own yields): at its start [64E4E1] 3, the replay's time
/// 60.0 (its int [64E4F6] too), 300 frames to go at the speed 0.5 and [64E4F1] 0xA; none after a double K.O. or a
/// time over at 0. Each frame after: past the first 60 the speed grows by [64B358] (1/240) up to 1; the time goes on
/// by it below [64B35C] (299), else it ends. At the end the time 299 ([64B364]), scene 4 and the win pose (0x2C6400).
/// shortcut: the modes 0xE / 0xF / 0x11 / 0x12 (0x2771A8, 0x21DD90), the winner's win pose by the held buttons
/// (0x3A5B48, the lists 0x4F1808), the skip by a human's buttons (0x2814C8 / 0x276458), its end's 0x2C6400 and the
/// HUD's 0x273780 are not ported.
fn replay_scene(f: &mut Fight, c: &Common, pads: [Pad; 2]) {
    let r = &mut f.replay;
    if f.e4e1 != 3 {
        f.e4e1 = 3;
        (r.time, r.int, r.left, r.speed, r.skip) = (60.0, 60, 0x12C, 0.5, 0);
        if f.e4e4 == 2 || f.e453 == 0 && f.e454 == 0 {
            r.left = 0;
        } else {
            f.e4f1 = 0xA;
        }
        if r.left != 0 {
            return;
        }
    } else {
        if r.left < 0xF1 {
            r.speed += 1.0 / 240.0;
            if 1.0 < r.speed {
                r.speed = 1.0;
            }
        }
        r.left -= 1;
        if r.time < 299.0 {
            r.time += r.speed;
        } else {
            r.left = 0;
        }
        r.int = r.time as i32 as u16;
        if r.left != 0 {
            return;
        }
    }
    // (the thread's own registers end with it)
    (r.int, r.time, r.left, r.speed, r.skip) = (0x12B, 299.0, 0, 0.0, 0);
    f.ed14 = 4;
    doa2::action::win_pose(f, c, pads);
}

/// One frame of the round task.
pub fn frame(f: &mut Fight) {
    for p in 0..2 {
        let (s, q) = (f.sides[p], p ^ 1);
        // the combo's damage moves to the damage before on the side `p` hits
        let flush = |f: &mut Fight| {
            let o = &mut f.sides[q];
            (o.fd80, o.fd78) = (o.fd80.wrapping_add(o.fd78), 0);
        };
        if s.b5f == 1 {
            flush(f);
        }
        if s.b5d == 1 {
            if i32::from(s.b5e) < f.sides[p].fd88 as i32 {
                flush(f);
            }
            f.sides[p].fd88 = s.b5e.into();
        } else {
            if f.sides[p].fd90 == 1 {
                flush(f);
            }
            f.sides[p].fd88 = 0;
        }
        f.sides[p].fd90 = s.b5d.into();
    }
    for s in &mut f.sides {
        let a = s.fd80 as i32;
        if a != 0 {
            (s.b2a, s.fd68) = (0, 0);
            s.fd80 = if a < 3 { 0 } else { (a - 3) as u32 };
            s.b28 = (s.fd78 as u16).wrapping_add(s.fd80 as u16);
        } else if s.b2a != 0 {
            if s.fd68 != 0 {
                s.fd68 -= 1;
            } else {
                s.b28 = s.fd78 as u16;
                s.b2a = if s.b2a < 3 { 0 } else { s.b2a - 2 };
            }
        }
    }
    if f.fd70 == 0 && f.e4ec != 0 {
        // shortcut: the round start's copies (0x2D4FEC..0x2D5050) are not ported
    }
    if f.e4dc == 1 && f.fd62 == 0 {
        // shortcut: the round's set up 0x2D4CC0 is not ported
    }
    (f.fd70, f.fd62) = (f.e4ec.into(), f.e4dc);
    if f.e4ed == 1 {
        // 0x2D5088: the round's clock starts
        (f.fd53, f.fd50, f.e4ed, f.fd63) = (1, f.e456.wrapping_sub(1), 0, 0);
    }
    if f.fd53 == 0 || f.fd63 != 1 && f.e2e2 == 0 {
        // shortcut: mode 0 (0x2D50D4) is not ported
        return;
    }
    let [a, b] = [f.sides[0].health, f.sides[1].health];
    if f.fd63 == 1 {
        if a != 0 && b != 0 {
            time_over(f);
        }
    } else {
        health(f);
        if matches!(f.e2e2, 9 | 0xA | 0xF) {
            // shortcut: the modes 9 / 0xA / 0xF (0x2D511C / 0x2D5134..) are not ported
            return;
        }
        let [a, b] = [f.sides[0].health, f.sides[1].health];
        if a == 0 || b == 0 {
            ko(f);
        } else if f.fdab != 1 && !matches!(f.e2e2, 7 | 0xC | 0xD | 0x11 | 0x12) {
            timer(f);
        }
    }
    if f.e4db == 1 {
        // 0x2D554C: the round is over
        for s in &mut f.sides {
            (s.fd80, s.fd78, s.fd58) = (s.fd80.wrapping_add(s.fd78), 0, 0);
        }
        (f.e4ef, f.fd53) = (1, 0);
    }
}

/// 0x2D51E0 / 0x2D52B4 / 0x2D53A4: a health at 0: the round over ([64E4DB]), the winner [64E4E4] (2: both down), the
/// kind [64E4F3]: a perfect (the winner's health full, a human) 0xE, 0xF when it wins the match with [64FD60 + p]
/// set, 5 in mode 2 without [64E4E0]. Mode 5 with [64E4E0] 0 and the winner a human: nothing. shortcut: the
/// announcer's calls (0x2B2410: 0x500 / 0x505 / 0x506 / 0x507) are the sound's.
fn ko(f: &mut Fight) {
    let [a, b] = [f.sides[0].health, f.sides[1].health];
    f.e4db = 1;
    if a == 0 && b == 0 {
        (f.e4e4, f.e4f3) = (2, 0xC);
        return;
    }
    let w = usize::from(a == 0);
    f.e4e4 = w as u8;
    f.sides[w ^ 1].fd60 = 0;
    let s = f.sides[w];
    if f.e2e2 == 5 && f.e4e0 == 0 && s.b0 == 1 {
        return;
    }
    if s.health != s.e4e8 || s.b0 != 1 {
        f.e4f3 = 5;
        f.sides[w].fd60 = 0;
        return;
    }
    let plain = f.e2e2 == 2 && f.e4e0 == 0;
    f.e4f3 = if plain {
        5
    } else if s.b3 == f.e4e5.wrapping_sub(1) && s.fd60 == 1 {
        0xF
    } else {
        0xE
    };
}

/// 0x2D5430: time over: the round over, the kind [64E4F3] 7, the winner [64E4E4] the one with more of its full health
/// left (in 1/10000), 2 when even or when both healths are the table 0x5C5650's at [64E5B3 + p] (5: none).
/// shortcut: the announcer's 0x508 is the sound's; the modes 9 / 0xF (0x2D5BF8) are not ported.
fn time_over(f: &mut Fight) {
    const HEALTHS: [u16; 5] = [20, 45, 60, 75, 90];
    (f.fd63, f.e4f3, f.e454, f.e4db) = (0, 7, 0, 1);
    for s in &mut f.sides {
        s.fd60 = 0;
    }
    let even = |s: &doa2::commands::Side| HEALTHS.get(usize::from(s.e5b3)) == Some(&s.health);
    if even(&f.sides[0]) && even(&f.sides[1]) {
        f.e4e4 = 2;
        return;
    }
    let left = |s: &doa2::commands::Side| i32::from(s.health) * 10000 / i32::from(s.e4e8).max(1);
    let (a, b) = (left(&f.sides[0]), left(&f.sides[1]));
    f.e4e4 = if b < a {
        0
    } else if a < b {
        1
    } else {
        2
    };
}

/// 0x2D56F0: per player the damage +0x22 taken off the health (all of it when it is less; kept in the modes 7 / 0xC /
/// 0xD / 0x11, with [64FDAB] 1 or [64E5B0] 0) and counted into the side's combo damage (while the foe's +0x5D) or the
/// damage before; else the health +0x24 gained up to the full [64E4E8] (+0x2A, [64FD68] 20).
fn health(f: &mut Fight) {
    let (fdab, e2e2) = (f.fdab, f.e2e2);
    for p in 0..2 {
        let foe = f.sides[p ^ 1].b5d;
        let s = &mut f.sides[p];
        if s.b22 != 0 {
            (s.b2a, s.fd68) = (0, 0);
            let all = s.health < s.b22;
            if all {
                s.fd80 = s.fd80.wrapping_add(s.health.into());
            } else if foe == 1 {
                s.fd78 = s.fd78.wrapping_add(s.b22.into());
            } else {
                (s.fd80, s.fd78) = (s.fd80.wrapping_add(s.fd78).wrapping_add(s.b22.into()), 0);
            }
            s.b28 = (s.fd78 as u16).wrapping_add(s.fd80 as u16);
            if fdab != 1 && !matches!(e2e2, 7 | 0xC | 0xD | 0x11 | 0x12) {
                if all {
                    s.health = 0;
                } else if s.e5b0 != 0 {
                    s.health -= s.b22;
                }
            }
            s.b22 = 0;
        } else if s.b24 != 0 {
            s.b28 = s.fd78 as u16;
            s.fd80 = 0;
            if i32::from(s.e4e8) < i32::from(s.health) + i32::from(s.b24) {
                s.b24 = s.e4e8.wrapping_sub(s.health);
            }
            s.b2a = s.b24;
            s.health = s.health.wrapping_add(s.b24);
            s.fd68 = if s.b24 != 0 { 0x14 } else { 0 };
            s.b24 = 0;
        }
    }
}

/// 0x2D5598: the round timer: [64FD50] counts the frames of a second ([64E456]); each second [64E453] one less
/// (not with [64E5A6] 5 or [64E4E0] 4), at 0 [64FD63] 1 (time over); [64E454] the hundredths shown.
/// shortcut: with [64E4E0] 0 its 0x2D5634.. (the last seconds' sounds) are not ported.
fn timer(f: &mut Fight) {
    f.fd50 = f.fd50.wrapping_add(1);
    if f.fd50 >= f.e456 {
        f.fd50 = 0;
        if f.e453 == 0 {
            f.fd63 = 1;
        } else if f.e5a6 != 5 && f.e4e0 != 4 {
            f.e453 -= 1;
        }
    }
    let n = i32::from(f.e456);
    if n != 0 {
        f.e454 = ((n - i32::from(f.fd50) - 1) * 100 / n) as u8;
    }
    if f.fd63 == 1 {
        f.e454 = 0;
    }
}

/// 0x268EC0 (scene 4, the win; a thread, `win` = (where it waits, its countdown s6)): at its start the winner
/// [64E4E4] = [64ED5C], [64E4E1] 4, [64E4F1] 8 and 0x3C0 frames; the frame after 0x3C of them on a double down, 0xB4
/// when the winner's action is 0xD8. Each frame then: once the winner holds its win pose ([64E336] = 0x2C76E8) the
/// loser's +0x53 and the winner's [64E590] 0 (0xB4 frames on 0xD8); it ends once the pose's move ends (+0x3B 1,
/// 0x2C79A8) or the frames run out. shortcut: the modes 3 / 5 / 9 / 0xA / 0xE / 0xF, the announcer (0x2B2410 0x509),
/// the sounds (0x2B1028, 0x274F90), the HUD, the camera's 0x275E90 / 0x275B48 / 0x24F570 and the skip by a human's
/// buttons (0x2814C8 / 0x276458) are not ported.
fn win_scene(f: &mut Fight) {
    f.skip_replay = false;
    match f.win.0 {
        0 => {
            f.e336 = 0;
            let w = (f.ed54.wrapping_sub(0x48C310) / 0x68) as usize & 1;
            // the announcer's kind: 8 (9 when a CPU wins; 0xB a draw that does not end the match)
            let human = |s: &doa2::commands::Side| if s.b0 == 1 { 8 } else { 9 };
            f.e4f1 = if f.e4e4 != 2 {
                human(&f.sides[usize::from(f.e4e4 & 1)])
            } else if (f.e4e5 * 2).wrapping_sub(1) == f.e4cd {
                if f.e4e0 != 0 {
                    8
                } else {
                    9
                }
            } else if f.sides[0].b3 == f.sides[1].b3 || f.sides[w].b3 < f.e4e5 {
                0xB
            } else {
                human(&f.sides[w])
            };
            f.e4e4 = f.ed5c;
            if f.e2e2 != 0xA && f.sides[w].b3 >= f.e4e5 && f.e4e0 != 0 {
                // 0x269388: the match's end: the champion [64E4D6] and its wins; past [64E524] wins the VS ends
                // ([64E4E0] 3, both CPUs), else the next fight ([64E4E0] 0). shortcut: [64E318], [64ED3A], [64E5A4],
                // [64FD6A..], [64ED28], the rest of 0x274D20 and 0x26F110 are not held
                if f.e4d6 != f.e4e4 {
                    f.e4d6 = f.e4e4;
                    // a new champion: 0x274D20 sets the match up again; of it here the CPUs' foe rings to empty
                    // ([64E340 + side], crate::dead_or_alive::doa2::cpu::reset)
                    f.e340 = [1, 1];
                }
                f.e4d7 = f.e36b;
                if f.e524 == 0 || f.e4d7 < f.e524 {
                    (f.e4ef, f.e4e0) = (1, 0);
                    if f.e522 == 1 {
                        (f.e4e2, f.e4e3) = (1, 0xA);
                    }
                } else {
                    f.sides[w ^ 1].b0 = 0;
                    f.sides[w].b0 = 0;
                    f.e4e0 = 3;
                }
            }
            // shortcut: the match's end with [64E4E0] 0 (0x269278..) and mode 0xA are not ported
            f.e4e1 = 4;
            f.win = (1, 0x3C0);
        }
        1 => {
            // 0x2695D0
            let w = usize::from(f.e4e4.min(1));
            if f.e4e4 == 2 {
                f.win.1 = 0x3C;
            }
            if f.sides[w].action == 0xD8 {
                f.win.1 = 0xB4;
            }
            f.win.0 = 2;
            let s = f.sides[(f.ed54.wrapping_sub(0x48C310) / 0x68) as usize & 1];
            if f.e2e2 == 4 && s.b3 >= f.e4e5 {
                // 0x2698C4: the VS's match end goes on in 0x26E298 (0x3C0 frames). shortcut: its waits for the pads
                // let go (0x2814C8) and [652B40] (0x26E370..), the other modes' (3 / 1 / 9 / 0xA / 5 / 2) and the
                // HUD's 0x2591D0 are not ported
                (f.win, f.ecc8) = ((4, 0x3C0), 0x24);
            }
        }
        4 => {
            // 0x26E420: the winner's pose; it ends once the pose's move ends (+0x3B 1) or the frames run out.
            // shortcut: the skip by player 1's START (0x276458) after 30 frames and the HUD's 0x2594B0 are not ported
            let w = usize::from(if f.e4e4 == 2 { f.e4d6 } else { f.e4e4 }) & 1;
            if f.e336 == 0 {
                f.e336 = u8::from(doa2::skeleton::story_hold(f, w));
                if f.e336 != 0 {
                    f.sides[w ^ 1].b53 = 0;
                    f.sides[w].sc.e590 = 0;
                }
            }
            let held = f.sides.get(usize::from(f.e4e4)).is_some_and(|s| s.b3b == 1);
            let ends = !matches!(f.e2e2, 0xA | 5) && f.e336 == 1 && held;
            if !ends {
                f.win.1 -= 1;
            }
            if ends || f.win.1 == 0 {
                // 0x26E5C0 (shortcut: the camera's 0x24F538 and the HUD's 0x259508 are not ported)
                (f.e4f1, f.win) = (0xFF, (5, 0));
            }
        }
        5 => {
            // 0x26E608: the menu after the match (shortcut: the HUD's 0x259750 / 0x261E88 / 0x2593E0 not ported)
            f.win.0 = 6;
        }
        6 => {
            // 0x26E6B8: the camera's 0x21F158(0) (+0x2A88), then the menu's 0x25B8D8: its opening's frames [64ECC8]
            // (one less a frame, 7 until none are left). shortcut: the menu ([64EDD0] the choice, [64E3B3], [64E4E0]
            // 3 once taken) and its drawing are the app's
            f.cam.x2a88 = 0;
            if f.ecc8 > 0 {
                (f.ecc8, f.win.0) = (f.ecc8 - 1, 7);
            }
        }
        7 => {
            if f.ecc8 > 0 {
                f.ecc8 -= 1;
            } else {
                f.win.0 = 6;
            }
        }
        2 => {
            // 0x269A38: the loop
            let w = usize::from(f.e4e4.min(1));
            if f.e336 == 0 && f.e4e4 != 2 {
                f.e336 = u8::from(doa2::skeleton::story_hold(f, w));
                if f.e336 != 0 {
                    if f.sides[w].action == 0xD8 {
                        f.win.1 = 0xB4;
                    }
                    f.sides[w ^ 1].b53 = 0;
                    f.sides[w].sc.e590 = 0;
                }
            }
            let ends = f.e543 != 1 && f.e4e4 != 2 && f.e336 == 1 && f.x2b40 == 0 && f.sides[w].b3b == 1 && f.e2e2 != 9;
            if !ends {
                f.win.1 -= 1;
            }
            if ends || f.win.1 == 0 {
                f.win.0 = 3;
            }
        }
        3 => {
            // 0x269CAC: the next round ([64E4CE] + 1, [64E4CD] = [64ED5D]) from scene 0. shortcut: the waits for the pads (0x2814C8)
            // and the match's end ([sp + 4] 5, the modes 5 / 0xA) are not ported
            f.e4ce = f.e4ce.wrapping_add(1);
            f.e4cd = f.ed5d;
            (f.ed14, f.win) = (0, (0, 0));
        }
        _ => {}
    }
}

/// 0x267960 (scene 0, a round's start; `start` = (where its thread waits: 1 in 0x270138, 2..5 in the match's
/// intro 0x26FAD8; its countdown)): [64E4E1] = [64ED14], the places (0x26AB50; the match's first round [64E4DC] 1:
/// 0x26A8A8 and the intro), [64E453] = [64E455], [64E4F1] 4, then 60 frames ([64ED84] counts them) to [64E4F1] 0x14,
/// [64E4ED] 1 and scene 1. shortcut: the modes 7 / 0xB / 0x11 / 0x12 and [64E4E0] 4, the sounds (0x2B1028,
/// 0x2B2498, 0x2B2300 0x50B, the music 0x26B388, the voices 0x2753F8 / 0x275880 / 0x275B08), the name plates
/// (0x24FA78) and the stage's 0x273B20 are not ported.
fn start_scene(f: &mut Fight, c: &Common, g: &Ground) {
    match f.start.0 {
        0 => {
            (f.e4e1, f.e308) = (f.ed14 as u8, 0);
            f.ed7d = 0;
            if f.e4dc == 1 {
                first_places(f, c, g);
                f.e309 = 0;
            } else {
                places(f, g);
                f.e309 = 1;
            }
            (f.e453, f.e454, f.ed84) = (f.e455, 0, 0);
            if f.e4dc != 1 {
                wait(f);
                return;
            }
            // 0x26FAD8: the side [64E4D6] ^ 1 shows itself first ([64E308] side + 1, only it +0x53), then the other
            f.e2f0 = 1;
            intro_side(f, usize::from(f.e4d6 == 0));
            f.start = (2, 0);
        }
        // its yield after a side's set up; then (0x24FA78, the name plate) up to 300 frames until the side's move ends
        2 | 4 => f.start = (f.start.0 + 1, 299),
        3 | 5 => {
            let s = usize::from(f.e308.wrapping_sub(1) & 1);
            if f.sides[s].b3b != 1 && f.start.1 != 0 {
                f.start.1 -= 1;
            } else if f.start.0 == 3 {
                intro_side(f, s ^ 1);
                f.start = (4, 0);
            } else {
                // 0x273138: the first side put 2 away from the second, facing its way; both stand
                let (a, b) = (s, s ^ 1);
                let (pa, way) = (f.sides[a].pos, f.sides[b].b14);
                place(&mut f.sides[b], g, [pa[0], pa[2]], way, 2.0);
                for s in &mut f.sides {
                    (s.state, s.b53) = (0, 1);
                }
                f.e308 = 0;
                wait(f);
            }
        }
        _ => {
            if f.ed84 <= 0xFFFE {
                f.ed84 += 1;
            }
            if f.start.1 > 0 {
                f.start.1 -= 1;
                return;
            }
            (f.e4f1, f.e4ed, f.ed14, f.e4dc, f.e308, f.start) = (0x14, 1, 1, 0, 0, (0, 0));
        }
    }
}

/// 0x270138's start: [64E4F1] 4 and 60 frames.
fn wait(f: &mut Fight) {
    f.e4f1 = 4;
    f.start = (1, 59);
}

/// 0x26FAD8's set up of side `s`'s turn in the intro: [64E308] s + 1, its +0x53 1, the other's 0.
fn intro_side(f: &mut Fight, s: usize) {
    f.e308 = s as u8 + 1;
    (f.sides[s].b53, f.sides[s ^ 1].b53) = (1, 0);
}

/// 0x26A8A8 (the match's first round): the stage's place kind (0x276548: at random among [0x4F18D0 + stage] + 4,
/// none 0), both put by it (0x272FB8), then the sides' reset (0x26AA40). shortcut: only [64E4E0] non-zero (VERSUS);
/// the story's and the modes 2 / 5 / 7 / 0xB places are not ported.
fn first_places(f: &mut Fight, c: &Common, g: &Ground) {
    let stage = usize::from(f.e2e0);
    let kind = match c.round.counts.get(stage) {
        Some(&n) if n != 0xFF && n != 0 => (f.rand() % u16::from(n) + 4) as usize,
        _ => 0,
    };
    // 0x272FB8: stages from 0x2E read stage 6's row
    let row = if stage < 0x2E { stage } else { 6 };
    let rec = c.round.kinds.get(row).and_then(|k| k.get(kind)).and_then(|&i| c.round.places.get(usize::from(i))).copied().unwrap_or_default();
    let (at, way, apart) = rec;
    for (p, s) in f.sides.iter_mut().enumerate() {
        place(s, g, at, if p == 0 { way } else { way.wrapping_add(0x8000) }, apart * 0.5);
    }
    reset_sides(f);
}

/// 0x2730A0: a side put `d` back from `at` along `way` (u16 angle; on the ground 0x305668), facing `way`.
fn place(s: &mut doa2::commands::Side, g: &Ground, at: [f32; 2], way: u32, d: f32) {
    let x = at[0] - d * doa2::vmath::cos16(way as i32);
    let z = at[1] + d * doa2::vmath::sin16(way as i32);
    s.pos = [x, g.height(x, z), z];
    let way = way & 0xFFFF;
    (s.b1c, s.b14) = (way, way);
}

/// 0x26AB50: a round's places: the loser at 2/3 of its place, facing the winner [64E4E4] (0x28D210) that is put 2
/// away from it (on the ground, 0x305668), both facing each other; then the sides' reset (0x26AA40: health
/// [64E4E8], +0x10 1.0, +0x53 1, +0x62 0xFF, the rest 0) and [64E350] the health. A place in a wall (0x307D18 below
/// 0) is put out of it; the winner's put the loser 2 away from it instead. shortcut: a double down ([64E4E4] 2) and
/// the other setup modes are not ported; kinds 0x15 / 0x1F keep the place
fn places(f: &mut Fight, g: &Ground) {
    // 0x307D18 below 0: out of the wall, along its side
    let out = |pos: &mut [f32; 3]| {
        let w = g.nearest(pos[0], pos[2], 3);
        let a = (w.angle as i32 - 0x4000) & 0xFFFF;
        if w.dist < 0.0 {
            pos[0] -= w.dist * doa2::vmath::cos16(a);
            pos[2] += w.dist * doa2::vmath::sin16(a);
        }
        w.dist < 0.0
    };
    if f.e4e4 < 2 {
        let (w, l) = (usize::from(f.e4e4), usize::from(f.e4e4) ^ 1);
        let way = |f: &Fight| doa2::vmath::atan2(-(f.sides[w].pos[2] - f.sides[l].pos[2]), f.sides[w].pos[0] - f.sides[l].pos[0]);
        let a = u32::from(way(f));
        if f.e2e0 == 5 && f.e313 != 0 {
            // 0x26ABF0: on the lower floor place the pair either side of
            // the point eleven metres out along the loser's bearing.
            let [x, _, z] = f.sides[l].pos;
            let bearing = i32::from(doa2::vmath::atan2(z, x));
            let at = [11.0 * doa2::vmath::cos16(bearing), 11.0 * doa2::vmath::sin16(bearing)];
            place(&mut f.sides[l], g, at, a, 1.0);
            place(&mut f.sides[w], g, at, a.wrapping_sub(0x8000), 1.0);
            reset_sides(f);
            return;
        }
        if !matches!(f.e2e0, 0x15 | 0x1F) {
            let p = &mut f.sides[l].pos;
            (p[0], p[2]) = ((p[0] / 3.0) + (p[0] / 3.0), (p[2] / 3.0) + (p[2] / 3.0));
        }
        out(&mut f.sides[l].pos);
        let back = (a + 0x8000) & 0xFFFF;
        let lp = f.sides[l].pos;
        f.sides[l].pos[1] = g.height(lp[0], lp[2]);
        (f.sides[l].b1c, f.sides[l].b14) = (a, a);
        let (x, z) = (lp[0] + (0.0 - 2.0 * doa2::vmath::cos16(back as i32)), lp[2] + 2.0 * doa2::vmath::sin16(back as i32));
        let s = &mut f.sides[w];
        (s.pos[0], s.pos[2], s.b1c, s.b14) = (x, z, back, back);
        let walled = out(&mut s.pos);
        s.pos[1] = g.height(s.pos[0], s.pos[2]);
        let a = u32::from(way(f));
        f.sides[l].b14 = a;
        f.sides[w].b14 = (a + 0x8000) & 0xFFFF;
        if walled {
            let wp = f.sides[w].pos;
            let (x, z) = (wp[0] + (0.0 - 2.0 * doa2::vmath::cos16(a as i32)), wp[2] + 2.0 * doa2::vmath::sin16(a as i32));
            let s = &mut f.sides[l];
            (s.pos, s.b1c, s.b14) = ([x, g.height(x, z), z], a, a);
            let a = u32::from(way(f));
            f.sides[l].b14 = a;
            f.sides[w].b14 = (a + 0x8000) & 0xFFFF;
        }
    }
    reset_sides(f);
}

/// 0x26AA40: the sides' reset (health [64E4E8], +0x10 1.0, +0x53 1, +0x62 0xFF, the rest 0) and [64E350] the health.
fn reset_sides(f: &mut Fight) {
    for s in &mut f.sides {
        (s.b2c, s.b3b, s.b58, s.f10, s.b22, s.b24, s.b26, s.b28, s.action, s.b32, s.next) = (0, 0, 0, 1.0, 0, 0, 0, 0, 0, 0, 0);
        (s.state, s.b34, s.b35, s.b36, s.b37, s.b38, s.b39, s.b3a, s.b3c, s.b3e, s.b3f) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        (s.b40, s.b41, s.b42, s.b43, s.b44, s.b45, s.b46, s.b47, s.b48, s.b49, s.b4a, s.b4b) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        (s.b4c, s.health, s.b4e, s.b52, s.b53, s.b54, s.b55, s.b56) = (0, s.e4e8, 0, 0, 1, 0, 0, 0);
        (s.b59, s.b5a, s.b5b, s.b5d, s.b5e, s.b5f, s.b60, s.b62) = (0, 0, 0, 0, 0, 0, 0, 0xFF);
        s.e350 = s.e4e8;
    }
}

/// A VS match's choices: the fighters' characters and costumes, the stage; and what the menus before leave: the
/// random seed three numbers before the fight's first frame and the fighters' blink timers (0x652D88, drawn there).
#[derive(Clone, Copy, Debug, Default)]
pub struct Match {
    pub chr: [u8; 2],
    pub costume: [u8; 2],
    pub stage: u8,
    pub seed: u32,
    pub blink: [i32; 2],
    /// the sides the CPU plays (+0 0)
    pub cpu: [bool; 2],
}

/// A VS match's first frame (the fight scene's first input, [64E4E1] 5) from its choices: per fighter its load
/// (0x295618: the limbs' lengths 0x2956A0 from the character's bone offsets), the scene's set up (0x265BCC..) and the
/// camera's (0x21C558).
pub fn start(m: &Match, c: &Common, g: &Ground) -> Fight {
    // the match's set up 0x274D20: the CPUs' foe rings empty at their first reset
    let mut f = Fight { e340: [1, 1], ..Default::default() };
    for p in 0..2 {
        let s = &mut f.sides[p];
        (s.chr, s.b2) = (m.chr[p], m.costume[p]);
        limbs(&mut s.sk, c.bones.get(usize::from(s.chr)).copied().unwrap_or_default());
        // the fight's per fighter set up: full health 240, no move queued
        (s.health, s.e350, s.gd50, s.e4e8, s.h00, s.h2c, s.b0, s.f10) = (240, 240, 240, 240, 1, 0xFF, 1, 1.0);
        (s.fac0, s.fac8, s.fad0, s.fc98, s.faa0, s.e5b0, s.fd60, s.face_e, s.voice_age, s.b3c, s.hit.b3c) = (1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1);
        (s.g78, s.g80, s.gd40, s.gd48, s.gdc8, s.fd00, s.next, s.hit.next, s.queue) = (0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, [0xFFFF; 4]);
        (s.fb48, s.fc50, s.b62, s.fc38, s.fc88) = (0xFF, 0xFF, 0xFF, -1, -1);
        // 1 either side of the middle, 1.0 high, facing each other
        s.pos = [if p == 0 { -1.0 } else { 1.0 }, 1.0, 0.0];
        let way = if p == 0 { 0 } else { 0x8000 };
        (s.b14, s.b18, s.b1c, s.hit.b14, s.was.b14, s.was.b1c, s.was2.b14, s.was2.b1c) = (way, way, way, way, way, way, way, way);
        (s.sk.look.dur, s.f4f0, s.idle) = (1.0, 0x532640, m.blink[p]);
    }
    (f.sides[0].fbf8, f.sides[1].b61) = (1, 1);
    (f.e2e0, f.rng) = (m.stage, m.seed);
    // the VS mode's globals: mode 4, the first round of a match won at 2 ([64E4E5]), 60 seconds, the intro's 60 frames
    (f.mode, f.e2e2, f.e4e0, f.e4e5, f.e4dc, f.e4df, f.lang) = (4, 4, 1, 2, 1, 1, 1);
    (f.e4e1, f.e4f1, f.f4a8, f.f0d0, f.f0d1, f.f0d2) = (5, 0xFF, 0xFF, 2, 120, 1);
    (f.e456, f.e455, f.e3d0, f.fa70, f.x5b1a10) = (60, 40, 60, 8, 15);
    (f.fd62, f.e5a6, f.e524, f.e522, f.e5a9, f.fbca, f.fbea) = (1, 1, 1, 1, 1, -1, -1);
    (f.e45c, f.fd08, f.e3cc, f.e314, f.f508) = (2.0, 3.0, 1.0, 1.0, 0.8);
    (f.replay.size, f.replay.phase_was) = (300, 0xFF);
    // the stage's load: stage 38's 0x3604C8 (stage 44's 0x36D458 the same; each bolt's frames rand % 90; the flash lit, bolt 3's), stage 9's clocks
    // (0x325020); then the sway 0x30C008: kind 1, +4 / +8 and +6 from the stage's entry (+0xC, +0x14; +0x2C all 0),
    // +8 = +4 + rand % +6, and a float; then the next frame's main loop
    match f.e2e0 {
        9 => (f.x3102, f.x30e8) = (256, 330),
        38 | 44 => {
            for i in 0..6 {
                f.s38.bolts[i].1 = i32::from(f.rand() % 90);
            }
            f.s38.flash = (1, 0, 0, 3);
        }
        // stage 37's 0x35BDB8: the burns' count [64E3D0] (0x35D9B0), 0x400 floats into a texture
        37 => {
            f.s37.burn = [(-1, i16::from(f.e3d0)); 2];
            (0..0x400).for_each(|_| _ = f.rng_f());
        }
        _ => {}
    }
    doa2::camera::sway_set_up(&mut f);
    f.rand();
    // 0x309420: the phase the stage's task saw
    f.x081d = f.e4e1;
    // the camera set up (0x21C558) and its fight view cut to at once (mode 1, +0x7CF)
    f.cam.set_up(f.e4e0, f.e2e0);
    f.cam.x7cf = 1;
    doa2::camera::frame(&mut f, c, g);
    // mode 1 asked again, no win view
    f.cam.request(1, None);
    f.cam.x2a84 = 0xFF;
    // the CPUs at the options' NORMAL ([64E520] 1; VS: [64E4D5] = 0x4F05D8[6 x [64E520] + [64E4CC]] = 1); one human
    // against the CPU: [64E4E0] 0 (0x2829A8, before the first frame). Both CPU (our WATCH): [64E4E0] stays 1 (the
    // game's 0x282E68 would make it 4, a demo whose rounds never end), both at the hardest (doa2::cpu::HARDEST_*)
    if m.cpu != [false; 2] {
        for (s, &cpu) in f.sides.iter_mut().zip(&m.cpu) {
            s.b0 = u8::from(!cpu);
        }
        (f.e520, f.e4d5) = (1, 1);
        if m.cpu != [true; 2] {
            f.e4e0 = 0;
        } else {
            (f.e520, f.e4d5) = (doa2::cpu::HARDEST_DIFFICULTY, doa2::cpu::HARDEST_LEVEL);
        }
    }
    f
}

/// 0x2956A0: the limbs' IK lengths from the bone offsets: the arms' by the bones' x (10 / 11, 4 / 5; their size),
/// the legs' by their y (13 / 9, 7 / 3), all made positive.
fn limbs(k: &mut doa2::skeleton::Body, off: [[f32; 3]; 23]) {
    let abs = |v: f32| if 0.0 < v { v } else { -v };
    let lens = [(off[10][0], off[11][0]), (off[4][0], off[5][0]), (off[13][1], off[9][1]), (off[7][1], off[3][1])].map(|(a, b)| (abs(a), abs(b)));
    for (l, (a, b)) in k.limbs.iter_mut().zip(lens) {
        let r = a + b;
        (l.upper, l.lower, l.reach, l.upper2, l.lower2, l.reach2) = (a, b, r, a * a, b * b, r * r);
    }
}
