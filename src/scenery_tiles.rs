//! A single material on an imported landscape can span hundreds of metres.
//! Its bounds then touch every shadow cascade and all six sides of a muzzle
//! flash. Give the camera and lights smaller pieces to cull independently.
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::{Aabb, MeshAabb},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    world_serialization::WorldInstanceReady,
};
use std::collections::{BTreeMap, HashMap};

const TILE: f32 = 16.;
const MIN_TRIANGLES: usize = 1_700;

/// Run once per imported map scene. Share the resulting meshes between
/// instances and retain each instance's transform, visibility and material.
pub(super) fn partition(
    ready: On<WorldInstanceReady>,
    children: Query<&Children>,
    parts: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>,
    materials: Res<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    let mut cache = HashMap::new();
    for entity in children.iter_descendants(ready.entity) {
        let Ok((source, material)) = parts.get(entity) else {
            continue;
        };
        // Changing the draw order of transparent surfaces changes the image.
        if !materials
            .get(&material.0)
            .is_some_and(|m| matches!(m.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)))
        {
            continue;
        }
        let pieces = cache.entry(source.id()).or_insert_with(|| {
            meshes
                .get(&source.0)
                .and_then(split)
                .unwrap_or_default()
                .into_iter()
                .map(|(mesh, bounds)| (Mesh3d(meshes.add(mesh)), bounds))
                .collect::<Vec<_>>()
        });
        if let Some((first, rest)) = pieces.split_first() {
            commands
                .entity(entity)
                .insert(first.clone())
                .with_children(|parts| {
                    for (mesh, bounds) in rest {
                        parts.spawn((mesh.clone(), *bounds, material.clone()));
                    }
                });
        }
    }
}

/// Assign each whole triangle to the tile containing its centroid. Bounds
/// come from the actual vertices, including those outside the tile.
fn split(source: &Mesh) -> Option<Vec<(Mesh, Aabb)>> {
    let indices = source.try_indices().ok()?;
    if source.primitive_topology() != PrimitiveTopology::TriangleList
        || indices.len() < 3 * MIN_TRIANGLES
        || !indices.len().is_multiple_of(3)
        || source.has_morph_targets()
    {
        return None;
    }
    let vertices = source.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let p = |i: usize| vertices.get(i).copied().map(Vec3::from_array);
    let mut tiles = BTreeMap::new();
    let mut iter = indices.iter();
    while let (Some(a), Some(b), Some(c)) = (iter.next(), iter.next(), iter.next()) {
        let center = (p(a)? + p(b)? + p(c)?) / (3. * TILE);
        let key = (center.x.floor() as i32, center.z.floor() as i32);
        tiles.entry(key).or_insert_with(Vec::new).extend([a, b, c]);
    }
    // A sparse mesh would trade too few triangles for many extra draws.
    if tiles.len() < 2 || indices.len() / 3 < tiles.len() * 64 {
        return None;
    }

    let mut remap = vec![u32::MAX; vertices.len()];
    let mut pieces = Vec::with_capacity(tiles.len());
    for tile in tiles.into_values() {
        let mut original = Vec::new();
        let mut local = Vec::with_capacity(tile.len());
        for index in tile {
            if remap[index] == u32::MAX {
                remap[index] = original.len() as u32;
                original.push(index);
            }
            local.push(remap[index]);
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        );
        for (attr, values) in source.attributes() {
            use VertexAttributeValues::*;
            if values.len() != vertices.len() {
                return None;
            }
            // Leave skinning, packed attributes and other layouts intact.
            let values = match values {
                Float32x2(v) => Float32x2(original.iter().map(|&i| v[i]).collect()),
                Float32x3(v) => Float32x3(original.iter().map(|&i| v[i]).collect()),
                Float32x4(v) => Float32x4(original.iter().map(|&i| v[i]).collect()),
                _ => return None,
            };
            mesh.insert_attribute(*attr, values);
        }
        mesh.insert_indices(Indices::U32(local));
        mesh.compress_indices();
        let bounds = mesh.get_aabb()?;
        pieces.push((mesh, bounds));
        for index in original {
            remap[index] = u32::MAX;
        }
    }
    Some(pieces)
}

#[test]
fn triangles_crossing_a_tile_edge_keep_their_winding_uvs_and_full_bounds() {
    let vertices = [[-3., 0., 0.], [1., 0., 0.], [-1., 0., 1.], [3., 0., 1.]];
    let uv = [[0., 0.], [1., 0.], [0., 1.], [1., 1.]];
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices.to_vec())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv.to_vec())
        .with_inserted_indices(Indices::U16([0, 1, 2, 2, 1, 3].repeat(MIN_TRIANGLES / 2)));
    let pieces = split(&mesh).unwrap();
    assert_eq!(pieces.len(), 2);
    for ((part, bounds), expected) in pieces.iter().zip([[0, 1, 2], [2, 1, 3]]) {
        let positions = part
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let Some(VertexAttributeValues::Float32x2(coords)) = part.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing UVs");
        };
        assert_eq!(positions.len(), 3);
        assert!(bounds.min().x < 0. && bounds.max().x > 0.);
        let indices = part.indices().unwrap();
        assert_eq!(indices.len(), 3 * (MIN_TRIANGLES / 2));
        for (i, j) in indices.iter().zip(expected.into_iter().cycle()) {
            assert_eq!(positions[i], vertices[j]);
            assert_eq!(coords[i], uv[j]);
        }
    }

    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(vec![[0; 4]; 4]),
    );
    assert!(split(&mesh).is_none());
}
