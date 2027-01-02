//! First Contact's game server (#131): the network protocol, bots and map
//! delivery, built on `fc-sim` without the renderer. The sources stay under
//! `src/` and the game re-exports these modules at its crate root, so
//! `crate::net` and the other paths read the same in both crates.
//!
//! Tests run from this crate's folder and read the game's `assets/` through
//! the `assets` link next to this crate's manifest.

pub use fc_sim::{injury, sim};

#[path = "../../../src/bot.rs"]
pub mod bot;
#[cfg(feature = "client")]
#[path = "../../../src/hit_audit.rs"]
pub mod hit_audit;
#[path = "../../../src/intel.rs"]
pub mod intel;
#[cfg(feature = "client")]
#[path = "../../../src/load_test.rs"]
pub mod load_test;
#[path = "../../../src/map_art.rs"]
pub mod map_art;
#[path = "../../../src/nav.rs"]
pub mod nav;
#[path = "../../../src/net.rs"]
pub mod net;
#[cfg(feature = "client")]
#[path = "../../../src/playback.rs"]
pub mod playback;
#[path = "../../../src/replay.rs"]
pub mod replay;
#[path = "../../../src/rewind.rs"]
pub mod rewind;
#[path = "../../../src/shot_trace.rs"]
pub mod shot_trace;
#[path = "../../../src/sighting.rs"]
pub mod sighting;
#[path = "../../../src/weather.rs"]
pub mod weather;
