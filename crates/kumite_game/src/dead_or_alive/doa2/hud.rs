//! The fight HUD: the HUD task 0x2500F8's frame 0x248D98 as the sprites it gives the queue 0x260500 (SLUS_200.71):
//! the timer 0x24A708, the health bars, portraits and names 0x249518, the rounds won 0x24A908 and the round's message
//! 0x24D760 (its big letters 0x251B00), the small texts the fight sets (combos, CRITICAL HIT, COUNTER BLOW: 0x24B220..,
//! their small font 0x2517B0). A sprite's x is in the 640-pixel frame, its y in the 448-line frame (the game's field
//! line x 2).
//!
//! shortcut: the VS HUD only: the tag battles' slide-ins (0x249518's states 2..8, 0x24ADD0), the arcade's (0x24D6D8,
//! CONTINUE, DANGER REACH 0x24D040) and the training modes' 0x3730F8 are not ported; port them with those modes.

use super::commands::Fight;

/// What a sprite shows: a sprite id (the definitions 0x499F10), a small letter's glow `id` in CLUT entry `clut`
/// (0x261C98 sets the definition's +0xE) or player `p`'s portrait (0) / name (1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pic {
    Id(u16),
    Glow(u16, u8),
    Fighter(usize, usize),
}

/// The screen edge a sprite keeps its distance to when the screen is wider than 4:3.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Left,
    Centre,
    Right,
}

/// One queued sprite (0x260500's descriptor): its place, layer +8 (higher in front; in a layer the first queued in
/// front), anchor +9 (low nibble x, high y: 0 the left / top at the place, 1 the centre, 2 the right / bottom), scale
/// +0xC / +0x10 (negative: mirrored) and alpha +0x18 (1.0 the texture's own, PS2 0x80).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    pub pic: Pic,
    pub x: f32,
    pub y: f32,
    pub layer: u8,
    pub anchor: u8,
    pub sx: f32,
    pub sy: f32,
    pub alpha: f32,
    pub edge: Edge,
}

/// The small texts' records the fight sets (HUD memory 0x669C08..), by the side a text is on: its rows 0x669C08 +
/// 0x24p (nine, each the kind on it: 1 combo, 2 counter, 4 combo throw, 5 critical, 6 close, 8 critical hold); the
/// combo 0x669C50 + 0x10p (the hits shown, +4 1 while it runs, its row, frames left); CRITICAL HIT 0x669C70 + 8p and
/// CLOSE HIT 0x669C80 + 8p (row, frames); the counters 0x669C90 + 12p and combo throws 0x669CA8 + 12p (kind, row,
/// frames); CRITICAL HOLD 0x669CC0 + 8p; [64DDA8 + side] the input task's combo throw text on (0x2034C8).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Msgs {
    pub was: [u8; 2],
    pub rows: [[u8; 9]; 2],
    pub combo: [(i32, u8, i32, i32); 2],
    pub critical: [(i32, i32); 2],
    pub close: [(i32, i32); 2],
    pub counter: [(u8, i32, i32); 2],
    pub chain: [(u8, i32, i32); 2],
    pub hold: [(i32, i32); 2],
}

impl Msgs {
    /// 0x24B128: side `p`'s row of `kind`, else the first free one taken (none: 0).
    fn row(&mut self, p: usize, kind: u8) -> i32 {
        let r = &mut self.rows[p];
        if let Some(i) = r.iter().position(|&k| k == kind) {
            return i as i32;
        }
        r.iter().position(|&k| k == 0).map_or(0, |i| {
            r[i] = kind;
            i as i32
        })
    }

    /// 0x24B1B0
    fn free(&mut self, p: usize, kind: u8) {
        self.rows[p].iter_mut().filter(|k| **k == kind).for_each(|k| *k = 0);
    }

    /// 0x24B830 / 0x24BB20 / 0x24BF00 / 0x24C488 (a text new on side `p`): the other side's CRITICAL HIT, CLOSE HIT and
    /// counter and `p`'s CRITICAL HOLD go to their last 8 frames (but one just set, 0x40).
    fn cut(&mut self, p: usize) {
        let cut = |n: &mut i32| {
            if *n >= 9 && *n != 0x40 {
                *n = 8;
            }
        };
        cut(&mut self.critical[p ^ 1].1);
        cut(&mut self.close[p ^ 1].1);
        cut(&mut self.counter[p ^ 1].2);
        cut(&mut self.hold[p].1);
    }

    /// 0x24B7B8: CRITICAL HIT on the side of `v`'s attacker.
    pub fn critical(&mut self, v: usize) {
        let p = v ^ 1;
        self.critical[p] = (self.row(p, 5), 0x40);
        self.cut(p);
    }

    /// 0x24BAA8: CLOSE HIT on the side of `v`'s attacker.
    pub fn close(&mut self, v: usize) {
        let p = v ^ 1;
        self.close[p] = (self.row(p, 6), 0x40);
        self.cut(p);
    }

    /// 0x24BE68: counter `kind` (1 COUNTER BLOW, 2 THROW, 3 HOLD, 4..6 their HI COUNTER) on the side of `v`'s foe.
    /// shortcut: the score of mode 5 (0x2D62B0) is not kept; port it with that mode.
    pub fn counter(&mut self, v: usize, kind: u8) {
        let p = v ^ 1;
        self.counter[p] = (kind, self.row(p, 2), 0x40);
        self.cut(p);
    }

    /// 0x24C410: CRITICAL HOLD on side `p`.
    pub fn hold(&mut self, p: usize) {
        self.hold[p] = (self.row(p, 8), 0x40);
        self.cut(p ^ 1);
    }

    /// 0x24C180: side `p`'s combo throw `kind` (1 COMBO THROW, 2 COMBO HOLD) shown 300 frames from its `start`, else
    /// ended (its last 8).
    pub fn chain(&mut self, p: usize, kind: u8, start: bool) {
        if start {
            self.chain[p] = (kind, self.row(p, 4), 300);
        } else if self.chain[p].2 > 0 {
            self.chain[p].2 = 8;
        }
    }
}

/// The message letters' alpha [64B240] and the big pictures' [64B1E8] (1.995: twice the texture's).
const BRIGHT: f32 = 1.995;

/// The HUD's own state: [669FF8..] the message shown, its frames left and frames shown; per side the rounds-won record
/// 0x669BA8 + 0x10p (+4 the wins at the round's start, +8 the wins, +0xC the newest win's blink count) and the combo
/// flash's [652970 - 0x3DF0 + p] (on) and [.. - 0x3DD0 + 2p] ([64FB40] the frame before);
/// [64E4E1] the frame before (+0x2A). `widths`: the sprites' widths by id (1/16 pixels, the definitions' +8; the big
/// letters' places); `sprites`: its last frame's, in the queue's order.
#[derive(Clone, Debug)]
pub struct Hud {
    pub msg: u8,
    pub count: i32,
    pub age: i32,
    pub wins: [(u8, u8, i32); 2],
    pub flash: [(bool, u16); 2],
    pub was: u8,
    pub widths: Vec<i32>,
    pub sprites: Vec<Sprite>,
}

impl Default for Hud {
    fn default() -> Self {
        Hud { msg: 0xFF, count: -1, age: 0, wins: [(0, 0, 0); 2], flash: [(false, 0); 2], was: 0xFF, widths: Vec::new(), sprites: Vec::new() }
    }
}

/// The English messages (0x4A91A0 + 0x14 n) by [64E4F1].
fn text(msg: u8) -> Option<&'static str> {
    Some(match msg {
        3 | 0x18 => "GAME OVER",
        4 => "GET READY",
        7 | 0x10 => "TIME UP",
        8 => "WINNER",
        9 => "YOU LOSE",
        0xA => "REPLAY",
        0xB => "DRAW",
        0xC => "DOUBLE K.O.",
        0x14 => "FIGHT !!",
        0x15 => "SEMI FINAL",
        0x16 => "FINAL MATCH",
        0x17 => "HIGHLIGHT",
        _ => return None,
    })
}

/// The big font's sprite of a letter (0x4A7420: digits 341.., letters 351.. but Q 631, '!' 376, '?' 377, else 378).
fn letter(c: u8) -> u16 {
    match c.to_ascii_uppercase() {
        c @ b'0'..=b'9' => 341 + u16::from(c - b'0'),
        b'Q' => 631,
        c @ b'A'..=b'Z' => 351 + u16::from(c - b'A') - u16::from(c > b'Q'),
        b'!' => 376,
        b'?' => 377,
        _ => 378,
    }
}

/// 0x251B00: string `s` in the big font at (x, y) (the descriptor's: (pixel - 320 + 2048) x 16, (field line - 112 +
/// 2048) x 16) with the anchor's nibbles, the
/// letters' height scaled by `scale`; `w`: a sprite's width (1/16 pixels). An A next to T, Y or V moves 8 pixels in.
fn big(out: &mut Vec<Sprite>, s: &str, (x, y): (i32, i32), anchor: u8, scale: f32, edge: Edge, w: &dyn Fn(u16) -> i32) {
    let kern = |a: u8, b: u8| {
        let (a, b) = (a.to_ascii_uppercase(), b.to_ascii_uppercase());
        (a == b'A' && matches!(b, b'T' | b'Y' | b'V')) || (b == b'A' && matches!(a, b'T' | b'Y' | b'V'))
    };
    let s = s.as_bytes();
    let mut width = 0i32;
    let mut was = b' ';
    for &c in s {
        if width != 0 {
            width -= 0x20;
        }
        if c == b' ' {
            width += 0xC0;
        } else {
            width += w(letter(c));
            if kern(was, c) {
                width -= 0x80;
            }
        }
        was = c;
    }
    width *= 2;
    let mut x = match anchor & 15 {
        1 => x - width / 2,
        2 => x - width,
        _ => x,
    };
    let y = match anchor >> 4 {
        0 => y + 216,
        2 => y - 216,
        _ => y,
    };
    was = b' ';
    for (k, &c) in s.iter().enumerate() {
        if k != 0 {
            x -= 0x40;
        }
        if c == b' ' {
            x += 0x180;
        } else {
            if kern(was, c) {
                x -= 0x80;
            }
            let id = letter(c);
            out.push(Sprite { pic: Pic::Id(id), x: x as f32 / 16.0 - 1728.0, y: (y as f32 / 16.0 - 1936.0) * 2.0, layer: 8, anchor: 0x10, sx: 2.0, sy: 2.0 * scale, alpha: BRIGHT, edge });
            x += 2 * w(id);
        }
        was = c;
    }
}

/// The small font's sprite of a letter (0x4A7020: digits 256.., letters 266.., '!' 293, else 292); its glow's is 38 on.
fn small_letter(c: u8) -> u16 {
    match c.to_ascii_uppercase() {
        c @ b'0'..=b'9' => 256 + u16::from(c - b'0'),
        c @ b'A'..=b'Z' => 266 + u16::from(c - b'A'),
        b'!' => 293,
        _ => 292,
    }
}

/// 0x2517B0: string `s` in the small font at (x, y) (the descriptor's units, as `big`) with the anchor's nibbles, its
/// letters (layer 6) over their glows (layer 5, centred under them, in CLUT entry `clut`), the height scaled by `sy`;
/// digits 28 / 16 lines higher.
fn small(out: &mut Vec<Sprite>, s: &str, (x, y): (i32, i32), anchor: u8, sy: f32, clut: u8, edge: Edge, w: &dyn Fn(u16) -> i32) {
    let s = s.as_bytes();
    let mut width = s.iter().map(|&c| if c == b' ' { 0x80 } else { w(small_letter(c)) } + 0x20).sum::<i32>();
    if width != 0 {
        width -= 0x20;
    }
    let mut x = match anchor & 15 {
        1 => x - width / 2,
        2 => x - width,
        _ => x,
    };
    let y = match anchor >> 4 {
        0 => y + 60,
        2 => y - 60,
        _ => y,
    };
    let at = |pic, x: i32, y: i32, layer| Sprite { pic, x: x as f32 / 16.0 - 1728.0, y: (y as f32 / 16.0 - 1936.0) * 2.0, layer, anchor: 0x10, sx: 1.0, sy, alpha: 1.0, edge };
    for &c in s {
        if c == b' ' {
            x += 0x80;
        } else {
            let id = small_letter(c);
            let y = if c.is_ascii_digit() { y - 28 } else { y };
            out.push(at(Pic::Id(id), x, y, 6));
            out.push(at(Pic::Glow(id + 38, clut), x + w(id) / 2 - w(id + 38) / 2, y, 5));
            x += w(id);
        }
        x += 0x20;
    }
}

impl Hud {
    /// One frame of the HUD task (crate::dead_or_alive::doa2::frame runs it after the fight's part, before the round task's): `sprites`.
    pub fn frame(&mut self, f: &mut Fight) {
        let mut out = std::mem::take(&mut self.sprites);
        out.clear();
        // 0x249048 ([64E4E1] newly 5; shortcut: not on a change of [64EF60], none in a fight) and 0x249168 (newly 0):
        // 0x24D728 (no message shown), 0x24A818 (the rounds-won records)
        if (f.e4e1 == 5 || f.e4e1 == 0) && self.was != f.e4e1 {
            (self.msg, self.count, self.age) = (0xFF, -1, 0);
            self.wins = [0, 1].map(|p| (f.sides[p].b3, f.sides[p].b3, 0));
            // 0x24B0D8, 0x24B1E8.. (the small texts)
            f.msgs = Msgs { was: f.msgs.was, ..Msgs::default() };
        }
        self.was = f.e4e1;
        // +0x30: not in the phases 3..5 nor scenes [64E4DF] 3 / 4 (the replay, the win)
        if !(3..=5).contains(&f.e4e1) && !matches!(f.e4df, 3 | 4) && !matches!(f.mode, 0x11 | 0x12) {
            // (the modes [64E2E2] 7 / 0xB: not while [64E452])
            if !(matches!(f.e2e2, 7 | 0xB) && f.e452 != 0) {
                self.texts(f, &mut out);
            }
            self.timer(f, &mut out);
            for p in 0..2 {
                self.side(f, p, &mut out);
            }
            self.rounds(f, &mut out);
        }
        self.message(f, &mut out);
        self.sprites = out;
    }

    /// 0x24B220, 0x24BB98, 0x24B8A8, 0x24B5B8, 0x24BF78, 0x24C230: the small texts, side 0's from x 20, side 1's up to
    /// 620, row r at field line 60 + 16r; squashed over their last 8 frames, counted down but while [64E452]. The combo
    /// takes the side's hits (+0x5E, two or more while +0x5D) as "N HIT !" while it runs (with exactly two), then
    /// "N HIT COMBO !"; CRITICAL HIT, CLOSE HIT and the counters hold their 8th last frame while the side's combo runs.
    fn texts(&self, f: &mut Fight, out: &mut Vec<Sprite>) {
        let widths = &self.widths;
        let w = |id: u16| widths.get(usize::from(id)).copied().unwrap_or(0);
        let run = f.e452 == 0;
        let at = |p: usize, row: i32, life: i32, s: &str, clut: u8, out: &mut Vec<Sprite>| {
            let (x, anchor, edge) = if p == 0 { (20, 0x10, Edge::Left) } else { (620, 0x12, Edge::Right) };
            let sy = if life < 8 { life as f32 * 0.125 } else { 1.0 };
            small(out, s, ((x - 320 + 2048) * 16, (row * 16 + 60 - 112 + 2048) * 16), anchor, sy, clut, edge, &w);
        };
        // (the 8th last frame held while the side's combo runs)
        let age = |life: &mut i32, s: &crate::dead_or_alive::doa2::commands::Side| {
            *life = if *life == 8 && s.b5d != 0 && s.b5e >= 2 { 8 } else { *life - 1 };
        };
        let m = &mut f.msgs;
        for p in 0..2 {
            let s = &f.sides[p];
            if s.b5d == 1 && s.b5e >= 2 && m.combo[p].0 < i32::from(s.b5e) {
                let row = m.row(p, 1);
                m.combo[p] = (s.b5e.into(), s.b5d, row, 0x40);
            }
            if (s.b5d == 0 || s.b5f != 0) && m.combo[p].1 == 1 && m.combo[p].0 >= 2 {
                m.combo[p].3 = 0x40;
                m.combo[p].2 = m.row(p, 1);
            }
            let c = &mut m.combo[p];
            if c.3 > 0 {
                if c.1 != 0 {
                    c.3 = c.3.max(8);
                }
                c.0 = c.0.clamp(2, 0x7FFF);
                let text = if c.1 == 0 { format!("{} HIT COMBO !", c.0) } else { format!("{} HIT !", c.0) };
                at(p, c.2, c.3, &text, 0x2E, out);
                if run {
                    c.3 -= 1;
                }
            }
            if c.3 == 0 {
                c.0 = 0;
                m.free(p, 1);
            }
            let c = &mut m.combo[p];
            if c.1 != 0 {
                c.1 = u8::from(s.b5d != 0 && (s.b5f == 0 || s.b5e == 2));
            }
        }
        for p in 0..2 {
            let (kind, row, life) = m.counter[p];
            if life == 0 {
                continue;
            }
            let text = match kind {
                1 => Some(("COUNTER BLOW", 0x32)),
                2 => Some(("COUNTER THROW", 0x2E)),
                3 => Some(("COUNTER HOLD", 0x30)),
                4 => Some(("HI COUNTER BLOW", 0x32)),
                5 => Some(("HI COUNTER THROW", 0x2E)),
                6 => Some(("HI COUNTER HOLD", 0x30)),
                _ => None,
            };
            if let Some((t, clut)) = text {
                at(p, row, life, t, clut, out);
            }
            if run {
                age(&mut m.counter[p].2, &f.sides[p]);
                if m.counter[p].2 <= 0 {
                    m.free(p, 2);
                }
            }
        }
        for (rec, kind, t) in [(&mut m.close, 6, "CLOSE HIT !"), (&mut m.critical, 5, "CRITICAL HIT !")] {
            for p in 0..2 {
                let (row, life) = rec[p];
                if life == 0 {
                    continue;
                }
                at(p, row, life, t, 0x32, out);
                if run {
                    age(&mut rec[p].1, &f.sides[p]);
                    if rec[p].1 <= 0 {
                        m.rows[p].iter_mut().filter(|k| **k == kind).for_each(|k| *k = 0);
                    }
                }
            }
        }
        for p in 0..2 {
            let (kind, row, life) = m.chain[p];
            if life == 0 {
                continue;
            }
            match kind {
                1 => at(p, row, life, "COMBO THROW", 0x2E, out),
                2 => at(p, row, life, "COMBO HOLD", 0x30, out),
                _ => {}
            }
            if run {
                m.chain[p].2 -= 1;
                if m.chain[p].2 <= 0 {
                    m.free(p, 4);
                }
            }
        }
        for p in 0..2 {
            let (row, life) = m.hold[p];
            if life == 0 {
                continue;
            }
            at(p, row, life, "CRITICAL HOLD", 0x30, out);
            if run {
                m.hold[p].1 -= 1;
                if m.hold[p].1 <= 0 {
                    m.free(p, 8);
                }
            }
        }
    }

    /// 0x24A708: the seconds [64E453] in big digits, the hundredths [64E454] in small ones, then ' and " (all nines
    /// with [64E5A6] 5: no time limit).
    fn timer(&self, f: &Fight, out: &mut Vec<Sprite>) {
        let (s, h) = if f.e5a6 == 5 { (99, 99) } else { (u16::from(f.e453), u16::from(f.e454)) };
        let at = |id: u16, x: f32, y: f32| Sprite { pic: Pic::Id(id), x, y, layer: 5, anchor: 0, sx: 1.0, sy: 1.0, alpha: 1.0, edge: Edge::Centre };
        out.extend([at(227 + s / 10 % 10, 276.0, 20.0), at(227 + s % 10, 304.0, 20.0), at(237 + h / 10 % 10, 332.0, 32.0), at(237 + h % 10, 348.0, 32.0), at(247, 332.0, 24.0), at(248, 356.0, 24.0)]);
    }

    /// 0x249518 (a side in its state 1, the VS fight's): the combo's flash, the bar's damage (red 253) and health (green
    /// 252) in 4-pixel pieces over its frame 249, the name and the portrait in its frame 250. The bar is 260 pixels
    /// long; P1's runs left of x 268, P2's right of 372.
    fn side(&mut self, f: &Fight, p: usize, out: &mut Vec<Sprite>) {
        let s = &f.sides[p];
        let edge = if p == 0 { Edge::Left } else { Edge::Right };
        let (x0, y0) = (if p == 0 { 6.0f32 } else { 634.0 }, 12.0f32);
        let max = f32::from(s.e4e8.max(1));
        let mut shown = s.health;
        if s.e5b0 != 0 && s.e4e8 < s.health.wrapping_add(s.b28) {
            shown = s.e4e8.wrapping_sub(s.b28);
        }
        let len = |v: u16| f32::from(v) * 260.0 / max;
        let bar = |id: u16, x: f32, anchor: u8, sx: f32| Sprite { pic: Pic::Id(id), x, y: 2.0 * (y0 + 0.5), layer: 7, anchor, sx, sy: 1.0, alpha: 1.0, edge };
        let end = if p == 0 { (x0 + 262.0) as i16 } else { (x0 - 262.0) as i16 };
        // the flash: 0x2CEC38 / 0x2CEC70 ([64FB40] / [64FB38] while [64FB28] is 1, the combo's start); on when it
        // changes with two hits or more (+0x5E), then every other frame while it is not 0 (and the side has health)
        let now = if s.fb28 == 1 { s.fb40 } else { 0 };
        let from = if s.fb28 == 1 { s.fb38 } else { 0 };
        let fl = &mut self.flash[p];
        if fl.1 != now && s.b5e >= 2 {
            fl.0 = true;
        }
        fl.1 = now;
        if s.health != 0 {
            fl.0 = now != 0 && !fl.0;
            if fl.0 {
                let w = f32::from(now as i16) * 260.0 / (max * 4.0);
                let (x, anchor, sx) = if p == 0 {
                    let x = (f32::from(end) - len(from)) as i16;
                    let sx = if f32::from(end) < f32::from(x) + w * 4.0 { f32::from(end - x) * 0.25 } else { w };
                    (x, 0, sx)
                } else {
                    let x = (f32::from(end) + len(from)) as i16;
                    let sx = if f32::from(x) - w * 4.0 < f32::from(end) { f32::from(x - end) * 0.25 } else { w };
                    (x, 2, sx)
                };
                out.push(Sprite { pic: Pic::Id(253), x: f32::from(x), y: 2.0 * y0, layer: 7, anchor, sx, sy: 1.0, alpha: 0.5, edge });
            }
        }
        if s.e5b0 != 0 {
            let x = if p == 0 { f32::from(end) - len(shown) } else { f32::from(end) + len(shown) };
            out.push(bar(253, x as i32 as f32, if p == 0 { 2 } else { 0 }, len(s.b28) / 4.0));
        }
        out.push(bar(252, f32::from(end), if p == 0 { 2 } else { 0 }, len(shown) / 4.0 + if p == 0 { 0.125 } else { 0.0 }));
        out.push(Sprite { pic: Pic::Id(249), x: x0, y: 2.0 * y0, layer: 7, anchor: if p == 0 { 0 } else { 2 }, sx: 1.0, sy: 1.0, alpha: 1.0, edge });
        // the name: not in the modes [64E2E2] 3 / 5 (but with [64E4E0] 1 and [64E4EC] 0)
        let field = |v: f32| 2.0 * (v * 224.0 / 480.0);
        if (f.e4e0 == 1 && f.e4ec == 0) || !matches!(f.e2e2, 3 | 5) {
            let (x, anchor) = if p == 0 { (76.0, 0) } else { (564.0, 2) };
            out.push(Sprite { pic: Pic::Fighter(p, 1), x, y: field(40.0), layer: 5, anchor, sx: 1.0, sy: 1.0, alpha: 1.0, edge });
        }
        let (x, sx) = if p == 0 { (x0 - 1.0, 1.0) } else { (x0, -1.0) };
        out.push(Sprite { pic: Pic::Fighter(p, 0), x, y: field(41.0), layer: 6, anchor: 0, sx, sy: 1.0, alpha: 1.0, edge });
        let x = if p == 0 { x } else { x + 1.0 };
        out.push(Sprite { pic: Pic::Id(250), x, y: field(41.0) - 1.0, layer: 6, anchor: 0, sx, sy: 1.0, alpha: 1.0, edge });
    }

    /// 0x24A908: with two rounds or more to win ([64E4E5]) a slot 254 a round, P1's leftwards from x 253, P2's
    /// rightwards from 387; a round won 255 in it, the newest blinking 8 frames on, 8 off from its win until its 40th
    /// frame (the tag modes' second row: [64E54D] 9 / 0xB / 0xD / 0xF / 0x12 from the fourth slot on).
    fn rounds(&mut self, f: &Fight, out: &mut Vec<Sprite>) {
        let n = i32::from(f.e4e5);
        if n < 2 {
            return;
        }
        for p in 0..2 {
            let won = f.sides[p].b3;
            let r = &mut self.wins[p];
            if r.1 != won {
                (r.1, r.2) = (won, 8);
            }
            if (1..40).contains(&r.2) {
                r.2 += 1;
            }
            let (step, base) = if p == 0 { (-20, 0xF5) } else { (20, 0x17B) };
            let edge = if p == 0 { Edge::Left } else { Edge::Right };
            for i in 0..n {
                let (mut x, mut y) = (i * step + base + 8, 25);
                if matches!(f.mode, 9 | 0xB | 0xD | 0xF | 0x12) && i >= 3 {
                    (x, y) = (x - 3 * step, y + 8);
                }
                let at = |id: u16, layer: u8| Sprite { pic: Pic::Id(id), x: x as f32, y: 2.0 * y as f32, layer, anchor: 0x11, sx: 1.0, sy: 1.0, alpha: 1.0, edge };
                out.push(at(254, 4));
                if i < i32::from(r.0) || ((r.2 >> 3) & 1 == 1 && i + 1 == i32::from(r.1)) {
                    out.push(at(255, 5));
                }
            }
        }
    }

    /// 0x24D760: the message [64E4F1]: a new one starts its frames ([64E3D0] for most, x 4 GAME OVER, x 0.75 GET READY,
    /// x 0.4 FIGHT, else until the next); its big letters (or picture: K.O. 379, GREAT 380, GREATEST 381, NEW
    /// CHALLENGER 382) at the centre, squashed in its last 8 frames; WINNER / YOU LOSE lower, REPLAY at the bottom
    /// right blinking 6 frames on, 6 off for [64E3D0] frames.
    fn message(&mut self, f: &Fight, out: &mut Vec<Sprite>) {
        let widths = &self.widths;
        let w = |id: u16| widths.get(usize::from(id)).copied().unwrap_or(0);
        let fps = i32::from(f.e3d0);
        if f.e4f1 != self.msg {
            self.msg = f.e4f1;
            self.age = 0;
            let ever = 0x4000_0000;
            self.count = match self.msg {
                3 | 0x18 => fps * 4,
                4 | 0xD => (fps as f32 * 0.75) as i32,
                0x14 => (fps as f32 * 0.4) as i32,
                5 | 6 | 7 | 0xB | 0xC | 0xE | 0xF | 0x10 | 0x15 | 0x16 => fps,
                0xFF => self.count,
                _ => ever,
            };
        }
        let count = self.count;
        if count > 0 {
            let pic = |id: u16| {
                let sy = if count < 8 { count as f32 * 0.25 } else { 2.0 };
                // (no wider than the frame)
                let wide = (w(id) / 16) as f32 * 2.0;
                let sx = if wide > 640.0 { 2.0 * 640.0 / wide } else { 2.0 };
                Sprite { pic: Pic::Id(id), x: 320.0, y: 224.0, layer: 8, anchor: 0x11, sx, sy, alpha: BRIGHT, edge: Edge::Centre }
            };
            let scale = if count < 8 { count as f32 * 0.125 } else { 1.0 };
            match self.msg {
                1 | 0x11..=0x13 => out.push(pic(382)),
                5 => out.push(pic(379)),
                0xE => out.push(pic(380)),
                0xF => out.push(pic(381)),
                8 | 9 => big(out, text(self.msg).unwrap_or(""), (0x8000, 0x8380), 0x11, scale, Edge::Centre, &w),
                0xA => {
                    if self.age >= fps || (self.age / 6) & 1 == 1 {
                        big(out, "REPLAY", (0x9200, 0x8600), 0x22, scale, Edge::Right, &w);
                    }
                }
                m => {
                    if let Some(s) = text(m) {
                        big(out, s, (0x8000, 0x8000), 0x11, scale, Edge::Centre, &w);
                    }
                }
            }
        }
        if ((count - 1) as u32) <= 0x3FFF_FFFE {
            self.count = count - 1;
        }
        if self.count > 0 {
            self.age += 1;
        } else {
            (self.age, self.count) = (0, -1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_big_letters_lay_out_as_the_game() {
        // the big font's widths (the definitions 0x499F10 + 8): F G H L P R E 432, I ! 160, T 448, A 528, Y 512
        let w = |id: u16| match id {
            359 | 376 => 160,
            369 => 448,
            351 => 528,
            374 => 512,
            _ => 432,
        };
        let at = |s: &str, xy: (i32, i32), anchor: u8| {
            let mut out = Vec::new();
            big(&mut out, s, xy, anchor, 1.0, Edge::Centre, &w);
            out.iter().map(|s| (s.x, s.y)).collect::<Vec<_>>()
        };
        // the ee run's queue: FIGHT !! at frame 3890, REPLAY at 3283
        let fight = at("FIGHT !!", (0x8000, 0x8000), 0x11);
        assert_eq!(fight.iter().map(|p| p.0).collect::<Vec<_>>(), [183.0, 233.0, 249.0, 299.0, 349.0, 421.0, 437.0]);
        assert_eq!(fight[0].1, 224.0);
        let replay = at("REPLAY", (0x9200, 0x8600), 0x22);
        assert_eq!(replay.iter().map(|p| p.0).collect::<Vec<_>>(), [298.0, 348.0, 398.0, 448.0, 498.0, 552.0]);
        assert_eq!(replay[0].1, 389.0);
    }
}

/// Cross-fight: side `p`'s half of the VS HUD (0x249518 and 0x24A908 without the combo flash) from the shared match:
/// its health and the red of the last damage as parts of the bar (0..1), its rounds won of `rounds` and whether its
/// newest win blinks off this frame. The fighter's portrait and name are `Pic::Fighter(p, ..)`.
pub fn cross_side(p: usize, health: f32, damage: f32, wins: u32, rounds: u32, blink_off: bool) -> Vec<Sprite> {
    let edge = if p == 0 { Edge::Left } else { Edge::Right };
    let (x0, y0) = (if p == 0 { 6.0f32 } else { 634.0 }, 12.0f32);
    let end = if p == 0 { x0 + 262.0 } else { x0 - 262.0 };
    let (health, damage) = (health.clamp(0.0, 1.0), damage.clamp(0.0, 1.0));
    let bar = |id: u16, x: f32, anchor: u8, sx: f32| Sprite { pic: Pic::Id(id), x, y: 2.0 * (y0 + 0.5), layer: 7, anchor, sx, sy: 1.0, alpha: 1.0, edge };
    let mut out = Vec::new();
    if damage > health {
        let x = if p == 0 { end - 260.0 * health } else { end + 260.0 * health };
        out.push(bar(253, x.trunc(), if p == 0 { 2 } else { 0 }, 260.0 * (damage - health) / 4.0));
    }
    out.push(bar(252, end, if p == 0 { 2 } else { 0 }, 260.0 * health / 4.0 + if p == 0 { 0.125 } else { 0.0 }));
    out.push(Sprite { pic: Pic::Id(249), x: x0, y: 2.0 * y0, layer: 7, anchor: if p == 0 { 0 } else { 2 }, sx: 1.0, sy: 1.0, alpha: 1.0, edge });
    let field = |v: f32| 2.0 * (v * 224.0 / 480.0);
    let (x, anchor) = if p == 0 { (76.0, 0) } else { (564.0, 2) };
    out.push(Sprite { pic: Pic::Fighter(p, 1), x, y: field(40.0), layer: 5, anchor, sx: 1.0, sy: 1.0, alpha: 1.0, edge });
    let (x, sx) = if p == 0 { (x0 - 1.0, 1.0) } else { (x0, -1.0) };
    out.push(Sprite { pic: Pic::Fighter(p, 0), x, y: field(41.0), layer: 6, anchor: 0, sx, sy: 1.0, alpha: 1.0, edge });
    let x = if p == 0 { x } else { x + 1.0 };
    out.push(Sprite { pic: Pic::Id(250), x, y: field(41.0) - 1.0, layer: 6, anchor: 0, sx, sy: 1.0, alpha: 1.0, edge });
    if rounds >= 2 {
        let (step, base) = if p == 0 { (-20, 0xF5) } else { (20, 0x17B) };
        for i in 0..rounds as i32 {
            let x = (i * step + base + 8) as f32;
            let at = |id: u16, layer: u8| Sprite { pic: Pic::Id(id), x, y: 50.0, layer, anchor: 0x11, sx: 1.0, sy: 1.0, alpha: 1.0, edge };
            out.push(at(254, 4));
            if i < wins as i32 && !(blink_off && i + 1 == wins as i32) {
                out.push(at(255, 5));
            }
        }
    }
    out
}

/// Cross-fight: the timer (0x24A708) at `frames` left, 99 with no limit.
pub fn cross_timer(frames: Option<u32>) -> Vec<Sprite> {
    let (s, h) = frames.map_or((99, 99), |f| ((f / 60).min(99) as u16, (f % 60 * 100 / 60) as u16));
    let at = |id: u16, x: f32, y: f32| Sprite { pic: Pic::Id(id), x, y, layer: 5, anchor: 0, sx: 1.0, sy: 1.0, alpha: 1.0, edge: Edge::Centre };
    vec![at(227 + s / 10 % 10, 276.0, 20.0), at(227 + s % 10, 304.0, 20.0), at(237 + h / 10 % 10, 332.0, 32.0), at(237 + h % 10, 348.0, 32.0), at(247, 332.0, 24.0), at(248, 356.0, 24.0)]
}

/// Cross-fight: message `msg` ([64E4F1]'s codes: 4 GET READY, 0x14 FIGHT !!, 5 K.O., 0xE GREAT, 7 TIME UP, 0xC DOUBLE
/// K.O., 0xB DRAW) at full size as 0x24D760 draws it, `w` the sprites' widths (1/16 pixels).
pub fn cross_message(msg: u8, w: &dyn Fn(u16) -> i32) -> Vec<Sprite> {
    let pic = |id: u16| {
        let wide = (w(id) / 16) as f32 * 2.0;
        let sx = if wide > 640.0 { 2.0 * 640.0 / wide } else { 2.0 };
        Sprite { pic: Pic::Id(id), x: 320.0, y: 224.0, layer: 8, anchor: 0x11, sx, sy: 2.0, alpha: BRIGHT, edge: Edge::Centre }
    };
    let mut out = Vec::new();
    match msg {
        5 => out.push(pic(379)),
        0xE => out.push(pic(380)),
        m => {
            if let Some(s) = text(m) {
                big(&mut out, s, (0x8000, 0x8000), 0x11, 1.0, Edge::Centre, w);
            }
        }
    }
    out
}

#[cfg(test)]
mod cross_tests {
    use super::*;

    #[test]
    fn cross_side_mirrors_p2_and_marks_rounds() {
        let a = cross_side(0, 0.5, 0.75, 1, 2, false);
        let b = cross_side(1, 0.5, 0.75, 1, 2, false);
        let bar = |v: &[Sprite]| *v.iter().find(|s| s.pic == Pic::Id(252)).unwrap();
        assert_eq!((bar(&a).x, bar(&a).anchor, bar(&b).x, bar(&b).anchor), (268.0, 2, 372.0, 0));
        assert_eq!(bar(&b).sx, 32.5);
        assert_eq!(a.iter().filter(|s| s.pic == Pic::Id(253)).count(), 1);
        assert_eq!(a.iter().filter(|s| s.pic == Pic::Id(255)).count(), 1);
        assert_eq!(cross_side(0, 0.5, 0.75, 1, 2, true).iter().filter(|s| s.pic == Pic::Id(255)).count(), 0);
        assert_eq!(cross_timer(Some(61 * 60 + 30)).first().unwrap().pic, Pic::Id(233));
        assert_eq!(cross_message(5, &|_| 0).first().unwrap().pic, Pic::Id(379));
        assert_eq!(cross_message(0x14, &|_| 432).len(), 7);
    }
}
