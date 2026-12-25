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
    /// The simulation clock, which times the sensors' blink.
    pub clock: f32,
}

/// A motion sensor's LED flashes once in this many seconds. It makes no
/// sound, so only sight gives it away (#359).
pub const SENSOR_PULSE: f32 = 1.5;
/// Seconds of each pulse the LED stays lit.
const SENSOR_LIT: f32 = 0.15;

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

#[derive(Resource)]
pub struct Looks {
    body: Handle<Mesh>,
    paint: Handle<StandardMaterial>,
    ball: Handle<Mesh>,
    volume: Handle<Image>,
    smoke_card: Handle<Mesh>,
    smoke_texture: Handle<Image>,
    casing: Handle<Mesh>,
    led: Handle<Mesh>,
    glow: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct Body;

/// Held items are children of the shadow hand, separate from the live
/// projectiles and placed sensors managed by `update` and `sensors`.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    Grenade,
    Sensor,
}

pub(super) fn shadow_items(
    mut commands: Commands,
    looks: Res<Looks>,
    grip: Single<Entity, With<super::kit::LocalGrip>>,
) {
    commands.entity(*grip).with_children(|hand| {
        for (item, mesh) in [(Held::Grenade, &looks.body), (Held::Sensor, &looks.casing)] {
            hand.spawn((
                item,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(looks.paint.clone()),
                Transform::from_xyz(-0.02, 0.045, -0.035),
                Visibility::Hidden,
            ));
        }
    });
}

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

#[derive(Component)]
pub struct SmokeVolume(Vec3);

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
        volume: images.add(smoke_volume()),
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

/// Bake a mature Smokescreen cloud once. The shared simulation owns its
/// world-space growth and fade, including when joining a match mid-cloud.
/// Sample in free space because the server uses an ellipsoid on every map.
fn smoke_volume() -> Image {
    use smokescreen::{CloudSpec, Config, FlatGround, Smokes, Style, Units, UpAxis, glam};
    let mut smoke = Smokes::new(
        Config::new(Units::METRES_Y_UP, 64.),
        FlatGround::new(-10., UpAxis::Y),
    );
    smoke.pop(CloudSpec::new(glam::Vec3::ZERO, 0, 484, Style::Volumetric));
    smoke.advance(192);
    let view = smoke.view(192);
    const SIDE: u32 = 32;
    let mut pixels = Vec::with_capacity(SIDE.pow(3) as usize);
    for z in 0..SIDE {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let p = (glam::Vec3::new(x as f32, y as f32, z as f32) + 0.5) * (2. / SIDE as f32)
                    - glam::Vec3::ONE;
                let noise = super::sky::fbm_3d(Vec3::from_array(p.to_array()) * 4., 3);
                let density = view.density_at(p * (4.4 - 1.6 * noise));
                // The sight blocker reaches 0.64 in texture space. Keep it
                // opaque, but give incoming light a gradual path into it:
                // Bevy attenuates light exponentially in dense samples.
                let r = p.length();
                let core = ((0.74 - r) / 0.12).clamp(0., 1.);
                let edge = ((0.96 - r) / 0.32).clamp(0., 1.);
                let wisps = density.max(core).clamp(0., 1.) * (0.45 + 0.55 * noise);
                let veil = (0.08 + 0.14 * noise) * edge;
                pixels.push((255. * (wisps * edge * edge).max(veil)) as u8);
            }
        }
    }
    Image::new(
        Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: SIDE,
        },
        TextureDimension::D3,
        pixels,
        TextureFormat::R8Unorm,
        default(),
    )
}

fn cloud_pose(cloud: &Smoke) -> Transform {
    Transform::from_translation(cloud.center())
        .with_rotation(Quat::from_rotation_y(cloud.age * 0.06))
        .with_scale(vec3(1., SMOKE_FLAT, 1.) * (2.5 * cloud.radius()))
}

const SMOKE_DENSITY: f32 = 1.65;

/// One depth-tested ray-marched volume per smoke grenade. Capture zone
/// markers keep their low, translucent cards.
pub fn smoke(
    mut commands: Commands,
    looks: Res<Looks>,
    grenades: Res<Grenades>,
    mut volumes: Query<(
        Entity,
        &SmokeVolume,
        &mut Transform,
        &mut bevy::light::FogVolume,
    )>,
) {
    for (entity, source, mut pose, mut fog) in &mut volumes {
        if let Some(cloud) = grenades.smokes.iter().find(|s| s.pos == source.0) {
            *pose = cloud_pose(cloud);
            fog.density_factor = SMOKE_DENSITY * cloud.density();
        } else {
            commands.entity(entity).despawn();
        }
    }
    for cloud in &grenades.smokes {
        if volumes
            .iter()
            .any(|(_, source, _, _)| source.0 == cloud.pos)
        {
            continue;
        }
        commands.spawn((
            SmokeVolume(cloud.pos),
            cloud_pose(cloud),
            bevy::light::FogVolume {
                density_texture: Some(looks.volume.clone()),
                density_factor: SMOKE_DENSITY * cloud.density(),
                scattering_asymmetry: 0.,
                light_intensity: 12.,
                ..default()
            },
        ));
    }
}

/// One billow of the low haze over the capture zone (#329). Unlike a
/// smoke grenade's cloud it never hides anyone: the simulation does not
/// know it is there.
#[derive(Component)]
pub struct Haze {
    offset: Vec3,
    size: f32,
    phase: f32,
}

/// Billows in the zone's haze.
const HAZE_PUFFS: usize = 16;
/// Each billow's opacity at full strength. The billows lie low, so chest
/// and head height stay in plain view through every billow on the way.
const HAZE_ALPHA: f32 = 0.18;
/// Flatten the stronger haze so its densest part stays below the waist.
const HAZE_HEIGHT: f32 = 0.64;
/// Seconds the haze takes to rise or clear.
const HAZE_FADE: f32 = 0.6;

/// Billows spread over the whole zone, lying low as ground haze:
/// offset from the zone's centre on the ground, card radius and phase.
fn haze_layout(radius: f32) -> impl Iterator<Item = (Vec3, f32, f32)> {
    (0..HAZE_PUFFS).map(move |i| {
        let phase = i as f32 * 2.399_963;
        let reach = radius * 0.85 * ((i as f32 + 0.5) / HAZE_PUFFS as f32).sqrt();
        let lift = 0.2 + 0.15 * (phase * 1.3).sin();
        let size = 0.95 + 0.2 * (phase * 1.7).sin();
        (
            vec3(phase.cos() * reach, lift, phase.sin() * reach),
            size,
            phase,
        )
    })
}

/// What the capture zone's haze shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HazeShade {
    /// Plain smoke grey: nobody is gaining on the zone, but the haze still
    /// marks where it is (#424).
    Neutral,
    /// The colour of the team alone in the zone and gaining on it (#329).
    Team(crate::net::Team),
}

/// The plain grey of the zone's haze and of a smoke grenade.
const SMOKE_GREY: Srgba = Srgba::rgb(0.66, 0.66, 0.64);

/// The haze a match shows: in any Capture match, the team gaining on the
/// zone in a live round, else neutral grey. No haze in other modes.
pub fn haze_shade(game: Option<crate::net::Match>) -> Option<HazeShade> {
    use crate::net::{GameMode, Phase};
    let game = game.filter(|g| g.mode == GameMode::Capture)?;
    Some(match game.capturing.filter(|_| game.phase == Phase::Live) {
        Some(team) => HazeShade::Team(team),
        None => HazeShade::Neutral,
    })
}

/// The haze's colour: grey, or the team's with a little of the smoke's grey.
fn haze_tint(shade: HazeShade) -> Srgba {
    match shade {
        HazeShade::Neutral => Srgba::rgb(0.86, 0.86, 0.84),
        HazeShade::Team(team) => {
            SMOKE_GREY.mix(&super::match_hud::team_color(team).to_srgba(), 0.9)
        }
    }
}

/// Keeps visible smoke over the capture zone in Capture matches: grey while
/// nobody gains on it (#424), in the capturing team's colour while one does
/// (#329). The colour eases between the two; the haze clears in other modes.
#[allow(clippy::too_many_arguments)]
pub fn zone_haze(
    mut commands: Commands,
    looks: Res<Looks>,
    link: Option<Res<crate::net::Client>>,
    map: Res<crate::sim::Range>,
    time: Res<Time>,
    camera: Single<&Transform, (With<Camera3d>, Without<Haze>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut billows: Query<(
        &Haze,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    // How strong the haze is now, and the colour it shows.
    mut shown: Local<(f32, Option<Srgba>)>,
) {
    let game = link.as_deref().and_then(|l| l.game());
    let target = haze_shade(game).map(haze_tint);
    let (strength, colour) = &mut *shown;
    let step = time.delta_secs() / HAZE_FADE;
    *strength = if target.is_some() {
        (*strength + step).min(1.)
    } else {
        (*strength - step).max(0.)
    };
    *colour = match (*colour, target) {
        (Some(now), Some(target)) => Some(now.mix(&target, step.min(1.))),
        (now, target) => target.or(now),
    };
    let zone = crate::net::GameMode::Capture.objective();
    let (Some(zone), Some(tint)) = (zone, colour.map(Color::from)) else {
        return;
    };
    if billows.is_empty() {
        if *strength == 0. {
            return;
        }
        let material = materials.add(StandardMaterial {
            base_color: tint.with_alpha(0.),
            alpha_mode: AlphaMode::Blend,
            base_color_texture: Some(looks.smoke_texture.clone()),
            unlit: true,
            ..default()
        });
        for (offset, size, phase) in haze_layout(zone.radius) {
            commands.spawn((
                Haze {
                    offset,
                    size,
                    phase,
                },
                Mesh3d(looks.smoke_card.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_scale(Vec3::ZERO),
                Visibility::Hidden,
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ));
        }
        return;
    }
    let visible = if *strength > 0. {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let ground = map
        .surface_height(zone.center.x, zone.center.y)
        .unwrap_or(0.);
    let centre = vec3(zone.center.x, ground, zone.center.y);
    let age = time.elapsed_secs();
    let mut tinted = false;
    for (haze, mut pose, mut shown, material) in &mut billows {
        shown.set_if_neq(visible);
        if !tinted && let Some(material) = materials.get_mut(&material.0) {
            material.base_color = tint.with_alpha(HAZE_ALPHA * *strength);
            tinted = true;
        }
        let drift = Quat::from_rotation_y(age * 0.04);
        let swell = 1. + 0.08 * (age * 0.7 + haze.phase).sin();
        pose.translation = centre + drift * haze.offset;
        pose.rotation = camera.rotation;
        pose.scale = vec3(1., HAZE_HEIGHT, 1.) * (haze.size * swell);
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

#[test]
fn smoke_has_a_dense_core_and_clear_volume_boundaries() {
    let image = smoke_volume();
    assert_eq!(image.texture_descriptor.dimension, TextureDimension::D3);
    let side = image.width() as usize;
    let data = image.data.unwrap();
    let middle = side / 2;
    assert!(data[(middle * side + middle) * side + middle] > 100);
    for (i, density) in data.into_iter().enumerate() {
        let coords = [i % side, i / side % side, i / (side * side)];
        let r = (Vec3::from_array(coords.map(|c| c as f32 + 0.5)) * (2. / side as f32) - Vec3::ONE)
            .length();
        if r < 0.6 {
            assert!(density > 100, "thin core at {coords:?}");
        } else if (0.85..0.9).contains(&r) {
            assert!(
                (1..=32).contains(&density),
                "missing or opaque fringe at {coords:?}"
            );
        }
        if coords.contains(&0) || coords.contains(&(side - 1)) {
            assert_eq!(density, 0, "visible box face at {coords:?}");
        }
    }
}

#[cfg(test)]
mod sensor_tests {
    use super::*;

    #[test]
    fn a_sensor_flashes_once_a_pulse() {
        let sensor = vec3(3., 0.1, -7.);
        let dt = 1. / 64.;
        let ticks = (4. * SENSOR_PULSE / dt) as usize;
        let (mut flashes, mut lit, mut was) = (0, 0, false);
        for i in 1..=ticks {
            let on = sensor_lit(sensor, i as f32 * dt);
            flashes += usize::from(on && !was);
            lit += usize::from(on);
            was = on;
        }
        assert!((4..=5).contains(&flashes), "{flashes}");
        // Lit for a short flash of each pulse, not steadily.
        assert!(lit >= 4 && lit < ticks / 5, "{lit} of {ticks}");
        // A neighbour keeps its own phase.
        let other = sensor + vec3(1., 0., 0.);
        assert_ne!(pulse_phase(sensor, 1.), pulse_phase(other, 1.));
    }
}

#[cfg(test)]
mod haze_tests {
    use super::*;
    use crate::net::{GameMode, Match, Phase, Team};

    /// #329, #424: in a Capture match the haze always marks the zone. It
    /// shows the team gaining on it in a live round, else neutral grey.
    #[test]
    fn the_haze_follows_the_team_gaining_on_the_zone() {
        let live = |capturing| Match {
            phase: Phase::Live,
            mode: GameMode::Capture,
            capturing,
            ..default()
        };
        let shade = |game| haze_shade(Some(game));
        assert_eq!(
            shade(live(Some(Team::Gold))),
            Some(HazeShade::Team(Team::Gold))
        );
        assert_eq!(
            shade(live(Some(Team::Blue))),
            Some(HazeShade::Team(Team::Blue))
        );
        assert_eq!(
            shade(live(None)),
            Some(HazeShade::Neutral),
            "contested or empty"
        );
        for phase in [Phase::Warmup, Phase::Countdown, Phase::Over(None)] {
            let between = Match {
                phase,
                ..live(Some(Team::Gold))
            };
            assert_eq!(shade(between), Some(HazeShade::Neutral), "{phase:?}");
        }
        let team = Match {
            mode: GameMode::Team,
            ..live(Some(Team::Gold))
        };
        assert_eq!(shade(team), None);
        assert_eq!(haze_shade(None), None);
        // The two sides read apart, and the neutral haze is grey.
        let gold = haze_tint(HazeShade::Team(Team::Gold));
        let blue = haze_tint(HazeShade::Team(Team::Blue));
        let grey = haze_tint(HazeShade::Neutral);
        assert!(gold.red - gold.blue > 0.2 && blue.blue - blue.red > 0.2);
        let spread =
            grey.red.max(grey.green).max(grey.blue) - grey.red.min(grey.green).min(grey.blue);
        assert!(spread < 0.05 && grey.red > 0.5, "{grey:?}");
    }

    /// #329: however you look through the zone, the billows in the way add
    /// up to a distinct ground marker while keeping upper bodies clear.
    #[test]
    fn players_stay_in_view_through_the_haze() {
        let radius = GameMode::Capture.objective().unwrap().radius;
        let billows: Vec<_> = haze_layout(radius).collect();
        // Every billow sits over the zone and below head height.
        for &(offset, size, _) in &billows {
            assert!(offset.xz().length() < radius && offset.y < 0.5);
            assert!(size > 0.7);
        }
        // Card radius 1.03 at the largest swell.
        let reach = |size: f32| 1.03 * size * 1.08;
        // Worst veil low down (feet) and at chest and head height.
        let mut worst = [0f32; 2];
        for degrees in (0..180).step_by(5) {
            let along = Vec3::new(
                (degrees as f32).to_radians().cos(),
                0.,
                (degrees as f32).to_radians().sin(),
            );
            let across = Vec3::new(-along.z, 0., along.x);
            for side in -24..=24 {
                for height in [0.3, 0.8, 1.2, 1.7] {
                    let point = across * (side as f32 * 0.25) + Vec3::Y * height;
                    let layers = billows
                        .iter()
                        .filter(|(offset, size, _)| {
                            let to = *offset - point;
                            vec2(to.dot(across), to.y / HAZE_HEIGHT).length() < reach(*size)
                        })
                        .count();
                    let opacity = 1. - (1. - HAZE_ALPHA).powi(layers as i32);
                    let band = usize::from(height > 1.);
                    worst[band] = worst[band].max(opacity);
                }
            }
        }
        let [low, high] = worst;
        assert!(low > 0.65, "visible at all: {low}");
        assert!(low < 0.85, "players' feet vanish: {low}");
        assert!(high < 0.3, "players hide in it: {high}");
    }
}
