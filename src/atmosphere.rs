//! Draws the admin's time of day and weather (#491): sun, ambient light,
//! fog and sky from [`weather::Atmosphere`], rain or snow around the camera and
//! lightning in a storm. A change applies at once, as the issue asks.
//! Ambient sound beds for the weather live in `ambience`.
use super::{directional, scene, volume};
use crate::net;
use crate::sim::{Level, Player, Range};
use crate::weather::{Atmosphere, Environment};
use bevy::audio::Volume;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

/// The atmosphere in force and the storm's lightning state.
#[derive(Resource)]
pub struct Sky {
    key: Option<(Level, Option<[u8; 32]>, Environment)>,
    pub now: Atmosphere,
    /// The fog's glow toward the sun, for [`Sky::now`].
    pub glow: Option<Glow>,
    /// Brightness of a lightning flash now, 0 to 1.
    pub flash: f32,
    flash_age: f32,
    next_flash: f32,
    thunder_in: Option<f32>,
    seed: u32,
    thunder: Handle<AudioSource>,
}

impl Default for Sky {
    fn default() -> Self {
        Self {
            key: None,
            now: Atmosphere::of_map(None),
            glow: None,
            flash: 0.,
            flash_age: 1.,
            next_flash: 6.,
            thunder_in: None,
            seed: 4910,
            thunder: Handle::default(),
        }
    }
}

impl Sky {
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }
}

/// Marks the sky dome, whose colour the atmosphere tints, with its blue
/// sky texture. An overcast sky hides the texture for a flat grey.
#[derive(Component)]
pub struct SkyDome(pub Handle<Image>);

/// The sky painted with its sun where the F5 clock puts it. A background
/// thread paints it, and the last sky stays up until the new one is ready.
#[derive(Resource, Default)]
struct ClockSky {
    sun: Option<[f32; 3]>,
    task: Option<Task<Vec<u8>>>,
    image: Option<Handle<Image>>,
}

fn paint_clock_sky(
    sky: Res<Sky>,
    mut painted: ResMut<ClockSky>,
    mut images: ResMut<Assets<Image>>,
) {
    if painted.sun != sky.now.sky_sun {
        painted.sun = sky.now.sky_sun;
        painted.task = painted.sun.map(|sun| {
            let sun = Vec3::from_array(sun).normalize_or(Vec3::Y);
            AsyncComputeTaskPool::get().spawn(async move { super::sky::paint(sun) })
        });
        if painted.sun.is_none() {
            painted.image = None;
        }
    }
    // Look before writing: a write makes `tint_sky` run.
    if painted.task.as_ref().is_some_and(Task::is_finished)
        && let Some(mut task) = painted.task.take()
        && let Some(pixels) = block_on(poll_once(&mut task))
    {
        painted.image = Some(images.add(super::sky::sky_image(pixels)));
    }
}

/// The night sky's stars (#734): soft dots on a dome inside the sky, shown
/// as the sky darkens and hidden by cloud.
#[derive(Component)]
pub struct Stars;

/// The moon: a pale disc where the night light comes from.
#[derive(Component)]
pub struct Moon;

const STAR_RADIUS: f32 = 650.;
const STAR_COUNT: usize = 1800;
const MOON_DISTANCE: f32 = 600.;

/// How strongly stars and the moon show, 0 by day to 1 on a clear night.
pub fn star_visibility(a: &Atmosphere) -> f32 {
    if a.overcast {
        return 0.;
    }
    let [r, g, b] = a.sky_tint;
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    ((0.3 - luminance) / 0.18).clamp(0., 1.)
}

/// Seeded quads facing the centre, above the horizon, with a little colour
/// and brightness variation. Each quad shows [`star_image`]'s round dot.
pub fn star_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let mut seed = 734u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / (1 << 24) as f32
    };
    let (mut positions, mut colors, mut uvs, mut indices) = (vec![], vec![], vec![], vec![]);
    while positions.len() < STAR_COUNT * 4 {
        // Uniform on the sphere, keeping stars 3° clear of the horizon.
        let y = random();
        let angle = random() * std::f32::consts::TAU;
        if y < 0.05 {
            continue;
        }
        let ring = (1. - y * y).sqrt();
        let dir = vec3(ring * angle.cos(), y, ring * angle.sin());
        // Most stars are faint; a few are bright and a little larger.
        let magnitude = random().powf(3.);
        let size = 2.2 + 3.8 * magnitude;
        let bright = 0.25 + 0.95 * magnitude;
        let warmth = random() - 0.5;
        let color = [
            bright * (1. + 0.12 * warmth),
            bright,
            bright * (1. - 0.12 * warmth),
            1.,
        ];
        let right = dir.cross(Vec3::Y).normalize() * size * 0.5;
        let up = right.cross(dir).normalize() * size * 0.5;
        let centre = dir * STAR_RADIUS;
        let base = positions.len() as u32;
        for (corner, uv) in [
            (-right - up, [0., 1.]),
            (right - up, [1., 1.]),
            (right + up, [1., 0.]),
            (-right + up, [0., 0.]),
        ] {
            positions.push((centre + corner).to_array());
            colors.push(color);
            uvs.push(uv);
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// A soft round dot that fades to black, so additive quads read as points
/// even through a scope.
pub fn star_image(images: &mut Assets<Image>) -> Handle<Image> {
    radial_image::<16>(images, |d| (1. - d).max(0.).powf(2.2))
}

/// Keep the nine-metre disc inside a much wider, fading aureole. Both
/// share the additive night material so daylight extinguishes the glow.
pub fn moon_image(images: &mut Assets<Image>) -> Handle<Image> {
    radial_image::<256>(images, |d| {
        let rim = (d - 0.125).max(0.);
        (1. - rim * 115.).max(0.) + 0.49 * (-rim * 5.).exp() * (1. - d).max(0.)
    })
}

#[derive(Component)]
pub struct LowSun;

pub fn sunlight_image(images: &mut Assets<Image>) -> Handle<Image> {
    radial_image::<512>(images, |d| {
        let r = (d - 0.012).max(0.);
        (0.39 * (-90. * r).exp() + 0.39 * (-8. * r).exp() + 0.59 * (-1.2 * r).exp())
            * (1. - d).max(0.)
    })
}

// Keep the aureole at optical infinity as the player crosses the map.
// Ordinary depth testing lets walls and leaves break the silhouette.
fn low_sun(
    sky: Res<Sky>,
    camera: Query<&Transform, (With<Camera3d>, Without<LowSun>)>,
    mut suns: Query<
        (
            &MeshMaterial3d<StandardMaterial>,
            &mut Transform,
            &mut Visibility,
        ),
        With<LowSun>,
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(eye) = camera.single() else { return };
    let a = sky.now;
    let light = Vec3::from_array(a.sun_direction).normalize_or(Vec3::Y);
    let strength = ((0.32 - light.y) * 5.).clamp(0., 1.)
        * ((a.sun_illuminance - 20000.) / 24000.).clamp(0., 4.);
    for (handle, mut pose, mut visible) in &mut suns {
        if a.overcast || light.y <= 0. || strength <= 0. {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        }
        visible.set_if_neq(Visibility::Inherited);
        let at = eye.translation + light * 410.;
        pose.set_if_neq(Transform::from_translation(at).looking_to(light, Vec3::Y));
        let [r, g, b] = a.sun_color;
        let tint = Color::linear_rgb(r * strength, g * g * strength, b * b * strength);
        if materials
            .get(&handle.0)
            .is_some_and(|m| m.base_color != tint)
            && let Some(mut mat) = materials.get_mut(&handle.0)
        {
            mat.base_color = tint;
        }
    }
}

fn radial_image<const SIZE: u32>(
    images: &mut Assets<Image>,
    brightness: impl Fn(f32) -> f32,
) -> Handle<Image> {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = vec2(x as f32 + 0.5, y as f32 + 0.5).distance(Vec2::splat(SIZE as f32 / 2.))
                / (SIZE as f32 / 2.);
            let v = (brightness(d) * 255.) as u8;
            pixels.extend([v, v, v, 255]);
        }
    }
    images.add(Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    ))
}

/// One falling drop: where it lands, and how fast it falls.
#[derive(Component)]
struct Drop {
    floor: f32,
    speed: f32,
    snow: bool,
}

/// Shared meshes and materials for rain and snow.
#[derive(Resource)]
struct PrecipitationArt {
    flake: Handle<Mesh>,
    ice: Handle<StandardMaterial>,
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

/// Drops at full rain; a drizzle shows a quarter of them.
const MAX_DROPS: usize = 2400;
const SNOW_SLANT: f32 = 0.32;
/// Rain falls inside this distance of the camera, and from this high above it.
const RAIN_RADIUS: f32 = 16.;
const RAIN_HEIGHT: f32 = 12.;
/// Lux a lightning flash adds at its peak.
const FLASH_LUX: f32 = 55000.;

pub(super) fn install(app: &mut App) {
    app.init_resource::<PaintedArt>();
    app.init_resource::<ClockSky>();
    app.add_systems(Startup, setup).add_systems(
        Update,
        (
            apply.after(scene::scenery),
            paint_clock_sky.after(apply),
            tint_sky.after(paint_clock_sky),
            low_sun.after(apply),
            tint_painted_art.after(apply),
            lightning,
            precipitation.after(apply),
        ),
    );
    app.add_systems(PostUpdate, glow_fog);
}

fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Sky {
        seed: getrandom::u32().unwrap_or(4910),
        thunder: assets.load("thunder.ogg"),
        ..default()
    });
    commands.insert_resource(PrecipitationArt {
        flake: meshes.add(Sphere::new(0.019).mesh().ico(0).unwrap()),
        ice: materials.add(StandardMaterial {
            base_color: Color::srgba(0.94, 0.97, 1., 0.78),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
        mesh: meshes.add(Cuboid::new(0.012, 0.55, 0.012)),
        material: materials.add(StandardMaterial {
            base_color: Color::srgba(0.78, 0.82, 0.86, 0.32),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
    });
}

fn srgb(c: [f32; 3]) -> Color {
    Color::srgb(c[0], c[1], c[2])
}

/// How the fog brightens toward the sun: the colour it gains looking
/// straight at the sun, in the fog colour's own linear units, and how
/// tightly that glow gathers round the sun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub color: Vec3,
    pub exponent: f32,
}

/// The sun glow that matches the sky dome's halo along the horizon, so fog
/// at full strength meets the sky without a seam in any direction. An
/// overcast dome shows no sun, and neither does its fog.
pub fn fog_glow(a: &Atmosphere) -> Option<Glow> {
    if a.overcast {
        return None;
    }
    let sun = Vec3::from_array(a.sun_direction).normalize_or(Vec3::Y);
    let level = vec3(sun.x, 0., sun.z);
    let reach = level.length();
    if reach < 1e-3 {
        return None;
    }
    let level = level / reach;
    let linear = |c: Vec3| Color::srgb(c.x, c.y, c.z).to_linear().to_vec3();
    let tint = linear(Vec3::from_array(a.sky_tint));
    let haze = linear(super::sky::sample_sky_rgb(-level, sun));
    // The halo on the horizon, from under the sun round to behind the
    // player, against the sun term `max(dot(view, sun), 0)^exponent`.
    const STEPS: usize = 90;
    let halo: Vec<(f32, Vec3)> = (0..=STEPS)
        .map(|i| {
            let turn = std::f32::consts::PI * i as f32 / STEPS as f32;
            let view = Quat::from_rotation_y(turn) * level;
            let sky = linear(super::sky::sample_sky_rgb(view, sun));
            (
                (reach * turn.cos()).max(0.),
                (sky - haze).max(Vec3::ZERO) * tint,
            )
        })
        .collect();
    // The least-squares colour for each exponent; keep the closest fit.
    (2..=128)
        .map(|half| {
            let exponent = half as f32 * 0.5;
            let (mut dot, mut norm) = (Vec3::ZERO, 0.);
            for &(cos, sky) in &halo {
                let w = cos.powf(exponent);
                dot += sky * w;
                norm += w * w;
            }
            let color = dot / norm.max(1e-12);
            let error: f32 = halo
                .iter()
                .map(|&(cos, sky)| (color * cos.powf(exponent) - sky).length_squared())
                .sum();
            (Glow { color, exponent }, error)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(glow, _)| glow)
        .filter(|glow| glow.color.max_element() > 1e-4)
}

/// The renderer multiplies the fog's sun term by the sun's light and the
/// camera's exposure. Divide both out so the glow keeps the fog's units:
/// eyes adapting indoors or night vision must not make it a bright wall.
fn glow_light(glow: Option<Glow>, sun: &DirectionalLight, exposure: f32) -> Color {
    let light = sun.color.to_linear().to_vec3() * sun.illuminance * exposure;
    match glow {
        Some(glow) if light.min_element() > 1e-6 => {
            let c = glow.color / light;
            Color::linear_rgb(c.x, c.y, c.z)
        }
        _ => Color::NONE,
    }
}

/// Keeps the fog's sun glow matched to the sky as the light and exposure
/// change. Runs after night vision and eye adaptation set the exposure.
fn glow_fog(
    sky: Res<Sky>,
    sun: Query<&DirectionalLight>,
    mut camera: Query<(&mut DistanceFog, &bevy::camera::Exposure), With<Camera3d>>,
) {
    let Ok(sun) = sun.single() else { return };
    for (mut fog, exposure) in &mut camera {
        let light = glow_light(sky.glow, sun, exposure.exposure());
        let exponent = sky
            .glow
            .map_or(fog.directional_light_exponent, |g| g.exponent);
        if fog.directional_light_color != light || fog.directional_light_exponent != exponent {
            fog.directional_light_color = light;
            fog.directional_light_exponent = exponent;
        }
    }
}

/// Applies the atmosphere when the map or the admin's presets change.
fn apply(
    watch: Res<super::watch::Watch>,
    link: Option<Res<net::Client>>,
    map: Res<Range>,
    mut sky: ResMut<Sky>,
    mut fog: Query<&mut DistanceFog, With<Camera3d>>,
    mut sun: Query<(&mut DirectionalLight, &mut Transform)>,
) {
    let env = watch
        .environment()
        .unwrap_or_else(|| link.map_or_else(offline_environment, |l| l.environment()));
    let key = (map.3, map.4, env);
    if sky.key == Some(key) {
        // Only a flash changes between presets.
        if sky.now.lightning || sky.flash > 0. {
            for (mut light, _) in &mut sun {
                light.illuminance = sky.now.sun_illuminance + FLASH_LUX * sky.flash;
            }
        }
        return;
    }
    sky.key = Some(key);
    sky.now = Atmosphere::new(map.5.environment.as_ref(), env);
    sky.glow = fog_glow(&sky.now);
    let a = sky.now;
    for mut f in &mut fog {
        f.color = srgb(a.fog_color);
        // The same density for light lost and light scattered in, so the
        // haze is exactly how far each channel moves to the fog colour.
        f.falloff = match a.fog_curve() {
            Some(curve) => FogFalloff::AtmosphericFrom {
                start: curve.start,
                growth: curve.growth,
                extinction: Vec3::from_array(curve.density),
                inscattering: Vec3::from_array(curve.density),
            },
            None => FogFalloff::Linear {
                start: a.fog_start,
                end: a.fog_end,
            },
        };
    }
    for (mut light, mut pose) in &mut sun {
        light.illuminance = a.sun_illuminance;
        light.color = srgb(a.sun_color);
        *pose = Transform::from_translation(Vec3::from_array(a.sun_direction))
            .looking_at(Vec3::ZERO, Vec3::Y);
    }
}

/// Without a server, `FC_SHOT_WEATHER="night,storm"` sets the presets, so a
/// dev screenshot can show them.
fn offline_environment() -> Environment {
    static ENV: std::sync::OnceLock<Environment> = std::sync::OnceLock::new();
    *ENV.get_or_init(|| {
        let spec = std::env::var("FC_SHOT_WEATHER").unwrap_or_default();
        let mut env = Environment::default();
        for word in spec.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            if let Some(time) = crate::weather::TimeOfDay::parse(word) {
                env.time = time;
            } else if let Some(weather) = crate::weather::Weather::parse(word) {
                env.weather = weather;
            }
        }
        env
    })
}

/// Tints the sky dome, also a new map's dome.
#[allow(clippy::type_complexity)]
fn tint_sky(
    sky: Res<Sky>,
    painted: Res<ClockSky>,
    domes: Query<(&MeshMaterial3d<StandardMaterial>, &SkyDome)>,
    added: Query<(), Added<SkyDome>>,
    stars: Query<&MeshMaterial3d<StandardMaterial>, (With<Stars>, Without<SkyDome>)>,
    mut moons: Query<
        (&MeshMaterial3d<StandardMaterial>, &mut Transform),
        (With<Moon>, Without<Stars>, Without<SkyDome>),
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !sky.is_changed() && !painted.is_changed() && added.is_empty() {
        return;
    }
    // Stars and the moon come out as the sky darkens.
    let shown = star_visibility(&sky.now);
    let glow = Color::linear_rgb(shown, shown, shown);
    let mut set = |handle: &Handle<StandardMaterial>, color: Color| {
        if materials.get(handle).is_some_and(|m| m.base_color != color)
            && let Some(mut material) = materials.get_mut(handle)
        {
            material.base_color = color;
        }
    };
    for handle in &stars {
        set(&handle.0, glow);
    }
    let light = Vec3::from_array(sky.now.sun_direction).normalize_or(Vec3::Y);
    for (handle, mut transform) in &mut moons {
        set(
            &handle.0,
            Color::linear_rgb(0.85 * shown, 0.9 * shown, shown),
        );
        // The moon quad faces +Z: point -Z outwards so the disc faces the map.
        let up = if light.y.abs() > 0.99 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let at = light * MOON_DISTANCE;
        *transform = Transform::from_translation(at).looking_at(at * 2., up);
    }
    let tint = dome_tint(&sky);
    for (handle, dome) in &domes {
        let texture =
            (!sky.now.overcast).then(|| painted.image.as_ref().unwrap_or(&dome.0).clone());
        // Look before writing: a write marks the material for upload.
        if materials
            .get(&handle.0)
            .is_some_and(|m| m.base_color != tint || m.base_color_texture != texture)
            && let Some(mut material) = materials.get_mut(&handle.0)
        {
            material.base_color = tint;
            material.base_color_texture = texture;
        }
    }
}

/// The sky dome's colour now: the time of day's sky tint, brightened by a
/// lightning flash.
fn dome_tint(sky: &Sky) -> Color {
    let c = sky.now.sky_tint;
    let flash = sky.flash * 0.8;
    Color::srgb(
        (c[0] + flash).min(1.),
        (c[1] + flash).min(1.),
        (c[2] + flash).min(1.),
    )
}

/// Map art that ignores the scene's light: unlit materials, and art that
/// glows at full strength with its own colour texture, in the map's GLB
/// scenes. A painted mountain backdrop is the case in point (#850). Like
/// the sky dome it is painted in daylight, so it takes the dome's tint:
/// dark at night, warm at dawn. Keyed by material, with its own colours.
#[derive(Resource, Default)]
pub(super) struct PaintedArt(std::collections::HashMap<AssetId<StandardMaterial>, Own>);

/// A painted material's own colour and glow, before any tint.
#[derive(Clone, Copy)]
pub(super) struct Own {
    base: Color,
    glow: LinearRgba,
    unlit: bool,
}

impl Own {
    fn of(material: &StandardMaterial) -> Option<Self> {
        // A dimly glowing sign or display (Embassy's folio prints glow at
        // 0.24) still lights up the night, so only full-strength glow counts.
        let glow = material.emissive;
        let self_lit = material.emissive_texture.is_some()
            && material.emissive_texture == material.base_color_texture
            && glow.red.min(glow.green).min(glow.blue) >= 0.9;
        (material.unlit || self_lit).then_some(Self {
            base: material.base_color,
            glow,
            unlit: material.unlit,
        })
    }

    /// The colour and glow under the dome's `tint`. Unlit art takes the
    /// tint in its colour; self-lit art takes it in its glow.
    fn under(self, tint: Color) -> (Color, LinearRgba) {
        let t = tint.to_linear();
        let mul = |c: LinearRgba| {
            LinearRgba::new(c.red * t.red, c.green * t.green, c.blue * t.blue, c.alpha)
        };
        if self.unlit {
            (mul(self.base.to_linear()).into(), self.glow)
        } else {
            (self.base, mul(self.glow))
        }
    }
}

/// Tints painted map art with the sky dome (#850). Only materials under a
/// GLB scene in the map's own `Scenery` count, so rifles, effects and the
/// HUD keep their colours.
#[allow(clippy::type_complexity)]
fn tint_painted_art(
    sky: Res<Sky>,
    added: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
    parents: Query<&ChildOf>,
    scenes: Query<(), With<WorldAssetRoot>>,
    maps: Query<(), With<scene::Scenery>>,
    mut art: ResMut<PaintedArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut fresh = false;
    for (entity, handle) in &added {
        let id = handle.0.id();
        if art.0.contains_key(&id) {
            continue;
        }
        let Some(own) = materials.get(id).and_then(Own::of) else {
            continue;
        };
        let (mut in_scene, mut in_map) = (false, false);
        for ancestor in parents.iter_ancestors(entity) {
            in_scene |= scenes.contains(ancestor);
            in_map |= maps.contains(ancestor);
        }
        if in_scene && in_map {
            art.0.insert(id, own);
            fresh = true;
        }
    }
    if !fresh && !sky.is_changed() {
        return;
    }
    let tint = dome_tint(&sky);
    art.0.retain(|&id, own| {
        let Some(material) = materials.get(id) else {
            return false; // The map changed and its art is gone.
        };
        let (base, glow) = own.under(tint);
        // Look before writing: a write marks the material for upload.
        if material.base_color != base || material.emissive != glow {
            let mut material = materials.get_mut(id).expect("checked above");
            material.base_color = base;
            material.emissive = glow;
        }
        true
    });
}

#[cfg(test)]
mod star_tests {
    use super::*;
    use crate::weather::{TimeOfDay, Weather};

    #[test]
    fn stars_fill_the_sky_above_the_horizon_and_come_out_only_on_clear_nights() {
        let mesh = star_mesh();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("star positions");
        };
        assert_eq!(positions.len(), STAR_COUNT * 4);
        for p in positions {
            let p = Vec3::from_array(*p);
            assert!(p.y > 0.04 * STAR_RADIUS, "below the horizon: {p}");
            assert!((p.length() - STAR_RADIUS).abs() < 4., "off the dome: {p}");
        }
        let at =
            |time, weather| star_visibility(&Atmosphere::new(None, Environment { time, weather }));
        assert_eq!(at(TimeOfDay::Default, Weather::Default), 0.);
        assert_eq!(at(TimeOfDay::Day, Weather::Default), 0.);
        assert_eq!(at(TimeOfDay::Sunset, Weather::Default), 0.);
        assert!(at(TimeOfDay::Night, Weather::Default) > 0.9);
        assert!(at(TimeOfDay::Night, Weather::Clear) > 0.9);
        // Cloud hides them.
        assert_eq!(at(TimeOfDay::Night, Weather::Clouded), 0.);
        assert_eq!(at(TimeOfDay::Night, Weather::Storm), 0.);
    }
}

/// A storm flashes every 6 to 20 seconds, twice in quick succession, and
/// its thunder follows a second or three later.
#[allow(clippy::too_many_arguments)]
fn lightning(
    mut commands: Commands,
    time: Res<Time>,
    mut sky: ResMut<Sky>,
    player: Res<Player>,
    clips: Res<Assets<AudioSource>>,
    mut voices: ResMut<Assets<directional::Voice>>,
    master: Res<volume::MasterVolume>,
) {
    let dt = time.delta_secs();
    if !sky.now.lightning {
        if sky.flash > 0. || sky.thunder_in.is_some() {
            sky.flash = 0.;
            sky.thunder_in = None;
        }
        return;
    }
    sky.next_flash -= dt;
    if sky.next_flash <= 0. {
        sky.next_flash = 6. + 14. * sky.random();
        sky.flash_age = 0.;
        sky.thunder_in = Some(0.8 + 2.4 * sky.random());
    }
    sky.flash_age += dt;
    // Two strokes: a bright one and a dimmer echo 0.12 s later.
    let stroke = |age: f32| (1. - age / 0.07).clamp(0., 1.);
    let flash = stroke(sky.flash_age).max(0.6 * stroke(sky.flash_age - 0.12));
    if flash != sky.flash {
        sky.flash = flash;
    }
    if let Some(left) = sky.thunder_in.as_mut() {
        *left -= dt;
        if *left <= 0. {
            sky.thunder_in = None;
            if let Some(clip) = clips.get(&sky.thunder) {
                // Far off, above and to one side of the listener.
                let side = if sky.random() < 0.5 { -1. } else { 1. };
                let at = player.eye() + vec3(side * 60., 40., -30. * sky.random());
                let (voice, emitter) = directional::Voice::new(clip.clone(), at, &player, 0.);
                commands.spawn((
                    AudioPlayer(voices.add(voice)),
                    PlaybackSettings::DESPAWN.with_volume(Volume::Linear(0.55 * master.audible())),
                    emitter,
                ));
            }
        }
    }
}

/// Where a drop at `at` falls from and lands, falling along `slant` from
/// `top`, the top of the rain. The path is traced from the top, so a drop
/// that would start under a roof or ceiling starts instead on the open part
/// of its path, and a slanted drop stops at the eave it would pass under
/// (#603). `pick` chooses how far along the open part, from 0 at the top.
fn drop_path(map: &Range, at: Vec3, top: f32, slant: f32, pick: f32) -> (Vec3, f32) {
    let fall = vec3(slant, -1., 0.);
    let rise = (top - at.y).max(0.);
    let start = at - fall * rise;
    let floor = map
        .ray(start, fall.normalize(), RAIN_HEIGHT * 3.)
        .map_or(top - RAIN_HEIGHT * 3., |hit| hit.point.y);
    if at.y >= floor {
        return (at, floor);
    }
    // Under cover: fall from somewhere open instead.
    let drop = (top - floor) * pick;
    (start + fall * drop, floor)
}

/// Keeps the drops around the camera. Each drop stops at the first surface
/// on its path from the top of the rain, so roofs keep it out of buildings.
#[allow(clippy::too_many_arguments)]
fn precipitation(
    mut commands: Commands,
    time: Res<Time>,
    map: Res<Range>,
    player: Res<Player>,
    art: Res<PrecipitationArt>,
    mut sky: ResMut<Sky>,
    mut drops: Query<(Entity, &mut Drop, &mut Transform)>,
) {
    let snow = sky
        .key
        .is_some_and(|(_, _, env)| env.weather == crate::weather::Weather::Snow);
    let wanted = if snow {
        MAX_DROPS
    } else {
        (sky.now.rain * MAX_DROPS as f32) as usize
    };
    let eye = player.eye();
    // Keep motion on the ray traced at spawn, including wind-blown snow.
    let slant = if snow {
        SNOW_SLANT
    } else if sky.now.lightning {
        0.22
    } else {
        0.06
    };
    let top = eye.y + RAIN_HEIGHT;
    let place = |sky: &mut Sky, high: bool| {
        let angle = sky.random() * std::f32::consts::TAU;
        let r = RAIN_RADIUS * sky.random().sqrt();
        let y = eye.y
            + if high {
                RAIN_HEIGHT
            } else {
                RAIN_HEIGHT * sky.random()
            };
        let at = vec3(eye.x + r * angle.cos(), y, eye.z + r * angle.sin());
        let pick = sky.random();
        drop_path(&map, at, top, slant, pick)
    };
    let dt = time.delta_secs();
    let mut have = 0;
    for (entity, mut drop, mut pose) in &mut drops {
        if drop.snow != snow || have >= wanted {
            commands.entity(entity).despawn();
            continue;
        }
        have += 1;
        pose.translation.y -= drop.speed * dt;
        pose.translation.x += drop.speed * slant * dt;
        let far = pose.translation.xz().distance(eye.xz()) > RAIN_RADIUS;
        if pose.translation.y < drop.floor || far {
            let (at, floor) = place(&mut sky, !far);
            pose.translation = at;
            drop.floor = floor;
        }
    }
    let tilt = Quat::from_rotation_z(-slant.atan());
    let (mesh, material) = if snow {
        (&art.flake, &art.ice)
    } else {
        (&art.mesh, &art.material)
    };
    for _ in have..wanted {
        let (at, floor) = place(&mut sky, false);
        let speed = if snow {
            1.1 + 1.3 * sky.random()
        } else {
            7.5 + 2.5 * sky.random()
        };
        commands.spawn((
            Drop { floor, speed, snow },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at).with_rotation(tilt),
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inside the Embassy, under its upper floor and roof.
    const HALL: Vec3 = vec3(0., 1.65, -33.);

    fn drops(map: &Range, eye: Vec3, slant: f32) -> Vec<(Vec3, f32)> {
        let mut out = vec![];
        for i in 0..40 {
            for j in 0..40 {
                let (dx, dz) = (i as f32 / 39. * 2. - 1., j as f32 / 39. * 2. - 1.);
                let at = eye
                    + vec3(
                        dx * RAIN_RADIUS,
                        RAIN_HEIGHT * (i * 7 + j) as f32 % 40. / 40.,
                        dz * RAIN_RADIUS,
                    );
                out.push(drop_path(
                    map,
                    at,
                    eye.y + RAIN_HEIGHT,
                    slant,
                    (j as f32 + 0.5) / 40.,
                ));
            }
        }
        out
    }

    #[test]
    fn precipitation_never_falls_inside_the_embassy() {
        let map = Level::Embassy.build();
        for slant in [0.06, 0.22, SNOW_SLANT] {
            for (start, floor) in drops(&map, HALL, slant) {
                // A drop's whole fall, from its start to where it stops.
                let fall = vec3(slant, -1., 0.);
                let end = start + fall * (start.y - floor).max(0.);
                for t in 0..=20 {
                    let p = start.lerp(end, t as f32 / 20.);
                    let indoors = p.x.abs() < 12.8 && (-39.8..-18.2).contains(&p.z) && p.y < 6.2;
                    assert!(!indoors, "a drop falls through {p} (slant {slant})");
                }
            }
        }
    }

    #[test]
    fn rain_still_falls_to_the_open_street() {
        let map = Level::Embassy.build();
        let street = vec3(0., 1.65, -5.);
        let landed = drops(&map, street, 0.06)
            .iter()
            .filter(|(start, floor)| *floor < 0.2 && start.y > *floor)
            .count();
        assert!(landed > 400, "only {landed} of 1600 drops reach the street");
    }
}

#[cfg(test)]
mod painted_art_tests {
    use super::*;
    use crate::weather::{TimeOfDay, Weather};
    use bevy::ecs::system::RunSystemOnce;

    fn at(time: TimeOfDay) -> Atmosphere {
        Atmosphere::new(
            None,
            Environment {
                time,
                weather: Weather::Default,
            },
        )
    }

    /// A painted backdrop in the map's scene darkens with the sky at night
    /// and comes back unchanged by day. Lit art, a dim display, and unlit
    /// materials outside the map (a rifle, an effect) keep their colours (#850).
    #[test]
    fn painted_map_art_darkens_with_the_sky_at_night() {
        let mut world = World::new();
        let mut materials = Assets::<StandardMaterial>::default();
        let texture = Some(Handle::<Image>::default());
        let backdrop = materials.add(StandardMaterial {
            base_color_texture: texture.clone(),
            unlit: true,
            ..default()
        });
        let glowing = materials.add(StandardMaterial {
            base_color_texture: texture.clone(),
            emissive_texture: texture.clone(),
            emissive: LinearRgba::WHITE,
            ..default()
        });
        let display = materials.add(StandardMaterial {
            base_color_texture: texture.clone(),
            emissive_texture: texture.clone(),
            emissive: LinearRgba::rgb(0.24, 0.24, 0.24),
            ..default()
        });
        let lit = materials.add(StandardMaterial::default());
        let flash = materials.add(StandardMaterial {
            unlit: true,
            ..default()
        });
        let sight = materials.add(StandardMaterial {
            unlit: true,
            ..default()
        });
        world.insert_resource(materials);
        world.init_resource::<PaintedArt>();
        world.insert_resource(Sky {
            now: at(TimeOfDay::Night),
            ..default()
        });
        let map = world.spawn(scene::Scenery(Level::Castle, None)).id();
        let glb = world.spawn((ChildOf(map), WorldAssetRoot::default())).id();
        let node = world.spawn(ChildOf(glb)).id();
        for material in [&backdrop, &glowing, &display, &lit] {
            world.spawn((ChildOf(node), MeshMaterial3d(material.clone())));
        }
        // A muzzle flash built in code under the map, and a rifle's GLB
        // outside it.
        world.spawn((ChildOf(map), MeshMaterial3d(flash.clone())));
        let rifle = world.spawn(WorldAssetRoot::default()).id();
        world.spawn((ChildOf(rifle), MeshMaterial3d(sight.clone())));

        world.run_system_once(tint_painted_art).unwrap();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let night = materials.get(&backdrop).unwrap().base_color.to_linear();
        assert!(
            night.red.max(night.green).max(night.blue) < 0.05,
            "the backdrop stays sunny at night: {night:?}"
        );
        assert!(night.blue > night.red, "moonlit blue, not grey: {night:?}");
        let glow = materials.get(&glowing).unwrap().emissive;
        assert!(glow.red.max(glow.green).max(glow.blue) < 0.05, "{glow:?}");
        assert_eq!(materials.get(&glowing).unwrap().base_color, Color::WHITE);
        assert_eq!(
            materials.get(&display).unwrap().emissive,
            LinearRgba::rgb(0.24, 0.24, 0.24)
        );
        for kept in [&lit, &flash, &sight] {
            assert_eq!(materials.get(kept).unwrap().base_color, Color::WHITE);
        }

        world.resource_mut::<Sky>().now = at(TimeOfDay::Day);
        world.run_system_once(tint_painted_art).unwrap();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let day = materials.get(&backdrop).unwrap().base_color.to_linear();
        for c in [day.red, day.green, day.blue] {
            assert!(
                (c - 1.).abs() < 1e-4,
                "daylight changes the backdrop: {day:?}"
            );
        }
        assert_eq!(materials.get(&glowing).unwrap().emissive, LinearRgba::WHITE);
    }
}

#[cfg(test)]
mod glow_tests {
    use super::*;
    use crate::weather::{Environment, TimeOfDay, Weather};

    fn at(time: TimeOfDay, weather: Weather) -> Atmosphere {
        Atmosphere::new(None, Environment { time, weather })
    }

    fn linear(c: Vec3) -> Vec3 {
        Color::srgb(c.x, c.y, c.z).to_linear().to_vec3()
    }

    fn encode(c: Vec3) -> Vec3 {
        let c = Color::linear_rgb(c.x, c.y, c.z).to_srgba();
        vec3(c.red, c.green, c.blue)
    }

    /// The worst gap, in sRGB, between fog at full strength and the dome
    /// just above the horizon, going once round the player.
    fn horizon_seam(a: &Atmosphere) -> f32 {
        let sun = Vec3::from_array(a.sun_direction).normalize_or(Vec3::Y);
        let tint = linear(Vec3::from_array(a.sky_tint));
        let level = vec3(sun.x, 0., sun.z).normalize();
        let haze = linear(super::super::sky::sample_sky_rgb(-level, sun)) * tint;
        let glow = fog_glow(a);
        (0..360)
            .map(|deg| {
                let view = Quat::from_rotation_y((deg as f32).to_radians()) * level;
                let sky = linear(super::super::sky::sample_sky_rgb(view, sun)) * tint;
                let fog = haze
                    + glow.map_or(Vec3::ZERO, |g| {
                        g.color * view.dot(sun).max(0.).powf(g.exponent)
                    });
                (encode(sky) - encode(fog)).abs().max_element()
            })
            .fold(0., f32::max)
    }

    #[test]
    fn far_fog_meets_the_sky_without_a_seam_round_the_horizon() {
        let mut times = TimeOfDay::ALL.to_vec();
        times.extend((0..48).map(|half_hour| TimeOfDay::At(half_hour * 30)));
        for time in times {
            for weather in [Weather::Default, Weather::Clear] {
                let a = at(time, weather);
                let seam = horizon_seam(&a);
                // One power of the sun angle cannot draw the dome's tight
                // ring round a low sun exactly; the sun's aureole covers that.
                assert!(seam < 7. / 255., "{time:?} {weather:?}: {seam}");
            }
        }
        // Plain grey fog left a bright gap under a low sun.
        let bare = Atmosphere {
            overcast: true,
            ..at(TimeOfDay::Sunset, Weather::Clear)
        };
        assert!(horizon_seam(&bare) > 40. / 255.);
    }

    #[test]
    fn the_haze_glows_warm_toward_a_low_sun_and_not_under_cloud() {
        for weather in Weather::ALL {
            let glow = fog_glow(&at(TimeOfDay::Sunset, weather));
            let open = matches!(weather, Weather::Default | Weather::Clear);
            assert_eq!(glow.is_some(), open, "{weather:?}");
        }
        let low = fog_glow(&at(TimeOfDay::Sunset, Weather::Clear)).unwrap();
        let high = fog_glow(&at(TimeOfDay::Day, Weather::Clear)).unwrap();
        assert!(low.color.x > low.color.z, "sunset glow is warm: {low:?}");
        // At noon the sun stands high, so the horizon below it hardly glows.
        let horizon = |a: Atmosphere, g: Glow| {
            let sun = Vec3::from_array(a.sun_direction).normalize();
            g.color.x * vec3(sun.x, 0., sun.z).length().powf(g.exponent)
        };
        assert!(
            horizon(at(TimeOfDay::Sunset, Weather::Clear), low)
                > 4. * horizon(at(TimeOfDay::Day, Weather::Clear), high)
        );
        // Moonlit haze stays dim, so night vision has no bright wall to amplify.
        let night = fog_glow(&at(TimeOfDay::Night, Weather::Clear)).unwrap();
        assert!(night.color.max_element() < 0.01, "{night:?}");
    }

    #[test]
    fn eye_adaptation_and_night_vision_leave_the_glow_unchanged() {
        let glow = fog_glow(&at(TimeOfDay::Dawn, Weather::Clear));
        let sun = DirectionalLight {
            illuminance: 21000.,
            color: Color::srgb(1., 0.7, 0.49),
            ..default()
        };
        let shown = |ev100: f32| {
            let exposure = bevy::camera::Exposure { ev100 }.exposure();
            let light = sun.color.to_linear().to_vec3() * sun.illuminance * exposure;
            let c = glow_light(glow, &sun, exposure).to_linear();
            vec3(c.red, c.green, c.blue) * light
        };
        let normal = shown(super::super::night_vision::NORMAL_EV100);
        assert!((normal - glow.unwrap().color).abs().max_element() < 1e-5);
        assert!((shown(11.4) - normal).abs().max_element() < 1e-5);
        // In the dark before dawn there is no sun to glow.
        let dark = DirectionalLight {
            illuminance: 0.,
            ..sun
        };
        assert_eq!(glow_light(glow, &dark, 1e-4), Color::NONE);
        assert_eq!(glow_light(None, &sun, 1e-4), Color::NONE);
    }
}
