//! Hit registration audit (#162).
//!
//! Replays a stationary shooter firing at a moving target over a simulated
//! link, frame by frame. The client side draws the target with the real
//! [`Playback`] and aims each shot at the chest it was shown. The server side
//! moves the target, records [`History`] and resolves every bullet with the
//! same calls the game server makes. Each shot then has two verdicts: what
//! the shooter saw (the bullet against the pose on screen) and what the
//! server decided. `first-contact --hit-audit` prints the comparison
//! reported in `docs/hit-registration.md`.
use crate::injury::{self, Health};
use crate::net::{DT, Input, Pose};
use crate::playback::Playback;
use crate::rewind::{self, History};
use crate::sim::{Player, Range, Shot};
use bevy::prelude::*;
use std::collections::VecDeque;

const SHOOTER: u64 = 1;
const TARGET: u64 = 2;
/// Render rate of the shooter's client.
const FRAME: f64 = 1. / 144.;
/// Distance from the shooter to the target's path.
const DISTANCE: f32 = 25.;
/// Seconds between trigger pulls, longer than any rifle's cooldown.
const FIRE_EVERY: f64 = 0.23;
/// Height of the aim point above the feet: the chest of a standing soldier.
const CHEST: f32 = 1.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Running left and right across the line of fire.
    Crossing,
    /// Running out from behind a wall and back.
    Peek,
    /// Running to and fro behind a wall, never exposed.
    Covered,
}

impl Motion {
    pub const ALL: [Self; 3] = [Self::Crossing, Self::Peek, Self::Covered];

    pub fn label(self) -> &'static str {
        match self {
            Self::Crossing => "crossing",
            Self::Peek => "corner peek",
            Self::Covered => "behind cover",
        }
    }

    /// The span of X the target runs between.
    fn span(self) -> (f32, f32) {
        match self {
            Self::Crossing => (-6., 6.),
            Self::Peek => (-1.6, 1.2),
            Self::Covered => (-4.2, -1.6),
        }
    }

    fn map(self) -> Range {
        let mut map = Range::default();
        map.block("floor", vec3(0., -0.5, 0.), vec3(200., 1., 200.), 0);
        if self != Self::Crossing {
            // Hides the whole target once it stands left of about x = -0.9.
            map.block(
                "wall",
                vec3(-3., 1.25, 2. - DISTANCE),
                vec3(5., 2.5, 0.3),
                0,
            );
        }
        map
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub rtt_ms: f64,
    /// Share of snapshots and input packets lost, each on its own.
    pub loss: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Bullets fired at a visible target.
    pub shots: usize,
    /// Shots that struck the target as the shooter saw it.
    pub seen: usize,
    /// Shots the server scored as hits.
    pub hits: usize,
    /// Seen as a hit, scored as a miss.
    pub disputed: usize,
    /// Seen as a miss, scored as a hit: a shot through cover or past the body.
    pub phantom: usize,
    /// How far each shot rewound, in milliseconds.
    pub rewinds_ms: Vec<f32>,
    /// Distance from the shown target to its live pose when the shot fired.
    pub live_gaps_mm: Vec<f32>,
    /// Distance from the shown target to the pose the bullet met.
    pub met_gaps_mm: Vec<f32>,
}

impl Outcome {
    pub fn disputed_share(&self) -> f64 {
        self.disputed as f64 / self.seen.max(1) as f64
    }
}

/// The value at quantile `q` of `values`, or zero when empty.
pub fn quantile(values: &[f32], q: f64) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted
        .get(((sorted.len() as f64 - 1.) * q).round() as usize)
        .copied()
        .unwrap_or(0.)
}

struct Pending {
    tick: u64,
    input: Input,
    shown: Pose,
    seen: bool,
}

struct Flying {
    lag: rewind::Clock,
    flight: injury::Flight,
    seen: bool,
}

struct Audit {
    motion: Motion,
    link: Link,
    server_map: Range,
    client_map: Range,
    history: History,
    playback: Playback,
    shooter: Player,
    target: Player,
    heading: f32,
    tick: u64,
    rng: u64,
    snapshots: VecDeque<(f64, u64, Vec<Pose>)>,
    inputs: Vec<Pending>,
    flights: Vec<Flying>,
    out: Outcome,
}

/// Replays `seconds` of play and compares every shot's two verdicts.
pub fn run(motion: Motion, link: Link, compensate: bool, seconds: f64) -> Outcome {
    let (low, high) = motion.span();
    let mut audit = Audit {
        motion,
        link,
        server_map: motion.map(),
        client_map: motion.map(),
        history: if compensate {
            History::default()
        } else {
            History::disabled()
        },
        playback: Playback::default(),
        shooter: Player::default(),
        target: Player {
            feet: vec3((low + high) * 0.5, 0., -DISTANCE),
            ..default()
        },
        heading: 1.,
        tick: 0,
        rng: 0x2545_f491_4f6c_dd1d,
        snapshots: VecDeque::new(),
        inputs: vec![],
        flights: vec![],
        out: Outcome::default(),
    };
    let mut next_fire = 1.;
    for frame in 0..(seconds / FRAME) as u64 {
        let now = frame as f64 * FRAME;
        while (audit.tick + 1) as f64 * f64::from(DT) <= now {
            audit.tick += 1;
            audit.server_tick();
        }
        while audit.snapshots.front().is_some_and(|s| s.0 <= now) {
            let (arrival, tick, poses) = audit.snapshots.pop_front().unwrap();
            audit.playback.push_at(tick, poses, arrival);
        }
        audit.playback.sample(FRAME as f32);
        if now >= next_fire {
            next_fire += FIRE_EVERY;
            audit.pull_trigger(now);
        }
    }
    audit.out
}

impl Audit {
    fn lost(&mut self) -> bool {
        self.rng = self
            .rng
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.rng >> 11) as f64 / (1u64 << 53) as f64) < self.link.loss
    }

    fn one_way(&self) -> f64 {
        self.link.rtt_ms / 2000.
    }

    /// The client aims at the chest on screen and fires.
    fn pull_trigger(&mut self, now: f64) {
        let Some(shown) = self
            .playback
            .shown()
            .iter()
            .find(|p| p.id == TARGET && p.alive())
            .copied()
        else {
            return;
        };
        let eye = self.shooter.eye();
        let aim = (shown.feet + Vec3::Y * CHEST - eye).normalize();
        let input = Input {
            fire: true,
            // Settled sights shoot where they point (#196): the audit
            // measures target motion, not weapon spread.
            aim: true,
            calibration: true,
            yaw: (-aim.x).atan2(-aim.z),
            pitch: aim.y.asin(),
            shown: self.playback.view(),
            ..default()
        };
        // What the shooter sees: this bullet against the pose on screen.
        let mut predicted = self.shooter.clone();
        predicted.ammo = predicted.ammo.max(1);
        predicted.cooldown = 0.;
        let seen = input
            .apply(&mut predicted, &self.client_map)
            .is_some_and(|shot| strikes(&mut self.client_map, shot, &shown));
        let mut arrival = now + self.one_way();
        if self.lost() {
            // A lost input rides along with the next tick's packet.
            arrival += f64::from(DT);
        }
        let tick = ((arrival / f64::from(DT)).ceil() as u64).max(self.tick + 1);
        self.inputs.push(Pending {
            tick,
            input,
            shown,
            seen,
        });
    }

    fn server_tick(&mut self) {
        let tick = self.tick;
        let (low, high) = self.motion.span();
        if self.target.feet.x >= high {
            self.heading = -1.;
        } else if self.target.feet.x <= low {
            self.heading = 1.;
        }
        let run = Input {
            movement: vec2(self.heading, 0.),
            jog: true,
            ..default()
        };
        run.apply(&mut self.target, &self.server_map);
        let due = self.inputs.iter().position(|p| p.tick <= tick);
        let pending = due.map(|i| self.inputs.remove(i));
        let input = pending.as_ref().map_or(
            Input {
                yaw: self.shooter.yaw,
                pitch: self.shooter.pitch,
                aim: true,
                calibration: true,
                ..default()
            },
            |p| p.input,
        );
        self.shooter.ammo = self.shooter.ammo.max(1);
        let shot = input.apply(&mut self.shooter, &self.server_map);
        self.history.record(
            tick,
            &[
                Pose::of(SHOOTER, &self.shooter),
                Pose::of(TARGET, &self.target),
            ],
        );
        if let (Some(shot), Some(p)) = (shot, pending) {
            let lag = self.history.clock(tick, p.input.shown);
            let met = self
                .history
                .sample(TARGET, tick, lag)
                .map_or(self.target.feet, |pose| pose.feet);
            self.out.shots += 1;
            self.out.seen += usize::from(p.seen);
            self.out.rewinds_ms.push(rewind::millis(lag.lag));
            self.out
                .live_gaps_mm
                .push(p.shown.feet.distance(self.target.feet) * 1000.);
            self.out
                .met_gaps_mm
                .push(p.shown.feet.distance(met) * 1000.);
            let target = std::iter::once((TARGET, &self.target));
            let flight = self
                .history
                .launch(&self.server_map, tick, lag, shot, target);
            self.flights.push(Flying {
                lag,
                flight,
                seen: p.seen,
            });
        }
        let mut flights = std::mem::take(&mut self.flights);
        flights.retain_mut(|f| {
            self.target.health = Health::default();
            let target = std::iter::once((TARGET, &mut self.target));
            let landed = self
                .history
                .fly(&mut self.server_map, tick, f.lag, &mut f.flight, target);
            let Some(victim) = landed else {
                return true;
            };
            let hit = victim == Some(TARGET);
            self.out.hits += usize::from(hit);
            self.out.disputed += usize::from(f.seen && !hit);
            self.out.phantom += usize::from(!f.seen && hit);
            false
        });
        self.flights = flights;
        self.target.health = Health::default();
        if !self.lost() {
            let arrival = tick as f64 * f64::from(DT) + self.one_way();
            let poses = vec![Pose::of(TARGET, &self.target)];
            self.snapshots.push_back((arrival, tick, poses));
        }
    }
}

/// Whether `shot` strikes a soldier standing still at `pose` on `map`.
pub fn strikes(map: &mut Range, shot: Shot, pose: &Pose) -> bool {
    let body = rewind::body(pose);
    let mut flight = injury::launch(map, shot, std::iter::once(body));
    let mut health = Health::default();
    loop {
        let target = std::iter::once((TARGET, rewind::body(pose), &mut health));
        if let Some(victim) = injury::fly(map, &mut flight, target, DT) {
            return victim == Some(TARGET);
        }
    }
}

pub const RTTS: [f64; 4] = [0., 20., 60., 120.];

/// Prints the audit table: every motion at every RTT, clean and lossy, with
/// and without lag compensation.
pub fn main(args: &[String]) -> std::io::Result<()> {
    let seconds = match args {
        [] => 60.,
        [flag, value] if flag == "--seconds" => value
            .parse()
            .map_err(|_| std::io::Error::other("expected --seconds <number>"))?,
        _ => return Err(std::io::Error::other("usage: --hit-audit [--seconds <n>]")),
    };
    println!(
        "| Target | RTT | Loss | Rewind | Shots | Seen hits | Server hits | Disputed | Phantom | Shown→live p50 / max | Shown→met max | Rewind p50 |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    for motion in Motion::ALL {
        for loss in [0., 0.05] {
            for rtt_ms in RTTS {
                for compensate in [false, true] {
                    let o = run(motion, Link { rtt_ms, loss }, compensate, seconds);
                    println!(
                        "| {} | {rtt_ms:.0} ms | {:.0}% | {} | {} | {} | {} | {} ({:.0}%) | {} | {:.0} / {:.0} mm | {:.0} mm | {:.0} ms |",
                        motion.label(),
                        loss * 100.,
                        if compensate { "on" } else { "off" },
                        o.shots,
                        o.seen,
                        o.hits,
                        o.disputed,
                        o.disputed_share() * 100.,
                        o.phantom,
                        quantile(&o.live_gaps_mm, 0.5),
                        quantile(&o.live_gaps_mm, 1.),
                        quantile(&o.met_gaps_mm, 1.),
                        quantile(&o.rewinds_ms, 0.5),
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECONDS: f64 = 20.;

    fn clean(rtt_ms: f64) -> Link {
        Link { rtt_ms, loss: 0. }
    }

    #[test]
    fn the_target_runs_its_whole_span() {
        for motion in Motion::ALL {
            let audit_map = motion.map();
            let (low, high) = motion.span();
            let mut p = Player {
                feet: vec3(low, 0., -DISTANCE),
                ..default()
            };
            let mut reached = low;
            for _ in 0..400 {
                Input {
                    movement: Vec2::X,
                    jog: true,
                    ..default()
                }
                .apply(&mut p, &audit_map);
                reached = reached.max(p.feet.x);
            }
            assert!(reached >= high, "{motion:?} reached {reached}");
        }
    }

    #[test]
    fn with_rewind_the_server_agrees_with_what_the_shooter_saw() {
        for motion in [Motion::Crossing, Motion::Peek] {
            for rtt_ms in RTTS {
                let o = run(motion, clean(rtt_ms), true, SECONDS);
                assert!(o.shots > 60, "{motion:?} {rtt_ms}: {o:?}");
                assert!(o.seen * 10 > o.shots * 3, "{motion:?} {rtt_ms}: {o:?}");
                assert_eq!(o.disputed, 0, "{motion:?} {rtt_ms}: {o:?}");
                assert_eq!(o.phantom, 0, "{motion:?} {rtt_ms}: {o:?}");
                // The bullet met the pose on screen to the wire's precision.
                assert!(
                    quantile(&o.met_gaps_mm, 1.) < 5.,
                    "{motion:?} {rtt_ms}: {o:?}"
                );
            }
        }
    }

    #[test]
    fn without_rewind_a_crossing_target_is_disputed_at_real_pings() {
        let o = run(Motion::Crossing, clean(120.), false, SECONDS);
        assert!(o.disputed_share() > 0.5, "{o:?}");
        assert!(quantile(&o.live_gaps_mm, 0.5) > 500., "{o:?}");
    }

    #[test]
    fn cover_stops_every_bullet_with_or_without_rewind() {
        for compensate in [false, true] {
            for rtt_ms in RTTS {
                let o = run(Motion::Covered, clean(rtt_ms), compensate, SECONDS);
                assert!(o.shots > 60, "{rtt_ms} {compensate}: {o:?}");
                assert_eq!((o.seen, o.hits), (0, 0), "{rtt_ms} {compensate}: {o:?}");
            }
        }
    }

    #[test]
    fn rewind_never_reaches_past_its_bound() {
        let o = run(Motion::Crossing, clean(600.), true, SECONDS);
        let bound = rewind::millis(rewind::MAX_TICKS as f32);
        assert!(quantile(&o.rewinds_ms, 1.) <= bound + 0.01, "{o:?}");
        assert!(quantile(&o.rewinds_ms, 0.5) >= bound - 0.01, "{o:?}");
        // Beyond the bound the shooter must lead the target again.
        assert!(o.disputed > 0, "{o:?}");
    }

    #[test]
    fn loss_keeps_disputes_rare_with_rewind() {
        for rtt_ms in RTTS {
            let link = Link { rtt_ms, loss: 0.05 };
            let o = run(Motion::Crossing, link, true, SECONDS);
            assert!(o.disputed_share() < 0.05, "{rtt_ms}: {o:?}");
            assert_eq!(o.phantom, 0, "{rtt_ms}: {o:?}");
        }
    }
}
