//! Reference motion measured from Microsoft Rocketbox clips (MIT; the
//! notice is `tests/fixtures/rocketbox/LICENSE-ROCKETBOX.md`).
//! `scripts/export-rocketbox-reference.py` writes two fixtures there:
//! [`Curves`], the turn, walk and idle measurements the procedural motion is
//! fitted to, and [`Trajectories`], the joint paths `FC_PARADE_REFERENCE`
//! draws as a stick figure beside the paraded soldiers.
//!
//! Both are in the game's frame: metres, degrees and seconds, Y up, the
//! figure facing -Z at the start of the clip with its left at -X, and yaw
//! positive to the left, as `Player::yaw`. The files are read from the
//! source tree, so only development builds find them.
use bevy::math::Vec3;
use serde::Deserialize;
use std::path::PathBuf;

/// Where the fixtures live: the source tree this was built from, or the
/// working directory's `tests/fixtures/rocketbox`.
fn fixture(name: &str) -> PathBuf {
    let built = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/rocketbox");
    let dir = if built.is_dir() {
        built
    } else {
        PathBuf::from("tests/fixtures/rocketbox")
    };
    dir.join(name)
}

fn load<T: serde::de::DeserializeOwned>(name: &str) -> Result<T, String> {
    let path = fixture(name);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Foot {
    Left,
    Right,
}

/// The measured curves and events, per clip.
#[derive(Debug, Deserialize)]
pub struct Curves {
    /// Samples a second of the turn and walk curves.
    pub fps: f32,
    pub turns: Vec<Turn>,
    pub walks: Vec<Walk>,
    pub idles: Vec<Idle>,
}

impl Curves {
    pub fn load() -> Result<Self, String> {
        load("curves.json")
    }

    pub fn turn(&self, clip: &str) -> Option<&Turn> {
        self.turns.iter().find(|t| t.clip == clip)
    }
}

/// A turn on the spot (`m_turn_{left,right}_{60,90,180}`).
#[derive(Debug, Deserialize)]
pub struct Turn {
    pub clip: String,
    /// How far the hips turn, positive to the left.
    pub angle_deg: f32,
    pub duration_s: f32,
    pub steps: Vec<Step>,
    /// When each segment has turned half of its total.
    pub t50_s: Halfway,
    /// The head's largest yaw ahead of the pelvis.
    pub peak_head_lead_deg: f32,
    pub curves: TurnCurves,
}

/// One foot's swing: it moves or turns, from lift-off to landing.
#[derive(Debug, Deserialize)]
pub struct Step {
    pub foot: Foot,
    pub start_s: f32,
    pub end_s: f32,
    /// Highest point above where the swing started.
    pub ankle_lift_m: f32,
    pub ball_lift_m: f32,
    pub travel_m: f32,
    pub yaw_deg: f32,
    /// How far the pelvis moves toward the other (support) ankle in the swing.
    pub pelvis_shift_m: f32,
    /// How far the pelvis drops below where it was at lift-off.
    pub pelvis_dip_m: f32,
}

#[derive(Debug, Deserialize)]
pub struct Halfway {
    pub head: f32,
    pub chest: f32,
    pub pelvis: f32,
    pub left_foot: f32,
    pub right_foot: f32,
}

/// Per-frame curves at [`Curves::fps`], from the clip's first frame.
#[derive(Debug, Deserialize)]
pub struct TurnCurves {
    pub pelvis_yaw_deg: Vec<f32>,
    pub chest_yaw_deg: Vec<f32>,
    pub head_yaw_deg: Vec<f32>,
    pub left_foot_yaw_deg: Vec<f32>,
    pub right_foot_yaw_deg: Vec<f32>,
    /// Ankle height above its lowest in the clip.
    pub left_ankle_lift_m: Vec<f32>,
    pub right_ankle_lift_m: Vec<f32>,
    /// Pelvis position relative to the first frame.
    pub pelvis_height_m: Vec<f32>,
    pub pelvis_x_m: Vec<f32>,
    pub pelvis_z_m: Vec<f32>,
}

/// One walk cycle (`m_walk_neutral*`).
#[derive(Debug, Deserialize)]
pub struct Walk {
    pub clip: String,
    pub duration_s: f32,
    pub speed_m_s: f32,
    pub pelvis_roll_range_deg: f32,
    /// The clips' root motion stripped most of the sideways sway.
    pub pelvis_shift_range_m: f32,
    pub pelvis_bob_m: f32,
    pub curves: WalkCurves,
}

#[derive(Debug, Deserialize)]
pub struct WalkCurves {
    /// Positive while the left hip is higher.
    pub pelvis_roll_deg: Vec<f32>,
    /// Off the line of travel, positive to the left.
    pub pelvis_shift_m: Vec<f32>,
    pub pelvis_height_m: Vec<f32>,
    pub left_ankle_lift_m: Vec<f32>,
    pub right_ankle_lift_m: Vec<f32>,
}

/// A standing idle (`m_idle_neutral_01` to `_09`).
#[derive(Debug, Deserialize)]
pub struct Idle {
    pub clip: String,
    /// calm, scanning, fidget or restless.
    pub class: String,
    pub duration_s: f32,
    pub weight_shift_range_m: f32,
    pub head_yaw_range_deg: f32,
    pub pelvis_yaw_range_deg: f32,
    pub glances: Vec<Glance>,
    /// Samples a second of [`Idle::curves`].
    pub curves_fps: f32,
    pub curves: IdleCurves,
}

/// A look: the head holds, then turns this far.
#[derive(Debug, Deserialize)]
pub struct Glance {
    pub start_s: f32,
    pub duration_s: f32,
    pub yaw_deg: f32,
    pub peak_deg_s: f32,
}

#[derive(Debug, Deserialize)]
pub struct IdleCurves {
    /// Sideways from the first frame, positive to the left.
    pub pelvis_shift_m: Vec<f32>,
    pub pelvis_height_m: Vec<f32>,
    pub pelvis_yaw_deg: Vec<f32>,
    pub head_yaw_deg: Vec<f32>,
}

/// Joint paths of a few clips, for a stick-figure ghost.
#[derive(Debug, Deserialize)]
pub struct Trajectories {
    pub joints: Vec<String>,
    /// Pairs of indices into [`Trajectories::joints`].
    pub bones: Vec<[usize; 2]>,
    pub clips: Vec<Path>,
}

impl Trajectories {
    pub fn load() -> Result<Self, String> {
        load("trajectories.json")
    }

    pub fn clip(&self, name: &str) -> Option<&Path> {
        self.clips.iter().find(|c| c.clip == name)
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j == name)
    }
}

/// One clip: every frame lists each joint's x, y and z in millimetres.
#[derive(Debug, Deserialize)]
pub struct Path {
    pub clip: String,
    pub fps: f32,
    pub frames: Vec<Vec<i32>>,
}

impl Path {
    pub fn duration(&self) -> f32 {
        self.frames.len().saturating_sub(1) as f32 / self.fps
    }

    fn frame(&self, i: usize) -> impl Iterator<Item = Vec3> + '_ {
        self.frames[i]
            .chunks_exact(3)
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * 0.001)
    }

    /// Every joint at `seconds` into the clip, held at either end.
    pub fn pose(&self, seconds: f32) -> Vec<Vec3> {
        let last = self.frames.len().saturating_sub(1);
        let at = (seconds * self.fps).clamp(0., last as f32);
        let i = (at.floor() as usize).min(last);
        let j = (i + 1).min(last);
        let s = at - i as f32;
        self.frame(i)
            .zip(self.frame(j))
            .map(|(a, b)| a.lerp(b, s))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rocketbox_turns_walks_and_idles_load_in_the_games_frame() {
        let curves = Curves::load().unwrap();
        assert_eq!(curves.fps, 30.);
        for (clip, angle) in [
            ("m_turn_left_60", 60.),
            ("m_turn_right_60", -60.),
            ("m_turn_left_90", 90.),
            ("m_turn_right_90", -90.),
            ("m_turn_left_180", 180.),
            ("m_turn_right_180", -180.),
        ] {
            let turn = curves.turn(clip).unwrap();
            let c = &turn.curves;
            // Left turns are positive, as `Player::yaw`, and the curves
            // cover the clip frame by frame.
            assert!(
                (turn.angle_deg - angle).abs() < 1.,
                "{clip}: {}",
                turn.angle_deg
            );
            assert!((c.pelvis_yaw_deg.last().unwrap() - angle).abs() < 1.);
            let frames = (turn.duration_s * curves.fps).round() as usize + 1;
            for curve in [
                &c.pelvis_yaw_deg,
                &c.chest_yaw_deg,
                &c.head_yaw_deg,
                &c.left_foot_yaw_deg,
                &c.right_foot_yaw_deg,
                &c.left_ankle_lift_m,
                &c.right_ankle_lift_m,
                &c.pelvis_height_m,
                &c.pelvis_x_m,
                &c.pelvis_z_m,
            ] {
                assert_eq!(curve.len(), frames, "{clip}");
            }
            // The inside foot steps first, and every step turns the way
            // the body does, inside the clip, lifting a few centimetres.
            let inside = if angle > 0. { Foot::Left } else { Foot::Right };
            assert!(turn.steps.len() >= 2, "{clip}");
            assert_eq!(turn.steps[0].foot, inside, "{clip}");
            for step in &turn.steps {
                assert!(step.yaw_deg * angle > 0., "{clip}: {step:?}");
                assert!(0. <= step.start_s && step.start_s < step.end_s, "{clip}");
                assert!(step.end_s <= turn.duration_s + 1e-3, "{clip}");
                assert!((0. ..0.1).contains(&step.ankle_lift_m), "{clip}: {step:?}");
            }
        }
        assert_eq!(curves.walks.len(), 3);
        for walk in &curves.walks {
            assert!((1. ..1.5).contains(&walk.speed_m_s), "{}", walk.clip);
            assert!(
                (4. ..9.).contains(&walk.pelvis_roll_range_deg),
                "{}",
                walk.clip
            );
        }
        assert_eq!(curves.idles.len(), 9);
        for idle in &curves.idles {
            assert!(!idle.glances.is_empty(), "{}", idle.clip);
            for g in &idle.glances {
                assert!(
                    g.start_s + g.duration_s <= idle.duration_s + 0.1,
                    "{}",
                    idle.clip
                );
            }
        }
    }

    #[test]
    fn the_reference_ghost_is_a_rigid_skeleton_standing_on_the_ground_facing_ahead() {
        let paths = Trajectories::load().unwrap();
        let n = paths.joints.len();
        assert!(paths.bones.iter().all(|&[a, b]| a < n && b < n && a != b));
        let j = |name| paths.joint(name).unwrap();
        for path in &paths.clips {
            assert!(
                path.frames.iter().all(|f| f.len() == 3 * n),
                "{}",
                path.clip
            );
            let start = path.pose(0.);
            // It faces -Z with its left at -X, feet on the ground.
            assert!(
                start[j("nose")].z < start[j("head")].z - 0.05,
                "{}",
                path.clip
            );
            assert!(
                start[j("left_hip")].x < start[j("right_hip")].x,
                "{}",
                path.clip
            );
            let lowest = (0..path.frames.len())
                .map(|i| path.pose(i as f32 / path.fps))
                .flat_map(|pose| [pose[j("left_toe")].y, pose[j("right_toe")].y])
                .fold(f32::MAX, f32::min);
            assert!(lowest.abs() < 0.01, "{}: {lowest}", path.clip);
            assert!(
                (0.85..0.95).contains(&start[j("pelvis")].y),
                "{}",
                path.clip
            );
            // Bones keep their length through the clip (a centimetre for
            // the millimetre rounding and the biped's stretchy spine).
            for &[a, b] in &paths.bones {
                let length = |pose: &[Vec3]| pose[a].distance(pose[b]);
                let first = length(&start);
                for i in 0..path.frames.len() {
                    let pose = path.pose(i as f32 / path.fps);
                    assert!(
                        (length(&pose) - first).abs() < 0.01,
                        "{} {}-{} frame {i}",
                        path.clip,
                        paths.joints[a],
                        paths.joints[b]
                    );
                }
            }
        }
        // Between frames the pose blends, and it holds past either end.
        let turn = paths.clip("m_turn_left_90").unwrap();
        let (a, b) = (turn.pose(1. / turn.fps), turn.pose(2. / turn.fps));
        let mid = turn.pose(1.5 / turn.fps);
        assert!(mid[j("pelvis")].distance(a[j("pelvis")].lerp(b[j("pelvis")], 0.5)) < 1e-5);
        assert_eq!(turn.pose(-1.), turn.pose(0.));
        assert_eq!(turn.pose(99.), turn.pose(turn.duration()));
    }
}
