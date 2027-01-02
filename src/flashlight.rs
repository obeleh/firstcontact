//! The flashlight clamped to the assault rifles' handguard. L switches it on
//! and off, and the wheel sets how wide it shines while it is on.
//!
//! The beam starts at the lamp's lens and meets the aim where it lands. The
//! server passes on who has theirs lit, so everyone sees the lamp and its light; how wide a beam is set stays with its owner.
use super::{
    killcam, muzzle_flash, night_vision,
    rifle_models::{self, Look, Owner, Tone},
    scene, watch,
};
use crate::sim::{Player, Range};
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

/// Half the beam's angle, in degrees, at its narrowest and widest.
const NARROW: f32 = 4.;
const WIDE: f32 = 38.;
/// How much one notch of the wheel widens the beam.
const NOTCH: f32 = 1.18;
/// The beam a player starts with, and the one shown for everyone else.
const SPREAD: f32 = 15.;
/// The lens in the rifle's frame, ahead of the support hand on the right.
const LENS: Vec3 = vec3(0.051, -0.047, -0.700);
/// Metres ahead at which the beam crosses the line of sight: where the aim
/// lands, within these limits.
const CONVERGE: (f32, f32) = (1.5, 25.);
/// How far beside the aim the beam lands, as a share of the distance: a
/// quarter of a degree, too little to see.
const MISS: f32 = 0.004;
/// Metres the light carries.
const REACH: f32 = 55.;
/// Lumens, by Bevy's measure over the whole sphere, at [`SPREAD`].
const LUMENS: f32 = 55_000_000.;
/// Light reflected from closer than this dims the lamp, as an eye would
/// adapt, so a wall at arm's length does not turn white.
const DAZZLE: f32 = 9.;
/// A night vision tube already amplifies what the lamp shows.
const NIGHT_VISION: f32 = 0.12;
/// Other soldiers' beams drawn at once, the nearest first. Each one draws
/// a shadow map, so that no light passes through a wall.
const BEAMS: usize = 4;

/// The layer of the unseen body that casts the player's shadow. Their own
/// lamp stays on the world's layer, or that body's rifle and hands, which it
/// shines past, would stand in the beam.
const BODY: usize = 1;

pub fn own_body() -> RenderLayers {
    RenderLayers::layer(BODY)
}

/// Lets every other light, such as the sun, cast the player's shadow.
#[allow(clippy::type_complexity)]
pub fn light_body(
    mut commands: Commands,
    lights: Query<
        Entity,
        (
            Or<(Added<DirectionalLight>, Added<PointLight>, Added<SpotLight>)>,
            Without<OwnBeam>,
            Without<RenderLayers>,
        ),
    >,
) {
    for light in &lights {
        commands
            .entity(light)
            .insert(RenderLayers::from_layers(&[0, BODY]));
    }
}

/// The player's own lamp.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Flashlight {
    pub on: bool,
    /// Half the beam's angle in degrees.
    pub spread: f32,
}

impl Default for Flashlight {
    fn default() -> Self {
        Self {
            on: false,
            spread: SPREAD,
        }
    }
}

impl Flashlight {
    /// Turns the lens by one notch of the wheel; rolling it up (a negative
    /// step) widens the beam.
    pub fn step(&mut self, step: i8) {
        self.spread = (self.spread * NOTCH.powi(-i32::from(step))).clamp(NARROW, WIDE);
    }
}

/// The remote soldiers whose lamp is lit, from their poses.
#[derive(Resource, Default)]
pub struct Lit(pub std::collections::HashSet<u64>);

/// The lamp on a soldier's rifle. A third-person rifle is not scaled to its
/// barrel, so nor is the lamp.
#[derive(Component, Clone, Copy, Debug)]
#[require(Transform, Visibility)]
pub struct Lamp(pub Owner);

#[derive(Component, Clone, Copy)]
pub struct Lens(Owner);

/// The light of the player's lamp, or of the soldier the view looks through.
#[derive(Component)]
pub struct OwnBeam;

#[derive(Component)]
pub struct OtherBeam;

/// The lamp's meshes and finishes, shared by every rifle.
#[derive(Resource)]
pub struct Model {
    body: Vec<(Handle<Mesh>, Handle<StandardMaterial>)>,
    lens: Handle<Mesh>,
    dark: Handle<StandardMaterial>,
    bright: Handle<StandardMaterial>,
}

impl FromWorld for Model {
    fn from_world(world: &mut World) -> Self {
        let parts = rifle_models::flashlight(LENS);
        world.resource_scope(|world, mut meshes: Mut<Assets<Mesh>>| {
            let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
            Self {
                body: parts
                    .into_iter()
                    .map(|(tone, mesh)| {
                        let finish = rifle_models::material(tone);
                        (meshes.add(mesh), materials.add(finish))
                    })
                    .collect(),
                lens: meshes.add(Circle::new(0.0125).mesh().resolution(28)),
                dark: materials.add(rifle_models::material(Tone::OliveLens)),
                bright: materials.add(StandardMaterial {
                    base_color: Color::WHITE,
                    emissive: LinearRgba::rgb(16., 15., 13.),
                    emissive_exposure_weight: 0.,
                    ..default()
                }),
            }
        })
    }
}

/// Builds the lamp on each new rifle.
pub fn attach(
    mut commands: Commands,
    lamps: Query<(Entity, &Lamp), Added<Lamp>>,
    model: Res<Model>,
) {
    for (entity, lamp) in &lamps {
        commands.entity(entity).with_children(|rifle| {
            for (mesh, material) in &model.body {
                rifle.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(material.clone())));
            }
            rifle.spawn((
                Lens(lamp.0),
                Mesh3d(model.lens.clone()),
                MeshMaterial3d(model.dark.clone()),
                // The disc faces +Z; the lamp shines along -Z.
                Transform::from_translation(LENS)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
                bevy::light::NotShadowCaster,
            ));
        });
    }
}

fn beam() -> SpotLight {
    SpotLight {
        color: scene::color(0xfff1dc),
        intensity: 0.,
        range: REACH,
        // The barrel beside the lens would throw a shadow over the view.
        shadow_map_near_z: 0.15,
        ..default()
    }
}

/// Gives the camera its own beam, and the world the ones others carry.
pub fn mount(mut commands: Commands, cameras: Query<Entity, Added<Camera3d>>) {
    for camera in &cameras {
        commands
            .entity(camera)
            .with_child((OwnBeam, beam(), Visibility::Hidden));
        for _ in 0..BEAMS {
            commands.spawn((OtherBeam, beam(), Visibility::Hidden));
        }
    }
}

/// Lumens for a beam `spread` degrees wide that lands `distance` metres
/// away. A narrow beam gathers the same light into a brighter spot.
fn lumens(spread: f32, distance: f32) -> f32 {
    let cap = |degrees: f32| 1. - degrees.to_radians().cos();
    let gather = (cap(SPREAD) / cap(spread)).powf(0.6).clamp(0.3, 3.);
    let near = (distance / DAZZLE).clamp(0.12, 1.).powf(1.6);
    LUMENS * gather * near
}

fn shine(light: &mut SpotLight, spread: f32, lumens: f32) {
    light.outer_angle = spread.to_radians();
    // A bright middle with a soft edge.
    light.inner_angle = light.outer_angle * 0.45;
    light.intensity = lumens;
    light.shadow_maps_enabled = true;
}

/// The lamp at `lens`, in the camera's frame, pointed where the aim lands
/// `meet` metres ahead.
fn aim(lens: Vec3, meet: f32) -> Transform {
    // Pass beside the line of sight, not through it. Bevy sorts lights into
    // cells of the view and drops a spot light from a cell whose centre lies
    // on its axis, to within rounding. The middle cells are centred on the
    // line of sight, so meeting it there left a dark hole at the crosshair.
    let aside = vec3(lens.y, -lens.x, 0.).normalize_or(Vec3::X) * MISS * meet;
    Transform::from_translation(lens).looking_at(aside + Vec3::NEG_Z * meet, Vec3::Y)
}

/// How far a beam from `at` along `dir` reaches before it lands.
fn throw(map: &Range, at: Vec3, dir: Dir3) -> f32 {
    map.ray(at, *dir, REACH)
        .map_or(REACH, |hit| hit.point.distance(at))
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    time: Res<Time>,
    map: Res<Range>,
    p: Res<Player>,
    torch: Res<Flashlight>,
    lit: Res<Lit>,
    model: Res<Model>,
    (nvg, watch, killcam): (
        Res<night_vision::NightVision>,
        Res<watch::Watch>,
        Res<killcam::Killcam>,
    ),
    camera: Single<&Transform, With<Camera3d>>,
    rifle: Single<&Transform, (With<scene::Rifle>, Without<Camera3d>)>,
    mut own: Single<
        (&mut SpotLight, &mut Transform, &mut Visibility),
        (With<OwnBeam>, Without<Camera3d>, Without<scene::Rifle>),
    >,
    mut others: Query<
        (&mut SpotLight, &mut Transform, &mut Visibility),
        (
            With<OtherBeam>,
            Without<OwnBeam>,
            Without<Camera3d>,
            Without<scene::Rifle>,
        ),
    >,
    mut lenses: Query<(
        &Lens,
        &GlobalTransform,
        &InheritedVisibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    mut eased: Local<Option<(f32, f32)>>,
) {
    let gain = if nvg.enabled { NIGHT_VISION } else { 1. };
    // Through a recorded soldier's eyes the lamp is theirs.
    let on = if watch.open {
        watch.view_weapon().is_some_and(|(_, held)| held.torch)
    } else if let Some((_, killer)) = killcam.view_weapon() {
        killer.torch
    } else {
        // A demo's free camera leaves the lamp with the soldier.
        watch.loose.is_none() && torch.on && p.can_light()
    };
    let ahead = throw(&map, camera.translation, camera.forward()).clamp(CONVERGE.0, CONVERGE.1);
    let (now, meet) = eased.get_or_insert((torch.spread, ahead));
    let follow = 1. - (-time.delta_secs() / 0.06).exp();
    *now += (torch.spread - *now) * follow;
    *meet += (ahead - *meet) * follow;
    let (light, pose, visible) = &mut *own;
    visible.set_if_neq(if on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if on {
        let eye = camera.translation;
        let mut lens = rifle.transform_point(LENS);
        // Keep the lamp on this side of a wall the barrel pokes through.
        let reach = camera.rotation * lens;
        if let Some(hit) = map.ray(eye, reach.normalize(), reach.length() + 0.05) {
            lens *= ((eye.distance(hit.point) - 0.05) / reach.length()).clamp(0.1, 1.);
        }
        // The lamp swings with the rifle through a reload.
        let aim = aim(lens, *meet);
        **pose = Transform {
            rotation: rifle.rotation * aim.rotation,
            ..aim
        };
        let world = camera.mul_transform(**pose);
        let distance = throw(&map, world.translation, world.forward());
        shine(light, *now, lumens(*now, distance) * gain);
    }

    let mut shining = vec![];
    for (lens, pose, visible, mut material) in &mut lenses {
        let on = match lens.0 {
            Owner::Local => on,
            Owner::Remote(id) => lit.0.contains(&id) && visible.get(),
            Owner::Fixed => false,
        };
        let wanted = if on { &model.bright } else { &model.dark };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
        if on && matches!(lens.0, Owner::Remote(_)) {
            let (_, rotation, at) = pose.to_scale_rotation_translation();
            // Undo the half turn that faces the glass outward.
            let rotation = rotation * Quat::from_rotation_y(std::f32::consts::PI);
            shining.push(Transform::from_translation(at).with_rotation(rotation));
        }
    }
    let from = camera.translation;
    shining.sort_by(|a, b| {
        a.translation
            .distance_squared(from)
            .total_cmp(&b.translation.distance_squared(from))
    });
    let mut shining = shining.into_iter();
    for (mut light, mut pose, mut visible) in &mut others {
        if let Some(lamp) = shining.next() {
            let distance = throw(&map, lamp.translation, lamp.forward());
            shine(&mut light, SPREAD, lumens(SPREAD, distance) * gain);
            *pose = lamp;
            visible.set_if_neq(Visibility::Inherited);
        } else {
            visible.set_if_neq(Visibility::Hidden);
        }
    }
}

/// Whether a rifle that looks like this takes the lamp.
pub fn fits(look: Look) -> bool {
    look.rifle().takes_light()
}

// Muzzle flash and lamp share the third-person rifle's place.
pub const THIRD_PERSON: Vec3 = muzzle_flash::THIRD_PERSON_RIFLE;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{RifleVariant, UnitRole, WeaponSlot};

    #[test]
    fn the_wheel_widens_and_narrows_the_beam_within_its_limits() {
        let mut torch = Flashlight::default();
        torch.step(-1);
        assert!(torch.spread > SPREAD, "rolling up widens it");
        torch.step(1);
        assert!((torch.spread - SPREAD).abs() < 1e-3);
        for _ in 0..40 {
            torch.step(1);
        }
        assert_eq!(torch.spread, NARROW);
        for _ in 0..40 {
            torch.step(-1);
        }
        assert_eq!(torch.spread, WIDE);
        assert!(!torch.on, "the wheel does not switch it on");
    }

    #[test]
    fn every_rifleman_weapon_takes_the_lamp_and_no_sniper_rifle_does() {
        for &rifle in UnitRole::Rifleman.rifles() {
            assert!(rifle.takes_light(), "{rifle:?}");
        }
        for rifle in [RifleVariant::SniperBolt, RifleVariant::SniperHeavy] {
            assert!(!rifle.takes_light(), "{rifle:?}");
        }
        let mut p = Player::default();
        assert!(p.can_light());
        p.slot = WeaponSlot::Binoculars;
        assert!(!p.can_light(), "the rifle is put away");
        p.slot = WeaponSlot::Rifle;
        p.health.hp = 0;
        assert!(!p.can_light());
    }

    #[test]
    fn the_beam_lands_at_the_crosshair_without_crossing_the_line_of_sight() {
        for lens in [LENS, vec3(0.2, -0.25, -0.9), vec3(0., -0.05, -0.7)] {
            for meet in [CONVERGE.0, 4., 9.2, CONVERGE.1] {
                let beam = aim(lens, meet);
                let forward = *beam.forward();
                let landed = lens + forward * ((-meet - lens.z) / forward.z);
                let off = landed.angle_between(Vec3::NEG_Z).to_degrees();
                assert!(off < 0.3, "{off} degrees from the eye at {meet} m");
                for step in 0..2000 {
                    let ahead = 1. + step as f32 * 0.02;
                    let to = vec3(0., 0., -ahead) - lens;
                    let beside = to.reject_from(*beam.forward()).length();
                    assert!(beside > 0.002 * ahead.min(meet), "{beside} at {ahead} m");
                }
            }
        }
    }

    #[test]
    fn the_players_unseen_body_blocks_every_light_but_their_own_lamp() {
        let mut app = App::new();
        app.add_systems(Update, light_body);
        let world = app.world_mut();
        let sun = world.spawn(DirectionalLight::default()).id();
        let lamp = world.spawn(PointLight::default()).id();
        let other = world.spawn((OtherBeam, beam())).id();
        let own = world.spawn((OwnBeam, beam())).id();
        app.update();
        let layers = |light| {
            let layers = app.world().get::<RenderLayers>(light);
            layers.cloned().unwrap_or_default()
        };
        for light in [sun, lamp, other] {
            assert!(layers(light).intersects(&own_body()));
        }
        assert!(!layers(own).intersects(&own_body()));
        for light in [sun, lamp, other, own] {
            assert!(
                layers(light).intersects(&RenderLayers::default()),
                "the world"
            );
        }
    }

    #[test]
    fn a_narrow_beam_is_brighter_and_a_near_wall_dims_it() {
        assert!(lumens(NARROW, 30.) > lumens(SPREAD, 30.));
        assert!(lumens(SPREAD, 30.) > lumens(WIDE, 30.));
        assert!(lumens(SPREAD, 1.) < 0.1 * lumens(SPREAD, 30.));
    }

    #[test]
    fn the_lamp_stays_clear_of_the_sights_and_the_muzzle() {
        const {
            assert!(LENS.y + 0.02 < 0., "below the sight line");
            assert!(LENS.z > crate::sim::MUZZLE.z, "behind the muzzle");
        }
    }
}
