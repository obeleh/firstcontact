//! Death physics and non-lethal stagger for drawn soldiers.
#[path = "ragdoll.rs"]
mod ragdoll;
pub use ragdoll::{Collapse, collapsed_rig};
pub(super) use ragdoll::{History, dressed};

#[path = "kit_joint_limits.rs"]
pub(super) mod limits;

use crate::injury::{Figure, Limb, Region};
#[cfg(test)]
use crate::{
    injury::{Rig, shoulder},
    sim::STAND_HEIGHT,
};
use bevy::prelude::*;

/// `FC_PARADE_FALL=<region>,<degrees>`: the region and the side a parade
/// soldier's fatal bullet comes from, in degrees left of the way they face
/// (0 from the front, 180 from behind, 90 from their left), for pictures of
/// directional deaths. Returns the region and the bullet's world direction.
fn parade_fall(yaw: f32) -> Option<(Region, Vec3)> {
    let spec = std::env::var("FC_PARADE_FALL").ok()?;
    let mut parts = spec.split(',');
    let region = match parts.next()?.trim() {
        "head" => Region::Head,
        "arm" => Region::UpperArm,
        "leg" => Region::Thigh,
        "gut" => Region::Abdomen,
        _ => Region::Chest,
    };
    let from: f32 = parts
        .next()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0.);
    let towards = Quat::from_rotation_y(yaw + from.to_radians()) * Vec3::Z;
    Some((region, towards))
}
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How far a standing soldier's stagger step reaches when a full-weight
/// bullet knocks the body off balance.
const STAGGER_STEP: f32 = 0.2;
/// How far, in radians, a full-weight hit tips the trunk over the hips
/// from upright, the flinch's own lean included: a hit from the front or
/// behind, then one from the side, which the spine gives to further.
const STAGGER_TILT: [f32; 2] = [0.19, 0.225];
/// How far, in radians, the head tips back past the trunk on a hit from
/// the front.
const STAGGER_HEAD: f32 = 0.14;

/// A non-lethal hit pushes the body the way the bullet travelled. The
/// weight goes over the struck side and that foot takes a quick step to
/// catch it, then the soldier steps back into place, all inside the flinch.
/// It runs on top of [`FlinchState::apply`]'s turn of the upper body. Leg
/// hits buckle the knee instead, and a soldier lying down has nothing to
/// step with. Only the drawn pose moves; the hit volumes do not.
///
/// [`FlinchState::apply`]: crate::client::wounds::FlinchState::apply
pub(in crate::client) fn stagger(
    flinch: &crate::client::wounds::FlinchState,
    root: &Transform,
    f: &mut Figure,
) {
    use crate::client::wounds::FLINCH_DURATION;
    let weight = match flinch.region {
        Region::Thigh | Region::Shin => return,
        Region::Head => 0.5,
        Region::UpperArm | Region::Forearm => 0.6,
        Region::Chest | Region::Abdomen | Region::Pelvis => 1.,
    } * (1. - f.prone);
    let u = flinch.elapsed / FLINCH_DURATION;
    let inverse = root.rotation.inverse();
    let push = (inverse * flinch.dir).with_y(0.).normalize_or_zero();
    if weight <= 0. || !(0. ..1.).contains(&u) || push == Vec3::ZERO {
        return;
    }
    let struck = inverse * (flinch.point - root.translation) - f.chest.translation;
    // Sideways the foot on the side the body goes steps; otherwise the
    // struck side's foot, whose shoulder the bullet turned.
    let i = if push.x.abs() > 0.5 {
        usize::from(push.x > 0.)
    } else {
        usize::from(struck.x >= 0.)
    };
    // Out over the first third of the flinch, about 0.15 s, and back over
    // its last.
    let (out, back) = ((u - 0.04) / 0.36, (u - 0.58) / 0.42);
    let step = ease(out) * (1. - ease(back));
    let arc = |t: f32| (std::f32::consts::PI * t.clamp(0., 1.)).sin();
    let lift = 0.045 * arc(out).max(arc(back)) * weight;
    let reach = STAGGER_STEP * weight * step;
    // The hips ride over towards the new base and sink into the catch.
    let shift = push * (0.04 * weight * step + 0.35 * reach) - Vec3::Y * 0.025 * weight * step;
    f.chest.translation += shift;
    f.arms.translation += shift;
    // The bullet moves the shoulders before the feet can: the trunk tips
    // over the hips the way it went at the jolt and stays there through the
    // step, so the sternum trails a hit from the front and a hit from the
    // side rolls the shoulder line away from it. Top up the flinch's lean.
    let mut flinched = *f;
    flinch.apply(root, &mut flinched);
    let lean =
        (flinched.chest.rotation * f.chest.rotation.inverse() * Vec3::Y).angle_between(Vec3::Y);
    let hold = ease(u / 0.18) * (1. - ease(back));
    // A ready stance leans into the rifle. Knocked back, the trunk first
    // undoes that lean, so the tilt is measured from the vertical and the
    // shoulders end up behind the belt rather than over it.
    let up = f.chest.rotation * Vec3::Y;
    let stood = up.dot(push).atan2(up.y) - lean;
    let tilt =
        (STAGGER_TILT[0].lerp(STAGGER_TILT[1], push.x.abs()) + (-stood).max(0.)) * weight * hold;
    let bend = Quat::from_axis_angle(Vec3::Y.cross(push).normalize(), (tilt - lean).max(0.));
    // The head trails the trunk going back, chin up.
    f.look += STAGGER_HEAD * push.z.max(0.) * weight * hold;
    let pelvis = f.chest.translation;
    f.chest.rotation = bend * f.chest.rotation;
    f.arms.translation = pelvis + bend * (f.arms.translation - pelvis);
    f.arms.rotation = bend * f.arms.rotation;
    for leg in 0..2 {
        let hip = f.thighs[leg].at.translation + shift;
        let mut ankle = f.shins[leg].end();
        if leg == i {
            ankle += push * reach + Vec3::Y * lift;
        }
        let (upper, lower) = (f.thighs[leg].length, f.shins[leg].length);
        let ankle = hip + (ankle - hip).clamp_length_max(upper + lower - 0.01);
        let knee = crate::injury::knee(hip, ankle, upper, Vec3::NEG_Z);
        f.thighs[leg] = Limb::between(hip, knee);
        f.shins[leg] = Limb::between(knee, ankle);
    }
}

#[cfg(any())]
#[rustfmt::skip]
mod staged {
const COM_LENGTH: f32 = 0.95;
const GRAVITY: f32 = 9.81;
/// How far through the fall the legs go limp.
const LIMP_FROM: f32 = 0.8;
/// How far through the fall the knees reach the ground, and how long the
/// hips and then the chest take to follow them down.
const KNEES_DOWN: f32 = 0.45;
const LANDING: f32 = 0.6;
/// How long after the knees reach the ground the hips start down.
const HIPS_FALL: f32 = 0.12;
/// How high a fallen soldier's pelvis rests.
const HIPS_REST: f32 = 0.13;
/// How high the shoulder joints of a body lying on the ground stay.
const SHOULDER_FLOOR: f32 = 0.07;
/// How high the lower shoulder joint of a body lying on its side stays.
const SHOULDER_SIDE: f32 = 0.09;
/// The spine's rise from the floor while a falling torso is on its hands.
const HELD_SPINE: f32 = 0.75;
/// How far a limp arm stays from the spine, and the height of the back
/// above the spine line over which an arm may lie across it.
const TORSO_CLEAR: f32 = 0.25;
const TORSO_BACK: f32 = 0.11;

/// Knee and ankle of each leg, then elbow and hand of each arm.
type Chain = [[[Vec3; 2]; 2]; 2];

/// Every joint of a chain.
fn joints(chain: &Chain) -> impl Iterator<Item = Vec3> + '_ {
    chain.iter().flatten().flatten().copied()
}

/// How strongly the limbs' motors hold the staged pose when the chains take
/// over from a fall whose fastest joint moves at `speed` m/s: a fast fall
/// keeps some tone, a slow one hands over nearly limp (Overgrowth's
/// `SetActiveRagdollFallPose`: `min(0.8, speed * 0.1)`).
fn motor_strength(speed: f32) -> f32 {
    (speed * 0.1).min(0.8)
}

/// How quickly a motor at full strength closes the gap to its target, per
/// second, and how long the motors take to fade to nothing (Overgrowth's
/// `GoLimp`).
const MOTOR_RATE: f32 = 40.;
const GO_LIMP: f32 = 1.;
/// When the last give after landing starts at the head, shoulders and
/// hips, and how long each takes, in seconds after the fatal hit.
const SETTLE_HEAD: f32 = 1.25;
const SETTLE_SHOULDERS: f32 = 1.4;
const SETTLE_HIPS: f32 = 1.55;
const SETTLE_TIME: f32 = 0.85;
/// How high the middle joint and the end of a leg, then an arm, rest.
const FLOORS: [[f32; 2]; 2] = [[0.055, 0.065], [0.05, 0.04]];
/// How far the loaded leg of a body lying face down or on its side falls
/// open at the hip from the line of the body, and how far its knee stays
/// bent in the floor plane, in radians.
const LEG_OPEN: f32 = 0.38;
const LEG_FOLD: f32 = 0.44;
/// The same for the other leg of a body face down, which followed the line
/// of the body and lay parallel to it.
const FAR_LEG_OPEN: f32 = 0.3;
const FAR_LEG_FOLD: f32 = 0.5;
/// How far above the floor a falling shin kicks up off the knee's landing,
/// in radians, and how long it takes to fall back, in seconds.
const SHIN_KICK: f32 = 0.2;
const SHIN_FALL: f32 = 0.3;
/// How long the lower palm of a body going over onto its side braces, and
/// how long it takes to let go.
const PALM_HOLD: f32 = 0.15;
const PALM_LET_GO: f32 = 0.15;
/// How high the released palm lifts before it turns, and how long after it
/// starts up it turns onto its outer edge.
const PALM_LIFT: f32 = 0.025;
/// How far the released palm slides out from under the body.
const PALM_SLIDE: f32 = 0.05;
const PALM_EDGE_LAG: f32 = 0.12;
/// How long after the near palm lands the far one follows it down, in
/// seconds.
const FAR_HAND_LAG: f32 = 0.12;
/// When, in seconds after the hit, and over how long the upper shoulder of
/// a body lying on its side slumps, how far it drops, and how far, in
/// radians, the upper arm turns off the chest about the line to the wrist.
const SHOULDER_SLUMP: (f32, f32) = (0.75, 0.45);
const SHOULDER_DROP: f32 = 0.07;
const ARM_OUT: f32 = 0.26;
/// A hand this low has its palm on the ground.
const PALM_DOWN: f32 = 0.07;

#[derive(Default, Clone, Copy)]
struct Limp {
    last: Option<Chain>,
    chain: Option<(Chain, Chain)>,
    weight: f32,
    /// Where and when each palm met the ground, in the frame the body
    /// falls in.
    palms: [Option<(Vec3, f32)>; 2],
    /// When the chains took over from the staged fall, and how strongly
    /// their motors then held the staged pose.
    handoff: Option<(f32, f32)>,
}

// A collapsing figure. The parameterised fall ranges 0..1; angular motion uses a
// pendulum driven by gravity, the shot region picks the direction of roll and the
// amount of initial angular velocity, and residual walking velocity carries into a
// short ground slide.
pub struct Collapse {
    start_height: f32,
    elevation: f32,
    support_lift: f32,
    vertical_speed: f32,
    ground_normal: Vec3,
    grounded: bool,
    pub fall: f32,
    pub fall_vel: f32,
    pub roll: f32,
    pub roll_vel: f32,
    pub slide: Vec3,
    pub slide_vel: Vec3,
    pub pitch_hint: f32,
    /// Asymmetric final resting roll (lying on side/back so death never looks prone, #133).
    pub rest_roll: f32,
    /// Asymmetric yaw twist off the original firing axis at rest.
    pub rest_yaw_twist: f32,
    /// Asymmetric torso lean at rest.
    pub rest_lean: f32,
    /// Brief pre-fall stagger/flinch on non-head hits.
    pub flinch_left: f32,
    /// Initial directional snap pitch (positive = snap back, negative = pitch forward).
    pub impact_pitch: f32,
    /// Signed lateral component of the impact in the live stance.
    lateral: f32,
    elapsed: f32,
    run: f32,
    stride: f32,
    gait: Vec3,
    pub region: Option<Region>,
    /// The legs once they go limp on the ground.
    limp: Limp,
    /// When the knees reached the ground.
    knees_down: Option<f32>,
    /// Falling backwards onto the seat and then the back, rather than
    /// forwards onto the knees and hands.
    supine: bool,
    /// Struck from the side: the body ends on that side, not face down.
    broadside: bool,
    /// Seconds since the hit on the wall clock; `elapsed` runs faster
    /// through a broadside fall.
    clock: f32,
    /// The last drawn joint turns, which the next may not outrun.
    drawn: limits::Drawn,
}

/// `FC_PARADE_FALL=<region>,<degrees>`: the region and the side a parade
/// soldier's fatal bullet comes from, in degrees left of the way they face
/// (0 from the front, 180 from behind, 90 from their left), for pictures of
/// directional deaths. Returns the region and the bullet's world direction.
fn parade_fall(yaw: f32) -> Option<(Region, Vec3)> {
    let spec = std::env::var("FC_PARADE_FALL").ok()?;
    let mut parts = spec.split(',');
    let region = match parts.next()?.trim() {
        "head" => Region::Head,
        "arm" => Region::UpperArm,
        "leg" => Region::Thigh,
        "gut" => Region::Abdomen,
        _ => Region::Chest,
    };
    let from: f32 = parts
        .next()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0.);
    let towards = Quat::from_rotation_y(yaw + from.to_radians()) * Vec3::Z;
    Some((region, towards))
}

impl Collapse {
    pub fn new(region: Option<Region>, prior_speed: Vec3, yaw: f32) -> Self {
        Self::with_impact(region, None, prior_speed, yaw, 0)
    }

    pub fn with_impact(
        region: Option<Region>,
        shot_dir_world: Option<Vec3>,
        prior_speed: Vec3,
        yaw: f32,
        seed: u64,
    ) -> Self {
        let (region, shot_dir_world) = match (region, shot_dir_world, parade_fall(yaw)) {
            (region, None, Some((parade, dir))) => (region.or(Some(parade)), Some(dir)),
            (region, dir, _) => (region, dir),
        };
        let (impulse, roll_omega, default_side) = match region {
            Some(Region::Head) => (1.25, 0.45, 1.),
            Some(Region::Chest) => (0.95, 0.30, 1.),
            Some(Region::Abdomen) => (0.80, 0.25, -1.),
            Some(Region::Pelvis) => (0.72, 0.25, 1.),
            Some(Region::Thigh) => (0.65, 0.95, 1.),
            Some(Region::Shin) => (0.60, 1.15, -1.),
            Some(Region::UpperArm) => (0.58, 0.65, 1.),
            Some(Region::Forearm) => (0.55, 0.45, -1.),
            None => (0.68, 0.30, 1.),
        };
        let inv_yaw = Quat::from_rotation_y(yaw).inverse();
        let local_hit = shot_dir_world
            .map(|d| inv_yaw * d.normalize_or_zero())
            .unwrap_or(Vec3::Z);
        let variant = (seed % 3) as f32;
        let side = if local_hit.x.abs() > 0.22 {
            local_hit.x.signum()
        } else if seed % 2 == 1 {
            -default_side
        } else {
            default_side
        };

        // Pick a clearly non-prone resting attitude (side or back slump) that varies
        // by hit region, shot direction, and seed (#133).
        let (rest_roll, rest_yaw_twist, impact_pitch, flinch_left) = match region {
            Some(Region::Head) => {
                // Instant drop: snaps back/sideways onto back or side.
                let r = if local_hit.z > 0.15 {
                    side * (1.85 + 0.22 * variant)
                } else {
                    side * (1.25 + 0.18 * variant)
                };
                (
                    r,
                    side * (0.48 + 0.14 * variant),
                    -0.32 * local_hit.z.signum(),
                    0.0,
                )
            }
            Some(Region::Thigh | Region::Shin) => {
                // Knees buckle sideways into a hard lateral crumple.
                let r = side * (1.35 + 0.15 * variant);
                (r, -side * (0.62 + 0.12 * variant), 0.28, 0.05)
            }
            _ => {
                // Chest/abdomen/pelvis/arm: brief stagger then side/back tumble.
                let r = if local_hit.z > 0.2 {
                    side * (1.55 + 0.20 * variant)
                } else {
                    side * (1.10 + 0.16 * variant)
                };
                (r, side * (0.38 + 0.15 * variant), -0.24 * local_hit.z, 0.07)
            }
        };
        let rest_lean = (side * (0.20 + 0.04 * variant)).clamp(-0.28, 0.28);
        // A shot from the front that strikes the head or chest of a soldier
        // who is not running into it takes the legs out and lays the body
        // down on its back; from behind or in the gut the body folds forward
        // onto its hands; broadside it goes down on its side.
        let aimed = shot_dir_world.is_some();
        let run = (-(inv_yaw * prior_speed).z / 3.4).clamp(0., 1.);
        let supine = aimed
            && local_hit.z > 0.55
            && run < 0.45
            && matches!(
                region,
                Some(Region::Head | Region::Chest | Region::UpperArm)
            );
        let broadside = aimed && !supine && local_hit.x.abs() > 0.55;
        let (rest_roll, rest_yaw_twist, impact_pitch) = if supine {
            (
                side * (0.55 + 0.12 * variant),
                side * (0.16 + 0.06 * variant),
                0.22,
            )
        } else if broadside {
            (side * (2.25 + 0.12 * variant), rest_yaw_twist, impact_pitch)
        } else {
            (rest_roll, rest_yaw_twist, impact_pitch)
        };

        // Inherited movement + slight shot knockback slides a short distance on impact.
        let local_motion = inv_yaw * prior_speed;
        let hit_push = shot_dir_world.map_or(Vec3::ZERO, |_| {
            Vec3::new(local_hit.x, 0., local_hit.z) * 0.3
        });
        let slide_vel = Vec3::new(
            local_motion.x * 0.88 + hit_push.x,
            0.,
            local_motion.z * 0.88 + hit_push.z,
        )
        .clamp_length_max(3.8);
        Self {
            start_height: STAND_HEIGHT,
            elevation: 0.,
            support_lift: 0.,
            vertical_speed: prior_speed.y,
            ground_normal: Vec3::Y,
            grounded: prior_speed.y == 0.,
            fall: 0.,
            fall_vel: impulse,
            roll: 0.,
            roll_vel: roll_omega * side,
            slide: Vec3::ZERO,
            slide_vel,
            pitch_hint: 0.,
            rest_roll,
            rest_yaw_twist,
            rest_lean,
            flinch_left,
            impact_pitch,
            lateral: local_hit.x,
            elapsed: 0.,
            stride: 0.,
            gait: local_motion.with_y(0.),
            run: (-local_motion.z / 3.4).clamp(0., 1.),
            region,
            limp: Limp::default(),
            knees_down: None,
            supine,
            broadside,
            clock: 0.,
            drawn: limits::Drawn::default(),
        }
    }

    /// A player already on the ground rolls in place instead of standing up to fall.
    pub fn with_stance(mut self, height: f32) -> Self {
        self.start_height = height.clamp(PRONE_HEIGHT, STAND_HEIGHT);
        let upright = self.upright();
        if self.supine && upright < 0.55 {
            // Low down there is no height to go over backwards from.
            self.supine = false;
            self.rest_roll = self.rest_roll.signum() * 1.2;
        }
        self.broadside &= upright > 0.55;
        self.run *= upright;
        self.impact_pitch *= upright;
        self.rest_yaw_twist *= (0.25 + 0.75 * upright) * (1. - self.prone_share());
        self.slide_vel *= 0.3 + 0.7 * upright;
        self
    }

    pub(crate) fn with_stride(mut self, stride: f32) -> Self {
        self.stride = stride;
        self
    }

    /// Blend out the last live pose only during the flinch. Once in free fall,
    /// the arms and their attached weapon must sample the same instant.
    pub(super) fn blend(&self, dt: f32) -> f32 {
        if self.settled() {
            1.
        } else {
            1. - (-dt * 30.).exp() * (1. - ease(self.elapsed / 0.24))
        }
    }

    fn upright(&self) -> f32 {
        (self.start_height - PRONE_HEIGHT) / (STAND_HEIGHT - PRONE_HEIGHT)
    }

    /// Advance the body against the same indexed geometry used for player
    /// movement. All translation is relative to the pose at the fatal hit.
    pub(crate) fn advance(&mut self, map: &Range, base: Transform, dt: f32) -> Transform {
        let dt = dt.clamp(0., 0.25);
        if dt > 0. && !(self.grounded && self.settled() && self.elapsed > 2.5) {
            let steps = (dt * 60.).ceil() as usize;
            let h = dt / steps as f32;
            for _ in 0..steps {
                let previous = self.slide;
                self.step(h);
                let flat = self.progress().max(self.prone_share());
                let position = self.resolve_walls(map, base, previous, flat);
                self.apply_gravity(map, base, position, flat, h);
            }
        }
        root_adjust(self, base)
    }

    fn resolve_walls(&mut self, map: &Range, base: Transform, previous: Vec3, flat: f32) -> Vec3 {
        let origin = base.translation + Vec3::Y * self.elevation;
        let mut position = origin + base.rotation * self.slide;
        let previous = origin + base.rotation * previous;
        let travel = position - previous;
        let yaw = base.rotation * Quat::from_rotation_y(self.rest_yaw_twist * self.progress());
        let forward = yaw * Vec3::NEG_Z;
        let right = yaw * Vec3::X;

        // Sweep the centre and reserve space for the head, boots and
        // shoulders as the silhouette lengthens. Remove only velocity
        // into a wall, preserving tangential motion.
        let radius = 0.24;
        // A body on its back lies behind its feet, not ahead of them.
        let reach = if self.supine {
            [0.45, 1.05]
        } else {
            [0.61 + self.run * 0.52, 0.64]
        };
        for (dir, reach, sweep) in [
            (travel.normalize_or_zero(), radius, true),
            (forward, radius + flat * reach[0], false),
            (-forward, radius + flat * reach[1], false),
            (right, radius + flat * 0.10, false),
            (-right, radius + flat * 0.10, false),
        ] {
            if dir == Vec3::ZERO {
                continue;
            }
            let (from, length) = if sweep {
                (previous, travel.length() + reach)
            } else {
                (position, reach)
            };
            let origin = from + Vec3::Y * 0.27;
            if let Some(hit) = map.ray(origin, dir, length)
                && hit.normal.y.abs() < 0.55
            {
                let normal = hit.normal.with_y(0.).normalize_or_zero();
                let depth = (hit.point - (position + dir * reach)).dot(normal);
                if depth > 0. {
                    position += normal * depth;
                    let local = base.rotation.inverse() * normal;
                    self.slide_vel -= local * self.slide_vel.dot(local).min(0.);
                }
            }
        }
        self.slide = base.rotation.inverse() * (position - base.translation).with_y(0.);

        position
    }

    fn apply_gravity(&mut self, map: &Range, base: Transform, position: Vec3, flat: f32, h: f32) {
        let yaw = base.rotation * Quat::from_rotation_y(self.rest_yaw_twist * self.progress());
        let forward = yaw * Vec3::NEG_Z;
        let right = yaw * Vec3::X;
        let dy = self.vertical_speed * h - 0.5 * GRAVITY * h * h;
        self.vertical_speed -= GRAVITY * h;
        self.grounded = false;
        if dy > 0. {
            let height = self.start_height.lerp(PRONE_HEIGHT, flat);
            if let Some(hit) = map.ray(position + Vec3::Y * height, Vec3::Y, dy) {
                self.elevation += (hit.point.y - position.y - height).max(0.);
                self.vertical_speed = 0.;
                return;
            }
        }
        let foot = position + Vec3::Y * 0.23;
        if dy <= 0.
            && let Some(hit) = map.ray(foot, Vec3::NEG_Y, 0.235 - dy)
            && hit.normal.y > 0.55
        {
            self.elevation = hit.point.y - base.translation.y;
            self.vertical_speed = 0.;
            self.grounded = true;
            // Sample both ends on stairs. On a continuous ramp the
            // surface normal also captures the cross-slope angle.
            self.support_lift = 0.;
            let mut normal = hit.normal;
            if flat > 0.5 {
                let support = |dir: Vec3| {
                    map.ray(foot + dir * 0.56 + Vec3::Y * 0.19, Vec3::NEG_Y, 0.84)
                        .filter(|s| s.normal.y > 0.55)
                };
                if let (Some(a), Some(b)) = (support(forward), support(-forward)) {
                    let grade = (a.point.y - b.point.y) / 1.12;
                    normal = (Vec3::Y - forward * grade
                        + right * hit.normal.dot(right) / hit.normal.y)
                        .normalize();
                    self.support_lift =
                        ((a.point.y + b.point.y) * 0.5 - hit.point.y).max(0.) * flat;
                }
            }
            self.ground_normal = self
                .ground_normal
                .lerp(normal, 1. - (-h * 24.).exp())
                .normalize();
        } else {
            self.elevation += dy + self.support_lift;
            self.support_lift = 0.;
        }
    }

    /// How fast the fall's clock runs. A broadside hit knocks the body over
    /// at once, with no stagger back or folding over the hands first, so
    /// its shoulders, hands and helmet go down about 0.2 s sooner than after
    /// a hit from the front or behind.
    fn pace(&self) -> f32 {
        if self.broadside {
            1. + 0.7 * (1. - ease((self.elapsed - 0.25) / 0.3))
        } else {
            1.
        }
    }

    pub fn step(&mut self, dt: f32) {
        // Consume the whole frame, including the fraction left after the flinch.
        self.clock += dt.clamp(0., 0.25);
        let mut dt = dt.clamp(0., 0.25) * self.pace();
        self.elapsed += dt;
        // A flinch delays the buckle but does not stop the runner's forward travel.
        if self.grounded {
            let friction = 4.8 - self.run * (2.45 + 1.45 * (1. - ease(self.elapsed / 0.45)));
            let drag = (-dt * friction).exp();
            self.slide += self.slide_vel * ((1. - drag) / friction);
            self.slide_vel *= drag;
        } else {
            self.slide += self.slide_vel * dt;
        }
        let flinch = dt.min(self.flinch_left);
        if flinch > 0. {
            self.flinch_left -= flinch;
            self.pitch_hint += (self.impact_pitch - self.pitch_hint) * (1. - (-flinch * 18.).exp());
            dt -= flinch;
        }
        if dt <= 0. {
            return;
        }
        let steps = (dt * 120.).ceil() as usize;
        let sub = dt / steps as f32;
        let peak_pitch = 0.35 * self.upright() + self.impact_pitch;
        for k in 0..steps {
            // Pendulum from the feet. Gravity accelerates the fall as the body tips.
            let theta = self.fall.clamp(0., 1.) * std::f32::consts::FRAC_PI_2;
            let alpha = (GRAVITY / COM_LENGTH) * theta.sin();
            self.fall_vel += alpha / std::f32::consts::FRAC_PI_2 * sub;
            self.fall_vel = self.fall_vel.clamp(-6., 6.);
            self.fall += self.fall_vel * sub;
            if self.fall >= 1. {
                self.fall = 1.;
                if self.fall_vel > 0.1 {
                    self.fall_vel = -self.fall_vel * 0.12;
                } else {
                    self.fall_vel = 0.;
                }
            } else if self.fall < 0. {
                self.fall = 0.;
                self.fall_vel = self.fall_vel.max(0.);
            }
            // Transient roll impulse decays while `rest_roll * progress` carries the
            // final non-prone resting attitude.
            self.roll += self.roll_vel * sub;
            self.roll *= (-sub * 1.2).exp();
            self.roll_vel *= (-sub * 3.4).exp();
            // Directional impact pitch snap peaks early and relaxes as the body lands.
            let hint_target = peak_pitch * (4. * self.fall * (1. - self.fall)).max(0.);
            self.pitch_hint += (hint_target - self.pitch_hint) * (1. - (-sub * 6.).exp());
            let at = self.elapsed - dt + (k + 1) as f32 * sub;
            if self.knees_down.is_none() && self.falling_at(at) >= KNEES_DOWN {
                self.knees_down = Some(at);
            }
        }
        if self.fall_vel.abs() < 0.04 && (self.fall - 1.).abs() < 0.01 {
            self.fall = 1.;
            self.fall_vel = 0.;
        }
        if self.slide_vel.length_squared() < 1e-6 {
            self.slide_vel = Vec3::ZERO;
        }
        if self.roll_vel.abs() < 0.02 {
            self.roll_vel = 0.;
        }
    }

    pub fn settled(&self) -> bool {
        self.fall >= 0.999
            && self.fall_vel == 0.
            && self.slide_vel == Vec3::ZERO
            && self.roll_vel == 0.
    }

    fn buckles(&self) -> bool {
        self.start_height >= KNEEL_HEIGHT
            && matches!(self.region, Some(Region::Shin | Region::Thigh))
    }

    pub fn progress(&self) -> f32 {
        if self.buckles() {
            // The struck knee goes first. Weight transfers to the hip before the shoulder lands.
            return 0.45 * ease(self.elapsed / 0.28) + 0.55 * ease((self.elapsed - 0.22) / 0.68);
        }
        let falling = self.falling();
        // Past the knees the body lands in stages: the hips settle, then the
        // chest and head go down, rather than toppling flat at once.
        let landed = self.knees_down.map_or(falling, |at| {
            let t = (self.elapsed - at) / LANDING;
            let staged = 0.55 * ease(t / 0.6) + 0.45 * ease((t - 0.4) / 0.6);
            KNEES_DOWN + (1. - KNEES_DOWN) * staged
        });
        landed.lerp(falling, self.run)
    }

    /// The fall as the pendulum and a runner's dive drive it.
    fn falling(&self) -> f32 {
        self.falling_at(self.elapsed)
    }

    fn falling_at(&self, elapsed: f32) -> f32 {
        let u = self.fall.clamp(0., 1.);
        let dive = elapsed / 0.74 + 0.22 * ease((elapsed - 0.22) / 0.24);
        let u = u.lerp(dive.min(1.), self.run);
        u * u * (3. - 2. * u)
    }
}

// Blend from the standing or injured-standing rig into a fully prone rig as the
// collapse progresses. The prone rig already encodes feet near the ground so the
// body does not clip.
pub fn collapsed_rig(h: Health, c: &Collapse) -> Rig {
    let base_height = if h.legs > 0 {
        c.start_height.min(KNEEL_HEIGHT)
    } else {
        c.start_height
    };
    let base_drop = 0.42 * h.arms.min(2) as f32;
    let p = c.progress();
    let height = base_height + (PRONE_HEIGHT - base_height) * p;
    // Arms slump loose/outward rather than staying tucked under the chest like prone.
    let drop_target = 1.05;
    let drop = base_drop + (drop_target - base_drop) * p;
    // Asymmetric side slump persists at rest so the silhouette never reads as prone (#133).
    let lean = (c.roll * 0.18 + c.rest_lean * p).clamp(-0.32, 0.32);
    Rig::new(height, lean, drop)
}

/// Align the collapsing body to its support plane.
pub fn root_adjust(c: &Collapse, mut base: Transform) -> Transform {
    base.translation += base.rotation * c.slide + Vec3::Y * (c.elevation + c.support_lift);
    base.rotation *= Quat::from_rotation_y(c.rest_yaw_twist * c.progress());
    let up = Vec3::Y
        .lerp(c.ground_normal, c.progress().max(c.prone_share()))
        .normalize();
    base.rotation = Quat::from_rotation_arc(Vec3::Y, up) * base.rotation;
    base
}

// Keep each 40 cm leg segment on its reachable circle at the requested
// height. Preserve clearance even when the struck knee folds under the hip.
fn leg_end(start: Vec3, target: Vec3) -> Vec3 {
    let dy = (target.y.max(0.065) - start.y).clamp(-0.4, 0.4);
    let direction = (target - start).with_y(0.).normalize_or(Vec3::Z);
    start + direction * (0.16 - dy * dy).max(0.).sqrt() + Vec3::Y * dy
}

/// A limp two-link chain (middle joint, end) pinned at `pin`, with the
/// middle joint bending only towards `bend` when given, resting on the
/// `floors` heights and held where `keep` moves its joints.
struct Hanging<'a> {
    pin: Vec3,
    lengths: [f32; 2],
    bend: Option<Vec3>,
    floors: [f32; 2],
    keep: &'a dyn Fn(Vec3) -> Vec3,
}

/// One step of a limp chain: verlet under gravity, damped and capped at
/// 3 m/s, its lengths kept, resting on the floor with friction.
fn hang(chain: &Hanging, now: &mut [Vec3; 2], before: &mut [Vec3; 2], h: f32) {
    let Hanging {
        pin,
        lengths: [upper, lower],
        bend,
        floors,
        keep,
    } = *chain;
    for (at, was) in now.iter_mut().zip(before.iter_mut()) {
        let v = ((*at - *was) * 0.96).clamp_length_max(3. * h);
        *was = *at;
        *at += v + Vec3::NEG_Y * GRAVITY * h * h;
    }
    for _ in 0..4 {
        now[0] = pin + (now[0] - pin).normalize_or(Vec3::NEG_Y) * upper;
        let span = now[1] - now[0];
        let fix = span.normalize_or(Vec3::NEG_Y) * (span.length() - lower) * 0.5;
        now[0] += fix;
        now[1] -= fix;
        now[0] = pin + (now[0] - pin).normalize_or(Vec3::NEG_Y) * upper;
        if let Some(bend) = bend {
            // A joint pushed the wrong way straightens the limb instead.
            let line = (now[1] - pin).normalize_or(Vec3::NEG_Y);
            let back = (now[0] - pin).reject_from_normalized(line).dot(bend);
            if back < 0. {
                now[0] -= bend * back;
            }
        }
        for (j, floor) in floors.into_iter().enumerate() {
            // A push out of the torso places the joint; it does not throw it.
            let kept = keep(now[j]);
            before[j] += kept - now[j];
            now[j] = kept;
            if now[j].y < floor {
                now[j].y = floor;
                // Friction on the floor.
                let slide = (now[j] - before[j]).with_y(0.);
                before[j] += slide * 0.35;
            }
        }
    }
}

/// `point` moved out to its arm's side of a body lying with its spine along
/// `chest`, so a limp elbow or hand never ends inside or beneath the torso.
/// An arm lying across the back is left where it is.
fn beside_torso(chest: Transform, side: f32, point: Vec3) -> Vec3 {
    let local = chest.rotation.inverse() * (point - chest.translation);
    let (from, to) = (-0.1, 0.5);
    if local.y < from || local.y > to || local.z > TORSO_BACK || side * local.x >= TORSO_CLEAR {
        return point;
    }
    chest.translation + chest.rotation * local.with_x(side * TORSO_CLEAR)
}

/// `point` of a leg hanging from the hip at `pin`, moved in towards the line
/// `down` the body so that the leg splays no more than about 40 degrees.
fn within_splay(pin: Vec3, down: Vec3, point: Vec3) -> Vec3 {
    let flat = (point - pin).with_y(0.);
    let along = flat.dot(down);
    let across = flat - down * along;
    let room = along.max(0.) * 0.8 + 0.12;
    let excess = across.length() - room;
    if excess <= 0. {
        return point;
    }
    point - across.normalize() * excess
}

/// The end of a bone of `length` from `start` towards `toward`, swung up
/// about `start` until it is no lower than `floor` where it can reach.
fn rest_on_floor(start: Vec3, toward: Vec3, length: f32, floor: f32) -> Vec3 {
    let dir = (toward - start).normalize_or(Vec3::NEG_Y);
    let end = start + dir * length;
    if end.y >= floor {
        return end;
    }
    let rise = (floor - start.y).clamp(-length, length);
    let flat = dir.with_y(0.).normalize_or(Vec3::X);
    start + flat * (length * length - rise * rise).sqrt() + Vec3::Y * rise
}

/// A two-link chain from `root` reaching for `target` with the middle joint
/// bent towards `pole`; an out-of-reach target is pulled in along the line.
fn reach(root: Vec3, target: Vec3, [upper, lower]: [f32; 2], pole: Vec3) -> (Vec3, Vec3) {
    let dir = (target - root).normalize_or(Vec3::NEG_Y);
    let span = root
        .distance(target)
        .clamp((upper - lower).abs() + 1e-3, upper + lower - 1e-4);
    let along = (upper * upper - lower * lower + span * span) / (2. * span);
    let out = (pole - root).reject_from(dir).normalize_or(Vec3::Y);
    (
        root + dir * along + out * (upper * upper - along * along).max(0.).sqrt(),
        root + dir * span,
    )
}

/// How far a lying boot points past square to its shin, in radians: an
/// ankle of about 105 degrees, as a relaxed foot rests.
const LYING_POINT: f32 = 0.26;

/// A limp boot on a leg lying from `knee` to `ankle` of a body whose chest
/// is `chest`: its toe points the way the body faces, turned `out` radians
/// to its own side and pointed past square to the shin. Lying face down
/// the toe cannot go into the ground, so the boot lies on its instep as a
/// prone soldier's does.
fn lying_boot(side: f32, knee: Vec3, ankle: Vec3, chest: Transform, out: f32) -> Quat {
    let up = (knee - ankle).normalize_or(Vec3::NEG_Z);
    // A relaxed foot falls over with gravity less than the chest rolls.
    let front = (chest.rotation * Vec3::NEG_Z + Vec3::Y * 0.8).reject_from_normalized(up);
    let lateral = (chest.rotation * Vec3::X * side).reject_from_normalized(up);
    let toe = (front.normalize_or(Vec3::Y) * out.cos() + lateral.normalize_or(Vec3::X) * out.sin())
        .normalize_or(Vec3::Y);
    let toe = toe * LYING_POINT.cos() - up * LYING_POINT.sin();
    let back = -toe;
    let rise = up.reject_from_normalized(back).normalize_or(Vec3::Y);
    let relaxed = Quat::from_mat3(&Mat3::from_cols(rise.cross(back), rise, back));
    let face_down = ease((-(chest.rotation * Vec3::NEG_Z).y - 0.2) / 0.5);
    let mut boot = relaxed.slerp(crate::injury::prone_boot(side, knee, ankle), face_down);
    // Tip the sole about the ankle until neither end is in the ground.
    let lowest = |q: Quat| {
        [vec3(0., -0.066, -0.13), vec3(0., -0.066, 0.06)]
            .map(|p| ankle.y + (q * p).y)
            .into_iter()
            .fold(f32::INFINITY, f32::min)
    };
    for _ in 0..12 {
        if lowest(boot) >= -0.02 {
            break;
        }
        let [a, b] = [0.04, -0.04].map(|turn| boot * Quat::from_rotation_x(turn));
        boot = if lowest(a) > lowest(b) { a } else { b };
    }
    boot
}

/// A hand turned part way from `from` to `to`, palm and knuckles each
/// swinging straight across. A quaternion slerp takes the shorter way
/// round, which swaps sides and spins the hand over as two hand turns
/// approach half a turn apart.
fn turn_hand(side: f32, from: Quat, to: Quat, t: f32) -> Quat {
    use crate::skeleton::hand_turn;
    let rest = hand_turn(side, Vec3::Y, Vec3::Z).inverse();
    let (palm, knuckles) = (rest * Vec3::Y, rest * Vec3::Z);
    let swing = |a: Vec3, b: Vec3| Quat::IDENTITY.slerp(Quat::from_rotation_arc(a, b), t) * a;
    hand_turn(
        side,
        swing(from * palm, to * palm),
        swing(from * knuckles, to * knuckles),
    )
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Collapse {
    fn prone_share(&self) -> f32 {
        1. - ease((self.start_height - PRONE_HEIGHT) / (KNEEL_HEIGHT - PRONE_HEIGHT))
    }

    // Compress quickly, give back part of the travel, then settle under load.
    fn compress(&self, from: f32) -> f32 {
        let t = (self.elapsed - from) / SETTLE_TIME;
        1.32 * ease(t / 0.46) - 0.5 * ease((t - 0.46) / 0.28) + 0.18 * ease((t - 0.74) / 0.26)
    }

    fn leg_roll(&self, side: f32) -> f32 {
        if self.buckles() || self.supine || side != self.rest_roll.signum() {
            return 0.;
        }
        ease((self.elapsed - 0.85) / 0.6)
    }

    /// The other leg of a body lying face down opens too, a tenth of a
    /// second after the loaded one, so the legs never lie parallel.
    fn far_leg_roll(&self) -> f32 {
        if self.buckles() || self.supine || self.broadside {
            return 0.;
        }
        ease((self.elapsed - 0.95) / 0.6)
    }

    fn reaction(&self) -> f32 {
        ease(self.elapsed / 0.16) * (1. - ease((self.elapsed - 0.16) / 0.32))
    }

    pub(super) fn pose(&self, joint: &super::Joint, figure: &Figure) -> Transform {
        let mut pose = joint.pose(figure);
        if let super::Joint::Boot(side) = *joint {
            let shin = figure.shins[usize::from(side > 0.)];
            let axis = (shin.at.translation - shin.end()).normalize_or(Vec3::NEG_Z);
            // A standing boot stays flat on the floor. Lying down it lets go
            // of the floor and follows the shin instead, the far foot a
            // tenth of a second after the near one.
            let far = side != self.rest_roll.signum();
            let lag = if far { 0.1 } else { 0. };
            // A shin standing up from a raised knee keeps its sole flat.
            let lie = ease((self.elapsed - 0.55 - lag) / 0.3)
                * (1. - self.prone_share())
                * (1. - ease((axis.y - 0.35) / 0.35));
            if lie > 0. && !self.buckles() {
                let out = if far { 0.24 } else { 0.5 };
                let lying = lying_boot(side, shin.at.translation, shin.end(), figure.chest, out);
                pose.rotation = pose.rotation.slerp(lying, lie);
            }
            pose.rotation =
                Quat::from_axis_angle(axis, -side * 0.35 * self.leg_roll(side)) * pose.rotation;
        }
        if matches!(joint, super::Joint::Head) {
            let neck = vec3(0., 0.55, -0.02);
            let pivot = pose.transform_point(neck);
            let snap = if self.region == Some(Region::Head) {
                -0.18
            } else {
                0.18
            };
            let turn = self.rest_roll.signum()
                * (snap * self.reaction() + 0.68 * ease(self.elapsed / 0.56)
                    - 0.17 * ease((self.elapsed - 0.64) / 0.49));
            pose.rotation *= Quat::from_rotation_y(turn)
                * Quat::from_rotation_x(-0.74 * ease(self.elapsed / 0.48));
            // A lateral impulse leads with the helmet. Pivot at the base of
            // the neck before the heavier shoulders follow it down.
            if self.region == Some(Region::Head) {
                // Ground contact arrests the lateral turn. Let the helmet
                // settle against the shoulder without rolling back across it.
                let relax = ease((self.elapsed - 0.075) / 0.42);
                let snap = ease(self.elapsed / 0.032)
                    * (1. - relax.lerp(relax.min(0.24), self.prone_share()));
                let lateral = self.rest_roll.signum() * snap;
                pose.rotation = Quat::from_rotation_y(-1.06 * lateral) * pose.rotation;
                pose.translation = pivot + Vec3::X * (0.068 * lateral) - pose.rotation * neck;
            } else {
                pose.translation = pivot - pose.rotation * neck;
            }
            // The helmet rolls onto its side after the shoulder makes
            // contact. Keep the nose clear and let the padding compress.
            let down = ease((self.progress() - 0.82) / 0.18);
            let settle = self.compress(SETTLE_HEAD);
            let centre = crate::injury::HEAD_PIVOT;
            let mut at = pose.transform_point(centre);
            let spine = figure.chest.rotation * Vec3::Y;
            let heading = (-spine.x).atan2(-spine.z);
            let side = self.rest_roll.signum();
            // Face down the helmet rests on its earcup; on the back it
            // rests on its crown, the face turned a little aside.
            let (roll, height) = if self.supine {
                (
                    std::f32::consts::PI - side * (0.42 + 0.16 * settle),
                    0.15 - 0.02 * settle,
                )
            } else {
                (side * (1.04 + 0.32 * settle), 0.184 - 0.031 * settle)
            };
            let rest = Quat::from_euler(EulerRot::YXY, heading, -1.49, roll);
            pose.rotation = pose.rotation.slerp(rest, down);
            at = at.lerp(figure.chest.transform_point(centre).with_y(height), down);
            pose.translation = at - pose.rotation * centre;
        }
        pose
    }

    // A pin fixes the centre of the grasp in the ground plane. The skinned
    // arm ends at the wrist, several centimetres short of that centre. Solve
    // again with the released palm instead of the old pistol-grip offset.
    /// Then every joint is held inside its anatomical range and turns no
    /// faster than a limp body falls.
    pub(in crate::client) fn release_hands(&self, d: &mut crate::skeleton::Drivers) {
        self.let_go(d);
        if self.broadside {
            // Swing the upper arm around the loaded thigh first, then
            // forward around the pouch row as the body rolls onto its side.
            let side = -self.rest_roll.signum();
            let i = usize::from(side > 0.);
            let spread = ease((self.clock - 0.07) / 0.17) * (1. - ease((self.clock - 0.95) / 0.45));
            let land = ease((self.clock - 0.32) / 0.64);
            let arm = d.chest.rotation;
            let upper =
                vec3(side * 0.19, -0.26, -0.07).slerp(vec3(-side * 0.095, -0.04, -0.31), land);
            let lower =
                vec3(side * 0.04, -0.21, -0.15).slerp(vec3(-side * 0.03, -0.25, 0.04), land);
            let elbow = d.shoulders[i] + arm * upper.normalize() * crate::skeleton::UPPER_ARM;
            let wrist = elbow + arm * lower.normalize() * crate::skeleton::FOREARM;
            let turn =
                arm * crate::skeleton::hand_turn(side, vec3(-side, 0., 0.), lower.normalize());
            let held = wrist - crate::skeleton::wrist(side, Vec3::ZERO, turn);
            d.hands[i] = turn_hand(side, d.hands[i], turn, spread);
            d.elbows[i] = d.elbows[i].lerp(elbow, spread);
            d.held[i] = d.held[i].lerp(held, spread);
        }
        self.drawn.limit(
            self.clock,
            self.planted(),
            !self.broadside && !self.supine,
            d,
        );
        self.brace_shoulders(d);
    }

    /// The shoulder girdle yields under load. Translate the whole arm
    /// together to preserve the limited elbow, forearm and wrist angles.
    fn brace_shoulders(&self, d: &mut crate::skeleton::Drivers) {
        use crate::skeleton::*;
        // A released glove can reach the ground before the palm pins,
        // and in a side or supine fall it may never take a pin.
        if d.held.iter().all(|hand| hand.y > 0.26) {
            return;
        }
        let bones = solve(d);
        let local = root_adjust(self, Transform::IDENTITY)
            .compute_affine()
            .inverse();
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let wrist = bones[[WRIST_L, WRIST_R][i]].translation;
            let tips = limits::FINGERTIPS[i]
                .map(|j| bones[j].transform_point(BONES[j].tail - BONES[j].head).y);
            let mut give = Vec3::ZERO;
            if !self.broadside
                && !self.supine
                && side == self.rest_roll.signum()
                && let Some((point, _)) = self.limp.palms[i]
            {
                let knuckle = [FINGER2_1_L, FINGER2_1_R][i];
                let centre = (tips[1] + tips[2]) * 0.5;
                // The index knuckle sits inboard and ahead of the palm pin.
                let ground = local.transform_point3(point) + vec3(-side * 0.023, 0., -0.020);
                give = (ground - bones[knuckle].translation)
                    .with_y(0.)
                    .clamp_length_max(0.085);
                give.y = 0.011 - centre;
            }
            give.y = give
                .y
                .max(0.0575 - d.elbows[i].y)
                .max(0.0405 - wrist.y)
                .max(-0.077)
                .max(0.009 - tips.into_iter().fold(f32::INFINITY, f32::min));
            d.shoulders[i] += give;
            d.elbows[i] += give;
            d.held[i] += give;
        }
    }

    /// Which palms brace on the ground, gripped where they landed.
    fn planted(&self) -> [bool; 2] {
        [0, 1].map(|i| self.limp.palms[i].is_some())
    }

    fn let_go(&self, d: &mut crate::skeleton::Drivers) {
        use crate::skeleton::{elbow, hand_turn, wrist};
        let free = ease((self.elapsed - 0.06) / 0.34);
        if free == 0. {
            return;
        }
        d.rifle = None;
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let near = side == self.rest_roll.signum();
            // On its side the upper shoulder slumps forward and down onto
            // the chest instead of standing square above it.
            let slump = if self.broadside && !near {
                ease((self.elapsed - SHOULDER_SLUMP.0) / SHOULDER_SLUMP.1)
            } else {
                0.
            };
            let floor_down =
                root_adjust(self, Transform::IDENTITY).rotation.inverse() * Vec3::NEG_Y;
            let front = (d.chest.rotation * Vec3::NEG_Z)
                .reject_from(floor_down)
                .normalize_or_zero();
            d.shoulders[i] += (floor_down * SHOULDER_DROP + front * 0.02) * slump;
            let shoulder = d.shoulders[i];
            let contact = if self.supine {
                ease((0.43 - d.held[i].y) / 0.22)
            } else {
                ease((0.32 - d.held[i].y) / 0.24)
            } * free;
            let loose = [0.05, 0.105, 0.095, 0.12, 0.17];
            for (finger, curl) in d.fingers[i].iter_mut().enumerate() {
                *curl = curl.lerp(loose[finger], free);
            }
            // After release lead with the fingers. Leaving the weapon
            // grip in the falling chest frame turns the fingers back
            // towards the elbow just before the palm meets the floor.
            let ahead = vec3(side * 0.32, 0., -1.).normalize();
            let hanging = hand_turn(side, -ahead, ahead - Vec3::Y * 2.);
            let released = turn_hand(side, d.hands[i], hanging, free);
            d.hands[i] = released;
            if contact == 0. {
                continue;
            }
            // Let the elbow fold back beside the jacket. The high arm
            // yields later as the shoulders roll over the supporting arm.
            let drop = ease((self.elapsed - if near { 0.72 } else { 1.12 }) / 0.49);
            let floor = 0.068 + if near { 0.04 } else { 0.14 } * (1. - drop);
            let pole = shoulder + vec3(side * 0.28, 0., if near { 0.3 } else { -0.04 });
            let ground = ease((0.115 - d.held[i].y) / 0.045) * free;
            // A palm that lets go as the body goes over onto it lifts off
            // the ground first, so the fingers don't pivot on one spot as
            // the elbow folds, and a beat later comes to rest on the outer
            // edge of the hand, palm towards the body.
            let (lift, edge) = match self.limp.palms[i] {
                Some((_, planted)) if self.broadside && near => {
                    let t = self.elapsed - planted - PALM_HOLD;
                    (
                        ease(t / 0.15),
                        ease((t - PALM_EDGE_LAG) / (PALM_LET_GO + 0.15)),
                    )
                }
                _ => (0., 0.),
            };
            let height = 0.049 + PALM_LIFT * lift * (1. - edge) + 0.03 * edge;
            // Away from the body across the floor.
            let torso = (d.chest.rotation * Vec3::Y)
                .with_y(0.)
                .normalize_or(Vec3::NEG_Z);
            let away = (d.held[i] - shoulder)
                .with_y(0.)
                .reject_from(torso)
                .normalize_or(Vec3::X * side);
            // The released palm slides out from under the body over
            // 0.15 s before it rolls onto its edge.
            let held = d.held[i] + away * PALM_SLIDE * lift;
            let held = if near && !self.broadside && !self.supine {
                held + Vec3::Z * (0.038 * contact * (1. - ease((self.progress() - 0.61) / 0.25)))
            } else {
                held
            };
            let held = held.lerp(held.with_y(height), ground);
            let mut hint = d.elbows[i].lerp(pole, contact);
            let mut turn = released;
            let inward = (d.chest.rotation * Vec3::X * -side)
                .with_y(0.)
                .normalize_or(Vec3::X * -side);
            let palm = Vec3::NEG_Y.slerp(inward, edge);
            // Turning the hand moves the wrist. Feed its offset back
            // into the bend until the palm follows the forearm.
            for _ in 0..4 {
                let along = (held - hint).with_y(0.).normalize_or(Vec3::NEG_Z);
                turn = Quat::from_rotation_y(side * 0.24 * (1. - edge))
                    * hand_turn(side, palm, along - Vec3::Y * 0.12);
                let target = wrist(side, held, turn);
                let bent = elbow(shoulder, target, pole);
                hint = crate::injury::prop_elbow(shoulder, target, bent, Vec3::Y, floor);
                if !near && !self.supine && !self.broadside {
                    let rest = ease((self.progress() - 0.90) / 0.10);
                    hint = bent.lerp(hint, rest);
                }
            }
            // The slumped upper arm swings away from the carrier about the
            // line to the wrist, so the elbow keeps its outline.
            if slump > 0. {
                let out = d.chest.rotation * Vec3::X * side;
                let target = wrist(side, held, turn);
                let axis = (target - shoulder).normalize_or(Vec3::Y);
                let swing =
                    |angle: f32| shoulder + Quat::from_axis_angle(axis, angle) * (hint - shoulder);
                let upper = |pole: Vec3| elbow(shoulder, target, pole) - shoulder;
                let away = if upper(swing(0.1)).dot(out) > upper(swing(-0.1)).dot(out) {
                    1.
                } else {
                    -1.
                };
                // Swing until the upper arm itself has turned `ARM_OUT`.
                let (base, goal) = (upper(hint), ARM_OUT * slump);
                let (mut low, mut high) = (0., 1.5);
                for _ in 0..12 {
                    let mid = (low + high) / 2.;
                    if upper(swing(away * mid)).angle_between(base) < goal {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                hint = swing(away * high);
            }
            let most = limits::FOREARM_TWIST;
            let (held, turn) = limits::roll_within_twist(side, shoulder, held, hint, turn, most);
            d.hands[i] = turn_hand(side, released, turn, contact);
            d.elbows[i] = d.elbows[i].lerp(hint, contact);
            d.held[i] = held;
        }
    }

    fn rifle_drop(&self) -> f32 {
        (Rig::new(self.start_height, 0., 0.)
            .arms
            .transform_point(RIFLE)
            .y
            - 0.055)
            .max(0.01)
    }

    fn weapon_timing(&self) -> (f32, f32) {
        let delay = if self.buckles() {
            0.02
        } else {
            0.035 * (1. - self.run)
        };
        let duration = if self.buckles() {
            (2. * self.rifle_drop() / GRAVITY).sqrt()
        } else {
            0.12 + 0.30 * self.upright()
        };
        let flight = ((self.elapsed - delay) / duration).clamp(0., 1.);
        let skid = ease((self.elapsed - delay - duration) / 0.24);
        (flight, skid)
    }

    pub(super) fn weapon_rotation(&self, figure: &Figure) -> Quat {
        let (flight, skid) = self.weapon_timing();
        let side = self.rest_roll.signum();
        // Once the hands open, the barrel's weight ahead of the grip tips
        // the muzzle down. The muzzle meets the floor first, which levels
        // the rifle as the butt comes down after it.
        let butt = figure.arms.transform_point(RIFLE + figure.raise).y;
        let room = ((butt - 0.06) / 0.9).clamp(0., 1.).asin();
        let pitch = -((0.45 + 0.34 * self.run).lerp(0.15, self.prone_share())
            * ease(flight / 0.56))
        .min(room);
        let yaw = (0.72 + 0.22 * (1. - self.upright())) * side * flight
            - self.rest_yaw_twist * self.progress();
        // An already prone soldier releases the stock almost vertically.
        // Roll about the barrel without sweeping the muzzle across the ground.
        let yaw = yaw.lerp(-self.rest_yaw_twist * self.progress(), self.prone_share());
        // The muzzle arrests the pitch first. The receiver rolls onto
        // its side while the stock bounces and skids to a stop.
        let rebound = (std::f32::consts::PI * skid).sin();
        let roll = 1.12 * flight + 0.41 * skid + 0.14 * rebound;
        let spin = Quat::from_euler(EulerRot::YXZ, yaw, pitch, -side * roll);
        Quat::IDENTITY.slerp(figure.arms.rotation.inverse() * spin, ease(flight / 0.35))
    }

    /// Hand the limbs to gravity once the body is on the ground: each leg
    /// and arm is a two-link chain pinned at the hip or shoulder that keeps
    /// its lengths and rests on the floor with friction; knees bend forward
    /// only. The authored pose blends into it over a third of a second.
    pub(crate) fn limp(&mut self, f: &mut Figure, dt: f32) {
        self.hang_limbs(f, dt);
        self.plant_palms(f);
    }

    /// A palm that meets the ground grips it: it stays where it landed
    /// while the body still turns and slides, unless the arm is pulled
    /// straight, and the elbow bends to reach it.
    fn plant_palms(&mut self, f: &mut Figure) {
        let root = root_adjust(self, Transform::IDENTITY);
        let local = root.compute_affine().inverse();
        let first = usize::from(self.rest_roll > 0.);
        let first_y = f.arms.transform_point(f.hands[first]).y;
        for i in [first, 1 - first] {
            let side = [-1., 1.][i];
            let socket = f.arms.transform_point(shoulder(side));
            let mut elbow = f.arms.transform_point(f.elbows[i]);
            let mut hand = f.arms.transform_point(f.hands[i]);
            let near = side == self.rest_roll.signum();
            if !near && self.limp.palms[i].is_none() {
                // The far hand comes down a beat after the near one.
                let after = self.limp.palms[first]
                    .map_or(0., |(_, at)| ease((self.elapsed - at) / FAR_HAND_LAG));
                let floor = first_y + 0.1 * (1. - after);
                let lift = (floor - hand.y) * ease((0.25 - first_y) / 0.1);
                if lift > 0. {
                    (elbow, hand) = reach(
                        socket,
                        hand + Vec3::Y * lift,
                        [socket.distance(elbow), elbow.distance(hand)],
                        beside_torso(f.chest, side, elbow),
                    );
                    f.elbows[i] = f.arms.rotation.inverse() * (elbow - f.arms.translation);
                    f.hands[i] = f.arms.rotation.inverse() * (hand - f.arms.translation);
                }
            }
            let (anchor, planted) = match self.limp.palms[i] {
                Some(palm) => palm,
                None if hand.y < PALM_DOWN
                    || (hand.y < 0.13 && side == self.rest_roll.signum() && socket.y < 0.60) =>
                {
                    // Catch the first reachable brace. Don't chase the
                    // descending elbow forward for one more frame.
                    let brace = if side == self.rest_roll.signum() {
                        side * 0.038 * self.upright()
                    } else if !self.broadside && !self.supine {
                        // Leave the far palm clear of the supported waist.
                        side * 0.035 * self.upright()
                    } else {
                        0.
                    };
                    let at = hand.with_y(0.055) + Vec3::X * brace;
                    *self.limp.palms[i].insert((root.transform_point(at), self.elapsed))
                }
                None => continue,
            };
            // Rolling onto its side the body folds the lower elbow beneath
            // it. That palm lets go first, so the hand goes over with the
            // forearm instead of twisting about a planted palm.
            let grip = if self.broadside && near {
                1. - ease((self.elapsed - planted - PALM_HOLD) / PALM_LET_GO)
            } else {
                1.
            };
            if grip == 0. {
                continue;
            }
            let (to_elbow, to_hand) = reach(
                socket,
                local.transform_point3(anchor),
                [socket.distance(elbow), elbow.distance(hand)],
                beside_torso(f.chest, side, elbow) + f.chest.rotation * Vec3::X * side * 0.1,
            );
            let (elbow, hand) = (elbow.lerp(to_elbow, grip), hand.lerp(to_hand, grip));
            f.elbows[i] = f.arms.rotation.inverse() * (elbow - f.arms.translation);
            f.hands[i] = f.arms.rotation.inverse() * (hand - f.arms.translation);
        }
    }

    fn hang_limbs(&mut self, f: &mut Figure, dt: f32) {
        let arms = f.arms;
        let sides = [-1., 1.];
        let legs = [0, 1].map(|i| [f.shins[i].at.translation, f.shins[i].end()]);
        let reach = [0, 1].map(|i| {
            [
                arms.transform_point(f.elbows[i]),
                arms.transform_point(f.hands[i]),
            ]
        });
        let procedural = [legs, reach];
        let hips = [0, 1].map(|i| f.thighs[i].at.translation);
        let shoulders = sides.map(|side| arms.transform_point(shoulder(side)));
        let pins = [hips, shoulders];
        let lengths = [
            [0, 1].map(|i| [f.thighs[i].length, f.shins[i].length]),
            [0, 1].map(|i| {
                [
                    shoulders[i].distance(reach[i][0]),
                    reach[i][0].distance(reach[i][1]),
                ]
            }),
        ];
        let early = self.progress() < LIMP_FROM;
        let limp = &mut self.limp;
        if early {
            limp.last = Some(procedural);
            return;
        }
        let dt = dt.clamp(0., 0.05);
        let chest = f.chest;
        let forward = f.chest.rotation * Vec3::NEG_Z;
        let elapsed = self.elapsed;
        // A leg lying on its back splays no wider than the hip allows.
        let splay = self.supine.then(|| {
            (-(chest.rotation * Vec3::Y))
                .with_y(0.)
                .normalize_or(Vec3::NEG_Z)
        });
        let state = limp.chain.get_or_insert_with(|| {
            // Start where the pose is, moving as it was moving, at no more
            // than the chains' speed limit.
            let last = limp.last.unwrap_or(procedural);
            let fastest = joints(&procedural)
                .zip(joints(&last))
                .map(|(a, b)| a.distance(b))
                .fold(0., f32::max)
                / dt.max(1e-3);
            limp.handoff = Some((elapsed, motor_strength(fastest)));
            (procedural, last)
        });
        let motor = limp.handoff.map_or(0., |(at, strength)| {
            strength * (1. - (elapsed - at) / GO_LIMP).max(0.)
        });
        let steps = (dt * 240.).ceil().max(1.) as usize;
        let h = dt / steps as f32;
        let pull = 1. - (-motor * MOTOR_RATE * h).exp();
        for _ in 0..steps {
            for limb in 0..2 {
                let bend = (limb == 0).then_some(forward);
                for i in 0..2 {
                    // Motors drive each joint towards the staged pose, which
                    // ends in the dead pose for this fall. They steer the
                    // joint without adding to its speed.
                    for j in 0..2 {
                        let step = (procedural[limb][i][j] - state.0[limb][i][j]) * pull;
                        state.0[limb][i][j] += step;
                        state.1[limb][i][j] += step;
                    }
                    let keep = |p: Vec3| {
                        if limb == 0 {
                            splay.map_or(p, |down| within_splay(pins[0][i], down, p))
                        } else {
                            beside_torso(chest, sides[i], p)
                        }
                    };
                    let chain = Hanging {
                        pin: pins[limb][i],
                        lengths: lengths[limb][i],
                        bend,
                        floors: FLOORS[limb],
                        keep: &keep,
                    };
                    hang(&chain, &mut state.0[limb][i], &mut state.1[limb][i], h);
                }
            }
        }
        limp.weight = (limp.weight + dt / 0.39).min(1.);
        let w = ease(limp.weight);
        let settled = [0, 1].map(|limb| {
            [0, 1].map(|i| {
                let (pin, [upper, lower], [near, far]) =
                    (pins[limb][i], lengths[limb][i], FLOORS[limb]);
                let (authored, physics) = (procedural[limb][i], state.0[limb][i]);
                // The limits take hold as the chains do, so a hand the
                // staged fall held in to the chest is not thrown out of it.
                let keep = |p: Vec3| {
                    p.lerp(
                        if limb == 0 {
                            splay.map_or(p, |down| within_splay(pin, down, p))
                        } else {
                            beside_torso(chest, sides[i], p)
                        },
                        w,
                    )
                };
                let middle = rest_on_floor(pin, keep(authored[0].lerp(physics[0], w)), upper, near);
                [
                    middle,
                    rest_on_floor(middle, keep(authored[1].lerp(physics[1], w)), lower, far),
                ]
            })
        });
        // Down the body along the floor, and each hip's outward side.
        let down = -(chest.rotation * Vec3::Y).with_y(0.).normalize_or(Vec3::Z);
        let mid = (hips[0] + hips[1]) / 2.;
        for i in 0..2 {
            let [mut knee, mut ankle] = settled[0][i];
            // Let the loaded leg fall open at the hip and fold in the floor
            // plane, so the boots lie apart. Turning about the hip and the
            // knee preserves the contact heights and the leg's lengths.
            let loaded = sides[i] == self.rest_roll.signum();
            let (roll, open_to, fold_to) = if loaded {
                (self.leg_roll(sides[i]), LEG_OPEN, LEG_FOLD)
            } else {
                (self.far_leg_roll(), FAR_LEG_OPEN, FAR_LEG_FOLD)
            };
            if roll > 0. {
                let outward = Vec3::Y.cross(down);
                let outward = outward * (hips[i] - mid).dot(outward).signum();
                let thigh = (knee - hips[i]).with_y(0.);
                let open = thigh.dot(outward).atan2(thigh.dot(down));
                let turn = (open_to - open).max(0.) * roll * down.cross(outward).y.signum();
                let swing = Quat::from_rotation_y(turn);
                knee = hips[i] + swing * (knee - hips[i]);
                ankle = hips[i] + swing * (ankle - hips[i]);
                let thigh = (knee - hips[i]).with_y(0.);
                let shin = ankle - knee;
                let fold = fold_to * down.cross(outward).y.signum();
                let target = Quat::from_rotation_y(-fold) * thigh;
                let angle = shin.cross(target).y.atan2(shin.dot(target));
                ankle = knee + Quat::from_rotation_y(angle * roll) * shin;
            }
            f.thighs[i] = Limb::between(hips[i], knee);
            f.shins[i] = Limb::between(knee, ankle);
            let [elbow, hand] = settled[1][i];
            f.elbows[i] = arms.rotation.inverse() * (elbow - arms.translation);
            f.hands[i] = arms.rotation.inverse() * (hand - arms.translation);
        }
    }

    /// Build the limbs in the floor frame. The pelvis takes the impact first,
    /// followed by the shoulders, the trailing ankle and the released hands.
    pub(crate) fn figure(&self, rig: &Rig) -> Figure {
        if self.supine {
            return self.figure_supine();
        }
        let phase = self.stride
            + self.slide.length() * crate::injury::gait_rate(self.gait, self.start_height);
        let last_step = self.gait * (1. - ease(self.elapsed / 0.36));
        let mut f = Figure::new(rig, phase, last_step, 0.);
        f.shoulders = [-1., 1.].map(shoulder);
        let p = self.progress();
        let side = self.rest_roll.signum();
        let low = self.prone_share();
        let prone_live = (low > 0.).then(|| Rig::new(PRONE_HEIGHT, 0., 0.));
        let buckle = self.buckles();
        let contact = ease((p - 0.35) / 0.65);
        // Once the knees are down the hips drop onto the heels first; the
        // chest and head follow them about a fifth of a second later.
        let (hips_down, chest_down) = if buckle {
            (0., contact)
        } else {
            (
                ease((p - 0.495) / 0.35) * (1. - self.run),
                ease((p - 0.77) / 0.23).lerp(contact, self.run),
            )
        };
        let jolt =
            ease((self.elapsed - 0.12) / 0.15) * (1. - ease((self.elapsed - 0.27) / 0.42)) * low;
        let tip = if buckle {
            ease(self.elapsed / 0.31)
        } else {
            self.run * ease(self.elapsed / 0.35)
        };
        // Yield over the time it takes the loaded ankle to roll onto
        // its edge. An abrupt sideways buckle drives the sole through
        // the ground before the knee can fold within its speed limit.
        let give = if buckle {
            0.5 * ease(self.elapsed / 0.17) * (1. - ease((self.elapsed - 0.17) / 0.24))
        } else {
            0.
        };
        let relax = ease((self.elapsed - 0.62) / 0.66);
        let drop_time = (self.elapsed - 0.035).max(0.) * 10.;
        let sink = low * (1. - (1. + drop_time) * (-drop_time).exp());
        let roll = self.rest_roll
            * (if buckle { 0.64 } else { 0.49 - 0.33 * self.run })
            * (1. - 0.89 * low)
            * (contact - 0.16 * relax)
            + self.roll * 0.14
            + side * (0.045 * jolt + 0.35 * tip * (1. - contact) - 0.37 * give)
            // A body already lying on its side has no further to roll.
            + if buckle { 0. } else { side * 0.12 * self.compress(SETTLE_SHOULDERS) };
        // A broadside hit takes out the loaded leg first. Carry the
        // shoulders over that knee, yielding to the grounded pose as
        // the hips land. A prone body has no standing weight to transfer.
        let sideways = self.lateral
            * self.upright()
            * ease(self.elapsed / 0.32)
            * (1. - ease((self.elapsed - 0.36) / 0.42));
        // Where the live stride's pelvis turn left each hip.
        let hips = [0, 1].map(|i| f.thighs[i].at.translation - f.chest.translation);
        let hip = &mut f.chest.translation;
        hip.x *= 1. - contact;
        hip.x += side * (0.025 * jolt + 0.025 * sink) + 0.075 * sideways;
        if buckle {
            hip.x += side * (0.31 * tip + 0.17 * give);
            hip.y -= 0.08 * tip * (1. - contact) + 0.072 * give;
        }
        hip.z -= self.run * (0.52 * ease(self.elapsed / 0.50));
        hip.y += self.run * 0.035 * tip * (1. - contact);
        hip.y += if buckle { 0.036 * contact } else { 0. };
        hip.y -= 0.045 * sink + (0.015 + 0.025 * relax) * contact * (1. - low);
        hip.y = hip.y.min(hip.y.lerp(HIPS_REST, hips_down));
        // A body on its side rests on the point of the hip.
        if self.broadside {
            hip.y += 0.08 * contact;
        }
        let hips_give = self.compress(SETTLE_HIPS);
        hip.y -= 0.025 * hips_give;
        hip.x += side * 0.03 * hips_give;
        // On the stomach the belt and folded webbing support the hips.
        if !self.broadside {
            hip.y += 0.048 * chest_down * self.upright();
        }
        let pelvis = *hip;
        let shoulder_turn = if self.region == Some(Region::Head) {
            low * ease(self.elapsed / 0.045) * (1. - 0.15 * ease((self.elapsed - 0.07) / 0.18))
        } else {
            0.
        };
        let lurch =
            self.run * ease(self.elapsed / 0.115) * (1. - ease((self.elapsed - 0.115) / 0.235));
        let pitch = (self.pitch_hint
            - 0.4 * lurch
            - 0.09 * self.run * self.reaction()
            - (if buckle { 0.48 } else { 0.78 }) * tip
            - 0.19 * (1. - self.run) * self.upright() * self.reaction())
            * (1. - chest_down);
        f.chest.rotation = Quat::from_rotation_y(
            side * (-0.31 * shoulder_turn + 0.08 * sink - 0.03 * low * relax),
        ) * Quat::from_rotation_x(pitch)
            * f.chest
                .rotation
                .slerp(Quat::from_rotation_x(-1.55), chest_down.max(sink))
            * Quat::from_rotation_y(roll);
        // Hold the torso up on the arms while the hips settle; the rig alone
        // would flatten it as fast as the pelvis drops.
        let spine = f.chest.rotation * Vec3::Y;
        let held = HELD_SPINE * (1. - chest_down) * (1. - self.run) * (1. - low);
        let lift = held - spine.y.clamp(-1., 1.).asin();
        if lift > 0. && !buckle {
            let axis = spine.cross(Vec3::Y).normalize_or(Vec3::X);
            f.chest.rotation = Quat::from_axis_angle(axis, lift) * f.chest.rotation;
        }
        f.chest.rotation = Quat::from_rotation_z(-0.57 * sideways) * f.chest.rotation;
        let release = ease(
            (self.elapsed - 0.08 + 0.08 * self.run - low * 0.005)
                / (0.42 - low * 0.03 - self.run * 0.15 + if buckle { 0.16 } else { 0. }),
        );
        // A prone arm is already supported. Move it between two floor-space
        // endpoints rather than following the rotating firing grip downward.
        let live_arms = prone_live.as_ref().map_or(f.arms, |r| r.arms);
        if let Some(r) = prone_live {
            let relaxed = Quat::from_rotation_y(-side * 0.36 * shoulder_turn)
                * r.chest.rotation.slerp(Quat::from_rotation_x(-1.55), sink)
                * Quat::from_rotation_y(side * 0.12 * sink);
            f.chest.rotation = f.chest.rotation.slerp(relaxed, low);
        }
        // The pack carries the shoulders a little farther across the
        // grounded side before the belt follows. Release the live back arch.
        let sway =
            self.compress(SETTLE_SHOULDERS) - ease((self.elapsed - SETTLE_SHOULDERS) / SETTLE_TIME);
        f.chest.rotation = Quat::from_rotation_y(-side * 0.094 * sway) * f.chest.rotation;
        f.pelvis = f.pelvis.slerp(Quat::IDENTITY, release);
        let pivot = vec3(0., 0.446, -0.015);
        let shoulders = f.chest.transform_point(pivot);
        f.arms.rotation =
            Quat::from_rotation_x(-0.55 * lurch) * f.arms.rotation.slerp(f.chest.rotation, release);
        f.arms.translation = shoulders - f.arms.rotation * pivot;
        // A body rolled onto its side rests on its lower shoulder rather
        // than sinking it into the ground. Its shoulders are wider than its
        // hips, so the spine lifts from the pelvis towards them.
        let lowest = |f: &Figure| {
            [-1., 1.]
                .map(|side| f.arms.transform_point(shoulder(side)).y)
                .into_iter()
                .fold(f32::INFINITY, f32::min)
        };
        // First it rolls back a little towards lying flat, then the spine
        // lifts for the rest. The roll fades out as the shoulders level, so
        // its direction never flips from one frame to the next.
        // On its side the body rests on the point of the lower shoulder
        // instead of rolling back towards its front.
        let floor = if self.broadside {
            SHOULDER_SIDE * contact
        } else {
            SHOULDER_FLOOR
        };
        let sunk = floor - lowest(&f);
        if sunk > 0. && !self.broadside {
            let spine = f.chest.rotation * Vec3::Y;
            let [l, r] = [-1., 1.].map(|side| f.arms.transform_point(shoulder(side)).y);
            let level = ((r - l).abs() / 0.08).min(1.);
            let angle = (sunk / 0.17).min(0.4) * level * level * (3. - 2. * level);
            let probe = turn_torso(&f, spine, 0.01);
            let [pl, pr] = [-1., 1.].map(|side| probe.arms.transform_point(shoulder(side)).y);
            let levels = ((pr - pl).abs() < (r - l).abs()) as i32 as f32 * 2. - 1.;
            f = turn_torso(&f, spine, levels * angle);
        }
        let sunk = floor.max(SHOULDER_FLOOR) - lowest(&f);
        if sunk > 0. {
            let axis = (f.chest.rotation * Vec3::Y)
                .cross(Vec3::Y)
                .normalize_or(Vec3::X);
            let angle = (sunk / 0.42).min(0.5);
            let (a, b) = (turn_torso(&f, axis, angle), turn_torso(&f, axis, -angle));
            f = if lowest(&a) > lowest(&b) { a } else { b };
        }
        let local = |v| f.arms.rotation.inverse() * (v - f.arms.translation);
        // A released rifle keeps travelling even as the shoulders roll.
        // Work in the original facing frame to avoid orbiting the hips on landing.
        let (flight, skid) = self.weapon_timing();
        let unturn = Quat::from_rotation_y(-self.rest_yaw_twist * p);
        let landed = unturn
            * vec3(
                (-side * (0.52 + 0.045 * skid) * (1. - self.run) + side * self.run * 0.53)
                    .lerp(-side * 0.24, low),
                0.055 + 0.20 * skid * (1. - skid),
                (-0.58 - 0.06 * skid - self.run * 0.54).lerp(-0.46 - 0.045 * skid, low),
            );
        let held = f.arms.transform_point(RIFLE);
        let mut rifle = held.lerp(landed, flight.lerp(ease(flight / 0.65), low));
        rifle.z -= self.run * 0.23 * (std::f32::consts::PI * flight).sin();
        // Do not pull the free weapon down with the collapsing shoulder.
        rifle.y = if buckle {
            // Fixed release point, accelerating under gravity until contact.
            landed.y + self.rifle_drop() * (1. - flight * flight)
        } else {
            let release_height = 0.18 + 0.90 * self.upright() - 0.13 * self.run;
            held.y
                .lerp(release_height, ease(flight / 0.24))
                .lerp(landed.y, flight * flight)
        };
        if low > 0. {
            let at_rest = live_arms.transform_point(RIFLE);
            let dropped = at_rest.with_y(at_rest.y.lerp(0.055, flight * flight));
            let original = unturn * (dropped - self.slide);
            rifle = rifle.lerp(original, low);
        }
        f.raise = local(rifle) - RIFLE;
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            let near = sign == side;
            let fold = if buckle && near {
                0.72
            } else if buckle {
                0.46
            } else if near {
                0.42
            } else {
                0.12
            };
            let bend = fold * (1. - 0.19 * relax)
                + (jolt + sink * (1. - relax) * 0.6) * if near { 0.13 } else { 0.05 };
            let leg = contact.max(sink).max(0.68 * tip * self.run);

            let start = pelvis + hips[i].lerp(vec3(sign * 0.103, 0., 0.), leg)
                - Vec3::Y * (0.035 * sign * sideways * (1. - contact));
            let knee = start
                + vec3(
                    sign * 0.39 * bend.sin(),
                    0.085 - pelvis.y,
                    0.39 * bend.cos(),
                );
            let ankle = knee
                + vec3(
                    -sign * 0.39 * (bend * 0.62).sin(),
                    0.015,
                    0.39 * (bend * 0.62).cos(),
                );
            let stumble = tip * (1. - leg);
            let mut moving_knee = f.thighs[i].end();
            if buckle && near {
                moving_knee.y = moving_knee.y.lerp(0.085, tip.max(give));
                moving_knee.x += side * (0.26 * tip + 0.19 * give);
                moving_knee.z += 0.24 * give;
            }
            if buckle && !near {
                moving_knee.y += 0.22 * give;
                moving_knee.z -= 0.23 * give;
            }
            let load = (sign * sideways).max(0.);
            moving_knee += vec3(sign * 0.12, -0.15, -0.075) * load;
            moving_knee.z += sign * 0.23 * self.run * stumble;
            let knee = moving_knee.lerp(knee, leg);
            let mut moving_ankle = f.shins[i].end();

            moving_ankle.z += self.run * stumble * (0.22 + 0.27 * sign);
            moving_ankle.y += self.run * stumble * (0.12 + 0.12 * sign);
            let mut ankle = moving_ankle.lerp(ankle, leg);
            ankle.y += if near {
                0.018 * jolt
                    + self.run
                        * 0.21
                        * ease(self.elapsed / 0.44)
                        * (1. - ease((self.elapsed - 0.48) / 0.36))
            } else {
                0.
            };
            let knee = leg_end(start, knee);
            let ankle = self.trail(
                near,
                [pelvis, start],
                knee,
                leg_end(knee, ankle),
                f.chest.rotation,
            );
            // Roll over the knees while there is still room underneath the
            // pelvis. Interpolating the crouch and prone positions directly
            // makes the direction of the folded leg flip as it crosses zero.
            let (knee, ankle) = if low < 1. && p < 0.84 {
                let into = if buckle {
                    ease((p - 0.42) / 0.22)
                } else {
                    ease((p / KNEES_DOWN).sqrt())
                };
                let since = self.knees_down.map_or(0., |down| self.elapsed - down);
                let out = sign * (0.17 + 0.10 * into);
                let angle = if buckle {
                    0.25 + 1.13 * ease((p - 0.44) / 0.37)
                } else {
                    -0.72 + 0.39 * into + (since * 5.9).min(1.74)
                };
                let along = (1. - out * out).sqrt();
                let thigh = vec3(out, -along * angle.cos(), along * angle.sin());
                let blend = into * (1. - ease((p - 0.72) / 0.12)) * (1. - low) * (1. - self.run);
                let direction = (knee - start).normalize().slerp(thigh, blend);
                let target = start + direction * 0.4;
                let k = leg_end(start, target);
                let heel = k + vec3(-sign * 0.045, 0.085 - k.y, 0.4);
                let mut goal = ankle.lerp(heel, blend);
                if self.broadside && !buckle && self.run == 0. {
                    goal.z = goal.z.max(k.z + 0.12);
                    goal.x = goal.x.clamp(k.x - 0.035, k.x + 0.035);
                }
                (k, leg_end(k, goal))
            } else {
                (knee, ankle)
            };
            f.thighs[i] = Limb::between(start, knee);
            f.shins[i] = Limb::between(knee, ankle);
            let socket = f.arms.transform_point(shoulder(sign));
            // Let the upper arm swing alongside the torso and the forearm
            // fold inward after contact instead of finishing in a push-up.
            let reach = if near { 0.27 } else { 0.03 + low * 0.10 };
            let lag = ease((self.elapsed - if near { 0.41 } else { 0.56 }) / 0.58);
            // The supporting palm stays planted ahead of the face and slides
            // a little outward as the chest comes down over it, so the
            // elbow opens under the load instead of folding shut.
            let elbow = vec3(
                sign * (0.42 - 0.06 * lag - low * 0.09),
                0.085,
                socket.z + 0.18 - reach + if near { 0.09 } else { 0.17 } * lag,
            );
            let elbow = socket + (elbow - socket).clamp_length_max(0.32);
            let hand = vec3(
                elbow.x + sign * (0.17 - 0.11 * low + if near { 0.04 * lag } else { -0.29 * lag }),
                0.055,
                elbow.z - 0.23 + low * 0.03 + if near { -0.06 * lag } else { 0.42 * lag },
            );
            let hand = elbow + (hand - elbow).clamp_length_max(0.32);
            // Keep a planted forearm beside the helmet. Its endpoint must
            // not follow the torso's remaining roll or slide.
            let elbow = elbow.lerp(
                vec3(sign * 0.34, 0.085, if near { -0.62 } else { -0.50 }) - self.slide,
                low,
            );
            let hand = hand.lerp(
                vec3(
                    sign * if near { 0.17 } else { 0.44 },
                    0.055,
                    if near { -0.89 } else { -0.75 },
                ) - self.slide,
                low,
            );
            let relax_arm = |from: Vec3, to: Vec3| {
                let held = f
                    .arms
                    .transform_point(from)
                    .lerp(live_arms.transform_point(from), low);
                // A critically damped release slows continuously as the arm
                // reaches the floor; there is no final snap into the rest pose.
                let t = self.elapsed * if near { 9. } else { 7.5 };
                let relax = release.lerp(1. - (1. + t) * (-t).exp(), low);
                let mut world = held.lerp(to, relax);
                // The hand slides around the helmet instead of crossing beneath it.
                let arc = 4. * relax * (1. - relax);
                world.z -= low * arc * if near { 0.06 } else { 0.035 };
                world.y = world
                    .y
                    .lerp(held.y.lerp(to.y, ease(self.elapsed / 0.28)), low);
                world.y = world.y.max(0.055);
                local(world)
            };
            f.elbows[i] = relax_arm(f.elbows[i], elbow);
            f.hands[i] = relax_arm(f.hands[i], hand);
        }
        f
    }
}

impl Collapse {
    /// As the hips drop from the knees to the floor the lower legs trail
    /// them rather than both knees snapping straight as the thighs go down:
    /// one knee opens over 0.6 s, the loaded one 0.12 s later and over
    /// 0.65 s, and both stay a little bent. A knee held bent lifts its heel
    /// behind the body.
    fn trail(
        &self,
        near: bool,
        [pelvis, hip]: [Vec3; 2],
        knee: Vec3,
        ankle: Vec3,
        chest: Quat,
    ) -> Vec3 {
        let Some(down) = self.knees_down else {
            return ankle;
        };
        if self.buckles() || self.supine || self.elapsed < down + HIPS_FALL {
            return ankle;
        }
        let (knelt, delay, spread, rest) = if near {
            (1.9, 0.12, 0.47, LEG_FOLD)
        } else {
            (1.9, 0., 0.6, FAR_LEG_FOLD)
        };
        let opened = ease((self.elapsed - down - HIPS_FALL - delay) / spread);
        let hold = f32::lerp(knelt, rest, opened) * (1. - self.run);
        let thigh = (knee - hip).normalize_or(Vec3::NEG_Y);
        let shin = ankle - knee;
        if thigh.angle_between(shin) >= hold {
            return ankle;
        }
        // The heel lifts behind the body, then comes down to the floor
        // beside the other leg as the knee settles.
        let back = (chest * Vec3::Z)
            .reject_from_normalized(thigh)
            .normalize_or(Vec3::Y);
        let inward = (pelvis - hip)
            .with_y(0.)
            .reject_from_normalized(thigh)
            .normalize_or(back);
        let back = back.slerp(inward, opened);
        let held = (thigh * hold.cos() + back * hold.sin()) * shin.length();
        // Nothing holds the shin up once the thigh is down: it kicks up
        // off the knee's landing, then falls back to the floor under its
        // own weight.
        let since = (self.elapsed - down - HIPS_FALL - delay).max(0.) / SHIN_FALL;
        // Nor does the boot rise above the hips.
        let below = ((pelvis.y - 0.08 - knee.y) / shin.length())
            .clamp(0., 1.)
            .asin();
        let most = (SHIN_KICK * (1. - since * since).max(0.)).min(below);
        // Past that the shin falls back toward where the leg would lie.
        let top = most.sin().max(shin.normalize_or(Vec3::NEG_Y).y);
        let (held, free) = (held.normalize(), shin.normalize_or(held.normalize()));
        let mut fall = 0f32;
        if held.y > top {
            let mut step = 0.5;
            for _ in 0..12 {
                if held.slerp(free, fall).y > top {
                    fall += step;
                } else {
                    fall -= step;
                }
                step *= 0.5;
            }
        }
        leg_end(
            knee,
            knee + held.slerp(free, fall.clamp(0., 1.)) * shin.length(),
        )
    }
}

/// The lowest shoulder joint of `f`.
fn lowest_shoulder(f: &Figure) -> f32 {
    [-1., 1.]
        .map(|side| f.arms.transform_point(shoulder(side)).y)
        .into_iter()
        .fold(f32::INFINITY, f32::min)
}

/// `f` with its torso and arms turned by `angle` about `axis` through the pelvis.
fn turn_torso(f: &Figure, axis: Vec3, angle: f32) -> Figure {
    let pelvis = f.chest.translation;
    let r = Quat::from_axis_angle(axis, angle);
    let mut g = *f;
    g.chest.rotation = r * g.chest.rotation;
    g.arms.rotation = r * g.arms.rotation;
    g.arms.translation = pelvis + r * (g.arms.translation - pelvis);
    g
}

/// When, in seconds after the hit, the far leg of a body falling onto its
/// back starts to straighten, and over how long.
const FAR_KNEE_LAG: (f32, f32) = (0.5, 0.62);

/// How high the shoulder joints of a body lying on its back stay: the
/// shoulder blades and the pack are under them.
const SHOULDER_BACK: f32 = 0.15;

impl Collapse {
    /// A fall backwards. The knees give and the seat goes down behind the
    /// heels while the hands come in to the chest and the chin tucks (the
    /// protective, fetal layer); then the back and the head go down and the
    /// arms fall open to the sides, the near one up beside the helmet.
    fn figure_supine(&self) -> Figure {
        let phase = self.stride
            + self.slide.length() * crate::injury::gait_rate(self.gait, self.start_height);
        let last_step = self.gait * (1. - ease(self.elapsed / 0.36));
        let start = Figure::new(&Rig::new(self.start_height, 0., 0.), phase, last_step, 0.);
        let mut f = start;
        f.shoulders = [-1., 1.].map(shoulder);
        let p = self.progress();
        let side = self.rest_roll.signum();
        // The seat lands first, then the back goes down over it.
        let sit = ease(p / 0.6);
        let down = ease((p - 0.45) / 0.55);
        let guard = ease(self.elapsed / 0.22) * (1. - ease((p - 0.6) / 0.35));
        let sideways = self.lateral
            * self.upright()
            * ease(self.elapsed / 0.32)
            * (1. - ease((self.elapsed - 0.36) / 0.42));
        let hips_give = self.compress(SETTLE_HIPS);
        let live = start.chest.translation;
        let hips = [0, 1].map(|i| start.thighs[i].at.translation - live);
        let pelvis = vec3(
            side * (0.03 * sit + 0.03 * hips_give) + 0.075 * sideways,
            live.y.lerp(HIPS_REST, sit) - 0.025 * hips_give,
            0.3 * ease(p / 0.75) + 0.1 * down,
        );
        f.chest.translation = pelvis;
        // Hunch over the wound, then go over backwards and roll a little
        // onto the near side.
        let pitch = self.pitch_hint * (1. - down) - 0.32 * guard * (1. - down) + 1.52 * down;
        let roll = self.rest_roll * down + self.roll * 0.14
            - side * 0.08 * self.compress(SETTLE_SHOULDERS);
        f.chest.rotation = Quat::from_rotation_z(-0.57 * sideways)
            * Quat::from_rotation_x(pitch)
            * start.chest.rotation
            * Quat::from_rotation_y(roll);
        let release = ease((self.elapsed - 0.08) / 0.42);
        let pivot = vec3(0., 0.446, -0.015);
        f.arms.rotation = start.arms.rotation.slerp(f.chest.rotation, release);
        f.arms.translation = f.chest.transform_point(pivot) - f.arms.rotation * pivot;
        f.pelvis = f.pelvis.slerp(Quat::IDENTITY, release);
        // The shoulder blades rest on the ground: lift the spine off it.
        let sunk = SHOULDER_BACK * down - lowest_shoulder(&f);
        if sunk > 0. {
            let axis = (f.chest.rotation * Vec3::Y)
                .cross(Vec3::Y)
                .normalize_or(Vec3::X);
            let angle = (sunk / 0.42).min(0.5);
            let (a, b) = (turn_torso(&f, axis, angle), turn_torso(&f, axis, -angle));
            f = if lowest_shoulder(&a) > lowest_shoulder(&b) {
                a
            } else {
                b
            };
        }
        let local = |f: &Figure, v: Vec3| f.arms.rotation.inverse() * (v - f.arms.translation);
        // The rifle leaves the hands and drops ahead of the knees.
        let (flight, skid) = self.weapon_timing();
        let unturn = Quat::from_rotation_y(-self.rest_yaw_twist * p);
        let landed = unturn * vec3(side * (0.42 + 0.04 * skid), 0.055, -0.36 - 0.05 * skid);
        let held = start.arms.transform_point(RIFLE);
        let mut rifle = held.lerp(landed, flight);
        let release_height = 0.18 + 0.90 * self.upright();
        rifle.y = held
            .y
            .lerp(release_height, ease(flight / 0.24))
            .lerp(landed.y, flight * flight);
        f.raise = local(&f, rifle) - RIFLE;
        let open = ease((p - 0.62) / 0.38);
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            let near = sign == side;
            // Legs: the feet stay where they stood while the seat goes
            // down behind them, then slide out as the back goes down. The
            // near knee stays up and falls outwards; the far leg lies long.
            let hip = pelvis + hips[i].lerp(vec3(sign * 0.103, 0., 0.), sit);
            let planted = start.shins[i].end();
            let rest = if near {
                hip + vec3(sign * 0.3, 0., -0.58)
            } else {
                hip + vec3(sign * 0.1, 0., -0.76)
            };
            // The far knee stays up a little longer and straightens about
            // a fifth of a second after the near one has come to rest.
            let slide = ease((p - 0.4) / 0.6);
            let slide = if near {
                slide
            } else {
                slide.min(ease((self.elapsed - FAR_KNEE_LAG.0) / FAR_KNEE_LAG.1))
            };
            let ankle = planted.lerp(rest.with_y(0.085), slide);
            let pole = if near {
                vec3(sign * 1.2 * slide, 1. - 0.6 * slide, -1.)
            } else {
                vec3(sign * 0.25 * slide, 1., -1.)
            };
            let knee = crate::injury::knee(hip, ankle, 0.4, pole.normalize());
            let knee = leg_end(hip, knee);
            let ankle = leg_end(knee, ankle);
            f.thighs[i] = Limb::between(hip, knee);
            f.shins[i] = Limb::between(knee, ankle);
            // Arms: in to the chest, then open onto the ground.
            let socket = f.arms.transform_point(shoulder(sign));
            let spine = f.chest.rotation * Vec3::Y;
            let out = (f.chest.rotation * Vec3::X * sign)
                .with_y(0.)
                .normalize_or(Vec3::X * sign);
            let along = spine.with_y(0.).normalize_or(Vec3::Z);
            let (elbow_rest, hand_rest) = if near {
                let elbow = socket + out * 0.27 + along * 0.05;
                (elbow, elbow + out * 0.04 + along * 0.25)
            } else {
                let elbow = socket + out * 0.2 - along * 0.2;
                (elbow, elbow + out * 0.12 - along * 0.23)
            };
            // Over the wound, below the collarbones, not up at the face.
            let guard_elbow = f.chest.transform_point(vec3(sign * 0.21, 0.06, -0.12));
            let guard_hand = f.chest.transform_point(vec3(sign * 0.07, 0.2, -0.2));
            let hold = guard * release;
            let arm = |from: Vec3, guard: Vec3, rest: Vec3| {
                let live = start.arms.transform_point(from);
                let mut at = live.lerp(guard, hold).lerp(rest.with_y(0.), open);
                at.y = at.y.lerp(0.07, open).max(0.055);
                at
            };
            let elbow = arm(start.elbows[i], guard_elbow, elbow_rest);
            let elbow = socket + (elbow - socket).clamp_length_max(0.32);
            let hand = arm(start.hands[i], guard_hand, hand_rest);
            let hand = elbow + (hand - elbow).clamp_length_max(0.32);
            f.elbows[i] = local(&f, elbow);
            f.hands[i] = local(&f, hand);
        }
        f
    }
}

/// How far a standing soldier's stagger step reaches when a full-weight
/// bullet knocks the body off balance.
const STAGGER_STEP: f32 = 0.2;
/// How far, in radians, a full-weight hit tips the trunk over the hips
/// from upright, the flinch's own lean included: a hit from the front or
/// behind, then one from the side, which the spine gives to further.
const STAGGER_TILT: [f32; 2] = [0.19, 0.225];
/// How far, in radians, the head tips back past the trunk on a hit from
/// the front.
const STAGGER_HEAD: f32 = 0.14;

/// A non-lethal hit pushes the body the way the bullet travelled. The
/// weight goes over the struck side and that foot takes a quick step to
/// catch it, then the soldier steps back into place, all inside the flinch.
/// It runs on top of [`FlinchState::apply`]'s turn of the upper body. Leg
/// hits buckle the knee instead, and a soldier lying down has nothing to
/// step with. Only the drawn pose moves; the hit volumes do not.
///
/// [`FlinchState::apply`]: crate::client::wounds::FlinchState::apply
pub(in crate::client) fn stagger(
    flinch: &crate::client::wounds::FlinchState,
    root: &Transform,
    f: &mut Figure,
) {
    use crate::client::wounds::FLINCH_DURATION;
    let weight = match flinch.region {
        Region::Thigh | Region::Shin => return,
        Region::Head => 0.5,
        Region::UpperArm | Region::Forearm => 0.6,
        Region::Chest | Region::Abdomen | Region::Pelvis => 1.,
    } * (1. - f.prone);
    let u = flinch.elapsed / FLINCH_DURATION;
    let inverse = root.rotation.inverse();
    let push = (inverse * flinch.dir).with_y(0.).normalize_or_zero();
    if weight <= 0. || !(0. ..1.).contains(&u) || push == Vec3::ZERO {
        return;
    }
    let struck = inverse * (flinch.point - root.translation) - f.chest.translation;
    // Sideways the foot on the side the body goes steps; otherwise the
    // struck side's foot, whose shoulder the bullet turned.
    let i = if push.x.abs() > 0.5 {
        usize::from(push.x > 0.)
    } else {
        usize::from(struck.x >= 0.)
    };
    // Out over the first third of the flinch, about 0.15 s, and back over
    // its last.
    let (out, back) = ((u - 0.04) / 0.36, (u - 0.58) / 0.42);
    let step = ease(out) * (1. - ease(back));
    let arc = |t: f32| (std::f32::consts::PI * t.clamp(0., 1.)).sin();
    let lift = 0.045 * arc(out).max(arc(back)) * weight;
    let reach = STAGGER_STEP * weight * step;
    // The hips ride over towards the new base and sink into the catch.
    let shift = push * (0.04 * weight * step + 0.35 * reach) - Vec3::Y * 0.025 * weight * step;
    f.chest.translation += shift;
    f.arms.translation += shift;
    // The bullet moves the shoulders before the feet can: the trunk tips
    // over the hips the way it went at the jolt and stays there through the
    // step, so the sternum trails a hit from the front and a hit from the
    // side rolls the shoulder line away from it. Top up the flinch's lean.
    let mut flinched = *f;
    flinch.apply(root, &mut flinched);
    let lean =
        (flinched.chest.rotation * f.chest.rotation.inverse() * Vec3::Y).angle_between(Vec3::Y);
    let hold = ease(u / 0.18) * (1. - ease(back));
    // A ready stance leans into the rifle. Knocked back, the trunk first
    // undoes that lean, so the tilt is measured from the vertical and the
    // shoulders end up behind the belt rather than over it.
    let up = f.chest.rotation * Vec3::Y;
    let stood = up.dot(push).atan2(up.y) - lean;
    let tilt =
        (STAGGER_TILT[0].lerp(STAGGER_TILT[1], push.x.abs()) + (-stood).max(0.)) * weight * hold;
    let bend = Quat::from_axis_angle(Vec3::Y.cross(push).normalize(), (tilt - lean).max(0.));
    // The head trails the trunk going back, chin up.
    f.look += STAGGER_HEAD * push.z.max(0.) * weight * hold;
    let pelvis = f.chest.translation;
    f.chest.rotation = bend * f.chest.rotation;
    f.arms.translation = pelvis + bend * (f.arms.translation - pelvis);
    f.arms.rotation = bend * f.arms.rotation;
    for leg in 0..2 {
        let hip = f.thighs[leg].at.translation + shift;
        let mut ankle = f.shins[leg].end();
        if leg == i {
            ankle += push * reach + Vec3::Y * lift;
        }
        let (upper, lower) = (f.thighs[leg].length, f.shins[leg].length);
        let ankle = hip + (ankle - hip).clamp_length_max(upper + lower - 0.01);
        let knee = crate::injury::knee(hip, ankle, upper, Vec3::NEG_Z);
        f.thighs[leg] = Limb::between(hip, knee);
        f.shins[leg] = Limb::between(knee, ankle);
    }
}

/// Sample the same limited pose for the hard attachments and the skinned
/// soldier. Skin can skip frames at distance, so advance the limiter here.
/// A second read at the same clock uses the turns already chosen.
fn drawn(c: &Collapse, f: &Figure) -> crate::skeleton::Drivers {
    use super::Joint;
    let mut d = f.drivers();
    d.head = c.pose(&Joint::Head, f);
    d.chest = c.pose(&Joint::Chest, f);
    d.pelvis = c.pose(&Joint::Pelvis, f).rotation;
    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
        d.hips[i] = c.pose(&Joint::Thigh(side), f).translation;
        d.knees[i] = c.pose(&Joint::Shin(side), f).translation;
        let boot = c.pose(&Joint::Boot(side), f);
        d.ankles[i] = boot.translation;
        d.feet[i] = boot.rotation * Quat::from_rotation_y(side * 0.08);
    }
    c.release_hands(&mut d);
    d
}

/// Keep the pads, boots and belt on the solved joints as the spine arches
/// and the legs trail the falling torso.
pub(super) fn dressed(c: &Collapse, f: &Figure) -> impl Fn(&super::Joint) -> Transform {
    use super::Joint;
    let d = drawn(c, f);
    move |joint| match *joint {
        Joint::Pelvis => Transform::from_rotation(d.pelvis),
        Joint::Thigh(side) => {
            let i = usize::from(side > 0.);
            Limb::between(d.hips[i], d.knees[i]).at
        }
        Joint::Shin(side) => {
            let i = usize::from(side > 0.);
            Limb::between(d.knees[i], d.ankles[i]).at
        }
        Joint::Boot(side) => {
            let i = usize::from(side > 0.);
            Transform::from_translation(d.ankles[i])
                .with_rotation(d.feet[i] * Quat::from_rotation_y(-side * 0.08))
        }
        _ => c.pose(joint, f),
    }
}

}

#[cfg(test)]
pub(in crate::client) mod tests {
    use super::*;
    fn struck(region: Region, point: Vec3, dir: Vec3, elapsed: f32) -> Figure {
        let mut f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
        let flinch = crate::client::wounds::FlinchState {
            region,
            elapsed,
            last_trigger: 0.,
            point,
            dir,
        };
        stagger(&flinch, &Transform::IDENTITY, &mut f);
        f
    }

    #[test]
    fn a_body_shot_soldier_staggers_a_step_the_way_the_bullet_went_and_back() {
        use crate::client::wounds::FLINCH_DURATION;
        let rest = struck(Region::Chest, Vec3::ZERO, Vec3::Z, FLINCH_DURATION);
        let ankles = |f: &Figure| [f.shins[0].end(), f.shins[1].end()];
        // From the front into the right chest: the right boot steps back
        // and the left one stays where it stood.
        let peak = struck(
            Region::Chest,
            vec3(0.1, 1.3, -0.15),
            Vec3::Z,
            0.45 * FLINCH_DURATION,
        );
        let [left, right] = ankles(&peak);
        assert!(right.z - ankles(&rest)[1].z > 0.15, "{right}");
        assert!(left.distance(ankles(&rest)[0]) < 1e-3, "{left}");
        assert!(peak.chest.translation.z > rest.chest.translation.z + 0.05);
        // From the left: the right boot steps out to the right.
        let side = struck(
            Region::Abdomen,
            vec3(-0.15, 1.1, 0.),
            Vec3::X,
            0.45 * FLINCH_DURATION,
        );
        assert!(ankles(&side)[1].x - ankles(&rest)[1].x > 0.15);
        // An arm or head hit steps less, a leg hit buckles instead.
        let arm = struck(
            Region::UpperArm,
            vec3(0.2, 1.3, 0.),
            Vec3::Z,
            0.45 * FLINCH_DURATION,
        );
        let step = |f: &Figure| ankles(f)[1].distance(ankles(&rest)[1]);
        assert!(step(&arm) < 0.8 * step(&peak) && step(&arm) > 0.08);
        let leg = struck(
            Region::Thigh,
            vec3(0.1, 0.6, 0.),
            Vec3::Z,
            0.45 * FLINCH_DURATION,
        );
        assert_eq!(ankles(&leg), ankles(&rest));
        // The step lifts the boot and keeps every bone its length; frame to
        // frame at 60 Hz nothing jumps, and it ends back where it began.
        let mut last = ankles(&rest);
        let mut lifted: f32 = 0.;
        for frame in 0..=(FLINCH_DURATION * 60.).ceil() as usize {
            let f = struck(
                Region::Chest,
                vec3(0.1, 1.3, -0.15),
                Vec3::Z,
                frame as f32 / 60.,
            );
            for leg in 0..2 {
                assert!((f.thighs[leg].length - 0.4).abs() < 0.01);
                assert!((f.shins[leg].length - 0.4).abs() < 0.01);
                assert!(f.thighs[leg].end().distance(f.shins[leg].at.translation) < 1e-3);
            }
            let now = ankles(&f);
            assert!(
                now[1].distance(last[1]) < 0.035,
                "frame {frame}: {} to {}",
                last[1],
                now[1]
            );
            lifted = lifted.max(now[1].y - ankles(&rest)[1].y);
            last = now;
        }
        assert!(
            lifted > 0.03,
            "the boot skids instead of stepping: {lifted}"
        );
        assert!(last[1].distance(ankles(&rest)[1]) < 1e-3);
    }

    #[test]
    fn a_staggering_trunk_bends_over_the_hips_the_way_the_bullet_went() {
        use crate::client::wounds::{FLINCH_DURATION, FlinchState};
        let pose = |point: Vec3, dir: Vec3, elapsed: f32| {
            let mut f = Figure::new(&Rig::new(STAND_HEIGHT, 0., 0.), 0., Vec3::ZERO, 0.);
            let flinch = FlinchState {
                region: Region::Chest,
                elapsed,
                last_trigger: 0.,
                point,
                dir,
            };
            flinch.apply(&Transform::IDENTITY, &mut f);
            stagger(&flinch, &Transform::IDENTITY, &mut f);
            f
        };
        let sternum =
            |f: &Figure| f.chest.transform_point(vec3(0., 0.42, -0.1)) - f.chest.translation;
        // A side hit moves the sternum 9 cm and bends the trunk 11 degrees through the step.
        let (point, dir) = (vec3(-0.15, 1.3, 0.), Vec3::X);
        let rest = pose(point, dir, FLINCH_DURATION);
        for u in [0.18, 0.3, 0.45] {
            let f = pose(point, dir, u * FLINCH_DURATION);
            let lead = (sternum(&f) - sternum(&rest)).dot(dir);
            let up = |f: &Figure| (f.chest.rotation * Vec3::Y).reject_from(Vec3::Y.cross(dir));
            let bend = up(&f).angle_between(up(&rest)).to_degrees();
            assert!(
                (0.083..0.1).contains(&lead),
                "{dir} at {u}: the sternum leads by {lead} m"
            );
            assert!(
                (11. ..13.).contains(&bend),
                "{dir} at {u}: the trunk bends {bend} degrees"
            );
        }
        // At peak front recoil the shoulders sit 6-8 cm behind the pelvis.
        // The trunk tilts about 10 degrees past vertical and the head tips back farther.
        let (point, dir) = (vec3(0.1, 1.3, -0.15), Vec3::Z);
        let rest = pose(point, dir, FLINCH_DURATION);
        let nod = |f: &Figure| (f.head().rotation * Vec3::NEG_Z).y.asin().to_degrees();
        for u in [0.18, 0.3, 0.45] {
            let f = pose(point, dir, u * FLINCH_DURATION);
            let shoulders = [-1., 1.].map(|side| f.arms.transform_point(shoulder(side)));
            let behind = ((shoulders[0] + shoulders[1]) / 2. - f.chest.translation).dot(dir);
            assert!(
                (0.06..0.08).contains(&behind),
                "at {u}: the shoulders are {behind} m behind the pelvis"
            );
            let up = f.chest.rotation * Vec3::Y;
            let tilt = up.dot(dir).atan2(up.y).to_degrees();
            assert!(
                (9. ..12.).contains(&tilt),
                "at {u}: the trunk tilts {tilt} degrees"
            );
            let chin = nod(&f) - nod(&rest);
            assert!(
                (5. ..10.).contains(&chin),
                "at {u}: the head tips back {chin} degrees"
            );
        }
    }
    #[test]
    fn reload_exchange_and_throw_respect_arm_limits() {
        use super::super::{AimSpring, actions};
        use crate::sim;
        for (kind, strength) in [
            ("reload", None),
            ("full throw", Some(1.)),
            ("short throw", Some(0.1)),
        ] {
            let mut last: Option<limits::Turns> = None;
            let mut peak = 0f32;
            for frame in 0..=120 {
                let t = frame as f32 / 60.;
                let reload = if strength.is_none() {
                    (sim::RELOAD_SECONDS - t).max(0.)
                } else {
                    0.
                };
                let mut f = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, reload);
                if let Some(strength) = strength {
                    let charge = if t >= 2. { 0. } else { t.min(strength) };
                    let cooldown = if t < 1. { 0. } else { 2. - t };
                    actions::toss(&mut f, charge, cooldown);
                } else {
                    AimSpring::default().pose(&mut f, 0.);
                }
                check_action(&f);
                let d = f.drivers();
                let now =
                    limits::turns(&d, last.map_or([0.; 2], |old| old.arms.map(|arm| arm.roll)));
                if let Some(old) = last {
                    for i in 0..2 {
                        let (a, b) = (old.arms[i], now.arms[i]);
                        let roll = (b.roll - a.roll + std::f32::consts::PI)
                            .rem_euclid(std::f32::consts::TAU)
                            - std::f32::consts::PI;
                        for (j, delta) in [
                            a.upper.angle_between(b.upper),
                            roll.abs(),
                            (a.flex - b.flex).abs(),
                            a.hand.angle_between(b.hand),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let rate = delta.to_degrees() * 60.;
                            peak = peak.max(rate);
                            assert!(
                                rate <= limits::RATE.to_degrees(),
                                "{kind} frame {frame} arm {i} joint {j} at {rate}°/s"
                            );
                        }
                    }
                }
                last = Some(now);
            }
            println!("{kind} peak {peak:.1}°/s");
        }
    }

    /// Reuse the fall sweep's measurements for actions above the waist.
    pub(in crate::client) fn check_action(f: &Figure) {
        for (name, i, v, lo, hi) in anatomy(&f.drivers()) {
            if matches!(
                name,
                "elbow flex"
                    | "shoulder extension"
                    | "wrist"
                    | "forearm twist"
                    | "spine twist"
                    | "neck yaw"
                    | "neck pitch"
            ) {
                assert!(
                    (lo..=hi).contains(&v),
                    "{name} {i}: {v:.2}° outside {lo}..{hi}"
                );
            }
        }
    }

    /// Every anatomical angle of a drawn frame that the limits bound, in
    /// degrees, measured from the solved skeleton.
    fn anatomy(d: &crate::skeleton::Drivers) -> Vec<(&'static str, usize, f32, f32, f32)> {
        use crate::skeleton::*;
        let b = solve(d);
        let at = |i: usize| b[i].translation;
        let chest = d.chest.rotation;
        let pelvis = d.pelvis * chest;
        let mut out = Vec::new();
        let slack = 1.5;
        for (i, side) in [-1f32, 1.].into_iter().enumerate() {
            let [hip, knee, foot] = [
                [UPPERLEG01_L, LOWERLEG01_L, FOOT_L],
                [UPPERLEG01_R, LOWERLEG01_R, FOOT_R],
            ][i];
            let thigh = (at(knee) - at(hip)).normalize();
            let shin = (at(foot) - at(knee)).normalize();
            out.push((
                "knee flex",
                i,
                thigh.angle_between(shin).to_degrees(),
                0.,
                140. + slack,
            ));
            let local = pelvis.inverse() * thigh;
            let flex = (-local.z).atan2(-local.y).to_degrees();
            out.push(("hip flex", i, flex, -15. - slack, 120. + slack));
            let out_deg = (local.x * side).clamp(-1., 1.).asin().to_degrees();
            out.push(("hip abduction", i, out_deg, -25. - slack, 45. + slack));
            let kv =
                Quat::from_rotation_arc(Vec3::NEG_Y, local).inverse() * (pelvis.inverse() * shin);
            if thigh.angle_between(shin) > 15f32.to_radians() {
                let turn = (kv.x * side).atan2(kv.z).to_degrees();
                out.push(("hip turn at the knee", i, turn, -40. - slack, 40. + slack));
            }
            let up = -shin;
            let toe = d.feet[i] * Vec3::NEG_Z;
            out.push((
                "ankle",
                i,
                90. - toe.angle_between(up).to_degrees(),
                -45. - slack,
                20. + slack,
            ));
            let lateral = d.feet[i] * Vec3::X;
            let roll = lateral.dot(up).clamp(-1., 1.).asin().to_degrees();
            out.push(("ankle roll", i, roll, -20. - slack, 20. + slack));

            let [upper, lower, wrist] = [
                [UPPERARM01_L, LOWERARM01_L, WRIST_L],
                [UPPERARM01_R, LOWERARM01_R, WRIST_R],
            ][i];
            let arm = (at(lower) - at(upper)).normalize();
            let fore = (at(wrist) - at(lower)).normalize();
            out.push((
                "elbow flex",
                i,
                arm.angle_between(fore).to_degrees(),
                0.,
                145. + slack,
            ));
            let back = (chest.inverse() * arm).z.asin().to_degrees();
            out.push(("shoulder extension", i, back, -90., 50. + slack));
            let bend = fore
                .angle_between(b[wrist].rotation * forearm(side))
                .to_degrees();
            out.push(("wrist", i, bend, 0., 71. + slack));
            let most = 80.;
            if arm.angle_between(fore) > 30f32.to_radians()
                && let Some(twist) = limits::forearm_twist(side, arm, fore, b[wrist].rotation)
            {
                out.push((
                    "forearm twist",
                    i,
                    twist.to_degrees(),
                    -most - slack,
                    most + slack,
                ));
            }
        }
        let q = chest.inverse() * d.pelvis * chest;
        let twist = (2. * q.y.atan2(q.w)).to_degrees();
        let twist = (twist + 180.).rem_euclid(360.) - 180.;
        out.push(("spine twist", 0, twist, -45. - slack, 45. + slack));
        let (yaw, pitch, _) = (chest.inverse() * d.head.rotation).to_euler(EulerRot::YXZ);
        out.push(("neck yaw", 0, yaw.to_degrees(), -70. - slack, 70. + slack));
        out.push((
            "neck pitch",
            0,
            pitch.to_degrees(),
            -45. - slack,
            45. + slack,
        ));
        out
    }
}
