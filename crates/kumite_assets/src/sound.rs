//! Playback requests interpreted by the engine audio service.
use std::path::{Path, PathBuf};
/// One sound to start: a WAV file, a volume (0..1) and the speed it plays at (1: its own rate).
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub file: PathBuf,
    pub volume: f32,
    pub speed: f32,
    /// Tekken 3: the SPU voice it plays on (SePlay 0x800753BC: code bits 13-10, voices 6 on player 2's one up), keyed
    /// off before; with no file it only keys it off (0x800755A4, 0x8004B770).
    pub voice: Option<u8>,
    /// A looping sample's loop point (seconds, audio/index.json `loop`): it plays on until its voice is keyed off.
    pub loop_at: Option<f64>,
}

/// A music track as its game's sound driver plays it: the file, whether it loops, where it starts and where a loop
/// goes back to (seconds), its level (1: the file's own).
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub file: PathBuf,
    pub looped: bool,
    pub start: f64,
    pub loop_at: f64,
    pub gain: f32,
}

impl Track {
    /// A file from its start, at its own level.
    pub fn plain(file: &Path, looped: bool) -> Self {
        Self { file: file.to_path_buf(), looped, start: 0.0, loop_at: 0.0, gain: 1.0 }
    }
}
