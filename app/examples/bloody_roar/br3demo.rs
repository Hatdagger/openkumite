#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! `br3demo DATA DEMO [--video OUT.mp4] [--size 720p|1080p|WxH] [--ffmpeg PATH]`: a BR3 demo
//! (`fight::br3::demo`) played on the ported game from the install `DATA`; without `--video` headless (fast), with it
//! drawn and mixed into a video (`render_br3_demo_video`). Prints what the run went through: its screens, movies
//! and fights.
//!
//! Engine addition (a tool).

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn main() {}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn main() {
    desktop::main();
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod desktop {
    use openkumite::games::bloody_roar::fight::br3::demo::{DemoRun, Event};
    use openkumite::games::bloody_roar::fight::br3::{GameFiles, Machine};
    use std::path::PathBuf;

    /// The install's files (the game's names in lower case; the movies); no memory card (one in memory).
    struct Install(PathBuf);

    impl GameFiles for Install {
        fn read(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(self.0.join("game/image00").join(name.to_ascii_uppercase())).ok()
        }
        fn movie(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(self.0.join("movies").join(format!("{}.PSS", name.to_ascii_uppercase()))).ok()
        }
    }

    const USAGE: &str = "br3demo DATA DEMO [--video OUT.mp4] [--size 720p|1080p|WxH] [--ffmpeg PATH]";

    pub(super) fn main() {
        openkumite::games::bloody_roar::platform::support::init(&std::env::var("OKB_BR3LOG").unwrap_or_else(|_| "warn".into()));
        let args: Vec<String> = std::env::args().skip(1).collect();
        let (mut pos, mut video, mut size, mut ffmpeg) = (Vec::new(), None, (1280, 720), None);
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--video" => {
                    i += 1;
                    video = args.get(i).map(PathBuf::from);
                }
                "--size" => {
                    i += 1;
                    size = args.get(i).and_then(|s| openkumite::games::bloody_roar::br3_video_size(s)).unwrap_or_else(|| fail("--size: 720p, 1080p or WxH"));
                }
                "--ffmpeg" => {
                    i += 1;
                    ffmpeg = args.get(i).map(PathBuf::from);
                }
                a => pos.push(a.to_string()),
            }
            i += 1;
        }
        let [data, demo] = &pos[..] else { fail(USAGE) };
        let data = PathBuf::from(data);
        let demo = openkumite::games::bloody_roar::read_br3_demo(&PathBuf::from(demo)).unwrap_or_else(|e| fail(&e));
        let program = openkumite::games::bloody_roar::assets::br3::read_program(&data).unwrap_or_else(|e| fail(&format!("{}: {e}", data.display())));
        let mut m = Machine::new(&program, Box::new(Install(data.clone()))).unwrap_or_else(|e| fail(&e));
        if let Some(w) = std::env::var("OKB_BR3WATCH").ok().and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok()) {
            openkumite::games::bloody_roar::fight::br3::ram::WATCH.store(w, std::sync::atomic::Ordering::Relaxed);
        }
        // OKB_BR3NANWATCH=lo,hi: the first NaNs written there logged with their backtraces (a debug switch, as br3vm's)
        if let Ok(v) = std::env::var("OKB_BR3NANWATCH") {
            let r: Vec<u32> = v.split(',').filter_map(|x| u32::from_str_radix(x.trim_start_matches("0x"), 16).ok()).collect();
            if r.len() == 2 {
                openkumite::games::bloody_roar::fight::br3::ram::NAN_WATCH_LO.store(r[0], std::sync::atomic::Ordering::Relaxed);
                openkumite::games::bloody_roar::fight::br3::ram::NAN_WATCH_HI.store(r[1], std::sync::atomic::Ordering::Relaxed);
            }
        }
        let t0 = std::time::Instant::now();
        let run = match video {
            Some(out) => {
                let o = openkumite::games::bloody_roar::Br3VideoOptions { data_dir: data, out: out.clone(), size, ffmpeg };
                let run = openkumite::games::bloody_roar::render_br3_demo_video(&mut m, demo, &o, true).unwrap_or_else(|e| fail(&e));
                println!("video {} ({}x{})", out.display(), size.0, size.1);
                run
            }
            None => {
                let mut run = DemoRun::start(demo, &mut m);
                while run.running() {
                    run.step(&mut m);
                    m.sound_cmds.clear();
                }
                run
            }
        };
        for e in &run.events {
            match e {
                Event::Screen(f, s) => println!("{f:>7} screen {s:?}"),
                Event::Movie(f, n) => println!("{f:>7} movie {n}"),
            }
        }
        println!("{} frames in {:.1} s: {} fights, movies {:?}", run.frame, t0.elapsed().as_secs_f64(), run.fights(), run.movies());
        let missing: Vec<String> = m.unported_calls.keys().map(|a| format!("{a:#x}")).collect();
        if !missing.is_empty() {
            println!("not ported: {}", missing.join(" "));
        }
    }

    fn fail(why: &str) -> ! {
        eprintln!("br3demo: {why}\nusage: {USAGE}");
        std::process::exit(2)
    }
}
