//! Load-time repair for converted map packages (#228, #221, #572).
//! Surface labels can be added to an old mesh without removing plant cards.
//! Filter pass-through triangles independently of physical surface labels.
//! Their visual scene still holds the answer: the converter writes the same
//! positions to the collision mesh and to the scene, and each scene
//! primitive names its texture and marks alpha-masked cards. The loader
//! matches each collision triangle to its scene triangle by its exact
//! corner positions and applies the converter's current rules from
//! [`super::surface_class`]. The server and the client both repair the
//! layout this way from the same scene, so they agree on every triangle.

use super::maps::{MapFile, PHYSICAL_SURFACES};
use super::surface_class::{
    atlas_region, classify_physical_material, is_combined_tree_material, is_passthrough_material,
};
use bevy::math::Vec3;
use std::collections::HashMap;

/// What a repair changed in a collision mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repair {
    /// Triangles removed because they belong to pass-through plants.
    pub dropped: usize,
    /// Triangles kept with a material from their scene texture.
    pub classified: usize,
    /// Triangles with no matching scene triangle. They stay solid stone.
    pub unmatched: usize,
}

/// What the converter's rules decide for one scene triangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Drop,
    Keep(u8),
}

/// A triangle's identity: the bit patterns of its three corners, sorted so
/// the winding and the first corner do not matter.
type TriKey = [[u32; 3]; 3];

fn corner(p: [f32; 3]) -> [u32; 3] {
    // `-0.0` and `0.0` are the same position.
    p.map(|c| if c == 0.0 { 0 } else { c.to_bits() })
}

fn tri_key(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> TriKey {
    let mut k = [corner(a), corner(b), corner(c)];
    k.sort_unstable();
    k
}

/// Repairs `map`'s collision mesh from its visual scene `glb` while preserving
/// existing physical materials on every retained triangle. Returns `None` and leaves `map` unchanged
/// when there is nothing to repair or the scene cannot be read.
pub fn repair_legacy_collision(map: &mut MapFile, glb: &[u8]) -> Option<Repair> {
    let mesh = map.collision_mesh.as_mut()?;
    let labelled = !mesh.tri_materials.is_empty();
    if mesh.indices.is_empty()
        || (labelled
            && (mesh.tri_materials.len() != mesh.indices.len()
                || mesh
                    .tri_materials
                    .iter()
                    .any(|&i| i as usize >= mesh.materials.len())))
    {
        return None;
    }
    let verdicts = scene_verdicts(glb)?;
    let mut repair = Repair::default();
    let mut indices = Vec::with_capacity(mesh.indices.len());
    let mut tri_materials = Vec::with_capacity(mesh.indices.len());
    for (i, &[a, b, c]) in mesh.indices.iter().enumerate() {
        let at = |i: u32| mesh.vertices.get(i as usize).copied();
        let (Some(pa), Some(pb), Some(pc)) = (at(a), at(b), at(c)) else {
            // Validation rejects this mesh later; keep it as it is.
            return None;
        };
        let material = match verdicts.get(&tri_key(pa, pb, pc)) {
            Some(Verdict::Drop) => {
                repair.dropped += 1;
                continue;
            }
            _ if labelled => mesh.tri_materials[i],
            Some(&Verdict::Keep(m)) => {
                repair.classified += 1;
                m
            }
            None => {
                repair.unmatched += 1;
                0
            }
        };
        indices.push([a, b, c]);
        tri_materials.push(material);
    }
    if labelled && repair.dropped == 0 {
        return None;
    }
    mesh.indices = indices;
    mesh.tri_materials = tri_materials;
    if !labelled {
        mesh.materials = PHYSICAL_SURFACES.iter().map(|&s| s.to_owned()).collect();
    }
    Some(repair)
}

/// Applies the converter's collision rules to every scene triangle. A
/// triangle that one primitive keeps and another drops stays solid.
fn scene_verdicts(glb: &[u8]) -> Option<HashMap<TriKey, Verdict>> {
    let mut verdicts = HashMap::new();
    for prim in read_scene_primitives(glb)? {
        let passthrough = is_passthrough_material(&prim.material, prim.alpha_mask);
        let trunk_only = passthrough && is_combined_tree_material(&prim.material);
        if passthrough && !trunk_only {
            for t in &prim.triangles {
                let key = tri_key(
                    prim.positions[t[0]],
                    prim.positions[t[1]],
                    prim.positions[t[2]],
                );
                verdicts.entry(key).or_insert(Verdict::Drop);
            }
            continue;
        }
        let category = if trunk_only {
            "wood"
        } else {
            classify_physical_material("", Some(&prim.material), &[]).category
        };
        let atlas = atlas_region(&prim.material);
        let keep = Verdict::Keep(
            PHYSICAL_SURFACES
                .iter()
                .position(|&m| m == category)
                .unwrap_or(0) as u8,
        );
        // The converter keeps only the lower, steep part of a combined
        // trunk-and-canopy tree.
        let min_y = prim
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min);
        let max_y = prim
            .positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        let trunk_top = min_y + (max_y - min_y) * 0.42;
        for t in &prim.triangles {
            let [pa, pb, pc] = t.map(|i| prim.positions[i]);
            let verdict = if trunk_only {
                let [a, b, c] = [pa, pb, pc].map(Vec3::from_array);
                let centroid_y = (a.y + b.y + c.y) / 3.0;
                let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
                if centroid_y > trunk_top || normal.y.abs() >= 0.45 {
                    Verdict::Drop
                } else {
                    keep
                }
            } else if let Some(i) = atlas.as_ref().and_then(|r| r.classify(&prim.uvs, *t)) {
                Verdict::Keep(i)
            } else {
                keep
            };
            let slot = verdicts.entry(tri_key(pa, pb, pc)).or_insert(verdict);
            if *slot == Verdict::Drop {
                *slot = verdict;
            }
        }
    }
    Some(verdicts)
}

/// One triangle list of a visual scene with its material.
#[derive(Debug, PartialEq)]
struct ScenePrimitive {
    material: String,
    alpha_mask: bool,
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[usize; 3]>,
}

const GLB_MAGIC: u32 = 0x4654_6C67; // "glTF"
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn glb_chunks(glb: &[u8]) -> Option<(&[u8], &[u8])> {
    if le_u32(glb, 0)? != GLB_MAGIC || le_u32(glb, 4)? != 2 {
        return None;
    }
    let mut at = 12;
    let (mut json, mut bin) = (None, None);
    while at + 8 <= glb.len() {
        let len = le_u32(glb, at)? as usize;
        let kind = le_u32(glb, at + 4)?;
        let data = glb.get(at + 8..(at + 8).checked_add(len)?)?;
        match kind {
            CHUNK_JSON if json.is_none() => json = Some(data),
            CHUNK_BIN if bin.is_none() => bin = Some(data),
            _ => {}
        }
        at += 8 + len;
    }
    Some((json?, bin.unwrap_or(&[])))
}

/// Check that each opted-in object is its own rendered root of scene 0.
pub(super) fn check_scene_objects(map: &MapFile, glb: &[u8]) -> std::io::Result<()> {
    if map.scene_objects.is_empty() {
        return Ok(());
    }
    let invalid = |message| std::io::Error::new(std::io::ErrorKind::InvalidData, message);
    let doc: serde_json::Value = glb_chunks(glb)
        .and_then(|(json, _)| serde_json::from_slice(json).ok())
        .ok_or_else(|| invalid("invalid editable visual_scene".to_owned()))?;
    let roots = doc["scenes"][0]["nodes"]
        .as_array()
        .ok_or_else(|| invalid("editable visual_scene has no root nodes".to_owned()))?;
    let nodes = doc["nodes"]
        .as_array()
        .ok_or_else(|| invalid("editable visual_scene has no nodes".to_owned()))?;
    for id in map.scene_objects.keys() {
        let mut matches = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node["name"] == id.as_str());
        let Some((index, node)) = matches.next() else {
            return Err(invalid(format!("visual_scene is missing '{id}' node")));
        };
        let mesh = node["mesh"]
            .as_u64()
            .and_then(|i| doc["meshes"].get(i as usize));
        if matches.next().is_some()
            || !roots.iter().any(|root| root.as_u64() == Some(index as u64))
            || !mesh
                .and_then(|m| m["primitives"].as_array())
                .is_some_and(|p| !p.is_empty())
        {
            return Err(invalid(format!(
                "visual_scene node '{id}' must be a unique rendered root"
            )));
        }
    }
    Ok(())
}

/// Reads the triangle primitives of a binary glTF scene as the converter
/// writes it: untransformed nodes, float positions and integer indices.
/// Returns `None` for anything else, so an unexpected scene leaves the
/// collision mesh alone.
fn read_scene_primitives(glb: &[u8]) -> Option<Vec<ScenePrimitive>> {
    let (json, bin) = glb_chunks(glb)?;
    let doc: serde_json::Value = serde_json::from_slice(json).ok()?;
    let transformed = ["matrix", "translation", "rotation", "scale"];
    if doc["nodes"].as_array().is_some_and(|nodes| {
        nodes
            .iter()
            .any(|n| transformed.iter().any(|k| n.get(k).is_some()))
    }) {
        return None;
    }
    let mut out = Vec::new();
    for mesh in doc["meshes"].as_array()? {
        for prim in mesh["primitives"].as_array()? {
            if prim.get("mode").is_some_and(|m| m.as_u64() != Some(4)) {
                return None;
            }
            let material = &doc["materials"][prim["material"].as_u64()? as usize];
            let positions =
                read_accessor(&doc, bin, prim["attributes"]["POSITION"].as_u64()?, "VEC3")?;
            if positions.len() % 3 != 0 {
                return None;
            }
            let positions: Vec<[f32; 3]> = positions
                .chunks_exact(3)
                .map(|p| [p[0], p[1], p[2]].map(f32::from_bits))
                .collect();
            let indices = read_accessor(&doc, bin, prim["indices"].as_u64()?, "SCALAR")?;
            if indices.len() % 3 != 0 || indices.iter().any(|&i| i as usize >= positions.len()) {
                return None;
            }
            // Older scenes without a usable UV set still get name-based repair.
            let name = material["name"].as_str().unwrap_or("");
            let uvs = atlas_region(name)
                .and_then(|_| prim["attributes"]["TEXCOORD_0"].as_u64())
                .and_then(|i| read_accessor(&doc, bin, i, "VEC2"))
                .filter(|words| words.len() == positions.len() * 2)
                .map(|words| {
                    words
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|p| p.map(f32::from_bits))
                        .collect()
                })
                .unwrap_or_default();
            out.push(ScenePrimitive {
                uvs,
                material: name.to_owned(),
                alpha_mask: material["alphaMode"].as_str() == Some("MASK"),
                triangles: indices
                    .chunks_exact(3)
                    .map(|t| [t[0] as usize, t[1] as usize, t[2] as usize])
                    .collect(),
                positions,
            });
        }
    }
    Some(out)
}

/// Reads a tightly packed accessor as raw 32-bit words: float bits for
/// `VEC2` or `VEC3` floats, values for unsigned scalar indices.
fn read_accessor(
    doc: &serde_json::Value,
    bin: &[u8],
    index: u64,
    expected: &str,
) -> Option<Vec<u32>> {
    let acc = &doc["accessors"][index as usize];
    if acc["type"] != expected {
        return None;
    }
    let view = &doc["bufferViews"][acc["bufferView"].as_u64()? as usize];
    if view["buffer"].as_u64().unwrap_or(0) != 0 {
        return None;
    }
    let count = acc["count"].as_u64()? as usize;
    let (width, size) = match (acc["type"].as_str()?, acc["componentType"].as_u64()?) {
        ("VEC3", 5126) => (3, 4),
        ("VEC2", 5126) => (2, 4),
        ("SCALAR", 5125) => (1, 4),
        ("SCALAR", 5123) => (1, 2),
        ("SCALAR", 5121) => (1, 1),
        _ => return None,
    };
    if view
        .get("byteStride")
        .is_some_and(|s| s.as_u64() != Some(width * size as u64))
    {
        return None;
    }
    let start = (view["byteOffset"].as_u64().unwrap_or(0) as usize)
        .checked_add(acc["byteOffset"].as_u64().unwrap_or(0) as usize)?;
    let len = count.checked_mul(width as usize * size)?;
    let view_end = (view["byteOffset"].as_u64().unwrap_or(0) as usize)
        .checked_add(view["byteLength"].as_u64()? as usize)?;
    if start.checked_add(len)? > view_end {
        return None;
    }
    let bytes = bin.get(start..start + len)?;
    Some(match size {
        4 => bytes
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
        2 => bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as u32)
            .collect(),
        _ => bytes.iter().map(|&b| b as u32).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Level;
    use crate::sim::maps::CollisionMesh;
    use serde_json::json;

    /// A scene in the converter's layout: one primitive per material with
    /// float positions and `u32` indices.
    /// A primitive: material name, alpha mask, positions, indices.
    type Prim<'a> = (&'a str, bool, &'a [[f32; 3]], &'a [u32]);

    fn scene(prims: &[Prim]) -> Vec<u8> {
        let mut bin = Vec::new();
        let (mut views, mut accessors, mut materials, mut primitives) =
            (vec![], vec![], vec![], vec![]);
        for (i, (name, mask, positions, indices)) in prims.iter().enumerate() {
            let mut view = |bytes: Vec<u8>, ty: &str, ct: u32, count: usize| {
                views
                    .push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()}));
                bin.extend_from_slice(&bytes);
                accessors.push(json!({"bufferView": views.len() - 1, "componentType": ct, "count": count, "type": ty}));
                accessors.len() - 1
            };
            let pos = view(
                positions
                    .iter()
                    .flatten()
                    .flat_map(|c| c.to_le_bytes())
                    .collect(),
                "VEC3",
                5126,
                positions.len(),
            );
            let idx = view(
                indices.iter().flat_map(|c| c.to_le_bytes()).collect(),
                "SCALAR",
                5125,
                indices.len(),
            );
            let mut m = json!({"name": name});
            if *mask {
                m["alphaMode"] = json!("MASK");
            }
            materials.push(m);
            primitives
                .push(json!({"attributes": {"POSITION": pos}, "indices": idx, "material": i}));
        }
        let doc = json!({
            "asset": {"version": "2.0"},
            "nodes": [{"mesh": 0, "name": "MapVisualRoot"}],
            "meshes": [{"primitives": primitives}],
            "materials": materials,
            "buffers": [{"byteLength": bin.len()}],
            "bufferViews": views,
            "accessors": accessors,
        });
        let mut json = serde_json::to_vec(&doc).unwrap();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut out = Vec::new();
        out.extend_from_slice(&GLB_MAGIC.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&((12 + 8 + json.len() + 8 + bin.len()) as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
        out.extend_from_slice(&json);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        out.extend_from_slice(&bin);
        out
    }

    fn quad(x: f32) -> [[f32; 3]; 4] {
        [[x, 0., 0.], [x + 1., 0., 0.], [x + 1., 0., 1.], [x, 0., 1.]]
    }

    fn legacy_map(vertices: Vec<[f32; 3]>, indices: Vec<[u32; 3]>) -> MapFile {
        let mut map = crate::sim::maps::fixture(Level::Range);
        map.collision_mesh = Some(CollisionMesh {
            vertices,
            indices,
            materials: vec![],
            tri_materials: vec![],
        });
        map
    }

    fn surface(map: &MapFile, tri: usize) -> &str {
        let mesh = map.collision_mesh.as_ref().unwrap();
        &mesh.materials[mesh.tri_materials[tri] as usize]
    }

    #[test]
    fn grass_cards_leave_the_collision_mesh_and_the_rest_get_their_material() {
        let grass = quad(0.);
        let wall = quad(2.);
        let fence = quad(4.);
        let atlas = quad(6.);
        let glb = scene(&[
            ("mp06_grass_hirez2.rsb", true, &grass, &[0, 2, 1, 0, 3, 2]),
            ("castle_wall_brick.rsb", false, &wall, &[0, 2, 1, 0, 3, 2]),
            ("chain_fence.rsb", true, &fence, &[0, 2, 1, 0, 3, 2]),
            ("mp06_texset_07.rsb", true, &atlas, &[0, 2, 1, 0, 3, 2]),
        ]);
        // The collision mesh shares one vertex list and winds the other way,
        // as the old converter wrote it; one triangle has no scene match.
        let vertices: Vec<[f32; 3]> = [grass, wall, fence, atlas]
            .iter()
            .flatten()
            .copied()
            .chain([[9., 9., 9.]])
            .collect();
        let mut indices = vec![];
        for q in 0..4u32 {
            let b = q * 4;
            indices.extend([[b, b + 1, b + 2], [b, b + 2, b + 3]]);
        }
        indices.push([0, 4, 16]);
        let mut map = legacy_map(vertices, indices);

        let repair = repair_legacy_collision(&mut map, &glb).expect("repaired");
        assert_eq!(
            repair,
            Repair {
                dropped: 2,
                classified: 6,
                unmatched: 1
            }
        );
        let mesh = map.collision_mesh.as_ref().unwrap();
        assert_eq!(mesh.indices.len(), 7);
        assert!(
            mesh.indices.iter().all(|t| !t.iter().all(|&i| i < 4)),
            "grass removed"
        );
        assert_eq!(surface(&map, 0), "stone", "brick wall");
        assert_eq!(
            surface(&map, 2),
            "metal",
            "structural masked fence stays solid"
        );
        assert_eq!(
            surface(&map, 4),
            "stone",
            "an unknown masked atlas, such as gappy palisade planks, stays solid stone"
        );
        assert_eq!(surface(&map, 6), "stone", "unmatched triangle stays solid");
        map.to_range(Level::Range)
            .expect("the repaired layout validates and builds a world");
    }

    #[test]
    fn a_combined_tree_keeps_only_its_trunk() {
        // A vertical trunk strip from y 0 to 1 and a canopy card from 4 to 10.
        let tree = [
            [0., 0., 0.],
            [0.2, 0., 0.],
            [0.2, 1., 0.],
            [0., 1., 0.],
            [-2., 6., -2.],
            [2., 6., -2.],
            [2., 6., 2.],
            [-2., 10., 2.],
        ];
        let glb = scene(&[(
            "mp06_bigtree01.rsb",
            true,
            &tree,
            &[0, 2, 1, 0, 3, 2, 4, 6, 5, 4, 7, 6],
        )]);
        let mut map = legacy_map(
            tree.to_vec(),
            vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]],
        );
        let repair = repair_legacy_collision(&mut map, &glb).unwrap();
        assert_eq!(repair.dropped, 2);
        assert_eq!(
            map.collision_mesh.as_ref().unwrap().indices,
            vec![[0, 1, 2], [0, 2, 3]]
        );
        assert_eq!(surface(&map, 0), "wood");
    }

    #[test]
    fn labelled_grass_and_laundry_allow_passage_but_a_masked_fence_stops_players_and_shots() {
        let card = |x| [[x, 30., -1.], [x, 32., -1.], [x, 32., 1.], [x, 30., 1.]];
        let (grass, cloth, fence) = (card(0.), card(2.), card(4.));
        let ix = &[0, 2, 1, 0, 3, 2];
        let glb = scene(&[
            ("mp06_grass_hirez2.rsb", true, &grass, ix),
            ("mp06_alpha_1.rsb", true, &cloth, ix),
            ("chain_fence.rsb", true, &fence, ix),
        ]);
        let mut map = legacy_map(
            [grass, cloth, fence].concat(),
            vec![
                [0, 1, 2],
                [0, 2, 3],
                [4, 5, 6],
                [4, 6, 7],
                [8, 9, 10],
                [8, 10, 11],
            ],
        );
        let mesh = map.collision_mesh.as_mut().unwrap();
        mesh.materials = vec!["stone".into(), "grass".into()];
        mesh.tri_materials = vec![0, 0, 1, 1, 1, 0];
        let before = map.to_range(Level::Range).unwrap();
        let at = |x| Vec3::new(x, 30.1, 0.);
        assert!(before.overlaps(at(0.), 1.75));
        assert_eq!(repair_legacy_collision(&mut map, &glb).unwrap().dropped, 4);
        assert_eq!(repair_legacy_collision(&mut map, &glb), None);
        assert_eq!(map.collision_mesh.as_ref().unwrap().tri_materials, [1, 0]);
        let world = map.to_range(Level::Range).unwrap();
        for step in -10..=35 {
            assert!(world.fits(at(step as f32 * 0.1), 1.75));
        }
        assert!(world.overlaps(at(4.), 1.75));
        let hit = world.ray(at(-1.) + Vec3::Y, Vec3::X, 6.).unwrap();
        assert!((hit.point.x - 4.).abs() < 0.001);
    }

    #[test]
    fn current_packages_and_unreadable_scenes_are_left_alone() {
        let wall = quad(0.);
        let glb = scene(&[("stone_wall.rsb", false, &wall, &[0, 2, 1, 0, 3, 2])]);
        let mut map = legacy_map(wall.to_vec(), vec![[0, 1, 2], [0, 2, 3]]);
        let before = map.collision_mesh.clone();
        assert_eq!(repair_legacy_collision(&mut map, b"not a scene"), None);
        assert_eq!(
            repair_legacy_collision(&mut map, &glb[..glb.len() - 4]),
            None
        );
        assert_eq!(map.collision_mesh, before);

        let mesh = map.collision_mesh.as_mut().unwrap();
        mesh.materials = vec!["grass".into()];
        mesh.tri_materials = vec![0, 0];
        let current = map.collision_mesh.clone();
        assert_eq!(repair_legacy_collision(&mut map, &glb), None);
        assert_eq!(map.collision_mesh, current);
    }
}
