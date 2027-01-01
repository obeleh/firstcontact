//! Mesh overrides belong to a placement, never to the shared source asset.
//! Respawning the map from its revision also restores the originals on undo.
use super::{scene, surface_pick::Receiver};
use crate::sim::maps::design_data::{MeshEdit, MeshTarget};
use bevy::{
    camera::primitives::{Aabb, MeshAabb},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

#[derive(Component)]
pub(crate) struct MeshAddress(pub MeshTarget);

impl MeshAddress {
    pub fn detail(index: usize, primitive: usize) -> Self {
        Self(MeshTarget {
            kind: "detail".into(),
            index,
            primitive,
        })
    }

    pub fn imported(model: Option<usize>, primitive: usize) -> Self {
        Self(MeshTarget {
            kind: if model.is_some() { "model" } else { "scene" }.into(),
            index: model.unwrap_or(0),
            primitive,
        })
    }
}

// World instances may arrive while a different preview is being rendered.
// Carry just the edits for this particular root through the async load.
#[derive(Component)]
pub(super) struct ImportedEdits(pub Vec<MeshEdit>);

pub(super) fn attach(root: &mut EntityCommands, edits: &[MeshEdit], model: Option<usize>) {
    let kind = if model.is_some() { "model" } else { "scene" };
    let matching: Vec<_> = edits
        .iter()
        .filter(|e| e.target.kind == kind && e.target.index == model.unwrap_or(0))
        .cloned()
        .collect();
    if !matching.is_empty() {
        root.insert(ImportedEdits(matching));
    }
}

#[derive(Component)]
pub(super) struct Pending(pub MeshEdit);

pub(super) fn plugin(app: &mut App) {
    app.add_systems(PostUpdate, apply_imported);
}

#[allow(clippy::type_complexity)]
fn apply_imported(
    mut query: Query<(
        Entity,
        &Pending,
        &mut Mesh3d,
        &mut MeshMaterial3d<StandardMaterial>,
        Option<&mut Receiver>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    assets: Res<AssetServer>,
    mut commands: Commands,
) {
    for (entity, Pending(edit), mut mesh, mut material, receiver) in &mut query {
        if !meshes.contains(&mesh.0) || !materials.contains(&material.0) {
            continue;
        }
        let mut entity = commands.entity(entity);
        entity.remove::<Pending>();
        let finish_source = materials.get(&material.0).unwrap();
        mesh.0 = imported_geometry(&mut meshes, &mesh.0, edit, finish_source);
        material.0 = finish(
            &mut materials,
            &mut images,
            &assets,
            &material.0,
            edit,
            true,
        );
        let bounds = meshes.get(&mesh.0).and_then(MeshAabb::get_aabb);
        if let Some(bb) = bounds {
            entity.insert(bb);
        }
        if let Some(mut receiver) = receiver {
            receiver.source = mesh.0.clone();
            receiver.bounds = bounds;
        }
    }
}

// The shader displaces each edited vertex from the original by its local
// delta times the tube or card scale. Inflate the original plant-space box
// conservatively instead of culling against the reference mesh.
pub(super) fn plant_bounds(
    mut bounds: Aabb,
    scale: f32,
    meshes: &Assets<Mesh>,
    source: &Handle<Mesh>,
    edit: Option<&MeshEdit>,
) -> Aabb {
    if let Some(edit) = edit.filter(|e| !e.positions.is_empty())
        && let Some(VertexAttributeValues::Float32x3(xyz)) = meshes
            .get(source)
            .and_then(|m| m.attribute(Mesh::ATTRIBUTE_POSITION))
    {
        let mut delta = Vec3::ZERO;
        for (&i, &point) in &edit.positions {
            if let Some(&old) = xyz.get(i) {
                delta = delta.max((Vec3::from(point) - Vec3::from(old)).abs());
            }
        }
        bounds.half_extents += bevy::math::Vec3A::from(delta * scale);
    }
    bounds
}

fn imported_geometry(
    meshes: &mut Assets<Mesh>,
    source: &Handle<Mesh>,
    edit: &MeshEdit,
    material: &StandardMaterial,
) -> Handle<Mesh> {
    // Needle sprays use upward-facing normals independent of the card planes.
    // Rebuilding them from triangles darkens even untouched trees in the batch.
    let cards = material.cull_mode.is_none() && matches!(material.alpha_mode, AlphaMode::Mask(_));
    edit_geometry(meshes, source, edit, false, cards)
}

pub(super) fn geometry(
    meshes: &mut Assets<Mesh>,
    source: &Handle<Mesh>,
    edit: &MeshEdit,
    vertex_tint: bool,
) -> Handle<Mesh> {
    edit_geometry(meshes, source, edit, vertex_tint, false)
}

fn edit_geometry(
    meshes: &mut Assets<Mesh>,
    source: &Handle<Mesh>,
    edit: &MeshEdit,
    vertex_tint: bool,
    preserve_normals: bool,
) -> Handle<Mesh> {
    let tint = edit.color.filter(|_| vertex_tint);
    let add_uvs = (edit.texture.is_some() || edit.jpeg.is_some() || !edit.uvs.is_empty())
        && meshes
            .get(source)
            .is_some_and(|mesh| !mesh.contains_attribute(Mesh::ATTRIBUTE_UV_0));
    if edit.hidden_triangles.is_empty()
        && edit.positions.is_empty()
        && edit.uvs.is_empty()
        && tint.is_none()
        && !add_uvs
    {
        return source.clone();
    }
    let Some(mut mesh) = meshes.get(source).cloned() else {
        return source.clone();
    };
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return source.clone();
    }
    if let Some(VertexAttributeValues::Float32x3(xyz)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for (&i, &point) in &edit.positions {
            if let Some(slot) = xyz.get_mut(i) {
                *slot = point;
            }
        }
    }
    if add_uvs {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0f32; 2]; mesh.count_vertices()]);
    }
    if let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for (&i, &point) in &edit.uvs {
            if let Some(slot) = uv.get_mut(i) {
                *slot = point;
            }
        }
    }
    // The bamboo spray shader reads vertex colour directly. The other
    // instanced primitives take their tint from the placement buffer.
    if let Some(rgb) = tint
        && let Some(VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        let color = scene::color(rgb).to_linear().to_f32_array();
        for c in colors {
            for i in 0..3 {
                c[i] *= color[i];
            }
        }
    }
    if !edit.positions.is_empty()
        && (!preserve_normals || !mesh.contains_attribute(Mesh::ATTRIBUTE_NORMAL))
    {
        mesh.compute_normals();
    }
    if mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT)
        && (!edit.positions.is_empty() || !edit.uvs.is_empty())
    {
        let _ = mesh.generate_tangents();
    }
    // Degenerate the selected faces after normal generation so source
    // triangle IDs and all neighbouring attributes stay stable.
    if !edit.hidden_triangles.is_empty() {
        let mut indices: Vec<u32> = match mesh.indices() {
            Some(data) => data.iter().map(|i| i as u32).collect(),
            None => (0..mesh.count_vertices() as u32).collect(),
        };
        for &[start, end] in &edit.hidden_triangles {
            if let Some(range) = indices.get_mut(start * 3..end * 3) {
                for face in range.as_chunks_mut::<3>().0 {
                    *face = [face[0]; 3];
                }
            }
        }
        mesh.insert_indices(Indices::U32(indices));
    }
    meshes.add(mesh)
}

pub(super) fn finish(
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    assets: &AssetServer,
    source: &Handle<StandardMaterial>,
    edit: &MeshEdit,
    plain: bool,
) -> Handle<StandardMaterial> {
    let color = edit.color.filter(|_| plain);
    if color.is_none() && edit.roughness.is_none() && edit.texture.is_none() && edit.jpeg.is_none()
    {
        return source.clone();
    }
    let Some(mut material) = materials.get(source).cloned() else {
        return source.clone();
    };
    if let Some(roughness) = edit.roughness {
        material.perceptual_roughness = roughness;
    }
    if let Some(rgb) = color {
        material.base_color = scene::color(rgb).with_alpha(material.base_color.alpha());
    }
    let texture = if let Some(texture) = &edit.texture {
        Some(scene::load_repeating_texture(
            assets,
            scene::texture_asset_path(texture),
        ))
    } else if let Some(tile) = edit
        .jpeg
        .as_deref()
        .and_then(|v| crate::sim::maps::surface_tile(v).ok())
    {
        let mut image = Image::new(
            Extent3d {
                width: tile.width(),
                height: tile.height(),
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            tile.into_raw(),
            TextureFormat::Rgba8UnormSrgb,
            default(),
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        Some(images.add(image))
    } else {
        None
    };
    if let Some(texture) = texture {
        material.base_color_texture = Some(texture);
        material.normal_map_texture = None;
        material.depth_map = None;
    }
    materials.add(material)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_faces_keep_source_and_other_triangle_ids() {
        let mut meshes = Assets::<Mesh>::default();
        let edit: MeshEdit = serde_json::from_value(serde_json::json!({
            "target":{"kind":"scene","index":0,"primitive":1},
            "hidden_triangles":[[0,1]]
        }))
        .unwrap();
        assert!(!edit.empty());
        for indexed in [true, false] {
            let mut mesh = Mesh::from(Rectangle::new(1., 1.));
            if !indexed {
                mesh.duplicate_vertices();
            }
            let source = meshes.add(mesh);
            let result =
                imported_geometry(&mut meshes, &source, &edit, &StandardMaterial::default());
            let indices = |handle: &Handle<Mesh>| {
                let mesh = meshes.get(handle).unwrap();
                mesh.indices()
                    .map(|data| data.iter().collect::<Vec<_>>())
                    .unwrap_or_else(|| (0..mesh.count_vertices()).collect())
            };
            let before = indices(&source);
            let after = indices(&result);
            assert_ne!(before[0], before[1]);
            assert_eq!(after[..3], [before[0]; 3]);
            assert_eq!(after[3..], before[3..]);
        }
    }

    #[test]
    fn moving_a_masked_spray_preserves_authored_normals_only_on_cards() {
        let mut meshes = Assets::<Mesh>::default();
        let mut spray = Mesh::from(Rectangle::new(1., 1.));
        spray.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0_f32, 0.8, 0.6]; 4]);
        let source = meshes.add(spray);
        let edit: MeshEdit = serde_json::from_value(serde_json::json!({
            "target":{"kind":"scene","index":0,"primitive":57},
            "positions":{"0":[1., 2., 3.]}
        }))
        .unwrap();
        for (alpha_mode, preserve) in [(AlphaMode::Mask(0.4), true), (AlphaMode::Opaque, false)] {
            let material = StandardMaterial {
                alpha_mode,
                cull_mode: None,
                ..default()
            };
            let edited = imported_geometry(&mut meshes, &source, &edit, &material);
            let original = meshes.get(&source).unwrap();
            let result = meshes.get(&edited).unwrap();
            let bytes = |mesh: &Mesh, attr| mesh.attribute(attr).unwrap().get_bytes().to_vec();
            assert_ne!(
                bytes(original, Mesh::ATTRIBUTE_POSITION),
                bytes(result, Mesh::ATTRIBUTE_POSITION)
            );
            assert_eq!(
                bytes(original, Mesh::ATTRIBUTE_NORMAL) == bytes(result, Mesh::ATTRIBUTE_NORMAL),
                preserve
            );
        }
    }

    #[test]
    fn sparse_override_preserves_shared_source_and_expands_shader_bounds() {
        let mut meshes = Assets::<Mesh>::default();
        let original = meshes.add(Rectangle::new(1., 1.));
        let edit: MeshEdit = serde_json::from_value(serde_json::json!({
            "target":{"kind":"detail","index":12,"primitive":1},
            "positions":{"0":[1., 2., 3.]},
            "uvs":{"1":[0.25, 0.75]}
        }))
        .unwrap();
        let bounds = plant_bounds(Aabb::default(), 2., &meshes, &original, Some(&edit));
        assert_eq!(bounds.half_extents.z, 6.);
        let edited = geometry(&mut meshes, &original, &edit, true);
        let source = meshes.get(&original).unwrap();
        let result = meshes.get(&edited).unwrap();
        for (attr, i) in [(Mesh::ATTRIBUTE_POSITION, 0), (Mesh::ATTRIBUTE_UV_0, 1)] {
            let before = source.attribute(attr).unwrap().get_bytes();
            let after = result.attribute(attr).unwrap().get_bytes();
            let width = before.len() / source.count_vertices();
            assert_eq!(before[..i * width], after[..i * width]);
            assert_ne!(
                before[i * width..(i + 1) * width],
                after[i * width..(i + 1) * width]
            );
            assert_eq!(before[(i + 1) * width..], after[(i + 1) * width..]);
        }
    }
}
