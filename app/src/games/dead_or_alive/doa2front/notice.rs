//! Stage 36's two-line LED board. The format 5 pack has the unlit board
//! (chunk 16), but omits 22..74, so light its dots with the engine font.

use kumite_game::bloody_roar::output::tiny_font;
use kumite_render::{Renderer, StaticMesh, StaticVertex};

const HEADER: usize = 23;
const NAME: usize = 16;
const COUNT: usize = HEADER + 2 + 2 * NAME;
const QUADS: usize = COUNT + 2 * HEADER;
const GREETING: &[u8] = b"                       WELCOME TO THE D OCTAGON.   ";

pub(super) struct Notice {
    pub mesh: StaticMesh,
    text: [u8; COUNT],
    shift: bool,
}

// SLUS-20071, 0x5F42E0: eight columns per fighter. Keep the short
// display names on the board even when the roster uses full names.
fn name(s: &str) -> [u8; NAME] {
    let s = match s {
        "RYU HAYABUSA" => "HAYABUSA",
        "JANN LEE" => "JANN-LEE",
        "LEI FANG" => "LEI-FANG",
        "GEN FU" => "GEN-FU",
        "ZACK" => " Z A C K",
        "TINA" => " T I N A",
        "EIN" => " E I N  ",
        "LEON" => " L E O N",
        "BASS" => " B A S S",
        other => other,
    };
    let mut out = [b' '; NAME];
    let n = s.len().min(NAME);
    for (to, &c) in out[(8usize.saturating_sub(n)) / 2..].iter_mut().zip(s.as_bytes()) {
        *to = if c.is_ascii_graphic() { c.to_ascii_uppercase() } else { b' ' };
    }
    out
}

fn text(names: [&str; 2], tick: u32, header: Option<&str>) -> [u8; COUNT] {
    let mut out = [b' '; COUNT];
    // A capture can supply the 23 cells from 0x691DA0. During play use
    // the welcome scroll. 0x359158 moves it 3 x 0.1 m per update,
    // and 0x359BA8 shifts in one new character at 0.6 m.
    for (i, c) in out[..HEADER].iter_mut().enumerate() {
        *c = header.and_then(|s| s.as_bytes().get(i)).filter(|c| c.is_ascii()).map_or_else(|| GREETING[(tick as usize / 6 + i) % GREETING.len()], |c| c.to_ascii_uppercase());
    }
    out[HEADER..HEADER + 2].copy_from_slice(b"VS");
    for (field, fighter) in out[HEADER + 2..].as_chunks_mut::<NAME>().0.iter_mut().zip(names) {
        *field = name(fighter);
    }
    out
}

// The original letters are half a metre wide, one metre tall and spaced
// 0.6 m apart. The lower row is 4.9 m up before the stage's 1 m lift.
fn vertices(text: &[u8; COUNT], shift: bool) -> [StaticVertex; QUADS * 4] {
    std::array::from_fn(|i| {
        let (quad, x, y) = (i / 4, (i % 2) as f32, (i / 2 % 2) as f32);
        // 0x358F1C / 0x359010: both single-row boards use the same 23
        // cells as the upper row, turned +/- a quarter turn (0x35ABC8).
        let k = if quad < COUNT { quad } else { (quad - COUNT) % HEADER };
        let (cx, top, width) = if k < HEADER {
            (k as f32 * 0.6 - 6.3 - if shift { 0.3 } else { 0. }, 7.5, 0.5)
        } else if k < HEADER + 2 {
            ((k - HEADER) as f32 * 0.6 - 0.3, 6.4, 0.5)
        } else {
            // Fit longer guest names such as YOSHIMITSU in the same 4.8 m field.
            let field = (k - HEADER - 2) / NAME;
            let start = HEADER + 2 + field * NAME;
            let count = text[start..start + NAME].iter().rposition(|&c| c != b' ').map_or(8, |i| (i + 1).max(8));
            let scale = 8. / count as f32;
            let left = if field == 0 { -6. } else { 1.2 };
            (left + ((k - start).min(count - 1) as f32 + 0.5) * 0.6 * scale, 6.4, 0.5 * scale)
        };
        let u = cx + (x - 0.5) * width;
        let pos = if quad < COUNT {
            [u, top - y, -19.4]
        } else if quad < COUNT + HEADER {
            [19.4, 6.6 - y, u]
        } else {
            [-19.4, 6.6 - y, -u]
        };
        let glyph = f32::from(text[k].clamp(32, 126) - 32);
        StaticVertex { pos, uv: [(glyph + x) / 95., y], color: [1.; 4], cell: [0.; 4], normal: [0.; 4] }
    })
}

fn atlas(r: &Renderer) -> std::sync::Arc<kumite_render::Texture> {
    const W: u32 = 95 * 5 * 4;
    const H: u32 = 9 * 4;
    let mut pixels = vec![0; (4 * W * H) as usize];
    for glyph in 0..95u8 {
        for (x, y, n) in tiny_font::runs(char::from(glyph + 32)) {
            // Capital letters occupy seven of the font's nine rows.
            for row in 0..9 {
                if row * 7 / 9 != y {
                    continue;
                }
                for dot in x..x + n {
                    for v in 0..4 {
                        for u in 0..4 {
                            let p = ((row * 4 + v) * W + (u32::from(glyph) * 5 + dot) * 4 + u) as usize * 4;
                            let a = if (1..=2).contains(&u) && (1..=2).contains(&v) { 255 } else { 44 };
                            pixels[p..p + 4].copy_from_slice(&[255, 43, 7, a]);
                        }
                    }
                }
            }
        }
    }
    r.texture_smooth(W, H, &pixels)
}

impl Notice {
    pub fn update(board: &mut Option<Self>, r: &Renderer, names: [&str; 2], tick: u32, header: Option<&str>) {
        let text = text(names, tick, header);
        let shift = header.is_none() && tick % 6 >= 3;
        if let Some(b) = board {
            if b.text != text || b.shift != shift {
                b.shift = shift;
                r.update_mesh(&mut b.mesh, &vertices(&text, shift));
                b.text = text;
            }
        } else {
            let indices: Vec<_> = (0..QUADS as u32).flat_map(|i| [0, 1, 2, 2, 1, 3].map(|j| 4 * i + j)).collect();
            let mesh = r.dynamic_mesh(&vertices(&text, shift), &indices, atlas(r)).blended(15);
            *board = Some(Self { mesh, text, shift });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_side_boards_face_inward_and_follow_the_same_scroll() {
        for tick in [78, 81] {
            let v = vertices(&text(["KASUMI", "HAYABUSA"], tick, None), tick % 6 >= 3);
            for i in 0..HEADER * 4 {
                let (front, right, left) = (&v[i], &v[COUNT * 4 + i], &v[(COUNT + HEADER) * 4 + i]);
                assert_eq!(front.uv, right.uv);
                assert_eq!(front.uv, left.uv);
                assert_eq!(front.pos[0], right.pos[2]);
                assert_eq!(front.pos[0], -left.pos[2]);
                assert_eq!(right.pos[0], 19.4);
                assert_eq!(left.pos[0], -19.4);
            }
        }
    }

    #[test]
    fn stage36_versus_board() {
        let names = ["KASUMI", "RYU HAYABUSA"];
        let t = text(names, 78, None);
        assert_eq!(&t[..HEADER], b"          WELCOME TO TH");
        assert_eq!(&t[HEADER..HEADER + 2], b"VS");
        assert_eq!(&t[HEADER + 2..HEADER + 10], b" KASUMI ");
        assert_eq!(&t[HEADER + 2 + NAME..HEADER + 10 + NAME], b"HAYABUSA");
        assert_eq!(t, text(names, 78 + 6 * GREETING.len() as u32, None));
        let guests = text(["YOSHIMITSU", "BAKURYU"], 0, None);
        assert_eq!(&guests[HEADER + 2..HEADER + 12], b"YOSHIMITSU");
        let v = vertices(&guests, false);
        assert!(v[(HEADER + 11) * 4 + 1].pos[0] < -1.2);
    }
}
