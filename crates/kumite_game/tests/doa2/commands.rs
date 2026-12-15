//! The command matcher against the game's own (`ee` running SLUS_200.71, doa2core re/mtrace.py): VERSUS Kasumi vs
//! Ayane, both pads random (re/randpad.py seeds 1-8, four runs); per matcher call what it read (ring, both sides) and what it left
//! (action, queues). Needs the pack's gameplay (OK_DOA2_ASSETS = the pack's game root).
#![allow(clippy::unwrap_used)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2::commands::{self, Fight, Input, Ring, Side};
use serde_json::Value;

#[test]
fn the_matcher_picks_what_the_game_picks() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root).join("gameplay");
    let load = |name: &str| commands::lists(&serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("{name}.json"))).unwrap()).unwrap()["commands"]).unwrap();
    let lists: std::collections::BTreeMap<&str, _> = ["kasumi", "ayane", "common"].into_iter().map(|n| (n, load(n))).collect();
    let t: Value = serde_json::from_str(include_str!("commands_vs_kasumi_ayane.json")).unwrap();
    let n = |v: &Value| v.as_i64().unwrap();
    let calls = t["calls"].as_array().unwrap();
    for c in calls {
        let r: Vec<u16> = c["ring"].as_array().unwrap().iter().map(|v| n(v) as u16).collect();
        let mut ring = Ring { newest: n(&c["newest"]) as u8, ..Ring::default() };
        for (e, v) in ring.at.iter_mut().zip(r.chunks(4)) {
            *e = Input { frames: v[0], held: v[1], new: v[2], mash: v[3] };
        }
        let side = |s: &Value| {
            let v: Vec<i64> = s.as_array().unwrap().iter().map(n).collect();
            Side {
                facing: v[0] as u8,
                action: v[1] as u16,
                next: v[2] as u16,
                state: v[3] as u8,
                b32: v[4] as u8,
                b34: v[5] as u8,
                b3b: v[6] as u8,
                b4a: v[7] as u8,
                health: v[8] as u16,
                chr: v[9] as u8,
                b2: v[10] as u8,
                e248: v[11] as u8,
                g48: v[12] as u16,
                g50: v[13] as u16,
                g78: v[14] as u16,
                g80: v[15] as u16,
                g90: v[16] as i16,
                g98: v[17] as i16,
                ga0: v[18] as u8,
                gd48: v[19] as u16,
                gd78: v[20] as u8,
                gbd0: v[21] as u32,
                gbe0: v[22] as u32,
                queue: [v[23] as u16, v[24] as u16, v[25] as u16, v[26] as u16],
                count: v[27] as i8,
                ..Side::default()
            }
        };
        let s = c["sides"].as_array().unwrap();
        let mut fight = Fight { sides: [side(&s[0]), side(&s[1])], c84: n(&c["c84"]) as u8, mode: n(&c["mode"]) as u8, ..Fight::default() };
        let (who, set) = (c["list"][0].as_str().unwrap(), n(&c["list"][1]) as usize);
        let mut action = n(&c["in"]) as u16;
        commands::run(&lists[who][set], &ring, &mut fight, n(&c["side"]) as usize, n(&c["from"]) as u8, &mut action);
        let at = format!("step {} side {} {who} set {set}", c["step"], c["side"]);
        assert_eq!(action, n(&c["out"]) as u16, "{at}: action");
        for p in 0..2 {
            let q: Vec<u16> = c["queues"][p].as_array().unwrap().iter().map(|v| n(v) as u16).collect();
            assert_eq!(fight.sides[p].queue.to_vec(), q, "{at}: queue {p}");
            assert_eq!(i64::from(fight.sides[p].count), n(&c["counts"][p]), "{at}: count {p}");
        }
    }
    assert!(calls.len() > 100);
}

#[test]
fn the_ring_is_built_as_the_game_builds_it() {
    // ee, VERSUS from ee/vs.bin, P1 random (re/ringtrace.py, randpad seed 11): per frame held, pressed, held a frame
    // before, mash, then the newest index and entry after the frame; the whole ring before the first and after the last
    let t: Value = serde_json::from_str(include_str!("ring_vs.json")).unwrap();
    let ring = |v: &Value| {
        let r: Vec<u16> = v["ring"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u16).collect();
        let mut g = Ring { newest: v["newest"].as_u64().unwrap() as u8, ..Ring::default() };
        for (e, v) in g.at.iter_mut().zip(r.chunks(4)) {
            *e = Input { frames: v[0], held: v[1], new: v[2], mash: v[3] };
        }
        g
    };
    let mut g = ring(&t["start"]);
    for (i, f) in t["frames"].as_array().unwrap().iter().enumerate() {
        let f: Vec<u16> = f.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u16).collect();
        g.push(f[0], f[1], f[2], f[3]);
        assert_eq!(u16::from(g.newest), f[4], "frame {i}: newest");
        assert_eq!(g.at[usize::from(g.newest)], Input { frames: f[5], held: f[6], new: f[7], mash: f[8] }, "frame {i}");
    }
    assert_eq!(g, ring(&t["end"]));
}
