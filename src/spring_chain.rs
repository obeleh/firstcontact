//! Secondary motion of the thigh webbing and radio. The steel whip has a
//! stiff lower section and a second hinge blended across the flexible tip.
use super::*;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use strand::Capsule;

pub(super) const BASE: Dangle = Dangle::new(0.014, 0.18, 235., 17., 0.035, 1.);
const FLEX: Dangle = Dangle::new(0.012, 0.19, 385., 16., 0.048, 1.);
pub(super) const STRAP: Dangle =
    Dangle::new(0.007, 0.11, 265., 25., 0.026, -1.).with_impact(-0.45, 0.);

pub(super) fn pouch(side: f32) -> Dangle {
    Dangle::new(0.005, 0.085, 625., 36., 0., -1.).with_impact(0., -0.55 * side)
}

#[derive(Component)]
pub(super) enum Hang {
    Pocket(f32),
    Strap,
    Radio {
        lean: Quat,
        tip: Entity,
        flex: Dangle,
    },
}

#[derive(Component)]
pub(super) struct Tip;

// Centre of the 14th ring, in the whip's own mesh.
const MID: Vec3 = vec3(0., 0.21, 0.009072);
const ELBOW: Vec3 = vec3(0., GOOSENECK + MID.y, MID.z);
const END: Vec3 = vec3(0., 0.42 - MID.y, 0.055 - MID.z);

pub(super) fn whip_bind() -> SkinnedMeshInverseBindposes {
    vec![
        Mat4::from_translation(Vec3::Y * GOOSENECK),
        Mat4::from_translation(-MID),
    ]
    .into()
}

pub(super) fn whip_mesh() -> Mesh {
    use bevy::mesh::VertexAttributeValues::{Float32x3, Uint16x4};
    let mut mesh = lathe(&whip_rings(), 8);
    let Some(Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        unreachable!()
    };
    let weights: Vec<_> = points
        .iter()
        .map(|p| {
            let t = ((p[1] - MID.y) / 0.14 + 0.5).clamp(0., 1.);
            let w = t * t * (3. - 2. * t);
            [1. - w, w, 0., 0.]
        })
        .collect();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        Uint16x4(vec![[0, 1, 0, 0]; weights.len()]),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    mesh
}

pub(super) fn radio(commands: &mut Commands, parent: Entity, kit: &Wardrobe) {
    let lean = Quat::from_rotation_x(0.22) * Quat::from_rotation_z(0.08);
    let base = commands
        .spawn((
            ChildOf(parent),
            BASE,
            Transform::from_translation(SOCKET + lean * Vec3::Y * 0.012).with_rotation(lean),
            Visibility::default(),
        ))
        .id();
    let tip = commands
        .spawn((ChildOf(base), Tip, Transform::from_translation(ELBOW)))
        .id();
    commands.entity(base).insert(Hang::Radio {
        lean,
        tip,
        flex: FLEX,
    });
    let black = MeshMaterial3d(kit.black.clone());
    commands.spawn((
        ChildOf(base),
        Mesh3d(kit.gooseneck.clone()),
        black.clone(),
        Transform::default(),
        uniform_range(),
    ));
    commands.spawn((
        ChildOf(base),
        Mesh3d(kit.whip.clone()),
        black.clone(),
        Transform::default(),
        SkinnedMesh {
            inverse_bindposes: kit.whip_bind.clone(),
            joints: vec![base, tip],
        },
        bevy::camera::visibility::NoAutoAabb,
        skinned_bounds(),
        uniform_range(),
    ));
    commands.spawn((
        ChildOf(parent),
        Mesh3d(kit.mount.clone()),
        black,
        Transform::from_translation(SOCKET).with_rotation(lean),
        uniform_range(),
    ));
}

/// Rotate the link, keeping its length, until its free end clears both
/// the body and the support plane. All inputs are in the same frame.
fn constrained(at: Vec3, pose: Quat, link: Vec3, body: Capsule, floor: f32, radius: f32) -> Quat {
    let rest = pose * link;
    let length = link.length();
    let mut arm = rest;
    for _ in 0..6 {
        let end = at + arm;
        let outside = body.outside(end, radius, Vec3::Z);
        if outside == end && end.y >= floor + radius {
            break;
        }
        arm = (outside - at).normalize_or(rest / length) * length;
        let rise = (floor + radius - at.y).clamp(-length, length);
        if arm.y < rise {
            let horizontal = arm.with_y(0.).normalize_or(Vec3::Z);
            arm = horizontal * (length * length - rise * rise).max(0.).sqrt() + Vec3::Y * rise;
        }
    }
    // from_rotation_arc treats very small deflections as identity. At
    // this scale those are real sub-millimetre contacts with the helmet.
    let axis = rest.cross(arm);
    if let Some(unit) = axis.try_normalize() {
        Quat::from_axis_angle(unit, axis.length().atan2(rest.dot(arm))) * pose
    } else {
        pose
    }
}

fn pocket_rotation(side: f32, spring: &Dangle, thigh_pose: Transform, floor: f32) -> Quat {
    // The top seam is sewn through the cloth. The lower clasp sits on
    // the outer thigh, so let it lift out, never swing into the leg.
    let thigh = Capsule {
        a: thigh_pose.transform_point(vec3(0., -0.07, -0.032)),
        b: thigh_pose.transform_point(vec3(0., -0.32, -0.032)),
        radius: 0.062,
    };
    let pivot = thigh_pose.transform_point(pocket_fit(side).0.translation);
    let joint = thigh_pose.rotation;
    let end = Vec3::NEG_Y * 0.061;
    // Keep an already grounded pouch against the seam instead of levering
    // the whole pocket up when the thigh itself is resting on its side.
    let support = floor.min((pivot + joint * end).y - 0.002);
    joint.inverse() * constrained(pivot, joint * spring.rotation(), end, thigh, support, 0.002)
}

#[allow(clippy::type_complexity)]
pub(super) fn swing(
    time: Res<Time>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    mut hung: Query<(&mut Dangle, &mut Hang, &mut Transform, &ChildOf), Without<Tip>>,
    mut tips: Query<&mut Transform, With<Tip>>,
    joints: Query<(&Transform, &ChildOf), (With<kit::Joint>, Without<Hang>, Without<Tip>)>,
    bodies: Query<&Transform, (Without<Hang>, Without<Tip>)>,
) {
    let dt = time.delta_secs();
    if dt <= 0. {
        return;
    }
    for (mut spring, mut hang, mut local, parent) in &mut hung {
        let Ok((joint, owner)) = joints.get(parent.parent()) else {
            continue;
        };
        let Ok(body) = bodies.get(owner.parent()) else {
            continue;
        };
        let world = body.mul_transform(*joint);
        let at = world.transform_point(local.translation);
        let rest = match *hang {
            Hang::Radio { lean, .. } => lean,
            _ => Quat::IDENTITY,
        };
        if at.distance_squared(camera.translation()) > 100. {
            if spring.state.last.is_some() {
                spring.state = default();
                local.rotation = rest;
                if let Hang::Radio { tip, flex, .. } = &mut *hang {
                    flex.state = default();
                    if let Ok(mut t) = tips.get_mut(*tip) {
                        t.rotation = Quat::IDENTITY;
                    }
                }
            }
            continue;
        }
        let wind = breeze(time.elapsed_secs(), at);
        spring.step(at, world.rotation * rest, wind, dt);
        local.rotation = match &mut *hang {
            Hang::Pocket(side) => pocket_rotation(*side, &spring, world, body.translation.y),
            Hang::Strap => {
                let angle = spring.state.angle;
                Quat::from_rotation_x(angle.x.max(0.)) * Quat::from_rotation_z(angle.y)
            }
            Hang::Radio { lean, tip, flex } => {
                // In the chest frame the head and neck rise from the
                // shoulder line. Clear the helmet even at full recoil.
                let head = Capsule {
                    a: world.transform_point(Vec3::Y * 0.48),
                    b: world.transform_point(Vec3::Y * 0.73),
                    radius: 0.15,
                };
                let floor = body.translation.y;
                let base = constrained(
                    at,
                    world.rotation * *lean * spring.rotation(),
                    ELBOW,
                    head,
                    floor,
                    0.012,
                );
                let elbow = at + base * ELBOW;
                flex.step(elbow, base, wind, dt);
                let end = constrained(elbow, base * flex.rotation(), END, head, floor, 0.006);
                if let Ok(mut t) = tips.get_mut(*tip) {
                    t.rotation = base.inverse() * end;
                }
                world.rotation.inverse() * base
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_lifts_the_pocket_briefly_then_the_smock_and_whip_rebound() {
        for hz in [30, 60, 120, 144] {
            let dt = 1. / hz as f32;
            let (mut bag, mut hem, mut base, mut tip) = (pouch(1.), CAPE_HEM, BASE, FLEX);
            let lean = Quat::from_rotation_x(0.22) * Quat::from_rotation_z(0.08);
            let mut peaks = [0_f32; 3];
            let mut peak_time = [0_f32; 3];
            let mut rebound = false;
            let mut last_motion = 0_f32;
            for k in -hz..hz {
                let t = k as f32 * dt;
                let at = Vec3::Y * (-0.85 * t.clamp(-0.75, 0.));
                bag.step(at, Quat::IDENTITY, Vec3::ZERO, dt);
                hem.step(at, Quat::IDENTITY, Vec3::ZERO, dt);
                base.step(at, lean, Vec3::ZERO, dt);
                let turn = lean * base.rotation();
                tip.step(at + turn * ELBOW, turn, Vec3::ZERO, dt);
                if t < 0. {
                    continue;
                }
                let whip = turn * (ELBOW + tip.rotation() * END) - lean * (ELBOW + END);
                let lift =
                    (pocket_rotation(1., &bag, Transform::IDENTITY, -1.) * Vec3::NEG_Y).x * 0.061;
                let trail = (hem.rotation() * Vec3::NEG_Y).z * 0.29;
                let travel = [lift, trail.abs(), whip.length()];
                for i in 0..3 {
                    if travel[i] > peaks[i] {
                        peaks[i] = travel[i];
                        peak_time[i] = t;
                    }
                    if travel[i] > 0.001 {
                        last_motion = t;
                    }
                }
                rebound |= whip.z < -0.001;
            }
            eprintln!(
                "{hz} Hz pocket/hem/whip {peaks:?} m at {peak_time:?} s, last >1 mm {last_motion:.3}s"
            );
            assert!((0.0007..0.0055).contains(&peaks[0]));
            assert!((0.002..0.022).contains(&peaks[1]));
            assert!((0.005..0.075).contains(&peaks[2]) && rebound);
            assert!(peak_time[0] < peak_time[1] && last_motion < 0.65);
        }
    }

    #[test]
    fn neither_clasp_swings_through_the_thigh_on_direction_changes() {
        for side in [-1., 1.] {
            let mut bag = pouch(side);
            let root = pocket_fit(side).0.translation;
            for k in 0..240 {
                let t = k as f32 / 60.;
                bag.step(
                    Vec3::X * (t * 13.).sin() * 0.07,
                    Quat::IDENTITY,
                    Vec3::ZERO,
                    1. / 60.,
                );
                let end = root
                    + pocket_rotation(side, &bag, Transform::IDENTITY, -1.) * Vec3::NEG_Y * 0.061;
                assert!((0.06395..0.0693).contains(&(end.x * side)), "{end}");
                assert!((end.distance(root) - 0.061).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn whip_bends_clear_of_the_helmet_and_lies_above_the_floor() {
        let head = Capsule {
            a: Vec3::Y * 0.48,
            b: Vec3::Y * 0.73,
            radius: 0.15,
        };
        let root = SOCKET;
        for i in -30..=30 {
            let pose = Quat::from_rotation_x(i as f32 * 0.01);
            let turn = constrained(root, pose, ELBOW, head, 0., 0.012);
            let mid = root + turn * ELBOW;
            assert!(head.normal(mid).length() >= 0.1619, "{mid}");
            let fallen = vec3(-0.2, 0.043, 0.1);
            let roll = Quat::from_rotation_x(1.7 + 0.01 * i as f32);
            let tip = fallen + constrained(fallen, roll, END, head, 0., 0.006) * END;
            assert!(tip.y >= 0.00599, "{tip}");
            assert!((tip.distance(fallen) - END.length()).abs() < 1e-5);
        }
    }
}
