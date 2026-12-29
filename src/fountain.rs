//! Moving fountain water (#513).
//!
//! A map fountain has a basin surface and jets. The surface is a fine grid
//! whose vertices rise and fall each frame: two slow crossing swells, plus
//! rings that spread out from where each jet lands. Along each jet, bright
//! droplets flow from the spout to the water, and at the landing point a
//! little spray jumps up and falls back. All of it is visual: nothing here
//! touches collision or the simulation. A clear tapering stream carries each
//! jet in one piece, so the droplets read as glints on it rather than as
//! separate blobs.

use crate::sim::Player;
use crate::sim::maps::{FountainData, JetData};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

/// Quads along each side of a basin surface.
const GRID: usize = 40;
/// Past this distance the water stops moving; ripples are sub-pixel there.
const STILL_BEYOND: f32 = 60.;
/// Droplets flowing along one jet, and spray drops at its landing point.
const DROPLETS: usize = 14;
const SPRAY: usize = 10;
const GRAVITY: f32 = 9.81;
/// How long one spray drop flies before it drops back in, in seconds.
const SPRAY_FLIGHT: f32 = 0.22;
/// Rings along a stream, and sides around it.
const STREAM_RINGS: usize = 24;
const STREAM_SIDES: usize = 10;
/// Stream radius at the spout and where it meets the water, in metres.
const STREAM_RADIUS: (f32, f32) = (0.013, 0.007);

#[derive(Clone, Copy)]
enum Rim {
    Rectangle,
    Round,
    Octagon,
}

/// A basin's water surface, moved by [`animate`].
#[derive(Component)]
pub(super) struct Surface {
    mesh: Handle<Mesh>,
    size: Vec2,
    rim: Rim,
    /// Landing points in the surface's local XZ.
    rings: Vec<Vec2>,
}

/// One drop that travels the path of `jet` once every flight time.
#[derive(Component)]
pub(super) struct Droplet {
    jet: Jet,
    phase: f32,
    /// Sideways scatter in metres, so the drops do not run in single file.
    offset: Vec3,
}

/// One drop of the spray thrown up where a jet lands.
#[derive(Component)]
pub(super) struct Spray {
    origin: Vec3,
    velocity: Vec3,
    phase: f32,
}

/// A jet's parabola: the water leaves the spout level and falls under
/// gravity onto the landing point.
#[derive(Clone, Copy)]
struct Jet {
    spout: Vec3,
    land: Vec3,
    /// Seconds from spout to water.
    flight: f32,
}

impl Jet {
    fn new(data: &JetData) -> Self {
        let (spout, land) = (Vec3::from_array(data.spout), Vec3::from_array(data.land));
        let drop = (spout.y - land.y).max(0.01);
        Self {
            spout,
            land,
            flight: (2. * drop / GRAVITY).sqrt(),
        }
    }

    /// Where the water is at fraction `s` of its flight.
    fn at(&self, s: f32) -> Vec3 {
        let flat = self.spout.lerp(self.land, s);
        Vec3::new(
            flat.x,
            self.spout.y - (self.spout.y - self.land.y) * s * s,
            flat.z,
        )
    }
}

/// Spawns `fountain` as a child of the map's visuals.
pub(super) fn spawn(
    commands: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    fountain: &FountainData,
) {
    let centre = Vec3::from_array(fountain.surface);
    let size = Vec2::from_array(fountain.size);
    let rings: Vec<Vec2> = fountain
        .jets
        .iter()
        .map(|j| Vec2::new(j.land[0] - centre.x, j.land[2] - centre.z))
        .collect();
    let rim = if fountain.octagonal {
        Rim::Octagon
    } else if fountain.round {
        Rim::Round
    } else {
        Rim::Rectangle
    };
    let mesh = meshes.add(surface_mesh(size, rim, &rings, 0.));
    let [r, g, b] = [16, 8, 0].map(|s| ((fountain.color >> s) & 0xff) as u8);
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba_u8(r, g, b, 150),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.06,
            reflectance: 0.6,
            ..default()
        })),
        Transform::from_translation(centre),
        Surface {
            mesh,
            size,
            rim,
            rings,
        },
    ));
    if fountain.jets.is_empty() {
        return;
    }
    let drop = meshes.add(Sphere::new(1.).mesh().ico(3).unwrap());
    let shine = materials.add(StandardMaterial {
        base_color: Color::srgba(0.86, 0.96, 1., 0.8),
        emissive: LinearRgba::rgb(0.12, 0.16, 0.18),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.1,
        ..default()
    });
    let stream = materials.add(StandardMaterial {
        base_color: Color::srgba(0.82, 0.93, 0.98, 0.5),
        emissive: LinearRgba::rgb(0.05, 0.07, 0.08),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.05,
        reflectance: 0.6,
        ..default()
    });
    for (j, data) in fountain.jets.iter().enumerate() {
        let jet = Jet::new(data);
        commands.spawn((
            Mesh3d(meshes.add(stream_mesh(&jet))),
            MeshMaterial3d(stream.clone()),
            Transform::default(),
        ));
        for i in 0..DROPLETS {
            let k = (j * DROPLETS + i) as f32;
            commands.spawn((
                Mesh3d(drop.clone()),
                MeshMaterial3d(shine.clone()),
                Transform::from_translation(jet.spout).with_scale(Vec3::splat(0.016)),
                Droplet {
                    jet,
                    phase: i as f32 / DROPLETS as f32 + 0.03 * hash(k),
                    offset: Vec3::new(hash(k + 0.3), hash(k + 0.6), hash(k + 0.9)) * 0.012,
                },
            ));
        }
        for i in 0..SPRAY {
            let k = (j * SPRAY + i) as f32 + 100.;
            let turn = i as f32 / SPRAY as f32 * std::f32::consts::TAU + hash(k);
            let out = 0.25 + 0.15 * hash(k + 0.5).abs();
            commands.spawn((
                Mesh3d(drop.clone()),
                MeshMaterial3d(shine.clone()),
                Transform::from_translation(jet.land).with_scale(Vec3::splat(0.006)),
                Spray {
                    origin: jet.land,
                    velocity: Vec3::new(
                        turn.cos() * out,
                        0.75 + 0.3 * hash(k + 0.2).abs(),
                        turn.sin() * out,
                    ),
                    phase: i as f32 / SPRAY as f32 + 0.1 * hash(k + 0.7),
                },
            ));
        }
    }
}

/// Moves the water of every fountain within sight of the player.
pub(super) fn animate(
    time: Res<Time>,
    player: Res<Player>,
    surfaces: Query<(&GlobalTransform, &Surface)>,
    mut droplets: Query<(&mut Transform, &Droplet), Without<Spray>>,
    mut spray: Query<(&mut Transform, &Spray), Without<Droplet>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let eye = player.eye();
    let t = time.elapsed_secs();
    for (at, surface) in &surfaces {
        if eye.distance(at.translation()) > STILL_BEYOND {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&surface.mesh) else {
            continue;
        };
        let (positions, normals) = surface_vertices(surface.size, surface.rim, &surface.rings, t);
        if let Some(VertexAttributeValues::Float32x3(p)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            *p = positions;
        }
        if let Some(VertexAttributeValues::Float32x3(n)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        {
            *n = normals;
        }
    }
    for (mut transform, drop) in &mut droplets {
        if eye.distance(drop.jet.spout) > STILL_BEYOND {
            continue;
        }
        let s = (drop.phase + t / drop.jet.flight).fract();
        // Stretch the existing drops along the parabola so the stream
        // leaves the pipe in one piece and breaks up near the basin.
        let mut tangent = drop.jet.land - drop.jet.spout;
        tangent.y *= 2. * s;
        transform.rotation = Quat::from_rotation_arc(Vec3::Y, tangent.normalize_or(Vec3::NEG_Y));
        // Thinner than the stream round them, so they glint inside the
        // water instead of standing out of it as beads.
        let r = 0.85 * (STREAM_RADIUS.0 + (STREAM_RADIUS.1 - STREAM_RADIUS.0) * s);
        transform.scale = Vec3::new(r, 0.02 + 0.03 * (1. - s * s), r);
        transform.translation = drop.jet.at(s) + drop.offset * s;
    }
    for (mut transform, drop) in &mut spray {
        if eye.distance(drop.origin) > STILL_BEYOND {
            continue;
        }
        transform.translation = spray_at(drop.origin, drop.velocity, drop.phase, t);
    }
}

/// Where a spray drop thrown from `origin` at `velocity` is at time `t`.
/// It flies for [`SPRAY_FLIGHT`], then starts over; it never dips below
/// the water it came from.
fn spray_at(origin: Vec3, velocity: Vec3, phase: f32, t: f32) -> Vec3 {
    let tau = (phase + t / SPRAY_FLIGHT).fract() * SPRAY_FLIGHT;
    let rise = velocity.y * tau - 0.5 * GRAVITY * tau * tau;
    origin + Vec3::new(velocity.x * tau, rise.max(0.), velocity.z * tau)
}

/// How far the water at local `(x, z)` stands above its rest level at time
/// `t`: two short swells crossing the basin, and a ring spreading from each
/// landing point that fades with distance.
fn height(p: Vec2, rings: &[Vec2], t: f32) -> f32 {
    let swell = 0.0025 * (p.x * 7.3 + t * 1.6).sin() * (p.y * 6.1 - t * 1.1).cos()
        + 0.0015 * ((p.x + p.y) * 11.3 - t * 2.4).sin();
    let rings: f32 = rings
        .iter()
        .map(|&c| {
            let r = p.distance(c);
            0.006 * (r * 30. - t * 10.).sin() * (-r * 1.8).exp()
        })
        .sum();
    swell + rings
}

/// The surface's vertex positions and normals at time `t`, centred on the
/// surface's rest point.
fn surface_vertices(
    size: Vec2,
    rim: Rim,
    rings: &[Vec2],
    t: f32,
) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let cell = size / GRID as f32;
    let mut positions = Vec::with_capacity((GRID + 1) * (GRID + 1));
    let mut normals = Vec::with_capacity((GRID + 1) * (GRID + 1));
    for iz in 0..=GRID {
        for ix in 0..=GRID {
            let mut p = Vec2::new(ix as f32, iz as f32) * cell - size / 2.;
            if matches!(rim, Rim::Octagon) {
                // Scale each radial line by its intersection with a diagonal
                // wall, keeping the grid intact all the way to the centre.
                let q = (p / size).abs();
                let diagonal = (q.x + q.y) * std::f32::consts::FRAC_1_SQRT_2;
                if diagonal > q.max_element() {
                    p *= q.max_element() / diagonal;
                }
            } else if matches!(rim, Rim::Round) {
                // Map the square grid to a disk without collapsing a row of
                // triangles at the centre. Sample the waves in world metres.
                let q = p * 2. / size;
                p.x *= (1. - 0.5 * q.y * q.y).sqrt();
                p.y *= (1. - 0.5 * q.x * q.x).sqrt();
            }
            let y = height(p, rings, t);
            let dx =
                height(p + Vec2::X * cell.x, rings, t) - height(p - Vec2::X * cell.x, rings, t);
            let dz =
                height(p + Vec2::Y * cell.y, rings, t) - height(p - Vec2::Y * cell.y, rings, t);
            positions.push([p.x, y, p.y]);
            normals.push(
                Vec3::new(-dx / (2. * cell.x), 1., -dz / (2. * cell.y))
                    .normalize()
                    .to_array(),
            );
        }
    }
    (positions, normals)
}

fn surface_mesh(size: Vec2, rim: Rim, rings: &[Vec2], t: f32) -> Mesh {
    let (positions, normals) = surface_vertices(size, rim, rings, t);
    let mut uvs = Vec::with_capacity(positions.len());
    for iz in 0..=GRID {
        for ix in 0..=GRID {
            uvs.push([ix as f32 / GRID as f32, iz as f32 / GRID as f32]);
        }
    }
    let mut indices = Vec::with_capacity(GRID * GRID * 6);
    for iz in 0..GRID {
        for ix in 0..GRID {
            let a = (iz * (GRID + 1) + ix) as u32;
            let (b, c) = (a + 1, a + (GRID + 1) as u32);
            // Counter-clockwise seen from above, so the face points up.
            indices.extend_from_slice(&[a, c, b, b, c, c + 1]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// A tapering tube along `jet`'s parabola, in world space.
fn stream_mesh(jet: &Jet) -> Mesh {
    let mut positions = Vec::with_capacity((STREAM_RINGS + 1) * STREAM_SIDES);
    let mut normals = Vec::with_capacity(positions.capacity());
    for i in 0..=STREAM_RINGS {
        let s = i as f32 / STREAM_RINGS as f32;
        let centre = jet.at(s);
        let mut tangent = jet.land - jet.spout;
        tangent.y = -(jet.spout.y - jet.land.y) * 2. * s;
        let tangent = tangent.normalize_or(Vec3::NEG_Y);
        let side = tangent.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(tangent);
        let radius = STREAM_RADIUS.0 + (STREAM_RADIUS.1 - STREAM_RADIUS.0) * s;
        for k in 0..STREAM_SIDES {
            let a = k as f32 / STREAM_SIDES as f32 * std::f32::consts::TAU;
            let n = side * a.cos() + up * a.sin();
            positions.push((centre + n * radius).to_array());
            normals.push(n.to_array());
        }
    }
    let mut indices = Vec::with_capacity(STREAM_RINGS * STREAM_SIDES * 6);
    for i in 0..STREAM_RINGS {
        for k in 0..STREAM_SIDES {
            let a = (i * STREAM_SIDES + k) as u32;
            let b = (i * STREAM_SIDES + (k + 1) % STREAM_SIDES) as u32;
            let (c, d) = (a + STREAM_SIDES as u32, b + STREAM_SIDES as u32);
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// A fixed pseudo-random value in `-1..1` for `k`.
fn hash(k: f32) -> f32 {
    ((k * 12.9898).sin() * 43_758.547).fract() * 2. - 1.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jet() -> Jet {
        Jet::new(&JetData {
            spout: [0.52, 1., -14.],
            land: [1.12, 0.63, -14.],
        })
    }

    #[test]
    fn a_jet_runs_from_its_spout_and_falls_onto_its_landing_point() {
        let jet = jet();
        assert!(jet.at(0.).distance(jet.spout) < 1e-5);
        assert!(jet.at(1.).distance(jet.land) < 1e-5);
        // It leaves level and falls ever faster, so it is still high at
        // half way.
        let mid = jet.at(0.5);
        assert!(mid.y > (jet.spout.y + jet.land.y) / 2., "{mid}");
        // A 0.37 m fall takes about 0.27 s.
        assert!((jet.flight - 0.275).abs() < 0.01, "{}", jet.flight);
    }

    #[test]
    fn the_stream_joins_the_spout_to_the_water_with_outward_faces() {
        let jet = jet();
        let mesh = stream_mesh(&jet);
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("indices");
        };
        let ring = |i: usize| {
            p[i * STREAM_SIDES..(i + 1) * STREAM_SIDES]
                .iter()
                .map(|v| Vec3::from_array(*v))
                .sum::<Vec3>()
                / STREAM_SIDES as f32
        };
        assert!(ring(0).distance(jet.spout) < 1e-4);
        assert!(ring(STREAM_RINGS).distance(jet.land) < 1e-4);
        // Every triangle faces away from the stream's centre line.
        for t in indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from_array(p[i as usize]));
            let centre = ring(t[0] as usize / STREAM_SIDES);
            assert!((b - a).cross(c - a).dot(a - centre) > 0.);
        }
    }

    #[test]
    fn droplets_flow_down_the_jet_over_time() {
        let jet = jet();
        let at = |t: f32| jet.at((0.1 + t / jet.flight).fract());
        assert!(at(0.1).x > at(0.).x);
        assert!(at(0.1).y < at(0.).y);
    }

    #[test]
    fn spray_jumps_up_from_the_landing_point_and_falls_back() {
        let origin = Vec3::new(1.12, 0.63, -14.);
        let velocity = Vec3::new(0.3, 0.9, 0.);
        let start = spray_at(origin, velocity, 0., 0.);
        assert!(start.distance(origin) < 1e-5);
        let up = spray_at(origin, velocity, 0., 0.09);
        assert!(up.y > origin.y + 0.03, "{up}");
        for i in 0..50 {
            let p = spray_at(origin, velocity, 0.3, i as f32 * 0.013);
            assert!(p.y >= origin.y && p.distance(origin) < 0.2, "{p}");
        }
    }

    #[test]
    fn the_surface_ripples_most_where_a_jet_lands_and_keeps_moving() {
        let rings = [Vec2::new(0.6, 0.)];
        let swing = |p: Vec2| {
            (0..40)
                .map(|i| height(p, &rings, i as f32 * 0.037))
                .fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)))
        };
        let (lo, hi) = swing(Vec2::new(0.65, 0.));
        let (far_lo, far_hi) = swing(Vec2::new(-1.3, 1.3));
        assert!(
            hi - lo > 2. * (far_hi - far_lo),
            "{lo} {hi} {far_lo} {far_hi}"
        );
        // Small enough to stay inside the basin rim.
        assert!(hi < 0.012 && lo > -0.012);
    }

    #[test]
    fn market_water_reaches_all_eight_walls_without_spilling() {
        let (vertices, _) = surface_vertices(Vec2::splat(6.1), Rim::Octagon, &[], 0.4);
        for (i, [x, _, z]) in vertices.into_iter().enumerate() {
            let d = x
                .abs()
                .max(z.abs())
                .max((x.abs() + z.abs()) * std::f32::consts::FRAC_1_SQRT_2);
            assert!(d <= 3.051);
            let edge = |n| n == 0 || n == GRID;
            if edge(i % (GRID + 1)) || edge(i / (GRID + 1)) {
                assert!(d >= 3.049);
            }
        }
    }

    #[test]
    fn round_water_meets_the_rim_even_as_the_surface_moves() {
        for t in [0., 1.1] {
            let (vertices, _) = surface_vertices(Vec2::splat(3.), Rim::Round, &[], t);
            for (i, [x, _, z]) in vertices.into_iter().enumerate() {
                let r = x.hypot(z);
                assert!(r <= 1.501);
                let edge = |n| n == 0 || n == GRID;
                if edge(i % (GRID + 1)) || edge(i / (GRID + 1)) {
                    assert!((r - 1.5).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn the_surface_mesh_faces_up() {
        let (positions, normals) = surface_vertices(Vec2::splat(3.), Rim::Rectangle, &[], 0.4);
        assert_eq!(positions.len(), (GRID + 1) * (GRID + 1));
        assert!(normals.iter().all(|n| n[1] > 0.99));
        let mesh = surface_mesh(Vec2::splat(3.), Rim::Rectangle, &[], 0.4);
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("u32 indices")
        };
        let p = |i: u32| Vec3::from_array(positions[i as usize]);
        let tri = &indices[..3];
        let up = (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0]));
        assert!(up.y > 0., "{up}");
    }
}
