//! Game rules, menus, deterministic stepping and replay state.
//! Presentation and device access belong to the engine and the application.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod fight;
pub mod frontend;
pub mod session;
pub use kumite_assets::console::{assets, base, clock_seed, formats, now, output, perf_now, platform};
