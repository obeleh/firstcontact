//! Classic and Enhanced share the indirect light grid. Only Enhanced
//! switches the camera to HDR, bloom and GPU-generated sky reflections.
//!
//! The bake traces the map's own collision geometry on background threads. A
//! grid of ambient cubes stores the sky, sunlight and lamplight that reach each
//! point directly or off other surfaces. Until it is ready, and outside its
//! bounds, the sky lights the scene. Values are relative to the ambient level,
//! so lightning, night vision and eye adaptation still scale the result.
//!
//! Rooms with a reflection probe ([`RoomReflections`]) get their reflections
//! from the same bake: once the grid is ready, rays from the probe's centre
//! find the walls, lamps, sunlit doorways and sky that the room sees, and the
//! grid adds the bounce light on each wall. Each new sun or weather bakes
//! again, and the reflections follow. `FC_ROOM_REFLECTIONS=0` keeps the
//! probe's lamp-only reflections for comparison.
#[path = "baked_light.rs"]
mod package;
use super::*;
use crate::sim::{Range, solid_index::SolidIndex};
use bevy::camera::Hdr;
use bevy::core_pipeline::direct_output::DirectOutput;
use bevy::light::{
    EnvironmentMapLight, GeneratedEnvironmentMapLight, IrradianceVolume, LightProbe,
};
use bevy::post_process::bloom::Bloom;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
pub use package::bake_map;
pub(super) use package::{Layout, Receiver};
use std::sync::Arc;

/// Finest spacing of the light grid in metres.
const CELL: Vec3 = vec3(1.25, 1.1, 1.25);
/// Large maps use a coarser grid to stay within this many cells.
const MAX_CELLS: usize = 90_000;
const RAYS: usize = 64;
const REACH: f32 = 60.;
/// Light passes after the first bounce.
const BOUNCES: usize = 2;
/// The share of the ambient level that Bevy's flat ambient light passes on as
/// diffuse light: `F_AB` at full roughness. Light probes pass on everything.
const AMBIENT_SHARE: f32 = 0.45;
/// Light that remains everywhere, as a share of open ground's. It keeps
/// enemies readable in closed rooms.
const FLOOR: f32 = 0.30;
/// Saturation kept from the painted sky. More tints shade blue (#885).
const SKY_SATURATION: f32 = 0.3;
const DAY_BLOOM: f32 = 0.012;
const NIGHT_BLOOM: f32 = 0.02;
const LUMA: Vec3 = vec3(0.2126, 0.7152, 0.0722);
const AXES: [Vec3; 6] = [
    Vec3::X,
    Vec3::NEG_X,
    Vec3::Y,
    Vec3::NEG_Y,
    Vec3::Z,
    Vec3::NEG_Z,
];

/// Set once at start from the player's settings.
#[derive(Resource, Clone, Copy)]
pub(super) struct Enhanced(pub bool);

/// Classic lighting takes its outdoor fill light from the sky cube. Set once
/// at start; `FC_SKY_LIGHT=0` keeps the flat ambient light for comparison.
#[derive(Resource, Clone, Copy)]
pub(super) struct SkyLight(pub bool);

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<LocalLight>()
        .init_resource::<Lit>()
        .init_resource::<Relighting>()
        .init_resource::<package::Atlas>()
        .add_systems(Update, package::apply.after(relight));
    let bounce = std::env::var("FC_BOUNCE").as_deref() != Ok("0");
    app.add_systems(
        Update,
        (prepare_camera, follow_ambient)
            .chain()
            .run_if(|on: Res<Enhanced>| on.0),
    )
    .add_systems(
        Update,
        (relight, reflect_rooms)
            .chain()
            .before(follow_sky)
            .before(follow_ambient)
            .run_if(move |on: Res<Enhanced>, sky: Res<SkyLight>| on.0 || (bounce && sky.0)),
    )
    .add_systems(
        Update,
        (sky_light, follow_sky)
            .chain()
            .run_if(|on: Res<Enhanced>, sky: Res<SkyLight>| !on.0 && sky.0),
    );
}

#[derive(Default)]
struct SkyMapping {
    /// The camera and sky that the maps in use or in progress are for.
    key: Option<(Entity, Sun)>,
    task: Option<Task<(Image, Image)>>,
}

/// Classic lighting: the sky lights each surface from the directions it
/// faces, in place of one flat ambient level. The maps are filtered on a
/// background thread whenever the sun, the map's ambient level or the weather
/// tint changes, so the GPU only samples them. Until they are ready the flat
/// light stays. The Performance preset keeps the flat light.
fn sky_light(
    mut commands: Commands,
    sky: Res<atmosphere::Sky>,
    ambient: Res<GlobalAmbientLight>,
    detail: Res<scene::Detail>,
    camera: Single<Entity, With<Camera3d>>,
    mut images: ResMut<Assets<Image>>,
    mut mapping: Local<SkyMapping>,
) {
    if *detail == scene::Detail::Performance {
        // Dropping an unfinished task cancels it.
        mapping.task = None;
        if let Some((lit_camera, _)) = mapping.key.take() {
            commands
                .entity(lit_camera)
                .try_remove::<(EnvironmentMapLight, AmbientLight)>();
        }
        return;
    }
    let sun = sun_now(&sky.now);
    if mapping.key != Some((*camera, sun)) {
        mapping.key = Some((*camera, sun));
        mapping.task =
            Some(AsyncComputeTaskPool::get().spawn(async move { sky_maps(&sun).images() }));
    }
    if let Some(task) = &mut mapping.task
        && let Some((diffuse, specular)) = block_on(poll_once(task))
    {
        mapping.task = None;
        let diffuse = images.add(diffuse);
        let specular = images.add(specular);
        commands.entity(*camera).insert((
            EnvironmentMapLight {
                diffuse_map: diffuse,
                specular_map: specular,
                intensity: ambient.brightness,
                ..default()
            },
            AmbientLight {
                affects_lightmapped_meshes: false,
                brightness: 0.,
                ..default()
            },
        ));
    }
}

/// The share of the ambient level that comes from the sky cube. Without a
/// baked grid a room would see the open sky, so indoors the flat ambient
/// light takes over as the player's eyes adapt. Night vision keeps the flat
/// light it is tuned for.
fn sky_share(nvg: &night_vision::NightVision) -> f32 {
    if nvg.enabled {
        0.
    } else {
        1. - nvg.indoor_factor()
    }
}

// On Balanced, use one trilinear lookup at the eye for the existing ambient
// term. Lightmapped surfaces still use their own texels. High and Enhanced
// sample the full directional volume per fragment.
#[derive(Resource, Default)]
struct LocalLight(Option<Baked>);

impl Baked {
    fn probe(&self, point: Vec3) -> Cube {
        let q = ((point - self.grid.min) / self.grid.cell - 0.5)
            .clamp(Vec3::ZERO, self.grid.count.as_vec3() - 1.);
        let mut cube = Cube::default();
        for k in 0..8 {
            let d = uvec3(k & 1, k >> 1 & 1, k >> 2);
            let w = Vec3::ONE - (q.fract() - d.as_vec3()).abs();
            let i = self.grid.index((q.as_uvec3() + d).min(self.grid.count - 1));
            for (out, side) in cube.iter_mut().zip(self.cubes[i]) {
                *out += side * w.element_product();
            }
        }
        cube
    }

    fn fill(&self, point: Vec3) -> Option<Vec3> {
        self.grid.containing(point)?;
        let cube = self.probe(point);
        // Keep the open-sky energy calibration while giving side light
        // from adjoining walls and lamps some influence on the colour.
        let sides = (cube[0] + cube[1] + cube[4] + cube[5]) * 0.25;
        Some(((cube[2] * 0.6 + sides * 0.4) / AMBIENT_SHARE).clamp(Vec3::ZERO, Vec3::splat(1.6)))
    }
}

fn follow_sky(
    ambient: Res<GlobalAmbientLight>,
    nvg: Res<night_vision::NightVision>,
    mut volumes: Query<&mut IrradianceVolume>,
    local: Res<LocalLight>,
    mut camera: Query<(
        &mut EnvironmentMapLight,
        &mut AmbientLight,
        Option<&GlobalTransform>,
    )>,
) {
    // Bevy suppresses diffuse sky even outside a volume. Reserve a
    // fraction of the existing fill for objects beyond the grid.
    let reserve = ambient.brightness * 0.15;
    let level = if nvg.enabled {
        0.
    } else {
        ambient.brightness - reserve
    };
    let baked = !volumes.is_empty();
    for mut volume in &mut volumes {
        if volume.intensity != level {
            volume.intensity = level;
        }
    }
    for (mut env, mut fill, pose) in &mut camera {
        let probe = if nvg.enabled {
            None
        } else {
            local.0.as_ref().and_then(|b| b.fill(pose?.translation()))
        };
        let share = sky_share(&nvg) * if probe.is_some() { 0.7 } else { 1. };
        let shown = ambient.brightness * share;
        let tint = probe.map_or(ambient.color, |c| Color::linear_rgb(c.x, c.y, c.z));
        let flat = if baked && !nvg.enabled {
            reserve
        } else {
            ambient.brightness * (1. - share)
        };
        if env.intensity != shown {
            env.intensity = shown;
        }
        if fill.brightness != flat || fill.color != tint {
            fill.brightness = flat;
            fill.color = tint;
        }
    }
}

fn prepare_camera(mut commands: Commands, camera: Query<Entity, Added<Camera3d>>) {
    for camera in &camera {
        // The direct path writes tonemapped colour straight to an 8-bit image.
        commands.entity(camera).remove::<DirectOutput>().insert((
            Hdr,
            Bloom {
                intensity: DAY_BLOOM,
                ..Bloom::NATURAL
            },
            AmbientLight {
                affects_lightmapped_meshes: false,
                brightness: 0.,
                ..default()
            },
        ));
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Sun {
    dir: Vec3,
    /// Illuminance and ambient level, both in the renderer's units.
    light: Vec3,
    ambient: f32,
    /// Colour of the ambient light, night vision aside.
    ambient_tint: Vec3,
}

type Key = (crate::sim::Level, Option<[u8; 32]>, Sun, bool);

#[derive(Default)]
struct Baking {
    key: Option<Key>,
    task: Option<Task<Baked>>,
    /// The geometry and sun of the bake in progress, for room reflections.
    scene: Option<Arc<Scene>>,
}

/// The finished bake that room reflections trace against.
#[derive(Resource, Default)]
struct Lit(Option<LitScene>);

/// Whether a bake is under way, so the loading screen can wait for it.
#[derive(Resource, Default)]
pub(super) struct Relighting(pub bool);

struct LitScene {
    /// Counts bakes, so a room knows when its reflections are out of date.
    generation: u32,
    scene: Arc<Scene>,
    grid: Grid,
    cubes: Arc<Vec<Cube>>,
}

#[allow(clippy::too_many_arguments)]
fn relight(
    mut commands: Commands,
    map: Res<Range>,
    sky: Res<atmosphere::Sky>,
    ambient: Res<GlobalAmbientLight>,
    camera: Single<Entity, With<Camera3d>>,
    volumes: Query<Entity, With<IrradianceVolume>>,
    mut images: ResMut<Assets<Image>>,
    mut baking: Local<Baking>,
    mut atlas: ResMut<package::Atlas>,
    mut local: ResMut<LocalLight>,
    mut lit: ResMut<Lit>,
    enhanced: Res<Enhanced>,
    detail: Res<scene::Detail>,
    mut relighting: ResMut<Relighting>,
) {
    if !enhanced.0 && *detail == scene::Detail::Performance {
        relighting.0 = false;
        if baking.key.take().is_some() {
            baking.task = None;
            baking.scene = None;
            atlas.0 = None;
            local.0 = None;
            for volume in &volumes {
                commands.entity(volume).despawn();
            }
        }
        return;
    }
    let sun = sun_now(&sky.now);
    let per_pixel = enhanced.0 || *detail == scene::Detail::High;
    let key = (map.3, map.4, sun, per_pixel);
    if baking.key != Some(key) {
        atlas.0 = None;
        let new_map = baking
            .key
            .is_none_or(|k| k.0 != map.3 || k.1 != map.4 || k.3 != per_pixel);
        baking.key = Some(key);
        if new_map {
            local.0 = None;
            lit.0 = None;
            // A different map revision or sampling mode invalidates the probe.
            // Weather alone can keep the old volume until the new one arrives.
            for volume in &volumes {
                commands.entity(volume).despawn();
            }
        }
        if enhanced.0 {
            commands
                .entity(*camera)
                .insert(GeneratedEnvironmentMapLight {
                    environment_map: images.add(sky_cube(&sun)),
                    intensity: ambient.brightness,
                    ..default()
                });
        }
        // Dropping an unfinished task cancels it.
        baking.scene = None;
        baking.task =
            if !map.0.is_empty() || map.5.terrain.is_some() || map.5.collision_trimesh.is_some() {
                let decode = package::decoder(&map, sun);
                let scene = Arc::new(Scene::new(&map, sun));
                baking.scene = Some(scene.clone());
                Some(AsyncComputeTaskPool::get().spawn(async move {
                    if let Some(baked) = decode.and_then(|decode| decode()) {
                        info!("using packaged indirect light");
                        return baked;
                    }
                    scene.bake_shared().await
                }))
            } else {
                None
            };
    }
    relighting.0 = baking.task.is_some();
    if let Some(task) = &mut baking.task
        && let Some(mut baked) = block_on(poll_once(task))
    {
        baking.task = None;
        relighting.0 = false;
        for volume in &volumes {
            commands.entity(volume).despawn();
        }
        info!(
            "indirect light: {} cells in {:.1} s",
            baked.grid.len(),
            baked.seconds
        );
        atlas.0 = baked.atlas.take().map(|image| images.add(image));
        if let Some(scene) = baking.scene.take() {
            lit.0 = Some(LitScene {
                generation: lit.0.as_ref().map_or(0, |l| l.generation.wrapping_add(1)),
                scene,
                grid: baked.grid,
                cubes: Arc::new(baked.cubes.clone()),
            });
        }
        if !per_pixel {
            local.0 = Some(baked);
            return;
        }
        let size = baked.grid.cell * baked.grid.count.as_vec3();
        let voxels = images.add(volume_image(&baked));

        commands.spawn((
            LightProbe::new(),
            Transform::from_translation(baked.grid.min + size * 0.5).with_scale(size),
            IrradianceVolume {
                voxels,
                intensity: ambient.brightness,
                ..default()
            },
        ));
    }
}

fn sun_now(now: &crate::weather::Atmosphere) -> Sun {
    let linear = |c: [f32; 3]| Color::srgb(c[0], c[1], c[2]).to_linear().to_vec3();
    Sun {
        dir: Vec3::from_array(now.sun_direction).normalize_or(Vec3::Y),
        light: linear(now.sun_color) * now.sun_illuminance,
        ambient: now.ambient_brightness.max(1.),
        ambient_tint: ambient_tint(now.ambient_tint),
    }
}

/// The colour that night vision gives the ambient light while switched off.
fn ambient_tint(weather: [f32; 3]) -> Vec3 {
    let base = scene::color(night_vision::NORMAL_AMBIENT_COLOR).to_srgba();
    let [r, g, b] = weather;
    Color::srgb(base.red * r, base.green * g, base.blue * b)
        .to_linear()
        .to_vec3()
}

/// Lightning and eye adaptation change the ambient level. Night vision also
/// changes its colour, which a light probe cannot follow, so the goggles keep
/// the flat ambient light that they are tuned for.
fn follow_ambient(
    ambient: Res<GlobalAmbientLight>,
    nvg: Res<night_vision::NightVision>,
    mut volumes: Query<&mut IrradianceVolume>,
    mut camera: Query<(
        &mut GeneratedEnvironmentMapLight,
        // The engine makes this from the one above and copies its intensity
        // only once.
        Option<&mut EnvironmentMapLight>,
        &mut Bloom,
        &mut AmbientLight,
    )>,
) {
    let (level, flat) = if nvg.enabled {
        (0., ambient.brightness)
    } else {
        (ambient.brightness, 0.)
    };
    for mut volume in &mut volumes {
        if volume.intensity != level {
            volume.intensity = level;
        }
    }
    for (mut source, reflections, mut bloom, mut fill) in &mut camera {
        if fill.brightness != flat || fill.color != ambient.color {
            fill.brightness = flat;
            fill.color = ambient.color;
        }
        // The sky cube still supplies reflections where the grid has the
        // diffuse light. Rooms see little of the sky.
        let shown = level * (1. - 0.8 * nvg.indoor_factor());
        if source.intensity != shown {
            source.intensity = shown;
        }
        if let Some(mut env) = reflections
            && env.intensity != shown
        {
            env.intensity = shown;
        }
        // Lamps outshine the dark far more than they do a sunlit street.
        let day = (ambient.brightness / 5300.).clamp(0., 1.);
        let glow = NIGHT_BLOOM + (DAY_BLOOM - NIGHT_BLOOM) * day;
        if bloom.intensity != glow {
            bloom.intensity = glow;
        }
    }
}

/// Sky light from `dir`, before it is scaled to the ambient level.
fn sky_colour(dir: Vec3, sun: &Sun) -> Vec3 {
    let c = super::sky::sample_sky_rgb(vec3(dir.x, dir.y.max(0.), dir.z), sun.dir);
    let c = Color::srgb(c.x, c.y, c.z).to_linear().to_vec3();
    Vec3::splat(c.dot(LUMA)).lerp(c, SKY_SATURATION) * sun.ambient_tint
}

/// Directions spread evenly over the sphere.
fn directions(count: usize) -> impl Iterator<Item = Vec3> {
    (0..count).map(move |i| {
        let y = 1. - (2. * i as f32 + 1.) / count as f32;
        let r = (1. - y * y).sqrt();
        let (s, c) = (i as f32 * 2.399_963).sin_cos();
        vec3(c * r, y, s * r)
    })
}

/// Scales the sky so that open ground gets the same light as from the flat
/// ambient level.
fn sky_scale(sun: &Sun) -> f32 {
    let (mut sum, mut weight) = (0., 0.);
    for d in directions(512).filter(|d| d.y > 0.) {
        sum += sky_colour(d, sun).dot(LUMA) * d.y;
        weight += d.y;
    }
    AMBIENT_SHARE * sun.ambient_tint.dot(LUMA) * weight / sum.max(1e-6)
}

fn push_half(data: &mut Vec<u8>, rgb: Vec3) {
    for f in rgb.extend(1.).to_array() {
        data.extend(half_bits(f).to_le_bytes());
    }
}

/// Half-precision bits of a light value. Tiny and negative values become 0.
fn half_bits(f: f32) -> u16 {
    if f < 6.2e-5 {
        return 0;
    }
    let bits = f.min(65_000.).to_bits();
    ((((bits >> 23) - 112) << 10) | ((bits >> 13) & 0x3ff)) as u16
}

/// Width of a face of the sky cube.
const SKY: usize = 64;
/// Width of a face of the diffuse sky light. It varies slowly.
const SKY_DIFFUSE: usize = 16;
/// Mip levels of the reflections, from mirror to fully rough.
const SKY_MIPS: usize = 7;

/// The world direction through texel (`x`, `y`) of `face` in a cube `size`
/// texels wide, and the texel's solid angle relative to a face centre's.
fn texel(face: usize, size: usize, x: usize, y: usize) -> (Vec3, f32) {
    let s = |k: usize| (k as f32 * 2. + 1.) / size as f32 - 1.;
    let (u, v) = (s(x), s(y));
    // Cubemaps are left-handed: z is flipped against the world.
    let d = match face {
        0 => vec3(1., -v, u),
        1 => vec3(-1., -v, -u),
        2 => vec3(u, 1., -v),
        3 => vec3(u, -1., v),
        4 => vec3(u, -v, -1.),
        _ => vec3(-u, -v, 1.),
    };
    (d.normalize(), (1. + u * u + v * v).powf(-1.5))
}

/// Light from every direction of the sky cube, face by face, row by row.
fn sky_radiance(sun: &Sun) -> Vec<Vec3> {
    let scale = sky_scale(sun);
    let ground = vec3(0.24, 0.22, 0.18) * AMBIENT_SHARE * sun.ambient_tint;
    (0..6 * SKY * SKY)
        .map(|i| {
            let (d, _) = texel(i / (SKY * SKY), SKY, i % SKY, i / SKY % SKY);
            let sky = sky_colour(d, sun) * scale;
            sky.lerp(ground, (-d.y * 12.).clamp(0., 1.))
        })
        .collect()
}

fn cube_image(size: usize, mips: usize, data: Vec<u8>) -> Image {
    let mut image = Image::default();
    image.texture_descriptor.size = Extent3d {
        width: size as u32,
        height: size as u32,
        depth_or_array_layers: 6,
    };
    image.texture_descriptor.mip_level_count = mips as u32;
    image.texture_descriptor.format = TextureFormat::Rgba16Float;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image.data = Some(data);
    image
}

/// The sky above muted ground, as the source for reflections.
fn sky_cube(sun: &Sun) -> Image {
    let mut data = Vec::with_capacity(6 * SKY * SKY * 8);
    for rgb in sky_radiance(sun) {
        push_half(&mut data, rgb);
    }
    cube_image(SKY, 1, data)
}

/// Halves each face of a cube.
fn downsample(level: &[Vec3], size: usize) -> Vec<Vec3> {
    let half = size / 2;
    let mut out = Vec::with_capacity(6 * half * half);
    for face in 0..6 {
        for y in 0..half {
            for x in 0..half {
                let at = |dx: usize, dy: usize| {
                    level[face * size * size + (2 * y + dy) * size + 2 * x + dx]
                };
                out.push((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) * 0.25);
            }
        }
    }
    out
}

/// Average of `source` (a cube `from` texels wide) around each texel of a
/// cube `size` texels wide, weighting each direction `l` around the texel's
/// direction `n` by `weight(n, l)` and its solid angle.
fn convolve(
    source: &[Vec3],
    from: usize,
    size: usize,
    weight: impl Fn(Vec3, Vec3) -> f32,
) -> Vec<Vec3> {
    let texels: Vec<(Vec3, f32)> = (0..6 * from * from)
        .map(|i| texel(i / (from * from), from, i % from, i / from % from))
        .collect();
    (0..6 * size * size)
        .map(|i| {
            let (n, _) = texel(i / (size * size), size, i % size, i / size % size);
            let (mut sum, mut total) = (Vec3::ZERO, 0.);
            for (&(l, area), &rgb) in texels.iter().zip(source) {
                let w = weight(n, l) * area;
                if w > 0. {
                    sum += rgb * w;
                    total += w;
                }
            }
            sum / total.max(1e-12)
        })
        .collect()
}

/// The sky light for classic lighting, filtered as Bevy's environment maps
/// expect: a cosine-weighted average for diffuse light, and reflections whose
/// mip level `m` holds the GGX lobe of perceptual roughness `m / 6`.
struct SkyMaps {
    diffuse: Vec<Vec3>,
    /// From the mirror image, `SKY` texels wide, to 1 texel.
    specular: Vec<Vec<Vec3>>,
}

fn sky_maps(sun: &Sun) -> SkyMaps {
    let mut levels = vec![sky_radiance(sun)];
    for m in 1..SKY_MIPS {
        let next = downsample(&levels[m - 1], SKY >> (m - 1));
        levels.push(next);
    }
    let diffuse = convolve(&levels[2], SKY >> 2, SKY_DIFFUSE, |n, l| n.dot(l).max(0.));
    let mut specular = vec![levels[0].clone()];
    for m in 1..SKY_MIPS {
        let perceptual = m as f32 / (SKY_MIPS - 1) as f32;
        let a2 = perceptual.powi(4);
        // Beyond this the lobe falls below 1e-4 of its peak.
        let reach = (2. * (10. * perceptual * perceptual).atan()).min(std::f32::consts::FRAC_PI_2);
        let min_cos = reach.cos();
        // Sample a level a little finer than the lobe, but never coarser
        // than 8 texels a face.
        let from = m.clamp(2, 3);
        specular.push(convolve(&levels[from], SKY >> from, SKY >> m, |n, l| {
            let nl = n.dot(l);
            if nl <= min_cos.max(0.) {
                return 0.;
            }
            let nh = (n + l).normalize().dot(n);
            let d = nh * nh * (a2 - 1.) + 1.;
            nl * a2 / (d * d)
        }));
    }
    SkyMaps { diffuse, specular }
}

impl SkyMaps {
    /// The diffuse and specular cubemaps.
    fn images(&self) -> (Image, Image) {
        let mut diffuse = Vec::with_capacity(self.diffuse.len() * 8);
        for &rgb in &self.diffuse {
            push_half(&mut diffuse, rgb);
        }
        // Face by face, each with all of its mips.
        let mut specular = Vec::new();
        for face in 0..6 {
            for (m, level) in self.specular.iter().enumerate() {
                let n = (SKY >> m) * (SKY >> m);
                for &rgb in &level[face * n..(face + 1) * n] {
                    push_half(&mut specular, rgb);
                }
            }
        }
        (
            cube_image(SKY_DIFFUSE, 1, diffuse),
            cube_image(SKY, SKY_MIPS, specular),
        )
    }
}

/// Width of a face of a room's reflections.
const ROOM: usize = 64;
/// Rays per texel along each side of the finest level.
const ROOM_RAYS: usize = 2;
/// Mip levels of a room's reflections, from mirror (`ROOM` texels) to 1.
const ROOM_MIPS: usize = 7;

/// Marks a reflection probe whose specular map the bake should fill in. Its
/// transform's translation is where the rays start, and its scale is the box
/// that parallax correction projects the reflections onto: the room's walls,
/// floor and ceiling. The probe's own maps stay until the first trace lands,
/// and on presets that do not bake. A probe without maps starts to work when
/// its first trace lands. It adds no diffuse light: that comes from the grid,
/// or in Classic from the flat ambient light indoors.
#[derive(Component, Default)]
pub(super) struct RoomReflections {
    /// The bake that the specular map shows.
    shown: Option<u32>,
    task: Option<(u32, Task<Image>)>,
}

/// The reflection intensity of a probe that starts without maps.
const ROOM_INTENSITY: f32 = 1650.;

/// A reflection probe for a room that has no lamps to sample beforehand.
/// `lo` and `hi` are the corners of the room.
pub(super) fn room_probe(lo: Vec3, hi: Vec3) -> impl Bundle {
    (
        RoomReflections::default(),
        Transform::from_translation((lo + hi) * 0.5).with_scale(hi - lo),
    )
}

/// Traces each room's reflections once per bake, on a background thread.
fn reflect_rooms(
    mut commands: Commands,
    lit: Res<Lit>,
    mut rooms: Query<(
        Entity,
        &Transform,
        &mut RoomReflections,
        Option<&mut EnvironmentMapLight>,
    )>,
    mut images: ResMut<Assets<Image>>,
    mut off: Local<Option<bool>>,
) {
    let off =
        *off.get_or_insert_with(|| std::env::var("FC_ROOM_REFLECTIONS").as_deref() == Ok("0"));
    let Some(lit) = lit.0.as_ref().filter(|_| !off) else {
        return;
    };
    for (entity, transform, mut room, light) in &mut rooms {
        if room.task.is_none() && room.shown != Some(lit.generation) {
            let (scene, grid, cubes) = (lit.scene.clone(), lit.grid, lit.cubes.clone());
            let (centre, scale) = (transform.translation, transform.scale);
            let intensity = light.as_ref().map_or(ROOM_INTENSITY, |l| l.intensity);
            room.task = Some((
                lit.generation,
                AsyncComputeTaskPool::get().spawn(async move {
                    let start = std::time::Instant::now();
                    let image = room_specular(&scene, grid, &cubes, centre, scale, intensity);
                    info!(
                        "room reflections at {centre}: {:.0} ms",
                        start.elapsed().as_secs_f32() * 1e3
                    );
                    image
                }),
            ));
        }
        if let Some((generation, task)) = &mut room.task
            && let Some(image) = block_on(poll_once(task))
        {
            room.shown = Some(*generation);
            room.task = None;
            let specular = images.add(image);
            if let Some(mut light) = light {
                light.specular_map = specular;
            } else {
                commands.entity(entity).insert((
                    LightProbe::new(),
                    EnvironmentMapLight {
                        diffuse_map: images.add(cube_image(1, 1, vec![0; 6 * 8])),
                        specular_map: specular,
                        intensity: ROOM_INTENSITY,
                        ..default()
                    },
                ));
            }
        }
    }
}

/// What a room's reflection probe sees through each texel of its finest
/// level, relative to the ambient level. A texel's direction points at the
/// probe's box, so the ray leaves the centre towards that point on the box.
fn room_radiance(
    scene: &Scene,
    grid: Grid,
    cubes: &[Cube],
    centre: Vec3,
    scale: Vec3,
) -> Vec<Vec3> {
    let sky_scale = sky_scale(&scene.sun);
    let fine = ROOM * ROOM_RAYS;
    let traced: Vec<Vec3> = (0..6 * fine * fine)
        .map(|i| {
            let (d, _) = texel(i / (fine * fine), fine, i % fine, i / fine % fine);
            let dir = (d * scale).normalize();
            let Some(hit) = scene.map.ray(centre, dir, REACH) else {
                let sky = sky_colour(dir, &scene.sun) * sky_scale;
                return if dir.y > 0. { sky } else { sky * 0.25 };
            };
            let normal = hit.normal.normalize_or(-dir);
            let bounce = grid
                .containing(hit.point + normal * grid.cell * 0.5)
                .map_or(Vec3::ZERO, |cell| sample(&cubes[cell], normal));
            scene.reflected_albedo(hit.surface)
                * (scene.direct(hit.point + normal * 0.03, normal) + bounce)
        })
        .collect();
    let mut level = traced;
    let mut size = fine;
    while size > ROOM {
        level = downsample(&level, size);
        size /= 2;
    }
    level
}

/// A room's reflections filtered as [`sky_maps`] filters the sky, scaled so
/// that the probe's fixed `intensity` shows them at the bake's ambient level.
fn room_specular(
    scene: &Scene,
    grid: Grid,
    cubes: &[Cube],
    centre: Vec3,
    scale: Vec3,
    intensity: f32,
) -> Image {
    let mut levels = vec![room_radiance(scene, grid, cubes, centre, scale)];
    for m in 1..ROOM_MIPS {
        let next = downsample(&levels[m - 1], ROOM >> (m - 1));
        levels.push(next);
    }
    let mut specular = vec![levels[0].clone()];
    for m in 1..ROOM_MIPS {
        let perceptual = m as f32 / (ROOM_MIPS - 1) as f32;
        let a2 = perceptual.powi(4);
        let reach = (2. * (10. * perceptual * perceptual).atan()).min(std::f32::consts::FRAC_PI_2);
        let min_cos = reach.cos();
        let from = m.min(3);
        specular.push(convolve(&levels[from], ROOM >> from, ROOM >> m, |n, l| {
            let nl = n.dot(l);
            if nl <= min_cos.max(0.) {
                return 0.;
            }
            let nh = (n + l).normalize().dot(n);
            let d = nh * nh * (a2 - 1.) + 1.;
            nl * a2 / (d * d)
        }));
    }
    let gain = scene.sun.ambient / intensity.max(1e-3);
    let mut data = Vec::new();
    for face in 0..6 {
        for (m, level) in specular.iter().enumerate() {
            let n = (ROOM >> m) * (ROOM >> m);
            for &rgb in &level[face * n..(face + 1) * n] {
                push_half(&mut data, rgb * gain);
            }
        }
    }
    cube_image(ROOM, ROOM_MIPS, data)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    min: Vec3,
    cell: Vec3,
    count: UVec3,
}

impl Grid {
    /// Covers the built-up part of the map. Ground slabs and distant
    /// backdrops may reach much further.
    fn around(map: &Range) -> Self {
        let mut min = Vec3::INFINITY;
        let mut max = Vec3::NEG_INFINITY;
        for s in &map.0 {
            if s.size.x.max(s.size.z) < 60. && s.size.y > 0.4 {
                let half = s.size * 0.5;
                min = min.min(s.pose.translation - half);
                max = max.max(s.pose.translation + half);
            }
        }
        if !min.is_finite() || !max.is_finite() {
            (min, max) = (Vec3::splat(-20.), Vec3::splat(20.));
        }
        if let Some(terrain) = &map.5.terrain {
            let low = terrain
                .heights
                .iter()
                .copied()
                .fold(f32::INFINITY, f32::min);
            min.y = min.y.min(low);
        }
        let margin = vec3(3., 0., 3.);
        let min = (min - margin).max(vec3(-160., -8., -160.));
        let max = (max + margin)
            .min(vec3(160., min.y + 24., 160.))
            .max(min + 4.);
        let mut cell = CELL;
        loop {
            let count = ((max - min) / cell).ceil().as_uvec3().max(UVec3::splat(2));
            if count.element_product() as usize <= MAX_CELLS {
                return Self { min, cell, count };
            }
            cell *= vec3(1.08, 1.04, 1.08);
        }
    }

    fn len(&self) -> usize {
        self.count.element_product() as usize
    }

    fn at(&self, i: usize) -> UVec3 {
        let (i, c) = (i as u32, self.count);
        uvec3(i % c.x, i / c.x % c.y, i / (c.x * c.y))
    }

    fn index(&self, p: UVec3) -> usize {
        (p.x + self.count.x * (p.y + self.count.y * p.z)) as usize
    }

    fn centre(&self, i: usize) -> Vec3 {
        self.min + (self.at(i).as_vec3() + 0.5) * self.cell
    }

    fn containing(&self, p: Vec3) -> Option<usize> {
        let q = ((p - self.min) / self.cell).floor();
        (q.cmpge(Vec3::ZERO).all() && q.cmplt(self.count.as_vec3()).all())
            .then(|| self.index(q.as_uvec3()))
    }
}

/// Irradiance over pi for a surface facing each of [`AXES`].
type Cube = [Vec3; 6];

fn sample(cube: &Cube, n: Vec3) -> Vec3 {
    let pick = |v: f32, i: usize| v * v * cube[if v < 0. { i + 1 } else { i }];
    pick(n.x, 0) + pick(n.y, 2) + pick(n.z, 4)
}

/// Where a ray landed, for the later bounces.
#[derive(Clone, Copy)]
struct Seen {
    ray: u16,
    cell: u32,
    albedo: Vec3,
    normal: Vec3,
}

struct Scene {
    map: Range,
    sun: Sun,
    grid: Grid,
    sky: Vec<Vec3>,
}

struct Baked {
    atlas: Option<Image>,
    grid: Grid,
    cubes: Vec<Cube>,
    seconds: f32,
}

impl Scene {
    /// Copies the geometry the rays need. The game goes on changing its own.
    fn new(map: &Range, sun: Sun) -> Self {
        let details = crate::sim::maps::MapDetails {
            terrain: map.5.terrain.clone(),
            collision_trimesh: map.5.collision_trimesh.clone(),
            collision_tri_materials: map.5.collision_tri_materials.clone(),
            lights: map.5.lights.clone(),
            ..default()
        };
        Self {
            map: Range(
                map.0.clone(),
                Vec::new(),
                default(),
                map.3,
                map.4,
                details,
                SolidIndex::default(),
            ),
            sun,
            grid: Grid::around(map),
            // All probes use the same ray directions. Evaluate procedural
            // clouds once per direction rather than millions of times.
            sky: {
                let scale = sky_scale(&sun);
                directions(RAYS)
                    .map(|d| sky_colour(d, &sun) * scale)
                    .collect()
            },
        }
    }

    async fn bake(self) -> Baked {
        Arc::new(self).bake_shared().await
    }

    async fn bake_shared(self: Arc<Self>) -> Baked {
        let start = std::time::Instant::now();
        let grid = self.grid;
        let open = self.open_cells();
        let scene = self;
        let open = Arc::new(open);
        const CHUNK: usize = 1024;
        let tasks: Vec<_> = (0..grid.len())
            .step_by(CHUNK)
            .map(|from| {
                let (scene, open) = (scene.clone(), open.clone());
                AsyncComputeTaskPool::get().spawn(async move {
                    (from..(from + CHUNK).min(scene.grid.len()))
                        .map(|i| {
                            if open[i] {
                                scene.trace(scene.grid.centre(i))
                            } else {
                                default()
                            }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut first = Vec::with_capacity(grid.len());
        for task in tasks {
            first.extend(task.await);
        }
        let direct: Vec<Cube> = first.iter().map(|(cube, _)| *cube).collect();
        let mut cubes = direct.clone();
        fill_closed(&grid, &open, &mut cubes);
        for _ in 0..BOUNCES {
            let mut next: Vec<Cube> = first
                .iter()
                .zip(&direct)
                .map(|((_, seen), direct)| {
                    let mut cube = *direct;
                    for hit in seen {
                        let light = hit.albedo * sample(&cubes[hit.cell as usize], hit.normal);
                        gather(&mut cube, scene_dir(hit.ray), light);
                    }
                    cube
                })
                .collect();
            fill_closed(&grid, &open, &mut next);
            cubes = next;
        }
        let tint = scene.sun.ambient_tint;
        let open_ground = AMBIENT_SHARE * tint.dot(LUMA);
        for side in cubes.iter_mut().flatten() {
            let missing = 1. - side.dot(LUMA) / open_ground;
            *side += FLOOR * AMBIENT_SHARE * tint * missing.max(0.);
        }
        Baked {
            atlas: None,
            grid,
            cubes,
            seconds: start.elapsed().as_secs_f32(),
        }
    }

    /// Cells whose centre is in the air rather than in a wall or the ground.
    fn open_cells(&self) -> Vec<bool> {
        let grid = &self.grid;
        let mut open = vec![true; grid.len()];
        for s in &self.map.0 {
            let reach = Vec3::splat(s.size.length() * 0.5);
            let low = ((s.pose.translation - reach - grid.min) / grid.cell).floor();
            let high = ((s.pose.translation + reach - grid.min) / grid.cell).ceil();
            let low = low.max(Vec3::ZERO).as_uvec3();
            let high = high.max(Vec3::ZERO).as_uvec3().min(grid.count);
            let turn = s.pose.rotation.inverse();
            for z in low.z..high.z {
                for y in low.y..high.y {
                    for x in low.x..high.x {
                        let i = grid.index(uvec3(x, y, z));
                        let p = turn * (grid.centre(i) - s.pose.translation);
                        if p.abs().cmple(s.size * 0.5).all() {
                            open[i] = false;
                        }
                    }
                }
            }
        }
        if let Some(terrain) = &self.map.5.terrain {
            for (i, open) in open.iter_mut().enumerate() {
                let p = grid.centre(i);
                *open &= terrain.sample(p.x, p.z).is_none_or(|(y, _)| p.y > y);
            }
        }
        open
    }

    fn trace(&self, from: Vec3) -> (Cube, Vec<Seen>) {
        let mut cube = Cube::default();
        let mut seen = Vec::new();
        for ray in 0..RAYS as u16 {
            let dir = scene_dir(ray);
            let Some(hit) = self.map.ray(from, dir, REACH) else {
                let sky = self.sky[ray as usize];
                let light = if dir.y > 0. { sky } else { sky * 0.25 };
                gather(&mut cube, dir, light);
                continue;
            };
            let albedo = self.albedo(hit.surface);
            let normal = hit.normal.normalize_or(-dir);
            let point = hit.point + normal * 0.03;
            gather(&mut cube, dir, albedo * self.direct(point, normal));
            if let Some(cell) = self
                .grid
                .containing(hit.point + normal * self.grid.cell * 0.5)
            {
                seen.push(Seen {
                    ray,
                    cell: cell as u32,
                    albedo,
                    normal,
                });
            }
        }
        (cube, seen)
    }

    fn albedo(&self, surface: usize) -> Vec3 {
        match self.map.0.get(surface) {
            // Textured surfaces carry a white tint, hidden ones no colour.
            Some(s) if !s.collision_only && s.color != 0xffffff => {
                scene::surface_albedo(&self.map, s).clamp(Vec3::splat(0.03), Vec3::splat(0.6))
            }
            _ => vec3(0.30, 0.28, 0.24),
        }
    }

    /// A mirror shows a wall's colour plainly, so brick takes the average of
    /// brick.jpg under its tint instead of the map's much redder marker.
    fn reflected_albedo(&self, surface: usize) -> Vec3 {
        match self.map.0.get(surface) {
            Some(s) if !s.collision_only && s.name == "brick" => {
                let tint = scene::soft_surface_tint(s.color).to_linear().to_vec3();
                vec3(0.1518, 0.0965, 0.08) * tint
            }
            _ => self.albedo(surface),
        }
    }

    /// Sunlight and lamplight on a surface over pi, relative to the ambient.
    fn direct(&self, point: Vec3, normal: Vec3) -> Vec3 {
        let mut light = Vec3::ZERO;
        let facing = normal.dot(self.sun.dir);
        if facing > 0. && self.map.ray(point, self.sun.dir, 200.).is_none() {
            light += self.sun.light * facing;
        }
        for lamp in &self.map.5.lights {
            let to = Vec3::from_array(lamp.pos) - point;
            let r2 = to.length_squared().max(0.04);
            let r = r2.sqrt();
            let facing = normal.dot(to / r);
            if r >= lamp.range || facing <= 0. {
                continue;
            }
            // The renderer's falloff for a point light.
            let fade = (1. - (r2 / (lamp.range * lamp.range)).powi(2)).powi(2) / r2;
            let strength = lamp.intensity / (4. * std::f32::consts::PI) * fade * facing;
            // Stop short of the lamp: its own housing is often solid.
            if strength > self.sun.ambient * 0.01
                && self.map.ray(point, to / r, (r - 0.35).max(0.)).is_none()
            {
                let [r, g, b] = lamp.color;
                light += Color::srgb(r, g, b).to_linear().to_vec3() * strength;
            }
        }
        light / (std::f32::consts::PI * self.sun.ambient)
    }
}

fn scene_dir(ray: u16) -> Vec3 {
    static DIRECTIONS: std::sync::LazyLock<Vec<Vec3>> =
        std::sync::LazyLock::new(|| directions(RAYS).collect());
    DIRECTIONS[ray as usize]
}

/// Adds light from `dir`. The cosine lobe over the sphere sums to `RAYS / 4`.
fn gather(cube: &mut Cube, dir: Vec3, light: Vec3) {
    for (side, axis) in cube.iter_mut().zip(AXES) {
        *side += light * (dir.dot(axis).max(0.) * 4. / RAYS as f32);
    }
}

/// Gives cells inside walls their neighbours' light. The renderer blends
/// between cells and would otherwise darken the surfaces next to them.
fn fill_closed(grid: &Grid, open: &[bool], cubes: &mut [Cube]) {
    let mut known = open.to_vec();
    for _ in 0..2 {
        let mut filled = Vec::new();
        for i in (0..grid.len()).filter(|&i| !known[i]) {
            let at = grid.at(i).as_ivec3();
            let mut sum = Cube::default();
            let mut count = 0.;
            for step in AXES {
                let p = at + step.as_ivec3();
                if p.cmpge(IVec3::ZERO).all() && p.cmplt(grid.count.as_ivec3()).all() {
                    let j = grid.index(p.as_uvec3());
                    if known[j] {
                        for (a, b) in sum.iter_mut().zip(cubes[j]) {
                            *a += b;
                        }
                        count += 1.;
                    }
                }
            }
            if count > 0. {
                filled.push((i, sum.map(|c| c / count)));
            }
        }
        for (i, cube) in filled {
            cubes[i] = cube;
            known[i] = true;
        }
    }
}

/// Packs the cubes as `bevy_pbr::irradiance_volume` reads them: the x, y and
/// z sides stacked along depth, positive sides first along height.
fn volume_image(baked: &Baked) -> Image {
    let c = baked.grid.count;
    let mut data = Vec::with_capacity(baked.grid.len() * 48);
    for axis in 0..3 {
        for z in 0..c.z {
            for negative in 0..2 {
                for y in 0..c.y {
                    for x in 0..c.x {
                        let cube = &baked.cubes[baked.grid.index(uvec3(x, y, z))];
                        push_half(&mut data, cube[axis * 2 + negative]);
                    }
                }
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: c.x,
            height: c.y * 2,
            depth_or_array_layers: c.z * 3,
        },
        TextureDimension::D3,
        data,
        TextureFormat::Rgba16Float,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noon() -> Sun {
        Sun {
            dir: Vec3::Y,
            light: Vec3::splat(76_500.),
            ambient: 8000.,
            ambient_tint: Vec3::ONE,
        }
    }

    /// The Embassy hall's floor reflects its entrance. The doorway to the
    /// sunlit portico is the brightest thing the hall sees, where the old
    /// lamp-only probe found nothing there and left it black.
    #[test]
    fn the_embassy_hall_reflects_its_sunlit_entrance() {
        let map = crate::sim::Level::Embassy.build();
        let sun = Sun {
            dir: vec3(0.3, 0.8, 0.5).normalize(),
            ..noon()
        };
        let scene = Scene::new(&map, sun);
        // No bounce light: the doorway must stand out on direct light alone.
        let grid = Grid {
            min: Vec3::splat(1e4),
            cell: Vec3::ONE,
            count: UVec3::ONE,
        };
        let (centre, scale) = (vec3(7., 1.605, -29.), vec3(25.6, 3.3, 21.6));
        let seen = room_radiance(&scene, grid, &[Cube::default()], centre, scale);
        assert_eq!(seen.len(), 6 * ROOM * ROOM);
        let luma = |c: &Vec3| c.dot(LUMA);
        let mut all: Vec<f32> = seen.iter().map(luma).collect();
        all.sort_by(f32::total_cmp);
        let median = all[all.len() / 2];
        // Towards the portico, level with the eye, along the hall's axis.
        let entrance = seen
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                let (d, _) = texel(i / (ROOM * ROOM), ROOM, i % ROOM, i / ROOM % ROOM);
                let world = (d * scale).normalize();
                world.z > 0.97 && world.y.abs() < 0.1
            })
            .map(|(_, c)| luma(c))
            .fold(0f32, f32::max);
        assert!(
            entrance > 4. * median.max(1e-3),
            "entrance {entrance}, median {median}"
        );

        let image = room_specular(&scene, grid, &[Cube::default()], centre, scale, 1650.);
        let texels: usize = (0..ROOM_MIPS).map(|m| (ROOM >> m) * (ROOM >> m)).sum();
        assert_eq!(image.data.as_ref().unwrap().len(), 6 * texels * 8);
        assert_eq!(image.texture_descriptor.mip_level_count, ROOM_MIPS as u32);
    }

    /// Outdoors the sky cube gives all of the ambient level. Indoors and
    /// through night vision the flat light takes it back, so a room never
    /// shows the open sky and the goggles keep their tuning.
    #[test]
    fn classic_sky_light_hands_over_to_the_flat_light_indoors_and_in_night_vision() {
        let mut app = App::new();
        app.insert_resource(GlobalAmbientLight {
            brightness: 5000.,
            ..default()
        })
        .insert_resource(night_vision::NightVision::default())
        .init_resource::<LocalLight>()
        .add_systems(Update, follow_sky);
        let camera = app
            .world_mut()
            .spawn((EnvironmentMapLight::default(), AmbientLight::default()))
            .id();
        let split = |app: &mut App| {
            app.update();
            let world = app.world();
            (
                world.get::<EnvironmentMapLight>(camera).unwrap().intensity,
                world.get::<AmbientLight>(camera).unwrap().brightness,
            )
        };

        assert_eq!(split(&mut app), (5000., 0.));

        let adapt = |app: &mut App, light: f32| {
            let mut nvg = app.world_mut().resource_mut::<night_vision::NightVision>();
            for _ in 0..600 {
                nvg.step(1. / 60., light, 0.);
            }
        };
        adapt(&mut app, 0.18);
        let (sky, flat) = split(&mut app);
        assert!(
            sky < 100. && flat > 4900.,
            "indoors: sky {sky}, flat {flat}"
        );
        assert!((sky + flat - 5000.).abs() < 0.5, "{sky} + {flat}");

        adapt(&mut app, 1.);
        app.world_mut()
            .resource_mut::<night_vision::NightVision>()
            .toggle(1.);
        assert_eq!(split(&mut app), (0., 5000.));
    }

    /// The Performance preset keeps the flat ambient light, also after a
    /// switch in the settings during a match.
    #[test]
    fn sky_light_follows_the_graphics_preset() {
        AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let mut app = App::new();
        app.insert_resource(GlobalAmbientLight::default())
            .insert_resource(atmosphere::Sky::default())
            .insert_resource(scene::Detail::High)
            .init_resource::<Assets<Image>>()
            .add_systems(Update, sky_light);
        let camera = app.world_mut().spawn(Camera3d::default()).id();
        let lit = |app: &mut App| {
            let world = app.world();
            (
                world.get::<EnvironmentMapLight>(camera).is_some(),
                world.get::<AmbientLight>(camera).is_some(),
            )
        };
        // The flat light stays until the maps are filtered.
        let settle = |app: &mut App| {
            for _ in 0..2000 {
                app.update();
                if lit(app).0 {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        settle(&mut app);
        assert_eq!(lit(&mut app), (true, true));

        *app.world_mut().resource_mut::<scene::Detail>() = scene::Detail::Performance;
        app.update();
        app.update();
        assert_eq!(lit(&mut app), (false, false), "Performance pays nothing");

        *app.world_mut().resource_mut::<scene::Detail>() = scene::Detail::Balanced;
        settle(&mut app);
        assert_eq!(lit(&mut app), (true, true));
    }

    /// Open ground keeps the light it had from the flat ambient level, and
    /// the underside of a ledge gets the darker, warmer ground.
    #[test]
    fn diffuse_sky_light_matches_the_flat_light_on_open_ground() {
        let sun = Sun {
            dir: vec3(0.7, 0.5, 0.2).normalize(),
            ..noon()
        };
        let maps = sky_maps(&sun);
        let n = SKY_DIFFUSE;
        let centre = |face: usize| maps.diffuse[face * n * n + (n / 2) * n + n / 2];
        // Face 2 looks up, face 3 down.
        let up = centre(2).dot(LUMA) / AMBIENT_SHARE;
        assert!((up - 1.).abs() < 0.1, "open ground: {up}");
        let down = centre(3);
        assert!(down.dot(LUMA) < 0.5 * centre(2).dot(LUMA), "{down}");
        assert!(down.x > down.z, "ground light is warm: {down}");
    }

    /// Rough reflections spread the sun's glow without adding light, and
    /// the images hold every mip of every face in the order Bevy reads.
    #[test]
    fn reflections_blur_with_roughness_and_fill_the_whole_mip_chain() {
        let maps = sky_maps(&Sun {
            dir: vec3(0.3, 0.6, -0.4).normalize(),
            ..noon()
        });
        let peak = |level: &[Vec3]| level.iter().map(|c| c.dot(LUMA)).fold(0., f32::max);
        let mean =
            |level: &[Vec3]| level.iter().map(|c| c.dot(LUMA)).sum::<f32>() / level.len() as f32;
        let mirror = &maps.specular[0];
        let rough = &maps.specular[SKY_MIPS - 2];
        assert!(peak(rough) < peak(mirror), "the glow spreads");
        assert!(
            (mean(rough) / mean(mirror) - 1.).abs() < 0.15,
            "no light gained or lost: {} vs {}",
            mean(rough),
            mean(mirror)
        );

        let (diffuse, specular) = maps.images();
        assert_eq!(specular.texture_descriptor.mip_level_count, SKY_MIPS as u32);
        let texels: usize = (0..SKY_MIPS).map(|m| (SKY >> m) * (SKY >> m)).sum();
        assert_eq!(specular.data.as_ref().unwrap().len(), 6 * texels * 8);
        assert_eq!(
            diffuse.data.as_ref().unwrap().len(),
            6 * SKY_DIFFUSE * SKY_DIFFUSE * 8
        );
    }

    #[test]
    fn half_floats_match_known_values() {
        assert_eq!(half_bits(0.), 0);
        assert_eq!(half_bits(-1.), 0);
        assert_eq!(half_bits(1.), 0x3c00);
        assert_eq!(half_bits(0.5), 0x3800);
        assert_eq!(half_bits(1.5), 0x3e00);
    }

    #[test]
    fn gathering_uniform_light_returns_it_on_every_side() {
        let mut cube = Cube::default();
        for ray in 0..RAYS as u16 {
            gather(&mut cube, scene_dir(ray), Vec3::ONE);
        }
        for side in cube {
            assert!((side.x - 1.).abs() < 0.06, "{side}");
        }
    }

    /// Open ground keeps the light it had from the flat ambient level.
    #[test]
    fn open_ground_matches_the_flat_ambient_light() {
        for (dir, tint) in [
            (Vec3::Y, Vec3::ONE),
            (vec3(0.7, 0.3, 0.2), vec3(0.4, 0.5, 0.8)),
        ] {
            let sun = Sun {
                dir: dir.normalize(),
                ambient_tint: tint,
                ..noon()
            };
            let mut cube = Cube::default();
            let scale = sky_scale(&sun);
            for ray in (0..RAYS as u16).filter(|r| scene_dir(*r).y > 0.) {
                gather(
                    &mut cube,
                    scene_dir(ray),
                    sky_colour(scene_dir(ray), &sun) * scale,
                );
            }
            let ratio = cube[2].dot(LUMA) / (AMBIENT_SHARE * tint.dot(LUMA));
            assert!((ratio - 1.).abs() < 0.1, "{dir}: {ratio}");
        }
    }

    /// The Embassy hall is roofed. The street outside sees the sky.
    #[test]
    fn a_street_gets_more_sky_than_a_hall() {
        let map = crate::sim::Level::Embassy.build();
        let mut scene = Scene::new(&map, noon());
        scene.map.5.lights.clear();
        let hall = scene.trace(vec3(7., 1.6, -24.)).0[2];
        let street = scene.trace(vec3(6., 1.6, 7.)).0[2];
        assert!(street.dot(LUMA) > 0.6 * AMBIENT_SHARE, "street {street}");
        assert!(hall.dot(LUMA) < street.dot(LUMA) * 0.3, "hall {hall}");
    }

    #[test]
    fn every_bundled_map_fits_the_cell_budget_around_its_spawns() {
        use crate::sim::Level;
        for level in [Level::Range, Level::Embassy, Level::Castle] {
            let map = level.build();
            let grid = Grid::around(&map);
            assert!(grid.len() <= MAX_CELLS && grid.cell.is_finite());
            for i in [0, grid.len() / 2, grid.len() - 1] {
                assert_eq!(grid.containing(grid.centre(i)), Some(i));
            }
            for &[x, z] in &map.5.spawns {
                let y = grid.min.y + 1.;
                assert!(
                    grid.containing(vec3(x, y, z)).is_some(),
                    "{level:?} {x} {z}"
                );
            }
        }
    }

    #[test]
    fn walls_borrow_light_from_open_neighbours() {
        let grid = Grid {
            min: Vec3::ZERO,
            cell: Vec3::ONE,
            count: uvec3(3, 1, 1),
        };
        let mut cubes = vec![[Vec3::ONE; 6], Cube::default(), [Vec3::splat(3.); 6]];
        fill_closed(&grid, &[true, false, true], &mut cubes);
        assert_eq!(cubes[1], [Vec3::splat(2.); 6]);
    }
}
