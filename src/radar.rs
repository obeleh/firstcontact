//! Shared minimap observations. A blip carries no target identity or height.
use crate::sim::{self, Range, Smoke};
use crate::weather::Environment;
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
/// A way the minimap learns where an enemy is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sense {
    /// You or a teammate see them.
    Sight,
    /// You or a teammate hear them.
    Noise,
    /// One of your side's motion sensors picks them up.
    Sensor,
}

impl Sense {
    pub const ALL: [Self; 3] = [Self::Sight, Self::Noise, Self::Sensor];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sight => "Line of Sight",
            Self::Noise => "Noise",
            Self::Sensor => "Sensor",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::Sight => "los",
            Self::Noise => "noise",
            Self::Sensor => "sensor",
        }
    }

    fn parse(word: &str) -> Option<Self> {
        match word {
            "los" | "sight" | "line of sight" => Some(Self::Sight),
            "noise" => Some(Self::Noise),
            "sensor" | "sensors" => Some(Self::Sensor),
            _ => None,
        }
    }
}

/// Which enemies the minimap shows. An admin sets it for everyone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnemyMap {
    sight: bool,
    noise: bool,
    sensor: bool,
}

impl Default for EnemyMap {
    fn default() -> Self {
        Self::ON
    }
}

impl EnemyMap {
    /// Enemies seen, heard or picked up by a motion sensor.
    pub const ON: Self = Self {
        sight: true,
        noise: true,
        sensor: true,
    };
    /// No enemies at all.
    pub const OFF: Self = Self {
        sight: false,
        noise: false,
        sensor: false,
    };

    pub fn has(self, sense: Sense) -> bool {
        match sense {
            Sense::Sight => self.sight,
            Sense::Noise => self.noise,
            Sense::Sensor => self.sensor,
        }
    }

    /// With `sense` switched to the other state.
    pub fn toggled(mut self, sense: Sense) -> Self {
        let on = match sense {
            Sense::Sight => &mut self.sight,
            Sense::Noise => &mut self.noise,
            Sense::Sensor => &mut self.sensor,
        };
        *on = !*on;
        self
    }

    /// What `/minimap` takes for this, such as `los+noise`.
    pub fn slug(self) -> String {
        match self {
            Self::ON => "all".into(),
            Self::OFF => "off".into(),
            _ => self.join("+", Sense::slug),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::OFF => "Off".into(),
            _ => self.join(" + ", Sense::label),
        }
    }

    fn join(self, between: &str, name: fn(Sense) -> &'static str) -> String {
        let on: Vec<_> = Sense::ALL
            .into_iter()
            .filter(|s| self.has(*s))
            .map(name)
            .collect();
        on.join(between)
    }

    /// Accepts the command words or the label, in any case, and the names
    /// the fixed modes had before each sense had its own switch.
    pub fn parse(words: &str) -> Option<Self> {
        let words = words.trim().to_ascii_lowercase();
        match words.as_str() {
            "all" | "on" | "default" => return Some(Self::ON),
            "off" | "none" => return Some(Self::OFF),
            _ => {}
        }
        let words = words.trim_end_matches("only");
        words.split('+').try_fold(Self::OFF, |map, word| {
            let sense = Sense::parse(word.trim())?;
            Some(if map.has(sense) {
                map
            } else {
                map.toggled(sense)
            })
        })
    }

    pub fn sight(self) -> bool {
        self.sight
    }

    pub fn noise(self) -> bool {
        self.noise
    }

    pub fn sensors(self) -> bool {
        self.sensor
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
/// What a look meets on its way to an enemy besides the map: smoke, and
/// fog that hides a silhouette beyond `range` metres.
#[derive(Clone, Copy)]
pub struct Sight<'a> {
    pub smoke: &'a [Smoke],
    pub range: f32,
}

impl Sight<'_> {
    pub const CLEAR: Sight<'static> = Sight {
        smoke: &[],
        range: f32::INFINITY,
    };

    /// Today's fog on `map`, as bots see it, and `smoke`.
    pub fn new<'a>(map: &Range, environment: Environment, smoke: &'a [Smoke]) -> Sight<'a> {
        Sight {
            smoke,
            range: crate::bot::Visibility::new(map, environment).range(),
        }
    }
}

/// Whether anyone at `eyes` can see the enemy: within the fog's range,
/// with no solid, camouflage net, smoke or foliage hiding every part of
/// them. Whole glass hides nothing. It is the sightline bots spot along.
pub fn spotted(map: &Range, sight: Sight, eyes: &[Vec3], enemy: &Enemy, height: f32) -> bool {
    let head = enemy.feet + Vec3::Y * height * 0.92;
    eyes.iter().any(|&eye| {
        eye.distance(head) < sight.range
            && sim::body_visible_through(map, sight.smoke, eye, enemy.feet, height, head, |to| {
                map.5.foliage.depth(eye, to) < 1.
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::vec3;

    #[test]
    fn the_map_sees_no_enemy_behind_a_wall_in_smoke_or_past_the_fog() {
        let mut map = Range::default();
        map.block("wall", vec3(6., 2., -12.), vec3(6., 4., 0.4), 0);
        let eyes = [Vec3::Y * 1.6];
        let at = |x: f32, z: f32| Enemy {
            id: 1,
            feet: vec3(x, 0., z),
            speed: 0.,
            alive: true,
            shots: None,
        };
        let sees = |sight: Sight, enemy: &Enemy| spotted(&map, sight, &eyes, enemy, 1.75);
        let in_the_open = at(0., -20.);
        assert!(sees(Sight::CLEAR, &in_the_open));
        assert!(!sees(Sight::CLEAR, &at(10., -20.)), "behind the wall");

        let mut cloud = Smoke::new(vec3(0., 0., -12.));
        cloud.settle(&map);
        cloud.age = 5.;
        let smoke = Sight {
            smoke: std::slice::from_ref(&cloud),
            range: f32::INFINITY,
        };
        assert!(!sees(smoke, &in_the_open), "through the smoke");

        let fog = Sight {
            smoke: &[],
            range: 15.,
        };
        assert!(!sees(fog, &in_the_open), "beyond the fog");
        assert!(sees(fog, &at(0., -10.)), "inside the fog");
    }
}
