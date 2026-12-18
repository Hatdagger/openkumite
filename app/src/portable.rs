//! MAKE PORTABLE on the Game data screen (the desktops): from then on the game data and the save are kept in the
//! program's own folder (`assets/`, `save/`, [`crate::assetdir::PORTABLE`] beside the program says so), so the folder can
//! be carried to another computer on a USB drive and played there as it is, or its `assets/` copied to a phone (Android's
//! IMPORT GAME DATA FOLDER).
//!
//! Making it portable moves the game data there (a rename: at once on the same drive; else copied, its progress shown,
//! the old folder left for the player to remove) and copies the save; then RESTART uses them.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
enum State {
    Idle,
    Copying {
        done: u64,
        total: u64,
    },
    /// Done: restart to use the folder (the old game data's folder, when it was copied and is still there).
    Done(Option<PathBuf>),
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

fn set(s: State) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

fn get() -> State {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The program's folder.
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// The row as the screen shows it: its text, the note on its right, whether it can be chosen now.
pub fn view() -> (String, String, bool) {
    let gb = |b: u64| b as f64 / 1e9;
    match get() {
        State::Copying { done, total } => ("MAKING PORTABLE".into(), format!("{:.1} / {:.1} GB", gb(done), gb(total)), false),
        State::Done(Some(old)) => ("RESTART".into(), format!("PORTABLE · YOU CAN DELETE {}", old.display()).to_uppercase(), true),
        State::Done(None) => ("RESTART".into(), "PORTABLE · RESTART TO USE IT".into(), true),
        State::Failed(e) => ("MAKE PORTABLE".into(), e, true),
        State::Idle => match crate::assetdir::portable_dir(std::env::current_exe().ok().as_deref()) {
            Some(_) => ("PORTABLE".into(), "ON · DATA BESIDE THE PROGRAM".into(), false),
            None => ("MAKE PORTABLE".into(), "KEEP DATA BESIDE THE PROGRAM".into(), true),
        },
    }
}

/// The row chosen, with the game data now at `root`: made portable (on a thread), or restarted once it is.
pub fn press(root: &Path) {
    match get() {
        State::Copying { .. } => {}
        State::Done(_) => crate::update::restart(),
        State::Idle | State::Failed(_) => {
            if crate::assetdir::portable_dir(std::env::current_exe().ok().as_deref()).is_some() {
                return;
            }
            let root = root.to_path_buf();
            set(State::Copying { done: 0, total: 0 });
            std::thread::spawn(move || {
                set(match make(&root) {
                    Ok(old) => State::Done(old),
                    Err(e) => {
                        log::warn!("portable: {e:#}");
                        State::Failed(e.to_string().lines().next().unwrap_or_default().to_uppercase())
                    }
                })
            });
        }
    }
}

/// The game data at `root` and the save into the program's folder, then the marker written; the old game data's
/// folder when it was copied, not moved.
fn make(root: &Path) -> anyhow::Result<Option<PathBuf>> {
    let dir = exe_dir().ok_or_else(|| anyhow::anyhow!("no folder for the program"))?;
    // (a folder the player cannot write to, Program Files: said before anything is moved)
    std::fs::write(dir.join(".openkumite-write-test"), b"").map_err(|e| anyhow::anyhow!("cannot write beside the program ({e}): move it to a folder of your own"))?;
    let _ = std::fs::remove_file(dir.join(".openkumite-write-test"));
    // the save: copied (the old one stays where it was)
    if let Some(from) = crate::save::system_save().filter(|d| d.is_dir()) {
        copy_tree(&from, &dir.join("save"), &mut |_| {})?;
    }
    let to = dir.join("assets");
    let mut old = None;
    if root.is_dir() && root != to && !to.exists() {
        if std::fs::rename(root, &to).is_err() {
            // another drive: copied
            let total = size(root);
            let mut done = 0;
            copy_tree(root, &to, &mut |n| {
                done += n;
                set(State::Copying { done, total });
            })?;
            old = Some(root.to_path_buf());
        }
    }
    std::fs::write(dir.join(crate::assetdir::PORTABLE), "OpenKumite keeps its game data (assets) and its save (save) in this folder.\r\n")?;
    Ok(old)
}

fn size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => size(&e.path()),
            _ => e.metadata().map_or(0, |m| m.len()),
        })
        .sum()
}

/// `from`'s files copied into `to` (files already there written over); `step` told each file's bytes.
fn copy_tree(from: &Path, to: &Path, step: &mut dyn FnMut(u64)) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type()?.is_dir() {
            copy_tree(&src, &dst, step)?;
        } else {
            step(std::fs::copy(&src, &dst)?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tree_copied_with_its_size() {
        let root = std::env::temp_dir().join(format!("openkumite_portable_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("a/packs/t2")).unwrap();
        std::fs::write(root.join("a/manifest.json"), "12345").unwrap();
        std::fs::write(root.join("a/packs/t2/x"), "678").unwrap();
        let mut n = 0;
        super::copy_tree(&root.join("a"), &root.join("b"), &mut |b| n += b).unwrap();
        assert_eq!((n, super::size(&root.join("b"))), (8, 8));
        assert_eq!(std::fs::read(root.join("b/packs/t2/x")).unwrap(), b"678");
        let _ = std::fs::remove_dir_all(&root);
    }
}
