//! Panoramas use a different tile order from the main stage mesh.
//! Row bases below refer to the TIM uploads in block 3 of the arena.
//! In particular, logical stage 8 is the canyon in ALLBIN 653.
use super::raster::{Frame, Pixel, H, W};
use anyhow::{ensure, Context, Result};
use ok_tobal2_converter::{blocks::word, texture::Texture};

struct Band {
    first: usize,
    y: i32,
    width: i32,
    strips: Vec<Vec<Pixel>>,
}
pub struct Backdrop {
    id: usize,
    base: Vec<Pixel>,
    bands: Vec<Band>,
}
impl Backdrop {
    pub fn new(id: usize, b: &[u8], maps: &[Texture<'_>]) -> Result<Self> {
        ensure!(b.len() >= 60, "Short Tobal 2 backdrop header");
        let mut base = Frame::new();
        base.rect([0, 0, W, H], [b[56], b[57], b[58]]);
        for k in [32, 44] {
            let x = word(b, k).unwrap_or(0).min(W);
            let y = word(b, k + 2).unwrap_or(0).min(H);
            let w = word(b, k + 4).unwrap_or(0).min(W - x);
            let h = word(b, k + 6).unwrap_or(0).min(H - y);
            if w > 0 && h > 0 {
                base.rect([x, y, w, h], [b[k + 8], b[k + 9], b[k + 10]]);
            }
        }
        let rows: &[(i32, usize, usize)] = match id {
            632 | 634 => &[(104, 3, 9), (168, 21, 9), (232, 12, 9)],
            633 => &[(84, 9, 4), (152, 1, 8)],
            635 => &[(136, 0, 9)],
            652 => &[(96, 11, 2), (160, 13, 16), (280, 6, 4)],
            636 => &[(96, 12, 2), (160, 14, 16), (280, 7, 4)],
            637 => &[(92, 3, 8), (284, 11, 8)],
            639 => &[(0, 6, 4), (80, 10, 4), (160, 14, 4), (240, 18, 4)],
            640 => &[(104, 0, 8), (172, 8, 8), (280, 16, 8)],
            641 => &[(72, 3, 8), (256, 11, 8)],
            642 => &[(104, 4, 8)],
            645 => &[(86, 2, 8), (156, 10, 8), (226, 18, 8)],
            646 => &[(76, 16, 3), (136, 0, 8), (260, 8, 8)],
            647 => &[(108, 8, 8), (156, 0, 8)],
            648 => &[(100, 0, 8)],
            649 => &[(108, 0, 8)],
            651 => &[(96, 0, 8)],
            653 => &[(80, 10, 8), (156, 2, 8), (264, 18, 8)],
            _ => &[],
        };
        let mut bands = Vec::new();
        for &(y, first, n) in rows {
            let mut strips = Vec::new();
            let tiles = maps.get(first..first + n).context("Missing Tobal 2 panorama")?;
            let width = tiles[0].width;
            ensure!(width == 64 || width == 128, "Invalid sky tile in {id}");
            for t in tiles {
                ensure!(t.width == width && t.height == tiles[0].height && t.height <= 256, "Inconsistent panorama in {id}");
                let data = t.rgba(0).context("Invalid Tobal 2 sky palette")?;
                strips.push(data.as_chunks::<4>().0.to_vec());
            }
            bands.push(Band { first, y, width: width as i32, strips });
        }
        Ok(Self { id, base: base.pixels, bands })
    }
    pub fn draw(&self, out: &mut Frame, angle: f32) {
        out.pixels.copy_from_slice(&self.base);
        let shift = (angle * 2048. / std::f32::consts::TAU).round() as i32;
        for band in &self.bands {
            let width = band.width;
            for j in 0..2048 / width {
                let origin = if matches!(self.id, 636 | 652) { 0 } else { -192 };
                let dx = (j * width + origin + shift + width).rem_euclid(2048) - width;
                if dx >= W as i32 || dx <= -width {
                    continue;
                }
                let index = if matches!(self.id, 636 | 652) && band.strips.len() == 2 {
                    match j % 8 {
                        0 => 1,
                        2 => 0,
                        _ => continue,
                    }
                } else if matches!(self.id, 636 | 652) && band.strips.len() == 4 {
                    [1, 0, 1, 2, 3, 2, 1, 0][j as usize % 8]
                } else if self.id == 646 && band.first == 16 {
                    match j % 8 {
                        4 => 0,
                        5 => 1,
                        7 => 2,
                        _ => continue,
                    }
                } else if band.strips.len() == 9 {
                    if j == 14 {
                        8
                    } else {
                        j as usize % 8
                    }
                } else {
                    j as usize % band.strips.len()
                };
                for (v, row) in band.strips[index].chunks_exact(width as usize).enumerate() {
                    let y = band.y + v as i32;
                    if !(0..H as i32).contains(&y) {
                        continue;
                    }
                    for u in (-dx).max(0)..width.min(W as i32 - dx) {
                        let px = row[u as usize];
                        if px[3] != 0 {
                            out.pixels[y as usize * W + (dx + u) as usize] = px;
                        }
                    }
                }
            }
        }
    }
}
