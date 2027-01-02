//! Frag grenades, their explosions, smoke clouds and motion sensors as the
//! player sees them.
use super::{atmosphere::Sky, scene::Detail};
use crate::sim::{Opening, Range, SENSOR_HEIGHT, Smoke, smoke_fill::Cloud};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Grenades to draw this frame, explosions not yet shown, and the smoke
/// clouds hanging in the air.
#[derive(Resource, Default)]
pub struct Grenades {
    pub live: Vec<Vec3>,
    /// Which of `live` are smoke grenades, drawn as canisters (#777). Empty
    /// where only positions are known, as in replays: those draw as frags.
    pub smoking: Vec<bool>,
    pub blasts: Vec<Vec3>,
    /// Rocket launches whose flash and backblast are not yet shown.
    pub launches: Vec<crate::sim::rocket::Launch>,
    /// Smoke left along rockets' paths since the last frame.
    pub trail: Vec<Vec3>,
    /// Rocket warheads going off: more fire on top of a blast.
    pub warheads: Vec<Vec3>,
    /// Rounds that struck soil or gravel since the last frame.
    pub kicks: Vec<Kick>,
    pub smokes: Vec<Smoke>,
    /// Centres of the motion sensors set down nearby (#209).
    pub sensors: Vec<Vec3>,
    /// The simulation clock, which times the sensors' blink.
    pub clock: f32,
}

/// The dust a round throws up where it strikes soil or gravel: a small
/// cloud that shows, through a scope, where the shot landed.
#[derive(Clone, Copy, Debug)]
pub struct Kick {
    pub at: Vec3,
    pub normal: Vec3,
    pub color: Color,
}

/// How long a round's dust hangs before it settles.
const KICK_LIFE: f32 = 1.8;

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
    /// The parts of a live frag and smoke grenade (#777).
    frag_model: Vec<Part>,
    smoke_model: Vec<Part>,
    shard: Handle<Mesh>,
    /// The same cloud in finer cells, to tear holes into.
    billows: Vec<f32>,
    blast_cloud: Handle<Image>,
    smoke_card: Handle<Mesh>,
    smoke_texture: Handle<Image>,
    blast_texture: Handle<Image>,
    grit_texture: Handle<Image>,
    casing: Handle<Mesh>,
    led: Handle<Mesh>,
    glow: Handle<StandardMaterial>,
}

/// One mesh of a grenade model, placed in the grenade's frame.
type Part = (Handle<Mesh>, Transform, Handle<StandardMaterial>);

/// A live grenade as drawn: which kind it is, where the simulation last put
/// it, and how far it has rolled about its long axis.
#[derive(Component)]
pub struct Body {
    smoke: bool,
    last: Vec3,
    heading: f32,
    spin: f32,
}

/// What a grenade part is made of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Finish {
    /// The painted steel shell: olive on a frag, grey-green on a canister.
    Shell,
    /// The bare steel fuse, spoon, pin and ring.
    Steel,
    /// The coloured band: yellow on a frag, the smoke's colour on a canister.
    Band,
    /// The emission holes in a canister's lid.
    Hole,
}

/// The radius each model rolls on, lying on its side.
const FRAG_BODY: f32 = 0.032;
const CANISTER: f32 = 0.03;

/// A strip of sheet steel from `a` to `b`, both `(y, z)` in the grenade's
/// frame, `width` across X: the safety lever's bends.
fn strip(a: Vec2, b: Vec2, width: f32) -> (Mesh, Transform, Finish) {
    let run = b - a;
    let mid = (a + b) / 2.;
    (
        Cuboid::new(width, run.length(), 0.0022).into(),
        Transform::from_xyz(0., mid.x, mid.y)
            .with_rotation(Quat::from_rotation_x(run.y.atan2(run.x))),
        Finish::Steel,
    )
}

const FRAG_PIN: f32 = 0.05;
const SMOKE_PIN: f32 = 0.07;
const RING_X: f32 = 0.026;
const PIN_PARTS: usize = 2;

/// The pin through the fuse at height `y`, and its pull ring off to +X.
fn pin_and_ring(y: f32) -> [(Mesh, Transform, Finish); PIN_PARTS] {
    let across = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let upright = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    [
        (
            Cylinder::new(0.0012, 0.03).into(),
            Transform::from_xyz(0.002, y, 0.).with_rotation(across),
            Finish::Steel,
        ),
        (
            Torus::new(0.0083, 0.0107).into(),
            Transform::from_xyz(RING_X, y, 0.).with_rotation(upright),
            Finish::Steel,
        ),
    ]
}

/// A fragmentation grenade, fuse up (+Y), its body centred on the origin:
/// a ribbed steel egg with a yellow band round the fuse well, a fuse and
/// striker housing, the safety lever curving down the +Z side over the
/// body, and the pin and pull ring.
fn frag_parts() -> Vec<(Mesh, Transform, Finish)> {
    use Finish::*;
    let ring = |major: f32, minor: f32, y: f32, finish| {
        (
            Mesh::from(Torus::new(major - minor, major + minor)),
            Transform::from_xyz(0., y, 0.),
            finish,
        )
    };
    let mut parts = vec![(
        Sphere::new(FRAG_BODY).mesh().uv(32, 18),
        Transform::from_scale(vec3(1., 1.08, 1.)),
        Shell,
    )];
    // Pressed seams ring the body, the way cast and welded shells show.
    for (y, major) in [(-0.016, 0.0281), (0., FRAG_BODY), (0.016, 0.0281)] {
        parts.push(ring(major, 0.0011, y, Shell));
    }
    parts.push((
        Cylinder::new(0.0115, 0.008).into(),
        Transform::from_xyz(0., 0.036, 0.),
        Shell,
    ));
    parts.push(ring(0.0124, 0.0017, 0.035, Band));
    parts.push((
        Cylinder::new(0.0102, 0.02).into(),
        Transform::from_xyz(0., 0.048, 0.),
        Steel,
    ));
    parts.push((
        Cylinder::new(0.0085, 0.007).into(),
        Transform::from_xyz(0., 0.0615, 0.),
        Steel,
    ));
    // The lever: a tab over the fuse, a drop down its side, then curving
    // round the body.
    parts.push(strip(vec2(0.0655, -0.002), vec2(0.0655, 0.02), 0.011));
    parts.push(strip(vec2(0.0655, 0.02), vec2(0.0264, 0.0222), 0.011));
    let arc = |degrees: f32| {
        let a = degrees.to_radians();
        vec2(0.0345 * 1.08 * a.cos(), 0.0345 * a.sin())
    };
    for k in 0..5 {
        let (from, to) = (40. + 18. * k as f32, 58. + 18. * k as f32);
        parts.push(strip(arc(from), arc(to), 0.011 - 0.0008 * k as f32));
    }
    parts.extend(pin_and_ring(FRAG_PIN));
    parts
}

/// A smoke grenade, fuse up (+Y), centred on the origin: a sheet-steel
/// canister with rolled rims, a band in the smoke's colour, four emission
/// holes in the lid, the fuse, a straight lever down the +Z side, and the
/// pin and pull ring.
fn smoke_parts() -> Vec<(Mesh, Transform, Finish)> {
    use Finish::*;
    let at = |y: f32| Transform::from_xyz(0., y, 0.);
    let mut parts = vec![
        (Cylinder::new(CANISTER, 0.11).into(), at(0.), Shell),
        (
            Cylinder::new(CANISTER + 0.0003, 0.014).into(),
            at(0.044),
            Band,
        ),
        (Cylinder::new(0.026, 0.003).into(), at(0.0565), Steel),
        (Cylinder::new(0.009, 0.018).into(), at(0.067), Steel),
        (Cylinder::new(0.0075, 0.006).into(), at(0.079), Steel),
    ];
    for y in [-0.055, 0.055] {
        let rim = Torus::new(CANISTER - 0.0016, CANISTER + 0.0016);
        parts.push((rim.into(), at(y), Shell));
    }
    for k in 0..4 {
        let a = (45. + 90. * k as f32).to_radians();
        let hole = Transform::from_xyz(0.017 * a.cos(), 0.0582, 0.017 * a.sin());
        parts.push((Cylinder::new(0.0035, 0.001).into(), hole, Hole));
    }
    parts.push(strip(vec2(0.0835, -0.002), vec2(0.0835, 0.0245), 0.012));
    parts.push(strip(vec2(0.0835, 0.0245), vec2(0.057, 0.0315), 0.012));
    parts.push(strip(vec2(0.057, 0.0315), vec2(-0.03, 0.0315), 0.012));
    parts.extend(pin_and_ring(SMOKE_PIN));
    parts
}

/// Turns a grenade model's parts into meshes and materials, with `shell`
/// and `band` the colours that set the two kinds apart.
fn build(
    parts: Vec<(Mesh, Transform, Finish)>,
    shell: Color,
    band: Color,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) -> Vec<Part> {
    let mut paint = |base_color, perceptual_roughness, metallic| {
        materials.add(StandardMaterial {
            base_color,
            perceptual_roughness,
            metallic,
            ..default()
        })
    };
    let shell = paint(shell, 0.55, 0.25);
    let steel = paint(Color::srgb(0.42, 0.42, 0.39), 0.4, 0.85);
    let band = paint(band, 0.6, 0.1);
    let hole = paint(Color::srgb(0.02, 0.02, 0.02), 0.9, 0.);
    parts
        .into_iter()
        .map(|(mesh, pose, finish)| {
            let material = match finish {
                Finish::Shell => shell.clone(),
                Finish::Steel => steel.clone(),
                Finish::Band => band.clone(),
                Finish::Hole => hole.clone(),
            };
            (meshes.add(mesh), pose, material)
        })
        .collect()
}

/// Where a live grenade's model sits and how it is turned. It lies on its
/// side, so it drops from the simulated ball's centre to its own radius,
/// and turns its long axis across its heading to roll along it.
fn body_pose(pos: Vec3, smoke: bool, heading: f32, spin: f32) -> Transform {
    let radius = if smoke { CANISTER } else { FRAG_BODY };
    Transform::from_translation(pos - Vec3::Y * (crate::sim::FRAG_RADIUS - radius)).with_rotation(
        Quat::from_rotation_y(heading)
            * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
            * Quat::from_rotation_y(spin),
    )
}

/// Farthest a grenade travels between two frames; a body farther from every
/// grenade of its kind has lost its own.
const BODY_REACH: f32 = 4.;

/// Pairs each drawn body, `(last, smoke)`, with a live grenade of its kind
/// within [`BODY_REACH`], closest pairs first, so each body keeps following
/// its own grenade when others go off or are thrown. A body left unpaired
/// has lost its grenade.
fn pair_bodies(bodies: &[(Vec3, bool)], wanted: &[(Vec3, bool)]) -> Vec<Option<usize>> {
    let mut near = vec![];
    for (b, &(last, smoke)) in bodies.iter().enumerate() {
        for (i, &(pos, kind)) in wanted.iter().enumerate() {
            let d = pos.distance(last);
            if kind == smoke && d < BODY_REACH {
                near.push((d, b, i));
            }
        }
    }
    near.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut pairs = vec![None; bodies.len()];
    let mut taken = vec![false; wanted.len()];
    for (_, b, i) in near {
        if pairs[b].is_none() && !taken[i] {
            pairs[b] = Some(i);
            taken[i] = true;
        }
    }
    pairs
}

impl Body {
    /// Follows the simulation to `pos`: heads where it travels and turns
    /// one radian for each radius it covers, so it rolls without sliding.
    fn follow(&mut self, pos: Vec3) -> Transform {
        let moved = pos - self.last;
        let flat = vec2(moved.x, moved.z);
        if flat.length() > 1e-4 {
            self.heading = (-flat.x).atan2(-flat.y);
        }
        let radius = if self.smoke { CANISTER } else { FRAG_BODY };
        self.spin = (self.spin + moved.length() / radius) % std::f32::consts::TAU;
        self.last = pos;
        body_pose(pos, self.smoke, self.heading, self.spin)
    }
}

/// Only allocate a held model while needed. It has no projectile Body,
/// so a flying grenade never follows its thrower's hand.
#[derive(Component)]
pub(super) struct RemoteGrip {
    id: u64,
    held: Option<(bool, Entity, Entity)>,
}

impl RemoteGrip {
    pub(super) fn new(id: u64) -> Self {
        Self { id, held: None }
    }
}

fn parts(looks: &Looks, smoke: bool) -> &[Part] {
    if smoke {
        &looks.smoke_model
    } else {
        &looks.frag_model
    }
}

fn model(parent: &mut ChildSpawnerCommands, parts: &[Part]) {
    for (mesh, pose, material) in parts {
        parent.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            *pose,
        ));
    }
}

// The hand joint is the grasp centre. Seat the shell inside the curled
// fingers and turn the fuse up along the knuckles toward the index.
fn in_glove() -> Transform {
    Transform::from_xyz(-0.032, 0.046, -0.006)
        .with_rotation(Quat::from_rotation_x(0.19) * Quat::from_rotation_z(-0.10))
}

// Turn the ring toward the support hand. Only the held model uses
// this frame. Live bodies keep their own pose and projectile clock.
fn held_pose(smoke: bool) -> Transform {
    let mut at = in_glove();
    at.rotation *= Quat::from_rotation_y(std::f32::consts::PI);
    if smoke {
        // Hold both fuses at the height of the hooked index.
        at.translation -= at.rotation * Vec3::Y * (SMOKE_PIN - FRAG_PIN);
    }
    at
}

fn extraction(pull: f32) -> Transform {
    Transform::from_xyz(0.09 * pull, 0., 0.)
}

pub(super) fn ring_in_glove(pull: f32) -> Vec3 {
    (held_pose(false) * extraction(pull)).transform_point(vec3(RING_X, FRAG_PIN, 0.))
}

pub(super) fn remote_items(
    mut commands: Commands,
    looks: Res<Looks>,
    actors: Query<&super::kit::Remote>,
    mut grips: Query<(Entity, &mut RemoteGrip)>,
) {
    for (entity, mut grip) in &mut grips {
        let actor = actors.iter().find(|a| a.id() == grip.id && a.alive());
        let kind = actor.and_then(|a| a.grenade_smoke);
        if grip.held.map(|(smoke, ..)| smoke) != kind {
            if let Some((_, old, _)) = grip.held.take() {
                commands.entity(old).despawn();
            }
            if let Some(smoke) = kind {
                // Both models finish with the two pieces from pin_and_ring.
                let all = parts(&looks, smoke);
                let (shell, pin) = all.split_at(all.len() - PIN_PARTS);
                let item = commands
                    .spawn((ChildOf(entity), held_pose(smoke), Visibility::Inherited))
                    .with_children(|g| model(g, shell))
                    .id();
                let ring = commands
                    .spawn((ChildOf(item), Transform::default(), Visibility::Inherited))
                    .with_children(|g| model(g, pin))
                    .id();
                grip.held = Some((smoke, item, ring));
            }
        }
        if let (Some(actor), Some((_, _, ring))) = (actor, grip.held) {
            let pull = actor.pin_pull();
            let visible = if pull < 1. {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            commands.entity(ring).insert((extraction(pull), visible));
        }
    }
}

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
                match item {
                    Held::Grenade => in_glove(),
                    Held::Sensor => Transform::from_xyz(-0.02, 0.045, -0.035),
                },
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

#[derive(Component)]
pub struct Burst {
    age: f32,
    life: f32,
    motion: Motion,
}

enum Motion {
    /// Light and fire, this many metres across at first.
    Flash(f32),
    Scorch,
    Ejecta {
        origin: Vec3,
        extent: Vec3,
    },
    Dust {
        velocity: Vec3,
        variation: f32,
    },
    Plume {
        velocity: Vec3,
        angle: f32,
        drift: Vec3,
        burn: f32,
        width: f32,
    },
    /// A round's dust, thrown off the ground and spreading to `size`
    /// metres across.
    Kick {
        velocity: Vec3,
        size: f32,
        angle: f32,
    },
    Spark(Vec3),
    Fragment(Vec3),
}

/// A smoke grenade's cloud as it was last drawn.
#[derive(Component, Default)]
pub struct SmokeVolume {
    pos: Vec3,
    age: f32,
    /// How far the smoke had spread, and whether it was still leaving the
    /// space it had before.
    spread: (f32, bool),
    pose: Transform,
    dims: UVec3,
    /// The smoke in its box without billows, which changes only while it
    /// spreads.
    smoke: Vec<f32>,
    torn: bool,
}

impl SmokeVolume {
    /// How many samples to draw it with: as close together in a long cloud
    /// as in a round one, or each shows as a band.
    pub fn samples(&self) -> u32 {
        ((self.pose.scale.length() / SAMPLE).ceil() as u32).clamp(16, 64)
    }
    /// Whether the cloud's smoke is on the move.
    fn busy(&self, now: &Cloud) -> bool {
        self.spread != (now.front, now.moving()) || now.moving()
    }
    fn update(&mut self, smoke: &Smoke, now: &Cloud) {
        let (pose, dims) = smoke_box(now);
        if self.smoke.is_empty() || self.busy(now) || self.pose != pose {
            self.smoke = spread(now, &pose, dims);
        }
        (self.pose, self.dims) = (pose, dims);
        self.spread = (now.front, now.moving());
        self.age = smoke.age;
        self.torn = smoke.openings().next().is_some();
    }
    fn cells(&self, smoke: &Smoke, billows: &[f32]) -> Vec<u8> {
        let (pose, dims) = (&self.pose, self.dims);
        let mut cells = billowing(&self.smoke, billows, pose, dims, smoke.age);
        tear(&mut cells, dims, pose, smoke.openings());
        cells
    }
}

const FIRE_LUMENS: f32 = 5_000_000.;

/// Takes away everything a blast, a shot or a rocket left in the scene. A
/// recording jumped to another moment, where it may not have happened yet.
pub fn forget(world: &mut World) {
    use super::{rocket_launcher, shards, wounds};
    type Left = Or<(
        With<Burst>,
        With<BlastCloud>,
        With<shards::Shard>,
        With<rocket_launcher::Body>,
    )>;
    let mut left: Vec<Entity> = world.query_filtered::<Entity, Left>().iter(world).collect();
    // The range's target dummies keep theirs: no recording has them.
    left.extend(
        world
            .query::<(Entity, &wounds::WoundMark)>()
            .iter(world)
            .filter(|(_, mark)| matches!(mark.owner, wounds::WoundOwner::Remote(_)))
            .map(|(entity, _)| entity),
    );
    for entity in left {
        world.despawn(entity);
    }
    *world.resource_mut::<rocket_launcher::Flying>() = default();
    *world.resource_mut::<wounds::WoundQueue>() = default();
    let mut grenades = world.resource_mut::<Grenades>();
    grenades.blasts.clear();
    grenades.launches.clear();
    grenades.trail.clear();
    grenades.warheads.clear();
    grenades.kicks.clear();
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Surface {
    Earth,
    Stone,
    Steel,
    Other,
}

/// Probe just around the detonation, including upright cover for wall hits.
fn surface(map: &Range, pos: Vec3) -> (Surface, Vec3) {
    let hit = [
        Vec3::NEG_Y,
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Z,
        Vec3::NEG_Z,
        Vec3::Y,
    ]
    .into_iter()
    .filter_map(|dir| map.ray(pos - dir * 0.02, dir, 0.38))
    .min_by(|a, b| {
        pos.distance_squared(a.point)
            .total_cmp(&pos.distance_squared(b.point))
    });
    let Some(hit) = hit else {
        return (Surface::Other, Vec3::Y);
    };
    let kind = match hit.name {
        "metal" | "board" | "moving plate" | "rail" | "rail support" | "shutter" => Surface::Steel,
        "dirt" | "ground" | "grass" | "lawn" | "bank" => Surface::Earth,
        "stone" | "brick" | "concrete" | "asphalt" | "gravel" | "cobble" | "wall" | "floor"
        | "stair" | "stucco" => Surface::Stone,
        _ => Surface::Other,
    };
    (kind, hit.normal)
}

fn counts(detail: Detail) -> (usize, usize) {
    match detail {
        Detail::Performance => (12, 4),
        Detail::Balanced | Detail::High => (30, 8),
    }
}

/// A card of the blast texture whose look one [`Burst`] animates.
fn puff(
    materials: &mut Assets<StandardMaterial>,
    looks: &Looks,
    color: Color,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: color,
        base_color_texture: Some(looks.blast_texture.clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    })
}

/// A few cards of dust off the struck face: one dense puff at the hole
/// and lighter ones thrown up and out along the face's normal.
fn kick_dust(
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
    looks: &Looks,
    kick: Kick,
) {
    let normal = kick.normal.normalize_or(Vec3::Y);
    let side = normal.any_orthonormal_vector();
    let seed = kick.at.dot(vec3(73., 53., 97.));
    for i in 0..4 {
        let k = i as f32 / 3.;
        let (sin, cos) = (seed + i as f32 * 2.399_963_1).sin_cos();
        let spread = Quat::from_axis_angle(normal, cos * 3.) * side * (0.15 + 0.35 * k);
        let motion = Motion::Kick {
            velocity: (normal * (1.6 + 1.4 * k) + spread * 1.2) * (0.9 + 0.2 * sin),
            size: 0.28 + 0.14 * (1. - k),
            angle: seed + sin * 3.,
        };
        commands.spawn((
            Burst {
                age: 0.,
                life: KICK_LIFE * (0.75 + 0.25 * (1. - k)),
                motion,
            },
            Mesh3d(looks.smoke_card.clone()),
            MeshMaterial3d(puff(materials, looks, kick.color.with_alpha(0.))),
            Transform::from_translation(kick.at + normal * 0.04).with_scale(Vec3::splat(0.05)),
            bevy::light::NotShadowCaster,
        ));
    }
}

/// The flash and gas of a rocket launch: a long cone of fire and smoke
/// behind the tube, a small puff at the muzzle, and dust off the ground.
fn launch_blast(
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
    looks: &Looks,
    map: &Range,
    detail: Detail,
    launch: crate::sim::rocket::Launch,
) {
    use crate::sim::rocket::{BACKBLAST_ANGLE, VENTURI};
    let back = -launch.dir;
    // The tube lies beside the eye.
    let side = launch.dir.cross(Vec3::Y).normalize_or_zero() * 0.17 - Vec3::Y * 0.08;
    let tail = launch.eye + side + back * VENTURI;
    let muzzle = launch.eye + side + launch.dir * 0.8;
    let mut spawn = |motion, life, at: Vec3, material: Handle<StandardMaterial>| {
        commands
            .spawn((
                Burst {
                    age: 0.,
                    life,
                    motion,
                },
                Mesh3d(looks.smoke_card.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(at).with_scale(Vec3::splat(0.1)),
                bevy::light::NotShadowCaster,
            ))
            .id()
    };
    let fire = materials.add(StandardMaterial {
        base_color: Color::linear_rgba(5., 2.4, 0.6, 1.),
        base_color_texture: Some(looks.blast_texture.clone()),
        emissive: LinearRgba::rgb(40., 20., 6.),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    let flash = spawn(Motion::Flash(0.95), 0.12, tail + back * 0.4, fire);
    let turn = Quat::from_rotation_arc(Vec3::NEG_Z, back);
    let jets = counts(detail).1.max(4) * 2;
    let hot = Color::linear_rgba(12., 4., 0.6, 0.75);
    for i in 0..jets {
        let (sin, cos) = (i as f32 * 2.399_963_1).sin_cos();
        let k = (i * 13 % 29) as f32 / 29.;
        // Evenly through the cone that hurts, so what is seen is what kills.
        let open = BACKBLAST_ANGLE * 0.85 * ((i as f32 + 0.5) / jets as f32).sqrt();
        let axis = turn * vec3(cos * open.sin(), sin * open.sin(), -open.cos());
        let motion = Motion::Plume {
            velocity: axis * (18. + 34. * k),
            angle: cos * 1.6,
            drift: axis * 0.5,
            burn: 0.1 + 0.16 * (1. - k),
            width: 0.9 + 0.9 * k,
        };
        let material = puff(materials, looks, hot);
        spawn(motion, 0.9 + 0.5 * k, tail + axis * 0.2, material);
    }
    for i in 0..4 {
        let (sin, cos) = (i as f32 * 1.7).sin_cos();
        let velocity = launch.dir * (8. + 3. * cos) + vec3(cos, sin.abs(), sin) * 0.6;
        let motion = Motion::Plume {
            velocity,
            angle: sin,
            drift: Vec3::Y * 0.1,
            burn: 0.05,
            width: 0.2,
        };
        let material = puff(materials, looks, hot);
        spawn(motion, 0.55, muzzle, material);
    }
    // Dust the gas lifts where it meets the ground behind.
    for i in 0..jets {
        let along = 1.5 + 7. * i as f32 / jets as f32;
        let across = turn * Vec3::X * (((i * 7 % 5) as f32 - 2.) * 0.22 * along);
        let from = tail + back * along + across;
        if map
            .ray(tail, (from - tail).normalize(), tail.distance(from))
            .is_some()
        {
            continue;
        }
        if let Some(ground) = map.ray(from, Vec3::NEG_Y, 3.) {
            let dust = puff(
                materials,
                looks,
                super::scene::color(0xb39672).with_alpha(0.),
            );
            let motion = Motion::Dust {
                velocity: back.with_y(0.) * 5. + Vec3::Y * 0.5,
                variation: (i * 5 % 7) as f32 / 7. + 0.6,
            };
            spawn(motion, 1.3, ground.point + Vec3::Y * 0.2, dust);
        }
    }
    commands.entity(flash).insert(PointLight {
        color: super::scene::color(0xffc780),
        intensity: FIRE_LUMENS,
        range: 14.,
        ..default()
    });
}

/// How long the smoke of a warhead hangs: twice what a frag leaves.
const WARHEAD_SMOKE: f32 = 4.9;

/// A rocket's warhead, over the blast that every explosive shows: a flash
/// that lights the street, a rolling fireball, burning splinters, a ring of
/// dust thrown out as far as the blast hurts, and smoke that hangs.
fn warhead(
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
    looks: &Looks,
    map: &Range,
    detail: Detail,
    pos: Vec3,
) {
    use crate::sim::rocket::BLAST_RADIUS;
    let (kind, normal) = surface(map, pos);
    let basis = Quat::from_rotation_arc(Vec3::Y, normal);
    let from = pos + normal * 0.15;
    let mut spawn = |motion, life, at: Vec3, mesh: &Handle<Mesh>, material| {
        commands
            .spawn((
                Burst {
                    age: 0.,
                    life,
                    motion,
                },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(at).with_scale(Vec3::splat(0.02)),
                bevy::light::NotShadowCaster,
            ))
            .id()
    };
    let fire = materials.add(StandardMaterial {
        base_color: Color::linear_rgba(5., 2.4, 0.6, 1.),
        base_color_texture: Some(looks.blast_texture.clone()),
        emissive: LinearRgba::rgb(40., 20., 6.),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let flash = spawn(Motion::Flash(3.4), 0.36, from, &looks.smoke_card, fire);
    let jets = counts(detail).1.max(4) * 2;
    let hot = Color::linear_rgba(12., 4., 0.6, 0.75);
    for i in 0..jets {
        let (sin, cos) = (i as f32 * 2.399_963_1 + pos.x).sin_cos();
        let k = (i * 11 % 17) as f32 / 17.;
        let out = 7. + 11. * k;
        let motion = Motion::Plume {
            velocity: basis * vec3(cos * out, 4. + 12. * (1. - k), sin * out),
            angle: cos * 1.6,
            drift: basis * vec3(cos, 0.3, sin) * 0.6,
            burn: 0.3 + 0.3 * k,
            width: 1.8 + 1.1 * k,
        };
        let material = puff(materials, looks, hot);
        let life = WARHEAD_SMOKE * (0.45 + 0.25 * k);
        spawn(motion, life, from, &looks.smoke_card, material);
    }
    // Dust slows by e^-4t, so it stops a quarter of its speed away.
    let dust = super::scene::color(if kind == Surface::Stone {
        0xc0bcb2
    } else {
        0xb39672
    });
    for i in 0..jets * 2 {
        let (sin, cos) = (i as f32 / jets as f32 * std::f32::consts::PI).sin_cos();
        let k = (i * 7 % 5) as f32 / 5.;
        let motion = Motion::Dust {
            velocity: basis * vec3(cos, 0.05, sin) * (BLAST_RADIUS * 4. * (0.8 + 0.2 * k)),
            variation: 1.6 + 0.8 * k,
        };
        let material = puff(materials, looks, dust.with_alpha(0.));
        let at = from + normal * 0.2;
        spawn(motion, WARHEAD_SMOKE * 0.6, at, &looks.smoke_card, material);
    }
    let ember = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(22., 6., 0.4),
        unlit: true,
        ..default()
    });
    let mut embers = vec![];
    for i in 0..jets * 2 {
        let (sin, cos) = (i as f32 * 2.399_963_1).sin_cos();
        let k = (i * 13 % 23) as f32 / 23.;
        let dir = basis * vec3(cos, 0.25 + 1.3 * k, sin).normalize();
        let motion = Motion::Spark(dir * (24. + 26. * (1. - k)));
        let life = 0.4 + 0.45 * k;
        embers.push(spawn(motion, life, from, &looks.shard, ember.clone()));
    }
    for ember in embers {
        let long = Transform::from_translation(from).with_scale(vec3(0.022, 0.022, 1.1));
        commands.entity(ember).insert(long);
    }
    commands.entity(flash).insert(PointLight {
        color: super::scene::color(0xffc780),
        intensity: FIRE_LUMENS,
        range: 32.,
        ..default()
    });
    commands.spawn((
        BlastCloud {
            origin: pos,
            age: 0.,
            life: WARHEAD_SMOKE,
            size: 1.6,
        },
        Transform::from_translation(pos).with_scale(Vec3::splat(0.1)),
        bevy::light::FogVolume {
            density_texture: Some(looks.blast_cloud.clone()),
            density_factor: 0.,
            scattering_asymmetry: 0.,
            light_intensity: 3.,
            ..default()
        },
    ));
}

fn detonate(
    commands: &mut Commands,
    materials: &mut Assets<StandardMaterial>,
    looks: &Looks,
    map: &Range,
    detail: Detail,
    pos: Vec3,
    camera: &GlobalTransform,
) {
    let (kind, normal) = surface(map, pos);
    let (chips, dust) = match kind {
        Surface::Earth => (0x674529, 0xb39672),
        Surface::Stone => (0x969185, 0xc0bcb2),
        Surface::Steel => (0xffb03d, 0x67696b),
        Surface::Other => (0x65594d, 0x998e81),
    };
    commands.spawn((
        BlastCloud {
            origin: pos,
            age: 0.,
            life: 2.45,
            size: 1.,
        },
        Transform::from_translation(pos)
            .with_rotation(Quat::from_rotation_y(pos.x * 3.1 + pos.z))
            .with_scale(Vec3::splat(0.1)),
        bevy::light::FogVolume {
            density_texture: Some(looks.blast_cloud.clone()),
            density_factor: 0.,
            scattering_asymmetry: 0.,
            light_intensity: 3.,
            ..default()
        },
    ));
    let spark = kind == Surface::Steel;
    let fire = materials.add(StandardMaterial {
        base_color: Color::linear_rgba(5., 2.4, 0.6, 1.),
        base_color_texture: Some(looks.blast_texture.clone()),
        emissive: LinearRgba::rgb(40., 20., 6.),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    commands.spawn((
        Burst {
            age: 0.,
            life: 0.19,
            motion: Motion::Flash(0.95),
        },
        Mesh3d(looks.smoke_card.clone()),
        MeshMaterial3d(fire),
        Transform::from_translation(pos)
            .with_rotation(camera.rotation())
            .with_scale(Vec3::splat(0.95)),
        bevy::light::NotShadowCaster,
        PointLight {
            color: super::scene::color(0xffc780),
            intensity: FIRE_LUMENS,
            shadow_maps_enabled: true,
            range: 10.,
            shadow_map_near_z: 0.025,
            ..default()
        },
    ));
    let shard = materials.add(StandardMaterial {
        base_color: super::scene::color(chips),
        ..default()
    });
    let cloud = materials.add(StandardMaterial {
        base_color: super::scene::color(dust).with_alpha(0.),
        base_color_texture: Some(looks.blast_texture.clone()),
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        unlit: true,
        ..default()
    });
    let plume = StandardMaterial {
        base_color: Color::linear_rgba(12., 4., 0.6, 0.75),
        base_color_texture: Some(looks.blast_texture.clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    };
    let embers = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(18., 4., 0.15),
        unlit: true,
        ..default()
    });
    let soil = materials.add(StandardMaterial {
        base_color: super::scene::color(if kind == Surface::Stone {
            0x665f57
        } else {
            0x392919
        }),
        base_color_texture: Some(looks.grit_texture.clone()),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    });
    let (pieces, puffs) = counts(detail);
    // Keep scorch cards off ledges, walls, airbursts and uneven ground.
    if normal.y > 0.98
        && matches!(kind, Surface::Earth | Surface::Stone)
        && let Some(hit) = map.ray(pos + Vec3::Y * 0.05, Vec3::NEG_Y, 0.38)
        && hit.normal.y > 0.9999
        && [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .iter()
            .all(|d| {
                map.ray(hit.point + *d * 0.88 + Vec3::Y * 0.08, Vec3::NEG_Y, 0.1)
                    .is_some_and(|edge| (edge.point.y - hit.point.y).abs() < 0.005)
            })
    {
        let charred = materials.add(StandardMaterial {
            base_color: Color::linear_rgba(0.018, 0.013, 0.008, 0.),
            base_color_texture: Some(looks.blast_texture.clone()),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Burst {
                age: 0.,
                life: 12.,
                motion: Motion::Scorch,
            },
            Mesh3d(looks.smoke_card.clone()),
            MeshMaterial3d(charred),
            Transform::from_translation(hit.point + Vec3::Y * 0.008)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                .with_scale(vec3(0.95, 0.81, 1.)),
            bevy::light::NotShadowCaster,
        ));
    }
    // A compact hot core, a cooler skirt and fast jets of dirt and soot.
    // Only plumes in the same cooling phase can share a material.
    let phases = [(1.06, 0.53, 1.04), (0.10, 1.05, 1.04), (0.42, 0.89, 1.)];
    let plumes: Vec<_> = phases
        .iter()
        .take(pieces / 5)
        .map(|_| materials.add(plume.clone()))
        .collect();
    // Spiral around the surface normal. Deterministic speeds keep replays consistent.
    let basis = Quat::from_rotation_arc(Vec3::Y, normal);
    for i in 0..pieces + puffs {
        let (sin, cos) = (i as f32 * 2.399_963_1 + pos.x * 2. + pos.z).sin_cos();
        let k = (i * 13 % 29) as f32 / 29.;
        let dir = basis * vec3(cos, 0.12 + 1.4 * k * k, sin).normalize();
        let (motion, life, mesh, material, scale) = if i < pieces / 5 {
            // Diverging jets start in the fireball and cool into rising soot.
            let phase = i % phases.len();
            let (burn, speed, width) = phases[phase];
            let velocity = speed
                * (basis
                    * vec3(
                        cos * (2. + k * 8.),
                        3. + (1. - k) * 10.,
                        sin * (2. + k * 8.),
                    ));
            (
                Motion::Plume {
                    velocity,
                    angle: cos * 1.62,
                    drift: basis * vec3(cos, 0., sin) * 0.43,
                    burn,
                    width: width * (0.85 + k * 0.35),
                },
                0.83,
                &looks.smoke_card,
                &plumes[phase],
                Vec3::splat(0.36),
            )
        } else if i < pieces
            && !spark
            && i % 3 == 0
            && matches!(kind, Surface::Earth | Surface::Stone)
        {
            // Trace each spray once. Its leading edge cannot travel through cover.
            let origin = pos + normal * 0.025;
            let axis = basis * vec3(cos, 0.38 + 2.6 * k * k, sin).normalize();
            let extent = map
                .ray(origin, axis, 2.4 + 1.6 * k)
                .map_or(axis * (2.4 + 1.6 * k), |hit| hit.point - origin);
            (
                Motion::Ejecta { origin, extent },
                0.58,
                &looks.smoke_card,
                &soil,
                Vec3::splat(0.01),
            )
        } else if i < pieces && (spark || i % 7 == 0) {
            (
                Motion::Spark(dir * (12. + k * 15.)),
                0.16 + 0.19 * k,
                &looks.shard,
                &embers,
                vec3(0.012, 0.012, 0.26 + k * 0.35),
            )
        } else if i < pieces {
            let size = vec3(0.061, 0.019, 0.039);
            let velocity = dir * (5. + (i * 7 % 13) as f32);
            (
                Motion::Fragment(velocity),
                0.35 + 0.65 * k,
                &looks.shard,
                &shard,
                size * (0.6 + k),
            )
        } else {
            (
                Motion::Dust {
                    velocity: basis * vec3(cos, 0.09 + k * k * 0.48, sin) * (5. + k * 6.),
                    variation: k,
                },
                1.55,
                &looks.smoke_card,
                &cloud,
                Vec3::splat(0.1),
            )
        };
        commands.spawn((
            Burst {
                age: 0.,
                life,
                motion,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(pos + normal * 0.025)
                .with_scale(scale)
                .with_rotation(if i < pieces / 5 || i >= pieces {
                    camera.rotation()
                } else {
                    Transform::IDENTITY.looking_to(dir, Vec3::Y).rotation
                }),
            bevy::light::NotShadowCaster,
        ));
    }
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let frag_model = build(
        frag_parts(),
        Color::srgb(0.2, 0.24, 0.14),
        Color::srgb(0.8, 0.63, 0.13),
        &mut meshes,
        &mut materials,
    );
    let smoke_model = build(
        smoke_parts(),
        Color::srgb(0.3, 0.34, 0.26),
        Color::srgb(0.86, 0.85, 0.8),
        &mut meshes,
        &mut materials,
    );
    commands.insert_resource(Looks {
        frag_model,
        smoke_model,
        body: meshes.add(Sphere::new(0.05)),
        paint: materials.add(StandardMaterial {
            base_color: Color::srgb(0.18, 0.21, 0.12),
            perceptual_roughness: 0.7,
            ..default()
        }),
        shard: meshes.add(Cuboid::default()),
        billows: billows(),
        blast_cloud: images.add(blast_density()),
        smoke_card: meshes.add(RegularPolygon::new(1.03, 12)),
        smoke_texture: images.add(smoke_texture()),
        blast_texture: images.add(blast_texture(false)),
        grit_texture: images.add(blast_texture(true)),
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

/// Turbulent density and ragged edges, baked once for the blast billboards.
fn blast_texture(grit: bool) -> Image {
    const SIDE: u32 = 192;
    let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = vec2(x as f32 + 0.5, y as f32 + 0.5) * (2. / SIDE as f32) - Vec2::ONE;
            let noise = super::sky::fbm_3d(at.extend(2.7) * 5.5, 6);
            let density = ((0.82 - at.length()) * 3.5 + (noise - 0.5) * 4.).clamp(0., 1.);
            let shade = (255. * (noise * 2.2 - 0.45).clamp(0.08, 1.)) as u8;
            let edge = ((0.96 - at.length()) * 6.).clamp(0., 1.);
            let alpha = if grit {
                // Speckled fans, narrow at the origin and fraying at the tip.
                let grain = super::sky::fbm_3d(vec3(at.x * 23., at.y * 68., 3.1), 2);
                let fan = (1. - at.x.abs() / (0.58 + at.y * 0.4)).clamp(0., 1.);
                let clumps = ((grain + noise * 0.36 - 0.64) * 7.).clamp(0., 1.);
                edge * fan * (0.12 + 0.88 * clumps)
            } else {
                density * edge
            };
            pixels.extend_from_slice(&[shade, shade, shade, (alpha * 255.) as u8]);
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

// A single irregular density field shared by all detonations. The envelope
// falls to zero before the box boundary, even as the cloud expands.
fn blast_density() -> Image {
    const SIDE: u32 = 48;
    let mut pixels = Vec::with_capacity(SIDE.pow(3) as usize);
    for z in 0..SIDE {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let p = (vec3(x as f32, y as f32, z as f32) + 0.5) * (2. / SIDE as f32) - Vec3::ONE;
                let noise = super::sky::fbm_3d(p * 4.8 + Vec3::splat(1.7), 4);
                let r = (p * vec3(1. - 0.3 * p.y, 1., 1. - 0.3 * p.y)).length();
                let density = ((0.62 - r) * 2.1 + (noise - 0.5) * 4.2).clamp(0., 1.);
                let edge = ((0.96 - p.abs().max_element()) * 5.).clamp(0., 1.);
                pixels.push((255. * edge * density * density) as u8);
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

#[derive(Component)]
pub(super) struct BlastCloud {
    origin: Vec3,
    age: f32,
    /// Seconds until it has thinned out, and its size beside a frag's.
    life: f32,
    size: f32,
}

/// Edge of a cell smoke is drawn with, metres: for tunnels a metre wide.
const FINE: f32 = 0.2;
/// Cells along each side of the billows in smoke, and their size in metres.
const BILLOWS: usize = 32;
const BILLOW: f32 = 0.4;
/// Metres between the samples smoke is drawn with, at most.
const SAMPLE: f32 = 0.4;

/// Lumps that drift through smoke, from 0 to 1.
fn billows() -> Vec<f32> {
    let side = BILLOWS;
    (0..side.pow(3))
        .map(|i| {
            let at = UVec3::new(
                (i % side) as u32,
                (i / side % side) as u32,
                (i / (side * side)) as u32,
            );
            super::sky::fbm_3d(at.as_vec3() * 0.25, 3)
        })
        .collect()
}

/// The billows at `at`, in their cells. Every other copy is mirrored, so
/// they go on for ever without a seam.
fn billow(billows: &[f32], at: Vec3) -> f32 {
    let low = at.floor();
    let t = at - low;
    let low = low.as_ivec3();
    let side = BILLOWS as i32;
    let fold = |i: i32| {
        let i = i.rem_euclid(2 * side);
        i.min(2 * side - 1 - i) as usize
    };
    let (x, y, z) = (
        [fold(low.x), fold(low.x + 1)],
        [fold(low.y), fold(low.y + 1)],
        [fold(low.z), fold(low.z + 1)],
    );
    let row = |j: usize, k: usize| {
        let start = (k * BILLOWS + j) * BILLOWS;
        billows[start + x[0]].lerp(billows[start + x[1]], t.x)
    };
    let sheet = |k| row(y[0], k).lerp(row(y[1], k), t.y);
    sheet(z[0]).lerp(sheet(z[1]), t.z)
}

/// The box a cloud is drawn in, and the cells along its sides.
fn smoke_box(cloud: &Cloud) -> (Transform, UVec3) {
    let (low, high) = cloud.bounds();
    let cells = ((high - low) / (FINE * (cloud.fill.cell / 0.3))).ceil();
    let pose = Transform::from_translation((low + high) * 0.5).with_scale(high - low);
    (pose, cells.max(Vec3::ONE).as_uvec3())
}

/// The smoke in each cell of a cloud's box, from 0 to 1, without billows.
fn spread(cloud: &Cloud, pose: &Transform, cells: UVec3) -> Vec<f32> {
    let low = pose.translation - pose.scale * 0.5;
    let step = pose.scale / cells.as_vec3();
    let sheet = (cells.x * cells.y) as usize;
    let mut smoke = vec![0.; sheet * cells.z as usize];
    let pool = bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
    pool.scope(|scope| {
        for (z, sheet) in smoke.chunks_mut(sheet).enumerate() {
            scope.spawn(async move {
                for (i, one) in sheet.iter_mut().enumerate() {
                    let i = i as u32;
                    let at = UVec3::new(i % cells.x, i / cells.x, z as u32);
                    *one = cloud.density(low + (at.as_vec3() + 0.5) * step);
                }
            });
        }
    });
    smoke
}

/// The cells to draw: thick smoke with billows drifting through it, and
/// wisps where it ends.
fn billowing(smoke: &[f32], billows: &[f32], pose: &Transform, cells: UVec3, age: f32) -> Vec<u8> {
    let low = pose.translation - pose.scale * 0.5 + vec3(0.11, -0.07, 0.05) * age;
    let step = pose.scale / cells.as_vec3() / BILLOW;
    let low = low / BILLOW;
    (smoke.iter().enumerate())
        .map(|(i, &smoke)| {
            if smoke <= 0. {
                return 0;
            }
            let i = i as u32;
            let at = UVec3::new(i % cells.x, i / cells.x % cells.y, i / (cells.x * cells.y));
            let lump = billow(billows, low + (at.as_vec3() + 0.5) * step);
            let left = crate::sim::worn(smoke, lump);
            (255. * left * (0.45 + 0.55 * lump)) as u8
        })
        .collect()
}

/// Thins the cells of a cloud standing at `pose` where holes are open. Only
/// cells near a hole are visited, so a burst costs little.
fn tear(cells: &mut [u8], dims: UVec3, pose: &Transform, holes: impl Iterator<Item = Opening>) {
    let side = dims.as_vec3();
    let cell_from_world = pose.to_matrix().inverse();
    let cell = |p: Vec3| (cell_from_world.transform_point3(p) + 0.5) * side - 0.5;
    for hole in holes {
        let (a, b) = (cell(hole.a), cell(hole.b));
        let reach = hole.radius * side / pose.scale;
        let along = b - a;
        // March across the axis the hole runs along most.
        let main = along.abs().max_position();
        let (u, v) = ((main + 1) % 3, (main + 2) % 3);
        let span = |axis: usize, low: f32, high: f32| {
            let low = low.ceil().max(0.) as usize;
            low..(high.floor().min(side[axis] - 1.) + 1.).max(0.) as usize
        };
        // A slanted hole is wider across each layer.
        let slope = |axis: usize| along[axis] / along[main].abs().max(1e-3);
        let wide = |axis: usize| reach[axis] + slope(axis).abs() * reach[main];
        let (low, high) = (a[main].min(b[main]), a[main].max(b[main]));
        for layer in span(main, low - reach[main], high + reach[main]) {
            let t = ((layer as f32 - a[main]) / along[main]).clamp(0., 1.);
            let mid = a + along * if t.is_nan() { 0. } else { t };
            for i in span(u, mid[u] - wide(u), mid[u] + wide(u)) {
                for j in span(v, mid[v] - wide(v), mid[v] + wide(v)) {
                    let mut at = [0; 3];
                    (at[main], at[u], at[v]) = (layer, i, j);
                    let [x, y, z] = at;
                    let one = &mut cells[(z * dims.y as usize + y) * dims.x as usize + x];
                    if *one == 0 {
                        continue;
                    }
                    let place = vec3(x as f32, y as f32, z as f32);
                    let world = pose.transform_point((place + 0.5) / side - 0.5);
                    *one = (f32::from(*one) * hole.keeps(world)) as u8;
                }
            }
        }
    }
}

fn volume_image(side: UVec3, cells: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: side.x,
            height: side.y,
            depth_or_array_layers: side.z,
        },
        TextureDimension::D3,
        cells,
        TextureFormat::R8Unorm,
        default(),
    )
}

const SMOKE_DENSITY: f32 = 1.65;
const SMOKE_AMBIENT_REFLECTANCE: f32 = 0.18;
const SMOKE_DIRECT_LIGHT: f32 = 7.5;

/// One depth-tested ray-marched volume per smoke grenade. Capture zone
/// markers keep their low, translucent cards.
#[allow(clippy::too_many_arguments)]
pub fn smoke(
    mut commands: Commands,
    looks: Res<Looks>,
    grenades: Res<Grenades>,
    time: Res<Time>,
    sky: Res<Sky>,
    mut blasts: Query<
        (
            Entity,
            &mut BlastCloud,
            &mut Transform,
            &mut bevy::light::FogVolume,
        ),
        Without<SmokeVolume>,
    >,
    mut volumes: Query<(
        Entity,
        &mut SmokeVolume,
        &mut Transform,
        &mut bevy::light::FogVolume,
    )>,
    mut images: ResMut<Assets<Image>>,
) {
    for (entity, mut cloud, mut pose, mut fog) in &mut blasts {
        cloud.age += time.delta_secs();
        let age = cloud.age;
        let t = age / cloud.life;
        if t >= 1. {
            commands.entity(entity).despawn();
            continue;
        }
        let bloom = 1. - (-age * 7.).exp();
        let width = 0.25 + 3.45 * bloom + 2.2 * t;
        pose.scale = vec3(width, 0.2 + 2.8 * bloom + 3.1 * t, width * 0.86) * cloud.size;
        let rise = vec3(t * t * 1.3, 0.72 * bloom + 1.65 * t, -0.48 * t);
        pose.translation = cloud.origin + rise * cloud.size;
        fog.density_factor = 1.28 * bloom * (1. - t).powi(2);
    }
    // Diffuse sky light keeps smoke from going dark in the shadow of a bank
    // or wall. Track the weather and time of day so it fades with the sky.
    let fill = sky.now.ambient_brightness * SMOKE_AMBIENT_REFLECTANCE;
    let ambient_radiance = Color::linear_rgb(fill, fill, fill);
    for (entity, mut drawn, mut pose, mut fog) in &mut volumes {
        let smoke = grenades.smokes.iter().find(|s| s.pos == drawn.pos);
        let Some((smoke, now)) = smoke.and_then(|s| Some((s, s.cloud()?))) else {
            commands.entity(entity).despawn();
            continue;
        };
        fog.density_factor = SMOKE_DENSITY * smoke.haze();
        fog.ambient_radiance = ambient_radiance;
        // Spreading smoke and holes move fast, billows drift.
        let busy = drawn.busy(&now) || smoke.openings().next().is_some() || drawn.torn;
        let wait = if busy { 1. / 32. } else { 1. / 12. };
        if (smoke.age - drawn.age).abs() < wait {
            continue;
        }
        let dims = drawn.dims;
        drawn.update(smoke, &now);
        pose.set_if_neq(drawn.pose);
        let cells = drawn.cells(smoke, &looks.billows);
        if drawn.dims != dims {
            fog.density_texture = Some(images.add(volume_image(drawn.dims, cells)));
        } else if let Some(mut image) =
            (fog.density_texture.as_ref()).and_then(|h| images.get_mut(h))
        {
            image.data = Some(cells);
        }
    }
    for smoke in &grenades.smokes {
        let Some(now) = smoke.cloud() else { continue };
        if volumes.iter().any(|(_, drawn, ..)| drawn.pos == smoke.pos) {
            continue;
        }
        let mut drawn = SmokeVolume {
            pos: smoke.pos,
            ..default()
        };
        drawn.update(smoke, &now);
        let image = volume_image(drawn.dims, drawn.cells(smoke, &looks.billows));
        commands.spawn((
            drawn.pose,
            bevy::light::FogVolume {
                density_texture: Some(images.add(image)),
                density_factor: SMOKE_DENSITY * smoke.haze(),
                scattering_asymmetry: 0.,
                light_intensity: SMOKE_DIRECT_LIGHT,
                ambient_radiance,
                ..default()
            },
            drawn,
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
        if !tinted && let Some(mut material) = materials.get_mut(&material.0) {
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

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    looks: Res<Looks>,
    mut grenades: ResMut<Grenades>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    map: Res<Range>,
    detail: Res<Detail>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut bodies: Query<(Entity, &mut Body, &mut Transform), Without<Burst>>,
    mut bursts: Query<(
        Entity,
        &mut Burst,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
        Option<&mut PointLight>,
    )>,
) {
    let wanted: Vec<_> = grenades
        .live
        .iter()
        .enumerate()
        .map(|(i, &pos)| (pos, grenades.smoking.get(i).copied().unwrap_or(false)))
        .collect();
    let mut held: Vec<_> = bodies
        .iter()
        .map(|(e, b, _)| (e, b.last, b.smoke))
        .collect();
    held.sort_by_key(|h| h.0);
    let pairs = pair_bodies(
        &held.iter().map(|h| (h.1, h.2)).collect::<Vec<_>>(),
        &wanted,
    );
    let mut drawn = vec![false; wanted.len()];
    for (k, &(entity, ..)) in held.iter().enumerate() {
        let Ok((_, mut body, mut pose)) = bodies.get_mut(entity) else {
            continue;
        };
        match pairs[k] {
            Some(i) => {
                *pose = body.follow(wanted[i].0);
                drawn[i] = true;
            }
            None => commands.entity(entity).despawn(),
        }
    }
    for (&(pos, smoke), _) in wanted.iter().zip(&drawn).filter(|(_, drawn)| !**drawn) {
        commands
            .spawn((
                Body {
                    smoke,
                    last: pos,
                    heading: 0.,
                    spin: 0.,
                },
                body_pose(pos, smoke, 0., 0.),
                Visibility::default(),
            ))
            .with_children(|g| model(g, parts(&looks, smoke)));
    }
    for launch in std::mem::take(&mut grenades.launches) {
        launch_blast(&mut commands, &mut materials, &looks, &map, *detail, launch);
    }
    for pos in std::mem::take(&mut grenades.warheads) {
        warhead(&mut commands, &mut materials, &looks, &map, *detail, pos);
    }
    for (i, pos) in std::mem::take(&mut grenades.trail).into_iter().enumerate() {
        commands.spawn((
            Burst {
                age: 0.,
                life: 1.1,
                motion: Motion::Dust {
                    velocity: Vec3::ZERO,
                    variation: (i % 3) as f32 * 0.12,
                },
            },
            Mesh3d(looks.smoke_card.clone()),
            MeshMaterial3d(puff(
                &mut materials,
                &looks,
                super::scene::color(0xc9c7c1).with_alpha(0.),
            )),
            Transform::from_translation(pos).with_scale(Vec3::splat(0.1)),
            bevy::light::NotShadowCaster,
        ));
    }
    for kick in std::mem::take(&mut grenades.kicks) {
        kick_dust(&mut commands, &mut materials, &looks, kick);
    }
    for pos in grenades.blasts.drain(..) {
        detonate(
            &mut commands,
            &mut materials,
            &looks,
            &map,
            *detail,
            pos,
            &camera,
        );
    }
    let dt = time.delta_secs();
    for (entity, mut burst, mut pose, material, light) in &mut bursts {
        burst.age += dt;
        let age = burst.age;
        let t = age / burst.life;
        if t >= 1. {
            commands.entity(entity).despawn();
            continue;
        }
        let fade = (1. - t).powi(2);
        let delta = match &mut burst.motion {
            Motion::Scorch => {
                if (age - dt < 0.14 || t > 0.7)
                    && let Some(mut mat) = materials.get_mut(&material.0)
                {
                    mat.base_color
                        .set_alpha(0.74 * (age / 0.14).min(1.) * ((1. - t) / 0.3).min(1.));
                }
                continue;
            }
            Motion::Ejecta { origin, extent } => {
                let tip = *extent * (1. - (-age * 12.).exp());
                let up = tip.normalize_or(Vec3::Y);
                let right = up
                    .cross(camera.back().as_vec3())
                    .normalize_or(up.any_orthonormal_vector());
                pose.rotation = Quat::from_mat3(&Mat3::from_cols(right, up, right.cross(up)));
                pose.translation = *origin + tip * (0.5 + 0.22 * t);
                pose.scale = vec3(0.19 + 0.64 * t, tip.length() * (0.55 - 0.18 * t), 1.);
                if let Some(mut mat) = materials.get_mut(&material.0) {
                    mat.base_color.set_alpha(0.80 * (1. - t * t).powi(2));
                }
                continue;
            }
            Motion::Flash(size) => {
                pose.rotation = camera.rotation();
                pose.scale = Vec3::splat(*size * (1. + 1.21 * (1. - fade)));
                if let Some(mut material) = materials.get_mut(&material.0) {
                    material.base_color.set_alpha(fade);
                    material.emissive = LinearRgba::rgb(40., 20., 6.) * fade;
                }
                if let Some(mut light) = light {
                    light.intensity = FIRE_LUMENS * fade * (*size / 0.95).powi(2);
                }
                continue;
            }
            Motion::Plume {
                velocity,
                angle,
                drift,
                burn,
                width,
            } => {
                let heat = (1. - age / *burn).max(0.).powi(3);
                let expansion = 1. - (-age * 10.).exp();
                let radius = *width * (0.24 + expansion * 0.85 + t * 0.58);
                pose.scale = vec3(radius, radius * (1.65 - 0.58 * expansion), 1.);
                pose.rotation = camera.rotation() * Quat::from_rotation_z(*angle);
                if let Some(mut mat) = materials.get_mut(&material.0) {
                    mat.base_color = Color::linear_rgba(
                        0.115 + 17. * heat,
                        0.098 + 5.2 * heat.powf(1.33),
                        0.082 + 0.55 * heat.powi(2),
                        0.80 * (1. - t * t).powi(2),
                    );
                }
                *velocity *= (-5. * dt).exp();
                (*velocity + *drift * expansion + vec3(0.35 * t, 0.64, -0.12 * t)) * dt
            }
            Motion::Kick {
                velocity,
                size,
                angle,
            } => {
                let radius = *size * (0.2 + 0.8 * (1. - (-age * 7.).exp()) + 0.3 * t);
                pose.scale = vec3(radius, radius * 0.85, 1.);
                pose.rotation = camera.rotation() * Quat::from_rotation_z(*angle);
                if let Some(mut material) = materials.get_mut(&material.0) {
                    material
                        .base_color
                        .set_alpha(0.6 * (age / 0.03).min(1.) * fade);
                }
                *velocity *= (-6. * dt).exp();
                velocity.y -= 0.8 * dt;
                *velocity * dt
            }
            Motion::Spark(velocity) => {
                pose.scale.z *= (-10. * dt).exp();
                pose.look_to(*velocity, Vec3::Y);
                *velocity *= (-5. * dt).exp();
                velocity.y -= 9.81 * dt;
                *velocity * dt
            }
            Motion::Dust {
                velocity,
                variation,
            } => {
                let k = *variation;
                let radius = (0.56 + k * 0.49) * (1. - (-age * (5. + k * 5.)).exp()) + 0.12;
                pose.scale = vec3(radius, radius * (0.78 + k * 0.32), 1.);
                pose.rotation = camera.rotation() * Quat::from_rotation_z(k * 6.);
                if let Some(mut material) = materials.get_mut(&material.0) {
                    material
                        .base_color
                        .set_alpha(0.27 * (t * 18.).min(1.) * fade);
                }
                *velocity *= (-4. * dt).exp();
                (*velocity + Vec3::Y * 0.46) * dt
            }
            Motion::Fragment(velocity) => {
                velocity.y -= 9.81 * dt;
                pose.rotate_local_x(17. * dt);
                pose.rotate_local_z(9. * dt);
                *velocity * dt
            }
        };
        let (dir, len) = delta.normalize_and_length();
        if len > 0. && map.ray(pose.translation, dir, len).is_some() {
            commands.entity(entity).despawn();
        } else {
            pose.translation += delta;
        }
    }
}

#[test]
fn debris_uses_nearby_cover_and_scales_with_detail() {
    let mut map = Range::default();
    assert_eq!(surface(&map, Vec3::ZERO).0, Surface::Other);
    for (x, name, kind) in [
        (0., "grass", Surface::Earth),
        (3., "concrete", Surface::Stone),
        (6., "metal", Surface::Steel),
    ] {
        map.block(name, vec3(x, -0.5, 0.), Vec3::ONE, 0);
        assert_eq!(surface(&map, vec3(x, 0.05, 0.)), (kind, Vec3::Y));
    }
    assert_eq!(
        surface(&map, vec3(5.45, -0.4, 0.)),
        (Surface::Steel, Vec3::NEG_X)
    );
    let (chips, dust) = counts(Detail::High);
    let (low_chips, low_dust) = counts(Detail::Performance);
    assert!(low_chips < chips && low_dust < dust);
}

#[test]
fn holes_thin_exactly_the_cells_they_reach() {
    use crate::sim::Puncture;
    let mut cloud = [Smoke::new(vec3(3., 1., -2.))];
    let mut map = Range::default();
    map.block("ground", vec3(0., 0.5, 0.), vec3(60., 1., 60.), 0);
    cloud[0].settle(&map);
    cloud[0].age = 9.;
    cloud[0].fill_now();
    let now = cloud[0].cloud().unwrap();
    let (pose, dims) = smoke_box(&now);
    let smoke = spread(&now, &pose, dims);
    let whole = billowing(&smoke, &billows(), &pose, dims, 9.);
    assert_eq!(whole.len(), (dims.x * dims.y * dims.z) as usize);
    let cell = (pose.scale / dims.as_vec3()).element_product();
    let thick = whole.iter().filter(|&&c| c > 110).count() as f32 * cell;
    assert!((190. ..280.).contains(&thick), "{thick} m3 of thick smoke");
    let at = cloud[0].pos + Vec3::Y;
    for by in [
        Puncture::Bullet(at + vec3(9., 0.4, 0.), at - vec3(9., 0.2, 0.)),
        Puncture::Bullet(at + vec3(7., 1., 6.), at - vec3(7., 0.5, 8.)),
        Puncture::Bullet(at + vec3(0.2, 5., 0.), at),
        Puncture::Blast(at + vec3(3., -1., 1.)),
    ] {
        crate::sim::puncture(&mut cloud, by, 0.2);
    }
    let holes: Vec<_> = cloud[0].openings().collect();
    assert_eq!(holes.len(), 4);
    let mut cells = whole.clone();
    tear(&mut cells, dims, &pose, holes.iter().copied());
    let mut thinned = 0;
    for (i, (&now, &was)) in cells.iter().zip(&whole).enumerate() {
        let i = i as u32;
        let place = UVec3::new(i % dims.x, i / dims.x % dims.y, i / (dims.x * dims.y));
        let world = pose.transform_point((place.as_vec3() + 0.5) / dims.as_vec3() - 0.5);
        let left: f32 = holes.iter().map(|h| h.keeps(world)).product();
        let want = f32::from(was) * left;
        assert!((f32::from(now) - want).abs() < 4.1, "{place}: {now} {want}");
        thinned += usize::from(now < was);
    }
    assert!(thinned > 2000, "{thinned}");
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

#[cfg(test)]
mod model_tests {
    use super::*;

    #[test]
    fn each_body_keeps_its_own_grenade_when_another_goes_off() {
        let frag = |x: f32| (vec3(x, 0., 0.), false);
        // The grenade at 0 went off; the one at 2 moved on a little.
        let pairs = pair_bodies(&[frag(0.), frag(2.)], &[frag(2.1)]);
        assert_eq!(pairs, [None, Some(0)]);
        // A new throw gets a new body, and kinds never swap.
        let smoke = (vec3(0.2, 0., 0.), true);
        assert_eq!(pair_bodies(&[frag(0.)], &[smoke, frag(0.3)]), [Some(1)]);
        assert_eq!(pair_bodies(&[frag(0.)], &[smoke]), [None]);
        assert_eq!(pair_bodies(&[frag(0.)], &[frag(BODY_REACH + 1.)]), [None]);
    }

    #[test]
    fn a_grenade_rests_on_the_ground_and_rolls_along_its_path() {
        let ground = 3.;
        let ball = vec3(1., ground + crate::sim::FRAG_RADIUS, 2.);
        for (smoke, radius) in [(false, FRAG_BODY), (true, CANISTER)] {
            let mut body = Body {
                smoke,
                last: ball,
                heading: 0.,
                spin: 0.,
            };
            let pose = body.follow(ball + Vec3::X * 0.1);
            assert!(
                (pose.translation.y - radius - ground).abs() < 1e-5,
                "{smoke}"
            );
            // Lying on its side, its long axis lies level and across its
            // path, and it has turned one radian a radius travelled.
            let long = pose.rotation * Vec3::Y;
            assert!(long.y.abs() < 1e-4 && long.x.abs() < 1e-4, "{long}");
            assert!((body.spin - 0.1 / radius).abs() < 1e-4);
            // Rolling forward: the point on top moves the way it travels.
            let ahead = body.follow(ball + Vec3::X * 0.11).rotation;
            let up = pose.rotation.inverse() * Vec3::Y;
            assert!((ahead * up).x > 0., "the top rolls ahead, {smoke}");
        }
    }

    #[test]
    fn both_held_fuses_line_up_with_the_support_index() {
        for (smoke, parts, height) in [
            (false, frag_parts(), FRAG_PIN),
            (true, smoke_parts(), SMOKE_PIN),
        ] {
            let pin = &parts[parts.len() - PIN_PARTS..];
            for (piece, expected) in pin.iter().zip(pin_and_ring(height)) {
                assert_eq!(piece.1, expected.1);
            }
            for pull in [0., 0.5, 1.] {
                let pose = held_pose(smoke) * extraction(pull);
                let ring = pose.transform_point(pin[1].1.translation);
                assert!(ring.distance(ring_in_glove(pull)) < 1e-5);
            }
        }
        assert!(ring_in_glove(1.).distance(ring_in_glove(0.)) > 0.08);
    }

    #[test]
    fn frags_and_smoke_grenades_are_told_apart_and_fully_fitted() {
        let count = |parts: &[(Mesh, Transform, Finish)], finish| {
            parts.iter().filter(|p| p.2 == finish).count()
        };
        let (frag, smoke) = (frag_parts(), smoke_parts());
        for parts in [&frag, &smoke] {
            assert!(parts.len() >= 14, "{} parts", parts.len());
            assert!(count(parts, Finish::Band) >= 1, "a marking band");
            // A fuse, lever, pin and ring in bare steel.
            assert!(count(parts, Finish::Steel) >= 6);
            // The lever lies along +Z, the ring hangs off +X.
            assert!(
                parts
                    .iter()
                    .any(|p| p.2 == Finish::Steel && p.1.translation.z > 0.025)
            );
            assert!(
                parts
                    .iter()
                    .any(|p| p.2 == Finish::Steel && p.1.translation.x > 0.02)
            );
        }
        assert_eq!(count(&smoke, Finish::Hole), 4, "emission holes in the lid");
        assert_eq!(count(&frag, Finish::Hole), 0);
        // The canister stands taller than the egg.
        let top = |parts: &[(Mesh, Transform, Finish)]| {
            parts
                .iter()
                .map(|p| p.1.translation.y)
                .fold(f32::MIN, f32::max)
        };
        assert!(top(&smoke) > top(&frag) + 0.01);
    }
}

/// Rewinding a recording to before a blast must not show its marks.
#[test]
fn a_jump_forgets_what_blasts_and_shots_left_behind() {
    use super::rocket_launcher::Flying;
    use super::wounds::{WoundMark, WoundOwner, WoundQueue};
    let mut world = World::new();
    world.init_resource::<Flying>();
    world.init_resource::<WoundQueue>();
    let live = vec![Vec3::X];
    world.insert_resource(Grenades {
        live: live.clone(),
        blasts: live.clone(),
        warheads: live.clone(),
        trail: live.clone(),
        ..default()
    });
    world.spawn(Burst {
        age: 1.,
        life: 12.,
        motion: Motion::Scorch,
    });
    world.spawn(BlastCloud {
        origin: Vec3::ZERO,
        age: 1.,
        life: 5.,
        size: 1.,
    });
    let soldier = world.spawn_empty().id();
    let owner = WoundOwner::Remote(3);
    world.spawn((WoundMark { owner }, ChildOf(soldier)));
    let owner = WoundOwner::Dummy(0);
    let dummy = world.spawn(WoundMark { owner }).id();

    world.commands().queue(forget);
    world.flush();

    assert!(world.query::<&Burst>().iter(&world).next().is_none());
    assert!(world.query::<&BlastCloud>().iter(&world).next().is_none());
    let marks: Vec<_> = world
        .query_filtered::<Entity, With<WoundMark>>()
        .iter(&world)
        .collect();
    assert_eq!(marks, [dummy], "a target dummy keeps its marks");
    assert!(world.get_entity(soldier).is_ok());
    let grenades = world.resource::<Grenades>();
    assert!(grenades.blasts.is_empty() && grenades.warheads.is_empty());
    assert!(grenades.trail.is_empty());
    assert_eq!(grenades.live, live, "grenades follow the recording");
}
