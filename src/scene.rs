use super::*;
pub fn color(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
#[derive(Component)]
pub struct Rifle;
#[derive(Component)]
pub struct Reticle;

#[derive(Component)]
pub struct Flash;
#[derive(Component)]
pub struct Moving;

#[derive(Component)]
pub enum Concealment {
    Plants,
    Markers,
}

pub fn concealment(controls: Res<Controls>, mut query: Query<(&Concealment, &mut Visibility)>) {
    for (group, mut visible) in &mut query {
        let show = controls.reveal == matches!(group, Concealment::Markers);
        visible.set_if_neq(if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

// Keep UI, crosshair and menus at window resolution. Limit only the
// 3D framebuffer, whose shading cost otherwise scales with Retina pixels.
#[derive(Resource)]
pub(super) struct WorldImage(Handle<Image>);

#[derive(Resource, Default, Clone, Copy)]
pub(super) enum Detail {
    #[default]
    High,
    Native,
    Performance,
}
impl Detail {
    pub fn cycle(&mut self) {
        *self = match self {
            Self::High => Self::Native,
            Self::Native => Self::Performance,
            Self::Performance => Self::High,
        };
    }
    fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Native => "Native",
            Self::Performance => "Performance",
        }
    }
}
fn world_size(size: UVec2, detail: Detail) -> UVec2 {
    let size = size.max(UVec2::ONE).as_vec2();
    let budget = match detail {
        Detail::Native => return size.as_uvec2(),
        Detail::High => 4_608_000.,
        Detail::Performance => 2_304_000.,
    };
    let ratio = (budget / (size.x * size.y)).sqrt().min(1.);
    (size * ratio).round().as_uvec2().max(UVec2::ONE)
}

fn world_texture(size: UVec2) -> Image {
    use bevy::render::render_resource::TextureFormat;
    Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    )
}

pub(super) fn resize_world(
    window: Single<&Window>,
    target: Res<WorldImage>,
    detail: Res<Detail>,
    mut images: ResMut<Assets<Image>>,
) {
    let size = world_size(window.physical_size(), *detail);
    if images.get(&target.0).is_some_and(|im| im.size() != size) {
        *images.get_mut(&target.0).unwrap() = world_texture(size);
    }
}

#[derive(Component)]
pub(super) struct HitArc(usize, f32);

fn bearing(source: Vec3, yaw: f32) -> f32 {
    let relative = Quat::from_rotation_y(-yaw) * source;
    relative.x.atan2(-relative.z)
}

pub(super) fn hit_arcs(
    player: Res<Player>,
    controls: Res<Controls>,
    mut arcs: Query<(
        &HitArc,
        &mut UiTransform,
        &mut BackgroundColor,
        &mut Visibility,
    )>,
) {
    for (segment, mut transform, mut color, mut visible) in &mut arcs {
        let Some((source, at)) =
            controls.incoming[segment.0].filter(|(_, t)| controls.elapsed - t < 1.1)
        else {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        };
        let strength = ((1.1 - (controls.elapsed - at)) / 0.78).clamp(0., 1.);
        let angle = bearing(source, player.yaw) + segment.1 * 0.48;
        let (sin, cos) = angle.sin_cos();
        transform.translation = bevy::ui::Val2 {
            x: px(sin * 94.),
            y: px(-cos * 94.),
        };
        transform.rotation = Rot2::radians(angle);
        let taper = 1. - 0.84 * segment.1.abs();
        transform.scale = vec2(1., taper);
        color.0 = Color::srgba(1., 0.12, 0.055, strength * (0.6 + 0.4 * taper));
        visible.set_if_neq(Visibility::Inherited);
    }
}

#[test]
fn hit_direction_tracks_view_rotation() {
    use std::f32::consts::{FRAC_PI_2, PI};
    assert_eq!(bearing(Vec3::NEG_Z, 0.), 0.);
    assert_eq!(bearing(Vec3::X, 0.), FRAC_PI_2);
    assert_eq!(bearing(Vec3::NEG_X, 0.), -FRAC_PI_2);
    assert!((bearing(Vec3::Z, 0.).abs() - PI).abs() < 0.00001);
    assert!((bearing(Vec3::NEG_Z, FRAC_PI_2) - FRAC_PI_2).abs() < 0.0001);
}

pub fn setup(
    window: Single<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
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
    for slot in 0..3 {
        for i in -8..=8 {
            commands.spawn((
                HitArc(slot, i as f32 / 8.),
                Visibility::Hidden,
                bevy::ui::FocusPolicy::Pass,
                BackgroundColor(Color::NONE),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(50),
                    top: percent(50),
                    width: px(6.4),
                    height: px(8.),
                    margin: UiRect {
                        left: px(-3.2),
                        top: px(-4.),
                        ..default()
                    },
                    ..default()
                },
            ));
        }
    }
    let target = images.add(world_texture(world_size(
        window.physical_size(),
        Detail::default(),
    )));
    commands.insert_resource(Detail::default());
    commands.insert_resource(WorldImage(target.clone()));
    commands.spawn((Camera2d, IsDefaultUiCamera, Msaa::Off));
    commands.spawn((
        ImageNode::new(target.clone()),
        GlobalZIndex(-100),
        bevy::ui::FocusPolicy::Pass,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
    ));
    let flash_mesh = meshes.add(Sphere::new(0.5).mesh().uv(16, 10));
    let flash_material = materials.add(StandardMaterial {
        base_color: color(0xffaa43),
        emissive: LinearRgba::rgb(65000., 26000., 3600.),
        ..default()
    });
    commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: -1,
                ..default()
            },
            bevy::camera::RenderTarget::Image(target.into()),
            Msaa::Off,
            bevy::anti_alias::fxaa::Fxaa::default(),
            bevy::camera::Exposure { ev100: 13.25 },
            Transform::default(),
            DistanceFog {
                color: color(0xc3ced0),
                falloff: FogFalloff::Linear {
                    start: 20.,
                    end: 430.,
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
                        Mesh3d(flash_mesh),
                        MeshMaterial3d(flash_material),
                        Transform::from_translation(MUZZLE).with_scale(vec3(0.09, 0.09, 0.18)),
                    ));
                });
        });
    commands.spawn((
        bevy::light::CascadeShadowConfigBuilder {
            maximum_distance: 75.,
            num_cascades: 3,
            ..default()
        }
        .build(),
        DirectionalLight {
            illuminance: 76500.,
            color: color(0xffefd9),
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(8., 6., 3.).looking_at(Vec3::ZERO, Vec3::Y),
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
        DownPrompt,
        Text::new(""),
        TextFont {
            font_size: 22.,
            ..default()
        },
        TextLayout::new_with_justify(Justify::Center),
        BackgroundColor(Color::srgba(0.03, 0.04, 0.04, 0.88)),
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            left: percent(50.),
            bottom: percent(28.),
            margin: UiRect::left(px(-140)),
            width: px(280),
            padding: UiRect::vertical(px(10)),
            ..default()
        },
    ));
    vitals::spawn(&mut commands, &mut images);
    ammo_hud::spawn(&mut commands);
    commands
        .spawn((
            Reticle,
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
        ))
        .with_children(|dot| {
            for axis in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                let size = Vec2::splat(1.5) + axis.abs() * 5.;
                dot.spawn((
                    RecoilMark(axis),
                    BackgroundColor(Color::srgba(1., 1., 0.96, 0.9)),
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(size.x),
                        height: px(size.y),
                        ..default()
                    },
                    Outline {
                        width: px(1),
                        offset: px(0),
                        color: Color::srgba(0., 0., 0., 0.55),
                    },
                ));
            }
        });
}

#[derive(Component)]
pub struct RecoilMark(Vec2);

fn recoil_radius(p: &Player, height: f32, fov: f32) -> f32 {
    // Project the recoverable angular offset onto the HUD. The dot remains the aim point.
    let angle = p.recoil.hypot(p.kick);
    9. + 0.5 * height * angle.tan() / (0.5 * fov).tan()
}

pub fn reticle(
    p: Res<Player>,
    window: Single<&Window>,
    lens: Single<&Projection, With<Camera3d>>,
    mut marks: Query<(&RecoilMark, &mut Node)>,
) {
    let Projection::Perspective(lens) = &**lens else {
        return;
    };
    let radius = recoil_radius(&p, window.height(), lens.fov);
    for (mark, mut node) in &mut marks {
        let corner = Vec2::splat(0.75) + mark.0 * radius - mark.0.abs() * 2.5;
        node.left = px(corner.x);
        node.top = px(corner.y);
    }
}

#[test]
fn recoil_marks_recover_and_follow_zoom() {
    let mut p = Player::default();
    let map = Range::layout();
    let r = |p: &Player| recoil_radius(p, 720., 1.05);
    let resting = r(&p);
    p.tick(&map, true, false, net::DT);
    let peak = r(&p);
    assert!(peak > resting && recoil_radius(&p, 720., 0.54) > peak);
    for _ in 0..64 {
        p.tick(&map, false, false, net::DT);
    }
    assert!((r(&p) - resting).abs() < 0.01);
}

#[derive(Component)]
pub struct Fps;

pub fn fps(
    detail: Res<Detail>,
    time: Res<Time<Real>>,
    mut label: Single<&mut Text, With<Fps>>,
    mut elapsed: Local<f32>,
    mut frames: Local<u32>,
) {
    *elapsed += time.delta_secs();
    *frames += 1;
    if *elapsed >= 0.5 {
        label.0 = format!(
            "{:.0} FPS  /  F3 {}",
            *frames as f32 / *elapsed,
            detail.label()
        );
        *elapsed = 0.;
        *frames = 0;
    }
}

#[derive(Component)]
pub struct Scenery(Level, Option<[u8; 32]>);

pub fn scenery(
    mut commands: Commands,
    current: Query<(Entity, &Scenery)>,
    map: Res<Range>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
) {
    for (entity, level) in &current {
        if level.0 == map.3 && level.1 == map.4 {
            return;
        }
        commands.entity(entity).despawn();
    }
    commands
        .spawn((
            Scenery(map.3, map.4),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|root| {
            spawn_map(root, &map, &mut meshes, &mut materials, &assets);
        });
}

fn spawn_map(
    commands: &mut ChildSpawnerCommands,
    map: &Range,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    assets: &AssetServer,
) {
    let cube = meshes.add(Cuboid::default());
    let disc = meshes.add(Cylinder::new(0.5, 1.));
    let mut palette = std::collections::HashMap::new();
    use bevy::image::{
        ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
    };
    for (rgb, file) in [
        (0xd6b997, "clay_plaster.jpg"),
        (0xc39f7c, "clay_plaster.jpg"),
        (0xffffff, "marble_tiles.jpg"),
        (0x8f4a35, "red_brick_03.jpg"),
        (0x5e3523, "large_red_bricks.jpg"),
        (0x999890, "cobblestone_square.jpg"),
        (0x909090, "cracked_concrete_wall.jpg"),
        (0x42484a, "painted_metal_shutter.jpg"),
        (0x3d4248, "grey_roof_tiles.jpg"),
        (0x6a4a32, "wood_plank_wall.jpg"),
        (0x3f2c1e, "wood.jpg"),
        (0x2b2d2a, "asphalt_02.jpg"),
        (0xbfa987, "concrete_pavement_02.jpg"),
        (0xcbb591, "clay_plaster.jpg"),
        (0xa99a7b, "old_sandstone_02.jpg"),
        (0x8f7d5e, "clay_plaster.jpg"),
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
                anisotropy_clamp: 4,
                ..ImageSamplerDescriptor::linear()
            });
        });
        let size = match rgb {
            0x8f4a35 => vec2(28., 10.),
            0x2b2d2a => vec2(90., 16.),
            0xbfa987 => vec2(100., 100.),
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
                base_color: match rgb {
                    0x2b2d2a => color(0xbcc0c5),
                    0xc39f7c => color(0xe4b48c),
                    0xbfa987 => color(0x8799ad),
                    0x5e3523 => color(0xc9bab1),
                    0x3f2c1e => color(0x825c48),
                    0xcbb591 | 0xa99a7b | 0x8f7d5e => Color::linear_rgb(1.25, 1.18, 1.04),
                    _ => Color::WHITE,
                },
                uv_transform: if map.3 == Level::Embassy {
                    default()
                } else {
                    bevy::math::Affine2::from_scale(size / 5.)
                },
                perceptual_roughness: if rgb == 0xffffff { 0.44 } else { 0.94 },
                ..default()
            }),
        );
    }
    let textured: std::collections::HashSet<_> = palette.keys().copied().collect();
    let mut tiles = std::collections::HashMap::new();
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
    let distant = assets.load(GltfAssetLabel::Scene(1).from_asset("fir.glb"));
    let fir = assets.load(GltfAssetLabel::Scene(0).from_asset("fir.glb"));
    let grass = assets.load(GltfAssetLabel::Scene(0).from_asset("grass.glb"));
    let rock = assets.load(GltfAssetLabel::Scene(0).from_asset("rock.glb"));
    for (name, pose) in &map.1 {
        let asset = match *name {
            "fir" if pose.translation.z < -108. => &distant,
            "fir" => &fir,
            "shrub" => &shrub,
            "rock" => &rock,
            "grass" => &grass,
            _ => unreachable!(),
        };
        let mut plant = commands.spawn((SceneRoot(asset.clone()), *pose));
        if map.3 == Level::Range && pose.translation.x < 0. && matches!(*name, "grass" | "shrub") {
            plant.insert(Concealment::Plants);
        }
    }
    // Bound generated geometry even for densely overlapping downloaded walls.
    let mut mesh_budget = 1_200_000;
    for (index, s) in map.0.iter().enumerate() {
        if s.name == "trunk" {
            continue;
        }
        let clipped;
        let shape = if map.3 == Level::Embassy {
            let period = match s.color {
                0x8f4a35 | 0x5e3523 => 1.8,
                0x2b2d2a => 6.,
                0xbfa987 | 0xa99a7b => 3.,
                _ => 2.5,
            };
            if mesh_budget > 0
                && let Some(mesh) = trim_shared_faces(s, &map.0[..index], period)
            {
                mesh_budget -= mesh.count_vertices() as i64;
                if mesh.count_vertices() == 0 {
                    continue;
                }
                clipped = meshes.add(mesh);
                &clipped
            } else if !textured.contains(&s.color) {
                &cube
            } else {
                tiles
                    .entry((s.size.to_array().map(f32::to_bits), f32::to_bits(period)))
                    .or_insert_with(|| meshes.add(tiled_box(s.size / period)))
            }
        } else {
            &cube
        };
        let mut entity = commands.spawn(part(shape, s.pose.with_scale(s.size), s.color));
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
    if map.3 == Level::Embassy {
        let marble = meshes.add(tiled_box(vec3(6.4, 0.01, 5.4)));
        commands.spawn(part(
            &marble,
            at(vec3(0., 0.005, -29.), vec3(25.6, 0.01, 21.6)),
            0xffffff,
        ));
        crate::embassy::decorate(commands, meshes, materials, assets);
        return;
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
    let [bush, scrub, groundcover, fern] = [
        "shrub_02.glb",
        "shrub_03.glb",
        "shrub_04.glb",
        "fern_02.glb",
    ]
    .map(|path| assets.load(GltfAssetLabel::Scene(0).from_asset(path)));
    for (i, (x, z)) in HIDEOUTS.into_iter().enumerate() {
        let towards = -vec3(x, 0., z).normalize();
        let across = Vec3::Y.cross(towards);
        let height = [1.24, 1.15, 1.32][i % 3];
        for (model, side, front, angle, size) in [
            (&bush, -0.36, 1.1, 1.36, height),
            (&bush, 0.34, 0.85, -1.7, height * 0.93),
            (&bush, 0.19, 1.25, 0.08, height * 0.92),
            (&bush, 0.53, 0.65, 3.2, height * 0.84),
            (&bush, -0.61, 0.6, 2.1, height * 0.88),
            (&bush, -0.30, -1.2, -1.1, height * 0.91),
            (&scrub, 0.87, 0.15, 0.34, 3.8),
            (&scrub, -0.90, -0.3, 3.26, 3.4),
            (&groundcover, -0.7, 1.52, 0.7, 3.8),
            (&fern, 0.1, 1.68, 0.9, 1.6),
            (&shrub, 0.42, -1.2, 0.2, 3.8),
        ] {
            let at = vec3(x, -0.025, z) + towards * front + across * side;
            commands.spawn((
                Concealment::Plants,
                SceneRoot(model.clone()),
                Transform::from_translation(at)
                    .with_rotation(Quat::from_rotation_y(angle + 0.06 * i as f32))
                    .with_scale(Vec3::splat(size)),
            ));
        }
    }
    // Mix low ferns, spreading shrubs and taller bushes along the woodland edges.
    for side in [-1., 1.] {
        for j in 0..44 {
            let t = j as f32;
            let x = if side < 0. { -15. } else { 20. };
            let z = 6. - t * 2.45 + (t * 1.7).sin();
            if side < 0. && (-26.0..-16.0).contains(&z) {
                continue;
            }
            let (model, size) = [
                (&bush, 1.1),
                (&fern, 1.6),
                (&scrub, 3.2),
                (&groundcover, 3.6),
            ][j % 4];
            let mut plant = commands.spawn((
                SceneRoot(model.clone()),
                Transform::from_xyz(x + 1.6 * (t * 2.7).cos(), -0.025, z)
                    .with_rotation(Quat::from_rotation_y(t * 2.4))
                    .with_scale(Vec3::splat(size * (1. + 0.19 * t.sin()))),
            ));
            if side < 0. {
                plant.insert(Concealment::Plants);
            }
        }
    }
    // Knee-to-waist cover between the grass and the taller woodland bushes.
    for side in [-1., 1.] {
        for j in 0..24 {
            let t = j as f32;
            let x = if side < 0. { -10.8 } else { 17.6 };
            let z = 4. - t * 4.4 + 1.4 * (t * 2.7).sin();
            if side < 0. && (-26.0..-16.0).contains(&z) {
                continue;
            }
            let mut shrub = commands.spawn((
                SceneRoot(bush.clone()),
                Transform::from_xyz(x + 0.6 * t.cos(), -0.02, z)
                    .with_rotation(Quat::from_rotation_y(1.55 + 0.24 * t.sin()))
                    .with_scale(Vec3::splat(0.48 + 0.09 * (t * 1.6).cos())),
            ));
            if side < 0. {
                shrub.insert(Concealment::Plants);
            }
        }
    }
    // Decorative firs stay beyond the playable boundary and inside the ground mesh.
    let mut tree = |x: f32, z: f32, t: f32, size: f32| {
        commands.spawn((
            SceneRoot(distant.clone()),
            Transform::from_xyz(x, -0.18, z)
                .with_rotation(Quat::from_rotation_y(t * 2.4))
                .with_scale(vec3(size * 1.24, size, size * 1.24)),
        ));
    };
    for side in [-1., 1.] {
        for j in 0..34 {
            let t = j as f32 + side;
            tree(
                side * (30. + 5. * (t * 2.7).cos()),
                10. - 3.55 * j as f32 + t.sin(),
                t,
                1.05 + 0.28 * t.sin(),
            );
        }
    }
    // Leave a clearing before the deeper woodland. Stagger the canopy in depth
    // and height so the skyline reads as groves rather than a straight fence.
    for j in 0..150 {
        let t = j as f32;
        let side = if j >= 110 { 1. } else { -1. };
        let x = side * (64. + 12. * (t * 1.39).sin() + 3. * (t * 3.1).cos());
        let z = 30. - (if j >= 110 { 3.7 * (t - 110.) } else { 1.4 * t }) + 3. * (t * 2.7).sin();
        tree(
            x,
            z,
            t,
            1.28 + 0.28 * (t * 0.17).cos() + 0.31 * (t * 2.16).sin(),
        );
    }
    for j in 0..38 {
        let t = j as f32;
        tree(
            -62. + 3.4 * t,
            -127. + 5. * (t * 2.11).sin(),
            t,
            1.1 + 0.37 * (t * 1.77).cos(),
        );
    }
    // Distances measured from the default spawn. Keep the centre lanes clear.
    let stations = crate::injury::STATIONS;
    let mut labels = Vec::new();
    for (i, (distance, x)) in stations.into_iter().enumerate() {
        let root = crate::injury::station(i);
        let pos = root.translation;
        let depth = -pos.z;
        commands
            .spawn((root, kit::Dummy::new(i), Visibility::default()))
            .with_children(|body| kit::soldier(body, assets));
        labels.push((x, depth, Some(distance)));
        let towards = -pos.normalize();
        let across = Vec3::Y.cross(towards);
        commands
            .spawn((
                Concealment::Plants,
                Transform::default(),
                Visibility::default(),
            ))
            .with_children(|bed| {
                let height = [0.64, 0.84, 0.96, 1.12][i];
                for (model, side, forward, angle, size) in [
                    (&bush, -0.5, 0.86, 1.35, height),
                    (&fern, 0.18, 1.35, 2.1, 1.55),
                    (&bush, 0.35, 0.86, 1.51, 0.50),
                    (&scrub, -0.8, 0.54, 2.6, 3.6 * height),
                    (&groundcover, -0.48, 1.8, 0.4, 3.3),
                    (&shrub, 0.22, -1.35, -0.3, 3.6),
                ] {
                    let base = pos + towards * forward + across * side - Vec3::Y * 0.025;
                    bed.spawn((
                        SceneRoot(model.clone()),
                        Transform::from_translation(base)
                            .with_rotation(Quat::from_rotation_y(angle))
                            .with_scale(Vec3::splat(size)),
                    ));
                }
                for j in 0..28 {
                    let a = j as f32 * 2.4;
                    let base =
                        pos + vec3(a.cos() * 1.45, 0., a.sin() * 1.3) * (0.35 + j as f32 / 36.);
                    bed.spawn((
                        SceneRoot(grass.clone()),
                        Transform::from_translation(base)
                            .with_rotation(Quat::from_rotation_y(a))
                            .with_scale(Vec3::splat(1.7 + 0.9 * a.sin())),
                    ));
                }
            });
    }
    // Seven-segment range markers. Hide the soldier labels until reveal.
    for (x, d, station) in BOARDS.map(|(x, d)| (x, d, None)).into_iter().chain(labels) {
        let number = station.unwrap_or(d);
        let scale = station.map_or(1., |m| (m / 17.).max(1.));
        let y = 2.44 + (scale - 1.) * 0.45;
        let marker = station.is_some();
        let label = format!("{}", number as u32);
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
                let center = x + (i as f32 - (label.len() - 1) as f32 * 0.5) * 0.18 * scale;
                let mut sign = commands.spawn(part(
                    &cube,
                    at(
                        vec3(center + u * 0.11 * scale, y + v * 0.11 * scale, -d + 0.01),
                        w * scale,
                    ),
                    0xffcf63,
                ));
                if marker {
                    sign.insert((Concealment::Markers, Visibility::Hidden));
                }
            }
        }
        let mut sign = commands.spawn(part(
            &cube,
            at(
                vec3(x, y, -d - 0.02),
                vec3(0.69 * scale, 0.36 * scale, 0.04),
            ),
            0x252928,
        ));
        if marker {
            sign.insert((Concealment::Markers, Visibility::Hidden));
        }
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
}

// Project each face in metres, keeping masonry courses horizontal on all walls.
fn tiled_box(repeats: Vec3) -> Mesh {
    project_uv(Mesh::from(Cuboid::default()), repeats, Vec3::ZERO)
}
fn project_uv(mut mesh: Mesh, repeats: Vec3, origin: Vec3) -> Mesh {
    let positions = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let normals = mesh
        .attribute(Mesh::ATTRIBUTE_NORMAL)
        .unwrap()
        .as_float3()
        .unwrap();
    let uv: Vec<[f32; 2]> = positions
        .iter()
        .zip(normals)
        .map(|(p, n)| {
            let v = (Vec3::from_array(*p) + Vec3::splat(0.5)) * repeats + origin;
            if n[1] != 0. {
                [v.x, v.z]
            } else if n[0] != 0. {
                [-n[0] * v.z, -v.y]
            } else {
                [n[2] * v.x, -v.y]
            }
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh
}

// Give the first solid ownership of a shared plane. Subtract just the
// overlapping rectangle from later faces, leaving collision geometry intact.
fn trim_shared_faces(
    s: &crate::sim::Solid,
    earlier: &[crate::sim::Solid],
    period: f32,
) -> Option<Mesh> {
    if s.pose.rotation != Quat::IDENTITY {
        return None;
    }
    let mut planes: [Vec<Rect>; 6] = default();
    let min = s.pose.translation - s.size * 0.5;
    let max = min + s.size;
    for b in earlier {
        if b.pose.rotation != Quat::IDENTITY {
            continue;
        }
        let lo = b.pose.translation - b.size * 0.5;
        let hi = lo + b.size;
        if min.cmpge(hi).any() || max.cmple(lo).any() {
            continue;
        }
        for axis in 0..3 {
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            let rect = Rect::new(lo[u], lo[v], hi[u], hi[v]);
            if (min[axis] - lo[axis]).abs() < 0.0001 {
                planes[axis * 2].push(rect);
            }
            if (max[axis] - hi[axis]).abs() < 0.0001 {
                planes[axis * 2 + 1].push(rect);
            }
        }
    }
    let masonry = matches!(
        s.color,
        0x8f4a35 | 0x5e3523 | 0xd6b997 | 0xc39f7c | 0xa99a7b | 0xcbb591
    );
    if !masonry && planes.iter().all(Vec::is_empty) {
        return None;
    }
    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    for (face, cuts) in planes.into_iter().enumerate() {
        let axis = face / 2;
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let mut pieces = vec![Rect::new(min[u], min[v], max[u], max[v])];
        for cut in cuts {
            let mut out = Vec::new();
            for r in pieces {
                let a = r.min.max(cut.min);
                let b = r.max.min(cut.max);
                if a.cmpge(b).any() {
                    out.push(r);
                    continue;
                }
                for (lo, hi) in [
                    (r.min, vec2(a.x, r.max.y)),
                    (vec2(b.x, r.min.y), r.max),
                    (vec2(a.x, r.min.y), vec2(b.x, a.y)),
                    (vec2(a.x, b.y), vec2(b.x, r.max.y)),
                ] {
                    if (hi - lo).min_element() > 0.00001 {
                        out.push(Rect { min: lo, max: hi });
                    }
                }
            }
            if out.len() > 256 {
                return None;
            }
            pieces = out;
        }
        let positive = face % 2 == 1;
        let mut normal = Vec3::ZERO;
        normal[axis] = if positive { 1. } else { -1. };
        // Interpolate weathering over small patches on vertical walls only.
        // Generate once at load time, without extra textures or draw passes.
        if masonry && axis != 1 {
            let mut cells = Vec::new();
            for r in pieces {
                let count = (r.size() / 0.58).ceil().max(Vec2::ONE).as_uvec2();
                if cells.len() + count.x as usize * count.y as usize > 8192 {
                    return None;
                }
                let step = r.size() / count.as_vec2();
                for i in 0..count.x {
                    for j in 0..count.y {
                        let lo = r.min + step * vec2(i as f32, j as f32);
                        cells.push(Rect {
                            min: lo,
                            max: lo + step,
                        });
                    }
                }
            }
            pieces = cells;
        }
        for r in pieces {
            let order = if positive {
                [0, 1, 3, 0, 3, 2]
            } else {
                [0, 3, 1, 0, 2, 3]
            };
            for i in order {
                let mut p = normal * 0.5;
                p[u] = ((if i & 1 == 0 { r.min.x } else { r.max.x }) - min[u]) / s.size[u] - 0.5;
                p[v] = ((if i & 2 == 0 { r.min.y } else { r.max.y }) - min[v]) / s.size[v] - 0.5;
                vertices.push(p.to_array());
                normals.push(normal.to_array());
            }
        }
    }
    let mut mesh = Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default());
    if masonry {
        let colors: Vec<_> = vertices
            .iter()
            .map(|p| {
                let world = s.pose.translation + Vec3::from_array(*p) * s.size;
                wall_weathering(world)
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vertices);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    Some(project_uv(mesh, s.size / period, min / period))
}

#[test]
fn shared_faces_preserve_uncovered_area() {
    let mut map = Range::default();
    map.block("wall", Vec3::X, Vec3::splat(2.), 0);
    map.block("wall", Vec3::ZERO, Vec3::splat(2.), 0);
    let mesh = trim_shared_faces(&map.0[1], &map.0[..1], 1.).unwrap();
    let points = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let area: f32 = points
        .chunks_exact(3)
        .map(|t| {
            let a = Vec3::from_array(t[0]);
            (Vec3::from_array(t[1]) - a)
                .cross(Vec3::from_array(t[2]) - a)
                .length()
                / 2.
        })
        .sum();
    // Two end caps plus four half-faces, in unit cube coordinates.
    assert!((area - 4.).abs() < 0.0001);
}

#[test]
fn retina_modes_preserve_aspect_and_small_windows() {
    let size = uvec2(3456, 2234);
    assert_eq!(world_size(size, Detail::Native), size);
    for mode in [Detail::High, Detail::Performance] {
        let small = uvec2(1280, 720);
        assert_eq!(world_size(small, mode), small);
        let reduced = world_size(size, mode);
        assert!((reduced.x as f32 / reduced.y as f32 - 3456. / 2234.).abs() < 0.001);
    }
    assert!(world_size(size, Detail::High).x > world_size(size, Detail::Performance).x);
}

// Mix broad exposure changes, narrow rain streaks and a damp base in
// world space. Adjacent walls share the pattern across mesh boundaries.
fn wall_weathering(p: Vec3) -> [f32; 4] {
    let noise = |q: Vec3| {
        let i = q.floor();
        let f = q - i;
        let t = f * f * (Vec3::splat(3.) - f * 2.);
        let hash = |v: Vec3| {
            let mut x = (v.x as i32 as u32).wrapping_mul(73856093)
                ^ (v.y as i32 as u32).wrapping_mul(19349663)
                ^ (v.z as i32 as u32).wrapping_mul(83492791);
            x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
            (x ^ (x >> 15)) as f32 / u32::MAX as f32
        };
        let row = |v| hash(v).lerp(hash(v + Vec3::X), t.x);
        let plane = |v| row(v).lerp(row(v + Vec3::Y), t.y);
        plane(i).lerp(plane(i + Vec3::Z), t.z)
    };
    let patch = noise(p * vec3(0.23, 0.42, 0.23));
    let rain = noise(p * vec3(1.38, 0.24, 1.38));
    let damp = (1. - p.y.max(0.) / (0.45 + rain * 1.7)).max(0.);
    let shade = 0.56 + 0.58 * patch + 0.3 * rain - 0.31 * damp;
    [
        shade * (1. - 0.15 * damp),
        shade,
        shade * (1.09 - 0.16 * patch),
        1.,
    ]
}
