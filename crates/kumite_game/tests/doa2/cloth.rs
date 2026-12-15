//! The costumes' cloths against the game's (`ee` running SLUS_200.71; doa2draw scratch cl/trace.sh + cl/mkfix.py: VS
//! on stage 12 from boot, both pads random from the fight's load): Tengu's fan feathers and robe (tng00, P1 v Gen Fu),
//! Gen Fu's back cloths (gen01, P2 of the same fight), Ayane's skirt (aya00, P2 v Kasumi). From the player's last
//! cloth reset, each frame the game's matrices in, our cloths from the pack's `cloth.json` (the loader's rows checked
//! against the game's state) must hash as the game's points after the driver. Needs the pack (OK_DOA2_ASSETS).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::cloth::{Body, Cloths};
use kumite_game::dead_or_alive::doa2::commands::Side;
use kumite_game::dead_or_alive::doa2::vmath::Mat;
use serde_json::Value;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn word(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// A matrix from its 12 words (rows x, y, z, place; the w column 0, 0, 0, 1).
fn mat(b: &[u8]) -> Mat {
    let f = |k: usize| f32::from_bits(word(b, 4 * k));
    Mat(std::array::from_fn(|r| [f(3 * r), f(3 * r + 1), f(3 * r + 2), if r == 3 { 1.0 } else { 0.0 }]))
}

/// FNV-1a (low 32 bits) of the points: columns 0..C-1 pos, off, vel, last; column C pos (x, y, z each).
fn hash(c: &Cloths) -> String {
    let mut words = vec![];
    for cl in &c.cloths {
        for row in &cl.rows {
            for (j, p) in row.pts.iter().enumerate() {
                let vs: &[[f32; 4]] = if j < cl.cols { &[p.pos, p.off, p.vel, p.last] } else { &[p.pos] };
                words.extend(vs.iter().flat_map(|v| [v[0], v[1], v[2]]));
            }
        }
    }
    let h = words.iter().flat_map(|w| w.to_le_bytes()).fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("{:08x}", h as u32)
}

#[test]
fn our_cloths_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let stages: Value = serde_json::from_slice(&std::fs::read(root.join("stage_data/index.json")).unwrap()).unwrap();
    for fx in [include_str!("cloth_tng00.json"), include_str!("cloth_gen01.json"), include_str!("cloth_aya00.json")] {
        let fx: Value = serde_json::from_str(fx).unwrap();
        let name = fx["costume"].as_str().unwrap();
        let at = root.join(format!("models/char/{name}.cloth.json"));
        let json = std::fs::read(&at).unwrap_or_else(|e| panic!("{}: {e} (a pack from ok_doa2_converter with the cloths)", at.display()));
        let mut cloths = Cloths::from_json(&serde_json::from_slice(&json).unwrap());
        // the loader's rows as the game's state has them (+0x40 + 0x20 i: the way out, +0x18 the length; +0x240 rest)
        let state = hex(fx["state"].as_str().unwrap());
        assert_eq!(cloths.cloths.len() * 0x290, state.len(), "{name}: the cloths");
        for (k, c) in cloths.cloths.iter().enumerate() {
            let s = &state[0x290 * k..];
            assert_eq!((usize::from(s[4]), c.cols, c.mid, c.flags), (c.rows.len(), usize::from(s[5]), usize::from(s[6]), s[7]), "{name} cloth {k}");
            for (i, r) in c.rows.iter().enumerate() {
                let o = 0x40 + 0x20 * i;
                assert_eq!([0, 4, 8, 0x18].map(|d| word(s, o + d)), [r.dir[0], r.dir[1], r.dir[2], r.len].map(f32::to_bits), "{name} cloth {k} row {i}");
            }
            for (i, r) in c.rest.iter().enumerate() {
                assert_eq!(word(s, 0x240 + 4 * i), r.to_bits(), "{name} cloth {k} rest {i}");
            }
        }
        let st = &stages[format!("stage{:02}", fx["stage"].as_u64().unwrap())];
        let data = std::fs::read(root.join("stage_data").join(st["file"].as_str().unwrap())).unwrap();
        let g = doa2::ground::Ground::new(&st["ground"][fx["tier"].as_u64().unwrap() as usize], &data).unwrap();
        let side = Side { chr: fx["chr"].as_u64().unwrap() as u8, b2: fx["b2"].as_u64().unwrap() as u8, ..Default::default() };
        let which: Vec<usize> = serde_json::from_value(fx["bones"].clone()).unwrap();
        let hashes = fx["hashes"].as_str().unwrap();
        let mut drawn = 0;
        for (n, f) in fx["frames"].as_array().unwrap().iter().enumerate() {
            let want = &hashes[8 * n..8 * n + 8];
            let f = hex(f.as_str().unwrap());
            if f.is_empty() {
                continue;
            }
            let mut bones = [Mat::IDENTITY; 23];
            for (k, &b) in which.iter().enumerate() {
                bones[b] = mat(&f[2 + 48 * k..]);
            }
            let held = fx["held"].as_bool().unwrap().then(|| mat(&f[2 + 48 * which.len()..])).filter(|_| f[1] != 0);
            let inv: Vec<Mat> = bones.iter().take(15).map(Mat::rigid_inverse).collect();
            cloths.frame(f[0] & 2 != 0, &Body { bones: &bones, inv: &inv, held }, &g, &side);
            assert_eq!(hash(&cloths), want, "{name}: frame {n}");
            drawn += 1;
        }
        eprintln!("{name}: {drawn} frames");
        assert!(drawn >= 300, "{name}: {drawn} frames");
    }
}
