//! Face-local decals. Clip once at load so marks never bleed onto nearby
//! geometry and work without a camera depth prepass.
use super::{Range, mural::fbm, scene::color};
use crate::sim::maps::{DecalData, DecalPattern, DecalTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

fn mask(pattern: DecalPattern) -> Image {
    const N: u32 = 256;
    let mut pixels = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let uv = Vec2::new(x as f32, y as f32) / (N - 1) as f32;
            let p = uv * 2. - Vec2::ONE;
            let grain = fbm(uv * 72., 2);
            let cloud = fbm(uv * 5., 5);
            let stain = match pattern {
                DecalPattern::Solid => 1.,
                DecalPattern::Grime => 1. - p.length() + (cloud - 0.5) * 1.6,
                DecalPattern::Runoff => {
                    let streak = fbm(uv * Vec2::new(37., 1.8), 4);
                    (streak - 0.4) * 2.6 + cloud - uv.y - p.x * p.x
                }
            };
            let edge = ((1. - p.abs().max_element()) * 10.).clamp(0., 1.);
            let alpha = (stain + (grain - 0.5) * 0.45).clamp(0., 1.) * edge;
            pixels.extend([255, 255, 255, (alpha * 255.) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: N,
            height: N,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

fn panel(half: Vec2, offset: Vec2, size: Vec2) -> (Mesh, Vec2) {
    let origin = offset - size * 0.5;
    let lo = origin.max(-half);
    let hi = (offset + size * 0.5).min(half);
    let mut mesh = Mesh::from(Rectangle::from_size(hi - lo));
    // Crop the UVs with the face instead of squeezing the whole mark into it.
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        for [u, v] in uvs {
            *u = (lo.x - origin.x + *u * (hi.x - lo.x)) / size.x;
            *v = 1. - (hi.y - origin.y - *v * (hi.y - lo.y)) / size.y;
        }
    }
    (mesh, (lo + hi) * 0.5)
}

/// Project onto the actual outward-facing triangles of a prop. The mask
/// has transparent borders and clamps outside the projected rectangle.
fn projected(source: &Mesh, size: Vec3, decal: &DecalData) -> Option<Mesh> {
    use bevy::mesh::{Indices, PrimitiveTopology};
    let positions = source.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let normals = source.attribute(Mesh::ATTRIBUTE_NORMAL)?.as_float3()?;
    let (right, up) = decal.face.axes();
    let normal = right.cross(up);
    let uv: Vec<_> = positions
        .iter()
        .map(|&v| {
            let p = Vec3::from(v) * size;
            let xy = (Vec2::new(right.dot(p), up.dot(p)) - Vec2::from(decal.offset))
                / Vec2::from(decal.size);
            [0.5 + xy.x, 0.5 - xy.y]
        })
        .collect();
    let indices: Vec<_> = source
        .indices()
        .map_or_else(|| (0..positions.len()).collect(), |i| i.iter().collect());
    let mut kept = Vec::new();
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let [p, q, r] = [a, b, c].map(|i| Vec3::from(positions[i]));
        if (q - p).cross(r - p).dot(normal) <= 0. {
            continue;
        }
        if (0..2).any(|axis| {
            [a, b, c].iter().all(|&i| uv[i][axis] <= 0.)
                || [a, b, c].iter().all(|&i| uv[i][axis] >= 1.)
        }) {
            continue;
        }
        kept.extend([a as u32, b as u32, c as u32]);
    }
    if kept.is_empty() {
        return None;
    }
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.to_vec())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals.to_vec())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_indices(Indices::U32(kept)),
    )
}

pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    map: &Range,
    assets:&AssetServer,
    receivers: &HashMap<usize, Option<Handle<Mesh>>>,
) {
    let mut masks = HashMap::new();
    let mut finishes=HashMap::<&str,Handle<Image>>::new();
    for decal in &map.5.decals {
        let (mut mesh, pose) = match decal.target {
            DecalTarget::Solid(index) => {
                let Some(solid) = map.0.get(index).filter(|s| !s.disabled) else {
                    continue;
                };
                let (right, up) = decal.face.axes();
                let normal = right.cross(up);
                let half = |axis: Vec3| solid.size.dot(axis).abs() * 0.5;
                let (mesh, centre) = panel(
                    Vec2::new(half(right), half(up)),
                    decal.offset.into(),
                    decal.size.into(),
                );
                // Batched walls and rotated panels round depth differently on
                // Metal. Lift the panel half a millimetre to prevent dropout.
                let local = Transform::from_translation(
                    right * centre.x + up * centre.y + normal * (half(normal) + 0.0005),
                )
                .with_rotation(Quat::from_mat3(&Mat3::from_cols(right, up, normal)));
                (mesh, solid.pose.mul_transform(local))
            }
            DecalTarget::Decoration(index) => {
                let Some(source) = receivers
                    .get(&index)
                    .and_then(Option::as_ref)
                    .and_then(|h| meshes.get(h))
                else {
                    continue;
                };
                let prop = &map.5.decorations[index];
                let size = Vec3::from(prop.mesh_scale());
                let Some(mesh) = projected(source, size, decal) else {
                    continue;
                };
                (
                    mesh,
                    Transform::from_translation(prop.pos.into())
                        .with_rotation(Quat::from_array(prop.rot))
                        .with_scale(size),
                )
            }
        };
        let mut roughness=0.94;
        let mut metallic=0.;
        let texture=if let Some(id)=decal.finish.as_deref(){
            let finish=&map.5.design.finishes[id];
            roughness=finish.roughness;
            metallic=finish.metallic;
            if let Some(bevy::mesh::VertexAttributeValues::Float32x2(points))=mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0){
                let rotation=Mat2::from_angle(decal.rotation_deg.to_radians());
                for p in points {
                    *p=(rotation*((Vec2::from(*p)-Vec2::splat(0.5))*Vec2::from(decal.repeat))+Vec2::splat(0.5)+Vec2::from(decal.uv_offset)).into();
                }
            }
            finishes.entry(id).or_insert_with(||{
                if let Some(texture)=&finish.texture{
                    return super::scene::load_repeating_texture(assets,super::scene::texture_asset_path(texture));
                }
                use bevy::image::{ImageSampler,ImageAddressMode,ImageSamplerDescriptor};
                let Ok(tile)=crate::sim::maps::surface_tile(finish.jpeg.as_deref().unwrap_or_default()) else{return Handle::default()};
                let mut image=Image::new(Extent3d{width:tile.width(),height:tile.height(),depth_or_array_layers:1},TextureDimension::D2,tile.into_raw(),TextureFormat::Rgba8UnormSrgb,default());
                image.sampler=ImageSampler::Descriptor(ImageSamplerDescriptor{address_mode_u:ImageAddressMode::Repeat,address_mode_v:ImageAddressMode::Repeat,..ImageSamplerDescriptor::linear()});
                images.add(image)
            })
        }else{
            masks.entry(decal.pattern).or_insert_with(||images.add(mask(decal.pattern)))
        };
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color(decal.color).with_alpha(decal.opacity),
                base_color_texture: Some(texture.clone()),
                alpha_mode: AlphaMode::Blend,
                depth_bias: 2.,
                perceptual_roughness: roughness,
                metallic,
                ..default()
            })),
            pose,
            bevy::light::NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cylindrical_decal_only_covers_the_facing_half() {
        use crate::sim::maps::DecalFace;
        let decal = DecalData {
            finish:None, repeat:[1.;2], uv_offset:[0.;2], rotation_deg:0.,
            target: DecalTarget::Decoration(0),
            face: DecalFace::Front,
            size: [1., 1.],
            offset: [0., 0.],
            pattern: DecalPattern::Grime,
            opacity: 1.,
            color: 0,
        };
        let cylinder = Mesh::from(Cylinder::new(0.5, 1.));
        let mark = projected(&cylinder, Vec3::ONE, &decal).unwrap();
        let triangles: Vec<_> = mark.triangles().unwrap().collect();
        assert!(!triangles.is_empty());
        assert!(
            triangles
                .iter()
                .flat_map(|t| t.vertices)
                .all(|p| p.z >= -1e-5 && (p.x.hypot(p.z) - 0.5).abs() < 1e-5)
        );
    }

    #[test]
    fn decal_at_top_right_keeps_bottom_left_quarter() {
        let (mesh, centre) = panel(Vec2::ONE, Vec2::ONE, Vec2::splat(2.));
        assert_eq!(centre, Vec2::splat(0.5));
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!()
        };
        assert!(uv.contains(&[0., 1.]) && uv.contains(&[0.5, 0.5]));
        assert!(uv.iter().all(|[u, v]| *u <= 0.5 && *v >= 0.5));
    }
}
