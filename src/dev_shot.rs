//! Scripted screenshots for checking visual changes without a person at the
//! keyboard. Set `FC_SHOT` to one or more poses, `x,y,z,yaw,pitch` separated
//! by `;`, and the offline game stands the player at each pose in turn, saves
//! `shot-<n>.png` into `FC_SHOT_DIR` (default `.`) and exits after the last.
//! Angles are in degrees. `FC_SHOT_SETTLE` sets the frames each pose settles
//! for (default 90). `FC_SHOT_RIFLE` names rifles, as in `m24,m82a1`, for the
//! poses in turn, starting over after the last. Set `FC_SHOT_ADS=1` to hold
//! the sights up for motion comparisons (#171), and `FC_SHOT_BINOCULARS=1`
//! to hold the binoculars instead of the rifle, lowered unless
//! `FC_SHOT_ADS` raises them (#795). `FC_SHOT_CYCLE` holds each
//! pose that far through the bolt cycle after a shot, as in `0.1,0.25,0.5`
//! (#539). `FC_SHOT_NV` switches night vision on or off by pose, as in
//! `0,1`, starting over after the last (#541). `FC_SHOT_LIGHT` does so with
//! the flashlight, by half its beam's angle in degrees, as in `0,15,30`. With `FC_SHOT_F5` set to a
//! server's admin password, an online session signs in, opens the F5 server
//! controls and counts the settle frames only once the server grants admin,
//! for screenshots of the admin menu (#330). `FC_SHOT_RUSTLE` passes a
//! round along the view that many frames before each picture, so swaying
//! growth can be seen (#758). Without `FC_SHOT` nothing changes.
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
    pub fn parade(&self) -> Option<Vec<crate::net::Pose>> {
        let [speed, height, heading, distance] = self.gait?;
        let view = self.poses.get(self.shot).or(self.poses.last())?;
        let look = Quat::from_rotation_y(view.yaw);
        let yaw = view.yaw + std::f32::consts::FRAC_PI_2;
        let moving = Quat::from_rotation_y(yaw + heading.to_radians()) * Vec3::NEG_Z;
        Some(
            (0..8)
                .map(|i| {
                    let mut soldier = Player {
                        feet: view.feet + look * vec3((3.5 - i as f32) * 1.3, 0., -distance),
                        yaw,
                        height,
                        speed: moving * speed,
                        stride: i as f32 * std::f32::consts::FRAC_PI_4,
                        ..default()
                    };
                    soldier.health.hp = 100;
                    if let Some(&rifle) = self.rifles.get(self.shot % self.rifles.len().max(1)) {
                        draw(&mut soldier, rifle);
                        soldier.ads = f32::from(self.ads);
                    }
                    self.arm(&mut soldier);
                    soldier.torch = self.lights.iter().any(|&l| l > 0.);
                    crate::net::Pose::of(1 + 3 * i, &soldier)
                })
                .collect(),
        )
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
        p.feet = pose.feet;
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

/// Counts rendered frames, saves each pose's picture and exits at the end.
pub(super) fn update(
    targets: Query<&bevy::camera::RenderTarget, With<Camera2d>>,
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
        if std::env::var_os("FC_SHOT_TIMING_ONLY").is_none() {
            let path = shots.dir.join(format!("shot-{}.png", shots.shot));
            commands
                .spawn(match targets.single() {
                    Ok(bevy::camera::RenderTarget::Image(img)) => {
                        Screenshot::image(img.handle.clone())
                    }
                    _ => Screenshot::primary_window(),
                })
                .observe(save_to_disk(path));
        }
        shots.shot += 1;
        shots.frame = 0;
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
