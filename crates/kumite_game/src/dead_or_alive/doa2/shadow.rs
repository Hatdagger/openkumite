//! The fighters' shadows (SLUS_200.71; drawing only: nothing here is fought with). After the fighters' draw 0x23E370
//! runs 0x23EA28 (whether, and how dark: 0x23EB10, 0x2A3258), then 0x23ECB0 draws each side's 15 shadow chunks (the
//! costume list's 0xFC) by 0x23E3F8: each a closed volume put on the floor under a bone (0x23E998 between two bones'
//! places, 0x23E8F0 from one along a way), its third axis along the light. 0x2A2410 sends a chunk's triangles facing
//! the screen with alpha d / 2, the others with 0 (TEST: not where the frame's alpha has bit 7, nearer than the depth,
//! depth not written), then a sprite over the chunk darkens the pixels left at d / 2 or more to x (d / 2) / 128 and
//! sets their bit 7 (FBA): the floor inside a volume darkened once; the fighters (drawn with FBA) never.

use super::commands::Fight;
use super::ground::Ground;
use super::light::Record;
use super::vmath::{div, normalize, sin16, Mat};

/// 0x23EA28 on the frame of `f`, light 1's record `rec` (0x5C52F0 + 0x40) and [652D94] `level` (0xFF: none; it eases
/// toward the stage's level): the shadows' way (0x668E30, its y -1) and [64F539] (0x2A3258: the darkness d), or none.
/// shortcut: [64EE3A], [64E32C] == 2, the tag record 0x4898F0 and stage 0x1E's own angles ([64E59C] / [64E5A0]) are not
/// ported (none of them in a VS fight); upgrade: port them with their fields.
pub fn light(f: &Fight, rec: &Record, level: &mut u16) -> Option<([f32; 4], u8)> {
    if f.e4df == 0 || f.e4df == 3 && matches!(f.e2e2, 3 | 9) || f.e2e0 == 1 {
        return None;
    }
    // 0x23EB10: the level (not while paused) by the stage (jump table 0x6130E0)
    if f.e452 == 0 {
        let s = u32::from(*level);
        *level = match f.e2e0 {
            0 | 3 => 0xE6,
            8 | 25 | 26 | 34 | 35 => ((3 * s + 0xBE) >> 2) as u16,
            _ => ((3 * s + 0xC8) >> 2) as u16,
        };
    }
    // the way: light 1's pitch (one from below turned over, halved, + 0x2000) and yaw, (0, 0, 1 / sin) turned by them
    let (mut pitch, mut yaw) = ((rec.pitch & 0xFFFF) as i32, (rec.yaw & 0xFFFF) as i32);
    if (0x4000..=0xC000).contains(&pitch) {
        (pitch, yaw) = ((0x8000 - pitch) & 0xFFFF, (yaw + 0x8000) & 0xFFFF);
    }
    pitch = if pitch > 0x8000 { 0x2000 } else { pitch / 2 + 0x2000 };
    let s = sin16(pitch);
    let mut m = Mat::IDENTITY;
    m.rot_y(yaw);
    m.rot_x(pitch);
    let way = m.apply([0.0, 0.0, div(1.0, s)], 0.0);
    if *level >= 0xFD {
        return None;
    }
    // 0x2A3258: ((level / 255)^2 x 255 + 3 level) / 4
    let s = u32::from(*level & 0xFF);
    let k = s as f32 / 255.0;
    let sq = (k * k * 255.0) as u32 & 0xFF;
    Some((way, ((sq + 3 * s) >> 2) as u8))
}

/// 0x23E3F8: side `p`'s shadow chunks' places (0x668E40 at each 0x2A2410), in the order drawn: (the place in the costume
/// list's 0xFC, the matrix, rows as the game's: p' = p x M). `bones` its bone matrices (0x48C4E0 + 0x5C0 p), `way`
/// [`light`]'s, `g` the ground; none when its hips (bone 2) are more than 3 above the plane or 0.5 below it.
/// Stage 0 puts each bone's place on the ground under it (0x23E860), the others on the plane under the hips (0x23E818).
pub fn places(bones: &[Mat], way: [f32; 4], g: &Ground, stage: u8) -> Option<Vec<(usize, Mat)>> {
    let t = |b: usize| bones.get(b).map(|m| [m.0[3][0], m.0[3][1], m.0[3][2]]);
    let row = |b: usize, r: usize| bones.get(b).map(|m| [m.0[r][0], m.0[r][1], m.0[r][2]]);
    let hips = t(2)?;
    // [652D98] the plane (0.2 over the ground under the hips), [652D9C] the places' height 0.01 under it
    let plane = g.cell_height(hips[0], hips[2]) + 0.2;
    let y = plane - 0.01;
    let h = hips[1] - plane;
    if 3.0 < h || h < -0.5 {
        return None;
    }
    // 0x23E818 / 0x23E860: a point along the way down to the plane (stage 0: the ground there + 0.2 when the point is
    // higher)
    let on = |p: [f32; 3]| {
        let d = p[1] - plane;
        let (x, z) = (p[0] - way[0] * d, p[2] - way[2] * d);
        let y = if stage != 0 {
            y
        } else {
            let top = g.cell_height(x, z) + 0.2;
            if p[1] < top {
                p[1]
            } else {
                top
            }
        };
        [x, y, z]
    };
    // (0x23EB10 left 0x668E40 the identity)
    let mut out = Mat::IDENTITY.0;
    out[2] = [way[0] * 0.4, -way[1] * 0.4, way[2] * 0.4, out[2][3]];
    // 0x23E998 from `a` to `b` (both on the floor) / 0x23E8F0 from `a` along `v` (taken down the way to the floor's)
    let place = |a: [f32; 3], d: [f32; 3]| {
        let mut r = out;
        r[0] = normalize([-d[2], r[0][1], d[0], r[0][3]]);
        r[1] = [d[0], d[1], d[2], r[1][3]];
        r[3] = [a[0], a[1], a[2], r[3][3]];
        Mat(r)
    };
    let seg = |a: [f32; 3], b: [f32; 3]| place(a, [b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
    let along = |a: [f32; 3], v: [f32; 3]| place(a, [v[0] - way[0] * v[1], 0.0, v[2] - way[2] * v[1]]);
    let neg = |v: [f32; 3]| v.map(|x| -x);
    let p = |b: usize| t(b).map(on);
    Some(vec![
        (2, along(p(2)?, row(2, 1)?)),
        (0, seg(p(2)?, p(1)?)),
        (1, along(p(1)?, row(1, 1)?)),
        (14, seg(p(14)?, p(10)?)),
        (10, seg(p(10)?, p(11)?)),
        (11, along(p(11)?, neg(row(11, 0)?))),
        (8, seg(p(8)?, p(4)?)),
        (4, seg(p(4)?, p(5)?)),
        (5, along(p(5)?, row(5, 0)?)),
        (12, seg(p(12)?, p(13)?)),
        (13, seg(p(13)?, p(9)?)),
        (9, along(p(9)?, row(9, 2)?)),
        (6, seg(p(6)?, p(7)?)),
        (7, seg(p(7)?, p(3)?)),
        (3, along(p(3)?, neg(row(3, 2)?))),
    ])
}
