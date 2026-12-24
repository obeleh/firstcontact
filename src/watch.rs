//! Watching a recording in the game world (#255). The Replays menu hands
//! over an opened file; its map replaces the offline one until the viewer
//! leaves, and every soldier moves as recorded. The camera looks through
//! one player's eyes, or circles where they fell. The recording player is
//! watched first; a left or right click changes player.
//!
//! Space plays or pauses, Up and Down change the speed, Left and Right
//! skip five seconds and a click on the timeline jumps there. Esc leaves.
use super::{Controls, hud_style, killcam, scene, spectate, theater};
use crate::net::{self, Pose};
use crate::replay::{MarkerKind, Playback, Replay, ReplayError};
use crate::sim::{Level, Range};
use bevy::{prelude::*, ui::RelativeCursorPosition};

/// Seconds the arrow keys skip.
const SKIP: f32 = 5.;

#[derive(Resource, Default)]
pub struct Watch {
    /// A recording is being watched.
    pub open: bool,
    /// Watching ended this frame, so the key that ended it must not reach
    /// the game.
    pub just_closed: bool,
    /// A recording the Replays menu asked to watch.
    pub request: Option<Replay>,
    playback: Option<Playback>,
    /// The player whose eyes the camera is in.
    eyes: Option<u64>,
    /// Every soldier under the playhead.
    poses: Vec<Pose>,
    /// Why playback stopped early.
    error: Option<String>,
    /// The map in play before watching, to put back afterwards.
    restore: Option<Range>,
}

/// The map a recording was made on, or why it cannot be shown here.
pub fn level(replay: &Replay) -> Result<Level, String> {
    net::parse_level(&replay.header.map)
        .ok_or_else(|| format!("This game has no map called {}.", replay.header.map))
}

impl Watch {
    fn start(&mut self, replay: Replay) {
        self.eyes = Some(replay.header.me);
        self.playback = Some(Playback::new(replay));
        self.poses.clear();
        self.error = None;
        self.open = true;
        self.refresh();
    }

    /// Moves the playhead on by `dt` seconds of real time and reads the
    /// soldiers under it.
    pub fn advance(&mut self, dt: f32) {
        if let Some(playback) = &mut self.playback {
            playback.advance(dt);
        }
        self.refresh();
    }

    fn refresh(&mut self) {
        let Some(playback) = &mut self.playback else {
            return;
        };
        match playback.frame() {
            Ok(frame) => self.poses.clone_from(&frame.poses),
            Err(e) => self.fail(e),
        }
        // Stay with a player who went down, to see where they fell; find
        // someone else when they leave the match.
        if self
            .eyes
            .is_none_or(|id| !self.poses.iter().any(|p| p.id == id))
        {
            self.look(0);
        }
    }

    fn fail(&mut self, e: ReplayError) {
        if let Some(playback) = &mut self.playback {
            playback.paused = true;
        }
        self.error = Some(format!("Playback stopped: {e}."));
    }

    /// Looks through the next living player `step` places on, in the order
    /// they appear in the recording.
    pub fn look(&mut self, step: isize) {
        let squad: Vec<_> = self.poses.iter().map(|p| (p.id, p.alive())).collect();
        if let Some(next) = spectate::pick(&squad, self.eyes, step) {
            self.eyes = Some(next);
        }
    }

    /// The soldiers to draw and the one whose eyes the camera is in, which
    /// is hidden; `None` when nothing is being watched.
    pub fn shown(&self) -> Option<(&[Pose], Option<u64>)> {
        self.playback.as_ref()?;
        let eyes = self
            .eyes
            .filter(|id| self.poses.iter().any(|p| p.id == *id && p.alive()));
        Some((&self.poses, eyes))
    }

    fn stop(&mut self) {
        *self = Self {
            just_closed: true,
            restore: self.restore.take(),
            ..default()
        };
    }
}

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Status;
#[derive(Component)]
pub struct Caption;
/// The clickable timeline.
#[derive(Component)]
pub struct Timeline;
/// The played part of the timeline.
#[derive(Component)]
pub struct Played;
/// A kill, death or round start on the timeline.
#[derive(Component)]
pub struct Marker;

fn marker_color(kind: MarkerKind) -> Color {
    scene::color(match kind {
        MarkerKind::Kill => 0x7cc4a0,
        MarkerKind::Death => 0xe0564a,
        MarkerKind::RoundStart => 0xffae53,
        MarkerKind::MatchOver => 0xd3ebde,
    })
}

fn text(size: f32, color: u32) -> impl Bundle {
    (
        Text::new(""),
        TextFont {
            font_size: size,
            ..default()
        },
        TextColor(scene::color(color)),
    )
}

pub fn setup(mut commands: Commands) {
    commands
        .spawn((
            Panel,
            RelativeCursorPosition::default(),
            GlobalZIndex(40),
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                left: percent(50.),
                top: px(16),
                margin: UiRect::left(px(-380)),
                width: px(760),
                padding: UiRect::axes(px(hud_style::PAD_X), px(10)),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(hud_style::PANEL_BG),
            hud_style::panel_outline(hud_style::BORDER_NORMAL),
        ))
        .with_children(|card| {
            card.spawn((Status, text(14., hud_style::TEXT_PRIMARY)));
            card.spawn((Caption, text(18., hud_style::TEXT_PRIMARY)));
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
            card.spawn(text(12., hud_style::TEXT_MUTED))
                .insert(Text::new(
                    "SPACE pause   UP/DOWN speed   LEFT/RIGHT 5 s   click bar: jump   \
                 click view: next player   ESC leave",
                ));
        });
}

/// Starts a requested recording, answers the controls, moves the playhead
/// and puts the camera in the watched player's eyes. Runs after the normal
/// view and before the soldiers are posed.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    mut watch: ResMut<Watch>,
    mut map: ResMut<Range>,
    mut c: ResMut<Controls>,
    overlays: (Res<theater::Theater>, Res<super::settings::Settings>),
    input: (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    time: Res<Time>,
    panel: Single<&RelativeCursorPosition, With<Panel>>,
    timeline: Single<(&Interaction, &RelativeCursorPosition), With<Timeline>>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rig: Query<&mut Visibility, Or<(With<scene::Rifle>, With<scene::Reticle>)>>,
) {
    let (keys, mouse) = input;
    watch.just_closed = false;
    if let Some(replay) = watch.request.take() {
        let Ok(level) = level(&replay) else {
            return;
        };
        if watch.restore.is_none() {
            watch.restore = Some(std::mem::replace(&mut *map, level.build()));
        } else if map.3 != level {
            *map = level.build();
        }
        watch.start(replay);
    }
    if !watch.open {
        if let Some(old) = watch.restore.take() {
            *map = old;
        }
        return;
    }
    // The Replays menu and the settings take the keys while they are open.
    let (theater, prefs) = overlays;
    if !(theater.open || theater.just_closed || prefs.open) {
        if keys.just_pressed(KeyCode::Escape) {
            watch.stop();
            c.listener = None;
            return;
        }
        if let Some(playback) = &mut watch.playback {
            let now = playback.time();
            if keys.just_pressed(KeyCode::Space) {
                playback.toggle_pause();
            }
            if keys.just_pressed(KeyCode::ArrowUp) {
                playback.faster();
            }
            if keys.just_pressed(KeyCode::ArrowDown) {
                playback.slower();
            }
            if keys.just_pressed(KeyCode::ArrowLeft) {
                playback.seek(now - SKIP);
            }
            if keys.just_pressed(KeyCode::ArrowRight) {
                playback.seek(now + SKIP);
            }
            if let (Interaction::Pressed, Some(at)) = (timeline.0, timeline.1.normalized) {
                playback.seek((at.x + 0.5) * playback.duration());
            }
        }
        if !panel.cursor_over() {
            if mouse.just_pressed(MouseButton::Left) {
                watch.look(1);
            } else if mouse.just_pressed(MouseButton::Right) {
                watch.look(-1);
            }
        }
    }
    watch.advance(time.delta_secs());
    for mut visibility in &mut rig {
        visibility.set_if_neq(Visibility::Hidden);
    }
    let Some(eyes) = watch.eyes else {
        c.listener = None;
        return;
    };
    let orbit = time.elapsed_secs() * 0.4;
    if let Some(view) = killcam::view(&map, &watch.poses, eyes, orbit) {
        *camera.0 = view;
        if let Projection::Perspective(lens) = &mut *camera.1 {
            lens.fov = 1.05;
        }
    }
    c.listener = watch
        .poses
        .iter()
        .find(|pose| pose.id == eyes)
        .map(killcam::soldier);
}

/// `12:05`.
fn clock(seconds: f32) -> String {
    let s = seconds.max(0.) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn hud(
    mut commands: Commands,
    mut watch: ResMut<Watch>,
    mut panel: Single<&mut Node, (With<Panel>, Without<Played>)>,
    mut status: Single<&mut Text, (With<Status>, Without<Caption>)>,
    mut caption: Single<(&mut Text, &mut TextColor), (With<Caption>, Without<Status>)>,
    mut played: Single<&mut Node, (With<Played>, Without<Panel>)>,
    timeline: Single<Entity, With<Timeline>>,
    markers: Query<Entity, With<Marker>>,
    mut built: Local<bool>,
) {
    panel.display = if watch.open {
        Display::Flex
    } else {
        Display::None
    };
    let watch = &mut *watch;
    let Some(playback) = &mut watch.playback else {
        if *built {
            for marker in &markers {
                commands.entity(marker).despawn();
            }
            *built = false;
        }
        return;
    };
    let duration = playback.duration().max(f32::EPSILON);
    if !*built {
        *built = true;
        let found = playback.markers().map(<[_]>::to_vec);
        match found {
            Ok(found) => {
                commands.entity(*timeline).with_children(|bar| {
                    for marker in found {
                        bar.spawn((
                            Marker,
                            Node {
                                position_type: PositionType::Absolute,
                                left: percent(100. * marker.time / duration),
                                width: px(3),
                                height: percent(100.),
                                ..default()
                            },
                            BackgroundColor(marker_color(marker.kind)),
                        ));
                    }
                });
            }
            Err(e) => watch.error = Some(format!("Playback stopped: {e}.")),
        }
    }
    played.width = percent(100. * playback.time() / duration);
    let header = playback.header();
    let state = if playback.paused { "PAUSED" } else { "PLAYING" };
    status.0 = format!(
        "REPLAY   {}  {}   {} / {}   {}x   {state}",
        header.map,
        header.mode.label(),
        clock(playback.time()),
        clock(playback.duration()),
        playback.speed()
    );
    if let Some(error) = &watch.error {
        caption.0.0.clone_from(error);
        caption.1.0 = scene::color(0xffae53);
        return;
    }
    let pose = watch
        .eyes
        .and_then(|id| watch.poses.iter().find(|p| p.id == id));
    let line = match (watch.eyes, playback.scores()) {
        (Some(id), Ok(scores)) => scores
            .iter()
            .find(|s| s.id == id)
            .map(|score| spectate::caption(score, pose)),
        _ => None,
    };
    caption.0.0 = line.unwrap_or_else(|| "Nobody in view".into());
    caption.1.0 = scene::color(hud_style::TEXT_PRIMARY);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{GameMode, Score};
    use crate::replay::{Frame, Header, Recorder};
    use crate::sim::Player;
    use bevy::prelude::default;
    use std::path::PathBuf;

    const ME: u64 = 7;

    fn pose(id: u64, x: f32, alive: bool) -> Pose {
        let mut pose = Pose::of(
            id,
            &Player {
                feet: vec3(x, 0., 0.),
                ..default()
            },
        );
        pose.hp = if alive { 100 } else { 0 };
        pose
    }

    /// A recording of two seconds: the recording player walks along x and
    /// goes down after one second; player 9 stands still.
    fn recording() -> (PathBuf, Replay) {
        let dir = std::env::temp_dir().join(format!("fc-watch-{}", getrandom::u64().unwrap()));
        let mut rec = Recorder::create(
            &dir,
            Header {
                game_version: "0.123.0".into(),
                map: "Embassy".into(),
                mode: GameMode::Deathmatch,
                started: 1_798_065_665,
                me: ME,
            },
        )
        .unwrap();
        for tick in 0..128 {
            rec.record(Frame {
                tick: 1000 + tick,
                poses: vec![pose(ME, tick as f32, tick < 64), pose(9, -5., true)],
                scores: (tick == 0).then(|| {
                    vec![Score {
                        id: ME,
                        name: "Sjuul".into(),
                        ..default()
                    }]
                }),
                ..default()
            })
            .unwrap();
        }
        let path = rec.finish().unwrap();
        (dir, Replay::open(&path).unwrap())
    }

    #[test]
    fn plays_the_recording_through_the_recording_players_eyes_then_their_fall() {
        let (dir, replay) = recording();
        assert_eq!(level(&replay), Ok(Level::Embassy));
        let mut watch = Watch::default();
        assert!(watch.shown().is_none());
        watch.start(replay);
        let (poses, eyes) = watch.shown().unwrap();
        assert_eq!(poses.len(), 2);
        assert_eq!(eyes, Some(ME), "the recording player's body is hidden");
        watch.advance(0.5);
        let me = |w: &Watch| w.poses.iter().find(|p| p.id == ME).unwrap().feet.x;
        assert_eq!(me(&watch), 32.);
        // Once down the body shows and the camera stays to see where it fell.
        watch.advance(1.);
        assert!(watch.shown().unwrap().1.is_none());
        assert_eq!(watch.eyes, Some(ME));
        // A click moves to the next living player; the fallen one is skipped
        // on the way back round.
        watch.look(1);
        assert_eq!(watch.eyes, Some(9));
        watch.look(1);
        assert_eq!(watch.eyes, Some(9));
        // Seeking back shows the recording player alive again.
        watch.playback.as_mut().unwrap().seek(0.25);
        watch.advance(0.);
        assert_eq!(me(&watch), 16.);
        watch.stop();
        assert!(!watch.open && watch.just_closed && watch.shown().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_map_this_game_lacks_is_refused_with_its_name() {
        let (dir, mut replay) = recording();
        replay.header.map = "Atlantis".into();
        assert_eq!(
            level(&replay),
            Err("This game has no map called Atlantis.".into())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
