use crate::character_profile::{Gait, Idle, Movement, Turn, standard};
use crate::sim::material::Base;
use crate::sim::{Hit, Player, Range, Shot};
use avian3d::prelude::Collider;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub fn station([x, z]: [f32; 2]) -> Transform {
    Transform::from_xyz(x, 0., z).looking_at(Vec3::ZERO, Vec3::Y)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Region {
    Head,
    Chest,
    Abdomen,
    Pelvis,
    UpperArm,
    Forearm,
    Thigh,
    Shin,
}
impl Region {
    pub fn bit(self, right: bool) -> u16 {
        let side = if right
            && matches!(
                self,
                Self::UpperArm | Self::Forearm | Self::Thigh | Self::Shin
            ) {
            4
        } else {
            0
        };
        1 << (self as u16 + side)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Head => "Head",
            Self::Chest => "Chest",
            Self::Abdomen => "Abdomen",
            Self::Pelvis => "Pelvis",
            Self::UpperArm => "Upper arm",
            Self::Forearm => "Forearm",
            Self::Thigh => "Thigh",
            Self::Shin => "Lower leg",
        }
    }
    pub fn damage(self) -> u8 {
        match self {
            Self::Head => 100,
            Self::Chest => 100,
            Self::Abdomen => 60,
            Self::Pelvis => 55,
            Self::UpperArm => 30,
            Self::Forearm => 25,
            Self::Thigh => 40,
            Self::Shin => 30,
        }
    }
}

/// The leg a soldier favours after a wound to it, so everyone sees them
/// limp on the right side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Limp {
    #[default]
    None,
    Left,
    Right,
}
impl Limp {
    /// The two bits a snapshot carries it in.
    pub fn bits(self) -> u32 {
        self as u32
    }
    pub fn from_bits(bits: u32) -> Self {
        match bits & 3 {
            1 => Self::Left,
            2 => Self::Right,
            _ => Self::None,
        }
    }
    /// Left then right: 1 for the hurt leg, -1 for the sound leg that
    /// takes its weight, 0 for both when not limping.
    pub fn legs(self) -> [f32; 2] {
        match self {
            Self::None => [0., 0.],
            Self::Left => [1., -1.],
            Self::Right => [-1., 1.],
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Health {
    pub hp: u8,
    pub wounds: u16,
    pub hits: u8,
    pub last: Option<Region>,
    pub arms: u8,
    pub legs: u8,
    /// The leg the latest thigh or shin wound struck, until it is treated.
    pub limp: Limp,
    /// Ticks of spawn protection left (#195). While above zero nothing hurts.
    pub shield: u16,
}
impl Default for Health {
    fn default() -> Self {
        Self {
            hp: 100,
            wounds: 0,
            hits: 0,
            last: None,
            arms: 0,
            legs: 0,
            limp: Limp::None,
            shield: 0,
        }
    }
}
impl Health {
    /// Whether spawn protection still absorbs damage.
    pub fn shielded(self) -> bool {
        self.shield > 0
    }
    /// Blast damage with no wound site. False when it did no harm.
    pub fn blast(&mut self, amount: u8) -> bool {
        if self.hp == 0 || self.shielded() || amount == 0 {
            return false;
        }
        self.hp = self.hp.saturating_sub(amount);
        self.hits += 1;
        true
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn wound(&mut self, region: Region, right: bool) {
        self.damage(region, right, region.damage());
    }
    /// A wound from a bullet that kept only `energy` of its muzzle energy.
    pub fn wound_with(&mut self, region: Region, right: bool, energy: f32) {
        let amount = (region.damage() as f32 * energy.max(0.))
            .round()
            .clamp(1., 255.);
        self.damage(region, right, amount as u8);
    }
    /// A drop under `safe` metres, normally [`SAFE_FALL`], does no harm
    /// (#518); from there the injury grows over [`HARMFUL_FALL`] more
    /// metres until the drop kills.
    pub fn land(&mut self, drop_m: f32, safe: f32, right: bool) {
        if drop_m < safe {
            return;
        }
        let damage = if drop_m >= safe + HARMFUL_FALL {
            100
        } else {
            let per_m = (99. - 12.) / HARMFUL_FALL;
            (12. + (drop_m - safe) * per_m).round().min(99.) as u8
        };
        self.damage(Region::Shin, right, damage);
    }
    fn damage(&mut self, region: Region, right: bool, amount: u8) {
        if self.hp == 0 || self.shielded() {
            return;
        }
        self.wounds |= region.bit(right);
        self.hp = self.hp.saturating_sub(amount);
        self.hits += 1;
        self.last = Some(region);
        match region {
            Region::UpperArm | Region::Forearm => self.arms += 1,
            Region::Thigh | Region::Shin | Region::Pelvis => self.legs += 1,
            _ => {}
        }
        // A pelvis wound slows the soldier but favours neither leg.
        if matches!(region, Region::Thigh | Region::Shin) {
            self.limp = if right { Limp::Right } else { Limp::Left };
        }
    }
    pub fn pace(self) -> f32 {
        match self.legs {
            0 => 1.,
            1 => 0.75,
            _ => 0.55,
        }
    }
    pub fn steadiness(self) -> f32 {
        match self.arms {
            0 => 1.,
            1 => 0.58,
            _ => 0.36,
        }
    }
    /// Back to full health, as an admin's `/heal` does. Never revives.
    pub fn restore(&mut self) -> bool {
        if self.hp == 0 {
            return false;
        }
        *self = Self {
            shield: self.shield,
            hits: self.hits,
            ..Self::default()
        };
        true
    }
    pub fn needs_treatment(self) -> bool {
        self.hp > 0 && (self.hp < 100 || self.arms > 0 || self.legs > 0)
    }
    /// Field medic treatment: restores +40 HP (capped at 100) and stabilizes one
    /// limb injury (legs first for mobility, then arms for steadiness). Never
    /// revives a dead (`hp == 0`) player or wastes a kit on an uninjured player.
    pub fn treat(&mut self) -> bool {
        if !self.needs_treatment() {
            return false;
        }
        self.hp = self.hp.saturating_add(40).min(100);
        if self.legs > 0 {
            self.legs -= 1;
            if self.legs == 0 {
                self.limp = Limp::None;
            }
        } else if self.arms > 0 {
            self.arms -= 1;
        }
        if self.hp == 100 && self.legs == 0 && self.arms == 0 {
            self.wounds = 0;
        }
        true
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Strike {
    pub region: Region,
    pub damage: u8,
    pub remaining: u8,
    pub count: u8,
}
impl Strike {
    /// The bullet struck a spawn-protected body and did no harm (#195).
    /// Every other strike wounds for at least one point.
    pub fn immune(self) -> bool {
        self.damage == 0 && self.remaining > 0
    }
}

/// Drops shorter than this, in metres, do no harm (#518).
pub const SAFE_FALL: f32 = 3.;
/// Metres past the first harmful drop at which a fall kills.
pub const HARMFUL_FALL: f32 = 5.;
pub const CRAWL_STRIDE_MULT: f32 = 3.0;
const CRAWL_CYCLE_DIST: f32 = std::f32::consts::TAU / (4.8 * CRAWL_STRIDE_MULT);

fn smoothstep(x: f32) -> f32 {
    let u = x.clamp(0., 1.);
    u * u * (3. - 2. * u)
}

/// Returns `(along_dir_meters, lift_fraction)` for a prone crawl limb.
///
/// During the planted stance window `u in [0, duty)`, the local offset sweeps
/// linearly backward at `-1.0 m` per metre of ground travel (`lift == 0.0`),
/// keeping the planted knee or elbow stationary in world space. During
/// `u in [duty, 1)`, the limb lifts slightly and recovers forward.
pub fn crawl_step(stride: f32, side: f32, phase_offset: f32, duty: f32) -> (f32, f32) {
    let side_shift = if side < 0. { 0. } else { std::f32::consts::PI };
    let phase = stride * CRAWL_STRIDE_MULT + side_shift + phase_offset;
    let u = phase.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    if u < duty {
        let along = (0.5 * duty - u) * CRAWL_CYCLE_DIST;
        (along, 0.)
    } else {
        let s = (u - duty) / (1. - duty);
        let along = (-0.5 * duty + smoothstep(s) * duty) * CRAWL_CYCLE_DIST;
        let lift = (s * std::f32::consts::PI).sin();
        (along, lift)
    }
}

pub fn crawl_blend(prone: f32, movement: Vec3) -> f32 {
    let ground_speed = movement.xz().length() * 3.;
    (prone * (ground_speed / 0.30).clamp(0., 1.)).clamp(0., 1.)
}

/// Local elbow position inside `Joint::Arms` during prone crawling.
/// Coordinates contralaterally with the opposite leg (`phase_offset = PI`) and
/// uses a compact planted pull (`duty = 0.30`) so the rifle stays steady.
pub fn crawl_elbow(side: f32, prone: f32, stride: f32, movement: Vec3) -> Vec3 {
    let rest = vec3(side * 0.238, 0.214, -0.21);
    let blend = crawl_blend(prone, movement);
    if blend <= 0. {
        return rest;
    }
    let dir = vec3(movement.x, 0., movement.z).normalize_or_zero();
    if dir == Vec3::ZERO {
        return rest;
    }
    let (along, lift) = crawl_step(stride, side, std::f32::consts::PI, 0.30);
    rest + (dir * along + vec3(side * 0.015 * lift, 0.025 * lift, 0.)) * blend
}

/// Phase per metre while crawling and side-stepping.
const SHORT_STEP_RATE: f32 = 4.8;

/// How far a soldier travels in one gait cycle, two steps, in metres. People
/// speed up mostly by lengthening the stride: about 1.8 steps a second at a
/// slow walk and 2.8 at a sprint. Side steps stay short so the boots never
/// cross, and backward steps are a little shorter than forward ones.
/// `speed` is the velocity in the soldier's frame.
fn gait_cycle(speed: Vec3, prone: f32) -> f32 {
    let ground = vec3(speed.x, 0., speed.z);
    let direction = ground.normalize_or_zero();
    let forward = (0.7 + 0.55 * ground.length().min(5.)) * (1. - 0.15 * direction.z.max(0.));
    let short = std::f32::consts::TAU / SHORT_STEP_RATE;
    forward.lerp(short, (direction.x * direction.x).max(prone))
}

/// Gait phase in radians per metre of ground travel. The simulation advances
/// `Player::stride` by this, and [`walking_step`] plants the boots by it.
pub fn gait_rate(speed: Vec3, height: f32) -> f32 {
    std::f32::consts::TAU / gait_cycle(speed, prone_share(height))
}

/// The most a boot steps up or down onto uneven ground under it, metres:
/// the highest step a soldier climbs without jumping.
const MAX_FOOTING: f32 = 0.36;
/// How high off the ground an ankle still counts as a flat boot's.
const PLANTED: f32 = 0.04;
/// The most the drawn hips drop for a boot to reach ground below the feet:
/// the hit volumes stay standing on the feet, so this is as far as the
/// drawn trunk leaves them. Walking slopes to 20 deg needs no more; a
/// boot that can reach no further (stairs, steeper slopes) stays short.
const MAX_HIP_DROP: f32 = 0.08;
/// The most a boot standing on its ball tips up from the ground under it,
/// radians: as far as its sole bends at the ball. The gait tips a boot
/// 0.66 rad at a walk and 0.89 at a sprint on level ground; people's toes
/// take 50 to 60 deg at push-off. Past it, the toe box would go into a
/// rising slope.
const MAX_TOE_ROLL: f32 = 0.9;
/// How far below the feet the ground under every heel and ball lies when a
/// soldier is in the air. Standing, the player capsule rests on the ground,
/// so some of it is within a few centimetres even on stairs and slopes.
const OFF_THE_GROUND: f32 = 0.1;

/// Ankle to the ball of the foot and to the back of the heel, along the sole.
const BALL: f32 = 0.13;
const HEEL: f32 = 0.06;
const ANKLE: f32 = 0.066;
/// Contact point at the ball of the foot, relative to the ankle.
pub const BOOT_BALL: Vec3 = vec3(0., -ANKLE, -BALL);
/// Where the rear boot of a crouch stands on its toe cap, from its ankle.
pub const BOOT_TOE_CAP: Vec3 = vec3(0., -ANKLE, -CROUCH_TOE);
/// The heel and ball of a boot's sole, from its ankle.
const SOLE: [Vec3; 2] = [vec3(0., -ANKLE, HEEL), BOOT_BALL];
/// Ankle to the tip of the toe cap and to the back of the heel counter,
/// along the sole, as the boot is modelled.
const TOE_TIP: f32 = 0.202;
const HEEL_BACK: f32 = 0.068;
/// The foot's damage volume, inside the boot from heel to toe.
const FOOT_RADIUS: f32 = 0.04;

/// Where the ankle moves, `(forward, up)`, as the boot tips by `pitch` over
/// whichever end of the sole is on the ground: the ball for a raised heel
/// (positive) and the heel for raised toes (negative).
fn foot_roll(pitch: f32) -> (f32, f32) {
    let (sin, cos) = pitch.sin_cos();
    let pivot = if pitch > 0. { BALL } else { -HEEL };
    (
        pivot - pivot * cos + ANKLE * sin,
        pivot * sin + ANKLE * cos - ANKLE,
    )
}

/// How far a shin leans over the boot standing on the ground, radians: 19
/// deg, inside the 20 deg an ankle bends towards the shin. Standing at the
/// ready or walking, the heel rises before the shin leans further, as it
/// does at heel-off in terminal stance (Perry 1992: 10 deg walking).
const STANCE_DORSI: f32 = 0.332;

/// How far a shin leans over a boot in a full crouch, radians: 40 deg,
/// inside the 35-45 deg a loaded ankle bends in a squat or lunge. Moving
/// crouched, the trailing heel rises past it as the knee drops, and the
/// boot stays rolled on its ball as it leaves the ground under a shin near
/// level, rather than swinging flat with the toes folded up at the knee.
const CROUCH_DORSI: f32 = 0.70;

/// How far a boot off the ground points its toes down past square to the
/// shin, and up towards it, radians: 30 and 20 deg. People push off a
/// walk with the ankle 15-20 deg extended and a jog 20-30 deg, and bring
/// the foot back to about square, at most 10-20 deg flexed, through the
/// swing (Perry 1992; Novacheck 1998).
const SWING_PLANTAR: f32 = 0.52;
const SWING_DORSI: f32 = 0.35;

/// The boot's `pitch` turned about the ankle into the human range of the
/// shin from `knee` to `ankle`, `dorsi` at most towards it, while it is
/// off the ground, no further than
/// keeps its heel and ball off it. A boot on the ground keeps its pitch,
/// and one leaving it turns in over its first centimetre of clearance.
fn swinging_ankle(pitch: f32, knee: Vec3, ankle: Vec3, dorsi: f32) -> f32 {
    let shin = ankle - knee;
    let lean = shin.z.atan2(-shin.y);
    let low = |p: f32| {
        SOLE.map(|s| ankle.y + (Quat::from_rotation_x(-p) * s).y)
            .into_iter()
            .fold(f32::MAX, f32::min)
    };
    let floor = low(pitch).min(0.);
    let off = smoothstep((low(pitch) - 0.001) / 0.01);
    let target = pitch.lerp(pitch.clamp(lean - dorsi, lean + SWING_PLANTAR), off);
    if low(target) >= floor {
        return target;
    }
    let (mut clear, mut past) = (pitch, target);
    for _ in 0..12 {
        let mid = 0.5 * (clear + past);
        if low(mid) >= floor {
            clear = mid;
        } else {
            past = mid;
        }
    }
    clear
}

/// The ground a boot covers while planted, the length of a whole cycle and
/// the share of it each boot stands. A boot lets go before a sidestep would
/// bring the boots together, or a backward one would overreach the leg.
fn stance(speed: Vec3) -> (f32, f32, f32) {
    let ground = vec3(speed.x, 0., speed.z);
    let direction = ground.normalize_or_zero();
    let pace = ground.length().min(5.);
    let forward = (-direction.z).max(0.);
    let cycle = gait_cycle(speed, 0.);
    // A walk keeps each boot down for more than half the cycle, landing
    // ahead of the hips on a nearly straight leg and leaving well behind.
    let walk = smoothstep(pace / 0.8) * (1. - ((pace - 1.5) / 1.5).clamp(0., 1.));
    // A run is on the ground for less of its stride: it lands nearer the
    // hips on a bent knee.
    let run = ((pace - 1.3) / 2.).clamp(0., 1.);
    let reach = 0.46 + (0.04 + 0.05 * pace + 0.16 * walk - 0.19 * run) * forward;
    let planted = reach
        .min(0.2356 / direction.x.abs().max(0.01))
        .min(0.58 * cycle);
    (planted, cycle, planted / cycle)
}

/// How the pelvis turns and tilts through a stride, in the soldier frame.
/// From the CMU walk 16_15: it turns 0.066 rad, most to the left 63% of the
/// way through the cycle from the left heel strike. A jog turns more, and
/// tilts 0.094 rad less 0.023 per m/s over 1 m/s, the right hip highest at
/// that strike. A walk's tilt is [`Figure::with_aim`]'s mid-stance roll
/// instead, so the two never stack.
pub fn pelvis_swing(stride: f32, speed: Vec3, crouch: f32, prone: f32) -> Quat {
    use std::f32::consts::TAU;
    let (t, moving, faster) = gait_clock(stride, speed, crouch, prone);
    let turn = (0.066 + 0.013 * faster) * (t - TAU * 0.627).cos();
    let jog = smoothstep((faster - 0.5) / 1.);
    let tilt = (0.094 - 0.023 * faster) * jog * (t - TAU * 0.017).cos();
    Quat::from_rotation_y(turn * moving) * Quat::from_rotation_z(tilt * moving)
}

/// How far the shoulders roll through a stride, the right one up positive:
/// 0.032 rad in the CMU walk, highest 16% of the way from the left heel
/// strike, against the pelvis.
pub fn shoulder_roll(stride: f32, speed: Vec3, crouch: f32, prone: f32) -> f32 {
    use std::f32::consts::TAU;
    let (t, moving, _) = gait_clock(stride, speed, crouch, prone);
    0.032 * (t - TAU * 0.159).cos() * moving
}

/// Where a stride is from the left heel strike in radians, how much of the
/// gait shows and how far the pace is above a walk.
fn gait_clock(stride: f32, speed: Vec3, crouch: f32, prone: f32) -> (f32, f32, f32) {
    use std::f32::consts::PI;
    let pace = speed.xz().length();
    let moving = smoothstep(pace / 0.36) * (1. - prone) * (1. - 0.5 * crouch);
    // The left boot strikes at `stride` = -PI * duty (see `walking_step`).
    let t = stride + PI * stance(speed).2;
    (t, moving, (pace - 1.).clamp(0., 1.5))
}

/// The ankle's offset from rest and the boot's pitch, toes down positive.
/// The planted sole cancels ground travel: it lands on the heel, flattens,
/// then peels off over the ball. The swinging foot folds up behind the body
/// and reaches for the next footprint. `hips` is how far back the hips sit.
/// A crouched soldier steps out in front, which keeps the low knees off the
/// floor.
/// How much of its stance a hurt leg gives up, and the sound leg takes on:
/// the hurt boot is down 10-13% less long than the sound one from a slow
/// walk to a run, inside the 10-20% of an antalgic gait. More would stretch
/// the sound leg past its reach at toe-off.
const LIMP_SHARE: f32 = 0.08;

/// `limp` is 1 for a hurt leg, -1 for the sound one and 0 when not limping.
fn walking_step(
    stride: f32,
    side: f32,
    speed: Vec3,
    hips: f32,
    crouch: f32,
    limp: f32,
) -> (Vec3, f32) {
    use std::f32::consts::{PI, TAU};
    let ground = vec3(speed.x, 0., speed.z);
    let direction = ground.normalize_or_zero();
    let pace = ground.length().min(5.);
    let lateral = direction.x.abs();
    // Only a forward step rolls from heel to toe.
    let forward = (-direction.z).max(0.);
    let (reach, cycle, even) = stance(speed);
    // Limping, the hurt boot lands on time but leaves early, and the sound
    // boot lands that much sooner and stays down that much longer. Both
    // double supports keep their length, the sound step shortens, and each
    // planted boot still moves with the ground.
    let favour = limp * LIMP_SHARE * even;
    let early = (-favour).max(0.);
    let planted = reach - favour * cycle;
    let duty = even - favour;
    let phase = (stride + if side < 0. { PI } else { 0. }).rem_euclid(TAU);
    let u = phase / TAU;
    let t = (u - 0.5 + even * 0.5 + early).rem_euclid(1.);
    let run = ((pace - 1.3) / 2.).clamp(0., 1.) * (1. - crouch);
    // The boot lands closer to the hips than it leaves them; a runner's
    // much closer, on a bent knee, and pushes off further behind.
    let sprint = (pace - 3.3).clamp(0., 1.5);
    let trail = (0.05 * reach + hips + 0.096 * run + 0.05 * sprint).lerp(-0.09, crouch) * forward;
    let front = reach * 0.5 - trail;
    let back = front - planted;
    // A hurt leg pushes off less.
    let push = (0.35 + 0.12 * pace) * (1. - 0.6 * crouch) * forward * (1. - 0.25 * limp.max(0.));
    // Heel strike and toe-off as in the CMU walks and runs (subject 16): a
    // walk lands on the heel with the toes up 20 degrees, a run flatter.
    let strike = -(0.4 - 0.05 * pace).max(0.2).lerp(0.14, run) * forward;

    let (along, lift, pitch, clear) = if t < duty {
        let s = t / duty;
        let pitch = strike * (1. - smoothstep(s / 0.2)) + push * smoothstep((s - 0.5) / 0.5);
        let (ahead, up) = foot_roll(pitch);
        (front - t * cycle + ahead * forward, up, pitch, 0.)
    } else {
        let s = (t - duty) / (1. - duty);
        let (off, on) = (foot_roll(push), foot_roll(strike));
        let ease = smoothstep(s);
        let from = back + off.0 * forward;
        let to = front + on.0 * forward;
        // Leave and meet the ground at its speed, so the boot does not
        // skim forward as it lands or swing straight through after it
        // lifts: it trails behind first and settles back onto the print.
        // A crouch keeps its low knees clear and trails less.
        let carry = -forward * (cycle - planted) * (1. - 0.6 * crouch);
        let follow = carry * s * (1. - s) * (1. - 2. * s);
        // Heels rise early in the swing, and higher the faster the run.
        let high = 0.075
            + 0.055 * (pace / 3.).min(1.)
            + 0.065 * (pace - 1.3).max(0.) * (1. - crouch) * forward
            + 0.06 * run * forward;
        // The heel kicks up early and the boot comes through low, more so
        // the faster the run, so the knee does not climb as it passes.
        // Extend through the ball before the knee folds. The extra reach
        // starts and ends at zero velocity, wholly in the airborne arc.
        let push_off = (PI * (s / 0.42).min(1.)).sin().powi(2) * run * forward;
        let arc = (PI * s.powf(1. - (0.25 + 0.2 * run) * forward))
            .sin()
            .powi(2);
        // A walking ankle peaks early and recovers over the following
        // fifth of a second. A runner holds the heel up for a later kick.
        // A runner's recovering boot comes up under the shin instead once
        // the toes are off: 15-20 deg less pointed by the time the knee
        // passes the hip.
        let early =
            (PI * (s / 0.49).min(1.)).sin().powi(2) * (1. - run * smoothstep((s - 0.1) / 0.12));
        let kick = push.lerp(strike, smoothstep(s / 0.79))
            + early * (0.65 - 0.08 * pace).max(0.) * (1. - crouch) * forward;
        let walk = (1. - smoothstep(run)) * forward * (1. - crouch);
        let peak = push + 0.30 * smoothstep(s / 0.13);
        let recover =
            peak.lerp(0., smoothstep((s - 0.13) / 0.40)) + strike * smoothstep((s - 0.53) / 0.35);
        let pitch = kick.lerp(recover, walk);
        // The heel stays up while the leg reaches through, then comes down
        // onto the ground instead of skimming in over it.
        let land = (0.035 + 0.02 * run)
            * forward
            * (1. - 0.5 * crouch)
            * (PI * ((s - 0.5) / 0.5).max(0.)).sin();
        let up = off.1.lerp(on.1, ease) + arc * (1. - 0.67 * lateral) * high + land;
        // As the toes come through, lower the ankle with them instead
        // of vaulting the whole boot over the ground.
        let through = smoothstep((s - 0.26) / 0.16) * smoothstep((0.76 - s) / 0.2);
        let up = up.lerp(up.min(foot_roll(pitch.max(0.)).1 + 0.066), walk * through);
        // Toes down, the ankle rides at least high enough to clear the ball.
        // The swinging boot bows out round the planted one as it passes,
        // keeping inner knees 4-6 cm apart without moving planted boots.
        let clear = 0.028 * (PI * s).sin().powi(2) * forward;
        (
            from.lerp(to, ease) + follow - 0.104 * push_off,
            (up - 0.072 * push_off).max(foot_roll(pitch.max(0.)).1),
            pitch,
            clear,
        )
    };
    // Limit only the airborne sweep, after the boot has lifted.
    // Walking forward the boots come in under the hips, about 12 cm
    // apart, from the wider stance at rest.
    let width = side * ((lateral * 0.25).min(0.115) - 0.08 * forward + clear);
    let x = direction.x * along;
    let edge = (x.abs() - 0.12).max(0.);
    let roll = edge / (0.06 + edge);
    let sweep = x.signum() * (x.abs().min(0.12) + 0.06 * roll);
    let moving = smoothstep(ground.length() / 0.36);
    (
        vec3(sweep + width, lift, direction.z * along) * moving,
        pitch * moving,
    )
}

/// How far a soldier standing on the spot has settled into a ready stance:
/// 1 still, 0 from a slow walk on, and never lying down.
fn ready_stance(speed: Vec3, prone: f32) -> f32 {
    (1. - smoothstep(speed.xz().length() / 0.5)) * (1. - prone)
}

/// How far the muzzle dips at rest, in radians: a low ready.
pub const LOW_READY: f32 = 0.2;
const WALK_DIP: f32 = 0.045;

/// How far the rear boot of a crouch tips onto the toe cap, toes down, radians.
const CROUCH_HEEL: f32 = 0.86;
const CROUCH_TOE: f32 = 0.228;
/// Keep the instep fade for the walking boot independent of the static pose.
const INSTEP_FADE: f32 = 0.40;

/// How far the low ready straightens the trunk back from the standing
/// chest's forward tilt, radians: it stands within 3 deg of upright.
const READY_UPRIGHT: f32 = 0.065;

/// The least the chest leans forward from upright with the rifle
/// shouldered, standing or stepping any way, radians: the hip to neck line
/// then leans 14-15 deg, nose over the toes and shoulders ahead of the
/// hips, the aggressive stance of combat marksmanship (10-15 deg) rather
/// than a target shooter's sway back. The radio pack stands furthest out
/// behind the shoulder blades, so a smaller lean draws the back upright.
const AIM_LEAN: f32 = 0.222;

/// How far the head pitches down from level with the rifle shouldered or
/// prone, radians. At rest the eyes look level (Frankfort
/// plane within 5 deg of horizontal).
const HEAD_DIP: f32 = 0.08;

/// The rest head's Frankfort plane (ear canal to lower orbit rim) tilts
/// this far nose-down in the scanned faces, radians; level at rest.
const FRANKFORT_REST: f32 = 0.038;

/// The share of an aim's pitch the chest takes; the arms take it all.
pub const CHEST_LOOK: f32 = 0.3;

/// Where a prone soldier's knee rests, in the soldier frame; `side` is -1
/// left, 1 right. The left leg lies out behind the hip and the firing-side
/// knee is drawn up beside the body, about 51 deg out from it, as in a
/// relaxed firing position. [`prone_knee`] puts it at the thigh's length.
fn prone_knee_rest(side: f32) -> Vec3 {
    if side < 0. {
        vec3(-0.135, 0.090, 0.412)
    } else {
        vec3(0.398, 0.085, 0.232)
    }
}

/// A prone thigh and shin, about the skinned ones long.
const PRONE_THIGH: f32 = 0.4;
const PRONE_SHIN: f32 = 0.4;

/// How the lying pelvis turns toward the drawn-up right knee: a yaw, and a
/// roll onto the left hip, the right hip up. Drawing a knee up beside a
/// flat pelvis turns the hip out 66 deg, past the 40-60 deg people reach
/// (AAOS 45). 16 deg of roll, with the knee drawn 23 deg less far, brings
/// it to 39. The spine takes the roll well inside its 45 deg of twist.
const PRONE_YAW: f32 = 0.14;
const PRONE_ROLL: f32 = 0.28;

/// How far the pelvis yaws and rolls each way crawling ahead or back. A
/// thigh of fixed length draws its knee 0.2 m along the ground only by
/// swinging out round the hip; the pelvis turning 17 deg and rolling 24
/// deg after it keeps that hip inside 45 deg of abduction and turn, the
/// trunk inside its 30 deg of side bend and 45 of twist.
const CRAWL_YAW: f32 = 0.30;
const CRAWL_ROLL: f32 = 0.42;

/// Which knee is drawn up, -1 the left, 1 the right, `blend` of the way
/// from lying still (the right) to crawling along `dir`, where the right
/// knee is furthest toward the head as its push starts. Crawling sideways
/// draws neither knee up, so the pelvis keeps its rest.
fn crawl_drawn(stride: f32, blend: f32, dir: Vec3) -> f32 {
    let ahead = -dir.z;
    let drawn = -(stride * CRAWL_STRIDE_MULT).cos();
    1f32.lerp(drawn * ahead.signum(), blend * ahead.abs())
}

/// The lying pelvis, `share` of the way from the rest of a left knee drawn
/// up (-1) to that of the right knee (1).
fn prone_pelvis(share: f32) -> Quat {
    Quat::from_rotation_y(PRONE_YAW * share) * Quat::from_rotation_z(PRONE_ROLL * share)
}

/// Crawling ahead or back, each knee cycles about this far from its rest,
/// left then right: the straight left leg's from ahead of it, the drawn-up
/// right knee's from behind it, so neither hip swings out past 45 deg.
const PRONE_CRAWL_KNEE: [Vec3; 2] = [Vec3::new(0., 0., -0.10), Vec3::new(0., 0., 0.07)];

/// Crawling sideways, each knee cycles about this far from its rest, left
/// then right: the drawn-up right knee in toward the body, so its planted
/// push out to the side turns the hip out 45 deg at most, not 80.
const PRONE_CRAWL_SIDE_KNEE: [Vec3; 2] = [Vec3::ZERO, Vec3::new(-0.125, 0., 0.)];

/// How the lying shin turns in from the line of the thigh, seen from above:
/// a little at each knee, then a degree for every degree the thigh is out
/// past 22 deg. A knee bent further in across the ground turns the hip out
/// past its range.
const PRONE_KNEE_GIVE: f32 = 0.12;
const PRONE_TUCK: f32 = 0.45;
const PRONE_TUCK_FROM: f32 = 0.38;

/// How high a lying ankle rests, left then right: each boot on its inside
/// edge and toe cap.
const PRONE_ANKLE: [f32; 2] = [0.075, 0.078];

/// The knee a thigh of [`PRONE_THIGH`] from `hip` reaches at `target`'s
/// height, nearest `target`. Crawling along `dir`, it keeps `target`'s
/// distance along `dir` (a planted knee) and sweeps sideways round the hip.
fn prone_knee(hip: Vec3, target: Vec3, dir: Vec3) -> Vec3 {
    let drop = target.y - hip.y;
    let reach = (PRONE_THIGH * PRONE_THIGH - drop * drop).max(0.).sqrt();
    let flat = (target - hip).with_y(0.);
    let out = if dir == Vec3::ZERO {
        flat.normalize_or(Vec3::Z) * reach
    } else {
        let along = flat.dot(dir).clamp(-0.98 * reach, 0.98 * reach);
        let across = (flat - dir * flat.dot(dir)).normalize_or(Vec3::Y.cross(dir));
        dir * along + across * (reach * reach - along * along).sqrt()
    };
    hip + out + Vec3::Y * drop
}

/// The ankle of a lying shin of [`PRONE_SHIN`] from `knee`, turned in from
/// its thigh by [`PRONE_KNEE_GIVE`], and by [`PRONE_TUCK`] as far as the
/// pelvis is `rolled` onto the other hip, the boot raised by `lift` of a
/// crawling stride.
fn prone_ankle(side: f32, hip: Vec3, knee: Vec3, lift: f32, rolled: f32) -> Vec3 {
    let out = knee - hip;
    let thigh = (side * out.x).atan2(out.z);
    let tuck = PRONE_TUCK * (thigh - PRONE_TUCK_FROM).max(0.) * rolled;
    let heading = thigh - PRONE_KNEE_GIVE - tuck;
    let y = PRONE_ANKLE[usize::from(side > 0.)] + lift * 0.09;
    let drop = y - knee.y;
    let run = (PRONE_SHIN * PRONE_SHIN - drop * drop).max(0.).sqrt();
    knee + vec3(side * run * heading.sin(), drop, run * heading.cos())
}

/// How a prone soldier's boot turns from its standing rest, in the soldier
/// frame, for a shin from `knee` to `ankle`. The foot points away from the
/// shin, the toes turn out and a little down, and the boot rolls onto its
/// inner edge so its side, not the sole, lies along the ground with the
/// toe cap resting on it, not 25-29 mm into it as at 15 deg down.
pub fn prone_boot(side: f32, knee: Vec3, ankle: Vec3) -> Quat {
    let up = (knee - ankle).normalize_or(Vec3::NEG_Z);
    // Out to the side and down, square to the shin, then pointed along it.
    let out = vec3(side * 0.9, -0.09, 0.).reject_from_normalized(up);
    let toe = Quat::from_axis_angle(up.cross(out).normalize_or(Vec3::X), PRONE_POINT)
        * out.normalize_or(Vec3::NEG_Y);
    let back = -toe;
    let rise = up.reject_from_normalized(back).normalize_or(Vec3::Y);
    Quat::from_mat3(&Mat3::from_cols(rise.cross(back), rise, back))
}

/// How far a prone soldier's feet point, in radians past square to the shin.
/// The boot is rigid: pointing it further tips its collar off the trouser
/// leg and opens it.
const PRONE_POINT: f32 = 0.1;

/// How high a prone soldier's elbow joint rests: its upper arm's damage
/// volume just touches the ground.
const PROPPED_ELBOW: f32 = 0.075;

/// Turns an `elbow` between `shoulder` and `wrist` about the line through
/// them to reach `floor` along `up`, by the shortest way round. Arm
/// lengths and the hand stay put. Clamp to the reachable height range.
/// The support glove's pad under the index, off the fore-end socket.
pub const SUPPORT_PAD: Vec3 = Vec3::new(0.001, -0.001, 0.004);

/// Solve the support elbow. Near full reach, where the bend plane is
/// lost, bend it down the chest.
pub fn support_elbow(shoulder: Vec3, wrist: Vec3, elbow: Vec3, down: Vec3) -> Vec3 {
    use crate::skeleton::{FOREARM, UPPER_ARM, elbow as solve};
    let remaining = UPPER_ARM + FOREARM - wrist.distance(shoulder);
    let fade = (1. - remaining / 0.05).clamp(0., 1.);
    let hint = elbow.lerp(shoulder + down * UPPER_ARM, fade * fade * (3. - 2. * fade));
    solve(shoulder, wrist, hint)
}

pub fn prop_elbow(shoulder: Vec3, wrist: Vec3, elbow: Vec3, up: Vec3, floor: f32) -> Vec3 {
    if (elbow.dot(up) - floor).abs() < 1e-5 {
        return elbow;
    }
    let axis = (wrist - shoulder).normalize_or(Vec3::NEG_Y);
    let centre = shoulder + axis * (elbow - shoulder).dot(axis);
    let out = elbow - centre;
    let side = axis.cross(out);
    // The height round the circle is centre + a cos(t) + b sin(t).
    let (a, b) = (out.dot(up), side.dot(up));
    let reach = a.hypot(b);
    let peak = b.atan2(a);
    let gap = ((floor - centre.dot(up)) / reach.max(1e-6))
        .clamp(-1., 1.)
        .acos();
    let wrap = |t: f32| (t + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
    let turn = [peak - gap, peak + gap]
        .map(|t| wrap(t) - std::f32::consts::PI)
        .into_iter()
        .min_by(|x, y| x.abs().total_cmp(&y.abs()))
        .unwrap_or(0.);
    centre + out * turn.cos() + side * turn.sin()
}

/// How far a soldier of this height has gone from a crouch to lying down.
fn prone_share(height: f32) -> f32 {
    smoothstep((1.25 - height) / 0.57)
}

// Local joint transforms are shared by the rendered figure and the hit volumes.
#[derive(Clone, Copy)]
pub struct Rig {
    pub chest: Transform,
    pub arms: Transform,
    pub prone: f32,
    /// 0 standing, 1 crouched.
    crouch: f32,
    /// How far back the hips sit from the feet.
    hips: f32,
    /// Where the soldier looks, up positive, in radians (see [`Rig::looking`]).
    pub look: f32,
    /// The pelvis turn and tilt of the stride, in the soldier frame.
    pub pelvis: Quat,
    /// Left then right: 1 for a hurt leg, -1 for the sound leg (see
    /// [`Limp::legs`]).
    limp: [f32; 2],
}
impl Rig {
    pub fn new(height: f32, lean: f32, drop: f32) -> Self {
        let crouch = ((1.75 - height) / 0.5).clamp(0., 1.);
        let prone = prone_share(height);
        // Lying down, the hips rest on the ground and the chest rises off it
        // onto the elbows, about 28 degrees, so the sights and magazine
        // clear the ground.
        let pelvis = vec3(lean * 0.24, 0.855 - 0.33 * crouch - 0.384 * prone, 0.);
        let roll = Quat::from_rotation_z(-1.16 * lean);
        // At full prone the crouch share is 1 too: 0.46 + 0.545 lifts the chest
        // 28 degrees off the ground.
        let torso = roll * Quat::from_rotation_x(-0.08 - 0.46 * crouch - 0.545 * prone);
        let pivot = vec3(0., 0.446, -0.015);
        let rotation = roll * Quat::from_rotation_x(-drop);
        Self {
            chest: Transform::from_translation(pelvis).with_rotation(torso),
            arms: Transform::from_translation(pelvis + torso * pivot - rotation * pivot)
                .with_rotation(rotation),
            prone,
            crouch,
            hips: 0.,
            look: 0.,
            // Lying down, the pelvis turns toward the drawn-up right leg.
            pelvis: prone_pelvis(prone),
            limp: [0.; 2],
        }
    }

    /// How a crawl turns the lying pelvis from its rest: it rolls onto the
    /// hip away from the knee that draws up and turns toward it, half a
    /// stride each way, as the rest does toward the right knee.
    pub fn crawl_sway(&self, stride: f32, speed: Vec3) -> Quat {
        let blend = crawl_blend(self.prone, speed.clamp_length_max(3.) / 3.);
        if blend <= 0. {
            return Quat::IDENTITY;
        }
        let dir = speed.with_y(0.).normalize_or_zero();
        let share = self.prone * crawl_drawn(stride, blend, dir);
        let yaw = PRONE_YAW.lerp(CRAWL_YAW, blend * dir.z.abs());
        prone_pelvis(self.prone).inverse()
            * Quat::from_rotation_y(yaw * share)
            * Quat::from_rotation_z(PRONE_ROLL.lerp(CRAWL_ROLL, blend * dir.z.abs()) * share)
    }

    /// Walks favouring the leg a [`Limp`] names.
    pub fn limping(mut self, limp: Limp) -> Self {
        self.limp = limp.legs();
        self
    }

    /// Turns the upper body to aim `pitch` radians up (negative down). The
    /// chest takes a share and the arms, and so the rifle, the rest, about
    /// the shoulders; the head takes what is left. Lying down, the chest is
    /// on the ground, so the arms alone follow a smaller range.
    pub fn looking(mut self, pitch: f32) -> Self {
        let pitch = pitch.clamp(-1.1, 1.1) * (1. - 0.6 * self.prone);
        let pivot = vec3(0., 0.446, -0.015);
        self.chest.rotation *= Quat::from_rotation_x(CHEST_LOOK * (1. - self.prone) * pitch);
        let rotation = Quat::from_rotation_x(pitch) * self.arms.rotation;
        let shoulders = self.chest.transform_point(pivot);
        self.arms =
            Transform::from_translation(shoulders - rotation * pivot).with_rotation(rotation);
        self.look = pitch;
        self
    }
    pub fn dummy(h: Health) -> Self {
        Self::new(
            if h.legs > 0 { 1.25 } else { 1.75 },
            0.,
            0.42 * h.arms.min(2) as f32,
        )
    }
    /// Hip, knee and ankle, and the boot's pitch, toes down positive.
    /// `speed` is the velocity in the soldier's frame.
    pub fn leg(&self, side: f32, stride: f32, speed: Vec3) -> ([Vec3; 3], f32) {
        let movement = speed.clamp_length_max(3.) / 3.;
        let start = self.chest.translation + self.pelvis * (Vec3::X * side * 0.103);
        // Standing still, the boots stagger into a ready stance: the support
        // (left) foot forward, the firing foot back and a little wider.
        let ready = ready_stance(speed, self.prone) * (1. - self.crouch);
        let mut rest = vec3(side * (0.14 + 0.08 * self.prone), 0.066, 0.72 * self.prone)
            + vec3(side * 0.03, 0., side * 0.085) * ready;
        // Crouched on the spot, the support boot plants ahead under an
        // upright shin and the firing boot sits back on the toe, heel up
        // and knee low, both wider so the knees open over the boots.
        let kneel = ready_stance(speed, self.prone) * self.crouch;
        let heel_up = CROUCH_HEEL * kneel * side.max(0.);
        // Match the scaled tread at the toe cap. Tipping on the ball
        // puts the toe below ground and bends the ankle past its stop.
        let (ahead, up) = foot_roll(heel_up);
        let toe = CROUCH_TOE - BALL;
        let ahead = ahead + toe * (1. - heel_up.cos());
        let up = up + toe * heel_up.sin();
        let mut pitch = heel_up;
        // Open a fore-aft base under the pack instead of splaying both
        // knees sideways. The rear boot tucks in under the hip, so the rear
        // knee folds well clear of the ground rather than hanging just above it.
        let back = if side < 0. { -0.26 } else { 0.13 };
        rest += vec3(side * 0.045, 0., back) * kneel + vec3(0., up, -ahead);
        let mut foot_stand = if self.prone > 0. || movement.y.abs() > 0.35 / 3. {
            let lift = (stride.cos() * side).max(0.) * movement.length();
            let step = vec3(movement.x * 0.065, movement.y * 0.205, movement.z * 0.205);
            rest + step * stride.sin() * side + Vec3::Y * lift * 0.11
        } else {
            let limp = self.limp[usize::from(side > 0.)];
            let (step, tip) = walking_step(stride, side, speed, self.hips, self.crouch, limp);
            pitch += tip;
            rest + step
        };
        // Keep a trace of bend in the knee. Only a wide side step may draw
        // the leg out a little, which the trousers cover, so that the torso
        // keeps its height.
        let sideways = speed.x.abs() / speed.xz().length().max(0.01);
        let longest = 0.798 + 0.032 * sideways;
        foot_stand = start + (foot_stand - start).clamp_length_max(longest);
        let walk_open =
            smoothstep(speed.xz().length() / 0.4) * (1. - self.prone) * (1. - self.crouch);
        let knee_over = |foot: Vec3| {
            let line = foot - start;
            let bend = (Vec3::NEG_Z.lerp(Vec3::NEG_Y, self.prone)
                + Vec3::X * side * (0.30 * kneel + 0.18 * walk_open))
                .reject_from_normalized(line.normalize())
                .normalize_or_zero();
            start.lerp(foot, 0.5)
                + bend
                    * (0.4f32.powi(2) - line.length_squared() * 0.25)
                        .max(0.)
                        .sqrt()
        };
        let mut knee_stand = knee_over(foot_stand);
        if self.prone <= 0. {
            // A boot on the ground lets its shin lean no further over it
            // than the ankle bends; past that the heel rises and the boot
            // rolls onto its ball, which stays where it stood.
            let dorsi = STANCE_DORSI.lerp(CROUCH_DORSI, self.crouch);
            for _ in 0..3 {
                let shin = foot_stand - knee_stand;
                let lean = shin.z.atan2(-shin.y);
                let low = SOLE
                    .map(|s| foot_stand.y + (Quat::from_rotation_x(-pitch) * s).y)
                    .into_iter()
                    .fold(f32::MAX, f32::min);
                let grounded = 1. - smoothstep((low - 0.001) / 0.01);
                let rolled = pitch.lerp((lean - dorsi).max(pitch), grounded.max(self.crouch));
                if rolled <= pitch + 1e-5 {
                    break;
                }
                let [(a0, u0), (a1, u1)] = [foot_roll(pitch), foot_roll(rolled)];
                foot_stand += vec3(0., u1 - u0, a0 - a1);
                pitch = rolled;
                knee_stand = knee_over(foot_stand);
            }
            let swing = SWING_DORSI.lerp(CROUCH_DORSI, self.crouch);
            let pitch = swinging_ankle(pitch, knee_stand, foot_stand, swing);
            return ([start, knee_stand, foot_stand], pitch);
        }
        let blend = crawl_blend(self.prone, movement);
        let dir = vec3(movement.x, 0., movement.z).normalize_or_zero();
        let (along, crawl_lift) = if blend > 0. && dir != Vec3::ZERO {
            crawl_step(stride, side, 0., 0.50)
        } else {
            (0., 0.)
        };
        // The thigh keeps its length. Its knee lies where it rests, then
        // crawling planted along the way the soldier goes and swept
        // sideways round the hip as far as the thigh reaches.
        let rest = prone_knee(start, prone_knee_rest(side), Vec3::ZERO);
        let flare = crawl_lift * 0.06;
        let i = usize::from(side > 0.);
        let crawl = PRONE_CRAWL_KNEE[i] * dir.z.abs()
            + PRONE_CRAWL_SIDE_KNEE[i] * dir.x.abs()
            + dir * along
            + vec3(side * flare, crawl_lift * 0.055, 0.);
        let mut target = rest + crawl * blend;
        target.y = target.y.max(0.08);
        let knee_prone = prone_knee(start, target, dir);
        // The knee tucks in once the pelvis has rolled half way onto the
        // other hip, not before.
        let rolled = (side * crawl_drawn(stride, blend, dir) * 2. - 1.).max(0.);
        let foot_prone = prone_ankle(side, start, knee_prone, crawl_lift, rolled);
        (
            [
                start,
                knee_stand.lerp(knee_prone, self.prone),
                foot_stand.lerp(foot_prone, self.prone),
            ],
            pitch,
        )
    }
}

/// Where a third-person soldier holds the rifle, in the `Joint::Arms` frame.
pub const RIFLE: Vec3 = Vec3::new(0.123, 0.52, 0.02);
/// How far the rifle moves from [`RIFLE`] when the soldier aims, in the
/// `Joint::Arms` frame: up to the cheek, in under the right eye and back
/// into the shoulder pocket (#717).
pub const AIM_RAISE: Vec3 = Vec3::new(-0.07, 0.13, 0.03);
/// The support hand on the handguard, relative to [`RIFLE`].
pub const SUPPORT: Vec3 = Vec3::new(0., -0.086, -0.535);
/// Third-person grasp, six centimetres back along the handguard.
pub const CARRY_SUPPORT: Vec3 = Vec3::new(-0.009, -0.096, -0.476);
/// The support hand of a prone soldier, propped on the elbow, relative to
/// [`RIFLE`]: further back along the handguard, just ahead of the magazine.
pub const PRONE_SUPPORT: Vec3 = Vec3::new(-0.009, -0.112, -0.463);
/// The firing hand on the pistol grip, relative to [`RIFLE`].
pub const GRIP: Vec3 = Vec3::new(0., -0.134, -0.284);
/// Centre of the gloved palm on the right face of the pistol grip.
pub const PALM: Vec3 = vec3(0.045, -0.161, -0.277);
/// The seated magazine, relative to [`RIFLE`].
pub const MAG: Vec3 = Vec3::new(0., -0.121, -0.404);

/// How far the firing elbow's bend is pushed out and up from where the
/// carry puts it, in the arms frame: at the ready, and with the sights up.
const FLARE: [Vec3; 2] = [Vec3::new(0.12, 0.03, 0.21), Vec3::new(0.20, 0.08, 0.20)];
/// The furthest a closed hand rolls round its grip, in radians.
const MAX_ROLL: f32 = 0.28;
/// How far a clavicle turns up for each degree its upper arm rises past
/// the rest skin's: Rocketbox's clavicles take 0.16-0.26 deg per degree.
const CLAVICLE_FOLLOW: f32 = 0.165;

/// A shoulder joint in the `Joint::Arms` frame; `side` is -1 left, 1 right.
pub fn shoulder(side: f32) -> Vec3 {
    vec3(side * 0.208, 0.446, -0.015)
}

/// The magazine and support hand through a reload, `t` from 0 to 1: the
/// magazine offset and tilt, then the support hand offset and tilt.
pub fn reload_pose(t: f32) -> (Vec3, f32, Vec3, f32) {
    reload_pose_from(t, SUPPORT)
}

/// How far the hand has reached for the magazine and how far the magazine
/// has been pulled from the well. Both go from zero to one and back.
pub fn reload_phases(t: f32) -> (f32, f32) {
    let reach = smoothstep(t / 0.22) * smoothstep((1. - t) / 0.23);
    let pull = smoothstep((t - 0.22) / 0.22) * smoothstep((0.77 - t) / 0.23);
    (reach, pull)
}

/// How far the support wrist turns to hold the magazine, radians.
pub const SUPPORT_TILT: f32 = 0.9;

/// Where the magazine is drawn in the arms frame, turned with the rifle.
pub fn reload_magazine(figure: &Figure) -> Vec3 {
    let pivot = RIFLE + GRIP + figure.raise;
    let mag = RIFLE + figure.raise + reload_pose(figure.reload).0;
    pivot + reload_cant(figure.reload) * (mag - pivot)
}

/// Use the weapon's resting grip for the reach and return. Magazine contact
/// and the timing of the handoff stay the same for every fore-end.
pub fn reload_pose_from(t: f32, support: Vec3) -> (Vec3, f32, Vec3, f32) {
    let (reach, pull) = reload_phases(t);
    let mag = MAG + vec3(-0.06, -0.22, 0.035) * pull;
    let clearance_arc = vec3(-0.028, -0.038, 0.0) * (reach * (1. - reach) * 4.0);
    let hand = support.lerp(mag - Vec3::Y * 0.055, reach) + clearance_arc;
    (mag, -0.28 * pull, hand, SUPPORT_TILT * reach)
}

/// How the rifle turns about its pistol grip through a reload: the
/// magazine well rolls out towards the support hand and the muzzle tips up,
/// so the change happens where the eyes can see it.
pub fn reload_cant(t: f32) -> Quat {
    let w = smoothstep(t / 0.15) * smoothstep((1. - t) / 0.2);
    Quat::from_rotation_z(-0.35 * w) * Quat::from_rotation_x(0.12 * w)
}

/// Progress through a reload from the seconds left on its timer.
pub fn reload_progress(remaining: f32) -> f32 {
    if remaining > 0. {
        (1. - remaining / crate::sim::RELOAD_SECONDS).clamp(0., 1.)
    } else {
        1.
    }
}

/// A leg segment: its joint, turned so the limb runs down local -Y.
#[derive(Clone, Copy)]
pub struct Limb {
    pub at: Transform,
    pub length: f32,
}
impl Limb {
    pub fn between(a: Vec3, b: Vec3) -> Self {
        Self {
            at: Transform::from_translation(a)
                .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, (b - a).normalize())),
            length: a.distance(b),
        }
    }
    pub fn end(&self) -> Vec3 {
        self.at.transform_point(Vec3::NEG_Y * self.length)
    }
}

/// The prop and both hands share one placement, even as the chest
/// pitches into a crouch and the eyes move relative to the shoulders.
#[derive(Clone, Copy)]
pub struct OpticsHold {
    pub pair: Transform,
    turns: [Quat; 2],
    raised: bool,
}

/// Thumb first. The longer middle fingers arch over the armour, leaving
/// the wheel between the index fingers. The free hand hangs half open.
pub fn glasses_fingers(raised: bool) -> [[f32; 5]; 2] {
    if raised {
        [
            [0.54, 0.25, 0.40, 0.395, 0.27],
            [0.546, 0.323, 0.455, 0.410, 0.232],
        ]
    } else {
        // Stagger index through little finger around the hanging barrel so
        // the middle and ring step down in curl and the little finger tucks
        // further underneath. The opposing thumb takes the load below.
        [
            [0.18, 0.14, 0.2, 0.24, 0.28],
            [0.428, 0.441, 0.515, 0.560, 0.78],
        ]
    }
}

/// Grasp, palm normal and line from wrist to knuckles in the binocular
/// frame. The forward hand clears the eyecup, the rear hand rolls out.
pub fn hold_glasses(figure: &mut Figure, raised: bool) {
    figure.raise = Vec3::ZERO;
    // The head leans into raised eyecups before the pair is placed at it.
    figure.hold = Some(OpticsHold {
        pair: Transform::IDENTITY,
        turns: [Quat::IDENTITY; 2],
        raised,
    });
    let pair = if raised {
        // Eye centres in torso.glb. Leave room for the glasses and rubber cups.
        let eyes = figure.head().transform_point(vec3(0., 0.65, -0.114));
        let local = figure.arms.rotation.inverse() * (eyes - figure.arms.translation);
        Transform::from_translation(local + Vec3::NEG_Z * 0.031)
    } else {
        // Let the objectives hang down to keep the carrying wrist straight.
        Transform::from_xyz(0.025, 0.395, -0.28).with_rotation(Quat::from_rotation_x(-0.88))
    };
    figure.shoulders = [-1., 1.].map(shoulder);
    // Reach from the clavicle. The upper arm is already almost
    // horizontal, so moving the elbow pole alone folds the wrist back.
    if raised {
        figure.shoulders[0].z -= 0.038;
    }
    // Fit the left hand behind the objective bell so both front lenses stay
    // unobstructed, and bring the raised elbows closer under the wrists so
    // each forearm runs nearly straight into the back of its hand.
    let support = (
        vec3(-0.0605, -0.0298, -0.102),
        vec3(0.93, -0.22, 0.28).normalize(),
        vec3(0.24, 0.945, 0.22).normalize(),
        0.048,
    );
    let right = if raised {
        // Tuck the right elbow by taking more of the weight under the barrel,
        // leaving the forward wrist free to align with its forearm.
        (
            vec3(0.0469, -0.0376, -0.0862),
            vec3(-0.990, 0.115, 0.116),
            vec3(0.126, 0.987, 0.102),
            0.31,
        )
    } else {
        (
            vec3(0.0606, 0.0104, -0.1004),
            vec3(-0.919, -0.343, -0.192),
            vec3(-0.394, 0.775, 0.495),
            0.081,
        )
    };
    let mut turns = [Quat::IDENTITY; 2];
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let (grasp, palm, knuckles, spread) = [support, right][i];
        figure.hands[i] = pair.transform_point(grasp);
        turns[i] = pair.rotation * crate::skeleton::hand_turn(side, palm, knuckles);
        let (drop, z) = if raised && i == 0 {
            (-0.14, -0.07)
        } else if raised {
            (-0.82, 0.20)
        } else {
            (-0.4, 0.05)
        };
        figure.elbows[i] = figure.shoulders[i] + vec3(side * spread, drop, z);
    }
    if !raised {
        turns[0] = hanging_hand();
        figure.hands[0] = shoulder(-1.) + HANGING_HAND;
        figure.elbows[0] = shoulder(-1.) + vec3(0., -0.3, 0.15);
    }
    figure.hold = Some(OpticsHold {
        pair,
        turns,
        raised,
    });
    // The clavicles follow the upper arms here too, three quarters as far
    // as on the rifle: up 1-1.5 cm with the raised pair, the support elbow
    // still tucked within 20 cm of the barrels, and down with the hanging
    // arm. The elbows keep their pull.
    let poles = [0, 1].map(|i| figure.elbows[i] - figure.shoulders[i]);
    figure.settle_arms();
    figure.follow_clavicles(0.75);
    figure.elbows = [0, 1].map(|i| figure.shoulders[i] + poles[i]);
    figure.settle_arms();
}

/// Where a hanging left hand's grasp sits below its shoulder, arm nearly
/// straight.
const HANGING_HAND: Vec3 = vec3(-0.05, -0.6, -0.04);

/// A hanging left hand's turn from rest: the palm against the thigh, the
/// fingers down.
fn hanging_hand() -> Quat {
    crate::skeleton::hand_turn(-1., vec3(1., 0., 0.1), vec3(0., -0.98, -0.2))
}

/// Where a knee of two `reach`-long bones sits between `hip` and `ankle`,
/// bent towards `forward`.
pub fn knee(hip: Vec3, ankle: Vec3, reach: f32, forward: Vec3) -> Vec3 {
    let line = ankle - hip;
    let bend = forward
        .reject_from_normalized(line.normalize_or_zero())
        .normalize_or_zero();
    hip.lerp(ankle, 0.5)
        + bend
            * (reach * reach - line.length_squared() * 0.25)
                .max(0.)
                .sqrt()
}

/// A soldier's own fixed draw from -1 to 1 for `phase` and `k`: the same
/// every frame, different between soldiers and between `k`s.
fn habit_draw(phase: f32, k: f32) -> f32 {
    ((phase * k).sin() * 43758.547).rem_euclid(1.) * 2. - 1.
}

/// The client gives soldier `n` the idle phase `n` times this.
const PHASE_STEP: f32 = 0.618;

/// How one soldier stands at ease, drawn only and fixed for the soldier:
/// Rocketbox's nine neutral idles share one base stance and differ in their
/// weight shifts, sway and breathing, so each soldier draws their own. The
/// draws walk low-discrepancy sequences over the soldier's number, so
/// soldiers numbered in turn (who stand side by side) rest on alternate
/// boots and never repeat a stance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdleProfile {
    /// How much weight the right boot carries, negative for the left: 0.4-0.75.
    pub load: f32,
    /// How far the hips sink into the knees, metres: up to 2 cm either way,
    /// about 10 deg of knee bend.
    pub sink: f32,
    /// How far the trunk turns from the feet, radians left: up to 8 deg.
    pub yaw: f32,
    /// The slow weight shift over the loaded boot: its period in seconds
    /// and its reach in metres (Rocketbox's calm idles shift 1-3 cm).
    pub shift_period: f32,
    pub shift_depth: f32,
    /// Breaths a second at rest.
    pub breath_hz: f32,
    pub scan_rate: f32,
    /// Muzzle angle relative to the common low ready.
    pub muzzle_rad: f32,
}
impl IdleProfile {
    pub fn of(phase: f32) -> Self {
        Self::draw(phase, standard().idle)
    }

    pub fn draw(phase: f32, ranges: Idle) -> Self {
        let n = (phase / PHASE_STEP).round();
        let draw = |k: f32| (n * k).rem_euclid(1.);
        let side = if n.rem_euclid(2.) == 1. { 1. } else { -1. };
        Self {
            load: side * ranges.load.sample(draw(0.618_034)),
            sink: ranges.sink_bias_m + ranges.sink_m * (2. * draw(0.236_068) - 1.),
            yaw: ranges.yaw_rad * (2. * draw(0.449_489_7) - 1.),
            shift_period: ranges.shift_period_s.sample(draw(0.732_050_8)),
            shift_depth: ranges.shift_depth_m.sample(draw(0.618_034)),
            breath_hz: ranges.breath_hz.sample(draw(0.645_751_3)),
            scan_rate: ranges.scan_rate,
            // The golden-ratio phase spaces adjacent muzzles apart.
            muzzle_rad: ranges.muzzle_rad.sample(phase.fract()) - LOW_READY,
        }
    }
}

/// A change of pace the upper body leans into, drawn only: the soldier-frame
/// velocity through a quick and a slow follower, their difference a swell
/// that peaks about 0.2 s after the pace steps and is gone within a second.
/// Rocketbox's walk start leans 2 deg past its walking lean at the height of
/// the push-off and its stop 2.4 deg behind standing at the braking plant,
/// settling within 0.8 s (`m_walk_start`, `m_walk_stop`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surge {
    quick: Vec3,
    slow: Vec3,
    primed: bool,
}

impl Surge {
    /// Follows `velocity`, metres a second in the soldier frame, over `dt`
    /// seconds; returns the swell for [`Figure::lean_into`].
    pub fn follow(&mut self, velocity: Vec3, dt: f32) -> Vec3 {
        self.follow_with(velocity, dt, 1.)
    }

    /// Use the same short velocity follower to settle the tactical stance
    /// through a stop, so the knees do not straighten on the last tick.
    pub fn pace(&self) -> f32 {
        self.quick.xz().length()
    }

    pub fn follow_with(&mut self, velocity: Vec3, dt: f32, brake_rate: f32) -> Vec3 {
        // Compress the braking response in time without amplifying the lean.
        let dt = if velocity.length_squared() < self.slow.length_squared() {
            dt * brake_rate
        } else {
            dt
        };
        if !self.primed {
            *self = Self {
                quick: velocity,
                slow: velocity,
                primed: true,
            };
        }
        self.quick = self.quick.lerp(velocity, 1. - (-dt / 0.15).exp());
        self.slow = self.slow.lerp(velocity, 1. - (-dt / 0.25).exp());
        self.quick - self.slow
    }
}

/// A standing soldier's feet through turns on the spot: they stay planted
/// while the body turns, and once it has turned past a step's worth the
/// leading foot lifts and steps round, then the other follows.
#[derive(Clone, Copy, Debug, Default)]
pub struct Footing {
    /// Each foot's world yaw.
    yaw: [f32; 2],
    /// The stepping foot, its progress from 0 to 1 and the yaw it left.
    step: Option<(usize, f32, f32)>,
    planted: bool,
    last_yaw: f32,
    rate: f32,
    /// How long the body has kept turning one way, seconds.
    turning: f32,
    /// A boot that has just landed and is still giving its weight over to
    /// the next step: which, and its progress.
    landed: Option<(usize, f32)>,
    /// The boots held where they stand on the ground, drawn only.
    lock: FootLock,
    /// The pace last given to [`Footing::follow`], m/s.
    pace: f32,
    /// How high a boot lifts stepping round, from the last turn tuning.
    lift_m: f32,
}
impl Footing {
    /// How far the feet trail the body at most; past it they are dragged.
    pub const LIMIT: f32 = 1.1;
    /// How long the body has kept turning one way at over 11 deg a second,
    /// seconds: what [`Figure::lead_held`] settles the head by.
    pub fn turning(&self) -> f32 {
        self.turning
    }

    /// The boot stepping round now, or the one that last came down while
    /// its weight is still passing over: left 0, right 1.
    pub fn stepping(&self) -> Option<usize> {
        self.step
            .map(|(foot, ..)| foot)
            .or(self.landed.map(|(foot, _)| foot))
    }

    /// Signed load on the supporting foot, right positive. Both feet
    /// stay down as the weight crosses, then the free foot can lift. It
    /// peaks past 1 so that, added to [`Figure::rest_load`], a step still
    /// puts the whole weight on the supporting boot whichever boot the
    /// soldier was resting on; [`Figure::plant`] takes at most 1.
    pub fn load(&self) -> f32 {
        let on = |foot: usize, progress: f32| {
            let side = if foot == 0 { 1. } else { -1. };
            side * 1.7 * smoothstep(progress / 0.3) * smoothstep((1. - progress) / 0.3)
        };
        self.step
            .map_or(0., |(foot, progress, _)| on(foot, progress))
            + self
                .landed
                .map_or(0., |(foot, progress)| on(foot, progress))
    }

    /// Advances by `dt` for a soldier facing `yaw` and moving at `speed`
    /// m/s. Returns each foot's turn from the body (for [`Figure::plant`])
    /// and how high it is lifted.
    pub fn follow(&mut self, yaw: f32, speed: f32, dt: f32) -> ([f32; 2], [f32; 2]) {
        self.follow_with(yaw, speed, dt, standard().turn)
    }

    pub fn follow_with(
        &mut self,
        yaw: f32,
        speed: f32,
        dt: f32,
        tune: Turn,
    ) -> ([f32; 2], [f32; 2]) {
        let wrap = |a: f32| {
            (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
        };
        self.pace = speed;
        self.lift_m = tune.lift_m;
        if !self.planted || speed > 0.3 {
            *self = Self {
                yaw: [yaw; 2],
                step: None,
                planted: true,
                last_yaw: yaw,
                rate: 0.,
                turning: 0.,
                landed: None,
                lock: self.lock,
                pace: speed,
                lift_m: tune.lift_m,
            };
            return ([0.; 2], [0.; 2]);
        }
        if dt > 0. {
            let rate = (wrap(yaw - self.last_yaw) / dt).clamp(-1.6, 1.6);
            let was = self.rate;
            self.rate = self.rate.lerp(rate, 1. - (-dt * 16.).exp());
            self.turning = if self.rate.abs() > 0.2 && self.rate * was > 0. {
                self.turning + dt
            } else {
                0.
            };
        }
        self.last_yaw = yaw;
        self.landed = self
            .landed
            .map(|(foot, progress)| (foot, progress + dt / tune.step_s))
            .filter(|&(_, progress)| progress < 1.);
        // Up quickly and held clear most of the swing, so the step reads as
        // a lift and not a slide.
        let raise = |progress: f32| {
            let swing = ((progress - 0.1) / 0.82).clamp(0., 1.);
            tune.lift_m * (swing * std::f32::consts::PI).sin().max(0.).powf(0.55)
        };
        let mut lift = [0.; 2];
        if let Some((foot, progress)) = self.landed {
            lift[foot] = raise(progress);
        }
        if let Some((foot, previous, from)) = self.step {
            let progress = (previous + dt / tune.step_s).min(1.);
            // Start the swing after transferring weight. Look ahead to
            // touchdown so the recovery knee turns with the body instead
            // of chasing its heading at the end of the step.
            let swing = ((progress - 0.1) / 0.82).clamp(0., 1.);
            if previous < 0.92 {
                // Finish yaw rotation by ~88% of swing while the sole is still
                // airborne (Rocketbox finishes 92-96% of yaw before touchdown)
                // so the boot lowers flat without swivelling on the dirt.
                let yaw_u = (swing / 0.88).clamp(0., 1.);
                // It eases in and out of the swing: a boot pivots slowly
                // while its ball is still on the ground, not at full speed.
                let eased = smoothstep(yaw_u);
                let remaining = (1. - yaw_u) * 0.88 * 0.82 * tune.step_s;
                let landing = wrap(yaw + self.rate * remaining - from);
                // Commit further ahead on sustained turns: Rocketbox's feet
                // each turn the whole 60 or 90 deg in one step, the inside
                // foot landing 30 deg ahead of the chest, while short turns
                // stay tight. No step turns past 92 deg.
                // The outside foot closes up to the body rather than leading.
                let outside = if landing > 0. { foot == 1 } else { foot == 0 };
                let reach = if outside { 0.15 } else { 0.40 };
                let commit = 0.10 + reach * smoothstep((landing.abs() - 0.5) / 0.45);
                let total = (landing + self.rate * commit).clamp(-tune.reach_rad, tune.reach_rad);
                // It comes round behind the planted leg: carry it ahead along
                // its arc mid-swing (~5 cm at the ankle) so the knee and boot
                // clear the near shin instead of hiding behind it.
                let carry = if outside {
                    tune.outside_arc
                } else {
                    tune.inside_arc
                } * (eased * std::f32::consts::PI).sin();
                self.yaw[foot] = from + total * (eased + carry);
            }
            lift[foot] = raise(progress);
            self.step = (progress < 1.).then_some((foot, progress, from));
            // The other foot closes up behind it if still lagging past ~20
            // deg, taking the weight as this boot comes down so that it
            // lifts as soon as this one is down.
            let other = 1 - foot;
            if progress >= 0.84 && wrap(yaw - self.yaw[other]).abs() > 0.34 {
                self.landed = (progress < 1.).then_some((foot, progress));
                self.step = Some((other, 0., self.yaw[other]));
            }
        } else {
            let twist = [0, 1].map(|i| wrap(yaw - self.yaw[i]));
            let widest = twist[0].abs().max(twist[1].abs());
            // Step on the heading the body is turning to, not only where it
            // is: Rocketbox's inside heel rises once the pelvis has turned
            // 5-10 deg of a sustained turn. A short glance turns no foot.
            // Only at the start of a turn, with both feet behind the body.
            let coming = twist.map(|t| t + self.rate * tune.anticipate_s);
            let predicted = coming[0].abs().max(coming[1].abs());
            let starting = twist[0] * twist[1] > 0.
                && twist[0].abs().min(twist[1].abs()) > 0.2 * tune.trigger_rad;
            if widest > tune.trigger_rad || (starting && predicted > tune.trigger_rad) {
                // Turning left the left foot leads.
                let foot = if twist[0] + twist[1] > 0. { 0 } else { 1 };
                self.step = Some((foot, 0., self.yaw[foot]));
            }
        }
        for y in &mut self.yaw {
            let twist = wrap(yaw - *y);
            *y += twist - twist.clamp(-Self::LIMIT, Self::LIMIT);
        }
        ([0, 1].map(|i| wrap(self.yaw[i] - yaw)), lift)
    }

    /// Stands `figure`'s boots on `ground` ([`Figure::stand_on`]) and holds
    /// each on its spot of ground while it bears weight ([`FootLock`]),
    /// drawn only: `under` is the ground under a point in the soldier frame
    /// as `Range::ground_under` gives it, `root` is where the soldier's feet
    /// and yaw are drawn in the world this frame, `dt` seconds after the
    /// last.
    pub fn stand(
        &mut self,
        figure: &mut Figure,
        ground: [[(Vec3, Vec3); 2]; 2],
        under: &dyn Fn(Vec3) -> (Vec3, Vec3),
        root: &Transform,
        dt: f32,
    ) {
        let contact = figure.sole_contact();
        figure.stand_on(ground);
        self.lock
            .hold(figure, contact, under, root, self.pace, self.lift_m, dt);
    }
}

/// How much weight a boot's heel has to bear for [`FootLock`] to hold the
/// boot: GASP locks a foot above 0.97 on its contact curve.
const PIN_CONTACT: f32 = 0.97;
/// Above this a lifted heel or ball is back on the ground (about 1 mm up):
/// between the two a sole keeps what it was, so one grazing the ground
/// does not flicker between held and free.
const PIN_LAND: f32 = 0.995;
/// The height over the ground over which a sole's contact fades, metres.
const PIN_HEEL_UP: f32 = 0.03;
/// How far the gait may carry a held boot's ankle or ball from its spot
/// before the boot lets go and steps after it, walking and turning or
/// stopping. Half orangeduck's 0.2 m and a third of GASP's 0.35 m: the hit
/// volumes stay on the gait's boots, and at these radii a drawn ankle
/// stands over 5 cm off them for 0.15 s of a start or stop instead of
/// 0.25-0.6 s, with no more sliding.
const PIN_RADIUS: f32 = 0.1;
const PIN_RADIUS_TURNING: f32 = 0.12;
/// How far the gait may turn a held boot before it lets go: GASP's 45 deg.
const PIN_TWIST: f32 = std::f32::consts::FRAC_PI_4;
/// Half-life of what is left between a released boot and the gait's,
/// seconds: the boot closes on the gait's within about 0.3 s.
const PIN_EASE: f32 = 0.08;
/// The same for its height: a lifted boot is off the ground within a few
/// frames, so it closes the rest of the way in the air.
const PIN_RISE: f32 = 0.02;
/// How close a released boot has to come to the gait's before it is held
/// again, metres.
const PIN_REPLANT: f32 = 0.02;
/// How far a boot held off its spot standing still may stay before the
/// soldier steps it back under the body, metres, and after how long.
const PIN_SETTLE: f32 = 0.05;
const PIN_SETTLE_WAIT: f32 = 0.15;
/// How far a boot pivoting on its toe may trail the gait's before it
/// steps off after it, metres: the first step from a stand at a walk
/// pushes off where the boot stood, 0.15 m behind and 0.11 m outside the
/// gait's boot and its hit volumes.
const TIP_LAG: f32 = 0.24;
/// The tip of a boot's toe box unbent, from its ankle, and how far a
/// stepping boot carries it over the ground, metres: people's toes clear
/// it by 1 to 2 cm through a swing.
const TOE_POINT: Vec3 = vec3(0., -ANKLE, -BALL - TOE_BOX);
const TOE_CLEAR: f32 = 0.01;
/// How near the gait's a released boot has to be, its ball in height and
/// its ankle in all, for it to pivot on its toe where the toe touches,
/// metres: as near as a flat one is put down again.
const TIP_CATCH: [f32; 2] = [0.01, PIN_REPLANT];
/// How far the gait's boot may jump in a frame, past where its last
/// frame's motion carried it and further than that motion, before a
/// released boot steps there instead of jumping with it, metres: the
/// gait changes from its stride to a stand in one frame as the soldier
/// stops.
const GAIT_JUMP: f32 = 0.06;
/// How long a boot takes to step off its spot and down on the gait's,
/// seconds: a walking swing lasts about 0.4 s (40% of a 1.1 s cycle), a
/// short step less.
const STEP_SECONDS: f32 = 0.25;
/// How high a boot stepping back under the body standing still lifts at
/// most, metres: a shuffled step clears the ground by about 5 cm.
const SETTLE_LIFT: f32 = 0.05;
/// How far a boot put down as the soldier stopped may stand off the
/// gait's before it steps after it, metres: the stopping stride stays
/// where it landed ahead of the body, short of a lunge.
const PIN_PLANTED: f32 = 0.3;
/// Half-life of a landing boot's height over the ground, seconds.
const PIN_LANDING: f32 = 0.03;
/// How straight a held boot's leg reaches at most, a share of its length:
/// GASP's hyperextension limit. The hips drop for the rest, smoothed over
/// `PIN_DROP_SECONDS`.
const PIN_REACH: f32 = 0.98;
const PIN_DROP_SECONDS: f32 = 0.2;
/// The same while a boot lands ahead as the soldier stops: the knees give
/// as the heel strikes, within 0.1 s.
const PIN_LANDING_DROP: f32 = 0.05;

/// How far the drawn hips sink as a soldier stops from a walk and from a
/// 3 m/s run, metres, and when the sink is deepest, seconds: the knees
/// take the body's momentum over the last plant and straighten again
/// within about 0.5 s.
const BRAKE_SINK: [f32; 2] = [0.015, 0.025];
const BRAKE_SECONDS: f32 = 0.14;

/// Holds each boot on the spot of ground it stands on while it bears
/// weight, drawn only: GASP's foot placement. The gait plants the boots
/// where a steady walk needs them, so a held boot stays within a few
/// centimetres of the gait's. Starts, stops, turns and aim sweeps carry the
/// gait's boot off its spot; the held boot lets go past [`PIN_RADIUS`] or
/// [`PIN_TWIST`], or when it lifts. A boot whose heel rises stays held on
/// its ball until the ball lifts. A released boot closes on the gait's over
/// [`PIN_EASE`], stepping through an arc rather than sliding. Standing
/// still, a boot left off its spot steps back under the body, one at a
/// time. The hit volumes stay on the gait's boots.
#[derive(Clone, Copy, Debug, Default)]
pub struct FootLock {
    /// Each boot while it is held.
    pins: [Option<Pin>; 2],
    /// What is left between each released boot and the gait's.
    ease: [Ease; 2],
    /// How far the hips drop for a held boot the leg cannot reach, metres.
    drop: f32,
    /// How long the soldier has stood with a boot held off its spot.
    waited: f32,
    /// Whether each boot's heel and ball are on the ground.
    down: [[bool; 2]; 2],
    /// Where the soldier's feet were last frame, and their yaw.
    last: Option<(Vec3, f32)>,
    /// Where each gait's ankle was in the world last frame, how fast it
    /// moved before, unknown after a second jump in a row, and whether it
    /// jumped last frame.
    gait_was: [Option<(Vec3, Option<Vec3>, bool)>; 2],
    /// How far each drawn boot's toes pointed down last frame.
    pitch_was: [f32; 2],
    /// The soldier's smoothed speed over the ground, m/s, and turn rate.
    speed: f32,
    spin: f32,
    /// The fastest the soldier has lately moved, m/s, and how long ago
    /// they stopped and how deep the stop sinks them.
    cruise: f32,
    braking: Option<(f32, f32)>,
}

/// Where a held boot is held in the world: its ankle, or its ball once the
/// heel has risen; and its yaw.
#[derive(Clone, Copy, Debug)]
struct Pin {
    at: Vec3,
    yaw: f32,
    ball: bool,
    /// Where the boot's ball was drawn in the world last frame: the heel
    /// rises about it, so the boot stays held there.
    toe: Vec3,
    /// Once the ball lifts, where the bent toe box still touches the
    /// ground in the world: the boot pivots about it until toe-off.
    tip: Option<Vec3>,
    /// Put down where the last stride landed as the soldier stopped: it
    /// bears the weight where it stands until the soldier steps it back
    /// under the body or moves off (`PIN_PLANTED`).
    planted: bool,
}

/// How far the toe box reaches past the ball, metres: the skin bends it
/// there to keep the tip on the ground until the ball is this high.
pub const TOE_BOX: f32 = 0.107;

/// Where boot `i`'s bent toe box touches the ground with its ball at
/// `ball`, in the soldier frame; None once the toe is off the ground.
fn toe_down(figure: &Figure, i: usize, ball: Vec3) -> Option<Vec3> {
    let forward = figure.boot([-1., 1.][i]) * Vec3::NEG_Z;
    let level = forward.with_y(0.).normalize_or_zero();
    (ball.y < TOE_BOX && ball.y + TOE_BOX * forward.y < 0. && level != Vec3::ZERO)
        .then(|| (ball + level * (TOE_BOX * TOE_BOX - ball.y * ball.y).sqrt()).with_y(0.))
}

/// A released boot's ankle and yaw from the gait's, in the soldier frame.
#[derive(Clone, Copy, Debug, Default)]
struct Ease {
    from: Vec3,
    twist: f32,
    /// How far the ankle was when a boot stepped off its spot: the height
    /// of the arc it steps through. Zero for one that lifted.
    step: f32,
    /// Where a stepping boot stepped from, off the gait's, and its twist
    /// and its ankle's height over the soldier's feet, and how far through
    /// its `STEP_SECONDS` it is.
    start: (Vec3, f32, f32),
    done: f32,
    /// How high its arc lifts it at most, metres.
    lift: f32,
    /// Where in the world the heel of a boot coming down as the gait stood
    /// still lands, how high over the ground it still is and how much
    /// further its toes still point up than the gait's, metres and radians.
    anchor: Option<(Vec3, f32, f32)>,
}

impl Ease {
    /// A boot stepping `from` the gait's ankle at `gait` with `twist`,
    /// lifting `lift` at most.
    fn stepping(from: Vec3, twist: f32, lift: f32, gait: Vec3) -> Self {
        Self {
            from,
            twist,
            step: from.length(),
            start: (from, twist, gait.y + from.y),
            done: 0.,
            lift,
            anchor: None,
        }
    }
}

impl FootLock {
    /// See [`Footing::stand`]; `contact` is each boot's
    /// [`Figure::sole_contact`] before it stood on the ground.
    #[allow(clippy::too_many_arguments)]
    fn hold(
        &mut self,
        figure: &mut Figure,
        contact: [[f32; 2]; 2],
        under: &dyn Fn(Vec3) -> (Vec3, Vec3),
        root: &Transform,
        pace: f32,
        lift_m: f32,
        dt: f32,
    ) {
        let wrap = |a: f32| {
            (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
        };
        if figure.prone > 0. || figure.climbing {
            *self = Self::default();
            return;
        }
        let (axis, angle) = root.rotation.to_axis_angle();
        let yaw = wrap(angle * axis.y.signum());
        if dt > 0. {
            let (moved, spin) = self.last.map_or((0., 0.), |(at, was)| {
                (
                    (root.translation - at).with_y(0.).length() / dt,
                    wrap(yaw - was) / dt,
                )
            });
            let k = 1. - (-dt / 0.1).exp();
            self.speed += (moved - self.speed) * k;
            self.spin += (spin - self.spin) * k;
            // Stopping from a walk or a run, the knees take the body's
            // momentum (see `BRAKE_SINK`).
            self.cruise = pace.max(self.cruise * (-dt / 0.5).exp());
            if pace < 0.2 && self.cruise > 0.6 {
                let depth = BRAKE_SINK[0].lerp(BRAKE_SINK[1], ((self.cruise - 0.6) / 2.4).min(1.));
                self.braking = Some((0., depth));
                self.cruise = 0.;
            } else if pace > 0.6 {
                self.braking = None;
            }
            self.braking = self
                .braking
                .map(|(t, depth)| (t + dt, depth))
                .filter(|&(t, _)| t < 6. * BRAKE_SECONDS);
        }
        let sink = self.braking.map_or(0., |(t, depth)| {
            let u = t / BRAKE_SECONDS;
            depth * u * (1. - u).exp()
        });
        self.last = Some((root.translation, yaw));
        // Stopping from a walk, the gait's stand comes in over a frame or
        // two while the pace falls: from then on the boot on the ground
        // carries the body where it stands.
        let stopping = pace < 0.2 || pace < 0.5 * self.cruise && pace < 0.6;
        // Turning, starting or stopping the gait's boots move further.
        let radius = if self.speed < 0.5 || self.spin.abs() > 1. {
            PIN_RADIUS_TURNING
        } else {
            PIN_RADIUS
        };
        let inv = root.rotation.inverse();
        let local = |w: Vec3| inv * (w - root.translation);
        let gait = [0, 1].map(|i| figure.shins[i].end());
        let ball = |f: &Figure, i: usize| f.boot([-1., 1.][i]) * BOOT_BALL;
        // A boot held flat is held by its heel, so it rolls down about it.
        let back = |f: &Figure, i: usize| f.boot([-1., 1.][i]) * SOLE[0];
        // How high the ground is under `at`, in the soldier frame: a held
        // boot's spot may stand higher or lower than the gait's.
        let floor = |at: Vec3| under(at).0.y;
        // How high boot `i`'s heel at `heel` stands on the ground: on the
        // ground under it, or, where the ground under its ball rises above
        // the slope under the heel, as a stair's tread its heel overhangs,
        // as much higher, so the sole lies on the tread.
        let rest = |f: &Figure, i: usize, heel: Vec3| {
            let toe = heel - back(f, i) + ball(f, i);
            let (on, normal) = under(heel);
            let run = (toe - on).with_y(0.);
            let slope = on.y - (normal.x * run.x + normal.z * run.z) / normal.y.max(0.2);
            on.y + (floor(toe) - slope).max(0.)
        };
        // The ankle of a boot pivoting on its toe tip at `tip`, its ball at
        // the gait's height.
        // Past the leg's reach the ball rises higher round the toe, up to
        // where the toe box runs straight to the ground: there it is off.
        let tipped = |f: &Figure, i: usize, tip: Vec3| {
            let forward = f.boot([-1., 1.][i]) * Vec3::NEG_Z;
            let level = forward.with_y(0.).normalize_or_zero();
            let hip = f.thighs[i].at.translation;
            let leg = PIN_REACH * (f.thighs[i].length + f.shins[i].length);
            let low = (gait[i] + ball(f, i)).y;
            let high = TOE_BOX * -forward.y;
            (0..=8)
                .map(|k| low.lerp(high.max(low), k as f32 / 8.))
                .map(|height| {
                    let reach = (TOE_BOX * TOE_BOX - height * height).max(0.).sqrt();
                    (tip - level * reach).with_y(height) - ball(f, i)
                })
                .find(|ankle| ankle.distance(hip) <= leg)
        };
        // How far each held ankle or ball is from the gait's.
        let drift = [0, 1].map(|i| {
            self.pins[i].map_or(0., |pin| {
                let gait = gait[i]
                    + if pin.ball || pin.tip.is_some() {
                        ball(figure, i)
                    } else {
                        back(figure, i)
                    };
                let at = if pin.tip.is_some() { pin.toe } else { pin.at };
                at.distance(root.transform_point(gait))
            })
        });
        // Standing still, the boot furthest off its spot steps back under
        // the body once the other is down, flat, on its toe or where it
        // landed.
        let still = self.speed < 0.05 && self.spin.abs() < 0.2;
        let off = drift[0].max(drift[1]) > PIN_SETTLE;
        self.waited = if still && off { self.waited + dt } else { 0. };
        let settle = (self.waited > PIN_SETTLE_WAIT
            && self
                .pins
                .iter()
                .all(|p| p.is_some_and(|p| !p.ball || p.tip.is_some() || p.planted)))
        .then(|| usize::from(drift[1] > drift[0]));
        // How far each gait's ankle jumped in the world this frame, and,
        // if it was coming down or the soldier stopped, how far it moved
        // each frame before.
        let mut jump = [None; 2];
        for i in 0..2 {
            let at = root.transform_point(gait[i]);
            let was = self.gait_was[i].filter(|_| dt > 0.);
            self.gait_was[i] = Some((at, was.map(|(was, ..)| (at - was) / dt.max(1e-6)), false));
            if let Some((was, Some(v), jumped)) = was {
                let off = at - (was + v * dt);
                // The frame after a jump, a gait that holds still has not
                // jumped again, but one that goes on moving off it has.
                if off.length() > GAIT_JUMP.max(v.length() * dt)
                    && (!jumped || (at - was).length() > GAIT_JUMP)
                {
                    self.gait_was[i] = Some((at, (!jumped).then_some(v), !jumped));
                    // Then all of its move is more of the jump, and the
                    // boot steps onto it from where it is.
                    jump[i] = Some(if jumped {
                        (at - was, None)
                    } else {
                        (off, (v.y < 0. || pace < 0.2).then_some(v * dt))
                    });
                }
            }
        }
        let decay = 0.5f32.powf(dt / PIN_EASE);
        let rise = 0.5f32.powf(dt / PIN_RISE);
        let mut ankles = gait;
        let mut moved = [false; 2];
        for i in 0..2 {
            let turned = yaw + figure.foot_yaw[i];
            for (down, c) in self.down[i].iter_mut().zip(contact[i]) {
                *down = if *down {
                    c >= PIN_CONTACT
                } else {
                    c >= PIN_LAND
                };
            }
            let [heel, toe] = self.down[i];
            // A boot standing on its heel as the soldier stops bears the
            // weight where it stands; the other steps up.
            if let Some(pin) = &mut self.pins[i]
                && stopping
                && !pin.ball
                && pin.tip.is_none()
                && drift[i] <= PIN_PLANTED
            {
                pin.planted = true;
            }
            if let Some(pin) = self.pins[i] {
                let drawn = |f: &mut Figure| {
                    f.foot_yaw[i] = wrap(pin.yaw - yaw);
                    match pin.tip {
                        Some(tip) => {
                            tipped(f, i, local(tip)).unwrap_or(local(pin.toe) - ball(f, i))
                        }
                        None if pin.ball => local(pin.at) - ball(f, i),
                        None => local(pin.at) - back(f, i),
                    }
                };
                let lifted = !(heel || toe);
                let twisted = wrap(pin.yaw - turned).abs() > PIN_TWIST;
                let radius = if pin.planted && stopping {
                    PIN_PLANTED
                } else {
                    radius
                };
                // Where the gait's bent toe box touches the ground, turned
                // as the held boot.
                let toe_on = |f: &mut Figure| {
                    f.foot_yaw[i] = wrap(pin.yaw - yaw);
                    let down = toe_down(f, i, gait[i] + ball(f, i));
                    f.foot_yaw[i] = turned - yaw;
                    down
                };
                let lag = |f: &mut Figure| drawn(f).distance(gait[i]);
                // Standing, a boot steps off only once the other bears the
                // weight: the soldier never stands in the air.
                let alone = pace < 0.2 && self.pins[1 - i].is_none();
                let tip_off = pin.tip.is_some_and(|tip| {
                    twisted
                        || settle == Some(i)
                        || toe_on(figure).is_none()
                        || lag(figure) > TIP_LAG
                        || {
                            figure.foot_yaw[i] = wrap(pin.yaw - yaw);
                            tipped(figure, i, local(tip)).is_none()
                        }
                });
                figure.foot_yaw[i] = turned - yaw;
                if pin.tip.is_none()
                    && (pin.ball && lifted || drift[i] > radius && drift[i] <= TIP_LAG)
                    && !twisted
                    && settle != Some(i)
                    && toe_on(figure).is_some()
                {
                    // The ball lifting, or the gait's heel leaving the
                    // boot's spot behind, as it does the first step from a
                    // stand, the boot pivots on its toe where it touches
                    // the ground until the gait's toe is off. The tip stays
                    // where the toe box lay on the ground ahead of the
                    // ball.
                    figure.foot_yaw[i] = wrap(pin.yaw - yaw);
                    let level = (figure.boot([-1., 1.][i]) * Vec3::NEG_Z)
                        .with_y(0.)
                        .normalize_or_zero();
                    let tip = root.transform_point(local(pin.toe).with_y(0.) + level * TOE_BOX);
                    figure.foot_yaw[i] = turned - yaw;
                    self.pins[i] = Some(Pin {
                        tip: Some(tip),
                        ..pin
                    });
                } else if !alone
                    && (tip_off
                        || pin.tip.is_none()
                            && (drift[i] > radius || twisted || settle == Some(i) || lifted))
                {
                    let mut from = drawn(figure) - gait[i];
                    if pin.tip.is_some() {
                        from = from.clamp_length_max(TIP_LAG);
                    }
                    // One still on its toe steps off it, clear of the ground.
                    let step = if heel || toe || pin.tip.is_some() && toe_on(figure).is_some() {
                        from.length()
                    } else {
                        0.
                    };
                    // A boot lifting off rises with the gait's.
                    if step == 0. {
                        from.y = from.y.max(0.);
                    }
                    figure.foot_yaw[i] = turned - yaw;
                    let twist = wrap(pin.yaw - turned);
                    self.ease[i] = if step > 0. {
                        let lift = if settle == Some(i) {
                            SETTLE_LIFT
                        } else {
                            lift_m
                        };
                        Ease::stepping(from, twist, lift, gait[i])
                    } else {
                        Ease {
                            from,
                            twist,
                            ..Ease::default()
                        }
                    };
                    self.pins[i] = None;
                    if settle == Some(i) {
                        self.waited = 0.;
                    }
                } else if pin.tip.is_none()
                    && pin.ball == heel
                    && !(pin.planted && !pin.ball && (drawn(figure) - gait[i]).z < 0.)
                {
                    // The heel rising, the boot is held on its ball where
                    // it stood, at the gait's height; coming down, on its
                    // heel. A stopping stride put down ahead of the gait's
                    // stays flat: its shin leans back from the gait's.
                    let at = if heel {
                        let heel = drawn(figure) + back(figure, i);
                        root.transform_point(heel.with_y(rest(figure, i, heel)))
                    } else {
                        let toe = local(pin.toe);
                        root.transform_point(toe.with_y(floor(toe)))
                    };
                    self.pins[i] = Some(Pin {
                        at,
                        ball: !heel,
                        tip: None,
                        ..pin
                    });
                }
            } else {
                // A boot that lifted rises with the gait's before it
                // closes the rest in the air; one the gait has put down
                // again steps the rest of the way.
                let ease = &mut self.ease[i];
                if let Some((jump, landing)) = jump[i] {
                    ease.from -= inv * jump;
                    ease.from.y = ease.from.y.max(0.);
                    if let Some(moved) = landing
                        && ease.anchor.is_none()
                        && ease.from.length() <= PIN_PLANTED
                    {
                        // A boot coming down as the soldier stops lands
                        // where it was going and bears the weight there,
                        // rolling down about its heel; the other steps up.
                        let gait_pitch = figure.boots[i];
                        figure.boots[i] = self.pitch_was[i];
                        let bent = back(figure, i);
                        figure.boots[i] = gait_pitch;
                        let heel = root.transform_point(gait[i] + ease.from + bent) - moved;
                        let height = local(heel).y - rest(figure, i, local(heel));
                        ease.anchor = Some((heel, height.max(0.), self.pitch_was[i] - gait_pitch));
                        ease.step = ease.step.max(ease.from.with_y(0.).length());
                    } else if ease.anchor.is_none() {
                        *ease =
                            Ease::stepping(ease.from, ease.twist, ease.lift.max(lift_m), gait[i]);
                    }
                }
                if (heel || toe)
                    && ease.step == 0.
                    && ease.anchor.is_none()
                    && ease.from.length() > PIN_REPLANT
                {
                    *ease = Ease::stepping(ease.from, ease.twist, lift_m, gait[i]);
                }
                if ease.anchor.is_some() && pace >= 0.2 {
                    // Moving off again before it landed, it steps on.
                    *ease = Ease::stepping(ease.from, ease.twist, lift_m, gait[i]);
                }
                if let Some((heel, height, pitch)) = ease.anchor {
                    let land = 0.5f32.powf(dt / PIN_LANDING);
                    let (height, pitch) = (height * land, pitch * land);
                    ease.anchor = Some((heel, height, pitch));
                    figure.boots[i] += pitch;
                    let bent = back(figure, i);
                    let on = local(heel);
                    let floor = rest(figure, i, on);
                    ease.from = (on - bent - gait[i]).with_y(floor + height - bent.y - gait[i].y);
                } else if ease.step > 0. {
                    // A stepping boot lifts, carries and comes down on the
                    // gait's in a step's time, not creeping over the ground
                    // the last few centimetres: off the ground before it
                    // travels, over the spot by 80% of it and then straight
                    // down, from the height it left at, not the gait's
                    // swinging ankle's.
                    ease.done = (ease.done + dt / STEP_SECONDS).min(1.);
                    let over = 1. - smoothstep((ease.done - 0.1) / 0.7);
                    let down = 1. - smoothstep(ease.done);
                    let (from, twist, height) = ease.start;
                    ease.from = (from * over).with_y((height - gait[i].y) * down);
                    ease.twist = twist * over;
                } else {
                    ease.from = (ease.from * decay).with_y(ease.from.y * rise);
                    ease.twist *= decay;
                }
                let landed = ease
                    .anchor
                    .is_some_and(|(_, height, pitch)| height < 0.002 && pitch.abs() < 0.02)
                    && (heel || toe);
                let stepped = ease.step == 0. || ease.done >= 1.;
                if landed
                    || ease.anchor.is_none() && stepped && heel && ease.from.length() < PIN_REPLANT
                {
                    figure.foot_yaw[i] = turned - yaw + ease.twist;
                    let heel = gait[i] + ease.from.with_y(0.) + back(figure, i);
                    let at = root.transform_point(heel.with_y(rest(figure, i, heel)));
                    self.pins[i] = Some(Pin {
                        at,
                        yaw: turned + ease.twist,
                        ball: false,
                        toe: at,
                        tip: None,
                        planted: landed,
                    });
                    *ease = Ease::default();
                }
            }
            match self.pins[i] {
                Some(pin) => {
                    figure.foot_yaw[i] = wrap(pin.yaw - yaw);
                    ankles[i] = match pin.tip {
                        Some(tip) => tipped(figure, i, local(tip))
                            .unwrap_or(local(pin.toe) - ball(figure, i)),
                        None if pin.ball => local(pin.at) - ball(figure, i),
                        None => {
                            // Held flat on its heel where the gait's stands
                            // on its ball, the boot lies on the ground under
                            // it rather than pointing its ball into it.
                            let heel = local(pin.at);
                            let under = |f: &Figure| {
                                let at = heel - back(f, i) + ball(f, i);
                                at.y - floor(at)
                            };
                            if under(figure) < 0. {
                                let (mut low, mut high) = (figure.boots[i] - 0.8, figure.boots[i]);
                                for _ in 0..12 {
                                    figure.boots[i] = 0.5 * (low + high);
                                    if under(figure) < 0. {
                                        high = figure.boots[i];
                                    } else {
                                        low = figure.boots[i];
                                    }
                                }
                                figure.boots[i] = low;
                            }
                            heel - back(figure, i)
                        }
                    };
                    let toe = root.transform_point(ankles[i] + ball(figure, i));
                    self.pins[i] = Some(Pin { toe, ..pin });
                }
                None => {
                    let Ease {
                        from,
                        twist,
                        step,
                        done,
                        lift,
                        anchor,
                        ..
                    } = self.ease[i];
                    let arc = if anchor.is_some() {
                        0.
                    } else {
                        (0.4 * step).min(lift) * (done * std::f32::consts::PI).sin().max(0.)
                    };
                    ankles[i] += from + Vec3::Y * arc;
                    figure.foot_yaw[i] += twist;
                    // A boot closing on the gait's, its toe box bent on the
                    // ground at about the gait's height, pivots there from
                    // the next frame instead of dragging it.
                    let stood = gait[i] + ball(figure, i);
                    // A free boot's heel and ball stay out of the ground
                    // under them: the gait's pitches its heel up over
                    // level ground, into a bank rising ahead of it. Turning
                    // on the spot it lifts its heel less first, then the
                    // boot.
                    let clear = |f: &Figure, ankle: Vec3| {
                        let low = [ball(f, i), back(f, i)]
                            .map(|sole| ankle + sole)
                            .map(|at| at.y - floor(at));
                        ankle + Vec3::Y * (-low[0].min(low[1])).max(0.)
                    };
                    let sunk = |f: &Figure| {
                        let at = ankles[i] + ball(f, i);
                        at.y < floor(at)
                    };
                    let pitch = figure.boots[i];
                    if pitch > 0. && pace < 0.2 && step == 0. && anchor.is_none() && sunk(figure) {
                        let (mut low, mut high) = (0f32, pitch);
                        for _ in 0..12 {
                            figure.boots[i] = 0.5 * (low + high);
                            if sunk(figure) {
                                high = figure.boots[i];
                            } else {
                                low = figure.boots[i];
                            }
                        }
                        figure.boots[i] = low;
                    }
                    ankles[i] = clear(figure, ankles[i]);
                    let drawn = ankles[i] + ball(figure, i);
                    if twist.abs() <= PIN_TWIST
                        && (drawn.y - stood.y).abs() < TIP_CATCH[0]
                        && ankles[i].distance(gait[i]) < TIP_CATCH[1]
                        && toe_down(figure, i, stood).is_some()
                        && let Some(tip) = toe_down(figure, i, drawn)
                    {
                        let toe = root.transform_point(drawn);
                        self.pins[i] = Some(Pin {
                            at: toe,
                            yaw: yaw + figure.foot_yaw[i],
                            ball: true,
                            toe,
                            tip: Some(root.transform_point(tip)),
                            planted: false,
                        });
                        self.ease[i] = Ease::default();
                    } else if step > 0. {
                        // A stepping boot carries its toe clear of the
                        // ground under it, tipping up if the gait's is
                        // pointed down into it, not clear of the gait's
                        // sole: a running boot swinging back high, toe
                        // down, keeps its pitch with the shin.
                        let side = [-1., 1.][i];
                        let tip = |f: &Figure| {
                            let at = ankles[i] + f.boot(side) * TOE_POINT;
                            at.y - floor(at)
                        };
                        let pitch = figure.boots[i];
                        if pitch > 0. && tip(figure) < TOE_CLEAR {
                            let (mut low, mut high) = (0f32, pitch);
                            for _ in 0..12 {
                                figure.boots[i] = 0.5 * (low + high);
                                if tip(figure) < TOE_CLEAR {
                                    high = figure.boots[i];
                                } else {
                                    low = figure.boots[i];
                                }
                            }
                            figure.boots[i] = low;
                        }
                        ankles[i] = clear(figure, ankles[i]);
                    }
                }
            }
            moved[i] = ankles[i].distance(gait[i]) > 1e-4;
            self.pitch_was[i] = figure.boots[i];
        }
        let reach = [0, 1].map(|i| PIN_REACH * (figure.thighs[i].length + figure.shins[i].length));
        let short = (0..2)
            .filter(|&i| moved[i])
            .map(|i| {
                let hip = figure.thighs[i].at.translation;
                let (level, up) = ((ankles[i] - hip).with_y(0.), hip.y - ankles[i].y);
                up - (reach[i].powi(2) - level.length_squared()).max(0.).sqrt()
            })
            .fold(0f32, f32::max);
        // A boot landing ahead as the soldier stops takes the hips down
        // with it, as the knees give.
        let drop_s = if self.ease.iter().any(|e| e.anchor.is_some()) {
            PIN_LANDING_DROP
        } else {
            PIN_DROP_SECONDS
        };
        self.drop += (short.clamp(0., MAX_HIP_DROP) - self.drop) * (1. - (-dt / drop_s).exp());
        if moved.contains(&true) || self.drop + sink > 1e-4 {
            let reach = [0, 1].map(|i| if moved[i] { reach[i] } else { f32::MAX });
            figure.reach_ankles(ankles, reach, (self.drop + sink).min(MAX_HIP_DROP));
        }
        // A boot moved off the gait's and swinging clear of the ground
        // bends at the ankle no further up the shin than a swinging ankle
        // does (Perry 1992: 20 deg), or a crouched one 40: the shin it is
        // drawn on leans otherwise than the gait's.
        let most = SWING_DORSI.lerp(CROUCH_DORSI, figure.crouch);
        for i in (0..2).filter(|&i| moved[i] && self.pins[i].is_none()) {
            let side = [-1., 1.][i];
            let ankle = figure.shins[i].end();
            let up = (figure.shins[i].at.translation - ankle).normalize_or(Vec3::Y);
            let bent = |f: &Figure| (f.boot(side) * Vec3::NEG_Z).dot(up).clamp(-1., 1.).asin();
            let clear = |f: &Figure| {
                [ball(f, i), back(f, i), f.boot(side) * TOE_POINT]
                    .map(|sole| ankle + sole)
                    .map(|at| at.y - floor(at))
                    .into_iter()
                    .fold(f32::MAX, f32::min)
            };
            if bent(figure) <= most || clear(figure) < TOE_CLEAR {
                continue;
            }
            let pitch = figure.boots[i];
            let (mut low, mut high) = (pitch, pitch + 1.2);
            for _ in 0..12 {
                figure.boots[i] = 0.5 * (low + high);
                if bent(figure) > most && clear(figure) >= TOE_CLEAR {
                    low = figure.boots[i];
                } else {
                    high = figure.boots[i];
                }
            }
            figure.boots[i] = low.max(pitch);
        }
    }
}

/// The stride a walk starts from to lift the left boot first, then the
/// right: each just before that boot's toe-off (see [`walking_step`]).
pub const FIRST_STRIDE: [f32; 2] = [
    std::f32::consts::FRAC_PI_2,
    3. * std::f32::consts::FRAC_PI_2,
];

/// The centre of the head capsule in the chest frame: the head turns about it.
pub const HEAD_PIVOT: Vec3 = vec3(0., 0.6595, -0.0325);
/// The base of the neck in the chest frame, where the `NECK01` bone starts.
const NECK_BASE: Vec3 = vec3(0., 0.565, -0.019);
/// How far a prone soldier's neck swings the head up from its base, radians.
const NECK_EXTEND: f32 = 1.0;
/// How far the head tips back from the chest at most, radians: 44 deg,
/// inside the 45 deg the cervical spine extends (AAOS).
const NECK_EXTENSION: f32 = 0.768;
/// The aiming (right) eye in the head joint's frame.
const AIMING_EYE: Vec3 = vec3(0.032, 0.65, -0.125);
/// How far back over the neck an upright soldier carries the head off the
/// stock and the eyecups, metres: the ear over the shoulder, the neck near
/// upright.
const NECK_TUCK: f32 = 0.01;

/// A soldier's posed joints, relative to their feet. The model is drawn from
/// it and the damage volumes are built from it, so a bullet meets the limbs
/// the shooter sees: crawling elbows, a reloading hand and limbs on a ladder
/// included (#164).
#[derive(Clone, Copy)]
pub struct Figure {
    pub prone: f32,
    /// Full at crouch, fading to zero both standing and prone.
    crouch: f32,
    pub chest: Transform,
    pub arms: Transform,
    /// Left then right.
    pub thighs: [Limb; 2],
    pub shins: [Limb; 2],
    /// Left then right boot, how far the toes point down.
    pub boots: [f32; 2],
    /// On a ladder.
    pub climbing: bool,
    /// Shoulder joints after the clavicles follow the reach.
    pub shoulders: [Vec3; 2],
    /// Left then right elbow, in the arms frame.
    pub elbows: [Vec3; 2],
    /// Left (support) then right (grip) hand, in the arms frame.
    pub hands: [Vec3; 2],
    /// Reload progress from 0 to 1; 1 when not reloading.
    pub reload: f32,
    /// Where the rifle has moved from [`RIFLE`], in the arms frame: zero at
    /// the ready and [`AIM_RAISE`] once the sights are up (#717).
    pub raise: Vec3,
    /// Where the soldier looks, up positive, from [`Rig::looking`].
    pub look: f32,
    /// A drawn-only turn of the head about its hit capsule's centre, left
    /// positive: idle glances and leading a turn. The capsule does not move.
    pub glance: f32,
    /// The pelvis bone's turn and tilt through the stride, in the soldier
    /// frame on top of the chest's. The spine twists back up to the chest.
    pub pelvis: Quat,
    /// Left then right boot, how far it is turned about the vertical from
    /// facing the soldier's way, left positive: feet planted through a turn.
    pub foot_yaw: [f32; 2],
    /// Each hand's turn from rest in the arms frame while it holds something
    /// other than the rifle, such as binoculars; `None` on the rifle.
    pub hold: Option<OpticsHold>,
    /// How far each closed hand has rolled round what it holds, so its
    /// forearm meets the wrist without an impossible bend.
    pub rolls: [Quat; 2],
    /// Both hands hold the pistol instead of the rifle.
    pub pistol: bool,
}
impl Figure {
    /// `speed` is the soldier's velocity with their yaw taken out, and
    /// `reload` the seconds left on their reload timer.
    pub fn new(rig: &Rig, stride: f32, speed: Vec3, reload: f32) -> Self {
        Self::with_aim(rig, stride, speed, reload, 0.)
    }

    /// Idle glances and weight shifts, drawn only: every few seconds a
    /// soldier who is not aiming or moving fast looks a little aside and
    /// back on their own beat, and one standing at ease slowly rocks their
    /// hips over the loaded boot and back by their [`IdleProfile`]'s reach.
    /// `calm` fades both out as they aim or move.
    pub fn look_around(&mut self, seconds: f32, phase: f32, calm: f32) {
        self.look_around_with(seconds, phase, calm, IdleProfile::of(phase))
    }

    pub fn look_around_with(&mut self, seconds: f32, phase: f32, calm: f32, profile: IdleProfile) {
        let calm = calm.clamp(0., 1.);
        let scan = seconds * profile.scan_rate;
        let slow = (scan * 0.23 + phase).sin() + 0.5 * (scan * 0.61 + 1.7 * phase).sin();
        self.glance += 0.16 * (slow / 1.5).clamp(-1., 1.) * calm;
        if self.climbing {
            return;
        }
        let still = smoothstep((calm - 0.75) / 0.25) * (1. - self.prone);
        let rock = (std::f32::consts::TAU * seconds / profile.shift_period + 3.9 * phase).sin();
        self.move_hips(Vec3::X * (profile.shift_depth * rock * still));
    }

    /// Turn the head ahead of the body into a turn while the rifle lags
    /// slightly behind and the support clavicle protracts around the rib cage.
    /// `spin` is the turn rate, radians a second left positive. Drawn only.
    /// `held` is the duration of the turn in seconds ([`Footing::turning`]).
    /// When aiming, the cheek stays on the stock. Once the
    /// sight picture has settled, 0.25-0.7 s into the sweep, the face eases
    /// back from 10-15 deg ahead of the receiver to 3 deg.
    pub fn lead_held(&mut self, spin: f32, held: f32) {
        // Rocketbox's head leads the pelvis by 17 deg turning 90 deg at up to
        // 115 deg/s and by 29 deg at 145 deg/s: 2-3 deg as the turn sets
        // off, then about a seventh of a second of the turn, up to 26 deg
        // on a flick.
        let lead = (0.05 * smoothstep(spin.abs() / 0.4) + 0.15 * spin.abs()).min(0.45);
        let dragged = spin.abs() >= 1e-4 && self.prone <= 0.5 && self.hold.is_none();
        let drag = if dragged {
            (-0.09 * spin).clamp(-0.14, 0.14)
        } else {
            0.
        };
        let weld = (self.raise.y / AIM_RAISE.y).clamp(0., 1.);
        let settled = weld * smoothstep((held - 0.25) / 0.45);
        let on_stock = drag + spin.signum() * lead.min(0.052);
        self.glance += (spin.signum() * lead).lerp(on_stock, settled);
        if !dragged {
            return;
        }
        let pocket = self.arms.transform_point(self.shoulders[1]);
        let lag = Quat::from_rotation_y(drag);
        self.arms.rotation = lag * self.arms.rotation;
        self.arms.translation = pocket + lag * (self.arms.translation - pocket);
        // Protract the left clavicle and deltoid 3-4 cm around the rib cage as
        // the support arm reaches across the chest during an aim sweep.
        let pull = (-drag / 0.14).clamp(-1., 1.);
        let scale = 1. - self.prone;
        self.shoulders[0] += vec3(
            0.024 * pull + 0.014 * pull.abs(),
            0.008 * pull.abs(),
            -0.020 * pull - 0.014 * pull.abs(),
        ) * scale;
        self.settle_arms();
    }

    /// Lean the upper body into a change of speed, in the soldier's frame:
    /// forward as it sets off, back as it stops, into a sidestep. Drawn
    /// only, and held under 2.6 degrees.
    pub fn brace(&mut self, accel: Vec3) {
        let tip = (0.006 * accel.z).clamp(-0.045, 0.045);
        let side = (-0.005 * accel.x).clamp(-0.035, 0.035);
        let q = Quat::from_rotation_x(tip) * Quat::from_rotation_z(side);
        let pelvis = self.chest.translation;
        self.chest.rotation = q * self.chest.rotation;
        self.arms.translation = pelvis + q * (self.arms.translation - pelvis);
        self.arms.rotation = q * self.arms.rotation;
    }

    /// Lean the upper body into a [`Surge`]: forward as the soldier sets
    /// off, back as they stop and into a sidestep, about 2 deg for a walk's
    /// 1.4 m/s and never past 4. Drawn only.
    pub fn lean_into(&mut self, surge: Vec3) {
        let tip = (0.15 * surge.z).clamp(-0.07, 0.07);
        let side = (-0.15 * surge.x).clamp(-0.05, 0.05);
        let q = Quat::from_rotation_x(tip) * Quat::from_rotation_z(side);
        let pelvis = self.chest.translation;
        self.chest.rotation = q * self.chest.rotation;
        self.arms.translation = pelvis + q * (self.arms.translation - pelvis);
        self.arms.rotation = q * self.arms.rotation;
    }

    pub fn breathe(&mut self, seconds: f32, phase: f32, effort: f32) {
        self.breathe_with(seconds, phase, effort, IdleProfile::of(phase))
    }

    pub fn breathe_with(&mut self, seconds: f32, phase: f32, effort: f32, profile: IdleProfile) {
        use std::f32::consts::TAU;
        let effort = effort.clamp(0., 1.);
        let still = 1. - 0.6 * self.prone;
        let rate = profile.breath_hz;
        let breath = (TAU * (rate + 0.3 * effort) * seconds + phase).sin();
        let sway = (TAU * 0.09 * seconds + 2.3 * phase).sin();
        let q = Quat::from_rotation_y(0.012 * sway * still)
            * Quat::from_rotation_z(0.006 * sway * still)
            * Quat::from_rotation_x(-(0.009 + 0.012 * effort) * breath * still);
        let pelvis = self.chest.translation;
        self.chest.rotation = q * self.chest.rotation;
        self.arms.translation = pelvis + q * (self.arms.translation - pelvis);
        self.arms.rotation = q * self.arms.rotation;
    }

    /// A drawn-only way of standing that differs from soldier to soldier:
    /// the shoulders tilted, the trunk turned from the feet, the muzzle
    /// carried higher or lower and the knees more or less bent, from their
    /// [`IdleProfile`]. `phase` is the soldier's own; `idle` fades it out as
    /// they aim or move.
    pub fn habit(&mut self, phase: f32, idle: f32) {
        self.habit_with(phase, idle, IdleProfile::of(phase))
    }

    pub fn habit_with(&mut self, phase: f32, idle: f32, profile: IdleProfile) {
        let idle = idle.clamp(0., 1.) * (1. - self.prone);
        let q = Quat::from_rotation_z(0.055 * habit_draw(phase, 1.3) * idle)
            * Quat::from_rotation_y(profile.yaw * idle);
        let pelvis = self.chest.translation;
        self.chest.rotation = q * self.chest.rotation;
        self.arms.translation = pelvis + q * (self.arms.translation - pelvis);
        self.arms.rotation = q * self.arms.rotation;
        // The muzzle rides higher or lower about the shoulders, which stay
        // square over the hips instead of rolling forward with it.
        let pivot = vec3(0., 0.446, -0.015);
        let shoulders = self.arms.transform_point(pivot);
        self.arms.rotation =
            (self.arms.rotation * Quat::from_rotation_x(-profile.muzzle_rad * idle)).normalize();
        self.arms.translation = shoulders - self.arms.rotation * pivot;
        // Some stand taller, some sink into their knees.
        self.move_hips(Vec3::NEG_Y * (profile.sink * idle));
    }

    /// Draw-only low ready. Keep the simulation's phase and planted prints.
    /// The free boot reaches a little earlier or later above the ground.
    pub fn tactical(&mut self, speed: Vec3, aim: f32, style: Movement, filtered_pace: f32) {
        let pace = speed.xz().length();
        let weight = smoothstep((filtered_pace - 0.18) / 1.15)
            * (1. - smoothstep((pace.max(filtered_pace) - 1.6) / 1.1))
            * (1. - smoothstep(aim))
            * (1. - self.crouch)
            * (1. - self.prone)
            * (1. - smoothstep((speed.y.abs() - 0.1) / 0.25));
        if weight <= 0. || self.climbing || self.hold.is_some() {
            return;
        }
        // End the extra reach before the last plant. The gait owns the
        // footfall even when a snapshot drops straight to a shuffle.
        let reach = speed.with_y(0.).normalize_or_zero()
            * (weight * style.stride_reach_m * smoothstep((pace - 0.8) / 0.6));
        let offsets = self
            .soles()
            .map(|[heel, ball]| reach * smoothstep((heel.y.min(ball.y) - 0.01) / 0.05));
        self.shift_legs(Vec3::NEG_Y * (weight * style.tactical_drop_m), offsets);
        // Use the same shoulder pivot as carry, before grip IK.
        let pivot = shoulder(1.).midpoint(shoulder(-1.));
        let at = self.arms.rotation * pivot;
        let ready =
            smoothstep(pace / 1.4) * (1. - smoothstep(self.reload.min(1. - self.reload) * 8.));
        self.arms.rotation *=
            Quat::from_rotation_x((WALK_DIP - style.tactical_dip_rad) * weight * ready);
        self.arms.translation += at - self.arms.rotation * pivot;
    }

    /// Moves the hips, the trunk and the rifle by `by`, the boots staying
    /// where they stand and the knees bending to meet them.
    fn move_hips(&mut self, by: Vec3) {
        if by == Vec3::ZERO {
            return;
        }
        self.shift_legs(by, [Vec3::ZERO; 2]);
    }

    fn shift_legs(&mut self, by: Vec3, offsets: [Vec3; 2]) {
        self.chest.translation += by;
        self.arms.translation += by;
        for (i, offset) in offsets.into_iter().enumerate() {
            let (hip, ankle) = (
                self.thighs[i].at.translation + by,
                self.shins[i].end() + offset,
            );
            let open =
                self.shins[i].at.translation - self.thighs[i].at.translation.lerp(ankle, 0.5);
            let knee = knee(hip, ankle, self.thighs[i].length, open + Vec3::NEG_Z * 1e-3);
            self.thighs[i] = Limb::between(hip, knee);
            self.shins[i] = Limb::between(knee, ankle);
        }
    }

    /// How fully each boot's heel and ball bear on level ground, 0 to 1:
    /// a heel's is 1 from heel strike until it starts to rise.
    pub fn sole_contact(&self) -> [[f32; 2]; 2] {
        self.soles()
            .map(|sole| sole.map(|p| 1. - smoothstep(p.y.max(0.) / PIN_HEEL_UP)))
    }

    /// The heel and ball of each boot, in the soldier frame: where
    /// [`Figure::stand_on`] needs the ground.
    pub fn soles(&self) -> [[Vec3; 2]; 2] {
        [0, 1].map(|i| {
            let (ankle, boot) = (self.shins[i].end(), self.boot([-1., 1.][i]));
            SOLE.map(|p| ankle + boot * p)
        })
    }

    /// Stands the boots on uneven ground, drawn only: `ground` is the point
    /// on the ground under the heel and ball of each boot ([`Figure::soles`])
    /// and its normal, in the soldier frame (see `Range::footing`). Each boot
    /// rests on the highest ground under it and a flat one tips with the
    /// slope, the knee bending to meet it. A trailing boot short of its
    /// ground rises onto the ball, and the hips drop only as far as the
    /// lower leg still needs to reach. A soldier with no ground within
    /// `OFF_THE_GROUND` under any heel or ball is in the air: the legs hang.
    pub fn stand_on(&mut self, ground: [[(Vec3, Vec3); 2]; 2]) {
        let weight = (1. - self.prone) * f32::from(!self.climbing);
        let flat = |(at, n): (Vec3, Vec3)| at.y == 0. && n == Vec3::Y;
        let flying = |(at, _): (Vec3, Vec3)| at.y < -OFF_THE_GROUND;
        if weight <= 0.
            || ground.iter().flatten().all(|&g| flat(g))
            || ground.iter().flatten().all(|&g| flying(g))
        {
            return;
        }
        let mut ankles = [Vec3::ZERO; 2];
        let mut normals = [Vec3::Y; 2];
        // How far each boot is already off its heel on level ground.
        let heel_off = self.boots.map(|pitch| smoothstep(pitch / 0.2));
        for i in 0..2 {
            // Walls and overhangs give no footing.
            let under = ground[i].map(|(at, n)| {
                let n = n.normalize_or(Vec3::Y);
                (
                    at.with_y(at.y.clamp(-MAX_FOOTING, MAX_FOOTING)),
                    if n.y < 0.5 { Vec3::Y } else { n },
                )
            });
            // The ground at `p` is the highest of the planes under the heel
            // and ball, so a boot over a stair's edge rests on its nosing.
            let height = |p: Vec3| {
                under
                    .map(|(at, n)| at.y - (n.x * (p.x - at.x) + n.z * (p.z - at.z)) / n.y)
                    .into_iter()
                    .fold(f32::MIN, f32::max)
            };
            let n = if under[0].0.y >= under[1].0.y {
                under[0].1
            } else {
                under[1].1
            };
            normals[i] = n;
            let ankle = self.shins[i].end();
            // A boot flat on the ground tips with the slope; one landing or
            // swinging keeps its own pitch, heel first.
            let planted = 1. - smoothstep((ankle.y - ANKLE) / PLANTED);
            let side = [-1., 1.][i];
            let sole = |f: &Self| SOLE.map(|p| ankle + f.boot(side) * p);
            let clear = sole(self).map(|p| p.y).into_iter().fold(f32::MAX, f32::min);
            let toes = Quat::from_rotation_y(self.foot_yaw[i] - side * 0.08) * Vec3::NEG_Z;
            // How far the ground climbs per metre along the boot.
            let climb = -(n.x * toes.x + n.z * toes.z) / n.y;
            self.boots[i] -= climb.atan() * planted * weight;
            // The sole keeps the clearance it had over level ground.
            let over = sole(self)
                .map(|p| p.y - height(p))
                .into_iter()
                .fold(f32::MAX, f32::min);
            ankles[i] = ankle + Vec3::Y * ((clear - over) * weight);
        }
        // The lower leg reaches no further than nearly straight.
        let legs = [0, 1].map(|i| 0.995 * (self.thighs[i].length + self.shins[i].length));
        let reach = |i: usize| legs[i];
        // A trailing boot already off its heel and short of its ground rises
        // further onto the ball, as it does early walking uphill, by up to
        // 30 deg more; only what that cannot take drops the hips. A boot
        // standing flat stays flat.
        for i in 0..2 {
            let hip = self.thighs[i].at.translation;
            if heel_off[i] <= 0. || (ankles[i] - hip).length() <= reach(i) {
                continue;
            }
            let side = [-1., 1.][i];
            let (pitch, ball) = (self.boots[i], ankles[i] + self.boot(side) * BOOT_BALL);
            let (mut short, mut long) = (0f32, 0.52 * heel_off[i]);
            for _ in 0..12 {
                let mid = 0.5 * (short + long);
                self.boots[i] = pitch + mid;
                let ankle = ball - self.boot(side) * BOOT_BALL;
                if (ankle - hip).length() > reach(i) {
                    short = mid
                } else {
                    long = mid
                }
            }
            self.boots[i] = pitch + long * weight;
            ankles[i] = ball - self.boot(side) * BOOT_BALL;
        }
        // A boot on its ball tips up from the ground under it no further
        // than its sole bends, turning down about the ball: up a slope the
        // ground rises under the toes.
        for i in 0..2 {
            let side = [-1., 1.][i];
            for _ in 0..2 {
                let over = self.toe_roll(side, normals[i]) - MAX_TOE_ROLL;
                if over <= 0. {
                    break;
                }
                let ball = ankles[i] + self.boot(side) * BOOT_BALL;
                self.boots[i] -= over;
                ankles[i] = ball - self.boot(side) * BOOT_BALL;
            }
        }
        let drop = (0..2)
            .map(|i| {
                let hip = self.thighs[i].at.translation;
                let (level, up) = ((ankles[i] - hip).with_y(0.), hip.y - ankles[i].y);
                let stand = (reach(i).powi(2) - level.length_squared()).max(0.).sqrt();
                up - stand
            })
            .fold(0f32, f32::max);
        self.reach_ankles(ankles, legs, drop.min(MAX_HIP_DROP));
    }

    /// Drops the hips by `drop` and bends each knee so its ankle meets
    /// `ankles`, lifting an ankle the leg cannot reach `reach` of the way
    /// to.
    fn reach_ankles(&mut self, mut ankles: [Vec3; 2], reach: [f32; 2], drop: f32) {
        let hips = Vec3::NEG_Y * drop;
        self.chest.translation += hips;
        self.arms.translation += hips;
        for i in 0..2 {
            let (hip, old) = (self.thighs[i].at.translation + hips, self.shins[i].end());
            let level = (ankles[i] - hip).with_y(0.).length_squared();
            let low = hip.y - (reach[i].powi(2) - level).max(0.).sqrt();
            ankles[i].y = ankles[i].y.max(low);
            let open = self.shins[i].at.translation - self.thighs[i].at.translation.lerp(old, 0.5);
            let knee = knee(
                hip,
                ankles[i],
                self.thighs[i].length,
                open + Vec3::NEG_Z * 1e-3,
            );
            self.thighs[i] = Limb::between(hip, knee);
            self.shins[i] = Limb::between(knee, ankles[i]);
        }
    }

    /// How far a boot tips up onto its ball from ground with normal `n`,
    /// in the soldier frame: the bend its sole takes at the ball.
    fn toe_roll(&self, side: f32, n: Vec3) -> f32 {
        let boot = self.boot(side);
        (boot * Vec3::Z).dot(n).atan2((boot * Vec3::Y).dot(n))
    }

    /// How far a soldier standing at ease rests on one boot, for
    /// [`Figure::plant`]: each has their own side and depth from their
    /// [`IdleProfile`], so a rank does not stand in step.
    pub fn rest_load(phase: f32, idle: f32) -> f32 {
        IdleProfile::of(phase).load * idle.clamp(0., 1.)
    }

    /// Build the same moving pose for the visible soldier and hit volumes.
    pub fn with_aim(rig: &Rig, stride: f32, speed: Vec3, reload: f32, aim: f32) -> Self {
        Self::with_gait(rig, stride, speed, reload, aim, standard().gait)
    }

    pub fn with_gait(
        rig: &Rig,
        stride: f32,
        speed: Vec3,
        reload: f32,
        aim: f32,
        gait: Gait,
    ) -> Self {
        let movement = speed.clamp_length_max(3.) / 3.;
        // On a ladder the arms reach for the rungs and the knees lift in
        // turn (#113).
        let climbing = speed.y.abs() > 0.35 && speed.xz().length() < 0.25;
        let phase = stride.sin();
        let mut rig = *rig;
        rig.pelvis *= rig.crawl_sway(stride, speed);
        // The pelvis bone's turn on top of the chest's.
        let mut pelvis = rig.pelvis;
        // The head holds its heading against the chest's walking turn.
        let mut counter = 0.;
        // Transfer weight towards the planted leg. Move the rifle with
        // the chest and solve the knees from the shifted hips, keeping
        // the feet fixed in their own frame.
        if !climbing && speed.y.abs() < 0.35 {
            let weight = smoothstep(movement.xz().length() / 0.45) * (1. - rig.prone);
            // Drive the shoulders into the rifle without pitching the barrel.
            // Keep the shoulder pivot attached and sit the hips back so the
            // moving head stays inside the standing wall clearance.
            let standing = smoothstep((rig.chest.translation.y - 0.525) / 0.33);
            let drive = smoothstep(-movement.z / 0.72) * standing;
            let pivot = vec3(0., 0.446, -0.015);
            let shoulder = rig.chest.rotation * pivot;
            let pace = speed.xz().length();
            let run = smoothstep((pace - 1.5) / 1.2) * drive;
            rig.chest.rotation *= Quat::from_rotation_x(-0.09 * drive * (1. - 0.4 * run));
            rig.arms.translation += rig.chest.rotation * pivot - shoulder;
            // A walk vaults over the planted leg, the hips 4 cm higher at
            // mid-stance than at double support walking forward (Rocketbox
            // walks 3.4-4.6 cm) and 2.3 cm stepping aside, back or crouched.
            // A run sinks onto it and rises between steps. Both stay in the
            // same few centimetres, so the chest and head remain where
            // players aim.
            let ahead = smoothstep(-speed.z / pace.max(1e-3)) * standing * (1. - rig.crouch);
            // People change from a walk to a run at about 2 m/s and rise
            // and fall further the faster they go, with no lull between
            // (the hips 4 cm walking, 6-7 cm jogging). Here the vault's
            // peak moves from mid-stance to between steps, in step with
            // the run's, before the run's spring takes over from it; a
            // plain blend of the two would cancel to 1 cm at 2 m/s.
            let turn = std::f32::consts::FRAC_PI_2 * smoothstep((run - 0.3) / 0.15);
            let sprung = smoothstep((run - 0.4) / 0.6);
            let vault = (0.032 + gait.forward_vault_m * ahead) * (stride + turn).sin().powi(2);
            // Delay peak compression until just past mid-stance. Recover
            // higher in flight without lowering the chest seam at impact.
            let spring = 0.005 + 0.0629 * (stride - 0.08).cos().powi(4);
            let walk_only = (1. - run) * (1. - rig.crouch);
            let c = stride.cos();
            let mid_stance = c.abs().powf(1.6).copysign(c);
            let mid_lift = (stride + turn).cos().abs().powf(1.6);
            // The hips move about 2 cm over the planted boot (Perry: 2-2.5
            // cm each way at 1.3-1.5 m/s).
            let shift = vec3(
                -(gait.shift_m.lerp(0.021, run) * c + gait.mid_stance_m * mid_stance * walk_only),
                // A walk vaults over the planted leg with gentle hip compliance
                // for the loaded-side pelvic lift; a run sinks lower.
                -vault.lerp(spring, sprung) - 0.009 * mid_lift * mid_lift * walk_only,
                0.035 * drive + 0.012 * run,
            ) * weight;
            rig.hips = shift.z;
            // The swing hip dips 3.5 deg at mid-stance and the pelvis is
            // level at double support: human pelvic obliquity is 3-4 deg
            // each way (Perry; Rocketbox m_walk_neutral 7.9 deg in all).
            let walk_roll = (1. - run) * (1. - 0.5 * rig.crouch);
            let mid_roll =
                Quat::from_rotation_z(-gait.pelvis_roll_rad * mid_stance * weight * walk_roll);
            rig.pelvis *= mid_roll * pelvis_swing(stride, speed, rig.crouch, rig.prone);
            rig.chest.translation += shift;
            rig.arms.translation += shift;
            // The hips swing out over the loaded leg and the shoulders lean
            // back against them, so the head travels about half as far as
            // the belt. A run keeps the pack's roll into the stance leg.
            // Translate the stock without changing the sight line.
            let roll =
                shoulder_roll(stride, speed, rig.crouch, rig.prone) * weight * (-1.7).lerp(2., run);
            let shoulder = rig.chest.rotation * pivot;
            rig.chest.rotation = Quat::from_rotation_z(roll) * rig.chest.rotation;
            rig.arms.translation += rig.chest.rotation * pivot - shoulder;
            pelvis = rig.pelvis * Quat::from_rotation_z(-roll);
            // Walking, the shoulders turn against the pelvis, the rifle with
            // them until the sights come up; a run pumps the rifle instead.
            // The pelvis keeps its own turn.
            let (t, moving, _) = gait_clock(stride, speed, rig.crouch, rig.prone);
            let square = (1. - smoothstep(aim)) * (1. - run);
            let turn = -gait.shoulder_turn_rad * (t - std::f32::consts::TAU * 0.627).cos() * moving;
            let chest = Quat::from_rotation_y(turn * weight * square);
            let hub = rig.chest.translation;
            rig.chest.rotation = chest * rig.chest.rotation;
            counter = -0.8 * turn * weight * square;
            rig.arms.translation = hub + chest * (rig.arms.translation - hub);
            rig.arms.rotation = chest * rig.arms.rotation;
            pelvis = chest.inverse() * pelvis;
            // At the ready the knees give and the hips sit back. At the low
            // ready the trunk stands near upright, the neck over the
            // shoulders (Rocketbox's idles lean -2 to +1 deg); shouldering
            // the rifle the chest leans over the toes.
            let ready = ready_stance(speed, rig.prone) * (1. - rig.crouch) * standing;
            let shoulder = rig.chest.rotation * pivot;
            let over = READY_UPRIGHT.lerp(-0.09, smoothstep(aim));
            rig.chest.rotation *= Quat::from_rotation_x(over * ready);
            let sink = vec3(0., -0.035, 0.01) * ready;
            rig.chest.translation += sink;
            rig.arms.translation += sink + rig.chest.rotation * pivot - shoulder;
            // Put the sternum over the lead boot when shouldering the
            // weapon, standing or stepping any way; running, the trunk
            // keeps the run's own lean. Carry the stock with the eye,
            // keeping its pitch.
            let shouldered = smoothstep(aim) * smoothstep((reload_progress(reload) - 0.9) / 0.1);
            let eye = rig.chest.rotation * HEAD_PIVOT;
            rig.chest.rotation *= Quat::from_rotation_x(-0.105 * ready * shouldered);
            let up = rig.chest.rotation * Vec3::Y;
            let short = (AIM_LEAN - (-up.z).atan2(up.y)).max(0.);
            let brace =
                standing * (1. - rig.crouch) * (1. - smoothstep((pace - 1.8) / 1.2)) * shouldered;
            rig.chest.rotation = Quat::from_rotation_x(-short * brace) * rig.chest.rotation;
            rig.arms.translation += rig.chest.rotation * HEAD_PIVOT - eye;
        }
        let mut arms = rig.arms;
        if climbing {
            arms.translation.y += 0.14 + 0.06 * phase.abs();
            arms.rotation *= Quat::from_euler(
                EulerRot::XYZ,
                -0.55 + 0.18 * phase,
                0.12 * phase,
                0.14 * phase,
            );
        }
        let reload = reload_progress(reload);
        // Let the support elbow hang below the guard. Bring the grasp
        // another finger-width back when propped on it.
        let support = reload_pose_from(reload, CARRY_SUPPORT.lerp(PRONE_SUPPORT, rig.prone)).2;
        let limbs = [-1., 1.].map(|side| {
            let ([hip, knee, foot], pitch) = rig.leg(side, stride, speed);
            let (mut thigh, mut shin) = (Limb::between(hip, knee), Limb::between(knee, foot));
            if climbing {
                let lift = (phase * side).max(0.);
                thigh.at.rotation *= Quat::from_rotation_x(-0.65 * lift);
                shin.at.rotation *= Quat::from_rotation_x(0.85 * lift);
                // The shin hangs from the lifted knee, so the leg stays whole.
                shin.at.translation = thigh.end();
            }
            (thigh, shin, pitch)
        });
        let mut figure = Self {
            prone: rig.prone,
            crouch: rig.crouch * (1. - rig.prone),
            chest: rig.chest,
            arms,
            thighs: limbs.map(|l| l.0),
            shins: limbs.map(|l| l.1),
            boots: limbs.map(|l| l.2),
            climbing,
            shoulders: [-1., 1.].map(shoulder),
            elbows: [-1., 1.].map(|side| crawl_elbow(side, rig.prone, stride, movement)),
            hands: [
                RIFLE + support,
                RIFLE + GRIP + reload_cant(reload) * (PALM - GRIP),
            ],
            reload,
            raise: Vec3::ZERO,
            look: rig.look,
            glance: counter,
            // Leave the belt flat against the ground. The lumbar spine
            // takes half the pitch back before the rib cage rises.
            pelvis: pelvis * Quat::from_rotation_x(-0.4 * rig.prone),
            foot_yaw: [0.; 2],
            hold: None,
            rolls: [Quat::IDENTITY; 2],
            pistol: false,
        };
        let cant = reload_cant(reload);
        figure.hands[0] = RIFLE + GRIP + cant * (figure.hands[0] - RIFLE - GRIP);
        figure.carry(stride, speed, aim, rig.crouch);
        let mut figure = figure.aimed(aim);
        // In prone, bring the rear aperture under the right eye and just ahead of it.
        let tuck = vec3(-0.084, 0.028, -0.016) * rig.prone;
        figure.raise += tuck;
        for hand in &mut figure.hands {
            *hand += tuck;
        }
        // Let the clavicles alternate inside the jacket. When sighting,
        // the support shoulder reaches around the rib cage instead.
        let walk = smoothstep(-speed.z / 1.4) * (1. - smoothstep((-speed.z - 1.6) / 1.2));
        let swing = 0.024 * walk * (stride - 0.91).cos() * (1. - aim) * (1. - rig.prone);
        figure.shoulders[0].z -= 0.036 * smoothstep(aim) * (1. - rig.prone) + swing;
        figure.shoulders[1].z += swing;
        figure.shoulders[0] += vec3(0.022, -0.038, -0.075) * rig.prone;
        let resting = 1. - crawl_blend(rig.prone, movement);
        // Running, the arms pump about a shoulder girdle the trunk holds;
        // the clavicles follow the carry, not each footfall's throw.
        let pumping = smoothstep((speed.xz().length() - 2.4) / 0.8);
        let hints = figure.elbows;
        figure.solve_arms(resting);
        figure.follow_clavicles(1. - pumping);
        figure.elbows = hints;
        figure.solve_arms(resting);
        figure
    }

    /// Turn each clavicle about the sternum to follow its upper arm: up by a
    /// share of the arm's rise past the rest skin's A pose, so the shoulder
    /// joint comes up with a raised rifle and settles under a hanging arm.
    /// The clavicle's fore-aft reach (protraction, the walking swing) stays.
    /// Lying down, the shoulders keep their propped pose. `share` fades the
    /// follow out.
    fn follow_clavicles(&mut self, share: f32) {
        use crate::skeleton::{BONES, CLAVICLE_L, CLAVICLE_R, PELVIS, UPPERARM01_L, UPPERARM02_L};
        let weight = (1. - self.prone) * share;
        if weight <= 0. {
            return;
        }
        let rest_arm = (BONES[UPPERARM02_L].head - BONES[UPPERARM01_L].head)
            .normalize()
            .dot(Vec3::NEG_Y)
            .acos();
        let rest_reach = BONES[UPPERARM01_L].head - BONES[CLAVICLE_L].head;
        let rest_clavicle = (rest_reach.y / rest_reach.length()).asin();
        // From the chest frame to the arms frame.
        let chest = self.arms.rotation.inverse() * self.chest.rotation;
        let to_arms = self.arms.to_matrix().inverse();
        for (i, (side, bone)) in [(-1., CLAVICLE_L), (1., CLAVICLE_R)]
            .into_iter()
            .enumerate()
        {
            let upper = chest.inverse() * (self.elbows[i] - self.shoulders[i]);
            let elevation = upper
                .normalize_or(Vec3::NEG_Y)
                .dot(Vec3::NEG_Y)
                .clamp(-1., 1.)
                .acos();
            let sternum =
                to_arms.transform_point3(self.chest.transform_point(BONES[bone].head - PELVIS));
            let reach = self.shoulders[i] - sternum;
            let local = chest.inverse() * reach;
            let now = (local.y / local.length()).asin();
            let goal = rest_clavicle + CLAVICLE_FOLLOW * (elevation - rest_arm);
            let turned = |share: f32| {
                let turn = (goal - now) * weight * share;
                sternum + Quat::from_axis_angle(chest * Vec3::Z, side * turn) * reach
            };
            // Never lift a shoulder out of reach of the hand on the rifle:
            // near a straight arm, turn only as far as the arm still spans.
            let wrist = crate::skeleton::wrist(side, self.hands[i], self.hand_rotations()[i]);
            let span = (crate::skeleton::UPPER_ARM + crate::skeleton::FOREARM - 0.002)
                .max(self.shoulders[i].distance(wrist));
            let (mut low, mut high) = (0f32, 1f32);
            if turned(1.).distance(wrist) > span {
                for _ in 0..12 {
                    let mid = 0.5 * (low + high);
                    if turned(mid).distance(wrist) > span {
                        high = mid;
                    } else {
                        low = mid;
                    }
                }
                high = low;
            }
            self.shoulders[i] = turned(high);
        }
    }

    /// Each hand's turn from the skinned skeleton's rest, in the arms frame:
    /// round the pistol grip, and under the handguard or reaching for the
    /// magazine, or as [`Figure::hold`] sets them off the rifle.
    pub fn hand_rotations(&self) -> [Quat; 2] {
        let set = self.set_grips();
        [self.rolls[0] * set[0], self.rolls[1] * set[1]]
    }

    /// Each hand's turn before it rolls to meet its forearm.
    fn set_grips(&self) -> [Quat; 2] {
        if let Some(hold) = self.hold {
            return hold.turns;
        }
        let tilt = reload_pose(self.reload).3;
        let cant = reload_cant(self.reload);
        [
            cant * Quat::from_rotation_x(tilt) * crate::skeleton::grip_rotation(-1.),
            cant * crate::skeleton::grip_rotation(1.),
        ]
    }

    /// How far the head pitches up from the chest about [`HEAD_PIVOT`]:
    /// it keeps the eyes forward as the chest tips into crouch and prone,
    /// level at rest and a little down on the stock, then turns most of the
    /// way to where the rifle aims.
    pub fn head_pitch(&self) -> f32 {
        let down = -(self.chest.rotation * Vec3::NEG_Z).y;
        // In prone the neck cannot fully undo the trunk's pitch. Keep
        // some forward inclination even when looking straight ahead.
        let weld = (self.raise.y / AIM_RAISE.y).clamp(0., 1.);
        let dip = FRANKFORT_REST.lerp(-HEAD_DIP, weld.max(self.prone));
        (down.clamp(-1., 1.).asin() + dip - 0.015 * self.prone + 0.9 * self.look).clamp(-0.7, 1.3)
    }

    /// The head joint used by the face, skeleton and damage capsule.
    /// The cheek settles onto a raised stock about the same pivot as a nod.
    pub fn head(&self) -> Transform {
        let weld = (self.raise.y / AIM_RAISE.y).clamp(0., 1.);
        let turn = |pitch: f32| {
            self.chest.rotation
                * Quat::from_rotation_y(self.glance)
                * Quat::from_rotation_x(pitch)
                * Quat::from_rotation_z(-0.13 * weld)
                * Quat::from_rotation_x(-0.05 * weld)
        };
        // The neck extends no further than it bends back; looking further
        // up, lying down over the rifle, the eyes turn up in the head, which
        // pitches down about the aiming eye so the sight picture holds.
        let free = self.head_pitch();
        let pitch = free.min(NECK_EXTENSION + 0.05 * weld);
        let rotation = turn(pitch);
        let sighting =
            turn(free) * (AIMING_EYE - HEAD_PIVOT) - rotation * (AIMING_EYE - HEAD_PIVOT);
        // Lying down, the neck extends from its base so the head rises
        // over the shoulders and sits 5 cm back, the cheek on the stock
        // comb behind the receiver with the eye behind the rear sight.
        let extend = Quat::from_rotation_x(NECK_EXTEND * self.prone);
        let pivot = NECK_BASE + extend * (HEAD_PIVOT - NECK_BASE);
        // Off the stock and the eyecups.
        let glassing = self.hold.is_some_and(|h| h.raised);
        let tuck = NECK_TUCK * (1. - weld) * (1. - self.prone) * f32::from(!glassing);
        Transform::from_translation(
            self.chest.transform_point(pivot) - rotation * HEAD_PIVOT
                + self.chest.rotation * Vec3::Z * tuck
                + Vec3::Z * (0.052 * self.prone)
                + sighting,
        )
        .with_rotation(rotation)
    }

    /// Plants the feet through a turn on the spot, drawn only: each leg turns
    /// about the vertical under the chest by `turn` (left positive) and its
    /// boot lifts by `lift` metres; the pelvis follows the feet and the
    /// spine twists back up to the chest.
    pub fn plant(&mut self, turn: [f32; 2], lift: [f32; 2], load: f32) {
        self.plant_with(turn, lift, load, standard().turn)
    }

    pub fn plant_with(&mut self, turn: [f32; 2], lift: [f32; 2], load: f32, tune: Turn) {
        if turn == [0.; 2] && lift == [0.; 2] && load == 0. {
            return;
        }
        // The soldier turns about their origin, so the planted soles turn
        // back about it and stay where they stand.
        let pivot = Vec3::ZERO;
        // The pelvis leads the turn: it keeps only a third of the planted
        // feet's lag, and the thighs twist in the hip joints for the rest.
        // A lifted boot's swing ahead does not pull the pelvis round.
        let planted = lift.map(|l| 1. - 0.5 * (l / tune.lift_m).clamp(0., 1.));
        let pelvis_turn = (turn[0] * planted[0] + turn[1] * planted[1]) / (planted[0] + planted[1])
            * tune.pelvis_lag;
        let hips = Quat::from_rotation_y(pelvis_turn);
        // The hip over the loaded boot rides up and the free one drops, the
        // free knee bending (Rocketbox's idles roll the pelvis 2.5 deg).
        let tilt = Quat::from_rotation_z(0.045 * load.clamp(-1., 1.));
        self.pelvis = hips * tilt * self.pelvis;
        // Move the hips and carried load over the supporting boot without
        // translating the pivot that keeps the planted soles in place:
        // 5.5 cm under a full step (Rocketbox's turns move the pelvis 2-7 cm
        // toward the support ankle), 2-4 cm resting at ease. The hips sink a
        // little under the load, and 1.8 cm in all while a foot is up
        // (Rocketbox's pelvis sits 1-2 cm low through its steps).
        let load = load.clamp(-1., 1.);
        let up = (lift[0].max(lift[1]) / tune.lift_m).clamp(0., 1.);
        let sink = 0.008 * load.abs() + 0.010 * up;
        let shift = hips * vec3(tune.shift_m * load, -sink, 0.);
        self.chest.translation += shift;
        self.arms.translation += shift;
        for i in 0..2 {
            let foot = Quat::from_rotation_y(turn[i]);
            let centre = pivot.with_y(self.chest.translation.y - shift.y);
            let hip = centre + shift + hips * tilt * (self.thighs[i].at.translation - centre);
            // Clear the planted calf with a gentle heel lift (~7.5 deg, matching
            // Rocketbox 7.3–8.2 deg) and return to level before touchdown.
            let swing = (lift[i] / tune.lift_m).clamp(0., 1.);
            // Step ~4.4 cm outside the pelvis line during transfer so knees and
            // boots keep Rocketbox-like separation without flicking sideways,
            // moving out as the boot comes up, not across the ground.
            let out = hips * Vec3::X * [-0.044, 0.044][i] * swing * swing;
            self.boots[i] = self.boots[i].lerp(self.boots[i].max(0.13), swing);
            let ankle = pivot + foot * (self.shins[i].end() - pivot) + out + Vec3::Y * lift[i];
            // A planted knee tracks its toes; a lifted one swings with the
            // pelvis and stays open enough to keep both leg silhouettes distinct.
            let aim = Quat::from_rotation_y(turn[i] + (pelvis_turn - turn[i]) * swing);
            let (from, to) = (self.thighs[i].at.translation, self.shins[i].end());
            let open = self.shins[i].at.translation - from.lerp(to, 0.5);
            let knee = knee(
                hip,
                ankle,
                self.thighs[i].length,
                aim * (open + Vec3::NEG_Z * 1e-3) + out * 0.9,
            );
            self.thighs[i] = Limb::between(hip, knee);
            self.shins[i] = Limb::between(knee, ankle);
            self.foot_yaw[i] += turn[i];
        }
    }

    /// How a boot is turned in the soldier frame: rolled heel to toe by the
    /// gait and turned with the planted feet; lying down it turns out and
    /// rolls onto its side, and on a ladder it follows the shin.
    pub fn boot(&self, side: f32) -> Quat {
        let i = usize::from(side > 0.);
        let shin = self.shins[i];
        let ankle = shin.end();
        let lift = ((ankle.y - 0.067) / 0.149).clamp(0., 1.);
        let follow = if self.climbing { lift } else { self.prone };
        let rest = Quat::from_rotation_y(self.foot_yaw[i] - side * 0.08)
            * Quat::from_rotation_x(-self.boots[i]);
        let lying = if self.climbing {
            shin.at.rotation
        } else {
            prone_boot(side, shin.at.translation, ankle)
        };
        rest.slerp(lying, smoothstep(follow))
    }

    /// What the skinned skeleton follows for this figure, in the soldier
    /// frame. The client also reads the boots' roll from the posed kit.
    pub fn drivers(&self) -> crate::skeleton::Drivers {
        let turns = self.hand_rotations();
        let arm = |p| self.arms.transform_point(p);
        crate::skeleton::Drivers {
            chest: self.chest,
            pelvis: self.pelvis,
            head: self.head(),
            arms: self.arms,
            hips: self.thighs.map(|t| t.at.translation),
            knees: self.shins.map(|s| s.at.translation),
            ankles: self.shins.map(|s| s.end()),
            feet: [Quat::IDENTITY; 2],
            shoulders: self.shoulders.map(arm),
            elbows: [arm(self.elbows[0]), arm(self.elbows[1])],
            held: [arm(self.hands[0]), arm(self.hands[1])],
            hands: turns.map(|t| self.arms.rotation * t),
            fingers: self.hold.map_or(crate::skeleton::RIFLE_FINGERS, |h| {
                glasses_fingers(h.raised)
            }),
            rifle: self
                .hold
                .is_none()
                .then(|| self.arms.rotation * reload_cant(self.reload)),
        }
    }

    /// Solves the elbows onto the skeleton's fixed upper arm and forearm,
    /// bent the way they already point, so the arm capsules match the drawn
    /// arms.
    pub fn settle_arms(&mut self) {
        self.solve_arms(0.);
    }

    /// The chest as the jacket draws it. The jacket keeps its counter-turn
    /// to the stride through the handoff to the ragdoll.
    pub fn jacket(&self) -> Transform {
        let mut chest = self.chest;
        let stride = self.shins[0].end().z - self.shins[1].end().z;
        let upright = ((chest.translation.y - 0.28) / 0.38).clamp(0., 1.);
        chest.rotation *= Quat::from_rotation_y((stride * 0.11).clamp(-0.1, 0.1) * upright);
        chest
    }

    /// The pelvis to draw on [`Self::jacket`]. The pelvis sits on the chest,
    /// so this takes the jacket's counter-turn back off it. The seat then
    /// turns with the thighs, 8-10 deg in all at a walk, not twice as far.
    pub fn seat(&self) -> Quat {
        self.pelvis * self.chest.rotation * self.jacket().rotation.inverse()
    }

    /// Carry the rifle as it is drawn when the aim is steady: the braced
    /// support arm, the seated gloves and the stock at the cheek. The arm
    /// capsules use this pose, so they follow the drawn elbows.
    pub fn carrying_rifle(mut self) -> Self {
        self.carry_rifle();
        self
    }

    fn carry_rifle(&mut self) {
        if self.hold.is_some() || self.climbing {
            return;
        }
        self.ready_support();
        let grip = self.brace_carry();
        if self.reload < 1. {
            if grip > 0. {
                self.brace_support(grip);
            }
        } else {
            self.seat_support(self.support_turn());
        }
        self.seat_stock();
    }

    /// A loaded clavicle follows the rifle at low ready.
    pub fn ready_support(&mut self) {
        if self.hold.is_none() && !self.climbing && self.prone == 0. {
            let ready = (1. - self.raise.y / AIM_RAISE.y).clamp(0., 1.);
            self.shoulders[0].z = self.shoulders[0].z.lerp(shoulder(-1.).z, 0.85 * ready);
        }
    }

    /// At low ready carry the stock closer to the centreline. Let the
    /// support shoulder reach around the ribs. Moving the pole alone
    /// cannot bend a fixed-length arm or shorten the cross-body reach.
    /// Returns how firmly the support hand holds the fore-end.
    pub fn brace_carry(&mut self) -> f32 {
        let raise = (self.raise.y / AIM_RAISE.y).clamp(0., 1.);
        let grip = 1. - reload_phases(self.reload).0;
        let brace = grip * (1. - self.prone);
        let low = brace * (1. - raise);
        self.shoulders[0] += vec3(0.025 * brace + 0.010 * low, 0., -0.018 * low);
        let shift = Vec3::NEG_X * (0.054 * low);
        self.raise += shift;
        for hand in &mut self.hands {
            *hand += shift;
        }
        grip
    }

    /// Roll the support glove with the forearm while the finger pads keep
    /// their contacts on the underside and far side of the guard.
    pub fn support_turn(&self) -> Quat {
        use crate::skeleton::hand_turn;
        let raise = (self.raise.y / AIM_RAISE.y).clamp(0., 1.);
        let ready = hand_turn(-1., vec3(0.38, 0.35, 0.86), vec3(0.72, 0.47, -0.51));
        let aim = hand_turn(-1., vec3(0.42, 0.29, 0.86), vec3(0.56, 0.69, -0.46));
        let prone = hand_turn(-1., vec3(0.05, 0.56, 0.83), vec3(0.69, 0.58, -0.435));
        ready.slerp(aim, raise).slerp(prone, self.prone)
    }

    /// Seat both gloves on the rifle, out of a reload, and brace the
    /// support elbow.
    pub fn seat_support(&mut self, turn: Quat) {
        self.rolls[0] = turn * crate::skeleton::grip_rotation(-1.).inverse();
        // Offset to the pad under the index, inside the 5 mm grip tolerance.
        self.hands[0] =
            self.raise + RIFLE + CARRY_SUPPORT.lerp(PRONE_SUPPORT, self.prone) + SUPPORT_PAD;
        // Seat the firing glove slightly farther forward on the grip,
        // keeping the middle phalanx outside the front strap as it curls.
        self.hands[1] += Vec3::NEG_Z * 0.008;
        let rear = crate::skeleton::wrist(1., self.hands[1], self.hand_rotations()[1]);
        self.elbows[1] = crate::skeleton::elbow(self.shoulders[1], rear, self.elbows[1]);
        self.brace_support(1.);
    }

    /// Brace the support elbow just outside the shoulder through a step,
    /// or keep it planted lying down.
    pub fn brace_support(&mut self, grip: f32) {
        let wrist = crate::skeleton::wrist(-1., self.hands[0], self.hand_rotations()[0]);
        // Near extension the bend plane loses its normal. Supply chest
        // down as the elbow direction (Holden's two-joint pole rule).
        let down = self.arms.rotation.inverse() * (self.chest.rotation * Vec3::NEG_Y);
        let lateral = self.arms.rotation.inverse() * (self.jacket().rotation * Vec3::X);
        // Start below and outside the shoulder. The two-bone projection
        // absorbs part of a sideways correction, so compensate for that
        // loss to keep the elbow just outside the shoulder through a step.
        let shoulder = self.shoulders[0];
        let hint = shoulder + down * crate::skeleton::UPPER_ARM - lateral * 0.26;
        let elbow = support_elbow(shoulder, wrist, self.elbows[0].lerp(hint, grip), down);
        let error = lateral.dot(elbow - shoulder) + 0.012;
        let braced = crate::skeleton::elbow(shoulder, wrist, elbow - lateral * error * 1.90 * grip);
        // Keep the planted elbow (and the crawl phase). Roll the bend
        // plane slightly to compensate for the new wrist position.
        let axis = (wrist - shoulder).normalize_or(Vec3::NEG_Z);
        let prop = crate::skeleton::elbow(shoulder, wrist, self.elbows[0]);
        let planted = shoulder + Quat::from_axis_angle(axis, 0.12 * grip) * (prop - shoulder);
        self.elbows[0] = crate::skeleton::elbow(shoulder, wrist, braced.lerp(planted, self.prone));
    }

    /// Align the rear aperture with the aiming eye.
    /// Move the carried assembly together. Keep the prone elbows on the
    /// ground and leave the initial head lead at the start of a turn intact.
    pub fn seat_stock(&mut self) {
        if self.hold.is_some() || self.climbing {
            return;
        }
        let weld = (self.raise.y / AIM_RAISE.y).clamp(0., 1.).max(self.prone)
            * (1. - reload_phases(self.reload).0);
        if weld <= 0. {
            return;
        }
        let eye = self.head().transform_point(vec3(0.032, 0.65, -0.125));
        let aperture = self
            .arms
            .transform_point(RIFLE + self.raise + vec3(0., 0.01, -0.274));
        let gap = self.arms.rotation.inverse() * (eye - aperture);
        // Keep 7-10 cm behind the rear aperture. The planted elbows
        // constrain the vertical adjustment when prone.
        let relief = 0.078.lerp(0.098, self.prone);
        let offset = vec3(gap.x, gap.y * (1. - self.prone), gap.z - relief);
        self.arms.translation += self.arms.rotation * offset.clamp_length_max(0.045) * weld;
    }

    fn solve_arms(&mut self, resting: f32) {
        let set = self.set_grips();
        // At rest load both elbows, even if the free IK solution would
        // hover. Release the contact during a crawl, reload or steep aim.
        let contact = resting
            * smoothstep((self.prone - 0.85) / 0.15)
            * smoothstep((self.reload - 0.9) / 0.1)
            * (1. - smoothstep((self.look.abs() - 0.02) / 0.15));
        // The ground's normal and height in the arms frame.
        let up = self.arms.rotation.inverse() * Vec3::Y;
        let floor = PROPPED_ELBOW - self.arms.translation.y;
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let from = self.shoulders[i];
            // Lying down, each elbow reaches for the ground under the chest,
            // a little out to the side, and props it up.
            let hint = self.elbows[i] + (vec3(side * 0.1, 0., 0.) - up * 0.4) * self.prone;
            // On the pistol grip the firing elbow swings out to the side, so
            // the forearm comes in across the grip rather than along it.
            let flare = FLARE[0].lerp(FLARE[1], (self.raise.y / AIM_RAISE.y).clamp(0., 1.));
            let hint = hint + flare * f32::from(i == 1 && self.hold.is_none()) * (1. - self.prone);
            // The fist rolls round the grip it closes on until the forearm
            // runs into the back of the hand; the wrist takes only what is
            // left across the grip.
            let stack = set[i] * crate::skeleton::finger_stack(side);
            let (held, prone) = (self.hands[i], self.prone);
            // Only the support palm rolls under the guard. Keep the
            // index along the receiver and both binocular grips fixed.
            let most = (MAX_ROLL + 0.21 * prone) * f32::from(self.hold.is_none() && i == 0);
            let solve = |roll: f32| {
                let turn = Quat::from_axis_angle(stack, roll) * set[i];
                let wrist = crate::skeleton::wrist(side, held, turn);
                let mut elbow = crate::skeleton::elbow(from, wrist, hint);
                if prone > 0. {
                    let height = elbow.dot(up);
                    elbow = prop_elbow(
                        from,
                        wrist,
                        elbow,
                        up,
                        height.max(floor).lerp(floor, contact),
                    );
                }
                (turn, wrist, elbow)
            };
            let mut roll = 0.;
            if most == 0. {
                self.rolls[i] = Quat::IDENTITY;
                self.elbows[i] = solve(0.).2;
                continue;
            }
            for _ in 0..3 {
                let (turn, wrist, elbow) = solve(roll);
                let reach = (wrist - elbow).reject_from_normalized(stack);
                let rest = (turn * crate::skeleton::forearm(side)).reject_from_normalized(stack);
                roll =
                    (roll + stack.dot(rest.cross(reach)).atan2(rest.dot(reach))).clamp(-most, most);
            }
            self.rolls[i] = Quat::from_axis_angle(stack, roll);
            self.elbows[i] = solve(roll).2;
        }
    }

    // Keep both hands on the weapon. Pitch about the shoulder line so
    // neither upper arm detaches when the muzzle dips. The stock settles
    // after each footfall, while the elbows alternate with the opposite leg.
    fn carry(&mut self, stride: f32, speed: Vec3, aim: f32, crouch: f32) {
        let pace = speed.xz().length();
        let calm = (1. - smoothstep(aim))
            * (1. - self.prone)
            * (1. - smoothstep((speed.y.abs() - 0.1) / 0.25))
            * (1. - smoothstep(self.reload.min(1. - self.reload) * 8.));
        let weight = smoothstep(pace / 1.6) * calm;
        // Standing or walking slowly the muzzle settles to a low ready.
        let low = LOW_READY * (1. - smoothstep(pace / 1.6)) * calm;
        if weight <= 0. && low <= 0. {
            return;
        }
        let run = smoothstep((-speed.z - 1.6) / 2.8) * (1. - crouch);
        let swing = (stride - 0.28).sin();
        // The walking rifle bottoms out 80 ms after the hips cross
        // the loaded boot. At a run the impact reaches it almost at once.
        let peak = (0.08 * pace * gait_rate(speed, 1.75)).lerp(0.10, run);
        let width = 0.3 * std::f32::consts::TAU;
        let after = (2. * (stride - peak) + width * 0.5).rem_euclid(std::f32::consts::TAU) / width;
        let impact = (std::f32::consts::PI * after.min(1.)).sin().powi(2) - 0.15;
        let pitch = (WALK_DIP + 0.19 * run + (0.025 + 0.08 * run) * impact) * weight + low;
        // The muzzle trails the shoulders' turn a little.
        let trail = 0.014 * (stride - 1.2).cos() * weight * (1. - run);
        let pivot = shoulder(1.).midpoint(shoulder(-1.));
        let shoulder_offset = self.arms.rotation * pivot;
        self.arms.rotation *= Quat::from_rotation_y(trail) * Quat::from_rotation_x(-pitch);
        self.arms.translation += shoulder_offset - self.arms.rotation * pivot;
        // A runner's footfall drops the rifle, the arms and the shoulder
        // girdle 2.5 cm back along the rib cage within 30 ms, with the muzzle's
        // dip, hold there 30 ms and ease forward again over the next 100 ms,
        // so the elbows travel 3-5 cm fore and aft.
        let per_second = gait_rate(speed, 1.75) * pace;
        if run > 0. && per_second > 0. {
            let since = (stride - peak + 0.3).rem_euclid(std::f32::consts::PI) / per_second;
            let surge = smoothstep(since / 0.03) * (1. - smoothstep((since - 0.06) / 0.1));
            self.arms.translation += self.chest.rotation * Vec3::Z * (0.025 * run * weight * surge);
        }

        // Swivel around each shoulder-to-hand axis. Both limb lengths and
        // the grip stay fixed, even with the support hand farther forward.
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let from = shoulder(side);
            let axis = (self.hands[i] - from).normalize();
            let turn = weight * (0.11 + 0.14 * run) * swing;
            self.elbows[i] = from + Quat::from_axis_angle(axis, turn) * (self.elbows[i] - from);
        }
    }

    /// Raises the rifle to the eye `aim` of the way (0 at the ready, 1 on
    /// the sights). The hands go with it and the elbows lift, the firing
    /// elbow out to the side. A prone soldier already aims from the ground,
    /// and a reload keeps the rifle down (#717).
    fn aimed(mut self, aim: f32) -> Self {
        let aim = smoothstep(aim) * (1. - self.prone) * smoothstep((self.reload - 0.9) / 0.1);
        if aim <= 0. {
            return self;
        }
        self.raise = AIM_RAISE * aim;
        for hand in &mut self.hands {
            *hand += self.raise;
        }
        // The elbows stay down under the raised rifle: the support elbow
        // below the handguard, the firing elbow out but under the shoulder.
        for (elbow, side) in self.elbows.iter_mut().zip([-1., 1.]) {
            *elbow += vec3(0., self.raise.y, self.raise.z) * 0.3
                + vec3(side * 0.03, if side < 0. { -0.12 } else { -0.05 }, 0.) * aim;
        }
        self
    }
}

/// A clear portion of the tick, clipped by cover. Times are fractions of the
/// whole tick, including time already spent penetrating earlier surfaces.
#[derive(Clone, Copy)]
struct Stretch {
    start: Vec3,
    ray: Vec3,
    length: f32,
    energy: f32,
    at: f32,
    per_metre: f32,
}

impl Stretch {
    /// Continuous collision against a capsule with independently moving ends.
    /// At the closest point, the tangent plane separates the bullet and capsule.
    /// Neither end can cross that plane faster than the larger closing speed.
    /// Advance to that lower bound and repeat, never inflating a grazing miss
    /// into a hit by taking the union of poses over the whole tick.
    fn contact(self, from: DamageVolume, to: DamageVolume, limit: f32) -> Option<f32> {
        let da = to.a - from.a;
        let db = to.b - from.b;
        let growth = to.radius - from.radius;
        let mut d = 0.;
        for _ in 0..24 {
            let time = self.at + d * self.per_metre;
            let a = from.a + da * time;
            let ab = from.b + db * time - a;
            let p = self.start + self.ray * d - a;
            let offset = p - ab * (p.dot(ab) / ab.length_squared().max(1e-12)).clamp(0., 1.);
            let distance = offset.length();
            let gap = distance - (from.radius + growth * time);
            if gap <= 1e-5 {
                return Some(d);
            }
            let normal = offset / distance;
            let closing = (normal.dot(da).max(normal.dot(db)) + growth) * self.per_metre
                - normal.dot(self.ray);
            if closing <= 0. {
                return None;
            }
            d += gap / closing;
            if d >= limit {
                return None;
            }
        }
        None
    }
}

/// A damage capsule, defined by its two segment endpoints and radius.
/// The exact same volumes are used for bullet intersection and the debug view.
#[derive(Clone, Copy)]
pub struct DamageVolume {
    pub region: Region,
    pub right: bool,
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

#[derive(Clone, Copy)]
pub struct Body {
    root: Transform,
    pub figure: Figure,
}
/// Keep a jumper's legs facing forward in body space through midair
/// turns. Leave world velocity intact for prediction and extrapolation.
pub fn gait_velocity(speed: Vec3, yaw: f32, jumped: bool) -> Vec3 {
    if jumped {
        Quat::from_rotation_y(yaw) * Vec3::NEG_Z * speed.xz().length()
    } else {
        speed
    }
}

/// How far a body's damage volumes reach from its feet. A bullet that passes
/// further away cannot strike it.
pub const BODY_REACH: f32 = 2.;

impl Body {
    pub fn player(p: &Player) -> Self {
        Self::from_pose_limping(
            p.feet,
            p.yaw,
            p.height,
            p.lean,
            p.stride,
            gait_velocity(p.speed, p.yaw, p.jumped),
            p.reload.max(0.),
            p.ads,
            p.pitch,
            p.slot == crate::sim::WeaponSlot::Binoculars,
            p.health.limp,
            standard().gait,
        )
    }

    /// The soldier as drawn: `speed` in the world frame, `reload` the
    /// seconds left on the reload timer and `aim` how far the sights are up.
    #[allow(clippy::too_many_arguments)]
    pub fn from_pose(
        feet: Vec3,
        yaw: f32,
        height: f32,
        lean: f32,
        stride: f32,
        speed: Vec3,
        reload: f32,
        aim: f32,
        pitch: f32,
        glasses: bool,
    ) -> Self {
        Self::from_pose_limping(
            feet,
            yaw,
            height,
            lean,
            stride,
            speed,
            reload,
            aim,
            pitch,
            glasses,
            Limp::None,
            standard().gait,
        )
    }

    /// [`Self::from_pose`] walking on a wounded leg.
    #[allow(clippy::too_many_arguments)]
    pub fn from_pose_limping(
        feet: Vec3,
        yaw: f32,
        height: f32,
        lean: f32,
        stride: f32,
        speed: Vec3,
        reload: f32,
        aim: f32,
        pitch: f32,
        glasses: bool,
        limp: Limp,
        gait: Gait,
    ) -> Self {
        let yaw = Quat::from_rotation_y(yaw);
        let rig = Rig::new(height, lean, 0.).looking(pitch).limping(limp);
        // The binocular prop switches between two discrete holds. Use the
        // same threshold as Pose::of, including during local ADS transitions.
        let raised = aim >= 0.5;
        let aim = if glasses { f32::from(raised) } else { aim };
        let mut figure = Figure::with_gait(&rig, stride, yaw.inverse() * speed, reload, aim, gait);
        if glasses {
            hold_glasses(&mut figure, raised);
        }
        Self {
            root: Transform::from_translation(feet).with_rotation(yaw),
            figure,
        }
    }

    /// This soldier standing on the ground under their boots in `map`, as
    /// they are drawn (2.8): the same footing and [`Figure::stand_on`], so
    /// the legs and trunk are hit where they are seen on slopes and
    /// stairs. Four rays.
    pub fn on(mut self, map: &Range) -> Self {
        let ground = map.footing(&self.root, self.figure.soles());
        self.figure.stand_on(ground);
        self
    }

    pub fn dummy(pos: [f32; 2], health: Health) -> Self {
        Self {
            root: station(pos),
            figure: Figure::new(&Rig::dummy(health), 0., Vec3::ZERO, 0.),
        }
    }
    /// Distance along a ray to this body, for a projectile that strikes the
    /// whole soldier rather than one part.
    pub fn struck_at(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<f32> {
        self.cast(origin, dir, limit)
            .map(|(distance, _, _)| distance)
    }
    /// Whether a ray from `origin` along `dir` passes within
    /// [`BODY_REACH`] of the feet before `limit`.
    fn within_reach(&self, origin: Vec3, dir: Vec3, limit: f32) -> bool {
        let start = origin - self.root.translation;
        (start + dir * (-start.dot(dir)).clamp(0., limit)).length() <= BODY_REACH
    }
    fn cast(&self, origin: Vec3, dir: Vec3, mut limit: f32) -> Option<(f32, Region, bool)> {
        if !self.within_reach(origin, dir, limit) {
            return None;
        }
        let inv = self.root.rotation.inverse();
        let start = inv * (origin - self.root.translation);
        let ray = inv * dir;
        let mut region = None;
        self.visit_local(|volume| {
            let DamageVolume {
                region: part,
                right,
                a,
                b,
                radius,
            } = volume;
            let axis = b - a;
            let shape = Collider::capsule(radius, axis.length());
            let orientation = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
            if let Some((distance, _)) =
                shape.cast_ray(a.lerp(b, 0.5), orientation, start, ray, limit, true)
                && distance < limit
            {
                limit = distance;
                region = Some((part, right));
            }
        });
        region.map(|(part, right)| (limit, part, right))
    }

    /// Whether `point`, on this body, lies past a wall from the body's own
    /// upright axis (#642): a limb or rifle reaching through a thin wall.
    /// Such a part is not hit; the bullet carries on into the wall.
    fn through_wall(&self, map: &Range, point: Vec3) -> bool {
        let feet = self.root.translation;
        // A boot down a slope or stair is below the feet, where the axis
        // is in the ground: look from no lower than the feet.
        let origin = vec3(feet.x, point.y.max(feet.y), feet.z);
        let reach = origin.distance(point);
        reach > 1e-3
            && map
                .ray(origin, (point - origin) / reach, reach)
                .is_some_and(|hit| hit.normal.y.abs() < crate::sim::WALL_NORMAL_Y)
    }

    fn cast_moving(
        &self,
        end: &Body,
        segment: Stretch,
        mut limit: f32,
    ) -> Option<(f32, Region, bool)> {
        let relative = self.root.translation - segment.start;
        let closest = segment.ray * relative.dot(segment.ray).clamp(0., limit);
        if relative.distance(closest)
            > BODY_REACH + self.root.translation.distance(end.root.translation)
        {
            return None;
        }
        // Only assemble the paired world-space limbs for nearby targets.
        let mut ends = Vec::with_capacity(16);
        end.visit_volumes(|v| ends.push(v));
        let mut ends = ends.into_iter();
        let mut hit = None;
        self.visit_volumes(|v| {
            let other = ends.next().expect("same rig at both ends of a tick");
            if let Some(d) = segment.contact(v, other, limit)
                && d < limit
            {
                limit = d;
                hit = Some((d, v.region, v.right));
            }
        });
        hit
    }

    /// Visit each capsule in world coordinates, using the same body-relative
    /// geometry as the authoritative ray test. Shot traces (#163) measure
    /// near misses against them.
    pub fn visit_volumes(&self, mut visit: impl FnMut(DamageVolume)) {
        self.visit_local(|v| {
            visit(DamageVolume {
                a: self.root.transform_point(v.a),
                b: self.root.transform_point(v.b),
                ..v
            })
        });
    }

    fn visit_local(&self, mut visit: impl FnMut(DamageVolume)) {
        let mut test = |region, right, a, b, radius| {
            visit(DamageVolume {
                region,
                right,
                a,
                b,
                radius,
            })
        };
        let chest = |x, y, z| self.figure.chest.transform_point(vec3(x, y, z));
        // The arms as drawn: braced on the rifle and welded to the cheek.
        let carried = self.figure.carrying_rifle();
        let arm = |p| carried.arms.transform_point(p);
        let head = self.figure.head();
        test(
            Region::Head,
            false,
            head.transform_point(vec3(0., 0.60, -0.035)),
            head.transform_point(vec3(0., 0.719, -0.03)),
            0.105,
        );
        test(
            Region::Chest,
            false,
            chest(-0.066, 0.36, 0.),
            chest(0.066, 0.36, 0.),
            0.138,
        );
        let lumbar = crate::skeleton::waist(self.figure.pelvis, crate::skeleton::SPINE03)
            * self.figure.chest.rotation;
        let waist = |x| self.figure.chest.translation + lumbar * vec3(x, 0.182, 0.);
        test(Region::Abdomen, false, waist(-0.064), waist(0.064), 0.113);
        let hip_axis = self.figure.pelvis * self.figure.chest.rotation * Vec3::X;
        test(
            Region::Pelvis,
            false,
            chest(0., 0.02, 0.) - hip_axis * 0.071,
            chest(0., 0.02, 0.) + hip_axis * 0.071,
            0.105,
        );
        // Crouching compresses the sleeves and shins but bunches the
        // trousers over the knee. Keep the centre lines on the bones, with
        // small endpoint fits where the flexed cloth hangs past the joint.
        let fold = self.figure.crouch;
        let rifle = f32::from(self.figure.hold.is_none());
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let mut elbow = arm(carried.elbows[i]);
            // Crouched on the rifle, the draped left sleeve and elbow tip sit
            // 25 mm below the skeletal hinge; lower both meeting endpoints.
            if i == 0 {
                elbow -= Vec3::Y * (0.025 * fold * rifle);
            }
            // Each sleeve hangs 2 cm outside its shoulder joint, 1 cm at
            // mid-arm, closing onto the bone at the elbow.
            // Crouched on the rifle, the raised right elbow bunches its
            // sleeve out: it keeps its standing girth where the left narrows,
            // and its shoulder end sits 2 cm further out.
            let bunched = if i == 1 { 0.02 * fold * rifle } else { 0. };
            let shoulder = arm(carried.shoulders[i])
                + carried.arms.rotation * Vec3::X * ((0.02 + bunched) * side);
            let narrow = if i == 1 { 1. - rifle } else { 1. };
            test(
                Region::UpperArm,
                side > 0.,
                shoulder,
                elbow,
                0.074 - 0.010 * fold * narrow,
            );
            // Prone, the planted left forearm sleeve projects ~22 mm forward
            // near the elbow while the wrist stays aligned with the handguard.
            let forearm_start = if i == 0 {
                elbow + Vec3::NEG_Z * (0.022 * self.figure.prone * rifle)
            } else {
                elbow
            };
            test(
                Region::Forearm,
                side > 0.,
                forearm_start,
                arm(carried.hands[i]),
                0.061 - 0.007 * fold,
            );
            let (thigh, shin) = (self.figure.thighs[i], self.figure.shins[i]);
            test(
                Region::Thigh,
                side > 0.,
                thigh.at.translation,
                thigh.end(),
                0.083 + 0.010 * fold,
            );
            // Trousers are wider at the hip than at the kneecap. Nest a
            // short capsule inside the standing thigh, expanding only its
            // proximal third in prone. Keep the same pairing across ticks.
            test(
                Region::Thigh,
                side > 0.,
                thigh.at.translation,
                thigh.at.translation.lerp(thigh.end(), 0.35),
                0.083 + 0.026 * self.figure.prone,
            );
            // Crouched, the calf and trousers bunch 2.5 cm behind the shin bone: a calf
            // capsule set back along the middle of the shin takes the rear
            // the bone's capsule leaves out. Knee and ankle centres stay;
            // both capsules at every pose keep the pairing.
            let (knee, ankle) = (shin.at.translation, shin.end());
            test(Region::Shin, side > 0., knee, ankle, 0.068 - 0.009 * fold);
            let back = shin.at.rotation * Vec3::Z * (0.025 * fold);
            test(
                Region::Shin,
                side > 0.,
                knee.lerp(ankle, 0.15) + back,
                knee.lerp(ankle, 0.75) + back,
                0.068 - 0.009 * fold,
            );
            // The foot counts as the lower leg, from heel to toe, a little
            // up from the sole and short of the cap so toes dug in lying
            // down stay above the ground.
            let (ankle, boot) = (shin.end(), self.figure.boot(side));
            // The flat supporting boot in a crouch has a higher instep
            // and more toe visible. Fade the extension out as the heel
            // lifts and the leather folds over the ball.
            let flat = fold * (1. - smoothstep(self.figure.boots[i].abs() / INSTEP_FADE));
            let sole =
                |z, rise| ankle + boot * vec3(0., FOOT_RADIUS + 0.01 - ANKLE + flat * rise, z);
            test(
                Region::Shin,
                side > 0.,
                sole(HEEL_BACK - FOOT_RADIUS, 0.026),
                sole(FOOT_RADIUS + 0.018 - TOE_TIP - 0.048 * flat, -0.008),
                FOOT_RADIUS,
            );
        }
    }
}

/// A rifle bullet's speed.
#[cfg(test)]
pub const MUZZLE_SPEED: f32 = 850.;
/// Where the rifles' sights are zeroed.
#[cfg(test)]
pub const ZERO_RANGE: f32 = 100.;
const FLIGHT_RANGE: f32 = 250.;
const GRAVITY: f32 = 9.81;
/// A bullet with less of its muzzle energy than this is spent.
const SPENT: f32 = 0.03;

/// The far face of the solid a bullet entered at `h` along `ray`, within
/// `depth` of the entry: where it comes out and the face's outward normal.
/// None when no far face lies within `depth`, as inside thick cover.
pub fn far_face(map: &Range, h: &Hit, ray: Vec3, depth: f32) -> Option<(Vec3, Vec3)> {
    if depth <= 0. {
        return None;
    }
    match map.0.get(h.surface) {
        Some(s) => {
            // Look back from the deepest reachable point for the far face.
            let far = h.point + ray * depth;
            let (back, normal) =
                s.collider
                    .cast_ray(s.pose.translation, s.pose.rotation, far, -ray, depth, true)?;
            (back > 0.).then(|| (far - ray * back, normal))
        }
        // A converted map's collision mesh has no inside to look back
        // from, so look ahead from the entry for the far face (#167).
        None => map
            .collision_mesh_exit(h.point, ray, depth)
            .map(|exit| (exit, ray)),
    }
}

/// Where a bullet with `energy` leaves the solid it entered at `h`, and the
/// share of that energy it keeps. None if it stops inside. The struck
/// material's base decides how deep it can go; its finish does not.
fn pierce(map: &Range, h: &Hit, ray: Vec3, energy: f32) -> Option<(Vec3, f32)> {
    let depth = h.material.penetration() * energy;
    let (exit, _) = far_face(map, h, ray, depth)?;
    let kept = 1. - exit.distance(h.point) / depth;
    (kept * energy > SPENT).then_some((exit, kept))
}

/// The exit of a round that pierced the cover it entered at `entry` and
/// flew on along `ray`: the point and outward normal of the far face, for
/// the exit mark. Glass and spent rounds leave none.
pub fn exit_wound(map: &Range, entry: &Hit, ray: Vec3) -> Option<(Vec3, Vec3)> {
    let ray = ray.try_normalize()?;
    if map.pane_of(entry.surface).is_some() || entry.material.face() == Base::Glass {
        return None;
    }
    far_face(map, entry, ray, entry.material.penetration())
}

/// Fall below the bore line after flying `distance` metres at `speed`.
pub fn bullet_drop(distance: f32, speed: f32) -> f32 {
    let t = distance / speed;
    0.5 * GRAVITY * t * t
}

/// A bullet in flight. The shot records where it started and, once it lands,
/// what it struck.
#[derive(Clone, Copy)]
pub struct Flight {
    pub shot: Shot,
    position: Vec3,
    velocity: Vec3,
    travelled: f32,
    in_barrel: bool,
    /// Share of the muzzle energy left after the surfaces passed so far.
    energy: f32,
    /// The rifle that fired it, which scales the wound by distance.
    rifle: crate::sim::RifleVariant,
    /// A wound multiplier set by a test in place of the rifle's.
    #[cfg(test)]
    power: Option<f32>,
}
impl Flight {
    /// Scales the wound this bullet deals by the rifle's damage scale.
    #[cfg(test)]
    pub fn with_power(mut self, power: f32) -> Self {
        self.power = Some(power);
        self
    }

    /// Fires it from `rifle`: at its speed, over its sights and with its
    /// damage. Only before the flight moves.
    pub fn with_rifle(mut self, rifle: crate::sim::RifleVariant) -> Self {
        self.rifle = rifle;
        let specs = rifle.specs();
        let shot = &mut self.shot;
        let to = shot.aim - shot.eye;
        let sight = to.normalize_or_zero();
        // Raise the bore by the drop at the aim point, up to the zero range.
        let lift = Vec3::Y * bullet_drop(to.length().min(specs.zero), specs.muzzle_speed);
        let mut direction = (shot.aim + lift - shot.muzzle).normalize_or_zero();
        if direction.dot(sight) <= 0. {
            direction = sight;
        }
        shot.end = shot.muzzle + direction * FLIGHT_RANGE;
        self.velocity = direction * specs.muzzle_speed;
        self
    }

    /// The wound multiplier on a soldier's `region` at `point`.
    fn power_on(&self, region: Region, point: Vec3) -> f32 {
        let power = self.power(point);
        let reach = self.rifle.specs().lethal_head;
        if region == Region::Head && self.shot.muzzle.distance(point) <= reach {
            power.max(1.)
        } else {
            power
        }
    }

    /// The wound multiplier where the bullet strikes `point`.
    fn power(&self, point: Vec3) -> f32 {
        #[cfg(test)]
        if let Some(power) = self.power {
            return power;
        }
        self.rifle
            .specs()
            .power_at(self.shot.muzzle.distance(point))
    }

    /// Where the bullet will be after `dt`, ignoring what it strikes.
    fn next(&self, dt: f32) -> (Vec3, Vec3) {
        let velocity = self.velocity - Vec3::Y * GRAVITY * dt;
        (
            self.position + (self.velocity + velocity) * 0.5 * dt,
            velocity,
        )
    }

    /// The distance from a point to everything the next `dt` of flight can
    /// touch: the eye-to-muzzle check on the first tick, then the straight
    /// path the bullet travels. Measured before the flight moves.
    pub fn clearance(&self, dt: f32) -> impl Fn(Vec3) -> f32 + use<> {
        let (start, end) = (self.position, self.next(dt).0);
        let barrel = self.in_barrel.then_some((self.shot.eye, self.shot.muzzle));
        move |point| {
            let gap = segment_distance(point, start, end);
            barrel.map_or(gap, |(eye, muzzle)| {
                gap.min(segment_distance(point, eye, muzzle))
            })
        }
    }
}

fn segment_distance(point: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = (point - a).dot(ab) / ab.length_squared().max(f32::EPSILON);
    point.distance(a + ab * t.clamp(0., 1.))
}

/// Fires `shot` from the muzzle. `bodies` are the live players the sights can see.
pub fn launch(map: &Range, mut shot: Shot, bodies: impl Iterator<Item = Body>) -> Flight {
    // Converge the bore on the nearest visible body, not the scenery behind it.
    let sight = (shot.aim - shot.eye).normalize_or_zero();
    let mut range = shot.aim.distance(shot.eye);
    let stations = map.2.iter().zip(&map.5.stations).filter(|(h, _)| h.hp > 0);
    let stations = stations.map(|(h, &pos)| Body::dummy(pos, *h));
    for body in bodies.chain(stations) {
        // Only a body the sight line reaches is stood on the ground.
        let body = if body.within_reach(shot.eye, sight, range) {
            body.on(map)
        } else {
            body
        };
        if let Some((distance, _, _)) = body.cast(shot.eye, sight, range) {
            range = distance;
        }
    }
    shot.aim = shot.eye + sight * range;
    shot.hit = None;
    Flight {
        shot,
        position: shot.muzzle,
        velocity: Vec3::ZERO,
        travelled: 0.,
        in_barrel: true,
        energy: 1.,
        rifle: default(),
        #[cfg(test)]
        power: None,
    }
    .with_rifle(default())
}

/// Advances a bullet by `dt`. The first call also checks the barrel, from the
/// eye to the muzzle. Returns the victim, if any, once the bullet lands. The
/// bullet passes through surfaces it can pierce, losing energy and damage.
/// Only one body can take damage.
pub fn fly<'a>(
    map: &'a mut Range,
    flight: &mut Flight,
    players: impl Iterator<Item = (u64, Body, &'a mut Health)>,
    dt: f32,
) -> Option<Option<u64>> {
    fly_moving(map, flight, players.map(|(id, b, h)| (id, b, None, h)), dt)
}

/// Server flight with an optional end-of-tick body for each target.
pub fn fly_moving<'a>(
    map: &'a mut Range,
    flight: &mut Flight,
    players: impl Iterator<Item = (u64, Body, Option<Body>, &'a mut Health)>,
    dt: f32,
) -> Option<Option<u64>> {
    let path = trace(map, flight, dt);
    let ground = &*map;
    let mut players: Vec<_> = players
        .filter(|(_, _, _, h)| h.hp > 0)
        .map(|(id, body, end, h)| (id, body.on(ground), end.map(|e| e.on(ground)), h))
        .collect();
    // Stations are copied out so the map stays free for the wall test;
    // the struck one's health is borrowed once the victim is known.
    let stations: Vec<_> = map
        .2
        .iter()
        .zip(&map.5.stations)
        .enumerate()
        .filter(|(_, (h, _))| h.hp > 0)
        .map(|(j, (h, &pos))| (j, Body::dummy(pos, *h)))
        .collect();
    let bodies: Vec<(&Body, Option<&Body>)> = players
        .iter()
        .map(|(_, b, end, _)| (b, end.as_ref()))
        .chain(stations.iter().map(|(_, b)| (b, None)))
        .collect();
    let mut nearest = None;
    let mut reached = path.stretches.len();
    for (k, &segment) in path.stretches.iter().enumerate() {
        let mut best = segment.length;
        for (i, &(body, end)) in bodies.iter().enumerate() {
            let contact = match end {
                Some(to) if segment.per_metre > 0. => body.cast_moving(to, segment, best),
                _ => body.cast(segment.start, segment.ray, best),
            };
            if let Some((d, region, right)) = contact
                && !body.through_wall(map, segment.start + segment.ray * d)
            {
                best = d;
                nearest = Some((
                    i,
                    region,
                    right,
                    segment.start + segment.ray * d,
                    segment.energy,
                ));
            }
        }
        if nearest.is_some() {
            reached = k;
            break;
        }
    }
    drop(bodies);
    let victim = nearest.map(|(i, region, right, point, energy)| {
        let (id, health) = match players.get_mut(i) {
            Some((id, _, _, health)) => (Some(*id), &mut **health),
            None => (None, &mut map.2[stations[i - players.len()].0]),
        };
        let previous = health.hp;
        health.wound_with(region, right, energy * flight.power_on(region, point));
        flight.shot.hit = None;
        flight.shot.end = point;
        flight.shot.strike = Some(Strike {
            region,
            damage: previous - health.hp,
            remaining: health.hp,
            count: health.hits,
        });
        id
    });
    // The panes the bullet reached before any body crack or break (#366).
    // A pane ends the stretch before it, so a body met on that stretch
    // stood in front of the glass.
    for &(pane, before, ray) in &path.panes {
        if before <= reached {
            map.strike_pane(pane, ray);
        }
    }
    // Spinners it met before any body turn (#851).
    for &(spinner, before, point, ray, energy) in &path.spins {
        if before <= reached {
            map.strike_spinner(spinner, point, ray, energy * flight.power(point));
        }
    }
    if victim.is_some() {
        return victim;
    }
    path.finish(flight).then_some(None)
}

/// One tick of a bullet's path through the map alone, before any body.
struct Path {
    /// Clear stretches: start, direction, length and the energy along each.
    stretches: Vec<Stretch>,
    /// The surface that stops the bullet this tick.
    stop: Option<Hit>,
    /// Glass panes the bullet passes this tick (#366): the pane, the number
    /// of clear stretches before it, and the bullet's direction.
    panes: Vec<(usize, usize, Vec3)>,
    /// Spinners the bullet meets this tick (#851): the spinner, the number
    /// of clear stretches before it, where it met it, the bullet's direction
    /// and its energy there.
    spins: Vec<(usize, usize, Vec3, Vec3, f32)>,
    end: Vec3,
    travelled: f32,
    velocity: Vec3,
}

impl Path {
    /// Moves the flight to the end of this tick. True once it has landed.
    fn finish(self, flight: &mut Flight) -> bool {
        if let Some(h) = self.stop {
            flight.shot.hit = Some(h);
            flight.shot.end = h.point;
            return true;
        }
        flight.travelled += self.travelled;
        flight.position = self.end;
        flight.velocity = self.velocity;
        if flight.travelled >= FLIGHT_RANGE {
            flight.shot.end = self.end;
            return true;
        }
        false
    }
}

/// Traces a bullet's next `dt` through the map, piercing what it can.
fn trace(map: &Range, flight: &mut Flight, dt: f32) -> Path {
    let barrel = std::mem::take(&mut flight.in_barrel).then(|| {
        let (eye, muzzle) = (flight.shot.eye, flight.shot.muzzle);
        // Reach just past the muzzle so a blocked barrel finds its obstruction.
        let ray = (muzzle - eye).normalize_or_zero();
        (eye, ray, eye.distance(muzzle) + 0.01, false)
    });
    let (next, velocity) = flight.next(dt);
    let step = next - flight.position;
    let flight_path = (
        flight.position,
        step.normalize_or_zero(),
        step.length(),
        true,
    );
    // Clear stretches of the path with the energy along each. The first
    // surface the bullet cannot pass through ends it.
    let mut stretches = vec![];
    let mut panes = vec![];
    let mut spins = vec![];
    let mut stop = None;
    let mut end = next;
    let mut travelled = 0.;
    let mut slow = 1.;
    let mut at = 0.;
    'path: for (mut start, ray, mut length, can_pierce) in barrel.into_iter().chain([flight_path]) {
        while length > 0.0001 {
            // The eye-to-muzzle obstruction test is instantaneous.
            let per_metre = if can_pierce { (1. - at) / length } else { 0. };
            let segment = Stretch {
                start,
                ray,
                length,
                energy: flight.energy,
                at,
                per_metre,
            };
            let Some(h) = map.ray(start, ray, length) else {
                stretches.push(segment);
                travelled += length;
                break;
            };
            let reach = start.distance(h.point);
            stretches.push(Stretch {
                length: reach,
                ..segment
            });
            travelled += reach;
            if can_pierce && let Some(spinner) = map.spinner_of(h.surface) {
                spins.push((spinner, stretches.len(), h.point, ray, flight.energy));
            }
            // Glass lets every round through for a fixed share of its
            // energy (#366).
            let pane = can_pierce.then(|| map.pane_of(h.surface)).flatten();
            let pierced = match pane {
                Some(i) => {
                    panes.push((i, stretches.len(), ray));
                    let s = &map.0[h.surface];
                    let thick = s.size.min_element() * 4. + 0.01;
                    let far = h.point + ray * thick;
                    s.collider
                        .cast_ray(s.pose.translation, s.pose.rotation, far, -ray, thick, true)
                        .map(|(back, _)| (far - ray * back, map.panes()[i].retention))
                }
                None => can_pierce
                    .then(|| pierce(map, &h, ray, flight.energy))
                    .flatten(),
            };
            let Some((exit, kept)) = pierced else {
                stop = Some(h);
                break 'path;
            };
            flight.shot.entry.get_or_insert(h);
            flight.energy *= kept;
            slow *= kept.sqrt();
            // The rest of this tick's travel slows with the bullet.
            at += start.distance(exit) * per_metre;
            length = (length - start.distance(exit)) * kept.sqrt();
            travelled += exit.distance(h.point);
            start = exit + ray * 0.001;
            end = start + ray * length;
        }
    }
    Path {
        stretches,
        panes,
        spins,
        stop,
        end,
        travelled,
        velocity: velocity * slow,
    }
}

/// How close to a bullet's path a soldier or live dummy must stand before
/// a local impact prediction gives way to the server (#207). It covers a
/// body's reach and the ground a runner covers during the flight.
pub const INTERCEPT_MARGIN: f32 = 2.5;

/// Where a shot lands when only the map stands in its way, and its flight
/// time in `dt` ticks (#207). The same ballistics as [`fly`]. None when a
/// body could intercept it: a soldier at `occupants` or a live dummy within
/// [`INTERCEPT_MARGIN`] of the path, or the moving plate.
pub fn predict_static(map: &Range, shot: Shot, occupants: &[Vec3], dt: f32) -> Option<(Shot, f32)> {
    let stations = map
        .2
        .iter()
        .zip(&map.5.stations)
        .filter(|(h, _)| h.hp > 0)
        .map(|(_, &pos)| station(pos).translation);
    let centres: Vec<Vec3> = occupants
        .iter()
        .copied()
        .chain(stations)
        .map(|feet| feet + Vec3::Y * 0.9)
        .collect();
    let mut flight = launch(map, shot, std::iter::empty());
    let mut time = 0.;
    loop {
        time += dt;
        let path = trace(map, &mut flight, dt);
        let near = |&Stretch {
                        start, ray, length, ..
                    }: &Stretch| {
            centres.iter().any(|&c| {
                let along = (c - start).dot(ray).clamp(0., length);
                c.distance(start + ray * along) < INTERCEPT_MARGIN
            })
        };
        // A spinner the shot meets may turn under it.
        if path.stretches.iter().any(near)
            || path.stop.is_some_and(|h| h.name == "moving plate")
            || !path.spins.is_empty()
        {
            return None;
        }
        if path.finish(&mut flight) {
            return Some((flight.shot, time));
        }
    }
}

/// Flies a shot to its end through a world that holds still.
#[cfg(any(test, feature = "test-support"))]
pub fn resolve<'a>(
    map: &'a mut Range,
    shot: &mut Shot,
    players: impl Iterator<Item = (u64, Body, &'a mut Health)>,
) -> Option<u64> {
    let mut players: Vec<_> = players.collect();
    let live = players
        .iter()
        .filter(|(_, _, h)| h.hp > 0)
        .map(|(_, b, _)| *b);
    let mut flight = launch(map, *shot, live.collect::<Vec<_>>().into_iter());
    loop {
        let targets = players.iter_mut().map(|(id, b, h)| (*id, *b, &mut **h));
        // One 64 Hz simulation tick per step, as in live play.
        if let Some(victim) = fly(map, &mut flight, targets, 1. / 64.) {
            *shot = flight.shot;
            return victim;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prone_eye_clears_the_aperture_over_a_low_belt_and_one_drawn_up_knee() {
        use crate::skeleton::{SPINE03, solve};
        let f = Figure::new(&Rig::new(0.68, 0., 0.), 0., Vec3::ZERO, 0.);
        let eye = f.head().transform_point(vec3(0.032, 0.65, -0.125));
        let aperture = f
            .arms
            .transform_point(RIFLE + f.raise + vec3(0., 0.01, -0.274));
        let gap = eye - aperture;
        // The cheek rests on the stock comb, so the eye sits 7-10 cm
        // behind the rear aperture, not over the receiver.
        assert!(
            gap.x.abs() < 0.01 && gap.y.abs() < 0.015 && (0.07..0.10).contains(&gap.z),
            "{gap}"
        );
        // The neck extends only so far, and the eyes turn up in the head the
        // rest of the way to the sights: 20 deg at most, inside the 25 deg
        // people look up without lifting the head.
        let nose = (f.head().rotation * Vec3::NEG_Z).y;
        assert!((-0.34..0.13).contains(&nose), "{nose}");
        assert!(f.chest.transform_point(Vec3::Y * 0.36).y > 0.30);
        assert!(solve(&f.drivers())[SPINE03].translation.y < 0.20);
        let [left, right] = f.thighs;
        let roll = (right.at.translation - left.at.translation)
            .normalize()
            .y
            .asin();
        // The pelvis rolls 16 deg onto the left hip and yaws 8 deg toward the
        // drawn-up right knee, so that hip turns out 39 deg, not 66: inside
        // the 40-60 deg people reach.
        assert!((0.25..0.31).contains(&roll), "{roll}");
        let yaw = -(right.at.translation - left.at.translation)
            .normalize()
            .z
            .asin();
        assert!((0.11..0.17).contains(&yaw), "pelvis yaw {yaw}");
        let right_dir = right.end() - right.at.translation;
        let abduction = right_dir.x.atan2(right_dir.z).to_degrees();
        assert!(
            (46.0..55.0).contains(&abduction),
            "right hip abduction {abduction} deg"
        );
        assert!(left.end().z - right.end().z > 0.15 && left.end().x.abs() < 0.15);
        assert!(gap.z > 0.04, "cheek weld eye clearance behind sight: {gap}");
        for limb in f.thighs.into_iter().chain(f.shins) {
            assert!((limb.length - 0.4).abs() < 0.008, "{}", limb.length);
        }
    }

    #[test]
    fn crouched_elbow_prone_forearm_and_crouched_boot_volumes_fit_their_sleeves_and_toe() {
        let crouch = Body::from_pose(Vec3::ZERO, 0., 1.25, 0., 0., Vec3::ZERO, 0., 0., 0., false);
        let drawn = crouch.figure.carrying_rifle();
        let bone_elbow = drawn.arms.transform_point(drawn.elbows[0]);
        let bone_hand = drawn.arms.transform_point(drawn.hands[0]);
        let mut upper = None;
        let mut fore = None;
        let mut boot = None;
        crouch.visit_volumes(|v| match (v.region, v.right) {
            (Region::UpperArm, false) => upper = Some(v),
            (Region::Forearm, false) => fore = Some(v),
            (Region::Shin, false) if (v.radius - FOOT_RADIUS).abs() < 1e-5 => boot = Some(v),
            _ => {}
        });
        let (upper, fore, boot) = (upper.unwrap(), fore.unwrap(), boot.unwrap());
        // Upper-arm and forearm share the 25 mm lowered crouched left elbow
        // junction, with radii and wrist endpoint unchanged.
        assert!(upper.b.distance(fore.a) < 1e-5, "{} vs {}", upper.b, fore.a);
        assert!(
            ((bone_elbow.y - upper.b.y) - 0.025).abs() < 1e-4,
            "crouched left elbow drop {}",
            bone_elbow.y - upper.b.y
        );
        assert!(fore.b.distance(bone_hand) < 1e-5);
        assert!((upper.radius - 0.064).abs() < 1e-5 && (fore.radius - 0.054).abs() < 1e-5);
        // Crouched left forward boot reaches the toe cap and pitches along the instep.
        let ankle = crouch.figure.shins[0].end();
        let toe_forward = -(crouch.figure.boot(-1.).inverse() * (boot.b - ankle)).z;
        assert!(toe_forward > 0.188, "crouched boot toe reach {toe_forward}");
        let instep_pitch = (boot.a.y - boot.b.y)
            .atan2((boot.a.z - boot.b.z).abs())
            .to_degrees();
        assert!(
            (6.0..12.0).contains(&instep_pitch),
            "crouched boot instep pitch {instep_pitch} deg"
        );

        // Prone left support forearm shifts 22 mm forward at the elbow end
        // while keeping the wrist aligned with the handguard.
        let prone = Body::from_pose(Vec3::ZERO, 0., 0.68, 0., 0., Vec3::ZERO, 0., 0., 0., false);
        let lying = prone.figure.carrying_rifle();
        let prone_elbow = lying.arms.transform_point(lying.elbows[0]);
        let prone_hand = lying.arms.transform_point(lying.hands[0]);
        let mut prone_fore = None;
        prone.visit_volumes(|v| {
            if v.region == Region::Forearm && !v.right {
                prone_fore = Some(v);
            }
        });
        let prone_fore = prone_fore.unwrap();
        assert!(
            ((prone_elbow.z - prone_fore.a.z) - 0.022).abs() < 1e-4,
            "prone left forearm forward shift {}",
            prone_elbow.z - prone_fore.a.z
        );
        assert!(prone_fore.b.distance(prone_hand) < 1e-5);
    }

    #[test]
    fn damage_capsules_follow_the_belt_lumbar_spine_and_reaching_shoulders() {
        use crate::skeleton::{
            LOWERARM01_L, LOWERARM01_R, ROOT, SPINE03, UPPERARM01_L, UPPERARM01_R, solve,
        };
        for (height, pace, aim, glasses) in [
            (0.68, 0., 1., false),
            (1.25, 0., 0., true),
            (1.75, 1.4, 0., false),
            (1.75, 3.5, 0., false),
            (1.75, 0., 1., true),
        ] {
            for frame in 0..12 {
                let stride = frame as f32 * std::f32::consts::TAU / 12.;
                let body = Body::from_pose(
                    Vec3::ZERO,
                    0.,
                    height,
                    0.,
                    stride,
                    Vec3::NEG_Z * pace,
                    0.,
                    aim,
                    0.,
                    glasses,
                );
                let d = body.figure.carrying_rifle().drivers();
                let bones = solve(&d);
                let mut checked = 0;
                body.visit_volumes(|v| {
                    let i = usize::from(v.right);
                    let axis = (v.b - v.a).normalize();
                    match v.region {
                        Region::Abdomen => {
                            let lumbar = bones[SPINE03].rotation;
                            assert!(axis.distance(lumbar * Vec3::X) < 0.001);
                            let centre = d.chest.translation + lumbar * Vec3::Y * 0.182;
                            assert!(v.a.midpoint(v.b).distance(centre) < 0.001);
                        }
                        Region::Pelvis => {
                            assert!(axis.distance(bones[ROOT].rotation * Vec3::X) < 0.001)
                        }
                        Region::UpperArm => {
                            let shoulder = bones[[UPPERARM01_L, UPPERARM01_R][i]].translation;
                            let elbow = bones[[LOWERARM01_L, LOWERARM01_R][i]].translation;
                            // Each sleeve's capsule starts 2 cm outside its
                            // shoulder, away from the other one.
                            let out = 0.02;
                            let across = (bones[UPPERARM01_L].translation
                                - bones[UPPERARM01_R].translation)
                                .normalize()
                                * if i == 0 { 1. } else { -1. };
                            assert!(
                                (v.a.distance(shoulder) - out).abs() < 0.001
                                    && (v.a - shoulder).dot(across) >= 0.9 * out
                                    && v.b.distance(elbow) < 0.001,
                                "{height} {pace} {frame} {i}"
                            );
                        }
                        _ => return,
                    }
                    checked += 1;
                });
                assert_eq!(checked, 4);
            }
        }
    }

    #[test]
    fn rounds_graze_the_full_prone_hip_and_folded_knee_but_miss_beyond_the_cloth() {
        for (height, along, inside, outside) in [(0.68, 0.22, 0.105, 0.115), (1.25, 1., 0.09, 0.1)]
        {
            let b = Body::from_pose(
                Vec3::ZERO,
                0.,
                height,
                0.,
                0.,
                Vec3::ZERO,
                0.,
                0.,
                0.,
                false,
            );
            let leg = b.figure.thighs[0];
            let axis = (leg.end() - leg.at.translation).normalize();
            let outer = Vec3::NEG_X.reject_from_normalized(axis).normalize();
            let ray = axis.cross(outer);
            let point = leg.at.translation.lerp(leg.end(), along);
            let hit = |r| {
                b.cast(point + outer * r - ray * 0.15, ray, 0.30)
                    .map(|(_, region, right)| (region, right))
            };
            assert_eq!(hit(inside), Some((Region::Thigh, false)), "{height}");
            assert_eq!(hit(outside), None, "{height}");
        }
    }

    #[test]
    fn a_clavicle_rises_with_its_upper_arm_like_the_captured_ones() {
        use crate::skeleton::{CLAVICLE_L, CLAVICLE_R, solve};
        // Rocketbox's clavicles turn up 0.16-0.26 deg for each degree the
        // upper arm rises, about 6-8 deg for a rifle hold.
        // Each arm's elevation from hanging and its clavicle's from level,
        // sternum to shoulder joint, both in the chest frame.
        let angles = |f: &Figure| -> [(f32, f32); 2] {
            let d = f.drivers();
            let bones = solve(&d);
            let back = d.chest.rotation.inverse();
            [CLAVICLE_L, CLAVICLE_R].map(|c| {
                let i = usize::from(c == CLAVICLE_R);
                let reach = back * (d.shoulders[i] - bones[c].translation);
                let arm = (back * (d.elbows[i] - d.shoulders[i])).normalize();
                (
                    arm.dot(Vec3::NEG_Y).acos().to_degrees(),
                    (reach.y / reach.length()).asin().to_degrees(),
                )
            })
        };
        let rest = angles(&Figure::with_aim(
            &Rig::new(1.75, 0., 0.),
            0.,
            Vec3::ZERO,
            0.,
            0.,
        ));
        let pose = |height: f32, look: f32, aim: f32| {
            angles(&Figure::with_aim(
                &Rig::new(height, 0., 0.).looking(look),
                0.,
                Vec3::ZERO,
                0.,
                aim,
            ))
        };
        let mut samples = vec![rest];
        for look in [-0.6, -0.3, 0., 0.3, 0.6] {
            samples.push(pose(1.75, look, 1.));
            samples.push(pose(1.25, look, 1.));
        }
        for side in [0, 1] {
            let n = samples.len() as f32;
            let (mx, my) = samples
                .iter()
                .fold((0., 0.), |(x, y), s| (x + s[side].0 / n, y + s[side].1 / n));
            let (sxy, sxx) = samples.iter().fold((0., 0.), |(a, b), s| {
                let (dx, dy) = (s[side].0 - mx, s[side].1 - my);
                (a + dx * dy, b + dx * dx)
            });
            let slope = sxy / sxx;
            assert!(
                (0.16..0.26).contains(&slope),
                "side {side}: {slope} deg/deg"
            );
        }
        // The firing clavicle with the sights up sits 6-8 deg above the
        // rest skin's (sternum to shoulder 13.5 deg below level), whose
        // upper arm hangs at the A pose.
        let sighted = pose(1.75, 0., 1.)[1];
        let rest_clavicle = -13.5;
        assert!(
            (6.0..8.0).contains(&(sighted.1 - rest_clavicle)),
            "{sighted:?}"
        );
        // Inside a human clavicle's range: at most 25 deg of shrug and 15
        // deg of slump from the rest skin.
        for s in &samples {
            for (_, clavicle) in s {
                assert!(
                    (rest_clavicle - 15.0..rest_clavicle + 25.0).contains(clavicle),
                    "{s:?}"
                );
            }
        }
    }

    #[test]
    fn shoulder_blades_follow_the_guard_and_alternate_beneath_the_pack() {
        let rig = Rig::new(1.75, 0., 0.);
        let pose = |phase, pace, aim| Figure::with_aim(&rig, phase, Vec3::NEG_Z * pace, 0., aim);
        let reach = pose(0., 0., 0.).shoulders[0].z - pose(0., 0., 1.).shoulders[0].z;
        assert!((0.03..0.04).contains(&reach));
        for i in [0, 1] {
            let travel = pose(0.5, 1.4, 0.).shoulders[i].z
                - pose(0.5 + std::f32::consts::PI, 1.4, 0.).shoulders[i].z;
            assert!((0.035..0.05).contains(&(travel * [-1., 1.][i])));
        }
    }

    #[test]
    fn the_walking_rifle_settles_after_the_hips_cross_the_planted_foot() {
        for pace in [1.1, 1.4, 1.6] {
            let speed = Vec3::NEG_Z * pace;
            let rate = gait_rate(speed, 1.75) * pace;
            let muzzle = |ms: i32| {
                let f = Figure::new(&Rig::new(1.75, 0., 0.), rate * ms as f32 * 0.001, speed, 0.);
                (f.arms.rotation * Vec3::NEG_Z).y
            };
            let bottom = (0..=160)
                .step_by(5)
                .min_by(|&a, &b| muzzle(a).total_cmp(&muzzle(b)))
                .unwrap();
            assert!((70..=90).contains(&bottom), "{pace} m/s, {bottom} ms");
        }
    }

    #[test]
    fn walking_ankle_recovers_gradually_after_push_off() {
        use std::f32::consts::{PI, TAU};
        let speed = Vec3::NEG_Z * 1.4;
        let (_, cycle, duty) = stance(speed);
        let step = |s: f32| {
            walking_step(
                PI * (1. + duty) + TAU * (1. - duty) * s,
                1.,
                speed,
                0.,
                0.,
                0.,
            )
        };
        let interval = (2. / 30.) * 1.4 / (cycle * (1. - duty));
        for i in 0..50 {
            let s = i as f32 * 0.01;
            let drop = step(s).1 - step(s + interval).1;
            assert!(
                drop.to_degrees() < 25.,
                "ankle snaps {} degrees at {s}",
                drop.to_degrees()
            );
        }
        let (at, pitch) = step(0.42);
        let toe = at.y + ANKLE * (1. - pitch.cos()) - 0.237 * pitch.sin();
        assert!((0.03..0.06).contains(&toe), "toe clearance {toe}");
    }

    #[test]
    fn heel_and_toe_clearances_through_crouch_walk_and_run() {
        use std::f32::consts::{PI, TAU};
        let crouch = Figure::new(&Rig::new(1.25, 0., 0.), 0., Vec3::ZERO, 0.);
        let heel = crouch.shins[1].end() + crouch.boot(1.) * vec3(0., -ANKLE, HEEL);
        assert!((0.20..0.23).contains(&heel.y), "{heel}");
        let walk = Vec3::NEG_Z * 1.4;
        let duty = stance(walk).2;
        let passing = PI * (1. + duty) + TAU * (1. - duty) * 0.42;
        let (step, pitch) = walking_step(passing, 1., walk, 0., 0., 0.);
        let toe = step.y + ANKLE - ANKLE * pitch.cos() - TOE_TIP * pitch.sin();
        assert!(pitch < 0.28 && toe > 0.035, "toe {toe} pitch {pitch}");
        let run = Vec3::NEG_Z * 3.5;
        let pose = |phase| Figure::new(&Rig::new(1.75, 0., 0.), phase, run, 0.);
        let contact = pose(-PI * stance(run).2);
        let loaded = pose(0.);
        let ahead = contact.thighs[0].at.translation.z - contact.shins[0].end().z;
        let sink = contact.chest.translation.y - loaded.chest.translation.y;
        assert!(ahead < 0.16 && sink > 0.03, "reach {ahead} sink {sink}");
    }

    #[test]
    fn a_touchdown_locks_heading_even_on_a_long_last_frame() {
        let mut feet = Footing::default();
        feet.follow(0., 0., 0.);
        feet.follow(0.9, 0., 0.);
        let (turn, _) = feet.follow(0.9, 0., 0.94 * standard().turn.step_s);
        let (later, _) = feet.follow(1., 0., 0.14 * standard().turn.step_s);
        assert!(
            turn[0].abs() < 0.001 && (later[0] + 0.1).abs() < 0.001,
            "{turn:?} {later:?}"
        );
    }

    #[test]
    fn a_pivot_lifts_outside_the_planted_calf_with_low_heel_lift() {
        let rest = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        for side in [-1., 1.] {
            let i = usize::from(side > 0.);
            let mut step = rest;
            let mut lift = [0.; 2];
            lift[i] = standard().turn.lift_m;
            step.plant([0.; 2], lift, -side);
            // The hips move 5.5 cm over the planted boot (Rocketbox: 2-7 cm).
            let over = (rest.chest.translation.x - step.chest.translation.x) * side;
            assert!((0.045..0.065).contains(&over), "{over}");
            let wide = (step.shins[i].end().x - rest.shins[i].end().x) * side;
            assert!((0.04..0.075).contains(&wide), "{wide}");
            // 6-8 deg heel lift during mid-swing (matches Rocketbox 7.3-8.2 deg).
            let pitch = -(step.boot(side) * Vec3::NEG_Z).y.asin().to_degrees();
            assert!((6.0..9.0).contains(&pitch), "heel lift {pitch} deg");
            assert!(step.shins[1 - i].end().distance(rest.shins[1 - i].end()) < 1e-4);
        }
    }

    #[test]
    fn a_turn_in_place_matches_rocketbox_cadence_lift_clearance_and_early_yaw() {
        let rest = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        for direction in [-1., 1.] {
            let mut feet = Footing::default();
            let mut peak_lift = 0_f32;
            let mut min_knee_sep = f32::MAX;
            let mut min_boot_sep = f32::MAX;
            let mut steps = 0;
            let mut was_up = [false; 2];
            // Turn 90 degrees over 1.3 s (~70 deg/s), then hold to let the
            // closing foot finish its step.
            for frame in 0..75 {
                let t = frame as f32 / 30.;
                let yaw = direction * (70f32.to_radians() * t).min(std::f32::consts::FRAC_PI_2);
                let (turn, lift) = feet.follow(yaw, 0., 1. / 30.);
                let mut pose = rest;
                pose.plant(turn, lift, feet.load());
                let knee_sep = pose.shins[0]
                    .at
                    .translation
                    .xz()
                    .distance(pose.shins[1].at.translation.xz());
                let boot_sep = pose.shins[0].end().xz().distance(pose.shins[1].end().xz());
                min_knee_sep = min_knee_sep.min(knee_sep);
                min_boot_sep = min_boot_sep.min(boot_sep);
                for i in 0..2 {
                    peak_lift = peak_lift.max(lift[i]);
                    let up = lift[i] > 1e-4;
                    if up && !was_up[i] {
                        steps += 1;
                    }
                    was_up[i] = up;
                }
            }
            // Rocketbox turn_left_90 / turn_right_90: 2 steps for 90 deg,
            // 3.2-3.8 cm peak ankle lift, >= 19 cm knee separation.
            assert_eq!(steps, 2, "direction {direction}: {steps} steps for 90 deg");
            assert!((0.030..0.040).contains(&peak_lift), "peak lift {peak_lift}");
            assert!(
                min_knee_sep > 0.175 && min_boot_sep > 0.155,
                "direction {direction}: min knee {min_knee_sep}, boot {min_boot_sep}"
            );
            // Yaw completes before full sole contact (no late ground swivel).
            let mut single = Footing::default();
            single.follow(0., 0., 0.);
            single.follow(0.6, 0., 0.);
            let (at_80, lift_80) = single.follow(0.6, 0., 0.80 * standard().turn.step_s);
            let (at_95, _) = single.follow(0.6, 0., 0.15 * standard().turn.step_s);
            assert!(
                lift_80[0] > 0.015 && (at_95[0] - at_80[0]).abs().to_degrees() < 2.5,
                "late yaw while settling: at_80={at_80:?}, at_95={at_95:?}, lift={lift_80:?}"
            );
        }
    }

    /// Turns a standing soldier the way a reference clip turns its chest, as
    /// the client does, and returns per frame the head's lead over the
    /// pelvis, the pelvis's yaw, each foot's heading and lift and the hips'
    /// shift, all in the clip's frame (degrees and metres).
    #[allow(clippy::type_complexity)]
    fn turn_like(clip: &crate::reference::Clip) -> Vec<(f32, f32, [f32; 2], [f32; 2], Vec3)> {
        let rest = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        let mut feet = Footing::default();
        let dt = 1. / clip.curve_fps;
        let (mut last, mut spin) = (0., 0f32);
        (0..((clip.duration_s + 0.5) / dt) as usize)
            .map(|frame| {
                let yaw = clip
                    .sample("chest_yaw_deg", frame as f32 * dt)
                    .unwrap()
                    .to_radians();
                // The client's smoothed turn rate.
                let rate = (yaw - last) / dt;
                let response = if rate.abs() > spin.abs() { 26. } else { 14. };
                spin = spin.lerp(rate, 1. - (-dt * response).exp());
                last = yaw;
                let (turn, lift) = feet.follow(yaw, 0., dt);
                let mut pose = rest;
                pose.plant(turn, lift, feet.load());
                pose.lead_held(spin, 0.);
                let across = pose.pelvis * Vec3::X;
                let pelvis = yaw - across.z.atan2(across.x);
                (
                    (yaw + pose.glance - pelvis).to_degrees(),
                    pelvis.to_degrees(),
                    turn.map(|t| (yaw + t).to_degrees()),
                    lift,
                    pose.chest.translation - rest.chest.translation,
                )
            })
            .collect()
    }

    #[test]
    fn a_turn_in_place_pins_the_support_sole_and_swaps_feet_as_the_first_lands() {
        let reference = crate::reference::Reference::load().unwrap();
        for (name, first) in [("m_turn_left_90", 0), ("m_turn_right_90", 1)] {
            let clip = reference.clip(name).unwrap();
            let dt = 1. / clip.curve_fps;
            let rest = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
            let mut feet = Footing::default();
            let (mut pinned, mut unloads, mut landed, mut second) = (None, None, None, None);
            let mut was = [0f32; 2];
            for frame in 0..(1.8 / dt) as usize {
                let t = frame as f32 * dt;
                let yaw = clip.sample("chest_yaw_deg", t).unwrap().to_radians();
                let (turn, lift) = feet.follow(yaw, 0., dt);
                let mut pose = rest;
                // Resting on one boot at ease, as a squad stands.
                let load = (feet.load() + Figure::rest_load(0.618, 1.)).clamp(-1., 1.);
                pose.plant(turn, lift, load);
                let side = [-1., 1.][1 - first];
                let heel = Quat::from_rotation_y(yaw)
                    * (pose.shins[1 - first].end() + pose.boot(side) * vec3(0., -0.06, 0.06));
                if feet.load().abs() > 1e-3 {
                    unloads.get_or_insert(t);
                }
                if was[first] > 0. && lift[first] == 0. {
                    landed.get_or_insert(t);
                }
                if was[1 - first] == 0. && lift[1 - first] > 0. {
                    second.get_or_insert(t);
                }
                was = lift;
                // The support sole stays on its spot until the first boot
                // is down.
                if landed.is_none() {
                    let at = *pinned.get_or_insert(heel);
                    assert!(heel.distance(at) < 0.002, "{name} {t} s: the heel slides");
                }
            }
            let (unloads, landed, second) = (unloads.unwrap(), landed.unwrap(), second.unwrap());
            // Ours unloads within 0.1 s of Rocketbox's first lift; the other
            // boot lifts as the first lands.
            let lifts = clip.steps[0].start_s;
            assert!(
                (lifts - 0.1..lifts + 0.1).contains(&unloads),
                "{name}: unloads at {unloads} s"
            );
            assert!(
                (second - landed).abs() <= dt + 1e-4,
                "{name}: lands {landed} s, next lifts {second} s"
            );
        }
    }

    #[test]
    fn a_turn_in_place_follows_rocketbox_steps_lift_pelvis_and_head_lead() {
        let reference = crate::reference::Reference::load().unwrap();
        let near = |ours: f32, theirs: f32| (ours - theirs).abs() <= 0.2 * theirs.abs();
        let mut shifts = Vec::new();
        for name in [
            "m_turn_left_60",
            "m_turn_right_60",
            "m_turn_left_90",
            "m_turn_right_90",
        ] {
            let clip = reference.clip(name).unwrap();
            let frames = turn_like(clip);
            // Each foot steps once, the inside foot first, and lands on the
            // heading the chest ends on.
            let mut onsets = Vec::new();
            let mut up = [false; 2];
            for (_, _, _, lift, _) in &frames {
                for i in 0..2 {
                    if lift[i] > 1e-4 && !up[i] {
                        onsets.push(i);
                    }
                    up[i] = lift[i] > 1e-4;
                }
            }
            let sides: Vec<usize> = clip
                .steps
                .iter()
                .map(|s| usize::from(s.side == crate::reference::Side::Right))
                .collect();
            assert_eq!(onsets, sides, "{name}: steps");
            // On Rocketbox's beat: through 90 deg each boot lifts within
            // 0.15 s of theirs and lands within 0.1 s, so the last is down
            // when theirs is. Through 60 deg Rocketbox's steps overlap and
            // ours follow one after the other, up to 0.3 s behind.
            let dt = 1. / clip.curve_fps;
            let slack = if name.ends_with("90") {
                [0.15, 0.1]
            } else {
                [0.3; 2]
            };
            for step in &clip.steps {
                let i = usize::from(step.side == crate::reference::Side::Right);
                let up: Vec<f32> = (0..frames.len())
                    .filter(|&f| frames[f].3[i] > 1e-4)
                    .map(|f| f as f32 * dt)
                    .collect();
                let (lifts, lands) = (up[0], *up.last().unwrap() + dt);
                assert!(
                    (lifts - step.start_s).abs() < slack[0]
                        && (lands - step.end_s).abs() < slack[1],
                    "{name}: boot {i} up {lifts}-{lands} s for {}-{} s",
                    step.start_s,
                    step.end_s
                );
            }
            let angle = clip.scalar("angle_deg").unwrap();
            let landed = frames.last().unwrap().2;
            assert!(
                landed.iter().all(|&y| near(y, angle)),
                "{name}: feet end at {landed:?} for {angle}"
            );
            // The pelvis keeps within a few degrees of Rocketbox's the
            // whole turn.
            for (frame, (_, pelvis, ..)) in frames.iter().enumerate() {
                let theirs = clip
                    .sample("pelvis_yaw_deg", frame as f32 / clip.curve_fps)
                    .unwrap();
                assert!(
                    (pelvis - theirs).abs() < 6.,
                    "{name}: pelvis {pelvis} for {theirs}"
                );
            }
            if angle.abs() < 80. {
                continue;
            }
            // The 90 deg turns: the highest lift, the head's lead over the
            // pelvis and the hips' shift over the planted boot.
            let peak_lift = frames.iter().map(|f| f.3[0].max(f.3[1])).fold(0., f32::max);
            let their_lift = ["left_ankle_lift_m", "right_ankle_lift_m"]
                .iter()
                .flat_map(|key| clip.curve(key).unwrap().iter().copied())
                .fold(0., f32::max);
            assert!(
                near(peak_lift, their_lift),
                "{name}: lift {peak_lift} for {their_lift}"
            );
            let lead = frames
                .iter()
                .map(|f| f.0)
                .fold(0f32, |a, b| if b.abs() > a.abs() { b } else { a });
            let their_lead = clip.scalar("peak_head_lead_deg").unwrap();
            assert!(
                near(lead, their_lead),
                "{name}: head leads {lead} for {their_lead}"
            );
            shifts.push((
                frames.iter().map(|f| f.4.x.abs()).fold(0., f32::max),
                clip.steps
                    .iter()
                    .map(|s| s.pelvis_shift_m)
                    .fold(0., f32::max),
            ));
            let dip = frames.iter().map(|f| -f.4.y).fold(0., f32::max);
            assert!((0.01..0.025).contains(&dip), "{name}: hips dip {dip}");
        }
        // The hips move over the planted boot as far as in Rocketbox's 90 deg
        // turns' widest steps (4.4-6.5 cm).
        let theirs = shifts.iter().map(|s| s.1);
        let (least, most) = (theirs.clone().fold(1., f32::min), theirs.fold(0., f32::max));
        for (ours, _) in &shifts {
            assert!(
                (least..=most).contains(ours),
                "hips shift {ours} for {shifts:?}"
            );
        }
    }

    #[test]
    fn a_turn_on_the_spot_takes_a_few_long_steps_with_the_knee_over_the_boot() {
        // No foot swivels faster than Rocketbox's do stepping round a 90 deg
        // turn (30-34 deg in a tenth of a second), with a fifth to spare.
        let reference = crate::reference::Reference::load().unwrap();
        let fastest = ["m_turn_left_90", "m_turn_right_90"]
            .iter()
            .flat_map(|name| {
                let clip = reference.clip(name).unwrap();
                ["left_foot_yaw_deg", "right_foot_yaw_deg"].map(|key| {
                    let curve = clip.curve(key).unwrap();
                    let span = (0.1 * clip.curve_fps).round() as usize;
                    curve
                        .windows(span + 1)
                        .map(|w| (w[span] - w[0]).abs())
                        .fold(0f32, f32::max)
                })
            })
            .fold(0f32, f32::max);
        for direction in [-1., 1.] {
            let mut feet = Footing::default();
            let rest = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
            let mut headings = [[0.; 2]; 3];
            let mut onsets = [0; 2];
            let mut lifted = [false; 2];
            let mut lowest = f32::MAX;
            for frame in 0..60 {
                let yaw = direction * 70f32.to_radians() * frame as f32 / 30.;
                let (turn, lift) = feet.follow(yaw, 0., 1. / 30.);
                let mut pose = rest;
                pose.plant(turn, lift, feet.load());
                lowest = lowest.min(pose.chest.translation.y);
                for i in 0..2 {
                    let heading = yaw + turn[i];
                    let delta = (heading - headings[frame % 3][i]).abs().to_degrees();
                    assert!(
                        delta < 1.2 * fastest,
                        "foot {i} turned {delta} degrees at frame {frame}"
                    );
                    headings[frame % 3][i] = heading;
                    let up = lift[i] > 0.;
                    onsets[i] += usize::from(up && !lifted[i]);
                    lifted[i] = up;
                    if lift[i] > 0.03 {
                        // The stepping boot swings round the pivot near its
                        // own line instead of flicking out to the side.
                        let side = [-1., 1.][i];
                        let (knee, ankle) = (pose.shins[i].at.translation, pose.shins[i].end());
                        assert!(
                            (0.1..0.24).contains(&(ankle.x * side)),
                            "foot {i} flicked to {ankle} at frame {frame}"
                        );
                        // The knee stays over the line from hip to boot.
                        let hip = pose.thighs[i].at.translation;
                        let lateral = pose.pelvis * Vec3::X;
                        let bow = (knee - hip.lerp(ankle, 0.5)).dot(lateral);
                        assert!(bow.abs() < 0.07, "knee {bow} off the leg at frame {frame}");
                        let other = pose.shins[1 - i].end();
                        assert!(ankle.xz().distance(other.xz()) > 0.12);
                    }
                }
            }
            // About a step a foot each second, not a shuffle.
            assert!(onsets.iter().all(|&n| (1..=3).contains(&n)), "{onsets:?}");
            assert!(
                rest.chest.translation.y - lowest < 0.02,
                "bobbed to {lowest}"
            );
        }
    }

    #[test]
    fn the_running_thigh_extends_before_heel_recovery_and_the_walk_swings_both_shoulders() {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let rig = Rig::new(1.75, 0., 0.);
        let run = |phase| Figure::new(&rig, phase, Vec3::NEG_Z * 3.5, 0.);
        let push = run(FRAC_PI_2);
        let hip = push.thighs[0].at.translation;
        let knee = push.shins[0].at.translation;
        let ankle = push.shins[0].end();
        assert!(
            (knee.z - hip.z) > 0.135 && ankle.z - hip.z > 0.535 && ankle.y < 0.4,
            "{hip} {knee} {ankle}"
        );
        let height = |phase| run(phase).chest.translation.y;
        assert!(height(FRAC_PI_2) - height(0.08) > 0.06 && height(0.08) < height(-0.08));
        // The rib cage leans 6-10 deg into the run.
        let lean = (push.chest.rotation * Vec3::Y).z;
        assert!((-0.174..-0.105).contains(&lean), "{lean}");
        for i in 0..2 {
            let travel = (0..32)
                .map(|k| {
                    let f = Figure::new(&rig, k as f32 * TAU / 32., Vec3::NEG_Z * 1.4, 0.);
                    f.arms.transform_point(f.shoulders[i]).z
                })
                .fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(z), hi.max(z)));
            assert!((0.05..0.065).contains(&(travel.1 - travel.0)), "{travel:?}");
        }
    }

    #[test]
    fn walking_rolls_the_pelvis_shifts_over_the_support_boot_and_keeps_inner_knees_clear() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let walk = Vec3::NEG_Z * 1.4;
        let rig = Rig::new(1.75, 0., 0.);
        let at = |stride| Figure::with_aim(&rig, stride, walk, 0., 0.);
        let left_mid = at(0.);
        let right_mid = at(PI);
        let double_a = at(FRAC_PI_2);
        let double_b = at(-FRAC_PI_2);
        // Belt slopes in opposite directions at left vs right mid-stance (3-4
        // deg, as people walk) and passes through neutral lateral shift at
        // double support.
        let belt_roll = |f: &Figure| {
            let axis = (f.thighs[1].at.translation - f.thighs[0].at.translation).normalize();
            axis.y.asin().to_degrees()
        };
        let (r_l, r_r) = (belt_roll(&left_mid), belt_roll(&right_mid));
        assert!(
            (-4.0..-3.0).contains(&r_l) && (3.0..4.0).contains(&r_r),
            "mid-stance pelvic roll too flat: left={r_l} deg, right={r_r} deg"
        );
        // Lateral weight transfer of about 2 cm toward the supporting foot
        // at mid-stance, returning to ~0 at double support.
        assert!(
            (-0.025..=-0.02).contains(&left_mid.chest.translation.x)
                && (0.02..=0.025).contains(&right_mid.chest.translation.x),
            "lateral shift: left={}, right={}",
            left_mid.chest.translation.x,
            right_mid.chest.translation.x
        );
        assert!(
            double_a.chest.translation.x.abs() < 0.005
                && double_b.chest.translation.x.abs() < 0.005
        );
        // Planted boots remain at their exact walking track (-0.06 / +0.06 m).
        assert!((left_mid.shins[0].end().x + 0.06).abs() < 0.005);
        assert!((right_mid.shins[1].end().x - 0.06).abs() < 0.005);
        // Inner knees keep >= 18 cm centre-to-centre separation (~4-6 cm visible
        // clearance between trouser contours) throughout passing.
        for f in [left_mid, right_mid] {
            let sep = (f.shins[1].at.translation.x - f.shins[0].at.translation.x).abs();
            assert!(sep > 0.18, "passing knee centre separation {sep} m");
        }
    }

    #[test]
    fn a_walk_drops_the_seat_and_small_of_the_back_with_the_swing_hip() {
        use crate::skeleton::{SPINE03, SPINE05, solve};
        let rig = Rig::new(1.75, 0., 0.);
        let roll = |q: Quat| (q * Vec3::X).y.asin().to_degrees();
        let (mut seat, mut back) = (0f32, 0f32);
        for k in 0..32 {
            let stride = k as f32 / 32. * std::f32::consts::TAU;
            let f = Figure::with_aim(&rig, stride, Vec3::NEG_Z * 1.4, 0., 0.);
            let bones = solve(&f.drivers());
            let hips = (f.thighs[1].at.translation - f.thighs[0].at.translation).normalize();
            let seat_roll = roll(bones[SPINE05].rotation);
            assert!((seat_roll - hips.y.asin().to_degrees()).abs() < 0.5);
            seat = seat.max(seat_roll.abs());
            back = back.max(roll(bones[SPINE03].rotation).abs());
            // The lumbar spine still takes half the pelvis's swing back.
            let turn = |q: Quat| (q * Vec3::NEG_Z).xz().angle_to(Vec2::NEG_Y);
            let lumbar = turn(bones[SPINE03].rotation) - turn(f.chest.rotation);
            let pelvis = turn(f.pelvis * f.chest.rotation) - turn(f.chest.rotation);
            assert!((lumbar - 0.5 * pelvis).abs() < 0.01, "{lumbar} {pelvis}");
        }
        assert!((3.0..4.0).contains(&seat), "seat roll {seat} deg");
        assert!(
            (2.5..4.).contains(&back),
            "small of the back roll {back} deg"
        );
    }

    #[test]
    fn walking_boots_land_at_ground_speed_close_together_and_stand_half_the_cycle() {
        use std::f32::consts::TAU;
        let rig = Rig::new(1.75, 0., 0.);
        for speed in [1.4f32, 3.5] {
            let velocity = Vec3::NEG_Z * speed;
            let rate = gait_rate(velocity, 1.75);
            let (mut down, mut approach, mut last) = (0, 0f32, None::<f32>);
            for i in 0..720 {
                let phase = i as f32 * TAU / 720.;
                let figure = Figure::new(&rig, phase, velocity, 0.);
                let (ankle, pitch) = (figure.shins[1].end(), figure.boots[1]);
                let gap = (figure.shins[1].end().x - figure.shins[0].end().x).abs();
                assert!(
                    (0.1..0.15).contains(&gap),
                    "{speed} {phase}: boots {gap} apart"
                );
                // Boots 11.6 cm across pass each other without touching.
                let beside = (figure.shins[1].end().z - figure.shins[0].end().z).abs() < 0.25;
                assert!(
                    !beside || gap > 0.12,
                    "{speed} {phase}: boots pass {gap} apart"
                );
                let tip = Quat::from_rotation_x(-pitch);
                let sole =
                    [vec3(0., -ANKLE, -BALL), vec3(0., -ANKLE, HEEL)].map(|p| ankle + tip * p);
                let low = if sole[0].y < sole[1].y {
                    sole[0]
                } else {
                    sole[1]
                };
                let world = low.z - phase / rate;
                if low.y < 0.0005 {
                    down += 1;
                } else if low.y < 0.02
                    && pitch < 0.
                    && let Some(at) = last
                {
                    // Coming down heel first, the boot barely moves over
                    // the ground: it meets it at its speed.
                    approach += (world - at).abs();
                }
                last = Some(world);
            }
            assert!(
                approach < 0.03,
                "{speed}: heel skims {approach} m before it lands"
            );
            // About half the cycle walking; it was under 40%, a run's share.
            if speed < 2. {
                assert!(down > 340, "{speed}: a walking boot stands {down}/720");
            }
        }
    }

    #[test]
    fn the_hands_close_on_the_rifle_without_an_impossible_wrist_bend() {
        for height in [1.75, 1.25, 0.4] {
            for speed in [Vec3::ZERO, vec3(0., 0., -1.4), vec3(0., 0., -4.)] {
                for aim in [0., 1.] {
                    let f = Figure::with_aim(&Rig::new(height, 0., 0.), 0.3, speed, 0., aim);
                    let turns = f.hand_rotations();
                    for (i, side) in [-1f32, 1.].into_iter().enumerate() {
                        let wrist = crate::skeleton::wrist(side, f.hands[i], turns[i]);
                        let forearm = wrist - f.elbows[i];
                        let hand = turns[i] * crate::skeleton::forearm(side);
                        let bend = forearm.angle_between(hand).to_degrees();
                        assert!(
                            bend < 50.,
                            "hand {side} bends {bend} degrees at height {height}, speed {speed}, aim {aim}"
                        );
                    }
                }
            }
        }
        // At the ready the firing elbow hangs well below the shoulder
        // instead of winging out level with the chest.
        let ready = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        let drop = shoulder(1.).y - ready.elbows[1].y;
        assert!(drop > 0.2, "firing elbow {drop} m under the shoulder");
    }
    use super::*;

    #[test]
    fn sixteen_soldiers_at_ease_never_share_a_stance_over_half_a_minute() {
        let rest = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        // Posed in the client's order, for soldiers numbered 1 to 16.
        let stance = |id: u64, seconds: f32| {
            let phase = (id % 97) as f32 * 0.618;
            let mut f = rest;
            f.plant([0.; 2], [0.; 2], Figure::rest_load(phase, 1.));
            f.breathe(seconds, phase, 0.);
            f.habit(phase, 1.);
            f.look_around(seconds, phase, 1.);
            let ahead = f.chest.rotation * Vec3::NEG_Z;
            (f.chest.translation, (-ahead.x).atan2(-ahead.z).to_degrees())
        };
        for second in 0..=30 {
            let rank: Vec<_> = (1..=16).map(|id| stance(id, second as f32)).collect();
            for a in 0..16 {
                for b in a + 1..16 {
                    let apart = rank[a].0.distance(rank[b].0);
                    let turned = (rank[a].1 - rank[b].1).abs();
                    assert!(
                        apart >= 0.015 || turned >= 2.,
                        "soldiers {} and {} stand alike at {second} s: {apart} m, {turned} deg",
                        a + 1,
                        b + 1
                    );
                }
            }
        }
        // Side by side they rest on alternate boots, and the hips rock over
        // the loaded boot by a centimetre or so.
        let loads: Vec<f32> = (1..=16)
            .map(|id| Figure::rest_load(id as f32 * 0.618, 1.))
            .collect();
        assert!(loads.windows(2).all(|w| w[0] * w[1] < 0.), "{loads:?}");
        let sway: Vec<f32> = (0..=30).map(|s| stance(5, s as f32).0.x).collect();
        let range = sway.iter().fold(f32::MIN, |a, &b| a.max(b))
            - sway.iter().fold(f32::MAX, |a, &b| a.min(b));
        assert!((0.008..0.025).contains(&range), "hips rock {range} m");
    }

    #[test]
    fn neighbours_in_a_rank_carry_their_muzzles_and_bend_their_knees_differently() {
        let stance = |id: u64| {
            let phase = (id % 97) as f32 * 0.618;
            let mut f = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
            f.plant([0.; 2], [0.; 2], Figure::rest_load(phase, 1.));
            f.habit(phase, 1.);
            let muzzle = f
                .arms
                .transform_point(RIFLE + f.raise + vec3(0., 0., -0.9))
                .y;
            let bend = |i: usize| {
                let thigh = f.thighs[i].end() - f.thighs[i].at.translation;
                thigh.angle_between(f.shins[i].end() - f.shins[i].at.translation)
            };
            for i in 0..2 {
                assert!((f.thighs[i].end() - f.shins[i].at.translation).length() < 1e-4);
            }
            (muzzle, bend(0).max(bend(1)).to_degrees())
        };
        let rank: Vec<_> = (0..16).map(stance).collect();
        // The rifleman's low ready spans 0.3 rad and neighbours' draws are at
        // least 0.382 of it apart, 0.115 rad: 8-9 cm at the muzzle, less the
        // centimetre or two one may stand lower in the knees.
        for pair in rank.windows(2) {
            let gap = (pair[0].0 - pair[1].0).abs();
            assert!(gap > 0.07, "neighbours' muzzles only {gap} m apart");
        }
        let knees = rank.iter().map(|r| r.1);
        let range = knees.clone().fold(0., f32::max) - knees.fold(180., f32::min);
        assert!(
            range > 8.,
            "knees bend within {range} degrees of each other"
        );
    }

    use crate::sim::MUZZLE;
    use crate::sim::material::Material;

    fn shoot(map: &mut Range, origin: Vec3, point: Vec3) -> Shot {
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (point - origin).normalize());
        let mut shot = map.shoot(origin, rot, MUZZLE);
        resolve(map, &mut shot, std::iter::empty());
        shot
    }
    #[test]
    fn a_static_prediction_lands_where_and_when_the_server_does() {
        let eye = vec3(0., 1.6, 0.);
        let mut map = Range::default();
        map.block("wood", vec3(0., 0., -60.), vec3(60., 60., 0.1), 0);
        map.block("wall", vec3(0., 0., -120.), vec3(60., 60., 0.2), 0);
        let shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
        let (predicted, time) = predict_static(&map, shot, &[], 1. / 64.).unwrap();
        let mut landed = shot;
        assert_eq!(resolve(&mut map, &mut landed, std::iter::empty()), None);
        // It passes through the wood and lands on the wall behind it.
        assert_eq!(predicted.entry.map(|h| h.name), Some("wood"));
        assert_eq!(predicted.hit.map(|h| h.name), Some("wall"));
        assert_eq!(predicted.hit.map(|h| h.point), landed.hit.map(|h| h.point));
        // Its flight takes as many ticks as the bullet does.
        assert!((time - 120. / MUZZLE_SPEED).abs() <= 1. / 64., "{time}");
        assert!(time > 8. / 64.);
    }
    #[test]
    fn the_range_cover_line_teaches_wood_steel_and_masonry_apart() {
        // Painted wood, steel and masonry panels stand side by side 35 m
        // downrange. From the firing line a round passes the wood and leaves
        // an exit mark on its far face; steel and masonry stop it on the
        // near face. The prediction and the server agree on every one.
        use crate::sim::material::Finish;
        let mut map = Range::layout();
        let panel = |map: &Range, name: &str| {
            map.0
                .iter()
                .find(|s| s.name == name && (s.pose.translation.z + 35.).abs() < 0.01)
                .map(|s| (s.pose.translation, s.size.z, s.material))
                .unwrap_or_else(|| panic!("no {name} panel on the cover line"))
        };
        for (name, base, passes) in [
            ("wood", Base::Wood, true),
            ("metal", Base::Steel, false),
            ("concrete", Base::Masonry, false),
        ] {
            let (centre, thickness, material) = panel(&map, name);
            assert_eq!(material.base, base, "{name}");
            assert_eq!(
                material.finish == Finish::Paint,
                name == "wood",
                "only the wooden panel is painted"
            );
            for (yaw, range) in [(0_f32, 35.), (-0.5, 10.)] {
                // From the firing line, then from the track's west side at
                // 0.5 rad, where the round flies on away from the dummies.
                let eye = centre + Quat::from_rotation_y(yaw) * Vec3::Z * range + Vec3::Y * 0.45;
                let aim = centre + Vec3::Y * 0.45;
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (aim - eye).normalize());
                let shot = map.shoot(eye, rot, MUZZLE);
                let (predicted, _) = predict_static(&map, shot, &[], 1. / 64.).unwrap();
                let mut landed = shot;
                resolve(&mut map, &mut landed, std::iter::empty());
                let near = centre.z + thickness * 0.5;
                let same = |a: Option<Hit>, b: Option<Hit>| {
                    a.map(|h| (h.surface, h.point)) == b.map(|h| (h.surface, h.point))
                };
                assert!(same(predicted.entry, landed.entry), "{name} {yaw}");
                assert!(same(predicted.hit, landed.hit), "{name} {yaw}");
                if passes {
                    let entry = landed.entry.expect("the round passes the wood");
                    assert_eq!(entry.material, material);
                    assert!((entry.point.z - near).abs() < 0.005);
                    let next = landed.hit.map_or(landed.end, |h| h.point);
                    let (exit, normal) = exit_wound(&map, &entry, next - entry.point)
                        .expect("an exit mark on the far face");
                    assert!(
                        (exit.z - (near - thickness)).abs() < 0.005,
                        "{name} {yaw}: {exit}"
                    );
                    assert!(normal.dot(Vec3::NEG_Z) > 0.99, "faces downrange: {normal}");
                    // Along its path: an angled shot comes out further across.
                    let across = (exit - entry.point).x;
                    assert!(
                        if yaw == 0. {
                            across.abs() < 0.01
                        } else {
                            across > 0.02
                        },
                        "{yaw}: {across}"
                    );
                } else {
                    let hit = landed.hit.expect("the panel stops the round");
                    assert_eq!((hit.name, hit.material), (name, material));
                    assert!((hit.point.z - near).abs() < 0.005, "{name} {yaw}: {hit:?}");
                    assert!(landed.entry.is_none(), "{name} {yaw}");
                }
            }
        }
        // The brick-faced building east of the track is masonry, as it looks
        // and sounds, so its 30 cm side walls stop rounds. The timber shed
        // across the track lets them through.
        for (x, stops) in [(7.9_f32, true), (-10.9, false)] {
            let siding = (map.0.iter())
                .position(|s| s.name == "siding" && (s.pose.translation.x - x).abs() < 0.01)
                .unwrap();
            let wall = map.0[siding].pose.translation;
            let eye = wall + vec3(if x > 0. { -6. } else { 6. }, 0., 0.);
            let shot = shoot(&mut map, eye, wall);
            let first = shot.entry.or(shot.hit).unwrap();
            assert_eq!(first.surface, siding);
            assert_eq!(shot.entry.is_none(), stops, "siding at x = {x}");
        }
    }
    #[test]
    fn a_body_near_the_path_or_the_moving_plate_defers_the_prediction() {
        let eye = vec3(0., 1.6, 0.);
        let mut map = Range::default();
        map.block("wall", vec3(0., 0., -80.), vec3(60., 60., 0.2), 0);
        let shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
        // A soldier beside the line of fire could step into it.
        assert!(predict_static(&map, shot, &[vec3(1.5, 0., -40.)], 1. / 64.).is_none());
        // One well clear of it, or behind the wall, cannot.
        assert!(predict_static(&map, shot, &[vec3(8., 0., -40.)], 1. / 64.).is_some());
        assert!(predict_static(&map, shot, &[vec3(0., 0., -90.)], 1. / 64.).is_some());
        let mut map = Range::default();
        map.block("moving plate", vec3(0., 0., -80.), vec3(60., 60., 0.2), 0);
        let shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
        assert!(predict_static(&map, shot, &[], 1. / 64.).is_none());
    }
    #[test]
    fn bullets_strike_the_aim_point_up_to_the_zero_then_drop() {
        let eye = vec3(0., 1.6, 0.);
        for distance in [25., 100., 200., 249.] {
            let mut map = Range::default();
            map.block("wall", vec3(0., 0., -distance), vec3(60., 60., 0.2), 0);
            let mut shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
            resolve(&mut map, &mut shot, std::iter::empty());
            let below = bullet_drop(distance, MUZZLE_SPEED)
                - bullet_drop(distance.min(ZERO_RANGE), MUZZLE_SPEED);
            let point = shot.hit.unwrap().point;
            assert!(
                (point.y - (eye.y - below)).abs() < 0.003 && point.x.abs() < 0.003,
                "{distance} m: {point}"
            );
        }
        assert!(bullet_drop(249., MUZZLE_SPEED) - bullet_drop(ZERO_RANGE, MUZZLE_SPEED) > 0.3);
    }
    #[test]
    fn bullets_take_time_so_crossing_targets_need_lead() {
        let dt = 1. / 64.;
        let shooter = vec3(0., 1.6, 0.);
        let start = vec3(-1., 0., -170.);
        let speed = 6.;
        let flight_time = 170. / MUZZLE_SPEED;
        for (lead, hits) in [(0., false), (speed * flight_time, true)] {
            let mut map = Range::default();
            let mut target = Player {
                feet: start,
                speed: Vec3::X * speed,
                ..default()
            };
            let chest = start + vec3(lead, 1.3, 0.);
            let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (chest - shooter).normalize());
            let shot = map.shoot(shooter, rot, MUZZLE);
            let mut flight = launch(&map, shot, std::iter::empty());
            let mut ticks = 0;
            let victim = loop {
                ticks += 1;
                target.feet += target.speed * dt;
                let body = Body::player(&target);
                let mut health = target.health;
                let landed = fly(
                    &mut map,
                    &mut flight,
                    [(7, body, &mut health)].into_iter(),
                    dt,
                );
                target.health = health;
                if let Some(victim) = landed {
                    break victim;
                }
            };
            assert_eq!(victim.is_some(), hits, "lead {lead}");
            // A hit lands after the flight time; a miss flies on to full range.
            let expected = if hits {
                flight_time
            } else {
                250. / MUZZLE_SPEED
            };
            assert!((ticks as f32 * dt - expected).abs() < 2. * dt, "{ticks}");
        }
    }
    /// Fires straight down -Z at a standing player 20 m away behind the
    /// given panels and returns the chest damage, if the bullet got through.
    fn through(panels: &[(&'static str, f32, f32)]) -> (Option<u8>, Shot) {
        let mut map = Range::default();
        for (i, &(name, thickness, yaw)) in panels.iter().enumerate() {
            map.block(
                name,
                vec3(0., 1., -8. - i as f32),
                vec3(3., 3., thickness),
                0,
            );
            map.solids_mut().last_mut().unwrap().pose.rotation = Quat::from_rotation_y(yaw);
        }
        fire_at_target(map)
    }
    /// The same 3 m panel as [`through`], built the way a converted map
    /// stores it: a closed box in the collision trimesh with one material.
    fn through_converted(material: &'static str, thickness: f32) -> (Option<u8>, Shot) {
        let mut map = Range::default();
        let (h, t) = (1.5, thickness * 0.5);
        let corners: Vec<Vec3> = (0..8)
            .map(|i| {
                vec3(
                    if i & 1 == 0 { -h } else { h },
                    1. + if i & 2 == 0 { -h } else { h },
                    -8. + if i & 4 == 0 { -t } else { t },
                )
            })
            .collect();
        let faces = [
            [0, 1, 3, 2],
            [4, 6, 7, 5],
            [0, 4, 5, 1],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 5, 7, 3],
        ];
        let tris: Vec<[u32; 3]> = faces
            .iter()
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
            .collect();
        map.5.collision_tri_materials = vec![material; tris.len()];
        map.5.collision_trimesh = Some(Collider::trimesh(corners, tris));
        fire_at_target(map)
    }
    fn fire_at_target(mut map: Range) -> (Option<u8>, Shot) {
        let mut target = Player {
            feet: vec3(0., 0., -20.),
            ..default()
        };
        let eye = vec3(0., 1.35, 0.);
        let mut shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
        // Aim at the target, not the panel in front of it.
        shot.aim = eye + Vec3::NEG_Z * 20.;
        let body = Body::player(&target);
        let victim = resolve(
            &mut map,
            &mut shot,
            [(9, body, &mut target.health)].into_iter(),
        );
        (victim.map(|_| shot.strike.unwrap().damage), shot)
    }
    /// 2.8: on a 20 deg slope and on 18 cm stairs the hit volumes stand on
    /// the ground as the drawn soldier does. A bullet from the side at the
    /// drawn right boot or mid-shin strikes that leg, and one from behind
    /// at the drawn pelvis strikes it, at every step of a walk and a jog,
    /// where the level volumes lie up to 9 cm off.
    #[test]
    fn bullets_strike_the_legs_where_they_are_drawn_on_slopes_and_stairs() {
        let slope = |map: &mut Range| {
            map.block("ground", vec3(0., -1., 0.), vec3(12., 2., 12.), 0);
            let tilt = Quat::from_rotation_x(20f32.to_radians());
            map.solids_mut().last_mut().unwrap().pose.rotation = tilt;
        };
        let stairs = |map: &mut Range| {
            let (rise, tread) = (0.18, 0.28);
            for k in -8..8 {
                let top = rise * k as f32;
                let z = -tread * (k as f32 + 0.5);
                map.block("stair", vec3(0., top - 1., z), vec3(4., 2., tread), 0);
            }
            map.solids_mut();
        };
        #[allow(clippy::type_complexity)]
        let builds: [(&str, &dyn Fn(&mut Range)); 2] = [("20 deg", &slope), ("stairs", &stairs)];
        for (ground, build) in builds {
            let mut map = Range::default();
            build(&mut map);
            // The soldier's feet rest on the ground under them.
            let under = map.ray(vec3(0., 3., -0.1), Vec3::NEG_Y, 6.).unwrap();
            let feet = under.point + Vec3::Y * 0.25 * (1. / under.normal.y - 1.);
            let root = Transform::from_translation(feet);
            let mut off = 0f32;
            for pace in [1.4f32, 2.0] {
                for k in 0..16 {
                    let stride = k as f32 / 16. * std::f32::consts::TAU;
                    let speed = Vec3::NEG_Z * pace;
                    let level =
                        Body::from_pose(feet, 0., 1.75, 0., stride, speed, 0., 0., 0., false);
                    let mut drawn = level.figure;
                    drawn.stand_on(map.footing(&root, drawn.soles()));
                    let (shin, boot) = (drawn.shins[1], drawn.boot(1.));
                    let sole = shin.end() + boot * vec3(0., FOOT_RADIUS + 0.01 - ANKLE, -0.05);
                    let mid = shin.at.translation.lerp(shin.end(), 0.5);
                    for part in [sole, mid] {
                        let target = root.transform_point(part);
                        let at = format!("{ground} {pace} m/s stride {k}: {target}");
                        let mut nearest = f32::MAX;
                        level.visit_volumes(|v| {
                            if v.region == Region::Shin && v.right {
                                let gap = segment_distance(target, v.a, v.b) - v.radius;
                                nearest = nearest.min(gap);
                            }
                        });
                        off = off.max(nearest);
                        let eye = target + Vec3::X * 6.;
                        let mut shot = map.shoot(
                            eye,
                            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                            MUZZLE,
                        );
                        shot.muzzle = eye;
                        shot.aim = target;
                        let mut health = Health::default();
                        let victim =
                            resolve(&mut map, &mut shot, [(9, level, &mut health)].into_iter());
                        assert_eq!(victim, Some(9), "missed {at}");
                        assert_eq!(health.last, Some(Region::Shin), "{at}");
                        assert_eq!(health.limp, Limp::Right, "{at}");
                    }
                    // The trunk drops with the hips: a bullet from behind at
                    // the drawn pelvis strikes it.
                    let pelvis = root.transform_point(drawn.chest.transform_point(Vec3::Y * 0.02));
                    let eye = pelvis + Vec3::Z * 6.;
                    let mut shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
                    shot.muzzle = eye;
                    shot.aim = pelvis;
                    let mut health = Health::default();
                    resolve(&mut map, &mut shot, [(9, level, &mut health)].into_iter());
                    assert_eq!(
                        health.last,
                        Some(Region::Pelvis),
                        "{ground} {pace} {k} pelvis"
                    );
                }
            }
            // Level, the volumes would have missed some of these.
            assert!(off > 0.02, "{ground}: level volumes within {off} m");
        }
    }

    #[test]
    fn spawn_protection_absorbs_bullets_falls_and_blasts() {
        let mut health = Health {
            shield: 10,
            ..default()
        };
        health.wound_with(Region::Head, false, 1.);
        health.land(9., SAFE_FALL, false);
        assert!(!health.blast(80));
        assert_eq!((health.hp, health.hits, health.wounds), (100, 0, 0));
        // A protected target still stops the round; the strike does no harm.
        let mut map = Range::default();
        let mut target = Player {
            feet: vec3(0., 0., -20.),
            ..default()
        };
        target.health.shield = 10;
        let eye = vec3(0., 1.35, 0.);
        let mut shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
        shot.aim = eye + Vec3::NEG_Z * 20.;
        let body = Body::player(&target);
        let victim = resolve(
            &mut map,
            &mut shot,
            [(9, body, &mut target.health)].into_iter(),
        );
        assert_eq!(victim, Some(9));
        let strike = shot.strike.unwrap();
        assert!(strike.immune(), "{strike:?}");
        assert_eq!(target.health.hp, 100);
        // Once protection is gone the same shot wounds, and is not immune.
        health.shield = 0;
        assert!(health.blast(30));
        assert_eq!(health.hp, 70);
        assert!(!through(&[]).1.strike.unwrap().immune());
    }
    #[test]
    fn embassy_wall_top_frame_is_wood_that_rounds_pass_through() {
        // The posts and rails on the compound wall are timber (#185). A round
        // through a post still reaches the player behind it, a little weaker.
        let mut map = crate::sim::Level::Embassy.build();
        let frame: Vec<usize> = (0..map.0.len())
            .filter(|&i| {
                let p = map.0[i].pose.translation;
                (p.x - 7.).abs() <= 20.01
                    && (-45.01..=-9.99).contains(&p.z)
                    && p.y > 1.5
                    && p.y < 2.
            })
            .filter(|&i| map.0[i].size.min_element() < 0.1)
            // Nor are the handrails of the stairs indoors.
            .filter(|&i| {
                let p = map.0[i].pose.translation;
                (p.x - 7.).abs() > 19.9 || !(-44.9..=-10.1).contains(&p.z)
            })
            // The embassy's glass is no part of the wall's frame (#366).
            .filter(|&i| map.0[i].name != crate::sim::glass::NAME)
            .collect();
        assert_eq!(frame.len(), 232, "224 posts (#772, #814) and 8 rails");
        assert!(frame.iter().all(|&i| map.0[i].name == "wood"));

        // The north-wall post nearest x = -5, clear of the gate.
        let post = *frame
            .iter()
            .filter(|&&i| map.0[i].size.y > 0.5 && map.0[i].pose.translation.z > -10.1)
            .min_by(|&&a, &&b| {
                let d = |i: usize| (map.0[i].pose.translation.x + 5.).abs();
                d(a).total_cmp(&d(b))
            })
            .expect("a post on the north wall");
        // Off the post's axis, level with the posts, from the street.
        let x = map.solids_mut()[post].pose.translation.x + 0.01;
        let fire = |map: &mut Range| {
            let mut target = Player {
                feet: vec3(x, 0., -12.5),
                ..default()
            };
            let eye = vec3(x, 1.5, -8.);
            let mut shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
            shot.aim = eye + Vec3::NEG_Z * 10.;
            let body = Body::player(&target);
            let victim = resolve(map, &mut shot, [(9, body, &mut target.health)].into_iter());
            (
                victim.map(|_| shot.strike.unwrap().damage),
                shot.entry.map(|h| h.name),
            )
        };
        let (through, entry) = fire(&mut map);
        map.solids_mut()[post].pose.translation.y = -100.;
        let (open, _) = fire(&mut map);
        let through = through.expect("the round passes the post") as u32;
        let open = open.expect("the line of fire is clear without the post") as u32;
        assert_eq!(entry, Some("wood"));
        assert!(
            through < open && through * 10 >= open * 7,
            "{through} vs {open}"
        );
    }

    #[test]
    fn converted_map_barriers_stop_and_slow_bullets_like_native_ones() {
        // Matched thin and thick barriers of each converted-map material (#167).
        for (material, thin, thick) in [
            ("wood", 0.02, 0.5),
            ("metal", 0.004, 0.02),
            ("stone", 0.04, 0.15),
            ("glass", 0.02, 0.8),
            ("grass", 0.02, 0.5),
            ("dirt", 0.02, 0.5),
        ] {
            for thickness in [thin, thick] {
                let (native, native_shot) = through(&[(material, thickness, 0.)]);
                let (converted, shot) = through_converted(material, thickness);
                assert_eq!(
                    converted, native,
                    "{material} {thickness} m: converted vs native damage"
                );
                if converted.is_some() {
                    // Entry and exit: the entry mark sits on the near face and
                    // the round keeps flying to the target behind.
                    let entry = shot.entry.expect("pierced cover records its entry");
                    assert_eq!(entry.name, material);
                    assert!((entry.point.z + 8. - thickness * 0.5).abs() < 0.005);
                    assert_eq!(
                        native_shot.entry.map(|h| h.name),
                        Some(material),
                        "{material} {thickness} m"
                    );
                } else {
                    // Solid cover stops the round on its near face.
                    let hit = shot.hit.expect("cover stops the bullet");
                    assert_eq!(hit.name, material, "{material} {thickness} m");
                    assert!(
                        (hit.point.z + 8. - thickness * 0.5).abs() < 0.005,
                        "{material} {thickness} m: {hit:?}"
                    );
                    assert!(shot.entry.is_none(), "{material} {thickness} m");
                }
            }
        }
        // Thin wood, metal, stone and glass let a round through for less
        // damage; ground materials always stop it.
        for material in ["wood", "metal", "stone", "glass"] {
            let thin = through_converted(material, 0.004).0;
            assert!(thin.is_some_and(|d| d < 100), "{material}: {thin:?}");
        }
        for material in ["grass", "dirt"] {
            assert_eq!(through_converted(material, 0.004).0, None, "{material}");
        }
    }
    #[test]
    fn every_surface_has_a_material() {
        // A new solid or converted-map material must say what a round meets
        // rather than fall back to a guess (#167).
        let names = crate::sim::maps::SOLID_NAMES
            .iter()
            .chain(&crate::sim::maps::PHYSICAL_SURFACES)
            // Synthesized cover: vehicles, tree trunks and terrain, and
            // the door leaves and windows maps add.
            .chain(&["metal", "trunk", "ground"])
            .chain(&[crate::sim::doors::NAME, crate::sim::glass::NAME]);
        for name in names {
            assert!(Material::of_name(name).is_some(), "{name} has no material");
        }
        assert_eq!(Material::of_name("unknown"), None);
    }
    #[test]
    fn thin_plates_stop_bullets_and_pierced_panels_record_entry_at_any_tick_rate() {
        // A bullet covers 13 m a tick at 64 Hz and 85 m at 10 Hz. Its path
        // is swept, so a thin plate stops it at every rate. Thin brick and glass
        // are pierced on purpose, which records the entry rather than tunneling.
        for hz in [64., 30., 20., 10.] {
            for (name, stops) in [
                ("metal", true),
                ("backstop", true),
                ("brick", false),
                ("glass", false),
            ] {
                let mut map = Range::default();
                map.block(name, vec3(0., 1., -30.), vec3(3., 3., 0.03), 0);
                let eye = vec3(0., 1.35, 0.);
                let mut shot = map.shoot(eye, Quat::IDENTITY, MUZZLE);
                shot.aim = eye + Vec3::NEG_Z * 60.;
                let mut flight = launch(&map, shot, std::iter::empty());
                while fly(&mut map, &mut flight, std::iter::empty(), 1. / hz).is_none() {}
                let shot = flight.shot;
                if stops {
                    let hit = shot.hit.expect("plate stops the bullet");
                    assert_eq!(hit.name, name, "{hz} Hz");
                    assert!(
                        (hit.point.z + 29.985).abs() < 0.01,
                        "{hz} Hz {name}: {hit:?}"
                    );
                    assert!(shot.entry.is_none(), "{hz} Hz {name}");
                } else {
                    assert_eq!(shot.entry.map(|h| h.name), Some(name), "{hz} Hz");
                    assert!(shot.end.z < -200., "{hz} Hz {name}: ended at {}", shot.end);
                }
            }
        }
    }
    #[test]
    fn panels_stop_or_slow_bullets_by_material_and_thickness() {
        // Nothing in the way: full chest damage.
        assert_eq!(through(&[]).0, Some(100));
        // Thin wood lets the bullet through with less damage; thick wood stops it.
        let (thin, shot) = through(&[("wood", 0.02, 0.)]);
        assert!(thin.is_some_and(|d| d < 100 && d > 82), "{thin:?}");
        assert_eq!(shot.entry.map(|h| h.name), Some("wood"));
        let (thick, shot) = through(&[("wood", 0.5, 0.)]);
        assert_eq!(thick, None);
        assert_eq!(shot.hit.map(|h| h.name), Some("wood"));
        // A sheet of metal passes; a plate of it stops the bullet.
        assert!(through(&[("metal", 0.004, 0.)]).0.is_some());
        assert_eq!(through(&[("metal", 0.02, 0.)]).0, None);
        // Brick stops what the same thickness of wood would let through.
        assert!(through(&[("wood", 0.15, 0.)]).0.is_some());
        assert_eq!(through(&[("brick", 0.15, 0.)]).0, None);
    }
    #[test]
    fn angled_and_layered_cover_costs_more_energy() {
        let (square, _) = through(&[("wood", 0.2, 0.)]);
        assert!(square.is_some());
        // At 60 degrees the path through the same panel doubles.
        assert_eq!(through(&[("wood", 0.2, 1.05)]).0, None);
        // Each layer takes what the previous ones left.
        let (one, _) = through(&[("wood", 0.15, 0.)]);
        let (two, _) = through(&[("wood", 0.15, 0.), ("wood", 0.15, 0.)]);
        assert!(two.unwrap() < one.unwrap(), "{one:?} {two:?}");
        assert_eq!(
            through(&[("wood", 0.15, 0.), ("wood", 0.15, 0.), ("wood", 0.15, 0.)]).0,
            None
        );
    }
    #[test]
    fn both_snipers_kill_with_any_torso_hit_and_a_service_round_only_in_the_chest() {
        let shooter = vec3(0., 1.6, 0.);
        let feet = vec3(0., 0., -60.);
        let bolt = crate::sim::RifleVariant::SniperBolt.specs().damage_scale;
        let heavy = crate::sim::RifleVariant::SniperHeavy.specs().damage_scale;
        let mut torso = vec![];
        for height in [0.94, 1.0, 1.15, 1.3, 1.45] {
            for power in [1., bolt, heavy] {
                let mut map = Range::default();
                let target = Player { feet, ..default() };
                let aim = feet + Vec3::Y * height;
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (aim - shooter).normalize());
                let shot = map.shoot(shooter, rot, MUZZLE);
                let mut flight = launch(&map, shot, std::iter::empty()).with_power(power);
                let mut health = target.health;
                while fly(
                    &mut map,
                    &mut flight,
                    [(7, Body::player(&target), &mut health)].into_iter(),
                    1. / 64.,
                )
                .is_none()
                {}
                let strike = flight.shot.strike.expect("the round strikes the target");
                if !matches!(
                    strike.region,
                    Region::Chest | Region::Abdomen | Region::Pelvis
                ) {
                    continue;
                }
                torso.push(strike.region);
                // A full-energy service round kills with a chest hit (#220).
                let lethal = power != 1. || strike.region == Region::Chest;
                assert_eq!(
                    health.hp == 0,
                    lethal,
                    "{:?} at power {power}: {} hp left",
                    strike.region,
                    health.hp
                );
            }
        }
        for region in [Region::Chest, Region::Abdomen, Region::Pelvis] {
            assert!(torso.contains(&region), "covered {torso:?}");
        }
    }
    #[test]
    fn the_suppressed_carbine_kills_with_one_headshot_far_away_and_one_chest_hit_to_sixty_metres() {
        use crate::sim::RifleVariant::Suppressed;
        for distance in [20., 59., 120.] {
            assert_eq!(hit_with(Suppressed, distance, 1.66), (Region::Head, 0));
        }
        for (distance, dead) in [(20., true), (59., true), (75., false)] {
            let (region, left) = hit_with(Suppressed, distance, 1.3);
            assert_eq!((region, left == 0), (Region::Chest, dead), "{distance} m");
        }
    }
    #[test]
    fn pistol_bullets_are_slower_and_fall_sooner() {
        use crate::sim::RifleVariant;
        let land = |rifle: RifleVariant| {
            let mut map = Range::default();
            let shot = map.shoot(vec3(0., 30., 0.), Quat::IDENTITY, MUZZLE);
            let mut flight = launch(&map, shot, std::iter::empty()).with_rifle(rifle);
            let mut ticks = 0;
            while flight.position.z > -100. {
                fly(&mut map, &mut flight, std::iter::empty(), 1. / 64.);
                ticks += 1;
            }
            (ticks, flight.position.y)
        };
        let (rifle, pistol) = (land(RifleVariant::Service), land(RifleVariant::Pistol));
        assert!(pistol.0 > rifle.0 * 2, "{rifle:?} {pistol:?}");
        assert!(
            (0.2..0.5).contains(&(rifle.1 - pistol.1)),
            "{rifle:?} {pistol:?}"
        );
    }
    /// What one shot of `rifle` at `height` does to a soldier `distance` off.
    fn hit_with(rifle: crate::sim::RifleVariant, distance: f32, height: f32) -> (Region, u8) {
        let mut map = Range::default();
        let target = Player::default();
        let shot = map.shoot(vec3(0., height, distance), Quat::IDENTITY, MUZZLE);
        // The server converges the bore on the soldier in the sights.
        let body = std::iter::once(Body::player(&target));
        let mut flight = launch(&map, shot, body).with_rifle(rifle);
        let mut health = target.health;
        while fly(
            &mut map,
            &mut flight,
            [(7, Body::player(&target), &mut health)].into_iter(),
            1. / 64.,
        )
        .is_none()
        {}
        let strike = flight.shot.strike.expect("the round strikes the target");
        (strike.region, health.hp)
    }
    #[test]
    fn a_pistol_shot_to_the_head_kills_within_fifty_metres() {
        use crate::sim::RifleVariant::Pistol;
        for distance in [5., 20., 45.] {
            assert_eq!(hit_with(Pistol, distance, 1.66), (Region::Head, 0));
        }
        assert!(
            hit_with(Pistol, 65., 1.75).1 > 0,
            "farther off it only wounds"
        );
        let chest = hit_with(Pistol, 20., 1.3);
        assert_eq!(chest, (Region::Chest, 8), "the chest still takes two");
    }
    #[test]
    fn any_two_pistol_hits_to_the_torso_kill_within_thirty_metres() {
        let pistol = crate::sim::RifleVariant::Pistol.specs();
        let torso = [Region::Chest, Region::Abdomen, Region::Pelvis];
        for (first, second) in torso.iter().flat_map(|a| torso.map(|b| (*a, b))) {
            let mut health = Health::default();
            health.wound_with(first, false, pistol.power_at(30.));
            assert!(health.hp > 0, "one hit to the {first:?} is survivable");
            health.wound_with(second, false, pistol.power_at(30.));
            assert_eq!(health.hp, 0, "{first:?} then {second:?}");
        }
    }
    #[test]
    fn heavy_sniper_hits_harder_than_the_m24_but_limb_hits_are_survivable() {
        use crate::sim::RifleVariant;
        let heavy = RifleVariant::SniperHeavy.specs().damage_scale;
        let bolt = RifleVariant::SniperBolt.specs().damage_scale;
        for (region, damage) in [
            (Region::UpperArm, 66),
            (Region::Forearm, 55),
            (Region::Thigh, 88),
            (Region::Shin, 66),
        ] {
            let mut health = Health::default();
            health.wound_with(region, false, heavy);
            assert_eq!(health.hp, 100 - damage);
        }
        // A round retaining half its energy after cover still scales by rifle.
        for (power, remaining) in [(bolt, 7), (heavy, 0)] {
            let mut health = Health::default();
            health.wound_with(Region::Chest, false, 0.5 * power);
            assert_eq!(health.hp, remaining);
        }
    }

    #[test]
    fn full_energy_hits_to_kill_by_region() {
        // #220: one chest hit kills; four hits to either arm do.
        for (region, damage, hits) in [
            (Region::Chest, 100, 1),
            (Region::UpperArm, 30, 4),
            (Region::Forearm, 25, 4),
        ] {
            assert_eq!(region.damage(), damage, "{region:?}");
            for right in [false, true] {
                let mut health = Health::default();
                let mut count = 0;
                while health.hp > 0 {
                    health.wound_with(region, right, 1.);
                    count += 1;
                }
                assert_eq!(count, hits, "{region:?} right {right}");
                assert_eq!(health.hits, hits as u8);
                assert_ne!(health.wounds & region.bit(right), 0);
            }
        }
        // Other regions keep their damage.
        for (region, damage) in [
            (Region::Head, 100),
            (Region::Abdomen, 60),
            (Region::Pelvis, 55),
            (Region::Thigh, 40),
            (Region::Shin, 30),
        ] {
            assert_eq!(region.damage(), damage, "{region:?}");
        }
    }
    #[test]
    fn station_headshots_and_reset() {
        let mut map = Range::layout();
        for i in 0..4 {
            let head = station(map.5.stations[i]).transform_point(vec3(0., 1.53, -0.08));
            let hit = shoot(&mut map, Player::default().eye(), head);
            assert_eq!(
                hit.strike.map(|s| s.region),
                Some(Region::Head),
                "station {i} {:?}",
                hit.hit
            );
            assert_eq!(map.2[i].hp, 0);
            assert!(
                shoot(&mut map, Player::default().eye(), head)
                    .strike
                    .is_none()
            );
        }
        map.2 = default();
        assert_eq!(map.2[0].hp, 100);
    }
    #[test]
    fn arm_and_leg_change_dummy_pose_and_hits_accumulate() {
        let mut map = Range::layout();
        let root = station(map.5.stations[0]);
        let origin = root.transform_point(vec3(0., 1.4, -3.));
        for (i, (point, region, hp)) in [
            (vec3(-0.2, 1.29, -0.08), Region::UpperArm, 70),
            (vec3(0.115, 0.64, -0.03), Region::Thigh, 30),
            (vec3(0., 1.10, -0.30), Region::Head, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let result = shoot(&mut map, origin, root.transform_point(point))
                .strike
                .unwrap();
            assert_eq!(
                (result.region, result.remaining, result.count),
                (region, hp, i as u8 + 1)
            );
        }
    }
    #[test]
    fn a_soldier_glassing_is_hit_where_the_binocular_hold_draws_the_arms() {
        let rifle = Player {
            ads: 1.,
            ..default()
        };
        let glassing = Player {
            slot: crate::sim::WeaponSlot::Binoculars,
            ..rifle
        };
        let (rifle_body, glass_body) = (Body::player(&rifle), Body::player(&glassing));
        let (r, g) = (rifle_body.figure, glass_body.figure);
        assert!(r.hold.is_none() && g.hold.is_some());
        for i in 0..2 {
            // Hands at the eyes, elbows dropped below them.
            // The forward grasp is near the objective, so measure from
            // the barrel axis and its ends, not the bridge at the eyecups.
            let grip = g.hands[i] - g.hold.unwrap().pair.translation;
            let axis = vec2([-0.034, 0.034][i], 0.);
            assert!((0.028..0.04).contains(&grip.xy().distance(axis)), "{grip}");
            assert!((-0.122..-0.024).contains(&grip.z), "{grip}");
            if i == 0 {
                assert!(
                    (-0.107..-0.082).contains(&grip.z) && grip.y < -0.02,
                    "{grip}"
                );
            }
            assert!(g.elbows[i].y < g.hands[i].y - 0.15);
            // Not the aimed rifle's forearms.
            let mid = |f: &Figure| f.elbows[i].midpoint(f.hands[i]);
            assert!(mid(&g).distance(mid(&r)) > 0.05);
            let forearm = glass_body
                .root
                .transform_point(on_arms(&g, g.elbows[i].midpoint(g.hands[i])));
            let from_side = glass_body.root.rotation * if i == 0 { Vec3::X } else { Vec3::NEG_X };
            assert_eq!(
                struck_at(&glass_body, forearm, from_side),
                Some((Region::Forearm, i == 1))
            );
        }
        // The support grasp used to reach forward into empty space.
        let old_grasp = rifle_body.root.transform_point(on_arms(&r, r.hands[0]));
        let across = rifle_body.root.rotation * Vec3::X;
        assert_eq!(
            struck_at(&rifle_body, old_grasp, across),
            Some((Region::Forearm, false))
        );
        assert_eq!(struck_at(&glass_body, old_grasp, across), None);
    }

    #[test]
    fn standing_soldiers_keep_their_feet_planted_and_step_round_through_a_turn() {
        let dt = 1. / 30.;
        let mut footing = Footing::default();
        footing.follow(0., 0., dt);
        // A small turn: both feet stay where they stood.
        let (turn, lift) = footing.follow(0.2, 0., dt);
        assert!((turn[0] + 0.2).abs() < 1e-5 && (turn[1] + 0.2).abs() < 1e-5);
        assert_eq!(lift, [0.; 2]);
        // Turning on to the left, the left foot lifts first, then the right.
        let mut lifted = Vec::new();
        let mut yaw = 0.2;
        for _ in 0..60 {
            yaw = (yaw + 0.03_f32).min(0.9);
            let (_, lift) = footing.follow(yaw, 0., dt);
            if let Some(i) = (0..2).find(|&i| lift[i] > 0.02)
                && lifted.last() != Some(&i)
            {
                lifted.push(i);
            }
        }
        assert_eq!(lifted[..2], [0, 1], "left leads, right follows");
        // Once the body is still, the feet face it again.
        let (turn, _) = footing.follow(0.9, 0., dt);
        assert!(turn.iter().all(|t| t.abs() < 0.11), "{turn:?}");
        // Walking resets them under the body.
        assert_eq!(footing.follow(2., 1., dt).0, [0.; 2]);

        // Planting keeps the leg lengths and lands the turned feet.
        let mut figure = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        let rest = figure;
        figure.plant([-0.4, -0.4], [0., 0.05], -1.);
        for i in 0..2 {
            assert!((figure.thighs[i].length - rest.thighs[i].length).abs() < 0.01);
            assert!(
                figure.thighs[i]
                    .end()
                    .distance(figure.shins[i].at.translation)
                    < 1e-4
            );
            assert!((figure.foot_yaw[i] + 0.4).abs() < 1e-6);
        }
        assert!((figure.shins[1].end().y - rest.shins[1].end().y - 0.05).abs() < 1e-4);
        // The pelvis has turned most of the way with the body; the thighs
        // twist in the hips towards the planted feet.
        let lag = figure.pelvis.angle_between(rest.pelvis);
        assert!((0.08..0.12).contains(&lag), "pelvis lags {lag} rad");
    }

    #[test]
    fn turns_load_the_support_before_liftoff_then_settle_between_steps() {
        let rest = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        for direction in [-1., 1.] {
            let mut footing = Footing::default();
            let yaw = direction * 0.6;
            let dt = standard().turn.step_s * 0.1;
            footing.follow(0., 0., dt);
            footing.follow(yaw, 0., dt);
            let mut clear = 0;
            for frame in 1..=24 {
                let (turn, lift) = footing.follow(yaw, 0., dt);
                if frame <= 10 && lift[usize::from(direction < 0.)] > 0.025 {
                    clear += 1;
                }
                let mut pose = rest;
                pose.plant(turn, lift, footing.load());
                let shift = pose.chest.translation - rest.chest.translation;
                if frame == 1 {
                    assert!(lift.iter().all(|&l| l < 1e-3), "{lift:?}");
                    assert!(direction * shift.x > 0.008 && shift.y < 0.);
                }
                if frame == 5 {
                    let support = usize::from(direction > 0.);
                    assert!(lift[1 - support] > 0.03 && direction * shift.x > 0.03);
                    let planted = Quat::from_rotation_y(yaw) * pose.shins[support].end();
                    assert!(planted.distance(rest.shins[support].end()) < 0.006);
                }
                if frame == 24 {
                    assert_eq!(shift, Vec3::ZERO);
                }
            }
            // The stepping sole stays 4 cm up for most of its swing.
            assert!(clear >= 5, "clear for {clear} of 10 frames");
        }
    }

    #[test]
    fn the_pelvis_turns_and_tilts_through_a_walk_like_the_captured_one() {
        use std::f32::consts::PI;
        let walk = vec3(0., 0., -1.06);
        let duty = stance(walk).2;
        let rig = Rig::new(1.75, 0., 0.);
        let hips = |stride: f32| {
            let f = Figure::with_aim(&rig, stride, walk, 1., 0.);
            [f.thighs[0].at.translation, f.thighs[1].at.translation]
        };
        // Into the left heel strike the left hip is ahead (forward is -Z);
        // half a cycle on, the right one.
        let [left, right] = hips(-PI * duty + 0.4 * PI);
        assert!(left.z < right.z - 0.005, "{left} {right}");
        let [left, right] = hips(-PI * duty + 1.4 * PI);
        assert!(right.z < left.z - 0.005, "{left} {right}");
        // Level at the heel strike, the swing hip lower at mid-stance.
        let [left, right] = hips(-PI * duty);
        assert!((right.y - left.y).abs() < 0.005, "{left} {right}");
        let [left, right] = hips(0.);
        assert!(right.y < left.y - 0.006, "{left} {right}");
        // Standing still the pelvis is square.
        let still = Figure::with_aim(&rig, 1., Vec3::ZERO, 1., 0.);
        assert_eq!(still.pelvis, Quat::IDENTITY);
    }

    #[test]
    fn the_drawn_pelvis_turns_with_the_thighs_under_the_jacket() {
        use crate::skeleton::{ROOT, solve};
        use std::f32::consts::TAU;
        let rig = Rig::new(1.75, 0., 0.);
        let heading = |v: Vec3| v.z.atan2(v.x).to_degrees();
        let walk = Vec3::NEG_Z * 1.4;
        let mut turns = vec![];
        for i in 0..120 {
            let f = Figure::new(&rig, i as f32 * TAU / 120., walk, 0.).carrying_rifle();
            let mut drawn = f.drivers();
            (drawn.chest, drawn.pelvis) = (f.jacket(), f.seat());
            let seat = heading(solve(&drawn)[ROOT].rotation * Vec3::X);
            let [left, right] = f.thighs.map(|t| t.at.translation);
            let hips = heading(right - left);
            assert!(
                (seat - hips).abs() < 0.2,
                "{i}: seat {seat} deg, hips {hips} deg"
            );
            turns.push(seat);
        }
        // Perry: the pelvis turns 8-10 deg in all through a walking stride.
        let span = turns.iter().fold(f32::MIN, |a, &b| a.max(b))
            - turns.iter().fold(f32::MAX, |a, &b| a.min(b));
        assert!((7.5..10.).contains(&span), "{span} deg");
    }

    #[test]
    fn soldiers_at_rest_each_stand_their_own_way_and_line_up_when_aiming() {
        let base = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 1., 0.);
        let muzzles: Vec<Vec3> = (0..6)
            .map(|id| {
                let mut f = base;
                f.habit((id % 97) as f32 * 0.618, 1.);
                f.arms.transform_point(RIFLE)
            })
            .collect();
        let spread = muzzles
            .iter()
            .map(|m| m.distance(muzzles[0]))
            .fold(0f32, f32::max);
        // The shoulders stay square over the hips; the carry turns about
        // them (the rank test checks the muzzle heights).
        assert!(spread > 0.05, "rest muzzles all within {spread} m");
        assert!(spread < 0.16, "rest muzzles spread {spread} m");
        let mut aiming = base;
        aiming.habit(3.1, 0.);
        assert_eq!(aiming.arms, base.arms);
        assert_eq!(aiming.chest, base.chest);
        // At ease some rest on the left boot and some on the right, the
        // hips a couple of centimetres over it; aiming, square on both.
        let loads: Vec<f32> = (0..16)
            .map(|id| Figure::rest_load((id % 97) as f32 * 0.618, 1.))
            .collect();
        assert!(
            loads.iter().all(|l| (0.4..=0.75).contains(&l.abs())),
            "{loads:?}"
        );
        let left = loads.iter().filter(|l| **l < 0.).count();
        assert!(
            (4..=12).contains(&left),
            "{left} of 16 on the left: {loads:?}"
        );
        assert_eq!(Figure::rest_load(3.1, 0.), 0.);
        let mut resting = base;
        resting.plant([0.; 2], [0.; 2], 0.5);
        let over = resting.chest.translation.x - base.chest.translation.x;
        assert!(over > 0.015, "hips over the right boot by {over}");
    }

    #[test]
    fn the_head_capsule_stays_upright_with_the_drawn_head_when_the_chest_tips() {
        for height in [1.75, 1.25] {
            let player = Player {
                height,
                ..default()
            };
            let body = Body::player(&player);
            let mut head = None;
            body.visit_volumes(|v| {
                if v.region == Region::Head {
                    head = Some(v);
                }
            });
            let head = head.unwrap();
            let up = (head.b - head.a).normalize();
            let chest_up = body.root.rotation * body.figure.chest.rotation * Vec3::Y;
            // The level-eyed head stands within 15 degrees of vertical and
            // never hangs further forward than the chest leans.
            assert!(up.y > 15f32.to_radians().cos(), "{height}: head axis {up}");
            assert!(
                up.z >= chest_up.z - 1e-4,
                "{height}: {up} vs chest {chest_up}"
            );
        }
    }

    #[test]
    fn crouch_keeps_joint_hits_and_narrows_the_shin_and_sleeves() {
        let body = Body::player(&Player {
            height: 1.25,
            feet: Vec3::ZERO,
            ..default()
        });
        let mut checked = 0;
        body.visit_volumes(|v| {
            match v.region {
                Region::UpperArm if v.right => assert!(v.radius <= 0.074),
                Region::UpperArm => assert!(v.radius <= 0.068),
                Region::Forearm => assert!(v.radius <= 0.055),
                Region::Thigh => assert!((0.083..=0.094).contains(&v.radius)),
                Region::Shin => assert!(v.radius <= 0.062),
                _ => return,
            }
            assert!(body.struck_at(v.b - Vec3::X, Vec3::X, 2.).is_some());
            checked += 1;
        });
        // Two arms, both feet, and two capsules for each shin and thigh.
        assert_eq!(checked, 14);
        // Straight through the gap just outside the firing ankle.
        let ankle = body.figure.shins[1].end();
        assert_eq!(struck_at(&body, ankle - Vec3::X * 0.064, Vec3::Z), None);
        assert_eq!(
            struck_at(&body, ankle - Vec3::X * 0.05, Vec3::Z),
            Some((Region::Shin, true))
        );
    }

    #[test]
    fn a_crouched_calf_volume_sits_behind_the_shin_bone() {
        let body = Body::player(&Player {
            height: 1.25,
            feet: Vec3::ZERO,
            ..default()
        });
        let mut shins = vec![];
        body.visit_volumes(|v| {
            if v.region == Region::Shin && (v.radius - FOOT_RADIUS).abs() > 1e-5 {
                shins.push(v);
            }
        });
        assert_eq!(shins.len(), 4);
        for (i, pair) in [[0, 1], [2, 3]].into_iter().enumerate() {
            let [bone, calf] = pair.map(|k| shins[k]);
            let shin = body.figure.shins[i];
            // Knee and ankle centres stay on the bone.
            assert!(bone.a.distance(shin.at.translation) < 1e-4);
            assert!(bone.b.distance(shin.end()) < 1e-4);
            // The calf is set back 2.5 cm, away from the kneecap's side of
            // the leg, square to the bone.
            let axis = (bone.b - bone.a).normalize();
            let off = calf.a.lerp(calf.b, 0.5) - bone.a.lerp(bone.b, 0.45);
            assert!(
                (off.length() - 0.025).abs() < 1e-3 && off.dot(axis).abs() < 1e-4,
                "{i}: calf set back {off}"
            );
            let knee =
                shin.at.translation - body.figure.thighs[i].at.translation.lerp(shin.end(), 0.5);
            assert!(off.dot(knee) < 0., "{i}: calf {off} toward the knee {knee}");
        }
        // Standing, the calf capsule lies inside the bone's.
        let standing = Body::player(&Player::default());
        let mut shins = vec![];
        standing.visit_volumes(|v| {
            if v.region == Region::Shin && (v.radius - FOOT_RADIUS).abs() > 1e-5 {
                shins.push(v);
            }
        });
        for pair in shins.chunks(2) {
            let mid = pair[1].a.lerp(pair[1].b, 0.5);
            assert!(mid.distance(pair[0].a.lerp(pair[0].b, 0.45)) < 1e-3);
        }
    }

    #[test]
    fn crouched_support_boot_covers_the_instep_and_stops_inside_the_toe_cap() {
        let body = Body::player(&Player {
            height: 1.25,
            feet: Vec3::ZERO,
            ..default()
        });
        let ankle = body.figure.shins[0].end();
        let boot = body.figure.boot(-1.);
        let across = |height, z| {
            let at = ankle + boot * vec3(0., height - ANKLE, z);
            struck_at(&body, at - boot * Vec3::X, boot * Vec3::X)
        };
        let foot = Some((Region::Shin, false));
        assert_eq!(across(0.04, -0.202), foot);
        assert_eq!(across(0.094, -0.054), foot);
        assert_eq!(across(0.04, -0.235), None);
    }

    #[test]
    fn a_shot_across_the_boot_hits_the_foot_from_heel_to_toe() {
        for height in [1.75, 1.25] {
            let body = Body::player(&Player {
                height,
                ..default()
            });
            for (i, side) in [-1f32, 1.].into_iter().enumerate() {
                let ankle = body.figure.shins[i].end();
                let boot = body.figure.boot(side);
                // From outside, across the toe cap, the ball and the heel, 3 cm
                // off the sole.
                for z in [-0.17, -0.1, 0.04] {
                    let at = ankle + boot * vec3(0., 0.03 - ANKLE, z);
                    assert_eq!(
                        struck_at(&body, at + Vec3::X * side, -Vec3::X * side),
                        Some((Region::Shin, side > 0.)),
                        "{height} {side} at {z}"
                    );
                }
            }
        }
    }

    #[test]
    fn world_debug_capsules_match_head_boundary_in_all_stances() {
        for (height, lean, speed) in [
            (1.75, 0., Vec3::ZERO),
            (1.25, 0.3, Vec3::X * 2.),
            (0.68, -0.3, Vec3::NEG_Z * 0.6),
        ] {
            let player = Player {
                feet: vec3(3., 1., -7.),
                yaw: 0.6,
                height,
                lean,
                stride: 1.7,
                speed,
                ..default()
            };
            let body = Body::player(&player);
            let mut volumes = vec![];
            body.visit_volumes(|v| volumes.push(v));
            assert_eq!(volumes.len(), 18);
            let head = volumes.iter().find(|v| v.region == Region::Head).unwrap();
            let axis = (head.b - head.a).normalize();
            let mid = head.a.lerp(head.b, 0.5);
            let mut verified_boundary = false;
            for i in 0..8 {
                let side = Quat::from_axis_angle(axis, i as f32 * std::f32::consts::FRAC_PI_4)
                    * axis.any_orthonormal_vector();
                let ray = axis.cross(side).normalize();
                let results = [-0.002, 0.002].map(|offset| {
                    let origin = mid + side * (head.radius + offset) - ray * 2.;
                    let actual = body.cast(origin, ray, 4.);
                    // Independently raycast the world-space capsules shown by the overlay.
                    let shown = volumes
                        .iter()
                        .filter_map(|v| {
                            let axis = v.b - v.a;
                            let shape = Collider::capsule(v.radius, axis.length());
                            let rot = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
                            shape
                                .cast_ray(v.a.lerp(v.b, 0.5), rot, origin, ray, 4., true)
                                .map(|(distance, _)| (distance, v.region, v.right))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    assert_eq!(actual.map(|h| (h.1, h.2)), shown.map(|h| (h.1, h.2)));
                    if let (Some(a), Some(b)) = (actual, shown) {
                        assert!((a.0 - b.0).abs() < 0.0001);
                    }
                    actual.map(|h| h.1)
                });
                // The front-facing head boundary can be hidden behind another body
                // region in a prone pose; choose an unobstructed view.
                verified_boundary |=
                    results[0] == Some(Region::Head) && results[1] != Some(Region::Head);
            }
            assert!(verified_boundary, "height={height}, lean={lean}");
        }
    }

    #[test]
    fn native_and_converted_cover_intercept_the_same_head_shot() {
        for converted in [false, true] {
            let mut map = Range::default();
            let mut target = Player {
                feet: vec3(0., 0., -10.),
                ..default()
            };
            let eye = vec3(0., 1.54, 0.);
            let rot = Quat::IDENTITY;
            let mut shot = map.shoot(eye, rot, MUZZLE);
            assert_eq!(
                resolve(
                    &mut map,
                    &mut shot,
                    std::iter::once((1, Body::player(&target), &mut target.health))
                ),
                Some(1)
            );
            assert_eq!(shot.strike.unwrap().region, Region::Head);
            target.health = Health::default();
            if converted {
                map.5.collision_trimesh = Some(Collider::trimesh(
                    vec![
                        vec3(-2., 0., -5.),
                        vec3(2., 0., -5.),
                        vec3(-2., 3., -5.),
                        vec3(2., 3., -5.),
                    ],
                    vec![[0, 1, 2], [1, 3, 2]],
                ));
            } else {
                map.block("wall", vec3(0., 1.5, -5.), vec3(4., 3., 0.4), 0);
            }
            let mut shot = map.shoot(eye, rot, MUZZLE);
            assert_eq!(
                resolve(
                    &mut map,
                    &mut shot,
                    std::iter::once((1, Body::player(&target), &mut target.health))
                ),
                None
            );
            assert_eq!(target.health.hp, 100);
            assert!(shot.hit.is_some() && shot.end.z > -6.);
        }
    }

    #[test]
    fn torso_and_limbs_use_separate_volumes() {
        let body = Body::player(&Player::default());
        // From behind, clear of the arms and rifle.
        for (x, y, region) in [
            (0., 1.54, Region::Head),
            (0., 1.23, Region::Chest),
            (0., 1.03, Region::Abdomen),
            (0., 0.87, Region::Pelvis),
            (0.23, 1.22, Region::UpperArm),
            (0.12, 0.64, Region::Thigh),
            (0.14, 0.23, Region::Shin),
        ] {
            assert_eq!(
                body.cast(vec3(x, y, 3.), Vec3::NEG_Z, 5.).map(|h| h.1),
                Some(region)
            );
        }
        assert_eq!(
            // The forearms cross the chest at the low ready.
            body.cast(vec3(0., 1.13, -3.), Vec3::Z, 5.).map(|h| h.1),
            Some(Region::Forearm)
        );
    }
    #[test]
    fn moving_limb_must_meet_the_bullet_at_the_same_instant() {
        let path = Stretch {
            start: Vec3::ZERO,
            ray: Vec3::Z,
            length: 10.,
            energy: 1.,
            at: 0.,
            per_metre: 0.1,
        };
        let arm = |x| DamageVolume {
            region: Region::Forearm,
            right: false,
            a: vec3(x, -0.1, 5.),
            b: vec3(x, 0.1, 5.),
            radius: 0.061,
        };
        // A stance transition changes the radius as well as the endpoints.
        // At the instant of crossing the radius is about 56 mm.
        let folded = DamageVolume {
            radius: 0.051,
            ..arm(0.058)
        };
        assert!(path.contact(arm(0.058), folded, 10.).is_none());
        assert!(path.contact(folded, arm(0.058), 10.).is_none());
        assert!(
            path.contact(
                arm(0.054),
                DamageVolume {
                    radius: 0.051,
                    ..arm(0.054)
                },
                10.
            )
            .is_some()
        );
        // Both frozen endpoints miss. Only the moving arm crosses at 5 m.
        let hit = path.contact(arm(-0.09), arm(0.09), 10.).unwrap();
        assert!((hit - 4.939).abs() < 0.001);
        assert!(path.contact(arm(-0.09), arm(0.09), 4.9).is_none());
        // The arm was there at launch but has left by the time the bullet arrives.
        assert!(path.contact(arm(0.), arm(0.16), 10.).is_none());
        // After piercing cover, this short stretch starts halfway through the tick.
        let late = Stretch {
            start: Vec3::Z * 4.,
            at: 0.5,
            per_metre: 0.2,
            ..path
        };
        assert!(late.contact(arm(-0.14), arm(0.06), 2.).is_some());
        // One end rotates towards the ray while the other stays put.
        let mut bent = arm(0.1);
        bent.b = vec3(-0.1, 0., 5.);
        assert!(path.contact(arm(0.1), bent, 10.).is_some());
    }

    #[test]
    fn closest_body_wins_and_solid_cover_stops_shots() {
        let mut map = Range::layout();
        let mut near = Player {
            feet: vec3(8., 0., -5.),
            ..default()
        };
        let mut far = Player {
            feet: vec3(8., 0., -7.),
            ..default()
        };
        for (z, expected) in [(-2., 100), (-4.18, 0)] {
            let mut shot = map.shoot(vec3(8., 1.2, z), Quat::IDENTITY, MUZZLE);
            let victim = resolve(
                &mut map,
                &mut shot,
                [&mut far, &mut near]
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| (i as u64, Body::player(p), &mut p.health)),
            );
            assert_eq!(victim, (expected < 100).then_some(1));
            assert_eq!(near.health.hp, expected);
            assert_eq!(far.health.hp, 100);
        }
    }

    /// The thin seam between the chest and head volumes must not sink to
    /// where players aim at a moving soldier's chest.
    #[test]
    fn the_torso_keeps_its_height_at_every_gait() {
        let rest = Rig::new(1.75, 0., 0.).chest.translation.y;
        for dir in [Vec3::NEG_Z, Vec3::Z, Vec3::X, vec3(0.6, 0., -0.8)] {
            for speed in [1.3, 3.23, 4.5] {
                for i in 0..32 {
                    let stride = i as f32 * std::f32::consts::TAU / 32.;
                    let rig = Rig::new(1.75, 0., 0.);
                    let figure = Figure::new(&rig, stride, dir * speed, 0.);
                    let drop = rest - figure.chest.translation.y;
                    let most = if dir.z < 0. { 0.068 } else { 0.033 };
                    assert!(
                        (0. ..most).contains(&drop),
                        "{dir} {speed} {stride}: {drop}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_soldier_standing_still_staggers_the_boots_and_bends_the_knees() {
        let rig = Rig::new(1.75, 0., 0.);
        let still = Figure::new(&rig, 0., Vec3::ZERO, 0.);
        let [left, right] = still.shins.map(|s| s.end());
        assert!(
            right.z - left.z > 0.15,
            "support foot ahead: {left} {right}"
        );
        assert!(right.x - left.x > 0.33, "wider stance: {left} {right}");
        for i in 0..2 {
            let reach = still.thighs[i]
                .at
                .translation
                .distance(still.shins[i].end());
            assert!(reach < 0.79, "knees give: {reach}");
        }
        let shoulder = still.arms.transform_point(shoulder(-1.));
        // At the low ready the trunk stands near upright: the shoulders
        // stack 0-4 cm ahead of the hips rather than hanging over the toes.
        let ahead = still.chest.translation.z - shoulder.z;
        assert!((0. ..0.04).contains(&ahead), "shoulder {ahead} m ahead");
        assert!(still.chest.translation.y <= 0.821);
        assert!(still.hands[0].z > (RIFLE + SUPPORT).z + 0.035);
        // The support elbow hangs well under the guard; its clavicle lifts
        // the shoulder a centimetre with the rifle held up.
        assert!(
            still.elbows[0].y < still.hands[0].y - 0.12,
            "{:?} {:?}",
            still.hands,
            still.elbows
        );
        // The stance is gone by walking pace and lying down.
        for (height, speed) in [(1.75, vec3(0., 0., -0.6)), (0.68, Vec3::ZERO)] {
            let rig = Rig::new(height, 0., 0.);
            assert_eq!(ready_stance(speed, rig.prone), 0., "{height} {speed}");
        }
    }

    /// Heel strike and toe-off within the range of the CMU captures
    /// (`scripts/cmu-gait-reference.py`): a walk lands toes up by about 20
    /// degrees and swings the toes down by about 50; a run lands flatter,
    /// about 8 degrees, on a bent knee.
    #[test]
    fn boots_strike_and_toe_off_like_the_captured_walk_and_run() {
        for (speed, strike, toe_off) in [(1.06, -0.3, 0.75), (3.0, -0.12, 0.75)] {
            let v = vec3(0., 0., -speed);
            let pitches: Vec<f32> = (0..64)
                .map(|i| walking_step(i as f32 / 64. * std::f32::consts::TAU, 1., v, 0., 0., 0.).1)
                .collect();
            let (low, high) = pitches
                .iter()
                .fold((f32::MAX, f32::MIN), |(l, h), &p| (l.min(p), h.max(p)));
            assert!(
                low < strike && low > strike - 0.2,
                "{speed} m/s strike {low}"
            );
            assert!(high > toe_off && high < 1.1, "{speed} m/s toe-off {high}");
        }
    }

    #[test]
    fn steps_lengthen_with_speed_at_a_human_cadence() {
        // Speed in m/s, then the steps a second a person takes at it.
        for (speed, slow, fast) in [(1.3, 1.6, 2.1), (3.23, 2.3, 2.9), (4.5, 2.6, 3.1)] {
            let forward = Vec3::NEG_Z * speed;
            let steps = speed * gait_rate(forward, 1.75) / std::f32::consts::PI;
            assert!(
                (slow..fast).contains(&steps),
                "{speed} m/s: {steps} steps/s"
            );
        }
    }

    /// Crouched on the spot the legs take a tactical crouch rather than a
    /// squat: the support boot forward under an upright shin, the firing
    /// boot back on its ball with the knee low, the boots and knees apart.
    #[test]
    fn a_crouch_on_the_spot_staggers_the_boots_and_opens_the_knees() {
        let figure = Figure::new(&Rig::new(1.25, 0., 0.), 0., Vec3::ZERO, 0.);
        let hip = figure.thighs.map(|t| t.at.translation);
        let knee = figure.shins.map(|s| s.at.translation);
        let ankle = figure.shins.map(|s| s.end());
        for limb in figure.thighs.iter().chain(&figure.shins) {
            assert!((limb.length - 0.4).abs() < 1e-3);
        }
        assert!(knee.iter().all(|k| k.y > 0.11), "knees {knee:?}");
        // The rear knee folds well clear of the ground, not hanging just
        // above it as a kneel that never lands.
        assert!((0.37..0.41).contains(&knee[1].y), "rear knee {:?}", knee[1]);
        // The firing boot tucks in under the hip; the support boot leads.
        assert!((-0.05..0.15).contains(&ankle[1].z) && ankle[0].z < -0.24);
        assert!(ankle[1].z - ankle[0].z > 0.26, "boots {ankle:?}");
        // The boots stand wider than the hips and the knees open wider still.
        let width = |p: [Vec3; 2]| p[1].x - p[0].x;
        assert!(width(ankle) > width(hip) + 0.15, "boots {ankle:?}");
        assert!(width(knee) > width(hip) + 0.15, "knees {knee:?}");
        // The support shin stands upright over a flat boot.
        let shin = (knee[0] - ankle[0]).normalize();
        assert!(shin.y > 0.85, "support shin {shin}");
        assert!(
            figure.boots[0].abs() < 0.05,
            "support boot {}",
            figure.boots[0]
        );
        // The firing heel is up on the toe cap and its knee is lower.
        assert!(
            (0.84..0.88).contains(&figure.boots[1]),
            "firing boot {}",
            figure.boots[1]
        );
        let tip = Quat::from_rotation_x(-figure.boots[1]);
        let slope = (knee[1] - ankle[1]).angle_between(Vec3::Y);
        assert!(slope - figure.boots[1] < 20f32.to_radians(), "shin {slope}");
        let toe = ankle[1] + tip * vec3(0., -ANKLE, -CROUCH_TOE);
        let heel = ankle[1] + tip * vec3(0., -ANKLE, HEEL);
        assert!(toe.y.abs() < 0.005, "toe {toe}");
        assert!((0.20..0.23).contains(&heel.y), "heel {heel}");
        assert!(knee[0].y - knee[1].y > 0.045, "knees {knee:?}");
    }

    #[test]
    fn walking_legs_never_stretch_and_boots_roll_without_sliding_or_sinking() {
        use std::f32::consts::{PI, TAU};
        for height in [1.75, 1.25] {
            let rig = Rig::new(height, 0., 0.);
            for (dir, speed) in [
                (Vec3::NEG_Z, 0.7),
                (Vec3::NEG_Z, 1.3),
                (Vec3::NEG_Z, 1.7),
                (Vec3::NEG_Z, 3.23),
                (Vec3::NEG_Z, 4.5),
                (Vec3::Z, 1.7),
                (Vec3::Z, 3.23),
            ] {
                let velocity = dir * speed;
                let rate = gait_rate(velocity, height);
                let mut last: Option<(Vec3, f32)> = None;
                let mut footprint: Option<f32> = None;
                for i in 0..=720 {
                    // The right boot, from the middle of its swing.
                    let phase = i as f32 * TAU / 720.;
                    let figure = Figure::new(&rig, phase, velocity, 0.);
                    let (thigh, shin) = (figure.thighs[1], figure.shins[1]);
                    let (ankle, pitch) = (shin.end(), figure.boots[1]);
                    let what = format!("{height} {velocity} {phase}: {ankle} {pitch}");
                    assert!((thigh.length - 0.4).abs() < 1e-3, "thigh {what}");
                    assert!((shin.length - 0.4).abs() < 1e-3, "shin {what}");
                    assert!(thigh.end().y > 0.11, "knee drags {what}: {}", thigh.end());
                    let tip = Quat::from_rotation_x(-pitch);
                    let ball = ankle + tip * vec3(0., -ANKLE, -BALL);
                    let heel = ankle + tip * vec3(0., -ANKLE, HEEL);
                    assert!(ball.y.min(heel.y) > -0.002, "sinks {what}");
                    if let Some((at, tipped)) = last {
                        assert!(at.distance(ankle) < 0.03, "jumps {what}");
                        assert!((tipped - pitch).abs() < 0.06, "snaps {what}");
                    }
                    last = Some((ankle, pitch));
                    // From mid-stance to toe-off the ball holds its footprint.
                    if phase >= PI && ball.y < 0.000002 {
                        let world = ball.z + dir.z * phase / rate;
                        let print = *footprint.get_or_insert(world);
                        assert!((world - print).abs() < 0.002, "slides {what}");
                    }
                }
            }
        }
    }

    #[test]
    fn sidesteps_keep_boots_apart_and_shift_weight_to_the_planted_side() {
        let rig = Rig::new(1.75, 0., 0.);
        for direction in [Vec3::X, Vec3::NEG_X] {
            for frame in 0..32 {
                let stride = frame as f32 * std::f32::consts::TAU / 32.;
                let pose = Figure::new(&rig, stride, direction * 3., 0.);
                let [left, right] = pose.shins.map(|leg| leg.end());
                assert!(right.x - left.x >= 0.149);
                // Brief transfer between contacts, with at most 15 mm clearance.
                assert!((left.y.min(right.y) - 0.066).abs() < 0.015);
                if (right.y - left.y).abs() > 0.025 {
                    assert!(pose.chest.translation.x * (right.y - left.y) < 0.);
                }
            }
        }
    }

    #[test]
    fn prone_crawl_plants_knees_and_elbows_without_sliding_in_all_directions() {
        let rig = Rig::new(0.68, 0., 0.);
        assert!((rig.prone - 1.).abs() < 1e-5);
        // Test forward (-Z), backward (+Z), left (-X) and right (+X) crawling.
        for dir in [Vec3::NEG_Z, Vec3::Z, Vec3::NEG_X, Vec3::X] {
            let movement = dir * (0.85 / 3.0);
            // Advance 0.08 m within the left knee's planted push window (u in [0.05, 0.25]).
            let d0 = 0.03;
            let d1 = 0.11;
            let s0 = d0 * 4.8;
            let s1 = d1 * 4.8;
            let world_knee_0 = dir * d0 + rig.leg(-1., s0, movement * 3.).0[1];
            let world_knee_1 = dir * d1 + rig.leg(-1., s1, movement * 3.).0[1];
            assert!(
                (world_knee_1 - world_knee_0).dot(dir).abs() < 1e-4,
                "planted knee slid along {dir}: {world_knee_0} -> {world_knee_1}"
            );

            // Right elbow shares the same planted push phase (contralateral to left knee).
            let world_elbow_0 = dir * d0 + crawl_elbow(1., rig.prone, s0, movement);
            let world_elbow_1 = dir * d1 + crawl_elbow(1., rig.prone, s1, movement);
            assert!(
                (world_elbow_1 - world_elbow_0).dot(dir).abs() < 1e-4,
                "planted elbow slid along {dir}: {world_elbow_0} -> {world_elbow_1}"
            );
        }
    }
    #[test]
    fn a_prone_soldier_props_the_chest_on_the_elbows_with_relaxed_legs_and_feet() {
        let prone = crate::sim::PRONE_HEIGHT;
        let body = |pitch| {
            Body::from_pose(
                Vec3::ZERO,
                0.,
                prone,
                0.,
                0.,
                Vec3::ZERO,
                0.,
                1.,
                pitch,
                false,
            )
        };
        let figure = body(0.).figure;
        let arm = |p| figure.arms.transform_point(p);
        // The sternum rises off the ground, the chest well above the hips.
        let up = (figure.chest.rotation * Vec3::Y).y.asin();
        assert!(up > 0.2, "chest lifted {up} rad");
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let (from, elbow) = (arm(figure.shoulders[i]), arm(figure.elbows[i]));
            // Each elbow is down by the ground under a raised shoulder,
            // bent, not reaching out straight.
            assert!(from.y > 0.25, "shoulder {from}");
            assert!(
                (elbow.y - PROPPED_ELBOW).abs() < 0.003 && from.y - elbow.y > 0.20,
                "{elbow}"
            );
            let wrist = crate::skeleton::wrist(side, figure.hands[i], figure.hand_rotations()[i]);
            let reach = figure.shoulders[i].distance(wrist);
            let arm_length = crate::skeleton::UPPER_ARM + crate::skeleton::FOREARM;
            assert!(reach < 0.86 * arm_length, "arm {side} straight");
        }
        // The neck extends so the face comes up over the shoulders to the
        // sights instead of sinking between them.
        let nape = figure.head().transform_point(HEAD_PIVOT).y;
        let shoulders = arm(shoulder(1.)).y;
        assert!(
            nape - shoulders > 0.08,
            "head {nape} under shoulders {shoulders}"
        );
        assert!(figure.hands[0].distance(RIFLE + figure.raise + PRONE_SUPPORT) < 1e-5);
        assert!(figure.hands[1].distance(RIFLE + figure.raise + PALM) < 1e-5);
        // The sights and magazine stand clear of the ground.
        assert!(arm(RIFLE + figure.raise).y > 0.3, "rifle {}", arm(RIFLE));
        assert!(
            arm(RIFLE + figure.raise + MAG).y > 0.2,
            "magazine {}",
            arm(RIFLE + MAG)
        );
        // Aiming low or high, no damage volume goes through the ground.
        for pitch in [-0.8, 0., 0.8] {
            body(pitch).visit_volumes(|v| {
                let low = v.a.y.min(v.b.y) - v.radius;
                assert!(
                    low > -0.005,
                    "{:?} {} at {low} aiming {pitch}",
                    v.region,
                    v.right
                );
            });
        }

        for (i, side) in [-1., 1.].into_iter().enumerate() {
            let (thigh, shin) = (figure.thighs[i], figure.shins[i]);
            let (hip, knee, ankle) = (thigh.at.translation, shin.at.translation, shin.end());
            // Both knees give a little; the firing-side hip turns out and
            // draws its knee up beside the body. The rolled pelvis carries
            // the knee out, so it bends 23 deg, which keeps the hip's turn
            // inside the human range.
            let bend = (knee - hip).angle_between(ankle - knee);
            assert!(bend > 0.08, "leg {side} straight");
            if side > 0. {
                assert!(bend > 0.35 && knee.x - hip.x > 0.2, "firing knee {knee}");
            }
            // The toes turn out and down onto the ground, and the collar
            // stays on the trouser leg: the boot's shaft runs along the shin.
            let boot = prone_boot(side, knee, ankle);
            let toe = boot * Vec3::NEG_Z;
            assert!(toe.x * side > 0.5 && toe.y < -0.05, "toe {toe}");
            let shaft = (boot * Vec3::Y).angle_between(knee - ankle);
            assert!(shaft < 0.15, "collar {shaft} rad off the shin");
            let sole = [-BALL, HEEL]
                .into_iter()
                .flat_map(|z| [-0.045, 0.045].map(|x| (ankle + boot * vec3(x, -ANKLE, z)).y));
            let lowest = sole.fold(f32::INFINITY, f32::min);
            assert!((-0.005..0.02).contains(&lowest), "boot {side} at {lowest}");
        }
    }

    #[test]
    fn prone_crawl_alternates_limbs_clears_ground_and_settles_at_rest() {
        let rig = Rig::new(0.68, 0., 0.);
        let movement = Vec3::NEG_Z * (0.85 / 3.0);
        let rest_left = rig.leg(-1., 1.2, Vec3::ZERO).0;
        let rest_elbow = crawl_elbow(-1., rig.prone, 1.2, Vec3::ZERO);
        // Resting pose is independent of stride and keeps knees/feet above ground.
        assert_eq!(rest_left, rig.leg(-1., 3.7, Vec3::ZERO).0);
        assert_eq!(rest_elbow, crawl_elbow(-1., rig.prone, 3.7, Vec3::ZERO));
        assert!(rest_left[1].y >= 0.08 && rest_left[2].y >= 0.05);

        // Across a full crawl cycle, limbs stay above ground and alternate sides.
        let mut max_left_z = f32::NEG_INFINITY;
        let mut min_left_z = f32::INFINITY;
        for step in 0..40 {
            let stride = step as f32 * 0.15;
            let [_, lk, lf] = rig.leg(-1., stride, movement * 3.).0;
            let [_, rk, rf] = rig.leg(1., stride, movement * 3.).0;
            assert!(lk.y >= 0.08 && lf.y >= 0.05);
            assert!(rk.y >= 0.08 && rf.y >= 0.05);
            max_left_z = max_left_z.max(lk.z);
            min_left_z = min_left_z.min(lk.z);
        }
        assert!(
            max_left_z - min_left_z > 0.18,
            "crawl legs must visibly cycle"
        );
    }

    /// A leg's hip flexion, abduction and turn and its knee bend, degrees,
    /// as the ragdoll's hip measures them: the thigh swung from straight
    /// down the drawn pelvis, then the way the knee bends from straight
    /// back, the foot inward (the hip turned out) negative.
    fn hip_turns(f: &Figure, i: usize) -> [f32; 4] {
        let d = f.drivers();
        let pelvis = d.pelvis * d.chest.rotation;
        let side = [-1., 1.][i];
        let (hip, knee, ankle) = (d.hips[i], d.knees[i], d.ankles[i]);
        let thigh = pelvis.inverse() * (knee - hip).normalize();
        let shin = Quat::from_rotation_arc(Vec3::NEG_Y, thigh).inverse()
            * (pelvis.inverse() * (ankle - knee).normalize());
        [
            (-thigh.z).atan2(-thigh.y),
            (side * thigh.x).clamp(-1., 1.).asin(),
            (side * shin.x).atan2(shin.z),
            shin.angle_between(Vec3::NEG_Y),
        ]
        .map(f32::to_degrees)
    }

    /// Lying still and crawling every way, each thigh keeps its length and
    /// each hip stays in the human range: extension 30 deg to flexion 120,
    /// abduction -25..45 deg and, with the knee bent past 15 deg, the hip
    /// turned out no further than 45 deg (AAOS) or in 40 (the ragdoll's
    /// limit).
    #[test]
    fn a_prone_and_crawling_soldiers_hips_stay_in_the_human_range() {
        let rig = Rig::new(0.68, 0., 0.);
        let mut worst = [[f32::INFINITY, f32::NEG_INFINITY]; 4];
        for dir in [Vec3::ZERO, Vec3::NEG_Z, Vec3::Z, Vec3::NEG_X, Vec3::X] {
            for step in 0..48 {
                let stride = step as f32 * std::f32::consts::TAU / 3. / 48.;
                let f = Figure::new(&rig, stride, dir * 0.85, 0.);
                for i in 0..2 {
                    let at = format!("{dir} stride {stride:.2} leg {i}");
                    let thigh = f.thighs[i].length;
                    assert!((thigh - PRONE_THIGH).abs() < 1e-3, "{at}: thigh {thigh}");
                    let [flex, abd, turn, bend] = hip_turns(&f, i);
                    let turn = if bend > 15. { turn } else { 0. };
                    for (k, v) in [flex, abd, turn, bend].into_iter().enumerate() {
                        worst[k] = [worst[k][0].min(v), worst[k][1].max(v)];
                    }
                }
            }
        }
        let [flex, abd, turn, _] = worst;
        let inside = |[lo, hi]: [f32; 2], min: f32, max: f32| lo >= min && hi <= max;
        assert!(inside(flex, -30., 120.), "hip flexion {flex:?} deg");
        assert!(inside(abd, -25., 45.), "hip abduction {abd:?} deg");
        assert!(inside(turn, -45., 40.), "hip turn {turn:?} deg");
    }

    /// The region a bullet travelling along `dir` strikes when aimed
    /// straight at `point`.
    fn struck_at(body: &Body, point: Vec3, dir: Vec3) -> Option<(Region, bool)> {
        body.cast(point - dir * 3., dir, 6.)
            .map(|(_, region, right)| (region, right))
    }

    /// A point of the drawn figure in the world, for a soldier at the origin
    /// facing -Z.
    fn on_arms(figure: &Figure, point: Vec3) -> Vec3 {
        figure.arms.transform_point(point)
    }

    #[test]
    fn a_crawling_soldiers_reaching_elbow_takes_the_hit() {
        let speed = vec3(0., 0., -1.2);
        let rig = Rig::new(0.68, 0., 0.);
        // The stride that reaches the right elbow farthest forward.
        let stride = (0..64)
            .map(|i| i as f32 * std::f32::consts::TAU / 64.)
            .max_by(|a, b| {
                let z = |s| -crawl_elbow(1., rig.prone, s, speed / 3.).z;
                z(*a).total_cmp(&z(*b))
            })
            .unwrap();
        let figure = Figure::new(&rig, stride, speed, 0.).carrying_rifle();
        let rest = crawl_elbow(1., rig.prone, 0., Vec3::ZERO);
        assert!(
            figure.elbows[1].distance(rest) > 0.04,
            "the elbow must have moved: {} vs {rest}",
            figure.elbows[1]
        );
        let body = Body::from_pose(Vec3::ZERO, 0., 0.68, 0., stride, speed, 0., 0., 0., false);
        let elbow = on_arms(&figure, figure.elbows[1]);
        // Both right arm volumes meet at the drawn elbow.
        body.visit_volumes(|v| match (v.region, v.right) {
            (Region::UpperArm, true) => assert!(v.b.distance(elbow) < 1e-4, "{}", v.b),
            (Region::Forearm, true) => assert!(v.a.distance(elbow) < 1e-4, "{}", v.a),
            _ => {}
        });
        let struck = struck_at(&body, elbow, Vec3::NEG_X);
        assert!(
            matches!(struck, Some((Region::UpperArm | Region::Forearm, true))),
            "{struck:?}"
        );
    }

    #[test]
    fn a_reloading_support_hand_takes_the_hit_where_it_holds_the_magazine() {
        let reloading = Body::from_pose(
            Vec3::ZERO,
            0.,
            1.75,
            0.,
            0.,
            Vec3::ZERO,
            crate::sim::RELOAD_SECONDS / 2.,
            0.,
            0.,
            false,
        );
        let aiming = Body::from_pose(Vec3::ZERO, 0., 1.75, 0., 0., Vec3::ZERO, 0., 0., 0., false);
        let figure = reloading.figure;
        let hand = on_arms(&figure, figure.hands[0]);
        assert!(
            figure.hands[0].distance(RIFLE + SUPPORT) > 0.15,
            "mid-reload the support hand is at the magazine"
        );
        // From the left, the bullet meets the hand that came off the
        // handguard; against the aiming soldier it misses the left arm.
        assert_eq!(
            struck_at(&reloading, hand, Vec3::X),
            Some((Region::Forearm, false))
        );
        assert_ne!(
            struck_at(&aiming, hand, Vec3::X),
            Some((Region::Forearm, false))
        );
    }

    #[test]
    fn run_loads_the_stance_knee_and_transfers_weight_across_the_shoulders() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let run = |phase| Figure::new(&Rig::new(1.75, 0., 0.), phase, Vec3::NEG_Z * 4., 0.);
        let planted = run(0.);
        let flight = run(FRAC_PI_2);
        assert!(flight.chest.translation.y - planted.chest.translation.y > 0.045);
        // The rib cage leans into a run, 6 to 10 degrees (the hip to
        // shoulder line 5-10, `gait_bounds`), without folding over.
        let lean = (planted.chest.rotation * Vec3::Y).z;
        assert!((-0.174..-0.105).contains(&lean), "{lean}");
        assert!(
            planted.thighs[0]
                .at
                .translation
                .distance(planted.shins[0].end())
                < 0.74
        );
        let rib = |phase| run(phase).chest.transform_point(Vec3::Y * 0.44);
        assert!(rib(PI).x - rib(0.).x > 0.08);
        // Each landing jolts the muzzle down 5 to 7 degrees and it is back
        // within a third of the step.
        let muzzle = |phase| (run(phase).arms.rotation * Vec3::NEG_Z).y;
        let step: Vec<f32> = (0..24).map(|i| muzzle(i as f32 * PI / 24.)).collect();
        let (low, high) = step
            .iter()
            .fold((1f32, -1f32), |(a, b), &y| (a.min(y), b.max(y)));
        assert!((0.085..0.125).contains(&(high - low)), "{}", high - low);
        let jolted = step.iter().filter(|&&y| y < high - 0.02).count();
        assert!(jolted <= 8, "{jolted} of 24");
        assert!(muzzle(FRAC_PI_2) - muzzle(0.) > 0.07);
    }

    #[test]
    fn walking_shoulders_turn_against_the_pelvis_and_square_up_on_aim() {
        let rig = Rig::new(1.75, 0., 0.);
        let speed = Vec3::NEG_Z * 1.4;
        let yaw = |q: Quat| (q * Vec3::NEG_Z).xz().perp_dot(Vec2::NEG_Y).asin();
        let (mut widest, mut aimed_widest) = (0f32, 0f32);
        for i in 0..32 {
            let phase = i as f32 * std::f32::consts::TAU / 32.;
            let walk = Figure::new(&rig, phase, speed, 0.);
            let shoulders = yaw(walk.chest.rotation);
            let hips = yaw(walk.pelvis * walk.chest.rotation);
            // Opposite ways whenever either has turned noticeably.
            if shoulders.abs() > 0.01 && hips.abs() > 0.01 {
                assert!(
                    shoulders * hips < 0.,
                    "{phase}: shoulders {shoulders} hips {hips}"
                );
            }
            widest = widest.max(shoulders.abs());
            let aimed = Figure::with_aim(&rig, phase, speed, 0., 1.);
            aimed_widest = aimed_widest.max(yaw(aimed.chest.rotation).abs());
        }
        assert!((0.08..0.11).contains(&widest), "shoulders turn {widest}");
        assert!(aimed_widest < 0.01, "aimed shoulders turn {aimed_widest}");
    }

    #[test]
    fn a_running_elbow_is_thrown_back_at_each_footfall_and_eases_forward() {
        use std::f32::consts::PI;
        let rig = Rig::new(1.75, 0., 0.);
        let speed = Vec3::NEG_Z * 3.5;
        let per_second = gait_rate(speed, 1.75) * 3.5;
        // The firing elbow fore and aft of the hips through one step, every
        // 5 ms.
        let frames = (PI / per_second / 0.005) as usize;
        let along: Vec<f32> = (0..frames)
            .map(|k| {
                let f = Figure::new(&rig, k as f32 * 0.005 * per_second, speed, 0.);
                (f.arms.transform_point(f.elbows[1]) - f.chest.translation).z
            })
            .collect();
        let back = along.iter().copied().fold(f32::MIN, f32::max);
        let forward = along.iter().copied().fold(f32::MAX, f32::min);
        let travel = back - forward;
        assert!((0.03..0.05).contains(&travel), "elbow travels {travel} m");
        // It is thrown back and held there 70-120 ms before it comes forward.
        let held = along.iter().filter(|&&z| z > forward + 0.015).count() as f32 * 0.005;
        assert!(
            (0.07..0.12).contains(&held),
            "the elbow is back for {held} s"
        );
    }

    #[test]
    fn a_running_boot_comes_up_under_the_shin_before_the_knee_passes_the_hip() {
        let rig = Rig::new(1.75, 0., 0.);
        let mut checked = 0;
        for k in 0..64 {
            let f = Figure::new(
                &rig,
                k as f32 / 64. * std::f32::consts::TAU,
                Vec3::NEG_Z * 3.5,
                0.,
            );
            let (hip, knee, ankle) = (
                f.thighs[1].at.translation,
                f.shins[1].at.translation,
                f.shins[1].end(),
            );
            let shin = (ankle - knee).normalize();
            // The shin within 18 deg of level behind the knee, the knee
            // still behind the hip: the boot is no longer pointed, and
            // no further up towards the shin than an ankle bends (at
            // most 20 deg; Novacheck 1998).
            if shin.z > 0.95 && knee.z > hip.z {
                let toes = f.boot(1.) * Vec3::NEG_Z;
                let ankle = 90. - shin.angle_between(toes).to_degrees();
                assert!((-20.5..=10.).contains(&ankle), "ankle {ankle} deg");
                checked += 1;
            }
        }
        assert!(checked >= 3, "{checked}");
    }

    #[test]
    fn running_carry_keeps_shoulders_and_grip_attached_and_settles_on_aim() {
        let rig = Rig::new(1.75, 0., 0.);
        let speed = Vec3::NEG_Z * 4.5;
        let rest = Figure::new(&rig, 0., Vec3::ZERO, 0.);
        let mut dips = Vec::new();
        for i in 0..32 {
            let phase = i as f32 * std::f32::consts::TAU / 32.;
            let run = Figure::new(&rig, phase, speed, 0.);
            let aimed = Figure::with_aim(&rig, phase, speed, 0., 1.);
            assert!(aimed.arms.rotation.abs_diff_eq(Quat::IDENTITY, 1e-5));
            dips.push((run.arms.rotation * Vec3::NEG_Z).y);
            for (j, side) in [-1., 1.].into_iter().enumerate() {
                let pivot = shoulder(side);
                // The shoulders stay put but for the footfall's surge back
                // along the rib cage, at most 2.5 cm.
                let surge =
                    run.chest.rotation.inverse() * (on_arms(&run, pivot) - on_arms(&aimed, pivot));
                assert!(
                    surge.xy().length() < 1e-4 && (-1e-4..0.0251).contains(&surge.z),
                    "{surge}"
                );
                // The skeleton's arm bones keep their lengths through the stride.
                let lengths = |f: &Figure| {
                    let wrist = crate::skeleton::wrist(side, f.hands[j], f.hand_rotations()[j]);
                    vec2(
                        f.shoulders[j].distance(f.elbows[j]),
                        f.elbows[j].distance(wrist),
                    )
                };
                let bones = vec2(crate::skeleton::UPPER_ARM, crate::skeleton::FOREARM);
                assert!(lengths(&run).abs_diff_eq(bones, 1e-4));
                assert!(lengths(&rest).abs_diff_eq(bones, 1e-4));
                assert_eq!(run.hands[j], rest.hands[j]);
            }
        }
        assert!(dips.iter().all(|&y| y < -0.10));
        assert!(dips[8] - dips[0] > 0.05);
    }

    #[test]
    fn an_aiming_soldier_raises_the_rifle_to_the_eye_and_the_arms_follow() {
        let ready = Body::from_pose(Vec3::ZERO, 0., 1.75, 0., 0., Vec3::ZERO, 0., 0., 0., false);
        let aiming = Body::from_pose(Vec3::ZERO, 0., 1.75, 0., 0., Vec3::ZERO, 0., 1., 0., false);
        let (r, a) = (ready.figure, aiming.figure);
        assert_eq!(r.raise, Vec3::ZERO);
        assert_eq!(a.raise, AIM_RAISE);
        let sternum = |f: &Figure| f.chest.transform_point(vec3(0., 0.46, -0.05));
        assert!(sternum(&r).z - sternum(&a).z > 0.044);
        assert!(a.chest.translation.distance(r.chest.translation) < 1e-5);
        // The stock comes up to just under the eye (1.55 m for a standing
        // soldier) and in towards the centre line, under the right eye.
        let eye = 1.75 - 0.2;
        let stock = on_arms(&a, RIFLE + a.raise);
        assert!((eye - 0.12..eye - 0.03).contains(&stock.y), "{stock}");
        assert!(
            stock.x > 0. && stock.x < on_arms(&r, RIFLE).x - 0.05,
            "{stock}"
        );
        // Both hands go with the rifle, but the elbows stay down under it
        // rather than winging up to shoulder height: the support elbow well
        // below the handguard, the firing elbow out past the shoulder.
        for i in 0..2 {
            assert!(a.hands[i].distance(r.hands[i] + AIM_RAISE) < 1e-5);
            assert!(
                a.elbows[i].y < a.hands[i].y - 0.13,
                "elbow {i} {}",
                a.elbows[i]
            );
        }
        assert!(
            a.elbows[0].y < shoulder(-1.).y - 0.1,
            "support elbow {}",
            a.elbows[0]
        );
        assert!(
            a.elbows[1].y < shoulder(1.).y - 0.05,
            "firing elbow {}",
            a.elbows[1]
        );
        assert!(a.elbows[1].x > shoulder(1.).x + 0.08);
        // The damage volumes are built from the same figure: a shot that
        // passes over the forearms at the ready meets them on the sights.
        let grip = on_arms(&a, a.hands[1]);
        let arm = |hit| matches!(hit, Some((Region::Forearm | Region::UpperArm, true)));
        assert!(arm(struck_at(&aiming, grip, Vec3::NEG_X)));
        assert!(!arm(struck_at(&ready, grip, Vec3::NEG_X)));
        // Halfway up, the rifle is partway; prone and mid-reload it stays down.
        let half =
            Body::from_pose(Vec3::ZERO, 0., 1.75, 0., 0., Vec3::ZERO, 0., 0.5, 0., false).figure;
        assert!(half.raise.y > 0. && half.raise.y < AIM_RAISE.y);
        let prone =
            Body::from_pose(Vec3::ZERO, 0., 0.68, 0., 0., Vec3::ZERO, 0., 1., 0., false).figure;
        assert!(prone.raise.y < AIM_RAISE.y * 0.35);
        let reloading = Body::from_pose(
            Vec3::ZERO,
            0.,
            1.75,
            0.,
            0.,
            Vec3::ZERO,
            crate::sim::RELOAD_SECONDS / 2.,
            1.,
            0.,
            false,
        );
        assert_eq!(reloading.figure.raise, Vec3::ZERO);
    }

    #[test]
    fn an_aimed_sweep_settles_the_face_onto_the_stock() {
        // A 40 deg/s sweep with the sights up, the turn rate eased in as
        // the client does.
        let dt = 1. / 30.;
        let rate = 40f32.to_radians();
        let mut footing = Footing::default();
        let (mut yaw, mut spin) = (0., 0f32);
        footing.follow(yaw, 0., dt);
        for frame in 1..=60 {
            let seconds = frame as f32 * dt;
            spin = spin.lerp(rate, 1. - (-dt * 26f32).exp());
            yaw += spin * dt;
            footing.follow(yaw, 0., dt);
            let mut f = Figure::with_aim(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0., 1.);
            f.lead_held(spin, footing.turning());
            let face = f.head().rotation * Vec3::NEG_Z;
            // Turning left the face is ahead of the receiver.
            let over = face
                .xz()
                .angle_to((f.arms.rotation * Vec3::NEG_Z).xz())
                .to_degrees();
            if frame == 2 {
                assert!((9.5..14.5).contains(&over), "finding the scan {over} deg");
            }
            if seconds > 0.66 {
                assert!((2.0..4.0).contains(&over), "{seconds} s: {over} deg");
            }
        }
    }

    #[test]
    fn a_start_and_a_stop_lean_and_settle_like_the_captured_ones() {
        use crate::reference::Reference;
        let reference = Reference::load().unwrap();
        let start = reference.clip("m_walk_start").unwrap();
        let stop = reference.clip("m_walk_stop").unwrap();
        let scalar = |c: &crate::reference::Clip, k: &str| c.scalar(k).unwrap();
        // Rocketbox leans 2 deg past its walking lean setting off and 2.7
        // deg behind where it settles stopping; it settles in 0.83 s.
        let walking = *start.curve("trunk_lean_deg").unwrap().last().unwrap();
        let surge_start = scalar(start, "lean_peak_deg") - walking;
        let surge_stop = scalar(stop, "lean_low_deg") - scalar(stop, "lean_settled_deg");
        let settle = scalar(stop, "lean_settled_s") - scalar(stop, "lean_low_s");
        let rig = Rig::new(1.75, 0., 0.);
        let tilt = |f: &Figure| {
            let up = f.chest.rotation * Vec3::Y;
            (-up.z).atan2(up.y).to_degrees()
        };
        // The sim's 24 m/s2 from a stand to a walk and back, 60 times a
        // second: the lean the surge adds over each pace's own.
        let lean = |from: f32, to: f32| -> Vec<f32> {
            let mut surge = Surge::default();
            surge.follow(Vec3::NEG_Z * from, 1. / 60.);
            let mut pace = from;
            (0..120)
                .map(|_| {
                    pace += (to - pace).clamp(-0.4, 0.4);
                    let velocity = Vec3::NEG_Z * pace;
                    let f = Figure::with_aim(&rig, 0., velocity, 0., 0.);
                    let mut leaned = f;
                    leaned.lean_into(surge.follow(velocity, 1. / 60.));
                    tilt(&leaned) - tilt(&f)
                })
                .collect()
        };
        let peak = |curve: &[f32]| {
            let (i, v) = curve
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                .unwrap();
            (i as f32 / 60., *v)
        };
        let setting_off = lean(0., 1.4);
        let (at, most) = peak(&setting_off);
        assert!(
            (0.75 * surge_start..1.25 * surge_start).contains(&most) && (0.1..0.6).contains(&at),
            "start leans {most} deg at {at} s, Rocketbox {surge_start}"
        );
        let stopping = lean(1.4, 0.);
        let (at, most) = peak(&stopping);
        assert!(
            (1.25 * surge_stop..0.75 * surge_stop).contains(&most) && (0.1..0.6).contains(&at),
            "stop leans {most} deg at {at} s, Rocketbox {surge_stop}"
        );
        // Both settle within Rocketbox's time, to a tenth of the swell.
        for curve in [&setting_off, &stopping] {
            let (at, most) = peak(curve);
            let by = ((at + settle) * 60.) as usize;
            assert!(
                curve[by..].iter().all(|v| v.abs() < 0.1 * most.abs()),
                "{curve:?}"
            );
        }
        // A sprint from a stand leans no further than 4 deg.
        let sprint = peak(&lean(0., 4.5)).1;
        assert!((3.5..4.1).contains(&sprint), "{sprint}");
    }

    #[test]
    fn bracing_leans_into_a_start_and_glances_stay_small() {
        let still = Figure::new(&Rig::new(1.75, 0., 0.), 0., Vec3::ZERO, 0.);
        // Setting off forward (-Z) hard leans the chest forward.
        let mut f = still;
        f.brace(vec3(0., 0., -12.));
        let top = |f: &Figure| f.chest.transform_point(vec3(0., 0.6, 0.));
        let ahead = top(&still).z - top(&f).z;
        assert!(ahead > 0.01 && ahead < 0.03, "{ahead}");
        // The glance is bounded.
        for i in 0..400 {
            let mut f = still;
            f.look_around(i as f32 * 0.25, 0.9, 1.);
            assert!(f.glance.abs() <= 0.16);
        }
        let mut f = still;
        f.look_around(3., 0.9, 0.);
        assert_eq!(f.glance, 0.);
        // Turning left the head looks ahead into the turn, a few degrees on
        // a slow sweep and never far.
        let nose = |f: &Figure| f.head().rotation * Vec3::NEG_Z;
        for (spin, least, most) in [(0.7, 0.13, 0.17), (6., 0.40, 0.46), (-0.7, -0.17, -0.13)] {
            let mut f = still;
            f.lead_held(spin, 0.);
            let turned = nose(&still).cross(nose(&f)).y.asin();
            assert!((least..most).contains(&turned), "{turned} at {spin}");
        }
    }

    #[test]
    fn breathing_moves_the_chest_and_rifle_together_by_under_a_centimetre_and_a_half() {
        for height in [1.75, 0.68] {
            let still = Figure::new(&Rig::new(height, 0., 0.), 0., Vec3::ZERO, 0.);
            let mut furthest: f32 = 0.;
            for i in 0..80 {
                let mut f = still;
                f.breathe(i as f32 * 0.1, 1.3, 1.);
                let hand = |f: &Figure| f.arms.transform_point(f.hands[0]);
                let head = |f: &Figure| f.chest.transform_point(vec3(0., 0.65, 0.));
                // The hands stay where the chest carries the rifle.
                let carried = f.chest.transform_point(
                    still
                        .chest
                        .compute_affine()
                        .inverse()
                        .transform_point3(hand(&still)),
                );
                assert!(carried.distance(hand(&f)) < 2e-3);
                furthest = furthest.max(head(&f).distance(head(&still)));
            }
            assert!(furthest > 2e-3 && furthest < 0.015, "{furthest}");
        }
    }

    #[test]
    fn a_soldier_aiming_up_raises_the_rifle_arms_and_their_hit_volumes() {
        let level = Body::from_pose(Vec3::ZERO, 0., 1.75, 0., 0., Vec3::ZERO, 0., 1., 0., false);
        let up = Body::from_pose(Vec3::ZERO, 0., 1.75, 0., 0., Vec3::ZERO, 0., 1., 0.6, false);
        let hand = |b: &Body| on_arms(&b.figure, b.figure.hands[0]);
        assert!(
            hand(&up).y > hand(&level).y + 0.2,
            "{} vs {}",
            hand(&up),
            hand(&level)
        );
        // The rifle points where the soldier looks.
        let muzzle = |b: &Body| b.figure.arms.rotation * Vec3::NEG_Z;
        assert!((muzzle(&up).y.asin() - 0.6).abs() < 0.01, "{}", muzzle(&up));
        // A bullet from the left meets the raised support forearm.
        let forearm = on_arms(&up.figure, up.figure.elbows[0]).lerp(hand(&up), 0.5);
        let struck = struck_at(&up, forearm, Vec3::X);
        assert!(
            matches!(struck, Some((Region::Forearm, false))),
            "{struck:?}"
        );
    }

    #[test]
    fn a_climbers_raised_arms_take_the_hit() {
        let up = vec3(0., 1., 0.);
        let stride = std::f32::consts::FRAC_PI_2;
        let climbing = Body::from_pose(Vec3::ZERO, 0., 1.75, 0., stride, up, 0., 0., 0., false);
        let standing = Body::from_pose(
            Vec3::ZERO,
            0.,
            1.75,
            0.,
            stride,
            Vec3::ZERO,
            0.,
            0.,
            0.,
            false,
        );
        let figure = climbing.figure;
        let hand = on_arms(&figure, figure.hands[1]);
        let still = on_arms(&standing.figure, standing.figure.hands[1]);
        assert!(
            hand.y > still.y + 0.05 && hand.distance(still) > 0.15,
            "arms reach up for the rung: {hand} vs {still}"
        );
        assert!(matches!(
            struck_at(&climbing, hand, Vec3::NEG_X),
            Some((Region::Forearm | Region::UpperArm, true))
        ));
        // The lifted knee is where the bullet finds the thigh.
        let knee = figure.thighs[1].end();
        let rest = standing.figure.thighs[1].end();
        assert!(knee.distance(rest) > 0.1, "{knee} vs {rest}");
        assert_eq!(
            struck_at(&climbing, knee, Vec3::NEG_X),
            Some((Region::Thigh, true))
        );
    }

    /// The skinned body is posed from the joints the damage volumes are
    /// built from, so in every stance its limbs meet the capsules within a
    /// centimetre and keep their bone lengths.
    #[test]
    fn the_skinned_skeleton_matches_the_damage_volumes_in_every_stance() {
        use crate::skeleton::*;
        let mut checked = 0;
        for height in [1.75, 1.5, 1.25, 1.0, 0.68] {
            for lean in [-1., 0., 1.] {
                for step in 0..12 {
                    let stride = step as f32 * std::f32::consts::TAU / 12.;
                    // Looking down, level and up in turn.
                    let pitch = [-0.6, 0., 0.6][step % 3];
                    for speed in [
                        Vec3::ZERO,
                        vec3(0., 0., -1.5),
                        vec3(0., 0., -4.5),
                        vec3(2., 0., 0.),
                        vec3(0., 0., 2.),
                        vec3(0., 1., 0.),
                    ] {
                        for reload in [0., 0.4, 0.8, 1.2] {
                            for aim in [0., 0.5, 1.] {
                                let f = Figure::with_aim(
                                    &Rig::new(height, lean, 0.).looking(pitch),
                                    stride,
                                    speed,
                                    reload,
                                    aim,
                                );
                                let d = f.drivers();
                                let bones = solve(&d);
                                let at = |b: usize| bones[b].translation;
                                let near = |a: Vec3, b: Vec3, what: &str| {
                                    assert!(
                                        a.distance(b) < 0.01,
                                        "{what}: {a} vs {b} at height {height}, lean {lean}, stride {stride}, speed {speed}, reload {reload}, aim {aim}, pitch {pitch}"
                                    )
                                };
                                for (i, side) in [-1f32, 1.].into_iter().enumerate() {
                                    let (hip, knee, ankle) = if side < 0. {
                                        (UPPERLEG01_L, LOWERLEG01_L, FOOT_L)
                                    } else {
                                        (UPPERLEG01_R, LOWERLEG01_R, FOOT_R)
                                    };
                                    near(at(hip), f.thighs[i].at.translation, "hip");
                                    near(at(knee), f.thighs[i].end(), "knee");
                                    near(at(ankle), f.shins[i].end(), "ankle");
                                    let (sh, el, wr) = if side < 0. {
                                        (UPPERARM01_L, LOWERARM01_L, WRIST_L)
                                    } else {
                                        (UPPERARM01_R, LOWERARM01_R, WRIST_R)
                                    };
                                    near(
                                        at(sh),
                                        f.arms.transform_point(f.shoulders[i]),
                                        "shoulder",
                                    );
                                    near(at(el), f.arms.transform_point(f.elbows[i]), "elbow");
                                    let hand = f.arms.transform_point(f.hands[i]);
                                    near(at(wr), wrist(side, hand, d.hands[i]), "wrist");
                                    assert!((at(sh).distance(at(el)) - UPPER_ARM).abs() < 1e-3);
                                    assert!((at(el).distance(at(wr)) - FOREARM).abs() < 1e-3);
                                }
                                checked += 1;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(checked, 5 * 3 * 12 * 6 * 4 * 3);
    }

    #[test]
    fn a_walk_swings_the_hips_over_the_loaded_boot_under_a_steadier_head() {
        let rig = Rig::new(1.75, 0., 0.);
        let mut widest: f32 = 0.;
        for k in 0..32 {
            let stride = k as f32 / 32. * std::f32::consts::TAU;
            let f = Figure::new(&rig, stride, vec3(0., 0., -1.4), 0.);
            let hips = f.chest.translation.x;
            let head = f.head().transform_point(HEAD_PIVOT).x;
            // The hips lean towards the boot on the ground.
            let planted = if f.shins[0].end().y < f.shins[1].end().y {
                -1.
            } else {
                1.
            };
            if hips.abs() > 0.02 {
                assert_eq!(hips.signum(), planted, "hips {hips} at {stride}");
            }
            assert!(
                head.abs() < 0.6 * hips.abs() + 0.012,
                "head {head}, hips {hips}"
            );
            widest = widest.max(hips.abs());
        }
        assert!(
            (0.02..=0.025).contains(&widest),
            "the hips shift {widest} m"
        );
    }
}
#[cfg(test)]
mod gait_bounds {
    //! Human ranges as tests: every amplitude of a straight stride at walk,
    //! run and crouch speeds, against gait literature and, where a clip
    //! exists, the measured Rocketbox walks in the reference fixture.
    use super::*;
    use crate::reference::Reference;

    /// One stride's amplitudes in the soldier frame: peaks are each way,
    /// ranges peak to peak.
    #[derive(Debug)]
    struct Gait {
        /// The belt's slope between the hip joints, peak.
        pelvis_roll_deg: f32,
        /// The hip centre's sideways travel, peak.
        pelvis_lateral_m: f32,
        /// The hip centre's rise and fall, range.
        pelvis_bob_m: f32,
        /// The rib cage's roll, peak.
        shoulder_roll_deg: f32,
        /// The further elbow's travel fore and aft, range.
        arm_swing_m: f32,
        /// The head's rise and fall, range.
        head_bob_m: f32,
        /// The face's heading off the line of travel, peak.
        head_yaw_deg: f32,
        /// Between the footprint lines of the planted boots.
        step_width_m: f32,
        /// The hip centre to shoulder centre line off vertical, mean.
        trunk_lean_deg: f32,
        /// How far a foot points its toes down past square to its shin,
        /// peak.
        ankle_extended_deg: f32,
        /// How far a foot off the ground turns its toes up towards its
        /// shin past square, peak.
        swing_flexed_deg: f32,
    }

    /// How far a boot points its toes down past square to its shin, in
    /// degrees; negative turned up towards it.
    fn ankle_deg(f: &Figure, side: f32) -> f32 {
        let i = usize::from(side > 0.);
        let shin = f.shins[i].end() - f.shins[i].at.translation;
        90. - shin.angle_between(f.boot(side) * Vec3::NEG_Z).to_degrees()
    }

    fn measure(height: f32, speed: f32) -> Gait {
        measure_rig(Rig::new(height, 0., 0.), speed)
    }

    fn measure_rig(rig: Rig, speed: f32) -> Gait {
        let n = 64;
        let frames: Vec<Figure> = (0..n)
            .map(|k| {
                let stride = k as f32 / n as f32 * std::f32::consts::TAU;
                Figure::with_aim(&rig, stride, Vec3::NEG_Z * speed, 0., 0.)
            })
            .collect();
        let range = |v: &mut dyn Iterator<Item = f32>| {
            let (lo, hi) = v.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            hi - lo
        };
        let peak = |v: &mut dyn Iterator<Item = f32>| v.fold(0f32, |m, x| m.max(x.abs()));
        let hips = |f: &Figure| [f.thighs[0].at.translation, f.thighs[1].at.translation];
        let shoulders = |f: &Figure| f.shoulders.map(|s| f.arms.transform_point(s));
        let slope = |[a, b]: [Vec3; 2]| (b - a).normalize().y.asin().to_degrees();
        let middle = |[a, b]: [Vec3; 2]| (a + b) / 2.;
        let head = |f: &Figure| f.head().transform_point(HEAD_PIVOT);
        // Each boot's line, from the frames it stands on the ground.
        let floor = frames
            .iter()
            .flat_map(|f| f.shins.map(|s| s.end().y))
            .fold(f32::MAX, f32::min);
        let mut track = [(0f32, 0f32); 2];
        for f in &frames {
            for (i, shin) in f.shins.iter().enumerate() {
                if shin.end().y < floor + 0.01 {
                    track[i].0 += shin.end().x;
                    track[i].1 += 1.;
                }
            }
        }
        let line = track.map(|(sum, count)| sum / count);
        Gait {
            pelvis_roll_deg: peak(&mut frames.iter().map(|f| slope(hips(f)))),
            pelvis_lateral_m: peak(&mut frames.iter().map(|f| middle(hips(f)).x)),
            pelvis_bob_m: range(&mut frames.iter().map(|f| middle(hips(f)).y)),
            shoulder_roll_deg: peak(
                &mut frames
                    .iter()
                    .map(|f| (f.chest.rotation * Vec3::X).y.asin().to_degrees()),
            ),
            arm_swing_m: (0..2)
                .map(|i| range(&mut frames.iter().map(|f| f.arms.transform_point(f.elbows[i]).z)))
                .fold(0., f32::max),
            head_bob_m: range(&mut frames.iter().map(|f| head(f).y)),
            head_yaw_deg: peak(&mut frames.iter().map(|f| {
                let nose = f.head().rotation * Vec3::NEG_Z;
                (-nose.x).atan2(-nose.z).to_degrees()
            })),
            step_width_m: line[1] - line[0],
            ankle_extended_deg: peak(
                &mut frames
                    .iter()
                    .flat_map(|f| [-1., 1.].map(|side| ankle_deg(f, side).max(0.))),
            ),
            swing_flexed_deg: peak(&mut frames.iter().flat_map(|f| {
                [-1., 1.].map(|side| {
                    let low = f.soles()[usize::from(side > 0.)]
                        .map(|p| p.y)
                        .into_iter()
                        .fold(f32::MAX, f32::min);
                    if low > floor - ANKLE + 0.005 {
                        ankle_deg(f, side).min(0.)
                    } else {
                        0.
                    }
                })
            })),
            trunk_lean_deg: frames
                .iter()
                .map(|f| {
                    let up = middle(shoulders(f)) - middle(hips(f));
                    (-up.z).atan2(up.y).to_degrees()
                })
                .sum::<f32>()
                / n as f32,
        }
    }

    /// A soldier at ease, every idle profile at a dozen moments, the way the
    /// client draws them: their loaded boot, breath, habit and glances.
    fn at_ease(mut check: impl FnMut(&str, &Figure)) {
        let rig = Rig::new(1.75, 0., 0.);
        for id in 0u64..97 {
            let phase = id as f32 * PHASE_STEP;
            for k in 0..12 {
                let seconds = k as f32 * 1.37;
                let mut f = Figure::with_aim(&rig, 0., Vec3::ZERO, 0., 0.);
                f.plant([0.; 2], [0.; 2], Figure::rest_load(phase, 1.));
                f.breathe(seconds, phase, 0.);
                f.habit(phase, 1.);
                f.look_around(seconds, phase, 1.);
                check(&format!("soldier {id} at {seconds:.2} s"), &f);
            }
        }
    }

    /// At ease the head is level and stacked over the shoulders. The
    /// Frankfort plane, ear canal (porion) to lower orbit rim (orbitale) in
    /// the scanned faces, lies within 5 deg of horizontal looking at eye
    /// height; the craniovertebral angle, C7 to the ear canal above
    /// horizontal, stays over the 50 deg forward-head threshold (Yip et al.
    /// 2008); and the hip-to-neck line stands within Rocketbox's idles
    /// (m_idle_neutral_01 and _06: -1.8 to +6.2 deg).
    #[test]
    fn at_ease_the_head_is_level_and_stacked_over_the_shoulders() {
        let porion = vec3(0., 0.637, -0.038);
        // face1 and the veteran's orbit rims differ by 4 mm in depth.
        let orbitales = [vec3(0., 0.634, -0.111), vec3(0., 0.634, -0.115)];
        at_ease(|at, f| {
            let head = f.head();
            let ear = head.transform_point(porion);
            for orbitale in orbitales.map(|o| head.transform_point(o)) {
                let run = (ear - orbitale).with_y(0.).length();
                let pitch = (orbitale.y - ear.y).atan2(run).to_degrees();
                within("frankfort pitch deg", at, pitch, -5.0..=5.0);
            }
            let c7 = f.chest.transform_point(NECK_BASE);
            let ahead = c7.z - ear.z;
            let cva = (ear.y - c7.y).atan2(ahead).to_degrees();
            within("craniovertebral angle deg", at, cva, 50.0..=90.0);
            let hips = f.chest.translation;
            let lean = (hips.z - c7.z).atan2(c7.y - hips.y).to_degrees();
            within("trunk lean deg", at, lean, -2.0..=6.0);
        });
    }

    /// Shouldering the rifle the trunk leans over the toes, standing or
    /// stepping any way: the hip to neck line 14-18 deg forward (combat
    /// marksmanship's aggressive stance, 10-15 deg, and further standing
    /// still; a target shooter's sway back leans behind vertical), the
    /// neck over or ahead of the balls of the
    /// feet and the nose ahead of them. At the low ready walking it leans
    /// 5-11 deg (Rocketbox walks lean 3-12).
    #[test]
    fn shouldering_the_rifle_leans_the_trunk_over_the_toes_whichever_way_he_steps() {
        let rig = Rig::new(1.75, 0., 0.);
        let lean = |f: &Figure| {
            let hips = f.chest.translation;
            let c7 = f.chest.transform_point(NECK_BASE);
            (hips.z - c7.z).atan2(c7.y - hips.y).to_degrees()
        };
        let balls = |f: &Figure| (f.soles()[0][1].z + f.soles()[1][1].z) / 2.;
        for (what, v) in [
            ("standing", Vec3::ZERO),
            ("creeping", vec3(0., 0., -0.4)),
            ("walking", vec3(0., 0., -1.4)),
            ("stepping aside", vec3(1.4, 0., 0.)),
            ("backing", vec3(0., 0., 1.4)),
            ("diagonal", vec3(-1., 0., -1.)),
        ] {
            for k in 0..16 {
                let stride = k as f32 / 16. * std::f32::consts::TAU;
                let at = format!("aiming {what} at stride {stride:.2}");
                let f = Figure::with_aim(&rig, stride, v, 0., 1.);
                within("trunk lean deg", &at, lean(&f), 14.0..=18.5);
                let c7 = f.chest.transform_point(NECK_BASE).z - balls(&f);
                within("neck behind the balls m", &at, c7, -0.2..=0.03);
                let nose = f.head().transform_point(vec3(0., 0.62, -0.125)).z - balls(&f);
                within("nose behind the balls m", &at, nose, -0.3..=-0.05);
                if v.length() > 1. {
                    let low = Figure::with_aim(&rig, stride, v, 0., 0.);
                    within("low ready lean deg", &at, lean(&low), 5.0..=11.5);
                }
            }
        }
    }

    /// Uneven ground a soldier stands or walks on, in their frame and
    /// rooted as the game roots them: their feet are where the bottom of
    /// the player capsule's sphere, `PLAYER_RADIUS` round, rests on it.
    enum Ground {
        /// Rising `deg` towards `toward` (level).
        Slope { deg: f32, toward: Vec3 },
        /// Stairs rising `rise` every `tread` along `toward` (level), the
        /// soldier `along` a tread past a nosing.
        Stairs {
            rise: f32,
            tread: f32,
            toward: Vec3,
            along: f32,
        },
    }
    impl Ground {
        /// The ground's height and normal under `p`, before rooting.
        fn surface(&self, p: Vec3) -> (f32, Vec3) {
            match *self {
                Ground::Slope { deg, toward } => {
                    let tan = deg.to_radians().tan();
                    (tan * p.dot(toward), (Vec3::Y - toward * tan).normalize())
                }
                Ground::Stairs {
                    rise,
                    tread,
                    toward,
                    along,
                } => (rise * ((p.dot(toward) + along) / tread).floor(), Vec3::Y),
            }
        }
        /// How high above the ground under them the soldier's feet rest.
        fn feet(&self) -> f32 {
            let r = crate::sim::PLAYER_RADIUS;
            (-100..=100)
                .flat_map(|x| (-100..=100).map(move |z| vec3(x as f32, 0., z as f32) * (r / 100.)))
                .filter(|q| q.length() <= r)
                .map(|q| self.surface(q).0 - r + (r * r - q.length_squared()).sqrt())
                .fold(f32::MIN, f32::max)
        }
        fn at(&self, p: Vec3, feet: f32) -> (f32, Vec3) {
            let (height, normal) = self.surface(p);
            (height - feet, normal)
        }
        fn stand(&self, f: &mut Figure, feet: f32) {
            let ground = f.soles().map(|sole| {
                sole.map(|p| {
                    let (height, normal) = self.at(p, feet);
                    (p.with_y(height), normal)
                })
            });
            f.stand_on(ground);
        }
    }

    /// 2.8: on slopes up to 30 deg and 18 cm stairs, walking and jogging,
    /// no boot is buried in the ground and the drawn hips drop no more than
    /// `MAX_HIP_DROP`. A boot on its ball tips up from the ground under it
    /// no further than its sole bends (`MAX_TOE_ROLL`), so the toe box lies
    /// on a rising slope. No walking knee bends past 100 deg on a slope; on
    /// stairs, and jogging, a swinging boot bends it to at most 120 deg,
    /// inside the knee's active range but past a level walk's. Up to 20 deg every planted boot stands on
    /// its slope too, the whole sole standing still and at least the ball
    /// walking. Steeper and on stairs a boot the capped hips cannot bring
    /// down stays short: the test prints how far, for a stair gait.
    #[test]
    fn on_slopes_and_stairs_the_boots_meet_the_ground() {
        let slopes = [5f32, 10., 15., 20., 30.].into_iter().flat_map(|deg| {
            [Vec3::NEG_Z, Vec3::Z, Vec3::X].map(|toward| {
                (
                    format!("{deg} deg to {toward}"),
                    Ground::Slope { deg, toward },
                )
            })
        });
        let stairs = [Vec3::NEG_Z, Vec3::Z].into_iter().flat_map(|toward| {
            [0.02f32, 0.09, 0.16, 0.23].map(|along| {
                let ground = Ground::Stairs {
                    rise: 0.18,
                    tread: 0.28,
                    toward,
                    along,
                };
                (
                    format!("stairs to {toward} {along} m past a nosing"),
                    ground,
                )
            })
        });
        let rig = Rig::new(1.75, 0., 0.);
        let mut worst = std::collections::BTreeMap::<String, [f32; 2]>::new();
        for (name, ground) in slopes.chain(stairs) {
            let feet = ground.feet();
            let slope = matches!(ground, Ground::Slope { .. });
            let reached = matches!(ground, Ground::Slope { deg, .. } if deg <= 20.);
            for (pace, frames) in [(0f32, 1), (1.4, 48), (2.0, 48)] {
                let speed = Vec3::NEG_Z * pace;
                for k in 0..frames {
                    let stride = k as f32 / frames as f32 * std::f32::consts::TAU;
                    let flat = Figure::new(&rig, stride, speed, 0.);
                    let mut f = flat;
                    ground.stand(&mut f, feet);
                    let at = format!("{name} at {pace} m/s, stride {stride:.2}");
                    let top = worst.entry(format!("{name} at {pace} m/s")).or_default();
                    for i in 0..2 {
                        let gap = f.soles()[i].map(|p| p.y - ground.at(p, feet).0);
                        let planted =
                            flat.shins[i].end().y < ANKLE + 0.002 && flat.boots[i].abs() < 0.02;
                        let low = gap[0].min(gap[1]);
                        if planted {
                            top[1] = top[1].max(low);
                        }
                        if planted && reached && pace == 0. {
                            for g in gap {
                                within("planted sole to ground m", &at, g, -0.01..=0.01);
                            }
                        } else if planted && reached {
                            within("planted sole to ground m", &at, low, -0.01..=0.01);
                        }
                        within("sole above ground m", &at, gap[0].min(gap[1]), -0.01..=1.);
                        // A boot on its ball bends its sole no further than
                        // it takes, so its toe box lies on the ground ahead.
                        if gap[1] < 0.01 {
                            let n = ground.at(f.soles()[i][1], feet).1;
                            let roll = f.toe_roll([-1., 1.][i], n);
                            within("toe roll rad", &at, roll, -1.0..=MAX_TOE_ROLL + 1e-3);
                        }
                        let bend = 180.
                            - (f.thighs[i].at.translation - f.shins[i].at.translation)
                                .angle_between(f.shins[i].end() - f.shins[i].at.translation)
                                .to_degrees();
                        // A jog's swing knee folds 90-110 deg on the level
                        // (Novacheck 1998), more up a slope.
                        let most = if slope && pace < 1.8 { 100. } else { 120. };
                        within("knee bend deg", &at, bend, 0.0..=most);
                    }
                    let drop = flat.chest.translation.y - f.chest.translation.y;
                    top[0] = top[0].max(drop);
                    within("hip drop m", &at, drop, 0.0..=MAX_HIP_DROP + 1e-5);
                }
            }
        }
        for (at, [drop, short]) in worst {
            eprintln!(
                "{at}: hips {:.1} cm down, planted boot {:.1} cm short",
                drop * 100.,
                short * 100.
            );
        }
    }

    fn within(what: &str, at: &str, value: f32, range: std::ops::RangeInclusive<f32>) {
        assert!(
            range.contains(&value),
            "{at}: {what} {value:.4} outside the human {range:?}"
        );
    }

    /// Every gait: the head holds its heading (Pozzo et al. 1990: a degree
    /// or two), the boots keep 8-12 cm footprint lines (to the half
    /// millimetre: 11.6 cm boots pass no closer) and the rib cage
    /// and elbows carry the rifle without flailing.
    fn everywhere(at: &str, g: &Gait) {
        within("head yaw deg", at, g.head_yaw_deg, 0.0..=2.5);
        within("step width m", at, g.step_width_m, 0.08..=0.1205);
        within("pelvis lateral m", at, g.pelvis_lateral_m, 0.0..=0.025);
        within("pelvis roll deg", at, g.pelvis_roll_deg, 0.0..=4.0);
        within("shoulder roll deg", at, g.shoulder_roll_deg, 0.0..=4.0);
        within("arm swing m", at, g.arm_swing_m, 0.03..=0.10);
    }

    /// A soldier at rest stands tall, as a military man at ease: from the
    /// side the ear is over the shoulder and the shoulder over the hip
    /// (the plumb line, each within 3 cm), the shoulders are not rolled
    /// forward of their rest skin by more than a centimetre, and the neck
    /// is near upright, a craniovertebral angle of 50-58 deg (forward head
    /// posture is under 48-50). The ear is where the head meshes' ears are;
    /// C7 is the back of the neck mesh at the neck's base, 5 cm behind it.
    /// Every soldier of a rank of sixteen, breathing, over half a minute.
    #[test]
    fn soldiers_at_rest_stand_tall_with_the_ear_over_the_shoulder() {
        use crate::skeleton::{BONES, UPPERARM01_L, UPPERARM01_R, UPPERLEG01_L, UPPERLEG01_R};
        let ear = vec3(0., 0.64, -0.03);
        let c7 = NECK_BASE + vec3(0., 0., 0.05);
        let rest_shoulder = BONES[UPPERARM01_L].head.z;
        let rig = Rig::new(1.75, 0., 0.);
        for id in 0..16u32 {
            let phase = (id % 97) as f32 * 0.618;
            for second in 0..30 {
                let mut f = Figure::with_aim(&rig, 0., Vec3::ZERO, 0., 0.);
                f.plant([0.; 2], [0.; 2], Figure::rest_load(phase, 1.));
                f.breathe(second as f32, phase, 0.);
                f.habit(phase, 1.);
                let at = format!("soldier {id} at {second} s");
                let bones = crate::skeleton::solve(&f.drivers());
                let shoulders = [UPPERARM01_L, UPPERARM01_R].map(|b| bones[b].translation);
                let hips = [UPPERLEG01_L, UPPERLEG01_R].map(|b| bones[b].translation);
                let ear = f.head().transform_point(ear);
                let c7 = f.chest.transform_point(c7);
                // Forward is -z: how far each stands ahead of the next down.
                let shoulder = (shoulders[0] + shoulders[1]) / 2.;
                let hip = (hips[0] + hips[1]) / 2.;
                within(
                    "ear ahead of shoulder m",
                    &at,
                    shoulder.z - ear.z,
                    -0.03..=0.03,
                );
                within(
                    "shoulder ahead of hip m",
                    &at,
                    hip.z - shoulder.z,
                    -0.03..=0.03,
                );
                let cva = (ear.y - c7.y).atan2(c7.z - ear.z).to_degrees();
                within("craniovertebral deg", &at, cva, 50.0..=58.0);
                for s in shoulders {
                    let local = f.chest.to_matrix().inverse().transform_point3(s);
                    let forward = rest_shoulder - local.z;
                    within("shoulder protraction m", &at, forward, -0.02..=0.01);
                }
            }
        }
    }

    /// Upright, a foot off the ground turns no further than the ankle's
    /// human range to its shin: `SWING_PLANTAR` and `SWING_DORSI`.
    fn upright_ankles(at: &str, g: &Gait) {
        within("ankle extended deg", at, g.ankle_extended_deg, 0.0..=30.0);
        within("swing ankle flexed deg", at, g.swing_flexed_deg, 0.0..=20.5);
    }

    #[test]
    fn a_walk_stays_in_the_human_ranges_and_the_captured_walks() {
        let reference = Reference::load().unwrap();
        let walks: Vec<_> = reference.of_kind("walk").collect();
        assert!(walks.len() >= 2);
        for speed in [1.0f32, 1.4] {
            let at = format!("walk {speed} m/s");
            let g = measure(1.75, speed);
            everywhere(&at, &g);
            upright_ankles(&at, &g);
            // The Rocketbox walk nearest in pace sets the roll and the bob,
            // within a quarter either way.
            let clip = walks
                .iter()
                .min_by(|a, b| {
                    let off = |c: &&&crate::reference::Clip| {
                        (c.scalar("speed_m_s").unwrap() - speed).abs()
                    };
                    off(a).total_cmp(&off(b))
                })
                .unwrap();
            let roll = clip.scalar("pelvis_roll_range_deg").unwrap();
            within(
                "pelvis roll range deg",
                &at,
                2. * g.pelvis_roll_deg,
                0.75 * roll..=1.25 * roll,
            );
            let bob = clip.scalar("pelvis_bob_m").unwrap();
            within("pelvis bob m", &at, g.pelvis_bob_m, 0.75 * bob..=1.25 * bob);
            // The head rides the hips up and down (4-5 cm at 1.4 m/s).
            within("head bob m", &at, g.head_bob_m, 0.8 * g.pelvis_bob_m..=0.05);
            within("trunk lean deg", &at, g.trunk_lean_deg, 3.0..=12.0);
        }
        // Perry: pelvic obliquity 3-4 deg and 2-2.5 cm of lateral travel
        // each way at 1.3-1.5 m/s; the centre of mass rises 4-5 cm.
        let g = measure(1.75, 1.4);
        within(
            "pelvis roll deg",
            "walk 1.4 m/s",
            g.pelvis_roll_deg,
            3.0..=4.0,
        );
        within(
            "pelvis lateral m",
            "walk 1.4 m/s",
            g.pelvis_lateral_m,
            0.02..=0.025,
        );
        within("pelvis bob m", "walk 1.4 m/s", g.pelvis_bob_m, 0.035..=0.05);
    }

    /// Between the walk and the jog (1.5-2.7 m/s) the walk's mid-stance hip
    /// drop fades out as the jog's belt tilt fades in. Sampled every 0.1
    /// m/s from 1.4 to 2.8, they never stack past the human 4 deg of
    /// obliquity or 2.5 cm of sideways travel (Perry). The hips rise and
    /// fall further the faster the soldier goes, with no lull where the
    /// walk hands over to the jog (Perry: 4 cm walking; Novacheck: 6-7 cm
    /// jogging), and the ankles stay in range throughout.
    #[test]
    fn the_walk_to_jog_blend_never_stacks_the_hip_sway() {
        let mut slower = measure(1.75, 1.4).pelvis_bob_m;
        for tenth in 14..=28 {
            let speed = tenth as f32 / 10.;
            let at = format!("{speed} m/s");
            let g = measure(1.75, speed);
            upright_ankles(&at, &g);
            within("pelvis roll deg", &at, g.pelvis_roll_deg, 0.0..=4.0);
            within("pelvis lateral m", &at, g.pelvis_lateral_m, 0.0..=0.025);
            within("pelvis bob m", &at, g.pelvis_bob_m, slower - 5e-4..=0.07);
            slower = g.pelvis_bob_m;
        }
    }

    #[test]
    fn a_run_stays_in_the_human_ranges() {
        // The jog every soldier moves at (`WALK_PACE`) and the sprint: the trunk leans
        // 5-10 deg into it and the hips rise and fall 5-10 cm.
        for speed in [3.23f32, 4.5] {
            let at = format!("run {speed} m/s");
            let g = measure(1.75, speed);
            everywhere(&at, &g);
            upright_ankles(&at, &g);
            within("trunk lean deg", &at, g.trunk_lean_deg, 5.0..=10.0);
            within("pelvis bob m", &at, g.pelvis_bob_m, 0.05..=0.10);
            within("head bob m", &at, g.head_bob_m, 0.05..=0.10);
        }
    }

    #[test]
    fn a_crouched_walk_stays_in_the_human_ranges() {
        // Bent knees damp the swing: less roll and bob than upright.
        for speed in [1.0f32, 1.7] {
            let at = format!("crouch {speed} m/s");
            let g = measure(1.25, speed);
            everywhere(&at, &g);
            let upright = measure(1.75, 1.4);
            within(
                "pelvis roll deg",
                &at,
                g.pelvis_roll_deg,
                0.0..=upright.pelvis_roll_deg,
            );
            within(
                "pelvis bob m",
                &at,
                g.pelvis_bob_m,
                0.01..=upright.pelvis_bob_m,
            );
        }
    }

    /// One gait cycle of a boot's contact, sampled finely: seconds each boot
    /// is on the ground, seconds both are, how far ahead of the planted boot
    /// each lands, and the fastest a heel or ball on the ground slides.
    struct Contact {
        stance_s: [f32; 2],
        double_s: f32,
        step_m: [f32; 2],
        slide_m_s: f32,
    }

    fn contact(limp: Limp, pace: f32) -> Contact {
        use std::f32::consts::TAU;
        let speed = Vec3::NEG_Z * pace;
        let rate = gait_rate(speed, 1.75);
        let rig = Rig::new(1.75, 0., 0.).limping(limp);
        let n = 1440;
        let dt = TAU / n as f32 / rate / pace;
        // Heel then ball of each boot on the ground, travel taken out.
        let soles = |k: f32| {
            let phase = k / n as f32 * TAU;
            let f = Figure::new(&rig, phase, speed, 0.);
            let travel = Vec3::NEG_Z * (phase / rate);
            [0, 1].map(|i| {
                let (ankle, boot) = (f.shins[i].end(), f.boot([-1., 1.][i]));
                [vec3(0., -ANKLE, HEEL), BOOT_BALL].map(|p| ankle + boot * p - travel)
            })
        };
        let down = |sole: [Vec3; 2]| sole[0].y.min(sole[1].y) < 0.01;
        let (mut stance, mut double, mut step, mut slide) = ([0.; 2], 0., [0.; 2], 0f32);
        let mut last = soles(-1.);
        for k in 0..n {
            let now = soles(k as f32);
            for i in 0..2 {
                if down(now[i]) {
                    stance[i] += dt;
                    if !down(last[i]) {
                        // Landing: how far ahead of the other boot.
                        step[i] = now[1 - i][0].z - now[i][0].z;
                    }
                }
                for p in 0..2 {
                    if now[i][p].y < 0.002 && last[i][p].y < 0.002 {
                        slide = slide.max(now[i][p].distance(last[i][p]) / dt);
                    }
                }
            }
            if down(now[0]) && down(now[1]) {
                double += dt;
            }
            last = now;
        }
        Contact {
            stance_s: stance,
            double_s: double,
            step_m: step,
            slide_m_s: slide,
        }
    }

    #[test]
    fn a_limp_shortens_the_hurt_stance_like_an_antalgic_gait() {
        // Antalgic gait: the hurt leg's stance 10-20% shorter than the
        // sound leg's, the sound step shorter, at the paces a leg wound
        // leaves (pace 0.75 and 0.55 of the 3.23 m/s jog) and walking.
        for pace in [1.0f32, 1.4, 1.78, 2.42] {
            let even = contact(Limp::None, pace);
            let ratio = even.stance_s[0] / even.stance_s[1];
            assert!((ratio - 1.).abs() < 0.01, "{pace} m/s unhurt: {ratio}");
            for (limp, hurt) in [(Limp::Left, 0), (Limp::Right, 1)] {
                let c = contact(limp, pace);
                let at = format!("{pace} m/s {limp:?}");
                let shorter = 1. - c.stance_s[hurt] / c.stance_s[1 - hurt];
                within("hurt stance shorter by", &at, shorter, 0.10..=0.20);
                // The sound boot lands closer ahead of the hurt one.
                assert!(
                    c.step_m[1 - hurt] < c.step_m[hurt] - 0.02,
                    "{at}: steps {:?}",
                    c.step_m
                );
                // A walk keeps both boots down between steps; a jog has
                // no double support to keep.
                assert!(
                    (c.double_s - even.double_s).abs() <= 0.02 + 0.15 * even.double_s,
                    "{at}: double support {} s, unhurt {} s",
                    c.double_s,
                    even.double_s
                );
                // Planted boots move with the ground as before.
                assert!(
                    c.slide_m_s <= even.slide_m_s * 1.1 + 0.02,
                    "{at}: slides {} m/s, unhurt {} m/s",
                    c.slide_m_s,
                    even.slide_m_s
                );
            }
        }
    }

    #[test]
    fn a_limp_stays_in_the_human_ranges() {
        for limp in [Limp::Left, Limp::Right] {
            for speed in [1.4f32, 1.78, 2.42] {
                let at = format!("{limp:?} limp {speed} m/s");
                let g = measure_rig(Rig::new(1.75, 0., 0.).limping(limp), speed);
                everywhere(&at, &g);
                let even = measure(1.75, speed);
                within("pelvis bob m", &at, g.pelvis_bob_m, 0.01..=0.10);
                within(
                    "trunk lean deg",
                    &at,
                    g.trunk_lean_deg,
                    even.trunk_lean_deg - 1.0..=even.trunk_lean_deg + 1.0,
                );
            }
        }
    }
}

#[cfg(test)]
mod foot_lock {
    use super::*;
    use crate::sim::WALK_PACE;

    /// What a drive measured.
    #[derive(Debug, Default)]
    struct Drive {
        /// The furthest a heel or ball slid in one stay on the ground, m.
        slide: f32,
        /// The most a drawn ankle stood from the hit volumes' ankle, m.
        off: f32,
        /// The deepest a heel or ball went into the ground, m.
        sunk: f32,
        /// The most a drawn leg reached, as a share of its length.
        reach: f32,
        /// How long a drawn ankle stood over 5 cm from the hit volumes', s.
        long: f32,
        /// How far the drawn ankles stand from them at the end, m.
        end: f32,
        /// How far the drawn hips sit below the hit volumes' each measured
        /// frame, m.
        sinks: Vec<f32>,
        /// The furthest a heel or ball moved over the ground in one frame
        /// within 1 cm of it, m: a boot sliding on the ground.
        scuff: f32,
    }

    /// Drives a soldier on level ground through `plan`, legs of
    /// `(seconds, pace m/s, turn deg/s, sights up)`, as the server moves
    /// them, and draws them as the client does, held by the foot lock or
    /// not.
    fn drive(plan: &[(f32, f32, f32, bool, bool)], held: bool) -> Drive {
        drive_at(plan, held, 60.)
    }

    /// [`drive`] at `fps` frames a second.
    fn drive_at(plan: &[(f32, f32, f32, bool, bool)], held: bool, fps: f32) -> Drive {
        let dt = 1. / fps;
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(80., 1., 80.), 0);
        let mut p = Player {
            height: crate::sim::STAND_HEIGHT,
            ..default()
        };
        for _ in 0..8 {
            p.walk(&map, Vec2::ZERO, false, dt);
        }
        let mut footing = Footing::default();
        let mut out = Drive::default();
        let mut grounded: [[Option<(Vec3, f32)>; 2]; 2] = default();
        let mut low: [[Option<Vec3>; 2]; 2] = default();
        for &(seconds, pace, turn, sights, measured) in plan {
            for _ in 0..(seconds / dt).round() as usize {
                p.yaw += turn.to_radians() * dt;
                p.ads = f32::from(sights);
                p.walk(&map, vec2(0., -(pace / WALK_PACE).min(1.)), false, dt);
                let root =
                    Transform::from_translation(p.feet).with_rotation(Quat::from_rotation_y(p.yaw));
                let body = Body::player(&p).figure;
                let mut figure = body;
                let (turns, lift) = footing.follow(p.yaw, p.speed.length(), dt);
                figure.plant(turns, lift, footing.load().clamp(-1., 1.));
                let ground = figure.soles().map(|s| s.map(|at| (at.with_y(0.), Vec3::Y)));
                if held {
                    footing.stand(&mut figure, ground, &|p| (p.with_y(0.), Vec3::Y), &root, dt);
                } else {
                    figure.stand_on(ground);
                }
                let apart = (0..2)
                    .map(|i| figure.shins[i].end().distance(body.shins[i].end()))
                    .fold(0., f32::max);
                out.end = apart;
                if measured {
                    out.sinks
                        .push(body.chest.translation.y - figure.chest.translation.y);
                }
                if measured && apart > 0.05 {
                    out.long += dt;
                }
                for i in (0..2).filter(|_| measured) {
                    let (ankle, boot) = (figure.shins[i].end(), figure.boot([-1., 1.][i]));
                    out.off = out.off.max(ankle.distance(body.shins[i].end()));
                    let hip = figure.thighs[i].at.translation;
                    out.reach = out.reach.max(hip.distance(ankle) / 0.8);
                    for (k, sole) in SOLE.iter().enumerate() {
                        let at = root.transform_point(ankle + boot * *sole);
                        out.sunk = out.sunk.max(p.feet.y - at.y);
                        let near = at.y - p.feet.y < 0.01;
                        if near && let Some(was) = low[i][k] {
                            out.scuff = out.scuff.max(at.with_y(0.).distance(was.with_y(0.)));
                        }
                        low[i][k] = near.then_some(at);
                        grounded[i][k] = (at.y - p.feet.y < 0.003).then(|| {
                            let (was, slid) = grounded[i][k].unwrap_or((at, 0.));
                            let slid = slid + at.with_y(0.).distance(was.with_y(0.));
                            out.slide = out.slide.max(slid);
                            (at, slid)
                        });
                    }
                }
            }
        }
        out
    }

    /// Starts, stops, turns on the spot, aim sweeps and walking turns
    /// carry the gait's boots across the ground: the held boots stay on
    /// their spot, step after the gait's instead of sliding, and stand back
    /// over the hit volumes' once the soldier stands still.
    #[test]
    fn held_boots_stay_on_their_spot_and_step_back_over_the_hit_volumes() {
        for (name, plan) in [
            (
                "walk 1.4",
                vec![(1.5, 1.4, 0., false, false), (2., 1.4, 0., false, true)],
            ),
            (
                "walk 3.0",
                vec![(1.5, 3.0, 0., false, false), (2., 3.0, 0., false, true)],
            ),
            (
                "start 1.4",
                vec![(1., 0., 0., false, false), (1., 1.4, 0., false, true)],
            ),
            (
                "start 3.0",
                vec![(1., 0., 0., false, false), (1., 3.0, 0., false, true)],
            ),
            (
                "stop 1.4",
                vec![(2., 1.4, 0., false, false), (2., 0., 0., false, true)],
            ),
            (
                "walk turn stop",
                vec![
                    (1.5, 1.4, 0., false, false),
                    (0.5, 1.4, 120., false, true),
                    (2., 0., 0., false, true),
                ],
            ),
            (
                "stop 3.0",
                vec![(2., 3.0, 0., false, false), (2., 0., 0., false, true)],
            ),
            (
                "turn 70",
                vec![(0.5, 0., 0., false, false), (2.5, 0., 70., false, true)],
            ),
            (
                "aim sweep 40",
                vec![(0.5, 0., 0., true, false), (3., 0., 40., true, true)],
            ),
            (
                "walk turn 90",
                vec![
                    (1.5, 1.4, 0., false, false),
                    (1., 1.4, 90., false, true),
                    (1., 1.4, 0., false, true),
                ],
            ),
            (
                "jog 30 fps",
                vec![(1.5, 3.0, 0., false, false), (2., 3.0, 0., false, true)],
            ),
            (
                "jog turn 90",
                vec![
                    (1.5, 3.0, 0., false, false),
                    (1., 3.0, 90., false, true),
                    (1., 3.0, 0., false, true),
                ],
            ),
            (
                "stop 30 fps",
                vec![
                    (1.925, 1.4, 0., false, false),
                    (0.2, 1.4, 0., false, true),
                    (2., 0., 0., false, true),
                ],
            ),
        ] {
            // A recording draws a frame every 1/30 s: a boot's heel comes
            // up further between two frames, and the boot stays held on
            // the ball it stood on.
            let fps = if name.ends_with("30 fps") { 30. } else { 60. };
            let (gait, held) = (drive_at(&plan, false, fps), drive_at(&plan, true, fps));
            eprintln!(
                "{name}: gait slide {} off {}; held slide {} off {} for {} s, end {}, scuff {} (gait {})",
                gait.slide,
                gait.off,
                held.slide,
                held.off,
                held.long,
                held.end,
                held.scuff,
                gait.scuff
            );
            // Within a centimetre of the ground a held heel or ball moves
            // no further in a frame than the gait's would.
            assert!(
                held.scuff <= gait.scuff.max(0.005) + 0.001,
                "{name}: a held boot scuffs {} m over the ground in a frame, the gait's {} m",
                held.scuff,
                gait.scuff
            );
            assert!(
                held.slide < 0.006,
                "{name}: a held boot slides {} m",
                held.slide
            );
            assert!(
                held.sunk < gait.sunk + 0.003,
                "{name}: a held boot goes {} m into the ground, the gait's {} m",
                held.sunk,
                gait.sunk
            );
            assert!(
                held.reach <= gait.reach.max(PIN_REACH) + 1e-4,
                "{name}: reaches {}",
                held.reach
            );
            assert!(
                held.off < 0.25,
                "{name}: a drawn ankle stands {} m off",
                held.off
            );
            let standing = plan.last().is_some_and(|l| l.1 == 0. && l.2 == 0.);
            if standing {
                assert!(
                    held.end < 0.03,
                    "{name}: stands {} m off at the end",
                    held.end
                );
            }
        }
    }

    /// A soldier stopping from a walk or a run sinks 1-3 cm into the knees
    /// over the last plant and stands up again within about half a second,
    /// rather than snapping from a stride to attention.
    #[test]
    fn a_stop_sinks_the_hips_into_the_knees_and_stands_up_again() {
        for pace in [1.4, 3.0] {
            let held = drive(
                &[(2., pace, 0., false, false), (1.5, 0., 0., false, true)],
                true,
            );
            let dt = 1. / 60.;
            let (deepest, at) = held.sinks.iter().enumerate().fold(
                (0f32, 0),
                |(d, at), (i, &s)| if s > d { (s, i) } else { (d, at) },
            );
            eprintln!("{pace} m/s: sinks {deepest} m at {} s", at as f32 * dt);
            assert!(
                (0.01..=0.03).contains(&deepest),
                "{pace} m/s: sinks {deepest} m"
            );
            assert!(
                at as f32 * dt <= 0.3,
                "{pace} m/s: deepest at {} s",
                at as f32 * dt
            );
            let late = held.sinks[(0.8 / dt) as usize..]
                .iter()
                .fold(0f32, |a, &b| a.max(b));
            assert!(late < 0.004, "{pace} m/s: still {late} m down after 0.8 s");
        }
    }
}
