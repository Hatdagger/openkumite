//! Soulcalibur (Dreamcast, USA): the pack keeps the disc's fighter and stage archives as they are; the game reads
//! them through ok_soulcalibur_dc_converter. Each fighter's move table (`sc1/moves/fNN.json`: what its motions are
//! for) is read from the disc's own action tables at conversion.
use anyhow::{Context, Result};
use ok_converter_common::{
    disc::{Disc, Iso},
    io::Vfs,
};
use serde_json::{json, Value};

/// The disc's product number.
pub const SERIAL: &str = "T-1401N";
/// The format this module writes (3: keeps `CINIT.DAT`, whose shared motions hold most of Ivy's moves).
pub const FORMAT: i64 = 3;
/// The disc's files the pack keeps (`CINIT.DAT`: the shared motion bank, motion numbers 4096 and up).
pub const FILES: [&str; 3] = ["HUMAN.DAT", "STAGE.DAT", "CINIT.DAT"];

pub fn convert(disc: &Disc, out: &dyn Vfs, log: &dyn Fn(&str)) -> Result<()> {
    let mut iso = Iso::open(disc.data()?)?;
    iso.find("1ST_READ.BIN").context("not a Dreamcast game disc: no 1ST_READ.BIN")?;
    let mut files = Vec::new();
    for name in FILES {
        let (lba, size) = iso.find(name).with_context(|| format!("not a Soulcalibur disc: no {name}"))?;
        log(&format!("{name} ({} KiB)", size / 1024));
        let data = iso.read_file(lba, size)?;
        // check the archive reads before keeping it
        ok_soulcalibur_dc_converter::olnk::entries(&data).with_context(|| format!("{name} does not read"))?;
        files.push(data);
    }
    moves(&files[0], &files[2], out, log)?;
    for (name, data) in FILES.iter().zip(&files) {
        out.write(&format!("sc1/{name}"), data)?;
    }
    out.write("manifest.json", &serde_json::to_vec_pretty(&json!({"format": FORMAT, "pack": "sc1", "disc": SERIAL}))?)?;
    Ok(())
}

/// Each fighter's `sc1/moves/fNN.json` from `HUMAN.DAT` and the shared motions in `CINIT.DAT`. A fighter whose
/// motions or tables do not read gets none (it then only stands).
fn moves(human: &[u8], cinit: &[u8], out: &dyn Vfs, log: &dyn Fn(&str)) -> Result<()> {
    use ok_soulcalibur_dc_converter::{fighters, moves};
    let mut n = 0;
    for (f, name) in fighters::NAMES.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
        let table = fighters::motions_with_shared(human, Some(cinit), f, &mut |_, _| ()).and_then(|motions| moves::moves(human, f, &motions));
        match table {
            Ok(m) => {
                out.write(&format!("sc1/moves/f{f:02}.json"), m.json().as_bytes())?;
                n += 1;
            }
            Err(e) => log(&format!("{name}: no move table ({e:#})")),
        }
    }
    log(&format!("move tables for {n} fighters"));
    Ok(())
}

pub fn complete(m: &Value, pack: &dyn Vfs) -> bool {
    m["disc"] == SERIAL && m["format"] == FORMAT && FILES.iter().all(|f| pack.exists(&format!("sc1/{f}")))
}
