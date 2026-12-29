//! Light shafts: a thin haze around the camera that the sun's shadow map
//! cuts through, so sunlight shows as shafts through trees, windows and
//! archways. Strongest with a low sun at dawn and sunset, faint at noon and
//! by moonlight, denser in light fog and off in dense fog, where the
//! distance fog already closes in.
//!
//! Fairness: the haze is purely visual. It dims a target by at most 1%
//! before the distance fog starts and never more than the distance fog
//! further out, so a player with it off (the Performance preset, or the
//! setting) sees no further. Its glow comes from the fog volume's
//! in-scattering boost, not from thicker haze.
//!
//! `FC_LIGHT_SHAFTS=auto|high|low|off` overrides the setting, for
//! screenshots.
use super::atmosphere::Sky;
use super::scene::Detail;
use super::settings::{Settings, Shafts};
use crate::weather::Atmosphere;
use bevy::camera::primitives::{Aabb, Frustum};
use bevy::light::{FogVolume, VolumetricFog};
use bevy::math::Vec3A;
use bevy::prelude::*;

/// The world-wide haze volume, unlike a grenade's smoke or blast cloud.
#[derive(Component)]
pub struct WorldHaze;

/// How far the haze reaches from the camera. Shafts further away are too
/// small to see, and a shorter ray takes finer raymarch steps.
const RADIUS: f32 = 120.;
/// How far it reaches up and down.
const HALF_HEIGHT: f32 = 60.;
/// Extinction per metre in clear air: 0.6% at 30 m, 2% at 100 m.
const DENSITY: f32 = 0.0002;
/// Most a target may dim before the distance fog starts.
const CLEAR_DIMMING: f32 = 0.01;
/// Light fog thickens the haze by this much.
const FOG_DENSITY: f32 = 2.5;
/// Below this distance-fog end the distance fog hides the shafts anyway.
const DENSE_FOG_END: f32 = 60.;
/// In-scattering boost with a low sun, and with the sun high overhead.
const LOW_SUN_LIGHT: f32 = 50.;
const HIGH_SUN_LIGHT: f32 = 2.8;
/// The glow, illuminance times boost, of a low clear sun (16 500 lux at
/// sunset); moonlight and twilight keep a tenth of it.
const LOW_SUN_GLOW: f32 = 16_500. * LOW_SUN_LIGHT;
const NIGHT_GLOW: f32 = 0.1 * LOW_SUN_GLOW;
/// The camera's raymarch steps without the haze, as smoke always had.
const SMOKE_STEPS: u32 = 32;
/// Keep shafts directional without bleaching the canopy when looking
/// into the sun. The forward phase peak relative to isotropic scattering
/// is (1 + g) / (1 - g)^2, about 4.8 here versus 28 at g = 0.75.
const ASYMMETRY: f32 = 0.45;

/// The haze an atmosphere asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haze {
    pub density: f32,
    pub light: f32,
}

impl Haze {
    /// The share of a target's light the haze takes away at `distance`.
    #[cfg(test)]
    pub fn dimming(self, distance: f32) -> f32 {
        1. - (-self.density * distance).exp()
    }
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The haze for `a`, or `None` in dense fog.
pub fn haze(a: &Atmosphere) -> Option<Haze> {
    if a.fog_end < DENSE_FOG_END {
        return None;
    }
    let [x, y, z] = a.sun_direction;
    let elevation = y / (x * x + z * z).sqrt().max(1e-3);
    // Ease from the low-sun boost to the noon one; the sun's own lux
    // rises meanwhile, so the glow still falls toward noon.
    let high = smoothstep(0.25, 1., elevation);
    let mut light = LOW_SUN_LIGHT.powf(1. - high) * HIGH_SUN_LIGHT.powf(high);
    if !a.overcast {
        // Moonlight and twilight keep a faint glow.
        light = light.max(NIGHT_GLOW / a.sun_illuminance.max(300.));
    }
    let foggy = a.fog_end < 200. && a.rain == 0.;
    let wanted = DENSITY * if foggy { FOG_DENSITY } else { 1. };
    // Thin the haze where the distance fog starts late, and keep its glow.
    let clear = -(1. - CLEAR_DIMMING).ln() / a.fog_start.max(1.);
    let density = wanted.min(clear);
    Some(Haze {
        density,
        light: light * wanted / density,
    })
}

pub(super) fn install(app: &mut App) {
    let forced = std::env::var("FC_LIGHT_SHAFTS")
        .ok()
        .and_then(|v| Shafts::parse(&v));
    app.insert_resource(Forced(forced))
        .add_systems(PostUpdate, apply.before(TransformSystems::Propagate));
}

#[derive(Resource)]
struct Forced(Option<Shafts>);

/// The world camera, never the haze volume it carries.
type WorldCamera = (With<Camera3d>, Without<WorldHaze>);
type SmokeCloud = (With<FogVolume>, Without<WorldHaze>);

// Each volume fills a transformed unit cube. Keep the full step count
// even if only a corner is visible. A cloud behind or outside the view
// cannot affect the image and needn't raise the cost of the entire sky.
fn reaches_view(frustum: &Frustum, pose: &Transform) -> bool {
    let bounds = Aabb {
        center: Vec3A::ZERO,
        half_extents: Vec3A::splat(0.5),
    };
    frustum.intersects_obb(&bounds, &pose.compute_affine(), true, false)
}

// March fewer samples through faint, uniform air. Keep the fine spacing
// for bright shafts (default daylight is 71% of a clear sunset) and for
// textured smoke and blast volumes, which use the same camera setting.
fn steps(choice: Shafts, detail: Detail, glow: f32, smoke: bool) -> Option<u32> {
    match choice {
        Shafts::Off => None,
        Shafts::Low => Some(16),
        Shafts::Auto if detail == Detail::Performance => None,
        Shafts::Auto if detail == Detail::High && !smoke && glow < 0.8 * LOW_SUN_GLOW * DENSITY => {
            Some(if detail.apple_high() { 4 } else { 12 })
        }
        Shafts::High | Shafts::Auto => Some(SMOKE_STEPS),
    }
}

/// Keep the camera's haze in step with the settings and atmosphere.
#[allow(clippy::too_many_arguments)]
fn apply(
    mut commands: Commands,
    settings: Res<Settings>,
    forced: Res<Forced>,
    detail: Res<Detail>,
    sky: Option<Res<Sky>>,
    mut camera: Query<(&Transform, &Projection, &mut VolumetricFog), WorldCamera>,
    smoke: Query<(&Transform, Has<ChildOf>), SmokeCloud>,
    mut volume: Query<(Entity, &mut Transform, &mut FogVolume), With<WorldHaze>>,
) {
    let Ok((eye, lens, mut fog)) = camera.single_mut() else {
        return;
    };
    let choice = forced.0.unwrap_or(settings.light_shafts());
    let wanted = sky.as_deref().and_then(|sky| {
        let haze = haze(&sky.now)?;
        let glow = sky.now.sun_illuminance * haze.light * haze.density;
        let visible = !smoke.is_empty() && {
            // This runs before transform propagation. Read this frame's
            // camera pose and conservatively keep any parented volumes.
            let frustum = lens.compute_frustum(&GlobalTransform::from(*eye));
            smoke
                .iter()
                .any(|(pose, parented)| parented || reaches_view(&frustum, pose))
        };
        Some((steps(choice, *detail, glow, visible)?, haze))
    });
    let Some((steps, haze)) = wanted else {
        for (entity, ..) in &volume {
            commands.entity(entity).despawn();
        }
        // Smoke grenades march with the camera's steps too.
        if fog.step_count != SMOKE_STEPS {
            fog.step_count = SMOKE_STEPS;
        }
        return;
    };
    if fog.step_count != steps {
        fog.step_count = steps;
    }
    let pose = Transform::from_translation(eye.translation).with_scale(Vec3::new(
        2. * RADIUS,
        2. * HALF_HEIGHT,
        2. * RADIUS,
    ));
    match volume.single_mut() {
        Ok((_, mut at, mut fog)) => {
            *at = pose;
            if fog.density_factor != haze.density || fog.light_intensity != haze.light {
                fog.density_factor = haze.density;
                fog.light_intensity = haze.light;
            }
        }
        Err(_) => {
            commands.spawn((
                WorldHaze,
                pose,
                FogVolume {
                    density_factor: haze.density,
                    absorption: 0.,
                    scattering: 1.,
                    scattering_asymmetry: ASYMMETRY,
                    light_intensity: haze.light,
                    ..default()
                },
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::{Environment, TimeOfDay, Weather};

    const TIMES: [TimeOfDay; 5] = [
        TimeOfDay::Default,
        TimeOfDay::Day,
        TimeOfDay::Dawn,
        TimeOfDay::Sunset,
        TimeOfDay::Night,
    ];
    const WEATHERS: [Weather; 9] = [
        Weather::Default,
        Weather::Clear,
        Weather::Clouded,
        Weather::Drizzle,
        Weather::Rain,
        Weather::LightFog,
        Weather::DenseFog,
        Weather::Snow,
        Weather::Storm,
    ];

    /// A map whose distance fog starts far out, as Waldau's does.
    fn long_fog() -> crate::sim::maps::MapEnvironment {
        crate::sim::maps::MapEnvironment {
            fog_start: Some(110.),
            fog_end: Some(540.),
            ..Default::default()
        }
    }

    /// The haze is purely visual: a player who turns it off must not see
    /// further. It dims a target at 30 m by under 1% and never by more than
    /// the distance fog already does further out.
    #[test]
    fn the_haze_never_hides_more_than_the_distance_fog() {
        let clock = (0..48).map(|half_hour| TimeOfDay::At(half_hour * 30));
        let map = long_fog();
        let maps = [None, Some(&map)];
        for time in TIMES.into_iter().chain(clock) {
            for (weather, map) in WEATHERS.into_iter().flat_map(|w| maps.map(|m| (w, m))) {
                let a = Atmosphere::new(map, Environment { time, weather });
                let Some(h) = haze(&a) else { continue };
                let distance_fog =
                    |d: f32| ((d - a.fog_start) / (a.fog_end - a.fog_start)).clamp(0., 1.);
                for d in [10., 30., 50., 100., 200.] {
                    let budget = distance_fog(d).max(CLEAR_DIMMING) + 1e-6;
                    assert!(
                        h.dimming(d) <= budget,
                        "{time:?} {weather:?}: {:.3} at {d} m over {budget:.3}",
                        h.dimming(d)
                    );
                }
            }
        }
    }

    #[test]
    fn smoke_at_the_edge_or_around_the_eye_keeps_the_fine_raymarch() {
        let frustum = Projection::Perspective(PerspectiveProjection {
            aspect_ratio: 1.,
            fov: std::f32::consts::FRAC_PI_2,
            ..default()
        })
        .compute_frustum(&GlobalTransform::IDENTITY);
        let cloud = |x, z| Transform::from_xyz(x, 0., z).with_scale(Vec3::splat(4.));
        assert!(reaches_view(&frustum, &cloud(0., 0.)));
        assert!(reaches_view(&frustum, &cloud(0., -10.)));
        assert!(reaches_view(&frustum, &cloud(13., -10.)));
        assert!(!reaches_view(&frustum, &cloud(16., -10.)));
        assert!(!reaches_view(&frustum, &cloud(0., 10.)));
        // A wide box can overlap every side plane behind the eye.
        let behind = Transform::from_xyz(0., 0., 4.).with_scale(vec3(16., 16., 2.));
        assert!(!reaches_view(&frustum, &behind));
    }

    #[test]
    fn auto_keeps_bright_shafts_and_grenade_smoke_at_full_quality() {
        let glow = |time| {
            let a = Atmosphere::new(
                None,
                Environment {
                    time,
                    weather: Weather::Default,
                },
            );
            let h = haze(&a).unwrap();
            a.sun_illuminance * h.light * h.density
        };
        let day = glow(TimeOfDay::Default);
        assert_eq!(
            steps(Shafts::Auto, Detail::High, day, false),
            Some(if Detail::High.apple_high() { 4 } else { 12 })
        );
        assert_eq!(steps(Shafts::Auto, Detail::High, day, true), Some(32));
        for time in [TimeOfDay::Dawn, TimeOfDay::Sunset] {
            assert_eq!(
                steps(Shafts::Auto, Detail::High, glow(time), false),
                Some(32)
            );
        }
        assert_eq!(steps(Shafts::Auto, Detail::Native, day, false), Some(32));
        assert_eq!(steps(Shafts::Auto, Detail::Performance, day, false), None);
        assert_eq!(steps(Shafts::High, Detail::High, day, false), Some(32));
        assert_eq!(
            steps(Shafts::Low, Detail::Performance, day, false),
            Some(16)
        );
        assert_eq!(steps(Shafts::Off, Detail::High, day, false), None);
    }
}
