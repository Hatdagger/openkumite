//! The input task's frame against the game's own (`ee` running SLUS_200.71, doa2core re/ftrace.py): VERSUS Kasumi vs
//! Ayane, both pads random (re/randpad.py 21 / 22 from step 2150, 1300 frames: the first 110 and all that picked an action kept); per frame what the body 0x2016F0..0x2016E8 read (both sides' player structs, globals and
//! rings, the fight's globals) and what it left. Needs the pack's gameplay (OK_DOA2_ASSETS = the pack's game root).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::chooser::{Common, Fighter};
use kumite_game::dead_or_alive::doa2::commands::{Fight, Side};
use kumite_game::dead_or_alive::doa2::input::{self, Pad};
use serde_json::Value;

use crate::fields;

#[test]
fn the_input_step_does_what_the_game_does() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root).join("gameplay");
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("{name}.json"))).unwrap()).unwrap();
    let d = [Fighter::from_json(&json("kasumi")).unwrap(), Fighter::from_json(&json("ayane")).unwrap()];
    let common = Common::from_json(&json("common")).unwrap();
    let t: Value = serde_json::from_str(include_str!("input_vs_kasumi_ayane.json")).unwrap();
    let names = |k: &str| t["fields"][k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let (pn, gn, fnames) = (names("player"), names("globals"), names("fight"));
    let all: Vec<String> = pn.iter().chain(&gn).cloned().collect();
    let read = |v: &Value| {
        let s: Vec<Side> = (0..2).map(|p| fields::side(&all, v["sides"][p].as_array().unwrap(), fields::ring(&v["rings"][p]))).collect();
        fields::fight(&fnames, v["fight"].as_array().unwrap(), [s[0], s[1]])
    };
    let (mut run, mut skipped, mut chose) = (0, 0, 0);
    for fr in t["frames"].as_array().unwrap() {
        if !fr["callees"].as_array().unwrap().is_empty() {
            skipped += 1;
            continue;
        }
        let (mut f, want): (Fight, Fight) = (read(&fr["in"]), read(&fields::patched(&fr["in"], &fr["out"])));
        // the pads' game buttons (0x201410) and the facing (0x202A28, from the positions; its 0x2BEDC0 leaves [652E78]) as the game had them
        let pads = want.sides.map(|s| Pad { held: s.held, pressed: s.pressed, before: s.before, mash: s.mash });
        for (m, w) in f.sides.iter_mut().zip(want.sides) {
            (m.facing, m.ga0, m.gcb0, m.x2e78) = (w.facing, w.ga0, w.gcb0, w.x2e78);
        }
        input::frame(&mut f, [&d[0], &d[1]], &common, &Default::default(), pads);
        chose += usize::from(want.sides.iter().any(|s| s.g70 != doa2::commands::NONE));
        // (the HUD's records, its combo throw text's [64DDA8] among them: no field of the fixture)
        f.msgs = want.msgs;
        (f.faces, f.hands, f.hand_asks) = (want.faces, want.hands, want.hand_asks);
        if f != want {
            let (a, b) = (format!("{f:?}"), format!("{want:?}"));
            let diff: Vec<String> = a.split(", ").zip(b.split(", ")).filter(|(x, y)| x != y).map(|(x, y)| format!("{x} (game: {y})")).collect();
            panic!("step {}: {}", fr["step"], diff.join("; "));
        }
        run += 1;
    }
    eprintln!("{run} frames checked ({chose} picked an action), {skipped} skipped");
    assert!(run > 100 && chose > 30, "{run} frames checked, {chose} picked, {skipped} skipped");
}
