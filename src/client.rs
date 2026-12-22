use crate::{net, sim};
#[path = "scene.rs"]
mod scene;
use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use sim::*;
#[derive(Component)]
struct Hud;
#[derive(Resource, Default)]
struct Controls {
    active: bool,
    movement: Vec2,
    duck: bool,
    aim: bool,
    fire: bool,
    reload: bool,
    debug: bool,
    elapsed: f32,
    marks: std::collections::VecDeque<Impact>,
}
struct Impact {
    hit: Hit,
    local: bool,
    confirmed: f32,
}
impl Impact {
    fn new(mut hit: Hit, plate_x: f32, local: bool, confirmed: f32) -> Self {
        // Preserve the server's original world-space point for shot inspection.
        if hit.name == "moving plate" {
            hit.point.x -= plate_x;
        }
        Self {
            hit,
            local,
            confirmed,
        }
    }
    fn position(&self, map: &Range) -> Vec3 {
        let mut point = self.hit.point;
        if self.hit.name == "moving plate" {
            point.x += map.0[self.hit.surface].pose.translation.x;
        }
        point
    }
}
pub fn run(link: Option<net::Client>) {
    let mut app = App::new();
    if let Some(link) = link {
        app.insert_resource(link);
    }
    app.insert_resource(ClearColor(scene::color(0xc3ced0)))
        .insert_resource(GlobalAmbientLight {
            brightness: 3200.,
            ..default()
        })
        .insert_resource(Range::layout())
        .init_resource::<Player>()
        .init_resource::<Controls>()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: if std::path::Path::new("assets/fir.glb").exists() {
                        std::env::current_dir()
                            .unwrap()
                            .join("assets")
                            .to_string_lossy()
                            .into_owned()
                    } else {
                        "assets".into()
                    },
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "First Contact — Range".into(),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_systems(Startup, scene::setup)
        .add_systems(PreUpdate, input.after(bevy::input::InputSystems))
        .add_systems(FixedUpdate, simulate)
        .add_systems(Update, (display, animate, remotes))
        .run();
}
fn input(
    link: Option<ResMut<net::Client>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    window: Single<&Window>,
    mut cursor: Single<&mut CursorOptions>,
    mut p: ResMut<Player>,
    mut c: ResMut<Controls>,
) {
    use KeyCode::*;
    let offline = link.is_none();
    if let Some(mut session) = link.filter(|session| session.error.is_some()) {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
        *c = default();
        *p = default();
        session.reconnect(window.focused && keys.just_pressed(KeyCode::Enter));
        return;
    }
    if !window.focused || keys.just_pressed(Escape) {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
        c.active = false;
        c.fire = false;
        c.reload = false;
        c.aim = false;
        c.movement = Vec2::ZERO;
        c.duck = false;
        p.jog = false;
        return;
    }
    if !c.active {
        if mouse.just_pressed(MouseButton::Left) {
            c.active = true;
            cursor.visible = false;
            cursor.grab_mode = CursorGrabMode::Locked;
        }
        return;
    }
    if keys.just_pressed(KeyT) && offline {
        *p = default();
        *c = Controls {
            active: true,
            ..default()
        };
        return;
    }
    if keys.just_pressed(KeyC) {
        p.calibration = !p.calibration;
        p.recoil = 0.;
        p.kick = 0.;
    }
    if keys.just_pressed(KeyF) {
        c.debug = !c.debug;
    }
    if keys.just_pressed(KeyZ) {
        p.prone = !p.prone;
    }
    p.jog = keys.pressed(KeyQ);
    c.aim = mouse.pressed(MouseButton::Right);
    let scale = if c.aim { 0.0007 } else { 0.002 };
    p.yaw -= motion.delta.x * scale;
    p.pitch = (p.pitch - motion.delta.y * scale).clamp(-1.47, 1.47);
    let down = |k| keys.pressed(k) as u8 as f32;
    c.movement = vec2(down(KeyD) - down(KeyA), down(KeyS) - down(KeyW));
    c.duck = keys.pressed(ControlLeft) || keys.pressed(ShiftLeft);
    c.fire |= mouse.just_pressed(MouseButton::Left);
    c.reload |= keys.just_pressed(KeyR);
}
fn simulate(
    mut p: ResMut<Player>,
    mut c: ResMut<Controls>,
    mut map: ResMut<Range>,
    mut plate: Single<&mut Transform, With<scene::Moving>>,
    link: Option<ResMut<net::Client>>,
    mut commands: Commands,
    assets: Res<AssetServer>,
) {
    if !c.active && link.is_none() {
        return;
    }
    let input = net::Input {
        seq: 0,
        movement: c.movement.normalize_or_zero(),
        yaw: p.yaw,
        pitch: p.pitch,
        duck: c.duck,
        prone: p.prone,
        jog: p.jog,
        aim: c.aim,
        fire: c.fire,
        reload: c.reload,
        calibration: p.calibration,
    };
    let mut shots = vec![];
    c.elapsed += net::DT;
    let mut reports = 0;
    if let Some(mut link) = link {
        if link.error.is_some() {
            return;
        }
        match link.update(input, &mut p, &mut map) {
            Ok(events) => {
                reports = usize::from(link.predicted_fire);
                for e in events {
                    if e.shooter == link.id {
                        p.last = Some(e.shot);
                        if !link.predicted_ids.contains(&e.seq) {
                            reports += 1;
                        }
                    } else {
                        reports += 1;
                    }
                    shots.push((
                        e.shot,
                        Range::plate_x(e.tick as f32 * net::DT),
                        e.shooter == link.id,
                    ));
                }
                plate.translation = map.move_plate(link.tick as f32 * net::DT);
            }
            Err(err) => {
                c.marks.clear();
                p.last = None;
                link.others.clear();
                link.error = Some(err.to_string());
                return;
            }
        }
    } else {
        plate.translation = map.move_plate(c.elapsed);
        if let Some(shot) = input.apply(&mut p, &map) {
            reports += 1;
            shots.push((shot, plate.translation.x, true));
        }
    }
    let mut play = |path: &'static str| {
        commands.spawn((
            AudioPlayer::new(assets.load(path)),
            PlaybackSettings::DESPAWN,
        ));
    };
    if p.steps > 1.65 {
        p.steps = 0.;
        play(
            if (p.feet.x.abs() < 8. && (-106.0..2.).contains(&p.feet.z))
                || ((p.feet.x - 11.).abs() < 1.5 && (-16.5..2.5).contains(&p.feet.z))
            {
                "dirt.ogg"
            } else {
                "grass.ogg"
            },
        );
    }
    for _ in 0..reports {
        play("shot.ogg");
    }
    for (shot, plate_x, local) in shots {
        if let Some(h) = shot.hit {
            play(match h.name {
                "board" | "moving plate" => "metal.ogg",
                "trunk" | "post" | "timber" | "beam" | "backstop" => "wood.ogg",
                "brick" | "wall" | "lintel" => "stone.ogg",
                _ => "dirt.ogg",
            });
            if c.marks.len() >= 100 {
                c.marks.pop_front();
            }
            let mark = Impact::new(h, plate_x, local, c.elapsed);
            c.marks.push_back(mark);
        }
    }
    c.fire = false;
    c.reload = false;
}
fn display(
    link: Option<Res<net::Client>>,
    p: Res<Player>,
    c: Res<Controls>,
    map: Res<Range>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rifle: Single<&mut Transform, (With<scene::Rifle>, Without<Camera3d>)>,
    mut hud: Single<&mut Text, With<Hud>>,
    mut gizmos: Gizmos,
    time: Res<Time>,
) {
    camera.0.translation = p.eye();
    camera.0.rotation = p.rot();
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = 1.05 - 0.51 * p.ads;
        lens.near = 0.025;
    }
    let reload = (std::f32::consts::PI * p.reload.max(0.) / 1.5).sin();
    rifle.translation = p.weapon_offset();
    rifle.rotation = Quat::from_euler(EulerRot::XYZ, -0.5 * reload, 0., 0.6 * reload);
    let offset = p.rot() * p.barrel();
    if let Some(h) = map.ray(p.eye(), offset.normalize(), offset.length() + 0.04) {
        rifle.translation.z += (offset.length() - p.eye().distance(h.point) + 0.04).max(0.);
    }
    let mode = if p.calibration {
        "CALIBRATION"
    } else {
        "RECOIL"
    };
    let state = if p.reload > 0. {
        "RELOADING"
    } else if p.ammo == 0 {
        "EMPTY"
    } else {
        "SEMI"
    };
    let result = p.last.map_or(String::new(), |s| match s.hit {
        Some(h) => format!("{}  {:.2} m", h.name, s.eye.distance(h.point)),
        None => "miss".into(),
    });
    let help = if c.active {
        "WASD move   Q jog   Shift crouch   Z prone   RMB sights   LMB fire   R reload   C recoil   F inspect   T reset   Esc release"
    } else {
        "Click to enter the range"
    };
    hud.0 = format!(
        "  {mode}     {state}   {:02} / 20     {result}     {:.1} ms  \n  {help}  ",
        p.ammo,
        time.delta_secs() * 1000.
    );
    if let Some(link) = link {
        hud.0 = hud.0.replace("T reset   ", "");
        if link.retrying() {
            hud.0 = " Reconnecting… ".into();
        } else if let Some(err) = &link.error {
            hud.0 = format!(" Disconnected ({err})  •  Press Enter to rejoin ");
        } else if link.id == 0 {
            hud.0 = " Joining range… ".into();
        } else {
            hud.0.push_str(&format!(
                "\n  P{}  |  {} online  |  shot #{}  |  ack {:.0} ms  |  correction {:.3} m",
                link.id,
                link.others.len() + 1,
                link.last_event,
                link.ack_ms,
                link.correction
            ));
        }
    }
    for mark in &c.marks {
        let h = mark.hit;
        let point = mark.position(&map);
        gizmos.sphere(
            point + h.normal * 0.012,
            0.023,
            scene::color(if mark.local { 0xff4020 } else { 0x50caff }),
        );
        let age = c.elapsed - mark.confirmed;
        if age > 0.09 {
            continue;
        }
        let tint = match h.name {
            "board" | "moving plate" => 0xffcc66,
            "wall" | "brick" => 0xd8cdba,
            _ => 0xa78764,
        };
        for i in 0..8 {
            let angle = i as f32 * 2.4;
            gizmos.line(
                point,
                point + (h.normal + vec3(angle.sin(), angle.cos(), 0.)) * age * 3.,
                scene::color(tint),
            );
        }
    }
    if c.debug {
        for s in &map.0 {
            gizmos.cube(s.pose.with_scale(s.size), scene::color(0x66eac5));
        }
        if let Some(s) = p.last {
            gizmos.line(s.eye, s.aim, Color::WHITE);
            gizmos.line(
                s.muzzle,
                s.hit.map_or(s.end, |h| h.point),
                scene::color(0xffc435),
            );
            hud.0.push_str(&format!(
                "\n  Aim {:.2}   Muzzle {:.2}   Impact {:.2?}",
                s.aim,
                s.muzzle,
                s.hit.map(|h| h.point)
            ));
        }
    }
}

fn animate(
    p: Res<Player>,
    mut mag: Single<&mut Transform, With<scene::Magazine>>,
    mut flash: Single<&mut Visibility, With<scene::Flash>>,
) {
    let t = (1. - p.reload / 1.5).clamp(0., 1.);
    let down = (std::f32::consts::PI * t).sin().powi(3);
    mag.translation.y = -0.16 - down * 0.24;
    mag.rotation = Quat::from_rotation_x(-down * 0.32);
    **flash = if p.flash > 0.034 {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
}

#[derive(Component)]
struct Remote(u64);

fn remotes(
    link: Option<Res<net::Client>>,
    mut commands: Commands,
    mut existing: Query<(Entity, &Remote, &mut Transform)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    time: Res<Time>,
) {
    let Some(link) = link else { return };
    let blend = 1. - (-time.delta_secs() * 20.).exp();
    for (entity, id, mut transform) in &mut existing {
        if let Some(pose) = link.others.iter().find(|p| p.id == id.0) {
            transform.translation = transform.translation.lerp(pose.feet, blend);
            transform.rotation = transform
                .rotation
                .slerp(Quat::from_rotation_y(pose.yaw), blend);
            transform.scale.y += (pose.height / 1.75 - transform.scale.y) * blend;
        } else {
            commands.entity(entity).despawn();
        }
    }
    for pose in &link.others {
        if existing.iter().any(|(_, id, _)| id.0 == pose.id) {
            continue;
        }
        let uniform = materials.add(scene::color(0x485039));
        let dark = materials.add(scene::color(0x292c26));
        commands
            .spawn((
                Remote(pose.id),
                Transform::from_translation(pose.feet).with_scale(vec3(1., pose.height / 1.75, 1.)),
                Visibility::default(),
            ))
            .with_children(|body| {
                for x in [-0.13, 0.13] {
                    body.spawn((
                        Mesh3d(meshes.add(Capsule3d::new(0.11, 0.61))),
                        MeshMaterial3d(dark.clone()),
                        Transform::from_xyz(x, 0.42, 0.),
                    ));
                }
                body.spawn((
                    Mesh3d(meshes.add(Capsule3d::new(0.25, 0.36))),
                    MeshMaterial3d(uniform.clone()),
                    Transform::from_xyz(0., 1.1, 0.),
                ));
                body.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.16))),
                    MeshMaterial3d(uniform),
                    Transform::from_xyz(0., 1.59, 0.),
                ));
                body.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.09, 0.12, 0.82))),
                    MeshMaterial3d(dark),
                    Transform::from_xyz(0.2, 1.31, -0.36),
                ));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_plate_mark_tracks_the_original_contact() {
        let mut map = Range::layout();
        let original = map.move_plate(0.5);
        let hit = map
            .ray(original + vec3(0.18, 0., 1.), Vec3::NEG_Z, 2.)
            .unwrap();
        let now = map.move_plate(1.7);
        let mark = Impact::new(hit, original.x, false, 1.7);
        assert!(mark.position(&map).distance(now + vec3(0.18, 0., 0.05)) < 0.001);
        assert!((hit.point.x - original.x - 0.18).abs() < 0.001);
    }
}
