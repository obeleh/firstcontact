//! The soldier's uniform material, hair, ghillie strips and swinging webbing.
//! The skinned body in `skin.rs` wears the uniform.
use super::*;
use bevy::image::{
    ImageAddressMode::Repeat, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
};

/// The bareheaded model includes its own scalp and nape.
#[derive(Component)]
pub(super) struct Bareheaded;

#[derive(Component)]
pub(super) struct Ghillie;

#[derive(Resource)]
pub(super) struct Wardrobe {
    hair: Handle<Mesh>,
    strips: Handle<Mesh>,
    strap: Handle<Mesh>,
    whip: Handle<Mesh>,
    /// The whip's spring and the mount that holds it on the radio.
    gooseneck: Handle<Mesh>,
    mount: Handle<Mesh>,
    black: Handle<StandardMaterial>,
    brown: Handle<StandardMaterial>,
    faded: Handle<StandardMaterial>,
    cloth: Handle<StandardMaterial>,
}

impl FromWorld for Wardrobe {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let hair = meshes.add(hair_cards());
        let strips = meshes.add(ghillie_strips());
        let strap = meshes.add(Cuboid::new(0.027, 0.156, 0.005));
        let whip = meshes.add(ConicalFrustum {
            radius_top: 0.0016,
            radius_bottom: 0.0042,
            height: 0.42,
        });
        let gooseneck = meshes.add(ConicalFrustum {
            radius_top: 0.0055,
            radius_bottom: 0.0085,
            height: 0.06,
        });
        let mount = meshes.add(Cylinder::new(0.014, 0.022));
        let black = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.03, 0.03, 0.028),
                perceptual_roughness: 0.55,
                ..default()
            });
        let brown = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                cull_mode: None,
                double_sided: true,
                perceptual_roughness: 0.9,
                ..default()
            });
        let (normal, orm) = relief(
            &mut world.resource_mut::<Assets<Image>>(),
            include_bytes!("../assets/kit/twill-normal.png"),
            include_bytes!("../assets/kit/twill-orm.png"),
        );
        let assets = world.resource::<AssetServer>();
        let cloth = StandardMaterial {
            base_color: Color::srgb(0.86, 0.86, 0.84),
            base_color_texture: Some(
                assets
                    .load_builder()
                    .with_settings(|s: &mut ImageLoaderSettings| {
                        s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                            address_mode_u: Repeat,
                            address_mode_v: Repeat,
                            ..default()
                        });
                    })
                    .load("kit/field-ripstop.png"),
            ),
            normal_map_texture: Some(normal),
            occlusion_texture: Some(orm.clone()),
            metallic_roughness_texture: Some(orm),
            perceptual_roughness: 0.96,
            ..default()
        };
        let faded = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.99, 0.77, 0.66),
                ..cloth.clone()
            });
        let cloth = world.resource_mut::<Assets<StandardMaterial>>().add(cloth);
        Self {
            hair,
            strips,
            strap,
            whip,
            gooseneck,
            mount,
            black,
            brown,
            faded,
            cloth,
        }
    }
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Wardrobe>()
        .add_systems(Update, (detail, swing, skin));
}

// A close opponent adds the dithered variant of each uniform material.
impl Wardrobe {
    /// The field uniform, sun-faded for the veteran.
    pub(super) fn uniform(&self, veteran: bool) -> Handle<StandardMaterial> {
        if veteran {
            self.faded.clone()
        } else {
            self.cloth.clone()
        }
    }

    pub(super) fn prewarm(&self, camera: &mut ChildSpawnerCommands) {
        for (mesh, material) in [(&self.hair, &self.brown), (&self.strap, &self.cloth)] {
            camera.spawn((
                scene::warmup(mesh.clone(), material.clone()),
                uniform_range(),
            ));
        }
    }
}

fn uniform_range() -> bevy::camera::visibility::VisibilityRange {
    bevy::camera::visibility::VisibilityRange {
        start_margin: 0.0..0.0,
        end_margin: 8.0..10.0,
        use_aabb: false,
    }
}

pub(super) fn relief(
    images: &mut Assets<Image>,
    normal: &[u8],
    orm: &[u8],
) -> (Handle<Image>, Handle<Image>) {
    let mut add = |bytes: &[u8]| {
        let map = image::load_from_memory(bytes)
            .expect("bundled kit map")
            .into_rgba8();
        images.add(surfaces::make_linear_map_image(
            &map,
            map.width(),
            map.height(),
            Repeat,
            Repeat,
        ))
    };
    (add(normal), add(orm))
}

/// Curled, folded strips over the observer's draped hood (#570). The roots
/// sit inside the hood, leaving the face and the rifle sight line clear.
fn ghillie_strips() -> Mesh {
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut seed = 570u32;
    let mut sample = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16_777_216.
    };
    let palette = [
        [0.105, 0.116, 0.049],
        [0.16, 0.145, 0.075],
        [0.055, 0.077, 0.032],
        [0.185, 0.182, 0.108],
        [0.086, 0.081, 0.04],
    ];
    for i in 0..560 {
        // Stagger the roots around the taper from the nape to the crown.
        let crown = i >= 400;
        let h = if crown { 1. } else { sample() };
        let angle = (sample() - 0.5) * if crown { std::f32::consts::TAU } else { 4.85 };
        let (s, c) = angle.sin_cos();
        let out = vec3(s, 0., c);
        let side = vec3(c, 0., -s);
        let radius = if crown {
            sample() * 0.075
        } else {
            0.173 - 0.038 * h - 0.059 * h.powi(9)
        };
        let root = out * radius + Vec3::Y * (0.50 + 0.32 * h);
        let reach =
            0.032 + 0.026 * sample() + 0.046 * h.powi(8) - if crown { 0.38 * radius } else { 0. };
        let lift = if crown {
            0.014 + 0.016 * sample()
        } else {
            0.012
        };
        let fall = if crown {
            0.006 + 0.036 * sample()
        } else {
            0.064 + sample() * 0.068
        };
        let drift = (sample() - 0.5) * 0.105;
        let width = 0.004 + sample().powi(2) * 0.013;
        let twist = sample() - 0.5;
        let [r, g, b] = palette[(sample() * palette.len() as f32) as usize];
        let section = |t: f32, w: f32| {
            let rib = root
                + out * (reach * (2. * t - t * t))
                + side * (drift * t)
                + Vec3::Y * (4. * lift * t * (1. - t) - fall * t * t);
            let fold = if crown { Vec3::Y } else { out };
            let edge = (side + fold * (twist * (3. * t - 1.5))) * (width * w);
            [rib - edge, rib + fold * (width * w * 0.42), rib + edge]
        };
        let mut last = section(0., 0.35);
        for (t, w) in [(0.36, 1.), (0.7, 0.8), (1., 0.09)] {
            let next = section(t, w);
            for k in 0..2 {
                for vertex in [
                    last[k],
                    next[k],
                    last[k + 1],
                    last[k + 1],
                    next[k],
                    next[k + 1],
                ] {
                    positions.push(vertex.to_array());
                    let value = 0.62 + 0.38 * t;
                    colors.push([r * value, g * value, b * value, 1.]);
                }
            }
            last = next;
        }
    }
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_computed_flat_normals()
}

// Layer overlapping, tapered locks along the nape under the helmet rim.
fn hair_cards() -> Mesh {
    let mut positions = vec![];
    let mut colors = vec![];
    for i in 0..80 {
        let a = (i % 40) as f32 * 0.067 - 1.31;
        let layer = (i / 40) as f32;
        let root = vec3(
            0.097 * a.sin(),
            0.694 + layer * 0.015,
            0.091 * a.cos() - 0.009,
        );
        let half = vec3(a.cos(), 0., -a.sin()) * 0.009;
        let end = vec3(
            root.x * 0.84,
            0.55 + 0.041 * a.abs() + 0.035 * layer + 0.002 * ((i * 13) % 11) as f32,
            root.z * 0.86,
        );
        let mid = root.lerp(end, 0.49) + vec3(a.sin(), 0., a.cos()) * (0.006 + layer * 0.004);
        let shade = 0.018 + 0.004 * ((17 * i) % 7) as f32;
        for v in [
            root - half,
            mid - half,
            root + half,
            root + half,
            mid - half,
            mid + half,
            mid - half,
            end + half * 0.4,
            mid + half,
        ] {
            positions.push(v.to_array());
            colors.push([shade, shade * 0.72, shade * 0.49, 1.]);
        }
    }
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_computed_flat_normals()
}

/// Something hung from a soldier that swings from its own origin: a strap,
/// the antenna whip, the ghillie hood. It lags behind the body's
/// acceleration, springs back and stirs in the wind.
#[derive(Component, Clone, Copy)]
struct Dangle {
    /// How far one m/s² tilts it, radians.
    gain: f32,
    /// How far it can tilt either way, radians.
    reach: f32,
    /// Spring stiffness and damping, per second squared and per second.
    stiffness: f32,
    damping: f32,
    /// How far a full breeze tilts it, radians.
    breeze: f32,
    /// 1 when it stands up from its pivot, -1 when it hangs.
    up: f32,
    state: Swing,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Swing {
    last: Option<(Vec3, Vec3)>,
    /// Tilt about the local X then Z axis, and its rate.
    angle: Vec2,
    speed: Vec2,
}

impl Dangle {
    const fn new(
        gain: f32,
        reach: f32,
        stiffness: f32,
        damping: f32,
        breeze: f32,
        up: f32,
    ) -> Self {
        Self {
            gain,
            reach,
            stiffness,
            damping,
            breeze,
            up,
            state: Swing {
                last: None,
                angle: Vec2::ZERO,
                speed: Vec2::ZERO,
            },
        }
    }

    /// One step: `at` is the pivot in the world, `turn` the parent's world
    /// rotation and `wind` the world wind, 0 to about 1.
    fn step(&mut self, at: Vec3, turn: Quat, wind: Vec3, dt: f32) {
        let s = &mut self.state;
        let (velocity, accel) = match s.last {
            Some((old, old_velocity)) if old.distance_squared(at) < 0.25 => {
                let v = (at - old) / dt;
                (v, (v - old_velocity) / dt)
            }
            _ => (Vec3::ZERO, Vec3::ZERO),
        };
        s.last = Some((at, velocity));
        // It tilts against the acceleration and with the wind, in its
        // parent's frame. A turn about X carries an upright tip back (+Z),
        // a turn about Z carries it to -X; a hanging tip goes the other way.
        let push = turn.inverse() * (-accel.clamp_length_max(40.) * self.gain + wind * self.breeze);
        let target = (vec2(push.z, -push.x) * self.up).clamp_length_max(self.reach);
        s.speed += ((target - s.angle) * self.stiffness - s.speed * self.damping) * dt;
        s.angle = (s.angle + s.speed * dt).clamp_length_max(self.reach * 1.5);
    }

    fn rotation(&self) -> Quat {
        Quat::from_rotation_x(self.state.angle.x) * Quat::from_rotation_z(self.state.angle.y)
    }
}

/// Hangs a thigh pocket from its top edge so it bounces against the leg as
/// the soldier walks. `pivot` is the top of the pocket in the thigh's frame
/// and `seat` moves it onto the trousers. It is flattened against the leg.
pub(super) fn hang_pocket(
    commands: &mut Commands,
    thigh: Entity,
    pocket: Entity,
    pivot: Vec3,
    seat: Vec3,
) {
    let hinge = commands
        .spawn((
            ChildOf(thigh),
            Dangle::new(0.008, 0.14, 150., 9., 0., -1.),
            Hang(Quat::IDENTITY),
            Transform::from_translation(pivot + seat).with_scale(vec3(0.6, 1., 1.)),
            Visibility::default(),
        ))
        .id();
    commands
        .entity(pocket)
        .insert((ChildOf(hinge), Transform::from_translation(-pivot)));
}

/// Where a pose sets the dangle's resting transform.
#[derive(Component, Clone, Copy)]
struct Hang(Quat);

type NewUniformJoint = (Added<kit::Joint>, Without<Bareheaded>);

fn detail(
    mut commands: Commands,
    joints: Query<(Entity, &kit::Joint, Has<Ghillie>), NewUniformJoint>,
    kit: Res<Wardrobe>,
) {
    for (parent, joint, ghillie) in &joints {
        let range = uniform_range();
        match joint {
            kit::Joint::Head => {
                if ghillie {
                    // The strips hang from the crown of the hood.
                    commands
                        .spawn((
                            ChildOf(parent),
                            Dangle::new(0.004, 0.035, 60., 8., 0.03, -1.),
                            Hang(Quat::IDENTITY),
                            Transform::from_xyz(0., 0.7, 0.),
                            Visibility::default(),
                        ))
                        .with_child((
                            Mesh3d(kit.strips.clone()),
                            MeshMaterial3d(kit.brown.clone()),
                            Transform::from_xyz(0., -0.7, 0.),
                            range.clone(),
                        ));
                }
                commands.spawn((
                    ChildOf(parent),
                    Mesh3d(kit.hair.clone()),
                    MeshMaterial3d(kit.brown.clone()),
                    range,
                ));
            }
            kit::Joint::Chest => {
                // The radio's whip antenna, up from the back of the carrier.
                let lean = Quat::from_rotation_x(0.22) * Quat::from_rotation_z(0.08);
                commands
                    .spawn((
                        ChildOf(parent),
                        Dangle::new(0.02, 0.45, 90., 5., 0.12, 1.),
                        Hang(lean),
                        Transform::from_xyz(-0.11, 0.33, 0.15).with_rotation(lean),
                        Visibility::default(),
                    ))
                    .with_children(|whip| {
                        whip.spawn((
                            Mesh3d(kit.gooseneck.clone()),
                            MeshMaterial3d(kit.black.clone()),
                            Transform::from_xyz(0., 0.03, 0.),
                            range.clone(),
                        ));
                        whip.spawn((
                            Mesh3d(kit.whip.clone()),
                            MeshMaterial3d(kit.black.clone()),
                            Transform::from_xyz(0., 0.27, 0.),
                            range.clone(),
                        ));
                    });
                commands.spawn((
                    ChildOf(parent),
                    Mesh3d(kit.mount.clone()),
                    MeshMaterial3d(kit.black.clone()),
                    Transform::from_xyz(-0.11, 0.33, 0.15).with_rotation(lean),
                    range.clone(),
                ));
                commands
                    .spawn((
                        ChildOf(parent),
                        Dangle::new(0.012, 0.4, 120., 14., 0.08, -1.),
                        Hang(Quat::IDENTITY),
                        Transform::from_xyz(0.146, 0.225, -0.177),
                        Visibility::default(),
                    ))
                    .with_child((
                        Mesh3d(kit.strap.clone()),
                        MeshMaterial3d(kit.cloth.clone()),
                        Transform::from_xyz(0., -0.078, 0.),
                        range,
                    ));
            }
            _ => {}
        }
    }
}

fn swing(
    time: Res<Time>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut hung: Query<(&mut Dangle, &Hang, &mut Transform, &GlobalTransform)>,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0. {
        return;
    }
    let t = time.elapsed_secs();
    for (mut dangle, hang, mut local, world) in &mut hung {
        let at = world.translation();
        // Hung parts fade out at ten metres. Drop accumulated motion
        // outside that range so a return cannot kick them.
        if at.distance_squared(camera.translation()) > 10. * 10. {
            if dangle.state != Swing::default() {
                dangle.state = Swing::default();
                local.rotation = hang.0;
            }
            continue;
        }
        let parent = world.rotation() * local.rotation.inverse();
        dangle.step(at, parent, breeze(t, at), dt);
        local.rotation = hang.0 * dangle.rotation();
    }
}

/// A steady breeze across the map with gusts that roll through it.
fn breeze(seconds: f32, at: Vec3) -> Vec3 {
    let roll = seconds * 1.3 - (at.x + at.z) * 0.15;
    let gust = 0.55 + 0.3 * roll.sin() * (seconds * 0.37).sin() + 0.15 * (roll * 3.1).sin();
    vec3(0.92, 0., 0.39) * gust
}

fn skin(
    faces: Query<(&Name, &Children), Added<Name>>,
    handles: Query<&MeshMaterial3d<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (name, children) in &faces {
        if name.as_str() != "face1" {
            continue;
        }
        for e in children {
            if let Ok(handle) = handles.get(*e)
                && let Some(mut mat) = materials.get_mut(&handle.0)
            {
                // Approximate thin-tissue backlighting without a screen-space blur.
                mat.diffuse_transmission = 0.12;
                mat.perceptual_roughness = 0.63;
                mat.reflectance = 0.32;
            }
        }
    }
}

#[cfg(test)]
mod dangle_tests {
    use super::*;

    fn settle(d: &mut Dangle, path: impl Fn(f32) -> Vec3, wind: Vec3, seconds: f32) -> Vec<Vec2> {
        let dt = 1. / 120.;
        (0..(seconds / dt) as usize)
            .map(|i| {
                d.step(path(i as f32 * dt), Quat::IDENTITY, wind, dt);
                d.state.angle
            })
            .collect()
    }

    #[test]
    fn a_whip_swings_back_when_the_soldier_starts_then_settles() {
        let mut whip = Dangle::new(0.02, 0.45, 90., 5., 0.12, 1.);
        // Standing, then speeding up forward (-Z) to 5 m/s over 0.6 s.
        let run = |t: f32| {
            let t = (t - 0.5).max(0.);
            let ramp = t.min(0.6);
            Vec3::NEG_Z * (5. / 1.2 * ramp * ramp + 5. * (t - ramp))
        };
        let angles = settle(&mut whip, run, Vec3::ZERO, 4.);
        let start = &angles[60..180];
        // Pushed forward, the tip lags behind: it tilts back (+X turn).
        assert!(start.iter().any(|a| a.x > 0.1), "{:?}", &start[..8]);
        assert!(angles.last().unwrap().length() < 0.02);
    }

    #[test]
    fn wind_leans_it_downwind_and_nothing_moves_in_still_air() {
        let mut strips = Dangle::new(0.004, 0.035, 60., 8., 0.03, -1.);
        let still = settle(&mut strips, |_| Vec3::ZERO, Vec3::ZERO, 2.);
        assert!(still.iter().all(|a| *a == Vec2::ZERO));
        let blown = settle(&mut strips, |_| Vec3::ZERO, Vec3::X, 3.);
        // Wind along +X turns it about Z towards +X: a positive Z turn
        // carries a hanging tip (below the pivot) towards +X.
        let a = *blown.last().unwrap();
        assert!(a.y > 0.02 && a.y <= 0.035 * 1.5, "{a}");
    }

    #[test]
    fn a_teleport_does_not_kick_it() {
        let mut whip = Dangle::new(0.02, 0.45, 90., 5., 0.12, 1.);
        let jump = |t: f32| {
            if t < 1. {
                Vec3::ZERO
            } else {
                vec3(30., 0., 0.)
            }
        };
        assert!(
            settle(&mut whip, jump, Vec3::ZERO, 2.)
                .iter()
                .all(|a| a.length() < 1e-6)
        );
    }
}
