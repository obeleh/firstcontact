//! Anatomical ranges and joint measurements shared by the drawn rig
//! and the action and collapse tests.

use crate::skeleton::{self, Drivers};
use bevy::prelude::*;
use std::f32::consts::PI;

/// Fastest turn of a joint during a collapse: a limp limb falling
/// under gravity turns well within it.
pub(super) const RATE: f32 = 400. * PI / 180.;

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
/// Wrist flexion and extension, including a bracing palm.
pub(super) const WRIST_FLEX: (f32, f32) = (deg(-70.), deg(70.));
pub(super) const WRIST_DEVIATE: f32 = deg(25.);
/// Sine of the furthest an upper arm swings behind the chest.
pub(super) const SHOULDER_BACK: f32 = 0.766;
/// Sine of the furthest an upper arm crosses in front of the chest.
pub(super) const SHOULDER_ACROSS: f32 = 0.85;
pub(super) const SPINE_TWIST: f32 = deg(45.);
pub(super) const SPINE_BEND: f32 = deg(50.);
pub(super) const NECK_YAW: f32 = deg(70.);
/// Chin down, then chin up.
pub(super) const NECK_PITCH: (f32, f32) = (deg(-45.), deg(45.));
pub(super) const NECK_ROLL: f32 = deg(45.);

/// Each joint's turn relative to its parent in the live animation.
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

fn leg_swing(thigh: Vec3) -> Quat {
    Quat::from_rotation_arc(Vec3::NEG_Y, thigh)
}

fn arm_swing(side: f32, upper: Vec3) -> Quat {
    Quat::from_rotation_arc(Vec3::X * side, upper)
}

/// The rest hand's thumb side, square to its forearm.
pub(super) fn thumb_side(side: f32) -> Vec3 {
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
pub(in super::super) fn forearm_twist(
    side: f32,
    upper: Vec3,
    fore: Vec3,
    hand: Quat,
) -> Option<f32> {
    let neutral = (-upper).reject_from_normalized(fore);
    let actual = (hand * thumb_side(side)).reject_from_normalized(fore);
    if neutral.length() < 0.05 || actual.length() < 1e-3 {
        return None;
    }
    let (neutral, actual) = (neutral.normalize(), actual.normalize());
    Some(neutral.cross(actual).dot(fore).atan2(neutral.dot(actual)))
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
