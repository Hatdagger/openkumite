//! The script interpreter against the game's own (`ee` running SLUS_200.71, doa2core re/utrace.py at 0x28FD38 /
//! 0x28E218 + 0x28FCB8 + 0x293620, every call): VERSUS Kasumi vs Ayane, both pads random (re/randpad.py seeds 21 / 22,
//! idle 0.2 / 0.4); per call the RAM it read and what it changed. Needs the pack's gameplay (OK_DOA2_ASSETS).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::chooser::{Common, Fighter};
use kumite_game::dead_or_alive::doa2::commands::Fight;
use kumite_game::dead_or_alive::doa2::motion;
use kumite_game::dead_or_alive::doa2::script;
use kumite_game::dead_or_alive::doa2::skeleton;
use serde_json::Value;

use crate::fields;

#[test]
fn the_interpreter_does_what_the_game_does() {
    let (run, changed) = lockstep(include_str!("script_vs_kasumi_ayane.json"), script::run);
    assert!(run > 100 && changed > 100, "{run} calls checked, {changed} changed");
}

/// The wait step 0x2933C0 (re/utrace.py at 0x2933C0 / 0x2931B0; seeds as above).
#[test]
fn the_wait_step_does_what_the_game_does() {
    let (run, changed) = lockstep(include_str!("step_vs_kasumi_ayane.json"), script::step);
    assert!(run > 100 && changed > 100, "{run} calls checked, {changed} changed");
}

/// The script start 0x28E168 (re/utrace.py at 0x28E168 / 0x29ACE8; seeds as above).
#[test]
fn the_script_start_does_what_the_game_does() {
    let (run, changed) = lockstep(include_str!("start_vs_kasumi_ayane.json"), script::start);
    assert!(run > 100 && changed > 100, "{run} calls checked, {changed} changed");
}

/// The motion set 0x28D820 (re/utrace.py at 0x28D820 / 0x29AAC0; seeds as above; 2 calls kept per (state, state
/// before); seeds 31 / 41 / 51 equal too, 934 calls in all).
#[test]
fn the_motion_set_does_what_the_game_does() {
    let (run, changed) = lockstep(include_str!("set_vs_kasumi_ayane.json"), motion::set);
    assert!(run > 70 && changed > 70, "{run} calls checked, {changed} changed");
}

/// The motion steps 0x2930B8 with its pose blend 0x2931E8 (re/utrace.py at 0x2930B8 / 0x29ADDC; seeds as above, the
/// first 34 calls before step 2700, with the pose RAM; all 86 equal, and seeds 31 / 41 / 51).
#[test]
fn the_motion_steps_do_what_the_game_does() {
    let (run, changed) = lockstep(include_str!("steps_vs_kasumi_ayane.json"), motion::steps);
    assert!(run > 30 && changed > 30, "{run} calls checked, {changed} changed");
}

/// The motion task 0x29AA40 (re/utrace.py at 0x29AA40 / 0x29A624 + 0x29A62C + 0x29B23C; seeds as above; re/chain.py
/// calls 3260..3324 (pose blends), 250..322 (op 0x4D's target pose) and 1480..1492 (the head's look kept); the whole runs of seeds 21, 31, 41 equal: 13498
/// calls; DOA2_TRACE=<utrace file> checks another): the clock, the script, the motion's start and frames, the curves,
/// the pose cache, blends and turns, the root's steps, the fixed stances, op 0x4D's target pose, the head's look kept.
/// Calls that reach the unported between-frame poses (0x297D90) are skipped.
#[test]
fn the_motion_task_does_what_the_game_does() {
    let skip = ["297d90"];
    if let Ok(f) = std::env::var("DOA2_TRACE") {
        let (run, _) = lockstep_skipping(&std::fs::read_to_string(f).unwrap(), motion::frame, &skip);
        eprintln!("{run} calls checked");
        return;
    }
    for t in [include_str!("frame_vs_kasumi_ayane.json"), include_str!("frame_target_vs_kasumi_ayane.json")] {
        let (run, changed) = lockstep_skipping(t, motion::frame, &skip);
        assert!(run > 50 && changed > 50, "{run} calls checked, {changed} changed");
    }
}

/// The skeleton task 0x2995E8 (re/utrace.py at 0x2995E8 / 0x29A6D8 + 0x29A6E0 + 0x29B270; seeds as above; re/chain.py
/// calls 600, 2606 (into [64E4E1] 3), 3210 (into 4), 3876 (out of it); the whole runs of seeds 21 and 31 equal: 10000
/// calls; DOA2_TRACE=<utrace file> checks another): the position jump, the
/// body's matrix, the limbs' ends on the ground, the pelvis and chest, the limbs' roots and IK bones, hit shape 15.
/// The head 0x295A90 too.
#[test]
fn the_skeleton_task_does_what_the_game_does() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let index: Value = serde_json::from_slice(&std::fs::read(root.join("stage_data/index.json")).unwrap()).unwrap();
    let ground = |r: &fields::Ram| {
        let st = &index[format!("stage{:02}", r.u8(0x64E2E0 + u32::from(r.u8(0x64E34E))))];
        let data = std::fs::read(root.join("stage_data").join(st["file"].as_str().unwrap())).unwrap();
        doa2::ground::Ground::new(&st["ground"][usize::from(r.u8(0x64E313))], &data).unwrap()
    };
    let step = |f: &mut Fight, d: [&Fighter; 2], c: &Common, r: &fields::Ram, p: usize| skeleton::frame(f, d, c, &ground(r), p);
    if let Ok(f) = std::env::var("DOA2_TRACE") {
        let (run, _) = lockstep_with(&std::fs::read_to_string(f).unwrap(), &step, &[]);
        eprintln!("{run} calls checked");
        return;
    }
    let (run, changed) = lockstep_with(include_str!("skeleton_vs_kasumi_ayane.json"), &step, &[]);
    assert!(run > 25 && changed > 25, "{run} calls checked, {changed} changed");
}

/// Runs `step` on each unit of trace `t`; (units run, units that changed something).
fn lockstep(t: &str, step: fn(&mut Fight, [&Fighter; 2], &Common, usize)) -> (usize, usize) {
    lockstep_skipping(t, step, &[])
}

/// As lockstep, the units that reached any of the functions `skip` left out.
fn lockstep_skipping(t: &str, step: fn(&mut Fight, [&Fighter; 2], &Common, usize), skip: &[&str]) -> (usize, usize) {
    lockstep_with(t, &|f: &mut Fight, d: [&Fighter; 2], c: &Common, _: &fields::Ram, p: usize| step(f, d, c, p), skip)
}

/// As lockstep_skipping, `step` given the unit's RAM too.
type Step<'a> = dyn Fn(&mut Fight, [&Fighter; 2], &Common, &fields::Ram, usize) + 'a;
fn lockstep_with(t: &str, step: &Step, skip: &[&str]) -> (usize, usize) {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return (usize::MAX, usize::MAX) };
    let root = std::path::PathBuf::from(root);
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("gameplay/{name}.json"))).unwrap()).unwrap();
    let index: Value = serde_json::from_slice(&std::fs::read(root.join("motion/index.json")).unwrap()).unwrap();
    let mot = |name: &str| doa2::mot::Mot(std::fs::read(root.join("motion").join(index[name].as_str().unwrap())).unwrap());
    let mut d = [Fighter::from_json(&json("kasumi")).unwrap(), Fighter::from_json(&json("ayane")).unwrap()];
    (d[0].mot, d[1].mot) = (mot("kasumi"), mot("ayane"));
    let mut common = Common::from_json(&json("common")).unwrap();
    common.mot = mot("common");
    let t: Value = serde_json::from_str(t).unwrap();
    let mut ram = fields::Ram(Default::default());
    let (mut run, mut changed, mut before) = (0, 0, None);
    for u in t["units"].as_array().unwrap() {
        // (re/chain.py's fixtures code each input against the unit before's input with its output applied)
        if let Some(out) = before.filter(|_| t["chained"] == true) {
            ram.put(out);
        }
        before = Some(&u["out"]);
        ram.put(&u["in"]);
        if u["callees"].as_array().is_some_and(|c| c.iter().any(|c| skip.contains(&c.as_str().unwrap_or("")))) {
            continue;
        }
        let code = d.each_ref().map(|d| d.look_code.len() as u32);
        let mut f = fields::all(&ram, code);
        let mut out = fields::Ram(ram.0.clone());
        out.put(&u["out"]);
        let want = fields::all(&out, code);
        changed += usize::from(f != want);
        step(&mut f, [&d[0], &d[1]], &common, &ram, u["a0"].as_u64().unwrap() as usize);
        // these units do not trace the camera's RAM (its shakes asked by ops 0x13 / 0x35), the voice requests (0x667DE8;
        // ops 0x14 / 0x42 / 0x5E, the script start), the hands' requests (0x667E10; ops 0x2E / 0x4C, the motion clear)
        // nor the effects (0x487EC0; op 0x49): tests/frame.rs checks them
        (f.cam.x3eb, f.effects, f.hand_asks) = (want.cam.x3eb, want.effects, want.hand_asks);
        for (s, w) in f.sides.iter_mut().zip(want.sides) {
            s.voice = w.voice;
        }
        if let Some(file) = std::env::var_os("DOA2_STILL") {
            // our bones after each step, one JSON line ({"step", "p", "bones": 23 row-major 4x4}), for app --ee stills
            let p = u["a0"].as_u64().unwrap() as usize;
            let bones: Vec<Vec<f32>> = f.sides[p].sk.bones.iter().map(|m| m.0.concat()).collect();
            let line = serde_json::json!({"step": u["step"], "p": p, "bones": bones}).to_string() + "\n";
            std::io::Write::write_all(&mut std::fs::OpenOptions::new().create(true).append(true).open(file).unwrap(), line.as_bytes()).unwrap();
        }
        if f != want {
            if let Some(dir) = std::env::var_os("DOA2_DUMP") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::write(dir.join("ours.txt"), format!("{f:#?}")).unwrap();
                std::fs::write(dir.join("game.txt"), format!("{want:#?}")).unwrap();
            }
            let (a, b) = (format!("{f:?}"), format!("{want:?}"));
            let diff: Vec<String> = a.split(", ").zip(b.split(", ")).filter(|(x, y)| x != y).map(|(x, y)| format!("{x} (game: {y})")).collect();
            panic!("step {} player {}: {}", u["step"], u["a0"], diff.join("; "));
        }
        run += 1;
    }
    eprintln!("{run} calls checked ({changed} changed something)");
    (run, changed)
}

/// Every script of every fighter (and the common ones) steps to its -1 with the ops' lengths (after its header: 0x6666,
/// then 0x1E / 0x7777 + 3 words, which the move start reads); one of Zack's runs off its end.
#[test]
fn every_script_ends() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let (mut scripts, mut open) = (0, Vec::new());
    for e in std::fs::read_dir(std::path::PathBuf::from(root).join("gameplay")).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for (id, s) in v["scripts"].as_array().unwrap().iter().enumerate().filter(|(_, s)| !s.is_null()) {
            let w: Vec<i16> = s.as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i16).collect();
            let mut k = usize::from(w.first() == Some(&0x6666));
            if w.get(k).is_some_and(|&op| op == 0x1E || op == 0x7777) {
                k += 4;
            }
            while let Some(&op) = w.get(k).filter(|&&op| op != -1) {
                k += usize::from(script::len(op as u16).unwrap_or_else(|| panic!("{path:?} script {id}: op {op:#x}")));
            }
            scripts += 1;
            if k >= w.len() {
                open.push(format!("{path:?} {id}"));
            }
        }
    }
    assert!(scripts > 10000 && open.len() <= 1, "{scripts} scripts; without an end: {open:?}");
}
