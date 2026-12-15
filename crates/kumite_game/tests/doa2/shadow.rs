//! The fighters' shadows against the game's (`ee` running SLUS_200.71 from ee/vs.bin, stage 9, and p3/v0.bin, stage 0
//! (its ground-following places), 30 steps each): 0x23EA28's way and darkness and 0x23E3F8's places, bit for bit.
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::commands::Fight;
use kumite_game::dead_or_alive::doa2::light::Record;
use kumite_game::dead_or_alive::doa2::vmath::Mat;
use serde_json::Value;

/// shadow_vs.json: per run its steps: [652D94] before and after, [64E2E0..64E2E3] [64E313] [64E452] [64E4DF], light
/// 1's record +0x30 (pitch, yaw), the way 0x668E30, [64F539], both sides' bones 0..14 (0x48C4E0 + 0x5C0 p), their
/// +0x53 and 0x668E40 at each 0x2A2410 of 0x23E3F8 (bytes as little-endian hex).
#[test]
fn our_shadows_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::Path::new(&root);
    let fx: Value = serde_json::from_slice(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doa2/shadow_vs.json")).unwrap()).unwrap();
    let stages: Value = serde_json::from_slice(&std::fs::read(root.join("stage_data/index.json")).unwrap()).unwrap();
    let hex = |v: &Value| -> Vec<u8> {
        let s = v.as_str().unwrap();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    };
    let f32s = |b: &[u8]| -> Vec<f32> { b.chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect() };
    let mat = |v: &[f32]| Mat(std::array::from_fn(|r| std::array::from_fn(|c| v[4 * r + c])));
    let mut places = 0;
    for (run, steps) in fx.as_object().unwrap() {
        for s in steps.as_array().unwrap() {
            let fight = hex(&s["fight"]);
            let mut f = Fight::default();
            (f.e2e0, f.e2e2, f.e313, f.e452, f.e4df) = (fight[0], fight[2], fight[4], fight[5], fight[6]);
            let st = &stages[format!("stage{:02}", f.e2e0)];
            let data = std::fs::read(root.join("stage_data").join(st["file"].as_str().unwrap())).unwrap();
            let g = doa2::ground::Ground::new(&st["ground"][usize::from(f.e313)], &data).unwrap();
            let rec = hex(&s["rec"]);
            let rec = Record { pitch: u32::from_le_bytes(rec[..4].try_into().unwrap()), yaw: u32::from_le_bytes(rec[4..].try_into().unwrap()), ..Default::default() };
            let mut level = u16::from_le_bytes(hex(&s["before"])[..].try_into().unwrap());
            let Some((way, d)) = doa2::shadow::light(&f, &rec, &mut level) else { panic!("{run} {}: no shadow", s["step"]) };
            assert_eq!(level, u16::from_le_bytes(hex(&s["after"])[..].try_into().unwrap()), "{run} {}", s["step"]);
            assert_eq!(d, hex(&s["d"])[0], "{run} {}", s["step"]);
            assert_eq!(way[..3].iter().map(|x| x.to_bits()).collect::<Vec<_>>(), f32s(&hex(&s["way"])).iter().map(|x| x.to_bits()).collect::<Vec<_>>(), "{run} {}", s["step"]);
            let on = hex(&s["on"]);
            let want: Vec<Mat> = s["m"].as_array().unwrap().iter().map(|m| mat(&f32s(&hex(m)))).collect();
            let mut ours = Vec::new();
            for p in (0..2).filter(|&p| on[p] != 0) {
                let bones: Vec<Mat> = f32s(&hex(&s["bones"][p])).chunks(16).map(mat).collect();
                ours.extend(doa2::shadow::places(&bones, way, &g, f.e2e0).unwrap_or_default().into_iter().map(|(_, m)| m));
            }
            assert_eq!(ours.len(), want.len(), "{run} {}", s["step"]);
            for (k, (a, b)) in ours.iter().zip(&want).enumerate() {
                let bits = |m: &Mat| m.0.map(|r| r.map(f32::to_bits));
                assert_eq!(bits(a), bits(b), "{run} {} place {k}: {a:?} vs {b:?}", s["step"]);
            }
            places += want.len();
        }
    }
    assert!(places > 1000);
}
