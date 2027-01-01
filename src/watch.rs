//! Watching a recording in the game world (#255). The Replays menu hands
//! over an opened file; its map replaces the offline one until the viewer
//! leaves, and every soldier moves as recorded. The camera looks through
//! one player's eyes, with the crosshair on their aim, or circles where
//! they fell. The recording player is watched first; a left or right
//! click changes player. Shots flash,
//! streak and mark where they land, heard from the watched player, and
//! grenades, smoke and doors follow the recording.
//!
//! C changes the camera: through the eyes, chasing the player (right drag
//! orbits, the wheel zooms) or flying free (the mouse looks, WASD moves,
//! Q/E go down and up, Shift is faster). H hides the HUD and X the crosshair for clean
//! footage. I cycles teammate names for recordings. O shows every
//! player's name and health over their head, also through walls.
//! Space plays or pauses, Up and Down change the speed, Left and
//! Right skip five seconds and a click on the timeline jumps there. Esc
//! leaves.
use super::{Controls, hud_style, killcam, scene, spectate, theater};
use crate::client::hud_style::Button;
use crate::net::{self, Event, GrenadeCue, Kill, Pose, Score, Team};
use crate::replay::{MarkerKind, Playback, Replay, ReplayError};
use crate::sim::{DT, HOLE_SECONDS, Level, Player, Puncture, Range, RifleVariant, Smoke, puncture};
use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
    ui::RelativeCursorPosition,
    window::PrimaryWindow,
};
use sha2::Digest;
use std::path::{Path, PathBuf};

/// Seconds the arrow keys skip.
const SKIP: f32 = 5.;
/// Radians the camera turns per pixel of mouse travel.
const LOOK: f32 = 0.004;

/// What the viewer took out of the picture, in a replay or a demo.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Hide {
    /// Everything drawn over the view but the crosshair, lenses and goggles.
    pub hud: bool,
    pub crosshair: bool,
}

impl Hide {
    pub(super) fn control(&mut self, keys: &ButtonInput<KeyCode>) {
        self.hud ^= keys.just_pressed(KeyCode::KeyH);
        self.crosshair ^= keys.just_pressed(KeyCode::KeyX);
    }

    /// The help line for the keys that show and hide things.
    pub(super) fn keys(self, killcam: bool, overlay: bool) -> String {
        format!(
            "K {} killcam  H {} HUD  X {} crosshair  O {} names",
            verb(killcam),
            verb(!self.hud),
            verb(!self.crosshair),
            verb(overlay)
        )
    }
}

/// What a key does to something that is `shown` now.
pub(super) fn verb(shown: bool) -> &'static str {
    if shown { "hide" } else { "show" }
}

const KEYS: &str = "SPACE pause  UP/DN speed  LEFT/RIGHT 5s  C camera  Click next  RMB turn  \
                    ESC leave";
pub(super) const FLY_KEYS: &str =
    "MOUSE look  W A S D fly  Q/E down/up  SHIFT faster  HOLD RMB pointer";

/// What was visible before [`veil`] hid it for this frame.
#[derive(Resource, Default)]
pub struct Veiled(Vec<(Entity, Visibility)>);

/// Hides the HUD or the crosshair for this frame only, after everything
/// that writes them. [`unveil`] undoes it before they are written again.
#[allow(clippy::type_complexity)]
pub fn veil(
    watch: Res<Watch>,
    demo: Res<super::demo_view::DemoView>,
    prefs: Res<super::settings::Settings>,
    c: Res<Controls>,
    mut veiled: ResMut<Veiled>,
    mut roots: Query<
        (
            Entity,
            &mut Visibility,
            Has<scene::Reticle>,
            Option<&GlobalZIndex>,
        ),
        (
            With<Node>,
            Without<ChildOf>,
            // Not the world itself, which is drawn into a full-screen image,
            // nor the overlay, which has its own key.
            Without<super::night_vision::WorldViewport>,
            Without<Labels>,
        ),
    >,
) {
    let hide = if demo.open {
        demo.hide
    } else if watch.open {
        watch.hide
    } else {
        return;
    };
    // Panels that take the keys must show.
    let hud = hide.hud && !prefs.open && !c.feedback;
    for (entity, mut visibility, crosshair, layer) in &mut roots {
        let gone = if crosshair {
            hide.crosshair
        } else {
            hud && layer.is_none_or(|z| z.0 > LENSES)
        };
        if gone && *visibility != Visibility::Hidden {
            veiled.0.push((entity, *visibility));
            *visibility = Visibility::Hidden;
        }
    }
}

/// Up to this layer lie the scope, the other lenses and the goggles, which
/// are part of the view.
const LENSES: i32 = -30;

pub fn unveil(mut veiled: ResMut<Veiled>, mut nodes: Query<&mut Visibility>) {
    for (entity, was) in veiled.0.drain(..) {
        if let Ok(mut visibility) = nodes.get_mut(entity) {
            *visibility = was;
        }
    }
}

/// The keys, which differ while the camera flies.
#[derive(Component)]
pub struct Help;

/// Where a free camera looks after the mouse moved by `motion`, which turns
/// it as far as it turns a soldier who is not aiming.
pub(super) fn turned(look: Vec2, motion: Vec2, prefs: &super::settings::Settings) -> Vec2 {
    let turn = motion * prefs.sensitivity * 0.002;
    let up = if prefs.invert { turn.y } else { -turn.y };
    vec2(look.x - turn.x, (look.y + up).clamp(-1.5, 1.5))
}
/// Metres per second the free camera flies, and the factor Shift adds.
pub(super) const FLY: f32 = 6.;
pub(super) const FAST: f32 = 4.;
/// The chase camera's distance from the player: at first, and its limits.
const CHASE: f32 = 3.5;
const CHASE_RANGE: (f32, f32) = (1.5, 12.);

/// Where the camera is while watching.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// Through the watched player's eyes.
    #[default]
    Eyes,
    /// Behind and above the watched player, turning with them.
    Chase,
    /// Flying free of everyone.
    Free,
}

impl View {
    pub fn next(self) -> Self {
        match self {
            Self::Eyes => Self::Chase,
            Self::Chase => Self::Free,
            Self::Free => Self::Eyes,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Eyes => "FIRST PERSON",
            Self::Chase => "CHASE",
            Self::Free => "FREE CAMERA",
        }
    }
}

/// The chase camera: behind `pose`, turned `orbit` (yaw, then pitch up)
/// around their head and `distance` away, kept on the near side of walls.
pub fn chase(map: &Range, pose: &Pose, orbit: Vec2, distance: f32) -> Transform {
    let pivot = pose.feet + Vec3::Y * (pose.height - 0.15).max(0.4);
    let arm = Quat::from_rotation_y(pose.yaw + orbit.x) * Quat::from_rotation_x(-orbit.y) * Vec3::Z;
    let reach = map
        .ray(pivot, arm, distance)
        .map_or(distance, |h| (pivot.distance(h.point) - 0.2).max(0.3));
    Transform::from_translation(pivot + arm * reach).looking_at(pivot, Vec3::Y)
}

/// The free camera's turn for a `look` of (yaw, pitch).
pub(super) fn heading(look: Vec2) -> Quat {
    Quat::from_euler(EulerRot::YXZ, look.x, look.y, 0.)
}

/// Where the free camera at `at` goes in `dt` seconds. `steer` is (right,
/// up, forward), each -1 to 1; forward follows the view, up is straight up.
pub fn fly(at: Vec3, look: Vec2, steer: Vec3, speed: f32, dt: f32) -> Vec3 {
    let along = heading(look) * vec3(steer.x, 0., -steer.z);
    at + (along + Vec3::Y * steer.y) * speed * dt
}

/// The watched player's time on the ground, as far as it was searched.
struct Down {
    id: u64,
    /// The ticks this holds for.
    span: std::ops::Range<u64>,
    /// The ticks the killcam runs, and how far back it looks in seconds.
    cam: Option<(std::ops::Range<u64>, f32, Cam)>,
}

/// A killcam in a recording. Everything is read from before the playhead
/// while it runs, so the sounds, shots and doors are those of that moment.
#[derive(Clone)]
pub struct Cam {
    killer: u64,
    pub name: String,
    pub weapon: String,
    pub progress: f32,
}

#[derive(Resource, Default)]
pub struct Watch {
    /// The recorded player, while a demo's free camera has left their eyes.
    /// Their body then shows, and nothing drawn over their view does.
    pub loose: Option<Pose>,
    /// The killcam shows in recordings.
    pub killcam: bool,
    /// How the watched player last went down.
    fall: Option<Down>,
    /// The killcam on screen.
    cam: Option<Cam>,
    /// A recording is being watched.
    pub open: bool,
    /// Watching ended this frame, so the key that ended it must not reach
    /// the game.
    pub just_closed: bool,
    /// A recording the Replays menu asked to watch, with its map.
    pub request: Option<(Replay, Range)>,
    playback: Option<Playback>,
    /// The player whose eyes the camera is in.
    eyes: Option<u64>,
    /// Every soldier under the playhead.
    poses: Vec<Pose>,
    /// Shared by the HUD, overlay and weapon models at the current tick.
    scores: Vec<Score>,
    world: crate::replay::WorldState,
    game: Option<net::Match>,
    /// Why playback stopped early.
    error: Option<String>,
    /// The map in play before watching, to put back afterwards.
    restore: Option<Range>,
    pub view: View,
    /// The chase camera's turn around the player (yaw, pitch) and distance.
    orbit: Vec2,
    distance: f32,
    /// The free camera's place and (yaw, pitch).
    free: (Vec3, Vec2),
    pub hide: Hide,
    /// Names, health, weapons and outlines show over the soldiers.
    pub overlay: bool,
    /// The last tick whose shots have been played.
    seen: Option<u64>,
    /// Shots fired or landed since the last frame, with their tick.
    fresh: Vec<(u64, Event)>,
    /// The free camera leaves the mouse to the pointer for now.
    pointer: bool,
    /// The playhead jumped, so effects from before must go.
    jumped: bool,
    /// Kills recent enough for the kill feed, with their tick, oldest first.
    kills: Vec<(u64, Kill)>,
    grenades: Vec<Vec3>,
    /// How far the watched soldier's sights are up, 0 to 1. A recording
    /// keeps only whether they aim, so the sights ease up and down here at
    /// the rifle's speed (#496).
    ads: f32,
    /// Whose sights those are; another soldier's start where theirs stand.
    sights_of: Option<u64>,
    /// Grenade sounds and blasts since the last frame (#496).
    cues: Vec<GrenadeCue>,
    blasts: Vec<Vec3>,
    smokes: Vec<Smoke>,
    /// What tore into smoke lately, with its tick.
    torn: Vec<(u64, Puncture)>,
    /// How far each door stands open, out of 255.
    doors: Vec<u8>,
    /// Each glass pane's state, two bits a pane (#366).
    panes: Vec<u8>,
}

/// Playing on further than this in one go counts as a jump: the effects
/// start afresh rather than replay every shot skipped.
const JUMP: u64 = 64;

/// How far back the kill feed reaches: the longest a row stays on screen.
const FEED_TICKS: u64 = 8 * 64;

/// The map the recording at `path` was made on, or why it cannot be shown
/// here. A custom map comes from the copy kept beside the recording, or
/// else from the game's own files; it is never swapped for another map
/// that shares its slot, and a missing map is a message, not a crash (#746).
pub fn world(replay: &Replay, path: &Path) -> Result<Range, String> {
    let name = &replay.header.map;
    let slug = name.trim().to_ascii_lowercase();
    let unknown = || format!("This game has no map called {name}.");
    if let Some(level @ (Level::Range | Level::Embassy)) = net::parse_level(&slug) {
        return crate::sim::maps::load(level).map_err(|e| format!("Cannot load {name}: {e}."));
    }
    if !crate::sim::maps::valid_slug(&slug) {
        return Err(unknown());
    }
    let kept = crate::replay::map_path(path);
    let shipped = PathBuf::from(format!("assets/maps/{slug}.map.json"));
    for file in [kept, shipped] {
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let map: crate::sim::maps::MapFile = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Cannot read the map {name} kept with this recording: {e}."))?;
        let mut world = map
            .to_range(Level::Castle)
            .map_err(|e| format!("Cannot load {name}: {e}."))?;
        // The scene rebuilds when the revision changes, so two recordings
        // on different custom maps never share one scene.
        world.4 = Some(sha2::Sha256::digest(&bytes).into());
        return Ok(world);
    }
    // Recordings from before #746 call every custom map Castle.
    if slug == "castle"
        && let Ok(world) = crate::sim::maps::load(Level::Castle)
    {
        return Ok(world);
    }
    Err(format!(
        "{name} is not on this computer. Join a server running {name} to get it."
    ))
}

impl Down {
    /// Finds how soldier `id`, down at tick `now`, got there, and plans the
    /// killcam as live play runs it: the death view first, then the time up
    /// to the kill and just past it, until they are up again.
    fn find(playback: &mut Playback, id: u64, now: u64) -> Result<Self, ReplayError> {
        let ticks = |seconds: f32| (seconds / DT).round() as u64;
        let (delay, lead, tail) = (
            ticks(killcam::DELAY),
            ticks(killcam::LEAD),
            ticks(killcam::TAIL),
        );
        let whole = delay + lead + tail;
        // Without a killcam, look again in a while.
        let nothing = |span| Self {
            id,
            span,
            cam: None,
        };
        let Some(fall) = playback.fall(id, whole, whole)? else {
            return Ok(nothing(now..now + 64));
        };
        let first = fall.death + delay;
        if now < first {
            // The kill may not be reported yet.
            return Ok(nothing(fall.death..first.min(fall.up)));
        }
        let Some((killer, weapon)) = fall
            .kill
            .as_ref()
            .and_then(|k| Some((k.killer.as_ref()?, killcam::weapon(k)?)))
        else {
            return Ok(nothing(first..fall.up));
        };
        let start = fall.death.saturating_sub(lead).max(playback.first_tick());
        let lag = first - start;
        let last = (fall.death + tail + lag).min(fall.up).max(first + 1);
        Ok(Self {
            id,
            span: first..fall.up.max(last),
            cam: Some((
                first..last,
                lag as f32 * DT,
                Cam {
                    killer: killer.id,
                    name: killer.name.clone(),
                    weapon: weapon.to_owned(),
                    progress: 0.,
                },
            )),
        })
    }
}

impl Watch {
    fn start(&mut self, replay: Replay) {
        self.eyes = Some(replay.header.me);
        self.playback = Some(Playback::new(replay));
        self.poses.clear();
        self.error = None;
        self.seen = None;
        (self.fall, self.cam) = (None, None);
        self.open = true;
        self.view = View::Eyes;
        self.hide = Hide::default();
        self.orbit = vec2(0., 0.35);
        self.distance = CHASE;
        self.refresh();
        self.ease_sights(f32::INFINITY);
    }

    /// Moves the playhead on by `dt` seconds of real time and reads the
    /// soldiers under it.
    pub fn advance(&mut self, dt: f32) {
        let mut played = 0.;
        if let Some(playback) = &mut self.playback {
            if !playback.paused {
                played = dt * playback.speed();
            }
            playback.advance(dt);
        }
        self.refresh();
        self.ease_sights(if self.jumped { f32::INFINITY } else { played });
    }

    /// Moves the sights toward the recorded aim over `dt` seconds of play.
    fn ease_sights(&mut self, dt: f32) {
        let Some((poses, Some(id))) = self.shown() else {
            self.ads = 0.;
            return;
        };
        let pose = poses.iter().find(|p| p.id == id);
        let aiming = pose.is_some_and(|p| p.aiming);
        let pistol = pose.is_some_and(|p| p.pistol);
        let dt = if self.sights_of == Some(id) {
            dt
        } else {
            f32::INFINITY
        };
        self.sights_of = Some(id);
        let rifle = self
            .scores
            .iter()
            .find(|s| s.id == id)
            .map_or(RifleVariant::Service, |s| {
                super::rifle_models::Look::of_label(&s.weapon).rifle()
            });
        let rifle = if pistol { RifleVariant::Pistol } else { rifle };
        self.ads = killcam::ease_sights(self.ads, aiming, rifle, dt);
    }

    /// Whether the camera shows something other than the player's own view.
    pub fn replaying(&self) -> bool {
        self.open || self.loose.is_some()
    }

    /// Whose eyes to look through: the killer's during a killcam.
    fn viewer(&self) -> Option<u64> {
        self.cam.as_ref().map(|cam| cam.killer).or(self.eyes)
    }

    pub fn killcam_shown(&self) -> Option<&Cam> {
        self.cam.as_ref()
    }

    /// The killer as recorded, during a killcam.
    pub fn killer(&self) -> Option<&Pose> {
        let id = self.cam.as_ref()?.killer;
        self.poses.iter().find(|p| p.id == id)
    }

    /// Starts and ends the killcam for the playhead. It depends on nothing
    /// else, so it is right after a skip and while paused.
    fn find_killcam(&mut self) -> Result<(), ReplayError> {
        self.cam = None;
        let Some(playback) = &mut self.playback else {
            return Ok(());
        };
        playback.lag = 0.;
        let Some(id) = self
            .eyes
            .filter(|_| self.killcam && self.view == View::Eyes)
        else {
            self.fall = None;
            return Ok(());
        };
        let now = playback.tick();
        if self
            .fall
            .as_ref()
            .is_none_or(|f| f.id != id || !f.span.contains(&now))
        {
            self.fall = None;
            let frame = playback.frame()?;
            if frame.poses.iter().any(|p| p.id == id && !p.alive()) {
                self.fall = Some(Down::find(playback, id, now)?);
            }
        }
        if let Some((span, lag, cam)) = self.fall.as_ref().and_then(|f| f.cam.as_ref())
            && span.contains(&now)
        {
            playback.lag = *lag;
            self.cam = Some(Cam {
                progress: (now - span.start) as f32 / (span.end - span.start) as f32,
                ..cam.clone()
            });
        }
        Ok(())
    }

    fn refresh(&mut self) {
        let mut broken = self.find_killcam().err();
        let Some(playback) = &mut self.playback else {
            return;
        };
        match playback
            .sample_poses()
            .and_then(|poses| playback.frame().map(|frame| (poses, frame)))
        {
            Ok((poses, frame)) => {
                self.poses = poses;
                self.world.clone_from(&frame.world);
                self.game = frame.game;
                self.grenades.clone_from(&frame.grenades);
                let before = std::mem::replace(&mut self.smokes, frame.smokes.clone());
                for cloud in &mut self.smokes {
                    cloud.keep_fill(&before);
                }
                self.doors.clone_from(&frame.doors);
                self.panes.clone_from(&frame.panes);
            }
            Err(e) => broken = broken.or(Some(e)),
        }
        let tick = playback.tick();
        if self.seen != Some(tick) {
            match playback.scores() {
                Ok(rows) => rows.clone_into(&mut self.scores),
                Err(e) => {
                    self.scores.clear();
                    broken = broken.or(Some(e));
                }
            }
        }
        match self.seen {
            Some(seen) if seen == tick => {}
            Some(seen) if seen < tick && tick - seen <= JUMP => match playback.frames_since(seen) {
                Ok(frames) => {
                    for frame in frames {
                        let at = frame.tick;
                        self.torn.extend(punctures(&frame));
                        self.kills.extend(frame.kills.into_iter().map(|k| (at, k)));
                        self.fresh.extend(frame.events.into_iter().map(|e| (at, e)));
                        self.cues.extend(frame.cues);
                        self.blasts.extend(frame.blasts);
                    }
                }
                Err(e) => broken = broken.or(Some(e)),
            },
            _ => {
                self.jumped = true;
                // Rebuild the kill feed from the moments before the playhead.
                self.kills.clear();
                self.torn.clear();
                match playback.frames_since(tick.saturating_sub(FEED_TICKS + 1)) {
                    Ok(frames) => {
                        for frame in frames {
                            self.torn.extend(punctures(&frame));
                            let at = frame.tick;
                            self.kills.extend(frame.kills.into_iter().map(|k| (at, k)));
                        }
                    }
                    Err(e) => broken = broken.or(Some(e)),
                }
            }
        }
        self.kills
            .retain(|(at, _)| *at <= tick && tick - at <= FEED_TICKS);
        let ago = |at: u64| tick.saturating_sub(at) as f32 * DT;
        self.torn
            .retain(|(at, _)| *at <= tick && ago(*at) < HOLE_SECONDS);
        // The recording keeps the clouds without their holes.
        for (at, by) in &self.torn {
            puncture(&mut self.smokes, *by, ago(*at));
        }
        self.seen = Some(tick);
        if let Some(e) = broken {
            self.fail(e);
        }
        // Stay with a player who went down, to see where they fell; find
        // someone else when they leave the match.
        // A killcam's poses are from before, when they may not have joined.
        if self.cam.is_none()
            && self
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

    /// The free camera has the mouse, so there is no pointer.
    pub fn steering(&self) -> bool {
        self.open && self.view == View::Free && !self.pointer
    }

    /// Display already put the live camera back at the local player's eyes.
    /// Detach from the recorded chase view instead.
    pub fn cycle(&mut self, map: &Range, fallback: &Transform) {
        let from = if self.view == View::Chase {
            self.camera(map, 0.).unwrap_or(*fallback)
        } else {
            *fallback
        };
        self.view = self.view.next();
        if self.view == View::Free {
            let (yaw, pitch, _) = from.rotation.to_euler(EulerRot::YXZ);
            self.free = (from.translation, vec2(yaw, pitch));
        }
    }

    /// Where the camera goes this frame, or `None` to leave it.
    fn camera(&self, map: &Range, orbit: f32) -> Option<Transform> {
        let pose = self
            .viewer()
            .and_then(|id| self.poses.iter().find(|p| p.id == id));
        match (self.view, pose) {
            (View::Free, _) => {
                let (at, look) = self.free;
                Some(Transform::from_translation(at).with_rotation(heading(look)))
            }
            (View::Chase, Some(pose)) => Some(chase(map, pose, self.orbit, self.distance)),
            (_, Some(pose)) => killcam::view(map, std::slice::from_ref(pose), pose.id, orbit),
            (_, None) => None,
        }
    }

    /// The soldiers to draw and the one whose eyes the camera is in, which
    /// is hidden; `None` when nothing is being watched.
    pub fn shown(&self) -> Option<(&[Pose], Option<u64>)> {
        self.playback.as_ref()?;
        let eyes = self.viewer().filter(|id| {
            self.view == View::Eyes && self.poses.iter().any(|p| p.id == *id && p.alive())
        });
        Some((&self.poses, eyes))
    }

    /// The player the bottom-right health and ammo HUD shows while a
    /// recording plays through their eyes or chases them (#417), as they
    /// stood under the playhead. `None` in the free camera or when nothing
    /// is being watched, so the HUD shows `own`.
    pub fn hud(&self, own: &Player) -> Option<Player> {
        self.playback.as_ref()?;
        if self.view == View::Free {
            return None;
        }
        let id = self.viewer()?;
        let pose = self.poses.iter().find(|p| p.id == id)?;
        let rifle = self
            .scores
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| RifleVariant::parse(&s.weapon));
        Some(killcam::shown(pose, rifle, own))
    }

    /// Every soldier under the playhead and the one the camera follows,
    /// for the minimap (#417); `None` when nothing is being watched.
    pub fn followed(&self) -> Option<(&[Pose], u64)> {
        self.playback.as_ref()?;
        Some((&self.poses, self.viewer()?))
    }

    /// The side `id` played on, from the scoreboard under the playhead.
    pub fn team(&self, id: u64) -> Option<Team> {
        self.scores.iter().find(|s| s.id == id).and_then(|s| s.team)
    }

    /// The followed player's side supplies replay IFF. The full overlay
    /// already has names, and only the eyes camera has a reticle.
    pub(super) fn iff_team(&self, mode: net::Iff) -> Option<Team> {
        if self.hide.hud
            || self.overlay
            || mode == net::Iff::Off
            || mode == net::Iff::Reticle && !self.crosshair()
        {
            return None;
        }
        self.team(self.viewer()?)
    }

    /// The kill feed under the playhead (#417); `None` when nothing is
    /// being watched.
    pub fn feed(&self) -> Option<KillFeed<'_>> {
        let playback = self.playback.as_ref()?;
        Some(KillFeed {
            tick: playback.tick(),
            me: self.eyes.unwrap_or(playback.header().me),
            kills: &self.kills,
        })
    }

    pub fn environment(&self) -> Option<crate::weather::Environment> {
        self.playback.as_ref().and(self.world.environment)
    }

    pub fn scoreboard(&self) -> Option<(&crate::replay::Header, &[Score], Option<net::Match>)> {
        Some((self.playback.as_ref()?.header(), &self.scores, self.game))
    }

    pub fn recorded_scores(&self) -> Option<&[Score]> {
        self.playback.as_ref().map(|_| self.scores.as_slice())
    }

    // The watched soldier's rifle as recorded: its finish, the reload clock
    // and how far down the sights, independent of the live player's kit.
    pub fn view_weapon(&self) -> Option<(super::rifle_models::Look, Player)> {
        let (poses, Some(id)) = self.shown()? else {
            return None;
        };
        let pose = poses.iter().find(|p| p.id == id && !p.rocket)?;
        let look = self
            .scores
            .iter()
            .find(|s| s.id == id)
            .map_or(super::rifle_models::Look::Charcoal, |s| {
                super::rifle_models::Look::of_label(&s.weapon)
            });
        let held = killcam::holding(pose, look, self.ads);
        Some((killcam::in_hand(look, &held), held))
    }

    /// Whether the camera looks through the watched soldier's scope (#496).
    pub fn scoped(&self) -> bool {
        self.crosshair()
            && self
                .view_weapon()
                .is_some_and(|(_, player)| super::scope::through_optic(&player))
    }

    /// The crosshair shows through a living player's eyes, where it marks
    /// their aim; the other views and a fallen player's have none.
    pub fn crosshair(&self) -> bool {
        self.shown().is_some_and(|(_, eyes)| eyes.is_some())
    }

    /// What the overlay shows over each living soldier in view, in the
    /// order of the recording; nothing while it is off. The player whose
    /// eyes the camera is in gets none.
    pub fn tags(&mut self) -> Vec<Tag> {
        let Some((_, hidden)) = self.shown().filter(|_| self.overlay) else {
            return Vec::new();
        };
        let me = self.viewer();
        self.poses
            .iter()
            .filter(|p| p.alive() && Some(p.id) != hidden)
            .map(|pose| Tag::new(pose, &self.scores, me))
            .collect()
    }

    fn stop(&mut self) {
        *self = Self {
            just_closed: true,
            restore: self.restore.take(),
            ..default()
        };
    }
}

/// The shots and blasts of a recorded tick that tear into smoke.
fn punctures(frame: &crate::replay::Frame) -> impl Iterator<Item = (u64, Puncture)> + '_ {
    let shots = frame.events.iter().filter(|e| e.landed);
    let blasts = frame.blasts.iter().map(|&at| Puncture::Blast(at));
    shots
        .map(|e| Puncture::shot(&e.shot))
        .chain(blasts)
        .map(|by| (frame.tick, by))
}

/// The overlay over one soldier.
#[derive(Clone)]
pub struct Tag {
    pub pose: Pose,
    pub name: String,
    /// The player followed, or on their team.
    pub friend: bool,
}

/// The kill feed of a recording under the playhead.
pub struct KillFeed<'a> {
    /// The playhead's tick.
    pub tick: u64,
    /// The player the camera follows, whose kills stand out.
    pub me: u64,
    /// The recent kills with their tick, oldest first.
    pub kills: &'a [(u64, Kill)],
}

impl Tag {
    /// `me` is the player followed. Without teams everyone else is an enemy.
    fn new(pose: &Pose, scores: &[Score], me: Option<u64>) -> Self {
        let score = |id| scores.iter().find(|s| s.id == id);
        let team = |id| score(id).and_then(|s| s.team);
        Self {
            pose: *pose,
            name: score(pose.id).map_or_else(|| format!("Soldier {}", pose.id), |s| s.name.clone()),
            friend: me
                .is_some_and(|me| me == pose.id || team(me).is_some() && team(me) == team(pose.id)),
        }
    }

    /// The label, `Player (33hp)`, in two parts with their colours: the name
    /// in Blue's for friends and Gold's for enemies, and the health as on the
    /// scoreboard.
    pub fn label(&self) -> [(String, Color); 2] {
        let side = if self.friend { Team::Blue } else { Team::Gold };
        let hp = self.pose.hp;
        [
            (self.name.clone(), super::match_hud::team_color(side)),
            (format!(" ({hp}hp)"), super::scoreboard::status(Some(hp)).1),
        ]
    }

    /// Just above their head, where the label goes.
    pub fn head(&self) -> Vec3 {
        self.pose.feet + Vec3::Y * (self.pose.height + 0.35)
    }
}

/// Where `point` shows on a `size` screen, in pixels from the top left, or
/// `None` when it is behind the camera or well off screen.
pub fn screen(clip_from_world: Mat4, point: Vec3, size: Vec2) -> Option<Vec2> {
    let clip = clip_from_world * point.extend(1.);
    if clip.w <= 0. {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    (ndc.x.abs() <= 1.2 && ndc.y.abs() <= 1.2)
        .then(|| vec2((ndc.x + 1.) / 2. * size.x, (1. - ndc.y) / 2. * size.y))
}

/// Labels over the soldiers, kept when the panels are hidden.
#[derive(Component)]
pub struct Labels;
/// The overlay label in slot `n`.
#[derive(Component)]
pub struct Label(usize);
#[derive(Component)]
pub struct LabelText(usize);
/// The health after the name.
#[derive(Component)]
pub struct LabelHealth(usize);

/// Labels on screen at once.
const LABELS: usize = net::MAX_PLAYERS;
/// A label's width and height in pixels.
const LABEL: Vec2 = vec2(280., 18.);

#[derive(Component)]
pub struct Panel;
#[derive(Component)]
pub struct Status;
#[derive(Component)]
pub struct Caption;
#[derive(Component)]
pub struct IffButton;
/// The clickable timeline.
#[derive(Component)]
pub struct Timeline;
/// The played part of the timeline.
#[derive(Component)]
pub struct Played;
/// A kill, death, round start or objective event on the timeline.
#[derive(Component)]
pub struct Marker;

fn marker_color(kind: MarkerKind) -> Color {
    scene::color(match kind {
        MarkerKind::Kill => 0x7cc4a0,
        MarkerKind::Death => 0xe0564a,
        MarkerKind::RoundStart => 0xffae53,
        MarkerKind::MatchOver => 0xd3ebde,
        MarkerKind::BombPlanted => 0xf2d24b,
        MarkerKind::BombDefused => 0x6fb6f0,
        MarkerKind::BombDestroyed => 0xff7a2f,
        MarkerKind::ZoneCaptured => 0xb98cf0,
    })
}

fn text(size: f32, color: u32) -> impl Bundle {
    (
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(size),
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
            card.spawn(Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            })
            .with_children(|row| {
                row.spawn((Caption, text(18., hud_style::TEXT_PRIMARY)));
                row.spawn((
                    Button,
                    IffButton,
                    text(13., hud_style::TEXT_PRIMARY),
                    Node {
                        padding: UiRect::axes(px(10), px(4)),
                        ..default()
                    },
                    BackgroundColor(hud_style::PANEL_BG_SUBTLE),
                    hud_style::panel_outline(hud_style::BORDER_NORMAL),
                ));
            });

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
            card.spawn((Help, text(11., hud_style::TEXT_MUTED)))
                .insert(Text::new(KEYS));
        });
    commands
        .spawn((
            Labels,
            GlobalZIndex(30),
            bevy::ui::FocusPolicy::Pass,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                ..default()
            },
        ))
        .with_children(|layer| {
            for n in 0..LABELS {
                layer
                    .spawn((
                        Label(n),
                        Node {
                            position_type: PositionType::Absolute,
                            display: Display::None,
                            width: px(LABEL.x),
                            height: px(LABEL.y),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::End,
                            ..default()
                        },
                    ))
                    .with_children(|label| {
                        label
                            .spawn((
                                LabelText(n),
                                text(12., hud_style::TEXT_PRIMARY),
                                TextLayout::justify(Justify::Center),
                                TextShadow::default(),
                            ))
                            .with_child((
                                LabelHealth(n),
                                TextSpan::default(),
                                TextFont {
                                    font_size: FontSize::Px(12.),
                                    ..default()
                                },
                            ));
                    });
            }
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
    overlays: (Res<theater::Theater>, ResMut<super::settings::Settings>),
    iff: Single<(hud_style::PointerState, &mut Text, &mut BackgroundColor), With<IffButton>>,
    input: (
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<AccumulatedMouseMotion>,
        Res<AccumulatedMouseScroll>,
    ),
    time: Res<Time>,
    panel: Single<&RelativeCursorPosition, With<Panel>>,
    timeline: Single<(Has<hud_style::Pressed>, &RelativeCursorPosition), With<Timeline>>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rifle: Single<&mut Transform, (With<scene::Rifle>, Without<Camera3d>)>,
    mut rig: Query<&mut Visibility, Or<(With<scene::Rifle>, With<scene::Reticle>)>>,
) {
    let (keys, mouse, motion, scroll) = input;
    watch.just_closed = false;
    if let Some((replay, world)) = watch.request.take() {
        if watch.restore.is_none() {
            watch.restore = Some(std::mem::replace(&mut *map, world));
        } else if (map.3, map.4) != (world.3, world.4) {
            *map = world;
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
    let (theater, mut prefs) = overlays;
    let (interaction, mut iff_text, mut iff_color) = iff.into_inner();
    if theater.open {
        // The menu must show even with the panels hidden.
        watch.hide.hud = false;
    }
    let dt = time.delta_secs();
    let busy = theater.open || theater.just_closed || prefs.open;
    watch.pointer = busy || mouse.pressed(MouseButton::Right);
    // The hidden pointer may still lie over a button.
    let steering = watch.steering();
    if !busy {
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
            if timeline.0
                && !steering
                && let Some(at) = timeline.1.normalized
            {
                playback.seek((at.x + 0.5) * playback.duration());
            }
        }
        if keys.just_pressed(KeyCode::KeyC) {
            watch.cycle(&map, &camera.0);
        }
        watch.hide.control(&keys);
        if keys.just_pressed(KeyCode::KeyI)
            || (!watch.hide.hud
                && !steering
                && interaction.just_pressed()
                && mouse.just_pressed(MouseButton::Left))
        {
            prefs.cycle_replay_iff();
        }
        if keys.just_pressed(KeyCode::KeyK) {
            prefs.toggle_playback_killcam();
        }
        if keys.just_pressed(KeyCode::KeyO) {
            watch.overlay = !watch.overlay;
        }
        let over_panel = (panel.cursor_over() || interaction.engaged()) && !watch.hide.hud;
        let drag = if mouse.pressed(MouseButton::Right) && !over_panel {
            -motion.delta * LOOK
        } else {
            Vec2::ZERO
        };
        match watch.view {
            View::Eyes if !over_panel => {
                if mouse.just_pressed(MouseButton::Left) {
                    watch.look(1);
                } else if mouse.just_pressed(MouseButton::Right) {
                    watch.look(-1);
                }
            }
            View::Eyes => {}
            View::Chase => {
                if mouse.just_pressed(MouseButton::Left) && !over_panel {
                    watch.look(1);
                }
                watch.orbit.x += drag.x;
                watch.orbit.y = (watch.orbit.y - drag.y).clamp(-0.3, 1.4);
                watch.distance = (watch.distance * (1. - 0.1 * scroll.delta.y))
                    .clamp(CHASE_RANGE.0, CHASE_RANGE.1);
            }
            View::Free => {
                let (at, mut look) = watch.free;
                if steering {
                    look = turned(look, motion.delta, &prefs);
                }
                let axis = |minus, plus| {
                    f32::from(u8::from(keys.pressed(plus)))
                        - f32::from(u8::from(keys.pressed(minus)))
                };
                let steer = vec3(
                    axis(KeyCode::KeyA, KeyCode::KeyD),
                    axis(KeyCode::KeyQ, KeyCode::KeyE),
                    axis(KeyCode::KeyS, KeyCode::KeyW),
                );
                let fast = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
                let speed = FLY * if fast { FAST } else { 1. };
                watch.free = (fly(at, look, steer, speed, dt), look);
            }
        }
    }
    let label = super::settings::replay_iff_label(prefs.replay_iff());
    if !iff_text.0.ends_with(label) {
        iff_text.0 = format!("[I]  IFF   {label}");
    }
    iff_color.set_if_neq(BackgroundColor(if interaction.engaged() {
        hud_style::BORDER_NORMAL
    } else {
        hud_style::PANEL_BG_SUBTLE
    }));
    watch.killcam = prefs.playback_killcam();
    watch.advance(dt);
    let crosshair = watch.crosshair();
    // Through a scope its mask replaces the rifle, as in live play.
    let scoped = watch.scoped();
    if let Some((_, player)) = watch.view_weapon() {
        super::position_rifle(
            &mut rifle,
            &player,
            player.weapon_offset(),
            player.rifle_reload_progress(),
            None,
        );
    }
    for mut visibility in &mut rig {
        visibility.set_if_neq(if crosshair && !scoped {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    // Through the eyes the lens zooms as the soldier aims (#496).
    let zoom = watch
        .view_weapon()
        .filter(|_| crosshair)
        .map_or(0., |(_, player)| player.rifle.specs().ads_zoom * player.ads);
    if let Some(view) = watch.camera(&map, time.elapsed_secs() * 0.4) {
        *camera.0 = view;
        if let Projection::Perspective(lens) = &mut *camera.1 {
            lens.fov = 1.05 - zoom;
        }
    }
    c.listener = watch
        .viewer()
        .and_then(|id| watch.poses.iter().find(|pose| pose.id == id))
        .map(killcam::soldier);
}

/// What [`effects`] needs to play the recording's sounds.
type Sounds<'w> = (
    Res<'w, super::RangeAudio>,
    Res<'w, Assets<AudioSource>>,
    ResMut<'w, Assets<super::directional::Voice>>,
    ResMut<'w, super::directional::Routes>,
);

/// Plays the shots since the last frame: muzzle flashes, tracers, impact
/// marks and their sounds. Grenades, smoke and doors take the recorded
/// state. Effects run at the playback speed, so they freeze when paused.
#[allow(clippy::too_many_arguments)]
pub fn effects(
    mut watch: ResMut<Watch>,
    mut c: ResMut<Controls>,
    mut map: ResMut<Range>,
    mut grenades: ResMut<super::frag::Grenades>,
    mut flashes: ResMut<super::muzzle_flash::MuzzleFlashes>,
    sound: Sounds,
    p: Res<Player>,
    time: Res<Time>,
    mut commands: Commands,
) {
    if watch.just_closed {
        c.marks.clear();
        c.tracers.clear();
        c.walkers.clear();
        c.movement_audio.clear();
        grenades.live.clear();
        grenades.sensors.clear();
        grenades.smokes.clear();
        commands.queue(super::frag::forget);
        return;
    }
    let Some(playback) = watch.playback.as_ref().filter(|_| watch.open) else {
        return;
    };
    let paused = playback.paused;
    if !paused {
        c.elapsed += time.delta_secs() * playback.speed();
    }
    let now = c.elapsed;
    if std::mem::take(&mut watch.jumped) {
        c.marks.clear();
        c.tracers.clear();
        c.walkers.clear();
        c.movement_audio.clear();
        c.rocket_cues.clear();
        c.unmatched_blasts.clear();
        c.jolt = 0.;
        flashes.clear_all_remotes();
        flashes.clear_local();
        commands.queue(super::frag::forget);
        watch.fresh.clear();
        watch.cues.clear();
        watch.blasts.clear();
    }
    let listener = c.listener.clone().unwrap_or_else(|| p.clone());
    let eyes = watch.shown().and_then(|(_, eyes)| eyes);
    for (tick, e) in std::mem::take(&mut watch.fresh) {
        let key = (e.shooter, e.seq);
        if !e.landed {
            c.fire_tracer(key, e.shot, e.rifle);
            let close = eyes == Some(e.shooter);
            if close {
                flashes.trigger_local(e.rifle);
            } else {
                flashes.trigger_remote(e.shooter, e.rifle);
            }
            let away = if close {
                0.
            } else {
                listener.eye().distance(e.shot.eye)
            };
            let volume = if close { 1. } else { 0.8 };
            let mut report = super::Sound::report(e.rifle, map.3, now, away, volume);
            let source = (!close).then_some(e.shot.eye);
            report.source = source;
            c.sounds.push(report);
            c.sounds
                .extend(super::bolt_cycle(e.rifle, now, away, source));
            continue;
        }
        c.land_tracer(key, e.shot, e.rifle);
        let confirmation = e
            .shot
            .strike
            .filter(|_| eyes == Some(e.shooter))
            .and_then(super::HitKind::of);
        if let Some(kind) = confirmation {
            c.queue_hit(kind, now);
        }
        if !super::Hitmarker::replaces_world_hit(confirmation)
            && let Some(sound) = super::impact_sound(&e.shot, listener.eye(), now, c.impact_index)
        {
            c.impact_index = c.impact_index.wrapping_add(1);
            c.sounds.push(sound);
        }
        for hit in e.shot.entry.into_iter().chain(e.shot.hit) {
            if c.marks.len() >= 100 {
                c.marks.pop_front();
            }
            let plate = Range::plate_x(tick as f32 * DT);
            c.marks.push_back(super::Impact::new(hit, plate, now));
        }
    }
    let blasts = recorded_sounds(&mut watch, &mut c, &map, listener.eye(), paused);
    grenades.blasts.extend(blasts);
    c.tracers.retain(|tracer| tracer.span(now).is_some());
    grenades.live.clone_from(&watch.grenades);
    // Recordings keep positions only, so their grenades draw as frags.
    grenades.smoking.clear();
    grenades.sensors.clone_from(&watch.world.sensors);
    for cloud in &mut watch.smokes {
        cloud.follow(&map);
    }
    grenades.smokes.clone_from(&watch.smokes);
    grenades.clock = now;
    map.set_door_states(&watch.doors);
    map.set_pane_states(&watch.panes);
    let (audio, clips, mut voices, mut routes) = sound;
    super::play_sounds(
        &mut c,
        &p,
        now,
        &map,
        &audio,
        &clips,
        &mut voices,
        &mut routes,
        &mut commands,
    );
}

/// Queues what live play would let the listener at `eye` hear: footsteps,
/// jumps and landings from the recorded poses, and the grenades' throws,
/// bounces and blasts (#496). Returns the blasts, which also flash.
fn recorded_sounds(
    watch: &mut Watch,
    c: &mut Controls,
    map: &Range,
    eye: Vec3,
    paused: bool,
) -> Vec<Vec3> {
    if !paused {
        super::remote_steps(c, &watch.poses, map, eye);
    }
    for cue in std::mem::take(&mut watch.cues) {
        super::grenade_audio::play(c, map, eye, cue);
    }
    let blasts = std::mem::take(&mut watch.blasts);
    for &blast in &blasts {
        super::queue_blast(c, map, blast, eye);
    }
    blasts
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
    mut status: Single<&mut Text, (With<Status>, Without<Caption>, Without<Help>)>,
    mut help: Single<&mut Text, With<Help>>,
    mut caption: Single<
        (&mut Text, &mut TextColor),
        (With<Caption>, Without<Status>, Without<Help>),
    >,
    mut played: Single<&mut Node, (With<Played>, Without<Panel>)>,
    timeline: Single<Entity, With<Timeline>>,
    markers: Query<Entity, With<Marker>>,
    mut built: Local<bool>,
) {
    let keys = if watch.view == View::Free {
        format!(
            "{FLY_KEYS}\nSPACE pause  C camera  H {} HUD  O {} names  ESC leave",
            verb(!watch.hide.hud),
            verb(watch.overlay)
        )
    } else {
        format!("{KEYS}\n{}", watch.hide.keys(watch.killcam, watch.overlay))
    };
    if help.0 != keys {
        help.0 = keys;
    }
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
        "REPLAY   {}  {}   {} / {}   {}x   {state}   {}{}",
        header.map,
        header.mode.label(),
        clock(playback.time()),
        clock(playback.duration()),
        playback.speed(),
        watch.view.label(),
        if watch.killcam { "   KILLCAM ON" } else { "" }
    );
    if let Some(error) = &watch.error {
        caption.0.0.clone_from(error);
        caption.1.0 = scene::color(0xffae53);
        return;
    }
    let pose = watch
        .viewer()
        .and_then(|id| watch.poses.iter().find(|p| p.id == id));
    let line = watch
        .viewer()
        .and_then(|id| watch.scores.iter().find(|s| s.id == id))
        .map(|score| spectate::caption(score, pose));
    caption.0.0 = line.unwrap_or_else(|| "Nobody in view".into());
    caption.1.0 = scene::color(hud_style::TEXT_PRIMARY);
}

/// Draws the overlay of a replay or demo: every player's name and health,
/// also through walls. Runs after the camera has moved and the soldiers are
/// posed.
#[allow(clippy::type_complexity)]
pub fn overlay(
    mut watch: ResMut<Watch>,
    (demo, link): (Res<super::demo_view::DemoView>, Option<Res<net::Client>>),
    soldiers: Query<(&super::kit::Remote, &Visibility)>,
    camera: Single<(&Camera, &Transform), With<Camera3d>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut labels: Query<(&Label, &mut Node)>,
    (mut names, mut healths): (
        Query<(&LabelText, &mut Text, &mut TextColor)>,
        Query<(&LabelHealth, &mut TextSpan, &mut TextColor), Without<LabelText>>,
    ),
) {
    let tags = match link.filter(|_| demo.overlay()) {
        Some(link) => soldiers
            .iter()
            // The one whose eyes the camera is in is hidden.
            .filter(|(s, visibility)| s.pose().alive() && **visibility != Visibility::Hidden)
            .map(|(s, _)| Tag::new(s.pose(), link.scores(), Some(link.id)))
            .collect(),
        None => watch.tags(),
    };
    let (lens, at) = *camera;
    let clip_from_world = lens.clip_from_view() * at.to_matrix().inverse();
    let size = vec2(window.width(), window.height());
    let mut placed = [None; LABELS];
    for (n, tag) in tags.iter().enumerate() {
        if let Some(slot) = placed.get_mut(n) {
            *slot = screen(clip_from_world, tag.head(), size).map(|p| (p, tag));
        }
    }
    for (label, mut node) in &mut labels {
        match placed[label.0] {
            Some((p, _)) => {
                node.display = Display::Flex;
                node.left = px(p.x - LABEL.x / 2.);
                node.top = px(p.y - LABEL.y);
            }
            None => node.display = Display::None,
        }
    }
    let parts = placed.map(|slot: Option<(Vec2, &Tag)>| slot.map(|(_, tag)| tag.label()));
    for (slot, mut text, mut color) in &mut names {
        if let Some([(name, tint), _]) = &parts[slot.0] {
            if text.0 != *name {
                text.0.clone_from(name);
            }
            color.set_if_neq(TextColor(*tint));
        }
    }
    for (slot, mut text, mut color) in &mut healths {
        if let Some([_, (health, tint)]) = &parts[slot.0] {
            if text.0 != *health {
                text.0.clone_from(health);
            }
            color.set_if_neq(TextColor(*tint));
        }
    }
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

    fn shot(tick: u64) -> Event {
        Event {
            victim: None,
            tick: 0,
            id: tick,
            shooter: 9,
            seq: tick,
            shot: crate::sim::Shot {
                strike: None,
                tracer: true,
                eye: vec3(-5., 1.6, 0.),
                aim: Vec3::X,
                end: vec3(20., 1.6, 0.),
                muzzle: vec3(-4.5, 1.5, 0.),
                hit: None,
                entry: None,
            },
            landed: false,
            rifle: Default::default(),
            rewind: Default::default(),
        }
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
                // Player 9 fires every quarter second.
                events: if tick % 16 == 0 {
                    vec![shot(tick)]
                } else {
                    vec![]
                },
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
    fn smoke_in_a_recording_has_its_holes_however_the_playhead_got_there() {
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
        for tick in 0..640 {
            let mut cloud = Smoke::new(Vec3::ZERO);
            cloud.age = 4. + tick as f32 * DT;
            let landed = Event {
                landed: true,
                ..shot(tick)
            };
            rec.record(Frame {
                tick: 1000 + tick,
                poses: vec![pose(ME, 0., true)],
                events: if tick == 64 { vec![landed] } else { vec![] },
                blasts: if tick == 96 { vec![Vec3::X] } else { vec![] },
                smokes: vec![cloud],
                ..default()
            })
            .unwrap();
        }
        let path = rec.finish().unwrap();
        let mut watch = Watch::default();
        watch.start(Replay::open(&path).unwrap());
        let mut played = vec![];
        for _ in 0..90 {
            watch.advance(0.1);
            played.push(watch.smokes[0].openings().collect::<Vec<_>>());
        }
        let open: Vec<_> = played.iter().map(Vec::len).collect();
        assert_eq!((open[5], open[12], open[20], open[80]), (0, 1, 2, 0));
        for at in [80, 20, 12, 5, 40] {
            let playback = watch.playback.as_mut().unwrap();
            playback.seek((at + 1) as f32 * 0.1);
            watch.advance(0.);
            let now: Vec<_> = watch.smokes[0].openings().collect();
            assert_eq!(now.len(), open[at], "after a jump to {at}");
            for (a, b) in now.iter().zip(&played[at]) {
                assert!((a.radius - b.radius).abs() < 0.05 && (a.clear - b.clear).abs() < 0.05);
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn plays_the_recording_through_the_recording_players_eyes_then_their_fall() {
        let (dir, replay) = recording();
        assert_eq!(replay.header.map, "Embassy");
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
        assert!(!watch.crosshair(), "no aim once down");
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
    fn the_hud_shows_the_watched_players_health_and_magazine_except_in_the_free_camera() {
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
        for tick in 0..8 {
            let mut me = pose(ME, 0., true);
            (me.hp, me.ammo, me.reload) = (70, 3, 0.);
            let mut other = pose(9, -5., true);
            (other.hp, other.ammo, other.reload) = (40, 0, 1.5);
            rec.record(Frame {
                tick: 1000 + tick,
                poses: vec![me, other],
                scores: (tick == 0).then(|| {
                    vec![
                        Score {
                            id: ME,
                            weapon: "M24 SWS".into(),
                            ..default()
                        },
                        Score {
                            id: 9,
                            weapon: "M82A1".into(),
                            ..default()
                        },
                    ]
                }),
                ..default()
            })
            .unwrap();
        }
        let path = rec.finish().unwrap();
        let own = Player::default();
        let mut watch = Watch::default();
        assert!(watch.hud(&own).is_none(), "nothing is being watched");
        watch.start(Replay::open(&path).unwrap());

        let shown = watch
            .hud(&own)
            .expect("through the recording player's eyes");
        assert_eq!(shown.health.hp, 70);
        assert_eq!(shown.rifle, RifleVariant::SniperBolt);
        assert_eq!(shown.ammo, 3);
        assert_eq!(
            watch.view_weapon().unwrap().0,
            super::super::rifle_models::Look::Bolt
        );

        watch.look(1);
        let shown = watch.hud(&own).expect("through the other player's eyes");
        assert_eq!(shown.health.hp, 40);
        assert_eq!(shown.rifle, RifleVariant::SniperHeavy);
        assert_eq!((shown.ammo, shown.reload), (0, 1.5), "mid-reload");

        let (look, weapon) = watch.view_weapon().unwrap();
        assert_eq!(look, super::super::rifle_models::Look::Heavy);
        assert_eq!(weapon.reload, 1.5);
        let at = Transform::default();
        watch.cycle(&Range::layout(), &at);
        assert!(watch.view_weapon().is_none());
        assert_eq!(watch.view, View::Chase);
        assert_eq!(watch.hud(&own).unwrap().health.hp, 40, "chasing them");
        watch.cycle(&Range::layout(), &at);
        assert_eq!(watch.view, View::Free);
        assert!(
            watch.hud(&own).is_none(),
            "the free camera keeps your own HUD"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_kill_feed_follows_the_playhead_through_plays_and_jumps() {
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
        let kill = |victim| Kill {
            killer: Some(net::Fighter {
                id: ME,
                name: "Sjuul".into(),
                team: None,
            }),
            cause: net::Cause::Fall,
            victim: net::Fighter {
                id: victim,
                name: format!("P{victim}"),
                team: None,
            },
        };
        for tick in 0..1000 {
            rec.record(Frame {
                tick: 1000 + tick,
                poses: vec![pose(ME, 0., true), pose(9, -5., true)],
                kills: match tick {
                    20 => vec![kill(9)],
                    900 => vec![kill(7)],
                    _ => vec![],
                },
                ..default()
            })
            .unwrap();
        }
        let path = rec.finish().unwrap();
        let mut watch = Watch::default();
        assert!(watch.feed().is_none(), "nothing is being watched");
        watch.start(Replay::open(&path).unwrap());
        let victims = |w: &Watch| -> Vec<u64> {
            w.feed()
                .unwrap()
                .kills
                .iter()
                .map(|(_, k)| k.victim.id)
                .collect()
        };
        assert!(victims(&watch).is_empty(), "no kill before the playhead");
        for _ in 0..40 {
            watch.advance(DT);
        }
        let feed = watch.feed().unwrap();
        assert_eq!((feed.tick, feed.me), (1040, ME));
        assert_eq!(
            feed.kills.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
            [1020]
        );

        // Played on past the feed's reach, the kill has gone.
        for _ in 0..10 {
            watch.advance(1.);
        }
        assert!(victims(&watch).is_empty(), "the kill aged out");

        // A jump to just after the late kill finds it; one back to the
        // early one finds that one again, and not the late one.
        watch.playback.as_mut().unwrap().seek(910. * DT);
        watch.refresh();
        assert_eq!(victims(&watch), [7]);
        watch.playback.as_mut().unwrap().seek(30. * DT);
        watch.refresh();
        assert_eq!(victims(&watch), [9]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_minimap_follows_the_watched_player_and_their_side() {
        use bevy::prelude::*;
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
        let score = |id, team| Score {
            id,
            team: Some(team),
            ..default()
        };
        for tick in 0..8 {
            rec.record(Frame {
                tick: 1000 + tick,
                poses: vec![pose(ME, 3., true), pose(8, 6., true), pose(9, -5., true)],
                scores: (tick == 0).then(|| {
                    vec![
                        score(ME, Team::Gold),
                        score(8, Team::Gold),
                        score(9, Team::Blue),
                    ]
                }),
                ..default()
            })
            .unwrap();
        }
        let path = rec.finish().unwrap();
        let mut watch = Watch::default();
        watch.start(Replay::open(&path).unwrap());
        let (poses, followed) = watch.followed().unwrap();
        assert_eq!((poses.len(), followed), (3, ME));
        assert_eq!(watch.team(8), Some(Team::Gold));
        assert_eq!(watch.team(9), Some(Team::Blue));

        let mut app = App::new();
        app.insert_resource(Range::layout())
            .insert_resource(watch)
            .insert_resource(Time::<Fixed>::from_hz(64.))
            .init_resource::<killcam::Killcam>()
            .init_resource::<super::super::minimap::KillerView>()
            .add_systems(Update, super::super::minimap::follow_killer);
        app.update();
        let seen = app
            .world()
            .resource::<super::super::minimap::KillerView>()
            .seen();
        let (feet, marks) = seen.expect("the minimap follows the watched player");
        assert_eq!(feet.x, 3.);
        assert!(marks >= 1, "their teammate shows");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_killcam_plays_in_a_recording_only_when_asked_for() {
        use crate::net::{Cause, Fighter};
        let fighter = |id| Fighter {
            id,
            name: format!("P{id}"),
            team: None,
        };
        // Down at 20 s, shot by player 9 or by their own hand, up at 37 s.
        let record = |cause: Cause| {
            let dir = std::env::temp_dir().join(format!("fc-cam-{}", getrandom::u64().unwrap()));
            let (_, base) = recording();
            let mut rec = Recorder::create(&dir, base.header.clone()).unwrap();
            for tick in 0..40 * 64_u64 {
                let alive = !(20 * 64..37 * 64).contains(&tick);
                rec.record(Frame {
                    tick: 1000 + tick,
                    poses: vec![pose(ME, tick as f32, alive), pose(9, -5., true)],
                    // The report comes a few ticks after the fall.
                    kills: (tick == 20 * 64 + 5)
                        .then(|| Kill {
                            killer: Some(fighter(9)),
                            cause: cause.clone(),
                            victim: fighter(ME),
                        })
                        .into_iter()
                        .collect(),
                    ..default()
                })
                .unwrap();
            }
            let path = rec.finish().unwrap();
            (dir, Replay::open(&path).unwrap())
        };
        let look = |watch: &mut Watch, at: f32| {
            watch.playback.as_mut().unwrap().seek(at);
            watch.refresh();
            let me = watch.poses.iter().find(|p| p.id == ME).unwrap();
            (watch.shown().unwrap().1, me.feet.x / 64., me.alive())
        };
        let (dir, replay) = record(Cause::Rifle {
            weapon: "M16A4".into(),
            headshot: false,
            wallbang: false,
        });
        let mut watch = Watch::default();
        watch.start(replay);
        assert_eq!(look(&mut watch, 25.), (None, 25., false), "off by default");

        watch.killcam = true;
        assert_eq!(look(&mut watch, 10.), (Some(ME), 10., true));
        assert_eq!(look(&mut watch, 21.), (None, 21., false), "the fall first");
        // Twelve seconds before the kill, through the killer's eyes.
        assert_eq!(look(&mut watch, 21.5), (Some(9), 8., true));
        assert_eq!(look(&mut watch, 33.), (Some(9), 19.5, true));
        assert_eq!(look(&mut watch, 34.), (Some(9), 20.5, false));
        let cam = watch.killcam_shown().unwrap();
        assert_eq!((cam.name.as_str(), cam.weapon.as_str()), ("P9", "M16A4"));
        assert_eq!(watch.killer().unwrap().id, 9);
        // The timeline stays at the playhead.
        assert_eq!(watch.playback.as_ref().unwrap().time(), 34.);
        assert_eq!(look(&mut watch, 36.5), (None, 36.5, false), "over");
        assert_eq!(
            look(&mut watch, 30.),
            (Some(9), 16.5, true),
            "skipping back"
        );
        assert_eq!(look(&mut watch, 38.), (Some(ME), 38., true), "up again");
        look(&mut watch, 30.);
        watch.view = View::Free;
        assert_eq!(look(&mut watch, 30.), (None, 30., false), "flying free");
        watch.view = View::Eyes;
        watch.killcam = false;
        assert_eq!(look(&mut watch, 30.), (None, 30., false), "turned off");
        std::fs::remove_dir_all(dir).unwrap();

        let (dir, replay) = record(Cause::Fall);
        let mut watch = Watch::default();
        watch.start(replay);
        watch.killcam = true;
        assert_eq!(look(&mut watch, 25.), (None, 25., false), "nobody did it");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_cameras_cycle_and_only_the_first_person_view_hides_the_body() {
        let (dir, replay) = recording();
        let mut watch = Watch::default();
        watch.start(replay);
        assert_eq!(watch.shown().unwrap().1, Some(ME));
        assert!(watch.crosshair(), "first person shows the aim");
        let at = Transform::from_xyz(1., 2., 3.).looking_to(Vec3::NEG_X, Vec3::Y);
        watch.cycle(&Range::layout(), &at);
        assert_eq!(watch.view, View::Chase);
        assert!(!watch.crosshair());
        assert_eq!(
            watch.shown().unwrap().1,
            None,
            "the chase camera sees the body"
        );
        let map = Range::layout();
        let chase_view = watch.camera(&map, 0.).unwrap();
        watch.cycle(&map, &at);
        assert_eq!(watch.view, View::Free);
        let free = watch.camera(&map, 0.).unwrap();
        assert!(free.translation.distance(chase_view.translation) < 1e-5);
        assert!((free.rotation * Vec3::NEG_Z).distance(chase_view.rotation * Vec3::NEG_Z) < 1e-4);
        watch.cycle(&Range::layout(), &at);
        assert_eq!(watch.view, View::Eyes);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn replay_iff_follows_the_viewpoint_and_yields_to_clean_footage_and_overlay() {
        use net::Iff;
        let (dir, replay) = recording();
        let mut watch = Watch::default();
        watch.start(replay);
        assert_eq!(watch.iff_team(Iff::Names), None, "no team in deathmatch");
        watch.scores[0].team = Some(Team::Gold);
        watch.scores.push(Score {
            id: 9,
            team: Some(Team::Blue),
            ..default()
        });
        assert_eq!(watch.iff_team(Iff::Names), Some(Team::Gold));
        watch.look(1);
        assert_eq!(watch.iff_team(Iff::Reticle), Some(Team::Blue));
        watch.view = View::Chase;
        assert_eq!(watch.iff_team(Iff::Reticle), None);
        assert_eq!(watch.iff_team(Iff::LineOfSight), Some(Team::Blue));
        watch.view = View::Free;
        assert_eq!(watch.iff_team(Iff::Reticle), None);
        assert_eq!(watch.iff_team(Iff::Off), None);
        watch.hide.hud = true;
        assert_eq!(watch.iff_team(Iff::Names), None);
        watch.hide.hud = false;
        watch.overlay = true;
        assert_eq!(watch.iff_team(Iff::Names), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_overlay_tags_every_living_soldier_in_view_but_the_one_watched() {
        let (dir, replay) = recording();
        let mut watch = Watch::default();
        watch.start(replay);
        assert!(watch.tags().is_empty(), "the overlay starts off");
        watch.overlay = true;
        let ids = |w: &mut Watch| w.tags().iter().map(|t| t.pose.id).collect::<Vec<_>>();
        // Through the recording player's eyes only the other soldier shows.
        assert_eq!(ids(&mut watch), [9]);
        let at = Transform::default();
        watch.cycle(&Range::layout(), &at);
        let tags = watch.tags();
        assert_eq!(tags.iter().map(|t| t.pose.id).collect::<Vec<_>>(), [ME, 9]);
        assert_eq!(tags[0].name, "Sjuul");
        assert_eq!(tags[1].name, "Soldier 9", "a soldier the scores lack");
        assert!(tags[0].head().y > tags[0].pose.feet.y + tags[0].pose.height);
        // The player followed is a friend; without teams others are enemies.
        let me = watch.viewer();
        assert!(tags.iter().all(|t| t.friend == (Some(t.pose.id) == me)));
        // The fallen get no tag.
        watch.advance(1.5);
        assert_eq!(ids(&mut watch), [9]);
        watch.overlay = false;
        assert!(watch.tags().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn labels_show_friends_in_blue_enemies_in_gold_and_health_as_the_scoreboard() {
        use super::super::{match_hud::team_color, scoreboard::status};
        let score = |id, team| Score {
            id,
            name: format!("P{id}"),
            team,
            ..default()
        };
        let teams = [
            score(1, Some(Team::Gold)),
            score(2, Some(Team::Gold)),
            score(3, Some(Team::Blue)),
        ];
        let label = |scores: &[Score], id, hp| {
            let mut pose = pose(id, 0., true);
            pose.hp = hp;
            Tag::new(&pose, scores, Some(1)).label()
        };
        // The colour says friend or enemy of the player followed, who plays
        // for Gold here.
        for (id, color) in [(1, Team::Blue), (2, Team::Blue), (3, Team::Gold)] {
            assert_eq!(
                label(&teams, id, 90)[0],
                (format!("P{id}"), team_color(color))
            );
        }
        let alone = [score(1, None), score(2, None)];
        assert_eq!(label(&alone, 1, 90)[0].1, team_color(Team::Blue));
        assert_eq!(label(&alone, 2, 90)[0].1, team_color(Team::Gold));
        for hp in [100, 70, 69, 35, 34, 1] {
            let health = (format!(" ({hp}hp)"), status(Some(hp)).1);
            assert_eq!(label(&teams, 2, hp)[1], health);
        }
    }

    #[test]
    fn a_point_ahead_maps_onto_the_screen_and_one_behind_does_not() {
        use bevy::camera::CameraProjection;
        let lens = PerspectiveProjection {
            aspect_ratio: 2.,
            ..default()
        };
        // The camera at the origin looks down -z.
        let clip_from_world = lens.get_clip_from_view();
        let size = vec2(800., 400.);
        let centre = screen(clip_from_world, vec3(0., 0., -10.), size).unwrap();
        assert!(centre.distance(vec2(400., 200.)) < 1e-3, "{centre}");
        let up_left = screen(clip_from_world, vec3(-1., 1., -10.), size).unwrap();
        assert!(up_left.x < 400. && up_left.y < 200., "{up_left}");
        assert_eq!(screen(clip_from_world, vec3(0., 0., 10.), size), None);
        assert_eq!(screen(clip_from_world, vec3(100., 0., -1.), size), None);
        // Seen from a moved camera the same rules hold.
        let camera = Transform::from_xyz(0., 0., -20.).looking_to(Vec3::Z, Vec3::Y);
        let moved = clip_from_world * camera.to_matrix().inverse();
        assert!(screen(moved, vec3(0., 0., -10.), size).is_some());
        assert_eq!(screen(moved, vec3(0., 0., -30.), size), None);
    }

    #[test]
    fn the_chase_camera_sits_behind_and_above_and_never_behind_a_wall() {
        let map = Range::layout();
        let player = pose(ME, 0., true);
        let pivot = player.feet + Vec3::Y * (player.height - 0.15);
        let behind = chase(&map, &player, vec2(0., 0.35), CHASE);
        let facing = Quat::from_rotation_y(player.yaw) * Vec3::NEG_Z;
        assert!((behind.translation - pivot).dot(facing) < -1., "{behind:?}");
        assert!(behind.translation.y > pivot.y);
        let look = behind.rotation * Vec3::NEG_Z;
        assert!(look.dot((pivot - behind.translation).normalize()) > 0.999);
        // Find a spot with a wall close behind somebody facing away from it.
        let near_wall = (-40..40)
            .flat_map(|x| (-40..40).map(move |z| vec3(x as f32, 0., z as f32)))
            .find(|feet| {
                let head = *feet + Vec3::Y * 1.6;
                map.ray(head, Vec3::Z, 2.).is_some() && map.ray(head, Vec3::NEG_Z, 6.).is_none()
            })
            .expect("the range has a wall somewhere");
        let mut player = player;
        player.feet = near_wall;
        let pivot = near_wall + Vec3::Y * (player.height - 0.15);
        let camera = chase(&map, &player, Vec2::ZERO, 8.);
        let gap = camera.translation - pivot;
        assert!(gap.length() < 2., "pulled in to the wall: {gap}");
        assert!(map.ray(pivot, gap.normalize(), gap.length()).is_none());
    }

    #[test]
    fn the_free_camera_flies_where_it_looks() {
        let start = vec3(0., 2., 0.);
        // Looking along -z, forward is -z; a quarter turn left looks along -x.
        assert!(fly(start, Vec2::ZERO, Vec3::Z, 6., 0.5).distance(vec3(0., 2., -3.)) < 1e-5);
        let left = vec2(std::f32::consts::FRAC_PI_2, 0.);
        assert!(fly(start, left, Vec3::Z, 6., 0.5).distance(vec3(-3., 2., 0.)) < 1e-5);
        // Up is straight up even when looking down; strafing stays level.
        let down = vec2(0., -1.);
        assert!(fly(start, down, Vec3::Y, 2., 1.).distance(vec3(0., 4., 0.)) < 1e-5);
        assert!(fly(start, down, Vec3::X, 2., 1.).distance(vec3(2., 2., 0.)) < 1e-5);
    }

    #[test]
    fn shots_play_once_each_and_a_jump_starts_the_effects_afresh() {
        let (dir, replay) = recording();
        let mut watch = Watch::default();
        watch.start(replay);
        // Starting counts as a jump: nothing from before shows.
        assert!(std::mem::take(&mut watch.jumped));
        let fired = |w: &mut Watch| {
            std::mem::take(&mut w.fresh)
                .iter()
                .map(|(tick, e)| (*tick, e.seq))
                .collect::<Vec<_>>()
        };
        watch.advance(0.5);
        assert_eq!(fired(&mut watch), [(1016, 16), (1032, 32)]);
        watch.advance(0.);
        assert!(fired(&mut watch).is_empty());
        watch.advance(0.25);
        assert_eq!(fired(&mut watch), [(1048, 48)]);
        assert!(!watch.jumped);
        // Back, or far ahead, is a jump and replays nothing skipped.
        watch.playback.as_mut().unwrap().seek(0.);
        watch.advance(0.);
        assert!(std::mem::take(&mut watch.jumped));
        watch.playback.as_mut().unwrap().seek(1.9);
        watch.advance(0.);
        assert!(watch.jumped && watch.fresh.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Two seconds of the recording player walking at 3.8 m/s along x on
    /// flat ground: aiming from 0.25 to 0.75 s, a grenade thrown at tick 20
    /// that bounces at 30 and goes off at 40, and a jump at 1.5 s.
    fn walk() -> (PathBuf, Replay) {
        let dir = std::env::temp_dir().join(format!("fc-walk-{}", getrandom::u64().unwrap()));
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
        for tick in 0..128u64 {
            let mut me = pose(ME, -20. + tick as f32 * 3.8 * DT, true);
            me.speed = Vec3::X * 3.8;
            me.height = 1.75;
            me.aiming = (16..48).contains(&tick);
            me.jumped = (96..110).contains(&tick);
            let at = vec3(-15., 0.2, 1.);
            rec.record(Frame {
                tick: 1000 + tick,
                poses: vec![me],
                cues: match tick {
                    20 => vec![net::GrenadeCue::Throw(at)],
                    30 => vec![net::GrenadeCue::Bounce(at)],
                    _ => vec![],
                },
                blasts: if tick == 40 { vec![at] } else { vec![] },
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
    fn a_replay_plays_the_watched_soldiers_steps_jumps_and_grenades() {
        let (dir, replay) = walk();
        let mut map = Range::default();
        map.block("ground", vec3(0., -0.5, 0.), vec3(90., 1., 90.), 0);
        let mut c = Controls::default();
        let mut watch = Watch::default();
        watch.start(replay);
        watch.jumped = false;
        let mut heard = vec![];
        let mut blasts = vec![];
        // Play the first second in 60 frames, as the viewer would.
        for _ in 0..60 {
            watch.advance(1. / 60.);
            let eye = watch.poses[0].feet + Vec3::Y * 1.6;
            blasts.extend(recorded_sounds(&mut watch, &mut c, &map, eye, false));
            heard.extend(c.sounds.drain(..).map(|s| s.path));
        }
        let banks = [super::super::GRAVEL, super::super::GRASS].concat();
        let steps = heard.iter().filter(|p| banks.contains(p)).count();
        assert!(steps >= 1, "a second's walk is heard: {heard:?}");
        assert_eq!(
            heard.iter().filter(|p| **p == "grenade-spoon.ogg").count(),
            1,
            "one throw"
        );
        assert!(!heard.contains(&"zing.ogg"), "no bullet zing on release");
        assert_eq!(blasts.len(), 1, "one blast, which flashes too");
        assert!(heard.contains(&"frag-blast.ogg"), "and booms: {heard:?}");
        // Paused, the soldiers stand and nothing more is heard.
        watch.playback.as_mut().unwrap().paused = true;
        for _ in 0..10 {
            watch.advance(1. / 60.);
            recorded_sounds(&mut watch, &mut c, &map, Vec3::Y, true);
        }
        assert!(c.sounds.is_empty());
        // Seeking back replays none of the cues again.
        watch.playback.as_mut().unwrap().paused = false;
        watch.playback.as_mut().unwrap().seek(0.1);
        watch.advance(0.);
        assert!(watch.jumped && watch.cues.is_empty() && watch.blasts.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_watched_soldiers_sights_rise_and_fall_as_recorded() {
        let (dir, replay) = walk();
        let mut watch = Watch::default();
        watch.start(replay);
        // The effects take the start's jump on the first frame.
        watch.jumped = false;
        let sights = |w: &Watch| w.view_weapon().unwrap().1.ads;
        assert_eq!(sights(&watch), 0., "at the hip to start");
        watch.advance(0.24);
        assert_eq!(sights(&watch), 0., "not yet aiming");
        watch.advance(0.05);
        let rising = sights(&watch);
        assert!(rising > 0. && rising < 1., "eases up: {rising}");
        watch.advance(0.3);
        assert_eq!(sights(&watch), 1., "up through the sights");
        let fov_drop = watch.view_weapon().unwrap().1.rifle.specs().ads_zoom;
        assert!(fov_drop > 0.);
        assert!(
            !watch.scoped(),
            "a service rifle has iron sights, not a scope"
        );
        watch.advance(0.5);
        assert_eq!(sights(&watch), 0., "back at the hip");
        // A jump lands the sights where the recording stands.
        watch.playback.as_mut().unwrap().seek(0.5);
        watch.advance(0.);
        assert_eq!(sights(&watch), 1.);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_map_this_game_lacks_is_refused_with_its_name() {
        let (dir, mut replay) = recording();
        let path = dir.join("missing.replay");
        replay.header.map = "Atlantis".into();
        assert_eq!(
            world(&replay, &path).err(),
            Some(
                "Atlantis is not on this computer. Join a server running Atlantis to get it."
                    .into()
            )
        );
        replay.header.map = "../Atlantis".into();
        assert_eq!(
            world(&replay, &path).err(),
            Some("This game has no map called ../Atlantis.".into())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Aurora shares Castle's slot. Its recording plays on the copy kept
    /// beside it, and a broken copy is a message, not a crash (#746).
    #[test]
    fn a_custom_map_recording_plays_on_its_own_map_not_castle() {
        let (dir, mut replay) = recording();
        let path = dir.join("aurora.replay");
        replay.header.map = "Aurora".into();
        let bytes = include_bytes!("../assets/maps/oasis.map.json");
        std::fs::write(crate::replay::map_path(&path), bytes).unwrap();
        let world = world(&replay, &path).unwrap();
        let file: crate::sim::maps::MapFile = serde_json::from_slice(bytes).unwrap();
        assert_eq!(world.3, Level::Castle);
        assert_eq!(world.0.len(), file.to_range(Level::Castle).unwrap().0.len());
        assert_eq!(world.4, Some(sha2::Sha256::digest(bytes).into()));
        // Another custom map is another scene, even in the same slot.
        let mut other = file;
        other.id = "dunes".into();
        let other_bytes = serde_json::to_vec(&other).unwrap();
        let other_path = dir.join("dunes.replay");
        std::fs::write(crate::replay::map_path(&other_path), &other_bytes).unwrap();
        assert_ne!(super::world(&replay, &other_path).unwrap().4, world.4);
        std::fs::write(crate::replay::map_path(&path), b"{").unwrap();
        let broken = super::world(&replay, &path).err().unwrap();
        assert!(broken.starts_with("Cannot read the map Aurora"), "{broken}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_mouse_turns_a_free_camera_like_a_soldier_unless_it_shows_the_pointer() {
        let mut prefs = super::super::settings::Settings::default();
        (prefs.sensitivity, prefs.invert) = (0.5, false);
        let look = turned(Vec2::ZERO, vec2(100., 50.), &prefs);
        assert!(
            look.distance(vec2(-0.1, -0.05)) < 1e-6,
            "right and down: {look}"
        );
        prefs.invert = true;
        assert!(turned(Vec2::ZERO, vec2(0., 50.), &prefs).y > 0.);
        assert_eq!(
            turned(Vec2::ZERO, vec2(0., 1e6), &prefs).y,
            1.5,
            "not over the top"
        );

        let mut watch = Watch {
            open: true,
            ..default()
        };
        assert!(!watch.steering(), "only the free camera takes the mouse");
        watch.view = View::Free;
        assert!(watch.steering());
        watch.pointer = true;
        assert!(!watch.steering());
    }

    #[test]
    fn hud_and_crosshair_hide_apart_and_come_back_as_they_were() {
        use super::super::{demo_view::DemoView, settings::Settings};
        let mut app = App::new();
        app.init_resource::<Watch>()
            .init_resource::<DemoView>()
            .init_resource::<Settings>()
            .init_resource::<Controls>()
            .init_resource::<Veiled>()
            .add_systems(First, unveil)
            .add_systems(PostUpdate, veil);
        let world = app.world_mut();
        let panel = world.spawn(Node::default()).id();
        let off = world.spawn((Node::default(), Visibility::Hidden)).id();
        let scope = world.spawn((Node::default(), GlobalZIndex(-30))).id();
        let readout = world.spawn((Node::default(), GlobalZIndex(-20))).id();
        let dot = world.spawn((Node::default(), scene::Reticle)).id();
        let mut hidden = |hide: Hide, demo: bool| {
            let mut view = DemoView::default();
            (view.open, view.hide) = (demo, hide);
            app.insert_resource(view);
            let mut watch = app.world_mut().resource_mut::<Watch>();
            (watch.open, watch.hide) = (!demo, hide);
            app.update();
            [panel, off, scope, readout, dot]
                .map(|e| *app.world().get::<Visibility>(e).unwrap() == Visibility::Hidden)
        };
        let hide = |hud, crosshair| Hide { hud, crosshair };
        for demo in [false, true] {
            assert_eq!(
                hidden(hide(true, false), demo),
                [true, true, false, true, false]
            );
            assert_eq!(
                hidden(hide(false, true), demo),
                [false, true, false, false, true]
            );
            assert_eq!(
                hidden(hide(true, true), demo),
                [true, true, false, true, true]
            );
            assert_eq!(
                hidden(hide(false, false), demo),
                [false, true, false, false, false]
            );
        }
    }
}
