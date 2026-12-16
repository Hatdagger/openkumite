//! No fighter in a Tekken 4 arena's wall: each arena's CPU round run headless, and the pairings that drive each other
//! into Mall's and Building's walls (their recordings' wall combos), every node of both fighters as drawn measured
//! each frame against the wall segments (the game's log, "inwall I: D node N ..." when one is behind a wall). None may
//! be. OK_T4_ROOT: a game folder with the Tekken Tag and Tekken 4 packs; skipped without it or a GPU.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests: a failure stops them

use std::path::PathBuf;
use std::process::Command;

#[test]
fn tekken4_fighters_stay_out_of_the_walls() {
    let Some(root) = std::env::var_os("OK_T4_ROOT").map(PathBuf::from).filter(|r| r.join("packs/t4/manifest.json").is_file()) else {
        return eprintln!("skipping: no OK_T4_ROOT");
    };
    let dir = std::env::temp_dir().join(format!("openkumite_t4_walls_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("openkumite_game"), "ttt").unwrap();
    let mut runs: Vec<(u32, Option<&str>)> = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 16].map(|v| (v, None)).to_vec();
    runs.extend([(2, Some("ArmorKing,Lei,Bruce,Kunimitsu")), (1, Some("Heihachi,Lei,Anna,Hwoarang")), (3, Some("Ganryu,Julia,Baek,Wang"))]);
    let (mut bad, mut walls) = (vec![], 0);
    for (v, fighters) in runs {
        let mut c = Command::new(env!("CARGO_BIN_EXE_openkumite"));
        c.arg("--assets").arg(&root).args(["--mode", "ttt-vs", "--stage", &(200 + v).to_string(), "--ai", "1,2", "--size", "320x240", "--frames", "3600", "--shot"]).arg(dir.join("shot.png"));
        if let Some(f) = fighters {
            c.args(["--fighters", f]);
        }
        let o = c.env("OPENKUMITE_SAVE_DIR", &dir).output().unwrap();
        let log = String::from_utf8_lossy(&o.stderr);
        if !log.contains("after 3600 frames") {
            return eprintln!("skipping: no fight drawn (a GPU?):\n{log}");
        }
        walls += log.matches("] wall ").count();
        bad.extend(log.lines().filter_map(|l| l.split_once("inwall ")).map(|(_, l)| format!("arena {v} {fighters:?}: {l}")).take(5));
    }
    eprintln!("{walls} wall reactions");
    assert!(walls > 0, "no wall reaction in the rounds");
    assert!(bad.is_empty(), "{bad:#?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// #604. A clear joint can still leave a toe through a wall or the head under
/// the floor. Check the rendered skin at the impact and landing, including replay.
#[test]
fn tag_wall_combo_keeps_skin_above_the_stage() {
    let Some(root) = std::env::var_os("OK_T4_ROOT").map(PathBuf::from).filter(|r| r.join("packs/t4/manifest.json").is_file()) else {
        return eprintln!("skipping: no OK_T4_ROOT");
    };
    let dir = std::env::temp_dir().join(format!("openkumite_wall_skin_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("openkumite_game"), "ttt").unwrap();
    let sequence = format!("n*150,f*26,{}n*180", "d+4,n*4,f*44,".repeat(45));
    for (stage, frame, motion, part, field) in [
        ("203", "1681", "motion_0016@33", "foot_A", 5),
        ("206", "1706", "t4wall_672@1", "foot_A", 5),
        ("203", "1795", "motion_5214@32", "head", 3),
        ("206", "1991", "motion_5214@32", "head", 3),
        ("206", "2075", "motion_5679@55", "forearm_A", 3),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_openkumite"))
            .arg("--assets")
            .arg(&root)
            .args(["--mode", "ttt-vs", "--fighters", "Paul,Lei", "--stage", stage, "--p1", &sequence, "--frames", frame, "--size", "640x360", "--shot"])
            .arg(dir.join("shot.png"))
            .env("OPENKUMITE_SAVE_DIR", &dir)
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && log.contains(&format!("P2 {motion} hp")), "stage {stage} frame {frame}: {log}");
        let line = log.lines().find_map(|l| l.split_once("skin contact ").map(|(_, s)| s).filter(|s| s.starts_with(&format!("1 {part} ")))).unwrap();
        let gap = line.split_whitespace().nth(field).unwrap().parse::<f32>().unwrap();
        assert!(gap.is_finite() && gap >= -0.002, "stage {stage} frame {frame}: {line}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
