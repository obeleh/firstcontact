//! Foaming jets that shoot straight up from a fountain's floor.
//!
//! Each fountain draws its jets with two meshes, so a square full of water
//! costs two draws: the foam holds the churning columns and every falling
//! drop, the mist the thin froth spreading from their feet.
//! [`animate`] moves the vertices. All of it is visual.

use crate::sim::Player;
use crate::sim::maps::PlumeData;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use std::f32::consts::TAU;

/// Past this distance the water stands still.
const STILL_BEYOND: f32 = 55.;
const GRAVITY: f32 = 9.81;
const SIDES: usize = 14;
/// Rings of the froth where a column falls back on the floor.
const FROTH: usize = 5;

/// One jet, relative to its fountain.
#[derive(Clone, Copy)]
struct Plume {
    foot: Vec3,
    height: f32,
    seed: f32,
}

impl Plume {
    fn rings(&self) -> usize {
        ((self.height / 0.03) as usize).clamp(11, 72)
    }

    fn drops(&self) -> usize {
        60 + (230. * self.height) as usize
    }

    /// How high the water reaches at time `t`: pumps never run quite even.
    fn top(&self, t: f32) -> f32 {
        let s = self.seed;
        self.height
            * (0.93
                + 0.045 * (t * 5.3 + s).sin()
                + 0.03 * (t * 8.9 + 2.3 * s).sin()
                + 0.03 * (t * 1.7 + 0.7 * s).sin())
    }

    /// The axis leans and wavers a little, more so near the top.
    fn axis(&self, v: f32, t: f32) -> Vec3 {
        let (s, reach) = (self.seed, 0.03 * self.height * v * v);
        self.foot
            + vec3(
                reach * (0.4 + (t * 1.3 + s).sin()),
                0.,
                reach * (t * 1.1 + 1.9 * s).cos(),
            )
    }

    /// Lumps of foam that ride up with the water, between about -1 and 1.
    fn lump(&self, turn: f32, y: f32, t: f32) -> f32 {
        let (s, q) = (self.seed, y * 11. - t * 11.);
        0.36 * (2. * turn + q + s).sin()
            + 0.30 * (3. * turn - 1.7 * q + 2. * s).sin()
            + 0.24 * (5. * turn + 2.9 * q + 3. * s).sin()
            + 0.20 * (7. * turn - 4.3 * q + 5. * s).sin()
    }

    /// Coarse froth on side `k`, between -1 and 1, that races up the column.
    fn froth(&self, k: usize, y: f32, t: f32) -> f32 {
        let q = y * 26. - t * 13. + self.seed * 5.;
        let (cell, side) = (q.floor(), k as f32 * 7.7 + self.seed);
        let value = |c: f32| 2. * hash(side + 1.37 * c.rem_euclid(97.)) - 1.;
        value(cell).lerp(value(cell + 1.), q - cell)
    }

    /// The smooth radius at fraction `v` of the height. A bubbler is a stout
    /// mound; a tall jet leaves thin and breaks into a wide crown.
    fn radius(&self, v: f32) -> f32 {
        let tall = ((self.height - 0.45) / 0.9).clamp(0., 1.);
        let stout = 1.25 - 0.55 * v;
        let slim = 0.50 + 0.85 * v * v;
        let cap = (1. - ((v - 0.86) / 0.14).max(0.).powi(2)).max(0.).sqrt();
        (0.040 + 0.018 * self.height) * (stout + (slim - stout) * tall) * cap
    }
}

/// A fountain's jets, moved by [`animate`].
#[derive(Component)]
pub(super) struct Plumes {
    foam: Handle<Mesh>,
    mist: Handle<Mesh>,
    jets: Vec<Plume>,
}

/// Vertices of one mesh, rebuilt for every frame. The triangles never change.
#[derive(Default)]
struct Shape {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Shape {
    fn push(&mut self, position: Vec3, normal: Vec3, color: [f32; 4]) {
        self.positions.push(position.to_array());
        self.normals.push(normal.to_array());
        self.colors.push(color);
    }

    /// Hands the vertices to a mesh made from an earlier shape.
    fn store(self, mesh: &mut Mesh) {
        for (attribute, values) in [
            (Mesh::ATTRIBUTE_POSITION, self.positions.into()),
            (Mesh::ATTRIBUTE_NORMAL, self.normals.into()),
            (Mesh::ATTRIBUTE_COLOR, self.colors.into()),
        ] {
            let values: VertexAttributeValues = values;
            mesh.insert_attribute(attribute, values);
        }
    }

    fn mesh(self, indices: Vec<u32>) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        self.store(&mut mesh);
        mesh.with_inserted_indices(Indices::U32(indices))
    }
}

/// A fixed pseudo-random value in `0..1` for `k`.
fn hash(k: f32) -> f32 {
    ((k * 12.9898).sin() * 43_758.547).rem_euclid(1.)
}

/// A column of churning foam.
fn column(shape: &mut Shape, plume: &Plume, t: f32) {
    let (rings, top) = (plume.rings(), plume.top(t));
    for i in 0..=rings {
        let v = i as f32 / rings as f32;
        let axis = plume.axis(v, t);
        let radius = plume.radius(v);
        for k in 0..SIDES {
            let turn = k as f32 / SIDES as f32 * TAU;
            let lump = plume.lump(turn, v * top, t);
            // Torn off in shreds near the top, smooth at the nozzle.
            let froth = plume.froth(k, v * top, t);
            let lump = 0.6 * lump + 0.75 * froth;
            let ragged = 0.22 + 0.42 * v;
            let (sin, cos) = turn.sin_cos();
            let out = vec3(cos, 0., sin);
            let up = v * top + 0.35 * radius * lump * v;
            let next = plume.froth((k + 1) % SIDES, v * top, t);
            let ahead = 0.75 * (next - froth);
            let normal = out - 1.2 * ragged * ahead * vec3(-sin, 0., cos)
                + Vec3::Y * (0.75 + 0.35 * lump + v.powi(8));
            // Air bubbles are white; the hollows between them look blue-grey.
            let bright = (0.95 + 0.14 * lump).clamp(0.74, 1.);
            shape.push(
                axis + out * radius * (1. + ragged * lump) + Vec3::Y * up,
                normal.normalize(),
                [bright * 0.96, bright * 0.985, bright, 1.],
            );
        }
    }
}

/// Drop `i` of a jet: thrown off the column, stretched along its fall.
fn drop(shape: &mut Shape, plume: &Plume, i: usize, t: f32) {
    let k = plume.seed * 31.7 + i as f32 * 7.31;
    let splash = i.is_multiple_of(4);
    let reach = plume.height.sqrt();
    let (from, rise, out) = if splash {
        // Thrown up from the wet floor.
        (0., 0.6 + 0.9 * hash(k), 0.15 + 0.45 * hash(k + 0.3))
    } else {
        (
            plume.height * (0.45 + 0.5 * hash(k)),
            0.9 * reach * hash(k + 0.1),
            reach * (0.06 + 0.42 * hash(k + 0.3).powi(2)),
        )
    };
    let flight = (rise + (rise * rise + 2. * GRAVITY * from).sqrt()) / GRAVITY;
    let clock = t / flight + hash(k + 0.7);
    let since = clock.fract() * flight;
    // Every trip leaves in another direction.
    let turn = TAU * hash(k + 1.9 + (clock.floor() * 0.618).fract());
    let away = vec3(turn.cos(), 0., turn.sin());
    let start = 0.6 * plume.radius(from / plume.height * 0.9) + if splash { 0.05 } else { 0. };
    let at = plume.axis(from / plume.height, t)
        + away * (start + out * since)
        + Vec3::Y * (from + rise * since - 0.5 * GRAVITY * since * since).max(0.);
    let velocity = away * out + Vec3::Y * (rise - GRAVITY * since);
    let along = velocity.normalize_or(Vec3::NEG_Y);
    let side = along.any_orthonormal_vector();
    let other = along.cross(side);
    // Clots of foam tear off the column and break up as they fall.
    let clot = if splash {
        1.
    } else {
        1. + 4.5 * (-since * 7.).exp()
    };
    let thick = (0.0024 + 0.0044 * hash(k + 2.7).powi(2)) * clot;
    let long = thick + 0.0055 * velocity.length();
    for (dir, size) in [
        (along, long),
        (-along, long),
        (side, thick),
        (-side, thick),
        (other, thick),
        (-other, thick),
    ] {
        shape.push(
            at + dir * size,
            (dir + 0.9 * Vec3::Y).normalize_or(Vec3::Y),
            [0.96, 0.98, 1., 1.],
        );
    }
}

fn foam(jets: &[Plume], t: f32) -> Shape {
    let mut shape = Shape::default();
    for plume in jets {
        column(&mut shape, plume, t);
        for i in 0..plume.drops() {
            drop(&mut shape, plume, i, t);
        }
    }
    shape
}

/// Joins `rings + 1` rows of [`SIDES`] vertices, starting at `first`.
fn tube(indices: &mut Vec<u32>, first: u32, rings: usize) {
    let sides = SIDES as u32;
    for i in 0..rings as u32 {
        for k in 0..sides {
            let (a, b) = (first + i * sides + k, first + i * sides + (k + 1) % sides);
            indices.extend([a, a + sides, b, b, a + sides, b + sides]);
        }
    }
}

fn foam_indices(jets: &[Plume]) -> Vec<u32> {
    let mut indices = Vec::new();
    let mut first = 0;
    for plume in jets {
        tube(&mut indices, first, plume.rings());
        first += ((plume.rings() + 1) * SIDES) as u32;
        for _ in 0..plume.drops() {
            for (a, b) in [(2, 4), (4, 3), (3, 5), (5, 2)] {
                let [tip, tail, a, b] = [0, 1, a, b].map(|i| first + i);
                indices.extend([tip, a, b, tail, b, a]);
            }
            first += 6;
        }
    }
    indices
}

fn mist(jets: &[Plume], t: f32) -> Shape {
    let mut shape = Shape::default();
    for plume in jets {
        // Froth spreading from the foot, uneven and gone at its edge.
        let wide = 0.10 + 0.10 * plume.height.sqrt();
        for i in 0..=FROTH {
            let v = i as f32 / FROTH as f32;
            for k in 0..SIDES {
                let turn = k as f32 / SIDES as f32 * TAU;
                let lump = plume.lump(turn, 0.6 - 1.2 * v, 0.55 * t);
                let (sin, cos) = turn.sin_cos();
                let r = wide * v * (1. + 0.30 * lump);
                shape.push(
                    plume.foot + vec3(cos * r, 0.012 + 0.012 * (1. - v), sin * r),
                    Vec3::Y,
                    [
                        0.95,
                        0.98,
                        1.,
                        (0.85 * (1. - v) * (0.8 + 0.5 * lump)).clamp(0., 1.),
                    ],
                );
            }
        }
    }
    shape
}

fn mist_indices(jets: &[Plume]) -> Vec<u32> {
    let mut indices = Vec::new();
    let mut first = 0;
    for _ in jets {
        tube(&mut indices, first, FROTH);
        first += ((FROTH + 1) * SIDES) as u32;
    }
    indices
}

/// Spawns the jets of a fountain whose water lies at `centre`.
pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    centre: Vec3,
    plumes: &[PlumeData],
) {
    if plumes.is_empty() {
        return;
    }
    let jets: Vec<Plume> = (0..)
        .zip(plumes)
        .map(|(i, p)| Plume {
            foot: Vec3::from_array(p.pos) - centre,
            height: p.height,
            seed: i as f32 * 2.399 + 0.6,
        })
        .collect();
    let foam = meshes.add(foam(&jets, 0.).mesh(foam_indices(&jets)));
    let mist = meshes.add(mist(&jets, 0.).mesh(mist_indices(&jets)));
    let white = StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.75,
        reflectance: 0.3,
        ..default()
    };
    let veil = StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..white.clone()
    };
    commands
        .spawn((
            Transform::from_translation(centre),
            Visibility::default(),
            Plumes {
                foam: foam.clone(),
                mist: mist.clone(),
                jets,
            },
        ))
        .with_children(|parent| {
            parent.spawn((Mesh3d(foam), MeshMaterial3d(materials.add(white))));
            parent.spawn((
                Mesh3d(mist),
                MeshMaterial3d(materials.add(veil)),
                NotShadowCaster,
            ));
        });
}

/// Moves the water of every jet within sight of the player.
pub(super) fn animate(
    time: Res<Time>,
    player: Res<Player>,
    plumes: Query<(&GlobalTransform, &Plumes)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (eye, t) = (player.eye(), time.elapsed_secs());
    for (at, plumes) in &plumes {
        if eye.distance(at.translation()) > STILL_BEYOND {
            continue;
        }
        if let Some(mut mesh) = meshes.get_mut(&plumes.foam) {
            foam(&plumes.jets, t).store(&mut mesh);
        }
        if let Some(mut mesh) = meshes.get_mut(&plumes.mist) {
            mist(&plumes.jets, t).store(&mut mesh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jets_stay_whole_above_the_floor_and_near_their_height() {
        let jets = [(0., 2.3), (0.8, 0.6), (1.3, 0.25)].map(|(x, height)| Plume {
            foot: vec3(x, 0., 0.),
            height,
            seed: x + 1.,
        });
        let (solid, thin) = (foam_indices(&jets), mist_indices(&jets));
        for i in 0..200 {
            let t = i as f32 * 0.137;
            for (shape, indices) in [(foam(&jets, t), &solid), (mist(&jets, t), &thin)] {
                let last = *indices.iter().max().unwrap() as usize;
                assert_eq!(last + 1, shape.positions.len());
                assert_eq!(shape.normals.len(), shape.positions.len());
                assert_eq!(shape.colors.len(), shape.positions.len());
                for p in &shape.positions {
                    let p = Vec3::from_array(*p);
                    assert!(p.is_finite() && p.y > -0.06 && p.y < 3., "{p} at {t}");
                    assert!(p.x.abs() < 3. && p.z.abs() < 1.7, "{p} at {t}");
                }
            }
            for plume in &jets {
                assert!((0.8..1.1).contains(&(plume.top(t) / plume.height)));
            }
        }
    }

    #[test]
    fn foam_moves_between_frames() {
        let jets = [Plume {
            foot: Vec3::ZERO,
            height: 1.,
            seed: 1.,
        }];
        assert_ne!(foam(&jets, 1.).positions, foam(&jets, 1.016).positions);
    }
}
