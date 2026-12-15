//! Console data codecs, pack sources and the model, sprite and sound command formats.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod assets;
pub mod base;
pub mod formats;
pub mod output;
pub mod platform;
pub use platform::clock::{clock_seed, now, perf_now};
