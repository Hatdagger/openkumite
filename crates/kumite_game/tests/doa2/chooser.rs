//! The set chooser against the game's own (`ee` running SLUS_200.71, doa2core re/ctrace.py): VERSUS Kasumi vs Ayane,
//! both pads random; per chooser call what it read (both sides' player structs and globals, the side's ring, the
//! fight's globals) and what it left. Needs the pack's gameplay (OK_DOA2_ASSETS = the pack's game root).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2::chooser::{self, Common, Fighter};
use kumite_game::dead_or_alive::doa2::commands::{Ring, Side};
use serde_json::Value;

use crate::fields;
use fields::{fight, side};

/// Callees not ported yet (the CPU, tag battles, Helena's and character 24's specials): calls that reach them are
/// skipped.
const UNPORTED: [&str; 5] = ["20e528", "20ed18", "212c88", "212d60", "203c48"];

#[test]
fn the_chooser_does_what_the_game_does() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root).join("gameplay");
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("{name}.json"))).unwrap()).unwrap();
    let d = [Fighter::from_json(&json("kasumi")).unwrap(), Fighter::from_json(&json("ayane")).unwrap()];
    let common = Common::from_json(&json("common")).unwrap();
    let t: Value = serde_json::from_str(include_str!("chooser_vs_kasumi_ayane.json")).unwrap();
    let names = |k: &str| t["fields"][k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let (pn, gn, fnames) = (names("player"), names("globals"), names("fight"));
    let all: Vec<String> = pn.iter().chain(&gn).cloned().collect();
    let (mut run, mut skipped, mut changed) = (0, 0, 0);
    for c in t["calls"].as_array().unwrap() {
        if c["callees"].as_array().unwrap().iter().any(|x| UNPORTED.contains(&x.as_str().unwrap())) {
            skipped += 1;
            continue;
        }
        let at = c["side"].as_u64().unwrap() as usize;
        let ring = fields::ring(&c["ring"]);
        let sides = |v: &Value| {
            let s: Vec<Side> = (0..2).map(|p| side(&all, v[p].as_array().unwrap(), if p == at { ring } else { Ring::default() })).collect();
            [s[0], s[1]]
        };
        let mut f = fight(&fnames, c["fight"].as_array().unwrap(), sides(&c["sides"]));
        let out = fields::patched(c, &c["out"]);
        let want = fight(&fnames, out["fight"].as_array().unwrap(), sides(&out["sides"]));
        changed += usize::from(f != want);
        chooser::choose(&mut f, [&d[0], &d[1]], &common, at);
        if f != want {
            let (a, b) = (format!("{f:?}"), format!("{want:?}"));
            let diff: Vec<String> = a.split(", ").zip(b.split(", ")).filter(|(x, y)| x != y).map(|(x, y)| format!("{x} (game: {y})")).collect();
            panic!("step {} side {at} callees {}: {}", c["step"], c["callees"], diff.join("; "));
        }
        run += 1;
    }
    eprintln!("{run} calls checked ({changed} changed something), {skipped} skipped");
    assert!(run > 100 && changed > 50, "{run} calls checked, {changed} changed, {skipped} skipped");
}
