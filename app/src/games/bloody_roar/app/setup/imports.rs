//! The two optional imports' converters behind the setup's disc image readers (engine addition): the imported game's
//! disc (`br1`), read through `ok_br2_converter`'s image readers (BIN/CUE with its CD-DA track through `open_cue_all`,
//! CHD with its audio tracks, ISO) and converted by `ok_br1_converter`'s `runtime::Converter` into the game data's `br1/`
//! folder; and Quake III Arena's `.pk3` files (`q3`), read through `ReadAt` and converted by `ok_q3_converter`'s
//! `runtime::Converter` into its `q3/` folder; and (feature `br3-converter`) the PS2 game's disc (`br3`), read
//! through the same image readers and converted by `ok_br3_converter` into its `br3/` folder.

pub use kumite_br_packs::br1;
#[cfg(all(feature = "br3-converter", not(target_arch = "wasm32")))]
pub use kumite_br_packs::br3;

/// Quake III Arena's paks: opened through `ReadAt` and converted.
pub mod q3 {
    use ok_br2_converter::{ReadAt, ReadAtStream};
    pub use ok_q3_converter::runtime::{Converter, Error, Paks, Sink};

    /// The paks as (file name, reader): only their zip directories are read here (`Error::NoMaps` without a
    /// `maps/*.bsp`). Each reader is buffered: the directory walk is thousands of small reads (in a browser, each one a
    /// `FileReaderSync` call).
    pub fn open(paks: Vec<(String, Box<dyn ReadAt>)>) -> Result<Paks, Error> {
        Paks::open(
            paks.into_iter()
                .map(|(name, r)| {
                    let r: Box<dyn ok_q3_converter::vfs::ReadSeek> = Box::new(std::io::BufReader::with_capacity(256 << 10, ReadAtStream::new(r)));
                    (name, r)
                })
                .collect(),
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::Write;

        struct Mem(Vec<u8>);
        impl ReadAt for Mem {
            fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> std::io::Result<()> {
                let o = offset as usize;
                let src = self.0.get(o..o + buf.len()).ok_or(std::io::ErrorKind::UnexpectedEof)?;
                buf.copy_from_slice(src);
                Ok(())
            }
            fn len(&self) -> u64 {
                self.0.len() as u64
            }
        }

        fn pk3(files: &[(&str, Vec<u8>)]) -> Box<dyn ReadAt> {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            for (name, data) in files {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(data).unwrap();
            }
            Box::new(Mem(z.finish().unwrap().into_inner()))
        }

        #[test]
        fn a_tiny_pak_through_open_and_run() {
            // a map of no surfaces (an IBSP v46 header, every lump empty) and its levelshot, a 1×1 TGA
            let mut bsp = b"IBSP".to_vec();
            bsp.extend(46i32.to_le_bytes());
            bsp.resize(8 + 17 * 8, 0);
            let tga = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 24, 0, 30, 20, 10];
            let paks = open(vec![("pak0.pk3".into(), pk3(&[("maps/tiny.bsp", bsp), ("levelshots/tiny.tga", tga)]))]).unwrap();
            assert_eq!(paks.maps(), ["tiny"]);
            let mut sink = ok_q3_converter::runtime::MemorySink::default();
            let summary = Converter::new(paks).run(&mut sink, &mut |_| true).unwrap();
            assert_eq!(summary.maps, ["tiny"]);
            let names: Vec<&str> = sink.files.keys().map(String::as_str).collect();
            assert_eq!(names, ["baseq3/levelshots/tiny.png", "baseq3/maps/tiny.entities.json", "baseq3/maps/tiny.glb", "manifest.json", "shaders.json"]);
            let m: serde_json::Value = serde_json::from_slice(&sink.files["manifest.json"]).unwrap();
            assert_eq!(m["game"].as_str(), Some(ok_q3_converter::runtime::GAME));
            assert_eq!(m["files"].as_array().map(|f| f.len()), Some(4));
            // not a zip; a zip without maps
            assert!(matches!(open(vec![("pak0.pk3".into(), Box::new(Mem(b"not a zip".to_vec())))]), Err(Error::Format(_))));
            assert!(matches!(open(vec![("pak0.pk3".into(), pk3(&[("a.txt", vec![1])]))]), Err(Error::NoMaps)));
        }
    }
}
