//! The Game data screen's host natively (the desktops' datascreen.rs, Android's android.rs): the game data's state, the
//! job on its thread (cancelled through its output: `packs::Cancellable`), the space check before a conversion, the
//! job's outcome; as the screen ([`crate::gamedata`]) shows them. How a part's input is chosen is the platform's (a
//! system dialog; Android's picker and copy).

use crate::gamedata::progress::Kind;
use crate::gamedata::{Abilities, FoundGame, FoundView, JobView, Outcome, PartView, Pending, Status};
use crate::packs::{self, Job, Part, State};
use crate::scan::{Found, Scan};
use kumite_packs::Pack;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// A job running: its log, its cancel flag, and the thread.
pub struct Running {
    pub job: Job,
    log: Arc<Mutex<Vec<String>>>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<anyhow::Result<()>>>,
    started: web_time::Instant,
}

/// The game data's state and its job.
pub struct Jobs {
    pub root: PathBuf,
    pub state: State,
    /// Each part's size on disk (`Part::ALL`'s order).
    pub sizes: [u64; Part::ALL.len()],
    pub running: Option<Running>,
    /// The last job's, until seen.
    pub outcome: Option<Outcome>,
    /// A conversion waiting for the player: the space looks short (and the folder its input was copied to).
    pub pending: Option<(Pending, Job, Option<PathBuf>)>,
    /// What went wrong outside a job (a pick), until the next command.
    pub message: Option<String>,
    /// What the next conversion of each part leaves out, as the player chose it (None: what its pack left out).
    pub skip: [Option<Vec<String>>; Part::ALL.len()],
    /// Install all looking through a folder (and the folder of its copy: Android's).
    scanning: Option<(JoinHandle<Scan>, Option<PathBuf>)>,
    /// What it found, waiting for the player (and that copy's folder).
    found: Option<(Scan, Option<PathBuf>)>,
    /// Install all converting the games found, one after the other.
    batch: Option<Batch>,
}

/// Install all's games being converted.
struct Batch {
    /// Those still to convert.
    queue: VecDeque<Found>,
    /// How many there were.
    total: usize,
    /// The converted ones, those that failed (and why), and those not converted.
    done: Vec<Part>,
    failed: Vec<(Part, String)>,
    /// The jobs' logs, one after the other.
    log: Vec<String>,
    /// The folder of the games' copy (Android's): removed when the last one ends.
    scratch: Option<PathBuf>,
}

/// A part's job kind.
fn kind(job: &Job) -> Kind {
    match job {
        Job::Convert(p, ..) => Kind::Convert(*p),
        Job::Remove(_) | Job::Strip(..) => Kind::Remove,
        Job::Install => Kind::Install,
    }
}

/// Tekken Tag Tournament's game-only pack's budget: its conversion must stay within it (checked by the packs' test).
// (0.92 GB at format 68: the endings' face tracks in their clips; 0.99 GB at format 78: the motions' angles)
pub const TTT_PACK: u64 = 1_000_000_000;

/// About how much a part's conversion writes (its pack, and the extras it installs), with an archive's unpacked image.
pub fn needed(part: Part, input: &Path) -> u64 {
    let base: u64 = match part {
        Part::T3 => 1_500_000_000,
        Part::T2 => 1_800_000_000,
        Part::Cs => 200_000_000,
        Part::Arcade => 30_000_000,
        // (the game-only pack, 0.86 GB at its format 42 with the movies and the floors' levels, and the Tekken 3 slice's extras, ~70 MB)
        Part::Ttt => TTT_PACK + 100_000_000,
        // (3.8 GB: the movies 2.9 GB, the fighters 0.5 GB, the music 0.2 GB, the arenas and the rest)
        Part::T4 => 4_000_000_000,
        // (2.5 GB: the movies 1.0 GB, music and sounds 0.75 GB, the fighters 0.33 GB, the stages 0.2 GB and the rest)
        Part::Vf4 => 2_700_000_000,
        // (0.7 GB: the fighters, stages, sounds and music; and while it converts, the disc's files it reads, ~0.8 GB)
        Part::Doa2 => 1_500_000_000,
        Part::Tobal2 => 4_000_000,
        Part::Sc2 => 1_200_000_000,
        // (HUMAN.DAT, STAGE.DAT and CINIT.DAT; and the disc image unpacked from an archive)
        Part::Sc1 => 150_000_000,
        Part::Br1 | Part::Br2 => 1_500_000_000,
        Part::Br3 => 3_000_000_000,
    };
    let name = input.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // (the arcade ROM set's .zip is read as it is)
    let unpacked = if part != Part::Arcade && ok_converter_common::disc::is_archive(&name) { 900_000_000 } else { 0 };
    base + unpacked
}

/// The space free where `path` is (its nearest folder that exists).
pub fn free_space(path: &Path) -> Option<u64> {
    let mut p = path;
    loop {
        if p.exists() {
            return fs4::available_space(p).ok();
        }
        p = p.parent()?;
    }
}

impl Jobs {
    /// The game data in `root`; packs found uninstalled (their Tekken 3 pack changed, or a game before this one) are
    /// installed at once, Tekken Tag Tournament's extras too (made on the games' data as it was before: web/index.html's
    /// refresh alike).
    pub fn new(root: &Path) -> Self {
        let mut j = Self {
            root: root.to_path_buf(),
            state: State::default(),
            sizes: [0; Part::ALL.len()],
            running: None,
            outcome: None,
            pending: None,
            message: None,
            skip: Default::default(),
            scanning: None,
            found: None,
            batch: None,
        };
        j.refresh();
        if j.state.inventory.needs_install() {
            j.start(Job::Install, None);
        }
        j
    }

    pub fn busy(&self) -> bool {
        self.running.is_some() || self.scanning.is_some() || self.batch.is_some()
    }

    /// Install all: `dir` looked through for every game in it, on a thread (`scratch`: a copy's folder, removed when
    /// the games found are converted or dropped).
    pub fn scan(&mut self, dir: PathBuf, scratch: Option<PathBuf>) {
        self.message = None;
        self.outcome = None;
        match std::thread::Builder::new().name("install all".into()).spawn(move || crate::scan::scan(&dir)) {
            Ok(t) => self.scanning = Some((t, scratch)),
            Err(e) => {
                if let Some(s) = scratch {
                    let _ = std::fs::remove_dir_all(s);
                }
                self.message = Some(format!("The folder could not be looked through: {e}"));
            }
        }
    }

    /// Converted already, as it is now (not incomplete, not of an older version): Install all leaves it out.
    fn installed(&self, part: Part) -> bool {
        self.state.inventory.get(part) == kumite_catalog::PackState::Available && !self.state.get(part).is_some_and(|m| part.outdated(m))
    }

    /// The games found converted (`go`), one after the other, or forgotten.
    pub fn install_found(&mut self, go: bool) {
        let Some((scan, scratch)) = self.found.take() else { return };
        let queue: VecDeque<Found> = scan.found.into_iter().filter(|f| !self.installed(f.part)).collect();
        if !go || queue.is_empty() || self.running.is_some() {
            if let Some(s) = scratch {
                let _ = std::fs::remove_dir_all(s);
            }
            return;
        }
        self.batch = Some(Batch { total: queue.len(), queue, done: Vec::new(), failed: Vec::new(), log: Vec::new(), scratch });
        self.next();
    }

    /// The batch's next game converted (or first the space question); the batch's outcome when none is left.
    fn next(&mut self) {
        let Some(b) = self.batch.as_mut() else { return };
        match b.queue.pop_front() {
            Some(f) => {
                b.log.push(format!("[install all] {} from {}", f.part.name(), f.input.display()));
                self.convert(f.part, f.input, None);
            }
            None => self.finish_batch(false),
        }
    }

    /// The batch ended (all converted, or `cancelled`): what it did, the copy removed.
    fn finish_batch(&mut self, cancelled: bool) {
        let Some(b) = self.batch.take() else { return };
        if let Some(s) = &b.scratch {
            let _ = std::fs::remove_dir_all(s);
        }
        let names = |parts: &mut dyn Iterator<Item = Part>| parts.map(Part::name).collect::<Vec<_>>().join(", ");
        let mut message = Vec::new();
        if !b.done.is_empty() {
            message.push(format!("Converted: {}.", names(&mut b.done.iter().copied())));
        }
        for (p, why) in &b.failed {
            message.push(format!("{} did not convert: {why}", p.name()));
        }
        if !b.queue.is_empty() {
            message.push(format!("Not converted: {}.", names(&mut b.queue.iter().map(|f| f.part))));
        }
        if message.is_empty() {
            message.push("Nothing was converted.".into());
        }
        let ok = b.failed.is_empty() && !cancelled && !b.done.is_empty();
        self.outcome = Some(Outcome { kind: Kind::Install, ok, cancelled, message: message.join(" "), log: b.log });
    }

    fn refresh(&mut self) {
        self.state = State::of(&self.root, packs::game());
        let root = &self.root;
        self.sizes = Part::ALL.map(|p| match p {
            Part::T3 if self.state.get(Part::T3).is_some() => ["characters", "stages", "gamedata", "pictures", "audio", "video", packs::EXTRAS].iter().map(|d| packs::size_of(&root.join(d))).sum(),
            Part::T3 => 0,
            p => packs::size_of(&packs::dir(p, root)),
        });
    }

    /// A part's input chosen: converted now, or first a question when the space looks short (`scratch`: a folder of the
    /// input's copy, removed when the job ends or the player drops it).
    pub fn convert(&mut self, part: Part, input: PathBuf, scratch: Option<PathBuf>) {
        let k = Part::ALL.iter().position(|q| *q == part).unwrap_or(0);
        let skip = self.skip[k].clone().unwrap_or_else(|| self.state.get(part).map(crate::gamedata::skipped).unwrap_or_default());
        // (what it leaves out is not written)
        let need = needed(part, &input).saturating_sub(part.optional().iter().filter(|o| skip.iter().any(|s| s == o.0)).map(|o| o.1).sum());
        let job = Job::Convert(part, input.clone(), skip);
        self.message = None;
        let free = free_space(&self.root);
        match free {
            Some(free) if free < need => {
                let image = input.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.pending = Some((Pending { part, image, needed: need, free }, job, scratch));
            }
            _ => self.start(job, scratch),
        }
    }

    /// The pending conversion started (`go`) or dropped (Install all: on to its next game).
    pub fn pending(&mut self, go: bool) {
        if let Some((p, job, scratch)) = self.pending.take() {
            if go {
                self.start(job, scratch);
                return;
            } else if let Some(s) = scratch {
                let _ = std::fs::remove_dir_all(s);
            }
            if let Some(b) = self.batch.as_mut() {
                b.failed.push((p.part, "skipped: too little free space.".into()));
                self.next();
            }
        }
    }

    pub fn cancel(&mut self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Install all's look through the folder, when it has ended: what it found kept for the player.
    fn follow_scan(&mut self) -> bool {
        if !self.scanning.as_ref().is_some_and(|(t, _)| t.is_finished()) {
            return false;
        }
        let Some((t, scratch)) = self.scanning.take() else { return false };
        match t.join() {
            Ok(scan) => self.found = Some((scan, scratch)),
            Err(_) => {
                if let Some(s) = scratch {
                    let _ = std::fs::remove_dir_all(s);
                }
                self.message = Some("Looking through the folder stopped unexpectedly.".into());
            }
        }
        true
    }

    /// Starts `job` on a thread (`scratch`: a folder removed when it ends).
    pub fn start(&mut self, job: Job, scratch: Option<PathBuf>) {
        self.message = None;
        self.outcome = None;
        let log = Arc::new(Mutex::new(Vec::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let (root, job2, log2, cancel2, scratch2) = (self.root.clone(), job.clone(), log.clone(), cancel.clone(), scratch.clone());
        let thread = std::thread::Builder::new().name("game data".into()).spawn(move || {
            let say = move |line: &str| {
                log::info!("{line}");
                if let Ok(mut l) = log2.lock() {
                    l.push(line.to_string());
                }
            };
            let r = packs::run(&root, &job2, &say, &cancel2);
            if let Some(s) = scratch2 {
                let _ = std::fs::remove_dir_all(s);
            }
            r
        });
        match thread {
            Ok(t) => self.running = Some(Running { job, log, cancel, thread: Some(t), started: web_time::Instant::now() }),
            Err(e) => {
                if let Some(s) = scratch {
                    let _ = std::fs::remove_dir_all(s);
                }
                self.message = Some(format!("The job could not start: {e}"));
            }
        }
    }

    /// A job finished: its outcome kept, the state again. True when one did.
    pub fn follow(&mut self) -> bool {
        if self.follow_scan() {
            return true;
        }
        let Some(r) = self.running.as_mut() else { return false };
        if !r.thread.as_ref().is_some_and(|t| t.is_finished()) {
            return false;
        }
        let result = r.thread.take().map(|t| t.join());
        let job = r.job.clone();
        let log = r.log.lock().map(|l| l.clone()).unwrap_or_default();
        self.running = None;
        self.skip = Default::default();
        self.refresh();
        let note = |p: Part| self.state.get(p).and_then(crate::gamedata::missing_note);
        let (ok, cancelled, message) = match result {
            Some(Ok(Ok(()))) => match &job {
                // (removing and installing say nothing when they work: the screen shows the state)
                Job::Remove(_) | Job::Strip(..) | Job::Install => return true,
                Job::Convert(p, ..) => {
                    let done = match p {
                        Part::T3 => "Tekken 3 is converted: the game can start.",
                        Part::T2 => "Tekken 2 is converted: its fighters are in the roster.",
                        Part::Cs => "Counter-Strike is converted: its levels are arenas now.",
                        Part::Arcade => "The arcade stages are converted: they replace the PlayStation ones (OPTION, GRAPHICS, STAGES chooses).",
                        Part::Ttt => &format!("Tekken Tag Tournament{} is converted.", crate::gamedata::stage_note(*p)),
                        Part::T4 => &format!(
                            "Tekken 4{} is converted. It requires Tekken Tag Tournament to play. Turn on TEKKEN 4 ARENAS in Tag Tournament to use its arenas there.",
                            crate::gamedata::stage_note(*p)
                        ),
                        Part::Vf4 => &format!("Virtua Fighter 4 Evolution{} is converted: MAIN GAME plays it.", crate::gamedata::stage_note(*p)),
                        Part::Br1 | Part::Br2 | Part::Br3 => &format!("{} is converted.", p.name()),
                        Part::Tobal2 => "Tobal 2 is ready to play.",
                        Part::Sc2 => "Soulcalibur II prototype is ready.",
                        Part::Sc1 => "Soulcalibur is converted: its fighters join Cross-fight.",
                        Part::Doa2 => &format!("Dead or Alive 2 Hardcore{} is converted.", crate::gamedata::stage_note(*p)),
                    };
                    (true, false, note(*p).map_or(done.to_string(), |n| format!("{done} {n}")))
                }
            },
            Some(Ok(Err(e))) if packs::is_cancelled(&e) => (
                false,
                true,
                match &job {
                    Job::Convert(p, ..) => format!("{}{} was not converted. Convert it again whenever you like.", p.name(), crate::gamedata::stage_note(*p)),
                    _ => "Stopped. The game data is installed again the next time OpenKumite starts.".into(),
                },
            ),
            Some(Ok(Err(e))) => {
                log::error!("{e:#}");
                (false, false, format!("{e:#}"))
            }
            _ => (false, false, "The conversion stopped unexpectedly.".into()),
        };
        // (Install all: on to the next game, its outcome when the last one has ended or one was cancelled)
        if let Some(b) = self.batch.as_mut() {
            b.log.extend(log);
            if let Job::Convert(p, ..) = &job {
                if ok {
                    b.done.push(*p);
                } else if !cancelled {
                    b.failed.push((*p, message));
                }
            }
            if cancelled {
                self.finish_batch(true);
            } else {
                self.next();
            }
            return true;
        }
        self.outcome = Some(Outcome { kind: kind(&job), ok, cancelled, message, log });
        true
    }

    /// The state as the screen shows it.
    pub fn status(&self, can: Abilities) -> Status {
        let parts = Part::ALL.map(|p| {
            let m = self.state.get(p);
            let k = Part::ALL.iter().position(|q| *q == p).unwrap_or(0);
            PartView {
                size: self.sizes[k],
                note: m.and_then(crate::gamedata::missing_note),
                outdated: m.is_some_and(|m| p.outdated(m)),
                skipped: m.map(crate::gamedata::skipped).unwrap_or_default(),
                skip: self.skip[k].clone(),
            }
        });
        let job = self.running.as_ref().map(|r| JobView {
            kind: kind(&r.job),
            seconds: r.started.elapsed().as_secs_f64(),
            log: r.log.lock().map(|l| l.clone()).unwrap_or_default(),
            cancellable: !matches!(r.job, Job::Remove(_) | Job::Strip(..)),
            cancelling: r.cancel.load(Ordering::Relaxed),
            batch: self.batch.as_ref().map(|b| (b.total - b.queue.len(), b.total)),
        });
        let found = self.found.as_ref().map(|(scan, _)| FoundView {
            games: scan
                .found
                .iter()
                .map(|f| FoundGame { part: f.part, file: f.input.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), installed: self.installed(f.part), guessed: f.guessed })
                .collect(),
            unknown: scan.unknown.clone(),
        });
        Status {
            parts,
            inventory: self.state.inventory,
            main: self.state.game.part(),
            loading: false,
            job,
            outcome: self.outcome.clone(),
            pending: self.pending.as_ref().map(|p| p.0.clone()),
            picking: None,
            copy: None,
            dropped: false,
            hovering: false,
            message: self.message.clone(),
            can,
            scanning: self.scanning.is_some(),
            found,
            installing_all: self.batch.is_some(),
        }
    }

    /// The screen's commands every platform does alike; the others back (picking, playing, quitting: the
    /// platform's).
    pub fn command(&mut self, c: crate::gamedata::Command) -> Option<crate::gamedata::Command> {
        use crate::gamedata::Command as C;
        match c {
            C::Remove(p) if !self.busy() => self.start(Job::Remove(p), None),
            C::Strip(p, what) if !self.busy() => self.start(Job::Strip(p, what), None),
            C::Skip(p, skip) => self.skip[Part::ALL.iter().position(|q| *q == p).unwrap_or(0)] = Some(skip),
            C::Cancel => self.cancel(),
            C::ConvertAnyway => self.pending(true),
            C::DropPending => self.pending(false),
            C::InstallFound => self.install_found(true),
            C::DropFound => self.install_found(false),
            C::Seen => self.outcome = None,
            // (the other game started as a conversion's Play starts it: when it can)
            C::MainGame(p) if !self.busy() => {
                crate::save::set_main_game(p.kind());
                self.refresh();
                return Some(C::Play);
            }
            other => return Some(other),
        }
        None
    }
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
/// In a copied folder (Android's picker; a .zip unpacked), the input for `part`: the disc image (a sheet, .cue, .ccd or
/// .mds, else a .chd or .pbp, else the image named Track 1, else the largest: ok_converter_common's `main_image`; the
/// folder's own files first, then its sub-folders'), or the Half-Life folder (the copy itself: the converter finds
/// cstrike/ in it, or takes it as a cstrike folder).
pub fn input_in(dir: &Path, part: Part) -> anyhow::Result<PathBuf> {
    if part == Part::Cs {
        return Ok(dir.to_path_buf());
    }
    // (the arcade ROM set: its .zip when the folder holds one, else the folder of its files)
    if part == Part::Arcade {
        let mut zips: Vec<PathBuf> = std::fs::read_dir(dir)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip"))).collect();
        zips.sort();
        return Ok(zips.into_iter().next().unwrap_or_else(|| dir.to_path_buf()));
    }
    let mut dirs = vec![dir.to_path_buf()];
    let mut k = 0;
    while let Some(d) = dirs.get(k).cloned() {
        if let Some(name) = ok_converter_common::disc::main_image(&ok_converter_common::disc::StdFolder(d.clone())) {
            return Ok(d.join(name));
        }
        let mut subs: Vec<PathBuf> = std::fs::read_dir(&d)?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        subs.sort();
        dirs.extend(subs);
        k += 1;
    }
    anyhow::bail!("There is no disc image in that folder (.cue, .bin, .chd, .iso, .ccd, .mds, .ecm, .pbp, or an archive of it). Choose the folder that holds {}'s disc image.", part.name())
}

/// Android's general ZIP picker has no game row. A recognized Bloody Roar
/// disc takes precedence over the current game and missing-pack defaults.
/// Explicit folder picks still use the selected game's own validation.
#[cfg(any(target_os = "android", test))]
pub fn zip_input(dir: &Path, fallback: Part) -> anyhow::Result<(Part, PathBuf)> {
    use ok_converter_common::disc::StdFolder;
    fn recognized(path: &Path) -> Option<Part> {
        let folder = StdFolder(path.parent()?.to_owned());
        let kind = kumite_br_packs::disc_kind(&folder, path.file_name()?.to_str()?)?;
        [Part::Br1, Part::Br2, Part::Br3].into_iter().find(|p| p.kind() == kind)
    }
    let image = input_in(dir, if fallback == Part::Cs { Part::T3 } else { fallback });
    if let Some(part) = image.as_deref().ok().and_then(recognized) {
        return Ok((part, image?));
    }
    if fallback == Part::Cs {
        return Ok((fallback, dir.to_owned()));
    }
    Ok((fallback, image?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A conversion cancelled stops within moments and says so (`OK_T3_BIN=<a disc image> cargo test --release -p
    /// openkumite -- --ignored a_conversion_cancelled`).
    #[test]
    #[ignore]
    fn a_conversion_cancelled_stops_and_says_so() {
        let root = std::env::temp_dir().join(format!("ok_cancel_{}", std::process::id()));
        let mut jobs = Jobs::new(&root);
        jobs.start(Job::Convert(Part::T3, std::env::var("OK_T3_BIN").unwrap().into(), Vec::new()), None);
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert!(jobs.busy());
        jobs.cancel();
        let asked = std::time::Instant::now();
        while !jobs.follow() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let o = jobs.outcome.clone().unwrap();
        println!("stopped {:.2} s after cancel: {}", asked.elapsed().as_secs_f64(), o.message);
        assert!(o.cancelled && !o.ok && asked.elapsed().as_secs() < 10);
        assert!(!jobs.state.playable());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Install all: the games found converted one after the other, those that fail said so at the end, and the
    /// converted ones left out.
    #[test]
    fn install_all_converts_each_game_found_in_turn() {
        let root = std::env::temp_dir().join(format!("ok_install_all_{}", std::process::id()));
        let games = root.join("games");
        std::fs::create_dir_all(&games).unwrap();
        // (no real disc on them: each conversion fails, the next one starts)
        std::fs::write(games.join("Tekken 2 (USA).7z"), b"x").unwrap();
        std::fs::write(games.join("Bloody Roar 2.zip"), b"x").unwrap();
        let mut jobs = Jobs::new(&root.join("data"));
        while jobs.busy() {
            jobs.follow();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        jobs.outcome = None;
        jobs.scan(games.clone(), None);
        while jobs.found.is_none() {
            jobs.follow();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let found = jobs.status(Abilities::default()).found.unwrap();
        assert_eq!(found.games.iter().map(|g| g.part).collect::<Vec<_>>(), vec![Part::T2, Part::Br2]);
        jobs.install_found(true);
        let mut seen = Vec::new();
        while jobs.busy() {
            jobs.follow();
            // (this machine's free space may look short: converted anyway)
            if jobs.pending.is_some() {
                jobs.pending(true);
            }
            if let Some(j) = jobs.status(Abilities::default()).job.and_then(|j| j.batch)
                && !seen.contains(&j)
            {
                seen.push(j);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(seen, vec![(1, 2), (2, 2)]);
        let o = jobs.outcome.clone().unwrap();
        assert!(!o.ok && !o.cancelled && o.kind == Kind::Install);
        assert!(o.message.contains("Tekken 2 did not convert") && o.message.contains("Bloody Roar 2 did not convert"), "{}", o.message);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The screen's optional parts are the converters' (the browser's game links no converter to ask).
    #[test]
    fn the_screen_offers_the_converters_optional_parts() {
        for p in Part::ALL {
            let screen: Vec<_> = crate::gamedata::optional(p).iter().map(|o| (o.0, o.2)).collect();
            assert_eq!(screen, p.optional(), "{p:?}");
        }
    }

    #[test]
    fn android_zip_uses_the_disc_even_when_another_game_is_selected() {
        let dir = std::env::temp_dir().join(format!("ok_zip_input_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let path = dir.join("sub/unknown.iso");
        let mut iso = vec![0; 18 * 2048];
        for (volume, want) in [("BLOODY_ROAR_3", Part::Br3), ("SCUS_94199", Part::Br1), ("SCUS_94424", Part::Br2)] {
            let pvd = &mut iso[16 * 2048..];
            pvd[..7].copy_from_slice(b"\x01CD001\x01");
            pvd[8..72].copy_from_slice(format!("{:<32}{volume:<32}", "PLAYSTATION").as_bytes());
            std::fs::write(&path, &iso).unwrap();
            for fallback in [Part::Cs, Part::T3, Part::T2, Part::Br1] {
                assert_eq!(zip_input(&dir, fallback).unwrap(), (want, path.clone()));
            }
        }
        // The PAL disc uses a MODE2 data track, with the volume descriptor
        // after a 24-byte sector header. The sheet stays the converter input.
        let cue = dir.join("disc.cue");
        let mut track = vec![0; 18 * 2352];
        let sector = &mut track[16 * 2352..];
        sector[15] = 2;
        sector[24..31].copy_from_slice(b"\x01CD001\x01");
        sector[32..96].copy_from_slice(format!("{:<32}{:<32}", "PLAYSTATION", "BLOODY_ROAR_3").as_bytes());
        std::fs::write(dir.join("data.bin"), track).unwrap();
        std::fs::write(&cue, b"FILE \"data.bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\n").unwrap();
        assert_eq!(zip_input(&dir, Part::Cs).unwrap(), (Part::Br3, cue.clone()));
        std::fs::remove_file(cue).unwrap();
        std::fs::remove_file(dir.join("data.bin")).unwrap();
        std::fs::write(&path, b"unrecognized").unwrap();
        assert_eq!(zip_input(&dir, Part::T2).unwrap(), (Part::T2, path));
        assert_eq!(zip_input(&dir, Part::Cs).unwrap(), (Part::Cs, dir.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_disc_image_in_a_copied_folder() {
        let dir = std::env::temp_dir().join(format!("ok_dataui_input_{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        assert!(input_in(&dir, Part::T3).is_err());
        std::fs::write(dir.join("sub/game.chd"), vec![0u8; 10]).unwrap();
        assert_eq!(input_in(&dir, Part::T2).unwrap(), dir.join("sub/game.chd"), "in a sub-folder");
        std::fs::write(dir.join("other.BIN"), vec![0u8; 5]).unwrap();
        std::fs::write(dir.join("big.bin"), vec![0u8; 9]).unwrap();
        assert_eq!(input_in(&dir, Part::T2).unwrap(), dir.join("big.bin"), "the folder's own, the largest");
        std::fs::write(dir.join("Game (Track 1).bin"), vec![0u8; 1]).unwrap();
        assert_eq!(input_in(&dir, Part::T3).unwrap(), dir.join("Game (Track 1).bin"), "track 1 first");
        std::fs::write(dir.join("Game.cue"), b"FILE").unwrap();
        assert_eq!(input_in(&dir, Part::T3).unwrap(), dir.join("Game.cue"), "the sheet first");
        assert_eq!(input_in(&dir, Part::Cs).unwrap(), dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
