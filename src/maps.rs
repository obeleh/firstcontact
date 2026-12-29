//! Versioned map files for runtime loading.
//!
//! Each map ships as `assets/maps/<id>.map.json`. The JSON captures the
//! player spawns, the gameplay-affecting solids (ordered) and the scenery
//! placements the renderer consumes. The parsed data is cached per
//! `Level` together with the exact bytes that produced it, so
//! `parsed()`, `bytes()` and `revision()` cannot drift even if the file
//! on disk is replaced after first load.
//!
//! `Level::revision` returns the SHA256 of the cached bytes. The server
//! and client compare those hashes on handshake, and the server serves
//! exactly the same cached bytes via `bytes()`, so a matching revision
//! guarantees a matching layout, spawn table and byte stream.

use crate::sim::{Level, Range, Solid};
use avian3d::prelude::Collider;
use bevy::math::{Quat, Vec2, Vec3};
use bevy::transform::components::Transform;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

pub const SCHEMA: u32 = 2;
pub const SPAWN_SLOTS: usize = 4;
/// Most reserve respawn pockets a map may name (#750).
pub const MAX_FALLBACK_SPAWNS: usize = 8;
/// Most canopies a map may drop petals from (#758).
pub const MAX_PETAL_FALLS: usize = 64;

// --- Hard limits applied to every parsed MapFile ----------------------
//
// These bound the resources an attacker can force us to allocate when a
// server pushes a map we have not yet seen, and the geometric ranges we
// will accept for positions, sizes, rotations and scales. The two
// shipped maps (`range` and `embassy`) both fit comfortably within these
// limits; the shipped-map test checks that they load.
pub const MAX_DECORATIONS: usize = 14_336;
pub const MAX_SOLIDS: usize = 8_192;
pub const MAX_SCENERY: usize = 8_192;
/// Maximum absolute value of any position component. Embassy is
/// 104 × 102 m and Range is ~190 m end-to-end; 2 km is generous.
pub const MAX_COORD: f32 = 2_000.0;
/// Maximum absolute value of any spawn pos component (same plane as
/// solids).
pub const MAX_SPAWN_COORD: f32 = 2_000.0;
/// Yaw is wrapped at render time but we still refuse non-finite or
/// absurdly large values so transforms stay well-defined.
pub const MAX_YAW: f32 = 1_000.0;
/// Solid half-extents feed an Avian cuboid collider; the biggest walls
/// in the embassy are ~100 m, so 1 km per side is the ceiling here.
pub const MIN_SIZE: f32 = 1.0e-3;
pub const MAX_SIZE: f32 = 1_000.0;
/// Scenery scale is applied to the renderer mesh only. Shipped values
/// sit between 0.3 and 4, so [0.001, 100] is generous without inviting
/// pathological GPU work.
pub const MIN_SCALE: f32 = 1.0e-3;
pub const MAX_SCALE: f32 = 100.0;
/// Quaternions must stay near unit length so Avian / Bevy transforms do
/// not multiply positions by wild factors. 1e-3 allows for JSON round-
/// trip loss on legitimate unit quats.
pub const QUAT_NORM_TOL: f32 = 1.0e-3;

#[derive(Default, Serialize, Deserialize, PartialEq, Debug)]
pub struct MapFile {
    pub schema: u32,
    pub id: String,
    pub spawns: Vec<SpawnData>,
    pub solids: Vec<SolidData>,
    pub scenery: Vec<SceneryData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decorations: Vec<Decoration>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<MapLight>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<MapModel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hideouts: Vec<[f32; 2]>,
    /// Reserve respawn pockets (#750), `(x, z)`: a team respawns here only
    /// when none of its own spawns is safe. Older clients ignore them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback_spawns: Vec<[f32; 2]>,
    /// Canopies that drop drifting petals (#758). Visual only; older
    /// clients ignore them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub petals: Vec<PetalFall>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stations: Vec<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terrain: Option<TerrainMesh>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual_scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<MapEnvironment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collision_mesh: Option<CollisionMesh>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ladders: Vec<LadderData>,
    /// Baked minimap chart (#137). Older clients ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimap: Option<MinimapData>,
    /// Doors players open and close (#270).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doors: Vec<DoorData>,
    /// Cloth flags that ripple in the breeze (#354). Visual only: no
    /// collision, and older clients ignore them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<FlagData>,
    /// Glass panes that shots pass through and break (#366).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub windows: Vec<WindowData>,
    /// Props that shots set turning about an axle (#851, #852).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spinners: Vec<SpinnerData>,
    /// Lettered signs such as street names (#521). Visual only, and older
    /// clients ignore them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signs: Vec<SignData>,
    /// Animated fountain water (#513). Visual only, and older clients
    /// ignore it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fountains: Vec<FountainData>,
    /// Street-art murals painted on walls (#520). Visual only, and older
    /// clients ignore them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub murals: Vec<MuralData>,
    #[serde(
        default,
        alias = "wall_tiles",
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    pub surface_tiles: std::collections::BTreeMap<usize, String>,
}

/// Most murals a map may have; each paints its own texture at load.
pub const MAX_MURALS: usize = 4;

/// A street-art mural (#520): a flat face laid just off a wall, painted by
/// the client when the map loads.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct MuralData {
    /// The face's centre: `[x, y, z]`.
    pub pos: [f32; 3],
    /// Heading of the face's outward normal in radians about +Y. Zero
    /// faces +Z.
    pub yaw: f32,
    /// Width and height in metres.
    pub size: [f32; 2],
    /// The wall's own colour as `0xRRGGBB`, for the unpainted plaster.
    pub wall: u32,
    /// Varies the wave, wear, drips and splatter between murals.
    #[serde(default)]
    pub seed: u32,
    /// What is painted: the weathered flag (#520) unless the map says.
    /// Older clients ignore it and paint the flag.
    #[serde(default, skip_serializing_if = "MuralTheme::is_flag")]
    pub theme: MuralTheme,
    /// A hole left unpainted for a doorway: `[left, bottom, right, top]` in
    /// metres from the mural's centre, left and right as seen facing it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutout: Option<[f32; 4]>,
}

/// The picture a mural paints.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, Default)]
#[serde(rename_all = "lowercase")]
pub enum MuralTheme {
    /// A weathered stars-and-stripes with a tag (#520).
    #[default]
    Flag,
    /// Graffiti swallows over a dusk sky, covering the wall (#552).
    Birds,
}
impl MuralTheme {
    pub fn is_flag(&self) -> bool {
        *self == Self::Flag
    }
}

/// Most fountains a map may have, and most jets in one.
pub const MAX_FOUNTAINS: usize = 4;
pub const MAX_JETS: usize = 8;

/// A fountain's moving water (#513): a basin surface that
/// ripples, and jets that arc from a spout into it. The client draws all of
/// it. The basin mesh and collision remain separate from the water.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct FountainData {
    /// The middle of the still water surface: `[x, y, z]`.
    pub surface: [f32; 3],
    /// The surface's extent along X and Z in metres.
    pub size: [f32; 2],
    /// Round or elliptical water, inscribed in the same footprint.
    #[serde(default, skip_serializing_if = "is_false")]
    pub round: bool,
    /// Eight flat walls, with size measured across opposing sides.
    #[serde(default, skip_serializing_if = "is_false")]
    pub octagonal: bool,
    /// Water colour as `0xRRGGBB`.
    pub color: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub jets: Vec<JetData>,
}

/// One stream of a fountain: a parabola from `spout` to `land`, which
/// should lie on the basin surface.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct JetData {
    pub spout: [f32; 3],
    pub land: [f32; 3],
}

/// Most signs a map may have.
pub const MAX_SIGNS: usize = 64;
/// Most characters on one sign.
pub const MAX_SIGN_TEXT: usize = 24;

/// A flat lettered face (#521), such as one side of a street-name board.
/// The client draws `text` in a built-in pixel font, dark on cream, centred
/// on a quad. One sign is one face: a board read from both sides needs two.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct SignData {
    /// The face's centre: `[x, y, z]`.
    pub pos: [f32; 3],
    /// Heading of the face's outward normal in radians about +Y. Zero
    /// faces +Z.
    pub yaw: f32,
    /// Width and height in metres.
    pub size: [f32; 2],
    /// Upper-case ASCII letters, digits, spaces, `&` and `'`.
    pub text: String,
    /// The board's colour as `0xRRGGBB` in sRGB (#512). Street-name cream
    /// when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<u32>,
    /// The letters' colour as `0xRRGGBB` in sRGB. Lamp-post green-black
    /// when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<u32>,
    /// Shop lettering (#814): a signwriter's face for a fascia. The pixel
    /// font of the street-name plates when absent. Clients that predate the
    /// field ignore it and draw the pixel font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<SignStyle>,
}

/// A fascia's lettering (#814), drawn from the Hershey vector fonts.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum SignStyle {
    /// A bold, shaded serif: law offices, outfitters, the fire station.
    Serif,
    /// A heavy, plain sans: workshops and garages.
    Sans,
    /// A flowing script, written in title case: cafés, bakers, pizzerias.
    Script,
}

/// True when the pixel font has a glyph for every character of `text`.
pub fn sign_text_is_valid(text: &str) -> bool {
    !text.trim().is_empty()
        && text.len() <= MAX_SIGN_TEXT
        && text
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b" &'".contains(&b))
}

/// A glass window pane (#366): a thin box that stops walkers until a shot or
/// a blast breaks it. Bullets pass through it, keeping `retention` of their
/// energy, and each one costs it a point of `health`.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct WindowData {
    /// The pane's centre: `[x, y, z]`.
    pub pos: [f32; 3],
    /// Unit quaternion `[x, y, z, w]`. The pane's thickness runs along its
    /// local Z.
    pub rot: [f32; 4],
    /// Width, height and thickness in metres.
    pub size: [f32; 3],
    pub color: u32,
    /// Hits it takes to break: 1 for plain glass, more for reinforced.
    #[serde(default = "plain_glass", skip_serializing_if = "is_plain_glass")]
    pub health: u8,
    /// The share of a bullet's energy left once it passes through.
    #[serde(
        default = "glass_retention",
        skip_serializing_if = "is_glass_retention"
    )]
    pub retention: f32,
}

fn plain_glass() -> u8 {
    1
}
fn is_plain_glass(health: &u8) -> bool {
    *health == plain_glass()
}
fn glass_retention() -> f32 {
    0.9
}
fn is_glass_retention(retention: &f32) -> bool {
    *retention == glass_retention()
}

/// Most window panes a map may have. Their states pack four to a byte, so
/// a full map adds 16 bytes to a replay frame, and to the reply the server
/// sends when a pane changes.
pub const MAX_WINDOWS: usize = 64;

/// Most flags a map may have.
pub const MAX_FLAGS: usize = 8;

/// A prop that shots set turning about an axle (#851, #852): the box solids
/// whose centres lie on the axle turn together, and the client turns the
/// model node of the same name with them.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct SpinnerData {
    /// The name of the node, in one of the map's models, that turns.
    pub node: String,
    /// A point on the axle: `[x, y, z]`.
    pub pivot: [f32; 3],
    /// The axle's direction.
    pub axis: [f32; 3],
    /// How far from the axle a solid's centre may lie and still turn.
    pub reach: f32,
    /// How long the spinner is along its axle, centred on the pivot.
    pub length: f32,
    /// Only solids of this name turn, such as `wood` to leave out the axle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid: Option<String>,
    /// Moment of inertia about the axle, in kg m².
    pub inertia: f32,
    /// Bearing friction, in radians a second lost each second.
    pub friction: f32,
}

/// A cloth flag hung from a pole (#354). The client draws it as a
/// subdivided sheet that a travelling wave moves, so it reads as fabric in
/// the breeze. It blocks neither players nor shots.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct FlagData {
    /// The top of the hoist edge, where the flag meets the pole: `[x, y, z]`.
    pub hoist: [f32; 3],
    /// Heading from the hoist to the fly end in radians about +Y. Zero
    /// points along +X.
    pub yaw: f32,
    /// Width (hoist to fly end) and height in metres.
    pub size: [f32; 2],
    pub design: FlagDesign,
}

/// What a flag shows.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum FlagDesign {
    /// The flag of the United States: 13 stripes and 50 stars.
    Us,
}

/// A door players open and close (#270). The leaf is a box hung on a vertical
/// hinge: closed, it runs `width` along the yaw's local +X from the hinge.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct DoorData {
    /// The bottom of the hinge, on the floor: `[x, y, z]`.
    pub hinge: [f32; 3],
    /// The closed leaf's heading in radians, about +Y.
    pub yaw: f32,
    /// Leaf width, height and thickness in metres.
    pub size: [f32; 3],
    /// How far the leaf turns about +Y to open, in radians. The sign picks
    /// the side it swings to.
    pub swing: f32,
    /// Whether the door starts each round open.
    #[serde(default, skip_serializing_if = "is_false")]
    pub open: bool,
    pub color: u32,
    /// Whether the leaf is painted in `color` alone, rather than drawn as
    /// wood stained with it (#499).
    #[serde(default, skip_serializing_if = "is_false")]
    pub painted: bool,
    /// Joinery the client adds to the leaf (#814); a plain slab when absent.
    /// Clients that predate the field ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<DoorStyle>,
}

/// How a door leaf is made up (#814).
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum DoorStyle {
    /// Stiles and rails round a glazed top row and fielded panels: a
    /// firehouse or carriage door.
    Panelled,
    /// Boards under a row of lights, ledged and braced: a coach-house or
    /// workshop door.
    Boarded,
}

/// Most doors a map may have. A full server's snapshot, with every door,
/// still fits one datagram: 12 leaves 1 byte to spare once poses carry
/// pitch (#252). More doors need a packed door list.
pub const MAX_DOORS: usize = 12;

/// Climbable vertical ladder mounted against a wall face (#113, #114).
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct LadderData {
    /// Ground-level base position `[x, y, z]` on the front of the ladder.
    pub pos: [f32; 3],
    /// Climbable vertical height in metres from `pos[1]` up to the top step-off.
    pub height: f32,
    /// Horizontal unit normal `[nx, nz]` pointing outward from the wall toward the climber.
    pub normal: [f32; 2],
    /// Short vehicle rails above the bumper. The climb still starts at ground level.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vehicle: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Ladder {
    pub base: Vec3,
    pub height: f32,
    pub normal: Vec2,
    pub vehicle: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct SpawnData {
    /// Feet position on the ground plane, `(x, z)`.
    pub pos: [f32; 2],
    /// Facing yaw in radians.
    pub yaw: f32,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct SolidData {
    pub name: String,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub size: [f32; 3],
    pub color: u32,
    /// When `true`, this solid provides physics/shot collision only and is not
    /// rendered directly (e.g. terrain/building collision proxies paired with
    /// a smooth `terrain` mesh or separate visual `decorations`/`models`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub collision_only: bool,
}

impl SolidData {
    /// Only static cuboids use the renderer's repeating tile path.
    pub fn texturable(&self) -> bool {
        !self.collision_only && !matches!(self.name.as_str(), "trunk" | "moving plate" | "board")
    }

    /// A floor or long facade can be within reach even if its center isn't.
    pub fn distance_to(&self, eye: Vec3) -> f32 {
        let offset =
            Quat::from_array(self.rot).normalize().inverse() * (eye - Vec3::from_array(self.pos));
        (offset.abs() - Vec3::from_array(self.size) * 0.5)
            .max(Vec3::ZERO)
            .length()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct SceneryData {
    pub name: String,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Box,
    Cone,
    Wedge,
    Cylinder,
    RoundedCylinder,
    Half {
        source: Primitive,
        face: FaceAxis,
    },
    Sphere,
    /// A whole bamboo culm with its leaves (#840). `size` is its foot
    /// diameter, height and foot diameter; `rot` turns +Y onto the line it
    /// rises along from its foot and +X towards the side it arches over
    /// to. The client draws a tapering, smoothly curving stalk in metres,
    /// so `size` does not scale the mesh.
    Culm,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Primitive {
    Sphere,
    Cylinder,
    RoundedCylinder,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceAxis {
    PositiveX,
    NegativeX,
    PositiveY,
    NegativeY,
    PositiveZ,
    NegativeZ,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Texture {
    Soil,
    Marble,
    Paving,
    Track,
    Asphalt,
    Cobblestone,
    Brick,
    RedBrick,
    Sandstone,
    Concrete,
    /// Fine-grained weathered grey stone with no joints, for single
    /// dressed blocks.
    Granite,
    Plaster,
    Wood,
    Planks,
    RoofTile,
    MetalShutter,
    Pool,
    Damask,
    /// Warm desert sand, for dune terrain (#734).
    Sand,
    Hills,
    Canal,
    Alps,
    /// One internode of a bamboo culm, node ring at the bottom, for
    /// cylinders repeated along their length (#767).
    Bamboo,
    /// A drooping spray of lance-shaped bamboo leaves, cut out with alpha,
    /// for thin leaf cards (#767).
    BambooLeaf,
    CherrySpray,
    CherryTrail,
    Geranium,
    ReedBed,
    PalmFrond,
    Limewash,
    Casement,
    Shopfront,
    /// The face of a stack of split firewood: rounds, halves and wedges
    /// in uneven courses, with a matching normal map.
    LogEnds,
    /// Coursed sandstone rubble in lime mortar, with a matching normal map.
    Rubble,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecorationMaterial {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    pub color: u32,
    pub roughness: f32,
    pub metallic: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emissive: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<Texture>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Decoration {
    pub shape: Shape,
    pub material: DecorationMaterial,
    pub pos: [f32; 3],
    pub size: [f32; 3],
    pub rot: [f32; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_repeats: Option<[f32; 3]>,
    /// Soft growth that a passing round sets swaying (#758). Visual only:
    /// decorations never stop rounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sway: Option<Sway>,
}

impl Decoration {
    /// The scale of the decoration's unit mesh. Culms are modelled to
    /// their size already.
    pub fn mesh_scale(&self) -> [f32; 3] {
        if self.shape == Shape::Culm {
            [1.; 3]
        } else {
            self.size
        }
    }
}

/// Where a swaying decoration is fixed (#758).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sway {
    /// Fixed at the bottom of its local height, like a stalk or a flower.
    Stem,
    /// Fixed at the top of its local height, like a hanging spray.
    Hang,
}

/// A canopy that drops petals (#758): they fall from `height` above the
/// ground point `pos` to the ground, within `radius` of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PetalFall {
    pub pos: [f32; 3],
    pub radius: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapLight {
    pub pos: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    Privet,
    Shrub02,
    Shrub03,
    Shrub04,
    Fern02,
    Shrub,
    Grass,
    DistantFir,
    /// The full-detail fir, visual only, for trees players walk under.
    Fir,
    GarageCar,
    /// The garage saloon repainted for Main Street, and as a cab with a
    /// roof sign (scripts/make-street-cars.py).
    Sedan,
    Taxi,
    /// The Main Street transit bus (scripts/make-embassy-bus.py).
    Bus,
    /// The parcel van in white for Main Street (scripts/make-street-cars.py).
    Van,
    BistroTable,
    Trattoria,
    BreadDisplay,
    LawOffice,
    Bookcase,
    Folio,
    ParcelVan,
    FireEngine,
    Playground,
    Gateway,
    FountainBasin,
    PavilionRoof,
    /// The whisky bond's still room, kiln pagoda and ghost sign (#837).
    Distillery,
    /// The Temple's near cherry trunks, limbs and twigs (#841), placed at
    /// the world origin: one mesh per tree.
    CherryWood,
    /// The Temple backdrop's five- and three-storey pagodas (#842).
    Pagoda5,
    Pagoda3,
    Portico,
    /// The Embassy's wallpaper and panelling (#814), at the world origin.
    Interior,
    /// The vintage wrecker by Joe's Garage and the armoured SUV at the
    /// Embassy's gate (#814).
    RecoveryTruck,
    EscortSuv,
    /// The Dunmore Distillery's electric delivery truck (#814).
    DistilleryTruck,
    /// The saw-tooth roof over the distillery's hall (#814).
    DistilleryRoof,
    /// What the larger Embassy park adds to its playground (#814), at the
    /// world origin.
    Park,
    /// The signboard and fascia over Luigi's Pizza (#814).
    PizzeriaSign,
    /// The signs over Ghillie & Grill, Sue Yoo & Associates, Loaf at First
    /// Sight, Folio and Joe's Garage on Main Street (#814).
    ShopSigns,
    /// The Temple's boulders: the Rock 07 scan in lichened grey-green granite.
    TempleRock,
}

impl Model {
    /// The client uses the same fixed filenames for loading and for
    /// checking which entries of the downloadable catalog a level needs.
    pub fn file(&self) -> &'static str {
        match self {
            Self::Privet => "privet.glb",
            Self::Shrub02 => "shrub_02.glb",
            Self::Shrub03 => "shrub_03.glb",
            Self::Shrub04 => "shrub_04.glb",
            Self::Fern02 => "fern_02.glb",
            Self::Shrub => "shrub.glb",
            Self::Grass => "grass.glb",
            Self::DistantFir | Self::Fir => "fir.glb",
            Self::GarageCar => "garage-car.glb",
            Self::Sedan => "embassy-sedan.glb",
            Self::Taxi => "embassy-taxi.glb",
            Self::Bus => "embassy-bus.glb",
            Self::Van => "embassy-van.glb",
            Self::BistroTable => "embassy-bistro.glb",
            Self::Trattoria => "embassy-trattoria.glb",
            Self::BreadDisplay => "embassy-bread.glb",
            Self::LawOffice => "embassy-law.glb",
            Self::Bookcase => "embassy-books.glb",
            Self::Folio => "embassy-folio.glb",
            Self::ParcelVan => "embassy-parcel-van.glb",
            Self::FireEngine => "embassy-fire-engine.glb",
            Self::Playground => "embassy-playground.glb",
            Self::Gateway => "embassy-gate.glb",
            Self::FountainBasin => "embassy-basin.glb",
            Self::PavilionRoof => "temple-roof.glb",
            Self::Distillery => "embassy-distillery.glb",
            Self::CherryWood => "temple-cherry-wood.glb",
            Self::Pagoda5 => "temple-pagoda-5.glb",
            Self::Pagoda3 => "temple-pagoda-3.glb",
            Self::Portico => "embassy-portico.glb",
            Self::Interior => "embassy-interior.glb",
            Self::RecoveryTruck => "embassy-recovery-truck.glb",
            Self::EscortSuv => "embassy-escort-suv.glb",
            Self::DistilleryTruck => "embassy-distillery-truck.glb",
            Self::DistilleryRoof => "embassy-distillery-roof.glb",
            Self::Park => "embassy-park.glb",
            Self::PizzeriaSign => "embassy-pizzeria-sign.glb",
            Self::ShopSigns => "embassy-shop-signs.glb",
            Self::TempleRock => "temple-rock.glb",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapModel {
    pub name: Model,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
    pub scale: [f32; 3],
    #[serde(default, skip_serializing_if = "is_false")]
    pub concealment: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerrainMesh {
    /// World-space `(x, z)` origin of grid cell `(0, 0)`.
    pub origin: [f32; 2],
    /// Horizontal spacing between grid samples in metres.
    pub cell_size: f32,
    /// Number of vertices along X (`>= 2`).
    pub cols: usize,
    /// Number of vertices along Z (`>= 2`).
    pub rows: usize,
    /// Row-major (`z * cols + x`) elevation samples in metres.
    pub heights: Vec<f32>,
    #[serde(default = "default_terrain_texture")]
    pub texture: Texture,
    #[serde(default = "default_terrain_color")]
    pub color: u32,
    /// World metres per texture repeat.
    #[serde(default = "default_terrain_uv_scale")]
    pub uv_scale: f32,
    /// Optional row-major foot wear per sample, 0 (untrodden) to 255 (bare
    /// earth), that maps may use to tint worn paths into the ground.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wear: Vec<u8>,
}

fn default_terrain_texture() -> Texture {
    Texture::Soil
}
fn default_terrain_color() -> u32 {
    0xffffff
}
fn default_terrain_uv_scale() -> f32 {
    6.0
}

fn ray_triangle(
    origin: Vec3,
    dir: Vec3,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    limit: f32,
) -> Option<(f32, Vec3)> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < 1e-7 {
        return None;
    }
    let f = 1.0 / a;
    let s = origin - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t < 0.0 || t > limit {
        return None;
    }
    let mut n = e1.cross(e2).normalize_or(Vec3::Y);
    if n.y < 0.0 {
        n = -n;
    }
    Some((t, n))
}

impl TerrainMesh {
    fn vertex(&self, c: usize, r: usize) -> Vec3 {
        Vec3::new(
            self.origin[0] + c as f32 * self.cell_size,
            self.heights[r * self.cols + c],
            self.origin[1] + r as f32 * self.cell_size,
        )
    }

    /// Exact height and triangle normal at `(x, z)` matching `scene::build_terrain_mesh`
    /// (`[i00, i01, i10]` and `[i10, i01, i11]`).
    pub fn sample(&self, x: f32, z: f32) -> Option<(f32, Vec3)> {
        let fx = (x - self.origin[0]) / self.cell_size;
        let fz = (z - self.origin[1]) / self.cell_size;
        let max_c = (self.cols - 1) as f32;
        let max_r = (self.rows - 1) as f32;
        if fx < 0. || fz < 0. || fx > max_c || fz > max_r {
            return None;
        }
        let c = (fx.floor() as usize).min(self.cols - 2);
        let r = (fz.floor() as usize).min(self.rows - 2);
        let u = (fx - c as f32).clamp(0., 1.);
        let v = (fz - r as f32).clamp(0., 1.);
        let v00 = self.vertex(c, r);
        let v10 = self.vertex(c + 1, r);
        let v01 = self.vertex(c, r + 1);
        let v11 = self.vertex(c + 1, r + 1);
        let (y, n) = if u + v <= 1.0 {
            let y = v00.y + (v10.y - v00.y) * u + (v01.y - v00.y) * v;
            let n = (v01 - v00).cross(v10 - v00).normalize_or(Vec3::Y);
            (y, n)
        } else {
            let u2 = 1.0 - u;
            let v2 = 1.0 - v;
            let y = v11.y + (v01.y - v11.y) * u2 + (v10.y - v11.y) * v2;
            let n = (v01 - v10).cross(v11 - v10).normalize_or(Vec3::Y);
            (y, n)
        };
        Some((y, if n.y < 0. { -n } else { n }))
    }

    /// Match the diagonal used by the rendered terrain and height samples.
    fn cell_triangles(&self, c: usize, r: usize) -> [(Vec3, Vec3, Vec3); 2] {
        let v00 = self.vertex(c, r);
        let v10 = self.vertex(c + 1, r);
        let v01 = self.vertex(c, r + 1);
        let v11 = self.vertex(c + 1, r + 1);
        [(v00, v01, v10), (v10, v01, v11)]
    }

    /// Exact ray intersection against the triangulated terrain grid.
    pub fn cast_ray(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<(f32, Vec3)> {
        let min_x = self.origin[0];
        let min_z = self.origin[1];
        let max_x = min_x + (self.cols - 1) as f32 * self.cell_size;
        let max_z = min_z + (self.rows - 1) as f32 * self.cell_size;

        // Fast vertical-ray path (ground probes & spawn height queries).
        if dir.x.abs() < 1e-6 && dir.z.abs() < 1e-6 && dir.y < 0. {
            let (y, n) = self.sample(origin.x, origin.z)?;
            let dist = (origin.y - y) / (-dir.y);
            if dist >= 0. && dist <= limit {
                return Some((dist, n));
            }
            return None;
        }

        // Clip ray XZ span to terrain bounds.
        let end = origin + dir * limit;
        let seg_min_x = origin.x.min(end.x).max(min_x);
        let seg_max_x = origin.x.max(end.x).min(max_x);
        let seg_min_z = origin.z.min(end.z).max(min_z);
        let seg_max_z = origin.z.max(end.z).min(max_z);
        if seg_min_x > seg_max_x || seg_min_z > seg_max_z {
            return None;
        }
        let c0 = (((seg_min_x - min_x) / self.cell_size).floor() as isize).max(0) as usize;
        let c1 = (((seg_max_x - min_x) / self.cell_size).floor() as isize)
            .clamp(0, (self.cols - 2) as isize) as usize;
        let r0 = (((seg_min_z - min_z) / self.cell_size).floor() as isize).max(0) as usize;
        let r1 = (((seg_max_z - min_z) / self.cell_size).floor() as isize)
            .clamp(0, (self.rows - 2) as isize) as usize;

        let mut best = limit;
        let mut hit = None;
        for r in r0..=r1 {
            // Only the columns that the ray crosses within this row, plus one
            // to each side for rounding.
            let (mut c0, mut c1) = (c0, c1);
            if dir.z.abs() > 1e-6 {
                let x = |r: usize| {
                    let z = min_z + r as f32 * self.cell_size;
                    let t = ((z - origin.z) / dir.z).clamp(0., limit);
                    (origin.x + dir.x * t - min_x) / self.cell_size
                };
                let (x0, x1) = (x(r), x(r + 1));
                c0 = c0.max((x0.min(x1).floor() - 1.).max(0.) as usize);
                c1 = c1.min((x0.max(x1).floor() + 1.).max(0.) as usize);
            }
            for c in c0..=c1 {
                for (a, b, d) in self.cell_triangles(c, r) {
                    if let Some((t, n)) = ray_triangle(origin, dir, a, b, d, best) {
                        best = t;
                        hit = Some((t, n));
                    }
                }
            }
        }
        hit
    }

    /// Check the foot of the capsule against the finite triangles it overlaps.
    pub fn overlaps_capsule(&self, feet: Vec3, _height: f32, radius: f32) -> bool {
        use avian3d::parry::{query::PointQuery, shape::Triangle};

        const SKIN: f32 = 0.002;
        if self
            .sample(feet.x, feet.z)
            .is_some_and(|(y, _)| feet.y < y - SKIN)
        {
            return true;
        }
        // An infinite tangent plane on the far side of a crest reaches up
        // through flat ground on this side. Only the triangle itself can block.
        let center = feet + Vec3::Y * radius;
        let cells = |v: f32, origin: f32, count: usize| {
            let at = |x| (((x - origin) / self.cell_size) as usize).min(count - 2);
            at(v - radius)..=at(v + radius)
        };
        let cols = cells(feet.x, self.origin[0], self.cols);
        let rows = cells(feet.z, self.origin[1], self.rows);
        for r in rows {
            for c in cols.clone() {
                for (a, b, d) in self.cell_triangles(c, r) {
                    if feet.y >= a.y.max(b.y).max(d.y) - SKIN {
                        continue;
                    }
                    let face = Triangle::new(a.into(), b.into(), d.into());
                    let nearest = face.project_local_point(center, false).point;
                    if center.distance_squared(nearest.into()) < (radius - SKIN).powi(2) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapEnvironment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fog_color: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fog_start: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fog_end: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun_direction: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun_illuminance: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambient_brightness: Option<f32>,
    /// Colour of the sun or moon light as `0xRRGGBB`, such as a blue moon
    /// for a night map (#734).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sun_color: Option<u32>,
    /// Multiplies the ambient light's colour as `0xRRGGBB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambient_tint: Option<u32>,
    /// Multiplies the sky dome and fog as `0xRRGGBB`; a dark tint brings
    /// out the stars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sky_tint: Option<u32>,
}

/// Canonical physical material categories for collision trimesh triangles (#94).
pub const PHYSICAL_SURFACES: [&str; 6] = ["stone", "grass", "dirt", "wood", "metal", "glass"];

pub fn intern_physical_surface(name: &str) -> Option<&'static str> {
    Some(match name {
        "stone" => "stone",
        "grass" => "grass",
        "dirt" => "dirt",
        "wood" => "wood",
        "metal" => "metal",
        "glass" => "glass",
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CollisionMesh {
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<[u32; 3]>,
    /// Optional palette of physical material names (`"grass"`, `"dirt"`, `"stone"`,
    /// `"wood"`, `"metal"`, `"glass"`). Empty for legacy maps (falls back to `"stone"`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<String>,
    /// Optional per-triangle index into `materials` (length == `indices.len()`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tri_materials: Vec<u8>,
}

/// Longest side of a baked minimap grid.
pub const MAX_MINIMAP_SIDE: u32 = 1_024;

/// A north-up minimap grid (#137). `cells` is run-length encoded row by row
/// from the north-west corner: an optional count, then `.` empty, `g`
/// ground, `l` low cover, `t` tree or `s` structure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MinimapData {
    /// World `(x, z)` of the north-west corner.
    pub min: [f32; 2],
    /// World `(x, z)` size the grid covers.
    pub span: [f32; 2],
    pub cols: u32,
    pub rows: u32,
    pub cells: String,
}

pub enum VisualChange {
    Details,
    Growth(Vec<usize>),
    Solids,
}

#[derive(Default)]
pub struct MapDetails {
    pub foliage: super::Foliage,
    /// Only a live delta against this exact scene can reuse its other layers.
    pub live_edit: Option<(Option<[u8; 32]>, VisualChange)>,
    pub surface_tiles: std::collections::BTreeMap<usize, String>,
    /// The map file's id, such as `river` for an upload in the Castle slot.
    pub name: String,
    pub decorations: Vec<Decoration>,
    pub lights: Vec<MapLight>,
    pub models: Vec<MapModel>,
    pub spawns: Vec<[f32; 2]>,
    /// Reserve respawn pockets used when a team's own spawns are unsafe (#750).
    pub fallback_spawns: Vec<[f32; 2]>,
    /// Canopies that drop drifting petals (#758).
    pub petals: Vec<PetalFall>,
    pub hideouts: Vec<[f32; 2]>,
    pub stations: Vec<[f32; 2]>,
    pub terrain: Option<TerrainMesh>,
    pub visual_scene: Option<String>,
    pub environment: Option<MapEnvironment>,
    pub collision_trimesh: Option<Collider>,
    pub collision_tri_materials: Vec<&'static str>,
    pub ladders: Vec<Ladder>,
    pub minimap: Option<MinimapData>,
    /// The map's doors and where they stand (#270).
    pub doors: Vec<super::doors::Door>,
    /// Cloth flags (#354).
    pub flags: Vec<FlagData>,
    /// Glass window panes and how they stand (#366).
    pub panes: Vec<super::glass::Pane>,
    /// Lettered signs (#521).
    pub signs: Vec<SignData>,
    /// Animated fountain water (#513).
    pub fountains: Vec<FountainData>,
    /// Street-art murals (#520).
    pub murals: Vec<MuralData>,
    /// Props that shots set turning, and how they stand (#851).
    pub spinners: Vec<super::spinners::Spinner>,
    /// Counts the spinner events a client cannot foresee (#851).
    pub spin_epoch: u32,
}

/// True when `slug` is a safe map identifier (`1..=32` lowercase ASCII letters,
/// digits, `_`, or `-`). Prevents path traversal in bundled and PVC lookups (#129).
pub fn valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 32
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// Maps any valid map slug to its `FC07` wire `Level` slot (`Range`, `Embassy`,
/// or `Castle` for Castle and all custom/uploaded PVC maps like `wilderness`, `river`, `docks`).
pub fn level_for_slug(slug: &str) -> Level {
    match slug {
        "range" => Level::Range,
        "embassy" => Level::Embassy,
        _ => Level::Castle,
    }
}

pub fn id(level: Level) -> &'static str {
    match level {
        Level::Range => "range",
        Level::Embassy => "embassy",
        Level::Castle => "castle",
    }
}

/// The editor and local practice client need the selected file, even when
/// several bundled maps share one wire slot.
pub fn path(level: Level) -> PathBuf {
    PathBuf::from(format!("assets/maps/{}.map.json", active_slug(level)))
}

/// A bundled file under the game folder. `fc-sim`'s own tests run from
/// `crates/fc-sim`, so they look two folders up (#131).
fn bundled(path: impl AsRef<Path>) -> PathBuf {
    #[cfg(test)]
    return Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(path);
    #[cfg(not(test))]
    path.as_ref().to_path_buf()
}

/// Closed vocabulary for solid names. A map that uses an unknown name,
/// or uses a scenery-only name like `"fir"` as a solid, fails validation
/// rather than leaking a fresh `&'static str`.
pub const SOLID_NAMES: &[&str] = &[
    "ground",
    "water",
    // A mown lawn: grass underfoot, drawn with short meadow blades (#466).
    "lawn",
    "backstop",
    "board",
    "post",
    "wall",
    "brick",
    "lintel",
    "crawlspace",
    "bank",
    "platform",
    "wood",
    "trunk",
    "siding",
    "roof",
    "timber",
    "beam",
    "gable",
    "ridge",
    "threshold",
    "step",
    "moving plate",
    "rail",
    "rail support",
    "metal",
    "asphalt",
    "stone",
    "glass",
    // Expanded building facade and interior pieces (#21).
    "facade",
    "stucco",
    "concrete",
    "cobble",
    "shutter",
    "parapet",
    "column",
    "balcony",
    "arch",
    "floor",
    "ceiling",
    "counter",
    "partition",
    "stair",
    // Loose roof ballast, crunching underfoot (#814).
    "gravel",
];

fn intern_solid(name: &str) -> Option<&'static str> {
    if matches!(name, "chair" | "chair_part") {
        return Some("wood");
    }
    SOLID_NAMES.iter().find(|&&n| n == name).copied()
}

/// Shared geometry + solid cover boxes `(local_center, size, rgb)` for static
/// non-drivable vehicles so visible geometry and solid metal cover match 1:1
/// on both client and server (Issue #19).
pub fn vehicle_cover_boxes(kind: &str) -> &'static [([f32; 3], [f32; 3], u32)] {
    match kind {
        "car" => &[
            ([0.0, 0.52, 0.0], [1.80, 0.72, 4.20], 0x3b4a56),
            ([0.0, 1.16, 0.15], [1.58, 0.56, 2.05], 0x2a333b),
        ],
        "bus" => &[
            ([0.0, 0.95, 0.0], [2.50, 1.50, 10.20], 0x8b6a38),
            ([0.0, 2.30, 0.0], [2.44, 1.20, 9.95], 0x343c40),
        ],
        "tank" => &[
            ([0.0, 0.85, 0.0], [3.40, 1.30, 6.80], 0x475038),
            ([0.0, 1.90, -0.30], [2.35, 0.82, 2.95], 0x3d4631),
            ([0.0, 1.95, -3.55], [0.22, 0.22, 3.60], 0x2f3528),
        ],
        _ => &[],
    }
}

/// Closed vocabulary for scenery names (renderer-only placements, plus static
/// vehicles and trees that synthesize matching collision-only solids).
fn intern_scenery(name: &str) -> Option<&'static str> {
    Some(match name {
        "fir" => "fir",
        "fir_boughs" => "fir_boughs",
        "birch_leaves" => "birch_leaves",
        "pine" => "pine",
        "birch" => "birch",
        "shrub" => "shrub",
        "bush" => "bush",
        "hedge" => "hedge",
        "grass" => "grass",
        "tall_grass" => "tall_grass",
        "fern" => "fern",
        "ground_cover" => "ground_cover",
        "rock" => "rock",
        "camo_net" => "camo_net",
        "car" => "car",
        "bus" => "bus",
        "tank" => "tank",
        _ => return None,
    })
}

fn invalid<E: Into<Box<dyn std::error::Error + Send + Sync>>>(msg: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn check_coord(kind: &str, i: usize, name: &str, v: f32, limit: f32) -> io::Result<()> {
    if !v.is_finite() || v.abs() > limit {
        return Err(invalid(format!(
            "{kind} {i} '{name}' coordinate {v} outside [{min}, {max}]",
            min = -limit,
            max = limit
        )));
    }
    Ok(())
}

fn check_quat(kind: &str, i: usize, name: &str, rot: [f32; 4]) -> io::Result<()> {
    if !rot.iter().all(|v| v.is_finite()) {
        return Err(invalid(format!(
            "{kind} {i} '{name}' has non-finite rotation"
        )));
    }
    let norm_sq: f32 = rot.iter().map(|v| v * v).sum();
    if (norm_sq - 1.0).abs() > QUAT_NORM_TOL {
        return Err(invalid(format!(
            "{kind} {i} '{name}' rotation not unit length (|q|^2 = {norm_sq})"
        )));
    }
    Ok(())
}

/// Session tiles travel with the map. Bound both encoded and decoded sizes.
pub fn surface_tile(encoded: &str) -> io::Result<image::RgbaImage> {
    use base64::Engine;
    let bad = || io::Error::other("Expected a square JPEG tile up to 512 px and 21 KB");
    if encoded.len() > 28000 {
        return Err(bad());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| bad())?;
    let mut reader =
        image::ImageReader::with_format(io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(512);
    limits.max_image_height = Some(512);
    limits.max_alloc = Some(4 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| bad())?;
    if img.width() != img.height() || img.width() < 32 {
        return Err(bad());
    }
    Ok(img.into_rgba8())
}

impl MapFile {
    pub fn validate(&self, level: Level) -> io::Result<()> {
        if self.surface_tiles.len() > 12 {
            return Err(io::Error::other("At most twelve custom surfaces per map"));
        }
        for (&idx, tile) in &self.surface_tiles {
            if !self.solids.get(idx).is_some_and(SolidData::texturable) {
                return Err(io::Error::other("Missing tile target"));
            }
            surface_tile(tile)?;
        }
        if self.schema != SCHEMA {
            return Err(invalid(format!(
                "map schema {} is not supported (expected {})",
                self.schema, SCHEMA
            )));
        }
        let id_ok = match level {
            Level::Range | Level::Embassy => self.id == id(level),
            Level::Castle => {
                valid_slug(&self.id) && !matches!(self.id.as_str(), "range" | "embassy")
            }
        };
        if !id_ok {
            return Err(invalid(format!(
                "map id '{}' does not match requested level {:?}",
                self.id, level
            )));
        }
        if self.spawns.len() != SPAWN_SLOTS {
            return Err(invalid(format!(
                "map '{}' has {} spawns, expected {}",
                self.id,
                self.spawns.len(),
                SPAWN_SLOTS
            )));
        }
        if self.solids.len() > MAX_SOLIDS {
            return Err(invalid(format!(
                "map '{}' has {} solids, exceeds MAX_SOLIDS={MAX_SOLIDS}",
                self.id,
                self.solids.len()
            )));
        }
        if self.scenery.len() > MAX_SCENERY {
            return Err(invalid(format!(
                "map '{}' has {} scenery, exceeds MAX_SCENERY={MAX_SCENERY}",
                self.id,
                self.scenery.len()
            )));
        }
        for (i, s) in self.spawns.iter().enumerate() {
            if !s.yaw.is_finite() || s.yaw.abs() > MAX_YAW {
                return Err(invalid(format!(
                    "spawn {i} has out-of-range yaw {} (|yaw| must be < {MAX_YAW})",
                    s.yaw
                )));
            }
            for (axis, v) in ["x", "z"].iter().zip(s.pos.iter()) {
                if !v.is_finite() || v.abs() > MAX_SPAWN_COORD {
                    return Err(invalid(format!(
                        "spawn {i} {axis}={v} outside ±{MAX_SPAWN_COORD}"
                    )));
                }
            }
        }
        for (i, s) in self.solids.iter().enumerate() {
            if intern_solid(&s.name).is_none() {
                return Err(invalid(format!(
                    "solid {i} uses unknown or non-solid name '{}'",
                    s.name
                )));
            }
            for v in s.pos.iter() {
                check_coord("solid", i, &s.name, *v, MAX_COORD)?;
            }
            for v in s.size.iter() {
                if !v.is_finite() || *v < MIN_SIZE || *v > MAX_SIZE {
                    return Err(invalid(format!(
                        "solid {i} '{}' size {v} outside [{MIN_SIZE}, {MAX_SIZE}]",
                        s.name
                    )));
                }
            }
            check_quat("solid", i, &s.name, s.rot)?;
        }
        for (i, p) in self.scenery.iter().enumerate() {
            if intern_scenery(&p.name).is_none() {
                return Err(invalid(format!(
                    "scenery {i} uses unknown or non-scenery name '{}'",
                    p.name
                )));
            }
            for v in p.pos.iter() {
                check_coord("scenery", i, &p.name, *v, MAX_COORD)?;
            }
            for v in p.scale.iter() {
                if !v.is_finite() || *v < MIN_SCALE || *v > MAX_SCALE {
                    return Err(invalid(format!(
                        "scenery {i} '{}' scale {v} outside [{MIN_SCALE}, {MAX_SCALE}]",
                        p.name
                    )));
                }
            }
            check_quat("scenery", i, &p.name, p.rot)?;
        }
        self.validate_visuals()?;
        Ok(())
    }

    fn validate_visuals(&self) -> io::Result<()> {
        fn bounded(value: f32, min: f32, max: f32) -> bool {
            value.is_finite() && (min..=max).contains(&value)
        }
        if self.decorations.len() > MAX_DECORATIONS
            || self.models.len() > 4096
            || self.lights.len() > 24
        {
            return Err(invalid(
                "map exceeds decoration, model, or light count limit",
            ));
        }
        if self.hideouts.len() > 64 {
            return Err(invalid("map exceeds hideout count limit"));
        }
        for (i, pos) in self.hideouts.iter().enumerate() {
            for &v in pos {
                check_coord("hideout", i, "", v, MAX_COORD)?;
            }
        }
        if self.fallback_spawns.len() > MAX_FALLBACK_SPAWNS {
            return Err(invalid(format!(
                "map has {} fallback spawns, max {MAX_FALLBACK_SPAWNS}",
                self.fallback_spawns.len()
            )));
        }
        if self.petals.len() > MAX_PETAL_FALLS {
            return Err(invalid(format!(
                "map has {} petal falls, max {MAX_PETAL_FALLS}",
                self.petals.len()
            )));
        }
        for (i, fall) in self.petals.iter().enumerate() {
            for &v in &fall.pos {
                check_coord("petal fall", i, "", v, MAX_COORD)?;
            }
            if !(fall.radius > 0. && fall.radius <= 20. && fall.height > 0. && fall.height <= 30.) {
                return Err(invalid(format!(
                    "petal fall {i} needs a radius in (0, 20] and a height in (0, 30]"
                )));
            }
        }
        for (i, pos) in self.fallback_spawns.iter().enumerate() {
            for &v in pos {
                check_coord("fallback spawn", i, "", v, MAX_SPAWN_COORD)?;
            }
        }
        if self.stations.len() > SPAWN_SLOTS || (self.id != "range" && !self.stations.is_empty()) {
            return Err(invalid("invalid training station count"));
        }
        for (i, pos) in self.stations.iter().enumerate() {
            for &v in pos {
                check_coord("station", i, "", v, MAX_COORD)?;
            }
            if *pos == [0., 0.] {
                return Err(invalid("training station cannot face itself at the origin"));
            }
        }
        if self.flags.len() > MAX_FLAGS {
            return Err(invalid(format!("too many flags (max {MAX_FLAGS})")));
        }
        for (i, flag) in self.flags.iter().enumerate() {
            for v in flag.hoist {
                check_coord("flag", i, "", v, MAX_COORD)?;
            }
            if !flag.yaw.is_finite() || !flag.size.iter().all(|&v| bounded(v, 0.2, 6.)) {
                return Err(invalid(format!(
                    "flag {i} needs a finite yaw and a 0.2-6 m size"
                )));
            }
        }
        if self.signs.len() > MAX_SIGNS {
            return Err(invalid(format!("too many signs (max {MAX_SIGNS})")));
        }
        for (i, sign) in self.signs.iter().enumerate() {
            for v in sign.pos {
                check_coord("sign", i, "", v, MAX_COORD)?;
            }
            if !sign.yaw.is_finite()
                || !sign.size.iter().all(|&v| bounded(v, 0.05, 8.))
                || !sign_text_is_valid(&sign.text)
                || [sign.paper, sign.ink]
                    .iter()
                    .flatten()
                    .any(|&c| c > 0xff_ffff)
            {
                return Err(invalid(format!(
                    "sign {i} needs a finite yaw, a 0.05-8 m size and 1-{MAX_SIGN_TEXT} \
                     upper-case letters, digits, spaces, & or ', \
                     and 0xRRGGBB colours"
                )));
            }
        }
        if self.murals.len() > MAX_MURALS {
            return Err(invalid(format!("too many murals (max {MAX_MURALS})")));
        }
        for (i, mural) in self.murals.iter().enumerate() {
            for v in mural.pos {
                check_coord("mural", i, "", v, MAX_COORD)?;
            }
            if !mural.yaw.is_finite()
                || !mural.size.iter().all(|&v| bounded(v, 0.5, 32.))
                || mural.wall > 0xffffff
            {
                return Err(invalid(format!(
                    "mural {i} needs a finite yaw, a 0.5-32 m size and an RGB wall colour"
                )));
            }
            if let Some([l, b, r, t]) = mural.cutout {
                let half = [mural.size[0] / 2. + 1e-3, mural.size[1] / 2. + 1e-3];
                let across = -half[0]..=half[0];
                let up = -half[1]..=half[1];
                if !(l < r
                    && b < t
                    && [l, r].iter().all(|v| across.contains(v))
                    && [b, t].iter().all(|v| up.contains(v)))
                {
                    return Err(invalid(format!(
                        "mural {i}'s cutout must be a rectangle inside the mural"
                    )));
                }
            }
        }
        if self.fountains.len() > MAX_FOUNTAINS {
            return Err(invalid(format!("too many fountains (max {MAX_FOUNTAINS})")));
        }
        for (i, fountain) in self.fountains.iter().enumerate() {
            for v in fountain.surface {
                check_coord("fountain", i, "", v, MAX_COORD)?;
            }
            for jet in &fountain.jets {
                for v in jet.spout.into_iter().chain(jet.land) {
                    check_coord("fountain", i, " jet", v, MAX_COORD)?;
                }
            }
            if !fountain.size.iter().all(|&v| bounded(v, 0.2, 16.))
                || (fountain.round && fountain.octagonal)
                || fountain.color > 0xffffff
                || fountain.jets.len() > MAX_JETS
                || fountain.jets.iter().any(|j| j.spout[1] <= j.land[1])
            {
                return Err(invalid(format!(
                    "fountain {i} needs a 0.2-16 m surface, an RGB colour and at \
                     most {MAX_JETS} jets that each fall from their spout"
                )));
            }
        }
        for (i, prop) in self.decorations.iter().enumerate() {
            for v in prop.pos {
                check_coord("decoration", i, "", v, MAX_COORD)?;
            }
            check_quat("decoration", i, "", prop.rot)?;
            if !prop
                .size
                .into_iter()
                .all(|v| bounded(v, MIN_SIZE, MAX_SIZE))
                || prop.material.opacity.is_some_and(|a| !bounded(a, 0., 1.))
                || !bounded(prop.material.roughness, 0., 1.)
                || !bounded(prop.material.metallic, 0., 1.)
                || prop.material.color > 0xffffff
                || prop
                    .material
                    .emissive
                    .is_some_and(|rgb| !rgb.into_iter().all(|v| bounded(v, 0., 100_000.)))
                || prop
                    .texture_repeats
                    .is_some_and(|size| !size.into_iter().all(|v| bounded(v, MIN_SCALE, MAX_SCALE)))
            {
                return Err(invalid(format!("invalid decoration {i} size or material")));
            }
        }
        for (i, model) in self.models.iter().enumerate() {
            for v in model.pos {
                check_coord("model", i, "", v, MAX_COORD)?;
            }
            check_quat("model", i, "", model.rot)?;
            if !model
                .scale
                .into_iter()
                .all(|v| bounded(v, MIN_SCALE, MAX_SCALE))
            {
                return Err(invalid(format!("invalid model {i} scale")));
            }
        }
        for (i, light) in self.lights.iter().enumerate() {
            for v in light.pos {
                check_coord("light", i, "", v, MAX_COORD)?;
            }
            if !light.color.into_iter().all(|v| bounded(v, 0., 1.))
                || !bounded(light.intensity, 0., 2_000_000.)
                || !bounded(light.range, 0., 25.)
                || !bounded(light.radius, 0., 5.)
            {
                return Err(invalid(format!("invalid light {i}")));
            }
        }
        if let Some(terrain) = &self.terrain {
            for v in terrain.origin {
                check_coord("terrain", 0, "origin", v, MAX_COORD)?;
            }
            if !bounded(terrain.cell_size, 0.5, 64.)
                || terrain.cols < 2
                || terrain.rows < 2
                || terrain.cols > 257
                || terrain.rows > 257
                || terrain.cols.saturating_mul(terrain.rows) > 65_536
                || terrain.heights.len() != terrain.cols * terrain.rows
                || terrain.color > 0xffffff
                || !bounded(terrain.uv_scale, 0.25, 100.)
            {
                return Err(invalid("invalid terrain grid dimensions or parameters"));
            }
            for (i, &h) in terrain.heights.iter().enumerate() {
                if !h.is_finite() || h.abs() > MAX_COORD {
                    return Err(invalid(format!(
                        "terrain height sample {i} ({h}) outside ±{MAX_COORD}"
                    )));
                }
            }
        }
        if let Some(scene) = &self.visual_scene
            && (scene.is_empty()
                || scene.len() > 256
                || scene.starts_with('/')
                || scene.contains("..")
                || scene.contains('\\')
                || !scene.to_ascii_lowercase().ends_with(".glb"))
        {
            return Err(invalid(format!(
                "invalid visual_scene path '{scene}' (must be a safe relative .glb path)"
            )));
        }
        if let Some(env) = &self.environment
            && ([env.fog_color, env.sun_color, env.ambient_tint, env.sky_tint]
                .iter()
                .any(|c| c.is_some_and(|c| c > 0xffffff))
                || env.fog_start.is_some_and(|v| !bounded(v, 0., 2000.))
                || env.fog_end.is_some_and(|v| !bounded(v, 1., 4000.))
                || env
                    .sun_illuminance
                    .is_some_and(|v| !bounded(v, 0., 500_000.))
                || env
                    .ambient_brightness
                    .is_some_and(|v| !bounded(v, 0., 100_000.))
                || env.sun_direction.is_some_and(|d| {
                    !d.iter().all(|v| v.is_finite()) || Vec3::from_array(d).length_squared() < 1e-4
                }))
        {
            return Err(invalid("invalid map environment parameters"));
        }
        if let Some(cm) = &self.collision_mesh {
            if cm.vertices.len() > 100_000 || cm.indices.len() > 150_000 {
                return Err(invalid("collision_mesh exceeds vertex/triangle budget"));
            }
            for (i, v) in cm.vertices.iter().enumerate() {
                for c in *v {
                    check_coord("collision_mesh", i, "vertex", c, MAX_COORD)?;
                }
            }
            let n = cm.vertices.len() as u32;
            for (i, tri) in cm.indices.iter().enumerate() {
                if tri.iter().any(|&idx| idx >= n) {
                    return Err(invalid(format!(
                        "collision_mesh triangle {i} index out of range"
                    )));
                }
            }
            if !cm.tri_materials.is_empty() {
                if cm.tri_materials.len() != cm.indices.len() {
                    return Err(invalid(
                        "collision_mesh tri_materials length must match indices length",
                    ));
                }
                if cm.materials.is_empty() || cm.materials.len() > 255 {
                    return Err(invalid(
                        "collision_mesh materials palette is empty or too large",
                    ));
                }
                for m in &cm.materials {
                    if intern_physical_surface(m).is_none() {
                        return Err(invalid(format!(
                            "collision_mesh unknown physical material '{m}'"
                        )));
                    }
                }
                let mlen = cm.materials.len();
                for (i, &midx) in cm.tri_materials.iter().enumerate() {
                    if (midx as usize) >= mlen {
                        return Err(invalid(format!(
                            "collision_mesh triangle {i} material index {midx} out of range"
                        )));
                    }
                }
            }
        }
        if self.ladders.len() > 64 {
            return Err(invalid("too many ladders (max 64)"));
        }
        for (i, l) in self.ladders.iter().enumerate() {
            for c in l.pos {
                check_coord("ladder", i, "pos", c, MAX_COORD)?;
            }
            if !l.height.is_finite() || !(1.0..=24.0).contains(&l.height) {
                return Err(invalid(format!("ladder {i} invalid height {}", l.height)));
            }
            let nlen = l.normal[0].hypot(l.normal[1]);
            if !nlen.is_finite() || nlen < 0.5 {
                return Err(invalid(format!("ladder {i} invalid normal {:?}", l.normal)));
            }
        }
        if let Some(minimap) = &self.minimap {
            minimap
                .decode()
                .map_err(|e| invalid(format!("invalid minimap: {e}")))?;
        }
        if self.doors.len() > MAX_DOORS {
            return Err(invalid(format!("too many doors (max {MAX_DOORS})")));
        }
        for (i, d) in self.doors.iter().enumerate() {
            for c in d.hinge {
                check_coord("door", i, "hinge", c, MAX_COORD)?;
            }
            check_coord("door", i, "yaw", d.yaw, MAX_YAW)?;
            let [w, h, t] = d.size;
            if ![w, h, t].iter().all(|v| v.is_finite())
                || !(0.3..=4.).contains(&w)
                || !(0.5..=5.).contains(&h)
                || !(0.01..=0.5).contains(&t)
            {
                return Err(invalid(format!("door {i} invalid size {:?}", d.size)));
            }
            if !d.swing.is_finite() || !(0.1..=std::f32::consts::PI).contains(&d.swing.abs()) {
                return Err(invalid(format!("door {i} invalid swing {}", d.swing)));
            }
        }
        if self.windows.len() > MAX_WINDOWS {
            return Err(invalid(format!("too many windows (max {MAX_WINDOWS})")));
        }
        for (i, w) in self.windows.iter().enumerate() {
            for c in w.pos {
                check_coord("window", i, "pos", c, MAX_COORD)?;
            }
            let q = Quat::from_array(w.rot);
            if !w.rot.iter().all(|v| v.is_finite()) || (q.length() - 1.).abs() > QUAT_NORM_TOL {
                return Err(invalid(format!("window {i} invalid rot {:?}", w.rot)));
            }
            let [width, height, thick] = w.size;
            if ![width, height, thick].iter().all(|v| v.is_finite())
                || !(0.1..=6.).contains(&width)
                || !(0.1..=6.).contains(&height)
                || !(0.002..=0.1).contains(&thick)
            {
                return Err(invalid(format!("window {i} invalid size {:?}", w.size)));
            }
            if w.health == 0 {
                return Err(invalid(format!("window {i} has no health")));
            }
            if !(0.0..=1.).contains(&w.retention) {
                return Err(invalid(format!(
                    "window {i} invalid retention {}",
                    w.retention
                )));
            }
        }
        if self.spinners.len() > super::spinners::MAX_SPINNERS {
            return Err(invalid(format!(
                "too many spinners (max {})",
                super::spinners::MAX_SPINNERS
            )));
        }
        for (i, s) in self.spinners.iter().enumerate() {
            for c in s.pivot {
                check_coord("spinner", i, "pivot", c, MAX_COORD)?;
            }
            let axis = Vec3::from_array(s.axis);
            if !axis.is_finite() || axis.length() < 0.5 || axis.length() > 2. {
                return Err(invalid(format!("spinner {i} invalid axis {:?}", s.axis)));
            }
            if !(0.0..=5.).contains(&s.reach) || !(0.01..=10.).contains(&s.length) {
                return Err(invalid(format!("spinner {i} invalid reach or length")));
            }
            if !(0.001..=10_000.).contains(&s.inertia) || !(0.0..=100.).contains(&s.friction) {
                return Err(invalid(format!("spinner {i} invalid inertia or friction")));
            }
            if s.node.is_empty() || s.node.len() > 64 {
                return Err(invalid(format!("spinner {i} invalid node name")));
            }
            if s.solid
                .as_deref()
                .is_some_and(|n| !SOLID_NAMES.contains(&n))
            {
                return Err(invalid(format!("spinner {i} unknown solid {:?}", s.solid)));
            }
        }
        Ok(())
    }

    pub fn to_range(&self, level: Level) -> io::Result<Range> {
        self.validate(level)?;
        let mut range = Range {
            3: level,
            ..Range::default()
        };
        let (collision_trimesh, collision_tri_materials) = match self.collision_mesh.as_ref() {
            Some(cm) if !cm.indices.is_empty() => {
                let verts: Vec<Vec3> = cm.vertices.iter().copied().map(Vec3::from_array).collect();
                let palette: Vec<&'static str> = cm
                    .materials
                    .iter()
                    .filter_map(|m| intern_physical_surface(m))
                    .collect();
                let tri_mats: Vec<&'static str> = cm
                    .tri_materials
                    .iter()
                    .map(|&idx| palette.get(idx as usize).copied().unwrap_or("stone"))
                    .collect();
                (Some(Collider::trimesh(verts, cm.indices.clone())), tri_mats)
            }
            _ => (None, Vec::new()),
        };
        range.5 = MapDetails {
            foliage: Default::default(),
            live_edit: None,
            name: self.id.clone(),
            decorations: self.decorations.clone(),
            lights: self.lights.clone(),
            models: self.models.clone(),
            spawns: self.spawns.iter().map(|s| s.pos).collect(),
            fallback_spawns: self.fallback_spawns.clone(),
            petals: self.petals.clone(),
            hideouts: self.hideouts.clone(),
            stations: self.stations.clone(),
            terrain: self.terrain.clone(),
            visual_scene: self.visual_scene.clone(),
            environment: self.environment.clone(),
            collision_trimesh,
            collision_tri_materials,
            ladders: self
                .ladders
                .iter()
                .map(|l| Ladder {
                    base: Vec3::from_array(l.pos),
                    height: l.height,
                    vehicle: l.vehicle,
                    normal: Vec2::from_array(l.normal).normalize_or(Vec2::X),
                })
                .collect(),
            minimap: self.minimap.clone(),
            doors: Vec::new(),
            flags: self.flags.clone(),
            panes: Vec::new(),
            signs: self.signs.clone(),
            fountains: self.fountains.clone(),
            murals: self.murals.clone(),
            surface_tiles: self.surface_tiles.clone(),
            spinners: Vec::new(),
            spin_epoch: 0,
        };
        for s in &self.solids {
            let name = intern_solid(&s.name).unwrap();
            let pose = Transform {
                translation: Vec3::from_array(s.pos),
                rotation: Quat::from_array(s.rot),
                scale: Vec3::ONE,
            };
            let size = Vec3::from_array(s.size);
            range.0.push(Solid {
                name,
                pose,
                size,
                color: s.color,
                collision_only: s.collision_only,
                collider: Collider::cuboid(size.x, size.y, size.z),
            });
        }
        for p in &self.scenery {
            let name = intern_scenery(&p.name).unwrap();
            let t = Transform {
                translation: Vec3::from_array(p.pos),
                rotation: Quat::from_array(p.rot),
                scale: Vec3::from_array(p.scale),
            };
            range.1.push((name, t));
            // Synthesize exact solid metal cover matching visible vehicle hulls/turrets (Issue #19).
            let vehicle_boxes = vehicle_cover_boxes(name);
            if !vehicle_boxes.is_empty() {
                for &(local_pos, local_size, rgb) in vehicle_boxes {
                    let scaled_size =
                        Vec3::from_array(local_size) * t.scale.abs().max(Vec3::splat(0.25));
                    let world_pos =
                        t.translation + t.rotation * (Vec3::from_array(local_pos) * t.scale);
                    range.0.push(Solid {
                        name: "metal",
                        pose: Transform {
                            translation: world_pos,
                            rotation: t.rotation,
                            scale: Vec3::ONE,
                        },
                        size: scaled_size,
                        color: rgb,
                        collision_only: true,
                        collider: Collider::cuboid(scaled_size.x, scaled_size.y, scaled_size.z),
                    });
                }
            }
            // Ensure every placed tree species (`fir`, `pine`, `birch`) has a solid
            // trunk collider while keeping soft foliage (`shrub`, `hedge`, `grass`,
            // `tall_grass`, `fern`, `ground_cover`) passable (Issues #84, #26).
            if matches!(name, "fir" | "pine" | "birch") {
                let has_trunk = range.0.iter().any(|s| {
                    let d = s.pose.translation - t.translation;
                    s.name == "trunk" && (d.x * d.x + d.z * d.z) < 0.64
                });
                if !has_trunk {
                    let xz = t.scale.x.max(t.scale.z).clamp(0.4, 3.0);
                    let h = (4.2 * t.scale.y.clamp(0.4, 3.0)).clamp(2.4, 10.0);
                    let trunk_ratio = match name {
                        "birch" => 0.24,
                        "pine" => 0.40,
                        _ => 0.34,
                    };
                    let w = (trunk_ratio * xz).clamp(0.20, 0.90);
                    let size = Vec3::new(w, h, w);
                    let pose = Transform {
                        translation: t.translation + Vec3::Y * (h * 0.5),
                        rotation: t.rotation,
                        scale: Vec3::ONE,
                    };
                    range.0.push(Solid {
                        name: "trunk",
                        pose,
                        size,
                        color: 0x574231,
                        collision_only: true,
                        collider: Collider::cuboid(size.x, size.y, size.z),
                    });
                }
            }
        }
        for d in &self.doors {
            range.add_door(d);
        }
        for w in &self.windows {
            range.add_window(w);
        }
        // Spinners claim solids already on the map, so they come last.
        for s in &self.spinners {
            range.add_spinner(s);
        }
        range.5.foliage = super::Foliage::new(&range.1);
        Ok(range)
    }
}

/// Canonical bytes used when writing a map file. Pretty JSON keeps the
/// files diff-friendly; the SHA256 revision just hashes whatever those
/// bytes are, so any deterministic byte stream is acceptable.
#[cfg(any(test, feature = "test-support"))]
pub fn to_bytes(file: &MapFile) -> Vec<u8> {
    let mut out = serde_json::to_vec_pretty(file).expect("serialize map file");
    out.push(b'\n');
    out
}

/// The exact bytes that produced the cached parsed `MapFile`, held so
/// `revision()` and the server's map-push can never disagree with what
/// `parsed()` turned into a `Range`.
struct Cached {
    save_path: Option<PathBuf>,
    bytes: Arc<[u8]>,
    map: MapFile,
    slug: String,
    /// Loaded from an uploaded `FC_PACKAGES` package, not a bundled file (#181).
    uploaded: bool,
}

struct Registry {
    slots: [Option<Arc<Cached>>; 3],
}

impl Registry {
    fn new() -> Self {
        Self {
            slots: [None, None, None],
        }
    }
}

fn slot_index(level: Level) -> usize {
    match level {
        Level::Range => 0,
        Level::Embassy => 1,
        Level::Castle => 2,
    }
}

fn registry() -> &'static RwLock<Registry> {
    static REG: OnceLock<RwLock<Registry>> = OnceLock::new();
    REG.get_or_init(|| RwLock::new(Registry::new()))
}

fn cached(level: Level) -> io::Result<Arc<Cached>> {
    let idx = slot_index(level);
    if let Some(entry) = registry().read().unwrap().slots[idx].clone() {
        return Ok(entry);
    }
    let fresh = Arc::new(read_bundled(id(level), level)?);
    let mut guard = registry().write().unwrap();
    if let Some(existing) = guard.slots[idx].clone() {
        return Ok(existing);
    }
    guard.slots[idx] = Some(fresh.clone());
    Ok(fresh)
}

#[cfg(test)]
fn cached_with<F>(cell: &'static OnceLock<Cached>, load: F) -> io::Result<&'static Cached>
where
    F: FnOnce() -> io::Result<Cached>,
{
    if let Some(c) = cell.get() {
        return Ok(c);
    }
    let fresh = load()?;
    let _ = cell.set(fresh);
    Ok(cell
        .get()
        .expect("cell populated by set() above or a racing initializer"))
}

fn packages_root() -> Option<PathBuf> {
    let (Some(root), Ok(key)) = (
        std::env::var_os("FC_PACKAGES"),
        std::env::var("FC_JOIN_KEY"),
    ) else {
        return None;
    };
    Some(PathBuf::from(root).join(format!("{:x}", Sha256::digest(key.as_bytes()))))
}

/// Largest layout a joining player can download.
pub const MAX_LAYOUT_BYTES: usize = 8 * 1024 * 1024;

/// Why a staged map package cannot be activated (#181).
#[derive(Debug, PartialEq)]
enum PackageError {
    /// Nothing is staged for this map.
    Missing,
    /// A package is staged but fails server validation. The text names the
    /// failing check so the uploader can fix it.
    Rejected(String),
}

fn short_hex(bytes: &[u8]) -> String {
    bytes.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Server validation for a staged package folder (`<slug>/current`). Boot,
/// `/map` and the staged-package check all use this one function, so a
/// package that passes here is exactly what the server activates (#181).
/// It checks the layout schema and limits, builds the collision world,
/// requires every spawn to have standing room, decodes the minimap and reads
/// the referenced visual scene.
fn read_package(
    folder: &Path,
    slug: &str,
    level: Level,
    read_scene: impl FnOnce(&Path, &str) -> io::Result<Vec<u8>>,
) -> Result<(Cached, Option<Vec<u8>>), PackageError> {
    let reject = |reason: String| PackageError::Rejected(reason);
    let folder = match folder.canonicalize() {
        Ok(folder) => folder,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(PackageError::Missing),
        Err(e) => return Err(reject(format!("cannot open the package: {e}"))),
    };
    let rel = format!("assets/maps/{slug}.map.json");
    let bytes =
        std::fs::read(folder.join(&rel)).map_err(|e| reject(format!("cannot read {rel}: {e}")))?;
    if bytes.len() > MAX_LAYOUT_BYTES {
        return Err(reject("layout exceeds transfer limit".into()));
    }
    let mut map: MapFile = serde_json::from_slice(&bytes)
        .map_err(|e| reject(format!("{rel} is not a valid layout: {e}")))?;
    let scene = match map.visual_scene.as_deref() {
        Some(name) => Some(read_scene(&folder.join("assets"), name).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                reject(format!("visual_scene '{name}' is missing from the package"))
            } else {
                reject(format!("visual_scene '{name}' cannot be used: {e}"))
            }
        })?),
        None => None,
    };
    // Packages converted before per-triangle materials get them from their
    // scene, as every client does after download (#228).
    if let Some(scene) = &scene {
        super::map_repair::repair_legacy_collision(&mut map, scene);
    }
    check_spawns(&map, level).map_err(|e| reject(e.to_string()))?;
    Ok((
        Cached {
            save_path: None,
            bytes: bytes.into(),
            map,
            slug: slug.to_owned(),
            uploaded: true,
        },
        scene,
    ))
}

/// The server's verdict on one staged package (#181).
#[derive(Clone, Debug, PartialEq)]
pub struct PackageCheck {
    pub slug: String,
    /// SHA256 of the staged layout, the same revision the lobby reported at upload.
    pub revision: Option<[u8; 32]>,
    /// `Err` holds the reason the server would refuse to activate it.
    pub verdict: Result<(), String>,
}

/// The staged package folders under `FC_PACKAGES`, as `(slug, current)` pairs.
pub fn staged_packages() -> Vec<(String, PathBuf)> {
    let Some(root) = packages_root() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let slug = entry.file_name().to_str()?.to_owned();
            valid_slug(&slug).then(|| (slug, entry.path().join("current")))
        })
        .filter(|(_, current)| current.exists())
        .collect();
    found.sort();
    found
}

/// Run the server's activation checks on a staged package without activating
/// it, so an uploader learns of a problem before the next restart (#181).
pub fn check_package(
    folder: &Path,
    slug: &str,
    read_scene: impl FnOnce(&Path, &str) -> io::Result<Vec<u8>>,
) -> PackageCheck {
    let revision = std::fs::read(folder.join(format!("assets/maps/{slug}.map.json")))
        .ok()
        .map(|bytes| Sha256::digest(&bytes).into());
    let verdict = match read_package(folder, slug, level_for_slug(slug), read_scene) {
        Ok(_) => Ok(()),
        Err(PackageError::Missing) => Err("no package is staged".to_owned()),
        Err(PackageError::Rejected(reason)) => Err(reason),
    };
    PackageCheck {
        slug: slug.to_owned(),
        revision,
        verdict,
    }
}

/// True when `level`'s active map came from an uploaded package (#181).
pub fn active_is_uploaded(level: Level) -> bool {
    registry().read().unwrap().slots[slot_index(level)]
        .as_ref()
        .is_some_and(|c| c.uploaded)
}

/// The base catalog, before any server packages override bundled maps.
pub fn bundled_maps() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if let Ok(entries) = std::fs::read_dir(bundled("assets/maps")) {
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && let Some(slug) = name.strip_suffix(".map.json")
                && valid_slug(slug)
            {
                found.insert(slug.to_owned());
            }
        }
    }
    found
}

/// Discover all available map slugs from bundled `assets/maps/*.map.json` and
/// any staged PVC packages under `FC_PACKAGES` (#129).
pub fn discover_maps() -> Vec<String> {
    let mut found = bundled_maps();
    if let Some(root) = packages_root()
        && let Ok(entries) = std::fs::read_dir(root)
    {
        for entry in entries.flatten() {
            if let Some(slug) = entry.file_name().to_str()
                && valid_slug(slug)
            {
                let map_json = entry
                    .path()
                    .join("current")
                    .join("assets")
                    .join("maps")
                    .join(format!("{slug}.map.json"));
                if map_json.is_file() {
                    found.insert(slug.to_owned());
                }
            }
        }
    }
    found.into_iter().collect()
}

/// Return the active map slug loaded in `level`'s slot (e.g. `"wilderness"` when
/// a custom PVC map is active in the `Level::Castle` wire slot).
#[allow(dead_code)]
pub fn active_slug(level: Level) -> String {
    let idx = slot_index(level);
    registry().read().unwrap().slots[idx]
        .as_ref()
        .map(|c| c.slug.clone())
        .unwrap_or_else(|| id(level).to_owned())
}

/// A loaded map: its level, content hash, map file bytes and optional scene.
pub type LoadedMap = (Level, [u8; 32], Arc<[u8]>, Option<Vec<u8>>);

// A snapshot is tied to the exact original package. A replacement upload wins.
fn restore_edits(base: Cached, level: Level) -> io::Result<Cached> {
    let Some(dir) = std::env::var_os("FC_EDIT_SAVES") else {
        return Ok(base);
    };
    restore_from(base, level, Path::new(&dir))
}

fn restore_from(mut base: Cached, level: Level, dir: &Path) -> io::Result<Cached> {
    if !valid_slug(&base.slug) {
        return Err(invalid("Invalid save slug"));
    }
    let path = dir.join(format!(
        "{}-{:x}.json",
        base.slug,
        Sha256::digest(&base.bytes)
    ));
    base.save_path = Some(path.clone());
    match std::fs::read(path) {
        Ok(bytes) => {
            base.map = checked_snapshot(&bytes, level, &base.map)?;
            base.bytes = bytes.into();
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(base)
}

fn checked_snapshot(bytes: &[u8], level: Level, source: &MapFile) -> io::Result<MapFile> {
    if bytes.len() > MAX_LAYOUT_BYTES {
        return Err(invalid("Save too large"));
    }
    let file: MapFile = serde_json::from_slice(bytes)?;
    if file.id != source.id || file.visual_scene != source.visual_scene {
        return Err(invalid("Wrong map for save"));
    }
    check_spawns(&file, level)?;
    Ok(file)
}

fn check_spawns(map: &MapFile, level: Level) -> io::Result<()> {
    let world = map.to_range(level)?;
    for (i, spawn) in map.spawns.iter().enumerate() {
        let [x, z] = spawn.pos;
        let feet = world.spawn_point(x, z).unwrap_or(Vec3::new(x, 0., z));
        if let Some(blocker) = world.blocker(feet + Vec3::Y * 0.015, 1.75) {
            let at = match blocker {
                crate::sim::Blocker::Solid(index, _) => {
                    let c = world.0[index].pose.translation;
                    format!(" centred at ({:.1}, {:.1}, {:.1})", c.x, c.y, c.z)
                }
                _ => String::new(),
            };
            return Err(invalid(format!(
                "spawn {i} at ({x:.1}, {z:.1}) is blocked by {blocker}{at}. \
                 Move the spawn to open ground with 1.75 m of headroom"
            )));
        }
    }
    Ok(())
}

pub fn save_edits(level: Level, slug: &str, bytes: &[u8]) -> io::Result<()> {
    let base = cached(level)?;
    if base.slug != slug {
        return Err(invalid("Map changed. Save again."));
    }
    persist(&base, level, bytes)
}

fn persist(base: &Cached, level: Level, bytes: &[u8]) -> io::Result<()> {
    let path = base
        .save_path
        .as_ref()
        .ok_or_else(|| invalid("Server saves unavailable"))?;
    checked_snapshot(bytes, level, &base.map)?;
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(tmp, path)
}

/// Load and validate a map by slug from `FC_PACKAGES` (hot-reloading any newly
/// staged PVC revision) or bundled `assets/maps/<slug>.map.json`, updating the
/// dynamic registry atomically (#129).
pub fn load_slug(
    slug: &str,
    read_scene: impl FnOnce(&Path, &str) -> io::Result<Vec<u8>>,
) -> io::Result<LoadedMap> {
    let slug = slug.trim().to_ascii_lowercase();
    if !valid_slug(&slug) {
        return Err(invalid(format!("invalid map name '{slug}'")));
    }
    let level = level_for_slug(&slug);

    // 1. A staged PVC package under FC_PACKAGES wins over a bundled map of the
    //    same name. A package that fails validation is reported and never
    //    replaced by the bundled map, so `/map` keeps the current map (#181).
    if let Some(root) = packages_root() {
        match read_package(&root.join(&slug).join("current"), &slug, level, read_scene) {
            Ok((package, scene)) => {
                let package = restore_edits(package, level)?;
                let rev: [u8; 32] = Sha256::digest(&package.bytes).into();
                let bytes = package.bytes.clone();
                registry().write().unwrap().slots[slot_index(level)] = Some(Arc::new(package));
                println!(
                    "Loaded uploaded {slug} package revision {}",
                    short_hex(&rev)
                );
                return Ok((level, rev, bytes, scene));
            }
            Err(PackageError::Missing) => {}
            Err(PackageError::Rejected(reason)) => {
                eprintln!("Rejected uploaded map '{slug}': {reason}");
                return Err(invalid(format!("uploaded map '{slug}' rejected: {reason}")));
            }
        }
    }

    let cached = restore_edits(read_bundled(&slug, level)?, level)?;
    let rev = Sha256::digest(&cached.bytes).into();
    let mut guard = registry().write().unwrap();
    if let Some(existing) = &guard.slots[slot_index(level)]
        && existing.slug == slug
        && existing.save_path == cached.save_path
        && existing.bytes == cached.bytes
    {
        return Ok((level, rev, existing.bytes.clone(), None));
    }
    let bytes = cached.bytes.clone();
    guard.slots[slot_index(level)] = Some(Arc::new(cached));
    Ok((level, rev, bytes, None))
}

/// Select a local layout before either solo play or a practice server starts.
/// Server uploads belong to the dedicated server, even if its environment
/// variables are set when a player launches the game.
pub fn select_bundled(slug: &str) -> io::Result<Level> {
    if !valid_slug(slug) {
        return Err(invalid(format!("invalid map name '{slug}'")));
    }
    let level = level_for_slug(slug);
    let cached = read_bundled(slug, level)?;
    if cached.map.id != slug {
        return Err(invalid(format!(
            "map '{slug}' contains layout '{}'",
            cached.map.id
        )));
    }
    registry().write().unwrap().slots[slot_index(level)] = Some(Arc::new(cached));
    Ok(level)
}

fn read_bundled(slug: &str, level: Level) -> io::Result<Cached> {
    let path = bundled(format!("assets/maps/{slug}.map.json"));
    let bytes = std::fs::read(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("cannot read {}: {e}", path.display())))?;
    let map: MapFile = serde_json::from_slice(&bytes)
        .map_err(|e| invalid(format!("cannot parse {}: {e}", path.display())))?;
    map.validate(level)?;
    Ok(Cached {
        save_path: None,
        bytes: bytes.into(),
        map,
        slug: slug.to_owned(),
        uploaded: false,
    })
}

/// SHA256 of the cached map bytes — i.e. the exact bytes that the parsed
/// `MapFile` was built from.
pub fn revision(level: Level) -> io::Result<[u8; 32]> {
    let bytes = bytes(level)?;
    let mut hasher = Sha256::new();
    hasher.update(&*bytes);
    Ok(hasher.finalize().into())
}

/// Clone the `Arc<[u8]>` of the cached original map bytes. The server sends
/// this exact slice so a client hashing the payload gets the same `revision()`.
pub fn bytes(level: Level) -> io::Result<Arc<[u8]>> {
    cached(level).map(|c| c.bytes.clone())
}

/// Build a `Range` from the cached parsed data.
pub fn load(level: Level) -> io::Result<Range> {
    cached(level)?.map.to_range(level)
}

/// Read a validated spawn from the cached map. Returns `(x, z, yaw)`
/// matching the shape `Level::spawn` consumes.
pub fn spawn(level: Level, slot: usize) -> io::Result<(f32, f32, f32)> {
    let entry = cached(level)?;
    // Servers seat more players than maps have spawns, so seats share them.
    let spawns = &entry.map.spawns;
    let s = spawns
        .get(slot % spawns.len().max(1))
        .ok_or_else(|| invalid(format!("'{}' has no spawns", entry.map.id)))?;
    Ok((s.pos[0], s.pos[1], s.yaw))
}

// --- test-only builders from the Rust baseline ---
//
// The on-disk JSON is the runtime source of truth. The Rust builders in
#[cfg(any(test, feature = "test-support"))]
pub fn fixture(level: Level) -> MapFile {
    let source = match level {
        Level::Range => include_bytes!("../assets/maps/range.map.json").as_slice(),
        Level::Embassy => include_bytes!("../assets/maps/embassy.map.json").as_slice(),
        Level::Castle => include_bytes!("../assets/maps/castle.map.json").as_slice(),
    };
    serde_json::from_slice(source).expect("bundled map fixture")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The townhouses look lived in (#500): glazed windows instead of roller
    /// shutters, front doors in many colours, and a kerbed garden strip that
    /// leaves each doorway clear.
    #[test]
    fn embassy_townhouses_are_glazed_varied_and_have_front_gardens() {
        let map = fixture(Level::Embassy);
        let outer = |s: &SolidData| s.pos[0].abs() > 49.5;
        assert!(
            !map.solids.iter().any(|s| s.name == "shutter" && outer(s)),
            "no shuttered windows on the townhouses"
        );
        let doors: Vec<_> = map
            .solids
            .iter()
            .filter(|s| {
                outer(s) && s.name == "wood" && s.pos[1] - s.size[1] / 2. < 0.01 && s.size[1] > 2.
            })
            .collect();
        assert!(doors.len() >= 39, "{} doors", doors.len());
        let colours: std::collections::HashSet<_> = doors.iter().map(|d| d.color).collect();
        assert!(colours.len() >= 6, "{} door colours", colours.len());
        let glass = map
            .decorations
            .iter()
            .filter(|d| d.material.color == 0x2a3843 && d.pos[0].abs() > 49.5)
            .count();
        assert!(glass >= 117 + 2 * 39, "{glass} panes");
        let kerbs: Vec<_> = map
            .solids
            .iter()
            .filter(|s| s.name == "stone" && outer(s) && s.size[1] < 0.3 && s.size[0] > 0.4)
            .collect();
        assert!(kerbs.len() >= 39, "{} garden strips", kerbs.len());
        let planted = map
            .models
            .iter()
            .filter(|m| m.pos[0].abs() > 49.5 && m.pos[1] > 0.1)
            .count();
        assert!(planted >= 150, "{planted} garden plants");
        // From the road, a walker reaches every front door: no kerb or hedge
        // stands in a doorway.
        let range = map.to_range(Level::Embassy).unwrap();
        for d in &doors {
            let inward = -d.pos[0].signum();
            let origin = Vec3::new(d.pos[0] + inward * 3., 0.5, d.pos[2]);
            let hit = range.ray(origin, Vec3::X * -inward, 4.).unwrap();
            let face = d.pos[0] + inward * d.size[0] / 2.;
            assert!(
                (hit.point.x - face).abs() < 0.02,
                "door at {:?} blocked at {}",
                d.pos,
                hit.point
            );
        }
    }

    /// Embassy's bare outer walls carry townhouse fronts (#462): brick and
    /// limestone-coloured fronts with a street door and windows on every floor, all
    /// within 15 cm of the wall so cover and movement barely change.
    /// The compound's grounds (#814): every lawn wears the playground's
    /// green, the two bare planters beside the embassy are lawn again, and
    /// the front wall runs right up to the gate piers, leaving the gate as
    /// the only way in from the street.
    #[test]
    fn embassy_lawns_match_and_the_front_wall_meets_the_gate() {
        let map = fixture(Level::Embassy);
        let lawns: Vec<_> = map.solids.iter().filter(|s| s.name == "lawn").collect();
        assert!(lawns.len() >= 6);
        assert!(
            lawns.iter().all(|s| s.color == lawns[0].color),
            "lawns differ in colour"
        );
        for x in [-15., 15.] {
            assert!(
                !map.solids.iter().any(|s| s.name == "stone"
                    && s.size[1] > 0.3
                    && (s.pos[0] - x).abs() < 2.
                    && (s.pos[2] + 36.).abs() < 1.5),
                "a planter still stands on the lawn at x {x}"
            );
        }
        // Behind the front wall, lawn flanks a cobbled forecourt that runs on
        // between the portico's columns and counts as stone, not earth.
        let world = map.to_range(Level::Embassy).expect("embassy validates");
        for (x, z, name) in [
            (-12., -11.5, "lawn"),
            (12., -11.5, "lawn"),
            (-8.5, -14.2, "lawn"),
            (8.5, -14.2, "lawn"),
            (-7.9, -12.5, "cobble"),
            (7.9, -12.5, "cobble"),
            (0., -11.5, "cobble"),
            (-4., -16., "cobble"),
        ] {
            let hit = world.ray(Vec3::new(x, 0.5, z), Vec3::NEG_Y, 1.).unwrap();
            assert_eq!(hit.name, name, "at ({x}, {z})");
        }
        // The front wall's inner ends against the gate's stone piers.
        let pier = map
            .solids
            .iter()
            .filter(|s| s.name == "stone" && (s.pos[2] + 10.).abs() < 0.01 && s.pos[0] > 0.)
            .map(|s| s.pos[0] + s.size[0] / 2.)
            .filter(|&edge| edge < 3.)
            .fold(0f32, f32::max);
        assert!(pier > 2.5, "gate pier edge {pier}");
        for sign in [-1f32, 1.] {
            let wall = map
                .solids
                .iter()
                .find(|s| {
                    s.name == "stone"
                        && (s.pos[2] + 10.).abs() < 0.01
                        && s.size[0] > 10.
                        && s.pos[0] * sign > 0.
                })
                .expect("front wall");
            let inner = wall.pos[0].abs() - wall.size[0] / 2.;
            assert!(
                inner <= pier + 0.01,
                "a {:.2} m gap beside the gate",
                inner - pier
            );
        }
    }

    #[test]
    fn embassy_outer_walls_have_townhouse_fronts() {
        let map = fixture(Level::Embassy);
        // Faces of the east and west perimeter walls and of the brick blocks
        // in front of them, with the direction that faces into the map.
        let faces = [(-51.5, 1.), (51.5, -1.), (-50., 1.), (50., -1.)];
        let near = |s: &SolidData, face: f32, out: f32| {
            let back = s.pos[0] - out * s.size[0] / 2.;
            (back - face).abs() < 0.01
        };
        // A window is a painted frame (#500), glazed in front with dark glass.
        let is_window = |s: &&SolidData| {
            s.name == "wood"
                && (s.size[1] - 1.5).abs() < 1e-3
                && map.decorations.iter().any(|d| {
                    d.material.color == 0x2a3843
                        && (d.pos[1] - s.pos[1]).abs() < 1e-3
                        && (d.pos[2] - s.pos[2]).abs() < 1e-3
                })
        };
        let mut covered = [0.; 4];
        let mut fronts = 0;
        for (i, &(face, out)) in faces.iter().enumerate() {
            for front in map.solids.iter().filter(|s| {
                near(s, face, out)
                    && s.size[1] >= 5.
                    && ["facade", "brick", "concrete", "stucco"].contains(&s.name.as_str())
            }) {
                fronts += 1;
                covered[i] += front.size[2];
                let span = |s: &SolidData| (s.pos[2] - front.pos[2]).abs() < front.size[2] / 2.;
                let pieces: Vec<_> = map
                    .solids
                    .iter()
                    .filter(|s| near(s, face, out) && span(s))
                    .collect();
                assert!(
                    pieces.iter().all(|s| s.size[0] <= 0.15 + 1e-4),
                    "a piece of the front at z={} sticks out",
                    front.pos[2]
                );
                let door = pieces.iter().any(|s| {
                    s.name == "wood" && s.pos[1] - s.size[1] / 2. < 0.01 && s.size[1] > 2.
                });
                assert!(door, "front at x={face} z={} has no door", front.pos[2]);
                let top = front.pos[1] + front.size[1] / 2.;
                let panes = |lo: f32, hi: f32| {
                    pieces
                        .iter()
                        .filter(|s| is_window(s) && (lo..hi).contains(&s.pos[1]))
                        .count()
                };
                assert!(
                    panes(3., top) >= 1,
                    "front at z={} has no upper windows",
                    front.pos[2]
                );
            }
        }
        assert!(fronts >= 30, "{fronts} townhouse fronts");
        for (i, c) in covered.iter().enumerate() {
            assert!(*c >= 40., "wall face {:?} has {c:.1} m of fronts", faces[i]);
        }
        // Every front is a solid that stops shots at the wall line.
        let range = map.to_range(Level::Embassy).unwrap();
        let hit = range
            .ray(Vec3::new(-45., 1.5, -44.), Vec3::NEG_X, 10.)
            .expect("the west wall stops shots");
        assert!(
            hit.point.x > -51.5 && hit.point.x < -51.3,
            "{:?}",
            hit.point
        );
    }

    #[test]
    fn embassy_phone_box_has_an_open_front_and_three_closed_sides() {
        use crate::sim::Player;
        let map = fixture(Level::Embassy).to_range(Level::Embassy).unwrap();
        let mut p = Player {
            feet: Vec3::new(-32., 0.02, -5.7),
            ..Default::default()
        };
        for _ in 0..64 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!((-7.45..-7.).contains(&p.feet.z), "{:?}", p.feet);
        for x in [-32.58, -31.42] {
            assert!(map.overlaps(Vec3::new(x, 0.02, -7.), p.height));
        }
        for _ in 0..64 {
            p.walk(&map, Vec2::Y, false, 1. / 64.);
        }
        assert!(p.feet.z > -6.25);
    }

    /// Embassy's four grey street cabinets are round slatted trash cans in
    /// British racing green (#514), and stop shots only where they stand.
    #[test]
    fn embassy_apartments_split_into_a_bakery_and_a_law_practice() {
        let map = fixture(Level::Embassy);
        // Each business names itself in its own half of the street face.
        let facing_street = |text: &str| {
            let sign = map.signs.iter().find(|s| s.text == text).unwrap();
            assert!(
                (sign.yaw - std::f32::consts::PI).abs() < 1e-3,
                "{text} faces the street"
            );
            assert!((11.6..11.8).contains(&sign.pos[2]), "{text} on the facade");
            assert!(
                sign.paper.is_some() && sign.ink.is_some(),
                "{text} has its own colours"
            );
            sign.pos[0]
        };
        assert!((-6.0..1.).contains(&facing_street("ATTORNEYS")));
        // Their signboards are modelled, with Ghillie & Grill's and Folio's.
        let boards: Vec<_> = map
            .models
            .iter()
            .filter(|m| m.name == Model::ShopSigns)
            .collect();
        assert_eq!(boards.len(), 1);
        assert_eq!(boards[0].pos, [0., 0., 11.78]);
        for text in ["LOAF AT FIRST SIGHT", "SUE YOO & ASSOCIATES"] {
            assert!(!map.signs.iter().any(|s| s.text == text), "{text} twice");
        }

        let range = map.to_range(Level::Embassy).unwrap();
        // A wall now divides the hall: a shot across it from the law office
        // stops at x 1 in brick.
        let hit = range
            .ray(Vec3::new(-3., 1.2, 20.), Vec3::X, 9.)
            .expect("the dividing wall");
        assert_eq!(hit.name, "brick");
        assert!((hit.point.x - 0.9).abs() < 0.05, "{}", hit.point);
        // Each business keeps its own way in from the street.
        for x in [-0.4, 2.4] {
            let hit = range.ray(Vec3::new(x, 1.2, 10.5), Vec3::Z, 4.);
            assert!(
                hit.is_none(),
                "door at x {x} is open: {:?}",
                hit.map(|h| h.name)
            );
        }
        // Keep the full sidewalk approaches clear of the street lamp
        // and utility cabinet, including the edges nearest the divider.
        for x in [-0.4, 0., 2., 2.4] {
            for z in [10., 10.5, 11., 11.3, 11.5] {
                assert!(
                    range.fits(Vec3::new(x, 0.108, z), crate::sim::STAND_HEIGHT),
                    "blocked shop approach at {x},{z}"
                );
            }
        }
        // The bakery's bay window stops walkers before its glass.
        let hit = range
            .ray(Vec3::new(6.3, 1.2, 10.5), Vec3::Z, 2.)
            .expect("the bay");
        assert!(hit.point.z < 11.45, "{}", hit.point);
    }

    /// The bakery's bay window looks into a furnished shop, the blue block
    /// beside it is a collection mailbox, and the loaves are scored (#652).
    #[test]
    fn embassy_bakery_window_shows_the_shop_and_a_mailbox_stands_outside() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        // From inside the shop, a look out through the window reaches the
        // bay; no brick wall stands behind the glass any more.
        for (x, y) in [(4.9, 1.2), (6.3, 1.55), (7.7, 1.9)] {
            let hit = range
                .ray(Vec3::new(x, y, 13.5), Vec3::NEG_Z, 2.5)
                .expect("the bay");
            assert_ne!(hit.name, "brick", "wall behind the glass at {x},{y}");
            assert!(hit.point.z < 11.9, "{}", hit.point);
        }
        // Nothing opaque is drawn across the opening.
        let blocks = |d: &&Decoration| {
            let [x, y, z] = d.pos;
            let [w, h, _] = d.size;
            (11.7..12.3).contains(&z)
                && (x - 6.3).abs() < w / 2.
                && (y - 1.55).abs() < h / 2.
                && d.material.opacity.is_none()
        };
        assert_eq!(map.decorations.iter().filter(blocks).count(), 0);
        // The shop behind has a counter and bread shelves that stop walkers.
        let hit = range.ray(Vec3::new(6.3, 0.5, 13.), Vec3::Z, 3.).unwrap();
        assert_eq!(hit.name, "counter");
        let hit = range.ray(Vec3::new(6.3, 1.5, 16.), Vec3::Z, 3.).unwrap();
        assert_eq!(hit.name, "wood");

        // The mailbox: blue, with a domed top, and collision that fits it.
        let mailbox: Vec<_> = map
            .decorations
            .iter()
            .filter(|d| (d.pos[0] - 8.65).abs() < 0.3 && (d.pos[2] - 11.3).abs() < 0.3)
            .collect();
        assert!(
            mailbox
                .iter()
                .any(|d| d.shape == Shape::Cylinder && d.material.color == 0x1F4C8F)
        );
        let hit = range
            .ray(Vec3::new(8.65, 1.0, 10.), Vec3::Z, 2.)
            .expect("the mailbox");
        assert_eq!(hit.name, "metal");
        assert!((hit.point.z - 11.07).abs() < 0.02, "{}", hit.point);
        assert!(
            range
                .ray(Vec3::new(8.65, 1.2, 10.), Vec3::Z, 2.)
                .is_none_or(|h| h.name != "metal"),
            "nothing to hit above the dome"
        );

        // Both halves of the display can be shot through independently.
        // The middle post and both shelves still stop shots.
        assert!(map.models.iter().any(|m| m.name == Model::BreadDisplay));
        let mut range = range;
        for x in [5.47, 7.13] {
            let from = Vec3::new(x, 1.55, 10.);
            let hit = range.ray(from, Vec3::Z, 3.).unwrap();
            assert_eq!(hit.name, super::super::glass::NAME);
            let pane = range
                .panes()
                .iter()
                .position(|p| (p.pose.translation - hit.point).length() < 0.02)
                .unwrap();
            assert!(range.strike_pane(pane, Vec3::Z));
            assert!(range.ray(from, Vec3::Z, 3.).is_none());
            for y in [1.36, 1.72] {
                let ray = range.ray(Vec3::new(x, y, 10.), Vec3::Z, 3.).unwrap();
                assert_eq!(ray.name, "wood");
            }
        }
        let frame = range.ray(Vec3::new(6.3, 1.55, 10.), Vec3::Z, 3.).unwrap();
        assert_eq!(frame.name, "wood");
    }

    /// The tree by the office used to have separate collision. The new
    /// planter stays against the facade, leaving the low street sightline.
    #[test]
    fn embassy_shops_leave_the_pavement_clear_and_have_cover_inside() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        assert!(range.ray(Vec3::new(-2., 1.55, 9.5), Vec3::Z, 2.2).is_none());
        assert!(range.ray(Vec3::new(-2., 0.4, 9.5), Vec3::Z, 2.2).is_some());
        // Visitors can approach from the door and move past the desk.
        for z in [11.3, 13., 15., 16.75, 19.65, 22.] {
            assert!(range.fits(Vec3::new(-0.4, 0.108, z), crate::sim::STAND_HEIGHT));
        }
        let desk = range.ray(Vec3::new(-3.35, 0.69, 14.), Vec3::Z, 4.).unwrap();
        assert!((desk.point.z - 16.225).abs() < 0.02);
        let cases = map.models.iter().filter(|m| m.name == Model::Bookcase);
        assert!(cases.clone().filter(|c| c.pos[0] < 1.).count() >= 3);
        assert!(cases.filter(|c| c.pos[0] > 12.).count() >= 15);
        // Sales tables take cover low down. At eye height the fronts
        // are clear, with only the sign above the central display.
        for (x, front) in [(17.16, 19.14), (21.5, 17.48), (25.84, 19.14)] {
            let from = Vec3::new(x, 0.65, front - 1.);
            let hit = range.ray(from, Vec3::Z, 1.8).unwrap();
            assert_eq!(hit.name, "wood");
            assert!((hit.point.z - front).abs() < 0.02);
            assert!(range.ray(from + Vec3::Y * 0.9, Vec3::Z, 1.2).is_none());
        }
        let sign = range.ray(Vec3::new(21.5, 1.59, 17.), Vec3::Z, 3.).unwrap();
        assert!((sign.point.z - 19.45).abs() < 0.02);
        for x in [14.02, 19.33, 23.67, 28.28] {
            assert!(range.ray(Vec3::new(x, 1., 17.), Vec3::Z, 9.).is_none());
            for z in [18., 20., 22., 24., 26.] {
                assert!(range.fits(Vec3::new(x, 0.02, z), crate::sim::STAND_HEIGHT));
            }
        }
        for x in [19.42, 20., 21.5, 23.5] {
            assert!(range.fits(Vec3::new(x, 0.108, 11.3), crate::sim::STAND_HEIGHT));
        }
    }

    /// The empty store between Luigi's Pizza and Joe's Garage is the
    /// Ghillie & Grill camping store (#648): named on its fascia, glazed
    /// shop windows, tents and gear inside, and a clear aisle from the door.
    #[test]
    fn embassy_empty_store_is_the_ghillie_and_grill_camping_store() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        // Its signboard and fascia are part of the modelled shop signs.
        assert!(map.models.iter().any(|m| m.name == Model::ShopSigns));
        // The blank ground-floor windows are real panes now: a shot from
        // the street meets glass in the opening, not brick.
        for x in [-30.6, -23.4] {
            assert!(
                map.windows
                    .iter()
                    .any(|w| (w.pos[0] - x).abs() < 0.01 && (w.pos[2] - 11.82).abs() < 0.03),
                "a pane at {x}"
            );
            let hit = range.ray(Vec3::new(x, 1.6, 9.), Vec3::Z, 4.).unwrap();
            assert!((hit.point.z - 11.81).abs() < 0.03, "{}", hit.point);
        }
        // Two tents stand on the shop floor, either side of the aisle.
        for (from, dir) in [(-28.5, -Vec3::X), (-26., Vec3::X)] {
            let hit = range
                .ray(Vec3::new(from, 0.4, 18.), dir, 3.)
                .expect("a tent");
            let x = hit.point.x;
            assert!((-31.8..-22.2).contains(&x), "{}", hit.point);
        }
        // From the door the aisle runs clear to the back wall.
        let hit = range.ray(Vec3::new(-28., 1., 10.), Vec3::Z, 20.).unwrap();
        assert!((hit.point.z - 27.8).abs() < 0.03, "{}", hit.point);
        // The shop is lit.
        assert!(
            map.lights.iter().any(|l| {
                (-31.8..-22.2).contains(&l.pos[0]) && (12.2..27.8).contains(&l.pos[2])
            })
        );
    }

    #[test]
    fn embassy_main_street_has_roadworks_round_an_open_manhole_not_a_box() {
        let map = fixture(Level::Embassy);
        let (cx, cz) = (-21., 6.4);
        let works = |p: [f32; 3]| (p[0] - cx).abs() < 1.6 && (p[2] - cz).abs() < 2.4;
        let inside =
            |s: &SolidData, p: [f32; 3]| (0..3).all(|i| (p[i] - s.pos[i]).abs() < s.size[i] / 2.);
        // The manhole is open: no road, ground or box over the shaft (#836),
        // and a floor at its foot so nobody drops out of the world.
        for y in [0.001, -0.3, -0.8, -2., -4., -4.8] {
            assert!(
                !map.solids.iter().any(|s| inside(s, [cx, y, cz])),
                "something fills the shaft at y = {y}"
            );
        }
        assert!(map.solids.iter().any(|s| inside(s, [cx, -4.95, cz])));
        // It is round, like its cover: the road fills the corners of the
        // square, and nothing reaches inside the iron frame.
        for step in 0..32 {
            let (dz, dx) = (step as f32 * std::f32::consts::TAU / 32.).sin_cos();
            let road = |r: f32| {
                let p = [cx + dx * r, 0.001, cz + dz * r];
                map.solids.iter().any(|s| inside(s, p))
            };
            assert!(!road(0.4), "the road covers the hole at step {step}");
            assert!(road(0.48), "a gap beside the frame at step {step}");
        }
        // The road and the ground round it are whole.
        for (dx, dz) in [(0.6, 0.), (-0.6, 0.), (0., 0.6), (0., -0.6)] {
            let p = [cx + dx, -0.001, cz + dz];
            assert!(
                map.solids
                    .iter()
                    .any(|s| s.name == "ground" && inside(s, p)),
                "{p:?}"
            );
            let p = [cx + dx, 0.002, cz + dz];
            assert!(
                map.solids
                    .iter()
                    .any(|s| s.name == "asphalt" && inside(s, p)),
                "{p:?}"
            );
        }
        // A ladder that can be climbed runs from the foot to the road.
        let ladder = map
            .ladders
            .iter()
            .find(|l| (l.pos[0] - cx).abs() < 0.3 && (l.pos[2] - cz).abs() < 0.3)
            .expect("a ladder in the manhole");
        assert!((ladder.pos[1] + 4.9).abs() < 1e-3);
        assert!((ladder.pos[1] + ladder.height).abs() < 1e-3);
        // No cones or warning triangles on the street any more.
        assert!(!map.decorations.iter().any(|d| d.material.color == 0xe8561a));
        assert!(
            !map.decorations
                .iter()
                .any(|d| d.material.color == 0xc4231d && (-27.0..-15.0).contains(&d.pos[0]))
        );
        // Barrier boards fence all four sides, three to a panel; the gaps
        // between them are open to rounds.
        let boards: Vec<_> = map
            .solids
            .iter()
            .filter(|s| s.name == "board" && works(s.pos))
            .collect();
        assert_eq!(boards.len(), 12);
        assert!(
            boards
                .iter()
                .all(|b| b.size[1] <= 0.15 && b.size[0].min(b.size[2]) <= 0.03)
        );
        // The generator by the kerb still gives some hard cover.
        let generator: Vec<_> = map
            .solids
            .iter()
            .filter(|s| s.name == "metal" && works(s.pos))
            .collect();
        assert!(!generator.is_empty());
        assert!(generator.iter().all(|s| (s.pos[2] - 8.35).abs() < 0.5));
        // Every collision box lies within what you can see, so nothing
        // invisible stops a round.
        let bounds: Vec<_> = map
            .decorations
            .iter()
            .filter(|d| works(d.pos))
            .map(|d| {
                let q = Quat::from_array(d.rot);
                let h = Vec3::from_array(d.size) / 2.;
                let half = [Vec3::X, Vec3::Y, Vec3::Z]
                    .iter()
                    .map(|&axis| (q * axis * h.dot(axis)).abs())
                    .fold(Vec3::ZERO, |a, b| a + b);
                (Vec3::from_array(d.pos), half + 0.002)
            })
            .collect();
        for s in map
            .solids
            .iter()
            .filter(|s| s.collision_only && works(s.pos))
        {
            let (c, h) = (Vec3::from_array(s.pos), Vec3::from_array(s.size) / 2.);
            for i in 0..27 {
                let f = Vec3::new((i % 3) as f32, (i / 3 % 3) as f32, (i / 9) as f32) - 1.;
                let p = c + f * (h - 0.005);
                assert!(
                    bounds
                        .iter()
                        .any(|(bc, bh)| ((p - *bc).abs() - *bh).max_element() <= 0.),
                    "{} at {:?} is invisible at {p}",
                    s.name,
                    s.pos
                );
            }
        }
        // None of it stands on a spawn: a player must not appear inside it.
        for spawn in &map.spawns {
            let [x, z] = spawn.pos;
            for s in map
                .solids
                .iter()
                .filter(|s| s.collision_only && works(s.pos))
            {
                let clear = (s.pos[0] - x).abs() > s.size[0] / 2. + 0.6
                    || (s.pos[2] - z).abs() > s.size[2] / 2. + 0.6;
                assert!(clear, "{s:?} stands on the spawn at {x}, {z}");
            }
        }
    }

    #[test]
    fn embassy_main_street_shops_each_have_their_own_frontage() {
        let map = fixture(Level::Embassy);
        // Upstairs, between the windows, each shop's face is clad in its
        // own finish over the shared brick terrace.
        let finish = |x: f32| {
            let d = map
                .decorations
                .iter()
                .filter(|d| {
                    (d.pos[2] - 11.788).abs() < 0.005
                        && (d.pos[0] - x).abs() < d.size[0] / 2.
                        && (4.9..5.25).contains(&(d.pos[1] + d.size[1] / 2.))
                })
                .max_by(|a, b| a.size[0].total_cmp(&b.size[0]))
                .unwrap_or_else(|| panic!("no frontage at x = {x}"));
            (d.material.color, d.material.texture.clone())
        };
        let shops = [
            ("Ghillie & Grill", -26.0),
            ("Luigi's Pizza", -12.0),
            ("Sue Yoo", -4.5),
            ("the bakery", 4.0),
        ];
        let finishes: Vec<_> = shops.iter().map(|&(_, x)| finish(x)).collect();
        for (i, a) in finishes.iter().enumerate() {
            for (j, b) in finishes.iter().enumerate().skip(i + 1) {
                assert_ne!(a, b, "{} and {} look alike", shops[i].0, shops[j].0);
            }
        }
        // The cladding goes round the upstairs windows, never over them.
        // Luigi's sashes are see-through glass in front of a lit room.
        let panes: Vec<_> = map
            .decorations
            .iter()
            .filter(|d| {
                (d.material.color == 0x7a97a0 && (d.pos[2] - 11.82).abs() < 0.01)
                    || (d.material.color == 0x7d97a0
                        && d.material.opacity.is_some()
                        && (d.pos[1] - 4.1).abs() < 0.01)
            })
            .collect();
        assert!(panes.len() >= 7, "{} panes", panes.len());
        for pane in panes {
            let covered = map.decorations.iter().any(|d| {
                (d.pos[2] - 11.788).abs() < 0.005
                    && (d.pos[0] - pane.pos[0]).abs() < (d.size[0] + pane.size[0]) / 2. - 0.01
                    && (d.pos[1] - pane.pos[1]).abs() < (d.size[1] + pane.size[1]) / 2. - 0.01
            });
            assert!(!covered, "cladding over the window at {:?}", pane.pos);
        }
    }

    /// Wallpaper and white panelling line the main building (#814). Both lie
    /// closer to the plaster than a bullet hole is drawn, so holes still show.
    #[test]
    fn embassy_interior_is_papered_and_panelled() {
        let map = fixture(Level::Embassy);
        let lining: Vec<_> = map
            .models
            .iter()
            .filter(|m| m.name == Model::Interior)
            .collect();
        assert_eq!(lining.len(), 1);
        assert_eq!(lining[0].pos, [0.; 3], "modelled in world space");
        // The dark boards and marble skirting it replaces are gone.
        let old = map.decorations.iter().any(|d| {
            d.size[0].max(d.size[2]) > 4.
                && d.pos[1] < 0.95
                && ((d.pos[0].abs() - 12.75).abs() < 0.04 || (d.pos[2] + 31.8).abs() < 0.04)
        });
        assert!(!old, "old boarding still stands before the panels");
    }

    /// The whisky bond's north block is a still room off the passage (#837):
    /// walled and roofed, with a doorway where the red X was, room to walk
    /// in among the stills, and the equipment solid where it is drawn.
    #[test]
    fn embassy_whisky_bond_has_a_still_room_off_the_passage() {
        let map = fixture(Level::Embassy);
        let inside = |s: &SolidData, p: Vec3| {
            let local = Quat::from_array(s.rot).inverse() * (p - Vec3::from_array(s.pos));
            (0..3).all(|i| local[i].abs() < s.size[i] / 2.)
        };
        let solid_at = |p: Vec3| map.solids.iter().any(|s| inside(s, p));
        let wall_at = |p: Vec3| {
            map.solids
                .iter()
                .any(|s| s.name == "brick" && !s.collision_only && inside(s, p))
        };
        // Walls on every side, the roof, and the passage wall beside and
        // over the doorway.
        for p in [
            [-30.2, 1.5, -16.5],
            [-39.8, 1.5, -16.5],
            [-35., 1.5, -10.2],
            [-35., 7.5, -16.5],
            [-36., 1.5, -22.8],
            [-30.6, 1.5, -22.8],
            [-32.05, 3.5, -22.8],
        ] {
            assert!(wall_at(Vec3::from_array(p)), "no wall at {p:?}");
        }
        // Nothing of the old solid block is left in the room.
        for p in [[-35., 3.5, -16.5], [-31., 6.5, -11.], [-39., 6.5, -22.]] {
            assert!(!wall_at(Vec3::from_array(p)), "brick at {p:?}");
        }
        // A walk in from the passage, through the doorway and between the
        // stills, is clear at knee and head height.
        let walk = [
            [-32.05, -25.],
            [-32.05, -22.8],
            [-32.05, -21.],
            [-33.5, -18.],
            [-35., -16.],
            [-36., -14.],
        ];
        for leg in walk.windows(2) {
            for k in 0..=10 {
                let t = k as f32 / 10.;
                let x = leg[0][0] + (leg[1][0] - leg[0][0]) * t;
                let z = leg[0][1] + (leg[1][1] - leg[0][1]) * t;
                for y in [0.5, 1.7] {
                    assert!(!solid_at(Vec3::new(x, y, z)), "blocked at {x}, {y}, {z}");
                }
            }
        }
        // The stills, a spirit receiver and the cask rack are solid.
        for p in [
            [-38., 1.5, -12.95],
            [-38.4, 1.5, -20.1],
            [-31.05, 1., -16.85],
        ] {
            assert!(solid_at(Vec3::from_array(p)), "nothing solid at {p:?}");
        }
        let model = map
            .models
            .iter()
            .find(|m| m.name == Model::Distillery)
            .expect("the still room's model");
        assert_eq!(model.pos, [-35., 0., -16.5]);
        assert_eq!(model.rot, [0., 0., 0., 1.]);
    }

    #[test]
    fn embassy_warehouse_roof_gravel_is_loose_and_lumpy_not_smooth() {
        let map = fixture(Level::Embassy);
        let roof = map.solids.iter().find(|s| s.name == "gravel").unwrap();
        let top = roof.pos[1] + roof.size[1] / 2.;
        let on_roof = |p: [f32; 3]| {
            (p[0] - roof.pos[0]).abs() < roof.size[0] / 2.
                && (p[2] - roof.pos[2]).abs() < roof.size[2] / 2.
        };
        // Pebbles lie proud of the roof all over it, so the bed is not a
        // flat picture of stones at a grazing glance (#838).
        let pebbles: Vec<_> = map
            .decorations
            .iter()
            .filter(|d| d.shape == Shape::Sphere && on_roof(d.pos))
            .collect();
        assert!(pebbles.len() >= 180, "{} pebbles", pebbles.len());
        for p in &pebbles {
            let rise = p.pos[1] + p.size[1] / 2. - top;
            assert!((0.01..0.06).contains(&rise), "{p:?}");
            assert!(p.size[0] < 0.12, "a pebble, not a boulder: {p:?}");
        }
        // Most lie where players arrive, round the head of the ladder, and
        // the rest across the whole roof.
        let ladder = map.ladders.iter().find(|l| l.height > 8.).unwrap();
        let near = pebbles
            .iter()
            .filter(|p| (p.pos[0] - ladder.pos[0]).hypot(p.pos[2] - ladder.pos[2]) < 8.)
            .count();
        assert!(near * 2 > pebbles.len(), "{near} near the ladder");
        for end in [-1., 1.] {
            assert!(
                pebbles
                    .iter()
                    .any(|p| (p.pos[2] - roof.pos[2]) * end > roof.size[2] / 3.)
            );
        }
        // The texture is drawn fine enough that its stones stay round, not
        // stepped, when you stand on them.
        let png = include_bytes!("../assets/gravel.png");
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        assert!(width >= 1024, "gravel.png is {width} px");
    }

    #[test]
    fn embassy_warehouse_is_a_whisky_bond_with_casks_at_its_gate() {
        let map = fixture(Level::Embassy);
        let near =
            |p: [f32; 3], x: f32, z: f32, r: f32| (p[0] - x).abs() < r && (p[2] - z).abs() < r;
        // Casks, not crates, by the middle gate: lying on a stillage and one
        // stood on end, each banded with iron hoops.
        let casks = map
            .decorations
            .iter()
            .filter(|d| d.shape == Shape::Cylinder && near(d.pos, -24.5, -22., 1.6))
            .count();
        assert!(casks >= 50, "{casks} cask parts");
        assert!(
            !map.solids
                .iter()
                .any(|s| s.name == "wood" && !s.collision_only && near(s.pos, -24., -22., 1.))
        );
        // The bond's name on both long sides.
        for text in ["DUNMORE DISTILLERY CO", "BONDED WAREHOUSE NO 4"] {
            let sign = map.signs.iter().find(|s| s.text == text).expect(text);
            assert_eq!(sign.style, Some(SignStyle::Serif));
        }
        // A ballasted roof the ladder climbs onto.
        let roof = map
            .solids
            .iter()
            .find(|s| s.name == "gravel")
            .expect("gravel roof");
        assert!((roof.pos[1] + roof.size[1] / 2. - 8.2).abs() < 1e-3);
        assert!(map.ladders.iter().any(|l| (l.height - 8.2).abs() < 1e-3));
    }

    #[test]
    fn embassy_fire_station_and_garage_gates_are_joinered_doors() {
        let map = fixture(Level::Embassy);
        let gate = |x: f32| -> Vec<_> {
            map.doors
                .iter()
                .filter(|d| (d.hinge[0] - x).abs() < 2. && (d.hinge[2] - 12.06).abs() < 0.1)
                .map(|d| d.style)
                .collect()
        };
        assert_eq!(gate(37.), [Some(DoorStyle::Panelled); 2]);
        assert_eq!(gate(-37.), [Some(DoorStyle::Boarded); 2]);
        // The garage's side door stays a plain slab.
        assert!(map.doors.iter().any(|d| d.style.is_none()));
    }

    /// The distillery's hall (#814): empty under a saw-tooth roof of panes
    /// that break, with double doors from the passage and an open loading gate.
    #[test]
    fn embassy_distillery_hall_is_open_under_a_breakable_sawtooth_roof() {
        let file = fixture(Level::Embassy);
        assert_eq!(
            file.models
                .iter()
                .filter(|m| m.name == Model::DistilleryRoof)
                .count(),
            1
        );
        let mut map = file.to_range(Level::Embassy).unwrap();
        // Nothing stands on the floor or hangs below the girders.
        for x in [-39., -37., -35., -33., -31.] {
            let along = map.ray(Vec3::new(x, 1.2, -28.2), -Vec3::Z, 30.).unwrap();
            assert!((along.point.z + 47.6).abs() < 0.02, "{}", along.point);
            for z in [-29., -33., -37., -41., -46.] {
                let floor = map.ray(Vec3::new(x, 7., z), -Vec3::Y, 8.).unwrap();
                assert!(floor.point.y < 0.05, "{} at {x}, {z}", floor.point);
            }
        }
        // Shut doors close the passage; opened, a player walks through.
        let from = Vec3::new(-35.5, 1.2, -25.);
        let shut = map.ray(from, -Vec3::Z, 5.).unwrap();
        assert_eq!(shut.name, "door");
        let leaves: Vec<_> = file
            .doors
            .iter()
            .filter(|d| (d.hinge[2] + 27.1).abs() < 0.01)
            .collect();
        assert_eq!(leaves.len(), 2);
        for i in 0..map.doors().len() {
            if (map.doors()[i].hinge.z + 27.1).abs() < 0.01 {
                map.use_door(i);
            }
        }
        for _ in 0..120 {
            map.swing_doors(&[]);
        }
        let through = map.ray(from, -Vec3::Z, 40.).unwrap();
        assert!((through.point.z + 47.6).abs() < 0.02, "{}", through.point);
        // The loading gate over the alley stands open.
        let gate = map.ray(Vec3::new(-26., 5.7, -37.), -Vec3::X, 8.);
        assert!(gate.is_none(), "{gate:?}");
        // Every roof pane stops a shot until it breaks. The slopes hold.
        let roof: Vec<_> = map
            .panes()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.pose.translation.y > 7.9)
            .map(|(i, p)| (i, p.pose))
            .collect();
        assert_eq!(roof.len(), 25);
        for (i, pose) in roof {
            let out = pose.rotation * Vec3::Z;
            let start = pose.translation + out * 0.4;
            let hit = map.ray(start, -out, 0.8).unwrap();
            assert_eq!(hit.name, super::super::glass::NAME, "{pose:?}");
            assert!(map.strike_pane(i, -out));
            let past = map.ray(start, -out, 0.8);
            assert!(past.is_none(), "{pose:?}: {past:?}");
        }
        for z in [-29.5, -33.5, -37.5, -42., -46.] {
            let slope = map.ray(Vec3::new(-35., 14., z), -Vec3::Y, 14.).unwrap();
            assert!(slope.point.y > 7.9, "{}", slope.point);
        }
    }

    #[test]
    fn embassy_cleared_trees_and_crates_leave_nothing_behind() {
        let map = fixture(Level::Embassy);
        for (x, z, r) in [
            (-49., -4., 1.2),
            (-20., -6.5, 0.8),
            (26., -6.5, 0.8),
            (49., -4., 1.2),
            (43., 9., 0.5),
            (26.5, -30., 0.6),
            (28.5, -36., 0.5),
            (-19.2, -13., 0.1),
            (19.2, -13., 0.1),
        ] {
            let there = |p: [f32; 3]| (p[0] - x).abs() < r && (p[2] - z).abs() < r;
            let above = |p: [f32; 3]| there(p) && p[1] > 0.3;
            assert!(!map.scenery.iter().any(|s| above(s.pos)), "{x}, {z}");
            assert!(
                !map.solids
                    .iter()
                    .any(|s| above(s.pos) && s.size[0] < 4. && s.size[2] < 4.),
                "{x}, {z}"
            );
            // Only the garden wall's own rail may pass over a post's place.
            assert!(
                !map.decorations
                    .iter()
                    .any(|d| above(d.pos) && d.size[0].max(d.size[2]) < 4.),
                "{x}, {z}"
            );
        }
    }

    #[test]
    fn embassy_shop_fascias_are_signwritten_and_street_plates_are_not() {
        use super::SignStyle::*;
        let map = fixture(Level::Embassy);
        let style = |text: &str| map.signs.iter().find(|s| s.text == text).unwrap().style;
        for (text, want) in [
            ("FRESH", Script),
            ("ATTORNEYS", Serif),
            ("FIRE STATION", Serif),
        ] {
            assert_eq!(style(text), Some(want), "{text}");
        }
        // Street plates and the joke signpost keep the pixel font.
        assert!(
            map.signs
                .iter()
                .filter(|s| s.text.ends_with("STREET") || s.text.ends_with("ROAD"))
                .all(|s| s.style.is_none())
        );
        assert_eq!(style("DUCKS ON STRIKE"), None);
    }

    #[test]
    fn embassy_pizza_place_is_luigis_pizza_behind_a_privet_hedge() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        // A hedge, not the old stone planter wall, screens the terrace: privet
        // all along its 14 m, over a low planter that still stops players.
        assert!(!map.solids.iter().any(|s| s.name == "stone"
            && (-21. ..=-7.).contains(&s.pos[0])
            && (10. ..11.).contains(&s.pos[2])));
        let hedge: Vec<_> = map
            .models
            .iter()
            .filter(|m| {
                m.name == Model::Privet
                    && (-21. ..=-7.).contains(&m.pos[0])
                    && (10. ..11.).contains(&m.pos[2])
            })
            .collect();
        // The only gap is the walk-through at x = -12 (#649).
        for x in (0..=28).map(|i| -21. + i as f32 * 0.5) {
            let walkway = (x + 12.).abs() < 0.9;
            assert_eq!(
                hedge.iter().any(|m| (m.pos[0] - x).abs() < 0.35),
                !walkway,
                "the hedge at x {x}"
            );
        }
        for x in [-20.5, -14., -7.5] {
            let hit = range.ray(Vec3::new(x, 0.78, 8.), Vec3::Z, 4.).unwrap();
            assert!(
                (hit.point.z - 10.15).abs() < 0.02,
                "hedge at {x}: {}",
                hit.point
            );
            let over = range.ray(Vec3::new(x, 0.895, 8.), Vec3::Z, 2.9);
            assert!(over.is_none(), "a shot clears the hedge at {x}");
        }
        assert_eq!(
            map.models
                .iter()
                .filter(|m| m.name == Model::BistroTable)
                .count(),
            3
        );
        // Both the old stakes and the long booth are gone from the opening.
        for x in [-12.35, -12., -11.65] {
            assert!(range.ray(Vec3::new(x, 0.35, 9.9), Vec3::Z, 4.5).is_none());
        }
        // The bench used to intersect the window, with both front faces
        // at the same depth. Keep even the rear of the backrest clear.
        let terrace_piece = |size| {
            map.decorations
                .iter()
                .find(|d| {
                    (-22. ..-19.).contains(&d.pos[0])
                        && (11. ..12.).contains(&d.pos[2])
                        && d.size == size
                })
                .expect("restaurant terrace furnishing")
        };
        let pane = terrace_piece([1.5, 1.5, 0.01]);
        let back = terrace_piece([1.9, 0.09, 0.035]);
        assert!(back.pos[2] + back.size[2] / 2. < pane.pos[2] - pane.size[2] / 2.);
        // The signboard is a model in the middle of the front (#814). It
        // takes the place of the middle window, whose cladding is closed.
        let sign = map
            .models
            .iter()
            .find(|m| m.name == Model::PizzeriaSign)
            .unwrap();
        assert_eq!(sign.pos, [-14., 0., 11.78]);
        for d in &map.decorations {
            let glass = d.material.color == 0x7a97a0;
            let behind = (d.pos[0] + 14.).abs() < 3.4 && (d.pos[1] - 4.1).abs() < 0.7;
            assert!(!(glass && behind && (d.pos[2] - 11.8).abs() < 0.1));
        }
        let board = range.ray(Vec3::new(-14., 4.1, 8.), Vec3::Z, 5.).unwrap();
        assert_eq!(board.name, "wood");
        // Every terrace table has a bud vase with a red flower in it.
        for x in [-18., -14., -10.] {
            let on_table = |d: &&Decoration| {
                (d.pos[0] - x).abs() < 0.5 && (11.1..12.1).contains(&d.pos[2]) && d.pos[1] > 0.9
            };
            assert!(
                map.decorations
                    .iter()
                    .filter(on_table)
                    .any(|d| d.shape == Shape::Sphere && d.material.color == 0xb81e2a),
                "a flower on the table at {x}"
            );
        }
    }

    #[test]
    fn embassy_west_garage_is_joes_workshop_with_a_port_a_side_door_and_a_lift() {
        use super::super::{DT, doors};
        let map = fixture(Level::Embassy);
        // Its signboard is part of the modelled shop signs.
        assert!(map.models.iter().any(|m| m.name == Model::ShopSigns));
        assert!(!map.signs.iter().any(|s| s.text == "JOE'S GARAGE"));
        let joes: Vec<_> = map
            .doors
            .iter()
            .filter(|d| d.hinge[0] < -30. && d.hinge[2] > 0.)
            .collect();
        assert_eq!(joes.len(), 3, "two port leaves and a side door");
        assert!(joes.iter().all(|d| d.painted), "painted, not stained wood");
        let mut range = map.to_range(Level::Embassy).unwrap();
        let open_all = |range: &mut Range, eyes: &[(Vec3, Vec3)]| {
            for &(eye, look) in eyes {
                let door = range.door_at(eye, look).expect("a leaf in reach");
                range.use_door(door);
            }
            for _ in 0..(doors::SWING_SECS / DT) as usize + 2 {
                range.swing_doors(&[]);
            }
        };
        // The port: two leaves, shut at the start of a round.
        let port = [-37.8, -36.2].map(|x| Vec3::new(x, 1.4, 10.));
        for origin in port {
            assert_eq!(range.ray(origin, Vec3::Z, 20.).unwrap().name, doors::NAME);
        }
        // The side door, on the west wall that faces West Road.
        let side = Vec3::new(-43., 1.2, 15.);
        assert_eq!(range.ray(side, Vec3::X, 4.).unwrap().name, doors::NAME);
        let eyes: Vec<_> = port
            .iter()
            .map(|o| (o.with_z(11.), Vec3::Z))
            .chain([(side.with_x(-42.5), Vec3::X)])
            .collect();
        open_all(&mut range, &eyes);
        // Through the open port a shot crosses the workshop to the lift's
        // car, which stands up on its arms between two posts.
        let hit = range.ray(Vec3::new(-37., 2.2, 10.), Vec3::Z, 20.).unwrap();
        assert_eq!(hit.name, "metal");
        assert!((hit.point.z - 17.9).abs() < 0.05, "the car: {}", hit.point);
        for x in [-38.6, -35.4] {
            let hit = range.ray(Vec3::new(x, 1., 10.), Vec3::Z, 20.).unwrap();
            assert!(
                (hit.point.z - 19.82).abs() < 0.05,
                "a lift post: {}",
                hit.point
            );
        }
        // Low under the car the shop runs on to the back wall.
        let hit = range.ray(Vec3::new(-37.8, 0.5, 10.), Vec3::Z, 20.).unwrap();
        assert!((hit.point.z - 27.6).abs() < 0.05, "{}", hit.point);
        // The side door leads in from the road as well.
        let hit = range.ray(side, Vec3::X, 12.).unwrap();
        assert_eq!(hit.name, "brick");
        assert!(
            (hit.point.x + 32.9).abs() < 0.05,
            "across the workshop: {}",
            hit.point
        );
        // The corner tree has left the road for the sidewalk.
        let fir = map
            .scenery
            .iter()
            .find(|t| t.name == "fir" && (-46.0..-42.).contains(&t.pos[0]) && t.pos[2] < 14.)
            .unwrap();
        assert!(
            (9.67..12.5).contains(&fir.pos[2]),
            "on the sidewalk: {:?}",
            fir.pos
        );
    }

    #[test]
    fn embassy_window_frames_stand_proud_of_the_stone_reveals() {
        // A frame face lying on the wall face beside it flickers through it
        // at every angle (#602). Bounds of a box turned only about y.
        fn bounds(pos: [f32; 3], size: [f32; 3], rot: [f32; 4]) -> Option<[[f32; 2]; 3]> {
            let size = match rot {
                [0., 0., 0., _] if rot[3].abs() > 0.999 => size,
                [0., y, 0., w] if (y.abs() - w.abs()).abs() < 1e-3 => [size[2], size[1], size[0]],
                _ => return None,
            };
            Some(std::array::from_fn(|i| {
                [pos[i] - size[i] / 2., pos[i] + size[i] / 2.]
            }))
        }
        let map = fixture(Level::Embassy);
        let stone: Vec<_> = map
            .solids
            .iter()
            .filter(|s| s.name == "stone")
            .filter_map(|s| bounds(s.pos, s.size, s.rot))
            .collect();
        // Pale trim set in the wall around a glazed window.
        let around_window = |[x, y, z]: [f32; 3]| {
            map.windows.iter().any(|w| {
                let [wx, wy, wz] = w.pos;
                (y - wy).abs() < 1.2
                    && (((x - wx).abs() < 0.3 && (z - wz).abs() < 1.2)
                        || ((z - wz).abs() < 0.3 && (x - wx).abs() < 1.2))
            })
        };
        let frames: Vec<_> = map
            .decorations
            .iter()
            .filter(|d| d.material.color == 0xdccca6 && d.shape == Shape::Box)
            .filter(|d| around_window(d.pos))
            .filter_map(|d| bounds(d.pos, d.size, d.rot))
            .collect();
        assert!(frames.len() > 60, "{} frame pieces", frames.len());
        let mut tied = vec![];
        for frame in &frames {
            for wall in &stone {
                for axis in 0..3 {
                    let across = [0, 1, 2]
                        .map(|a| frame[a][1].min(wall[a][1]) - frame[a][0].max(wall[a][0]));
                    let touches = (0..3).filter(|&a| a != axis).all(|a| across[a] > 0.003);
                    for side in 0..2 {
                        if touches && (frame[axis][side] - wall[axis][side]).abs() < 0.0015 {
                            tied.push((frame[axis][side], axis, side));
                        }
                    }
                }
            }
        }
        assert!(tied.is_empty(), "frame faces lie on stone faces: {tied:?}");
    }

    #[test]
    fn embassy_firehouse_port_opens_onto_an_apparatus_bay() {
        let map = fixture(Level::Embassy);
        assert!(map.signs.iter().any(|s| s.text == "FIRE STATION"));
        let mut range = map.to_range(Level::Embassy).unwrap();
        let leaves: Vec<_> = map.doors.iter().filter(|d| d.hinge[0] > 30.).collect();
        assert_eq!(leaves.len(), 2, "a pair of leaves");
        // Painted the red of the fanlight above them, not stained wood.
        let fanlight = map
            .decorations
            .iter()
            .find(|d| d.pos[0] == 37. && (2.8..4.6).contains(&d.pos[1]) && d.pos[2] > 11.9)
            .unwrap();
        for leaf in &leaves {
            assert!(
                leaf.painted && leaf.color == fanlight.material.color,
                "{leaf:?}"
            );
        }
        // The pale capitals and keystone overlap the arch stones. Their
        // faces must stand proud of the brickwork to avoid depth flicker.
        let fronts = |color| {
            map.decorations
                .iter()
                .filter(|d| {
                    let [x, y, z] = d.pos;
                    (34.9..39.1).contains(&x)
                        && (2.7..4.7).contains(&y)
                        && (11.9..12.).contains(&z)
                        && d.material.color == color
                })
                .map(|d| d.pos[2] - d.size[2] / 2.)
                .collect::<Vec<_>>()
        };
        let trim = fronts(0xb6a284);
        let bricks = fronts(0x7a3b2e);
        assert_eq!((trim.len(), bricks.len()), (3, 8));
        assert!(trim.iter().all(|t| bricks.iter().all(|b| t + 0.01 < *b)));
        // Through the middle of the port, and through each leaf.
        let rays = [36.2, 37.8].map(|x| Vec3::new(x, 1.4, 10.));
        for origin in rays {
            let hit = range.ray(origin, Vec3::Z, 20.).unwrap();
            assert_eq!(hit.name, super::super::doors::NAME, "shut at {origin}");
        }
        // A soldier at the port can reach either leaf and opens both.
        for origin in rays {
            let eye = origin.with_z(11.);
            let door = range.door_at(eye, Vec3::Z).expect("a leaf in reach");
            range.use_door(door);
        }
        for _ in 0..(super::super::doors::SWING_SECS / super::super::DT) as usize + 2 {
            range.swing_doors(&[]);
        }
        // Open, the port lets walkers and shots into the bay as far as its
        // back wall, and the leaves fold inside, clear of the pavement.
        for origin in rays {
            let hit = range.ray(origin, Vec3::Z, 20.).unwrap();
            assert_eq!(hit.name, "brick", "open at {origin}");
            assert!((hit.point.z - 27.6).abs() < 0.05, "{}", hit.point);
        }
        for door in range.doors().iter().filter(|d| d.hinge.x > 30.) {
            let leaf = &range.0[door.solid];
            assert!(
                leaf.pose.translation.z > 12.2,
                "leaf swings in: {}",
                leaf.pose.translation
            );
        }
        // The arch's upper wall still stands above the leaves.
        let hit = range.ray(Vec3::new(37., 3.6, 10.), Vec3::Z, 4.).unwrap();
        assert!((hit.point.z - 12.).abs() < 0.05, "{}", hit.point);
    }

    #[test]
    fn embassy_street_signs_name_main_street_and_west_road_on_both_faces() {
        let map: MapFile =
            serde_json::from_str(include_str!("../assets/maps/embassy.map.json")).unwrap();
        map.validate(Level::Embassy).unwrap();
        let count = |text: &str| map.signs.iter().filter(|s| s.text == text).count();
        assert_eq!(count("MAIN STREET"), 12);
        assert_eq!(count("WEST ROAD"), 2);
        for sign in &map.signs {
            // Each face lies just off a board of its own paper colour (street-
            // name cream unless it says otherwise), facing away from it, and
            // covers no more than the board does.
            let paper = sign.paper.unwrap_or(0xe5dcc0);
            let boards = map
                .decorations
                .iter()
                .filter(|d| d.material.color == paper && d.shape == Shape::Box);
            let at = Vec3::from_array(sign.pos);
            let normal = Quat::from_rotation_y(sign.yaw) * Vec3::Z;
            let on = boards.filter(|b| {
                let rot = Quat::from_array(b.rot);
                let local = rot.inverse() * (at - Vec3::from_array(b.pos));
                let [w, h, t] = b.size;
                (rot.inverse() * normal).abs_diff_eq(Vec3::Z * local.z.signum(), 1e-3)
                    && (local.z.abs() - t / 2.).abs() < 0.005
                    && local.x.abs() + sign.size[0] / 2. <= w / 2. + 1e-3
                    && local.y.abs() + sign.size[1] / 2. <= h / 2. + 1e-3
            });
            assert_eq!(on.count(), 1, "{sign:?}");
        }
        // The pixel font has upper-case letters, digits, spaces, & and ' only.
        for text in [
            "Main Street",
            "",
            "   ",
            "ROUTE 66!",
            &"A".repeat(MAX_SIGN_TEXT + 1),
        ] {
            let mut bad: MapFile =
                serde_json::from_str(include_str!("../assets/maps/embassy.map.json")).unwrap();
            bad.signs[0].text = text.into();
            assert!(bad.validate(Level::Embassy).is_err(), "{text:?}");
        }
        // Colours are 0xRRGGBB.
        let mut bad: MapFile =
            serde_json::from_str(include_str!("../assets/maps/embassy.map.json")).unwrap();
        bad.signs[0].ink = Some(0x100_0000);
        assert!(bad.validate(Level::Embassy).is_err());
    }

    #[test]
    fn embassy_fire_engine_has_a_clear_deck_and_a_glazed_cab() {
        let map = fixture(Level::Embassy);
        assert_eq!(
            map.models
                .iter()
                .filter(|m| m.name == Model::FireEngine)
                .count(),
            1
        );
        // The old collection of boxes and overlapping wheel cylinders
        // cannot be left underneath the model.
        assert!(!map.decorations.iter().any(|d| {
            (25.4..34.0).contains(&d.pos[0]) && (6.1..8.9).contains(&d.pos[2]) && d.pos[1] > 0.1
        }));
        // The body's collision box ends at its deck, not the old box roof.
        let range = map.to_range(Level::Embassy).unwrap();
        let hit = range
            .ray(Vec3::new(30.8, 2.6, 4.1), Vec3::Z, 6.)
            .map(|h| h.name);
        assert_ne!(hit, Some("metal"), "a shot over the deck should pass");
        let hit = range
            .ray(Vec3::new(30.8, 1.6, 4.1), Vec3::Z, 6.)
            .expect("the body stops shots");
        assert_eq!(hit.name, "metal");
        // Each of the cab's eight panes breaks and leaves a clear opening.
        let mut range = range;
        let cab: Vec<_> = range
            .panes()
            .iter()
            .enumerate()
            .filter(|(_, p)| (p.pose.translation - Vec3::new(26.8, 1.73, 7.5)).length() < 1.9)
            .map(|(i, p)| (i, p.pose))
            .collect();
        assert_eq!(cab.len(), 8);
        for &(i, pose) in &cab {
            let out = pose.rotation * Vec3::Z;
            let start = pose.translation + out * 0.4;
            let hit = range.ray(start, -out, 0.5).unwrap();
            assert_eq!(hit.name, super::super::glass::NAME, "{pose:?}");
            assert!((hit.point - pose.translation).length() < 0.02);
            assert!(range.strike_pane(i, -out));
            assert!(range.ray(start, -out, 0.5).is_none(), "{pose:?}");
        }
        // A shot then crosses the cab, or hits the seat, post or dash.
        let across = range.ray(Vec3::new(26.5, 1.75, 5.1), Vec3::Z, 4.8);
        assert!(across.is_none(), "{across:?}");
        for (from, name) in [
            (Vec3::new(23.6, 1.65, 7.), "wood"),
            (Vec3::new(23.6, 1.65, 7.5), "metal"),
            (Vec3::new(23.6, 1.38, 7.), "metal"),
        ] {
            assert_eq!(range.ray(from, Vec3::X, 4.).unwrap().name, name, "{from}");
        }
        for (x, y) in [(26.6, 2.36), (28.6, 2.09), (32.6, 2.09)] {
            let roof = range.ray(Vec3::new(x, 3., 7.5), -Vec3::Y, 2.).unwrap();
            assert!((roof.point.y - y).abs() < 0.01);
        }
        // The crate that stood in its parking place is gone, and so is
        // everything where it used to park.
        for (x, z) in [(21., 6.5), (23., 3.4), (27., 3.4)] {
            assert!(range.ray(Vec3::new(x, 3., z), -Vec3::Y, 2.8).is_none());
        }
    }

    #[test]
    fn embassy_colonnade_fountain_has_moving_water_inside_its_basin() {
        let map: MapFile =
            serde_json::from_str(include_str!("../assets/maps/embassy.map.json")).unwrap();
        map.validate(Level::Embassy).unwrap();
        let [fountain] = &map.fountains[..] else {
            panic!("{} fountains", map.fountains.len());
        };
        let [x, y, z] = fountain.surface;
        assert!(fountain.round);
        assert!(map.models.iter().any(|m| m.name == Model::FountainBasin));
        let world = map.to_range(Level::Embassy).expect("embassy validates");
        // Across the entire perimeter the stone lip stands above the
        // water. Shots through the old square corners must now pass.
        let centre = Vec3::new(x, y, z);
        let radius = fountain.size[0] * 0.5;
        for i in 0..48 {
            let angle = std::f32::consts::TAU * i as f32 / 48.;
            let dir = Vec3::new(angle.sin(), 0., angle.cos());
            let rim = world
                .ray(centre + dir * (radius + 0.1) + Vec3::Y, Vec3::NEG_Y, 1.)
                .expect("stone rim above water");
            assert_eq!(rim.name, "stone");
            let floor = world
                .ray(centre + dir * (radius - 0.12), Vec3::NEG_Y, 0.12)
                .expect("basin floor below water");
            assert_eq!(floor.name, "stone");
            assert!(
                world
                    .ray(centre + dir * (radius + 0.28), Vec3::NEG_Y, 0.5)
                    .is_none()
            );
        }
        assert_eq!(fountain.jets.len(), 2);
        for jet in &fountain.jets {
            let spout = Vec3::from_array(jet.spout);
            let dir = (spout - Vec3::new(x, spout.y, z)).normalize();
            let pipe = world
                .ray(spout + dir * 0.1, -dir, 0.12)
                .expect("working metal spout");
            assert_eq!(pipe.name, "metal");
            assert!((jet.land[1] - y).abs() < 1e-3);
            assert!(Vec3::from_array(jet.land).distance(centre) < radius);
        }
        // The animation replaces the painted ripples and frozen droplets.
        assert!(!map.decorations.iter().any(|d| {
            [0x658383, 0x9dd8cc, 0xd3f6ff].contains(&d.material.color)
                && (d.pos[0] - x).abs() < 1.6
                && (d.pos[2] - z).abs() < 1.6
        }));
        let mut rising = map;
        rising.fountains[0].jets[0].land[1] = 1.2;
        assert!(rising.validate(Level::Embassy).is_err());
    }

    #[test]
    fn embassy_garage_wall_carries_a_mural_inside_a_brick_margin() {
        let map: MapFile =
            serde_json::from_str(include_str!("../assets/maps/embassy.map.json")).unwrap();
        map.validate(Level::Embassy).unwrap();
        let [mural] = map.murals[..]
            .iter()
            .filter(|m| m.theme == MuralTheme::Flag)
            .copied()
            .collect::<Vec<_>>()[..]
        else {
            panic!("{} flag murals", map.murals.len());
        };
        // The plain west wall of the garage block south-east of the embassy.
        let block = map
            .solids
            .iter()
            .find(|s| s.name == "brick" && s.pos == [23., 2.5, -61.])
            .expect("the garage block");
        let face_x = block.pos[0] - block.size[0] / 2.;
        let out = Quat::from_rotation_y(mural.yaw) * Vec3::Z;
        assert!(out.abs_diff_eq(Vec3::NEG_X, 1e-4), "{out}");
        let gap = face_x - mural.pos[0];
        assert!(gap > 0.002 && gap < 0.03, "{gap}");
        // It stands on the ground, centred on the face, with brick left
        // showing at the sides and top so it reads as paint on the wall.
        for (margin, at) in [
            (block.size[2] - mural.size[0], "sides"),
            (block.size[1] - mural.size[1], "top"),
        ] {
            assert!((0.4..=1.5).contains(&margin), "{at} margin {margin}");
        }
        assert!((mural.pos[1] - mural.size[1] / 2.).abs() < 1e-3);
        assert_eq!(mural.pos[2], block.pos[2]);
        let mut bad = map;
        bad.murals[0].size = [40., 5.];
        assert!(bad.validate(Level::Embassy).is_err());
    }

    #[test]
    fn joes_garage_side_wall_is_covered_by_a_bird_mural() {
        let map: MapFile =
            serde_json::from_str(include_str!("../assets/maps/embassy.map.json")).unwrap();
        let [mural] = map.murals[..]
            .iter()
            .filter(|m| m.theme == MuralTheme::Birds)
            .copied()
            .collect::<Vec<_>>()[..]
        else {
            panic!("expected one bird mural");
        };
        // Joe's Garage on West Road: its whole west wall, both storeys.
        let wall = |pos: [f32; 3]| {
            map.solids
                .iter()
                .find(|s| s.name == "brick" && s.pos == pos)
                .expect("a garage wall")
        };
        let lower = wall([-41.3, 2.5, 21.725]);
        let upper = wall([-37., 6.5, 20.]);
        let face_x = lower.pos[0] - lower.size[0] / 2.;
        assert_eq!(face_x, upper.pos[0] - upper.size[0] / 2.);
        let out = Quat::from_rotation_y(mural.yaw) * Vec3::Z;
        assert!(out.abs_diff_eq(Vec3::NEG_X, 1e-4), "{out}");
        let gap = face_x - mural.pos[0];
        assert!(gap > 0.002 && gap < 0.03, "{gap}");
        // From the front corner to the back one, and from the pavement to
        // the top of the upper storey.
        let (z0, z1) = (
            mural.pos[2] - mural.size[0] / 2.,
            mural.pos[2] + mural.size[0] / 2.,
        );
        let (y0, y1) = (
            mural.pos[1] - mural.size[1] / 2.,
            mural.pos[1] + mural.size[1] / 2.,
        );
        let door = map
            .doors
            .iter()
            .find(|d| (d.hinge[0] - face_x).abs() < 0.2)
            .expect("the side door");
        let front = upper.pos[2] - upper.size[2] / 2.;
        let back = lower.pos[2] + lower.size[2] / 2.;
        assert!((0. ..0.05).contains(&(z0 - front)), "{z0} {front}");
        assert!((0. ..0.05).contains(&(back - z1)), "{z1} {back}");
        let top = upper.pos[1] + upper.size[1] / 2.;
        assert!((0. ..0.05).contains(&y0), "{y0}");
        assert!((0. ..0.05).contains(&(top - y1)), "{y1} {top}");
        // The side door's opening is cut out, so the door still shows.
        let [l, b, r, t] = mural.cutout.expect("a doorway cutout");
        let rot = Quat::from_rotation_y(mural.yaw);
        let at = |x: f32, y: f32| Vec3::from_array(mural.pos) + rot * Vec3::new(x, y, 0.);
        let (a, c) = (at(l, b), at(r, t));
        let (cz0, cz1) = (a.z.min(c.z), a.z.max(c.z));
        let (hinge, width) = (door.hinge[2], door.size[0]);
        assert!((cz0 - hinge).abs() < 0.01 && (cz1 - (hinge + width)).abs() < 0.01);
        assert!((a.y - y0).abs() < 1e-3, "the cutout reaches the pavement");
        let lintel = wall([-41.3, 3.55, 15.]);
        let opening = lintel.pos[1] - lintel.size[1] / 2.;
        assert!(
            c.y >= door.size[1] && (c.y - opening).abs() < 0.01,
            "{}",
            c.y
        );
        map.validate(Level::Embassy).unwrap();
        let mut bad = map;
        let i = bad.murals.iter().position(|m| m.cutout.is_some()).unwrap();
        bad.murals[i].cutout = Some([l, b, r, mural.size[1]]);
        assert!(bad.validate(Level::Embassy).is_err());
    }

    #[test]
    fn embassy_street_cabinets_are_green_slatted_trash_cans() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        // The terrace bin at -16, 11.3 went with #649.
        for (x, z) in [(-10., -6.5), (12., -6.5), (18.55, 11.3)] {
            let here = |p: [f32; 3]| (p[0] - x).abs() < 0.4 && (p[2] - z).abs() < 0.4;
            let solids: Vec<_> = map.solids.iter().filter(|s| here(s.pos)).collect();
            assert_eq!(solids.len(), 1, "bin at {x},{z}");
            let can = solids[0];
            assert!(
                can.collision_only,
                "the bin at {x},{z} is drawn by its pieces"
            );
            assert!(can.size[0] < 0.5 && (0.8..0.9).contains(&can.size[1]));
            let pieces: Vec<_> = map
                .decorations
                .iter()
                .filter(|d| here(d.pos) && d.pos[1] < 1.)
                .collect();
            let green = |d: &&Decoration| d.material.color == 0x004225;
            // No grey cabinet parts are left: only green iron and a dark liner.
            assert!(
                pieces
                    .iter()
                    .all(|d| green(d) || d.material.color == 0x0b1610),
                "bin at {x},{z}"
            );
            // Upright slats stand round the bin, each facing out.
            let slats: Vec<_> = pieces
                .iter()
                .filter(|d| green(d) && d.shape == Shape::Box)
                .collect();
            assert!(slats.len() >= 12, "bin at {x},{z}: {} slats", slats.len());
            for slat in &slats {
                let out = Vec2::new(slat.pos[0] - x, slat.pos[2] - z);
                assert!((out.length() - 0.25).abs() < 0.01);
                let turn = Quat::from_array(slat.rot);
                let face = turn * Vec3::Z;
                assert!(Vec2::new(face.x, face.z).normalize().dot(out.normalize()) > 0.99);
            }
            // A flared rim wider than the body crowns it.
            let rim = pieces
                .iter()
                .filter(|d| green(d) && d.shape == Shape::Cylinder)
                .max_by(|a, b| a.pos[1].total_cmp(&b.pos[1]))
                .unwrap();
            assert!(rim.size[0] > 0.55 && rim.pos[1] > 0.8, "{rim:?}");
            // A shot from above stops on the bin, but 30 cm beside it, where
            // the wider cabinet stood, reaches the pavement.
            let hit = range
                .ray(Vec3::new(x, 2., z), Vec3::NEG_Y, 3.)
                .expect("the bin stops shots");
            assert_eq!(hit.name, "metal");
            assert!((hit.point.y - 0.86).abs() < 0.02, "{:?}", hit.point);
            assert!(
                range
                    .ray(Vec3::new(x + 0.3, 2., z), Vec3::NEG_Y, 3.)
                    .is_none_or(|h| h.name != "metal")
            );
        }
    }

    /// Luigi's Pizza (#649): a walking gap through the street hedge, no bin
    /// on the terrace, a terracotta floor, and red leather booths along the
    /// west and back walls.
    #[test]
    fn embassy_luigis_pizza_has_a_hedge_gap_booths_and_no_terrace_bin() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        // Walk from the pavement through the hedge onto the terrace.
        let chest = Vec3::new(-12., 0.6, 9.6);
        let blocked = range.ray(chest, Vec3::Z, 1.6);
        assert!(blocked.is_none(), "the hedge gap is blocked: {blocked:?}");
        // Either side of the gap the hedge still stands.
        for x in [-14., -10.] {
            assert!(range.ray(Vec3::new(x, 0.6, 9.6), Vec3::Z, 1.6).is_some());
        }
        let at_bin = |p: [f32; 3]| (p[0] + 16.).abs() < 0.4 && (p[2] - 11.3).abs() < 0.4;
        assert!(!map.solids.iter().any(|s| at_bin(s.pos)));
        assert!(!map.decorations.iter().any(|d| at_bin(d.pos)));
        let inside = |p: [f32; 3]| (-21.8..-6.2).contains(&p[0]) && (12.2..27.8).contains(&p[2]);
        assert!(
            map.solids.iter().any(|s| s.name == "brick"
                && s.color == 0xD07048
                && inside(s.pos)
                && s.pos[1] < 0.05)
        );
        let cushions = map
            .solids
            .iter()
            .filter(|s| s.color == 0xC0201C && inside(s.pos) && (s.pos[1] - 0.46).abs() < 0.01)
            .count();
        assert_eq!(cushions, 16, "two benches in each of eight booths");
    }

    /// Embassy's six street lamps are classical cast-iron lamps (#505): all
    /// round, from a wide plinth up a tapering shaft into a crook that
    /// carries a bell lantern with a glowing globe out over the street. The
    /// street-name boards and the slim collision posts stay as they were.
    #[test]
    fn embassy_street_lamps_are_round_classical_lamps_with_a_crook() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        let lamps = [
            (-40., -7., 1.), // West Road, aligned with the brick corner (#654).
            (-6., -7., 1.),
            (18., -7., 1.),
            (-24., 11.5, -1.),
            (-5.7, 10.1, -1.),
            (24., 11.5, -1.),
        ];
        for (x, z, out) in lamps {
            let iron: Vec<_> = map
                .decorations
                .iter()
                .filter(|d| {
                    (d.pos[0] - x).abs() < 0.05
                        && (d.pos[2] - z).abs() < 1.
                        && d.material.color == 0x1d2622
                })
                .collect();
            assert!(iron.len() >= 12, "lamp at {x},{z}: {}", iron.len());
            assert!(
                iron.iter().all(|d| d.shape != Shape::Box),
                "lamp at {x},{z} has square pieces"
            );
            // Widest at the foot, slimmer up the shaft.
            let width_at = |y: f32| {
                iron.iter()
                    .filter(|d| (d.pos[2] - z).abs() < 0.01)
                    .filter(|d| (d.pos[1] - y).abs() <= d.size[1] / 2.)
                    .map(|d| d.size[0])
                    .fold(0f32, f32::max)
            };
            assert!(width_at(0.05) > width_at(1.5) && width_at(1.5) > width_at(4.));
            assert!(width_at(4.) > 0.1, "a shaft runs up to the crook");
            // The crook is tilted round pieces rising over the top.
            let tilted = iron
                .iter()
                .filter(|d| d.rot[0].abs() > 0.05 && d.pos[1] > 4.98)
                .count();
            assert!(tilted >= 3, "lamp at {x},{z}: {tilted} crook pieces");
            let top = iron.iter().map(|d| d.pos[1]).fold(0f32, f32::max);
            assert!((5.2..5.5).contains(&top), "crook top {top}");
            // The globe hangs from the crook, out over the street.
            let globes: Vec<_> = map
                .decorations
                .iter()
                .filter(|d| {
                    (d.pos[0] - x).abs() < 0.05
                        && (d.pos[2] - z).abs() < 1.
                        && d.material.emissive.is_some()
                })
                .collect();
            assert_eq!(globes.len(), 1, "lamp at {x},{z}");
            let globe = globes[0];
            assert_eq!(globe.shape, Shape::Sphere);
            assert!(((globe.pos[2] - z) * out - 0.84).abs() < 0.01);
            assert!(globe.pos[1] < 4.8 && globe.pos[1] > 4.5);
            // A street-name blade beside the post on every lamp (#521).
            let boards = map.decorations.iter().filter(|d| {
                d.material.color == 0xe5dcc0
                    && (d.pos[0] - x - 0.51).abs() < 0.05
                    && (d.pos[2] - z).abs() < 0.05
                    && (d.pos[1] - 3.6).abs() < 0.05
            });
            assert_eq!(boards.count(), 1, "lamp at {x},{z}");
            // Shots still stop on the post, and only on the post.
            let hit = range
                .ray(Vec3::new(x, 2., z + 3. * out), Vec3::NEG_Z * out, 6.)
                .expect("the post stops shots");
            assert_eq!(hit.name, "metal");
            assert!(
                range
                    .ray(Vec3::new(x + 0.2, 2., z + 3. * out), Vec3::NEG_Z * out, 6.)
                    .is_none_or(|h| h.name != "metal")
            );
        }
    }

    /// The capped grey posts on Embassy's sidewalk are burgundy Amsterdam
    /// bollards (#465): a slim round post with a collar and a ball head, and
    /// collision as slim as what is drawn.
    #[test]
    fn embassy_sidewalk_posts_are_slim_burgundy_bollards() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        for x in [-5., -2.5, 0., 2.5, 5.] {
            let here = |p: [f32; 3]| (p[0] - x).abs() < 0.3 && (p[2] + 8.6).abs() < 0.3;
            let posts: Vec<_> = map.solids.iter().filter(|s| here(s.pos)).collect();
            assert_eq!(posts.len(), 1, "post at x={x}");
            let post = posts[0];
            assert!(post.collision_only, "post at x={x} is drawn by its pieces");
            assert!(
                post.size[0] <= 0.2 && post.size[2] <= 0.2,
                "{:?}",
                post.size
            );
            assert!((0.9..1.0).contains(&post.size[1]), "{:?}", post.size);
            let pieces: Vec<_> = map.decorations.iter().filter(|d| here(d.pos)).collect();
            assert!(pieces.iter().all(|d| d.material.color == 0x7a1e2a));
            let has = |shape: Shape| pieces.iter().any(|d| d.shape == shape);
            assert!(has(Shape::Cylinder) && has(Shape::Sphere), "post at x={x}");
            // A shot passing 15 cm beside the post used to hit the 40 cm block.
            let beside = Vec3::new(x + 0.15, 0.5, -6.);
            assert!(
                range
                    .ray(beside, Vec3::NEG_Z, 5.)
                    .is_none_or(|h| h.name != "metal")
            );
            let center = Vec3::new(x, 0.5, -6.);
            let hit = range
                .ray(center, Vec3::NEG_Z, 5.)
                .expect("bollard stops shots");
            assert_eq!(hit.name, "metal");
        }
    }

    /// The long stone strips laid flat in the West and East Lawn are gone
    /// (#623); the row of lawn trees beside them stays.
    #[test]
    fn embassy_lawns_have_no_stone_strips() {
        let map = fixture(Level::Embassy);
        let strip = |d: &&Decoration| {
            (d.pos[0].abs() - 17.2).abs() < 0.5
                && (-43. ..-31.).contains(&d.pos[2])
                && d.pos[1] < 0.1
                && d.size[2] > 2.
        };
        assert_eq!(map.decorations.iter().filter(strip).count(), 0);
        let trees = map
            .scenery
            .iter()
            .filter(|s| (s.pos[0].abs() - 18.7).abs() < 0.1 && (-52. ..-18.).contains(&s.pos[2]));
        assert_eq!(trees.count(), 16);
    }

    /// The knee-high sandstone box posts along the Main Street pavement are
    /// gone (#655); the slim burgundy bollards remain the only posts there.
    #[test]
    fn embassy_main_street_pavement_has_no_box_posts() {
        let map = fixture(Level::Embassy);
        let range = map.to_range(Level::Embassy).unwrap();
        for x in [-34., -31., -28., 14., 17., 20.] {
            // 0.3 m keeps the sign pole at x = -31.42 out of the window.
            let here = |p: [f32; 3]| (p[0] - x).abs() < 0.3 && (p[2] + 6.).abs() < 0.3;
            assert!(!map.solids.iter().any(|s| here(s.pos)), "post at x={x}");
            let hit = range.ray(Vec3::new(x, 0.35, -3.), Vec3::NEG_Z, 5.);
            assert!(hit.is_none_or(|h| h.name != "stone"), "post at x={x}");
        }
    }

    /// The grey metal block in the East Alley is a stack of cardboard parcels
    /// of the same footprint (#647): kraft boxes in three layers, with
    /// collision that steps down where the top parcel ends.
    #[test]
    fn embassy_east_alley_block_is_a_parcel_stack() {
        let map = fixture(Level::Embassy);
        let inside =
            |p: [f32; 3]| (26.1..=27.9).contains(&p[0]) && (-18.65..=-17.35).contains(&p[2]);
        let solids: Vec<_> = map.solids.iter().filter(|s| inside(s.pos)).collect();
        assert_eq!(solids.len(), 2);
        assert!(solids.iter().all(|s| s.collision_only && s.name == "wood"));
        let pieces: Vec<_> = map.decorations.iter().filter(|d| inside(d.pos)).collect();
        assert!(pieces.iter().all(|d| d.material.metallic == 0.));
        let kraft = [0xB98E5E, 0xA97F52, 0xC49A6C];
        let parcels = pieces.iter().filter(|d| kraft.contains(&d.material.color));
        assert_eq!(parcels.count(), 8);
        let range = map.to_range(Level::Embassy).unwrap();
        let wood = |x: f32, y: f32| {
            range
                .ray(Vec3::new(x, y, -21.), Vec3::Z, 4.)
                .is_some_and(|h| h.name == "wood")
        };
        assert!(wood(26.3, 0.5) && wood(27.7, 0.8) && wood(27.05, 1.0));
        assert!(
            !wood(26.3, 1.0),
            "nothing to stand on beside the top parcel"
        );
    }

    /// The lift keeps its original cover. The car model replaces the old
    /// decorations, including the two tyre cylinders spanning both wheels.
    #[test]
    fn embassy_garage_car_sits_on_the_lift_without_the_old_rollers() {
        let map = fixture(Level::Embassy);
        let mut cars = map.models.iter().filter(|m| m.name == Model::GarageCar);
        let car = cars.next().expect("car on the lift");
        assert!(cars.next().is_none());
        assert_eq!(car.pos, [-37., 2.2, 20.]);
        assert_eq!(car.scale, [1.; 3]);
        let body = map.solids.iter().find(|s| s.pos == car.pos).unwrap();
        assert!(body.collision_only);
        assert_eq!(body.size, [1.75, 1.1, 4.2]);
        assert!(!map.decorations.iter().any(|d| {
            d.shape == Shape::Cylinder
                && (d.pos[0] - car.pos[0]).abs() < 1.
                && (d.pos[2] - car.pos[2]).abs() < 2.1
                && (1.4..2.2).contains(&d.pos[1])
                && d.size[1] > 1.5
        }));
    }

    /// The step van's seat backs stop shots only where a seat is drawn
    /// (#834). From the cargo doors, a shot beside or over a headrest
    /// clears the seats; the headrest and the back still stop one.
    #[test]
    fn embassy_step_van_seats_leave_the_air_round_the_headrests_open() {
        let range = fixture(Level::Embassy).to_range(Level::Embassy).unwrap();
        let org = Vec3::new(26.75, 0., -13.6);
        let eye = Vec3::new(27.36, 1.6, -15.92);
        let shot = |x: f32, y: f32| {
            let seat = org + Vec3::new(x, y, 0.45);
            range.ray(eye, (seat - eye).normalize(), 8.)
        };
        for side in [-1., 1.] {
            for (x, y) in [(0.64, 1.55), (0.22, 1.55), (0.426, 1.65)] {
                let hit = shot(side * x, y);
                let past = hit.is_none_or(|h| h.point.z > org.z + 1.7);
                assert!(past, "{side} {x} {y}: {hit:?}");
            }
            for y in [1.2, 1.54] {
                let hit = shot(side * 0.426, y).unwrap();
                assert_eq!(hit.name, "wood", "{side} {y}");
                assert!((hit.point.z - org.z - 0.4).abs() < 0.05, "{hit:?}");
            }
        }
    }

    /// The East Alley step van (#645, #742) faces the engine. A player
    /// can peek across the cab and shoot through the breakable windscreen.
    #[test]
    fn embassy_step_van_has_an_open_cab_and_loaded_cargo_hold() {
        let map = fixture(Level::Embassy);
        let van = map
            .models
            .iter()
            .find(|m| m.name == Model::ParcelVan)
            .unwrap();
        let org = Vec3::from_array(van.pos);
        assert_eq!(org, Vec3::new(26.75, 0., -13.6));
        assert_eq!(Quat::from_array(van.rot) * Vec3::Z, Vec3::Z);
        let mut range = map.to_range(Level::Embassy).unwrap();
        for y in [0.5, 1.4, 2.2] {
            let hit = range
                .ray(org + Vec3::new(-2., y, -0.5), Vec3::X, 2.)
                .unwrap();
            assert_eq!(hit.name, "metal");
            assert!((hit.point.x - org.x + 0.995).abs() < 0.02);
        }
        for y in [1.08, 1.55, 1.72] {
            for z in [0.98, 1.1, 1.32] {
                let eye = org + Vec3::new(-2., y, z);
                assert!(range.ray(eye, Vec3::X, 4.).is_none(), "blocked at {y}, {z}");
            }
        }
        assert!(
            range
                .ray(org + Vec3::new(0., 2.5, 3.), -Vec3::Z, 6.)
                .is_none()
        );
        let low = range
            .ray(org + Vec3::new(0., 0.8, 3.), -Vec3::Z, 3.)
            .unwrap();
        assert!((low.point.z - org.z - 2.115).abs() < 0.01);
        let eye = org + Vec3::new(0., 1.7, 3.);
        let windscreen = range.ray(eye, -Vec3::Z, 3.).unwrap();
        assert_eq!(windscreen.name, super::super::glass::NAME);
        let pane = range
            .panes()
            .iter()
            .position(|p| (p.pose.translation - windscreen.point).length() < 0.04)
            .unwrap();
        assert!(range.strike_pane(pane, -Vec3::Z));
        assert!(range.ray(eye, -Vec3::Z, 6.).is_none());
        for side in [-1., 1.] {
            let box_ray = org + Vec3::new(side * 0.45, 0.77, -3.);
            let parcel = range.ray(box_ray, Vec3::Z, 1.2).unwrap();
            assert_eq!(parcel.name, "wood");
            let door = org + Vec3::new(side * 1.8, 1.5, -2.485);
            assert_eq!(range.ray(door, -side * Vec3::X, 1.).unwrap().name, "metal");
        }
        // Nothing remains in the old position.
        assert!(range.ray(Vec3::new(24., 1.65, -9.), Vec3::X, 4.).is_none());
    }

    #[test]
    fn validation_rejects_wrong_schema_and_id() {
        let mut rust = fixture(Level::Range);
        rust.schema = 99;
        assert!(rust.validate(Level::Range).is_err());
        let mut rust = fixture(Level::Range);
        rust.id = "embassy".into();
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_unknown_name() {
        let mut rust = fixture(Level::Range);
        rust.solids[0].name = "weird".into();
        assert!(rust.validate(Level::Range).is_err());
        let mut rust = fixture(Level::Range);
        rust.scenery[0].name = "weirder".into();
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn shipped_files_load_with_their_visuals() {
        for level in [Level::Range, Level::Embassy] {
            let file = fixture(level);
            let range = load(level).unwrap();
            assert_eq!(range.3, level);
            assert!(!range.5.decorations.is_empty());
            assert_eq!(range.5.decorations, file.decorations);
            assert_eq!(range.5.lights, file.lights);
            assert_eq!(range.5.models, file.models);
        }
    }

    #[test]
    fn revision_matches_bytes_that_produced_loaded_contents() {
        for level in [Level::Range, Level::Embassy] {
            let on_disk = std::fs::read(bundled(path(level))).unwrap();
            let payload = bytes(level).unwrap();
            assert!(
                &*payload == on_disk.as_slice(),
                "{level:?} payload differs from disk"
            );
            let digest: [u8; 32] = Sha256::digest(&*payload).into();
            assert_eq!(revision(level).unwrap(), digest);
            assert_eq!(level.revision().unwrap(), digest);
            let fresh: MapFile = serde_json::from_slice(&payload).unwrap();
            assert_eq!(cached(level).unwrap().map, fresh);
            assert_eq!(fresh, fixture(level));
        }
    }

    #[test]
    fn rejects_invalid_visual_data_before_building_the_world() {
        let mut map = fixture(Level::Embassy);
        map.decorations[0].size[2] = 0.;
        assert!(map.to_range(Level::Embassy).is_err());
        let mut map = fixture(Level::Embassy);
        map.lights[0].range = 100.;
        assert!(map.to_range(Level::Embassy).is_err());
        let mut map = fixture(Level::Range);
        map.models[0].rot = [0.; 4];
        assert!(map.to_range(Level::Range).is_err());

        // Malformed terrain grid must be rejected before building the world.
        let mut map = fixture(Level::Range);
        map.terrain = Some(TerrainMesh {
            origin: [-10., -10.],
            cell_size: 2.0,
            cols: 3,
            rows: 3,
            heights: vec![0.; 8], // wrong length (expected 9)
            texture: Texture::Soil,
            color: 0xffffff,
            uv_scale: 6.0,
            wear: Vec::new(),
        });
        assert!(map.to_range(Level::Range).is_err());
    }

    /// `cast_ray` skips the columns a ray does not cross. It must still find
    /// what a test of every triangle finds.
    #[test]
    fn terrain_rays_match_a_test_of_every_triangle() {
        let (cols, rows) = (23, 17);
        let terrain = TerrainMesh {
            origin: [-20., -15.],
            cell_size: 1.7,
            cols,
            rows,
            heights: (0..cols * rows)
                .map(|i| 2.5 * (i as f32 * 12.9898).sin())
                .collect(),
            texture: Texture::Soil,
            color: 0xffffff,
            uv_scale: 1.,
            wear: Vec::new(),
        };
        let mut hits = 0;
        for i in 0..4000 {
            let r = |k: f32| ((i as f32 + 1.) * k).sin();
            let origin = Vec3::new(24. * r(1.37), 3. + 3. * r(2.11), 20. * r(3.73));
            // Include rays along the grid axes.
            let dir = match i % 8 {
                0 => Vec3::new(1., -0.1, 0.),
                1 => Vec3::new(0., -0.1, -1.),
                _ => Vec3::new(r(5.19), 0.5 * r(7.77), r(9.31)),
            }
            .normalize();
            let mut best = 45.;
            let mut expected = None;
            for (r, c) in (0..rows - 1).flat_map(|r| (0..cols - 1).map(move |c| (r, c))) {
                for (a, b, d) in terrain.cell_triangles(c, r) {
                    if let Some((t, _)) = ray_triangle(origin, dir, a, b, d, best) {
                        best = t;
                        expected = Some(t);
                    }
                }
            }
            hits += expected.is_some() as usize;
            let found = terrain.cast_ray(origin, dir, 45.).map(|(t, _)| t);
            assert_eq!(found, expected, "{origin} {dir}");
        }
        assert!(hits > 500, "{hits}");
    }

    #[test]
    fn a_bank_does_not_extend_over_the_flat_ground_at_its_crest() {
        let terrain = TerrainMesh {
            origin: [0., 0.],
            cell_size: 1.,
            cols: 2,
            rows: 3,
            heights: vec![0., 0., 0., 0., -1., -1.],
            texture: Texture::Soil,
            color: 0xffffff,
            uv_scale: 1.,
            wear: Vec::new(),
        };
        // One edge of the foot reaches the downhill triangle, but the
        // capsule still rests on the horizontal face.
        let overlaps = |y, z| terrain.overlaps_capsule(Vec3::new(0.5, y, z), 1.75, 0.25);
        assert!(!overlaps(0., 0.9));
        assert!(overlaps(-0.02, 0.9));
        assert!(overlaps(-0.5, 1.5));
        assert!(!overlaps(-0.38, 1.5));
    }

    #[test]
    fn collision_only_solids_preserve_physics_and_terrain_validates() {
        let map = MapFile {
            schema: SCHEMA,
            id: "range".into(),
            spawns: vec![
                SpawnData {
                    pos: [-4., 4.],
                    yaw: 0.,
                },
                SpawnData {
                    pos: [4., 4.],
                    yaw: 0.,
                },
                SpawnData {
                    pos: [-4., -4.],
                    yaw: std::f32::consts::PI,
                },
                SpawnData {
                    pos: [4., -4.],
                    yaw: std::f32::consts::PI,
                },
            ],
            solids: vec![
                SolidData {
                    name: "ground".into(),
                    pos: [0., -0.25, 0.],
                    rot: [0., 0., 0., 1.],
                    size: [30., 0.5, 30.],
                    color: 0x5c6b4d,
                    collision_only: true,
                },
                SolidData {
                    name: "stone".into(),
                    pos: [0., 1.0, -3.],
                    rot: [0., 0., 0., 1.],
                    size: [4., 2.0, 0.5],
                    color: 0x8a7e6d,
                    collision_only: true,
                },
            ],
            scenery: vec![],
            terrain: Some(TerrainMesh {
                origin: [-15., -15.],
                cell_size: 5.0,
                cols: 7,
                rows: 7,
                heights: vec![0.; 49],
                texture: Texture::Soil,
                color: 0xffffff,
                uv_scale: 6.0,
                wear: Vec::new(),
            }),
            ..Default::default()
        };
        let range = map
            .to_range(Level::Range)
            .expect("valid original test layout");
        assert!(range.0.iter().all(|s| s.collision_only));
        assert!(range.5.terrain.is_some());
        // Collision-only wall still stops shots and blocks movement.
        let hit = range
            .ray(Vec3::new(0., 1.0, 0.), Vec3::NEG_Z, 10.)
            .expect("collision_only wall must stop rays");
        assert_eq!(hit.name, "stone");
        assert!(range.overlaps(Vec3::new(0., 0.015, -3.), 1.75));
        // Clear spawn on collision_only ground remains unobstructed.
        assert!(!range.overlaps(Vec3::new(-4., 0.015, 4.), 1.75));
    }

    /// Embassy's vehicle bodies are drawn by rounded
    /// painted pieces instead of their collision boxes (#239). The pieces
    /// must reach every face of the box, so no invisible part of a body
    /// blocks players or shots, and must not stick out of it.
    #[test]
    fn embassy_vehicle_bodies_are_rounded_and_fill_their_collision() {
        let map = fixture(Level::Embassy);
        let bodies: Vec<_> = map
            .solids
            .iter()
            // Vehicle-sized and on the ground, unlike collision-only poles and rails.
            .filter(|s| {
                s.name == "metal"
                    && s.collision_only
                    && s.pos[1] - s.size[1] / 2. < 0.5
                    && s.size[0].min(s.size[2]) > 1.5
                    && s.size[1] < 3.
                    // The bond's stills and receivers (#837) are not vehicles.
                    && !((-40. ..-30.).contains(&s.pos[0]) && (-23. ..-10.).contains(&s.pos[2]))
            })
            .collect();
        assert!(bodies.len() >= 6, "{} vehicle bodies", bodies.len());
        // Bodies and glass under a vehicle model are drawn by its mesh. The
        // client tests check those meshes' wheels and bounds.
        let meshed = |s: &SolidData| {
            map.models.iter().any(|m| {
                matches!(m.name, Model::Taxi | Model::ParcelVan)
                    && Vec2::new(m.pos[0] - s.pos[0], m.pos[2] - s.pos[2]).length() < 5.5
            })
        };
        for body in bodies {
            // The client tests check the custom truck and SUV meshes.
            if matches!(body.color, 0xb3241c | 0x644117 | 0x050608 | 0x17402c) || meshed(body) {
                continue;
            }
            let (lo, hi) = (
                Vec3::from_array(body.pos) - Vec3::from_array(body.size) / 2.,
                Vec3::from_array(body.pos) + Vec3::from_array(body.size) / 2.,
            );
            let near = 0.01;
            let paint: Vec<_> = map
                .decorations
                .iter()
                .filter(|d| d.material.color == body.color)
                .map(|d| {
                    let half = bevy::math::Mat3::from_quat(Quat::from_array(d.rot)).abs()
                        * (Vec3::from_array(d.size) / 2.);
                    let pos = Vec3::from_array(d.pos);
                    (d, pos - half, pos + half)
                })
                .filter(|(_, a, b)| a.cmpge(lo - near).all() && b.cmple(hi + near).all())
                .collect();
            let filled_lo = paint.iter().fold(Vec3::MAX, |m, (_, a, _)| m.min(*a));
            let filled_hi = paint.iter().fold(Vec3::MIN, |m, (_, _, b)| m.max(*b));
            assert!(
                filled_lo.abs_diff_eq(lo, near) && filled_hi.abs_diff_eq(hi, near),
                "body at {:?} drawn over {filled_lo}..{filled_hi}, collides over {lo}..{hi}",
                body.pos
            );
            for shape in [Shape::Cylinder, Shape::Sphere] {
                assert!(
                    paint.iter().any(|(d, _, _)| d.shape == shape),
                    "body at {:?} has no {shape:?} edges",
                    body.pos
                );
            }
        }
        // Vehicle windows still stop shots and are drawn as tinted panes of
        // the same shape.
        let windows: Vec<_> = map
            .solids
            .iter()
            .filter(|s| s.name == "glass" && s.collision_only)
            .collect();
        // Taxi, recovery truck, escort SUV and distillery truck glazing.
        assert!(windows.len() >= 14, "{} vehicle windows", windows.len());
        for w in windows {
            if matches!(w.color, 0xb3241c | 0x17507d | 0x050608 | 0x17402c) || meshed(w) {
                continue; // Part of a vehicle mesh.
            }
            assert!(
                map.decorations.iter().any(|d| d.shape == Shape::Box
                    && d.pos == w.pos
                    && d.size == w.size
                    && d.rot == w.rot),
                "window at {:?} is not drawn",
                w.pos
            );
        }
    }

    /// Embassy's street cars are meshes with real glass, panel seams and
    /// wheels, not boxes of tinted primitives: each car model stands on its
    /// collision body, and no primitive cabin glass is left behind.
    #[test]
    fn embassy_street_cars_are_meshes_on_their_collision() {
        let map = fixture(Level::Embassy);
        for car in [Model::Taxi, Model::EscortSuv, Model::DistilleryTruck] {
            let placed: Vec<_> = map.models.iter().filter(|m| m.name == car).collect();
            let [model] = placed[..] else {
                panic!("{car:?} placed {} times", placed.len());
            };
            assert!(
                map.solids.iter().any(|s| s.name == "metal"
                    && s.collision_only
                    && (s.pos[0] - model.pos[0]).abs() < 0.5
                    && (s.pos[2] - model.pos[2]).abs() < s.size[2] / 2.),
                "{car:?} has no collision body"
            );
        }
        assert!(
            !map.decorations.iter().any(|d| d.material.color == 0x1c2830),
            "primitive cabin glass left behind"
        );
    }

    /// Embassy flies a cloth US flag from its pole (#354), not the three
    /// flat stripe boxes it had, and a bad flag fails validation.
    #[test]
    fn embassy_flies_a_us_flag_from_its_pole() {
        let map = fixture(Level::Embassy);
        let pole = map
            .solids
            .iter()
            .find(|s| s.name == "metal" && s.size == [0.18, 8.0, 0.18])
            .expect("flagpole");
        let [flag] = map.flags[..] else {
            panic!("{} flags", map.flags.len());
        };
        assert_eq!(flag.design, FlagDesign::Us);
        let off = Vec2::new(flag.hoist[0] - pole.pos[0], flag.hoist[2] - pole.pos[2]);
        assert!(off.length() < 0.15, "hoist {off} away from the pole");
        let top = pole.pos[1] + pole.size[1] / 2.;
        assert!(flag.hoist[1] < top && flag.hoist[1] - flag.size[1] > 4.);
        let width = flag.size[0] / flag.size[1];
        assert!(
            (width - 1.9).abs() < 0.01,
            "a US flag is 1.9 times as wide as tall"
        );
        assert!(
            !map.decorations.iter().any(|d| d.shape == Shape::Box
                && (d.pos[2] - pole.pos[2]).abs() < 0.1
                && (d.pos[1] - flag.hoist[1]).abs() < 1.
                && d.size[0] >= 1.5),
            "a flat stripe box is still on the pole"
        );
        map.validate(Level::Embassy).expect("embassy validates");
        let mut bad = fixture(Level::Embassy);
        bad.flags[0].size = [0., 1.];
        assert!(bad.validate(Level::Embassy).is_err());
        let mut many = fixture(Level::Embassy);
        many.flags = vec![flag; MAX_FLAGS + 1];
        assert!(many.validate(Level::Embassy).is_err());
    }

    /// The wrecker stands at the kerb between Ghillie & Grill and Joe's
    /// Garage, and the armoured SUV by the main gate (#814). Both replace
    /// box-built vehicles in the middle of the road, and neither blocks the
    /// garage port, the gate or the pavement.
    #[test]
    fn embassy_wrecker_and_suv_are_parked_at_the_kerb() {
        let map = fixture(Level::Embassy);
        let world = map.to_range(Level::Embassy).unwrap();
        let hit = |from: Vec3, dir: Vec3| world.ray(from, dir, 4.).map(|h| h.name);
        // Bonnet, door and bed, then the SUV's door.
        for x in [-29.8, -31.1, -33.2] {
            assert_eq!(hit(Vec3::new(x, 1.2, 5.), Vec3::Z), Some("metal"), "{x}");
        }
        assert_eq!(hit(Vec3::new(-8., 0.8, -2.), Vec3::NEG_Z), Some("metal"));
        // The distillery's electric truck stands in the alley beside it.
        assert!(map.models.iter().any(|m| m.name == Model::DistilleryTruck));
        assert_eq!(hit(Vec3::new(-24., 1.5, -15.2), Vec3::NEG_X), Some("metal"));
        assert_eq!(
            hit(Vec3::new(-27.1, 1.5, -10.6), Vec3::NEG_Z),
            Some("glass")
        );
        // Its windows are glass over a solid core: no shot goes through.
        let through = Vec3::new(-7.4, 1.5, -2.);
        assert_eq!(hit(through, Vec3::NEG_Z), Some("glass"));
        let core = world
            .ray(Vec3::new(-7.4, 1.5, -3.75), Vec3::NEG_Z, 1.)
            .unwrap();
        assert_eq!(core.name, "metal");
        // The old bus and sedan have left the road, the port is clear and
        // both kerbs can be walked. So can the alley beside the bakery.
        for (x, z) in [
            (-30., 4.),
            (-34., 4.),
            (-14., 3.4),
            (-37., 8.),
            (-32., 10.2),
            (-8., -6.6),
            (0., -6.),
            (11., 18.),
        ] {
            let feet = Vec3::new(x, 0.15, z);
            assert!(!world.overlaps(feet, 1.75), "blocked at {feet:?}");
        }
    }

    #[test]
    fn embassy_playground_replaces_the_statues_and_garden_walls() {
        let map = fixture(Level::Embassy);
        assert!(map.models.iter().any(|m| m.name == Model::Playground));
        let world = map.to_range(Level::Embassy).expect("embassy validates");
        // Walk between the former plinths, through all three old walls and
        // down the path between the benches without an invisible obstacle.
        for (x, z) in [
            (-4.5, -43.8),
            (4.5, -43.8),
            (-17., -53.),
            (17., -53.),
            (0., -59.9),
            (0., -46.),
        ] {
            let feet = Vec3::new(x, 0.015, z);
            assert!(!world.overlaps(feet, 1.75), "blocked at {feet:?}");
        }
        for (x, z) in [
            (-4.5, -43.8),
            (4.5, -43.8),
            (-17.8, -50.),
            (17.8, -50.),
            (0., -58.),
            (3., -64.3),
        ] {
            let lawn = world.ray(Vec3::new(x, 0.5, z), Vec3::NEG_Y, 1.).unwrap();
            assert_eq!(lawn.name, "lawn", "at ({x}, {z})");
        }
        // Cobbles run along the whole rear fence (#814), and the garden's
        // flagstones reach them through the gate.
        for x in [-19.5, -14., -9., 0., 9., 14., 19.5] {
            for z in [-45.5, -48.6] {
                let hit = world.ray(Vec3::new(x, 0.3, z), Vec3::NEG_Y, 1.).unwrap();
                assert_eq!(hit.name, "ground", "at ({x}, {z})");
            }
        }
        let mut stones: Vec<_> = map
            .solids
            .iter()
            .filter(|s| s.name == "platform" && s.pos[0].abs() < 1.5 && s.pos[2] < -40.)
            .map(|s| (s.pos[2] - s.size[2] / 2., s.pos[2] + s.size[2] / 2.))
            .collect();
        stones.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut reach = -40.;
        for (back, front) in stones {
            assert!(reach - front < 0.2, "a gap in the path at z {reach}");
            reach = f32::min(reach, back);
        }
        assert!(reach <= -45., "the path stops at z {reach}");
        // Shots can pass through the swing frame above the seats. Its
        // crossbar and the sandbox rim are physical parts of the play set.
        assert!(
            world
                .ray(Vec3::new(-3.067, 1.4, -58.5), Vec3::Z, 3.2)
                .is_none()
        );
        for (x, y, z, material) in [(-3.067, 2.74, -58.5, "metal"), (-8.37, 0.12, -58.5, "wood")] {
            assert_eq!(
                world.ray(Vec3::new(x, y, z), Vec3::Z, 3.2).unwrap().name,
                material
            );
        }
    }

    /// The noughts-and-crosses blocks have been spun and came to rest at
    /// random angles on their axles (#813). Each block stops a shot, and the
    /// cracks between turned blocks let shots through.
    #[test]
    fn embassy_blocks_and_carousel_spin_when_shot() {
        use crate::injury;
        use bevy::math::vec3;
        let map = fixture(Level::Embassy);
        let mut world = map.to_range(Level::Embassy).expect("embassy validates");
        let spinners = world.spinners().to_vec();
        assert_eq!(spinners.len(), 19);
        // Each block turns its own wooden body, never the axle or a collar.
        for s in &spinners[..18] {
            assert!(s.node.contains(" block "), "{}", s.node);
            assert_eq!(s.solids.len(), 1, "{}", s.node);
            let solid = &world.0[s.solids[0].0];
            assert_eq!((solid.name, solid.size.y), ("wood", 0.362), "{}", s.node);
            assert!(
                solid.pose.translation.distance(s.pivot) < 1e-4,
                "{}",
                s.node
            );
        }
        // The carousel turns its deck, centre post and handles.
        let carousel = &spinners[18];
        assert_eq!(carousel.node, "Carousel");
        assert_eq!(carousel.solids.len(), 30);
        // Fire a rifle round at a block on its edge from in front of board 1:
        // the board stands at x = -4.6 and faces +X.
        let fire = |world: &mut Range, eye: Vec3, aim: Vec3| {
            let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (aim - eye).normalize());
            let shot = world.shoot(eye, rot, vec3(0., 0., -0.4));
            let mut flight = injury::launch(world, shot, std::iter::empty());
            while injury::fly(world, &mut flight, std::iter::empty(), crate::net::DT).is_none() {}
        };
        let block = spinners
            .iter()
            .position(|s| s.node.ends_with("1 block 11"))
            .unwrap();
        let centre = spinners[block].pivot;
        let speed = |world: &mut Range, dy: f32| {
            world.reset_spinners();
            fire(world, centre + vec3(6., dy, 0.), centre + Vec3::Y * dy);
            world.spinners()[block].speed
        };
        let (edge, middle, below) = (
            speed(&mut world, 0.12),
            speed(&mut world, 0.02),
            speed(&mut world, -0.12),
        );
        assert!(
            edge.abs() > 3. * middle.abs() && edge.abs() > 5.,
            "{edge} {middle}"
        );
        assert!(edge * below < 0., "{edge} {below}");
        // Only the block shot turns.
        assert_eq!(world.spinners().iter().filter(|s| s.speed != 0.).count(), 1);
        // A round at the edge of the carousel's deck turns it a little, and it stops.
        world.reset_spinners();
        let rim = carousel.pivot + vec3(1.1, -0.3, 0.);
        fire(&mut world, rim + vec3(0., 0.6, 5.), rim);
        let turn = world.spinners()[18].speed;
        assert!((0.1..1.5).contains(&turn.abs()), "{turn}");
        for _ in 0..64 * 8 {
            world.spin_spinners(&[]);
        }
        let s = &world.spinners()[18];
        assert_eq!(s.speed, 0.);
        let angle = s.angle.min(std::f32::consts::TAU - s.angle);
        assert!((0.05..1.5).contains(&angle), "{}", s.angle);
    }

    #[test]
    fn embassy_noughts_and_crosses_blocks_rest_turned_with_open_cracks() {
        // Board-space rows and columns of the block axles.
        const ROWS: [f32; 3] = [0.708, 1.17, 1.632];
        const COLS: [f32; 3] = [-0.44, 0.0, 0.44];
        let map = fixture(Level::Embassy);
        let world = map.to_range(Level::Embassy).expect("embassy validates");
        // Corners clear the rows above and below as a block spins.
        let block = map.solids.iter().find(|s| {
            Vec3::from_array(s.pos).distance(Vec3::new(4.615, ROWS[1], -50.9)) < 0.01
                && s.size[1] > 0.3
        });
        let [w, h, _] = block.unwrap().size;
        assert!(ROWS.windows(2).all(|r| r[1] - r[0] > w.hypot(h) + 0.02));
        for x in [-4.615_f32, 4.615] {
            let face = x.signum() * 0.6;
            let mut angles = Vec::new();
            for y in ROWS {
                for z in COLS {
                    let centre = Vec3::new(x, y, -50.9 + z);
                    let block = map
                        .solids
                        .iter()
                        .find(|s| {
                            Vec3::from_array(s.pos).distance(centre) < 0.01 && s.size[1] > 0.3
                        })
                        .unwrap_or_else(|| panic!("a block turns on its axle at {centre}"));
                    // Turned only about the axle, which runs along the board.
                    let turn = Quat::from_array(block.rot);
                    assert!((turn * Vec3::Z).z.abs() > 0.999, "{turn} at {centre}");
                    // Where its face points. Half a turn shows the other face.
                    let normal = turn * Vec3::X;
                    angles.push(normal.y.atan2(normal.x).to_degrees().rem_euclid(360.));
                    let hit = world
                        .ray(centre + Vec3::X * face, -Vec3::X * face.signum(), 1.)
                        .expect("a block stops a shot at its axle");
                    // A turned block reaches up to 0.214 m from its axle.
                    assert!(hit.point.distance(centre) < 0.22, "{centre}: {}", hit.point);
                }
            }
            // Blocks spun by hand rest at different angles, not in rows.
            angles.sort_by(f32::total_cmp);
            angles.dedup_by(|a, b| (*a - *b).abs() < 5.);
            assert!(angles.len() >= 7, "{angles:?}");
            // Some straight shots across the board pass between the blocks.
            let mut open = 0;
            for i in 0..40 {
                for k in 0..40 {
                    let y = 0.55 + 1.15 * i as f32 / 39.;
                    let z = -50.9 - 0.62 + 1.24 * k as f32 / 39.;
                    let from = Vec3::new(x + face, y, z);
                    open += usize::from(world.ray(from, -Vec3::X * face.signum(), 1.2).is_none());
                }
            }
            assert!(
                open > 160,
                "only {open} of 1600 shots pass the board at {x}"
            );
        }
    }

    /// Every shrub standing on a box stays inside the box's top (#411).
    /// `shrub.glb` is a long, thin strip that runs from its pivot along
    /// local -X, so a large or turned shrub can reach past a planter and
    /// hang in the air.
    #[test]
    fn embassy_planter_shrubs_stay_inside_their_boxes() {
        // The shrub model's horizontal extent in its own space.
        const X: [f32; 2] = [-2.454_492, 0.131_544];
        const Z: [f32; 2] = [-0.113_627, 0.104_604];
        let map = fixture(Level::Embassy);
        let mut planted = 0;
        for shrub in map
            .scenery
            .iter()
            .filter(|s| s.name == "shrub" && s.pos[1] > 0.15)
        {
            let Some(planter) = map.solids.iter().find(|b| {
                (b.pos[0] - shrub.pos[0]).abs() <= b.size[0] / 2. + 0.05
                    && (b.pos[2] - shrub.pos[2]).abs() <= b.size[2] / 2. + 0.05
                    && (b.pos[1] + b.size[1] / 2. - shrub.pos[1]).abs() < 0.05
            }) else {
                continue;
            };
            planted += 1;
            let pose = Transform::from_translation(Vec3::from_array(shrub.pos))
                .with_rotation(Quat::from_array(shrub.rot))
                .with_scale(Vec3::from_array(shrub.scale));
            for x in X {
                for z in Z {
                    let p = pose.transform_point(Vec3::new(x, 0., z));
                    let over = ((p.x - planter.pos[0]).abs() - planter.size[0] / 2.)
                        .max((p.z - planter.pos[2]).abs() - planter.size[2] / 2.);
                    assert!(
                        over <= 0.,
                        "shrub at {:?} reaches {over:.2} m past the planter at {:?}",
                        shrub.pos,
                        planter.pos
                    );
                }
            }
        }
        assert!(planted > 58, "{planted} shrubs on planters");
    }

    /// The generator is gone (#421). The furniture moved to the western
    /// end of the cobbles behind the embassy, with the original advertising column.
    #[test]
    fn embassy_generator_housing_gives_way_to_open_sidewalk() {
        let map = fixture(Level::Embassy);
        let spot =
            |p: [f32; 3]| (-20.05..-16.35).contains(&p[0]) && (-48.57..-45.57).contains(&p[2]);
        // The noughts-and-crosses board now stands there, on metal axles (#813).
        let board = |p: [f32; 3]| (p[0] + 4.615).abs() < 0.01;
        let old = |p: [f32; 3]| {
            (-7.45..-3.75).contains(&p[0]) && (-49.45..-46.45).contains(&p[2]) && !board(p)
        };
        assert!(
            !map.solids
                .iter()
                .any(|s| old(s.pos) && matches!(s.name.as_str(), "metal" | "stone"))
        );
        assert!(!map.lights.iter().any(|l| old(l.pos)));
        let solids: Vec<_> = map.solids.iter().filter(|s| spot(s.pos)).collect();
        assert!(solids.is_empty(), "the bench, bin and mail box are gone");
        assert!(
            !map.lights.iter().any(|l| spot(l.pos)),
            "the housing lamp still shines"
        );
        assert!(
            !map.decorations
                .iter()
                .any(|d| spot(d.pos) && d.material.emissive.is_some()),
            "generator lamps remain"
        );
        // The advertising column stands by the distillery's corner instead.
        let near = |p: [f32; 3]| (p[0] + 25.15).abs() < 0.8 && (p[2] + 44.3).abs() < 0.8;
        assert_eq!(map.solids.iter().filter(|s| near(s.pos)).count(), 1);
        assert_eq!(map.signs.iter().filter(|s| near(s.pos)).count(), 9);
        assert!(map.decorations.iter().filter(|d| near(d.pos)).count() >= 4);
    }

    /// Embassy's courtyard, the yard between the building and the compound
    /// wall, is a mown lawn (#466). Flagstone paths cross it from each side
    /// and back door to the courtyard entrance facing it; the entrance
    /// forecourt stays cobbled, with lawn on both sides (#814).
    #[test]
    fn embassy_courtyard_is_a_lawn_with_flagstone_paths() {
        let world = fixture(Level::Embassy)
            .to_range(Level::Embassy)
            .expect("embassy validates");
        let floor = |x: f32, z: f32| {
            world
                .ray(Vec3::new(x, 0.5, z), Vec3::NEG_Y, 1.)
                .map(|h| h.name)
        };
        // West, east, front corners and back of the yard.
        for (x, z) in [
            (-16.5, -20.),
            (16.5, -32.),
            (17.5, -12.),
            (-10.5, -16.),
            (6., -42.5),
        ] {
            assert_eq!(floor(x, z), Some("lawn"), "at ({x}, {z})");
        }
        // The entrance forecourt and the portico share one cobbled floor.
        assert_eq!(floor(8., -12.), Some("cobble"));
        assert_eq!(floor(0., -16.), Some("cobble"));
        // Door to gate (at the back, to the plaza paving that runs out
        // through the gate): a stone underfoot somewhere across the path at
        // almost every step, with only narrow lawn seams between rows.
        for (from, to) in [
            (Vec2::new(-13.3, -27.5), Vec2::new(-19.75, -27.5)),
            (Vec2::new(13.3, -23.8), Vec2::new(19.75, -23.8)),
            (Vec2::new(0., -40.1), Vec2::new(0., -43.95)),
        ] {
            let steps = 60;
            let mut stone = 0;
            let mut gap = 0.;
            let mut widest = 0f32;
            let across = (to - from).normalize().perp();
            for i in 0..=steps {
                let p = from.lerp(to, i as f32 / steps as f32);
                let mut on_stone = false;
                for side in [-0.25, 0., 0.25] {
                    let q = p + across * side;
                    match floor(q.x, q.y) {
                        Some("platform") => on_stone = true,
                        Some("lawn") => {}
                        other => panic!("{other:?} on the path at {q}"),
                    }
                }
                if on_stone {
                    stone += 1;
                    gap = 0.;
                } else {
                    gap += from.distance(to) / steps as f32;
                    widest = widest.max(gap);
                }
            }
            assert!(
                stone * 10 >= steps * 7,
                "{stone} of {steps} steps on stone from {from} to {to}"
            );
            assert!(widest < 0.25, "a {widest} m stride from {from} to {to}");
        }
    }

    /// Embassy's two tan stone sidewalk blocks are park benches facing the
    /// street (#464): a wooden seat you can stand on, a backrest on the wall
    /// side, and open space under the seat where the stone used to give
    /// full cover.
    #[test]
    fn embassy_sidewalk_blocks_are_park_benches_facing_the_street() {
        let map = fixture(Level::Embassy);
        assert!(
            !map.solids
                .iter()
                .any(|s| s.name == "stone" && s.size == [2.6, 0.7, 0.5]),
            "a stone block is left"
        );
        let world = map.to_range(Level::Embassy).expect("embassy validates");
        for x in [-9., 9.] {
            // The seat, about 0.45 m up.
            let seat = world
                .ray(Vec3::new(x, 2., -8.2), Vec3::NEG_Y, 3.)
                .expect("a seat");
            assert_eq!(seat.name, "wood", "bench at x={x}");
            assert!(
                (0.4..0.5).contains(&seat.point.y),
                "seat at {}",
                seat.point.y
            );
            // Looking at the bench from the kerb over the seat, the first
            // thing met is the backrest, behind the seat.
            let back = world
                .ray(Vec3::new(x, 0.72, -6.), Vec3::NEG_Z, 5.)
                .expect("a backrest");
            assert_eq!(back.name, "wood", "bench at x={x}");
            assert!(back.point.z < -8.45, "backrest at z={}", back.point.z);
            // Under the seat a shot passes between the legs to the wall.
            let low = world.ray(Vec3::new(x, 0.2, -6.), Vec3::NEG_Z, 10.);
            assert!(
                low.is_none_or(|h| h.point.z < -9.),
                "low shot stops at {:?}",
                low.map(|h| (h.name, h.point))
            );
        }
    }

    /// The two planters in the west alley are gone (#814), with their soil and
    /// shrubs, and the distillery's truck stands in the first one's place.
    /// Every metal box of their size left on the map is dressed as a unit
    /// (lid, grilles or panels), never a bare block (#350).
    #[test]
    fn embassy_alley_planters_made_way_for_the_delivery_truck() {
        const SIZE: [f32; 3] = [1.8, 1.1, 1.2];
        let map = fixture(Level::Embassy);
        for s in map.solids.iter().filter(|s| s.size == SIZE) {
            assert_eq!(s.name, "metal", "a planter is left at {:?}", s.pos);
            let top = s.pos[1] + s.size[1] / 2.;
            let dressed = map.decorations.iter().any(|d| {
                (d.pos[0] - s.pos[0]).abs() < s.size[0] / 2.
                    && (d.pos[2] - s.pos[2]).abs() < s.size[2] / 2.
                    && (d.pos[1] - top).abs() < 0.1
            });
            assert!(dressed, "bare metal box at {:?}", s.pos);
        }
        // No soil or shrub hangs in the air where they stood.
        let floating = |p: [f32; 3]| {
            (p[0] + 27.).abs() < 1.
                && (p[2] + 16.).abs().min((p[2] + 30.).abs()) < 0.65
                && (1. ..1.3).contains(&p[1])
        };
        assert!(!map.decorations.iter().any(|d| floating(d.pos)));
        assert!(!map.scenery.iter().any(|t| floating(t.pos)));
        let truck = map
            .models
            .iter()
            .find(|m| m.name == Model::DistilleryTruck)
            .unwrap();
        assert_eq!(truck.pos, [-27.1, 0., -14.8]);
        // The alley can be walked on both sides of it, and where it used to be.
        let world = map.to_range(Level::Embassy).unwrap();
        for (x, z) in [(-28.9, -14.8), (-25.2, -14.8), (-26., -8.2), (-27., -30.)] {
            let feet = Vec3::new(x, 0.15, z);
            assert!(!world.overlaps(feet, 1.75), "blocked at {feet:?}");
        }
    }

    /// The embassy building's windows are set into the wall (#182): each
    /// pane sits back near the wall and a reveal of the trim colour frames
    /// it on all four sides, standing at least 8 cm proud of the glass.
    #[test]
    fn embassy_windows_sit_back_in_a_framed_reveal() {
        const PANES: [u32; 3] = [0x3b5e68, 0x34545e, 0x41646c];
        const TRIM: u32 = 0xdccca6;
        let map = fixture(Level::Embassy);
        // Painted panes and glass ones (#366) alike.
        let panes: Vec<_> = map
            .decorations
            .iter()
            .filter(|d| PANES.contains(&d.material.color))
            .map(|d| (d.pos, d.size))
            // The phone booth, shop fronts, van and distillery roof have
            // their own frames.
            .chain(
                map.windows
                    .iter()
                    .filter(|w| w.pos[1] < 7.9)
                    .filter(|w| ![0x3b5760, 0x88b4bf, 0x7d6856, 0x84a9bb].contains(&w.color))
                    .map(|w| {
                        // A pane's world-aligned extent, whichever way it is turned.
                        let turn = bevy::math::Mat3::from_quat(Quat::from_array(w.rot)).abs();
                        (w.pos, (turn * Vec3::from_array(w.size)).to_array())
                    }),
            )
            .collect();
        assert_eq!(panes.len(), 24);
        for (pos, size) in panes {
            let pane = Decoration {
                shape: Shape::Box,
                material: DecorationMaterial {
                    opacity: None,
                    color: 0,
                    roughness: 0.,
                    metallic: 0.,
                    emissive: None,
                    texture: None,
                },
                pos,
                size,
                rot: [0., 0., 0., 1.],
                texture_repeats: None,
                sway: None,
            };
            let thin = if pane.size[0] < pane.size[2] { 0 } else { 2 };
            let along = 2 - thin;
            let (a, y) = (pane.pos[along], pane.pos[1]);
            let (half_a, half_y) = (pane.size[along] / 2., pane.size[1] / 2.);
            let reveal: Vec<_> = map
                .decorations
                .iter()
                .filter(|d| d.material.color == TRIM)
                .filter(|d| (d.pos[thin] - pane.pos[thin]).abs() < 0.2)
                .filter(|d| {
                    (d.pos[along] - a).abs() <= half_a + d.size[along] / 2. + 0.01
                        && (d.pos[1] - y).abs() <= half_y + d.size[1] / 2. + 0.01
                })
                .filter(|d| (d.pos[thin] - pane.pos[thin]).abs() + d.size[thin] / 2. >= 0.09)
                .collect();
            let around = |hit: &dyn Fn(f32, f32) -> bool| {
                reveal.iter().any(|d| hit(d.pos[along] - a, d.pos[1] - y))
            };
            assert!(
                around(&|_, dy| dy > half_y)
                    && around(&|_, dy| dy < -half_y)
                    && around(&|da, _| da > half_a)
                    && around(&|da, _| da < -half_a),
                "pane at {:?} is not framed by a reveal",
                pane.pos
            );
        }
    }

    /// Embassy's corner shop is a bookstore (#497). Its shopfront windows
    /// are glass a shot from the avenue breaks, opening onto the shop, and
    /// the shop has a plank floor.
    #[test]
    fn embassy_bookstore_shopfront_glass_breaks_from_the_avenue() {
        let file = fixture(Level::Embassy);
        let shopfront = |p: Vec3| (14.0..29.0).contains(&p.x) && (p.z - 11.74).abs() < 0.05;
        let mut map = file.to_range(Level::Embassy).unwrap();
        let panes: Vec<_> = (0..map.panes().len())
            .filter(|&i| shopfront(map.panes()[i].pose.translation))
            .collect();
        assert_eq!(panes.len(), 2, "shopfront panes");
        for &i in &panes {
            let target = map.panes()[i].pose.translation;
            let eye = Vec3::new(target.x, 1.5, 9.5);
            let dir = (target - eye).normalize();
            let hit = map.ray(eye, dir, 4.).expect("the pane is in the way");
            assert_eq!(hit.name, super::super::glass::NAME, "pane at {target}");
            map.strike_pane(i, dir);
            // Through the hole and on into the shop.
            let past = map.ray(eye, dir, 6.);
            assert!(past.is_none(), "pane at {target} still stops it: {past:?}");
        }
        let floor = file.decorations.iter().any(|d| {
            d.material.texture == Some(Texture::Wood)
                && (d.pos[0] - 21.).abs() + 8. <= d.size[0] / 2.
                && (d.pos[2] - 20.).abs() + 7. <= d.size[2] / 2.
                && d.pos[1] - d.size[1] / 2. >= 0.
                && d.pos[1] + d.size[1] / 2. < 0.02
        });
        assert!(floor, "no plank floor across the shop");
    }

    /// Embassy's facades show a little earlier fighting (#584): bullet holes
    /// beside a few doorways and two blast scars, each flush on a building's
    /// street face, spread down both sides of the street, and clear of the
    /// windows and doors so those still read from across the street.
    #[test]
    fn embassy_facades_carry_scattered_battle_damage() {
        const PIT: u32 = 0x1f1b18;
        const SOOT: [u32; 3] = [0x1e1c1a, 0x2a2724, 0x37332f];
        let file = fixture(Level::Embassy);
        // The outer townhouse walls and the street face each looks onto.
        let faces: Vec<_> = file
            .solids
            .iter()
            .filter(|s| {
                ["brick", "concrete", "stucco", "facade"].contains(&s.name.as_str())
                    && s.size[0] < 0.1
                    && (s.pos[0].abs() - 50.7).abs() < 0.9
            })
            .map(|s| (s, s.pos[0] - s.pos[0].signum() * s.size[0] / 2.))
            .collect();
        let on_face = |d: &Decoration| {
            faces.iter().position(|(s, plane)| {
                (d.pos[0] - plane).abs() < 0.05
                    && d.pos[0].abs() < plane.abs()
                    && (d.pos[2] - s.pos[2]).abs() < s.size[2] / 2.
                    && d.pos[1] < s.pos[1] + s.size[1] / 2.
            })
        };
        let pits: Vec<_> = file
            .decorations
            .iter()
            .filter(|d| d.material.color == PIT)
            .collect();
        let soot: Vec<_> = file
            .decorations
            .iter()
            .filter(|d| SOOT.contains(&d.material.color))
            .collect();
        assert!(pits.len() >= 30, "bullet holes: {}", pits.len());
        assert!(soot.len() >= 6, "blast soot: {}", soot.len());
        let mut walls = std::collections::BTreeMap::<usize, Vec<[f32; 3]>>::new();
        for d in pits.iter().chain(&soot) {
            let wall =
                on_face(d).unwrap_or_else(|| panic!("mark off a street face at {:?}", d.pos));
            walls.entry(wall).or_default().push(d.pos);
            assert!(
                d.size.iter().all(|&v| v <= 1.1),
                "a mark, not a panel: {:?}",
                d.size
            );
        }
        // Most facades stay intact, and damage reaches both sides of the street.
        assert!(
            (6..=10).contains(&walls.len()),
            "damaged facades: {}",
            walls.len()
        );
        assert!(walls.len() * 3 < faces.len(), "most facades intact");
        let sides: std::collections::BTreeSet<_> =
            walls.keys().map(|&w| faces[w].0.pos[0] > 0.).collect();
        assert_eq!(sides.len(), 2, "both sides of the street");
        // The bursts differ: no two walls carry the same pattern.
        let shapes: std::collections::BTreeSet<_> = walls
            .values()
            .map(|marks| {
                let (u, v) = (marks[0][2], marks[0][1]);
                let mut shape: Vec<_> = marks
                    .iter()
                    .map(|p| {
                        (
                            ((p[2] - u) * 100.).round() as i32,
                            ((p[1] - v) * 100.).round() as i32,
                        )
                    })
                    .collect();
                shape.sort();
                shape
            })
            .collect();
        assert_eq!(shapes.len(), walls.len(), "repeated damage pattern");
        // Window panes and door leaves stay clear of every mark.
        let openings: Vec<_> = file
            .decorations
            .iter()
            .filter(|d| {
                d.size[0] <= 0.02
                    && (d.material.color == 0x2a3843
                        || (0.6..1.0).contains(&d.size[1]) && (0.25..0.5).contains(&d.size[2]))
                    && on_face(d).is_some()
            })
            .collect();
        assert!(openings.len() > 100, "openings found: {}", openings.len());
        for d in pits.iter().chain(&soot) {
            for o in &openings {
                let apart = |axis: usize| {
                    (d.pos[axis] - o.pos[axis]).abs() >= (d.size[axis] + o.size[axis]) / 2.
                };
                assert!(
                    (d.pos[0] - o.pos[0]).abs() > 0.3 || apart(1) || apart(2),
                    "mark at {:?} over the opening at {:?}",
                    d.pos,
                    o.pos
                );
            }
        }
    }

    /// The guard booth west of Embassy's Main Gate is gone (#562): nothing
    /// stands, hangs or glows between the perimeter wall and the courtyard
    /// there, while the gate posts and the wall's railing stay.
    #[test]
    fn embassy_kiosk_stands_on_the_pavement_dressed_on_every_side() {
        let file = fixture(Level::Embassy);
        let body = file
            .solids
            .iter()
            .find(|s| {
                s.name == "wood" && s.size == [1.8, 2.0, 1.8] && (s.pos[0] - 32.).abs() < 0.01
            })
            .expect("the Main Street kiosk");
        let [bx, _, bz] = body.pos;
        let kiosk = |p: [f32; 3]| (p[0] - bx).abs() < 1.2 && (p[2] - bz).abs() < 1.6 && p[1] < 2.7;
        let pavement = file
            .solids
            .iter()
            .find(|s| {
                s.name == "stone"
                    && s.pos[1] + s.size[1] / 2. < 0.12
                    && (s.pos[0] - bx).abs() < s.size[0] / 2.
                    && (s.pos[2] - bz).abs() < s.size[2] / 2.
            })
            .expect("the pavement under the kiosk");
        let (back, curb) = (
            pavement.pos[2] - pavement.size[2] / 2.,
            pavement.pos[2] + pavement.size[2] / 2.,
        );
        // Every part, counter and roof included, stays over the pavement (#609).
        let parts = file
            .solids
            .iter()
            .map(|s| (s.pos, s.size, s.rot))
            .chain(file.decorations.iter().map(|d| (d.pos, d.size, d.rot)))
            .filter(|(p, _, _)| kiosk(*p));
        let mut count = 0;
        for (p, size, rot) in parts {
            let half = if rot[1].abs() > 1e-4 {
                size[0].hypot(size[2]) / 2.
            } else {
                size[2] / 2.
            };
            assert!(
                p[2] - half >= back && p[2] + half <= curb,
                "kiosk part at {p:?} reaches z {}..{} beyond the pavement {back}..{curb}",
                p[2] - half,
                p[2] + half
            );
            count += 1;
        }
        assert!(count > 40, "kiosk parts: {count}");
        // Something to look at on all four sides and on the roof.
        let on = |face: &dyn Fn([f32; 3]) -> bool| {
            file.decorations
                .iter()
                .filter(|d| kiosk(d.pos) && face(d.pos))
                .count()
        };
        let sides = [
            ("counter", on(&|p| p[2] > bz + 0.88 && p[1] < 2.2)),
            ("back", on(&|p| p[2] < bz - 0.92)),
            ("street end", on(&|p| p[0] > bx + 0.92)),
            ("door end", on(&|p| p[0] < bx - 0.92)),
            ("roof", on(&|p| p[1] > 2.25)),
        ];
        for (side, n) in sides {
            assert!(n >= 3, "{side} carries {n} details");
        }
        let map = file.to_range(Level::Embassy).unwrap();
        // The road beside the curb is clear, and so is a walkway behind.
        for z in [curb + 0.1, back + 0.4] {
            let from = Vec3::new(bx - 3., 1.0, z);
            assert!(map.ray(from, Vec3::X, 6.).is_none(), "blocked along z {z}");
        }
        // The kiosk itself still stops a player or a round.
        let hit = map.ray(Vec3::new(bx - 3., 1.0, bz), Vec3::X, 6.);
        assert!(hit.is_some(), "the kiosk is solid");
    }

    #[test]
    fn embassy_main_gate_has_no_guard_booth() {
        let file = fixture(Level::Embassy);
        let booth = |p: [f32; 3]| (-6.0..=-3.4).contains(&p[0]) && (-12.6..=-10.2).contains(&p[2]);
        let standing: Vec<_> = file
            .solids
            .iter()
            .filter(|s| booth(s.pos) && s.size[1] > 0.1)
            .collect();
        assert!(standing.is_empty(), "booth solids left: {standing:?}");
        assert!(
            !file.decorations.iter().any(|d| booth(d.pos)),
            "booth dressing left"
        );
        assert!(!file.lights.iter().any(|l| booth(l.pos)), "booth lamp left");
        let map = file.to_range(Level::Embassy).unwrap();
        // Across where the booth stood, from the wall to the courtyard.
        for x in [-5.3, -4.7, -4.1] {
            for y in [0.5, 1.5] {
                let from = Vec3::new(x, y, -10.3);
                assert!(
                    map.ray(from, Vec3::NEG_Z, 2.2).is_none(),
                    "blocked at {from}"
                );
            }
        }
        assert!(file.models.iter().any(|m| m.name == Model::Gateway));
        // Through the arch. The front wall now meets the piers (#814), so
        // the old pedestrian lanes beside them are closed.
        for x in [-1.6, 0., 1.6] {
            let at = Vec3::new(x, 0.03, -10.);
            assert!(!map.overlaps(at, 1.8), "gate blocked at {at:?}");
            assert!(map.ray(at + Vec3::Y * 1.6, Vec3::NEG_Z, 1.8).is_none());
        }
        for x in [-3.3, 3.3] {
            assert!(
                map.overlaps(Vec3::new(x, 0.03, -10.), 1.8),
                "a lane beside the gate at x {x}"
            );
        }
        // The gate posts and the perimeter railing are still there.
        for x in [-2.3, 2.3] {
            assert!(
                file.solids
                    .iter()
                    .any(|s| s.pos == [x, 1.3, -10.] && s.size == [0.5, 2.6, 0.5])
            );
        }
        let rails = file
            .solids
            .iter()
            .filter(|s| s.name == "wood" && s.pos[2] == -10. && (-8.0..-4.0).contains(&s.pos[0]))
            .count();
        assert_eq!(
            rails, 7,
            "railing balusters beside the gate, 0.6 m apart (#772)"
        );
    }

    /// The telephone booth on Embassy's west sidewalk has three glazed sides,
    /// each one a pane that a shot breaks for everyone (#495). The doorway
    /// side is open, and no unbreakable glass is left in the booth.
    #[test]
    fn embassy_telephone_booth_glass_breaks() {
        let booth = Vec3::new(-32., 1.17, -7.);
        let file = fixture(Level::Embassy);
        let near = |p: [f32; 3]| (p[0] - booth.x).abs().max((p[2] - booth.z).abs()) < 0.7;
        assert!(
            !file.solids.iter().any(|s| s.name == "glass" && near(s.pos)),
            "unbreakable glass left in the booth"
        );
        let mut map = file.to_range(Level::Embassy).unwrap();
        let panes: Vec<_> = (0..map.panes().len())
            .filter(|&i| near(map.panes()[i].pose.translation.to_array()))
            .collect();
        assert_eq!(panes.len(), 3, "booth panes");
        // Through the doorway on the +Z side, at each pane in turn.
        let eye = booth + Vec3::Z * 1.5;
        for &i in &panes {
            let target = map.panes()[i].pose.translation;
            let dir = (target - eye).normalize();
            let hit = map.ray(eye, dir, 3.).expect("the pane is in the way");
            assert_eq!(hit.name, super::super::glass::NAME, "pane at {target}");
            map.strike_pane(i, dir);
            let past = map.ray(eye, dir, eye.distance(target) + 0.05);
            assert!(past.is_none(), "pane at {target} still stops it: {past:?}");
        }
    }

    /// Embassy's glazed windows open into the building (#366): with a pane
    /// broken, a look straight through it meets no wall for a metre, and a
    /// whole pane is the first thing in the way. Windows behind closed
    /// shutters, or with a panel just inside, stay painted on solid wall.
    #[test]
    fn embassy_glass_opens_into_the_building() {
        let file = fixture(Level::Embassy);
        // The fire engine and the distillery roof have their own tests.
        assert_eq!(file.windows.len(), 27 + 8 + 25);
        let mut map = file.to_range(Level::Embassy).unwrap();
        for i in 0..map.panes().len() {
            let pane = map.panes()[i].clone();
            let at = pane.pose.translation;
            if at.y > 7.9 || (at - Vec3::new(26.8, 1.73, 7.5)).length() < 1.9 {
                continue;
            }
            // From outside the reveal, looking in.
            let normal = pane.normal();
            let flat = |v: Vec3| Vec2::new(v.x, v.z).length();
            let front =
                if flat(pane.pose.translation + normal) > flat(pane.pose.translation - normal) {
                    normal
                } else {
                    -normal
                };
            let eye = pane.pose.translation + front * 0.5;
            let hit = map.ray(eye, -front, 1.5).expect("the pane is in the way");
            assert_eq!(
                hit.name,
                super::super::glass::NAME,
                "pane at {:?}",
                pane.pose.translation
            );
            map.strike_pane(i, -front);
            let past = map.ray(eye, -front, 1.5);
            assert!(
                past.is_none(),
                "wall behind pane at {:?}: {past:?}",
                pane.pose.translation
            );
        }
        // The painted ones still have wall behind them.
        const PANES: [u32; 3] = [0x3b5e68, 0x34545e, 0x41646c];
        let painted: Vec<_> = file
            .decorations
            .iter()
            .filter(|d| PANES.contains(&d.material.color))
            .collect();
        assert_eq!(painted.len(), 5);
        for d in painted {
            let at = Vec3::from_array(d.pos);
            // Out from the building's middle, along the pane's thin side.
            let out = if d.size[0] < d.size[2] {
                Vec3::X * at.x.signum()
            } else {
                Vec3::Z * (at.z + 29.).signum()
            };
            let hit = map.ray(at + out * 0.5, -out, 1.5).unwrap();
            assert_eq!(hit.name, "stone", "painted pane at {at}");
        }
    }

    /// The planted firs on Embassy's side buildings stand beside the garage
    /// doors, not in front of them (#351): no planter reaches into the span
    /// of a door's frame within a couple of metres of the door.
    /// The hall's back door is as tall as the building's front doors, and
    /// nothing hangs in the opening (#467).
    #[test]
    fn embassy_back_door_matches_the_front_doors() {
        let map = fixture(Level::Embassy);
        let lintel = |x: f32, z: f32| {
            let s = map
                .solids
                .iter()
                .find(|s| {
                    s.name == "stone"
                        && (s.pos[0] - x).abs() < 0.01
                        && (s.pos[2] - z).abs() < 0.01
                        && s.pos[1] > 2.
                        && s.pos[1] < 3.2
                })
                .unwrap_or_else(|| panic!("no lintel at x {x}, z {z}"));
            s.pos[1] - s.size[1] / 2.
        };
        let front = lintel(-11., -18.);
        assert_eq!(front, lintel(11., -18.));
        let back = lintel(0., -40.);
        assert!(
            (back - front).abs() < 0.01,
            "back door opens to {back} m, front doors to {front} m"
        );
        let inside = |lo: f32, hi: f32, a: f32, b: f32| lo < b && a < hi;
        for d in &map.decorations {
            let [x, y, z] = d.pos;
            let [w, h, t] = d.size;
            assert!(
                !(inside(x - w / 2., x + w / 2., -0.99, 0.99)
                    && inside(y - h / 2., y + h / 2., 0.05, back - 0.01)
                    && inside(z - t / 2., z + t / 2., -40.3, -39.7)),
                "{:?} hangs in the back doorway",
                d.pos
            );
        }
    }

    #[test]
    fn embassy_trees_stand_beside_the_garage_doors() {
        let map = fixture(Level::Embassy);
        // Each garage port's leaf (#507, #499): its centre when shut and half
        // its width, plus 30 cm for the port's frame.
        let doors: Vec<_> = map
            .doors
            .iter()
            .filter(|d| d.size[0] >= 1.5)
            .map(|d| {
                let along = Quat::from_rotation_y(d.yaw) * Vec3::X * (d.size[0] / 2.);
                (
                    (Vec3::from_array(d.hinge) + along).to_array(),
                    d.size[0] / 2. + 0.3,
                )
            })
            .collect();
        assert_eq!(doors.len(), 4, "two leaves for each of the two ports");
        let planters: Vec<_> = map
            .solids
            .iter()
            .filter(|s| s.name == "stone" && s.size[0] == 1.6 && s.size[2] == 1.6)
            .filter(|s| {
                map.scenery.iter().any(|t| {
                    t.name == "fir"
                        && (t.pos[0] - s.pos[0]).abs() < 0.01
                        && (t.pos[2] - s.pos[2]).abs() < 0.01
                })
            })
            .collect();
        assert!(planters.len() >= 2, "{} planted firs", planters.len());
        for (door, half) in doors {
            for planter in &planters {
                let in_front = (planter.pos[2] - door[2]).abs() < 2.5;
                let overlap = (planter.pos[0] - door[0]).abs() < half + planter.size[0] / 2.;
                assert!(
                    !(in_front && overlap),
                    "planter at {:?} stands in front of the garage door at {door:?}",
                    planter.pos,
                );
            }
        }
    }

    /// Embassy's sidewalks stop at the side streets' centre lines; each
    /// bare slab end is finished with a curb across its full depth (#182).
    #[test]
    fn embassy_sidewalk_ends_are_curbed() {
        let map = fixture(Level::Embassy);
        let ends = map
            .solids
            .iter()
            .filter(|s| s.name == "stone" && s.size[1] < 0.15 && s.size[2] > 2. && s.pos[1] < 0.1);
        let mut curbed = 0;
        for walk in ends {
            for side in [-1., 1.] {
                let end = walk.pos[0] + side * walk.size[0] / 2.;
                if (end.abs() - 45.).abs() > 1e-3 {
                    continue;
                }
                let (z0, z1) = (
                    walk.pos[2] - walk.size[2] / 2.,
                    walk.pos[2] + walk.size[2] / 2.,
                );
                assert!(
                    map.decorations.iter().any(|d| {
                        let near = d.pos[0] - side * d.size[0] / 2.;
                        (near - end) * side >= 0.
                            && (near - end).abs() < 0.01
                            && d.pos[1] + d.size[1] / 2. > walk.pos[1] + walk.size[1] / 2.
                            && d.pos[2] - d.size[2] / 2. <= z0 + 0.01
                            && d.pos[2] + d.size[2] / 2. >= z1 - 0.01
                    }),
                    "sidewalk end at x {end}, z {z0}..{z1} has no curb"
                );
                curbed += 1;
            }
        }
        assert_eq!(curbed, 4);
    }

    /// The paved forecourt at Embassy's main entrance, from the gate posts
    /// past the fountain to the colonnade, is kept clear of weeds (#349):
    /// no grass or shrub grows on the ground there. The shrubs planted in
    /// the raised planters beside it stand above the paving and stay.
    #[test]
    fn embassy_entrance_forecourt_has_no_weeds() {
        let map = fixture(Level::Embassy);
        let weeds: Vec<_> = map
            .scenery
            .iter()
            .filter(|s| s.name == "grass" || s.name == "shrub")
            .filter(|s| s.pos[1] < 0.1 && s.pos[0].abs() < 15. && (-17.0..-3.).contains(&s.pos[2]))
            .map(|s| (s.name.as_str(), s.pos))
            .collect();
        assert!(weeds.is_empty(), "weeds at the entrance: {weeds:?}");
        let planted = map
            .scenery
            .iter()
            .filter(|s| s.name == "shrub" && s.pos[1] > 0.5 && s.pos[0].abs() < 15.)
            .filter(|s| (-17.0..-3.).contains(&s.pos[2]))
            .count();
        assert_eq!(
            planted, 6,
            "the planters beside the forecourt keep their shrubs"
        );
    }

    // --- Hardened-validator tests ------------------------------------
    //
    // These exercise the bounds added to `validate` so the server cannot
    // trust an untrusted map payload. Each case starts from the Rust
    // baseline (which is known to validate) and mutates a single field.

    #[test]
    fn validation_rejects_swapped_name_types() {
        // Scenery name used in solids.
        let mut rust = fixture(Level::Range);
        rust.solids[0].name = "fir".into();
        let err = rust.validate(Level::Range).unwrap_err();
        assert!(
            err.to_string().contains("non-solid"),
            "unexpected error: {err}"
        );
        // Solid name used in scenery.
        let mut rust = fixture(Level::Range);
        rust.scenery[0].name = "brick".into();
        let err = rust.validate(Level::Range).unwrap_err();
        assert!(
            err.to_string().contains("non-scenery"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn fir_scenery_without_explicit_trunk_synthesizes_blocking_trunk_while_shrubs_stay_passable() {
        let mut map = fixture(Level::Castle);
        map.solids = vec![SolidData {
            name: "ground".into(),
            pos: [0., -0.5, 0.],
            rot: [0., 0., 0., 1.],
            size: [40., 1., 40.],
            color: 0x667755,
            collision_only: false,
        }];
        map.collision_mesh = None;
        map.terrain = None;
        map.scenery = vec![
            SceneryData {
                name: "fir".into(),
                pos: [0., 0., -3.],
                rot: [0., 0., 0., 1.],
                scale: [1.5, 1.5, 1.5],
            },
            SceneryData {
                name: "shrub".into(),
                pos: [3., 0., -3.],
                rot: [0., 0., 0., 1.],
                scale: [1., 1., 1.],
            },
        ];
        let world = map.to_range(Level::Castle).expect("castle loads");
        assert_eq!(world.0.iter().filter(|s| s.name == "trunk").count(), 1);
        // Standing, crouching, and sprinting players stop at the fir trunk.
        for (duck, jog) in [(false, false), (true, false), (false, true)] {
            let mut p = crate::sim::Player {
                jog,
                ..Default::default()
            };
            if duck {
                p.height = 1.25;
            }
            for _ in 0..120 {
                p.walk(&world, bevy::prelude::Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(
                p.feet.z > -2.6,
                "player (duck={duck}, jog={jog}) walked through fir trunk: {:?}",
                p.feet
            );
        }
        // Shrub remains passable.
        let mut p = crate::sim::Player {
            feet: Vec3::new(3., 0., 0.),
            jog: true,
            ..Default::default()
        };
        for _ in 0..120 {
            p.walk(&world, bevy::prelude::Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.z < -4.0,
            "shrub should remain passable: {:?}",
            p.feet
        );
    }

    #[test]
    fn foliage_library_separates_solid_tree_trunks_from_passable_soft_foliage_and_concealment_heights()
     {
        let mut map = fixture(Level::Castle);
        map.solids = vec![SolidData {
            name: "ground".into(),
            pos: [0., -0.5, 0.],
            rot: [0., 0., 0., 1.],
            size: [60., 1., 60.],
            color: 0x667755,
            collision_only: false,
        }];
        map.collision_mesh = None;
        map.terrain = None;
        map.scenery = [
            ("pine", [-6., 0., -4.]),
            ("birch", [-2., 0., -4.]),
            ("bush", [0., 0., -4.]),
            ("hedge", [2., 0., -4.]),
            ("tall_grass", [5., 0., -4.]),
            ("fern", [8., 0., -4.]),
            ("ground_cover", [11., 0., -4.]),
        ]
        .into_iter()
        .map(|(name, pos)| SceneryData {
            name: name.into(),
            pos,
            rot: [0., 0., 0., 1.],
            scale: [1., 1., 1.],
        })
        .collect();
        let world = map
            .to_range(Level::Castle)
            .expect("all foliage species validate");
        // Only the 2 tree species (pine, birch) synthesize solid trunks; soft foliage stays passable.
        assert_eq!(world.0.iter().filter(|s| s.name == "trunk").count(), 2);
        // Concealment heights cover standing/crouched/prone tiers cleanly.
        assert!(crate::sim::foliage_concealment_height("pine") > 3.0);
        assert!(crate::sim::foliage_concealment_height("bush") >= 1.75);
        assert!(crate::sim::foliage_concealment_height("hedge") >= 1.25);
        assert!(crate::sim::foliage_concealment_height("tall_grass") >= 0.68);
        assert!(crate::sim::foliage_concealment_height("fern") >= 0.68);
        assert!(crate::sim::foliage_concealment_height("ground_cover") > 0.0);
    }

    #[test]
    fn static_vehicles_match_solid_metal_cover_to_visible_geometry_for_car_bus_and_tank() {
        let mut map = fixture(Level::Castle);
        map.solids = vec![SolidData {
            name: "ground".into(),
            pos: [0., -0.5, 0.],
            rot: [0., 0., 0., 1.],
            size: [80., 1., 80.],
            color: 0x667755,
            collision_only: false,
        }];
        map.collision_mesh = None;
        map.terrain = None;
        map.scenery = vec![
            SceneryData {
                name: "car".into(),
                pos: [0., 0., -6.],
                rot: [0., 0., 0., 1.],
                scale: [1., 1., 1.],
            },
            SceneryData {
                name: "bus".into(),
                pos: [10., 0., -8.],
                rot: [0., 0., 0., 1.],
                scale: [1., 1., 1.],
            },
            SceneryData {
                name: "tank".into(),
                pos: [-10., 0., -8.],
                rot: [0., 0., 0., 1.],
                scale: [1., 1., 1.],
            },
        ];
        let world = map.to_range(Level::Castle).expect("vehicles validate");
        // Car (2 boxes) + Bus (2 boxes) + Tank (3 boxes) = 7 solid metal cover boxes.
        assert_eq!(world.0.iter().filter(|s| s.name == "metal").count(), 7);
        // Rifle shot into the car, bus, and tank hits solid metal cover.
        for (x, y) in [(0., 0.6), (10., 1.2), (-10., 1.9)] {
            let hit = world
                .ray(Vec3::new(x, y, 0.), Vec3::NEG_Z, 12.)
                .expect("vehicle should stop shot");
            assert_eq!(hit.name, "metal");
        }
        // Sprinting player stops at the car body.
        let mut p = crate::sim::Player {
            jog: true,
            ..Default::default()
        };
        for _ in 0..120 {
            p.walk(&world, bevy::prelude::Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(p.feet.z > -4.2, "car should block movement: {:?}", p.feet);
    }

    #[test]
    fn expanded_texture_library_and_building_assets_validate_and_round_trip() {
        let textures = [
            Texture::Soil,
            Texture::Marble,
            Texture::Paving,
            Texture::Track,
            Texture::Asphalt,
            Texture::Cobblestone,
            Texture::Brick,
            Texture::RedBrick,
            Texture::Sandstone,
            Texture::Concrete,
            Texture::Plaster,
            Texture::Wood,
            Texture::Planks,
            Texture::RoofTile,
            Texture::MetalShutter,
            Texture::Pool,
            Texture::Damask,
            Texture::Sand,
            Texture::Hills,
            Texture::Canal,
            Texture::Alps,
            Texture::Bamboo,
            Texture::BambooLeaf,
            Texture::CherrySpray,
            Texture::CherryTrail,
            Texture::Geranium,
            Texture::ReedBed,
            Texture::PalmFrond,
            Texture::Limewash,
            Texture::Casement,
            Texture::Shopfront,
            Texture::LogEnds,
            Texture::Rubble,
        ];
        for t in &textures {
            let json = serde_json::to_string(t).unwrap();
            let back: Texture = serde_json::from_str(&json).unwrap();
            assert_eq!(&back, t);
        }
        let mut map = fixture(Level::Castle);
        map.solids = [
            "facade",
            "stucco",
            "concrete",
            "cobble",
            "shutter",
            "parapet",
            "column",
            "balcony",
            "arch",
            "floor",
            "ceiling",
            "counter",
            "partition",
            "stair",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| SolidData {
            name: name.into(),
            pos: [i as f32 * 3.0, 1.0, -10.0],
            rot: [0., 0., 0., 1.],
            size: [2.0, 2.0, 0.5],
            color: 0xaaaaaa,
            collision_only: false,
        })
        .collect();
        map.collision_mesh = None;
        map.terrain = None;
        map.scenery.clear();
        let world = map
            .to_range(Level::Castle)
            .expect("all building pieces validate");
        assert_eq!(world.0.len(), 14);
    }

    #[test]
    fn validation_rejects_oversize_counts() {
        let mut rust = fixture(Level::Range);
        rust.solids = (0..MAX_SOLIDS + 1)
            .map(|_| SolidData {
                name: "wall".into(),
                pos: [0.0, 0.0, 0.0],
                rot: [0.0, 0.0, 0.0, 1.0],
                size: [1.0, 1.0, 1.0],
                color: 0,
                collision_only: false,
            })
            .collect();
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.scenery = (0..MAX_SCENERY + 1)
            .map(|_| SceneryData {
                name: "grass".into(),
                pos: [0.0, 0.0, 0.0],
                rot: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            })
            .collect();
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_out_of_range_positions_and_sizes() {
        let mut rust = fixture(Level::Range);
        rust.solids[0].pos[0] = MAX_COORD * 2.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.solids[0].pos[1] = f32::INFINITY;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.solids[0].size[2] = MAX_SIZE * 10.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.solids[0].size[0] = 0.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.solids[0].size[0] = -1.0;
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_bad_scenery_scale_and_pos() {
        let mut rust = fixture(Level::Range);
        rust.scenery[0].scale[0] = MAX_SCALE * 10.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.scenery[0].scale[1] = 0.0;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.scenery[0].scale[2] = f32::NAN;
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.scenery[0].pos[2] = -MAX_COORD * 2.0;
        assert!(rust.validate(Level::Range).is_err());
    }

    #[test]
    fn validation_rejects_non_unit_quat() {
        let mut rust = fixture(Level::Range);
        rust.solids[0].rot = [2.0, 0.0, 0.0, 0.0];
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.solids[0].rot = [0.0, 0.0, 0.0, 0.0];
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.scenery[0].rot = [1.0, 1.0, 1.0, 1.0];
        assert!(rust.validate(Level::Range).is_err());

        let mut rust = fixture(Level::Range);
        rust.scenery[0].rot = [f32::NAN, 0.0, 0.0, 1.0];
        assert!(rust.validate(Level::Range).is_err());

        // A legitimate rotation around Y stays within tolerance.
        let mut rust = fixture(Level::Range);
        let q = Quat::from_rotation_y(0.5);
        rust.solids[0].rot = q.to_array();
        rust.validate(Level::Range).expect("unit quat is accepted");
    }

    #[test]
    fn validation_rejects_bad_spawns() {
        let mut map = fixture(Level::Range);
        map.spawns.pop();
        assert!(map.validate(Level::Range).is_err());

        let mut map = fixture(Level::Range);
        map.spawns[0].pos[0] = MAX_SPAWN_COORD * 2.0;
        assert!(map.validate(Level::Range).is_err());

        let mut map = fixture(Level::Range);
        for yaw in [MAX_YAW * 10.0, f32::INFINITY, f32::NAN] {
            map.spawns[0].yaw = yaw;
            assert!(map.validate(Level::Range).is_err(), "accepted yaw {yaw}");
        }
    }

    #[test]
    fn shipped_maps_pass_hardened_validator() {
        // Prove the tightened bounds never reject the real maps.
        for level in [Level::Range, Level::Embassy] {
            let p = bundled(path(level));
            if !p.exists() {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let file: MapFile = serde_json::from_slice(&bytes).unwrap();
            file.validate(level)
                .unwrap_or_else(|e| panic!("{level:?} fails hardened validator: {e}"));
        }
    }

    // --- Byte-cache / revision drift tests ---------------------------

    #[test]
    fn transient_load_failure_is_not_cached_permanently() {
        // Regression: previously `cached()` stored
        // `OnceLock<io::Result<Cached>>`, so the first `Err` was
        // memoised and every later caller got the stale failure even
        // after the map file was readable. We now only cache `Cached`
        // on success; failures must leave the cell untouched so the
        // next caller retries.
        use std::cell::Cell;
        use std::sync::OnceLock;

        let cell: &'static OnceLock<Cached> = Box::leak(Box::new(OnceLock::new()));
        let attempts = Cell::new(0u32);

        let err1 = match cached_with(cell, || {
            attempts.set(attempts.get() + 1);
            Err(io::Error::new(io::ErrorKind::NotFound, "first attempt"))
        }) {
            Err(e) => e,
            Ok(_) => panic!("first attempt must surface the transient error"),
        };
        assert_eq!(err1.kind(), io::ErrorKind::NotFound);
        assert_eq!(attempts.get(), 1);
        assert!(cell.get().is_none(), "failed load must not populate cell");

        let err2 = match cached_with(cell, || {
            attempts.set(attempts.get() + 1);
            Err(io::Error::new(io::ErrorKind::Interrupted, "still flaky"))
        }) {
            Err(e) => e,
            Ok(_) => panic!("second attempt is also a fresh error"),
        };
        assert_eq!(err2.kind(), io::ErrorKind::Interrupted);
        assert_eq!(attempts.get(), 2, "second call must re-invoke the loader");

        let good_map = fixture(Level::Range);
        let good_bytes = to_bytes(&good_map);
        let got = match cached_with(cell, || {
            attempts.set(attempts.get() + 1);
            Ok(Cached {
                save_path: None,
                bytes: good_bytes.clone().into(),
                map: fixture(Level::Range),
                slug: "range".into(),
                uploaded: false,
            })
        }) {
            Ok(c) => c,
            Err(e) => panic!("recovery should succeed once the loader works: {e}"),
        };
        assert_eq!(attempts.get(), 3);
        assert_eq!(&*got.bytes, good_bytes.as_slice());
        assert_eq!(got.map, good_map);

        // Subsequent calls must not invoke the loader at all; the
        // returned reference is the same immutable snapshot every
        // time.
        let again = match cached_with(cell, || {
            panic!("loader must not run after a successful load is cached");
        }) {
            Ok(c) => c,
            Err(e) => panic!("cached snapshot should be served without error: {e}"),
        };
        assert_eq!(
            got as *const Cached, again as *const Cached,
            "repeated calls must hand back the same &'static Cached"
        );
        assert_eq!(attempts.get(), 3);
    }

    #[test]
    fn repeated_bytes_calls_return_same_cached_slice() {
        // A server must keep advertising the same revision for its cached layout.
        for level in [Level::Range, Level::Embassy] {
            let first = bytes(level).unwrap();
            let before = revision(level).unwrap();
            let second = bytes(level).unwrap();
            assert!(
                Arc::ptr_eq(&first, &second),
                "{level:?} bytes must be cached"
            );
            assert_eq!(before, revision(level).unwrap());
        }
    }

    #[test]
    fn dynamic_map_registry_discovers_bundled_maps_and_validates_custom_slugs() {
        assert!(valid_slug("wilderness"));
        assert!(valid_slug("river"));
        assert!(valid_slug("docks"));
        assert!(!valid_slug("../evil"));
        assert!(!valid_slug("UPPER"));
        assert!(!valid_slug("has space"));

        assert_eq!(level_for_slug("range"), Level::Range);
        assert_eq!(level_for_slug("embassy"), Level::Embassy);
        assert_eq!(level_for_slug("castle"), Level::Castle);
        assert_eq!(level_for_slug("wilderness"), Level::Castle);
        assert_eq!(level_for_slug("river"), Level::Castle);
        assert_eq!(level_for_slug("docks"), Level::Castle);

        let mut custom = fixture(Level::Castle);
        custom.id = "wilderness".into();
        custom
            .validate(Level::Castle)
            .expect("custom slug validates in Castle wire slot");

        let found = discover_maps();
        assert!(found.contains(&"range".to_owned()));
        assert!(found.contains(&"embassy".to_owned()));
        assert!(found.contains(&"castle".to_owned()));
    }
}

/// The Oasis desert night map (#734), from `scripts/make-oasis-map.py`.
#[cfg(test)]
mod oasis_tests {
    use super::*;
    use crate::sim::{Player, STAND_HEIGHT};
    use bevy::math::{vec2, vec3};

    fn oasis() -> (MapFile, Range) {
        let bytes = std::fs::read(bundled("assets/maps/oasis.map.json")).expect("oasis map");
        let file: MapFile = serde_json::from_slice(&bytes).expect("oasis parses");
        assert!(bytes.len() <= MAX_LAYOUT_BYTES);
        let map = serde_json::from_slice::<MapFile>(&bytes)
            .unwrap()
            .to_range(Level::Castle)
            .expect("oasis validates");
        (file, map)
    }

    /// Plan metres east (`u`) and north (`v`) to world `(x, z)`.
    fn plan(u: f32, v: f32) -> (f32, f32) {
        (-v, -u)
    }

    #[test]
    fn oasis_is_listed_and_loads_into_the_custom_map_slot() {
        assert!(bundled_maps().contains("oasis"));
        assert_eq!(level_for_slug("oasis"), Level::Castle);
        let (file, map) = oasis();
        assert_eq!(file.id, "oasis");
        assert_eq!(map.5.terrain.as_ref().unwrap().texture, Texture::Sand);
    }

    #[test]
    fn oasis_mirrors_north_and_south_inside_a_200_m_square() {
        let (file, map) = oasis();
        let key = |s: &SolidData, flip: f32| {
            (
                s.name.clone(),
                (s.pos[0] * flip * 10.).round() as i32,
                (s.pos[1] * 10.).round() as i32,
                (s.pos[2] * 10.).round() as i32,
                s.size.map(|v| (v * 10.).round() as i32),
            )
        };
        let solids: std::collections::HashSet<_> = file.solids.iter().map(|s| key(s, 1.)).collect();
        for s in &file.solids {
            assert!(
                solids.contains(&key(s, -1.)),
                "no mirror twin for {} at {:?}",
                s.name,
                s.pos
            );
        }
        // Invisible walls close the square; nothing playable lies outside it.
        for (x, z) in [(-99.5, 0.), (99.5, 0.), (0., -99.5), (0., 99.5), (0., -60.)] {
            let feet = vec3(x, map.surface_height(x, z).unwrap(), z);
            assert!(map.fits(feet, STAND_HEIGHT), "{feet}");
        }
        for (x, z) in [(-101f32, 0f32), (101., 0.), (0., -101.), (0., 101.)] {
            let inside = vec3(x.clamp(-99.5, 99.5), 30., z.clamp(-99.5, 99.5));
            let out = vec3(x, 30., z) - inside;
            assert!(
                map.ray(inside, out.normalize(), out.length() + 0.1)
                    .is_some(),
                "the edge at ({x}, {z}) is open"
            );
        }
        let terrain = map.5.terrain.as_ref().unwrap();
        for (x, z) in [(10., 40.), (-33., 71.), (55., -20.), (-80., -95.)] {
            let (a, _) = terrain.sample(x, z).unwrap();
            let (b, _) = terrain.sample(-x, z).unwrap();
            assert!(
                (a - b).abs() < 0.02,
                "terrain is not mirrored at ({x}, {z}): {a} vs {b}"
            );
        }
    }

    #[test]
    fn oasis_spawns_face_each_other_from_north_and_south_on_level_sand() {
        let (file, map) = oasis();
        assert_eq!(file.spawns.len(), 4);
        for s in &file.spawns {
            let [x, z] = s.pos;
            assert!((x.abs() - 86.).abs() < 0.01, "{x}");
            // Facing the enemy spawn: north (Gold, -X) looks along +X.
            let facing = vec3(-s.yaw.sin(), 0., -s.yaw.cos());
            assert!(facing.x * -x.signum() > 0.99, "{s:?}");
            let y = map.surface_height(x, z).unwrap();
            assert!(y.abs() < 0.05, "spawn on a slope: {y}");
            assert!(map.fits(vec3(x, y, z), STAND_HEIGHT));
        }
    }

    #[test]
    fn oasis_lanes_have_open_slopes_low_and_medium_dunes_and_a_wadeable_pool() {
        let (file, map) = oasis();
        let terrain = map.5.terrain.as_ref().unwrap();
        let ground = |u: f32, v: f32| {
            let (x, z) = plan(u, v);
            terrain.sample(x, z).unwrap().0
        };
        let max_in = |u0: f32, u1: f32, v0: f32, v1: f32| {
            let mut top = f32::MIN;
            for i in 0..=40 {
                for j in 0..=40 {
                    let u = u0 + (u1 - u0) * i as f32 / 40.;
                    let v = v0 + (v1 - v0) * j as f32 / 40.;
                    top = top.max(ground(u, v));
                }
            }
            top
        };
        // The open desert rolls 1-4 m, with almost no cover.
        let desert = max_in(-95., -45., -60., 60.);
        assert!((1.0..=4.0).contains(&desert), "open desert {desert}");
        let cover = file
            .solids
            .iter()
            .filter(|s| !s.collision_only && s.pos[2] > 45. && s.pos[0].abs() < 95.)
            .count();
        assert!(cover <= 8, "the open desert has {cover} solids");
        // Low dunes of 3-4 m beside the ruins, medium dunes of 5-7 m east of the town.
        let low = max_in(-38., -26., 12., 42.);
        assert!((3.0..=4.0).contains(&low), "low dune {low}");
        let medium = max_in(70., 98., 25., 70.);
        assert!((5.0..=7.0).contains(&medium), "medium dune {medium}");
        // The oasis: a shallow pool to wade, at half pace, below a water surface.
        let (x, z) = plan(29., 0.);
        let floor = map.surface_height(x, z).unwrap();
        assert!((floor + 0.6).abs() < 0.05, "pool floor {floor}");
        assert_eq!(map.ground_surface(vec3(x, floor, z)), Some("water"));
        let surface = file
            .decorations
            .iter()
            .find(|d| d.material.texture == Some(Texture::Pool))
            .expect("water surface");
        let depth = surface.pos[1] - floor;
        assert!((0.3..0.6).contains(&depth), "wading depth {depth}");
        let wade = |feet: Vec3| {
            let mut p = Player {
                feet,
                ..Default::default()
            };
            for _ in 0..48 {
                p.walk(&map, vec2(1., 0.), false, crate::net::DT);
            }
            vec2(p.speed.x, p.speed.z).length()
        };
        let (dx, dz) = plan(29., 62.);
        let dry = wade(vec3(dx, map.surface_height(dx, dz).unwrap(), dz));
        let wet = wade(vec3(x, floor, z));
        assert!(
            (wet - dry * crate::sim::WADE_PACE).abs() < 0.05,
            "{wet} vs {dry}"
        );
        // Reeds and palms line the shore; the village has lit doorways.
        assert!(
            file.scenery
                .iter()
                .filter(|s| s.name == "tall_grass")
                .count()
                >= 60
        );
        assert!(file.solids.iter().filter(|s| s.name == "trunk").count() >= 10);
        assert!(file.lights.len() >= 5);
    }

    #[test]
    fn the_oasis_tower_has_one_ladder_up_to_a_lookout_above_the_dunes() {
        let (_, map) = oasis();
        let ladders = &map.5.ladders;
        assert_eq!(ladders.len(), 1);
        let ladder = ladders[0];
        let roof = ladder.base.y + ladder.height;
        let top = vec3(
            ladder.base.x - ladder.normal.x * 0.85,
            roof + 0.02,
            ladder.base.z - ladder.normal.y * 0.85,
        );
        let deck = map.surface_height(top.x, top.z).unwrap();
        assert!(
            (deck - roof).abs() < 0.05,
            "deck {deck} vs ladder top {roof}"
        );
        assert!(map.fits(top, STAND_HEIGHT), "no room to step off at {top}");
        assert!(roof > 7.5, "the lookout clears the 5-7 m dunes");
        // Climb it.
        let mut p = Player {
            feet: ladder.base + vec3(ladder.normal.x, 0., ladder.normal.y) * 0.45,
            yaw: (ladder.normal.x).atan2(ladder.normal.y),
            ..Default::default()
        };
        for _ in 0..(6. / crate::net::DT) as usize {
            p.walk(&map, vec2(0., -1.), false, crate::net::DT);
        }
        assert!(p.feet.y > roof - 0.1, "climbed only to {:?}", p.feet);
    }

    #[test]
    fn house_floors_stand_clear_of_the_sand_so_it_never_shows_through() {
        // #868: a floor flush with the levelled sand z-fought it, so patches
        // of desert broke up the tiled floor inside every house.
        let (file, map) = oasis();
        let terrain = map.5.terrain.as_ref().unwrap();
        let floors: Vec<_> = file.solids.iter().filter(|s| s.name == "floor").collect();
        assert_eq!(floors.len(), 6, "three houses a side");
        for s in floors {
            let top = s.pos[1] + s.size[1] / 2.;
            // The slab runs under the walls; check the floor players see.
            let (hx, hz) = (s.size[0] / 2. - 0.35, s.size[2] / 2. - 0.35);
            for i in 0..=40 {
                for j in 0..=40 {
                    let x = s.pos[0] - hx + 2. * hx * i as f32 / 40.;
                    let z = s.pos[2] - hz + 2. * hz * j as f32 / 40.;
                    let sand = terrain.sample(x, z).unwrap().0;
                    assert!(
                        top - sand >= 0.02,
                        "sand at {sand} under the floor top {top} at ({x}, {z})"
                    );
                }
            }
            // Players still walk onto the floor and stand up inside.
            let feet = vec3(s.pos[0], top, s.pos[2]);
            assert_eq!(map.ground_surface(feet), Some("floor"), "at {feet}");
            assert!(map.fits(feet, STAND_HEIGHT), "no room at {feet}");
        }
    }

    #[test]
    fn oasis_is_a_clear_moonlit_night() {
        let (file, _) = oasis();
        let env = file.environment.unwrap();
        let [r, g, b] = [16, 8, 0].map(|s| (env.sun_color.unwrap() >> s) & 0xff);
        assert!(b > r && b > g, "moonlight is blue-white");
        let sky = env.sky_tint.unwrap();
        assert!(
            (sky >> 16) & 0xff < 0x20 && sky & 0xff < 0x40,
            "a dark sky shows the stars"
        );
        assert!(env.sun_illuminance.unwrap() < 10_000.);
    }

    #[test]
    fn crumbling_ruin_walls_show_footings_cracks_and_putlog_holes_up_close() {
        // #793: from a few metres the ruins' stepped walls read as blank slabs.
        use bevy::math::{Quat, Vec3};
        let (file, _) = oasis();
        let dark = |d: &Decoration| {
            let c = d.material.color;
            let [r, g, b] = [16, 8, 0].map(|s| ((c >> s) & 0xff) as f32 / 255.);
            0.3 * r + 0.59 * g + 0.11 * b < 0.35
        };
        let ruins: Vec<_> = file
            .solids
            .iter()
            .filter(|s| s.name == "wall" && (s.size[2] - 0.55).abs() < 1e-3)
            .collect();
        assert!(ruins.len() >= 40, "only {} ruin wall segments", ruins.len());
        for s in ruins {
            let rot = Quat::from_array(s.rot);
            let (along, normal) = (rot * Vec3::X, rot * Vec3::Z);
            let centre = Vec3::from_array(s.pos);
            let (bottom, top) = (centre.y - s.size[1] / 2., centre.y + s.size[1] / 2.);
            // Offsets along and across the wall.
            let at = |d: &Decoration| {
                let off = Vec3::from_array(d.pos) - centre;
                (off.dot(along).abs(), off.dot(normal))
            };
            let footing = file.decorations.iter().any(|d| {
                let (a, n) = at(d);
                n.abs() < 0.05
                    && a + s.size[0] / 2. <= d.size[0] / 2. + 0.05
                    && d.material.texture == Some(Texture::Sandstone)
                    && d.pos[1] < bottom + 0.6
            });
            assert!(footing, "no footing along the ruin wall at {:?}", s.pos);
            let within = |d: &Decoration| at(d).0 <= s.size[0] / 2. + 0.05 && d.pos[1] < top;
            let crack = file
                .decorations
                .iter()
                .any(|d| within(d) && dark(d) && (at(d).1.abs() - 0.28).abs() < 0.02);
            assert!(crack, "no crack in the ruin wall at {:?}", s.pos);
            // A tall segment has a putlog hole right through it, so a socket
            // shows on both faces.
            if s.size[1] > 2.15 {
                let hole = file
                    .decorations
                    .iter()
                    .any(|d| within(d) && dark(d) && at(d).1.abs() < 0.05 && d.size[2] > s.size[2]);
                assert!(hole, "no putlog hole through the ruin wall at {:?}", s.pos);
            }
        }
    }
}

/// The Waldau village map (#748), from `scripts/make-waldau-map.py`.
#[cfg(test)]
mod waldau_tests {
    use super::*;
    use crate::sim::{Player, STAND_HEIGHT};
    use bevy::math::{vec2, vec3};

    const LOW: f32 = -3.;
    const MID: f32 = 0.;
    const HIGH: f32 = 4.5;

    fn waldau() -> (MapFile, Range) {
        let bytes = std::fs::read(bundled("assets/maps/waldau.map.json")).expect("waldau map");
        assert!(bytes.len() <= MAX_LAYOUT_BYTES);
        let file: MapFile = serde_json::from_slice(&bytes).expect("waldau parses");
        let map = serde_json::from_slice::<MapFile>(&bytes)
            .unwrap()
            .to_range(Level::Castle)
            .expect("waldau validates");
        (file, map)
    }

    /// Plan metres east (`u`) and north (`v`) to world `(x, z)`.
    fn plan(u: f32, v: f32) -> (f32, f32) {
        (-v, -u)
    }

    fn ground(map: &Range, u: f32, v: f32) -> f32 {
        let (x, z) = plan(u, v);
        map.surface_height(x, z).unwrap()
    }

    /// Walks from plan `(u, v)` towards a plan heading for `seconds` and
    /// returns where the walker ends up.
    fn walk(map: &Range, u: f32, v: f32, heading: (f32, f32), seconds: f32) -> Vec3 {
        let (x, z) = plan(u, v);
        let (dx, dz) = (-heading.1, -heading.0);
        let mut p = Player {
            feet: vec3(x, map.surface_height(x, z).unwrap(), z),
            yaw: (-dx).atan2(-dz),
            ..Default::default()
        };
        for _ in 0..(seconds / crate::net::DT) as usize {
            p.walk(map, vec2(0., -1.), false, crate::net::DT);
        }
        p.feet
    }

    #[test]
    fn waldau_is_listed_and_loads_into_the_custom_map_slot() {
        assert!(bundled_maps().contains("waldau"));
        assert_eq!(level_for_slug("waldau"), Level::Castle);
        let (file, map) = waldau();
        assert_eq!(file.id, "waldau");
        assert_eq!(map.5.terrain.as_ref().unwrap().texture, Texture::Soil);
        assert!(file.signs.iter().all(|s| sign_text_is_valid(&s.text)));
    }

    #[test]
    fn waldau_plays_inside_a_150_m_square_with_a_100_m_backdrop() {
        let (file, map) = waldau();
        for (u, v) in [(-74.5, -20.), (73.5, -12.), (6., -73.5), (6., 74.5)] {
            let (x, z) = plan(u, v);
            let feet = vec3(x, map.surface_height(x, z).unwrap(), z);
            assert!(map.fits(feet, STAND_HEIGHT), "({u}, {v}) at {feet}");
        }
        // Invisible walls close every edge, above the tallest roof.
        for (x, z) in [(-77f32, 10f32), (77., 10.), (10., -77.), (10., 77.)] {
            for y in [0., 20., 40.] {
                let inside = vec3(x.clamp(-74.5, 74.5), y, z.clamp(-74.5, 74.5));
                let out = vec3(x, y, z) - inside;
                assert!(
                    map.ray(inside, out.normalize(), out.length() + 0.1)
                        .is_some(),
                    "the edge at ({x}, {y}, {z}) is open"
                );
            }
        }
        let terrain = file.terrain.as_ref().unwrap();
        let reach = terrain.origin[0].abs().min(terrain.origin[1].abs());
        assert!(reach >= 175., "the backdrop reaches {reach} m");
        // The castle cliffs rise north, the river and lake lie below the town.
        let t = map.5.terrain.as_ref().unwrap();
        let (cx, cz) = plan(0., 110.);
        assert!(t.sample(cx, cz).unwrap().0 > HIGH + 20.);
        let (lx, lz) = plan(0., -120.);
        assert!(t.sample(lx, lz).unwrap().0 < LOW - 3.);
        let (rx, rz) = plan(98., 0.);
        assert!(t.sample(rx, rz).unwrap().0 < LOW - 3.);
    }

    #[test]
    fn defenders_hold_the_upper_courtyard_and_attackers_the_promenade() {
        let (file, map) = waldau();
        assert_eq!(file.spawns.len(), 4);
        for s in &file.spawns {
            let [x, z] = s.pos;
            let y = map.surface_height(x, z).unwrap();
            // North (Gold, -X) on the high tier, south (Blue, +X) on the low.
            let tier = if x < 0. { HIGH } else { LOW };
            assert!((y - tier).abs() < 0.05, "spawn {s:?} at {y}");
            assert!(map.fits(vec3(x, y, z), STAND_HEIGHT));
            // Each spawn faces its way out, never back into its own end,
            // with a clear view of at least 10 m at eye height.
            let facing = vec3(-s.yaw.sin(), 0., -s.yaw.cos());
            assert!(facing.x * -x.signum() > -0.2, "{s:?}");
            let eye = vec3(x, y + 1.6, z);
            let view = map.ray(eye, facing, 10.).map(|h| h.name);
            assert!(view.is_none(), "{s:?} looks into {view:?}");
        }
    }

    #[test]
    fn the_defenders_leave_their_zwinger_west_to_s5_and_north_round_the_well() {
        let (_, map) = waldau();
        // West through the timber gate and down S5 towards the town hall.
        let out = walk(&map, -27., 53., (-1., 0.), 2.);
        assert!(
            -out.z < -32. && (out.y - HIGH).abs() < 0.1,
            "west gate: {out}"
        );
        let s5 = walk(&map, -34., 46., (0., -1.), 4.);
        assert!((s5.y - MID).abs() < 0.1, "S5: {s5}");
        // North past the well, then east towards the gate arch.
        let north = walk(&map, -15., 52., (0., 1.), 2.);
        assert!(-north.x > 55.5, "north exit: {north}");
        // The south wall stops a walker heading for the gate arch.
        let south = walk(&map, -20., 52., (0., -1.), 3.);
        assert!(-south.x > 47.5, "walked through the south wall: {south}");
    }

    #[test]
    fn the_wehrgang_west_ladder_and_the_l1_ladder_reach_the_high_tier() {
        let (_, map) = waldau();
        let top = walk(&map, -8., 26.8, (0., 1.), 4.);
        assert!((top.y - HIGH).abs() < 0.1, "west ladder ended at {top}");
        // L1 climbs from the river lane to the winery terrace, 9 m short
        // of the winery's south door.
        let l1 = walk(&map, 52.4, 1.5, (0., 1.), 5.);
        assert!((l1.y - HIGH).abs() < 0.1 && -l1.x > 4., "L1 ended at {l1}");
        // The R3 ramp's north wall is whole again: no drop into a slot.
        let ramp = walk(&map, 41.5, -1., (0., 1.), 2.);
        assert!(
            -ramp.x < 2. && ramp.y > LOW + 0.5,
            "left the ramp at {ramp}"
        );
        // The cellar passage has a side niche east of the stair foot.
        let (x, z) = plan(58.6, 8.5);
        assert!(map.fits(vec3(x, LOW, z), STAND_HEIGHT));
    }

    #[test]
    fn clocktower_stairs_allow_a_standing_walk_to_the_lookout() {
        let (_, map) = waldau();
        // Start on the ground floor under the lookout. Turn on the landing,
        // climb the second flight, then walk off the stairs onto the deck.
        let mut player = Player {
            feet: vec3(-24.275, 0.03, 8.5),
            ..Default::default()
        };
        for target in [
            vec3(-24.275, 2.1, 12.275),
            vec3(-19.725, HIGH, 12.275),
            vec3(-19.725, HIGH, 10.),
        ] {
            for _ in 0..(3. / crate::net::DT) as usize {
                let delta = target - player.feet;
                player.yaw = (-delta.x).atan2(-delta.z);
                player.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                if player.feet.distance(target) < 0.1 {
                    break;
                }
            }
            assert!(
                player.feet.distance(target) < 0.1,
                "stuck at {} heading to {target}",
                player.feet
            );
        }
    }

    #[test]
    fn winery_stairs_keep_the_walker_grounded_in_both_directions() {
        let (_, map) = waldau();
        // A 30 cm riser used to reset the stride on ascent and turn
        // sprinting down the flight into a fall that injured the player.
        for (start, end, sign) in [(0.7, 13., 1.), (14.5, 2., -1.)] {
            for jog in [false, true] {
                let (x, z) = plan(69., start);
                let mut player = Player {
                    feet: vec3(x, ground(&map, 69., start), z),
                    yaw: sign * std::f32::consts::FRAC_PI_2,
                    jog,
                    ..Default::default()
                };
                for _ in 0..(5. / crate::net::DT) as usize {
                    player.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                    assert_eq!(player.velocity, 0., "jog={jog} at {}", player.feet);
                    if (-player.feet.x - end) * sign >= 0. {
                        break;
                    }
                }
                assert!((-player.feet.x - end) * sign >= 0., "{}", player.feet);
                assert_eq!(player.health.hp, 100);
            }
        }
    }

    #[test]
    fn waldau_has_three_tiers_joined_by_ramps_and_stone_stairs() {
        let (_, map) = waldau();
        // Riverbank and promenade low, market mid, courtyard and winery high.
        for (u, v, tier) in [
            (6., -68., LOW),
            (40., -12., LOW),
            (-50., 20., MID),
            (6., -10., MID),
            (6., 52., HIGH),
            (40., 10., HIGH),
        ] {
            let y = ground(&map, u, v);
            assert!((y - tier).abs() < 0.05, "({u}, {v}) at {y}, not {tier}");
        }
        // Every route climbs or descends to the next tier on foot.
        for (u, v, heading, seconds, tier) in [
            (5., -62., (0., 1.), 8., MID),     // promenade ramp up to the fork
            (-27.5, -47., (0., 1.), 6., MID),  // the L2 ladder up to the town hall
            (-1.75, 39.5, (0., 1.), 3., HIGH), // the north road past its log piles (pass six)
            (-55.5, 34., (0., 1.), 4., HIGH),  // market steps up to the courtyard
            (22., 18., (1., 0.), 4., HIGH),    // fork steps up to the winery
            (69., 0., (0., 1.), 5., HIGH),     // the steep Winery Stairs
            (26.5, -2., (1., 0.), 9., LOW), // the lower road down to the river, past the tithe barn
            (-60., -36., (0., -1.), 9., LOW), // the west lane down to the lake
        ] {
            let end = walk(&map, u, v, heading, seconds);
            assert!(
                (end.y - tier).abs() < 0.1,
                "from ({u}, {v}) towards {heading:?} ended at {end}"
            );
        }
    }

    #[test]
    fn the_west_lane_crest_never_traps_a_walker() {
        // The tilted ramp's end face rises a few centimetres above the lane
        // at its crest. These starts once stopped a walker there.
        let (_, map) = waldau();
        for x in [36.0518, 36.1517, 36.2035, 36.3034, 36.3552] {
            let mut p = Player {
                feet: vec3(x, map.surface_height(x, 60.).unwrap(), 60.),
                yaw: (-1f32).atan2(0.),
                ..Default::default()
            };
            for _ in 0..(9. / crate::net::DT) as usize {
                p.walk(&map, vec2(0., -1.), false, crate::net::DT);
            }
            assert!(
                (p.feet.y - LOW).abs() < 0.1,
                "from x {x} ended at {}",
                p.feet
            );
        }
    }

    #[test]
    fn the_ramp_side_walls_climb_with_the_ramps_over_the_drop() {
        let (file, map) = waldau();
        // Each ramp from its MID head to its LOW foot along one plan axis:
        // (head, foot) on the axis, the other coordinate, the half width,
        // and whether the axis is `u` (#849).
        for (head, foot, across, half, along_u) in [
            (29.8, 48., -2., 3.5, true),    // R3: the lower road down to the river
            (-40.2, -58., 5., 5., false),   // R1: the promenade ramp
            (-40.2, -56., -60., 4., false), // R2: the west lane to the lake
        ] {
            for side in [-1.0f32, 1.] {
                for t in [0.15f32, 0.5, 0.85] {
                    let a = head + (foot - head) * t;
                    let at = |off: f32| {
                        let o = across + side * off;
                        if along_u { plan(a, o) } else { plan(o, a) }
                    };
                    let (x, z) = at(half - 0.5);
                    let surface = map.surface_height(x, z).unwrap();
                    let expect = MID + (LOW - MID) * t;
                    assert!(
                        (surface - expect).abs() < 0.1,
                        "on the ramp at {a}: {surface}"
                    );
                    let (ox, oz) = at(half + 1.);
                    let out = vec3(ox - x, 0., oz - z).normalize();
                    // Shots and walkers over the open side meet the wall.
                    for rise in [0.4, 0.9] {
                        let hit = map.ray(vec3(x, surface + rise, z), out, 1.2);
                        assert!(
                            hit.is_some_and(|h| h.name == "parapet"),
                            "side {side} at {a}, {rise} m up: {hit:?}"
                        );
                    }
                    // And the wall is drawn there, not just collision.
                    let (wx, wz) = at(half + 0.3);
                    let p = vec3(wx, surface + 0.7, wz);
                    assert!(
                        file.decorations.iter().any(|d| {
                            let local = Quat::from_array(d.rot).inverse() * (p - Vec3::from(d.pos));
                            local.abs().cmple(Vec3::from(d.size) / 2.).all()
                        }),
                        "no wall drawn at side {side}, {a}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_cellar_passage_climbs_from_the_river_lane_into_the_winery() {
        let (file, map) = waldau();
        // A cross wall closes the straight way north under the terrace, but
        // for a shoulder-wide slot along the west lining (pass 7).
        let blocked = walk(&map, 56.4, 1., (0., 1.), 4.);
        assert!(
            (blocked.y - LOW).abs() < 0.1 && -blocked.x < 7.1,
            "ended at {blocked}"
        );
        let slot = walk(&map, 55.5, 1., (0., 1.), 4.);
        assert!(
            -slot.x > 10. && slot.y > LOW - 0.05,
            "the slot is shut: ended at {slot}"
        );
        // The way on is a door east into the vaulted gallery, round its
        // cross wall and back west through the old niche to the stair foot.
        let (dx, dz) = plan(58.1, 6.8);
        assert!(
            file.doors
                .iter()
                .any(|d| vec2(d.hinge[0] - dx, d.hinge[2] - dz).length() < 0.3),
            "no gallery door"
        );
        let (x, z) = plan(60., 5.8);
        let mut player = Player {
            feet: vec3(x, LOW, z),
            ..Default::default()
        };
        for (u, v, y) in [
            (64.5, 5.8, LOW),
            (64.5, 8.6, LOW),
            (56.4, 8.6, LOW),
            (56.4, 18.5, HIGH),
        ] {
            let (x, z) = plan(u, v);
            let target = vec3(x, y, z);
            for _ in 0..(5. / crate::net::DT) as usize {
                let delta = target - player.feet;
                player.yaw = (-delta.x).atan2(-delta.z);
                player.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                if vec2(delta.x, delta.z).length() < 0.15 {
                    break;
                }
            }
            let at = player.feet;
            assert!(
                vec2(at.x - x, at.z - z).length() < 0.3 && (at.y - y).abs() < 0.1,
                "stuck at {at} heading to ({u}, {v})"
            );
        }
        // Defenders on the terrace look down the light shaft into the gallery.
        let (sx, sz) = plan(61., 5.8);
        let shaft = map.ray(vec3(sx, HIGH + 1.6, sz), Vec3::NEG_Y, HIGH - LOW + 2.5);
        assert!(shaft.is_some_and(|h| h.point.y < LOW + 0.1), "{shaft:?}");
        // And back down from the winery floor (the roof is the top surface there).
        let (x, z) = plan(56.4, 22.);
        let mut p = Player {
            feet: vec3(x, HIGH + 0.03, z),
            yaw: (-1f32).atan2(0.),
            ..Default::default()
        };
        for _ in 0..(7. / crate::net::DT) as usize {
            p.walk(&map, vec2(0., -1.), false, crate::net::DT);
        }
        assert!(
            (p.feet.y - LOW).abs() < 0.1 && -p.feet.x < 10.,
            "ended at {}",
            p.feet
        );
    }

    #[test]
    fn the_wehrgang_joins_a_ladder_and_the_clocktower_lookout() {
        let (_, map) = waldau();
        // Up the ladder from the fork onto the gallery over the gate arch.
        let top = walk(&map, 7.5, 26., (0., 1.), 4.);
        assert!((top.y - HIGH).abs() < 0.1, "ended at {top}");
        // Across the plank bridge into the clocktower lookout.
        let lookout = walk(&map, -10., 28.7, (0., -1.), 3.);
        assert!(
            (lookout.y - HIGH).abs() < 0.1 && -lookout.x < 25.,
            "ended at {lookout}"
        );
    }

    #[test]
    fn the_vineyard_wall_has_two_gates_from_the_courtyard() {
        let (_, map) = waldau();
        for u in [33., 41., 49., 56., 64., 72.] {
            let end = walk(&map, u, 52., (0., -1.), 3.);
            assert!(-end.x > 47.9, "walked through the wall at u {u}: {end}");
        }
        // The second gate opens on the headland that crosses the vine rows
        // to the head of the Winery Stairs.
        // (Pass nine: log piles screen the first gate from the yard, so a
        // walker steps round them to it.)
        for (u, v) in [(37.7, 49.6), (44.5, 52.)] {
            let gate = walk(&map, u, v, (0., -1.), 3.);
            assert!(-gate.x < 46., "the gate at u {u} is closed: {gate}");
        }
        let across = walk(&map, 34., 39.2, (1., 0.), 9.);
        assert!(
            -across.z > 58. && (across.y - HIGH).abs() < 0.1,
            "headland ended at {across}"
        );
    }

    #[test]
    fn pass_four_cover_closes_the_long_lines() {
        let (_, map) = waldau();
        let eye = |u: f32, v: f32, floor: f32| {
            let (x, z) = plan(u, v);
            vec3(x, floor + 1.6, z)
        };
        // (from, to): the S5 head into the market and A, the R1 head and
        // foot onto the attacker spawns, the R3 head across the fork to the
        // west gate, the promenade and the river lane end to end.
        for (a, b) in [
            (eye(-32., 45., HIGH), eye(-49., -31., MID)),
            (eye(5., -45., MID), eye(32., -67., LOW)),
            (eye(5., -56., LOW + 1.4), eye(48., -67., LOW)),
            (eye(32., -10., MID), eye(-74., 16., MID)),
            (eye(28., -6., MID), eye(-72., 14., MID)),
            (eye(-16., -60., LOW), eye(72., -70., LOW)),
            (eye(34., -6., LOW), eye(74., -66., LOW)),
        ] {
            let d = b - a;
            assert!(
                map.ray(a, d.normalize(), d.length()).is_some(),
                "{a} sees {b}"
            );
        }
        // The S5 head's alley runs on under the bridging room.
        let s5 = walk(&map, -34., 46., (0., -1.), 6.);
        assert!(
            (s5.y - MID).abs() < 0.1 && -s5.x < 33.,
            "S5 alley ended at {s5}"
        );
        // A log store closes the back alley east of the town hall, so the
        // L2 ladder is the attackers' only way to the hall's south door.
        let alley = walk(&map, -12., -38.8, (-1., 0.), 3.);
        assert!(-alley.z > -17., "walked through the back alley: {alley}");
    }

    #[test]
    fn pass_five_cover_closes_the_sniper_lanes() {
        let (_, map) = waldau();
        let eye = |u: f32, v: f32, floor: f32| {
            let (x, z) = plan(u, v);
            vec3(x, floor + 1.6, z)
        };
        // (from, to): the NW plateau into the town hall square, the
        // defenders' courtyard down the east street, the S5 foot through
        // the Schranne, the north courtyard under the Wehrgang to the fork,
        // the terrace along the tier edge to the west street, and the
        // market's diagonal from the town hall's east side.
        for (a, b) in [
            (eye(-71., 51., HIGH), eye(-22., -18., MID)),
            (eye(-74., 54., HIGH), eye(-14., -26., MID)),
            (eye(24., 49., HIGH), eye(30., -21., MID)),
            (eye(-34.5, 36., MID), eye(-27., -36., MID)),
            (eye(6., 74., HIGH), eye(-6., -36., MID)),
            (eye(36., 44., HIGH), eye(-72., 39., MID)),
            (eye(-12., -24., MID), eye(-66., 14., MID)),
        ] {
            let d = b - a;
            assert!(
                map.ray(a, d.normalize(), d.length()).is_some(),
                "{a} sees {b}"
            );
        }
        // The bearer under the Wehrgang still clears a standing walker on the R4 ramp.
        let ramp = walk(&map, 0., 24., (0., 1.), 4.);
        assert!(-ramp.x > 33., "stopped under the Wehrgang at {ramp}");
    }

    #[test]
    fn pass_five_opens_lofts_a_cellar_hatch_and_a_winery_side_door() {
        let (file, map) = waldau();
        // Three houses open a loft over a lane: a ladder from the room up
        // onto the boards, 3.9 m over the floor.
        for (u, v, tier) in [(19., -20., MID), (-44., 32., MID), (37., -27., LOW)] {
            let (hx, hz) = plan(u, v);
            let ladder = file
                .ladders
                .iter()
                .find(|l| {
                    vec2(l.pos[0] - hx, l.pos[2] - hz).length() < 9.
                        && (l.height - 3.9).abs() < 0.05
                })
                .unwrap_or_else(|| panic!("no loft ladder at ({u}, {v})"));
            let n = vec2(ladder.normal[0], ladder.normal[1]);
            let mut p = Player {
                feet: vec3(
                    ladder.pos[0] + n.x * 0.45,
                    tier + 0.03,
                    ladder.pos[2] + n.y * 0.45,
                ),
                yaw: n.x.atan2(n.y),
                ..Default::default()
            };
            for _ in 0..(4. / crate::net::DT) as usize {
                p.walk(&map, vec2(0., -1.), false, crate::net::DT);
            }
            assert!(
                (p.feet.y - (tier + 3.9)).abs() < 0.1,
                "loft at ({u}, {v}) ended at {}",
                p.feet
            );
            assert!(
                map.fits(p.feet, STAND_HEIGHT),
                "no headroom on the loft at ({u}, {v})"
            );
        }
        // The cellar gallery's light shaft is a hatch: from the step under
        // it a ladder climbs onto the terrace.
        let (x, z) = plan(61., 6.4);
        let mut p = Player {
            feet: vec3(x, LOW + 0.33, z),
            yaw: (1f32).atan2(0.),
            ..Default::default()
        };
        for _ in 0..(5. / crate::net::DT) as usize {
            p.walk(&map, vec2(0., -1.), false, crate::net::DT);
        }
        assert!(
            p.feet.y > HIGH - 0.05 && -p.feet.x > 7.,
            "shaft ladder ended at {}",
            p.feet
        );
        // From the hatch the winery's new east doorway is a short walk.
        let door = walk(&map, 61., 21., (-1., 0.), 3.);
        assert!(
            -door.z < 56.5 && door.y > HIGH - 0.1,
            "the east doorway is closed: {door}"
        );
        // The laid-up boats stand no higher than a crouching man. (Pass nine
        // left one stack; crates and a boathouse took the other two places.)
        for (u, v) in [(48., -26.)] {
            let (bx, bz) = plan(u, v);
            let hull: Vec<_> = file
                .solids
                .iter()
                .filter(|s| {
                    vec2(s.pos[0] - bx, s.pos[2] - bz).length() < 2.6 && s.pos[1] < LOW + 2.
                })
                .collect();
            assert!(hull.len() >= 3, "{} boat solids at ({u}, {v})", hull.len());
            for s in hull {
                let top = s.pos[1] + s.size[1] / 2.;
                assert!(top <= LOW + 1.76, "boat top {top} at ({u}, {v})");
            }
        }
    }

    #[test]
    fn pass_six_screens_the_spawns_and_shortens_the_diagonals() {
        let (_, map) = waldau();
        let eye = |u: f32, v: f32, floor: f32| {
            let (x, z) = plan(u, v);
            vec3(x, floor + 1.6, z)
        };
        let sees = |a: Vec3, b: Vec3| {
            let d = b - a;
            map.ray(a, d.normalize(), d.length()).is_none()
        };
        // (from, to): the far courtyard and the vineyard into the
        // defenders' spawn, the east spawn up R1 into the mid tier, the river
        // lane down onto the spawn quay, the Wehrgang's courtyard down R4 to
        // the fork, the west street and the market diagonals, the promenade.
        for (a, b) in [
            (eye(72., 74., HIGH), eye(-28., 52., HIGH)),
            (eye(30., 71., HIGH), eye(-28., 50., HIGH)),
            (eye(53., -72., LOW), eye(-16., -39., MID)),
            (eye(45., 3., LOW), eye(40., -69., LOW)),
            (eye(0., 60., HIGH), eye(0., 1., MID)),
            (eye(0., 67., HIGH), eye(0., 5., MID)),
            (eye(-52., 39., MID), eye(-58., -42., MID)),
            (eye(-45., 35., MID), eye(-55., -35., MID)),
            (eye(-17., -18., MID), eye(-69., 39., MID)),
            (eye(0., -25., MID), eye(-65., -5., MID)),
            (eye(38., -51., LOW), eye(-38., -71., LOW)),
        ] {
            assert!(!sees(a, b), "{a} sees {b}");
        }
        // Two log piles kink the R4 ramp: each closes half its width, and
        // the climber weaves between them onto the high tier.
        let blocked = walk(&map, 1.75, 39.5, (0., 1.), 3.);
        assert!(
            -blocked.x < 42.,
            "walked through the upper log pile: {blocked}"
        );
        let past_low = walk(&map, 1.75, 14., (0., 1.), 8.);
        assert!(
            -past_low.x > 39. && past_low.y < HIGH,
            "the lower log pile closes the ramp: {past_low}"
        );
        let top = walk(&map, -1.75, 39.5, (0., 1.), 3.);
        assert!(
            top.y > HIGH - 0.05 && -top.x > 44.5,
            "the ramp's west half ends at {top}"
        );
    }

    #[test]
    fn pass_seven_breaks_the_back_band_and_kinks_the_fork() {
        let (file, map) = waldau();
        let eye = |u: f32, v: f32, floor: f32| {
            let (x, z) = plan(u, v);
            vec3(x, floor + 1.6, z)
        };
        // (from, to): the courtyard's back band end to end (was 136 m) and
        // its longest remaining diagonals.
        for (a, b) in [
            (eye(-62., 64., HIGH), eye(74., 70., HIGH)),
            (eye(-62., 66., HIGH), eye(72., 70., HIGH)),
            (eye(40., 62., HIGH), eye(-62., 68., HIGH)),
            (eye(8., 64., HIGH), eye(-62., 68., HIGH)),
            (eye(14., 68., HIGH), eye(74., 72., HIGH)),
        ] {
            let d = b - a;
            assert!(
                map.ray(a, d.normalize(), d.length()).is_some(),
                "{a} sees {b}"
            );
        }
        // The fork kink: a log wall closes the street's east side, then a
        // second one its west side; each lane stays open.
        let east = walk(&map, 8., -30., (0., 1.), 3.);
        assert!(-east.x < -23.5, "walked through the log store: {east}");
        let west = walk(&map, 0., -30., (0., 1.), 4.);
        assert!(
            -west.x > -22. && -west.x < -17.5,
            "the west lane ends at {west}"
        );
        let through = walk(&map, 10., -21., (0., 1.), 3.);
        assert!(
            -through.x > -13.,
            "the east lane into the fork is shut: {through}"
        );
        // Crouch-high cover off the L1 ladder's head, but (pass 8) pulled
        // back so a climber tops out in the open: none closer than 6 m.
        let (lx, lz) = plan(52.4, 4.5);
        let low_cover: Vec<f32> = file
            .solids
            .iter()
            .filter(|s| {
                let top = s.pos[1] + s.size[1] / 2.;
                s.name == "wood" && s.pos[1] > HIGH && top < HIGH + 1.2
            })
            .map(|s| vec2(s.pos[0] - lx, s.pos[2] - lz).length())
            .collect();
        let nearest = low_cover.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(
            (6. ..7.5).contains(&nearest),
            "the nearest low cover is {nearest} m from the L1 head"
        );
    }

    #[test]
    fn pass_eight_opens_two_lanes_and_breaks_the_long_ones() {
        let (file, map) = waldau();
        let eye = |u: f32, v: f32, floor: f32| {
            let (x, z) = plan(u, v);
            vec3(x, floor + 1.6, z)
        };
        let sees = |a: Vec3, b: Vec3| {
            let d = b - a;
            map.ray(a, d.normalize(), d.length()).is_none()
        };
        // (from, to): the courtyard's south edge to the west houses (93 and
        // 115 m), the courtyard edge down over S5 (84 m), the market
        // diagonal (71 m), the east street (80 m) and the terrace down the
        // Winery Stairs into the river lane (75 m).
        for (a, b) in [
            (eye(38., 49., HIGH), eye(-55., 45., HIGH)),
            (eye(60., 50., HIGH), eye(-55., 45., HIGH)),
            (eye(12., 45., HIGH), eye(-72., 39., MID)),
            (eye(-32., 39., MID), eye(-52., -29., MID)),
            (eye(25., 40., MID), eye(30., -40., MID)),
            (eye(70., 20., HIGH), eye(72., -55., LOW)),
        ] {
            assert!(!sees(a, b), "{a} sees {b}");
        }
        // Two deliberate mid-tier lanes stay open: from the R1 head up the
        // fork street over its waist-high cover, and from the square at the
        // town hall's west door into the hall to its bar. (Pass nine: the
        // dresser behind the bar ends the second lane there; it no longer
        // runs on through the east door down the A street.) From the L2
        // ladder's ledge a keyhole looks through the hall's glass and out
        // of its west door into the same square.
        assert!(
            !sees(eye(-50., -24., MID), eye(-3., -22., MID)),
            "the A lane runs down the A street"
        );
        for (a, b) in [
            (eye(6., -40., MID), eye(6., 11., MID)),
            (eye(-50., -24., MID), eye(-28., -23.6, MID)),
            (eye(-30., -40., MID), eye(-48., -16., MID)),
        ] {
            let d = b - a;
            let hit = map.ray(a, d.normalize(), d.length()).map(|h| h.name);
            assert!(
                matches!(hit, None | Some("door" | "window")),
                "{a} no longer sees {b}: {hit:?}"
            );
        }
        // The fork's two log walls are waist-high: they stop a walker, not a look.
        for (u, v) in [(5.95, -23.), (2.2, -17.3)] {
            let (x, z) = plan(u, v);
            let pile = file
                .solids
                .iter()
                .find(|s| s.name == "wood" && vec2(s.pos[0] - x, s.pos[2] - z).length() < 0.1)
                .unwrap_or_else(|| panic!("no log wall at ({u}, {v})"));
            assert!(
                pile.pos[1] + pile.size[1] / 2. < MID + 1.1,
                "the log wall at ({u}, {v}) is head-high"
            );
        }
        // The east street kinks: neither side walks straight through, but a
        // walker weaves west of the stand, east past the log stack and on.
        let east = walk(&map, 29.5, 2., (0., 1.), 3.);
        assert!(-east.x < 5.5, "walked through the stand: {east}");
        let west = walk(&map, 27.4, 2., (0., 1.), 3.);
        assert!(
            -west.x > 8. && -west.x < 9.2,
            "the west side ends at {west}"
        );
        let across = walk(&map, 27.4, 8.5, (1., 0.), 1.);
        assert!(-across.z > 29., "the kink is shut: {across}");
        let on = walk(&map, 29.4, 8.5, (0., 1.), 2.);
        assert!(
            -on.x > 13.,
            "the east side past the log stack is shut: {on}"
        );
        // The Wehrgang's second exit: off the deck by the tower's east
        // corner, onto the log pile and down into the north street.
        let drop = walk(&map, 6.5, 29.0, (0., 1.), 3.);
        assert!(
            (drop.y - MID).abs() < 0.1 && -drop.x > 31.,
            "the Wehrgang drop ended at {drop}"
        );
    }

    /// Pass nine: every standing eye on a coarse grid against every other.
    /// Doors and windows count as open, so a line through a doorway is a
    /// line. Each pair of tiers keeps its longest clear line under a cap.
    #[test]
    fn pass_nine_caps_every_clear_line_by_tier() {
        let (_, map) = waldau();
        let tiers = [LOW, MID, HIGH];
        let mut eyes = Vec::new();
        for i in 0..30 {
            for j in 0..30 {
                let (u, v) = (-72.5 + 5. * i as f32, -72.5 + 5. * j as f32);
                let (x, z) = plan(u, v);
                let Some(y) = map.surface_height(x, z) else {
                    continue;
                };
                let Some(t) = tiers.iter().position(|t| (y - t).abs() < 0.05) else {
                    continue;
                };
                if map.fits(vec3(x, y, z), STAND_HEIGHT) {
                    eyes.push((t, u, v, vec3(x, y + 1.6, z)));
                }
            }
        }
        assert!(eyes.len() > 300, "only {} eyes", eyes.len());
        let clear = |a: Vec3, b: Vec3| {
            let mut o = a;
            loop {
                let d = b - o;
                let len = d.length();
                if len < 0.5 {
                    return true;
                }
                let dir = d / len;
                match map.ray(o, dir, len - 0.25) {
                    None => return true,
                    Some(h) if matches!(h.name, "door" | "window") => o = h.point + dir * 0.3,
                    Some(_) => return false,
                }
            }
        };
        let mut longest = [[(0f32, (0f32, 0f32), (0f32, 0f32)); 3]; 3];
        for (n, &(ta, ua, va, a)) in eyes.iter().enumerate() {
            for &(tb, ub, vb, b) in &eyes[n + 1..] {
                let (lo, hi) = (ta.min(tb), ta.max(tb));
                let d = a.distance(b);
                if d > longest[lo][hi].0 && clear(a, b) {
                    longest[lo][hi] = (d, (ua, va), (ub, vb));
                }
            }
        }
        // Caps in metres for (low, mid, high) pairs: a coarse guard over the
        // 3 m walker-reachable scan (tmp/waldau/r9/scan.py), whose targets
        // are ~55 m on the mid tier, ~60 m on the high tier and ~45 m from
        // high to mid outside the deliberate lanes; the caps stop a change
        // from opening a line longer than today's. The R1 lane (51 m) fits.
        // The promenade runs 150 m along the lake, so low-low stays long.
        let caps = [[82., 66., 68.], [0., 62., 54.], [0., 0., 70.]];
        for lo in 0..3 {
            for hi in lo..3 {
                let (d, a, b) = longest[lo][hi];
                println!("tiers {lo}-{hi}: {d:.1} m {a:?} -> {b:?}");
                assert!(
                    d <= caps[lo][hi],
                    "tiers {lo}-{hi}: {d:.1} m clear from {a:?} to {b:?}"
                );
            }
        }
    }

    #[test]
    fn the_winery_stairs_are_the_steep_shortcut() {
        let (file, _) = waldau();
        // Find the longest single flight: its steps rise 0.3 m on 0.32 m treads.
        let stairs: Vec<_> = file
            .solids
            .iter()
            .filter(|s| s.name == "stair" && s.pos[2] < -60. && s.pos[2] > -78.)
            .collect();
        assert!(stairs.len() >= 25, "{} steps", stairs.len());
        let mut tops: Vec<f32> = stairs.iter().map(|s| s.pos[1] + s.size[1] / 2.).collect();
        tops.sort_by(f32::total_cmp);
        assert!((tops[0] - (LOW + 0.3)).abs() < 0.01);
        assert!((tops[tops.len() - 1] - HIGH).abs() < 0.01);
        for pair in tops.windows(2) {
            assert!(pair[1] - pair[0] <= crate::sim::MAX_STEP_UP);
        }
    }

    #[test]
    fn no_more_than_five_buildings_open_and_the_rest_are_roofed_blocks() {
        let (file, map) = waldau();
        assert!(file.doors.len() <= MAX_DOORS && file.windows.len() <= MAX_WINDOWS);
        // Group doors that share a building: they lie within 16 m of each other.
        let mut buildings: Vec<Vec<[f32; 3]>> = vec![];
        for d in &file.doors {
            let near = buildings.iter_mut().find(|b| {
                b.iter()
                    .any(|h| vec2(h[0] - d.hinge[0], h[2] - d.hinge[2]).length() < 16.)
            });
            match near {
                Some(b) => b.push(d.hinge),
                None => buildings.push(vec![d.hinge]),
            }
        }
        assert_eq!(buildings.len(), 5, "{buildings:?}");
        // Each enterable building has a wooden floor behind its doors.
        for (u, v, tier) in [
            (-33., -24., MID),
            (50., 24., HIGH),
            (-8., 22., MID),
            (56., -14., LOW),
            (-66., 24., MID),
        ] {
            let (x, z) = plan(u, v);
            // Floors stand 3 cm proud of the street outside.
            let feet = vec3(x, tier + 0.03, z);
            assert_eq!(map.ground_surface(feet), Some("wood"), "({u}, {v})");
            assert!(map.fits(feet, STAND_HEIGHT), "no room inside at ({u}, {v})");
        }
        // Solid houses: a closed body and a pitched roof over it.
        let roofs = file.solids.iter().filter(|s| s.name == "roof").count();
        assert!(roofs >= 25, "{roofs} roofs");
        let (x, z) = plan(-68., 2.);
        assert!(!map.fits(vec3(x, MID + 0.5, z), STAND_HEIGHT));
    }

    #[test]
    fn streets_steps_and_floors_sound_different() {
        let (_, map) = waldau();
        for (u, v, y, surface) in [
            (-50., 20., MID, "cobble"),
            (6., -68., LOW, "cobble"),
            (69., 6., LOW + 0.3 * 7., "stair"),
            (-33., -24., MID, "wood"),
        ] {
            let (x, z) = plan(u, v);
            let feet = vec3(x, map.surface_height(x, z).unwrap_or(y).min(y + 0.1), z);
            assert_eq!(map.ground_surface(feet), Some(surface), "({u}, {v})");
        }
    }

    #[test]
    fn waldau_has_a_market_fountain_and_a_daylit_sky() {
        let (file, _) = waldau();
        let (mx, mz) = plan(-47., 2.);
        assert!(file.fountains.iter().any(|f| {
            vec2(f.surface[0] - mx, f.surface[2] - mz).length() < 1. && f.jets.len() >= 4
        }));
        // Daylight follows the server's time of day: the map only adds haze.
        let env = file.environment.unwrap();
        assert!(env.sun_illuminance.is_none() && env.ambient_brightness.is_none());
        assert!(env.fog_end.unwrap() > 500.);
        let trees = file
            .scenery
            .iter()
            .filter(|s| matches!(s.name.as_str(), "fir" | "pine" | "birch"))
            .count();
        assert!(trees >= 200, "{trees} trees");
        assert!(file.models.len() >= 100, "vineyard rows");
    }
}

/// The overgrown temple garden (#750), from `scripts/make-temple-map.py`.
#[cfg(test)]
mod temple_tests {
    use super::*;
    use crate::sim::{Player, STAND_HEIGHT};
    use bevy::math::{Quat, Vec3, vec2, vec3};

    const DECK_TOP: f32 = 2.03;

    fn temple() -> (MapFile, Range) {
        let bytes = std::fs::read(bundled("assets/maps/temple.map.json")).expect("temple map");
        assert!(bytes.len() <= MAX_LAYOUT_BYTES);
        let file: MapFile = serde_json::from_slice(&bytes).expect("temple parses");
        let map = serde_json::from_slice::<MapFile>(&bytes)
            .unwrap()
            .to_range(Level::Castle)
            .expect("temple validates");
        (file, map)
    }

    /// Plan metres east (`u`) and north (`v`) to world `(x, z)`.
    fn plan(u: f32, v: f32) -> (f32, f32) {
        (-v, -u)
    }

    /// The stream's centre line, as the generator draws it.
    fn stream_u(v: f32) -> f32 {
        -50. + 5. * (v / 16.).cos() + 2.5 * (v / 6.5).cos()
    }

    /// The ground under plan `(u, v)`, below anything higher than `below`.
    fn ground(map: &Range, u: f32, v: f32, below: f32) -> f32 {
        let (x, z) = plan(u, v);
        map.ray(vec3(x, below, z), Vec3::NEG_Y, 50.)
            .unwrap()
            .point
            .y
    }

    /// Walks from plan `(u, v)` towards a plan heading for `seconds` and
    /// returns where the walker ends up.
    fn walk(map: &Range, u: f32, v: f32, heading: (f32, f32), seconds: f32) -> Vec3 {
        let (x, z) = plan(u, v);
        let (dx, dz) = (-heading.1, -heading.0);
        let mut p = Player {
            feet: vec3(x, ground(map, u, v, 3.), z),
            yaw: (-dx).atan2(-dz),
            ..Default::default()
        };
        for _ in 0..(seconds / crate::net::DT) as usize {
            p.walk(map, vec2(0., -1.), false, crate::net::DT);
        }
        p.feet
    }

    /// A level ray at plan `(u, v)` towards `heading`, `y` above the ground.
    fn shot(
        map: &Range,
        u: f32,
        v: f32,
        y: f32,
        heading: (f32, f32),
        reach: f32,
    ) -> Option<&'static str> {
        let (x, z) = plan(u, v);
        let dir = vec3(-heading.1, 0., -heading.0).normalize();
        map.ray(vec3(x, y, z), dir, reach).map(|h| h.name)
    }

    #[test]
    fn temple_is_listed_and_loads_into_the_custom_map_slot() {
        assert!(bundled_maps().contains("temple"));
        assert_eq!(level_for_slug("temple"), Level::Castle);
        let (file, map) = temple();
        assert_eq!(file.id, "temple");
        assert_eq!(map.5.terrain.as_ref().unwrap().texture, Texture::Soil);
    }

    #[test]
    fn the_garden_plays_inside_a_150_m_square_in_a_100_m_mountain_valley() {
        let (file, map) = temple();
        for (u, v) in [(-74.5, -30.), (74.5, 30.), (20., -74.5), (-20., 74.5)] {
            let (x, z) = plan(u, v);
            let feet = vec3(x, ground(&map, u, v, 20.), z);
            assert!(map.fits(feet, STAND_HEIGHT), "({u}, {v}) at {feet}");
        }
        // Invisible banks close every edge behind the bamboo thickets.
        for (x, z) in [(-77f32, 10f32), (77., 10.), (10., -77.), (10., 77.)] {
            for y in [1., 15., 30.] {
                let inside = vec3(x.clamp(-74.5, 74.5), y, z.clamp(-74.5, 74.5));
                let out = vec3(x, y, z) - inside;
                assert!(
                    map.ray(inside, out.normalize(), out.length() + 0.1)
                        .is_some(),
                    "the edge at ({x}, {y}, {z}) is open"
                );
            }
        }
        let t = map.5.terrain.as_ref().unwrap();
        let reach = t.origin[0].abs().min(t.origin[1].abs());
        assert!(reach >= 175., "the backdrop reaches {reach} m");
        // Steep embankments just outside, mountains beyond.
        for (u, v) in [(0., 84.), (84., 0.), (0., -84.), (-84., 30.)] {
            let (x, z) = plan(u, v);
            assert!(t.sample(x, z).unwrap().0 > 5., "embankment at ({u}, {v})");
        }
        for (u, v) in [(30., 160.), (160., -40.), (40., -165.), (-165., 60.)] {
            let (x, z) = plan(u, v);
            assert!(t.sample(x, z).unwrap().0 > 35., "mountain at ({u}, {v})");
        }
        // Distant pagodas: tall towers well outside the bounds.
        let pagodas = file
            .models
            .iter()
            .filter(|m| matches!(m.name, Model::Pagoda5 | Model::Pagoda3))
            .filter(|m| m.pos[0].abs().max(m.pos[2].abs()) > 100.)
            .count();
        assert!(pagodas >= 4, "{pagodas} pagodas");
    }

    /// #842: each distant pagoda is a detailed model whose stone podium
    /// stands on a level terrace, its foundation buried in the ground, and
    /// no tree grows through it.
    #[test]
    fn temple_pagodas_stand_on_level_terraces() {
        let (file, map) = temple();
        let t = map.5.terrain.as_ref().unwrap();
        let pagodas: Vec<_> = file
            .models
            .iter()
            .filter(|m| matches!(m.name, Model::Pagoda5 | Model::Pagoda3))
            // The defenders' landmark behind the north court sits on the
            // hillside, not on a ridge terrace.
            .filter(|m| m.pos[0].abs().max(m.pos[2].abs()) > 100.)
            .collect();
        assert_eq!(pagodas.len(), 6);
        for name in [Model::Pagoda5, Model::Pagoda3] {
            let raw = std::fs::read(bundled(Path::new("assets").join(name.file()))).unwrap();
            let len = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
            let doc: serde_json::Value = serde_json::from_slice(&raw[20..20 + len]).unwrap();
            let accessor = |i: &serde_json::Value| &doc["accessors"][i.as_u64().unwrap() as usize];
            let (mut low, mut high, mut triangles) = (f64::MAX, f64::MIN, 0);
            for mesh in doc["meshes"].as_array().unwrap() {
                for part in mesh["primitives"].as_array().unwrap() {
                    let position = accessor(&part["attributes"]["POSITION"]);
                    low = low.min(position["min"][1].as_f64().unwrap());
                    high = high.max(position["max"][1].as_f64().unwrap());
                    triangles += accessor(&part["indices"])["count"].as_u64().unwrap() / 3;
                    assert!(
                        part["attributes"]["COLOR_0"].is_u64(),
                        "{name:?} is vertex coloured"
                    );
                }
            }
            // The foundation reaches well below the terrace, and the spire
            // rises far above it; the model is detailed but stays cheap.
            assert!(low < -2., "{name:?} foundation bottom {low}");
            assert!(high > 15., "{name:?} top {high}");
            assert!(
                (5_000..40_000).contains(&triangles),
                "{name:?} {triangles} triangles"
            );
        }
        for pagoda in &pagodas {
            let [x, y, z] = pagoda.pos;
            let s = pagoda.scale[0];
            // The podium, its steps and the lanterns (7.5 m at scale 1, on
            // any side) stand on level ground at the model's origin.
            let reach = 7.5 * s;
            for i in 0..=8 {
                for j in 0..=8 {
                    let (dx, dz) = (reach * (i as f32 / 4. - 1.), reach * (j as f32 / 4. - 1.));
                    let ground = t.sample(x + dx, z + dz).unwrap().0;
                    assert!(
                        (ground - y).abs() < 0.05,
                        "pagoda at ({x}, {z}): ground {ground} at ({dx}, {dz}), terrace {y}"
                    );
                }
            }
            for tree in &file.scenery {
                let d = (tree.pos[0] - x).abs().max((tree.pos[2] - z).abs());
                assert!(
                    d > reach + 1.,
                    "a {} grows through the pagoda at ({x}, {z})",
                    tree.name
                );
            }
        }
    }

    #[test]
    fn temple_cherries_grow_from_one_bundled_wood_model_not_stiff_cylinders() {
        let (file, _) = temple();
        let wood = file
            .models
            .iter()
            .find(|m| m.name == Model::CherryWood)
            .expect("cherry wood");
        assert_eq!((wood.pos, wood.scale), ([0.; 3], [1.; 3]));
        assert!(bundled(Path::new("assets").join(wood.name.file())).is_file());
        // The straight, flat-ended bark cylinders of the near cherries are
        // gone (#841); only the far slope trees keep their simple limbs.
        let stiff = file
            .decorations
            .iter()
            .filter(|d| d.material.color == 0x7B7062 && d.pos[0].abs().max(d.pos[2].abs()) < 90.)
            .count();
        assert_eq!(stiff, 0, "{stiff} cylinder limbs in the playable area");
        // The trunks still stop bullets where they stand.
        let trunks = file.solids.iter().filter(|s| s.name == "trunk").count();
        assert!(trunks >= 16, "{trunks} trunks");
        // The budget it frees leaves room under the decoration cap, which
        // also carries the coursed ruins, the lane cover and the vision
        // blockers, the deck screens, the perches, the shrine room, the lane
        // walls, the stream weirs (including the compound walls' weir ends)
        // and the respawn screens.
        assert!(
            file.decorations.len() <= 11300,
            "{}",
            file.decorations.len()
        );
    }

    #[test]
    fn the_open_pavilion_stands_at_the_centre_on_a_raised_base() {
        let (file, map) = temple();
        let roof = file
            .models
            .iter()
            .find(|m| m.name == Model::PavilionRoof)
            .expect("tile roof");
        assert!(bundled(Path::new("assets").join(roof.name.file())).is_file());
        // The deck is up the steps from every side, and its planks creak.
        for heading in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
            let start = (-16. * heading.0, -16. * heading.1);
            let end = walk(
                &map,
                start.0 + 3. * heading.1,
                start.1 + 3. * heading.0,
                heading,
                3.,
            );
            assert!((end.y - DECK_TOP).abs() < 0.05, "from {start:?}: {end}");
            assert_eq!(map.ground_surface(end), Some("wood"), "{end}");
        }
        // No outer walls: level shots across the deck leave through every
        // side. Only the sanctum screens north and south of the altar, and
        // the altar's backboard to the east, stop a shot down a centre line,
        // so no line runs the map's length or perch to perch.
        for along in [-4.675, 0., 4.675] {
            for heading in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                let (u, v): (f32, f32) = (along * f32::abs(heading.1), along * f32::abs(heading.0));
                let hit = shot(&map, u, v, DECK_TOP + 1.4, heading, 13.);
                if along == 0. && heading != (-1., 0.) {
                    assert!(hit.is_some(), "the sanctum stops ({u}, {v}) {heading:?}");
                } else {
                    assert_eq!(hit, None, "({u}, {v}) {heading:?}");
                }
            }
        }
        // Cedar pillars and the base are hard cover; the tiled roof stops
        // a lobbed grenade.
        let (px, pz) = (7., 7.);
        let hit = map
            .ray(vec3(px, DECK_TOP + 1., pz + 5.), Vec3::NEG_Z, 6.)
            .unwrap();
        assert_eq!(hit.name, "timber");
        let pillars = map
            .0
            .iter()
            .filter(|s| s.name == "timber" && s.pose.translation.y > 2.)
            .count();
        assert!(pillars >= 16, "{pillars} pillars");
        assert!(map.0.iter().any(|s| s.name == "timber" && s.size.x >= 0.7));
        let up = map
            .ray(vec3(4.7, DECK_TOP + 1.5, 0.), Vec3::Y, 10.)
            .unwrap();
        assert_eq!(up.name, "roof");
        let drop = map.ray(vec3(3., 30., 3.), Vec3::NEG_Y, 30.).unwrap();
        assert_eq!(drop.name, "roof", "grenades from above land on the roof");
        assert_eq!(shot(&map, 0., -14., 0.6, (0., 1.), 6.), Some("stair"));
        assert_eq!(shot(&map, 6., -14., 0.6, (0., 1.), 6.), Some("stone"));
    }

    #[test]
    fn the_western_stream_is_slow_and_loud_to_wade_and_its_bridges_are_quiet() {
        let (file, map) = temple();
        // The bed is shallow water from the north edge to the south edge.
        for v in (-72..=72).step_by(4).map(|v| v as f32) {
            // The bridges, and the stone weirs that break the bed into reaches.
            if (v.abs() - 25.).abs() < 2. || [10., 40.].contains(&v.abs()) {
                continue;
            }
            let (x, z) = plan(stream_u(v), v);
            let feet = vec3(x, map.surface_height(x, z).unwrap(), z);
            assert_eq!(map.ground_surface(feet), Some("water"), "v = {v}");
            assert!((feet.y + 0.45).abs() < 0.05, "v = {v}: {feet}");
        }
        assert!(file.decorations.iter().any(|d| {
            d.material.opacity.is_some() && (d.pos[1] + 0.12).abs() < 0.01 && d.size[2] > 20.
        }));
        // It winds: no straight sightline down the bed.
        let swing = (-70..70)
            .map(|v| stream_u(v as f32))
            .fold((f32::MAX, f32::MIN), |(lo, hi), u| (lo.min(u), hi.max(u)));
        assert!(swing.1 - swing.0 > 12., "{swing:?}");
        // Wading halves the pace; open moss does not.
        let along = |v: f32| {
            let d = 7. / 16. * (v / 16. + 0.5).cos() + 3.5 / 6.5 * (v / 6.5).cos();
            (d, 1.)
        };
        let wade = walk(&map, stream_u(0.), 0., along(0.), 1.);
        let (sx, sz) = plan(stream_u(0.), 0.);
        let waded = vec2(wade.x - sx, wade.z - sz).length();
        let dry = walk(&map, -4., -13., (1., 0.), 1.);
        let (dx, dz) = plan(-4., -13.);
        let walked = vec2(dry.x - dx, dry.z - dz).length();
        assert!(waded < 0.7 * walked, "waded {waded} m, walked {walked} m");
        // A clear line between the bridges used to block the player
        // before the water, where the flat ground begins to slope down.
        for direction in [-1., 1.] {
            let centre = stream_u(0.);
            let end = walk(&map, centre - direction * 6.75, 0., (direction, 0.), 6.);
            assert!((-end.z - centre) * direction > 5., "bank at {end}");
        }
        // Two footbridges cross dry and soft-footed, one in each half.
        for v in [25., -25.] {
            let uc = stream_u(v);
            let (x, z) = plan(uc, v);
            let deck = map.surface_height(x, z).unwrap();
            assert!(deck > 0.2, "bridge at {v}: {deck}");
            assert_eq!(map.ground_surface(vec3(x, deck, z)), Some("bank"));
            let end = walk(&map, uc + 7.5, v, (-1., 0.), 4.);
            // World z is minus plan east: the walker reached the west bank dry.
            assert!(-end.z < uc - 5. && end.y > 0., "crossed at {v}: {end}");
        }
    }

    #[test]
    fn bamboo_hides_while_boulders_logs_and_pillars_stop_rounds() {
        let (file, map) = temple();
        // Bamboo is all decoration: rounds and sight pass through a grove.
        let y = ground(&map, 5., 25., 5.).max(ground(&map, 19., 25., 5.)) + 1.2;
        assert_eq!(shot(&map, 5., 25., y, (1., 0.), 14.), None);
        let stalks = file
            .decorations
            .iter()
            .filter(|d| matches!(d.shape, Shape::Culm) && d.size[0] < 0.14 && d.size[1] > 6.)
            .count();
        assert!(stalks >= 1200, "{stalks} bamboo stalks");
        // A mossy boulder and a fallen log stop them.
        let y = ground(&map, 23., 30., 5.) + 0.6;
        assert_eq!(shot(&map, 23., 30., y, (1., 0.), 8.), Some("stone"));
        let (nu, nv) = (0.5f32, -0.866f32);
        let (su, sv) = (20. - 3.5 * nu, 22. - 3.5 * nv);
        let y = ground(&map, su, sv, 5.) + 0.35;
        assert_eq!(shot(&map, su, sv, y, (nu, nv), 6.), Some("trunk"));
        // Cherry trees in blossom, their trunks solid.
        let blossom = file
            .decorations
            .iter()
            .filter(|d| {
                matches!(d.shape, Shape::Box)
                    && d.material.texture == Some(Texture::CherrySpray)
                    && matches!(d.material.color, 0xF7C6D4 | 0xF2B0C4 | 0xFBDDE6 | 0xEFA3BB)
            })
            .count();
        assert!(blossom >= 100, "{blossom} blossom clouds");
        assert!(file.solids.iter().filter(|s| s.name == "trunk").count() >= 25);
        // Stone lanterns and stepping stones mark the old ways.
        assert!(
            map.0
                .iter()
                .filter(|s| s.name == "stone" && s.size.x == 0.6)
                .count()
                >= 12
        );
    }

    #[test]
    fn bamboo_flowers_and_hanging_blossom_sway_while_wood_and_stone_stand_still() {
        let (file, map) = temple();
        let stalk =
            |d: &Decoration| matches!(d.shape, Shape::Culm) && d.size[0] < 0.14 && d.size[1] > 6.;
        let strand = |d: &Decoration| {
            matches!(d.shape, Shape::Box)
                && d.material.texture == Some(Texture::CherryTrail)
                && d.size[1] > 1.
                && matches!(d.material.color, 0xF7C6D4 | 0xF2B0C4 | 0xFBDDE6 | 0xEFA3BB)
        };
        let all = |pick: &dyn Fn(&Decoration) -> bool, sway| {
            let picked: Vec<_> = file.decorations.iter().filter(|d| pick(d)).collect();
            !picked.is_empty() && picked.iter().all(|d| d.sway == sway)
        };
        assert!(all(&stalk, Some(Sway::Stem)), "bamboo sways from its foot");
        assert!(all(&strand, Some(Sway::Hang)), "blossom strands hang");
        // Only bamboo and hanging blossom move.
        let flexible = |d: &Decoration| {
            matches!(
                d.material.texture,
                Some(Texture::Bamboo | Texture::BambooLeaf | Texture::CherryTrail)
            )
        };
        assert!(all(&|d| d.material.texture.is_some() && !flexible(d), None));
        let swaying = file.decorations.iter().filter(|d| d.sway.is_some()).count();
        assert!(swaying >= 1800, "{swaying} swaying growths");
        // Swaying is only visual: the same round still crosses the grove,
        // and the hard cover is untouched.
        let y = ground(&map, 5., 25., 5.).max(ground(&map, 19., 25., 5.)) + 1.2;
        assert_eq!(shot(&map, 5., 25., y, (1., 0.), 14.), None);
        // Petals fall under the cherries in play, each over a solid trunk.
        assert!((10..=MAX_PETAL_FALLS).contains(&file.petals.len()));
        for fall in &file.petals {
            let [x, y, z] = fall.pos;
            assert!(
                file.solids.iter().any(|s| s.name == "trunk"
                    && vec2(s.pos[0] - x, s.pos[2] - z).length() < 1.
                    && (s.pos[1] - s.size[1] / 2. - y).abs() < 1.),
                "petals at {x}, {z} fall under no cherry"
            );
            assert!(fall.height > 2. && fall.height < 6. && fall.radius < 4.);
        }
        assert_eq!(map.5.petals, file.petals);
    }

    /// Feedback on #767 and #840: the groves read as plain green poles,
    /// then as straight even poles hung with a few big cards. Every culm
    /// is now one culm decoration, drawn as a tapering arch carrying its
    /// own leaves, with a node every internode. No separate leaf cards
    /// hang in the groves any more.
    #[test]
    fn temple_bamboo_is_whole_culms_that_show_nodes_and_arch_out() {
        let (file, _) = temple();
        let culms: Vec<_> = file
            .decorations
            .iter()
            .filter(|d| d.shape == Shape::Culm)
            .collect();
        assert!(culms.len() >= 1500, "{} culms", culms.len());
        let mut out = 0;
        for d in &culms {
            assert_eq!(d.material.texture, Some(Texture::Bamboo));
            assert_eq!(d.sway, Some(Sway::Stem), "a culm sways from its foot");
            assert_eq!(d.mesh_scale(), [1.; 3]);
            // Once round the stalk, one internode every 25-40 cm along it.
            let [round, along, _] = d.texture_repeats.expect("tiled culm");
            assert_eq!(round, 1.);
            let internode = d.size[1] / along;
            assert!(
                along.fract() == 0. && (0.25..0.4).contains(&internode),
                "{internode} m between nodes"
            );
            // It rises near the vertical and arches over sideways.
            let rot = Quat::from_array(d.rot);
            assert!((rot * Vec3::Y).y > 0.97, "a culm lying down at {:?}", d.pos);
            assert!((rot * Vec3::X).y.abs() < 0.25);
            // Culms on the garden's edge arch in over it.
            let pos = Vec3::from_array(d.pos);
            if pos.x.abs().max(pos.z.abs()) > 76. && (rot * Vec3::X).dot(-pos) > 0. {
                out += 1;
            }
        }
        let edge = culms
            .iter()
            .filter(|d| d.pos[0].abs().max(d.pos[2].abs()) > 76.)
            .count();
        assert!(
            edge > 300 && out * 10 >= edge * 8,
            "{out} of {edge} lean in"
        );
        // Leaves only lie fallen on the moss now: still, flat cards.
        for d in &file.decorations {
            if d.material.texture == Some(Texture::BambooLeaf) {
                assert_eq!(d.sway, None, "a loose leaf card at {:?}", d.pos);
            }
        }
        for texture in ["assets/bamboo.png", "assets/bamboo-leaf.png"] {
            let bytes = std::fs::read(bundled(texture)).expect(texture);
            assert!(bytes.starts_with(b"\x89PNG"), "{texture}");
        }
    }

    #[test]
    fn only_temple_sways_or_drops_petals() {
        for slug in bundled_maps() {
            if slug == "temple" {
                continue;
            }
            let path = bundled(format!("assets/maps/{slug}.map.json"));
            let file: MapFile = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            assert!(file.petals.is_empty(), "{slug} drops petals");
            assert!(
                file.decorations.iter().all(|d| d.sway.is_none()),
                "{slug} sways"
            );
        }
    }

    #[test]
    fn a_map_with_too_many_petal_falls_is_refused() {
        let (mut file, _) = temple();
        let fall = file.petals[0];
        file.petals = vec![fall; MAX_PETAL_FALLS + 1];
        assert!(file.to_range(Level::Castle).is_err());
        file.petals = vec![PetalFall { height: 0., ..fall }];
        assert!(file.to_range(Level::Castle).is_err());
    }

    #[test]
    fn spawns_lie_behind_the_ruins_and_the_torii_with_reserve_pockets_east_and_west() {
        let (file, map) = temple();
        assert_eq!(file.spawns.len(), 4);
        for s in &file.spawns {
            let [x, z] = s.pos;
            let y = map.surface_height(x, z).unwrap();
            assert!(x.abs() > 60., "{s:?} at the north or south edge");
            assert!(map.fits(vec3(x, y, z), STAND_HEIGHT));
            let facing = vec3(-s.yaw.sin(), 0., -s.yaw.cos());
            assert!(facing.x * -x.signum() > 0.99, "{s:?}");
        }
        // Ruins shelter the north (Gold) spawn, a vermilion torii the south.
        let ruins = file
            .solids
            .iter()
            .filter(|s| {
                matches!(s.name.as_str(), "stone" | "column") && s.pos[0] < -50. && s.pos[0] > -62.
            })
            .count();
        assert!(ruins >= 8, "{ruins} ruin stones");
        let torii = file
            .decorations
            .iter()
            .filter(|d| d.material.color == 0xF0684A && (d.pos[0] - 58.).abs() < 2.)
            .count();
        assert!(torii >= 4, "{torii} torii parts");
        // Two reserve pockets per side, east and west, clear of the spawns.
        let pockets = &file.fallback_spawns;
        assert_eq!(pockets.len(), 4);
        for side in [-1f32, 1.] {
            let ours: Vec<_> = pockets.iter().filter(|p| p[0].signum() == side).collect();
            assert_eq!(ours.len(), 2, "side {side}");
            assert!(ours.iter().any(|p| p[1] < -55.) && ours.iter().any(|p| p[1] > 55.));
            for p in ours {
                let y = map.surface_height(p[0], p[1]).unwrap();
                assert!(map.fits(vec3(p[0], y, p[1]), STAND_HEIGHT), "{p:?}");
                for s in file.spawns.iter().filter(|s| s.pos[0].signum() == side) {
                    let gap = vec2(p[0] - s.pos[0], p[1] - s.pos[1]).length();
                    assert!(gap > 40., "{p:?} is {gap} m from {s:?}");
                }
            }
        }
    }

    #[test]
    fn a_misty_spring_morning() {
        let (file, _) = temple();
        let env = file.environment.unwrap();
        assert!(
            env.fog_start.unwrap() >= 80.,
            "mist beyond close combat range"
        );
        assert!(env.fog_end.unwrap() > 400.);
        let sun = env.sun_direction.unwrap();
        assert!(
            sun[1] < 0.6 * vec3(sun[0], sun[1], sun[2]).length(),
            "a low morning sun"
        );
        let trees = file
            .scenery
            .iter()
            .filter(|s| matches!(s.name.as_str(), "fir" | "pine"))
            .count();
        assert!(trees >= 200, "{trees} trees on the ridges");
        assert!(file.models.len() >= 60, "ferns and shrubs");
    }
}

/// Server validation of staged packages (#181).
#[cfg(test)]
mod package_tests {
    use super::*;

    fn package(tag: &str, slug: &str, map: &MapFile) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("fc-package-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let current = dir.join(slug).join("current");
        std::fs::create_dir_all(current.join("assets/maps")).unwrap();
        std::fs::write(
            current.join(format!("assets/maps/{slug}.map.json")),
            to_bytes(map),
        )
        .unwrap();
        current
    }

    fn no_scene(_: &Path, name: &str) -> io::Result<Vec<u8>> {
        panic!("no scene expected, asked for {name}")
    }

    fn rejection(check: PackageCheck) -> String {
        check.verdict.expect_err("package should be rejected")
    }

    #[test]
    fn saved_edits_survive_reload_but_never_override_a_new_package() {
        let level = Level::Embassy;
        let original = || read_bundled("embassy", level).unwrap();
        let dir = package("snapshot", "embassy", &original().map);
        let load = || restore_from(original(), level, &dir).unwrap();
        let base = load();
        let mut edited = original().map;
        edited.spawns.swap(0, 1);
        let bytes = to_bytes(&edited);
        assert_ne!(&*base.bytes, bytes.as_slice());
        persist(&base, level, &bytes).unwrap();
        assert!(persist(&base, level, b"broken").is_err());
        assert_eq!(&*load().bytes, bytes.as_slice());
        let mut newer = original();
        let mut upload = newer.bytes.to_vec();
        upload.push(b' ');
        newer.bytes = upload.clone().into();
        assert_eq!(
            &*restore_from(newer, level, &dir).unwrap().bytes,
            upload.as_slice()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_valid_package_passes_with_the_lobby_revision() {
        let map = fixture(Level::Castle);
        let current = package("valid", "castle", &map);
        let check = check_package(&current, "castle", no_scene);
        assert_eq!(check.verdict, Ok(()));
        let digest: [u8; 32] = Sha256::digest(to_bytes(&map)).into();
        assert_eq!(
            check.revision,
            Some(digest),
            "revision is the SHA256 of the staged bytes"
        );
    }

    #[test]
    fn a_blocked_spawn_names_the_spawn_and_what_blocks_it() {
        let mut map = fixture(Level::Castle);
        let [x, z] = map.spawns[2].pos;
        let y = map
            .to_range(Level::Castle)
            .unwrap()
            .surface_height(x, z)
            .unwrap_or(0.);
        // Beside the spawn: the ground probe still finds the floor, but the
        // 0.25 m body radius reaches into the wall.
        map.solids.push(SolidData {
            name: "wall".into(),
            pos: [x + 0.35, y + 1.5, z],
            rot: [0., 0., 0., 1.],
            size: [0.4, 3., 2.],
            color: 0x808080,
            collision_only: false,
        });
        let current = package("blocked", "docks", &{
            let mut m = map;
            m.id = "docks".into();
            m
        });
        let reason = rejection(check_package(&current, "docks", no_scene));
        assert!(reason.starts_with("spawn 2 at "), "{reason}");
        assert!(reason.contains("'wall'"), "{reason}");
        assert!(reason.contains("Move the spawn"), "{reason}");
    }

    #[test]
    fn a_missing_scene_rejects_the_package_instead_of_hiding_it() {
        let mut map = fixture(Level::Castle);
        map.visual_scene = Some("fc-missing.glb".into());
        let current = package("scene", "castle", &map);
        let read = |dir: &Path, name: &str| std::fs::read(dir.join(name));
        let reason = rejection(check_package(&current, "castle", read));
        assert_eq!(
            reason,
            "visual_scene 'fc-missing.glb' is missing from the package"
        );
        // Activation sees the same verdict: a rejection, never "nothing staged".
        assert!(matches!(
            read_package(&current, "castle", Level::Castle, read),
            Err(PackageError::Rejected(_))
        ));
    }

    #[test]
    fn a_layout_that_fails_validation_says_which_rule() {
        let mut map = fixture(Level::Castle);
        map.spawns.pop();
        let current = package("spawns", "castle", &map);
        let reason = rejection(check_package(&current, "castle", no_scene));
        assert!(reason.contains("has 3 spawns, expected 4"), "{reason}");

        let current = package("json", "castle", &fixture(Level::Castle));
        std::fs::write(current.join("assets/maps/castle.map.json"), b"{\"schema\":").unwrap();
        let reason = rejection(check_package(&current, "castle", no_scene));
        assert!(
            reason.starts_with("assets/maps/castle.map.json is not a valid layout"),
            "{reason}"
        );
    }

    #[test]
    fn nothing_staged_is_not_a_rejection() {
        let missing = std::env::temp_dir().join("fc-package-test-none/castle/current");
        assert!(matches!(
            read_package(&missing, "castle", Level::Castle, no_scene),
            Err(PackageError::Missing)
        ));
    }
}
