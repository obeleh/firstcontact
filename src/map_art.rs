//! Fixed catalog plus one content-addressed, self-contained scene per uploaded map.
use sha2::{Digest, Sha256};
use std::path::Path;
/// Solid colour for pale old stone blocks (#773).
#[cfg(feature = "client")]
pub const PALE_STONE: u32 = 0xd6d0c2;
#[cfg(feature = "client")]
pub const COBBLESTONE: u32 = 0x999890;
#[cfg(feature = "client")]
pub const PALETTE: &[(u32, &str)] = &[
    (0xd6b997, "clay_plaster.jpg"),
    (0xc39f7c, "clay_plaster.jpg"),
    (0xffffff, "marble_tiles.jpg"),
    (0x8f4a35, "red_brick_03.jpg"),
    (0x5e3523, "large_red_bricks.jpg"),
    (COBBLESTONE, "cobblestone_square.jpg"),
    (0x909090, "cracked_concrete_wall.jpg"),
    (0x42484a, "painted_metal_shutter.jpg"),
    (0x3d4248, "grey_roof_tiles.jpg"),
    (0x6a4a32, "wood_plank_wall.jpg"),
    (0x3f2c1e, "wood.jpg"),
    (0x2b2d2a, "asphalt_02.jpg"),
    (0xbfa987, "concrete_pavement_02.jpg"),
    (0xcbb591, "clay_plaster.jpg"),
    (0xb06a4e, "large_red_bricks.jpg"), // Exposed brick with varied courses (#741)
    (0xa99a7b, "old_sandstone_02.jpg"),
    // Pale weathered ashlar of the Embassy building (#773), bleached from the
    // sandstone blocks in the client. See `pale_stone`.
    (PALE_STONE, "old_sandstone_02.jpg"),
    (0x8f7d5e, "clay_plaster.jpg"),
    (0x986451, "brick.jpg"),
    (0x958c76, "brick.jpg"),
    (0x675949, "wood.jpg"),
    (0x584d40, "wood.jpg"),
    (0x63452f, "wood.jpg"),
    (0x74734b, "fc-ground.jpg"),
    (0x92846a, "fc-track.jpg"),
    (0x796c56, "fc-track.jpg"),
    (0x666739, "fc-ground.jpg"),
];
// Indices are wire IDs. Changing the catalog length also changes the reserved scene ID.
// Each entry pins the exact byte length and SHA-256 of a reviewed game asset.
pub const FILES: &[(&str, usize, &str)] = &[
    (
        "asphalt_02.jpg",
        731707,
        "1aa5ce99f58a625c71d48cfc3e68b65ca85ccb00f39e045c0a928608a0ea25ed",
    ),
    (
        "brick.jpg",
        694500,
        "9c58254c099b2d211478f50a427fcdde622af24249ff2e94da41fb836f8c857f",
    ),
    (
        "clay_plaster.jpg",
        354209,
        "82e43c68bddebb55a18577ae3cb0d01c02c23f086d342a854ff8a174d9f4fd73",
    ),
    (
        "cobblestone_square.jpg",
        646791,
        "cd86b70654034629c7f93bd50f49d2e822af16181f378a6ddea788c3cc829999",
    ),
    (
        "concrete_pavement_02.jpg",
        1052909,
        "e129ee6b59b6ed7f65b4c4c5ba9eb583d13d040ec26bef5d5d4e0080fe342e7a",
    ),
    (
        "cracked_concrete_wall.jpg",
        4359623,
        "8e5939548a3362b70fd90e612222f8ab4c0e743c1409fdd244a77cf701c93b5e",
    ),
    (
        "fc-ground.jpg",
        716010,
        "7f30b163739435c11f500f3818c7bb4922bab5f2734cc9ba6dd36817f0c9a8ab",
    ),
    (
        "fc-track.jpg",
        843188,
        "d570c10b1d5302f4fde9e0e94f4cbab0d5e112fc3fe2b3b91c38a98bd3ddaf4b",
    ),
    (
        "fern_02.glb",
        1135564,
        "bce04a9935f952048a11ec582c5f7ea7aac34afe4fde38442a3f93181103a2f3",
    ),
    (
        "fir.glb",
        4374352,
        "7c0450041d3eef3214e7784b48825a3029361531fde4e0189b1830c62019c2fa",
    ),
    (
        "grass.glb",
        2061188,
        "73cef64ac2ce348a96c45eec9c5119b93c098a3328ced48c4fca49a8fe3eb380",
    ),
    (
        "grey_roof_tiles.jpg",
        596156,
        "f61107b70cf56074c9db09384a332620c94c678ed2baabfae78029a8242e49a3",
    ),
    (
        "large_red_bricks.jpg",
        2701866,
        "22f46135856d6c44cbba59e0990afa90808198a79448e0d859ac024f894d9701",
    ),
    (
        "marble_tiles.jpg",
        957660,
        "679a968691429536b9f39622472380b5b9ced855f6423c4bb51774f4d7818963",
    ),
    (
        "old_sandstone_02.jpg",
        747284,
        "a58111224570bb33eba3c348bc7e3207255b5efb07f9cf274209c56b71d6825c",
    ),
    (
        "painted_metal_shutter.jpg",
        627333,
        "278394aabcb5a5bd560d9904358682acc5af23666b22bd1f12558789da4aa4d2",
    ),
    (
        "red_brick_03.jpg",
        2969950,
        "c37ef11bb94a533d1c758c5c7d7199264e90f19b23946766c7c59aa189c11ff6",
    ),
    (
        "rock.glb",
        1677348,
        "81603d246bf35db7887f0a575be0bfe37ecd39245a471c5018e8e0c19bddd7e9",
    ),
    (
        "shrub.glb",
        2322012,
        "8e239a9102753f60cf7f3c640c0634adcabce0e6b7e9cc8b1e34c6476af0eaf7",
    ),
    (
        "shrub_02.glb",
        1960100,
        "182bd8cf59cb4c940f1fc9c72ff34664cfbf8b7f08cbc6bc3ef0cd39f69fc344",
    ),
    (
        "shrub_03.glb",
        1623260,
        "0b67daae69e12ebfe0e36cb43d501f431f135998e69f0b2af845b6dbb1a86dd4",
    ),
    (
        "shrub_04.glb",
        1906404,
        "4bf2ccc2ffa9e93107ac8028852a7583ba120709584ef2d98b3cb154fb63c9ed",
    ),
    (
        "sky.jpg",
        216576,
        "25ffeac4fc619f33d991bac1a0d50f853ede1f21d11b9aea88118461eaab231c",
    ),
    (
        "wood.jpg",
        226049,
        "94833feda44e025a9139f7b5723ea84e4f0258d3b54939a79e1013c133085e29",
    ),
    (
        "wood_plank_wall.jpg",
        2161450,
        "4c880b3c5c43c8aecfbfc21115ee345e7e7e0d8893e888171bb131ef83b71cf0",
    ),
];
pub fn valid(i: usize, bytes: &[u8]) -> bool {
    let (_, size, hash) = FILES[i];
    bytes.len() == size && format!("{:x}", Sha256::digest(bytes)) == hash
}
pub fn read(dir: &Path, i: usize) -> Option<Vec<u8>> {
    let path = dir.join(FILES[i].0);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() != FILES[i].1 as u64 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    valid(i, &bytes).then_some(bytes)
}
pub const SCENE_LIMIT: usize = 64 * 1024 * 1024;
pub const SCENE_ID: usize = FILES.len();

// Never interpret a peer-provided scene name as a filesystem path.
pub fn scene_name(name: &str) -> bool {
    name.strip_prefix("fc-")
        .and_then(|v| v.strip_suffix(".glb"))
        .is_some_and(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn valid_scene(name: &str, data: &[u8]) -> bool {
    if !(20..=SCENE_LIMIT).contains(&data.len())
        || &data[..8] != b"glTF\x02\0\0\0"
        || u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize != data.len()
        || &data[16..20] != b"JSON"
        || format!("fc-{:x}.glb", Sha256::digest(data)) != name
    {
        return false;
    }
    let n = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    if n > 4 * 1024 * 1024 || n + 28 > data.len() {
        return false;
    }
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(&data[20..20 + n]) else {
        return false;
    };
    // Prevent scene references from opening additional, unverified resources.
    doc["asset"]["version"] == "2.0"
        && doc["scenes"][0].is_object()
        && doc["buffers"]
            .as_array()
            .is_some_and(|v| v.len() == 1 && v[0].get("uri").is_none())
        && (doc.get("images").is_none()
            || doc["images"].as_array().is_some_and(|images| {
                images
                    .iter()
                    .all(|im| im.get("uri").is_none() && im["bufferView"].is_u64())
            }))
}

pub fn read_scene(dir: &Path, name: &str) -> std::io::Result<Vec<u8>> {
    if !scene_name(name) {
        return Err(std::io::Error::other("invalid scene name"));
    }
    let path = dir.join(name);
    let meta = std::fs::symlink_metadata(&path)?;
    if !meta.is_file() || meta.len() > SCENE_LIMIT as u64 {
        return Err(std::io::Error::other("invalid scene size"));
    }
    let bytes = std::fs::read(path)?;
    if !valid_scene(name, &bytes) {
        return Err(std::io::Error::other("invalid GLB scene"));
    }
    Ok(bytes)
}

// Preload once, so a client request never does disk I/O in the simulation tick.
pub fn preload(dir: &Path) -> Vec<Option<Vec<u8>>> {
    (0..FILES.len()).map(|i| read(dir, i)).collect()
}

#[cfg(feature = "client")]
mod client {
    use super::*;
    use crate::sim::{Level, maps::MapFile};
    use bevy::asset::{
        AssetApp,
        io::{
            AssetSourceBuilder,
            memory::{Dir, MemoryAssetReader},
        },
    };
    static ART: std::sync::LazyLock<Dir> = std::sync::LazyLock::new(Dir::default);
    pub fn register(app: &mut bevy::app::App) {
        app.register_asset_source(
            "mapart",
            AssetSourceBuilder::new(|| Box::new(MemoryAssetReader { root: ART.clone() })),
        );
    }
    pub fn install(i: usize, bytes: Vec<u8>) {
        ART.insert_asset(Path::new(FILES[i].0), bytes);
    }
    pub fn install_scene(name: &str, bytes: Vec<u8>) {
        static LAST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
        let mut last = LAST.lock().unwrap();
        if let Some(old) = last.replace(name.to_owned()) {
            ART.remove_asset(Path::new(&old));
        }
        ART.insert_asset(Path::new(name), bytes);
    }
    pub fn installed(name: &str) -> bool {
        ART.get_asset(Path::new(name)).is_some()
    }
    /// Runs `f` on an installed scene's bytes without copying them.
    pub fn with_scene<R>(name: &str, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        ART.get_asset(Path::new(name)).map(|data| f(data.value()))
    }
    pub fn path(name: &str) -> String {
        if installed(name) {
            format!("mapart://{name}")
        } else {
            name.to_owned()
        }
    }
    pub fn required(file: &MapFile, level: Level, i: usize) -> bool {
        let name = FILES[i].0;
        use crate::sim::maps::Texture;
        let texture = |t: &Texture| match t {
            Texture::Soil => "fc-ground.jpg",
            Texture::Track => "fc-track.jpg",
            Texture::Marble => "marble_tiles.jpg",
            Texture::Paving => "concrete_pavement_02.jpg",
            Texture::Asphalt => "asphalt_02.jpg",
            Texture::Cobblestone => "cobblestone_square.jpg",
            Texture::Brick => "brick.jpg",
            Texture::RedBrick => "red_brick_03.jpg",
            Texture::Sandstone => "old_sandstone_02.jpg",
            Texture::Concrete => "cracked_concrete_wall.jpg",
            Texture::Granite => "temple-granite.jpg",
            Texture::Plaster => "clay_plaster.jpg",
            Texture::Wood => "wood.jpg",
            Texture::Planks => "wood_plank_wall.jpg",
            Texture::RoofTile => "grey_roof_tiles.jpg",
            Texture::MetalShutter => "painted_metal_shutter.jpg",
            Texture::Pool => "caustics.jpg",
            Texture::Damask => "damask.jpg",
            // Bundled locally, outside the wire catalog.
            Texture::Sand => "sand.jpg",
            // Bundled locally, generated by scripts/make-bamboo-textures.py (#767).
            Texture::Bamboo => "bamboo.png",
            Texture::BambooLeaf => "bamboo-leaf.png",
            Texture::CherrySpray => "cherry-spray.png",
            Texture::CherryTrail => "cherry-trail.png",
            Texture::Geranium => "geranium.png",
            Texture::ReedBed => "reed-bed.png",
            Texture::PalmFrond => "date-leaf.png",
            Texture::Limewash => "limewash.png",
            Texture::Casement => "casement.png",
            Texture::Shopfront => "shopfront.png",
            Texture::LogEnds => "log-ends.png",
            Texture::Rubble => "rubble.png",
            Texture::Hills | Texture::Canal | Texture::Alps => "gallery.jpg",
        };
        // Models outside FILES ship with the game, leaving the wire catalog intact.
        if file.models.iter().any(|m| m.name.file() == name)
            || file
                .decorations
                .iter()
                .any(|d| d.material.texture.as_ref().map(texture) == Some(name))
            || file
                .terrain
                .as_ref()
                .is_some_and(|t| texture(&t.texture) == name)
            || (level != Level::Range
                && file
                    .solids
                    .iter()
                    .any(|s| !s.collision_only && fallback_surface(&s.name).0 == name))
        {
            return true;
        }
        match name {
            "sky.jpg" => true,
            "marble_tiles.jpg" if level == Level::Embassy => true,
            "fc-track.jpg" | "shrub_02.glb" | "shrub_03.glb" | "shrub_04.glb" | "fern_02.glb"
                if level == Level::Range =>
            {
                true
            }
            _ => {
                file.scenery
                    .iter()
                    .any(|s| Some(s.name.as_str()) == name.strip_suffix(".glb"))
                    || PALETTE.iter().any(|&(rgb, texture)| {
                        texture == name && file.solids.iter().any(|s| s.color == rgb)
                    })
            }
        }
    }
}
#[cfg(feature = "client")]
pub use client::*;

#[test]
fn catalog_matches_shipped_art() {
    for (i, (name, _, _)) in FILES.iter().enumerate() {
        assert!(
            read(Path::new("assets"), i).is_some(),
            "invalid catalog entry {name}"
        );
    }
}

#[cfg(feature = "client")]
/// Map any `#34` semantic solid name to a bundled original tiled texture,
/// world-space repeat period (metres), and perceptual roughness.
pub fn fallback_surface(name: &str) -> (&'static str, f32, f32) {
    match name {
        "ground" | "bank" | "lawn" => ("fc-ground.jpg", 8.0, 0.95),
        "backstop" => ("fc-track.jpg", 5.0, 0.95),
        "brick" => ("red_brick_03.jpg", 2.0, 0.92),
        "facade" => ("large_red_bricks.jpg", 2.6, 0.90),
        "stone" | "threshold" | "step" | "cobble" => ("cobblestone_square.jpg", 2.6, 0.92),
        "wall" | "lintel" | "crawlspace" | "gable" | "parapet" | "column" | "arch" => {
            ("old_sandstone_02.jpg", 3.2, 0.90)
        }
        "concrete" => ("cracked_concrete_wall.jpg", 3.4, 0.91),
        "stucco" | "ceiling" | "partition" => ("clay_plaster.jpg", 3.0, 0.92),
        "platform" | "balcony" | "stair" => ("concrete_pavement_02.jpg", 3.5, 0.92),
        "asphalt" => ("asphalt_02.jpg", 6.0, 0.80),
        // Rounded 2-4 cm roof ballast (#814), drawn by make-gravel-texture.py.
        "gravel" => ("gravel.png", 1.3, 0.95),
        "wood" | "siding" | "timber" | "beam" | "post" | "board" => {
            ("wood_plank_wall.jpg", 2.4, 0.88)
        }
        "counter" => ("wood.jpg", 2.0, 0.82),
        "roof" | "ridge" => ("grey_roof_tiles.jpg", 2.4, 0.86),
        "metal" | "rail" | "rail support" | "moving plate" | "shutter" => {
            ("painted_metal_shutter.jpg", 2.5, 0.54)
        }
        "floor" => ("marble_tiles.jpg", 2.4, 0.40),
        "glass" => ("marble_tiles.jpg", 2.5, 0.25),
        _ => ("clay_plaster.jpg", 3.0, 0.92),
    }
}

#[test]
fn scene_hash_and_resource_boundaries() {
    let source = include_bytes!("../assets/shrub.glb");
    let name = format!("fc-{:x}.glb", Sha256::digest(source));
    assert!(valid_scene(&name, source));
    assert!(!valid_scene(&name, &source[..source.len() - 1]));
    assert!(!scene_name(&format!("../{name}")));
    let mut changed = source.to_vec();
    *changed.last_mut().unwrap() ^= 1;
    assert!(!valid_scene(&name, &changed));
}

#[test]
fn fir_glb_contains_green_needle_card_geometry_on_both_lod_meshes() {
    let raw = std::fs::read("assets/fir.glb").expect("read assets/fir.glb");
    assert_eq!(&raw[0..4], b"glTF");
    let jlen = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
    let gltf: serde_json::Value =
        serde_json::from_slice(&raw[20..20 + jlen]).expect("parse fir.glb json");
    let bin_off = 20 + jlen + 8;
    let meshes = gltf["meshes"].as_array().expect("meshes");
    assert!(meshes.len() >= 2, "expected near and distant fir meshes");
    let bvs = gltf["bufferViews"].as_array().unwrap();
    let accs = gltf["accessors"].as_array().unwrap();
    for (mi, mesh) in meshes.iter().enumerate().take(2) {
        let mut needle_verts = 0usize;
        for prim in mesh["primitives"].as_array().unwrap() {
            if prim["material"].as_u64() != Some(2) {
                continue;
            }
            let uv_acc = &accs[prim["attributes"]["TEXCOORD_0"].as_u64().unwrap() as usize];
            let bv = &bvs[uv_acc["bufferView"].as_u64().unwrap() as usize];
            let off = bin_off
                + bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + uv_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let count = uv_acc["count"].as_u64().unwrap() as usize;
            for i in 0..count {
                let u = f32::from_le_bytes(raw[off + i * 8..off + i * 8 + 4].try_into().unwrap());
                if u > 0.15 {
                    needle_verts += 1;
                }
            }
        }
        assert!(
            needle_verts >= 1000,
            "fir.glb mesh {mi} must contain needle-card vertices in green sprig UV region (u > 0.15), got {needle_verts}"
        );
    }
}

/// Three bark textures once shipped in the file without any use (2.3 MB).
#[test]
fn fir_glb_only_carries_textures_its_materials_use() {
    let raw = std::fs::read("assets/fir.glb").expect("read assets/fir.glb");
    let jlen = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
    let gltf: serde_json::Value =
        serde_json::from_slice(&raw[20..20 + jlen]).expect("parse fir.glb json");
    let used: std::collections::HashSet<_> = gltf["materials"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| {
            let pbr = &m["pbrMetallicRoughness"];
            [
                &m["normalTexture"],
                &pbr["baseColorTexture"],
                &pbr["metallicRoughnessTexture"],
            ]
        })
        .filter_map(|t| t["index"].as_u64())
        .map(|t| gltf["textures"][t as usize]["source"].as_u64().unwrap())
        .collect();
    assert_eq!(used.len(), gltf["images"].as_array().unwrap().len());
}

#[test]
fn fir_glb_stays_within_triangle_budget_for_both_lods() {
    let raw = std::fs::read("assets/fir.glb").expect("read assets/fir.glb");
    let jlen = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
    let gltf: serde_json::Value =
        serde_json::from_slice(&raw[20..20 + jlen]).expect("parse fir.glb json");
    let accs = gltf["accessors"].as_array().unwrap();
    let meshes = gltf["meshes"].as_array().unwrap();
    let tri_count = |mi: usize| -> usize {
        meshes[mi]["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                accs[p["indices"].as_u64().unwrap() as usize]["count"]
                    .as_u64()
                    .unwrap() as usize
                    / 3
            })
            .sum()
    };
    let near_tris = tri_count(0);
    let far_tris = tri_count(1);
    assert!(
        near_tris <= 20_000,
        "near fir LOD (mesh 0) triangle budget exceeded: {near_tris} > 20000"
    );
    assert!(
        far_tris <= 5_000,
        "distant fir LOD (mesh 1) triangle budget exceeded: {far_tris} > 5000"
    );
}
