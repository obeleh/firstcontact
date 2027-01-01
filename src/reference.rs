//! Reference motion measured from other people's animation: the curves the
//! procedural motion is fitted to and the joint paths `FC_PARADE_REFERENCE`
//! draws as a stick figure beside the paraded soldiers.
//!
//! The fixtures in `tests/fixtures/motion/` are not tied to one library.
//! Each lists its sources (name, licence, skeleton, units, frame rate) and
//! each clip names its source, its kind (`turn`, `walk`, `start`, `stop`,
//! `idle`) and the body it was measured on, so a value can be scaled to
//! another body. Clips carry
//! named scalars, events (`steps`, `glances`) and curves, in the game's
//! frame: metres, seconds and degrees (keys end in `_m`, `_s`, `_deg`), Y up,
//! the figure facing -Z at the start with its left at -X, and yaw positive to
//! the left, as `Player::yaw`. Joints use our names (`left_ankle`, `head`).
//! The files are read from the source tree, so only development builds find
//! them. Today's only source is Microsoft Rocketbox (MIT), exported by
//! `scripts/export-rocketbox-reference.py`.
use bevy::math::Vec3;
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

/// The fixture layout this loader reads.
pub const SCHEMA: u32 = 1;

fn load<T: serde::de::DeserializeOwned>(name: &str) -> Result<T, String> {
    // The source tree this was built from, else the working directory's.
    let built = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/motion");
    let dir = if built.is_dir() {
        built
    } else {
        PathBuf::from("tests/fixtures/motion")
    };
    let path = dir.join(name);
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(&path).map_err(|e| fail(&e))?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| fail(&e))?;
    match value.get("schema").and_then(serde_json::Value::as_u64) {
        Some(schema) if schema == u64::from(SCHEMA) => {}
        other => {
            return Err(fail(&format!(
                "schema {other:?}, this build reads {SCHEMA}"
            )));
        }
    }
    serde_json::from_value(value).map_err(|e| fail(&e))
}

/// Where a clip came from and on what terms.
#[derive(Debug, Deserialize)]
pub struct Source {
    pub name: String,
    pub title: String,
    pub licence: String,
    /// The licence notice, next to the fixtures.
    pub notice: String,
    pub url: String,
    pub skeleton: String,
    pub units: String,
    pub fps: f32,
}

/// The proportions a clip was measured on, standing.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Body {
    /// Ground to the top of the head.
    pub height_m: f32,
    /// Ground to the hip joints.
    pub leg_length_m: f32,
    pub hip_width_m: f32,
    pub shoulder_width_m: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

/// One foot's swing, from lift-off to landing.
#[derive(Debug, Deserialize)]
pub struct Step {
    pub side: Side,
    pub start_s: f32,
    pub end_s: f32,
    /// Highest point above where the swing started.
    pub ankle_lift_m: f32,
    pub ball_lift_m: f32,
    pub travel_m: f32,
    pub yaw_deg: f32,
    /// How far the pelvis moves toward the other (support) ankle.
    pub pelvis_shift_m: f32,
    /// How far the pelvis drops below where it was at lift-off.
    pub pelvis_dip_m: f32,
}

/// A look: the head turns this far, then holds.
#[derive(Debug, Deserialize)]
pub struct Glance {
    pub start_s: f32,
    pub duration_s: f32,
    pub yaw_deg: f32,
    pub peak_deg_s: f32,
}

/// One measured clip.
#[derive(Debug, Deserialize)]
pub struct Clip {
    pub source: String,
    pub clip: String,
    /// `turn`, `walk`, `start`, `stop` or `idle`.
    pub kind: String,
    /// A finer class within the kind, such as an idle's `calm` or `restless`.
    #[serde(default)]
    pub style: Option<String>,
    pub body: Body,
    pub duration_s: f32,
    /// Samples a second in [`Clip::curves`], from the clip's first frame.
    pub curve_fps: f32,
    pub scalars: BTreeMap<String, f32>,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default)]
    pub glances: Vec<Glance>,
    pub curves: BTreeMap<String, Vec<f32>>,
}

impl Clip {
    pub fn scalar(&self, key: &str) -> Option<f32> {
        self.scalars.get(key).copied()
    }

    pub fn curve(&self, key: &str) -> Option<&[f32]> {
        self.curves.get(key).map(Vec::as_slice)
    }

    /// A curve at `seconds`, blended between samples and held at the ends.
    pub fn sample(&self, key: &str, seconds: f32) -> Option<f32> {
        let curve = self.curve(key)?;
        let last = curve.len().checked_sub(1)?;
        let at = (seconds * self.curve_fps).clamp(0., last as f32);
        let i = (at as usize).min(last);
        let j = (i + 1).min(last);
        Some(curve[i] + (curve[j] - curve[i]) * (at - i as f32))
    }

    /// What lengths measured on this clip's body are worth on `body`, by
    /// leg length.
    pub fn scale_to(&self, body: &Body) -> f32 {
        body.leg_length_m / self.body.leg_length_m
    }
}

/// The measured clips, `reference.json`.
#[derive(Debug, Deserialize)]
pub struct Reference {
    pub sources: Vec<Source>,
    pub clips: Vec<Clip>,
}

impl Reference {
    pub fn load() -> Result<Self, String> {
        load("reference.json")
    }

    pub fn of_kind<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Clip> {
        self.clips.iter().filter(move |c| c.kind == kind)
    }

    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.clip == name)
    }
}

/// Joint paths for a stick-figure ghost, `paths.json`: positions in
/// millimetres, every joint's x, y and z per frame in joint order.
#[derive(Debug, Deserialize)]
pub struct Paths {
    pub sources: Vec<Source>,
    pub joints: Vec<String>,
    /// Pairs of indices into [`Paths::joints`].
    pub bones: Vec<[usize; 2]>,
    pub clips: Vec<Path>,
}

impl Paths {
    pub fn load() -> Result<Self, String> {
        load("paths.json")
    }

    pub fn clip(&self, name: &str) -> Option<&Path> {
        self.clips.iter().find(|c| c.clip == name)
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j == name)
    }
}

#[derive(Debug, Deserialize)]
pub struct Path {
    pub source: String,
    pub clip: String,
    pub body: Body,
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
        let i = (at as usize).min(last);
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
    fn reference_clips_name_a_licensed_source_and_cover_their_length() {
        let reference = Reference::load().unwrap();
        for clip in &reference.clips {
            let name = &clip.clip;
            let source = reference.sources.iter().find(|s| s.name == clip.source);
            assert!(source.is_some_and(|s| !s.licence.is_empty()), "{name}");
            let notice = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/motion")
                .join(&source.unwrap().notice);
            assert!(notice.is_file(), "{name}: {}", notice.display());
            assert!((1.5..2.1).contains(&clip.body.height_m), "{name}");
            assert!((0.7..1.1).contains(&clip.body.leg_length_m), "{name}");
            // The curves run to within a sample of the clip's end.
            assert!(!clip.curves.is_empty(), "{name}");
            for (key, curve) in &clip.curves {
                let covered = (curve.len() - 1) as f32 / clip.curve_fps;
                let gap = clip.duration_s - covered;
                assert!((-1e-3..1. / clip.curve_fps).contains(&gap), "{name} {key}");
            }
        }
        for kind in ["turn", "walk", "idle"] {
            assert!(reference.of_kind(kind).count() >= 3, "{kind}");
        }
    }

    #[test]
    fn a_reference_turn_steps_the_inside_foot_first_the_way_it_turns() {
        let reference = Reference::load().unwrap();
        for turn in reference.of_kind("turn") {
            let name = &turn.clip;
            // Left turns are positive, as `Player::yaw`.
            let angle = turn.scalar("angle_deg").unwrap();
            let pelvis = turn.curve("pelvis_yaw_deg").unwrap();
            assert!((pelvis.last().unwrap() - angle).abs() < 1., "{name}");
            assert_eq!(turn.sample("pelvis_yaw_deg", 99.), pelvis.last().copied());
            let inside = if angle > 0. { Side::Left } else { Side::Right };
            assert!(turn.steps.len() >= 2, "{name}");
            assert_eq!(turn.steps[0].side, inside, "{name}");
            for step in &turn.steps {
                assert!(step.yaw_deg * angle > 0., "{name}: {step:?}");
                assert!(0. <= step.start_s && step.start_s < step.end_s, "{name}");
                assert!(step.end_s <= turn.duration_s + 1e-3, "{name}");
                assert!((0. ..0.1).contains(&step.ankle_lift_m), "{name}: {step:?}");
            }
        }
        for idle in reference.of_kind("idle") {
            assert!(idle.style.is_some(), "{}", idle.clip);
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
        let paths = Paths::load().unwrap();
        let n = paths.joints.len();
        assert!(paths.bones.iter().all(|&[a, b]| a < n && b < n && a != b));
        let j = |name| paths.joint(name).unwrap();
        for path in &paths.clips {
            let name = &path.clip;
            assert!(path.frames.iter().all(|f| f.len() == 3 * n), "{name}");
            let start = path.pose(0.);
            // It faces -Z with its left at -X, feet on the ground.
            assert!(start[j("nose")].z < start[j("head")].z - 0.05, "{name}");
            assert!(start[j("left_hip")].x < start[j("right_hip")].x, "{name}");
            let poses: Vec<_> = (0..path.frames.len())
                .map(|i| path.pose(i as f32 / path.fps))
                .collect();
            let lowest = poses
                .iter()
                .flat_map(|pose| [pose[j("left_toe")].y, pose[j("right_toe")].y])
                .fold(f32::MAX, f32::min);
            assert!(lowest.abs() < 0.01, "{name}: {lowest}");
            let hips = start[j("left_hip")].lerp(start[j("right_hip")], 0.5).y;
            assert!((hips - path.body.leg_length_m).abs() < 0.1, "{name}");
            // Bones keep their length through the clip (a centimetre for
            // the millimetre rounding and the biped's stretchy spine).
            for &[a, b] in &paths.bones {
                let first = start[a].distance(start[b]);
                for (i, pose) in poses.iter().enumerate() {
                    let length = pose[a].distance(pose[b]);
                    assert!(
                        (length - first).abs() < 0.01,
                        "{name} {}-{} frame {i}",
                        paths.joints[a],
                        paths.joints[b]
                    );
                }
            }
            // Between frames the pose blends, and it holds past either end.
            let (a, b) = (path.pose(1. / path.fps), path.pose(2. / path.fps));
            let mid = path.pose(1.5 / path.fps);
            let p = j("pelvis");
            assert!(mid[p].distance(a[p].lerp(b[p], 0.5)) < 1e-5, "{name}");
            assert_eq!(path.pose(-1.), start, "{name}");
            assert_eq!(path.pose(999.), path.pose(path.duration()), "{name}");
        }
    }
}
