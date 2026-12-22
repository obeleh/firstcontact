use super::*;
pub fn color(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
#[derive(Component)]
pub struct Rifle;
#[derive(Component)]
pub struct Magazine;
#[derive(Component)]
pub struct Flash;
#[derive(Component)]
pub struct Moving;

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut map: ResMut<Range>,
    assets: Res<AssetServer>,
    mut media: ResMut<Assets<bevy::pbr::ScatteringMedium>>,
) {
    let cube = meshes.add(Cuboid::default());
    let disc = meshes.add(Cylinder::new(0.5, 1.));
    let foliage = meshes.add(Sphere::new(0.5).mesh().uv(16, 10));
    let mut palette = std::collections::HashMap::new();
    use bevy::image::{
        ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
    };
    for (rgb, file) in [
        (0x986451, "brick.jpg"),
        (0x958c76, "brick.jpg"),
        (0x675949, "wood.jpg"),
        (0x584d40, "wood.jpg"),
        (0x63452f, "wood.jpg"),
        (0x74734b, "fc-ground.jpg"),
        (0x92846a, "fc-track.jpg"),
        (0x796c56, "fc-track.jpg"),
        (0x666739, "fc-ground.jpg"),
    ] {
        let texture = assets.load_with_settings(file, |settings: &mut ImageLoaderSettings| {
            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                ..default()
            });
        });
        let size = match rgb {
            0x986451 | 0x958c76 => vec2(11., 9.),
            0x584d40 => vec2(70., 16.),
            0x675949 | 0x63452f => vec2(5., 5.),
            0x74734b => vec2(160., 170.),
            0x92846a => vec2(16., 108.),
            0x796c56 => vec2(3., 19.),
            _ => vec2(9., 12.),
        };
        palette.insert(
            rgb,
            materials.add(StandardMaterial {
                base_color_texture: Some(texture),
                uv_transform: bevy::math::Affine2::from_scale(size / 5.),
                perceptual_roughness: 0.94,
                ..default()
            }),
        );
    }
    let mut part = |mesh: &Handle<Mesh>, pose: Transform, rgb: u32| {
        let mat = palette.entry(rgb).or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: color(rgb),
                metallic: if matches!(rgb, 0x252928 | 0x333532 | 0x464845 | 0x30342f | 0x232423) {
                    0.65
                } else {
                    0.
                },
                emissive: if rgb == 0xffaa43 {
                    LinearRgba::rgb(65000., 26000., 3600.)
                } else {
                    LinearRgba::BLACK
                },
                perceptual_roughness: if rgb == 0x464845 { 0.41 } else { 0.78 },
                ..default()
            })
        });
        (Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), pose)
    };
    let at = |p, size| Transform::from_translation(p).with_scale(size);
    let shrub = assets.load(GltfAssetLabel::Scene(0).from_asset("shrub.glb"));
    let fir = assets.load(GltfAssetLabel::Scene(0).from_asset("fir.glb"));
    let grass = assets.load(GltfAssetLabel::Scene(0).from_asset("grass.glb"));
    let rock = assets.load(GltfAssetLabel::Scene(0).from_asset("rock.glb"));
    let mut seed = 2718u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / u32::MAX as f32
    };
    for i in 0..24 {
        let x = i as f32 * 4. - 46.;
        commands.spawn((
            SceneRoot(fir.clone()),
            Transform::from_xyz(x, -0.2, -114. - random() * 8.)
                .with_scale(Vec3::splat(0.9 + random() * 0.55))
                .with_rotation(Quat::from_rotation_y(random() * 6.)),
        ));
    }
    for side in [-1., 1.] {
        let edge = if side < 0. { -9. } else { 16. };
        for i in 0..42 {
            let x = edge + side * (random() * 11. + 1.);
            let z = 10. - i as f32 * 2.85 + random() * 2.;
            if x < 0. && x > -18. && (-25.0..-16.0).contains(&z) {
                continue;
            }
            let scale = 0.56 + random() * 0.5;
            commands.spawn((
                SceneRoot(fir.clone()),
                Transform::from_xyz(x, -0.12, z)
                    .with_scale(Vec3::splat(scale))
                    .with_rotation(Quat::from_rotation_y(random() * std::f32::consts::TAU)),
            ));
            map.block(
                "trunk",
                vec3(x, 3. * scale, z),
                vec3(0.32, 6., 0.32) * scale,
                0x554435,
            );
        }
        for i in 0..55 {
            let z = 6. - i as f32 * 1.72 + random();
            let x = edge + side * (random() * 5. - 0.45);
            if x < 0. && x > -18. && (-26.0..-16.0).contains(&z) {
                continue;
            }
            commands.spawn((
                SceneRoot(shrub.clone()),
                Transform::from_xyz(x, -0.05, z)
                    .with_rotation(Quat::from_rotation_y(random() * std::f32::consts::TAU))
                    .with_scale(Vec3::splat(1.7 + random() * 2.2)),
            ));
        }
        for _ in 0..390 {
            let x = edge + side * (random() * 6. - 0.6);
            let z = 6. - random() * 95.;
            if x < 0. && x > -18. && (-25.0..-16.0).contains(&z) {
                continue;
            }
            commands.spawn((
                SceneRoot(grass.clone()),
                Transform::from_xyz(x, 0., z)
                    .with_scale(Vec3::splat(1.2 + random() * 1.3))
                    .with_rotation(Quat::from_rotation_y(random() * std::f32::consts::TAU)),
            ));
        }
        for _ in 0..26 {
            let x = edge + side * (1. + random() * 5.);
            let z = 5. - random() * 80.;
            commands.spawn((
                SceneRoot(rock.clone()),
                Transform::from_xyz(x, -0.04, z).with_scale(Vec3::splat(0.6 + random() * 0.8)),
            ));
        }
    }
    // A brick range house and a timber barn leave the centre sightline open.
    for (x, z, paint) in [(11., -15., 0x986451), (-14., -19., 0x675949)] {
        for sign in [-1., 1.] {
            map.block(
                "siding",
                vec3(x + sign * 3.1, 1.6, z - 2.),
                vec3(0.3, 3.2, 4.),
                paint,
            );
            map.block(
                "roof",
                vec3(x + sign * 1.72, 3.83, z - 2.),
                vec3(3.9, 0.19, 5.1),
                0x6a4839,
            );
            map.0.last_mut().unwrap().pose.rotate_z(-sign * 0.36);
            if x < 0. {
                map.block(
                    "timber",
                    vec3(x + sign * 2.25, 1.6, z),
                    vec3(1.7, 3.2, 0.25),
                    paint,
                );
            }
            map.block(
                "beam",
                vec3(x + sign * 1.48, 1.6, z + 0.29),
                vec3(0.16, 3.2, 0.18),
                0x63452f,
            );
        }
        for i in 0..8 {
            map.block(
                "gable",
                vec3(x, 3.3 + i as f32 * 0.14, z),
                vec3(6. - i as f32 * 0.75, 0.15, 0.16),
                0x675949,
            );
        }
        map.block("ridge", vec3(x, 3.13, z), vec3(6.6, 0.22, 0.55), 0x63452f);
        map.block(
            "threshold",
            vec3(x, 0.065, z),
            vec3(2.85, 0.13, 0.54),
            0x675949,
        );
    }
    for i in 0..9 {
        map.block(
            "step",
            vec3(13.5, 0.09 * (i + 1) as f32, -26. - i as f32 * 0.59),
            vec3(1.6, 0.18 * (i + 1) as f32, 0.59),
            0x675949,
        );
    }
    map.block(
        "moving plate",
        vec3(4., 1.45, -18.),
        vec3(0.7, 0.9, 0.1),
        0xd84e25,
    );
    map.block(
        "rail",
        vec3(4., 0.89, -18.),
        vec3(3.35, 0.09, 0.18),
        0x333532,
    );
    for x in [2.4, 5.6] {
        map.block(
            "rail support",
            vec3(x, 0.45, -18.),
            vec3(0.08, 0.9, 0.12),
            0x333532,
        );
    }
    for s in &map.0 {
        if s.name == "trunk" {
            continue;
        }
        let mut entity = commands.spawn(part(&cube, s.pose.with_scale(s.size), s.color));
        if s.name == "moving plate" {
            entity.insert(Moving);
        }

        if s.name == "board" {
            for (i, d) in [0.83, 0.65, 0.51, 0.28, 0.12].into_iter().enumerate() {
                let center = s.pose.translation + Vec3::Z * (0.052 + i as f32 * 0.002);
                commands.spawn(part(
                    &disc,
                    at(center, vec3(d, 0.002, d))
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    [0x272d2c, 0xeee7d2, 0x272d2c, 0xd84e25, 0xffdb94][i],
                ));
            }
        }
    }
    for (x, z, w, l, rgb) in [
        (0., 0., 18., 0.09, 0xefcf78),
        (0., -52., 16., 108., 0x92846a),
        (11., -7., 3., 19., 0x796c56),
    ] {
        commands.spawn(part(
            &cube,
            at(
                vec3(x, if l < 1. { 0.008 } else { 0.002 }, z),
                vec3(w, 0.004, l),
            ),
            rgb,
        ));
    }
    // Seven-segment range markers on the target frames.
    for (x, d) in BOARDS {
        let label = format!("{}", d as u32);
        for (i, digit) in label.bytes().enumerate() {
            let mask = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111][(digit - b'0') as usize];
            for (j, (u, v)) in [
                (0., 1.),
                (0.5, 0.5),
                (0.5, -0.5),
                (0., -1.),
                (-0.5, -0.5),
                (-0.5, 0.5),
                (0., 0.),
            ]
            .into_iter()
            .enumerate()
            {
                if mask & (1 << j) == 0 {
                    continue;
                }
                let w = if j % 3 == 0 {
                    vec3(0.108, 0.022, 0.01)
                } else {
                    vec3(0.022, 0.108, 0.01)
                };
                let center = x + (i as f32 - (label.len() - 1) as f32 * 0.5) * 0.18;
                commands.spawn(part(
                    &cube,
                    at(vec3(center + u * 0.11, 2.44 + v * 0.11, -d + 0.01), w),
                    0xffcf63,
                ));
            }
        }
        commands.spawn(part(
            &cube,
            at(vec3(x, 2.44, -d - 0.02), vec3(0.69, 0.36, 0.04)),
            0x252928,
        ));
    }
    for i in 0..21 {
        for x in [-7.8, 7.8] {
            commands.spawn(part(
                &cube,
                at(vec3(x, 0.01, -5. * i as f32), vec3(0.32, 0.01, 0.065)),
                0xe1d6ac,
            ));
        }
    }
    commands
        .spawn((
            Camera3d::default(),
            bevy::pbr::Atmosphere::earthlike(media.add(bevy::pbr::ScatteringMedium::default())),
            bevy::camera::Exposure { ev100: 13.6 },
            Transform::default(),
            DistanceFog {
                color: color(0xc3ced0),
                falloff: FogFalloff::Linear {
                    start: 65.,
                    end: 290.,
                },
                ..default()
            },
        ))
        .with_children(|cam| {
            cam.spawn((Rifle, Transform::default(), Visibility::default()))
                .with_children(|gun| {
                    for (x, y, z, w, h, l, c) in [
                        (0., -0.085, -0.39, 0.085, 0.1, 0.33, 0x252928),
                        (0., -0.075, -0.65, 0.044, 0.045, 0.26, 0x333532),
                        (0., -0.08, -0.54, 0.09, 0.085, 0.2, 0x56533e),
                        (0., -0.026, -0.65, 0.006, 0.047, 0.007, 0x141614),
                        (-0.024, -0.02, -0.35, 0.008, 0.05, 0.03, 0x161816),
                        (0.024, -0.02, -0.35, 0.008, 0.05, 0.03, 0x161816),
                    ] {
                        gun.spawn(part(&cube, at(vec3(x, y, z), vec3(w, h, l)), c));
                    }
                    gun.spawn((
                        Magazine,
                        part(
                            &cube,
                            at(vec3(0., -0.16, -0.39), vec3(0.065, 0.16, 0.09)),
                            0x232423,
                        ),
                    ));
                    gun.spawn((
                        Flash,
                        Visibility::Hidden,
                        part(&foliage, at(MUZZLE, vec3(0.09, 0.09, 0.18)), 0xffaa43),
                    ));
                    // Receiver, sight drum and front barrel sleeve.
                    for (center, size, rotation, paint) in [
                        (
                            vec3(0., -0.064, -0.36),
                            vec3(0.081, 0.29, 0.081),
                            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                            0x333532,
                        ),
                        (
                            vec3(0., -0.032, -0.35),
                            vec3(0.043, 0.086, 0.043),
                            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                            0x333532,
                        ),
                        (
                            vec3(0., -0.075, -0.75),
                            vec3(0.049, 0.06, 0.049),
                            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                            0x252928,
                        ),
                    ] {
                        gun.spawn(part(&disc, at(center, size).with_rotation(rotation), paint));
                    }
                    for z in [-0.28, -0.38, -0.45] {
                        gun.spawn(part(
                            &disc,
                            at(vec3(-0.044, -0.078, z), vec3(0.014, 0.012, 0.014))
                                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                            0x464845,
                        ));
                    }
                    for i in 0..21 {
                        gun.spawn(part(
                            &cube,
                            at(
                                vec3(0., -0.032, -0.28 - i as f32 * 0.014),
                                vec3(0.058, 0.009, 0.007),
                            ),
                            0x464845,
                        ));
                    }
                    for i in 0..8 {
                        gun.spawn(part(
                            &disc,
                            at(
                                vec3(0., -0.075, -0.46 - i as f32 * 0.022),
                                vec3(0.114, 0.012, 0.114),
                            )
                            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                            0x30342f,
                        ));
                    }
                    for side in [-1., 1.] {
                        let reach = if side < 0. { -0.54 } else { -0.24 };
                        gun.spawn(part(
                            &foliage,
                            at(
                                vec3(side * 0.13, -0.205, reach + 0.105),
                                vec3(0.115, 0.145, 0.34),
                            )
                            .with_rotation(
                                Quat::from_rotation_y(side * 0.56) * Quat::from_rotation_x(0.65),
                            ),
                            0x474d35,
                        ));
                        gun.spawn(part(
                            &foliage,
                            at(vec3(side * 0.05, -0.114, reach), vec3(0.098, 0.114, 0.17)),
                            0x453f33,
                        ));
                        for i in 0..4 {
                            gun.spawn(part(
                                &foliage,
                                at(
                                    vec3(side * 0.042, -0.084, reach - 0.057 + i as f32 * 0.032),
                                    vec3(0.061, 0.089, 0.032),
                                ),
                                0x635842,
                            ));
                        }
                    }
                });
        });
    commands.spawn((
        bevy::light::CascadeShadowConfigBuilder {
            maximum_distance: 115.,
            ..default()
        }
        .build(),
        DirectionalLight {
            illuminance: 90000.,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(7., 8., 4.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 16.,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            left: px(18),
            bottom: px(16),
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.06, 0.05, 0.76)),
        Hud,
    ));
    commands.spawn((
        BackgroundColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: px(3),
            height: px(3),
            margin: UiRect {
                left: px(-1.5),
                top: px(-1.5),
                ..default()
            },
            ..default()
        },
    ));
}
