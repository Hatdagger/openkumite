//! On native platforms, Game data converts the player's own copies into a shared asset folder (`ROOT`).
//! Tekken 3 uses `ROOT/manifest.json` and stores its files directly in `ROOT`. Other packs live alongside it.
//!
//! ```text
//! ROOT/packs/t2/       the Tekken 2 pack (ok_tekken2_converter: its disc alone)
//! ROOT/packs/cs/       the Counter-Strike pack (ok_hl_cs_converter: the game folder alone)
//! ROOT/packs/t3arcade/ the Tekken 3 arcade pack (ok_tekken3_arcade_converter: the ROM set alone); not installed, its
//!                      `assets/arcade/` stages are read as they are
//! ROOT/extras/         the packs installed: the files they add to or change in the Tekken 3 pack, and manifest.json
//! ROOT/packs/ttt/      the Tekken Tag Tournament pack (ok_tekken_tag_converter: its disc alone); not installed, a
//!                      game of its own: its `assets/` the game root when it is the main game ([`game`])
//! ROOT/packs/ttt/extras/ what the Tekken 3 pack brings to Tekken Tag Tournament ([`install_ttt`]), and manifest.json
//! ROOT/packs/t4/       the Tekken 4 pack (ok_tekken4_converter: its disc alone); not installed, its `assets/` arenas
//!                      and pictures read as they are by Tekken Tag Tournament
//! ROOT/packs/vf4/      the Virtua Fighter 4 Evolution pack (ok_vf4_converter: its disc alone); a game of its own, its
//!                      `assets/` the game root when it is the main game, with no layers
//! ROOT/packs/br1/      Bloody Roar fighters and stages, shared by both PS1 entries
//! ROOT/packs/br2/      Bloody Roar 2, the required base for either PS1 entry
//! ROOT/packs/tobal2/   Tobal 2 starter roster and menu pack
//! ROOT/packs/br3/      Bloody Roar 3, independent of the PS1 entries
//! ```
//!
//! The game reads the layers ([`activate`]: kumite_fs): a file of ROOT from `extras/`, else a pack's `assets/` (the
//! Tekken 2 pack's music and endings), else ROOT. So the extras' manifest.json is the one the game reads: the Tekken
//! 3 pack's, with the packs and the fingerprint of the whole (online play compares it), and what it was installed
//! from (`installed`: the Tekken 3 pack's fingerprint and the packs' sources); when that changes, the packs are
//! installed again. The fingerprint covers characters/, stages/ and gamedata/ only, so packs/ and extras/ are no
//! part of the Tekken 3 pack's own. With Tekken Tag Tournament the main game, its game root's layers are its extras,
//! then the arcade pack's and the Tekken 4 pack's `assets/` ([`ttt_layers`]).

use anyhow::{bail, Context, Result};
use kumite_catalog::{Decision, Inventory};
pub use kumite_catalog::{Game, Part};
use kumite_game::bloody_roar;
use kumite_packs::Pack;
use ok_converter_common::disc::Disc;
use ok_converter_common::io::{Ctx, DiscFile, StdFs, Vfs};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const PACKS: &str = "packs";
pub const EXTRAS: &str = "extras";

/// The part's folder (Tekken 3: ROOT).
pub fn dir(part: Part, root: &Path) -> PathBuf {
    match part {
        Part::T3 => root.to_path_buf(),
        p => root.join(PACKS).join(p.kind()),
    }
}

/// The main game's root: Tekken 3's is ROOT, Tekken Tag Tournament's its pack's `assets/`.
pub fn game_root(root: &Path, game: Game) -> PathBuf {
    match game {
        Game::T3 => root.to_path_buf(),
        Game::Br1 | Game::Br2 => dir(Part::Br2, root),
        Game::Br3 => dir(Part::Br3, root),
        Game::Tobal2 => dir(Part::Tobal2, root),
        Game::Sc2 => dir(Part::Sc2, root),
        Game::Sc1 => dir(Part::Sc1, root),
        Game::Ttt | Game::T4 => dir(Part::Ttt, root).join(kumite_packs::ASSETS),
        Game::Vf4 => dir(Part::Vf4, root).join(kumite_packs::ASSETS),
        Game::Doa2 => dir(Part::Doa2, root).join(kumite_packs::ASSETS),
    }
}

/// The main game, as the player chose it (the save's `openkumite_game`; none: Tekken 3).
pub fn game() -> Game {
    Game::saved(crate::save::main_game().as_deref())
}

/// What the game data's parts are now.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// Each part's manifest (None: not converted; an older format's plays, `Part::outdated`).
    pub manifests: kumite_packs::Manifests,
    pub inventory: Inventory,
    pub game: Game,
}

/// Use the same validation for an installed pack and a replacement before committing it.
fn checked_manifest(p: Part, path: &Path) -> Option<Value> {
    let manifest = p.manifest(&StdFs(path.to_owned()))?;
    match p {
        Part::Br1 if !bloody_roar::assets::manifest::check_dir_br1(path).usable() => None,
        Part::Br2 if !bloody_roar::assets::manifest::check_dir(path).usable() => None,
        Part::Br3 if !bloody_roar::assets::br3::check_dir(path).0.usable() => None,
        _ => Some(manifest),
    }
}

impl State {
    pub fn of(root: &Path, game: Game) -> Self {
        let mut inventory = Inventory::default();
        let mut m = |p| {
            let path = dir(p, root);
            let manifest = checked_manifest(p, &path);
            inventory.set(p, kumite_packs::pack_state(p, &StdFs(path), manifest.as_ref()));
            manifest
        };
        let manifests = kumite_packs::Manifests {
            t3: m(Part::T3),
            t2: m(Part::T2),
            cs: m(Part::Cs),
            arcade: m(Part::Arcade),
            ttt: m(Part::Ttt),
            t4: m(Part::T4),
            vf4: m(Part::Vf4),
            doa2: m(Part::Doa2),
            tobal2: m(Part::Tobal2),
            sc2: m(Part::Sc2),
            sc1: m(Part::Sc1),
            br1: m(Part::Br1),
            br2: m(Part::Br2),
            br3: m(Part::Br3),
        };
        inventory.installed = manifests.installed(&StdFs(root.join(EXTRAS)));
        inventory.ttt_installed = kumite_packs::ttt_installed(&StdFs(game_root(root, Game::Ttt)), &StdFs(root.to_path_buf()), &StdFs(dir(Part::Ttt, root).join(EXTRAS)));
        Self { manifests, game, inventory }
    }

    pub fn get(&self, part: Part) -> Option<&Value> {
        self.manifests.get(part)
    }

    pub fn has_packs(&self) -> bool {
        self.manifests.has_packs()
    }

    pub fn playable(&self) -> bool {
        self.inventory.resolve(self.game).playable()
    }

    pub fn ready(&self) -> bool {
        self.inventory.resolve(self.game) == Decision::Ready
    }
}

/// The layers the game reads over ROOT, the first first: the extras, then the packs' own files.
fn layers(root: &Path, state: &State) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if state.has_packs() {
        out.push(root.join(EXTRAS));
    }
    for part in Part::LAYERED {
        let assets = dir(part, root).join(kumite_packs::ASSETS);
        if state.get(part).is_some() && assets.is_dir() {
            out.push(assets);
        }
    }
    out
}

/// Tekken Tag Tournament's layers over its game root, the first first: its extras (installed on the games' data as
/// they are now), then the arcade pack's and the Tekken 4 pack's own files.
fn ttt_layers(root: &Path, state: &State) -> Vec<PathBuf> {
    let extras = dir(Part::Ttt, root).join(EXTRAS);
    let own = |p: Part| (dir(p, root).join(kumite_packs::ASSETS), state.get(p).is_some() && dir(p, root).join(kumite_packs::ASSETS).is_dir());
    [(extras, state.inventory.ttt_installed), own(Part::Arcade), own(Part::T4)].into_iter().filter_map(|(p, there)| there.then_some(p)).collect()
}

/// The game reads the main game's layers from now on (Tekken 3: none while the packs are not installed).
pub fn activate(root: &Path) -> State {
    activate_game(root, game())
}

/// [`activate`] for `game` rather than the main game (Cross-fight Arcade's ending: the champion's own game).
pub fn activate_game(root: &Path, game: Game) -> State {
    let state = State::of(root, game);
    let layers = match state.game {
        Game::T3 if state.inventory.installed => layers(root, &state),
        Game::T3 => Vec::new(),
        Game::Ttt | Game::T4 => ttt_layers(root, &state),
        Game::Vf4 | Game::Sc2 | Game::Sc1 | Game::Tobal2 | Game::Doa2 | Game::Br1 | Game::Br2 | Game::Br3 => Vec::new(),
    };
    kumite_fs::set_layers(&game_root(root, state.game), layers);
    state
}

/// A job of the Game data screen.
#[derive(Clone, Debug)]
pub enum Job {
    /// Convert a part from the player's copy: a disc image in any format ok_converter_common reads (Tekken 3, Tekken 2:
    /// .cue, .bin, .iso, .chd, .ccd, .mds, .ecm, .pbp; the files it names beside it; or an archive of them, .zip, .7z,
    /// .tar, .gz, .xz, .zst: unpacked into a temporary file in ROOT while it converts) or the Half-Life folder
    /// (Counter-Strike), the parts of `Part::optional` named left out; then the packs installed again.
    Convert(Part, PathBuf, Vec<String>),
    /// Remove a pack (or the Tekken 3 pack's files); the rest installed again.
    Remove(Part),
    /// Remove a part of `Part::optional` from a converted pack (`Part::strip`); nothing is installed again.
    Strip(Part, String),
    /// Install the packs (into the extras) as they are.
    Install,
}

/// The message of a job stopped by its cancel flag.
pub const CANCELLED: &str = "cancelled";

/// A `Vfs` that stops working once `cancel` is set: the converter writing into it stops at its next read or write
/// (cancelling a job, the Game data screen's CANCEL).
pub struct Cancellable<'a> {
    pub inner: &'a dyn Vfs,
    pub cancel: &'a AtomicBool,
}

impl Cancellable<'_> {
    fn go(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            bail!(CANCELLED);
        }
        Ok(())
    }
}

impl Vfs for Cancellable<'_> {
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        self.go()?;
        self.inner.read(path)
    }
    fn write(&self, path: &str, data: &[u8]) -> Result<()> {
        self.go()?;
        self.inner.write(path, data)
    }
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }
    fn list(&self, dir: &str) -> Result<Vec<ok_converter_common::io::Entry>> {
        self.go()?;
        self.inner.list(dir)
    }
    fn remove_all(&self, path: &str) -> Result<()> {
        self.go()?;
        self.inner.remove_all(path)
    }
    fn done(&self) -> Option<Vec<String>> {
        self.inner.done()
    }
    fn checkpoint(&self, done: &[String]) -> Result<()> {
        self.inner.checkpoint(done)
    }
}

/// Whether an error is a job's cancelling.
pub fn is_cancelled(e: &anyhow::Error) -> bool {
    e.chain().any(|c| c.to_string() == CANCELLED)
}

/// Runs `job` on the game data in `root`, its progress in `log` (one line at a time); `cancel` set stops it at its
/// next read or write ([`CANCELLED`]): Tekken 3 goes on from its last finished step next time, a pack cut off is
/// removed.
pub fn run(root: &Path, job: &Job, log: &(dyn Fn(&str) + Sync), cancel: &AtomicBool) -> Result<()> {
    std::fs::create_dir_all(root).with_context(|| format!("cannot make {}", root.display()))?;
    let jobs = std::thread::available_parallelism().map_or(1, |n| n.get());
    match job {
        Job::Convert(part, from, skip) => {
            let skip: Vec<&str> = skip.iter().map(String::as_str).collect();
            let fs = StdFs(dir(*part, root));
            let out = Cancellable { inner: &fs, cancel };
            let ctx = Ctx { out: &out, log, jobs };
            match part {
                Part::T3 => {
                    let disc = Disc::open_path_in(from, root, log)?;
                    log(&disc.summary());
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    ok_tekken3_converter::convert_all::convert_resumable(&ctx, disc.data()?, disc.audio(2).map(|t| t as &dyn DiscFile), &skip, &now)?;
                }
                // (a pack cut off is no pack: removed, the one before with it)
                Part::T2 => {
                    let disc = Disc::open_path_in(from, root, log)?;
                    log(&disc.summary());
                    let cdda = [2, 3].map(|n| disc.audio(n).map(|t| Box::new(t.clone()) as Box<dyn DiscFile>));
                    ok_tekken2_converter::pack::convert(&ctx, disc.data()?, &cdda, &skip).inspect_err(|_| drop(remove(&dir(Part::T2, root))))?;
                }
                Part::Cs => {
                    let (game, _) = ok_hl_cs_converter::game::game_root(from)?;
                    ok_hl_cs_converter::pack::convert(&ctx, &StdFs(game)).inspect_err(|_| drop(remove(&dir(Part::Cs, root))))?;
                }
                // (the ROM set: MAME's .zip, or the folder of its files)
                Part::Arcade => {
                    use ok_tekken3_arcade_converter::roms::{FolderRoms, RomSet, ZipRoms};
                    let folder = StdFs(from.clone());
                    let roms: Box<dyn RomSet + '_> =
                        if from.is_dir() { Box::new(FolderRoms(&folder)) } else { Box::new(ZipRoms::new(std::fs::File::open(from).with_context(|| format!("cannot open {}", from.display()))?)?) };
                    ok_tekken3_arcade_converter::pack::convert(&ctx, roms.as_ref()).inspect_err(|_| drop(remove(&dir(Part::Arcade, root))))?;
                }
                Part::Ttt => {
                    let disc = Disc::open_path_in(from, root, log)?;
                    log(&disc.summary());
                    ok_tekken_tag_converter::pack::convert(&ctx, disc.data()?, false, &skip).inspect_err(|_| drop(remove(&dir(Part::Ttt, root))))?;
                }
                Part::T4 => {
                    let disc = Disc::open_path_in(from, root, log)?;
                    log(&disc.summary());
                    ok_tekken4_converter::pack::convert(&ctx, disc.data()?, &skip).inspect_err(|_| drop(remove(&dir(Part::T4, root))))?;
                }
                // (its own disc reading: an image, an archive of one or a folder of its files)
                Part::Sc2 | Part::Sc1 | Part::Tobal2 | Part::Br1 | Part::Br2 | Part::Br3 => {
                    let name = from.file_name().and_then(|n| n.to_str()).context("Select a disc image")?;
                    let parent = from.parent().context("Missing disc directory")?;
                    let staging = dir(*part, root).with_extension("part");
                    let previous = dir(*part, root).with_extension("old");
                    let dest = dir(*part, root);
                    if !dest.exists() && previous.exists() {
                        std::fs::rename(&previous, &dest)?;
                    }
                    remove(&staging)?;
                    let temp = StdFs(staging.clone());
                    let writer = Cancellable { inner: &temp, cancel };
                    let ctx = Ctx { out: &writer, log, jobs };
                    let result = if *part == Part::Sc2 {
                        Disc::open_path_in(from, root, log).and_then(|disc| kumite_packs::soulcalibur2::convert(&disc, &writer, log))
                    } else if *part == Part::Sc1 {
                        Disc::open_path_in(from, root, log).and_then(|disc| kumite_packs::soulcalibur1::convert(&disc, &writer, log))
                    } else if *part == Part::Tobal2 {
                        Disc::open_path_in(from, root, log).and_then(|disc| kumite_packs::tobal2::convert(&disc, &writer, log))
                    } else {
                        kumite_br_packs::convert(
                            &ctx,
                            part.kind(),
                            &ok_converter_common::disc::StdFolder(parent.to_owned()),
                            name,
                            || Ok(std::sync::Arc::new(ok_converter_common::disc::TempStore::new(root)?)),
                            || cancel.load(Ordering::Relaxed),
                        )
                    };
                    if cancel.load(Ordering::Relaxed) {
                        remove(&staging)?;
                        bail!(CANCELLED)
                    }
                    result.inspect_err(|_| drop(remove(&staging)))?;
                    if checked_manifest(*part, &staging).is_none() {
                        remove(&staging)?;
                        bail!("The disc produced an incomplete or incompatible pack");
                    }
                    remove(&previous)?;
                    if dest.exists() {
                        std::fs::rename(&dest, &previous)?;
                    }
                    if let Err(e) = std::fs::rename(&staging, &dest) {
                        if previous.exists() {
                            std::fs::rename(&previous, &dest)?;
                        }
                        return Err(e.into());
                    }
                    remove(&previous)?;
                }
                Part::Vf4 => ok_vf4_converter::pack::convert(&ctx, from).inspect_err(|_| drop(remove(&dir(Part::Vf4, root))))?,
                // (its own disc reading, as Virtua Fighter 4's; shortcut: doa2conv's pack has no cancel, it runs to its end)
                Part::Doa2 => ok_doa2_converter::pack::convert(from, &dir(Part::Doa2, root), log).inspect_err(|_| drop(remove(&dir(Part::Doa2, root))))?,
            }
        }
        Job::Remove(Part::T3) => {
            // (the Tekken 3 pack's files; packs/ stays, the extras go: they need it)
            for dir in ["characters", "stages", "gamedata", "pictures", "audio", "video", EXTRAS, "manifest.json"] {
                remove(&root.join(dir))?;
            }
        }
        Job::Remove(part) => remove(&dir(*part, root))?,
        Job::Strip(part, what) => return part.strip(&StdFs(dir(*part, root)), what),
        Job::Install => {}
    }
    // (Tekken Tag Tournament's extras follow either game's pack)
    if matches!(job, Job::Convert(Part::T3 | Part::Ttt, ..) | Job::Remove(Part::T3 | Part::Ttt) | Job::Install) {
        install_ttt(root, log, cancel)?;
    }
    // (the arcade, Tekken Tag Tournament, Tekken 4, Virtua Fighter 4 and Dead or Alive 2 packs are not installed: nothing of the extras changes with them)
    if matches!(
        job,
        Job::Convert(Part::Arcade | Part::Ttt | Part::T4 | Part::Vf4 | Part::Sc2 | Part::Sc1 | Part::Tobal2 | Part::Doa2 | Part::Br1 | Part::Br2 | Part::Br3, ..)
            | Job::Remove(Part::Arcade | Part::Ttt | Part::T4 | Part::Vf4 | Part::Sc2 | Part::Sc1 | Part::Tobal2 | Part::Doa2 | Part::Br1 | Part::Br2 | Part::Br3)
    ) {
        return Ok(());
    }
    install(root, log, cancel)
}

/// Installs the packs there are into the extras (made anew), with the whole's manifest; nothing when there is no
/// Tekken 3 pack or no other. Cancelled, the extras are left as they are: installed again next time.
pub fn install(root: &Path, log: &(dyn Fn(&str) + Sync), cancel: &AtomicBool) -> Result<()> {
    let packs: Vec<(Part, StdFs)> = Part::PACKS.into_iter().map(|p| (p, StdFs(dir(p, root)))).collect();
    let packs: Vec<(Part, &dyn Vfs)> = packs.iter().map(|(p, fs)| (*p, fs as &dyn Vfs)).collect();
    let extras = StdFs(root.join(EXTRAS));
    kumite_packs::install(&StdFs(root.to_path_buf()), &packs, &Cancellable { inner: &extras, cancel }, log)
}

/// Installs Tekken Tag Tournament's extras (made anew): what the Tekken 3 pack brings to it, with the whole's
/// manifest; nothing without its game root.
pub fn install_ttt(root: &Path, log: &(dyn Fn(&str) + Sync), cancel: &AtomicBool) -> Result<()> {
    let extras = StdFs(dir(Part::Ttt, root).join(EXTRAS));
    kumite_packs::install_ttt(&StdFs(game_root(root, Game::Ttt)), &StdFs(root.to_path_buf()), &Cancellable { inner: &extras, cancel }, log)
}

fn remove(path: &Path) -> Result<()> {
    let r = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    match r {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("cannot remove {}", path.display())),
        _ => Ok(()),
    }
}

/// The bytes of the files under `dir`.
pub fn size_of(dir: &Path) -> u64 {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| if e.path().is_dir() { size_of(&e.path()) } else { e.metadata().map_or(0, |m| m.len()) }).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kumite_game::tekken;

    #[test]
    fn bloody_roar_game_dependencies() {
        for mask in 0..8 {
            let mut state = State::default();
            for (part, bit) in [(Part::Br1, 1), (Part::Br2, 2), (Part::Br3, 4)] {
                if mask & bit != 0 {
                    state.inventory.set(part, kumite_catalog::PackState::Available);
                }
            }
            for (game, required) in [(Game::Br1, 3), (Game::Br2, 2), (Game::Br3, 4)] {
                state.game = game;
                assert_eq!(state.ready(), mask & required == required, "{game:?} mask {mask}");
            }
        }
    }

    #[test]
    fn br3_rejects_wrong_disc_without_replacing_a_pack() {
        let root = std::env::temp_dir().join(format!("ok_br_reject_{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let dest = dir(Part::Br3, &root);
        std::fs::create_dir_all(&dest).unwrap();
        let original = dest.join("manifest.json");
        std::fs::write(&original, b"previous").unwrap();
        let bad = root.join("invalid.bin");
        std::fs::write(&bad, b"invalid").unwrap();
        let path = std::env::var_os("OPENKUMITE_BR3_WRONG_DISC").map(PathBuf::from);
        let result = run(&root, &Job::Convert(Part::Br3, path.clone().unwrap_or(bad), vec![]), &|_| {}, &AtomicBool::new(false));
        let err = result.unwrap_err();
        if path.is_some() {
            assert!(err.to_string().contains("SLUS-20212") && err.to_string().contains("SLES-50203"), "{err}");
        }
        assert_eq!(std::fs::read(original).unwrap(), b"previous");
        assert!(!dest.with_extension("part").exists());
        assert!(!dest.with_extension("old").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Opt in with the paths to the player's original images. Never write into a supplied install.
    #[test]
    fn bloody_roar_disc_conversion() {
        let base = std::env::var_os("OPENKUMITE_BR_TEST_ROOT").map(PathBuf::from);
        let root = base.clone().unwrap_or_else(std::env::temp_dir).join(format!("ok_br_{}", std::process::id()));
        let mut have = Vec::new();
        for (key, part) in [("OPENKUMITE_BR1_DISC", Part::Br1), ("OPENKUMITE_BR2_DISC", Part::Br2), ("OPENKUMITE_BR3_DISC", Part::Br3)] {
            let Some(path) = std::env::var_os(key) else { continue };
            if have.is_empty() {
                assert!(!root.exists());
            }
            run(&root, &Job::Convert(part, path.into(), vec![]), &|s| eprintln!("{s}"), &AtomicBool::new(false)).unwrap();
            assert!(State::of(&root, Game::Br2).get(part).is_some());
            have.push(part);
        }
        if have.is_empty() {
            return;
        }
        assert_eq!(State::of(&root, Game::Br1).ready(), have.contains(&Part::Br1) && have.contains(&Part::Br2));
        assert_eq!(State::of(&root, Game::Br2).ready(), have.contains(&Part::Br2));
        assert_eq!(State::of(&root, Game::Br3).ready(), have.contains(&Part::Br3));
        if base.is_none() {
            std::fs::remove_dir_all(root).unwrap()
        } else {
            eprintln!("Converted test packs at {}", root.display());
        }
    }

    #[test]
    #[ignore = "needs OK_SC2_DISC"]
    fn soulcalibur2_disc_to_playable_session() -> Result<()> {
        let disc = std::env::var_os("OK_SC2_DISC").context("set OK_SC2_DISC")?;
        let root = std::env::temp_dir().join(format!("ok_sc2_{}", std::process::id()));
        std::fs::create_dir(&root)?;
        let result = (|| -> Result<()> {
            run(&root, &Job::Convert(Part::Sc2, disc.into(), vec![]), &|s| eprintln!("{s}"), &AtomicBool::new(false))?;
            let game = Game::Sc2;
            anyhow::ensure!(State::of(&root, game).ready(), "failed to install standalone pack");
            let dir = game_root(&root, game);
            let mut fight = kumite_game::soulcalibur2::Fight::load(&dir, [13, 15])?;
            for _ in 0..900 {
                let inputs = [fight.cpu(0), fight.cpu(1)];
                fight.step(inputs);
            }
            anyhow::ensure!(fight.actors.iter().any(|p| p.life < kumite_game::soulcalibur2::LIFE) || fight.wins != [0, 0], "no contacts");
            std::fs::remove_file(dir.join("olk/4-74.bin"))?;
            anyhow::ensure!(!State::of(&root, game).ready(), "missing motion bank was accepted");
            Ok(())
        })();
        std::fs::remove_dir_all(&root)?;
        result
    }

    /// An installed Dead or Alive 2 pack is found and starts locally, and its converter writes the format the
    /// engine reads.
    #[test]
    #[ignore = "needs OK_TOBAL2_CUE"]
    fn tobal2_disc_to_playable_session() -> Result<()> {
        let disc = std::env::var_os("OK_TOBAL2_CUE").context("set OK_TOBAL2_CUE")?;
        let tmp = std::env::temp_dir().join(format!("ok_tobal2_{}", std::process::id()));
        let base = std::env::var_os("OK_TOBAL2_TEST_DIR").map(PathBuf::from);
        let root = base.as_ref().unwrap_or(&tmp);
        std::fs::create_dir(root)?;
        run(root, &Job::Convert(Part::Tobal2, disc.into(), vec![]), &|s| eprintln!("{s}"), &AtomicBool::new(false))?;
        let selected = Game::Tobal2;
        assert!(State::of(root, selected).ready());
        let dir = game_root(root, selected);
        let mut fight = kumite_game::tobal2::fight::Fight::load(&dir)?;
        for _ in 0..3600 {
            fight.step([fight.cpu(0), fight.cpu(1)]);
            if fight.ended > 0 {
                break;
            }
        }
        assert!(fight.hits.iter().all(|&n| n > 0));
        assert!(fight.ended > 0);
        // Check both split keyboard layouts, through the same mapping the
        // host uses. Release each attack immediately so it fires only once.
        use winit::keyboard::KeyCode::{ArrowLeft, KeyD, KeyG, Numpad5};
        let controls = crate::controls::Controls::default();
        for (side, key) in [KeyG, Numpad5].into_iter().enumerate() {
            let mut fight = kumite_game::tobal2::fight::Fight::load(&dir)?;
            for _ in 0..22 {
                fight.step(controls.keyboard_pads(true, |k| matches!(k, KeyD | ArrowLeft)));
            }
            fight.step(controls.keyboard_pads(true, |k| k == key));
            for _ in 0..30 {
                fight.step(Default::default());
            }
            assert_eq!(fight.hits[side], 1);
            assert_eq!(fight.hits[1 - side], 0);
        }
        if base.is_none() {
            std::fs::remove_dir_all(root)?;
        }
        Ok(())
    }

    #[test]
    fn doa2_pack_is_found_and_started() {
        let root = std::env::temp_dir().join(format!("ok_doa2_found_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(game_root(&root, Game::Doa2)).unwrap();
        std::fs::write(dir(Part::Doa2, &root).join("manifest.json"), r#"{"pack":"doa2","format":1,"fighters":[],"stages":[]}"#).unwrap();
        let state = State::of(&root, Game::Doa2);
        assert!(state.get(Part::Doa2).is_some() && state.playable());
        assert_eq!(ok_doa2_converter::pack::FORMAT, kumite_game::dead_or_alive::doa2::FORMAT);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn vf4_is_standalone_without_tekken_data() {
        let root = std::env::temp_dir().join(format!("ok_vf4_standalone_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(dir(Part::Vf4, &root)).unwrap();
        std::fs::write(dir(Part::Vf4, &root).join("manifest.json"), r#"{"pack":"vf4","format":6,"fingerprint":"vf4-only"}"#).unwrap();
        assert!(!State::of(&root, Game::Vf4).ready(), "a manifest without runtime assets cannot launch");
        std::fs::create_dir_all(game_root(&root, Game::Vf4)).unwrap();
        assert!(!State::of(&root, Game::Vf4).ready(), "an empty assets directory is incomplete");
        let gameplay = game_root(&root, Game::Vf4).join("gameplay");
        std::fs::create_dir(&gameplay).unwrap();
        std::fs::write(gameplay.join("reactions.json"), "{}").unwrap();
        let state = State::of(&root, Game::Vf4);
        assert!(state.ready());
        assert!(state.manifests.t3.is_none() && state.manifests.ttt.is_none());
        assert!(!State::of(&root, Game::T3).ready());
        assert!(!State::of(&root, Game::Ttt).ready());
        assert!(!root.join(EXTRAS).exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn no_packs_no_layers_and_nothing_to_install() {
        let dir = std::env::temp_dir().join(format!("ok_packs_none_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = State::of(&dir, Game::T3);
        assert!(s.get(Part::T3).is_none() && !s.has_packs() && s.inventory.installed && !s.playable());
        assert!(layers(&dir, &s).is_empty());
        install(&dir, &|_| {}, &AtomicBool::new(false)).unwrap();
        assert!(!dir.join(EXTRAS).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Tekken 3 alone: playable, no layers, as before Tekken Tag Tournament; its pack beside changes neither, and as
    /// the main game it plays once it has its assets/.
    #[test]
    fn tekken_3_alone_and_tekken_tag_beside_it() {
        let root = std::env::temp_dir().join(format!("ok_packs_t3_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(dir(Part::Ttt, &root)).unwrap();
        std::fs::write(root.join("manifest.json"), format!("{{\"format\": {}, \"fingerprint\": \"x\"}}", ok_tekken3_converter::convert_all::FORMAT)).unwrap();
        let t3 = State::of(&root, Game::T3);
        assert!(t3.playable() && t3.inventory.installed && !t3.has_packs() && layers(&root, &t3).is_empty() && t3.get(Part::Ttt).is_none());
        let manifest = serde_json::json!({"pack": "ttt", "format": ok_tekken_tag_converter::pack::FORMAT});
        std::fs::write(dir(Part::Ttt, &root).join("manifest.json"), manifest.to_string()).unwrap();
        let both = State::of(&root, Game::T3);
        assert!(both.playable() && both.inventory.installed && layers(&root, &both).is_empty() && both.get(Part::Ttt).is_some());
        assert!(!State::of(&root, Game::Ttt).playable());
        std::fs::create_dir_all(game_root(&root, Game::Ttt)).unwrap();
        assert_eq!(State::of(&root, Game::Ttt).inventory.resolve(Game::Ttt), Decision::Repair(Part::Ttt));
        assert_eq!(game_root(&root, Game::T3), root);
        assert_eq!(game_root(&root, Game::Ttt), root.join("packs/ttt/assets"));
        // Tekken Tag's extras with no Tekken 3 slice: the manifest alone, its fingerprint Tekken Tag's; a layer until
        // the Tekken 3 pack changes; Tekken 3's layers as they were
        let extras = dir(Part::Ttt, &root).join(EXTRAS);
        assert!(ttt_layers(&root, &State::of(&root, Game::Ttt)).is_empty());
        std::fs::write(game_root(&root, Game::Ttt).join("manifest.json"), r#"{"game": "ttt", "format": 8, "fingerprint": "t"}"#).unwrap();
        assert!(State::of(&root, Game::Ttt).playable());
        run(&root, &Job::Install, &|_| {}, &AtomicBool::new(false)).unwrap();
        let names: Vec<_> = std::fs::read_dir(&extras).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["manifest.json"]);
        assert_eq!(kumite_assets::Assets::new(&extras).unwrap().fingerprint(), "t");
        assert_eq!(ttt_layers(&root, &State::of(&root, Game::Ttt)), vec![extras.clone()]);
        assert!(layers(&root, &State::of(&root, Game::T3)).is_empty() && !root.join(EXTRAS).exists());
        std::fs::write(root.join("manifest.json"), format!("{{\"format\": {}, \"fingerprint\": \"y\"}}", ok_tekken3_converter::convert_all::FORMAT)).unwrap();
        assert!(ttt_layers(&root, &State::of(&root, Game::Ttt)).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Packs of an older converter's format play as they are (#177 took Tekken 3's for none: Tekken Tag lost its
    /// Tekken 3 slice), and Tekken Tag's extras made before are installed again first.
    #[test]
    fn older_packs_still_play() {
        let root = std::env::temp_dir().join(format!("ok_packs_older_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(game_root(&root, Game::Ttt)).unwrap();
        std::fs::write(root.join("manifest.json"), format!("{{\"format\": {}, \"fingerprint\": \"x\"}}", Part::T3.full_from() - 1)).unwrap();
        std::fs::write(dir(Part::Ttt, &root).join("manifest.json"), serde_json::json!({"pack": "ttt", "format": Part::Ttt.format() - 1}).to_string()).unwrap();
        std::fs::write(game_root(&root, Game::Ttt).join("manifest.json"), r#"{"game": "ttt", "format": 8, "fingerprint": "t"}"#).unwrap();
        let (t3, ttt) = (State::of(&root, Game::T3), State::of(&root, Game::Ttt));
        assert!(t3.ready() && ttt.playable() && !ttt.ready());
        assert!([Part::T3, Part::Ttt].iter().all(|p| t3.get(*p).is_some_and(|m| p.outdated(m))));
        run(&root, &Job::Install, &|_| {}, &AtomicBool::new(false)).unwrap();
        assert!(State::of(&root, Game::Ttt).ready());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The main game kept and read back; Tekken 3's is no item at all, and its save the file it always was.
    #[test]
    fn the_main_game_round_trips() {
        let _game = crate::save::GAME_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!((game(), crate::save::file()), (Game::T3, crate::save::FILE));
        crate::save::set_main_game(Part::Ttt.kind());
        assert_eq!((game(), crate::save::file()), (Game::Ttt, "openkumite_save_ttt.json"));
        crate::save::set_main_game(Part::T3.kind());
        assert_eq!((game(), crate::save::file()), (Game::T3, crate::save::FILE));
        assert!(!crate::save::save_dir().join("openkumite_game").exists());
    }

    /// The Tekken 4 pack converted into packs/t4/ with `T4_DISC` (its disc image): found, nothing installed with it,
    /// its assets/ a layer of Tekken Tag's; every versus arena a stage with its walls round its start, its select
    /// pictures and its music; a fight on one (Tekken 3's fighters, with `OPENKUMITE_ASSETS`) stays inside them.
    #[test]
    fn the_tekken4_pack_lands_in_its_folder_and_its_arenas_hold_a_fight() {
        let Ok(disc) = std::env::var("T4_DISC") else {
            eprintln!("T4_DISC is not set: skipped");
            return;
        };
        let root = std::env::temp_dir().join(format!("ok_packs_t4_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        run(&root, &Job::Convert(Part::T4, disc.into(), Vec::new()), &|_| {}, &AtomicBool::new(false)).unwrap();
        let state = State::of(&root, Game::Ttt);
        assert!(state.get(Part::T4).is_some() && !root.join(EXTRAS).exists());
        let assets = dir(Part::T4, &root).join(kumite_packs::ASSETS);
        assert_eq!(ttt_layers(&root, &state), vec![assets.clone()]);
        assert!(size_of(&dir(Part::T4, &root)) <= crate::dataui::needed(Part::T4, Path::new("t4.iso")));
        let manifest: Value = serde_json::from_slice(&std::fs::read(dir(Part::T4, &root).join("manifest.json")).unwrap()).unwrap();
        let stages = manifest["stages"].as_array().unwrap();
        assert_eq!(stages.len(), 12);
        let mut walls = vec![];
        for s in stages {
            let st = kumite_assets::Stage::load(&assets.join(s["file"].as_str().unwrap())).unwrap();
            let w = st.walls.unwrap_or_else(|| panic!("{}: no walls", s["name"]));
            assert!(!st.t4_walls.is_empty(), "{}: no Tekken 4 walls", s["name"]);
            let w = kumite_sim::Walls { origin: w.origin, cell: w.cell, size: w.size, rows: w.rows, segments: st.t4_walls };
            // (the start free, 60 m off blocked)
            assert!(!w.blocked(glam::Vec3::ZERO) && w.blocked(glam::Vec3::new(0.0, 0.0, 60_000.0)), "{}", s["name"]);
            for f in s["pictures"].as_array().unwrap().iter().chain([&s["name_picture"], &s["music"]]) {
                assert!(assets.join(f.as_str().unwrap()).is_file(), "{f}");
            }
            walls.push(w);
        }
        std::fs::remove_dir_all(&root).unwrap();
        // a fight there: P1 walks back for 20 s, the wall stops it on free floor
        let Ok(a) = kumite_assets::Assets::new(crate::test_assets()) else { return };
        for w in walls {
            let mut g = tekken::Game::load(&a, [71, 79]).unwrap();
            g.fight.walls = Some(std::sync::Arc::new(w.clone()));
            let back = tekken::parse_script("b*1200").unwrap();
            for pad in back {
                g.step([pad, kumite_sim::input::Pad::default()]);
            }
            let p = g.fight.fighters[0].root();
            assert!(!w.blocked(p) && p.x < -1500.0, "{p}");
        }
    }

    /// The Virtua Fighter 4 Evolution pack converted into packs/vf4/ with `VF4_DISC` (its disc image): found, the main
    /// game playable with it alone, nothing installed, within what the Game data screen asks for; its game root's fight
    /// sets up.
    #[test]
    fn the_vf4_pack_lands_in_its_folder_and_fights() {
        let Ok(disc) = std::env::var("VF4_DISC") else {
            eprintln!("VF4_DISC is not set: skipped");
            return;
        };
        let root = std::env::temp_dir().join(format!("ok_packs_vf4_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        run(&root, &Job::Convert(Part::Vf4, disc.into(), Vec::new()), &|_| {}, &AtomicBool::new(false)).unwrap();
        let state = State::of(&root, Game::Vf4);
        assert!(state.get(Part::Vf4).is_some() && state.ready() && !root.join(EXTRAS).exists());
        assert!(size_of(&dir(Part::Vf4, &root)) <= crate::dataui::needed(Part::Vf4, Path::new("vf4.iso")));
        kumite_game::virtua_fighter::vf4::setup(&game_root(&root, Game::Vf4), ["AKI", "LAU"], "ARE").unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The Tekken Tag Tournament pack converted into packs/ttt/ and found, nothing installed with it: with `TTT_DISC`
    /// (its disc image, any format).
    #[test]
    fn the_tekken_tag_pack_lands_in_its_folder() {
        let Ok(disc) = std::env::var("TTT_DISC") else {
            eprintln!("TTT_DISC is not set: skipped");
            return;
        };
        let root = std::env::temp_dir().join(format!("ok_packs_ttt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        run(&root, &Job::Convert(Part::Ttt, disc.into(), Vec::new()), &|_| {}, &AtomicBool::new(false)).unwrap();
        let state = State::of(&root, Game::Ttt);
        assert!(state.get(Part::Ttt).is_some() && state.get(Part::T3).is_none() && state.playable() == game_root(&root, Game::Ttt).join("manifest.json").is_file() && !root.join(EXTRAS).exists());
        assert!(dir(Part::Ttt, &root).join("manifest.json").is_file());
        // what the game plays alone, not the converter's research outputs; its extras (no Tekken 3 pack: the manifest)
        let mut names: Vec<_> = std::fs::read_dir(dir(Part::Ttt, &root)).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["assets", "extras", "manifest.json"]);
        let size = size_of(&dir(Part::Ttt, &root));
        assert!(size <= crate::dataui::TTT_PACK, "the pack ({size} bytes) outgrew its budget: the space a conversion asks for");
        let manifest = |p: PathBuf| serde_json::from_slice::<Value>(&std::fs::read(p.join("manifest.json")).unwrap()).unwrap()["fingerprint"].clone();
        assert_eq!(manifest(dir(Part::Ttt, &root).join(EXTRAS)), manifest(game_root(&root, Game::Ttt)));
        // its optional parts removed afterwards: smaller by each, the same game data, still playable and installed
        let fingerprint = manifest(game_root(&root, Game::Ttt));
        for (what, _) in Part::Ttt.optional() {
            let before = size_of(&dir(Part::Ttt, &root));
            run(&root, &Job::Strip(Part::Ttt, what.to_string()), &|_| {}, &AtomicBool::new(false)).unwrap();
            assert!(size_of(&dir(Part::Ttt, &root)) < before, "{what}");
        }
        let state = State::of(&root, Game::Ttt);
        assert!(state.playable() && state.inventory.ttt_installed && manifest(game_root(&root, Game::Ttt)) == fingerprint);
        assert_eq!(state.get(Part::Ttt).unwrap()["skipped"], serde_json::json!(Part::Ttt.optional().iter().map(|o| o.0).collect::<Vec<_>>()));
        run(&root, &Job::Remove(Part::Ttt), &|_| {}, &AtomicBool::new(false)).unwrap();
        assert!(State::of(&root, Game::Ttt).get(Part::Ttt).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The arcade pack is read as it is, no extras made: with `OK_ARCADE_ROMS` (MAME's tekken3.zip, or its folder).
    #[test]
    fn the_arcade_pack_is_a_layer_of_its_own() {
        let Ok(roms) = std::env::var("OK_ARCADE_ROMS") else {
            eprintln!("OK_ARCADE_ROMS is not set: skipped");
            return;
        };
        let root = std::env::temp_dir().join(format!("ok_packs_arcade_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        run(&root, &Job::Convert(Part::Arcade, roms.into(), Vec::new()), &|_| {}, &AtomicBool::new(false)).unwrap();
        let state = State::of(&root, Game::T3);
        assert!(state.get(Part::Arcade).is_some() && !state.has_packs() && state.inventory.installed && !root.join(EXTRAS).exists());
        assert_eq!(layers(&root, &state), vec![dir(Part::Arcade, &root).join(kumite_packs::ASSETS)]);
        // (Tekken Tag Tournament the main game: its stages too)
        assert_eq!(ttt_layers(&root, &State::of(&root, Game::Ttt)), vec![dir(Part::Arcade, &root).join(kumite_packs::ASSETS)]);
        let hidden = kumite_assets::Stage::load(&dir(Part::Arcade, &root).join("assets/arcade/hidden.glb")).unwrap();
        assert!(hidden.sky_model && !hidden.meshes.is_empty() && hidden.sky_picture.is_none(), "the hidden arena");
        assert_eq!(hidden.floor_patch, Some([2.5, 10.0]), "the hidden arena's floor");
        for n in 0..13 {
            let stage = kumite_assets::Stage::load(&dir(Part::Arcade, &root).join(format!("assets/arcade/stage_{n:02}.glb"))).unwrap();
            assert!(stage.sky_model && stage.sky_cull && !stage.sky.is_empty() && !stage.meshes.is_empty() && stage.floor_period == Some([25.0, 25.0]), "stage {n}");
            // the floor only on the 10 x 10 tiles round the fighters' midpoint, as the game draws it (0x801AA9C0): King's
            // ring ends at its ropes, not a floor on for ever beyond them
            assert_eq!(stage.floor_patch, Some([2.5, 10.0]), "stage {n}: the floor's extent");
            // (its sky's panorama: the seventh stage has none)
            assert_eq!(stage.sky_picture.is_some(), n != 6, "stage {n}");
            // what moves: the carousel, the torches' flame (16 pictures)
            let moving = |spin: bool| {
                stage
                    .sky
                    .iter()
                    .filter(|m| {
                        matches!(m.motion, Some(kumite_assets::Motion::Spin { .. })) == spin && matches!(m.motion, Some(kumite_assets::Motion::Spin { .. } | kumite_assets::Motion::Frames { .. }))
                    })
                    .count()
            };
            let expected = match n {
                3 => (1, 0),
                6 | 12 => (0, 1),
                _ => (0, 0),
            };
            assert_eq!((moving(true), moving(false)), expected, "stage {n}");
            // (the carousel is set back every 136 frames)
            let periods: Vec<_> = stage.sky.iter().filter_map(|m| if let Some(kumite_assets::Motion::Spin { period, .. }) = &m.motion { Some(*period) } else { None }).collect();
            assert_eq!(periods, if n == 3 { vec![Some(136)] } else { vec![] }, "stage {n}");
            // the helicopter, after a K.O. alone (the app's `ko`): the game's four ways a minute long each, its body
            // and its rotor on it
            let flights: std::collections::BTreeSet<_> =
                (stage.sky.iter()).filter_map(|m| if let Some(kumite_assets::Motion::Track(c)) = &m.motion { Some((c[0].name.clone(), c.len(), c[0].translations.len())) } else { None }).collect();
            let ways = (0..4).flat_map(|k| [(format!("ko_flight_{k}"), 1, 3600), (format!("ko_flight_{k}"), 2, 3600)]);
            assert_eq!(flights, if n == 11 { ways.collect() } else { Default::default() }, "stage {n}");
            // the floor lit as the arcade game lights it, by its floor table's mode: 1 a spotlight on each fighter, 2
            // one on their midpoint, 0 the far floor's fade (kumite_game::tekken::floor's tests have its spotlights' values)
            let l = stage.floor_shading.as_ref().unwrap_or_else(|| panic!("stage {n}: the floor's light"));
            assert_eq!((l.mode, l.tile), ([0, 0, 0, 2, 0, 0, 1, 0, 2, 2, 0, 0, 1][n], 2500), "stage {n}");
            // stage 4's fade as MAME's tekken3 colours it (0x801A9B80): roots (-283, -831) and (745, 561), the eye 4283
            // from their midpoint; (x, z, the vertex's SZ, colour)
            if n == 4 {
                let want = [(-12500, 2500, 14624, 78), (-5000, -7500, 12278, 92), (-5000, -2500, 10089, 106), (0, -7500, 7796, 118), (0, -2500, 5607, 126), (2500, 0, 2271, 128)];
                let depth = |x, z| want.iter().find(|w| (w.0, w.1) == (x, z)).map_or(0, |w| w.2);
                let (centre, s) = tekken::floor::shades(l, [[-283, -831], [745, 561]], [231, -135 - 4283], depth, false, false, None);
                assert_eq!(centre, [0, 0]);
                for (x, z, _, c) in want {
                    assert_eq!(s[((z / 2500 + 5) * 11 + x / 2500 + 5) as usize], c, "stage 4 at {x}, {z}");
                }
            }
        }
        run(&root, &Job::Remove(Part::Arcade), &|_| {}, &AtomicBool::new(false)).unwrap();
        assert!(State::of(&root, Game::T3).get(Part::Arcade).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The Game data screen's jobs from the player's copies to the game's view:
    /// `OK_T3_BIN=... OK_T2_BIN=... OK_CS_DIR=... OK_PACKS_ROOT=<an empty folder> OK_PACKS_FINGERPRINT=<expected fingerprint>
    /// (the disc images in any format)
    /// cargo test --release -p openkumite -- --ignored the_packs_converted_in_the_game`.
    #[test]
    #[ignore]
    fn the_packs_converted_in_the_game() {
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
        let root = PathBuf::from(var("OK_PACKS_ROOT"));
        let log = |l: &str| println!("{l}");
        for (part, from) in [(Part::T3, "OK_T3_BIN"), (Part::T2, "OK_T2_BIN"), (Part::Cs, "OK_CS_DIR")] {
            run(&root, &Job::Convert(part, var(from).into(), Vec::new()), &log, &AtomicBool::new(false)).unwrap();
        }
        let state = activate(&root);
        assert!(state.playable() && state.get(Part::T2).is_some() && state.get(Part::Cs).is_some());
        let assets = kumite_assets::Assets::new(&root).unwrap();
        assert_eq!(assets.fingerprint(), var("OK_PACKS_FINGERPRINT"));
        // the layers: a Tekken 2 fighter's model from the extras, its music from the pack, Tekken 3's own from ROOT
        assert!(kumite_fs::resolve(&root.join("characters/model_900.glb")).starts_with(root.join(EXTRAS)));
        let music = kumite_fs::resolve(&root.join("audio/music/t2_00.flac"));
        assert!(music.starts_with(super::dir(Part::T2, &root)), "{}", music.display());
        assert_eq!(kumite_fs::resolve(&root.join("characters/model_000.glb")), root.join("characters/model_000.glb"));
        // removed again: Tekken 3 alone, no layers
        run(&root, &Job::Remove(Part::T2), &log, &AtomicBool::new(false)).unwrap();
        run(&root, &Job::Remove(Part::Cs), &log, &AtomicBool::new(false)).unwrap();
        let state = activate(&root);
        assert!(state.playable() && !state.has_packs() && !root.join(EXTRAS).exists());
        assert_eq!(kumite_assets::Assets::new(&root).unwrap().fingerprint(), "faec270495bc58ba434d29b74cabef14");
    }

    /// The games converted slim (every optional part left out): installed and playable, Tekken 2's the same game data
    /// as its full pack's (online play compares it), none of the parts written; left in OK_PACKS_ROOT for headless runs
    /// (`--assets`): `OK_T3_BIN=... OK_T2_BIN=... [TTT_DISC=...] OK_PACKS_ROOT=<an empty folder> cargo test --release
    /// -p openkumite -- --ignored slim_packs`.
    #[test]
    #[ignore]
    fn slim_packs_convert_install_and_play() {
        let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
        let root = PathBuf::from(var("OK_PACKS_ROOT"));
        let log = |l: &str| println!("{l}");
        let all = |p: Part| p.optional().iter().map(|o| o.0.to_string()).collect::<Vec<_>>();
        let convert = |part: Part, from: String, skip: Vec<String>| run(&root, &Job::Convert(part, from.into(), skip), &log, &AtomicBool::new(false)).unwrap();
        convert(Part::T3, var("OK_T3_BIN"), all(Part::T3));
        convert(Part::T2, var("OK_T2_BIN"), Vec::new());
        assert!(activate(&root).inventory.installed);
        let full = kumite_assets::Assets::new(&root).unwrap().fingerprint();
        convert(Part::T2, var("OK_T2_BIN"), all(Part::T2));
        let state = activate(&root);
        assert!(state.playable() && state.inventory.installed && !state.get(Part::T3).is_some_and(|m| Part::T3.outdated(m)));
        assert_eq!(kumite_assets::Assets::new(&root).unwrap().fingerprint(), full);
        assert!(["video", "audio/music", "packs/t2/assets"].iter().all(|d| !root.join(d).exists()));
        assert_eq!(state.get(Part::T2).unwrap()["skipped"], serde_json::json!(all(Part::T2)));
        if let Ok(disc) = std::env::var("TTT_DISC") {
            convert(Part::Ttt, disc, all(Part::Ttt));
            let state = State::of(&root, Game::Ttt);
            assert!(state.playable() && state.inventory.ttt_installed && !game_root(&root, Game::Ttt).join("video").exists());
        }
    }
}

/// Convert and install one disc for local testing: OK_CONVERT_PART (a pack id), OK_CONVERT_FROM (the image),
/// into OPENKUMITE_ASSETS.
#[cfg(all(test, not(any(target_arch = "wasm32", target_os = "android"))))]
#[test]
#[ignore = "needs a game disc"]
fn convert_one_disc() -> Result<()> {
    let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").context("OPENKUMITE_ASSETS")?);
    let id = std::env::var("OK_CONVERT_PART")?;
    let part = Part::ALL.into_iter().find(|p| p.kind() == id).context("unknown pack")?;
    let from = PathBuf::from(std::env::var_os("OK_CONVERT_FROM").context("OK_CONVERT_FROM")?);
    run(&root, &Job::Convert(part, from, vec![]), &|l| println!("{l}"), &AtomicBool::new(false))
}
