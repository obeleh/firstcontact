//! Anatomical joint limits for a drawn falling body. The staged fall, the
//! Verlet chains and the hand releases each place joints by position or
//! turn, and together they can bend a knee forward, point a boot through
//! the shin or whip a limb round faster than a limp body falls. This last
//! pass reads each joint's turn relative to its parent, clamps it to what
//! a human joint allows and limits how fast it turns, then rebuilds the
//! skeleton drivers from the clamped turns. It changes only the drawn
//! skeleton, never the hit volumes.

use crate::skeleton::{self, Drivers, FOREARM, UPPER_ARM};
use bevy::prelude::*;
use std::f32::consts::PI;

/// Fastest turn of a joint once the impact has passed: a limp limb falling
/// under gravity turns well within it.
pub(super) const RATE: f32 = 400. * PI / 180.;
/// Through the impact itself a joint may turn this fast.
const IMPACT_RATE: f32 = 1500. * PI / 180.;
/// How long after the hit the impact rate holds.
pub(super) const IMPACT: f32 = 0.12;

const fn deg(d: f32) -> f32 {
    d * PI / 180.
}
pub(super) const KNEE_FLEX: f32 = deg(140.);
pub(super) const HIP_FLEX: (f32, f32) = (deg(-15.), deg(120.));
pub(super) const HIP_ABDUCT: (f32, f32) = (deg(-25.), deg(45.));
pub(super) const HIP_TURN: f32 = deg(40.);
pub(super) const ANKLE_PITCH: (f32, f32) = (deg(-45.), deg(20.));
pub(super) const ANKLE_ROLL: f32 = deg(20.);
/// The boot's turn about the shin carries the hip's turn of a straight
/// leg as well as the ankle's own.
pub(super) const ANKLE_TURN: f32 = deg(45.);
pub(super) const ELBOW_FLEX: f32 = deg(145.);
/// Pronation and supination from a thumb-up hand across the bent elbow.
pub(super) const FOREARM_TWIST: f32 = deg(80.);
/// A palm braced flat on the ground with the elbow out pronates a little
/// further, with the wrist's own turn.
pub(super) const PLANTED_TWIST: f32 = deg(100.);
/// Palm-ward flexion, then extension: a palm braced on the ground bends
/// the wrist back further than the hand can bend it on its own.
pub(super) const WRIST_FLEX: (f32, f32) = (deg(-70.), deg(85.));
pub(super) const WRIST_DEVIATE: f32 = deg(25.);
/// Sine of the furthest an upper arm swings behind the chest.
pub(super) const SHOULDER_BACK: f32 = 0.766;
/// Sine of the furthest an upper arm crosses in front of the chest.
pub(super) const SHOULDER_ACROSS: f32 = 0.85;
pub(super) const SPINE_TWIST: f32 = deg(45.);
pub(super) const SPINE_BEND: f32 = deg(50.);
pub(super) const NECK_YAW: f32 = deg(70.);
/// Chin down, then chin up.
pub(super) const NECK_PITCH: (f32, f32) = (deg(-45.), deg(75.));
pub(super) const NECK_ROLL: f32 = deg(45.);
/// The neck's pivot in the head joint's frame.
const NECK: Vec3 = vec3(0., 0.55, -0.02);

/// Each joint's turn relative to its parent: what the limits clamp and
/// the rate limit compares from frame to frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turns {
    /// The pelvis in the chest's frame.
    pub pelvis: Quat,
    /// The head in the chest's frame.
    pub head: Quat,
    /// Thigh direction in the pelvis frame, shin direction in the thigh's
    /// swing frame, boot in the shin's frame.
    pub legs: [(Vec3, Vec3, Quat); 2],
    pub arms: [Arm; 2],
}

/// An arm's turns. The upper arm's roll about its own length says which
/// way the elbow bends; it carries the forearm and hand with it, and it
/// stays defined through a straight elbow, so the forearm's twist does
/// too.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arm {
    /// Upper arm direction in the chest frame.
    pub upper: Vec3,
    /// The upper arm's roll: the way the elbow bends, about the upper arm
    /// from straight down its swing frame.
    pub roll: f32,
    /// Elbow flexion.
    pub flex: f32,
    /// The hand in the forearm's frame, where the forearm lies along
    /// X * side and a thumb-up hand's thumb side along `BEND`.
    pub hand: Quat,
}

/// The way an unrolled elbow bends, in the upper arm's swing frame.
const BEND: Vec3 = Vec3::NEG_Z;

impl Arm {
    fn forearm_frame(&self, side: f32) -> Quat {
        let along = Vec3::X * side;
        arm_swing(side, self.upper)
            * Quat::from_axis_angle(along, self.roll)
            * Quat::from_axis_angle(along.cross(BEND), self.flex)
    }
}

/// What stays fixed while the turns change: positions and lengths.
struct Frame {
    chest: Quat,
    hip_lengths: [(f32, f32); 2],
    hips: [Vec3; 2],
    /// Where the pose put the knees and ankles before any limit.
    knees: [Vec3; 2],
    ankles: [Vec3; 2],
    /// Where the held object sits from the wrist, in the hand's frame.
    grasps: [Vec3; 2],
}

fn leg_swing(thigh: Vec3) -> Quat {
    Quat::from_rotation_arc(Vec3::NEG_Y, thigh)
}

fn arm_swing(side: f32, upper: Vec3) -> Quat {
    Quat::from_rotation_arc(Vec3::X * side, upper)
}

/// The rest hand's palm normal and the direction of its forearm.
fn hand_axes(side: f32) -> (Vec3, Vec3) {
    use skeleton::*;
    let (wrist, index, pinky, middle) = if side > 0. {
        (WRIST_R, FINGER2_1_R, FINGER5_1_R, FINGER3_3_R)
    } else {
        (WRIST_L, FINGER2_1_L, FINGER5_1_L, FINGER3_3_L)
    };
    let head = |b: usize| BONES[b].head;
    let knuckles = (head(index) + head(pinky)) * 0.5 - head(wrist);
    let tip = BONES[middle].tail - head(index);
    let mut palm = (head(index) - head(wrist))
        .cross(head(pinky) - head(wrist))
        .normalize();
    if palm.dot(tip.reject_from(knuckles)) < 0. {
        palm = -palm;
    }
    let along = skeleton::forearm(side);
    (palm.reject_from_normalized(along).normalize(), along)
}

/// The rest hand's thumb side, square to its forearm.
fn thumb_side(side: f32) -> Vec3 {
    use skeleton::*;
    let (thumb, pinky) = if side > 0. {
        (FINGER1_1_R, FINGER5_1_R)
    } else {
        (FINGER1_1_L, FINGER5_1_L)
    };
    (BONES[thumb].head - BONES[pinky].head)
        .reject_from_normalized(skeleton::forearm(side))
        .normalize()
}

/// How far a hand turned `hand` is rolled about its forearm `fore` from
/// thumb-up across an elbow bent from `upper`: pronation one way,
/// supination the other. Radians; `None` when the elbow is straight.
pub(super) fn forearm_twist(side: f32, upper: Vec3, fore: Vec3, hand: Quat) -> Option<f32> {
    let neutral = (-upper).reject_from_normalized(fore);
    let actual = (hand * thumb_side(side)).reject_from_normalized(fore);
    if neutral.length() < 0.05 || actual.length() < 1e-3 {
        return None;
    }
    let (neutral, actual) = (neutral.normalize(), actual.normalize());
    Some(neutral.cross(actual).dot(fore).atan2(neutral.dot(actual)))
}

/// Rolls a hand about its forearm until the forearm twist is at most
/// `most`, keeping the wrist in place, and lowers it so the lowest
/// knuckle or fingertip sits as deep as before. A palm cannot lie flat on
/// the floor with its forearm pointing back past an elbow that lies out
/// to the side; it comes to rest tipped towards its edge instead.
pub(super) fn roll_within_twist(
    side: f32,
    shoulder: Vec3,
    held: Vec3,
    hint: Vec3,
    hand: Quat,
    most: f32,
) -> (Vec3, Quat) {
    let wrist = skeleton::wrist(side, held, hand);
    let elbow = skeleton::elbow(shoulder, wrist, hint);
    let upper = (elbow - shoulder).normalize_or(Vec3::NEG_Y);
    let fore = (wrist - elbow).normalize_or(Vec3::NEG_Y);
    let Some(twist) = forearm_twist(side, upper, fore, hand) else {
        return (held, hand);
    };
    if twist.abs() <= most {
        return (held, hand);
    }
    let roll = Quat::from_axis_angle(fore, within_twist(twist, most) - twist);
    let turned = roll * hand;
    let moved = wrist + roll * (held - wrist);
    let lowest = |hand: Quat, held: Vec3| {
        use skeleton::*;
        let bones: [usize; 4] = if side > 0. {
            [FINGER2_1_R, FINGER5_1_R, FINGER2_3_R, FINGER5_3_R]
        } else {
            [FINGER2_1_L, FINGER5_1_L, FINGER2_3_L, FINGER5_3_L]
        };
        let root = BONES[if side > 0. { WRIST_R } else { WRIST_L }].head;
        let wrist = skeleton::wrist(side, held, hand);
        bones
            .iter()
            .flat_map(|&b| [BONES[b].head, BONES[b].tail])
            .map(|p| (wrist + hand * (p - root)).y)
            .fold(f32::INFINITY, f32::min)
    };
    let drop = lowest(turned, moved) - lowest(hand, held);
    // The wrist stays clear of the ground for the sleeve.
    let drop = drop.min(wrist.y - 0.042).max(0.);
    (moved - Vec3::Y * drop, turned)
}

/// A forearm twist brought within `most`. A hand wanted further round
/// stays at the limit, and only where it is wanted nearly half a turn
/// round does it go back to neutral, reaching it at half a turn, so a
/// wanted twist passing through half a turn never swaps the hand from one
/// limit to the other.
fn within_twist(twist: f32, most: f32) -> f32 {
    let past = ((twist.abs() - deg(150.)) / deg(30.)).clamp(0., 1.);
    twist.signum() * twist.abs().min(most) * (1. - past)
}

/// The elbow the skeleton draws for arm `i` of `d`.
pub(super) fn elbow_of(d: &Drivers, i: usize) -> (Vec3, Vec3) {
    let side = [-1., 1.][i];
    let wrist = skeleton::wrist(side, d.held[i], d.hands[i]);
    (skeleton::elbow(d.shoulders[i], wrist, d.elbows[i]), wrist)
}

/// The turns of every limited joint of `d`; a straight elbow keeps the
/// upper arm's roll from `rolls`.
pub(super) fn turns(d: &Drivers, rolls: [f32; 2]) -> Turns {
    let chest = d.chest.rotation;
    let pelvis = d.pelvis * chest;
    let legs = [0, 1].map(|i| {
        let thigh = pelvis.inverse() * (d.knees[i] - d.hips[i]).normalize_or(Vec3::NEG_Y);
        let shin = pelvis.inverse() * (d.ankles[i] - d.knees[i]).normalize_or(Vec3::NEG_Y);
        let swing = leg_swing(thigh);
        let knee = Quat::from_rotation_arc(thigh, shin) * swing;
        (
            thigh,
            swing.inverse() * shin,
            knee.inverse() * pelvis.inverse() * d.feet[i],
        )
    });
    let arms = [0, 1].map(|i| {
        let side = [-1., 1.][i];
        let along = Vec3::X * side;
        let (elbow, wrist) = elbow_of(d, i);
        let upper = chest.inverse() * (elbow - d.shoulders[i]).normalize_or(along);
        let fore = chest.inverse() * (wrist - elbow).normalize_or(upper);
        let fore = arm_swing(side, upper).inverse() * fore;
        let flex = along.angle_between(fore);
        let bend = fore.reject_from_normalized(along);
        // A straight elbow keeps the roll it had.
        let roll = if bend.length() > 0.02 {
            BEND.cross(bend).dot(along).atan2(BEND.dot(bend))
        } else {
            rolls[i]
        };
        let mut arm = Arm {
            upper,
            roll,
            flex,
            hand: Quat::IDENTITY,
        };
        arm.hand = (chest * arm.forearm_frame(side)).inverse() * d.hands[i];
        arm
    });
    Turns {
        pelvis: chest.inverse() * d.pelvis * chest,
        head: chest.inverse() * d.head.rotation,
        legs,
        arms,
    }
}

fn frame(d: &Drivers) -> Frame {
    Frame {
        chest: d.chest.rotation,
        hip_lengths: [0, 1].map(|i| {
            (
                d.knees[i].distance(d.hips[i]),
                d.ankles[i].distance(d.knees[i]),
            )
        }),
        hips: d.hips,
        knees: d.knees,
        ankles: d.ankles,
        grasps: [0, 1].map(|i| {
            let (_, wrist) = elbow_of(d, i);
            d.hands[i].inverse() * (d.held[i] - wrist)
        }),
    }
}

/// Rebuilds the drivers from `t`, keeping the hips, shoulders and chest.
fn apply(d: &mut Drivers, f: &Frame, t: &Turns) {
    let chest = f.chest;
    d.pelvis = chest * t.pelvis * chest.inverse();
    let pelvis = d.pelvis * chest;
    let neck = d.head.transform_point(NECK);
    d.head.rotation = chest * t.head;
    d.head.translation = neck - d.head.rotation * NECK;
    for i in 0..2 {
        let (thigh, shin, boot) = t.legs[i];
        let (upper_len, lower_len) = f.hip_lengths[i];
        let swing = leg_swing(thigh);
        let shin_dir = swing * shin;
        d.knees[i] = d.hips[i] + pelvis * thigh * upper_len;
        d.ankles[i] = d.knees[i] + pelvis * shin_dir * lower_len;
        d.feet[i] = pelvis * Quat::from_rotation_arc(thigh, shin_dir) * swing * boot;

        let side = [-1., 1.][i];
        let arm = t.arms[i];
        let forearm = chest * arm.forearm_frame(side);
        let elbow = d.shoulders[i] + chest * arm.upper * UPPER_ARM;
        let wrist = elbow + forearm * Vec3::X * side * FOREARM;
        d.elbows[i] = elbow;
        d.hands[i] = forearm * arm.hand;
        d.held[i] = wrist + d.hands[i] * f.grasps[i];
    }
}

/// How high a knee or an ankle lying on the floor stays.
const FLOOR: f32 = 0.045;

/// A leg as its hip flexion and abduction and its knee's bend and the
/// hip's turn that carries it, in radians.
#[derive(Clone, Copy)]
struct Reach([f32; 4]);

impl Reach {
    const LO: [f32; 4] = [HIP_FLEX.0, HIP_ABDUCT.0, 0., -HIP_TURN];
    const HI: [f32; 4] = [HIP_FLEX.1, HIP_ABDUCT.1, KNEE_FLEX, HIP_TURN];

    fn of(side: f32, (thigh, shin): (Vec3, Vec3)) -> Self {
        let p = [
            (-thigh.z).atan2(-thigh.y),
            (thigh.x * side).clamp(-1., 1.).asin(),
            (-shin.y).clamp(-1., 1.).acos(),
            (shin.x * side).atan2(shin.z),
        ];
        Self(std::array::from_fn(|k| {
            p[k].clamp(Self::LO[k], Self::HI[k])
        }))
    }

    /// The thigh in the pelvis's frame and the shin in the thigh's.
    fn leg(self, side: f32) -> (Vec3, Vec3) {
        let [flex, out, bend, turn] = self.0;
        (
            vec3(
                side * out.sin(),
                -out.cos() * flex.cos(),
                -out.cos() * flex.sin(),
            ),
            vec3(
                side * bend.sin() * turn.sin(),
                -bend.cos(),
                bend.sin() * turn.cos(),
            ),
        )
    }
}

/// The hip's flexion and abduction and the knee's bend and turn of a leg
/// given as turns, in radians.
#[cfg(test)]
pub(super) fn leg_angles(side: f32, (thigh, shin, _): (Vec3, Vec3, Quat)) -> [f32; 4] {
    Reach::of(side, (thigh, shin)).0
}

/// How much faster than `RATE` a leg may turn at the hip and the knee. The
/// collapse drops a body from standing to its knees in 0.45 s and onto the
/// floor 0.12 s later; a leg held to `RATE` through that hovers off the
/// floor or sinks into it while the body lands on it.
pub(super) const LEG_RATE: f32 = 3.;

/// What turning a leg away from where it was costs, per radian squared,
/// against the square metres it misses the pose by.
const LEG_STIFFNESS: f32 = 0.02;

/// Each leg of `t` turned within its range, no further from `from` than
/// `max` times `LEG_RATE` at any joint, to put its knee and ankle nearest
/// where the pose had them. A leg the hip cannot turn that far lies down
/// rather than hovering, as a limp one does: rising above the pose or
/// sinking under the floor costs more than lying wide of it. The leg
/// follows the pose through the world rather than the body above it, so a
/// torso landing on legs already on the floor does not lift them.
fn reach(t: &Turns, f: &Frame, from: &Turns, max: f32) -> Turns {
    let mut t = *t;
    let pelvis = f.chest * t.pelvis;
    let step = max * LEG_RATE;
    let miss = |at: Vec3, to: Vec3| {
        let rise = (at.y - to.y.max(FLOOR) - 0.02).max(0.);
        let sink = (FLOOR.min(to.y) - at.y).max(0.);
        at.distance_squared(to) + 20. * (rise * rise + sink * sink)
    };
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        let (upper, lower) = f.hip_lengths[i];
        let start = Reach::of(side, (from.legs[i].0, from.legs[i].1));
        let cost = |r: Reach| {
            let (thigh, shin) = r.leg(side);
            let knee = f.hips[i] + pelvis * thigh * upper;
            let ankle = knee + pelvis * (leg_swing(thigh) * shin) * lower;
            let turned: f32 = (0..4).map(|k| (r.0[k] - start.0[k]).powi(2)).sum();
            miss(knee, f.knees[i]) + miss(ankle, f.ankles[i]) + LEG_STIFFNESS * turned
        };
        // A pattern search from where the leg was, each joint on its own.
        let (mut r, mut best) = (start, cost(start));
        let mut h = step.min(0.3);
        while h > 1e-3 {
            let mut moved = false;
            for k in 0..4 {
                for dir in [-1., 1.] {
                    let mut next = r;
                    next.0[k] = (r.0[k] + dir * h)
                        .clamp(start.0[k] - step, start.0[k] + step)
                        .clamp(Reach::LO[k], Reach::HI[k]);
                    let c = cost(next);
                    if c < best {
                        (r, best, moved) = (next, c, true);
                    }
                }
            }
            if !moved {
                h *= 0.5;
            }
        }
        (t.legs[i].0, t.legs[i].1) = r.leg(side);
    }
    t
}

/// Keeps one component of a unit vector within `[lo, hi]`, sharing the
/// rest of its length among the other two.
fn hold_component(v: Vec3, axis: usize, lo: f32, hi: f32) -> Vec3 {
    let c = v[axis].clamp(lo, hi);
    if c == v[axis] {
        return v;
    }
    let mut rest = v;
    rest[axis] = 0.;
    let scale = (1. - c * c).max(0.).sqrt() / rest.length().max(1e-6);
    let mut out = rest * scale;
    out[axis] = c;
    out
}

/// `a` within `range`, or the end of it nearer around the circle, so a
/// leg swung past one end does not jump to the other.
fn within_arc(a: f32, (lo, hi): (f32, f32)) -> f32 {
    if (lo..=hi).contains(&a) {
        return a;
    }
    let past = |end: f32| (a - end + PI).rem_euclid(2. * PI) - PI;
    if past(hi).abs() <= past(lo).abs() {
        hi
    } else {
        lo
    }
}

/// Clamps a rotation given as YXZ Euler angles.
fn clamp_euler(q: Quat, yaw: (f32, f32), pitch: (f32, f32), roll: (f32, f32)) -> Quat {
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    Quat::from_euler(
        EulerRot::YXZ,
        y.clamp(yaw.0, yaw.1),
        x.clamp(pitch.0, pitch.1),
        z.clamp(roll.0, roll.1),
    )
}

/// How far the lower back arches to take a leg swung further back than
/// the hip goes.
const ARCH: f32 = deg(30.);

/// `t` with the lower back arched as far as the legs swing back past
/// the hip's range, up to `ARCH` in all: the legs keep where they point.
fn arch(t: &Turns) -> Turns {
    let past = t
        .legs
        .map(|(thigh, _, _)| HIP_FLEX.0 - (-thigh.z).atan2(-thigh.y))
        .into_iter()
        .fold(0f32, f32::max);
    let (_, pitch, _) = t.pelvis.to_euler(EulerRot::YXZ);
    let past = past.min(ARCH + pitch);
    if past <= 0. || past.is_nan() {
        return *t;
    }
    let mut t = *t;
    let turn = Quat::from_rotation_x(past);
    t.pelvis *= turn.inverse();
    for leg in &mut t.legs {
        let (thigh, shin, boot) = *leg;
        let swing = leg_swing(thigh);
        let shin_dir = swing * shin;
        let foot = Quat::from_rotation_arc(thigh, shin_dir) * swing * boot;
        let (thigh, shin_dir, foot) = (turn * thigh, turn * shin_dir, turn * foot);
        let swing = leg_swing(thigh);
        let knee = Quat::from_rotation_arc(thigh, shin_dir) * swing;
        *leg = (thigh, swing.inverse() * shin_dir, knee.inverse() * foot);
    }
    t
}

/// A thigh direction, in the pelvis's frame, within the hip's range:
/// flexion forward, abduction outward.
fn clamp_thigh(side: f32, thigh: Vec3) -> Vec3 {
    let flex = within_arc((-thigh.z).atan2(-thigh.y), HIP_FLEX);
    let out = (thigh.x * side).clamp(-1., 1.).asin();
    let out = out.clamp(HIP_ABDUCT.0, HIP_ABDUCT.1);
    let limited = vec3(
        side * out.sin(),
        -out.cos() * flex.cos(),
        -out.cos() * flex.sin(),
    );
    if limited.angle_between(thigh) > 1e-4 {
        limited
    } else {
        thigh
    }
}

/// A shin direction, in the thigh's frame, within the knee's range: a hinge
/// that bends the shin back, turned at most `HIP_TURN` either way by the
/// hip, never forward.
fn clamp_shin(side: f32, shin: Vec3) -> Vec3 {
    let bend = Vec2::new(shin.x * side, shin.z);
    let edge = |s: f32| Vec2::new(s * HIP_TURN.sin(), HIP_TURN.cos());
    let bend = if bend.y >= bend.x.abs() / HIP_TURN.tan() {
        bend
    } else {
        let e = edge(bend.x.signum());
        e * bend.dot(e).max(0.)
    };
    let mut shin = vec3(bend.x * side, shin.y, bend.y).normalize_or(shin);
    if (-shin.y).acos() > KNEE_FLEX {
        let dir = Vec2::new(shin.x * side, shin.z).normalize_or(Vec2::Y);
        shin = vec3(
            side * dir.x * KNEE_FLEX.sin(),
            -KNEE_FLEX.cos(),
            dir.y * KNEE_FLEX.sin(),
        );
    }
    shin
}

/// `t` with every joint inside its anatomical range.
pub(super) fn clamp(t: &Turns, planted: [bool; 2]) -> Turns {
    let mut t = arch(t);
    // Spine: twist about the chest's up axis, and the bend of the rest.
    let q = t.pelvis;
    let twist = Quat::from_xyzw(0., q.y, 0., q.w).normalize();
    let bend = q * twist.inverse();
    let (axis, angle) = twist.to_axis_angle();
    let twist = Quat::from_axis_angle(axis, angle.clamp(-SPINE_TWIST, SPINE_TWIST));
    let (axis, angle) = bend.to_axis_angle();
    let bend = Quat::from_axis_angle(axis, angle.min(SPINE_BEND));
    t.pelvis = bend * twist;
    t.head = clamp_euler(
        t.head,
        (-NECK_YAW, NECK_YAW),
        NECK_PITCH,
        (-NECK_ROLL, NECK_ROLL),
    );
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        let (thigh, shin, boot) = t.legs[i];
        let thigh = clamp_thigh(side, thigh);
        let shin = clamp_shin(side, shin);
        let boot = clamp_euler(
            boot,
            (-ANKLE_TURN, ANKLE_TURN),
            ANKLE_PITCH,
            (-ANKLE_ROLL, ANKLE_ROLL),
        );
        t.legs[i] = (thigh, shin, boot);

        // Shoulder: not far behind the back, nor across the chest. The
        // hand keeps its place in the forearm's frame.
        let arm = &mut t.arms[i];
        let upper = hold_component(arm.upper, 2, -1., SHOULDER_BACK);
        let across = hold_component(upper * vec3(side, 1., 1.), 0, -SHOULDER_ACROSS, 1.);
        arm.upper = across * vec3(side, 1., 1.);
        arm.flex = arm.flex.clamp(0., ELBOW_FLEX);
        arm.hand = clamp_hand(side, arm.hand, planted[i]);
    }
    t
}

/// The hand, in the forearm's frame, turned back inside the forearm's
/// twist and the wrist's flexion and deviation. A planted palm may twist
/// further, and first turns about its own normal, flat on the ground, as
/// far as that brings it in range.
fn clamp_hand(side: f32, hand: Quat, planted: bool) -> Quat {
    let most = if planted {
        PLANTED_TWIST
    } else {
        FOREARM_TWIST
    };
    let fore = Vec3::X * side;
    let (palm, along) = hand_axes(side);
    let lateral = along.cross(palm);
    let twist = |h: Quat| {
        let actual = (h * thumb_side(side)).reject_from_normalized(fore);
        BEND.cross(actual).dot(fore).atan2(BEND.dot(actual))
    };
    let wrist = |h: Quat| {
        let u = h.inverse() * fore;
        let ahead = u.dot(along);
        (u.dot(palm).atan2(ahead), u.dot(lateral).atan2(ahead), ahead)
    };
    let overrun = |h: Quat| {
        let (flexion, deviation, _) = wrist(h);
        (twist(h).abs() - most).max(0.)
            + (flexion - flexion.clamp(WRIST_FLEX.0, WRIST_FLEX.1)).abs()
            + (deviation.abs() - WRIST_DEVIATE).max(0.)
    };
    let mut h = hand;
    if planted && overrun(h) > 0. {
        let normal = h * palm;
        let turned = |a: f32| Quat::from_axis_angle(normal, a) * h;
        if let Some(a) = (1..=60)
            .flat_map(|k| [k as f32, -(k as f32)])
            .map(|k| deg(3. * k))
            .find(|&a| overrun(turned(a)) == 0.)
        {
            h = turned(a);
        }
    }
    // The wrist's turn moves the thumb side a little: settle both twice.
    for _ in 0..2 {
        let t = twist(h);
        h = Quat::from_axis_angle(fore, within_twist(t, most) - t) * h;
        let (flexion, deviation, ahead) = wrist(h);
        let (f, dv) = (
            flexion.clamp(WRIST_FLEX.0, WRIST_FLEX.1),
            deviation.clamp(-WRIST_DEVIATE, WRIST_DEVIATE),
        );
        if f != flexion || dv != deviation || ahead <= 0. {
            let limited = (along + palm * f.tan() + lateral * dv.tan()).normalize();
            h = Quat::from_rotation_arc(h * limited, fore) * h;
        }
    }
    h
}

/// `to` turned from `from` by at most `max`, the short way round.
fn toward_angle(from: f32, to: f32, max: f32) -> f32 {
    let delta = (to - from + PI).rem_euclid(2. * PI) - PI;
    from + delta.clamp(-max, max)
}

fn toward_dir(from: Vec3, to: Vec3, max: f32) -> Vec3 {
    let angle = from.angle_between(to);
    if angle <= max || angle.is_nan() {
        return to;
    }
    Quat::IDENTITY.slerp(Quat::from_rotation_arc(from, to), max / angle) * from
}

fn toward(from: Quat, to: Quat, max: f32) -> Quat {
    let angle = from.angle_between(to);
    if angle <= max {
        return to;
    }
    from.slerp(to, max / angle)
}

/// `to` turned no further from `from` than `max` radians at any joint.
/// An arm whose palm is planted on the ground follows the body turning
/// over it: the ground holds the hand, so only its range is limited.
pub(super) fn rate_limit(from: &Turns, to: &Turns, max: f32, planted: [bool; 2]) -> Turns {
    let mut t = *to;
    t.pelvis = toward(from.pelvis, to.pelvis, max);
    t.head = toward(from.head, to.head, max);
    for (i, planted) in planted.into_iter().enumerate() {
        let (a, b) = (from.legs[i], to.legs[i]);
        t.legs[i] = (
            toward_dir(a.0, b.0, max),
            toward_dir(a.1, b.1, max),
            toward(a.2, b.2, max),
        );
        if planted {
            continue;
        }
        let (a, b) = (from.arms[i], to.arms[i]);
        t.arms[i] = Arm {
            upper: toward_dir(a.upper, b.upper, max),
            roll: toward_angle(a.roll, b.roll, max),
            flex: toward_angle(a.flex, b.flex, max),
            hand: toward(a.hand, b.hand, max),
        };
    }
    t
}

/// What a collapse remembers of its last drawn pose.
#[derive(Default)]
pub(super) struct Drawn(std::sync::Mutex<Option<(f32, Turns)>>);

impl Drawn {
    /// Clamps `d` at `elapsed` seconds after the hit and limits how far
    /// its joints turned since the last drawn frame. The first frame is
    /// drawn as the live pose left it, so a limit never pops.
    pub(super) fn limit(&self, elapsed: f32, planted: [bool; 2], d: &mut Drivers) {
        let Ok(mut last) = self.0.lock() else {
            return;
        };
        let f = frame(d);
        let rolls = last
            .as_ref()
            .map_or([0.; 2], |(_, t)| t.arms.map(|a| a.roll));
        let raw = turns(d, rolls);
        let out = match *last {
            Some((at, ref before)) if elapsed > at && elapsed - at < 0.3 => {
                let rate = if elapsed < IMPACT { IMPACT_RATE } else { RATE };
                let max = rate * (elapsed - at);
                // Clamping the turned pose again keeps it in range; turning
                // toward that once more keeps the clamp from outrunning it.
                let turned = rate_limit(before, &clamp(&raw, planted), max, planted);
                let turned = rate_limit(before, &clamp(&turned, planted), max, planted);
                reach(&turned, &f, before, max)
            }
            Some((at, before)) if elapsed <= at => before,
            Some(_) => clamp(&raw, planted),
            None => raw,
        };
        *last = Some((elapsed, out));
        apply(d, &f, &out);
    }
}
