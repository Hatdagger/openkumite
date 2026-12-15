//! Device policy lives here. File players and generated PCM use the same native sink.
//! A pull source renders small, fixed blocks without allocating or locking per sample.
#[cfg(not(target_arch = "wasm32"))]
mod native {
    use rodio::{ChannelCount, SampleRate, Source};

    use std::sync::{Arc, Weak};
    pub type Device = Arc<rodio::MixerDeviceSink>;

    /// File playback and generated samples share one mixer while their lifetimes overlap.
    /// The final session releasing its handle also releases the device on suspend.
    pub fn open() -> anyhow::Result<Device> {
        thread_local! {
            static ACTIVE:std::cell::RefCell<Weak<rodio::MixerDeviceSink>> = Default::default();
        }
        ACTIVE.with(|active| {
            if let Some(device) = active.borrow().upgrade() {
                return Ok(device);
            }
            let mut sink = rodio::DeviceSinkBuilder::open_default_sink()?;
            sink.log_on_drop(false);
            let device = Arc::new(sink);
            *active.borrow_mut() = Arc::downgrade(&device);
            Ok(device)
        })
    }

    /// Dropping this player stops the generator even if file playback keeps the device open.
    pub struct Stream {
        _player: rodio::Player,
        _device: Device,
    }

    const BLOCK: usize = 256;
    struct Pcm<F> {
        fill: F,
        rate: SampleRate,
        data: [f32; BLOCK],
        pos: usize,
    }
    impl<F: FnMut(&mut [f32], usize, u32)> Iterator for Pcm<F> {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.pos == BLOCK {
                (self.fill)(&mut self.data, 2, self.rate.get());
                self.pos = 0;
            }
            self.pos += 1;
            Some(self.data[self.pos - 1])
        }
    }
    impl<F: FnMut(&mut [f32], usize, u32)> Source for Pcm<F> {
        fn current_span_len(&self) -> Option<usize> {
            None
        }
        fn channels(&self) -> ChannelCount {
            ChannelCount::MIN.saturating_add(1)
        }
        fn sample_rate(&self) -> SampleRate {
            self.rate
        }
        fn total_duration(&self) -> Option<std::time::Duration> {
            None
        }
    }
    pub fn play(fill: impl FnMut(&mut [f32], usize, u32) + Send + 'static) -> Option<Stream> {
        let sink = open().map_err(|e| log::warn!("audio: {e}")).ok()?;
        let rate = sink.config().sample_rate();
        let player = rodio::Player::connect_new(sink.mixer());
        player.append(Pcm { fill, rate, data: [0.; BLOCK], pos: BLOCK });
        Some(Stream { _player: player, _device: sink })
    }

    #[test]
    fn pcm_fills_one_stereo_block_at_a_time() {
        use std::cell::Cell;
        let calls = Cell::new(0usize);
        let Some(rate) = SampleRate::new(48000) else { return };
        let mut source = Pcm {
            rate,
            pos: BLOCK,
            data: [0.; BLOCK],
            fill: |b: &mut [f32], c, r| {
                assert_eq!((c, r), (2, 48000));
                calls.set(calls.get() + 1);
                b.fill(calls.get() as f32);
            },
        };
        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.by_ref().take(BLOCK).sum::<f32>(), BLOCK as f32);
        assert_eq!(calls.get(), 1);
        assert_eq!(source.next(), Some(2.0));
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
pub type Stream = cpal::Stream;

#[cfg(target_arch = "wasm32")]
pub fn play(mut fill: impl FnMut(&mut [f32], usize, u32) + Send + 'static) -> Option<Stream> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    let channels = config.channels() as usize;
    let rate = config.sample_rate();
    let stream = device.build_output_stream(config.config(), move |out: &mut [f32], _| fill(out, channels, rate), |e| log::warn!("audio: {e}"), None).ok()?;
    stream.play().ok()?;
    Some(stream)
}
