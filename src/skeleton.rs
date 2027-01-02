//! The skinned soldier's skeleton, posed from the joints the damage volumes
//! are built from (#164). Bones keep their lengths: the arms are solved with
//! two-bone IK onto fixed upper arm and forearm lengths, and [`Figure`] uses
//! the same solver so the drawn arms and the server's capsules agree.
//!
//! The rest skeleton comes from `scripts/make-skinned-soldier.py`, which fits
//! the MakeHuman CC0 body to Figure's proportions. Joint nodes are unrotated
//! at rest, so every bone's pose rotation is a turn away from its rest pose.
//!
//! [`Figure`]: crate::injury::Figure

use bevy::math::{Mat3, Quat, Vec3, vec3};
use bevy::transform::components::Transform;

#[path = "skeleton_rest.rs"]
#[rustfmt::skip]
#[allow(clippy::approx_constant)]
mod rest;
pub use rest::*;

/// Shoulder to elbow, in metres.
pub const UPPER_ARM: f32 = 0.32;
/// Elbow to wrist, in metres.
pub const FOREARM: f32 = 0.26;
/// The origin of the chest, head and arms frames at rest.
pub const PELVIS: Vec3 = Vec3::new(0., 0.855, 0.);

/// Left then right.
const SIDES: [f32; 2] = [-1., 1.];

struct Arm {
    clavicle: usize,
    upper: [usize; 2],
    lower: [usize; 2],
    wrist: usize,
    /// Thumb first; three joints each.
    fingers: [[usize; 3]; 5],
}

struct Leg {
    upper: [usize; 2],
    lower: [usize; 2],
    foot: usize,
}

const ARMS: [Arm; 2] = [
    Arm {
        clavicle: CLAVICLE_L,
        upper: [UPPERARM01_L, UPPERARM02_L],
        lower: [LOWERARM01_L, LOWERARM02_L],
        wrist: WRIST_L,
        fingers: [
            [FINGER1_1_L, FINGER1_2_L, FINGER1_3_L],
            [FINGER2_1_L, FINGER2_2_L, FINGER2_3_L],
            [FINGER3_1_L, FINGER3_2_L, FINGER3_3_L],
            [FINGER4_1_L, FINGER4_2_L, FINGER4_3_L],
            [FINGER5_1_L, FINGER5_2_L, FINGER5_3_L],
        ],
    },
    Arm {
        clavicle: CLAVICLE_R,
        upper: [UPPERARM01_R, UPPERARM02_R],
        lower: [LOWERARM01_R, LOWERARM02_R],
        wrist: WRIST_R,
        fingers: [
            [FINGER1_1_R, FINGER1_2_R, FINGER1_3_R],
            [FINGER2_1_R, FINGER2_2_R, FINGER2_3_R],
            [FINGER3_1_R, FINGER3_2_R, FINGER3_3_R],
            [FINGER4_1_R, FINGER4_2_R, FINGER4_3_R],
            [FINGER5_1_R, FINGER5_2_R, FINGER5_3_R],
        ],
    },
];

const LEGS: [Leg; 2] = [
    Leg {
        upper: [UPPERLEG01_L, UPPERLEG02_L],
        lower: [LOWERLEG01_L, LOWERLEG02_L],
        foot: FOOT_L,
    },
    Leg {
        upper: [UPPERLEG01_R, UPPERLEG02_R],
        lower: [LOWERLEG01_R, LOWERLEG02_R],
        foot: FOOT_R,
    },
];

fn head(bone: usize) -> Vec3 {
    BONES[bone].head
}

/// A rotation whose Y axis runs along `dir` and whose X axis is `hinge`,
/// made square to `dir`.
fn frame(dir: Vec3, hinge: Vec3) -> Quat {
    let y = dir.normalize();
    let x = hinge.reject_from_normalized(y).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)))
}

/// Turns a bone from its rest direction and hinge onto a posed pair.
fn aim(rest_dir: Vec3, rest_hinge: Vec3, dir: Vec3, hinge: Vec3) -> Quat {
    frame(dir, hinge) * frame(rest_dir, rest_hinge).inverse()
}

/// The part of `q` that turns about `axis`.
fn twist(q: Quat, axis: Vec3) -> Quat {
    let along = axis * Vec3::new(q.x, q.y, q.z).dot(axis);
    let t = Quat::from_xyzw(along.x, along.y, along.z, q.w);
    if t.length_squared() < 1e-9 {
        Quat::IDENTITY
    } else {
        t.normalize()
    }
}

/// The elbow of an arm of fixed length reaching from `shoulder` to `wrist`,
/// bent towards `hint`. Beyond reach the arm straightens towards the wrist.
pub fn elbow(shoulder: Vec3, wrist: Vec3, hint: Vec3) -> Vec3 {
    let (a, b) = (UPPER_ARM, FOREARM);
    let to = wrist - shoulder;
    let dir = to.normalize_or(Vec3::NEG_Y);
    let d = to.length().clamp((a - b).abs() + 1e-4, a + b - 1e-4);
    let along = (a * a - b * b + d * d) / (2. * d);
    let out = (a * a - along * along).max(0.).sqrt();
    let pole = (hint - shoulder)
        .reject_from_normalized(dir)
        .normalize_or(dir.any_orthonormal_vector());
    shoulder + dir * along + pole * out
}

/// The back of the hand to the palm, and wrist to knuckles, at rest.
fn hand_axes(i: usize) -> (Vec3, Vec3) {
    let arm = &ARMS[i];
    let wrist = head(arm.wrist);
    let index = head(arm.fingers[1][0]);
    let pinky = head(arm.fingers[4][0]);
    let knuckles = (index + pinky) * 0.5 - wrist;
    // The rest fingers curl slightly towards the palm.
    let tip = BONES[arm.fingers[2][2]].tail - head(arm.fingers[2][0]);
    let mut palm = (index - wrist).cross(pinky - wrist).normalize();
    if palm.dot(tip.reject_from(knuckles)) < 0. {
        palm = -palm;
    }
    (palm, knuckles.normalize())
}

/// Where the held object sits in the closed hand, from the wrist at rest.
fn grasp(i: usize) -> Vec3 {
    let arm = &ARMS[i];
    let wrist = head(arm.wrist);
    let knuckles = arm.fingers[1..].iter().map(|f| head(f[0])).sum::<Vec3>() / 4.;
    let (palm, _) = hand_axes(i);
    wrist.lerp(knuckles, 0.62) + palm * 0.028 - wrist
}

/// How each hand holds the rifle, as a turn from rest in the `Joint::Arms`
/// frame: the firing hand wrapped round the pistol grip, the support hand
/// under the handguard.
pub fn grip_rotation(side: f32) -> Quat {
    if side > 0. {
        hand_turn(
            side,
            vec3(-0.625, -0.195, 0.756),
            vec3(-0.754, 0.403, -0.519),
        )
    } else {
        // Rotate the support palm ~18 deg around the lower-left quadrant of
        // the handguard so it cups the barrel instead of forming a flat shelf.
        hand_turn(
            side,
            vec3(0.28, 0.93, 0.23).normalize(),
            vec3(0.81, 0.34, -0.48).normalize(),
        )
    }
}

/// The turn from rest that faces a hand's palm along `palm` with its
/// knuckles, seen from the wrist, along `knuckles`.
pub fn hand_turn(side: f32, palm: Vec3, knuckles: Vec3) -> Quat {
    let (rest_palm, rest_knuckles) = hand_axes(usize::from(side > 0.));
    aim(rest_knuckles, rest_palm, knuckles, palm)
}

/// The rest forearm, elbow to wrist, as a unit vector.
pub fn forearm(side: f32) -> Vec3 {
    let arm = &ARMS[usize::from(side > 0.)];
    (head(arm.wrist) - head(arm.lower[0])).normalize()
}

/// Index to little finger knuckle at rest, as a unit vector: the axis a
/// closed hand wraps round.
pub fn finger_stack(side: f32) -> Vec3 {
    let arm = &ARMS[usize::from(side > 0.)];
    (head(arm.fingers[4][0]) - head(arm.fingers[1][0])).normalize()
}

/// The wrist of a hand turned by `rotation` that holds an object at `held`.
pub fn wrist(side: f32, held: Vec3, rotation: Quat) -> Vec3 {
    held - rotation * grasp(usize::from(side > 0.))
}

/// What the skeleton follows, in the soldier frame: metres from the feet,
/// facing -Z.
#[derive(Clone, Copy, Debug)]
pub struct Drivers {
    pub chest: Transform,
    /// The stride's pelvis turn and tilt in the soldier frame, on top of
    /// the chest's.
    pub pelvis: Quat,
    pub head: Transform,
    pub arms: Transform,
    /// Left then right.
    pub hips: [Vec3; 2],
    pub knees: [Vec3; 2],
    pub ankles: [Vec3; 2],
    /// Each boot's turn from its rest.
    pub feet: [Quat; 2],
    pub shoulders: [Vec3; 2],
    /// Which way each elbow points; the solver keeps the arm's length.
    pub elbows: [Vec3; 2],
    /// The centre of each grasp and each hand's turn from rest.
    pub held: [Vec3; 2],
    pub hands: [Quat; 2],
    /// How far each finger closes, thumb first, from 0 open to 1.
    pub fingers: [[f32; 5]; 2],
    /// Orientation of the receiver while the firing hand holds it.
    pub rifle: Option<Quat>,
}

/// A rifle hold: the firing index lies along the receiver above the guard.
pub const RIFLE_FINGERS: [[f32; 5]; 2] =
    [[1.0, 0.20, 0.36, 0.42, 0.40], [0.51, 0., 0.35, 0.41, 0.38]];

/// How much of the pelvis's turn on top of the chest's a waist bone takes.
/// The pelvis swings and tilts with the stride and the lower spine takes
/// half of it back, so the chest stays square to the rifle. Its roll goes
/// higher: the belt and seat drop with the swing hip all the way up to the
/// small of the back.
pub fn waist(pelvis: Quat, bone: usize) -> Quat {
    let (share, roll_share) = match bone {
        ROOT => (1., 1.),
        SPINE05 => (0.8, 1.),
        SPINE03 => (0.5, 0.8),
        _ => (0., 0.),
    };
    let roll = Quat::from_rotation_z(2. * pelvis.z.atan2(pelvis.w));
    let rest = pelvis * roll.inverse();
    Quat::IDENTITY.slerp(rest, share) * Quat::IDENTITY.slerp(roll, roll_share)
}

/// Each bone's pose in the soldier frame.
pub fn solve(d: &Drivers) -> [Transform; BONES.len()] {
    let mut out = [Transform::IDENTITY; BONES.len()];
    let on = |frame: &Transform, bone: usize| {
        Transform::from_translation(frame.transform_point(head(bone) - PELVIS))
            .with_rotation(frame.rotation)
    };
    out[SPINE01] = on(&d.chest, SPINE01);
    for bone in [ROOT, SPINE05, SPINE03] {
        let mut frame = d.chest;
        frame.rotation = waist(d.pelvis, bone) * d.chest.rotation;
        out[bone] = on(&frame, bone);
    }
    out[HEAD] = on(&d.head, HEAD);
    // The neck twists half way to the head and points at it, wherever the
    // head has gone, so the skin between them never tears.
    let neck = on(&d.chest, NECK01);
    let half = d.chest.rotation.slerp(d.head.rotation, 0.5);
    let along = half * (head(HEAD) - head(NECK01));
    let reach = out[HEAD].translation - neck.translation;
    let swing = Quat::from_rotation_arc(along.normalize(), reach.normalize_or(along.normalize()));
    out[NECK01] = neck.with_rotation(swing * half);

    for (i, side) in SIDES.into_iter().enumerate() {
        let leg = &LEGS[i];
        let (hip, knee, ankle) = (d.hips[i], d.knees[i], d.ankles[i]);
        let rest_thigh = head(leg.lower[0]) - head(leg.upper[0]);
        let rest_shin = head(leg.foot) - head(leg.lower[0]);
        let knee_hinge = |thigh: Vec3, shin: Vec3, side: Vec3| {
            let bend = thigh
                .normalize_or(Vec3::NEG_Y)
                .cross(shin.normalize_or(Vec3::NEG_Y));
            (bend + side * 0.05).normalize()
        };
        let rest_hinge = knee_hinge(rest_thigh, rest_shin, Vec3::NEG_X);
        let hinge = knee_hinge(knee - hip, ankle - knee, d.chest.rotation * Vec3::NEG_X);
        let thigh = aim(rest_thigh, rest_hinge, knee - hip, hinge);
        let shin = aim(rest_shin, rest_hinge, ankle - knee, hinge);
        out[leg.upper[0]] = Transform::from_translation(hip).with_rotation(thigh);
        out[leg.upper[1]] =
            Transform::from_translation(hip + thigh * (head(leg.upper[1]) - head(leg.upper[0])))
                .with_rotation(thigh);
        out[leg.lower[0]] = Transform::from_translation(knee).with_rotation(shin);
        out[leg.lower[1]] =
            Transform::from_translation(knee + shin * (head(leg.lower[1]) - head(leg.lower[0])))
                .with_rotation(shin);
        out[leg.foot] = Transform::from_translation(ankle).with_rotation(d.feet[i]);

        let arm = &ARMS[i];
        let shoulder = d.shoulders[i];
        let clavicle = on(&d.chest, arm.clavicle);
        let rest_reach = head(arm.upper[0]) - head(arm.clavicle);
        let reach = d.chest.rotation.inverse() * (shoulder - clavicle.translation);
        out[arm.clavicle] = clavicle.with_rotation(
            d.chest.rotation
                * Quat::from_rotation_arc(
                    rest_reach.normalize(),
                    reach.normalize_or(rest_reach.normalize()),
                ),
        );

        let wrist_at = wrist(side, d.held[i], d.hands[i]);
        let elbow_at = elbow(shoulder, wrist_at, d.elbows[i]);
        let rest_upper = head(arm.lower[0]) - head(arm.upper[0]);
        let rest_fore = head(arm.wrist) - head(arm.lower[0]);
        let rest_hinge = rest_upper.cross(rest_fore).normalize();
        let fallback = d.arms.rotation * rest_hinge;
        let (u, f) = (
            elbow_at - shoulder,
            (wrist_at - elbow_at).normalize_or(fallback),
        );
        let hinge = (u.normalize().cross(f) + fallback * 0.05).normalize();
        let upper = aim(rest_upper, rest_hinge, u, hinge);
        let fore = aim(rest_fore, rest_hinge, f, hinge);
        out[arm.upper[0]] = Transform::from_translation(shoulder).with_rotation(upper);
        out[arm.upper[1]] = Transform::from_translation(
            shoulder + upper * (head(arm.upper[1]) - head(arm.upper[0])),
        )
        .with_rotation(upper);
        // The support palm turns up by over 120 degrees. Sharing that
        // twist across both sleeve bones keeps their weighted blend from
        // collapsing the cuff. Joint centres and grip remain fixed.
        let turn = twist(fore.inverse() * d.hands[i], rest_fore.normalize());
        let share = if i == 0 { 0.21 } else { 0. };
        out[arm.lower[0]] = Transform::from_translation(elbow_at)
            .with_rotation(fore * Quat::IDENTITY.slerp(turn, share));
        out[arm.lower[1]] = Transform::from_translation(
            elbow_at + fore * (head(arm.lower[1]) - head(arm.lower[0])),
        )
        .with_rotation(fore * Quat::IDENTITY.slerp(turn, if i == 0 { 0.79 } else { 0.72 }));
        let wrist_pose = elbow_at + fore * rest_fore;
        out[arm.wrist] = Transform::from_translation(wrist_pose).with_rotation(d.hands[i]);

        let (palm, knuckles) = hand_axes(i);
        // Fade the arch of the palm as the support hand leaves the
        // fore-end. Keep the knuckle corrections in the weapon frame.
        let guard = d.rifle.map_or(0., |rifle| {
            let reach = (rifle.inverse() * (d.held[1] - d.held[0])).z;
            ((reach - 0.145) / 0.04).clamp(0., 1.)
        });
        for (f, joints) in arm.fingers.iter().enumerate() {
            let curl = d.fingers[i][f];
            let dir = BONES[joints[2]].tail - head(joints[0]);
            let mut axis = dir.cross(palm).normalize();
            if f == 0 {
                // The thumb opposes: it swings across the palm as it closes.
                let roll = if axis.dot(knuckles) > 0. {
                    knuckles
                } else {
                    -knuckles
                };
                axis = (axis + roll * 1.4).normalize();
            }
            // The thumb closes less and mostly at its base.
            let bends = if f == 0 {
                [0.35, 0.45, 0.5]
            } else {
                [1.25, 1.45, 0.95]
            };
            let mut rot = d.hands[i];
            let mut at = wrist_pose + d.hands[i] * (head(joints[0]) - head(arm.wrist));
            if let Some(rifle) = d.rifle {
                if i == 0 {
                    // Roll the heel of the thumb high up the near wall, the
                    // first two metacarpals cupped under the lower quadrant.
                    let cup = [
                        vec3(-0.008, 0.017, -0.004),
                        vec3(0.005, -0.021, 0.),
                        vec3(-0.002, -0.015, 0.),
                        vec3(-0.004, -0.008, 0.),
                        vec3(-0.007, -0.005, 0.),
                    ];
                    at += rifle * cup[f] * guard;
                } else if f == 1 {
                    // Separate the firing index knuckle 9 mm above the curled
                    // middle finger on the receiver-facing plane.
                    at += rifle * vec3(0.008, 0.009, -0.002);
                }
            }
            for (j, &bone) in joints.iter().enumerate() {
                rot *= Quat::from_axis_angle(axis, bends[j] * curl);
                let next = if j < 2 {
                    head(joints[j + 1])
                } else {
                    BONES[bone].tail
                };
                // Index along the receiver above the guard. Counter the
                // rest curl of each phalanx, retaining a soft distal bend.
                if i == 1
                    && f == 1
                    && let Some(rifle) = d.rifle
                {
                    let along = rifle
                        * vec3([0.21, -0.02, -0.06][j], [0.46, 0.01, -0.05][j], -1.).normalize();
                    let rest = d.hands[i] * (next - head(bone)).normalize();
                    rot = Quat::from_rotation_arc(rest, along) * d.hands[i];
                }
                // Lay the thumb diagonally up the near flank of the handguard.
                // Keep the base on the glove and wrap toward the upper rail.
                if i == 0
                    && f == 0
                    && let Some(rifle) = d.rifle
                {
                    let along = rifle
                        * vec3([-0.04, 0.08, 0.19][j], [1.48, 0.96, 0.44][j], -1.).normalize();
                    let rest = d.hands[i] * (next - head(bone)).normalize();
                    let laid = Quat::from_rotation_arc(rest, along) * d.hands[i];
                    rot = rot.slerp(laid, guard);
                }
                out[bone] = Transform::from_translation(at).with_rotation(rot);
                at += rot * (next - head(bone));
            }
        }
    }
    out
}

/// Each bone's transform relative to its parent, for a scene that keeps the
/// skeleton's hierarchy under an unposed root.
pub fn local(global: &[Transform; BONES.len()]) -> [Transform; BONES.len()] {
    let mut out = *global;
    for (i, bone) in BONES.iter().enumerate() {
        if let Some(p) = bone.parent {
            let parent = global[p];
            let inv = parent.rotation.inverse();
            out[i] =
                Transform::from_translation(inv * (global[i].translation - parent.translation))
                    .with_rotation(inv * global[i].rotation);
        }
    }
    out
}

/// The skeleton at rest, for checks.
pub fn rest_drivers() -> Drivers {
    let at = |bone: usize| head(bone);
    Drivers {
        chest: Transform::from_translation(PELVIS),
        pelvis: Quat::IDENTITY,
        head: Transform::from_translation(PELVIS),
        arms: Transform::from_translation(PELVIS),
        hips: [at(UPPERLEG01_L), at(UPPERLEG01_R)],
        knees: [at(LOWERLEG01_L), at(LOWERLEG01_R)],
        ankles: [at(FOOT_L), at(FOOT_R)],
        feet: [Quat::IDENTITY; 2],
        shoulders: [at(UPPERARM01_L), at(UPPERARM01_R)],
        elbows: [at(LOWERARM01_L), at(LOWERARM01_R)],
        held: [0, 1].map(|i| head(ARMS[i].wrist) + grasp(i)),
        hands: [Quat::IDENTITY; 2],
        fingers: [[0.; 5]; 2],
        rifle: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cuff_takes_most_of_the_roll_before_the_wrist() {
        let mut d = rest_drivers();
        let roll = Quat::from_axis_angle(forearm(-1.), 1.);
        d.hands[0] = roll;
        d.held[0] = head(WRIST_L) + roll * grasp(0);
        let bones = solve(&d);
        let remaining = bones[LOWERARM02_L].rotation.angle_between(roll);
        assert!((0.2..0.23).contains(&remaining), "{remaining} rad");
    }

    #[test]
    fn the_thumb_releases_gradually_as_the_hand_leaves_the_guard() {
        let mut d = rest_drivers();
        d.rifle = Some(Quat::IDENTITY);
        let mut thumb = |reach| {
            d.held[0].z = d.held[1].z - reach;
            solve(&d)[FINGER1_1_L].rotation
        };
        let start = thumb(0.19);
        let mut last = start;
        for mm in (140..190).rev() {
            let at = thumb(mm as f32 * 0.001);
            assert!(last.angle_between(at) < 0.08);
            last = at;
        }
        assert!(start.angle_between(last) > 0.2);
    }

    #[test]
    fn the_rest_pose_solves_to_the_rest_skeleton() {
        let posed = solve(&rest_drivers());
        for (i, bone) in BONES.iter().enumerate() {
            assert!(
                posed[i].translation.distance(bone.head) < 2e-3,
                "{} at {:?}, rest {:?}",
                bone.name,
                posed[i].translation,
                bone.head
            );
            assert!(
                posed[i].rotation.angle_between(Quat::IDENTITY) < 0.02,
                "{} turned {}",
                bone.name,
                posed[i].rotation.angle_between(Quat::IDENTITY)
            );
        }
    }

    #[test]
    fn the_arm_bones_keep_their_lengths() {
        let rest = rest_drivers();
        for (i, side) in SIDES.into_iter().enumerate() {
            for reach in [0.2, 0.35, 0.5, 0.7] {
                let mut d = rest;
                d.held[i] = rest.shoulders[i] + vec3(side * 0.1, -0.2, -reach);
                let posed = solve(&d);
                let arm = &ARMS[i];
                let (s, e, w) = (
                    posed[arm.upper[0]].translation,
                    posed[arm.lower[0]].translation,
                    posed[arm.wrist].translation,
                );
                assert!((s.distance(e) - UPPER_ARM).abs() < 1e-4);
                assert!((e.distance(w) - FOREARM).abs() < 1e-4);
            }
        }
    }
}
