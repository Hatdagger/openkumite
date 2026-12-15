//! The game's movies (engine addition): what its stream library does on the PS2 (0x1c9e64: the MPEG decoder on the
//! IPU, its threads, the disc's reads, a loop of its own frames until the movie ends) done as the engine's movie
//! state: the movie's file (`movies/<NAME>.PSS`, the disc's `STR/<NAME>.PSS` the converter copies) read, its pictures
//! counted, the game held while it shows (`front_frame` runs no task, as the program's loop runs none), the skip as
//! the play loop checks it (0x20de10: 0 start pauses and resumes, 0x40 skips; 1 any button but select / start skips;
//! 2 a player's start in a fight's sense, 0x12c290(1); 4 start or cross skips at once; 3 none, the logos: the engine
//! lets start or cross skip them too; 0..2 only once 0x15 pictures are out), a looped movie (0x20de0c) again until
//! skipped. Movies asked for while one shows wait in turn.
//! The picture and the sound are the presentation's (`movie_picture`, the decoder in `formats::pss`).
//!
//! State: logic (the movie playing and those waiting: `Machine::movie`, `Machine::movie_queue`)

use super::Machine;
use std::sync::Arc;

/// The pictures a movie shows before a skip counts (the play loop's `a0 + 8 < 0x15`).
const SKIP_AFTER: u32 = 0x15;

/// A movie playing.
pub struct MoviePlay {
    /// its name on the disc (`BR`, `ACT`, ...)
    pub name: String,
    /// the file's bytes (the decoder's input)
    pub bytes: Arc<[u8]>,
    /// its pictures in all and their rate
    pub pictures: u32,
    pub fps: f64,
    /// Display fields per second, independent of the encoded picture rate.
    display_hz: f64,
    /// the display frames it has shown (paused frames not counted)
    pub frame: u32,
    /// the skip check (0x20de10's value when it was asked for) and the loop (0x20de0c)
    pub skip: u32,
    pub looped: bool,
    pub paused: bool,
}

impl MoviePlay {
    /// The picture showing now.
    pub fn picture(&self) -> u32 {
        self.picture_index().min(self.pictures.saturating_sub(1))
    }

    fn picture_index(&self) -> u32 {
        (self.frame as f64 * self.fps / self.display_hz) as u32
    }
}

/// A PSS file's video pictures and their rate: the picture start codes (00 00 01 00) of the video stream's (0xe0)
/// payloads, walked through the program stream's packs and packets (MPEG-2 PES headers); the rate from the first
/// sequence header (29.97 when none).
pub fn pss_pictures(d: &[u8]) -> (u32, f64) {
    let (mut i, mut count, mut fps) = (0usize, 0u32, 30_000.0 / 1001.0);
    // the last three bytes of the video payload so far: start codes split across packets
    let mut tail = [0xffu8; 3];
    let mut seen_sequence = false;
    while i + 4 <= d.len() {
        if d[i] != 0 || d[i + 1] != 0 || d[i + 2] != 1 {
            i += 1;
            continue;
        }
        let id = d[i + 3];
        match id {
            0xb9 => break,
            0xba => {
                // MPEG-2 pack header: 14 bytes and its stuffing (MPEG-1: 12)
                if i + 14 > d.len() {
                    break;
                }
                i += if d[i + 4] & 0xc0 == 0x40 { 14 + (d[i + 13] & 7) as usize } else { 12 };
            }
            0xbb..=0xff => {
                if i + 6 > d.len() {
                    break;
                }
                let len = u16::from_be_bytes([d[i + 4], d[i + 5]]) as usize;
                let end = (i + 6 + len).min(d.len());
                if id == 0xe0 && i + 9 <= end {
                    let start = (i + 9 + d[i + 8] as usize).min(end);
                    let payload = &d[start..end];
                    let mut w = tail;
                    for &b in payload {
                        if w == [0, 0, 1] && b == 0 {
                            count += 1;
                        }
                        w = [w[1], w[2], b];
                    }
                    tail = w;
                    if let Some(r) = (!seen_sequence).then(|| sequence_rate(payload)).flatten() {
                        fps = r;
                        seen_sequence = true;
                    }
                }
                i = end;
            }
            _ => i += 4,
        }
    }
    (count, fps)
}

/// The frame rate of a sequence header (00 00 01 b3) in `p`.
fn sequence_rate(p: &[u8]) -> Option<f64> {
    let k = p.windows(4).position(|w| w == [0, 0, 1, 0xb3])?;
    let code = p.get(k + 7)? & 0xf;
    Some(match code {
        1 => 24_000.0 / 1001.0,
        2 => 24.0,
        3 => 25.0,
        4 => 30_000.0 / 1001.0,
        5 => 30.0,
        6 => 50.0,
        7 => 60_000.0 / 1001.0,
        8 => 60.0,
        _ => return None,
    })
}

impl Machine {
    /// 0x1c9e64's work for the engine: the movie named in the game's path `path` (`cdrom0:\STR\BR.PSS;1`) shown with
    /// the skip check 0x20de10 and the loop 0x20de0c as they are now; nothing when the install has no such movie.
    pub(crate) fn movie_start(&mut self, path: &str) {
        let name = path.rsplit(['\\', '/', ':']).next().unwrap_or(path);
        let name = name.split(['.', ';']).next().unwrap_or(name).to_ascii_uppercase();
        let skip = self.ram.r32(0x0020_de10);
        let looped = self.ram.r32(0x0020_de0c) != 0;
        if self.movie.is_some() {
            self.movie_queue.push((name, skip, looped));
            return;
        }
        self.movie_open(name, skip, looped);
    }

    fn movie_open(&mut self, name: String, skip: u32, looped: bool) {
        let Some(bytes) = self.files.movie(&name) else {
            log::info!("br3: movie {name}: not in the install");
            return;
        };
        let bytes: Arc<[u8]> = bytes.into();
        let (pictures, fps) = pss_pictures(&bytes);
        log::info!("br3: movie {name}: {pictures} pictures at {fps:.2}");
        if pictures == 0 {
            return;
        }
        self.sound_cmds.push(super::sound::SoundCmd::Movie { name: name.clone(), bytes: Some(super::sound::MovieFile(bytes.clone())) });
        let display_hz = if self.ram.europe { 50.0 } else { 60_000.0 / 1001.0 };
        self.movie = Some(MoviePlay { name, bytes, pictures, fps, display_hz, frame: 0, skip, looped, paused: false });
    }

    /// A display frame of the movie showing (`front_frame` runs nothing else while one shows): the skip check, the
    /// time, its end (the next movie waiting, if any). True while a movie shows.
    pub(crate) fn movie_frame(&mut self) -> bool {
        let Some(mv) = self.movie.as_mut() else { return false };
        // the pads' new presses, all pads (0x1f4d3c as 0x11f140 makes it)
        let pressed = (0..4u32).fold(0u16, |a, k| a | self.ram.r16(super::ram_map::PADS + 0x40 * k + 0xc));
        let ready = mv.picture() + 1 >= SKIP_AFTER;
        let skip_mode = mv.skip;
        let mut skipped = match skip_mode {
            0 if ready => {
                if pressed & 0x800 != 0 {
                    mv.paused = !mv.paused;
                    let paused = mv.paused;
                    self.sound_cmds.push(super::sound::SoundCmd::MoviePause(paused));
                }
                pressed & 0x40 != 0
            }
            1 if ready => pressed & 0xf9ff != 0,
            4 => pressed & 0x840 != 0,
            // engine addition: the logos (3, which the game lets nobody skip) skipped by start or cross
            3 => pressed & 0x840 != 0,
            _ => false,
        };
        if skip_mode == 2 && ready {
            skipped = self.f_12c290(1) != 0;
        }
        let Some(mv) = self.movie.as_mut() else { return false };
        if !mv.paused {
            mv.frame += 1;
        }
        self.draws.clear();
        self.draws3d.clear();
        let over = mv.picture_index() >= mv.pictures;
        if over && mv.looped && !skipped {
            mv.frame = 0;
            let (name, bytes) = (mv.name.clone(), mv.bytes.clone());
            self.sound_cmds.push(super::sound::SoundCmd::Movie { name, bytes: Some(super::sound::MovieFile(bytes)) });
            return true;
        }
        if over || skipped {
            let name = mv.name.clone();
            log::info!("br3: movie {name}: {}", if skipped { "skipped" } else { "over" });
            self.movie = None;
            self.sound_cmds.push(super::sound::SoundCmd::Movie { name, bytes: None });
            if !self.movie_queue.is_empty() {
                let (name, skip, looped) = self.movie_queue.remove(0);
                self.movie_open(name, skip, looped);
            }
        }
        true
    }

    /// The movie showing and its picture, for the presentation (None: no movie).
    pub fn movie_picture(&self) -> Option<(&str, &Arc<[u8]>, u32)> {
        self.movie.as_ref().map(|m| (m.name.as_str(), &m.bytes, m.picture()))
    }
}

#[test]
fn pictures_follow_encoded_rate_on_both_displays() {
    for (display_hz, fps, frame, picture) in [(50.0, 25.0, 50, 25), (50.0, 30_000.0 / 1001.0, 50, 29), (60_000.0 / 1001.0, 30_000.0 / 1001.0, 60, 30)] {
        let mut movie = MoviePlay { name: String::new(), bytes: Arc::default(), pictures: 60, fps, display_hz, frame, skip: 0, looped: false, paused: false };
        assert_eq!(movie.picture(), picture);
        movie.frame = 130;
        assert!(movie.picture_index() >= movie.pictures);
        assert_eq!(movie.picture(), movie.pictures - 1);
    }
}
