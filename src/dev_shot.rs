//! Scripted screenshots for checking visual changes without a person at the
//! keyboard. Set `FC_SHOT` to one or more poses, `x,y,z,yaw,pitch` separated
//! by `;`, and the offline game stands the player at each pose in turn, saves
//! `shot-<n>.png` into `FC_SHOT_DIR` (default `.`) and exits after the last.
//! Angles are in degrees. `FC_SHOT_SETTLE` sets the frames each pose settles
//! for (default 90). `FC_SHOT_RIFLE` names rifles, as in `m24,m82a1`, for the
//! poses in turn, starting over after the last. Set `FC_SHOT_ADS=1` to hold
//! the sights up for motion comparisons (#171), and `FC_SHOT_BINOCULARS=1`
//! to hold the binoculars instead of the rifle, lowered unless
//! `FC_SHOT_ADS` raises them (#795); `FC_SHOT_GAIT` soldiers hold them too. `FC_SHOT_CYCLE` holds each
//! pose that far through the bolt cycle after a shot, as in `0.1,0.25,0.5`
//! (#539). `FC_SHOT_NV` switches night vision on or off by pose, as in
//! `0,1`, starting over after the last (#541). `FC_SHOT_LIGHT` does so with
//! the flashlight, by half its beam's angle in degrees, as in `0,15,30`. With `FC_SHOT_F5` set to a
//! server's admin password, an online session signs in, opens the F5 server
//! controls and counts the settle frames only once the server grants admin,
//! for screenshots of the admin menu (#330). `FC_SHOT_RUSTLE` passes a
//! round along the view that many frames before each picture, so swaying
//! growth can be seen (#758). `FC_SHOT_FRAMES` also saves that many frames
//! before each picture as `shot-<n>-<frame>.png`, with the game clock at
//! [`RECORDING_RATE`] frames a second, for a video. Without `FC_SHOT`
//! nothing changes.
//! `FC_SHOT_GAIT`, as in `4.5`, `1.7,1.25` or `3.23,1.75,90`, lines up eight
//! soldiers offline across the view, each an eighth of a gait cycle further
//! on. It takes their speed, then their height and the direction they move in
//! degrees left of where they face, so a change to the walk can be compared.
//! A fourth value, as in `0,1.75,0,50`, stands them that many metres away
//! instead of 7, so haze and fog can be judged at a fighting distance.
//! `FC_SHOT_SMOKE`, as in `0,0,-20`, holds a full smoke cloud at that point,
//! or one as many seconds old as `FC_SHOT_SMOKE_AGE` says, and burning on and
//! over again when that ends in `+`,
//! offline, so a change to fog or light can be checked against smoke.
//! `FC_SHOT_PUNCTURE` tears holes into it: `x,y,z` for a blast there or
//! `x,y,z,x,y,z` for a bullet's path, separated by `;`, each torn
//! `FC_SHOT_PUNCTURE_AGO` seconds before (0.2).
//! `FC_SHOT_ROCKET` puts the rocket launcher in hand, and in the hands of the
//! `FC_SHOT_GAIT` soldiers: 0 holds it ready, and a share such as `0.35`
//! holds it that far through the reload, by pose. `FC_SHOT_LAUNCH` fires it
//! that many frames before each picture; without `FC_SHOT_ROCKET`, another
//! soldier's launch crosses the view 9 m ahead, seen from the side.
//! In local --bots practice, FC_SHOT_FIXED_VIEW=1 keeps a standing,
//! unzoomed camera at each pose even through a death.
//! `FC_PARADE_MOVE=1` walks the `FC_SHOT_GAIT` soldiers, so they pass
//! their places at the picture, and `FC_PARADE_TRACK=1` moves the camera
//! along with them. With `FC_SHOT_GAIT`, `FC_PARADE_TURN` turns the soldiers per shot in
//! degrees, as in `165;120;60;345`, and `FC_PARADE_COUNT`, `FC_PARADE_FIRST`
//! and `FC_PARADE_X` set how many stand, which kit they start from and how
//! far right they move. `FC_PARADE_ADS` (0 to 1), `FC_PARADE_RELOAD`
//! (seconds left) and `FC_PARADE_PITCH` (degrees up) pose them, and
//! `FC_SHOT_HITBOXES` draws the server's hit volumes over them, and
//! `FC_PARADE_FLINCH` holds them at the peak of a hit reaction (see `flinch`).
//! `FC_PARADE_LIMP` (`left` or `right`) wounds that leg, so they limp on it.
//! `FC_PARADE_DEATH` kills them that many frames before each capture.
//! `FC_PARADE_SPIN` turns them on the spot at that many degrees a second.
//! `FC_PARADE_REFERENCE`, as in `m_turn_left_90` or `m_turn_left_90,0.9`,
//! stands a reference clip's stick figure beside them (see [`Ghost`]); in
//! an `FC_SHOT_FRAMES` recording it also turns them as the clip turns its
//! chest, from standing at the first recorded frame, in place of
//! `FC_PARADE_SPIN`.
//! `FC_PARADE_PLAN` moves them through the game's own movement from the
//! first recorded frame instead: legs of `seconds:pace:spin`, as in
//! `0.5:0:0;0.9:0:100;1.6:1.4:0;1.5:0:0` (stand, turn left 90 degrees on the
//! spot, walk off at 1.4 m/s, stop), spin in degrees a second.
//! `FC_PARADE_STANCE` changes their stance from the first recorded frame
//! at the game's own speed: legs of `seconds:stance`, as in
//! `0.2:stand;2.15:prone;2:stand` (stand, drop prone, stand up again), with
//! `stand`, `kneel` or `prone`, holding the last. It sets the starting
//! height in place of `FC_SHOT_GAIT`'s and works with or without a plan.
//! `FC_PARADE_GROUND=1` stands them on the ground under each, as the game
//! rests a player on a slope or stair, instead of level with the camera.
//! `FC_SHOT_FIRE`, as in `0.6,1.35,-35;1.4,1.35,-35`, fires one round from
//! the first pose's eye at each point before the first picture, so the
//! marks a material leaves, including exits from pierced cover, can be
//! seen from the poses.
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

/// A stance for `FC_PARADE_STANCE`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stance {
    Stand,
    Kneel,
    Prone,
}

impl Stance {
    fn height(self) -> f32 {
        match self {
            Stance::Stand => crate::sim::STAND_HEIGHT,
            Stance::Kneel => crate::sim::KNEEL_HEIGHT,
            Stance::Prone => crate::sim::PRONE_HEIGHT,
        }
    }
}

/// Reads `seconds:stance;...`, as in `0.2:stand;2.15:prone;2:stand`, with
/// `stand`, `kneel` or `prone`; `None` when a leg is malformed.
fn parse_stances(spec: &str) -> Option<Vec<(f32, Stance)>> {
    spec.split(';')
        .filter(|s| !s.trim().is_empty())
        .map(|leg| {
            let (seconds, stance) = leg.split_once(':')?;
            let seconds: f32 = seconds.trim().parse().ok().filter(|s: &f32| *s >= 0.)?;
            let stance = match stance.trim() {
                "stand" => Stance::Stand,
                "kneel" => Stance::Kneel,
                "prone" => Stance::Prone,
                _ => return None,
            };
            Some((seconds, stance))
        })
        .collect::<Option<Vec<_>>>()
        .filter(|legs| !legs.is_empty())
}

/// `FC_PARADE_STANCE`; panics on a malformed value so a capture cannot
/// silently record the wrong stance.
fn stances() -> Option<Vec<(f32, Stance)>> {
    let spec = std::env::var("FC_PARADE_STANCE").ok()?;
    Some(parse_stances(&spec).unwrap_or_else(|| {
        panic!("FC_PARADE_STANCE: expected seconds:stand|kneel|prone;..., got {spec:?}")
    }))
}

/// The stance in force `seconds` after the first recorded frame: each leg
/// lasts its seconds and the last one holds.
fn stance_at(legs: &[(f32, Stance)], seconds: f32) -> Stance {
    let mut end = 0.;
    for &(span, stance) in legs {
        end += span;
        if seconds < end {
            return stance;
        }
    }
    legs.last().map_or(Stance::Stand, |&(_, s)| s)
}

#[derive(Resource)]
pub(super) struct Shots {
    poses: Vec<Pose>,
    rifles: Vec<RifleVariant>,
    /// How far through the bolt cycle each pose is held, by pose.
    cycle: Vec<f32>,
    /// Whether night vision is on, by pose.
    goggles: Vec<bool>,
    ads: bool,
    /// Hold the binoculars rather than the rifle.
    binoculars: bool,
    dir: PathBuf,
    shot: usize,
    frame: u32,
    settle: u32,
    /// The admin password to sign in with before shooting F5.
    f5: Option<String>,
    signed_in: bool,
    /// Frames before each picture to pass a round along the view.
    rustle: Option<u32>,
    /// Speed, height and heading of the soldiers lined up to show the gait.
    gait: Option<[f32; 4]>,
    /// Half the flashlight's beam angle in degrees by pose; 0 is off.
    lights: Vec<f32>,
    /// Where a smoke cloud hangs, fully poured.
    smoke: Option<Vec3>,
    /// How far through its reload the rocket launcher is, by pose.
    rocket: Vec<f32>,
    /// Frames before each picture to launch a rocket.
    launch: Option<u32>,
    /// How many frames before each picture to save as well, for a video.
    frames: u32,
    /// The chest's turn through the `FC_PARADE_REFERENCE` clip, radians at
    /// the clip's samples a second, which turns a recorded parade.
    turning: Option<(Vec<f32>, f32)>,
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
            ads: std::env::var("FC_SHOT_ADS").is_ok_and(|v| v == "1"),
            binoculars: std::env::var("FC_SHOT_BINOCULARS").is_ok_and(|v| v == "1"),
            rifles,
            cycle: std::env::var("FC_SHOT_CYCLE").map_or_else(
                |_| vec![],
                |list| {
                    list.split(',')
                        .map(|t| {
                            t.trim()
                                .parse()
                                .unwrap_or_else(|_| panic!("FC_SHOT_CYCLE: not a number {t:?}"))
                        })
                        .collect()
                },
            ),
            goggles: std::env::var("FC_SHOT_NV").map_or_else(
                |_| vec![],
                |list| list.split(',').map(|v| v.trim() == "1").collect(),
            ),
            lights: std::env::var("FC_SHOT_LIGHT").map_or_else(
                |_| vec![],
                |list| {
                    list.split(',')
                        .map(|v| {
                            v.trim()
                                .parse()
                                .unwrap_or_else(|_| panic!("FC_SHOT_LIGHT: not a number {v:?}"))
                        })
                        .collect()
                },
            ),
            dir: std::env::var_os("FC_SHOT_DIR").map_or_else(|| ".".into(), PathBuf::from),
            shot: 0,
            frame: 0,
            settle: std::env::var("FC_SHOT_SETTLE")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(SETTLE),
            f5: std::env::var("FC_SHOT_F5").ok(),
            signed_in: false,
            rustle: std::env::var("FC_SHOT_RUSTLE").ok().map(|n| {
                n.parse()
                    .expect("FC_SHOT_RUSTLE: frames before the picture")
            }),
            gait: std::env::var("FC_SHOT_GAIT").ok().map(|spec| {
                let mut gait = [0., crate::sim::STAND_HEIGHT, 0., 7.];
                for (value, given) in gait.iter_mut().zip(spec.split(',')) {
                    *value = given
                        .trim()
                        .parse()
                        .unwrap_or_else(|_| panic!("FC_SHOT_GAIT: not a number {given:?}"));
                }
                gait
            }),
            rocket: std::env::var("FC_SHOT_ROCKET").map_or_else(
                |_| vec![],
                |list| {
                    list.split(',')
                        .map(|v| {
                            v.trim()
                                .parse()
                                .unwrap_or_else(|_| panic!("FC_SHOT_ROCKET: not a number {v:?}"))
                        })
                        .collect()
                },
            ),
            frames: std::env::var("FC_SHOT_FRAMES").ok().map_or(0, |n| {
                n.parse()
                    .expect("FC_SHOT_FRAMES: frames before the picture")
            }),
            turning: std::env::var("FC_PARADE_REFERENCE").ok().and_then(|spec| {
                let name = spec.split(',').next()?.trim().to_owned();
                let reference = crate::reference::Reference::load()
                    .inspect_err(|e| warn!("FC_PARADE_REFERENCE: {e}"))
                    .ok()?;
                let clip = reference.clip(&name)?;
                let curve = clip.curve("chest_yaw_deg")?;
                Some((
                    curve.iter().map(|d| d.to_radians()).collect(),
                    clip.curve_fps,
                ))
            }),
            launch: std::env::var("FC_SHOT_LAUNCH").ok().map(|n| {
                n.parse()
                    .expect("FC_SHOT_LAUNCH: frames before the picture")
            }),
            smoke: std::env::var("FC_SHOT_SMOKE").ok().map(|spec| {
                let v: Vec<f32> = spec
                    .split(',')
                    .map(|n| n.trim().parse().expect("FC_SHOT_SMOKE: x,y,z"))
                    .collect();
                let [x, y, z] = v[..] else {
                    panic!("FC_SHOT_SMOKE must be x,y,z, got {spec:?}")
                };
                vec3(x, y, z)
            }),
        })
    }
}

impl Shots {
    /// The pose being shown, if any is left, how many frames it has settled
    /// so far and how many it settles in all.
    pub(super) fn progress(&self) -> (Option<usize>, u32, u32) {
        let pose = (self.shot < self.poses.len()).then_some(self.shot);
        (pose, self.frame, self.settle)
    }

    /// Puts the rocket launcher in `p`'s hands as `FC_SHOT_ROCKET` asks.
    fn arm(&self, p: &mut Player) {
        use crate::sim::{UnitRole, WeaponSlot, rocket};
        let Some(&share) = self.rocket.get(self.shot % self.rocket.len().max(1)) else {
            return;
        };
        if !p.rocketeer() {
            let _ = p.select_kit(UnitRole::Grenadier, RifleVariant::Carbine);
        }
        p.slot = WeaponSlot::Rocket;
        p.equip = 0.;
        p.rocket_loaded = share <= 0.;
        p.rocket_reload = if share > 0. {
            (1. - share) * rocket::RELOAD_SECONDS
        } else {
            0.
        };
    }

    /// Eight soldiers seen from the side, for `FC_SHOT_GAIT`.
    /// How far the `FC_SHOT_GAIT` soldiers have walked by this frame: with
    /// `FC_PARADE_MOVE` they walk at [`RECORDING_RATE`] frames a second and
    /// reach their places at the picture.
    fn walked(&self) -> f32 {
        match self.gait {
            Some([speed, ..]) if std::env::var_os("FC_PARADE_MOVE").is_some() => {
                (self.frame as f32 - self.settle as f32) / RECORDING_RATE * speed
            }
            _ => 0.,
        }
    }

    /// With `FC_PARADE_TRACK` the camera travels with the walking soldiers.
    pub(super) fn tracking(&self) -> Vec3 {
        let (Some([_, height, heading, _]), Some(view)) =
            (self.gait, self.poses.get(self.shot).or(self.poses.last()))
        else {
            return Vec3::ZERO;
        };
        if std::env::var_os("FC_PARADE_TRACK").is_none() {
            return Vec3::ZERO;
        }
        let turn = std::env::var("FC_PARADE_TURN")
            .ok()
            .and_then(|t| {
                t.split(';')
                    .next()
                    .and_then(|v| v.trim().parse::<f32>().ok())
            })
            .unwrap_or(90.);
        if let Some(p) = self.planned(view.yaw + turn.to_radians(), height) {
            return p.feet.with_y(0.);
        }
        Quat::from_rotation_y(view.yaw + (turn + heading).to_radians())
            * Vec3::NEG_Z
            * self.walked()
    }

    /// How fast `FC_PARADE_SPIN` turns the paraded soldiers, in radians a
    /// second.
    fn spin(&self) -> f32 {
        std::env::var("FC_PARADE_SPIN")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.)
            .to_radians()
    }

    /// How far `FC_PARADE_SPIN` has turned them by this frame: zero at the
    /// picture. A recording with `FC_PARADE_REFERENCE` turns them as the
    /// clip turns its chest instead, from where they stood at its start.
    fn spun(&self) -> f32 {
        if let Some(((curve, fps), seconds)) = self.turning.as_ref().zip(self.played()) {
            let last = curve.len().saturating_sub(1);
            let at = (seconds * fps).clamp(0., last as f32);
            let i = (at as usize).min(last);
            let j = (i + 1).min(last);
            return curve[i] + (curve[j] - curve[i]) * (at - i as f32) - curve[0];
        }
        self.spin() * (self.frame as f32 - self.settle as f32) / RECORDING_RATE
    }

    /// Seconds into the `FC_PARADE_REFERENCE` clip in a recording: it starts
    /// at the first recorded frame, the soldiers standing still before it,
    /// and they hold its last pose once it ends. `None` for a still picture
    /// or without a reference.
    fn played(&self) -> Option<f32> {
        self.turning.as_ref()?;
        (self.frames > 0).then(|| {
            let recorded = self.frame as f32 + self.frames as f32 - self.settle as f32 - 1.;
            (recorded / RECORDING_RATE).max(0.)
        })
    }

    /// Index on the recording clock, held at zero during warm-up.
    pub(super) fn recorded_frame(&self) -> Option<u32> {
        (self.frames > 0).then(|| (self.frame + self.frames).saturating_sub(self.settle + 1))
    }

    /// Where `FC_PARADE_PLAN` has moved a soldier who stood at the origin
    /// facing `yaw` by this frame, through [`Player::walk`] on open ground.
    fn planned(&self, yaw: f32, height: f32) -> Option<Player> {
        let plan: Vec<[f32; 3]> = std::env::var("FC_PARADE_PLAN")
            .ok()?
            .split(';')
            .filter_map(|leg| {
                let v: Vec<f32> = leg
                    .split(':')
                    .filter_map(|x| x.trim().parse().ok())
                    .collect();
                (v.len() == 3).then(|| [v[0], v[1], v[2]])
            })
            .collect();
        Some(self.rehearse(yaw, height, &plan, stances().as_deref()))
    }

    /// The soldier's height by this frame under `FC_PARADE_STANCE` alone,
    /// standing in place. `None` without it.
    fn stood(&self, height: f32) -> Option<f32> {
        let legs = stances()?;
        Some(self.rehearse(0., height, &[], Some(&legs)).height)
    }

    /// Runs the game's own movement from the first recorded frame up to this
    /// one: `plan` legs of `seconds:pace:spin`, then rest. With `legs` the
    /// soldier also changes stance when each leg says, at the game's speed,
    /// and holds the last stance.
    fn rehearse(
        &self,
        yaw: f32,
        height: f32,
        plan: &[[f32; 3]],
        legs: Option<&[(f32, Stance)]>,
    ) -> Player {
        let seconds = self.recorded_frame().unwrap_or(0) as f32 / RECORDING_RATE;
        let mut map = crate::sim::Range::default();
        map.block("dirt", vec3(0., -0.5, 0.), vec3(80., 1., 80.), 0);
        let dt = crate::net::DT;
        let mut p = Player {
            yaw,
            height: legs.map_or(height, |l| stance_at(l, 0.).height()),
            ..default()
        };
        // Kneel or lie down as the stance in force at tick `t` says.
        let duck = |p: &mut Player, t: u32| match legs {
            Some(l) => {
                let stance = stance_at(l, t as f32 * dt);
                p.set_prone(stance == Stance::Prone);
                stance == Stance::Kneel
            }
            None => height < crate::sim::STAND_HEIGHT - 0.1,
        };
        for _ in 0..8 {
            let kneel = duck(&mut p, 0);
            p.walk(&map, Vec2::ZERO, kneel, dt);
        }
        let total = (seconds / dt).round() as u32;
        let mut tick = 0;
        for &[span, pace, spin] in plan {
            for _ in 0..((span / dt).round() as u32).min(total - tick) {
                p.yaw += spin.to_radians() * dt;
                let kneel = duck(&mut p, tick);
                p.walk(
                    &map,
                    vec2(0., -(pace / crate::sim::WALK_PACE).min(1.)),
                    kneel,
                    dt,
                );
                tick += 1;
            }
        }
        // Without a stance input a finished plan holds its last pose.
        if legs.is_some() {
            for t in tick..total {
                let kneel = duck(&mut p, t);
                p.walk(&map, Vec2::ZERO, kneel, dt);
            }
        }
        p
    }

    pub fn parade(&self) -> Option<Vec<crate::net::Pose>> {
        let [speed, height, heading, distance] = self.gait?;
        let view = self.poses.get(self.shot).or(self.poses.last())?;
        let look = Quat::from_rotation_y(view.yaw);
        let env = |name: &str| std::env::var(name).ok();
        // Facing per shot, e.g. "180;135;90;0".
        let turns: Vec<f32> = env("FC_PARADE_TURN")
            .map(|t| t.split(';').filter_map(|v| v.trim().parse().ok()).collect())
            .unwrap_or_default();
        let turn = turns
            .get(self.shot % turns.len().max(1))
            .copied()
            .unwrap_or(90.);
        let count: usize = env("FC_PARADE_COUNT")
            .and_then(|v| v.parse().ok())
            .unwrap_or(8);
        let first: u64 = env("FC_PARADE_FIRST")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let shift: f32 = env("FC_PARADE_X")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.);
        let yaw = view.yaw + turn.to_radians() + self.spun();
        let moving = Quat::from_rotation_y(yaw + heading.to_radians()) * Vec3::NEG_Z;
        let middle = (count as f32 - 1.) / 2.;
        let walked = self.walked();
        let planned = self.planned(view.yaw + turn.to_radians(), height);
        let stood = planned.is_none().then(|| self.stood(height)).flatten();
        let step = walked
            * crate::injury::gait_rate(
                Quat::from_rotation_y(heading.to_radians()) * Vec3::NEG_Z * speed,
                height,
            );
        Some(
            (0..count as u64)
                .map(|i| {
                    let mut soldier = Player {
                        feet: view.feet
                            + look * vec3(shift + (middle - i as f32) * 1.3, 0., -distance)
                            + moving * walked,
                        yaw,
                        height,
                        speed: moving * speed,
                        stride: i as f32 * std::f32::consts::FRAC_PI_4 + step,
                        ..default()
                    };
                    if let Some(p) = &planned {
                        soldier.feet = soldier.feet.with_y(view.feet.y) + p.feet.with_y(0.);
                        soldier.yaw = p.yaw;
                        soldier.speed = p.speed;
                        soldier.stride = p.stride;
                        soldier.height = p.height;
                    }
                    if let Some(h) = stood {
                        soldier.height = h;
                    }
                    // Fall dead this many frames before the capture.
                    let dies = env("FC_PARADE_DEATH").and_then(|v| v.parse::<u32>().ok());
                    soldier.health.hp = if dies.is_some_and(|d| self.frame + d >= self.settle) {
                        0
                    } else {
                        100
                    };
                    soldier.health.limp = match env("FC_PARADE_LIMP").as_deref() {
                        Some("left") => crate::injury::Limp::Left,
                        Some("right") => crate::injury::Limp::Right,
                        _ => crate::injury::Limp::None,
                    };
                    if let Some(&rifle) = self.rifles.get(self.shot % self.rifles.len().max(1)) {
                        draw(&mut soldier, rifle);
                    }
                    soldier.ads = env("FC_PARADE_ADS")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(f32::from(self.ads));
                    soldier.reload = env("FC_PARADE_RELOAD")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0.);
                    soldier.pitch = env("FC_PARADE_PITCH")
                        .and_then(|v| v.parse::<f32>().ok())
                        .unwrap_or(0.)
                        .to_radians();
                    if self.binoculars {
                        soldier.slot = crate::sim::WeaponSlot::Binoculars;
                    }
                    self.arm(&mut soldier);
                    soldier.torch = self.lights.iter().any(|&l| l > 0.);
                    crate::net::Pose::of(1 + first + i, &soldier)
                })
                .collect(),
        )
    }

    /// The parade on `map`: with `FC_PARADE_GROUND`, each soldier's feet
    /// rest on the ground under them as the game rests a player's.
    pub fn parade_on(&self, map: &crate::sim::Range) -> Option<Vec<crate::net::Pose>> {
        let mut parade = self.parade()?;
        if std::env::var("FC_PARADE_GROUND").is_ok_and(|v| v == "1") {
            for pose in &mut parade {
                let top = pose.feet + Vec3::Y * 20.;
                if let Some(hit) = map.ray(top, Vec3::NEG_Y, 40.) {
                    pose.feet.y = hit.point.y + crate::sim::slope_lift(hit.normal.y);
                }
            }
        }
        Some(parade)
    }
}

/// Holds every paraded soldier at the peak of a flinch, for
/// `FC_PARADE_FLINCH`: a region (`chest`, `head`, `arm`, `leg`) and
/// optionally the side the bullet comes from in degrees left of the camera's
/// line, as in `chest,0` or `arm,90`.
pub(super) fn flinch(shots: Option<Res<Shots>>, mut queue: ResMut<super::wounds::WoundQueue>) {
    use crate::injury::Region;
    let (Some(shots), Some(spec)) = (shots, std::env::var("FC_PARADE_FLINCH").ok()) else {
        return;
    };
    let peak = 0.18 * super::wounds::FLINCH_DURATION;
    let Some(elapsed) = super::trace::sequence::flinch_elapsed(&shots, peak) else {
        return;
    };
    let Some(parade) = shots.parade() else {
        return;
    };
    let view = shots.poses.get(shots.shot).or(shots.poses.last());
    let Some(view) = view else {
        return;
    };
    let mut parts = spec.split(',');
    let (region, height, across) = match parts.next().unwrap_or("chest").trim() {
        "head" => (Region::Head, 1.62, 0.03),
        "arm" => (Region::UpperArm, 1.3, 0.2),
        "leg" => (Region::Thigh, 0.6, 0.1),
        _ => (Region::Chest, 1.3, 0.08),
    };
    let from: f32 = parts
        .next()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0.);
    for pose in &parade {
        let line = (pose.feet - view.feet).with_y(0.).normalize_or(Vec3::NEG_Z);
        let dir = Quat::from_rotation_y(from.to_radians()) * line;
        // Strike the side of the body facing the shooter's right.
        let point = pose.feet + Vec3::Y * height + dir.cross(Vec3::Y) * -across;
        queue.flinches.insert(
            pose.id,
            super::wounds::FlinchState {
                region,
                elapsed,
                last_trigger: 0.,
                point,
                dir,
            },
        );
    }
}

/// Puts `rifle`, or the pistol, in `p`'s hands.
fn draw(p: &mut Player, rifle: RifleVariant) {
    if rifle == RifleVariant::Pistol {
        p.slot = crate::sim::WeaponSlot::Pistol;
        p.equip = 0.;
    } else {
        p.rifle = rifle;
        p.slot = crate::sim::WeaponSlot::Rifle;
    }
}

/// Holds the player at the current pose after each simulation step.
pub(super) fn pin(shots: Option<Res<Shots>>, mut p: ResMut<Player>) {
    let Some(shots) = shots else {
        return;
    };
    if let Some(&rifle) = shots.rifles.get(shots.shot % shots.rifles.len().max(1)) {
        draw(&mut p, rifle);
    }
    if shots.binoculars {
        p.slot = crate::sim::WeaponSlot::Binoculars;
        p.equip = 0.;
    }
    shots.arm(&mut p);
    if let Some(pose) = shots.poses.get(shots.shot).copied() {
        if shots.ads {
            p.ads = 1.;
        }
        if let Some(&t) = shots.cycle.get(shots.shot % shots.cycle.len().max(1)) {
            p.cooldown = (1. - t) * p.rifle.specs().cooldown;
        }
        p.feet = pose.feet + shots.tracking();
        p.yaw = pose.yaw;
        p.pitch = pose.pitch;
    }
}

/// Holds a smoke cloud where `FC_SHOT_SMOKE` puts it, after each step.
pub(super) fn smoke(
    shots: Option<Res<Shots>>,
    map: Res<crate::sim::Range>,
    time: Res<Time<Real>>,
    mut grenades: ResMut<super::frag::Grenades>,
) {
    if let Some(pos) = shots.and_then(|s| s.smoke) {
        let mut cloud = crate::sim::Smoke::new(pos);
        let age = std::env::var("FC_SHOT_SMOKE_AGE").unwrap_or("8".into());
        let (age, live) = match age.strip_suffix('+') {
            Some(age) => (age, time.elapsed_secs()),
            None => (&age[..], 0.),
        };
        let age: f32 = age.parse().expect("FC_SHOT_SMOKE_AGE: seconds");
        cloud.age = (age + live) % crate::sim::SMOKE_SECONDS;
        cloud.keep_fill(&grenades.smokes);
        cloud.settle(&map);
        grenades.smokes = vec![cloud];
        let ago = std::env::var("FC_SHOT_PUNCTURE_AGO")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.2);
        let holes = std::env::var("FC_SHOT_PUNCTURE").unwrap_or_default();
        for hole in holes.split(';').filter(|h| !h.is_empty()) {
            let v: Vec<f32> = hole
                .split(',')
                .map(|n| n.trim().parse().expect("FC_SHOT_PUNCTURE: numbers"))
                .collect();
            let by = match v[..] {
                [x, y, z] => crate::sim::Puncture::Blast(vec3(x, y, z)),
                [x, y, z, i, j, k] => crate::sim::Puncture::Bullet(vec3(x, y, z), vec3(i, j, k)),
                _ => panic!("FC_SHOT_PUNCTURE must hold 3 or 6 numbers, got {hole:?}"),
            };
            crate::sim::puncture(&mut grenades.smokes, by, ago);
        }
    }
}

/// Launches a rocket the frames before the picture `FC_SHOT_LAUNCH` asks.
pub(super) fn launch(
    shots: Option<Res<Shots>>,
    mut p: ResMut<Player>,
    mut c: ResMut<super::Controls>,
    mut map: ResMut<crate::sim::Range>,
    (sky, mut grenades): (Res<super::atmosphere::Sky>, ResMut<super::frag::Grenades>),
) {
    // The offline game is paused for pictures, so its rockets fly here.
    if shots.is_some() && !c.active {
        let struck = super::rocket_launcher::offline(&mut c, &mut p, &mut map, sky.wind());
        grenades.blasts.extend(struck);
    }
    if shots.is_some_and(|s| s.launch.is_some_and(|n| s.frame + n == s.settle)) {
        if p.slot == crate::sim::WeaponSlot::Rocket {
            super::rocket_launcher::fire_offline(&mut c, &mut p, &mut map);
        } else {
            let look = Quat::from_rotation_y(p.yaw);
            c.rocket_cues.push(crate::net::GrenadeCue::Rocket {
                owner: 1,
                launch: crate::sim::rocket::Launch {
                    eye: p.eye() + look * Vec3::NEG_Z * 9.,
                    dir: look * Vec3::X,
                },
            });
        }
    }
}

/// Fires the rounds `FC_SHOT_FIRE` aims from the first pose, once, and marks
/// where they land as a live game does.
pub(super) fn fire(
    shots: Option<Res<Shots>>,
    player: Res<Player>,
    mut controls: ResMut<super::Controls>,
    mut map: ResMut<crate::sim::Range>,
    mut fired: Local<bool>,
) {
    if *fired || shots.is_none_or(|s| s.shot > 0 || s.frame < 2) {
        return;
    }
    *fired = true;
    let Ok(spec) = std::env::var("FC_SHOT_FIRE") else {
        return;
    };
    let eye = player.eye();
    for point in spec.split(';') {
        let v: Vec<f32> = point
            .split(',')
            .map(|n| n.trim().parse().expect("FC_SHOT_FIRE: x,y,z points"))
            .collect();
        let [x, y, z] = v[..] else {
            panic!("FC_SHOT_FIRE must be x,y,z points separated by ';', got {spec:?}")
        };
        let aim = (vec3(x, y, z) - eye).normalize();
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, aim);
        let shot = map.shoot(eye, rot, crate::sim::MUZZLE);
        let mut flight = crate::injury::launch(&map, shot, std::iter::empty());
        while crate::injury::fly(&mut map, &mut flight, std::iter::empty(), crate::sim::DT)
            .is_none()
        {}
        super::mark_shot(&mut controls, &map, &flight.shot, 0., None);
    }
}

/// Passes a round 80 m along the view before the picture, as
/// `FC_SHOT_RUSTLE` asks.
pub(super) fn rustle(
    shots: Option<Res<Shots>>,
    player: Res<Player>,
    mut controls: ResMut<super::Controls>,
) {
    let Some(shots) = shots else {
        return;
    };
    if shots
        .rustle
        .is_some_and(|n| shots.frame + n == shots.settle)
    {
        let eye = player.eye();
        let look = Quat::from_rotation_y(player.yaw) * Quat::from_rotation_x(player.pitch);
        let key = (u64::MAX, shots.shot as u64);
        let stop = eye + look * Vec3::NEG_Z * 80.;
        controls
            .passes
            .push(super::rustle::Pass::new(key, eye, stop, 850.));
    }
}

/// Holds night vision on or off for the pose, as `FC_SHOT_NV` asks.
pub(super) fn goggles(
    shots: Option<Res<Shots>>,
    mut nvg: ResMut<super::night_vision::NightVision>,
) {
    let Some(shots) = shots else {
        return;
    };
    if let Some(&on) = shots.goggles.get(shots.shot % shots.goggles.len().max(1)) {
        nvg.enabled = on;
    }
}

/// Holds the flashlight at the angle `FC_SHOT_LIGHT` gives for the pose.
pub(super) fn torch(shots: Option<Res<Shots>>, mut torch: ResMut<super::flashlight::Flashlight>) {
    let Some(shots) = shots else {
        return;
    };
    if let Some(&spread) = shots.lights.get(shots.shot % shots.lights.len().max(1)) {
        torch.on = spread > 0.;
        if torch.on {
            torch.spread = spread;
        }
    }
}

/// Opens HOST GAME, for `FC_SHOT_MENU=host`, or its `host-world` page.
pub(super) fn open_menu(shots: Option<Res<Shots>>, mut host: ResMut<super::host::HostMenu>) {
    if shots.is_some()
        && std::env::var("FC_SHOT_MENU").is_ok_and(|m| m.starts_with("host"))
        && !host.open
    {
        host.show();
        if std::env::var("FC_SHOT_MENU").is_ok_and(|m| m == "host-world") {
            host.page = super::host::Page::World;
        }
    }
}

/// Signs in and holds the F5 server controls open, for `FC_SHOT_F5`, on the
/// tab `FC_SHOT_F5_TAB=diagnostics` or `world` names. A
/// software renderer can stall long enough to drop the connection while it
/// starts, so a dropped session reconnects and signs in again.
pub(super) fn open_f5(
    shots: Option<ResMut<Shots>>,
    link: Option<ResMut<crate::net::Client>>,
    mut state: ResMut<super::server_controls::ServerControls>,
    mut browser: ResMut<super::browser::Browser>,
) {
    let Some(mut shots) = shots else {
        return;
    };
    let Some(password) = shots.f5.clone() else {
        return;
    };
    let Some(mut link) = link else {
        shots.frame = 0;
        return;
    };
    if link.error.is_some() || link.retrying() || link.id == 0 {
        if link.error.is_some() && !link.retrying() {
            link.reconnect(true);
        }
        shots.signed_in = false;
        shots.frame = 0;
        return;
    }
    browser.open = false;
    match std::env::var("FC_SHOT_F5_TAB").as_deref() {
        Ok("diagnostics") => state.tab = super::server_controls::Tab::Diagnostics,
        Ok("world") => state.tab = super::server_controls::Tab::World,
        _ => {}
    }
    if !shots.signed_in {
        link.say(format!("/login {password}"));
        shots.signed_in = true;
    }
    state.open = true;
    if !link.admin() {
        shots.frame = 0;
    }
}

/// Render the entire scripted 1440p frame, including the HUD, into an image.
pub(super) fn offscreen(
    mut images: ResMut<Assets<Image>>,
    mut target: Single<&mut bevy::camera::RenderTarget, With<Camera2d>>,
) {
    let output = images.add(super::scene::world_texture(UVec2::new(2560, 1440)));
    **target = bevy::camera::RenderTarget::Image(output.into());
}

/// In scripted local practice keep a standing observer at the requested pose
/// even after death. Server simulation and remote playback continue normally.
pub(super) fn fixed_view(
    shots: Res<Shots>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    let Some(pose) = shots.poses.get(shots.shot).or_else(|| shots.poses.last()) else {
        return;
    };
    camera.0.translation = pose.feet + Vec3::Y * (crate::sim::STAND_HEIGHT - 0.2);
    camera.0.rotation = Quat::from_rotation_y(pose.yaw) * Quat::from_rotation_x(pose.pitch);
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = 1.05;
    }
}

/// A reference clip drawn as a stick figure for `FC_PARADE_REFERENCE`:
/// the clip's name from `tests/fixtures/motion/paths.json` and optionally
/// how many seconds into it the picture falls (half way by default). It
/// stands one place beyond the last paraded soldier, facing the way they
/// faced when the clip began, at the clip's own size. An `FC_SHOT_FRAMES`
/// recording plays it once from the first recorded frame, turning the
/// soldiers with it, and holds its end; a still shows it at `at`, facing
/// as `FC_PARADE_SPIN` turns them. The trunk is white, the left side
/// blue and the right side orange.
#[derive(Default)]
pub(super) struct Ghost(Option<Option<(crate::reference::Paths, usize, f32)>>);

impl Ghost {
    fn load() -> Option<(crate::reference::Paths, usize, f32)> {
        let spec = std::env::var("FC_PARADE_REFERENCE").ok()?;
        let mut parts = spec.split(',');
        let name = parts.next()?.trim();
        let paths = crate::reference::Paths::load()
            .inspect_err(|e| warn!("FC_PARADE_REFERENCE: {e}"))
            .ok()?;
        let Some(clip) = paths.clips.iter().position(|c| c.clip == name) else {
            let known: Vec<_> = paths.clips.iter().map(|c| c.clip.as_str()).collect();
            warn!("FC_PARADE_REFERENCE: no clip {name}; try one of {known:?}");
            return None;
        };
        let at = parts
            .next()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(paths.clips[clip].duration() / 2.);
        Some((paths, clip, at))
    }

    fn draw(&mut self, shots: &Shots, gizmos: &mut Gizmos, commands: &mut Commands) {
        let Some((paths, clip, at)) = self
            .0
            .get_or_insert_with(|| {
                let ghost = Self::load();
                if ghost.is_some() {
                    // Thick enough to read at the parade's distance.
                    commands.queue(|world: &mut World| {
                        let mut store = world.resource_mut::<GizmoConfigStore>();
                        store.config_mut::<DefaultGizmoConfigGroup>().0.line.width = 4.;
                    });
                }
                ghost
            })
            .as_ref()
        else {
            return;
        };
        let (Some(parade), Some(view)) = (
            shots.parade(),
            shots.poses.get(shots.shot).or(shots.poses.last()),
        ) else {
            return;
        };
        let Some(last) = parade.last() else {
            return;
        };
        let path = &paths.clips[*clip];
        let played = (shots.frame as f32 - shots.settle as f32) / RECORDING_RATE;
        let length = path.duration().max(1e-3);
        // A recording that turns the soldiers with the clip plays it once in
        // step with them; otherwise it plays round from `at`.
        let (pose, began) = match shots.played() {
            Some(seconds) => (path.pose(seconds.min(length)), shots.spun()),
            None => (
                path.pose((at + played).rem_euclid(length + 1. / path.fps)),
                shots.spun() + shots.spin() * at,
            ),
        };
        let place = Transform::from_translation(
            last.feet + Quat::from_rotation_y(view.yaw) * vec3(-1.3, 0., 0.),
        )
        // Facing where the soldiers faced when the clip began.
        .with_rotation(Quat::from_rotation_y(last.yaw - began));
        let side = |joint: usize| {
            let name = &paths.joints[joint];
            if name.starts_with("left_") {
                Color::srgb(0.35, 0.7, 1.)
            } else if name.starts_with("right_") {
                Color::srgb(1., 0.55, 0.2)
            } else {
                Color::WHITE
            }
        };
        for &[a, b] in &paths.bones {
            gizmos.line(
                place.transform_point(pose[a]),
                place.transform_point(pose[b]),
                side(b),
            );
        }
        if let (Some(head), Some(top)) = (paths.joint("head"), paths.joint("head_top")) {
            let centre = place.transform_point(pose[head].lerp(pose[top], 0.5));
            gizmos.sphere(Isometry3d::from_translation(centre), 0.1, Color::WHITE);
        }
    }
}

/// Frames a second of game time while `FC_SHOT_FRAMES` records a video.
pub const RECORDING_RATE: f32 = 30.;

/// Counts rendered frames, saves each pose's picture and exits at the end.
pub(super) fn update(
    targets: Query<&bevy::camera::RenderTarget, With<Camera2d>>,
    mut commands: Commands,
    shots: Option<ResMut<Shots>>,
    mut exit: MessageWriter<AppExit>,
    pending: Query<(), With<Screenshot>>,
    mut ghost: Local<Ghost>,
    mut gizmos: Gizmos,
) {
    let Some(mut shots) = shots else {
        return;
    };
    shots.frame += 1;
    ghost.draw(&shots, &mut gizmos, &mut commands);
    if shots.shot == shots.poses.len() {
        // Files are written some frames after the request, later on a busy
        // GPU: wait until every screenshot has been read back.
        if shots.frame > 10 && (pending.is_empty() || shots.frame > 1800) {
            exit.write(AppExit::Success);
        }
    } else if shots.frame > shots.settle {
        // Move on a frame after the request, so every system that ran in
        // the captured frame posed the same shot.
        shots.shot += 1;
        shots.frame = 0;
    } else if shots.frame + shots.frames > shots.settle && shots.frame < shots.settle {
        let path = shots
            .dir
            .join(format!("shot-{}-{:04}.png", shots.shot, shots.frame));
        commands
            .spawn(match targets.single() {
                Ok(bevy::camera::RenderTarget::Image(img)) => Screenshot::image(img.handle.clone()),
                _ => Screenshot::primary_window(),
            })
            .observe(save_to_disk(path));
    } else if shots.frame == shots.settle && std::env::var_os("FC_SHOT_TIMING_ONLY").is_none() {
        let path = shots.dir.join(format!("shot-{}.png", shots.shot));
        commands
            .spawn(match targets.single() {
                Ok(bevy::camera::RenderTarget::Image(img)) => Screenshot::image(img.handle.clone()),
                _ => Screenshot::primary_window(),
            })
            .observe(save_to_disk(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripted_poses_only_override_aim_when_requested() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Player {
            ads: 0.4,
            ..Default::default()
        });
        world.insert_resource(Shots {
            poses: parse("1,0,-2,90,-10").unwrap(),
            rifles: vec![],
            cycle: vec![],
            goggles: vec![],
            lights: vec![],
            ads: false,
            binoculars: false,
            dir: PathBuf::new(),
            shot: 0,
            frame: 0,
            settle: 1,
            f5: None,
            signed_in: false,
            rustle: None,
            gait: None,
            smoke: None,
            rocket: vec![],
            launch: None,
            frames: 0,
            turning: None,
        });
        world.run_system_once(pin).unwrap();
        assert_eq!(world.resource::<Player>().ads, 0.4);
        world.resource_mut::<Shots>().ads = true;
        world.run_system_once(pin).unwrap();
        assert_eq!(world.resource::<Player>().ads, 1.);
    }

    #[test]
    fn fixed_view_restores_the_standing_eye_and_lens_after_death() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let camera = world
            .spawn((
                Camera3d::default(),
                Transform::from_xyz(0., 0.1, 0.),
                Projection::Perspective(PerspectiveProjection {
                    fov: 0.3,
                    ..default()
                }),
            ))
            .id();
        world.insert_resource(Shots {
            poses: parse("1,0,-2,90,0;4,1,6,0,0").unwrap(),
            rifles: vec![],
            cycle: vec![],
            goggles: vec![],
            lights: vec![],
            ads: false,
            binoculars: false,
            dir: PathBuf::new(),
            shot: 0,
            frame: 0,
            settle: 1,
            f5: None,
            signed_in: false,
            rustle: None,
            gait: None,
            smoke: None,
            rocket: vec![],
            launch: None,
            frames: 0,
            turning: None,
        });
        world.run_system_once(fixed_view).unwrap();
        let view = world.get::<Transform>(camera).unwrap();
        assert_eq!(
            view.translation,
            vec3(1., crate::sim::STAND_HEIGHT - 0.2, -2.)
        );
        assert!(view.forward().abs_diff_eq(Vec3::NEG_X, 1e-5));
        assert!(
            matches!(world.get::<Projection>(camera), Some(Projection::Perspective(lens)) if lens.fov == 1.05)
        );
        world.resource_mut::<Shots>().shot = 1;
        world.run_system_once(fixed_view).unwrap();
        assert_eq!(world.get::<Transform>(camera).unwrap().translation.x, 4.);
    }

    #[test]
    fn stances_change_at_the_game_speed_and_hold_the_last_leg() {
        let legs = parse_stances("0.2:stand; 2.15:prone;2:stand").unwrap();
        assert_eq!(stance_at(&legs, 0.), Stance::Stand);
        assert_eq!(stance_at(&legs, 0.25), Stance::Prone);
        assert_eq!(stance_at(&legs, 2.4), Stance::Stand);
        assert_eq!(stance_at(&legs, 60.), Stance::Stand, "the last leg holds");
        assert_eq!(parse_stances("1:crouch"), None);
        assert_eq!(parse_stances("-1:prone"), None);
        assert_eq!(parse_stances("prone"), None);
        assert_eq!(parse_stances(" ; "), None);

        let mut shots = Shots {
            poses: parse("0,0,0,0,0").unwrap(),
            rifles: vec![],
            cycle: vec![],
            goggles: vec![],
            lights: vec![],
            ads: false,
            binoculars: false,
            dir: PathBuf::new(),
            shot: 0,
            frame: 0,
            settle: 200,
            f5: None,
            signed_in: false,
            rustle: None,
            gait: None,
            smoke: None,
            rocket: vec![],
            launch: None,
            frames: 130,
            turning: None,
        };
        let mut height = |recorded: u32| {
            shots.frame = recorded + shots.settle + 1 - shots.frames;
            assert_eq!(shots.recorded_frame(), Some(recorded));
            shots
                .rehearse(0., crate::sim::STAND_HEIGHT, &[], Some(&legs))
                .height
        };
        let standing = height(0);
        assert!((standing - crate::sim::STAND_HEIGHT).abs() < 0.01);
        // Lying down takes the game's own time: partway after one tick,
        // down well before the stand-up leg, up again once it has run.
        let early = height(8);
        assert!(early < standing && early > crate::sim::PRONE_HEIGHT + 0.05);
        assert!((height(45) - crate::sim::PRONE_HEIGHT).abs() < 0.01);
        assert!((height(129) - crate::sim::STAND_HEIGHT).abs() < 0.01);
    }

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
