//! First Contact's shared simulation (#131): players, ballistics, wounds
//! and maps, built without the client so headless builds and simulation
//! tests compile only what they use. The sources stay under `src/` and the
//! game re-exports these modules at its crate root, so `crate::sim` and
//! `crate::injury` paths read the same in both crates.

#[path = "../../../src/character_profile.rs"]
pub mod character_profile;
#[path = "../../../src/injury.rs"]
pub mod injury;
#[path = "../../../src/reference.rs"]
pub mod reference;
#[path = "../../../src/sim.rs"]
pub mod sim;
#[path = "../../../src/skeleton.rs"]
pub mod skeleton;

/// The shared files' tests name the step `crate::net::DT`, as the game does.
#[cfg(test)]
mod net {
    pub use crate::sim::DT;
}
