//! The game data's packs, over any `Vfs` (natively folders: app/src/packs.rs; in a browser the pack files the page
//! keeps: kumite_convert_web): the Tekken 3 pack is the base; the Tekken 2 and Counter-Strike packs (each from its own
//! copy alone) are installed beside it into the extras, the files they add to or change in the base, with the whole's
//! manifest.json. The game reads the extras over the packs' `assets/` over the base. The Tekken 3 arcade pack is
//! not installed: its stages are files of its own (`assets/arcade/`), outside what the fingerprint covers, so the
//! game data is the same for online play with it or without. The Tekken Tag Tournament pack is a game of its own
//! (its `assets/` its game root, [`Game::Ttt`]), never installed over Tekken 3; what Tekken 3 brings to it is
//! installed into its own extras ([`install_ttt`]). The Tekken 4 pack is, as the arcade pack, read as it is: its arenas
//! (`assets/t4/`) are Tekken Tag Tournament's once its OPTIONS turns them on. The Virtua Fighter 4 pack is a game of its
//! own ([`Game::Vf4`]: its `assets/`), with nothing installed into or over it; so is the Dead or Alive 2 pack
//! ([`Game::Doa2`]).

use anyhow::{Context, Result};
use kumite_catalog::PackState;
use ok_converter_common::io::{Ctx, Layered, Sub, Vfs};
use serde_json::{json, Value};

pub use kumite_catalog::{Game, Part};
pub mod soulcalibur1;
pub mod soulcalibur2;
pub mod tobal2;

/// Converter-specific operations on a catalog part.
pub trait Pack: Sized + Copy {
    fn manifest(self, pack: &dyn Vfs) -> Option<Value>;
    fn format(self) -> i64;
    fn full_from(self) -> i64;
    fn outdated(self, manifest: &Value) -> bool;
    fn optional(self) -> &'static [(&'static str, u64)];
    fn strip(self, pack: &dyn Vfs, what: &str) -> Result<()>;
}

impl Pack for Part {
    /// A pack's manifest: of this part (the Tekken 3 pack's has no "pack"), of any format. An older conversion plays
    /// as it is, marked ([`Pack::outdated`]: the Game data screen asks to convert it again), so a converter's new
    /// format never hides a game or its modes.
    fn manifest(self, pack: &dyn Vfs) -> Option<Value> {
        if self == Part::Sc2 {
            return soulcalibur2::manifest(pack);
        }
        let m: Value = serde_json::from_slice(&pack.read("manifest.json").ok()?).ok()?;
        // Full gallery and Beast exports identify their discs by serial.
        let correct_disc = match self {
            Part::Tobal2 => m["disc"] == "SLPM-86033",
            Part::Sc1 => m["disc"] == soulcalibur1::SERIAL,
            Part::Br1 => m["game"] == "Bloody Roar (USA) SCUS-94199",
            Part::Br2 => m["game"] == "Bloody Roar II (USA) SCUS-94424",
            Part::Br3 => matches!(m["game"].as_str(), Some("Bloody Roar 3 (USA) SLUS-20212" | "Bloody Roar 3 (Europe) SLES-50203")),
            _ => return (m["format"].is_i64() && (self == Part::T3 || m["pack"] == self.kind())).then_some(m),
        };
        (correct_disc && m["format"] == self.format()).then_some(m)
    }

    /// The format its converter writes now.
    fn format(self) -> i64 {
        match self {
            Part::T3 => ok_tekken3_converter::convert_all::FORMAT,
            Part::T2 => ok_tekken2_converter::pack::FORMAT,
            Part::Cs => ok_hl_cs_converter::pack::FORMAT,
            Part::Arcade => ok_tekken3_arcade_converter::pack::FORMAT,
            Part::Ttt => ok_tekken_tag_converter::pack::FORMAT,
            Part::T4 => ok_tekken4_converter::pack::FORMAT,
            Part::Vf4 => ok_vf4_converter::pack::FORMAT,
            Part::Doa2 => kumite_catalog::DOA2_FORMAT,
            Part::Tobal2 | Part::Sc2 => 1,
            Part::Sc1 => soulcalibur1::FORMAT,
            Part::Br1 => 4,
            Part::Br2 => 3,
            Part::Br3 => 2,
        }
    }

    /// The oldest format that plays in full: its converter's now, but Tekken 3's 17 while 18 to 22 is (18 brought only
    /// FREE PLAY's text, which the HUD has without it; 19 and 22 change only what its installer makes for Tekken Tag,
    /// installed again by [`ttt_stamp`]; 20 the command lists, which an older pack's pause and Practice leave out; 21
    /// the samples' loop points, without which a sample plays once, as before), so its players need not convert their
    /// disc again for them.
    fn full_from(self) -> i64 {
        match self.format() {
            18..=22 if self == Part::T3 => 17,
            f => f,
        }
    }

    /// A manifest of an older conversion than [`Pack::full_from`] (Tekken 3's format 9 brought Gon's fire and gas
    /// pictures): what the new one adds is missing until it is converted again.
    fn outdated(self, manifest: &Value) -> bool {
        manifest["format"].as_i64().is_some_and(|f| f < self.full_from())
    }

    /// What its conversion can leave out (the converter's `skip`; the manifest's "skipped") and about how many bytes
    /// each is: the game plays without them.
    fn optional(self) -> &'static [(&'static str, u64)] {
        match self {
            Part::T3 => &ok_tekken3_converter::convert_all::OPTIONAL,
            Part::T2 => &ok_tekken2_converter::pack::OPTIONAL,
            Part::Ttt => &ok_tekken_tag_converter::pack::OPTIONAL,
            Part::T4 => &ok_tekken4_converter::pack::OPTIONAL,
            Part::Cs | Part::Arcade | Part::Vf4 | Part::Sc2 | Part::Sc1 | Part::Tobal2 | Part::Doa2 | Part::Br1 | Part::Br2 | Part::Br3 => &[],
        }
    }

    /// Removes the part `what` of [`Pack::optional`] from its converted pack: its files, then the manifest's "skipped"
    /// names it, as a conversion that left it out writes it (the fingerprint covers none of them). Adding it back
    /// takes converting the disc again.
    fn strip(self, pack: &dyn Vfs, what: &str) -> Result<()> {
        let mut m = self.manifest(pack).context("no pack")?;
        // (where the optional files are: the movies, the music, Tekken Tag's endings, Tekken 4's songs)
        for dir in ["video", "audio/music", "assets/video", "assets/audio/music", "assets/endings", "assets/t4/music"] {
            for e in pack.list(dir).unwrap_or_default() {
                let path = format!("{dir}/{}", e.name);
                if !e.is_dir && optional_of(self, &path) == Some(what) {
                    pack.remove_all(&path)?;
                }
            }
        }
        let mut skipped = m["skipped"].as_array().cloned().unwrap_or_default();
        if !skipped.iter().any(|s| s == what) {
            skipped.push(json!(what));
        }
        m["skipped"] = Value::Array(skipped);
        pack.write("manifest.json", serde_json::to_string_pretty(&m)?.as_bytes())
    }
}

/// The part of [`Pack::optional`] a file of its pack (its path in the pack) is in.
fn optional_of(part: Part, path: &str) -> Option<&'static str> {
    match part {
        Part::T3 => ok_tekken3_converter::convert_all::optional(path),
        Part::T2 => ok_tekken2_converter::pack::optional(path),
        Part::Ttt => path.strip_prefix("assets/").and_then(ok_tekken_tag_converter::pack::optional),
        Part::T4 => path.strip_prefix("assets/").and_then(ok_tekken4_converter::pack::optional),
        Part::Cs | Part::Arcade | Part::Vf4 | Part::Sc2 | Part::Sc1 | Part::Tobal2 | Part::Doa2 | Part::Br1 | Part::Br2 | Part::Br3 => None,
    }
}

/// Check the minimum files needed to mount a recognized pack. Callers can reject a manifest
/// after additional runtime validation (for example, Beast's native full file-size check).
pub fn pack_state(part: Part, pack: &dyn Vfs, manifest: Option<&Value>) -> PackState {
    let Some(m) = manifest else {
        return if pack.exists("manifest.json") || (part == Part::Sc2 && pack.exists("sc2.json")) { PackState::Incomplete } else { PackState::Missing };
    };
    let readable = |manifest: &Value| manifest["format"].as_u64().is_some_and(|format| format >= kumite_catalog::MIN_TEKKEN_ASSET_FORMAT);
    let complete = match part {
        Part::T3 => readable(m),
        Part::Sc2 => soulcalibur2::complete(m, pack),
        Part::Sc1 => soulcalibur1::complete(m, pack),
        Part::Tobal2 => {
            m["disc"] == "SLPM-86033"
                && m["format"] == 1
                && [632, 635, 636, 1089, 1093, 1097, 1100].iter().all(|id| pack.exists(&format!("raw/{id:04}.bin")))
                && pack.exists("parts/actions.bin")
                && [1, 2].iter().all(|i| pack.exists(&format!("parts/0004_{i:03}.bin")))
                && ok_tobal2_converter::roster::STARTERS.map(|s| s.bank).into_iter().all(|id| (0..3).all(|i| pack.exists(&format!("parts/{id:04}_{i:03}.bin"))))
                && ok_tobal2_converter::roster::STARTERS.iter().flat_map(|s| s.models).all(|id| [0, 2].iter().all(|i| pack.exists(&format!("parts/{id:04}_{i:03}.bin"))))
        }
        Part::Ttt => pack.read("assets/manifest.json").ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).as_ref().is_some_and(readable),
        // VF4 reads its outer pack manifest when a legacy install has no inner copy.
        Part::Vf4 => pack.exists("assets/gameplay/reactions.json"),
        // Older arenas-only T4 packs still work as a Tag overlay.
        Part::T4 => m["fighters"].as_array().is_some_and(|fighters| !fighters.is_empty()),
        Part::Br1 | Part::Br2 => pack.exists("engine/tables.okt"),
        Part::Br3 => {
            let boot = match m["game"].as_str() {
                Some("Bloody Roar 3 (Europe) SLES-50203") => "game/SLES_502.03",
                Some("Bloody Roar 3 (USA) SLUS-20212") => "game/SLUS_202.12",
                _ => return PackState::Incomplete,
            };
            pack.exists(boot) && pack.exists("game/image00/ISSHIKI/TITLE/TITLE.SEQ")
        }
        Part::T2 | Part::Cs | Part::Arcade | Part::Doa2 => true,
    };
    if complete {
        PackState::Available
    } else {
        PackState::Incomplete
    }
}

/// The folder of a pack's files the game reads as they are (a layer of its view, under the extras).
pub const ASSETS: &str = ok_tekken2_converter::pack::ASSETS;

/// The manifests of the parts there are.
#[derive(Clone, Debug, Default)]
pub struct Manifests {
    pub t3: Option<Value>,
    pub t2: Option<Value>,
    pub cs: Option<Value>,
    pub arcade: Option<Value>,
    pub ttt: Option<Value>,
    pub t4: Option<Value>,
    pub vf4: Option<Value>,
    pub doa2: Option<Value>,
    pub tobal2: Option<Value>,
    pub sc2: Option<Value>,
    pub sc1: Option<Value>,
    pub br1: Option<Value>,
    pub br2: Option<Value>,
    pub br3: Option<Value>,
}

impl Manifests {
    pub fn get(&self, part: Part) -> Option<&Value> {
        match part {
            Part::T3 => self.t3.as_ref(),
            Part::T2 => self.t2.as_ref(),
            Part::Cs => self.cs.as_ref(),
            Part::Arcade => self.arcade.as_ref(),
            Part::Ttt => self.ttt.as_ref(),
            Part::T4 => self.t4.as_ref(),
            Part::Vf4 => self.vf4.as_ref(),
            Part::Doa2 => self.doa2.as_ref(),
            Part::Tobal2 => self.tobal2.as_ref(),
            Part::Sc2 => self.sc2.as_ref(),
            Part::Sc1 => self.sc1.as_ref(),
            Part::Br1 => self.br1.as_ref(),
            Part::Br2 => self.br2.as_ref(),
            Part::Br3 => self.br3.as_ref(),
        }
    }

    /// There are packs to install (the arcade pack is not one).
    pub fn has_packs(&self) -> bool {
        self.t2.is_some() || self.cs.is_some()
    }

    /// What the extras are made of: when it changes they are installed again (Tekken 2's with its installer's version:
    /// an older one's throws named other fighters' victims).
    pub fn stamp(&self) -> Value {
        json!({
            "t3": self.t3.as_ref().map(|m| m["fingerprint"].clone()),
            "t2": self.t2.as_ref().map(|m| json!({"format": m["format"], "source": m["source"], "by": ok_tekken2_converter::pack::INSTALL})),
            "cs": self.cs.as_ref().map(|m| json!({"format": m["format"], "levels": m["levels"]})),
        })
    }

    /// The extras (their manifest.json) are these packs' installed on this base.
    pub fn installed(&self, extras: &dyn Vfs) -> bool {
        if !self.has_packs() {
            return true;
        }
        let m: Option<Value> = extras.read("manifest.json").ok().and_then(|b| serde_json::from_slice(&b).ok());
        self.t3.is_some() && m.is_some_and(|m| m["installed"] == self.stamp())
    }
}

/// Installs the packs (`packs`: each part's pack, in any order; those without a manifest left out) beside the base
/// into `extras`, emptied first, and writes the whole's manifest.json there: the base's, with the packs, what they
/// were installed from and the fingerprint of the view (the extras over the packs' `assets/` over the base). Nothing
/// when there is no base or no pack.
pub fn install(base: &dyn Vfs, packs: &[(Part, &dyn Vfs)], extras: &dyn Vfs, log: &(dyn Fn(&str) + Sync)) -> Result<()> {
    extras.remove_all("")?;
    let mut m = Manifests { t3: Part::T3.manifest(base), ..Manifests::default() };
    for &(part, pack) in packs {
        let man = part.manifest(pack);
        match part {
            Part::T2 => m.t2 = man,
            Part::Cs => m.cs = man,
            Part::T3 | Part::Arcade | Part::Ttt | Part::T4 | Part::Vf4 | Part::Sc2 | Part::Sc1 | Part::Tobal2 | Part::Doa2 | Part::Br1 | Part::Br2 | Part::Br3 => {}
        }
    }
    let Some(t3) = m.t3.clone() else { return Ok(()) };
    if !m.has_packs() {
        return Ok(());
    }
    let pack = |part: Part| packs.iter().find(|p| p.0 == part && m.get(part).is_some()).map(|p| p.1);
    let assets: Vec<Sub> = Part::PACKS.into_iter().rev().filter_map(pack).filter(|p| p.exists(ASSETS)).map(|p| Sub { inner: p, prefix: ASSETS.into() }).collect();
    let mut below: Vec<&dyn Vfs> = assets.iter().map(|s| s as &dyn Vfs).collect();
    below.push(base);
    let view = Layered { top: extras, below };
    let ctx = Ctx { out: &view, log, jobs: 1 };
    let mut installed = serde_json::Map::new();
    for part in Part::PACKS {
        let (Some(p), Some(man)) = (pack(part), m.get(part)) else { continue };
        // (its converter installs its own format only: an older pack waits, as the Game data screen says, for
        // converting again)
        if man["format"] != part.format() {
            log(&format!("[install] {}: another version's conversion, left out until it is converted again", part.name()));
            continue;
        }
        log(&format!("[install] {}", part.name()));
        match part {
            Part::Cs => {
                ok_hl_cs_converter::pack::install(&ctx, p).context("Counter-Strike")?;
                installed.insert("cs".into(), man["levels"].clone());
            }
            Part::T2 => {
                ok_tekken2_converter::pack::install(&ctx, p).context("Tekken 2")?;
                installed.insert("t2".into(), man["source"].clone());
            }
            Part::T3 | Part::Arcade | Part::Ttt | Part::T4 | Part::Vf4 | Part::Sc2 | Part::Sc1 | Part::Tobal2 | Part::Doa2 | Part::Br1 | Part::Br2 | Part::Br3 => {}
        }
    }
    // the base manifest with installed extras and their sources;
    // its fingerprint the whole's
    let mut manifest = t3.as_object().cloned().unwrap_or_default();
    manifest.insert("fingerprint".into(), json!(""));
    manifest.insert("packs".into(), Value::Object(installed));
    manifest.insert("installed".into(), m.stamp());
    log("[install] the fingerprint");
    manifest.insert("fingerprint".into(), json!(ok_tekken3_converter::convert_all::fingerprint(&view)?));
    extras.write("manifest.json", serde_json::to_string_pretty(&Value::Object(manifest))?.as_bytes())?;
    Ok(())
}

/// What Tekken Tag Tournament's extras are made of (its game root's fingerprint, the Tekken 3 pack's and the
/// installer's format): when it changes they are installed again (an older installer's had no Gon's size: his motions'
/// root ran at 100 % and he flew).
pub fn ttt_stamp(game: &dyn Vfs, base: &dyn Vfs) -> Value {
    let game: Option<Value> = game.read("manifest.json").ok().and_then(|b| serde_json::from_slice(&b).ok());
    json!({"ttt": game.map(|m| m["fingerprint"].clone()), "t3": Part::T3.manifest(base).map(|m| m["fingerprint"].clone()), "by": Part::T3.format()})
}

/// The extras (their manifest.json) are Tekken Tag Tournament's installed on these games' data.
pub fn ttt_installed(game: &dyn Vfs, base: &dyn Vfs, extras: &dyn Vfs) -> bool {
    let m: Option<Value> = extras.read("manifest.json").ok().and_then(|b| serde_json::from_slice(&b).ok());
    m.is_some_and(|m| m["installed"] == ttt_stamp(game, base))
}

/// Installs Tekken Tag Tournament's extras (read over its game root `game`) into `extras`, emptied first: what the
/// Tekken 3 pack (`base`) brings to it (Gon and Doctor B.: ok_tekken3_converter's `ttt`), and the whole's
/// manifest.json (the game root's, with what it was installed from, and the fingerprint of the view: the extras over
/// the game root). Nothing without Tekken Tag's game root; the manifest alone (the game root's fingerprint) without
/// the Tekken 3 pack's fighters.
pub fn install_ttt(game: &dyn Vfs, base: &dyn Vfs, extras: &dyn Vfs, log: &(dyn Fn(&str) + Sync)) -> Result<()> {
    extras.remove_all("")?;
    let Some(Value::Object(mut manifest)) = game.read("manifest.json").ok().and_then(|b| serde_json::from_slice(&b).ok()) else { return Ok(()) };
    log(&format!("[install] {}", Part::Ttt.name()));
    if Part::T3.manifest(base).is_some() && base.exists("gamedata/roster.json") {
        let view = Layered { top: extras, below: vec![game] };
        ok_tekken3_converter::ttt::install(&Ctx { out: &view, log, jobs: 1 }, base).context("Tekken 3's fighters in Tekken Tag Tournament")?;
        log("[install] the fingerprint");
        manifest.insert("fingerprint".into(), json!(ok_tekken_tag_converter::assets::fingerprint(&view)?));
    }
    manifest.insert("installed".into(), ttt_stamp(game, base));
    extras.write("manifest.json", serde_json::to_string_pretty(&Value::Object(manifest))?.as_bytes())?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // tests: a failure stops them
mod tests {
    use super::*;
    use ok_converter_common::io::StdFs;

    #[test]
    fn catalog_ids_match_converter_formats() {
        for (part, kind) in [
            (Part::T2, ok_tekken2_converter::pack::KIND),
            (Part::Cs, ok_hl_cs_converter::pack::KIND),
            (Part::Arcade, ok_tekken3_arcade_converter::pack::KIND),
            (Part::Ttt, ok_tekken_tag_converter::pack::KIND),
            (Part::T4, ok_tekken4_converter::pack::KIND),
            (Part::Vf4, ok_vf4_converter::pack::KIND),
            (Part::Doa2, "doa2"),
            (Part::Tobal2, "tobal2"),
            (Part::Sc2, "sc2"),
            (Part::Sc1, "sc1"),
        ] {
            assert_eq!(part.kind(), kind);
        }
    }

    /// A pack of an older format is found and marked out of date; another part's, or a manifest without a format, is
    /// none.
    #[test]
    fn an_older_pack_is_found_and_out_of_date() {
        let dir = std::env::temp_dir().join(format!("ok_packs_older_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fs = StdFs(dir.clone());
        let found = |part: Part, m: Value| {
            std::fs::write(dir.join("manifest.json"), m.to_string()).unwrap();
            part.manifest(&fs).map(|m| part.outdated(&m))
        };
        assert_eq!(found(Part::T3, json!({"format": Part::T3.full_from() - 1})), Some(true));
        assert_eq!(found(Part::T3, json!({"format": Part::T3.full_from()})), Some(false));
        assert_eq!(found(Part::T3, json!({"format": Part::T3.format()})), Some(false));
        // (v0.8.0's converter wrote 21: its players keep their pack)
        assert_eq!(found(Part::T3, json!({"format": 21})), Some(false));
        assert_eq!(found(Part::T3, json!({})), None);
        for part in [Part::T2, Part::Cs, Part::Arcade, Part::Ttt, Part::T4, Part::Vf4, Part::Doa2] {
            assert_eq!(found(part, json!({"pack": part.kind(), "format": part.format() - 1})), Some(true), "{part:?}");
            assert_eq!(found(part, json!({"pack": part.kind(), "format": part.format()})), Some(false), "{part:?}");
            assert_eq!(found(part, json!({"pack": "other", "format": part.format()})), None, "{part:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An optional part removed from a converted pack: its files go, the rest stays, the manifest names it once.
    #[test]
    fn an_optional_part_is_stripped() {
        let dir = std::env::temp_dir().join(format!("ok_packs_strip_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let fs = StdFs(dir.clone());
        for f in ["video/00.avi", "video/00.flac", "video/20.avi", "audio/music/03.flac", "audio/sfx/000/000.wav", "gamedata/x.json"] {
            fs.write(f, b"x").unwrap();
        }
        fs.write("manifest.json", json!({"format": 1, "fingerprint": "f"}).to_string().as_bytes()).unwrap();
        for _ in 0..2 {
            Part::T3.strip(&fs, "endings").unwrap();
        }
        Part::T3.strip(&fs, "music").unwrap();
        let there = |f: &str| dir.join(f).exists();
        assert!(!there("video/00.avi") && !there("video/00.flac") && !there("audio/music/03.flac"));
        assert!(there("video/20.avi") && there("audio/sfx/000/000.wav") && there("gamedata/x.json"));
        let m = Part::T3.manifest(&fs).unwrap();
        assert_eq!((&m["skipped"], &m["fingerprint"]), (&json!(["endings", "music"]), &json!("f")));
        assert!(Part::T3.optional().iter().any(|o| o.0 == "endings") && Part::Arcade.optional().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Tekken 3's pack of the format before (#177 took it for none) still brings Gon, Doctor B., Tekken Force and
    /// Tekken Ball to Tekken Tag, as a fresh one does: with OPENKUMITE_ASSETS (a fresh Tekken 3 pack) and
    /// OK_TTT_ASSETS (Tekken Tag's game root).
    #[test]
    fn an_older_tekken_3_pack_still_installs_into_tekken_tag() {
        let (Some(t3), Some(ttt)) = (std::env::var_os("OPENKUMITE_ASSETS"), std::env::var_os("OK_TTT_ASSETS")) else {
            eprintln!("skipped: OPENKUMITE_ASSETS or OK_TTT_ASSETS unset");
            return;
        };
        let (t3, game) = (StdFs(t3.into()), StdFs(ttt.into()));
        let mut m: Value = serde_json::from_slice(&t3.read("manifest.json").unwrap()).unwrap();
        assert!(!Part::T3.outdated(&m), "OPENKUMITE_ASSETS is no fresh Tekken 3 pack");
        let dir = std::env::temp_dir().join(format!("ok_packs_older_t3_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let old = StdFs(dir.join("old"));
        m["format"] = json!(Part::T3.full_from() - 1);
        old.write("manifest.json", m.to_string().as_bytes()).unwrap();
        for (name, base) in [("older", Layered { top: &old, below: vec![&t3] }), ("fresh", Layered { top: &t3, below: vec![] })] {
            assert_eq!(Part::T3.manifest(&base).map(|m| Part::T3.outdated(&m)), Some(name == "older"));
            let extras = StdFs(dir.join(name));
            install_ttt(&game, &base, &extras, &|_| {}).unwrap();
            assert!(ttt_installed(&game, &base, &extras), "{name}");
            // (an older installer's extras, stamped without its format, are installed again)
            let mut e: Value = serde_json::from_slice(&extras.read("manifest.json").unwrap()).unwrap();
            e["installed"].as_object_mut().unwrap().remove("by");
            let older = StdFs(dir.join(format!("{name}_by")));
            older.write("manifest.json", e.to_string().as_bytes()).unwrap();
            assert!(!ttt_installed(&game, &base, &older), "{name}: an older installer's extras");
            let roster = String::from_utf8(extras.read("gamedata/roster.json").unwrap()).unwrap();
            assert!(roster.contains("Gon") && roster.contains("Doctor B"), "{name}: no Gon or Doctor B.");
            assert!(extras.exists("gamedata/force.json"), "{name}: no Tekken Force");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
