//! Render-only movement. The simulation, collision and shooting use authoritative poses.
use crate::net::{DT, Pose};
use bevy::prelude::*;
use std::collections::VecDeque;

#[derive(Default)]
pub struct View {
    previous: Option<Vec3>,
    offset: Vec3,
}

impl View {
    pub fn step(&mut self, before: Vec3, correction: Vec3, reset: bool) {
        let start = before + self.offset;
        // Preserve the predicted path. Ease ordinary corrections at a bounded
        // speed, with faster convergence if the camera gets far from the body.
        self.offset -= correction;
        let error = self.offset.length();
        let speed = 0.32 + (error - 0.12).max(0.) * 10.;
        self.offset -= (self.offset * (1. - (-DT / 0.065).exp())).clamp_length_max(speed * DT);
        if reset || self.offset.length() > 0.35 {
            *self = Self::default();
        } else {
            self.previous = Some(start);
        }
    }

    pub fn eye(&self, current: Vec3, fraction: f32) -> Vec3 {
        self.previous
            .map_or(current, |from| from.lerp(current + self.offset, fraction))
    }
}

#[derive(Default)]
pub struct Playback {
    frames: VecDeque<(u64, Vec<Pose>)>,
    cursor: Option<f64>,
}

impl Playback {
    pub fn push(&mut self, tick: u64, poses: Vec<Pose>) {
        self.frames.push_back((tick, poses));
        if self.frames.len() > 16 {
            self.frames.pop_front();
        }
    }

    pub fn sample(&mut self, seconds: f32) -> Vec<Pose> {
        let Some((tick, latest)) = self.frames.back() else {
            return vec![];
        };
        // Stay three ticks behind the server. Slew the clock instead of jumping on packet bursts.
        let goal = *tick as f64 - 3.;
        let cursor = self.cursor.get_or_insert(goal);
        let rate = (1. + (goal - *cursor) * 0.04).clamp(0.90, 1.10);
        *cursor = (*cursor + seconds as f64 / DT as f64 * rate).clamp(goal - 5., *tick as f64 + 2.);
        let Some((a, earlier)) = self.frames.iter().rev().find(|(t, _)| *t as f64 <= *cursor)
        else {
            return self.frames.front().unwrap().1.clone();
        };
        let Some((b, later)) = self.frames.iter().find(|(t, _)| *t as f64 > *cursor) else {
            let dt = (*cursor - *tick as f64) as f32 * DT;
            return latest
                .iter()
                .map(|p| Pose {
                    feet: p.feet + p.speed * dt,
                    ..*p
                })
                .collect();
        };
        let t = (*cursor - *a as f64) as f32 / (b - a) as f32;
        earlier
            .iter()
            .map(|p| {
                let Some(q) = later.iter().find(|q| q.id == p.id && q.alive == p.alive) else {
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
                    ..*p
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_corrections_are_continuous_but_respawns_snap() {
        let mut view = View::default();
        view.step(Vec3::ZERO, Vec3::X * 0.1, false);
        assert_eq!(view.eye(Vec3::X * 0.1, 0.), Vec3::ZERO);
        assert!(view.eye(Vec3::X * 0.1, 1.).x < 0.03);
        view.step(Vec3::ZERO, Vec3::X, true);
        assert_eq!(view.eye(Vec3::X, 0.), Vec3::X);
    }

    #[test]
    fn remote_motion_interpolates_bursts_and_freezes_after_two_missing_ticks() {
        let mut buffer = Playback::default();
        for tick in 1..=6 {
            buffer.push(
                tick,
                vec![Pose {
                    id: 1,
                    alive: true,
                    feet: Vec3::X * tick as f32 * DT,
                    speed: Vec3::X,
                    stride: 0.,
                    height: 1.75,
                    lean: 0.,
                    yaw: 0.,
                }],
            );
        }
        assert_eq!(buffer.sample(DT * 0.5)[0].feet.x, 3.5 * DT);
        assert_eq!(buffer.sample(2.)[0].feet.x, 8. * DT);
        assert_eq!(buffer.sample(2.)[0].feet.x, 8. * DT);
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a running range at RANGE_TEST_ADDR"]
fn measure_walk() {
    use crate::{
        net::{Client, Input},
        sim::{Player, Range},
    };
    use std::time::{Duration, Instant};
    let ms = std::env::var("RANGE_TEST_LATENCY")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .unwrap();
    let mut link = Client::with_latency(&std::env::var("RANGE_TEST_ADDR").unwrap(), ms).unwrap();
    let mut player = Player::default();
    let mut map = Range::layout();
    let mut view = View::default();
    let mut last = Vec3::ZERO;
    let mut errors = Vec::new();
    let mut corrections = Vec::new();
    let start = Instant::now();
    let mut shots = vec![];
    for tick in 0..832 {
        let target = start + Duration::from_secs_f32(tick as f32 * DT);
        std::thread::sleep(target.saturating_duration_since(Instant::now()));
        let movement = match tick / 128 {
            0 => Vec2::ZERO,
            1 | 5 => Vec2::NEG_Y,
            2 | 6 => Vec2::Y,
            3 => Vec2::X,
            _ => Vec2::NEG_X,
        };
        let before = player.eye();
        let events = link
            .update(
                Input {
                    movement,
                    fire: std::env::var_os("RANGE_TEST_FIRE").is_some() && tick % 48 == 32,
                    calibration: true,
                    ..default()
                },
                &mut player,
                &mut map,
            )
            .unwrap();
        for event in events {
            if event.shooter == link.id {
                shots.push((tick + 1 - event.seq) as f32 * DT * 1000.);
            }
        }
        view.step(before, link.shift, false);
        for f in [0., 0.5] {
            let eye = view.eye(player.eye(), f);
            if tick >= 128 && tick % 128 >= 32 {
                errors.push(
                    ((eye - last) - vec3(movement.x, 0., movement.y) * 3.8 * DT / 2.).length()
                        * 1000.,
                );
                corrections.push(link.correction * 1000.);
            }
            last = eye;
        }
    }
    println!("Shot confirmations (ms): {shots:?}");
    println!("UDP active: {}", link.udp());
    for (name, mut samples) in [
        ("frame travel error", errors),
        ("reconciliation", corrections),
    ] {
        samples.sort_by(f32::total_cmp);
        let n = samples.len();
        println!(
            "{name} n={n} median={:.3} p95={:.3} p99={:.3} max={:.3} mm",
            samples[n / 2],
            samples[n * 95 / 100],
            samples[n * 99 / 100],
            samples[n - 1]
        );
    }
}
