//! What a soldier can see: one model for bots and for the minimap (#125).
//! An observer spots a target inside a 130° view cone, along a sightline
//! that solids, camouflage nets, smoke, foliage and fog can break. Spotting
//! takes time. A target that looks big and sits near the centre of view is
//! spotted almost at once. A small one at the edge of view takes longer.
use crate::bot::Visibility;
use crate::net::Pose;
use crate::sim::{self, Player, Range, STAND_HEIGHT, Smoke};
use crate::weather::Environment;
use bevy::math::{Quat, Vec3};

/// Cosine of half the view cone: 65° each side of the view direction.
pub const VIEW_CONE: f32 = 0.42;
/// How fast an average soldier spots: a skill-3 bot's. Players use it.
pub const AVERAGE_EYE: f32 = 1.0;
/// Seconds the edge of view adds on top of the size term, so a big, close
/// target is not spotted out of the corner of the eye at once.
const EDGE_SECS: f32 = 0.25;
/// Share of full spotting lost per second once the target is out of view.
const FADE_PER_SEC: f32 = 0.5;

/// Where someone looking along `yaw` and `pitch` faces.
pub fn forward(yaw: f32, pitch: f32) -> Vec3 {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) * Vec3::NEG_Z
}

/// What an observer can tell about a soldier from their silhouette.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub feet: Vec3,
    pub eye: Vec3,
    /// Visible height: about 1.75 m standing, 1.25 m kneeling, 0.68 m prone.
    pub height: f32,
    pub moving: bool,
    pub firing: bool,
}

impl Target {
    pub fn of(p: &Player) -> Self {
        Self {
            feet: p.feet,
            eye: p.eye(),
            height: p.height,
            moving: p.speed.length_squared() > 0.25,
            firing: p.flash > 0.,
        }
    }

    /// A soldier as a snapshot shows them, `firing` if their muzzle flashes.
    pub fn of_pose(p: &Pose, firing: bool) -> Self {
        Self {
            feet: p.feet,
            eye: pose_eye(p),
            height: p.height,
            moving: p.speed.length_squared() > 0.25,
            firing,
        }
    }
}

/// Where a soldier in a snapshot looks from, and the way they face.
pub fn look(p: &Pose) -> (Vec3, Vec3) {
    (pose_eye(p), forward(p.yaw, p.pitch))
}

fn pose_eye(p: &Pose) -> Vec3 {
    p.feet + Vec3::Y * p.height * 0.92
}

/// What lies between observer and target besides the map: smoke, and
/// fog that thins a silhouette with distance.
#[derive(Clone, Copy)]
pub struct Conditions<'a> {
    pub(crate) smoke: &'a [Smoke],
    pub(crate) visibility: Visibility,
}

impl Conditions<'_> {
    pub const CLEAR: Conditions<'static> = Conditions {
        smoke: &[],
        visibility: Visibility::CLEAR,
    };

    /// The fog on `map` in `environment`, and `smoke`.
    pub fn new<'a>(map: &Range, environment: Environment, smoke: &'a [Smoke]) -> Conditions<'a> {
        Conditions {
            smoke,
            visibility: Visibility::new(map, environment),
        }
    }
}

/// Seconds of steady looking an observer with spotting speed `scale`
/// needs to spot `target` from `eye`, facing `forward`. `None` when the
/// target is outside the view cone, past the fog, or hidden behind solids,
/// camouflage nets, smoke or foliage.
pub fn spot_secs(
    map: &Range,
    conditions: Conditions,
    eye: Vec3,
    forward: Vec3,
    target: &Target,
    scale: f32,
) -> Option<f32> {
    let toward = target.eye - eye;
    let dist = toward.length();
    let view_dot = forward.dot(toward.normalize_or_zero());
    if view_dot < VIEW_CONE {
        return None;
    }
    let fog_delay = conditions.visibility.delay(dist)?;
    let screen = screen(map, conditions.smoke, eye, target)?;
    Some(spot_time(dist, view_dot, target, scale) + 0.45 * screen + fog_delay)
}

/// Spotting time from apparent size and angle from the centre of view.
/// Apparent size is the square root of the visible area over distance.
/// Width does not change with stance, so a target `height` tall at `dist`
/// looks as big as a standing one `apparent` metres away.
fn spot_time(dist: f32, view_dot: f32, target: &Target, scale: f32) -> f32 {
    let apparent = dist * (STAND_HEIGHT / target.height.max(0.3)).sqrt();
    let size = if apparent <= 16. {
        0.04 * (apparent / 16.).powi(3)
    } else {
        0.04 + ((apparent - 16.) / 55.).powf(1.35) * 0.95
    };
    let view_dot = view_dot.clamp(VIEW_CONE, 1.);
    let off_centre = (1. - view_dot) / (1. - VIEW_CONE);
    let periphery = 1. + 1.35 * (1. - view_dot);
    let motion = if target.firing {
        0.40
    } else if target.moving {
        0.65
    } else {
        1.0
    };
    (size * periphery + EDGE_SECS * off_centre * off_centre) * motion * scale
}

/// How screened the least hidden part of `target` is from `from`, from 0
/// to 1. `None` when no body sample shows. A head over leaves still costs
/// some spotting time.
pub(crate) fn screen(map: &Range, smoke: &[Smoke], from: Vec3, target: &Target) -> Option<f32> {
    let torso_at = target.feet + Vec3::Y * target.height * 0.55;
    let mut best = 1_f32;
    let mut torso = 0.;
    sim::body_visible_through(
        map,
        smoke,
        from,
        target.feet,
        target.height,
        target.eye,
        |to| {
            let depth = map.5.foliage.depth(from, to);
            if to == torso_at {
                torso = depth;
            }
            best = best.min(depth);
            depth == 0.
        },
    );
    (best < 1.).then_some(best.max(torso * 0.5))
}

/// Adds `dt` seconds of looking at a target that takes `secs` to spot.
/// True once it is spotted.
pub fn build(progress: &mut f32, dt: f32, secs: f32) -> bool {
    *progress += if secs > 0. { dt / secs } else { 1. };
    *progress >= 1.
}

/// Lets spotting fade over `dt` seconds out of view. False once it is gone.
pub fn fade(progress: &mut f32, dt: f32) -> bool {
    *progress -= FADE_PER_SEC * dt;
    *progress > 0.
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::vec3;

    fn soldier(dist: f32, height: f32) -> Target {
        let feet = vec3(0., 0., -dist);
        Target {
            feet,
            eye: feet + Vec3::Y * (height - 0.12),
            height,
            moving: false,
            firing: false,
        }
    }

    #[test]
    fn small_targets_at_the_edge_of_view_take_longer_to_spot() {
        let map = Range::default();
        let eye = Vec3::Y * 1.63;
        let edge = Quat::from_rotation_y(62_f32.to_radians()) * Vec3::NEG_Z;
        let behind = Quat::from_rotation_y(70_f32.to_radians()) * Vec3::NEG_Z;
        let secs = |forward, target: &Target| {
            spot_secs(&map, Conditions::CLEAR, eye, forward, target, AVERAGE_EYE)
        };
        for dist in [5., 10., 30.] {
            let standing = soldier(dist, sim::STAND_HEIGHT);
            let prone = soldier(dist, sim::PRONE_HEIGHT);
            let centre = secs(Vec3::NEG_Z, &standing).unwrap();
            assert!(secs(Vec3::NEG_Z, &prone).unwrap() > centre, "{dist} m");
            assert!(secs(edge, &standing).unwrap() > centre + 0.2, "{dist} m");
            assert!(secs(edge, &prone).unwrap() > secs(edge, &standing).unwrap());
            assert_eq!(secs(behind, &standing), None, "{dist} m");
        }
        assert!(secs(Vec3::NEG_Z, &soldier(10., sim::STAND_HEIGHT)).unwrap() < sim::DT);
    }
}
