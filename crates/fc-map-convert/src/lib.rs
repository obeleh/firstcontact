//! First Contact's map converter (#131): GR1 maps, glTF scenes and KTX2
//! textures into the versioned `.map.json` format, built on `fc-sim`
//! without the game. The sources stay under `src/`, and `crate::sim`
//! paths read the same as in the game.

pub use fc_sim::sim;

#[path = "../../../src/glb.rs"]
pub mod glb;
#[path = "../../../src/gr1_map.rs"]
pub mod gr1_map;
#[path = "../../../src/ktx2_enc.rs"]
pub mod ktx2_enc;
#[path = "../../../src/map_convert.rs"]
pub mod map_convert;
#[path = "../../../src/rsb.rs"]
pub mod rsb;
