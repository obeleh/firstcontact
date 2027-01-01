//! Recording and playing demos (see `demo.rs`).
//!
//! F10 records your own game during a match. Offline it plays the newest
//! demo. A demo is a [`net::Client`] fed from the file, so the rest of the
//! game draws and sounds it as live play. This module supplies what the
//! session does not know: the player's aim on every drawn frame, their
//! goggles, light and scoreboard, and the viewer's own controls.
use super::{
    Controls, Stance, binoculars, capture_cursor, flashlight, frag, grenade_audio, hud_style,
    killcam, kit, main_menu, muzzle_flash, night_vision, scene, settings, theater, watch,
};
use crate::client::hud_style::Button;
use crate::net::{self, demo::Seat};
use crate::replay::SPEEDS;
use crate::sim::{Player, Range};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::window::CursorOptions;

/// Seconds the arrow keys skip.
const SKIP: f32 = 5.;
/// The place of 1x in [`SPEEDS`].
const NORMAL: usize = 2;

/// A demo ready to play: the session, its map, the player and their state.
pub type Loaded = Box<(net::Client, Range, Player, Seat)>;

#[derive(Resource)]
pub struct DemoView {
    pub open: bool,
    /// A demo to start playing.
    pub request: Option<Loaded>,
    paused: bool,
    speed: usize,
    pub hide: watch::Hide,
    overlay: bool,
    seat: Seat,
    /// The camera flies free of the recorded player.
    free: bool,
    /// Its place and (yaw, pitch), once it has left their eyes.
    place: Option<(Vec3, Vec2)>,
    /// This frame's flight: right, up and forward, and how far to turn.
    steer: Vec3,
    turn: Vec2,
    fast: bool,
    /// The viewer wants the killcam.
    killcam: bool,
    /// The map and player from before, and whether the main menu was open.
    restore: Option<(Range, Player, bool)>,
    /// The viewer's real keys and buttons, away while the game sees the
    /// recorded ones.
    away: Option<(ButtonInput<KeyCode>, ButtonInput<MouseButton>)>,
    keys: ButtonInput<KeyCode>,
    mouse: ButtonInput<MouseButton>,
    /// While recording, keys pressed since the last tick.
    pressed: Seat,
}

impl Default for DemoView {
    fn default() -> Self {
        Self {
            open: false,
            request: None,
            paused: false,
            speed: NORMAL,
            hide: watch::Hide::default(),
            overlay: false,
            seat: Seat::default(),
            free: false,
            place: None,
            steer: Vec3::ZERO,
            turn: Vec2::ZERO,
            fast: false,
            killcam: false,
            restore: None,
            away: None,
            keys: default(),
            mouse: default(),
            pressed: Seat::default(),
        }
    }
}

impl DemoView {
    /// Whether a killcam may run: always in live play. The free camera shows
    /// the present, which a killcam would replace.
    pub fn killcam(&self) -> bool {
        !self.open || self.killcam && !self.free
    }

    /// Whether every player's name and health show. Never in live play.
    pub fn overlay(&self) -> bool {
        self.open && self.overlay
    }

    /// Plays `request` as soon as the game is up.
    pub fn starting(request: Option<Loaded>) -> Self {
        Self {
            request,
            ..default()
        }
    }
}

/// Opens the demo at `path`, or says why it cannot be played.
pub fn load(path: &std::path::Path) -> Result<Loaded, String> {
    net::demo::Demo::open(path)
        .map_err(|e| e.to_string())
        .and_then(|demo| net::Client::play_demo(demo).map_err(|e| e.to_string()))
        .map(Box::new)
        .map_err(|e| format!("Cannot play this demo: {e}."))
}

/// What a jump to another moment must forget.
type Scene<'w> = (
    ResMut<'w, Controls>,
    ResMut<'w, frag::Grenades>,
    ResMut<'w, muzzle_flash::MuzzleFlashes>,
    ResMut<'w, killcam::Killcam>,
);

fn forget(scene: &mut Scene, commands: &mut Commands) {
    commands.queue(frag::forget);
    let elapsed = scene.0.elapsed;
    *scene.0 = Controls {
        active: true,
        elapsed,
        ..default()
    };
    *scene.1 = default();
    scene.2.clear_all_remotes();
    scene.2.clear_local();
    *scene.3 = default();
}

/// Starts a requested demo and answers the viewer's keys. Then hides those
/// keys from the game, which sees the recorded player's instead. Runs before
/// everything else that reads input.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn control(
    mut commands: Commands,
    mut view: ResMut<DemoView>,
    link: Option<ResMut<net::Client>>,
    (mut map, mut p): (ResMut<Range>, ResMut<Player>),
    mut scene: Scene,
    (mut keys, mut mouse): (
        ResMut<ButtonInput<KeyCode>>,
        ResMut<ButtonInput<MouseButton>>,
    ),
    mut time: ResMut<Time<Virtual>>,
    mut prefs: ResMut<settings::Settings>,
    motion: Res<AccumulatedMouseMotion>,
    mut menu: ResMut<main_menu::MainMenu>,
    timeline: Single<(hud_style::PointerState, &RelativeCursorPosition), With<Timeline>>,
    mut cursor: Single<(&Window, &mut CursorOptions)>,
) {
    let view = &mut *view;
    if let Some(loaded) = view.request.take() {
        let (session, world, player, seat) = *loaded;
        let old = (
            std::mem::replace(&mut *map, world),
            std::mem::replace(&mut *p, player),
            menu.open,
        );
        view.restore.get_or_insert(old);
        (view.open, view.paused, view.speed) = (true, false, NORMAL);
        (view.seat, view.hide, view.overlay) = (seat, default(), false);
        (view.free, view.place) = (false, None);
        forget(&mut scene, &mut commands);
        menu.open = false;
        time.unpause();
        time.set_relative_speed(SPEEDS[NORMAL]);
        commands.insert_resource(session);
        view.away = Some((std::mem::take(&mut *keys), std::mem::take(&mut *mouse)));
        return;
    }
    if !view.open {
        return;
    }
    let real = std::mem::take(&mut *keys);
    let buttons = std::mem::take(&mut *mouse);
    let playing = link.filter(|l| l.demo_ticks().is_some() && l.error.is_none());
    let Some(mut link) = playing.filter(|_| !real.just_pressed(KeyCode::Escape)) else {
        // Put the offline game back as it was.
        capture_cursor(&mut cursor.1, false);
        view.open = false;
        (view.free, view.place) = (false, None);
        commands.remove_resource::<net::Client>();
        forget(&mut scene, &mut commands);
        *scene.0 = default();
        if let Some((world, player, was_menu)) = view.restore.take() {
            (*map, *p, menu.open) = (world, player, was_menu);
        }
        time.unpause();
        time.set_relative_speed(SPEEDS[NORMAL]);
        // The Escape that ended it must not reach the game.
        view.away = Some((real, buttons));
        return;
    };
    let (now, end) = link.demo_ticks().unwrap_or_default();
    let ended = now >= end || link.demo_error().is_some();
    let skip = (SKIP / net::DT) as u64;
    let mut jump = None;
    if real.just_pressed(KeyCode::Space) {
        if ended {
            jump = Some(0);
        }
        view.paused = !view.paused && !ended;
    }
    if real.just_pressed(KeyCode::ArrowUp) {
        view.speed = (view.speed + 1).min(SPEEDS.len() - 1);
    }
    if real.just_pressed(KeyCode::ArrowDown) {
        view.speed = view.speed.saturating_sub(1);
    }
    if real.just_pressed(KeyCode::ArrowLeft) {
        jump = Some(now.saturating_sub(skip));
    }
    if real.just_pressed(KeyCode::ArrowRight) {
        jump = Some((now + skip).min(end));
    }
    view.hide.control(&real);
    view.overlay ^= real.just_pressed(KeyCode::KeyO);
    if real.just_pressed(KeyCode::KeyK) {
        prefs.toggle_playback_killcam();
    }
    view.killcam = prefs.playback_killcam();
    if real.just_pressed(KeyCode::KeyC) {
        view.free = !view.free;
        view.place = None;
    }
    let axis = |minus, plus| {
        f32::from(u8::from(real.pressed(plus))) - f32::from(u8::from(real.pressed(minus)))
    };
    view.steer = vec3(
        axis(KeyCode::KeyA, KeyCode::KeyD),
        axis(KeyCode::KeyQ, KeyCode::KeyE),
        axis(KeyCode::KeyS, KeyCode::KeyW),
    );
    view.fast = real.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    // The free camera has the mouse, except while the right button asks for
    // the pointer.
    let steering = view.free && cursor.0.focused && !buttons.pressed(MouseButton::Right);
    capture_cursor(&mut cursor.1, steering);
    view.turn = if steering { motion.delta } else { Vec2::ZERO };
    // The hidden pointer may still lie over the timeline.
    if !steering
        && timeline.0.just_pressed()
        && let Some(at) = timeline.1.normalized
    {
        jump = Some(((at.x + 0.5).clamp(0., 1.) * end as f32) as u64);
    }
    if let Some(tick) = jump {
        forget(&mut scene, &mut commands);
        match link.seek_demo(tick, &mut p, &mut map) {
            Ok(seat) => view.seat = seat,
            Err(e) => link.error = Some(e.to_string()),
        }
    }
    let ended = ended && jump.is_none_or(|tick| tick >= end);
    if view.paused || ended {
        time.pause();
    } else {
        time.unpause();
    }
    time.set_relative_speed(SPEEDS[view.speed]);

    // The game sees the recorded player's keys, and the viewer's own for
    // the window, screenshots and the scoreboard.
    view.keys.clear();
    view.mouse.clear();
    let mut hold = |key, down| {
        if down {
            view.keys.press(key);
        } else {
            view.keys.release(key);
        }
    };
    for key in [KeyCode::F11, KeyCode::F12] {
        hold(key, real.pressed(key));
    }
    let seat = view.seat;
    if let Some(key) = prefs.scoreboard_key() {
        hold(key, seat.scoreboard || prefs.scoreboard_held(&real));
    }
    hold(KeyCode::Space, seat.skip);
    for (button, down) in [MouseButton::Left, MouseButton::Right]
        .into_iter()
        .zip(seat.clicks)
    {
        if down {
            view.mouse.press(button);
        } else {
            view.mouse.release(button);
        }
    }
    keys.clone_from(&view.keys);
    mouse.clone_from(&view.mouse);
    view.away = Some((real, buttons));
}

/// Gives the viewer's keys back before the next frame's are read.
pub fn give_back(
    mut view: ResMut<DemoView>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    if view.away.is_some()
        && let Some((real, buttons)) = view.away.take()
    {
        *keys = real;
        *mouse = buttons;
    }
}

/// Notes keys pressed for less than a tick, for the demo being recorded.
pub fn listen(
    mut view: ResMut<DemoView>,
    link: Option<Res<net::Client>>,
    prefs: Res<settings::Settings>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
) {
    if !link.is_some_and(|l| l.recording_demo()) {
        return;
    }
    let seat = &mut view.pressed;
    seat.scoreboard |= prefs.scoreboard_held(&keys);
    seat.skip |= keys.any_pressed([KeyCode::Space, KeyCode::Escape]);
    seat.clicks[0] |= mouse.pressed(MouseButton::Left);
    seat.clicks[1] |= mouse.pressed(MouseButton::Right);
}

/// Before each tick, hands the player's own state to the demo being
/// recorded, or takes it from the one being played.
#[allow(clippy::too_many_arguments)]
pub fn sit(
    mut view: ResMut<DemoView>,
    link: Option<ResMut<net::Client>>,
    mut c: ResMut<Controls>,
    goggles: Res<night_vision::NightVision>,
    mut torch: ResMut<flashlight::Flashlight>,
    mut glasses: ResMut<binoculars::Binoculars>,
) {
    let pin = std::mem::take(&mut c.pin);
    let Some(mut link) = link else {
        return;
    };
    if link.recording_demo() {
        let pressed = std::mem::take(&mut view.pressed);
        link.sit(Seat {
            active: c.active,
            stance: c.stance as u8,
            semi: c.semi,
            aim: c.aim.active,
            held: c.held,
            goggles: goggles.enabled,
            torch: torch.on,
            spread: torch.spread,
            zoom: glasses.zoom as u8,
            pin,
            ..pressed
        });
    }
    if !view.open {
        return;
    }
    if let Some(seat) = link.demo_seat() {
        view.seat = seat;
        if seat.pin {
            grenade_audio::pin(&mut c);
        }
    }
    let seat = view.seat;
    c.active = seat.active;
    c.stance = match seat.stance {
        0 => Stance::Standing,
        1 => Stance::Crouched,
        _ => Stance::Prone,
    };
    (c.semi, c.aim.active, c.held) = (seat.semi, seat.aim, seat.held);
    (torch.on, torch.spread) = (seat.torch, seat.spread);
    glasses.zoom = seat.zoom.into();
}

/// Records where the player aims on this drawn frame, or aims there.
pub fn look(
    view: Res<DemoView>,
    link: Option<ResMut<net::Client>>,
    fixed: Res<Time<Fixed>>,
    map: Res<Range>,
    mut goggles: ResMut<night_vision::NightVision>,
    mut p: ResMut<Player>,
) {
    let Some(mut link) = link else {
        return;
    };
    let overstep = fixed.overstep_fraction();
    if link.recording_demo() {
        link.note_look(overstep, vec2(p.yaw, p.pitch));
    }
    // The goggles stay with the player when the camera leaves them.
    if view.open && goggles.enabled != (view.seat.goggles && !view.free) {
        goggles.toggle(night_vision::scene_brightness(&map, p.eye()));
    }
    if view.open
        && p.health.hp > 0
        && let Some(aim) = link.demo_look(overstep)
    {
        (p.yaw, p.pitch) = (aim.x, aim.y);
    }
}

/// Flies the free camera, after the player's view and before anything reads
/// it. It moves in real time, so it also flies while the demo is paused.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn fly(
    mut view: ResMut<DemoView>,
    link: Option<Res<net::Client>>,
    p: Res<Player>,
    c: Res<Controls>,
    prefs: Res<settings::Settings>,
    fixed: Res<Time<Fixed>>,
    time: Res<Time<Real>>,
    mut watch: ResMut<watch::Watch>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rig: Query<
        &mut Visibility,
        (
            Or<(With<scene::Rifle>, With<scene::Reticle>)>,
            Without<kit::LocalShadowBody>,
        ),
    >,
    mut shadow: Single<&mut Visibility, With<kit::LocalShadowBody>>,
) {
    let Some(link) = link.filter(|_| view.open && view.free) else {
        if watch.loose.is_some() {
            watch.loose = None;
            shadow.set_if_neq(Visibility::Inherited);
        }
        return;
    };
    let (at, look) = view.place.unwrap_or_else(|| {
        let (yaw, pitch, _) = camera.0.rotation.to_euler(EulerRot::YXZ);
        // Behind their shoulder rather than inside their head.
        let back = camera.0.rotation * vec3(0., 0.25, 1.8);
        (camera.0.translation + back, vec2(yaw, pitch))
    });
    let look = watch::turned(look, view.turn, &prefs);
    let speed = watch::FLY * if view.fast { watch::FAST } else { 1. };
    let dt = time.delta_secs().min(0.1);
    let at = watch::fly(at, look, view.steer, speed, dt);
    view.place = Some((at, look));
    *camera.0 = Transform::from_translation(at).with_rotation(watch::heading(look));
    if let Projection::Perspective(lens) = &mut *camera.1 {
        lens.fov = 1.05;
    }
    for mut visibility in &mut rig {
        visibility.set_if_neq(Visibility::Hidden);
    }
    // Their body casts its own shadow now.
    shadow.set_if_neq(Visibility::Hidden);
    let mut own = net::Pose::of(link.id, &p);
    // As smoothly between ticks as their own view moves.
    own.feet += c.view.eye(p.eye(), fixed.overstep_fraction()) - p.eye();
    watch.loose = Some(own);
}

/// F10 starts and stops a demo during a match, and plays the newest one
/// while offline.
#[allow(clippy::too_many_arguments)]
pub fn record(
    keys: Res<ButtonInput<KeyCode>>,
    link: Option<ResMut<net::Client>>,
    prefs: Res<settings::Settings>,
    browser: Res<super::browser::Browser>,
    controls: Res<Controls>,
    watch: Res<watch::Watch>,
    mut view: ResMut<DemoView>,
    mut theater: ResMut<theater::Theater>,
) {
    let pressed = keys.just_pressed(KeyCode::F10);
    let Some(mut link) = link else {
        let busy = prefs.open || browser.open || controls.feedback || watch.open || view.open;
        if pressed && !busy && view.request.is_none() {
            // Without a demo, or with one that fails, the menu says so.
            theater.show(settings::replays_dir());
            if theater.choose_newest_demo()
                && let Some(theater::Chosen::Demo(demo)) = theater.watch(false)
            {
                view.request = Some(demo);
            }
        }
        return;
    };
    if link.demo_ticks().is_some() {
        return;
    }
    if link.error.is_some() || pressed && link.recording_demo() {
        if let Some(result) = link.stop_demo() {
            let notice = match result {
                Ok(path) => format!("Saved demo replays/{}.", name(&path)),
                Err(e) => format!("The demo could not be saved: {e}"),
            };
            link.chat_log().notice(notice);
        }
    } else if pressed && link.id != 0 && link.map_switching().is_none() {
        let notice = match settings::replays_dir()
            .ok_or_else(|| std::io::Error::other("no folder beside the game"))
            .and_then(|dir| link.start_demo(&dir, crate::version()))
        {
            Ok(path) => format!("Recording demo replays/{}. F10 stops.", name(&path)),
            Err(e) => format!("Cannot record a demo: {e}"),
        };
        link.chat_log().notice(notice);
    }
}

fn name(path: &std::path::Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Status;
#[derive(Component)]
pub struct Timeline;
#[derive(Component)]
pub struct Played;
/// The keys, which differ while the camera flies.
#[derive(Component)]
pub struct Keys;

const KEYS: &str = "SPACE pause  UP/DOWN speed  LEFT/RIGHT 5 s  C free camera  ESC leave";

pub fn setup(mut commands: Commands) {
    let text = |size, color| {
        (
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(scene::color(color)),
        )
    };
    commands
        .spawn((
            Panel,
            GlobalZIndex(40),
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                left: percent(50.),
                bottom: px(52),
                margin: UiRect::left(px(-350)),
                width: px(700),
                padding: UiRect::axes(px(hud_style::PAD_X), px(8)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|card| {
            card.spawn((Status, Text::new(""), text(14., hud_style::TEXT_PRIMARY)));
            card.spawn((
                Button,
                Timeline,
                RelativeCursorPosition::default(),
                Node {
                    width: percent(100.),
                    height: px(12),
                    ..default()
                },
                BackgroundColor(Color::srgba(1., 1., 1., 0.12)),
            ))
            .with_child((
                Played,
                Node {
                    width: percent(0.),
                    height: percent(100.),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.49, 0.77, 0.63, 0.55)),
            ));
            card.spawn((Keys, Text::new(KEYS), text(11., hud_style::TEXT_MUTED)));
        });
}

fn clock(ticks: u64) -> String {
    let s = (ticks as f32 * net::DT) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn hud(
    view: Res<DemoView>,
    link: Option<Res<net::Client>>,
    mut panel: Single<&mut Node, (With<Panel>, Without<Played>)>,
    mut status: Single<&mut Text, (With<Status>, Without<Keys>)>,
    mut hint: Single<&mut Text, (With<Keys>, Without<Status>)>,
    mut played: Single<&mut Node, (With<Played>, Without<Panel>)>,
) {
    let shown = link
        .as_ref()
        .filter(|_| view.open)
        .and_then(|l| Some((l, l.demo_ticks()?, l.demo_about()?)));
    let Some((link, (now, end), about)) = shown else {
        if panel.display != Display::None {
            panel.display = Display::None;
        }
        return;
    };
    panel.display = Display::Flex;
    played.width = percent(100. * now as f32 / end.max(1) as f32);
    let state = if let Some(error) = link.demo_error() {
        error
    } else if now >= end {
        "END"
    } else if view.paused {
        "PAUSED"
    } else {
        "PLAYING"
    };
    let line = format!(
        "DEMO   {}  {}   {} / {}   {}x   {state}{}{}",
        about.map,
        about.mode.label(),
        clock(now),
        clock(end),
        SPEEDS[view.speed],
        if view.free { "   FREE CAMERA" } else { "" },
        if view.killcam() { "   KILLCAM ON" } else { "" },
    );
    let help = if view.free {
        format!(
            "{}\nSPACE pause  C back  H {} HUD  O {} names  ESC leave",
            watch::FLY_KEYS,
            watch::verb(!view.hide.hud),
            watch::verb(view.overlay)
        )
    } else {
        format!("{KEYS}\n{}", view.hide.keys(view.killcam, view.overlay))
    };
    if hint.0 != help {
        hint.0 = help;
    }
    if status.0 != line {
        status.0 = line;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_never_shows_in_live_play() {
        let mut view = DemoView {
            overlay: true,
            ..default()
        };
        assert!(!view.overlay());
        view.open = true;
        assert!(view.overlay());
    }

    #[test]
    fn a_demo_shows_the_killcam_only_when_asked_for_and_never_in_the_free_camera() {
        let mut view = DemoView::default();
        assert!(view.killcam(), "live play always has it");
        view.open = true;
        assert!(!view.killcam());
        assert!(
            view.hide
                .keys(view.killcam, false)
                .contains("K show killcam")
        );
        view.killcam = true;
        assert!(view.killcam());
        assert!(
            view.hide
                .keys(view.killcam, false)
                .contains("K hide killcam")
        );
        view.free = true;
        assert!(!view.killcam());
    }
}
