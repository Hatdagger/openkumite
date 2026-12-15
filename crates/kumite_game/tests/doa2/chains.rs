//! The costumes' chains against the game's (`ee` running SLUS_200.71, doa2core re/chaintrace.py on the frame
//! fixture's trace f21: VERSUS Kasumi (kas07) vs Ayane (aya00), random pads): our fight from frame_vs.json's RAM and
//! f21's pads gives the bones; our chains, from the nodes the game had at the first physics driver call (0x22B538),
//! must hash as the game's after each frame's call. Needs the pack (OK_DOA2_ASSETS) with the costumes' chains.
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::chains::Chains;
use kumite_game::dead_or_alive::doa2::chooser::{Common, Fighter};
use kumite_game::dead_or_alive::doa2::input::Pad;
use kumite_game::dead_or_alive::doa2::vmath::Mat;
use serde_json::Value;

use crate::fields;

/// The fighters, tables and ground of the fight in `ram` (as tests/frame.rs) and the look code sizes.
fn setup(root: &std::path::Path, ram: &fields::Ram) -> ([Fighter; 2], Common, Vec<doa2::ground::Ground>, [u32; 2]) {
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("gameplay/{name}.json"))).unwrap()).unwrap();
    let index: Value = serde_json::from_slice(&std::fs::read(root.join("motion/index.json")).unwrap()).unwrap();
    let mot = |name: &str| doa2::mot::Mot(std::fs::read(root.join("motion").join(index[name].as_str().unwrap())).unwrap());
    let mut d = [Fighter::from_json(&json("kasumi")).unwrap(), Fighter::from_json(&json("ayane")).unwrap()];
    (d[0].mot, d[1].mot) = (mot("kasumi"), mot("ayane"));
    let mut c = Common::from_json(&json("common")).unwrap();
    c.mot = mot("common");
    c.camera.bytes = std::fs::read(root.join("gameplay/camera.bin")).unwrap();
    let stages: Value = serde_json::from_slice(&std::fs::read(root.join("stage_data/index.json")).unwrap()).unwrap();
    let st = &stages[format!("stage{:02}", ram.u8(0x64E2E0 + u32::from(ram.u8(0x64E34E))))];
    let data = std::fs::read(root.join("stage_data").join(st["file"].as_str().unwrap())).unwrap();
    // all its tiers: kumite_game::dead_or_alive::doa2::frame takes the one [64E313] picks
    let g: Vec<_> = st["ground"].as_array().unwrap().iter().map(|g| doa2::ground::Ground::new(g, &data).unwrap()).collect();
    let code = d.each_ref().map(|d| d.look_code.len() as u32);
    (d, c, g, code)
}

/// FNV-1a of the nodes' x, y, z words, its low 32 bits (as re/chaintrace.py).
fn hash(c: &Chains) -> String {
    let words = c.nodes.iter().flatten().flat_map(|n| [n.pos, n.seg, n.vel, n.last].into_iter().flat_map(|v| [v[0], v[1], v[2]]));
    let h = words.flat_map(f32::to_le_bytes).fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("{:08x}", h as u32)
}

/// The traces f21 (599 frames of random pads) and m2 (a match won 2-0) of tests/frame.rs.
// shortcut: the wind 0x30C800 is not ported (stage 9's sway ring 0x5E18D0 blows inside four boxes at the ring's edges
// 0x5E57D8, test 0x3176E8; first at m2 frame 573, Kasumi at z 8.49), so m2 is compared to frame 572; upgrade: port it
// and compare all 4999 frames (its replays reset the chains, the loser's are not moved in the win poses)
#[test]
fn our_chains_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let mut fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    fx["m2"] = fields::m2();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let costumes = ["kas07", "aya00"].map(|c| {
        let at = root.join(format!("models/char/{c}.chains.json"));
        Chains::from_json(&serde_json::from_slice(&std::fs::read(&at).unwrap_or_else(|e| panic!("{}: {e} (a pack from ok_doa2_converter with the chains)", at.display()))).unwrap())
    });
    for (name, want, n) in [("f21", include_str!("chains_vs_f21.json"), 599), ("m2", include_str!("chains_vs_m2.json"), 572)] {
        let want: Value = serde_json::from_str(want).unwrap();
        let mut f = fields::all(&ram, s.3);
        let mut chains = costumes.clone();
        for (c, hex) in chains.iter_mut().zip(want["nodes"].as_array().unwrap()) {
            let hex = hex.as_str().unwrap();
            let b: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap()).collect();
            assert!(c.put(&b), "{name}: the fixture's nodes");
        }
        let hashes = want["hashes"].as_array().unwrap().iter().map(|h| h.as_str().unwrap()).collect::<Vec<_>>();
        let resets: Vec<(u64, u64)> = serde_json::from_value(want["resets"].clone()).unwrap();
        let pads = fx[name]["pads"].as_array().unwrap();
        assert_eq!(hashes[0].len(), 8 * (pads.len() + 1), "{name}: the fixtures' frames");
        for (k, p) in pads.iter().enumerate().take(n) {
            let p: [u16; 4] = serde_json::from_value(p.clone()).unwrap();
            let pads = [0, 1].map(|i| Pad::from_pad(p[2 * i], p[2 * i + 1]));
            doa2::frame(&mut f, [&s.0[0], &s.0[1]], &s.1, &s.2, pads, None);
            for (side, c) in chains.iter_mut().enumerate() {
                let h = &hashes[side][8 * k..8 * k + 8];
                if h == "--------" {
                    continue;
                }
                let bones = f.sides[side].sk.bones;
                let inv: Vec<Mat> = bones.iter().take(15).map(Mat::rigid_inverse).collect();
                if resets.contains(&(k as u64, side as u64)) {
                    c.reset(&bones, &inv, &s.2[usize::from(f.e313)]);
                } else {
                    c.step(&bones, &inv, &s.2[usize::from(f.e313)]);
                }
                assert_eq!(hash(c), h, "{name} frame {} player {side}", k + 1);
            }
        }
    }
}
