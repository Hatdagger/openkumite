//! Game rules and crossover matches. Each family owns its mechanics and timing.
//! The application enables the full Bloody Roar player, including graphics and audio.

#[cfg(feature = "bloody-roar")]
pub use kumite_bloody_roar as bloody_roar;
pub mod crossover;
pub mod dead_or_alive {
    pub mod doa2;
}
pub mod tekken;
pub mod virtua_fighter {
    pub mod vf4;
}
