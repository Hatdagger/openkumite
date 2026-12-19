//! EXPORT FOR ANDROID on the Game data screen (the desktops): the converted games in one .zip, to convert on a fast
//! computer and play on a phone or tablet. Android's IMPORT A .ZIP (or IMPORT GAME DATA FOLDER, the .zip unpacked)
//! brings them over without converting (transfer.rs): each game in it replaces the device's copy, the rest stay.
//!
//! The .zip holds `assets/` as the game data folder is (its Tekken 3 pack at the root, `packs/`), less the installed
//! layers (`extras/`: the device makes them again). Its files are stored, not compressed: the packs are mostly
//! compressed already, and a store is as fast as the drive; past 4 GB it is a Zip64 file (Java's reader takes it).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
enum State {
    Idle,
    Writing { done: u64, total: u64 },
    Done(PathBuf),
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

fn set(s: State) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

fn get() -> State {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The row as the screen shows it: its text, the note on its right, whether it can be chosen now.
pub fn view() -> (String, String, bool) {
    let gb = |b: u64| b as f64 / 1e9;
    match get() {
        State::Idle => ("EXPORT FOR ANDROID".into(), "ONE .ZIP OF THE CONVERTED GAMES".into(), true),
        State::Writing { done, total } => ("EXPORTING".into(), format!("{:.1} / {:.1} GB", gb(done), gb(total)), false),
        State::Done(p) => ("EXPORT FOR ANDROID".into(), format!("SAVED {}", p.file_name().unwrap_or_default().to_string_lossy()).to_uppercase(), true),
        State::Failed(e) => ("EXPORT FOR ANDROID".into(), e, true),
    }
}

/// The row chosen, with the game data at `root`: where to save the .zip asked, then written on a thread.
pub fn press(root: &Path) {
    if matches!(get(), State::Writing { .. }) {
        return;
    }
    let Some(to) = rfd::FileDialog::new().set_title("Export the converted games for Android").set_file_name("openkumite-game-data.zip").add_filter("Zip", &["zip"]).save_file() else { return };
    let root = root.to_path_buf();
    set(State::Writing { done: 0, total: 0 });
    std::thread::spawn(move || {
        set(match write(&root, &to, &mut |done, total| set(State::Writing { done, total })) {
            Ok(()) => State::Done(to),
            Err(e) => {
                log::warn!("export: {e:#}");
                let _ = std::fs::remove_file(&to);
                State::Failed(e.to_string().lines().next().unwrap_or_default().to_uppercase())
            }
        })
    });
}

/// The files of the game data at `root` (all but `extras/` folders), by their path in it.
fn files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, u64)>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        if e.file_type()?.is_dir() {
            if e.file_name() != crate::packs::EXTRAS {
                files(root, &path, out)?;
            }
        } else {
            let rel = path.strip_prefix(root).unwrap_or(&path).components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            out.push((rel, path, e.metadata()?.len()));
        }
    }
    Ok(())
}

/// The .zip of the game data at `root` written to `to`; `step` told the bytes done of all.
fn write(root: &Path, to: &Path, step: &mut dyn FnMut(u64, u64)) -> anyhow::Result<()> {
    use std::io::Write;
    let mut all = Vec::new();
    files(root, root, &mut all)?;
    anyhow::ensure!(all.iter().any(|(rel, ..)| rel.ends_with("manifest.json") || rel.ends_with("sc2.json")), "no converted game to export");
    let total = all.iter().map(|f| f.2).sum();
    let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(std::fs::File::create(to)?));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
    let mut done = 0;
    let mut buf = vec![0; 1 << 20];
    for (rel, path, _) in all {
        zip.start_file(format!("assets/{rel}"), opts)?;
        let mut f = std::fs::File::open(&path)?;
        loop {
            let n = std::io::Read::read(&mut f, &mut buf)?;
            if n == 0 {
                break;
            }
            zip.write_all(&buf[..n])?;
            done += n as u64;
            step(done, total);
        }
    }
    zip.finish()?.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_export_imports_as_the_same_games() {
        let root = std::env::temp_dir().join(format!("openkumite_export_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("data");
        std::fs::create_dir_all(data.join("packs/t2")).unwrap();
        std::fs::create_dir_all(data.join("extras")).unwrap();
        std::fs::write(data.join("packs/t2/manifest.json"), r#"{"format":1,"pack":"t2"}"#).unwrap();
        std::fs::write(data.join("extras/manifest.json"), "{}").unwrap();
        let zip_path = root.join("out.zip");
        super::write(&data, &zip_path, &mut |_, _| {}).unwrap();
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap();
        let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
        assert_eq!(names, vec!["assets/packs/t2/manifest.json".to_string()]);
        zip.extract(root.join("unzipped")).unwrap();
        let found = crate::transfer::parts_in(&root.join("unzipped"));
        assert_eq!(found.iter().map(|(p, _)| *p).collect::<Vec<_>>(), vec![crate::packs::Part::T2]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
