#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! BR3's arcade mode played through on the ported game, one demo a character (`tests/br3/arcade_*.demo`,
//! `fight::br3::demo`): from the title the run must go through the select, ten fights, the ending's movie and back
//! to the title, with no function of the program left unported on its way.
//!
//! The demos play fair: player 1 is the game's own AI (at its highest skill), no damage is changed, a lost fight is
//! continued (so the fights may be more than ten: one more for each continue).
//!
//! Data-gated: with the BR3 install (`BR3_EXPORT`, else `crates/okb3_export`; skipped without it). Release builds only
//! (a run is about 100000 game frames: some 20 s in release, minutes in debug): `cargo test --release --test
//! br3_arcade`. The same demo becomes a video with `br3demo DATA tests/br3/arcade_yugo.demo --video OUT.mp4`.

use kumite_game::bloody_roar::fight::br3::demo::{Demo, DemoRun, Event};
use kumite_game::bloody_roar::fight::br3::title::Screen;
use kumite_game::bloody_roar::fight::br3::{GameFiles, Machine};
use std::path::{Path, PathBuf};

/// The install's files and movies; the memory card in memory.
struct Install(PathBuf);

impl GameFiles for Install {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join("game/image00").join(name.to_ascii_uppercase())).ok()
    }
    fn movie(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join("movies").join(format!("{}.PSS", name.to_ascii_uppercase()))).ok()
    }
}

/// The BR3 install, None to skip.
fn install() -> Option<PathBuf> {
    let dir = std::env::var_os("BR3_EXPORT").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../okb3_export"));
    dir.join("manifest.json").is_file().then_some(dir)
}

/// The demo `name` played to its end: the run and the program's functions it called that are not ported.
fn play(dir: &Path, name: &str) -> (DemoRun, Vec<u32>) {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bloody_roar/br3").join(name)).expect("the demo");
    let demo = Demo::parse(&text).expect("a valid demo");
    let program = kumite_game::bloody_roar::assets::br3::read_program(dir).expect("the program");
    let mut m = Machine::new(&program, Box::new(Install(dir.to_path_buf()))).expect("the machine");
    let mut run = DemoRun::start(demo, &mut m);
    // End the arcade check on the first return to the title. With the PAL
    // ending's shorter field count, the remaining frames start an attract movie.
    while run.running() {
        run.step(&mut m);
        m.sound_cmds.clear();
        if matches!(run.events.last(), Some(Event::Screen(_, Screen::Title))) && run.events.len() > 1 {
            break;
        }
    }
    let unported = m.unported_calls.keys().copied().collect();
    (run, unported)
}

/// The arcade's whole course in `run`: the select, at least `fights` fights (a continue adds one), the ending's movie, the title last.
fn check_arcade(run: &DemoRun, unported: &[u32], fights: usize) {
    let screens: Vec<Screen> = run
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Screen(_, s) => Some(*s),
            _ => None,
        })
        .collect();
    assert_eq!(screens.first(), Some(&Screen::Title), "the run starts at the title: {:?}", run.events);
    assert_eq!(screens.get(1), Some(&Screen::Select), "the arcade's character select follows: {:?}", run.events);
    assert!(run.fights() >= fights, "the arcade's fights: {:?}", run.events);
    assert_eq!(run.movies(), ["END"], "the ending's movie, once: {:?}", run.events);
    let end = run.events.iter().position(|e| matches!(e, Event::Movie(_, n) if n == "END")).expect("the ending");
    assert!(run.events[end..].iter().any(|e| matches!(e, Event::Screen(_, Screen::Title))), "back to the title after the ending: {:?}", run.events);
    assert!(unported.is_empty(), "program functions not ported: {unported:x?}");
}

#[test]
fn arcade_yugo() {
    if cfg!(debug_assertions) {
        eprintln!("br3_arcade: skipped in a debug build (cargo test --release)");
        return;
    }
    let Some(dir) = install() else {
        eprintln!("br3_arcade: no BR3 install (BR3_EXPORT or crates/okb3_export): skipped");
        return;
    };
    let (run, unported) = play(&dir, "arcade_yugo.demo");
    check_arcade(&run, &unported, 10);
}
