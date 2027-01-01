//! Soft growth that a passing round sets swaying, and petals drifting under
//! flowering canopies (#758). Both are visual only: rounds still pass
//! through every decoration, and nothing here reaches the simulation.
use super::*;
use crate::sim::maps::{Decoration, PetalFall, Sway};
use std::f32::consts::TAU;

/// How near a round must pass a stalk, spray or flower to move it.
const REACH: f32 = 1.2;
/// How far the free end of a growth is pushed by a round that grazes it.
const PUSH: f32 = 0.8;
/// The largest angle a kick swings a growth through, in radians.
const MAX_SWING: f32 = 0.3;
/// The decay time of a swing; it is back at rest after `SETTLE` of these.
const DECAY: f32 = 0.6;
const SETTLE: f32 = 6.;
/// Passes farther than this from the eye are not worth a look.
const VIEW: f32 = 120.;

/// A swaying decoration's rest pose and its current swing, if any.
#[derive(Component, Clone, Debug)]
pub(super) struct Rustle {
    rest: Transform,
    /// The fixed end: the foot of a stalk or the top of a hanging spray.
    pivot: Vec3,
    /// The free end.
    tip: Vec3,
    radius: f32,
    kick: Option<Kick>,
}

#[derive(Clone, Copy, Debug)]
struct Kick {
    axis: Vec3,
    swing: f32,
    rate: f32,
    start: f32,
}

impl Kick {
    fn envelope(&self, now: f32) -> f32 {
        self.swing * (-(now - self.start).max(0.) / DECAY).exp()
    }
}

impl Rustle {
    pub fn new(prop: &Decoration, sway: Sway) -> Self {
        let rest = Transform::from_translation(Vec3::from_array(prop.pos))
            .with_rotation(Quat::from_array(prop.rot))
            .with_scale(Vec3::from_array(prop.mesh_scale()));
        let half = rest.rotation * Vec3::Y * (prop.size[1].abs() * 0.5);
        let (pivot, tip) = match sway {
            Sway::Stem => (rest.translation - half, rest.translation + half),
            Sway::Hang => (rest.translation + half, rest.translation - half),
        };
        Self {
            rest,
            pivot,
            tip,
            radius: prop.size[0].abs().max(prop.size[2].abs()) * 0.5,
            kick: None,
        }
    }

    /// Sets the growth swinging if the round from `muzzle` to where it
    /// stopped, `stop`, passed near it while flying the stretch `flown`
    /// (metres from the muzzle). Growth past the stop is left alone.
    pub fn kick(&mut self, muzzle: Vec3, stop: Vec3, flown: (f32, f32), now: f32) -> bool {
        let line = stop - muzzle;
        let Some(along) = line.try_normalize() else {
            return false;
        };
        let (on_line, on_growth) = closest_points(muzzle, stop, self.pivot, self.tip);
        if (on_growth - stop).dot(along) > 0. {
            return false;
        }
        let reached = on_line.distance(muzzle);
        if reached <= flown.0 || reached > flown.1 {
            return false;
        }
        let gap = (on_growth.distance(on_line) - self.radius).max(0.);
        if gap >= REACH {
            return false;
        }
        let length = self.pivot.distance(self.tip).max(0.1);
        let stem = (self.tip - self.pivot) / length;
        // Pushed away from the round's line and along with its wake.
        let away = (on_growth - on_line).normalize_or_zero() + along * 0.5;
        let Some(push) = (away - stem * away.dot(stem)).try_normalize() else {
            return false;
        };
        let closeness = 1. - gap / REACH;
        let swing = (PUSH * closeness / length).min(MAX_SWING);
        if self.kick.is_some_and(|k| k.envelope(now) >= swing) {
            return true;
        }
        self.kick = Some(Kick {
            axis: stem.cross(push).normalize(),
            swing,
            // Long stalks sway slowly, flowers quickly.
            rate: std::f32::consts::TAU * (1.2 / length.sqrt()).clamp(0.8, 4.),
            start: now,
        });
        true
    }

    /// The pose at `now`; the rest pose once the swing has died away.
    pub fn pose(&mut self, now: f32) -> Transform {
        let Some(kick) = self.kick else {
            return self.rest;
        };
        let t = (now - kick.start).max(0.);
        if t > SETTLE * DECAY {
            self.kick = None;
            return self.rest;
        }
        let angle = kick.envelope(now) * (kick.rate * t).sin();
        let turn = Quat::from_axis_angle(kick.axis, angle);
        Transform {
            translation: self.pivot + turn * (self.rest.translation - self.pivot),
            rotation: turn * self.rest.rotation,
            scale: self.rest.scale,
        }
    }

    fn swinging(&self) -> bool {
        self.kick.is_some()
    }
}

/// The closest points between segments `a0..a1` and `b0..b1`.
fn closest_points(a0: Vec3, a1: Vec3, b0: Vec3, b1: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, r) = (a1 - a0, b1 - b0, a0 - b0);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let (s, t) = if a <= f32::EPSILON && e <= f32::EPSILON {
        (0., 0.)
    } else if a <= f32::EPSILON {
        (0., (f / e).clamp(0., 1.))
    } else {
        let c = d1.dot(r);
        if e <= f32::EPSILON {
            ((-c / a).clamp(0., 1.), 0.)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > f32::EPSILON {
                ((b * f - c * e) / denom).clamp(0., 1.)
            } else {
                0.
            };
            let mut t = (b * s + f) / e;
            if t < 0. {
                t = 0.;
                s = (-c / a).clamp(0., 1.);
            } else if t > 1. {
                t = 1.;
                s = ((b - c) / a).clamp(0., 1.);
            }
            (s, t)
        }
    };
    (a0 + d1 * s, b0 + d2 * t)
}

/// Whether a round's path comes within view of the eye at all.
fn in_view(eye: Vec3, muzzle: Vec3, stop: Vec3) -> bool {
    let (on_line, _) = closest_points(muzzle, stop, eye, eye);
    on_line.distance_squared(eye) < VIEW * VIEW
}

/// A round in flight, for the growth it passes to sway (#758).
#[derive(Clone, Copy, Debug)]
pub(super) struct Pass {
    pub key: (u64, u64),
    pub muzzle: Vec3,
    /// Where the round stops; moved when the server says where it landed.
    pub stop: Vec3,
    speed: f32,
    /// When the round was first seen in flight, by the frame clock.
    fired: Option<f32>,
    /// How far from the muzzle the growth has already been swung.
    swept: f32,
}

impl Pass {
    pub fn new(key: (u64, u64), muzzle: Vec3, stop: Vec3, speed: f32) -> Self {
        Self {
            key,
            muzzle,
            stop,
            speed,
            fired: None,
            swept: f32::NEG_INFINITY,
        }
    }

    /// How far the round has flown by `now`, at the speed its tracer
    /// shows, so the growth moves as the streak goes by.
    fn flown(&mut self, now: f32) -> f32 {
        let fired = *self.fired.get_or_insert(now);
        let length = self.muzzle.distance(self.stop);
        let speed = self.speed.min(length / TRACER_MIN_LIFE);
        (speed * (now - fired).max(0.)).min(length)
    }

    fn done(&self) -> bool {
        self.swept >= self.muzzle.distance(self.stop)
    }
}

/// Swings the growth each round in flight has reached since the last
/// frame, then moves every swinging growth. Idle when nothing is swinging
/// and no round is in flight.
pub(super) fn rustle(
    time: Res<Time>,
    player: Res<Player>,
    mut controls: ResMut<Controls>,
    mut growth: Query<(&mut Transform, &mut Rustle)>,
    mut swinging: Local<bool>,
) {
    if controls.passes.is_empty() && !*swinging {
        return;
    }
    let now = time.elapsed_secs();
    let eye = player.eye();
    let mut sweeps = Vec::new();
    controls.passes.retain_mut(|pass| {
        let flown = pass.flown(now);
        if flown > pass.swept && in_view(eye, pass.muzzle, pass.stop) {
            sweeps.push((pass.muzzle, pass.stop, (pass.swept, flown)));
        }
        pass.swept = pass.swept.max(flown);
        !pass.done()
    });
    if sweeps.is_empty() && !*swinging {
        return;
    }
    let mut any = false;
    for (mut transform, mut rustle) in &mut growth {
        for &(muzzle, stop, flown) in &sweeps {
            rustle.kick(muzzle, stop, flown, now);
        }
        if rustle.swinging() {
            *transform = rustle.pose(now);
            any |= rustle.swinging();
        }
    }
    *swinging = any;
}

/// Petals in the air under each canopy at a time.
pub(super) const PETALS_PER_FALL: usize = 6;
/// How fast a petal sinks, in metres a second.
const FALL_SPEED: f32 = 0.55;
/// Petals farther than this from the eye are hidden and left still.
const PETAL_VIEW: f32 = 70.;
const PETAL_SIZE: Vec3 = Vec3::new(0.07, 0.006, 0.05);

/// One petal of a canopy, whose place follows from the time alone, so it
/// needs no state and starts again at the top once it reaches the ground.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct Petal {
    fall: PetalFall,
    seed: f32,
}

impl Petal {
    pub fn pose(&self, time: f32) -> Transform {
        let fall = &self.fall;
        let seed = self.seed;
        let period = fall.height / FALL_SPEED;
        let sunk = (time / period + seed).fract();
        let base = Vec3::from_array(fall.pos);
        let a = seed * 43.7 + time * 0.21;
        let r = fall.radius * (seed * 17.3).fract().sqrt() * 0.85;
        // A sideways flutter on top of a slow spiral, within the canopy.
        let flutter = 0.15 * fall.radius.min(2.) * (time * 1.3 + seed * 20.).sin();
        let (sin, cos) = a.sin_cos();
        let at = base
            + Vec3::new(
                cos * (r + flutter),
                fall.height * (1. - sunk),
                sin * (r + flutter),
            );
        let tumble = Quat::from_euler(
            EulerRot::XYZ,
            time * 2.1 + seed * 9.,
            time * 0.9 + seed * 5.,
            time * 2.9 + seed * 3.,
        );
        Transform::from_translation(at)
            .with_rotation(tumble)
            .with_scale(PETAL_SIZE)
    }
}

/// Adds the drifting petals of a map's canopies.
pub(super) fn spawn_petals(
    commands: &mut ChildSpawnerCommands,
    cube: &Handle<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    falls: &[PetalFall],
) {
    if falls.is_empty() {
        return;
    }
    let tints = [0xF6D3DC, 0xF2C1CF, 0xFBE6EA].map(|rgb| {
        materials.add(StandardMaterial {
            base_color: scene::color(rgb),
            perceptual_roughness: 0.8,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    });
    for (i, fall) in falls.iter().enumerate() {
        for k in 0..PETALS_PER_FALL {
            let petal = Petal {
                fall: *fall,
                seed: ((i * PETALS_PER_FALL + k) as f32 * 0.618_034).fract(),
            };
            commands.spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(tints[k % tints.len()].clone()),
                petal.pose(0.),
                petal,
                Visibility::Hidden,
                bevy::light::NotShadowCaster,
            ));
        }
    }
}

/// Fallen petals lying on the moss under each canopy (#988).
const FALLEN_PER_FALL: usize = 3200;
/// Fallen petals fade out beyond this distance, where the ground tint
/// under the canopy carries them.
const FALLEN_VIEW: f32 = 55.;

fn unit_hash(n: f32) -> f32 {
    ((n * 12.989_8).sin() * 43_758.547).fract().abs()
}

/// Where fallen petals lie under one canopy: as many as fit on the terrain
/// near its foot, gathered into drifts on the lee side like the ground tint,
/// and kept off trodden paths. Positions are relative to the canopy foot.
pub(super) fn fallen_petals(
    fall: &PetalFall,
    seed: usize,
    ground: impl Fn(f32, f32) -> Option<(f32, Vec3, f32)>,
) -> Vec<(Vec3, Vec3, f32, f32)> {
    let reach = fall.radius * 1.6;
    let foot = Vec3::from_array(fall.pos);
    let centre = foot.xz() - vec2(0., 0.6);
    let mut n = seed as f32 * 7919.;
    let mut next = || {
        n += 1.;
        unit_hash(n)
    };
    // Drifts where the wind left them; the rest are strewn thinly.
    let drifts: Vec<Vec2> = (0..9)
        .map(|_| {
            let (a, r) = (next() * TAU, reach * 0.75 * next().sqrt());
            centre + r * Vec2::from_angle(a)
        })
        .collect();
    let mut petals = Vec::with_capacity(FALLEN_PER_FALL);
    for _ in 0..FALLEN_PER_FALL * 3 {
        if petals.len() == FALLEN_PER_FALL {
            break;
        }
        let at = if next() < 0.7 {
            let d = drifts[(next() * drifts.len() as f32) as usize % drifts.len()];
            // Box-Muller: a soft-edged drift about half a metre across.
            let (u, v) = (next().max(1e-4), next());
            d + 0.45 * (-2. * u.ln()).sqrt() * Vec2::from_angle(v * TAU)
        } else {
            centre + reach * next().sqrt() * Vec2::from_angle(next() * TAU)
        };
        let d = at.distance(centre) / reach;
        if d >= 1. || next() > 1. - d * d {
            continue;
        }
        let Some((y, normal, worn)) = ground(at.x, at.y) else {
            continue;
        };
        if (y - foot.y).abs() > 0.8 || next() < worn * 1.5 {
            continue;
        }
        let local = vec3(at.x, y + 0.006 + 0.004 * next(), at.y) - foot;
        petals.push((local, normal, next() * TAU, next()));
    }
    petals
}

/// Lays the fallen petals of a map's canopies on the ground, one mesh per canopy.
pub(super) fn spawn_fallen_petals(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    falls: &[PetalFall],
    ground: impl Fn(f32, f32) -> Option<(f32, Vec3, f32)>,
) {
    if falls.is_empty() {
        return;
    }
    let material = materials.add(StandardMaterial {
        perceptual_roughness: 0.8,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let tints = [0xF4B6C8, 0xEEA0B6, 0xF8CCD8, 0xE6A4B2].map(|rgb| scene::color(rgb).to_linear());
    for (i, fall) in falls.iter().enumerate() {
        let petals = fallen_petals(fall, i, &ground);
        if petals.is_empty() {
            continue;
        }
        let (mut positions, mut normals, mut colors, mut indices) =
            (vec![], vec![], vec![], vec![]);
        for (k, &(at, normal, turn, size)) in petals.iter().enumerate() {
            // A petal is a little curled lozenge: longer than wide, its
            // tip lifted off the moss, and the oldest browning at the edge.
            let along = Quat::from_rotation_arc(Vec3::Y, normal) * Quat::from_rotation_y(turn);
            let (l, w) = (0.06 + 0.035 * size, 0.04 + 0.02 * size);
            let base = positions.len() as u32;
            for p in [
                vec3(l / 2., 0.006, 0.),
                vec3(0., 0., w / 2.),
                vec3(-l / 2., 0.002, 0.),
                vec3(0., 0., -w / 2.),
            ] {
                positions.push((at + along * p).to_array());
                normals.push(normal.to_array());
                let c = tints[k % tints.len()] * (0.9 + 0.15 * size);
                colors.push([c.red, c.green, c.blue, 1.]);
            }
            indices.extend([0, 2, 1, 0, 3, 2].map(|j| base + j));
        }
        let mesh = Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices));
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(Vec3::from_array(fall.pos)),
            bevy::camera::visibility::VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: FALLEN_VIEW - 10.0..FALLEN_VIEW,
                use_aabb: false,
            },
            bevy::light::NotShadowCaster,
        ));
    }
}

/// Lets the petals near the player fall; hides the rest.
pub(super) fn drift(
    time: Res<Time>,
    player: Res<Player>,
    mut petals: Query<(&mut Transform, &mut Visibility, &Petal)>,
) {
    let eye = player.eye();
    let now = time.elapsed_secs();
    for (mut transform, mut visibility, petal) in &mut petals {
        let near = Vec3::from_array(petal.fall.pos).distance_squared(eye) < PETAL_VIEW * PETAL_VIEW;
        let shown = if near {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != shown {
            *visibility = shown;
        }
        if near {
            *transform = petal.pose(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::maps::{DecorationMaterial, Shape};

    const ALL: (f32, f32) = (f32::NEG_INFINITY, f32::INFINITY);

    fn growth(shape: Shape, pos: Vec3, size: Vec3, sway: Sway) -> Rustle {
        let prop = Decoration {
            shape,
            material: DecorationMaterial {
                opacity: None,
                color: 0x88AA44,
                roughness: 0.9,
                metallic: 0.,
                emissive: None,
                texture: None,
            },
            pos: pos.to_array(),
            size: size.to_array(),
            rot: [0., 0., 0., 1.],
            texture_repeats: None,
            sway: Some(sway),
        };
        Rustle::new(&prop, sway)
    }

    /// A 10 m bamboo stalk standing at the origin.
    fn stalk() -> Rustle {
        growth(
            Shape::Cylinder,
            vec3(0., 5., 0.),
            vec3(0.1, 10., 0.1),
            Sway::Stem,
        )
    }

    fn largest_move(rustle: &mut Rustle, from: f32, to: f32) -> f32 {
        let rest = rustle.rest;
        (0..=((to - from) * 60.) as usize)
            .map(|i| {
                let pose = rustle.pose(from + i as f32 / 60.);
                // The tip's travel shows the swing best.
                let tip = pose.transform_point(Vec3::Y * 0.5);
                tip.distance(rest.transform_point(Vec3::Y * 0.5))
            })
            .fold(0., f32::max)
    }

    #[test]
    fn a_round_past_a_stalk_sets_it_swaying_and_it_settles_back_to_rest() {
        let mut bamboo = stalk();
        // Passes 0.5 m from the stalk at head height, stopping well beyond.
        assert!(bamboo.kick(vec3(-50., 1.6, 0.5), vec3(50., 1.6, 0.5), ALL, 10.));
        let moved = largest_move(&mut bamboo, 10., 11.);
        assert!(moved > 0.15 && moved < 1.5, "the top moved {moved} m");
        // The foot stays put while it sways.
        let foot = bamboo.pose(10.2).transform_point(Vec3::Y * -0.5);
        assert!(foot.distance(Vec3::ZERO) < 1e-3, "foot at {foot}");
        // It dies away and comes back exactly to rest.
        let late = largest_move(&mut bamboo, 12.5, 13.);
        assert!(late < moved * 0.1, "still {late} m after 2.5 s");
        assert_eq!(bamboo.pose(20.), bamboo.rest);
        assert!(!bamboo.swinging());
    }

    #[test]
    fn a_nearer_round_swings_it_harder_and_a_distant_one_not_at_all() {
        let swing = |offset: f32| {
            let mut bamboo = stalk();
            bamboo.kick(vec3(-50., 2., offset), vec3(50., 2., offset), ALL, 0.);
            largest_move(&mut bamboo, 0., 1.5)
        };
        let (through, near, far) = (swing(0.), swing(0.8), swing(1.6));
        assert!(through > near && near > 0., "{through} > {near} > 0");
        assert_eq!(far, 0.);
    }

    #[test]
    fn growth_past_where_the_round_stopped_is_left_alone() {
        // The round stops against a rock 3 m short of the stalk.
        let mut bamboo = stalk();
        assert!(!bamboo.kick(vec3(-50., 2., 0.), vec3(-3., 2., 0.), ALL, 0.));
        assert_eq!(largest_move(&mut bamboo, 0., 2.), 0.);
        // A round stopping just past it does move it.
        assert!(bamboo.kick(vec3(-50., 2., 0.), vec3(0.6, 2., 0.), ALL, 0.));
    }

    #[test]
    fn a_hanging_spray_swings_from_its_top() {
        let mut spray = growth(Shape::Box, vec3(0., 3., 0.), vec3(0.1, 2., 0.1), Sway::Hang);
        assert!(spray.kick(vec3(0.3, 2.5, -40.), vec3(0.3, 2.5, 40.), ALL, 0.));
        let pose = spray.pose(0.15);
        let top = pose.transform_point(Vec3::Y * 0.5);
        let bottom = pose.transform_point(Vec3::Y * -0.5);
        assert!(top.distance(vec3(0., 4., 0.)) < 1e-3, "top at {top}");
        assert!(
            bottom.distance(vec3(0., 2., 0.)) > 0.05,
            "bottom at {bottom}"
        );
        // The free end moves with the round, along +Z.
        assert!(bottom.z > 0., "bottom at {bottom}");
    }

    #[test]
    fn a_weaker_second_round_does_not_cut_a_strong_swing_short() {
        let mut bamboo = stalk();
        bamboo.kick(vec3(-50., 2., 0.), vec3(50., 2., 0.), ALL, 0.);
        let strong = largest_move(&mut bamboo.clone(), 0.1, 1.);
        bamboo.kick(vec3(-50., 2., 1.1), vec3(50., 2., 1.1), ALL, 0.1);
        assert_eq!(largest_move(&mut bamboo, 0.1, 1.), strong);
    }

    #[test]
    fn a_replicated_round_sways_growth_as_it_flies_by_up_to_where_it_landed() {
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(Player::default());
        world.insert_resource(Controls::default());
        // One system throughout, so it remembers what is still swinging.
        let system = world.register_system(rustle);
        // Stalks 1 m beside the line of fire, 20, 60 and 100 m out.
        let stalks: Vec<Entity> = [20., 60., 100.]
            .map(|d| {
                let r = growth(
                    Shape::Cylinder,
                    vec3(1., 5., -d),
                    vec3(0.1, 10., 0.1),
                    Sway::Stem,
                );
                world.spawn((r.rest, r)).id()
            })
            .into();
        let rests: Vec<Transform> = stalks
            .iter()
            .map(|&e| *world.get::<Transform>(e).unwrap())
            .collect();
        let moved = |world: &World| -> Vec<bool> {
            stalks
                .iter()
                .zip(&rests)
                .map(|(&e, rest)| world.get::<Transform>(e).unwrap() != rest)
                .collect()
        };
        // Another player's round, without a tracer, flies 150 m down -Z;
        // the server then says it struck someone 80 m out.
        let shot = Range::layout().shoot(vec3(0., 1.6, 0.), Quat::IDENTITY, sim::MUZZLE);
        let fired = Shot {
            tracer: false,
            muzzle: vec3(0., 2., 0.),
            end: vec3(0., 2., -150.),
            hit: None,
            ..shot
        };
        let step = move |world: &mut World, dt: f32| {
            world
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(dt));
            world.run_system(system).unwrap();
        };
        world
            .resource_mut::<Controls>()
            .fire_tracer((9, 3), fired, default());
        step(&mut world, 0.001);
        // Just out of the muzzle: nothing reached yet.
        assert_eq!(moved(&world), [false, false, false]);
        world.resource_mut::<Controls>().land_tracer(
            (9, 3),
            Shot {
                end: vec3(0., 2., -80.),
                ..fired
            },
            default(),
        );
        // At tracer speed the round reaches the first stalk after about 25 ms.
        step(&mut world, 0.03);
        step(&mut world, 0.01);
        assert_eq!(moved(&world), [true, false, false]);
        for _ in 0..10 {
            step(&mut world, 0.05);
        }
        // The stalk short of the landing sways; the one past it does not.
        assert_eq!(moved(&world), [true, true, false]);
        assert!(world.resource::<Controls>().passes.is_empty());
        // Everything is back at rest once the swing dies away.
        for _ in 0..100 {
            step(&mut world, 0.05);
        }
        assert_eq!(moved(&world), [false, false, false]);
    }

    #[test]
    fn passes_out_of_sight_are_ignored() {
        let eye = vec3(0., 1.6, 0.);
        assert!(in_view(eye, vec3(-300., 2., 50.), vec3(300., 2., 50.)));
        assert!(!in_view(eye, vec3(-300., 2., 200.), vec3(300., 2., 200.)));
    }

    #[test]
    fn fallen_petals_carpet_the_ground_under_the_canopy_but_not_the_path() {
        let fall = PetalFall {
            pos: [10., 2., -4.],
            radius: 2.5,
            height: 3.,
        };
        // A gentle slope, with a trodden path along x = 12 and a drop at z > 0.
        let ground = |x: f32, z: f32| {
            (z < 0.).then(|| {
                (
                    2. + 0.05 * x - 0.5,
                    Vec3::Y,
                    f32::from((x - 12.).abs() < 0.5),
                )
            })
        };
        let petals = fallen_petals(&fall, 3, ground);
        assert!(
            petals.len() > FALLEN_PER_FALL / 2,
            "only {} petals",
            petals.len()
        );
        assert_eq!(petals.len(), fallen_petals(&fall, 3, ground).len());
        let mut near = 0;
        for &(at, normal, ..) in &petals {
            let world = at + Vec3::from_array(fall.pos);
            let (y, ..) = ground(world.x, world.z).expect("petal off the ground");
            assert!(
                (world.y - y - 0.008).abs() < 0.003,
                "petal at {world} floats"
            );
            assert!(
                (world.x - 12.).abs() >= 0.5,
                "petal at {world} lies on the path"
            );
            assert!(world.xz().distance(vec2(10., -4.6)) < 2.5 * 1.6);
            assert_eq!(normal, Vec3::Y);
            near += usize::from(world.xz().distance(vec2(10., -4.6)) < 2.5);
        }
        // Thickest under the canopy, thinning beyond its edge.
        assert!(
            near * 3 > petals.len() * 2,
            "{near} of {} under the canopy",
            petals.len()
        );
    }

    #[test]
    fn petals_fall_within_their_canopy_and_start_again_at_the_top() {
        let fall = PetalFall {
            pos: [10., 2., -4.],
            radius: 3.,
            height: 4.,
        };
        for k in 0..PETALS_PER_FALL {
            let petal = Petal {
                fall,
                seed: (k as f32 * 0.618_034).fract(),
            };
            let mut lowest = f32::MAX;
            let mut previous = petal.pose(0.).translation;
            let mut restarted = false;
            for i in 1..(30 * 60) {
                let at = petal.pose(i as f32 / 60.).translation;
                let off = vec2(at.x - 10., at.z + 4.).length();
                assert!(off < 3. + 0.5, "petal {k} drifted {off} m out");
                assert!(at.y >= 2. && at.y <= 6. + 1e-3, "petal {k} at {at}");
                lowest = lowest.min(at.y);
                if at.y > previous.y + 1. {
                    restarted = true;
                } else {
                    // Slow enough to read as drifting, not dropping.
                    assert!(at.distance(previous) < 0.1, "petal {k} jumped at {i}");
                }
                previous = at;
            }
            assert!(lowest < 2.1, "petal {k} never reached the ground");
            assert!(restarted, "petal {k} never started again");
        }
    }
}
