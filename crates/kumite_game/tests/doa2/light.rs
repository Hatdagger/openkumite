//! The fighters' lights against the game's (`ee` running SLUS_200.71 on scratch/vs10.bin with random pads): per frame
//! the light task 0x2D0218's inputs, 0x2D3308's camera yaw and the light table 0x532EA0 / ambient 0x533020 at the
//! fighters' draw (0x235158): steps 1420..3366 (both intros, the fade, the first round on stage 10) and 3700..4399 (the
//! fall to stage 11, the win pose's light, the next round's intro); stage 11's draw code's light 2 (0x32E2F0, steps
//! 3367, 3667, 3668) is left out.
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::commands::Fight;
use kumite_game::dead_or_alive::doa2::light::{Director, Record, Tables};
use serde_json::Value;

/// light_vs.json: windows of steps, each with 0x2D0218's state at its first ([64E2FC], [64FD48], [64FD34],
/// [64FD38], 0x66CA30, [652EED], [652EEE]) and per step what changed: [step, stage, inputs ([64E4DF], [64E308],
/// [64E4E1], [64E4E4], [64E336], [64E2E2], [64E452], [64EF60], [64E4D6], [64E4E0], [64E4E2], the characters, states and
/// actions), [64E46C], the lights (ambient; per light on, +0x30, +0x70)], bytes as little-endian hex.
#[test]
fn our_lights_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let common: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&root).join("gameplay/common.json")).unwrap()).unwrap();
    let t = Tables::from_json(&common["light"]).unwrap();
    let path = std::env::var("OK_DOA2_LIGHT").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doa2/light_vs.json").into());
    let fx: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let hex = |v: &Value| -> Vec<u8> {
        let s = v.as_str().unwrap();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    };
    let u32_at = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let f32_at = |b: &[u8], o: usize| f32::from_bits(u32_at(b, o));
    let f3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    let mut frames = 0;
    for w in fx.as_array().unwrap() {
        let s = hex(&w["state"]);
        let saved = Record {
            point: f3(&s, 11),
            ambient: f3(&s, 11 + 0x14),
            colour: f3(&s, 11 + 0x24),
            pitch: u32_at(&s, 11 + 0x30),
            yaw: u32_at(&s, 11 + 0x34),
            kind: u16::from_le_bytes([s[11 + 0x38], s[11 + 0x39]]),
        };
        let mut d = Director { e2fc: s[0], timer: u16::from_le_bytes([s[1], s[2]]), state: u32_at(&s, 3), fd38: u32_at(&s, 7), saved, was_e308: s[75], was_e4e1: s[76] };
        let mut f = Fight::default();
        let mut want = Vec::new();
        for step in w["steps"].as_array().unwrap() {
            if let Some(stage) = step[1].as_u64() {
                f.e2e0 = stage as u8;
            }
            if !step[2].is_null() {
                let i = hex(&step[2]);
                [f.e4df, f.e308, f.e4e1, f.e4e4, f.e336, f.e2e2, f.e452, f.ef60, f.e4d6, f.e4e0, f.e4e2] = i[..11].try_into().unwrap();
                for p in 0..2 {
                    f.sides[p].chr = i[11 + p];
                    f.sides[p].state = i[13 + p];
                    f.sides[p].action = u16::from_le_bytes([i[15 + 2 * p], i[16 + 2 * p]]);
                }
            }
            if !step[3].is_null() {
                f.cam.e46c = u32_at(&hex(&step[3]), 0) as i32;
            }
            if !step[4].is_null() {
                want = hex(&step[4]);
            }
            let got = d.frame(&t, &f);
            assert_eq!(got.ambient, f3(&want, 0), "step {} ambient", step[0]);
            for (i, (way, colour)) in got.lights.iter().enumerate() {
                let o = 12 + 25 * i;
                let on = want[o] != 0;
                assert_eq!((*way, *colour), (f3(&want, o + 1), if on { f3(&want, o + 13) } else { [0.0; 3] }), "step {} light {i}", step[0]);
            }
            frames += 1;
        }
    }
    assert!(frames > 1000, "{frames} frames");
}

/// Stage 12's fog against the game's: 0x2A5268's A and B ([64F5A4], [64F5A8], ee at step 1700 of the s22 boot on stage
/// 12), bit for bit.
#[test]
fn our_fog_is_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let common: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&root).join("gameplay/common.json")).unwrap()).unwrap();
    let t = Tables::from_json(&common["light"]).unwrap();
    let (colour, line, ceiling) = t.fog(&Fight { e2e0: 12, ..Default::default() }).unwrap();
    assert_eq!([line[0].to_bits(), line[1].to_bits()], [0x4181_A7BA, 0x43E3_9612]);
    assert_eq!((line[2], ceiling), (125.0, 225.0));
    assert_eq!(colour.map(|c| (c * 255.0).round()), [140.0, 95.0, 45.0]);
    // stage 9's by its clock (0x327F20; ee, stage 9 boot (t3/boot.sh 5 4 with stage 9): step 2180 clock 0x40E yaw 0xB,
    // step 3500 clock 0x756 yaw 0x14; no lamp flash)
    for (x30e8, e46c, a, b) in [(0x40E, 0xB, 0xC366_7CFE, 0x45CC_53E4), (0x756, 0x14, 0xC32E_CB48, 0x4586_4F87)] {
        let f = Fight { e2e0: 9, x30e8, cam: doa2::camera::Camera { e46c, ..Default::default() }, ..Default::default() };
        let (_, line, _) = t.fog(&f).unwrap();
        assert_eq!([line[0].to_bits(), line[1].to_bits()], [a, b], "clock {x30e8:#x}");
    }
}

/// Stage 9's fog while a lamp flashes (0x327F20's [6530F2] branch) against the game's: fog_s9_flash.json, `ee` on the
/// stage 9 boot (t3/boot.sh 5 4, stage poked 9) with [6530F2] poked to 0x46 at steps 2040, 2185 and 2300 (the clock
/// before 0x3BF, in the blend and past 0x437), traced at 0x327F20 / 0x3282A4: [step, [6530E8], [6530F2], [64E46C],
/// [64E480] and [64E490] xyz, 0x2A5268's A and B ([64F5A4], [64F5A8]) and the colour 0x532E90 (little-endian hex)].
#[test]
fn our_stage9_flash_fog_is_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let common: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&root).join("gameplay/common.json")).unwrap()).unwrap();
    let t = Tables::from_json(&common["light"]).unwrap();
    let fx: Value = serde_json::from_slice(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doa2/fog_s9_flash.json")).unwrap()).unwrap();
    let words = |v: &Value| -> Vec<f32> {
        let s = v.as_str().unwrap();
        (0..s.len()).step_by(8).map(|i| f32::from_bits(u32::from_str_radix(&s[i..i + 8], 16).unwrap().swap_bytes())).collect()
    };
    let rows = fx.as_array().unwrap();
    for r in rows {
        let c = words(&r[4]);
        let cam = doa2::camera::Camera { e46c: r[3].as_i64().unwrap() as i32, e480: [c[0], c[1], c[2]], e490: [c[3], c[4], c[5]], ..Default::default() };
        let f = Fight { e2e0: 9, x30e8: r[1].as_i64().unwrap() as i32, lamp_flash: r[2].as_u64().unwrap() as u16, cam, ..Default::default() };
        let (colour, line, _) = t.fog(&f).unwrap();
        let w = words(&r[5]);
        assert_eq!([line[0].to_bits(), line[1].to_bits()], [w[0].to_bits(), w[1].to_bits()], "step {}", r[0]);
        assert_eq!(colour, [w[2] / 255.0, w[3] / 255.0, w[4] / 255.0], "step {}", r[0]);
    }
    assert!(rows.iter().filter(|r| r[2] != 0).count() > 200, "{} rows", rows.len());
}

/// Stage 9's light 0 against the game's (0x32A4F8): light_s9.json, `ee` on the s22 boot on stage 9 at 0x32A678 (its
/// 0x2D3050 done; steps 1..4200, each clock once): [[6530E8], light 0 on ([532EA0]), its way +0x30 and colour +0x70
/// (little-endian hex)].
#[test]
fn our_stage9_light_is_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let common: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&root).join("gameplay/common.json")).unwrap()).unwrap();
    let t = Tables::from_json(&common["light"]).unwrap();
    let fx: Value = serde_json::from_slice(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/doa2/light_s9.json")).unwrap()).unwrap();
    let rows = fx.as_array().unwrap();
    for r in rows {
        let f = Fight { e2e0: 9, x30e8: r[0].as_i64().unwrap() as i32, ..Default::default() };
        let h = r[2].as_str().unwrap();
        let w: Vec<f32> = (0..6).map(|i| f32::from_bits(u32::from_str_radix(&h[8 * i..8 * i + 8], 16).unwrap().swap_bytes())).collect();
        let on = r[1].as_u64().unwrap() != 0;
        let (way, colour) = Director::default().frame(&t, &f).lights[0];
        assert_eq!((way, colour), ([w[0], w[1], w[2]], if on { [w[3], w[4], w[5]] } else { [0.0; 3] }), "clock {}", r[0]);
    }
    assert!(rows.len() > 1500, "{} clocks", rows.len());
}

/// Stage 44's light 0 by its storm's flash (0x361910) against the game's: light_s44.json (doa2draw scratch
/// p8/fix_l44.sh: ee from the fight's start v44.bin, 600 frames, at 0x361B00) per step the flash 0x5F7B34..0x5F7B40
/// (frames, yaw, on, bolt), the flicker [650A08] and the record 0x5C52F0's +0x14..+0x3A it sets; bit for bit.
#[test]
fn our_stage44_flash_light_is_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let common: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&root).join("gameplay/common.json")).unwrap()).unwrap();
    let t = Tables::from_json(&common["light"]).unwrap();
    let fx: Value = serde_json::from_str(include_str!("light_s44.json")).unwrap();
    let hex = |v: &Value| -> Vec<u8> {
        let s = v.as_str().unwrap();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    };
    let u32_at = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let f3 = |b: &[u8], o: usize| [0, 4, 8].map(|i| f32::from_bits(u32_at(b, o + i)));
    let mut lit = 0;
    for step in fx.as_array().unwrap() {
        let (s, fl, r) = (hex(&step[1]), hex(&step[2]), hex(&step[3]));
        let mut f = Fight { e2e0: 44, ..Default::default() };
        f.s38.flash = (i16::from_le_bytes([s[8], s[9]]), u32_at(&s, 0) as i32, u32_at(&s, 4), i16::from_le_bytes([s[10], s[11]]));
        f.s38.flicker = f32::from_bits(u32_at(&fl, 0));
        let got = doa2::light::records(&t, &f)[0];
        let want = Record { kind: u16::from_le_bytes([r[0x24], r[0x25]]), ambient: f3(&r, 0), colour: f3(&r, 0x10), pitch: u32_at(&r, 0x1C), yaw: u32_at(&r, 0x20), point: [0.0; 3] };
        assert_eq!(got, want, "step {}", step[0]);
        lit += usize::from(want.kind != 0);
    }
    assert!(lit > 100, "{lit} lit frames");
}
