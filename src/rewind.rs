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

    /// The pose soldier `id` had `lag` ticks before `tick`, blended as
    /// playback blends it. `None` means use the live body: no rewind, no
    /// record, or the soldier was dead at some point since then.
    pub fn pose(&self, id: u64, tick: u64, lag: f32) -> Option<Pose> {
        if lag <= 0. {
            return None;
        }
        let at = tick as f64 - f64::from(lag);
        let index = self.frames.iter().rposition(|(t, _)| *t as f64 <= at)?;
        let (a, earlier) = &self.frames[index];
        // A death or respawn since then makes the old pose someone else's life.
        let since = self.frames.range(index..).filter(|(t, _)| *t <= tick);
        let mut lives = since.map(|(_, poses)| poses.iter().find(|p| p.id == id));
        if !lives.all(|p| p.is_some_and(|p| p.alive())) {
            return None;
        }
        let pose = match self.frames.get(index + 1) {
            Some((b, later)) => {
                let t = ((at - *a as f64) / (b - a) as f64) as f32;
                blend(earlier, later, t).into_iter().find(|p| p.id == id)?
            }
            None => *earlier.iter().find(|p| p.id == id)?,
        };
        pose.alive().then_some(pose)
    }

    /// Soldier `id`'s damage volume for a bullet `lag` ticks behind `tick`:
    /// the rewound pose, or the live one when there is none.
    pub fn body(&self, id: u64, tick: u64, lag: f32, live: &Player) -> Body {
        self.pose(id, tick, lag)
            .map_or_else(|| Body::player(live), |p| body(&p))
    }

    /// [`injury::launch`] against the soldiers as the shooter saw them.
    pub fn launch<'a>(
        &self,
        map: &Range,
        tick: u64,
        lag: f32,
        shot: Shot,
        others: impl Iterator<Item = (u64, &'a Player)>,
    ) -> Flight {
        let bodies = others
            .filter(|(_, p)| p.health.hp > 0)
            .map(|(id, p)| self.body(id, tick, lag, p));
        injury::launch(map, shot, bodies)
    }

    /// One tick of [`injury::fly`] against the soldiers as the shooter saw
    /// them, `lag` ticks before `tick`. Walls are always the current map.
    pub fn fly<'a>(
        &self,
        map: &'a mut Range,
        tick: u64,
        lag: f32,
        flight: &mut Flight,
        others: impl Iterator<Item = (u64, &'a mut Player)>,
    ) -> Option<Option<u64>> {
        let targets = others.map(|(id, p)| (id, self.body(id, tick, lag, p), &mut p.health));
        injury::fly(map, flight, targets, DT)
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
                // Do not blend across the start or end of a reload.
                reload: if p.reload > 0. && q.reload > 0. {
                    p.reload + (q.reload - p.reload) * t
                } else {
                    p.reload
                },
                ..*p
            }
        })
        .collect()
}

pub fn body(p: &Pose) -> Body {
    Body::from_pose(p.feet, p.yaw, p.height, p.lean, p.stride, p.speed, p.reload)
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
        }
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
