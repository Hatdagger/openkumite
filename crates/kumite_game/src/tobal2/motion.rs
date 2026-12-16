//! SLPM-86033 animation channels. The root translation comes first, then
//! rotation triplets in 4096 units per turn. Keep unwrapped values until
//! skeleton evaluation. Interpolate the stored angles, not the shortest arc.
use anyhow::{ensure, Context, Result};
pub use ok_tobal2_converter::motion::{Bank, Clip};
use ok_tobal2_converter::motion::{Key, Track};

pub const MAX_CHANNELS: usize = 73;

/// Evaluate the pose for a game tick. No allocation or dependency on the
/// previous pose, so forward playback, seeking and replay agree.
pub fn sample<'a>(clip: &Clip<'_>, tick: u8, dst: &'a mut [i16]) -> Result<&'a [i16]> {
    ensure!(tick <= clip.end_tick, "tick outside motion");
    let dst = dst.get_mut(..clip.tracks.len()).context("short pose buffer")?;
    for (out, track) in dst.iter_mut().zip(&clip.tracks) {
        *out = channel(track, tick)?;
    }
    Ok(dst)
}

fn channel(track: &Track<'_>, tick: u8) -> Result<i16> {
    // The implicit values come from the motion constant table.
    if let Some(&v) = [0, 1024, -1024, 2048].get(track.mode() as usize) {
        return Ok(v);
    }
    let mut a = track.key(0).context("missing first key")?;
    if tick == 0 || track.mode() == 4 {
        return Ok(a.value);
    }
    for i in 1..track.key_count() {
        let b = track.key(i).context("missing motion key")?;
        // Only the explicitly timed inner keys bypass interpolation. At
        // the endpoint a long arc can differ from its stored key by one unit.
        if tick == b.tick && i + 1 < track.key_count() {
            return Ok(b.value);
        }
        if tick <= b.tick {
            return between(track.mode(), a, b, tick);
        }
        a = b;
    }
    anyhow::bail!("missing final key")
}

// The PS1 evaluator reduces precision before multiplying long spans, and
// truncates divisions towards zero. A floating-point spline differs even
// on short clips. Keep the tangent contribution separately rounded.
fn between(mode: u8, a: Key, b: Key, tick: u8) -> Result<i16> {
    let span = i32::from(b.tick) - i32::from(a.tick);
    let t = i32::from(tick) - i32::from(a.tick);
    let start = i32::from(a.value);
    let delta = start - i32::from(b.value);
    if mode == 5 {
        return Ok((start - delta * t / span) as i16);
    }
    let shift = (span >> 6) + (t >> 6);
    let scale = if mode == 7 { delta.abs() >> 12 } else { 0 };
    let numerator = (t * t * (2 * t - 3 * span)) >> shift;
    let denominator = (span * span * span) >> (shift + scale);
    ensure!(denominator != 0, "invalid motion scale");
    let curve = numerator.wrapping_mul(delta >> scale) / denominator;
    let tangent = if mode == 7 {
        let m = i32::from(a.coefficient.context("missing initial tangent")?);
        let n = i32::from(b.coefficient.context("missing final tangent")?);
        let v = (t * (m + n) - span * m).wrapping_mul(t) >> shift;
        v.wrapping_mul(t - span) / ((span * span) >> shift)
    } else {
        0
    };
    Ok(start.wrapping_add(curve).wrapping_add(tangent) as i16)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_curves_and_linear_segments_round_per_term() -> Result<()> {
        let a = Key { tick: 2, value: 100, coefficient: Some(-4) };
        let b = Key { tick: 10, value: 50, coefficient: Some(8) };
        assert_eq!(between(5, a, b, 4)?, 88);
        assert_eq!(between(6, a, b, 4)?, 93);
        assert_eq!(between(7, a, b, 4)?, 86);
        assert_eq!(between(7, a, b, 6)?, 63);
        Ok(())
    }
    #[test]
    fn last_tick_uses_fixed_point_curve_rounding() -> Result<()> {
        let mut data = vec![1, 0, 0, 0, 8, 0, 0, 0, 21, 30, 30, 0, 0, 7];
        data.resize(38, 0);
        for word in [-1000i16, 0, 3101, 0] {
            data.extend(word.to_le_bytes());
        }
        let clip = Bank::read(&data)?.clip(0)?;
        assert_eq!(channel(&clip.tracks[0], 20)?, 3102);
        Ok(())
    }
    #[test]
    fn implicit_channels_keep_their_sign_and_ignore_padding() -> Result<()> {
        let mut bytes = vec![1, 0, 0, 0, 8, 0, 0, 0, 60, 29, 30, 0, 0, 0x88, 6];
        bytes.resize(38, 0);
        let clip = Bank::read(&bytes)?.clip(0)?;
        let mut dst = [-1; MAX_CHANNELS];
        let pose = sample(&clip, 18, &mut dst)?;
        assert_eq!(pose.len(), 63);
        assert_eq!(pose[..4], [0, 1024, -1024, 2048]);
        assert!(sample(&clip, 59, &mut dst).is_ok());
        assert!(sample(&clip, 60, &mut dst).is_err());
        assert!(sample(&clip, 1, &mut dst[..12]).is_err());
        Ok(())
    }
    #[test]
    #[ignore = "requires converted Tobal 2 SLPM-86033 motion data"]
    fn match_ps1_motion_channels() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("OK_TOBAL2_EXPORT")?);
        let mut dst = [0; MAX_CHANNELS];
        // FNV-1a over signed little-endian components from the disc evaluator,
        // in clip, tick and channel order. No proprietary fixtures in the repo.
        for (id, clips, poses, hash) in [(616, 180, 11625, 0x3edc70a944f8a44e_u64), (618, 195, 11598, 0xb62e5bae06cadaf3)] {
            let data = std::fs::read(root.join(format!("parts/{id:04}_002.bin")))?;
            let bank = Bank::read(&data)?;
            assert_eq!(bank.count(), clips);
            let mut digest = 0xcbf29ce484222325_u64;
            let mut frames = 0;
            for i in 0..bank.count() {
                let clip = bank.clip(i)?;
                for tick in 0..=clip.end_tick {
                    for byte in sample(&clip, tick, &mut dst)?.iter().flat_map(|v| v.to_le_bytes()) {
                        digest = (digest ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                    }
                    frames += 1;
                }
            }
            assert_eq!((frames, digest), (poses, hash), "bank {id}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a converted Tobal 2 SLPM-86033 archive"]
    fn match_every_disc_motion() -> Result<()> {
        use sha2::{Digest, Sha256};
        let root = std::path::PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("OK_TOBAL2_EXPORT")?);
        let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("manifest.json"))?)?;
        let mut ids = manifest["items"]
            .as_array()
            .context("missing archive items")?
            .iter()
            .filter(|item| matches!(item["group"].as_u64(), Some(2 | 6 | 7)))
            .filter_map(|item| item["id"].as_u64())
            .collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids.len(), 262);
        let mut dst = [0; MAX_CHANNELS];
        let mut hash = Sha256::new();
        let mut counts = (0usize, 0usize, 0usize);
        for id in ids {
            let data = std::fs::read(root.join(format!("parts/{id:04}_002.bin")))?;
            let bank = Bank::read(&data)?;
            counts.0 += bank.count();
            for i in 0..bank.count() {
                let clip = bank.clip(i)?;
                for tick in 0..=clip.end_tick {
                    let pose = sample(&clip, tick, &mut dst)?;
                    counts.1 += 1;
                    counts.2 += pose.len();
                    for &v in pose {
                        hash.update(v.to_le_bytes());
                    }
                }
            }
        }
        assert_eq!(counts, (11928, 834609, 55197482));
        // Local SLPM-86033 reference, same ordering and byte layout as above.
        assert_eq!(format!("{:x}", hash.finalize()), "b722a3538848cadc245e3bdea7f8371de8c0f5ffee4ebace53258aa5d879947d");
        Ok(())
    }
}
