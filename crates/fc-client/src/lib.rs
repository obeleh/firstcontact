//! First Contact's game client (#131): rendering, HUD, menus and the
//! updater, on `fc-sim` and `fc-server`. The sources stay under `src/` and
//! these re-exports keep `crate::net` and the other paths the same as in
//! the game. Without the `client` feature, which headless workspace builds
//! turn off, the crate is empty.
//!
//! Tests run from this crate's folder and read the game's `assets/` through
//! the `assets` link next to this crate's manifest.

#[cfg(feature = "client")]
pub use fc_server::{map_art, net, playback, replay, sighting, weather};
#[cfg(feature = "client")]
pub use fc_sim::{injury, reference, sim, skeleton};

#[cfg(feature = "client")]
#[path = "../../../src/client.rs"]
pub mod client;
#[cfg(feature = "client")]
#[path = "../../../src/update.rs"]
pub mod update;

#[cfg(feature = "client")]
static VERSION: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

/// Records the game's version for the window title, feedback and updates.
/// The binary calls this at startup because this crate's own package
/// version is not the game's.
#[cfg(feature = "client")]
pub fn set_version(version: &'static str) {
    let _ = VERSION.set(version);
}

#[cfg(feature = "client")]
pub(crate) fn version() -> &'static str {
    VERSION.get().copied().unwrap_or("dev")
}
