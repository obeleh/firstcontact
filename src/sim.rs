use crate::injury::{Health, Strike};
use avian3d::prelude::Collider;
use bevy::math::Affine3A;
use bevy::prelude::*;

#[path = "map_chart.rs"]
pub mod chart;
#[path = "doors.rs"]
pub mod doors;
#[path = "glass.rs"]
pub mod glass;
#[path = "map_repair.rs"]
pub mod map_repair;
#[path = "maps.rs"]
pub mod maps;
#[path = "material.rs"]
pub mod material;
#[path = "rocket.rs"]
pub mod rocket;
#[path = "sidearm.rs"]
pub mod sidearm;
#[path = "sight_line.rs"]
mod sight_line;
#[path = "smoke_fill.rs"]
pub mod smoke_fill;
#[path = "solid_index.rs"]
pub mod solid_index;
#[path = "spinners.rs"]
pub mod spinners;
#[path = "surface_class.rs"]
pub mod surface_class;
#[path = "tuning.rs"]
pub mod tuning;

use tuning::{Knob, Tuning};

/// One simulation step: the server and every client tick 64 times a second.
pub const DT: f32 = 1. / 64.;
pub const RELOAD_SECONDS: f32 = 1.5;
pub const MAGAZINE_CAPACITY: u8 = 20;

pub const GRENADE_SPEED: f32 = 42.0;
const GL_MUZZLE: f32 = 0.6;
const GL_LIFT: f32 = 3.5;
pub const GL_GRAVITY: f32 = 9.81;
const GL_STEP: f32 = 0.02;
const GL_STEPS: usize = 200;

/// Low-arc elevation for a target at eye height. The launch adds lift in
/// world space, so include it separately from the muzzle's forward speed.
#[cfg(feature = "client")]
pub fn launcher_elevation(distance: f32) -> Option<f32> {
    let (mut lo, mut hi) = (0_f32, std::f32::consts::FRAC_PI_4);
    for _ in 0..20 {
        let angle = (lo + hi) * 0.5;
        let t = (distance / angle.cos() - GL_MUZZLE) / GRENADE_SPEED;
        let height = distance * angle.tan() + (GL_LIFT - 0.5 * GL_GRAVITY * t) * t;
        if height < 0. {
            lo = angle;
        } else {
            hi = angle;
        }
    }
    let time = (distance / hi.cos() - GL_MUZZLE) / GRENADE_SPEED;
    (lo > 0. && time <= GL_STEPS as f32 * GL_STEP).then_some(hi)
}
pub const GRENADE_RELOAD_SECONDS: f32 = 2.4;
pub const GRENADE_ARM_DIST: f32 = 6.0;
pub const GRENADE_BLAST_RADIUS: f32 = 8.25;

pub const FRAG_COUNT: u8 = 2;
pub const FRAG_COOLDOWN_SECONDS: f32 = 1.0;
/// Time to bring a newly selected weapon up. Nothing fires until it ends.
pub const EQUIP_SECONDS: f32 = 0.4;
/// Aim share past which a scoped rifle looks through its scope.
pub const SCOPE_ADS: f32 = 0.85;
/// How long a scoped shooter can hold their breath, and how long a full
/// breath takes to recover once released.
pub const BREATH_SECONDS: f32 = 4.;
pub const BREATH_RECOVERY_SECONDS: f32 = 3.;
/// Peak drift of the scope picture, in radians, with breath not held.
const SCOPE_SWAY: f32 = 0.004;
/// Share of the scope drift left while holding breath.
const STEADY_SWAY: f32 = 0.06;
/// Peak view wobble, in radians, from injured arms at zero steadiness.
const INJURY_SWAY: f32 = 0.026;
/// Share of the arm-injury wobble and extra scope drift left through a
/// scope, which magnifies them (#312), and while holding breath there. An
/// arm hit stays noticeable but the scope can be steadied.
const SCOPED_INJURY_SWAY: f32 = 0.3375;
const STEADY_INJURY_SWAY: f32 = 0.1875;
/// Widest angle, in radians, a bolt-action shot fired outside the scope
/// leaves the sight line.
pub const HIP_SPREAD: f32 = 0.05;
/// Extra upward camera kick from a bolt-action shot. It settles back like
/// other recoil, so the aim itself still climbs less than with the .50.
const BOLT_KICK: f32 = 0.03;
/// Share of the settling kick that the first two rounds of an automatic burst
/// keep. Later rounds and the lasting climb keep their full recoil.
const EARLY_BURST_KICK: f32 = 0.7;
/// Body heights of the prone, kneeling and standing stances. The collision
/// capsule spans the full height (see [`Range::fits`]).
pub const PRONE_HEIGHT: f32 = 0.68;
pub const KNEEL_HEIGHT: f32 = 1.25;
pub const STAND_HEIGHT: f32 = 1.75;
/// Radius of the player's collision capsule.
pub const PLAYER_RADIUS: f32 = 0.25;
/// The crown of the head's damage capsule, in the rig's chest frame: the
/// part that reaches furthest ahead as the torso bends forward.
const HEAD_CROWN: Vec3 = vec3(0., 0.719, -0.03);
/// The head's damage radius and a little air, kept off walls (#642).
const HEAD_CLEARANCE: f32 = 0.12;
/// The chest's damage radius and a little air, kept off walls (#642).
const CHEST_CLEARANCE: f32 = 0.15;
/// Surfaces steeper than this count as walls for [`Player::keep_body_clear`].
pub const WALL_NORMAL_Y: f32 = 0.5;
/// Gap under the feet for fit checks, so resting on a floor is not an overlap.
const GROUND_CLEARANCE: f32 = 0.015;
/// Recoil taken in each stance, relative to standing still.
const PRONE_RECOIL: f32 = 0.45;
const KNEEL_RECOIL: f32 = 0.7;
const RUN_RECOIL: f32 = 1.5;
/// On a ladder one hand holds a rung (#517): rounds leave at least this
/// cone, in radians, sights or not, recoil kicks this much harder, and the
/// view rocks this far with each rung.
const CLIMB_SPREAD: f32 = 0.05;
/// Extra half-angle in radians of a grounded run at sprint pace; slower
/// steps in any direction open the cone by the square of their pace.
const RUN_SPREAD: f32 = 0.035;
const CLIMB_RECOIL: f32 = 2.;
const CLIMB_SWAY: f32 = 0.012;
/// Jumping off a ladder (#558): the push away from the rungs and the lift,
/// in metres a second.
const LADDER_JUMP_OUT: f32 = 2.;
const LADDER_JUMP_UP: f32 = 2.4;
/// Side-to-side sway and rifle shove from firing in each stance, on top of
/// the stance recoil: braced stances steady the weapon most.
const STAND_FIRE_SWAY: f32 = 0.85;
const KNEEL_FIRE_SWAY: f32 = 0.6;
const PRONE_FIRE_SWAY: f32 = 0.35;
pub const FRAG_FUSE_SECONDS: f32 = 3.0;
pub const FRAG_BLAST_RADIUS: f32 = 11.0;
/// Within this distance of the torso a frag deals full damage.
pub const FRAG_LETHAL_RADIUS: f32 = 3.5;
/// Launch speed of a full-strength frag throw: a charged throw or the
/// quick-throw key. It first lands about 42 m away at 35° (#223); thrown
/// higher, it bursts in the air when the fuse runs out.
const FRAG_THROW_SPEED: f32 = 18.0;
/// Launch speed of a full-strength smoke grenade throw.
const SMOKE_THROW_SPEED: f32 = 14.0;
/// Launch speed of a tapped throw, a short toss.
const FRAG_TOSS_SPEED: f32 = 5.0;
/// Holding the trigger this long builds a grenade throw to full strength.
pub const THROW_CHARGE_SECONDS: f32 = 1.0;
/// Distance kept between the grenade's centre and any surface.
pub const FRAG_RADIUS: f32 = 0.05;
const FRAG_RESTITUTION: f32 = 0.35;
/// Horizontal speed a player gains at the centre of a frag blast.
const FRAG_KNOCKBACK: f32 = 7.0;

/// Smoke grenades carried each life.
pub const SMOKE_COUNT: u8 = 1;
/// A smoke grenade pours out this long after the throw.
const SMOKE_FUSE_SECONDS: f32 = 2.5;
/// Seconds a smoke cloud lasts once it starts pouring out.
pub const SMOKE_SECONDS: f32 = 24.0;
/// Horizontal radius of a fully spread smoke cloud.
pub const SMOKE_RADIUS: f32 = 5.0;
const SMOKE_POUR_SECONDS: f32 = 3.0;

/// Motion sensors carried each life (#209).
pub const SENSOR_COUNT: u8 = 1;
/// A deployed sensor picks up movement within this distance.
pub const SENSOR_RADIUS: f32 = 25.0;
/// Seconds a deployed sensor keeps scanning.
pub const SENSOR_SECONDS: f32 = 90.0;
/// A sensor reads a soldier slower than this, in m/s, as standing still.
const SENSOR_STILL: f32 = 0.3;
/// A bullet passing this close to a sensor's centre destroys it.
pub const SENSOR_SIZE: f32 = 0.15;
/// Height of a sensor's centre above the ground it stands on.
pub const SENSOR_HEIGHT: f32 = 0.1;
/// Binocular magnifications, stepped with the mouse wheel (#680).
pub const BINOCULAR_ZOOMS: [f32; 3] = [4., 8., 12.];
/// The rangefinder reads and a mark can be placed out to this distance.
pub const BINOCULAR_RANGE: f32 = 1500.;
/// Seconds a binocular mark stays on the team's map (#680).
pub const MARK_SECONDS: f32 = 60.;
/// A frag blast this close destroys a sensor.
pub const SENSOR_BLAST: f32 = 4.0;
/// A faint contact shows only which square of this size a soldier is in.
pub const FAINT_CELL: f32 = 4.0;

/// How clearly a motion sensor picks up a moving soldier (#209).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Reading {
    /// Walking or running: roughly where.
    Faint,
    /// Sprinting: exactly where.
    Clear,
}

/// What a sensor at `sensor` reads of `p`. Dead, distant and still
/// soldiers and a shuffle walk give no reading.
pub fn sense(sensor: Vec3, p: &Player) -> Option<Reading> {
    if p.health.hp == 0 || p.feet.distance(sensor) > SENSOR_RADIUS {
        return None;
    }
    let speed = p.speed.xz().length();
    if speed > SPRINT_THRESHOLD {
        Some(Reading::Clear)
    } else if speed < SENSOR_STILL || p.shuffle {
        None
    } else {
        Some(Reading::Faint)
    }
}

/// Where a faint contact at `pos` shows: the centre of its square.
pub fn faint_position(pos: Vec3) -> Vec3 {
    let cell = |v: f32| ((v / FAINT_CELL).floor() + 0.5) * FAINT_CELL;
    vec3(cell(pos.x), pos.y, cell(pos.z))
}
const SMOKE_THIN_SECONDS: f32 = 6.0;

/// A thrown grenade, bouncing until its fuse runs out. A frag then
/// explodes; a smoke grenade starts pouring out a [`Smoke`] cloud.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frag {
    pub pos: Vec3,
    pub vel: Vec3,
    pub fuse: f32,
    pub smoke: bool,
}
impl Frag {
    /// Advances one step and returns true once the fuse has burnt down.
    pub fn step(&mut self, map: &Range, dt: f32) -> bool {
        self.step_with_bounce(map, dt, |_| {})
    }

    /// Report hard contacts at the collision point, never the rolling tail.
    pub fn step_with_bounce(&mut self, map: &Range, dt: f32, mut bounce: impl FnMut(Vec3)) -> bool {
        self.fuse -= dt;
        self.vel.y -= 9.81 * dt;
        let mut left = dt;
        for _ in 0..3 {
            let step = self.vel * left;
            let len = step.length();
            if len < 1e-5 {
                break;
            }
            let dir = step / len;
            let Some(hit) = map.ray(self.pos, dir, len + FRAG_RADIUS) else {
                self.pos += step;
                break;
            };
            let travel = (self.pos.distance(hit.point) - FRAG_RADIUS).max(0.);
            self.pos += dir * travel;
            left *= 1. - (travel / len).min(1.);
            let into = self.vel.dot(hit.normal);
            if into >= 0. {
                break;
            }
            let normal = hit.normal * into;
            let tangent = self.vel - normal;
            // Hard impacts bounce. A resting grenade rolls to a stop.
            self.vel = if into < -1.5 {
                bounce(hit.point);
                tangent * 0.7 - normal * FRAG_RESTITUTION
            } else {
                tangent * (1. - 4. * dt).max(0.)
            };
        }
        self.fuse <= 0. || self.pos.y < -50.
    }
}

/// Frag damage at `target_feet`: full within the tuned kill zone, normally
/// [`FRAG_LETHAL_RADIUS`], then falling linearly to zero at the damage
/// radius, normally [`FRAG_BLAST_RADIUS`].
pub fn frag_damage(
    map: &Range,
    blast: Vec3,
    tuning: &Tuning,
    target_feet: Vec3,
    target_height: f32,
) -> u8 {
    let (core, radius) = tuning.frag_zones();
    blast_damage(map, blast, target_feet, target_height, core, radius)
}

/// The push a frag blast gives a target it can damage.
pub fn frag_knockback(blast: Vec3, radius: f32, target_feet: Vec3, target_height: f32) -> Vec3 {
    let torso = target_feet + Vec3::Y * (target_height * 0.55);
    let away = (torso - blast).with_y(0.).normalize_or_zero();
    let strength = FRAG_KNOCKBACK * (1. - blast.distance(torso) / radius).max(0.);
    away * strength + Vec3::Y * (0.3 * strength)
}

/// A smoke cloud around the grenade at `pos`, `age` seconds after it
/// started pouring out. It hides whatever is behind or inside it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Smoke {
    pub pos: Vec3,
    pub age: f32,
    /// The doors and windows near it that have let it through, see
    /// [`smoke_fill::gaps`]. Smoke that got through one stays, also once the
    /// door shuts.
    gaps: u64,
    /// Its nominal radius and lifetime. They stay off the wire: each side
    /// fills them in from the server's [`Tuning`], see [`Smoke::tune`].
    #[serde(skip, default = "smoke_radius")]
    size: f32,
    #[serde(skip, default = "smoke_seconds")]
    life: f32,
    /// Holes torn into it. They stay off the wire too: every side hears of
    /// the shots and blasts and tears the same ones.
    #[serde(skip)]
    holes: Vec<SmokeHole>,
    /// The space it fills, see [`Smoke::settle`]. Every side works it out
    /// from the map.
    #[serde(skip)]
    filling: Option<std::sync::Arc<smoke_fill::Filling>>,
    /// The space it filled before the last gap opened, and the cloud's age
    /// then.
    #[serde(skip)]
    before: Option<(std::sync::Arc<smoke_fill::Filling>, f32)>,
}

/// What tears a hole into smoke.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Puncture {
    /// A bullet's path from the muzzle to what it struck.
    Bullet(Vec3, Vec3),
    /// Where a grenade or warhead went off.
    Blast(Vec3),
}
impl Puncture {
    /// The path of a shot that has landed.
    pub fn shot(shot: &Shot) -> Self {
        Self::Bullet(shot.eye, shot.end)
    }
    fn ends(self) -> (Vec3, Vec3) {
        match self {
            Self::Bullet(from, to) => (from, to),
            Self::Blast(at) => (at, at),
        }
    }
    /// How wide and how clear the hole is `age` seconds after, or `None`
    /// once the smoke has closed over it. The timing is Smokescreen's.
    fn hole(self, age: f32) -> Option<(f32, f32)> {
        let ease = |from: f32, to: f32| {
            let t = ((age - from) / (to - from)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let (radius, clear) = match self {
            Self::Bullet(..) => {
                let (open, left) = (ease(0., 0.05), 1. - ease(0.35, 1.8));
                (
                    BULLET_HOLE * (0.55 + 0.45 * left) * (0.5 + 0.5 * open),
                    open * left,
                )
            }
            Self::Blast(_) => {
                // It creeps back in from the rim, slowly at first.
                let refill = ease(0.5, HOLE_SECONDS).powi(2);
                (
                    BLAST_HOLE * (0.3 + 0.7 * ease(0., 0.12)) * (1. - 0.6 * refill),
                    0.98 * (1. - refill),
                )
            }
        };
        (age >= 0. && clear > 0.).then_some((radius, clear))
    }
}

/// A hole in a cloud, torn when the cloud was `born` seconds old.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SmokeHole {
    by: Puncture,
    born: f32,
}

/// A hole as it is now: a capsule from `a` to `b`, `clear` from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
    pub clear: f32,
    /// Share of the radius that is fully clear, before the rim.
    pub core: f32,
}
impl Opening {
    /// The share of the smoke left at `at`.
    pub fn keeps(&self, at: Vec3) -> f32 {
        let along = self.b - self.a;
        let t = (at - self.a).dot(along) / along.length_squared().max(1e-6);
        let off = at.distance(self.a + along * t.clamp(0., 1.)) / self.radius;
        let rim = ((off - self.core) / (1. - self.core)).clamp(0., 1.);
        1. - self.clear * (1. - rim * rim * (3. - 2. * rim))
    }
}

/// Radius of the tunnel a bullet leaves in smoke: Smokescreen's 0.38 m, more
/// than half as wide again.
const BULLET_HOLE: f32 = 0.6175;
/// Radius an explosion clears of smoke, a fifth more than a cloud's own: one in
/// the middle of a cloud opens it from side to side.
const BLAST_HOLE: f32 = SMOKE_RADIUS * 1.21;
/// No hole lasts longer than this.
pub const HOLE_SECONDS: f32 = 5.;
/// Holes in one cloud at most; the oldest closes for the newest.
const MAX_HOLES: usize = 48;
/// Metres of thick smoke one can still see through, in a cloud of the normal
/// size.
const SEE_THROUGH: f32 = 1.;
/// How far the front runs: past the last of the smoke, with its soft edge.
const SPREAD: f32 = 1.25;

/// Tears a hole into every cloud in reach, `ago` seconds in the past.
pub fn puncture(clouds: &mut [Smoke], by: Puncture, ago: f32) {
    for cloud in clouds {
        cloud.puncture(by, ago);
    }
}

fn smoke_radius() -> f32 {
    SMOKE_RADIUS
}
fn smoke_seconds() -> f32 {
    SMOKE_SECONDS
}
impl Smoke {
    pub fn new(pos: Vec3) -> Self {
        Self {
            pos,
            age: 0.,
            size: SMOKE_RADIUS,
            life: SMOKE_SECONDS,
            holes: Vec::new(),
            filling: None,
            before: None,
            gaps: 0,
        }
    }
    /// Starts to fill the space around the canister, and lets the smoke on
    /// through doors that open and windows that break. For the side that
    /// owns them: the others [`Smoke::follow`].
    pub fn settle(&mut self, map: &Range) {
        self.gaps |= smoke_fill::gaps(map, self.pos, self.size);
        self.follow(map);
    }
    /// Starts to fill the space the server says is open. Until then the
    /// cloud is nowhere. Costs nothing once it has started.
    pub fn follow(&mut self, map: &Range) {
        let (pos, size, gaps) = (self.pos, self.size, self.gaps);
        let same = (self.filling.as_ref()).is_some_and(|f| f.pos == pos && f.size == size);
        if same && self.filling.as_ref().is_some_and(|f| f.gaps == gaps) {
            return;
        }
        let new = smoke_fill::Filling::start(map, pos, size, gaps);
        // Gaps only open. Going back in a recording starts over.
        let old = (self.filling.replace(new))
            .filter(|old| same && self.age > 0.1 && old.gaps & !gaps == 0);
        self.before = old.map(|old| (old, self.age));
    }
    /// The smoke as it hangs now, as soon as its space is known.
    pub fn cloud(&self) -> Option<smoke_fill::Cloud<'_>> {
        let front = self.front();
        if let Some(fill) = self.filling.as_ref()?.ready() {
            return Some(self.flowing(fill, front));
        }
        let fill = self.before.as_ref()?.0.ready()?;
        Some(smoke_fill::Cloud {
            fill,
            front,
            before: None,
        })
    }
    /// The smoke in its space `fill`, flowing there from the one before.
    fn flowing<'a>(&'a self, fill: &'a smoke_fill::Fill, front: f32) -> smoke_fill::Cloud<'a> {
        let old = self.before.as_ref().and_then(|(old, since)| {
            let share = (self.age - since).max(0.) / self.pour_seconds();
            (share < 1.).then_some((old.ready()?, share))
        });
        smoke_fill::Cloud {
            fill,
            front: old.map_or(front, |(_, share)| front.min(SPREAD * share.sqrt())),
            before: old.map(|(old, share)| (old, front, 1. - share)),
        }
    }
    /// The space it fills, waiting for it if need be.
    #[cfg(any(test, feature = "test-support"))]
    pub fn fill_now(&self) -> &smoke_fill::Fill {
        self.filling.as_ref().expect("a settled cloud").wait()
    }
    /// Takes the size and burn time in force, also for a cloud in the air.
    pub fn tune(&mut self, tuning: &Tuning) {
        self.size = tuning.get(Knob::SmokeRadius);
        self.life = tuning.get(Knob::SmokeSeconds);
    }
    /// Tears a hole that is `ago` seconds old, if it reaches the cloud.
    fn puncture(&mut self, by: Puncture, ago: f32) {
        let born = self.age - ago;
        if born < 0. || ago > 0.1 && by.hole(ago).is_none() {
            return;
        }
        let (a, b) = by.ends();
        let reach = match by {
            Puncture::Bullet(..) => BULLET_HOLE,
            Puncture::Blast(_) => BLAST_HOLE,
        };
        if let Some((low, high)) = self.cloud().map(|c| c.bounds()) {
            let (c, along) = ((low + high) * 0.5, b - a);
            let t = (c - a).dot(along) / along.length_squared().max(1e-6);
            let around = low.distance(c);
            if c.distance(a + along * t.clamp(0., 1.)) > around + reach {
                return;
            }
        }
        let age = self.age;
        self.holes
            .retain(|h| h.by.hole(age - h.born + 0.1).is_some());
        if self.holes.len() >= MAX_HOLES {
            self.holes.remove(0);
        }
        self.holes.push(SmokeHole { by, born });
    }
    /// Keeps the space this cloud was found to fill earlier.
    pub fn keep_fill(&mut self, before: &[Smoke]) {
        if let Some(old) = before.iter().find(|old| old.pos == self.pos) {
            self.filling.clone_from(&old.filling);
            self.before.clone_from(&old.before);
        }
    }
    /// Keeps the holes and the space this cloud had in an older snapshot.
    pub fn inherit(&mut self, before: &mut [Smoke]) {
        self.keep_fill(before);
        if let Some(old) = before.iter_mut().find(|old| old.pos == self.pos) {
            self.holes = std::mem::take(&mut old.holes);
        }
    }
    /// The holes open now.
    pub fn openings(&self) -> impl Iterator<Item = Opening> + '_ {
        self.holes.iter().filter_map(|hole| {
            let (radius, clear) = hole.by.hole(self.age - hole.born)?;
            let (a, b) = hole.by.ends();
            Some(Opening {
                a,
                b,
                radius,
                clear,
                core: match hole.by {
                    Puncture::Bullet(..) => 0.45,
                    Puncture::Blast(_) => 0.7,
                },
            })
        })
    }
    /// Seconds the cloud takes to pour out. A short burn pours and thins
    /// faster, so it still thickens.
    fn pour_seconds(&self) -> f32 {
        SMOKE_POUR_SECONDS.min(self.life / 8.)
    }
    /// Ages the cloud and returns true once it has gone.
    pub fn step(&mut self, dt: f32) -> bool {
        self.age += dt;
        self.age >= self.life
    }
    /// The share of the smoke left: it thins over its last seconds.
    pub fn strength(&self) -> f32 {
        let seconds = SMOKE_THIN_SECONDS.min(self.life / 4.);
        ((self.life - self.age) / seconds).clamp(0., 1.)
    }
    /// How far the smoke has spread through its space: from 0 to `SPREAD`,
    /// where it stays.
    pub fn front(&self) -> f32 {
        SPREAD * (self.age / self.pour_seconds()).clamp(0., 1.).sqrt()
    }
    /// How dense to draw the cloud per metre. A wider one is thinner, so a
    /// look through its middle meets as much smoke at any size.
    pub fn haze(&self) -> f32 {
        self.strength() * SMOKE_RADIUS / self.size
    }
    /// Whether the cloud hides `to` from `from`: the way there holds more
    /// than [`SEE_THROUGH`] metres of thick smoke that no hole opens.
    pub fn blocks(&self, from: Vec3, to: Vec3) -> bool {
        const STEP: f32 = 0.25;
        // The first wisps hide nothing, so nobody waits for the space.
        if self.strength() < 0.5 || self.age < 0.1 {
            return false;
        }
        let Some(filling) = &self.filling else {
            return false;
        };
        let cloud = self.flowing(filling.wait(), self.front());
        let (low, high) = cloud.bounds();
        let Some((enter, leave)) = smoke_fill::crossing(from, to, low, high) else {
            return false;
        };
        let path = to - from;
        let length = path.length() * (leave - enter);
        let steps = (length / STEP).ceil();
        let piece = length / steps;
        let enough = SEE_THROUGH * self.size / SMOKE_RADIUS;
        let holes: Vec<_> = self.openings().collect();
        let mut met = 0.;
        for i in 0..steps as usize {
            let share = enter + (leave - enter) * (i as f32 + 0.5) / steps;
            let at = from + path * share;
            let smoke = worn(cloud.density(at), 0.5);
            if smoke > 0. {
                met += piece * smoke * holes.iter().map(|h| h.keeps(at)).product::<f32>();
                if met > enough {
                    return true;
                }
            }
        }
        false
    }
}

/// What billows leave of smoke `density` thick, where `lump` of one, from 0
/// to 1, drifts by. They fray its thin edge, which then hides nothing.
pub fn worn(density: f32, lump: f32) -> f32 {
    let away = 0.6 * (1. - lump);
    ((density - away) / (1. - away)).max(0.)
}

/// Whether any of `clouds` hides `to` from `from`.
pub fn smoke_hides(clouds: &[Smoke], from: Vec3, to: Vec3) -> bool {
    clouds.iter().any(|s| s.blocks(from, to))
}

/// Whether `from` can see the head `eye` or the torso of a body standing
/// `height` tall on `feet`: no solid, camouflage net, dense smoke or Range
/// hideout shrub in the way.
pub fn body_visible(
    map: &Range,
    smoke: &[Smoke],
    from: Vec3,
    feet: Vec3,
    height: f32,
    eye: Vec3,
) -> bool {
    body_visible_through(map, smoke, from, feet, height, eye, |_| true)
}

/// Let a viewer filter individual exposed samples. A head behind a wall
/// cannot compensate for a torso hidden in leaves.
pub fn body_visible_through(
    map: &Range,
    smoke: &[Smoke],
    from: Vec3,
    feet: Vec3,
    height: f32,
    eye: Vec3,
    mut exposed: impl FnMut(Vec3) -> bool,
) -> bool {
    // A dense shrub can break visual contact without stopping a shot.
    if map.3 == Level::Range && from.distance(eye) > 4. {
        let delta = eye - from;
        for &[x, z] in &map.5.hideouts {
            let center = Vec3::new(x, 1., z);
            let near =
                from + delta * ((center - from).dot(delta) / delta.length_squared()).clamp(0., 1.);
            if near.y < 1.8 && (near - center).with_y(0.).length_squared() < 1.25 {
                return false;
            }
        }
    }
    // Any clear sample counts as visible.
    let candidates = [
        feet + Vec3::Y * height * 0.55,
        eye,
        feet + Vec3::Y * height * 0.3,
    ];
    candidates.into_iter().any(|to| {
        let d = to - from;
        let dist = d.length();
        (dist < 1e-3
            || map.sight_ray(from, d / dist, dist * 0.995).is_none()
                && !map.sight_blocked_by_camo_net(from, to)
                && !smoke_hides(smoke, from, to))
            && exposed(to)
    })
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct GrenadeBlast {
    pub muzzle: Vec3,
    pub flight_seconds: f32,
    pub impact: Vec3,
    pub armed: bool,
    pub distance: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitRole {
    #[default]
    Rifleman,
    Sniper,
    Medic,
    Grenadier,
}

#[derive(Clone, Copy, Debug)]
pub struct RoleSpecs {
    pub label: &'static str,
    pub default_rifle: RifleVariant,
    pub pace_scale: f32,
    pub sway_scale: f32,
    pub medkits: u8,
    pub grenades: u8,
}

impl UnitRole {
    pub const fn specs(self) -> RoleSpecs {
        match self {
            Self::Rifleman => RoleSpecs {
                label: "RIFLEMAN",
                default_rifle: RifleVariant::Service,
                pace_scale: 1.0,
                sway_scale: 1.0,
                medkits: 0,
                grenades: 0,
            },
            Self::Sniper => RoleSpecs {
                label: "SNIPER",
                default_rifle: RifleVariant::SniperBolt,
                pace_scale: 0.94,
                sway_scale: 0.72,
                medkits: 0,
                grenades: 0,
            },
            Self::Medic => RoleSpecs {
                label: "MEDIC",
                default_rifle: RifleVariant::Carbine,
                pace_scale: 1.04,
                sway_scale: 1.0,
                medkits: 3,
                grenades: 0,
            },
            Self::Grenadier => RoleSpecs {
                label: "GRENADIER",
                default_rifle: RifleVariant::Service,
                pace_scale: 0.95,
                sway_scale: 1.06,
                medkits: 0,
                grenades: 4,
            },
        }
    }

    /// Every role, in the order the kit menu lists them (#243).
    pub const ALL: [Self; 4] = [Self::Rifleman, Self::Grenadier, Self::Sniper, Self::Medic];

    /// The rifles this role may carry, its default first (#243).
    pub const fn rifles(self) -> &'static [RifleVariant] {
        match self {
            Self::Rifleman => &[
                RifleVariant::Service,
                RifleVariant::Carbine,
                RifleVariant::Marksman,
                RifleVariant::Suppressed,
            ],
            Self::Sniper => &[
                RifleVariant::SniperBolt,
                RifleVariant::SniperHeavy,
                RifleVariant::Marksman,
                RifleVariant::Suppressed,
            ],
            Self::Medic => &[RifleVariant::Carbine],
            // The M4A1 comes with the rocket launcher (see [`rocket`]).
            Self::Grenadier => &[RifleVariant::Service, RifleVariant::Carbine],
        }
    }

    /// The role's own equipment besides the rifle, frags, smoke and sensor.
    /// Only the Grenadier's depends on the rifle.
    pub fn equipment(self, rifle: RifleVariant) -> String {
        let specs = self.specs();
        if rocket::carried_by(self, rifle) {
            format!("rocket launcher, 1 loaded + {} spare", rocket::SPARES)
        } else if specs.grenades > 0 {
            format!("40mm launcher, {} rounds", specs.grenades)
        } else if specs.medkits > 0 {
            format!("{} medkits", specs.medkits)
        } else {
            String::new()
        }
    }

    pub fn parse(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "rifleman" => Some(Self::Rifleman),
            "sniper" => Some(Self::Sniper),
            "medic" => Some(Self::Medic),
            "grenadier" => Some(Self::Grenadier),
            _ => None,
        }
    }
}

/// Optical cover only. Never used for movement, ballistics or human IFF.
/// Group plants by height and location so most rays skip whole patches.
#[derive(Default)]
pub struct Foliage(Vec<LeafPatch>);

struct LeafPatch {
    min: Vec3,
    max: Vec3,
    plants: Vec<(Affine3A, f32)>,
}

impl Foliage {
    pub fn new(scenery: &[(&str, Transform)]) -> Self {
        let mut leaves = Vec::new();
        for &(name, pose) in scenery {
            // Bottom, top, radius and density at unit scale. A single tuft
            // softens a silhouette; several overlapping tufts can hide it.
            let (low, high, radius, density) = match name {
                "fir" => (6.2, 17.9, 2.45, 1.15),
                "pine" => (7.75, 22.4, 2.8, 1.15),
                "birch" | "birch_leaves" => (2.5, 7.5, 2., 1.1),
                "linden" => (2.6, 7.2, 2.3, 1.3),
                "bush" => (0., 0.82, 0.7, 1.3),
                "hedge" => (0., 0.46, 0.48, 1.25),
                "shrub" => (0., 0.39, 0.34, 1.1),
                "fern" => (0., 0.4, 0.46, 0.65),
                "ground_cover" => (0., 0.10, 0.2, 0.35),
                "grass" => (0., 0.175, 0.10, 0.36),
                "tall_grass" => (0., 0.29, 0.12, 0.58),
                _ => continue,
            };

            let radii = Vec3::new(radius, (high - low) * 0.5, radius) * pose.scale;
            let center = pose.transform_point(Vec3::Y * (high + low) * 0.5);
            let shape = Affine3A::from_scale_rotation_translation(radii, pose.rotation, center);
            let extent = Mat3::from_quat(pose.rotation).abs() * radii;
            leaves.push((center, extent, shape.inverse(), density));
        }
        leaves.sort_unstable_by_key(|(c, _, _, _)| {
            (
                (c.y / 2.).floor() as i32,
                (c.x / 8.).floor() as i32,
                c.z.floor() as i32,
            )
        });
        Self(
            leaves
                .chunks(16)
                .map(|group| {
                    let mut min = Vec3::splat(f32::INFINITY);
                    let mut max = Vec3::splat(f32::NEG_INFINITY);
                    let mut plants = Vec::with_capacity(group.len());
                    for &(center, extent, inverse, density) in group {
                        min = min.min(center - extent);
                        max = max.max(center + extent);
                        plants.push((inverse, density));
                    }
                    LeafPatch { min, max, plants }
                })
                .collect(),
        )
    }

    pub fn depth(&self, from: Vec3, to: Vec3) -> f32 {
        let delta = to - from;
        if delta.length_squared() < 4. {
            return 0.;
        }
        let mut depth = 0.;
        let min = from.min(to);
        let max = from.max(to);
        for patch in &self.0 {
            if patch.min.cmpgt(max).any() || patch.max.cmplt(min).any() {
                continue;
            }
            for &(inverse, density) in &patch.plants {
                // Closest point on the finite sight segment in unit foliage space.
                let start = inverse.transform_point3(from);
                let ray = inverse.transform_vector3(delta);
                let t = (-start.dot(ray) / ray.length_squared()).clamp(0., 1.);
                let overlap = 1. - (start + ray * t).length_squared();
                if overlap > 0. {
                    depth += density * overlap.sqrt();
                    if depth >= 1. {
                        return 1.;
                    }
                }
            }
        }
        depth
    }
}

/// Effective concealment height (metres) for each foliage species across
/// prone (0.68 m), crouched (1.25 m), and standing (1.75 m) stances (Issue #26).
pub fn foliage_concealment_height(name: &str) -> f32 {
    match name {
        "fir" | "pine" | "birch" | "linden" => 4.5,
        "bush" => 1.85,
        "hedge" => 1.45,
        "shrub" => 1.25,
        "tall_grass" => 0.95,
        "fern" => 0.72,
        "grass" => 0.55,
        "ground_cover" => 0.40,
        _ => 0.0,
    }
}

/// Computes 40mm blast damage at `target_feet` with cover occlusion via `map.ray`.
pub fn grenade_blast_damage(map: &Range, blast: Vec3, target_feet: Vec3, target_height: f32) -> u8 {
    blast_damage(
        map,
        blast,
        target_feet,
        target_height,
        0.,
        GRENADE_BLAST_RADIUS,
    )
}

fn blast_damage(
    map: &Range,
    blast: Vec3,
    target_feet: Vec3,
    target_height: f32,
    core: f32,
    radius: f32,
) -> u8 {
    let torso = target_feet + Vec3::Y * (target_height * 0.55);
    let dist = blast.distance(torso);
    if dist >= radius {
        return 0;
    }
    let origin = blast + Vec3::Y * 0.15;
    let delta = torso - origin;
    let len = delta.length();
    if len > 0.1 && map.ray(origin, delta / len, len - 0.08).is_some() {
        return 0;
    }
    let falloff = (dist - core).max(0.) / (radius - core).max(f32::EPSILON);
    (100.0 * (1.0 - falloff)).round().clamp(1., 100.) as u8
}

/// Scoreboard label for a service rifle with the Grenadier kit.
pub const GRENADIER_RIFLE_LABEL: &str = "M16A4 Grenadier";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RifleVariant {
    #[default]
    Service,
    Carbine,
    Marksman,
    SniperBolt,
    SniperHeavy,
    /// The M4A1 with a suppressor and the SOPMOD Block I kit.
    Suppressed,
    /// The M18 in the holster. No role picks it as a rifle; see [`sidearm`].
    Pistol,
}

#[derive(Clone, Copy, Debug)]
pub struct RifleSpecs {
    pub label: &'static str,
    pub capacity: u8,
    pub cooldown: f32,
    pub reload_seconds: f32,
    pub recoil_scale: f32,
    pub ads_speed: f32,
    pub ads_zoom: f32,
    pub auto_capable: bool,
    pub barrel_scale: f32,
    pub scoped: bool,
    /// Works the bolt after every shot: the shooter drops out of the scope
    /// and hip shots spread wide.
    pub bolt_action: bool,
    /// Multiplies the wound a bullet deals; at 1.85 any torso hit is lethal.
    pub damage_scale: f32,
    /// Widest angle, in radians, a round fired from the hip leaves the sight
    /// line. It closes as the sights settle and is gone once they are up
    /// (#196). Bolt-action rifles use [`HIP_SPREAD`] outside the scope.
    pub hip_spread: f32,
    /// Share of [`SCOPE_SWAY`] the picture drifts through this rifle's
    /// optic, held steadier by holding breath; 0 without an optic (#614).
    pub optic_sway: f32,
    /// Share of the damage left at [`FAR_DAMAGE`] and beyond; the loss
    /// starts at `full_damage`.
    pub far_damage: f32,
    /// Share of the usual distance its report carries.
    pub loudness: f32,
    /// Metres within which a clean hit to the head kills, for a weapon whose
    /// damage alone would not.
    pub lethal_head: f32,
    /// Metres within which its bullets deal their full damage.
    pub full_damage: f32,
    /// Bullet speed in metres per second.
    pub muzzle_speed: f32,
    /// Metres at which the sights are zeroed: closer shots strike the aim
    /// point, farther ones fall below it.
    pub zero: f32,
}

/// Metres at which a weaker round has lost all it loses.
pub const FAR_DAMAGE: f32 = 130.;

impl RifleSpecs {
    /// The wound multiplier of a bullet that struck `distance` metres out.
    pub fn power_at(&self, distance: f32) -> f32 {
        let t = ((distance - self.full_damage) / (FAR_DAMAGE - self.full_damage)).clamp(0., 1.);
        self.damage_scale * (1. + (self.far_damage - 1.) * t)
    }
}

impl RifleVariant {
    /// Whether a flashlight clamps to its handguard: every rifle a rifleman
    /// carries, and neither sniper rifle.
    pub const fn takes_light(self) -> bool {
        matches!(
            self,
            Self::Service | Self::Carbine | Self::Marksman | Self::Suppressed
        )
    }

    /// Fires through a suppressor: quiet far off and almost without flash.
    pub const fn suppressed(self) -> bool {
        matches!(self, Self::Suppressed)
    }
    /// How loud its report is at any distance, on top of how soon `loudness`
    /// makes it fade.
    pub const fn report_volume(self) -> f32 {
        if self.suppressed() { 0.85 } else { 1. }
    }
    /// Share of the usual distance at which bots hear its report.
    pub const fn heard_share(self) -> f32 {
        self.specs().loudness * self.report_volume()
    }

    /// A rifle by its label, as in `M82A1` or `m24`, without spaces.
    pub fn parse(token: &str) -> Option<Self> {
        let token: String = token
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        [
            Self::Service,
            Self::Carbine,
            Self::Marksman,
            Self::SniperBolt,
            Self::SniperHeavy,
            Self::Suppressed,
            Self::Pistol,
        ]
        .into_iter()
        .find(|rifle| {
            let label = rifle.specs().label.replace(' ', "").to_ascii_lowercase();
            label == token || label.strip_suffix("sws") == Some(&token)
        })
    }

    pub const fn specs(self) -> RifleSpecs {
        match self {
            Self::Service => RifleSpecs {
                label: "M16A4",
                capacity: MAGAZINE_CAPACITY,
                cooldown: 6. / 64.,
                reload_seconds: RELOAD_SECONDS,
                recoil_scale: 1.0,
                ads_speed: 1.0,
                ads_zoom: 0.51,
                auto_capable: true,
                barrel_scale: 1.0,
                scoped: false,
                optic_sway: 0.,
                bolt_action: false,
                damage_scale: 1.0,
                hip_spread: 0.018,
                far_damage: 1.,
                loudness: 1.,
                lethal_head: 0.,
                full_damage: 30.,
                muzzle_speed: 850.,
                zero: 100.,
            },
            Self::Carbine => RifleSpecs {
                label: "M4A1",
                capacity: 30,
                cooldown: 5. / 64.,
                reload_seconds: 1.35,
                recoil_scale: 1.12,
                ads_speed: 1.25,
                ads_zoom: 0.42,
                auto_capable: true,
                barrel_scale: 0.88,
                scoped: false,
                optic_sway: 0.,
                bolt_action: false,
                damage_scale: 1.0,
                hip_spread: 0.016,
                far_damage: 1.,
                loudness: 1.,
                lethal_head: 0.,
                full_damage: 30.,
                muzzle_speed: 850.,
                zero: 100.,
            },
            Self::Marksman => RifleSpecs {
                label: "MK12",
                capacity: 10,
                cooldown: 14. / 64.,
                reload_seconds: 1.65,
                recoil_scale: 0.72,
                ads_speed: 0.82,
                ads_zoom: 0.68,
                auto_capable: false,
                barrel_scale: 1.14,
                scoped: false,
                optic_sway: 0.6,
                bolt_action: false,
                damage_scale: 1.0,
                hip_spread: 0.021,
                far_damage: 1.,
                loudness: 1.,
                lethal_head: 0.,
                full_damage: 30.,
                muzzle_speed: 850.,
                zero: 100.,
            },
            Self::SniperBolt => RifleSpecs {
                label: "M24 SWS",
                capacity: 5,
                cooldown: 76. / 64.,
                reload_seconds: 2.15,
                recoil_scale: 1.45,
                ads_speed: 0.68,
                ads_zoom: 0.84,
                auto_capable: false,
                barrel_scale: 1.26,
                scoped: true,
                optic_sway: 1.,
                bolt_action: true,
                damage_scale: 1.85,
                hip_spread: HIP_SPREAD,
                far_damage: 1.,
                loudness: 1.,
                lethal_head: 0.,
                full_damage: 30.,
                muzzle_speed: 850.,
                zero: 100.,
            },
            Self::SniperHeavy => RifleSpecs {
                label: "M82A1",
                capacity: 10,
                cooldown: 42. / 64.,
                reload_seconds: 2.60,
                recoil_scale: 2.15,
                ads_speed: 0.54,
                ads_zoom: 0.90,
                auto_capable: false,
                barrel_scale: 1.38,
                scoped: true,
                optic_sway: 1.,
                bolt_action: false,
                damage_scale: 2.2,
                hip_spread: 0.035,
                far_damage: 1.,
                loudness: 1.,
                lethal_head: 0.,
                full_damage: 30.,
                muzzle_speed: 850.,
                zero: 100.,
            },
            Self::Suppressed => RifleSpecs {
                label: "M4A1 SOPMOD",
                capacity: 30,
                cooldown: 5. / 64.,
                reload_seconds: 1.35,
                // The price of a quiet rifle: more kick than the M4A1, and a
                // heavier muzzle that is 10% slower to aim.
                recoil_scale: 1.25,
                ads_speed: 1.125,
                ads_zoom: 0.51,
                auto_capable: true,
                barrel_scale: 1.0,
                scoped: false,
                optic_sway: 0.,
                bolt_action: false,
                damage_scale: 1.0,
                hip_spread: 0.020,
                far_damage: 0.85,
                loudness: 0.3,
                lethal_head: f32::INFINITY,
                full_damage: 60.,
                muzzle_speed: 850.,
                zero: 100.,
            },
            Self::Pistol => RifleSpecs {
                label: "M18",
                capacity: 17,
                cooldown: 9. / 64.,
                reload_seconds: 1.25,
                recoil_scale: 0.9,
                ads_speed: 1.7,
                ads_zoom: 0.36,
                auto_capable: false,
                barrel_scale: 1.0,
                scoped: false,
                optic_sway: 0.,
                bolt_action: false,
                // Any two hits to the torso kill within `full_damage`.
                damage_scale: 0.92,
                hip_spread: 0.02,
                far_damage: 0.5,
                loudness: 0.75,
                lethal_head: 50.,
                full_damage: 30.,
                muzzle_speed: 375.,
                zero: 25.,
            },
        }
    }
}

/// The weapon a soldier holds: the role's rifle, a frag grenade, the
/// grenadier's 40mm launcher or a smoke grenade. The trigger fires whichever
/// is in hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WeaponSlot {
    #[default]
    Rifle,
    Frag,
    Launcher,
    Smoke,
    /// A motion sensor to set down (#209).
    Sensor,
    /// Binoculars, carried by everyone (#680): aim looks through them with a
    /// rangefinder, and the trigger marks the aimed spot for the team.
    Binoculars,
    /// The grenadier's shoulder-fired rocket launcher (see [`rocket`]).
    Rocket,
    /// The M18 everyone carries (see [`sidearm`]).
    Pistol,
}
impl WeaponSlot {
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub const ALL: [Self; 8] = [
        Self::Rifle,
        Self::Pistol,
        Self::Frag,
        Self::Launcher,
        Self::Rocket,
        Self::Smoke,
        Self::Sensor,
        Self::Binoculars,
    ];
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Rifle => "RIFLE",
            Self::Frag => "FRAG",
            Self::Launcher => "40MM",
            Self::Smoke => "SMOKE",
            Self::Sensor => "SENSOR",
            Self::Binoculars => "BINOCULARS",
            Self::Rocket => "ROCKET",
            Self::Pistol => "M18",
        }
    }
}

#[cfg_attr(not(feature = "client"), allow(dead_code))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AmmoReadout {
    pub in_magazine: u8,
    pub capacity: u8,
    pub reserve: Option<u16>,
    pub reloading: bool,
    /// The weapon the count belongs to.
    pub held: WeaponSlot,
}
// Walk-in brush on alternating sides of the lanes. The open rear of each
// pocket lets a player settle behind its leaves without clipping a trunk.
#[cfg(any(test, feature = "test-support"))]
pub const HIDEOUTS: [(f32, f32); 7] = [
    (-7.8, -6.0),
    (7.4, -12.0),
    (-6.6, -21.0),
    (9.1, -40.0),
    (-10.0, -54.0),
    (7.8, -64.0),
    (11.4, -83.0),
];

pub const MUZZLE: Vec3 = Vec3::new(0., -0.075, -0.78);
/// A shot leaves this far above the visible barrel, so a level shot over a
/// windowsill just below the sight line clears it. The rifle model and its
/// flash stay at the visible barrel.
pub const SHOT_LIFT: f32 = 0.05;
#[cfg(any(test, feature = "test-support"))]
pub const BOARDS: [(f32, f32); 4] = [(0., 10.), (-3., 25.), (5., 50.), (-7.5, 100.)];
#[derive(Clone)]
pub struct Solid {
    pub name: &'static str,
    /// What a round striking it meets.
    pub material: material::Material,
    pub pose: Transform,
    pub size: Vec3,
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub color: u32,
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub collision_only: bool,
    pub collider: Collider,
    /// Retains the index of a removed map object's collision box.
    pub disabled: bool,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Level {
    #[default]
    Range,
    Embassy,
    Castle,
}

impl Level {
    /// Build the live `Range` from the validated on-disk map. Panics
    /// loudly with the underlying I/O or parse error — the runtime has
    /// no silent fallback to the Rust builders, so a missing or bad
    /// `assets/maps/<id>.map.json` is a fatal install problem rather
    /// than a divergence between server and client.
    pub fn build(self) -> Range {
        maps::load(self).unwrap_or_else(|e| {
            panic!(
                "failed to load {}: {e}. Reinstall the preview or run \
                 --update-assets to restore the file.",
                maps::path(self).display()
            )
        })
    }

    /// SHA256 of the exact bytes of `assets/maps/<level>.map.json`. The
    /// client and server compare this on handshake to detect mismatched
    /// map revisions. Because `build` and `spawn` parse the same bytes,
    /// a matching revision guarantees matching layout and spawn tables.
    pub fn revision(self) -> std::io::Result<[u8; 32]> {
        maps::revision(self)
    }

    /// Resolve a player spawn from the validated on-disk map. Panics
    /// with the same install-error message as `build` on failure.
    pub fn spawn(self, slot: usize) -> Player {
        let (x, z, yaw) = maps::spawn(self, slot).unwrap_or_else(|e| {
            panic!(
                "failed to load spawn {slot} from {}: {e}. Reinstall \
                 the preview or run --update-assets to restore the file.",
                maps::path(self).display()
            )
        });
        let feet = maps::load(self)
            .ok()
            .and_then(|map| map.spawn_point(x, z))
            .unwrap_or(vec3(x, 0., z));
        Player {
            feet,
            yaw,
            ..default()
        }
    }
}

#[derive(Resource, Default)]
pub struct Range(
    pub Vec<Solid>,
    pub Vec<(&'static str, Transform)>,
    pub [Health; 4],
    pub Level,
    pub Option<[u8; 32]>,
    #[cfg_attr(not(feature = "client"), allow(dead_code))] pub maps::MapDetails,
    /// Spatial index over `.0` (#158). Move solids through [`Range::solids_mut`].
    pub solid_index::SolidIndex,
);
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Hit {
    pub surface: usize,
    #[serde(skip)]
    pub name: &'static str,
    /// Restored with `name` from the receiver's map.
    #[serde(skip)]
    pub material: material::Material,
    pub point: Vec3,
    pub normal: Vec3,
}
impl Range {
    /// The map's name for players: `River` for an upload that plays in the
    /// Castle slot, or the slot's name when the map has no id.
    pub fn title(&self) -> String {
        let mut chars = self.5.name.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => format!("{:?}", self.3),
        }
    }
    /// A box solid, for tests and the hit registration audit (#162).
    #[cfg(any(test, feature = "test-support", feature = "client"))]
    pub fn block(&mut self, name: &'static str, p: Vec3, size: Vec3, color: u32) {
        self.0.push(Solid {
            name,
            material: material::Material::named(name),
            pose: Transform::from_translation(p),
            size,
            color,
            collision_only: false,
            disabled: false,
            collider: Collider::cuboid(size.x, size.y, size.z),
        });
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn layout() -> Self {
        maps::fixture(Level::Range).to_range(Level::Range).unwrap()
    }
    pub fn plate_x(seconds: f32) -> f32 {
        4. + 1.2 * (seconds * 1.35).sin()
    }
    /// The solids, for code that moves or edits them. Drops the spatial
    /// index, which the next query rebuilds. Adding or removing solids
    /// through `.0` is also safe; moving one there is not.
    pub fn solids_mut(&mut self) -> &mut Vec<Solid> {
        self.6.clear();
        &mut self.0
    }
    pub fn move_plate(&mut self, seconds: f32) -> Vec3 {
        // The plate stays out of the index, so it can move without a rebuild.
        if self.3 != Level::Range {
            return Vec3::ZERO;
        }
        let Some(plate) = self.0.iter_mut().find(|s| s.name == "moving plate") else {
            return Vec3::ZERO;
        };
        plate.pose.translation.x = Self::plate_x(seconds);
        plate.pose.translation
    }
    /// The name of a hit's surface. Terrain and per-material collision trimesh
    /// categories (`stone`, `grass`, `dirt`, `wood`, `metal`, `glass`) follow the solids.
    pub fn surface_name(&self, surface: usize) -> Option<&'static str> {
        match surface.checked_sub(self.0.len()) {
            None => Some(self.0[surface].name),
            Some(0) => self.5.terrain.as_ref().map(|_| "ground"),
            Some(n) if (1..=maps::PHYSICAL_SURFACES.len()).contains(&n) => self
                .5
                .collision_trimesh
                .as_ref()
                .map(|_| maps::PHYSICAL_SURFACES[n - 1]),
            Some(_) => None,
        }
    }
    /// The material of a hit's surface, as [`Range::surface_name`] names it.
    pub fn surface_material(&self, surface: usize) -> Option<material::Material> {
        match self.0.get(surface) {
            Some(s) => Some(s.material),
            None => self.surface_name(surface).map(material::Material::named),
        }
    }
    /// Returns the climbable ladder currently within grab reach of `feet` (#113).
    pub fn active_ladder(&self, feet: Vec3) -> Option<&maps::Ladder> {
        self.5.ladders.iter().find(|l| {
            let y_ok = feet.y >= l.base.y - 0.15 && feet.y <= l.base.y + l.height + 0.35;
            if !y_ok {
                return false;
            }
            let rel = Vec2::new(feet.x - l.base.x, feet.z - l.base.z);
            let fwd = rel.dot(l.normal); // distance outward from ladder face
            let lat = (rel - l.normal * fwd).length();
            (-0.45..=0.90).contains(&fwd) && lat <= 0.55
        })
    }
    /// How high a player at `feet` steps up without jumping: [`MAX_STEP_UP`],
    /// or up to the top of a step zone round them.
    fn step_reach(&self, feet: Vec3) -> f32 {
        let zones = self.5.step_zones.iter();
        zones
            .filter_map(|z| z.reach(feet))
            .fold(MAX_STEP_UP, f32::max)
    }
    /// Physical surface directly underneath `feet`, used for footsteps and jump landings (#94).
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub fn ground_surface(&self, feet: Vec3) -> Option<&'static str> {
        self.ground_hit(feet).map(|h| h.name)
    }
    pub fn ground_hit(&self, feet: Vec3) -> Option<Hit> {
        self.ray(feet + Vec3::Y * 0.15, Vec3::NEG_Y, 0.45)
    }
    pub fn ray(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<Hit> {
        let mut hit = self.ray_solids_indexed(origin, dir, limit);
        if let Some(terrain) = &self.5.terrain {
            let max_dist = hit.map_or(limit, |h| origin.distance(h.point));
            if let Some((distance, normal)) = terrain.cast_ray(origin, dir, max_dist) {
                hit = Some(Hit {
                    surface: self.0.len(),
                    name: "ground",
                    material: material::Material::named("ground"),
                    point: origin + dir * distance,
                    normal,
                });
            }
        }
        if let Some(trimesh) = &self.5.collision_trimesh {
            use avian3d::parry::math::Pose;
            use avian3d::parry::query::Ray;
            let max_dist = hit.map_or(limit, |h| origin.distance(h.point));
            if let Some(inter) = trimesh.shape_scaled().cast_ray_and_get_normal(
                &Pose::IDENTITY,
                &Ray::new(origin.into(), dir.into()),
                max_dist,
                true,
            ) {
                let raw_normal: Vec3 = inter.normal.into();
                // Imported trimeshes can contain mixed triangle winding; orient the
                // hit normal back toward the ray origin so walkable slopes stay valid.
                let normal = if raw_normal.dot(dir) > 0. {
                    -raw_normal
                } else {
                    raw_normal
                };
                let tri_mats = &self.5.collision_tri_materials;
                // Parry reports the triangle hit as the sub-shape.
                let mat_name = match tri_mats.len() {
                    0 => "stone",
                    n => tri_mats[inter.subshape as usize % n],
                };
                let mat_offset = maps::PHYSICAL_SURFACES
                    .iter()
                    .position(|&m| m == mat_name)
                    .unwrap_or(0)
                    + 1;
                hit = Some(Hit {
                    surface: self.0.len() + mat_offset,
                    name: mat_name,
                    material: material::Material::named(mat_name),
                    point: origin + dir * inter.time_of_impact,
                    normal,
                });
            }
        }
        hit
    }
    /// The first collision mesh face a ray meets within `depth` after
    /// entering the mesh at `entry`: the far side of the cover it entered.
    /// None when no face lies within `depth`, as inside thick cover.
    pub fn collision_mesh_exit(&self, entry: Vec3, dir: Vec3, depth: f32) -> Option<Vec3> {
        use avian3d::parry::math::Pose;
        use avian3d::parry::query::Ray;
        // Start just past the entry face so the ray does not find it again.
        const SKIN: f32 = 0.0005;
        let trimesh = self.5.collision_trimesh.as_ref()?;
        let start = entry + dir * SKIN;
        let distance = trimesh.shape_scaled().cast_ray(
            &Pose::IDENTITY,
            &Ray::new(start.into(), dir.into()),
            depth - SKIN,
            false,
        )?;
        Some(start + dir * distance)
    }
    /// Camouflage nets break visual sightlines beyond 8 m without stopping
    /// bullets or blocking player movement (Issue #20).
    pub fn sight_blocked_by_camo_net(&self, from: Vec3, to: Vec3) -> bool {
        let delta = to - from;
        let dist = delta.length();
        if dist <= 8.0 {
            return false;
        }
        let dir = delta / dist;
        for (name, pose) in &self.1 {
            if *name != "camo_net" {
                continue;
            }
            let inv_rot = pose.rotation.inverse();
            let half = Vec3::new(2.2, 1.15, 2.2) * pose.scale.abs().max(Vec3::splat(0.25));
            let center = pose.translation + pose.rotation * Vec3::new(0., half.y, 0.);
            let local_origin = inv_rot * (from - center);
            let local_dir = inv_rot * dir;
            let mut tmin = 0.0f32;
            let mut tmax = dist;
            let mut hit = true;
            for axis in 0..3 {
                let o = local_origin[axis];
                let d = local_dir[axis];
                let h = half[axis];
                if d.abs() < 1e-6 {
                    if o.abs() > h {
                        hit = false;
                        break;
                    }
                } else {
                    let t1 = (-h - o) / d;
                    let t2 = (h - o) / d;
                    tmin = tmin.max(t1.min(t2));
                    tmax = tmax.min(t1.max(t2));
                    if tmin > tmax {
                        hit = false;
                        break;
                    }
                }
            }
            if hit {
                return true;
            }
        }
        false
    }
    /// On converted maps a ray from the sky can hit a roof. Start a
    /// standing height below it to skip the roof slab. Never descend to
    /// the distant support plane below the playable map.
    fn indoor_floor(&self, roof: Vec3) -> Option<Vec3> {
        let hit = self.ray(
            roof - Vec3::Y * STAND_HEIGHT,
            Vec3::NEG_Y,
            ROOF_SPAN - STAND_HEIGHT,
        )?;
        (hit.normal.y > WALKABLE_NORMAL_Y && self.fits(hit.point, STAND_HEIGHT))
            .then_some(hit.point)
    }

    /// Ring sites stay at their own coordinates. Skip a roof even when
    /// it is level with the original spawn.
    pub fn spawn_height(&self, x: f32, z: f32) -> Option<f32> {
        let y = self.surface_height(x, z)?;
        if self.5.collision_trimesh.is_some()
            && let Some(floor) = self.indoor_floor(vec3(x, y, z))
        {
            return Some(floor.y);
        }
        Some(y)
    }

    /// Docks has a spawn directly over a solid part of a warehouse (#873).
    /// Try the first respawn ring under the same flat roof before using
    /// the top. An adjacent street or a different roof cannot move a spawn.
    pub fn spawn_point(&self, x: f32, z: f32) -> Option<Vec3> {
        let top = vec3(x, self.surface_height(x, z)?, z);
        if self.5.collision_trimesh.is_none() {
            return Some(top);
        }
        if let Some(floor) = self.indoor_floor(top) {
            return Some(floor);
        }
        // A crate can be walkable too. Prefer the lowest clear landing.
        let mut best = top;
        for step in 0..8 {
            let angle = step as f32 * std::f32::consts::FRAC_PI_4;
            let near = top + vec3(angle.cos(), 0., angle.sin()) * 8.;
            if let Some(y) = self.surface_height(near.x, near.z)
                && (y - top.y).abs() < 0.05
                && let Some(floor) = self.indoor_floor(near.with_y(y))
                && floor.y < best.y
            {
                best = floor;
            }
        }
        Some(best)
    }

    #[allow(dead_code)]
    pub fn surface_height(&self, x: f32, z: f32) -> Option<f32> {
        self.ray(
            Vec3::new(x, maps::MAX_COORD * 0.5, z),
            Vec3::NEG_Y,
            maps::MAX_COORD,
        )
        .filter(|h| h.normal.y > WALKABLE_NORMAL_Y)
        .map(|h| h.point.y)
    }
    fn inverse_dir(dir: Vec3) -> Vec3 {
        let inv = |d: f32| {
            if d.abs() > 1e-8 {
                1. / d
            } else {
                f32::INFINITY
            }
        };
        Vec3::new(inv(dir.x), inv(dir.y), inv(dir.z))
    }
    /// Where a ray meets one solid within `best`, after a world-space AABB
    /// slab reject that saves the Parry3D cuboid cast.
    fn ray_solid(s: &Solid, origin: Vec3, dir: Vec3, inv: Vec3, best: f32) -> Option<(f32, Vec3)> {
        if s.disabled {
            return None;
        }
        solid_index::tested();
        let extent = if s.pose.rotation == Quat::IDENTITY {
            s.size * 0.5
        } else {
            Mat3::from_quat(s.pose.rotation).abs() * (s.size * 0.5)
        };
        let min = s.pose.translation - extent;
        let max = s.pose.translation + extent;
        let t1 = (min - origin) * inv;
        let t2 = (max - origin) * inv;
        let tmin = t1.min(t2).max_element().max(0.);
        let tmax = t1.max(t2).min_element().min(best);
        if tmin > tmax {
            return None;
        }
        s.collider
            .cast_ray(s.pose.translation, s.pose.rotation, origin, dir, best, true)
    }
    /// The nearest solid a ray meets within `limit`, testing every solid. On
    /// equal distances the later solid wins.
    pub fn ray_solids(solids: &[Solid], origin: Vec3, dir: Vec3, limit: f32) -> Option<Hit> {
        let inv = Self::inverse_dir(dir);
        let mut best = limit;
        let mut hit = None;
        for (surface, s) in solids.iter().enumerate() {
            if let Some((distance, normal)) = Self::ray_solid(s, origin, dir, inv, best) {
                best = distance;
                hit = Some(Hit {
                    surface,
                    name: s.name,
                    material: s.material,
                    point: origin + dir * distance,
                    normal,
                });
            }
        }
        hit
    }
    /// [`Range::ray_solids`] through the spatial index: the same hit, testing
    /// only the solids along the ray (#158).
    ///
    /// The grid hands out solids in ray order, but which of several solids
    /// at the same distance the full scan picks depends on its index order.
    /// So the walk only collects every solid hit within a hair of the
    /// nearest distance, and the full scan's own pass then runs over those.
    pub fn ray_solids_indexed(&self, origin: Vec3, dir: Vec3, limit: f32) -> Option<Hit> {
        /// How far past the nearest hit a solid still counts as a contender.
        const SLACK: f32 = 1e-3;
        let inv = Self::inverse_dir(dir);
        let hit = HITS.with_borrow_mut(|hits| {
            hits.clear();
            let mut nearest = limit;
            self.6.grid(&self.0).along(origin, dir, limit, |i| {
                let s = &self.0[i as usize];
                let reach = (nearest + SLACK).min(limit);
                if let Some((distance, _)) = Self::ray_solid(s, origin, dir, inv, reach) {
                    nearest = nearest.min(distance);
                    hits.push(i);
                }
                nearest
            });
            hits.sort_unstable();
            hits.dedup();
            let mut best = limit;
            let mut hit = None;
            for &i in hits.iter() {
                let s = &self.0[i as usize];
                if let Some((distance, normal)) = Self::ray_solid(s, origin, dir, inv, best) {
                    best = distance;
                    hit = Some(Hit {
                        surface: i as usize,
                        name: s.name,
                        material: s.material,
                        point: origin + dir * distance,
                        normal,
                    });
                }
            }
            hit
        });
        #[cfg(test)]
        {
            let full = Self::ray_solids(&self.0, origin, dir, limit);
            assert_eq!(
                hit.map(|h| (h.surface, h.point, h.normal)),
                full.map(|h| (h.surface, h.point, h.normal)),
                "indexed ray from {origin} along {dir} within {limit}"
            );
        }
        hit
    }
    pub fn shoot(&self, eye: Vec3, rot: Quat, offset: Vec3) -> Shot {
        let forward = rot * Vec3::NEG_Z;
        let sight = self.ray(eye, forward, 250.);
        let aim = sight.map_or(eye + forward * 250., |h| h.point);
        let barrel = rot * offset;
        let obstruction = self.ray(eye, barrel.normalize(), barrel.length());
        let muzzle = eye + barrel;
        // Keep the zero on the target plane as the reticle passes its edge.
        // Otherwise a near miss switches the zero to the distant backstop.
        let mut distance = eye.distance(aim);
        if forward.z < -0.001 && !sight.is_some_and(|h| matches!(h.name, "board" | "moving plate"))
        {
            for board in self
                .0
                .iter()
                .filter(|s| matches!(s.name, "board" | "moving plate"))
            {
                let front = board.pose.translation.z + board.size.z * 0.5;
                let t = (front - eye.z) / forward.z;
                if t > 1. && t < distance {
                    let local = (eye + forward * t - board.pose.translation).abs();
                    let margin = board.size * 0.5 + Vec3::splat(0.18);
                    if local.x < margin.x && local.y < margin.y {
                        distance = t;
                    }
                }
            }
        }
        let direction = (eye + forward * distance - muzzle).normalize_or_zero();
        // Very close sight obstructions can be behind the muzzle.
        let hit = obstruction.or_else(|| {
            if direction.dot(forward) <= 0. {
                sight
            } else {
                self.ray(muzzle, direction, 250.)
            }
        });
        Shot {
            strike: None,
            tracer: false,
            eye,
            end: muzzle + direction * 250.,
            aim,
            muzzle: obstruction.map_or(muzzle, |h| h.point),
            hit,
            entry: None,
        }
    }
    /// Moves a player capsule from `from` to `to` in steps of at most
    /// [`MAX_SWEEP_STEP`]. Returns the last clear position before the first
    /// overlap, or None when the whole path is clear.
    pub fn sweep(&self, from: Vec3, to: Vec3, height: f32) -> Option<Vec3> {
        let steps = (from.distance(to) / MAX_SWEEP_STEP).ceil().max(1.) as usize;
        let mut clear = from;
        for i in 1..=steps {
            let at = from.lerp(to, i as f32 / steps as f32);
            if self.overlaps(at, height) {
                return Some(clear);
            }
            clear = at;
        }
        None
    }
    pub fn overlaps(&self, feet: Vec3, height: f32) -> bool {
        self.blocker(feet, height).is_some()
    }
    /// Whether a player may walk to `feet`. On the Range, players stay
    /// inside a fixed area around the firing lanes.
    pub fn in_bounds(&self, feet: Vec3) -> bool {
        self.3 != Level::Range || (feet.x.abs() < 22. && (-107.0..12.).contains(&feet.z))
    }

    /// Whether a body of `height` can stand at `feet` without touching
    /// anything. The floor it stands on does not count.
    pub fn fits(&self, feet: Vec3, height: f32) -> bool {
        !self.overlaps(feet + Vec3::Y * GROUND_CLEARANCE, height)
    }
    /// What a standing body of `height` at `feet` would intersect, checked in
    /// the same order and with the same tests as [`Range::overlaps`] (#181).
    pub fn blocker(&self, feet: Vec3, height: f32) -> Option<Blocker> {
        let body = Collider::capsule(PLAYER_RADIUS, height - 2. * PLAYER_RADIUS);
        let center = feet + Vec3::Y * height * 0.5;
        if let Some(terrain) = &self.5.terrain
            && terrain.overlaps_capsule(feet, height, PLAYER_RADIUS)
        {
            return Some(Blocker::Terrain);
        }
        // Leave a millimetre at mesh seams so rounding at a wall cannot
        // trap a player taking the next step parallel to it.
        if let Some(trimesh) = &self.5.collision_trimesh
            && avian3d::collision::collider::contact_query::intersection_test(
                &Collider::capsule(PLAYER_RADIUS + 0.001, height - 2. * PLAYER_RADIUS),
                center,
                Quat::IDENTITY,
                trimesh,
                Vec3::ZERO,
                Quat::IDENTITY,
            )
            .unwrap_or(false)
        {
            return Some(Blocker::CollisionMesh);
        }
        let walls = &self.5.player_walls;
        if walls.iter().any(|w| w.touches(feet, height, PLAYER_RADIUS)) {
            return Some(Blocker::PlayerWall);
        }
        let index = self.first_touching(&body, center, height);
        #[cfg(test)]
        assert_eq!(
            index,
            self.0
                .iter()
                .position(|s| Self::body_touches(s, &body, center, height)),
            "indexed overlap at {feet} for height {height}"
        );
        let index = index?;
        Some(Blocker::Solid(index, self.0[index].name))
    }
    /// Test one solid even if terrain or another solid also blocks the body.
    pub fn solid_overlaps(&self, index: usize, feet: Vec3, height: f32) -> bool {
        let body = Collider::capsule(PLAYER_RADIUS, height - 2. * PLAYER_RADIUS);
        let center = feet + Vec3::Y * height * 0.5;
        self.0
            .get(index)
            .is_some_and(|s| Self::body_touches(s, &body, center, height))
    }

    /// Whether a standing body of `height` centred at `center` meets solid
    /// `s`, after a bounding-box reject.
    fn body_touches(s: &Solid, body: &Collider, center: Vec3, height: f32) -> bool {
        if s.disabled {
            return false;
        }
        solid_index::tested();
        let relative = s.pose.translation - center;
        let extent = Mat3::from_quat(s.pose.rotation).abs() * (s.size * 0.5);
        if relative.x.abs() > extent.x + PLAYER_RADIUS
            || relative.z.abs() > extent.z + PLAYER_RADIUS
            || relative.y.abs() > extent.y + height * 0.5
        {
            return false;
        }
        avian3d::collision::collider::contact_query::intersection_test(
            body,
            center,
            Quat::IDENTITY,
            &s.collider,
            s.pose.translation,
            s.pose.rotation,
        )
        .unwrap_or(true)
    }
    /// The first solid a standing body touches, testing every solid: the
    /// scan [`Range::blocker`] replaced, kept for tests and benchmarks.
    #[cfg(any(test, feature = "test-support"))]
    pub fn solid_blocker_exhaustive(&self, feet: Vec3, height: f32) -> Option<usize> {
        let body = Collider::capsule(PLAYER_RADIUS, height - 2. * PLAYER_RADIUS);
        let center = feet + Vec3::Y * height * 0.5;
        self.0
            .iter()
            .position(|s| Self::body_touches(s, &body, center, height))
    }
    /// The solid part of [`Range::blocker`] through the index.
    #[cfg(any(test, feature = "test-support"))]
    pub fn solid_blocker_indexed(&self, feet: Vec3, height: f32) -> Option<usize> {
        let body = Collider::capsule(PLAYER_RADIUS, height - 2. * PLAYER_RADIUS);
        self.first_touching(&body, feet + Vec3::Y * height * 0.5, height)
    }
    /// The first solid in list order that the body touches, as a full scan
    /// finds it, testing only the solids the index places near the body (#158).
    fn first_touching(&self, body: &Collider, center: Vec3, height: f32) -> Option<usize> {
        let reach = Vec2::splat(PLAYER_RADIUS);
        NEAR.with_borrow_mut(|near| {
            self.6
                .grid(&self.0)
                .near(center.xz() - reach, center.xz() + reach, near);
            near.iter()
                .map(|&i| i as usize)
                .find(|&i| Self::body_touches(&self.0[i], body, center, height))
        })
    }
}
thread_local! {
    /// Scratch list of contending solids for [`Range::ray_solids_indexed`].
    static HITS: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Scratch list of nearby solids for [`Range::blocker`].
    static NEAR: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// The part of a map that occupies a body's space (#181).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocker {
    Terrain,
    CollisionMesh,
    /// Index into the built world's solids, which include scenery collision, and its name.
    Solid(usize, &'static str),
    /// An invisible wall that only players meet.
    PlayerWall,
}
impl std::fmt::Display for Blocker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Blocker::Terrain => f.write_str("the terrain"),
            Blocker::CollisionMesh => f.write_str("the collision mesh"),
            Blocker::Solid(i, name) => write!(f, "solid {i} '{name}'"),
            Blocker::PlayerWall => f.write_str("a player wall"),
        }
    }
}
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Shot {
    /// Whether this round carries a visible tracer.
    pub tracer: bool,
    pub strike: Option<Strike>,
    pub eye: Vec3,
    pub aim: Vec3,
    pub end: Vec3,
    pub muzzle: Vec3,
    pub hit: Option<Hit>,
    /// The first surface the bullet passed through, if any.
    pub entry: Option<Hit>,
}
#[derive(Resource, Clone, serde::Serialize, serde::Deserialize)]
pub struct Player {
    pub health: Health,
    pub stride: f32,
    pub sway_time: f32,
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub height: f32,
    pub prone: bool,
    /// Body heading while prone, independent of the direction of aim.
    pub prone_yaw: f32,
    pub jog: bool,
    /// Whether the last step on the ground was a sprint: the key alone may
    /// only strafe, back away or hold breath.
    pub sprinting: bool,
    /// Held shuffle walk: a slow, careful step that barely makes a sound (#208).
    pub shuffle: bool,
    pub speed: Vec3,
    pub ads: f32,
    pub lean: f32,
    pub lean_speed: f32,
    pub kick: f32,
    pub velocity: f32,
    pub ammo: u8,
    /// Position in the three-round tracer cadence.
    pub tracer_phase: u8,
    pub cooldown: f32,
    pub reload: f32,
    pub recoil: f32,
    pub burst: f32,
    pub calibration: bool,
    /// An admin flying through walls to inspect the map (#616). The server
    /// grants it only to admins and keeps the flier out of other soldiers'
    /// view, aim and harm. A full server's snapshot has no byte to spare, so
    /// it stays off the wire: the client follows its acknowledged inputs.
    #[serde(skip)]
    pub noclip: bool,
    /// The rifle's flashlight is lit. Poses tell the others; the player's own
    /// client knows, so it needs no room beside the rest of the snapshot.
    #[serde(skip)]
    pub torch: bool,
    /// The speeds and distances in force. The server tells each client once,
    /// outside the snapshot.
    #[serde(skip)]
    pub tuning: Tuning,
    /// An admin testing with ammunition and utility that never run out.
    #[serde(skip)]
    pub endless: bool,
    #[serde(skip)]
    pub last: Option<Shot>,
    /// On a ladder this tick (#517). Movement sets it on the server and in
    /// the client's prediction alike, so it needs no room on the wire.
    #[serde(skip)]
    pub climbing: bool,
    /// Local footstep cadence survives prediction replay on the client.
    #[serde(skip)]
    pub steps: f32,
    pub flash: f32,
    /// Rounds in the firearm not in use: the pistol's, or the rifle's while
    /// the pistol is in hand (see [`sidearm`]).
    pub holstered: u8,
    /// Seconds the holstered firearm still needed before it could fire.
    pub holstered_cooldown: f32,
    /// Set at takeoff and cleared by the landing it causes.
    pub jumped: bool,
    /// Seconds left to regain balance after landing a jump.
    pub recovery: f32,
    // The loadout rides in every snapshot: the server owns it, and a client
    // that rebuilt its player without it fell back to a Rifleman with no
    // 40mm rounds, so the launcher could never be selected (#210).
    pub rifle: RifleVariant,
    pub role: UnitRole,
    pub medkits: u8,
    pub grenades: u8,
    pub grenade_reload: f32,
    /// A round is locked onto the rocket launcher.
    pub rocket_loaded: bool,
    /// Spare rockets on the back.
    pub rockets: u8,
    /// Seconds left to change the rocket, zero when not reloading.
    pub rocket_reload: f32,
    /// Frag grenades left this life.
    pub frags: u8,
    pub frag_cooldown: f32,
    /// Seconds the trigger has been held to build a grenade throw, capped at
    /// [`THROW_CHARGE_SECONDS`]; zero when no throw is building.
    pub charge: f32,
    /// Smoke grenades left this life.
    pub smokes: u8,
    /// Motion sensors left this life (#209).
    pub sensors: u8,
    /// The weapon in hand.
    pub slot: WeaponSlot,
    /// Seconds left to bring the weapon in hand up after a switch.
    pub equip: f32,
    /// Seconds of held breath left.
    pub breath: f32,
    /// Holding breath this tick, which steadies the scope.
    pub steady: bool,
    /// The bolt was worked after a shot; aim stays off the scope until the
    /// aim button is released and pressed again.
    pub rechamber: bool,
}
impl Default for Player {
    fn default() -> Self {
        Self {
            health: default(),
            stride: 0.,
            sway_time: 0.,
            feet: Vec3::ZERO,
            yaw: 0.,
            pitch: 0.,
            height: STAND_HEIGHT,
            prone: false,
            prone_yaw: 0.,
            jog: false,
            sprinting: false,
            shuffle: false,
            speed: Vec3::ZERO,
            ads: 0.,
            torch: false,
            climbing: false,
            lean: 0.,
            lean_speed: 0.,
            kick: 0.,
            velocity: 0.,
            ammo: MAGAZINE_CAPACITY,
            tracer_phase: 0,
            cooldown: 0.,
            reload: 0.,
            recoil: 0.,
            burst: 0.,
            calibration: false,
            noclip: false,
            tuning: Tuning::default(),
            endless: false,
            last: None,
            steps: 0.,
            flash: 0.,
            holstered: RifleVariant::Pistol.specs().capacity,
            holstered_cooldown: 0.,
            jumped: false,
            recovery: 0.,
            rifle: RifleVariant::Service,
            role: UnitRole::Rifleman,
            medkits: 0,
            grenades: 0,
            grenade_reload: 0.,
            rocket_loaded: false,
            rockets: 0,
            rocket_reload: 0.,
            frags: FRAG_COUNT,
            frag_cooldown: 0.,
            charge: 0.,
            smokes: SMOKE_COUNT,
            sensors: SENSOR_COUNT,
            slot: WeaponSlot::Rifle,
            equip: 0.,
            breath: BREATH_SECONDS,
            steady: false,
            rechamber: false,
        }
    }
}
/// Balance time after every jump landing. It blocks the next takeoff and
/// holds ground pace at [`LANDING_CARRY`], so chained jumps cover less
/// ground than sprinting.
pub const RECOVERY_SECONDS: f32 = 0.4;
/// Share of horizontal speed kept through a jump landing and its recovery.
const LANDING_CARRY: f32 = 0.55;
/// Standing sprint pace in metres per second, before health and role scaling.
const SPRINT_PACE: f32 = 4.5;
pub const WALK_PACE: f32 = 3.23;
/// Share of the usual pace left while wading on a `water` floor (#734).
pub const WADE_PACE: f32 = 0.5;
/// Noclip flight speed in metres per second, and with the sprint key (#616).
pub const FLY_PACE: f32 = 8.;
pub const FLY_FAST_PACE: f32 = 24.;
/// How far below (or, from under the terrain, above) leaving noclip
/// searches for ground to stand on.
const FLY_LANDING_REACH: f32 = 2000.;
/// Between the fastest diagonal walk (3.92 m/s) and slowest healthy
/// role's forward sprint (4.23 m/s). Shared by sensors, audio and jumps.
pub const SPRINT_THRESHOLD: f32 = 4.0;

/// Tunables for the single sprint-jump air strafe (#482).
///
/// These are constants, not a runtime resource: the server and every
/// client's prediction must move a player the same way, so a tuned value
/// ships with the build.
pub struct MovementConfig {
    /// Speed gained per second of air strafe at the optimal turn rate, in m/s².
    pub air_accelerate: f32,
    /// The Quake test: the strafe direction may carry at most this much of
    /// the motion (velocity · strafe direction, m/s) for the strafe to gain.
    pub air_wish_speed_cap: f32,
    /// Yaw rate toward the strafe side that gains the most, in rad/s. The
    /// gain falls to zero at twice this rate, so a whipped mouse gains nothing.
    pub optimal_turn_rate: f32,
    /// Hard ceiling on horizontal air speed, as a multiple of the player's
    /// sprint pace.
    pub max_air_speed_multiplier: f32,
}

pub const MOVEMENT: MovementConfig = MovementConfig {
    air_accelerate: 4.0,
    air_wish_speed_cap: 0.8,
    optimal_turn_rate: 1.2,
    max_air_speed_multiplier: 1.12,
};

/// Share of the walking or crouched pace a shuffle walk keeps (#208).
pub const SHUFFLE_PACE: f32 = 0.4;
/// Share of the footstep volume and of its audible radius a shuffle keeps.
pub const SHUFFLE_HUSH: f32 = 0.1;

/// Minimum upward normal Y for a walkable slope (~49.5°; allows 45° stone aprons
/// while blocking >= 50° steep slopes and vertical walls).
pub const WALKABLE_NORMAL_Y: f32 = 0.65;
/// Maximum roof-to-floor distance for a converted building, in metres.
const ROOF_SPAN: f32 = 12.;
/// Longest move between two overlap checks. It is shorter than
/// [`PLAYER_RADIUS`], so a moving player cannot skip a wall however
/// thin it is (#165).
const MAX_SWEEP_STEP: f32 = 0.2;
/// The highest step [`Player::walk`] climbs without jumping.
pub const MAX_STEP_UP: f32 = 0.36;

/// Vertical distance between a tilted plane (directly under the capsule axis)
/// and the lowest pole of a tangent player capsule. Zero on flat ground.
/// How far above a slope of this steepness a standing body's feet rest.
pub fn slope_lift(normal_y: f32) -> f32 {
    (PLAYER_RADIUS * (1. / normal_y.clamp(WALKABLE_NORMAL_Y, 1.0) - 1.)).max(0.)
}

/// A repeatable random turn of up to `cone` radians for a shot fired
/// without settled sights. Server and client derive it from the same state.
fn hip_spread(time: f32, ammo: u8, cone: f32) -> Quat {
    let mut seed = time.to_bits() ^ (u32::from(ammo) << 24) ^ 0x9e37_79b9;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    let angle = next() * std::f32::consts::TAU;
    let radius = cone * next().sqrt();
    Quat::from_rotation_y(radius * angle.cos()) * Quat::from_rotation_x(radius * angle.sin())
}
impl Player {
    /// Whether the flashlight can shine: alive, with a rifle in hand that
    /// carries one.
    pub fn can_light(&self) -> bool {
        self.health.hp > 0
            && self.rifle.takes_light()
            && matches!(self.slot, WeaponSlot::Rifle | WeaponSlot::Launcher)
    }

    pub fn rifle_reload_progress(&self) -> f32 {
        (1. - self.reload / self.arm().specs().reload_seconds).clamp(0., 1.)
    }

    const PRONE_LIMIT: f32 = 65_f32.to_radians();

    /// Mouse deltas can cross half a turn in one frame. Preserve their
    /// direction so a fast flick cannot wrap to the opposite shoulder.
    pub fn turn_by(&mut self, delta: f32) {
        self.yaw += delta;
        if self.prone {
            self.yaw = self.yaw.clamp(
                self.prone_yaw - Self::PRONE_LIMIT,
                self.prone_yaw + Self::PRONE_LIMIT,
            );
        }
    }

    /// Keep absolute network angles on the same arc across the ±π seam.
    pub fn limited_yaw(&self, yaw: f32) -> f32 {
        if !self.prone {
            return yaw;
        }
        let limit = Self::PRONE_LIMIT;
        let delta = yaw - self.prone_yaw;
        let twist = delta.sin().atan2(delta.cos());
        self.prone_yaw + twist.clamp(-limit, limit)
    }

    pub fn set_prone(&mut self, prone: bool) {
        if prone && !self.prone {
            self.prone_yaw = self.yaw;
        }
        self.prone = prone;
    }

    pub fn select_role(&mut self, role: UnitRole) {
        self.role = role;
        self.swap_magazine(WeaponSlot::Rifle);
        self.slot = WeaponSlot::Rifle;
        self.issue_pistol();
        self.medkits = role.specs().medkits;
        self.grenade_reload = 0.;
        self.select_rifle(role.specs().default_rifle);
        self.issue_launcher();
        self.slot = WeaponSlot::Rifle;
        self.equip = 0.;
    }
    /// Takes up `role` with `rifle`, or explains why that role cannot carry
    /// it (#243). The role's equipment comes with it.
    pub fn select_kit(&mut self, role: UnitRole, rifle: RifleVariant) -> Result<(), String> {
        if !role.rifles().contains(&rifle) {
            let allowed: Vec<_> = role.rifles().iter().map(|r| r.specs().label).collect();
            return Err(format!(
                "A {} carries the {}, not the {}.",
                role.specs().label.to_lowercase(),
                allowed.join(" or "),
                rifle.specs().label
            ));
        }
        self.select_role(role);
        self.select_rifle(rifle);
        // A carbine alone reads as a rifleman's; the Grenadier's brings the
        // rocket launcher in place of the 40mm.
        self.role = role;
        self.issue_launcher();
        Ok(())
    }
    /// Whether `slot` holds a weapon this soldier can use.
    pub fn carries(&self, slot: WeaponSlot) -> bool {
        match slot {
            WeaponSlot::Rifle | WeaponSlot::Pistol => true,
            WeaponSlot::Frag => self.frags > 0,
            WeaponSlot::Launcher => self.role == UnitRole::Grenadier && self.grenades > 0,
            WeaponSlot::Rocket => self.rocketeer() && (self.rocket_loaded || self.rockets > 0),
            WeaponSlot::Smoke => self.smokes > 0,
            WeaponSlot::Sensor => self.sensors > 0,
            WeaponSlot::Binoculars => true,
        }
    }
    /// Puts `slot` in hand. Selecting the weapon already in hand or an empty
    /// slot does nothing. A switch drops aim, cancels a reload and blocks
    /// firing for [`EQUIP_SECONDS`], longer for the rocket launcher.
    pub fn switch_weapon(&mut self, slot: WeaponSlot) -> bool {
        if self.health.hp == 0 || slot == self.slot || !self.carries(slot) {
            return false;
        }
        self.equip = self.swap_seconds(slot);
        self.swap_magazine(slot);
        self.slot = slot;
        self.rocket_reload = 0.;
        // Putting the grenade away cancels its throw and keeps it.
        self.charge = 0.;
        self.ads = 0.;
        self.reload = 0.;
        self.burst = 0.;
        true
    }
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    /// The next carried slot after the one in hand, wrapping round; `step`
    /// is +1 or -1.
    pub fn cycle_slot(&self, step: i8) -> WeaponSlot {
        let n = WeaponSlot::ALL.len() as i8;
        let at = WeaponSlot::ALL
            .iter()
            .position(|&s| s == self.slot)
            .unwrap_or(0) as i8;
        (1..n)
            .map(|k| WeaponSlot::ALL[(at + step.signum() * k).rem_euclid(n) as usize])
            .find(|&s| self.carries(s))
            .unwrap_or(self.slot)
    }
    /// Tops up an admin's endless ammunition. The magazine counts down as
    /// usual, so recoil keeps its pattern, and refills itself when empty.
    pub fn restock(&mut self) {
        if !self.endless {
            return;
        }
        let kit = self.role.specs();
        self.reload = 0.;
        if self.ammo == 0 {
            self.ammo = self.arm().specs().capacity;
        }
        if self.holstered == 0 {
            self.holstered = if self.slot == WeaponSlot::Pistol {
                self.rifle.specs().capacity
            } else {
                RifleVariant::Pistol.specs().capacity
            };
        }
        self.frags = FRAG_COUNT;
        self.smokes = SMOKE_COUNT;
        self.sensors = SENSOR_COUNT;
        if self.rocketeer() {
            // The tube still has to be reloaded between shots.
            self.rockets = rocket::SPARES;
        } else {
            self.grenades = kit.grenades;
        }
        self.medkits = kit.medkits;
    }
    /// What using one item takes from the kit.
    fn spent(&self) -> u8 {
        u8::from(!self.endless)
    }
    /// The weapon in hand is up and may fire.
    pub fn ready(&self) -> bool {
        self.equip <= 0.
    }
    /// Looking through a rifle scope.
    pub fn scoped(&self) -> bool {
        self.slot == WeaponSlot::Rifle && self.rifle.specs().scoped && self.ads > SCOPE_ADS
    }
    /// Looking through the binoculars (#680).
    pub fn binoculars_up(&self) -> bool {
        self.slot == WeaponSlot::Binoculars && self.ads > SCOPE_ADS
    }
    /// Where the binoculars' centre rests on the map, within
    /// [`BINOCULAR_RANGE`]: the rangefinder's reading and a mark's spot.
    /// `None` while they are down or the line of sight reaches open sky.
    pub fn binocular_target(&self, map: &Range) -> Option<Vec3> {
        if self.health.hp == 0 || !self.binoculars_up() {
            return None;
        }
        let eye = self.eye();
        map.ray(eye, self.rot() * Vec3::NEG_Z, BINOCULAR_RANGE)
            .map(|hit| hit.point)
    }
    /// Share of [`SCOPE_SWAY`] the optic of the weapon in hand drifts
    /// through; 0 without one.
    fn optic_drift(&self) -> f32 {
        match self.slot {
            WeaponSlot::Rifle => self.rifle.specs().optic_sway,
            WeaponSlot::Rocket => rocket::SWAY,
            _ => 0.,
        }
    }
    /// Aiming through any optic, the Mk12's and the rocket sight included: the picture
    /// sways and breath steadies it (#614).
    pub fn optic_up(&self) -> bool {
        self.optic_drift() > 0. && self.ads > SCOPE_ADS
    }
    /// Share of a shot's recoil the shooter takes: braced on the ground it
    /// is least, kneeling less than standing, and running adds to it.
    /// Blend per-stance values by eye height, so crouching eases between them.
    fn by_stance(&self, prone: f32, kneel: f32, stand: f32) -> f32 {
        if self.height < KNEEL_HEIGHT {
            let t = (self.height - PRONE_HEIGHT) / (KNEEL_HEIGHT - PRONE_HEIGHT);
            prone + (kneel - prone) * t.max(0.)
        } else {
            let t = (self.height - KNEEL_HEIGHT) / (STAND_HEIGHT - KNEEL_HEIGHT);
            kneel + (stand - kneel) * t.min(1.)
        }
    }
    /// Extra half-angle in radians, shared by firing and the crosshair.
    /// Use actual pace so releasing sprint in midair cannot steady the shot.
    pub fn movement_spread(&self) -> f32 {
        if self.climbing {
            return CLIMB_SPREAD;
        }
        let pace = self.speed.xz().length();
        if self.jumped {
            return if pace > SPRINT_THRESHOLD { 0.075 } else { 0.05 };
        }
        // On the ground the cone opens with pace in any direction, so a
        // strafe spreads as much as a walk at the same speed (#871). It
        // grows with the square of pace, like the gait sway, to the full
        // run spread at sprint pace. Like the hip cone it closes as the
        // sights come up; settled sights shoot where the visible gait sway
        // points them (#196).
        let share = (pace / SPRINT_PACE).min(1.);
        let open = 1. - self.ads.clamp(0., 1.);
        RUN_SPREAD * share * share * open * open
    }

    /// How far, in radians, the next round may leave the sight line: the
    /// rifle's hip cone, closing with the square of the sights' travel so
    /// settled sights shoot where they point when steady (#196).
    pub fn hip_cone(&self) -> f32 {
        let specs = self.arm().specs();
        let cone = if specs.bolt_action {
            if self.scoped() { 0. } else { specs.hip_spread }
        } else {
            let open = 1. - self.ads.clamp(0., 1.);
            specs.hip_spread * open * open
        };
        if self.climbing {
            cone.max(self.movement_spread())
        } else {
            cone + self.movement_spread()
        }
    }
    /// How much firing sways and shoves the rifle in the current stance.
    pub fn fire_sway(&self) -> f32 {
        self.by_stance(PRONE_FIRE_SWAY, KNEEL_FIRE_SWAY, STAND_FIRE_SWAY)
    }
    pub fn stance_recoil(&self) -> f32 {
        let braced = self.by_stance(PRONE_RECOIL, KNEEL_RECOIL, 1.);
        let pace = vec2(self.speed.x, self.speed.z).length();
        let running = if self.jog {
            ((pace - WALK_PACE) / (SPRINT_PACE - WALK_PACE)).clamp(0., 1.)
        } else {
            0.
        };
        let climbing = if self.climbing { CLIMB_RECOIL } else { 1. };
        braced * (1. + (RUN_RECOIL - 1.) * running) * climbing
    }
    /// Holds breath while `hold` is down and the scope is up, until the
    /// breath runs out. A released breath recovers over
    /// [`BREATH_RECOVERY_SECONDS`]; a spent one must be released first.
    pub fn breathe(&mut self, hold: bool, dt: f32) {
        self.steady = hold && self.optic_up() && self.breath > 0.;
        if self.steady {
            self.breath = (self.breath - dt).max(0.);
        } else if !hold {
            self.breath =
                (self.breath + dt * BREATH_SECONDS / BREATH_RECOVERY_SECONDS).min(BREATH_SECONDS);
        }
    }
    /// Drift of the scope picture, zero outside the scope.
    pub fn scope_sway(&self) -> Vec2 {
        if !self.optic_up() || self.calibration {
            return Vec2::ZERO;
        }
        let amplitude = SCOPE_SWAY
            * self.optic_drift()
            * if self.steady { STEADY_SWAY } else { 1. }
            * (1. + self.injury_sway_share() * (1. - self.health.steadiness()));
        let t = self.sway_time;
        vec2((t * 0.9).sin(), 0.7 * (t * 1.3).cos()) * amplitude
    }
    /// Falls back to the rifle once the slot in hand is used up.
    fn drop_empty_slot(&mut self) {
        if !self.carries(self.slot) {
            self.equip = self.swap_seconds(WeaponSlot::Rifle);
            self.slot = WeaponSlot::Rifle;
        }
    }
    pub fn fire_grenade(&mut self, map: &Range) -> Option<GrenadeBlast> {
        if self.health.hp == 0
            || !self.ready()
            || self.role != UnitRole::Grenadier
            || self.grenades == 0
            || self.grenade_reload > 0.
        {
            return None;
        }
        self.grenades -= self.spent();
        self.grenade_reload = GRENADE_RELOAD_SECONDS;
        if self.slot == WeaponSlot::Launcher {
            self.drop_empty_slot();
        }
        let spread = hip_spread(self.sway_time, self.grenades, self.movement_spread());
        Some(self.grenade_path(map, self.rot() * spread * Vec3::NEG_Z, false))
    }

    /// Check only the first six metres of the sighted arc, before random spread.
    #[cfg(feature = "client")]
    pub fn launcher_too_close(&self, map: &Range) -> bool {
        !self.grenade_path(map, self.rot() * Vec3::NEG_Z, true).armed
    }

    fn grenade_path(&self, map: &Range, forward: Vec3, stop_at_arming: bool) -> GrenadeBlast {
        let muzzle = self.eye() + forward * GL_MUZZLE;
        let mut pos = muzzle;
        let mut elapsed = 0.;
        let mut vel = forward * GRENADE_SPEED + Vec3::Y * GL_LIFT;
        let dt = GL_STEP;
        let mut travel = 0.0f32;
        for _ in 0..GL_STEPS {
            let step = vel * dt + Vec3::NEG_Y * (0.5 * GL_GRAVITY * dt * dt);
            let len = step.length();
            if len > 1e-4
                && let Some(hit) = map.ray(pos, step / len, len)
            {
                let partial = pos.distance(hit.point);
                travel += partial;
                return GrenadeBlast {
                    muzzle,
                    flight_seconds: elapsed + dt * partial / len,
                    impact: hit.point,
                    armed: travel >= GRENADE_ARM_DIST,
                    distance: self.eye().distance(hit.point),
                };
            }
            elapsed += dt;
            pos += step;
            vel.y -= GL_GRAVITY * dt;
            travel += len;
            if pos.y < -50. || (stop_at_arming && travel >= GRENADE_ARM_DIST) {
                break;
            }
        }
        GrenadeBlast {
            muzzle,
            flight_seconds: elapsed,
            impact: pos,
            armed: travel >= GRENADE_ARM_DIST,
            distance: self.eye().distance(pos),
        }
    }
    /// Throws a frag from the eye, lobbed slightly upward and carrying the
    /// thrower's own speed.
    pub fn throw_frag(&mut self, map: &Range) -> Option<Frag> {
        self.throw_grenade(map, false)
    }
    /// Throws a smoke grenade the way a frag is thrown.
    pub fn throw_smoke(&mut self, map: &Range) -> Option<Frag> {
        self.throw_grenade(map, true)
    }
    /// Whether a frag or smoke grenade in hand could be thrown now.
    pub fn can_throw_in_hand(&self) -> bool {
        let left = match self.slot {
            WeaponSlot::Frag => self.frags,
            WeaponSlot::Smoke => self.smokes,
            _ => 0,
        };
        self.health.hp > 0 && self.ready() && left > 0 && self.frag_cooldown <= 0.
    }
    /// Builds the throw of the grenade in hand while the trigger is held.
    pub fn charge_throw(&mut self, dt: f32) {
        self.charge = if self.can_throw_in_hand() {
            (self.charge + dt).min(THROW_CHARGE_SECONDS)
        } else {
            0.
        };
    }
    /// How far a throw has built, from just above 0 for a tap to 1 at full
    /// strength.
    pub fn throw_strength(&self) -> f32 {
        (self.charge / THROW_CHARGE_SECONDS).clamp(0., 1.)
    }
    fn throw_grenade(&mut self, map: &Range, smoke: bool) -> Option<Frag> {
        // A built throw sets the launch speed; the quick-throw key, which
        // builds nothing, throws at full strength.
        let full = self.tuning.throw_speed(smoke);
        let toss = FRAG_TOSS_SPEED.min(full);
        let speed = if self.charge > 0. {
            // Smoothstep, so strength builds gently from a toss and settles
            // into the full throw.
            let t = self.throw_strength();
            toss + (full - toss) * t * t * (3. - 2. * t)
        } else {
            full
        };
        self.charge = 0.;
        let spent = self.spent();
        let (left, slot) = if smoke {
            (&mut self.smokes, WeaponSlot::Smoke)
        } else {
            (&mut self.frags, WeaponSlot::Frag)
        };
        if self.health.hp == 0 || self.equip > 0. || *left == 0 || self.frag_cooldown > 0. {
            return None;
        }
        *left -= spent;
        self.frag_cooldown = FRAG_COOLDOWN_SECONDS;
        if self.slot == slot {
            self.drop_empty_slot();
        }
        let forward = self.rot() * Vec3::NEG_Z;
        let eye = self.eye();
        let hand = eye + forward * tuning::THROW_HAND;
        Some(Frag {
            // Facing a wall the grenade starts at the eye and bounces back.
            pos: if map
                .ray(eye, forward, tuning::THROW_HAND + FRAG_RADIUS)
                .is_some()
            {
                eye
            } else {
                hand
            },
            vel: forward * speed
                + Vec3::Y * tuning::THROW_LIFT
                + self.speed
                + Vec3::Y * self.velocity,
            fuse: if smoke {
                SMOKE_FUSE_SECONDS
            } else {
                FRAG_FUSE_SECONDS
            },
            smoke,
        })
    }
    /// Sets the motion sensor in hand down on the ground just ahead, or at
    /// the feet when something stands in the way (#209). Returns where its
    /// centre is.
    pub fn deploy_sensor(&mut self, map: &Range) -> Option<Vec3> {
        if self.health.hp == 0
            || !self.ready()
            || self.slot != WeaponSlot::Sensor
            || self.sensors == 0
        {
            return None;
        }
        let forward = (self.rot() * Vec3::NEG_Z).with_y(0.).normalize_or_zero();
        let low = self.feet + Vec3::Y * 0.3;
        let spot = if map.ray(low, forward, 0.7).is_none() {
            low + forward * 0.6
        } else {
            low
        };
        let ground = map
            .ray(spot, Vec3::NEG_Y, 3.)
            .map_or(self.feet, |h| h.point);
        self.sensors -= self.spent();
        self.drop_empty_slot();
        if self.endless {
            // A held trigger must not set one down every tick.
            self.equip = EQUIP_SECONDS;
        }
        Some(ground + Vec3::Y * SENSOR_HEIGHT)
    }
    /// Pushes the player away from a blast.
    pub fn knock(&mut self, push: Vec3) {
        if self.health.hp == 0 {
            return;
        }
        self.speed += push.with_y(0.);
        self.velocity = self.velocity.max(push.y);
    }
    pub fn treat_target(&mut self, target: &mut Health) -> bool {
        if self.health.hp == 0 || self.role != UnitRole::Medic || self.medkits == 0 {
            return false;
        }
        if target.treat() {
            self.medkits -= self.spent();
            true
        } else {
            false
        }
    }
    pub fn select_rifle(&mut self, variant: RifleVariant) {
        if self.rifle == variant || variant == RifleVariant::Pistol {
            return;
        }
        if self.slot == WeaponSlot::Pistol {
            self.slot = WeaponSlot::Rifle;
            self.issue_pistol();
        }
        self.rifle = variant;
        self.role = match variant {
            RifleVariant::SniperBolt | RifleVariant::SniperHeavy => UnitRole::Sniper,
            RifleVariant::Service if self.role == UnitRole::Grenadier => UnitRole::Grenadier,
            RifleVariant::Carbine if self.role == UnitRole::Medic => UnitRole::Medic,
            RifleVariant::Marksman | RifleVariant::Suppressed if self.role == UnitRole::Sniper => {
                UnitRole::Sniper
            }
            RifleVariant::Service
            | RifleVariant::Carbine
            | RifleVariant::Marksman
            | RifleVariant::Suppressed
            | RifleVariant::Pistol => UnitRole::Rifleman,
        };
        self.ammo = variant.specs().capacity;
        self.reload = 0.;
        self.cooldown = 0.;
        self.burst = 0.;
        self.recoil = 0.;
    }
    #[cfg_attr(not(feature = "client"), allow(dead_code))]
    pub fn ammo_readout(&self) -> AmmoReadout {
        let (in_magazine, capacity) = match self.slot {
            WeaponSlot::Rifle | WeaponSlot::Pistol => (self.ammo, self.arm().specs().capacity),
            WeaponSlot::Frag => (self.frags, FRAG_COUNT),
            WeaponSlot::Launcher => (self.grenades, self.role.specs().grenades),
            WeaponSlot::Smoke => (self.smokes, SMOKE_COUNT),
            WeaponSlot::Sensor => (self.sensors, SENSOR_COUNT),
            WeaponSlot::Rocket => (u8::from(self.rocket_loaded), 1),
            WeaponSlot::Binoculars => (0, 0),
        };
        AmmoReadout {
            in_magazine,
            capacity,
            reserve: (self.slot == WeaponSlot::Rocket).then_some(self.rockets.into()),
            reloading: match self.slot {
                WeaponSlot::Rifle | WeaponSlot::Pistol => self.reload > 0.,
                WeaponSlot::Rocket => self.rocket_reload > 0.,
                _ => false,
            },
            held: self.slot,
        }
    }
    fn upright_eye(&self) -> Vec3 {
        self.feet + Vec3::Y * (self.height - 0.2)
    }
    pub fn eye(&self) -> Vec3 {
        // The head moves in a shallow arc as weight shifts over the outside foot.
        self.upright_eye() + Quat::from_rotation_y(self.yaw) * Vec3::X * self.lean
            - Vec3::Y * (0.46 * self.lean * self.lean)
    }
    fn peek_reach(&self) -> f32 {
        if self.height < 1. {
            0.21
        } else if self.height < 1.6 {
            0.35
        } else {
            0.42
        }
    }
    pub fn peek(&mut self, map: &Range, direction: i8, dt: f32) {
        let target = direction.signum() as f32 * self.peek_reach();
        // Exact critically damped response, including mid-peek reversals.
        let rate = if direction == 0 { 28. } else { 22. };
        let error = self.lean - target;
        let impulse = (self.lean_speed + rate * error) * dt;
        let decay = (-rate * dt).exp();
        self.lean = target + (error + impulse) * decay;
        self.lean_speed = (self.lean_speed - rate * impulse) * decay;
        if (self.lean - target).abs() < 0.0005 && self.lean_speed.abs() < 0.01 {
            self.lean = target;
            self.lean_speed = 0.;
        }
        if self.lean == 0. {
            return;
        }
        let side = Quat::from_rotation_y(self.yaw) * Vec3::X * self.lean.signum();
        // Sweep across the head at several heights, including the bottom of the arc.
        for depth in [-0.06, 0.04, 0.14] {
            let origin = self.upright_eye() - Vec3::Y * depth;
            if let Some(hit) = map.ray(origin, side, self.lean.abs() + 0.10) {
                self.lean = self.lean.signum() * (hit.point.distance(origin) - 0.10).max(0.);
                self.lean_speed = 0.;
            }
        }
    }
    pub fn gait_sway(&self) -> Vec2 {
        if self.calibration || self.velocity != 0. {
            return Vec2::ZERO;
        }
        let pace = (self.speed.xz().length() / SPRINT_PACE).min(1.);
        let amplitude =
            0.0055 * pace * pace * (1. - 0.65 * self.ads) * self.role.specs().sway_scale;
        // Side to side once a cycle, up and down with each of its two steps.
        vec2(self.stride.sin(), 0.72 * (self.stride * 2.).sin()) * amplitude
    }
    pub fn rot(&self) -> Quat {
        self.view_rotation(self.gait_sway())
    }
    /// Share of the arm-injury sway left: eased through a scope, more so
    /// while holding breath.
    fn injury_sway_share(&self) -> f32 {
        0.75 * match (self.optic_up(), self.steady) {
            (false, _) => 1.,
            (true, false) => SCOPED_INJURY_SWAY,
            (true, true) => STEADY_INJURY_SWAY,
        }
    }
    pub fn view_rotation(&self, gait: Vec2) -> Quat {
        let gait = gait + self.scope_sway();
        let sway = (1. - self.health.steadiness()) * INJURY_SWAY * self.injury_sway_share()
            + 0.014 * self.recovery / RECOVERY_SECONDS
            + if self.climbing { CLIMB_SWAY } else { 0. };
        Quat::from_rotation_y(self.yaw + gait.x + self.kick + sway * (self.sway_time * 5.2).sin())
            * Quat::from_rotation_x(
                self.pitch + gait.y + self.recoil + sway * (self.sway_time * 7.1).cos(),
            )
            * Quat::from_rotation_z(-0.125 * self.lean)
    }
    pub fn weapon_offset(&self) -> Vec3 {
        // Tuck the rifle under the sight line early in a peek. Keeping a
        // right-shoulder offset here leaves the barrel behind left corners.
        let tuck = (self.lean.abs() / 0.12).min(1.);
        let tuck = tuck * tuck * (3. - 2. * tuck);
        vec3(
            0.13 * (1. - tuck),
            -0.085 + 0.055 * self.lean.abs(),
            0.06 * self.lean.abs(),
        ) * (1. - self.ads)
            + Vec3::Z * self.flash * self.fire_sway()
    }
    /// Where a shot leaves, from the eye in view space: the visible barrel
    /// raised by [`SHOT_LIFT`]. Obstruction checks, the trajectory and
    /// traces all start here.
    pub fn barrel(&self) -> Vec3 {
        let muzzle = if self.arm() == RifleVariant::Pistol {
            sidearm::MUZZLE + Vec3::Y * sidearm::SHOT_LIFT
        } else {
            MUZZLE + Vec3::Y * SHOT_LIFT
        };
        let mut bore = self.weapon_offset() + muzzle;
        // Compensate for camera roll so even a narrow vertical gap is usable.
        bore.x += bore.y * (-0.125 * self.lean).tan();
        bore
    }
    fn grounded(&self, map: &Range) -> bool {
        self.velocity == 0.
            && (map
                .ray(self.feet + Vec3::Y * 0.05, Vec3::NEG_Y, 0.15)
                .is_some_and(|hit| {
                    hit.normal.y > WALKABLE_NORMAL_Y && self.feet.y - (hit.point.y + slope_lift(hit.normal.y)) <= 0.035
                })
                // A ledge can stop the bottom rim while the center ray misses.
                // Allow steering if lowering the capsule would be blocked.
                || map.overlaps(self.feet - Vec3::Y * GROUND_CLEARANCE, self.height))
    }
    // Resolve pre-existing penetration by pushing out along the contact
    // normal of the deepest overlap. Capped per tick so it can only rescue
    // a trapped player — never translate one through solid geometry.
    pub(crate) fn unstick(&mut self, map: &Range) {
        const MAX_PUSH: f32 = 0.5;
        const SKIN: f32 = 0.02;
        let clearance = Vec3::Y * GROUND_CLEARANCE;
        if map.fits(self.feet, self.height) {
            return;
        }
        let body = Collider::capsule(PLAYER_RADIUS, self.height - 2. * PLAYER_RADIUS);
        let center = self.feet + clearance + Vec3::Y * self.height * 0.5;
        let mut best: Option<(f32, Vec3)> = None;
        for s in map.0.iter().filter(|s| !s.disabled) {
            if let Ok(Some(contact)) = avian3d::collision::collider::contact_query::contact(
                &body,
                center,
                Quat::IDENTITY,
                &s.collider,
                s.pose.translation,
                s.pose.rotation,
                0.0,
            ) && contact.penetration > 0.005
                && best.is_none_or(|(p, _)| contact.penetration > p)
            {
                best = Some((contact.penetration, -contact.local_normal1));
            }
        }
        let Some((penetration, direction)) = best else {
            return;
        };
        let distance = (penetration + SKIN).min(MAX_PUSH);
        let candidate = self.feet + direction * distance;
        if map.fits(candidate, self.height) {
            self.feet = candidate;
        }
    }

    pub fn try_jump(&mut self, map: &Range, movement: Vec2) {
        // Jumping while on a ladder, climbing, descending or holding still,
        // lets go of it (#558): a hop back off the rungs, then a fall.
        if self.climbing
            && let Some(ladder) = map.active_ladder(self.feet).copied()
        {
            self.climbing = false;
            self.jumped = true;
            let out = Vec3::new(ladder.normal.x, 0., ladder.normal.y);
            self.speed = out * LADDER_JUMP_OUT;
            // Injured legs cannot push off; the player only lets go.
            self.velocity = if self.health.legs == 0 {
                LADDER_JUMP_UP
            } else {
                0.
            };
            return;
        }
        if self.health.legs == 0
            && self.height >= STAND_HEIGHT
            && self.recovery == 0.
            && self.grounded(map)
        {
            self.jumped = true;
            // A player pressed against a step has zero ground speed. Capture
            // the push-off once, before the airborne momentum lock starts.
            if self.speed.length_squared() < 0.01 {
                self.speed = Quat::from_rotation_y(self.yaw)
                    * vec3(movement.x, 0., movement.y).clamp_length_max(1.)
                    * 2.2;
            }
            self.velocity = self.tuning.jump_speed();
            // A directed jump can clear a waist-high ledge. Sample the
            // obstacle face, then check for a solid landing and headroom.
            let dir = self.speed.with_y(0.).normalize_or_zero();
            if dir != Vec3::ZERO
                && let Some(face) = map.ray(
                    self.feet + Vec3::Y * 0.68,
                    dir,
                    (self.speed.length() * 0.44 + 0.25).min(2.2),
                )
                && let Some(top) =
                    map.ray(face.point + dir * 0.31 + Vec3::Y * 0.4, Vec3::NEG_Y, 0.42)
                && top.normal.y > 0.85
                && top.point.y - self.feet.y <= 1.0
                && !map.overlaps(top.point + Vec3::Y * 0.06, self.height)
            {
                self.velocity = self
                    .velocity
                    .max(((top.point.y - self.feet.y + 0.085) * 2. * 9.81).sqrt());
            }
        }
    }

    /// Air strafe during a sprint-jump (#482). `turn` is this tick's yaw
    /// change. A strafe with a matching turn toward the strafe side adds
    /// speed along the current heading, so the jump carries further without
    /// bending its path. A forward key alone, a strafe without a turn, a
    /// turn against the strafe or a fall without a jump gain nothing. The
    /// gain stops at [`MovementConfig::max_air_speed_multiplier`] times the
    /// sprint pace, and the landing scrubs it with the usual carry and
    /// recovery, so chained jumps cannot stack it.
    /// Noclip flight (#616): move where the view points, straight through
    /// solids and without gravity. `movement` is the walk input (negative
    /// `y` forward), `rise` is up minus down.
    pub fn fly(&mut self, movement: Vec2, rise: f32, fast: bool, dt: f32) {
        let look = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch);
        let wish = look * vec3(movement.x, 0., movement.y) + Vec3::Y * rise;
        let pace = if fast { FLY_FAST_PACE } else { FLY_PACE };
        self.speed = wish.clamp_length_max(1.) * pace;
        self.feet += self.speed * dt;
        self.velocity = 0.;
        self.jumped = false;
        self.recovery = 0.;
        self.climbing = false;
        self.prone = false;
        self.height = STAND_HEIGHT;
        self.lean = 0.;
        self.lean_speed = 0.;
        self.charge = 0.;
    }
    /// Leave noclip flight standing on the ground under the flier, so
    /// switching it off neither drops them to a fatal fall nor leaves them
    /// inside the terrain. Normal movement frees them from any prop.
    pub fn land_from_flight(&mut self, map: &Range) {
        let walkable = |h: &Hit| h.normal.y > WALKABLE_NORMAL_Y;
        let below = map
            .ray(self.feet + Vec3::Y * 0.1, Vec3::NEG_Y, FLY_LANDING_REACH)
            .filter(walkable)
            .or_else(|| {
                map.ray(
                    self.feet + Vec3::Y * FLY_LANDING_REACH,
                    Vec3::NEG_Y,
                    FLY_LANDING_REACH,
                )
                .filter(walkable)
            });
        self.feet.y = below.map_or(0., |h| h.point.y + slope_lift(h.normal.y));
        self.speed = Vec3::ZERO;
        self.velocity = 0.;
    }
    pub fn air_strafe(&mut self, movement: Vec2, turn: f32, dt: f32) {
        let config = &MOVEMENT;
        let side = movement.x.signum();
        if !self.jumped || self.velocity == 0. || movement.x == 0. || dt <= 0. {
            return;
        }
        let pace = self.tuning.get(Knob::SprintForward)
            * self.health.pace()
            * self.role.specs().pace_scale
            * self.burden();
        let horizontal = self.speed.with_y(0.);
        let speed = horizontal.length();
        // Only a jump from a sprint, not from a run or a standstill.
        if speed <= SPRINT_THRESHOLD * self.health.pace() * self.role.specs().pace_scale {
            return;
        }
        // Yaw grows to the left, so a right strafe (positive x) needs a
        // falling yaw.
        let rate = -turn * side / dt;
        if rate <= 0. {
            return;
        }
        let r = rate / config.optimal_turn_rate;
        let efficiency = if r <= 1. { r } else { (2. - r).max(0.) };
        let wish = Quat::from_rotation_y(self.yaw) * Vec3::X * side;
        let room = config.air_wish_speed_cap - horizontal.dot(wish);
        if room <= 0. {
            return;
        }
        let gain = (config.air_accelerate * efficiency * dt).min(room);
        let ceiling = config.max_air_speed_multiplier * pace;
        let boosted = (speed + gain).min(ceiling.max(speed));
        self.speed = horizontal / speed * boosted + Vec3::Y * self.speed.y;
    }

    /// Moves the feet by `delta`, one horizontal axis at a time, stepping up
    /// onto low ledges and stopping the axis a wall blocks.
    fn slide(&mut self, map: &Range, delta: Vec3, was_grounded: bool) {
        for step in [Vec3::X * delta.x, Vec3::Z * delta.z] {
            if step == Vec3::ZERO {
                continue;
            }
            let next = self.feet + step;
            let reach = map.step_reach(self.feet);
            if !map.in_bounds(next) {
                continue;
            }
            let floor = map.ray(next + Vec3::Y * reach, Vec3::NEG_Y, reach + 0.21);
            let mut candidate = next;
            // Only lift on an ascent. On a level or descending step at a
            // crest, slope clearance can push the feet back up (#166).
            let underfoot = map
                .ray(self.feet + Vec3::Y * reach, Vec3::NEG_Y, reach + 0.21)
                .map(|h| h.point.y);
            if let Some(h) = floor.filter(|h| {
                h.normal.y > WALKABLE_NORMAL_Y && underfoot.is_none_or(|y| h.point.y > y + 0.001)
            }) {
                candidate.y = candidate.y.max(h.point.y + slope_lift(h.normal.y));
            }
            // The leading rim of the capsule reaches a step before its centre.
            // Probe across the leading and lateral rim so straight, angled,
            // near-jamb thresholds, and transverse sloped aprons climb smoothly.
            if !map.fits(candidate, self.height) {
                let forward = step.normalize();
                let side = Vec3::new(-forward.z, 0., forward.x);
                let mut best_y: Option<f32> = None;
                for offset in [
                    forward * 0.25,
                    forward * 0.14,
                    forward * 0.25 + side * 0.15,
                    forward * 0.25 - side * 0.15,
                    side * 0.24,
                    -side * 0.24,
                ] {
                    let toe = next + offset;
                    if let Some(top) = map
                        .ray(toe + Vec3::Y * (reach + 0.02), Vec3::NEG_Y, reach + 0.04)
                        .filter(|h| h.normal.y > WALKABLE_NORMAL_Y)
                    {
                        let y = top.point.y + slope_lift(top.normal.y);
                        if y > candidate.y && y <= self.feet.y + reach + 0.02 {
                            let lifted = Vec3::new(next.x, y, next.z);
                            if map.fits(lifted, self.height) && best_y.is_none_or(|b| y < b) {
                                best_y = Some(y);
                            }
                        }
                    }
                }
                if let Some(y) = best_y {
                    candidate.y = y;
                } else if was_grounded {
                    // A converted map can leave a wall edge a few centimetres
                    // above the floor beside it (#141). It has no top to step
                    // onto, so lift over it when the way ahead is clear and
                    // walkable floor lies below or just ahead. The end face of
                    // a tilted ramp can sit under the feet at its crest. A wall
                    // that continues upward blocks the way ahead, so it never
                    // lifts the player.
                    for lift in [0.025, 0.05, 0.1] {
                        let lifted = Vec3::new(next.x, self.feet.y + lift, next.z);
                        let ahead = lifted + forward * PLAYER_RADIUS;
                        if map.fits(lifted, self.height)
                            && map.fits(ahead, self.height)
                            && [lifted, ahead].into_iter().any(|at| {
                                map.ray(at, Vec3::NEG_Y, lift + reach)
                                    .is_some_and(|h| h.normal.y > WALKABLE_NORMAL_Y)
                            })
                        {
                            candidate.y = lifted.y;
                            break;
                        }
                    }
                }
            }
            if map.fits(candidate, self.height) {
                self.feet = candidate;
            } else if self.velocity > 0. {
                // Keep the takeoff impulse while rising past a ledge.
                continue;
            } else if step.x != 0. {
                self.speed.x = 0.;
            } else {
                self.speed.z = 0.;
            }
        }
    }

    /// Keeps the head and chest on the player's own side of a wall (#642).
    /// A kneeling or prone body leans out past the upright capsule that
    /// collides with the world: a kneeler's head reaches 0.45 m ahead of
    /// the feet and a prone one 0.82 m, against a 0.25 m radius. Facing a
    /// thin wall, they would show through it and could be shot from the
    /// other side. A level ray from the capsule's axis to each one finds
    /// the wall, and the player moves back until it clears. Floors, slopes
    /// and terrain do not count, so a prone player still crawls uphill.
    fn keep_body_clear(&mut self, map: &Range) {
        let rig = crate::injury::Rig::new(self.height, self.lean, 0.);
        let facing = Quat::from_rotation_y(self.yaw);
        for (part, radius) in [
            (HEAD_CROWN, HEAD_CLEARANCE),
            (vec3(0., 0.36, 0.), CHEST_CLEARANCE),
        ] {
            let point = self.feet + facing * rig.chest.transform_point(part);
            let origin = vec3(self.feet.x, point.y, self.feet.z);
            let reach = origin.distance(point);
            if reach < 1e-3 {
                continue;
            }
            let dir = (point - origin) / reach;
            let Some(hit) = map
                .ray(origin, dir, reach + radius)
                .filter(|hit| hit.normal.y.abs() < WALL_NORMAL_Y)
            else {
                continue;
            };
            let back = reach + radius - origin.distance(hit.point);
            let moved = self.feet - dir * back;
            if back > 0. && map.fits(moved, self.height) {
                self.feet = moved;
            }
        }
    }
    pub fn walk(&mut self, map: &Range, movement: Vec2, duck: bool, dt: f32) {
        self.unstick(map);
        // Climbable ladder movement (#113, #114): climbing up/down overrides gravity
        // and steps smoothly onto the rooftop at the top or back onto ground at the base.
        self.climbing = false;
        // A jump carrying the player away from a ladder does not grab it,
        // so a player who jumped off falls clear of the rungs (#558). This
        // reads only state that rides in snapshots, so the client's replayed
        // prediction lets go exactly as the server does.
        let leaving = |l: &maps::Ladder| {
            self.jumped && self.speed.x * l.normal.x + self.speed.z * l.normal.y > 0.5
        };
        if let Some(ladder) = map
            .active_ladder(self.feet)
            .copied()
            .filter(|l| !leaving(l))
        {
            let climb_dir = if movement.y < -0.1 {
                if self.pitch < -0.55 { -1.0 } else { 1.0 }
            } else if movement.y > 0.1 {
                -1.0
            } else {
                0.0
            };
            let above_base = self.feet.y > ladder.base.y + 0.08;
            let on_rooftop = (self.feet.x - ladder.base.x) * ladder.normal.x
                + (self.feet.z - ladder.base.z) * ladder.normal.y
                < -0.15;
            let engage = if on_rooftop {
                climb_dir < 0.0
            } else {
                above_base || climb_dir > 0.0
            };
            if engage {
                self.climbing = true;
                self.prone = false;
                self.height = STAND_HEIGHT;
                self.velocity = 0.0;
                self.jumped = false;
                self.recovery = 0.0;
                let dy = climb_dir * 2.8 * dt;
                self.feet.y =
                    (self.feet.y + dy).clamp(ladder.base.y, ladder.base.y + ladder.height + 0.05);
                // Center gently onto the front rung line while climbing/descending.
                let rung_x = ladder.base.x + ladder.normal.x * 0.42;
                let rung_z = ladder.base.z + ladder.normal.y * 0.42;
                let alpha = (dt * 10.0).min(1.0);
                self.feet.x += (rung_x - self.feet.x) * alpha;
                self.feet.z += (rung_z - self.feet.z) * alpha;
                self.speed = Vec3::new(0.0, climb_dir * 2.8, 0.0);
                self.steps += dy.abs();
                self.stride += dy.abs() * 5.2;
                // Step cleanly onto the rooftop when reaching the top rung.
                if climb_dir > 0.0 && self.feet.y >= ladder.base.y + ladder.height - 0.02 {
                    self.feet = Vec3::new(
                        ladder.base.x - ladder.normal.x * 0.85,
                        ladder.base.y + ladder.height + 0.02,
                        ladder.base.z - ladder.normal.y * 0.85,
                    );
                    self.speed = Vec3::ZERO;
                }
                return;
            }
        }
        let before = self.feet;
        let desired = if self.prone {
            PRONE_HEIGHT
        } else if duck {
            KNEEL_HEIGHT
        } else {
            STAND_HEIGHT
        };
        let height = self.height + (desired - self.height).clamp(-dt * 3., dt * 3.);
        if height <= self.height || map.fits(self.feet, height) {
            self.height = height;
        }
        let clearance = Vec3::Y * GROUND_CLEARANCE;
        self.recovery = (self.recovery - dt).max(0.);
        // Preserve world-space momentum while airborne, even when looking around.
        let was_grounded = self.grounded(map);
        if was_grounded {
            let running = self.health.legs == 0 && self.jog && self.ads < 0.1 && self.lean == 0.;
            let sprinting = running && movement.y < 0.;
            self.sprinting = sprinting;
            // A shuffle slows a standing or crouched step; sprinting overrides it.
            let shuffling = self.shuffle && !sprinting;
            let set = |knob| self.tuning.get(knob);
            // Pace sideways and along the view.
            let (across, along) = if self.height < 1. {
                (0.85, 0.85)
            } else if self.height < 1.6 {
                let slow = if shuffling {
                    (set(Knob::Shuffle) / WALK_PACE).min(1.)
                } else {
                    1.
                };
                (1.7 * slow, 1.7 * slow)
            } else if shuffling {
                (set(Knob::Shuffle), set(Knob::Shuffle))
            } else if sprinting {
                // The side step of a diagonal sprint follows both speeds.
                let forward = set(Knob::SprintForward);
                (forward * (set(Knob::SprintStrafe) / WALK_PACE), forward)
            } else if running {
                (set(Knob::SprintStrafe), set(Knob::SprintBackwards))
            } else {
                (set(Knob::Walk), set(Knob::Walk))
            };
            // Shallow water drags at the legs: wading is slow and exposed.
            let wade = if map.ground_surface(self.feet) == Some("water") {
                WADE_PACE
            } else {
                1.
            };
            // A strafe changes lateral velocity independently of forward drive.
            // Reduce lateral travel while advancing to limit the diagonal bonus.
            let facing = Quat::from_rotation_y(self.yaw);
            let local = facing.inverse() * self.speed;
            let lean = (self.lean.abs() / self.peek_reach()).min(1.);
            // A full peek leaves a slow side step, about a crouched walk.
            let lateral = movement.x * (1. - 0.4 * movement.y.abs()) * (1. - 0.7 * lean);
            // Pace stays reduced until balance returns, so the next takeoff
            // cannot carry the speed of the previous jump.
            let balance = if self.recovery > 0. {
                LANDING_CARRY
            } else {
                1.
            };
            let fitness =
                wade * self.health.pace() * balance * self.role.specs().pace_scale * self.burden();
            let approach = |current: f32, target: f32| {
                current + (target * fitness - current).clamp(-24. * dt, 24. * dt)
            };
            self.speed = facing
                * vec3(
                    approach(local.x, lateral * across),
                    0.,
                    approach(local.z, movement.y * along),
                );
        }
        // Sweep the move (#165). Overlaps are only checked where a step
        // ends, so a step longer than the capsule's radius could carry it
        // past a thin wall. Split long moves into shorter steps.
        let substeps = ((self.speed * dt).length() / MAX_SWEEP_STEP).ceil().max(1.);
        for _ in 0..substeps as usize {
            self.slide(map, self.speed * dt / substeps, was_grounded);
        }
        self.velocity -= 9.81 * dt;
        let floor = map
            .ray(self.feet + Vec3::Y * 0.1, Vec3::NEG_Y, 10.)
            .filter(|h| h.normal.y > WALKABLE_NORMAL_Y);
        let surface = floor.map_or(0., |h| h.point.y);
        let ground = floor.map_or(0., |h| h.point.y + slope_lift(h.normal.y));
        let previous_y = self.feet.y;
        // A step the capsule can climb must also support a descent. Its
        // rim can be on the next tread while the centre is still over the
        // lower one. Only follow the floor from an already grounded move.
        if was_grounded
            && self.velocity <= 0.
            && self.feet.y > ground
            && self.feet.y - ground <= map.step_reach(self.feet.with_y(ground))
        {
            let snapped = Vec3::new(self.feet.x, ground, self.feet.z);
            if !map.overlaps(snapped + clearance, self.height) {
                self.feet.y = ground;
            } else {
                // At a crest or step edge the capsule's rim still rests on
                // the higher floor while its centre is over the slope below
                // (#166). Settle onto the edge instead of falling free.
                let (mut low, mut high) = (ground, self.feet.y);
                for _ in 0..8 {
                    let mid = (low + high) * 0.5;
                    if map.overlaps(self.feet.with_y(mid) + clearance, self.height) {
                        low = mid;
                    } else {
                        high = mid;
                    }
                }
                self.feet.y = high;
            }
            self.velocity = 0.;
        }
        self.feet.y += self.velocity * dt;
        let impact = -self.velocity;
        let predicted_y = self.feet.y;
        if self.feet.y <= ground {
            // Check clearance before gravity, which can cross the surface
            // even on a tiny downhill step at a crest (#166).
            let resting = was_grounded
                && previous_y >= surface
                && map.fits(self.feet.with_y(previous_y), self.height);
            self.feet.y = if resting {
                previous_y.min(ground)
            } else {
                ground
            };
            self.velocity = 0.;
        }
        // Stop at the last clear height, so a fast rise or fall cannot pass
        // a thin ceiling or a roof too steep to count as ground (#165).
        if self.feet.y != previous_y
            && let Some(clear) = map.sweep(
                self.feet.with_y(previous_y) + clearance,
                self.feet + clearance,
                self.height,
            )
        {
            self.feet.y = clear.y - clearance.y;
            self.velocity = 0.;
        }
        if self.velocity == 0. && impact > 0. {
            // Sum semi-implicit gravity steps from the apex, excluding travel below the floor.
            let drop_m = impact * (impact + 9.81 * dt) / (2. * 9.81) - (self.feet.y - predicted_y);
            self.health.land(
                drop_m + 0.0001,
                self.tuning.get(Knob::FallHeight),
                self.stride.sin() >= 0.,
            );
            if self.jumped {
                self.jumped = false;
                self.recovery = RECOVERY_SECONDS;
                self.speed *= LANDING_CARRY;
            }
        }
        self.keep_body_clear(map);
        let distance = (self.feet - before).xz().length();
        if self.prone && was_grounded && movement != Vec2::ZERO {
            // A quarter metre catches up even at full twist. Sliding along
            // a wall counts, pushing against one without moving does not.
            let turn = Self::PRONE_LIMIT * distance / 0.25;
            self.prone_yaw += (self.yaw - self.prone_yaw).clamp(-turn, turn);
        }
        self.steps += distance;
        // Keep the takeoff phase in snapshots. Ground motion advances it
        // again from the same point, including the landing recovery.
        if !self.jumped {
            let local = Quat::from_rotation_y(self.yaw).inverse() * self.speed;
            self.stride += distance * crate::injury::gait_rate(local, self.height);
        }
    }
    pub fn tick(&mut self, map: &Range, fire: bool, reload: bool, dt: f32) -> Option<Shot> {
        self.sway_time = (self.sway_time + dt) % 62.83185;
        // Firing cadence controls how much of the next kick stays in the aim.
        self.burst = if self.calibration {
            0.
        } else {
            (self.burst - dt * 1.6).max(0.)
        };
        self.kick *= (-12. * dt).exp();
        self.recoil *= (-13. * dt).exp();
        if self.recoil < 0.0005 {
            self.recoil = 0.;
        }
        self.flash = (self.flash - dt).max(0.);
        self.cooldown = (self.cooldown - dt).max(0.);
        self.grenade_reload = (self.grenade_reload - dt).max(0.);
        self.frag_cooldown = (self.frag_cooldown - dt).max(0.);
        self.equip = (self.equip - dt).max(0.);
        // Pulling the trigger on an empty tube also starts changing the round.
        self.work_rocket(reload || fire, dt);
        let specs = self.arm().specs();
        let rifle = self.holds_firearm();
        if rifle && reload && !self.endless && self.ammo < specs.capacity && self.reload <= 0. {
            self.reload = specs.reload_seconds;
        }
        if self.reload > 0. {
            self.reload -= dt;
            if self.reload <= 0. {
                self.ammo = specs.capacity;
            }
            return None;
        }
        if !fire || !rifle || !self.ready() || self.ammo == 0 || self.cooldown > 0. {
            return None;
        }
        self.cooldown = specs.cooldown;
        self.ammo -= 1;
        let mut rot = self.rot();
        let cone = self.hip_cone();
        if cone > 0. {
            rot *= hip_spread(self.sway_time, self.ammo, cone);
        }
        let mut shot = map.shoot(self.eye(), rot, self.barrel());
        self.tracer_phase = (self.tracer_phase + 1) % 3;
        shot.tracer = self.tracer_phase == 0;
        self.last = Some(shot);
        if specs.bolt_action {
            self.ads = 0.;
            self.rechamber = true;
            self.steady = false;
        }
        self.flash = 0.07;
        if !self.calibration {
            // Resolve this shot before changing aim. Only the transient part settles.
            let scale = specs.recoil_scale * self.stance_recoil();
            let buildup = (self.burst / 1.15).powf(1.5);
            let rise = (0.0018 + 0.0075 * buildup) * scale;
            let sway = scale * self.fire_sway();
            let drift = (0.0006 + 0.0027 * buildup) * sway * (self.ammo as f32 * 0.73).sin();
            // The first two rounds of an automatic burst kick less, so the
            // second and third land nearer the aim (#248).
            let early = if specs.auto_capable {
                let t = ((self.burst - 0.2) / 0.08).clamp(0., 1.);
                EARLY_BURST_KICK + (1. - EARLY_BURST_KICK) * t
            } else {
                1.
            };
            self.pitch = (self.pitch + rise).min(1.47);
            self.turn_by(drift);
            self.recoil = (self.recoil + (0.018 + 0.004 * buildup) * scale * early).min(0.085);
            self.kick += (0.005 + 0.002 * buildup) * sway * early * (self.ammo as f32 * 2.4).sin();
            self.burst = (self.burst + 0.30).min(1.15);
            if specs.bolt_action {
                self.recoil = (self.recoil + BOLT_KICK * self.stance_recoil()).min(0.085);
            }
        }
        Some(shot)
    }
}

/// The heading that follows the Embassy's quarter-turn staircase at `radius`
/// metres from the turn's centre, up to the gallery or down to the hall.
#[cfg(test)]
fn embassy_stair_yaw(feet: Vec3, radius: f32, up: bool) -> f32 {
    let from = feet.xz() - vec2(-0.63, -26.1);
    let out = if from.x > 0. {
        Vec2::Y
    } else if from.y < 0. {
        Vec2::NEG_X
    } else {
        from.normalize()
    };
    let along = vec2(-out.y, out.x) * if up { 1. } else { -1. };
    let way = along + out * (radius - from.dot(out)) * 2.;
    (-way.x).atan2(-way.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Noclip (#616) passes the first wall a walker stops at, ignores
    /// gravity, and landing puts the flier back on walkable ground.
    #[test]
    fn noclip_flight_passes_walls_and_lands_on_the_ground() {
        let map = Range::layout();
        let spawn = map.3.spawn(0);
        let chest = spawn.feet + Vec3::Y * 1.;
        let (yaw, wall) = (0..16)
            .map(|i| i as f32 * std::f32::consts::TAU / 16.)
            .find_map(|yaw| {
                let ahead = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
                let hit = map.ray(chest, ahead, 30.)?;
                let distance = hit.point.distance(chest);
                (hit.normal.y.abs() < 0.3 && distance > 1.).then_some((yaw, distance))
            })
            .expect("a wall within 30 m of the spawn");
        let along =
            |p: &Player| (p.feet - spawn.feet).dot(Quat::from_rotation_y(yaw) * Vec3::NEG_Z);
        let seconds = |s: f32| (s / DT) as usize;
        let mut walker = Player {
            yaw,
            ..spawn.clone()
        };
        for _ in 0..seconds((wall + 4.) / WALK_PACE + 1.) {
            walker.walk(&map, vec2(0., -1.), false, DT);
        }
        assert!(along(&walker) < wall, "the walker stops at the wall");

        let mut flier = Player {
            yaw,
            noclip: true,
            ..spawn.clone()
        };
        for _ in 0..seconds((wall + 4.) / FLY_PACE + 0.5) {
            flier.fly(vec2(0., -1.), 0., false, DT);
        }
        assert!(along(&flier) > wall + 2., "the flier passes it");
        assert!(
            (flier.feet.y - spawn.feet.y).abs() < 0.01,
            "and does not fall"
        );

        let start = flier.feet;
        for _ in 0..seconds(1.) {
            flier.fly(Vec2::ZERO, -1., true, DT);
        }
        assert!(flier.feet.y < start.y - 20., "it sinks through the ground");
        flier.land_from_flight(&map);
        assert!(flier.feet.y > start.y - 3., "landing climbs back out");
        assert!(flier.grounded(&map), "onto walkable ground");
        for _ in 0..seconds(1.) {
            flier.walk(&map, Vec2::ZERO, false, DT);
        }
        assert_eq!(flier.health.hp, 100, "with no fall");
    }
    #[test]
    fn rifle_variants_have_distinct_capacity_cadence_recoil_handling_and_optics() {
        let map = Range::layout();
        let service = RifleVariant::Service.specs();
        let carbine = RifleVariant::Carbine.specs();
        let marksman = RifleVariant::Marksman.specs();

        assert_eq!(
            (service.capacity, carbine.capacity, marksman.capacity),
            (20, 30, 10)
        );
        assert!(carbine.cooldown < service.cooldown && service.cooldown < marksman.cooldown);
        assert!(carbine.ads_speed > service.ads_speed && service.ads_speed > marksman.ads_speed);
        assert!(marksman.ads_zoom > service.ads_zoom && service.ads_zoom > carbine.ads_zoom);
        assert!(service.auto_capable && carbine.auto_capable && !marksman.auto_capable);

        let mut p_carbine = Player::default();
        p_carbine.select_rifle(RifleVariant::Carbine);
        assert_eq!(p_carbine.ammo_readout().capacity, 30);
        assert_eq!(p_carbine.ammo_readout().in_magazine, 30);
        p_carbine
            .tick(&map, true, false, 1. / 64.)
            .expect("carbine fires");

        let mut p_dmr = Player::default();
        p_dmr.select_rifle(RifleVariant::Marksman);
        assert_eq!(p_dmr.ammo_readout().capacity, 10);
        p_dmr.tick(&map, true, false, 1. / 64.).expect("dmr fires");
        assert!(
            p_dmr.pitch < p_carbine.pitch,
            "marksman rifle should climb less per shot than carbine: {} vs {}",
            p_dmr.pitch,
            p_carbine.pitch
        );
    }
    #[test]
    fn sniper_rifle_variants_have_distinct_optics_handling_capacity_and_firing_cadence() {
        let map = Range::layout();
        let bolt = RifleVariant::SniperBolt.specs();
        let heavy = RifleVariant::SniperHeavy.specs();
        let service = RifleVariant::Service.specs();

        assert!(bolt.scoped && heavy.scoped && !service.scoped);
        assert!(!bolt.auto_capable && !heavy.auto_capable);
        assert_eq!((bolt.capacity, heavy.capacity), (5, 10));
        // Heavy sniper has deeper zoom, slower ADS handling, faster semi-auto cycle, and heavier recoil than bolt-action.
        assert!(heavy.ads_zoom > bolt.ads_zoom && bolt.ads_zoom > service.ads_zoom);
        assert!(heavy.ads_speed < bolt.ads_speed && bolt.ads_speed < service.ads_speed);
        assert!(bolt.cooldown > heavy.cooldown && heavy.cooldown > service.cooldown);

        let mut p_bolt = Player::default();
        p_bolt.select_rifle(RifleVariant::SniperBolt);
        p_bolt
            .tick(&map, true, false, 1. / 64.)
            .expect("bolt sniper fires");
        assert!(
            p_bolt.tick(&map, true, false, 1. / 64.).is_none(),
            "bolt cycle blocks immediate follow-up"
        );

        let mut p_heavy = Player::default();
        p_heavy.select_rifle(RifleVariant::SniperHeavy);
        p_heavy
            .tick(&map, true, false, 1. / 64.)
            .expect("heavy sniper fires");
        assert!(
            p_heavy.pitch > p_bolt.pitch,
            "heavy .50 sniper should kick harder than bolt-action: {} vs {}",
            p_heavy.pitch,
            p_bolt.pitch
        );
    }
    #[test]
    fn unit_roles_apply_distinct_rifleman_and_sniper_loadouts_pace_and_steadiness() {
        assert_eq!(UnitRole::parse("rifleman"), Some(UnitRole::Rifleman));
        assert_eq!(UnitRole::parse("SNIPER"), Some(UnitRole::Sniper));
        assert_eq!(UnitRole::parse("pilot"), None);

        let mut p = Player::default();
        assert_eq!(p.role, UnitRole::Rifleman);
        assert_eq!(p.rifle, RifleVariant::Service);
        assert_eq!(p.role.specs().pace_scale, 1.0);
        assert_eq!(p.role.specs().sway_scale, 1.0);

        p.select_role(UnitRole::Sniper);
        assert_eq!(p.role, UnitRole::Sniper);
        assert_eq!(p.rifle, RifleVariant::SniperBolt);
        assert_eq!(p.ammo, 5);
        assert!(p.role.specs().pace_scale < 1.0);
        assert!(p.role.specs().sway_scale < 0.8);

        p.select_role(UnitRole::Rifleman);
        assert_eq!(p.role, UnitRole::Rifleman);
        assert_eq!(p.rifle, RifleVariant::Service);
        assert_eq!(p.ammo, MAGAZINE_CAPACITY);
    }
    #[test]
    fn medic_role_treats_health_and_limb_injuries_consumes_medkits_and_never_revives_dead() {
        assert_eq!(UnitRole::parse("medic"), Some(UnitRole::Medic));
        let mut medic = Player::default();
        medic.select_role(UnitRole::Medic);
        assert_eq!(medic.role, UnitRole::Medic);
        assert_eq!(medic.rifle, RifleVariant::Carbine);
        assert_eq!(medic.medkits, 3);
        assert!(medic.role.specs().pace_scale > 1.0);

        // Uninjured teammate does not waste a medkit.
        let mut healthy = Health::default();
        assert!(!medic.treat_target(&mut healthy));
        assert_eq!(medic.medkits, 3);

        // Injured teammate with leg + arm wounds recovers +40 HP and stabilizes legs first, then arms.
        let mut patient = Health::default();
        patient.wound(crate::injury::Region::Shin, true);
        patient.wound(crate::injury::Region::Forearm, false);
        let hp_before = patient.hp;
        assert!(patient.pace() < 1.0 && patient.steadiness() < 1.0);

        assert!(medic.treat_target(&mut patient));
        assert_eq!(medic.medkits, 2);
        assert_eq!(patient.hp, (hp_before + 40).min(100));
        assert_eq!(patient.legs, 0, "first treatment stabilizes leg injury");
        assert_eq!(patient.pace(), 1.0);

        assert!(medic.treat_target(&mut patient));
        assert_eq!(medic.medkits, 1);
        assert_eq!(patient.arms, 0, "second treatment stabilizes arm injury");
        assert_eq!(patient.steadiness(), 1.0);

        // Dead players (hp == 0) cannot be revived.
        let mut dead = Health {
            hp: 0,
            legs: 1,
            ..default()
        };
        assert!(!medic.treat_target(&mut dead));
        assert_eq!(dead.hp, 0);
        assert_eq!(medic.medkits, 1);
    }
    #[test]
    fn grenadier_role_and_40mm_launcher_model_ballistic_arc_arming_reload_and_cover_blocked_splash()
    {
        assert_eq!(UnitRole::parse("grenadier"), Some(UnitRole::Grenadier));
        let mut map = Range::layout();
        let mut g = Player::default();
        g.select_role(UnitRole::Grenadier);
        assert_eq!(g.role, UnitRole::Grenadier);
        assert_eq!(g.grenades, 4);
        assert!(g.role.specs().pace_scale < UnitRole::Rifleman.specs().pace_scale);

        // Armed shot downrange lands via parabolic arc and starts 2.4s breech reload.
        let blast = g.fire_grenade(&map).expect("fires 40mm round");
        assert!(blast.armed && blast.distance >= GRENADE_ARM_DIST);
        assert_eq!(g.grenades, 3);
        assert!(
            g.fire_grenade(&map).is_none(),
            "breech reload blocks immediate second round"
        );

        // After reload completes, firing at a close wall (< 6 m) produces an unarmed dud.
        for _ in 0..160 {
            g.tick(&map, false, false, 1. / 64.);
        }
        map.block("wall", vec3(0., 1.5, -2.5), vec3(4., 3., 0.5), 0);
        #[cfg(feature = "client")]
        assert!(g.launcher_too_close(&map));
        let dud = g.fire_grenade(&map).expect("fires into close wall");
        assert!(!dud.armed, "close impact (< 6 m) should not arm: {:?}", dud);

        // Splash damage falls off with distance and is blocked by solid cover.
        let open_dmg = grenade_blast_damage(&map, vec3(0., 0.2, -10.), vec3(1.5, 0., -10.), 1.75);
        let far_dmg = grenade_blast_damage(&map, vec3(0., 0.2, -10.), vec3(4.5, 0., -10.), 1.75);
        assert!(open_dmg > far_dmg && far_dmg > 0);
        // Keep the explosion level with the torso to measure the exact radius.
        let splash = |distance| {
            grenade_blast_damage(
                &map,
                vec3(0., 1.75 * 0.55, -10.),
                vec3(distance, 0., -10.),
                1.75,
            )
        };
        assert_eq!(splash(0.), 100);
        assert_eq!(splash(5.5), 33);
        assert!(splash(8.24) > 0);
        assert_eq!(splash(8.25), 0);
        // Solid wall between blast (z = -1) and target (z = -4) blocks blast damage completely.
        let blocked_dmg = grenade_blast_damage(&map, vec3(0., 0.5, -1.0), vec3(0., 0., -4.0), 1.75);
        assert_eq!(
            blocked_dmg, 0,
            "solid cover should block 40mm splash damage"
        );
    }
    /// A room divided by a 12 cm wall whose near face is at z = -1.
    fn thin_wall() -> Range {
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("plaster", vec3(0., 1.5, -1.06), vec3(8., 3., 0.12), 0);
        map
    }
    /// How far the body's head and chest reach past the near face of
    /// [`thin_wall`], in metres; zero or less is clear of it.
    fn past_the_wall(p: &Player) -> f32 {
        let mut reach = f32::MIN;
        crate::injury::Body::player(p).visit_volumes(|v| {
            if matches!(
                v.region,
                crate::injury::Region::Head | crate::injury::Region::Chest
            ) {
                reach = reach.max(-1. - (v.a.z.min(v.b.z) - v.radius));
            }
        });
        reach
    }
    #[test]
    fn a_kneeling_or_prone_body_stays_behind_the_wall_it_faces() {
        let map = thin_wall();
        for (stance, prone) in [("kneeling", false), ("prone", true)] {
            let mut p = Player {
                feet: vec3(0., 0., 1.),
                prone,
                ..default()
            };
            for _ in 0..256 {
                p.walk(&map, Vec2::NEG_Y, true, DT);
            }
            assert!(past_the_wall(&p) <= 0., "{stance}: {}", past_the_wall(&p));
            assert!(p.feet.z > -0.75, "{stance} at {}", p.feet);
            // Pressing on does not shuffle it closer or play footsteps.
            let (feet, steps) = (p.feet, p.steps);
            for _ in 0..64 {
                p.walk(&map, Vec2::NEG_Y, true, DT);
            }
            assert!(
                p.feet.distance(feet) < 1e-3 && p.steps - steps < 1e-3,
                "{stance}"
            );
        }
        // Turning to face the wall from beside it backs the body off too.
        let mut p = Player {
            feet: vec3(0., 0., -0.74),
            yaw: std::f32::consts::FRAC_PI_2,
            ..default()
        };
        for _ in 0..64 {
            p.walk(&map, Vec2::ZERO, true, DT);
        }
        p.yaw = 0.;
        p.walk(&map, Vec2::ZERO, true, DT);
        assert!(past_the_wall(&p) <= 0., "turned: {}", past_the_wall(&p));
        // A standing body already clears it and still walks right up to it.
        let mut p = Player {
            feet: vec3(0., 0., 1.),
            ..default()
        };
        for _ in 0..256 {
            p.walk(&map, Vec2::NEG_Y, false, DT);
        }
        assert!(p.feet.z < -0.73, "standing at {}", p.feet);
        assert!(past_the_wall(&p) <= 0., "standing: {}", past_the_wall(&p));
    }
    #[test]
    fn a_limb_reaching_through_a_wall_cannot_be_shot_from_behind_it() {
        // Kneeling hard against the wall: the rifle hands still reach past.
        let mut map = thin_wall();
        let mut target = Player {
            feet: vec3(0., 0., -0.74),
            height: KNEEL_HEIGHT,
            ..default()
        };
        let mut hands = None;
        crate::injury::Body::player(&target).visit_volumes(|v| {
            if v.region == crate::injury::Region::Forearm && v.b.z < -1.1 {
                hands = Some(v.b);
            }
        });
        let hands = hands.expect("a forearm reaches through the 12 cm wall");
        let body = crate::injury::Body::player(&target);
        let shoot = |map: &mut Range, health: &mut Health, from: Vec3| {
            let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (hands - from).normalize());
            let mut shot = map.shoot(from, rot, MUZZLE);
            crate::injury::resolve(map, &mut shot, std::iter::once((7, body, health)))
        };
        let behind = hands + vec3(0.3, 0.1, -3.);
        assert_eq!(
            shoot(&mut map, &mut target.health, behind),
            None,
            "the wall takes it"
        );
        assert_eq!(target.health.hp, 100);
        // From the target's own side the body beside the wall is fair game.
        let chest = target.feet + Vec3::Y * 0.85;
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (chest - vec3(2., 1.2, 3.)).normalize());
        let mut shot = map.shoot(vec3(2., 1.2, 3.), rot, MUZZLE);
        let hit = crate::injury::resolve(
            &mut map,
            &mut shot,
            std::iter::once((7, body, &mut target.health)),
        );
        assert_eq!(hit, Some(7));
        assert!(target.health.hp < 100);
    }
    #[test]
    fn an_arm_hit_sways_a_scope_less_than_before_but_still_more_than_healthy() {
        // Peak angle of the view from the aim point over eight seconds of sway.
        let peak = |arms: u8, ads: f32, steady: bool| {
            let mut p = sniper();
            p.health.arms = arms;
            p.ads = ads;
            p.steady = steady;
            (0..800)
                .map(|i| {
                    let mut q = p.clone();
                    q.sway_time = i as f32 * 0.01;
                    q.view_rotation(Vec2::ZERO).angle_between(Quat::IDENTITY)
                })
                .fold(0f32, f32::max)
        };
        // Before #312 an arm hit took the scope from 0.0048 rad to 0.0203,
        // and holding breath only brought it to 0.0157.
        let healthy = peak(0, 1., false);
        let hit = peak(1, 1., false);
        assert!(hit < 0.0203 * 0.6, "scoped {hit}");
        assert!(hit > healthy, "still noticeable: {hit} vs {healthy}");
        // At time zero both vertical sway and scope drift peak.
        // Check the injury contribution independently of healthy scope drift.
        // Reduce the previous scoped penalty by a quarter, including held breath.
        for (ads, steady, share, retained) in [
            (0., false, 1., 1.),
            (1., false, 0.45, 0.75),
            (1., true, 0.25, 0.75),
        ] {
            let mut p = sniper();
            p.health.arms = 1;
            p.ads = ads;
            p.steady = steady;
            p.sway_time = 0.;
            let pitch = (p.view_rotation(Vec2::ZERO) * Vec3::NEG_Z).y.asin();
            p.health.arms = 0;
            let healthy_pitch = p.scope_sway().y;
            let previous = (0.026 + healthy_pitch) * (1. - 0.58) * share * 0.75;
            assert!((pitch - healthy_pitch - previous * retained).abs() < 1e-6);
        }
        let held = peak(1, 1., true);
        assert!(held < 0.0157 * 0.3, "holding breath {held}");
        assert!(held > peak(0, 1., true) * 2., "still noticeable when held");
        assert!(peak(2, 1., false) > hit, "two hits sway more than one");
        // Retain three quarters of the old unscoped peak.
        assert!((peak(1, 0., false) - 0.0154 * 0.75).abs() < 0.0005);
    }
    fn sniper() -> Player {
        let mut p = Player::default();
        p.select_rifle(RifleVariant::SniperBolt);
        p
    }
    /// Extreme spread, in centimetres at 25 m, of 16 single settled shots
    /// with the same rifle, stance and aim point, at sight travel `ads`.
    fn group_at_25m(rifle: RifleVariant, ads: f32) -> (f32, f32) {
        let map = Range::layout();
        let mut hits = vec![];
        let mut centre = Vec3::ZERO;
        for i in 0..16 {
            let mut p = Player {
                rifle,
                ammo: rifle.specs().capacity,
                ads,
                sway_time: 3. + i as f32 * 0.37,
                ..default()
            };
            centre = p.rot() * Vec3::NEG_Z;
            let shot = p.tick(&map, true, false, 1. / 64.).expect("fires");
            let dir = (shot.aim - shot.eye).normalize();
            hits.push(dir / -dir.z * 25.);
        }
        let aim = centre / -centre.z * 25.;
        let mut spread: f32 = 0.;
        for a in &hits {
            for b in &hits {
                spread = spread.max(a.distance(*b));
            }
        }
        let offset = hits.iter().map(|h| h.distance(aim)).fold(0., f32::max);
        (spread * 100., offset * 100.)
    }
    #[test]
    fn settled_iron_sights_group_tighter_than_hip_fire() {
        for rifle in [
            RifleVariant::Service,
            RifleVariant::Carbine,
            RifleVariant::Marksman,
        ] {
            let (hip, _) = group_at_25m(rifle, 0.);
            let (half, _) = group_at_25m(rifle, 0.5);
            let (sights, off) = group_at_25m(rifle, 1.);
            println!(
                "{:6} 25 m groups: hip {hip:5.1} cm  half-raised {half:5.1} cm  iron sights {sights:4.1} cm (max {off:.1} cm off the aim point)",
                rifle.specs().label
            );
            if rifle.specs().optic_sway == 0. {
                // Settled iron sights put every round on the sight picture.
                assert!(sights < 0.5 && off < 0.5, "{rifle:?}: {sights} {off}");
            } else {
                // The Mk12's optic sways (#614): settled rounds land where
                // the sway carries the reticle, well inside the half-raised
                // group. A held breath steadies it; see net.rs.
                assert!(
                    sights > 0.5 && sights < half * 0.75,
                    "{rifle:?}: {sights} {half}"
                );
            }
            // From the hip the same shots scatter over a hand's breadth or more.
            assert!(hip > 40., "{rifle:?}: {hip}");
            assert!(
                sights < half && half < hip,
                "{rifle:?}: {hip} {half} {sights}"
            );
        }
    }
    #[test]
    fn a_scoped_bolt_shot_goes_dead_centre_and_a_hip_shot_spreads() {
        let map = Range::layout();
        let mut scoped = sniper();
        scoped.ads = 1.;
        scoped.calibration = true;
        let shot = scoped.tick(&map, true, false, 1. / 64.).expect("fires");
        let sight = (shot.aim - shot.eye).normalize();
        let centre = scoped.rot() * Vec3::NEG_Z;
        assert!(
            sight.angle_between(centre) < 1e-4,
            "scoped shots follow the crosshair"
        );

        let mut spread = vec![];
        for i in 0..24 {
            let mut hip = sniper();
            hip.calibration = true;
            hip.sway_time = i as f32 * 0.37;
            let centre = hip.rot() * Vec3::NEG_Z;
            let shot = hip.tick(&map, true, false, 1. / 64.).expect("fires");
            spread.push((shot.aim - shot.eye).normalize().angle_between(centre));
        }
        assert!(spread.iter().all(|&a| a <= HIP_SPREAD + 1e-4), "{spread:?}");
        assert!(
            spread.iter().filter(|&&a| a > HIP_SPREAD * 0.3).count() > 8,
            "hip shots leave the sight line: {spread:?}"
        );
    }
    #[test]
    fn switching_weapons_skips_empty_slots_and_blocks_fire_while_equipping() {
        let map = Range::layout();
        let mut p = Player::default();
        assert!(!p.switch_weapon(WeaponSlot::Rifle), "already in hand");
        assert!(
            !p.switch_weapon(WeaponSlot::Launcher),
            "riflemen carry no launcher"
        );
        assert_eq!(p.cycle_slot(1), WeaponSlot::Pistol);
        assert_eq!(
            p.cycle_slot(-1),
            WeaponSlot::Binoculars,
            "the wheel wraps round to the binoculars, always carried"
        );
        let held = Player {
            slot: WeaponSlot::Smoke,
            ..p.clone()
        };
        assert_eq!(
            held.cycle_slot(-1),
            WeaponSlot::Frag,
            "the wheel skips the empty launcher"
        );

        p.ads = 1.;
        p.reload = 1.;
        assert!(p.switch_weapon(WeaponSlot::Frag));
        assert_eq!(
            (p.ads, p.reload),
            (0., 0.),
            "a switch drops aim and the reload"
        );
        assert!(
            p.tick(&map, true, false, 1. / 64.).is_none(),
            "a frag in hand fires no bullet"
        );
        assert!(
            p.throw_frag(&map).is_none(),
            "nothing leaves the hand while equipping"
        );

        assert!(p.switch_weapon(WeaponSlot::Rifle));
        let ammo = p.ammo;
        let mut fired = 0.;
        for tick in 1..64 {
            if p.tick(&map, true, false, 1. / 64.).is_some() {
                fired = tick as f32 / 64.;
                break;
            }
        }
        assert!(
            (EQUIP_SECONDS..EQUIP_SECONDS + 0.05).contains(&fired),
            "first shot {fired} s after the switch"
        );
        assert_eq!(p.ammo, ammo - 1);
    }
    #[test]
    fn the_last_frag_or_40mm_round_returns_the_rifle_to_hand() {
        let map = Range::layout();
        let mut p = Player::default();
        p.switch_weapon(WeaponSlot::Frag);
        for _ in 0..FRAG_COUNT {
            p.equip = 0.;
            p.frag_cooldown = 0.;
            assert!(p.throw_frag(&map).is_some());
        }
        assert_eq!(p.slot, WeaponSlot::Rifle);
        assert!(!p.ready(), "the rifle still has to come up");
        assert!(!p.switch_weapon(WeaponSlot::Frag), "no frags left");

        let mut g = Player::default();
        g.select_role(UnitRole::Grenadier);
        assert!(g.switch_weapon(WeaponSlot::Launcher));
        g.select_role(UnitRole::Medic);
        assert_eq!(
            g.slot,
            WeaponSlot::Rifle,
            "a new role starts with the rifle"
        );
        g.select_role(UnitRole::Grenadier);
        g.switch_weapon(WeaponSlot::Launcher);
        while g.grenades > 0 {
            g.equip = 0.;
            g.grenade_reload = 0.;
            assert!(g.fire_grenade(&map).is_some());
        }
        assert_eq!(g.slot, WeaponSlot::Rifle);
    }
    /// Where a grenade thrown at `strength` (0 tap, 1 full) and `pitch`
    /// first touches level ground: horizontal distance from the thrower's
    /// feet, or `None` if the fuse runs out in the air.
    fn first_contact(smoke: bool, strength: f32, pitch: f32) -> Option<f32> {
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(400., 1., 400.), 0);
        let mut p = Player {
            pitch: pitch.to_radians(),
            ..default()
        };
        p.charge = strength.max(1e-4) * THROW_CHARGE_SECONDS;
        let mut frag = if smoke {
            p.throw_smoke(&map)
        } else {
            p.throw_frag(&map)
        }
        .expect("throws");
        let dt = 1. / 64.;
        loop {
            let before = frag.vel;
            if frag.step(&map, dt) {
                return None;
            }
            // The first change other than gravity is the first contact.
            if frag.vel.distance(before - Vec3::Y * 9.81 * dt) > 1e-3 {
                return Some(frag.pos.with_y(0.).distance(p.feet.with_y(0.)));
            }
        }
    }

    #[test]
    fn a_full_frag_throw_reaches_farther_and_a_toss_stays_short() {
        let pitches = [0., 10., 20., 30., 35., 40., 45., 50., 60.];
        let longest = |smoke, strength| {
            pitches
                .iter()
                .filter_map(|&p| first_contact(smoke, strength, p))
                .fold(0., f32::max)
        };
        // #223: a full frag throw was 27.9 m at best (40°, standing, level
        // ground, first contact). Now it is about 42 m.
        let full = longest(false, 1.);
        assert!((40. ..45.).contains(&full), "full frag throw {full} m");
        assert!(first_contact(false, 1., 0.).unwrap() > 17.);
        // A tap is unchanged.
        let tap = longest(false, 0.);
        assert!((6. ..6.5).contains(&tap), "tap {tap} m");
        // #272: a smoke grenade's 2.5 s fuse (was 1.5 s, 19 m) still pops it
        // before a high throw lands, but now about 28 m out, short of a frag.
        let smoke = longest(true, 1.);
        assert!((27. ..28.5).contains(&smoke), "smoke {smoke} m");
        // Strength still controls the distance, from a toss to a full throw.
        let mut last = 0.;
        for strength in [0., 0.25, 0.5, 0.75, 1.] {
            let distance = first_contact(false, strength, 30.).unwrap();
            assert!(distance > last + 2., "{strength}: {distance} after {last}");
            last = distance;
        }
    }

    #[test]
    fn frag_bounces_rolls_to_rest_and_explodes_after_its_fuse() {
        let mut map = Range::layout();
        let mut p = Player::default();
        assert_eq!(p.frags, FRAG_COUNT);
        let mut frag = p.throw_frag(&map).expect("throws a frag");
        assert_eq!(p.frags, FRAG_COUNT - 1);
        assert!(
            p.throw_frag(&map).is_none(),
            "cooldown blocks a second throw"
        );

        let (mut ticks, mut bounced, mut falling) = (0, false, false);
        while !frag.step(&map, 1. / 64.) {
            ticks += 1;
            assert!(frag.pos.y > -0.01, "grenade sank into the floor: {frag:?}");
            bounced |= falling && frag.vel.y > 0.;
            falling = frag.vel.y < -1.;
        }
        assert!(bounced, "grenade never bounced");
        assert_eq!(ticks + 1, 192, "fuse is three seconds");
        assert!(
            frag.vel.length() < 0.5,
            "grenade still moving at {}",
            frag.vel
        );
        // The 10 m target board stops it short and knocks it back.
        assert!(
            (-10. ..-3.).contains(&frag.pos.z),
            "a throw carries downrange: {frag:?}"
        );

        // A wall in front of the thrower bounces the grenade back.
        for _ in 0..64 {
            p.tick(&map, false, false, 1. / 64.);
        }
        map.block("wall", vec3(0., 1.5, -2.5), vec3(4., 3., 0.5), 0);
        let mut frag = p.throw_frag(&map).expect("second frag");
        assert_eq!(p.frags, 0);
        while !frag.step(&map, 1. / 64.) {}
        assert!(frag.pos.z > -2.2, "grenade passed the wall: {frag:?}");
        for _ in 0..64 {
            p.tick(&map, false, false, 1. / 64.);
        }
        assert!(p.throw_frag(&map).is_none(), "no frags left this life");
    }
    #[test]
    fn a_sensor_reads_sprinters_clearly_walkers_faintly_and_misses_the_rest() {
        let sensor = vec3(0., 0.1, 0.);
        let soldier = |x: f32, speed: f32, shuffle: bool| Player {
            feet: vec3(x, 0., 0.),
            speed: vec3(0., 0., -speed),
            shuffle,
            ..default()
        };
        // A sprint at full pace, a run and a crouched walk.
        assert_eq!(
            sense(sensor, &soldier(10., SPRINT_PACE, false)),
            Some(Reading::Clear)
        );
        assert_eq!(
            sense(sensor, &soldier(10., WALK_PACE, false)),
            Some(Reading::Faint)
        );
        assert_eq!(
            sense(sensor, &soldier(10., 1.7, false)),
            Some(Reading::Faint)
        );
        // A shuffle, standing or crouched, and standing still go unread.
        assert_eq!(
            sense(sensor, &soldier(10., WALK_PACE * SHUFFLE_PACE, true)),
            None
        );
        assert_eq!(sense(sensor, &soldier(10., 1.7 * SHUFFLE_PACE, true)), None);
        assert_eq!(sense(sensor, &soldier(10., 0., false)), None);
        // A sprint shows even with the shuffle key held.
        assert_eq!(
            sense(sensor, &soldier(10., SPRINT_PACE, true)),
            Some(Reading::Clear)
        );
        // Out of range or dead, nothing.
        assert_eq!(
            sense(sensor, &soldier(SENSOR_RADIUS + 0.5, SPRINT_PACE, false)),
            None
        );
        let mut dead = soldier(10., SPRINT_PACE, false);
        dead.health.hp = 0;
        assert_eq!(sense(sensor, &dead), None);
        // A faint contact shows only the centre of its square.
        let faint = faint_position(vec3(5.3, 1., -0.4));
        assert_eq!(faint, vec3(6., 1., -2.));
        assert_eq!(faint_position(vec3(4.1, 1., -3.9)), faint);
    }
    #[test]
    fn a_sensor_is_set_down_ahead_once_a_life() {
        let map = Range::layout();
        let mut p = Player::default();
        assert!(p.deploy_sensor(&map).is_none(), "only from the sensor slot");
        assert!(p.switch_weapon(WeaponSlot::Sensor));
        assert_eq!(p.ammo_readout().in_magazine, SENSOR_COUNT);
        assert!(p.deploy_sensor(&map).is_none(), "not while equipping");
        p.equip = 0.;
        let at = p.deploy_sensor(&map).expect("sets a sensor down");
        let ahead = (at - p.feet).xz();
        assert!((ahead.length() - 0.6).abs() < 0.01, "{ahead}");
        assert!(
            ahead.dot((p.rot() * Vec3::NEG_Z).xz()) > 0.,
            "ahead, not behind"
        );
        let floor = map.ray(at, Vec3::NEG_Y, 1.).expect("stands on the ground");
        assert!((at.y - floor.point.y - SENSOR_HEIGHT).abs() < 0.01);
        assert_eq!((p.sensors, p.slot), (0, WeaponSlot::Rifle));
        assert!(!p.switch_weapon(WeaponSlot::Sensor), "one sensor a life");
    }
    #[test]
    fn every_kit_in_the_menu_selects_its_role_and_rifle() {
        for role in UnitRole::ALL {
            assert_eq!(role.rifles()[0], role.specs().default_rifle);
            for &rifle in role.rifles() {
                let mut p = Player::default();
                p.select_kit(role, rifle).unwrap();
                assert_eq!((p.role, p.rifle), (role, rifle));
                assert_eq!(p.ammo, rifle.specs().capacity);
                assert_eq!(
                    (p.grenades, p.medkits),
                    (
                        if p.rocketeer() {
                            0
                        } else {
                            role.specs().grenades
                        },
                        role.specs().medkits
                    )
                );
                assert_eq!(RifleVariant::parse(rifle.specs().label), Some(rifle));
            }
        }
        assert_eq!(RifleVariant::parse("m24"), Some(RifleVariant::SniperBolt));
        assert_eq!(
            RifleVariant::parse("M82A1"),
            Some(RifleVariant::SniperHeavy)
        );
        assert_eq!(RifleVariant::parse("ak47"), None);
        let mut p = Player::default();
        let refused = p.select_kit(UnitRole::Medic, RifleVariant::SniperHeavy);
        assert_eq!(
            refused,
            Err("A medic carries the M4A1, not the M82A1.".into())
        );
        assert_eq!(
            (p.role, p.rifle),
            (UnitRole::Rifleman, RifleVariant::Service)
        );
        let gear = |rifle| UnitRole::Grenadier.equipment(rifle);
        assert_eq!(gear(RifleVariant::Service), "40mm launcher, 4 rounds");
        assert_eq!(
            gear(RifleVariant::Carbine),
            "rocket launcher, 1 loaded + 2 spare"
        );
    }
    #[test]
    fn a_thrown_smoke_grenade_pours_a_cloud_that_hides_only_while_dense() {
        let map = Range::layout();
        let mut p = Player::default();
        assert!(p.switch_weapon(WeaponSlot::Smoke));
        assert_eq!(p.ammo_readout().in_magazine, SMOKE_COUNT);
        p.equip = 0.;
        let mut canister = p.throw_smoke(&map).expect("throws a smoke grenade");
        assert!(canister.smoke);
        assert_eq!(
            (p.smokes, p.frags),
            (0, FRAG_COUNT),
            "a frag is still carried"
        );
        assert_eq!(p.slot, WeaponSlot::Rifle, "the rifle comes back");
        assert!(!p.switch_weapon(WeaponSlot::Smoke), "one smoke a life");
        let mut fuse = 0;
        while !canister.step(&map, 1. / 64.) {
            fuse += 1;
        }
        // #272: 2.5 s at 64 ticks a second.
        assert!((155..165).contains(&fuse), "pours out after {fuse} ticks");
        assert!(
            canister.pos.z < -2.,
            "a throw carries downrange: {canister:?}"
        );

        let mut cloud = Smoke::new(canister.pos);
        cloud.settle(&map);
        let at = cloud.pos;
        // Two soldiers on either side of the canister, one beside it.
        let (near, far) = (at + vec3(0., 1.6, 12.), at + vec3(0., 1.6, -12.));
        let aside = at + vec3(SMOKE_RADIUS * 2.6, 1.6, -12.);
        assert!(!cloud.blocks(near, far), "the first wisps hide nothing");
        while cloud.age < 3. {
            assert!(!cloud.step(1. / 64.));
        }
        assert!(cloud.blocks(near, far), "a dense cloud hides the far side");
        assert!(
            cloud.blocks(at + Vec3::Y * 1.6, far),
            "inside it nothing shows"
        );
        assert!(
            !cloud.blocks(near, aside),
            "a line past the cloud stays clear"
        );
        assert!(
            !cloud.blocks(near + Vec3::Y * 10., far + Vec3::Y * 10.),
            "the cloud hugs the ground"
        );
        assert!(
            smoke_hides(std::slice::from_ref(&cloud), near, far) && !smoke_hides(&[], near, far)
        );
        let mut thinned = 0.;
        while !cloud.step(1. / 64.) {
            if !cloud.blocks(near, far) && thinned == 0. {
                thinned = cloud.age;
            }
        }
        assert!(
            (SMOKE_SECONDS - 6. ..SMOKE_SECONDS).contains(&thinned),
            "the cloud thins out near the end, not at {thinned}"
        );
        assert_eq!(cloud.strength(), 0.);
    }

    #[test]
    fn bullets_and_blasts_open_smoke_for_a_moment() {
        let mut field = Range::default();
        field.block("ground", vec3(0., -0.5, 0.), vec3(80., 1., 80.), 0);
        let grown = |age| {
            let mut cloud = Smoke::new(Vec3::ZERO);
            cloud.settle(&field);
            cloud.fill_now();
            cloud.age = age;
            cloud
        };
        let (near, far) = (vec3(0., 1.5, 12.), vec3(0., 1.5, -12.));
        let beside = |p: Vec3| p + Vec3::X * 1.5;
        // A shot straight through opens its own line, both ways.
        let mut cloud = grown(8.);
        puncture(&mut [], Puncture::Bullet(near, far), 0.);
        cloud.puncture(Puncture::Bullet(near, far), 0.);
        cloud.step(0.1);
        assert!(!cloud.blocks(near, far) && !cloud.blocks(far, near));
        assert!(cloud.blocks(beside(near), beside(far)), "only a tunnel");
        cloud.step(1.9);
        assert!(cloud.blocks(near, far), "it closes");
        assert_eq!(cloud.openings().count(), 0);
        // A shot that stops halfway leaves the other half standing.
        let mut cloud = grown(8.);
        cloud.puncture(Puncture::Bullet(near, vec3(0., 1.5, 0.)), 0.);
        cloud.step(0.1);
        assert!(cloud.blocks(near, far));
        // A grenade in the middle clears it, one beside it only that side.
        let mut cloud = grown(8.);
        cloud.puncture(Puncture::Blast(Vec3::Y * 0.1), 0.);
        cloud.step(0.3);
        assert!(!cloud.blocks(near, far));
        cloud.step(5.);
        assert!(cloud.blocks(near, far), "it fills again");
        let mut cloud = grown(8.);
        cloud.puncture(Puncture::Blast(vec3(4.5, 0.1, 0.)), 0.);
        cloud.step(0.3);
        let side = Vec3::X * 3.;
        assert!(!cloud.blocks(near + side, far + side));
        assert!(cloud.blocks(near - side, far - side));
        // Far away nothing happens.
        let mut cloud = grown(8.);
        cloud.puncture(Puncture::Blast(vec3(20., 0., 0.)), 0.);
        cloud.puncture(Puncture::Bullet(near + side * 5., far + side * 5.), 0.);
        assert_eq!(cloud, grown(8.));
        // One heard of late is as old as it should be, and none is torn
        // before the smoke was there.
        let (mut live, mut late) = (grown(8.), grown(9.));
        live.puncture(Puncture::Blast(Vec3::ZERO), 0.);
        live.age = 9.;
        late.puncture(Puncture::Blast(Vec3::ZERO), 1.);
        assert_eq!(live, late);
        let mut young = grown(0.5);
        young.puncture(Puncture::Blast(Vec3::ZERO), 1.);
        assert_eq!(young, grown(0.5));
        // A new snapshot keeps them; however many shots, they stay bounded.
        let mut next = grown(9.1);
        next.inherit(&mut [live]);
        assert_eq!(next.openings().count(), 1);
        for _ in 0..200 {
            next.puncture(Puncture::Bullet(near, far), 0.);
        }
        assert_eq!(next.holes.len(), MAX_HOLES);
    }

    #[test]
    fn frag_kills_within_three_metres_and_wounds_out_to_eleven() {
        let map = Range::layout();
        let blast = vec3(0., 0.05, -10.);
        let hurt = |order: &str, x: f32| {
            let tuning = Tuning::default().order(order).unwrap();
            frag_damage(&map, blast, &tuning, vec3(x, 0., -10.), 1.75)
        };
        let at = |x| hurt("reset", x);
        assert_eq!(at(1.), 100);
        assert_eq!(at(3.), 100, "a standing player three metres away dies");
        let (mid, edge, out) = (at(7.), at(10.5), at(11.));
        assert!(mid > edge && edge > 0 && out == 0, "{mid} {edge} {out}");
        assert!(
            (40..=60).contains(&mid),
            "half damage around seven metres: {mid}"
        );
        // The kill zone and the damage radius move apart from each other.
        assert_eq!(hurt("blast=22", 3.), 100);
        assert!((1..100).contains(&hurt("blast=22", 5.)));
        assert_eq!((hurt("kill=6", 5.), hurt("kill=6", 11.)), (100, 0));
        // The damage radius limits a kill zone as wide or wider.
        for order in ["blast=5 kill=5", "blast=5 kill=9"] {
            assert_eq!((hurt(order, 4.8), hurt(order, 5.)), (100, 0), "{order}");
        }
        // The example the menu gives admins.
        for (metres, want) in [(5, 100), (6, 80), (7, 60), (8, 40), (9, 20), (10, 0)] {
            let target = blast + Vec3::X * metres as f32 - Vec3::Y * (1.75 * 0.55);
            let tuning = Tuning::default().order("blast=10 kill=5").unwrap();
            let damage = frag_damage(
                &map,
                blast + Vec3::Y * 2.,
                &tuning,
                target + Vec3::Y * 2.,
                1.75,
            );
            assert_eq!(damage, want, "{metres} m");
        }
        let push = frag_knockback(blast, FRAG_BLAST_RADIUS, vec3(2., 0., -10.), 1.75);
        assert!(push.x > 0. && push.y > 0. && push.z.abs() < 1e-4, "{push}");
        let mut p = Player {
            feet: vec3(2., 0., -10.),
            ..default()
        };
        p.knock(push);
        assert!(p.speed.x > 0. && p.velocity > 0.);
    }
    #[test]
    fn camo_net_conceals_at_range_allows_close_sight_and_never_blocks_bullets_or_movement() {
        let mut map = Range::layout();
        map.1.push(("camo_net", Transform::from_xyz(0., 0., -6.)));

        // Distant sightline (> 8 m) across the camo net is concealed.
        assert!(map.sight_blocked_by_camo_net(vec3(0., 1.5, 0.), vec3(0., 1.5, -12.)));
        // Close sightline (<= 8 m) can see through the mesh gaps.
        assert!(!map.sight_blocked_by_camo_net(vec3(0., 1.5, -3.), vec3(0., 1.5, -9.)));
        // Bullets pass cleanly through the camo net at z = -6 and strike the 10 m target board behind it.
        let hit = map
            .ray(vec3(0., 1.5, 0.), Vec3::NEG_Z, 12.)
            .expect("bullet should pass through camo net to hit board behind it");
        assert_eq!(hit.name, "board");
        assert!(hit.point.z < -9.5);
        // Player can walk straight under/through the camo net.
        let mut p = Player {
            feet: vec3(0., 0., -3.),
            jog: true,
            ..default()
        };
        for _ in 0..120 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.z < -8.0,
            "player should move freely under camo net: {:?}",
            p.feet
        );
    }
    #[test]
    fn an_upload_in_the_castle_slot_goes_by_its_own_name() {
        assert_eq!(Level::Castle.build().title(), "Castle");
        assert_eq!(Level::Embassy.build().title(), "Embassy");
        let mut river = maps::fixture(Level::Castle);
        river.id = "river".into();
        assert_eq!(river.to_range(Level::Castle).unwrap().title(), "River");
        assert_eq!(Range::default().title(), "Range", "no map file yet");
    }
    #[test]
    fn collision_trimesh_per_triangle_physical_materials_resolve_consistently_for_rays_and_ground()
    {
        let mut file = maps::MapFile {
            schema: maps::SCHEMA,
            id: "castle".into(),
            spawns: vec![
                maps::SpawnData {
                    pos: [-2., -2.],
                    yaw: 0.,
                },
                maps::SpawnData {
                    pos: [2., -2.],
                    yaw: 0.,
                },
                maps::SpawnData {
                    pos: [-2., 2.],
                    yaw: 0.,
                },
                maps::SpawnData {
                    pos: [2., 2.],
                    yaw: 0.,
                },
            ],
            solids: vec![maps::SolidData {
                name: "ground".into(),
                pos: [0., -2.0, 0.],
                rot: [0., 0., 0., 1.],
                size: [40., 1., 40.],
                color: 0x556644,
                collision_only: true,
                material: None,
            }],
            collision_mesh: Some(maps::CollisionMesh {
                // Two adjacent floor quads at y = 0: x in [-4, 0] is grass, x in [0, 4] is metal.
                vertices: vec![
                    [-4., 0., -4.],
                    [0., 0., -4.],
                    [0., 0., 4.],
                    [-4., 0., 4.],
                    [0., 0., -4.],
                    [4., 0., -4.],
                    [4., 0., 4.],
                    [0., 0., 4.],
                ],
                indices: vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]],
                materials: vec!["grass".into(), "metal".into()],
                tri_materials: vec![0, 0, 1, 1],
            }),
            ..maps::MapFile::default()
        };
        let range = file
            .to_range(Level::Castle)
            .expect("multi-material trimesh validates");

        let grass_hit = range
            .ray(vec3(-2., 1.0, 0.), Vec3::NEG_Y, 2.0)
            .expect("hits grass triangle");
        assert_eq!(grass_hit.name, "grass");
        assert_eq!(range.surface_name(grass_hit.surface), Some("grass"));
        assert_eq!(range.ground_surface(vec3(-2., 0., 0.)), Some("grass"));

        let metal_hit = range
            .ray(vec3(2., 1.0, 0.), Vec3::NEG_Y, 2.0)
            .expect("hits metal triangle");
        assert_eq!(metal_hit.name, "metal");
        assert_eq!(range.surface_name(metal_hit.surface), Some("metal"));
        assert_eq!(range.ground_surface(vec3(2., 0., 0.)), Some("metal"));

        // Mismatched tri_materials length is rejected by map validation.
        file.collision_mesh.as_mut().unwrap().tri_materials.pop();
        assert!(file.to_range(Level::Castle).is_err());
    }
    #[test]
    fn players_cross_a_groove_whose_walls_stick_out_of_the_floor() {
        use std::f32::consts::FRAC_PI_2;
        // Docks (#141): a 0.8 m groove, 0.2 m deep, whose side walls end
        // 3 cm above the floor around it, with no top to step onto.
        let quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| [a, b, c, d];
        let quads = [
            quad([-4., 0., -4.], [0., 0., -4.], [0., 0., 4.], [-4., 0., 4.]),
            quad(
                [0., -0.2, -4.],
                [0.8, -0.2, -4.],
                [0.8, -0.2, 4.],
                [0., -0.2, 4.],
            ),
            quad([0.8, 0., -4.], [4., 0., -4.], [4., 0., 4.], [0.8, 0., 4.]),
            quad(
                [0., -0.2, -4.],
                [0., 0.03, -4.],
                [0., 0.03, 4.],
                [0., -0.2, 4.],
            ),
            quad(
                [0.8, -0.2, -4.],
                [0.8, 0.03, -4.],
                [0.8, 0.03, 4.],
                [0.8, -0.2, 4.],
            ),
            // A box beside the groove: its 1 m face still stops a walker.
            quad([2.5, 0., -4.], [2.5, 1., -4.], [2.5, 1., 4.], [2.5, 0., 4.]),
        ];
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for corners in quads {
            let at = vertices.len() as u32;
            vertices.extend(corners);
            indices.extend([[at, at + 1, at + 2], [at, at + 2, at + 3]]);
        }
        let spawn = |x, z| maps::SpawnData {
            pos: [x, z],
            yaw: 0.,
        };
        let file = maps::MapFile {
            schema: maps::SCHEMA,
            id: "castle".into(),
            spawns: vec![
                spawn(-2., -2.),
                spawn(-2., 2.),
                spawn(2., -2.),
                spawn(2., 2.),
            ],
            solids: vec![maps::SolidData {
                name: "ground".into(),
                pos: [0., -2.0, 0.],
                rot: [0., 0., 0., 1.],
                size: [40., 1., 40.],
                color: 0x556644,
                collision_only: true,
                material: None,
            }],
            collision_mesh: Some(maps::CollisionMesh {
                vertices,
                indices,
                materials: vec![],
                tri_materials: vec![],
            }),
            ..maps::MapFile::default()
        };
        let map = file.to_range(Level::Castle).expect("groove mesh validates");

        for (prone, duck) in [(false, false), (false, true), (true, false)] {
            // Eastward the crossing ends 1 m short of the box: a prone
            // body keeps its head out of the box's face (#642).
            for (from, to, yaw) in [(-1.2, 1.5, -FRAC_PI_2), (1.8, -1.2, FRAC_PI_2)] {
                let mut p = Player {
                    feet: vec3(from, 0., 0.),
                    yaw,
                    prone,
                    height: if prone { PRONE_HEIGHT } else { STAND_HEIGHT },
                    ..default()
                };
                for _ in 0..(8. / crate::net::DT) as usize {
                    p.walk(&map, Vec2::NEG_Y, duck, crate::net::DT);
                    if (p.feet.x - from).abs() >= (to - from).abs() {
                        break;
                    }
                }
                assert!(
                    (p.feet.x - from).abs() >= (to - from).abs() && p.feet.y.abs() < 0.01,
                    "prone {prone}, duck {duck}: stuck at {:?} crossing from {from}",
                    p.feet
                );
            }
        }

        let mut p = Player {
            feet: vec3(1.8, 0., 0.),
            yaw: -FRAC_PI_2,
            ..default()
        };
        for _ in 0..128 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.x < 2.3 && p.feet.y < 0.01,
            "walked up the box: {:?}",
            p.feet
        );
    }
    #[test]
    fn a_soldier_on_a_ladder_shoots_wide_kicks_harder_and_sways() {
        let map = Level::Embassy.build();
        let ladder = map.5.ladders[0];
        let base = ladder.base + Vec3::new(ladder.normal.x * 0.45, 0.0, ladder.normal.y * 0.45);
        for rifle in [RifleVariant::Service, RifleVariant::SniperBolt] {
            let mut p = Player {
                feet: base,
                rifle,
                ..default()
            };
            p.ads = 1.;
            let (aimed, kick) = (p.hip_cone(), p.stance_recoil());
            let still = p.view_rotation(Vec2::ZERO);
            for _ in 0..40 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(
                p.climbing && p.feet.y > ladder.base.y + 1.,
                "{rifle:?} climbs"
            );
            assert!(
                p.hip_cone() >= CLIMB_SPREAD && p.hip_cone() > aimed,
                "{rifle:?}"
            );
            assert!(p.stance_recoil() > 1.9 * kick, "{rifle:?} kicks harder");
            p.sway_time = 0.3;
            assert!(
                p.view_rotation(Vec2::ZERO).angle_between(still) > 0.005,
                "sways"
            );
            // Off the top onto the roof, the aim settles again.
            for _ in 0..300 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(!p.climbing, "{rifle:?} on the roof");
            assert_eq!(
                (p.hip_cone(), p.stance_recoil()),
                (aimed, kick),
                "{rifle:?}"
            );
        }
    }

    #[test]
    fn embassy_playground_is_walkable_up_the_steps_across_the_bridge_and_down_the_slide() {
        let map = Level::Embassy.build();
        let mut p = Player {
            feet: Vec3::new(2.85, 0.008, -59.2),
            ..default()
        };
        for _ in 0..110 {
            p.walk(&map, Vec2::Y, false, crate::net::DT);
            if p.feet.z >= -55.18 {
                break;
            }
        }
        assert!(
            (p.feet.y - 1.556).abs() < 0.03 && p.feet.z >= -55.18,
            "steps {:?}",
            p.feet
        );
        for direction in [1., -1.] {
            for _ in 0..110 {
                p.walk(&map, Vec2::X * direction, false, crate::net::DT);
                assert!(p.feet.y > 1.49, "bridge {:?}", p.feet);
                if (p.feet.x - 4.945) * direction >= 2.065 {
                    break;
                }
            }
            assert!((p.feet.x - 4.945) * direction >= 2.065, "deck {:?}", p.feet);
        }
        for _ in 0..105 {
            p.walk(&map, Vec2::Y, false, crate::net::DT);
        }
        assert!(
            p.feet.z > -50.6 && p.feet.y < 0.035 && p.grounded(&map),
            "slide {:?}",
            p.feet
        );
        assert_eq!(p.health.hp, 100);
    }

    #[test]
    fn embassy_fire_engine_can_be_climbed_from_the_street() {
        let map = Level::Embassy.build();
        let mut p = Player {
            feet: Vec3::new(34.25, -0.093, 4.5),
            yaw: std::f32::consts::FRAC_PI_2,
            ..default()
        };
        for _ in 0..65 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        for _ in 0..20 {
            p.walk(&map, Vec2::ZERO, false, crate::net::DT);
        }
        assert!(
            !p.climbing && p.grounded(&map),
            "landed on the deck: {:?}",
            p.feet
        );
        assert!((28.1..33.5).contains(&p.feet.x));
        assert!((p.feet.y - 1.99).abs() < 0.02, "{:?}", p.feet);
    }

    #[test]
    fn player_climbs_and_descends_embassy_rooftop_ladder_cleanly() {
        let map = Level::Embassy.build();
        let ladder = map
            .5
            .ladders
            .first()
            .copied()
            .expect("Embassy must have a climbable rooftop ladder");
        assert!(ladder.height >= 7.5);

        // Start at the base of the ladder facing the wall and climb with W (movement.y = -1).
        let mut p = Player {
            feet: ladder.base + Vec3::new(ladder.normal.x * 0.45, 0.0, ladder.normal.y * 0.45),
            ..default()
        };
        for _ in 0..260 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            if p.feet.y >= ladder.base.y + ladder.height {
                break;
            }
        }
        assert!(
            p.feet.y >= ladder.base.y + ladder.height,
            "player should reach the Embassy rooftop: {:?}",
            p.feet
        );
        assert_eq!(
            p.health.hp, 100,
            "climbing onto rooftop must not injure player"
        );

        // Now step back onto the top of the ladder and descend cleanly with S (movement.y = +1).
        p.feet = ladder.base
            + Vec3::new(
                ladder.normal.x * 0.35,
                ladder.height,
                ladder.normal.y * 0.35,
            );
        for _ in 0..260 {
            p.walk(&map, Vec2::Y, false, crate::net::DT);
            if p.feet.y <= ladder.base.y + 0.05 {
                break;
            }
        }
        assert!(
            p.feet.y <= ladder.base.y + 0.1,
            "player should descend safely back to ground: {:?}",
            p.feet
        );
        assert_eq!(
            p.health.hp, 100,
            "descending ladder must not cause fall damage"
        );
    }

    /// Jump lets go of a ladder whether the player is climbing, descending
    /// or holding still (#558). Keys held after the jump do not grab the
    /// same rungs again on the way down; the player lands clear of the
    /// ladder and can climb it again from there.
    #[test]
    fn jumping_off_a_ladder_lets_go_and_lands_clear() {
        let map = Level::Embassy.build();
        let ladder = map.5.ladders[0];
        let out = Vec3::new(ladder.normal.x, 0., ladder.normal.y);
        let base = ladder.base + out * 0.45;
        for held in [Vec2::NEG_Y, Vec2::Y, Vec2::ZERO] {
            let mut p = Player {
                feet: base,
                ..default()
            };
            while p.feet.y < ladder.base.y + 1.8 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            // One tick in the held direction, as the jump key goes down.
            p.walk(&map, held, false, crate::net::DT);
            assert!(p.climbing, "{held}: on the ladder");
            let height = p.feet.y;
            p.try_jump(&map, held);
            assert!(p.jumped && !p.climbing, "{held}: let go");
            let mut peak = height;
            for _ in 0..256 {
                p.walk(&map, held, false, crate::net::DT);
                assert!(!p.climbing, "{held}: grabbed the ladder again");
                peak = peak.max(p.feet.y);
                if !p.jumped {
                    break;
                }
            }
            assert!(!p.jumped, "{held}: never landed: {:?}", p.feet);
            assert!(peak > height + 0.1, "{held}: no hop off the rungs");
            assert!(
                (p.feet.y - ladder.base.y).abs() < 0.1,
                "{held}: landed at {:?}",
                p.feet
            );
            let away = (p.feet - ladder.base).dot(out);
            assert!(away > 0.9, "{held}: landed {away} m from the wall");
            assert_eq!(p.health.hp, 100, "{held}: hurt by the drop");
            // Once clear, the same ladder climbs again.
            p.feet = base;
            for _ in 0..40 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(p.climbing && p.feet.y > ladder.base.y + 0.5, "{held}");
        }
        // A jump toward a ladder still catches it.
        let mut p = Player {
            feet: ladder.base + out * 1.3,
            yaw: (-out.x).atan2(-out.z) + std::f32::consts::PI,
            ..default()
        };
        p.try_jump(&map, Vec2::NEG_Y);
        assert!(p.jumped && p.speed.dot(out) < 0., "jumps at the wall");
        let caught = (0..64).any(|_| {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            p.climbing
        });
        assert!(caught, "a jump at the ladder grabs it: {:?}", p.feet);
    }

    /// With leg wounds a jump only lets go of the ladder: no push upward
    /// (#558), as a jump from the ground needs both legs.
    #[test]
    fn wounded_legs_let_go_of_a_ladder_without_a_hop() {
        let map = Level::Embassy.build();
        let ladder = map.5.ladders[0];
        let out = Vec3::new(ladder.normal.x, 0., ladder.normal.y);
        let mut p = Player {
            feet: ladder.base + out * 0.45,
            ..default()
        };
        while p.feet.y < ladder.base.y + 1.5 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        p.health.legs = 1;
        let height = p.feet.y;
        p.try_jump(&map, Vec2::ZERO);
        assert!(!p.climbing && p.velocity == 0.);
        p.walk(&map, Vec2::ZERO, false, crate::net::DT);
        assert!(p.feet.y < height, "falls at once");
    }
    #[test]
    fn calibration_and_edges() {
        let map = Range::layout();
        let eye = Player::default().eye();
        for (x, d) in BOARDS {
            for offset in [
                Vec2::ZERO,
                Vec2::X * 0.49,
                -Vec2::X * 0.49,
                Vec2::Y * 0.69,
                -Vec2::Y * 0.69,
                Vec2::X * 0.53,
                -Vec2::X * 0.53,
                Vec2::Y * 0.74,
                -Vec2::Y * 0.74,
            ] {
                let point = vec3(x + offset.x, eye.y + offset.y, -d);
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (point - eye).normalize());
                for _ in 0..5 {
                    let h = map.shoot(eye, rot, MUZZLE).hit.unwrap();
                    if offset.x.abs() < 0.5 && offset.y.abs() < 0.7 {
                        assert_eq!(h.name, "board", "{point}");
                        assert!(point.distance(h.point) < 0.002);
                    } else {
                        assert_ne!(h.name, "board", "{point}");
                    }
                }
            }
        }
    }
    #[test]
    fn moving_plate_and_hip_fire() {
        let map = Range::layout();

        let player = Player::default();
        for muzzle in [player.barrel(), MUZZLE] {
            for (x, d) in BOARDS {
                let target = vec3(x, 1.55, -d);
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (target - player.eye()).normalize());
                let hit = map.shoot(player.eye(), rot, muzzle).hit.unwrap();
                assert!(hit.point.distance(target) < 0.002, "{target} vs {hit:?}");
            }
            for dx in [-0.38, 0., 0.38] {
                let target = vec3(4. + dx, 1.45, -17.95);
                let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (target - player.eye()).normalize());
                let hit = map.shoot(player.eye(), rot, muzzle).hit.unwrap();
                assert_eq!(hit.name == "moving plate", dx == 0.);
            }
        }
    }
    #[test]
    fn a_level_shot_clears_a_ledge_just_below_the_sights_but_not_cover() {
        // A sill from 0.4 m to 1 m in front, its top `drop` below the eye,
        // and a wall 6 m out.
        let shoot = |p: &Player, drop: f32, cover: bool| {
            let eye = p.eye();
            let mut map = Range::layout();
            let ahead = |d: f32| eye + Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z * d;
            let top = eye.y - drop;
            map.block("sill", ahead(0.7).with_y(top - 0.5), vec3(3., 1., 0.6), 0);
            if cover {
                map.block("cover", ahead(6.), vec3(3., 3., 0.3), 0);
            }
            map.shoot(eye, p.rot(), p.barrel()).hit.map(|h| h.name)
        };
        for lean in [-1., 0., 1.] {
            let aimed = Player {
                ads: 1.,
                lean: lean * 0.3,
                ..default()
            };
            let sights = shoot(&aimed, 0.05, false);
            assert!(!matches!(sights, Some("sill")), "lean {lean}: {sights:?}");
            assert_eq!(shoot(&aimed, 0.05, true), Some("cover"), "lean {lean}");
            assert_eq!(shoot(&aimed, 0.01, false), Some("sill"), "lean {lean}");
        }
        // From the hip the rifle sits lower, but the lift still helps.
        let hip = Player::default();
        assert!(!matches!(shoot(&hip, 0.12, false), Some("sill")));
        assert_eq!(shoot(&hip, 0.12, true), Some("cover"));
        assert_eq!(shoot(&hip, 0.08, false), Some("sill"));
        // Crouched or prone, the geometry follows the eye.
        for height in [1.2, 0.5] {
            let low = Player {
                ads: 1.,
                height,
                ..default()
            };
            assert!(
                !matches!(shoot(&low, 0.05, false), Some("sill")),
                "{height}"
            );
        }
    }
    #[test]
    fn muzzle_and_cover() {
        let map = Range::layout();
        let s = map.shoot(vec3(8., 1.55, -3.), Quat::IDENTITY, MUZZLE);
        assert!(s.aim.z < -5.);
        assert_eq!(s.hit.unwrap().name, "wall");
        let s = map.shoot(vec3(8., 1.55, -3.7), Quat::IDENTITY, MUZZLE);
        assert_eq!(s.hit.unwrap().name, "wall");
        assert!(s.muzzle.distance(s.hit.unwrap().point) < 0.001);
        assert!((s.muzzle.y - 1.52).abs() < 0.001);
    }
    #[test]
    fn automatic_fire_stops_on_release_reload_and_empty() {
        let map = Range::layout();
        let mut p = Player::default();
        let dt = 1. / 64.;
        let shots: Vec<_> = (0..20)
            .filter(|_| p.tick(&map, true, false, dt).is_some())
            .collect();
        assert_eq!(shots, [0, 6, 12, 18]);
        for _ in 0..10 {
            assert!(p.tick(&map, false, false, dt).is_none());
        }
        assert!(p.tick(&map, true, true, dt).is_none());
        assert_eq!(p.ammo, 16);
        for _ in 0..95 {
            assert!(p.tick(&map, true, false, dt).is_none());
        }
        assert_eq!(p.ammo, 20);
        for _ in 0..150 {
            p.tick(&map, true, false, dt);
        }
        assert_eq!(p.ammo, 0);
        assert!(p.tick(&map, true, false, dt).is_none());
    }
    #[test]
    fn every_third_rifle_round_is_a_tracer_even_after_a_pause() {
        let map = Range::layout();
        let mut player = Player::default();
        let dt = 1. / 64.;
        let mut tracers = vec![];
        for tick in 0..96 {
            let fire = tick == 0 || tick == 16 || (32..=50).contains(&tick);
            if let Some(shot) = player.tick(&map, fire, false, dt) {
                tracers.push(shot.tracer);
            }
        }
        assert_eq!(tracers, [false, false, true, false, false, true]);
    }

    /// Angle, in milliradians, between each round of a held burst and the
    /// sight line the burst started from.
    fn burst_deviation(rifle: RifleVariant, rounds: usize) -> Vec<f32> {
        let map = Range::layout();
        let mut p = Player {
            ads: 1.,
            ..default()
        };
        p.select_rifle(rifle);
        let start = p.rot() * Vec3::NEG_Z;
        let mut deviation = vec![];
        while deviation.len() < rounds {
            if let Some(shot) = p.tick(&map, true, false, 1. / 64.) {
                let dir = (shot.aim - shot.eye).normalize();
                deviation.push(dir.angle_between(start) * 1000.);
            }
        }
        deviation
    }
    #[test]
    fn the_second_and_third_rounds_of_a_burst_stay_near_the_aim() {
        // Before #248 the M16 strayed 7.4 and 10.9 mrad on rounds two and
        // three, the M4 9.4 and 14.6; rounds five and six barely change.
        for (rifle, close, wide) in [
            (RifleVariant::Service, [6.2, 9.5], [17.5, 22.5]),
            (RifleVariant::Carbine, [7.9, 12.5], [23.5, 30.]),
        ] {
            let d = burst_deviation(rifle, 6);
            assert!(d[0] < 0.01, "{rifle:?} first round leaves the aim: {d:?}");
            assert!(d[1] < close[0] && d[2] < close[1], "{rifle:?}: {d:?}");
            assert!(d[1] > 3. && d[2] > d[1], "{rifle:?} keeps some kick: {d:?}");
            assert!(
                d[4] > wide[0] && d[5] > wide[1],
                "{rifle:?} sustained fire: {d:?}"
            );
        }
    }
    #[test]
    fn burst_climbs_and_only_transient_recoil_recovers() {
        let map = Range::layout();
        let dt = 1. / 64.;
        let settled = |rounds: usize, spacing: usize, calibration: bool| {
            let mut p = Player {
                calibration,
                ..default()
            };
            for i in 0..(rounds - 1) * spacing + 1 {
                let fire = i % spacing == 0;
                assert_eq!(p.tick(&map, fire, false, dt).is_some(), fire);
            }
            let peak = p.pitch + p.recoil;
            for _ in 0..64 {
                p.tick(&map, false, false, dt);
            }
            assert_eq!(p.burst, 0.);
            assert_eq!(p.recoil, 0.);
            if !calibration {
                assert!(peak > p.pitch);
            }
            p
        };
        let single = settled(1, 6, false);
        let short = settled(5, 6, false);
        let long = settled(20, 6, false);
        assert!(single.pitch > 0. && single.pitch < 0.003 && single.yaw != 0.);
        assert!(
            short.pitch < 0.023,
            "short burst should climb less than before"
        );
        assert!(
            long.pitch > 0.12,
            "sustained fire should still climb substantially"
        );
        assert!(short.pitch > 5. * single.pitch);
        assert!(long.pitch > 4. * short.pitch);
        assert!(settled(5, 32, false).pitch < short.pitch);
        assert_eq!(settled(20, 6, true).rot(), Quat::IDENTITY);
    }
    #[test]
    fn magazine_reload_recovery() {
        let map = Range::layout();
        let mut p = Player {
            calibration: false,
            ..default()
        };
        let dt = 1. / 64.;
        for _ in 0..20 {
            assert!(p.tick(&map, true, false, dt).is_some());
            for _ in 0..20 {
                p.tick(&map, false, false, dt);
            }
        }
        assert_eq!(p.recoil, 0.);
        assert!(p.tick(&map, true, false, dt).is_none());
        for i in 0..96 {
            assert!(p.tick(&map, true, i == 0, dt).is_none());
        }
        assert_eq!(p.ammo, 20);
    }
    #[test]
    fn gait_sway_is_speed_dependent_and_shared_with_rounds() {
        let mut p = Player {
            stride: 1.5,
            ..default()
        };
        assert_eq!(p.gait_sway(), Vec2::ZERO);
        p.speed = Vec3::NEG_Z * WALK_PACE;
        let walk = p.gait_sway().length();
        p.speed = Vec3::NEG_Z * SPRINT_PACE;
        assert!(p.gait_sway().length() > walk * 1.9);
        p.ads = 1.;
        assert!(p.gait_sway().length() < walk);
        let direction = p.rot() * Vec3::NEG_Z;
        let shot = p
            .tick(&Range::layout(), true, false, crate::net::DT)
            .unwrap();
        assert!(((shot.aim - shot.eye).normalize() - direction).length() < 0.0001);
        p.calibration = true;
        assert_eq!(p.gait_sway(), Vec2::ZERO);
    }

    #[test]
    fn jump_onto_high_bank_from_either_side() {
        let map = Range::layout();
        for side in [-1., 1.] {
            let mut p = Player {
                feet: vec3(11. + side * 7.8, 0., -30.5),
                ..default()
            };
            let dir = Vec2::X * -side;
            for expected in [0.54, 1.08, 1.55] {
                for _ in 0..30 {
                    p.walk(&map, dir, false, crate::net::DT);
                }
                p.try_jump(&map, dir);
                for _ in 0..45 {
                    p.walk(&map, Vec2::ZERO, false, crate::net::DT);
                }
                assert!(
                    p.feet.y >= expected - 0.03 && p.grounded(&map),
                    "{:?} expected {expected}",
                    p.feet
                );
            }
        }
    }

    #[test]
    fn embassy_planter_jump_from_standstill_and_approach() {
        let map = Level::Embassy.build();
        for (x, z) in [(-32., -56.)] {
            for (gap, speed) in [(0.26, 0.), (1., 3.8)] {
                let mut p = Player {
                    feet: vec3(x, 0.007, z + 1.2 + gap),
                    speed: Vec3::NEG_Z * speed,
                    ..default()
                };
                p.try_jump(&map, Vec2::NEG_Y);
                assert!(p.velocity > 4., "{:?}", p.feet);
                for _ in 0..48 {
                    p.walk(&map, Vec2::X, false, crate::net::DT);
                    if p.grounded(&map) {
                        break;
                    }
                }
                assert!(
                    (p.feet.y - 0.92).abs() < 0.01 && p.grounded(&map),
                    "{:?}",
                    p.feet
                );
                assert_eq!(p.feet.x, x);
            }
        }
        let mut p = Player::default();
        p.try_jump(&Range::layout(), Vec2::NEG_Y);
        assert_eq!(p.velocity, 3.4);
    }
    #[test]
    fn bank_and_doorway() {
        let map = Range::layout();
        let mut p = Player {
            feet: vec3(11., 0., -13.),
            ..default()
        };
        for _ in 0..390 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(
            p.feet.z < -32. && (p.feet.y - 1.62).abs() < 0.01,
            "{}",
            p.feet
        );
        for height in [1.05, 1.55] {
            let eye = vec3(11., height, -12.);
            let aim = vec3(11., 2.32, -34.);
            let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (aim - eye).normalize());
            assert_eq!(map.shoot(eye, rot, MUZZLE).hit.unwrap().name, "board");
        }
    }
    #[test]
    fn recoil_is_least_prone_and_most_on_the_run() {
        let map = Range::layout();
        let kick = |height: f32, jog: bool, pace: f32| {
            let mut p = Player {
                calibration: false,
                height,
                jog,
                speed: Vec3::Z * pace,
                ..default()
            };
            p.tick(&map, true, false, crate::net::DT).unwrap();
            (p.pitch, p.recoil)
        };
        let prone = kick(PRONE_HEIGHT, false, 0.);
        let kneel = kick(KNEEL_HEIGHT, false, 0.);
        let stand = kick(STAND_HEIGHT, false, 0.);
        let run = kick(STAND_HEIGHT, true, SPRINT_PACE);
        for (lower, higher) in [(prone, kneel), (kneel, stand), (stand, run)] {
            assert!(
                lower.0 < higher.0 && lower.1 < higher.1,
                "{lower:?} {higher:?}"
            );
        }
        assert_eq!(
            kick(STAND_HEIGHT, false, WALK_PACE),
            stand,
            "an ordinary run pace"
        );
    }
    #[test]
    fn firing_sways_least_prone_and_still_responds_in_every_stance() {
        let map = Range::layout();
        // The same rifle and five-shot sequence in each stance.
        let burst = |height: f32| {
            let mut p = Player {
                calibration: false,
                height,
                ..default()
            };
            let (mut drift, mut kick, mut shove, mut climb) = (0f32, 0f32, 0f32, 0f32);
            for _ in 0..5 {
                let (yaw, pitch) = (p.yaw, p.pitch);
                p.tick(&map, true, false, crate::net::DT).expect("a shot");
                drift += (p.yaw - yaw).abs();
                climb += p.pitch - pitch;
                kick = kick.max(p.kick.abs());
                shove = shove.max(p.weapon_offset().z);
                for _ in 0..12 {
                    p.tick(&map, false, false, crate::net::DT);
                }
            }
            (drift, kick, shove, climb)
        };
        let prone = burst(PRONE_HEIGHT);
        let kneel = burst(KNEEL_HEIGHT);
        let stand = burst(STAND_HEIGHT);
        for (lower, higher) in [(prone, kneel), (kneel, stand)] {
            assert!(
                lower.0 < higher.0 && lower.1 < higher.1 && lower.2 < higher.2,
                "{lower:?} {higher:?}"
            );
        }
        // Standing sways a little less than its recoil alone would give.
        let p = Player {
            height: STAND_HEIGHT,
            ..default()
        };
        assert_eq!(p.fire_sway(), STAND_FIRE_SWAY);
        const { assert!(STAND_FIRE_SWAY < 1.) };
        // Prone steadies the most, yet every stance still answers a shot.
        assert!(prone.1 < stand.1 * 0.25, "{prone:?} {stand:?}");
        for (drift, kick, shove, climb) in [prone, kneel, stand] {
            assert!(drift > 0. && kick > 0. && shove > 0. && climb > 0.);
        }
    }
    #[test]
    fn low_step_and_prone_clearance() {
        let mut map = Range::layout();
        map.block("threshold", vec3(0., 0.065, -1.5), vec3(2., 0.13, 0.54), 0);
        map.block("ceiling", vec3(0., 1., -4.), vec3(2., 0.2, 2.), 0);
        let mut p = Player::default();
        for _ in 0..45 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(p.feet.z < -2., "{:?}", p.feet);
        p.prone = true;
        for _ in 0..110 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(p.feet.z < -3.);
        p.prone = false;
        for _ in 0..40 {
            p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        }
        assert!(p.height < 0.9);
    }
    #[test]
    fn low_doorway_threshold_climbs_straight_angled_and_near_jamb_while_blocking_high_ledge_and_low_headroom()
     {
        let mut map = Range::layout();
        // Narrow stone doorway with 0.30 m raised passage floor and flanking door jambs.
        map.block("threshold", vec3(0., 0.15, -3.5), vec3(1.2, 0.30, 3.0), 0);
        map.block("wall", vec3(-1.1, 1.4, -2.1), vec3(1.0, 2.8, 0.4), 0);
        map.block("wall", vec3(1.1, 1.4, -2.1), vec3(1.0, 2.8, 0.4), 0);

        // 1. Straight on through the doorway without jumping.
        let mut p = Player::default();
        for _ in 0..60 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.z < -2.6 && p.feet.y >= 0.29,
            "straight entry failed: {:?}",
            p.feet
        );

        // 2. Angled approach near the right door jamb where there is room to pass.
        let mut angled = Player {
            feet: vec3(-0.2, 0., -0.8),
            ..default()
        };
        for _ in 0..60 {
            angled.walk(&map, vec2(0.32, -1.0).normalize(), false, crate::net::DT);
        }
        assert!(
            angled.feet.z < -2.5 && angled.feet.y >= 0.29,
            "angled near-jamb entry failed: {:?}",
            angled.feet
        );

        // 3. High ledge (0.55 m) still blocks walking without jumping.
        let mut high = Range::layout();
        high.block("wall", vec3(0., 0.275, -2.0), vec3(3.0, 0.55, 1.0), 0);
        let mut blocked = Player::default();
        for _ in 0..80 {
            blocked.walk(&high, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            blocked.feet.z > -1.55 && blocked.feet.y < 0.1,
            "high ledge should block walking: {:?}",
            blocked.feet
        );

        // 4. Low step with insufficient standing headroom (< 1.75 m above raised floor) still blocks.
        let mut low_lintel = Range::layout();
        low_lintel.block("threshold", vec3(0., 0.15, -3.5), vec3(2.0, 0.30, 3.0), 0);
        low_lintel.block("lintel", vec3(0., 2.0, -2.1), vec3(2.0, 0.4, 0.6), 0); // bottom at y=1.80 -> only 1.50m headroom above 0.30m floor
        let mut duck_needed = Player::default();
        for _ in 0..80 {
            duck_needed.walk(&low_lintel, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            duck_needed.feet.z > -2.05,
            "insufficient headroom should block standing step-up: {:?}",
            duck_needed.feet
        );
    }
    #[test]
    fn imported_trimesh_sloped_stone_apron_is_walkable_in_both_directions_while_wall_blocks() {
        let mut map = Range::layout();
        // Imported trimesh: flat courtyard grass (y=0, x in [-4, 0]),
        // 45° sloped stone apron (x in [0, 1.8], y rising 0 -> 1.8) with mixed winding,
        // and a vertical stone wall above it at x = 1.8 (y in [1.8, 5.0]).
        let verts = vec![
            // Flat grass floor (z in [-6, 6], x in [-4, 0])
            vec3(-4., 0., -6.),
            vec3(0., 0., -6.),
            vec3(0., 0., 6.),
            vec3(-4., 0., 6.),
            // Sloped 45° stone apron (x=0,y=0 -> x=1.8,y=1.8), z in [-6, 6]
            vec3(1.8, 1.8, -6.),
            vec3(1.8, 1.8, 6.),
            // Vertical wall above apron at x=1.8, y in [1.8, 5.0]
            vec3(1.8, 5.0, -6.),
            vec3(1.8, 5.0, 6.),
        ];
        // Intentionally mix triangle winding on the apron (one upward, one inverted)
        // to match imported GR1 trimeshes.
        let tris = vec![
            [0, 2, 1],
            [0, 3, 2],
            [1, 4, 2], // inverted winding on apron triangle 1
            [2, 5, 4], // upward winding on apron triangle 2
            [4, 5, 6],
            [5, 7, 6],
        ];
        map.5.collision_trimesh = Some(Collider::trimesh(verts, tris));

        // 1. Walk up from flat grass onto the 45° sloped stone apron without jumping.
        let mut p = Player {
            feet: vec3(-1.0, 0., 0.),
            ..default()
        };
        for _ in 0..80 {
            p.walk(&map, Vec2::X, false, crate::net::DT);
        }
        assert!(
            p.feet.x > 0.6 && p.feet.y > 0.5 && p.feet.x < 1.65,
            "expected player to climb apron and stop at vertical wall: {:?}",
            p.feet
        );

        // 2. Traverse along the incline in both +Z and -Z directions without snagging.
        let start_z = p.feet.z;
        for _ in 0..60 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.z < start_z - 1.5 && p.feet.y > 0.4,
            "expected smooth -Z traversal along sloped apron: {:?}",
            p.feet
        );
        let mid_z = p.feet.z;
        for _ in 0..60 {
            p.walk(&map, Vec2::Y, false, crate::net::DT);
        }
        assert!(
            p.feet.z > mid_z + 1.5 && p.feet.y > 0.4,
            "expected smooth +Z traversal along sloped apron: {:?}",
            p.feet
        );

        // 3. Descend back onto the flat grass without jumping or snagging.
        for _ in 0..80 {
            p.walk(&map, Vec2::NEG_X, false, crate::net::DT);
        }
        assert!(
            p.feet.x < -0.5 && p.feet.y.abs() < 0.05,
            "expected smooth descent back to grass: {:?}",
            p.feet
        );
    }
    #[test]
    fn peek_respects_cover_and_shifts_shot_origin() {
        let map = Range::layout();
        let mut p = Player::default();
        for _ in 0..32 {
            p.peek(&map, -1, 1. / 64.);
        }
        let shot = p.tick(&map, true, false, 1. / 64.).unwrap();
        assert_eq!(shot.eye.x, -0.42);
        assert!(shot.eye.y < 1.48);
        assert!(p.recoil > 0.);
        for _ in 0..32 {
            p.peek(&map, 0, 1. / 64.);
        }
        assert_eq!(p.lean, 0.);
        p.height = 0.55;
        for direction in [-1, 1] {
            for _ in 0..40 {
                p.peek(&map, direction, 1. / 64.);
            }
            assert_eq!(p.lean, direction as f32 * 0.21);
        }
        p.height = 1.25;
        p.feet = vec3(5.7, 0., -4.);
        p.peek(&map, 1, 0.2);
        assert!((5.89..5.91).contains(&p.eye().x));
    }
    #[test]
    fn peek_clears_doorway_without_moving_feet_or_losing_ads() {
        let map = Range::layout();
        for side in [-1, 1] {
            let feet = vec3(11. - side as f32 * 1.1, 0., -14.);
            let mut p = Player {
                feet,
                ads: 1.,
                ..default()
            };
            assert_eq!(map.ray(p.eye(), Vec3::NEG_Z, 2.).unwrap().name, "brick");
            for _ in 0..20 {
                p.peek(&map, side, 1. / 64.);
            }
            assert_eq!(p.feet, feet);
            assert!(map.ray(p.eye(), Vec3::NEG_Z, 2.).is_none());
            assert!((p.rot() * p.barrel()).x.abs() < 0.0001);
            assert!((p.rot() * Vec3::Y).x.abs() < 0.055);
            assert_ne!(
                map.shoot(p.eye(), p.rot(), p.barrel()).hit.map(|h| h.name),
                Some("brick")
            );
        }
    }
    #[test]
    fn upright_steady_paces_cover_ten_seconds_and_set_recoil() {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(120., 1., 120.), 0);
        for (jog, metres, kick) in [(false, 32.3, 1.), (true, 45., RUN_RECOIL)] {
            let mut p = Player { jog, ..default() };
            for _ in 0..64 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            let start = p.feet;
            for _ in 0..640 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            let distance = start.z - p.feet.z;
            assert!((distance - metres).abs() < 0.001, "jog={jog}: {distance} m");
            assert_eq!(p.stance_recoil(), kick);
        }
    }

    #[test]
    fn sprint_and_jump_spread_survives_aiming_until_landing() {
        let map = Range::layout();
        let mut p = Player {
            jog: true,
            ..default()
        };
        let still = p.hip_cone();
        p.speed = Vec3::NEG_Z * WALK_PACE;
        let walking = p.hip_cone();
        assert!(walking > still);
        p.speed = Vec3::NEG_Z * SPRINT_PACE;
        let running = p.hip_cone();
        assert!(running > 2. * still && running > walking);
        p.try_jump(&map, Vec2::NEG_Y);
        p.jog = false;
        assert!(p.hip_cone() > running);
        p.ads = 1.;
        p.calibration = true;
        let shot = p.tick(&map, true, false, 1. / 64.).unwrap();
        let angle = (shot.aim - shot.eye).angle_between(p.rot() * Vec3::NEG_Z);
        assert!(angle > 0.001 && angle <= p.hip_cone() + 1e-4);
        p.speed = Vec3::ZERO;
        assert!(p.hip_cone() > still);
        for _ in 0..64 {
            p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        }
        assert!(!p.jumped);
        assert_eq!(p.hip_cone(), 0.);
    }

    #[test]
    fn leg_wounds_reduce_walk_speed_even_with_sprint_held() {
        let map = Range::layout();
        for (legs, fraction) in [(1, 0.75), (2, 0.55), (3, 0.55)] {
            for jog in [false, true] {
                let mut p = Player { jog, ..default() };
                p.health.legs = legs;
                for _ in 0..24 {
                    p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                }
                assert!((p.speed.xz().length() - WALK_PACE * fraction).abs() < 0.001);
            }
        }
    }

    #[test]
    fn a_strafe_spreads_shots_as_much_as_a_walk_at_the_same_pace() {
        let map = Range::layout();
        let cone = |movement: Vec2, jog: bool| {
            let mut p = Player { jog, ..default() };
            for _ in 0..24 {
                p.walk(&map, movement, false, crate::net::DT);
            }
            (p.hip_cone(), p.movement_spread())
        };
        let (still, _) = cone(Vec2::ZERO, false);
        for jog in [false, true] {
            let (walk, _) = cone(vec2(0., 1.), jog);
            for side in [vec2(1., 0.), vec2(-1., 0.)] {
                let (strafe, spread) = cone(side, jog);
                assert!(spread > 0.01, "jog={jog} {side}: {spread}");
                assert!(strafe > still, "jog={jog} {side}: {strafe} vs {still}");
                assert!(
                    (strafe - walk).abs() < 1e-5,
                    "jog={jog} {side}: {strafe} vs {walk}"
                );
            }
        }
        // A sprint, forward only, still opens the cone furthest.
        let (sprint, _) = cone(vec2(0., -1.), true);
        let (strafe, _) = cone(vec2(1., 0.), true);
        assert!(sprint > strafe);
    }

    #[test]
    fn sprint_needs_the_forward_key() {
        let map = Range::layout();
        let pace = |movement: Vec2| {
            let mut p = Player {
                jog: true,
                ..default()
            };
            for _ in 0..24 {
                p.walk(&map, movement, false, crate::net::DT);
            }
            p.speed.xz().length()
        };
        let forward = pace(vec2(0., -1.));
        assert!((forward - SPRINT_PACE).abs() < 0.001, "{forward}");
        for other in [vec2(0., 1.), vec2(1., 0.), vec2(-1., 0.)] {
            let speed = pace(other);
            assert!((speed - WALK_PACE).abs() < 0.001, "{other} {speed}");
            assert!(speed < SPRINT_THRESHOLD);
        }
        // Forward with a strafe still sprints.
        assert!(pace(vec2(1., -1.)) > SPRINT_PACE);
    }
    #[test]
    fn a_shuffle_slows_walking_and_crouching_but_sprinting_overrides_it() {
        let map = Range::layout();
        let pace = |shuffle: bool, jog: bool, duck: bool| {
            let mut p = Player {
                shuffle,
                jog,
                ..default()
            };
            for _ in 0..48 {
                p.walk(&map, vec2(0., -1.), duck, crate::net::DT);
            }
            p.speed.xz().length()
        };
        let walk = pace(false, false, false);
        let shuffle = pace(true, false, false);
        assert!(
            (shuffle - walk * SHUFFLE_PACE).abs() < 0.001,
            "{walk} {shuffle}"
        );
        let crouch = pace(false, false, true);
        let crouched_shuffle = pace(true, false, true);
        assert!(
            (crouched_shuffle - crouch * SHUFFLE_PACE).abs() < 0.001,
            "{crouch} {crouched_shuffle}"
        );
        // Sprinting wins over the shuffle key.
        assert!((pace(true, true, false) - SPRINT_PACE).abs() < 0.001);
    }
    #[test]
    fn wading_through_shallow_water_halves_the_pace_and_dry_land_restores_it() {
        let mut file = maps::fixture(Level::Castle);
        let floor = |name: &str, x: f32| maps::SolidData {
            name: name.into(),
            pos: [x, -0.5, 0.],
            rot: [0., 0., 0., 1.],
            size: [20., 1., 40.],
            color: 0x445544,
            collision_only: false,
            material: None,
        };
        // A pool floor beside dry ground, both flush with y = 0.
        file.solids = vec![floor("water", 0.), floor("ground", 20.)];
        file.collision_mesh = None;
        file.terrain = None;
        file.scenery.clear();
        file.spawns = vec![
            maps::SpawnData {
                pos: [20., 0.],
                yaw: 0.
            };
            4
        ];
        let map = file.to_range(Level::Castle).expect("pool map validates");
        let pace = |x: f32, jog: bool| {
            let mut p = Player {
                feet: vec3(x, 0., 0.),
                jog,
                ..default()
            };
            for _ in 0..48 {
                p.walk(&map, vec2(0., -1.), false, crate::net::DT);
            }
            assert_eq!(
                map.ground_surface(p.feet),
                Some(if x < 10. { "water" } else { "ground" })
            );
            p.speed.xz().length()
        };
        for jog in [false, true] {
            let (wet, dry) = (pace(0., jog), pace(20., jog));
            assert!(
                (wet - dry * WADE_PACE).abs() < 0.001,
                "jog={jog}: {wet} vs {dry}"
            );
        }
    }
    #[test]
    fn peeking_slows_strafing_and_stops_sprinting() {
        let map = Range::layout();
        for side in [-1., 1.] {
            for jog in [false, true] {
                let mut p = Player {
                    lean: side * 0.42,
                    jog,
                    ..default()
                };
                for _ in 0..24 {
                    p.walk(&map, vec2(side, -1.), false, crate::net::DT);
                }
                assert!((p.speed.x - side * WALK_PACE * 0.6 * 0.3).abs() < 0.001);
                assert!((p.speed.z + WALK_PACE).abs() < 0.001);
            }
            let mut p = Player {
                lean: side * 0.42,
                ..default()
            };
            for _ in 0..24 {
                p.walk(&map, vec2(side, 0.), false, crate::net::DT);
            }
            assert!((p.speed.x - side * WALK_PACE * 0.3).abs() < 0.001);
        }
    }
    #[test]
    fn peek_shots_clear_both_edges_but_stop_on_solid_cover() {
        for side in [-1., 1.] {
            for lean in [0.21, 0.35, 0.42] {
                for ads in [0., 1.] {
                    let p = Player {
                        lean: lean * side,
                        ads,
                        ..default()
                    };
                    let eye = p.eye();
                    let mut map = Range::default();
                    map.block(
                        "wall",
                        eye + vec3(-side * 1.01, 0., -0.65),
                        vec3(2., 3., 0.4),
                        0,
                    );
                    map.block("target", eye + Vec3::NEG_Z * 10., Vec3::ONE, 0);
                    let hit = map.shoot(eye, p.rot(), p.barrel()).hit.unwrap();
                    assert_eq!(hit.name, "target");
                    assert!((hit.point - eye).xy().length() < 0.001);
                    map.block("cover", eye + Vec3::NEG_Z * 0.4, Vec3::ONE * 0.3, 0);
                    assert_eq!(
                        map.shoot(eye, p.rot(), p.barrel()).hit.unwrap().name,
                        "cover"
                    );
                }
            }
        }
    }
    #[test]
    fn airborne_momentum_survives_turning_braking_and_strafing() {
        let map = Range::layout();
        let dt = 1. / 64.;
        for movement in [Vec2::ZERO, Vec2::NEG_Y, Vec2::new(1., -1.)] {
            let mut p = Player::default();
            for _ in 0..15 {
                p.walk(&map, movement, false, dt);
            }
            let takeoff = p.speed;
            p.try_jump(&map, Vec2::ZERO);
            assert!(p.velocity > 0.);
            for tick in 0..60 {
                p.yaw += 0.1;
                p.jog = true;
                let input = [Vec2::X, Vec2::Y, Vec2::ZERO][tick % 3];
                p.walk(&map, input, false, dt);
                if p.grounded(&map) {
                    // The landing absorbs part of the carried speed.
                    assert_eq!(p.speed, takeoff * LANDING_CARRY);
                    break;
                }
                assert_eq!(p.speed, takeoff);
            }
            assert!(p.grounded(&map));
            p.walk(&map, Vec2::NEG_X, false, dt);
            assert_ne!(p.speed, takeoff);
        }
        // Zero vertical speed at the apex or after hitting a ceiling isn't ground contact.
        let mut p = Player {
            feet: Vec3::Y,
            ..default()
        };
        p.walk(&map, Vec2::X, false, dt);
        assert_eq!(p.speed, Vec3::ZERO);
    }
    #[test]
    fn landing_thresholds_and_single_impact() {
        let map = Range::layout();
        // No harm below 3 m (#518); 8 m kills.
        for (height, hp) in [(2., 100), (2.99, 100), (3., 88), (7.99, 1), (8., 0)] {
            let mut p = Player::default();
            p.feet.y = height;
            for _ in 0..100 {
                p.walk(&map, Vec2::ZERO, false, crate::net::DT);
            }
            assert_eq!(p.health.hp, hp, "{height} {:?}", p.feet);
            assert_eq!(p.health.legs, u8::from(hp < 100));
        }
    }
    #[test]
    fn embassy_distillery_stair_leads_to_the_loading_gate() {
        let map = Level::Embassy.build();
        // From just inside the hall's doors, up the flight along the wall.
        let mut p = Player {
            feet: vec3(-24.1, 0.02, -27.85),
            ..default()
        };
        for _ in 0..400 {
            if p.feet.z > -37. {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
        }
        assert!(p.grounded(&map), "{:?}", p.feet);
        assert!((p.feet.y - 4.18).abs() < 0.02, "{:?}", p.feet);
        assert!((p.feet.z + 37.).abs() < 0.3, "{:?}", p.feet);
        assert_eq!(p.health.hp, 100);
        // The platform lifts a player at the gate well clear of the sill:
        // only their legs are behind the brick.
        let out = |y: f32| map.ray(vec3(-24.1, p.feet.y + y, -37.), Vec3::X, 5.);
        assert!(out(1.6).is_none(), "{:?}", out(1.6));
        assert!(out(0.8).is_none(), "{:?}", out(0.8));
        assert_eq!(out(0.5).unwrap().name, "brick");
        // The rail keeps them on the gantry.
        for _ in 0..200 {
            p.walk(&map, Vec2::NEG_X, false, crate::net::DT);
        }
        assert!((p.feet.y - 4.18).abs() < 0.02, "{:?}", p.feet);
        // And the way on along the wall leads into the store loft.
        p.feet = vec3(-24.1, 4.18, -38.);
        for _ in 0..200 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!((p.feet.y - 4.18).abs() < 0.02, "{:?}", p.feet);
        assert!(p.feet.z < -46., "{:?}", p.feet);
    }

    /// The benches before the wall are walked up like steps: the seat, then
    /// the back rest, from where a player looks over the fence.
    #[test]
    fn embassy_benches_are_climbed_to_look_over_the_fence() {
        let map = Level::Embassy.build();
        for x in [-2., 16.] {
            let mut p = Player {
                feet: vec3(x, 0.008, -8.2),
                ..default()
            };
            let (mut seat, mut back) = (false, false);
            for _ in 0..200 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                seat |= (p.feet.y - 0.3495).abs() < 0.02;
                back |= (p.feet.y - 0.8195).abs() < 0.03;
            }
            assert!(seat && back, "{:?}", p.feet);
            // The fence holds.
            assert!((0.78..1.2).contains(&p.feet.y), "{:?}", p.feet);
            assert!(p.feet.z > -10., "{:?}", p.feet);
            assert!(p.grounded(&map), "{:?}", p.feet);
            let over = map.ray(p.eye(), Vec3::NEG_Z, 3.);
            assert!(over.is_none(), "{over:?}");
        }
    }

    #[test]
    fn embassy_stairs_safe_gallery_fall_injures() {
        let map = Level::Embassy.build();
        // The fall starts past the railing, which holds anyone who walks.
        for (x, z, injured) in [(-4.53, -27., false), (12., -26., true)] {
            let mut p = Player {
                feet: vec3(x, 3.4, z),
                ..default()
            };
            for _ in 0..200 {
                if !injured {
                    p.yaw = embassy_stair_yaw(p.feet, 3.9, false);
                }
                let ahead = if injured { Vec2::Y } else { Vec2::NEG_Y };
                p.walk(&map, ahead, false, crate::net::DT);
            }
            assert!(p.feet.y < 0.1, "{:?}", p.feet);
            assert_eq!(p.health.legs, u8::from(injured), "{:?}", p.feet);
            assert!(p.health.hp > 0);
        }
    }
    #[test]
    fn jump_requires_standing_and_landing() {
        let map = Range::layout();
        let mut p = Player {
            height: 1.25,
            ..default()
        };
        p.try_jump(&map, Vec2::ZERO);
        assert_eq!(p.velocity, 0.);
        p.height = 1.75;
        p.try_jump(&map, Vec2::ZERO);
        for _ in 0..20 {
            p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        }
        assert!(p.feet.y > 0.5);
        let speed = p.velocity;
        p.try_jump(&map, Vec2::ZERO);
        assert_eq!(speed, p.velocity);
        for _ in 0..35 {
            p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        }
        assert!(p.feet.y.abs() < 0.01);
        assert_eq!(p.health.hp, 100);
        // Balance returns before the next takeoff, even after a jump in place.
        assert!(p.recovery > 0.);
        p.try_jump(&map, Vec2::ZERO);
        assert_eq!(p.velocity, 0.);
        while p.recovery > 0. {
            p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        }
        p.try_jump(&map, Vec2::ZERO);
        assert!(p.velocity > 0.);
    }
    #[test]
    fn chained_jumps_cover_less_ground_than_sprinting() {
        let map = Range::layout();
        let dt = crate::net::DT;
        let run = |hop: bool, ticks: usize| {
            // An open lane on the Range, clear of the firing line.
            let mut p = Player {
                jog: true,
                feet: vec3(-5., 0., 0.),
                ..default()
            };
            for _ in 0..64 {
                p.walk(&map, Vec2::NEG_Y, false, dt);
            }
            let start = p.feet;
            let mut jumps = 0;
            for _ in 0..ticks {
                if hop && p.velocity == 0. {
                    let before = p.jumped;
                    p.try_jump(&map, Vec2::NEG_Y);
                    jumps += usize::from(!before && p.jumped);
                }
                p.walk(&map, Vec2::NEG_Y, false, dt);
            }
            ((p.feet - start).xz().length(), jumps, p)
        };
        // Three seconds of holding jump while sprinting.
        let (sprint, _, _) = run(false, 192);
        let (hops, jumps, _) = run(true, 192);
        assert!(jumps >= 2, "{jumps}");
        assert!(hops < 0.7 * sprint, "hops {hops} sprint {sprint}");
        // The first jump still carries full sprint speed until it lands.
        let (first, _, p) = run(true, 40);
        assert!(p.velocity != 0. && p.recovery == 0.);
        assert!((first - 40. * dt * SPRINT_PACE).abs() < 0.05, "{first}");
    }
    #[test]
    fn walking_down_stairs_needs_no_recovery() {
        let map = Level::Embassy.build();
        let mut p = Player {
            feet: vec3(-4.53, 3.4, -27.),
            ..default()
        };
        for _ in 0..200 {
            p.yaw = embassy_stair_yaw(p.feet, 3.9, false);
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            assert_eq!(p.recovery, 0.);
        }
        assert!(p.feet.y < 0.1, "{:?}", p.feet);
    }
    #[test]
    fn strafing_keeps_forward_speed() {
        let map = Range::layout();
        for side in [-1., 1.] {
            let mut p = Player::default();
            for _ in 0..32 {
                p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
            }
            for _ in 0..32 {
                p.walk(&map, vec2(side, -1.), false, 1. / 64.);
                assert!((p.speed.z + WALK_PACE).abs() < 0.001);
            }
            assert!((p.speed.x - side * WALK_PACE * 0.6).abs() < 0.001);
        }
    }
    #[test]
    fn unstick_frees_players_trapped_inside_props() {
        // A capsule biased to one side of a wall must escape through the
        // nearest face in a single walk tick without crossing the wall.
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("wall", vec3(0., 1.6, 0.), vec3(0.4, 3.2, 4.), 0);
        for (start, side) in [
            (vec3(0.1, 0., 0.), 1.),
            (vec3(-0.1, 0., 0.5), -1.),
            (vec3(0.08, 0., -0.5), 1.),
        ] {
            let mut p = Player {
                feet: start,
                ..default()
            };
            assert!(map.overlaps(p.feet + Vec3::Y * 0.015, p.height));
            p.walk(&map, Vec2::ZERO, false, crate::net::DT);
            assert!(
                !map.overlaps(p.feet + Vec3::Y * 0.015, p.height),
                "still trapped at {:?} from {start:?}",
                p.feet
            );
            assert!(
                p.feet.x * side > 0.2 && p.feet.x * side < 0.5 + 0.03,
                "pushed wrong way from {start:?} to {:?}",
                p.feet
            );
            assert!((p.feet.z - start.z).abs() < 0.001);
        }
        // Not trapped: unstick alone must leave feet untouched.
        let mut p = Player {
            feet: vec3(2., 0., 0.),
            ..default()
        };
        p.unstick(&map);
        assert_eq!(p.feet, vec3(2., 0., 0.));
    }

    #[test]
    fn walkable_rotated_ramp_ascent_descent_without_jitter_and_shot_impacts() {
        let mut map = Range {
            3: Level::Embassy,
            ..Range::default()
        };
        map.block("ground", vec3(0., -0.25, 0.), vec3(40., 0.5, 40.), 0x5c6b4d);
        // Original 25° rotated ramp rising along -Z (from z = -2 to z = -10).
        let angle = 25_f32.to_radians();
        let rot = Quat::from_rotation_x(angle);
        let size = vec3(4., 0.4, 8.);
        // Place top surface flush with y = 0 at z = -2.
        let center = vec3(
            0.,
            4. * angle.sin() - 0.2 * angle.cos(),
            -2. - 4. * angle.cos(),
        );
        map.0.push(Solid {
            name: "stone",
            material: material::Material::named("stone"),
            pose: Transform::from_translation(center).with_rotation(rot),
            size,
            color: 0xa99a7b,
            collision_only: false,
            disabled: false,
            collider: Collider::cuboid(size.x, size.y, size.z),
        });

        let mut p = Player {
            feet: vec3(0., 0., -0.5),
            ..default()
        };
        // Ascend the 25° ramp.
        for _ in 0..140 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.y > 1.8 && p.grounded(&map),
            "expected smooth ramp ascent, ended at {:?}",
            p.feet
        );
        let peak_y = p.feet.y;

        // Descend the ramp: must remain grounded on every tick without micro-bouncing.
        let mut prev_y = p.feet.y;
        for tick in 0..90 {
            p.walk(&map, Vec2::Y, false, crate::net::DT);
            assert!(
                p.grounded(&map),
                "lost ground contact while descending ramp on tick {tick} at {:?}",
                p.feet
            );
            if p.speed.z > 0.05 {
                assert!(
                    p.feet.y <= prev_y + 1e-4,
                    "upward bounce/jitter on descent tick {tick}: {prev_y} -> {}",
                    p.feet.y
                );
            }
            prev_y = p.feet.y;
        }
        assert!(p.feet.y < peak_y - 1.0, "expected substantial descent");

        // Bullet raycast hits the exact tilted ramp surface with matching normal.
        let shot = map.shoot(vec3(0., 3.0, -5.), Quat::from_rotation_x(-1.2), MUZZLE);
        let hit = shot.hit.expect("shot must hit rotated ramp");
        assert_eq!(hit.name, "stone");
        assert!(
            (hit.normal.y - angle.cos()).abs() < 0.02,
            "expected ramp normal.y ≈ {}, got {:?}",
            angle.cos(),
            hit.normal
        );
    }

    #[test]
    fn steep_rotated_ramp_blocks_ascent() {
        let mut map = Range {
            3: Level::Embassy,
            ..Range::default()
        };
        map.block("ground", vec3(0., -0.25, 0.), vec3(40., 0.5, 40.), 0x5c6b4d);
        // Original 55° steep slope (normal.y ≈ 0.57 < 0.75 walkable threshold).
        let angle = 55_f32.to_radians();
        let rot = Quat::from_rotation_x(angle);
        let size = vec3(4., 0.4, 6.);
        let center = vec3(
            0.,
            3. * angle.sin() - 0.2 * angle.cos(),
            -2. - 3. * angle.cos(),
        );
        map.0.push(Solid {
            name: "stone",
            material: material::Material::named("stone"),
            pose: Transform::from_translation(center).with_rotation(rot),
            size,
            color: 0xa99a7b,
            collision_only: false,
            disabled: false,
            collider: Collider::cuboid(size.x, size.y, size.z),
        });

        let mut p = Player {
            feet: vec3(0., 0., -0.5),
            ..default()
        };
        for _ in 0..120 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.y < 0.5,
            "55-degree slope should block ascent, reached {:?}",
            p.feet
        );
    }

    #[test]
    fn sloping_terrain_heightfield_ascent_descent_spawn_clearance_and_shots() {
        // Original smooth 14° hillside TerrainMesh (rises from y = 0 at z = 0 to y = 3 at z = -12).
        let cols = 7;
        let rows = 7;
        let mut heights = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            let z = -16.0 + r as f32 * 4.0;
            let y = ((-z).clamp(0., 12.) / 12.0) * 3.0;
            for _ in 0..cols {
                heights.push(y);
            }
        }
        let terrain = maps::TerrainMesh {
            origin: [-12., -16.],
            cell_size: 4.0,
            cols,
            rows,
            heights,
            texture: maps::Texture::Soil,
            color: 0xffffff,
            uv_scale: 6.0,
            wear: Vec::new(),
        };
        let mut map = Range {
            3: Level::Embassy,
            ..Range::default()
        };
        map.5.terrain = Some(terrain.clone());

        // Spawn elevation & clearance match exact terrain triangle height.
        let h_mid = map.surface_height(0., -6.).expect("terrain surface height");
        assert!(
            (h_mid - 1.5).abs() < 1e-4,
            "expected y=1.5 at z=-6, got {h_mid}"
        );
        assert!(!map.overlaps(vec3(0., h_mid + 0.015, -6.), 1.75));
        assert!(map.overlaps(vec3(0., h_mid - 0.5, -6.), 1.75));

        // Walk UP the hillside.
        let mut p = Player {
            feet: vec3(0., 0., 2.0),
            ..default()
        };
        for _ in 0..236 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
        }
        assert!(
            p.feet.y > 2.2 && p.grounded(&map),
            "expected terrain ascent, ended at {:?}",
            p.feet
        );
        let peak_y = p.feet.y;

        // Walk DOWN the hillside without losing ground contact or jittering.
        let mut prev_y = p.feet.y;
        for tick in 0..118 {
            p.walk(&map, Vec2::Y, false, crate::net::DT);
            assert!(
                p.grounded(&map),
                "lost ground on terrain descent tick {tick} at {:?}",
                p.feet
            );
            if p.speed.z > 0.05 {
                assert!(p.feet.y <= prev_y + 1e-4);
            }
            prev_y = p.feet.y;
        }
        assert!(p.feet.y < peak_y - 1.0);

        // Bullet raycast hits exact sloped terrain triangle with tilted normal.
        let hit = map
            .ray(vec3(0., 4.0, -6.), Vec3::NEG_Y, 10.)
            .expect("raycast hits terrain");
        assert_eq!(hit.name, "ground");
        assert!((hit.point.y - 1.5).abs() < 1e-4);
        assert!(hit.normal.y > 0.95 && hit.normal.z > 0.2);
    }

    #[test]
    fn unstick_does_not_teleport_through_walls() {
        // A player standing flush against a wall is not trapped — unstick
        // must be a no-op and walk must still refuse to cross the wall.
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("wall", vec3(0., 1.6, 0.), vec3(0.4, 3.2, 4.), 0);
        let mut p = Player {
            feet: vec3(-0.46, 0., 0.),
            ..default()
        };
        let before = p.feet;
        p.unstick(&map);
        assert_eq!(p.feet, before, "unstick nudged a non-trapped player");
        for _ in 0..40 {
            p.walk(&map, Vec2::X, false, crate::net::DT);
        }
        assert!(p.feet.x < -0.2, "walked through the wall to {:?}", p.feet);
    }

    #[test]
    fn unstick_resolves_embassy_wall_entrapment() {
        // Drop a player straddling an Embassy facade wall and confirm
        // walking a few ticks lifts them out without crossing to the
        // other side.
        let map = Level::Embassy.build();
        let mut p = Player {
            feet: vec3(-2.0, 0., -17.95),
            ..default()
        };
        assert!(map.overlaps(p.feet + Vec3::Y * 0.015, p.height));
        for _ in 0..8 {
            p.walk(&map, Vec2::ZERO, false, crate::net::DT);
        }
        assert!(
            !map.overlaps(p.feet + Vec3::Y * 0.015, p.height),
            "stuck at {:?}",
            p.feet
        );
    }

    #[test]
    fn can_walk_off_a_prop_when_only_the_capsule_rim_is_supported() {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(10., 1., 10.), 0);
        map.block("box", vec3(0., 0.5, 0.), vec3(2., 1., 2.), 0);
        let mut p = Player {
            feet: vec3(1.1, 1.1, 0.),
            ..default()
        };
        for _ in 0..24 {
            p.walk(&map, Vec2::ZERO, false, crate::net::DT);
        }
        assert!(p.feet.y > 0.8);
        for _ in 0..64 {
            p.walk(&map, Vec2::X, false, crate::net::DT);
        }
        assert!(p.feet.x > 1.3 && p.feet.y < 0.01, "{:?}", p.feet);
    }
    #[test]
    fn movement() {
        let map = Range::layout();
        let mut p = Player::default();
        for _ in 0..64 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!((-3.23..-3.0).contains(&p.feet.z));
        p.jog = true;
        for _ in 0..16 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert_eq!(p.speed.z, -SPRINT_PACE);
        p.jog = false;
        p.feet = vec3(8., 0., 0.);
        for _ in 0..128 {
            p.walk(&map, Vec2::NEG_Y, false, 1. / 64.);
        }
        assert!(p.feet.z > -3.6);
        p.height = 1.25;
        p.feet = vec3(15., 0., -15.);
        p.walk(&map, Vec2::ZERO, false, 1. / 64.);
        assert!(p.height < 1.35);
    }
}

#[cfg(test)]
mod level_tests {
    use super::*;
    #[test]
    fn walk_in_concealment_leaves_room_and_has_solid_tree_cover() {
        let map = Range::layout();
        for (x, z) in HIDEOUTS {
            let at = vec3(x, 0.02, z);
            assert!(!map.overlaps(at, 1.75), "{at}");
            let toward = vec3(x.signum() * 1.48, 0., -0.65);
            assert_eq!(
                map.ray(at + Vec3::Y, toward.normalize(), 1.8).unwrap().name,
                "trunk"
            );
        }
    }

    #[test]
    fn compound_fence_frame_is_timber_with_gaps() {
        // The wall-top posts and rails are wood (#185); rounds can pierce them.
        // Posts stand 0.6 m apart (#772), one at x = -5 and the next at -5.6.
        let map = Level::Embassy.build();
        for (x, y) in [(-5., 1.58), (-5.3, 1.98)] {
            let hit = map.ray(vec3(x, y, -9.), Vec3::NEG_Z, 2.).unwrap();
            assert_eq!(hit.name, "wood");
            assert!((hit.point.z + 10.).abs() <= 0.05);
        }
        assert!(map.ray(vec3(-5.3, 1.58, -9.), Vec3::NEG_Z, 2.).is_none());
    }

    /// The crossings lie in line with the streets on either side of the
    /// Embassy; the west one leads through Luigi's hedge to his counter.
    #[test]
    fn embassy_crossing_leads_from_the_west_alley_into_luigis() {
        let map = Level::Embassy.build();
        for x in [-18.7, -18.1, -17.5] {
            for way in [1., -1.] {
                let (from, to) = if way > 0. { (-12., 11.) } else { (11., -12.) };
                let mut p = Player {
                    feet: vec3(x, 0.03, from),
                    ..default()
                };
                for _ in 0..1500 {
                    p.walk(&map, Vec2::new(0., way), false, crate::net::DT);
                    if (p.feet.z - to) * way > 0. {
                        break;
                    }
                }
                assert!((p.feet.z - to) * way > 0., "{x} {way}: {:?}", p.feet);
            }
        }
        // The old hole is road again.
        let hit = map.ray(vec3(-21., 1., 3.4), Vec3::NEG_Y, 3.).unwrap();
        assert!((hit.point.y + 0.093).abs() < 0.002, "{}", hit.point);
        let stripes = |x: f32| {
            map.5
                .decorations
                .iter()
                .filter(|d| (d.pos[0] - x).abs() < 0.01 && d.size == [2.65, 0.005, 0.38])
                .count()
        };
        assert_eq!(
            [-25.6, -18.1, -0.2, 7., 32.1, 39.5].map(stripes),
            [0, 12, 0, 12, 12, 0]
        );
    }

    /// The square's brick floor reaches the school and the bank, and its
    /// corner towards the garden is cut at 45 degrees.
    #[test]
    fn embassy_square_is_brick_up_to_the_school_and_the_bank() {
        let map = Level::Embassy.build();
        let at = |x: f32, z: f32| {
            map.ray(vec3(x, 0.3, z), Vec3::NEG_Y, 1.)
                .unwrap()
                .name
                .to_string()
        };
        for (x, z) in [
            (28., -50.),
            (30.5, -46.9),
            (33.5, -43.9),
            (36., -42.6),
            (41.5, -43.4),
            (48., -42.6),
            (50.5, -50.),
            (47.5, -40.),
            (50.5, -30.),
            (48., -10.5),
        ] {
            assert_eq!(at(x, z), "brick", "{x} {z}");
        }
        for (x, z) in [(28., -47.5), (30., -45.), (33., -42.)] {
            assert_eq!(at(x, z), "ground", "{x} {z}");
        }
        // The sill of the school's passage stands 1 cm above the bricks.
        let top = |x: f32| {
            map.ray(vec3(x, 0.3, -24.), Vec3::NEG_Y, 1.)
                .unwrap()
                .point
                .y
        };
        assert!((top(46.96) - top(47.5) - 0.01).abs() < 0.001);
        // Main Street is open to the boulevard, but players stop where the wall stood.
        let mut p = Player {
            feet: vec3(-45., 0.05, 0.),
            ..default()
        };
        for _ in 0..600 {
            p.walk(&map, Vec2::NEG_X, false, crate::net::DT);
        }
        assert!((-51.5..-50.8).contains(&p.feet.x), "{}", p.feet);
        // Rounds fly over the crowd barriers, beside the marathon notice.
        assert!(map.ray(vec3(-45., 1.5, 4.), Vec3::NEG_X, 20.).is_none());
    }

    /// The school's pavement runs into the tunnel in one piece.
    #[test]
    fn embassy_pavement_runs_from_the_school_into_the_tunnel() {
        let map = Level::Embassy.build();
        for (x, z, y) in [
            (43., -5.6, 0.012),
            (46., -4.8, 0.012),
            (49., -3.8, 0.012),
            (49.5, -8., 0.009),
            (50., -4., -0.053),
        ] {
            let hit = map.ray(vec3(x, 1., z), Vec3::NEG_Y, 2.).unwrap();
            assert!((hit.point.y - y).abs() < 0.006, "{x} {z}: {}", hit.point);
        }
        let mut p = Player {
            feet: vec3(43., 0.05, -7.),
            ..default()
        };
        for goal in [
            vec2(49., -4.8),
            vec2(52., -4.),
            vec2(47., -2.),
            vec2(46., -7.),
        ] {
            for _ in 0..900 {
                let to = goal - p.feet.xz();
                if to.length() < 0.2 {
                    break;
                }
                p.walk(&map, to.normalize(), false, crate::net::DT);
            }
            assert!((goal - p.feet.xz()).length() < 0.2, "{goal}: {:?}", p.feet);
        }
    }

    /// The firehouse yard's dropped kerb: flush with the pavement behind,
    /// just above the road in front, and walked over at any point.
    #[test]
    fn embassy_dropped_kerb_slopes_from_the_pavement_to_the_road() {
        let map = Level::Embassy.build();
        let near = |x: f32| 6.585 + (x - 41.5) * (4.27 - 6.585) / (49.47 - 41.5);
        let height = |x: f32, z: f32| map.ray(vec3(x, 1., z), Vec3::NEG_Y, 2.).unwrap().point.y;
        for i in 0..9 {
            let x = 44. + i as f32 * 0.5;
            for (back, y) in [
                (0.38, 0.021),
                (0.09, -0.021),
                (-0.07, -0.058),
                (-0.2, -0.093),
            ] {
                let found = height(x, near(x) + back);
                assert!((found - y).abs() < 0.006, "{x} {back}: {found}");
            }
        }
        for x in [41.54, 42.8, 44., 46., 48., 49.] {
            assert!(
                height(x, near(x) + 1.) > 0.009,
                "a gap in the pavement at {x}"
            );
            for way in [1., -1.] {
                let mut p = Player {
                    feet: vec3(x, 0.05, near(x) - way),
                    ..default()
                };
                for _ in 0..180 {
                    p.walk(&map, Vec2::new(0., way), false, crate::net::DT);
                }
                assert!((p.feet.z - near(x)) * way > 0.8, "{x} {way}: {:?}", p.feet);
            }
        }
    }

    #[test]
    fn embassy_stoop_rails_and_garage_barriers_stop_players() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let map = Level::Embassy.build();
        let walk = |feet: Vec3, yaw: f32| {
            let mut p = Player {
                feet,
                yaw,
                ..default()
            };
            for _ in 0..250 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            p.feet
        };
        // Into both rails of West Road's high stoop, from either side of it.
        for x in [-45.4, -44.9, -44.4] {
            let north = walk(vec3(x, 0.03, -29.4), 0.);
            assert!(north.z > -30.58, "through the north rail: {north}");
            let south = walk(vec3(x, 0.03, -33.3), PI);
            assert!(south.z < -32.12, "through the south rail: {south}");
        }
        // Up the steps between them, to the door.
        let door = walk(vec3(-43., 0.03, -31.35), FRAC_PI_2);
        assert!(door.y > 0.8 && door.x < -45., "stuck on the steps: {door}");
        // Bullets pass between the bars.
        let shot = map.ray(vec3(-45.05, 1.3, -29.4), Vec3::NEG_Z, 3.5);
        assert!(shot.is_none(), "{shot:?}");
        // Both lanes of the garage end at the barriers.
        for x in [-41.4, -37.6] {
            let gate = walk(vec3(x, -0.05, -61.), 0.);
            assert!((-64.8..-63.8).contains(&gate.z), "garage lane: {gate}");
        }
    }

    #[test]
    fn embassy_avenue_curb_is_walkable_from_the_road() {
        let map = Level::Embassy.build();
        let mut player = Player {
            feet: vec3(8.15, -0.093, -5.3),
            ..default()
        };
        let mut highest = player.feet.y;
        for _ in 0..110 {
            player.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            highest = highest.max(player.feet.y);
        }
        // The road lies 0.1 m below the pavement, which is flush with the rest.
        assert!((0.01..0.03).contains(&highest), "curb height {highest}");
        assert!(player.feet.z < -10.5, "gate approach blocked");
    }

    #[test]
    fn embassy_spawns_are_clear_and_screened() {
        let map = Level::Embassy.build();
        for i in 0..4 {
            let mut p = Level::Embassy.spawn(i);
            for _ in 0..5 {
                p.walk(&map, Vec2::ZERO, false, crate::net::DT);
            }
            assert!(
                !map.overlaps(p.feet + Vec3::Y * 0.015, p.height),
                "spawn {i} {:?}",
                p.feet
            );
            for j in i + 1..4 {
                let delta = Level::Embassy.spawn(j).eye() - p.eye();
                assert!(
                    map.ray(p.eye(), delta.normalize(), delta.length())
                        .is_some(),
                    "line of sight {i} to {j}"
                );
            }
        }
    }

    #[test]
    fn embassy_outer_streets_connect_to_both_alleys() {
        let map = Level::Embassy.build();
        for (side, z) in [(-1_f32, -25.), (1., -24.08)] {
            let mut p = Player {
                feet: vec3(side * 46., 0., z),
                ..default()
            };
            for _ in 0..496 {
                p.walk(&map, Vec2::X * -side, false, crate::net::DT);
            }
            assert!(p.feet.x.abs() < 22.5, "passage blocked at {:?}", p.feet);
        }
    }

    #[test]
    fn embassy_flanks_and_gallery_are_walkable() {
        let map = Level::Embassy.build();
        for (side, z) in [(-1_f32, -27.5), (1., -23.8)] {
            let mut p = Player {
                feet: vec3(7. + side * 22., 0., z),
                ..default()
            };
            for _ in 0..236 {
                p.walk(&map, Vec2::X * -side, false, crate::net::DT);
            }
            assert!(
                (p.feet.x - 7.).abs() < 11.5,
                "side entrance blocked at {:?}",
                p.feet
            );
        }
        for (x, z, steps, end, y) in [(-15., -2., 965, -46., 0.), (29., -2., 965, -46., 0.)] {
            let mut p = Player {
                feet: vec3(x, 0., z),
                ..default()
            };
            for _ in 0..steps {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(
                p.feet.z < end && p.feet.y >= y - 0.01,
                "blocked at {:?}",
                p.feet
            );
        }
    }

    /// The staircase carries players up its whole width, and its handrails
    /// keep them from walking off the sides.
    #[test]
    fn embassy_staircase_climbs_along_the_curve_and_its_rails_hold() {
        let map = Level::Embassy.build();
        for radius in [3.35, 3.9, 4.45] {
            let mut p = Player {
                feet: vec3(1.07, 0., -26.1 + radius),
                ..default()
            };
            for _ in 0..260 {
                p.yaw = embassy_stair_yaw(p.feet, radius, true);
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(
                p.feet.z < -27. && p.feet.y > 3.38,
                "blocked at {:?} on radius {radius}",
                p.feet
            );
        }
        // Half way up, heading straight for either rail.
        for yaw in [135_f32, -45.] {
            let half = std::f32::consts::FRAC_PI_4;
            let mut p = Player {
                feet: vec3(-0.63 - 3.9 * half.sin(), 1.75, -26.1 + 3.9 * half.cos()),
                yaw: yaw.to_radians(),
                ..default()
            };
            for _ in 0..90 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(p.feet.y > 1., "over the rail at {:?}, yaw {yaw}", p.feet);
        }
    }

    /// The distillery's stone gateway leaves its passage free from side to side.
    #[test]
    fn embassy_distillery_passage_is_open_under_its_arches() {
        let map = Level::Embassy.build();
        for z in [-26.6, -25., -23.4] {
            let mut p = Player {
                feet: vec3(-28.6, 0., z),
                yaw: std::f32::consts::FRAC_PI_2,
                ..default()
            };
            for _ in 0..460 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(p.feet.x < -41., "{:?}", p.feet);
        }
    }

    /// The distillery's wall beside the parked truck has vents and ledges on
    /// it. Nobody catches on them, running along it pressed to the wall.
    #[test]
    fn embassy_distillery_wall_lets_a_runner_slide_past_its_vents() {
        let map = Level::Embassy.build();
        for (from, to) in [(-31.3, -46.5), (-46.5, -31.3_f32)] {
            let along = (to - from).signum();
            let mut p = Player {
                feet: vec3(-22.4, 0., from),
                ..default()
            };
            let mut stalled = 0;
            for _ in 0..(12. / DT) as usize {
                if (p.feet.z - to) * along >= 0. {
                    break;
                }
                let was = p.feet.z;
                // Mostly along the wall, and into it.
                p.walk(&map, vec2(-0.5, along).normalize(), false, DT);
                stalled += usize::from((p.feet.z - was) * along < 0.01);
            }
            assert!(
                (p.feet.z - to) * along >= 0.,
                "stuck at {} going {along}",
                p.feet
            );
            assert!(p.feet.x < -22.6, "pressed to the wall: {}", p.feet);
            assert!(stalled < 20, "stalled {stalled} ticks going {along}");
        }
    }

    /// The long bench by the school is stepped onto without a jump, walked
    /// from end to end over its flower box, and stepped off again. Its bins
    /// stay obstacles, and shots pass through the zone round it.
    #[test]
    fn embassy_long_bench_is_walked_onto() {
        let map = Level::Embassy.build();
        for jog in [false, true] {
            for (x, yaw) in [(30.5, -90_f32), (33.6, 90.)] {
                for z in [-33.2, -35.7, -38.3, -40.9] {
                    let mut p = Player {
                        feet: vec3(x, 0., z),
                        yaw: yaw.to_radians(),
                        jog,
                        ..default()
                    };
                    let mut top = 0_f32;
                    for _ in 0..200 {
                        p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                        top = top.max(p.feet.y);
                    }
                    assert!((0.44..0.5).contains(&top), "{x} {z}: {top}");
                    assert!((p.feet.x - x).abs() > 2. && p.feet.y < 0.2, "{:?}", p.feet);
                }
            }
            let mut p = Player {
                feet: vec3(32.07, 0.47, -32.4),
                jog,
                ..default()
            };
            for _ in 0..600 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                assert!(p.feet.y > 0.35, "{:?}", p.feet);
            }
            assert!((-42.1..-41.3).contains(&p.feet.z), "{:?}", p.feet);
        }
        let shot = map.ray(vec3(31.5, 1., -34.), Vec3::NEG_Y, 2.).unwrap();
        assert!(shot.point.y < 0.05, "{:?}", shot.point);
    }

    /// The round bench on the station square is stepped onto from every side
    /// without a jump, walked all the way round and stepped off again.
    #[test]
    fn embassy_round_bench_is_walked_onto() {
        let map = Level::Embassy.build();
        let centre = vec3(44.7, 0., -49.);
        let spoke = |k: usize| {
            let (sin, cos) = (k as f32 * std::f32::consts::TAU / 12.).sin_cos();
            vec3(cos, 0., sin)
        };
        let face = |dir: Vec3| (-dir.x).atan2(-dir.z);
        for jog in [false, true] {
            for k in 0..12 {
                let out = spoke(k);
                let mut p = Player {
                    feet: centre + out * 3.4,
                    yaw: face(-out),
                    jog,
                    ..default()
                };
                let mut steps = 0;
                while (p.feet - centre).xz().length() > 1.75 && steps < 200 {
                    p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                    steps += 1;
                }
                assert!((0.44..0.5).contains(&p.feet.y), "{k} {jog}: {:?}", p.feet);
                p.yaw = face(out);
                for _ in 0..150 {
                    p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                }
                assert!(p.feet.y < 0.1, "{k} {jog}: {:?}", p.feet);
            }
            let mut p = Player {
                feet: centre + vec3(1.72, 0.47, 0.),
                jog,
                ..default()
            };
            let mut turned = 0.;
            for _ in 0..600 {
                let from = p.feet - centre;
                let out = vec3(from.x, 0., from.z);
                // Along the seat, steering back to its middle.
                p.yaw = face(vec3(-out.z, 0., out.x) + out * (1.72 - out.length()) * 2.);
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                turned += out.xz().angle_to((p.feet - centre).xz());
                assert!(p.feet.y > 0.35, "{jog}: {:?}", p.feet);
            }
            assert!(turned.abs() > std::f32::consts::TAU, "{jog}: {turned}");
        }
    }

    /// The three handrails on the steps before the station's doors stop
    /// players, and leave the way to both pairs of doors free.
    #[test]
    fn embassy_station_handrails_hold_players() {
        let map = Level::Embassy.build();
        let rails = [42.8, 44.7, 46.6];
        for rail in rails {
            for (side, yaw) in [(-1., -90_f32), (1., 90.)] {
                for z in [-63.3, -62.8] {
                    let mut p = Player {
                        feet: vec3(rail + side * 0.8, 0.16, z),
                        yaw: yaw.to_radians(),
                        jog: true,
                        ..default()
                    };
                    for _ in 0..100 {
                        p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                    }
                    assert!((p.feet.x - rail) * side > 0.2, "{rail} {z}: {:?}", p.feet);
                }
            }
        }
        for doors in [43.8, 45.6] {
            let mut p = Player {
                feet: vec3(doors, 0.01, -61.8),
                ..default()
            };
            for _ in 0..200 {
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            }
            assert!(p.feet.z < -63.2, "{doors}: {:?}", p.feet);
        }
    }

    /// The gallery's railing stops a player at any height who walks at it.
    #[test]
    fn embassy_gallery_railing_holds_players() {
        let map = Level::Embassy.build();
        for x in [-2.4, 2.2, 6.6, 10.1, 14.5, 19.3] {
            for (duck, prone) in [(false, false), (true, false), (false, true)] {
                let mut p = Player {
                    feet: vec3(x, 3.4, -27.6),
                    yaw: std::f32::consts::PI,
                    ..default()
                };
                for _ in 0..90 {
                    p.walk(&map, Vec2::ZERO, duck, crate::net::DT);
                    p.prone = prone;
                }
                for _ in 0..400 {
                    p.walk(&map, Vec2::NEG_Y, duck, crate::net::DT);
                }
                assert!(
                    p.feet.y > 3.35 && p.feet.z < -26.3 && p.feet.z > -27.4,
                    "duck {duck}, prone {prone}: {:?}",
                    p.feet
                );
            }
        }
    }

    /// Tick rates the tunneling checks run at (#165): live play, then
    /// progressively coarser steps that move further between checks.
    const TICK_RATES: [f32; 4] = [64., 30., 20., 10.];

    #[test]
    fn player_body_rules_are_shared_by_fit_checks_and_stances() {
        // One capsule radius, one floor clearance and one set of stance
        // heights decide where a player fits (#156). The literals pin the
        // gameplay values: 0.25 m radius, 0.68/1.25/1.75 m stances.
        // Positions sit off the block centres to avoid parry's on-axis
        // false negative.
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, -10.), vec3(20., 1., 20.), 0);
        map.block("wall", vec3(0., 1.5, -10.), vec3(0.2, 3., 20.), 0);
        let at = |x: f32| vec3(x, 0., -10.37);
        assert!(map.fits(at(-0.355), 1.75));
        assert!(!map.fits(at(-0.345), 1.75));
        assert!(map.fits(at(-3.), 1.75), "the floor underfoot is no overlap");
        assert!(!map.fits(at(-3.) - Vec3::Y * 0.03, 1.75), "sunk");

        // Stances settle on their heights, and a low ceiling holds a
        // kneeling player down until the way up is clear.
        map.block("ceiling", vec3(5., 1.9, -10.), vec3(2., 0.2, 20.), 0);
        let mut p = Player {
            feet: at(-3.),
            ..default()
        };
        let settle = |p: &mut Player, duck: bool| {
            for _ in 0..(2. / DT) as usize {
                p.walk(&map, Vec2::ZERO, duck, DT);
            }
        };
        assert_eq!(p.height, 1.75);
        settle(&mut p, true);
        assert_eq!(p.height, 1.25);
        p.prone = true;
        settle(&mut p, false);
        assert_eq!(p.height, 0.68);
        p.prone = false;
        p.feet = at(5.31);
        settle(&mut p, false);
        assert!(p.height > 1.25 && p.height < 1.8 - 0.015, "{}", p.height);
        assert!(map.fits(p.feet, p.height));
        p.feet = at(-3.);
        settle(&mut p, false);
        assert_eq!(p.height, 1.75);
    }

    #[test]
    fn fast_knocked_players_never_cross_thin_walls_at_any_tick_rate() {
        // A sprinting player thrown by a frag moves far further per tick
        // than a walk, straight on or diagonally into a 4 cm partition.
        for yaw in [0., std::f32::consts::FRAC_PI_4] {
            let mut map = Range::default();
            map.block("ground", vec3(0., -0.5, -40.), vec3(40., 1., 140.), 0);
            map.block("partition", vec3(0., 1.5, -40.), vec3(0.04, 3., 140.), 0);
            let rotation = Quat::from_rotation_y(yaw);
            map.solids_mut()[1].pose.rotation = rotation;
            let normal = rotation * Vec3::X;
            let along = rotation * Vec3::NEG_Z;
            for hz in TICK_RATES {
                for gap in [0.27, 0.3, 0.35, 0.45, 0.6] {
                    let mut p = Player {
                        feet: vec3(0., 0., -40.) - normal * gap,
                        ..default()
                    };
                    p.knock(normal * 16. + along * 6. + Vec3::Y * 1.5);
                    for tick in 0..hz as usize {
                        p.walk(&map, Vec2::ZERO, false, 1. / hz);
                        let side = (p.feet - vec3(0., 0., -40.)).dot(normal);
                        assert!(
                            side < -0.2,
                            "{hz} Hz, yaw {yaw}, gap {gap}: crossed to {:?} on tick {tick}",
                            p.feet
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fast_vertical_motion_never_crosses_thin_ceilings_or_steep_roofs() {
        for hz in TICK_RATES {
            // A blast that throws a player upward stops at a thin ceiling.
            for lift in [8., 15., 25., 32.] {
                let mut map = Range::default();
                map.block("ground", vec3(0., -0.5, 0.), vec3(20., 1., 20.), 0);
                map.block("ceiling", vec3(0., 2.2, 0.), vec3(20., 0.04, 20.), 0);
                // Off the slab's centre line: Parry's capsule-box test can miss
                // an overlap when the capsule's axis passes exactly through it.
                let mut p = Player {
                    feet: vec3(0.37, 0., 0.11),
                    ..default()
                };
                p.knock(Vec3::Y * lift);
                for tick in 0..hz as usize {
                    p.walk(&map, Vec2::ZERO, false, 1. / hz);
                    assert!(
                        p.feet.y + p.height < 2.19,
                        "{hz} Hz, lift {lift}: head through the ceiling at {:?} on tick {tick}",
                        p.feet
                    );
                }
            }
            // A long fall onto a roof too steep to stand on still lands on it.
            for drop in [5., 15., 26., 40.] {
                let mut map = Range::default();
                map.block("ground", vec3(0., -0.5, 0.), vec3(20., 1., 20.), 0);
                map.block("roof", vec3(0., 4., 0.), vec3(8., 0.04, 8.), 0);
                map.solids_mut()[1].pose.rotation = Quat::from_rotation_z(1.05);
                assert!((map.solids_mut()[1].pose.rotation * Vec3::Y).y < WALKABLE_NORMAL_Y);
                let mut p = Player {
                    feet: vec3(0.37, 4. + drop, 0.11),
                    ..default()
                };
                for _ in 0..3 * hz as usize {
                    p.walk(&map, Vec2::ZERO, false, 1. / hz);
                }
                assert!(
                    p.feet.y > 2.,
                    "{hz} Hz, drop {drop}: fell through the roof to {:?}",
                    p.feet
                );
            }
        }
    }

    #[test]
    fn thrown_grenades_bounce_off_thin_walls_at_any_tick_rate() {
        for yaw in [0., std::f32::consts::FRAC_PI_4] {
            let mut map = Range::default();
            map.block("ground", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
            map.block("partition", vec3(0., 1.5, 0.), vec3(20., 3., 0.04), 0);
            let rotation = Quat::from_rotation_y(yaw);
            map.solids_mut()[1].pose.rotation = rotation;
            let normal = rotation * Vec3::Z;
            for hz in TICK_RATES {
                for speed in [FRAG_THROW_SPEED, 30., 60.] {
                    for smoke in [false, true] {
                        let mut frag = Frag {
                            pos: normal * 3. + Vec3::Y,
                            vel: -normal * speed + rotation * Vec3::X * 2. + Vec3::Y * 2.,
                            fuse: FRAG_FUSE_SECONDS,
                            smoke,
                        };
                        let mut done = false;
                        while !done {
                            done = frag.step(&map, 1. / hz);
                            assert!(
                                frag.pos.dot(normal) > 0.02,
                                "{hz} Hz, yaw {yaw}, {speed} m/s: grenade crossed to {frag:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn walking_over_a_ramp_crest_stays_grounded_without_masking_real_drops() {
        // #166: at the crest of a ramp the capsule's rim still rests on the
        // floor above while its centre is over the slope, so the snap down
        // used to fail and the player fell free for ~25 ticks.
        for angle in [0.25f32, 0.48, 0.7] {
            let mut map = Range::default();
            map.block("floor", vec3(0., -0.5, 0.), vec3(4., 1., 8.), 0);
            map.block("ramp", vec3(0., -0.5, 0.), vec3(4., 1., 12.), 0);
            // Hinge the ramp on the floor's +z edge, sloping down toward +z.
            let rotation = Quat::from_rotation_x(angle);
            let hinge = vec3(0., 0., 4.);
            map.solids_mut()[1].pose = Transform {
                translation: hinge + rotation * vec3(0., -0.5, 6.),
                rotation,
                ..default()
            };
            assert!((rotation * Vec3::Y).y > WALKABLE_NORMAL_Y);
            let drop_per_metre = angle.tan();
            for jog in [false, true] {
                let mut p = Player {
                    feet: vec3(0.31, 0., 2.),
                    yaw: std::f32::consts::PI,
                    jog,
                    ..default()
                };
                let mut descent = 0.;
                for tick in 0..96 {
                    let before = p.feet;
                    p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                    let dy = p.feet.y - before.y;
                    let dz = p.feet.z - before.z;
                    assert_eq!(
                        p.velocity, 0.,
                        "angle {angle}, sprint {jog}: airborne on tick {tick} at {:?}",
                        p.feet
                    );
                    assert!(
                        // Slope clearance can lift the feet up to 1 cm as
                        // the centre crosses onto the ramp.
                        dy <= 0.01 && -dy <= dz * drop_per_metre + 0.002,
                        "angle {angle}, sprint {jog}: dropped {dy} for {dz} on tick {tick}"
                    );
                    descent -= dy;
                }
                assert!(
                    p.feet.z > 5. && descent > 0.5,
                    "angle {angle}: {:?}",
                    p.feet
                );
                assert_eq!(p.health.legs, 0);
            }
        }
        // A real ledge is still a fall: walking off a 1 m step leaves the ground.
        let mut map = Range::default();
        map.block("floor", vec3(0., 0.5, 0.), vec3(4., 1., 8.), 0);
        map.block("ground", vec3(0., -0.5, 10.), vec3(4., 1., 12.), 0);
        let mut p = Player {
            feet: vec3(0.31, 1., 2.),
            yaw: std::f32::consts::PI,
            ..default()
        };
        let mut airborne = 0;
        for _ in 0..96 {
            p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
            airborne += usize::from(p.velocity != 0.);
        }
        assert!(
            airborne >= 10,
            "stepped down a 1 m ledge in {airborne} ticks"
        );
        assert!(p.feet.y.abs() < 0.01, "{:?}", p.feet);
    }

    #[test]
    fn embassy_gallery_stairs_descend_without_leaving_the_ground() {
        let map = Level::Embassy.build();
        for jog in [false, true] {
            let mut p = Player {
                feet: vec3(-4.53, 3.4, -27.),
                yaw: std::f32::consts::PI,
                jog,
                ..default()
            };
            for tick in 0..200 {
                p.yaw = embassy_stair_yaw(p.feet, 3.9, false);
                p.walk(&map, Vec2::NEG_Y, false, crate::net::DT);
                assert_eq!(
                    p.velocity, 0.,
                    "sprint {jog}: airborne on tick {tick} at {:?}",
                    p.feet
                );
            }
            assert!(p.feet.y < 0.01, "sprint {jog}: {:?}", p.feet);
        }
    }
}
