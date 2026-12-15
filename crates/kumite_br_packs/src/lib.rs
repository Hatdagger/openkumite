//! Bridge the converters' random-access readers and sinks to OpenKumite's native and browser jobs.
mod sectors;
pub use sectors::{br1, br3};

use anyhow::{bail, ensure, Result};
use ok_br2_converter::{ReadAt, SectorReader};
use ok_converter_common::disc::{is_archive, main_image, unpack, Folder};
use ok_converter_common::io::Store;
use ok_converter_common::io::{Ctx, ReadSeek};
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

struct Input(Box<dyn ReadSeek>, u64);

impl ReadAt for Input {
    fn read_at(&mut self, offset: u64, data: &mut [u8]) -> std::io::Result<()> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.read_exact(data)
    }
    fn len(&self) -> u64 {
        self.1
    }
}

fn input(mut f: Box<dyn ReadSeek>) -> std::io::Result<Box<dyn ReadAt>> {
    let len = f.seek(SeekFrom::End(0))?;
    Ok(Box::new(Input(f, len)))
}

struct Output<'a>(&'a dyn ok_converter_common::io::Vfs);

impl ok_br2_converter::Sink for Output<'_> {
    fn put(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        if !relative(path) {
            return Err(format!("Invalid pack path {path}"));
        }
        self.0.write(path, data).map_err(|e| e.to_string())
    }
}

fn relative(path: &str) -> bool {
    !path.contains(['\\', ':', '\0']) && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

impl br1::Sink for Output<'_> {
    fn put(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        ok_br2_converter::Sink::put(self, path, data)
    }
}
impl br3::Sink for Output<'_> {
    fn put(&mut self, path: &str, data: &[u8]) -> Result<(), String> {
        ok_br2_converter::Sink::put(self, path, data)
    }
}

/// Read tracks next to the selected cue only. A worker supplies the same interface over its picked File objects.
fn open_image(folder: &dyn Folder, name: &str, audio: bool) -> Result<Box<dyn SectorReader>> {
    let open = |n: &str| {
        let file = folder.file(n).or_else(|| folder.files().iter().find(|(key, _)| key.eq_ignore_ascii_case(n)).and_then(|(key, _)| folder.file(key)));
        file.ok_or_else(|| anyhow::anyhow!("Select {n} together with the cue sheet"))?.open()
    };
    let file = open(name)?;
    let image: Box<dyn SectorReader> = if name.to_ascii_lowercase().ends_with(".cue") {
        let mut cue = String::new();
        file.take(65537).read_to_string(&mut cue)?;
        ensure!(cue.len() <= 65536, "The cue sheet is too large");
        let mut track = |n: &str| {
            if !relative(n) || n.contains('/') {
                return Err(std::io::Error::other("Invalid track name"));
            }
            input(open(n).map_err(std::io::Error::other)?)
        };
        if audio {
            Box::new(ok_br2_converter::open_cue_all(&cue, &mut track)?)
        } else {
            ok_br2_converter::open_cue(&cue, &mut track)?
        }
    } else {
        ok_br2_converter::open_read_at(input(file)?)?
    };
    Ok(image)
}

/// A routing hint for a ZIP without a chosen game. Only read the volume descriptor
/// here. Each converter still checks the boot executable before writing a pack.
pub fn disc_kind(folder: &dyn Folder, name: &str) -> Option<&'static str> {
    let image = open_image(folder, name, false).ok()?;
    let pvd = br3::volume_descriptor(image)?;
    if &pvd[..7] != b"\x01CD001\x01" || std::str::from_utf8(&pvd[8..40]).ok()?.trim() != "PLAYSTATION" {
        return None;
    }
    match std::str::from_utf8(&pvd[40..72]).ok()?.trim() {
        ok_br1_converter::disc::VOLUME_ID => Some("br1"),
        ok_br2_converter::disc::VOLUME_ID => Some("br2"),
        ok_br3_converter::disc::VOLUME_ID => Some("br3"),
        _ => None,
    }
}

fn convert_image(ctx: &Ctx<'_>, kind: &str, image: Box<dyn SectorReader>, cancelled: impl Fn() -> bool) -> Result<()> {
    let progress = |done: usize, total: usize, step: &str| {
        (ctx.log)(&format!("[{done}/{total}] {step}"));
        !cancelled()
    };
    let mut out = Output(ctx.out);
    match kind {
        "br1" => {
            br1::Converter::new(br1::open(image)?).run(&mut out, &mut |p| progress(p.done, p.total, &p.step))?;
        }
        "br2" => {
            ok_br2_converter::Converter::new(ok_br2_converter::Disc::open(image)?, ok_br2_converter::Options { viewer: false, threads: ctx.jobs.clamp(1, 8) })
                .run(&mut out, &mut |p| progress(p.done, p.total, &p.step))?;
        }
        "br3" => {
            br3::Converter::new(br3::open(image)?)?.run(&mut out, &mut |p| progress(p.done, p.total, &p.step))?;
        }
        _ => bail!("Unknown Bloody Roar pack {kind}"),
    }
    Ok(())
}

#[test]
fn pack_paths_stay_inside_the_pack() {
    assert!(relative("game/image00/CHR/TEST"));
    for p in ["../card", "/etc", "a/./b", "//x", "C:/x", "a\\b", ""] {
        assert!(!relative(p));
    }
}

/// Use the same original-image picker and archive storage as the other games.
/// Keep the original CUE for the converters so BR1 can read the INDEX 01 offsets of its audio tracks.
pub fn convert(ctx: &Ctx<'_>, kind: &str, folder: &dyn Folder, name: &str, scratch: impl FnOnce() -> Result<Arc<dyn Store>>, cancelled: impl Fn() -> bool) -> Result<()> {
    let unpacked;
    let image;
    let (folder, name): (&dyn Folder, &str) = if is_archive(name) {
        let archive = folder.file(name).ok_or_else(|| anyhow::anyhow!("Missing {name}"))?;
        unpacked = unpack(archive.as_ref(), scratch()?, ctx.log)?;
        image = main_image(&unpacked).ok_or_else(|| anyhow::anyhow!("No disc image in {name}"))?;
        (&unpacked, &image)
    } else {
        (folder, name)
    };
    let image = open_image(folder, name, kind == "br1")?;
    convert_image(ctx, kind, image, cancelled)
}
