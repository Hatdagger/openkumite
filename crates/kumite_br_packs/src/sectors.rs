/// The imported game's disc: an image opened with the main converter's readers, checked and converted.
pub mod br1 {
    pub use ok_br1_converter::Error;
    pub use ok_br1_converter::disc::Disc;
    pub use ok_br1_converter::runtime::{Converter, Sink};
    use ok_br2_converter::disc::RAW_SECTOR;
    use ok_br2_converter::{DiscError, SectorReader};

    /// An image reader of the main converter as the imported converter's `Sectors`.
    struct Sectors(Box<dyn SectorReader>);

    fn error(e: DiscError) -> Error {
        match e {
            DiscError::Io(e) => Error::Io(e),
            DiscError::Format(e) => Error::Format(e),
            DiscError::WrongDisc { found } => Error::WrongDisc { found },
            DiscError::NotRaw2352(e) => Error::NotRaw2352(e),
        }
    }

    impl ok_br1_converter::disc::Sectors for Sectors {
        fn raw(&self) -> bool {
            self.0.raw()
        }
        fn sectors(&self) -> u32 {
            self.0.sectors()
        }
        fn read_sector(&mut self, lba: u32, out: &mut [u8]) -> ok_br1_converter::Result<()> {
            self.0.read_sector(lba, out).map_err(error)
        }
        fn source(&self) -> &'static str {
            self.0.source()
        }
        fn audio_tracks(&self) -> Vec<ok_br1_converter::disc::AudioTrack> {
            self.0.audio_tracks().into_iter().map(|t| ok_br1_converter::disc::AudioTrack { number: t.number, sectors: t.sectors }).collect()
        }
        fn read_audio(&mut self, track: u32, sector: u32, out: &mut [u8]) -> ok_br1_converter::Result<()> {
            self.0.read_audio(track, sector, &mut out[..RAW_SECTOR]).map_err(error)
        }
    }

    /// The disc on `image`, checked to be the imported game's (`Error::WrongDisc` naming what it is otherwise, e.g.
    /// the main disc's volume id).
    pub fn open(image: Box<dyn SectorReader>) -> Result<Disc, Error> {
        Disc::open_checked(Box::new(Sectors(image)))
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    mod tests {
        use super::*;

        /// A 2048-byte-sector ISO whose primary volume descriptor (sector 16) names a PlayStation disc
        /// `volume`, its root directory (sector 17) empty.
        fn tiny_iso(volume: &str) -> Vec<u8> {
            let mut iso = vec![0u8; 2048 * 19];
            let pvd = &mut iso[16 * 2048..17 * 2048];
            pvd[0] = 1;
            pvd[1..6].copy_from_slice(b"CD001");
            pvd[6] = 1;
            pvd[8..40].copy_from_slice(format!("{:<32}", "PLAYSTATION").as_bytes());
            pvd[40..72].copy_from_slice(format!("{volume:<32}").as_bytes());
            // the root directory's record: sector 17, 2048 bytes, a directory
            let root = &mut pvd[156..190];
            root[0] = 34;
            root[2..6].copy_from_slice(&17u32.to_le_bytes());
            root[6..10].copy_from_slice(&17u32.to_be_bytes());
            root[10..14].copy_from_slice(&2048u32.to_le_bytes());
            root[14..18].copy_from_slice(&2048u32.to_be_bytes());
            root[25] = 2;
            root[32] = 1;
            iso[18 * 2048] = 255; // the volume descriptor set terminator
            iso[18 * 2048 + 1..18 * 2048 + 6].copy_from_slice(b"CD001");
            iso
        }

        #[test]
        fn the_main_disc_is_refused() {
            let main = ok_br2_converter::disc::VOLUME_ID;
            let e = open(ok_br2_converter::memory_image(tiny_iso(main)).unwrap()).err().unwrap();
            assert!(matches!(&e, Error::WrongDisc { found } if found.contains(main)), "{e}");
        }
    }
}

/// The PS2 game's disc (engine addition, a separate game; feature `br3-converter`): an image opened
/// with the main converter's readers (BIN/CUE, CHD, ISO), checked and converted by `ok_br3_converter`'s
/// `runtime::Converter` into the game data's `br3/` folder.
pub mod br3 {
    use ok_br2_converter::SectorReader;
    pub use ok_br3_converter::disc::Disc;
    pub use ok_br3_converter::runtime::{Converter, Error, Sink};

    /// An image reader of the main converter as the BR3 converter's `Sectors`.
    struct Sectors(Box<dyn SectorReader>);

    impl ok_br3_converter::disc::Sectors for Sectors {
        fn raw(&self) -> bool {
            self.0.raw()
        }
        fn sectors(&self) -> u32 {
            self.0.sectors()
        }
        fn read_sector(&mut self, lba: u32, out: &mut [u8]) -> ok_br3_converter::anyhow::Result<()> {
            self.0.read_sector(lba, out).map_err(|e| ok_br3_converter::anyhow::anyhow!("{e}"))
        }
        fn source(&self) -> &'static str {
            self.0.source()
        }
    }

    /// The same sector reader handles ISO, MODE1 and MODE2 data tracks.
    pub(crate) fn volume_descriptor(image: Box<dyn SectorReader>) -> Option<[u8; 2048]> {
        Disc::new(Box::new(Sectors(image))).read_sector(16).ok()
    }

    /// The disc on `image`, checked to be the PS2 game.
    pub fn open(image: Box<dyn SectorReader>) -> Result<Disc, Error> {
        ok_br3_converter::runtime::open(Box::new(Sectors(image)))
    }
}
