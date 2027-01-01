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

/// Draw the generated ground until a scene supplies its own complete skin.
#[derive(Component)]
pub(super) struct Ground;

/// Tile indices are local and the renderer discards their CPU data.
/// Design tools address vertices in the original imported primitive.
#[derive(Component)]
pub(super) struct TileSource(pub Handle<Mesh>);

// Some converted scenes lay a painted copy of the heightfield over the
// generated one. Require identical horizontal coordinates, diagonals and
// winding, with every vertex slightly higher. Extra faces after the grid
// are fine. Missing data, gaps or a different surface keep the fallback.
fn covers_ground(skin: &Mesh, ground: &Mesh) -> bool {
    fn positions(mesh: &Mesh) -> Option<&[[f32; 3]]> {
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
            .ok()?
            .as_float3()
    }
    let (Some(top), Some(base), Ok(a), Ok(b)) = (
        positions(skin),
        positions(ground),
        skin.try_indices(),
        ground.try_indices(),
    ) else {
        return false;
    };
    skin.primitive_topology() == PrimitiveTopology::TriangleList
        && !skin.has_morph_targets()
        && !skin.contains_attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        && top.len() >= base.len()
        && a.len() >= b.len()
        && top
            .iter()
            .zip(base)
            .all(|(p, q)| p[0] == q[0] && p[2] == q[2] && p[1] > q[1] && p[1] - q[1] < 0.05)
        && a.iter().take(b.len()).eq(b.iter())
}

/// Run once per imported map scene. Share the resulting meshes between
/// instances and retain each instance's transform, visibility and material.
pub(super) fn partition(
    ready: On<WorldInstanceReady>,
    (children, edits): (Query<&Children>, Query<&super::mesh_edit::ImportedEdits>),
    nodes: Query<(&Transform, &ChildOf, Option<&Visibility>)>,
    ground: Query<(Entity, &Mesh3d, &ChildOf), With<Ground>>,
    parts: Query<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>,
    (materials, mut meshes): (Res<Assets<StandardMaterial>>, ResMut<Assets<Mesh>>),
    mut commands: Commands,
) {
    let mut cache = HashMap::new();
    let edits = edits.get(ready.entity).ok();
    for (primitive, entity) in children
        .iter_descendants(ready.entity)
        .filter(|e| parts.contains(*e))
        .enumerate()
    {
        let Ok((source, material)) = parts.get(entity) else {
            continue;
        };
        // Changing the draw order of transparent surfaces changes the image.
        let Some(finish) = materials.get(&material.0) else {
            continue;
        };
        if !matches!(finish.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)) {
            continue;
        }
        if finish.alpha_mode == AlphaMode::Opaque
            && let Ok((floor, base, parent)) = ground.single()
            && let (Some(top), Some(bottom)) = (meshes.get(&source.0), meshes.get(&base.0))
            && covers_ground(top, bottom)
        {
            // Both meshes must use the same local coordinates. The scene
            // may have several nested nodes and propagation runs later.
            let mut at = entity;
            while let Ok((pose, next, visibility)) = nodes.get(at) {
                if *pose != Transform::IDENTITY || visibility == Some(&Visibility::Hidden) {
                    break;
                }
                at = next.parent();
                if at == parent.parent() {
                    commands.entity(floor).insert(Visibility::Hidden);
                    break;
                }
            }
        }
        // An edited primitive must retain its source vertex indices.
        if edits.is_some_and(|e| e.0.iter().any(|e| e.target.primitive == primitive)) {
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
                .insert((first.clone(), TileSource(source.0.clone())))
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
fn ground_needs_an_opaque_copy_of_every_triangle_above_it() {
    let panel = |height, indices: Vec<u16>| {
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_POSITION,
                vec![
                    [0., height, 0.],
                    [1., height, 0.],
                    [0., height, 1.],
                    [1., height, 1.],
                ],
            )
            .with_inserted_indices(Indices::U16(indices))
    };
    let faces = vec![0, 2, 1, 1, 2, 3];
    let base = panel(0., faces.clone());
    assert!(covers_ground(&panel(0.016, faces.clone()), &base));
    assert!(!covers_ground(&panel(-0.02, faces.clone()), &base));
    assert!(!covers_ground(&panel(0.016, vec![0, 2, 1]), &base));
    assert!(!covers_ground(&panel(0.016, vec![0, 2, 3, 0, 3, 1]), &base));
    let mut dipped = panel(0.016, faces);
    if let Some(VertexAttributeValues::Float32x3(p)) =
        dipped.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        p[3][1] = -0.02;
    }
    assert!(!covers_ground(&dipped, &base));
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
