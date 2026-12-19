//! Install all: a folder looked through for every game OpenKumite converts (disc images in it and its sub-folders,
//! the arcade ROM set, the Half-Life folder), each told apart by what is on it, not by its file's name: a PlayStation
//! disc's boot executable (SYSTEM.CNF's BOOT or BOOT2: the release each converter reads), Bloody Roar's volume name.
//! An archive (.zip, .7z, ...) is not unpacked to look: its name says which game it is, and its conversion checks.
//!
//! The Game data screen shows what was found (crate::gamedata's Found page); the host converts them one after the
//! other (dataui.rs's batch), the games already converted left out.

use crate::packs::Part;
use ok_converter_common::disc::{is_archive, Disc, Iso, StdFolder};
use std::path::{Path, PathBuf};

/// A game found in the folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub part: Part,
    /// What its conversion is given (the image, the sheet, the archive, the ROM set, the Half-Life folder).
    pub input: PathBuf,
    /// Told by its name alone (an archive): its conversion says whether it is that game.
    pub guessed: bool,
}

/// What the folder held.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    /// One for each game, in `Part::ALL`'s order (the base games before the packs on them).
    pub found: Vec<Found>,
    /// The disc images that are no game OpenKumite converts (their names, and the boot executable when there was one).
    pub unknown: Vec<String>,
}

/// The boot executables the converters read (SYSTEM.CNF's, without its folder and `;1`).
const BOOTS: [(&str, Part); 10] = [
    ("SLUS_004.02", Part::T3),
    ("SLUS_002.13", Part::T2),
    ("SLUS_200.01", Part::Ttt),
    ("SLUS_203.28", Part::T4),
    ("SCES_508.78", Part::T4),
    ("SLUS_206.16", Part::Vf4),
    ("SLUS_200.71", Part::Doa2),
    ("SLPS_250.26", Part::Doa2),
    ("SLUS_206.43", Part::Sc2),
    ("SLPM_860.33", Part::Tobal2),
];

/// The game an archive holds, by its name (lower case, without punctuation).
const NAMES: [(&str, Part); 12] = [
    ("tekken tag", Part::Ttt),
    ("tekken 4", Part::T4),
    ("tekken 3", Part::T3),
    ("tekken 2", Part::T2),
    ("virtua fighter 4", Part::Vf4),
    ("dead or alive 2", Part::Doa2),
    ("bloody roar 3", Part::Br3),
    ("bloody roar 2", Part::Br2),
    ("bloody roar", Part::Br1),
    ("tobal 2", Part::Tobal2),
    ("soulcalibur ii", Part::Sc2),
    ("soul calibur ii", Part::Sc2),
];

/// The disc images' and sheets' kinds: those looked into (a sheet over its .bin files first).
const SHEETS: [&str; 3] = ["cue", "ccd", "mds"];
const IMAGES: [&str; 7] = ["chd", "pbp", "iso", "img", "mdf", "ecm", "bin"];

fn ext(p: &Path) -> String {
    p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The boot executable SYSTEM.CNF names (`BOOT2 = cdrom0:\SLUS_200.71;1`: `SLUS_200.71`).
pub fn boot_file(cnf: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(cnf);
    let line = text.lines().find(|l| l.trim_start().to_ascii_uppercase().starts_with("BOOT"))?;
    let path = line.split_once('=')?.1.trim();
    let file = path.rsplit(['\\', '/', ':']).next()?;
    let file = file.split(';').next()?.trim().to_ascii_uppercase();
    (!file.is_empty()).then_some(file)
}

/// The game a boot executable starts.
pub fn by_boot(boot: &str) -> Option<Part> {
    BOOTS.iter().find(|(b, _)| *b == boot).map(|(_, p)| *p)
}

/// The game an archive's name says it holds.
pub fn by_name(file: &str) -> Option<Part> {
    let lower: String = file.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let words = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    // (MAME's set is named exactly so; a disc's archive has more in its name)
    if words == "tekken3 zip" {
        return Some(Part::Arcade);
    }
    NAMES.iter().find(|(n, _)| words.contains(n)).map(|(_, p)| *p)
}

/// The game on a disc image (not an archive), and its boot executable when it has one.
pub fn identify(path: &Path) -> (Option<Part>, Option<String>) {
    let Some(dir) = path.parent() else { return (None, None) };
    let folder = StdFolder(if dir.as_os_str().is_empty() { PathBuf::from(".") } else { dir.to_path_buf() });
    let file = name(path);
    let boot = Disc::open(&folder, &file).ok().and_then(|disc| {
        let mut iso = Iso::open(disc.data().ok()?).ok()?;
        let (lba, size) = iso.find("SYSTEM.CNF")?;
        boot_file(&iso.read_file(lba, size.min(4096)).ok()?)
    });
    if let Some(part) = boot.as_deref().and_then(by_boot) {
        return (Some(part), boot);
    }
    let br = kumite_br_packs::disc_kind(&folder, &file).and_then(|k| [Part::Br1, Part::Br2, Part::Br3].into_iter().find(|p| p.kind() == k));
    (br, boot)
}

/// A Counter-Strike game folder: one with cstrike/ in it.
fn half_life(dir: &Path) -> bool {
    std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("cstrike") && e.path().is_dir())
}

/// Every game in `dir` and its sub-folders (down to `DEPTH`), one each, the first of a game kept (a folder's own
/// files before its sub-folders', a sheet before its images).
pub fn scan(dir: &Path) -> Scan {
    const DEPTH: usize = 4;
    let mut out = Scan::default();
    let keep = |out: &mut Scan, f: Found| {
        if !out.found.iter().any(|g| g.part == f.part) {
            out.found.push(f);
        }
    };
    let mut dirs = vec![(dir.to_path_buf(), 0)];
    let mut k = 0;
    while let Some((d, depth)) = dirs.get(k).cloned() {
        k += 1;
        if half_life(&d) {
            keep(&mut out, Found { part: Part::Cs, input: d.clone(), guessed: false });
        }
        let mut files: Vec<PathBuf> = Vec::new();
        let mut subs: Vec<PathBuf> = Vec::new();
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if name(&p).starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if depth < DEPTH && !name(&p).eq_ignore_ascii_case("cstrike") {
                    subs.push(p);
                }
            } else {
                files.push(p);
            }
        }
        files.sort();
        subs.sort();
        dirs.extend(subs.into_iter().map(|s| (s, depth + 1)));
        // (the .bin files a sheet names are its tracks: not looked at on their own)
        let sheets: Vec<&PathBuf> = files.iter().filter(|p| SHEETS.contains(&ext(p).as_str())).collect();
        let images: Vec<&PathBuf> = files.iter().filter(|p| IMAGES.contains(&ext(p).as_str()) && !(ext(p) == "bin" && !sheets.is_empty())).collect();
        let mut here: Vec<Part> = Vec::new();
        for p in sheets.into_iter().chain(images) {
            // (a game's other tracks, or the same game twice in one folder)
            if ext(p) == "bin" && !here.is_empty() {
                continue;
            }
            match identify(p) {
                (Some(part), _) => {
                    here.push(part);
                    keep(&mut out, Found { part, input: p.clone(), guessed: false });
                }
                // (an audio track's .bin is no game: only data tracks are named)
                (None, boot) if ext(p) != "bin" || boot.is_some() => out.unknown.push(match boot {
                    Some(b) => format!("{} ({b})", name(p)),
                    None => name(p),
                }),
                (None, _) => {}
            }
        }
        for p in files.iter().filter(|p| is_archive(&name(p))) {
            match by_name(&name(p)) {
                Some(part) => keep(&mut out, Found { part, input: p.clone(), guessed: true }),
                None => out.unknown.push(name(p)),
            }
        }
    }
    out.found.sort_by_key(|f| Part::ALL.iter().position(|p| *p == f.part));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boot_executable_names_the_game() {
        assert_eq!(boot_file(b"BOOT2 = cdrom0:\\SLUS_200.71;1\r\nVER = 1.00\r\n").as_deref(), Some("SLUS_200.71"));
        assert_eq!(boot_file(b"BOOT=cdrom:\\TEKKEN3\\SLUS_004.02;1\nTCB=4\n").as_deref(), Some("SLUS_004.02"));
        assert_eq!(boot_file(b"BOOT = cdrom:SLPM_860.33;1").as_deref(), Some("SLPM_860.33"));
        assert_eq!(boot_file(b"VMODE = NTSC"), None);
        assert_eq!(by_boot("SLUS_004.02"), Some(Part::T3));
        assert_eq!(by_boot("SCES_508.78"), Some(Part::T4));
        assert_eq!(by_boot("SLUS_203.23"), None);
    }

    #[test]
    fn an_archive_is_told_by_its_name() {
        assert_eq!(by_name("tekken3.zip"), Some(Part::Arcade));
        assert_eq!(by_name("Tekken 3 (USA).7z"), Some(Part::T3));
        assert_eq!(by_name("Tekken_Tag_Tournament_(USA).zip"), Some(Part::Ttt));
        assert_eq!(by_name("Bloody Roar 2 (USA).zip"), Some(Part::Br2));
        assert_eq!(by_name("Bloody Roar (USA).zip"), Some(Part::Br1));
        assert_eq!(by_name("SoulCalibur II (USA).7z"), Some(Part::Sc2));
        assert_eq!(by_name("Ridge Racer.zip"), None);
    }

    /// A 2048-byte-sector image whose only file is a SYSTEM.CNF booting `boot`.
    pub(crate) fn iso(boot: &str) -> Vec<u8> {
        let cnf = format!("BOOT2 = cdrom0:\\{boot};1\r\nVER = 1.00\r\n");
        let mut img = vec![0u8; 20 * 2048];
        let record = |name: &[u8], lba: u32, size: u32, dir: bool| {
            let mut r = vec![0u8; 33 + name.len() + (name.len() + 1) % 2];
            r[0] = r.len() as u8;
            r[2..6].copy_from_slice(&lba.to_le_bytes());
            r[10..14].copy_from_slice(&size.to_le_bytes());
            r[25] = if dir { 2 } else { 0 };
            r[32] = name.len() as u8;
            r[33..33 + name.len()].copy_from_slice(name);
            r
        };
        let pvd = &mut img[16 * 2048..17 * 2048];
        pvd[..7].copy_from_slice(b"\x01CD001\x01");
        pvd[156..190].copy_from_slice(&record(b"\0", 18, 2048, true));
        let mut dir = record(b"\0", 18, 2048, true);
        dir.extend(record(b"\x01", 18, 2048, true));
        dir.extend(record(b"SYSTEM.CNF;1", 19, cnf.len() as u32, false));
        img[18 * 2048..18 * 2048 + dir.len()].copy_from_slice(&dir);
        img[19 * 2048..19 * 2048 + cnf.len()].copy_from_slice(cnf.as_bytes());
        img
    }

    #[test]
    fn a_disc_is_told_by_its_boot_executable() {
        let root = std::env::temp_dir().join(format!("ok_identify_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for (boot, want) in [("SLUS_200.71", Some(Part::Doa2)), ("SLUS_206.43", Some(Part::Sc2)), ("SLUS_999.99", None)] {
            let path = root.join("game.iso");
            std::fs::write(&path, iso(boot)).unwrap();
            assert_eq!(identify(&path), (want, Some(boot.to_string())), "{boot}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_of_games_is_looked_through() {
        let root = std::env::temp_dir().join(format!("ok_scan_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["Tekken 3", "Half-Life/cstrike", "arcade", "misc"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("Tekken 3/Tekken 3 (USA).7z"), b"x").unwrap();
        std::fs::write(root.join("arcade/tekken3.zip"), b"x").unwrap();
        std::fs::write(root.join("misc/Other Game.zip"), b"x").unwrap();
        // (no disc in it: not a game, said so)
        std::fs::write(root.join("misc/notes.iso"), b"not a disc").unwrap();
        // (told by what is on it, whatever its name)
        std::fs::write(root.join("misc/disc.iso"), iso("SLUS_200.01")).unwrap();
        let s = scan(&root);
        let parts: Vec<Part> = s.found.iter().map(|f| f.part).collect();
        assert_eq!(parts, vec![Part::T3, Part::Cs, Part::Arcade, Part::Ttt]);
        assert!(s.found[0].guessed && !s.found[3].guessed);
        assert_eq!(s.found[1].input, root.join("Half-Life"));
        assert!(s.unknown.contains(&"Other Game.zip".to_string()));
        assert!(s.unknown.contains(&"notes.iso".to_string()));
        let _ = std::fs::remove_dir_all(&root);
    }
}
