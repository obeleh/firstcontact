mod scene;
mod sim;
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
    marks: std::collections::VecDeque<Hit>,
}
fn main() {
    App::new()
        .insert_resource(ClearColor(scene::color(0xc3ced0)))
        .insert_resource(GlobalAmbientLight {
            brightness: 450.,
            ..default()
        })
        .insert_resource(Range::layout())
        .init_resource::<Player>()
        .init_resource::<Controls>()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "First Contact — Range".into(),
                ..default()
            }),
            ..default()
        }))
        .add_systems(Startup, scene::setup)
        .add_systems(PreUpdate, input.after(bevy::input::InputSystems))
        .add_systems(FixedUpdate, simulate)
        .add_systems(Update, display)
        .run();
}
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    window: Single<&Window>,
    mut cursor: Single<&mut CursorOptions>,
    mut p: ResMut<Player>,
    mut c: ResMut<Controls>,
) {
    use KeyCode::*;
    if !window.focused || keys.just_pressed(Escape) {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
        c.active = false;
        c.fire = false;
        c.reload = false;
        c.aim = false;
        c.movement = Vec2::ZERO;
        c.duck = false;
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
    if keys.just_pressed(KeyT) {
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
    }
    if keys.just_pressed(KeyF) {
        c.debug = !c.debug;
    }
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
    map: Res<Range>,
    time: Res<Time>,
    mut commands: Commands,
    assets: Res<AssetServer>,
) {
    if !c.active {
        return;
    }
    let dt = time.delta_secs();
    p.walk(&map, c.movement, c.duck, dt);
    let mut play = |path: &'static str| {
        commands.spawn((
            AudioPlayer::new(assets.load(path)),
            PlaybackSettings::DESPAWN,
        ));
    };
    if p.steps > 1.65 {
        p.steps = 0.;
        play(if p.feet.x.abs() < 8. {
            "dirt.ogg"
        } else {
            "grass.ogg"
        });
    }
    if let Some(shot) = p.tick(&map, c.fire, c.reload, dt) {
        play("shot.ogg");
        if let Some(h) = shot.hit {
            if h.name == "board" {
                play("metal.ogg");
            }
            if c.marks.len() >= 100 {
                c.marks.pop_front();
            }
            c.marks.push_back(h);
        }
    }
    c.fire = false;
    c.reload = false;
}
fn display(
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
        lens.fov = if c.aim { 0.54 } else { 1.05 };
        lens.near = 0.025;
    }
    rifle.translation = if c.aim {
        Vec3::ZERO
    } else {
        vec3(0.13, -0.085, 0.)
    };
    rifle.translation.z += p.flash;
    rifle.rotation = Quat::from_rotation_x(if p.reload > 0. { -0.55 } else { 0. });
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
        "WASD move   Shift crouch   RMB sights   LMB fire   R reload   C recoil   F inspect   T reset   Esc release"
    } else {
        "Click to enter the range"
    };
    hud.0 = format!(
        "  {mode}     {state}   {:02} / 20     {result}     {:.1} ms  \n  {help}  ",
        p.ammo,
        time.delta_secs() * 1000.
    );
    for hit in &c.marks {
        gizmos.sphere(
            hit.point + hit.normal * 0.012,
            0.023,
            scene::color(0xff4020),
        );
    }
    if c.debug {
        for s in &map.0 {
            gizmos.cube(s.pose.with_scale(s.size), scene::color(0x66eac5));
        }
        if let Some(s) = p.last {
            gizmos.line(s.eye, s.aim, Color::WHITE);
            gizmos.line(
                s.muzzle,
                s.hit.map_or(s.aim, |h| h.point),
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
