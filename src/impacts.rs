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

/// The mark, debris and sound of a strike, from the face of the material
/// the round met: the same material that decided whether it passed.
pub(super) fn surface(h: &Hit) -> (Surface, f32) {
    use crate::sim::material::Base;
    use Surface::*;
    if h.name == "ground" && super::on_gravel(h.point) {
        return (Gravel, 0.60);
    }
    match h.material.face() {
        Base::Steel => (Metal, 0.8),
        Base::Masonry => (Stone, 0.68),
        // A pane that holds rings out; one that breaks is heard shattering.
        Base::Glass => (Glass, 0.3),
        Base::Wood => (Wood, 0.64),
        Base::Water => (Water, 0.58),
        Base::Gravel => (Gravel, 0.60),
        Base::Turf => (Earth, 0.44),
        Base::Earth => (Earth, 0.56),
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

    /// The dust a strike throws up, on faces loose enough to give it.
    fn dust(self) -> Option<Color> {
        match self {
            Self::Earth => Some(scene::color(0x7d6852)),
            Self::Gravel => Some(scene::color(0x8c806e)),
            _ => None,
        }
    }

    // One jagged, shaded crater per material and look. Only the transform
    // varies per hit.
    fn scar(self, look: Look) -> Mesh {
        use bevy::mesh::PrimitiveTopology;
        let (core, rim, _, radius) = self.finish();
        let dark = scene::color(core).to_linear();
        let mut light = scene::color(rim).to_linear();
        // Paint flakes off round the hole and bares a ring of clean base
        // material, brighter and wider than an unpainted graze.
        let (flake, tear) = match (look.painted, look.exit) {
            (true, _) => (1.45, if look.exit { 1.5 } else { 1. }),
            (false, true) => (1., 1.5),
            (false, false) => (1., 1.),
        };
        if look.painted {
            light = light.mix(&LinearRgba::WHITE, 0.3);
        }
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
            // An exit tears outward: splinters, spalled masonry or petals.
            let chip = if look.exit { chip * tear } else { chip };
            let outer = match self {
                Self::Wood => ray * vec2(0.7, 1. + chip * 1.35),
                Self::Metal => ray * (0.89 + chip * 0.18),
                Self::Glass if i.is_multiple_of(4) => ray * (2. + chip * 2.7),
                _ => ray * (0.65 + chip * 0.52),
            } * flake;
            let bore = match (self, look.exit) {
                (Self::Metal, false) => 0.64,
                (Self::Metal, true) => 0.8,
                (_, true) => 0.45,
                _ => 0.32,
            };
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

/// How a mark looks beyond its material.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) struct Look {
    /// The face is painted: the strike chips it.
    pub painted: bool,
    /// Where the round came out of the cover, torn outward.
    pub exit: bool,
}

/// A mark this many seconds old is too late to throw up dust.
const KICK_WINDOW: f32 = 0.25;

/// The diagnostic mark, wide enough to find across a room.
const RED: Color = Color::srgb(1., 0.05, 0.03);
const RED_RADIUS: f32 = 0.03;

#[derive(Default)]
pub(super) struct Scars {
    material: Option<Handle<StandardMaterial>>,
    /// The diagnostic look, lit the same in shade and at night.
    red: Option<(Handle<Mesh>, Handle<StandardMaterial>)>,
    meshes: std::collections::HashMap<(Surface, Look), Handle<Mesh>>,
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
        meshes.add(Surface::Stone.scar(Look::default())),
        materials.add(scar_material()),
    ));
}

/// What a fresh strike throws off: debris lines, and dust handed to the
/// grenades' effects once per mark.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Effects<'w, 's> {
    gizmos: Gizmos<'w, 's>,
    grenades: ResMut<'w, super::frag::Grenades>,
    kicked: Local<'s, Vec<(f32, Vec3)>>,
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
    mut effects: Effects,
) {
    let Effects {
        gizmos,
        grenades,
        kicked,
    } = &mut effects;
    // Each fresh mark throws up its dust once.
    kicked.retain(|&(at, _)| (0.0..KICK_WINDOW * 2.).contains(&(c.elapsed - at)));
    let mut used = 0;
    for mark in &c.marks {
        let Some(normal) = mark.hit.normal.try_normalize() else {
            continue;
        };
        let pos = mark.position(&map);
        let (kind, _) = surface(&mark.hit);
        let look = Look {
            painted: mark.hit.material.is_painted(),
            exit: mark.exit.is_some(),
        };
        let seed = mark.hit.point.dot(vec3(73., 53., 97.));
        let face = Quat::from_rotation_arc(Vec3::Z, normal);
        // An exit lines up with the round's path across the face and
        // stretches the more obliquely it came out.
        let (rotation, stretch) = match mark.exit.map(|path| path - normal * path.dot(normal)) {
            Some(across) if across.length() > 0.05 => {
                let local = face.inverse() * across;
                let turn =
                    Quat::from_rotation_z(local.y.atan2(local.x) - std::f32::consts::FRAC_PI_2);
                (face * turn, 1. + across.length().min(0.9))
            }
            _ => (face * Quat::from_rotation_z(seed), 1.),
        };
        let key = (mark.confirmed, mark.hit.point);
        if (0.0..KICK_WINDOW).contains(&(c.elapsed - mark.confirmed))
            && !kicked.contains(&key)
            && let Some(color) = kind.dust()
        {
            kicked.push(key);
            grenades.kicks.push(super::frag::Kick {
                at: pos,
                normal,
                color,
            });
        }
        let age = c.elapsed - mark.confirmed;
        if (0.0..0.18).contains(&age) {
            debris(gizmos, kind, pos, rotation, age);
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
                .entry((kind, look))
                .or_insert_with(|| meshes.add(kind.scar(look)))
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
            .with_scale(vec3(size, size * stretch, size));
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
        .join("../../assets/maps/the-country.map.json");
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
