//! Selection feedback belongs to the local menu, outside match time and rollback.
use super::*;
use kumite_assets::sound::Track;
use kumite_audio::Audio;
use std::{f32::consts::TAU, path::Path, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Toggle {
    Music,
    Sound,
    Motion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cue {
    Move,
    Change,
    Lock,
    Back,
    Reject,
    Next,
    Launch,
}

// A short pitched impact per seat. Simultaneous confirmations form a chord.
// Stereo 48 kHz on both native audio and the browser's PCM path.
fn chime(cue: Cue, seat: usize) -> Arc<[f32]> {
    let (ms, pitch, sweep, air, level) = match cue {
        Cue::Move => (52, 1.8, -0.45, 0.04, 0.095),
        Cue::Change => (105, 1.25, 0.65, 0.14, 0.115),
        Cue::Lock => (240, 1., 0., 0.13, 0.15),
        Cue::Back => (115, 1., -0.65, 0.12, 0.11),
        Cue::Reject => (158, 0.36, -0.16, 0.2, 0.16),
        Cue::Next => (260, 0.68, 1.25, 0.38, 0.15),
        Cue::Launch => (310, 0.5, -0.42, 0.48, 0.22),
    };
    let pan = if matches!(cue, Cue::Next | Cue::Launch | Cue::Reject) { 0. } else { [-0.32, -0.1, 0.1, 0.32][seat] };
    let freq = [293.66, 369.99, 440., 587.33][seat];
    let frames = ms * 48;
    let mut pcm = Vec::with_capacity(frames * 2);
    let mut seed = 7591u32;
    let mut noise = 0.;
    for i in 0..frames {
        let u = i as f32 / frames as f32;
        let t = i as f32 / 48000.;
        let phase = TAU * freq * t * (pitch + 0.5 * sweep * u);
        let accent = match cue {
            Cue::Lock if t > 0.045 => (TAU * freq * 2. * (t - 0.045)).sin() * 0.65,
            Cue::Next | Cue::Launch => (TAU * (62. * t - 44. * t * t)).sin() * 0.85,
            Cue::Reject => (phase * 1.09).sin() * 0.75,
            _ => (phase * 2.01).sin() * 0.24,
        };
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        noise += 0.48 * ((seed as i32 as f32 / 2147483648.) - noise);
        let envelope = (t * 650.).min(1.) * (1. - u).powi(2);
        let sample = level * envelope * (phase.sin() + accent + air * noise);
        pcm.extend([sample * (1. - pan), sample * (1. + pan)]);
    }
    pcm.into()
}

fn music(root: &Path) -> Option<Track> {
    // Cross-fight requires one arena pack. Look for the converted menu tracks
    // first. DOA2's export only provides the character themes.
    ["t4/assets/t4/music/select_1p.flac", "ttt/assets/audio/music/02.flac", "vf4/assets/audio/music/vf2_selector.flac", "doa2/assets/audio/music/ks_sng.flac"]
        .into_iter()
        .map(|name| root.join("packs").join(name))
        .find(|file| kumite_fs::exists(file))
        .map(|file| {
            let mut track = Track::plain(&file, true);
            if file.ends_with("02.flac") {
                let meta = root.join("packs/ttt/assets/gamedata/music.json");
                if let Some(json) = kumite_fs::read(&meta).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
                    track.loop_at = json["bgm"][0]["columns"][0]["loop_seconds"].as_f64().unwrap_or(0.);
                }
            }
            track
        })
}

#[derive(Default)]
pub(super) struct Feedback {
    audio: Option<Box<Audio>>,
    opened: bool,
    quiet: bool,
    no_sound: bool,
    pub still: bool,
    pub pulse: [Option<Instant>; MAX],
    pub transition: Option<Instant>,
    pub rejected: Option<Instant>,
    suspended: bool,
}
impl Feedback {
    pub fn stop(&mut self) {
        if let Some(mut a) = self.audio.take() {
            a.music(None);
        }
        self.opened = false;
        self.transition = None;
        self.pulse.fill(None);
        self.rejected = None;
    }
    pub fn suspend(&mut self, suspended: bool) {
        self.suspended = suspended;
        if suspended {
            self.stop()
        }
    }
    fn start(&mut self, root: &Path) {
        if self.suspended {
            return;
        }
        if !self.opened {
            self.opened = true;
            self.transition = Some(Instant::now());
            #[cfg(all(test, not(target_arch = "wasm32")))]
            let device = Some(Audio::capture());
            #[cfg(not(all(test, not(target_arch = "wasm32"))))]
            let device = Audio::new();
            self.audio = device.map(Box::new);
            if let Some(a) = &mut self.audio {
                a.music_volume = 0.31;
                a.sfx_volume = 0.78;
                if !self.quiet {
                    a.music(music(root).as_ref());
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(a) = &mut self.audio {
            a.resume();
        }
    }
    fn play(&mut self, cue: Cue, i: usize) {
        if !self.no_sound
            && let Some(a) = &mut self.audio
        {
            a.pcm(&chime(cue, i));
        }
    }
    pub fn toggle(&mut self, t: Toggle, root: Option<&Path>) {
        match t {
            Toggle::Music => {
                self.quiet ^= true;
                if let Some(a) = &mut self.audio {
                    a.music(if self.quiet { None } else { root.and_then(music) }.as_ref());
                }
            }
            Toggle::Sound => self.no_sound ^= true,
            Toggle::Motion => self.still ^= true,
        }
        self.play(Cue::Change, 0)
    }
    pub fn settings(&self) -> [(String, Op); 3] {
        [(Toggle::Music, "MUSIC", self.quiet), (Toggle::Sound, "SFX", self.no_sound), (Toggle::Motion, "VFX", self.still)]
            .map(|(t, label, off)| (format!("{label}    {}", if off { "OFF" } else { "ON" }), Op::Toggle(t)))
    }
}

impl Menu {
    pub(super) fn interact(&mut self, layout: &paint::Layout) -> Option<Action> {
        if let Some(root) = &self.picker.root {
            self.picker.fx.start(root);
        }
        if self.picker.inputs.is_empty() {
            return None;
        }
        let before = self.seats;
        let (phase, stage, count, teams) = (self.picker.phase, self.stage, self.count(), (self.picker.format, self.picker.solo_left));
        let (ready, titles, settings, filter) = (self.picker.ready, self.picker.titles, self.picker.settings, self.picker.filter);
        let action = self.dispatch(layout.cols, layout.per(), layout.stage_cols);
        let n = self.count();
        let p = &mut self.picker;
        let fx = &mut p.fx;
        let now = Instant::now();
        if action == Some(Action::Start) {
            // The one-shot may play during loading. Never stall launch for it.
            fx.play(Cue::Launch, 0);
            if let Some(a) = &mut fx.audio {
                a.music(None);
            }
            fx.opened = false;
            return action;
        }
        if phase != p.phase {
            fx.transition = Some(now);
            fx.play(if p.phase == Phase::Fighters { Cue::Back } else { Cue::Next }, 0);
        } else if settings != p.settings || count != n || teams != (p.format, p.solo_left) {
            fx.play(if settings.is_some() && p.settings.is_some() { Cue::Move } else { Cue::Change }, 0);
        } else if stage != self.stage || filter != p.filter {
            fx.transition = Some(now);
            fx.play(Cue::Change, 0)
        } else {
            for i in 0..n {
                let cue = if ready[i] != p.ready[i] {
                    if p.ready[i] {
                        Cue::Lock
                    } else {
                        Cue::Back
                    }
                } else if before[i].game != self.seats[i].game || before[i].costume != self.seats[i].costume || before[i].cpu != self.seats[i].cpu {
                    Cue::Change
                } else if before[i].fighter != self.seats[i].fighter || titles[i] != p.titles[i] {
                    Cue::Move
                } else {
                    continue;
                };
                fx.pulse[i] = Some(now);
                fx.play(cue, i);
            }
        }
        if p.message.is_some() {
            fx.rejected = Some(now);
            fx.play(Cue::Reject, 0);
        }
        if action.is_some() || p.list {
            fx.stop();
        }
        action
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use kumite_audio::Event;
    #[test]
    fn simultaneous_chimes_stay_in_range_and_sound_switch_is_independent() {
        let notes = [0, 1, 2, 3].map(|i| chime(Cue::Lock, i));
        assert_ne!(notes[0], notes[1]);
        let peak = (0..notes[0].len()).map(|j| notes.iter().map(|n| n[j]).sum::<f32>().abs()).fold(0f32, f32::max);
        assert!((0.12..0.95).contains(&peak));
        let mut fx = Feedback::default();
        fx.start(Path::new("unused"));
        fx.play(Cue::Lock, 0);
        fx.toggle(Toggle::Sound, None);
        fx.play(Cue::Reject, 1);
        fx.toggle(Toggle::Motion, None);
        let events = &fx.audio.as_ref().unwrap().capture.as_ref().unwrap().events;
        assert_eq!(events.iter().filter(|(_, e)| matches!(e, Event::Pcm(..))).count(), 1);
        assert!(fx.still && !fx.quiet);
        fx.suspend(true);
        assert!(fx.audio.is_none());
    }

    #[test]
    #[ignore = "requires a locally converted stage pack"]
    fn menu_track_starts_once_and_can_be_muted() {
        let root = PathBuf::from(std::env::var_os("OPENKUMITE_ASSETS").unwrap());
        let mut fx = Feedback::default();
        fx.start(&root);
        fx.start(&root);
        fx.toggle(Toggle::Music, Some(&root));
        let events = &fx.audio.as_ref().unwrap().capture.as_ref().unwrap().events;
        assert!(matches!(&events[0].1,Event::Music(Some(track)) if track.looped && kumite_fs::exists(&track.file)));
        assert!(matches!(events[1].1, Event::Music(None)));
        fx.stop();
        assert!(fx.audio.is_none());
    }
}
