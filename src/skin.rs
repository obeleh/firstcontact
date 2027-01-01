//! Each soldier's continuous skinned body, posed every frame from the same
//! kit joints that place the boots, carrier and head (#164). The joints are
//! posed by the live, collapse, dummy and shadow systems as before; this
//! reads them and solves the skeleton in `crate::skeleton`, which keeps the
//! bone lengths fixed.
use super::*;
use crate::skeleton::{self, BONES, Drivers};

const MODEL: &str = "kit/soldier.glb";

#[derive(Component)]
pub(super) struct SkinnedBody {
    veteran: bool,
    bones: Vec<Entity>,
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

/// Counter-rotate the toe box about the gait's ball contact. Two linear
/// morphs weighted by sin(pitch) and 1-cos(pitch) describe an exact arc,
/// so the sole stays flat at intermediate angles too. The GLB nodes have
/// non-uniform scale. Work in boot space, then return mesh-local deltas.
fn toe_shapes(
    position: Vec3,
    normal: Vec3,
    node: &Transform,
) -> [bevy::mesh::morph::MorphAttributes; 2] {
    use bevy::mesh::morph::MorphAttributes;
    let offset = node.transform_point(position) - crate::injury::BOOT_BALL;
    // Leave the ankle and laces alone. Ease the leather into the crease
    // over a wider band than the rubber outsole.
    // Centre the leather crease over the ball. A crease entirely in
    // front of it shortens the upper as the heel lifts. Keep the final
    // nine centimetres of the cap rigid with the outsole.
    let leather = (offset.y / 0.05).clamp(0., 1.);
    let behind = 0.018 * leather;
    let ahead = 0.01 + 0.007 * leather;
    let bend = ((behind - offset.z) / (behind + ahead)).clamp(0., 1.);
    let n = normal / node.scale;
    let tangent = |v: Vec3| Vec3::X.cross(v) * bend;
    let radial = |v: Vec3| -v.with_x(0.) * bend;
    [
        MorphAttributes::new(
            tangent(offset) / node.scale,
            tangent(n) * node.scale,
            Vec3::ZERO,
        ),
        MorphAttributes::new(
            radial(offset) / node.scale,
            radial(n) * node.scale,
            Vec3::ZERO,
        ),
    ]
}

/// Build the two shared shapes once per boot mesh. Each boot supplies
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
                let (mut sin, cos): (Vec<_>, Vec<_>) = positions
                    .iter()
                    .zip(normals)
                    .map(|(&p, &n)| {
                        let [a, b] = toe_shapes(p.into(), n.into(), node);
                        (a, b)
                    })
                    .unzip();
                sin.extend(cos);
                meshes.get_mut(part.id()).unwrap().set_morph_targets(sin);
            }
            commands
                .entity(child)
                .insert(MeshMorphWeights::Reference(ready.entity));
        }
    }
    commands
        .entity(ready.entity)
        .insert(MorphWeights::new(vec![0.; 2], None).unwrap());
}

/// How far the toe box reaches past the ball of the boot, metres.
const TOE: f32 = 0.107;

fn toe_weights(boot: &Transform) -> [f32; 2] {
    // The toe tip stays on the ground while the ball lifts, until the ball
    // is a toe's length up. A boot rolled onto its side in prone cannot take
    // load across the ball.
    let clearance = boot.transform_point(crate::injury::BOOT_BALL).y;
    let up = (boot.rotation * Vec3::Y).y;
    let sin = (boot.rotation * Vec3::Z).y.max(0.);
    let toe = (clearance.abs() / TOE).min(1.).asin();
    let pitch = (sin.atan2(up.max(0.)) - toe).max(0.) * ((up - 0.25) / 0.25).clamp(0., 1.);
    let (sin, cos) = pitch.sin_cos();
    [sin, 1. - cos]
}

pub(super) fn flex_boots(
    mut boots: Query<(&Transform, &mut bevy::mesh::morph::MorphWeights), With<kit::Joint>>,
) {
    for (boot, mut weights) in &mut boots {
        let next = toe_weights(boot);
        if weights.weights() != next {
            weights.weights_mut().copy_from_slice(&next);
        }
    }
}

/// Adds the skinned body to a soldier spawned by `kit::soldier`.
pub(super) fn spawn(body: &mut ChildSpawnerCommands, assets: &AssetServer, veteran: bool) {
    body.spawn((
        SkinnedBody {
            veteran,
            bones: Vec::new(),
        },
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(MODEL))),
        Transform::default(),
        Visibility::default(),
    ));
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
    Some(d)
}

/// Linear skinning rounds away the elbow point as the arm folds. Push
/// the two sleeve weights either side of the crease out along the bend
/// bisector. Keep the shoulder, cuff and solved hand fixed.
fn shape_sleeves(bones: &mut [Transform; BONES.len()]) {
    use skeleton::*;
    for (upper, sleeve, elbow, wrist) in [
        (UPPERARM01_L, UPPERARM02_L, LOWERARM01_L, WRIST_L),
        (UPPERARM01_R, UPPERARM02_R, LOWERARM01_R, WRIST_R),
    ] {
        let at = bones[elbow].translation;
        let arm = (at - bones[upper].translation).normalize_or_zero();
        let fore = (bones[wrist].translation - at).normalize_or_zero();
        // Reach full projection a little beyond 60 degrees of flexion.
        let bend = ((0.95 - arm.dot(fore)) / 0.5).clamp(0., 1.);
        let clearance = (at.y - 0.05).clamp(0., 0.015);
        let point = (arm - fore).normalize_or_zero() * (clearance * bend);
        bones[sleeve].translation += point;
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
    (cameras, places, mut frame, glasses): (
        Query<&GlobalTransform, With<Camera3d>>,
        Query<&GlobalTransform>,
        Local<u32>,
        HeldGlasses,
    ),
) {
    *frame = frame.wrapping_add(1);
    let eyes: Vec<Vec3> = cameras.iter().map(GlobalTransform::translation).collect();
    for (entity, mut body, parent) in &mut bodies {
        if body.bones.is_empty() {
            let mut found = vec![None; BONES.len()];
            for e in soldiers.iter_descendants(entity) {
                if let Ok(name) = names.get(e)
                    && let Some(i) = BONES.iter().position(|b| b.name == name.as_str())
                {
                    found[i] = Some(e);
                }
                if meshes.contains(e) {
                    let region = parents
                        .get(e)
                        .ok()
                        .and_then(|p| names.get(p.parent()).ok())
                        .map(|n| n.as_str().to_owned())
                        .unwrap_or_default();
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
                            piece.insert(MeshMaterial3d(wardrobe.uniform(body.veteran)));
                        }
                        "neck" => {
                            piece.insert(MeshMaterial3d(wardrobe.neck(body.veteran)));
                        }
                        _ => {}
                    }
                }
            }
            if found.iter().any(Option::is_none) {
                continue;
            }
            body.bones = found.into_iter().flatten().collect();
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
        if let Ok((remote, shadow, dummy)) = falls.get(parent.parent())
            && let Some(fall) = remote
                .and_then(|r| r.collapse.as_ref())
                .or_else(|| shadow.and_then(|s| s.collapse.as_ref()))
                .or_else(|| dummy.and_then(|d| d.collapse.as_ref()))
        {
            fall.release_hands(&mut d);
        }
        let mut solved = skeleton::solve(&d);
        shape_sleeves(&mut solved);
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

/// A scanned face whose `blink` and `wince` shapes (from
/// `scripts/add-face-shapes.py`) follow its soldier.
#[derive(Component)]
pub(super) struct Face {
    soldier: Option<Entity>,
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

/// Blink every few seconds, each soldier on its own beat; wince with a
/// hit's flinch; lids half shut once dead.
#[allow(clippy::too_many_arguments)]
pub(super) fn face(
    mut commands: Commands,
    time: Res<Time>,
    wounds: Res<super::wounds::WoundQueue>,
    flashes: Res<muzzle_flash::MuzzleFlashes>,
    new: Query<(Entity, &Name), NewFace>,
    parents: Query<&ChildOf>,
    remotes: Query<&kit::Remote>,
    mut faces: Query<(&Face, &ChildOf, &mut bevy::mesh::morph::MorphWeights)>,
    mut mouths: Query<
        (&ChildOf, &mut bevy::mesh::morph::MorphWeights),
        (With<Mouth>, Without<Face>),
    >,
) {
    for (entity, name) in &new {
        match name.as_str() {
            "face1" | "Veteran head" => {
                let soldier = parents
                    .iter_ancestors(entity)
                    .find(|e| remotes.contains(*e));
                commands.entity(entity).insert(Face { soldier });
            }
            "face1 mouth" | "Veteran head mouth" => {
                commands.entity(entity).insert(Mouth);
            }
            _ => {}
        }
    }
    let now = time.elapsed_secs();
    let jaw = ARKIT.iter().position(|n| *n == "jawOpen").unwrap();
    for (face, head, mut weights) in &mut faces {
        let Some(remote) = face.soldier.and_then(|e| remotes.get(e).ok()) else {
            continue;
        };
        let id = remote.id();
        let (blink, wince) = if remote.alive() {
            let flinch = wounds.flinches.get(&id).map_or(0., |f| f.angle());
            // Each shot's report and recoil shut the eyes for a moment.
            let shot = flashes.remotes.get(&id).map_or(0., |f| f.intensity());
            (
                blink(now, id).max(flinch).max(0.8 * shot),
                flinch.max(0.4 * shot),
            )
        } else {
            (0.75, 0.2)
        };
        let pose = expression(weights.weights().len(), blink, wince);
        let n = pose.len().min(weights.weights().len());
        if weights.weights()[..n] != pose[..n] {
            weights.weights_mut()[..n].copy_from_slice(&pose[..n]);
        }
        let Some(first) = weights.weights().len().checked_sub(ARKIT.len()) else {
            continue;
        };
        for &(k, w) in held_shapes() {
            if weights.weights()[first + k] != w {
                weights.weights_mut()[first + k] = w;
            }
        }
        // The mouth shares the face's parent: the head's scene.
        let open = weights.weights()[first + jaw];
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

/// Only the veteran has a third target. His relaxed upper margin rests
/// about 2 mm below full aperture. The residual belongs to the combined
/// pose, so an ordinary blink never compresses the lower lid or brow.
fn expression(targets: usize, blink: f32, wince: f32) -> [f32; 3] {
    // The 52 ARKit shapes follow these (`scripts/add-arkit-shapes.py`).
    let legacy = targets.checked_sub(ARKIT.len()).unwrap_or(targets);
    if legacy == 3 {
        let shut = 0.24 + 0.76 * blink;
        [shut, wince, shut * wince]
    } else {
        [blink, wince, 0.]
    }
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

type NewEye = (Added<Name>, Without<Eye>);

/// Turn each eyeball towards what it looks at, and its lids with it.
#[allow(clippy::too_many_arguments)]
pub(super) fn eyes(
    mut commands: Commands,
    time: Res<Time>,
    new: Query<(Entity, &Name), NewEye>,
    parents: Query<&ChildOf>,
    remotes: Query<&kit::Remote>,
    camera: Single<&GlobalTransform, With<Camera3d>>,
    globals: Query<&GlobalTransform>,
    mut balls: Query<(&mut Eye, &mut Transform, &ChildOf)>,
    mut faces: Query<(&ChildOf, &mut bevy::mesh::morph::MorphWeights), With<Face>>,
) {
    for (entity, name) in &new {
        if name.as_str().starts_with("Veteran eye ") || name.as_str().starts_with("face1 eye ") {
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
    for (mut eye, mut transform, parent) in &mut balls {
        let Some(remote) = eye.soldier.and_then(|e| remotes.get(e).ok()) else {
            continue;
        };
        let Ok(head) = globals.get(parent.parent()) else {
            continue;
        };
        let aim = if let Some(held) = held_gaze() {
            vec2(held.x, held.y + REST_PITCH)
        } else if remote.alive() {
            gaze(head, transform.translation, viewer, now, remote.id())
        } else {
            vec2(0., -0.15)
        };
        eye.gaze = eye.gaze.lerp(aim, ease);
        transform.rotation = look(eye.gaze);
        // The face's eyes share its parent: the head's scene.
        for (face, mut weights) in &mut faces {
            if face.parent() != parent.parent() {
                continue;
            }
            let Some(first) = weights.weights().len().checked_sub(ARKIT.len()) else {
                continue;
            };
            for (name, w) in lids(eye.gaze, transform.translation.x > 0.) {
                let k = first + ARKIT.iter().position(|n| *n == name).unwrap();
                if weights.weights()[k] != w {
                    weights.weights_mut()[k] = w;
                }
            }
        }
    }
}

/// How far the lids follow a gaze, as the face's `eyeLook*` weights for
/// the eye on the subject's right (+X) or left: fully at 0.45 rad up or
/// down from the resting pitch (2.7 mm of lid, Rocketbox's 2.4 to 3.0 mm)
/// and at 0.6 rad across.
fn lids(gaze: Vec2, right: bool) -> [(&'static str, f32); 4] {
    let up = (gaze.y - REST_PITCH) / 0.45;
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

/// The pitch at which an eye rests: a little low, tucking the iris under
/// the upper lid with no white showing beneath it.
const REST_PITCH: f32 = -0.215;

/// Where an eye at `at` in a head placed by `head` looks, as yaw right and
/// pitch up: at the viewer when the viewer is close and in front of him,
/// else straight ahead, glancing about every second or so.
fn gaze(head: &GlobalTransform, at: Vec3, viewer: Vec3, seconds: f32, id: u64) -> Vec2 {
    let (_, rotation, _) = head.to_scale_rotation_translation();
    // Make the contact decision and saccade once in the mid-eye
    // frame. Independent cutoffs make one eye look away before the other.
    let to = rotation.inverse() * (viewer - head.transform_point(at.with_x(0.)));
    let local = to.normalize_or(Vec3::NEG_Z);
    let contact = to.length() < 12. && local.z < -(40f32.to_radians().cos());
    let (glance, size) = saccade(seconds, id);
    let g = if contact {
        // Focus through a very close camera to limit convergence. Clamp
        // the shared target before solving either eye's horizontal angle.
        let depth = (-to.z).max(0.9);
        // The scan exposes more white on the viewer's right.
        // Shift the common fixation toward that side up close, keeping
        // both optical axes convergent even at the edge of the opening.
        let centre = -0.066 * (2. - to.length()).clamp(0., 1.);
        let yaw = (local.x.atan2(-local.z) + glance.x * size * 0.2).clamp(-0.26, 0.26) + centre;
        vec2(
            (depth * yaw.tan() - at.x).atan2(depth),
            local.y.clamp(-1., 1.).asin() + glance.y * size * 0.2,
        )
    } else {
        glance * size
    };
    // The lids follow the eye up and down (see `lids`), so it may turn a
    // little further than the opening alone would allow.
    vec2(g.x.clamp(-0.4, 0.4), (g.y + REST_PITCH).clamp(-0.42, -0.02))
}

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
/// to 5.5 seconds, its timing drawn per soldier and per blink.
fn blink(seconds: f32, id: u64) -> f32 {
    let mut start = 0.;
    let mut n = id.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    loop {
        n = n
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let gap = 2.5 + 3. * ((n >> 40) as f32 / (1u64 << 24) as f32);
        if start + gap > seconds {
            break;
        }
        start += gap;
    }
    let t = seconds - start;
    // Shut in 50 ms, hold 30 ms, open in 90 ms.
    if t < 0.05 {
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
        // Centre the iris low enough to meet the lower lid in the
        // close parade view (12 mm eyeball radius).
        for gaze in [l, r] {
            let centre = look(gaze) * Vec3::NEG_Z * 0.012;
            assert!((-0.0029..-0.0023).contains(&centre.y), "{centre}");
        }
        // Behind him, or far off: ahead, give or take a glance.
        for viewer in [vec3(0., 1.6, 3.), vec3(2., 1.6, -30.)] {
            let g = gaze(&head, left, viewer, 0., 7);
            assert!(g.x.abs() < 0.07, "{g}");
        }
        // The iris never turns out of the lid opening.
        let up = gaze(&head, left, vec3(0., 3., -0.5), 0., 7);
        assert!(up.y <= 0.04, "{up}");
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
        assert!(up[0] == ("eyeLookUpLeft", 0.2 / 0.45) && up[1].1 == 0.);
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
                // A close frontal camera used to steer the image-right
                // pupil in towards the nose, past the globe centre.
                assert!(l < -0.015 && l > -0.05, "{l}");
            }
            if angle < 40. {
                let miss = (l.tan() - r.tan()) * 0.9 - 0.064;
                assert!(miss.abs() < 0.0001, "{miss}");
            }
        }
    }

    #[test]
    fn the_resting_lid_shades_the_iris_without_a_half_blink() {
        let kit = gltf::Gltf::open("assets/kit/torso.glb").unwrap();
        let node = |name: &str| kit.nodes().find(|n| n.name() == Some(name)).unwrap();
        let mesh = node("Veteran head").mesh().unwrap();
        let part = mesh.primitives().next().unwrap();
        let reader = part.reader(|_| kit.blob.as_deref());
        let [blink, _, _] = expression(mesh.weights().unwrap().len(), 0., 0.);
        for eye in ["Veteran eye L", "Veteran eye R"] {
            let centre = Vec3::from(node(eye).transform().decomposed().0);
            let (delta, _, _) = reader.read_morph_targets().next().unwrap();
            let margin = reader
                .read_positions()
                .unwrap()
                .zip(delta.unwrap())
                .filter_map(|(p, d)| {
                    let rel = Vec3::from(p) - centre;
                    (rel.x.abs() < 0.001 && rel.z < -0.011 && (0.0038..0.005).contains(&rel.y))
                        .then_some(-d[1] * blink)
                })
                .collect::<Vec<_>>();
            let drop = margin.iter().sum::<f32>() / margin.len() as f32;
            assert!((0.0015..0.002).contains(&drop), "{eye}: {drop}");
        }
    }

    #[test]
    fn the_combined_fold_only_engages_when_wincing() {
        assert_eq!(expression(2, 0., 0.), [0.; 3]);
        assert_eq!(expression(3, 1., 0.), [1., 0., 0.]);
        assert_eq!(expression(3, 1., 1.), [1.; 3]);
        assert_eq!(expression(55, 1., 1.), [1.; 3]);
        assert_eq!(expression(54, 1., 1.), [1., 1., 0.]);
        let [lid, _, fold] = expression(3, 0.5, 0.5);
        assert!(fold > 0. && fold < lid && (fold - lid * 0.5).abs() < 1e-6);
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
        for tri in indices.chunks_exact(3) {
            let z = tri.iter().map(|&i| points[i as usize][2]);
            assert!(
                z.clone().fold(f32::NEG_INFINITY, f32::max) - z.fold(f32::INFINITY, f32::min)
                    < 0.04,
                "longitudinal bridge {tri:?}"
            );
        }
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
        for share in [0., 0.25, 0.5, 0.75, 1.] {
            let rotation = Quat::from_rotation_x(-f.boots[1] * share);
            let ankle = -(rotation * crate::injury::BOOT_BALL).y;
            let boot = Transform::from_xyz(0., ankle, 0.).with_rotation(rotation);
            let [sin, cos] = super::toe_weights(&boot);
            let mut toes = 0;
            for &p in &positions {
                let [a, b] = super::toe_shapes(p, Vec3::NEG_Y, &node);
                let at = boot
                    .transform_point(node.transform_point(p + sin * a.position + cos * b.position));
                assert!(at.y > -0.003, "buried sole {at}");
                let rest = node.transform_point(p);
                if rest.z < -0.16 && rest.y < -0.065 {
                    assert!(at.y.abs() < 0.002, "floating toe {at}");
                    toes += 1;
                }
                if rest.z > 0.04 && share == 1. {
                    assert!((0.065..0.115).contains(&at.y), "heel {at}");
                }
            }
            assert!(toes > 10);
            assert_eq!(super::toe_weights(&boot.with_translation(Vec3::Y)), [0.; 2]);
        }
    }

    #[test]
    fn the_leather_cap_keeps_its_length_and_height_over_the_flat_sole() {
        use bevy::prelude::*;
        let ball = crate::injury::BOOT_BALL;
        for pitch in [0.54, 0.84] {
            let rotation = Quat::from_rotation_x(-pitch);
            let boot = Transform::from_translation(-(rotation * ball)).with_rotation(rotation);
            let [sin, cos] = super::toe_weights(&boot);
            for z in [0.017, 0.027, 0.055, 0.107] {
                let cap = vec3(0., 0.065, -z);
                let p = ball + cap;
                let [a, b] = super::toe_shapes(p, Vec3::Y, &Transform::IDENTITY);
                let posed = boot.transform_point(p + sin * a.position + cos * b.position);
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
                let [sin, cos] = super::toe_weights(&boot);
                bent = bent.max(sin.asin());
                // Only the toe box, past the ball.
                for &p in positions
                    .iter()
                    .filter(|&&p| node.transform_point(p).z < crate::injury::BOOT_BALL.z)
                {
                    let [a, b] = super::toe_shapes(p, Vec3::NEG_Y, &node);
                    let at = boot.transform_point(
                        node.transform_point(p + sin * a.position + cos * b.position),
                    );
                    assert!(
                        at.y > -0.004,
                        "{speed} m/s at {phase}: buried toe {at}, pitch {}, ball {}, bend {}",
                        f.boots[1],
                        boot.transform_point(crate::injury::BOOT_BALL).y,
                        sin.asin()
                    );
                }
            }
            // A boot's sole gives about 30 degrees at the ball.
            assert!(bent > 0.45, "{speed} m/s: the toes bend {bent} rad at most");
        }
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
