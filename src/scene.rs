use super::*;
pub fn color(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
#[derive(Component)]
pub struct Rifle;

#[derive(Component)]
pub struct Flash;
#[derive(Component)]
pub struct Moving;

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    map: Res<Range>,
    assets: Res<AssetServer>,
) {
    commands.spawn((
        Fps,
        Text::new("— FPS"),
        TextFont {
            font_size: 17.,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: px(14),
            right: px(16),
            padding: UiRect::axes(px(9), px(5)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.06, 0.05, 0.76)),
    ));
    commands.spawn((
        // UV spheres use +Z for the north pole.
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        Mesh3d(meshes.add(Sphere::new(700.).mesh().uv(96, 48))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(assets.load("sky.jpg")),
            unlit: true,
            fog_enabled: false,
            cull_mode: Some(bevy::render::render_resource::Face::Front),
            ..default()
        })),
        bevy::light::NotShadowCaster,
    ));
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
    for (name, pose) in &map.1 {
        let asset = match *name {
            "fir" => &fir,
            "shrub" => &shrub,
            "rock" => &rock,
            "grass" => &grass,
            _ => unreachable!(),
        };
        commands.spawn((SceneRoot(asset.clone()), *pose));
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
                    kit::view(gun, &assets);
                    gun.spawn((
                        Flash,
                        Visibility::Hidden,
                        part(&foliage, at(MUZZLE, vec3(0.09, 0.09, 0.18)), 0xffaa43),
                    ));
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

#[derive(Component)]
pub struct Fps;

pub fn fps(
    time: Res<Time<Real>>,
    mut label: Single<&mut Text, With<Fps>>,
    mut elapsed: Local<f32>,
    mut frames: Local<u32>,
) {
    *elapsed += time.delta_secs();
    *frames += 1;
    if *elapsed >= 0.5 {
        label.0 = format!("{:.0} FPS", *frames as f32 / *elapsed);
        *elapsed = 0.;
        *frames = 0;
    }
}
