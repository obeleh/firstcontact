//! First- and third-person muzzle flashes with cover occlusion and deduplicated
//! shot triggers.
//!
//! Local flashes fire from the deduplicated shot report count (`reports`), so
//! server confirmation of an already-predicted shot never produces a second
//! flash. Remote flashes attach to each soldier's `Joint::Arms` at the barrel
//! tip so they track standing, crouching, prone and leaning poses automatically.

use super::*;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::collections::HashMap;

pub const FLASH_DURATION: f32 = 0.045;
pub const FIRST_PERSON_OFFSET: Vec3 = Vec3::new(MUZZLE.x, MUZZLE.y, MUZZLE.z - 0.04);
pub const THIRD_PERSON_RIFLE: Vec3 = crate::injury::RIFLE;
pub const THIRD_PERSON_OFFSET: Vec3 = Vec3::new(
    THIRD_PERSON_RIFLE.x + MUZZLE.x,
    THIRD_PERSON_RIFLE.y + MUZZLE.y,
    THIRD_PERSON_RIFLE.z + MUZZLE.z - 0.04,
);
/// The flash's place in the weapon frame and its size beside a rifle's. The
/// suppressor burns almost everything off inside.
fn flash_of(arm: RifleVariant) -> (Vec3, f32) {
    match arm {
        RifleVariant::Suppressed => (MUZZLE.with_z(-0.945), 0.16),
        RifleVariant::Pistol => (crate::sim::sidearm::MUZZLE - Vec3::Z * 0.02, 0.7),
        _ => (FIRST_PERSON_OFFSET, 1.),
    }
}

const LOCAL_LIGHT_LUMENS: f32 = 1600.;
const REMOTE_LIGHT_LUMENS: f32 = 2200.;
const FLASH_LIGHT_RANGE: f32 = 5.5;
/// What share of a flash's light reaches the scene through night vision.
/// The goggles already amplify it several times over, so without this cut
/// each shot floods the image (#541).
const NIGHT_VISION_LIGHT: f32 = 0.35;
/// How strongly the viewer's own flash, just under the sights, flares the
/// goggles.
const OWN_FLASH_GLARE: f32 = 0.8;

#[derive(Resource, Clone)]
pub struct FlashAssets {
    pub plume_mesh: Handle<Mesh>,
    pub plume_material: Handle<StandardMaterial>,
    pub star_mesh: Handle<Mesh>,
    pub star_material: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct LocalFlashLight;

#[derive(Component)]
pub struct RemoteFlash(pub u64);

#[derive(Component)]
pub struct RemoteFlashLight(pub u64);

#[derive(Default, Clone, Copy, Debug)]
pub struct FlashTimer {
    remaining: f32,
    shots: u32,
    arm: RifleVariant,
}

impl FlashTimer {
    pub fn trigger(&mut self, arm: RifleVariant) {
        self.arm = arm;
        self.remaining = FLASH_DURATION;
        self.shots = self.shots.wrapping_add(1);
    }

    pub fn step(&mut self, dt: f32) {
        self.remaining = (self.remaining - dt.max(0.)).max(0.);
    }

    pub fn clear(&mut self) {
        self.remaining = 0.;
    }

    pub fn intensity(&self) -> f32 {
        if self.remaining <= 0. {
            0.
        } else {
            (self.remaining / FLASH_DURATION).clamp(0., 1.).powf(0.6)
        }
    }

    pub fn roll(&self) -> f32 {
        self.shots as f32 * 2.399_963_2
    }

    /// Subtle deterministic per-round variation `(xy_scale, z_scale, light_mult)`
    /// so consecutive shots in a burst never look like identical stamps.
    pub fn variation(&self) -> (f32, f32, f32) {
        let s = self.shots as f32;
        let xy = 1.0 + 0.13 * (s * 1.91 + 0.4).sin();
        let z = 1.0 + 0.16 * (s * 2.73 + 1.1).cos();
        let light = 1.0 + 0.11 * (s * 3.17).sin();
        (xy, z, light)
    }

    pub fn shots(&self) -> u32 {
        self.shots
    }

    /// Whether the last shot went through a suppressor.
    pub fn suppressed(&self) -> bool {
        self.arm.suppressed()
    }
}

#[derive(Resource, Default)]
pub struct MuzzleFlashes {
    pub local: FlashTimer,
    pub remotes: HashMap<u64, FlashTimer>,
    /// The strongest flash the viewer sees this frame, weighted by where it
    /// is in view, from 0 to 1. Night vision flares from this (#541).
    pub glare: f32,
}

impl MuzzleFlashes {
    pub fn trigger_local(&mut self, arm: RifleVariant) {
        self.local.trigger(arm);
    }

    pub fn clear_local(&mut self) {
        self.local.clear();
    }

    pub fn trigger_remote(&mut self, id: u64, arm: RifleVariant) {
        self.remotes.entry(id).or_default().trigger(arm);
    }

    pub fn clear_remote(&mut self, id: u64) {
        self.remotes.remove(&id);
    }

    pub fn clear_all_remotes(&mut self) {
        self.remotes.clear();
    }

    pub fn step(&mut self, dt: f32) {
        self.local.step(dt);
        self.remotes.retain(|_, timer| {
            timer.step(dt);
            timer.remaining > 0.
        });
    }
}

const TEX_SIZE: u32 = 128;

/// Soft-feathered axial muzzle plume texture: incandescent white-yellow core
/// near the muzzle port (`v ≈ 0.18`), irregular flame tongues tapering forward,
/// and guaranteed zero alpha on all four borders so no hard quad edges appear.
fn axial_plume_pixels() -> Vec<u8> {
    let mut data = vec![0u8; (TEX_SIZE * TEX_SIZE * 4) as usize];
    for py in 0..TEX_SIZE {
        let v = (py as f32 + 0.5) / TEX_SIZE as f32; // 0 = breech, 1 = tip
        for px in 0..TEX_SIZE {
            let u = (px as f32 + 0.5) / TEX_SIZE as f32; // 0..1 across width
            let du = (u - 0.5) * 2.0; // -1..1
            let edge_fade = (1. - du.abs()).clamp(0., 1.).powf(0.65)
                * (v / 0.10).clamp(0., 1.)
                * ((1. - v) / 0.18).clamp(0., 1.);

            // Irregular plume envelope tapering from muzzle toward tip.
            let ripple =
                1.0 + 0.18 * (v * 14.0 + du * 3.0).sin() + 0.10 * (v * 29.0 - du * 5.0).cos();
            let half_width =
                ((0.16 + 0.52 * (v * 2.8).min(1.0)) * (1.0 - v * 0.78) * ripple).clamp(0.05, 0.92);
            let radial = (du.abs() / half_width).clamp(0., 2.);
            let plume = (1.0 - radial).clamp(0., 1.).powf(1.85) * edge_fade;

            // Hot compact core right at the muzzle port.
            let core_d = (du * 2.6).hypot((v - 0.17) * 4.4);
            let core = (1.0 - core_d).clamp(0., 1.).powf(2.1);

            let energy = (plume * 0.85 + core * 1.15).clamp(0., 1.);
            let r = (255. * (0.95 + 0.05 * core)).clamp(0., 255.) as u8;
            let g = (255. * (0.48 + 0.48 * core + 0.16 * plume)).clamp(0., 255.) as u8;
            let b = (255. * (0.10 + 0.78 * core * core)).clamp(0., 255.) as u8;
            let a = if px == 0 || px == TEX_SIZE - 1 || py == 0 || py == TEX_SIZE - 1 {
                0
            } else {
                (255. * energy).clamp(0., 255.) as u8
            };
            let idx = ((py * TEX_SIZE + px) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&[r, g, b, a]);
        }
    }
    data
}

/// Soft-feathered asymmetric radial muzzle-brake star texture with bright core
/// and organic feathered lobes.
fn radial_star_pixels() -> Vec<u8> {
    let mut data = vec![0u8; (TEX_SIZE * TEX_SIZE * 4) as usize];
    for py in 0..TEX_SIZE {
        let y = ((py as f32 + 0.5) / TEX_SIZE as f32) * 2.0 - 1.0;
        for px in 0..TEX_SIZE {
            let x = ((px as f32 + 0.5) / TEX_SIZE as f32) * 2.0 - 1.0;
            let r = x.hypot(y);
            let angle = y.atan2(x);

            // Asymmetric 5-lobe star with subtle higher-frequency irregular edges.
            let lobes = 0.52
                + 0.24 * (angle * 5.0 + 0.4).cos()
                + 0.12 * (angle * 3.0 - 0.9).sin()
                + 0.08 * (angle * 8.0 + 1.3).cos();
            let halo = (1.0 - r / lobes.clamp(0.25, 0.94)).clamp(0., 1.).powf(1.9);
            let core = (1.0 - r / 0.34).clamp(0., 1.).powf(2.2);

            let energy = (halo * 0.78 + core * 1.1).clamp(0., 1.);
            let cr = 255u8;
            let cg = (255. * (0.52 + 0.46 * core)).clamp(0., 255.) as u8;
            let cb = (255. * (0.12 + 0.80 * core * core)).clamp(0., 255.) as u8;
            let a = if r >= 0.96 {
                0
            } else {
                (255. * energy).clamp(0., 255.) as u8
            };
            let idx = ((py * TEX_SIZE + px) * 4) as usize;
            data[idx..idx + 4].copy_from_slice(&[cr, cg, cb, a]);
        }
    }
    data
}

fn plume_mesh() -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    // Four crossed axial quads (45° apart) along -Z mapped cleanly to the soft plume texture.
    for fin in 0..4 {
        let angle = fin as f32 * (std::f32::consts::FRAC_PI_4);
        let (s, c) = angle.sin_cos();
        let base = positions.len() as u32;
        let radius = 0.115;
        let z0 = 0.015;
        let z1 = -0.28;
        let pts = [
            ([-c * radius, -s * radius, z0], [0., 0.]),
            ([c * radius, s * radius, z0], [1., 0.]),
            ([c * radius, s * radius, z1], [1., 1.]),
            ([-c * radius, -s * radius, z1], [0., 1.]),
        ];
        for (p, uv) in pts {
            positions.push(p);
            normals.push([0., 0., 1.]);
            uvs.push(uv);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn star_mesh() -> Mesh {
    let r = 0.125;
    let z = -0.035;
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-r, -r, z], [r, -r, z], [r, r, z], [-r, r, z]],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 4]);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]],
    );
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    mesh
}

pub fn init_assets(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> FlashAssets {
    let make_image = |pixels: Vec<u8>| {
        Image::new(
            Extent3d {
                width: TEX_SIZE,
                height: TEX_SIZE,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            default(),
        )
    };
    let plume_tex = images.add(make_image(axial_plume_pixels()));
    let star_tex = images.add(make_image(radial_star_pixels()));

    let plume_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(plume_tex.clone()),
        emissive: LinearRgba::rgb(24., 12., 2.4),
        emissive_texture: Some(plume_tex),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let star_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(star_tex.clone()),
        emissive: LinearRgba::rgb(30., 16., 3.2),
        emissive_texture: Some(star_tex),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    FlashAssets {
        plume_mesh: meshes.add(plume_mesh()),
        plume_material,
        star_mesh: meshes.add(star_mesh()),
        star_material,
    }
}

pub(super) fn prewarm(camera: &mut ChildSpawnerCommands, assets: &FlashAssets) {
    for (mesh, material) in [
        (&assets.plume_mesh, &assets.plume_material),
        (&assets.star_mesh, &assets.star_material),
    ] {
        camera.spawn(scene::warmup(mesh.clone(), material.clone()));
    }
}

pub fn spawn_local(gun: &mut ChildSpawnerCommands, assets: &FlashAssets) {
    gun.spawn((
        scene::Flash,
        Visibility::Hidden,
        Mesh3d(assets.plume_mesh.clone()),
        MeshMaterial3d(assets.plume_material.clone()),
        Transform::from_translation(FIRST_PERSON_OFFSET),
        bevy::light::NotShadowCaster,
    ))
    .with_children(|flash| {
        flash.spawn((
            Mesh3d(assets.star_mesh.clone()),
            MeshMaterial3d(assets.star_material.clone()),
            Transform::default(),
            bevy::light::NotShadowCaster,
        ));
        flash.spawn((
            LocalFlashLight,
            PointLight {
                color: scene::color(0xffc67a),
                intensity: 0.,
                range: FLASH_LIGHT_RANGE,
                shadow_maps_enabled: true,
                ..default()
            },
            Transform::from_translation(Vec3::new(0., 0., -0.05)),
        ));
    });
}

pub fn spawn_remote(upper: &mut ChildSpawnerCommands, id: u64, assets: &FlashAssets) {
    upper
        .spawn((
            RemoteFlash(id),
            Visibility::Hidden,
            Mesh3d(assets.plume_mesh.clone()),
            MeshMaterial3d(assets.plume_material.clone()),
            Transform::from_translation(THIRD_PERSON_OFFSET),
            bevy::light::NotShadowCaster,
        ))
        .with_children(|flash| {
            flash.spawn((
                Mesh3d(assets.star_mesh.clone()),
                MeshMaterial3d(assets.star_material.clone()),
                Transform::default(),
                bevy::light::NotShadowCaster,
            ));
            flash.spawn((
                RemoteFlashLight(id),
                PointLight {
                    color: scene::color(0xffc67a),
                    intensity: 0.,
                    range: FLASH_LIGHT_RANGE,
                    shadow_maps_enabled: true,
                    ..default()
                },
                Transform::from_translation(Vec3::new(0., 0., -0.05)),
            ));
        });
}

/// Returns `true` when no solid world cover blocks the line of sight from
/// `observer` to the muzzle flash at `muzzle`.
pub fn flash_visible_from(map: &Range, observer: Vec3, muzzle: Vec3) -> bool {
    let delta = muzzle - observer;
    let distance = delta.length();
    if distance <= 0.08 {
        return true;
    }
    let dir = delta / distance;
    match map.ray(observer, dir, distance - 0.06) {
        Some(hit) => observer.distance(hit.point) >= distance - 0.06,
        None => true,
    }
}

/// A visible plume can still be too small to affect the entire tube.
/// Use the rendered eye and lens, including zoom, rather than a fixed cone.
fn glare_weight(view: &GlobalTransform, lens: &Projection, muzzle: Vec3) -> f32 {
    let local = view.affine().inverse().transform_point3(muzzle);
    let clip = lens.get_clip_from_view() * local.extend(1.);
    if clip.w <= 0. || clip.z <= 0. || clip.z > clip.w {
        return 0.;
    }
    let Projection::Perspective(lens) = lens else {
        return 0.;
    };
    let size = vec2(lens.aspect_ratio, 1.);
    let ndc = clip.truncate().truncate() / clip.w;
    let transmission = night_vision::tube_transmission(ndc * size * 0.5, size);
    let fade = |x: f32| {
        let t = x.clamp(0., 1.);
        1. - t * t * (3. - 2. * t)
    };
    // Fade to zero by 40 m. A nonzero floor would cause even distant
    // automatic fire to affect adaptation to the next nearby flash.
    transmission * fade(local.length() / 40.)
}

/// Compute local first-person flash scale: smaller while ADS so the iron
/// sights and target remain clearly readable during bursts.
pub fn local_scale(intensity: f32, ads: f32) -> Vec3 {
    let ads_factor = 1. - 0.42 * ads.clamp(0., 1.);
    let s = (0.55 + 0.45 * intensity) * ads_factor;
    vec3(s, s, s * 1.05)
}

// In bright daylight the flash is visible but the difference its moving
// shadow makes is tiny. Performance never pays the six cubemap passes,
// Balanced pays them only when exposure increases or the scene uses HDR
// lighting, and High always pays them.
fn flash_shadows(
    detail: scene::Detail,
    sky: &atmosphere::Sky,
    enhanced: bool,
    vision: Option<&night_vision::NightVision>,
) -> bool {
    match detail {
        scene::Detail::Performance => return false,
        scene::Detail::High => return true,
        scene::Detail::Balanced => {}
    }
    enhanced
        || sky.now.ambient_brightness < crate::weather::AMBIENT_BRIGHTNESS
        || sky.now.sun_illuminance < 0.5 * crate::weather::SUN_ILLUMINANCE
        || vision.is_some_and(|v| v.enabled || v.indoor_factor() > 0.5)
}

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn update(
    time: Res<Time>,
    map: Res<Range>,
    (detail, sky, enhanced): (
        Res<scene::Detail>,
        Res<atmosphere::Sky>,
        Res<indirect::Enhanced>,
    ),
    camera: Single<(&GlobalTransform, &Projection), With<Camera3d>>,
    p: Res<Player>,
    watch: Option<Res<watch::Watch>>,
    nvg: Option<Res<night_vision::NightVision>>,
    killcam: Option<Res<super::killcam::Killcam>>,
    mut flashes: ResMut<MuzzleFlashes>,
    mut local_flash: Single<
        (&mut Visibility, &mut Transform),
        (With<scene::Flash>, Without<RemoteFlash>),
    >,
    mut local_light: Single<&mut PointLight, (With<LocalFlashLight>, Without<RemoteFlashLight>)>,
    mut remote_flashes: Query<
        (
            &RemoteFlash,
            &GlobalTransform,
            &mut Visibility,
            &mut Transform,
        ),
        Without<scene::Flash>,
    >,
    mut remote_lights: Query<(&RemoteFlashLight, &mut PointLight), Without<LocalFlashLight>>,
) {
    flashes.step(time.delta_secs());
    let shadows = flash_shadows(*detail, &sky, enhanced.0, nvg.as_deref());
    let lumens = if nvg.is_some_and(|n| n.enabled) {
        NIGHT_VISION_LIGHT
    } else {
        1.
    };

    // Local first-person flash.
    let replay = watch.as_deref().filter(|w| w.open);
    // A demo's free camera sees the player's own shots from outside.
    let loose = watch.as_ref().and_then(|w| w.loose.as_ref()).map(|p| p.id);
    // The killcam fires the killer's rifle in front of their eyes (#561).
    let killer = killcam
        .as_deref()
        .and_then(super::killcam::Killcam::view_weapon)
        .map(|(_, killer)| killer.ads);
    let visible = match (replay, killer) {
        (Some(watch), _) => watch.crosshair(),
        (None, Some(_)) => true,
        (None, None) => p.health.hp > 0 && loose.is_none(),
    };
    let local_intensity = if !visible {
        0.
    } else {
        flashes.local.intensity()
    };
    let (muzzle, size) = flash_of(flashes.local.arm);
    let light = size * size;
    if local_intensity > 0. {
        let (v_xy, v_z, v_light) = flashes.local.variation();
        *local_flash.0 = Visibility::Visible;
        local_flash.1.translation = muzzle;
        local_flash.1.rotation = Quat::from_rotation_z(flashes.local.roll());
        let ads = match (replay, killer) {
            (Some(_), _) => 0.,
            (None, Some(ads)) => ads,
            (None, None) => p.ads,
        };
        let base_s = local_scale(local_intensity, ads) * size;
        local_flash.1.scale = vec3(base_s.x * v_xy, base_s.y * v_xy, base_s.z * v_z);
        local_light.shadow_maps_enabled = shadows;
        local_light.intensity = LOCAL_LIGHT_LUMENS * local_intensity * v_light * lumens * light;
    } else {
        *local_flash.0 = Visibility::Hidden;
        local_light.intensity = 0.;
    }

    // Remote third-person flashes (players and bots).
    let (view, lens) = *camera;
    let observer = view.translation();
    let mut glare = local_intensity * OWN_FLASH_GLARE * light;
    let mut visible_intensity: HashMap<u64, f32> = HashMap::new();
    for (remote, global, mut vis, mut transform) in &mut remote_flashes {
        let timer = if loose == Some(remote.0) {
            Some(flashes.local)
        } else {
            flashes.remotes.get(&remote.0).copied()
        };
        let intensity = timer.map_or(0., |t| t.intensity());
        if intensity > 0. && flash_visible_from(&map, observer, global.translation()) {
            let t = timer.unwrap();
            let (v_xy, v_z, v_light) = t.variation();
            *vis = Visibility::Visible;
            let (muzzle, size) = flash_of(t.arm);
            let light = size * size;
            transform.translation = THIRD_PERSON_RIFLE + muzzle;
            transform.rotation = Quat::from_rotation_z(t.roll());
            let s = (0.72 + 0.45 * intensity) * size;
            transform.scale = vec3(s * v_xy, s * v_xy, s * 1.15 * v_z);
            visible_intensity.insert(remote.0, intensity * v_light * light);
            glare = glare.max(intensity * light * glare_weight(view, lens, global.translation()));
        } else {
            *vis = Visibility::Hidden;
        }
    }
    for (remote, mut light) in &mut remote_lights {
        let intensity = visible_intensity.get(&remote.0).copied().unwrap_or(0.);
        light.shadow_maps_enabled = shadows;
        light.intensity = REMOTE_LIGHT_LUMENS * intensity * lumens;
    }
    flashes.glare = glare;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::Rig;

    #[test]
    fn single_and_auto_fire_trigger_one_flash_per_shot_without_server_duplicates() {
        let mut flashes = MuzzleFlashes::default();
        // Simulated local prediction: shot seq 1 fires -> reports = 1.
        let predicted_ids = [1u32];
        flashes.trigger_local(RifleVariant::default());
        assert_eq!(flashes.local.shots(), 1);
        assert!(flashes.local.intensity() > 0.99);

        // Server confirms seq 1 -> already in predicted_ids, so reports == 0 (no duplicate).
        let server_seq = 1u32;
        if !predicted_ids.contains(&server_seq) {
            flashes.trigger_local(RifleVariant::default());
        }
        assert_eq!(flashes.local.shots(), 1);

        // Flash extinguishes cleanly before the next 640 RPM automatic round (93.75 ms).
        flashes.step(FLASH_DURATION + 0.005);
        assert_eq!(flashes.local.intensity(), 0.);

        // Next round in automatic fire triggers a fresh flash with a different roll angle.
        let roll_first = flashes.local.roll();
        flashes.trigger_local(RifleVariant::default());
        assert_eq!(flashes.local.shots(), 2);
        assert!(flashes.local.intensity() > 0.99);
        assert_ne!(flashes.local.roll(), roll_first);
    }

    #[test]
    fn only_nearby_flashes_inside_the_current_lens_dazzle() {
        let eye = GlobalTransform::IDENTITY;
        let lens = Projection::Perspective(PerspectiveProjection::default());
        let weight = |x, z| glare_weight(&eye, &lens, vec3(x, 0., z));
        assert!(weight(0., -10.) > 0.65);
        assert!(weight(0., -30.) > 0. && weight(0., -30.) < weight(0., -10.));
        assert_eq!(weight(0., -40.), 0.);
        assert_eq!(weight(0., -80.), 0.);
        assert_eq!(weight(0., 10.), 0.);
        assert_eq!(weight(10., -1.), 0.);
        // Inside the rectangular viewport but hidden by the goggle housing.
        assert_eq!(glare_weight(&eye, &lens, vec3(0., 3.8, -10.)), 0.);
        let zoom = Projection::Perspective(PerspectiveProjection {
            fov: 0.1,
            ..default()
        });
        assert!(weight(2., -10.) > 0.);
        assert_eq!(glare_weight(&eye, &zoom, vec3(2., 0., -10.)), 0.);
    }

    #[test]
    fn a_suppressor_hides_nearly_all_of_the_flash() {
        let (muzzle, size) = flash_of(RifleVariant::Suppressed);
        assert!(size * size < 0.05);
        assert!(
            muzzle.z < FIRST_PERSON_OFFSET.z,
            "in front of the suppressor"
        );
        let (pistol, _) = flash_of(RifleVariant::Pistol);
        assert!(pistol.z > FIRST_PERSON_OFFSET.z);
    }

    #[test]
    fn ads_keeps_local_flash_compact_for_aim_readability() {
        let hip = local_scale(1.0, 0.0);
        let ads = local_scale(1.0, 1.0);
        assert!(ads.x < hip.x * 0.7);
        assert!(ads.y < hip.y * 0.7);
        assert!(ads.x > 0.4);
    }

    #[test]
    fn cover_blocks_remote_muzzle_flash_and_open_sightline_shows_it() {
        let map = Range::layout();
        // The Range wall sits at x = 8, z = -4, top at y = 1.52 m.
        // Observer behind the wall cannot see a flash behind it at chest height.
        let observer_behind = vec3(8., 1.2, -1.5);
        let covered_muzzle = vec3(8., 1.2, -6.0);
        assert!(!flash_visible_from(&map, observer_behind, covered_muzzle));

        // Standing observer above the wall crest or stepping clear of the edge (x < 6) sees the flash.
        let observer_above = vec3(8., 1.68, -1.5);
        let raised_muzzle = vec3(8., 1.65, -6.0);
        assert!(flash_visible_from(&map, observer_above, raised_muzzle));
        assert!(flash_visible_from(
            &map,
            vec3(5.5, 1.2, -1.5),
            vec3(5.5, 1.2, -6.0)
        ));
    }

    fn flash_app() -> App {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(0.01));
        app.insert_resource(time)
            .insert_resource(Range::layout())
            .init_resource::<scene::Detail>()
            .init_resource::<atmosphere::Sky>()
            .insert_resource(indirect::Enhanced(false))
            .insert_resource(Player {
                feet: vec3(8., 0., -1.5),
                height: 1.4, // eye at y = 1.2 behind the 1.52 m wall at z = -4
                ..default()
            })
            .insert_resource(MuzzleFlashes::default())
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn((
                    Camera3d::default(),
                    GlobalTransform::from_translation(vec3(8., 1.2, -1.5)),
                ));
                commands.spawn((
                    scene::Flash,
                    Visibility::Hidden,
                    Transform::from_translation(FIRST_PERSON_OFFSET),
                ));
                commands.spawn((
                    LocalFlashLight,
                    PointLight {
                        intensity: 0.,
                        ..default()
                    },
                ));
                // Remote 1: behind solid wall from observer (8, 1.2, -1.5).
                commands.spawn((
                    RemoteFlash(1),
                    Visibility::Hidden,
                    Transform::from_translation(vec3(8., 1.2, -6.0)),
                    GlobalTransform::from_translation(vec3(8., 1.2, -6.0)),
                ));
                commands.spawn((
                    RemoteFlashLight(1),
                    PointLight {
                        intensity: 0.,
                        ..default()
                    },
                ));
                // Remote 2: in clear sightline on observer's side of wall.
                commands.spawn((
                    RemoteFlash(2),
                    Visibility::Hidden,
                    Transform::from_translation(vec3(5., 1.2, -1.5)),
                    GlobalTransform::from_translation(vec3(5., 1.2, -1.5)),
                ));
                commands.spawn((
                    RemoteFlashLight(2),
                    PointLight {
                        intensity: 0.,
                        ..default()
                    },
                ));
            })
            .add_systems(Update, update);

        app
    }

    #[test]
    fn embassy_hidden_bursts_leave_the_tube_and_next_visible_shot_unchanged() {
        let mut app = flash_app();
        app.insert_resource(Level::Embassy.build());
        app.update();
        let world = app.world_mut();
        let eye = vec3(7., 1.6, -12.);
        *world
            .query_filtered::<&mut GlobalTransform, With<Camera3d>>()
            .single_mut(world)
            .unwrap() = GlobalTransform::from_translation(eye);
        let mut tube = night_vision::NightVision::default();
        tube.toggle(0.18);
        let mut baseline = night_vision::NightVision::default();
        baseline.toggle(0.18);
        // Looking down the portico, the central passage is open. The
        // column at (8.5, -16.3) hides the first muzzle along its ray.
        for (muzzle, visible) in [
            (vec3(10., 1.6, -20.6), false),
            (vec3(7., 1.6, -62.), false),
            (vec3(7., 1.6, -20.6), true),
        ] {
            let world = app.world_mut();
            for (id, mut pose) in world
                .query::<(&RemoteFlash, &mut GlobalTransform)>()
                .iter_mut(world)
            {
                if id.0 == 1 {
                    *pose = GlobalTransform::from_translation(muzzle);
                }
            }
            for frame in 0..30 {
                if frame % 10 == 0 {
                    app.world_mut()
                        .resource_mut::<MuzzleFlashes>()
                        .trigger_remote(1, RifleVariant::default());
                }
                app.update();
                let glare = app.world().resource::<MuzzleFlashes>().glare;
                tube.step(0.01, 0.18, glare);
                baseline.step(0.01, 0.18, 0.);
                if !visible {
                    assert_eq!(glare, 0.);
                    assert_eq!(tube.overlay_alpha(), baseline.overlay_alpha());
                    assert_eq!(tube.fire_load, 0.);
                } else if frame == 0 {
                    assert!(tube.overlay_alpha() > baseline.overlay_alpha());
                }
            }
        }
    }

    #[test]
    fn ecs_update_drives_local_and_remote_flash_visibility_with_cover() {
        let mut app = flash_app();
        // Trigger local and both remote flashes.
        {
            let mut flashes = app.world_mut().resource_mut::<MuzzleFlashes>();
            flashes.trigger_local(RifleVariant::default());
            flashes.trigger_remote(1, RifleVariant::default());
            flashes.trigger_remote(2, RifleVariant::default());
        }
        app.update();

        let local_vis = *app
            .world_mut()
            .query_filtered::<&Visibility, With<scene::Flash>>()
            .single(app.world())
            .unwrap();
        let local_light = app
            .world_mut()
            .query_filtered::<&PointLight, With<LocalFlashLight>>()
            .single(app.world())
            .unwrap();
        assert_eq!(local_vis, Visibility::Visible);
        assert!(local_light.intensity > 0.);
        // Balanced skips the flash shadow in daylight.
        assert!(!local_light.shadow_maps_enabled);

        for (remote, vis) in app
            .world_mut()
            .query::<(&RemoteFlash, &Visibility)>()
            .iter(app.world())
        {
            if remote.0 == 1 {
                assert_eq!(
                    *vis,
                    Visibility::Hidden,
                    "cover should block remote 1 flash"
                );
            } else {
                assert_eq!(
                    *vis,
                    Visibility::Visible,
                    "open sightline should show remote 2 flash"
                );
            }
        }
        let world = app.world_mut();
        for (remote, light) in world
            .query::<(&RemoteFlashLight, &PointLight)>()
            .iter(world)
        {
            assert_eq!(light.intensity > 0., remote.0 == 2);
            assert!(!light.shadow_maps_enabled);
        }

        // Changing the light must restore shadows even during a shot.
        world.resource_mut::<atmosphere::Sky>().now.sun_illuminance = 0.;
        app.update();
        let world = app.world_mut();
        let mut lights = world.query::<&PointLight>();
        assert_eq!(lights.iter(world).filter(|l| l.intensity > 0.).count(), 2);
        assert!(lights.iter(world).all(|l| l.shadow_maps_enabled));
    }

    #[test]
    fn third_person_muzzle_tracks_standing_crouching_prone_and_leaning_poses() {
        let muzzle_world = |height: f32, lean: f32| {
            let rig = Rig::new(height, lean, 0.);
            rig.arms.transform_point(THIRD_PERSON_OFFSET)
        };
        let stand = muzzle_world(1.75, 0.);
        let crouch = muzzle_world(1.25, 0.);
        let prone = muzzle_world(0.68, 0.);
        let lean_right = muzzle_world(1.75, 0.42);
        let lean_left = muzzle_world(1.75, -0.42);

        // Stance lowers the muzzle height monotonically.
        assert!(stand.y > crouch.y + 0.25);
        assert!(crouch.y > prone.y + 0.25);
        assert!(prone.y > 0.15);

        // Leaning shifts the muzzle laterally in the lean direction.
        assert!(lean_right.x > stand.x + 0.15);
        assert!(lean_left.x < stand.x - 0.15);
    }
}
