//! Bake a low-frequency floor response into vertex colours at scene creation.
//! The normal and roughness maps still respond to moving lights.
use super::*;
use bevy::mesh::{Indices, PrimitiveTopology};

/// The width of one pass of the mower over the Embassy's lawns, in metres.
/// Whole passes fill the strips beside the building exactly.
const PASS: f32 = 1.65;

/// The width of one repeat of embassy-lawn.jpg, in metres.
pub(super) const TURF: f32 = 1.6;

/// Whether the gardeners mow the lawn here in stripes. They do all round the
/// Embassy; the playground behind it keeps its plain, rougher grass.
pub(super) fn striped(z: f32) -> bool {
    z > -48.9
}

/// Which way the grass lies on the Embassy's lawns: 1 where the mower went
/// away from the gate, -1 where it came back. Passes run north to south.
pub(super) fn mown(x: f32) -> f32 {
    let along = (x / PASS).rem_euclid(2.);
    // Neighbouring passes mix over a hand's width at each seam.
    let seam = along.fract().min(1. - along.fract()) * 16.;
    seam.min(1.) * if along < 1. { 1. } else { -1. }
}

/// Grid lines across a lawn: close together at the seams between passes.
fn passes(centre: f32, width: f32) -> Vec<f32> {
    let (from, to) = (centre - width * 0.5, centre + width * 0.5);
    let first = (from / PASS).floor() as i32;
    let last = (to / PASS).ceil() as i32;
    let mut lines = vec![0.];
    for k in first..=last {
        for step in [0., 0.06, 0.21, 0.36, 0.5, 0.64, 0.79, 0.94] {
            let x = (k as f32 + step) * PASS;
            if x > from + 0.01 && x < to - 0.01 {
                lines.push((x - from) / width);
            }
        }
    }
    lines.push(1.);
    lines
}

pub(super) fn floor(size: Vec3, repeats: Vec3, origin: Vec3, map: &Range, lawn: bool) -> Mesh {
    let count = |d: f32| (d * 4.).ceil().clamp(2., 112.) as u32;
    let nz = count(size.z);
    let striped = lawn && striped(origin.z);
    let columns = if striped {
        passes(origin.x, size.x)
    } else {
        let nx = count(size.x);
        (0..=nx).map(|x| x as f32 / nx as f32).collect()
    };
    let nx = columns.len() as u32 - 1;
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let walls: Vec<_> = map
        .0
        .iter()
        .filter(|s| {
            let d = (s.pose.translation - origin).abs() - (size + s.size) * 0.5;
            !s.collision_only && s.size.y > 0.45 && d.y < 0.25 && d.x < 3. && d.z < 3.
        })
        .take(96)
        .collect();
    for z in 0..=nz {
        for (x, &u) in (0..).zip(&columns) {
            let v = z as f32 / nz as f32;
            let local = vec3(u - 0.5, 0.5, v - 0.5);
            let p = local * size + origin;
            pos.push(local.to_array());
            uv.push(if striped {
                [p.x / TURF, p.z / TURF]
            } else if lawn {
                [p.x / 3.5, p.z / 3.5]
            } else {
                [u * repeats.x, v * repeats.z]
            });
            let mut distance = 3.0_f32;
            for s in &walls {
                let q = s.pose.rotation.inverse() * (p - s.pose.translation);
                let d = (q.abs() - s.size * 0.5).max(Vec3::ZERO);
                distance = distance.min(d.length());
            }
            let shade = 1. - 0.44 * (-distance * 3.).exp() - 0.20 * (-distance * 0.75).exp();
            let tint = if striped {
                // Fed, watered and rolled: no dry rim, hardly any patchiness,
                // and light or dark by the way the mower laid the grass.
                let variation = 2. * super::sky::fbm_3d(p * 0.9, 3) - 1.;
                let lay = 0.5 + 0.5 * mown(p.x);
                vec3(0.50, 0.58, 0.54).lerp(vec3(1.16, 1.14, 1.04), lay) * (1. + 0.06 * variation)
            } else if lawn {
                let edge = ((0.5 - local.x.abs()) * size.x).min((0.5 - local.z.abs()) * size.z);
                let variation = 2. * super::sky::fbm_3d(p * 1.7, 4) - 1.;
                let dry = (1. - edge * 2.5 + variation * 0.38).clamp(0., 1.);
                vec3(0.82, 0.69, 0.54).lerp(vec3(1.33, 0.64, 0.38), dry) * (0.9 + 0.16 * variation)
            } else {
                let mut fill = Vec3::splat(0.70);
                for light in map.5.lights.iter().take(48) {
                    let delta = Vec3::from_array(light.pos) - p;
                    let r2 = delta.length_squared().max(1.);
                    if delta.y > 0. && r2 < light.range * light.range {
                        let fade = (1. - r2 / (light.range * light.range)).powi(2);
                        fill += Vec3::from_array(light.color)
                            * (light.intensity / 1e6 * fade * delta.y / r2.sqrt() / r2 * 6.0);
                    }
                }
                fill.min(Vec3::splat(1.28))
            };
            colors.push((tint * shade).extend(1.).to_array());
            if x < nx && z < nz {
                let a = z * (nx + 1) + x;
                let b = a + nx + 1;
                indices.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; pos.len()])
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));
    mesh.generate_tangents().unwrap();
    mesh
}

// Eight honed limestone slabs per repeat. Separate mineral colour, bevel
// normals and polish so a vein never reads as a gouge in grazing light.
pub(super) fn stone(images: &mut Assets<Image>) -> StandardMaterial {
    use bevy::image::ImageAddressMode::Repeat;
    use bevy::render::render_resource::TextureFormat;
    const N: u32 = 512;
    let mut albedo = Vec::new();
    let mut normals = Vec::new();
    let mut roughness = Vec::new();
    for y in 0..N {
        for x in 0..N {
            let p = vec2(x as f32 + 0.5, y as f32 + 0.5) / 64.;
            let tile = p.floor();
            let q = p - tile;
            let edge = (q - 0.5).abs();
            let bevel = ((edge - 0.474) * 39.).max(Vec2::ZERO);
            let slope = bevel * (q - 0.5).signum();
            let seed = tile.x + tile.y * 8.;
            let n = super::sky::fbm_3d(vec3(q.x * 4. + q.y * 2., q.y * 1.6, seed), 5);
            let vein = (1. - (n - 0.44).abs() * 18.).max(0.);
            let value = 213. + (n - 0.5) * 75. - vein * 23. + (seed * 17.).sin() * 5.
                - bevel.max_element() * 54.;
            albedo.extend([value as u8, (value - 5.) as u8, (value - 12.) as u8, 255]);
            normals.extend([
                (128. + slope.x * 18.) as u8,
                (128. - slope.y * 18.) as u8,
                254,
                255,
            ]);
            roughness.extend([
                255,
                (175. + n * 31. + bevel.max_element() * 58.) as u8,
                255,
                255,
            ]);
        }
    }
    let image = |data: &[u8]| super::surfaces::make_linear_map_image(data, N, N, Repeat, Repeat);
    let mut base = image(&albedo);
    base.texture_descriptor.format = TextureFormat::Rgba8UnormSrgb;
    StandardMaterial {
        base_color_texture: Some(images.add(base)),
        normal_map_texture: Some(images.add(image(&normals))),
        metallic_roughness_texture: Some(images.add(image(&roughness))),
        perceptual_roughness: 0.63,
        reflectance: 0.26,
        ..default()
    }
}

/// Sample the hall once, from standing height. Broad reflections only:
/// a small cubemap integrates the room's permanent lamps and wall colours.
/// No view-dependent screen capture, sky contribution or moving actors.
pub(super) fn probe(
    map: &Range,
    origin: Vec3,
    size: Vec3,
    images: &mut Assets<Image>,
) -> impl Bundle {
    use bevy::light::{EnvironmentMapLight, LightProbe};
    use bevy::render::render_resource::{
        TextureFormat, TextureViewDescriptor, TextureViewDimension,
    };
    let eye = origin + Vec3::Y * 1.6;
    let directions = |n: usize| {
        (0..6 * n * n).map(move |i| {
            let s = |k: usize| (k % n) as f32 * 2. / n as f32 + 1. / n as f32 - 1.;
            let (u, v) = (s(i), s(i / n));
            match i / (n * n) {
                0 => vec3(1., -v, -u),
                1 => vec3(-1., -v, u),
                2 => vec3(u, 1., v),
                3 => vec3(u, -1., -v),
                4 => vec3(u, -v, 1.),
                _ => vec3(-u, -v, -1.),
            }
        })
    };
    let samples: Vec<_> = directions(8)
        .map(|d| {
            let dir = d.normalize();
            let radiance = map
                .ray_solids_indexed(eye, dir, 25.)
                .map_or(Vec3::ZERO, |hit| {
                    let c = super::scene::color(map.0[hit.surface].color).to_linear();
                    let mut flux = Vec3::ZERO;
                    for light in map.5.lights.iter().take(48) {
                        let delta = Vec3::from_array(light.pos) - hit.point;
                        let r = delta.length().max(0.1);
                        let cos = delta.dot(hit.normal) / r;
                        if cos > 0.
                            && r < light.range
                            && map
                                .ray_solids_indexed(
                                    hit.point + hit.normal * 0.02,
                                    delta / r,
                                    r - 0.04,
                                )
                                .is_none()
                        {
                            flux += Vec3::from_array(light.color)
                                * (cos * light.intensity / 1e5 / (1. + r * r));
                        }
                    }
                    (vec3(c.red, c.green, c.blue) * flux).min(Vec3::ONE)
                });
            (dir, radiance, 1. / d.length().powi(3))
        })
        .collect();
    // Integrate over the hemisphere for diffuse bounce. Broaden the specular
    // lobe at each mip, weighting by each sample's solid angle.
    let mut cube = |diffuse: bool| {
        let levels = if diffuse { 1 } else { 4 };
        let mut bytes = Vec::new();
        for level in 0..levels {
            let power = if diffuse { 1 } else { [48, 16, 5, 1][level] };
            for d in directions(8 >> level) {
                let n = d.normalize();
                let mut sum = Vec3::ZERO;
                let mut total = 0.;
                for &(ray, c, area) in &samples {
                    let w = n.dot(ray).max(0.).powi(power) * area;
                    sum += w * c;
                    total += w;
                }
                let c = sum * (255. / total);
                bytes.extend([c.x as u8, c.y as u8, c.z as u8, 255]);
            }
        }
        let mut img = Image::default();
        img.texture_descriptor.size.width = 8;
        img.texture_descriptor.size.height = 8;
        img.texture_descriptor.size.depth_or_array_layers = 6;
        img.texture_descriptor.format = TextureFormat::Rgba8Unorm;
        img.texture_descriptor.mip_level_count = levels as u32;
        img.data_order = bevy::render::render_resource::TextureDataOrder::MipMajor;
        img.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        img.data = Some(bytes);
        images.add(img)
    };
    (
        LightProbe::new(),
        EnvironmentMapLight {
            diffuse_map: cube(true),
            specular_map: cube(false),
            intensity: 1650.,
            ..default()
        },
        Transform::from_translation(eye).with_scale(vec3(size.x, 3.3, size.z)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embassy_bounce_has_six_lit_faces_and_complete_reflection_mips() {
        let map = Level::Embassy.build();
        let mut images = Assets::<Image>::default();
        let mut world = World::new();
        let entity = world.spawn(probe(
            &map,
            vec3(0., 0.005, -29.),
            vec3(25.6, 0.01, 21.6),
            &mut images,
        ));
        let light = entity.get::<bevy::light::EnvironmentMapLight>().unwrap();
        for (handle, texels) in [
            (&light.diffuse_map, 64),
            (&light.specular_map, 64 + 16 + 4 + 1),
        ] {
            let image = images.get(handle).unwrap();
            let bytes = image.data.as_ref().unwrap();
            assert_eq!(bytes.len(), 6 * texels * 4);
            for face in bytes[..6 * 64 * 4].as_chunks::<{ 64 * 4 }>().0 {
                assert!(face.as_chunks::<4>().0.iter().any(|pixel| pixel[0] > 0));
            }
        }
    }
}
