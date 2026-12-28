//! Shared minimap observations. A blip carries no target identity or height.
use crate::sim::Range;
use bevy::prelude::*;
use std::collections::HashMap;
pub const BLIPS: usize = 16;
#[derive(Clone, Copy, Debug)]
pub struct Blip {
    pub at: Vec2,
    pub alpha: f32,
    pub exact: bool,
}
/// A spotted enemy stays marked where they were last seen for `HOLD`
/// seconds after sight breaks, then fades out over `FADE`.
const HOLD: f32 = 5.;
const FADE: f32 = 3.;
/// A heard enemy's blip fades out over this many seconds.
const ECHO: f32 = 2.;
const WALK: (f32, f32) = (0.5, 10.);
const SPRINT: (f32, f32) = (5., 20.);
const SHOT_RANGE: f32 = 50.;
/// Heard blips sit up to this share of the hearing range off the enemy.
pub const VAGUE: f32 = 0.25;
pub const SCAN: f32 = 0.1;
#[derive(Default)]
pub struct Track {
    seen: Option<(f32, Vec2)>,
    heard: Option<(f32, Vec2)>,
    shots: Option<u32>,
}

pub struct Enemy {
    pub id: u64,
    pub feet: Vec3,
    pub speed: f32,
    pub alive: bool,
    pub shots: Option<u32>,
}

/// A stable offset for a heard enemy that changes every two seconds, so
/// the blip shows roughly where they are without tracking them exactly.
fn vague(id: u64, now: f32, range: f32) -> Vec2 {
    let mut h = id ^ ((now / 2.) as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h = (h ^ (h >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 29;
    let angle = (h & 0xffff) as f32 / 65536. * std::f32::consts::TAU;
    let reach = ((h >> 16) & 0xffff) as f32 / 65536.;
    Vec2::from_angle(angle) * reach * range * VAGUE
}

/// Update every track from one look at the enemies. `listeners` are
/// the feet of you and your living teammates.
pub fn observe(
    tracks: &mut HashMap<u64, Track>,
    now: f32,
    listeners: &[Vec3],
    enemies: &[Enemy],
    mut sees: impl FnMut(&Enemy) -> bool,
) {
    tracks.retain(|id, _| enemies.iter().any(|e| e.id == *id));
    for enemy in enemies {
        let track = tracks.entry(enemy.id).or_default();
        let fired = enemy
            .shots
            .is_some_and(|n| track.shots.is_some_and(|m| m != n));
        if enemy.shots.is_some() {
            track.shots = enemy.shots;
        }
        if !enemy.alive {
            (track.seen, track.heard) = (None, None);
            continue;
        }
        if sees(enemy) {
            track.seen = Some((now, enemy.feet.xz()));
        }
        let range = if fired {
            SHOT_RANGE
        } else if enemy.speed > SPRINT.0 {
            SPRINT.1
        } else if enemy.speed > WALK.0 {
            WALK.1
        } else {
            0.
        };
        let near = listeners
            .iter()
            .any(|l| l.xz().distance(enemy.feet.xz()) <= range);
        if near {
            let at = enemy.feet.xz() + vague(enemy.id, now, range);
            track.heard = Some((now, at));
        }
    }
}

pub fn marks(tracks: &HashMap<u64, Track>, now: f32) -> Vec<Blip> {
    let mut marks: Vec<Blip> = tracks
        .values()
        .filter_map(|track| {
            if let Some((at, spot)) = track.seen.filter(|(at, _)| now - at < HOLD + FADE) {
                let alpha = 1. - ((now - at - HOLD) / FADE).clamp(0., 1.);
                return Some(Blip {
                    at: spot,
                    alpha,
                    exact: true,
                });
            }
            let (at, spot) = track.heard.filter(|(at, _)| now - at < ECHO)?;
            Some(Blip {
                at: spot,
                alpha: 0.6 * (1. - (now - at) / ECHO),
                exact: false,
            })
        })
        .collect();
    marks.sort_by(|a, b| b.alpha.total_cmp(&a.alpha));
    marks.truncate(BLIPS);
    marks
}
/// Whether anyone at `eyes` has a clear sightline to the enemy's torso.
pub fn spotted(map: &Range, eyes: &[Vec3], enemy: &Enemy, height: f32) -> bool {
    let targets = [0.55, 0.9].map(|share| enemy.feet + Vec3::Y * height * share);
    eyes.iter().any(|&eye| {
        targets.iter().any(|&to| {
            let (dir, dist) = (to - eye).normalize_and_length();
            dist < 1e-3
                || (map.ray(eye, dir, dist * 0.995).is_none()
                    && !map.sight_blocked_by_camo_net(eye, to))
        })
    })
}
