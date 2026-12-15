//! Sound device and playback services used by all game families.
pub mod console;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod output;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(not(target_arch = "wasm32"))]
/// Decode and resample to interleaved stereo for offline captures.
pub fn decode_stereo(path: &std::path::Path, rate_out: usize) -> anyhow::Result<Vec<f32>> {
    use rodio::Source;
    let d = rodio::Decoder::try_from(std::fs::File::open(kumite_fs::resolve(path))?)?;
    let (rate, ch) = (d.sample_rate().get() as usize, d.channels().get() as usize);
    let samples: Vec<f32> = d.collect();
    let frames = samples.len() / ch.max(1);
    let at = |i: usize, c: usize| samples.get(i * ch + c.min(ch - 1)).copied().unwrap_or(0.0);
    let out_frames = frames * rate_out / rate.max(1);
    let mut out = Vec::with_capacity(out_frames * 2);
    for k in 0..out_frames {
        // (linear between the two nearest)
        let pos = k as f64 * rate as f64 / rate_out as f64;
        let (i, t) = (pos as usize, (pos.fract()) as f32);
        for c in 0..2 {
            out.push(at(i, c) * (1.0 - t) + at(i + 1, c) * t);
        }
    }
    Ok(out)
}
