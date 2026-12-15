//! The action state machines against the game's own (`ee` running SLUS_200.71, doa2core re/utrace.py at 0x2C7BA4 /
//! 0x2C7BAC around 0x2C8BB0): VERSUS Kasumi vs Ayane, both pads random (re/randpad.py seeds 21 / 22); per frame the RAM
//! it read and what it changed. Needs the pack's gameplay (OK_DOA2_ASSETS = the pack's game root).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::chooser::{Common, Fighter};
use kumite_game::dead_or_alive::doa2::{action, commands};
use serde_json::Value;

use crate::fields;

/// Callees whose frames are skipped: not ported yet (RE.md "The action state machines").
const UNPORTED: [&str; 23] = [
    "28d210", "2a00b8", "3a3dd8", "3a4c78", "23f9a0", "2853e8", "2c6400", "2c5c68", "2ceb08", "2bf8a8", "2bbb18", "2c31c0", "29b3e0", "2c2fc8", "2bc250", "2cded8", "2bf360", "2c6b50", "2c9b48",
    "2ca140", "2ca978", "372fc0", "2bfca8",
];

#[test]
fn the_state_machines_do_what_the_game_does() {
    let (run, changed) = lockstep(include_str!("action_vs_kasumi_ayane.json"), &UNPORTED, |f, d, c| {
        // state 0xE's floor (0x2CA978, its units skipped) is the only ground read
        action::frame(f, d, c, &doa2::ground::Ground::default())
    });
    assert!(run > 100 && changed > 60, "{run} frames checked, {changed} changed");
}

/// The move start 0x2CE0F8 (re/utrace.py at 0x2C7BAC / 0x2C7BB4; pads re/randpad.py seeds 23 / 24, idle 0.2 / 0.4).
#[test]
fn the_move_start_does_what_the_game_does() {
    let (run, changed) = lockstep(include_str!("move_start_vs_kasumi_ayane.json"), &["2bfca8", "203b68"], action::move_start);
    assert!(run > 100 && changed > 100, "{run} frames checked, {changed} changed");
}

/// Runs `step` on each unit of trace `t` whose callees are all ported; (units run, units that changed something).
fn lockstep(t: &str, unported: &[&str], step: fn(&mut commands::Fight, [&Fighter; 2], &Common)) -> (usize, usize) {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return (usize::MAX, usize::MAX) };
    let root = std::path::PathBuf::from(root).join("gameplay");
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("{name}.json"))).unwrap()).unwrap();
    let d = [Fighter::from_json(&json("kasumi")).unwrap(), Fighter::from_json(&json("ayane")).unwrap()];
    let common = Common::from_json(&json("common")).unwrap();
    let t: Value = serde_json::from_str(t).unwrap();
    let mut ram = fields::Ram(Default::default());
    let (mut run, mut skipped, mut changed) = (0, 0, 0);
    for u in t["units"].as_array().unwrap() {
        ram.put(&u["in"]);
        if u["callees"].as_array().unwrap().iter().any(|x| unported.contains(&x.as_str().unwrap())) {
            skipped += 1;
            continue;
        }
        let mut f = ram.fight();
        let mut out = fields::Ram(ram.0.clone());
        out.put(&u["out"]);
        let want = out.fight();
        changed += usize::from(f != want);
        step(&mut f, [&d[0], &d[1]], &common);
        // (this trace holds no pose RAM: the pose turn 0x28EDA8 is checked by tests/script.rs's motion task)
        for (s, w) in f.sides.iter_mut().zip(&want.sides) {
            s.mp = w.mp;
        }
        if f != want {
            let (a, b) = (format!("{f:?}"), format!("{want:?}"));
            let diff: Vec<String> = a.split(", ").zip(b.split(", ")).filter(|(x, y)| x != y).map(|(x, y)| format!("{x} (game: {y})")).collect();
            panic!("step {}: {}", u["step"], diff.join("; "));
        }
        run += 1;
    }
    eprintln!("{run} frames checked ({changed} changed something), {skipped} skipped");
    (run, changed)
}
