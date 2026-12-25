//! Physical surface rules shared by the map converter and the map loader
//! (#94, #228). The converter classifies converted textures with them, and
//! the loader uses the same rules to repair collision meshes of packages
//! converted before those rules existed, so both agree on every triangle.

/// Result of classifying a converted surface texture/object into one of the six
/// canonical physical categories (`grass`, `dirt`, `stone`, `wood`, `metal`, `glass`) (#94).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialClassification {
    pub category: &'static str,
    pub matched: bool,
}

/// Classify a converted map texture/object name into a canonical physical
/// material (`"grass"`, `"dirt"`, `"stone"`, `"wood"`, `"metal"`, `"glass"`).
/// Explicit `overrides` win first; unmatched opaque names (such as `texset_*`
/// atlases) return `matched: false` so the converter flags them for review.
pub fn classify_physical_material(
    obj_name: &str,
    tex_name: Option<&str>,
    overrides: &[(String, String)],
) -> MaterialClassification {
    let lower = format!(
        "{} {}",
        obj_name.to_ascii_lowercase(),
        tex_name.unwrap_or("").to_ascii_lowercase()
    );
    for (pat, cat) in overrides {
        if !pat.is_empty()
            && lower.contains(&pat.to_ascii_lowercase())
            && let Some(canon) = super::maps::intern_physical_surface(cat)
        {
            return MaterialClassification {
                category: canon,
                matched: true,
            };
        }
    }
    let has = |keys: &[&str]| keys.iter().any(|k| lower.contains(k));
    // Door/window trim is the wooden frame, even when the object
    // carrying that texture is called "window".
    if has(&["window", "glass", "lantern"]) && !has(&["doorwindowtrim"]) {
        MaterialClassification {
            category: "glass",
            matched: true,
        }
    } else if has(&["grass", "lawn", "meadow", "turf", "moss", "clover", "fern"]) {
        MaterialClassification {
            category: "grass",
            matched: true,
        }
    } else if has(&[
        "ground",
        "terrain",
        "dirt",
        "soil",
        "mud",
        "gravel",
        "sand",
        "crater",
        "roots",
        "uproot",
        "barren",
        "riverside",
        "lake",
        "river",
        "water",
        "nylon",
        "comm_bag",
        "tire",
        "maps.rsb",
    ]) {
        MaterialClassification {
            category: "dirt",
            matched: true,
        }
    } else if has(&[
        "wood",
        "plwood",
        "plywd",
        "plank",
        "timber",
        "hardwood",
        "hrdwood",
        "boards",
        "shed",
        "shack",
        "crate",
        "pallatte",
        "pallet",
        "fence",
        "post",
        "trunk",
        "bigtree",
        "tree_line",
        "treelinel",
        "doorwindowtrim",
        "houserooftrim",
        "shing",
    ]) && !has(&["latch", "chain_fence"])
    {
        MaterialClassification {
            category: "wood",
            matched: true,
        }
    } else if has(&[
        "metal",
        "steel",
        "iron",
        "ibeam",
        "mp05_interior_track.rsb",
        "mp06_texset_2.rsb",
        "vbeam",
        "barrel",
        "ammo_can",
        "beercan",
        "radio",
        "truck_m35",
        "ship_",
        "container",
        "boxcar",
        "torpedocar",
        "fuelcar",
        "foodcar",
        "rrtracks",
        "rail",
        "grill",
        "ladder",
        "crane",
        "duct",
        "vent",
        "ac_unit",
        "antenna",
        "chain",
        "siren",
        "copier",
        "shutter",
        "latch",
        "pole_tex",
        "signs",
    ]) {
        MaterialClassification {
            category: "metal",
            matched: true,
        }
    } else if has(&[
        "stone",
        "rock",
        "brick",
        "masonry",
        "concrete",
        "conctere",
        "cement",
        "cinder",
        "stucco",
        "mp06_texset_6.rsb",
        "mp06_texset_9.rsb",
        "castle",
        "asphalt",
        "parking",
        "street",
        "road",
        "walk_way",
        "porch",
        "wall",
        "ceiling",
        "cieling",
        "floor",
        "roof",
        "tile",
        "cave",
        "cracks",
        "plaster",
        "bldg",
    ]) {
        MaterialClassification {
            category: "stone",
            matched: true,
        }
    } else {
        // Flag unknown atlases (e.g. `mp06_texset_*`) for review and fall back to
        // `"stone"` (never `"metal"`).
        MaterialClassification {
            category: "stone",
            matched: false,
        }
    }
}

/// Alpha-masked foliage, grass, hanging cloth (e.g. drying lines), roots, and
/// flame cards are visual-only pass-through geometry, not solid player barriers.
///
/// Only textures named as one of those pass through. Every other alpha-masked
/// texture stays solid: gappy planks, palisades, grates, windows and unknown
/// atlases are barriers (#325). Walking through a wall is worse than being
/// stopped by an unrecognised plant card, which a name can still fix.
pub fn is_passthrough_material(name: &str, alpha_mask: bool) -> bool {
    if !alpha_mask {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    let structural = [
        "window", "glass", "fence", "gate", "grate", "rail", "wire", "bar", "door", "mesh",
    ];
    if structural.iter().any(|kw| lower.contains(kw)) {
        return false;
    }
    let soft = [
        "grass", "reed", "foliage", "leaf", "leaves", "bush", "shrub", "hedge", "ivy", "vine",
        "root", "fern", "weed", "plant", "flower", "straw", "cloth", "laundry", "fire", "flame",
    ];
    // `tree` also matches `street`.
    let tree = lower.contains("tree") && !lower.contains("street");
    // `mp06_alpha_1` is Castle's drying-line laundry (#77).
    let stem = lower.split('.').next().unwrap_or_default();
    tree || stem == "mp06_alpha_1" || soft.iter().any(|kw| lower.contains(kw))
}

/// Combined trunk+canopy tree textures (e.g. `mp06_bigtree01.rsb`) use alpha
/// masking for their leaves while sharing the same material for their lower
/// vertical trunk triangles (Issue #84). Exclude distant billboard `tree_line`
/// strips.
pub fn is_combined_tree_material(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("tree") && !lower.contains("tree_line") && !lower.contains("treeline")
}

/// A single, continuous patch on a mixed texture. The U and V ranges
/// are inclusive. See docs/impact-audit-221.md for the inspected packages.
type Patch = (
    std::ops::RangeInclusive<f32>,
    std::ops::RangeInclusive<f32>,
    &'static str,
);

pub struct AtlasRegion(&'static [Patch]);

pub fn atlas_region(name: &str) -> Option<AtlasRegion> {
    let patches: &[Patch] = match name.to_ascii_lowercase().as_str() {
        // Cargo crates and steel drums, leaving the tarp alone.
        "mp06_texset_1.rsb" => &[
            (0.0..=0.5, 0.75..=1., "wood"),
            (0.75..=1., 0.75..=1., "metal"),
        ],
        // Logs and boards below the van.
        "mp06_texset_3.rsb" | "mp01_texset_3.rsb" => &[
            (0.5..=0.75, 0.25..=0.375, "wood"),
            (0.5..=1., 0.375..=0.5, "wood"),
        ],
        // Planks, the sink and a wooden inset beside it.
        "mp06_texset_4.rsb" | "mp01_texset_4.rsb" => &[
            (0.0..=1., 0.125..=0.625, "wood"),
            (0.75..=1., 0.625..=0.875, "metal"),
            (0.75..=1., 0.875..=1., "wood"),
        ],
        // Wooden lockers, crate and boards.
        "mp06_texset_7.rsb" | "mp01_texset_7.rsb" => &[
            (0.0..=0.25, 0.5..=0.75, "wood"),
            (0.25..=0.5, 0.625..=0.75, "wood"),
            (0.0..=0.5, 0.75..=1., "wood"),
        ],
        // Wall panelling includes its narrow top trim below the plaster.
        "mp06_texset_8.rsb" => &[(0.0..=1., 0.495..=0.75, "wood")],
        // Crates and wooden cabinets.
        "mp06_texset_10.rsb" | "mp01_texset_10.rsb" => &[
            (0.0..=0.5, 0.25..=0.5, "wood"),
            (0.5..=1., 0.375..=1., "wood"),
        ],
        // Sink, stove and wooden doors.
        "mp06_texset_11.rsb" | "mp01_texset_11.rsb" => &[
            (0.0..=0.44, 0.0..=0.25, "metal"),
            (0.0..=0.5, 0.5..=0.75, "metal"),
            (0.0..=0.5, 0.875..=1., "wood"),
            (0.5..=1., 0.625..=1., "wood"),
        ],
        "mp06_texset_12.rsb" => &[
            (0.0..=0.49, 0.0..=0.25, "wood"),
            (0.5..=1., 0.25..=0.5, "metal"),
        ],
        "mp01_objects01.rsb" => &[(0.5..=1., 0.0..=1., "wood"), (0.0..=0.5, 0.5..=1., "wood")],
        // Yellow bollards and ribbed shutters.
        "mp05_tex_set.rsb" => &[
            (0.0..=0.25, 0.0..=0.252, "metal"),
            (0.25..=0.75, 0.0..=0.5, "metal"),
        ],
        // Steel personnel doors, shutter and vented locker.
        "mp05_tex_set2.rsb" => &[
            (0.75..=1., 0.5..=1., "metal"),
            (0.0..=0.25, 0.0625..=0.25, "metal"),
            (0.125..=0.25, 0.375..=0.625, "metal"),
        ],
        "mp05_tex_set3.rsb" => &[(0.5..=1., 0.0..=1., "metal")],
        // Corrugated cargo walls above the asphalt. Some faces use the
        // next tile. Keep a face crossing the asphalt boundary untagged.
        "mp05_tex_set4.rsb" | "mp05_tex_set4_damaged.rsb" => &[
            (0.0..=1., 0.0..=0.5, "metal"),
            (0.0..=1., 1.0..=1.5, "metal"),
        ],
        "mp05_office_stuff.rsb" => &[(0.0..=0.25, 0.0..=0.5, "metal")],
        _ => return None,
    };
    Some(AtlasRegion(patches))
}

impl AtlasRegion {
    /// All corners must be in the same patch. A triangle joining two wood
    /// patches can cross a metal sink even when all its corners touch wood.
    pub fn classify(&self, uvs: &[[f32; 2]], triangle: [usize; 3]) -> Option<u8> {
        let (_, _, material) = self.0.iter().find(|(u, v, _)| {
            triangle.iter().all(|&index| {
                uvs.get(index)
                    .is_some_and(|[x, y]| u.contains(x) && v.contains(y))
            })
        })?;
        super::maps::PHYSICAL_SURFACES
            .iter()
            .position(|s| s == material)
            .map(|i| i as u8)
    }
}

#[test]
fn atlas_boundaries_do_not_turn_adjacent_surfaces_into_doors_or_planks() {
    let mut uv = [[0.75, 0.5], [1., 0.5], [0.8, 1.]];
    let surface = |name, uv: &[[f32; 2]]| {
        atlas_region(name)?
            .classify(uv, [0, 1, 2])
            .map(|i| super::maps::PHYSICAL_SURFACES[i as usize])
    };
    assert_eq!(surface("mp05_tex_set2.rsb", &uv), Some("metal"));
    uv[0][0] = 0.74;
    assert_eq!(surface("mp05_tex_set2.rsb", &uv), None);
    uv[2][1] = 0.6;
    assert_eq!(surface("mp06_texset_4.rsb", &uv), Some("wood"));
    assert_eq!(surface("mp06_texset_8.rsb", &uv), Some("wood"));
    assert_eq!(surface("mp06_texset_9.rsb", &uv), None);
    uv[2][0] = 1.1;
    assert_eq!(surface("mp01_texset_4.rsb", &uv), None);

    let shutter = [[0.005, 0.075], [0.247, 0.075], [0.005, 0.246]];
    assert_eq!(surface("mp05_tex_set2.rsb", &shutter), Some("metal"));
    let panel = [[0.003, 0.49528], [0.993, 0.49528], [0.993, 0.74751]];
    assert_eq!(surface("MP06_TEXSET_8.RSB", &panel), Some("wood"));
    let plaster = [[0.003, 0.245], [0.993, 0.245], [0.993, 0.504]];
    assert_eq!(surface("mp06_texset_8.rsb", &plaster), None);
    let mut inset = [[0.754, 0.879], [0.99, 0.88], [0.99, 0.99]];
    for name in ["mp06_texset_4.rsb", "mp01_texset_4.rsb"] {
        assert_eq!(surface(name, &inset), Some("wood"));
    }
    let sink = [[0.8, 0.65], [0.98, 0.7], [0.94, 0.85]];
    assert_eq!(surface("mp06_texset_4.rsb", &sink), Some("metal"));
    inset[0][1] = 0.5;
    assert_eq!(surface("mp06_texset_4.rsb", &inset), None);
    assert_eq!(surface("mp05_tex_set2.rsb", &shutter[..2]), None);

    let mut cargo = [[0., 1.25], [1., 1.25], [0., 1.38]];
    assert_eq!(surface("mp05_tex_set4_damaged.rsb", &cargo), Some("metal"));
    cargo[0][1] = 0.25; // Crosses the road even though both ends touch metal.
    assert_eq!(surface("mp05_tex_set4.rsb", &cargo), None);
    cargo[0][1] = f32::NAN;
    assert_eq!(surface("mp05_tex_set4.rsb", &cargo), None);
}
