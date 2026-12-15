//! A BR3 demo (`fight::br3::demo`) drawn and mixed without a window into a video file (engine addition): each game
//! frame drawn as the app draws it (`present::br3_front::FrontView`) by the offscreen renderer at the video's size,
//! its sound through the game's sound driver (`audio::br3`) mixed offline, one video frame per game tick
//! and the matching audio samples (PAL 50 Hz, US 60 Hz); the frames to ffmpeg and the sound muxed in as `replay --video` does (`video_ffmpeg`).
//!
//! State: presentation (reads the machine's state, never writes it; the demo's run drives the machine)

use super::video_ffmpeg::{self, Codec, Encoder, TempFile};
use crate::games::bloody_roar::audio::br3::Br3Sound;
use crate::games::bloody_roar::audio::Audio;
use crate::games::bloody_roar::fight::br3::demo::{Demo, DemoRun};
use crate::games::bloody_roar::fight::br3::Machine;
use crate::games::bloody_roar::present::br3_front::FrontView;
use crate::games::bloody_roar::render::ConsolePass;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The mixer's rate.
const RATE: u32 = 48_000;
/// Frames read back at once.
const READBACK: usize = 3;

/// What `render_demo_video` makes.
pub struct Br3VideoOptions {
    /// the install (its `audio/music` for the music)
    pub data_dir: PathBuf,
    pub out: PathBuf,
    /// the video's size (even)
    pub size: (u32, u32),
    pub ffmpeg: Option<PathBuf>,
}

/// The demo `demo` played on `m` into the video `o.out`: the run itself (its log of screens and movies) when done.
pub fn render_demo_video(m: &mut Machine, demo: Demo, o: &Br3VideoOptions, progress: bool) -> Result<DemoRun, String> {
    let (w, h) = o.size;
    if w == 0 || h == 0 || w % 2 != 0 || h % 2 != 0 {
        return Err(format!("{w}x{h}: the size must be even and not 0"));
    }
    let codec = Codec::H264;
    let format = codec.muxer(&o.out)?;
    let out = video_ffmpeg::output_path(&o.out)?;
    let ffmpeg = video_ffmpeg::find(o.ffmpeg.as_deref())?;
    let mut r = pollster::block_on(ConsolePass::offscreen(w, h, READBACK))?;
    let mut view = FrontView::default();
    let mut audio = Audio::offline(RATE as f64);
    let mut snd = Br3Sound::new(o.data_dir.join("audio/music"));
    let (video_tmp, audio_tmp) = (TempFile::beside(&out, "video", codec.temp_ext()), TempFile::beside(&out, "sound", "f32"));
    let encoder = video_ffmpeg::video_encoder(&ffmpeg, codec, w, h);
    let hz = m.frame_rate();
    let mut enc = Encoder::start(&ffmpeg, encoder, w, h, hz, video_ffmpeg::default_bitrate(w, h), &video_tmp.0)?;
    let mut pcm = std::io::BufWriter::new(std::fs::File::create(&audio_tmp.0).map_err(|e| format!("{}: {e}", audio_tmp.0.display()))?);
    let mut sent = 0u64;
    let mut sink = |px: &[u8]| {
        sent += 1;
        enc.frame(px)
    };
    let t0 = std::time::Instant::now();
    let mut run = DemoRun::start(demo, m);
    let (mut samples, mut last) = (0u64, 0.0f64);
    let total = run.demo.frames;
    while run.running() {
        run.step(m);
        snd.apply(&mut audio, m.sound_cmds.drain(..));
        if !view.draw(&mut r, m, &[]) {
            r.repeat_frame();
        }
        r.take_frames(READBACK - 1, &mut sink)?;
        let n = run.frame as u64 * RATE as u64 / u64::from(hz) - samples;
        samples += n;
        for v in audio.render_offline(n as usize) {
            pcm.write_all(&v.to_le_bytes()).map_err(|e| e.to_string())?;
        }
        let t = t0.elapsed().as_secs_f64();
        if progress && (t - last >= 1.0 || !run.running()) {
            last = t;
            let fps = run.frame as f64 / t.max(1e-6);
            eprint!("\rframe {} of {total} ({}%), {fps:.0} fps   ", run.frame, run.frame as u64 * 100 / total.max(1) as u64);
        }
    }
    r.take_frames(0, &mut sink)?;
    pcm.flush().map_err(|e| e.to_string())?;
    drop(pcm);
    if progress {
        eprintln!();
    }
    enc.finish()?;
    if sent != run.frame as u64 {
        return Err(format!("{sent} frames encoded for {} game frames", run.frame));
    }
    let part = TempFile::beside(&out, "part", out.extension().and_then(|e| e.to_str()).unwrap_or(codec.temp_ext()));
    video_ffmpeg::mux(&ffmpeg, &video_tmp.0, &audio_tmp.0, RATE, codec, format, &part.0)?;
    std::fs::rename(&part.0, &out).map_err(|e| format!("{}: {e}", out.display()))?;
    let _ = part.keep();
    Ok(run)
}

/// The size a `--size` value names (`720p`, `1080p`, `WxH`).
pub fn video_size(s: &str) -> Option<(u32, u32)> {
    match s {
        "720p" => Some((1280, 720)),
        "1080p" => Some((1920, 1080)),
        "1440p" => Some((2560, 1440)),
        "4k" => Some((3840, 2160)),
        _ => {
            let (a, b) = s.split_once('x')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        }
    }
}

/// The file's text read as a demo.
pub fn read_demo(path: &Path) -> Result<Demo, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Demo::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}
