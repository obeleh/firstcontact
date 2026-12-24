//! Scripted screenshots for checking visual changes without a person at the
//! keyboard. Set `FC_SHOT` to one or more poses, `x,y,z,yaw,pitch` separated
//! by `;`, and the offline game stands the player at each pose in turn, saves
//! `shot-<n>.png` into `FC_SHOT_DIR` (default `.`) and exits after the last.
//! Angles are in degrees. `FC_SHOT_SETTLE` sets the frames each pose settles
//! for (default 90). `FC_SHOT_RIFLE` names rifles, as in `m24,m82a1`, for the
//! poses in turn, starting over after the last. Without `FC_SHOT` nothing
//! changes.
use crate::sim::{Player, RifleVariant};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use std::path::PathBuf;

/// Frames to let a pose settle (streaming, shadows, exposure) before saving,
/// unless `FC_SHOT_SETTLE` says otherwise (a software renderer wants fewer).
const SETTLE: u32 = 90;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// Reads `x,y,z,yaw,pitch;...`; `None` when any pose is malformed.
pub fn parse(spec: &str) -> Option<Vec<Pose>> {
    spec.split(';')
        .filter(|s| !s.trim().is_empty())
        .map(|pose| {
            let v: Vec<f32> = pose
                .split(',')
                .map(|n| n.trim().parse().ok())
                .collect::<Option<_>>()?;
            let [x, y, z, yaw, pitch] = v[..] else {
                return None;
            };
            Some(Pose {
                feet: vec3(x, y, z),
                yaw: yaw.to_radians(),
                pitch: pitch.to_radians(),
            })
        })
        .collect::<Option<Vec<_>>>()
        .filter(|poses| !poses.is_empty())
}

#[derive(Resource)]
pub(super) struct Shots {
    poses: Vec<Pose>,
    rifles: Vec<RifleVariant>,
    dir: PathBuf,
    shot: usize,
    frame: u32,
    settle: u32,
}

impl Shots {
    /// The scripted poses from the environment, if any.
    pub fn from_env() -> Option<Self> {
        let spec = std::env::var("FC_SHOT").ok()?;
        let poses = parse(&spec).unwrap_or_else(|| {
            panic!("FC_SHOT must be x,y,z,yaw,pitch poses separated by ';', got {spec:?}")
        });
        let rifles = std::env::var("FC_SHOT_RIFLE").map_or_else(
            |_| vec![],
            |list| {
                list.split(',')
                    .map(|name| {
                        RifleVariant::parse(name)
                            .unwrap_or_else(|| panic!("FC_SHOT_RIFLE: no rifle {name:?}"))
                    })
                    .collect()
            },
        );
        Some(Self {
            poses,
            rifles,
            dir: std::env::var_os("FC_SHOT_DIR").map_or_else(|| ".".into(), PathBuf::from),
            shot: 0,
            frame: 0,
            settle: std::env::var("FC_SHOT_SETTLE")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(SETTLE),
        })
    }
}

/// Holds the player at the current pose after each simulation step.
pub(super) fn pin(shots: Option<Res<Shots>>, mut p: ResMut<Player>) {
    let Some(shots) = shots else {
        return;
    };
    if let Some(&rifle) = shots.rifles.get(shots.shot % shots.rifles.len().max(1)) {
        p.rifle = rifle;
    }
    if let Some(pose) = shots.poses.get(shots.shot).copied() {
        p.feet = pose.feet;
        p.yaw = pose.yaw;
        p.pitch = pose.pitch;
    }
}

/// Counts rendered frames, saves each pose's picture and exits at the end.
pub(super) fn update(
    mut commands: Commands,
    shots: Option<ResMut<Shots>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut shots) = shots else {
        return;
    };
    shots.frame += 1;
    if shots.shot == shots.poses.len() {
        // The last file is written a few frames after the request.
        if shots.frame > 10 {
            exit.write(AppExit::Success);
        }
    } else if shots.frame >= shots.settle {
        let path = shots.dir.join(format!("shot-{}.png", shots.shot));
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
        shots.shot += 1;
        shots.frame = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poses_parse_in_degrees_and_reject_malformed_input() {
        let poses = parse("1,0,-2,90,-10; 3,0.5,4,0,0").unwrap();
        assert_eq!(poses.len(), 2);
        assert_eq!(poses[0].feet, vec3(1., 0., -2.));
        assert!((poses[0].yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((poses[0].pitch + 10f32.to_radians()).abs() < 1e-6);
        assert_eq!(poses[1].feet, vec3(3., 0.5, 4.));
        assert_eq!(parse("1,2,3,4"), None, "a pose needs five numbers");
        assert_eq!(parse("1,2,3,4,x"), None);
        assert_eq!(parse(" ; "), None);
    }
}
