use super::*;
use crate::sim::maps::design_data::{MeshEdit, MeshTarget};
use bevy::mesh::{PrimitiveTopology, VertexAttributeValues};

#[derive(Deserialize)]
struct Page {
    target: MeshTarget,
    offset: usize,
    count: usize,
}

fn lookup<'a>(
    target: &MeshTarget,
    meshes: Option<&'a Assets<Mesh>>,
    parts: &Addressed,
) -> Result<(&'a Mesh, Mat4), String> {
    let (_, tile, mesh, receiver, lod, transform) = parts
        .iter()
        .find(|(a, ..)| &a.0 == target)
        .ok_or("Primitive unavailable. Pin once the artwork has loaded.")?;
    let mesh = meshes
        .and_then(|m| m.get(source(mesh, tile, receiver, lod)))
        .ok_or("Mesh is loading")?;
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList
        || mesh
            .try_attribute_option(Mesh::ATTRIBUTE_POSITION)
            .map_err(|_| "Mesh vertex data unavailable")?
            .and_then(|a| a.as_float3())
            .is_none()
    {
        return Err("Expected triangle geometry with XYZ positions".into());
    }
    Ok((mesh, transform.to_matrix()))
}

pub(super) fn check(
    edit: &MeshEdit,
    meshes: Option<&Assets<Mesh>>,
    parts: &Addressed,
) -> Result<(), String> {
    if edit.empty() {
        return Ok(());
    }
    let (mesh, _) = lookup(&edit.target, meshes, parts)?;
    let n = mesh.count_vertices();
    let triangles = mesh.indices().map_or(n, |indices| indices.len()) / 3;
    if edit
        .hidden_triangles
        .iter()
        .any(|range| range[1] > triangles)
    {
        return Err("Triangle outside this primitive".into());
    }
    if edit
        .positions
        .keys()
        .chain(edit.uvs.keys())
        .any(|&i| i >= n)
    {
        return Err("Vertex outside this primitive".into());
    }
    if (edit.texture.is_some() || edit.jpeg.is_some())
        && !mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0)
        && edit.uvs.is_empty()
    {
        return Err("Provide UV coordinates for this unwrapped texture".into());
    }
    Ok(())
}

pub(super) fn inspect(
    message: &str,
    file: &MapFile,
    meshes: Option<&Assets<Mesh>>,
    parts: &Addressed,
    selection: u64,
) -> Result<Value, String> {
    let Page {
        target,
        offset,
        count,
    } = serde_json::from_str(message).map_err(|e| e.to_string())?;
    if !(1..=128).contains(&count) || offset > 10_000_000 {
        return Err("Invalid mesh page".into());
    }
    let (mesh, world) = lookup(&target, meshes, parts)?;
    let xyz = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|a| a.as_float3())
        .unwrap();
    let uv = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(v)) => Some(v),
        _ => None,
    };
    let vertices: Vec<_> = xyz
        .iter()
        .enumerate()
        .skip(offset)
        .take(count)
        .map(|(i, p)| json!({"index":i,"position":p,"uv":uv.and_then(|v|v.get(i))}))
        .collect();
    let n = mesh.indices().map_or(xyz.len(), |i| i.len());
    let indices: Vec<_> = if let Some(idx) = mesh.indices() {
        idx.iter().skip(3 * offset).take(3 * count).collect()
    } else {
        (3 * offset..n).take(3 * count).collect()
    };
    let (triangles, _) = indices.as_chunks::<3>();
    let active = file
        .design
        .mesh_edits
        .iter()
        .find(|e| e.target == target)
        .map(|e| {
            json!({
                "hidden_triangles": e.hidden_triangles, "positions": e.positions, "uvs": e.uvs,
                "color": e.color, "texture": e.texture, "roughness": e.roughness,
                "custom_texture": e.jpeg.is_some()
            })
        });
    let primitives: std::collections::BTreeSet<_> = parts
        .iter()
        .filter(|(a, ..)| a.0.kind == target.kind && a.0.index == target.index)
        .map(|(a, ..)| a.0.primitive)
        .collect();
    Ok(
        json!({"target":target,"selection":selection,"primitives":primitives,"vertex_count":xyz.len(),"triangle_count":n/3,"offset":offset,"vertices":vertices,"triangles":triangles,"entity_matrix_columns":world.to_cols_array_2d(),"override":active}),
    )
}

#[test]
fn inspection_uses_original_vertices_after_tile_extraction() {
    use crate::client::{mesh_edit::MeshAddress, scenery_tiles::TileSource};
    use bevy::{asset::RenderAssetUsages, ecs::system::RunSystemOnce};

    let mut world = World::new();
    let mut meshes = Assets::<Mesh>::default();
    let original = meshes.add(
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0., 0., 0.]; 6]),
    );
    let mut tile = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[1., 0., 0.]; 3]);
    tile.take_gpu_data().unwrap();
    let entity = world
        .spawn((
            MeshAddress::imported(None, 59),
            Mesh3d(meshes.add(tile)),
            TileSource(original),
        ))
        .id();
    world.insert_resource(meshes);
    let read = |parts: Addressed, meshes: Res<Assets<Mesh>>| {
        let target = MeshAddress::imported(None, 59);
        lookup(&target.0, Some(&meshes), &parts).map(|(mesh, _)| mesh.count_vertices())
    };
    assert_eq!(world.run_system_once(read).unwrap(), Ok(6));
    world.entity_mut(entity).remove::<TileSource>();
    assert!(world.run_system_once(read).unwrap().is_err());
}
