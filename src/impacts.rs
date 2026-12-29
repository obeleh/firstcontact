//! Material response shared by shot audio and surface marks.
use super::{Controls, Hit, Range, scene};
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Surface {
    Metal,
    Stone,
    Wood,
    Glass,
    Water,
    Gravel,
    Earth,
}

pub(super) fn surface(h: &Hit) -> (Surface, f32) {
    use Surface::*;
    match h.name {
        "metal" | "board" | "moving plate" | "rail" | "rail support" | "shutter" => (Metal, 0.8),
        "stone" | "brick" | "wall" | "lintel" | "roof" | "facade" | "stucco" | "concrete"
        | "cobble" | "parapet" | "column" | "balcony" | "arch" | "floor" | "ceiling"
        | "partition" | "stair" | "platform" => (Stone, 0.68),
        // A pane that holds rings out; one that breaks is heard shattering.
        "glass" | crate::sim::glass::NAME => (Glass, 0.3),
        "siding" if h.point.x > 0. => (Stone, 0.68),
        "wood" | "trunk" | "post" | "timber" | "beam" | "backstop" | "siding" | "gable"
        | "ridge" | "threshold" | "step" | "crawlspace" | "counter" | "door" => (Wood, 0.64),
        "water" => (Water, 0.58),
        "asphalt" | "gravel" => (Gravel, 0.60),
        "ground" if super::on_gravel(h.point) => (Gravel, 0.60),
        "grass" | "lawn" => (Earth, 0.44),
        // Unlisted names, such as `ground` and `bank`, are earth.
        _ => (Earth, 0.56),
    }
}

impl Surface {
    // Core, exposed edge, ejected particles, radius in metres.
    fn finish(self) -> (u32, u32, u32, f32) {
        match self {
            Self::Metal => (0x181b1e, 0xb2bbc1, 0xffcb71, 0.014),
            Self::Stone => (0x322d29, 0xc0ad96, 0xcabda9, 0.028),
            Self::Wood => (0x301b10, 0xc09158, 0xb8834c, 0.022),
            Self::Glass => (0x43575c, 0xe2f8fc, 0xccecff, 0.018),
            Self::Gravel => (0x201e1c, 0x776e63, 0x928879, 0.024),
            Self::Earth => (0x2a2119, 0x614831, 0x856445, 0.033),
            Self::Water => (0, 0, 0xc4e4ee, 0.),
        }
    }

    // One jagged, shaded crater per material. Only the transform varies per hit.
    fn scar(self) -> Mesh {
        use bevy::mesh::PrimitiveTopology;
        let (core, rim, _, radius) = self.finish();
        let dark = scene::color(core).to_linear();
        let light = scene::color(rim).to_linear();
        let mut points = Vec::new();
        let mut colors = Vec::new();
        let mut vertex = |xy: Vec2, brightness: f32| {
            points.push((xy * radius).extend(0.).to_array());
            colors.push(dark.mix(&light, brightness).to_f32_array());
        };
        let spoke = |i: usize| {
            let i = i % 24;
            let ray = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 24.);
            let chip = ((i * 17 + i * i * 3) % 23) as f32 / 23.;
            let outer = match self {
                Self::Wood => ray * vec2(0.7, 1. + chip * 1.35),
                Self::Metal => ray * (0.89 + chip * 0.18),
                Self::Glass if i.is_multiple_of(4) => ray * (2. + chip * 2.7),
                _ => ray * (0.65 + chip * 0.52),
            };
            let bore = if self == Self::Metal { 0.64 } else { 0.32 };
            (ray * (bore + chip * 0.09), outer, 0.32 + 0.67 * chip)
        };
        for i in 0..24 {
            let (a, b, shade) = spoke(i);
            let (c, d, next) = spoke(i + 1);
            vertex(Vec2::ZERO, 0.);
            vertex(a, 0.05);
            vertex(c, 0.05);
            if self == Self::Glass {
                // Thin fracture lines with clear glass between them.
                if i.is_multiple_of(4) {
                    vertex(a, 1.);
                    vertex(b, 0.55);
                    vertex(c, 1.);
                }
            } else {
                vertex(a, 0.13);
                vertex(b, shade);
                vertex(d, next);
                vertex(a, 0.13);
                vertex(d, next);
                vertex(c, 0.13);
            }
        }
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; points.len()]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh
    }
}

/// The diagnostic mark, wide enough to find across a room.
const RED: Color = Color::srgb(1., 0.05, 0.03);
const RED_RADIUS: f32 = 0.03;

#[derive(Default)]
pub(super) struct Scars {
    material: Option<Handle<StandardMaterial>>,
    /// The diagnostic look, lit the same in shade and at night.
    red: Option<(Handle<Mesh>, Handle<StandardMaterial>)>,
    meshes: std::collections::HashMap<Surface, Handle<Mesh>>,
    slots: Vec<Entity>,
}

fn scar_material() -> StandardMaterial {
    StandardMaterial {
        perceptual_roughness: 1.,
        depth_bias: 1.,
        ..default()
    }
}

pub(super) fn prewarm(
    camera: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    // All surfaces share this vertex layout and depth bias.
    camera.spawn(scene::warmup(
        meshes.add(Surface::Stone.scar()),
        materials.add(scar_material()),
    ));
}

pub(super) fn draw(
    mut commands: Commands,
    c: Res<Controls>,
    map: Res<Range>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut scars: Local<Scars>,
    mut existing: Query<(
        &mut Mesh3d,
        &mut MeshMaterial3d<StandardMaterial>,
        &mut Transform,
    )>,
    mut gizmos: Gizmos,
) {
    let mut used = 0;
    for mark in &c.marks {
        let Some(normal) = mark.hit.normal.try_normalize() else {
            continue;
        };
        let pos = mark.position(&map);
        let (kind, _) = surface(&mark.hit);
        let seed = mark.hit.point.dot(vec3(73., 53., 97.));
        let rotation = Quat::from_rotation_arc(Vec3::Z, normal) * Quat::from_rotation_z(seed);
        let age = c.elapsed - mark.confirmed;
        if (0.0..0.18).contains(&age) {
            debris(&mut gizmos, kind, pos, rotation, age);
        }
        if kind == Surface::Water {
            continue;
        }
        let (mesh, material) = if c.red_impacts {
            scars
                .red
                .get_or_insert_with(|| {
                    (
                        meshes.add(Circle::new(RED_RADIUS)),
                        materials.add(StandardMaterial {
                            base_color: RED,
                            unlit: true,
                            depth_bias: 1.,
                            ..default()
                        }),
                    )
                })
                .clone()
        } else {
            let mesh = scars
                .meshes
                .entry(kind)
                .or_insert_with(|| meshes.add(kind.scar()))
                .clone();
            let material = scars
                .material
                .get_or_insert_with(|| materials.add(scar_material()))
                .clone();
            (mesh, material)
        };
        // The Range track is a 4 mm visual layer over the collision plane.
        let lift = if map.3 == crate::sim::Level::Range
            && normal.y > 0.99
            && super::on_gravel(pos)
            && pos.y.abs() < 0.001
        {
            0.0055
        } else {
            0.0015
        };
        // Holes vary in size; the diagnostic marks are all alike.
        let size = if c.red_impacts {
            1.
        } else {
            1. + 0.16 * seed.sin()
        };
        let pose = Transform::from_translation(pos + normal * lift)
            .with_rotation(rotation)
            .with_scale(Vec3::splat(size));
        if let Some(&id) = scars.slots.get(used)
            && let Ok((mut geometry, mut finish, mut transform)) = existing.get_mut(id)
        {
            finish.set_if_neq(MeshMaterial3d(material));
            transform.set_if_neq(pose);
            geometry.set_if_neq(Mesh3d(mesh));
        } else {
            let id = commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    pose,
                    bevy::light::NotShadowCaster,
                ))
                .id();
            if used == scars.slots.len() {
                scars.slots.push(id);
            } else {
                scars.slots[used] = id;
            }
        }
        used += 1;
    }
    for id in scars.slots.drain(used..) {
        commands.entity(id).try_despawn();
    }
}

fn debris(gizmos: &mut Gizmos, kind: Surface, pos: Vec3, rotation: Quat, age: f32) {
    let (_, _, tint, _) = kind.finish();
    let (speed, length) = match kind {
        Surface::Metal => (5.5, 0.014),
        Surface::Wood => (2., 0.015),
        Surface::Glass => (2.8, 0.008),
        Surface::Water => (3.4, 0.009),
        _ => (1.8, 0.006),
    };
    for i in 0..9 {
        let k = ((i * 7) % 9) as f32 / 9.;
        if age > 0.08 + k * 0.11 {
            continue;
        }
        let dir = Vec2::from_angle(i as f32 * 2.4);
        let v = rotation
            * (dir * (0.35 + k * 0.6)).extend(if kind == Surface::Water {
                1.
            } else {
                0.8 - k * 0.65
            })
            * speed;
        let at = |t: f32| pos + v * t - Vec3::Y * (4.905 * t * t);
        gizmos.line(
            at((age - length).max(0.)),
            at(age),
            scene::color(tint).with_alpha(1. - age / 0.18),
        );
    }
}

#[test]
fn country_bridge_roof_stops_shots_on_both_slopes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../server-maps/the-country/assets/maps/the-country.map.json");
    let file: crate::sim::maps::MapFile =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let map = file.to_range(crate::sim::Level::Castle).unwrap();
    for z in [-1.6_f32, -0.5, 0.5, 1.6] {
        let hit = map.ray(Vec3::new(-3., 8., z), Vec3::NEG_Y, 6.).unwrap();
        let top = 5.65 - z.abs() * 0.79 / 1.85;
        assert!(
            (hit.point.y - top).abs() < 0.025,
            "z={z} hit {} at {:?}, expected {top}",
            hit.name,
            hit.point
        );
        assert!(matches!(surface(&hit).0, Surface::Metal));
    }
}
