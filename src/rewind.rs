//! Lag compensation for bullets (#162).
//!
//! A client draws other soldiers a few ticks behind the newest snapshot
//! (see [`crate::playback`]), and its shot reaches the server a round trip
//! after that. Testing the bullet against where targets stand *now* makes a
//! crossing target hard to hit at any real ping. The server therefore keeps the
//! poses it sent for the last [`MAX_TICKS`] ticks. A bullet flies against the
//! poses its shooter was shown, blended exactly as playback blends them, while
//! walls and the rest of the map stay current, so cover still stops it.
//!
//! The rewind is bounded: a shooter can reach at most [`MAX_TICKS`] into the
//! past by default (`FC_MAX_REWIND_MS` changes it), whatever their ping, and
//! only living soldiers who have not died since can be hit.
use crate::injury::{self, Body, Flight};
use crate::net::{DT, Pose};
use crate::sim::{Player, Range, Shot};
use bevy::prelude::*;
use std::collections::{HashMap, VecDeque};

#[path = "ragdoll_prone.rs"]
mod prone;
pub use prone::{brace_rifle, rifle_pitch};

/// The furthest back a shot can rewind by default, 16 ticks or 250 ms at 64 Hz.
pub const MAX_TICKS: u64 = 16;
/// The largest rewind `FC_MAX_REWIND_MS` may ask for, one second.
const LIMIT_TICKS: u64 = 64;
// Bound interpolation across packet gaps independently of the rewind window.
const MAX_GAP: u64 = 6;

/// Only timing metadata crosses the wire. Equal endpoints denote extrapolation.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct View {
    pub at: f64,
    pub a: u64,
    pub b: u64,
}

#[derive(Clone, Copy, Default)]
pub struct Clock {
    pub lag: f32,
    initial: Option<(u64, View)>,
}

pub struct History {
    /// Each tick's poses, sorted by soldier id.
    frames: VecDeque<(u64, Vec<Pose>)>,
    /// For each soldier alive in the newest frame, the oldest recorded tick
    /// from which they stayed alive without a jump of more than a metre.
    since: HashMap<u64, u64>,
    enabled: bool,
    /// The furthest back a shot can rewind, in ticks.
    limit: u64,
}

impl Default for History {
    fn default() -> Self {
        Self {
            frames: VecDeque::new(),
            since: HashMap::new(),
            enabled: true,
            limit: MAX_TICKS,
        }
    }
}

impl History {
    /// `FC_LAG_COMPENSATION=off` resolves every bullet against live poses.
    /// `FC_MAX_REWIND_MS` sets the bound, up to one second.
    pub fn from_env() -> Self {
        let limit = std::env::var("FC_MAX_REWIND_MS").ok().map(|ms| {
            ms.trim()
                .parse::<f32>()
                .ok()
                .filter(|ms| (0. ..=millis(LIMIT_TICKS as f32)).contains(ms))
                .map(|ms| (ms / millis(1.)).round() as u64)
                .unwrap_or_else(|| {
                    println!("FC_MAX_REWIND_MS={ms} is not 0 to 1000; using the default");
                    MAX_TICKS
                })
        });
        Self {
            enabled: std::env::var("FC_LAG_COMPENSATION").as_deref() != Ok("off"),
            ..Self::default()
        }
        .with_limit(limit.unwrap_or(MAX_TICKS))
    }

    /// Bound the rewind to `ticks`, at most one second.
    pub fn with_limit(self, ticks: u64) -> Self {
        Self {
            limit: ticks.min(LIMIT_TICKS),
            ..self
        }
    }

    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }

    /// Remember everyone's pose on `tick`, as a snapshot carries it. Call
    /// once per tick after movement and before bullets fly.
    pub fn record(&mut self, tick: u64, poses: &[Pose]) {
        if !self.enabled {
            return;
        }
        // The wire rounds some fields. Keep exactly what clients receive.
        let mut sent: Vec<Pose> = postcard::to_stdvec(poses)
            .ok()
            .and_then(|bytes| postcard::from_bytes(&bytes).ok())
            .unwrap_or_else(|| poses.to_vec());
        sent.sort_by_key(|p| p.id);
        if self.frames.back().is_some_and(|(t, _)| *t >= tick) {
            // A tick recorded again replaces it and everything after it.
            let kept: Vec<_> = self.frames.drain(..).filter(|(t, _)| *t < tick).collect();
            self.since.clear();
            for (t, poses) in kept {
                self.push(t, poses);
            }
        }
        self.push(tick, sent);
        while self
            .frames
            .front()
            .is_some_and(|(t, _)| t + self.limit + 1 < tick)
        {
            self.frames.pop_front();
        }
    }

    fn push(&mut self, tick: u64, poses: Vec<Pose>) {
        let previous = self.frames.back().map(|(_, p)| p.as_slice());
        self.since = poses
            .iter()
            .filter(|p| p.alive())
            .map(|p| {
                let start = previous
                    .and_then(|prev| find(prev, p.id))
                    .filter(|q| q.alive() && q.feet.distance(p.feet) <= 1.)
                    .and_then(|_| self.since.get(&p.id).copied());
                (p.id, start.unwrap_or(tick))
            })
            .collect();
        self.frames.push_back((tick, poses));
    }

    /// Forget every recorded pose, as when everyone respawns or the map
    /// switches (#347).
    pub fn clear(&mut self) {
        self.frames.clear();
        self.since.clear();
    }

    /// How many ticks a shot fired on `tick` rewinds: back to the tick its
    /// shooter was shown, never into the future and never past the bound.
    pub fn lag(&self, tick: u64, shown: Option<f64>) -> f32 {
        match shown {
            Some(shown) if self.enabled && shown.is_finite() => {
                (tick as f64 - shown).clamp(0., self.limit as f64) as f32
            }
            _ => 0.,
        }
    }

    pub fn clock(&self, tick: u64, view: Option<View>) -> Clock {
        let lag = self.lag(tick, view.map(|v| v.at));
        let initial = view
            .filter(|v| {
                lag > 0.
                    && v.a >= tick.saturating_sub(self.limit)
                    && v.a <= v.b
                    && v.b <= tick
                    && v.at >= v.a as f64
                    && if v.a == v.b {
                        v.at <= v.a as f64 + 2.
                    } else {
                        v.b - v.a <= MAX_GAP && v.at <= v.b as f64
                    }
            })
            .map(|v| (tick, v));
        Clock { lag, initial }
    }

    /// Reconstruct the displayed bracket even when the shooter missed a snapshot.
    /// After that bracket the projectile follows the ordinary delayed timeline.
    pub fn sample(&self, id: u64, tick: u64, clock: Clock) -> Option<Pose> {
        if let Some((fired, view)) = clock.initial {
            let at = view.at + tick.saturating_sub(fired) as f64;
            if tick == fired || at < view.b as f64 {
                let first = self.frames.iter().position(|(t, _)| *t == view.a)?;
                let a = self.alive_since(id, first)?;
                if view.a == view.b {
                    return Some(extrapolate(a, (at - view.a as f64) as f32 * DT));
                }
                let b = find(&self.frames.iter().find(|(t, _)| *t == view.b)?.1, id)?;
                let t = (at - view.a as f64) as f32 / (view.b - view.a) as f32;
                return Some(blend_pose(&a, b, t));
            }
        }
        self.pose(id, tick, clock.lag)
    }

    /// The pose soldier `id` had in frame `first`, if they stayed alive and
    /// did not teleport from then to the newest frame.
    fn alive_since(&self, id: u64, first: usize) -> Option<Pose> {
        let (tick, poses) = &self.frames[first];
        (*self.since.get(&id)? <= *tick)
            .then(|| find(poses, id).copied())
            .flatten()
    }

    /// The pose soldier `id` had `lag` ticks before `tick`, blended as
    /// playback blends it. `None` means use the live body: no rewind, no
    /// record, or the soldier was dead at some point since then.
    pub fn pose(&self, id: u64, tick: u64, lag: f32) -> Option<Pose> {
        if lag <= 0. {
            return None;
        }
        let at = tick as f64 - f64::from(lag);
        let index = self.frames.iter().rposition(|(t, _)| *t as f64 <= at)?;
        let a = self.frames[index].0;
        let p = self.alive_since(id, index)?;
        let Some((b, later)) = self.frames.get(index + 1) else {
            return Some(p);
        };
        let q = find(later, id)?;
        Some(blend_pose(&p, q, ((at - a as f64) / (b - a) as f64) as f32))
    }

    /// [`injury::launch`] against the soldiers as the shooter saw them.
    pub fn launch<'a>(
        &self,
        map: &Range,
        tick: u64,
        clock: Clock,
        shot: Shot,
        others: impl Iterator<Item = (u64, &'a Player)>,
    ) -> Flight {
        let bodies = others.filter(|(_, p)| p.health.hp > 0).map(|(id, p)| {
            self.sample(id, tick, clock)
                .as_ref()
                .map_or_else(|| live_body(p), body)
        });
        injury::launch(map, shot, bodies)
    }

    /// One tick of [`injury::fly`] against the soldiers as the shooter saw
    /// them, `lag` ticks before `tick`. Walls are always the current map.
    pub fn fly<'a>(
        &self,
        map: &'a mut Range,
        tick: u64,
        clock: Clock,
        flight: &mut Flight,
        others: impl Iterator<Item = (u64, &'a mut Player)>,
    ) -> Option<Option<u64>> {
        // Skip soldiers the bullet cannot reach this tick before assembling
        // their bodies. A moving body reaches a metre further.
        let clearance = flight.clearance(DT);
        let targets = others.filter_map(move |(id, p)| {
            if p.health.hp == 0 {
                return None;
            }
            let start = self.sample(id, tick, clock);
            let feet = start.map_or(p.feet, |s| s.feet);
            if clearance(feet) > injury::BODY_REACH + 1.05 {
                return None;
            }
            let end = start.and_then(|a| {
                // Never use a future snapshot or sweep across a respawn/teleport.
                let next = if clock.lag >= 1. {
                    self.sample(id, tick + 1, clock)?
                } else {
                    Pose::of(id, p)
                };
                (a.feet.distance(next.feet) <= 1.).then(|| body(&next))
            });
            Some((
                id,
                start.as_ref().map_or_else(|| live_body(p), body),
                end,
                &mut p.health,
            ))
        });
        injury::fly_moving(map, flight, targets, DT)
    }
}

/// Poses a fraction `t` of the way from `earlier` to `later`, as playback
/// draws them. A soldier who teleported, died or respawned in between keeps
/// the earlier pose. Shots rewind with the same blend.
pub fn blend(earlier: &[Pose], later: &[Pose], t: f32) -> Vec<Pose> {
    earlier
        .iter()
        .map(|p| {
            let Some(q) = later
                .iter()
                .find(|q| q.id == p.id && q.alive() == p.alive())
            else {
                return *p;
            };
            blend_pose(p, q, t)
        })
        .collect()
}

pub fn extrapolate(p: Pose, dt: f32) -> Pose {
    Pose {
        feet: if p.alive() {
            p.feet + p.speed * dt
        } else {
            p.feet
        },
        ..p
    }
}

fn blend_pose(p: &Pose, q: &Pose, t: f32) -> Pose {
    if p.feet.distance(q.feet) > 1. {
        return *p;
    }
    let turn = q.yaw - p.yaw;
    Pose {
        feet: p.feet.lerp(q.feet, t),
        speed: p.speed.lerp(q.speed, t),
        height: p.height.lerp(q.height, t),
        lean: p.lean.lerp(q.lean, t),
        stride: p.stride.lerp(q.stride, t),
        yaw: p.yaw + turn.sin().atan2(turn.cos()) * t,
        pitch: p.pitch.lerp(q.pitch, t),
        recoil: p.recoil.lerp(q.recoil, t),
        action: p.action.blend(q.action, t),
        // Do not blend across the start or end of a reload.
        reload: if p.reload > 0. && q.reload > 0. {
            p.reload + (q.reload - p.reload) * t
        } else {
            p.reload
        },
        ..*p
    }
}

// Even without a buffered tick, use the same crawl as a displayed
// snapshot. Keep the continuous local sight and reload values.
fn live_body(p: &Player) -> Body {
    let mut body = Body::player(p);
    if body.figure.prone > 0. {
        let pose = Pose::of(0, p);
        prone::legs(&mut body.figure, &pose);
        brace_rifle(&mut body.figure, &pose);
    }
    body
}

pub fn body(p: &Pose) -> Body {
    body_with_aim(p, f32::from(p.aiming))
}

/// Playback eases the rifle onto the sights. Binoculars always follow the
/// snapshot flag, just like the held prop and the server's rewind.
pub fn body_with_aim(p: &Pose, rifle_aim: f32) -> Body {
    let mut body = body_with_gait(p, rifle_aim, fc_sim::character_profile::standard().gait);
    brace_rifle(&mut body.figure, p);
    body
}

/// Shared base pose. Renderers finish with [brace_rifle] after weapon handling.
pub fn body_with_gait(p: &Pose, rifle_aim: f32, gait: fc_sim::character_profile::Gait) -> Body {
    let mut body = Body::from_pose_limping(
        p.feet,
        p.yaw,
        p.height,
        p.lean,
        p.stride,
        injury::gait_velocity(p.speed, p.yaw, p.jumped),
        p.rifle_reload(),
        if p.glasses {
            f32::from(p.aiming)
        } else {
            rifle_aim
        },
        p.pitch,
        p.glasses,
        p.limp,
        gait,
    );
    prone::legs(&mut body.figure, p);
    body
}

fn find(poses: &[Pose], id: u64) -> Option<&Pose> {
    poses
        .binary_search_by_key(&id, |p| p.id)
        .ok()
        .map(|i| &poses[i])
}

/// Milliseconds for a lag in ticks.
pub fn millis(lag: f32) -> f32 {
    lag * DT * 1000.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(id: u64, x: f32, alive: bool) -> Pose {
        Pose {
            stride: 0.,
            speed: Vec3::X * 3.8,
            hp: if alive { 100 } else { 0 },
            id,
            feet: Vec3::new(x, 0., 0.),
            height: 1.8,
            yaw: 0.,
            pitch: 0.,
            lean: 0.,
            jumped: false,
            shuffle: false,
            reload: 0.,
            ammo: 0,
            recoil: 0.,
            aiming: false,
            glasses: false,
            torch: false,
            rocket: false,
            pistol: false,
            limp: injury::Limp::None,
            action: Default::default(),
        }
    }

    #[test]
    fn replay_and_live_shots_follow_both_binocular_holds_across_the_wire() {
        for ads in [0., 0.49, 0.5, 1.] {
            let player = Player {
                feet: vec3(3., 1., -7.),
                yaw: 0.73,
                pitch: 0.28,
                slot: crate::sim::WeaponSlot::Binoculars,
                ads,
                ..default()
            };
            let sent = Pose::of(7, &player);
            let mut history = History::default();
            history.record(1, &[sent]);
            let received = history.frames[0].1[0];
            assert!(received.glasses);
            assert_eq!(received.aiming, ads >= 0.5);
            // The later snapshot has switched back to the rifle. Playback
            // and rewind retain the earlier equipment until that tick.
            let shown = blend_pose(
                &received,
                &Pose {
                    glasses: false,
                    ..received
                },
                0.75,
            );
            let live = Body::player(&player);
            let rewound = body(&shown);
            let mut arms = 0;
            rewound.visit_volumes(|v| {
                if !matches!(v.region, injury::Region::Forearm | injury::Region::UpperArm) {
                    return;
                }
                live.visit_volumes(|expected| {
                    if v.region == expected.region && v.right == expected.right {
                        // Only the wire's pitch quantization may separate them.
                        assert!(
                            v.a.distance(expected.a) < 0.005,
                            "{ads} {:?} start",
                            v.region
                        );
                        assert!(v.b.distance(expected.b) < 0.005, "{ads} {:?} end", v.region);
                        arms += 1;
                    }
                });
            });
            assert_eq!(arms, 4);
        }
    }

    #[test]
    fn missing_snapshot_and_prediction_use_the_displayed_samples() {
        let mut h = History::default();
        for (tick, x) in [(9, 0.), (10, 0.07), (11, 0.02), (12, 0.), (13, 0.)] {
            h.record(tick, &[pose(7, x, true)]);
        }
        let sample = |a, b, at| {
            let clock = h.clock(13, Some(View { a, b, at }));
            h.sample(7, 13, clock).unwrap().feet.x
        };
        // A reversal on tick 10 was lost. The client interpolated 9 to 11.
        assert!((sample(9, 11, 10.) - 0.01).abs() < 0.001);
        assert!((sample(9, 9, 10.5) - 3.8 * DT * 1.5).abs() < 0.001);
        // Bad brackets fall back to ordinary history, never a client pose.
        for (a, b) in [(9, 14), (11, 9), (7, 7), (0, 11)] {
            assert!((sample(a, b, 10.) - 0.07).abs() < 0.001);
        }
        h.record(14, &[pose(7, 5., true)]);
        let clock = h.clock(
            14,
            Some(View {
                a: 9,
                b: 11,
                at: 10.,
            }),
        );
        assert!(h.sample(7, 14, clock).is_none());
    }

    #[test]
    fn a_cleared_history_rewinds_nobody_to_a_pose_from_before() {
        let mut h = History::default();
        for tick in 0..10 {
            h.record(tick, &[pose(7, tick as f32, true)]);
        }
        assert!(
            h.pose(7, 9, 4.).is_some(),
            "control: the bound reaches back"
        );
        h.clear();
        h.record(10, &[pose(7, 50., true)]);
        assert!(h.pose(7, 10, 4.).is_none());
    }

    #[test]
    fn rewinds_to_the_blended_pose_within_the_bound() {
        let mut h = History::default();
        for tick in 0..40 {
            h.record(tick, &[pose(1, tick as f32 * 0.1, true)]);
        }
        let back = h.pose(1, 39, 2.5).unwrap();
        assert!((back.feet.x - 3.65).abs() < 1e-4, "{}", back.feet.x);
        // Live: no rewind asked for.
        assert!(h.pose(1, 39, 0.).is_none());
        // The lag is bounded and never negative.
        assert_eq!(h.lag(39, Some(0.)), MAX_TICKS as f32);
        assert_eq!(h.lag(39, Some(45.)), 0.);
        assert_eq!(h.lag(39, Some(36.5)), 2.5);
        assert_eq!(h.lag(39, None), 0.);
        assert_eq!(h.lag(39, Some(f64::NAN)), 0.);
        // Only the bounded window is kept.
        assert!(h.frames.len() as u64 <= MAX_TICKS + 2);
        assert_eq!(h.since.len(), 1);
        assert!(h.pose(1, 39, MAX_TICKS as f32).is_some());
    }

    #[test]
    fn a_death_or_respawn_since_the_shown_tick_disables_the_rewind() {
        let mut h = History::default();
        for tick in 0..10 {
            h.record(tick, &[pose(1, 0., tick != 6), pose(2, 5., true)]);
        }
        assert!(h.pose(1, 9, 5.).is_none());
        assert!(h.pose(1, 9, 2.).is_some());
        assert!(h.pose(2, 9, 5.).is_some());
        // Someone who joined after the shown tick has no old pose.
        assert!(h.pose(3, 9, 5.).is_none());
    }

    /// Times bullets against a full server's history; it checks nothing.
    /// `cargo test --release -p fc-server rewind::tests::time_a_full_firefight -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn time_a_full_firefight() {
        use crate::injury::Health;
        use crate::net::Input;
        let mut map = Range::layout();
        let centre = crate::sim::Level::Range.spawn(0).feet;
        let ring = |id: u64, tick: u64| {
            let a = id as f32 / 32. * std::f32::consts::TAU + tick as f32 * DT * 0.3;
            centre + Vec3::new(a.cos(), 0., a.sin()) * 12.
        };
        let mut soldiers: Vec<(u64, Player)> = (1..=32).map(|id| (id, Player::default())).collect();
        let mut history = History::default();
        let mut flights = vec![];
        let (mut steps, mut shots) = (0usize, 0usize);
        let mut hits = std::collections::BTreeMap::<u64, usize>::new();
        let mut spent = std::time::Duration::ZERO;
        for tick in 0..640u64 {
            for (id, p) in &mut soldiers {
                p.feet = ring(*id, tick);
                p.speed = (ring(*id, tick + 1) - p.feet) / DT;
                p.health = Health::default();
                p.ammo = p.ammo.max(1);
            }
            let poses: Vec<Pose> = soldiers.iter().map(|(id, p)| Pose::of(*id, p)).collect();
            let started = std::time::Instant::now();
            history.record(tick, &poses);
            let view = (tick > 8).then(|| View {
                at: tick as f64 - 6.5,
                a: tick - 7,
                b: tick - 6,
            });
            let clock = history.clock(tick, view);
            for i in 0..soldiers.len() {
                let (id, p) = &mut soldiers[i];
                let across = centre - p.feet;
                let input = Input {
                    yaw: (-across.x).atan2(-across.z),
                    fire: true,
                    calibration: true,
                    ..default()
                };
                let (id, Some(shot)) = (*id, input.apply(p, &map)) else {
                    continue;
                };
                shots += 1;
                let others = soldiers
                    .iter()
                    .filter(|(o, _)| *o != id)
                    .map(|(o, p)| (*o, p));
                flights.push((id, clock, history.launch(&map, tick, clock, shot, others)));
            }
            flights.retain_mut(|(id, clock, flight)| {
                steps += 1;
                let others = soldiers
                    .iter_mut()
                    .filter(|(o, _)| o != id)
                    .map(|(o, p)| (*o, p));
                let Some(victim) = history.fly(&mut map, tick, *clock, flight, others) else {
                    return true;
                };
                *hits.entry(victim.unwrap_or(0)).or_default() += 1;
                false
            });
            spent += started.elapsed();
        }
        println!(
            "{shots} shots, {steps} flight steps: {:.1} µs per tick, {:.2} µs per flight step",
            spent.as_secs_f64() * 1e6 / 640.,
            spent.as_secs_f64() * 1e6 / steps.max(1) as f64
        );
        println!("landed by victim (0 = no one): {hits:?}");
    }

    #[test]
    fn a_teleport_or_a_rerecorded_tick_ends_the_rewind_there() {
        let mut h = History::default();
        for tick in 0..10 {
            let x = if tick < 5 { 0. } else { 3. };
            h.record(tick, &[pose(2, 0., true), pose(1, x, true)]);
        }
        assert!(h.pose(1, 9, 4.).is_some(), "since the teleport");
        assert!(h.pose(1, 9, 5.).is_none(), "across it");
        assert_eq!(h.pose(2, 9, 9.).unwrap().id, 2, "frames stay sorted");
        // Recording tick 4 again drops ticks 4 to 9 and their teleport.
        h.record(4, &[pose(1, 0.1, true), pose(2, 0., true)]);
        assert!(h.pose(1, 4, 4.).is_some());
        assert_eq!(h.frames.len(), 5);
    }

    #[test]
    fn the_bound_can_be_set() {
        let mut h = History::default().with_limit(4);
        for tick in 0..20 {
            h.record(tick, &[pose(1, tick as f32, true)]);
        }
        assert_eq!(h.lag(19, Some(10.)), 4.);
        assert!(h.pose(1, 19, 4.).is_some());
        assert_eq!(h.frames.len(), 6);
        assert_eq!(History::default().with_limit(1000).limit, LIMIT_TICKS);
        assert_eq!(History::default().with_limit(0).lag(19, Some(10.)), 0.);
    }

    #[test]
    fn disabled_history_never_rewinds() {
        let mut h = History::disabled();
        h.record(1, &[pose(1, 0., true)]);
        h.record(2, &[pose(1, 1., true)]);
        assert_eq!(h.lag(2, Some(1.)), 0.);
        assert!(h.pose(1, 2, 1.).is_none());
    }
}
