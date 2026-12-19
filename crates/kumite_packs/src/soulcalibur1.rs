//! Soulcalibur (Dreamcast, USA): the pack keeps the disc's fighter and stage archives as they are; the game reads
//! them through ok_soulcalibur_dc_converter.
use anyhow::{Context, Result};
use ok_converter_common::{
    disc::{Disc, Iso},
    io::Vfs,
};
use serde_json::{json, Value};

/// The disc's product number.
pub const SERIAL: &str = "T-1401N";
/// The format this module writes.
pub const FORMAT: i64 = 1;
/// The disc's files the pack keeps.
pub const FILES: [&str; 2] = ["HUMAN.DAT", "STAGE.DAT"];

pub fn convert(disc: &Disc, out: &dyn Vfs, log: &dyn Fn(&str)) -> Result<()> {
    let mut iso = Iso::open(disc.data()?)?;
    iso.find("1ST_READ.BIN").context("not a Dreamcast game disc: no 1ST_READ.BIN")?;
    for name in FILES {
        let (lba, size) = iso.find(name).with_context(|| format!("not a Soulcalibur disc: no {name}"))?;
        log(&format!("{name} ({} KiB)", size / 1024));
        let data = iso.read_file(lba, size)?;
        // check the archive reads before keeping it
        ok_soulcalibur_dc_converter::olnk::entries(&data).with_context(|| format!("{name} does not read"))?;
        out.write(&format!("sc1/{name}"), &data)?;
    }
    out.write("manifest.json", &serde_json::to_vec_pretty(&json!({"format": FORMAT, "pack": "sc1", "disc": SERIAL}))?)?;
    Ok(())
}

pub fn complete(m: &Value, pack: &dyn Vfs) -> bool {
    m["disc"] == SERIAL && m["format"] == FORMAT && FILES.iter().all(|f| pack.exists(&format!("sc1/{f}")))
}
