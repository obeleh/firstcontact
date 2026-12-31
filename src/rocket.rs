//! The Grenadier's shoulder-fired rocket launcher: an encased round that
//! latches onto the rear of a reusable tube, as on the Mk 153.
//!
//! The rocket is unguided. Once it leaves the tube only gravity, drag and
//! wind act on it: [`Rocket::step`] is told about the air and nothing about
//! soldiers, so it cannot seek, lock on or steer. Server and clients fly it
//! with the same steps from the same launch.
use super::{
    EQUIP_SECONDS, GrenadeBlast, Player, Range, RifleVariant, UnitRole, WeaponSlot, blast_damage,
    hip_spread,
};
use bevy::prelude::*;

/// Muzzle velocity in metres per second.
pub const MUZZLE_SPEED: f32 = 220.;
const GRAVITY: f32 = 9.81;
/// Drag against the air per metre flown. It also carries the rocket along
/// with the wind: about 1.5 m over 250 m in a 10 m/s crosswind.
const DRAG: f32 = 0.001;
/// Distance the warhead must fly before its fuze arms. A closer hit is a dud.
pub const ARM_DISTANCE: f32 = 17.;
/// An unspent rocket is dropped from the simulation after this long.
const LIFETIME: f32 = 8.;
/// Spare rounds carried besides the loaded one.
pub const SPARES: u8 = 2;
/// Share of the usual pace left with the launcher on the shoulder.
pub const PACE: f32 = 0.72;
/// Pace each spare round on the back costs, whatever is in hand.
pub const SPARE_BURDEN: f32 = 0.02;
/// Sight speed on the scale of [`super::RifleSpecs::ads_speed`].
pub const ADS_SPEED: f32 = 0.45;
/// Time to shoulder the launcher, and to get it out of the way again.
pub const RAISE_SECONDS: f32 = 1.2;
pub const STOW_SECONDS: f32 = 0.9;
/// Share of the usual scope drift: the tube is heavy but rests on a shoulder.
pub const SWAY: f32 = 0.7;
/// Magnification of the optical sight.
pub const SIGHT_POWER: f32 = 3.8;
/// Half-angle of a launch from the hip, in radians, before movement: a miss
/// of up to 1 m where the round arms and 3 m at 50 m.
const HIP_CONE: f32 = 0.06;
/// How far the eye may lean to a side, in metres, and still launch.
const PEEK_LIMIT: f32 = 0.05;

/// Direct damage of the solid body of a rocket, armed or not.
pub const IMPACT_DAMAGE: u8 = 100;
/// The blast kills within the core and fades out at the radius.
pub const BLAST_CORE: f32 = 2.7;
pub const BLAST_RADIUS: f32 = 8.775;
/// Fragments reach past the blast.
pub const FRAGMENT_RADIUS: f32 = 24.3;
const FRAGMENTS: f32 = 2187.;
const FRAGMENT_DAMAGE: f32 = 26.;

/// The rear of the tube, behind the eye along the bore.
pub const VENTURI: f32 = 0.75;
/// The backblast is lethal this close behind the tube, and still hurts out
/// to [`BACKBLAST_REACH`].
pub const BACKBLAST_LETHAL: f32 = 5.;
pub const BACKBLAST_REACH: f32 = 15.;
/// Half-angle of the backblast cone, in radians (30 degrees).
pub const BACKBLAST_ANGLE: f32 = std::f32::consts::FRAC_PI_6;

/// One step of changing a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Turn the spent case free of the latch and drop it.
    Unlatch,
    /// Bring a new encased round from the back and seat it.
    Load,
    /// Turn the round until the latch locks.
    Lock,
}
impl Stage {
    pub const ALL: [Self; 3] = [Self::Unlatch, Self::Load, Self::Lock];
    pub const fn seconds(self) -> f32 {
        match self {
            Self::Unlatch => 0.96,
            Self::Load => 1.92,
            Self::Lock => 1.12,
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unlatch => "UNLATCHING",
            Self::Load => "LOADING TUBE",
            Self::Lock => "LOCKING",
        }
    }
    /// The stage a reload with `left` seconds to go is in, and how far
    /// through that stage it is.
    pub fn at(left: f32) -> (Self, f32) {
        let mut after = RELOAD_SECONDS;
        for stage in Self::ALL {
            after -= stage.seconds();
            if left > after || stage == Self::Lock {
                let done = 1. - (left - after) / stage.seconds();
                return (stage, done.clamp(0., 1.));
            }
        }
        unreachable!("the last stage always matches")
    }
    /// Seconds a reload has left when this stage begins.
    fn start(self) -> f32 {
        let mut left = RELOAD_SECONDS;
        for stage in Self::ALL {
            if stage == self {
                break;
            }
            left -= stage.seconds();
        }
        left
    }
}
pub const RELOAD_SECONDS: f32 =
    Stage::Unlatch.seconds() + Stage::Load.seconds() + Stage::Lock.seconds();

/// A rocket in flight. It holds no target, because it has none.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rocket {
    pub pos: Vec3,
    pub vel: Vec3,
    /// Metres flown, which arm the fuze.
    pub flown: f32,
    pub age: f32,
}
impl Rocket {
    pub fn new(pos: Vec3, vel: Vec3) -> Self {
        Self {
            pos,
            vel,
            flown: 0.,
            age: 0.,
        }
    }
    /// Flies on for `dt` through air moving at `wind`, and returns where the
    /// step began. The caller tests the straight path between the two.
    pub fn step(&mut self, wind: Vec3, dt: f32) -> Vec3 {
        let from = self.pos;
        let through_air = self.vel - wind;
        let pull = -DRAG * through_air.length() * through_air - Vec3::Y * GRAVITY;
        let vel = self.vel + pull * dt;
        self.pos += (self.vel + vel) * 0.5 * dt;
        self.vel = vel;
        self.flown += from.distance(self.pos);
        self.age += dt;
        from
    }
    /// Whether it armed by `point`, on the step that has just ended.
    pub fn armed_at(&self, point: Vec3) -> bool {
        self.flown - point.distance(self.pos) >= ARM_DISTANCE
    }
    pub fn spent(&self) -> bool {
        self.age >= LIFETIME || self.pos.y < -50.
    }
}

/// How far below the sight line a level shot is after `distance` metres in
/// still air, for the reticle's holdover marks.
pub fn drop_at(distance: f32) -> f32 {
    let mut rocket = Rocket::new(Vec3::ZERO, Vec3::NEG_Z * MUZZLE_SPEED);
    while !rocket.spent() {
        let from = rocket.step(Vec3::ZERO, super::DT);
        if -rocket.pos.z >= distance {
            let t = (distance + from.z) / (from.z - rocket.pos.z);
            return -(from.y + (rocket.pos.y - from.y) * t);
        }
    }
    f32::INFINITY
}

/// Blast damage alone, blocked by cover.
pub fn blast(map: &Range, at: Vec3, feet: Vec3, height: f32) -> u8 {
    blast_damage(map, at, feet, height, BLAST_CORE, BLAST_RADIUS)
}

/// Damage from the warhead's fragments. They thin out with the square of
/// the distance, and each part of the body behind cover is safe. The same
/// burst always throws them the same way.
pub fn fragments(map: &Range, at: Vec3, feet: Vec3, height: f32) -> u8 {
    let middle = feet + Vec3::Y * height * 0.5;
    if at.distance(middle) >= FRAGMENT_RADIUS {
        return 0;
    }
    let origin = at + Vec3::Y * 0.15;
    let mut seed = at.x.to_bits()
        ^ at.z.to_bits().rotate_left(11)
        ^ feet.x.to_bits().rotate_left(19)
        ^ feet.z.to_bits().rotate_left(27)
        ^ 0x9e37_79b9;
    let mut total = 0.;
    for (share, area) in [
        (0.12, 0.08),
        (0.32, 0.1),
        (0.55, 0.14),
        (0.74, 0.14),
        (0.93, 0.05),
    ] {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let roll = seed as f32 / u32::MAX as f32;
        let part = feet + Vec3::Y * height * share;
        let (dir, len) = (part - origin).normalize_and_length();
        let expected = FRAGMENTS * area / (4. * std::f32::consts::PI * len.max(0.5).powi(2));
        // The chance that at least one of the expected fragments arrives.
        if roll >= 1. - (-expected).exp()
            || (len > 0.1 && map.ray(origin, dir, len - 0.08).is_some())
        {
            continue;
        }
        total += FRAGMENT_DAMAGE * (1. - 0.4 * len / FRAGMENT_RADIUS);
    }
    total.round().min(100.) as u8
}

/// Damage to a soldier from the gas thrown out behind a launch with its
/// sight at `eye`, pointing along `dir`. Cover stops it; friendship does not.
pub fn backblast(map: &Range, eye: Vec3, dir: Vec3, feet: Vec3, height: f32) -> u8 {
    let back = -dir;
    let tail = eye + back * VENTURI;
    let mut worst = 0_f32;
    for share in [0.2, 0.55, 0.9] {
        let part = feet + Vec3::Y * height * share;
        let (to, len) = (part - tail).normalize_and_length();
        if len >= BACKBLAST_REACH || to.dot(back) < BACKBLAST_ANGLE.cos() {
            continue;
        }
        // From the eye, so a wall the tube pokes through still stops it.
        let (ray, reach) = (part - eye).normalize_and_length();
        if map.ray(eye, ray, (reach - 0.08).max(0.)).is_some() {
            continue;
        }
        let fade = (len - BACKBLAST_LETHAL).max(0.) / (BACKBLAST_REACH - BACKBLAST_LETHAL);
        worst = worst.max(if fade <= 0. { 100. } else { 90. * (1. - fade) });
    }
    worst.round() as u8
}

/// A round leaving the tube.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Launch {
    pub eye: Vec3,
    pub dir: Vec3,
}
impl Launch {
    pub fn rocket(&self) -> Rocket {
        // It starts at the eye, so a wall in front of the tube stops it.
        Rocket::new(self.eye, self.dir * MUZZLE_SPEED)
    }
    /// How the impact is reported to the victim's killcam.
    pub fn impact(&self, rocket: &Rocket, at: Vec3) -> GrenadeBlast {
        GrenadeBlast {
            muzzle: self.eye,
            flight_seconds: rocket.age,
            impact: at,
            armed: rocket.armed_at(at),
            distance: self.eye.distance(at),
        }
    }
}

impl Player {
    /// Whether the kit is the Grenadier's rocket launcher with its carbine,
    /// rather than the 40mm launcher under a service rifle.
    pub fn rocketeer(&self) -> bool {
        carried_by(self.role, self.rifle)
    }
    /// Rounds the launcher holds and the spares behind it, at issue.
    pub(super) fn issue_launcher(&mut self) {
        let rocketeer = self.rocketeer();
        self.grenades = if rocketeer {
            0
        } else {
            self.role.specs().grenades
        };
        self.rocket_loaded = rocketeer;
        self.rockets = if rocketeer { SPARES } else { 0 };
        self.rocket_reload = 0.;
    }
    /// The slot this kit's launcher sits in.
    pub fn launcher_slot(&self) -> WeaponSlot {
        if self.rocketeer() {
            WeaponSlot::Rocket
        } else {
            WeaponSlot::Launcher
        }
    }
    /// Pace left under the launcher in hand and the spare rounds carried.
    pub(super) fn burden(&self) -> f32 {
        let hand = if self.slot == WeaponSlot::Rocket {
            PACE
        } else {
            1.
        };
        hand * (1. - SPARE_BURDEN * f32::from(self.rockets))
    }
    /// Looking through the launcher's optical sight.
    pub fn rocket_sight_up(&self) -> bool {
        self.slot == WeaponSlot::Rocket && self.ads > super::SCOPE_ADS
    }
    /// Time to bring `next` up after what is in hand now.
    pub(super) fn swap_seconds(&self, next: WeaponSlot) -> f32 {
        if next == WeaponSlot::Rocket {
            RAISE_SECONDS
        } else if self.slot == WeaponSlot::Rocket {
            STOW_SECONDS
        } else {
            EQUIP_SECONDS
        }
    }
    /// Standing or walking with both feet on the ground, not sprinting.
    pub fn steady_enough_to_load(&self) -> bool {
        !self.jumped && !self.climbing && !self.sprinting && self.velocity.abs() < 0.5
    }
    /// The stage of the reload under way, and progress through it.
    pub fn rocket_stage(&self) -> Option<(Stage, f32)> {
        (self.slot == WeaponSlot::Rocket && self.rocket_reload > 0.)
            .then(|| Stage::at(self.rocket_reload))
    }
    /// Works through a reload. A sprint, a jump or a ladder holds it and
    /// loses the progress of the stage it was in.
    pub(super) fn work_rocket(&mut self, start: bool, dt: f32) {
        if self.slot != WeaponSlot::Rocket {
            self.rocket_reload = 0.;
            return;
        }
        if self.rocket_reload <= 0. {
            if start && self.ready() && !self.rocket_loaded && self.rockets > 0 {
                self.rocket_reload = RELOAD_SECONDS;
            }
            return;
        }
        if !self.steady_enough_to_load() {
            self.rocket_reload = Stage::at(self.rocket_reload).0.start();
            return;
        }
        self.rocket_reload -= dt;
        if self.rocket_reload <= 0. {
            self.rocket_reload = 0.;
            self.rocket_loaded = true;
            self.rockets -= self.spent();
        }
    }
    /// Leaning out to a side, too far to balance the launcher.
    pub fn peeking(&self) -> bool {
        self.lean.abs() > PEEK_LIMIT
    }
    /// Launches the loaded round along the sight line. The launcher is off
    /// the shoulder in a sprint and off balance in a peek, and cannot fire.
    pub fn fire_rocket(&mut self) -> Option<Launch> {
        if self.health.hp == 0
            || self.slot != WeaponSlot::Rocket
            || !self.ready()
            || !self.rocket_loaded
            || self.rocket_reload > 0.
            || self.climbing
            || self.sprinting
            || self.peeking()
        {
            return None;
        }
        self.rocket_loaded = false;
        let open = 1. - self.ads.clamp(0., 1.);
        let cone = HIP_CONE * open * open + self.movement_spread();
        let spread = hip_spread(self.sway_time, self.rockets, cone);
        let launch = Launch {
            eye: self.eye(),
            dir: self.rot() * spread * Vec3::NEG_Z,
        };
        // The gas leaving the rear balances the rocket: a rock, not a kick.
        if !self.calibration {
            self.recoil = (self.recoil + 0.03 * self.stance_recoil()).min(0.085);
        }
        self.drop_empty_slot();
        Some(launch)
    }
    /// The rocket would strike something along the sights before it arms.
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub fn rocket_too_close(&self, map: &Range) -> bool {
        map.ray(self.eye(), self.rot() * Vec3::NEG_Z, ARM_DISTANCE)
            .is_some()
    }
}

/// Whether this pair of role and rifle is the rocket launcher kit.
pub const fn carried_by(role: UnitRole, rifle: RifleVariant) -> bool {
    matches!((role, rifle), (UnitRole::Grenadier, RifleVariant::Carbine))
}

#[cfg(test)]
#[path = "rocket_tests.rs"]
mod tests;
