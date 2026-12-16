//! The same streaming disc reader serves native storage and OPFS.
use anyhow::{ensure, Context, Result};
use ok_converter_common::{
    disc::{Disc, Iso},
    io::Vfs,
};

pub fn convert(disc: &Disc, out: &dyn Vfs, log: &dyn Fn(&str)) -> Result<()> {
    let mut iso = Iso::open(disc.data()?)?;
    let (start, size) = iso.find("SLPM_860.33").context("Select a Tobal 2 SLPM-86033 disc")?;
    ensure!(size <= 4 * 1024 * 1024, "Invalid Tobal 2 executable size");
    let exe = iso.read_file(start, size)?;
    let (base, len) = iso.find("ALLBIN.BIN").context("Missing ALLBIN.BIN")?;
    log("[1/2] Reading Tobal 2 fighters and arena");
    ok_tobal2_converter::play::extract(
        &exe,
        |sector, n| {
            ensure!(u64::from(sector) * 2048 + u64::from(n) <= u64::from(len), "Tobal 2 record outside archive");
            iso.read_file(base.checked_add(sector).context("bad sector")?, n)
        },
        |name, data| out.write(name, data),
    )
}
