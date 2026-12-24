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
        "stone", "rock", "brick", "masonry", "concrete", "conctere", "cement", "cinder", "stucco",
        "castle", "asphalt", "parking", "street", "road", "walk_way", "porch", "wall", "ceiling",
        "cieling", "floor", "roof", "tile", "cave", "cracks", "plaster", "bldg",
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
