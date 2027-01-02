//! Conventional AI opponents for First Contact. No LLM at runtime.
//! `Bot::think` is called once per 64 Hz server tick and returns
//! the same `Input` a human client would produce.
//! Each bot is re-created on respawn, so no cross-life state is kept.
//!
//! A bot that is not fighting walks routes planned over the map's walkable
//! ground ([`crate::nav`], #177): to where it last saw an enemy, or on
//! patrol from spawn to spawn. While a route is being planned, or when there
//! is none, it falls back to walking straight and turning away from walls.

#[path = "bot_kit.rs"]
pub mod kit;
use crate::nav::{Nav, Pending, Route, SAFE_DROP};
use crate::net::{DT, Input};
use crate::sighting::{self, Target};
use crate::sim::{
    KNEEL_HEIGHT, PLAYER_RADIUS, Player, Range, STAND_HEIGHT, Smoke, WALKABLE_NORMAL_Y,
};
use crate::weather::{Atmosphere, Environment};
use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};

const MEMORY_CAP: usize = 8;
const FORGET_SECS: f32 = 6.0;
const STUCK_TICKS: u16 = 32;
const HEARING_RANGE: f32 = 150.;
/// A remembered enemy this far from the route's destination gets a new route.
const REPLAN: f32 = 4.;
/// Give nearby teammates room to strafe, in metres.
const TEAM_SPACE: f32 = 2.5;
/// Ticks a bot walks without routes after its routes keep failing.
const NAV_REST: u32 = 64 * 5;
/// The deepest drop a bot resting from routing walks off, kept under the
/// fall damage height (normally [`crate::injury::SAFE_FALL`]).
const TRAPPED_DROP: f32 = 2.6;
/// Patrol spawns at least this far away, in metres.
const PATROL_MIN: f32 = 10.;

/// How far from an enemy a flanking bot takes up its position, in metres.
const FLANK_RANGE: f32 = 10.;
/// How far round from its teammate's line a flanking bot swings, in radians.
const FLANK_ANGLE: f32 = 1.4;
/// How long after losing sight of a target a bot keeps up covering fire.
const SUPPRESS_SECS: f32 = 2.;
/// Covering fire must land this close to where the target was last seen, in
/// metres, pinning their cover rather than a wall in front of the bot (#313).
const PIN_REACH: f32 = 3.;
/// A teammate this close to the line of fire, in metres, holds it.
const FRIENDLY_CLEARANCE: f32 = 0.8;

/// Within this distance of an enemy it remembers but cannot see, in metres,
/// a bot walks with its rifle up instead of sprinting. A sprint is heard
/// from 25 m and leaves the rifle down when the enemy appears.
const CAUTION_RANGE: f32 = 30.;
/// Within this distance it shuffles, which is heard from about a metre.
const CREEP_RANGE: f32 = 10.;
/// Approaching a route corner this close, in metres, a bot looks along the
/// leg beyond it: the angle that opens first.
const PREAIM_RANGE: f32 = 6.;
/// A corner whose next leg turns further than this from the approach
/// (cosine, about 45°) hides an angle worth checking.
const PREAIM_TURN: f32 = 0.7;

/// An enemy round that passes this close, in metres, suppresses.
const NEAR_MISS: f32 = 1.5;
/// So does one that strikes this close: into the bot's own cover, say.
const NEAR_STRIKE: f32 = 3.;
/// Seconds for suppression to fall to about a third once the fire stops.
const SUPPRESSION_FADE: f32 = 1.6;
/// Felt suppression above this pins a bot: it takes cover without being hit
/// and does not come back out until the fire slackens.
const PINNED: f32 = 0.45;

/// The angle at the threat between an escort's crossfire post and its
/// human's position that a post is scored towards, in radians (#696).
const CROSSFIRE_ANGLE: f32 = 1.22;
/// The narrowest and widest angles at the threat a new post may make with
/// the human's line, in radians.
const CROSSFIRE_MIN: f32 = 0.61;
const CROSSFIRE_MAX: f32 = 1.92;
/// A held post is given up once its angle with the human's line at the
/// threat narrows below this, in radians.
const CROSSFIRE_KEEP: f32 = 0.44;
/// The nearest and furthest from the threat a post is taken, in metres.
/// A bot that comes nearer than `CROSSFIRE_NEAR` to an enemy it has seen
/// stands off to a post at least that far away.
const CROSSFIRE_NEAR: f32 = 8.;
const CROSSFIRE_FAR: f32 = 30.;
/// How far a post keeps out of the human's line to the threat, and the
/// bot's own line to the threat out from the human, in metres.
const CROSSFIRE_CLEAR: f32 = 2.;
/// How close to the human a post may be, in metres.
const CROSSFIRE_SPACE: f32 = 3.;
/// Find the two jambs from collision geometry, including untagged arches.
/// Only accept an opening the human is looking through from one side.
fn door_post(map: &Range, human: Mate) -> Option<DoorPost> {
    let (eye, look) = human.sight?;
    if look.y.abs() > 0.5 {
        return None;
    }
    let forward = look.with_y(0.).try_normalize()?;
    let right = forward.cross(Vec3::Y);
    let jamb = |sign: f32| {
        (1..=12).find_map(|i| {
            let origin = eye + right * (sign * i as f32 * 0.25);
            let hit = map.ray(origin, forward, 6.)?;
            (hit.normal.dot(forward) < -0.65 && hit.normal.y.abs() < 0.2).then_some(hit)
        })
    };
    let left = jamb(-1.)?;
    let right = jamb(1.)?;
    let out = left.normal.with_y(0.).normalize();
    let across = Vec3::Y.cross(out);
    let gap = right.point - left.point;
    if right.normal.dot(out) < 0.94
        || gap.dot(out).abs() > 0.35
        || !(0.9..=4.5).contains(&gap.dot(across))
    {
        return None;
    }
    let middle = (left.point + right.point) * 0.5;
    let offset = (human.feet - middle).dot(across);
    let depth = (eye - middle).dot(out);
    if offset.abs() < 0.35
        || depth < 0.6
        || map
            .ray(eye, forward, depth / -forward.dot(out) + 1.)
            .is_some()
    {
        return None;
    }
    // Reject windows, closed doors and low barriers.
    for h in [0.35, 1.3] {
        let from = middle.with_y(human.feet.y + h) + out * 0.45;
        if map.ray(from, -out, 1.35).is_some() {
            return None;
        }
    }
    let edge = if offset < 0. { right.point } else { left.point };
    let p = (edge + out * 1.35).with_y(human.feet.y);
    let y = landing(map, p + Vec3::Y)?;
    let at = p.with_y(y);
    let watch = middle - out * 2.;
    let view = watch - (at + Vec3::Y * 1.5);
    ((y - human.feet.y).abs() < 0.6
        && map.in_bounds(at)
        && map.fits(at + Vec3::Y * 0.02, STAND_HEIGHT)
        && map
            .ray(at + Vec3::Y * 1.5, view.normalize(), view.length())
            .is_none())
    .then_some(DoorPost { at, watch })
}

/// Backing off to a stand-off post, each metre a post falls short of the
/// weapon's preferred range costs this many metres of walk: in the open a
/// bot walks back to that range, and nearer only where the far posts are
/// out of sight or reach, or the nearer one has cover.
const STAND_OFF_SHORT: f32 = 1.25;
/// With no second angle, how far behind the human an escort waits, in
/// metres, rather than stacking in the same doorway.
const CROSSFIRE_BEHIND: f32 = 4.;
/// A post this close, in metres, is reached.
const POST_REACHED: f32 = 1.5;

/// Round information available to the squad. No opponent positions.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Squad {
    pub site: Option<SiteOrder>,
    pub loss: Option<Vec3>,
    pub team_patrol: bool,
    pub numbers: std::cmp::Ordering,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SiteOrder {
    pub center: Vec2,
    pub radius: f32,
    pub guard: bool,
    pub capture: bool,
    pub slot: usize,
}

impl Default for Squad {
    fn default() -> Self {
        Self {
            site: None,
            loss: None,
            team_patrol: false,
            numbers: std::cmp::Ordering::Equal,
        }
    }
}
/// A binocular order (#714) has a point to watch and a spot to approach.
/// The mark itself can be halfway up a wall.
#[derive(Clone, Copy)]
struct Attack {
    mark: Vec3,
    at: Vec3,
}

/// A teammate, as a bot knows them (#179).
#[derive(Clone, Copy, Debug, Default)]
pub struct Mate {
    pub id: u64,
    pub feet: Vec3,
    pub height: f32,
    /// The enemy they are fighting in plain sight.
    pub engaging: Option<u64>,
    /// The enemy they are working round.
    pub flanking: Option<u64>,
    /// Lean-aware eye and sight direction, only for human teammates.
    pub sight: Option<(Vec3, Vec3)>,
    /// Where a bot teammate is patrolling to, so others pick elsewhere.
    pub goal: Option<Vec3>,
    /// A bot teammate is watching from a raised position.
    pub holding: bool,
}

/// An enemy a teammate can see, called out to the team.
#[derive(Clone, Copy, Debug)]
pub struct Callout {
    pub enemy: u64,
    pub feet: Vec3,
    pub height: f32,
}

/// Working round an enemy a teammate is fighting: walk to `point`, then in.
struct Flank {
    threat: Vec3,
    enemy: u64,
    point: Vec3,
    reached: bool,
}

/// Where an escort covers `threat` from a second angle beside its human
/// (#696), or a bot stands off from it, picked while the threat was last
/// known at `threat_at`.
#[derive(Clone, Copy, Debug)]
struct Post {
    threat: u64,
    threat_at: Vec3,
    at: Vec3,
}

/// A walk to `to` by route: planned while `search` runs, then followed.
struct Trip {
    to: Vec3,
    search: Option<Pending>,
    generation: u64,
    route: Option<Route>,
}

struct Cover {
    hide: Vec3,
    /// The cover hides the bot only while it kneels.
    low: bool,
    expose: Vec3,
    deadline: u32,
    hold_until: Option<u32>,
}

struct Spotting {
    id: u64,
    progress: f32,
    last_seen: u32,
}

#[derive(Clone, Copy)]
struct DoorPost {
    at: Vec3,
    watch: Vec3,
}

#[derive(Default)]
struct Bound {
    sample: Option<Vec3>,
    heading: Vec3,
    distance: f32,
    stopped: u32,
    goal: Option<(Vec3, u32)>,
}

pub struct Bot {
    bound: Bound,
    doorway: Option<DoorPost>,
    next_door_scan: u32,
    // A personal sighting, never a radio or footstep estimate.
    frag_watch: Option<(u64, Vec3, u32)>,
    edge: Option<Vec3>,
    next_edge: u32,
    cover: Option<Cover>,
    next_cover: u32,
    hits: u8,
    skill: u8,
    rng: u64,
    tick: u32,
    memories: Vec<Memory>,
    /// Detection progress `[0, 1)` for distant/low-profile opponents in LOS (#125).
    spotting: Vec<Spotting>,
    noise_yaw: f32,
    noise_pitch: f32,
    noise_target_yaw: f32,
    noise_target_pitch: f32,
    noise_hold: u16,
    map_cue: Option<Vec2>,
    patrol_yaw: f32,
    patrol_hold: u16,
    strafe_sign: f32,
    strafe_hold: u16,
    reaction: f32,
    /// The soldier the bot last aimed at.
    target: Option<u64>,
    turn_delay: f32,
    turn_unsettle: f32,
    /// How unsteady the bot's own walking or strafing leaves its aim (#540):
    /// it builds as the bot moves and settles once it stands still.
    move_unsettle: f32,
    /// The yaw and pitch the bot asked for last tick; a shot's lasting climb
    /// shows up as the difference.
    last_aim: Option<Vec2>,
    /// Recoil climb (yaw, pitch) the bot has not pulled back down yet (#320).
    climb: Vec2,
    /// Seconds the trigger has been held without a break.
    held: f32,
    burst_remaining: u16,
    burst_rest: u16,
    stuck_ticks: u16,
    last_feet: Vec3,
    /// Smoke clouds that hide opponents behind or inside them.
    smoke: Vec<Smoke>,
    visibility: Visibility,
    trip: Option<Trip>,
    /// Current patrol waypoint. Team patrols never seek empty spawns.
    patrol_to: Option<Vec3>,
    /// Routes that failed in a row: unplannable, or stuck on.
    nav_failures: u8,
    /// No routes are planned before this tick.
    nav_rest: u32,
    /// Teammates, as of the last [`Bot::see_team`].
    mates: Vec<Mate>,
    partner: Option<u64>,
    /// The partner is a human, whom the bot escorts.
    escorting: bool,
    regrouping: bool,
    returning_to_team: bool,
    scout_slot: Option<usize>,
    attack: Option<Attack>,
    squad: Squad,
    /// The crossfire post held while escorting a human, or the stand-off
    /// post held after coming too close to an enemy.
    post: Option<Post>,
    /// No crossfire post is looked for before this tick.
    next_post: u32,
    flank: Option<Flank>,
    /// The enemy fought in plain sight on the last tick.
    engaging: Option<u64>,
    /// Identifies this life's claims on the team's raised positions.
    key: u64,
    /// The raised position this bot is walking to or watching from.
    watch: Option<Watch>,
    /// A position the bot just left, and the tick until which it patrols
    /// well clear of it rather than settling back in.
    left_post: Option<(Vec3, u32)>,
    /// Ticks in a row the pair partner has been out of sight.
    partner_hidden: u16,
    /// Ticks a pair follower has stood scanning beside a still partner.
    scan_ticks: u16,
    /// The last patrol goal no route could reach.
    dead_end: Option<Vec3>,
    /// How hard incoming fire presses on the bot, `[0, 1]`: raised by enemy
    /// rounds passing or striking close, fading within a few seconds.
    suppression: f32,
    /// The bot is shuffling towards a contact this tick.
    creeping: bool,
}

/// How a bot closes on an enemy it remembers but cannot see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    Run,
    /// Walk with the rifle up.
    Walk,
    /// Shuffle with the rifle up: slow, and almost silent.
    Creep,
}

/// Overwatch from a team [`crate::intel::Vantage`]. Held for a few seconds
/// at most, then given up for somewhere else: a bot never camps.
#[derive(Clone, Copy, Debug)]
struct Watch {
    at: Vec3,
    look: Vec3,
    /// The team tick the hold ends, once the bot is in position.
    until: Option<u32>,
    /// The bot fought or was hit from here, so the position is given away.
    spent: bool,
}

/// How long a bot watches from a raised position, in seconds.
const WATCH_SECS: (f32, f32) = (6., 10.);
/// How long the team stays off a position after a watch, in seconds, and
/// longer after a fight from it gave the position away.
const WATCH_REST: f32 = 40.;
const WATCH_SPENT_REST: f32 = 60.;
/// After leaving a position a bot patrols at least this far from it, in
/// metres, for [`LEFT_POST_TICKS`].
const LEFT_POST_CLEAR: f32 = 15.;
const LEFT_POST_TICKS: u32 = 64 * 30;
/// Patrol goals within this distance of a teammate or a teammate's goal,
/// in metres, count as crowded.
const CROWD: f32 = 14.;
/// In team deathmatch, goals this close to a spawn, in metres, are
/// avoided: enemies return there, and bots must not camp it.
const SPAWN_CLEAR: f32 = 12.;
/// A pair follower closes in beyond this, in metres, and stops at the
/// second distance.
const LEASH: (f32, f32) = (14., 6.);
/// Ticks a partner may be out of sight before the follower closes in.
const LEASH_HIDDEN: u16 = 96;
/// Ticks a follower scans beside a partner who is not moving before it
/// takes up another supporting spot nearby.
const SCAN_TICKS: u16 = 192;

#[derive(Clone)]
struct Memory {
    id: u64,
    feet: Vec3,
    height: f32,
    last_tick: u32,
    // Gunfire and radio reports refresh memory, never personal sight.
    last_visual: Option<u32>,
    visible: bool,
    reassess: f32,
    /// Where the bot believes the target's feet are while tracking it. It
    /// trails a moving target by the bot's tracking lag, so strafing and
    /// sudden reversals throw the aim off as they would a person's (#238).
    tracked: Vec3,
    /// Where on the body a shot can reach past cover, as a fraction of its
    /// height; `None` when cover stops every shot (#313).
    aim_at: Option<f32>,
}

/// Distances shared by the whole match until the map or weather changes.
#[derive(Clone, Copy)]
pub(crate) struct Visibility {
    clear: f32,
    limit: f32,
}

impl Visibility {
    pub(crate) fn new(map: &Range, environment: Environment) -> Self {
        let sky = Atmosphere::new(map.5.environment.as_ref(), environment);
        let clear = sky.fog_start;
        // Lose the silhouette at 35% remaining contrast. Invert the renderer's
        // green channel once, keeping the per-opponent check free of exponentials.
        let limit = if let Some(curve) = sky.fog_curve() {
            let (mut near, mut far) = (clear, sky.fog_end);
            for _ in 0..16 {
                let mid = (near + far) * 0.5;
                if curve.haze(mid)[1] < 0.65 {
                    near = mid;
                } else {
                    far = mid;
                }
            }
            far
        } else {
            clear + 0.65 * (sky.fog_end - clear)
        };
        Self { clear, limit }
    }

    /// Fog that hides everything past `limit` metres.
    #[cfg(test)]
    pub(crate) fn range_only(limit: f32) -> Self {
        Self { clear: 0., limit }
    }

    /// No fog at all.
    pub(crate) const CLEAR: Self = Self {
        clear: 0.,
        limit: f32::INFINITY,
    };

    /// Seconds fog adds to spotting at `distance`, or `None` past its range.
    pub(crate) fn delay(self, distance: f32) -> Option<f32> {
        if distance >= self.limit {
            return None;
        }
        let fraction = (distance - self.clear).max(0.) / (self.limit - self.clear).max(0.01);
        Some(0.42 * fraction * fraction)
    }
}

struct Params {
    reaction: f32,
    reassess_per_rad: f32,
    react_per_100m: f32,
    spot_scale: f32,
    range_noise_gain: f32,
    hear_delay: f32,
    /// Seconds the aim trails a moving target (#238).
    track_lag: f32,
    aim_noise: f32,
    turn_rate: f32,
    burst: (u16, u16),
    rest: (u16, u16),
    fire_cone: f32,
    engage_range: f32,
    desired_distance: f32,
    /// How fast, per second, the bot pulls recoil climb back down while the
    /// trigger has only just been pulled. Holding it slows this (#320).
    recoil_control: f32,
}

fn params_for(skill: u8) -> Params {
    match skill.clamp(1, 5) {
        1 => Params {
            reaction: 0.60,
            reassess_per_rad: 0.36,
            react_per_100m: 0.55,
            spot_scale: 1.50,
            range_noise_gain: 1.45,
            hear_delay: 0.22,
            track_lag: 0.14,
            aim_noise: 0.035,
            turn_rate: 80_f32.to_radians(),
            burst: (10, 20),
            rest: (30, 55),
            fire_cone: 0.055,
            engage_range: 30.0,
            desired_distance: 18.0,
            recoil_control: 7.0,
        },
        2 => Params {
            reaction: 0.48,
            reassess_per_rad: 0.28,
            react_per_100m: 0.44,
            spot_scale: 1.25,
            range_noise_gain: 1.20,
            hear_delay: 0.17,
            track_lag: 0.11,
            aim_noise: 0.022,
            turn_rate: 105_f32.to_radians(),
            burst: (14, 28),
            rest: (22, 40),
            fire_cone: 0.035,
            engage_range: 45.0,
            desired_distance: 22.0,
            recoil_control: 8.5,
        },
        3 => Params {
            reaction: 0.38,
            reassess_per_rad: 0.22,
            react_per_100m: 0.34,
            spot_scale: 1.00,
            range_noise_gain: 0.95,
            hear_delay: 0.16,
            track_lag: 0.09,
            aim_noise: 0.013,
            turn_rate: 130_f32.to_radians(),
            burst: (18, 32),
            rest: (16, 28),
            fire_cone: 0.022,
            engage_range: 60.0,
            desired_distance: 26.0,
            recoil_control: 10.0,
        },
        4 => Params {
            reaction: 0.31,
            reassess_per_rad: 0.16,
            react_per_100m: 0.25,
            spot_scale: 0.78,
            range_noise_gain: 0.72,
            hear_delay: 0.14,
            track_lag: 0.078,
            aim_noise: 0.008,
            turn_rate: 155_f32.to_radians(),
            burst: (22, 40),
            rest: (10, 18),
            fire_cone: 0.014,
            engage_range: 75.0,
            desired_distance: 30.0,
            recoil_control: 11.0,
        },
        _ => Params {
            reaction: 0.25,
            reassess_per_rad: 0.11,
            react_per_100m: 0.18,
            spot_scale: 0.60,
            range_noise_gain: 0.52,
            hear_delay: 0.12,
            track_lag: 0.068,
            aim_noise: 0.0045,
            turn_rate: 180_f32.to_radians(),
            burst: (26, 48),
            rest: (6, 12),
            fire_cone: 0.009,
            engage_range: 90.0,
            desired_distance: 34.0,
            recoil_control: 12.0,
        },
    }
}

/// Angle- and distance-dependent reassessment delay after noticing a target (#124, #125).
fn reassess_delay(params: &Params, angle_rad: f32, dist: f32) -> f32 {
    let a = angle_rad.abs().min(std::f32::consts::PI);
    let curve = a * (1.0 + 0.25 * (a / std::f32::consts::PI));
    params.reaction + params.reassess_per_rad * curve + params.react_per_100m * (dist / 100.0)
}

/// How much a bot's own movement at full unsteadiness multiplies its aim
/// noise (#540). Noise is an angle, so up close the shots still land.
const MOVE_AIM_GAIN: f32 = 2.0;
/// Peak muzzle sway, in radians, from a bot's own steps at full unsteadiness.
const MOVE_SWAY: f32 = 0.011;
/// Steps a second: one sway to each side per stride.
const GAIT_HZ: f32 = 0.9;
/// Ground speed, in m/s, at which a walking bot's aim is fully unsteady.
const UNSTEADY_SPEED: f32 = 4.0;

/// How unsteady a soldier's gait makes its aim: 0 standing still, about 1
/// walking at pace, and more when strafing, since a sidestep swings the
/// muzzle across the line of fire.
fn gait_unsteadiness(me: &Player) -> f32 {
    let local = Quat::from_rotation_y(me.yaw).inverse() * me.speed.with_y(0.);
    ((local.z.abs() * 0.85 + local.x.abs() * 1.25) / UNSTEADY_SPEED).min(1.25)
}

/// Unsteadiness builds within a few steps and settles in about half a
/// second once the bot stops.
fn settle_toward(current: f32, target: f32) -> f32 {
    let rate = if target > current { 7.0 } else { 4.5 };
    current + (target - current) * (1.0 - (-rate * DT).exp())
}

/// Superlinear aim-noise multiplier with range, plus gradual penalty past `engage_range` (#125).
fn range_aim_scale(dist: f32, params: &Params) -> f32 {
    let base = 1.0 + (dist / 45.0).powf(1.35) * params.range_noise_gain;
    let over = ((dist - params.engage_range) / 25.0).max(0.0);
    base + over * 1.5
}

fn yaw_offset(from_yaw: f32, to_vec: Vec3) -> f32 {
    let target_yaw = (-to_vec.x).atan2(-to_vec.z);
    angle_delta(from_yaw, target_yaw).abs()
}

impl Bot {
    pub fn skill(&self) -> u8 {
        self.skill
    }
    pub fn new(skill: u8, seed: u64) -> Self {
        let skill = skill.clamp(1, 5);
        let mut rng = seed ^ 0x9E37_79B9_7F4A_7C15;
        rng ^= (skill as u64).wrapping_shl(32);
        if rng == 0 {
            rng = 0xDEAD_BEEF_CAFE_BABE;
        }
        Self {
            skill,
            rng,
            cover: None,
            next_cover: 0,
            edge: None,
            next_edge: 0,
            frag_watch: None,
            hits: 0,
            tick: 0,
            memories: Vec::new(),
            spotting: Vec::new(),
            noise_yaw: 0.0,
            noise_pitch: 0.0,
            noise_target_yaw: 0.0,
            noise_target_pitch: 0.0,
            noise_hold: 0,
            bound: Bound::default(),
            doorway: None,
            next_door_scan: 0,
            map_cue: None,
            patrol_yaw: 0.0,
            patrol_hold: 0,
            strafe_sign: 1.0,
            strafe_hold: 0,
            reaction: params_for(skill).reaction,
            target: None,
            turn_delay: 0.0,
            turn_unsettle: 0.0,
            move_unsettle: 0.0,
            last_aim: None,
            climb: Vec2::ZERO,
            held: 0.0,
            burst_remaining: 0,
            burst_rest: 0,
            stuck_ticks: 0,
            last_feet: Vec3::ZERO,
            smoke: Vec::new(),
            visibility: Visibility {
                clear: crate::weather::FOG_START,
                limit: f32::INFINITY,
            },
            trip: None,
            patrol_to: None,
            nav_failures: 0,
            nav_rest: 0,
            mates: Vec::new(),
            partner: None,
            escorting: false,
            regrouping: false,
            returning_to_team: false,
            scout_slot: None,
            attack: None,
            squad: Squad::default(),
            post: None,
            next_post: 0,
            flank: None,
            engaging: None,
            key: rng | 1,
            watch: None,
            left_post: None,
            partner_hidden: 0,
            scan_ticks: 0,
            dead_end: None,
            suppression: 0.,
            creeping: false,
        }
    }

    /// A round from an enemy flew from `from` to `to`, where it stopped. One
    /// that passes within [`NEAR_MISS`] of the bot's body, or strikes within
    /// [`NEAR_STRIKE`], suppresses it: its aim shakes, its decisions slow and, once pinned,
    /// it takes cover. It learns nothing about the shooter from this; the
    /// gunshot itself is heard through [`Bot::hear`].
    pub(crate) fn near_miss(&mut self, me: &Player, from: Vec3, to: Vec3) {
        if me.health.hp == 0 {
            return;
        }
        let body = [0.3, me.height * 0.55, me.height - 0.12].map(|h| me.feet + Vec3::Y * h);
        let passed = body
            .into_iter()
            .map(|p| segment_distance(p, from, to))
            .fold(f32::INFINITY, f32::min);
        let struck = body
            .into_iter()
            .map(|p| p.distance(to))
            .fold(f32::INFINITY, f32::min);
        let closeness = (1. - passed / NEAR_MISS).max(1. - struck / NEAR_STRIKE);
        if closeness > 0. {
            self.suppression = (self.suppression + 0.2 + 0.4 * closeness).min(1.);
        }
    }

    /// Suppression as this bot feels it: steadier soldiers shrug off more.
    fn shaken(&self) -> f32 {
        self.suppression * (1.3 - 0.15 * self.skill as f32)
    }

    /// How a bot moves towards an enemy it remembers but cannot see. Near
    /// the contact it walks with its rifle up, and at close range it
    /// shuffles so its steps do not give it away. Objective runners never
    /// shuffle: the clock matters more than stealth.
    fn contact_pace(&self, me: &Player, target: Option<&Memory>) -> Pace {
        let Some(m) = target.filter(|m| !m.visible) else {
            return Pace::Run;
        };
        let distance = (m.feet - me.feet).xz().length();
        if distance > CAUTION_RANGE {
            return Pace::Run;
        }
        let runner = self.attack.is_some() && self.squad.site.is_some_and(|s| !s.guard);
        if distance < CREEP_RANGE && self.skill >= 2 && !runner && !self.returning_to_team {
            Pace::Creep
        } else {
            Pace::Walk
        }
    }

    /// Nearing a turn in its route, a bot looks along the leg beyond the
    /// corner, where an enemy would first appear, rather than at the wall
    /// it walks towards.
    fn corner_look(&self, me: &Player) -> Option<Vec3> {
        let route = self.trip.as_ref()?.route.as_ref()?;
        let (corner, beyond) = route.corner_ahead()?;
        let approach = (corner - me.feet).with_y(0.);
        let distance = approach.length();
        if !(0.5..=PREAIM_RANGE).contains(&distance) {
            return None;
        }
        let leg = (beyond - corner).with_y(0.).normalize_or_zero();
        if leg == Vec3::ZERO || leg.dot(approach / distance) > PREAIM_TURN {
            return None;
        }
        Some((corner + leg * 4. - me.feet).with_y(0.))
    }

    /// Use the same weather and smoke as the players for the next tick.
    pub(crate) fn see_conditions(&mut self, visibility: Visibility, clouds: &[Smoke]) {
        self.visibility = visibility;
        self.smoke.clear();
        self.smoke.extend_from_slice(clouds);
    }

    /// Sets the teammates for the next [`Bot::think`] and learns the enemies
    /// they call out. A callout keeps a memory fresh but never makes the
    /// enemy visible to this bot: once nobody on the team sees them, the
    /// memory fades as usual.
    pub fn see_team(&mut self, mates: &[Mate], callouts: &[Callout]) {
        self.mates.clear();
        self.mates.extend_from_slice(mates);
        let params = params_for(self.skill);
        for c in callouts {
            if let Some(m) = self.memories.iter_mut().find(|m| m.id == c.enemy) {
                if !m.visible {
                    m.feet = c.feet;
                    m.height = c.height;
                }
                m.last_tick = self.tick;
            } else if self.memories.len() < MEMORY_CAP {
                self.memories.push(Memory {
                    id: c.enemy,
                    feet: c.feet,
                    height: c.height,
                    last_tick: self.tick,
                    last_visual: None,
                    visible: false,
                    reassess: params.reaction,
                    tracked: c.feet,
                    aim_at: None,
                });
            }
        }
    }

    /// Map awareness only steers attention. Never feed an indirect dot to
    /// visual detection, suppressive fire, grenade targeting or callouts.
    pub(crate) fn read_map(&mut self, feet: Vec3, dots: &[crate::net::radar::Blip]) {
        self.map_cue = dots
            .iter()
            .filter_map(|b| {
                let d = b.at - feet.xz();
                let dist = d.length_squared();
                (dist > 1. && b.alpha > 0.).then_some((dist / b.alpha, d))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, d)| d);
    }

    /// One escort per human, then pairs of bots. Only the second bot in
    /// each pair follows, so the first can keep leading a patrol. The bot
    /// itself is absent from mates, so its predecessor is at rank - 1.
    pub fn assign_partner(&mut self, humans: usize, rank: usize) {
        let next = if rank < humans {
            self.mates.get(rank)
        } else if (rank - humans) % 2 == 1 {
            self.mates.get(humans + rank - 1)
        } else {
            None
        }
        .map(|m| m.id);
        self.escorting = next.is_some() && rank < humans;
        let slot = rank.checked_sub(humans).filter(|_| humans > 0);
        if self.scout_slot != slot {
            self.patrol_to = None;
            self.scout_slot = slot;
        }
        if next != self.partner {
            self.bound = Bound::default();
            self.doorway = None;
            self.next_door_scan = 0;
            self.partner = next;
            self.regrouping = false;
            self.post = None;
        }
    }

    /// A player order overrides automatic positions. Resolve the floor only
    /// on assignment, so the post does not drift as the bot approaches.
    pub(crate) fn orders(
        &mut self,
        map: &Range,
        from: Vec3,
        rank: usize,
        mark: Option<Vec3>,
        mut squad: Squad,
    ) {
        if mark.is_some() {
            squad.site = None;
        }
        let changed = self.squad.site != squad.site;
        // Cheap straight-line approach estimate. Only reconsider a post on
        // new loss information, never every tick or when the warning expires.
        let danger = |at: Vec3| {
            squad.loss.is_some_and(|p| {
                let delta = at - from;
                let t = ((p - from).dot(delta) / delta.length_squared().max(0.001)).clamp(0., 1.);
                p.distance_squared(from + delta * t) < 9.
            })
        };
        let reroute = !changed
            && self.squad.loss != squad.loss
            && squad
                .site
                .is_some_and(|s| from.xz().distance(s.center) > s.radius)
            && self.attack.is_some_and(|a| danger(a.at));
        self.squad = squad;
        if changed {
            self.attack = None;
            self.trip = None;
            self.nav_rest = 0;
            self.nav_failures = 0;
        }
        let Some(site) = squad.site else {
            self.attack_mark(map, from, rank, mark);
            return;
        };
        if !changed && !reroute {
            return;
        }
        let center = Vec3::new(site.center.x, from.y, site.center.y);
        let back = (from - center).normalize_or(Vec3::Z);
        let radius = if site.guard {
            site.radius + 1.5 + 2.5 * (site.slot / 5) as f32
        } else if site.capture && site.slot == 0 && !reroute {
            // Send only the lead runner deeper. Keep the wings spread around the ring.
            site.radius * 0.32
        } else {
            site.radius * 0.55
        };
        let turns = [0., -1.25, 1.25, -2.5, 2.5];
        let candidate = (0..turns.len())
            .filter_map(|i| {
                let angle = turns[(site.slot + i) % turns.len()];
                let p = center + Quat::from_rotation_y(angle) * back * radius;
                let at =
                    p.with_y(landing(map, p + Vec3::Y).or_else(|| map.surface_height(p.x, p.z))?);
                (map.in_bounds(at) && map.fits(at + Vec3::Y * 0.02, STAND_HEIGHT))
                    .then_some((i, at))
            })
            .min_by_key(|(i, at)| {
                (
                    reroute && danger(*at),
                    squad.loss.is_some_and(|p| at.distance_squared(p) < 16.),
                    *i,
                )
            })
            .map(|(_, at)| Attack { mark: center, at });
        if reroute {
            let Some(new) = candidate else {
                return;
            };
            if danger(new.at) {
                return;
            }

            self.trip = None;
            self.edge = None;
        }
        self.attack = candidate;
    }

    /// Follow the newest live mark from our side (#714). Pick the approach
    /// once, so it stays put as we move or a teammate respawns. A mark is
    /// an order to move, never a sighting that could trigger a shot.
    fn attack_mark(&mut self, map: &Range, from: Vec3, rank: usize, mark: Option<Vec3>) {
        if self.attack.map(|a| a.mark) == mark {
            return;
        }
        self.trip = None;
        self.nav_rest = 0;
        self.nav_failures = 0;
        self.attack = mark.map(|mark| {
            // Fan out on the near side, in rows of five. Try the other
            // approaches if the preferred flank has no footing.
            let back = (from - mark).with_y(0.).normalize_or_zero();
            let mut angles = [0., -0.85, 0.85, -1.5, 1.5];
            let slot = rank % angles.len();
            angles.swap(0, slot);
            let radius = 3. + 2. * (rank / angles.len()) as f32;
            let at = angles
                .into_iter()
                .find_map(|turn| {
                    let p = mark + Quat::from_rotation_y(turn) * back * radius;
                    let feet = p.with_y(landing(map, p + Vec3::Y)?);
                    (map.in_bounds(feet) && map.fits(feet, STAND_HEIGHT)).then_some(feet)
                })
                .unwrap_or(mark);
            Attack { mark, at }
        });
    }

    fn partner(&self) -> Option<&Mate> {
        let id = self.partner?;
        self.mates.iter().find(|m| m.id == id)
    }

    // Watch a partner's advance. Once they pause after moving several
    // metres, pass on our side of their lane and cover the next stretch.
    fn bound_step(&mut self, map: &Range, nav: &mut Nav, me: &Player) -> Option<Vec3> {
        let mate = *self.partner()?;
        let b = &mut self.bound;
        if self.tick.is_multiple_of(16) {
            let at = mate.feet;
            let step = (at - b.sample.replace(at).unwrap_or(at)).with_y(0.);
            let len = step.length();
            if len > 3. {
                *b = Bound::default();
            } else if len > 0.22 {
                let dir = step / len;
                if dir.dot(b.heading) < 0.7 {
                    b.distance = 0.;
                }
                b.heading = dir;
                b.distance += len;
                b.stopped = 0;
                b.goal = None;
            } else {
                b.stopped = b.stopped.saturating_add(1);
            }
        }
        if let Some((goal, until)) = b.goal {
            if self.tick < until && me.feet.distance_squared(goal) > 0.64 {
                return Some(goal);
            }
            b.goal = None;
        }
        if b.stopped != 2 || b.distance < 2.5 || !self.tick.is_multiple_of(16) {
            return None;
        }
        b.distance = 0.;
        let dir = b.heading;
        let delta = me.feet - mate.feet;
        if delta.dot(dir) > 1. || delta.length_squared() > 64. {
            return None;
        }
        let side = dir.cross(Vec3::Y);
        let side = if delta.dot(side) < 0. { -side } else { side };
        let goal = mate.feet + dir * 3.5 + side * 2.5;
        // A player can look sideways while walking. Both ends of the
        // bound must stay on the same side of their actual firing lane.
        if let Some((eye, look)) = mate.sight {
            let right = look.cross(Vec3::Y).normalize_or_zero();
            let offset = (me.feet - eye).dot(right);
            if offset.abs() < 1.25 || (goal - eye).dot(right) * offset.signum() < 1.65 {
                return None;
            }
        }
        let path = (goal - me.feet).with_y(0.).normalize_or_zero();
        if path.cross(delta).y.abs() < 1.05 || !nav.clear(map, me.feet, goal) {
            return None;
        }
        b.goal = Some((goal, self.tick + 160));
        Some(goal)
    }

    /// Keep within supporting distance of the pair partner on a loose
    /// leash: close in when they are far off or have been out of sight for
    /// a moment, not each time they turn a corner, and stop short of them.
    fn regroup(&mut self, map: &Range, me: &Player) -> Option<Vec3> {
        let mate = *self.partner()?;
        let at = mate.feet;
        if mate.holding && me.feet.distance_squared(at) < 20. * 20. {
            self.regrouping = false;
            return None;
        }
        let delta = at + Vec3::Y * (mate.height * 0.75) - me.eye();
        let hidden = delta.length_squared() > 1.
            && map
                .ray(me.eye(), delta.normalize(), delta.length())
                .is_some();
        self.partner_hidden = if hidden {
            self.partner_hidden.saturating_add(1)
        } else {
            0
        };
        // Leave space for the point player to turn and retreat. An escort
        // keeps close to its human; a bot pair keeps a looser leash.
        let (far, near, patience) = if self.escorting {
            (10., 5., 0)
        } else {
            (LEASH.0, LEASH.1, LEASH_HIDDEN)
        };
        let radius: f32 = if self.regrouping { near } else { far };
        self.regrouping = me.feet.distance_squared(at) > radius.powi(2)
            || if self.regrouping {
                hidden
            } else {
                self.partner_hidden > patience
            };
        self.regrouping.then_some(at)
    }

    /// The patrol goal shared with teammates.
    pub fn goal(&self) -> Option<Vec3> {
        self.patrol_to
    }

    /// Watching from a raised position.
    pub fn holding(&self) -> bool {
        self.watch.is_some_and(|w| w.until.is_some())
    }

    fn drop_watch(&mut self, intel: Option<&mut crate::intel::Intel>, rest: f32, left: bool) {
        let Some(w) = self.watch.take() else {
            return;
        };
        if let Some(intel) = intel {
            intel.release(w.at, self.key, rest);
        }
        if left {
            self.left_post = Some((w.at, self.tick.wrapping_add(LEFT_POST_TICKS)));
        }
        if self
            .patrol_to
            .is_some_and(|p| p.distance_squared(w.at) < 1.)
        {
            self.patrol_to = None;
        }
    }

    /// Walk to the claimed raised position, then watch from it for a few
    /// seconds, sweeping the open side. Returns the standing order while
    /// the watch lasts. A fight or a hit there ends it early, and the team
    /// stays off the position for a while afterwards.
    fn keep_watch(
        &mut self,
        intel: Option<&mut crate::intel::Intel>,
        me: &Player,
    ) -> Option<(Vec2, bool)> {
        let mut w = self.watch?;
        let Some(intel) = intel else {
            self.watch = None;
            return None;
        };
        let now = intel.tick;
        if w.spent || w.until.is_some_and(|u| now >= u) {
            let rest = if w.spent {
                WATCH_SPENT_REST
            } else {
                WATCH_REST
            };
            self.drop_watch(Some(intel), rest, true);
            return None;
        }
        let there = (w.at - me.feet).with_y(0.).length() < 0.9 && (w.at.y - me.feet.y).abs() < 1.;
        if w.until.is_none() {
            if !there {
                if self.patrol_to.is_none_or(|p| p.distance_squared(w.at) > 1.) {
                    self.drop_watch(Some(intel), 0., false);
                } else {
                    intel.claim(w.at, self.key);
                }
                return None;
            }
            let secs = WATCH_SECS.0 + (WATCH_SECS.1 - WATCH_SECS.0) * self.rand();
            w.until = Some(now.wrapping_add((secs / DT) as u32));
            intel.claim(w.at, self.key);
            self.watch = Some(w);
        }
        let base = (-w.look.x).atan2(-w.look.z);
        self.patrol_yaw = base + 0.75 * (self.tick as f32 * DT * 1.6).sin();
        Some((Vec2::ZERO, false))
    }

    /// The enemies this bot saw on its last tick, to call out to its team.
    pub fn callouts(&self) -> impl Iterator<Item = Callout> + '_ {
        self.memories.iter().filter(|m| m.visible).map(|m| Callout {
            enemy: m.id,
            feet: m.feet,
            height: m.height,
        })
    }

    /// The enemy this bot fought in plain sight on its last tick.
    pub fn engaging(&self) -> Option<u64> {
        self.engaging
    }

    /// The enemy this bot is working round.
    pub fn flanking(&self) -> Option<u64> {
        self.flank.as_ref().filter(|f| !f.reached).map(|f| f.enemy)
    }

    /// Where to walk to come at `enemy` from the side, while a teammate
    /// fights them from the front: [`FLANK_RANGE`] from the enemy, swung
    /// [`FLANK_ANGLE`] round from the teammate's line on this bot's side of
    /// it. None for a skill 1 bot, with no teammate fighting the enemy, and
    /// once there.
    fn flank_point(&mut self, map: &Range, me: &Player, enemy: &Memory) -> Option<Vec3> {
        if self.skill < 2 {
            return None;
        }
        if self.flank.as_ref().is_none_or(|f| {
            f.enemy != enemy.id || f.threat.distance_squared(enemy.feet) > REPLAN * REPLAN
        }) {
            self.flank = None;
            // Leave someone on the direct approach rather than sending
            // every supporting bot around the same corner.
            if self.mates.iter().any(|m| m.flanking == Some(enemy.id)) {
                return None;
            }
            let mate = self.mates.iter().find(|m| m.engaging == Some(enemy.id))?;
            let from_mate = (mate.feet - enemy.feet).with_y(0.).normalize_or_zero();
            let mine = (me.feet - enemy.feet).with_y(0.);
            if from_mate == Vec3::ZERO {
                return None;
            }
            let side = if from_mate.cross(mine).y >= 0. {
                1.
            } else {
                -1.
            };
            // Prefer the near wing, but try a tighter angle and the other
            // wing if the nominal post is inside a wall or already occupied.
            let point = [side, side * 0.7, -side, -side * 0.7]
                .into_iter()
                .enumerate()
                .filter_map(|(rank, turn)| {
                    let at = enemy.feet
                        + Quat::from_rotation_y(turn * FLANK_ANGLE) * from_mate * FLANK_RANGE;
                    let floor = map.ray(at + Vec3::Y * 3., Vec3::NEG_Y, 6.)?;
                    let post = at.with_y(floor.point.y);
                    (floor.normal.y > WALKABLE_NORMAL_Y
                        && map.in_bounds(post)
                        && map.fits(post + Vec3::Y * 0.02, STAND_HEIGHT)
                        && self
                            .mates
                            .iter()
                            .all(|m| m.feet.distance_squared(post) > TEAM_SPACE * TEAM_SPACE))
                    .then_some(())?;
                    // Prefer a usable firing angle over an empty dead end.
                    // This tests geometry at the reported position only.
                    let eye = enemy.feet + Vec3::Y * (enemy.height - 0.12);
                    let exposed = |p: Vec3| {
                        let d = p + Vec3::Y * 1.25 - eye;
                        d.length_squared() > 1e-4
                            && map.ray(eye, d.normalize(), d.length()).is_none()
                    };
                    // Use the approach as a tie breaker within a wing. Two
                    // exposed samples can outweigh one rank, never two.
                    let risk = [0.33, 0.66]
                        .into_iter()
                        .filter(|&t| exposed(me.feet.lerp(post, t)))
                        .count();
                    // Cheap straight-line approach estimate. Only reconsider a post on
                    // new loss information, never every tick or when the warning expires.
                    let danger = self
                        .squad
                        .loss
                        .is_some_and(|p| post.distance_squared(p) < 25.);
                    Some(((!exposed(post), danger, rank * 3 + risk * 2), post))
                })
                .min_by_key(|&(key, _)| key)?
                .1;
            self.flank = Some(Flank {
                enemy: enemy.id,
                threat: enemy.feet,
                point,
                reached: false,
            });
        }
        let flank = self.flank.as_mut()?;
        if (flank.point - me.feet).with_y(0.).length() < 1.5 {
            flank.reached = true;
        }
        (!flank.reached).then_some(flank.point)
    }

    /// The human this bot escorts.
    fn escorted(&self) -> Option<&Mate> {
        self.partner().filter(|_| self.escorting)
    }

    fn check_doorway(&mut self, map: &Range, me: &Player) {
        let Some(human) = self
            .escorted()
            .copied()
            .filter(|h| self.attack.is_none() && h.feet.distance_squared(me.feet) < 12. * 12.)
        else {
            self.doorway = None;
            return;
        };
        if self.tick < self.next_door_scan {
            return;
        }
        self.next_door_scan = self.tick + 16;
        self.doorway = door_post(map, human).filter(|post| {
            self.mates
                .iter()
                .all(|m| m.feet.distance_squared(post.at) > 1.)
        });
    }

    /// Where an escort covers `threat` from a second angle beside its human
    /// (#696). A post is kept while the human moves, until the threat moves
    /// on, or the human's move leaves too narrow an angle or puts the post
    /// in their way. None when not escorting and when no post is to be had.
    fn crossfire(
        &mut self,
        map: &Range,
        nav: &mut Nav,
        me: &Player,
        threat: &Memory,
    ) -> Option<Vec3> {
        let human = *self.escorted()?;
        if let Some(post) = self.post
            && post.threat == threat.id
            && post.threat_at.distance(threat.feet) <= REPLAN
            && post_holds(human.feet, threat.feet, post.at)
        {
            return Some(post.at);
        }
        self.post = None;
        if self.tick < self.next_post {
            return None;
        }
        self.next_post = self.tick + 32;
        let at = crossfire_post(map, nav, me.feet, human.feet, threat.feet, threat.height)?;
        self.post = Some(Post {
            threat: threat.id,
            threat_at: threat.feet,
            at,
        });
        Some(at)
    }

    /// Whether this bot keeps its distance from `threat`: an enemy it has
    /// seen, while it is neither escorting, under orders nor flanking.
    fn may_stand_off(&self, threat: &Memory) -> bool {
        !self.escorting
            && self.attack.is_none()
            && threat.last_visual.is_some()
            && self.flanking().is_none()
    }

    /// Where a bot that has come within [`CROSSFIRE_NEAR`] of an enemy it
    /// has seen fights them from instead: a post at least that far off,
    /// towards the weapon's `desired_distance`, in sight of the enemy's
    /// last known position and preferably behind low cover. With a teammate
    /// already fighting or working round the enemy, the post makes a
    /// crossfire with them as an escort's does ([`crossfire_post`]); alone,
    /// it swings up to [`CROSSFIRE_MAX`] either way from the bot's own line.
    /// The post is held until
    /// the enemy moves on or comes close to it. None for escorts, bots
    /// under orders or flanking, and with no post to be had, as in a small
    /// room.
    fn stand_off(
        &mut self,
        map: &Range,
        nav: &mut Nav,
        me: &Player,
        threat: &Memory,
        params: &Params,
    ) -> Option<Vec3> {
        if !self.may_stand_off(threat) {
            return None;
        }
        let covering: Vec<Vec3> = self
            .mates
            .iter()
            .filter(|m| m.engaging == Some(threat.id) || m.flanking == Some(threat.id))
            .map(|m| m.feet)
            .collect();
        if let Some(post) = self.post
            && post.threat == threat.id
            && post.threat_at.distance(threat.feet) <= REPLAN
            && (post.at - threat.feet).xz().length() >= CROSSFIRE_NEAR - 2.
            && covering
                .iter()
                .all(|&m| post_clear(m, threat.feet, post.at))
        {
            // Twice a second, check the post is still a straight walk: a
            // dash to cover can leave the bot somewhere it is not.
            if self.tick < self.next_post || (post.at - me.feet).xz().length() < POST_REACHED {
                return Some(post.at);
            }
            if nav.clear(map, me.feet, post.at) {
                self.next_post = self.tick + 32;
                return Some(post.at);
            }
        }
        self.post = None;
        if (threat.feet - me.feet).xz().length() >= CROSSFIRE_NEAR || self.tick < self.next_post {
            return None;
        }
        self.next_post = self.tick + 32;
        let far = params.desired_distance.clamp(CROSSFIRE_NEAR, CROSSFIRE_FAR);
        let rings = [CROSSFIRE_NEAR, (CROSSFIRE_NEAR + far) / 2., far];
        // Backing off, not walking past the enemy to the far side.
        let pass_off = (threat.feet - me.feet).xz().length() - 0.5;
        let mate = covering.iter().copied().min_by(|a, b| {
            a.distance_squared(me.feet)
                .total_cmp(&b.distance_squared(me.feet))
        });
        let fan = match mate {
            Some(mate) => Fan {
                from: mate,
                swing: (CROSSFIRE_MIN, CROSSFIRE_MAX),
                aim: Some(CROSSFIRE_ANGLE),
                rings,
                short: STAND_OFF_SHORT,
                walk_from: None,
                pass_off,
            },
            None => Fan {
                from: me.feet,
                swing: (0., CROSSFIRE_MAX),
                aim: None,
                rings,
                short: STAND_OFF_SHORT,
                walk_from: None,
                pass_off,
            },
        };
        let at = fan_post(
            map,
            nav,
            me.feet,
            threat.feet,
            threat.height,
            &fan,
            &covering,
        )?;
        self.post = Some(Post {
            threat: threat.id,
            threat_at: threat.feet,
            at,
        });
        Some(at)
    }

    /// Whether a teammate stands within [`FRIENDLY_CLEARANCE`] of the line
    /// of fire from `eye` along `dir`, out to `range`.
    fn mate_in_line(&self, eye: Vec3, dir: Vec3, range: f32) -> bool {
        self.mates.iter().any(|m| {
            let body = (m.feet + Vec3::Y * 0.3, m.feet + Vec3::Y * (m.height - 0.1));
            let (on_line, on_body) =
                crate::shot_trace::closest(eye, eye + dir * range, body.0, body.1);
            on_line.distance(on_body) < FRIENDLY_CLEARANCE
        })
    }

    /// Reserve a strip in front of a human even before the first shot.
    /// Brake lateral approaches early, step out if already in it. Keep
    /// the ordinary drop check after this steering correction.
    fn yield_sightline(&self, map: &Range, me: &Player, yaw: f32, movement: Vec2) -> Vec2 {
        let facing = Quat::from_rotation_y(yaw);
        let planned = facing * Vec3::new(movement.x, 0., movement.y);
        let mut best = 1.65;
        let mut result = movement;
        for mate in &self.mates {
            let Some((eye, dir)) = mate.sight else {
                continue;
            };
            let delta = me.feet - eye;
            let flat = dir.with_y(0.);
            let along = delta.dot(flat) / flat.length_squared().max(0.001);
            if !(0.0..=24.).contains(&along) {
                continue;
            }
            let hit_y = dir.y * along - delta.y;
            let right = flat.cross(Vec3::Y).normalize_or_zero();
            let offset = delta.dot(right);
            if offset.abs() >= best
                || !(-0.15..=me.height + 0.15).contains(&hit_y)
                || map.ray(eye, dir, along).is_some()
            {
                continue;
            }
            let away = if offset.abs() < 0.05 {
                right * self.strafe_sign
            } else {
                right * offset.signum()
            };
            let across = planned.dot(away);
            let push = if offset.abs() < 1.05 { 1. } else { 0. };
            if across >= push {
                continue;
            }
            let desired = planned + away * (push - across);
            let mut step = self.avoid_obstacles(map, me, desired.normalize_or_zero());
            if step.dot(away) < -0.01 {
                step = Vec3::ZERO;
            }
            result = (facing.inverse() * step).xz() * desired.length().min(1.);
            best = offset.abs();
        }
        result
    }

    /// The bot's input for this tick. Routes are planned on `nav`, which all
    /// bots on `map` share; call [`Nav::begin_tick`] once per tick first.
    pub fn think(
        &mut self,
        map: &Range,
        nav: &mut Nav,
        me: &Player,
        opponents: &[(u64, &Player)],
    ) -> Input {
        self.think_with(map, nav, None, me, opponents)
    }

    /// [`Bot::think`] with what the team has learned about the map, which
    /// steers patrols to areas nobody has checked and onto raised positions.
    pub(crate) fn think_with(
        &mut self,
        map: &Range,
        nav: &mut Nav,
        intel: Option<&mut crate::intel::Intel>,
        me: &Player,
        opponents: &[(u64, &Player)],
    ) -> Input {
        self.tick = self.tick.wrapping_add(1);
        let params = kit::params_with(self.skill, me.arm());
        let magazine = me.arm().specs().capacity;
        self.suppression *= (-DT / SUPPRESSION_FADE).exp();
        let shaken = self.shaken();

        self.update_memories(map, me, opponents);
        self.check_doorway(map, me);
        let target = self.pick_target(me).cloned();
        if let Some(t) = target.as_ref().filter(|t| t.visible) {
            if self
                .frag_watch
                .is_none_or(|(id, at, _)| id != t.id || at.distance_squared(t.feet) > 2.25)
            {
                self.frag_watch = Some((t.id, t.feet, self.tick));
            }
        } else {
            self.frag_watch = None;
        }
        // Switching to another soldier means finding them in the sights and
        // deciding again, even one already known (#238).
        let switched = target.as_ref().map(|t| t.id);
        if switched.is_some() && switched != self.target {
            if self.target.is_some()
                && let Some(m) = self.memories.iter_mut().find(|m| Some(m.id) == switched)
            {
                m.reassess = m.reassess.max(params.reaction);
            }
            self.target = switched;
        }

        self.move_unsettle = settle_toward(self.move_unsettle, gait_unsteadiness(me));
        let (desired_yaw, desired_pitch, aim_point, los, dist) =
            self.aim_target(me, target.as_ref(), &params);
        // An explicit squad mark may be on the wall itself.
        let (desired_yaw, desired_pitch) = if los || (target.is_none() && self.attack.is_some()) {
            (desired_yaw, desired_pitch)
        } else {
            open_sightline(map, me, desired_yaw, desired_pitch)
        };
        // Each step sways the muzzle, whatever the bot's skill (#540). Like
        // recoil climb, the sway is not something the bot waits out: it
        // fires on its sense of the aim, so rounds leave mid-sway.
        let step = self.tick as f32 * DT * std::f32::consts::TAU * GAIT_HZ;
        let sway = self.move_unsettle * MOVE_SWAY * Vec2::new(step.sin(), 0.6 * (2. * step).sin());
        let climb = self.recoil_climb(me, &params) + sway;
        let (desired_yaw, desired_pitch) = (desired_yaw + climb.x, desired_pitch + climb.y);

        let max_delta = params.turn_rate * DT;
        let (yaw, pitch) = if !los && self.turn_delay > 0.0 {
            self.turn_delay = (self.turn_delay - DT).max(0.0);
            (me.yaw, me.pitch)
        } else {
            self.turn_delay = 0.0;
            // Looking up while turning shares the same angular speed budget.
            let delta = Vec2::new(angle_delta(me.yaw, desired_yaw), desired_pitch - me.pitch)
                .clamp_length_max(max_delta);
            let yaw = me.yaw + delta.x;
            let pitch = (me.pitch + delta.y).clamp(-1.47, 1.47);
            (yaw, pitch)
        };
        let yaw_step = angle_delta(me.yaw, yaw).abs();
        self.turn_unsettle = (self.turn_unsettle * (-3.2 * DT).exp() + yaw_step * 0.45).min(0.65);

        let forward = forward_vec(yaw, pitch);
        let to_aim = (aim_point - me.eye()).normalize_or_zero();
        // The bot judges its aim as if the climb were not there: mid-burst a
        // shooter does not notice the muzzle rising until the burst ends.
        let meant = forward_vec(yaw - climb.x, pitch - climb.y);
        let cos = meant.dot(to_aim).clamp(-1.0, 1.0);
        let aim_err = cos.acos();

        // Angle-based reassessment only counts down once the bot has finished
        // turning onto the visible target — never while still spinning (#124).
        let on_target = los
            && target.as_ref().is_some_and(|t| t.aim_at.is_some())
            && aim_err <= params.fire_cone.max(0.14);
        if let Some(t) = target.as_ref()
            && let Some(m) = self.memories.iter_mut().find(|m| m.id == t.id)
        {
            // A radio cue can direct a turn, but cannot pre-pay the time
            // needed to identify the target at the end of that turn.
            if !los && (m.last_visual.is_none() || yaw_offset(me.yaw, m.feet - me.feet) > 1.2) {
                let bearing = m.feet - me.feet;
                m.reassess = m.reassess.max(reassess_delay(
                    &params,
                    yaw_offset(me.yaw, bearing),
                    bearing.length(),
                ));
            }
            if on_target {
                // Under fire, deciding to take the shot takes longer.
                m.reassess = (m.reassess - DT * (1. - 0.5 * shaken.min(1.))).max(0.0);
            }
            self.reaction = m.reassess;
        } else {
            self.reaction = params.reaction;
        }
        let ads_ready = me.ads > 0.6 || dist < 10.0;
        // Gradual range limit past `engage_range` instead of a hard cut-off (#125):
        // fire cone tightens relative to range-scaled noise and long-range shots
        // become sparser and less accurate.
        let over_range = (dist - params.engage_range).max(0.0);
        let range_fire_chance = 1.0 / (1.0 + (over_range / 18.0).powi(2));
        let in_range_gate = over_range <= 0.0 || (self.signed() * 0.5 + 0.5) < range_fire_chance;
        let effective_cone = params.fire_cone * (1.0 + (dist / 80.0).min(0.8));
        // In sight is not enough: a round from the muzzle must clear cover.
        let clear = target
            .as_ref()
            .is_some_and(|t| t.visible && t.aim_at.is_some());
        let want_fire = clear
            && self.reaction <= 0.0
            && me.ammo > 0
            && me.reload <= 0.0
            && aim_err < effective_cone
            && ads_ready
            && in_range_gate;
        // Covering fire: keep a target that just went out of sight pinned
        // while a teammate works round it.
        let suppress = !los
            && self.reaction <= 0.
            && self.skill >= 3
            && target.as_ref().is_some_and(|t| {
                t.last_visual
                    .is_some_and(|seen| self.tick.wrapping_sub(seen) as f32 * DT <= SUPPRESS_SECS)
                    && self.mates.iter().any(|m| m.flanking == Some(t.id))
                    && pins_cover(map, me.eye(), t)
            })
            && me.ammo >= magazine / 2
            && me.reload <= 0.0
            && aim_err < params.fire_cone * 2.;
        let fire = self.burst_tick(want_fire || suppress, &params)
            && !self.mate_in_line(me.eye(), forward, dist.max(1.) + 2.);
        self.engaging = target.as_ref().filter(|t| t.visible).map(|t| t.id);
        // Once contact is made, teammates can coordinate on engagement
        // instead of suppressing for a flank that is no longer underway.
        if self.engaging.is_some() {
            self.flank = None;
        }

        let aim = matches!(target.as_ref(), Some(m) if m.visible) && me.reload <= 0.0;
        let reload =
            me.reload <= 0.0 && me.ammo < magazine.min(20) && (me.ammo == 0 || (!los && !suppress));

        let wounded = me.health.hits > self.hits;
        self.hits = me.health.hits;
        // A fight or a hit gives a raised position away.
        if let Some(w) = &mut self.watch
            && (wounded || self.engaging.is_some())
        {
            w.spent = true;
        }
        if self.cover.is_none()
            && self.tick >= self.next_cover
            && (wounded || shaken > PINNED || me.ammo == 0 || (fire && self.burst_remaining == 0))
            && let Some(enemy) = target.as_ref()
        {
            self.next_cover = self.tick + 64;
            let eye = enemy.feet + Vec3::Y * (enemy.height - 0.12);
            let other = self
                .memories
                .iter()
                .filter(|m| m.id != enemy.id && m.visible)
                .min_by(|a, b| {
                    a.feet
                        .distance_squared(me.feet)
                        .total_cmp(&b.feet.distance_squared(me.feet))
                })
                .map(|m| m.feet + Vec3::Y * (m.height - 0.12));
            // Avoid long exposed runs when a bot has little health or support.
            let reach = if me.health.hp <= 50 || self.squad.numbers.is_lt() {
                3. * COVER_SPACING
            } else {
                COVER_REACH
            };
            if let Some(site) = find_cover(map, nav, me.feet, eye, other, reach) {
                self.cover = Some(Cover {
                    hide: site.at,
                    low: site.low,
                    expose: me.feet,
                    deadline: self.tick + 180,
                    hold_until: None,
                });
            }
        }
        let mut peek = 0;
        let mut duck = false;
        let mut holding = false;
        let mut movement_override = None;
        if let Some(cover) = &mut self.cover {
            let to_hide = (cover.hide - me.feet).with_y(0.);
            let to_open = (cover.expose - me.feet).with_y(0.);
            if cover.hold_until.is_none() && to_hide.length() < 0.45 {
                cover.hold_until = Some(self.tick + 64);
            }
            // A pinned bot waits for the fire to slacken before it peeks.
            let returning = cover
                .hold_until
                .is_some_and(|t| self.tick >= t && me.reload <= 0. && shaken <= PINNED);
            // Fire keeps a pinned bot down past the usual deadline. Once it
            // stops, suppression fades within a few seconds.
            if cover.hold_until.is_some() && shaken > PINNED {
                cover.deadline = cover.deadline.max(self.tick + 32);
            }
            if self.tick >= cover.deadline || (returning && to_open.length() < 0.4) {
                self.cover = None;
                self.next_cover = self.tick + 80;
            } else {
                holding = cover.hold_until.is_some() && !returning;
                // Behind cover that hides it standing, the bot stays up.
                duck = holding && cover.low;
                let mut goal = if returning { to_open } else { to_hide };
                // Approach the edge in a lean and stop the instant the muzzle
                // clears it. The original deadline also bounds a blocked peek.
                if returning && !cover.low && dist > 4. {
                    let side =
                        (cover.expose - cover.hide).dot(Quat::from_rotation_y(yaw) * Vec3::X);
                    if side.abs() > 0.25 {
                        peek = if side > 0. { 1 } else { -1 };
                        if clear {
                            goal = Vec3::ZERO;
                        } else {
                            goal = goal.clamp_length_max(0.55);
                        }
                    }
                }
                let local =
                    Quat::from_rotation_y(yaw).inverse() * (goal * 1.6).clamp_length_max(1.);
                movement_override =
                    Some((Vec2::new(local.x, local.z), !holding && goal.length() > 1.2));
            }
        }
        // A dash into cover stays a dash.
        let pace = if movement_override.is_none() {
            self.contact_pace(me, target.as_ref())
        } else {
            Pace::Run
        };
        let (movement, jog) = match movement_override {
            Some(order) => order,
            // Hold the position while covering a teammate.
            None if suppress => (Vec2::ZERO, false),
            None => self.move_decision(map, nav, intel, me, target.as_ref(), &params),
        };
        let jog = jog && pace == Pace::Run;
        self.creeping = pace == Pace::Creep;
        let shuffle = pace == Pace::Creep;
        let ready = pace != Pace::Run && me.reload <= 0.;
        let movement = self.yield_sightline(map, me, yaw, movement);
        let movement = self.keep_footing(map, me, yaw, movement);
        let movement = self.mind_ladders(map, me, movement);
        // A lower silhouette is useful only if we can still shoot over
        // the obstacle. Keep objective runners moving at their normal pace.
        if clear
            && !jog
            && (dist > 7. || shaken > PINNED)
            && self.cover.is_none()
            && self.squad.site.is_none_or(|s| s.guard)
            && let Some(t) = target.as_ref()
        {
            let from = me.feet + Vec3::Y * (KNEEL_HEIGHT - 0.25);
            let d = t.feet + Vec3::Y * t.height * 0.55 - from;
            duck = map.ray(from, d.normalize(), d.length()).is_none();
        }
        // Closing on a known contact, the rifle comes up before they appear.
        // A bolt stroke drops the scope; let go of the aim to raise it again.
        let aim = (aim || ready) && !jog && !me.rechamber;
        let reload = reload || (holding && me.ammo < magazine * 3 / 5 && me.reload <= 0.);
        let fire = fire && !holding && !jog;
        self.held = if fire { self.held + DT } else { 0. };
        // Open a shut door the bot walks towards and looks at, as the server
        // checks a player's use of a door (#270).
        let interact = movement.y < 0. && map.door_for(me).is_some_and(|d| !map.doors()[d].opening);
        self.last_aim = Some(Vec2::new(yaw, pitch));
        let threat = target.as_ref().filter(|t| t.visible).map(|_| dist);
        let switch = kit::weapon_choice(me, threat);
        let reload = reload && switch.is_none();

        Input {
            respawn: false,
            seq: 0,
            movement,
            yaw,
            pitch,
            peek,
            jump: false,
            duck,
            prone: false,
            jog,
            shuffle,
            aim,
            fire,
            reload,
            calibration: false,
            throw: false,
            switch,
            // Bots act on the live server state: nothing to rewind.
            shown: None,
            interact,
            noclip: false,
            torch: false,
        }
    }

    /// Register a gunshot fired from `source`. The bot learns roughly where
    /// it came from, never an exact target: bearing and range errors grow with
    /// distance and through solid cover, which also halves how far it carries.
    pub fn hear(&mut self, map: &Range, me: &Player, shooter: u64, source: Vec3) {
        self.hear_shot(map, me, shooter, source, 1.);
    }

    /// A gunshot that carries `share` of the usual distance, less for a
    /// suppressed rifle.
    pub fn hear_shot(&mut self, map: &Range, me: &Player, shooter: u64, source: Vec3, share: f32) {
        self.hear_sound(map, me, shooter, source, HEARING_RANGE * share);
    }

    pub(crate) fn hear_step(
        &mut self,
        map: &Range,
        me: &Player,
        id: u64,
        source: Vec3,
        radius: f32,
    ) {
        if me.eye().distance_squared(source) > radius * radius {
            return;
        }
        // Don't redirect suppressive fire from a recent visual contact.
        if self.memories.iter().any(|m| {
            m.id == id
                && m.last_visual
                    .is_some_and(|seen| self.tick.wrapping_sub(seen) as f32 * DT <= SUPPRESS_SECS)
        }) {
            return;
        }
        self.hear_sound(map, me, id, source, radius);
    }

    fn hear_sound(&mut self, map: &Range, me: &Player, source_id: u64, source: Vec3, radius: f32) {
        let eye = me.eye();
        let to = source - eye;
        let distance = to.length();
        if distance > radius {
            return;
        }
        let muffled = distance > 0.5 && map.ray(eye, to / distance, distance * 0.995).is_some();
        let reach = if muffled { 0.5 } else { 1. } * radius;
        if distance > reach || self.memories.iter().any(|m| m.id == source_id && m.visible) {
            return;
        }
        let ear = 1.25 - 0.125 * self.skill as f32;
        let spread = (0.06 + 0.002 * distance + if muffled { 0.3 } else { 0. }) * ear;
        let bearing = spread * self.signed();
        let scale = 1. + (if muffled { 0.4 } else { 0.15 }) * self.signed();
        let heard = Quat::from_rotation_y(bearing) * to.with_y(0.) * scale;
        let feet = (eye + heard).with_y(me.feet.y);
        let now = self.tick;
        let params = params_for(self.skill);
        let angle = yaw_offset(me.yaw, to);
        // Delay starting the turn when a sound is heard from outside the vision cone (#124).
        if forward_vec(me.yaw, me.pitch).dot(to.normalize_or_zero()) < 0.42
            && !self.memories.iter().any(|m| m.visible)
            && self.turn_delay <= 0.0
        {
            let frac = (angle / std::f32::consts::PI).clamp(0.0, 1.0);
            self.turn_delay = params.hear_delay * (0.4 + 0.6 * frac);
        }
        // Repeated sounds narrow down the estimate.
        if let Some(m) = self.memories.iter_mut().find(|m| m.id == source_id) {
            m.feet = m.feet.lerp(feet, 0.35);
            m.last_tick = now;
            return;
        }
        if self.memories.len() >= MEMORY_CAP {
            return;
        }
        self.memories.push(Memory {
            id: source_id,
            feet,
            height: me.height,
            last_tick: now,
            last_visual: None,
            visible: false,
            reassess: reassess_delay(&params, angle, distance),
            tracked: feet,
            aim_at: None,
        });
    }

    pub(crate) fn frag_target(&self) -> Option<Vec3> {
        let (_, at, since) = self.frag_watch?;
        (self.tick.wrapping_sub(since) >= 48 && self.reaction <= 0. && self.cover.is_none())
            .then_some(at)
    }

    fn update_memories(&mut self, map: &Range, me: &Player, opponents: &[(u64, &Player)]) {
        let now = self.tick;
        self.memories.retain(|m| {
            let age = (now.saturating_sub(m.last_tick)) as f32 * DT;
            age < FORGET_SECS
        });
        for m in &mut self.memories {
            m.visible = false;
        }
        let eye = me.eye();
        let muzzle = eye + me.rot() * me.barrel();
        let params = params_for(self.skill);
        let forward = forward_vec(me.yaw, me.pitch);
        for (id, opp) in opponents {
            if opp.health.hp == 0 {
                self.memories.retain(|m| m.id != *id);
                self.spotting.retain(|s| s.id != *id);
                continue;
            }
            let toward = opp.eye() - eye;
            let dist = toward.length();
            let Some(spot_secs) = sighting::spot_secs(
                map,
                sighting::Conditions {
                    smoke: &self.smoke,
                    visibility: self.visibility,
                },
                eye,
                forward,
                &Target::of(opp),
                params.spot_scale,
            ) else {
                continue;
            };
            let known = self.memories.iter_mut().find(|m| m.id == *id);
            // Tolerate a few ticks of silhouette flicker. A real break in
            // sight requires spotting again, even if a friend kept calling.
            let fresh = known
                .as_ref()
                .and_then(|m| m.last_visual)
                .is_none_or(|seen| now.wrapping_sub(seen) > 5);
            if fresh {
                // Small or off-centre opponents require continuous visual detection time (#125).
                if spot_secs > 0.0 {
                    let spotting = if let Some(i) = self.spotting.iter().position(|s| s.id == *id) {
                        &mut self.spotting[i]
                    } else {
                        self.spotting.push(Spotting {
                            id: *id,
                            progress: 0.,
                            last_seen: now,
                        });
                        self.spotting.last_mut().unwrap()
                    };
                    spotting.last_seen = now;
                    if !sighting::build(&mut spotting.progress, DT, spot_secs) {
                        continue;
                    }
                }
                self.spotting.retain(|s| s.id != *id);
            }
            let aim_at = clear_shot(map, muzzle, opp);
            let delay = if fresh {
                reassess_delay(&params, yaw_offset(me.yaw, toward), dist)
            } else {
                0.
            };
            // A narrow head peek needs a more deliberate sight picture.
            // Charge once on exposure, not every frame of a sustained burst.
            let head = aim_at.is_some_and(|h| h > 0.7);
            let precision = if head { 0.20 } else { 0. };
            if let Some(m) = known {
                if fresh {
                    m.tracked = opp.feet;
                    // Include the turn cost from the original cue. Cap it so
                    // repeated peeks cannot stack an unlimited delay.
                    let max_turn = reassess_delay(&params, std::f32::consts::PI, dist);
                    m.reassess = m.reassess.max(delay).min(max_turn) + precision;
                } else if head && m.aim_at.is_none_or(|h| h <= 0.7) {
                    m.reassess = m.reassess.max(precision);
                }
                m.aim_at = aim_at;
                m.tracked = m
                    .tracked
                    .lerp(opp.feet, 1. - (-DT / params.track_lag).exp());
                m.feet = opp.feet;
                m.height = opp.height;
                m.last_tick = now;
                m.last_visual = Some(now);
                m.visible = true;
            } else {
                if self.memories.len() >= MEMORY_CAP
                    && let Some((i, _)) = self
                        .memories
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, m)| m.last_tick)
                {
                    self.memories.swap_remove(i);
                }
                self.memories.push(Memory {
                    id: *id,
                    feet: opp.feet,
                    height: opp.height,
                    last_tick: now,
                    last_visual: Some(now),
                    visible: true,
                    reassess: delay + precision,
                    tracked: opp.feet,
                    aim_at,
                });
            }
        }
        // Decay detection progress for opponents no longer in view/LOS.
        self.spotting
            .retain_mut(|s| s.last_seen == now || sighting::fade(&mut s.progress, DT));
    }

    fn pick_target(&self, me: &Player) -> Option<&Memory> {
        let nearest_visible = self.memories.iter().filter(|m| m.visible).min_by(|a, b| {
            me.feet
                .distance_squared(a.feet)
                .total_cmp(&me.feet.distance_squared(b.feet))
        });
        // Support a partner's fight only with our own clear sight line.
        // Humans do not broadcast targets, so guard their immediate vicinity.
        if let (Some(close), Some(mate)) = (nearest_visible, self.partner()) {
            let distance = me.feet.distance(close.feet);
            if distance > 7. {
                let support = self
                    .memories
                    .iter()
                    .filter(|m| {
                        m.visible
                            && m.aim_at.is_some()
                            && me.feet.distance_squared(m.feet) <= (distance + 6.).powi(2)
                            && (mate.engaging == Some(m.id)
                                || mate.feet.distance_squared(m.feet) < 36.)
                    })
                    .min_by_key(|m| {
                        (
                            mate.engaging != Some(m.id),
                            mate.feet.distance_squared(m.feet) as u32,
                        )
                    });
                if support.is_some() {
                    return support;
                }
            }
        }
        nearest_visible.or_else(|| self.memories.iter().max_by_key(|m| m.last_tick))
    }

    fn aim_target(
        &mut self,
        me: &Player,
        target: Option<&Memory>,
        params: &Params,
    ) -> (f32, f32, Vec3, bool, f32) {
        let (ny, np) = self.aim_noise(params);
        // Rounds cracking past shake the aim as a fast turn does.
        let settle_scale = (1.0 + self.turn_unsettle * 2.2)
            * (1.0 + self.move_unsettle * MOVE_AIM_GAIN)
            * (1.0 + 1.5 * self.shaken());
        let (ny, np) = (ny * settle_scale, np * settle_scale);
        match target {
            Some(mem) if mem.visible => {
                // Seeing any part is not a shot: aim where a round gets past
                // the cover, the head over a wall rather than the chest behind
                // it (#313).
                let aim_point = mem.tracked + Vec3::Y * mem.height * mem.aim_at.unwrap_or(0.55);
                let to = aim_point - me.eye();
                let dist = to.length();
                let dir = if dist > 1e-4 { to / dist } else { Vec3::NEG_Z };
                let range_scale = range_aim_scale(dist, params);
                let yaw = (-dir.x).atan2(-dir.z) + ny * range_scale;
                let pitch = dir.y.clamp(-1.0, 1.0).asin() + np * range_scale;
                (yaw, pitch, aim_point, true, dist)
            }
            Some(mem) => {
                let aim_point = mem.feet + Vec3::Y * mem.height * 0.55;
                let to = aim_point - me.eye();
                let yaw = (-to.x).atan2(-to.z);
                // Level with where they were, ready for covering fire.
                let pitch = (to.y / to.length().max(1e-3)).clamp(-1.0, 1.0).asin();
                (yaw, pitch, aim_point, false, to.length())
            }
            None => {
                let yaw = self
                    .doorway
                    .map(|p| (p.watch - me.feet).xz())
                    .or(self.map_cue)
                    .map_or(self.patrol_yaw, |d| (-d.x).atan2(-d.y));
                (yaw, 0.0, me.eye() + forward_vec(yaw, 0.0), false, 0.0)
            }
        }
    }

    // Extrapolate only a personal, recent sighting. Radio and sound
    // updates invalidate the estimate. Never feed this point into aim.
    fn search_point(&self, map: &Range, mem: &Memory) -> Vec3 {
        if self.skill < 2
            || mem.last_visual != Some(mem.last_tick)
            || self.tick.wrapping_sub(mem.last_tick) > 64
        {
            return mem.feet;
        }
        let step = ((mem.feet - mem.tracked).with_y(0.) * 4.).clamp_length_max(2.);
        let at = mem.feet + step;
        if step.length_squared() > 0.04
            && map.in_bounds(at)
            && map
                .ray(mem.feet + Vec3::Y, step.normalize(), step.length())
                .is_none()
            && let Some(y) = landing(map, at)
            && (y - at.y).abs() <= 0.36
            && map.fits(at.with_y(y + 0.02), STAND_HEIGHT)
        {
            return at.with_y(y);
        }
        mem.feet
    }

    /// Stagger 0.75 s covering windows by runner slot. Only the trailing
    /// runner holds, so two bots cannot wait on each other. Normal firing
    /// checks still decide whether the shot is safe.
    fn cover_advance(&self, feet: Vec3, site: SiteOrder, enemy: u64) -> bool {
        if !(self.tick / 48 + site.slot as u32).is_multiple_of(2) {
            return false;
        }
        let remaining = feet.xz().distance(site.center);
        self.mates.iter().any(|mate| {
            let ahead = mate.feet.xz().distance(site.center);
            ahead > site.radius
                && ahead + 1. < remaining
                && mate.feet.distance_squared(feet) < 12. * 12.
                && mate.engaging != Some(enemy)
        })
    }

    // A bot pair can be together yet far from every human. Rejoin the
    // nearest living human, leaving room to patrol rather than stacking up.
    fn patrol_anchor(&self, feet: Vec3) -> Option<Mate> {
        if !self.squad.team_patrol || self.attack.is_some() || self.escorting {
            return None;
        }
        self.mates
            .iter()
            .filter(|m| m.sight.is_some())
            .copied()
            .min_by(|a, b| {
                a.feet
                    .distance_squared(feet)
                    .total_cmp(&b.feet.distance_squared(feet))
            })
    }

    // One escort stays close. Free teammates search alternating wings
    // while there is no contact or objective and the team isn't outnumbered.
    fn scouting(&self) -> bool {
        self.squad.team_patrol
            && self.scout_slot.is_some()
            && !self.squad.numbers.is_lt()
            && self.attack.is_none()
            && self.squad.site.is_none()
    }

    fn move_decision(
        &mut self,
        map: &Range,
        nav: &mut Nav,
        mut intel: Option<&mut crate::intel::Intel>,
        me: &Player,
        target: Option<&Memory>,
        params: &Params,
    ) -> (Vec2, bool) {
        // Under a quarter of the intended pace counts as stuck: 0.02 m a
        // tick walking, less while shuffling.
        let step = if self.creeping { 0.005 } else { 0.02 };
        let stuck = (me.feet - self.last_feet).length_squared() < step * step;
        // Fight a visible opponent as usual. While the mark is live,
        // advance on it instead of chasing old contacts or regrouping.
        let anchor = self.patrol_anchor(me.feet).map(|m| m.feet);
        let scouting = self.scouting() && target.is_none();
        let radius: f32 = if self.returning_to_team {
            14.
        } else if self.scouting() {
            32.
        } else {
            24.
        };
        self.returning_to_team =
            anchor.is_some_and(|at| at.distance_squared(me.feet) > radius * radius);
        let target =
            target.filter(|m| m.visible || (self.attack.is_none() && !self.returning_to_team));
        let door = self.doorway.filter(|_| !target.is_some_and(|m| m.visible));
        let post = target.filter(|_| door.is_none()).and_then(|mem| {
            self.crossfire(map, nav, me, mem)
                .or_else(|| self.stand_off(map, nav, me, mem, params))
        });
        if target.is_none() {
            self.post = None;
        }
        let human = self.escorted().map(|m| m.feet);
        // Stay together when down a player instead of sending a lone
        // pursuer after a stale sighting. Never override an explicit order.
        let rally = if self.returning_to_team {
            self.patrol_to = None;
            anchor
        } else if self.squad.numbers.is_lt()
            && self.attack.is_none()
            && !self.escorting
            && !target.is_some_and(|m| m.visible)
        {
            self.mates
                .iter()
                .min_by(|a, b| {
                    a.feet
                        .distance_squared(me.feet)
                        .total_cmp(&b.feet.distance_squared(me.feet))
                })
                .filter(|m| m.feet.distance_squared(me.feet) > 100.)
                .map(|m| m.feet)
        } else {
            None
        };
        let bound = if !scouting
            && self.squad.team_patrol
            && self.partner().is_some()
            && target.is_none()
            && self.attack.is_none()
            && door.is_none()
            && rally.is_none()
            && me.reload <= 0.
            && self.skill >= 2
            && !self.partner().is_some_and(|m| m.holding)
        {
            self.bound_step(map, nav, me)
        } else {
            self.bound = Bound::default();
            None
        };
        let destination = match target {
            Some(mem) if mem.visible => None,
            _ if let Some(post) = door => {
                self.flank = None;
                if me.feet.distance_squared(post.at) < 0.45 * 0.45 {
                    self.trip = None;
                    self.last_feet = me.feet;
                    return (Vec2::ZERO, false);
                }
                Some(post.at)
            }
            _ if rally.is_some() => {
                self.flank = None;
                rally
            }
            // An escort covers a known threat from a second angle beside its
            // human, and holds the post while the human moves (#696). A bot
            // too close to an enemy holds its stand-off post the same way.
            Some(_) if let Some(at) = post => {
                if (at - me.feet).with_y(0.).length() < POST_REACHED {
                    self.trip = None;
                    self.last_feet = me.feet;
                    return (Vec2::ZERO, false);
                }
                Some(at)
            }
            Some(mem) if let Some(human) = human => {
                let Some(at) = behind(map, me.feet, human, mem.feet) else {
                    self.trip = None;
                    self.last_feet = me.feet;
                    return (Vec2::ZERO, false);
                };
                Some(at)
            }
            // Close to an enemy it has seen but lost, with no post to stand
            // off to, a bot waits for them to show rather than walk in on
            // them.
            Some(mem)
                if self.may_stand_off(mem)
                    && (mem.feet - me.feet).xz().length() < CROSSFIRE_NEAR =>
            {
                self.trip = None;
                self.last_feet = me.feet;
                return (Vec2::ZERO, false);
            }
            Some(mem) => self.flank_point(map, me, mem).or_else(|| {
                let at = self.search_point(map, mem);
                ((at - me.feet).with_y(0.).length() >= 3.).then_some(at)
            }),
            None => {
                self.flank = None;
                if self.attack.is_some() {
                    self.drop_watch(intel.as_deref_mut(), 5., false);
                }
                let watch = if self.attack.is_none() {
                    self.keep_watch(intel.as_deref_mut(), me)
                } else {
                    None
                };
                if let Some(hold) = watch {
                    self.trip = None;
                    self.last_feet = me.feet;
                    return hold;
                }
                if let Some(attack) = self.attack {
                    if me.feet.distance(attack.at) < POST_REACHED {
                        let dir = attack.mark - me.feet;
                        self.patrol_yaw = (-dir.x).atan2(-dir.z);
                        self.trip = None;
                        self.last_feet = me.feet;
                        return (Vec2::ZERO, false);
                    }
                    Some(attack.at)
                } else if scouting {
                    self.regrouping = false;
                    self.patrol_goal(map, me, intel.as_deref_mut(), None)
                } else if bound.is_some() {
                    bound
                } else if let Some(at) = self.regroup(map, me) {
                    Some(at)
                } else if let Some(lead) = self.partner().copied().filter(|m| m.holding) {
                    // The lead watches from a raised position: search the
                    // ground nearby rather than standing beside them.
                    self.patrol_goal(map, me, intel.as_deref_mut(), Some((lead.feet, 20.)))
                } else if intel.is_some()
                    && let Some(lead) = self.partner().copied()
                    && (self.patrol_to.is_some() || self.scan_ticks >= SCAN_TICKS)
                {
                    // Standing still beside a partner who has stopped too:
                    // move to another spot within supporting distance.
                    self.scan_ticks = 0;
                    self.patrol_goal(
                        map,
                        me,
                        intel.as_deref_mut(),
                        Some((lead.feet, LEASH.0 - 2.)),
                    )
                } else if self
                    .partner()
                    .is_some_and(|m| m.feet.distance_squared(me.feet) >= 2.5 * 2.5)
                {
                    // In support range: scan instead of repeatedly running
                    // away to a patrol spawn and doubling back.
                    self.trip = None;
                    self.scan_ticks = self.scan_ticks.saturating_add(1);
                    if self.bound.distance > 0.
                        && self.bound.stopped < 2
                        && let Some(partner) = self.partner()
                    {
                        let watch = partner.feet + self.bound.heading * 10. - me.feet;
                        self.patrol_yaw = (-watch.x).atan2(-watch.z);
                    } else {
                        self.patrol_dir();
                    }
                    self.last_feet = me.feet;
                    return (Vec2::ZERO, false);
                } else {
                    self.patrol_goal(map, me, intel.as_deref_mut(), None)
                }
            }
        };
        let routed = match destination {
            Some(to) => self.travel(map, nav, me, to, stuck),
            None => {
                self.trip = None;
                None
            }
        };
        if let Some(at) = self.dead_end.take()
            && let Some(intel) = intel
        {
            intel.dead_end(at);
        }
        if let Some((dir, careful)) = routed {
            self.last_feet = me.feet;
            if target.is_none() {
                // Look where it walks, and round the next corner before it
                // gets there.
                let look = self.corner_look(me).unwrap_or(dir);
                self.patrol_yaw = (-look.x).atan2(-look.z);
            }
            let local = Quat::from_rotation_y(me.yaw).inverse() * dir;
            let pace = if careful { 0.5 } else { 1. };
            let movement = Vec2::new(local.x, local.z).clamp_length_max(1.) * pace;
            return (movement, !careful);
        }
        if let Some(post) = door {
            // Do not chase an old contact through the doorway while routing.
            let step =
                self.avoid_obstacles(map, me, (post.at - me.feet).with_y(0.).normalize_or_zero());
            self.last_feet = me.feet;
            return ((Quat::from_rotation_y(me.yaw).inverse() * step).xz(), false);
        }
        let world_dir = match target {
            // Fight from the post rather than drifting off it.
            Some(mem)
                if mem.visible
                    && let Some(at) = post =>
            {
                let to = (at - me.feet).with_y(0.);
                if to.length() > POST_REACHED {
                    to
                } else {
                    Vec3::ZERO
                }
            }
            Some(mem) if mem.visible => {
                let to = Vec2::new(mem.feet.x - me.feet.x, mem.feet.z - me.feet.z);
                let dist = to.length().max(0.01);
                let forward = to / dist;
                let preferred = params.desired_distance
                    + match self.squad.numbers {
                        std::cmp::Ordering::Less => 2.,
                        std::cmp::Ordering::Greater => -2.,
                        std::cmp::Ordering::Equal => 0.,
                    };
                let advance = if dist > preferred + 4.0 {
                    0.9
                } else if dist < preferred - 4.0 {
                    -0.7
                } else {
                    0.0
                };
                self.tick_strafe();
                let right = Vec2::new(forward.y, -forward.x);
                // Leave a clear lane for a teammate firing past us. Keep the
                // usual pace and let obstacle and drop avoidance steer the step.
                let lane = self.mates.iter().find_map(|mate| {
                    let rel = (me.feet - mate.feet).xz();
                    let side = right.dot(rel);
                    (mate.engaging == Some(mem.id)
                        && rel.dot(forward) > 0.
                        && side.abs() < 1.45
                        && rel.length_squared() < 100.)
                        .then_some(side.signum())
                });
                // The mobile teammate opens space. Do not drag a support
                // shooter off a good angle just because the leader passed by.
                let lane = lane.or_else(|| {
                    if self.partner().is_some() {
                        return None;
                    }
                    self.mates.iter().find_map(|mate| {
                        let rel = me.feet - mate.feet;
                        (rel.length_squared() < TEAM_SPACE * TEAM_SPACE)
                            .then(|| right.dot(rel.xz()).signum())
                    })
                });
                // Cover a flanker, then hold the crossfire while both have
                // contact. A rush or an obstructed shot breaks the hold.
                let supporting = self.partner().is_some()
                    || self.mates.iter().any(|m| {
                        m.flanking == Some(mem.id)
                            || (m.engaging == Some(mem.id)
                                && m.feet.distance_squared(me.feet) > TEAM_SPACE * TEAM_SPACE)
                    });
                // The assigned runner can still return fire while stepping
                // inside the circle. Friendly lanes and cover take priority.
                if lane.is_none()
                    && let Some(site) = self.squad.site
                    && !site.guard
                    && let Some(order) = self.attack
                    && dist > 7.
                {
                    if me.feet.xz().distance(site.center) < site.radius - 0.25 {
                        self.last_feet = me.feet;
                        return (Vec2::ZERO, false);
                    }
                    if mem.aim_at.is_some()
                        && me.ammo > 0
                        && me.reload <= 0.
                        && self.cover_advance(me.feet, site, mem.id)
                    {
                        self.last_feet = me.feet;
                        return (Vec2::ZERO, false);
                    }
                    let dir = (order.at - me.feet).with_y(0.);
                    if dir.length_squared() < 64.
                        && dir.length_squared() > 0.01
                        && map.ray(me.eye(), dir.normalize(), dir.length()).is_none()
                    {
                        self.last_feet = me.feet;
                        let step = self.avoid_obstacles(map, me, dir.normalize_or_zero());
                        return ((Quat::from_rotation_y(me.yaw).inverse() * step).xz(), false);
                    }
                }
                if lane.is_none()
                    && !self.escorting
                    && supporting
                    && dist > 7.
                    && let Some(height) = mem.aim_at
                {
                    let line = mem.feet + Vec3::Y * (height * mem.height) - me.eye();
                    if !self.mate_in_line(me.eye(), line.normalize_or_zero(), line.length() + 2.) {
                        self.last_feet = me.feet;
                        return (Vec2::ZERO, false);
                    }
                }
                // Too close, with no post to fall back to: fight, backing
                // straight off where the ground allows, rather than circle.
                if lane.is_none() && dist < CROSSFIRE_NEAR {
                    let back = Vec3::new(-forward.x, 0., -forward.y);
                    let step = self.avoid_obstacles(map, me, back);
                    let step = if step.dot(back) > 0.85 {
                        step
                    } else {
                        Vec3::ZERO
                    };
                    self.last_feet = me.feet;
                    return ((Quat::from_rotation_y(me.yaw).inverse() * step).xz(), false);
                }
                let v = forward * advance + right * lane.unwrap_or(self.strafe_sign) * 0.8;
                Vec3::new(v.x, 0.0, v.y)
            }
            Some(mem) => {
                let to = Vec2::new(mem.feet.x - me.feet.x, mem.feet.z - me.feet.z);
                if to.length() < 3.0 {
                    self.patrol_dir()
                } else {
                    let f = to.normalize();
                    Vec3::new(f.x, 0.0, f.y)
                }
            }
            None if (scouting
                || bound.is_some()
                || self.regrouping
                || self.attack.is_some()
                || rally.is_some())
                && let Some(at) = destination =>
            {
                let dir = (at - me.feet).with_y(0.);
                self.patrol_yaw = (-dir.x).atan2(-dir.z);
                dir
            }
            None => self.patrol_dir(),
        };

        if stuck {
            self.stuck_ticks = self.stuck_ticks.saturating_add(1);
        } else {
            self.stuck_ticks = 0;
        }
        self.last_feet = me.feet;
        if self.stuck_ticks > STUCK_TICKS {
            self.patrol_hold = 0;
            self.strafe_hold = 0;
            self.strafe_sign = -self.strafe_sign;
            self.stuck_ticks = 0;
        }

        let dir = world_dir.normalize_or_zero();
        let adjusted = self.avoid_obstacles(map, me, dir);
        let local = Quat::from_rotation_y(me.yaw).inverse() * adjusted;
        let movement = Vec2::new(local.x.clamp(-1.0, 1.0), local.z.clamp(-1.0, 1.0));

        // Jog when sprinting between engagements, not while engaged (less steady).
        let jog = !matches!(target, Some(m) if m.visible);
        (movement, jog)
    }

    /// Steers `movement` (relative to `yaw`, as [`Input`] carries it) away
    /// from a drop the bot should not walk off, whether it is chasing,
    /// strafing, backing off or heading for cover. With no safe way on, it
    /// stops. Turning away also resets the patrol, strafe and cover plans,
    /// so the bot does not walk straight back to the same edge.
    /// Routes never use ladders, so a bot keeps off them. Pressing forward
    /// within reach of a ladder grabs it: the bot strafes past the rungs
    /// instead, and climbs down off a ladder it is already on.
    fn mind_ladders(&self, map: &Range, me: &Player, movement: Vec2) -> Vec2 {
        if map.active_ladder(me.feet).is_none() {
            return movement;
        }
        if me.climbing {
            return Vec2::new(0., 1.);
        }
        if movement.y >= -0.1 {
            return movement;
        }
        let side = if movement.x.abs() > 0.2 {
            movement.x.signum()
        } else {
            self.strafe_sign
        };
        Vec2::new(side, 0.)
    }

    fn keep_footing(&mut self, map: &Range, me: &Player, yaw: f32, movement: Vec2) -> Vec2 {
        if movement.length_squared() < 1e-4 || me.climbing {
            return movement;
        }
        let facing = Quat::from_rotation_y(yaw);
        let world = facing * Vec3::new(movement.x, 0.0, movement.y);
        let dir = world.normalize();
        // A bot that no route gets out of may step down off a ledge the
        // planner avoids, as long as the drop stays clear of fall damage.
        let drop = if self.tick < self.nav_rest {
            let harmless = me.tuning.get(crate::sim::tuning::Knob::FallHeight) - 0.4;
            TRAPPED_DROP.min(harmless).max(SAFE_DROP)
        } else {
            SAFE_DROP
        };
        if safe_ground_ahead(map, me, dir, drop) {
            return movement;
        }
        self.strafe_sign = -self.strafe_sign;
        self.strafe_hold = 48;
        self.cover = None;
        let origin = me.feet + Vec3::Y * 0.8;
        let pi = std::f32::consts::PI;
        for offset in [0.45, -0.45, 1.0, -1.0, 1.57, -1.57, 2.4, -2.4, pi] {
            let d = Quat::from_rotation_y(offset) * dir;
            if map.ray(origin, d, 1.4).is_none() && safe_ground_ahead(map, me, d, drop) {
                self.patrol_yaw = (-d.x).atan2(-d.z);
                self.patrol_hold = 96;
                let local = facing.inverse() * d * world.length().min(1.0);
                return Vec2::new(local.x.clamp(-1.0, 1.0), local.z.clamp(-1.0, 1.0));
            }
        }
        Vec2::ZERO
    }

    fn avoid_obstacles(&self, map: &Range, me: &Player, desired: Vec3) -> Vec3 {
        if desired.length_squared() < 1e-4 {
            return Vec3::ZERO;
        }
        let origin = me.feet + Vec3::Y * 0.8;
        for &offset in &[0.0_f32, -0.45, 0.45, -1.0, 1.0, -1.57, 1.57] {
            let d = Quat::from_rotation_y(offset) * desired;
            if map.ray(origin, d, 1.4).is_none() {
                return d;
            }
        }
        Vec3::ZERO
    }

    /// Team Deathmatch uses local ground, never the map's spawn list.
    /// Keep a goal until reached unless the human squad moves away.
    /// Where to patrol next. With the team's map knowledge, weigh areas
    /// nobody has checked lately, raised positions, the distance and room
    /// from teammates. `leash` keeps the goal near a point, as
    /// [`Bot::patrol_anchor`] does for a human.
    fn patrol_goal(
        &mut self,
        map: &Range,
        me: &Player,
        intel: Option<&mut crate::intel::Intel>,
        leash: Option<(Vec3, f32)>,
    ) -> Option<Vec3> {
        let Some(intel) = intel else {
            return self.patrol_goal_blind(map, me);
        };
        let anchor = leash.or_else(|| {
            self.patrol_anchor(me.feet)
                .map(|m| (m.feet, if self.scouting() { 29. } else { 20. }))
        });
        if let Some(to) = self.patrol_to
            && anchor.is_none_or(|(at, r)| at.distance_squared(to) <= r * r)
            && (to - me.feet).with_y(0.).length() > crate::nav::REACHED + 0.2
            && !intel.is_dead_end(to)
        {
            return Some(to);
        }
        self.explore(map, me, intel, anchor)
    }

    fn explore(
        &mut self,
        map: &Range,
        me: &Player,
        intel: &mut crate::intel::Intel,
        anchor: Option<(Vec3, f32)>,
    ) -> Option<Vec3> {
        use crate::intel::STALE_SECS;
        let mut picks: Vec<(Vec3, Option<crate::intel::Vantage>)> = Vec::with_capacity(24);
        let (around, near, far) = anchor.map_or((me.feet, 12., 36.), |(at, r)| (at, r * 0.35, r));
        for _ in 0..8 {
            let yaw = self.rand() * std::f32::consts::TAU;
            let p = around + forward_vec(yaw, 0.) * (near + self.rand() * (far - near));
            if let Some(y) = landing(map, p.with_y(me.feet.y) + Vec3::Y)
                && (y - me.feet.y).abs() <= 3.
            {
                picks.push((p.with_y(y), None));
            }
        }
        // Enemies return to spawns in team deathmatch. Elsewhere spawns
        // are where a round starts and worth checking.
        if !self.squad.team_patrol {
            picks.extend(map.5.spawns.iter().map(|&[x, z]| {
                (
                    map.spawn_point(x, z).unwrap_or(Vec3::new(x, me.feet.y, z)),
                    None,
                )
            }));
        }
        // At most one bot in three watches from height at a time.
        let bots = 1 + self.mates.iter().filter(|m| m.sight.is_none()).count();
        let watching = self
            .mates
            .iter()
            .filter(|m| {
                m.holding
                    || m.goal.is_some_and(|g| {
                        intel.vantages.iter().any(|v| v.at.distance_squared(g) < 1.)
                    })
            })
            .count();
        if watching < bots.div_ceil(3) {
            picks.extend(
                intel
                    .vantages
                    .iter()
                    .filter(|v| {
                        v.free(intel.tick, self.key) && (v.at - me.feet).xz().length() < 60.
                    })
                    .map(|v| (v.at, Some(*v))),
            );
        }
        let left = self
            .left_post
            .filter(|&(_, until)| self.tick < until)
            .map(|(at, _)| at);
        let mut best: Option<(f32, Vec3, Option<crate::intel::Vantage>)> = None;
        for (p, vantage) in picks {
            let d = (p - me.feet).xz().length();
            if d < 7.
                || !map.in_bounds(p)
                || intel.is_dead_end(p)
                || anchor.is_some_and(|(at, r)| at.distance_squared(p) > r * r)
                || self.squad.loss.is_some_and(|l| l.distance_squared(p) < 64.)
                || left.is_some_and(|at| at.distance_squared(p) < LEFT_POST_CLEAR.powi(2))
                || (vantage.is_none() && !map.fits(p + Vec3::Y * 0.02, STAND_HEIGHT))
            {
                continue;
            }
            let mut score = intel.staleness(p) / STALE_SECS - d * 0.01 + 0.2 * self.rand();
            for m in &self.mates {
                for q in [Some(m.feet), m.goal].into_iter().flatten() {
                    let gap = q.distance(p);
                    if gap < CROWD {
                        score -= 0.6 * (1. - gap / CROWD);
                    }
                }
            }
            if self.squad.team_patrol
                && map
                    .5
                    .spawns
                    .iter()
                    .any(|&[x, z]| Vec2::new(x, z).distance_squared(p.xz()) < SPAWN_CLEAR.powi(2))
            {
                score -= 0.5;
            }
            if let Some(v) = vantage {
                score += 0.8 * v.quality;
            }
            if best.is_none_or(|(s, _, _)| score > s) {
                best = Some((score, p, vantage));
            }
        }
        let (_, p, vantage) = best?;
        if let Some(v) = vantage {
            intel.claim(v.at, self.key);
            self.watch = Some(Watch {
                at: v.at,
                look: v.look,
                until: None,
                spent: false,
            });
        }
        self.patrol_to = Some(p);
        self.patrol_to
    }

    /// Patrol without team map knowledge: short legs in team deathmatch,
    /// otherwise from spawn to spawn.
    fn patrol_goal_blind(&mut self, map: &Range, me: &Player) -> Option<Vec3> {
        let anchor = self.patrol_anchor(me.feet);
        let reach = if self.scouting() { 29. } else { 20. };
        let nearby = |to: Vec3| anchor.is_none_or(|m| m.feet.distance_squared(to) <= reach * reach);
        if let Some(to) = self.patrol_to
            && nearby(to)
            && (to - me.feet).with_y(0.).length() > crate::nav::REACHED + 0.2
        {
            return Some(to);
        }
        if self.squad.team_patrol {
            if self.scouting()
                && let (
                    Some(slot),
                    Some(Mate {
                        feet: at,
                        sight: Some((_, look)),
                        ..
                    }),
                ) = (self.scout_slot, anchor)
            {
                let forward = look.with_y(0.).normalize_or_zero();
                let side = forward.cross(Vec3::Y) * if slot.is_multiple_of(2) { 1. } else { -1. };
                // Hold each destination across changes of view. Pick a fresh
                // sector on arrival, staying within supporting distance.
                let start = self.rand() * 0.6 + 0.38 + 0.35 * ((slot / 2) % 3) as f32;
                for angle in [start, start + 0.65, start - 0.3, start + 1.15] {
                    let goal = at
                        + (forward * angle.cos() + side * angle.sin()) * (18. + self.rand() * 10.);
                    let p = me.feet + (goal - me.feet).clamp_length_max(14.);
                    if p.distance_squared(me.feet) < 49.
                        || !map.in_bounds(p)
                        || self
                            .squad
                            .loss
                            .is_some_and(|loss| loss.distance_squared(p) < 64.)
                        || self.mates.iter().any(|m| m.feet.distance_squared(p) < 25.)
                    {
                        continue;
                    }
                    if let Some(y) = landing(map, p + Vec3::Y)
                        && (y - me.feet.y).abs() <= 2.5
                        && map.fits(p.with_y(y + 0.02), STAND_HEIGHT)
                    {
                        self.patrol_to = Some(p.with_y(y));
                        return self.patrol_to;
                    }
                }
            }
            // Bound the work on dense maps. If the terrain is unsuitable,
            // normal short-range steering still checks obstacles and drops.
            let start = self.rand() * std::f32::consts::TAU;
            self.patrol_to = (0..6).find_map(|i| {
                let yaw = start + i as f32 * std::f32::consts::FRAC_PI_3;
                let p = me.feet + forward_vec(yaw, 0.) * PATROL_MIN;
                if !nearby(p)
                    || !map.in_bounds(p)
                    || self
                        .squad
                        .loss
                        .is_some_and(|at| at.distance_squared(p) < 64.)
                {
                    return None;
                }
                let y = landing(map, p + Vec3::Y)?;
                ((y - me.feet.y).abs() <= 1.5 && map.fits(p.with_y(y + 0.02), STAND_HEIGHT))
                    .then_some(p.with_y(y))
            });
            return self.patrol_to;
        }
        let mut far: Vec<Vec3> = map
            .5
            .spawns
            .iter()
            .map(|&[x, z]| map.spawn_point(x, z).unwrap_or(Vec3::new(x, me.feet.y, z)))
            .filter(|s| (*s - me.feet).with_y(0.).length() >= PATROL_MIN)
            .collect();
        if let Some(loss) = self.squad.loss
            && far.iter().any(|at| at.distance_squared(loss) > 64.)
        {
            far.retain(|at| at.distance_squared(loss) > 64.);
        }
        self.patrol_to = (!far.is_empty())
            .then(|| far[((self.rand() * far.len() as f32) as usize).min(far.len() - 1)]);
        self.patrol_to
    }

    /// The direction to walk to reach `to` by route, and whether to slow for
    /// a sharp turn. None while the route is being planned, once there, and
    /// when no route can be had: the caller then walks the old way.
    fn travel(
        &mut self,
        map: &Range,
        nav: &mut Nav,
        me: &Player,
        to: Vec3,
        stuck: bool,
    ) -> Option<(Vec3, bool)> {
        if self.tick < self.nav_rest {
            return None;
        }
        if self.trip.as_ref().is_none_or(|t| {
            t.generation != nav.generation()
                || t.to.distance(to) > REPLAN
                || t.search.as_ref().is_some_and(|s| Nav::obsolete(s, me.feet))
        }) {
            self.trip = None;
            match nav.request(map, me.feet, to)? {
                Ok(search) => {
                    self.trip = Some(Trip {
                        to,
                        search: Some(search),
                        generation: nav.generation(),
                        route: None,
                    });
                }
                Err(_) => {
                    self.unreachable(to);
                    self.route_failed();
                    return None;
                }
            }
        }
        let trip = self.trip.as_mut()?;
        if let Some(search) = &mut trip.search {
            match nav.poll(map, search)? {
                Ok(points) => {
                    trip.route = Some(Route::new(points));
                    trip.search = None;
                }
                Err(_) => {
                    self.unreachable(to);
                    self.route_failed();
                    return None;
                }
            }
        }
        if stuck {
            self.stuck_ticks = self.stuck_ticks.saturating_add(1);
            if self.stuck_ticks > STUCK_TICKS {
                // Something the route did not foresee blocks the way, such
                // as another soldier: plan again from here.
                self.stuck_ticks = 0;
                self.route_failed();
                return None;
            }
        } else {
            self.stuck_ticks = 0;
        }
        let route = self.trip.as_mut()?.route.as_mut()?;
        match route.steer(nav, map, me.feet) {
            Some(steer) => {
                let dir = (steer.point - me.feet).with_y(0.).normalize_or_zero();
                if !steer.careful
                    && !stuck
                    && let Some(corner) = route.heading()
                    && (corner - me.feet).xz().length() > 3.5
                {
                    let forward = (corner - me.feet).with_y(0.).normalize_or_zero();
                    if self.tick >= self.next_edge {
                        self.next_edge = self.tick.saturating_add(16);
                        self.edge = beside_cover(map, nav, me.feet, forward);
                    }
                    if let Some(at) = self.edge {
                        let shift = (at - me.feet).with_y(0.);
                        if shift.dot(forward) > 0.55
                            && shift.normalize_or_zero().dot(forward) > 0.87
                        {
                            return Some((shift.normalize_or_zero(), false));
                        }
                    }
                } else {
                    self.edge = None;
                }
                Some((dir, steer.careful))
            }
            None => {
                self.trip = None;
                self.nav_failures = 0;
                if self.patrol_to.is_some_and(|p| p.distance(to) < 0.01) {
                    self.patrol_to = None;
                }
                None
            }
        }
    }

    /// No route reaches `to`. When it is the patrol goal, tell the team.
    fn unreachable(&mut self, to: Vec3) {
        if self.patrol_to.is_some_and(|p| p.distance(to) < 0.01) {
            self.dead_end = Some(to);
        }
    }

    /// Drops the trip and patrols to another spawn. After repeated
    /// failures, rests from routing for a while.
    fn route_failed(&mut self) {
        self.trip = None;
        self.patrol_to = None;
        self.nav_failures += 1;
        if self.nav_failures >= 3 {
            self.nav_failures = 0;
            self.nav_rest = self.tick + NAV_REST;
        }
    }

    fn patrol_dir(&mut self) -> Vec3 {
        if self.patrol_hold == 0 {
            self.patrol_yaw = self.signed() * std::f32::consts::PI;
            self.patrol_hold = 128 + (self.rand() * 192.0) as u16;
        }
        self.patrol_hold -= 1;
        Quat::from_rotation_y(self.patrol_yaw) * Vec3::NEG_Z
    }

    fn tick_strafe(&mut self) {
        if self.strafe_hold == 0 {
            self.strafe_sign = if self.signed() > 0.0 { 1.0 } else { -1.0 };
            self.strafe_hold = 20 + (self.rand() * 40.0) as u16;
        }
        self.strafe_hold -= 1;
    }

    fn aim_noise(&mut self, params: &Params) -> (f32, f32) {
        if self.noise_hold == 0 {
            let theta = self.rand() * std::f32::consts::TAU;
            let r = self.rand().sqrt() * params.aim_noise;
            self.noise_target_yaw = r * theta.cos();
            self.noise_target_pitch = r * theta.sin();
            self.noise_hold = 10 + (self.rand() * 13.0) as u16;
        }
        self.noise_hold -= 1;
        let alpha = (DT * 8.0).min(1.0);
        self.noise_yaw += (self.noise_target_yaw - self.noise_yaw) * alpha;
        self.noise_pitch += (self.noise_target_pitch - self.noise_pitch) * alpha;
        (self.noise_yaw, self.noise_pitch)
    }

    /// How far above and beside the target the bot's aim still sits from
    /// recoil. Each shot's lasting climb is taken from the aim the bot asked
    /// for last tick. The bot pulls it back at `recoil_control` as a burst
    /// starts, at twice that between bursts, and at a fifth of it once the
    /// trigger has been held, so long bursts climb off the target and short
    /// ones stay on (#320).
    fn recoil_climb(&mut self, me: &Player, params: &Params) -> Vec2 {
        if let Some(last) = self.last_aim.take() {
            let push = Vec2::new(angle_delta(last.x, me.yaw), me.pitch - last.y);
            // A respawn or a scripted turn is not recoil.
            if push.length() < 0.05 {
                self.climb += push;
            }
        }
        if me.health.hp == 0 {
            self.climb = Vec2::ZERO;
        }
        // Give the first kick time to register before correcting it.
        // Control fades to a fifth between 0.1 and 0.6 s of sustained fire.
        let control = if self.held <= 0. {
            2. * params.recoil_control
        } else if self.held < 0.04 {
            0.
        } else {
            let fade = ((self.held - 0.1) / 0.5).clamp(0., 1.);
            params.recoil_control * (1. - 0.8 * fade * fade * (3. - 2. * fade))
        };
        self.climb *= (-control * DT).exp();
        self.climb
    }

    fn burst_tick(&mut self, want_fire: bool, params: &Params) -> bool {
        if self.burst_rest > 0 {
            self.burst_rest -= 1;
            return false;
        }
        if !want_fire {
            self.burst_remaining = 0;
            return false;
        }
        if self.burst_remaining == 0 {
            let (lo, hi) = params.burst;
            self.burst_remaining = lo + (self.rand() * (hi - lo + 1) as f32) as u16;
            if self.burst_remaining == 0 {
                self.burst_remaining = 1;
            }
        }
        self.burst_remaining -= 1;
        if self.burst_remaining == 0 {
            let (lo, hi) = params.rest;
            self.burst_rest = lo + (self.rand() * (hi - lo + 1) as f32) as u16;
            if self.burst_rest == 0 {
                self.burst_rest = 1;
            }
        }
        true
    }

    fn rand(&mut self) -> f32 {
        self.rng = self
            .rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.rng >> 32) as u32) as f32 * (1.0 / 4_294_967_296.0)
    }
    fn signed(&mut self) -> f32 {
        self.rand() * 2.0 - 1.0
    }
}

/// Bias a long straight leg toward a nearby obstacle. Require a clear
/// way back to the original line so a detour cannot lead into a pocket.
fn beside_cover(map: &Range, nav: &mut Nav, feet: Vec3, dir: Vec3) -> Option<Vec3> {
    let side = dir.cross(Vec3::Y);
    let base = feet + dir * 2.;
    let mut nearest = 2.6;
    let mut best = None;
    for lateral in [side, -side] {
        if let Some(hit) = map.ray(base + Vec3::Y * 1.1, lateral, nearest) {
            let d = (hit.point - base).xz().length();
            if d < 1.05 {
                return None;
            }
            nearest = d;
            best = Some(lateral);
        }
    }
    let step = best? * (nearest - 0.85).min(0.65);
    let at = base + step;
    (nav.clear(map, feet, at) && nav.clear(map, at, base + dir * 1.4)).then_some(at)
}

/// The furthest a bot looks for cover, in metres.
const COVER_REACH: f32 = 9.;
/// Spacing of the places tried as cover, in metres.
const COVER_SPACING: f32 = 0.75;
/// How much further, in metres, a bot walks to cover that also hides it
/// standing than to low cover it must kneel behind.
const LOW_COVER: f32 = 1.5;

/// A place out of a threat's sight (#178).
#[derive(Clone, Copy, Debug)]
struct CoverSite {
    at: Vec3,
    /// Hides a kneeling soldier, but not a standing one.
    low: bool,
}

/// Whether a soldier of `height` at `feet` is out of sight from `threat`:
/// both edges of their head and their middle are behind something solid.
fn hidden(map: &Range, threat: Vec3, feet: Vec3, height: f32) -> bool {
    let edge = (threat - feet).cross(Vec3::Y).normalize_or_zero() * 0.22;
    let head = feet + Vec3::Y * (height - 0.02);
    [head + edge, head - edge, feet + Vec3::Y * height * 0.45]
        .iter()
        .all(|p| {
            let d = *p - threat;
            d.length_squared() > 1e-4 && map.ray(threat, d.normalize(), d.length()).is_some()
        })
}

/// The lowest-cost place within [`COVER_REACH`] that hides a kneeling soldier
/// from `threat` and that the bot can walk straight to. Places are sampled
/// on the ground itself, so walls at any angle, terrain and the collision
/// meshes of converted maps all give cover. Cover that also hides a standing
/// soldier is preferred over low cover by [`LOW_COVER`]. Allow up to two
/// extra metres to hide from the closest other visible opponent as well.
fn find_cover(
    map: &Range,
    nav: &mut Nav,
    start: Vec3,
    threat: Vec3,
    other: Option<Vec3>,
    reach: f32,
) -> Option<CoverSite> {
    let mut best: Option<(f32, CoverSite)> = None;
    // Cover never takes a bot within stand-off range of the threat, or
    // nearer it than the bot already is, on the way or once there.
    let keep = (start - threat).xz().length().min(CROSSFIRE_NEAR) - 0.5;
    let rings = (reach / COVER_SPACING) as usize;
    for ring in 1..=rings {
        let radius = ring as f32 * COVER_SPACING;
        if best.is_some_and(|(score, _)| score <= radius) {
            break;
        }
        let count = ((std::f32::consts::TAU * radius / COVER_SPACING).ceil() as usize).max(8);
        for k in 0..count {
            // Stagger the rings so their samples do not line up.
            let angle = (k as f32 + 0.5 * (ring % 2) as f32) / count as f32 * std::f32::consts::TAU;
            let at = start + Vec3::new(angle.cos(), 0., angle.sin()) * radius;
            let Some(floor) = map
                .ray(at + Vec3::Y * 1., Vec3::NEG_Y, 2.)
                .filter(|h| h.normal.y > WALKABLE_NORMAL_Y)
            else {
                continue;
            };
            let feet = at.with_y(floor.point.y);
            if (feet - threat).xz().length() < keep
                || off_line(threat, start, feet) < keep
                || !hidden(map, threat, feet, KNEEL_HEIGHT)
            {
                continue;
            }
            let low = !hidden(map, threat, feet, STAND_HEIGHT);
            let mut score = radius + if low { LOW_COVER } else { 0. };
            // Skip extra rays when even perfect cover cannot win.
            if best.is_some_and(|(b, _)| b <= score) {
                continue;
            }
            if other.is_some_and(|eye| {
                !hidden(
                    map,
                    eye,
                    feet,
                    if low { KNEEL_HEIGHT } else { STAND_HEIGHT },
                )
            }) {
                score += 2.;
            }
            if best.is_some_and(|(b, _)| b <= score)
                || !map.fits(feet + Vec3::Y * 0.02, STAND_HEIGHT)
                || !nav.clear(map, start, feet)
            {
                continue;
            }
            best = Some((score, CoverSite { at: feet, low }));
        }
    }
    best.map(|(_, site)| site)
}

/// The angle at `threat` between the directions to `a` and `b`, seen from
/// above.
/// The distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.);
    p.distance(a + ab * t)
}

fn angle_at(threat: Vec3, a: Vec3, b: Vec3) -> f32 {
    let a = (a - threat).xz().normalize_or_zero();
    let b = (b - threat).xz().normalize_or_zero();
    a.dot(b).clamp(-1., 1.).acos()
}

/// How far `p` is from the segment from `a` to `b`, seen from above.
fn off_line(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let (p, a, b) = (p.xz(), a.xz(), b.xz());
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.);
    p.distance(a + ab * t)
}

/// Whether an escort at `post` keeps out of the way of its human at `human`
/// fighting `threat`: not at their elbow, not in their line of fire, and
/// with its own line of fire clear of them.
fn post_clear(human: Vec3, threat: Vec3, post: Vec3) -> bool {
    post.xz().distance(human.xz()) >= CROSSFIRE_SPACE
        && off_line(post, human, threat) >= CROSSFIRE_CLEAR
        && off_line(human, post, threat) >= CROSSFIRE_CLEAR
}

/// Whether a post taken earlier still covers `threat` from a second angle
/// beside the human, wherever they have moved since.
fn post_holds(human: Vec3, threat: Vec3, post: Vec3) -> bool {
    post_clear(human, threat, post) && angle_at(threat, human, post) >= CROSSFIRE_KEEP
}

/// The best crossfire post for an escort at `start` against a threat last
/// known at `threat` (feet) and `height` tall, beside a human at `human`
/// (#696). Posts are tried on a fan round the threat at about the human's
/// range, between [`CROSSFIRE_MIN`] and [`CROSSFIRE_MAX`] from the human's
/// line on either side. A post must be standable, out of the human's way
/// ([`post_clear`]), see the threat standing, and be a straight walk from
/// the bot or the human, so it is not round the far side of the threat. The angle at the threat is
/// scored towards [`CROSSFIRE_ANGLE`], then the walk there; low cover, which
/// hides the bot kneeling, counts for a few metres more. None when no post
/// gives a second angle, as in a corridor.
fn crossfire_post(
    map: &Range,
    nav: &mut Nav,
    start: Vec3,
    human: Vec3,
    threat: Vec3,
    height: f32,
) -> Option<Vec3> {
    let range = (human - threat)
        .xz()
        .length()
        .clamp(CROSSFIRE_NEAR, CROSSFIRE_FAR);
    let fan = Fan {
        from: human,
        swing: (CROSSFIRE_MIN, CROSSFIRE_MAX),
        aim: Some(CROSSFIRE_ANGLE),
        rings: [0.8, 1., 1.2].map(|scale| range * scale),
        short: 0.,
        walk_from: Some(human),
        pass_off: 0.,
    };
    fan_post(map, nav, start, threat, height, &fan, &[human])
}

/// The posts [`fan_post`] tries round a threat.
struct Fan {
    /// The fan swings out from the line between this point and the threat.
    from: Vec3,
    /// The narrowest and widest swing from that line, either way, in radians.
    swing: (f32, f32),
    /// The swing a post is scored towards, if any.
    aim: Option<f32>,
    /// The distances from the threat tried, in metres, furthest last.
    rings: [f32; 3],
    /// What each metre a post falls short of the furthest ring costs, in
    /// metres of walking.
    short: f32,
    /// A post may also be a straight walk from here rather than the bot.
    walk_from: Option<Vec3>,
    /// The walk from the bot to a post keeps at least this far from the
    /// threat, in metres.
    pass_off: f32,
}

/// The best post on `fan` for a bot at `start` to fight a threat last known
/// at `threat` (feet) and `height` tall. A post must be standable, keep out
/// of the way of each teammate in `mates` ([`post_clear`]), see the threat
/// standing, and be a straight walk from the bot, keeping the fan's
/// `pass_off` from the threat, or from the fan's `walk_from`. A post
/// is scored on its swing, then the walk there and how far short of the
/// furthest ring it falls; low cover, which hides the bot kneeling, counts
/// for a few metres more.
fn fan_post(
    map: &Range,
    nav: &mut Nav,
    start: Vec3,
    threat: Vec3,
    height: f32,
    fan: &Fan,
    mates: &[Vec3],
) -> Option<Vec3> {
    let eye = threat + Vec3::Y * (height - 0.12);
    let dir = (fan.from - threat).with_y(0.).normalize_or_zero();
    if dir == Vec3::ZERO {
        return None;
    }
    let top = fan.from.y.max(threat.y) + 3.;
    let far = fan.rings[2];
    let mut best: Option<(f32, Vec3)> = None;
    const STEPS: usize = 10;
    for side in [1., -1.] {
        for k in 0..=STEPS {
            let angle = fan.swing.0 + (fan.swing.1 - fan.swing.0) * k as f32 / STEPS as f32;
            for ring in fan.rings {
                let at = threat + Quat::from_rotation_y(side * angle) * dir * ring;
                let Some(floor) = map
                    .ray(at.with_y(top), Vec3::NEG_Y, 8.)
                    .filter(|h| h.normal.y > WALKABLE_NORMAL_Y)
                else {
                    continue;
                };
                let post = at.with_y(floor.point.y);
                let low = hidden(map, eye, post, KNEEL_HEIGHT);
                let score = fan.aim.map_or(0., |aim| (angle - aim).abs() * 10.)
                    + (post.distance(start) + (far - ring) * fan.short) / 5.
                    - if low { 2. } else { 0. };
                if best.is_some_and(|(b, _)| b <= score)
                    || off_line(threat, start, post) < fan.pass_off
                    || !mates.iter().all(|&m| post_clear(m, threat, post))
                    || !map.fits(post + Vec3::Y * 0.02, STAND_HEIGHT)
                {
                    continue;
                }
                let sight = post + Vec3::Y * (STAND_HEIGHT - 0.1);
                let d = eye - sight;
                if map.ray(sight, d.normalize(), d.length()).is_some()
                    || !(nav.clear(map, start, post)
                        || fan.walk_from.is_some_and(|from| nav.clear(map, from, post)))
                {
                    continue;
                }
                best = Some((score, post));
            }
        }
    }
    best.map(|(_, post)| post)
}

/// With no second angle on `threat`, where an escort waits:
/// [`CROSSFIRE_BEHIND`] behind its human, rather than stacking with them in
/// the same doorway. None when the bot already waits further back, or there
/// is no ground there.
fn behind(map: &Range, me: Vec3, human: Vec3, threat: Vec3) -> Option<Vec3> {
    let back = (human - threat).with_y(0.).normalize_or_zero();
    let reach = |p: Vec3| (p - threat).xz().length();
    if back == Vec3::ZERO
        || (reach(me) >= reach(human) + CROSSFIRE_BEHIND - 1.
            && me.xz().distance(human.xz()) <= 2. * CROSSFIRE_BEHIND)
    {
        return None;
    }
    let at = human + back * CROSSFIRE_BEHIND;
    map.ray(at + Vec3::Y * 2., Vec3::NEG_Y, 4.)
        .filter(|h| h.normal.y > WALKABLE_NORMAL_Y)
        .map(|h| at.with_y(h.point.y))
}

/// Height where the feet rest on the first walkable surface within 10 m
/// below `at`, allowing for the rounded foot on slopes as in `Player::walk`.
/// None for a surface too steep to stand on, and for missing ground: past
/// the map's edge a soldier drops to the world floor but cannot walk there.
fn landing(map: &Range, at: Vec3) -> Option<f32> {
    map.ray(at + Vec3::Y * 0.5, Vec3::NEG_Y, 10.5)
        .filter(|hit| hit.normal.y > WALKABLE_NORMAL_Y)
        .map(|hit| hit.point.y + crate::sim::slope_lift(hit.normal.y))
}

/// Whether the bot lands within `drop` metres from every point it could
/// reach walking `dir` (a horizontal unit vector) before it could stop at its
/// current speed. A deep drop or an open map edge is unsafe. A wall ahead ends the check, since the bot cannot walk
/// through it.
fn safe_ground_ahead(map: &Range, me: &Player, dir: Vec3, drop: f32) -> bool {
    let speed = me.speed.with_y(0.0).length();
    // Braking runs at 24 m/s² (see `Player::walk`); allow two ticks to react.
    let reach = PLAYER_RADIUS + 0.35 + speed * speed / 48.0 + speed * 2.0 * DT;
    let knee = me.feet + Vec3::Y * 0.4;
    let reach = map
        .ray(knee, dir, reach)
        .map_or(reach, |h| knee.distance(h.point));
    let steps = (reach / 0.2).ceil().max(1.0) as usize;
    (1..=steps).all(|i| {
        let at = me.feet + dir * (reach * i as f32 / steps as f32);
        landing(map, at).is_some_and(|y| me.feet.y - y < drop)
    })
}

fn forward_vec(yaw: f32, pitch: f32) -> Vec3 {
    sighting::forward(yaw, pitch)
}

/// A patrol order or sound can point straight into a nearby wall (#965).
/// Keep the destination, but watch the approach around it while travelling.
fn open_sightline(map: &Range, me: &Player, yaw: f32, pitch: f32) -> (f32, f32) {
    let eye = me.eye();
    let Some(hit) = map.ray(eye, forward_vec(yaw, pitch), 4.) else {
        return (yaw, pitch);
    };
    if map.doors().iter().any(|door| door.solid == hit.surface) {
        return (yaw, pitch);
    }
    // Prefer the direction of travel, then scan both sides of the obstruction.
    let moving = me.speed.xz();
    if moving.length_squared() > 0.25 {
        let heading = (-moving.x).atan2(-moving.y);
        if map.ray(eye, forward_vec(heading, 0.), 6.).is_none() {
            return (heading, 0.);
        }
    }
    // A small room may have no six-metre view. Keep the longest one there.
    let mut best = (eye.distance_squared(hit.point), yaw);
    for offset in [45_f32, -45., 90., -90., 135., -135., 180.] {
        let heading = yaw + offset.to_radians();
        let Some(wall) = map.ray(eye, forward_vec(heading, 0.), 6.) else {
            return (heading, 0.);
        };
        let distance = eye.distance_squared(wall.point);
        if distance > best.0 {
            best = (distance, heading);
        }
    }
    (best.1, 0.)
}

fn angle_delta(current: f32, target: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    let raw = target - current;
    if !raw.is_finite() {
        return 0.;
    }
    (raw + pi).rem_euclid(tau) - pi
}

/// Whether covering fire from `eye` at where `target` was last seen lands
/// near them, on the cover they went behind, instead of in a wall closer to
/// the bot.
fn pins_cover(map: &Range, eye: Vec3, target: &Memory) -> bool {
    let at = target.feet + Vec3::Y * target.height * 0.55;
    let d = at - eye;
    let dist = d.length();
    dist < 1e-3
        || map
            .ray(eye, d / dist, dist)
            .is_none_or(|hit| hit.point.distance(at) <= PIN_REACH)
}

/// The height on `opp`'s body, as a fraction of their height, that a shot
/// from `muzzle` reaches without hitting a solid: the chest first, then the
/// head, then the hips. `None` when cover stops all three, though some of
/// the body may still show (#313).
fn clear_shot(map: &Range, muzzle: Vec3, opp: &Player) -> Option<f32> {
    let head = (opp.eye().y - opp.feet.y) / opp.height.max(0.1);
    [0.55, head, 0.3].into_iter().find(|&frac| {
        let d = opp.feet + Vec3::Y * opp.height * frac - muzzle;
        let dist = d.length();
        dist < 1e-3 || map.ray(muzzle, d / dist, dist * 0.995).is_none()
    })
}

#[cfg(test)]
fn foliage_screen(map: &Range, smoke: &[Smoke], from: Vec3, opp: &Player) -> Option<f32> {
    sighting::screen(map, smoke, from, &Target::of(opp))
}

#[cfg(test)]
fn line_of_sight(map: &Range, smoke: &[Smoke], from: Vec3, opp: &Player) -> bool {
    foliage_screen(map, smoke, from, opp).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Player, Range};
    use bevy::math::vec3;
    use bevy::prelude::default;

    fn fresh(skill: u8) -> Bot {
        Bot::new(skill, 42)
    }

    #[test]
    fn only_the_capture_lead_takes_the_inner_post() {
        let map = open_field();
        for (capture, slot, expected) in [(true, 0, 1.44), (true, 1, 2.475), (false, 0, 2.475)] {
            let mut bot = fresh(3);
            let site = SiteOrder {
                center: Vec2::ZERO,
                radius: 4.5,
                guard: false,
                slot,
                capture,
            };
            bot.orders(
                &map,
                Vec3::Z * 16.,
                slot,
                None,
                Squad {
                    site: Some(site),
                    ..default()
                },
            );
            assert!((bot.attack.unwrap().at.xz().length() - expected).abs() < 0.001);
        }
    }

    #[test]
    fn new_loss_redirects_an_exposed_approach_once_without_moving_the_objective() {
        let map = open_field();
        let mut bot = fresh(3);
        let from = Vec3::Z * 16.;
        let mut squad = Squad {
            site: Some(SiteOrder {
                center: Vec2::ZERO,
                radius: 6.,
                guard: false,
                capture: true,
                slot: 0,
            }),
            ..default()
        };
        bot.orders(&map, from, 0, None, squad);
        let original = bot.attack.unwrap().at;
        squad.loss = Some(Vec3::X * 12.);
        bot.orders(&map, from, 0, None, squad);
        assert_eq!(bot.attack.unwrap().at, original);
        // Every approach passes within three metres of this spot.
        squad.loss = Some(original);
        bot.orders(&map, from, 0, None, squad);
        assert_eq!(bot.attack.unwrap().at, original);
        let casualty = Vec3::Z * 9. + Vec3::X * 2.;
        squad.loss = Some(casualty);
        bot.orders(&map, from, 0, None, squad);
        let alternate = bot.attack.unwrap().at;
        assert!(alternate.distance(original) >= 3. && alternate.xz().length() < 6.);
        assert!(alternate.x < 0.);
        for loss in [Some(casualty), None] {
            squad.loss = loss;
            bot.orders(&map, Vec3::X * 12., 0, None, squad);
            assert_eq!(bot.attack.unwrap().at, alternate);
        }
    }

    #[test]
    fn only_a_trailing_runner_holds_and_releases_after_one_window() {
        let mut bot = fresh(3);
        let site = SiteOrder {
            center: Vec2::ZERO,
            radius: 4.,
            guard: false,
            capture: true,
            slot: 0,
        };
        let feet = Vec3::Z * 10.;
        bot.mates.push(Mate {
            goal: None,
            holding: false,
            id: 2,
            feet: Vec3::Z * 7.,
            height: STAND_HEIGHT,
            engaging: None,
            flanking: None,
            sight: None,
        });
        assert!(bot.cover_advance(feet, site, 9));
        assert!(!bot.cover_advance(Vec3::Z * 6., site, 9));
        bot.tick = 48;
        assert!(!bot.cover_advance(feet, site, 9));
        bot.tick = 96;
        bot.mates[0].engaging = Some(9);
        assert!(!bot.cover_advance(feet, site, 9));
        bot.mates[0].engaging = None;
        bot.mates[0].feet = Vec3::Z * 3.;
        assert!(!bot.cover_advance(feet, site, 9));
    }

    #[test]
    fn cover_bias_needs_a_nearby_wall_and_a_clear_return() {
        let mut map = open_field();
        let probe = |map: &Range| beside_cover(map, &mut Nav::default(), Vec3::ZERO, Vec3::NEG_Z);
        assert!(probe(&map).is_none());
        map.block("wall", vec3(2., 1., -2.), vec3(0.3, 2., 5.), 0);
        let point = probe(&map).unwrap();
        assert!((point.x - 0.65).abs() < 0.001 && point.z == -2.);
        map.block("wall", vec3(0.32, 1., -2.7), vec3(0.6, 2., 0.2), 0);
        assert!(probe(&map).is_none());
    }

    #[test]
    fn peek_stops_at_a_clear_angle_on_either_side_then_expires() {
        let map = open_field();
        let enemy = Player {
            feet: vec3(0., 0., -15.),
            ..default()
        };
        let me = Player::default();
        for sign in [-1, 1] {
            let mut bot = fresh(3);
            let mut nav = Nav::default();
            let step = |bot: &mut Bot, nav: &mut Nav| bot.think(&map, nav, &me, &[(1, &enemy)]);
            for _ in 0..40 {
                step(&mut bot, &mut nav);
            }
            bot.cover = Some(Cover {
                hide: me.feet,
                expose: Vec3::X * sign as f32 * 2.,
                low: false,
                hold_until: Some(bot.tick),
                deadline: bot.tick + 2,
            });
            let cmd = step(&mut bot, &mut nav);
            assert_eq!(cmd.peek, sign);
            assert_eq!(cmd.movement, Vec2::ZERO);
            assert!(!cmd.duck);
            assert_eq!(step(&mut bot, &mut nav).peek, 0);
        }
    }

    #[test]
    fn kneeling_requires_a_clear_lower_firing_lane() {
        let mut map = open_field();
        let enemy = Player {
            feet: vec3(0., 0., -15.),
            ..default()
        };
        let mut bot = fresh(3);
        let mut nav = Nav::default();
        let me = Player::default();
        let mut step = |map: &Range| bot.think(map, &mut nav, &me, &[(1, &enemy)]);
        for _ in 0..25 {
            step(&map);
        }
        assert!(step(&map).duck);
        map.block("wall", vec3(0., 0.6, -2.), vec3(6., 1.2, 0.2), 0);
        assert!(!step(&map).duck);
    }

    #[test]
    fn vulnerable_bots_skip_exposed_runs_but_take_nearby_cover() {
        let hides = |hp, numbers, x| {
            let mut map = open_field();
            map.block("wall", vec3(x, 1.5, -2.), vec3(2., 3., 0.4), 0);
            let mut me = Player::default();
            me.health.hp = hp;
            let enemy = Player {
                feet: vec3(0., 0., -12.),
                ..default()
            };
            let mut bot = fresh(3);
            bot.squad.numbers = numbers;
            let mut nav = Nav::default();
            for tick in 0..64 {
                // Hit once the bot has spotted the enemy.
                if tick == 4 {
                    me.health.hits = 1;
                }
                bot.think(&map, &mut nav, &me, &[(1, &enemy)]);
                if bot.cover.is_some() {
                    return true;
                }
            }
            false
        };
        use std::cmp::Ordering::{Equal, Less};
        assert!(hides(51, Equal, 4.));
        assert!(!hides(50, Equal, 4.));
        assert!(!hides(100, Less, 4.));
        assert!(hides(50, Less, 1.8));
    }

    #[test]
    fn wounded_bot_hides_then_leaves_cover() {
        let mut map = Range::layout();
        map.block("wall", vec3(2., 1., -2.), vec3(2., 2., 0.4), 0);
        let mut me = Player::default();
        me.health.hits = 1;
        let enemy = Player {
            feet: vec3(0., 0., -8.),
            ..Default::default()
        };
        let mut bot = Bot::new(3, 77);
        let mut hidden = false;
        for _ in 0..180 {
            let cmd = bot.think(&map, &mut Nav::default(), &me, &[(1, &enemy)]);
            cmd.apply(&mut me, &map);
            // The 2 m wall hides the bot standing, so it need not kneel.
            assert!(!cmd.duck, "ducked behind full cover at {}", me.feet);
            if !line_of_sight(&map, &[], enemy.eye(), &me) {
                hidden = true;
            }
            if hidden && line_of_sight(&map, &[], enemy.eye(), &me) {
                return;
            }
        }
        panic!("cover cycle failed at {:?}, hidden={hidden}", me.feet);
    }

    /// Runs the cover cycle of [`wounded_bot_hides_then_leaves_cover`] with
    /// no hit, the enemy firing past the bot every 12 ticks until
    /// `fire_until`. Returns the tick the bot first hid and the first tick
    /// after that the enemy saw it again.
    fn pinned_run(fire_until: u32) -> (u32, Option<u32>) {
        let mut map = Range::layout();
        map.block("wall", vec3(2., 1., -2.), vec3(2., 2., 0.4), 0);
        let mut me = Player::default();
        let enemy = Player {
            feet: vec3(0., 0., -8.),
            ..Default::default()
        };
        let mut bot = Bot::new(3, 77);
        let mut hid = None;
        for tick in 0..900 {
            if tick < fire_until && tick % 12 == 0 {
                // Aim 0.8 m wide of the chest; the wall stops what it meets.
                let from = enemy.eye();
                let past = me.feet + vec3(0.8, 1.2, 0.) - from;
                let to = map
                    .ray(from, past.normalize(), past.length() * 2.)
                    .map_or(from + past * 2., |hit| hit.point);
                bot.near_miss(&me, from, to);
            }
            let cmd = bot.think(&map, &mut Nav::default(), &me, &[(1, &enemy)]);
            cmd.apply(&mut me, &map);
            let seen = line_of_sight(&map, &[], enemy.eye(), &me);
            match hid {
                None if !seen => hid = Some(tick),
                Some(at) if seen => return (at, Some(tick)),
                _ => {}
            }
        }
        (hid.expect("never hid"), None)
    }

    #[test]
    fn near_misses_pin_a_bot_in_cover_until_the_fire_slackens() {
        // Unpinned, the bot hides after a burst and peeks out again soon.
        let (hid, back) = pinned_run(0);
        let normal = back.expect("never came back out") - hid;
        // Under steady fire it stays down, and comes back out once it stops.
        let (hid, back) = pinned_run(400);
        let back = back.expect("stayed down after the fire stopped");
        assert!(back > 400, "peeked at {back} under fire (hid at {hid})");
        assert!(back < 400 + 64 * 4, "stayed down until {back}");
        assert!(back - hid > normal, "{} vs {normal}", back - hid);
    }

    #[test]
    fn only_a_round_passing_close_suppresses() {
        let me = Player::default();
        let mut bot = fresh(3);
        let from = vec3(0., 1.6, -30.);
        // Wide by 2.5 m, and a round striking 4 m short, go unnoticed.
        bot.near_miss(&me, from + Vec3::X * 2.5, vec3(2.5, 1.6, 30.));
        bot.near_miss(&me, from, vec3(0., 1., -4.));
        assert_eq!(bot.suppression, 0.);
        bot.near_miss(&me, from, vec3(0.5, 1.2, 0.));
        let once = bot.suppression;
        assert!(once > 0.3, "{once}");
        // A round striking short, beside the bot, counts too.
        bot.near_miss(&me, from, vec3(0., 0.2, -1.));
        assert!(bot.suppression > once);
        // Steadier bots feel less of it.
        let mut expert = fresh(5);
        expert.suppression = bot.suppression;
        assert!(expert.shaken() < bot.shaken());
    }

    #[test]
    fn a_bot_closes_on_a_heard_enemy_at_a_walk_then_a_shuffle_with_its_rifle_up() {
        let map = open_field();
        let me = Player::default();
        let approach = |skill: u8, metres: f32| {
            let mut bot = fresh(skill);
            bot.hear(&map, &me, 9, vec3(0., 1.5, -metres));
            let mut nav = Nav::default();
            let mut out = bot.think(&map, &mut nav, &me, &[]);
            for _ in 0..16 {
                out = bot.think(&map, &mut nav, &me, &[]);
                assert!(!out.fire, "fired at a sound");
            }
            (out.jog, out.shuffle, out.aim)
        };
        assert_eq!(approach(3, 50.), (true, false, false));
        assert_eq!(approach(3, 20.), (false, false, true));
        assert_eq!(approach(3, 6.), (false, true, true));
        // A novice walks in; it does not think to hush its steps.
        assert_eq!(approach(1, 6.), (false, false, true));
    }

    #[test]
    fn a_bot_looks_round_a_corner_before_it_turns() {
        let look = |waypoints: Vec<Vec3>, feet: Vec3| {
            let mut bot = fresh(3);
            bot.trip = Some(Trip {
                to: *waypoints.last().unwrap(),
                search: None,
                generation: 0,
                route: Some(Route::new(waypoints)),
            });
            bot.corner_look(&Player { feet, ..default() })
        };
        let bend = vec![Vec3::ZERO, vec3(0., 0., -10.), vec3(10., 0., -10.)];
        // Far from the corner it looks where it walks.
        assert_eq!(look(bend.clone(), vec3(0., 0., -1.)), None);
        // Close to it, it looks down the leg that opens to its right.
        let dir = look(bend, vec3(0., 0., -6.)).unwrap().normalize();
        assert!(dir.x > 0.6 && dir.z < 0., "{dir}");
        // A slight bend hides nothing.
        let slight = vec![Vec3::ZERO, vec3(0., 0., -10.), vec3(2., 0., -20.)];
        assert_eq!(look(slight, vec3(0., 0., -6.)), None);
        // Nor does the end of the route.
        assert_eq!(
            look(vec![Vec3::ZERO, vec3(0., 0., -10.)], vec3(0., 0., -6.)),
            None
        );
    }

    /// Whether `threat` can see a soldier of `height` standing at `feet`.
    fn seen(map: &Range, threat: Vec3, feet: Vec3, height: f32) -> bool {
        let soldier = Player {
            feet,
            height,
            ..default()
        };
        line_of_sight(map, &[], threat, &soldier)
    }

    #[test]
    fn a_wall_at_an_angle_gives_cover_and_low_walls_are_knelt_behind() {
        let threat = vec3(0., 1.63, -14.);
        let start = vec3(-3., 0., -1.);
        for (tall, height) in [(false, 1.4), (true, 2.4)] {
            let mut map = Range::default();
            map.block("dirt", vec3(0., -0.5, 0.), vec3(60., 1., 60.), 0);
            // A 4 m wall turned 35 degrees, 3 m from the bot.
            map.block("wall", vec3(1., height / 2., -4.), vec3(4., height, 0.3), 0);
            map.solids_mut().last_mut().unwrap().pose.rotation = Quat::from_rotation_y(0.6);
            assert!(seen(&map, threat, start, KNEEL_HEIGHT), "starts exposed");
            let site = find_cover(&map, &mut Nav::default(), start, threat, None, COVER_REACH)
                .unwrap_or_else(|| panic!("no cover behind the {height} m wall"));
            assert!(!seen(&map, threat, site.at, KNEEL_HEIGHT), "{site:?}");
            assert_eq!(site.low, !tall, "{site:?}");
            assert_eq!(seen(&map, threat, site.at, STAND_HEIGHT), !tall, "{site:?}");
            assert!(site.at.distance(start) < 5., "{site:?}");
            // The bot walks there and is hidden.
            let mut me = Player {
                feet: start,
                ..default()
            };
            let to = site.at - start;
            for _ in 0..64 * 3 {
                let left = (site.at - me.feet).with_y(0.);
                if left.length() < 0.2 {
                    break;
                }
                Input {
                    movement: Vec2::new(0., -0.5),
                    yaw: (-left.x).atan2(-left.z),
                    ..default()
                }
                .apply(&mut me, &map);
            }
            assert!(
                me.feet.distance(site.at) < 0.3,
                "stopped at {} short of {to}",
                me.feet
            );
        }
    }

    #[test]
    fn a_hut_on_a_converted_map_gives_cover() {
        let map = crate::nav::tests::hillside();
        let ground = |x: f32, z: f32| vec3(x, map.surface_height(x, z).unwrap(), z);
        // An enemy uphill to the north; the bot is in the open east of the
        // hut, whose collision mesh is the only cover.
        let threat = ground(0., -14.) + Vec3::Y * 1.63;
        let start = ground(5.5, 4.);
        assert!(seen(&map, threat, start, KNEEL_HEIGHT));
        let site =
            find_cover(&map, &mut Nav::default(), start, threat, None, COVER_REACH).expect("cover");
        assert!(!seen(&map, threat, site.at, KNEEL_HEIGHT), "{site:?}");
        assert!(!site.low, "the hut is 4 m tall: {site:?}");
        // The hut's mesh, not the slope, is what hides it.
        let head = site.at + Vec3::Y * 1.2 - threat;
        let blocker = map.ray(threat, head.normalize(), head.length()).unwrap();
        assert_eq!(blocker.name, "stone", "{site:?}");
        assert!(site.at.distance(start) < 4., "{site:?}");
    }

    /// What a bot tells its teammates.
    fn as_mate(id: u64, bot: &Bot, me: &Player) -> Mate {
        Mate {
            goal: None,
            holding: false,
            id,
            feet: me.feet,
            height: me.height,
            engaging: bot.engaging(),
            sight: None,
            flanking: bot.flanking(),
        }
    }

    fn open_field() -> Range {
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(80., 1., 80.), 0);
        map
    }

    #[test]
    fn escort_bounds_only_after_a_pause_and_stays_out_of_the_firing_lane() {
        let map = open_field();
        for (look, should_pass) in [(Vec3::NEG_Z, true), (Vec3::X, false)] {
            let mut bot = Bot::new(3, 50);
            let mut nav = Nav::default();
            let mut me = Player {
                feet: Vec3::X * 3.,
                ..default()
            };
            for tick in 1..=320 {
                let feet = Vec3::NEG_Z * ((tick as f32 - 16.).clamp(0., 80.) * 0.05);
                let mut mate = human_at(feet);
                mate.sight = Some((feet + Vec3::Y * 1.6, look));
                bot.see_team(&[mate], &[]);
                bot.assign_partner(1, 0);
                bot.squad.team_patrol = true;
                nav.begin_tick();
                bot.think(&map, &mut nav, &me, &[]).apply(&mut me, &map);
                if tick <= 96 {
                    assert!(bot.bound.goal.is_none());
                }
                if should_pass {
                    assert!(me.feet.x > 1.5);
                }
            }
            assert_eq!(me.feet.z < -5., should_pass, "{:?}", me.feet);
        }
    }

    #[test]
    fn escorts_catch_up_then_guard_and_release_on_team_change() {
        let map = open_field();
        let mut nav = Nav::default();
        let mut bot = Bot::new(3, 83);
        let mut me = Player {
            feet: Vec3::ZERO,
            ..default()
        };
        let human = Mate {
            goal: None,
            holding: false,
            id: 1,
            feet: vec3(0., 0., -16.),
            height: STAND_HEIGHT,
            engaging: None,
            sight: None,
            flanking: None,
        };
        for _ in 0..64 * 6 {
            nav.begin_tick();
            bot.see_team(&[human], &[]);
            bot.assign_partner(1, 0);
            let cmd = bot.think(&map, &mut nav, &me, &[]);
            cmd.apply(&mut me, &map);
        }
        let gap = me.feet.distance(human.feet);
        assert!((2.5..=5.1).contains(&gap), "escort gap {gap}");
        assert_eq!(bot.think(&map, &mut nav, &me, &[]).movement, Vec2::ZERO);
        bot.see_team(&[], &[]);
        bot.assign_partner(0, 0);
        assert!(bot.partner().is_none());
        assert_ne!(bot.think(&map, &mut nav, &me, &[]).movement, Vec2::ZERO);
    }

    #[test]
    fn search_projects_recent_motion_but_never_through_a_wall_or_from_radio() {
        let mut map = open_field();
        let mut bot = Bot::new(3, 3);
        bot.see_team(
            &[],
            &[Callout {
                enemy: 7,
                feet: Vec3::ZERO,
                height: STAND_HEIGHT,
            }],
        );
        let mut mem = bot.memories[0].clone();
        mem.tracked = -Vec3::X;
        assert_eq!(bot.search_point(&map, &mem), mem.feet);
        mem.last_visual = Some(0);
        bot.tick = 1;
        assert_eq!(bot.search_point(&map, &mem).x, 2.);
        bot.tick = 65;
        assert_eq!(bot.search_point(&map, &mem), mem.feet);
        bot.tick = 2;
        map.block("wall", vec3(1., 1., 0.), vec3(0.3, 2., 4.), 0);
        assert_eq!(bot.search_point(&map, &mem), mem.feet);
    }

    #[test]
    fn escorts_advance_to_marks_then_return_without_firing_at_them() {
        let mut map = open_field();
        // One obstacle on the way, and a mark too high to stand on.
        map.block("wall", vec3(0., 1.5, -8.), vec3(8., 3., 0.4), 0);
        map.block("wall", vec3(0., 3., -20.), vec3(10., 6., 0.4), 0);
        let mut bot = Bot::new(4, 17);
        let mut me = Player {
            feet: Vec3::ZERO,
            ..default()
        };
        let mut nav = Nav::default();
        let human = human_at(vec3(0., 0., 4.));
        let high = vec3(0., 4., -19.8);
        let next = vec3(15., 0., -16.);
        for mark in [Some(high), Some(next), None] {
            for _ in 0..(10. / DT) as usize {
                nav.begin_tick();
                bot.see_team(&[human], &[]);
                bot.assign_partner(1, 0);
                bot.attack_mark(&map, me.feet, 0, mark);
                let cmd = bot.think(&map, &mut nav, &me, &[]);
                assert!(!cmd.fire && !cmd.aim);
                cmd.apply(&mut me, &map);
            }
            if let Some(at) = mark {
                assert!(
                    me.feet.xz().distance(at.xz()) < 4.6,
                    "{at} from {}",
                    me.feet
                );
                assert!(yaw_offset(me.yaw, at - me.feet) < 0.1);
                assert_eq!(bot.think(&map, &mut nav, &me, &[]).movement, Vec2::ZERO);
            } else {
                assert!(me.feet.distance(human.feet) < 5.2, "{}", me.feet);
            }
        }
    }

    /// A human teammate standing at `feet`.
    fn human_at(feet: Vec3) -> Mate {
        Mate {
            goal: None,
            holding: false,
            id: 1,
            feet,
            height: STAND_HEIGHT,
            engaging: None,
            sight: None,
            flanking: None,
        }
    }

    /// Runs an escort of `human` for `secs`, against `enemy` in plain view
    /// or, with none, a threat its team calls out at `called`.
    fn escort(
        map: &Range,
        bot: &mut Bot,
        me: &mut Player,
        human: Mate,
        enemy: Option<&Player>,
        called: Option<Vec3>,
        secs: u32,
    ) {
        let mut nav = Nav::default();
        let callouts: Vec<Callout> = called
            .map(|feet| Callout {
                enemy: 9,
                feet,
                height: STAND_HEIGHT,
            })
            .into_iter()
            .collect();
        for _ in 0..64 * secs {
            nav.begin_tick();
            bot.see_team(&[human], &callouts);
            bot.assign_partner(1, 0);
            let opponents: Vec<(u64, &Player)> = enemy.map(|e| (9, e)).into_iter().collect();
            let cmd = bot.think(map, &mut nav, me, &opponents);
            cmd.apply(me, map);
        }
    }

    #[test]
    fn a_crossfire_post_watches_the_threat_from_a_second_angle() {
        let map = open_field();
        let threat = vec3(0., 0., -20.);
        let human = vec3(-4., 0., -6.);
        let start = vec3(-4., 0., 0.);
        let post = crossfire_post(
            &map,
            &mut Nav::default(),
            start,
            human,
            threat,
            STAND_HEIGHT,
        )
        .expect("an open courtyard has a second angle");
        let angle = angle_at(threat, human, post);
        assert!(
            (angle - CROSSFIRE_ANGLE).abs() < 0.2,
            "{angle} rad between the lines at {post}"
        );
        assert!(post_clear(human, threat, post), "{post} is in the way");
        // The rule scores the angle at the threat, not nearness to the human.
        assert!(post.distance(human) > 8., "{post} hugs the human");
        // A low wall where the bot can kneel out of sight draws the post.
        let mut walled = open_field();
        // On the fan of tried posts: the fourth step out, just short of the
        // nearest range.
        let swing = CROSSFIRE_MIN + (CROSSFIRE_MAX - CROSSFIRE_MIN) * 0.4;
        let wall = threat + Quat::from_rotation_y(-swing) * (human - threat).normalize() * 12.5;
        walled.block("wall", wall + Vec3::Y * 0.675, vec3(3., 1.35, 0.3), 0);
        let turn = (threat - wall).with_y(0.);
        walled.solids_mut().last_mut().unwrap().pose.rotation =
            Quat::from_rotation_y((-turn.x).atan2(-turn.z));
        let low = crossfire_post(
            &walled,
            &mut Nav::default(),
            start,
            human,
            threat,
            STAND_HEIGHT,
        )
        .unwrap();
        assert!(low.distance(wall) < 2.5, "{low} ignores the wall at {wall}");
        assert!(hidden(&walled, threat + Vec3::Y * 1.6, low, KNEEL_HEIGHT));
        assert!(!hidden(&walled, threat + Vec3::Y * 1.6, low, STAND_HEIGHT));
    }

    #[test]
    fn an_escort_sets_up_crossfire_instead_of_following_behind() {
        let map = open_field();
        let enemy = Player {
            feet: vec3(0., 0., -22.),
            yaw: std::f32::consts::PI,
            ..default()
        };
        let mut human = human_at(vec3(-4., 0., -6.));
        let mut bot = Bot::new(3, 83);
        let mut me = Player {
            feet: vec3(-4., 0., 0.),
            ..default()
        };
        escort(&map, &mut bot, &mut me, human, Some(&enemy), None, 10);
        let angle = angle_at(enemy.feet, human.feet, me.feet);
        assert!(
            angle > CROSSFIRE_MIN - 0.1,
            "followed behind: {angle} rad at the threat from {}",
            me.feet
        );
        assert!(
            post_clear(human.feet, enemy.feet, me.feet),
            "in the way at {}",
            me.feet
        );
        // The human strafes; the bot holds its post.
        let held = bot.post.expect("a post").at;
        for x in [-6., -2., -5.] {
            human.feet.x = x;
            escort(&map, &mut bot, &mut me, human, Some(&enemy), None, 1);
            assert_eq!(bot.post.map(|p| p.at), Some(held), "mirrored a strafe");
        }
        // The human walks over to the bot's side: it takes up a new angle.
        let side = (held - enemy.feet).with_y(0.).normalize();
        human.feet = enemy.feet + side * 14.;
        escort(&map, &mut bot, &mut me, human, Some(&enemy), None, 10);
        assert_ne!(bot.post.map(|p| p.at), Some(held), "kept a spoiled post");
        let angle = angle_at(enemy.feet, human.feet, me.feet);
        assert!(angle > CROSSFIRE_MIN - 0.1, "{angle} rad from {}", me.feet);
        assert!(
            post_clear(human.feet, enemy.feet, me.feet),
            "in the way at {}",
            me.feet
        );
    }

    #[test]
    fn in_a_corridor_an_escort_waits_behind_instead_of_stacking_in_the_doorway() {
        let mut map = open_field();
        // A corridor from z = 0 to z = -16 opening on a yard to the north.
        for x in [-1.4, 1.4] {
            map.block("wall", vec3(x, 1.5, -8.), vec3(0.3, 3., 16.), 0);
        }
        for x in [-21., 21.] {
            map.block("wall", vec3(x, 1.5, -16.), vec3(39., 3., 0.3), 0);
        }
        let human = human_at(vec3(0., 0., -14.));
        let threat = vec3(0., 0., -26.);
        assert!(
            crossfire_post(
                &map,
                &mut Nav::default(),
                vec3(0., 0., -6.),
                human.feet,
                threat,
                1.8
            )
            .is_none(),
            "no second angle from inside the corridor"
        );
        let mut bot = Bot::new(3, 83);
        let mut me = Player {
            feet: vec3(0., 0., -2.),
            ..default()
        };
        escort(&map, &mut bot, &mut me, human, None, Some(threat), 8);
        let back = (me.feet - threat).length() - (human.feet - threat).length();
        assert!(
            back > CROSSFIRE_BEHIND - 1.5,
            "stacked {back} m behind the human, at {}",
            me.feet
        );
        assert!(
            me.feet.distance(human.feet) < 2. * CROSSFIRE_BEHIND + 1.,
            "{}",
            me.feet
        );
    }

    #[test]
    fn human_sight_deters_crossing_and_clears_a_stationary_blocker() {
        let mut map = open_field();
        let mut bot = Bot::new(3, 73);
        let mut me = Player {
            feet: vec3(0., 0., -5.),
            ..default()
        };
        let eye = vec3(0., 1.55, 0.);
        let mut human = human_at(Vec3::ZERO);
        human.sight = Some((eye, Vec3::NEG_Z));
        bot.see_team(&[human], &[]);
        bot.assign_partner(1, 0);
        let mut nav = Nav::default();
        for _ in 0..64 {
            nav.begin_tick();
            bot.think(&map, &mut nav, &me, &[]).apply(&mut me, &map);
        }
        assert!(me.feet.x.abs() > 0.9, "still in the way at {}", me.feet);
        for side in [-1., 1.] {
            me.feet.x = 1.35 * side;
            let step = bot.yield_sightline(&map, &me, 0., -Vec2::X * side);
            assert!(step.x * side >= 0.);
        }
        me.feet = vec3(0., 0., -5.);
        human.sight = Some((eye, Vec3::new(0., 1., -1.).normalize()));
        bot.see_team(&[human], &[]);
        assert_eq!(bot.yield_sightline(&map, &me, 0., Vec2::ZERO), Vec2::ZERO);
        human.sight = Some((eye, Vec3::NEG_Z));
        bot.see_team(&[human], &[]);
        map.block("wall", vec3(0., 1.5, -2.), vec3(5., 3., 0.3), 0);
        assert_eq!(bot.yield_sightline(&map, &me, 0., Vec2::ZERO), Vec2::ZERO);
    }

    #[test]
    fn a_flanker_prefers_a_clear_angle_over_an_empty_but_blind_post() {
        let mut map = open_field();
        let mut bot = Bot::new(3, 73);
        let me = Player {
            feet: vec3(2., 0., 0.),
            ..default()
        };
        let mate = Mate {
            engaging: Some(9),
            ..human_at(Vec3::ZERO)
        };
        let call = Callout {
            enemy: 9,
            feet: vec3(0., 0., -18.),
            height: STAND_HEIGHT,
        };
        // Both right-hand posts fit, but the wall blocks their view.
        map.block("wall", vec3(4., 2., -16.), vec3(0.5, 4., 6.), 0);
        bot.see_team(&[mate], &[call]);
        let at = bot
            .flank_point(&map, &me, &bot.memories[0].clone())
            .unwrap();
        assert!(at.x < 0., "blind post {at}");
    }

    #[test]
    fn cover_considers_a_second_visible_shooter() {
        let mut map = open_field();
        let start = vec3(-2., 0., 0.);
        let front = vec3(0., 1.6, -12.);
        let side = vec3(-9., 1.6, -12.);
        map.block("wall", vec3(1., 1.5, -2.), vec3(4., 3., 0.3), 0);
        let mut nav = Nav::default();
        let near = find_cover(&map, &mut nav, start, front, None, COVER_REACH).unwrap();
        let safer = find_cover(&map, &mut nav, start, front, Some(side), COVER_REACH).unwrap();
        assert!(!hidden(&map, side, near.at, STAND_HEIGHT));
        assert!(hidden(&map, side, safer.at, STAND_HEIGHT));
        assert!(hidden(&map, front, safer.at, STAND_HEIGHT));
    }

    #[test]
    fn a_flanker_avoids_a_blocked_wing_and_tracks_a_moving_callout() {
        let mut map = open_field();
        let mut bot = Bot::new(3, 73);
        let me = Player {
            feet: vec3(2., 0., 0.),
            ..default()
        };
        let mate = Mate {
            engaging: Some(9),
            ..human_at(Vec3::ZERO)
        };
        let mut call = Callout {
            enemy: 9,
            feet: vec3(0., 0., -18.),
            height: STAND_HEIGHT,
        };
        map.block("wall", vec3(9., 2., -14.), vec3(5., 4., 8.), 0);
        bot.see_team(&[mate], &[call]);
        let at = bot
            .flank_point(&map, &me, &bot.memories[0].clone())
            .unwrap();
        assert!(at.x < 0., "chose the blocked wing {at}");
        call.feet.z -= 7.;
        bot.see_team(&[mate], &[call]);
        let next = bot
            .flank_point(&map, &me, &bot.memories[0].clone())
            .unwrap();
        assert!((next.distance(call.feet) - FLANK_RANGE).abs() < 0.1);
        assert!(at.distance(next) > REPLAN);
    }

    #[test]
    fn support_holds_a_clear_lane_but_moves_when_blocked_or_rushed() {
        let map = open_field();
        let mut nav = Nav::default();
        let me = Player {
            feet: Vec3::ZERO,
            ..default()
        };
        let mut bot = Bot::new(3, 80);
        let mut lead = Mate {
            feet: vec3(4., 0., -3.),
            engaging: Some(9),
            ..as_mate(3, &bot, &me)
        };
        let mut step = |mate: Mate, rank, z| {
            bot.see_team(&[mate], &[]);
            bot.assign_partner(0, rank);
            let feet = vec3(0., 0., z);
            let target = Memory {
                id: 9,
                feet,
                tracked: feet,
                height: STAND_HEIGHT,
                last_tick: 0,
                last_visual: Some(0),
                visible: true,
                aim_at: Some(0.7),
                reassess: 0.,
            };
            bot.move_decision(&map, &mut nav, None, &me, Some(&target), &params_for(3))
                .0
        };
        assert_eq!(step(lead, 1, -20.), Vec2::ZERO);
        assert_eq!(step(lead, 0, -20.), Vec2::ZERO, "maintain crossfire");
        lead.engaging = None;
        assert_ne!(step(lead, 0, -20.), Vec2::ZERO, "resume moving");
        lead.flanking = Some(9);
        assert_eq!(step(lead, 0, -20.), Vec2::ZERO, "cover the flank");
        assert_ne!(step(lead, 0, -6.), Vec2::ZERO);
        lead.flanking = None;
        lead.engaging = Some(9);
        assert_ne!(step(lead, 1, -6.), Vec2::ZERO);
        lead.feet = vec3(1., 0., 0.);
        assert_eq!(step(lead, 1, -20.), Vec2::ZERO);
        assert!(step(lead, 0, -20.).x < 0.);
        lead.feet.x = -1.;
        assert!(step(lead, 0, -20.).x > 0.);
        lead.feet = vec3(0., 0., -3.);
        assert_ne!(step(lead, 1, -20.), Vec2::ZERO);
        for x in [-0.5, 0.5] {
            lead.feet = vec3(x, 0., 3.);
            assert!(step(lead, 1, -20.).x * x < 0.);
        }
    }

    /// Runs one bot on its own team for `secs`. `hit` wounds it once it
    /// has held a raised position for a tick. Returns the ticks it held
    /// for each time it took a post, how long the team then rests the
    /// post, in seconds, the team's knowledge and the bot.
    fn watch_run(
        map: &Range,
        secs: f32,
        hit: bool,
    ) -> (Vec<u32>, f32, crate::intel::Intel, Player) {
        use crate::intel::{Intel, Vantage, tests::TOP, vantage};
        let mut intel = Intel::default();
        intel.begin_tick(map, 0);
        intel.vantages.push(Vantage {
            reached: true,
            ..vantage(map, TOP).unwrap()
        });
        let mut nav = Nav::default();
        let mut bot = fresh(3);
        bot.squad.team_patrol = true;
        let mut me = Player {
            feet: vec3(-8., 0., 0.),
            ..default()
        };
        let mut holds: Vec<u32> = Vec::new();
        let mut rest = 0.;
        let mut was = false;
        for _ in 0..(secs / DT) as u32 {
            nav.begin_tick();
            intel.begin_tick(map, 0);
            if hit && was && holds == [1] {
                me.health.hits += 1;
            }
            bot.think_with(map, &mut nav, Some(&mut intel), &me, &[])
                .apply(&mut me, map);
            intel.end_tick(map, &mut nav);
            let now = bot.holding();
            if now && !was {
                holds.push(0);
            }
            if was && !now {
                rest = intel.vantages[0].rest_until.saturating_sub(intel.tick) as f32 * DT;
            }
            if now {
                *holds.last_mut().unwrap() += 1;
            }
            was = now;
        }
        (holds, rest, intel, me)
    }

    #[test]
    fn a_bot_watches_from_a_raised_post_briefly_then_leaves_it_to_rest() {
        let map = crate::intel::tests::tower(true);
        let (holds, rest, intel, me) = watch_run(&map, 45., false);
        assert_eq!(holds.len(), 1, "{holds:?}");
        let secs = holds[0] as f32 * DT;
        assert!((WATCH_SECS.0..=WATCH_SECS.1 + DT).contains(&secs), "{secs}");
        assert!((rest - WATCH_REST).abs() < 0.1, "{rest}");
        let post = intel.vantages[0];
        assert!(
            post.holder.is_none() && post.rest_until > intel.tick,
            "{post:?}"
        );
        assert!(me.feet.distance(post.at) > 3., "left the post: {}", me.feet);
    }

    #[test]
    fn a_hit_on_a_post_ends_the_watch_and_rests_it_longer() {
        let map = crate::intel::tests::tower(true);
        let (holds, rest, _, _) = watch_run(&map, 30., true);
        assert_eq!(holds.len(), 1, "{holds:?}");
        assert!(holds[0] < 4, "{holds:?}");
        assert!((rest - WATCH_SPENT_REST).abs() < 0.1, "{rest}");
    }

    #[test]
    fn exploring_bots_head_for_ground_nobody_has_checked() {
        // The whole field lies within the range's bounds.
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, -47.), vec3(44., 1., 110.), 0);
        let me = Player {
            feet: vec3(0., 0., -45.),
            ..default()
        };
        for seed in 0..20 {
            let mut intel = crate::intel::Intel::default();
            intel.begin_tick(&map, 0);
            intel.look_now(&map, me.feet, Vec3::NEG_Z);
            let seen = me.feet + Vec3::NEG_Z * 20.;
            assert!(intel.staleness(seen) < crate::intel::STALE_SECS * 0.5);
            let mut bot = Bot::new(3, seed);
            bot.squad.team_patrol = true;
            let goal = bot
                .patrol_goal(&map, &me, Some(&mut intel), None)
                .expect("a goal");
            assert!(
                intel.staleness(goal) > crate::intel::STALE_SECS * 0.5,
                "seed {seed}: {goal}"
            );
        }
    }

    #[test]
    fn a_pair_follower_keeps_a_loose_leash_and_waits_out_a_short_loss_of_sight() {
        let open = open_field();
        let mut walled = open_field();
        walled.block("wall", vec3(0., 1.5, -5.), vec3(6., 3., 0.3), 0);
        let me = Player::default();
        let mut bot = fresh(3);
        let lead_at = |bot: &mut Bot, z: f32| {
            let lead = Mate {
                id: 7,
                feet: vec3(0., 0., z),
                height: STAND_HEIGHT,
                ..Mate::default()
            };
            bot.see_team(&[lead], &[]);
            bot.assign_partner(0, 1);
        };
        lead_at(&mut bot, -10.);
        assert_eq!(
            bot.regroup(&open, &me),
            None,
            "10 m in sight is close enough"
        );
        lead_at(&mut bot, -16.);
        assert!(bot.regroup(&open, &me).is_some());
        lead_at(&mut bot, -8.);
        assert!(bot.regroup(&open, &me).is_some(), "closes in to 6 m");
        lead_at(&mut bot, -5.);
        assert_eq!(bot.regroup(&open, &me), None);
        lead_at(&mut bot, -10.);
        for _ in 0..LEASH_HIDDEN {
            assert_eq!(bot.regroup(&walled, &me), None);
        }
        assert!(bot.regroup(&walled, &me).is_some(), "out of sight too long");
    }

    #[test]
    fn bots_climb_down_off_ladders_and_walk_past_them() {
        let mut map = open_field();
        map.5.ladders.push(crate::sim::maps::Ladder {
            base: Vec3::ZERO,
            height: 5.,
            normal: Vec2::Y,
            vehicle: false,
        });
        let bot = fresh(3);
        let ahead = Vec2::new(0., -1.);
        // Halfway up the rungs.
        let mut me = Player {
            feet: vec3(0., 2., 0.42),
            climbing: true,
            ..default()
        };
        for _ in 0..64 * 2 {
            let movement = bot.mind_ladders(&map, &me, ahead);
            me.walk(&map, movement, false, DT);
        }
        assert!(me.feet.y < 0.05 && !me.climbing, "{}", me.feet);
        // At its foot, pressing on would grab it.
        me.feet = vec3(0., 0., 0.6);
        for _ in 0..32 {
            let movement = bot.mind_ladders(&map, &me, ahead);
            me.walk(&map, movement, false, DT);
            assert!(!me.climbing && me.feet.y < 0.05, "{}", me.feet);
        }
        me.feet = vec3(5., 0., 5.);
        assert_eq!(bot.mind_ladders(&map, &me, ahead), ahead);
    }

    #[test]
    fn team_patrol_ignores_empty_spawns_even_without_a_human() {
        let mut map = open_field();
        let me = Player {
            feet: Vec3::NEG_Z * 14.,
            ..default()
        };
        let mut bot = fresh(3);
        bot.squad.team_patrol = true;
        map.5.spawns = vec![[16., -14.]];
        let goal = bot.patrol_goal(&map, &me, None, None).unwrap();
        assert!((goal.distance(me.feet) - PATROL_MIN).abs() < 0.01);
        assert!(goal.distance(Vec3::new(16., 0., -14.)) > 5.);
        map.5.spawns.clear();
        let mut other = fresh(3);
        other.squad.team_patrol = true;
        assert_eq!(other.patrol_goal(&map, &me, None, None), Some(goal));
    }

    #[test]
    fn map_blip_turns_attention_without_giving_a_target() {
        let mut bot = fresh(5);
        let map = open_field();
        let mut nav = Nav::default();
        let mut me = Player::default();
        for _ in 0..64 {
            nav.begin_tick();
            bot.read_map(
                me.feet,
                &[crate::net::radar::Blip {
                    at: Vec2::X * 18.,
                    alpha: 0.35,
                    exact: false,
                }],
            );
            let cmd = bot.think(&map, &mut nav, &me, &[]);
            assert!(!cmd.fire && !cmd.aim && !cmd.throw);
            assert!(bot.engaging().is_none() && bot.callouts().next().is_none());
            me.yaw = cmd.yaw;
        }
        assert!(forward_vec(me.yaw, 0.).x > 0.9);
        bot.read_map(me.feet, &[]);
        assert!(bot.map_cue.is_none());
    }

    #[test]
    fn escort_finds_the_other_side_of_a_mesh_door_on_sloping_ground() {
        let map = crate::nav::tests::hillside();
        for x in [-1.2, 1.2] {
            let mut human = human_at(vec3(x, map.surface_height(x, 6.).unwrap(), 6.));
            human.sight = Some((human.feet + Vec3::Y * 1.55, vec3(-x, 0., -3.).normalize()));
            let post = door_post(&map, human).unwrap();
            assert!(post.at.x * x < 0. && post.at.z > 3. && post.watch.z < 3.);
        }
    }

    #[test]
    fn escort_covers_opposite_jamb_of_untagged_opening() {
        let mut map = open_field();
        for sign in [-1., 1.] {
            map.block("wall", vec3(sign * 3.6, 1.5, -3.), vec3(5., 3., 0.3), 0);
        }
        for sign in [-1., 1.] {
            let mut human = human_at(Vec3::X * sign * 1.2);
            let dir = (Vec3::NEG_Z * 3. - human.feet).normalize();
            human.sight = Some((human.feet + Vec3::Y * 1.55, dir));
            let post = door_post(&map, human).unwrap();
            assert!(post.at.x * sign < -1. && post.at.z > -3.);
            let mut nav = Nav::default();
            let mut bot = fresh(3);
            let mut me = Player {
                feet: human.feet + Vec3::Z * 3.,
                ..default()
            };
            for _ in 0..64 * 6 {
                nav.begin_tick();
                bot.see_team(&[human], &[]);
                bot.assign_partner(1, 0);
                let cmd = bot.think(&map, &mut nav, &me, &[]);
                assert!(!cmd.fire);
                cmd.apply(&mut me, &map);
                assert!(me.feet.z > -2.6);
            }
            assert!(
                me.feet.distance(post.at) < 0.6,
                "{:?} wanted {:?}",
                me.feet,
                post.at
            );
            assert!(
                forward_vec(me.yaw, 0.).dot((post.watch - me.feet).with_y(0.).normalize()) > 0.95
            );
            bot.assign_partner(0, 0);
            assert!(bot.doorway.is_none());
        }
        map.block("wall", vec3(0., 0.45, -3.), vec3(2.2, 0.9, 0.3), 0);
        let mut human = human_at(Vec3::X);
        human.sight = Some((Vec3::X + Vec3::Y * 1.55, vec3(-1., 0., -3.).normalize()));
        assert!(door_post(&map, human).is_none());
    }

    #[test]
    fn distant_pair_returns_to_human_in_team_deathmatch() {
        let map = open_field();
        let mut nav = Nav::default();
        for rank in [1, 2] {
            let mut bot = Bot::new(3, 80);
            let mut me = Player {
                feet: Vec3::NEG_Z * 34.,
                ..default()
            };
            let mut human = human_at(Vec3::ZERO);
            human.sight = Some((Vec3::Y * 1.6, Vec3::NEG_Z));
            let mate = Mate {
                id: 3,
                feet: me.feet + Vec3::X * 3.,
                ..human_at(Vec3::ZERO)
            };
            bot.see_team(&[human, Mate { id: 2, ..mate }, mate], &[]);
            bot.assign_partner(1, rank);
            assert!(bot.patrol_anchor(me.feet).is_none());
            let squad = Squad {
                team_patrol: true,
                ..default()
            };
            bot.orders(&map, me.feet, rank, None, squad);
            bot.patrol_to = Some(-Vec3::X * 34.);
            for _ in 0..64 * 12 {
                nav.begin_tick();
                bot.think(&map, &mut nav, &me, &[]).apply(&mut me, &map);
                if me.feet.length() < 14. {
                    break;
                }
            }
            assert!(me.feet.length() < 14., "rank {rank} at {:?}", me.feet);
            bot.orders(&map, me.feet, rank, Some(Vec3::X * 30.), squad);
            assert!(bot.patrol_anchor(me.feet).is_none());
            bot.orders(&map, me.feet, rank, None, squad);
            bot.see_team(&[mate], &[]);
            assert!(bot.patrol_anchor(me.feet).is_none());
        }
    }

    #[test]
    fn remaining_bots_pair_without_following_each_other_or_ignoring_close_danger() {
        let mut bot = Bot::new(3, 80);
        let me = Player {
            feet: Vec3::ZERO,
            ..default()
        };
        let human = as_mate(1, &bot, &me);
        let lead = Mate {
            engaging: Some(9),
            ..as_mate(3, &bot, &me)
        };
        bot.see_team(&[human, as_mate(2, &bot, &me), lead], &[]);
        bot.assign_partner(1, 1);
        assert!(bot.partner().is_none());
        bot.assign_partner(1, 2);
        assert_eq!(bot.partner().unwrap().id, 3);
        for (id, z) in [(8, -12.), (9, -15.)] {
            let feet = vec3(0., 0., z);
            bot.memories.push(Memory {
                id,
                feet,
                tracked: feet,
                height: STAND_HEIGHT,
                last_tick: 0,
                last_visual: Some(0),
                visible: true,
                aim_at: Some(0.7),
                reassess: 0.,
            });
        }
        assert_eq!(bot.pick_target(&me).unwrap().id, 9);
        bot.memories[1].visible = false;
        assert_eq!(bot.pick_target(&me).unwrap().id, 8);
        let contact = bot.memories[1].clone();
        let map = open_field();
        bot.mates[1].flanking = Some(9);
        assert!(bot.flank_point(&map, &me, &contact).is_none());
        bot.mates[1].flanking = None;
        assert!(bot.flank_point(&map, &me, &contact).is_some());
        bot.memories[1].visible = true;
        bot.memories[0].feet.z = -4.;
        assert_eq!(bot.pick_target(&me).unwrap().id, 8);
    }

    #[test]
    fn a_pair_fights_from_the_front_and_works_round_the_side() {
        // A 3 m wall hides the enemy from B; A sees past its left end.
        let mut map = open_field();
        map.block("wall", vec3(0., 1.5, -8.), vec3(8., 3., 0.4), 0);
        let enemy = Player {
            feet: vec3(0., 0., -15.),
            ..default()
        };
        let mut a = Bot::new(3, 11);
        let mut b = Bot::new(3, 12);
        let mut me_a = Player {
            feet: vec3(-10., 0., 0.),
            yaw: 0.6,
            ..default()
        };
        // B's shortest way round is the same end of the wall as A's view.
        let mut me_b = Player {
            feet: vec3(-2., 0., 0.),
            ..default()
        };
        let mut nav = Nav::default();
        let (mut a_fired, mut b_saw) = (false, None);
        for _ in 0..64 * 12 {
            nav.begin_tick();
            let (mate_a, mate_b) = (as_mate(1, &a, &me_a), as_mate(2, &b, &me_b));
            let calls_a: Vec<_> = a.callouts().collect();
            let calls_b: Vec<_> = b.callouts().collect();
            a.see_team(&[mate_b], &calls_b);
            b.see_team(&[mate_a], &calls_a);
            let cmd_a = a.think(&map, &mut nav, &me_a, &[(9, &enemy)]);
            let cmd_b = b.think(&map, &mut nav, &me_b, &[(9, &enemy)]);
            a_fired |= cmd_a.fire;
            cmd_a.apply(&mut me_a, &map);
            cmd_b.apply(&mut me_b, &map);
            if b.engaging() == Some(9) && b_saw.is_none() {
                b_saw = Some(me_b.feet);
            }
        }
        assert!(a_fired, "A never fired from the front");
        let seen_from = b_saw.expect("B never got round to see the enemy");
        let bearing = |p: Vec3| (p - enemy.feet).with_y(0.).normalize();
        let apart = bearing(seen_from).angle_between(bearing(vec3(-10., 0., 0.)));
        assert!(
            apart > 0.9,
            "B saw the enemy from {seen_from}, only {apart} rad round from A"
        );
    }

    #[test]
    fn covering_fire_only_while_a_teammate_works_round() {
        let map = open_field();
        let enemy = Player {
            feet: vec3(0., 0., -15.),
            ..default()
        };
        let mate = |flanking| Mate {
            goal: None,
            holding: false,
            id: 2,
            feet: vec3(12., 0., -4.),
            height: STAND_HEIGHT,
            engaging: None,
            sight: None,
            flanking,
        };
        // A wall that goes up just in front of the bot once the enemy is out
        // of sight takes the covering fire instead of the enemy's cover
        // (#313).
        for (flanking, walled) in [(None, false), (Some(9), false), (Some(9), true)] {
            let mut bot = Bot::new(3, 5);
            let mut me = Player::default();
            // Fight the enemy in sight for three seconds, then lose them.
            for _ in 0..64 * 3 {
                bot.see_team(&[mate(flanking)], &[]);
                bot.think(&map, &mut Nav::default(), &me, &[(9, &enemy)])
                    .apply(&mut me, &map);
                me.ammo = 30;
            }
            let mut fired = 0;
            let mut after = open_field();
            if walled {
                after.block(
                    "wall",
                    me.eye().with_y(1.) + Vec3::NEG_Z * 2.,
                    vec3(4., 3., 0.3),
                    0,
                );
            }
            for tick in 0..64 * 4 {
                bot.see_team(&[mate(flanking)], &[]);
                let cmd = bot.think(&after, &mut Nav::default(), &me, &[]);
                if cmd.fire {
                    fired += 1;
                    assert!(tick as f32 * DT <= SUPPRESS_SECS + 0.1, "fired at {tick}");
                }
                assert!(!cmd.reload, "reloaded instead of covering");
                me.ammo = 30;
            }
            assert_eq!(
                fired > 0,
                flanking.is_some() && !walled,
                "{fired} shots, flanking {flanking:?}, walled {walled}"
            );
        }
    }

    /// Where each shot a bot fires in `secs` lands, standing still at the origin
    /// against `enemy`: the name of the solid it hits, or `None` for open air
    /// (a hit on the enemy or a miss).
    fn shots_landing(
        map: &Range,
        enemy: &Player,
        skill: u8,
        secs: u32,
    ) -> Vec<Option<&'static str>> {
        let mut bot = Bot::new(skill, 7);
        let mut me = Player::default();
        let mut landed = Vec::new();
        for _ in 0..64 * secs {
            let cmd = bot.think(map, &mut Nav::default(), &me, &[(9, enemy)]);
            cmd.apply(&mut me, map);
            me.feet = Vec3::ZERO;
            me.speed = Vec3::ZERO;
            me.ammo = 30;
            if cmd.fire {
                landed.push(
                    map.shoot(me.eye(), me.rot(), me.barrel())
                        .hit
                        .map(|h| h.name),
                );
            }
        }
        landed
    }

    #[test]
    fn bots_do_not_empty_their_rifles_into_a_wall_the_target_hides_behind() {
        // A stone wall a metre in front of the enemy hides the chest and the
        // hips; only the head shows over it (#313).
        let mut map = open_field();
        map.block("stone wall", vec3(0., 0.675, -14.), vec3(3., 1.35, 0.3), 0);
        let enemy = Player {
            feet: vec3(0., 0., -15.),
            ..default()
        };
        // Before the fix 77–84% of every bot's shots went into the wall.
        // Skilled bots now put none there; a novice's aim noise still clips
        // the top now and then.
        for (skill, most) in [(1, 0.2), (3, 0.), (5, 0.)] {
            let landed = shots_landing(&map, &enemy, skill, 6);
            let into_wall = landed.iter().filter(|h| **h == Some("stone wall")).count();
            assert!(
                into_wall as f32 <= most * landed.len() as f32,
                "skill {skill}: {into_wall} of {} shots hit the wall",
                landed.len()
            );
            assert!(landed.len() > 20, "skill {skill} rarely fired at the head");
        }
        // Fully behind the wall the bot holds fire.
        let crouched = Player {
            feet: vec3(0., 0., -15.),
            height: 1.2,
            ..default()
        };
        assert!(shots_landing(&map, &crouched, 5, 4).is_empty());
        // In the open it still engages.
        let open = open_field();
        assert!(shots_landing(&open, &enemy, 5, 4).len() > 3);
    }

    /// Mean aim error, in radians, at each round of a burst (index 0 is the
    /// first round), for a bot standing still and firing at a soldier `range`
    /// metres away, plus how many shots each index has.
    fn burst_errors(skill: u8, range: f32, secs: u32) -> Vec<(f32, usize)> {
        let map = open_field();
        let enemy = Player {
            feet: vec3(0., 0., -range),
            ..default()
        };
        let chest = enemy.feet + Vec3::Y * enemy.height * 0.55;
        let mut bot = Bot::new(skill, 11);
        let mut me = Player::default();
        let mut sums: Vec<(f32, usize)> = Vec::new();
        let mut round = 0usize;
        for _ in 0..64 * secs {
            let mut cmd = bot.think(&map, &mut Nav::default(), &me, &[(9, &enemy)]);
            // Hold the standing stance constant for this accuracy measurement.
            cmd.duck = false;
            let shot = cmd.apply(&mut me, &map);
            me.feet = Vec3::ZERO;
            me.speed = Vec3::ZERO;
            me.ammo = me.ammo.max(5);
            if !cmd.fire {
                round = 0;
            }
            if let Some(shot) = shot {
                let err = (shot.end - shot.muzzle).angle_between(chest - shot.muzzle);
                if sums.len() <= round {
                    sums.resize(round + 1, (0., 0));
                }
                sums[round].0 += err;
                sums[round].1 += 1;
                round += 1;
            }
        }
        sums.into_iter()
            .map(|(sum, n)| (sum / n.max(1) as f32, n))
            .collect()
    }

    /// The share of a bot's rounds that pass within a torso of a soldier
    /// `range` metres away while the bot holds `gait` (local m/s: x right,
    /// z back), with the same skill, weapon and stance each time (#540).
    fn hit_rate(skill: u8, range: f32, gait: Vec3, secs: u32) -> f32 {
        let map = open_field();
        let enemy = Player {
            feet: vec3(0., 0., -range),
            ..default()
        };
        let chest = enemy.feet + Vec3::Y * enemy.height * 0.55;
        let mut bot = Bot::new(skill, 23);
        let mut me = Player::default();
        let (mut hits, mut shots) = (0, 0);
        for _ in 0..64 * secs {
            let mut cmd = bot.think(&map, &mut Nav::default(), &me, &[(9, &enemy)]);
            // Hold the standing stance constant for this accuracy measurement.
            cmd.duck = false;
            let shot = cmd.apply(&mut me, &map);
            me.feet = Vec3::ZERO;
            me.speed = Quat::from_rotation_y(me.yaw) * gait;
            me.ammo = me.ammo.max(5);
            if let Some(shot) = shot {
                let dir = (shot.end - shot.muzzle).normalize();
                let off = (chest - shot.muzzle).reject_from(dir);
                shots += 1;
                if off.x.abs().max(off.z.abs()) < 0.22 && off.y.abs() < 0.4 {
                    hits += 1;
                }
            }
        }
        assert!(shots > 20, "{shots} shots");
        hits as f32 / shots as f32
    }

    #[test]
    fn walking_and_strafing_bots_give_up_accuracy_but_stay_dangerous_up_close() {
        let still = Vec3::ZERO;
        let walk = Vec3::new(0., 0., -3.2);
        let strafe = Vec3::new(3.2, 0., 0.);
        for skill in [3, 5] {
            let rate = |range, gait| hit_rate(skill, range, gait, 40);
            let (s, w, x) = (rate(30., still), rate(30., walk), rate(30., strafe));
            println!("skill {skill} at 30 m: still {s:.2} walk {w:.2} strafe {x:.2}");
            assert!(w < s * 0.7, "skill {skill}: walking {w} against still {s}");
            assert!(x < s * 0.7, "skill {skill}: strafing {x} against still {s}");
            // Up close a moving bot still lands most of its rounds.
            let close = rate(6., strafe);
            assert!(close > 0.6, "skill {skill}: {close} at 6 m on the move");
        }
        // A bot that stops settles back to its stationary aim within a second.
        let mut bot = Bot::new(4, 3);
        let mut me = Player {
            speed: Vec3::new(3.2, 0., 0.),
            ..default()
        };
        for _ in 0..64 {
            bot.move_unsettle = settle_toward(bot.move_unsettle, gait_unsteadiness(&me));
        }
        assert!(bot.move_unsettle > 0.9);
        me.speed = Vec3::ZERO;
        for _ in 0..64 {
            bot.move_unsettle = settle_toward(bot.move_unsettle, gait_unsteadiness(&me));
        }
        assert!(bot.move_unsettle < 0.02, "{}", bot.move_unsettle);
    }

    #[test]
    fn even_an_expert_needs_time_to_correct_the_first_kick() {
        let mut bot = fresh(5);
        let me = Player {
            pitch: 0.012,
            ..default()
        };
        bot.last_aim = Some(Vec2::ZERO);
        bot.held = DT;
        assert_eq!(bot.recoil_climb(&me, &params_for(5)).y, me.pitch);
        bot.held = 0.1;
        let corrected = bot.recoil_climb(&me, &params_for(5)).y;
        assert!(corrected > me.pitch * 0.8 && corrected < me.pitch);
    }

    #[test]
    fn sustained_fire_climbs_off_the_target_but_short_bursts_stay_on() {
        // Bots used to cancel every round's climb within a tick, so the
        // eighth round of a burst landed as tight as the second (#320).
        let mean = |e: &[(f32, usize)], rounds: std::ops::Range<usize>| {
            let picked = &e[rounds.start.min(e.len())..rounds.end.min(e.len())];
            let n: usize = picked.iter().map(|(_, n)| n).sum();
            picked.iter().map(|(a, n)| a * *n as f32).sum::<f32>() / n.max(1) as f32
        };
        for (skill, later_from, grows) in [(5, 5, 1.8), (3, 4, 1.3)] {
            let e = burst_errors(skill, 20., 30);
            let (early, later) = (mean(&e, 0..3), mean(&e, later_from..usize::MAX));
            // The first three rounds stay inside a torso at 20 m.
            assert!(early < 0.011, "skill {skill}: early rounds off by {early}");
            assert!(
                later > early * grows,
                "skill {skill}: later rounds {later} rad against early {early} rad"
            );
        }
    }

    #[test]
    fn no_shot_is_fired_through_a_teammate() {
        let map = open_field();
        let enemy = Player {
            feet: vec3(0., 0., -15.),
            ..default()
        };
        let mut bot = Bot::new(5, 3);
        let mut me = Player::default();
        let mut mate = Mate {
            goal: None,
            holding: false,
            id: 2,
            feet: vec3(0.2, 0., -7.),
            height: STAND_HEIGHT,
            engaging: Some(9),
            sight: None,
            flanking: None,
        };
        for tick in 0..64 * 6 {
            if tick == 64 * 3 {
                // The teammate steps out of the line of fire.
                mate.feet.x = 3.;
            }
            bot.see_team(&[mate], &[]);
            let cmd = bot.think(&map, &mut Nav::default(), &me, &[(9, &enemy)]);
            if tick < 64 * 3 {
                assert!(!cmd.fire, "fired through the teammate at {tick}");
            } else if cmd.fire {
                return;
            }
            // Aim and raise the sights, but stay put behind the teammate.
            cmd.apply(&mut me, &map);
            me.feet = Vec3::ZERO;
            me.ammo = 30;
        }
        panic!("never fired once the line was clear");
    }

    #[test]
    fn a_called_out_enemy_is_forgotten_when_nobody_sees_them() {
        let map = open_field();
        let mut bot = Bot::new(3, 8);
        let me = Player::default();
        let call = Callout {
            enemy: 9,
            feet: vec3(0., 0., -30.),
            height: STAND_HEIGHT,
        };
        let mate = Mate {
            goal: None,
            holding: false,
            id: 2,
            feet: vec3(-12., 0., -20.),
            height: STAND_HEIGHT,
            engaging: Some(9),
            sight: None,
            flanking: None,
        };
        for _ in 0..64 {
            bot.see_team(&[mate], &[call]);
            bot.think(&map, &mut Nav::default(), &me, &[]);
        }
        assert!(bot.memories.iter().any(|m| m.id == 9 && !m.visible));
        assert_eq!(bot.flanking(), Some(9), "works round the called-out enemy");
        let quiet = Mate {
            engaging: None,
            ..mate
        };
        for _ in 0..(64. * (FORGET_SECS + 0.5)) as usize {
            bot.see_team(&[quiet], &[]);
            bot.think(&map, &mut Nav::default(), &me, &[]);
        }
        assert!(
            bot.memories.is_empty(),
            "still remembers {:?}",
            bot.memories.len()
        );
        assert_eq!(bot.flanking(), None);
    }

    #[test]
    fn bot_patrol_and_target_acquisition() {
        let map = Range::layout();
        gunfire_behind_turns_an_unaware_bot_without_firing(&map);
        alone_patrols_without_firing_or_aiming(&map);
        empty_magazine_triggers_reload_even_without_targets(&map);
        visible_target_steers_yaw_and_requests_ads(&map);
    }

    fn gunfire_behind_turns_an_unaware_bot_without_firing(map: &Range) {
        let mut bot = fresh(3);
        let mut me = Player {
            feet: vec3(-2., 0., -5.),
            ..Default::default()
        };
        bot.hear(map, &me, 9, vec3(-2., 1.5, 25.));
        // Allow for the hearing delay plus a 180° turn at 130°/s.
        for _ in 0..108 {
            let out = bot.think(map, &mut Nav::default(), &me, &[]);
            assert!(!out.fire && !out.aim);
            me.yaw = out.yaw;
        }
        let pi = std::f32::consts::PI;
        let off = ((me.yaw - pi + pi).rem_euclid(std::f32::consts::TAU) - pi).abs();
        assert!(off < 0.4, "{}", me.yaw);
    }

    #[test]
    fn footsteps_behind_turn_a_bot_without_granting_a_target() {
        let map = open_field();
        let mut me = Player::default();
        let mut bot = fresh(3);
        bot.hear_step(&map, &me, 9, vec3(0., 0.2, 8.), 12.);
        let mut nav = Nav::default();
        // Allow for the hearing delay plus a 180° turn at 130°/s. The rifle
        // may come up for the contact, but no shot goes off.
        for _ in 0..108 {
            let cmd = bot.think(&map, &mut nav, &me, &[]);
            assert!(!cmd.fire);
            me.yaw = cmd.yaw;
        }
        assert!(forward_vec(me.yaw, 0.).z > 0.9);
    }

    #[test]
    fn footsteps_give_a_bearing_but_never_a_shot_through_a_wall() {
        let mut map = open_field();
        let me = Player::default();
        let mut bot = fresh(5);
        let source = Vec3::Y * 0.2;
        bot.hear_step(&map, &me, 1, source + Vec3::Z * 13., 12.);
        assert!(bot.memories.is_empty());
        map.block("wall", vec3(0., 2., -2.), vec3(12., 4., 0.3), 0);
        bot.hear_step(&map, &me, 1, source - Vec3::Z * 8., 12.);
        assert!(bot.memories.is_empty());
        let enemy = Player {
            feet: -Vec3::Z * 5.,
            ..default()
        };
        bot.hear_step(&map, &me, 1, source + enemy.feet, 12.);
        let heard = &bot.memories[0];
        assert!(heard.feet.z < 0. && heard.feet != enemy.feet);
        assert!(heard.last_visual.is_none() && heard.aim_at.is_none());
        let mut nav = Nav::default();
        for _ in 0..128 {
            assert!(!bot.think(&map, &mut nav, &me, &[(1, &enemy)]).fire);
        }
    }

    #[test]
    fn walls_and_distance_blur_or_mute_gunfire() {
        let mut map = Range::default();
        map.block("wall", vec3(0., 1.5, -20.), vec3(6., 3., 0.4), 0);
        let me = Player::default();
        let error = |map: &Range, source: Vec3| {
            let mut total = 0.;
            for seed in 0..64 {
                let mut bot = Bot::new(3, seed);
                bot.hear(map, &me, 9, source);
                let heard = bot.memories.first().map(|m| m.feet)?;
                total += (heard - me.feet).angle_between(source.with_y(0.) - me.feet);
            }
            Some(total / 64.)
        };
        let open = error(&map, vec3(30., 1.5, -30.)).unwrap();
        let muffled = error(&map, vec3(0., 1.5, -42.)).unwrap();
        assert!(muffled > open * 2., "{open} {muffled}");
        assert!(error(&map, vec3(0., 1.5, -100.)).is_none());
        assert!(error(&map, vec3(100., 1.5, -100.)).is_some());
        assert!(error(&map, vec3(0., 1.5, -200.)).is_none());
    }

    fn alone_patrols_without_firing_or_aiming(map: &Range) {
        let mut bot = fresh(3);
        let me = Player {
            feet: vec3(-2., 0., -5.),
            ..Default::default()
        };
        let out = bot.think(map, &mut Nav::default(), &me, &[]);
        assert!(!out.fire);
        assert!(!out.aim);
        assert!(!out.reload);
    }

    fn empty_magazine_triggers_reload_even_without_targets(map: &Range) {
        let mut bot = fresh(3);
        let me = Player {
            feet: vec3(-2., 0., -5.),
            ammo: 0,
            ..Default::default()
        };
        let out = bot.think(map, &mut Nav::default(), &me, &[]);
        assert!(out.reload);
    }

    fn visible_target_steers_yaw_and_requests_ads(map: &Range) {
        let mut bot = fresh(5);
        let me = Player {
            feet: vec3(-2., 0., -5.),
            yaw: 0.6,
            ..Default::default()
        };
        let target = Player {
            feet: vec3(-2., 0., -20.),
            ..Default::default()
        };
        // Off-centre, spotting takes a few ticks.
        let out = (0..8)
            .map(|_| bot.think(map, &mut Nav::default(), &me, &[(1, &target)]))
            .find(|out| out.aim)
            .expect("bot should raise sights on acquired target");
        // Target is at negative Z; desired yaw ≈ 0. Current yaw is 0.6 radians.
        // The bot should move yaw a step toward 0.
        assert!((out.yaw - me.yaw).abs() > 0.0);
    }

    #[test]
    fn bot_visibility_and_target_loss() {
        let map = Range::layout();
        a_dense_smoke_cloud_hides_the_target_until_it_thins(&map);
        wall_blocks_line_of_sight_and_prevents_fire(&map);
        dropped_opponents_leave_memory(&map);
        dead_opponents_are_dropped_from_memory(&map);
    }

    fn a_dense_smoke_cloud_hides_the_target_until_it_thins(map: &Range) {
        let me = Player {
            feet: vec3(-2., 0., -5.),
            ..Default::default()
        };
        let target = Player {
            feet: vec3(-2., 0., -20.),
            ..Default::default()
        };
        let mut cloud = crate::sim::Smoke::new(vec3(-2., 0., -12.));
        cloud.settle(map);
        let mut bot = fresh(5);
        cloud.age = 5.;
        let sees = |bot: &mut Bot, cloud: &crate::sim::Smoke| {
            let clouds = std::slice::from_ref(cloud);
            bot.see_conditions(Visibility::new(map, Environment::default()), clouds);
        };
        sees(&mut bot, &cloud);
        for _ in 0..64 {
            let out = bot.think(map, &mut Nav::default(), &me, &[(1, &target)]);
            assert!(!out.aim && !out.fire, "the bot saw through the smoke");
        }
        // A grenade in the smoke opens it to bots as well.
        let mut torn = [cloud.clone()];
        let blast = crate::sim::Puncture::Blast(vec3(-2., 0.1, -12.));
        crate::sim::puncture(&mut torn, blast, 0.);
        torn[0].age += 0.3;
        let mut other = fresh(6);
        sees(&mut other, &torn[0]);
        let aims_soon = |bot: &mut Bot| {
            (0..4).any(|_| {
                bot.think(map, &mut Nav::default(), &me, &[(1, &target)])
                    .aim
            })
        };
        assert!(aims_soon(&mut other), "the blast cleared the smoke");
        cloud.age = crate::sim::SMOKE_SECONDS - 0.5;
        sees(&mut bot, &cloud);
        assert!(aims_soon(&mut bot), "thin smoke no longer hides the target");
    }

    #[test]
    fn a_bot_holding_a_corner_watches_the_open_approach() {
        let mut map = open_field();
        map.block("wall", vec3(0., 2., -1.), vec3(20., 4., 0.2), 0);
        map.block("wall", vec3(1., 2., 0.), vec3(0.2, 4., 20.), 0);
        let mut me = Player::default();
        let mut bot = fresh(3);
        // A persistent radar cue beyond the corner must not pin the gaze.
        bot.map_cue = Some(Vec2::new(8., -8.));
        let mut nav = Nav::default();
        for _ in 0..128 {
            let cmd = bot.think(&map, &mut nav, &me, &[]);
            assert!(!cmd.fire);
            me.yaw = cmd.yaw;
            me.pitch = cmd.pitch;
        }
        assert!(
            map.ray(me.eye(), forward_vec(me.yaw, me.pitch), 6.)
                .is_none()
        );
    }

    #[test]
    fn spotting_distance_follows_the_maps_rendered_fog() {
        let mut map = open_field();
        map.5.environment = Some(crate::sim::maps::MapEnvironment {
            fog_start: Some(19.),
            fog_end: Some(130.),
            ..default()
        });
        let vis = Visibility::new(&map, Environment::default());
        let curve = Atmosphere::of_map(map.5.environment.as_ref())
            .fog_curve()
            .unwrap();
        assert_eq!(vis.delay(19.), Some(0.));
        assert!(vis.delay(55.).unwrap() > 0.);
        assert!((curve.haze(vis.limit)[1] - 0.65).abs() < 0.001);
        assert!(vis.delay(74.).is_none());
    }

    #[test]
    fn dense_fog_breaks_visual_contact_until_the_weather_clears() {
        let map = open_field();
        let me = Player::default();
        let target = Player {
            feet: vec3(0., 0., -32.),
            ..default()
        };
        let mut bot = fresh(5);
        let mut nav = Nav::default();
        for (weather, visible) in [
            (crate::weather::Weather::Clear, true),
            (crate::weather::Weather::DenseFog, false),
            (crate::weather::Weather::Clear, true),
        ] {
            bot.see_conditions(
                Visibility::new(
                    &map,
                    Environment {
                        weather,
                        ..default()
                    },
                ),
                &[],
            );
            for _ in 0..128 {
                let cmd = bot.think(&map, &mut nav, &me, &[(1, &target)]);
                if !visible {
                    assert!(!cmd.aim && !cmd.fire && bot.callouts().next().is_none());
                }
            }
            assert_eq!(bot.engaging().is_some(), visible);
        }
    }

    #[test]
    fn bot_turn_and_reaction_time() {
        let map = Range::layout();
        turn_rate_scales_with_skill(&map);
        reaction_delays_firing_after_acquisition(&map);
        time_to_fire_grows_with_turn_angle_and_scales_with_skill(&map);
    }

    fn turn_rate_scales_with_skill(map: &Range) {
        let me = Player {
            feet: vec3(-2., 0., -5.),
            yaw: 0.6,
            ..Default::default()
        };
        let target = Player {
            feet: vec3(-2., 0., -20.),
            ..Default::default()
        };
        let mut rookie = Bot::new(1, 7);
        let mut expert = Bot::new(5, 7);
        let a = rookie.think(map, &mut Nav::default(), &me, &[(1, &target)]);
        let b = expert.think(map, &mut Nav::default(), &me, &[(1, &target)]);
        // Shortest-angle delta from current yaw to new yaw.
        let delta = |to: f32| {
            let pi = std::f32::consts::PI;
            ((to - me.yaw + pi).rem_euclid(std::f32::consts::TAU) - pi).abs()
        };
        let rotation = Vec2::new(delta(b.yaw), b.pitch - me.pitch).length();
        assert!(rotation <= std::f32::consts::PI * DT + 1e-6);
        assert!(
            delta(b.yaw) > delta(a.yaw),
            "expert {} vs rookie {}",
            delta(b.yaw),
            delta(a.yaw)
        );
    }

    fn wall_blocks_line_of_sight_and_prevents_fire(map: &Range) {
        // Range house siding at x = 11 - 3.1 = 7.9, z = -17, big solid Y 0..3.2.
        let mut bot = fresh(5);
        let me = Player {
            feet: vec3(6., 0., -17.),
            yaw: -std::f32::consts::FRAC_PI_2,
            ..Default::default()
        };
        let target = Player {
            feet: vec3(10., 0., -17.),
            ..Default::default()
        };
        for _ in 0..128 {
            let out = bot.think(map, &mut Nav::default(), &me, &[(1, &target)]);
            assert!(!out.fire, "siding should keep bot from firing");
            assert!(!out.aim, "unseen target should not raise sights");
        }
    }

    fn reaction_delays_firing_after_acquisition(map: &Range) {
        let mut bot = fresh(3);
        let me = Player {
            feet: vec3(-2., 0., -5.),
            ..Default::default()
        };
        let target = Player {
            feet: vec3(-2., 0., -12.),
            ..Default::default()
        };
        // Within the reaction window (params.reaction = 0.26s ≈ 17 ticks).
        for _ in 0..6 {
            assert!(
                !bot.think(map, &mut Nav::default(), &me, &[(1, &target)])
                    .fire
            );
        }
    }

    #[test]
    fn surprise_and_precision_cost_time_even_with_a_callout() {
        let open = open_field();
        let mut wall = open_field();
        wall.block("low wall", vec3(0., 0.675, -14.), vec3(3., 1.35, 0.3), 0);
        let target = Player {
            feet: vec3(0., 0., -15.),
            ..default()
        };
        for skill in 1..=5 {
            let time = |map: &Range, rear: bool, radio: bool| {
                let mut bot = Bot::new(skill, 42);
                let mut me = Player {
                    feet: Vec3::ZERO,
                    ads: 1.,
                    yaw: if rear { std::f32::consts::PI } else { 0. },
                    ..default()
                };
                let mut nav = Nav::default();
                if rear && !radio {
                    bot.hear(map, &me, 1, target.eye());
                }
                for tick in 1..=512 {
                    if radio {
                        bot.see_team(
                            &[],
                            &[Callout {
                                enemy: 1,
                                feet: target.feet,
                                height: target.height,
                            }],
                        );
                    }
                    let out = bot.think(map, &mut nav, &me, &[(1, &target)]);
                    me.yaw = out.yaw;
                    me.pitch = out.pitch;
                    if out.fire {
                        return tick;
                    }
                }
                panic!("skill {skill} never fired");
            };
            let front = time(&open, false, false);
            let sound = time(&open, true, false);
            let radio = time(&open, true, true);
            let head = time(&wall, false, false);
            let rear_head = time(&wall, true, true);
            assert!(
                rear_head >= radio + 8,
                "skill {skill}: head {rear_head}, radio {radio}"
            );
            assert!(
                sound >= 64 && radio >= 64,
                "skill {skill}: rear sound {sound}, radio {radio}"
            );
            assert!(
                head >= front + 8,
                "skill {skill}: head {head}, front {front}"
            );
            println!(
                "skill {skill}: front {front}, sound {sound}, radio {radio}, head {head}, rear head {rear_head}"
            );
        }
    }

    #[test]
    fn returning_to_the_same_sightline_requires_a_fresh_reaction() {
        let map = open_field();
        let target = Player {
            feet: vec3(0., 0., -12.),
            ..default()
        };
        let mut me = Player {
            feet: Vec3::ZERO,
            ads: 1.,
            ..default()
        };
        let mut bot = fresh(5);
        let mut nav = Nav::default();
        for present in [true, false, true] {
            for tick in 1..=128 {
                if !present && tick > 24 {
                    break;
                }
                let opponents = [(1, &target)];
                let out = bot.think(&map, &mut nav, &me, if present { &opponents } else { &[] });
                me.yaw = out.yaw;
                me.pitch = out.pitch;
                if out.fire {
                    assert!(present && tick >= 16, "fired on tick {tick}");
                    println!("first trigger {tick}");
                    break;
                }
                assert!(tick < 128);
            }
        }
    }

    fn time_to_fire_grows_with_turn_angle_and_scales_with_skill(map: &Range) {
        let measure = |skill: u8, angle_rad: f32| -> usize {
            let mut bot = Bot::new(skill, 42);
            let mut me = Player {
                feet: vec3(-2., 0., -5.),
                yaw: 0.0,
                ads: 1.0,
                ..Default::default()
            };
            let dist = 12.0f32;
            // Yaw 0 faces -Z; angle_rad rotates target clockwise around Y.
            let target = Player {
                feet: me.feet + vec3(angle_rad.sin() * dist, 0.0, -angle_rad.cos() * dist),
                ..Default::default()
            };
            if angle_rad > 1.0 {
                // Target outside vision cone: bot hears a shot from target's position.
                bot.hear(map, &me, 1, target.eye());
            }
            for t in 1..=400 {
                let out = bot.think(map, &mut Nav::default(), &me, &[(1, &target)]);
                me.yaw = out.yaw;
                me.pitch = out.pitch;
                if out.fire {
                    return t;
                }
            }
            panic!("bot skill {skill} at angle {angle_rad:.2} rad never fired");
        };

        for skill in [3u8, 5u8] {
            let t0 = measure(skill, 0.0);
            let t90 = measure(skill, std::f32::consts::FRAC_PI_2);
            let t180 = measure(skill, std::f32::consts::PI);
            assert!(
                t0 < t90 && t90 < t180,
                "skill {skill}: expected t0 ({t0}) < t90 ({t90}) < t180 ({t180})"
            );
        }
        // Higher skill remains faster at every angle.
        for angle in [0.0, std::f32::consts::FRAC_PI_2, std::f32::consts::PI] {
            assert!(
                measure(5, angle) < measure(3, angle),
                "skill 5 should be faster than skill 3 at angle {angle:.2}"
            );
        }
    }

    #[test]
    fn distance_and_stance_affect_spotting_reaction_and_accuracy() {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, -50.), vec3(200., 1., 200.), 0);

        let measure_spot_and_fire = |dist: f32, prone: bool| -> (usize, usize) {
            let mut bot = Bot::new(3, 99);
            let mut me = Player {
                feet: vec3(0., 0., 0.),
                yaw: 0.0,
                ads: 1.0,
                ..Default::default()
            };
            let target = Player {
                feet: vec3(0., 0., -dist),
                prone,
                height: if prone { 0.68 } else { 1.75 },
                ..Default::default()
            };
            let mut spotted_at = None;
            let mut fired_at = None;
            for t in 1..=600 {
                let out = bot.think(&map, &mut Nav::default(), &me, &[(1, &target)]);
                if spotted_at.is_none() && bot.memories.iter().any(|m| m.id == 1 && m.visible) {
                    spotted_at = Some(t);
                }
                if spotted_at.is_some() {
                    me.yaw = out.yaw;
                    me.pitch = out.pitch;
                }
                if out.fire {
                    fired_at = Some(t);
                    break;
                }
            }
            (
                spotted_at.expect("target should eventually be spotted"),
                fired_at.expect("bot should eventually fire even past engage_range"),
            )
        };

        let (spot_10, fire_10) = measure_spot_and_fire(10.0, false);
        let (spot_80, fire_80) = measure_spot_and_fire(80.0, false);
        let (spot_60_stand, _) = measure_spot_and_fire(60.0, false);
        let (spot_60_prone, _) = measure_spot_and_fire(60.0, true);

        assert!(
            spot_80 > spot_10,
            "80 m target must take longer to spot than 10 m: {spot_80} vs {spot_10}"
        );
        assert!(
            fire_80 > fire_10,
            "80 m target must take longer to fire on than 10 m: {fire_80} vs {fire_10}"
        );
        assert!(
            spot_60_prone > spot_60_stand,
            "prone target at 60 m must be spotted later than standing: {spot_60_prone} vs {spot_60_stand}"
        );

        // Aim noise grows superlinearly with distance (and past engage_range).
        let p = params_for(3);
        assert!(range_aim_scale(80.0, &p) > range_aim_scale(10.0, &p) * 2.0);
    }

    fn dropped_opponents_leave_memory(map: &Range) {
        let mut bot = fresh(4);
        let me = Player {
            feet: vec3(-2., 0., -5.),
            ..Default::default()
        };
        let seen = Player {
            feet: vec3(-2., 0., -15.),
            ..Default::default()
        };
        let _ = bot.think(map, &mut Nav::default(), &me, &[(7, &seen)]);
        assert!(bot.memories.iter().any(|m| m.id == 7 && m.visible));
        // Second tick with no opponents: memory stays but goes stale.
        let _ = bot.think(map, &mut Nav::default(), &me, &[]);
        let mem = bot.memories.iter().find(|m| m.id == 7).unwrap();
        assert!(!mem.visible);
        assert_eq!(mem.feet, vec3(-2., 0., -15.));
    }

    #[test]
    fn range_shrub_slows_spotting_but_does_not_hide_an_exposed_head() {
        let map = Range::layout();
        let (_, plant) = map
            .1
            .iter()
            .filter(|(name, _)| *name == "shrub")
            .max_by(|a, b| a.1.scale.y.total_cmp(&b.1.scale.y))
            .unwrap();
        let center = plant.translation + Vec3::Y * plant.scale.y * 0.195;
        assert!(
            map.5
                .foliage
                .depth(center - Vec3::Z * 4., center + Vec3::Z * 4.)
                >= 1.
        );
        let mut field = open_field();
        field.5.foliage = crate::sim::Foliage::new(&[(
            "shrub",
            bevy::prelude::Transform::from_xyz(0., 0., -11.).with_scale(plant.scale),
        )]);
        let me = Player::default();
        let enemy = Player {
            feet: Vec3::NEG_Z * 12.,
            ..Default::default()
        };
        let mut bot = fresh(3);
        bot.update_memories(&field, &me, &[(7, &enemy)]);
        assert!(bot.memories.is_empty() && !bot.spotting.is_empty());
        for _ in 0..64 {
            bot.tick += 1;
            bot.update_memories(&field, &me, &[(7, &enemy)]);
        }
        assert!(bot.memories.iter().any(|m| m.visible));
    }

    #[test]
    fn foliage_filters_bot_vision_without_blocking_shots() {
        use bevy::prelude::Transform;
        let mut map = open_field();
        let me = Player::default();
        let mut enemy = Player {
            feet: Vec3::NEG_Z * 12.,
            ..Default::default()
        };
        let plant = |z, scale| Transform::from_xyz(0., 0., z).with_scale(Vec3::splat(scale));
        map.1.push(("fir", plant(-6., 1.)));
        map.5.foliage = crate::sim::Foliage::new(&map.1);
        assert_eq!(foliage_screen(&map, &[], me.eye(), &enemy), Some(0.));
        assert!(
            map.5
                .foliage
                .depth(me.eye() + Vec3::Y * 10., enemy.eye() + Vec3::Y * 10.)
                >= 1.
        );
        map.1.clear();
        map.1.push(("tall_grass", plant(-11.8, 3.)));
        map.5.foliage = crate::sim::Foliage::new(&map.1);
        assert_eq!(foliage_screen(&map, &[], me.eye(), &enemy), Some(0.));
        enemy.height = 0.68;
        enemy.prone = true;
        assert!(foliage_screen(&map, &[], me.eye(), &enemy).unwrap() > 0.);
        map.1.push(("tall_grass", plant(-11.55, 3.)));
        map.1.push(("tall_grass", plant(-11.3, 3.)));
        map.5.foliage = crate::sim::Foliage::new(&map.1);
        assert!(!line_of_sight(&map, &[], me.eye(), &enemy));
        assert!(
            map.ray(me.eye(), (enemy.eye() - me.eye()).normalize(), 12.)
                .is_none()
        );
        let mut bot = fresh(5);
        for _ in 0..128 {
            bot.update_memories(&map, &me, &[(7, &enemy)]);
            bot.tick += 1;
        }
        assert!(bot.memories.is_empty() && bot.spotting.is_empty());
    }

    #[test]
    fn partial_sightings_decay_only_when_lost_and_clear_on_instant_detection() {
        let map = open_field();
        let mut bot = fresh(3);
        let me = Player::default();
        let mut enemy = Player {
            feet: me.feet + Vec3::NEG_Z * 30.,
            ..Default::default()
        };
        let mut nav = Nav::default();
        bot.think(&map, &mut nav, &me, &[(7, &enemy)]);
        let first = bot.spotting[0].progress;
        bot.think(&map, &mut nav, &me, &[(7, &enemy)]);
        assert_eq!(bot.spotting[0].progress, first * 2.);
        bot.think(&map, &mut nav, &me, &[]);
        assert!(bot.spotting[0].progress < first * 2.);

        enemy.feet = me.feet + Vec3::NEG_Z * 8.;
        bot.think(&map, &mut nav, &me, &[(7, &enemy)]);
        assert!(bot.spotting.is_empty());
        assert!(bot.memories.iter().any(|m| m.id == 7 && m.visible));
    }

    fn dead_opponents_are_dropped_from_memory(map: &Range) {
        let mut bot = fresh(4);
        let me = Player {
            feet: vec3(-2., 0., -5.),
            ..Default::default()
        };
        let mut target = Player {
            feet: vec3(-2., 0., -12.),
            ..Default::default()
        };
        let _ = bot.think(map, &mut Nav::default(), &me, &[(3, &target)]);
        assert!(bot.memories.iter().any(|m| m.id == 3));
        target.health.hp = 0;
        let _ = bot.think(map, &mut Nav::default(), &me, &[(3, &target)]);
        assert!(bot.memories.iter().all(|m| m.id != 3));
    }

    /// Runs `bot` on `me` for `ticks` against a still opponent, if any, and
    /// returns the bot's lowest and final feet.
    fn drive(
        map: &Range,
        nav: &mut Nav,
        bot: &mut Bot,
        me: &mut Player,
        opponent: Option<Player>,
        ticks: usize,
    ) -> (f32, Vec3) {
        let mut lowest = me.feet.y;
        for _ in 0..ticks {
            let opponents: Vec<_> = opponent.iter().map(|o| (7, o)).collect();
            nav.begin_tick();
            let input = bot.think(map, nav, me, &opponents);
            input.apply(me, map);
            lowest = lowest.min(me.feet.y);
        }
        (lowest, me.feet)
    }

    /// An 8 m square platform whose top is at `top`, over a floor (or over
    /// nothing when `floor` is false).
    fn platform(top: f32, floor: bool) -> Range {
        let mut map = Range::default();
        if floor {
            map.block("floor", vec3(0., -0.5, 0.), vec3(120., 1., 120.), 0);
        }
        if top > 0. || !floor {
            map.block("platform", vec3(0., top - 2., 0.), vec3(8., 4., 8.), 0);
        }
        map
    }

    #[test]
    fn a_patrolling_bot_stays_on_a_platform_with_an_open_edge() {
        // Past the edge there is no ground: only the world floor, level with
        // the platform or 15 m below it.
        for top in [0., 15.] {
            let map = platform(top, false);
            for seed in 1..=6 {
                let mut bot = Bot::new(3, seed);
                let mut me = Player {
                    feet: vec3(0., top, 0.),
                    ..default()
                };
                let (lowest, feet) =
                    drive(&map, &mut Nav::default(), &mut bot, &mut me, None, 64 * 30);
                let on = lowest > top - 0.05 && feet.x.abs() < 4.3 && feet.z.abs() < 4.3;
                assert!(on, "seed {seed} walked off the {top} m edge to {feet}");
            }
        }
    }

    #[test]
    fn bots_still_roam_the_bundled_maps() {
        for level in [
            crate::sim::Level::Range,
            crate::sim::Level::Embassy,
            crate::sim::Level::Castle,
        ] {
            let map = crate::sim::maps::fixture(level).to_range(level).unwrap();
            for (i, &[x, z]) in map.5.spawns.iter().take(4).enumerate() {
                let start = vec3(x, 0., z);
                let mut bot = Bot::new(3, i as u64 + 1);
                let mut me = Player {
                    feet: start,
                    ..default()
                };
                me.walk(&map, Vec2::ZERO, false, DT);
                let start = me.feet;
                // A roaming bot can turn back toward spawn before the last tick.
                let mut farthest = 0.0_f32;
                // A small search budget keeps this debug-build test quick.
                let mut nav = Nav::with_budget(100);
                for _ in 0..64 * 10 {
                    let (_, feet) = drive(&map, &mut nav, &mut bot, &mut me, None, 1);
                    farthest = farthest.max((feet - start).with_y(0.).length());
                }
                assert!(
                    farthest > 8.,
                    "{level:?}: bot stayed within {farthest} m of {start}"
                );
            }
        }
    }

    #[test]
    fn a_bot_chasing_or_backing_off_stops_at_a_deep_drop() {
        let map = platform(4., true);
        let on_top = vec3(0., 4., 0.);
        // A visible enemy far below past the edge: the bot advances and
        // strafes, but stops at the edge instead of jumping down 4 m.
        for seed in 1..=4 {
            let mut bot = Bot::new(1, seed);
            let mut me = Player {
                feet: on_top,
                ..default()
            };
            let enemy = Player {
                feet: vec3(0., 0., -45.),
                ..default()
            };
            let (lowest, feet) = drive(
                &map,
                &mut Nav::default(),
                &mut bot,
                &mut me,
                Some(enemy),
                64 * 12,
            );
            assert!(lowest > 3.95, "seed {seed} chased off the ledge to {feet}");
            assert!(feet.z < -2.5, "seed {seed} never neared the edge: {feet}");
        }
        // An enemy too close in front: the bot backs off towards the edge
        // behind it and stops there.
        for seed in 1..=4 {
            let mut bot = Bot::new(1, seed);
            let mut me = Player {
                feet: on_top + Vec3::Z * 2.,
                ..default()
            };
            let enemy = Player {
                feet: on_top - Vec3::Z * 3.,
                ..default()
            };
            let (lowest, feet) = drive(
                &map,
                &mut Nav::default(),
                &mut bot,
                &mut me,
                Some(enemy),
                64 * 12,
            );
            assert!(lowest > 3.95, "seed {seed} backed off the ledge to {feet}");
        }
    }

    #[test]
    fn a_bot_walks_through_a_doorway_to_gunfire_it_heard() {
        // A wall across the yard with one 0.9 m doorway at x = 0. The bot
        // hears shots from the far side, straight ahead through the wall.
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(40., 1., 40.), 0);
        map.block("wall", vec3(-10.45, 1.5, -6.), vec3(20., 3., 0.3), 0);
        map.block("wall", vec3(10.45, 1.5, -6.), vec3(20., 3., 0.3), 0);
        let shooter = vec3(8., 1.5, -1.);
        for seed in 1..=3 {
            let mut bot = Bot::new(3, seed);
            let mut me = Player {
                feet: vec3(8., 0., -10.),
                // Facing the wall and the gunfire behind it.
                yaw: std::f32::consts::PI,
                ..default()
            };
            let mut nav = Nav::default();
            let mut through = None;
            let mut nearest = f32::MAX;
            // The gunfire is close, so the bot shuffles the ~18 m round
            // through the doorway at 1.3 m/s.
            for tick in 0..64 * 16 {
                if tick % 32 == 0 {
                    bot.hear(&map, &me, 7, shooter);
                }
                nav.begin_tick();
                let before = me.feet;
                bot.think(&map, &mut nav, &me, &[]).apply(&mut me, &map);
                if before.z < -6. && me.feet.z >= -6. {
                    through = Some(me.feet.x);
                }
                if let Some(m) = bot.memories.first() {
                    nearest = nearest.min((m.feet - me.feet).with_y(0.).length());
                }
            }
            let x = through.unwrap_or_else(|| panic!("seed {seed}: never got through"));
            assert!(x.abs() < 0.45, "seed {seed}: crossed the wall at x {x}");
            assert!(
                nearest < 3.5,
                "seed {seed}: kept {nearest} m from the gunfire"
            );
        }
    }

    /// Patrols `count` bots from the spawns of `level` for `ticks` and
    /// returns the most route search probes spent in one tick, the mean
    /// per tick, and how many routes the bots got.
    fn patrol_cost(
        level: crate::sim::Level,
        count: usize,
        ticks: usize,
        budget: usize,
    ) -> (usize, f32, usize) {
        let map = level.build();
        let mut nav = Nav::with_budget(budget);
        let spawns = map.5.spawns.len().max(1);
        let mut bots: Vec<(Bot, Player)> = (0..count)
            .map(|i| {
                let mut me = level.spawn(i % spawns);
                // Bots sharing a spawn stand apart.
                me.feet.x += (i / spawns) as f32 * 0.8;
                me.walk(&map, Vec2::ZERO, false, DT);
                (Bot::new(3, i as u64 + 1), me)
            })
            .collect();
        let (mut most, mut sum, mut routes) = (0, 0, 0);
        for tick in 0..ticks {
            nav.begin_tick();
            for k in 0..count {
                let (bot, me) = &mut bots[(k + tick) % count];
                let had = bot.trip.as_ref().is_some_and(|t| t.route.is_some());
                bot.think(&map, &mut nav, me, &[]).apply(me, &map);
                if !had && bot.trip.as_ref().is_some_and(|t| t.route.is_some()) {
                    routes += 1;
                }
            }
            most = most.max(nav.tick.probes);
            sum += nav.tick.probes;
        }
        (most, sum as f32 / ticks as f32, routes)
    }

    #[test]
    fn many_bots_share_the_route_search_budget() {
        let budget = 300;
        let (most, _, routes) = patrol_cost(crate::sim::Level::Range, 8, 96, budget);
        // A search stops between cells, and following a route probes for
        // shortcuts outside the budget, so a tick can run a little over.
        assert!(most <= budget + 600, "{most} probes in one tick");
        assert!(routes >= 1, "no bot got a route");
    }

    /// The search cost table in `docs/bots.md`. Run with
    /// `cargo test --release --no-default-features -p fc-server
    /// route_search_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn route_search_cost_at_bot_counts() {
        for level in [crate::sim::Level::Embassy, crate::sim::Level::Castle] {
            for count in [1, 8, 20] {
                let ticks = 64 * 30;
                let millis = |budget| {
                    let started = std::time::Instant::now();
                    let cost = patrol_cost(level, count, ticks, budget);
                    (cost, started.elapsed().as_secs_f64() * 1000. / ticks as f64)
                };
                let ((most, mean, routes), routed) = millis(crate::nav::TICK_PROBES);
                let (_, unrouted) = millis(0);
                eprintln!(
                    "{level:?} {count:>2} bots: {routes:>3} routes, probes per tick max {most} \
                     mean {mean:.0}; {routed:.2} ms per tick, {unrouted:.2} ms without routes"
                );
            }
        }
    }

    /// How far above the ground around it, in metres, a bot stands.
    fn rise(map: &Range, feet: Vec3) -> f32 {
        let mut grounds: Vec<f32> = (0..8)
            .filter_map(|i| {
                let dir =
                    Quat::from_rotation_y(i as f32 * std::f32::consts::FRAC_PI_4) * Vec3::NEG_Z;
                let out = feet + dir * 9.;
                map.ray(out.with_y(feet.y + 0.5), Vec3::NEG_Y, 30.)
                    .map(|h| h.point.y)
            })
            .collect();
        if grounds.len() < 4 {
            return 0.;
        }
        grounds.sort_by(f32::total_cmp);
        feet.y - grounds[grounds.len() / 2]
    }

    struct Spread {
        cells: usize,
        nearest: f32,
        bunched: f32,
        raised: f32,
        longest_stay: f32,
        vantages: usize,
        holds: usize,
    }

    /// One team of `count` bots patrols from one spawn for `secs`, with or
    /// without the team's map knowledge.
    fn patrol_spread(
        map: &Range,
        spawn: usize,
        count: usize,
        secs: usize,
        team_patrol: bool,
        informed: bool,
        seed: u64,
    ) -> Spread {
        // Searches share each tick's budget, as in the offline route tests.
        let mut nav = Nav::with_budget(crate::nav::TICK_PROBES);
        let mut intel = crate::intel::Intel::default();
        let [x, z] = map.5.spawns[spawn % map.5.spawns.len()];
        let start = map.spawn_point(x, z).unwrap_or(vec3(x, 0., z));
        let mut team: Vec<(u64, Bot, Player)> = (0..count)
            .map(|i| {
                let mut me = Player {
                    feet: start + Vec3::X * (i as f32 * 0.8),
                    ..default()
                };
                me.walk(map, Vec2::ZERO, false, DT);
                (100 - i as u64, Bot::new(3, seed * 31 + i as u64 + 1), me)
            })
            .collect();
        let squad = Squad {
            team_patrol,
            ..Squad::default()
        };
        let mut seen = std::collections::HashSet::new();
        let (mut nearest, mut bunched, mut raised, mut samples) = (0., 0, 0, 0);
        let mut stays: Vec<(Vec3, u32)> = team.iter().map(|(_, _, p)| (p.feet, 0)).collect();
        let mut longest = 0;
        let mut holds = 0;
        let ticks = secs * 64;
        for tick in 0..ticks {
            nav.begin_tick();
            if informed {
                intel.begin_tick(map, 0);
                for (id, _, p) in &team {
                    intel.observe(
                        map,
                        *id,
                        p.feet,
                        p.eye(),
                        Quat::from_rotation_y(p.yaw) * Vec3::NEG_Z,
                    );
                }
            }
            for k in 0..count {
                let i = (k + tick) % count;
                let mut mates: Vec<Mate> = team
                    .iter()
                    .filter(|(id, _, _)| *id != team[i].0)
                    .map(|(id, b, p)| Mate {
                        id: *id,
                        feet: p.feet,
                        height: p.height,
                        engaging: None,
                        flanking: None,
                        sight: None,
                        goal: b.goal(),
                        holding: b.holding(),
                    })
                    .collect();
                mates.sort_unstable_by_key(|m| std::cmp::Reverse(m.id));
                let (_, bot, me) = &mut team[i];
                let was = bot.holding();
                let rank = i;
                bot.see_team(&mates, &[]);
                bot.assign_partner(0, rank);
                bot.orders(map, me.feet, rank, None, squad);
                let cmd = bot.think_with(map, &mut nav, informed.then_some(&mut intel), me, &[]);
                cmd.apply(me, map);
                holds += usize::from(!was && bot.holding());
            }
            if informed {
                intel.end_tick(map, &mut nav);
            }
            for (i, (_, _, p)) in team.iter().enumerate() {
                seen.insert((
                    (p.feet.x / 5.).floor() as i32,
                    (p.feet.z / 5.).floor() as i32,
                ));
                let (at, since) = &mut stays[i];
                if at.distance(p.feet) > 3. {
                    *at = p.feet;
                    *since = 0;
                } else {
                    *since += 1;
                    longest = longest.max(*since);
                }
            }
            if tick % 16 == 0 {
                for (i, (_, _, p)) in team.iter().enumerate() {
                    let gap = team
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .map(|(_, (_, _, q))| q.feet.distance(p.feet))
                        .fold(f32::MAX, f32::min);
                    nearest += gap.min(60.);
                    bunched += usize::from(gap < 4.);
                    raised += usize::from(rise(map, p.feet) >= crate::intel::MIN_RISE);
                    samples += 1;
                }
            }
        }
        Spread {
            cells: seen.len(),
            nearest: nearest / samples as f32,
            bunched: bunched as f32 / samples as f32,
            raised: raised as f32 / samples as f32,
            longest_stay: longest as f32 * DT,
            vantages: intel.vantages.iter().filter(|v| v.reached).count(),
            holds,
        }
    }

    /// Patrol spread with and without team map knowledge on the bundled
    /// and server maps. Run with `cargo test --release --no-default-features
    /// -p fc-server patrol_spread_on_maps -- --ignored --nocapture`.
    /// `FC_SPREAD_SEEDS` sets the seeds per map and spawn (default 4).
    #[test]
    #[ignore]
    fn patrol_spread_on_maps() {
        let seeds: u64 = std::env::var("FC_SPREAD_SEEDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(4);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let only = std::env::var("FC_SPREAD_MAPS").unwrap_or_default();
        let secs: usize = std::env::var("FC_SPREAD_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(60);
        let maps = [
            "assets/maps/embassy.map.json",
            "assets/maps/castle.map.json",
            "assets/maps/oasis.map.json",
            "assets/maps/temple.map.json",
            "assets/maps/waldau.map.json",
            "assets/maps/kestrel-pass.map.json",
            "assets/maps/the-country.map.json",
        ];
        std::thread::scope(|scope| {
            for path in maps
                .into_iter()
                .filter(|p| only.is_empty() || only.split(',').any(|m| p.contains(m)))
            {
                let root = root.clone();
                scope.spawn(move || {
                    let bytes = std::fs::read(root.join(path)).unwrap();
                    let file: crate::sim::maps::MapFile = serde_json::from_slice(&bytes).unwrap();
                    let name = path.rsplit('/').next().unwrap().trim_end_matches(".map.json");
                    let map = file
                        .to_range(crate::sim::maps::level_for_slug(name))
                        .unwrap();
                    for team_patrol in [true, false] {
                        for informed in [false, true] {
                            let runs: Vec<Spread> = (0..seeds)
                                .flat_map(|seed| {
                                    [0, 1].map(|spawn| {
                                        patrol_spread(&map, spawn * 3, 3, secs, team_patrol, informed, seed)
                                    })
                                })
                                .collect();
                            let n = runs.len() as f32;
                            let mean = |f: fn(&Spread) -> f32| runs.iter().map(f).sum::<f32>() / n;
                            println!(
                                "SPREAD,{name},{},{},{:.1},{:.1},{:.3},{:.3},{:.1},{:.1},{:.1},{:.1}",
                                if team_patrol { "tdm" } else { "elim" },
                                if informed { "intel" } else { "stock" },
                                mean(|s| s.cells as f32),
                                mean(|s| s.nearest),
                                mean(|s| s.bunched),
                                mean(|s| s.raised),
                                mean(|s| s.longest_stay),
                                runs.iter().map(|s| s.longest_stay).fold(0., f32::max),
                                mean(|s| s.vantages as f32),
                                mean(|s| s.holds as f32),
                            );
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn a_bot_still_steps_off_a_curb_and_walks_down_stairs() {
        // A kerb: the bot chases a distant enemy off a 30 cm step.
        let map = platform(0.3, true);
        let enemy = Player {
            feet: vec3(0., 0., -45.),
            ..default()
        };
        let mut bot = Bot::new(1, 5);
        let mut me = Player {
            feet: vec3(0., 0.3, 0.),
            ..default()
        };
        let (_, feet) = drive(
            &map,
            &mut Nav::default(),
            &mut bot,
            &mut me,
            Some(enemy.clone()),
            64 * 8,
        );
        assert!(feet.y < 0.05 && feet.z < -5., "stayed on the kerb: {feet}");

        // A 3 m deck with a flight of 20 cm steps down to the enemy's side.
        let mut map = platform(3., true);
        // Fourteen steps; a fifteenth would be a zero-height box, which a
        // downward ray hits from below and reads as missing ground.
        for i in 0..14 {
            let top = 2.8 - 0.2 * i as f32;
            let z = -4.15 - 0.3 * i as f32;
            map.block("step", vec3(0., top / 2., z), vec3(8., top, 0.3), 0);
        }
        let mut bot = Bot::new(1, 5);
        let mut me = Player {
            feet: vec3(0., 3., 0.),
            ..default()
        };
        let (_, feet) = drive(
            &map,
            &mut Nav::default(),
            &mut bot,
            &mut me,
            Some(enemy),
            64 * 12,
        );
        assert!(feet.y < 0.05 && feet.z < -9., "never walked down: {feet}");
    }

    #[test]
    fn movement_is_bounded_and_valid() {
        let map = Range::layout();
        let mut bot = fresh(3);
        let me = Player {
            feet: vec3(-2., 0., -5.),
            ..Default::default()
        };
        for _ in 0..200 {
            let out = bot.think(&map, &mut Nav::default(), &me, &[]);
            assert!(out.movement.is_finite());
            assert!(out.movement.abs().max_element() <= 1.0);
            assert!((-1..=1).contains(&out.peek));
            assert!(out.yaw.is_finite() && out.pitch.is_finite());
            assert!(out.pitch.abs() <= 1.47);
        }
    }

    /// One bot against one soldier on open ground (#238): seconds from the
    /// target entering view to the first shot, whether that shot hits, and
    /// the share of shots that hit during the first three seconds of fire.
    /// A moving target strafes side to side at a jog, reversing like a
    /// player tapping left and right.
    #[derive(Default, Clone, Copy)]
    struct Duel {
        first_shot: Option<f32>,
        first_hit: bool,
        hits: u32,
        shots: u32,
    }

    fn duel(skill: u8, seed: u64, dist: f32, moving: bool) -> Duel {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, -60.), vec3(300., 1., 300.), 0);
        let mut bot = Bot::new(skill, seed);
        let mut me = Player {
            feet: Vec3::ZERO,
            // The target starts 20 degrees off the bot's sights.
            yaw: 0.35,
            ..Default::default()
        };
        let mut target = Player {
            feet: vec3(0., 0., -dist),
            ..Default::default()
        };
        let mut duel = Duel::default();
        let mut opened = None;
        let mut nav = Nav::default();
        for tick in 0..(64 * 6) {
            let t = tick as f32 * DT;
            if moving {
                // 3.5 m/s, reversing every 0.4 to 0.9 s.
                let phase = (t * 1.6 + seed as f32 * 0.37).sin();
                target.feet.x += 3.5 * DT * phase.signum();
            }
            let mut input = bot.think(&map, &mut nav, &me, &[(1, &target)]);
            // Hold the bot still so only perception and aim are measured.
            input.movement = Vec2::ZERO;
            input.jog = false;
            input.duck = false;
            input.prone = false;
            input.peek = 0;
            input.jump = false;
            let Some(shot) = input.apply(&mut me, &map) else {
                continue;
            };
            me.feet = Vec3::ZERO;
            let chest = target.feet + Vec3::Y * target.height * 0.62;
            let dir = (shot.end - shot.eye).normalize_or_zero();
            let along = (chest - shot.eye).dot(dir).max(0.);
            let miss = (shot.eye + dir * along).distance(chest);
            // About the half-width of a torso.
            let hit = miss < 0.24;
            if duel.first_shot.is_none() {
                duel.first_shot = Some(t);
                duel.first_hit = hit;
                opened = Some(t);
            }
            if opened.is_some_and(|o| t - o < 3.) {
                duel.shots += 1;
                duel.hits += u32::from(hit);
            }
        }
        duel
    }

    /// Medians and rates over many seeds, by skill.
    fn duels(skill: u8, dist: f32, moving: bool) -> (f32, f32, f32) {
        let runs: Vec<_> = (0..24)
            .map(|seed| duel(skill, seed, dist, moving))
            .collect();
        let mut times: Vec<f32> = runs.iter().filter_map(|d| d.first_shot).collect();
        times.sort_by(f32::total_cmp);
        let median = times.get(times.len() / 2).copied().unwrap_or(f32::INFINITY);
        let fired = runs
            .iter()
            .filter(|d| d.first_shot.is_some())
            .count()
            .max(1);
        let first = runs.iter().filter(|d| d.first_hit).count() as f32 / fired as f32;
        let (hits, shots) = runs
            .iter()
            .fold((0, 0), |(h, s), d| (h + d.hits, s + d.shots));
        (median, first, hits as f32 / shots.max(1) as f32)
    }

    #[test]
    fn bots_take_human_time_to_shoot_and_miss_a_strafing_target() {
        let mut close = vec![];
        for moving in [false, true] {
            for dist in [15., 40., 80.] {
                for skill in 1..=5 {
                    let row = duels(skill, dist, moving);
                    // `cargo test -- --nocapture` prints the balance table.
                    println!(
                        "{} {dist:>3} m skill {skill}: first shot {:.2} s, first hit {:>3.0}%, hit rate {:>3.0}%",
                        if moving { "moving" } else { "static" },
                        row.0,
                        row.1 * 100.,
                        row.2 * 100.
                    );
                    if dist == 15. {
                        close.push((moving, skill, row));
                    }
                }
            }
        }
        let at = |moving: bool, skill: u8| {
            close
                .iter()
                .find(|(m, s, _)| *m == moving && *s == skill)
                .unwrap()
                .2
        };
        for skill in 1..=5 {
            let (time, _, still) = at(false, skill);
            let (_, _, strafing) = at(true, skill);
            // People need about a third of a second to notice, turn and
            // settle before a first shot; bots no longer fire in 0.17 s.
            assert!(time >= 0.3, "skill {skill} fires after {time:.2} s");
            if skill > 1 {
                assert!(
                    time < at(false, skill - 1).0,
                    "skill {skill} reacts faster than {}",
                    skill - 1
                );
                assert!(
                    strafing >= at(true, skill - 1).2,
                    "skill {skill} tracks at least as well as {}",
                    skill - 1
                );
            }
            if skill >= 3 {
                assert!(
                    strafing < still - 0.15,
                    "skill {skill}: strafing {strafing:.2} vs standing {still:.2}"
                );
            }
        }
        assert!(at(true, 5).2 <= 0.85, "skill 5 no longer tracks perfectly");
    }

    #[test]
    fn turning_back_to_a_known_target_costs_a_reaction() {
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, -30.), vec3(100., 1., 100.), 0);
        let mut bot = Bot::new(5, 3);
        let mut me = Player {
            ads: 1.,
            ..Default::default()
        };
        let near = Player {
            feet: vec3(0., 0., -12.),
            ..Default::default()
        };
        let far = Player {
            feet: vec3(4., 0., -20.),
            ..Default::default()
        };
        let mut nav = Nav::default();
        let mut think = |me: &mut Player, opponents: &[(u64, &Player)]| {
            let out = bot.think(&map, &mut nav, me, opponents);
            me.yaw = out.yaw;
            me.pitch = out.pitch;
            out.fire
        };
        // Engage the near soldier until the first shot.
        assert!((0..128).any(|_| think(&mut me, &[(1, &near), (2, &far)])));
        // It ducks out of sight; the bot turns to the other one.
        for _ in 0..48 {
            think(&mut me, &[(2, &far)]);
        }
        // When it shows again, the bot must find it in its sights anew.
        let reaction = params_for(5).reaction;
        let held = (0..64)
            .take_while(|_| !think(&mut me, &[(1, &near), (2, &far)]))
            .count();
        assert!(
            held as f32 * DT >= reaction * 0.9,
            "fired after {held} ticks"
        );
    }

    #[test]
    fn burst_pattern_alternates_fire_and_rest() {
        let map = Range::layout();
        let mut bot = fresh(5);
        // Short, unobstructed line of fire.
        let mut me = Player {
            feet: vec3(-2., 0., -5.),
            ads: 1.0,
            ..Default::default()
        };
        let target = Player {
            feet: vec3(-2., 0., -12.),
            ..Default::default()
        };
        // Burn through reaction + warm-up.
        for _ in 0..8 {
            let input = bot.think(&map, &mut Nav::default(), &me, &[(1, &target)]);
            me.pitch = input.pitch;
            me.yaw = input.yaw;
        }
        let mut fire_seq = Vec::with_capacity(240);
        for _ in 0..240 {
            fire_seq.push(
                bot.think(&map, &mut Nav::default(), &me, &[(1, &target)])
                    .fire,
            );
        }
        let fired = fire_seq.iter().filter(|v| **v).count();
        let rested = fire_seq.iter().filter(|v| !**v).count();
        assert!(fired > 0, "expected the bot to open fire at least once");
        assert!(rested > 0, "expected the bot to pause between bursts");
    }
    #[test]
    fn free_teammates_scout_opposite_wings_and_yield_to_orders() {
        let map = open_field();
        let mut human = human_at(Vec3::ZERO);
        human.sight = Some((Vec3::Y * 1.55, Vec3::NEG_Z));
        let me = Player {
            feet: Vec3::NEG_Z * 3.,
            ..default()
        };
        let squad = Squad {
            team_patrol: true,
            ..default()
        };
        for rank in 0..3 {
            let mut bot = fresh(3);
            bot.see_team(
                &[
                    human,
                    Mate {
                        id: 3,
                        ..human_at(Vec3::X * 4.)
                    },
                    Mate {
                        id: 2,
                        ..human_at(-Vec3::X * 4.)
                    },
                ],
                &[],
            );
            bot.assign_partner(1, rank);
            bot.orders(&map, me.feet, rank, None, squad);
            if rank == 0 {
                assert!(bot.escorting && !bot.scouting());
                continue;
            }
            let mut nav = Nav::default();
            bot.think(&map, &mut nav, &me, &[]);
            let goal = bot
                .patrol_to
                .expect("even a paired support bot should scout");
            assert!(goal.x * if rank == 1 { 1. } else { -1. } > 2.);
            assert_eq!(bot.patrol_goal(&map, &me, None, None), Some(goal));
            bot.orders(&map, me.feet, rank, Some(Vec3::X * 14.), squad);
            assert!(!bot.scouting());
            bot.orders(
                &map,
                me.feet,
                rank,
                None,
                Squad {
                    numbers: std::cmp::Ordering::Less,
                    ..squad
                },
            );
            assert!(!bot.scouting());
        }
    }

    /// Ticks a bot that starts `start`, facing a still enemy at `enemy`
    /// who keeps firing, spends within 5 m of them over `secs`, and of
    /// those the ticks it was moving.
    fn close_ticks(
        map: &Range,
        nav: &mut Nav,
        start: Vec3,
        enemy: Vec3,
        seed: u64,
        secs: f32,
    ) -> (usize, usize) {
        let mut them = Player {
            feet: enemy,
            ..default()
        };
        them.walk(map, Vec2::ZERO, false, DT);
        let d = enemy - start;
        let mut me = Player {
            feet: start,
            yaw: (-d.x).atan2(-d.z),
            ..default()
        };
        me.walk(map, Vec2::ZERO, false, DT);
        let mut bot = Bot::new(1 + (seed % 5) as u8, seed);
        let mut close = (0, 0);
        for tick in 0..(secs / DT) as usize {
            let before = me.feet;
            if tick % 64 == 0 {
                bot.hear(map, &me, 7, them.eye());
            }
            nav.begin_tick();
            bot.think(map, nav, &me, &[(7, &them)]).apply(&mut me, map);
            me.ammo = me.ammo.max(1);
            if (me.feet - them.feet).xz().length() < 5. {
                close.0 += 1;
                if (me.feet - before).xz().length() > 0.01 {
                    close.1 += 1;
                }
            }
        }
        close
    }

    /// Bot starts 3 to 4.5 m from each of `enemies`, in sight of them.
    fn close_contacts(map: &Range, enemies: &[Vec3]) -> Vec<(Vec3, Vec3)> {
        let mut pairs = vec![];
        for &e in enemies {
            let Some(y) = landing(map, e + Vec3::Y * 2.) else {
                continue;
            };
            let e = e.with_y(y);
            for k in 0..6 {
                let a = k as f32 * std::f32::consts::TAU / 6.;
                let r = 3. + (k % 2) as f32 * 1.5;
                let s = e + vec3(a.cos(), 0., a.sin()) * r;
                let Some(y) = landing(map, s + Vec3::Y * 1.) else {
                    continue;
                };
                let s = s.with_y(y);
                if (y - e.y).abs() > 0.5 || !map.fits(s + Vec3::Y * 0.02, STAND_HEIGHT) {
                    continue;
                }
                let (from, to) = (s + Vec3::Y * 1.5, e + Vec3::Y * 1.5);
                if map
                    .ray(from, (to - from).normalize(), from.distance(to))
                    .is_some()
                {
                    continue;
                }
                pairs.push((s, e));
            }
        }
        pairs
    }

    #[test]
    fn a_bot_too_close_stands_off_and_a_second_one_makes_a_crossfire() {
        // Open ground inside the Range's bounds, which end at z = 12.
        let mut map = Range::default();
        map.block("dirt", vec3(0., -0.5, -45.), vec3(80., 1., 80.), 0);
        let enemy = Player {
            feet: vec3(0., 0., -45.),
            ..default()
        };
        // A teammate already fights the enemy from 20 m to the south.
        let lead = Mate {
            engaging: Some(9),
            ..human_at(vec3(0., 0., -25.))
        };
        for mates in [vec![], vec![lead]] {
            let mut bot = Bot::new(3, 31);
            let mut me = Player {
                feet: vec3(-2., 0., -42.),
                // Facing the enemy.
                yaw: (-2_f32).atan2(3.),
                ..default()
            };
            let mut nav = Nav::default();
            let mut last = me.feet;
            let mut still = 0;
            for _ in 0..64 * 16 {
                nav.begin_tick();
                bot.see_team(&mates, &[]);
                let before = me.feet;
                bot.think(&map, &mut nav, &me, &[(9, &enemy)])
                    .apply(&mut me, &map);
                still = if me.feet.distance(before) < 0.005 {
                    still + 1
                } else {
                    0
                };
                last = me.feet;
            }
            let range = (last - enemy.feet).xz().length();
            assert!(
                range >= CROSSFIRE_NEAR - 1.,
                "{} mates: {range} m off",
                mates.len()
            );
            assert!(still >= 64, "{} mates: still moving at {last}", mates.len());
            // Alone in the open, it backs off to its rifle's range.
            let preferred = kit::params_with(3, me.arm()).desired_distance;
            if mates.is_empty() {
                assert!(range > preferred - 4., "{range} m off, not {preferred}");
            }
            if let Some(lead) = mates.first() {
                let angle = angle_at(enemy.feet, lead.feet, last);
                assert!(
                    (CROSSFIRE_MIN - 0.1..=CROSSFIRE_MAX + 0.1).contains(&angle),
                    "{angle} rad from the teammate's line at {last}"
                );
                assert!(
                    post_clear(lead.feet, enemy.feet, last),
                    "{last} is in the way"
                );
            }
        }
    }

    #[test]
    fn bots_that_meet_an_enemy_indoors_do_not_circle_them() {
        // Rooms and the terrace on Embassy where bots used to hover and
        // circle within 5 m of a still enemy.
        let map = crate::sim::Level::Embassy.build();
        let mut nav = Nav::with_budget(400);
        let rooms = [vec3(7., 0., -29.), vec3(7., 0., -44.), vec3(-28., 0., -37.)];
        let runs = close_contacts(&map, &rooms);
        assert!(runs.len() >= 6, "{} contacts", runs.len());
        for (i, &(start, enemy)) in runs.iter().enumerate() {
            let (close, moving) = close_ticks(&map, &mut nav, start, enemy, i as u64 + 1, 12.);
            let (close, moving) = (close as f32 * DT, moving as f32 * DT);
            assert!(
                moving < 3.,
                "from {start}: moved {moving} s of {close} s within 5 m of {enemy}"
            );
        }
    }
}
