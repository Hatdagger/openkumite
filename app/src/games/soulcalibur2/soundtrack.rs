//! Native ADX tracks can contain minutes of stereo audio. Keep the file
//! read, decompression and sample conversion off the input and render thread.
use anyhow::Result;
use kumite_assets::sound::Track;
use kumite_audio::Audio;
use ok_soulcalibur2_converter::audio;
use std::path::Path;

struct Decoded {
    track: Track,
    rate: u32,
    samples: Vec<f32>,
}
impl Decoded {
    fn play(self, player: &mut Audio) {
        player.music_pcm(&self.track, self.rate, self.samples);
    }
}

#[derive(Default)]
pub(super) struct Background {
    current: Option<usize>,
    #[cfg(not(target_arch = "wasm32"))]
    job: Option<(usize, std::sync::mpsc::Receiver<Result<Decoded>>)>,
}
impl Background {
    pub fn reset(&mut self) -> bool {
        self.current.take().is_some()
    }
    pub fn update(&mut self, root: &Path, id: usize, player: &mut Audio) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((loading, rx)) = &self.job {
            use std::sync::mpsc::TryRecvError;
            let result = match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("music worker stopped")),
                Ok(result) => result,
            };
            // A movie, a new menu or a new match may have started while
            // the old track loaded. Never let it replace the new soundtrack.
            if *loading == id && self.current == Some(id) {
                match result {
                    Ok(pcm) => pcm.play(player),
                    Err(e) => log::warn!("Soulcalibur II music {id} unavailable: {e:#}"),
                }
            }
            self.job = None;
        }
        if self.current == Some(id) {
            return;
        }
        self.current = Some(id);
        player.music(None);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let root = root.to_owned();
            match std::thread::Builder::new().name("sc2-adx".into()).spawn(move || {
                let _ = tx.send(decode(&root, id));
            }) {
                Ok(_) => self.job = Some((id, rx)),
                Err(e) => log::warn!("Soulcalibur II music worker: {e}"),
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Err(e) = play(root, id, player) {
            log::warn!("Soulcalibur II music {id} unavailable: {e:#}");
        }
    }
}
pub(in crate::games) fn play(root: &Path, id: usize, player: &mut Audio) -> Result<()> {
    decode(root, id)?.play(player);
    Ok(())
}
fn decode(root: &Path, id: usize) -> Result<Decoded> {
    let path = root.join(format!("bgm/{id}.adx"));
    let data = kumite_fs::read(&path)?;
    let mut pcm = audio::adx(&data)?;
    let mut track = kumite_assets::sound::Track::plain(&path, true);
    track.gain = 0.65;
    // CRI ADX version 3 stores the loop as sample frames, before encoder padding.
    if let Some(header) = data.get(..40)
        && header[18] == 3
        && header[24..28] == [0, 0, 0, 1]
    {
        let begin = u32::from_be_bytes(header[28..32].try_into()?) as usize;
        let end = u32::from_be_bytes(header[36..40].try_into()?) as usize;
        if begin < end && end <= pcm.samples.len() / 2 {
            track.loop_at = begin as f64 / pcm.rate as f64;
            pcm.samples.truncate(end * 2);
        }
    }
    Ok(Decoded { track, rate: pcm.rate, samples: pcm.samples.into_iter().map(|v| v as f32 / 32768.).collect() })
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires OK_SC2"]
    fn decode_loop_points_before_playback() -> anyhow::Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        for id in [1, 2, 27, 41, 75] {
            let data = super::decode(&root, id)?;
            assert!(data.track.looped && data.samples.len().is_multiple_of(2));
            assert!(data.track.loop_at >= 0. && data.track.loop_at * (data.rate as f64) < (data.samples.len() / 2) as f64);
            assert!(data.samples.iter().any(|&v| v.abs() > 0.01));
        }
        Ok(())
    }
}
