//! Live, collapse, dummy and shadow systems pose the kit joints for the
//! boots, carrier and head (#164). Each frame, `crate::skeleton` solves the
//! continuous body from those joints with fixed bone lengths.
use super::*;
use fc_sim::character_profile::FaceDriver;

#[path = "face_speech.rs"]
mod face_speech;
use crate::skeleton::{self, BONES, Drivers};

const MODEL: &str = "kit/soldier.glb";

#[derive(Component)]
pub(super) struct SkinnedBody {
    profile: usize,
    bones: Vec<Entity>,
    /// The trousers' and the jacket's nodes, which hold the weights of
    /// their corrective shapes, and where in `CORRECTIVES` each starts.
    shapes: Vec<(Entity, usize)>,
}

/// The soldier's pose-space corrective shapes (plan 3.2), in the order
/// `scripts/make-skinned-soldier.py` writes them: the trousers' first, then
/// the jacket's, left side first.
const CORRECTIVES: [&str; 6] = [
    "kneeFold.L",
    "kneeFold.R",
    "seat.L",
    "seat.R",
    "deltoid.L",
    "deltoid.R",
];
/// Where each region's shapes start in `CORRECTIVES`.
const SHAPES_FROM: [(&str, usize); 2] = [("trousers", 0), ("jacket", 4)];
/// Degrees over which each corrective fades in: the knee's folds from a
/// slight bend to a deep crouch, the seat's round from a stride's hip
/// flexion to a crouch's, and the deltoid from the rest A-pose (41 degrees
/// off the chest's down) to the elbow level with the shoulder and above.
const KNEE_FOLDS: (f32, f32) = (15., 110.);
const SEAT_ROUND: (f32, f32) = (45., 100.);
const DELTOID_LIFT: (f32, f32) = (50., 100.);

/// Each corrective's weight, as in `CORRECTIVES`, from the solved bones:
/// the knee's bend, the thigh's swing forward of the pelvis and the upper
/// arm's lift off the chest's down.
fn corrective_weights(bones: &[Transform; BONES.len()]) -> [f32; CORRECTIVES.len()] {
    use skeleton::*;
    let fade = |deg: f32, (from, to): (f32, f32)| ((deg - from) / (to - from)).clamp(0., 1.);
    let at = |bone: usize| bones[bone].translation;
    let legs = [
        (UPPERLEG01_L, LOWERLEG01_L, FOOT_L),
        (UPPERLEG01_R, LOWERLEG01_R, FOOT_R),
    ];
    let arms = [(UPPERARM01_L, LOWERARM01_L), (UPPERARM01_R, LOWERARM01_R)];
    let mut out = [0.; CORRECTIVES.len()];
    for (i, (hip, knee, foot)) in legs.into_iter().enumerate() {
        let (thigh, shin) = (at(knee) - at(hip), at(foot) - at(knee));
        out[i] = fade(thigh.angle_between(shin).to_degrees(), KNEE_FOLDS);
        let thigh = bones[ROOT].rotation.inverse() * thigh;
        out[2 + i] = fade((-thigh.z).atan2(-thigh.y).to_degrees(), SEAT_ROUND);
    }
    for (i, (shoulder, elbow)) in arms.into_iter().enumerate() {
        let upper = bones[SPINE01].rotation.inverse() * (at(elbow) - at(shoulder));
        out[4 + i] = fade(upper.angle_between(Vec3::NEG_Y).to_degrees(), DELTOID_LIFT);
    }
    out
}

/// A kit model whose cloth shell the skinned body replaces. Its hard parts
/// stay: pockets, straps and knee protectors.
#[derive(Component)]
pub(super) struct Bare;

/// Hides the cloth shells of newly spawned `Bare` kit models.
pub(super) fn bare(
    mut commands: Commands,
    parts: Query<Entity, With<Bare>>,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    for part in &parts {
        let mut spawned = false;
        for e in children.iter_descendants(part) {
            spawned = true;
            let Ok(name) = names.get(e) else { continue };
            if name.ends_with("_camo") || name.as_str() == "gusset" {
                commands.entity(e).insert(Visibility::Hidden);
                continue;
            }
            // The thigh gear was modelled over a looser cloth shell. The
            // skinned trousers sit closer to the leg and further forward.
            let Some(side) = name
                .strip_prefix("thigh-left_")
                .map(|rest| (-1., rest))
                .or_else(|| name.strip_prefix("thigh-right_").map(|rest| (1., rest)))
            else {
                continue;
            };
            match side {
                (sign, "625f40" | "232528") => {
                    super::garment::hang_pocket(&mut commands, part, e, sign);
                }
                (_, "43442e") => {
                    commands
                        .entity(e)
                        .insert(Transform::from_xyz(0., 0., 0.).with_scale(vec3(1.15, 1., 1.)));
                }
                _ => {}
            }
        }
        if spawned {
            commands.entity(part).remove::<Bare>();
        }
    }
}

/// How many terms of the rotation's power series the toe shapes carry:
/// morph `k` is weighted by pitch^(k+1). Six terms keep the arc within
/// 0.1 mm of exact up to 70 degrees.
const TOE_TERMS: usize = 6;

/// Counter-rotate the toe box about the gait's ball contact. Each vertex
/// turns through its own share of the pitch, so the crease bends in an arc:
/// a share of a chord pulled the vamp down and in towards the ball, and the
/// leather bulged over the outsole. A rotation by `share * pitch` is a power
/// series in the pitch, one morph per term. The front of the boot, the
/// 10 cm of toe box past the ball, turns rigidly and lies flat; the sole
/// bends over 1.6 cm behind the ball, the vamp over about 4 cm across it,
/// so nothing ahead of the ball goes into the ground. The GLB nodes have
/// non-uniform scale. Work in boot space, then return mesh-local deltas.
fn toe_shapes(
    position: Vec3,
    normal: Vec3,
    node: &Transform,
) -> [bevy::mesh::morph::MorphAttributes; TOE_TERMS] {
    use bevy::mesh::morph::MorphAttributes;
    let offset = node.transform_point(position) - crate::injury::BOOT_BALL;
    // Leave the ankle and laces alone. The leather creases over a wider
    // band than the rubber outsole, starting a little ahead of the ball.
    let leather = (offset.y / 0.05).clamp(0., 1.);
    let ahead = -0.012 * leather;
    let behind = 0.016 + 0.012 * leather;
    let t = ((behind - offset.z) / (behind - ahead)).clamp(0., 1.);
    let share = t * t * (3. - 2. * t);
    let n = normal / node.scale;
    // sin(a) and 1 - cos(a) with a = share * pitch, term by term.
    let mut factorial = 1.;
    std::array::from_fn(|k| {
        let power = k as i32 + 1;
        factorial *= power as f32;
        let sign = if (k / 2) % 2 == 0 { 1. } else { -1. };
        let c = sign * share.powi(power) / factorial;
        let shape = |v: Vec3| {
            if k % 2 == 0 {
                Vec3::X.cross(v) * c
            } else {
                -v.with_x(0.) * c
            }
        };
        MorphAttributes::new(
            shape(offset) / node.scale,
            shape(n) * node.scale,
            Vec3::ZERO,
        )
    })
}

/// Terms of the power series of the shaft's pitch on the shin, and of its
/// roll, which stays under about 15 degrees.
const SHAFT_TERMS: usize = 6;
const ROLL_TERMS: usize = 2;
/// Every boot morph: the toe's terms, then the shaft's pitch and roll.
const BOOT_TERMS: usize = TOE_TERMS + SHAFT_TERMS + ROLL_TERMS;
/// The top of the boot's collar, metres above the ankle in boot space.
const COLLAR: f32 = 0.126;

/// The shaft follows 100% of the shin's turn at the collar, falling to 90%
/// 8 cm below it and to zero over the next 5 cm at the ankle and instep.
/// The toe box (the front 9 cm) stays rigid.
fn shaft_share(offset: Vec3) -> f32 {
    let smooth = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let below = COLLAR - offset.y;
    if below < 0.08 {
        return 1. - 0.1 * below.max(0.) / 0.08;
    }
    0.9 * smooth(1. - (below - 0.08) / 0.05) * smooth((offset.z + 0.14) / 0.04)
}

/// The boot's shaft turned about the ankle, the boot's origin, through its
/// share of the shin's turn: pitch about X as a power series like the toe's,
/// then roll about Z to second order. Mesh-local deltas, as `toe_shapes`.
fn shaft_shapes(
    position: Vec3,
    normal: Vec3,
    node: &Transform,
) -> [bevy::mesh::morph::MorphAttributes; SHAFT_TERMS + ROLL_TERMS] {
    use bevy::mesh::morph::MorphAttributes;
    let offset = node.transform_point(position);
    let share = shaft_share(offset);
    let n = normal / node.scale;
    let mut factorial = 1.;
    std::array::from_fn(|k| {
        let (axis, term) = if k < SHAFT_TERMS {
            (Vec3::X, k)
        } else {
            (Vec3::Z, k - SHAFT_TERMS)
        };
        if term == 0 {
            factorial = 1.;
        }
        let power = term as i32 + 1;
        factorial *= power as f32;
        let sign = if (term / 2) % 2 == 0 { 1. } else { -1. };
        let c = sign * share.powi(power) / factorial;
        let shape = |v: Vec3| {
            if term % 2 == 0 {
                axis.cross(v) * c
            } else {
                -(v - axis * v.dot(axis)) * c
            }
        };
        MorphAttributes::new(
            shape(offset) / node.scale,
            shape(n) * node.scale,
            Vec3::ZERO,
        )
    })
}

/// The shaft's weights for a boot whose shin runs up `shin` (a unit
/// vector in the soldier's frame): the shin's pitch and roll off the
/// boot's up, each term a power of it.
fn shaft_weights(boot: &Transform, shin: Vec3) -> [f32; SHAFT_TERMS + ROLL_TERMS] {
    let d = boot.rotation.inverse() * shin;
    let pitch = d.z.atan2(d.y).clamp(-1.6, 1.6);
    let roll = (-d.x).atan2(d.y.hypot(d.z)).clamp(-0.5, 0.5);
    std::array::from_fn(|k| {
        if k < SHAFT_TERMS {
            pitch.powi(k as i32 + 1)
        } else {
            roll.powi((k - SHAFT_TERMS) as i32 + 1)
        }
    })
}

/// Build the shared shapes once per boot mesh. Each boot supplies
/// its own weights to the leather upper and the outsole.
pub(super) fn bind_boot(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
    parts: Query<&Mesh3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
) {
    use bevy::mesh::{
        VertexAttributeValues::Float32x3,
        morph::{MeshMorphWeights, MorphWeights},
    };
    for entity in children.iter_descendants(ready.entity) {
        let Ok((name, node)) = nodes.get(entity) else {
            continue;
        };
        if !matches!(name.as_str(), "shin_493e32" | "shin_272821") {
            continue;
        }
        for child in children.iter_descendants(entity) {
            let Ok(part) = parts.get(child) else { continue };
            let Some(mesh) = meshes.get(part.id()) else {
                continue;
            };
            if !mesh.has_morph_targets() {
                let (Some(Float32x3(positions)), Some(Float32x3(normals))) = (
                    mesh.attribute(Mesh::ATTRIBUTE_POSITION),
                    mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
                ) else {
                    continue;
                };
                let shapes: Vec<Vec<_>> = positions
                    .iter()
                    .zip(normals)
                    .map(|(&p, &n)| {
                        let (p, n) = (p.into(), n.into());
                        let mut all = toe_shapes(p, n, node).to_vec();
                        all.extend(shaft_shapes(p, n, node));
                        all
                    })
                    .collect();
                let targets = (0..BOOT_TERMS)
                    .flat_map(|k| shapes.iter().map(move |s| s[k]))
                    .collect();
                meshes
                    .get_mut(part.id())
                    .unwrap()
                    .set_morph_targets(targets);
            }
            commands
                .entity(child)
                .insert(MeshMorphWeights::Reference(ready.entity));
        }
    }
    commands
        .entity(ready.entity)
        .insert(MorphWeights::new(vec![0.; BOOT_TERMS], None).unwrap());
}

/// How far the toe box reaches past the ball of the boot, metres.
const TOE: f32 = 0.107;

fn toe_weights(boot: &Transform) -> [f32; TOE_TERMS] {
    // The toe tip stays on the ground while the ball lifts, until the ball
    // is a toe's length up. A boot rolled onto its side in prone cannot take
    // load across the ball.
    let clearance = boot.transform_point(crate::injury::BOOT_BALL).y;
    let up = (boot.rotation * Vec3::Y).y;
    let sin = (boot.rotation * Vec3::Z).y.max(0.);
    let toe = (clearance.abs() / TOE).min(1.).asin();
    let pitch = (sin.atan2(up.max(0.)) - toe).max(0.) * ((up - 0.25) / 0.25).clamp(0., 1.);
    std::array::from_fn(|k| pitch.powi(k as i32 + 1))
}

type Boots<'w, 's> = Query<
    'w,
    's,
    (
        &'static kit::Joint,
        &'static Transform,
        &'static ChildOf,
        Option<&'static mut bevy::mesh::morph::MorphWeights>,
    ),
>;

/// Bend each boot's toe box at the ball and turn its shaft with the shin.
pub(super) fn flex_boots(mut joints: Boots) {
    let shins: Vec<_> = joints
        .iter()
        .filter_map(|(joint, at, parent, _)| match *joint {
            kit::Joint::Shin(side) => Some((parent.parent(), side, at.rotation * Vec3::Y)),
            _ => None,
        })
        .collect();
    for (joint, boot, parent, weights) in &mut joints {
        let (&kit::Joint::Boot(side), Some(mut weights)) = (joint, weights) else {
            continue;
        };
        let shin = shins
            .iter()
            .find(|(p, s, _)| *p == parent.parent() && *s == side)
            .map_or(boot.rotation * Vec3::Y, |(_, _, up)| *up);
        let mut next = [0.; BOOT_TERMS];
        next[..TOE_TERMS].copy_from_slice(&toe_weights(boot));
        next[TOE_TERMS..].copy_from_slice(&shaft_weights(boot, shin));
        if weights.weights() != next {
            weights.weights_mut().copy_from_slice(&next);
        }
    }
}

/// The two materials share a ring in the wrist plane. Fill the narrow
/// spots on both copies of the seam, tapering into the glove and sleeve.
/// Use bind space so flexion and twist keep the two edges together.
fn cuff_point(p: Vec3) -> Option<(Vec3, Vec3, f32)> {
    use skeleton::*;
    let (elbow, wrist) = if p.x < 0. {
        (LOWERARM01_L, WRIST_L)
    } else {
        (LOWERARM01_R, WRIST_R)
    };
    let offset = p - BONES[wrist].head;
    if offset.length_squared() > 0.05_f32.powi(2) {
        return None;
    }
    let axis = (BONES[wrist].head - BONES[elbow].head).normalize();
    let depth = axis.dot(offset);
    let radial = offset - axis * depth;
    let width = radial.length();
    if width < 0.012 || depth.abs() >= 0.023 {
        return None;
    }
    let normal = radial / width;
    let radius = 0.032 - 0.30 * depth.abs();
    let blend = (1. - depth.abs() / 0.016).clamp(0., 1.);
    Some((p + normal * (radius - width).max(0.), normal, blend))
}

fn bind_cuffs(
    ready: On<bevy::world_serialization::WorldInstanceReady>,
    children: Query<&Children>,
    names: Query<&Name>,
    parts: Query<&Mesh3d>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    use bevy::mesh::VertexAttributeValues::Float32x3;
    for node in children.iter_descendants(ready.entity) {
        let Ok(name) = names.get(node) else { continue };
        if !matches!(name.as_str(), "glove" | "jacket") {
            continue;
        }
        for entity in children.iter_descendants(node) {
            let Ok(part) = parts.get(entity) else {
                continue;
            };
            let Some(mesh) = meshes.get(part.id()) else {
                continue;
            };
            let Some(Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
                continue;
            };
            // Shared by all soldiers. Avoid re-uploading a fitted mesh.
            if !points.iter().any(|&v| {
                let p = Vec3::from(v);
                cuff_point(p).is_some_and(|(q, _, _)| p.distance_squared(q) > 1e-12)
            }) {
                continue;
            }
            let Some(mut mesh) = meshes.get_mut(part.id()) else {
                continue;
            };
            let Some(Float32x3(points)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) else {
                continue;
            };
            let mut seam = Vec::new();
            for (i, p) in points.iter_mut().enumerate() {
                if let Some((fitted, normal, blend)) = cuff_point((*p).into()) {
                    *p = fitted.into();
                    seam.push((i, normal, blend));
                }
            }
            // The split edge otherwise shades like a row of sharp folds.
            if let Some(Float32x3(normals)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) {
                for (i, normal, blend) in seam {
                    let old = Vec3::from(normals[i]);
                    normals[i] = old.lerp(normal, blend).normalize_or(normal).into();
                }
            }
        }
    }
}

/// Adds the skinned body to a soldier spawned by `kit::soldier`.
pub(super) fn spawn(body: &mut ChildSpawnerCommands, assets: &AssetServer, profile: usize) {
    body.spawn((
        SkinnedBody {
            profile,
            bones: Vec::new(),
            shapes: Vec::new(),
        },
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(MODEL))),
        Transform::default(),
        Visibility::default(),
    ))
    .observe(bind_cuffs);
}

/// Where a `kit::segment` starts and ends.
fn ends(segment: &Transform) -> (Vec3, Vec3) {
    let length = segment.scale.y * 0.34;
    let along = segment.rotation * Vec3::Y * length;
    (
        segment.translation - along * 0.53,
        segment.translation + along * 0.47,
    )
}

type KitJoints<'w, 's> = Query<
    'w,
    's,
    (
        &'static kit::Joint,
        &'static Transform,
        Option<&'static Children>,
    ),
>;
type KitArms<'w, 's> = Query<'w, 's, (&'static kit::ArmJoint, &'static Transform)>;
type HeldGlasses<'w, 's> = Query<'w, 's, &'static Visibility, With<super::binoculars::InHand>>;

/// The skeleton's drivers from a soldier's posed kit joints.
fn drivers(
    soldier: &Children,
    joints: &KitJoints,
    arm_joints: &KitArms,
    glasses: &HeldGlasses,
) -> Option<Drivers> {
    let mut d = skeleton::rest_drivers();
    d.fingers = skeleton::RIFLE_FINGERS;
    let mut arms = None;
    let mut hands = [Transform::IDENTITY; 2];
    let mut uppers = [None; 2];
    let (mut magazine, mut rifle) = (None, None);
    for child in soldier.iter() {
        let Ok((joint, at, children)) = joints.get(child) else {
            continue;
        };
        let side = |s: f32| usize::from(s > 0.);
        match *joint {
            kit::Joint::Head => d.head = *at,
            kit::Joint::Chest => d.chest = *at,
            kit::Joint::Pelvis => d.pelvis = at.rotation,
            kit::Joint::Arms => {
                d.arms = *at;
                arms = children;
            }
            kit::Joint::Thigh(s) => d.hips[side(s)] = at.translation,
            kit::Joint::Shin(s) => d.knees[side(s)] = at.translation,
            kit::Joint::Boot(s) => {
                d.ankles[side(s)] = at.translation;
                d.feet[side(s)] = at.rotation * Quat::from_rotation_y(s * 0.08);
            }
        }
    }
    let mut on_glasses = false;

    for child in arms?.iter() {
        on_glasses |= glasses.get(child).is_ok_and(|v| *v != Visibility::Hidden);
        let Ok((part, at)) = arm_joints.get(child) else {
            continue;
        };
        match *part {
            kit::ArmJoint::Upper(s) => uppers[usize::from(s > 0.)] = Some(ends(at)),
            kit::ArmJoint::SupportHand => hands[0] = *at,
            kit::ArmJoint::Magazine => magazine = Some(at.translation),
            kit::ArmJoint::Rifle => rifle = Some(*at),
            kit::ArmJoint::GripHand => hands[1] = *at,
            _ => {}
        }
    }
    if let (Some(magazine), Some(rifle)) = (magazine, rifle) {
        let palm = rifle.transform_point(crate::injury::RIFLE + crate::injury::PALM);
        if hands[1].translation.distance(palm) < 0.01 {
            d.rifle = Some(d.arms.rotation * rifle.rotation);
        }
        d.fingers = hand_fingers(hands.map(|h| h.translation), magazine, rifle);
    }
    if on_glasses {
        d.fingers = crate::injury::glasses_fingers(hands[0].translation.y > 0.);
    }
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let (shoulder, elbow) = uppers[i]?;
        d.shoulders[i] = d.arms.transform_point(shoulder);
        d.elbows[i] = d.arms.transform_point(elbow);
        d.held[i] = d.arms.transform_point(hands[i].translation);
        d.hands[i] = d.arms.rotation * hands[i].rotation * skeleton::grip_rotation(side);
    }
    kit::contact::fit(&mut d, rifle, on_glasses, arms?, arm_joints);
    Some(d)
}

/// Linear skinning rounds away the elbow point as the arm folds. Push
/// the sleeve either side of the crease out along the bend bisector: the
/// forearm's sleeve moves out, and the upper arm's two bones swing about
/// the shoulder so their end at the elbow moves out with it. Moving the
/// upper sleeve bone alone bent the upper arm halfway down, where its
/// weight takes over from the shoulder's, and the arm read as a curved
/// tube. Keep the shoulder, cuff and solved hand fixed.
fn shape_sleeves(bones: &mut [Transform; BONES.len()]) {
    use skeleton::*;
    for (upper, sleeve, elbow, wrist) in [
        (UPPERARM01_L, UPPERARM02_L, LOWERARM01_L, WRIST_L),
        (UPPERARM01_R, UPPERARM02_R, LOWERARM01_R, WRIST_R),
    ] {
        let shoulder = bones[upper].translation;
        let at = bones[elbow].translation;
        let arm = (at - shoulder).normalize_or_zero();
        let fore = (bones[wrist].translation - at).normalize_or_zero();
        // Reach full projection a little beyond 60 degrees of flexion.
        let bend = ((0.95 - arm.dot(fore)) / 0.5).clamp(0., 1.);
        let clearance = (at.y - 0.05).clamp(0., 0.018);
        let point = (arm - fore).normalize_or_zero() * (clearance * bend);
        let swing = Quat::from_rotation_arc(arm, (at + point - shoulder).normalize_or_zero());
        bones[upper].rotation = swing * bones[upper].rotation;
        let to = bones[sleeve].translation - shoulder;
        bones[sleeve].translation = shoulder + swing * to;
        bones[sleeve].rotation = swing * bones[sleeve].rotation;
        bones[elbow].translation += point;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn pose(
    mut commands: Commands,
    mut bodies: Query<(Entity, &mut SkinnedBody, &ChildOf)>,
    soldiers: Query<&Children>,
    falls: Query<(
        Option<&kit::Remote>,
        Option<&kit::LocalShadowBody>,
        Option<&kit::Dummy>,
    )>,
    joints: KitJoints,
    arm_joints: KitArms,
    names: Query<&Name>,
    meshes: Query<(), With<Mesh3d>>,
    parents: Query<&ChildOf>,
    mut bones: Query<&mut Transform, (Without<kit::Joint>, Without<kit::ArmJoint>)>,
    wardrobe: Res<garment::Wardrobe>,
    (cameras, places, mut frame, glasses, mut morphs): (
        Query<&GlobalTransform, With<Camera3d>>,
        Query<&GlobalTransform>,
        Local<u32>,
        HeldGlasses,
        Query<&mut bevy::mesh::morph::MorphWeights, Without<kit::Joint>>,
    ),
) {
    *frame = frame.wrapping_add(1);
    let eyes: Vec<Vec3> = cameras.iter().map(GlobalTransform::translation).collect();
    for (entity, mut body, parent) in &mut bodies {
        if body.bones.is_empty() {
            let mut found = vec![None; BONES.len()];
            let mut shapes = Vec::new();
            for e in soldiers.iter_descendants(entity) {
                if let Ok(name) = names.get(e)
                    && let Some(i) = BONES.iter().position(|b| b.name == name.as_str())
                {
                    found[i] = Some(e);
                }
                if meshes.contains(e) {
                    let node = parents.get(e).ok().map(ChildOf::parent);
                    let region = node
                        .and_then(|p| names.get(p).ok())
                        .map(|n| n.as_str().to_owned())
                        .unwrap_or_default();
                    if let (Some(node), Some(&(_, from))) =
                        (node, SHAPES_FROM.iter().find(|(r, _)| *r == region))
                        && !shapes.iter().any(|(n, _)| *n == node)
                    {
                        shapes.push((node, from));
                    }
                    let mut piece = commands.entity(e);
                    piece.insert((
                        bevy::camera::visibility::NoAutoAabb,
                        bevy::camera::primitives::Aabb::from_min_max(
                            Vec3::splat(-2.),
                            Vec3::splat(2.),
                        ),
                    ));
                    match region.as_str() {
                        "jacket" | "trousers" => {
                            piece.insert(MeshMaterial3d(wardrobe.uniforms[body.profile].clone()));
                        }
                        "neck" => {
                            piece.insert(MeshMaterial3d(wardrobe.necks[body.profile].clone()));
                        }
                        _ => {}
                    }
                }
            }
            if found.iter().any(Option::is_none) {
                continue;
            }
            body.bones = found.into_iter().flatten().collect();
            body.shapes = shapes;
        }
        let Ok(soldier) = soldiers.get(parent.parent()) else {
            continue;
        };
        if let Ok(at) = places.get(parent.parent()) {
            let near = eyes
                .iter()
                .map(|eye| eye.distance(at.translation()))
                .fold(f32::INFINITY, f32::min);
            if !lod_due(near, *frame, entity.index_u32()) {
                continue;
            }
        }
        let Some(mut d) = drivers(soldier, &joints, &arm_joints, &glasses) else {
            continue;
        };
        let mut grip = None;
        if let Ok((remote, shadow, dummy)) = falls.get(parent.parent()) {
            if let Some(fall) = remote
                .and_then(|r| r.collapse.as_ref())
                .or_else(|| shadow.and_then(|s| s.collapse.as_ref()))
                .or_else(|| dummy.and_then(|d| d.collapse.as_ref()))
            {
                fall.release_hands(&mut d);
            } else {
                kit::throw_fingers(remote, shadow, &mut d);
                grip = remote
                    .and_then(kit::Remote::grip)
                    .or_else(|| shadow.and_then(|s| s.grip));
            }
        }
        let mut solved = kit::contact::solve_live(&mut d, grip);
        shape_sleeves(&mut solved);
        trace::bones(
            parent.parent(),
            body.profile == super::character_profile::VETERAN,
            &d,
            &solved,
        );
        let shape = corrective_weights(&solved);
        for &(node, from) in &body.shapes {
            if let Ok(mut weights) = morphs.get_mut(node) {
                let out = weights.weights_mut();
                let n = out.len().min(shape.len() - from);
                if out[..n] != shape[from..from + n] {
                    out[..n].copy_from_slice(&shape[from..from + n]);
                }
            }
        }
        let posed = skeleton::local(&solved);
        for (bone, at) in body.bones.iter().zip(posed) {
            if let Ok(mut transform) = bones.get_mut(*bone) {
                *transform = at;
            }
        }
    }
}

/// The support hand's fingers, thumb first, from where it is in the
/// `Joint::Arms` frame: wrapped round the handguard at rest, cupping the
/// magazine when it holds it through a reload, half open between.
fn support_fingers(hand: Vec3, magazine: Vec3, rifle: Vec3) -> [f32; 5] {
    use crate::injury::{CARRY_SUPPORT, PRONE_SUPPORT, RIFLE};
    const OPEN: [f32; 5] = [0.25, 0.07, 0.18, 0.18, 0.18];
    const CUP: [f32; 5] = [0.5, 0.7, 0.75, 0.8, 0.85];
    let near = |at: Vec3| 1. - ((hand.distance(at) - 0.019) / 0.04).clamp(0., 1.);
    let guard = near(rifle + RIFLE + CARRY_SUPPORT).max(near(rifle + RIFLE + PRONE_SUPPORT));
    let cup = near(magazine - Vec3::Y * 0.055);
    std::array::from_fn(|f| {
        let grip = skeleton::RIFLE_FINGERS[0][f];
        let at_rest = grip + (OPEN[f] - grip) * (1. - guard);
        at_rest + (CUP[f] - at_rest) * cup
    })
}

/// Both hands' fingers, thumb first, in the `Joint::Arms` frame. On the
/// rifle they grip it (the support hand as in [`support_fingers`]); once the
/// firing hand leaves the pistol grip to hold something else, such as
/// binoculars, both close round it.
fn hand_fingers(hands: [Vec3; 2], magazine: Vec3, rifle: Transform) -> [[f32; 5]; 2] {
    use crate::injury::{PALM, RIFLE};
    const WRAP: [f32; 5] = [0.55, 0.65, 0.75, 0.8, 0.85];
    let off =
        ((hands[1].distance(rifle.transform_point(RIFLE + PALM)) - 0.03) / 0.08).clamp(0., 1.);
    let mix = |a: [f32; 5], t: f32| std::array::from_fn(|f| a[f] + (WRAP[f] - a[f]) * t);
    let cupping =
        1. - ((hands[0].distance(magazine - Vec3::Y * 0.055) - 0.015) / 0.06).clamp(0., 1.);
    [
        mix(
            support_fingers(
                hands[0],
                magazine,
                rifle.transform_point(RIFLE + crate::injury::GRIP) - RIFLE - crate::injury::GRIP,
            ),
            off * (1. - cupping),
        ),
        mix(skeleton::RIFLE_FINGERS[1], off),
    ]
}

/// The 52 ARKit blend shapes, in Apple's `ARFaceAnchor.BlendShapeLocation`
/// order, as `scripts/add-arkit-shapes.py` names the face targets. "Left"
/// is the soldier's own left.
pub(super) const ARKIT: [&str; 52] = [
    "eyeBlinkLeft",
    "eyeLookDownLeft",
    "eyeLookInLeft",
    "eyeLookOutLeft",
    "eyeLookUpLeft",
    "eyeSquintLeft",
    "eyeWideLeft",
    "eyeBlinkRight",
    "eyeLookDownRight",
    "eyeLookInRight",
    "eyeLookOutRight",
    "eyeLookUpRight",
    "eyeSquintRight",
    "eyeWideRight",
    "jawForward",
    "jawLeft",
    "jawRight",
    "jawOpen",
    "mouthClose",
    "mouthFunnel",
    "mouthPucker",
    "mouthLeft",
    "mouthRight",
    "mouthSmileLeft",
    "mouthSmileRight",
    "mouthFrownLeft",
    "mouthFrownRight",
    "mouthDimpleLeft",
    "mouthDimpleRight",
    "mouthStretchLeft",
    "mouthStretchRight",
    "mouthRollLower",
    "mouthRollUpper",
    "mouthShrugLower",
    "mouthShrugUpper",
    "mouthPressLeft",
    "mouthPressRight",
    "mouthLowerDownLeft",
    "mouthLowerDownRight",
    "mouthUpperUpLeft",
    "mouthUpperUpRight",
    "browDownLeft",
    "browDownRight",
    "browInnerUp",
    "browOuterUpLeft",
    "browOuterUpRight",
    "cheekPuff",
    "cheekSquintLeft",
    "cheekSquintRight",
    "noseSneerLeft",
    "noseSneerRight",
    "tongueOut",
];

/// The index of an ARKit shape in `ARKIT`, checked when compiled.
const fn arkit(name: &str) -> usize {
    let name = name.as_bytes();
    let mut k = 0;
    while k < ARKIT.len() {
        let shape = ARKIT[k].as_bytes();
        if shape.len() == name.len() {
            let mut i = 0;
            while i < name.len() && shape[i] == name[i] {
                i += 1;
            }
            if i == name.len() {
                return k;
            }
        }
        k += 1;
    }
    panic!("no such ARKit shape");
}

/// A left and right pair of ARKit shapes, subject's left first.
const fn pair(left: &str, right: &str) -> [usize; 2] {
    [arkit(left), arkit(right)]
}

const BLINK: [usize; 2] = pair("eyeBlinkLeft", "eyeBlinkRight");
const SQUINT: [usize; 2] = pair("eyeSquintLeft", "eyeSquintRight");
/// Every other shape that moves a side's lids, by side.
const LID_SHAPES: [[usize; 6]; 2] = [
    [
        arkit("eyeSquintLeft"),
        arkit("eyeWideLeft"),
        arkit("eyeLookUpLeft"),
        arkit("eyeLookDownLeft"),
        arkit("eyeLookInLeft"),
        arkit("eyeLookOutLeft"),
    ],
    [
        arkit("eyeSquintRight"),
        arkit("eyeWideRight"),
        arkit("eyeLookUpRight"),
        arkit("eyeLookDownRight"),
        arkit("eyeLookInRight"),
        arkit("eyeLookOutRight"),
    ],
];
/// The blink and the lids following the eyes: what every level of a
/// face's detail keeps running.
const LIDS: [usize; 10] = [
    BLINK[0],
    BLINK[1],
    arkit("eyeLookUpLeft"),
    arkit("eyeLookDownLeft"),
    arkit("eyeLookInLeft"),
    arkit("eyeLookOutLeft"),
    arkit("eyeLookUpRight"),
    arkit("eyeLookDownRight"),
    arkit("eyeLookInRight"),
    arkit("eyeLookOutRight"),
];
const CHEEK: [usize; 2] = pair("cheekSquintLeft", "cheekSquintRight");
const SMILE: [usize; 2] = pair("mouthSmileLeft", "mouthSmileRight");
const BROW_DOWN: [usize; 2] = pair("browDownLeft", "browDownRight");
const BROW_OUTER: [usize; 2] = pair("browOuterUpLeft", "browOuterUpRight");
const SNEER: [usize; 2] = pair("noseSneerLeft", "noseSneerRight");
const STRETCH: [usize; 2] = pair("mouthStretchLeft", "mouthStretchRight");
const LOWER_DOWN: [usize; 2] = pair("mouthLowerDownLeft", "mouthLowerDownRight");
const UPPER_UP: [usize; 2] = pair("mouthUpperUpLeft", "mouthUpperUpRight");
const PRESS: [usize; 2] = pair("mouthPressLeft", "mouthPressRight");
const JAW_OPEN: usize = arkit("jawOpen");

/// The 52 ARKit weights of one face for one frame. The drivers below add
/// to it; `face` writes it to the face's morph weights.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct FaceRig([f32; ARKIT.len()]);

impl Default for FaceRig {
    fn default() -> Self {
        Self([0.; ARKIT.len()])
    }
}

impl FaceRig {
    #[cfg(test)]
    fn get(&self, name: &str) -> f32 {
        self.0[ARKIT.iter().position(|n| *n == name).unwrap()]
    }
    fn add(&mut self, k: usize, w: f32) {
        self.0[k] += w;
    }
    fn both(&mut self, [l, r]: [usize; 2], w: f32) {
        self.0[l] += w;
        self.0[r] += w;
    }
    /// A smile raises the cheek pads 3-5 mm and lifts the lower lids, as
    /// `cheekSquint` and a little `eyeSquint` on its side; the smile shapes
    /// alone barely move them.
    fn lift_cheeks(&mut self) {
        for side in 0..2 {
            let smile = self.0[SMILE[side]];
            self.0[CHEEK[side]] = self.0[CHEEK[side]].max(0.8 * smile);
            self.0[SQUINT[side]] = self.0[SQUINT[side]].max(0.35 * smile);
        }
    }

    /// This frame's rig at a level of detail: all of it, the lids on the
    /// `held` expression, or the lids alone. The lids blink and follow the
    /// eyes at every distance, as the eyes themselves turn at every
    /// distance: held, they would stay looking one way as the eyes look
    /// another.
    fn level(self, held: &FaceRig, lod: FaceLod) -> FaceRig {
        let mut out = match lod {
            FaceLod::Full => return self,
            FaceLod::Frozen => *held,
            FaceLod::BlinkOnly => FaceRig::default(),
        };
        for k in LIDS {
            out.0[k] = self.0[k];
        }
        out
    }

    /// Part way, `t` from 0 to 1, from `from` to this rig, easing in and
    /// out; the lids, which run at every level, stay as they are unless
    /// `lids` says to blend them too.
    fn blend(self, from: &FaceRig, t: f32, lids: bool) -> FaceRig {
        let s = t * t * (3. - 2. * t);
        let mut out = self;
        for (k, (w, was)) in out.0.iter_mut().zip(from.0).enumerate() {
            if lids || !LIDS.contains(&k) {
                *w = was + (*w - was) * s;
            }
        }
        out
    }

    /// As a lid shuts past half way the other lid shapes give way to the
    /// blink, so the margins meet in one seam: added on a closed lid they
    /// pull it back open over the eye or fold it into a mound.
    fn shut_lids(&mut self) {
        for (blink, others) in BLINK.into_iter().zip(LID_SHAPES) {
            let t = ((self.0[blink] - 0.5) / 0.5).clamp(0., 1.);
            let give = 1. - t * t * (3. - 2. * t);
            for k in others {
                self.0[k] *= give;
            }
        }
    }
}

/// What a face reacts to on one frame.
#[derive(Clone, Copy, Default)]
struct Cue<'a> {
    seconds: f32,
    id: u64,
    alive: bool,
    /// A hit's flinch, 0 to 1.
    flinch: f32,
    /// A shot's report and recoil, 0 to 1.
    shot: f32,
    /// How far the sights are up, 0 to 1.
    ads: f32,
    /// Ground speed, metres a second.
    speed: f32,
    /// Sampled once by the body, even if the face skips a frame.
    respiration: Option<(f32, f32)>,
    /// Each eye's yaw right and pitch up, subject's left eye first.
    gaze: [Vec2; 2],
    /// When a large shift of his gaze started, which he blinks with.
    glanced: Option<f32>,
    /// Time into a callout, in TalkingHead's relative units, and its line.
    speech: Option<(f32, &'a [Spoken])>,
}

/// Every driver in turn, then the smile's cheeks and the lids giving way
/// to the blink: a soldier's whole face for one frame, as `Face::compose`
/// gives it with nothing held and the face close.
#[cfg(test)]
fn drive_with(cue: &Cue<'_>, driver: &FaceDriver) -> FaceRig {
    let mut rig = mix_with(cue, driver);
    rig.lift_cheeks();
    rig.shut_lids();
    rig
}

/// Every driver in turn, in order: idle, the blink, the lids following
/// the gaze, pain, aim, breath and speech. The smile's cheeks and the lids
/// giving way to the blink come after, once, on the weights this returns.
fn mix_with(cue: &Cue<'_>, driver: &FaceDriver) -> FaceRig {
    let mut rig = FaceRig::default();
    if !cue.alive {
        // Lids most of the way shut and the jaw slack.
        rig.both(BLINK, 0.75);
        rig.add(JAW_OPEN, 0.12);
        return rig;
    }
    let calm = 1. - cue.flinch.max(cue.ads).clamp(0., 1.);
    idle(&mut rig, cue.seconds, cue.id, calm, driver);
    let glance = cue
        .glanced
        .map_or(0., |start| blink_shape(cue.seconds - start));
    let blink = blink_with(cue.seconds, cue.id, driver)
        .max(glance)
        .max(0.8 * cue.shot);
    let shut = blink.max(cue.flinch);
    let lid = driver.lid_drift * lid_drift(cue.seconds, cue.id);
    rig.both(BLINK, lid + (1. - lid) * shut);
    // The lids follow the eyes up and down, less so as they shut.
    for (eye, right) in [(cue.gaze[0], false), (cue.gaze[1], true)] {
        for (name, w) in lids_with(eye, right, driver) {
            rig.add(arkit_index(name), w * (1. - shut));
        }
    }
    brows_follow(&mut rig, cue.gaze, driver);
    pain(&mut rig, cue.flinch.max(0.4 * cue.shot));
    aim(&mut rig, cue.ads);
    if let Some((t, line)) = cue.speech {
        for (viseme, w) in face_speech::weights(line, t) {
            for &(name, mix) in viseme.mix() {
                rig.add(arkit_index(name), w * mix);
            }
        }
    }
    breathe(&mut rig, cue, driver);
    for w in &mut rig.0 {
        *w = w.clamp(0., 1.);
    }
    rig
}

fn arkit_index(name: &str) -> usize {
    ARKIT.iter().position(|n| *n == name).unwrap()
}

/// Pain, from a hit's flinch: the eyes screwed shut under lowered brows,
/// the nose wrinkled and the mouth pulled wide and open. The jaw drops
/// 6-7 mm and the lips part about 6 mm at the centre, both corners pulled
/// out and down alike.
fn pain(rig: &mut FaceRig, flinch: f32) {
    if flinch <= 0. {
        return;
    }
    rig.both(SQUINT, 0.9 * flinch);
    rig.both(CHEEK, 0.5 * flinch);
    rig.both(BROW_DOWN, 0.8 * flinch);
    rig.add(arkit("browInnerUp"), 0.3 * flinch);
    rig.both(SNEER, 0.5 * flinch);
    rig.add(JAW_OPEN, 0.2 * flinch);
    rig.both(STRETCH, 0.4 * flinch);
    rig.both(LOWER_DOWN, 0.2 * flinch);
    rig.both(UPPER_UP, 0.3 * flinch);
}

/// Aiming: the right eye, behind the sights, narrows and its cheek rises;
/// the left one a little.
fn aim(rig: &mut FaceRig, ads: f32) {
    let [left, right] = SQUINT;
    rig.add(right, 0.6 * ads);
    rig.add(left, 0.15 * ads);
    rig.add(CHEEK[1], 0.4 * ads);
    rig.add(BROW_DOWN[1], 0.2 * ads);
}

/// Keep the mouth in phase with the chest through exertion and recovery.
fn breathe(rig: &mut FaceRig, cue: &Cue<'_>, driver: &FaceDriver) {
    let (breath, effort) = cue.respiration.unwrap_or_else(|| {
        // Standalone face previews lack a body clock.
        let effort = (cue.speed / 6.).clamp(0., 1.);
        let phase = (cue.id % 97) as f32 * 0.618;
        let rate = driver.breath_hz + 0.3 * effort;
        (
            (std::f32::consts::TAU * rate * cue.seconds + phase).sin(),
            effort,
        )
    });
    let inhale = 0.5 + 0.5 * breath;
    // At sprint pace (4.5 m/s) leave the jaw slightly parted even on
    // exhale. Follow the whole recovery tail, below the running threshold.
    let load = (effort / 0.75).min(1.);
    let open = driver.jaw_open * inhale + load * (0.035 + 0.055 * inhale);
    rig.0[JAW_OPEN] = rig.0[JAW_OPEN].max(open);
    rig.both(LOWER_DOWN, 0.13 * load * inhale);
    rig.both(SNEER, (0.025 + 0.17 * load) * inhale);
    let run = ((effort * 6. - 2.) / 1.5).clamp(0., 1.);
    rig.both(STRETCH, 0.35 * run);
    rig.both(BROW_DOWN, 0.3 * run);
    rig.both(SQUINT, 0.2 * run);

    // PP (p/b/m) holds contact for the whole consonant, including
    // overlaps with adjacent vowels. Ease over the half-unit shoulders
    // of the speech envelope. The nose and chest keep their own phase.
    let Some((t, line)) = cue.speech else { return };
    let x = line
        .iter()
        .filter(|v| v.0 == face_speech::Viseme::PP)
        .map(|&(_, start, duration)| 1. + 2. * (t - start).min(start + duration - t))
        .fold(0., f32::max)
        .min(1.);
    if x > 0. {
        let seal = x * x * (3. - 2. * x);
        for k in [JAW_OPEN, arkit("mouthFunnel"), arkit("mouthShrugUpper")]
            .into_iter()
            .chain(STRETCH)
            .chain(LOWER_DOWN)
            .chain(UPPER_UP)
        {
            rig.0[k] *= 1. - seal;
        }
        // Rolling the lips fully in pulls the corners apart on both scans.
        for k in [arkit("mouthRollLower"), arkit("mouthRollUpper")] {
            rig.0[k] *= 1. - 0.65 * seal;
        }
        rig.add(arkit("mouthClose"), 0.02 * seal);
    }
}

/// Small, slow, lopsided changes round the eyes, brows and mouth, each
/// channel on its own beat, so a face never holds a fixed stare:
/// TalkingHead's idle `mouth` and `misc` animations, scaled to read at a
/// few metres: 2-4 mm of brow and 1-2 mm of lid and cheek, each eased over
/// half a second. `calm`, 0 to 1, scales it: pain and aiming hold the face.
fn idle(rig: &mut FaceRig, seconds: f32, id: u64, calm: f32, driver: &FaceDriver) {
    let channels: [(usize, f32); 12] = [
        (BROW_OUTER[0], driver.brow_outer),
        (BROW_OUTER[1], driver.brow_outer),
        (arkit("browInnerUp"), driver.brow_inner),
        (BROW_DOWN[0], driver.brow_down),
        (BROW_DOWN[1], driver.brow_down),
        (SQUINT[0], driver.squint),
        (SQUINT[1], driver.squint),
        (CHEEK[0], driver.cheek),
        (CHEEK[1], driver.cheek),
        (arkit("mouthRollLower"), driver.mouth_roll),
        (PRESS[0], driver.press),
        (PRESS[1], driver.press),
    ];
    for (k, (shape, most)) in channels.into_iter().enumerate() {
        let seed = id.wrapping_mul(31).wrapping_add(k as u64 * 0x9E37);
        rig.add(shape, calm * most * wander(seconds, seed, 2.5, 0.5));
    }
}

/// The brows go with the eyes: each outer brow lifts as its eye looks up,
/// up to 2-3 mm at the lids' full travel, and the inner brows a little.
fn brows_follow(rig: &mut FaceRig, gaze: [Vec2; 2], driver: &FaceDriver) {
    for (side, eye) in gaze.into_iter().enumerate() {
        let up = ((eye.y - driver.rest_pitch_rad) / 0.45).clamp(0., 1.);
        rig.add(BROW_OUTER[side], 0.35 * up);
        rig.add(arkit("browInnerUp"), 0.1 * up);
    }
}

/// A value from 0 to 1 that holds for about `period` seconds (0.7 to
/// 1.3 times it) and then eases to a new one over `ease` seconds, drawn
/// from `seed`.
fn wander(seconds: f32, seed: u64, period: f32, ease: f32) -> f32 {
    let draw = |i: i64, salt: u64| {
        let n = (i as u64 ^ seed.wrapping_mul(0xA24B_AED4_963E_E407))
            .wrapping_add(salt)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let n = (n ^ (n >> 29)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (n >> 40) as f32 / (1u64 << 24) as f32
    };
    // The change into value `i` starts at `switch(i)`, in the first 30% of
    // the `i`th period.
    let switch = |i: i64| period * (i as f32 + 0.3 * draw(i, 1));
    let k = (seconds / period).floor() as i64;
    let i = if seconds < switch(k) { k - 1 } else { k };
    let t = ((seconds - switch(i)) / ease).clamp(0., 1.);
    let (from, to) = (draw(i - 1, 0), draw(i, 0));
    from + (to - from) * t * t * (3. - 2. * t)
}

/// How far the resting lids drift shut, 0 to 1: a new openness about
/// every 0.4 to 0.7 seconds, as Overgrowth's `UpdateBlink` does.
fn lid_drift(seconds: f32, id: u64) -> f32 {
    wander(seconds, id ^ 0x5851_F42D_4C95_7F2D, 0.55, 0.25)
}

/// A change of focus briefly lifts the leading brow and cheek. Compare
/// binocular direction to a slower fixation so convergence cancels and
/// a held look relaxes. The two corrective shapes stop short of the lids.
fn attention_lift(
    fixation: &mut Option<Vec2>,
    weights: &mut [f32],
    gaze: [Vec2; 2],
    strength: f32,
    dt: f32,
) {
    let direction = (gaze[0] + gaze[1]) * 0.5;
    let held = fixation.get_or_insert(direction);
    *held = held.lerp(direction, 1. - (-dt / 0.32).exp());
    let shift = direction - *held;
    // Ignore slow tracking drift. Reach full travel on a deliberate
    // refocus and ease the pads up more slowly than a saccade.
    let lift = ((shift.length() - 0.002) / 0.009).clamp(0., 1.) * strength;
    let side = shift.normalize_or_zero().x;
    let follow = 1. - (-dt / 0.12).exp();
    for (weight, share) in weights
        .iter_mut()
        .zip([0.72 - 0.28 * side, 0.72 + 0.28 * side])
    {
        *weight += (lift * share - *weight) * follow;
    }
}

/// A scanned face (`face1`, `Veteran head`) and the soldier it belongs to.
/// `face` drives its 52 ARKit shapes through a `FaceRig`; the older
/// `blink`, `wince` and `squeeze` targets stay in the file (the ARKit
/// `eyeBlink*` pair is `blink` split in two) at weight 0.
#[derive(Component)]
pub(super) struct Face {
    soldier: Option<Entity>,
    /// Each eye's gaze, subject's left eye first, set by `eyes`.
    gaze: [Vec2; 2],
    /// When a large shift of its gaze started, set by `eyes`.
    glanced: Option<f32>,
    fixation: Option<Vec2>,
    /// Its last weights before `FaceRig::shut_lids`, as shown.
    pub(super) rig: FaceRig,
    /// The expression it keeps at `FaceLod::Frozen`: what it had as it
    /// froze.
    held: FaceRig,
    /// Its level of detail.
    lod: FaceLod,
    /// What it showed as its level changed or its soldier died, and when,
    /// which it blends from for `FACE_BLEND`; and whether the lids blend
    /// too, as they do into death.
    from: Option<(FaceRig, f32, bool)>,
    /// Whether its soldier was alive when `rig` was kept.
    alive: bool,
}

impl Face {
    fn new(soldier: Option<Entity>) -> Self {
        Face {
            soldier,
            fixation: None,
            gaze: [Vec2::ZERO; 2],
            glanced: None,
            rig: FaceRig::default(),
            held: FaceRig::default(),
            lod: FaceLod::Full,
            from: None,
            alive: true,
        }
    }
}

/// Beyond this many metres from the nearest camera a face keeps the
/// expression it had and only its lids move (plan 1.7): at 15 m it is
/// about 25 pixels tall on a 1440p screen, too small to read a new
/// expression.
const FACE_FREEZE: f32 = 15.;
/// Beyond this a face rests with only its lids moving.
const FACE_BLINK_ONLY: f32 = 30.;
/// A face goes back to more detail only this many metres nearer than the
/// distance it left it at, so one at the border does not switch to and fro.
const FACE_LOD_MARGIN: f32 = 1.;
/// Seconds a face takes to blend to another level of detail, or from a
/// living expression to a dead one: about a blink.
const FACE_BLEND: f32 = 0.3;
/// The camera's field of view with nothing raised, in radians (see
/// `client::display`). A narrower one brings a face nearer on screen.
const UNZOOMED_FOV: f32 = 1.05;

/// How much of a face's rig runs at its distance, from the most.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
enum FaceLod {
    Full,
    Frozen,
    BlinkOnly,
}

impl Face {
    /// This frame's weights, in one ordered pass: the profile's drivers,
    /// the shapes `FC_FACE` holds, the smile's cheeks, the level of detail
    /// at this distance (on screen), the blend from a last change of level
    /// or from life, and last the other lid shapes giving way to the
    /// blink, once.
    ///
    /// A death shows at every distance, blending into the dead face; a
    /// respawn is a new body, with the level of its distance at once.
    fn compose(
        &mut self,
        cue: &Cue<'_>,
        driver: &FaceDriver,
        held: &[(usize, f32)],
        distance: f32,
    ) -> FaceRig {
        let mut live = mix_with(cue, driver);
        for &(k, w) in held {
            live.0[k] = w;
        }
        live.lift_cheeks();
        if !cue.alive {
            if self.alive {
                self.from = Some((self.rig, cue.seconds, true));
            }
            self.lod = FaceLod::Full;
        } else if !self.alive {
            self.from = None;
            self.held = live;
            self.lod = face_lod(distance, FaceLod::BlinkOnly);
        } else {
            let lod = face_lod(distance, self.lod);
            if lod != self.lod {
                if lod == FaceLod::Frozen {
                    self.held = live;
                }
                self.from = Some((self.rig, cue.seconds, false));
                self.lod = lod;
            }
        }
        let mut rig = live.level(&self.held, self.lod);
        if let Some((from, start, lids)) = self.from {
            let t = (cue.seconds - start) / FACE_BLEND;
            if t < 1. {
                rig = rig.blend(&from, t.max(0.), lids);
            } else {
                self.from = None;
            }
        }
        self.rig = rig;
        self.alive = cue.alive;
        rig.shut_lids();
        rig
    }
}

/// A face's level of detail at `distance` metres on screen, having been at
/// `was`: it returns to more detail only `FACE_LOD_MARGIN` nearer.
fn face_lod(distance: f32, was: FaceLod) -> FaceLod {
    let at = |distance| {
        if distance > FACE_BLINK_ONLY {
            FaceLod::BlinkOnly
        } else if distance > FACE_FREEZE {
            FaceLod::Frozen
        } else {
            FaceLod::Full
        }
    };
    let lod = at(distance);
    if lod < was {
        at(distance + FACE_LOD_MARGIN)
    } else {
        lod
    }
}

/// How far off a face at `distance` metres looks through a lens `fov`
/// radians wide: through a scope or binoculars, as near as their
/// magnification brings it.
fn on_screen(distance: f32, fov: f32) -> f32 {
    distance * (fov / 2.).tan() / (UNZOOMED_FOV / 2.).tan()
}

/// The teeth, tongue and mouth bag behind a scanned face's lips
/// (`scripts/add-mouth-interior.py`): a sibling of the face whose one
/// morph target, `jawOpen`, follows the face's own.
#[derive(Component)]
pub(super) struct Mouth;

type NewFace = (
    With<bevy::mesh::morph::MorphWeights>,
    Without<Face>,
    Without<Mouth>,
);

/// Callouts being spoken: each soldier's line and when it started, and who
/// is changing magazines. Whatever raises a soldier's voice calls `say`;
/// `FC_SAY` makes every soldier repeat a line every 3 seconds, for pictures.
#[derive(Resource, Default)]
pub(super) struct Speech(
    std::collections::HashMap<u64, (f32, Vec<Spoken>)>,
    std::collections::HashSet<u64>,
);

/// A viseme, its start and its length, in TalkingHead's relative units.
type Spoken = (face_speech::Viseme, f32, f32);

/// Seconds per TalkingHead relative unit: about 13 visemes a second, a
/// callout's brisk pace.
const SPEECH_UNIT: f32 = 0.075;

impl Speech {
    /// Start soldier `id` saying `text` at `seconds`.
    pub(super) fn say(&mut self, id: u64, text: &str, seconds: f32) {
        self.0.insert(id, (seconds, face_speech::visemes(text)));
    }

    /// Soldier `id` calls out his reload as it starts.
    fn reloading(&mut self, id: u64, reloading: bool, seconds: f32) {
        if !reloading {
            self.1.remove(&id);
        } else if self.1.insert(id) {
            self.say(id, RELOADING, seconds);
        }
    }

    /// How far into a line soldier `id` is, in relative units, and the line.
    fn at(speech: Option<&Self>, id: u64, seconds: f32) -> Option<(f32, &[Spoken])> {
        if let Some(line) = held_speech() {
            let t = (seconds - 1.).rem_euclid(3.);
            return Some((t / SPEECH_UNIT, line));
        }
        let (start, line) = speech?.0.get(&id)?;
        let t = (seconds - start) / SPEECH_UNIT;
        let end = line.last().map_or(0., |v| v.1 + v.2 + 0.5);
        (t < end).then_some((t, line.as_slice()))
    }
}

/// What a soldier says as his rifle reload starts. The reload reaches every
/// client in the snapshot; chat from a named player carries no soldier id,
/// and the bots keep their own callouts on the server.
const RELOADING: &str = "Reloading, cover me";

/// Let every living soldier call out the start of his reload.
pub(super) fn callouts(time: Res<Time>, remotes: Query<&kit::Remote>, mut speech: ResMut<Speech>) {
    let now = time.elapsed_secs();
    for remote in &remotes {
        speech.reloading(remote.id(), remote.alive() && remote.reload() > 0., now);
    }
}

/// `FC_SAY`, as in `Contact front`, has every soldier call it out every 3
/// seconds from 1 second in.
fn held_speech() -> Option<&'static [Spoken]> {
    static HELD: std::sync::OnceLock<Option<Vec<Spoken>>> = std::sync::OnceLock::new();
    HELD.get_or_init(|| {
        std::env::var("FC_SAY")
            .ok()
            .map(|s| face_speech::visemes(&s))
    })
    .as_deref()
}

/// Drive every face from its soldier: blinks and resting lids, the lids
/// following the eyes, pain, aiming, breathing and effort, callouts, and
/// small idle movement; lids most of the way shut once dead.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn face(
    profiles: Res<Profiles>,
    mut commands: Commands,
    time: Res<Time>,
    wounds: Res<super::wounds::WoundQueue>,
    flashes: Res<muzzle_flash::MuzzleFlashes>,
    speech: Option<Res<Speech>>,
    new: Query<(Entity, &Name), NewFace>,
    parents: Query<&ChildOf>,
    remotes: Query<&kit::Remote>,
    mut faces: Query<(&mut Face, &ChildOf, &mut bevy::mesh::morph::MorphWeights)>,
    mut mouths: Query<
        (&ChildOf, &mut bevy::mesh::morph::MorphWeights),
        (With<Mouth>, Without<Face>),
    >,
    (cameras, globals): (
        Query<(&GlobalTransform, &Projection), With<Camera3d>>,
        Query<&GlobalTransform>,
    ),
) {
    for (entity, name) in &new {
        if profiles.all.iter().any(|p| p.head.face == name.as_str()) {
            let soldier = parents
                .iter_ancestors(entity)
                .find(|e| remotes.contains(*e));
            commands.entity(entity).insert(Face::new(soldier));
        } else if profiles.all.iter().any(|p| p.head.mouth == name.as_str()) {
            commands.entity(entity).insert(Mouth);
        }
    }
    let now = time.elapsed_secs();
    let eyes: Vec<(Vec3, f32)> = cameras
        .iter()
        .map(|(at, lens)| {
            let fov = match lens {
                Projection::Perspective(lens) => lens.fov,
                _ => UNZOOMED_FOV,
            };
            (at.translation(), fov)
        })
        .collect();
    for (mut face, head, mut weights) in &mut faces {
        let Some(remote) = face.soldier.and_then(|e| remotes.get(e).ok()) else {
            continue;
        };
        let distance = globals.get(head.parent()).map_or(0., |at| {
            eyes.iter()
                .map(|(eye, fov)| on_screen(eye.distance(at.translation()), *fov))
                .fold(f32::INFINITY, f32::min)
        });
        let id = remote.id();
        let cue = Cue {
            seconds: now,
            id,
            alive: remote.alive(),
            flinch: wounds.flinches.get(&id).map_or(0., |f| f.angle()),
            shot: flashes.remotes.get(&id).map_or(0., |f| f.intensity()),
            ads: remote.ads(),
            speed: remote.speed(),
            respiration: Some((remote.breath().wave(), remote.breath().effort())),
            gaze: face.gaze,
            glanced: face.glanced,
            speech: Speech::at(speech.as_deref(), id, now),
        };
        let driver = &profiles.all[remote.profile].face_driver;
        let rig = face.compose(&held_cue(cue), driver, held_shapes(), distance);
        let Some(first) = weights.weights().len().checked_sub(ARKIT.len()) else {
            continue;
        };
        let out = weights.weights_mut();
        // The veteran has two extra correctives after blink, wince
        // and squeeze. Older heads have only the three legacy shapes.
        if remote.profile == super::character_profile::VETERAN && first == 5 {
            out[..3].fill(0.);
            let calm = if cue.alive && face.lod == FaceLod::Full {
                1. - cue.flinch.max(cue.ads).clamp(0., 1.)
            } else {
                0.
            };
            attention_lift(
                &mut face.fixation,
                &mut out[3..5],
                cue.gaze,
                calm,
                time.delta_secs(),
            );
        } else {
            out[..first].fill(0.);
        }
        if out[first..] != rig.0 {
            out[first..].copy_from_slice(&rig.0);
        }
        // The mouth shares the face's parent: the head's scene.
        let open = rig.0[JAW_OPEN];
        trace::face(id, out);
        for (mouth, mut inside) in &mut mouths {
            if mouth.parent() == head.parent() && inside.weights()[0] != open {
                inside.weights_mut()[0] = open;
            }
        }
    }
}

/// `FC_GAZE`, as in `0.2,-0.3`, holds every eye turned that far right and
/// up from rest (radians), for pictures of the lids following it.
fn held_gaze() -> Option<Vec2> {
    static HELD: std::sync::OnceLock<Option<Vec2>> = std::sync::OnceLock::new();
    *HELD.get_or_init(|| {
        let spec = std::env::var("FC_GAZE").ok()?;
        let (x, y) = spec.split_once(',').expect("FC_GAZE: yaw,pitch");
        Some(vec2(
            x.trim().parse().expect("FC_GAZE yaw"),
            y.trim().parse().expect("FC_GAZE pitch"),
        ))
    })
}

/// `FC_FACE`, as in `jawOpen=1,mouthSmileLeft=0.5`, holds those ARKit
/// shapes on every face, for pictures of them.
fn held_shapes() -> &'static [(usize, f32)] {
    static HELD: std::sync::OnceLock<Vec<(usize, f32)>> = std::sync::OnceLock::new();
    HELD.get_or_init(|| {
        let spec = std::env::var("FC_FACE").unwrap_or_default();
        spec.split(',')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (name, w) = s.split_once('=').unwrap_or((s, "1"));
                let k = ARKIT.iter().position(|n| *n == name);
                let k = k.unwrap_or_else(|| panic!("FC_FACE: no shape {name:?}"));
                (
                    k,
                    w.parse()
                        .unwrap_or_else(|_| panic!("FC_FACE: not a weight {w:?}")),
                )
            })
            .collect()
    })
}

/// `FC_CUE`, as in `flinch=1` or `ads=1,speed=3.5`, holds what the face
/// reacts to (`flinch`, `shot`, `ads`, `speed`) so a picture shows the
/// drivers themselves.
fn held_cue(mut cue: Cue) -> Cue {
    static HELD: std::sync::OnceLock<Vec<(String, f32)>> = std::sync::OnceLock::new();
    let held = HELD.get_or_init(|| {
        let spec = std::env::var("FC_CUE").unwrap_or_default();
        spec.split(',')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (name, w) = s.split_once('=').unwrap_or((s, "1"));
                let w = w
                    .parse()
                    .unwrap_or_else(|_| panic!("FC_CUE: not a number {w:?}"));
                (name.to_owned(), w)
            })
            .collect()
    });
    for (name, w) in held {
        match name.as_str() {
            "flinch" => cue.flinch = *w,
            "shot" => cue.shot = *w,
            "ads" => cue.ads = *w,
            "speed" => {
                cue.speed = *w;
                cue.respiration = None;
            }
            _ => panic!("FC_CUE: no cue {name:?}"),
        }
    }
    cue
}

/// One of a scanned face's eyeballs (`scripts/give-veteran-eyeballs.py`,
/// `scripts/give-face1-eyeballs.py`), turned to look like a real eye: at a
/// camera that meets his gaze, else ahead with small saccades. The lids
/// follow it through the face's `eyeLook*` shapes.
#[derive(Component)]
pub(super) struct Eye {
    soldier: Option<Entity>,
    /// Yaw right and pitch up, radians, in the head's frame.
    gaze: Vec2,
}

/// A new eye node. Its mesh primitive, a child named after the mesh and
/// its material, or after the mesh alone when the material has no name,
/// can carry the eye's name too: turned as well, it turned the eyeball
/// about twice as far as its gaze (up to 8.6 degrees off in lane 8's
/// trace) and wrote its gaze to the wrong eye's lids.
type NewEye = (Added<Name>, Without<Eye>, Without<Mesh3d>);

/// Turn each eyeball towards what it looks at, and its lids with it.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
pub(super) fn eyes(
    profiles: Res<Profiles>,
    mut commands: Commands,
    time: Res<Time>,
    new: Query<(Entity, &Name), NewEye>,
    parents: Query<&ChildOf>,
    mut remotes: Query<&mut kit::Remote>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    globals: Query<&GlobalTransform>,
    mut balls: Query<(&mut Eye, &mut Transform, &ChildOf)>,
    mut faces: Query<(&ChildOf, &mut Face)>,
    mut attention: Local<std::collections::HashMap<Entity, (f32, Attention, Option<f32>)>>,
) {
    for (entity, name) in &new {
        if profiles
            .all
            .iter()
            .any(|p| p.head.eyes.iter().any(|eye| eye == name.as_str()))
        {
            let soldier = parents
                .iter_ancestors(entity)
                .find(|e| remotes.contains(*e));
            commands.entity(entity).insert(Eye {
                soldier,
                gaze: Vec2::ZERO,
            });
        }
    }
    let now = time.elapsed_secs();
    let ease = 1. - (-30. * time.delta_secs()).exp();
    let viewer = camera.translation();
    // Forget the soldiers gone or no longer drawn.
    attention.retain(|_, (stamp, _, _)| now - *stamp < 5.);
    for (mut eye, mut transform, parent) in &mut balls {
        let Some((soldier, mut remote)) = eye
            .soldier
            .and_then(|e| remotes.get_mut(e).ok().map(|r| (e, r)))
        else {
            continue;
        };
        let Ok(head) = globals.get(parent.parent()) else {
            continue;
        };
        let driver = &profiles.all[remote.profile].face_driver;
        let mut glanced = None;
        let aim = if let Some(held) = held_gaze().or_else(trace::sequence::gaze) {
            vec2(held.x, held.y + driver.rest_pitch_rad)
        } else if remote.alive() {
            // Both eyes share one target, chosen once a frame.
            let held = attention.get(&soldier).copied();
            let attending = match held {
                Some((stamp, held, _)) if stamp == now => held,
                _ => {
                    let mid = transform.translation.with_x(0.);
                    let last = held.map(|(_, a, _)| a);
                    // Scale the target clock only. Keep cache age, blinks
                    // and microsaccades on wall time.
                    let next = attend(
                        last,
                        head,
                        mid,
                        viewer,
                        driver.fixation_time(now),
                        remote.id(),
                    );
                    let mid = head.transform_point(mid);
                    let glanced = held.and_then(|(_, _, g)| g);
                    let glanced = match last {
                        Some(last) if glances(&last, &next, mid, remote.id()) => Some(now),
                        _ => glanced,
                    };
                    let switched =
                        last.is_none_or(|a| a.target != next.target && !(a.viewer && next.viewer));
                    remote.fixate(next.target, switched);
                    attention.insert(soldier, (now, next, glanced));
                    next
                }
            };
            glanced = attention.get(&soldier).and_then(|(_, _, g)| *g);
            gaze_with(
                head,
                transform.translation,
                &attending,
                now,
                remote.id(),
                driver,
            )
        } else {
            vec2(0., -0.15)
        };
        eye.gaze = eye.gaze.lerp(aim, ease);
        transform.rotation = look(eye.gaze);
        trace::eye(remote.id(), aim, &transform, parent.parent());
        // The face's eyes share its parent: the head's scene. Its lids
        // follow the gaze (see `lids`).
        for (face_parent, mut face) in &mut faces {
            if face_parent.parent() == parent.parent() {
                face.gaze[usize::from(transform.translation.x > 0.)] = eye.gaze;
                face.glanced = glanced;
            }
        }
    }
}

/// How far the lids follow a gaze, as the face's `eyeLook*` weights for
/// the eye on the subject's right (+X) or left: fully at `driver.lid_pitch_rad` up or
/// down from the resting pitch and at 0.6 rad across.
fn lids_with(gaze: Vec2, right: bool, driver: &FaceDriver) -> [(&'static str, f32); 4] {
    let up = (gaze.y - driver.rest_pitch_rad) / driver.lid_pitch_rad;
    let across = gaze.x / 0.6;
    // Yaw right turns the subject's right eye out, his left eye in.
    let (out, inward) = if right {
        (across, -across)
    } else {
        (-across, across)
    };
    let side = |l: &'static str, r: &'static str| if right { r } else { l };
    [
        (side("eyeLookUpLeft", "eyeLookUpRight"), up.clamp(0., 1.)),
        (
            side("eyeLookDownLeft", "eyeLookDownRight"),
            (-up).clamp(0., 1.),
        ),
        (side("eyeLookOutLeft", "eyeLookOutRight"), out.clamp(0., 1.)),
        (
            side("eyeLookInLeft", "eyeLookInRight"),
            inward.clamp(0., 1.),
        ),
    ]
}

/// What a soldier looks at: a point in the world, held until `until`.
/// Held in the world, not the head, his eyes stay on it as his head
/// turns, and a spectator who walks into view does not pull them off it
/// before then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Attention {
    target: Vec3,
    until: f32,
    /// Whether he looks at the viewer, whom he follows while in view.
    viewer: bool,
}

/// The viewer, this far in front of a head at most and within this cone
/// of its front, catches his eye.
const CONTACT_M: f32 = 12.;
const CONTACT_CONE: f32 = 40.;
/// How far round his eyes turn to a target before he looks for another.
const REACH_RAD: f32 = 0.4;

/// Where a soldier whose eyes' midpoint is `mid` in a head placed by
/// `head` looks next: what he looked at, until its time is up or it leaves
/// his eyes' reach, then the viewer if close and in front of him, else a
/// point 6 to 25 m out round the way his head faces.
fn attend(
    held: Option<Attention>,
    head: &GlobalTransform,
    mid: Vec3,
    viewer: Vec3,
    seconds: f32,
    id: u64,
) -> Attention {
    let (_, rotation, _) = head.to_scale_rotation_translation();
    let from = head.transform_point(mid);
    let local = |p: Vec3| rotation.inverse() * (p - from);
    let contact = {
        let to = local(viewer);
        to.length() < CONTACT_M && to.normalize_or(Vec3::Z).z < -CONTACT_CONE.to_radians().cos()
    };
    let reach = |p: Vec3| {
        let to = local(p).normalize_or(Vec3::Z);
        to.z < -REACH_RAD.cos()
    };
    if let Some(mut held) = held.filter(|h| seconds < h.until) {
        if held.viewer && contact {
            held.target = viewer;
            return held;
        }
        // The viewer he looked at stepped out of view, or the point he
        // scanned left his eyes' reach: he holds the last place a
        // moment, as far as his eyes reach.
        if reach(held.target) {
            return held;
        }
    }
    let mut n = id
        .wrapping_mul(0xA24B_AED4_963E_E407)
        .wrapping_add((seconds * 1000.) as u64)
        .wrapping_mul(0x9FB2_1C65_1E98_DF25);
    let mut draw = || {
        n = n
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (n >> 40) as f32 / (1u64 << 24) as f32
    };
    if contact {
        return Attention {
            target: viewer,
            until: seconds + 1.5 + 2. * draw(),
            viewer: true,
        };
    }
    let (yaw, pitch) = (0.24 * draw() - 0.12, 0.08 * draw() - 0.04);
    let distance = 6. + 19. * draw();
    let ahead = Quat::from_rotation_y(-yaw) * Quat::from_rotation_x(pitch) * Vec3::NEG_Z;
    Attention {
        target: from + rotation * ahead * distance,
        until: seconds + 0.6 + 1.6 * draw(),
        viewer: false,
    }
}

/// A turn of the eyes this large, radians, from one target to the next
/// comes with a blink about half the time, as a large saccade does.
const GLANCE_BLINK_RAD: f32 = 0.15;

/// Whether a soldier whose eyes' midpoint is at `mid` blinks as his
/// attention moves from `last` to `next`.
fn glances(last: &Attention, next: &Attention, mid: Vec3, id: u64) -> bool {
    if last == next || last.viewer && next.viewer {
        return false;
    }
    let turn = (last.target - mid).angle_between(next.target - mid);
    let coin = (u64::from(next.until.to_bits()) ^ id).wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 63;
    turn > GLANCE_BLINK_RAD && coin == 0
}

/// Where an eye at `at` in a head placed by `head` looks, as yaw right and
/// pitch up: at `attention`'s point, which both eyes solve for from the
/// same midpoint so they converge on it, with small shared microsaccades.
fn gaze_with(
    head: &GlobalTransform,
    at: Vec3,
    attention: &Attention,
    seconds: f32,
    id: u64,
    driver: &FaceDriver,
) -> Vec2 {
    let (_, rotation, _) = head.to_scale_rotation_translation();
    // Solve in the mid-eye frame, so one eye does not cut off before the
    // other.
    let to = rotation.inverse() * (attention.target - head.transform_point(at.with_x(0.)));
    let local = to.normalize_or(Vec3::NEG_Z);
    let (glance, size) = saccade(seconds, id);
    let micro = glance * size * MICROSACCADE;
    // Focus through a very close target to limit convergence. Clamp the
    // shared target before solving either eye's horizontal angle.
    let depth = (-to.z).max(0.9);
    let yaw = local.x.atan2(-local.z) + micro.x;
    let yaw = if attention.viewer {
        yaw.clamp(-0.26, 0.26)
    } else {
        yaw
    };
    let g = vec2(
        (depth * yaw.tan() - at.x).atan2(depth),
        local.y.clamp(-1., 1.).asin() + micro.y,
    );
    // The lids follow the eye up and down (see `lids`), so it may turn a
    // little further than the opening alone would allow.
    vec2(
        g.x.clamp(-REACH_RAD, REACH_RAD),
        (g.y + driver.rest_pitch_rad).clamp(-0.4, 0.3),
    )
}

/// Of a glance's size, the share a microsaccade within a fixation turns:
/// 0.06 rad by 0.2, under 0.7 degrees.
const MICROSACCADE: f32 = 0.2;

/// A small, held change of gaze: a new one every 0.4 to 1.8 seconds.
fn saccade(seconds: f32, id: u64) -> (Vec2, f32) {
    let mut start = 0.;
    let mut n = id.wrapping_mul(0xD1B5_4A32_D192_ED03);
    loop {
        n = n
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let hold = 0.4 + 1.4 * ((n >> 40) as f32 / (1u64 << 24) as f32);
        if start + hold > seconds {
            break;
        }
        start += hold;
    }
    let x = ((n >> 16) & 0xFFFF) as f32 / 65535. * 2. - 1.;
    let y = ((n >> 32) & 0xFF) as f32 / 255. * 2. - 1.;
    (vec2(x, 0.5 * y), 0.06)
}

/// The rotation that turns an eye's front (-Z) to a yaw right and pitch up.
fn look(gaze: Vec2) -> Quat {
    Quat::from_rotation_y(-gaze.x) * Quat::from_rotation_x(gaze.y)
}

/// How shut the eyes are: a blink of about a sixth of a second every 2.5
/// to 5.5 seconds, its timing drawn per soldier and per blink. The first
/// blink's phase is drawn too, so the soldiers do not all blink as the
/// game starts.
fn blink_with(seconds: f32, id: u64, driver: &FaceDriver) -> f32 {
    let mut n = id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut start = -driver.blink_gap_s.sample(1.) * ((n >> 40) as f32 / (1u64 << 24) as f32);
    loop {
        n = n
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let gap = driver
            .blink_gap_s
            .sample((n >> 40) as f32 / (1u64 << 24) as f32);
        if start + gap > seconds {
            break;
        }
        start += gap;
    }
    blink_shape(seconds - start)
}

/// How shut a blink `t` seconds in leaves the eyes: shut in 50 ms, held
/// 30 ms, open in 90 ms.
fn blink_shape(t: f32) -> f32 {
    if t < 0. {
        0.
    } else if t < 0.05 {
        t / 0.05
    } else if t < 0.08 {
        1.
    } else {
        (1. - (t - 0.08) / 0.09).max(0.)
    }
}

/// Whether a body this far from the nearest camera re-solves its skeleton on
/// this frame: every frame within 25 m, every second to 50 m and every fourth
/// beyond, each body on its own frame so the work spreads out.
fn lod_due(distance: f32, frame: u32, body: u32) -> bool {
    let every = if distance < 25. {
        1
    } else if distance < 50. {
        2
    } else {
        4
    };
    frame.wrapping_add(body).is_multiple_of(every)
}

#[cfg(test)]
fn drive(cue: &Cue<'_>) -> FaceRig {
    drive_with(cue, &fc_sim::character_profile::standard().face_driver)
}

#[cfg(test)]
fn blink(seconds: f32, id: u64) -> f32 {
    blink_with(
        seconds,
        id,
        &fc_sim::character_profile::standard().face_driver,
    )
}

#[cfg(test)]
fn gaze(head: &GlobalTransform, at: Vec3, viewer: Vec3, seconds: f32, id: u64) -> Vec2 {
    let attention = attend(None, head, at.with_x(0.), viewer, seconds, id);
    gaze_with(
        head,
        at,
        &attention,
        seconds,
        id,
        &fc_sim::character_profile::standard().face_driver,
    )
}

#[cfg(test)]
fn lids(gaze: Vec2, right: bool) -> [(&'static str, f32); 4] {
    lids_with(
        gaze,
        right,
        &fc_sim::character_profile::standard().face_driver,
    )
}

#[cfg(test)]
const REST_PITCH: f32 = 0.;
#[cfg(test)]
const LID_PITCH: f32 = 0.23;

#[cfg(test)]
mod eye_tests {
    use super::*;

    #[test]
    fn eyes_meet_a_close_viewer_in_front_and_otherwise_look_ahead() {
        // A head facing -Z with the eyes 3 cm either side of the nose.
        let head = GlobalTransform::from_translation(vec3(0., 1.6, 0.));
        let (left, right) = (vec3(-0.03, 0., 0.), vec3(0.03, 0., 0.));
        // A viewer 60 cm away, a little to his right: both eyes turn right,
        // the nearer one less, so they converge on him.
        let viewer = vec3(0.1, 1.6, -0.6);
        let (l, r) = (
            gaze(&head, left, viewer, 0., 7),
            gaze(&head, right, viewer, 0., 7),
        );
        assert!(l.x > 0.1 && r.x > 0.05 && l.x > r.x, "{l} {r}");
        // At his eye height: level, not under his chin.
        for gaze in [l, r] {
            assert!(gaze.y.abs() < 0.02, "{gaze}");
        }
        // Behind him, or far off: about ahead, at a point he scans.
        for viewer in [vec3(0., 1.6, 3.), vec3(2., 1.6, -30.)] {
            let g = gaze(&head, left, viewer, 0., 7);
            assert!(g.x.abs() < 0.14, "{g}");
        }
        // The iris never turns out of the lid opening: the lids follow it
        // up to 2.7 mm at `LID_PITCH`.
        let up = gaze(&head, left, vec3(0., 3., -0.5), 0., 7);
        assert!(up.y <= 0.3, "{up}");
    }

    #[test]
    fn the_helmeted_faces_eyes_converge_on_a_viewer_0_9_m_away() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let at = |name: &str| {
            let node = kit.nodes().find(|n| n.name() == Some(name)).unwrap();
            Vec3::from(node.transform().decomposed().0)
        };
        let eyes = [at("face1 eye L"), at("face1 eye R")];
        let head = GlobalTransform::IDENTITY;
        let mid = (eyes[0] + eyes[1]) / 2.;
        for across in [-0.15_f32, 0., 0.2] {
            let viewer = mid + vec3(across, 0.05, -0.9);
            // Each eye's line of sight: its turn away from rest.
            let sight = eyes.map(|e| {
                let g = gaze(&head, e, viewer, 1., 7);
                look(vec2(g.x, g.y - REST_PITCH)) * Vec3::NEG_Z
            });
            // Where the first eye's line reaches 0.9 m ahead: the second
            // eye's line passes within a degree of it.
            let target = eyes[0] + sight[0] * (0.9 / -sight[0].z);
            let miss = sight[1].angle_between(target - eyes[1]).to_degrees();
            assert!(miss < 1., "{across}: {miss}°");
            assert!(
                target.distance(viewer) < 0.08,
                "{across}: {target} {viewer}"
            );
        }
    }

    #[test]
    fn the_lids_follow_the_eye_up_and_down() {
        let rest = vec2(0., REST_PITCH);
        assert!(lids(rest, true).iter().all(|(_, w)| *w == 0.));
        let up = lids(rest + vec2(0., 0.2), false);
        assert!(up[0] == ("eyeLookUpLeft", 0.2 / LID_PITCH) && up[1].1 == 0.);
        let down = lids(rest - vec2(0., 0.6), true);
        assert!(down[1] == ("eyeLookDownRight", 1.) && down[0].1 == 0.);
        // Looking right turns the right eye out and the left eye in.
        assert!(lids(rest + vec2(0.3, 0.), true)[2] == ("eyeLookOutRight", 0.5));
        assert!(lids(rest + vec2(0.3, 0.), false)[3] == ("eyeLookInLeft", 0.5));
    }

    #[test]
    fn both_eyes_share_focus_across_the_edge_of_a_close_view() {
        let head = GlobalTransform::IDENTITY;
        for angle in [0_f32, 38., 42.] {
            let viewer = Quat::from_rotation_y(angle.to_radians()) * Vec3::NEG_Z * 0.65;
            let [l, r] = [-0.032, 0.032].map(|x| gaze(&head, Vec3::X * x, viewer, 1., 7).x);
            assert!((l - r).abs() < 0.08, "{angle}: {l} {r}");
            if angle == 0. {
                // Both turn in towards the nose, 64 mm apart 0.9 m ahead,
                // give or take a shared glance.
                assert!(l > 0. && r < 0., "{l} {r}");
            }
            if angle < 40. {
                let miss = (l.tan() - r.tan()) * 0.9 - 0.064;
                assert!(miss.abs() < 0.0001, "{miss}");
            }
        }
    }

    #[test]
    fn both_resting_eyes_show_the_iris_under_the_upper_lid_down_to_the_lower_lid() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let node = |name: &str| kit.nodes().find(|n| n.name() == Some(name)).unwrap();
        let head = super::arkit_tests::Head::load("Veteran head");
        // The iris: 27 degrees round the 12 mm ball's front, level at rest.
        let iris = 0.012 * 27f32.to_radians().sin();
        let mut open = vec![];
        for eye in ["Veteran eye L", "Veteran eye R"] {
            let centre = Vec3::from(node(eye).transform().decomposed().0);
            // Lid skin, outside the ball, within a millimetre of the
            // iris's column: the lowest above and highest below.
            let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
            for at in &head.at {
                let rel = *at - centre;
                if rel.x.abs() < 0.001 && rel.z < 0. && (0.0121..0.016).contains(&rel.length()) {
                    if rel.y > -0.001 {
                        top = top.min(rel.y);
                    }
                    if rel.y < 0.001 {
                        bottom = bottom.max(rel.y);
                    }
                }
            }
            // The upper lid over 1 to 2 mm of the iris; the lower lid at
            // its bottom, within 0.8 mm.
            assert!((0.001..0.0025).contains(&(iris - top)), "{eye}: top {top}");
            assert!((bottom + iris).abs() < 0.0008, "{eye}: bottom {bottom}");
            open.push(top - bottom);
        }
        assert!((open[0] - open[1]).abs() < 0.0006, "{open:?}");
    }

    #[test]
    fn no_expression_but_the_blink_draws_the_sunk_eye_opening_out_of_the_ball() {
        // Squinting or looking about, the skin sunk inside an eyeball stays
        // inside it, or it stands across the iris as a flap
        // (scripts/bury-veteran-eye-sheet.py).
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let node = |name: &str| kit.nodes().find(|n| n.name() == Some(name)).unwrap();
        let head = super::arkit_tests::Head::load("Veteran head");
        let mut sunk = 0;
        for eye in ["Veteran eye L", "Veteran eye R"] {
            let centre = Vec3::from(node(eye).transform().decomposed().0);
            for (name, delta) in &head.targets {
                if name.starts_with("eyeBlink") || !ARKIT.contains(&name.as_str()) {
                    continue;
                }
                for (at, d) in head.at.iter().zip(delta) {
                    let depth = at.distance(centre);
                    if depth < 0.0119 {
                        sunk += 1;
                        let moved = (*at + *d).distance(centre);
                        assert!(moved < depth + 2e-5, "{eye} {name}: {depth} -> {moved}");
                    }
                }
            }
        }
        assert!(sunk > 1000, "{sunk}");
    }

    /// Each eye's line of sight in the world, for a gaze in a head placed
    /// by `head`.
    fn sight(head: &GlobalTransform, gaze: Vec2) -> Vec3 {
        let (_, rotation, _) = head.to_scale_rotation_translation();
        rotation * look(vec2(gaze.x, gaze.y - REST_PITCH)) * Vec3::NEG_Z
    }

    #[test]
    fn a_fixation_holds_its_point_in_the_world_as_the_head_turns() {
        let eyes = [vec3(-0.032, 0., 0.), vec3(0.032, 0., 0.)];
        let viewer = vec3(0., 1.6, 40.);
        let driver = fc_sim::character_profile::standard().face_driver;
        for id in [3, 7, 11] {
            let head = GlobalTransform::from_translation(vec3(0., 1.6, 0.));
            let held = attend(None, &head, Vec3::ZERO, viewer, 0., id);
            assert!(!held.viewer);
            // His head turns 0.1 rad right and dips 0.05: his eyes turn
            // back, still on the point, both within a degree.
            let turned = GlobalTransform::from(
                Transform::from_xyz(0., 1.6, 0.)
                    .with_rotation(Quat::from_rotation_y(-0.1) * Quat::from_rotation_x(-0.05)),
            );
            let now = attend(Some(held), &turned, Vec3::ZERO, viewer, 0.3, id);
            assert_eq!(now, held);
            for eye in eyes {
                let g = gaze_with(&turned, eye, &now, 0.3, id, &driver);
                let from = turned.transform_point(eye);
                let miss = sight(&turned, g)
                    .angle_between(now.target - from)
                    .to_degrees();
                assert!(miss < 1., "{id}: {miss}°");
            }
        }
    }

    #[test]
    fn a_spectator_walking_into_view_waits_for_the_fixation_to_end() {
        let head = GlobalTransform::from_translation(vec3(0., 1.6, 0.));
        let away = vec3(0., 1.6, 5.);
        let held = attend(None, &head, Vec3::ZERO, away, 0., 7);
        assert!(!held.viewer && held.until > 0.5, "{held:?}");
        // A spectator 2 m in front of him, walking across.
        let mut caught = None;
        for i in 1..80 {
            let t = i as f32 * 0.05;
            let viewer = vec3(-0.5 + 0.02 * i as f32, 1.6, -2.);
            let now = attend(Some(held), &head, Vec3::ZERO, viewer, t, 7);
            if t < held.until {
                assert_eq!(now, held, "{t}");
            } else {
                // Then he looks at the spectator and follows him.
                caught = Some(now);
                assert!(now.viewer && now.target == viewer, "{t}: {now:?}");
                let later = vec3(viewer.x + 0.1, 1.6, -2.);
                let next = attend(Some(now), &head, Vec3::ZERO, later, t + 0.05, 7);
                assert_eq!(next.target, later);
                break;
            }
        }
        assert!(caught.is_some());
    }

    #[test]
    fn both_eyes_converge_on_a_near_point_he_attends() {
        let driver = fc_sim::character_profile::standard().face_driver;
        let head = GlobalTransform::from_translation(vec3(0., 1.6, 0.));
        let eyes = [vec3(-0.032, 0., 0.), vec3(0.032, 0., 0.)];
        for target in [
            vec3(0.3, 1.5, -1.2),
            vec3(-0.6, 1.7, -2.),
            vec3(0., 1.6, -4.),
        ] {
            let attention = Attention {
                target,
                until: 1.,
                viewer: false,
            };
            for eye in eyes {
                let g = gaze_with(&head, eye, &attention, 0.5, 7, &driver);
                let miss = sight(&head, g)
                    .angle_between(target - head.transform_point(eye))
                    .to_degrees();
                assert!(miss < 1., "{target}: {miss}°");
            }
        }
    }

    #[test]
    fn a_point_out_of_his_eyes_reach_gives_way_to_another() {
        let head = GlobalTransform::from_translation(vec3(0., 1.6, 0.));
        let away = vec3(0., 1.6, 5.);
        let held = attend(None, &head, Vec3::ZERO, away, 0., 7);
        // He turns his head half a right angle: his eyes cannot follow.
        let turned = GlobalTransform::from(
            Transform::from_xyz(0., 1.6, 0.).with_rotation(Quat::from_rotation_y(0.8)),
        );
        let now = attend(Some(held), &turned, Vec3::ZERO, away, 0.1, 7);
        assert_ne!(now.target, held.target);
        let (_, rotation, _) = turned.to_scale_rotation_translation();
        let to = (rotation.inverse() * (now.target - turned.translation())).normalize();
        assert!(to.z < -REACH_RAD.cos(), "{to}");
    }

    #[test]
    fn about_half_his_large_gaze_shifts_come_with_a_blink() {
        let mid = vec3(0., 1.6, 0.);
        let at = |yaw: f32, until: f32| Attention {
            target: mid + Quat::from_rotation_y(yaw) * Vec3::NEG_Z * 10.,
            until,
            viewer: false,
        };
        let (mut large, mut small) = (0, 0);
        for i in 0..200 {
            let until = 1. + i as f32 * 0.37;
            large += usize::from(glances(&at(0., 0.5), &at(0.25, until), mid, 7));
            small += usize::from(glances(&at(0., 0.5), &at(0.08, until), mid, 7));
        }
        assert!((60..=140).contains(&large), "{large}");
        assert_eq!(small, 0);
        // The blink shuts both eyes 60 ms after the shift starts, and is
        // over 0.2 s after.
        let standard = fc_sim::character_profile::standard().face_driver;
        let cue = |seconds: f32| Cue {
            respiration: None,
            seconds,
            id: 7,
            alive: true,
            flinch: 0.,
            shot: 0.,
            ads: 0.,
            speed: 0.,
            gaze: [vec2(0., REST_PITCH); 2],
            glanced: Some(10.),
            speech: None,
        };
        let shut = mix_with(&cue(10.06), &standard);
        assert_eq!(shut.get("eyeBlinkLeft"), 1.);
        assert_eq!(shut.get("eyeBlinkRight"), 1.);
        let open = mix_with(&cue(10.2), &standard);
        let unglanced = mix_with(
            &Cue {
                glanced: None,
                ..cue(10.2)
            },
            &standard,
        );
        assert_eq!(open, unglanced);
    }

    #[test]
    fn eyes_glance_about_every_second_or_so() {
        let glances = (0..600)
            .map(|i| saccade(i as f32 / 10., 3).0)
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|w| w[0] != w[1])
            .count();
        // Over a minute.
        assert!((30..=150).contains(&glances), "{glances}");
    }
}

#[cfg(test)]
mod rig_tests {
    use super::arkit_tests::Head;
    use super::*;

    #[test]
    fn refocus_ignores_convergence_and_relaxes_at_a_held_target() {
        for hz in [30, 60, 120] {
            let dt = 1. / hz as f32;
            let mut held = None;
            let mut weights = [0.; 2];
            for sign in [-1., 1.] {
                attention_lift(&mut held, &mut weights, [Vec2::X, -Vec2::X], 1., dt);
                assert!(weights.iter().all(|w| *w < 0.001));
                let gaze = [Vec2::X * sign * 0.02; 2];
                for _ in 0..hz / 5 {
                    attention_lift(&mut held, &mut weights, gaze, 1., dt);
                }
                let leading = usize::from(sign > 0.);
                assert!(weights[leading] > 0.7 && weights[1 - leading] < 0.4);
                for _ in 0..2 * hz {
                    attention_lift(&mut held, &mut weights, gaze, 1., dt);
                }
                assert!(weights.iter().all(|w| *w < 0.001));
                held = None;
            }
        }
    }

    #[test]
    fn a_face_freezes_beyond_15_m_and_only_moves_its_lids_beyond_30_m() {
        use FaceLod::*;
        for was in [Full, Frozen, BlinkOnly] {
            assert_eq!(face_lod(0., was), Full);
            assert_eq!(face_lod(17., was), Frozen);
            assert_eq!(face_lod(30.1, was), BlinkOnly);
        }
        // Coming nearer, it takes a metre past each border to change.
        assert_eq!(face_lod(14.5, Full), Full);
        assert_eq!(face_lod(14.5, Frozen), Frozen);
        assert_eq!(face_lod(13.9, Frozen), Full);
        assert_eq!(face_lod(29.5, BlinkOnly), BlinkOnly);
        assert_eq!(face_lod(28.9, BlinkOnly), Frozen);
        // A smiling face that turns to speak, blinks and looks up.
        let mut held = FaceRig::default();
        held.both(SMILE, 0.6);
        let mut now = FaceRig::default();
        now.add(JAW_OPEN, 0.4);
        now.both(BLINK, 0.9);
        now.add(arkit("eyeLookUpLeft"), 0.5);
        assert_eq!(now.level(&held, Full), now);
        // Frozen: the held smile, no speech, the lids.
        let frozen = now.level(&held, Frozen);
        assert_eq!(frozen.get("mouthSmileLeft"), 0.6);
        assert_eq!(frozen.get("jawOpen"), 0.);
        assert_eq!(sides(&frozen, "eyeBlink"), (0.9, 0.9));
        assert_eq!(frozen.get("eyeLookUpLeft"), 0.5);
        // Far off: only the lids.
        let far = now.level(&held, BlinkOnly);
        assert_eq!(sides(&far, "eyeBlink"), (0.9, 0.9));
        assert_eq!(far.get("eyeLookUpLeft"), 0.5);
        let others = far.0.iter().enumerate().filter(|(k, _)| !LIDS.contains(k));
        assert!(others.clone().all(|(_, w)| *w == 0.), "{far:?}");
    }

    #[test]
    fn a_scope_brings_a_face_as_near_as_it_magnifies_it() {
        assert_eq!(on_screen(20., UNZOOMED_FOV), 20.);
        // Four times through the binoculars: 40 m looks like 10 m.
        let glasses = super::binoculars::fov(UNZOOMED_FOV, 4., 1.);
        assert!((on_screen(40., glasses) - 10.).abs() < 1e-3);
        assert_eq!(
            face_lod(on_screen(40., glasses), FaceLod::BlinkOnly),
            FaceLod::Full
        );
    }

    fn standard() -> FaceDriver {
        fc_sim::character_profile::standard().face_driver
    }

    fn fresh_face() -> Face {
        Face::new(None)
    }

    /// A face that has been `distance` metres off for a while, holding
    /// `rig` if frozen.
    fn settled(distance: f32, rig: FaceRig) -> Face {
        let lod = face_lod(distance, FaceLod::Full);
        Face {
            rig: rig.level(&rig, lod),
            held: rig,
            lod,
            ..Face::new(None)
        }
    }

    #[test]
    fn the_other_lid_shapes_give_way_to_a_part_blink_once_at_every_distance() {
        let give = |b: f32| {
            let t = ((b - 0.5) / 0.5).clamp(0., 1.);
            1. - t * t * (3. - 2. * t)
        };
        let smile = arkit("mouthSmileLeft");
        for blink in [0.55, 0.65, 0.75, 0.9] {
            for pitch in [-0.3, 0.3] {
                for smiling in [0., 0.5] {
                    for flinch in [0., 0.3] {
                        let cue = Cue {
                            seconds: 1.,
                            id: 3,
                            alive: true,
                            flinch,
                            gaze: [vec2(0.2, pitch); 2],
                            glanced: None,
                            ..default()
                        };
                        let held = [(BLINK[0], blink), (BLINK[1], blink), (smile, smiling)];
                        let mut before = mix_with(&cue, &standard());
                        for (k, w) in held {
                            before.0[k] = w;
                        }
                        before.lift_cheeks();
                        for distance in [0., 20., 40.] {
                            let mut face = settled(distance, before);
                            let after = face.compose(&cue, &standard(), &held, distance);
                            for (eye, others) in LID_SHAPES.iter().enumerate() {
                                assert_eq!(after.0[BLINK[eye]], blink);
                                for &k in others {
                                    let want = if distance > FACE_BLINK_ONLY && !LIDS.contains(&k) {
                                        0.
                                    } else {
                                        before.0[k] * give(blink)
                                    };
                                    let got = after.0[k];
                                    assert!(
                                        (got - want).abs() < 1e-6,
                                        "{} at blink {blink}, {distance} m: {got} not {want}",
                                        ARKIT[k]
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        // The game's own blink, part way shut, with the eyes turned up.
        let t = (0..4000)
            .map(|i| i as f32 * 0.005)
            .find(|t| (0.6..0.8).contains(&blink(*t, 3)))
            .unwrap();
        let cue = Cue {
            seconds: t,
            id: 3,
            alive: true,
            gaze: [vec2(0., 0.3); 2],
            glanced: None,
            ..default()
        };
        let before = mix_with(&cue, &standard());
        let after = fresh_face().compose(&cue, &standard(), &[], 0.);
        assert_eq!(after, drive(&cue));
        let b = before.0[BLINK[0]];
        for &k in &LID_SHAPES[0] {
            assert!(
                (after.0[k] - before.0[k] * give(b)).abs() < 1e-6,
                "{}",
                ARKIT[k]
            );
        }
    }

    #[test]
    fn soldiers_do_not_all_blink_as_the_game_starts() {
        let shut = (0..400u64).filter(|id| blink(0., *id) > 0.).count();
        let later = (0..400u64).filter(|id| blink(100., *id) > 0.).count();
        // About a blink's length over the mean gap between blinks: 4%.
        assert!(shut < 40 && later < 40, "{shut} and {later} of 400");
    }

    /// The most any weight but the lids' may move in a frame at 60 frames a
    /// second as a face changes level or dies: an eased `FACE_BLEND`
    /// across the whole range, with a little room for the live drivers.
    const STEP: f32 = 1.5 / FACE_BLEND / 60. + 0.01;

    fn largest_step(a: &FaceRig, b: &FaceRig, lids: bool) -> (f32, &'static str) {
        (0..ARKIT.len())
            .filter(|k| lids || !LIDS.contains(k))
            .map(|k| ((a.0[k] - b.0[k]).abs(), ARKIT[k]))
            .fold((0., ""), |m, s| if s.0 > m.0 { s } else { m })
    }

    #[test]
    fn a_death_and_a_respawn_show_on_the_face_at_every_distance() {
        let smile = arkit("mouthSmileLeft");
        let living = |seconds| Cue {
            seconds,
            id: 5,
            alive: true,
            ..default()
        };
        for distance in [0., 20., 40.] {
            let mut face = fresh_face();
            face.compose(&living(1.), &standard(), &[(smile, 0.7)], 0.);
            let mut last = face.rig;
            for frame in 0..=60 {
                let t = 2. + frame as f32 / 60.;
                let dead = Cue {
                    alive: false,
                    ..living(t)
                };
                let body = face.compose(&dead, &standard(), &[], distance);
                let (step, name) = largest_step(&face.rig, &last, true);
                assert!(step <= STEP, "{name} jumps {step} at {t} s, {distance} m");
                if t >= 2. + FACE_BLEND {
                    assert_eq!(body, drive(&dead), "dead at {distance} m");
                }
                last = face.rig;
            }
            // Back alive, a new body: the slack jaw and the shut lids go at
            // once, to the face's level at its distance.
            let back = face.compose(&living(3.), &standard(), &[], distance);
            let mut want = mix_with(&living(3.), &standard());
            want.lift_cheeks();
            let mut want = want.level(&want, face_lod(distance, FaceLod::Full));
            want.shut_lids();
            assert_eq!(back, want, "respawned at {distance} m");
            let again = face.compose(&living(3.5), &standard(), &[], distance);
            assert!(
                again.0[JAW_OPEN] < 0.12 && again.0[BLINK[0]] < 0.75,
                "{distance} m"
            );
        }
    }

    #[test]
    fn a_face_coming_near_going_off_and_seen_through_a_scope_never_jumps() {
        let smile = arkit("mouthSmileLeft");
        let glasses = super::binoculars::fov(UNZOOMED_FOV, 4., 1.);
        // Metres off and the lens, by second: he walks from 5 m out to 40
        // m and back, stands at 15 m rocking a little, and is watched at 25
        // m through binoculars raised and lowered at once.
        let course = |t: f32| match t {
            t if t < 10. => (5. + 3.5 * t, UNZOOMED_FOV),
            t if t < 20. => (40. - 3.5 * (t - 10.), UNZOOMED_FOV),
            t if t < 25. => (15. + 0.6 * (3. * t).sin(), UNZOOMED_FOV),
            t if t < 27. => (25., UNZOOMED_FOV),
            t if t < 29. => (25., glasses),
            _ => (25., UNZOOMED_FOV),
        };
        let mut face = fresh_face();
        let mut last: Option<FaceRig> = None;
        let mut changes = 0;
        let mut lod = face.lod;
        for frame in 0..31 * 60 {
            let t = frame as f32 / 60.;
            // His expression and gaze drift slowly the whole time.
            let cue = Cue {
                seconds: t,
                id: 11,
                alive: true,
                gaze: [vec2(0.3 * (0.7 * t).sin(), REST_PITCH + 0.2 * (0.5 * t).cos()); 2],
                ..default()
            };
            let held = [
                (smile, 0.4 + 0.3 * (0.9 * t).sin()),
                (JAW_OPEN, 0.2 + 0.2 * (1.3 * t).cos()),
            ];
            let (metres, fov) = course(t);
            let out = face.compose(&cue, &standard(), &held, on_screen(metres, fov));
            // Before the other lid shapes give way to a blink, which they
            // do at a blink's pace at every level.
            if let Some(last) = last {
                let (step, name) = largest_step(&face.rig, &last, false);
                assert!(step <= STEP, "{name} jumps {step} at {t} s");
            }
            // The lids follow the eyes and blink at every distance.
            let mut live = mix_with(&cue, &standard());
            for (k, w) in held {
                live.0[k] = w;
            }
            live.lift_cheeks();
            let mut live = live.level(&out, FaceLod::BlinkOnly);
            live.shut_lids();
            for k in LIDS {
                assert!((out.0[k] - live.0[k]).abs() < 1e-6, "{} at {t} s", ARKIT[k]);
            }
            if (20.5..25.).contains(&t) && face.lod != lod {
                changes += 1;
            }
            lod = face.lod;
            last = Some(face.rig);
        }
        assert!(changes <= 1, "{changes} changes of level rocking at 15 m");
    }

    fn cue(seconds: f32) -> Cue<'static> {
        Cue {
            seconds,
            id: 7,
            alive: true,
            gaze: [vec2(0., REST_PITCH); 2],
            glanced: None,
            ..default()
        }
    }

    fn sides(rig: &FaceRig, stem: &str) -> (f32, f32) {
        (
            rig.get(&format!("{stem}Left")),
            rig.get(&format!("{stem}Right")),
        )
    }

    #[test]
    fn a_blink_shuts_both_lids_and_the_lids_otherwise_drift_a_little() {
        let peak = (0..2000)
            .map(|i| i as f32 * 0.01)
            .find(|t| blink(*t, 7) == 1.)
            .unwrap();
        assert_eq!(sides(&drive(&cue(peak)), "eyeBlink"), (1., 1.));
        let open: Vec<f32> = (0..100)
            .map(|i| i as f32 * 0.05)
            .filter(|t| blink(*t, 7) == 0.)
            .map(|t| drive(&cue(t)).get("eyeBlinkLeft"))
            .collect();
        let (low, high) = open
            .iter()
            .fold((1f32, 0f32), |(l, h), w| (l.min(*w), h.max(*w)));
        assert!(high <= 0.1 && high - low > 0.03, "{low}..{high}");
    }

    #[test]
    fn the_lids_let_go_of_the_gaze_as_they_shut() {
        let up = Cue {
            gaze: [vec2(0., REST_PITCH + 0.3); 2],
            glanced: None,
            ..cue(0.3)
        };
        assert!(drive(&up).get("eyeLookUpLeft") > 0.6);
        let hit = Cue { flinch: 1., ..up };
        assert_eq!(drive(&hit).get("eyeLookUpLeft"), 0.);
    }

    #[test]
    fn pain_screws_up_both_eyes_and_pulls_the_mouth_open_evenly() {
        let rig = drive(&Cue {
            flinch: 1.,
            ..cue(0.3)
        });
        for stem in [
            "cheekSquint",
            "browDown",
            "noseSneer",
            "mouthStretch",
            "eyeBlink",
        ] {
            let (l, r) = sides(&rig, stem);
            // Within the idle face's own unevenness.
            assert!(l > 0.3 && (l - r).abs() < 0.1, "{stem}: {l} {r}");
        }
        // Shut tight, the squint has given way to the blink; half way it
        // still narrows the eyes.
        assert_eq!(sides(&rig, "eyeSquint"), (0., 0.));
        let half = drive(&Cue {
            flinch: 0.5,
            ..cue(0.3)
        });
        assert!(half.get("eyeSquintLeft") > 0.3);
        assert!((0.15..0.25).contains(&rig.get("jawOpen")));
        assert_eq!(rig.get("mouthSmileLeft") + rig.get("mouthSmileRight"), 0.);
    }

    #[test]
    fn a_smile_lifts_its_cheek_and_lower_lid() {
        let mut rig = FaceRig::default();
        rig.0[SMILE[1]] = 1.;
        rig.0[CHEEK[0]] = 0.2;
        rig.lift_cheeks();
        assert!(rig.get("cheekSquintRight") > 0.7 && rig.get("eyeSquintRight") > 0.3);
        assert_eq!(rig.get("cheekSquintLeft"), 0.2);
        assert_eq!(rig.get("eyeSquintLeft"), 0.);
    }

    #[test]
    fn a_shut_lid_drops_every_other_lid_shape() {
        let mut rig = FaceRig::default();
        for k in LID_SHAPES.concat() {
            rig.0[k] = 0.6;
        }
        rig.0[BLINK[0]] = 1.;
        rig.0[BLINK[1]] = 0.3;
        rig.shut_lids();
        assert!(LID_SHAPES[0].iter().all(|&k| rig.0[k] == 0.));
        assert!(LID_SHAPES[1].iter().all(|&k| rig.0[k] == 0.6));
    }

    #[test]
    fn the_veterans_pain_parts_the_lips_without_a_smirk() {
        let rig = drive(&Cue {
            flinch: 1.,
            ..cue(0.3)
        });
        let head = Head::load("Veteran head");
        let moved: Vec<Vec3> = (0..head.at.len())
            .map(|i| {
                let mut p = head.at[i];
                for (k, name) in ARKIT.iter().enumerate() {
                    p += head.shape(name)[i] * rig.0[k];
                }
                p
            })
            .collect();
        // The lips' fronts on the centre line.
        let centre: Vec<usize> = (0..head.at.len())
            .filter(|&i| head.at[i].x.abs() < 0.002 && (0.58..0.6).contains(&head.at[i].y))
            .collect();
        let front = centre
            .iter()
            .map(|&i| head.at[i].z)
            .fold(f32::MAX, f32::min)
            + 0.0045;
        let lip = |upper: bool, at: &[Vec3]| {
            let ys = centre
                .iter()
                .filter(|&&i| head.at[i].z < front && (head.at[i].y > 0.5905) == upper)
                .map(|&i| at[i].y);
            if upper {
                ys.fold(f32::MAX, f32::min)
            } else {
                ys.fold(f32::MIN, f32::max)
            }
        };
        let parted =
            (lip(true, &moved) - lip(false, &moved)) - (lip(true, &head.at) - lip(false, &head.at));
        assert!((0.004..0.0065).contains(&parted), "lips part {parted}");
        let chin: Vec<usize> = (0..head.at.len())
            .filter(|&i| head.at[i].x.abs() < 0.005 && (0.55..0.56).contains(&head.at[i].y))
            .collect();
        let chin_front = chin.iter().map(|&i| head.at[i].z).fold(f32::MAX, f32::min) + 0.004;
        let drop: Vec<f32> = chin
            .iter()
            .filter(|&&i| head.at[i].z < chin_front)
            .map(|&i| head.at[i].y - moved[i].y)
            .collect();
        let drop = drop.iter().sum::<f32>() / drop.len() as f32;
        assert!((0.006..0.008).contains(&drop), "jaw drops {drop}");
        // Both corners go out and down, within a millimetre of each other.
        let corner = |side: f32| {
            (0..head.at.len())
                .filter(|&i| {
                    (head.at[i].y - 0.589).abs() < 0.004
                        && head.at[i].z < -0.11
                        && head.at[i].x.abs() < 0.024
                })
                .max_by(|&a, &b| (side * head.at[a].x).total_cmp(&(side * head.at[b].x)))
                .map(|i| moved[i] - head.at[i])
                .unwrap()
        };
        let (left, right) = (corner(-1.), corner(1.));
        assert!(left.y < 0. && right.y < 0., "{left} {right}");
        assert!((left.y - right.y).abs() < 0.001, "{left} {right}");
    }

    #[test]
    fn the_aiming_eye_narrows() {
        let rig = drive(&Cue {
            ads: 1.,
            ..cue(0.3)
        });
        let (left, right) = sides(&rig, "eyeSquint");
        assert!(right > 0.5 && left < right / 2., "{left} {right}");
        assert!(rig.get("cheekSquintRight") > 0.3);
    }

    #[test]
    fn the_mouth_breathes_a_little_and_more_when_running() {
        let jaw = |speed: f32| {
            (0..200)
                .map(|i| {
                    drive(&Cue {
                        speed,
                        ..cue(i as f32 * 0.05)
                    })
                    .get("jawOpen")
                })
                .fold((1f32, 0f32), |(l, h), w| (l.min(w), h.max(w)))
        };
        let (low, high) = jaw(0.);
        assert!(low < 0.002 && (0.01..0.03).contains(&high), "{low}..{high}");
        let (_, high) = jaw(3.5);
        assert!((0.07..0.09).contains(&high), "{high}");
        let run = drive(&Cue {
            speed: 3.5,
            ..cue(1.)
        });
        assert!(run.get("mouthStretchLeft") > 0.3 && run.get("browDownRight") > 0.3);
    }

    #[test]
    fn recovery_follows_the_chest_after_the_feet_stop() {
        let sample = |wave, effort| {
            drive(&Cue {
                respiration: Some((wave, effort)),
                ..cue(1.)
            })
        };
        let peak = sample(1., 0.75);
        let out = sample(-1., 0.75);
        let rest = sample(1., 0.);
        // At zero ground speed a recovering soldier still draws a breath.
        assert!((0.08..0.13).contains(&peak.0[JAW_OPEN]));
        assert!(out.0[JAW_OPEN] > rest.0[JAW_OPEN]);
        for k in [JAW_OPEN, LOWER_DOWN[0], LOWER_DOWN[1], SNEER[0], SNEER[1]] {
            let half = sample(1., 0.375).0[k];
            assert!(peak.0[k] > half && half > rest.0[k], "{}", ARKIT[k]);
            assert!(peak.0[k] > out.0[k], "{}", ARKIT[k]);
        }
        assert_eq!(sample(-1., 0.).0[JAW_OPEN], 0.);
    }

    #[test]
    fn bilabials_hold_through_inhalation_and_overlapping_vowels() {
        use face_speech::Viseme::PP;
        let line = face_speech::visemes("Move back, push");
        let at = |t| {
            drive(&Cue {
                respiration: Some((1., 0.75)),
                speech: Some((t, &line)),
                ..cue(1.)
            })
        };
        let mut closures = 0;
        for &(v, start, duration) in &line {
            if v != PP {
                continue;
            }
            closures += 1;
            for step in 0..=10 {
                let t = start + duration * (step as f32 / 10.);
                let rig = at(t);
                for k in [
                    JAW_OPEN,
                    arkit("mouthFunnel"),
                    STRETCH[0],
                    LOWER_DOWN[0],
                    UPPER_UP[0],
                ] {
                    assert_eq!(rig.0[k], 0., "{} at {t}", ARKIT[k]);
                }
                assert!(rig.get("noseSneerLeft") > 0.1);
                assert!(rig.get("mouthRollUpper") > 0.);
            }
            assert!(at(start + duration + 0.5).0[JAW_OPEN] > 0.08);
        }
        assert_eq!(closures, 3);
    }

    #[test]
    fn a_callout_moves_the_mouth_syllable_by_syllable() {
        let mut speech = Speech::default();
        speech.say(7, "Contact front", 1.);
        let at = |t: f32| {
            drive(&Cue {
                speech: Speech::at(Some(&speech), 7, t),
                ..cue(t)
            })
        };
        // The `aa` of "con", then the lips together for the `f`... of
        // "front" rolled in.
        let open = (0..20)
            .map(|i| at(1. + i as f32 * 0.02).get("jawOpen"))
            .fold(0f32, f32::max);
        assert!(open > 0.25, "{open}");
        let roll = (0..30)
            .map(|i| at(1.5 + i as f32 * 0.02).get("mouthRollLower"))
            .fold(0f32, f32::max);
        assert!(roll > 0.4, "{roll}");
        // Over after the line.
        assert!(Speech::at(Some(&speech), 7, 3.).is_none());
        assert!(at(3.).get("mouthRollLower") < 0.25);
    }

    #[test]
    fn a_reload_is_called_out_once_as_it_starts() {
        let mut speech = Speech::default();
        speech.reloading(7, false, 1.);
        assert!(Speech::at(Some(&speech), 7, 1.).is_none());
        speech.reloading(7, true, 2.);
        speech.reloading(7, true, 2.5);
        // Still the line begun at 2 s, not one restarted each frame.
        let (t, line) = Speech::at(Some(&speech), 7, 2.5).unwrap();
        assert!((t - 0.5 / SPEECH_UNIT).abs() < 1e-3 && !line.is_empty());
        assert!(Speech::at(Some(&speech), 8, 2.5).is_none());
        // The next reload calls it again.
        speech.reloading(7, false, 5.);
        speech.reloading(7, true, 6.);
        assert!(Speech::at(Some(&speech), 7, 6.1).unwrap().0 < 2.);
    }

    #[test]
    fn an_idle_face_never_holds_a_fixed_stare() {
        // Every 3 s window sees a brow or cheek move by over a millimetre's
        // worth, and the two sides differ.
        for start in [0., 3., 7.5, 20., 61.] {
            let at = |t: f32| drive(&cue(start + t));
            let a = at(0.);
            let change = (1..=30)
                .flat_map(|i| {
                    let b = at(i as f32 * 0.1);
                    [
                        "browOuterUpLeft",
                        "browOuterUpRight",
                        "browInnerUp",
                        "cheekSquintLeft",
                    ]
                    .map(|n| (a.get(n) - b.get(n)).abs())
                })
                .fold(0f32, f32::max);
            assert!(change > 0.08, "{start}: {change}");
            let (l, r) = sides(&at(1.), "browOuterUp");
            assert!((l - r).abs() > 1e-3, "{start}: {l} {r}");
        }
        // And nothing jumps: no more than a small step in a frame.
        for i in 0..3000 {
            let (a, b) = (
                drive(&cue(i as f32 / 60.)),
                drive(&cue((i + 1) as f32 / 60.)),
            );
            let step =
                a.0.iter()
                    .zip(b.0)
                    .map(|(x, y)| (x - y).abs())
                    .fold(0f32, f32::max);
            let blinking = (blink(i as f32 / 60., 7) + blink((i + 1) as f32 / 60., 7)) > 0.;
            assert!(blinking || step < 0.05, "{i}: {step}");
        }
    }

    #[test]
    fn a_dead_face_is_slack() {
        let rig = drive(&Cue {
            alive: false,
            ..cue(1.)
        });
        assert_eq!(sides(&rig, "eyeBlink"), (0.75, 0.75));
        assert!(rig.get("jawOpen") > 0.1);
    }
}

#[cfg(test)]
pub(super) mod arkit_tests {
    use super::ARKIT;
    use bevy::prelude::*;

    /// A scanned head in `kit/torso.glb`: rest positions, triangles, and
    /// each morph target by name.
    pub(crate) struct Head {
        pub at: Vec<Vec3>,
        pub index: Vec<usize>,
        pub targets: Vec<(String, Vec<Vec3>)>,
    }

    impl Head {
        pub fn load(name: &str) -> Self {
            let bytes = std::fs::read("assets/kit/torso.glb").unwrap();
            let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
            let kit = gltf::Gltf::from_slice(&bytes).unwrap();
            let node = kit.nodes().find(|n| n.name() == Some(name)).unwrap();
            let mesh = node.mesh().unwrap();
            let names: Vec<String> = serde_json::from_value(
                json["meshes"][mesh.index()]["extras"]["targetNames"].clone(),
            )
            .unwrap();
            let part = mesh.primitives().next().unwrap();
            let reader = part.reader(|_| kit.blob.as_deref());
            let at: Vec<Vec3> = reader.read_positions().unwrap().map(Vec3::from).collect();
            let targets = names
                .into_iter()
                .zip(reader.read_morph_targets())
                .map(|(name, (d, _, _))| (name, d.unwrap().map(Vec3::from).collect()))
                .collect();
            let index = reader
                .read_indices()
                .unwrap()
                .into_u32()
                .map(|i| i as usize)
                .collect();
            Self { at, index, targets }
        }

        pub fn shape(&self, name: &str) -> &[Vec3] {
            &self.targets.iter().find(|(n, _)| n == name).unwrap().1
        }

        /// The vertices on the scan's open edge, where it meets the neck.
        fn seam(&self) -> Vec<usize> {
            let key = |i: usize| (self.at[i] / 2e-5).round().as_ivec3().to_array();
            let mut edges = std::collections::HashMap::<_, (u32, usize)>::new();
            for t in self.index.chunks(3) {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let pair = if key(a) < key(b) {
                        (key(a), key(b))
                    } else {
                        (key(b), key(a))
                    };
                    edges.entry(pair).or_insert((0, a)).0 += 1;
                }
            }
            let open: std::collections::HashSet<_> = edges
                .iter()
                .filter(|(_, (n, _))| *n == 1)
                .flat_map(|((a, b), _)| [*a, *b])
                .collect();
            (0..self.at.len())
                .filter(|&i| open.contains(&key(i)))
                .collect()
        }
    }

    #[test]
    fn both_faces_carry_the_52_arkit_shapes_still_at_the_neck_seam() {
        for name in ["face1", "Veteran head"] {
            let head = Head::load(name);
            let names: Vec<&str> = head.targets.iter().map(|(n, _)| n.as_str()).collect();
            for shape in ARKIT {
                assert_eq!(
                    names.iter().filter(|n| **n == shape).count(),
                    1,
                    "{name}: {shape}"
                );
            }
            let seam = head.seam();
            assert!(seam.len() > 50, "{name}: {} seam vertices", seam.len());
            for shape in ARKIT {
                let d = head.shape(shape);
                for &i in &seam {
                    assert!(
                        d[i].length() < 1e-6,
                        "{name} {shape} moves the seam at {}",
                        head.at[i]
                    );
                }
            }
            // And the shapes do move the face: a jaw drop of a few
            // centimetres at the chin, a smile of over a centimetre.
            let most = |shape| {
                head.shape(shape)
                    .iter()
                    .map(|d| d.length())
                    .fold(0., f32::max)
            };
            assert!((0.025..0.045).contains(&most("jawOpen")), "{name}");
            assert!(most("mouthSmileLeft") > 0.01, "{name}");
        }
    }

    /// A face's mouth (`scripts/add-mouth-interior.py`): each part's
    /// material name, rest positions and `jawOpen` offsets.
    fn mouth(face: &str) -> Vec<(String, Vec<Vec3>, Vec<Vec3>)> {
        let kit = gltf::Gltf::from_slice(&std::fs::read("assets/kit/torso.glb").unwrap()).unwrap();
        let node = kit
            .nodes()
            .find(|n| n.name() == Some(&format!("{face} mouth")))
            .unwrap();
        let mesh = node.mesh().unwrap();
        mesh.primitives()
            .map(|part| {
                let reader = part.reader(|_| kit.blob.as_deref());
                let at = reader.read_positions().unwrap().map(Vec3::from).collect();
                let (jaw, _, _) = reader.read_morph_targets().next().unwrap();
                let name = part.material().name().unwrap().to_string();
                (name, at, jaw.unwrap().map(Vec3::from).collect())
            })
            .collect()
    }

    #[test]
    fn the_inner_lips_stay_in_front_of_the_teeth_shut_and_open() {
        for face in ["face1", "Veteran head"] {
            let head = Head::load(face);
            let jaw = head.shape("jawOpen");
            // The lips as seen from inside the mouth: their fronts and the
            // first 9 mm of the sheets that run back from where they meet.
            let lips: Vec<usize> = (0..head.at.len())
                .filter(|&i| {
                    let p = head.at[i];
                    p.x.abs() < 0.022 && p.y > 0.565 && p.y < 0.61 && p.z < -0.125
                })
                .collect();
            assert!(
                lips.len() > 200,
                "{face}: {} inner-lip vertices",
                lips.len()
            );
            let parts = mouth(face);
            let names: Vec<&str> = parts.iter().map(|(n, _, _)| n.as_str()).collect();
            assert_eq!(
                names,
                [" · mouth bag", " · mouth gums and tongue", " · mouth teeth"]
                    .map(|p| format!("{face}{p}")),
            );
            for open in [0., 0.5, 1.] {
                for (part, at, d) in &parts[1..] {
                    for (p, d) in at.iter().zip(d) {
                        let p = p + open * d;
                        for &i in &lips {
                            let lip = head.at[i] + open * jaw[i];
                            if lip.xy().distance(p.xy()) < 0.002 {
                                assert!(
                                    lip.z < p.z - 0.001,
                                    "{part} at {p} pokes through the lip at {lip}, jawOpen {open}",
                                );
                            }
                        }
                    }
                }
            }
            // The lower teeth (ICT's 2,204 of 4,412) drop with the chin;
            // the upper ones stay.
            let (_, _, d) = &parts[2];
            let moved =
                |lo: f32, hi: f32| d.iter().filter(|d| (lo..hi).contains(&d.length())).count();
            assert_eq!((moved(0.005, 1.), moved(0., 0.001)), (2204, 2208), "{face}");
            assert!(
                d.iter().map(|d| d.length()).fold(0., f32::max) > 0.02,
                "{face}"
            );
        }
    }

    #[test]
    fn left_and_right_shapes_mirror_each_other_within_a_millimetre() {
        let eyes = [vec3(0.032, 0.6496, -0.114), vec3(-0.0315, 0.6497, -0.114)];
        for name in ["face1", "Veteran head"] {
            let head = Head::load(name);
            // Skin on the front of the face whose mirror image is a vertex
            // too. The lid openings are left out: the hand-fitted blink
            // and the two eyeballs are not quite symmetric.
            let pairs: Vec<(usize, usize)> = (0..head.at.len())
                .filter(|&i| {
                    let p = head.at[i];
                    // The closed lips' contact line and the infold behind
                    // it: a vertex there is upper or lower lip by a hair.
                    let contact = p.x.abs() < 0.028 && (p.y - 0.5905).abs() < 0.004 && p.z > -0.142;
                    p.z < -0.09 && !contact && eyes.iter().all(|e| p.distance(*e) > 0.022)
                })
                .filter_map(|i| {
                    let m = head.at[i] * vec3(-1., 1., 1.);
                    let j = (0..head.at.len()).min_by(|a, b| {
                        head.at[*a].distance(m).total_cmp(&head.at[*b].distance(m))
                    })?;
                    (head.at[j].distance(m) < 0.001).then_some((i, j))
                })
                .collect();
            assert!(pairs.len() > 300, "{name}: {} pairs", pairs.len());
            for left in ARKIT.iter().filter(|n| n.ends_with("Left")) {
                let right = left.replace("Left", "Right");
                let (l, r) = (head.shape(left), head.shape(&right));
                for &(i, j) in &pairs {
                    let miss = (l[i] * vec3(-1., 1., 1.)).distance(r[j]);
                    assert!(miss < 0.001, "{name} {left}: {miss} m at {}", head.at[i]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::lod_due;

    #[test]
    fn each_corrective_weight_tracks_its_joint_angle() {
        use super::{CORRECTIVES, DELTOID_LIFT, KNEE_FOLDS, SEAT_ROUND, corrective_weights};
        use crate::skeleton::*;
        use bevy::prelude::*;
        let rest = solve(&rest_drivers());
        let at = |b: &[Transform; BONES.len()], i: usize| b[i].translation;
        // The left knee bent, the left thigh swung forward and the left
        // upper arm raised forward, each by `deg` from straight down.
        let swing = |deg: f32| Quat::from_rotation_x(deg.to_radians()) * Vec3::NEG_Y;
        let knee = |deg: f32| {
            let mut b = rest;
            let thigh = at(&b, LOWERLEG01_L) - at(&b, UPPERLEG01_L);
            let shin = at(&b, FOOT_L).distance(at(&b, LOWERLEG01_L));
            let bend = Quat::from_axis_angle(thigh.cross(Vec3::Z).normalize(), deg.to_radians());
            b[FOOT_L].translation = at(&b, LOWERLEG01_L) + bend * thigh.normalize() * shin;
            corrective_weights(&b)
        };
        let hip = |deg: f32| {
            let mut b = rest;
            let (hip, knee) = (at(&b, UPPERLEG01_L), at(&b, LOWERLEG01_L));
            b[LOWERLEG01_L].translation = hip + swing(deg) * hip.distance(knee);
            b[FOOT_L].translation = b[LOWERLEG01_L].translation + Vec3::NEG_Y * 0.4;
            corrective_weights(&b)
        };
        let arm = |deg: f32| {
            let mut b = rest;
            let (shoulder, elbow) = (at(&b, UPPERARM01_L), at(&b, LOWERARM01_L));
            b[LOWERARM01_L].translation = shoulder + swing(deg) * shoulder.distance(elbow);
            corrective_weights(&b)
        };
        // Nothing in the rest pose, the arms in their 41-degree A.
        assert_eq!(corrective_weights(&rest), [0.; 6]);
        // Each weight rises with its own angle alone, linearly from the start
        // of its range to the end.
        #[allow(clippy::type_complexity)]
        let cases: [(&dyn Fn(f32) -> [f32; 6], usize, (f32, f32)); 3] = [
            (&knee, 0, KNEE_FOLDS),
            (&hip, 2, SEAT_ROUND),
            (&arm, 4, DELTOID_LIFT),
        ];
        for (pose, k, (from, to)) in cases {
            let mut last = -1.;
            for step in 0..=24 {
                let deg = 5. * step as f32;
                let w = pose(deg);
                let want = ((deg - from) / (to - from)).clamp(0., 1.);
                assert!(
                    (w[k] - want).abs() < 0.02,
                    "{} at {deg}: {} not {want}",
                    CORRECTIVES[k],
                    w[k]
                );
                assert!(w[k] >= last, "{} falls at {deg}", CORRECTIVES[k]);
                last = w[k];
                // The other side and the other shapes stay put.
                for (j, other) in w.iter().enumerate() {
                    if j != k && !(k == 2 && j == 0) {
                        assert_eq!(
                            *other, 0.,
                            "{} moved with {}",
                            CORRECTIVES[j], CORRECTIVES[k]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_corrective_shapes_fade_in_for_a_crouch_and_an_aim_but_not_standing() {
        use super::corrective_weights;
        use crate::injury::{Figure, Rig};
        use crate::skeleton::*;
        use bevy::prelude::*;
        let weights = |height: f32, aim: f32| {
            let d = Figure::with_aim(&Rig::new(height, 0., 0.), 0., Vec3::ZERO, 0., aim).drivers();
            corrective_weights(&solve(&d))
        };
        let (stand, aim, crouch, crouch_aim) = (
            weights(1.75, 0.),
            weights(1.75, 1.),
            weights(1.25, 0.),
            weights(1.25, 1.),
        );
        // Standing at the ready: the knees' slight bend folds a little, the
        // seat and the trigger arm's shoulder stay as modelled.
        assert!(
            stand[..2].iter().all(|w| (0.1..0.35).contains(w)),
            "{stand:?}"
        );
        assert_eq!(stand[2..4], [0., 0.], "{stand:?}");
        // Aiming lifts both shoulders' contours over half way.
        for k in 4..6 {
            assert!(aim[k] > 0.45 && aim[k] > stand[k], "{aim:?}");
            assert!(crouch_aim[k] >= aim[k] - 0.01, "{crouch_aim:?}");
        }
        // A crouch folds the knees and rounds the seat.
        assert!(crouch[..2].iter().all(|w| *w > 0.8), "{crouch:?}");
        assert!(crouch[2..4].iter().all(|w| *w > 0.5), "{crouch:?}");
    }

    #[test]
    fn the_soldiers_corrective_shapes_are_the_ones_skin_drives() {
        use super::{CORRECTIVES, SHAPES_FROM};
        let model = gltf::Gltf::from_slice(include_bytes!("../assets/kit/soldier.glb")).unwrap();
        for (region, from) in SHAPES_FROM {
            let mesh = model.meshes().find(|m| m.name() == Some(region)).unwrap();
            let extras: serde_json::Value =
                serde_json::from_str(mesh.extras().as_ref().unwrap().get()).unwrap();
            let names: Vec<&str> = extras["targetNames"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_str().unwrap())
                .collect();
            assert_eq!(names, CORRECTIVES[from..from + names.len()], "{region}");
            let prim = mesh.primitives().next().unwrap();
            assert_eq!(prim.morph_targets().len(), names.len(), "{region}");
        }
    }

    #[test]
    fn a_folded_sleeve_keeps_its_elbow_point_inside_the_damage_capsule() {
        use crate::injury::{Figure, Rig};
        use crate::skeleton::*;
        use bevy::prelude::*;
        let model = gltf::Gltf::from_slice(include_bytes!("../assets/kit/soldier.glb")).unwrap();
        let jacket = model.meshes().next().unwrap().primitives().next().unwrap();
        let read = jacket.reader(|_| model.blob.as_deref());
        let points = read
            .read_positions()
            .unwrap()
            .zip(read.read_joints(0).unwrap().into_u16())
            .zip(read.read_weights(0).unwrap().into_f32());
        let sleeve: Vec<_> = points
            .filter(|((_, joints), _)| {
                joints[..2].contains(&(UPPERARM02_L as u16))
                    && joints[..2].contains(&(LOWERARM01_L as u16))
            })
            .collect();
        for aim in [0., 1.] {
            let d = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., aim).drivers();
            let mut bones = solve(&d);
            let e = d.elbows[0];
            let out = ((e - d.shoulders[0]).normalize()
                + (e - bones[WRIST_L].translation).normalize())
            .normalize();
            super::shape_sleeves(&mut bones);
            let mut point = 0f32;
            for &((p, joints), weights) in &sleeve {
                let mut v = Vec3::ZERO;
                for (j, w) in joints.into_iter().zip(weights) {
                    let i = usize::from(j);
                    v += bones[i].transform_point(Vec3::from(p) - BONES[i].head) * w;
                }
                if v.distance(e) < 0.08 {
                    point = point.max((v - e).dot(out));
                }
            }
            assert!((0.055..0.074).contains(&point), "{aim} projects {point} m");
        }
    }

    #[test]
    fn support_cuff_keeps_its_width_when_the_palm_turns_up() {
        use crate::injury::{Figure, Rig};
        use crate::skeleton::*;
        use bevy::prelude::*;
        let model = gltf::Gltf::from_slice(include_bytes!("../assets/kit/soldier.glb")).unwrap();
        let jacket = model.meshes().next().unwrap().primitives().next().unwrap();
        let read = jacket.reader(|_| model.blob.as_deref());
        for aim in [0., 1.] {
            let d = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., aim).drivers();
            let mut bones = solve(&d);
            super::shape_sleeves(&mut bones);
            let wrist = bones[WRIST_L].translation;
            let axis = (wrist - d.elbows[0]).normalize();
            // The ring two centimetres behind the glove, skinned with
            // the shipped weights. Check the narrowest projected diameter.
            let mut ring = vec![];
            for ((p, joints), weights) in read
                .read_positions()
                .unwrap()
                .zip(read.read_joints(0).unwrap().into_u16())
                .zip(read.read_weights(0).unwrap().into_f32())
            {
                let mut v = Vec3::ZERO;
                for (j, w) in joints.into_iter().zip(weights) {
                    let i = usize::from(j);
                    v += bones[i].transform_point(Vec3::from(p) - BONES[i].head) * w;
                }
                let off = v - wrist;
                if off.length() < 0.09 && (off.dot(axis) + 0.02).abs() < 0.009 {
                    ring.push(off);
                }
            }
            for i in 0..24 {
                let across = Quat::from_axis_angle(axis, i as f32 * std::f32::consts::PI / 24.)
                    * axis.any_orthonormal_vector();
                let extent = |dir: Vec3| {
                    ring.iter()
                        .map(|p| p.dot(dir))
                        .fold(f32::NEG_INFINITY, f32::max)
                };
                let width = extent(across) + extent(-across);
                assert!((0.05..0.075).contains(&width), "aim {aim}, cuff {width} m");
            }
        }
    }

    #[test]
    fn boot_lugs_leave_an_inset_arch_and_flex_across_the_ball() {
        let glb = gltf::Gltf::from_slice(include_bytes!("../assets/kit/shin.glb")).unwrap();
        let sole = glb
            .nodes()
            .find(|n| n.name() == Some("shin_272821"))
            .unwrap();
        let part = sole.mesh().unwrap().primitives().next().unwrap();
        let read = part.reader(|_| glb.blob.as_deref());
        let points: Vec<_> = read.read_positions().unwrap().collect();
        let bottom = |lo: f32, hi: f32| {
            points
                .iter()
                .filter(|p| (lo..hi).contains(&p[2]))
                .map(|p| p[1] + 0.456)
                .fold(f32::INFINITY, f32::min)
        };
        assert!(bottom(-0.02, -0.01) > 0.01);
        for (lo, hi) in [(-0.17, -0.05), (0.01, 0.06)] {
            assert!(bottom(lo, hi).abs() < 0.0001);
            assert!(
                points
                    .iter()
                    .any(|p| (lo..hi).contains(&p[2]) && (0.004..0.006).contains(&(p[1] + 0.456)))
            );
        }
        let indices: Vec<_> = read.read_indices().unwrap().into_u32().collect();
        for tri in indices.as_chunks::<3>().0 {
            let z = tri.iter().map(|&i| points[i as usize][2]);
            assert!(
                z.clone().fold(f32::NEG_INFINITY, f32::max) - z.fold(f32::INFINITY, f32::min)
                    < 0.04,
                "longitudinal bridge {tri:?}"
            );
        }
    }

    /// A boot vertex with the toe shapes applied at `weights`.
    fn flexed(
        p: bevy::math::Vec3,
        node: &bevy::transform::components::Transform,
        weights: &[f32; super::TOE_TERMS],
    ) -> bevy::math::Vec3 {
        let shapes = super::toe_shapes(p, bevy::math::Vec3::NEG_Y, node);
        p + shapes
            .iter()
            .zip(weights)
            .map(|(s, w)| s.position * *w)
            .sum::<bevy::math::Vec3>()
    }

    #[test]
    fn crouched_boot_keeps_the_actual_toe_box_on_the_ground_with_the_heel_up() {
        use bevy::prelude::*;
        let f =
            crate::injury::Figure::new(&crate::injury::Rig::new(1.25, 0., 0.), 0., Vec3::ZERO, 0.);
        let glb = gltf::Gltf::from_slice(include_bytes!("../assets/kit/shin.glb")).unwrap();
        let sole = glb
            .scenes()
            .nth(1)
            .unwrap()
            .nodes()
            .find(|n| n.name() == Some("shin_272821"))
            .unwrap();
        let node = Transform::from_matrix(Mat4::from_cols_array_2d(&sole.transform().matrix()));
        let mesh = sole.mesh().unwrap();
        let primitive = mesh.primitives().next().unwrap();
        let reader = primitive.reader(|_| glb.blob.as_deref());
        let positions: Vec<_> = reader.read_positions().unwrap().map(Vec3::from).collect();
        // The crouched rear boot tips onto its toe cap, as `Rig` stands it.
        let mut heel = (f32::INFINITY, f32::NEG_INFINITY);
        for share in [0., 0.25, 0.5, 0.75, 1.] {
            let rotation = Quat::from_rotation_x(-f.boots[1] * share);
            let ankle = -(rotation * crate::injury::BOOT_TOE_CAP).y;
            if share == 1. {
                let drawn = f.shins[1].end().y;
                assert!((ankle - drawn).abs() < 0.002, "ankle {ankle} drawn {drawn}");
            }
            let boot = Transform::from_xyz(0., ankle, 0.).with_rotation(rotation);
            let weights = super::toe_weights(&boot);
            let mut toes = 0;
            let mut lowest = f32::INFINITY;
            for &p in &positions {
                let at = boot.transform_point(node.transform_point(flexed(p, &node, &weights)));
                assert!(at.y > -0.003, "buried sole {at}");
                lowest = lowest.min(at.y);
                let rest = node.transform_point(p);
                if rest.z < -0.16 && rest.y < -0.065 {
                    toes += 1;
                }
                if rest.z > 0.04 && share == 1. {
                    heel = (heel.0.min(at.y), heel.1.max(at.y));
                }
            }
            assert!(toes > 10);
            // The boot stands on the toe box, bent down from the lifted
            // ball. The flex leaves it up to 6.4 mm over the ground.
            assert!(lowest < 0.007, "boot {lowest} m up at {share}");
            assert_eq!(
                super::toe_weights(&boot.with_translation(Vec3::Y)),
                [0.; super::TOE_TERMS]
            );
        }
        // Level with the heel point the rig stands 20-23 cm up.
        assert!((0.19..0.23).contains(&heel.0), "heel {heel:?}");
        assert!(heel.1 < 0.27, "heel {heel:?}");
    }

    #[test]
    fn the_leather_cap_keeps_its_length_and_height_over_the_flat_sole() {
        use bevy::prelude::*;
        let ball = crate::injury::BOOT_BALL;
        for pitch in [0.54, 0.84] {
            let rotation = Quat::from_rotation_x(-pitch);
            let boot = Transform::from_translation(-(rotation * ball)).with_rotation(rotation);
            let weights = super::toe_weights(&boot);
            for z in [0.017, 0.027, 0.055, 0.107] {
                let cap = vec3(0., 0.065, -z);
                let p = ball + cap;
                let posed = boot.transform_point(flexed(p, &Transform::IDENTITY, &weights));
                assert!(posed.distance(cap) < 0.001, "{posed} vs {cap}");
            }
        }
    }

    #[test]
    fn a_walking_boot_bends_at_the_ball_and_keeps_its_toe_out_of_the_ground() {
        use bevy::prelude::*;
        let glb = gltf::Gltf::from_slice(include_bytes!("../assets/kit/shin.glb")).unwrap();
        let sole = glb
            .scenes()
            .nth(1)
            .unwrap()
            .nodes()
            .find(|n| n.name() == Some("shin_272821"))
            .unwrap();
        let node = Transform::from_matrix(Mat4::from_cols_array_2d(&sole.transform().matrix()));
        let mesh = sole.mesh().unwrap();
        let primitive = mesh.primitives().next().unwrap();
        let reader = primitive.reader(|_| glb.blob.as_deref());
        let positions: Vec<_> = reader.read_positions().unwrap().map(Vec3::from).collect();
        let rig = crate::injury::Rig::new(1.75, 0., 0.);
        for speed in [1.4, 3.5] {
            let mut bent = 0f32;
            for i in 0..144 {
                let phase = i as f32 * std::f32::consts::TAU / 144.;
                let f = crate::injury::Figure::new(&rig, phase, Vec3::NEG_Z * speed, 0.);
                let boot = Transform::from_translation(f.shins[1].end())
                    .with_rotation(Quat::from_rotation_x(-f.boots[1]));
                let weights = super::toe_weights(&boot);
                bent = bent.max(weights[0]);
                // Only the toe box, past the ball.
                for &p in positions
                    .iter()
                    .filter(|&&p| node.transform_point(p).z < crate::injury::BOOT_BALL.z)
                {
                    let at = boot.transform_point(node.transform_point(flexed(p, &node, &weights)));
                    assert!(
                        at.y > -0.004,
                        "{speed} m/s at {phase}: buried toe {at}, pitch {}, ball {}, bend {}",
                        f.boots[1],
                        boot.transform_point(crate::injury::BOOT_BALL).y,
                        weights[0]
                    );
                }
            }
            // A boot's sole gives about 30 degrees at the ball.
            assert!(bent > 0.45, "{speed} m/s: the toes bend {bent} rad at most");
        }
    }

    #[test]
    fn the_boot_shaft_stays_in_line_with_the_shin_at_every_run_and_walk_frame() {
        use bevy::prelude::*;
        let glb = gltf::Gltf::from_slice(include_bytes!("../assets/kit/shin.glb")).unwrap();
        let leather = glb
            .scenes()
            .nth(1)
            .unwrap()
            .nodes()
            .find(|n| n.name() == Some("shin_493e32"))
            .unwrap();
        let node = Transform::from_matrix(Mat4::from_cols_array_2d(&leather.transform().matrix()));
        let mesh = leather.mesh().unwrap();
        let primitive = mesh.primitives().next().unwrap();
        let reader = primitive.reader(|_| glb.blob.as_deref());
        let positions: Vec<_> = reader.read_positions().unwrap().map(Vec3::from).collect();
        let posed = |p: Vec3, boot: &Transform, toe: &[f32], shaft: &[f32]| {
            let toes = super::toe_shapes(p, Vec3::Y, &node);
            let shafts = super::shaft_shapes(p, Vec3::Y, &node);
            let moved = p
                + toes
                    .iter()
                    .zip(toe)
                    .map(|(s, w)| s.position * *w)
                    .sum::<Vec3>()
                + shafts
                    .iter()
                    .zip(shaft)
                    .map(|(s, w)| s.position * *w)
                    .sum::<Vec3>();
            boot.transform_point(node.transform_point(moved))
        };
        // Rings of the shaft at the collar and 8 cm below it.
        let ring = |y: f32| -> Vec<Vec3> {
            positions
                .iter()
                .copied()
                .filter(|&p| (node.transform_point(p).y - y).abs() < 0.006)
                .collect()
        };
        let (top, low) = (ring(super::COLLAR - 0.006), ring(super::COLLAR - 0.076));
        assert!(top.len() > 20 && low.len() > 20);
        let rig = crate::injury::Rig::new(1.75, 0., 0.);
        let (mut worst, mut before) = (0f32, 0f32);
        for speed in [1.4, 3.5] {
            for i in 0..144 {
                let phase = i as f32 * std::f32::consts::TAU / 144.;
                let f = crate::injury::Figure::new(&rig, phase, Vec3::NEG_Z * speed, 0.);
                let boot = Transform::from_translation(f.shins[1].end()).with_rotation(f.boot(1.));
                let shin = f.shins[1].at.rotation * Vec3::Y;
                let (toe, shaft) = (super::toe_weights(&boot), super::shaft_weights(&boot, shin));
                let centre = |ring: &[Vec3]| {
                    ring.iter()
                        .map(|&p| posed(p, &boot, &toe, &shaft))
                        .sum::<Vec3>()
                        / ring.len() as f32
                };
                let axis = (centre(&top) - centre(&low)).normalize();
                let off = axis.angle_between(shin).to_degrees();
                worst = worst.max(off);
                let rigid = boot.rotation * Vec3::Y;
                before = before.max(rigid.angle_between(shin).to_degrees());
                assert!(
                    off < 6.,
                    "{speed} m/s at {phase:.2}: shaft {off:.1} degrees off the shin"
                );
                // The toe box, the forward 9 cm, keeps its shape: the shaft's
                // shapes leave it where the toe's put it.
                for &p in positions
                    .iter()
                    .filter(|&&p| node.transform_point(p).z < -0.14)
                {
                    let still = posed(p, &boot, &toe, &[0.; 8]);
                    assert!(posed(p, &boot, &toe, &shaft).distance(still) < 1e-4);
                }
            }
        }
        eprintln!("shaft off the shin: {worst:.1} degrees at worst, {before:.1} rigid");
        // Standing square on it, the shaft stays as modelled.
        let boot = Transform::IDENTITY;
        assert!(
            super::shaft_weights(&boot, Vec3::Y)
                .iter()
                .all(|w| w.abs() < 1e-6)
        );
    }

    #[test]
    fn soldiers_blink_briefly_every_few_seconds_out_of_step() {
        let shut = |id: u64| {
            (0..6000)
                .map(|i| super::blink(i as f32 / 100., id))
                .collect::<Vec<_>>()
        };
        let (a, b) = (shut(1), shut(2));
        for eyes in [&a, &b] {
            // Over a minute: 11 to 24 blinks, shut a few percent of the time.
            let blinks = eyes
                .windows(2)
                .filter(|w| w[0] < 0.5 && w[1] >= 0.5)
                .count();
            assert!((11..=24).contains(&blinks), "{blinks}");
            let closed = eyes.iter().filter(|&&w| w > 0.5).count();
            assert!(closed < 6000 / 15, "{closed}");
        }
        assert_ne!(a, b);
    }

    #[test]
    fn the_support_hand_grips_the_handguard_then_cups_the_magazine_through_a_reload() {
        use crate::injury::{Figure, Rig};
        use bevy::math::Vec3;
        let rig = Rig::new(1.75, 0., 0.);
        let fingers = |t: f32| {
            // The seconds left on the timer for progress t.
            let left = crate::sim::RELOAD_SECONDS * (1. - t);
            let f = Figure::new(&rig, 0., Vec3::ZERO, left.max(1e-3));
            super::support_fingers(f.hands[0], crate::injury::reload_magazine(&f), f.raise)
        };
        let rest = fingers(1.);
        assert_eq!(rest, crate::skeleton::RIFLE_FINGERS[0]);
        let mid = fingers(0.5);
        assert!(mid[2] < 0.8 && mid[2] > 0.7, "{mid:?}");
        // Somewhere in the reach the hand is between the two and opens.
        let least = (1..20)
            .map(|i| fingers(i as f32 / 20.)[4])
            .fold(1., f32::min);
        assert!(least < rest[4] - 0.1, "{least}");
    }

    #[test]
    fn both_hands_close_round_binoculars_and_keep_the_rifle_grip_otherwise() {
        use crate::injury::{Figure, Rig};
        use bevy::math::Vec3;
        let rig = Rig::new(1.75, 0., 0.);
        let on_rifle = |left: f32| {
            let f = Figure::new(&rig, 0., Vec3::ZERO, left);
            let pivot = crate::injury::RIFLE + crate::injury::GRIP;
            let turn = crate::injury::reload_cant(f.reload);
            let rifle = bevy::prelude::Transform::from_translation(f.raise + pivot - turn * pivot)
                .with_rotation(turn);
            super::hand_fingers(f.hands, crate::injury::reload_magazine(&f), rifle)
        };
        // At the ready and through a reload, the firing hand keeps its grip
        // and the support hand does what `support_fingers` says.
        for left in [0., 1., 2.] {
            let f = on_rifle(left);
            assert_eq!(f[1], crate::skeleton::RIFLE_FINGERS[1], "{left}");
        }
        assert_eq!(on_rifle(0.)[0], crate::skeleton::RIFLE_FINGERS[0]);
        // Hands up at the eyes, as `binoculars::hold` puts them.
        let mut glasses = Figure::new(&rig, 0., Vec3::ZERO, 0.);
        super::super::binoculars::hold(&mut glasses, true);
        let f = super::hand_fingers(
            glasses.hands,
            crate::injury::RIFLE + crate::injury::MAG,
            bevy::prelude::Transform::IDENTITY,
        );
        for hand in f {
            assert!(hand[1] > 0.6 && hand[4] > 0.8, "wrapped {hand:?}");
        }
    }

    #[test]
    fn far_bodies_share_the_skeleton_work_across_frames() {
        let solved = |distance: f32| {
            (0..400u32)
                .map(|frame| (0..16).filter(|&b| lod_due(distance, frame, b)).count())
                .collect::<Vec<_>>()
        };
        assert!(solved(10.).iter().all(|&n| n == 16));
        assert!(solved(40.).iter().all(|&n| n == 8));
        assert!(solved(80.).iter().all(|&n| n == 4));
    }
}
