//! Bake a low-frequency floor response into vertex colours at scene creation.
//! The normal and roughness maps still respond to moving lights.
use super::*;
use bevy::mesh::{Indices, PrimitiveTopology};

/// The width of one pass of the mower over the Embassy's lawns, in metres.
/// Whole passes fill the strips beside the building exactly.
const PASS: f32 = 1.65;

/// The Embassy's centre line, which the passes are laid out from.
const CENTRE: f32 = 7.;

/// The width of one repeat of embassy-lawn.jpg, in metres.
pub(super) const TURF: f32 = 1.6;

/// Whether the gardeners mow the lawn here in stripes. They do all round the
/// Embassy; the playground behind it keeps its plain, rougher grass.
pub(super) fn striped(z: f32) -> bool {
    z > -48.9
}

/// How the turf looks at one spot on the Embassy's lawns.
pub(super) struct Turf {
    /// Which way the grass lies: 1 where the mower went away from the gate,
    /// -1 where it came back, and near 0 where it has sprung up again.
    pub lay: f32,
    /// 0 for fed, green grass, 1 for a patch that dried out in the sun.
    pub dry: f32,
    /// 0 for even turf, 1 for a deep green patch of clover.
    pub clover: f32,
}

/// Passes run north to south. A person pushed the mower, so the seams wander
/// a little and some stretches have stood up since.
pub(super) fn turf(p: Vec2) -> Turf {
    // Between -1 and 1, and mostly near the middle.
    let noise =
        |scale: Vec2, layer: f32| 2. * super::sky::fbm_3d((p * scale).extend(layer), 3) - 1.;
    let wander = 0.16 * noise(vec2(0.35, 0.28), 3.7);
    let along = ((p.x + wander - CENTRE) / PASS).rem_euclid(2.);
    // Neighbouring passes mix over a foot's width at each seam.
    let seam = (along.fract().min(1. - along.fract()) * 8.).min(1.);
    let kept = (1.1 + 0.8 * noise(vec2(0.45, 0.30), 11.3)).clamp(0.6, 1.);
    let above = |value: f32, from: f32, to: f32| ((value - from) / (to - from)).clamp(0., 1.);
    Turf {
        lay: seam * kept * if along < 1. { 1. } else { -1. },
        dry: above(noise(Vec2::splat(0.55), 23.1), 0.05, 0.5),
        clover: above(noise(Vec2::splat(0.8), 41.9), 0.15, 0.4),
    }
}

/// Grid lines over a striped lawn, from 0 to 1: an even grid fine enough for
/// the wandering seams, with two more lines along each side for the worn rim.
fn mesh_lines(length: f32) -> Vec<f32> {
    let n = (length / 0.14).ceil().max(2.) as u32;
    let mut lines: Vec<f32> = (0..=n).map(|i| i as f32 / n as f32).collect();
    for d in [0.035, 0.08] {
        lines.extend([d / length, 1. - d / length]);
    }
    lines.sort_by(f32::total_cmp);
    lines
}

/// The playground lawn's two southern corners are round. The granite edging of
/// make-embassy-park.py (`ROUND`, 3.2 m) covers the cut.
const LAWN_CORNER: f32 = 3.25;

/// Pulls a point of the playground lawn that lies outside a round corner back
/// onto the curve; `None` when it already lies on the grass.
fn round_corner(local: Vec3, size: Vec3) -> Option<Vec3> {
    let p = vec2(local.x, local.z) * vec2(size.x, size.z);
    let centre = vec2(size.x, size.z) * 0.5 - LAWN_CORNER + 0.05;
    let out = vec2(p.x.abs(), p.y) - centre;
    if out.min_element() <= 0. || out.length() <= LAWN_CORNER {
        return None;
    }
    let q = centre + out.normalize() * LAWN_CORNER;
    Some(vec3(q.x.copysign(p.x) / size.x, local.y, q.y / size.z))
}

pub(super) fn floor(size: Vec3, repeats: Vec3, origin: Vec3, map: &Range, lawn: bool) -> Mesh {
    let count = |d: f32| (d * 4.).ceil().clamp(2., 112.) as u32;
    let striped = lawn && striped(origin.z);
    let lines = |length: f32| {
        if striped {
            return mesh_lines(length);
        }
        let n = count(length);
        (0..=n).map(|i| i as f32 / n as f32).collect()
    };
    let (columns, rows) = (lines(size.x), lines(size.z));
    let (nx, nz) = (columns.len() as u32 - 1, rows.len() as u32 - 1);
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let mut outside = Vec::new();
    let walls: Vec<_> = map
        .0
        .iter()
        .filter(|s| {
            let d = (s.pose.translation - origin).abs() - (size + s.size) * 0.5;
            !s.collision_only && s.size.y > 0.45 && d.y < 0.25 && d.x < 3. && d.z < 3.
        })
        .take(96)
        .collect();
    // What the mower cannot reach: walls, kerbs, stepping stones, tree pits.
    let mut rims: Vec<(Vec2, Vec2)> = Vec::new();
    if striped {
        let boxes = map
            .0
            .iter()
            .filter(|s| !s.collision_only && s.name != "lawn")
            .map(|s| (s.pose.translation, s.size))
            .chain(
                map.5
                    .decorations
                    .iter()
                    .filter(|d| d.size[0].max(d.size[2]) < 1.3)
                    .map(|d| (Vec3::from_array(d.pos), Vec3::from_array(d.size))),
            );
        for (at, extent) in boxes {
            let (low, high) = (at.y - extent.y * 0.5, at.y + extent.y * 0.5);
            let apart = (at - origin).xz().abs() - (size + extent).xz() * 0.5;
            if low < 0.03 && high > 0.007 && apart.max_element() < 0.5 {
                rims.push((at.xz(), extent.xz() * 0.5));
            }
        }
    }
    for (z, &v) in (0..).zip(&rows) {
        for (x, &u) in (0..).zip(&columns) {
            let mut local = vec3(u - 0.5, 0.5, v - 0.5);
            let cut = (lawn && !striped)
                .then(|| round_corner(local, size))
                .flatten();
            outside.push(cut.is_some());
            local = cut.unwrap_or(local);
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
                // Light or dark by the way the mower laid the grass. A kept
                // lawn, but a living one: it dries, grows clover and wears
                // thin where the mower and the watering cannot reach.
                let spot = turf(p.xz());
                let fine = 2. * super::sky::fbm_3d(p * 2.6, 3) - 1.;
                let rim = rims.iter().fold(3.0_f32, |d, (at, half)| {
                    d.min(((p.xz() - at).abs() - half).max(Vec2::ZERO).length())
                });
                // The outer walls keep the rain and the sun off, and the
                // trees drop their needles there: thin, uneven grass.
                let lawns = vec4(p.x + 12.8, 26.8 - p.x, p.z + 44.8, -10.2 - p.z);
                let outer = lawns.min_element().max(0.);
                let patchy = 2. * super::sky::fbm_3d(p * 1.3 + Vec3::Y * 7.3, 4) - 1.;
                let thin = (0.75 + 1.9 * patchy - 0.75 * outer).clamp(0., 1.);
                // Here and there a scalped or trodden spot in the open.
                let spots = 2. * super::sky::fbm_3d(p * 1.9 + Vec3::Y * 3.1, 3) - 1.;
                let scalped = ((spots - 0.24) * 5.).clamp(0., 1.);
                let bare = (1. - (rim + 0.22 * fine) / 0.24).clamp(0., 1.);
                let yellow = (1. - (rim + 0.5 * fine) / 0.55).clamp(0., 1.);
                vec3(0.50, 0.51, 0.55)
                    .lerp(vec3(1.42, 1.20, 1.30), 0.5 + 0.5 * spot.lay)
                    .lerp(vec3(0.68, 0.76, 0.98), 0.5 * spot.clover)
                    .lerp(vec3(1.75, 1.03, 1.45), (0.55 * spot.dry).max(0.55 * yellow))
                    .lerp(vec3(1.70, 0.86, 1.50), 0.45 * scalped)
                    .lerp(vec3(1.35, 0.62, 1.30), 0.72 * thin)
                    .lerp(vec3(1.02, 0.47, 1.05), 0.85 * bare)
                    * (1. + 0.24 * fine)
            } else if lawn {
                let edge = ((0.5 - local.x.abs()) * size.x).min((0.5 - local.z.abs()) * size.z);
                let variation = 2. * super::sky::fbm_3d(p * 1.7, 4) - 1.;
                let dry = (1. - edge * 2.5 + variation * 0.38).clamp(0., 1.);
                vec3(0.82, 0.69, 0.54).lerp(vec3(1.33, 0.64, 0.38), dry) * (0.9 + 0.16 * variation)
            } else {
                let mut fill = Vec3::splat(0.70);
                for light in map.5.lights.iter().take(56) {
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
    let indices: Vec<u32> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| !t.iter().all(|&i| outside[i as usize]))
        .flatten()
        .copied()
        .collect();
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
/// Once the indirect light is baked, `indirect::RoomReflections` replaces
/// the reflections with ones that also see the windows, the doorway and the
/// bounce light off the walls. No view-dependent screen capture or moving
/// actors.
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
                    let c = super::scene::surface_albedo(map, &map.0[hit.surface]);
                    let mut flux = Vec3::ZERO;
                    for light in map.5.lights.iter().take(56) {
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
                    (c * flux).min(Vec3::ONE)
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
        super::indirect::RoomReflections::default(),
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
    fn the_playground_lawn_is_round_at_its_two_southern_corners() {
        let size = vec3(37., 0.01, 15.5);
        let origin = vec3(0., 0.005, -56.75);
        let mesh = floor(size, Vec3::ONE, origin, &Level::Embassy.build(), true);
        let pos = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|a| a.as_float3())
            .unwrap();
        let mut northern = 0;
        for i in mesh.indices().unwrap().iter() {
            let p = Vec3::from(pos[i]) * size;
            if p.x.abs() > 18. && p.z > 7.25 {
                panic!("grass outside the curve at {p}");
            }
            northern += usize::from(p.x.abs() > 18.4 && p.z < -7.7);
        }
        assert!(northern > 0, "the northern corners stay square");
    }

    #[test]
    fn the_mowers_stripes_show_but_are_not_ruled() {
        // Down the middle of two neighbouring passes the grass leans both ways.
        let lean = |x: f32| {
            let lays: Vec<f32> = (0..240)
                .map(|i| turf(vec2(x, -44. + i as f32 * 0.125)).lay)
                .collect();
            assert!(lays.iter().all(|l| l.abs() <= 1.));
            let (low, high) = lays
                .iter()
                .fold((1f32, -1f32), |(a, b), &l| (a.min(l), b.max(l)));
            assert!(high - low > 0.15, "the pass at {x} is perfectly even");
            lays.iter().sum::<f32>() / lays.len() as f32
        };
        let (first, second) = (lean(CENTRE + 2.5 * PASS), lean(CENTRE + 3.5 * PASS));
        assert!(first > 0.4 && second < -0.4, "{first} {second}");
    }

    #[test]
    fn embassy_bounce_has_six_lit_faces_and_complete_reflection_mips() {
        let map = Level::Embassy.build();
        let mut images = Assets::<Image>::default();
        let mut world = World::new();
        let entity = world.spawn(probe(
            &map,
            vec3(CENTRE, 0.005, -29.),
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
