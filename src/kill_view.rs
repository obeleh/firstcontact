//! Optional killer movement track. Only the server chooses recipients.
//! No world state, hit results or player identifiers come from the sender.
use super::{Peer, transport::Reply};
use serde::{Deserialize, Serialize};

pub const BEFORE: u64 = 12 * 64;
pub const AFTER: u64 = 160;
// Earlier seconds already exist in the victim's snapshot history.
const DETAIL: u64 = 5 * 64;
const BATCH: usize = 32;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Sample {
    tick: u64,
    feet: bevy::math::Vec3,
    yaw: f32,
    pitch: f32,
    height: f32,
    lean: f32,
    aiming: bool,
}
impl Sample {
    fn valid(self) -> bool {
        self.feet.is_finite()
            && self.yaw.abs() < 1e6
            && self.pitch.abs() <= 1.58
            && (0.1..=2.5).contains(&self.height)
            && self.lean.abs() <= 1.1
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Clip {
    death: u64,
    samples: Vec<Sample>,
}

pub(super) struct Permit {
    killer: u64,
    death: u64,
    last: Option<u64>,
}
impl Permit {
    pub fn new(killer: u64, death: u64) -> Self {
        Self {
            killer,
            death,
            last: None,
        }
    }
    fn accept(&mut self, sender: u64, now: u64, clip: &Clip) -> bool {
        if sender != self.killer
            || clip.death != self.death
            || now > self.death + AFTER + 128
            || clip.samples.is_empty()
            || clip.samples.len() > BATCH
        {
            return false;
        }
        let mut last = self.last;
        for s in &clip.samples {
            if !s.valid()
                || s.tick < self.death.saturating_sub(DETAIL)
                || s.tick > now.min(self.death + AFTER)
                || last.is_some_and(|t| t >= s.tick)
            {
                return false;
            }
            last = Some(s.tick);
        }
        self.last = last;
        true
    }
}

pub(super) fn relay(peers: &mut [Peer], now: u64) {
    for p in peers.iter_mut() {
        if p.player.health.hp > 0 {
            p.permit = None;
        }
    }
    for i in 0..peers.len() {
        let sender = peers[i].id;
        let mut inbox = std::mem::take(&mut peers[i].clips);
        for clip in inbox.drain(..) {
            for p in peers.iter_mut() {
                if p.permit
                    .as_mut()
                    .is_some_and(|g| g.accept(sender, now, &clip))
                {
                    let _ = p.wire.send(&Reply::Movement(sender, clip.clone()));
                }
            }
        }
        peers[i].clips = inbox;
    }
}

#[cfg(feature = "client")]
mod client {
    use super::*;
    use crate::net::Pose;
    use std::collections::VecDeque;

    #[derive(Default)]
    pub(crate) struct Recorder {
        ring: VecDeque<Sample>,
        pending: Vec<(u64, u64)>,
        outgoing: VecDeque<Clip>,
    }
    impl Recorder {
        pub fn record(&mut self, tick: u64, p: Pose) {
            // Reconciliation can revisit a tick. Keep its last prediction.
            while self.ring.back().is_some_and(|s| s.tick >= tick) {
                self.ring.pop_back();
            }
            while self.ring.front().is_some_and(|s| s.tick + BEFORE <= tick) {
                self.ring.pop_front();
            }
            if p.alive() {
                self.ring.push_back(Sample {
                    tick,
                    feet: p.feet,
                    yaw: p.yaw,
                    pitch: p.pitch,
                    height: p.height,
                    lean: p.lean,
                    aiming: p.aiming,
                });
            }
        }
        fn queue(&mut self, death: u64, from: u64, to: u64) {
            let samples: Vec<_> = self
                .ring
                .iter()
                .filter(|s| (from..=to).contains(&s.tick))
                .copied()
                .collect();
            for batch in samples.chunks(BATCH) {
                if self.outgoing.len() >= 64 {
                    break;
                }
                self.outgoing.push_back(Clip {
                    death,
                    samples: batch.to_vec(),
                });
            }
        }
        pub fn request(&mut self, death: u64) {
            if self.pending.len() < super::super::MAX_PLAYERS
                && !self.pending.iter().any(|(d, _)| *d == death)
            {
                self.pending.push((death, death.saturating_sub(DETAIL)));
            }
        }
        // Pace uploads at one small reliable frame per simulation tick.
        // Send the lead-in as soon as confirmed, then half-second tail blocks.
        pub fn next(&mut self, confirmed: u64) -> Option<Clip> {
            for i in (0..self.pending.len()).rev() {
                let (d, from) = self.pending[i];
                let end = if from <= d {
                    d
                } else {
                    (from + BATCH as u64 - 1).min(d + AFTER)
                };
                if confirmed < end {
                    continue;
                }
                self.queue(d, from, end);
                if end == d + AFTER {
                    self.pending.swap_remove(i);
                } else {
                    self.pending[i].1 = end + 1;
                }
            }
            self.outgoing.pop_front()
        }
    }

    #[derive(Default)]
    pub(crate) struct Track {
        key: Option<(u64, u64)>,
        samples: Vec<Sample>,
    }
    impl Track {
        pub fn append(&mut self, id: u64, clip: Clip) {
            if self.key != Some((id, clip.death)) {
                self.samples.clear();
                self.key = Some((id, clip.death));
            }
            if self.samples.len() + clip.samples.len() <= (DETAIL + AFTER + 1) as usize {
                self.samples.extend(clip.samples);
            }
        }
        pub fn apply(&self, tick: f64, poses: &mut [Pose]) {
            let Some((id, _)) = self.key else { return };
            let i = self.samples.partition_point(|s| (s.tick as f64) <= tick);
            if i == 0 {
                return;
            }
            let a = self.samples[i - 1];
            let b = self.samples.get(i).copied().unwrap_or(a);
            let dt = tick - a.tick as f64;
            if dt > 0. && (b.tick != a.tick + 1 || dt >= 1.) {
                return;
            }
            let Some(p) = poses.iter_mut().find(|p| p.id == id && p.alive()) else {
                return;
            };
            let t = dt as f32;
            let feet = a.feet.lerp(b.feet, t);
            if feet.distance(p.feet) > 0.5 {
                return;
            }
            p.feet = feet;
            let angle = b.yaw - a.yaw;
            p.yaw = a.yaw + angle.sin().atan2(angle.cos()) * t;
            p.pitch = a.pitch + (b.pitch - a.pitch) * t;
            p.height = a.height + (b.height - a.height) * t;
            p.lean = a.lean + (b.lean - a.lean) * t;
            p.aiming = a.aiming;
        }
    }
}
#[cfg(feature = "client")]
pub(crate) use client::{Recorder, Track};

#[cfg(all(test, feature = "client"))]
mod tests {
    use super::*;
    use crate::{
        net::{
            Pose,
            transport::{Request, encode},
        },
        sim::Player,
    };

    #[test]
    fn five_seconds_and_tail_are_paced_validated_and_blended() {
        let base = Pose::of(1, &Player::default());
        let mut recorder = Recorder::default();
        let mut permit = Permit::new(1, 1000);
        let mut track = Track::default();
        let mut count = 0;
        for tick in 0..=1160 {
            let local = Pose {
                yaw: tick as f32 * 0.001,
                aiming: true,
                ..base
            };
            recorder.record(tick, local);
            if tick == 1000 {
                recorder.request(tick);
            }
            if let Some(clip) = recorder.next(tick) {
                assert!(!permit.accept(2, tick, &clip));
                assert!(permit.accept(1, tick, &clip));
                assert!(!permit.accept(1, tick, &clip));
                count += clip.samples.len();
                assert!(encode(&Request::Movement(clip.clone())).unwrap().len() < 2048);
                track.append(1, clip);
            }
        }
        assert_eq!(count, 481);
        let mut poses = [base];
        track.apply(679., &mut poses);
        assert_eq!(poses[0].yaw, base.yaw);
        track.apply(810.5, &mut poses);
        assert!((poses[0].yaw - 0.8105).abs() < 0.0001);
        assert!(poses[0].aiming);
        track.apply(1160., &mut poses);
        assert!((poses[0].yaw - 1.16).abs() < 0.0001);
        assert_eq!(poses[0].hp, base.hp);
    }
}
