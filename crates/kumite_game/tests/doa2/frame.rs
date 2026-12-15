//! Our own fight frames against the game's (`ee` running SLUS_200.71, doa2core re/frame.py: the RAM at each frame's
//! start 0x2016F0): VERSUS Kasumi vs Ayane, both pads random (re/randpad.py seeds 21 / 22, idle 0.2 / 0.4). The fight is
//! read from the RAM once, at the first frame; then kumite_game::dead_or_alive::doa2::frame carries it, from the pads alone, and each
//! frame's result must equal the game's next frame. Needs the pack (OK_DOA2_ASSETS).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::chooser::{Common, Fighter};
use kumite_game::dead_or_alive::doa2::input::Pad;
use serde_json::Value;

use crate::fields;

/// The fighters, tables and ground of the fight in `ram` (the pack at OK_DOA2_ASSETS) and the look code sizes.
fn setup(root: &std::path::Path, ram: &fields::Ram) -> ([Fighter; 2], Common, Vec<doa2::ground::Ground>, [u32; 2]) {
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("gameplay/{name}.json"))).unwrap()).unwrap();
    let index: Value = serde_json::from_slice(&std::fs::read(root.join("motion/index.json")).unwrap()).unwrap();
    let mot = |name: &str| doa2::mot::Mot(std::fs::read(root.join("motion").join(index[name].as_str().unwrap())).unwrap());
    let who = [0, 1].map(|p| fields::fighter(ram.u8(0x48C311 + 0x68 * p)));
    let mut d = who.map(|w| Fighter::from_json(&json(w)).unwrap());
    // the costumes' chest springs (their face.json's; the packs' costume prefixes by character)
    const PREFIX: [&str; 25] = ["zac", "tin", "jan", "kte", "ryu", "kas", "gen", "hik", "bay", "bas", "mam", "", "lei", "aya", "wba", "", "lor", "tng", "yti", "", "", "", "", "pdg", "sam"];
    for p in 0..2u32 {
        let pre = PREFIX.get(usize::from(ram.u8(0x48C311 + 0x68 * p))).copied().unwrap_or("");
        let id = format!("{pre}{:02}", ram.u8(0x48C312 + 0x68 * p));
        let p = p as usize;
        let face: Option<Value> = std::fs::read(root.join(format!("models/char/{id}.face.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok());
        if let Some(k) = face.as_ref().and_then(|f| f["chest"].as_array()) {
            d[p].chest = std::array::from_fn(|i| k.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32);
        }
    }
    (d[0].mot, d[1].mot) = (mot(who[0]), mot(who[1]));
    let mut c = Common::from_json(&json("common")).unwrap();
    c.mot = mot("common");
    c.camera.bytes = std::fs::read(root.join("gameplay/camera.bin")).unwrap();
    let stages: Value = serde_json::from_slice(&std::fs::read(root.join("stage_data/index.json")).unwrap()).unwrap();
    let st = &stages[format!("stage{:02}", ram.u8(0x64E2E0 + u32::from(ram.u8(0x64E34E))))];
    let data = std::fs::read(root.join("stage_data").join(st["file"].as_str().unwrap())).unwrap();
    // all its tiers: kumite_game::dead_or_alive::doa2::frame takes the one [64E313] picks
    let mut g: Vec<_> = st["ground"].as_array().unwrap().iter().map(|g| doa2::ground::Ground::new(g, &data).unwrap()).collect();
    if ram.u8(0x64E2E0) == 12 && ram.u8(0x64E34E) == 0 {
        let lower = &stages["stage13"];
        let data = std::fs::read(root.join("stage_data").join(lower["file"].as_str().unwrap())).unwrap();
        g.extend(lower["ground"].as_array().unwrap().iter().map(|g| doa2::ground::Ground::new(g, &data).unwrap()));
    }
    let code = d.each_ref().map(|d| d.look_code.len() as u32);
    (d, c, g, code)
}

/// The pads the input task reads from `ram` (0x5A5AE4: held, the frame before's; 0x2C a pad).
fn pads(ram: &fields::Ram) -> [u16; 4] {
    [ram.u16(0x5A5AE4), ram.u16(0x5A5AEA), ram.u16(0x5A5AE4 + 0x2C), ram.u16(0x5A5AEA + 0x2C)]
}

/// FNV-1a of a fight's pretty Debug text (the fixtures' per-frame check).
fn hash(f: &doa2::commands::Fight) -> String {
    // (the HUD's records and the faces, the last field: none of the fixtures'; the_hud_is_the_games /
    // the_faces_are_the_games have them)
    let f = doa2::commands::Fight { msgs: Default::default(), ..f.clone() };
    let text = format!("{f:#?}");
    let text = text.split_once("\n    faces: ").map_or(text.clone(), |(t, _)| format!("{t}\n}}"));
    let h = text.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
    format!("{h:016x}")
}

/// Ours as the RAM shows it: the moves by their scripts' first alias (fields::first_alias).
fn seen(f: &doa2::commands::Fight, r: &fields::Ram) -> doa2::commands::Fight {
    let mut f = f.clone();
    for s in &mut f.sides {
        s.sc.at = fields::first_alias(r, s.sc.at);
    }
    f
}

/// One frame of ours from the pads read.
fn step(f: &mut doa2::commands::Fight, s: &([Fighter; 2], Common, Vec<doa2::ground::Ground>, [u32; 2]), p: [u16; 4]) {
    step_hud(f, s, p, None);
}

fn step_hud(f: &mut doa2::commands::Fight, s: &([Fighter; 2], Common, Vec<doa2::ground::Ground>, [u32; 2]), p: [u16; 4], hud: Option<&mut doa2::hud::Hud>) {
    let pads = [0, 1].map(|i| Pad::from_pad(p[2 * i], p[2 * i + 1]));
    doa2::frame(f, [&s.0[0], &s.0[1]], &s.1, &s.2, pads, hud);
}

/// Per side and face channel the voices' key lists' addresses (the pack's "faces_at": the fighter's in its bin, slot
/// +0x61, and common.json's; 0: none).
fn face_lists(root: &std::path::Path, ram: &fields::Ram) -> [[Vec<(u16, u32)>; 2]; 2] {
    let json = |name: &str| serde_json::from_slice::<Value>(&std::fs::read(root.join(format!("gameplay/{name}.json"))).unwrap()).unwrap();
    let t = &json("common")["faces"]["at"];
    let at = |v: &Value, ch: usize| v[ch].as_u64().unwrap() as u32;
    std::array::from_fn(|p| {
        let base = [0xB4_0000, 0xEA_8000, 0x121_8000, 0x157_8000][usize::from(ram.u8(0x48C371 + 0x68 * p as u32).min(3))];
        let own = json(fields::fighter(ram.u8(0x48C311 + 0x68 * p as u32)));
        let common = t["common"].as_array().unwrap();
        std::array::from_fn(|ch| {
            let mut l: Vec<(u16, u32)> = common.iter().enumerate().map(|(i, v)| (i as u16, at(v, ch))).collect();
            l.extend(own["faces_at"].as_array().unwrap().iter().enumerate().map(|(i, v)| ((common.len() + i) as u16, at(v, ch) + base)));
            for (k, n) in [("x2f00", 0x2F00), ("x3f00", 0x3F00)] {
                l.extend(t[k].as_array().unwrap().iter().enumerate().map(|(i, v)| (n + i as u16, at(v, ch))));
            }
            l.extend(t["x7f00"].as_array().unwrap().iter().enumerate().flat_map(|(i, l)| l.as_array().unwrap().iter().map(move |v| (0x7F00 + i as u16, at(v, ch)))));
            l.retain(|&(_, a)| a != 0 && a != base);
            l
        })
    })
}

/// The face players' voices and next keys (kumite_game::dead_or_alive::doa2::face::Morph.keys) from their next key's pointer (0x667EB8 +
/// 0x154p, 0x6682B8 + 0x138p, +0): the list starting last at or before it; voices sharing a list named by the first.
fn face_keys(lists: &[[Vec<(u16, u32)>; 2]; 2], ram: &fields::Ram) -> [[Option<(u16, u16)>; 2]; 2] {
    std::array::from_fn(|p| {
        std::array::from_fn(|ch| {
            let ptr = ram.u32([0x667EB8 + 0x154 * p as u32, 0x6682B8 + 0x138 * p as u32][ch]);
            let &(v, a) = lists[p][ch].iter().filter(|&&(_, a)| a <= ptr).max_by_key(|&&(v, a)| (a, std::cmp::Reverse(v)))?;
            (ptr != 0).then_some((v, ((ptr - a) / 8) as u16))
        })
    })
}

/// Our face players' voices named as face_keys does (the first voice of the same list).
fn face_canon(lists: &[[Vec<(u16, u32)>; 2]; 2], f: &mut doa2::commands::Fight) {
    for (p, m) in f.faces.iter_mut().enumerate() {
        for (ch, m) in m.iter_mut().enumerate() {
            let l = &lists[p][ch];
            if let Some((v, k)) = m.keys {
                let a = l.iter().find(|e| e.0 == v).map(|e| e.1);
                m.keys = Some((l.iter().filter(|e| Some(e.1) == a).map(|e| e.0).min().unwrap_or(v), k));
            }
        }
    }
}

#[test]
fn our_frames_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let Some(trace) = std::env::var_os("DOA2_TRACE") else { return };
    let root = std::path::PathBuf::from(root);
    // DOA2_TRACE: one trace, or several in a row (a re/frame.py run cut by --save-state / --load-state), ':' between
    let paths: Vec<_> = std::env::split_paths(&trace).collect();
    let load = |p: &std::path::Path| -> Value { serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap() };
    let mut t = load(&paths[0]);
    let mut ram = fields::Ram(Default::default());
    ram.put(&t["units"][0]["in"]);
    fields::READS.with(|r| *r.borrow_mut() = Some(Default::default()));
    let s = setup(&root, &ram);
    let mut f = fields::all(&ram, s.3);
    // (the replay's ring too: a trace may replay records from before its start)
    f.replay.ring = fields::replay_ring(&ram);
    let read = fields::READS.with(|r| r.borrow_mut().take()).unwrap_or_default();
    let lists = face_lists(&root, &ram);
    if t["ranges"].as_array().unwrap().iter().any(|r| r.as_str().is_some_and(|r| r.starts_with("667eb8"))) {
        fields::faces(&mut f, &ram, face_keys(&lists, &ram));
    }
    // the HUD task runs each frame (its small texts count down the records); its own state from the phase
    let mut hud = doa2::hud::Hud { was: f.e4e1, ..Default::default() };
    let start = ram.0.clone();
    let mut fixture = (Vec::new(), Vec::new());
    let mut msgs = Vec::new();
    let writing_msgs = std::env::var_os("DOA2_MSGS_OUT").is_some();
    let writing_fixture = std::env::var_os("DOA2_FIXTURE_OUT").is_some();
    let mut k = 0;
    for (i, path) in paths.iter().enumerate() {
        if i != 0 {
            t = load(path);
        }
        let parts_traced = t["ranges"].as_array().unwrap().iter().any(|r| r.as_str().is_some_and(|r| r.starts_with("487f80")));
        let gust_traced = t["ranges"].as_array().unwrap().iter().any(|r| r.as_str().is_some_and(|r| r.starts_with("668fc0")));
        let traced = |a: &str| t["ranges"].as_array().unwrap().iter().any(|r| r.as_str().is_some_and(|r| r.starts_with(a)));
        let (msgs_traced, faces_traced, wings_traced, blast_traced) = (traced("669c08"), traced("667eb8"), traced("448ff0"), traced("688060"));
        let hands_traced = traced("667900") && traced("668660");
        let s5_traced = traced("650874") && traced("65307c");
        let s19_traced = traced("686600");
        let short_sway = t["ranges"].as_array().unwrap().iter().any(|r| r == "5e1890.40");
        assert!(f.e2e0 != 36 || traced("653474") && traced("653448"), "stage 36 needs 653474.8 and 653448.10 (doors and hit counters) to resume a match");
        // a field a trace lacks is not checked (blank in both); fixtures are made only from traces with them all
        let unchecked = |x: &mut doa2::commands::Fight| {
            if !parts_traced {
                x.effects.iter_mut().for_each(|e| e.parts = Default::default());
            }
            if !gust_traced {
                x.x2da8 = 0;
                x.sides.iter_mut().for_each(|s| (s.tg36, s.tg38, s.tg39, s.tg_move, s.tg_e4e1) = Default::default());
            }
            if !msgs_traced {
                x.msgs = Default::default();
            }
            if !faces_traced {
                x.faces = Default::default();
            }
            if !wings_traced {
                x.sides.iter_mut().for_each(|s| s.wing = Default::default());
            }
            if !blast_traced {
                x.s20 = Default::default();
            }
            if !traced("653078") {
                x.spray_pause = 0;
            }
            if !traced("67b7b0") {
                x.turbines = Default::default();
            }
            if !s5_traced {
                x.s5 = Default::default();
            }
            if !s19_traced {
                x.s19 = Default::default();
            }
            if !hands_traced {
                (x.hands, x.hands_fight, x.hands_force, x.chests) = Default::default();
            }
            // (the hands' asks 0x667E10 and the pose and way drawn: their layout is not read yet)
            x.hand_asks = Default::default();
            x.hands.iter_mut().flatten().for_each(|h| h.drawn = Default::default());
            if short_sway {
                // The older boot capture ends just before the history at +0x40.
                x.sway.ring = Default::default();
            }
            // The rig capture stops at 0x5F7B80, just before the UV
            // counters. stage::rig_cloud_scrolling_matches_the_ps2_and_wraps
            // checks those against separate renderer captures.
            if matches!(x.e2e0, 38 | 44) && !traced("5f7b80") {
                x.rig = Default::default();
            }
            // (the water's rings and splashes as drawn: stage_38_water_draws_as_the_game checks them)
            x.water = Default::default();
        };
        assert!(
            !writing_fixture
                || (!short_sway
                    && (f.e2e0 != 5 || traced("67b7b0") && traced("653078"))
                    && parts_traced
                    && gust_traced
                    && msgs_traced
                    && faces_traced
                    && wings_traced
                    && blast_traced
                    && hands_traced
                    && s5_traced),
            "a fixture needs a trace with all the fields (re/frame.py)"
        );
        for (j, u) in t["units"].as_array().unwrap().iter().enumerate().skip(usize::from(i == 0)) {
            k += 1;
            let p = pads(&ram);
            step_hud(&mut f, &s, p, Some(&mut hud));
            if j == 0 {
                // a later file's first unit is whole (its zeros left out)
                ram = fields::Ram(Default::default());
            }
            ram.put(&u["in"]);
            let mut want = fields::all(&ram, s.3);
            want.replay.ring = fields::replay_ring(&ram);
            if faces_traced {
                fields::faces(&mut want, &ram, face_keys(&lists, &ram));
            }
            let mut ours = seen(&f, &ram);
            face_canon(&lists, &mut ours);
            unchecked(&mut ours);
            unchecked(&mut want);
            // DOA2_MSGS_OUT=FILE: per frame the hash of the game's small texts' records (msgs_vs_*.json), every frame kept
            if writing_msgs {
                msgs.push(fnv(&format!("{:?}", want.msgs)));
            } else if ours != want {
                let ring = ours
                    .replay
                    .ring
                    .0
                    .iter()
                    .zip(&want.replay.ring.0)
                    .position(|(a, b)| format!("{a:?}") != format!("{b:?}"))
                    .map(|i| format!("\nring {i}:\n{}", diff(&format!("{:#?}", ours.replay.ring.0[i]), &format!("{:#?}", want.replay.ring.0[i]))));
                panic!("frame {k} (step {}): {}{}", u["step"], diff(&format!("{ours:#?}"), &format!("{want:#?}")), ring.unwrap_or_default());
            }
            if writing_fixture {
                fixture.0.push(p);
                fixture.1.push(hash(&want));
            }
        }
    }
    // DOA2_FIXTURE_OUT: the trace into the fixture of our_frames_are_the_fixtures under its file's stem (the first RAM's
    // nonzero runs that the set up reads, the same for all traces from ee/vs.bin; per frame the pads and the game's
    // fields' hash)
    if let Some(out) = std::env::var_os("DOA2_FIXTURE_OUT") {
        let mut runs = serde_json::Map::new();
        let mut run: Option<(u32, String)> = None;
        for (&a, &b) in start.iter().filter(|e| *e.1 != 0 && read.contains(e.0)) {
            match &mut run {
                Some((at, h)) if *at + (h.len() / 2) as u32 == a => h.push_str(&format!("{b:02x}")),
                _ => {
                    if let Some((at, h)) = run.take() {
                        runs.insert(format!("{at:x}"), h.into());
                    }
                    run = Some((a, format!("{b:02x}")));
                }
            }
        }
        if let Some((at, h)) = run {
            runs.insert(format!("{at:x}"), h.into());
        }
        let mut v: Value = std::fs::read(&out).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| serde_json::json!({}));
        let name = paths[0].file_stem().unwrap().to_string_lossy().into_owned();
        v["ram"] = runs.into();
        v[name] = serde_json::json!({"pads": fixture.0, "hashes": fixture.1});
        std::fs::write(out, serde_json::to_string(&v).unwrap()).unwrap();
    }
    if let Some(out) = std::env::var_os("DOA2_MSGS_OUT") {
        std::fs::write(out, serde_json::to_string(&serde_json::json!({ "pads": fixture.0, "hashes": msgs })).unwrap()).unwrap();
    }
    eprintln!("{k} frames equal");
}

fn fnv(text: &str) -> String {
    format!("{:016x}", text.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)))
}

/// The small texts' records (kumite_game::dead_or_alive::doa2::hud::Msgs) as the game has them, from ee/vs.bin: f21 (COMBO THROW, steps
/// 2193..2235; doa2core scratch/s30/f21.json) and h8 (CRITICAL HOLD, steps 2260..2988: P1 triangle every 8 frames from
/// 2151, P2 right+square every 7 from 2170; doa2face scratch tr/h8.json); msgs_vs_*.json: DOA2_MSGS_OUT of
/// our_frames_are_the_games on the re/frame.py trace (its 0x669C08 range): per frame the pads and FNV-1a of the records'
/// Debug text.
#[test]
fn the_small_texts_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    for (name, text) in [("f21", include_str!("msgs_vs_f21.json")), ("h8", include_str!("msgs_vs_h8.json"))] {
        let game: Value = serde_json::from_str(text).unwrap();
        let (pads, game) = (game["pads"].as_array().unwrap(), game["hashes"].as_array().unwrap());
        assert_eq!(pads.len(), game.len(), "{name}: the fixture's frames");
        let mut f = fields::all(&ram, s.3);
        let mut hud = doa2::hud::Hud { was: f.e4e1, ..Default::default() };
        let mut wrong = Vec::new();
        for (k, p) in pads.iter().enumerate() {
            step_hud(&mut f, &s, serde_json::from_value(p.clone()).unwrap(), Some(&mut hud));
            if game[k].as_str() != Some(fnv(&format!("{:?}", f.msgs)).as_str()) {
                wrong.push(k + 1);
            }
        }
        assert!(wrong.is_empty(), "{name}: {} frames not the game's small texts, first {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    }
}

/// The traces f21 / f31 (doa2core scratch/s20/fx: randpad seeds 21 / 22 idle 0.2 / 0.4, 31 / 32 idle 0.1 / 0.1;
/// 600 RAM states, 599 frames each) and g41 (scratch/s20/fx: re/scriptpad.py 41 def / 42 att, guards, holds, a K.O.,
/// its replay, the win and the next round's first frame; no input in steps 3900..4189; 2039 frames), m2 (doa2core
/// scratch/s21: g41's scripts without input in steps 3900..4189 and from 5374, then 43 def / 44 att: a match won 2-0
/// with a blow into a wall, through the match's end to its menu; 4999 frames) and t (g41's input before step 2700, then
/// none: a time over, the win, round 2; 2499 frames) as fixtures: our frames from their first RAM and pads must hash
/// as the game's fields.
#[test]
fn our_frames_are_the_fixtures() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    // the fixture in files under 200 KB each: the RAM, f21, f31; g41; m2 (two); t
    let mut fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    fx["g41"] = serde_json::from_str::<Value>(include_str!("frame_vs_g41.json")).unwrap()["g41"].take();
    fx["m2"] = fields::m2();
    fx["t"] = serde_json::from_str::<Value>(include_str!("frame_vs_t.json")).unwrap()["t"].take();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    for (name, n) in [("f21", 599), ("f31", 599), ("g41", 2039), ("m2", 4999), ("t", 2499)] {
        let mut f = fields::all(&ram, s.3);
        let hashes = fx[name]["hashes"].as_array().unwrap();
        assert_eq!(hashes.len(), n, "{name}: the fixture's frames");
        for (k, (p, h)) in fx[name]["pads"].as_array().unwrap().iter().zip(hashes).enumerate() {
            let p: [u16; 4] = serde_json::from_value(p.clone()).unwrap();
            step(&mut f, &s, p);
            assert_eq!(hash(&seen(&f, &ram)), h.as_str().unwrap(), "{name} frame {}: not the game's (DOA2_TRACE=its trace shows the fields)", k + 1);
            // DOA2_STILL=DIR: every 60th frame our bones and camera as an ee dump line (DIR/NAME.jsonl; app --ee FILE:K)
            if let Some(dir) = std::env::var_os("DOA2_STILL").filter(|_| (k + 1) % 60 == 0) {
                let bones: Vec<Vec<Vec<f32>>> = f.sides.iter().map(|s| s.sk.bones.iter().map(|m| m.0.concat()).collect()).collect();
                let cam = serde_json::json!({"eye": f.cam.e480, "tgt": f.cam.e490, "fov": f.cam.e4a0});
                let line = serde_json::json!({"frame": k + 1, "cam": cam, "bones": bones}).to_string() + "\n";
                let file = std::path::Path::new(&dir).join(format!("{name}.jsonl"));
                std::io::Write::write_all(&mut std::fs::OpenOptions::new().create(true).append(true).open(file).unwrap(), line.as_bytes()).unwrap();
            }
        }
    }
}

/// The CPU's traces as fixtures, each with its own first RAM: c21 (doa2core scratch/s27/c21.json: ee/vs.bin with
/// player 2 the CPU (+0 = 0) at [64E520] 0, player 1 randpad 21; a K.O., its replay; 1500 frames) and f21ko (doa2core
/// scratch/s31: f21 with player 2's health poked to 1 at step 2592, saved at 2593: a K.O. whose replay starts Kasumi's
/// op 0x49 effect again (0x29C768 at step 2900) and shakes by stage 9's clock; 759 frames).
#[test]
fn the_cpus_frames_are_the_fixtures() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    // (f21ko's first RAM in two files under 200 KB: the second's "ram" the rest)
    for (name, text, more) in [("c21", include_str!("frame_cpu_c21.json"), r#"{"ram": {}}"#), ("f21ko", include_str!("frame_f21ko.json"), include_str!("frame_f21ko_b.json"))] {
        let fx: Value = serde_json::from_str(text).unwrap();
        let mut ram = fields::Ram(Default::default());
        ram.put(&fx["ram"]);
        ram.put(&serde_json::from_str::<Value>(more).unwrap()["ram"]);
        let s = setup(&root, &ram);
        let mut f = fields::all(&ram, s.3);
        f.replay.ring = fields::replay_ring(&ram);
        for (k, (p, h)) in fx[name]["pads"].as_array().unwrap().iter().zip(fx[name]["hashes"].as_array().unwrap()).enumerate() {
            step(&mut f, &s, serde_json::from_value(p.clone()).unwrap());
            assert_eq!(hash(&seen(&f, &ram)), h.as_str().unwrap(), "{name} frame {}: not the game's", k + 1);
        }
    }
}

/// The lines of two pretty Debug texts that differ, each with its path (field names, element indices).
fn diff(a: &str, b: &str) -> String {
    // (indent, name, children seen)
    let mut path: Vec<(usize, String, usize)> = vec![(0, String::new(), 0)];
    let mut out = Vec::new();
    for (x, y) in a.lines().zip(b.lines()) {
        let (ind, t) = (x.len() - x.trim_start().len(), x.trim());
        if t.starts_with([']', '}', ')']) {
            path.pop();
            continue;
        }
        path.retain(|p| p.0 < ind || p.1.is_empty());
        let top = path.last_mut().map_or(0, |p| {
            p.2 += 1;
            p.2 - 1
        });
        let name = t.split_once(": ").map_or(top.to_string(), |(n, _)| n.to_owned());
        if x != y && out.len() < 400 {
            let p: Vec<&str> = path.iter().skip(1).map(|p| p.1.as_str()).collect();
            out.push(format!("{}.{name} = {} (game: {})", p.join("."), t, y.trim()));
        }
        if t.ends_with(['[', '{', '(']) {
            path.push((ind, name, 0));
        }
    }
    out.join("\n")
}

/// A VS match from its choices (Kasumi costume 8 against Ayane on stage 9, the seed and blink timers the menus left;
/// round::start) against the boot trace (doa2core scratch/s22/boot.json: from boot through the menus to the fight
/// scene's first input, then ee/vs.bin's input; 752 frames, the last ee/vs.bin): every frame from the third hashes
/// as the game's fields (the first two differ in the motions' pose buffers and the looks the character select
/// leaves), so frame 751 is ee/vs.bin's start, and from it every trace fixture above runs as the game did.
#[test]
fn a_match_starts_from_its_choices() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let mut fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    for (name, text) in [("boot", include_str!("frame_vs_boot.json")), ("g41", include_str!("frame_vs_g41.json")), ("t", include_str!("frame_vs_t.json"))] {
        fx[name] = serde_json::from_str::<Value>(text).unwrap()[name].take();
    }
    fx["m2"] = fields::m2();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let m = doa2::round::Match { chr: [5, 13], costume: [7, 0], stage: 9, seed: 0xE3FB_C9E7, blink: [54, 120], cpu: [false; 2] };
    let mut f = doa2::round::start(&m, &s.1, &s.2[0]);
    let run = |f: &mut doa2::commands::Fight, name: &str, from: usize| {
        let mut vs = None;
        for (k, (p, h)) in fx[name]["pads"].as_array().unwrap().iter().zip(fx[name]["hashes"].as_array().unwrap()).enumerate() {
            step(f, &s, serde_json::from_value(p.clone()).unwrap());
            if k + 1 >= from {
                assert_eq!(hash(f), h.as_str().unwrap(), "{name} frame {}: not the game's", k + 1);
            }
            if name == "boot" && k + 1 == 751 {
                vs = Some(f.clone());
            }
        }
        vs
    };
    let vs = run(&mut f, "boot", 3).expect("the boot trace reaches ee/vs.bin");
    for name in ["f21", "f31", "g41", "m2", "t"] {
        run(&mut vs.clone(), name, 1);
    }
}

/// Stage 38 (the storm: its bolts, flash, flip-book and splashes, the water's danger floor; camera::stage_task): the
/// same choices on stage 38 (doa2draw scratch p3/fx/boot38.json: boot.json's menus with the stage poked to 38,
/// `--poke 1250:5c7714=a0026`; 21 frames, the last the state vs38.bin) and t38 (from vs38.bin, light/p1.txt and
/// p2.txt: 607 frames; at 608 the push's spheres (0x2926C8) of a fighter in a danger floor's reaction differ, a fight
/// matter left to the fight's port) hash as the game's fields, t38 both from its RAM and from boot38's last frame.
#[test]
fn stage_38_runs_as_the_game() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs38.json")).unwrap();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let run = |f: &mut doa2::commands::Fight, name: &str, from: usize| {
        for (k, (p, h)) in fx[name]["pads"].as_array().unwrap().iter().zip(fx[name]["hashes"].as_array().unwrap()).enumerate() {
            step(f, &s, serde_json::from_value(p.clone()).unwrap());
            if k + 1 >= from {
                assert_eq!(hash(f), h.as_str().unwrap(), "{name} frame {}: not the game's", k + 1);
            }
        }
    };
    run(&mut fields::all(&ram, s.3), "t38", 1);
    let m = doa2::round::Match { chr: [5, 13], costume: [7, 0], stage: 38, seed: 0xE3FB_C9E7, blink: [54, 120], cpu: [false; 2] };
    let mut f = doa2::round::start(&m, &s.1, &s.2[0]);
    // stage 9's clocks as the title's attract fight on stage 9 left them (from step 706; stage 38 never reads them)
    (f.x30e8, f.x3102) = (128, 384);
    run(&mut f, "boot38", 3);
    run(&mut f, "t38", 1);
}

/// Stages 0, 2, 8, 20, 24, 31, 37 and 44 (their tasks, the sway's wind; camera::stage_task): t0 .. t44 (doa2draw scratch
/// p3: from the fight's start v0.bin .. v37.bin, boot.json's menus with the stage poked, then light/p1.txt and
/// p2.txt; 600 frames; t44 from p7/v44.bin by doa2core re/frame.py, 291 frames: then side 1's facing differs, a fight
/// matter) hash as the game's fields.
#[test]
fn stages_run_as_the_game() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    for (name, text) in [
        ("t0", include_str!("frame_vs0.json")),
        ("t2", include_str!("frame_vs2.json")),
        ("t8", include_str!("frame_vs8.json")),
        ("t20", include_str!("frame_vs20.json")),
        ("t24", include_str!("frame_vs24.json")),
        ("t31", include_str!("frame_vs31.json")),
        ("t37", include_str!("frame_vs37.json")),
        ("t44", include_str!("frame_vs44.json")),
    ] {
        let fx: Value = serde_json::from_str(text).unwrap();
        let mut ram = fields::Ram(Default::default());
        ram.put(&fx["ram"]);
        let s = setup(&root, &ram);
        let mut f = fields::all(&ram, s.3);
        for (k, (p, h)) in fx[name]["pads"].as_array().unwrap().iter().zip(fx[name]["hashes"].as_array().unwrap()).enumerate() {
            step(&mut f, &s, serde_json::from_value(p.clone()).unwrap());
            assert_eq!(hash(&f), h.as_str().unwrap(), "{name} frame {}: not the game's", k + 1);
        }
    }
}

/// Stage 38's drawing (kumite_game::dead_or_alive::doa2::stage::thirty_eight) on t38's frames 1, 90 and 175 (the intro smoke, bolts, the
/// flash and their mirror images) is the game's 0x360790 draws (ee `--dump` draws3d from vs38.bin, the water's
/// ripples 90..99 and splashes 137..152 left out): the same chunks, each within 0.002 of a matrix of the game's.
#[test]
fn stage_38_draws_as_the_game() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs38.json")).unwrap();
    let want: Value = serde_json::from_str(include_str!("stage_storm_vs.json")).unwrap();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let idx: Value = serde_json::from_slice(&std::fs::read(root.join("stage_data/index.json")).unwrap()).unwrap();
    let t = doa2::stage::StormTables::from_json(&idx["stage38"]["storm"]).unwrap();
    let mut f = fields::all(&ram, s.3);
    for (k, p) in fx["t38"]["pads"].as_array().unwrap().iter().enumerate().take(175) {
        let before = f.s38.bolts;
        step(&mut f, &s, serde_json::from_value(p.clone()).unwrap());
        let Some(w) = want[(k + 1).to_string()].as_array() else { continue };
        let mut left: Vec<Vec<f32>> = w.iter().map(|d| d.as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect()).collect();
        for (c, m) in doa2::stage::thirty_eight(&t, &f, &before, &s.2[usize::from(f.e313)]) {
            let tol = 0.002;
            let at = left.iter().position(|d| d[0] as u32 == c && d[1..].iter().zip(m.0.iter().flatten()).all(|(a, b)| (a - b).abs() < tol));
            assert!(at.is_some(), "frame {}: chunk {c} at {m:?} is not drawn so by the game", k + 1);
            left.swap_remove(at.unwrap());
        }
        assert!(left.is_empty(), "frame {}: the game draws more: {:?}", k + 1, left.iter().map(|d| d[0]).collect::<Vec<_>>());
    }
}

/// Stage 44's drawing (stage 38's code over its own chunks: kumite_game::dead_or_alive::doa2::stage::thirty_eight and water by forty_four)
/// on t44's 291 frames is the game's (stage_44_draws_vs.json, doa2draw scratch p8/fix_d44.py over ee's `--dump` of the
/// same run): each frame's chunks in the game's order (FNV-1a of "c,c,.."), and on every 30th frame from 1 each draw
/// within 0.002 of the game's matrix, including the vertical movement of the arms and wheels.
#[test]
fn stage_44_draws_as_the_game() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs44.json")).unwrap();
    let want: Value = serde_json::from_str(include_str!("stage_44_draws_vs.json")).unwrap();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let idx: Value = serde_json::from_slice(&std::fs::read(root.join("stage_data/index.json")).unwrap()).unwrap();
    let t = doa2::stage::StormTables::from_json(&idx["stage44"]["storm"]).unwrap();
    let mut f = fields::all(&ram, s.3);
    let pads = fx["t44"]["pads"].as_array().unwrap();
    for (k, p) in pads.iter().enumerate() {
        let before = f.s38.bolts;
        step(&mut f, &s, serde_json::from_value(p.clone()).unwrap());
        let ours: Vec<(u32, doa2::vmath::Mat)> = doa2::stage::thirty_eight(&t, &f, &before, &s.2[usize::from(f.e313)])
            .into_iter()
            .chain(doa2::stage::water(&f).into_iter().map(|(c, m, _)| (c, m)))
            .filter_map(|(c, m)| Some((doa2::stage::forty_four(c)?, m)))
            .collect();
        let order = ours.iter().map(|d| d.0.to_string()).collect::<Vec<_>>().join(",");
        assert_eq!(fnv(&order), want["order"][k].as_str().unwrap(), "frame {}: chunks {order} not in the game's order", k + 1);
        let Some(w) = want["full"][(k + 1).to_string()].as_array() else { continue };
        for ((c, m), g) in ours.iter().zip(w) {
            let g: Vec<f32> = g.as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
            assert!(m.0.iter().flatten().zip(&g[1..]).all(|(a, b)| (a - b).abs() < 0.002), "frame {}: chunk {c} at {m:?}, the game's {g:?}", k + 1);
        }
    }
    assert_eq!(pads.len(), 291);
}

/// Stage 38's water (kumite_game::dead_or_alive::doa2::stage::water: the rings and splashes, after thirty_eight's draws) on a CPU match
/// (frame_cpu_c38.json: doa2core re/frame.py from vs38.bin with both sides the CPU at NORMAL (cpumatch.py's pokes at
/// step 1420), 449 frames, 22 splashes and 51 rings) is the game's 0x30DD70 / 0x30EDB0 draws (stage_water_vs.json,
/// p6/wfix.py over ee's `--dump` of the same run: every second frame with any; the chunk table's numbers, the matrix,
/// the splashes' alpha 0x2A9308 takes): the same chunks in the same order, each within 0.0002 of the game's.
#[test]
fn stage_38_water_draws_as_the_game() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_cpu_c38.json")).unwrap();
    let want: Value = serde_json::from_str(include_str!("stage_water_vs.json")).unwrap();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let mut f = fields::all(&ram, s.3);
    f.replay.ring = fields::replay_ring(&ram);
    let mut seen = 0;
    for (k, p) in fx["c38"]["pads"].as_array().unwrap().iter().enumerate() {
        step(&mut f, &s, serde_json::from_value(p.clone()).unwrap());
        let Some(w) = want[(k + 1).to_string()].as_array() else { continue };
        let ours: Vec<Vec<f32>> = doa2::stage::water(&f).iter().map(|(c, m, a)| [vec![*c as f32], m.0.concat(), vec![*a]].concat()).collect();
        let game: Vec<Vec<f32>> = w.iter().map(|d| d.as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect()).collect();
        assert_eq!(ours.len(), game.len(), "frame {}: {:?} drawn, the game {:?}", k + 1, ours.iter().map(|d| d[0]).collect::<Vec<_>>(), game.iter().map(|d| d[0]).collect::<Vec<_>>());
        for (o, g) in ours.iter().zip(&game) {
            assert!(o[0] == g[0] && o.iter().zip(g).all(|(a, b)| (a - b).abs() < 2e-4), "frame {}: ours {o:?}, the game's {g:?}", k + 1);
        }
        seen += 1;
    }
    assert!(seen > 100, "{seen} frames");
}

/// The HUD (kumite_game::dead_or_alive::doa2::hud) over m2 (our_frames_are_the_fixtures): each frame's sprites as the game queued them
/// (hud_vs_m2.json: doa2face scratch hudfx.py over ee's 0x260500 calls from ee/vs.bin with m2.p1 / m2.p2, FNV-1a of
/// "id x y layer anchor sx sy alpha;" a sprite, x / y the descriptor's, a portrait or name as F0 / F1; not the small
/// font's texts, not ported). Our frame k runs the game's step 2149 + k's HUD. DOA2_HUD=1 prints ours.
#[test]
fn the_hud_is_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    let m2 = fields::m2();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let index: Value = serde_json::from_slice(&std::fs::read(root.join("hud/index.json")).unwrap()).unwrap();
    let widths = (0..0xD11).map(|id| index["sprites"][id.to_string()][5].as_i64().map_or(0, |w| w as i32 * 16)).collect();
    let game: Value = serde_json::from_str(include_str!("hud_vs_m2.json")).unwrap();
    let game = game["hashes"].as_array().unwrap();
    let mut f = fields::all(&ram, s.3);
    // the HUD at ee/vs.bin: FIGHT !! ([669FF8] 0x14) shown and over, [64E4E1] 1
    let mut hud = doa2::hud::Hud { msg: 0x14, was: 1, widths, ..Default::default() };
    let mut wrong = Vec::new();
    for (k, p) in m2["pads"].as_array().unwrap().iter().enumerate() {
        step_hud(&mut f, &s, serde_json::from_value(p.clone()).unwrap(), Some(&mut hud));
        let text: String = hud
            .sprites
            .iter()
            .map(|s| {
                let pic = match s.pic {
                    doa2::hud::Pic::Id(id) | doa2::hud::Pic::Glow(id, _) => id.to_string(),
                    doa2::hud::Pic::Fighter(_, k) => format!("F{k}"),
                };
                let (x, y) = (((s.x - 320.0 + 2048.0) * 16.0) as i32, ((s.y / 2.0 - 112.0 + 2048.0) * 16.0) as i32);
                format!("{pic} {x} {y} {} {} {:.3} {:.3} {:.3};", s.layer, s.anchor, s.sx, s.sy, s.alpha)
            })
            .collect();
        if std::env::var_os("DOA2_HUD").is_some() {
            eprintln!("{} {text}", k);
        }
        let h = text.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        if game.get(k).and_then(Value::as_str) != Some(format!("{h:016x}").as_str()) {
            wrong.push(k);
        }
    }
    assert!(wrong.is_empty(), "{} frames not the game's HUD, first {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

/// The faces (kumite_game::dead_or_alive::doa2::face) over m2: each frame both players' weights of face channels 0 and 2 as the game has
/// them (face_vs_m2.json: FNV-1a of ee's 0x667EB8 + 0xD0 + 0x154p and 0x6682B8 + 0xD0 + 0x138p, 24 f32 each, p0's
/// channels then p1's, from ee/vs.bin with m2.p1 / m2.p2, peeked before each step from "first_step"). Our frame k runs
/// the game's step 2149 + k (its weights the peek before step 2150 + k's).
#[test]
fn the_faces_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    let m2 = fields::m2();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let game: Value = serde_json::from_str(include_str!("face_vs_m2.json")).unwrap();
    let first = game["first_step"].as_u64().unwrap() as usize;
    let game = game["hashes"].as_array().unwrap();
    let mut f = fields::all(&ram, s.3);
    let mut wrong = Vec::new();
    for (k, p) in m2["pads"].as_array().unwrap().iter().enumerate() {
        step_hud(&mut f, &s, serde_json::from_value(p.clone()).unwrap(), None);
        let bytes: Vec<u8> = f.faces.iter().flatten().flat_map(|m| m.weights).flat_map(f32::to_le_bytes).collect();
        let h = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        let Some(want) = (2150 + k).checked_sub(first).and_then(|i| game.get(i)) else { continue };
        if want.as_str() != Some(format!("{h:016x}").as_str()) {
            if std::env::var_os("DOA2_FACE").is_some() {
                eprintln!("{k} {:?}", f.faces.map(|p| p.map(|m| m.weights.iter().enumerate().filter(|w| *w.1 != 0.0).map(|(i, w)| (i, *w)).collect::<Vec<_>>())));
            }
            wrong.push(k);
        }
    }
    assert!(wrong.is_empty(), "{} frames not the game's faces, first {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

/// The hands (kumite_game::dead_or_alive::doa2::face::Hand) over m2: each frame both players' hands' poses and ways and their waits to be
/// drawn as the game has them (hand_vs_m2.json: the ee's peeks of 0x668670, 0x667CC4 and 0x667D3C).
#[test]
fn the_hands_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    let m2 = fields::m2();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let game: Value = serde_json::from_str(include_str!("hand_vs_m2.json")).unwrap();
    let first = game["first_step"].as_u64().unwrap() as usize;
    let mut f = fields::all(&ram, s.3);
    for (h, v) in f.hands.iter_mut().flatten().zip(game["start"].as_array().unwrap()) {
        let n = |i: usize| v[i].as_i64().unwrap();
        *h = doa2::face::Hand { pose: n(0) as i16, next: n(1) as i16, last: n(2) as i16, t: f32::from_bits(n(3) as u32), rate: f32::from_bits(n(4) as u32), ..Default::default() };
    }
    for (h, w) in f.hands.iter_mut().flatten().zip(game["wait_start"].as_array().unwrap()) {
        h.wait = w.as_i64().unwrap() as i32;
    }
    let waits = game["waits"].as_array().unwrap().clone();
    let game = game["hashes"].as_array().unwrap();
    let mut wrong = Vec::new();
    let mut late = Vec::new();
    for (k, p) in m2["pads"].as_array().unwrap().iter().enumerate() {
        step_hud(&mut f, &s, serde_json::from_value(p.clone()).unwrap(), None);
        let bytes: Vec<u8> = f
            .hands
            .iter()
            .flatten()
            .flat_map(|h| [h.pose.to_le_bytes(), h.next.to_le_bytes(), h.last.to_le_bytes()].concat().into_iter().chain(h.t.to_le_bytes()).chain(h.rate.to_le_bytes()))
            .collect();
        let h = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        let w: Vec<u8> = f.hands.iter().flatten().flat_map(|h| h.wait.to_le_bytes()).collect();
        let w = w.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        let Some(i) = (2150 + k).checked_sub(first) else { continue };
        if game.get(i).and_then(Value::as_str) != Some(format!("{h:016x}").as_str()) {
            if std::env::var_os("DOA2_FACE").is_some() && wrong.len() < 5 {
                eprintln!("{k} {:?}", f.hands);
            }
            wrong.push(k);
        }
        if waits.get(i).and_then(Value::as_str) != Some(format!("{w:016x}").as_str()) {
            if std::env::var_os("DOA2_FACE").is_some() && late.len() < 5 {
                eprintln!("{k} waits {:?}", f.hands.map(|h| h.map(|h| h.wait)));
            }
            late.push(k);
        }
    }
    assert!(wrong.is_empty(), "{} frames not the game's hands, first {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    assert!(late.is_empty(), "{} frames not the game's waits to draw, first {:?}", late.len(), &late[..late.len().min(20)]);
}

/// The chests (kumite_game::dead_or_alive::doa2::face::Chest) over m2: each frame both players' springs and weights as the game has them
/// (chest_vs_m2.json: the ee's peeks of 0x667900 and 0x668660).
#[test]
fn the_chests_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("frame_vs.json")).unwrap();
    let m2 = fields::m2();
    let mut ram = fields::Ram(Default::default());
    ram.put(&fx["ram"]);
    let s = setup(&root, &ram);
    let game: Value = serde_json::from_str(include_str!("chest_vs_m2.json")).unwrap();
    let first = game["first_step"].as_u64().unwrap() as usize;
    let mut f = fields::all(&ram, s.3);
    // (the springs before the first step are not in the fixture: the game's after it put in place of ours)
    let start: Vec<doa2::face::Chest> = game["start"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let n: Vec<u32> = v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect();
            let v3 = |i: usize| [0, 1, 2].map(|k| f32::from_bits(n[i + k]));
            doa2::face::Chest {
                at: v3(0),
                at_was: v3(3),
                off: v3(6),
                off_was: v3(9),
                d: v3(12),
                drop: f32::from_bits(n[15]),
                vel: f32::from_bits(n[16]),
                w: f32::from_bits(n[17]),
                settle: n[18] as u8,
                out: f32::from_bits(n[19]),
            }
        })
        .collect();
    let game = game["hashes"].as_array().unwrap();
    let mut wrong = Vec::new();
    for (k, p) in m2["pads"].as_array().unwrap().iter().enumerate() {
        step_hud(&mut f, &s, serde_json::from_value(p.clone()).unwrap(), None);
        if k == 0 {
            f.chests.copy_from_slice(&start);
        }
        let mut bytes = Vec::new();
        for c in &f.chests {
            for x in [c.at, c.at_was, c.off, c.off_was, c.d].concat().into_iter().chain([c.drop, c.vel, c.w]) {
                bytes.extend(x.to_le_bytes());
            }
            bytes.push(c.settle);
            bytes.extend(c.out.to_le_bytes());
        }
        let h = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        let Some(want) = (2150 + k).checked_sub(first).and_then(|i| game.get(i)) else { continue };
        if want.as_str() != Some(format!("{h:016x}").as_str()) {
            if std::env::var_os("DOA2_FACE").is_some() && wrong.len() < 3 {
                eprintln!("{k} {:?}", f.chests);
            }
            wrong.push(k);
        }
    }
    assert!(wrong.is_empty(), "{} frames not the game's chests, first {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

/// The face, hand and chest morphs (kumite_game::dead_or_alive::doa2::face::Targets::local) as the game's VU0 program leaves them in memory
/// (face_vs_m4.json: PCSX2 save states of VERSUS fights, Kasumi kas07 vs Hayabusa ryu00, Tina vs Lei Fang, Zack vs
/// Ayane and Bass vs Gen Fu, at the intro, a hit, a shout, a win pose and the result): per player and channel ours from the same weights, hand poses or chest weight equal the game's part buffer
/// bit for bit
/// (y's bit 0 aside: the game keeps its part's own there, 0x2365E4).
#[test]
fn the_face_morphs_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let root = std::path::PathBuf::from(root);
    let fx: Value = serde_json::from_str(include_str!("face_vs_m4.json")).unwrap();
    for e in fx["faces"].as_array().unwrap().iter().chain(fx["hands"].as_array().unwrap()).chain(fx["chests"].as_array().unwrap()) {
        let id = e["costume"].as_str().unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(root.join(format!("models/char/{id}.face.json"))).unwrap()).unwrap();
        let t = doa2::face::Targets::from_json(&v);
        let ch = e["channel"].as_u64().unwrap() as u8;
        let (mut faces, mut hands) = ([doa2::face::Morph::default(); 2], [doa2::face::Hand::default(); 2]);
        for (w, b) in faces[usize::from(ch == 2)].weights.iter_mut().zip(e["weights"].as_array().into_iter().flatten()) {
            *w = f32::from_bits(b.as_u64().unwrap() as u32);
        }
        if let (Some(pose), Some(at)) = (e["pose"].as_i64(), e["t"].as_u64()) {
            hands[usize::from(ch.is_multiple_of(2))] = doa2::face::Hand { pose: pose as i16, t: f32::from_bits(at as u32), ..Default::default() };
        }
        let chest = e["w"].as_u64().map_or(0.0, |w| f32::from_bits(w as u32));
        let ours = t.local(ch, &faces, &hands, chest).unwrap_or_default();
        assert_eq!(ours.len() as u64, e["vertices"].as_u64().unwrap(), "{id} channel {ch}: the vertices");
        // (the vertices channel 2 writes after channel 0: the buffer has 2's, as Targets::apply leaves them)
        let later: Vec<u64> = e["later"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
        let kept = ours.iter().enumerate().filter(|(i, _)| !later.contains(&(*i as u64))).map(|(_, v)| v);
        let bytes: Vec<u8> = kept.flat_map(|v| [v[0].to_bits(), v[1].to_bits() & !1, v[2].to_bits()]).flat_map(u32::to_le_bytes).collect();
        let h = bytes.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3));
        assert_eq!(format!("{h:016x}"), e["hash"].as_str().unwrap(), "state {} player {} channel {ch}: not the game's", e["state"], e["player"]);
    }
}
