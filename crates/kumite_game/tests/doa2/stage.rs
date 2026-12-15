//! The stages' draw code against the game's (`ee` running SLUS_200.71): which walls stage 12's draw 0x32E568 shows,
//! and how faded, by the eye, on every fight frame of doa2core's ee/rand.jsonl (2191 frames of stage 12); what stage
//! 9's draw 0x325578 draws where, on 47 frames of scratch/s21's m2 fight (every phase of its clock); what stage 14's
//! 0x330E98 draws on 37 frames of a VERSUS fight there (doa2conv game --poke 1250:5c7714=a000e: the VS stage list's
//! third, 9, made 14).
#![allow(clippy::unwrap_used, clippy::panic)] // tests: a failure stops them

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::stage::{eighteen, five, fourteen, nine, nineteen, ten, thirty_seven, thirty_six, two, walls, Five, Intro, Nine, Nineteen, Ten, ThirtySeven, ThirtySix};
use kumite_game::dead_or_alive::doa2::stage::{twenty, twenty_four};
use serde_json::Value;

/// stage_walls_vs.json: per frame the eye (3 big-endian f32 as hex) and per wall of the pack's list, in its order, the
/// game's draw: `-` none, `1` whole, `a` and an f32 the fade 0x2A9308 took.
#[test]
fn our_walls_are_the_games() {
    let Some(root) = std::env::var_os("OK_DOA2_ASSETS") else { return };
    let index: Value = serde_json::from_slice(&std::fs::read(std::path::Path::new(&root).join("stage_data/index.json")).unwrap()).unwrap();
    let walls = walls(&index["stage12"]["walls"]);
    assert_eq!(walls.len(), 38, "a pack with stage 12's walls");
    let fx: Value = serde_json::from_str(include_str!("stage_walls_vs.json")).unwrap();
    let frames = fx["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 2191);
    let f = |h: &str| f32::from_bits(u32::from_str_radix(h, 16).unwrap());
    for (k, line) in frames.iter().map(|l| l.as_str().unwrap()).enumerate() {
        let eye = [f(&line[0..8]), f(&line[8..16]), f(&line[16..24])];
        let mut rest = &line[24..];
        for w in &walls {
            let want = match &rest[..1] {
                "-" => None,
                "1" => Some(1.0),
                _ => Some(f(&rest[1..9])),
            };
            rest = &rest[if want.is_some_and(|a| a != 1.0) { 9 } else { 1 }..];
            assert_eq!(w.alpha(eye), want, "frame {k} chunk {}", w.chunk);
        }
    }
}

/// stage_nine_vs.json: per frame 0x325578's inputs (its clock, the clock the shaft was placed by, turn, moving object's place, the camera's yaw, the door
/// shown) and its draws grouped by matrix (the game's rows, to 4 places): [matrix, chunk table numbers], the flare
/// (chunk 233) left out.
#[test]
fn our_stage_nine_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_nine_vs.json")).unwrap();
    assert_eq!(fx.as_array().unwrap().len(), 47);
    same_nines(&fx, nine_intro().as_ref());
}

/// stage_nine_intro_vs.json: as stage_nine_vs.json (plus the camera's pitch) from boot with stage 9 poked (--poke
/// 1250:5c7714=a0009, doa2core s22/boot.p1 / p2): the attract's and the fight's intro, the clock 1..0x459.
#[test]
fn our_stage_nine_intro_is_the_games() {
    let Some(intro) = nine_intro() else { return };
    let fx: Value = serde_json::from_str(include_str!("stage_nine_intro_vs.json")).unwrap();
    assert_eq!(fx.as_array().unwrap().len(), 27);
    same_nines(&fx, Some(&intro));
}

/// The pack's stage 9 intro tables (OK_DOA2_ASSETS).
fn nine_intro() -> Option<Intro> {
    let root = std::env::var_os("OK_DOA2_ASSETS")?;
    Some(Intro::new(&std::fs::read(std::path::Path::new(&root).join("stage_data/s09_dat.bin")).unwrap()).unwrap())
}

fn same_nines(fx: &Value, intro: Option<&Intro>) {
    let i = |v: &Value| i32::try_from(v.as_i64().unwrap_or(0)).unwrap();
    for f in fx.as_array().unwrap() {
        let n = Nine { t: i(&f["t"]), shaft: i(&f["shaft"]), turn: i(&f["turn"]), pick: i(&f["pick"]), yaw: i(&f["yaw"]), pitch: i(&f["pitch"]) };
        assert_eq!(f["door"], -1, "all doors shown");
        let ours = nine(&n, intro).into_iter().map(|(k, m)| (k, std::array::from_fn(|j| m.0[j / 4][j % 4]))).collect();
        same_draws(ours, drawn(f), &format!("frame {} t {:#x}", f["frame"], n.t));
    }
}

/// stage_fourteen_vs.json: per frame the counts [6508D4] 0x330E98 was called with (twice on some frames) and its draws
/// as in stage_nine_vs.json.
#[test]
fn our_stage_fourteen_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_fourteen_vs.json")).unwrap();
    for f in fx.as_array().unwrap() {
        let ours = f["n"].as_array().unwrap().iter().flat_map(|n| fourteen(u32::try_from(n.as_u64().unwrap()).unwrap())).map(|(k, m)| (k, std::array::from_fn(|j| m.0[j / 4][j % 4]))).collect();
        same_draws(ours, drawn(f), &format!("frame {}", f["frame"]));
    }
}

/// stage_twenty_vs.json: on 12 frames of a VERSUS fight on stage 20 (doa2conv game --poke 1250:5c7714=a0014, doa2draw's
/// s3/e20) the camera's pitch [64E468] and yaw [64E46C] the frame before left, and the game's draws of the chunks
/// `twenty` places (the glows 48 / 50, the rails, the moon 58): [chunk, its matrix's 16 values].
#[test]
fn our_stage_twenty_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_twenty_vs.json")).unwrap();
    for f in fx.as_array().unwrap() {
        let c = doa2::camera::Camera { e468: i32::try_from(f["pitch"].as_i64().unwrap()).unwrap(), e46c: i32::try_from(f["yaw"].as_i64().unwrap()).unwrap(), ..Default::default() };
        let ours = twenty(&c).into_iter().map(|(k, m)| (k, std::array::from_fn(|j| m.0[j / 4][j % 4]))).collect();
        let want = f["draws"].as_array().unwrap().iter().map(|d| (u32::try_from(d[0].as_u64().unwrap()).unwrap(), std::array::from_fn(|j| d[1][j].as_f64().unwrap() as f32))).collect();
        same_draws(ours, want, &format!("frame {}", f["frame"]));
    }
}

/// stage_twenty_four_vs.json: on 25 frames of a VERSUS fight on stage 24 (doa2conv game --poke 1250:5c7714=a0018,
/// doa2draw's s3/e24) the camera's yaw [64E46C] and eye [64E480] the frame before left, and the stage's chunks the game
/// drew (all on the 1 m lift; not its sparks 98..103). The game culls chunks off the screen (0x371EA8): ours must hold
/// every one it drew, and of each part seen from three sides the same side.
#[test]
fn our_stage_twenty_four_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_twenty_four_vs.json")).unwrap();
    let sides = [[2, 3, 4], [5, 6, 7], [8, 9, 10], [42, 43, 44], [45, 46, 47], [48, 49, 50], [11, 12, 13]];
    for f in fx.as_array().unwrap() {
        let eye: Vec<f32> = f["eye"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
        let c = doa2::camera::Camera { e46c: i32::try_from(f["yaw"].as_i64().unwrap()).unwrap(), e480: [eye[0], eye[1], eye[2]], ..Default::default() };
        let ours: Vec<u32> = twenty_four(&c).into_iter().map(|d| d.0).collect();
        let game: Vec<u32> = f["chunks"].as_array().unwrap().iter().map(|v| u32::try_from(v.as_u64().unwrap()).unwrap()).collect();
        for k in &game {
            assert!(ours.contains(k), "frame {}: the game's {k} not in ours {ours:?}", f["frame"]);
        }
        for s in sides {
            if s.iter().any(|k| game.contains(k)) {
                assert!(s.iter().all(|k| game.contains(k) == ours.contains(k)), "frame {}: side of {s:?}: ours {ours:?}", f["frame"]);
            }
        }
    }
}

/// stage_eighteen_vs.json: per frame of a VERSUS fight on stage 18 (--poke 1250:5c7714=a0012, sidestepping), the
/// counts 0x3338F8 was called with (its timers [653228] / [65322C] are 0x888 and 0x2D8 times it), the camera's yaw
/// [64E46C] and its draws as in stage_nine_vs.json.
#[test]
fn our_stage_eighteen_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_eighteen_vs.json")).unwrap();
    for f in fx.as_array().unwrap() {
        let calls = f["n"].as_array().unwrap().iter().zip(f["yaw"].as_array().unwrap());
        let ours = calls
            .flat_map(|(n, y)| eighteen(u32::try_from(n.as_u64().unwrap()).unwrap(), i32::try_from(y.as_i64().unwrap()).unwrap()))
            .map(|(k, m)| (k, std::array::from_fn(|j| m.0[j / 4][j % 4])))
            .collect();
        same_draws(ours, drawn(f), &format!("frame {} yaw {}", f["frame"], f["yaw"]));
    }
}

/// stage_ten_vs.json: per frame of a VERSUS fight on stage 10 (--poke 1250:5c7714=a000a, both sides pressing at
/// random) 0x32AAC8's inputs (the eye, the yaw, the fighters' places, the lights after 0x32B640) and its draws as in
/// stage_nine_vs.json.
#[test]
fn our_stage_ten_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_ten_vs.json")).unwrap();
    let v3 = |v: &Value| -> [f32; 3] { std::array::from_fn(|j| v[j].as_f64().unwrap() as f32) };
    for f in fx.as_array().unwrap() {
        let t = Ten {
            eye: v3(&f["eye"]),
            yaw: u16::try_from(f["yaw"].as_u64().unwrap()).unwrap(),
            fighters: [v3(&f["fighters"][0]), v3(&f["fighters"][1])],
            lit: std::array::from_fn(|j| u8::try_from(f["lit"][j].as_u64().unwrap()).unwrap()),
        };
        let ours = ten(&t).into_iter().map(|(k, m)| (k, std::array::from_fn(|j| m.0[j / 4][j % 4]))).collect();
        same_draws(ours, drawn(f), &format!("frame {} yaw {:#x}", f["frame"], t.yaw));
    }
}

/// A fixture frame's draws: (chunk table number, matrix) each.
fn drawn(f: &Value) -> Vec<(u32, [f32; 16])> {
    let mut want = Vec::new();
    for d in f["draws"].as_array().unwrap() {
        let m: [f32; 16] = std::array::from_fn(|j| d[0][j].as_f64().unwrap() as f32);
        want.extend(d[1].as_array().unwrap().iter().map(|k| (u32::try_from(k.as_u64().unwrap()).unwrap(), m)));
    }
    want
}

/// Our draws are the game's, in any order (matrices to 2e-3).
fn same_draws(mut ours: Vec<(u32, [f32; 16])>, mut want: Vec<(u32, [f32; 16])>, at: &str) {
    let key = |d: &(u32, [f32; 16])| (d.0, d.1.map(|x| (x * 100.0).round() as i64));
    ours.sort_by_key(key);
    want.sort_by_key(key);
    assert_eq!(ours.len(), want.len(), "{at}: {:?}", ours.iter().map(|d| d.0).collect::<Vec<_>>());
    for (a, b) in ours.iter().zip(&want) {
        assert!(a.0 == b.0 && a.1.iter().zip(&b.1).all(|(x, y)| (x - y).abs() < 2e-3), "{at}: ours {a:?} the game's {b:?}");
    }
}

/// stage_five_vs.json: on 12 frames of a VERSUS fight on stage 5 (doa2conv game from boot, --poke 1250:5c7714=a0005,
/// then 240 frames idle with --dump and --peek) 0x31DB68's inputs ([653088], [650874], [65307C], 0x67BE78, [64E46C],
/// [64E480] as the frame before left them) and its draws in order: [chunk table number, the game's rows to 4 places].
#[test]
fn our_stage_five_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_five_vs.json")).unwrap();
    assert_eq!(fx.as_array().unwrap().len(), 12);
    let u = |v: &Value| v.as_u64().unwrap() as u32;
    for f in fx.as_array().unwrap() {
        let a = |k: &str, i: usize| f[k][i].as_f64().unwrap();
        let five_in = Five {
            flip: u(&f["flip"]),
            s5: [u(&f["s5"][0]), u(&f["s5"][1])],
            spin: std::array::from_fn(|i| a("spin", i) as i32),
            yaw: u(&f["yaw"]) as i32,
            eye: std::array::from_fn(|i| a("eye", i) as f32),
        };
        let ours = five(&five_in);
        let want = f["draws"].as_array().unwrap();
        assert_eq!(ours.iter().map(|d| d.0).collect::<Vec<_>>(), want.iter().map(|d| u(&d[0])).collect::<Vec<_>>(), "frame {}", f["frame"]);
        for ((k, m), w) in ours.iter().zip(want) {
            assert!(m.0.iter().flatten().enumerate().all(|(j, x)| (x - w[j + 1].as_f64().unwrap() as f32).abs() < 2e-3), "frame {} chunk {k}: {m:?} {w}", f["frame"]);
        }
    }
}

/// stage_thirty_seven_vs.json: 22 frames of a VERSUS fight on stage 37 (doa2conv game from boot, --poke
/// 1250:5c7714=a0025: the gates sinking, walks, attacks, a jump onto the rails; --dump and --peek) with 0x35BFC8's inputs
/// ([64E480], [64E490], the gates' 0x5F4E2C, [692570], [692564] as the frame's step left them) and its draws in order
/// but the sparks' and flames' (0x35DD28, 0x35EF48): [chunk table number, the game's rows to 4 places].
#[test]
fn our_stage_thirty_seven_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_thirty_seven_vs.json")).unwrap();
    assert_eq!(fx.as_array().unwrap().len(), 22);
    let a = |v: &Value, i: usize| v[i].as_f64().unwrap() as f32;
    for f in fx.as_array().unwrap() {
        let v = |k: &str| f[k].as_f64().unwrap() as f32;
        let t = ThirtySeven { eye: std::array::from_fn(|i| a(&f["eye"], i)), to: std::array::from_fn(|i| a(&f["to"], i)), gate: v("gate"), glow: v("glow"), flicker: v("flicker") };
        let ours = thirty_seven(&t);
        let want = f["draws"].as_array().unwrap();
        assert_eq!(ours.iter().map(|d| u64::from(d.0)).collect::<Vec<_>>(), want.iter().map(|d| d[0].as_u64().unwrap()).collect::<Vec<_>>(), "frame {}", f["frame"]);
        for ((k, m), w) in ours.iter().zip(want) {
            assert!(m.0.iter().flatten().enumerate().all(|(j, x)| (x - a(w, j + 1)).abs() < 2e-3), "frame {} chunk {k}: {m:?} {w}", f["frame"]);
        }
    }
}

/// stage_thirty_six_vs.json: 24 frames of a VERSUS fight on stage 36 (doa2conv game from boot, --poke 1250:5c7714=a0024:
/// the doors shutting, walks, attacks, a jump) with 0x3555F8's inputs ([64E480], [64E490], [64E46C] as the frame before
/// left them, [653474] as the one before that: the draw adds to it) and its draws in order but the notice board's
/// letters (from 0x358620 on): [chunk table number, the game's rows to 4 places].
#[test]
fn our_stage_thirty_six_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_thirty_six_vs.json")).unwrap();
    assert_eq!(fx.as_array().unwrap().len(), 24);
    let a = |v: &Value, i: usize| v[i].as_f64().unwrap() as f32;
    for f in fx.as_array().unwrap() {
        let t =
            ThirtySix { eye: std::array::from_fn(|i| a(&f["eye"], i)), to: std::array::from_fn(|i| a(&f["to"], i)), yaw: f["yaw"].as_i64().unwrap() as i32, door: f["door"].as_f64().unwrap() as f32 };
        let ours = thirty_six(&t);
        let want = f["draws"].as_array().unwrap();
        assert_eq!(ours.iter().map(|d| u64::from(d.0)).collect::<Vec<_>>(), want.iter().map(|d| d[0].as_u64().unwrap()).collect::<Vec<_>>(), "frame {}", f["frame"]);
        for ((k, m, _), w) in ours.iter().zip(want) {
            assert!(m.0.iter().flatten().enumerate().all(|(j, x)| (x - a(w, j + 1)).abs() < 2e-3), "frame {} chunk {k}: {m:?} {w}", f["frame"]);
        }
    }
}

/// stage_nineteen_vs.json: 11 frames of a VERSUS fight on stage 19 (doa2conv game from boot, --poke 1250:5c7714=a0013:
/// walks, attacks, a jump; the camera in zone 4) with 0x335208's inputs as the frame before left them ([gp+0x8E0] as
/// the one before that: the draw counts it) and its draws in order: [chunk table number, the game's rows to 4 places].
#[test]
fn our_stage_nineteen_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_nineteen_vs.json")).unwrap();
    assert_eq!(fx.as_array().unwrap().len(), 11);
    let a = |v: &Value, i: usize| v[i].as_f64().unwrap() as f32;
    for f in fx.as_array().unwrap() {
        let b = |k: &str| f[k].as_u64().unwrap() as u8;
        let zones = std::array::from_fn(|s| doa2::camera::zone19(b("e313"), a(&f["pos"][s], 0), a(&f["pos"][s], 2)));
        let obj = std::array::from_fn(|i| f["obj"][i].as_u64().unwrap() as u8);
        let t = Nineteen {
            eye: std::array::from_fn(|i| a(&f["eye"], i)),
            yaw: f["yaw"].as_i64().unwrap() as i32,
            zone: b("zone"),
            zones,
            e4e1: b("e4e1"),
            e32d: b("e32d"),
            e337: b("e337"),
            x8e0: b("x8e0"),
            x8fb: b("x8fb"),
            x8fc: b("x8fc"),
            x8fd: b("x8fd"),
            obj,
        };
        let (ours, _) = nineteen(&t);
        let want = f["draws"].as_array().unwrap();
        assert_eq!(ours.iter().map(|d| u64::from(d.0)).collect::<Vec<_>>(), want.iter().map(|d| d[0].as_u64().unwrap()).collect::<Vec<_>>(), "frame {}", f["frame"]);
        for ((k, m, _), w) in ours.iter().zip(want) {
            assert!(m.0.iter().flatten().enumerate().all(|(j, x)| (x - a(w, j + 1)).abs() < 2e-3), "frame {} chunk {k}: {m:?} {w}", f["frame"]);
        }
    }
}

/// stage_two_vs.json: 26 frames on stage 2 (doa2conv game from boot, --poke 1250:5c7714=a0002: the select's backdrop
/// with the camera's target above 3 m, then a VERSUS fight's walks, attacks, a jump) with 0x314F68's inputs ([64E468] ..
/// [64E4A0], [64E4DF] as the frame before left them) and its draws in order: [chunk table number, the game's rows to 4
/// places (190: and its alpha)]. The flares' alphas take the game's random numbers: not compared.
#[test]
fn our_stage_two_is_the_games() {
    let fx: Value = serde_json::from_str(include_str!("stage_two_vs.json")).unwrap();
    assert_eq!(fx.as_array().unwrap().len(), 26);
    let a = |v: &Value, i: usize| v[i].as_f64().unwrap() as f32;
    for f in fx.as_array().unwrap() {
        let i = |k: &str| f[k].as_i64().unwrap() as i32;
        let c = doa2::camera::Camera {
            e468: i("pitch"),
            e46c: i("yaw"),
            e470: i("roll"),
            e480: std::array::from_fn(|k| a(&f["eye"], k)),
            e490: std::array::from_fn(|k| a(&f["to"], k)),
            e4a0: f["fov"].as_f64().unwrap() as f32,
            ..Default::default()
        };
        let ours = two(&c, (f["e4df"].as_u64() != Some(0)).then_some(&[0.0; 24]));
        let want = f["draws"].as_array().unwrap();
        assert_eq!(ours.iter().map(|d| u64::from(d.0)).collect::<Vec<_>>(), want.iter().map(|d| d[0].as_u64().unwrap()).collect::<Vec<_>>(), "frame {}", f["frame"]);
        for ((k, m, alpha), w) in ours.iter().zip(want) {
            assert!(m.0.iter().flatten().enumerate().all(|(j, x)| (x - a(w, j + 1)).abs() < 2e-3), "frame {} chunk {k}: {m:?} {w}", f["frame"]);
            if *k == 190 {
                assert!((alpha - a(w, 17)).abs() < 1e-4, "frame {} 190's alpha {alpha} {w}", f["frame"]);
            }
        }
    }
}

/// Stage 38/44 cloud records from SLUS-20071 saves at 0x5F7B80 and 0x5F7B90.
/// The V displacements are from the first vertex of each live mesh minus the saved UVs at 0x5CE5E8.
#[test]
fn rig_cloud_scrolling_matches_the_ps2_and_wraps() {
    use kumite_game::dead_or_alive::doa2::{camera::stage_task, commands::Fight, ground::Ground};
    let g = Ground::default();
    for (stage, elapsed, left, offsets) in [
        (38, 204, [515, 35], [0.283313, 0.849987]),
        (38, 364, [355, 115], [0.505519, 0.516659]),
        (38, 706, [13, 13], [0.980484, 0.941652]),
        (38, 185, [534, 54], [0.256926, 0.770822]),
        (44, 289, [1150, 190], [0.200645, 0.602074]),
        (44, 441, [998, 38], [0.306175, 0.918736]),
    ] {
        let mut f = Fight { e2e0: stage, e4df: 1, ..Default::default() };
        let periods = if stage == 38 { [720, 240] } else { [1440, 480] };
        for _ in 0..elapsed {
            stage_task(&mut f, &g);
        }
        let got = f.rig.cloud_offsets(stage);
        for i in 0..2 {
            assert_eq!(periods[i] - 1 - f.rig.clouds[i], left[i]);
            // The PS2 adds a float to each vertex every frame. We compute a single offset from the tick.
            assert!((got[i] - offsets[i]).abs() < 0.0002);
        }
        f.e452 = 1;
        stage_task(&mut f, &g);
        assert_eq!(got, f.rig.cloud_offsets(stage));
        f.e452 = 0;
        for _ in elapsed..periods[0] {
            stage_task(&mut f, &g);
        }
        assert_eq!(f.rig.clouds, [0, 0]);
    }
}
