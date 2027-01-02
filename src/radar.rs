//! Shared minimap observations. A blip carries no target identity or height.
use crate::sighting::{self, AVERAGE_EYE, Conditions, Target};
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
/// A contact seen this recently stays seen while it stays in view.
const STILL_SEEN: f32 = 2.5 * SCAN;
#[derive(Default)]
pub struct Track {
    seen: Option<(f32, Vec2)>,
    heard: Option<(f32, Vec2)>,
    shots: Option<u32>,
    /// Progress towards spotting the enemy, from 0 to 1.
    spotting: f32,
    looked: Option<f32>,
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
/// the feet of you and your living teammates. `spot` gives the seconds the
/// best-placed of you needs to spot an enemy, `None` when nobody can see
/// them. Spotting builds and fades as a bot's does.
pub fn observe(
    tracks: &mut HashMap<u64, Track>,
    now: f32,
    listeners: &[Vec3],
    enemies: &[Enemy],
    mut spot: impl FnMut(&Enemy) -> Option<f32>,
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
        let dt = track
            .looked
            .map_or(SCAN, |at| (now - at).clamp(0., 4. * SCAN));
        track.looked = Some(now);
        if !enemy.alive {
            (track.seen, track.heard, track.spotting) = (None, None, 0.);
            continue;
        }
        let still_seen = track.seen.is_some_and(|(at, _)| now - at <= STILL_SEEN);
        match spot(enemy) {
            Some(_) if still_seen => track.seen = Some((now, enemy.feet.xz())),
            Some(secs) => {
                if sighting::build(&mut track.spotting, dt, secs) {
                    track.spotting = 0.;
                    track.seen = Some((now, enemy.feet.xz()));
                }
            }
            None => {
                if !sighting::fade(&mut track.spotting, dt) {
                    track.spotting = 0.;
                }
            }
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
/// The seconds the best-placed of `looks`, each an eye and the way it
/// faces, needs to spot `target`, with an average soldier's eyes. `None`
/// when none of them can see the target.
pub fn spot_secs(
    map: &Range,
    conditions: Conditions,
    looks: &[(Vec3, Vec3)],
    target: &Target,
) -> Option<f32> {
    looks
        .iter()
        .filter_map(|&(eye, forward)| {
            sighting::spot_secs(map, conditions, eye, forward, target, AVERAGE_EYE)
        })
        .min_by(f32::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{STAND_HEIGHT, Smoke};
    use bevy::math::vec3;

    fn standing(x: f32, z: f32) -> Target {
        let feet = vec3(x, 0., z);
        Target {
            feet,
            eye: feet + Vec3::Y * STAND_HEIGHT * 0.92,
            height: STAND_HEIGHT,
            moving: false,
            firing: false,
        }
    }

    #[test]
    fn the_map_sees_no_enemy_behind_a_wall_in_smoke_past_the_fog_or_behind_you() {
        let mut map = Range::default();
        map.block("wall", vec3(6., 2., -12.), vec3(6., 4., 0.4), 0);
        let ahead = [(Vec3::Y * 1.6, Vec3::NEG_Z)];
        let sees = |conditions, looks: &[(Vec3, Vec3)], target: &Target| {
            spot_secs(&map, conditions, looks, target).is_some()
        };
        let in_the_open = standing(0., -20.);
        assert!(sees(Conditions::CLEAR, &ahead, &in_the_open));
        assert!(
            !sees(Conditions::CLEAR, &ahead, &standing(10., -20.)),
            "behind the wall"
        );
        let behind = [(Vec3::Y * 1.6, Vec3::Z)];
        assert!(
            !sees(Conditions::CLEAR, &behind, &in_the_open),
            "behind you"
        );

        let mut cloud = Smoke::new(vec3(0., 0., -12.));
        cloud.settle(&map);
        cloud.age = 5.;
        let smoke = Conditions {
            smoke: std::slice::from_ref(&cloud),
            ..Conditions::CLEAR
        };
        assert!(!sees(smoke, &ahead, &in_the_open), "through the smoke");

        let fog = Conditions {
            visibility: crate::bot::Visibility::range_only(15.),
            ..Conditions::CLEAR
        };
        assert!(!sees(fog, &ahead, &in_the_open), "beyond the fog");
        assert!(sees(fog, &ahead, &standing(0., -10.)), "inside the fog");
    }

    #[test]
    fn an_enemy_reaches_the_map_only_once_spotted() {
        let mut tracks = HashMap::new();
        let foe = Enemy {
            id: 1,
            feet: Vec3::NEG_Z * 30.,
            speed: 0.,
            alive: true,
            shots: None,
        };
        let shown =
            |tracks: &HashMap<u64, Track>, now| !marks(tracks, now, EnemyMap::ON).is_empty();
        // Each scan counts for SCAN seconds of looking, the first included.
        for scan in 0..5 {
            let now = scan as f32 * SCAN;
            observe(&mut tracks, now, &[], std::slice::from_ref(&foe), |_| {
                Some(0.45)
            });
            assert_eq!(shown(&tracks, now), scan == 4, "scan {scan}");
        }
        observe(&mut tracks, 0.5, &[], std::slice::from_ref(&foe), |_| None);
        assert!(shown(&tracks, 0.5), "held where last seen");
    }
}
