//! Face-local decals. Clip once at load so marks never bleed onto nearby
//! geometry and work without a camera depth prepass.
use super::{Range, mural::fbm, scene::color};
use crate::sim::maps::{DecalData, DecalPattern, DecalTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

#[derive(Component)]
pub(super) struct SurfaceMark;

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

#[derive(Clone, Copy)]
struct Vertex {
    pos: Vec3,
    normal: Vec3,
    uv: Vec2,
}

// Clip in projected UV space before tiling. A repeating sampler would
// otherwise extend a small patch to both edges of a large triangle.
fn clip(vertices: &mut Vec<Vertex>, tmp: &mut Vec<Vertex>) {
    for axis in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
        clip_plane(vertices, tmp, |v| v.uv.dot(axis) - axis.min_element());
    }
}

fn clip_plane(vertices: &mut Vec<Vertex>, tmp: &mut Vec<Vertex>, distance: impl Fn(Vertex) -> f32) {
    let Some(mut a) = vertices.last().copied() else {
        return;
    };
    tmp.clear();
    for &b in vertices.iter() {
        let (x, y) = (distance(a), distance(b));
        if (x < 0.) != (y < 0.) {
            let t = x / (x - y);
            tmp.push(Vertex {
                pos: a.pos.lerp(b.pos, t),
                normal: a.normal.lerp(b.normal, t),
                uv: a.uv.lerp(b.uv, t),
            });
        }
        if y >= 0. {
            tmp.push(b);
        }
        a = b;
    }
    std::mem::swap(tmp, vertices);
}

fn transform_uv(mesh: &mut Mesh, decal: &DecalData) {
    if let Some(bevy::mesh::VertexAttributeValues::Float32x2(points)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        let rotation = Mat2::from_angle(decal.rotation_deg.to_radians());
        for p in points {
            *p = (rotation * ((Vec2::from(*p) - Vec2::splat(0.5)) * Vec2::from(decal.repeat))
                + Vec2::splat(0.5)
                + Vec2::from(decal.uv_offset))
            .into();
        }
    }
}

#[derive(Component)]
pub(super) struct Pending(DecalData);

// World instances arrive after map setup. Resolve once transforms have
// propagated, including on an incremental details-only preview.
pub(super) fn resolve_imported(
    pending: Query<(Entity, &Pending)>,
    receivers: Query<(&super::surface_pick::Receiver, &GlobalTransform)>,
    loaded: Query<&super::surface_pick::Imported, With<super::surface_pick::Loaded>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    map: Res<Range>,
) {
    for (entity, Pending(d)) in &pending {
        let DecalTarget::Mesh {
            model, primitive, ..
        } = d.target
        else {
            continue;
        };
        let Some((part, pose)) = receivers
            .iter()
            .find(|(r, _)| r.model == model && r.primitive == primitive)
        else {
            if loaded.iter().any(|root| root.0 == model) {
                commands.entity(entity).despawn();
            }
            continue;
        };
        let Some(source) = meshes.get(&part.source) else {
            continue;
        };
        let mut mark = commands.entity(entity);
        mark.remove::<Pending>();
        if let Some(mut mesh) =
            projection(source, Vec3::ONE, d, Some(pose.affine()), part.two_sided)
        {
            if d.finish.is_some() {
                transform_uv(&mut mesh, d);
            }
            mark.insert(Mesh3d(meshes.add(mesh)));
            if let Some(name) = &part.object {
                let hidden = map.5.scene_objects.get(name).is_some_and(|o| o.removed);
                mark.insert((
                    super::scene::SceneObjectNode(name.clone()),
                    if hidden {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    },
                ));
            }
        }
    }
}

fn projected(source: &Mesh, size: Vec3, decal: &DecalData) -> Option<Mesh> {
    projection(source, size, decal, None, false)
}

fn projection(
    source: &Mesh,
    size: Vec3,
    decal: &DecalData,
    pose: Option<bevy::math::Affine3A>,
    two_sided: bool,
) -> Option<Mesh> {
    use bevy::mesh::{Indices, PrimitiveTopology};
    // Include the relief of timber siding, but stop before the opposite wall.
    const DEPTH: f32 = 0.075;
    let positions = source.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let normals = source.attribute(Mesh::ATTRIBUTE_NORMAL)?.as_float3()?;
    let (origin, right, up) = if let DecalTarget::Mesh { point, normal, .. } = decal.target {
        let n = Vec3::from(normal);
        let reference = if n.y.abs() > 0.99 { -Vec3::Z } else { Vec3::Y };
        let r = reference.cross(n).normalize();
        (Vec3::from(point), r, n.cross(r))
    } else {
        let (r, u) = decal.face.axes();
        (Vec3::ZERO, r, u)
    };
    let normal = right.cross(up);
    let shading_transform = pose.map(|p| p.matrix3.inverse().transpose());
    let position = |i: usize| {
        let p = Vec3::from(positions[i]);
        pose.map_or(p, |t| t.transform_point3(p))
    };
    let indices: Vec<_> = source
        .indices()
        .map_or_else(|| (0..positions.len()).collect(), |i| i.iter().collect());
    let (mut points, mut shading, mut uv, mut kept) = (vec![], vec![], vec![], vec![]);
    let (mut polygon, mut scratch) = (Vec::with_capacity(8), Vec::with_capacity(8));
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(position);
        if pose.is_some() && [a, b, c].iter().all(|p| (*p - origin).dot(normal) > DEPTH) {
            continue;
        }
        if pose.is_some() && [a, b, c].iter().all(|p| (*p - origin).dot(normal) < -DEPTH) {
            continue;
        }
        let facing = (b - a).cross(c - a).dot(normal);
        if facing == 0. || (facing < 0. && !two_sided) {
            continue;
        }
        polygon.clear();
        for &i in triangle {
            let pos = position(i);
            let p = pos * size - origin;
            let xy = (Vec2::new(right.dot(p), up.dot(p)) - Vec2::from(decal.offset))
                / Vec2::from(decal.size);
            polygon.push(Vertex {
                pos,
                normal: shading_transform.map_or_else(
                    || Vec3::from(normals[i]),
                    |t| Vec3::from(t * bevy::math::Vec3A::from(normals[i])),
                ),
                uv: Vec2::new(0.5 + xy.x, 0.5 - xy.y),
            });
        }
        if facing < 0. {
            polygon.reverse();
        }
        clip(&mut polygon, &mut scratch);
        if pose.is_some() {
            for axis in [normal, -normal] {
                clip_plane(&mut polygon, &mut scratch, |v| {
                    DEPTH - (v.pos - origin).dot(axis)
                });
            }
        }
        if polygon.len() < 3 {
            continue;
        }
        let first = points.len() as u32;
        for i in 2..polygon.len() as u32 {
            kept.extend([first, first + i - 1, first + i]);
        }
        for v in &polygon {
            // Clipping changes interpolation and depth rounding on Metal.
            let lift = if pose.is_some() {
                normal * 0.0005
            } else {
                Vec3::ZERO
            };
            points.push((v.pos + lift).to_array());
            let n = if two_sided && v.normal.dot(normal) < 0. {
                -v.normal
            } else {
                v.normal
            };
            shading.push(n.normalize_or_zero().to_array());
            uv.push(v.uv.to_array());
        }
    }
    if kept.is_empty() {
        return None;
    }
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, shading)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
            .with_inserted_indices(Indices::U32(kept)),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    map: &Range,
    assets: &AssetServer,
    receivers: &HashMap<usize, Option<Handle<Mesh>>>,
) {
    let mut masks = HashMap::new();
    let mut finishes = HashMap::<&str, Handle<Image>>::new();
    for decal in &map.5.decals {
        let (mut mesh, pose) = match decal.target {
            DecalTarget::Mesh { .. } => (
                Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default()),
                Transform::IDENTITY,
            ),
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
        let mut roughness = 0.94;
        let mut metallic = 0.;
        let texture = if let Some(id) = decal.finish.as_deref() {
            let finish = &map.5.design.finishes[id];
            roughness = finish.roughness;
            metallic = finish.metallic;
            transform_uv(&mut mesh, decal);
            finishes.entry(id).or_insert_with(|| {
                if let Some(texture) = &finish.texture {
                    return super::scene::load_repeating_texture(
                        assets,
                        super::scene::texture_asset_path(texture),
                    );
                }
                use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
                let Ok(tile) =
                    crate::sim::maps::surface_tile(finish.jpeg.as_deref().unwrap_or_default())
                else {
                    return Handle::default();
                };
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
                images.add(image)
            })
        } else {
            masks
                .entry(decal.pattern)
                .or_insert_with(|| images.add(mask(decal.pattern)))
        };
        let mut mark = commands.spawn((
            SurfaceMark,
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: color(decal.color).with_alpha(decal.opacity),
                base_color_texture: Some(texture.clone()),
                alpha_mode: AlphaMode::Blend,
                // Transparent draws sort by camera depth of the mesh centre plus bias.
                // Keep small weathering marks above a solid finish as the camera moves.
                // The fractional offset leaves the integer raster bias unchanged.
                depth_bias: match (decal.target, decal.pattern) {
                    (DecalTarget::Mesh { .. }, DecalPattern::Grime | DecalPattern::Runoff) => 2.5,
                    _ => 2.,
                },
                perceptual_roughness: roughness,
                metallic,
                ..default()
            })),
            pose,
            bevy::light::NotShadowCaster,
        ));
        if matches!(decal.target, DecalTarget::Mesh { .. }) {
            mark.insert(Pending(decal.clone()));
        } else {
            mark.insert(Mesh3d(meshes.add(mesh)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imported_decal_clips_in_world_metres_and_rejects_rear_layer() {
        let d:DecalData=serde_json::from_str(r#"{"target":{"mesh":{"model":3,"primitive":2,"point":[4,2,1],"normal":[1,0,0]}},"face":"front","size":[0.5,0.3],"offset":[0,0],"pattern":"solid","color":0,"opacity":1}"#).unwrap();
        let pose = Transform::from_xyz(4., 2., 1.)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
            .with_scale(Vec3::new(4., 2., 1.));
        let plane = Mesh::from(Rectangle::default());
        let mark = projection(&plane, Vec3::ONE, &d, Some(pose.compute_affine()), false).unwrap();
        for p in mark.triangles().unwrap().flat_map(|t| t.vertices) {
            assert!(
                (p.x - 4.0005).abs() < 1e-5
                    && (p.y - 2.).abs() <= 0.15001
                    && (p.z - 1.).abs() <= 0.25001
            );
        }
        let rear = pose.with_translation(Vec3::new(3.9, 2., 1.));
        assert!(projection(&plane, Vec3::ONE, &d, Some(rear.compute_affine()), false).is_none());
    }

    #[test]
    fn cylindrical_decal_only_covers_the_facing_half() {
        use crate::sim::maps::DecalFace;
        let decal = DecalData {
            finish: None,
            repeat: [1.; 2],
            uv_offset: [0.; 2],
            rotation_deg: 0.,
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
