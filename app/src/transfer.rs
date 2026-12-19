//! Game data brought over from another device: a desktop's whole game data folder (its Tekken 3 pack at the root, its
//! packs in `packs/`; or `packs/` alone), or one game's converted folder, copied (Android: the system's picker, or a
//! .zip of it) and put into this device's game data by [`merge`]: each game it holds replaces this device's copy of
//! that game, the others stay. So a game converted once plays on every device without its disc.

use crate::packs::{self, Part, EXTRAS, PACKS};
use kumite_packs::Pack;
use ok_converter_common::io::StdFs;
use std::path::{Path, PathBuf};

/// The games in a copied folder: each part with its folder there. `dir` itself, else its folder that holds them (a
/// .zip of the folder).
pub fn parts_in(dir: &Path) -> Vec<(Part, PathBuf)> {
    let mut inner: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    inner.sort();
    std::iter::once(dir.to_path_buf()).chain(inner).map(|d| found(&d)).find(|v| !v.is_empty()).unwrap_or_default()
}

/// A part's converted folder at `dir`, when it is one.
fn part_at(p: Part, dir: &Path) -> bool {
    p.manifest(&StdFs(dir.to_path_buf())).is_some()
}

fn found(dir: &Path) -> Vec<(Part, PathBuf)> {
    // a game data folder: the Tekken 3 pack at its root (its manifest names no "pack"; of the format this game reads),
    // the packs below it
    let t3 = part_at(Part::T3, dir) && !Part::ALL.into_iter().any(|p| p != Part::T3 && part_at(p, dir)) && kumite_assets::Assets::new(dir).is_ok();
    if t3 || dir.join(PACKS).is_dir() {
        let mut v: Vec<_> = Part::ALL.into_iter().filter(|&p| p != Part::T3).map(|p| (p, packs::dir(p, dir))).filter(|(p, d)| part_at(*p, d)).collect();
        if t3 {
            v.insert(0, (Part::T3, dir.to_path_buf()));
        }
        return v;
    }
    // one pack's own folder (packs/<kind> copied alone)
    Part::ALL.into_iter().filter(|&p| p != Part::T3).find(|&p| part_at(p, dir)).map(|p| vec![(p, dir.to_path_buf())]).unwrap_or_default()
}

/// The games of `from` ([`parts_in`]) moved into the game data at `root`, each over this device's copy of it; the
/// installed layers (`extras/`) are made again when the game data is next opened (`dataui::Jobs::new`). The games moved.
pub fn merge(from: &[(Part, PathBuf)], root: &Path) -> anyhow::Result<Vec<Part>> {
    std::fs::create_dir_all(root)?;
    let mut moved = Vec::new();
    // the packs first: the Tekken 3 pack's folder holds them
    for (p, src) in from.iter().filter(|(p, _)| *p != Part::T3) {
        let dst = packs::dir(*p, root);
        if dst.exists() {
            std::fs::remove_dir_all(&dst)?;
        }
        std::fs::create_dir_all(dst.parent().unwrap_or(root))?;
        std::fs::rename(src, &dst)?;
        moved.push(*p);
    }
    if let Some((_, src)) = from.iter().find(|(p, _)| *p == Part::T3) {
        // this device's Tekken 3 pack removed (its files at the root: all but packs/), the new one's moved in
        for e in std::fs::read_dir(root)?.flatten() {
            if e.file_name() != PACKS {
                let path = e.path();
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)?
                } else {
                    std::fs::remove_file(&path)?
                }
            }
        }
        for e in std::fs::read_dir(src)?.flatten() {
            let name = e.file_name();
            if name != PACKS && name != EXTRAS {
                std::fs::rename(e.path(), root.join(&name))?;
            }
        }
        moved.insert(0, Part::T3);
    } else if !moved.is_empty() {
        // (the packs' layers over the Tekken 3 pack, made again)
        let extras = root.join(EXTRAS);
        if extras.exists() {
            std::fs::remove_dir_all(&extras)?;
        }
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn a_desktops_packs_replace_this_devices_and_keep_the_rest() {
        let root = std::env::temp_dir().join(format!("openkumite_transfer_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (copy, here) = (root.join("copy"), root.join("assets"));
        // the copy: a .zip of a desktop's game data with two packs and no Tekken 3
        let fmt = |p: Part| format!(r#"{{"format":{},"pack":"{}"}}"#, 1, p.kind());
        write(&copy.join("assets/packs/t2/manifest.json"), &fmt(Part::T2));
        write(&copy.join("assets/packs/t2/new.bin"), "new");
        write(&copy.join("assets/packs/cs/manifest.json"), &fmt(Part::Cs));
        // this device: Tekken 3, an older Tekken 2 pack, the installed layers
        write(&here.join("manifest.json"), r#"{"format":1}"#);
        write(&here.join("packs/t2/manifest.json"), &fmt(Part::T2));
        write(&here.join("packs/t2/old.bin"), "old");
        write(&here.join("extras/manifest.json"), "{}");
        let found = parts_in(&copy);
        let mut kinds: Vec<_> = found.iter().map(|(p, _)| *p).collect();
        kinds.sort_by_key(|p| p.kind());
        assert_eq!(kinds, vec![Part::Cs, Part::T2]);
        merge(&found, &here).unwrap();
        assert!(here.join("manifest.json").is_file(), "this device's Tekken 3 stays");
        assert!(!here.join("extras").exists(), "the layers are made again");
        assert!(here.join("packs/t2/new.bin").is_file() && !here.join("packs/t2/old.bin").exists());
        assert!(here.join("packs/cs/manifest.json").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_tekken_3_pack_at_the_root_replaces_this_devices_and_keeps_its_packs() {
        let root = std::env::temp_dir().join(format!("openkumite_transfer_t3_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (copy, here) = (root.join("copy"), root.join("assets"));
        write(&copy.join("manifest.json"), &format!(r#"{{"format":{}}}"#, kumite_assets::FORMAT));
        write(&copy.join("characters/new.bin"), "new");
        write(&copy.join("extras/manifest.json"), "{}");
        write(&here.join("manifest.json"), r#"{"format":6}"#);
        write(&here.join("characters/old.bin"), "old");
        write(&here.join("packs/keep/file"), "kept");
        let found = parts_in(&copy);
        assert_eq!(found.iter().map(|(p, _)| *p).collect::<Vec<_>>(), vec![Part::T3]);
        assert_eq!(merge(&found, &here).unwrap(), vec![Part::T3]);
        assert!(here.join("characters/new.bin").is_file() && !here.join("characters/old.bin").exists());
        assert!(here.join("packs/keep/file").is_file());
        assert!(!here.join("extras").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
