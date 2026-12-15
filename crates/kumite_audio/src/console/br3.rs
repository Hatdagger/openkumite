//! The PS2 game's sound driver (engine addition): its IOP module's effect player and music stream, as the engine's
//! mixer plays them.
//!
//! State: presentation (the driver's voices and banks; the game's state never reads it)
//!
//! The game's program sends its sound commands to an IOP module (SSM, "Spu_Sound_Manager" 1.42); `fight::br3::sound`
//! records them (`SoundCmd`) and `Br3Sound::apply` does what that module does with them, ported from its code:
//! - a bank's files (`cfgReadFile` 0x23b0) become a `formats::br3_snd::SeBank` in their slot; slot 0's COMM chunk
//!   gives every slot's voice shift and the effects' volume.
//! - a request (`sePlayEntry` 0x9abc) takes the bank slot from its parameters (or the list's word), checks the
//!   entry, finds a voice (`seSearchVoiceNo` 0xb14c: the entry's two voice masks shifted by the slot's shift, the
//!   first free voice in mask order, else the oldest voice of the same number, else the oldest of another, among
//!   those whose priority is not above the entry's) and keys it on with the entry's sample (`seEntryJob` 0xb6b8)
//!   and registers (`seSetSpuReg` 0xbe2c: volume = request x entry x sample / 127^2 x three global volumes x the
//!   bank's / 127^4, pan = request + entry - 0x80 +- the sample's, both through `sysComputeRegVol` 0x1740's sine
//!   table; pitch from the request's and the entry's cents around the sample's centre note, `sceSdNote2Pitch`, x
//!   the VAG's rate / 48000; ADSR1 the sample's, ADSR2 the sample's with release rate 2).
//! - a stop (`seGetEntryID` 0xa35c then `sePlayStop` 0x9f30) keys off the first voice playing that entry.
//! - the effects' volume (0x30e `seSetMasterVol` 0xa8bc) and the mono mode (0x105 `sysSetSndMode` 0x14ac, its
//!   `seSetSndMode`) set every voice playing again (`seSetSpuFlag(1)` 0xd15c: VOLL / VOLR computed anew by
//!   `seSetSpuReg`). No other command the game sends changes a voice once keyed on (`seSetParam`, 0x311, is never
//!   sent).
//! - the reverb: a voice goes into its core's effect (VMIXEL / VMIXER, `seSetSpuReg` 0xc86c) when its entry has
//!   flag 2 or its request a nonzero reverb byte (parameter flag 8). The effect itself: 0x104 `effSetParam(mask,
//!   bytes)` (0x19038) gives each core of the mask a depth (EVOL = depth x 0x7fff / 127, signed), a libsd mode
//!   (0 off, 1 room, 2..4 studio A..C, 5 hall, 6 space, 7 echo, 8 delay, 9 pipe), a delay and a feedback, then
//!   `effInitCore` (0x18d2c): effect off, `sceSdSetEffectAttr` (depth 0), the area cleared, `effOn`; 0x10b with
//!   1 / 2 is `effOn` (0x18e3c: with a mode, the core's effect enabled and EVOL set) / `effOff` (0x18f64: disabled,
//!   EVOL 0). The game sends 0x10b (3, 2) at its start and 0x104 (3, [0x32, 4, 0, 0]) as a fight starts: studio C
//!   on both cores, EVOL 0x3264. The SPU2's reverb as the hardware runs it is `audio::reverb`.
//! - the music is the disc's stream (`pcmPlayEntry` 0xec48): the install's converted track of the same name. Its
//!   volume register (`pcmSpuSetVolume` 0x126a8) is the master (0x405, `pcmSetMasterVol`) x its fade's volume;
//!   0x401 (`pcmPlayStop(stream, fade)`) with a positive fade counts `fade` ticks down (`pcmFdoutJob` 0x115d8, one
//!   per 1/60 s, after the tick's commands): the volume count x 127 / fade, the stream stopped at 0; else it
//!   stops at once. 0x406 (0, 1 / 2) pauses / resumes it; the stream is dry (its MMIX wet bits only with its own
//!   reverb parameter, which the game does not set).
//!
//! The queries the game sends are silent: 0x102 `sysGetStatus`, 0x107 `sysGetVersion`, 0x108 `sysGetMemInfo`,
//! 0x302 `seGetStatus`, 0x303 `seGetEntryID`, 0x407 `pcmGetTransStatus`.
//!
//! Not modelled: the cores' master volumes (MVOL, from the configuration) and core 0's output through core 1's
//! external input (both dry: neither changes the sound but for its level); the stream's mono conversion
//! (`pcmChgMono`: the whole output is mixed to mono instead).

use super::{Audio, SpuVoice};
use kumite_assets::console::formats::br3_snd::{Layout, SeBank, SeEntry, SeSound};
use kumite_assets::console::formats::music::Music;
use kumite_assets::console::output::br3_sound::{SeParam, SoundCmd};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

/// `sysMathSin`'s table (SSM 0x19a24): sin(degrees) x 1000, 0..89 (the module's own values, 71 included).
const SIN: [i32; 90] = [
    0, 17, 35, 52, 70, 87, 105, 122, 139, 156, 174, 191, 208, 225, 242, 259, 276, 292, 309, 326, 342, 358, 375, 391, 407, 423, 438, 454, 469, 485, 500, 515, 530, 545, 559, 574, 588, 602, 616, 629,
    643, 656, 669, 682, 695, 707, 719, 731, 743, 755, 766, 777, 788, 799, 809, 819, 829, 839, 848, 857, 866, 875, 883, 891, 899, 906, 914, 921, 927, 933, 940, 956, 951, 956, 961, 966, 970, 974, 978,
    982, 985, 988, 990, 993, 995, 996, 998, 999, 999, 1000,
];

/// The SPU2's voices (two cores of 24).
const VOICES: usize = 48;

/// A hardware voice as the driver keeps it (its 0x64-byte record at 0x1c288).
#[derive(Clone, Default)]
struct Voice {
    /// the mixer's voice, while the driver has it keyed on
    mixer: Option<u32>,
    number: u32,
    bank: u32,
    priority: i8,
    /// the request's id (the driver's counter): the older, the smaller
    id: u32,
    /// what its volumes are computed from again while it plays (the record's +0x4c.. and the entry's copies)
    req: Request,
    entry: Option<SeEntry>,
}

/// A request's own volume, pan, pitch and reverb (its sub-record, `sePlayEntry`'s defaults 0x7f, 0x40, 0, 0).
#[derive(Clone, Copy, Default)]
struct Request {
    volume: i8,
    pan: i8,
    pitch: i16,
    reverb: u8,
}

/// A core's effect record (the driver's 16 bytes per core at its work + 0x12c, `effSetParam` 0x19038): +8 / +0xa
/// EVOLL / EVOLR, +0xc mode, +0xd delay, +0xe feedback.
#[derive(Clone, Copy, Default)]
struct Effect {
    depth: i16,
    mode: i8,
    delay: u8,
    feedback: u8,
}

/// The driver.
pub struct Br3Sound {
    banks: [Option<SeBank>; 5],
    /// slot 0's COMM chunk (else every slot at shift 0, volume 0x7f)
    layout: Layout,
    /// each slot's volume as loaded (the bank's SE__ volume x the layout's, `cfgReadFile` 0x30c0)
    bank_volume: [i32; 5],
    voices: [Voice; VOICES],
    counter: u32,
    /// the global volumes: the master (seWork + 2, the options' 0x30e), the fade and the pause (0x7f)
    master: i32,
    fade: i32,
    pause: i32,
    mono: bool,
    /// where the converted music is (`<install>/audio/music`)
    music_dir: PathBuf,
    /// the track being decoded (the stream's start), played once ready
    music_pending: Option<Receiver<Option<Music>>>,
    /// the cores' effect records
    effect: [Effect; 2],
    /// the stream's volumes (its record at 0x1d7a4): the master (`pcmSetMasterVol`, 0x405) and the fade's (+0x130);
    /// the fade-out's length and its count of ticks left (+0x128 / +0x12c, `pcmFdoutJob` 0x115d8), 0: none
    music_master: i32,
    music_fade: i32,
    fade_len: i32,
    fade_count: i32,
    music_paused: bool,
}

impl Br3Sound {
    pub fn new(music_dir: PathBuf) -> Self {
        Self {
            banks: Default::default(),
            layout: Layout { wave_base: [0, 1, 2, 3, 4], voice_shift: [0; 5], volume: 0x7f },
            bank_volume: [0x7f; 5],
            voices: std::array::from_fn(|_| Voice::default()),
            counter: 0,
            master: 0x7f,
            fade: 0x7f,
            pause: 0x7f,
            mono: false,
            music_dir,
            music_pending: None,
            effect: [Effect::default(); 2],
            music_master: 0x7f,
            music_fade: 0x7f,
            fade_len: 0,
            fade_count: 0,
            music_paused: false,
        }
    }

    /// The commands of a frame, in order; then a decoded track started.
    pub fn apply(&mut self, audio: &mut Audio, cmds: impl IntoIterator<Item = SoundCmd>) {
        for c in cmds {
            audio.log(|| format!("br3 {c:?}").chars().take(160).collect());
            match c {
                SoundCmd::LoadBank { slot, cfg, wfp } => self.load_bank(audio, slot, &cfg, &wfp),
                SoundCmd::Play { number, bank, param } => self.play(audio, number, bank, param),
                SoundCmd::StopEntry { number, bank } => {
                    // the first voice playing it (`seGetEntryID` scans in voice order)
                    let k = (0..VOICES).find(|&k| self.busy(audio, k) && self.voices[k].number == number && self.voices[k].bank == bank);
                    if let Some(id) = k.and_then(|k| self.voices[k].mixer) {
                        audio.stop(id);
                    }
                }
                SoundCmd::StopAll => {
                    for v in &self.voices {
                        if let Some(id) = v.mixer {
                            audio.stop(id);
                        }
                    }
                }
                SoundCmd::SeVolume(v) => {
                    // `seSetMasterVol` (0xa8bc, its queued command 0x6d): the volume, then every voice playing set
                    // again (`seSetSpuFlag(1)`: their VOLL / VOLR by `seSetSpuReg`)
                    self.master = (v as i32).clamp(0, 0x7f);
                    self.refresh_volumes(audio);
                }
                SoundCmd::SoundMode(m) => {
                    // the effects' pan centred (`seSetSndMode`: its command 0x6c sets the voices playing again) and
                    // the stream mixed to mono (`pcmSetSndMode`)
                    self.mono = m != 0;
                    audio.set_mono(self.mono);
                    self.refresh_volumes(audio);
                }
                SoundCmd::Effect { mask, param } => self.effect_param(audio, mask, param),
                SoundCmd::EffectSwitch { mask, on } => {
                    for core in (0..2).filter(|c| mask & (1 << c) != 0) {
                        if on {
                            self.effect_on(audio, core);
                        } else {
                            audio.spu_effect(core, false, [0; 2]);
                        }
                    }
                }
                SoundCmd::Music { name } => self.music(audio, &name),
                SoundCmd::MusicStop { fade } => {
                    // `pcmPlayStopSub` (0x12cb8): a positive fade queues the fade-out (command 0x68: its length and
                    // count), else the stream stops at once (0x67)
                    if (fade as i32) > 0 {
                        (self.fade_len, self.fade_count) = (fade as i32, fade as i32);
                    } else {
                        self.music_pending = None;
                        self.fade_len = 0;
                        audio.stop_music();
                    }
                }
                SoundCmd::MusicVolume(v) => {
                    // `pcmSetMasterVol` (0xfa08, command 0x6e): 0..0x7f
                    self.music_master = (v as i32).clamp(0, 0x7f);
                    self.music_volume(audio);
                }
                SoundCmd::MusicPause(on) => {
                    self.music_paused = on;
                    audio.pause_music(on);
                }
                // a movie's start stops the stream (the program's 0x1ce7b8 turns before it); its own sound is the
                // movie's track
                SoundCmd::Movie { bytes, .. } => {
                    self.music_pending = None;
                    self.fade_len = 0;
                    audio.stop_music();
                    if let Some(bytes) = bytes {
                        self.movie_sound(audio, bytes.0);
                    }
                }
                SoundCmd::MoviePause(on) => audio.pause_music(on),
            }
        }
        self.fade_tick(audio);
        if let Some(rx) = &self.music_pending {
            match rx.try_recv() {
                Ok(m) => {
                    self.music_pending = None;
                    if let Some(m) = m {
                        audio.play_music(Arc::new(m), true);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.music_pending = None,
            }
        }
    }

    /// A movie's sound (its `.PSS`'s PCM track) played as the stream, once decoded.
    fn movie_sound(&mut self, audio: &mut Audio, bytes: Arc<[u8]>) {
        let _ = audio;
        let (tx, rx) = std::sync::mpsc::channel();
        self.music_pending = Some(rx);
        let job = move || {
            let m = match kumite_assets::console::formats::pss::read_audio(bytes) {
                Ok(Some(a)) if a.channels == 2 => Some(Music { pcm: a.samples, rate: a.rate }),
                Ok(Some(a)) if a.channels == 1 => Some(Music { pcm: a.samples.iter().flat_map(|&s| [s, s]).collect(), rate: a.rate }),
                Ok(_) => None,
                Err(e) => {
                    log::warn!("br3: movie sound: {e}");
                    None
                }
            };
            let _ = tx.send(m);
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(job);
        #[cfg(target_arch = "wasm32")]
        job();
    }

    /// `cfgReadFile`: the bank into its slot (slot 0's layout taken first, as the reader does).
    fn load_bank(&mut self, audio: &Audio, slot: u32, cfg: &[u8], wfp: &[u8]) {
        let Some(s) = (slot < 5).then_some(slot as usize) else { return };
        // the slot's voices of the bank it replaces
        for v in self.voices.iter_mut().filter(|v| v.bank == slot) {
            if let Some(id) = v.mixer.take() {
                audio.kill(id);
            }
        }
        match SeBank::parse(cfg, wfp) {
            Ok(b) => {
                if s == 0 {
                    self.layout = b.layout.unwrap_or(Layout { wave_base: [0, 1, 2, 3, 4], voice_shift: [0; 5], volume: 0x7f });
                }
                self.bank_volume[s] = b.volume as i32 * self.layout.volume as i8 as i32 / 127;
                self.banks[s] = Some(b);
            }
            Err(e) => {
                log::warn!("br3: sound bank {slot}: {e}");
                self.banks[s] = None;
            }
        }
    }

    /// The voice `k` is playing (the driver's states 2 / 3: until its sample or its release ends).
    fn busy(&self, audio: &Audio, k: usize) -> bool {
        self.voices[k].mixer.is_some_and(|id| audio.is_playing(id))
    }

    /// `seSearchVoiceNo`: the voice the entry `e` of request `number` takes in slot `bank`.
    fn search_voice(&self, audio: &Audio, number: u32, bank: usize, e: &SeEntry) -> Option<usize> {
        if e.flags & 1 != 0 {
            // a fixed voice (+0xc + 0x30: the MIDI players' range); no bank of the game has one
            return None;
        }
        let shift = (self.layout.voice_shift[bank] & 31) as u32;
        let (mut same, mut same_id) = (None, self.counter.wrapping_add(1));
        let (mut other, mut other_id) = (None, self.counter.wrapping_add(1));
        let mut acc = 0u32;
        for g in 0..2 {
            acc |= e.masks[g] << shift;
            let mut bit = if acc & 0xfff == 0 { 12 } else { 0 };
            while acc != 0 && bit < 24 {
                if acc & (1 << bit) != 0 {
                    acc &= !(1 << bit);
                    let k = g * 24 + bit;
                    let v = &self.voices[k];
                    if !self.busy(audio, k) {
                        return Some(k);
                    }
                    if e.priority >= v.priority {
                        if v.number == number {
                            if v.id < same_id {
                                (same, same_id) = (Some(k), v.id);
                            }
                        } else if v.id < other_id {
                            (other, other_id) = (Some(k), v.id);
                        }
                    }
                }
                bit += 1;
            }
            acc = ((acc as i32) >> 24) as u32;
        }
        same.or(other)
    }

    /// `sePlayEntry` then `seEntryJob` and `seSetSpuReg` for request `number`.
    fn play(&mut self, audio: &mut Audio, number: u32, bank: u32, param: Option<SeParam>) {
        let mut bank = bank as i32;
        let mut req = Request { volume: 0x7f, pan: 0x40, pitch: 0, reverb: 0 };
        if let Some(p) = param {
            if p.flags & 0x20 != 0 {
                bank = p.bank as i32;
            }
            if p.flags & 1 != 0 {
                req.volume = p.volume as i8;
            }
            if p.flags & 2 != 0 {
                req.pan = (p.pan as i8).max(0);
            }
            if p.flags & 4 != 0 {
                req.pitch = p.pitch.clamp(-12000, 2400);
            }
            if p.flags & 8 != 0 {
                req.reverb = p.reverb;
            }
        }
        if !(0..5).contains(&bank) {
            return;
        }
        let b = bank as usize;
        let Some(e) = self.banks[b].as_ref().and_then(|k| k.entries.get(number as usize)).and_then(|e| e.clone()) else { return };
        let Some(k) = self.search_voice(audio, number, b, &e) else { return };
        if let Some(id) = self.voices[k].mixer.take() {
            audio.kill(id);
        }
        self.counter = self.counter.wrapping_add(1);
        self.voices[k] = Voice { mixer: None, number, bank: bank as u32, priority: e.priority, id: self.counter, req, entry: None };
        if k >= 0x30 {
            return;
        }
        let Some(s) = e.sound.as_ref() else { return };
        let (l, r) = self.volumes(req, &e, s, self.bank_volume[b]);
        let v = SpuVoice {
            pitch: pitch(req.pitch, e.pitch, s),
            gain: [spu_volume(l), spu_volume(r)],
            adsr1: s.adsr1,
            adsr2: (s.adsr2 & 0xffc0) | 2,
            // voices 0..23 are core 0's
            core: (k >= 24) as u8,
            // VMIXEL / VMIXER (`seSetSpuReg` 0xc86c): the entry's reverb flag (`seEntryJob`'s +0x48) or the
            // request's reverb byte (+0x50)
            wet: e.flags & 2 != 0 || req.reverb != 0,
        };
        self.voices[k].mixer = audio.play_spu(s.sample.clone(), v);
        self.voices[k].entry = Some(e);
    }

    /// `seSetSpuFlag(1)` then `seSetSpuReg`'s volumes: every voice playing has its VOLL / VOLR computed again (the
    /// master volume or the mode changed).
    fn refresh_volumes(&self, audio: &Audio) {
        for (k, v) in self.voices.iter().enumerate() {
            let (Some(id), Some(e)) = (v.mixer, v.entry.as_ref()) else { continue };
            let Some(s) = e.sound.as_ref() else { continue };
            if !self.busy(audio, k) {
                continue;
            }
            let (l, r) = self.volumes(v.req, e, s, self.bank_volume[v.bank as usize % 5]);
            audio.set_spu_gain(id, [spu_volume(l), spu_volume(r)]);
        }
    }

    /// `effSetParam(mask, p)` (0x19038): each core of `mask` takes the depth (EVOL = p[0] x 0x7fff / 127), the
    /// mode, the delay and the feedback, then (its thread, once the streams using the effect area are stopped)
    /// `effInitCore` (0x18d2c): the effect off, `sceSdSetEffectAttr` with the mode (depth 0), the area cleared,
    /// `effOn`. Without the bytes it only answers its state.
    fn effect_param(&mut self, audio: &Audio, mask: u32, param: Option<[u8; 4]>) {
        let Some(p) = param else { return };
        for core in (0..2).filter(|c| mask & (1 << c) != 0) {
            let depth = p[0] as i8 as i32;
            self.effect[core] = Effect { depth: (((depth << 15) - depth) / 127) as i16, mode: p[1] as i8, delay: p[2], feedback: p[3] };
            audio.spu_effect(core, false, [0; 2]);
            let e = self.effect[core];
            audio.spu_effect_mode(core, e.mode as i32 as u32, e.delay as u32, e.feedback as u32);
            self.effect_on(audio, core);
        }
    }

    /// `effOn` (0x18e3c) for one core: with a mode set, the core's effect enabled and its EVOLL / EVOLR the record's.
    fn effect_on(&self, audio: &Audio, core: usize) {
        let e = self.effect[core];
        if e.mode != 0 {
            audio.spu_effect(core, true, [e.depth; 2]);
        }
    }

    /// The stream's volume register (`pcmSpuSetVolume` 0x126a8, BVOLL / BVOLR) as the music's gain: the entry's,
    /// fade, request and pause volumes (all 0x7f but the fade) / 127^3, x the master and the global volume (0x7f) /
    /// 127^2, x 0x7fff / 127; at the centre pan both sides take it.
    fn music_volume(&self, audio: &mut Audio) {
        let vol = 0x7f * self.music_fade * 0x7f * 0x7f / 2_048_383;
        let vol = vol * self.music_master * 0x7f / 16129;
        let reg = vol * 0x7fff / 127;
        audio.set_music_scale(reg as f32 / 32767.0);
    }

    /// `pcmFdoutJob` (0x115d8), each tick of the driver while the stream plays: the fade's count down by one; its
    /// volume count x 127 / length, the stream stopped when the count reaches 0.
    fn fade_tick(&mut self, audio: &mut Audio) {
        if self.fade_len <= 0 || self.music_paused {
            return;
        }
        self.fade_count = (self.fade_count - 1).max(0);
        if self.fade_count != 0 {
            let v = self.fade_count * 127 / self.fade_len;
            if v != self.music_fade {
                self.music_fade = v;
                self.music_volume(audio);
            }
        } else {
            self.fade_len = 0;
            self.music_pending = None;
            audio.stop_music();
        }
    }

    /// `seSetSpuReg`'s volumes (0xc24c..0xc56c): the VOLL / VOLR registers.
    fn volumes(&self, req: Request, e: &SeEntry, s: &SeSound, bank_volume: i32) -> (u16, u16) {
        let mut pan = req.pan as i32 + (e.pan as i32 - 0x80);
        let mut sign = 1;
        if s.pan < 0 {
            pan -= s.pan as i32;
            sign = -1;
        } else {
            pan += s.pan as i32;
        }
        pan = if pan < 0 { 0 } else { pan.min(0x7f) };
        if self.mono {
            pan = 0x40;
            sign = 1;
        }
        let vol = req.volume as i32 * e.volume as i32 * s.volume as i32 / 16129;
        let vol = vol * self.fade * self.master * bank_volume / 2_048_383;
        let vol = (vol * self.pause / 127).abs();
        if req.volume < 0 || e.volume < 0 {
            sign = -1;
        }
        let (l, r) = reg_vol(vol, pan, 0x3fff);
        ((l & 0x7fff) as u16, ((r * sign) & 0x7fff) as u16)
    }

    /// The stream started: the install's track of the file's name, decoded aside and played once ready (looped).
    fn music(&mut self, audio: &mut Audio, name: &str) {
        audio.stop_music();
        // a new entry plays at the fade's full volume
        self.fade_len = 0;
        self.music_fade = 0x7f;
        self.music_volume(audio);
        let stem = name.rsplit(['\\', '/']).next().unwrap_or(name);
        let stem = stem.split('.').next().unwrap_or(stem).to_ascii_uppercase();
        let path = self.music_dir.join(format!("{stem}.adp"));
        let (tx, rx) = std::sync::mpsc::channel();
        let decode = move || {
            let m = kumite_fs::read(&path).map_err(|e| e.to_string()).and_then(|b| kumite_assets::console::formats::adp::decode(&b));
            let _ = tx.send(m.map_err(|e| log::warn!("br3: music {}: {e}", path.display())).ok());
        };
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(decode);
        #[cfg(target_arch = "wasm32")]
        decode();
        self.music_pending = Some(rx);
    }
}

/// `sysComputeRegVol(vol, pan, max)`: the left and right volumes, by the sine table at pan x 90 / 128 degrees.
fn reg_vol(vol: i32, pan: i32, max: i32) -> (i32, i32) {
    let a = pan * 90 / 128;
    let c = if a == 45 { 44 } else { a };
    let l = SIN[(89 - c).clamp(0, 89) as usize] * vol / 1000;
    let r = SIN[a.clamp(0, 89) as usize] * vol / 1000;
    (max * l / 127, max * r / 127)
}

/// A 15-bit SPU2 volume register as a gain: 0x3fff about 1.0, 0x4000.. negative (phase inverted).
fn spu_volume(reg: u16) -> f32 {
    let v = ((reg << 1) as i16 >> 1) as f32;
    v / 16384.0
}

/// `seSetSpuReg`'s pitch (0xc5a8..0xc76c): the request's and the entry's cents around the sample's centre note
/// (`sceSdNote2Pitch`), times the VAG's rate / 48000: the PITCH register.
fn pitch(req: i16, entry: i16, s: &SeSound) -> u16 {
    let p = req as i32 + entry as i32;
    let t = p / 100;
    let mut note = t + s.center as i8 as i32;
    let mut fine = ((p - t * 100) << 7) / 100 + s.fine as i8 as i32;
    if fine < 0 {
        fine += 128;
        note -= 1;
    }
    let ratio = note2pitch(s.center as i32, s.fine as i32, note, fine);
    ((s.rate as u32 * ratio) / 48000).min(0x3fff) as u16
}

/// `sceSdNote2Pitch(centre note, centre fine, note, fine)`: 0x1000 x 2^((note - centre + (fine + centre fine) /
/// 128) / 12).
fn note2pitch(center: i32, center_fine: i32, note: i32, fine: i32) -> u32 {
    let semis = (note - center) as f64 + (fine + center_fine) as f64 / 128.0;
    (4096.0 * (semis / 12.0).exp2()).min(65535.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use kumite_assets::console::formats::br3_snd::tests::synthetic;

    #[test]
    fn centre_pan_and_full_volumes() {
        // pan 0x40: 45 degrees: both sides sin(45) = 0.707 of the volume
        // 707 x 127 / 1000 = 89, x 0x3fff / 127
        assert_eq!(reg_vol(127, 0x40, 0x3fff), (11481, 11481));
        let (l, r) = reg_vol(127, 0, 0x3fff);
        assert!(l > 0x3f00 && r == 0);
        assert!((spu_volume(0x3fff) - 1.0).abs() < 1e-3);
        assert!(spu_volume(0x7fff) < 0.0);
    }

    #[test]
    fn pitch_follows_cents() {
        let (c, w) = synthetic();
        let b = SeBank::parse(&c, &w).unwrap();
        let s = b.entries[0].as_ref().unwrap().sound.clone().unwrap();
        // 16000 Hz at the centre: 16000 / 48000 x 0x1000
        assert_eq!(pitch(0, 0, &s), (16000 * 4096 / 48000) as u16);
        // an octave up doubles it, -600 cents (the entry's) is half an octave down
        assert_eq!(pitch(1200, 0, &s), (2 * 16000 * 4096 / 48000) as u16);
        let down = pitch(0, -600, &s) as f64 / (16000.0 * 4096.0 / 48000.0);
        assert!((down - 0.5f64.sqrt()).abs() < 1e-3);
    }

    #[test]
    fn requests_take_the_entry_voices() {
        let (c, w) = synthetic();
        let mut audio = Audio::offline(48000.0);
        let mut d = Br3Sound::new(PathBuf::new());
        d.apply(&mut audio, [SoundCmd::LoadBank { slot: 0, cfg: c, wfp: w }]);
        let param = SeParam { flags: 0x20, bank: 0, ..Default::default() };
        d.apply(&mut audio, [SoundCmd::Play { number: 0, bank: 0, param: Some(param) }, SoundCmd::Play { number: 0, bank: 0, param: Some(param) }]);
        // mask 0xff: voices 0 then 1; the entry's volume 0x73 x the sample's 0x6e at the centre
        assert!(d.voices[0].mixer.is_some() && d.voices[1].mixer.is_some());
        assert_eq!((d.voices[0].id, d.voices[1].id), (1, 2));
        let e = d.banks[0].as_ref().unwrap().entries[0].clone().unwrap();
        let (l, r) = d.volumes(Request { volume: 0x7f, pan: 0x40, pitch: 0, reverb: 0 }, &e, e.sound.as_ref().unwrap(), 0x7f);
        let vol = 0x7f * 0x73 * 0x6e / 16129;
        assert_eq!((l as i32, r as i32), reg_vol(vol, 0x40, 0x3fff));
        // missing entries and slots are dropped
        d.apply(&mut audio, [SoundCmd::Play { number: 1, bank: 0, param: Some(param) }, SoundCmd::Play { number: 0, bank: 3, param: None }]);
        assert!(d.voices[2].mixer.is_none());
        // the samples end: the voices free again
        let _ = audio.render_offline(4800);
        assert!(!d.busy(&audio, 0) && !d.busy(&audio, 1));
    }

    /// The synthetic bank with a louder sample (shift 0: 4096 for its first 28 samples), loaded; the driver and an
    /// offline mixer at the SPU2's rate.
    fn loud_driver() -> (Br3Sound, Audio) {
        let (c, mut w) = synthetic();
        w[0x10] = 0;
        let mut audio = Audio::offline(48000.0);
        let mut d = Br3Sound::new(PathBuf::new());
        d.apply(&mut audio, [SoundCmd::LoadBank { slot: 0, cfg: c, wfp: w }]);
        (d, audio)
    }

    fn energy(s: &[f32]) -> f32 {
        s.iter().map(|x| x * x).sum()
    }

    #[test]
    fn the_effect_leaves_a_reverb_tail() {
        let param = SeParam { flags: 0x20, bank: 0, ..Default::default() };
        let play = SoundCmd::Play { number: 0, bank: 0, param: Some(param) };
        // the game's boot (0x10b: both cores' effect off) and its fight's 0x104 (depth 0x32, mode 4: studio C)
        let (mut d, mut audio) = loud_driver();
        d.apply(&mut audio, [SoundCmd::EffectSwitch { mask: 3, on: false }, SoundCmd::Effect { mask: 3, param: Some([0x32, 4, 0, 0]) }]);
        assert_eq!((d.effect[0].depth, d.effect[1].mode), (12900, 4));
        d.apply(&mut audio, [play.clone()]);
        let dry_part = audio.render_offline(4800);
        assert!(!d.busy(&audio, 0));
        let tail = audio.render_offline(9600);
        assert!(energy(&dry_part) > 0.0 && energy(&tail) > 0.0);
        // switched off (0x10b, 2): no tail
        let (mut d, mut audio) = loud_driver();
        d.apply(&mut audio, [SoundCmd::Effect { mask: 3, param: Some([0x32, 4, 0, 0]) }, SoundCmd::EffectSwitch { mask: 3, on: false }]);
        d.apply(&mut audio, [play.clone()]);
        let dry = audio.render_offline(4800);
        assert_eq!(energy(&audio.render_offline(9600)), 0.0);
        // the dry part is the same: the reverb only adds
        assert!(dry.iter().zip(&dry_part).take(40).all(|(a, b)| a == b));
        // an entry without the reverb flag and a request without reverb stay dry
        let (mut d, mut audio) = loud_driver();
        if let Some(e) = d.banks[0].as_mut().and_then(|b| b.entries[0].as_mut()) {
            e.flags &= !2;
        }
        d.apply(&mut audio, [SoundCmd::Effect { mask: 3, param: Some([0x32, 4, 0, 0]) }, play.clone()]);
        let _ = audio.render_offline(4800);
        assert_eq!(energy(&audio.render_offline(9600)), 0.0);
        // ... unless the request asks for it (flags 8, its reverb byte)
        let wet = SeParam { flags: 0x28, bank: 0, reverb: 1, ..Default::default() };
        d.apply(&mut audio, [SoundCmd::Play { number: 0, bank: 0, param: Some(wet) }]);
        let _ = audio.render_offline(4800);
        assert!(energy(&audio.render_offline(9600)) > 0.0);
    }

    #[test]
    fn the_master_volume_reaches_the_voices_playing() {
        let (mut d, mut audio) = loud_driver();
        // a long attack (ADSR1's attack rate 0x7f: the level never rises) keeps the voice playing; its gains
        if let Some(s) = d.banks[0].as_mut().and_then(|b| b.entries[0].as_mut()).and_then(|e| e.sound.as_mut()) {
            s.adsr1 = 0x7fff;
        }
        let param = SeParam { flags: 0x20, bank: 0, ..Default::default() };
        d.apply(&mut audio, [SoundCmd::Play { number: 0, bank: 0, param: Some(param) }]);
        let id = d.voices[0].mixer.unwrap();
        let gain = |audio: &Audio| audio.mixer.lock().unwrap().voices.iter().find(|v| v.id == id).map(|v| v.gain[0]);
        let before = gain(&audio).unwrap();
        d.apply(&mut audio, [SoundCmd::SeVolume(0x3f)]);
        let after = gain(&audio).unwrap();
        assert!(after > 0.0 && after < before * 0.6, "{before} {after}");
        d.apply(&mut audio, [SoundCmd::SeVolume(0)]);
        assert_eq!(gain(&audio), Some(0.0));
    }

    #[test]
    fn the_stream_fades_out_over_its_ticks() {
        let mut audio = Audio::offline(48000.0);
        let mut d = Br3Sound::new(PathBuf::new());
        d.apply(&mut audio, [SoundCmd::MusicVolume(0x7f)]);
        assert!((audio.music_scale - 1.0).abs() < 1e-6);
        // 4 ticks: 3 x 127 / 4, 2 x 127 / 4, 127 / 4, then stopped
        d.apply(&mut audio, [SoundCmd::MusicStop { fade: 4 }]);
        let reg = |v: i32| (v * 0x7f / 127 * 0x7fff / 127) as f32 / 32767.0;
        assert_eq!(audio.music_scale, reg(95));
        d.apply(&mut audio, []);
        assert_eq!(audio.music_scale, reg(63));
        d.apply(&mut audio, []);
        assert_eq!(audio.music_scale, reg(31));
        assert_eq!(d.fade_len, 4);
        d.apply(&mut audio, []);
        assert_eq!(d.fade_len, 0);
        // the next stream plays at full volume
        d.apply(&mut audio, [SoundCmd::Music { name: "STR\\NONE.PCM".into() }]);
        assert!((audio.music_scale - 1.0).abs() < 1e-6);
        // no fade: stopped at once
        d.apply(&mut audio, [SoundCmd::MusicStop { fade: 0 }]);
        assert_eq!((d.fade_len, d.music_pending.is_none()), (0, true));
    }
}
