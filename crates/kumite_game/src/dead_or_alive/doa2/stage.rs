//! What a stage's own draw code shows of it by the camera (drawing only: nothing here is fought with).

use super::vmath::{normalize, sin16, Mat};
use crate::dead_or_alive::doa2;
use serde_json::Value;

/// A wall chunk 0x32E568 (stage 12's draw) shows by the eye: its point and outward normal (the stage's frame, the
/// floor at y 0), and whether it fades in (record +0xB == 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub chunk: u32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub fade: bool,
}

/// A stage's walls (stage_data/index.json's "walls"; none, or not that shape: none).
pub fn walls(v: &Value) -> Vec<Wall> {
    let f3 = |v: &Value| Some([v[0].as_f64()? as f32, v[1].as_f64()? as f32, v[2].as_f64()? as f32]);
    let wall = |w: &Value| Some(Wall { chunk: u32::try_from(w["chunk"].as_u64()?).ok()?, point: f3(&w["point"])?, normal: f3(&w["normal"])?, fade: w["fade"].as_bool()? });
    v.as_array().map(|a| a.iter().filter_map(wall).collect()).unwrap_or_default()
}

impl Wall {
    /// 0x32E6E8..: d = normalize(eye - point) . normal (0x379648, 0x3793F0); a fading wall is drawn whole at d >= 0.5,
    /// by 2 d through 0x2A9308 above 0, else not; the others whole at d >= 0. None: not drawn.
    pub fn alpha(&self, eye: [f32; 3]) -> Option<f32> {
        let v = normalize([eye[0] - self.point[0], eye[1] - self.point[1], eye[2] - self.point[2], 0.0]);
        let d = (v[0] * self.normal[0] + v[1] * self.normal[1]) + v[2] * self.normal[2];
        match self.fade {
            true if d < 0.5 && 0.0 < d => Some(d + d),
            true => (0.5 <= d).then_some(1.0),
            false => (0.0 <= d).then_some(1.0),
        }
    }
}

/// Stage 9's draw code 0x325578's state: its clock [6530E8], the clock 0x329F20 placed the shaft by (a replay's record
/// sets the clock after it), its turn [6530F8] (0x8000 in the intro's second side's turn), the moving object's place
/// [67FA08] (0..8) and the camera's yaw [64E46C] and pitch [64E468].
#[derive(Clone, Copy, Debug)]
pub struct Nine {
    pub t: i32,
    pub shaft: i32,
    pub turn: i32,
    pub pick: i32,
    pub yaw: i32,
    pub pitch: i32,
}

impl Nine {
    /// The fight's after its step, the clock `before` it: in a replay ([64E4E1] 3) the clock is the record's, set after
    /// 0x329F20 placed the shaft by the one before. shortcut: the moving object's place [67FA08] taken as 1 (not drawn;
    /// the game's is 0 an eighth of the time): keeping it in the Fight needs its RAM fixtures made again (their hash is
    /// the Fight's every field); upgrade with their next making.
    pub fn of(f: &doa2::commands::Fight, before: i32) -> Nine {
        let turn = if f.x3100[0] == 2 && f.x3100[1] != 2 { 0x8000 } else { 0 };
        Nine { t: f.x30e8, shaft: if f.e4e1 == 3 { before } else { f.x30e8 }, turn, pick: 1, yaw: f.cam.e46c, pitch: f.cam.e468 }
    }
}

/// Stage 9's intro tables (s09_dat.bin, 0x325020: the 30 offsets at the file's [+0xC], less 0x0C0D0F38, into
/// [gp+0x7A8..0x81C]): 0x21C f32 each, read at the clock (to 0x21B, [6530E4]).
#[derive(Clone, Debug, Default)]
pub struct Intro(Vec<Vec<f32>>);

impl Intro {
    /// From the stage's data file; None when not that shape.
    pub fn new(data: &[u8]) -> Option<Intro> {
        let u32at = |o: usize| Some(u32::from_le_bytes(data.get(o..o.checked_add(4)?)?.try_into().ok()?));
        let head = usize::try_from(u32at(0xC)?).ok()?;
        let table = |k: usize| {
            let at = head.checked_add(usize::try_from(u32at(head.checked_add(4 * k)?)?.wrapping_sub(0x0C0D_0F38)).ok()?)?;
            Some(data.get(at..)?.get(..0x21C * 4)?.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
        };
        (0..30).map(table).collect::<Option<_>>().map(Intro)
    }

    /// Table `k` ([gp+0x7A8 + 4k]) at clock `t`.
    fn at(&self, k: usize, t: i32) -> f32 {
        self.0.get(k).and_then(|v| v.get(t.clamp(0, 0x21B) as usize)).copied().unwrap_or(0.0)
    }
}

/// The intro's angles: degrees to the circle's 0x10000 as the game's soft doubles do (x 65536.0 / [63C220] 360.0, cut).
fn turned(deg: f32) -> i32 {
    (f64::from(deg) * 65536.0 / 360.0) as i32
}

/// 0x5E7828 / 0x5E7838 / 0x5E7848 / 0x5E7858: where the shaft is at the clock's 0x5DB, 0x707 and 0x77F, and the
/// moving object's start.
const STOP: [[f32; 3]; 4] = [[0.0, 20.0, 71.0], [0.0, 45.0, 121.0], [0.0, 70.0, 171.0], [63.0, 26.75, 79.5]];

/// 0x329F20: where the shaft has gone by clock `t` ([67F9C0]: down 20 by 0x3BF, along by 0x5DB, then on and on) and
/// the moving object's place ([67F9D0], from 0x707).
fn travel(t: i32) -> ([f32; 3], [f32; 3]) {
    let [a, b, c, e] = STOP;
    let p = match t {
        ..0x21B => [0.0; 3],
        0x21B..0x3BF => [0.0, 20.0 / 420.0 * (t - 0x21B) as f32, 0.0],
        0x3BF..0x3FB => [0.0, 20.0, 0.0],
        0x3FB..0x5DB => {
            let s = (t - 0x3FB) as f32;
            [a[0] / 480.0 * s, (a[1] - 20.0) / 480.0 * s + 20.0, a[2] / 480.0 * s]
        }
        0x5DB..0x617 => a,
        0x617..0x707 => {
            let s = (t - 0x617) as f32;
            let s = s * s / 57600.0;
            std::array::from_fn(|k| (b[k] - a[k]) * s + a[k])
        }
        _ => {
            let (s, d) = ((t - 0x707) as f32, std::array::from_fn::<f32, 3, _>(|k| (c[k] - b[k]) / 120.0));
            return (std::array::from_fn(|k| d[k] * s + b[k]), [e[0], d[1] * 3.5 * s + e[1], d[2] * 3.5 * s + e[2]]);
        }
    };
    (p, e)
}

/// 0x5E71F8 / 0x5E71B8 / 0x5E7178 / 0x5E72C0 / 0x5E7258 / 0x5E7278 / 0x5E7370 / 0x5E73F8 / 0x5E7410: stage 9's chunk
/// lists (table numbers).
const L71F8: [u32; 24] = [18, 20, 21, 22, 23, 24, 28, 73, 74, 75, 76, 86, 87, 88, 89, 139, 140, 160, 161, 162, 163, 178, 185, 186];
const L71B8: [u32; 15] = [19, 29, 26, 27, 56, 57, 78, 146, 147, 148, 149, 150, 187, 188, 189];
const L7178: [u32; 15] = [60, 61, 62, 63, 81, 151, 152, 153, 159, 164, 165, 179, 180, 182, 183];
const L72C0: [u32; 43] =
    [77, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 6, 7, 8, 9, 10, 11, 171, 173, 176, 80, 30, 31, 32, 141];
const L7258: [u32; 8] = [129, 130, 131, 132, 133, 167, 170, 175];
const L7278: [u32; 17] = [124, 120, 121, 122, 123, 125, 126, 127, 128, 154, 155, 156, 157, 158, 168, 174, 177];
const L7370: [u32; 32] = [34, 35, 36, 37, 38, 39, 45, 46, 47, 52, 55, 119, 124, 129, 130, 131, 132, 133, 114, 115, 116, 117, 118, 170, 171, 175, 176, 80, 30, 31, 32, 141];
const L73F8: [u32; 5] = [4, 3, 2, 1, 0];

/// The matrix 0x325578 draws with and what it has drawn: (chunk table number, matrix).
struct Pen {
    m: Mat,
    out: Vec<(u32, Mat)>,
}

impl Pen {
    fn draw(&mut self, k: &[u32]) {
        self.out.extend(k.iter().map(|&k| (k, self.m)));
    }

    /// 0x325CB0 / 0x325B20's end / 0x325A90's: the shaft's rungs 80 and 141 up a tile, 5 by 10 apart.
    fn rungs(&mut self, n: usize, both: bool) {
        for _ in 0..n {
            self.m.translate([0.0, 5.0, 10.0]);
            self.draw(if both { &[80, 141] } else { &[141] });
        }
    }

    /// 0x325B20: a shaft tile (the lists the camera's yaw `yaw` faces; `top`: without its rungs).
    fn tile(&mut self, yaw: i32, top: bool) {
        self.draw(&[119]);
        self.draw(&L72C0);
        let v = yaw as u32;
        if v.wrapping_sub(0x9000) >= 0x3001 {
            self.draw(&L7258);
        }
        if v.wrapping_sub(0x7000) >= 0x5001 {
            self.draw(&L7278);
        }
        if v.wrapping_sub(0x2001) <= 0xBFFE && !top {
            self.rungs(4, true);
            self.m.translate([0.0, -20.0, -40.0]);
        }
    }
}

/// Stage 13, the lower hall. The PS2 draws the lists at 0x5E8918,
/// 0x5E8928, 0x5E8978 and 0x5E8968, then chooses one of each pair
/// at 0x5E8990 by the eye's depth. Drawing the entire model at the
/// origin puts the upper chamber (153/154) around the fighters.
pub fn thirteen(eye: [f32; 3]) -> Vec<(u32, Mat)> {
    let z = eye[2];
    let mut m = Mat::IDENTITY;
    m.translate([0., 1., 0.]);
    let mut draws = Vec::with_capacity(96);
    let mut add = |chunks: &[u32]| draws.extend(chunks.iter().map(|&c| (c, m)));
    add(&[138, 139, 140, 142, 143, 144, 145, 146]);
    add(&[169, 170, 171, 172, 41, 176, 167, 168, 141, 66, 67, 68, 69, 71, 73, 75, 76, 77, 78, 79, 80, 81, 83, 84, 85, 86, 88, 90, 92, 93, 94, 174]);
    add(&[74, 91, 72, 89, 70, 87]);
    if z > -38. {
        add(&[39, 40, 157, 158, 155, 156, 95, 96]);
    }
    for (front, back, plane) in [(42, 43, -20.91452), (44, 45, -6.30553), (46, 47, -6.30553), (49, 48, -20.91452), (50, 51, -20.91452), (52, 53, -20.91452), (64, 65, -20.91452)] {
        add(&[if z < plane { back } else { front }]);
    }
    // 0x32F000: eight intact columns. The fade and broken variants
    // still need the obstruction and impact tests.
    for i in 0..8 {
        let n = i % 4;
        let plane = [-35.12347, -20.91452, -6.30553, 8.10344][n];
        add(&[159 + 2 * n as u32 + (i / 4) as u32]);
        if n < 3 {
            add(&[147 + n as u32 + 3 * (i / 4) as u32]);
        }
        add(&[97 + 3 * i as u32 + if z < plane { 2 } else { 0 }]);
    }
    if z >= -38. {
        add(&[137, 134, 136, 135]);
    }
    // 0x32F6E0: five instances of 129 spaced across the end wall.
    add(&[130, 131]);
    for dx in [0., 2.95, 5.9, 8.85, 11.8] {
        let mut at = m;
        at.translate([dx, 0., 0.]);
        draws.push((129, at));
    }
    draws.extend([82, 132, 133].map(|c| (c, m)));
    draws
}

#[test]
fn lower_hall_selects_one_wall_and_one_column_view() {
    for (z, visible, hidden) in [(3.3, [42, 97, 108], [43, 99, 106]), (-42., [43, 99, 108], [42, 97, 106])] {
        let draws = thirteen([0., 1., z]);
        let has = |n| draws.iter().any(|(c, _)| *c == n);
        assert!(visible.into_iter().all(has));
        assert!(hidden.into_iter().all(|n| !has(n)));
        assert!(!has(153) && !has(154));
        assert_eq!(draws.iter().filter(|(c, _)| *c == 129).count(), 5);
    }
}

/// What stage 9's draw code 0x325578 draws: the shaft moving past by the clock (0x329F20), from its tiles 25 up and 50
/// along apart, then the lift standing (its doors and lamps); before it the intro (`intro`'s tables: the lift's doors
/// opening, the pit's machinery); its flare is `flare`. shortcut: the lamps' states
/// (0x328908; all lit, 0x23 0), the door shown [6530F0] (all, -1: the only one seen) and the draws' colours and blending (0x2A9EA8, 0x30AC98) are not ported.
pub fn nine(n: &Nine, intro: Option<&Intro>) -> Vec<(u32, Mat)> {
    let t = n.t;
    let (p, q) = travel(n.shaft);
    let mut s0 = Mat::IDENTITY;
    s0.translate([-p[0], 1.0 - p[1], -p[2]]);
    s0.rot_y(n.turn);
    let mut d = Pen { m: s0, out: Vec::new() };
    // 0x327BA8: the lift's shaft walls, the cage going down (till 0x437) and its two wheels turning
    let walls = |d: &mut Pen| {
        d.m = s0;
        if t >= 0x1F {
            d.draw(&[25]);
        }
        d.draw(&L71F8);
        d.draw(&L71B8);
        if t < 0x437 {
            let y = (t - 0x21B) as f32 * -0.047_619_05;
            d.m.translate([0.0, y, 0.0]);
            d.draw(&[79]);
            for (x, a) in [(-4.125, t << 9), (4.125, (-t) << 9)] {
                d.m = s0;
                d.m.translate([x, y + 33.5, 15.5]);
                d.m.rot_y(a);
                d.draw(&[82, 90]);
            }
        }
    };
    // 0x327DE8: the gates sliding open (0x3BF..0x437) and shut (0x5DB..0x653)
    let gates = |d: &mut Pen| {
        d.m = s0;
        d.draw(&L7178);
        let x = match t {
            ..0x3BF => 0.0,
            0x3BF..0x437 => (t - 0x3BF) as f32 * -0.25,
            0x437..0x5DB => -30.0,
            0x5DB..0x653 => (t - 0x5DB) as f32 * 0.25 + -30.0,
            _ => 0.0,
        };
        d.m.translate([x, 0.0, 0.0]);
        d.draw(&[58]);
        d.m.translate([x * -2.0, 0.0, 0.0]);
        d.draw(&[59]);
    };
    // 0x325A90: the tile's top
    let top = |d: &mut Pen| {
        d.draw(&[80, 141, 170, 171, 77]);
        d.rungs(2, false);
    };
    let up = [0.0, 25.0, 50.0];
    let v = |k: usize| intro.map_or(0.0, |i| i.at(k, t));
    // 0x3267A0: the pit's machinery (from 0x2BD only with the camera's pitch 0x1000..0x2000)
    if t < 0x437 && (t < 0x2BD || (n.pitch as u32).wrapping_sub(0x1000) <= 0x1000) && intro.is_some() {
        for (k, a) in [0, 0x4000, 0x8000, 0xC000].into_iter().enumerate() {
            d.m = s0;
            d.m.rot_y(a);
            d.m.translate([0.0, 0.5, v(8 + k) - 4.0]);
            d.draw(&[12]);
        }
        // the arms (64) and their three fingers (33) each: tables (y, z, arm's turn, fingers') 0x7D8.. / 0x7E8..
        for (x, [y, z, r, f]) in [(0.0, [12, 13, 14, 15]), (2.0, [16, 17, 19, 18]), (-2.0, [16, 17, 19, 18]), (4.0, [12, 13, 14, 15]), (-4.0, [12, 13, 14, 15])] {
            d.m = s0;
            d.m.translate([x, v(y), v(z) - 4.0]);
            d.m.rot_x(0xF000);
            d.m.rot_z(turned(v(r)));
            d.m.translate([0.0, 0.0, 0.5]);
            let arm = d.m;
            d.draw(&[64]);
            for a in [0, 0x5555, 0xAAAA] {
                d.m = arm;
                d.m.rot_z(a);
                d.m.translate([0.0, 0.0, 0.4]);
                d.m.rot_x(turned(v(f)));
                d.draw(&[33]);
            }
        }
        if t < 0x186 {
            // tables (y, z, turns about z, y, x) 0x7F8.. / 0x80C..
            for (x, [y, z, c, b, a]) in [(0.0, [20, 21, 24, 23, 22]), (2.0, [28, 29, 27, 26, 25]), (-2.0, [28, 29, 27, 26, 25]), (4.0, [20, 21, 24, 23, 22]), (-4.0, [20, 21, 24, 23, 22])] {
                d.m = s0;
                d.m.translate([x, v(y), v(z) - 4.0]);
                d.m.rot_z(turned(v(c)));
                d.m.rot_y(turned(v(b)));
                d.m.rot_x(turned(v(a)));
                d.m.translate([0.0, 0.0, 0.5]);
                d.draw(&[138]);
            }
        }
        // the hatches, two a side, turned by the doors' tables 0x7B8..
        for (k, a) in [0, 0x4000, 0x8000, 0xC000].into_iter().enumerate() {
            for x in [4.0, -4.0] {
                d.m = s0;
                d.m.rot_y(a);
                d.m.translate([x, -0.5, -16.0]);
                d.m.rot_x(turned(v(4 + k)));
                d.draw(&[5]);
            }
        }
    }
    match t {
        ..0x437 => {
            walls(&mut d);
            gates(&mut d);
        }
        0x437..0x514 => {
            walls(&mut d);
            gates(&mut d);
            d.m = s0;
            // 0x325CB0: the shaft's foot
            d.draw(&L7370);
            d.draw(&[53, 54]);
            d.rungs(4, true);
            d.m.translate([0.0, -20.0, -40.0]);
            d.m.translate(up);
            top(&mut d);
        }
        0x514..0x653 => {
            walls(&mut d);
            gates(&mut d);
            d.m = s0;
            d.tile(n.yaw, false);
            d.m.translate(up);
            top(&mut d);
        }
        0x653..0x707 => {
            gates(&mut d);
            d.m = s0;
            d.tile(n.yaw, false);
            d.m.translate(up);
            d.tile(n.yaw, false);
        }
        _ => {
            if n.pick == 0 {
                d.m.translate(q);
                d.draw(&[83]);
            }
            d.m = s0;
            d.tile(n.yaw, true);
            for _ in 0..2 {
                d.m.translate(up);
                d.tile(n.yaw, false);
            }
            d.m.translate(up);
            top(&mut d);
        }
    }
    // the lift (0x3259AC..): it stands
    let mut s0 = Mat::IDENTITY;
    s0.translate([0.0, 1.0, 0.0]);
    s0.rot_y(n.turn);
    if t < 0x21B && intro.is_some() {
        // 0x325FC4: the intro's floor, the four doors opening (tables 0x7A8.. their places, 0x7B8.. their turns; the
        // first's lamps 65.. until 0x186) and the corners
        d.m = s0;
        d.draw(&[142, 143, 144, 145]);
        for (k, a) in [0, 0x4000, 0x8000, 0xC000].into_iter().enumerate() {
            d.m = s0;
            d.m.rot_y(a);
            d.m.translate([0.0, 0.0, if k == 2 { -v(2) } else { v(k) } - 4.0]);
            d.m.rot_x(turned(v(4 + k)));
            // 0x326520: 137 with ALPHA (0, 2, 0, 1)
            d.draw(if k == 0 && t < 0x186 { &[65, 67, 69, 71] } else { &[66, 68, 70, 72, 137] });
        }
        // 0x326700
        for (x, z, a) in [(-8.25, 8.25, 0x2000), (-8.25, -8.25, 0xE000), (8.25, 8.25, 0x6000), (8.25, -8.25, 0xA000)] {
            d.m = s0;
            d.m.translate([x, 0.5, z]);
            d.m.rot_y(a);
            d.draw(&[85, 84]);
        }
    }
    if t >= 0x21B {
        // 0x326334: the floor, the four doors (0x325D88 their five lamps each, 0x3265A0 / 0x325E58 drawn) and corners
        d.m = s0;
        d.draw(&[48, 49, 50, 51]);
        let mut lamps = Vec::new();
        for k in 0..4 {
            d.m = s0;
            d.m.rot_y(k << 14);
            d.m.translate([0.0, 0.0, -16.0]);
            let door = d.m;
            for o in [[-4.0, 1.096, 5.1], [2.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 0.0]] {
                d.m.translate(o);
                lamps.push(d.m);
            }
            d.m = door;
            d.draw(&[40, 41, 42, 43]);
            d.draw(&L73F8);
        }
        for (x, z, a) in [(-8.25, 8.25, 0x2000), (-8.25, -8.25, 0xE000), (8.25, 8.25, 0x6000), (8.25, -8.25, 0xA000)] {
            d.m = s0;
            d.m.translate([x, 0.5, z]);
            d.m.rot_y(a);
            d.draw(&[44, 84]);
        }
        for m in lamps {
            d.m = m;
            d.draw(&[134, 135]);
        }
    }
    d.out
}

/// 0x32A748 (stage 9's, after its draws): the flare, chunk 233 placed before the camera `c` by 0x30AD10 and added
/// (ALPHA (0, 2, 0, 1), 0x2A94D8 by its alpha), its batch colour set by 0x32A690 (x 128 into qw2), at the clock `t`:
/// 0x21B..0x5DB colour ([64C120] 0.7, [64C11C] 0.3, 0.3), alpha |sin(t << 9 + 0x6000)| x [64C124] 0.4; 0x5DB..0x617 the
/// same from [64C12C] / [64C128] / [64C130] by |sin(t << 9 + 0x4000)|, faded by (0x617 - t) / 60; from 0x707 (0.5,
/// 0.75, 1.25), alpha 0.5 |sin(0x111 t)| |sin(yaw)|; [64C138] / [64C140] 0.301 ahead, [64C134] / [64C13C] 0.57 wide.
/// The chunk's colour, alpha and matrix; None when not drawn.
pub fn flare(t: i32, c: &doa2::camera::Camera) -> Option<(u32, Mat, [f32; 4])> {
    let (colour, a) = match t {
        0x21B..=0x5DA => ([0.7, 0.3, 0.3], sin16((t << 9) + 0x6000).abs() * 0.4),
        0x5DB..=0x616 => ([0.7, 0.3, 0.3], sin16((t << 9) + 0x4000).abs() * 0.4 * (0x617 - t) as f32 / 60.0),
        0x707.. => ([0.5, 0.75, 1.25], sin16(t.wrapping_mul(0x111)).abs() * 0.5 * sin16(c.e46c).abs()),
        _ => return None,
    };
    Some((233, before_eye(c), [colour[0], colour[1], colour[2], a]))
}

/// 0x30AD10 with 0.301 and 0.57 (stage 9's [64C138] / [64C134], stage 2's [64BD2C] / [64BD28]): at the eye, 0.301
/// along the view, turned as the camera (yaw, pitch back, roll), sized 0.57 tan(fov / 2).
fn before_eye(c: &doa2::camera::Camera) -> Mat {
    let d = normalize([c.e490[0] - c.e480[0], c.e490[1] - c.e480[1], c.e490[2] - c.e480[2], 0.0]);
    let (ahead, wide) = (f32::from_bits(0x3E9A_1CAC), f32::from_bits(0x3F11_EB85));
    let mut m = Mat::IDENTITY;
    m.translate(c.e480);
    m.translate([d[0] * ahead, d[1] * ahead, d[2] * ahead]);
    m.rot_y(c.e46c);
    m.rot_x(-c.e468);
    m.rot_z(c.e470);
    let k = doa2::vmath::tan16(turned(c.e4a0 * 0.5));
    m.scale([wide * k, wide * k, 1.0]);
    m
}

/// 0x5E5830: stage 2's wall panels' steps from a wall's frame (each from the one before).
const PANELS2: [[f32; 3]; 5] = [[-4.0, 1.096, 5.1], [2.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
/// 0x5E5020: stage 2's 8 lamps 0x6782E8 as its load 0x314CCC sets them (x, z, turn about y +0x14; y 7 from 0x317CA0).
const LAMPS2: [(f32, f32, i32); 8] =
    [(0.0, -14.0, 0), (-14.0, 0.0, 0x4000), (0.0, 14.0, 0x8000), (14.0, 0.0, 0xC000), (-12.5, -12.5, 0x2000), (-12.5, 12.5, 0x6000), (12.5, 12.5, 0xA000), (12.5, -12.5, 0xE000)];
/// 0x5E5220: the lamps' beams (x, y, z, the turn about y +0x14).
const BEAMS2: [([f32; 3], i32); 8] = [
    ([-11.25, 6.1, -11.25], 0x2000),
    ([-11.25, 6.1, 11.25], 0x6000),
    ([11.25, 6.1, 11.25], 0xA000),
    ([11.25, 6.1, -11.25], 0xE000),
    ([0.0, 6.1, -12.2], 0),
    ([-12.2, 6.1, 0.0], 0x4000),
    ([0.0, 6.1, 12.2], 0x8000),
    ([12.2, 6.1, 0.0], 0xC000),
];
/// 0x5E5120 / 0x5E5320: the lamps and beams under the roof (x, y, z and the turn about y +0x14 of each; about x +0x10
/// 0x2000).
const HIGH2: [([f32; 3], i32, [f32; 3], i32); 8] = [
    ([11.5, 20.0, -11.5], 0xE000, [-10.5, 18.5, -10.5], 0x2000),
    ([-11.5, 20.0, 11.5], 0x6000, [-10.5, 18.5, 10.5], 0x6000),
    ([11.5, 20.0, 11.5], 0xA000, [10.5, 18.5, 10.5], 0xA000),
    ([-11.5, 20.0, -11.5], 0x2000, [10.5, 18.5, -10.5], 0xE000),
    ([0.0, 20.0, -12.0], 0, [0.0, 18.5, -10.5], 0),
    ([-12.0, 20.0, 0.0], 0x4000, [-10.5, 18.5, 0.0], 0x4000),
    ([0.0, 20.0, 12.0], 0x8000, [0.0, 18.5, 10.5], 0x8000),
    ([12.0, 20.0, 0.0], 0xC000, [10.5, 18.5, 0.0], 0xC000),
];

/// 0x317D20: the wall stage 2's eye is outside of ([65301E]: of the nearest of 0x5E5BD0's 4 points, the eye past 10 m
/// on its side; else None) and the corners 43 left out ([653028 + i]: that set and the eye within 60 (squared, 0x371F38)
/// of 0x5E5B90 + 16 i).
fn outside2(eye: [f32; 3]) -> (Option<usize>, [bool; 4]) {
    let near = |p: [f32; 2]| {
        let (x, z) = (eye[0] - p[0], eye[2] - p[1]);
        x * x + 0.0 * 0.0 + z * z
    };
    let mut best = (0, 10_000_000.0);
    for (i, p) in [[0.0, -10.0], [-10.0, 0.0], [0.0, 10.0], [10.0, 0.0]].into_iter().enumerate() {
        let d = near(p);
        if d < best.1 {
            best = (i, d);
        }
    }
    let out = match best.0 {
        0 => eye[2] < -10.0,
        1 => eye[0] < -10.0,
        2 => 10.0 < eye[2],
        _ => 10.0 < eye[0],
    };
    let side = out.then_some(best.0);
    (side, [[-10.0, 10.0], [10.0, 10.0], [10.0, -10.0], [-10.0, -10.0]].map(|p| side.is_some() && near(p) < 60.0))
}

/// 0x317758: lamp `i`'s lens flare from 0x5E5220 / 0x5E5320's `at` (lifted 1 m) toward the camera `c`: four sprites
/// along the line from the eye to it, turned to face the eye (yaw, pitch back, then about the view by the lamp's way
/// `s` + 0x8000), each 0.1 (the 4 round the walls: 0.01) + [64BC2C] 0.48 .. [64BC64] 0.45 m out, moved off the line by
/// (1 - cos s) x [64BC30] .. [64BC68] and sized [64BC38] 0.02 .. [64BC6C] 0.03; drawn 188 (twice), 192 (twice), 188
/// and 191 at `r`'s two random numbers x 0.25 + 0.55 (in a fight, [64E4DF]; else 0.7) x [64BC3C] 0.7 / [64BC44] 0.3 /
/// 1 / 0.3 / 0.5 / 1.
fn lens2(c: &doa2::camera::Camera, at: [f32; 3], i: usize, r: Option<[f32; 2]>, out: &mut Vec<(u32, Mat, f32)>) {
    let (s, near) = if i < 4 { ((c.e46c - 0x2000 - ((i as i32) << 14)) & 0xFFFF, 0.1) } else { ((c.e46c - ((i as i32 - 4) << 14)) & 0xFFFF, 0.01) };
    let mut turn = Mat::IDENTITY;
    turn.rot_y(c.e46c);
    turn.rot_x(-c.e468);
    turn.rot_z(s + 0x8000);
    let e = c.e480;
    let v = [at[0] - e[0], at[1] + 1.0 - e[1], at[2] - e[2]];
    let dist = doa2::vmath::madd(doa2::vmath::madd(v[0] * v[0], v[1], v[1]), v[2], v[2]).abs().sqrt();
    let off = 1.0 - doa2::vmath::cos16(s);
    // (the matrix at `along` m out on the line)
    let on = |along: f32| {
        let t = doa2::vmath::div(near + along, dist);
        let mut m = Mat::IDENTITY;
        m.translate([e[0] + v[0] * t, e[1] + v[1] * t, e[2] + v[2] * t]);
        turn.mul(&m)
    };
    let sprite = |m: Mat, by: f32, size: f32| {
        let mut m = m;
        m.translate([by, by, 0.0]);
        m.scale([size, size, 1.0]);
        m
    };
    let [a0, a1] = r.map_or([0.7; 2], |r| r.map(|x| x * 0.25 + 0.55));
    let (m, by) = (on(0.48), off * 0.06 + 0.025);
    out.extend([(188, sprite(m, by, 0.02), a0 * 0.7), (188, sprite(m, -by, 0.03), a0 * 0.3)]);
    let (m, by) = (on(0.47), off * 0.15 + 0.04);
    out.extend([(192, sprite(m, by, 0.02), a0), (192, sprite(m, -by, 0.02), a0 * 0.3)]);
    out.push((188, sprite(on(0.46), off * 0.25 + 0.06, 0.01), a1 * 0.5));
    out.push((191, sprite(on(0.45), off * 0.28 + 0.06, 0.03), a1));
}

/// What stage 2's draw code 0x314F68 draws in a fight (chunk, matrix, 0x2A94D8's alpha), all lifted 1 m but the flares:
/// 13, lists 0x5E55F0, 0x5E5550, 0x5E5670 (0x2A9668 at 1), 0x5E5690, 44..47 with the eye outside a wall (0x317D20); the
/// corners 43 at 0x5E5B50 + 16 i turned 0x2000 + 0x4000 i but those left out (0x315688); each wall but the one the eye
/// is outside of (0x315788: turned 0x4000 i, 16 m out) 22..25 and its panels' frames 0x5E5520, then its 5 glass panels
/// 64 (0x315548, at `PANELS2`; their scale 0x30AB38 does nothing); the 8 lamps 78 (7 m up, turned x 6371 = 7 x
/// [64BB50] 0.2 x [64BB54] 4551) and their beams 26 (0x5E5220, x 0.7, turned x 5552) under ALPHA (0, 2, 0, 1), each with
/// its lens flare (`lens2`); with the camera's target above 3 m the 8 under the roof (0x5E5120 / 0x5E5320), the first 4
/// with flares; then in a fight 190 before the eye (0x3195B0: pitch [64E468] 0xC001..0xDFFF 0.25, to 0xEFFF from 0xE000
/// x 0.65 / 4096 (0.25 at least), above it the rest to 0x10000 x 0.65 / 4096). `r` are the flares' random numbers, two
/// a lamp, in a fight ([64E4DF]).
/// shortcut: the walls breaking (0x3160B8's records 0x675BE0 +0x22 / +0x24, [653018] the broken wall, [65301A]'s
/// count with the lamps off, 0x3161AC's fog 0x315930) and [64E2E2] 5's intro panels (0x319558) are not ported
pub fn two(c: &doa2::camera::Camera, r: Option<&[f32; 24]>) -> Vec<(u32, Mat, f32)> {
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    let mut out: Vec<(u32, Mat, f32)> =
        [13].into_iter().chain(66..=77).chain((14..=21).chain(27..=42)).chain([48, 49, 50, 51, 52, 53, 54, 55, 56, 58, 60, 62, 57, 59, 61, 63]).map(|k| (k, base, 1.0)).collect();
    out.extend((80..=95).step_by(2).chain((81..=95).step_by(2)).map(|k| (k, base, 1.0)));
    let (side, hidden) = outside2(c.e480);
    if side.is_some() {
        out.extend((44..=47).map(|k| (k, base, 1.0)));
    }
    let mut walls = [base; 4];
    for (i, w) in walls.iter_mut().enumerate() {
        w.rot_y((i as i32) << 14);
        w.translate([0.0, 0.0, -16.0]);
        if !hidden[i] {
            let mut m = base;
            m.translate([[-8.25, 0.5, 8.25], [8.25, 0.5, 8.25], [8.25, 0.5, -8.25], [-8.25, 0.5, -8.25]][i]);
            m.rot_y(0x2000 + ((i as i32) << 14));
            out.push((43, m, 1.0));
        }
    }
    let shown: Vec<usize> = (0..4).filter(|&i| side != Some(i)).collect();
    for &i in &shown {
        out.extend([22, 23, 24, 25, 7, 6, 5, 4, 3].map(|k| (k, walls[i], 1.0)));
    }
    for &i in &shown {
        let mut m = walls[i];
        for p in PANELS2 {
            m.translate(p);
            out.push((64, m, 1.0));
        }
    }
    let flares = |i: usize| r.map(|r| [r[2 * i], r[2 * i + 1]]);
    for (i, ((x, z, turn), (at, beam))) in LAMPS2.iter().zip(BEAMS2).enumerate() {
        let mut m = base;
        m.translate([*x, 7.0, *z]);
        m.rot_y(*turn);
        m.rot_x((7.0f32 * 0.2 * 4551.0) as i32);
        out.push((78, m, 1.0));
        let mut m = base;
        m.translate(at);
        m.scale([0.7; 3]);
        m.rot_y(beam);
        m.rot_x((at[1] * 0.2 * 4551.0) as i32);
        out.push((26, m, 1.0));
        lens2(c, at, i, flares(i), &mut out);
    }
    if 3.0 < c.e490[1] {
        for (i, (lamp, turn, at, beam)) in HIGH2.into_iter().enumerate() {
            let mut m = base;
            m.translate(lamp);
            m.rot_y(turn);
            m.rot_x(0x2000);
            out.push((78, m, 1.0));
            let mut m = base;
            m.translate(at);
            m.rot_y(beam);
            m.rot_x(0x2000);
            m.scale([0.7; 3]);
            out.push((26, m, 1.0));
            if i < 4 {
                lens2(c, at, i, flares(8 + i), &mut out);
            }
        }
    }
    let p = c.e468 & 0xFFFF;
    if r.is_some() && 0xC000 < p {
        let a = match p {
            ..=0xDFFF => 0.25,
            0xE000..=0xEFFF => ((p - 0xE000) as f32 * 0.65 * f32::from_bits(0x3980_0000)).max(0.25),
            _ => (0x10000 - p) as f32 * 0.65 * f32::from_bits(0x3980_0000),
        };
        out.push((190, before_eye(c), a));
    }
    out
}

/// 0x5E65C0: stage 5's five turbines (x, y, z and their turn about y at +0x18).
const TURBINES: [([f32; 3], i32); 5] =
    [([-3.065, 5.5, -30.879], 0xA71D), ([33.222, 5.5, -27.979], 0xA71D), ([24.531, 5.5, -6.126], 0x98E4), ([77.704, 5.5, 40.174], 0x98E4), ([3.036, 5.5, 20.064], 0x98E4)];
/// 0x5E67B8 / 0x5E6758: stage 5's 24 railings' posts and rails.
const POSTS: [u32; 24] = [147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 146, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167, 168, 169];

/// Stage 5's draw code 0x31DB68's inputs: its flip-book's counter [653088] (+1 a frame, of 16), [650874] / [65307C]
/// (the sea's swell, `Fight::s5`), the blades' turns 0x67BE78 (+0x200 a frame), the camera's yaw [64E46C] and eye.
pub struct Five {
    pub flip: u32,
    pub s5: [u32; 2],
    pub spin: [i32; 5],
    pub yaw: i32,
    pub eye: [f32; 3],
}

/// What stage 5's draw code 0x31DB68 draws in a fight ([64E32D] 0, the railings whole), all lifted 1 m: the sky 0x5E6890
/// turned 0x2000 about y (0x31F020), lists 0x5E6BA8, 0x5E6680, 0x5E66A8, chunk 144, the flip-book 0x5E68C8; the turbines
/// (0x3217D0: each pole 0x5E66B8, its blades 145 at its place turned y, then z by its spin; the one nearest the eye left
/// out when the eye is over 19 m from the middle); 123, 124 on the swell + 0.02; 98; the sea 126..129, 125 at the swell
/// less 3.1 (the swell = cos([650874] / ([65307C] + 0x78) pi) x 0.03); the railings' far half from the yaw's (0x31E030),
/// the deck 88, 199..207, 99, the near half.
/// shortcut: the sky's vertex animation 0x30B3F0, the water rings 0x30DD70, the railings broken by a fighter and the
/// ring-out states ([64E32D], [653078]) are not ported; 0x2470C8 taken as under 4 (ee's VERSUS draws 140..143)
pub fn five(f: &Five) -> Vec<(u32, Mat)> {
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    let mut sky = base;
    sky.rot_y(0x2000);
    let mut out: Vec<(u32, Mat)> = (208..=213).map(|k| (k, sky)).collect();
    out.extend((117..=122).chain(130..=139).chain(140..=143).chain([144, 8 + ((f.flip % 16) >> 1)]).map(|k| (k, base)));
    let dist = |a: [f32; 3], b: [f32; 3]| {
        let v = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        doa2::vmath::madd(doa2::vmath::madd(v[0] * v[0], v[1], v[1]), v[2], v[2]).abs().sqrt()
    };
    let eye = [f.eye[0], 0.0, f.eye[2]];
    let d: Vec<f32> = TURBINES.iter().map(|t| dist(eye, [t.0[0], 0.0, t.0[2]])).collect();
    let nearest = (0..5).fold(0, |b, i| if d[i] < d[b] { i } else { b });
    let far = 19.0 < dist(eye, [0.0; 3]);
    for (i, (p, turn)) in TURBINES.iter().enumerate() {
        if far && i == nearest {
            continue;
        }
        out.push((2 + i as u32, base));
        let mut m = base;
        m.translate(*p);
        m.rot_y(*turn);
        m.rot_z(f.spin[i]);
        out.push((145, m));
    }
    let n = (f.s5[1].wrapping_add(0x78)) as f32;
    let swell = doa2::vmath::cos(f.s5[0] as f32 / n * std::f32::consts::PI) * 0.03;
    let mut m = base;
    m.translate([0.0, swell + 0.02, 0.0]);
    out.extend([(123, m), (124, m), (98, base)]);
    let mut m = base;
    m.translate([0.0, swell + -3.1, 0.0]);
    out.extend([126, 127, 128, 129, 125].map(|k| (k, m)));
    let from = ((f.yaw.wrapping_mul(0x18) / 0xFFFF) & 0xFF) as usize + 0x12;
    let half = |out: &mut Vec<(u32, Mat)>, from: usize| {
        for i in (from..from + 12).map(|i| i % 24) {
            out.extend([(POSTS[i], base), (18 + 3 * i as u32, base)]);
        }
    };
    half(&mut out, from);
    out.extend([88].into_iter().chain(199..=207).chain([99]).map(|k| (k, base)));
    half(&mut out, from + 12);
    out
}

/// 0x5F4B50: stage 37's 8 gate posts (x, z, the way in x, z (made unit at the load, 0x35C358), its list 0x5F4B40 (64,
/// 65, 66) or 0x5F4B48 (67, 68, 69) and turn +0x28, chunk 71's turn +0x2C).
const POSTS37: [([u32; 4], u32, i32, i32); 8] = [
    ([0x00000000, 0xC1400000, 0x00000000, 0x41400000], 64, 0, 0),
    ([0xC107C3AC, 0xC107C3B2, 0x4107C3AC, 0x4107C3B2], 67, 0x4000, 0x2000),
    ([0xC1400000, 0x00000000, 0x41400000, 0x00000000], 64, 0x4000, 0x4000),
    ([0xC107C3B1, 0x4107C3A7, 0x4107C3B1, 0xC107C3A7], 67, 0x8000, 0x6000),
    ([0x00000000, 0x41400000, 0x00000000, 0xC1400000], 64, 0x8000, 0x8000),
    ([0x4107C3B4, 0x4107C3B5, 0xC107C3B4, 0xC107C3B5], 67, 0xC000, 0xA000),
    ([0x41400000, 0x00000000, 0xC1400000, 0x00000000], 64, 0xC000, 0xC000),
    ([0x4107C3B4, 0xC107C3B0, 0xC107C3B4, 0x4107C3B0], 67, 0, 0xE000),
];

/// A kind of stage 37's wall cells (0x5F4DB0, 0x90 apart: the lists at +0x20 .. +0x68 by 8, chunk table numbers), and
/// the bounding centres (chunk +0x10) of its +0x58 list's first and last.
struct Cell37 {
    lists: [&'static [u32]; 10],
    ends: [[f32; 3]; 2],
}
const CELLS37: [Cell37; 3] = [
    Cell37 { lists: [&[24, 47], &[], &[27], &[44, 45], &[80, 78, 79], &[72], &[77], &[73, 74, 75, 76], &[25], &[26]], ends: [[-2.801, 0.325, -11.5004], [2.801, 0.325, -11.5004]] },
    Cell37 { lists: [&[28, 48], &[36, 37, 38], &[31], &[], &[89, 87, 88], &[81], &[86], &[82, 83, 84, 85], &[29], &[30]], ends: [[6.6874, 0.325, -9.9444], [9.9995, 0.325, -6.6322]] },
    Cell37 { lists: [&[32, 49], &[39, 40, 41], &[35], &[], &[98, 96, 97], &[90], &[95], &[91, 92, 93, 94], &[33], &[34]], ends: [[9.9218, 0.325, 5.9605], [5.9605, 0.325, 9.9217]] },
];
/// The 8 cells: their place +0 (x, z), outer point +0x10 (x, z), kind, turn +0x74 and neighbours +0x84 / +0x85.
const WALLS37: [([u32; 4], usize, i32, [usize; 2]); 8] = [
    ([0x3649539C, 0xC11F9993, 0x368637BD, 0xC13FFFF8], 0, 0, [7, 1]),
    ([0x40E1B54E, 0xC0E1B559, 0x4107C3AC, 0xC107C3B2], 1, 0, [0, 2]),
    ([0x411F9990, 0xB6A7C5AC, 0x413FFFF4, 0xB6C9539C], 0, 0xC000, [1, 3]),
    ([0x40E1B557, 0x40E1B546, 0x4107C3B1, 0x4107C3A7], 2, 0, [2, 4]),
    ([0x00000000, 0x411F9999, 0x00000000, 0x41400000], 0, 0x8000, [3, 5]),
    ([0xC0E1B55B, 0x40E1B55F, 0xC107C3B4, 0x4107C3B5], 1, 0x8000, [4, 6]),
    ([0xC11F9996, 0x360637BD, 0xC13FFFFC, 0x360637BD], 0, 0x4000, [5, 7]),
    ([0xC0E1B55D, 0xC0E1B554, 0xC107C3B4, 0xC107C3B0], 2, 0x8000, [6, 0]),
];
/// 0x5F5290 (0x80 apart): stage 37's 16 fence panels (x, z, the way in x, z (unit at the load, 0x35D250)); the first 8
/// draw +0x20 (7, 8, 10, 12, 14, 22), +0x58 (20) above the eye's 4.3 m (+0x64) and +0x44 (21) with the glow, the
/// last 8 +0x20 (16, 43; 18 for 11 and 15); seen from behind +0x2C. All turned 0x2000 a panel but +0x28 of 8..15.
const FENCES37: [[u32; 4]; 16] = [
    [0xC06C8E54, 0xC10E8153, 0x406C8E54, 0x410E8153],
    [0xC10E957D, 0xC06BCB92, 0x410E957D, 0x406BCB92],
    [0xC10E8151, 0x406C8E47, 0x410E8151, 0xC06C8E47],
    [0xC06BCB92, 0x410E957A, 0x406BCB92, 0xC10E957A],
    [0x406C8E3F, 0x410E814E, 0xC06C8E3F, 0xC10E814E],
    [0x410E9575, 0x406BCB92, 0xC10E9575, 0xC06BCB92],
    [0x410E814C, 0xC06C8E32, 0xC10E814C, 0x406C8E32],
    [0x406BCB92, 0xC10E9580, 0xC06BCB92, 0x410E9580],
    [0x3649539C, 0xC114CCC7, 0xB649539C, 0x4114CCCC],
    [0xC0D26F4A, 0xC0D26F54, 0x40D26F4A, 0x40D26F54],
    [0xC114CCC3, 0xB68637BD, 0x4114CCC3, 0x368637BD],
    [0xC0D26F52, 0x40D26F44, 0x40D26F52, 0xC0D26F44],
    [0x00000000, 0x4114CCCC, 0x00000000, 0xC114CCCC],
    [0x40D26F56, 0x40D26F58, 0xC0D26F56, 0xC0D26F58],
    [0x4114CCCA, 0x360637BD, 0xC114CCCA, 0xB60637BD],
    [0x40D26F58, 0xC0D26F50, 0xC0D26F58, 0x40D26F50],
];

/// Stage 37's draw code 0x35BFC8's inputs: the eye [64E480] and where it looks [64E490], the gates' height (cells
/// +0x7C, `thirty_seven_gate`), the glow's scroll (+0x50) and the flicker (+0x44) of its state 0x692520 (`camera::Fire`).
pub struct ThirtySeven {
    pub eye: [f32; 3],
    pub to: [f32; 3],
    pub gate: f32,
    pub glow: f32,
    pub flicker: f32,
}

/// 0x35C5C0 (the stage's load) and 0x35C6C0 (each frame but paused): the gates (all 8 cells' +0x7C) stand 1.65 m at the
/// load of a fight's first round ([64E4DF] 1, nobody's rounds won, [64E2E2] not 7, 0xB, 0x11, 0x12), else 0; sink 0.0125
/// a frame while the phase [64E4E1] is below 2 and rise so in phase 4 once a side has won the match. None: the load.
/// shortcut: [64E2E2] and the sides' 0x2C76E8 (+0x56 / +0x57) are read after the frame's step, not before it
pub fn thirty_seven_gate(gate: Option<f32>, f: &doa2::commands::Fight) -> f32 {
    let won = f.sides[0].b3.max(f.sides[1].b3);
    let Some(h) = gate else {
        let up = f.e4df == 1 && won == 0 && !matches!(f.e2e2, 7 | 0xB | 0x11 | 0x12);
        return if up { 1.65 } else { 0.0 };
    };
    let rise = f.e4e1 == 4 && f.e4df == 1 && !matches!(f.e2e2, 7 | 0xB) && (f.s37.was[2] | f.s37.was[3]) != 0 && won >= f.e4e5;
    let step = match () {
        _ if f.e452 != 0 => return h,
        _ if f.e4e1 < 2 => -0.0125,
        _ if rise => 0.0125,
        _ => return h,
    };
    (h + step).clamp(0.0, 1.65)
}

/// What stage 37's draw code 0x35BFC8 draws in a fight, all lifted 1 m: list 0x5F4AB8; the gate posts (0x35C3A8: a
/// post the eye is inside of and that is within 45 degrees of the view's way draws its list at its turn, chunk 71 too
/// with the eye above 3.4 m; then 8 x 70 turned 0x2000 each); the fence panels (0x35D348, by their depth in the view,
/// far first); the wall cells (0x35C9D8, so: from inside, one within 55 degrees draws +0x20, +0x28, +0x30 with the eye
/// above 3.9 m, the gate +0x38 at its height; from outside +0x40, +0x48, +0x50 and +0x58 in the view's order; then a
/// shown cell's +0x60 / +0x68 where its neighbour is not shown); chunk 50 (0x35D908) and 51 while it flickers.
/// shortcut: the fighters' weights 0x2470C8 (+0x63) and [4898F0] (+0x64) are taken as 0 (VERSUS), the sparks, flames
/// and burns (0x35E788, 0x35EF48, 0x35DB38) are not drawn
pub fn thirty_seven(t: &ThirtySeven) -> Vec<(u32, Mat)> {
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    let f = |b: u32| f32::from_bits(b);
    let dot = |a: [f32; 4], b: [f32; 4]| (a[0] * b[0] + a[1] * b[1]) + a[2] * b[2];
    let [eye, to] = [t.eye, t.to];
    let from = |x: f32, z: f32| [eye[0] - x, 0.0, eye[2] - z, 0.0];
    let view = normalize([to[0] - eye[0], 0.0, to[2] - eye[2], 0.0]);
    let depth = |p: [f32; 3]| (p[0] - eye[0]) * (to[0] - eye[0]) + (p[1] - eye[1]) * (to[1] - eye[1]) + (p[2] - eye[2]) * (to[2] - eye[2]);
    let turned = |a: i32| {
        let mut m = base;
        m.rot_y(a);
        m
    };
    let mut out: Vec<(u32, Mat)> = [0, 1, 2, 3, 4, 6, 46].map(|k| (k, base)).to_vec();
    let list = |out: &mut Vec<(u32, Mat)>, l: &[u32], m: Mat| out.extend(l.iter().map(|&k| (k, m)));
    for &(p, first, turn, near) in &POSTS37 {
        let way = normalize([f(p[2]), 0.0, f(p[3]), 1.0]);
        if 0.0 < dot(from(f(p[0]), f(p[1])), way) && dot(view, way) < f(0x3F3504F3) {
            list(&mut out, &[first, first + 1, first + 2], turned(turn));
            if 3.4 < eye[1] {
                out.push((71, turned(near)));
            }
        }
    }
    let mut m = base;
    for _ in 0..8 {
        m.rot_y(0x2000);
        out.push((70, m));
    }
    let mut fences: Vec<usize> = (0..16).collect();
    fences.sort_by(|&a, &b| depth([f(FENCES37[b][0]), 1.0, f(FENCES37[b][1])]).total_cmp(&depth([f(FENCES37[a][0]), 1.0, f(FENCES37[a][1])])));
    for i in fences {
        let p = FENCES37[i];
        let way = normalize([f(p[2]), 0.0, f(p[3]), 1.0]);
        let (turn, inner) = (0x2000 * i as i32 % 0x10000, i < 8);
        if !(0.0 < dot(from(f(p[0]), f(p[1])), way)) {
            list(&mut out, if inner { &[109, 100, 103, 106, 102, 101, 105, 104, 108, 107, 99] } else { &[114, 110, 112, 113, 111] }, turned(turn));
            continue;
        }
        if dot(view, way) >= f(0x3F3504F3) {
            continue;
        }
        let own = [0, 0x2000, 0x4000, 0x8000, 0x8000, 0xA000, 0xC000, 0];
        let first: &[u32] = match i {
            0..8 => &[7, 8, 10, 12, 14, 22],
            11 | 15 => &[18],
            _ => &[16, 43],
        };
        list(&mut out, first, turned(if inner { turn } else { own[i - 8] }));
        if inner && 4.3 < eye[1] {
            out.push((20, turned(turn)));
        }
        if inner && -0.5 < t.glow && t.glow < 0.5 {
            out.push((21, turned(turn)));
        }
    }
    let mut cells: Vec<usize> = (0..8).collect();
    cells.sort_by(|&a, &b| depth([f(WALLS37[b].0[0]), 1.0, f(WALLS37[b].0[1])]).total_cmp(&depth([f(WALLS37[a].0[0]), 1.0, f(WALLS37[a].0[1])])));
    let mut shown = [false; 8];
    for i in cells {
        let (p, kind, turn, _) = WALLS37[i];
        let c = &CELLS37[kind];
        let inward = normalize([0.0 - f(p[0]), 0.0, 0.0 - f(p[1]), 0.0]);
        let m = turned(turn);
        if 0.0 <= dot(from(f(p[0]), f(p[1])), inward) {
            if dot(view, inward) <= f(0x3F123180) {
                shown[i] = true;
                list(&mut out, c.lists[0], m);
                list(&mut out, c.lists[1], m);
                if 3.9 < eye[1] {
                    list(&mut out, c.lists[2], m);
                }
                let mut g = base;
                g.translate([0.0, t.gate, 0.0]);
                g.rot_y(turn);
                list(&mut out, c.lists[3], g);
            }
            continue;
        }
        list(&mut out, c.lists[4], m);
        list(&mut out, c.lists[5], m);
        let ends = c.ends.map(|e| depth(m.point(e)));
        let mut back = c.lists[7].to_vec();
        if ends[0] <= ends[1] {
            back.reverse();
        }
        if 0.0 <= dot(from(f(p[2]), f(p[3])), inward) {
            list(&mut out, c.lists[6], m);
            list(&mut out, &back, m);
        } else {
            list(&mut out, &back, m);
            list(&mut out, c.lists[6], m);
        }
    }
    for (i, &(_, kind, turn, [l, r])) in WALLS37.iter().enumerate() {
        if shown[i] {
            for (n, k) in [(l, 8), (r, 9)] {
                if !shown[n] {
                    list(&mut out, CELLS37[kind].lists[k], turned(turn));
                }
            }
        }
    }
    out.push((50, base));
    if 0.0 < t.flicker {
        out.push((51, base));
    }
    out
}

/// Stage 19's draw code's inputs: the eye [64E480], yaw [64E46C], the camera's zone [gp+0x8E8] (`camera::zone19`),
/// the sides' zones (0x338560; None in the camera's), the phase [64E4E1], [64E32D], [64E337], the fences' fade
/// [gp+0x8E0] (0..40), [gp+0x8FB] (the load's 0x339F38), [gp+0x8FC] / [gp+0x8FD] and the fences' states 0x686600.
pub struct Nineteen {
    pub eye: [f32; 3],
    pub yaw: i32,
    pub zone: u8,
    pub zones: [Option<u8>; 2],
    pub e4e1: u8,
    pub e32d: u8,
    pub e337: u8,
    pub x8e0: u8,
    pub x8fb: u8,
    pub x8fc: u8,
    pub x8fd: u8,
    pub obj: [u8; 24],
}

/// Stage 19's copies (table, chunk table number, the count): records of 0x20 bytes, +0 the chunk, +4 the turn, +0x10
/// the place.
const COPIES19: [(&[(i32, [f32; 3])], u32); 10] = [
    (&[(-49152, [15.2, 0.0, 4.8]), (-49152, [7.6, 0.0, 4.8]), (-49152, [0.0, 0.0, 4.8]), (-49152, [-15.2, 0.0, 4.8]), (-49152, [-7.6, 0.0, 4.8])], 153),
    (
        &[
            (0, [19.0, 0.0, 6.8]),
            (0, [15.2, 0.0, 6.8]),
            (0, [11.4, 0.0, 6.8]),
            (0, [7.6, 0.0, 6.8]),
            (0, [3.8, 0.0, 6.8]),
            (0, [0.0, 0.0, 6.8]),
            (0, [-3.8, 0.0, 6.8]),
            (0, [-7.6, 0.0, 6.8]),
            (0, [-11.4, 0.0, 6.8]),
            (0, [-15.2, 0.0, 6.8]),
            (0, [-19.0, 0.0, 6.8]),
        ],
        54,
    ),
    (&[(0, [15.2, 0.0, -17.8]), (0, [7.6, 0.0, -17.8]), (0, [-15.2, 0.0, -17.8])], 102),
    (
        &[
            (49152, [19.0, 0.0, -14.0]),
            (49152, [19.0, 0.0, -6.4]),
            (49152, [19.0, 0.0, 1.2]),
            (32768, [15.2, 0.0, 5.0]),
            (32768, [7.6, 0.0, 5.0]),
            (32768, [0.0, 0.0, 5.0]),
            (32768, [-7.6, 0.0, 5.0]),
            (32768, [-15.2, 0.0, 5.0]),
            (-49152, [-19.0, 0.0, -14.0]),
            (-49152, [-19.0, 0.0, -6.4]),
            (-49152, [-19.0, 0.0, 1.2]),
        ],
        103,
    ),
    (&[(0, [-15.2, 0.0, 4.7]), (0, [-7.6, 0.0, 4.7]), (0, [15.2, 0.0, 4.7]), (0, [7.6, 0.0, 4.7]), (0, [0.0, 0.0, 4.7])], 105),
    (
        &[
            (-16384, [22.8, 0.0, -16.2]),
            (-16384, [22.8, 0.0, -20.0]),
            (-16384, [22.8, 0.0, -23.8]),
            (0, [21.0, 0.0, -24.8]),
            (0, [17.2, 0.0, -24.8]),
            (0, [13.4, 0.0, -24.8]),
            (0, [9.6, 0.0, -24.8]),
            (0, [5.8, 0.0, -24.8]),
            (0, [2.0, 0.0, -24.8]),
            (0, [-5.6, 0.0, -24.8]),
            (0, [-9.4, 0.0, -24.8]),
            (0, [-13.2, 0.0, -24.8]),
            (0, [-17.0, 0.0, -24.8]),
            (0, [-20.8, 0.0, -24.8]),
            (-49152, [-22.8, 0.0, -24.0]),
            (-49152, [-22.8, 0.0, -20.2]),
            (-49152, [-22.8, 0.0, -16.4]),
            (0, [-1.8, 0.0, -24.8]),
        ],
        24,
    ),
    (&[(-16384, [15.2, 0.0, -17.8]), (-16384, [7.6, 0.0, -17.8]), (-16384, [-15.2, 0.0, -17.8])], 113),
    (&[(-32768, [2.85, -0.26, -22.325]), (-32768, [2.85, -0.26, -21.025]), (-32768, [2.85, -0.26, -23.625]), (0, [-10.45, 0.0, -21.025]), (0, [-10.45, 0.0, -22.325])], 163),
    (
        &[
            (16384, [-15.2, 0.0, 2.6]),
            (0, [-3.8, 0.0, 1.2]),
            (0, [3.8, 0.0, 1.2]),
            (16384, [-15.2, 0.0, -2.6]),
            (16384, [-15.2, 0.0, -10.2]),
            (0, [-11.4, 0.0, 1.2]),
            (0, [11.4, 0.0, 1.2]),
            (16384, [7.6, 0.0, -2.6]),
            (16384, [15.2, 0.0, -2.6]),
            (16384, [-7.6, 0.0, 2.6]),
            (16384, [0.0, 0.0, 2.6]),
            (16384, [7.6, 0.0, 2.6]),
            (16384, [15.2, 0.0, 2.6]),
        ],
        45,
    ),
    (&[(0, [11.4, 0.0, -6.4]), (16384, [7.6, 0.0, -10.2]), (16384, [15.2, 0.0, -10.2]), (0, [11.4, 0.0, -14.0])], 46),
];

/// 0x5E9CB8 / 0x5E9CF0: stage 19's 11 lamps (chunk, place, turn in degrees).
const LAMPS19: [(u32, [f32; 4]); 11] = [
    (114, [-8.318, 3.7441, -24.554, 37.5]),
    (117, [-12.158, 2.365, -22.272, 38.0]),
    (123, [-11.109, 3.359, -22.531, 39.0]),
    (120, [-12.802, 2.931, -21.263, 35.0]),
    (122, [-12.235, 1.344, -20.197, 49.0]),
    (119, [-10.378, 1.726, -21.456, 30.0]),
    (124, [-9.538, 4.071, -22.42, 40.0]),
    (121, [-7.983, 2.042, -22.749, 50.0]),
    (116, [-6.342, 2.29, -24.122, 27.6]),
    (115, [-5.533, 1.398, -23.838, 18.0]),
    (118, [-4.855, 2.154, -24.07, 22.0]),
];

/// 0x3A4C78 .. 0x3A3EE0: degrees as a turn (x 65536 / 360 in doubles, cut).
fn turn(deg: f32) -> i32 {
    (f64::from(deg) * 65536.0 / 360.0) as i32
}

/// What stage 19's draw code 0x335208 draws on the upper floor ([64E32D] 0), all lifted 1 m (chunk, matrix, alpha),
/// and whether [gp+0x8E1] (the fences' fade counts up) is set: list 0x5E9C60, 208 and the lamps (0x335660), 40..44,
/// 226, 229 (0x335B08), 52, 47, 49, 50 (0x3396D8), 51, 53, 48 (0x335D48), 20 / 16 / 18 / 22 (0x335F98), 154..162 by the
/// zone (0x336060), the beams and their lamps (0x336348), 107..112, 95..106 by the zone (0x336900), the copies
/// (0x336CE8 .. 0x337F10), the fences (0x336F40), 171..176 by the zone (0x337FF0) and the leaves 55..74 (0x338390).
/// A side 2 zones from the camera's fades the fences out ([gp+0x8E0] x 0.0225), and in phase 4 some walls draw at 0.4.
/// shortcut: [64E32D] 1 (the lower floor: 0x3398A0, 0x338160, the lamps turning), the broken fences falling or down
/// (states 2 and 3) and 0x339498's fade of 52..50 in front of a side are not drawn / ported; upgrade with them
pub fn nineteen(t: &Nineteen) -> (Vec<(u32, Mat, f32)>, bool) {
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    let zone = t.zone;
    let mut fading = zone == 6;
    let mut out: Vec<(u32, Mat, f32)> = Vec::new();
    let list = |out: &mut Vec<(u32, Mat, f32)>, l: &[u32], a: f32| out.extend(l.iter().map(|&k| (k, base, a)));
    let copies = |out: &mut Vec<(u32, Mat, f32)>, i: usize, turned: bool, keep: &dyn Fn(usize) -> bool| {
        for (_, &(a, p)) in COPIES19[i].0.iter().enumerate().filter(|(n, _)| keep(*n)) {
            let mut m = base;
            m.translate(p);
            if turned {
                m.rot_y(a);
            }
            out.push((COPIES19[i].1, m, 1.0));
        }
    };
    let pieces = t.x8fc < 4 && t.x8fd < 0xB;
    // (0x338560: a side's zone off the camera's; one in the middle behind is the camera's own)
    let far = |z: Option<u8>| z.unwrap_or(zone).abs_diff(zone) >= 2;
    let far_side = far(t.zones[0]) || far(t.zones[1]);
    let end = t.e4e1 == 4;
    let side_in = |k: &[u8]| t.zones.iter().any(|z| k.contains(&z.unwrap_or(zone)));
    list(&mut out, &[0, 1, 2, 3, 39, 225, 227, 228, 91, 92, 93, 90, 32, 36, 165, 168, 169, 170, 209, 210, 224], 1.0);
    // 0x335660
    out.push((208, base, 1.0));
    if t.x8fc < 5 && t.x8fd < 0xC {
        out.push((142, base, 1.0));
    }
    out.push((148, base, 1.0));
    for (k, p) in LAMPS19 {
        let mut m = base;
        m.translate([p[0], p[1], p[2]]);
        m.rot_y(turn(p[3]));
        out.push((k, m, 1.0));
    }
    // 0x335B08
    let a = if end && (zone == 6 || far_side) { 0.4 } else { 1.0 };
    list(&mut out, &[40, 41, 42, 43, 44, 226, 229], a);
    list(&mut out, &[52, 47, 49, 50], 1.0);
    // 0x335D48
    let fade = 1.0 - f32::from(t.x8e0) * 0.0225;
    if zone == 6 && t.e337 == 0 {
        list(&mut out, &[51, 53, 48], fade);
    } else if far_side && t.x8fb == 0 {
        fading = true;
        list(&mut out, &[51, 53, 48], fade);
    } else {
        list(&mut out, &[51, 53, 48], 1.0);
    }
    // 0x335F98
    if t.x8fc < 5 && t.x8fd < 0xC {
        if !(zone == 3 && (0x1001..0x7000).contains(&t.yaw)) {
            out.push((20, base, 1.0));
        }
        list(&mut out, &[16, 18, 22], 1.0);
    } else {
        list(&mut out, &[21, 17, 19, 23], 1.0);
    }
    // 0x336060
    match zone {
        0 | 1 => {
            if -12.0 < t.eye[0] {
                out.push((154, base, 1.0));
            }
            list(&mut out, &[155, 156, 157, 158, 159, 160, 161], 1.0);
        }
        2 => list(&mut out, &[154, 155, 156, 157, 158, 159, 160, 161], 1.0),
        3 | 4 => {
            list(&mut out, &[154, 155, 156, 157, 158, 159, 160], 1.0);
            if t.eye[2] < 5.0 {
                out.push((161, base, 1.0));
            }
        }
        _ => list(&mut out, &[154, 155, 156, 157, 158, 159, 160, 161, 162], if zone == 6 && end { 0.4 } else { 1.0 }),
    }
    // 0x336348
    if pieces {
        copies(&mut out, 0, false, &|_| true);
        copies(&mut out, 1, true, &|_| true);
        list(&mut out, &[222, 223], 1.0);
    }
    out.push((38, base, 1.0));
    if zone < 3 {
        out.push((84, base, 1.0));
    }
    if zone >= 2 {
        out.push((83, base, 1.0));
    }
    out.push((230, base, 0.4));
    let lamps: &[u32] = match (zone, pieces) {
        (0 | 1, true) => &[180, 186, 196, 198, 200, 181, 183, 206],
        (0 | 1, false) => &[185, 187, 197, 199, 201, 182, 184, 207],
        (3 | 4, true) => &[202, 188, 190, 192, 194, 196, 198, 200, 181, 183],
        (3 | 4, false) => &[203, 189, 191, 193, 195, 197, 199, 201, 182, 184],
        (_, true) => &[180, 186, 188, 190, 192, 194, 196, 198, 200, 181, 183],
        (_, false) => &[185, 187, 189, 191, 193, 195, 197, 199, 201, 182, 184],
    };
    list(&mut out, lamps, 1.0);
    list(&mut out, &[107, 108, 109, 110, 111, 112], 1.0);
    // 0x336900 (its 0x338560 in phase 4 sets [gp+0x8E1] again as the fences' do)
    let a = |fade: bool| if end && fade { 0.4 } else { 1.0 };
    if end && matches!(zone, 0 | 2 | 4) && t.zones.contains(&None) {
        fading = false;
    }
    match zone {
        0 => {
            list(&mut out, &[101, 97], a(side_in(&[2])));
            list(&mut out, &[98, 99, 100], 1.0);
        }
        1 => list(&mut out, &[101, 104, 99, 100], 1.0),
        2 => list(&mut out, &[95, 96, 104, 99, 100], a(side_in(&[0, 4]))),
        3 => list(&mut out, &[95, 96, 104, 106], 1.0),
        4 => {
            list(&mut out, &[95, 96, 97], 1.0);
            list(&mut out, &[106, 98], a(side_in(&[2])));
        }
        _ => list(&mut out, &[95, 96, 97, 98, 99, 100], a(zone == 6)),
    }
    copies(&mut out, 2, true, &|_| true);
    copies(&mut out, 3, true, &|_| true);
    // 0x336DF8: the gate's side while the yaw is 0x3001..=0xCFFF
    if (t.yaw.wrapping_sub(0x3001) as u32) <= 0x9FFE {
        list(&mut out, &[166, 167], 1.0);
        copies(&mut out, 4, true, &|_| true);
    }
    copies(&mut out, 5, true, &|_| true);
    // 0x336F40: a standing fence turned upside down every second one, 8 / 5 (0) or 5 / 6 (1) as the pieces allow
    for (i, &o) in t.obj.iter().enumerate() {
        if o > 1 {
            continue;
        }
        let p = doa2::camera::FENCES[i];
        let mut m = base;
        m.translate([f32::from_bits(p[0]), doa2::camera::FENCE_Y, f32::from_bits(p[1])]);
        m.rot_z(turn((i % 2 * 180) as f32));
        m.rot_y(turn((i / 8 * 90) as f32));
        let (whole, cut) = if o == 0 { (8, 9) } else { (5, 6) };
        let mut near = || {
            // (0x338560 for side 0 and 1: one in the middle behind sets [gp+0x8E1] by the camera's zone again)
            if t.zones.contains(&None) {
                fading = zone == 6;
            }
            !far_side || t.x8fb != 0
        };
        let d = if o == 0 && zone == 6 && t.e4e1 == 3 {
            (5, 0.1)
        } else if o == 1 && zone == 6 && t.e337 == 0 {
            (5, fade)
        } else if t.e32d != 0 {
            (cut, 1.0)
        } else if near() {
            (if pieces { whole } else { cut }, 1.0)
        } else {
            (5, fade)
        };
        out.push((d.0, m, d.1));
    }
    copies(&mut out, 6, true, &|_| true);
    copies(&mut out, 7, true, &|n| match zone {
        0 | 1 => n < 3,
        3 | 4 => n >= 3,
        _ => true,
    });
    copies(&mut out, 8, true, &|_| true);
    copies(&mut out, 9, true, &|_| true);
    // 0x337FF0
    list(
        &mut out,
        match zone {
            0 => &[171, 174, 175],
            1 => &[171, 174, 176],
            2 => &[171, 173, 176],
            3 => &[172, 173, 176],
            4 => &[172, 173, 175],
            _ => &[171, 173, 175],
        },
        1.0,
    );
    list(&mut out, &(55..=74).collect::<Vec<_>>(), 1.0);
    (out, fading)
}

/// Stage 36's draw code's inputs: the camera's eye [64E480], target [64E490] and yaw [64E46C], and the doors' turn
/// [653474] (degrees).
pub struct ThirtySix {
    pub eye: [f32; 3],
    pub to: [f32; 3],
    pub yaw: i32,
    pub door: f32,
}

/// Stage 36, [gp+0xB04] and [gp+0xB08]. The draw task tests the old angle and
/// advances it at the end. Keep the same pose for every presentation of a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cage {
    pub angle: f32,
    pub latched: bool,
    /// Remaining vibration counters, gp+0xAE0 and gp+0xAE4.
    pub impact: [u32; 2],
    /// Wall containing the hit section at [653448+p], while active.
    pub wall: [Option<u8>; 2],
}

fn cage_distance(i: usize, x: f32, z: f32) -> f32 {
    // (the jump table 0x63D9D0: the eye's distance in from the side, outside below 0; the side's alpha; [652970 -
    // 0x5818] 1.4142, not the exact root of 2)
    let r2 = f32::from_bits(0x3FB5_0481);
    match i {
        0 => z - -6.9,
        1 => (x + z + 9.76) / r2,
        2 => x - -6.9,
        3 => (x - z + 9.76) / r2,
        4 => -(z - 6.9),
        5 => -((x + z - 9.76) / r2),
        6 => -(x - 6.9),
        _ => -((x - z - 9.76) / r2),
    }
}

impl Cage {
    /// 0x3554F8, for the supported VS modes.
    fn load(f: &doa2::commands::Fight) -> Self {
        let latched = matches!(f.e2e2, 0xE | 0xF | 0x11 | 0x12);
        Self { angle: if latched { 90.0 } else { 0.0 }, latched, impact: [0; 2], wall: [None; 2] }
    }

    /// 0x356EB0, 0x356F5C, 0x3570E8. The doors share one latch.
    pub(super) fn step(f: &mut doa2::commands::Fight) {
        let mut c = f.cage.unwrap_or_else(|| Self::load(f));
        if c.angle < 90.0 {
            c.angle += 0.75;
        } else if !c.latched {
            f.cam.shake(2);
            c.latched = true;
        }
        // 0x3571B0 and 0x356E74. Each side outside the eye's view decrements both
        // counters once. The replay stores only the initial contact.
        let [x, _, z] = f.cam.e480;
        let hidden = (0..8).filter(|&i| cage_distance(i, x, z) < 0.0).count() as u32;
        let duration = u32::from(f.e3d0) * 3 / 2;
        if f.e4e1 == 3 {
            if f.x081d != 3 {
                c.impact = [0; 2];
                c.wall = [None; 2];
            }
            if let Some(r) = f.replay.played() {
                for (t, flag) in c.impact.iter_mut().zip(r.stage.to_le_bytes()) {
                    if flag != 0 {
                        *t = duration;
                    }
                }
            }
        }
        let hit = c.impact.map(|t| u8::from(t == duration && duration > 0));
        for (p, (s, t)) in f.sides.iter_mut().zip(&mut c.impact).enumerate() {
            // 0x357480 finds the nearest of two panels per side. Both panels
            // of a side share the same cutaway test and vibration clock.
            if hit[p] != 0 {
                let [a, _, b] = s.pos;
                c.wall[p] = (0..8u8).min_by(|&i, &j| cage_distance(i as usize, a, b).total_cmp(&cage_distance(j as usize, a, b)));
            }
            s.sc.x0818 = u8::from(*t > duration.saturating_sub(10));
            if f.e452 == 0 {
                // 0x357CF8 also advances a struck panel while it is visible.
                let visible = c.wall[p].is_some_and(|i| cage_distance(i as usize, x, z) >= 0.0);
                *t = t.saturating_sub(hidden + u32::from(visible));
                if *t == 0 {
                    c.wall[p] = None;
                }
            }
        }
        if f.e4e1 < 3 {
            if let Some(r) = f.replay.newest_mut(f.e4e1, f.e2e2) {
                r.stage = u16::from_le_bytes(hit);
            }
        }
        f.cage = Some(c);
    }

    pub fn pose(self) -> f32 {
        if self.latched {
            self.angle
        } else {
            (self.angle - 0.75).max(0.0)
        }
    }
}

#[test]
fn cage_shakes_once_after_the_last_moving_frame() {
    let mut f = doa2::commands::Fight::default();
    for tick in 0..120 {
        Cage::step(&mut f);
        assert_eq!(f.cage.unwrap().pose(), tick as f32 * 0.75);
        assert_eq!(f.cam.x3eb, 0);
    }
    Cage::step(&mut f);
    assert_eq!(f.cage.unwrap().pose(), 90.0);
    assert_eq!(f.cam.x3eb, 2);
    f.cam.x3eb = 0;
    Cage::step(&mut f);
    assert_eq!(f.cam.x3eb, 0);
    f.e4ce += 1;
    Cage::step(&mut f);
    assert_eq!(f.cage.unwrap().pose(), 90.0); // The gate stays closed between rounds.
    f.cage = None;
    f.e2e2 = 0xE;
    Cage::step(&mut f);
    assert_eq!(f.cage.unwrap().pose(), 90.0);
    assert_eq!(f.cam.x3eb, 0);
}

/// What stage 36's draw code 0x3555F8 draws (chunk, matrix, 0x2A9308's alpha), all lifted 1 m: the notice board's
/// frame (0x358598: 16, 17 and 17 turned 0x8000), the floor 75 (0x356830), the cage 0x356858 (list 20, 19, 21, 18; 8 x
/// 9 and 84 turned 0x2000 each; 12, then 6, 15, 5, 86, 14, 85, 13 at all turns but 0x8000; 4 x 4, 8, 10, 11 turned 0x4000
/// each; each of the 8 sides the eye is inside of (its record [691BF0 + 0x20 i]: at ±6.9 / ±4.88, turned 0x2000 i)
/// faded by the eye's distance in, 87 / 88 (the doors 89 / 90; 92 and the door 91 at 1 turning shut) by the eye's
/// distance 15 from 0x5F4970 + 16 i, and two of the mesh 0 at x 1.435 and -1.385 (0x357548); 76 and 8 x 83) and the
/// towers 0x357FB0 (but the one behind the yaw: 77, 79 and 80 but the one nearest the eye of 0x5F4260 (from 11.12 m
/// out), each of 3 lamps 81 at 0x5F49F0 + 16 j in front of the eye, by 0x2A9668).
/// The renderer supplies the notice board text separately (the pack omits the letter meshes).
/// shortcut: the breaking sides (0x3571B0, 0x357358: [650810] /
/// [650811], 0x357D20) and 0x2470C8 (+0x63 / +0x64, taken as 0: VERSUS) are not ported
pub fn thirty_six(t: &ThirtySix) -> Vec<(u32, Mat, f32)> {
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    let turned = |a: i32| {
        let mut m = base;
        m.rot_y(a);
        m
    };
    let [eye, to] = [t.eye, t.to];
    let mut out = vec![(16, base, 1.0), (17, base, 1.0), (17, turned(0x8000), 1.0), (75, base, 1.0)];
    out.extend([20, 19, 21, 18].map(|k| (k, base, 1.0)));
    for k in 0..8 {
        out.extend([9, 84].map(|c| (c, turned(0x2000 * k), 1.0)));
    }
    let sides = || (0..8).filter(|&k| k != 4);
    out.extend(sides().map(|k| (12, turned(0x2000 * k), 1.0)));
    for k in sides() {
        out.extend([6, 15, 5, 86, 14, 85, 13].map(|c| (c, turned(0x2000 * k), 1.0)));
    }
    for k in 0..4 {
        out.extend([4, 8, 10, 11].map(|c| (c, turned(0x4000 * k), 1.0)));
    }
    let (x, z) = (eye[0], eye[2]);
    for i in 0..8 {
        let d = cage_distance(i, x, z);
        if d < 0.0 {
            continue;
        }
        let a = d.min(1.0);
        let turn = 0x2000 * i as i32;
        let m = turned(turn);
        let door = matches!(i, 3 | 7);
        if door && t.door < 89.99 {
            out.push((92, m, 1.0));
            let mut d = base;
            if i == 3 {
                d.rot_y(0x8000);
            }
            d.translate([-6.824, 0.0, 2.933]);
            d.rot_y((f64::from(t.door + 45.0) * 65536.0 / 360.0) as i32);
            out.push((91, d, 1.0));
            continue;
        }
        let p = [[0.0, -6.97], [-4.93, -4.93], [-6.97, 0.0], [-4.93, 4.93], [0.0, 6.97], [4.93, 4.93], [6.97, 0.0], [4.93, -4.93]][i];
        let near = ((x - p[0]) * (x - p[0]) + (z - p[1]) * (z - p[1])).sqrt() < 15.0;
        out.push(([[88, 87], [90, 89]][usize::from(door)][usize::from(near)], m, a));
        let mut c = m;
        c.translate([1.435, 0.0, -6.9]);
        out.push((0, c, a));
        c.translate([-2.82, 0.0, 0.0]);
        out.push((0, c, a));
    }
    out.push((76, base, 1.0));
    out.extend((0..8).map(|k| (83, turned(0x2000 * k), 1.0)));
    // 0x357FB0: the tower behind the camera's yaw is not drawn; 0x358328 the lamp nearest the eye
    let behind = (((t.yaw + 0x8000) / 0x2000 + 1) / 2 % 4) as u32;
    let posts = [[5.88, -10.52], [-5.88, -10.52], [-10.52, -5.88], [-10.52, 5.88], [-5.88, 10.52], [5.88, 10.52], [10.52, 5.88], [10.52, -5.88]];
    let dist = |p: [f32; 2]| ((p[0] - x) * (p[0] - x) + (p[1] - z) * (p[1] - z)).sqrt();
    let nearest = if (x * x + z * z).sqrt() < 11.12 { 8 } else { (1..8).fold(0, |b, k| if dist(posts[k]) < dist(posts[b]) { k } else { b }) };
    for k in (0..4).filter(|&k| k != behind) {
        let m = turned(0x4000 * k as i32);
        out.push((77, m, 1.0));
        let mut c = m;
        c.translate([5.88, 0.0, -10.52]);
        if nearest != 2 * k as usize {
            out.push((79, c, 1.0));
        }
        c.translate([-11.76, 0.0, 0.0]);
        if nearest != 2 * k as usize + 1 {
            out.push((80, c, 1.0));
        }
        for (n, dx) in [0.0, 3.5, -3.5].into_iter().enumerate() {
            let p = [
                [0.0, 8.0, -9.7],
                [3.5, 8.0, -9.7],
                [-3.5, 8.0, -9.7],
                [-9.7, 8.0, 0.0],
                [-9.7, 8.0, -3.5],
                [-9.7, 8.0, 3.5],
                [0.0, 8.0, 9.7],
                [-3.5, 8.0, 9.7],
                [3.5, 8.0, 9.7],
                [9.7, 8.0, 0.0],
                [9.7, 8.0, 3.5],
                [9.7, 8.0, -3.5],
            ][3 * k as usize + n];
            let mut c = m;
            c.translate([0.0, 7.0, -9.76]);
            if n != 0 {
                c.translate([dx, 0.0, 0.0]);
            }
            c.scale([0.7, 0.7, 1.0]);
            if 0.0 < (to[0] - eye[0]) * (p[0] - eye[0]) + (to[1] - eye[1]) * (p[1] - eye[1]) + (to[2] - eye[2]) * (p[2] - eye[2]) {
                out.push((81, c, 1.0));
            }
        }
    }
    out
}

/// 0x5E9350 / 0x5E9370: stage 14's two 32-frame flip-books (chunk table numbers).
const BOOKS: [[u32; 32]; 2] = [
    [5, 16, 27, 31, 32, 33, 34, 35, 36, 6, 7, 8, 9, 10, 11, 8, 16, 14, 15, 17, 14, 19, 20, 21, 9, 23, 24, 25, 26, 28, 29, 30],
    [37, 48, 59, 63, 64, 65, 66, 67, 68, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 60, 61, 62],
];

/// What stage 14's draw code 0x330E98 draws on its `n`th call ([6508D4]): the stage at 3/4 size (0x378B28), lifted 1 m:
/// list 0x5E9330 and a frame of each flip-book (n / 10, of 32), then chunk 75 at (0.2, 1.26, 0.8) turned about x by
/// [6508C8] (0x7C00; [64EE39] 1). shortcut: [64EE39]'s other case (chunk 75 at (0.2, 1, 0)) and 0x331440 / 0x331720 /
/// 0x331980 (chunk 74's and 75's vertices and colours) are not ported.
pub fn fourteen(n: u32) -> Vec<(u32, Mat)> {
    let mut m = Mat::IDENTITY;
    m.translate([0.0, 1.0, 0.0]);
    let lifted = m;
    m.scale([0.75; 3]);
    let frame = (n / 10 % 32) as usize;
    let mut out: Vec<(u32, Mat)> = [0, 1, 2, 3, 4, 71, 72, 73, BOOKS[0][frame], BOOKS[1][frame]].map(|k| (k, m)).to_vec();
    m = lifted;
    m.translate([0.2, 1.26, 0.8]);
    m.rot_x(0x7C00);
    out.push((75, m));
    out
}

/// 0x5ED9F8: stage 20's rails (x, y, z, turn about y) and the chunk each draws whole (0x6897A8's, set at its load).
const RAILS20: [([f32; 3], i32, u32); 20] = [
    ([16.67, 1.2, -20.901], 0x5D55, 62),
    ([14.099, 0.96, -18.33], 0x62AA, 62),
    ([10.067, 0.56, -12.296], 0x6D55, 62),
    ([8.675, 0.32, -8.936], 0x72AA, 62),
    ([7.26, -0.08, -1.818], 0x7D55, 62),
    ([7.26, -0.32, 1.818], 0x82AB, 62),
    ([8.675, -0.72, 8.936], 0x8D56, 59),
    ([10.067, -0.96, 12.296], 0x92AB, 59),
    ([14.099, -1.36, 18.33], 0x9D56, 61),
    ([16.67, -1.6, 20.901], 0xA2AB, 61),
    ([7.176, 1.2, -31.728], 0xDD56, 65),
    ([3.272, 0.96, -27.824], 0xE2AB, 65),
    ([-2.848, 0.56, -18.665], 0xED56, 65),
    ([-4.96, 0.32, -13.565], 0xF2AB, 65),
    ([-7.11, -0.08, -2.76], 0xFD56, 65),
    ([-7.11, -0.32, 2.76], 0x02AA, 65),
    ([-4.96, -0.72, 13.565], 0x0D55, 63),
    ([-2.848, -0.96, 18.665], 0x12AA, 63),
    ([3.272, -1.36, 27.824], 0x1D55, 66),
    ([7.176, -1.6, 31.728], 0x22AA, 66),
];

/// 0x5ED898: stage 20's lamps' glows (x, y, z, turn about y), 48 on the right side, 50 on the left (0x689750's).
const GLOWS20: [([f32; 3], i32); 22] = [
    ([9.168, 0.457, 10.7], 0x1000),
    ([10.786, 0.245, 13.98], 0x1555),
    ([7.993, 0.67, 7.237], 0x0AAA),
    ([9.168, 1.737, -10.7], 0xF000),
    ([7.04, 1.097, 0.0], 0),
    ([7.279, 0.885, 3.65], 0x0555),
    ([7.279, 1.31, -3.65], 0xFAAB),
    ([10.786, 1.95, -13.98], 0xEAAB),
    ([7.993, 1.525, -7.237], 0xF556),
    ([12.818, 2.162, -17.021], 0xE556),
    ([12.818, 0.03, 17.021], 0x1AAA),
    ([-6.532, 0.882, 5.468], 0x0555),
    ([-6.532, 1.314, -5.468], 0xFAAB),
    ([-6.89, 1.098, 0.0], 0),
    ([-1.278, 0.242, 20.945], 0x1555),
    ([-5.463, 0.674, 10.842], 0x0AAA),
    ([-3.701, 0.458, 16.031], 0x1000),
    ([-5.463, 1.522, -10.842], 0xF556),
    ([-1.278, 1.954, -20.945], 0xEAAB),
    ([-3.701, 1.738, -16.031], 0xF000),
    ([1.766, 2.162, -25.501], 0xE556),
    ([1.766, 0.035, 25.501], 0x1AAA),
];

/// How often the flip-book 0x30A380 has moved chunk `chunk`'s textures on (to its list's next) by stage `stage`'s `n`th
/// draw (0 first; the stage's clock: 0 at its load, +1 a draw), as that draw shows them (0x2A8900 takes a batch's
/// texture as it queues it): stage 20's every 4th draw from the first, before its chunks (0x33B818, 0x33DB9C), 24's every
/// 4th after them (0x344ED8: the next draw shows it), 18's 91..95 every 4th, the others every 3rd, each before its chunk
/// (0x333C34 .. 0x333D94).
/// shortcut: stage 20's stop while [64E452] (the clock goes on) is not ported
pub fn flips(stage: u8, n: u32, chunk: u32) -> u32 {
    match (stage, chunk) {
        (20, _) | (18, 91..=95) => n / 4 + 1,
        (24, _) => n.div_ceil(4),
        (18, _) => n / 3 + 1,
        _ => 0,
    }
}

/// Stage 20's draw code 0x33B6F0 in a fight, its placed chunks on the stage's 1 m lift: the lamps' glows 0x33E0A0 (through
/// 0x2A9308 at 1), the rails 0x33B8B0 (whole) and the moon 0x33B964, chunk 58 at (80, 110, -400) turned to face the eye
/// (about y by the camera's yaw [64E46C] + 0x8000, about x by its pitch [64E468] back).
/// shortcut: the glows' other two cases by [6532A4] (one side added, 0x2A94D8), the rails broken (0x6897A8's other
/// chunks, faded), the flyer 47 (0x33BF68) and the birds 67 (0x33DB30) are not ported; upgrade with them
pub fn twenty(c: &doa2::camera::Camera) -> Vec<(u32, Mat)> {
    let mut lift = Mat::IDENTITY;
    lift.translate([0.0, 1.0, 0.0]);
    let at = |p: [f32; 3], turn: i32| {
        let mut m = lift;
        m.translate(p);
        m.rot_y(turn);
        m
    };
    let mut out: Vec<(u32, Mat)> = GLOWS20.iter().enumerate().map(|(i, &(p, t))| (if i < 11 { 48 } else { 50 }, at(p, t))).collect();
    out.extend(RAILS20.iter().map(|&(p, t, k)| (k, at(p, t))));
    let mut m = at([80.0, 110.0, -400.0], c.e46c.wrapping_add(0x8000));
    m.rot_x(c.e468.wrapping_neg());
    out.push((58, m));
    out
}

/// 0x5EF530: stage 24's walls 0x3442F8 hides while the camera's yaw - 0x8000 is between the two (the second past 0xFFFF:
/// the range wraps).
const WALLS24: [(u32, i32, i32); 20] = [
    (71, 48241, 71907),
    (67, 63715, 89201),
    (68, 63715, 89201),
    (63, 9102, 34588),
    (64, 9102, 34588),
    (41, 18204, 44600),
    (51, 36408, 50972),
    (79, 36408, 61895),
    (78, 36408, 61895),
    (80, 36408, 61895),
    (54, 36408, 61895),
    (56, 36408, 61895),
    (57, 36408, 61895),
    (58, 36408, 61895),
    (39, 36408, 61895),
    (14, 52792, 78279),
    (1, 52792, 78279),
    (59, 52792, 78279),
    (60, 52792, 78279),
    (74, 52792, 78279),
];

/// 0x5EF620: stage 24's parts drawn as seen from the left, ahead or the right (chunks), where they stand (x, z) and the
/// yaw range that hides them (as WALLS24's); the seventh, 0x5EF710, the fourth pillar's.
const SIDES24: [([u32; 3], [f32; 2], (i32, i32)); 7] = [
    ([2, 3, 4], [-5.25, 14.8], (65536, 0)),
    ([5, 6, 7], [-5.25, 14.8], (65536, 0)),
    ([8, 9, 10], [-5.25, 14.8], (65536, 0)),
    ([42, 43, 44], [-1.7, 13.8], (18204, 44600)),
    ([45, 46, 47], [-8.62, 16.57], (18204, 44600)),
    ([48, 49, 50], [-3.5, 13.85], (23665, 40049)),
    ([11, 12, 13], [-5.25, 14.8], (0, 0)),
];

/// The chunk of `SIDES24` record `r` facing the eye: by the eye's angle to the part, within 0x1555 the middle one.
fn side24(r: &([u32; 3], [f32; 2], (i32, i32)), eye: [f32; 3]) -> u32 {
    let d = doa2::vmath::atan2(r.1[0] - eye[0], r.1[1] - eye[2]) as i16;
    r.0[if d.unsigned_abs() < 0x1555 {
        1
    } else if d <= 0 {
        0
    } else {
        2
    }]
}

/// Stage 24's draw code 0x344080 in a fight, on the stage's 1 m lift: the list 0x5EF390, the walls `WALLS24` the camera
/// faces (the last through 0x2A9308 at 0.5), 65 and 69 at [64C97C] 0.1, `SIDES24` by 0x344478, the lamps 15..17
/// (0x2A9668 at 1) and 53, the pillars 0x5EF740 (27, 31, 35 and `SIDES24`'s seventh by 0x3445B8) and the doors 0x5EF850
/// (66, 70) whose face (0x345314) is towards the eye. The chunks, matrices and alphas.
/// shortcut: the pillars' fade by the fighters (0x3445B8's counters [652D00..]), the glare 0x344F20 (62, and 66 / 70
/// added), the sparks 98..103 (0x345A70) and the [64AF60] case (all walls drawn) are not
/// ported; upgrade when a still shows them
pub fn twenty_four(c: &doa2::camera::Camera) -> Vec<(u32, Mat, f32)> {
    let mut m = Mat::IDENTITY;
    m.translate([0.0, 1.0, 0.0]);
    let eye = c.e480;
    let yaw = (c.e46c - 0x8000) & 0xFFFF;
    let list = [18, 19, 20, 21, 22, 23, 28, 32, 36, 40, 52, 75, 24, 72, 76, 61, 77, 73, 26, 55];
    let mut out: Vec<(u32, Mat, f32)> = list.iter().map(|&k| (k, m, 1.0)).collect();
    for (i, &(k, lo, hi)) in WALLS24.iter().enumerate() {
        let hidden = if hi > 0xFFFF { yaw < hi & 0xFFFF || lo < yaw } else { lo < yaw && yaw < hi };
        if !hidden {
            out.push((k, m, if i == 19 { 0.5 } else { 1.0 }));
        }
    }
    out.extend([(65, m, 0.1), (69, m, 0.1)]);
    for r in &SIDES24[..6] {
        if !(r.2 .0 < yaw && yaw < r.2 .1) {
            out.push((side24(r, eye), m, 1.0));
        }
    }
    out.extend([15, 16, 17, 53].map(|k| (k, m, 1.0)));
    out.extend([27, 31, 35, side24(&SIDES24[6], eye)].map(|k| (k, m, 1.0)));
    for (k, p, n) in [(66, [-13.175, 12.163], [4.838, -2.825]), (70, [-12.15, 0.662], [6.662, 3.85])] {
        if (eye[0] - p[0]) * n[0] + (eye[2] - p[1]) * n[1] > 0.0 {
            out.push((k, m, 1.0));
        }
    }
    out
}

/// 0x5E6128 / 0x5E61B8: stage 10's boxes and their lamps (x, y, z, its turn about y), 9 each.
const BOXES: [([f32; 3], i32); 9] = [
    ([0.0, 0.0, -14.0], 0),
    ([-5.342, 0.0, -13.533], 1820),
    ([5.342, 0.0, -13.533], -1820),
    ([-14.751, 0.0, -8.9], 8192),
    ([-17.323, 0.0, -4.428], 13653),
    ([-18.028, 0.0, 0.854], 16384),
    ([14.751, 0.0, -8.9], -8192),
    ([17.323, 0.0, -4.428], -13653),
    ([18.028, 0.0, 0.854], -16384),
];
const LAMPS: [([f32; 3], i32); 9] = [
    ([0.0, 3.8, -17.904], 0),
    ([-6.019, 3.8, -17.374], 1820),
    ([6.019, 3.8, -17.374], -1820),
    ([-17.331, 3.8, -11.478], 8192),
    ([-20.867, 3.8, -5.371], 13653),
    ([-21.279, 3.8, 0.864], 16384),
    ([17.331, 3.8, -11.478], -8192),
    ([20.867, 3.8, -5.371], -13653),
    ([21.279, 3.8, 0.864], -16384),
];
/// 0x5E7C00 / 0x5E7C28: the audience's two chunks each, at 0x5E7D20 (x, y, z).
const SEATS: [(u32, u32, [f32; 3]); 10] = [
    (108, 112, [-18.9, 1.0, -1.8]),
    (113, 114, [-17.2, 1.0, -7.25]),
    (115, 116, [-14.3, 1.0, -11.55]),
    (117, 118, [-8.208, 1.0, -14.279]),
    (119, 120, [-2.7, 1.0, -15.0]),
    (121, 122, [2.7, 1.0, -15.0]),
    (123, 124, [8.208, 1.0, -14.279]),
    (125, 126, [14.3, 1.0, -11.55]),
    (127, 128, [17.2, 1.0, -7.25]),
    (109, 110, [18.9, 1.0, -1.8]),
];

/// Stage 10's draw code 0x32AAC8's inputs: the eye [64E480], the camera's yaw u16 [64E46C], the fighters' places
/// (0x48C310 + 0x68 p, +4) and its 9 curtain lights 0x682FE0 (1 lit).
pub struct Ten {
    pub eye: [f32; 3],
    pub yaw: u16,
    pub fighters: [[f32; 3]; 2],
    pub lit: [u8; 9],
}

/// 0x32B640 in a fight: a fighter whose +0x40 is 4 (first side first) breaks the light 0x5E7DC0 (x -15 .. 15 by
/// 3.75, z 3.7) nearest it: the others are lit again (0x32B3E0).
pub fn ten_lights(lit: &mut [u8; 9], f: &doa2::commands::Fight) {
    let Some(p) = f.sides.iter().find(|s| s.b40 == 4).map(|s| s.pos) else { return };
    let mut best = (100000.0, 0);
    for k in 0..9 {
        let d = (-15.0 + 3.75 * k as f32 - p[0]).hypot(3.7 - p[2]);
        if d < best.0 {
            best = (d, k);
        }
    }
    *lit = [1; 9];
    lit[best.1] = 0;
}

/// What stage 10's draw code 0x32AAC8 draws in a fight ([64E4E1] not 3, [64EF60] 0): chunk 0; 11, 13, 14, 16 (0x32C2B0);
/// 1 and list 0x5E79D8; the curtain by the eye's z (above 3.7: 149, 133, 135, 8 x 148, the lit of 9 x 130 and 150;
/// below 3: 149, 132, 134, 8 x 147 and the lit of 9 x 129; else 149, 133, 135, 8 x 147 and 9 x 129 faded); the
/// boxes and lamps the yaw faces; 25, 99; the audience (0x32C048: a seat nearer the eye than the farther fighter and
/// within 0.8 rad of the eye's way to the centre also draws its second chunk). All lifted 1 m.
/// The alphas of the faded ones: ten_fades. shortcut: the replay's cases and 0x32C2F0's flare are not ported.
pub fn ten(t: &Ten) -> Vec<(u32, Mat)> {
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    let mut out: Vec<(u32, Mat)> = [0, 11, 13, 14, 16, 1].map(|k| (k, base)).to_vec();
    out.extend(L79D8.iter().map(|&k| (k, base)));
    let z = t.eye[2];
    let (rail, light, extra): (&[u32], (u32, u32), bool) = if 3.7 < z {
        (&[149, 133, 135], (148, 130), true)
    } else if z < 3.0 {
        (&[149, 132, 134], (147, 129), false)
    } else {
        (&[149, 133, 135], (147, 129), false)
    };
    out.extend(rail.iter().map(|&k| (k, base)));
    let mut m = base;
    m.translate([-13.125, 0.0, 3.5]);
    for _ in 0..8 {
        out.push((light.0, m));
        m.translate([3.75, 0.0, 0.0]);
    }
    let mut m = base;
    m.translate([-15.0, 0.0, 3.7]);
    for &on in &t.lit {
        if on != 0 {
            out.push((light.1, m));
        }
        m.translate([3.75, 0.0, 0.0]);
    }
    if extra {
        let mut m = base;
        m.translate([0.0, 0.0, 1.2]);
        out.push((150, m));
    }
    let yaw = u32::from(t.yaw);
    let (back, left) = (yaw.wrapping_sub(0x8800) > 0x5000, yaw.wrapping_sub(0x2800) > 0x5000);
    let boxes = |out: &mut Vec<(u32, Mat)>, k: usize, first: Option<u32>| {
        for (i, &(p, h)) in BOXES[k..k + 3].iter().enumerate() {
            first.into_iter().for_each(|c| out.push((c, base)));
            let mut m = if first.is_some() { base } else { Mat::IDENTITY };
            m.translate(if first.is_some() { p } else { [p[0], p[1] + 1.0, p[2]] });
            m.rot_y(h);
            if i != 2 || first.is_none() {
                out.push((100, m));
            }
            m.translate([0.0, -2.4, 0.0]);
            out.push((87, m));
            m.translate([0.0, 2.4, 0.0]);
            out.push((86, m));
        }
    };
    if back {
        boxes(&mut out, 3, Some(24));
    }
    if left {
        boxes(&mut out, 6, Some(98));
    }
    let lamp = |out: &mut Vec<(u32, Mat)>, k: usize| {
        for &(p, h) in &LAMPS[k..k + 3] {
            let mut m = Mat::IDENTITY;
            m.translate([p[0], p[1] + 1.0, p[2]]);
            m.rot_y(h);
            out.push((100, m));
        }
    };
    if back {
        lamp(&mut out, 3);
    }
    if left {
        lamp(&mut out, 6);
    }
    boxes(&mut out, 0, None);
    lamp(&mut out, 0);
    out.extend([25, 99].map(|k| (k, base)));
    let near = seats_near(t);
    for (&(a, b, _), near) in SEATS.iter().zip(near) {
        out.push((a, base));
        if near.is_some() {
            out.push((b, base));
        }
    }
    out
}

/// 0x32C048: per seat, the angle between the eye's way to it and its way to the centre when it is nearer the eye than
/// the farther fighter and that angle is below 0.8 rad.
fn seats_near(t: &Ten) -> [Option<f32>; 10] {
    let dist = |p: [f32; 3]| ((p[0] - t.eye[0]).powi(2) + (p[1] - t.eye[1]).powi(2) + (p[2] - t.eye[2]).powi(2)).sqrt();
    let far = dist(t.fighters[0]).max(dist(t.fighters[1]));
    SEATS.map(|(_, _, p)| {
        let (u, v) = (normalize([p[0] - t.eye[0], 0.0, p[2] - t.eye[2], 0.0]), normalize([-p[0], 0.0, -p[2], 0.0]));
        Some((u[0] * v[0] + u[2] * v[2]).abs().min(1.0).acos()).filter(|&a| dist(p) < far && a < 0.8)
    })
}

/// The alphas stage 10's draw code draws chunks with: the curtain's lights by the eye's z (0x32AC8C: above 3.7, 148 and
/// 130 by 0x2A94D8 at (z - 4.1) / 6, at most 0.2, none below 0 (taken as 0); 0x32AEF4: from 3 to 3.7, 147 and 129 by
/// 0x2A9308 at (3.7 - z) x 10 / 7); a near seat's first chunk (0x32C1E0: by 0x2A9308 at 1.5625 x its angle squared,
/// at least 0.3). The others are drawn whole.
pub fn ten_fades(t: &Ten) -> Vec<(u32, f32)> {
    let z = t.eye[2];
    let curtain = if 3.7 < z {
        let a = ((z - 4.1) / 6.0).clamp(0.0, 0.2);
        [(148, a), (130, a)]
    } else if z < 3.0 {
        [(147, 1.0), (129, 1.0)]
    } else {
        let a = (3.7 - z) * 10.0 / 7.0;
        [(147, a), (129, a)]
    };
    let seats = SEATS.iter().zip(seats_near(t)).map(|(s, a)| (s.0, a.map_or(1.0, |a| (a * a * 1.5625).max(0.3))));
    curtain.into_iter().chain(seats).collect()
}

/// 0x5E79D8: stage 10's 70 chunks drawn as they are.
const L79D8: [u32; 70] = [
    2, 3, 4, 5, 6, 7, 8, 9, 18, 20, 22, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65,
    67, 68, 69, 70, 80, 81, 82, 83, 84, 85, 88, 90, 91, 94, 95, 102, 104, 103, 105,
];

/// The near and far distances DOA2 projects with: [64E4A4] / [64E4A8], set by 0x21DBE0 to [64A2EC] (0.3) and 32768 (its
/// skies are domes ~1150 m out, stage 18's chunk 90), read into the projection by 0x21B6C8.
pub const CLIP: (f32, f32) = (0.3, 32768.0);

/// What stage 18's draw code 0x3338F8 draws on its `n`th call (0 first; the scene timers [653228] / [65322C] are 0 at the
/// stage's start 0x333660 and add 0x888 / 0x2D8 a call) with the camera's yaw [64E46C] `yaw`, in a fight ([64EF60] 0:
/// 0x3347E0 sets [653234] 1, [653240] stays 0): all lifted 1 m. Lists 0x5E9A30, 0x5E9B18, 0x5E9B58; 0x5E9A00 (through
/// 0x2A9668); chunk 90; chunks 103 and 104 while the yaw is 0x1801..=0xDFFF; lists 0x5E9AD8 and 0x5E9AC0 (0x2A9668);
/// list 0x5E9A20 bobbing (0, sin [653228] * 0.004 - 0.004, 0); chunk 10; list 0x5E9AF0 (its first only while the yaw
/// is 0x8001..=0xEFFF); chunk 89 at 0x5E97E8 turned z, y, then x by 1441 + sin [65322C] * 1456.
/// shortcut: the vertex animation 0x30B3F0 (0x5E9A00's, chunk 90's) and the replay's cases ([64EF60] set) are not
/// ported.
pub fn eighteen(n: u32, yaw: i32) -> Vec<(u32, Mat)> {
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    let list = |l: &[u32]| l.iter().map(|&k| (k, base)).collect::<Vec<_>>();
    let mut out = list(&[65, 66, 67, 68, 69, 70, 71, 72]);
    out.extend(list(&[37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 77, 78, 79, 80]));
    out.extend(list(&[19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 63, 64, 96, 97, 99, 100, 101, 102, 98]));
    out.extend(list(&[48, 50, 49, 52, 51, 53, 90]));
    if (yaw as u32).wrapping_sub(0x1801) <= 0xC7FE {
        out.extend(list(&[103, 104]));
    }
    out.extend(list(&[91, 92, 93, 94, 95, 14, 15, 16, 17, 18]));
    let mut m = base;
    m.translate([0.0, sin16(0x888_u32.wrapping_mul(n) as i32) * 0.004 + -0.004, 0.0]);
    out.extend([73, 74, 75, 76].map(|k| (k, m)));
    out.push((10, base));
    let gate = (yaw as u32).wrapping_sub(0x8001) < 0x6FFF;
    out.extend(list(&[54, 55, 56, 57, 58, 59, 60, 61, 62, 105][usize::from(!gate)..]));
    let mut m = base;
    m.translate([1.538, 1.066, 8.78]);
    m.rot_z(218);
    m.rot_y(2266);
    m.rot_x(1441 + (sin16(0x2D8_u32.wrapping_mul(n) as i32) * 1456.0) as i32);
    out.push((89, m));
    out
}

/// Stage 38's draw tables from the pack's `stage_data/index.json` "storm" (ok_doa2_converter `storm`): the arms'
/// four 120-frame curves (0x5F62C0 / 0x5F64A0 turns about x, 0x5F6680 a height, 0x5F6860 a turn about y), "beat"
/// 0x5F6A40, the intro smoke's places 0x5F6B30 and turns 0x5F72B0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StormTables {
    pub swing: [Vec<f32>; 4],
    pub beat: Vec<i32>,
    pub smoke: Vec<[f32; 3]>,
    pub smoke_turn: Vec<i32>,
}

impl StormTables {
    pub fn from_json(v: &Value) -> Option<StormTables> {
        let f = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_f64).map(|x| x as f32).collect::<Vec<_>>());
        let i = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_i64).map(|x| x as i32).collect::<Vec<_>>());
        let smoke = v["smoke"].as_array()?.iter().map(|p| f(p).and_then(|p| p.try_into().ok())).collect::<Option<Vec<[f32; 3]>>>()?;
        Some(StormTables { swing: [f(&v["swing"][0])?, f(&v["swing"][1])?, f(&v["swing"][2])?, f(&v["swing"][3])?], beat: i(&v["beat"])?, smoke, smoke_turn: i(&v["smoke_turn"])? })
    }
}

/// 0x5F7890: the flip-book's chunk by its frame [5F7B46] (50, 5 frames each).
const FLIP: [u32; 10] = [114, 115, 116, 117, 118, 119, 120, 121, 122, 123];
/// 0x5F7728: a bolt's chunk by its frames (90, 3 each), from 172; 0x5F7970: the bolts' places (x, z; y 15).
const BOLT_AT: [[f32; 2]; 6] = [[32.0, 241.0], [-115.0, 173.0], [-152.0, 46.0], [-57.0, 56.0], [-23.0, 89.5], [41.5, 59.0]];
/// 0x5F79F0: the flash's turn by its bolt (3..5).
const FLASH_YAW: [i32; 3] = [0x5555, 0x8000, 0xAAAA];

/// What stage 38's task 0x360790 draws (lifted 1 m, [5F7B40] 1 as camera::stage_task keeps it), in its order: 0x361DA8
/// the six sectors' sides by the yaw (0 / 1 / 2) and the two hidden toward an eye on a wall cell (0x305E90 8..);
/// 0x360E40 chunks 154, 153 (+0x268, +0x264); 0x361488 chunk 124, the bolts' mirror images (y and z turned), list
/// 0x5F7958, chunk 171; 0x360F48 the flip-book's frame; list 0x5F7638; 0x360FB8 the bolts striking (turned to the
/// camera); 0x361090 the six arms (chunks 51, 52, 49, 50 by the swing curves, 56, and 128 with 129 where shown); lists
/// 0x5F7600 and 0x5F7668; then 0x360A58 (0x361658 with the intro smoke: chunks 55 and 54 by its tables, list 0x5F76C0)
/// the flash (chunk 111) and each shown sector's 125..127, its list and wheels 83..89 by [5F7B64] and [5F7B68].
/// `before`: the bolts before the frame (0x361488 draws before the update). The two sky textures (153, 154)
/// scroll by [`crate::dead_or_alive::doa2::camera::RigMotion::cloud_offsets`].
pub fn thirty_eight(t: &StormTables, f: &doa2::commands::Fight, before: &[(u16, i32); 6], g: &doa2::ground::Ground) -> Vec<(u32, Mat)> {
    let s = &f.s38;
    let (yaw, eye) = (f.cam.e46c, f.cam.e480);
    let mut base = Mat::IDENTITY;
    base.translate([0.0, 1.0, 0.0]);
    // 0x361DA8
    let side: [u8; 6] = std::array::from_fn(|i| match (yaw as u32).wrapping_sub(0x2AAA * i as u32) & 0xFFFF {
        0..0x1000 => 0,
        0x1000..=0x7FFF => 1,
        0x8000..=0xDFFF => 2,
        _ => 0,
    });
    let mut hidden = [false; 7];
    if g.wall(eye[0], eye[2]).kind >= 8 {
        let a = 0xD555u32.wrapping_sub(u32::from(doa2::vmath::atan2(eye[2], eye[0])));
        for d in [0xAAA, 0u32.wrapping_sub(0xAAA)] {
            if let Some(h) = hidden.get_mut((a.wrapping_add(d) & 0xFFFF) as usize / 0x2AAA) {
                *h = true;
            }
        }
    }
    let list = |l: &[u32], m: Mat| l.iter().map(|&k| (k, m)).collect::<Vec<_>>();
    let bolt = |i: usize, b: (u16, i32), mirror: bool| {
        let mut m = base;
        let [x, z] = BOLT_AT[i];
        m.translate([x, if mirror { -15.0 } else { 15.0 }, z]);
        m.rot_y(yaw);
        if mirror {
            m.rot_z(0x8000);
        }
        (172 + (b.1.clamp(0, 89) / 3) as u32, m)
    };
    let mut out = list(&[154, 153, 124], base);
    out.extend(before.iter().enumerate().filter(|b| b.1 .0 != 0).map(|(i, &b)| bolt(i, b, true)));
    out.extend(list(&[158, 159, 160, 161, 162, 163, 171], base));
    out.push((FLIP[usize::from(s.flip / 5).min(9)], base));
    out.extend(list(&[70, 72, 74, 76, 78, 80], base));
    out.extend(s.bolts.iter().enumerate().filter(|b| b.1 .0 != 0).map(|(i, &b)| bolt(i, b, false)));
    // 0x361090: the arms' pointers stop 0x77 frames into the 0xB5 cycle (the cycle here is the one after)
    let k = (((i32::from(s.cycle) + 0xB4) % 0xB5).min(0x77)) as usize;
    let curve = |c: usize| t.swing[c].get(k).copied().unwrap_or(0.0);
    let (turn, height) = ([0, 1, 3].map(|c| curve(c) as i32), curve(2));
    let level = s.level;
    let arm = [0.0, 2.193 + 0.178 * level + f.rig.arm_y, -9.536 - 1.36 * level];
    for i in 0..6 {
        let mut sector = base;
        sector.rot_y(0x2AAA * i);
        let mut m = sector;
        m.translate([0.0, height - 0.5, -15.024]);
        out.push((51, m));
        m.translate([0.0, -0.8, 0.454]);
        m.rot_y(turn[2]);
        out.push((52, m));
        let mut m = sector;
        m.translate([0.0, 8.632, -15.351]);
        m.rot_x(turn[0]);
        out.push((49, m));
        m.translate([0.0, -2.661, 0.0]);
        m.rot_x(turn[1]);
        out.push((50, m));
        let mut m = sector;
        m.translate(arm);
        out.push((56, m));
        if !hidden[i as usize] {
            sector.translate([0.0, f.rig.arm_y, 0.0]);
            out.extend(list(&[128, 129], sector));
        }
    }
    out.extend(list(&[62, 63, 64, 82, 112, 113, 164, 165, 166, 167, 168, 169, 170], base));
    out.extend(list(&[60, 61, 65, 66, 67, 68, 69, 156, 157], base));
    // 0x360A58 / 0x361658
    let mut m = base;
    m.rot_y(FLASH_YAW.get(s.flash.3 as usize).copied().unwrap_or(0));
    out.push((111, m));
    let beat = t.beat.get((usize::from(s.beat as u16) + 59) % 60).copied().unwrap_or(0);
    let smoke = s.smoke.0 != 0;
    for i in 0..6 {
        if hidden[i] {
            continue;
        }
        let mut sector = base;
        sector.rot_y(0x2AAA * i as i32);
        let (l, wheels): (&[u32], &[u32]) = if smoke {
            let n = s.smoke.1 as usize;
            let mut m = sector;
            m.translate(t.smoke.get(n).copied().unwrap_or_default());
            out.push((55, m));
            let mut m = sector;
            m.translate([6.4479, 3.5602, -11.1772]);
            m.rot_y(-0x1555);
            m.rot_x(t.smoke_turn.get(n).copied().unwrap_or(0));
            out.push((54, m));
            (&[125, 126, 127, 57, 58, 59, 109, 131, 132, 133, 134, 135, 136], &[83, 85, 86, 87, 88, 89])
        } else {
            match side[i] {
                1 => (&[125, 127, 53, 57, 59, 109, 131, 133, 134, 136], &[83, 86, 87, 89]),
                2 => (&[125, 126, 53, 57, 58, 109, 131, 132, 134, 135], &[83, 85, 87, 88]),
                _ => (&[125, 126, 127, 53, 57, 58, 59, 109, 131, 132, 133, 134, 135, 136], &[83, 85, 86, 87, 88, 89]),
            }
        };
        out.extend(list(l, sector));
        let mut m = sector;
        m.translate([0.0, 3.672 + f.rig.wheel_y, -11.067]);
        m.rot_x(s.spin);
        out.extend(list(wheels, m));
        let mut m = sector;
        m.translate([1.598, 4.022, -14.35]);
        m.rot_x(beat);
        out.push((84, m));
    }
    out
}

/// 0x5E1F08: a ring's chunk by its frames / 4.
const RING: [u32; 10] = [90, 91, 92, 93, 94, 95, 96, 97, 98, 99];
/// 0x5E2278 ([gp+0x640] on stage 38): a splash's chunk and alpha by its frames.
#[rustfmt::skip]
const SPLASH: [(u32, f32); 36] = [
    (137, 1.0), (137, 1.0), (138, 1.0), (139, 1.0), (139, 1.0), (140, 1.0), (141, 1.0), (141, 1.0), (142, 1.0), (143, 1.0),
    (143, 1.0), (144, 1.0), (145, 1.0), (145, 1.0), (146, 1.0), (147, 1.0), (147, 1.0), (148, 1.0), (148, 1.0), (149, 1.0),
    (149, 1.0), (149, 1.0), (150, 1.0), (150, 1.0), (150, 0.95), (150, 0.9), (151, 0.85), (151, 0.8), (151, 0.75), (151, 0.7),
    (151, 0.65), (152, 0.6), (152, 0.5), (152, 0.4), (152, 0.2), (152, 0.1),
];

/// Stage 38's water after thirty_eight's draws, each with its alpha (0x2A9308's; 1 for 0x2A8900's), with [64E4DF] and
/// the water shown (crate::dead_or_alive::doa2::camera::Water): 0x30DD70 each ring (ALPHA (0, 2, 0, 1)) at its place, twice its size wide,
/// its frames / 4's chunk; then 0x30EDB0 each splash (ALPHA (0, 1, 0, 1)) moved 0.5 toward the eye [64E480], turned by
/// the yaw [64E46C] and the pitch [64E468] back, sized (s, 0.75 s, s) by +0x20 x +0x24, lifted [64B9B8] -0.2, its axes
/// x [64B9BC] 0.66, its frames' chunk with their alpha x +0x1C.
pub fn water(f: &doa2::commands::Fight) -> Vec<(u32, Mat, f32)> {
    let w = &f.water;
    if f.e4df == 0 || !w.shown {
        return Vec::new();
    }
    // (0x48B060 the identity here: not lifted as thirty_eight's)
    let base = Mat::IDENTITY;
    let mut out: Vec<_> = w
        .rings
        .iter()
        .map(|r| {
            let mut m = base;
            m.translate(r.at);
            let s = r.size + r.size;
            m.scale([s, 1.0, s]);
            (RING[usize::try_from(r.frames >> 2).unwrap_or(0).min(9)], m, 1.0)
        })
        .collect();
    for &i in &w.order {
        let (Some(s), Some(&(_, frames))) = (w.splash.get(usize::from(i)), f.s38.splash.get(usize::from(i))) else { continue };
        let mut m = base;
        m.translate(s.at);
        let e = f.cam.e480;
        let d = normalize([e[0] - s.at[0], e[1] - s.at[1], e[2] - s.at[2], 0.0]);
        m.translate([d[0] * 0.5, d[1] * 0.5, d[2] * 0.5]);
        m.rot_y(f.cam.e46c);
        m.rot_x(-f.cam.e468);
        let k = s.scale * s.ring;
        m.scale([k, k * 0.75, k]);
        m.translate([0.0, -0.2, 0.0]);
        m.scale([0.66; 3]);
        let (chunk, a) = SPLASH[usize::try_from(frames).unwrap_or(0).min(35)];
        out.push((chunk, m, a * s.alpha));
    }
    out
}

/// The blending a stage's draw code gives chunk `chunk` (None: its strips' own): 3 (alpha) through 0x2A9308 (stage
/// 12's glass 38..45, stage 14's flip-books, stage 10's seats; 0x2A9668's at 0.99: stage 18's), 1 (added) for stage 14's chunk 75 (ALPHA (1, 2, 2, 0, 0x60): its colour
/// plus 3/4 of what is behind; shortcut: drawn as added), stage 38's water 171 (0x3615E0: ALPHA (0, 2, 0, 1)) and stage 9's 137 (0x326520: the same).
/// Stage 38's rings (0x30D898 over 0x5E1F08) and splashes (0x30E45C over 0x5E2278) are set up by 0x2A99F0(chunk, 2, 2):
/// draw mode 2, listed and drawn after the fighters, and flag byte 2 (Q+0x28 >> 16), for which 0x2A81E8 sets TEST
/// 0x71001 by 0x2A98C8 (FB_ONLY: no depth written; M12's GS dumps): 15 (added, ALPHA (0, 2, 0, 1)) and 14 (blended).
pub fn blend(stage: u8, chunk: u32) -> Option<u8> {
    match (stage, chunk) {
        (12, 38..=45) | (14, 5..=68) | (18, 14..=18 | 48..=53 | 73..=76 | 91..=95) | (10, 108 | 113 | 115 | 117 | 119 | 121 | 123 | 125 | 127 | 109 | 129 | 130 | 133 | 135 | 147 | 148) => Some(3),
        // (stage 9's flare (`flare`): draw mode 1, listed, added over the fighters)
        (38, 90..=99) | (9, 233) => Some(15),
        // (stage 2's beams and flares under ALPHA (0, 2, 0, 1), its lamps 0x5E5670 through 0x2A9668)
        (2, 26 | 188..=192) => Some(15),
        (2, 80 | 82 | 84 | 86 | 88 | 90 | 92 | 94) => Some(3),
        (38, 137..=152) => Some(14),
        (38, 49..=52 | 54..=56 | 111 | 114..=123 | 153..=155 | 158..=163 | 172..=201) => Some(3),
        // (stage 37's through 0x2A9308 at 1: the walls and fences from outside; 51 by 0x2A9BC8 at the flicker's alpha)
        (37, 51 | 72..=77 | 81..=86 | 90..=95 | 99..=114) => Some(3),
        // (stage 19's leaves and 230 through 0x2A9308, its lamps through 0x2A9668)
        (19, 55..=74 | 230 | 114..=124 | 142 | 148 | 180..=207) => Some(3),
        // (stage 36's cage sides and doors through 0x2A9308, its lamps 81 through 0x2A9668)
        (36, 0 | 81 | 87..=92) => Some(3),
        // (stage 20's lamps' glows through 0x2A9308)
        (20, 48 | 50) => Some(3),
        // (stage 24's through 0x2A9308: the last wall and 65, 69)
        (24, 65 | 69 | 74) => Some(3),
        (14, 75) | (38, 171) | (9, 137) => Some(1),
        // (stage 44 draws stage 38's parts by the same code: `forty_four`)
        (44, _) => (49..=201).find(|&k| forty_four(k) == Some(chunk)).and_then(|k| blend(38, k)),
        _ => None,
    }
}

/// Stage 44 (the rig at night) runs stage 38's draw code (task 0x36D6F0: 0x36DDA0, 0x36E3A8, 0x36DE78, 0x36DEE8,
/// 0x36DFB0, 0x36D9B8 and 0x36E5D8 are 0x360E40 .. 0x361658 over its own chunk table [gp+0xBB4] and lists
/// 0x5FBC10..0x5FBF68; the rings 0x5E1F58 and splashes 0x5E2398 by 0x30D93C / 0x30E4A4) on the same state and
/// tables: stage 38's chunk `c` as stage 44's, None for 0x361488's 124 (0x36E3A8 draws none before the mirror images).
pub fn forty_four(c: u32) -> Option<u32> {
    match c {
        49..=89 => Some(c + 35),
        90..=99 => Some(c - 41),
        124 => None,
        109..=136 => Some(c + 16),
        137..=152 => Some(c - 69),
        153..=155 => Some(c),
        156..=201 => Some(c - 1),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // tests: a failure stops them
mod tests {
    use super::*;

    /// Stage 38's tables (0x5F7600.., 0x5E1F08, 0x5E2278) as `forty_four` turns them are stage 44's (0x5FBC10..,
    /// 0x5E1F58, 0x5E2398): 600 frames of its draws matched ee's (doa2draw scratch p7/tmp44.rs).
    #[test]
    fn stage_fortyfours_tables_are_thirtyeights_turned() {
        let turned = |l: &[u32]| l.iter().map(|&c| forty_four(c).unwrap()).collect::<Vec<_>>();
        assert_eq!(turned(&[62, 63, 64, 82, 112, 113, 164, 165, 166, 167, 168, 169, 170]), [97, 98, 99, 117, 128, 129, 163, 164, 165, 166, 167, 168, 169]);
        assert_eq!(turned(&[70, 72, 74, 76, 78, 80, 60, 61, 65, 66, 67, 68, 69, 156, 157]), [105, 107, 109, 111, 113, 115, 95, 96, 100, 101, 102, 103, 104, 155, 156]);
        assert_eq!(turned(&[53, 57, 58, 59, 109, 131, 132, 133, 134, 135, 136]), [88, 92, 93, 94, 125, 147, 148, 149, 150, 151, 152]);
        assert_eq!(turned(&[158, 163, 172, 201, 114, 123, 90, 99, 137, 152]), [157, 162, 171, 200, 130, 139, 49, 58, 68, 83]);
        assert_eq!(forty_four(124), None);
    }

    /// The flip-books' textures in the PS2's RAM at doa2draw's M13 stills (list place now = its first's + flips, mod the
    /// list's length): stage 20 at clock 279 (48's from 15 of 16 to 5, 52's from 35 of 67 to 38), 24 at 307 (chunk 24
    /// from 0 of 19 to 1), 18 at 278 (91's from 0 of 10 to 0, 14's of 8 to 5, 73's of 16 to 13).
    #[test]
    fn flip_books_turn_as_the_ps2s_ram_shows() {
        assert_eq!((15 + flips(20, 278, 48)) % 16, 5);
        assert_eq!((35 + flips(20, 278, 52)) % 67, 38);
        assert_eq!(flips(24, 306, 24) % 19, 1);
        assert_eq!([flips(18, 277, 91) % 10, flips(18, 277, 14) % 8, flips(18, 277, 73) % 16], [0, 5, 13]);
    }

    #[test]
    fn stage_nines_flare_sits_on_the_view_by_the_clock() {
        let c = doa2::camera::Camera { e480: [0.0, 2.0, -5.0], e490: [0.0, 2.0, 5.0], e4a0: 35.5, ..Default::default() };
        assert!(flare(0x21A, &c).is_none() && flare(0x617, &c).is_none() && flare(0x706, &c).is_none());
        let (k, m, t) = flare(0x37D, &c).unwrap();
        assert_eq!((k, [t[0], t[1], t[2]]), (233, [0.7, 0.3, 0.3]));
        let at = m.point([0.0, 0.0, 0.0]);
        assert!((at[2] + 5.0 - 0.301).abs() < 1e-5 && (at[1] - 2.0).abs() < 1e-6, "{at:?}");
    }

    #[test]
    fn a_wall_shows_to_an_eye_in_front_and_fades_at_a_slant() {
        let w = |fade| Wall { chunk: 0, point: [0.0, 0.0, -8.0], normal: [0.0, 0.0, 1.0], fade };
        assert_eq!(w(false).alpha([0.0, 1.0, 0.0]), Some(1.0));
        assert_eq!(w(false).alpha([0.0, 1.0, -9.0]), None);
        assert_eq!(w(true).alpha([0.0, 0.0, -7.0]), Some(1.0));
        let a = w(true).alpha([4.0, 0.0, -7.0]).unwrap();
        assert!((a - 2.0 / 17f32.sqrt()).abs() < 1e-6);
        assert_eq!(w(true).alpha([4.0, 0.0, -8.0]), None);
    }

    /// The ee's VERSUS fight on stage 37 (doa2draw scratch s2/e37): 0x5F4E2C 1.65 from the load, 0.0125 less a frame
    /// from the phase's 0, 0 after 132.
    #[test]
    fn stage_thirty_sevens_gates_sink_at_the_fight() {
        let mut f = doa2::commands::Fight { e4df: 1, e2e2: 4, e4e1: 5, ..Default::default() };
        let mut h = thirty_seven_gate(None, &f);
        assert_eq!(h, 1.65);
        h = thirty_seven_gate(Some(h), &f);
        assert_eq!(h, 1.65);
        f.e4e1 = 0;
        for _ in 0..131 {
            h = thirty_seven_gate(Some(h), &f);
        }
        assert!(0.0 < h && h < 0.0126);
        assert_eq!(thirty_seven_gate(Some(h), &f), 0.0);
    }

    #[test]
    fn stage_tens_fades_are_the_draw_codes() {
        let mut t = Ten { eye: [-17.0, 2.0, -1.6], yaw: 0, fighters: [[-1.0, 1.0, 0.0], [1.0, 1.0, 0.0]], lit: [1; 9] };
        let s = ten_fades(&t);
        assert_eq!(s[2], (108, 0.3));
        assert_eq!(s[7], (121, 1.0));
        t.eye[2] = 3.9;
        assert_eq!(ten_fades(&t)[..2], [(148, 0.0), (130, 0.0)], "an eye 3.7 to 4.1 out: the lights hidden");
    }
}
