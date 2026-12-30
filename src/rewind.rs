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
//! past, whatever their ping, and only living soldiers who have not died
//! since can be hit.
use crate::injury::{self, Body, Flight};
use crate::net::{DT, Pose};
use crate::sim::{Player, Range, Shot};
use bevy::prelude::*;
use std::collections::VecDeque;

/// The furthest back a shot can rewind, 16 ticks or 250 ms at 64 Hz.
pub const MAX_TICKS: u64 = 16;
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
    frames: VecDeque<(u64, Vec<Pose>)>,
    enabled: bool,
}

impl Default for History {
    fn default() -> Self {
        Self {
            frames: VecDeque::new(),
            enabled: true,
        }
    }
}

impl History {
    /// `FC_LAG_COMPENSATION=off` resolves every bullet against live poses.
    pub fn from_env() -> Self {
        Self {
            enabled: std::env::var("FC_LAG_COMPENSATION").as_deref() != Ok("off"),
            ..Self::default()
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
        let sent = postcard::to_stdvec(poses)
            .ok()
            .and_then(|bytes| postcard::from_bytes(&bytes).ok())
            .unwrap_or_else(|| poses.to_vec());
        self.frames.retain(|(t, _)| *t < tick);
        self.frames.push_back((tick, sent));
        while self
            .frames
            .front()
            .is_some_and(|(t, _)| t + MAX_TICKS + 1 < tick)
        {
            self.frames.pop_front();
        }
    }

    /// Forget every recorded pose, as when everyone respawns or the map
    /// switches (#347).
    pub fn clear(&mut self) {
        self.frames.clear();
    }

    /// How many ticks a shot fired on `tick` rewinds: back to the tick its
    /// shooter was shown, never into the future and never past the bound.
    pub fn lag(&self, tick: u64, shown: Option<f64>) -> f32 {
        match shown {
            Some(shown) if self.enabled && shown.is_finite() => {
                (tick as f64 - shown).clamp(0., MAX_TICKS as f64) as f32
            }
            _ => 0.,
        }
    }

    pub fn clock(&self, tick: u64, view: Option<View>) -> Clock {
        let lag = self.lag(tick, view.map(|v| v.at));
        let initial = view
            .filter(|v| {
                lag > 0.
                    && v.a >= tick.saturating_sub(MAX_TICKS)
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
                let b = self
                    .frames
                    .iter()
                    .find(|(t, _)| *t == view.b)?
                    .1
                    .iter()
                    .find(|p| p.id == id)?;
                let t = (at - view.a as f64) as f32 / (view.b - view.a) as f32;
                return Some(blend_pose(&a, b, t));
            }
        }
        self.pose(id, tick, clock.lag)
    }

    fn alive_since(&self, id: u64, first: usize) -> Option<Pose> {
        let mut start: Option<Pose> = None;
        for (_, poses) in self.frames.range(first..) {
            let pose = poses.iter().find(|p| p.id == id && p.alive())?;
            if let Some(old) = start
                && old.feet.distance(pose.feet) > 1.
            {
                return None;
            }
            start = Some(*pose);
        }
        self.frames[first].1.iter().find(|p| p.id == id).copied()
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
        let q = later.iter().find(|q| q.id == id)?;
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
                .map_or_else(|| Body::player(p), body)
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
        let targets = others.map(|(id, p)| {
            let start = self.sample(id, tick, clock);
            let end = start.and_then(|a| {
                // Never use a future snapshot or sweep across a respawn/teleport.
                let next = if clock.lag >= 1. {
                    self.sample(id, tick + 1, clock)?
                } else {
                    Pose::of(id, p)
                };
                (a.feet.distance(next.feet) <= 1.).then(|| body(&next))
            });
            (
                id,
                start.as_ref().map_or_else(|| Body::player(p), body),
                end,
                &mut p.health,
            )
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
        // Do not blend across the start or end of a reload.
        reload: if p.reload > 0. && q.reload > 0. {
            p.reload + (q.reload - p.reload) * t
        } else {
            p.reload
        },
        ..*p
    }
}

pub fn body(p: &Pose) -> Body {
    Body::from_pose(
        p.feet,
        p.yaw,
        p.height,
        p.lean,
        p.stride,
        injury::gait_velocity(p.speed, p.yaw, p.jumped),
        p.reload,
        if p.aiming { 1. } else { 0. },
    )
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

    #[test]
    fn disabled_history_never_rewinds() {
        let mut h = History::disabled();
        h.record(1, &[pose(1, 0., true)]);
        h.record(2, &[pose(1, 1., true)]);
        assert_eq!(h.lag(2, Some(1.)), 0.);
        assert!(h.pose(1, 2, 1.).is_none());
    }
}
