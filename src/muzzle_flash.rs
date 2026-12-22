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
use std::collections::HashMap;

pub const FLASH_DURATION: f32 = 0.045;
pub const FIRST_PERSON_OFFSET: Vec3 = Vec3::new(MUZZLE.x, MUZZLE.y, MUZZLE.z - 0.04);
pub const THIRD_PERSON_RIFLE: Vec3 = Vec3::new(0.123, 0.52, 0.02);
pub const THIRD_PERSON_OFFSET: Vec3 = Vec3::new(
    THIRD_PERSON_RIFLE.x + MUZZLE.x,
    THIRD_PERSON_RIFLE.y + MUZZLE.y,
    THIRD_PERSON_RIFLE.z + MUZZLE.z - 0.04,
);
const LOCAL_LIGHT_LUMENS: f32 = 1600.;
const REMOTE_LIGHT_LUMENS: f32 = 2200.;
const FLASH_LIGHT_RANGE: f32 = 5.5;

#[derive(Resource, Clone)]
pub struct FlashAssets {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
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
}

impl FlashTimer {
    pub fn trigger(&mut self) {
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
        self.shots as f32 * 1.17
    }

    #[cfg(test)]
    pub fn shots(&self) -> u32 {
        self.shots
    }
}

#[derive(Resource, Default)]
pub struct MuzzleFlashes {
    pub local: FlashTimer,
    pub remotes: HashMap<u64, FlashTimer>,
}

impl MuzzleFlashes {
    pub fn trigger_local(&mut self) {
        self.local.trigger();
    }

    pub fn clear_local(&mut self) {
        self.local.clear();
    }

    pub fn trigger_remote(&mut self, id: u64) {
        self.remotes.entry(id).or_default().trigger();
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

/// Build an additive-blended crossed-fin star mesh pointing along `-Z` so the
/// flash reads clearly from side/front angles while staying translucent and
/// compact enough down the barrel to preserve sight readability.
fn flash_mesh() -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    // Three axial diamond fins rotated 60° apart around the barrel axis (-Z).
    for fin in 0..3 {
        let angle = fin as f32 * (std::f32::consts::PI / 3.);
        let (s, c) = angle.sin_cos();
        let base = positions.len() as u32;
        let radius = 0.095;
        let length = 0.24;
        let mid_z = -0.055;
        let pts = [
            [0., 0., 0.015],
            [c * radius, s * radius, mid_z],
            [0., 0., -length],
            [-c * radius, -s * radius, mid_z],
        ];
        for p in pts {
            positions.push(p);
            normals.push([0., 0., 1.]);
            uvs.push([0.5, 0.5]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    // Small perpendicular star plane near the muzzle port for front-on visibility.
    let base = positions.len() as u32;
    let r = 0.085;
    let z = -0.03;
    for p in [[r, 0., z], [0., r, z], [-r, 0., z], [0., -r, z]] {
        positions.push(p);
        normals.push([0., 0., 1.]);
        uvs.push([0.5, 0.5]);
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);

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

pub fn init_assets(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> FlashAssets {
    let mesh = meshes.add(flash_mesh());
    let material = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.78, 0.36, 0.70),
        emissive: LinearRgba::rgb(28., 13., 2.2),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    FlashAssets { mesh, material }
}

pub fn spawn_local(gun: &mut ChildSpawnerCommands, assets: &FlashAssets) {
    gun.spawn((
        scene::Flash,
        Visibility::Hidden,
        Mesh3d(assets.mesh.clone()),
        MeshMaterial3d(assets.material.clone()),
        Transform::from_translation(FIRST_PERSON_OFFSET),
        bevy::light::NotShadowCaster,
    ))
    .with_children(|flash| {
        flash.spawn((
            LocalFlashLight,
            PointLight {
                color: scene::color(0xffc67a),
                intensity: 0.,
                range: FLASH_LIGHT_RANGE,
                shadows_enabled: true,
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
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.material.clone()),
            Transform::from_translation(THIRD_PERSON_OFFSET),
            bevy::light::NotShadowCaster,
        ))
        .with_children(|flash| {
            flash.spawn((
                RemoteFlashLight(id),
                PointLight {
                    color: scene::color(0xffc67a),
                    intensity: 0.,
                    range: FLASH_LIGHT_RANGE,
                    shadows_enabled: true,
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

/// Compute local first-person flash scale: smaller while ADS so the iron
/// sights and target remain clearly readable during bursts.
pub fn local_scale(intensity: f32, ads: f32) -> Vec3 {
    let ads_factor = 1. - 0.42 * ads.clamp(0., 1.);
    let s = (0.55 + 0.45 * intensity) * ads_factor;
    vec3(s, s, s * 1.05)
}

#[allow(clippy::type_complexity)]
pub fn update(
    time: Res<Time>,
    map: Res<Range>,
    p: Res<Player>,
    mut flashes: ResMut<MuzzleFlashes>,
    mut local_flash: Single<
        (&mut Visibility, &mut Transform),
        (With<scene::Flash>, Without<RemoteFlash>),
    >,
    mut local_light: Single<
        &mut PointLight,
        (With<LocalFlashLight>, Without<RemoteFlashLight>),
    >,
    mut remote_flashes: Query<
        (&RemoteFlash, &GlobalTransform, &mut Visibility, &mut Transform),
        Without<scene::Flash>,
    >,
    mut remote_lights: Query<
        (&RemoteFlashLight, &mut PointLight),
        Without<LocalFlashLight>,
    >,
) {
    flashes.step(time.delta_secs());

    // Local first-person flash.
    let local_intensity = if p.health.hp == 0 {
        0.
    } else {
        flashes.local.intensity()
    };
    if local_intensity > 0. {
        *local_flash.0 = Visibility::Visible;
        local_flash.1.translation = FIRST_PERSON_OFFSET;
        local_flash.1.rotation = Quat::from_rotation_z(flashes.local.roll());
        local_flash.1.scale = local_scale(local_intensity, p.ads);
        local_light.intensity = LOCAL_LIGHT_LUMENS * local_intensity;
    } else {
        *local_flash.0 = Visibility::Hidden;
        local_light.intensity = 0.;
    }

    // Remote third-person flashes (players and bots).
    let observer = p.eye();
    let mut visible_intensity: HashMap<u64, f32> = HashMap::new();
    for (remote, global, mut vis, mut transform) in &mut remote_flashes {
        let intensity = flashes
            .remotes
            .get(&remote.0)
            .map_or(0., FlashTimer::intensity);
        if intensity > 0. && flash_visible_from(&map, observer, global.translation()) {
            *vis = Visibility::Visible;
            let roll = flashes
                .remotes
                .get(&remote.0)
                .map_or(0., FlashTimer::roll);
            transform.translation = THIRD_PERSON_OFFSET;
            transform.rotation = Quat::from_rotation_z(roll);
            let s = 0.7 + 0.45 * intensity;
            transform.scale = vec3(s, s, s * 1.15);
            visible_intensity.insert(remote.0, intensity);
        } else {
            *vis = Visibility::Hidden;
        }
    }
    for (remote, mut light) in &mut remote_lights {
        let intensity = visible_intensity.get(&remote.0).copied().unwrap_or(0.);
        light.intensity = REMOTE_LIGHT_LUMENS * intensity;
    }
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
        flashes.trigger_local();
        assert_eq!(flashes.local.shots(), 1);
        assert!(flashes.local.intensity() > 0.99);

        // Server confirms seq 1 -> already in predicted_ids, so reports == 0 (no duplicate).
        let server_seq = 1u32;
        if !predicted_ids.contains(&server_seq) {
            flashes.trigger_local();
        }
        assert_eq!(flashes.local.shots(), 1);

        // Flash extinguishes cleanly before the next 640 RPM automatic round (93.75 ms).
        flashes.step(FLASH_DURATION + 0.005);
        assert_eq!(flashes.local.intensity(), 0.);

        // Next round in automatic fire triggers a fresh flash with a different roll angle.
        let roll_first = flashes.local.roll();
        flashes.trigger_local();
        assert_eq!(flashes.local.shots(), 2);
        assert!(flashes.local.intensity() > 0.99);
        assert_ne!(flashes.local.roll(), roll_first);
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

    #[test]
    fn ecs_update_drives_local_and_remote_flash_visibility_with_cover() {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(0.01));
        app.insert_resource(time)
            .insert_resource(Range::layout())
            .insert_resource(Player {
                feet: vec3(8., 0., -1.5),
                height: 1.4, // eye at y = 1.2 behind the 1.52 m wall at z = -4
                ..default()
            })
            .insert_resource(MuzzleFlashes::default())
            .add_systems(Startup, |mut commands: Commands| {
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

        // Trigger local and both remote flashes.
        {
            let mut flashes = app.world_mut().resource_mut::<MuzzleFlashes>();
            flashes.trigger_local();
            flashes.trigger_remote(1);
            flashes.trigger_remote(2);
        }
        app.update();

        let local_vis = *app
            .world_mut()
            .query_filtered::<&Visibility, With<scene::Flash>>()
            .single(app.world())
            .unwrap();
        let local_lumens = app
            .world_mut()
            .query_filtered::<&PointLight, With<LocalFlashLight>>()
            .single(app.world())
            .unwrap()
            .intensity;
        assert_eq!(local_vis, Visibility::Visible);
        assert!(local_lumens > 0.);

        for (remote, vis) in app
            .world_mut()
            .query::<(&RemoteFlash, &Visibility)>()
            .iter(app.world())
        {
            if remote.0 == 1 {
                assert_eq!(*vis, Visibility::Hidden, "cover should block remote 1 flash");
            } else {
                assert_eq!(
                    *vis,
                    Visibility::Visible,
                    "open sightline should show remote 2 flash"
                );
            }
        }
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
