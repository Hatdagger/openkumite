//! Soulcalibur (Dreamcast) presentation kept in the pack's `sc1/CINIT.DAT`: the match announcer's sample bank
//! (entry 2, child 2: a `SOSB` one-shot bank of AICA ADPCM samples) and the in-fight name page (entry 1, child 14:
//! a compressed 4-bit page holding every fighter's name and the bar piece).
//!
//! The announcer bank's samples, as recognised by ear-model transcription of the user's disc (the game program's own
//! table of which call plays which sample is not read): 0 to 10 the numbers ZERO to TEN, 11 VERSUS, 12 BATTLE,
//! 13 FINAL ROUND, 15 FIGHT, 16 K.O., 17 DOUBLE K.O., 18 PERFECT, 19 RING OUT, 21 TIME UP, 22 DRAW, 25 ROUND,
//! 32 + group each fighter's name. The rest are narration.
use anyhow::{ensure, Context, Result};
use ok_soulcalibur_dc_converter::{nlz, olnk};
use std::path::Path;

/// The announcer's samples for the calls Cross-fight makes.
pub mod line {
    pub const FINAL_ROUND: usize = 13;
    pub const FIGHT: usize = 15;
    pub const KO: usize = 16;
    pub const DOUBLE_KO: usize = 17;
    pub const PERFECT: usize = 18;
    pub const RING_OUT: usize = 19;
    pub const TIME_UP: usize = 21;
    pub const DRAW: usize = 22;
    pub const ROUND: usize = 25;
}

/// The pack's `CINIT.DAT`.
pub fn cinit(root: &Path) -> Result<Vec<u8>> {
    kumite_fs::read(&root.join(super::DIR).join("CINIT.DAT")).context("Missing Soulcalibur CINIT.DAT")
}

/// One announcer sample: 16-bit mono at `rate` Hz.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub rate: u32,
    pub pcm: Vec<i16>,
}

fn u16_at(d: &[u8], o: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(d.get(o..o + 2).context("short Soulcalibur bank")?.try_into()?))
}
fn u32_at(d: &[u8], o: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(d.get(o..o + 4).context("short Soulcalibur bank")?.try_into()?))
}

/// AICA ADPCM (Yamaha 4-bit, low nibble first) to 16-bit PCM.
pub fn adpcm(d: &[u8], n: usize) -> Vec<i16> {
    const SCALE: [i32; 8] = [0xE6, 0xE6, 0xE6, 0xE6, 0x133, 0x199, 0x200, 0x266];
    let (mut s, mut step) = (0i32, 0x7Fi32);
    let mut out = Vec::with_capacity(n);
    for i in 0..n.min(d.len() * 2) {
        let v = i32::from(if i & 1 == 1 { d[i >> 1] >> 4 } else { d[i >> 1] & 15 });
        let delta = (step * ((v & 7) * 2 + 1)) >> 3;
        s = if v & 8 != 0 { s - delta } else { s + delta }.clamp(-32768, 32767);
        step = ((step * SCALE[(v & 7) as usize]) >> 8).clamp(0x7F, 0x6000);
        out.push(s as i16);
    }
    out
}

/// A `SOSB` bank's samples (each entry's AICA register image: start address, length in samples, pitch).
pub fn bank(d: &[u8]) -> Result<Vec<Sample>> {
    ensure!(d.get(..4) == Some(b"SOSB"), "not a Soulcalibur sample bank");
    let count = u32_at(d, 12)? as usize;
    ensure!(count <= 1024, "a sample bank of {count} entries");
    (0..count)
        .map(|i| {
            let e = u32_at(d, 16 + 4 * i)? as usize;
            let ctl = u16_at(d, e + 4)?;
            let start = (usize::from(ctl & 0x7F) << 16) | usize::from(u16_at(d, e + 6)?);
            let len = usize::from(u16_at(d, e + 10)?);
            let pitch = u16_at(d, e + 0x10)?;
            // OCT (signed 4 bits) and FNS (10 bits): 44100 * 2^oct * (1 + fns / 1024)
            let oct = i32::from((pitch >> 11) & 15);
            let oct = if oct >= 8 { oct - 16 } else { oct };
            let rate = 44100. * 2f64.powi(oct) * (1. + f64::from(pitch & 0x3FF) / 1024.);
            ensure!((ctl >> 7) & 3 == 2, "Soulcalibur sample {i} is not ADPCM");
            let data = d.get(start..).context("Soulcalibur sample past its bank")?;
            Ok(Sample { rate: rate.round() as u32, pcm: adpcm(data, len) })
        })
        .collect()
}

/// The match announcer's samples from `CINIT.DAT`.
pub fn announcer(cinit: &[u8]) -> Result<Vec<Sample>> {
    let sound = olnk::entries(cinit)?.get(2).copied().context("no Soulcalibur sound archive")?;
    let bank_data = olnk::entries(sound)?.get(2).copied().context("no Soulcalibur announcer bank")?;
    bank(bank_data)
}

/// The name page's side.
pub const PAGE: usize = 256;

/// The name page as RGBA (256 x 256, white text whose alpha is its brightness), from `CINIT.DAT`.
pub fn name_page(cinit: &[u8]) -> Result<Vec<u8>> {
    let effects = olnk::entries(cinit)?.get(1).copied().context("no Soulcalibur effect pages")?;
    let packed = olnk::entries(effects)?.get(14).copied().context("no Soulcalibur name page")?;
    let (raw, _) = nlz::decompress(packed, 0x10000)?;
    page4(&raw)
}

/// A 4-bit page: a 0x40-byte header (size words at 0x3C) then 256 x 256 twiddled texels.
fn page4(raw: &[u8]) -> Result<Vec<u8>> {
    ensure!(u32_at(raw, 0)? == 0x10 && u16_at(raw, 0x3C)? == 64 && u16_at(raw, 0x3E)? == 256, "not a Soulcalibur 4-bit page");
    let texels = raw.get(0x40..0x40 + PAGE * PAGE / 2).context("short Soulcalibur page")?;
    let mut out = vec![0u8; PAGE * PAGE * 4];
    for i in 0..PAGE * PAGE {
        let b = texels[i >> 1];
        let n = usize::from(if i & 1 == 1 { b >> 4 } else { b & 15 });
        let (x, y) = ok_soulcalibur_dc_converter::texture::untwiddle(i);
        // (the page's colours are a grey ramp in index order: the index is the brightness)
        let v = n as u8 * 17;
        let at = (y * PAGE + x) * 4;
        out[at..at + 4].copy_from_slice(&[v, v, v, v.saturating_mul(2).max(v)]);
    }
    Ok(out)
}

/// Each fighter group's cell on the name page (column, row of 10): the page lists them in the select screen's
/// order, two to a row.
pub fn name_cell(group: usize) -> Option<(usize, usize)> {
    // page order: Mitsurugi, Seung Mina, Taki, Maxi, Voldo, Sophitia, Siegfried, Rock, Hwang, Ivy, Kilik, Xianghua,
    // Lizardman, Yoshimitsu, Edge Master, Nightmare, Astaroth, Cervantes, Inferno
    const ORDER: [usize; 19] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16, 17, 19, 18];
    let k = ORDER.iter().position(|&g| g == group)?;
    Some((k % 2, k / 2))
}

/// The cell (x0, y0, x1, y1) of `cell`, before trimming: half the page wide, a tenth of it high.
pub fn cell_box((col, row): (usize, usize)) -> [usize; 4] {
    let (w, h) = (PAGE / 2, PAGE as f32 / 10.);
    [col * w, (row as f32 * h) as usize, (col + 1) * w, ((row + 1) as f32 * h) as usize]
}

/// The tightest box around the longest run of lit rows in `area` on `page` (the page's rows sit close: a cell's
/// edge can catch a neighbour's lettering), None when it is empty.
pub fn trim(page: &[u8], [x0, y0, x1, y1]: [usize; 4]) -> Option<[usize; 4]> {
    let (x1, y1) = (x1.min(PAGE), y1.min(PAGE));
    let lit = |x: usize, y: usize| page.get((y * PAGE + x) * 4 + 3).is_some_and(|&a| a > 24);
    let row_lit = |y: usize| (x0..x1).any(|x| lit(x, y));
    let (mut best, mut run) = ((0, 0), None::<usize>);
    for y in y0..=y1 {
        match (y < y1 && row_lit(y), run) {
            (true, None) => run = Some(y),
            (false, Some(start)) => {
                if y - start > best.1 - best.0 {
                    best = (start, y);
                }
                run = None;
            }
            _ => {}
        }
    }
    let (top, bottom) = best;
    let cols: Vec<usize> = (x0..x1).filter(|&x| (top..bottom).any(|y| lit(x, y))).collect();
    Some([*cols.first()?, top, cols.last()? + 1, bottom])
}

/// The bar piece beside IVY on the name page (a rounded white strip).
pub fn bar_box(page: &[u8]) -> Option<[usize; 4]> {
    let [_, y0, x1, y1] = cell_box((1, 4));
    trim(page, [PAGE * 3 / 4 - 8, y0, x1, y1])
}

/// The name of `group` on the name page (IVY's cell without the bar piece).
pub fn name_box(page: &[u8], group: usize) -> Option<[usize; 4]> {
    let mut b = cell_box(name_cell(group)?);
    if group == 10 {
        b[2] = PAGE * 3 / 4 - 8;
    }
    trim(page, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adpcm_rises_and_falls() {
        // nibble 7 raises by 15/8 of the step, nibble 0xF lowers by the same
        let up = adpcm(&[0x77], 2);
        assert!(up[0] > 0 && up[1] > up[0]);
        let down = adpcm(&[0xFF], 2);
        assert_eq!(down[0], -up[0]);
    }

    #[test]
    fn bank_reads_entries() {
        let mut d = vec![0u8; 0x100];
        d[..4].copy_from_slice(b"SOSB");
        d[12..16].copy_from_slice(&1u32.to_le_bytes());
        d[16..20].copy_from_slice(&0x20u32.to_le_bytes());
        // entry at 0x20: ADPCM (PCMS 2), start 0x80, 4 samples, pitch 0x7000 (11025 Hz)
        d[0x24..0x26].copy_from_slice(&0x0100u16.to_le_bytes());
        d[0x26..0x28].copy_from_slice(&0x80u16.to_le_bytes());
        d[0x2A..0x2C].copy_from_slice(&4u16.to_le_bytes());
        d[0x30..0x32].copy_from_slice(&0x7000u16.to_le_bytes());
        d[0x80] = 0x77;
        let b = bank(&d).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].rate, 11025);
        assert_eq!(b[0].pcm.len(), 4);
    }

    #[test]
    fn names_follow_the_page_order() {
        assert_eq!(name_cell(0), Some((0, 0)));
        assert_eq!(name_cell(1), Some((1, 0)));
        assert_eq!(name_cell(10), Some((1, 4)));
        assert_eq!(name_cell(18), Some((0, 9)));
        assert_eq!(name_cell(19), Some((1, 8)));
        assert_eq!(name_cell(9), None);
    }

    #[test]
    fn trim_finds_the_lit_box() {
        let mut page = vec![0u8; PAGE * PAGE * 4];
        for (x, y) in [(10, 5), (20, 6), (12, 7), (40, 20)] {
            page[(y * PAGE + x) * 4 + 3] = 255;
        }
        // (the lone texel at row 20 is a neighbour's edge)
        assert_eq!(trim(&page, [0, 0, 128, 25]), Some([10, 5, 21, 8]));
        assert_eq!(trim(&page, [128, 0, 256, 25]), None);
    }

    /// With the disc's CINIT.DAT at `OK_SC1_CINIT`: the announcer bank and every fighter's name read.
    #[test]
    #[ignore]
    fn reads_the_disc() {
        let d = std::fs::read(std::env::var("OK_SC1_CINIT").unwrap()).unwrap();
        let a = announcer(&d).unwrap();
        assert_eq!(a.len(), 61);
        assert!(a.iter().all(|s| s.rate == 11025 && !s.pcm.is_empty()));
        let page = name_page(&d).unwrap();
        for g in (0..20).filter(|&g| g != 9) {
            let b = name_box(&page, g).unwrap();
            assert!(b[2] - b[0] > 20 && b[3] - b[1] > 10, "group {g}: {b:?}");
            println!("{g}: {b:?}");
        }
        println!("bar {:?}", bar_box(&page));
        assert!(bar_box(&page).is_some_and(|b| b[2] - b[0] > 40));
    }
}
