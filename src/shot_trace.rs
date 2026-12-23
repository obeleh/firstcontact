//! Why a shot hit or missed (#163).
//!
//! When a bullet lands, the server explains it against the soldiers as that
//! bullet met them, using the same rewound poses ([`crate::rewind`]) and the
//! same damage volumes it hit-tested. A trace names the nearest soldier to
//! the bullet's path, how far the path passed from their damage volumes,
//! and the surface that stopped it when cover took a bullet that would have
//! struck. It is sent only to its shooter, and only to an authorized admin,
//! whose inspect view (F) draws it next to the hitboxes of #153.
use crate::net::Pose;
use crate::rewind;
use crate::sim::Shot;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// The furthest a path can pass from a soldier and still be that soldier's
/// near miss, in metres.
pub const NEAR: f32 = 2.;
/// How far past its stopping point a blocked bullet's path is followed to
/// find what it would have struck.
const BEYOND: f32 = 250.;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Verdict {
    /// The bullet struck the target.
    Hit,
    /// The bullet struck a spawn-protected target and did no harm.
    Immune,
    /// The path runs through the target, but the surface in the shot's `hit`
    /// stopped the bullet first.
    Blocked,
    /// The path passed this many metres from the target's damage volumes.
    Missed(f32),
    /// No soldier was within [`NEAR`] of the path.
    Clear,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct ShotTrace {
    /// The landed shot's event id, as its impact and the HUD show it.
    pub id: u64,
    /// The shooter's input sequence number of the trigger pull.
    pub seq: u64,
    /// Server tick of the trigger pull.
    pub fired: u64,
    /// Server tick the bullet landed on.
    pub landed: u64,
    /// Ticks the bullet rewound the soldiers by (#162).
    pub rewind: f32,
    /// The landed shot: rays, impact, cover and strike.
    pub shot: Shot,
    /// The target, as the bullet met them.
    pub target: Option<Pose>,
    /// The closest points of the path and of the target's damage volumes.
    pub closest: Option<(Vec3, Vec3)>,
    pub verdict: Verdict,
}

impl ShotTrace {
    /// The server tick of the poses the bullet met.
    pub fn met_tick(&self) -> f64 {
        self.landed as f64 - f64::from(self.rewind)
    }

    /// One line for the inspect view. `name` gives a soldier's name by id.
    pub fn summary<'a>(&self, name: impl Fn(u64) -> Option<&'a str>) -> String {
        let target = self.target.map_or_else(
            || "nobody".to_owned(),
            |t| name(t.id).map_or_else(|| format!("#{}", t.id), str::to_owned),
        );
        let surface = self.shot.hit.map_or("nothing", |h| h.name);
        let verdict = match self.verdict {
            Verdict::Hit => {
                let region = self.shot.strike.map_or("?", |s| s.region.label());
                format!("hit {target}: {region}")
            }
            Verdict::Immune => format!("hit {target}, spawn protected"),
            Verdict::Blocked => format!("{surface} blocked a shot at {target}"),
            Verdict::Missed(gap) => format!("missed {target} by {gap:.2} m"),
            Verdict::Clear => format!("no one within {NEAR:.0} m; landed on {surface}"),
        };
        format!(
            "Server trace #{} (input {}): fired tick {}, poses of tick {:.1} (rewind {:.0} ms): {verdict}",
            self.id,
            self.seq,
            self.fired,
            self.met_tick(),
            rewind::millis(self.rewind),
        )
    }
}

/// Explains a landed `shot` against `soldiers` as the bullet met them.
/// `victim` is the soldier the server says it struck, if any.
pub fn explain(
    shot: &Shot,
    victim: Option<u64>,
    soldiers: impl Iterator<Item = (u64, Pose)>,
) -> (Option<Pose>, Option<(Vec3, Vec3)>, Verdict) {
    let start = shot.muzzle;
    let reach = start.distance(shot.end);
    let dir = (shot.end - start).normalize_or_zero();
    // Follow a stopped bullet on, to see what it would have struck.
    let far = start + dir * reach.max(BEYOND);
    let stop = shot.hit.map(|h| start.distance(h.point));
    let mut best: Option<(f32, f32, Pose, (Vec3, Vec3))> = None;
    // The victim may have died of this very bullet.
    for (id, pose) in soldiers.filter(|(id, p)| p.alive || Some(*id) == victim) {
        let Some((gap, along, points)) = approach(start, far, &pose) else {
            continue;
        };
        if Some(id) == victim {
            let verdict = if shot.strike.is_some_and(|s| s.immune()) {
                Verdict::Immune
            } else {
                Verdict::Hit
            };
            return (Some(pose), Some((shot.end, points.1)), verdict);
        }
        if gap <= NEAR && best.as_ref().is_none_or(|b| gap < b.0) {
            best = Some((gap, along, pose, points));
        }
    }
    let Some((gap, along, pose, points)) = best else {
        return (None, None, Verdict::Clear);
    };
    let verdict = match stop {
        Some(stop) if gap <= 0. && stop < along => Verdict::Blocked,
        _ => Verdict::Missed(gap.max(0.)),
    };
    (Some(pose), Some(points), verdict)
}

/// How far the segment `a`–`b` passes from the soldier's damage volumes, how
/// far along it that is, and the closest points. Negative inside a volume.
fn approach(a: Vec3, b: Vec3, pose: &Pose) -> Option<(f32, f32, (Vec3, Vec3))> {
    let mut best: Option<(f32, f32, (Vec3, Vec3))> = None;
    rewind::body(pose).visit_volumes(|v| {
        let (p, q) = closest(a, b, v.a, v.b);
        let gap = p.distance(q) - v.radius;
        if best.as_ref().is_none_or(|b| gap < b.0) {
            best = Some((gap, a.distance(p), (p, q)));
        }
    });
    best
}

/// The closest points of segments `p0`–`p1` and `q0`–`q1`.
fn closest(p0: Vec3, p1: Vec3, q0: Vec3, q1: Vec3) -> (Vec3, Vec3) {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    if a <= f32::EPSILON && e <= f32::EPSILON {
        return (p0, q0);
    }
    let (s, t) = if a <= f32::EPSILON {
        (0., (f / e).clamp(0., 1.))
    } else {
        let c = d1.dot(r);
        if e <= f32::EPSILON {
            ((-c / a).clamp(0., 1.), 0.)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > f32::EPSILON {
                ((b * f - c * e) / denom).clamp(0., 1.)
            } else {
                0.
            };
            let mut t = (b * s + f) / e;
            if t < 0. {
                t = 0.;
                s = (-c / a).clamp(0., 1.);
            } else if t > 1. {
                t = 1.;
                s = ((b - c) / a).clamp(0., 1.);
            }
            (s, t)
        }
    };
    (p0 + d1 * s, q0 + d2 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury::{self, Health};
    use crate::sim::{Player, Range};

    const TARGET: u64 = 7;
    const EYE: Vec3 = Vec3::new(0., 1.6, 0.);

    fn standing(x: f32) -> Pose {
        Pose::of(
            TARGET,
            &Player {
                feet: vec3(x, 0., -20.),
                ..default()
            },
        )
    }

    /// Fires from the eye at `aim` the way the server does, at a soldier
    /// standing at `pose`, and explains the landed shot.
    fn fire(
        map: &mut Range,
        aim: Vec3,
        pose: Pose,
    ) -> (Shot, (Option<Pose>, Option<(Vec3, Vec3)>, Verdict)) {
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, (aim - EYE).normalize());
        let shot = map.shoot(EYE, rot, vec3(0.05, -0.08, -0.4));
        let mut flight = injury::launch(map, shot, std::iter::once(rewind::body(&pose)));
        let mut health = Health::default();
        let victim = loop {
            let body = std::iter::once((TARGET, rewind::body(&pose), &mut health));
            if let Some(victim) = injury::fly(map, &mut flight, body, 1. / 64.) {
                break victim;
            }
        };
        let shot = flight.shot;
        (
            shot,
            explain(&shot, victim, std::iter::once((TARGET, pose))),
        )
    }

    #[test]
    fn a_hit_names_the_target_and_its_impact() {
        let mut map = Range::default();
        let pose = standing(0.);
        let (shot, (target, closest, verdict)) = fire(&mut map, vec3(0., 1.3, -20.), pose);
        assert_eq!(verdict, Verdict::Hit);
        assert_eq!(target.unwrap().id, TARGET);
        assert!(shot.strike.is_some());
        assert_eq!(closest.unwrap().0, shot.end);
    }

    #[test]
    fn a_near_miss_measures_the_gap_to_the_nearest_volume() {
        let mut map = Range::default();
        let pose = standing(0.);
        // Aim a hand's width past the shoulder.
        let (shot, (target, closest, verdict)) = fire(&mut map, vec3(0.45, 1.45, -20.), pose);
        assert!(shot.strike.is_none());
        let Verdict::Missed(gap) = verdict else {
            panic!("{verdict:?}");
        };
        assert!(gap > 0. && gap < 0.4, "{gap}");
        assert_eq!(target.unwrap().id, TARGET);
        let (on_path, on_body) = closest.unwrap();
        assert!(on_path.z < -15. && on_body.z < -19., "{on_path} {on_body}");
    }

    #[test]
    fn an_obstructed_shot_names_the_cover_that_stopped_it() {
        let pose = standing(0.);
        let low = vec3(0., 0.95, -20.);
        // In the open, the low aim strikes.
        let (_, (_, _, verdict)) = fire(&mut Range::default(), low, pose);
        assert_eq!(verdict, Verdict::Hit);
        let mut map = Range::default();
        map.block("wall", vec3(0., 0.7, -10.), vec3(2., 1.4, 0.3), 0);
        let (shot, (target, _, verdict)) = fire(&mut map, low, pose);
        assert_eq!(verdict, Verdict::Blocked);
        assert_eq!(target.unwrap().id, TARGET);
        assert_eq!(shot.hit.unwrap().name, "wall");
        // Over the wall it is a hit again.
        let (_, (_, _, verdict)) = fire(&mut map, vec3(0., 1.65, -20.), pose);
        assert_eq!(verdict, Verdict::Hit);
    }

    #[test]
    fn a_shot_far_from_everyone_is_clear() {
        let mut map = Range::default();
        let (_, (target, closest, verdict)) = fire(&mut map, vec3(0., 1.3, -20.), standing(6.));
        assert_eq!(verdict, Verdict::Clear);
        assert!(target.is_none() && closest.is_none());
    }

    #[test]
    fn closest_points_of_crossing_and_parallel_segments() {
        let (p, q) = closest(
            Vec3::ZERO,
            Vec3::X * 2.,
            vec3(1., 1., -1.),
            vec3(1., 1., 1.),
        );
        assert!(p.distance(Vec3::X) < 1e-5 && q.distance(vec3(1., 1., 0.)) < 1e-5);
        let (p, q) = closest(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Y + Vec3::X);
        assert!((p.distance(q) - 1.).abs() < 1e-5);
    }
}
