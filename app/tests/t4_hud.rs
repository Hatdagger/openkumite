//! Tekken Tag's HUD stays over a Tekken 4 arena: a fight's frame 400 on Jungle and Arena (their trees, fence and
//! lights drawn after the fighters) shows the health bars' pixels as on Tekken Tag's own arenas 0 and 3, where the two of
//! those agree (the HUD's own, not the arena through it). OK_T4_ROOT: a game folder with the Tekken Tag and Tekken 4
//! packs (`packs/ttt`, `packs/t4`); skipped without it or a GPU.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests: a failure stops them

use std::path::{Path, PathBuf};
use std::process::Command;

/// The PNG's RGB pixels, its width.
fn rgb(file: &Path) -> Option<(Vec<[u8; 3]>, usize)> {
    let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(file).ok()?)).read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    let px = info.color_type.samples();
    Some((buf[..info.buffer_size()].chunks(px).map(|p| [p[0], p[1], p[2]]).collect(), info.width as usize))
}

#[test]
fn the_ttt_hud_draws_over_tekken4_arenas() {
    let Some(root) = std::env::var_os("OK_T4_ROOT").map(PathBuf::from).filter(|r| r.join("packs/t4/manifest.json").is_file()) else {
        return eprintln!("skipping: no OK_T4_ROOT");
    };
    let dir = std::env::temp_dir().join(format!("openkumite_t4_hud_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("openkumite_game"), "ttt").unwrap();
    let run = |stage: usize| -> Option<(Vec<[u8; 3]>, usize)> {
        let shot = dir.join(format!("a{stage}.png"));
        let o = Command::new(env!("CARGO_BIN_EXE_openkumite"))
            .arg("--assets")
            .arg(&root)
            .args(["--mode", "ttt-vs", "--fighters", "jin,paul", "--stage", &stage.to_string(), "--size", "640x360", "--frames", "400", "--shot"])
            .arg(&shot)
            .env("OPENKUMITE_SAVE_DIR", &dir)
            .output()
            .unwrap();
        let p = rgb(&shot);
        if p.is_none() {
            eprintln!("skipping: no picture (a GPU?):\n{}", String::from_utf8_lossy(&o.stderr));
        }
        p
    };
    let (Some((a, width)), Some((b, _))) = (run(0), run(3)) else { return };
    let close = |p: [u8; 3], q: [u8; 3]| p.iter().zip(q).all(|(x, y)| x.abs_diff(y) <= 6);
    // (inside the two health bars' frames at 640 x 360; the timer, names and gems left out: the arena shows round them)
    let bars = (25..45).flat_map(|y| (18..205).chain(436..621).map(move |x| y * width + x));
    let hud: Vec<usize> = bars.filter(|&i| close(a[i], b[i])).collect();
    assert!(hud.len() > 7000, "the HUD's pixels: {}", hud.len());
    for stage in [203, 209] {
        let Some((t4, _)) = run(stage) else { return };
        let off = hud.iter().filter(|&&i| !close(a[i], t4[i])).count();
        assert!(off == 0, "arena {stage}: {off} of the HUD's {} pixels not the HUD's ({})", hud.len(), dir.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
