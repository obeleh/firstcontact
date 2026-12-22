use super::*;
pub fn color(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
#[derive(Component)]
pub struct Rifle;
pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut map: ResMut<Range>,
    assets: Res<AssetServer>,
) {
    let cube = meshes.add(Cuboid::default());
    let disc = meshes.add(Cylinder::new(0.5, 1.));
    let foliage = meshes.add(Sphere::new(0.5).mesh().uv(16, 10));
    let mut palette = std::collections::HashMap::new();
    use bevy::image::{
        ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
    };
    for (rgb, file) in [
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
                perceptual_roughness: 0.87,
                ..default()
            })
        });
        (Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), pose)
    };
    let at = |p, size| Transform::from_translation(p).with_scale(size);
    for i in 0..68 {
        let x = if i % 2 == 0 { -12. } else { 18. } + (i as f32 * 3.1).sin() * 3.;
        let z = 6. - (i / 2) as f32 * 3.6;
        map.block("trunk", vec3(x, 3., z), vec3(0.48, 6., 0.48), 0x554435);
        for layer in 0..23 {
            let y = layer as f32;
            let w = (4.8 - y * 0.17) * (0.8 + 0.2 * (i as f32 + y * 7.).sin());
            let angle = y * 2.4 + i as f32;
            commands.spawn(part(
                &foliage,
                at(
                    vec3(
                        x + w * 0.32 * angle.cos(),
                        3.2 + y * 0.29 + (i as f32).sin(),
                        z - w * 0.32 * angle.sin(),
                    ),
                    vec3(w, 0.98, w * 0.43),
                )
                .with_rotation(Quat::from_rotation_y(angle) * Quat::from_rotation_z(-0.19)),
                [0x283e30, 0x354c34, 0x455b3b][(i + layer) % 3],
            ));
        }
    }
    for s in &map.0 {
        commands.spawn(part(&cube, s.pose.with_scale(s.size), s.color));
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
            Transform::default(),
            DistanceFog {
                color: color(0xc3ced0),
                falloff: FogFalloff::Linear {
                    start: 22.,
                    end: 180.,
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
                        (0., -0.16, -0.39, 0.065, 0.16, 0.09, 0x232423),
                        (0., -0.026, -0.65, 0.006, 0.047, 0.007, 0x141614),
                        (-0.024, -0.02, -0.35, 0.008, 0.05, 0.03, 0x161816),
                        (0.024, -0.02, -0.35, 0.008, 0.05, 0.03, 0x161816),
                    ] {
                        gun.spawn(part(&cube, at(vec3(x, y, z), vec3(w, h, l)), c));
                    }
                    gun.spawn(part(
                        &foliage,
                        at(vec3(-0.04, -0.112, -0.54), vec3(0.125, 0.102, 0.17)),
                        0x514b38,
                    ));
                });
        });
    commands.spawn((
        DirectionalLight {
            illuminance: 12500.,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(6., 10., 5.).looking_at(Vec3::ZERO, Vec3::Y),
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
