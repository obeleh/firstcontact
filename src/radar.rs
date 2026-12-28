//! Shared minimap observations. A blip carries no target identity or height.
use crate::sim::Range;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
pub const BLIPS: usize = 16;
#[derive(Clone, Copy, Debug)]
pub struct Blip {
    pub at: Vec2,
    pub alpha: f32,
    pub exact: bool,
}
/// Which enemies the minimap shows. An admin sets it for everyone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnemyMap {
    /// Enemies seen, heard or picked up by a motion sensor.
    #[default]
    Default,
    /// Enemies seen or heard.
    SightAndNoise,
    /// Only enemies you or a teammate see.
    Sight,
    /// Only enemies your side's motion sensors pick up.
    Sensors,
    /// No enemies at all.
    Off,
}

impl EnemyMap {
    pub const ALL: [Self; 5] = [
        Self::Default,
        Self::SightAndNoise,
        Self::Sight,
        Self::Sensors,
        Self::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::SightAndNoise => "Line of Sight + Noise",
            Self::Sight => "Line of Sight",
            Self::Sensors => "Sensors only",
            Self::Off => "Off",
        }
    }

    /// The command word for this mode.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::SightAndNoise => "los+noise",
            Self::Sight => "los",
            Self::Sensors => "sensors",
            Self::Off => "off",
        }
    }

    /// Accepts the command word or the label, in any case.
    pub fn parse(word: &str) -> Option<Self> {
        let word = word.trim();
        Self::ALL.into_iter().find(|mode| {
            mode.slug().eq_ignore_ascii_case(word) || mode.label().eq_ignore_ascii_case(word)
        })
    }

    pub fn sight(self) -> bool {
        matches!(self, Self::Default | Self::SightAndNoise | Self::Sight)
    }

    pub fn noise(self) -> bool {
        matches!(self, Self::Default | Self::SightAndNoise)
    }

    pub fn sensors(self) -> bool {
        matches!(self, Self::Default | Self::Sensors)
    }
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

/// The blips `mode` allows from what was seen and heard. Sensor contacts
/// are kept apart from the tracks.
pub fn marks(tracks: &HashMap<u64, Track>, now: f32, mode: EnemyMap) -> Vec<Blip> {
    let mut marks: Vec<Blip> = tracks
        .values()
        .filter_map(|track| {
            if let Some((at, spot)) = track
                .seen
                .filter(|(at, _)| mode.sight() && now - at < HOLD + FADE)
            {
                let alpha = 1. - ((now - at - HOLD) / FADE).clamp(0., 1.);
                return Some(Blip {
                    at: spot,
                    alpha,
                    exact: true,
                });
            }
            let (at, spot) = track
                .heard
                .filter(|(at, _)| mode.noise() && now - at < ECHO)?;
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
