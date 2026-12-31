//! Halves the size of the normals and tangents the GPU reads per vertex.
//!
//! Each vertex is read again in every shadow cascade, the depth prepass and
//! the main pass. Normals and tangents shrink from 12 and 16 bytes to an
//! octahedral 4 bytes each, which the mesh shaders decode with
//! `decompress_vertex`. Only the copy sent to the render world is changed:
//! main-world meshes keep their plain float normals for terrain shading,
//! facade batching and the other code that edits them.

use bevy::{
    prelude::*,
    render::{
        ExtractSchedule, RenderApp,
        mesh::RenderMesh,
        render_asset::{AssetExtractionSystems, ExtractedAssets},
    },
};

pub(super) fn install(app: &mut App) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(ExtractSchedule, compress.after(AssetExtractionSystems));
    }
}

fn compress(mut meshes: ResMut<ExtractedAssets<RenderMesh>>) {
    for (_, mesh) in &mut meshes.extracted {
        pack(mesh);
    }
}

/// Morph targets displace float normals, so those meshes stay as they are.
/// A mesh without float normals or tangents keeps that attribute unchanged.
fn pack(mesh: &mut Mesh) {
    if mesh.has_morph_targets() {
        return;
    }
    let _ = mesh.compress_normals();
    let _ = mesh.compress_tangents();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::{VertexAttributeValues, VertexFormat, octahedral_decode_signed};

    #[test]
    fn the_render_copy_carries_four_byte_normals_that_decode_to_the_originals() {
        let mut mesh = Sphere::new(1.).mesh().uv(8, 6);
        mesh.generate_tangents().unwrap();
        let before = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .unwrap()
            .as_float3()
            .unwrap()
            .to_vec();
        pack(&mut mesh);
        let format = |id| {
            mesh.attributes()
                .find(|(a, _)| a.id == id)
                .map(|(a, _)| a.format)
        };
        assert_eq!(
            format(Mesh::ATTRIBUTE_NORMAL.id),
            Some(VertexFormat::Snorm16x2)
        );
        assert_eq!(
            format(Mesh::ATTRIBUTE_TANGENT.id),
            Some(VertexFormat::Snorm16x2)
        );
        let Some(VertexAttributeValues::Snorm16x2(packed)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("normals were not packed")
        };
        for (n, p) in before.iter().zip(packed) {
            let decoded = octahedral_decode_signed(Vec2::new(p[0] as f32, p[1] as f32) / 32767.);
            assert!(
                decoded.distance(Vec3::from_array(*n)) < 1e-3,
                "{n:?} came back as {decoded}"
            );
        }
    }
}
