//! The CPU player against the game's own (`ee` running SLUS_200.71, doa2core re/utrace.py on 0x2040C8, its return
//! 0x2024E0): VERSUS Kasumi vs Ayane from ee/vs.bin with player 2 made a CPU (+0 = 0), player 1 random (randpad 21).
//! Per call the RAM it read and what it left; our step from the RAM read must leave the game's CPU record, chosen
//! action and the side's +0x30 / +0x41. The trace (DOA2_CPU_TRACE, doa2core scratch/s24/u21.json) is game RAM, kept
//! out of the repository; needs the pack (OK_DOA2_ASSETS).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::chooser::{Common, Fighter};
use serde_json::Value;

use crate::fields;

/// The callees ported: calls that reach others are skipped.
const PORTED: &[&str] = &[
    "202f50", "202f60", "202f70", "209920", "2b45f0", "20b1a8", "20b5a8", "20b5f0", "20b658", "20b960", "20b9b0", "20ba20", "20c530", "2bef20", "371c70", "398a70", "203260", "20a198", "20a510",
    "20a708", "20a9e0", "203158", "28cfd0", "28d068", "305e90", "306090", "306258", "371b38", "28d210", "3063a0", "3a3dd8", "3a3510", "3a3cc0", "3a4c78", "3a4050", "3a33e0", "3a41e8", "205468",
    "206590", "204098", "209960", "209fd0", "2069d0", "20a920", "206a30", "203020", "208cb8", "205178", "206498", "2065c8", "205818", "209d20", "20b728", "20b790", "205620", "20b7d0", "20bc48",
    "20bdf8", "2bda40", "2aeb90", "2c0438", "203070", "208cf0", "202bf8", "2aeb90", "2032e8", "208e58", "20cdf8", "209558", "2032a8", "209688", "203408", "208ed0", "208fc8", "209278", "209838",
    "2033a0", "2067e0", "206608", "206798", "206988", "202ed8", "205d58", "20b510", "20b230", "20b3f0", "20af38", "205318", "2060f8", "305668", "2062a8", "20b8d8", "20c770", "3a3380", "3a35b0",
    "3a3848", "3a38b0",
];

#[test]
fn the_cpu_does_what_the_game_does() {
    let (Some(root), Some(trace)) = (std::env::var_os("OK_DOA2_ASSETS"), std::env::var_os("DOA2_CPU_TRACE")) else { return };
    let root = std::path::PathBuf::from(root).join("gameplay");
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("{name}.json"))).unwrap()).unwrap();
    let mut d = None;
    let c = Common::from_json(&json("common")).unwrap();
    let t: Value = serde_json::from_slice(&std::fs::read(trace).unwrap()).unwrap();
    let mut ram = fields::Ram(Default::default());
    let mut g = None;
    let (mut run, mut skipped) = (0, 0);
    for u in t["units"].as_array().unwrap() {
        ram.put(&u["in"]);
        if u["callees"].as_array().unwrap().iter().any(|x| !PORTED.contains(&x.as_str().unwrap())) {
            skipped += 1;
            continue;
        }
        let g = g.get_or_insert_with(|| {
            let stages: Value = serde_json::from_slice(&std::fs::read(root.join("../stage_data/index.json")).unwrap()).unwrap();
            let st = &stages[format!("stage{:02}", ram.u8(0x64E2E0 + u32::from(ram.u8(0x64E34E))))];
            let data = std::fs::read(root.join("../stage_data").join(st["file"].as_str().unwrap())).unwrap();
            doa2::ground::Ground::new(&st["ground"][usize::from(ram.u8(0x64E313))], &data).unwrap()
        });
        let d = d.get_or_insert_with(|| [0, 1].map(|p| Fighter::from_json(&json(fields::fighter(ram.u8(0x48C311 + 0x68 * p)))).unwrap()));
        let side = usize::from(ram.u8(0x64DC22));
        let mut f = fields::all(&ram, [0, 0]);
        doa2::cpu::choose(&mut f, [&d[0], &d[1]], &c, g, side);
        let mut out = fields::Ram(ram.0.clone());
        out.put(&u["out"]);
        let want = fields::all(&out, [0, 0]);
        let got = (f.cpu[side], f.action, f.sides, f.rng);
        let exp = (want.cpu[side], want.action, want.sides, want.rng);
        if got != exp {
            let diff: Vec<String> = (0..0xF8).filter(|&i| got.0 .0[i] != exp.0 .0[i]).map(|i| format!("+{i:x}: {:02x} (game {:02x})", got.0 .0[i], exp.0 .0[i])).collect();
            let (a, b) = (format!("{:?}", got.2), format!("{:?}", exp.2));
            let sides: Vec<String> = a.split(", ").zip(b.split(", ")).filter(|(x, y)| x != y).map(|(x, y)| format!("{x} (game: {y})")).collect();
            panic!("step {} callees {}: record {:?}; action {:x} (game {:x}); rng {:x} (game {:x}); sides {}", u["step"], u["callees"], diff, got.1, exp.1, got.3, exp.3, sides.join("; "));
        }
        run += 1;
    }
    eprintln!("{run} calls equal, {skipped} skipped (unported callees)");
    assert!(run > 0);
}
