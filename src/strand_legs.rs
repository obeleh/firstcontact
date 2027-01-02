//! Jute bands and loose ends for the forest observer's trousers.
use super::*;
use crate::skeleton::{BONES, LOWERLEG01_L, LOWERLEG01_R, UPPERLEG01_L, UPPERLEG01_R};
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};

const JOINTS: [usize; 4] = [UPPERLEG01_L, LOWERLEG01_L, UPPERLEG01_R, LOWERLEG01_R];

// The trouser UVs in soldier.glb span just under four repeats. Keep the
// ripstop under the patches, with the original repeat spacing.
// Place overlapping, unravelled swatches in the outer panels only. The
// left and right pattern pieces are mirrored about u = 2.36.
pub(super) fn burlap() -> Image {
    const TILE: u32 = 256;
    const SIZE: u32 = 4 * TILE;
    let field = image::load_from_memory(include_bytes!("../assets/kit/field-ripstop.png"))
        .expect("bundled field cloth")
        .resize_exact(TILE, TILE, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let mut atlas =
        image::RgbaImage::from_fn(SIZE, SIZE, |x, y| *field.get_pixel(x % TILE, y % TILE));
    let mut rng = Lcg(640);
    for side in [-1., 1.] {
        // A repeat spans roughly 35–45 cm on the thighs and calves.
        // Cut broad swatches from two contrasting cape dyes. Stagger
        // their edges across the front seam and leave the knees bare.
        for (u, v, span, count, height) in [
            (3.13, 3.43, 0.53, 5, 147),
            (3.24, 3.79, 0.48, 5, 112),
            (3.43, 4.60, 0.37, 4, 78),
        ] {
            for i in 0..count {
                let t = (i as f32 + rng.range(0.25, 0.75)) / count as f32;
                let x = 2.36 + side * (u - 2.36 + span * (2. * t - 1.));
                let y = v + rng.range(-0.035, 0.035);
                let straw = (i % 2 == 0) ^ (side < 0.) ^ (v < 3.6);
                let dye = if straw { 7 } else { 1 };
                // Leave the darker layer visible between bleached tufts.
                let value = if straw { 290. } else { 216. };
                let colour = JUTE[dye].map(|c| value * c.powf(1. / 2.2));
                let width = rng.range(57., 94.) as u32;
                let length = (height as f32 * rng.range(0.85, 1.12)) as u32;
                let slant = rng.range(-0.32, 0.32) + side * 0.15;
                let skew = rng.range(-0.26, 0.26);
                let phase = rng.range(0., std::f32::consts::TAU);
                for warp in 0..width {
                    let across = warp as f32 / width as f32;
                    let ridge = (across * 9. + phase).sin();
                    let top = skew * (across - 0.5) + 0.05 * ridge;
                    let fray = (rng.range(0., 0.15) + 0.13 * (1. + ridge)) * length as f32;
                    let fibre = rng.range(0.73, 1.19);
                    for row in 0..length - fray as u32 {
                        let dx = warp as f32 - width as f32 * 0.5 + slant * row as f32;
                        let px = (x * TILE as f32 + dx) as u32;
                        let py = (y * TILE as f32 + top * length as f32) as u32 + row;
                        let pixel = atlas.get_pixel_mut(px % SIZE, py % SIZE);
                        let weave = if (warp + row / 2) % 3 == 0 { 0.77 } else { 1. };
                        // Tucked top seam, lit ridge and weathered edge.
                        let fold = (across * 6. + phase + row as f32 * 0.01).sin();
                        let seam = if row < 3 {
                            0.49
                        } else if row == 4 {
                            1.24
                        } else {
                            1.
                        };
                        let shade =
                            fibre * weave * seam * (1.04 + 0.13 * fold) * rng.range(0.88, 1.1);
                        for (dst, dye) in pixel.0.iter_mut().zip(colour) {
                            *dst = (0.05 * *dst as f32 + 0.95 * dye * shade) as u8;
                        }
                    }
                }
            }
        }
    }
    let mut map = surfaces::make_linear_map_image(&atlas, SIZE, SIZE, Repeat, Repeat);
    map.texture_descriptor.format = bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb;
    map
}

/// Follow the slant of the trouser panel, including hip roll. The kit's
/// straight thigh proxy can push knots out from the cloth in a crouch.
pub(super) fn panel(index: usize, bone: &GlobalTransform) -> strand::Capsule {
    let side = if index < 2 { -1. } else { 1. };
    let calf = index % 2 == 1;
    let at = |depth: f32| {
        bone.transform_point(vec3(
            side * 0.105 * depth,
            -depth,
            if calf { 0.022 } else { -0.033 },
        ))
    };
    strand::Capsule {
        a: at(0.06),
        b: at(0.33),
        radius: if calf { 0.060 } else { 0.066 },
    }
}

/// Knot coordinates in the bind pose, measured on the outer trouser
/// seams. The hip pouch ends at 0.694 m, the kneecap is at 0.459 m.
pub(super) fn strips() -> Vec<Strip> {
    let mut rng = Lcg(641);
    let mut result = Vec::new();
    for (bone, joint) in JOINTS.into_iter().enumerate() {
        let side = if bone < 2 { -1. } else { 1. };
        let thigh = bone % 2 == 0;
        let knots: &[(f32, f32, f32, f32, usize)] = if thigh {
            &[
                (0.14, 0.682, -0.117, -1.14, 3),
                (0.16, 0.653, -0.108, -0.95, 2),
                (0.18, 0.655, -0.091, -0.70, 3),
                (0.116, 0.616, -0.123, -1.48, 2),
                (0.194, 0.681, -0.046, -0.1, 3),
                (0.179, 0.617, 0.017, 0.64, 3),
            ]
        } else {
            &[
                (0.187, 0.34, -0.070, -1.23, 3),
                (0.208, 0.304, -0.057, -0.84, 2),
                (0.219, 0.353, -0.043, -0.48, 2),
                (0.236, 0.322, 0.002, 0.03, 3),
                (0.223, 0.36, 0.028, 0.45, 1),
                (0.174, 0.310, -0.072, -1.45, 2),
            ]
        };
        for &(x, y, z, angle, n) in knots {
            let root = vec3(side * x, y, z) - BONES[joint].head;
            for k in 0..n {
                let spread = k as f32 - (n - 1) as f32 * 0.5;
                let (s, c) = (angle + rng.range(-0.16, 0.16)).sin_cos();
                let out = vec3(side * c, 0., s);
                result.push(Strip {
                    // Bury the knot in the cloth while the loose ends lift away.
                    root: root - out * 0.0045
                        + vec3(s, 0., -side * c) * spread * 0.009
                        + Vec3::Y * rng.range(-0.012, 0.009),
                    out,
                    reach: rng.range(0.024, 0.038),
                    lift: 0.,
                    fall: if thigh {
                        rng.range(0.065, 0.098)
                    } else {
                        rng.range(0.044, 0.072)
                    },
                    drift: spread * 0.020 + rng.range(-0.022, 0.022),
                    bend: rng.range(0.002, 0.007),
                    width: rng.range(0.009, 0.017),
                    twist: rng.range(-0.43, 0.43),
                    flat: false,
                    lie: Lie::Leg(bone),
                    // Pick out a pale edge on forward-facing knots so
                    // both thigh and shin ties read in shadow at 5 m.
                    jute: {
                        let dye = rng.weighted(&[1., 3., 1., 1., 1., 1., 2., 4.]);
                        if angle < -0.4 && k == 0 {
                            if thigh && angle > -1. { 6 } else { 7 }
                        } else {
                            dye
                        }
                    },
                    value: rng.range(0.87, 1.14),
                });
            }
        }
    }
    result
}

pub(super) fn mesh(strips: &[Strip]) -> Mesh {
    use bevy::mesh::VertexAttributeValues::{Float32x2, Uint16x4};
    let mut mesh = strip_mesh(strips);
    let Some(Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        unreachable!()
    };
    let joints = uv
        .iter()
        .map(|p| {
            let Lie::Leg(bone) = strips[p[0] as usize].lie else {
                unreachable!()
            };
            [bone as u16, 0, 0, 0]
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, Uint16x4(joints));
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_WEIGHT,
        vec![[1., 0., 0., 0.]; mesh.count_vertices()],
    );
    mesh
}

// skin::pose assigns the same field cloth to the jacket and trousers.
// Replace only a newly dressed observer's trousers, keeping the skinned
// mesh and its corrective morphs intact. One draw for both legs.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub(super) fn dress(
    mut commands: Commands,
    kit: Res<Wardrobe>,
    mut materials: ResMut<Assets<Strips>>,
    pieces: Query<
        (
            Entity,
            &SkinnedMesh,
            &MeshMaterial3d<StandardMaterial>,
            &ChildOf,
        ),
        Changed<MeshMaterial3d<StandardMaterial>>,
    >,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
    bodies: Query<&ChildOf, With<super::super::skin::SkinnedBody>>,
    children: Query<&Children>,
    outfits: Query<&Outfit>,
    profiles: Res<Profiles>,
    drapes: Query<&Mesh3d, With<strand::Drape>>,
) {
    for (entity, skin, material, parent) in &pieces {
        if !kit.uniforms.contains(&material.0)
            || !names
                .get(parent.parent())
                .is_ok_and(|n| n.as_str() == "trousers")
        {
            continue;
        }
        let Some(body) = parents
            .iter_ancestors(entity)
            .find_map(|e| bodies.get(e).ok())
            .map(ChildOf::parent)
        else {
            continue;
        };
        let Ok(parts) = children.get(body) else {
            continue;
        };
        if !parts.iter().any(|e| {
            outfits
                .get(e)
                .is_ok_and(|o| profiles.all[o.0].kit.ghillie.legs)
        }) {
            continue;
        }
        commands
            .entity(entity)
            .insert(MeshMaterial3d(kit.trousers.clone()));
        // The GLB may still be loading when pose first assigns cloth.
        if parts
            .iter()
            .any(|e| drapes.get(e).is_ok_and(|m| m.0 == kit.legs))
        {
            continue;
        }
        let skin = SkinnedMesh {
            inverse_bindposes: kit.leg_bind.clone(),
            joints: JOINTS.map(|i| skin.joints[i]).to_vec(),
        };
        kit.drape(
            &mut commands,
            &mut materials,
            body,
            body,
            &kit.legs,
            Some(skin),
        );
    }
}

pub(super) fn bind() -> SkinnedMeshInverseBindposes {
    vec![Mat4::IDENTITY; JOINTS.len()].into()
}
