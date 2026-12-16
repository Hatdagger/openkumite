//! Title and selection screens drawn in the game's 512×480 coordinate space.
use super::{
    frame::menu_background,
    hud,
    menu::{Menu, Screen},
    raster::{Frame, Page, Pixel, W},
};
use anyhow::Result;
use kumite_game::tobal2::fight::STARTERS;
use ok_tobal2_converter::vram::Vram;
use std::path::Path;

pub struct Art {
    logo: Vram,
    title: Vec<Pixel>,
    select: Vec<Pixel>,
}
const WHITE: [u8; 3] = [128; 3];
const SILVER: [u8; 3] = [217, 216, 224];
impl Art {
    pub fn load(root: &Path) -> Result<Self> {
        let mut logo = Vram::default();
        for id in [1089, 1093, 1097] {
            logo.hud(id, &kumite_fs::read(&root.join(format!("raw/{id}.bin")))?)?;
        }
        Ok(Self { logo, title: menu_background(root, 635)?, select: menu_background(root, 636)? })
    }
    pub fn draw(&self, out: &mut Frame, mem: &Vram, m: &Menu, tick: u32) {
        if m.screen == Screen::Select {
            out.pixels.copy_from_slice(&self.select);
            selection(out, mem, m, tick);
        } else {
            out.pixels.copy_from_slice(&self.title);
            title(out, &self.logo, m, tick);
        }
    }
}
fn dark(out: &mut Frame, x: usize, y: usize, w: usize, h: usize) {
    for row in out.pixels.as_chunks_mut::<W>().0.iter_mut().skip(y).take(h) {
        for px in &mut row[x..x + w] {
            for c in &mut px[..3] {
                *c = (*c / 2) + 8
            }
        }
    }
}
fn title(out: &mut Frame, mem: &Vram, m: &Menu, tick: u32) {
    // The two halves of the logo have different bit depths.
    let drift = (tick as f32 * 0.035).sin() * 1.8;
    for (x, page, clut) in [(79, 14, 16574), (256, 158, 32736)] {
        for y in 0..241 {
            for col in 0..177 {
                let pixel = mem.texel(page, clut, (col * 188 / 177) as u8, (y * 256 / 241) as u8);
                if pixel != 0 {
                    out.pixels[(y + 49 + (drift + 2.) as usize - 2) * W + x + col] = super::raster::shade(pixel, [121; 3], 0);
                }
            }
        }
    }
    dark(out, 132, 296, 248, 114);
    if m.screen == Screen::Champion {
        text(out, 181, 313, "CHAMPION", [181, 255, 126]);
        hud::name(out, mem, STARTERS[m.picks[0].slot].name, 219, 348, false, [255, 179, 60]);
        text(out, 210, 382, "START", SILVER);
    } else {
        let active = usize::from(m.versus);
        dark(out, 146, 302 + 20 * active, 220, 20);
        for (i, label) in ["TOURNAMENT", "VS", "QUEST", "TRAINING", "OPTIONS"].iter().enumerate() {
            let y = 305 + 20 * i;
            let color = if active == i {
                [175, 255, 132]
            } else if i > 1 {
                [118, 115, 121]
            } else {
                SILVER
            };
            text(out, 182, y, label, color);
        }
        let y = 305 + 20 * active;
        for h in 0..7 {
            out.rect([150, y + h, 2 + h * 2, 1], [245; 3]);
            out.rect([150, y + 13 - h, 2 + h * 2, 1], [245; 3]);
        }
    }
    for (x, w, h, u, v, clut) in [(179, 220, 25, 0, 0, 17214), (288, 24, 24, 0, 28, 16702), (104, 24, 25, 32, 28, 16958)] {
        out.sprite(mem, Page { page: 13, clut }, [x, 420], [u, v], [w, h], WHITE);
    }
    for (x, u) in [(128, 60), (139, 188), (150, 188), (161, 156)] {
        out.sprite(mem, Page { page: 28, clut: 22387 }, [x, 424], [u, 40], [16, 16], WHITE);
    }
}
fn selection(out: &mut Frame, mem: &Vram, m: &Menu, tick: u32) {
    for (x, u, v) in [
        (43, 184, 88),
        (69, 96, 128),
        (97, 56, 88),
        (125, 56, 212),
        (153, 56, 88),
        (181, 184, 88),
        (207, 136, 212),
        (235, 0, 128),
        (261, 56, 212),
        (309, 84, 212),
        (337, 0, 128),
        (363, 60, 168),
        (389, 0, 128),
        (415, 184, 88),
        (441, 136, 212),
    ] {
        out.sprite(mem, Page { page: 29, clut: 22385 }, [x, 44], [u, v], [28, 40], [55, 137, 255]);
    }
    for i in 0..if m.versus { 2 } else { 1 } {
        if m.locked[i] {
            continue;
        }
        let pick = m.picks[i];
        let start = m.first[i];
        let left = i * 256;
        for j in 0..4 {
            let slot = (start + j) % STARTERS.len();
            let fighter = STARTERS[slot];
            let x = left + 8 + 60 * j;
            out.sprite(mem, Page { page: 141, clut: fighter.palette_row * 64 }, [x as i32, 100], fighter.portrait, [56, 70], WHITE);
            if pick.slot == slot {
                let color = if tick % 30 < 8 { [255, 213, 20] } else { [255, 30, 12] };
                for rect in [[x, 100, 56, 2], [x, 168, 56, 2], [x, 100, 2, 70], [x + 54, 100, 2, 70]] {
                    out.rect(rect, color)
                }
            }
        }
        for (x, u, v, clut) in [(6, 224, 0, 19253), (228, 176, 20, 19254)] {
            out.sprite(mem, Page { page: 61, clut }, [left as i32 + x, 85], [u, v], [16, 13], WHITE);
        }
        let x = left + 6;
        out.rect([x, 184, 242, 70], [179, 180, 191]);
        out.rect([x + 1, 185, 240, 68], [245; 3]);
        for line in 0..66 {
            out.rect([x + 2, 186 + line, 238, 1], [0, 0, 187 - line as u8 * 2]);
        }
        text(out, x + 8, 191, "Pick Fighter", SILVER);
        text(out, x + 8, 211, if pick.alternate { "COSTUME 2" } else { "Up-Costume 2" }, SILVER);
        hud::name(out, mem, STARTERS[pick.slot].name, left as i32 + 10, 232, false, [182, 240, 28]);
        if !m.versus {
            continue;
        }
        let x = if i == 0 { 48 } else { 334 };
        out.rect([x - 4, 386, 140, 20], [116; 3]);
        for step in (0..132).step_by(16) {
            out.sprite(mem, Page { page: 29, clut: 276 * 64 + 55 }, [(x + step) as i32, 390], [144, 32], [(132 - step).min(16) as i32, 12], WHITE);
        }
        for (j, u) in [76, 124, 140].into_iter().enumerate() {
            out.sprite(mem, Page { page: 28, clut: 22387 }, [if i == 0 { 191 } else { 288 } + 11 * j as i32, 390], [u, 40], [16, 16], if i == 0 { [255, 55, 55] } else { [0, 100, 255] });
        }
    }
}
// Small monospaced labels keep the same advance on every host. The
// English patch uses a different alphabet from the fighter-name atlas.
fn text(out: &mut Frame, x: usize, y: usize, s: &str, color: [u8; 3]) {
    for (i, c) in s.chars().enumerate() {
        let rows = match c {
            'A' => [28, 34, 65, 65, 127, 65, 65],
            'B' => [126, 65, 65, 126, 65, 65, 126],
            'C' => [62, 65, 64, 64, 64, 65, 62],
            'D' => [124, 66, 65, 65, 65, 66, 124],
            'E' => [127, 64, 64, 124, 64, 64, 127],
            'F' => [127, 64, 64, 124, 64, 64, 64],
            'G' => [62, 65, 64, 71, 65, 65, 62],
            'H' => [65, 65, 65, 127, 65, 65, 65],
            'I' => [8; 7],
            'K' => [65, 66, 76, 112, 76, 66, 65],
            'M' => [65, 99, 85, 73, 65, 65, 65],
            'N' => [65, 97, 81, 73, 69, 67, 65],
            'O' => [62, 65, 65, 65, 65, 65, 62],
            'P' => [126, 65, 65, 126, 64, 64, 64],
            'Q' => [62, 65, 65, 65, 69, 66, 61],
            'R' => [126, 65, 65, 126, 68, 66, 65],
            'S' => [62, 65, 64, 62, 1, 65, 62],
            'T' => [127, 8, 8, 8, 8, 8, 8],
            'U' => [65, 65, 65, 65, 65, 65, 62],
            'V' => [65, 65, 65, 34, 34, 20, 8],
            'Y' => [65, 65, 34, 20, 8, 8, 8],
            'i' => [8, 0, 24, 8, 8, 8, 28],
            'c' => [0, 0, 30, 33, 32, 33, 30],
            'k' => [32, 32, 34, 36, 56, 36, 34],
            'g' => [0, 0, 30, 34, 30, 2, 28],
            'h' => [32, 32, 46, 49, 33, 33, 33],
            't' => [0, 16, 60, 16, 16, 17, 14],
            'e' => [0, 0, 30, 33, 63, 32, 30],
            'r' => [0, 0, 46, 49, 32, 32, 32],
            'p' => [0, 0, 62, 33, 62, 32, 32],
            'o' => [0, 0, 30, 33, 33, 33, 30],
            's' => [0, 0, 31, 32, 30, 1, 62],
            'u' => [0, 0, 33, 33, 33, 35, 29],
            'm' => [0, 0, 118, 73, 73, 73, 73],
            '2' => [62, 65, 1, 6, 24, 32, 127],
            '-' => [0, 0, 0, 62, 0, 0, 0],
            _ => [0; 7],
        };
        for (j, row) in rows.into_iter().enumerate() {
            for k in 0..7 {
                if row & (64 >> k) != 0 {
                    let x = x + 17 * i + 2 * k;
                    let y = y + 2 * j;

                    out.rect([x, y, 2, 2], color);
                }
            }
        }
    }
}
