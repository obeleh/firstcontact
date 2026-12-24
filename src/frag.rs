//! Frag grenades, their explosions, smoke clouds and motion sensors as the
//! player sees them.
use crate::sim::{SENSOR_HEIGHT, SMOKE_FLAT, Smoke};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Grenades to draw this frame, explosions not yet shown, and the smoke
/// clouds hanging in the air.
#[derive(Resource, Default)]
pub struct Grenades {
    pub live: Vec<Vec3>,
    pub blasts: Vec<Vec3>,
    pub smokes: Vec<Smoke>,
    /// Centres of the motion sensors set down nearby (#209).
    pub sensors: Vec<Vec3>,
    /// The simulation clock, which times the sensors' blink and chirp.
    pub clock: f32,
}

/// A motion sensor's LED flashes, and it chirps, once in this many seconds.
pub const SENSOR_PULSE: f32 = 1.5;
/// Seconds of each pulse the LED stays lit.
const SENSOR_LIT: f32 = 0.15;
/// The chirp is heard within this distance.
pub const CHIRP_RANGE: f32 = 12.;

/// Where in its pulse a sensor is at `clock`. Each sensor keeps its own
/// phase, set by where it stands, so neighbours do not flash together.
fn pulse_phase(sensor: Vec3, clock: f32) -> f32 {
    let offset = (sensor.x * 0.73 + sensor.z * 1.37).rem_euclid(SENSOR_PULSE);
    (clock + offset).rem_euclid(SENSOR_PULSE)
}

/// Whether a sensor's LED is lit at `clock`.
pub fn sensor_lit(sensor: Vec3, clock: f32) -> bool {
    pulse_phase(sensor, clock) < SENSOR_LIT
}

/// The volume of a sensor's chirp heard at `ear`, if a pulse began after
/// `before` and by `clock`.
pub fn sensor_chirp(sensor: Vec3, ear: Vec3, before: f32, clock: f32) -> Option<f32> {
    let distance = sensor.distance(ear);
    let began = pulse_phase(sensor, clock) < clock - before;
    (began && distance < CHIRP_RANGE).then(|| 0.3 * (1. - distance / CHIRP_RANGE))
}

#[derive(Resource)]
pub struct Looks {
    body: Handle<Mesh>,
    paint: Handle<StandardMaterial>,
    ball: Handle<Mesh>,
    smoke_card: Handle<Mesh>,
    smoke_texture: Handle<Image>,
    casing: Handle<Mesh>,
    led: Handle<Mesh>,
    glow: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct Body;

/// A motion sensor's casing, at the sensor's centre.
#[derive(Component)]
pub struct Sensor(Vec3);

/// The LED on top of a motion sensor.
#[derive(Component)]
pub struct Led(Vec3);

/// A fireball or the smoke it leaves, `age` seconds after the blast.
#[derive(Component)]
pub struct Burst {
    age: f32,
    smoke: bool,
}

/// One camera-facing billow of a smoke cloud. Every puff of a cloud shares its
/// material, so the cloud fades as one.
#[derive(Component)]
pub struct Puff {
    /// The canister the cloud pours from; it identifies the cloud.
    cloud: Vec3,
    /// Place within the cloud, inside a unit sphere.
    offset: Vec3,
    size: f32,
    phase: f32,
}

/// Puffs per cloud. Enough overlap that a dense cloud is opaque.
const PUFFS: usize = 20;
const SMOKE_ALPHA: f32 = 0.69;
const FIRE_SECONDS: f32 = 0.35;
const SMOKE_SECONDS: f32 = 1.8;
const FIRE_LUMENS: f32 = 400_000.;

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Looks {
        body: meshes.add(Sphere::new(0.05)),
        paint: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.21, 0.12),
            perceptual_roughness: 0.7,
            ..default()
        }),
        ball: meshes.add(Sphere::new(1.)),
        smoke_card: meshes.add(RegularPolygon::new(1.03, 12)),
        smoke_texture: images.add(smoke_texture()),
        casing: meshes.add(Cuboid::new(0.12, 2. * SENSOR_HEIGHT, 0.08)),
        led: meshes.add(Sphere::new(0.012)),
        glow: materials.add(StandardMaterial {
            base_color: Color::srgb(1., 0.1, 0.05),
            emissive: LinearRgba::rgb(40., 2., 1.),
            unlit: true,
            ..default()
        }),
    });
}

/// Bake soft, irregular edges and low-contrast detail once for every cloud.
fn smoke_texture() -> Image {
    const SIDE: u32 = 128;
    let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = vec2(x as f32 + 0.5, y as f32 + 0.5) * (2. / SIDE as f32) - Vec2::ONE;
            let position = at.extend(4.2);
            let shape = super::sky::fbm_3d(position * 2.8, 4);
            let edge = (0.94 - at.length() + 0.12 * (shape - 0.5)).clamp(0., 0.43) / 0.43;
            let alpha = edge * edge * (3. - 2. * edge);
            let shade = (222. + 33. * shape) as u8;
            pixels.extend_from_slice(&[shade, shade, shade, (255. * alpha) as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

/// Fill the core as well as the edge so the cloud holds up from inside.
fn puff_layout() -> impl Iterator<Item = (Vec3, f32, f32)> {
    (0..PUFFS).map(|i| {
        let phase = i as f32 * 2.399_963;
        let lift = (i as f32 + 0.5) / PUFFS as f32;
        let y = lift * 1.2 - 0.45;
        let reach = 0.7 * (1. - (y * 0.8).powi(2)).max(0.).sqrt();
        let reach = reach * (0.65 + 0.35 * (phase * 2.31).sin());
        let offset = vec3(phase.cos() * reach, y, phase.sin() * reach);
        (offset, 0.52 + 0.12 * (phase * 1.7).sin(), phase)
    })
}

/// Keeps a set of puffs on every smoke cloud: grown and thinned with the
/// cloud, slowly turning, and gone with it.
pub fn smoke(
    mut commands: Commands,
    looks: Res<Looks>,
    grenades: Res<Grenades>,
    camera: Single<&Transform, (With<Camera3d>, Without<Puff>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut puffs: Query<(
        Entity,
        &Puff,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let mut drawn: Vec<Vec3> = vec![];
    for (entity, puff, mut pose, material) in &mut puffs {
        let Some(cloud) = grenades.smokes.iter().find(|s| s.pos == puff.cloud) else {
            commands.entity(entity).despawn();
            continue;
        };
        if !drawn.contains(&cloud.pos) {
            drawn.push(cloud.pos);
            if let Some(material) = materials.get_mut(&material.0) {
                material.base_color.set_alpha(SMOKE_ALPHA * cloud.density());
            }
        }
        let radius = cloud.radius();
        let turn = Quat::from_rotation_y(cloud.age * 0.06);
        let offset = turn * puff.offset * vec3(radius, radius * SMOKE_FLAT, radius);
        pose.translation = cloud.center() + offset;
        let roll = puff.phase + cloud.age * 0.14 * puff.phase.cos();
        let swell = 1. + 0.09 * (cloud.age * 0.9 + puff.phase).sin();
        pose.rotation = camera.rotation * Quat::from_rotation_z(roll);
        pose.scale = Vec3::splat(puff.size * radius * swell);
    }
    for cloud in grenades.smokes.iter().filter(|s| !drawn.contains(&s.pos)) {
        let material = materials.add(StandardMaterial {
            base_color: Color::srgba(0.66, 0.66, 0.64, SMOKE_ALPHA * cloud.density()),
            alpha_mode: AlphaMode::Blend,
            base_color_texture: Some(looks.smoke_texture.clone()),
            unlit: true,
            ..default()
        });
        for (offset, size, phase) in puff_layout() {
            commands.spawn((
                Puff {
                    cloud: cloud.pos,
                    offset,
                    size,
                    phase,
                },
                Mesh3d(looks.smoke_card.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(cloud.center()).with_scale(Vec3::ZERO),
                // Puffs would shadow one another in hard-edged discs.
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ));
        }
    }
}

/// Keeps a casing and an LED on every motion sensor nearby; the LED
/// flashes with the sensor's pulse.
pub fn sensors(
    mut commands: Commands,
    looks: Res<Looks>,
    grenades: Res<Grenades>,
    casings: Query<(Entity, &Sensor)>,
    mut leds: Query<(Entity, &Led, &mut Visibility)>,
) {
    let mut drawn = vec![];
    for (entity, sensor) in &casings {
        if grenades.sensors.contains(&sensor.0) {
            drawn.push(sensor.0);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (entity, led, mut visible) in &mut leds {
        if !grenades.sensors.contains(&led.0) {
            commands.entity(entity).despawn();
        } else if sensor_lit(led.0, grenades.clock) {
            visible.set_if_neq(Visibility::Inherited);
        } else {
            visible.set_if_neq(Visibility::Hidden);
        }
    }
    for &pos in grenades.sensors.iter().filter(|p| !drawn.contains(p)) {
        commands.spawn((
            Sensor(pos),
            Mesh3d(looks.casing.clone()),
            MeshMaterial3d(looks.paint.clone()),
            Transform::from_translation(pos),
        ));
        commands.spawn((
            Led(pos),
            Mesh3d(looks.led.clone()),
            MeshMaterial3d(looks.glow.clone()),
            Transform::from_translation(pos + Vec3::Y * (SENSOR_HEIGHT + 0.01)),
            Visibility::Hidden,
            bevy::light::NotShadowCaster,
        ));
    }
}

#[allow(clippy::type_complexity)]
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    looks: Res<Looks>,
    mut grenades: ResMut<Grenades>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut bodies: Query<(Entity, &mut Transform), (With<Body>, Without<Burst>)>,
    mut bursts: Query<(
        Entity,
        &mut Burst,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
        Option<&mut PointLight>,
    )>,
) {
    let mut live = grenades.live.iter();
    for (entity, mut pose) in &mut bodies {
        match live.next() {
            Some(&pos) => pose.translation = pos,
            None => commands.entity(entity).despawn(),
        }
    }
    for &pos in live {
        commands.spawn((
            Body,
            Mesh3d(looks.body.clone()),
            MeshMaterial3d(looks.paint.clone()),
            Transform::from_translation(pos),
        ));
    }
    for pos in grenades.blasts.drain(..) {
        let fire = materials.add(StandardMaterial {
            base_color: Color::srgba(1., 0.6, 0.2, 1.),
            emissive: LinearRgba::rgb(30., 12., 2.),
            alpha_mode: AlphaMode::Add,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Burst {
                age: 0.,
                smoke: false,
            },
            Mesh3d(looks.ball.clone()),
            MeshMaterial3d(fire),
            Transform::from_translation(pos).with_scale(Vec3::splat(0.4)),
            PointLight {
                color: super::scene::color(0xffb060),
                intensity: FIRE_LUMENS,
                range: 26.,
                ..default()
            },
        ));
        let smoke = materials.add(StandardMaterial {
            base_color: Color::srgba(0.45, 0.43, 0.4, 0.55),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 1.,
            ..default()
        });
        commands.spawn((
            Burst {
                age: 0.,
                smoke: true,
            },
            Mesh3d(looks.ball.clone()),
            MeshMaterial3d(smoke),
            Transform::from_translation(pos + Vec3::Y * 0.3).with_scale(Vec3::splat(0.7)),
        ));
    }
    let dt = time.delta_secs();
    for (entity, mut burst, mut pose, material, light) in &mut bursts {
        burst.age += dt;
        let life = if burst.smoke {
            SMOKE_SECONDS
        } else {
            FIRE_SECONDS
        };
        let t = burst.age / life;
        if t >= 1. {
            commands.entity(entity).despawn();
            continue;
        }
        let grow = 1. - (1. - t) * (1. - t);
        let fade = (1. - t) * (1. - t);
        if burst.smoke {
            pose.scale = Vec3::splat(0.7 + 3.6 * grow);
            pose.translation.y += 0.4 * dt;
        } else {
            pose.scale = Vec3::splat(0.4 + 3.1 * grow);
        }
        if let Some(material) = materials.get_mut(&material.0) {
            if burst.smoke {
                material.base_color.set_alpha(0.55 * fade);
            } else {
                material.emissive = LinearRgba::rgb(30., 12., 2.) * fade;
            }
        }
        if let Some(mut light) = light {
            light.intensity = FIRE_LUMENS * fade;
        }
    }
}

#[cfg(test)]
mod sensor_tests {
    use super::*;

    #[test]
    fn a_sensor_flashes_and_chirps_once_a_pulse_heard_only_nearby() {
        let sensor = vec3(3., 0.1, -7.);
        let dt = 1. / 64.;
        let ticks = (4. * SENSOR_PULSE / dt) as usize;
        let mut chirps = 0;
        let mut lit = 0;
        for i in 1..=ticks {
            let clock = i as f32 * dt;
            let ear = sensor + Vec3::X * 2.;
            if let Some(volume) = sensor_chirp(sensor, ear, clock - dt, clock) {
                assert!(volume > 0. && volume < 0.3);
                chirps += 1;
                assert!(sensor_lit(sensor, clock), "the LED flashes with the chirp");
            }
            lit += usize::from(sensor_lit(sensor, clock));
            let far = sensor + Vec3::X * (CHIRP_RANGE + 1.);
            assert!(sensor_chirp(sensor, far, clock - dt, clock).is_none());
        }
        assert_eq!(chirps, 4);
        // Lit for a short flash of each pulse, not steadily.
        assert!(lit >= 4 && lit < ticks / 5, "{lit} of {ticks}");
        // A neighbour keeps its own phase.
        let other = sensor + vec3(1., 0., 0.);
        assert_ne!(pulse_phase(sensor, 1.), pulse_phase(other, 1.));
    }
}
