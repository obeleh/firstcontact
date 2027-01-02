//! Two runs of webbing share the front left shoulder loop. The sling is
//! cosmetic. Only the ragdoll's centre-to-centre constraint takes load.
use super::{ArmJoint, Joint, Owner, RifleLook, ShadowOnlyMaterial, collapse};
use crate::injury::RIFLE;
use bevy::{
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

#[derive(Component)]
#[require(Transform, Visibility)]
pub(super) struct Sling(Owner, Option<[Transform; 3]>);

impl Sling {
    pub(super) fn new(owner: Owner) -> Self {
        Self(owner, None)
    }
}

// torso.glb's shoulder buckle and the rifle's stock/receiver junction and
// handguard cap. These are kit-space coordinates, in metres.
const LOOP: Vec3 = vec3(-0.095, 0.425, -0.203);
const STOCK: Vec3 = vec3(-0.024, -0.099, -0.244);
const FRONT: Vec3 = vec3(-0.024, -0.093, -0.625);
const STEPS: usize = 24;
const WIDTH: f32 = 0.025;

fn webbing(chest: Transform, head: Transform, rifle: Transform) -> Mesh {
    let local = |p| chest.rotation.inverse() * (p - chest.translation);
    let face = local(head.transform_point(vec3(0., 0.65, -0.055)));
    let receiver = local(rifle.transform_point(vec3(0., -0.08, -0.38)));
    let span = receiver.distance(Vec3::Y * 0.309);
    let slack = ((collapse::SLING - span) / 0.3).clamp(0., 1.);
    let down = chest.rotation.inverse() * Vec3::NEG_Y;
    let mut vertices = Vec::with_capacity(12 * (STEPS + 1));
    let mut colors = Vec::with_capacity(vertices.capacity());
    let mut indices = Vec::with_capacity(60 * STEPS);
    for socket in [STOCK, FRONT] {
        let end = local(rifle.transform_point(socket));
        // A low carry drapes around the elbow. As the muzzle rises,
        // let the loop hang underneath the forearm. With the rifle
        // extended beyond the head, clear the planted elbow laterally.
        let [start, finish] = if socket == FRONT {
            let raised = ((end.y - 0.40) / 0.14).clamp(0., 1.);
            let prone = ((end.y - 0.72) / 0.20).clamp(0., 1.);
            let carry = vec3(-0.27, 0., -0.074) + down * 0.137;
            let controls = [
                vec3(0.11, -0.40, -0.044) + down * 0.17,
                vec3(-0.41, -0.056, -0.116) + down * 0.10,
            ];
            controls.map(|v| carry.lerp(v, raised).lerp(vec3(-0.34, -0.21, -0.16), prone))
        } else {
            [Vec3::NEG_Z * 0.055 + down * 0.035; 2]
        };
        // The soldier origin is at the feet. Allow a socket to hang over
        // a ledge but keep loose webbing above the local support plane.
        let floor = (WIDTH * 0.5)
            .min(chest.transform_point(LOOP).y)
            .min(rifle.transform_point(socket).y);
        let path: [_; STEPS + 1] = std::array::from_fn(|i| {
            let t = i as f32 / STEPS as f32;
            let offset = start.lerp(finish, t);
            let mut p = LOOP.lerp(end, t) + offset * (slack * 4. * t * (1. - t));
            if i != 0 && i != STEPS {
                // Keep the strap on the outside as the released stock
                // swings past the pouches or rolls behind the shoulder.
                let edge = (p.x.abs() - 0.165).max(0.);
                let top = (p.y - 0.408).max(0.);
                let bottom = (0.17 - p.y).max(0.);
                p.z = p.z.min(-0.245 + 1.75 * edge + 0.94 * top + 0.65 * bottom);
                let d = p - face;
                if d.length() < 0.151 {
                    p = face + d.normalize_or(Vec3::NEG_Z) * 0.151;
                }
            }
            let point = chest.transform_point(p);
            point.with_y(point.y.max(floor))
        });
        // Transport the cross section along the curve without flipping at a vertical tangent.
        let mut width = chest.rotation * if socket == FRONT { Vec3::X } else { Vec3::Y };
        for (i, p) in path.into_iter().enumerate() {
            let tangent =
                (path[(i + 1).min(STEPS)] - path[i.saturating_sub(1)]).normalize_or(Vec3::Z);
            width = width
                .reject_from_normalized(tangent)
                .normalize_or(tangent.any_orthonormal_vector());
            let taper = if i == 0 || i == STEPS { 0.63 } else { 1. };
            let roll = if socket == FRONT {
                -0.75 * (i as f32 * std::f32::consts::PI / STEPS as f32).sin()
            } else {
                0.
            };
            let w = if i == 0 {
                chest.rotation * Vec3::X
            } else {
                Quat::from_axis_angle(tangent, roll) * width
            };
            let k = vertices.len() as u32;
            for (x, shade) in [
                (-0.5, 0.38),
                (-0.42, 1.95),
                (-0.37, 0.86),
                (0.37, 0.86),
                (0.42, 1.95),
                (0.5, 0.38),
            ] {
                vertices.push((p + w * (WIDTH * taper * x)).to_array());
                let light = if i == 0 || i == STEPS { 0.24 } else { shade };
                colors.push([0.213_f32 * light, 0.182 * light, 0.093 * light, 1.]);
            }
            if i > 0 {
                for j in k..k + 5 {
                    indices.extend([j - 6, j, j + 1, j - 6, j + 1, j - 5]);
                }
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_area_weighted_normals()
}

pub(super) fn draw(
    mut commands: Commands,
    mut slings: Query<(
        Entity,
        &ChildOf,
        &mut Sling,
        &mut Visibility,
        Option<&Mesh3d>,
    )>,
    looks: Query<(&RifleLook, &Visibility), Without<Sling>>,
    children: Query<&Children>,
    joints: Query<(&Joint, &Transform)>,
    arms: Query<(&ArmJoint, &Transform)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cloth: Local<Option<Handle<StandardMaterial>>>,
    shadow: Res<ShadowOnlyMaterial>,
) {
    for (entity, parent, mut sling, mut visible, mesh) in &mut slings {
        let shown = looks
            .iter()
            .any(|(l, v)| l.owner == sling.0 && *v != Visibility::Hidden);
        visible.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if !shown {
            continue;
        }
        let (mut chest, mut head, mut rifle) = (None, None, None);
        let Ok(parts) = children.get(parent.parent()) else {
            continue;
        };
        for child in parts.iter() {
            let Ok((joint, at)) = joints.get(child) else {
                continue;
            };
            match joint {
                Joint::Chest => chest = Some(*at),
                Joint::Head => head = Some(*at),
                Joint::Arms => {
                    let Ok(mounts) = children.get(child) else {
                        continue;
                    };
                    rifle = mounts.iter().find_map(|e| {
                        let (ArmJoint::Rifle, gun) = arms.get(e).ok()? else {
                            return None;
                        };
                        Some(*at * *gun * Transform::from_translation(RIFLE))
                    });
                }
                _ => {}
            }
        }
        let (Some(chest), Some(head), Some(rifle)) = (chest, head, rifle) else {
            continue;
        };
        // Sleeping bodies retain their last uploaded mesh.
        let pose = [chest, head, rifle];
        if sling.1 == Some(pose) {
            continue;
        }
        sling.1 = Some(pose);
        let shape = webbing(chest, head, rifle);
        if let Some(mesh) = mesh {
            if let Some(mut old) = meshes.get_mut(&mesh.0) {
                *old = shape;
            }
        } else {
            let mut child = commands.entity(entity);
            child.insert((
                Mesh3d(meshes.add(shape)),
                bevy::camera::visibility::NoAutoAabb,
                bevy::camera::primitives::Aabb::from_min_max(Vec3::splat(-2.), Vec3::splat(2.)),
            ));
            if sling.0 == Owner::Local {
                child.insert((
                    MeshMaterial3d(shadow.0.clone()),
                    crate::client::flashlight::own_body(),
                ));
            } else {
                let material = cloth.get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        double_sided: true,
                        cull_mode: None,
                        perceptual_roughness: 0.94,
                        ..default()
                    })
                });
                child.insert(MeshMaterial3d(material.clone()));
            }
        }
    }
}

#[test]
fn webbing_follows_both_swivels_and_takes_up_slack() {
    // Measured in the chest frame. Move the receiver from close carry
    // to the end of the tether, with both swivels clear of the vest.
    let chest = Transform::from_rotation(Quat::from_rotation_y(0.7));
    let midpoint = |span| {
        let rifle = chest * Transform::from_xyz(0., 0.389, 0.38 - span);
        let mesh = webbing(chest, chest, rifle);
        let points = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        let mut deflection = 0.;
        for (i, socket) in [STOCK, FRONT].into_iter().enumerate() {
            let at = |step: usize| {
                let j = 6 * (i * (STEPS + 1) + step);
                let a = Vec3::from_array(points[j]);
                let b = Vec3::from_array(points[j + 5]);
                if step != 0 && step != STEPS {
                    assert!((a.distance(b) - 0.025).abs() < 1e-6);
                }
                (a + b) * 0.5
            };
            assert!(at(0).distance(chest.transform_point(LOOP)) < 1e-6);
            assert!(at(STEPS).distance(rifle.transform_point(socket)) < 1e-6);
            deflection += at(STEPS / 2).distance(at(0).lerp(at(STEPS), 0.5));
        }
        deflection
    };
    assert!(midpoint(0.42) > 0.1);
    assert!(midpoint(collapse::SLING) < 1e-5);

    // Running side fall, frame 23. Both swivels are above ground but
    // the free loop used to hang 118 mm through the range floor.
    let chest = Transform::from_xyz(0., 0.285, 0.)
        .with_rotation(Quat::from_xyzw(0.165, 0.744, 0.606, -0.228).normalize());
    let low = Transform::from_xyz(-0.141, 0.046, 0.456)
        .with_rotation(Quat::from_xyzw(-0.272, -0.259, 0.671, 0.639).normalize());
    let landed = webbing(chest, chest, low);
    assert!(
        landed
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap()
            .iter()
            .all(|v| v[1] >= 0.)
    );
}
