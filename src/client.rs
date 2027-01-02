#[path = "ambience.rs"]
mod ambience;
#[path = "ambient_occlusion.rs"]
mod ambient_occlusion;
#[path = "ammo_hud.rs"]
mod ammo_hud;
#[path = "atmosphere.rs"]
mod atmosphere;
#[path = "auto_lod.rs"]
mod auto_lod;
#[path = "binoculars.rs"]
mod binoculars;
#[path = "callout.rs"]
mod callout;
#[path = "console.rs"]
mod console;
#[path = "debug_geometry.rs"]
mod debug_geometry;
#[path = "decals.rs"]
mod decals;
#[path = "dev_shot.rs"]
mod dev_shot;
#[path = "door_art.rs"]
mod door_art;
#[path = "dynamic_res.rs"]
mod dynamic_res;
#[path = "far_shadow.rs"]
mod far_shadow;
#[path = "feedback.rs"]
mod feedback;
#[path = "flag.rs"]
mod flag;
#[path = "flashlight.rs"]
mod flashlight;
#[path = "foliage.rs"]
mod foliage;
#[path = "fountain.rs"]
mod fountain;
#[path = "frag.rs"]
mod frag;
#[path = "frame_cap.rs"]
mod frame_cap;
#[path = "freeze.rs"]
mod freeze;
#[path = "hud_style.rs"]
mod hud_style;
#[path = "iff.rs"]
mod iff;
#[path = "kill_feed.rs"]
mod kill_feed;
#[path = "lettering.rs"]
mod lettering;
#[path = "loading_screen.rs"]
mod loading_screen;
#[path = "minimap.rs"]
mod minimap;
#[path = "mural.rs"]
mod mural;
#[path = "muzzle_flash.rs"]
mod muzzle_flash;
#[path = "night_vision.rs"]
mod night_vision;
#[path = "pale_stone.rs"]
mod pale_stone;
#[path = "pistol.rs"]
mod pistol;
#[path = "plume.rs"]
mod plume;
#[path = "rocket_launcher.rs"]
mod rocket_launcher;
mod rustle;
#[path = "scope.rs"]
mod scope;
#[path = "security_gate.rs"]
mod security_gate;
#[path = "shards.rs"]
mod shards;
#[path = "sign.rs"]
mod sign;
#[path = "character_profile_client.rs"]
mod character_profile;
use character_profile::Profiles;
#[path = "eye_optics.rs"]
mod eye_optics;
#[path = "face_material.rs"]
mod face_material;
#[path = "skin.rs"]
mod skin;
#[path = "trace.rs"]
mod trace;
#[path = "vitals.rs"]
mod vitals;
#[path = "volume.rs"]
mod volume;
#[path = "wounds.rs"]
mod wounds;
use crate::injury;
use bevy::audio::AddAudioSource;
#[path = "directional.rs"]
mod directional;
#[path = "fullscreen.rs"]
mod fullscreen;
#[path = "garment.rs"]
mod garment;
#[path = "grenade_audio.rs"]
mod grenade_audio;
#[path = "impact_prediction.rs"]
mod impact_prediction;
#[path = "killcam.rs"]
mod killcam;
#[path = "kit.rs"]
mod kit;
#[path = "kit_morphs.rs"]
mod kit_morphs;
#[path = "kit_menu.rs"]
mod kit_menu;
#[path = "rifle_models.rs"]
mod rifle_models;
#[path = "spectate.rs"]
mod spectate;
#[path = "view_finish.rs"]
mod view_finish;
use crate::{net, sim};
#[path = "bamboo.rs"]
mod bamboo;
#[path = "cache_settings.rs"]
mod cache_settings;
#[path = "creek.rs"]
mod creek;
#[path = "embassy_light.rs"]
mod embassy_light;
#[path = "facade_batches.rs"]
mod facade_batches;
#[path = "geranium.rs"]
mod geranium;
#[path = "glazing.rs"]
mod glazing;
#[path = "indirect.rs"]
mod indirect;
pub use indirect::bake_map;
#[path = "gpu_mesh.rs"]
mod gpu_mesh;
#[path = "instances.rs"]
mod instances;
#[path = "lagoon.rs"]
mod lagoon;
#[path = "lamps.rs"]
mod lamps;
#[path = "level_editor.rs"]
mod level_editor;
#[path = "match_hud.rs"]
mod match_hud;
#[path = "match_lobby.rs"]
mod match_lobby;
#[path = "meadow.rs"]
mod meadow;
#[path = "mesh_edit.rs"]
mod mesh_edit;
#[path = "mist.rs"]
mod mist;
#[path = "parallax.rs"]
mod parallax;
#[cfg(target_os = "macos")]
#[path = "raw_mouse.rs"]
mod raw_mouse;
#[path = "scene.rs"]
mod scene;
#[path = "scenery_tiles.rs"]
mod scenery_tiles;
#[path = "scoreboard.rs"]
mod scoreboard;
#[path = "screenshot.rs"]
mod screenshot;
#[path = "server_controls.rs"]
mod server_controls;
#[path = "settings.rs"]
mod settings;
#[path = "shafts.rs"]
mod shafts;
#[path = "sky.rs"]
mod sky;
#[path = "surface_pick.rs"]
mod surface_pick;
#[path = "surfaces.rs"]
mod surfaces;
#[path = "texture_stream.rs"]
mod texture_stream;
#[path = "thin_prepass.rs"]
mod thin_prepass;
#[path = "variation.rs"]
mod variation;
#[path = "wall_visibility.rs"]
mod wall_visibility;
use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use sim::*;
#[path = "demo_view.rs"]
mod demo_view;
#[path = "escape_menu.rs"]
mod escape_menu;
#[path = "frame_log.rs"]
mod frame_log;
#[path = "main_menu.rs"]
mod main_menu;
#[path = "theater.rs"]
mod theater;
#[path = "watch.rs"]
mod watch;
#[derive(Component)]
struct Hud;
#[derive(Component)]
struct DiagnosticTitle;
#[derive(Component)]
struct DownPromptPanel;
/// The open or close offer for the door in view (#270).
#[derive(Component)]
struct DoorPrompt;
#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Stance {
    #[default]
    Standing,
    Crouched,
    Prone,
}
impl Stance {
    fn step(self, down: bool) -> Self {
        match (self, down) {
            (Self::Standing, true) | (Self::Prone, false) => Self::Crouched,
            (_, true) => Self::Prone,
            (_, false) => Self::Standing,
        }
    }
}
/// Length of the glowing streak a tracer round draws as it flies.
const TRACER_STREAK: f32 = 4.;
/// A short shot's streak slows to stay up at least this long, so it shows.
const TRACER_MIN_LIFE: f32 = 0.035;
/// Fired shots remembered by shooter and sequence, so a late confirmation
/// never draws a second tracer.
const TRACER_MEMORY: usize = 256;

/// A tracer round in flight (#206): a short streak that leaves the
/// firing-time muzzle and runs along the bullet's path to its impact. It is
/// fixed in the world, so it never follows the shooter. The slight arc
/// follows the bullet's gravity drop.
struct Tracer {
    /// The shooter and their shot sequence.
    key: (u64, u64),
    start: Vec3,
    end: Vec3,
    created: f32,
    /// The bullet's speed in metres per second.
    speed: f32,
}

impl Tracer {
    fn new(key: (u64, u64), start: Vec3, end: Vec3, now: f32, speed: f32) -> Option<Self> {
        (start.distance_squared(end) > 0.01).then_some(Self {
            key,
            start,
            end,
            created: now,
            speed,
        })
    }

    fn point(&self, t: f32) -> Vec3 {
        let drop = injury::bullet_drop(self.start.distance(self.end), self.speed);
        self.start.lerp(self.end, t) + Vec3::Y * drop * t * (1. - t)
    }

    /// The streak's tail and head as fractions of the path, or None once it
    /// has reached the impact. On its firing frame the streak starts at the
    /// muzzle; then it runs on at the bullet's speed.
    fn span(&self, now: f32) -> Option<(f32, f32)> {
        let length = self.start.distance(self.end);
        let speed = self.speed.min(length / TRACER_MIN_LIFE);
        let tail = speed * (now - self.created).max(0.);
        (tail < length).then(|| (tail / length, (tail + TRACER_STREAK).min(length) / length))
    }
}

#[derive(Resource, Default)]
struct Controls {
    feedback: bool,
    draft: Option<String>,
    /// The console's input line while it is open.
    console: Option<String>,
    throttle: net::chat::Throttle,
    waiting: bool,
    view: crate::playback::View,
    active: bool,
    movement: Vec2,
    stance: Stance,
    peek: i8,
    jump: bool,
    aim: settings::AimState,
    fire: bool,
    click_view: Option<fc_server::rewind::View>,
    held: bool,
    respawn: bool,
    /// Throw a frag on the next tick.
    throw: bool,
    /// Open or close the door in view on the next tick (#270).
    interact: bool,
    /// Put this weapon in hand on the next tick.
    switch: Option<WeaponSlot>,
    /// Offline frags and smoke grenades still in the air.
    frags: Vec<Frag>,
    /// Offline smoke clouds.
    smokes: Vec<sim::Smoke>,
    /// Offline 40mm detonations still to show and play (#490).
    launched: Vec<Vec3>,
    /// Offline rockets in flight, which the offline game judges.
    rounds: Vec<(sim::rocket::Launch, sim::rocket::Rocket)>,
    /// Launches and impacts of rockets still to draw.
    rocket_cues: Vec<net::GrenadeCue>,
    unmatched_blasts: Vec<(Vec3, f32, BlastEvent)>,
    /// The stage of the rocket reload last heard.
    rocket_stage: Option<sim::rocket::Stage>,
    /// How hard a warhead is still shaking the view, 0 to 1.
    jolt: f32,
    /// Offline motion sensors and when each was set down.
    sensors: Vec<(Vec3, f32)>,
    down_since: Option<std::time::Instant>,
    hits: u32,
    incoming: [Option<(Vec3, f32)>; 3],
    semi: bool,
    reload_stage: usize,
    reload_view: ReloadView,
    previous_ads: f32,
    previous_gait: Vec2,
    previous_weapon: Vec3,
    reload: bool,
    debug: bool,
    diagnostics: bool,
    /// Draw every bullet impact in red.
    red_impacts: bool,
    reveal: bool,
    /// Asked for noclip flight from the admin menu (#616). The player's own
    /// `noclip` follows it once the input is applied.
    noclip: bool,
    /// Held sink key while flying; `jump` holds the rise key then.
    sink: bool,
    elapsed: f32,
    sounds: Vec<Sound>,
    /// A grenade's pin was pulled since the last tick, for a demo.
    pin: bool,
    last_grenade_contact: Option<(f32, Vec3)>,
    /// Who hears positioned sounds instead of the player: the killer while
    /// the killcam replays (#252), or the teammate being watched (#267).
    listener: Option<Player>,
    /// The killcam is replaying; a click does not respawn.
    killcam: bool,
    /// Watching a teammate, whose eyes a click cycles (#267).
    spectating: bool,
    step_index: u32,
    movement_audio: std::collections::HashMap<u64, MovementAudio>,
    walkers: std::collections::HashMap<u64, (Vec3, f32, usize, bool)>,
    impact_index: usize,
    zing_index: usize,
    /// Offline bullets still in the air.
    flights: Vec<(u64, injury::Flight)>,
    /// Offline shots fired, numbering them like a server's shot sequence.
    shots_fired: u64,
    hop_index: usize,
    /// Elapsed time of the last local takeoff and landing cues. A network
    /// correction can replay a transition; the gap keeps each cue single.
    hop_cues: (f32, f32),
    marks: std::collections::VecDeque<Impact>,
    tracers: Vec<Tracer>,
    /// Shots whose firing has been seen, newest last.
    fired: std::collections::VecDeque<(u64, u64)>,
    /// Rounds in flight, for the growth they pass to sway (#758).
    passes: Vec<rustle::Pass>,
    confirmed_shot: Option<Shot>,
    hitmarker: Hitmarker,
    /// The player's own impacts shown before the server confirms them.
    predictions: impact_prediction::Predictions,
}
impl Controls {
    fn submit(&mut self, session: &mut net::Client, line: String) {
        if let Some(message) = server_controls::noclip_command(self, session.admin(), &line) {
            session.echo(&message);
            session.chat_log().notice(message);
        } else {
            session.say(line);
        }
    }

    /// Removes the marks of a predicted impact the server did not confirm.
    fn retract(&mut self, key: impact_prediction::Key) {
        self.marks.retain(|m| m.provisional != Some(key));
    }

    /// Keeps the marks of a predicted impact the server confirmed.
    fn settle(&mut self, key: impact_prediction::Key) {
        for mark in self.marks.iter_mut().filter(|m| m.provisional == Some(key)) {
            mark.provisional = None;
        }
    }

    /// Starts the tracer of a shot as it is fired, toward where it would
    /// strike the map. Each shot, by shooter and sequence, starts once.
    fn fire_tracer(&mut self, key: (u64, u64), shot: Shot, rifle: RifleVariant) {
        if self.fired.contains(&key) {
            return;
        }
        if self.fired.len() == TRACER_MEMORY {
            self.fired.pop_front();
        }
        self.fired.push_back(key);
        let end = shot.hit.map_or(shot.end, |h| h.point);
        let speed = rifle.specs().muzzle_speed;
        self.passes
            .push(rustle::Pass::new(key, shot.muzzle, end, speed));
        if shot.tracer {
            self.tracers
                .extend(Tracer::new(key, shot.muzzle, end, self.elapsed, speed));
        }
    }

    /// Moves a flying tracer's impact to where the server says the shot
    /// landed. A shot whose firing was never seen starts its tracer now.
    fn land_tracer(&mut self, key: (u64, u64), shot: Shot, rifle: RifleVariant) {
        if !self.fired.contains(&key) {
            self.fire_tracer(key, Shot { hit: None, ..shot }, rifle);
        } else {
            if let Some(tracer) = self.tracers.iter_mut().find(|t| t.key == key) {
                tracer.end = shot.end;
            }
            // Growth past where it landed stays still.
            if let Some(pass) = self.passes.iter_mut().find(|p| p.key == key) {
                pass.stop = shot.end;
            }
        }
    }
}

#[derive(Resource)]
struct RangeAudio(std::collections::HashMap<&'static str, Handle<AudioSource>>);

const GRAVEL: [&str; 4] = ["gravel0.ogg", "gravel1.ogg", "gravel2.ogg", "gravel3.ogg"];
const PAVEMENT: [&str; 4] = [
    "pavement0.ogg",
    "pavement1.ogg",
    "pavement2.ogg",
    "pavement3.ogg",
];
const TILE: [&str; 4] = ["tile0.ogg", "tile1.ogg", "tile2.ogg", "tile3.ogg"];
const STEEL: [&str; 4] = ["steel0.ogg", "steel1.ogg", "steel2.ogg", "steel3.ogg"];
const SPLASH: [&str; 4] = ["splash0.ogg", "splash1.ogg", "splash2.ogg", "splash3.ogg"];
/// A jump landing in water: one whole plunge, not a footstep (#844).
const PLUNGE: [&str; 2] = ["plunge0.ogg", "plunge1.ogg"];
const BOARDS: [&str; 4] = ["boards0.ogg", "boards1.ogg", "boards2.ogg", "boards3.ogg"];
const STONE: [&str; 4] = ["stone0.ogg", "stone1.ogg", "stone2.ogg", "stone3.ogg"];
const STAIRS: [&str; 4] = ["stairs0.ogg", "stairs1.ogg", "stairs2.ogg", "stairs3.ogg"];
const LEAVES: [&str; 4] = ["leaves0.ogg", "leaves1.ogg", "leaves2.ogg", "leaves3.ogg"];
const GRASS: [&str; 4] = ["grass0.ogg", "grass1.ogg", "grass2.ogg", "grass3.ogg"];

#[derive(Component)]
struct CrawlAudio;

fn crawl_audio(
    p: Res<Player>,
    controls: Res<Controls>,
    mut sinks: Query<&mut AudioSink, With<CrawlAudio>>,
    time: Res<Time<Real>>,
    master: Res<volume::MasterVolume>,
    mut gain: Local<f32>,
) {
    let Ok(mut sink) = sinks.single_mut() else {
        return;
    };
    let speed = p.speed.length();
    let moving =
        controls.active && p.health.hp > 0 && p.height < 1. && p.velocity == 0. && speed > 0.1;
    let target = if moving {
        0.78 * (speed / 0.85).min(1.)
    } else {
        0.
    };
    let ramp = 6. * time.delta_secs();
    *gain += (target - *gain).clamp(-ramp, ramp);
    sink.set_volume(bevy::audio::Volume::Linear(*gain * master.audible()));
    if *gain == 0. {
        if !sink.is_paused() {
            sink.pause();
        }
    } else {
        sink.set_speed((speed / 0.85).clamp(0.82, 1.12));
        if sink.is_paused() {
            sink.play();
        }
    }
}

/// Hard breathing that builds while you sprint and settles after (#187).
///
/// `effort` climbs to 1 over about six seconds of sprinting and drains over
/// about four once you stop. The loop is only heard while sprinting; when the
/// sprint ends it fades out over a beat instead of cutting off.
#[derive(Default, Clone, Copy, Debug, PartialEq)]
struct Breath {
    effort: f32,
    gain: f32,
}

impl Breath {
    const BUILD: f32 = 6.;
    const RECOVER: f32 = 4.;
    const FADE_IN: f32 = 0.6;
    const FADE_OUT: f32 = 1.5;
    const QUIET: f32 = 0.08;
    const LOUD: f32 = 0.25;

    /// Advance by `dt` seconds; returns the loop's gain and playback speed.
    fn step(&mut self, sprinting: bool, dt: f32) -> (f32, f32) {
        self.effort = if sprinting {
            (self.effort + dt / Self::BUILD).min(1.)
        } else {
            (self.effort - dt / Self::RECOVER).max(0.)
        };
        let target = if sprinting {
            Self::QUIET + (Self::LOUD - Self::QUIET) * self.effort
        } else {
            0.
        };
        let ramp = if target > self.gain {
            Self::LOUD / Self::FADE_IN
        } else {
            Self::LOUD / Self::FADE_OUT
        } * dt;
        self.gain += (target - self.gain).clamp(-ramp, ramp);
        (self.gain, 0.9 + 0.25 * self.effort)
    }
}

#[derive(Component)]
struct BreathAudio;

fn breath_audio(
    p: Res<Player>,
    controls: Res<Controls>,
    mut sinks: Query<&mut AudioSink, With<BreathAudio>>,
    time: Res<Time<Real>>,
    master: Res<volume::MasterVolume>,
    mut breath: Local<Breath>,
) {
    let Ok(mut sink) = sinks.single_mut() else {
        return;
    };
    let sprinting = controls.active
        && p.health.hp > 0
        && p.jog
        && p.velocity == 0.
        && !p.jumped
        && p.speed.xz().length() > SPRINT_THRESHOLD;
    let (gain, speed) = breath.step(sprinting, time.delta_secs());
    sink.set_volume(bevy::audio::Volume::Linear(gain * master.audible()));
    if gain == 0. {
        if !sink.is_paused() {
            sink.pause();
        }
    } else {
        sink.set_speed(speed);
        if sink.is_paused() {
            sink.play();
        }
    }
}

/// Whether the rifle is drawn with `slot` in hand. The 40mm launcher hangs
/// under the rifle, so holding it keeps the rifle up (#210); a grenade puts
/// the rifle away.
fn rifle_in_hand(slot: WeaponSlot) -> bool {
    matches!(
        slot,
        WeaponSlot::Rifle | WeaponSlot::Launcher | WeaponSlot::Pistol
    )
}

fn preload_audio(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        CrawlAudio,
        AudioPlayer::new(assets.load("crawl.ogg")),
        PlaybackSettings::LOOP.paused(),
    ));
    commands.spawn((
        BreathAudio,
        AudioPlayer::new(assets.load("breath.ogg")),
        PlaybackSettings::LOOP.paused(),
    ));

    let paths = [
        "stand.ogg",
        "crawl-0.ogg",
        "crawl-1.ogg",
        "crouch.ogg",
        "prone.ogg",
        "rise.ogg",
        "reload-out.ogg",
        "reload-in.ogg",
        "reload-bolt.ogg",
        "shot.ogg",
        "blast-far.ogg",
        "blast-room.ogg",
        "frag-blast.ogg",
        "grenade-land.ogg",
        "grenade-rebound.ogg",
        "shot-embassy.ogg",
        "shot-m4.ogg",
        "shot-mk12.ogg",
        "shot-hall.ogg",
        "shot-far.ogg",
        "dry-fire.ogg",
        "weapon-draw.ogg",
        "bolt-out.ogg",
        "bolt-in.ogg",
        "bolt-lock.ogg",
        "pistol-out.ogg",
        "pistol-in.ogg",
        "pistol-lock.ogg",
        "zing-alt.ogg",
        "shot-m24.ogg",
        "shot-m82.ogg",
        "shot-sopmod.ogg",
        "shot-m18.ogg",
        "metal.ogg",
        "dirt.ogg",
        "wood.ogg",
        "stone.ogg",
        MASONRY_IMPACT,
        "grit.ogg",
        "body.ogg",
        "zing.ogg",
        "round-tick.ogg",
        "round-win.ogg",
        "round-loss.ogg",
        "wound-limb.ogg",
        "wound.ogg",
        "hit-body.ogg",
        "hit-body-2.ogg",
        "hit-body-3.ogg",
        "hit.ogg",
        "hit-kill.ogg", // Round-start signal in freeze::sounds.
        "amb-tree-creak.ogg",
        "grenade-pin.ogg",
        "grenade-soil.ogg",
        "grenade-spoon.ogg",
        "grenade-steel.ogg",
        "grenade-wood.ogg",
        "launcher-fire.ogg",
        "rocket-impact.ogg",
        "rocket-latch.ogg",
        "rocket-launch.ogg",
        "rocket-load.ogg",
        "rocket-lock.ogg",
        "rocket-pass.ogg",
        "smoke-hiss.ogg",
        "smoke-pop.ogg",
        "glass.ogg",
        "glass-alt.ogg",
        "glass-chip.ogg",
        "door-open.ogg",
        "door-close.ogg",
        "gate-open.ogg",
        "gate-close.ogg",
        "impact-rail.ogg",
        "impact-door.ogg",
        "impact-trunk.ogg",
        "impact-water.ogg",
        security_gate::BEEP,
    ];
    commands.insert_resource(RangeAudio(
        paths
            .into_iter()
            .chain(GRAVEL)
            .chain(PAVEMENT)
            .chain(TILE)
            .chain(STEEL)
            .chain(GRASS)
            .chain(SPLASH)
            .chain(PLUNGE)
            .chain(BOARDS)
            .chain(STONE)
            .chain(STAIRS)
            .chain(LEAVES)
            .map(|path| (path, assets.load(path)))
            .collect(),
    ));
}

// Server corrections may repeat, skip or briefly clear a reload tick. Once
// started, the hands, gun and audio run forward together on the client clock.
#[derive(Default)]
struct ReloadView {
    // Capture once so a corrected cooldown cannot rewind the magazine.
    bolt_until: f32,
    duration: f32,
    paused: bool,
    elapsed: Option<f32>,
}
impl ReloadView {
    fn step(&mut self, remaining: f32, rifle: RifleVariant, cooldown: f32, cancel: bool) {
        let specs = rifle.specs();
        let duration = specs.reload_seconds;
        if self.duration != duration {
            self.elapsed = None;
            self.duration = duration;
        }
        if self.elapsed.is_none() && remaining > 0. {
            // Complete the M24 stroke before taking the support hand off the stock.
            // Both phases share the original reload deadline.
            self.bolt_until = if specs.bolt_action && cooldown > 0. {
                (duration - remaining + cooldown).clamp(0., specs.cooldown)
            } else {
                0.
            };
        }
        self.elapsed = match self.elapsed {
            _ if cancel => None,
            Some(t) if t + net::DT < self.duration => Some(t + net::DT),
            Some(_) if remaining > 0. => Some(self.duration),
            None if remaining > 0. => Some((self.duration - remaining - net::DT).max(0.)),
            _ => None,
        };
    }

    fn magazine(&self, elapsed: f32) -> f32 {
        ((elapsed - self.bolt_until) / (self.duration - self.bolt_until)).clamp(0., 1.)
    }

    fn progress(&self, fraction: f32) -> f32 {
        let fraction = if self.paused { 1. } else { fraction };
        self.elapsed
            .map_or(1., |t| self.magazine(t + fraction * net::DT))
    }
}

struct Sound {
    damp_metal: bool,
    source: Option<Vec3>,
    path: &'static str,
    at: f32,
    volume: f32,
    speed: f32,
}
/// The report `rifle` makes on `level`. The snipers have their own, so
/// switching kits is heard by the shooter and everyone nearby (#240).
fn rifle_report(rifle: RifleVariant, level: Level) -> &'static str {
    match rifle {
        RifleVariant::Carbine => "shot-m4.ogg",
        RifleVariant::Marksman => "shot-mk12.ogg",
        RifleVariant::SniperBolt => "shot-m24.ogg",
        RifleVariant::SniperHeavy => "shot-m82.ogg",
        RifleVariant::Suppressed => "shot-sopmod.ogg",
        RifleVariant::Pistol => "shot-m18.ogg",
        _ if level == Level::Embassy => "shot-embassy.ogg",
        _ => "shot.ogg",
    }
}

/// Farthest a bolt being worked is heard, in metres.
const BOLT_HEARD: f32 = 40.;

/// The bolt worked after a shot from a bolt-action rifle: lifted and drawn
/// back, then pushed home and locked, well inside the rifle's cooldown. A
/// semi-automatic rifle cycles itself and adds nothing. `source` places the
/// cues on a distant shooter, who is heard only within [`BOLT_HEARD`] (#240).
fn bolt_cycle(
    rifle: RifleVariant,
    now: f32,
    distance: f32,
    source: Option<Vec3>,
) -> impl Iterator<Item = Sound> {
    let specs = rifle.specs();
    let strokes: &[(f32, f32)] = if specs.bolt_action && distance < BOLT_HEARD {
        &[(0.30, 1.12), (0.58, 0.86)]
    } else {
        &[]
    };
    strokes.iter().map(move |&(share, speed)| Sound {
        source,
        speed,
        ..Sound::distant(
            "reload-bolt.ogg",
            now + share * specs.cooldown,
            distance,
            0.42,
        )
    })
}

/// Everything one round from `rifle` queues: a single report and, for a bolt
/// action, the bolt worked after it. The echo is in the report itself and sits
/// well below the shot, so a round is heard once (#697). `heard` places a
/// distant shooter's round at their eye and distance; `None` is your own.
fn shot_sounds(
    rifle: RifleVariant,
    level: Level,
    now: f32,
    heard: Option<(Vec3, f32)>,
    speed: f32,
) -> impl Iterator<Item = Sound> {
    let (source, distance, volume) = match heard {
        Some((eye, distance)) => (Some(eye), distance, 0.8),
        None => (None, 0., 1.),
    };
    let report = Sound {
        source,
        speed,
        ..Sound::report(rifle, level, now, distance, volume)
    };
    // Keep the weapon-specific crack. Let the low tail emerge over distance.
    let tail = (distance > 35. && !rifle.suppressed()).then(|| Sound {
        path: "shot-far.ogg",
        source,
        speed: 0.87,
        damp_metal: false,
        at: report.at + 0.035,
        volume: report.volume * 0.55 * ((distance - 35.) / 65.).min(1.),
    });
    std::iter::once(report)
        .chain(tail)
        .chain(bolt_cycle(rifle, now, distance, source))
}

impl Sound {
    /// The report of a round fired `distance` away. A suppressed rifle's is
    /// softer and fades over a much shorter way.
    fn report(rifle: RifleVariant, level: Level, now: f32, distance: f32, volume: f32) -> Self {
        let loudness = rifle.specs().loudness;
        let fade = (1. + distance / 22.) / (1. + distance / (22. * loudness));
        let volume = volume * rifle.report_volume() * fade;
        Self::distant(rifle_report(rifle, level), now, distance, volume)
    }

    fn distant(path: &'static str, now: f32, distance: f32, volume: f32) -> Self {
        Self {
            damp_metal: false,
            source: None,
            path,
            at: now + distance / 343.,
            volume: volume / (1. + distance / 22.),
            speed: 1.,
        }
    }
}

/// What one of your rounds did to a player, for the hitmarker cue (#194).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum HitKind {
    Body,
    Head,
    Kill,
}
impl HitKind {
    /// None when the round did no harm, as on spawn protection.
    fn of(strike: injury::Strike) -> Option<Self> {
        Some(if strike.damage == 0 {
            return None;
        } else if strike.remaining == 0 {
            Self::Kill
        } else if strike.region == injury::Region::Head {
            Self::Head
        } else {
            Self::Body
        })
    }
}

/// Shortest gap between two hitmarker cues. Hits closer together than this
/// play once, so automatic fire never stacks cues into a volume spike.
const HITMARKER_GAP: f32 = 0.05;

/// Paces the attacker's hitmarker cue: a thump for a body hit, a brighter
/// tick for the head and a two-tone confirmation for a kill. The cue is
/// non-spatial, so it is as loud at 300 m as at 3 m, under the master volume.
#[derive(Default)]
struct Hitmarker {
    next_body: usize,
    last: Option<(f32, HitKind)>,
}
impl Controls {
    /// A fatal hit uses the same body impact at +3 dB without a separate chime.
    fn queue_hit(&mut self, kind: HitKind, now: f32) {
        if let Some(cue) = self.hitmarker.cue(kind, now) {
            self.sounds.push(cue);
        }
    }
}
impl Hitmarker {
    fn replaces_world_hit(kind: Option<HitKind>) -> bool {
        matches!(kind, Some(HitKind::Body | HitKind::Kill))
    }

    fn cue(&mut self, kind: HitKind, now: f32) -> Option<Sound> {
        if let Some((at, last)) = self.last
            && now - at < HITMARKER_GAP
            && kind <= last
        {
            return None;
        }
        self.last = Some((now, kind));
        let (path, speed, volume) = match kind {
            HitKind::Body | HitKind::Kill => {
                const TAKES: [(&str, f32, f32); 3] = [
                    ("hit-body.ogg", 1., 0.49),
                    ("hit-body-2.ogg", 0.97, 0.47),
                    ("hit-body-3.ogg", 1.03, 0.51),
                ];
                let (path, speed, volume) = TAKES[self.next_body];
                self.next_body = (self.next_body + 1) % TAKES.len();
                let gain = if kind == HitKind::Kill {
                    std::f32::consts::SQRT_2
                } else {
                    1.
                };
                (path, speed, volume * gain)
            }
            HitKind::Head => ("hit.ogg", 1.3, 0.5),
        };
        Some(Sound {
            damp_metal: false,
            source: None,
            path,
            at: now,
            volume,
            speed,
        })
    }
}

fn wound_sounds(
    previous: injury::Health,
    health: injury::Health,
    now: f32,
) -> impl Iterator<Item = Sound> {
    // Blasts preserve the last bullet region. Only new limb injuries get a limb cue.
    let limbs =
        health.arms.saturating_sub(previous.arms) + health.legs.saturating_sub(previous.legs);
    (previous.hits..health.hits)
        .enumerate()
        .map(move |(i, hit)| Sound {
            damp_metal: false,
            source: None,
            path: if i < usize::from(limbs) {
                "wound-limb.ogg"
            } else {
                "wound.ogg"
            },
            at: now + i as f32 * 0.035,
            speed: if health.hp == 0 && hit + 1 == health.hits {
                0.83
            } else {
                [1., 0.94, 1.05, 0.98][hit as usize % 4]
            },
            volume: 0.87,
        })
}

/// A ten-cell bar for a building grenade throw: `[|||||-----]`.
fn throw_meter(strength: f32) -> String {
    let full = (strength.clamp(0., 1.) * 10.).ceil() as usize;
    format!("[{}{}]", "|".repeat(full), "-".repeat(10 - full))
}

fn on_gravel(point: Vec3) -> bool {
    (point.x.abs() < 8. && (-106.0..2.).contains(&point.z))
        || ((point.x - 11.).abs() < 1.5 && (-16.5..2.5).contains(&point.z))
}

#[path = "impacts.rs"]
mod impacts;

fn surface_cue(h: &Hit) -> (&'static str, f32) {
    use impacts::Surface::*;
    let (surface, gain) = impacts::surface(h);
    let path = match surface {
        Metal => "metal.ogg",
        Stone => "stone.ogg",
        Wood => "wood.ogg",
        Glass => "glass.ogg",
        Water => SPLASH[0],
        Gravel => "grit.ogg",
        Earth => "dirt.ogg",
    };
    (path, gain)
}

/// Sample the surface under the walker, even over water. None silences
/// the whole footfall, including the impact layer of a jump landing.
fn footstep_bank(map: &Range, feet: Vec3) -> Option<[&'static str; 4]> {
    surface_steps(map, feet, map.ground_hit(feet))
}

fn surface_steps(map: &Range, feet: Vec3, hit: Option<Hit>) -> Option<[&'static str; 4]> {
    use sim::material::Base;
    Some(match hit.map(|h| h.name) {
        // Temple's only walkable "bank" solids are the two timber footbridges;
        // they creak underfoot like any boardwalk (#843).
        Some("bank") if map.5.name == "temple" => BOARDS,
        Some("ground") if map.5.name == "temple" => LEAVES,
        Some("stair") if map.5.name == "waldau" => STAIRS,
        // Embassy shares the ground label between paved streets and bare soil.
        Some("ground")
            if map.3 == Level::Embassy
                && hit
                    .and_then(|h| map.0.get(h.surface))
                    .is_some_and(|s| s.color == crate::map_art::COBBLESTONE) =>
        {
            PAVEMENT
        }
        Some("asphalt") => PAVEMENT,
        Some("stone" | "floor" | "roof") => TILE,
        Some("water") => SPLASH,
        Some("wood" | "timber" | "beam") => BOARDS,
        Some("cobble" | "stair") => STONE,
        // Loose stones, such as the Embassy warehouse's ballasted roof (#814).
        Some("gravel") => GRAVEL,
        Some("grass" | "lawn" | "dirt" | "bank") => GRASS,
        Some("ground")
            if map.5.terrain.as_ref().is_some_and(|t| {
                matches!(
                    t.texture,
                    crate::sim::maps::Texture::Track | crate::sim::maps::Texture::Sand
                )
            }) =>
        {
            GRAVEL
        }
        Some("ground") | None
            if map.3 == Level::Embassy || (map.3 == Level::Range && on_gravel(feet)) =>
        {
            GRAVEL
        }
        Some("ground") | None => GRASS,
        _ => match hit.map(|h| h.material.face()) {
            Some(Base::Steel) => STEEL,
            Some(Base::Masonry) => PAVEMENT,
            Some(Base::Wood) => BOARDS,
            _ => GRAVEL,
        },
    })
}

/// A takeoff is one firm push-off step. A landing is both feet striking the
/// ground at once plus a low thud from the surface underneath.
fn hop_sounds(
    map: &Range,
    feet: Vec3,
    landing: bool,
    now: f32,
    distance: f32,
    index: usize,
) -> Vec<Sound> {
    let Some(steps) = footstep_bank(map, feet) else {
        return Vec::new();
    };
    let pitch = [1., 0.96, 1.03, 0.98, 1.05][index % 5];
    let source = (distance > 0.).then_some(feet);
    let fade = (1. - distance / 32.).powi(2);
    let cue = |path, delay: f32, speed: f32, volume: f32| {
        let mut sound = Sound::distant(path, now + delay, distance, volume * fade);
        sound.source = source;
        sound.speed = speed * pitch;
        sound
    };
    if steps == SPLASH {
        // Water is not a floor: kick off with an unpitched wading step, and
        // land with a full plunge and the stride that follows it (#844).
        // Pitching footstep splashes down made a jump sound strange.
        if !landing {
            return vec![cue(steps[index % 4], 0., 1., 0.75)];
        }
        return vec![
            cue(PLUNGE[index % 2], 0., 1., 1.),
            cue(steps[index % 4], 0.16, 1., 0.35),
        ];
    }
    if !landing {
        return vec![cue(steps[index % 4], 0., 1.08, 0.7)];
    }
    let mut sounds = vec![
        cue(steps[2 * (index % 2)], 0., 0.88, 0.95),
        cue(steps[2 * (index % 2) + 1], 0.028, 0.91, 0.85),
    ];
    if let Some(h) = map.ray(feet + Vec3::Y * 0.1, Vec3::NEG_Y, 0.4) {
        let (path, gain) = if h.name == "bank" && steps == BOARDS {
            // A Temple footbridge deck: land on timber, not earth.
            ("wood.ogg", 0.64)
        } else if steps == PAVEMENT || steps == TILE {
            // Asphalt is classified as gravel for bullet strikes.
            ("stone.ogg", 0.68)
        } else {
            surface_cue(&h)
        };
        sounds.push(cue(path, 0.008, 0.72, 0.55 * gain));
    }
    sounds
}

/// Distance-dependent volume for the dull muffled thud when a bullet hits
/// another player (#111): clear at close range, faint between 40-59 m, and
/// silent beyond 59 m.
fn body_hit_volume(distance_m: f32) -> Option<f32> {
    if distance_m > 59.0 {
        return None;
    }
    if distance_m >= 40.0 {
        let t = ((distance_m - 40.0) / 19.0).clamp(0.0, 1.0);
        return Some(0.11 - 0.08 * t);
    }
    let t = (distance_m / 40.0).clamp(0.0, 1.0);
    Some(0.42 * (1.0 - t) + 0.11 * t)
}

/// Subtle bullet flyby "zing" cue when a remote shot passes narrowly past the
/// local player's head without hitting them (#112).
fn near_miss_zing_sound(shot: &Shot, listener: Vec3, now: f32, index: usize) -> Option<Sound> {
    if shot.muzzle.distance(listener) < 2.5 {
        return None;
    }
    let seg = shot.end - shot.muzzle;
    let len_sq = seg.length_squared();
    if len_sq < 1.0 {
        return None;
    }
    let t = ((listener - shot.muzzle).dot(seg) / len_sq).clamp(0.0, 1.0);
    if t <= 0.05 {
        return None;
    }
    let closest = shot.muzzle + seg * t;
    let miss_dist = listener.distance(closest);
    if !(0.15..=2.2).contains(&miss_dist) {
        return None;
    }
    let closeness = 1.0 - ((miss_dist - 0.15) / (2.2 - 0.15)).clamp(0.0, 1.0);
    let volume = 0.12 + 0.30 * closeness * closeness;
    let pitch = [1.0, 0.94, 1.06, 0.97, 1.04][index % 5];
    Some(Sound {
        damp_metal: false,
        source: Some(closest),
        path: ["zing.ogg", "zing-alt.ogg"][index % 2],
        at: now,
        speed: pitch,
        volume,
    })
}

// Layered fragments of grit.ogg with a soft, short debris tail.
const MASONRY_IMPACT: &str = "impact-masonry.ogg";

fn impact_sound(shot: &Shot, listener: Vec3, now: f32, index: usize) -> Option<Sound> {
    let pitch = [1., 0.95, 1.04, 0.98, 1.07, 0.93, 1.02][index % 7];
    if shot.strike.is_some_and(|s| s.immune()) {
        // A muted deflection off spawn protection instead of a body hit.
        let mut sound = Sound::distant("metal.ogg", now, listener.distance(shot.end), 0.35);
        sound.source = Some(shot.end);
        sound.speed = 1.3 * pitch;
        return Some(sound);
    }
    if shot.strike.is_some() {
        let dist = listener.distance(shot.end);
        let volume = body_hit_volume(dist)?;
        let delay = (dist / 343.).min(0.45);
        return Some(Sound {
            damp_metal: false,
            source: Some(shot.end),
            path: "body.ogg",
            at: now + delay,
            speed: 0.86 * pitch,
            volume,
        });
    }
    let h = shot.hit?;
    let (path, gain) = surface_cue(&h);
    // Only projectile contacts use these variants. A hop on a wooden
    // platform, for example, still gets the original low landing thud.
    let path = match (path, h.name) {
        ("glass.ogg", _) => "glass-chip.ogg",
        ("stone.ogg", _) => MASONRY_IMPACT,
        ("metal.ogg", "rail" | "rail support" | "shutter") => "impact-rail.ogg",
        ("wood.ogg", "trunk" | "post") => "impact-trunk.ogg",
        ("wood.ogg", "door") => "impact-door.ogg",
        (_, "water") => "impact-water.ogg",
        _ => path,
    };
    // The bullet's flight already passed before the landing was reported.
    let mut sound = Sound::distant(path, now, listener.distance(h.point), gain);
    sound.source = Some(h.point);
    // Slow the steel resonance without stretching its ring.
    // Footsteps and spawn protection share this clip but keep their own tone.
    sound.damp_metal = path == "metal.ogg";
    sound.speed = if sound.damp_metal {
        0.57 * pitch
    } else {
        pitch
    };
    Some(sound)
}

struct Impact {
    hit: Hit,
    /// For the mark where a round came out of the cover it pierced: the
    /// round's direction.
    exit: Option<Vec3>,
    confirmed: f32,
    /// The predicted shot this mark shows until the server confirms it (#207).
    provisional: Option<impact_prediction::Key>,
}
impl Impact {
    fn new(mut hit: Hit, plate_x: f32, confirmed: f32) -> Self {
        // Preserve the server's original world-space point for shot inspection.
        if hit.name == "moving plate" {
            hit.point.x -= plate_x;
        }
        Self {
            hit,
            exit: None,
            confirmed,
            provisional: None,
        }
    }
    /// The exit mark of a round that pierced the cover it entered at
    /// `entry` and flew on to `next`, on the far face of that cover.
    fn exit(map: &Range, entry: Hit, next: Vec3, confirmed: f32) -> Option<Self> {
        if entry.name == "moving plate" {
            return None;
        }
        let path = (next - entry.point).try_normalize()?;
        let (point, normal) = injury::exit_wound(map, &entry, path)?;
        Some(Self {
            hit: Hit {
                point,
                normal,
                ..entry
            },
            exit: Some(path),
            confirmed,
            provisional: None,
        })
    }
    fn position(&self, map: &Range) -> Vec3 {
        let mut point = self.hit.point;
        if self.hit.name == "moving plate" {
            point.x += map.0[self.hit.surface].pose.translation.x;
        }
        point
    }
}
/// Marks where a landed shot entered the cover it pierced, where it came
/// out of that cover and where it stopped.
fn mark_shot(
    c: &mut Controls,
    map: &Range,
    shot: &Shot,
    plate_x: f32,
    provisional: Option<impact_prediction::Key>,
) {
    let next = shot.hit.map_or(shot.end, |h| h.point);
    let exit = (shot.entry).and_then(|h| Impact::exit(map, h, next, c.elapsed));
    let marks = (shot.entry.into_iter().chain(shot.hit))
        .map(|h| Impact::new(h, plate_x, c.elapsed))
        .collect::<Vec<_>>();
    for mut mark in marks.into_iter().chain(exit) {
        if c.marks.len() >= 100 {
            c.marks.pop_front();
        }
        mark.provisional = provisional;
        c.marks.push_back(mark);
    }
}
#[path = "browser.rs"]
pub mod browser;
#[path = "host.rs"]
mod host;
#[path = "pick_list.rs"]
mod pick_list;
/// `menu` opens the main menu over the offline range (#339).
pub fn run(link: Option<net::Client>, lobby: bool, latency: u64, level: Level, menu: bool) {
    launch(link, lobby, latency, level, menu, false, None);
}

/// Plays the demo at `path`, then opens the main menu.
pub fn play_demo(path: &std::path::Path) -> std::io::Result<()> {
    let demo = demo_view::load(path).map_err(std::io::Error::other)?;
    launch(None, false, 0, Level::Range, true, false, Some(demo));
    Ok(())
}

pub fn practice(link: net::Client, level: Level) {
    launch(Some(link), false, 0, level, false, true, None);
}

fn launch(
    link: Option<net::Client>,
    lobby: bool,
    latency: u64,
    level: Level,
    menu: bool,
    practice: bool,
    demo: Option<demo_view::Loaded>,
) {
    let mut app = App::new();
    let plugins = DefaultPlugins;
    #[cfg(feature = "fps-profile")]
    let plugins = plugins.set(bevy::log::LogPlugin {
        custom_layer: frame_log::profile::layer,
        ..default()
    });
    let shots = dev_shot::Shots::from_env();
    // Scripted shots keep their own warm-up and see the world at once.
    let loader = shots.is_none();
    let fixed_view =
        practice && shots.is_some() && std::env::var("FC_SHOT_FIXED_VIEW").is_ok_and(|v| v == "1");
    if fixed_view {
        app.add_systems(
            Update,
            dev_shot::fixed_view
                .after(killcam::camera)
                .after(spectate::update)
                .after(watch::update)
                .before(dev_shot::update)
                .in_set(scene::PlaceCamera),
        );
    }
    let menu = menu && shots.is_none() && link.is_none() && !lobby;
    let (world, player) = match &link {
        Some(session) => session.world(),
        None if menu => main_menu::preview(getrandom::u64().unwrap_or_default()),
        None if lobby && level.revision().is_err() => (Range::default(), Player::default()),
        None => (level.build(), level.spawn(0)),
    };
    let reference_size =
        shots.is_some() && std::env::var("FC_SHOT_1440P").is_ok_and(|value| value == "1");
    let offscreen = reference_size
        && (practice || (link.is_none() && !lobby))
        && std::env::var("FC_SHOT_OFFSCREEN").is_ok_and(|v| v == "1");
    if reference_size {
        if offscreen {
            app.add_systems(PostStartup, dev_shot::offscreen);
        }
        // A macOS window can open one logical point taller after creation.
        // Retry once during warm-up, then report the actual size as usual.
        app.add_systems(
            Update,
            |frame: Res<bevy::diagnostic::FrameCount>, mut window: Single<&mut Window>| {
                if frame.0 == 8 && window.physical_size() != UVec2::new(2560, 1440) {
                    window.resolution.set_physical_resolution(2560, 1440);
                }
            },
        );
    }
    if let Some(shots) = shots {
        // Match focused gameplay during scripted timing runs. Bevy otherwise
        // schedules unfocused windows at 60 Hz even with vsync disabled.
        if std::env::var_os("FC_SHOT_TIMING_ONLY").is_some() {
            app.insert_resource(bevy::winit::WinitSettings::continuous());
        }
        if std::env::var_os("FC_SHOT_FRAMES").is_some() {
            trace::install(&mut app);
            // Step the game clock evenly however long each saved frame takes.
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(1. / dev_shot::RECORDING_RATE),
            ));
        }
        app.insert_resource(shots);
    }
    crate::map_art::register(&mut app);
    scene::add_view_detail(&mut app);
    settings::install(&mut app);
    volume::install(&mut app);
    ambience::install(&mut app);
    atmosphere::install(&mut app);
    shafts::install(&mut app);
    screenshot::install(&mut app);
    app.add_systems(
        PreUpdate,
        |link: Option<Res<net::Client>>, time: Res<Time<Real>>| {
            if let Some(t) = link.as_deref().and_then(|l| l.trace.as_ref()) {
                t.frame(time.delta());
            }
        },
    );
    // A plain launch starts at the main menu (#339).
    app.insert_resource(main_menu::MainMenu { open: menu });
    app.add_systems(
        PostUpdate,
        (main_menu::hide_hud, watch::veil)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
    );
    app.add_systems(
        PostUpdate,
        (
            (wall_visibility::cull, wall_visibility::cull_ground_plants)
                .chain()
                .after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            wall_visibility::fit_shadows
                .after(bevy::light::SimulationLightSystems::UpdateLightFrusta)
                .before(bevy::light::SimulationLightSystems::CheckLightVisibility),
            wall_visibility::shadow_detail
                .after(wall_visibility::cull_ground_plants)
                .after(bevy::light::SimulationLightSystems::CheckLightVisibility),
        ),
    );
    app.add_systems(Update, scene::finish_warmup);
    app.add_systems(Last, decals::resolve_imported);
    app.init_resource::<auto_lod::LodCache>()
        .init_resource::<escape_menu::EscapeMenu>()
        .init_resource::<skin::Speech>()
        .add_observer(kit_morphs::preserve)
        .init_resource::<watch::Veiled>()
        .init_resource::<level_editor::design::CapturedKeys>()
        .init_resource::<level_editor::design::Capture>()
        .add_systems(
            First,
            (
                level_editor::design::release_capture,
                demo_view::give_back,
                watch::unveil,
            ),
        )
        .add_systems(
            PostUpdate,
            level_editor::design::hold_capture.before(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(Last, level_editor::design::restore_keyboard);
    if let Some(link) = link {
        app.insert_resource(link);
    }
    app.insert_resource(browser::Browser::new(lobby, latency))
        .init_resource::<host::HostMenu>()
        .add_systems(
            Startup,
            (
                chat_label,
                browser::setup,
                host::setup,
                console::setup,
                main_menu::setup,
                escape_menu::setup,
            ),
        )
        .add_systems(Update, (chat_display, kill_feed::update, console::update));
    let prefs = settings::Settings::default();
    // The mixer starts at the saved level, before the first sound (#598).
    let volume = prefs.volume();
    let detail = prefs.graphics();
    let anti_aliasing = prefs.anti_aliasing();
    let enhanced = indirect::Enhanced(prefs.enhanced_lighting());
    let sky_light = indirect::SkyLight(std::env::var("FC_SKY_LIGHT").map_or(true, |v| v != "0"));
    let hidden_scenery = scene::HiddenScenery {
        cull: prefs.occlusion_culling(),
    };
    let window_mode = fullscreen::mode(!reference_size && prefs.fullscreen());
    let hidden_start = loader && !offscreen && cfg!(target_os = "macos");
    // Request physical pixels at creation, independent of the monitor's DPI.
    let resolution = if reference_size {
        bevy::window::WindowResolution::new(2560, 1440).with_scale_factor_override(2.)
    } else {
        default()
    };
    app.insert_resource(prefs)
        .insert_resource(volume::MasterVolume::at(volume))
        .insert_resource(detail)
        .insert_resource(anti_aliasing)
        .insert_resource(enhanced)
        .insert_resource(sky_light)
        .add_plugins(indirect::plugin)
        .add_plugins(parallax::plugin)
        .insert_resource(hidden_scenery)
        .insert_resource(ClearColor(scene::color(0xc3ced0)))
        .insert_resource(bevy::light::DirectionalLightShadowMap {
            size: scene::shadow_map_size(detail),
        })
        .insert_resource(GlobalAmbientLight {
            brightness: 5300.,
            color: scene::color(night_vision::NORMAL_AMBIENT_COLOR),
            ..default()
        })
        .insert_resource(world)
        .insert_resource(player)
        .init_resource::<Controls>()
        .init_resource::<binoculars::Binoculars>()
        .init_resource::<binoculars::Held>()
        .init_resource::<rocket_launcher::Held>()
        .init_resource::<pistol::Held>()
        .init_resource::<rocket_launcher::Flying>()
        .init_resource::<console::History>()
        .init_resource::<killcam::Killcam>()
        .init_resource::<scene::ReplayAim>()
        .init_resource::<spectate::Spectate>()
        .init_resource::<scene::Readouts>()
        .init_resource::<feedback::Editor>()
        .add_systems(Update, feedback::draw)
        .init_resource::<muzzle_flash::MuzzleFlashes>()
        .init_resource::<night_vision::NightVision>()
        .init_resource::<flashlight::Flashlight>()
        .init_resource::<flashlight::Lit>()
        .init_resource::<night_vision::PersonFinishes>()
        .init_resource::<wounds::WoundQueue>()
        .init_resource::<foliage::ProcessedFoliage>()
        .init_resource::<texture_stream::Stream>()
        .init_resource::<surfaces::SurfaceMaps>()
        .init_resource::<match_lobby::MatchLobby>()
        .init_resource::<minimap::Drawn>()
        .init_resource::<Profiles>()
        .init_resource::<minimap::Contacts>()
        .init_resource::<minimap::KillerView>()
        .init_resource::<frag::Grenades>()
        .init_resource::<server_controls::ServerControls>()
        .init_resource::<server_controls::Offline>()
        .init_resource::<dynamic_res::DynamicRes>()
        .init_resource::<frame_cap::FrameCap>()
        .add_systems(Last, frame_cap::limit)
        .init_resource::<kit_menu::KitMenu>()
        .init_resource::<theater::Theater>()
        .init_resource::<watch::Watch>()
        .insert_resource(demo_view::DemoView::starting(demo))
        .init_resource::<level_editor::LevelEditor>()
        .insert_resource(hud_style::picking_settings())
        .add_plugins(
            plugins
                .set(bevy::audio::AudioPlugin {
                    global_volume: bevy::audio::GlobalVolume::new(bevy::audio::Volume::Linear(
                        volume::MasterVolume::at(volume).level(),
                    )),
                    ..default()
                })
                .set(AssetPlugin {
                    file_path: if std::path::Path::new("assets").is_dir() {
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
                        // Offscreen shots still use the window for sizing. Keep it
                        // hidden from creation so winit never requests focus.
                        // A macOS window opens hidden and windowed: the
                        // loading screen paints and shows it.
                        visible: !offscreen && !hidden_start,
                        focused: !offscreen && !hidden_start,
                        present_mode: bevy::window::PresentMode::AutoNoVsync,
                        title: format!("First Contact v{}", crate::version()),
                        mode: if hidden_start {
                            bevy::window::WindowMode::Windowed
                        } else {
                            window_mode
                        },
                        resolution,
                        decorations: !reference_size && !hidden_start,
                        position: if reference_size {
                            bevy::window::WindowPosition::Centered(
                                bevy::window::MonitorSelection::Primary,
                            )
                        } else {
                            default()
                        },
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_audio_source::<directional::Voice>()
        .init_resource::<directional::Routes>()
        .add_plugins(kit::shadow_only_plugin)
        .add_plugins((
            view_finish::plugin,
            garment::plugin,
            eye_optics::plugin,
            face_material::plugin,
            foliage::wind_plugin,
            foliage::glow_plugin,
            instances::plugin,
            mesh_edit::plugin,
            variation::plugin,
            lagoon::plugin,
            (creek::plugin, glazing::plugin),
            mist::install,
            gpu_mesh::install,
        ))
        // Needs the mesh and material assets of the default plugins.
        .init_resource::<rifle_models::RifleModels>()
        .init_resource::<flashlight::Model>()
        .add_systems(
            Startup,
            (
                scene::setup,
                preload_audio,
                settings::setup,
                scoreboard::setup,
                match_hud::setup,
                setup_recording_indicator,
                match_lobby::setup,
                server_controls::setup,
                kit_menu::setup,
                theater::setup,
                (watch::setup, demo_view::setup),
                frag::setup,
                (level_editor::setup, level_editor::design::setup),
                kit::setup_bands,
                iff::setup,
                freeze::setup,
                killcam::setup,
                spectate::setup,
            ),
        )
        .add_systems(PostStartup, frag::shadow_items)
        .add_systems(
            PreUpdate,
            (
                (demo_view::listen, demo_view::control).chain(),
                level_editor::design::update,
                level_editor::design::capture_keyboard,
                escape_menu::update,
                feedback::edit,
                browser::browse,
                main_menu::update,
                host::update,
                input,
                scene::scenery.run_if(loading_screen::may_build),
            )
                .chain()
                .after(bevy::input::InputSystems)
                .after(bevy::ui::UiSystems::Focus)
                // Picking inserts `Pressed` and updates `Hovered` for the
                // buttons these systems read.
                .after(bevy::picking::PickingSystems::Last),
        )
        .add_systems(
            FixedUpdate,
            (
                demo_view::sit,
                simulate,
                dev_shot::pin,
                dev_shot::smoke,
                freeze::sounds,
                killcam::update.run_if(move || !fixed_view),
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                dev_shot::update,
                (dev_shot::open_f5, dev_shot::open_menu),
                dev_shot::goggles.before(dev_shot::update),
                dev_shot::rustle.before(dev_shot::update),
                dev_shot::fire.before(dev_shot::update),
                dev_shot::launch.before(dev_shot::update),
                dev_shot::flinch.before(kit::remotes),
                fullscreen::toggle,
            ),
        )
        .add_systems(
            Update,
            (
                display.in_set(scene::PlaceCamera),
                kit::animate.after(watch::update),
                kit::local_shadow,
                kit::shadow_casters,
                (
                    kit::remotes,
                    (binoculars::in_hand, frag::remote_items),
                    (binoculars::view, rocket_launcher::show),
                    rifle_models::attach,
                    flashlight::attach,
                    rifle_models::show,
                    rifle_models::work_bolts,
                )
                    .chain(),
                (wounds::attach_marks.after(kit::remotes), wounds::soak),
                (
                    muzzle_flash::update.after(kit::remotes),
                    (
                        flashlight::mount,
                        flashlight::light_body,
                        dev_shot::torch,
                        flashlight::update.after(scene::PlaceCamera),
                    )
                        .chain()
                        .after(rifle_models::show),
                ),
                (
                    night_vision::update.after(muzzle_flash::update),
                    night_vision::lift_people.after(night_vision::update),
                    night_vision::fit_tubes,
                    scope::update,
                    (binoculars::update, rocket_launcher::hud),
                    binoculars::draw_marks.after(binoculars::update),
                ),
                (
                    kit::react,
                    skin::bare,
                    skin::flex_boots
                        .after(kit::remotes)
                        .after(kit::local_shadow)
                        .after(kit::react),
                    skin::pose
                        .after(kit::remotes)
                        .after(kit::local_shadow)
                        .after(kit::react),
                    skin::callouts.after(kit::remotes).before(skin::face),
                    // Lids and brows read the gaze that eyes writes for this frame.
                    skin::face.after(skin::eyes),
                    skin::eyes.after(kit::remotes),
                ),
                (
                    respawn_message,
                    doors,
                    spinners,
                    (panes, shards::update).chain(),
                    (
                        (record_matches, demo_view::record, show_recording_indicator).chain(),
                        (
                            demo_view::look.before(display),
                            demo_view::fly
                                .after(killcam::camera)
                                .after(spectate::update)
                                .in_set(scene::PlaceCamera),
                            demo_view::hud,
                        ),
                    ),
                    killcam::hud.after(respawn_message),
                    killcam::status_line.after(killcam::hud),
                    killcam::camera.after(display).in_set(scene::PlaceCamera),
                    main_menu::backdrop
                        .after(display)
                        .in_set(scene::PlaceCamera),
                    spectate::update
                        .after(display)
                        .after(kit::remotes)
                        .in_set(scene::PlaceCamera),
                    spectate::hud.after(spectate::update).after(respawn_message),
                ),
                (scene::fps, callout::update, scene::diagnostics),
                scene::reticle.after(scene::PlaceCamera),
                scene::hit_arcs,
                directional::update,
                vitals::update,
                ammo_hud::update,
                (
                    (dynamic_res::update, scene::resize_world).chain(),
                    (scene::apply_anti_aliasing, scene::apply_occlusion_culling).chain(),
                ),
                (crawl_audio, breath_audio),
                scene::concealment,
                (
                    (scoreboard::update, scoreboard::pulse).chain(),
                    match_hud::update,
                    freeze::hud,
                    (match_lobby::update, match_lobby::map_combo),
                    (
                        pick_list::scroll,
                        server_controls::update,
                        server_controls::clock,
                        server_controls::respawns_view,
                        server_controls::diagnostics,
                        server_controls::tab_bar,
                        server_controls::killzone_tip,
                        server_controls::tools_view,
                        server_controls::round_controls_view,
                    )
                        .chain(),
                    kit_menu::update,
                    theater::update,
                    (
                        watch::update
                            .after(display)
                            .before(kit::remotes)
                            .in_set(scene::PlaceCamera),
                        watch::effects,
                        watch::hud,
                        watch::overlay.after(kit::remotes),
                    )
                        .chain(),
                    level_editor::update,
                    kit::team_bands,
                    minimap::follow_killer.before(minimap::update),
                    minimap::update,
                    minimap::contacts.after(minimap::update),
                    minimap::zones.after(minimap::update),
                    minimap::sensor_rings.after(minimap::update),
                    (
                        (rocket_launcher::fly.after(watch::effects), frag::update).chain(),
                        impacts::draw.after(watch::effects),
                        grenade_audio::sync.after(watch::effects),
                        frag::smoke.after(scene::PlaceCamera),
                        frag::zone_haze.after(scene::PlaceCamera),
                        frag::sensors,
                    ),
                    iff::update.after(kit::remotes),
                ),
            ),
        )
        .add_systems(
            Update,
            (
                foliage::enhance_foliage,
                pale_stone::apply.before(foliage::enhance_foliage),
                foliage::grass_coverage.after(foliage::enhance_foliage),
                foliage::find_oats,
                foliage::sway.after(scene::PlaceCamera),
                (rustle::rustle, rustle::drift, flag::wave).after(scene::PlaceCamera),
                (fountain::animate, plume::animate).after(scene::PlaceCamera),
                security_gate::watch
                    .after(kit::remotes)
                    .after(scene::PlaceCamera),
                (
                    (
                        far_shadow::fit,
                        lamps::daylight,
                        thin_prepass::select.run_if(thin_prepass::enabled),
                    ),
                    (auto_lod::build, auto_lod::select)
                        .chain()
                        .after(scene::PlaceCamera)
                        .run_if(auto_lod::enabled),
                ),
                meadow::stream
                    .after(scene::scenery)
                    .after(scene::PlaceCamera),
                scene::mark_scenery_meshes,
                scene::shadow_quality,
                ambient_occlusion::apply.after(scene::apply_occlusion_culling),
                (
                    scene::find_flowing_water,
                    scene::hide_loose_tree_parts,
                    scene::share_street_stone,
                    scene::matte_converted_scenery,
                ),
                (scene::flow_water, scene::turn_waterwheels),
                texture_stream::update.after(foliage::enhance_foliage),
                surfaces::enhance_surfaces.after(texture_stream::update),
            ),
        );
    debug_geometry::configure(&mut app);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    scene::configure_draws(&mut app, hidden_scenery);
    if loader {
        loading_screen::install(&mut app, hidden_start.then_some(window_mode));
    }
    frame_log::install(&mut app, offscreen);
    frame_log::heartbeat(&mut app);
    warn_if_translated(&mut app);
    app.run();
}
#[derive(Component)]
struct ChatLabel;

/// One styled run in the chat panel: a sender name or a message body.
#[derive(Component)]
struct ChatSpan;

fn chat_label(mut commands: Commands) {
    let font = TextFont {
        font_size: FontSize::Px(13.),
        ..default()
    };
    // A page of lines plus the prompt, each a name and a body.
    let spans = (0..2 * (net::chat::PAGE + 1))
        .map(|_| (ChatSpan, TextSpan::default(), font.clone()))
        .collect::<Vec<_>>();
    // The kill feed sits in the top-right corner with the chat panel under it.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(14),
                right: px(hud_style::MARGIN),
                max_width: percent(42.),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: px(8),
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
        ))
        .with_children(|corner| {
            corner.spawn(kill_feed::root());
            corner.spawn((
                ChatLabel,
                Text::new(""),
                font,
                Children::spawn(spans),
                TextColor(scene::color(hud_style::TEXT_PRIMARY)),
                Node {
                    display: Display::None,
                    padding: UiRect::axes(px(10), px(6)),
                    ..default()
                },
                BackgroundColor(hud_style::PANEL_BG_SUBTLE),
                hud_style::panel_outline(hud_style::BORDER_NORMAL),
                bevy::ui::FocusPolicy::Pass,
            ));
        });
}

/// The line under the chat while typing; nothing otherwise. The panel
/// shows no key hints (#363).
fn chat_prompt(draft: Option<&str>, waiting: bool, scrolled: usize) -> Option<String> {
    let text = draft?;
    let status = if waiting {
        "Wait a second and retry".to_owned()
    } else if scrolled > 0 {
        format!("{scrolled} newer below | PgDn")
    } else {
        "Enter sends | Esc cancels | PgUp history".to_owned()
    };
    Some(format!("{text}_  {status}"))
}

fn chat_display(
    link: Option<Res<net::Client>>,
    c: Res<Controls>,
    mut label: Single<(&mut Node, &Children), With<ChatLabel>>,
    mut spans: Query<(&mut TextSpan, &mut TextColor), With<ChatSpan>>,
) {
    let Some(link) = link else {
        label.0.display = Display::None;
        return;
    };
    let open = c.draft.is_some();
    let (name, body, notice, hint) = (
        scene::color(hud_style::ACCENT_NORMAL),
        scene::color(hud_style::TEXT_PRIMARY),
        scene::color(hud_style::WARN_AMBER),
        scene::color(hud_style::TEXT_SECONDARY),
    );
    let mut runs: Vec<(String, Color)> = vec![];
    for line in link.messages(open) {
        match &line.sender {
            Some(sender) => {
                runs.push((format!("{sender}  "), name));
                runs.push((format!("{}\n", line.text), body));
            }
            None => {
                runs.push((String::new(), notice));
                runs.push((format!("{}\n", line.text), notice));
            }
        }
    }
    // Hide the empty panel when there is nothing to read or type.
    label.0.display = if open || !runs.is_empty() {
        Display::Flex
    } else {
        Display::None
    };
    let prompt = chat_prompt(c.draft.as_deref(), c.waiting, link.chat_scrolled());
    if prompt.is_none()
        && let Some((last, _)) = runs.last_mut()
    {
        // No prompt line follows the last message.
        last.truncate(last.trim_end_matches('\n').len());
    }
    runs.push((if prompt.is_some() { "> " } else { "" }.into(), name));
    runs.push((prompt.unwrap_or_default(), if open { body } else { hint }));
    let mut runs = runs.into_iter();
    for &child in label.1 {
        let Ok((mut span, mut color)) = spans.get_mut(child) else {
            continue;
        };
        let (text, tint) = runs.next().unwrap_or_default();
        if span.0 != text {
            span.0 = text;
        }
        color.0 = tint;
    }
}

/// Mouse-look movement this frame. On macOS with raw input on, a mouse's
/// own counts replace the accelerated system motion (#126).
fn look_motion(system: Vec2, raw: bool) -> Vec2 {
    #[cfg(target_os = "macos")]
    return raw_mouse::look(system, raw);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = raw;
        system
    }
}

/// The panels that release the cursor while open.
type Overlays<'w> = (
    Res<'w, match_lobby::MatchLobby>,
    Res<'w, server_controls::ServerControls>,
    Res<'w, level_editor::LevelEditor>,
    Res<'w, kit_menu::KitMenu>,
    Res<'w, theater::Theater>,
    Res<'w, watch::Watch>,
    Res<'w, main_menu::MainMenu>,
    Res<'w, escape_menu::EscapeMenu>,
    Res<'w, demo_view::DemoView>,
);

// Pixel scrolling includes touch and momentum events. Treat a burst as
// one gesture, ignoring small touches. Line events are discrete wheel ticks.
#[derive(Default)]
struct WeaponScroll {
    last: Option<std::time::Instant>,
    pixels: f32,
    fired: bool,
}

impl WeaponScroll {
    fn step(&mut self, scroll: &AccumulatedMouseScroll, now: std::time::Instant) -> Option<i8> {
        let y = scroll.delta.y;
        if y == 0. {
            return None;
        }
        if scroll.unit == MouseScrollUnit::Line {
            *self = Self::default();
            return Some(if y < 0. { 1 } else { -1 });
        }
        if self
            .last
            .is_none_or(|last| now.duration_since(last).as_millis() >= 180)
        {
            self.pixels = 0.;
            self.fired = false;
        }
        self.last = Some(now);
        self.pixels += y;
        if self.fired || self.pixels.abs() < 8. {
            return None;
        }
        self.fired = true;
        Some(if self.pixels < 0. { 1 } else { -1 })
    }
}

// Bevy sends every Changed<CursorOptions> to the window server, even
// if only an identical grab mode was written. Still retry a failed
// release, since Winit restores the previous grab mode on failure.
fn release_cursor(cursor: &mut Mut<CursorOptions>) {
    if !cursor.visible || cursor.grab_mode != CursorGrabMode::None {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
}

/// Gives the mouse to a free camera, or the pointer back.
fn capture_cursor(cursor: &mut Mut<CursorOptions>, capture: bool) {
    if !capture {
        release_cursor(cursor);
    } else if cursor.visible || cursor.grab_mode != CursorGrabMode::Locked {
        cursor.visible = false;
        cursor.grab_mode = CursorGrabMode::Locked;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    mut detail: ResMut<scene::Detail>,
    mut prefs: ResMut<settings::Settings>,
    mut menu_was_open: Local<bool>,
    browser: Res<browser::Browser>,
    mut keyboard: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut link: Option<ResMut<net::Client>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    (motion, scroll, mut wheel): (
        Res<AccumulatedMouseMotion>,
        Res<AccumulatedMouseScroll>,
        Local<WeaponScroll>,
    ),
    window: Single<&Window>,
    mut cursor: Single<&mut CursorOptions>,
    mut map: ResMut<Range>,
    mut p: ResMut<Player>,
    mut c: ResMut<Controls>,
    (mut nvg, mut torch, mut history, mut glasses, mut range): (
        ResMut<night_vision::NightVision>,
        ResMut<flashlight::Flashlight>,
        ResMut<console::History>,
        ResMut<binoculars::Binoculars>,
        ResMut<server_controls::Offline>,
    ),
    overlays: Overlays,
) {
    use KeyCode::*;
    // A demo brings its own input.
    if overlays.8.open {
        keyboard.clear();
        return;
    }
    // Track bursts even in menus so their momentum cannot select a weapon.
    let wheel_step = wheel.step(&scroll, std::time::Instant::now());
    let look = look_motion(
        motion.delta,
        prefs.raw_mouse
            && window.focused
            && cursor.grab_mode == CursorGrabMode::Locked
            && c.active
            && !prefs.open
            && !c.feedback,
    );
    if overlays.2.designing {
        release_cursor(&mut cursor);
        c.active = false;
        c.fire = false;
        c.held = false;
        c.reload = false;
        c.jump = false;
        c.aim.block();
        c.movement = Vec2::ZERO;
        c.peek = 0;
        p.jog = false;
        keyboard.clear();
        return;
    }
    if c.feedback {
        c.aim.block();
        keyboard.clear();
        p.jog = false;
        return;
    }
    if !prefs.open
        && !browser.open
        && c.draft.is_none()
        && c.console.is_none()
        && window.focused
        && keys.just_pressed(F3)
    {
        *detail = prefs.cycle_graphics();
    }
    // Consume the closing click as well as clicks used to edit bindings.
    if std::mem::replace(&mut *menu_was_open, prefs.open) || prefs.open {
        release_cursor(&mut cursor);
        c.active = false;
        c.fire = false;
        c.held = false;
        c.jump = false;
        c.reload = false;
        c.aim.block();
        c.peek = 0;
        c.movement = Vec2::ZERO;
        p.jog = false;
        keyboard.clear();
        return;
    }
    if browser.open || overlays.6.open {
        c.aim.block();
        keyboard.clear();
        return;
    }
    let offline = link.is_none();
    if let Some(session) = link.as_mut().filter(|session| session.error.is_some()) {
        release_cursor(&mut cursor);
        *c = default();
        *p = default();
        session.reconnect(window.focused && keys.just_pressed(KeyCode::Enter));
        return;
    }
    if !window.focused || p.health.hp == 0 {
        c.draft = None;
    }
    let toggle = keys.just_pressed(Backquote) && c.draft.is_none() && !overlays.1.open;
    if let Some(session) = link.as_mut()
        && window.focused
        && (c.console.is_some() || toggle)
    {
        c.fire = false;
        c.held = false;
        c.reload = false;
        c.jump = false;
        c.aim.block();
        c.movement = Vec2::ZERO;
        c.peek = 0;
        p.jog = false;
        match c.console.take() {
            None => {
                history.reset();
                c.console = Some(String::new());
            }
            Some(_) if toggle || keys.just_pressed(Escape) => {}
            Some(mut line) => {
                for event in keyboard.read().filter(|e| e.state.is_pressed()) {
                    if event.key_code == Backspace {
                        line.pop();
                    } else if event.key_code == ArrowUp {
                        history.older(&mut line);
                    } else if event.key_code == ArrowDown {
                        history.newer(&mut line);
                    } else if event.key_code != Enter
                        && let Some(text) = &event.text
                    {
                        let room = net::chat::LIMIT.saturating_sub(line.chars().count() + 1);
                        line.extend(
                            text.chars()
                                .filter(|ch| *ch != '`' && net::chat::printable(*ch))
                                .take(room),
                        );
                    }
                }
                if keys.just_pressed(Enter) && !line.trim().is_empty() {
                    let order = console::command(&line);
                    let shown = match order.split_whitespace().next() {
                        Some(name) if console::secret(&order) => format!("{name} ***"),
                        _ => order.clone(),
                    };
                    session.echo(&format!("] {shown}"));
                    if c.throttle.accept(&order, std::time::Instant::now()) {
                        history.record(&order);
                        c.submit(session, order);
                        line.clear();
                    } else {
                        session.echo("Wait a second and retry.");
                    }
                }
                c.console = Some(line);
            }
        }
        keyboard.clear();
        return;
    }
    if let Some(session) = link.as_mut()
        && c.active
        && window.focused
        && p.health.hp > 0
        && (c.draft.is_some()
            || (keys.just_pressed(Enter) && !overlays.1.open && !fullscreen::alt_held(&keys)))
    {
        c.fire = false;
        c.held = false;
        c.reload = false;
        c.jump = false;
        c.aim.block();
        c.movement = Vec2::ZERO;
        c.peek = 0;
        p.jog = false;
        let page = net::chat::PAGE as isize - 1;
        if keys.just_pressed(PageUp) {
            session.chat_log().scroll(page);
        } else if keys.just_pressed(PageDown) {
            session.chat_log().scroll(-page);
        }
        if keys.just_pressed(Escape) {
            c.draft = None;
        } else if let Some(mut draft) = c.draft.take() {
            for event in keyboard.read().filter(|e| e.state.is_pressed()) {
                if event.key_code == Backspace {
                    draft.pop();
                } else if event.key_code != Enter
                    && let Some(text) = &event.text
                {
                    let room = net::chat::LIMIT - draft.chars().count();
                    draft.extend(
                        text.chars()
                            .filter(|ch| net::chat::printable(*ch))
                            .take(room),
                    );
                }
            }
            if keys.just_pressed(Enter) {
                if draft.trim().is_empty() {
                    return;
                }
                if c.throttle.accept(&draft, std::time::Instant::now()) {
                    c.submit(session, draft);
                    return;
                }
                c.waiting = true;
            }
            c.draft = Some(draft);
        } else {
            c.waiting = false;
            c.draft = Some(String::new());
            session.chat_log().scroll(-(net::chat::PAGE as isize * 10));
        }
        keyboard.clear();
        return;
    }
    keyboard.clear();
    if !window.focused
        || keys.just_pressed(Escape)
        || overlays.0.open
        || overlays.1.open
        || overlays.2.open
        || overlays.3.open
        || overlays.3.just_closed
        || overlays.4.open
        || overlays.4.just_closed
        || overlays.5.open
        || overlays.5.just_closed
        || overlays.7.open
    {
        capture_cursor(&mut cursor, window.focused && overlays.5.steering());
        c.active = false;
        c.fire = false;
        c.held = false;
        c.reload = false;
        c.jump = false;
        c.aim.block();
        c.movement = Vec2::ZERO;
        c.peek = 0;

        p.jog = false;
        return;
    }
    if !c.active {
        c.aim.block();
        if mouse.just_pressed(MouseButton::Left) {
            c.active = true;
            cursor.visible = false;
            cursor.grab_mode = CursorGrabMode::Locked;
            // Start collecting on capture so the first turn uses raw counts.
            #[cfg(target_os = "macos")]
            let _ = raw_mouse::look(Vec2::ZERO, prefs.raw_mouse);
        }
        return;
    }
    if p.health.hp == 0 {
        c.aim.block();
        if mouse.just_pressed(MouseButton::Left)
            && respawn_wait(c.down_since, clock(link.as_deref())) == 0
            && !c.killcam
            && !c.spectating
        {
            if offline && range.left() == Some(0) {
                return;
            }
            if offline {
                range.spend();
                *p = Player {
                    tuning: p.tuning,
                    endless: p.endless,
                    ..map.3.spawn(0)
                };
                *c = Controls {
                    active: true,
                    ..default()
                };
                return;
            }
            c.respawn = true;
        }
        c.held = false;
        c.fire = false;
        c.stance = Stance::Standing;
        c.movement = Vec2::ZERO;
        return;
    }
    if keys.just_pressed(KeyI) && !prefs.bound(KeyI) && debug_geometry::authorized(link.as_deref())
    {
        c.debug = !c.debug;
    }
    if prefs.just_pressed(&keys, KeyG) {
        if p.health.hp > 0 && p.equip <= 0. && p.frags > 0 && p.frag_cooldown <= 0. {
            grenade_audio::pin(&mut c);
        }
        c.throw = true;
    }
    if prefs.just_pressed(&keys, KeyV) {
        c.interact = true;
    }
    if prefs.just_pressed(&keys, KeyN) {
        nvg.toggle(night_vision::scene_brightness(&map, p.eye()));
    }
    if prefs.just_pressed(&keys, KeyL) && p.can_light() {
        torch.on = !torch.on;
    }
    if p.noclip {
        // Flying, the stance keys rise and sink while held (#616).
        c.jump = prefs.pressed(&keys, Space);
        c.sink = prefs.pressed(&keys, KeyZ);
        c.stance = Stance::Standing;
    } else if prefs.just_pressed(&keys, KeyZ) != prefs.just_pressed(&keys, Space) {
        c.sink = false;
        let down = prefs.just_pressed(&keys, KeyZ);
        c.jump = !down && c.stance == Stance::Standing && p.height >= 1.75;
        c.stance = c.stance.step(down);
    }
    p.jog = prefs.pressed(&keys, ShiftLeft);
    p.shuffle = prefs.pressed(&keys, ControlLeft);
    c.peek = prefs.pressed(&keys, KeyE) as i8 - prefs.pressed(&keys, KeyQ) as i8;
    prefs.update_aim(&mut c.aim, &keys, &mouse);
    let aim_fov_scale = if c.aim.active && p.slot == WeaponSlot::Rocket {
        let sight = binoculars::fov(1.05, sim::rocket::SIGHT_POWER, p.ads);
        (sight / (1.05 - 0.51)).clamp(0.05, 1.15)
    } else if c.aim.active && p.slot == WeaponSlot::Binoculars {
        // Turn as slowly as the view is narrow, so a mark lands where aimed.
        (binoculars::fov(1.05, glasses.magnification(), 1.) / (1.05 - 0.51)).clamp(0.05, 1.15)
    } else if c.aim.active {
        ((1.05 - p.arm().specs().ads_zoom) / (1.05 - 0.51)).clamp(0.28, 1.15)
    } else {
        1.0
    };
    let scale = prefs.sensitivity
        * if c.aim.active {
            0.0007 * aim_fov_scale
        } else {
            0.002
        };
    p.set_prone(c.stance == Stance::Prone);
    p.turn_by(-look.x * scale);
    p.pitch = (p.pitch - look.y * scale * if prefs.invert { -1. } else { 1. }).clamp(-1.47, 1.47);
    let down = |k| prefs.pressed(&keys, k) as u8 as f32;
    c.movement = vec2(down(KeyD) - down(KeyA), down(KeyS) - down(KeyW));
    // Alt + a digit is the offline range's rifle and role picker; a plain
    // digit or the wheel selects a weapon slot.
    let picker = link.is_none() && keys.any_pressed([AltLeft, AltRight]);
    let wanted = if picker {
        None
    } else if prefs.just_pressed(&keys, Digit1) {
        Some(WeaponSlot::Rifle)
    } else if prefs.just_pressed(&keys, Digit2) {
        Some(WeaponSlot::Frag)
    } else if prefs.just_pressed(&keys, Digit3) {
        // Whichever launcher the kit has.
        Some(p.launcher_slot())
    } else if prefs.just_pressed(&keys, Digit4) {
        Some(WeaponSlot::Smoke)
    } else if prefs.just_pressed(&keys, Digit5) {
        Some(WeaponSlot::Sensor)
    } else if prefs.just_pressed(&keys, Digit6) {
        Some(WeaponSlot::Pistol)
    } else if prefs.just_pressed(&keys, KeyB) {
        // B raises the binoculars and puts them away again (#680).
        Some(if p.slot == WeaponSlot::Binoculars {
            WeaponSlot::Rifle
        } else {
            WeaponSlot::Binoculars
        })
    } else if let Some(step) = wheel_step.filter(|_| p.binoculars_up()) {
        // Through the binoculars the wheel zooms instead.
        glasses.step(step);
        None
    } else if let Some(step) = wheel_step.filter(|_| torch.on && p.can_light()) {
        // While the flashlight is lit the wheel sets its beam.
        torch.step(step);
        None
    } else if prefs.scroll_weapons {
        // Wheel down moves to the next slot, as in most shooters.
        wheel_step.map(|step| p.cycle_slot(step))
    } else {
        None
    };
    // Online the server knows the role and decides; offline check here so
    // an empty slot never queues.
    if let Some(slot) = wanted
        && slot != p.slot
        && (link.is_some() || p.carries(slot))
    {
        c.switch = Some(slot);
        c.held = false;
        c.aim.active = false;
    }
    if picker {
        let picked = if keys.just_pressed(Digit1) {
            Some(RifleVariant::Service)
        } else if keys.just_pressed(Digit2) {
            Some(RifleVariant::Carbine)
        } else if keys.just_pressed(Digit3) {
            Some(RifleVariant::Marksman)
        } else if keys.just_pressed(Digit4) {
            Some(RifleVariant::SniperBolt)
        } else if keys.just_pressed(Digit5) {
            Some(RifleVariant::SniperHeavy)
        } else if keys.just_pressed(Digit9) {
            Some(RifleVariant::Suppressed)
        } else {
            None
        };
        if keys.just_pressed(Digit6) {
            p.select_role(UnitRole::Medic);
            c.held = false;
        }
        if keys.just_pressed(Digit7) {
            p.select_role(UnitRole::Grenadier);
            c.held = false;
        }
        if keys.just_pressed(Digit8) {
            let _ = p.select_kit(UnitRole::Grenadier, RifleVariant::Carbine);
            c.held = false;
        }
        if let Some(variant) = picked {
            p.select_rifle(variant);
            if !variant.specs().auto_capable {
                c.semi = true;
            }
            c.held = false;
        }
    }
    if link.is_none()
        && prefs.just_pressed(&keys, KeyX)
        && let Some(blast) = p.fire_grenade(&map)
    {
        let now = c.elapsed;
        c.sounds
            .push(Sound::distant("launcher-fire.ogg", now, 0., 0.9));
        c.hits += launch_offline(&mut map, blast, &mut c.launched);
    }
    if prefs.just_pressed(&keys, KeyF) && p.slot != WeaponSlot::Pistol {
        if p.rifle.specs().auto_capable {
            c.semi = !c.semi;
        } else {
            c.semi = true;
        }
        c.held = false;
    }
    if !p.rifle.specs().auto_capable {
        c.semi = true;
    }
    // A hand grenade builds its throw while the button is held and leaves
    // the hand on release; the launcher fires one press at a time.
    let single = match p.slot {
        WeaponSlot::Rifle => c.semi,
        WeaponSlot::Frag | WeaponSlot::Smoke => false,
        WeaponSlot::Pistol
        | WeaponSlot::Launcher
        | WeaponSlot::Rocket
        | WeaponSlot::Sensor
        | WeaponSlot::Binoculars => true,
    };
    // A click used to capture the cursor must never start a burst.
    if mouse.just_pressed(MouseButton::Left) {
        // A fixed step may run several display frames after this press.
        if p.holds_firearm() && p.health.hp > 0 && p.ready() && p.ammo == 0 && p.reload <= 0. {
            let now = c.elapsed;
            c.sounds.push(Sound::distant("dry-fire.ogg", now, 0., 0.58));
        }
        if p.can_throw_in_hand() {
            grenade_audio::pin(&mut c);
        }
        c.click_view = link.as_ref().and_then(|l| l.playback.view());
        c.fire = true;
        c.held = !single;
    }
    c.held &= mouse.pressed(MouseButton::Left);
    c.reload |= prefs.just_pressed(&keys, KeyR);
}
/// Applies an offline 40mm blast to the range targets and returns how many
/// it hurt. An armed round is added to `blasts` to be seen and heard. A dud
/// hurts none.
fn launch_offline(map: &mut Range, blast: sim::GrenadeBlast, blasts: &mut Vec<Vec3>) -> u32 {
    if !blast.armed {
        return 0;
    }
    blasts.push(blast.impact);
    map.blast_panes(blast.impact);
    let hits: Vec<(usize, u8)> = map
        .2
        .iter()
        .zip(&map.5.stations)
        .enumerate()
        .filter_map(|(i, (health, &station))| {
            if health.hp == 0 {
                return None;
            }
            let dmg =
                grenade_blast_damage(map, blast.impact, vec3(station[0], 0., station[1]), 1.75);
            (dmg > 0).then_some((i, dmg))
        })
        .collect();
    for &(i, dmg) in &hits {
        map.2[i].hp = map.2[i].hp.saturating_sub(dmg);
        map.2[i].hits += 1;
    }
    hits.len() as u32
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlastEvent {
    Snapshot,
    Rocket,
}

/// The server sends the same impact point in the rocket cue and blast
/// snapshot. They can arrive in either order across several render frames.
/// Consume each match once, even for successive hits on the same spot.
fn first_blast_event(c: &mut Controls, at: Vec3, event: BlastEvent) -> bool {
    c.unmatched_blasts
        .retain(|&(_, time, _)| (0.0..=0.35).contains(&(c.elapsed - time)));
    if let Some(i) = c
        .unmatched_blasts
        .iter()
        .position(|&(point, _, kind)| point == at && kind != event)
    {
        c.unmatched_blasts.swap_remove(i);
        // Prefer the rocket report if the sound is still travelling.
        if event == BlastEvent::Rocket
            && let Some(pending) = c.sounds.iter_mut().find(|sound| {
                sound.source == Some(at)
                    && matches!(
                        sound.path,
                        "frag-blast.ogg" | "blast-room.ogg" | "blast-far.ogg"
                    )
            })
        {
            pending.path = "rocket-impact.ogg";
            pending.volume /= 1.35;
        }
        return false;
    }
    c.unmatched_blasts.push((at, c.elapsed, event));
    true
}

fn queue_blast(c: &mut Controls, map: &Range, blast: Vec3, eye: Vec3) {
    if first_blast_event(c, blast, BlastEvent::Snapshot) {
        let mut boom = blast_sound(blast, eye, c.elapsed);
        if eye.distance_squared(blast) > 60. * 60. {
            boom.path = "blast-far.ogg";
        } else if map
            .ray(blast, Vec3::Y, 8.)
            .is_some_and(|h| h.normal.y < -0.5)
        {
            boom.path = "blast-room.ogg";
        }
        c.sounds.push(boom);
    }
}

/// A grenade going off at `blast`, heard at `eye`.
fn blast_sound(blast: Vec3, eye: Vec3, now: f32) -> Sound {
    let mut boom = Sound::distant("frag-blast.ogg", now, eye.distance(blast), 1.35);
    boom.source = Some(blast);
    boom
}

struct MovementAudio {
    last: net::Pose,
    crawl: f32,
    alternate: bool,
}

/// Only transitions between consecutive poses are audible. A new soldier,
/// a seek or a teleport establishes a baseline without playing old actions.
fn nearby_actions(c: &mut Controls, others: &[net::Pose], eye: Vec3) {
    c.movement_audio
        .retain(|id, _| others.iter().any(|o| o.id == *id && o.alive()));
    for o in others.iter().filter(|o| o.alive()) {
        let state = c.movement_audio.entry(o.id).or_insert(MovementAudio {
            last: *o,
            crawl: 0.,
            alternate: false,
        });
        let previous = std::mem::replace(&mut state.last, *o);
        let travel = previous.feet.xz().distance(o.feet.xz());
        let source = o.feet + Vec3::Y * (0.62 * o.height);
        let distance = eye.distance(source);
        if travel > 2. || distance >= 18. {
            state.crawl = 0.;
            continue;
        }
        let mut play_at_speed = |path, volume, speed| {
            let gain = volume * (1. - distance / 18.).powi(2);
            let mut cue = Sound::distant(path, c.elapsed, distance, gain);
            cue.source = Some(source);
            cue.speed = speed;
            c.sounds.push(cue);
        };
        if o.rocket && previous.rocket {
            let stage = |left: f32| (left > 0.).then(|| sim::rocket::Stage::at(left).0);
            if let Some((path, speed)) =
                rocket_launcher::reload_clip(stage(previous.reload), stage(o.reload), o.ammo > 0)
            {
                play_at_speed(path, 0.6, speed);
            }
        }
        let mut play = |path, volume| play_at_speed(path, volume, 1.);
        if !o.rocket && !previous.rocket && o.reload > 0. {
            if (previous.reload <= 0. || previous.reload > 1.22) && o.reload <= 1.22 {
                play("reload-out.ogg", 0.48);
            } else if previous.reload > 0.56 && o.reload <= 0.56 {
                play("reload-in.ogg", 0.48);
            } else if previous.reload > 0.37 && o.reload <= 0.37 && o.ammo == 0 {
                play("reload-bolt.ogg", 0.42);
            }
        }
        for (height, lower, raise, gain) in [
            (1.50, "crouch.ogg", "stand.ogg", 0.39),
            (0.97, "prone.ogg", "rise.ogg", 0.56),
        ] {
            if (previous.height < height) != (o.height < height) {
                play(if o.height < height { lower } else { raise }, gain);
            }
        }
        if o.height < 1. && !o.jumped && o.speed.length() > 0.1 {
            state.crawl += travel;
            if state.crawl >= 0.55 {
                state.crawl %= 0.55;
                play(
                    if state.alternate {
                        "crawl-1.ogg"
                    } else {
                        "crawl-0.ogg"
                    },
                    0.58,
                );
                state.alternate = !state.alternate;
            }
        } else {
            state.crawl = 0.;
        }
    }
}

/// Metres at which another soldier's footsteps fade out.
const STEP_REACH: f32 = 32.;
fn remote_steps(c: &mut Controls, others: &[net::Pose], map: &Range, eye: Vec3) {
    nearby_actions(c, others, eye);
    c.walkers.retain(|id, _| {
        others
            .iter()
            .any(|o| o.id == *id && o.alive() && o.height >= 1.)
    });
    for o in others.iter().filter(|o| o.alive() && o.height >= 1.) {
        let (last, progress, index, jumped) =
            c.walkers.entry(o.id).or_insert((o.feet, 0., 0, o.jumped));
        let travel = (o.feet - *last).xz().length();
        *last = o.feet;
        if *jumped != o.jumped {
            *jumped = o.jumped;
            let distance = eye.distance(o.feet);
            if distance < 32. {
                let hop = hop_sounds(
                    map,
                    o.feet,
                    !o.jumped,
                    c.elapsed,
                    distance.max(0.01),
                    *index,
                );
                *index += 1;
                c.sounds.extend(hop);
            }
            continue;
        }
        if travel > 2. || o.speed.length_squared() < 0.01 {
            *progress = 0.;
            continue;
        }
        if travel == 0. {
            continue;
        }
        let (stride, gain) = if o.height < 1.6 {
            (0.95, 0.32)
        } else if o.speed.length() > SPRINT_THRESHOLD {
            (1.84, 0.95)
        } else {
            (1.6, 0.65)
        };
        // A shuffle hushes each step and how far it carries (#208).
        let (gain, reach) = if o.shuffle {
            (gain * SHUFFLE_HUSH, STEP_REACH * SHUFFLE_HUSH)
        } else {
            (gain, STEP_REACH)
        };
        *progress += travel;
        if *progress < stride {
            continue;
        }
        *progress %= stride;
        let distance = eye.distance(o.feet);
        if distance >= reach || o.jumped {
            continue;
        }
        // On stairs the capsule can be resting on the next tread, up to
        // one riser above the surface directly below the walker.
        let Some(hit) = map.ray(
            o.feet + Vec3::Y * 0.08,
            Vec3::NEG_Y,
            0.08 + sim::MAX_STEP_UP,
        ) else {
            continue;
        };
        if hit.normal.y <= sim::WALKABLE_NORMAL_Y
            || (hit.name != "stair" && o.feet.y - hit.point.y > 0.08)
        {
            continue;
        }
        let Some(surface) = surface_steps(map, o.feet, Some(hit)) else {
            continue;
        };
        let mut sound = Sound::distant(
            surface[*index % 4],
            c.elapsed,
            distance,
            gain * (1. - distance / reach).powi(2),
        );
        sound.source = Some(o.feet);
        sound.speed = [0.96, 1.02, 0.99, 1.04, 0.94][*index % 5];
        *index += 1;
        c.sounds.push(sound);
    }
}

#[allow(clippy::too_many_arguments)]
fn simulate(
    mut p: ResMut<Player>,
    mut c: ResMut<Controls>,
    mut map: ResMut<Range>,
    mut plate: Query<&mut Transform, With<scene::Moving>>,
    mut link: Option<ResMut<net::Client>>,
    mut commands: Commands,
    audio: Res<RangeAudio>,
    clips: Res<Assets<AudioSource>>,
    mut voices: ResMut<Assets<directional::Voice>>,
    mut flashes: ResMut<muzzle_flash::MuzzleFlashes>,
    mut wound_queue: ResMut<wounds::WoundQueue>,
    mut grenades: ResMut<frag::Grenades>,
    (mut glasses, torch, sky, mut routes): (
        ResMut<binoculars::Binoculars>,
        Res<flashlight::Flashlight>,
        Res<atmosphere::Sky>,
        ResMut<directional::Routes>,
    ),
) {
    c.previous_ads = p.ads;
    c.previous_gait = p.gait_sway();
    c.previous_weapon = p.weapon_offset();
    c.reload_view.paused = !c.active && link.is_none();
    if c.reload_view.paused {
        return;
    }
    let before = p.eye();
    let mut shift = Vec3::ZERO;
    let was_alive = p.health.hp > 0;
    let previous_health = p.health;
    let previous_height = p.height;
    let previous_slot = p.slot;
    let previous_hop = (p.jumped, p.recovery);
    let first_blast = grenades.blasts.len();
    let input = net::Input {
        respawn: std::mem::take(&mut c.respawn),
        seq: 0,
        movement: c.movement,
        yaw: p.yaw,
        pitch: p.pitch,
        peek: c.peek,
        jump: c.jump,
        duck: c.stance == Stance::Crouched || c.noclip && c.sink,
        prone: c.stance == Stance::Prone,
        jog: p.jog,
        shuffle: p.shuffle,
        aim: c.aim.active,
        fire: c.fire || c.held,
        reload: c.reload,
        calibration: p.calibration,
        throw: std::mem::take(&mut c.throw),
        switch: c.switch.take(),
        // Subsequent automatic rounds use the last displayed frame.
        shown: if c.fire { c.click_view.take() } else { None },
        interact: std::mem::take(&mut c.interact),
        noclip: c.noclip,
        torch: torch.on,
    };
    let input = if c.noclip { input.inspecting() } else { input };
    let mut shots = vec![];
    // Other soldiers' reports: where each was fired and by which rifle (#240).
    let mut remote_reports = vec![];
    c.elapsed += net::DT;
    let mut reports = 0;
    if let Some(link) = link.as_deref_mut() {
        if link.error.is_some() {
            return;
        }
        let launcher_ready = p.grenade_reload <= 0.;
        match link.update(input, &mut p, &mut map) {
            Ok(_) if link.map_switching().is_some() || link.loading() => {
                // Freeze the old world while the network worker loads the new one,
                // and the new one while it is built behind the loading screen.
                // Replaying the last predicted shot here would fire every tick.
                c.marks.clear();
                c.predictions.clear();
                c.flights.clear();
                c.confirmed_shot = None;
                flashes.clear_all_remotes();
                flashes.clear_local();
                return;
            }
            Ok(events) => {
                if launcher_ready && p.grenade_reload > 0. && was_alive {
                    let now = c.elapsed;
                    c.sounds
                        .push(Sound::distant("launcher-fire.ogg", now, 0., 0.9));
                }
                remote_steps(&mut c, &link.others, &map, p.eye());
                reports = usize::from(link.predicted_fire);
                c.flights.clear();
                if let Some((seq, shot)) = link.predicted_shot {
                    c.fire_tracer((link.id, seq), shot, p.arm());
                    let occupants: Vec<Vec3> = link
                        .others
                        .iter()
                        .filter(|o| o.alive())
                        .map(|o| o.feet)
                        .collect();
                    let landing = injury::predict_static(&map, shot, &occupants, net::DT);
                    let now = c.elapsed;
                    c.predictions.predict((link.id, seq), landing, now);
                }
                for e in events {
                    let key = (e.shooter, e.seq);
                    if e.landed {
                        c.land_tracer(key, e.shot, e.rifle);
                    } else {
                        c.fire_tracer(key, e.shot, e.rifle);
                    }
                    if !e.landed {
                        if e.shooter == link.id {
                            c.predictions.accept(key);
                            if !link.predicted_ids.contains(&e.seq) {
                                reports += 1;
                            }
                        } else {
                            flashes.trigger_remote(e.shooter, e.rifle);
                            remote_reports.push((e.shot.eye, e.rifle));
                        }
                        continue;
                    }
                    if e.victim == Some(link.id) && (was_alive || p.health.hp == 0) {
                        let source = (e.shot.eye - e.shot.end).with_y(0.).normalize_or_zero();
                        if source != Vec3::ZERO {
                            let slot = c
                                .incoming
                                .iter()
                                .position(|v| v.is_some_and(|(dir, _)| dir.dot(source) > 0.88))
                                .unwrap_or(2);
                            c.incoming[..=slot].rotate_right(1);
                            c.incoming[0] = Some((source, c.elapsed));
                        }
                    }
                    if e.shooter == link.id {
                        p.last = Some(e.shot);
                        let now = c.elapsed;
                        match c.predictions.confirm(key, &e.shot, e.victim, now) {
                            impact_prediction::Verdict::Duplicate => {
                                c.settle(key);
                                c.confirmed_shot = Some(e.shot);
                                continue;
                            }
                            impact_prediction::Verdict::Correct => c.retract(key),
                            impact_prediction::Verdict::Show => {}
                        }
                    }
                    if e.shot.strike.is_some() && e.victim != Some(link.id) {
                        wound_queue.record_confirmed_strike(e.victim, &e.shot, c.elapsed);
                    }
                    shots.push((
                        e.shot,
                        Range::plate_x(e.tick as f32 * net::DT),
                        e.shooter == link.id,
                        e.victim == Some(link.id),
                        None,
                    ));
                }
                let now = c.elapsed;
                for (key, shot) in c.predictions.arrivals(now) {
                    shots.push((shot, 0., true, false, Some(key)));
                }
                for key in c.predictions.expire(now) {
                    c.retract(key);
                }
                for &cue in link.grenade_cues() {
                    grenade_audio::play(&mut c, &map, p.eye(), cue);
                }
                if !c.killcam {
                    grenades.live.clone_from(&link.grenades);
                    grenades.smoking.clone_from(&link.smoking);
                    grenades.blasts.extend(&link.blasts);
                }
                grenades.smokes.clone_from(&link.smokes);
                grenades.sensors.clone_from(&link.sensors);
                shift = link.shift;
                if let Ok(mut pose) = plate.single_mut() {
                    pose.translation = map.move_plate(link.tick as f32 * net::DT);
                }
                // The server says when a spinner meets a body (#851).
                map.spin_spinners(&[]);
            }
            Err(err) => {
                c.marks.clear();
                c.predictions.clear();
                c.confirmed_shot = None;
                p.last = None;
                link.others.clear();
                flashes.clear_all_remotes();
                link.error = Some(err.to_string());
                return;
            }
        }
    } else {
        let position = map.move_plate(c.elapsed);
        if let Ok(mut pose) = plate.single_mut() {
            pose.translation = position;
        }
        // Offline, the game is the server for its doors.
        let door = input.interact.then(|| map.door_for(&p)).flatten();
        if let Some(shot) = input.apply(&mut p, &map) {
            reports += 1;
            c.shots_fired += 1;
            let seq = c.shots_fired;
            c.fire_tracer((0, seq), shot, p.arm());
            let flight = injury::launch(&map, shot, std::iter::empty()).with_rifle(p.arm());
            c.flights.push((seq, flight));
        }
        let mut flights = std::mem::take(&mut c.flights);
        let mut landed = vec![];
        flights.retain_mut(|(seq, flight)| {
            if injury::fly(&mut map, flight, std::iter::empty(), net::DT).is_none() {
                return true;
            }
            let shot = flight.shot;
            landed.push(((0, *seq), shot));
            if shot.strike.is_some() {
                wound_queue.record_confirmed_strike(None, &shot, c.elapsed);
            }
            p.last = Some(shot);
            shots.push((shot, position.x, true, false, None));
            false
        });
        c.flights = flights;
        for (key, shot) in landed {
            c.land_tracer(key, shot, p.arm());
            sim::puncture(&mut c.smokes, sim::Puncture::shot(&shot), 0.);
        }
        if let Some(door) = door {
            map.use_door(door);
        }
        if !map.doors().is_empty() || !map.spinners().is_empty() {
            let body = (p.health.hp > 0).then_some((p.feet, p.height));
            map.swing_doors(body.as_slice());
            map.spin_spinners(body.as_slice());
        }
        if input.launches(&p)
            && let Some(blast) = p.fire_grenade(&map)
        {
            let now = c.elapsed;
            c.sounds
                .push(Sound::distant("launcher-fire.ogg", now, 0., 0.9));
            c.hits += launch_offline(&mut map, blast, &mut c.launched);
        }
        grenades.blasts.append(&mut c.launched);
        if input.rockets(&p) {
            rocket_launcher::fire_offline(&mut c, &mut p, &mut map);
        }
        let struck = rocket_launcher::offline(&mut c, &mut p, &mut map, sky.wind());
        grenades.blasts.extend(struck);
        let thrown = if input.throws(&p) {
            p.throw_frag(&map)
        } else if input.smokes(&p) {
            p.throw_smoke(&map)
        } else {
            None
        };
        if let Some(frag) = thrown {
            grenade_audio::play(&mut c, &map, p.eye(), net::GrenadeCue::Throw(frag.pos));
            c.frags.push(frag);
        }
        if input.marks(&p)
            && let Some(at) = p.binocular_target(&map)
        {
            glasses.place_offline(at, c.elapsed);
        }
        if input.deploys(&p)
            && let Some(pos) = p.deploy_sensor(&map)
        {
            let set = c.elapsed;
            c.sensors.push((pos, set));
        }
        let elapsed = c.elapsed;
        c.sensors
            .retain(|&(_, set)| elapsed - set < sim::SENSOR_SECONDS);
        c.smokes.retain_mut(|cloud| {
            cloud.tune(&p.tuning);
            cloud.settle(&map);
            !cloud.step(net::DT)
        });
        let mut frags = std::mem::take(&mut c.frags);
        frags.retain_mut(|frag| {
            if !frag.step_with_bounce(&map, net::DT, |pos| {
                grenade_audio::play(&mut c, &map, p.eye(), net::GrenadeCue::Bounce(pos));
            }) {
                return true;
            }
            if frag.smoke {
                grenade_audio::play(&mut c, &map, p.eye(), net::GrenadeCue::Ignite(frag.pos));
                c.smokes.push(sim::Smoke::new(frag.pos));
                return false;
            }
            let blast = frag.pos;
            map.blast_panes(blast);
            let radius = p.tuning.get(sim::tuning::Knob::FragRadius);
            let hits: Vec<(usize, u8)> = map
                .5
                .stations
                .iter()
                .map(|&station| {
                    frag_damage(
                        &map,
                        blast,
                        &p.tuning,
                        vec3(station[0], 0., station[1]),
                        1.75,
                    )
                })
                .enumerate()
                .filter(|&(i, dmg)| dmg > 0 && map.2[i].hp > 0)
                .collect();
            for (i, dmg) in hits {
                map.2[i].hp = map.2[i].hp.saturating_sub(dmg);
                map.2[i].hits += 1;
                c.hits += 1;
            }
            let dmg = frag_damage(&map, blast, &p.tuning, p.feet, p.height);
            if dmg > 0 {
                let push = frag_knockback(blast, radius, p.feet, p.height);
                p.knock(push);
                p.health.hp = p.health.hp.saturating_sub(dmg);
                p.health.hits += 1;
            }
            grenades.blasts.push(blast);
            false
        });
        c.frags = frags;
        for &blast in &grenades.blasts[first_blast..] {
            sim::puncture(&mut c.smokes, sim::Puncture::Blast(blast), 0.);
        }
        grenades.live = c.frags.iter().map(|f| f.pos).collect();
        grenades.smoking = c.frags.iter().map(|f| f.smoke).collect();
        grenades.smokes.clone_from(&c.smokes);
        grenades.sensors = c.sensors.iter().map(|&(pos, _)| pos).collect();
    }
    let old_offset = c.view.smoothing().0;
    c.view.step(before, shift, was_alive != (p.health.hp > 0));
    c.view.predict_walk(&p, &map);
    if let Some(t) = link.as_deref_mut().and_then(|l| l.trace.as_mut()) {
        t.finish(&c.view, old_offset, shift, was_alive != (p.health.hp > 0));
    }
    if p.health.hp == 0 {
        let now = clock(link.as_deref());
        c.down_since.get_or_insert(now);
    } else {
        c.down_since = None;
    }
    if !was_alive && p.health.hp > 0 {
        c.hits = 0;
        c.previous_ads = p.ads;
        c.previous_gait = p.gait_sway();
        c.previous_weapon = p.weapon_offset();
        c.marks.clear();
        c.confirmed_shot = None;
        c.incoming = default();
        flashes.clear_local();
        p.last = None;
    }
    if p.health.hp == 0 {
        c.held = false;
        c.aim.block();
        if was_alive {
            c.sounds.retain(|sound| sound.path == "rocket-impact.ogg");
        }
        flashes.clear_local();
        p.flash = 0.;
    }
    let now = c.elapsed;
    c.sounds
        .extend(wound_sounds(previous_health, p.health, now));
    for &blast in &grenades.blasts[first_blast..] {
        queue_blast(&mut c, &map, blast, p.eye());
    }
    if was_alive && p.health.hp > 0 && p.slot != previous_slot {
        c.sounds
            .push(Sound::distant("weapon-draw.ogg", now, 0., 0.46));
    }
    let takeoff = !previous_hop.0 && p.jumped && now - c.hop_cues.0 > 0.3;
    let landing = p.recovery > previous_hop.1 && now - c.hop_cues.1 > 0.3;
    if takeoff || landing {
        if takeoff {
            c.hop_cues.0 = now;
        } else {
            c.hop_cues.1 = now;
        }
        let hop = hop_sounds(&map, p.feet, landing, now, 0., c.hop_index);
        c.hop_index = c.hop_index.wrapping_add(1);
        c.sounds.extend(hop);
    }
    // Crossings follow actual body movement, including delayed clearance under cover.
    for (height, lower, raise, volume) in [
        (1.50, "crouch.ogg", "stand.ogg", 0.39),
        (0.97, "prone.ogg", "rise.ogg", 0.56),
    ] {
        if (previous_height < height) != (p.height < height) {
            let path = if p.height < height { lower } else { raise };
            c.sounds.push(Sound::distant(path, now, 0., volume));
        }
    }
    c.reload_view.step(
        p.reload,
        p.arm(),
        p.cooldown,
        p.health.hp == 0 || (reports > 0 && p.reload <= 0.),
    );
    rocket_launcher::reload_sounds(&mut c, &p);
    if p.reload > 0. {
        c.held = false;
    }
    if let Some(elapsed) = c.reload_view.elapsed {
        // Match the hand reaching, seating the magazine and returning to the grip.
        let clips = match p.arm() {
            RifleVariant::Pistol => ["pistol-out.ogg", "pistol-in.ogg", "pistol-lock.ogg"],
            RifleVariant::SniperBolt | RifleVariant::SniperHeavy => {
                ["bolt-out.ogg", "bolt-in.ogg", "bolt-lock.ogg"]
            }
            _ => ["reload-out.ogg", "reload-in.ogg", "reload-bolt.ogg"],
        };
        let cues = [(1.22, clips[0]), (0.56, clips[1]), (0.37, clips[2])];
        while let Some(&(remaining, path)) = cues.get(c.reload_stage) {
            if 1. - c.reload_view.magazine(elapsed) > remaining / RELOAD_SECONDS {
                break;
            }
            c.reload_stage += 1;
            if c.reload_stage < 3 || p.ammo == 0 {
                c.sounds.push(Sound::distant(path, now, 0., 0.48));
            }
        }
    } else {
        c.reload_stage = 0;
    }
    for _ in 0..reports {
        flashes.trigger_local(p.arm());
        let speed = [1., 0.988, 1.014, 0.995, 1.008][p.ammo as usize % 5];
        c.sounds
            .extend(shot_sounds(p.arm(), map.3, now, None, speed));
    }
    for (eye, rifle) in remote_reports {
        let heard = Some((eye, p.eye().distance(eye)));
        c.sounds.extend(shot_sounds(rifle, map.3, now, heard, 1.));
    }
    let (stride, volume) = if p.height < 1.6 {
        (0.95, 0.24)
    } else if p.jog && p.speed.xz().length() > SPRINT_THRESHOLD {
        // Sprint gait only at sprint speed, which needs the forward key (#100).
        (1.84, 0.78)
    } else {
        (1.60, 0.52)
    };
    let volume = if p.shuffle {
        volume * SHUFFLE_HUSH
    } else {
        volume
    };
    // Sample once per footfall so frame rate never changes the gait.
    let index = c.step_index as usize;
    let foot = index % 2;
    let stride = stride
        * [
            0.96, 1.03, 1.01, 1.05, 0.97, 0.99, 0.95, 1.02, 0.98, 1.04, 1.0, 0.99,
        ][index % 12];
    if p.velocity != 0. || p.height < 1. || p.speed.length_squared() < 0.01 {
        p.steps = 0.;
    } else if p.steps >= stride {
        p.steps %= stride;
        if let Some(surface) = footstep_bank(&map, p.feet) {
            let sample = foot + 2 * [0, 0, 1, 1, 0, 1, 1, 0, 1, 1, 0, 0, 1, 0][index % 14];
            let volume = volume * [0.89, 0.98, 0.86, 1.0, 0.94, 0.92, 0.84, 0.96, 0.91][index % 9];
            let speed = [0.95, 1.01, 0.97, 0.99, 0.93][index % 5];
            c.step_index = c.step_index.wrapping_add(1);
            c.sounds.push(Sound {
                damp_metal: false,
                source: None,
                path: surface[sample],
                at: now,
                speed,
                volume,
            });
        }
    }
    c.tracers.retain(|tracer| tracer.span(now).is_some());
    // Motion sensors flash silently (#209, #359).
    grenades.clock = c.elapsed;
    for (shot, plate_x, local, incoming, provisional) in shots {
        if local && provisional.is_none() {
            c.confirmed_shot = Some(shot);
        }
        if local && shot.strike.is_some_and(|s| !s.immune()) {
            c.hits += 1;
        }
        let confirmation = shot.strike.filter(|_| local).and_then(HitKind::of);
        if let Some(kind) = confirmation {
            c.queue_hit(kind, now);
        }
        // The victim hears the close impact from the authoritative hit count,
        // even if the corresponding shot event arrived late or was lost.
        // The shooter already hears the body thump. Avoid a delayed second hit.
        let close_strike = incoming || Hitmarker::replaces_world_hit(confirmation);
        if !local
            && !incoming
            && p.health.hp > 0
            && let Some(zing) = near_miss_zing_sound(&shot, p.eye(), now, c.zing_index)
        {
            c.zing_index = c.zing_index.wrapping_add(1);
            c.sounds.push(zing);
        }
        if !close_strike && let Some(mut sound) = impact_sound(&shot, p.eye(), now, c.impact_index)
        {
            if sound.path == "body.ogg" && !wound_queue.allow_body_audio(now) {
                // Rate-limit burst body impacts so footsteps stay audible.
            } else {
                if map.3 == Level::Embassy && sound.path != "body.ogg" {
                    sound.volume *= 0.72;
                }
                c.impact_index = c.impact_index.wrapping_add(1);
                c.sounds.push(sound);
            }
        }
        // Cover the bullet passed through is marked and heard as well.
        if let Some(h) = shot.entry {
            let pierced = Shot {
                hit: Some(h),
                strike: None,
                ..shot
            };
            if let Some(mut sound) = impact_sound(&pierced, p.eye(), now, c.impact_index) {
                if map.3 == Level::Embassy {
                    sound.volume *= 0.72;
                }
                c.impact_index = c.impact_index.wrapping_add(1);
                c.sounds.push(sound);
            }
        }
        mark_shot(&mut c, &map, &shot, plate_x, provisional);
    }
    play_sounds(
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
    c.fire = false;
    c.reload = false;
    c.jump = false;
}
/// Plays the queued sounds that are due by `now`, heard from the watched
/// player when there is one and from `p` otherwise.
#[allow(clippy::too_many_arguments)]
fn play_sounds(
    c: &mut Controls,
    p: &Player,
    now: f32,
    map: &Range,
    audio: &RangeAudio,
    clips: &Assets<AudioSource>,
    voices: &mut Assets<directional::Voice>,
    routes: &mut directional::Routes,
    commands: &mut Commands,
) {
    let listener = c.listener.clone().unwrap_or_else(|| p.clone());
    c.sounds.retain(|sound| {
        if sound.at > now {
            return true;
        }
        let settings = PlaybackSettings::DESPAWN
            .with_volume(bevy::audio::Volume::Linear(sound.volume))
            .with_speed(sound.speed);
        // A short reflected tail follows the direct report in covered rooms.
        let origin = sound.source.unwrap_or_else(|| listener.eye());
        if matches!(
            sound.path,
            "shot.ogg"
                | "shot-embassy.ogg"
                | "shot-m4.ogg"
                | "shot-mk12.ogg"
                | "shot-m24.ogg"
                | "shot-m82.ogg"
                | "shot-m18.ogg"
        ) && listener.eye().distance_squared(origin) < 35. * 35.
            && map
                .ray(origin, Vec3::Y, 8.)
                .is_some_and(|h| h.normal.y < -0.5)
            && (sound.source.is_none() || clips.get(&audio.0[sound.path]).is_some())
        {
            let reflected = PlaybackSettings::DESPAWN
                .with_volume(bevy::audio::Volume::Linear(sound.volume * 0.32));
            if let Some(pos) = sound.source {
                if let Some(clip) = clips.get(&audio.0["shot-hall.ogg"]) {
                    let route = routes.get(map, listener.eye(), pos);
                    let (voice, emitter) =
                        directional::Voice::routed(clip.clone(), pos, &listener, route);
                    commands.spawn((AudioPlayer(voices.add(voice)), reflected, emitter));
                }
            } else {
                commands.spawn((
                    AudioPlayer::new(audio.0["shot-hall.ogg"].clone()),
                    reflected,
                ));
            }
        }
        let clip = &audio.0[sound.path];
        if let Some(source) = sound.source {
            let Some(data) = clips.get(clip) else {
                return now - sound.at < 0.25;
            };
            // Walls between you and the sound muffle it (#176), and the
            // sharper part arrives through the nearest opening.
            let route = routes.get(map, listener.eye(), source);
            let (mut voice, emitter) =
                directional::Voice::routed(data.clone(), source, &listener, route);
            voice.damp_metal = sound.damp_metal;
            if sound.path == MASONRY_IMPACT {
                voice.masonry_distance = listener.eye().distance(source);
            }
            commands.spawn((AudioPlayer(voices.add(voice)), settings, emitter));
        } else {
            commands.spawn((AudioPlayer::new(clip.clone()), settings));
        }
        false
    });
}
struct DeathView {
    fall: kit::collapse::Collapse,
    start: Transform,
    base: Transform,
}
impl DeathView {
    fn new(p: &Player, start: Transform, link: Option<&net::Client>) -> Self {
        Self {
            fall: kit::collapse::Collapse::local(p, link),
            start,
            base: Transform::from_translation(p.feet).with_rotation(Quat::from_rotation_y(p.yaw)),
        }
    }

    fn pose(&mut self, map: &Range, dt: f32) -> Transform {
        let root = self.fall.advance(map, self.base, dt);
        let t = self.fall.progress();
        let rig = kit::collapse::collapsed_rig(injury::Health::default(), &self.fall);
        let chest = self.fall.figure(&rig).chest;
        let head = root.transform_point(chest.transform_point(vec3(0., 0.68, -0.09)));
        let mut eye = self.start.translation.lerp(head, t);
        // Keep the near plane on the player's side of nearby walls and steps.
        let anchor = root.translation + Vec3::Y * 0.22;
        let delta = eye - anchor;
        if delta.length() > 0.001
            && let Some(hit) = map.ray(anchor, delta.normalize(), delta.length())
        {
            eye = anchor + delta.normalize() * (anchor.distance(hit.point) - 0.07).max(0.);
        }
        eye.y = eye.y.max(root.translation.y + 0.14);
        let rest = root.rotation * Quat::from_rotation_x(-0.09) * Quat::from_rotation_z(-1.15);
        Transform::from_translation(eye).with_rotation(self.start.rotation.slerp(rest, t))
    }
}

/// Now, or the time in the demo being played.
fn clock(link: Option<&net::Client>) -> std::time::Instant {
    link.map_or_else(std::time::Instant::now, net::Client::clock)
}

fn respawn_wait(start: Option<std::time::Instant>, now: std::time::Instant) -> u64 {
    net::RESPAWN_DELAY
        .as_secs()
        .saturating_sub(start.map_or(0, |t| now.saturating_duration_since(t).as_secs()))
}
#[derive(Component)]
struct DownPrompt;
#[derive(Component)]
struct RecordingIndicator;

/// The browser can hand off to any registered copy, including an Intel
/// launcher on Apple silicon. Check the game binary itself on startup.
fn warn_if_translated(app: &mut App) {
    if !cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        return;
    }
    let Ok(cpu) = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.optional.arm64"])
        .output()
    else {
        return;
    };
    if cpu.status.success() && cpu.stdout.trim_ascii() == b"1" {
        show_architecture_warning(app);
    }
}

fn show_architecture_warning(app: &mut App) {
    const MESSAGE: &str = "Intel build on Apple silicon (Rosetta)\nFor better performance, download the Apple silicon build from the lobby.";
    eprintln!("{MESSAGE}");
    app.add_systems(Startup, |mut commands: Commands| {
        commands.spawn((
            ArchitectureWarning,
            GlobalZIndex(60),
            Node {
                position_type: PositionType::Absolute,
                top: px(56.),
                left: percent(10.),
                max_width: percent(80.),
                padding: UiRect::axes(px(16.), px(10.)),
                ..default()
            },
            bevy::ui::FocusPolicy::Pass,
            BackgroundColor(hud_style::MENU_PANEL),
            hud_style::panel_outline(hud_style::BORDER_WARN),
            Text::new(MESSAGE),
            TextFont {
                font_size: FontSize::Px(17.),
                ..default()
            },
            TextColor(scene::color(hud_style::WARN_AMBER)),
        ));
    });
    app.add_systems(
        Update,
        |mut commands: Commands,
         time: Res<Time<Real>>,
         banner: Single<Entity, With<ArchitectureWarning>>| {
            if time.elapsed_secs() >= 15. {
                commands.entity(*banner).despawn();
            }
        },
    );
}

#[derive(Component)]
struct ArchitectureWarning;

#[test]
fn architecture_warning_is_temporary_and_does_not_capture_input() {
    let mut app = App::new();
    app.init_resource::<Time<Real>>();
    show_architecture_warning(&mut app);
    app.update();
    let mut banners = app
        .world_mut()
        .query_filtered::<&bevy::ui::FocusPolicy, With<ArchitectureWarning>>();
    assert!(matches!(
        banners.single(app.world()),
        Ok(bevy::ui::FocusPolicy::Pass)
    ));
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(std::time::Duration::from_secs(16));
    app.update();
    assert_eq!(banners.iter(app.world()).count(), 0);
}

fn setup_recording_indicator(mut commands: Commands) {
    commands.spawn((
        RecordingIndicator,
        Node {
            position_type: PositionType::Absolute,
            top: px(hud_style::MARGIN),
            left: px(hud_style::MARGIN),
            ..default()
        },
        bevy::ui::FocusPolicy::Pass,
        Text::new("Recording replay"),
        TextFont {
            font_size: FontSize::Px(14.),
            ..default()
        },
        TextColor(scene::color(hud_style::TEXT_PRIMARY).with_alpha(0.65)),
        Visibility::Hidden,
    ));
}

fn show_recording_indicator(
    link: Option<Res<net::Client>>,
    mut indicator: Single<(&mut Visibility, &mut Text), With<RecordingIndicator>>,
) {
    let label = link
        .filter(|link| link.id != 0 && link.error.is_none() && !link.retrying())
        .and_then(
            |link| match (link.recording().is_some(), link.recording_demo()) {
                (true, true) => Some("Recording replay and demo"),
                (true, false) => Some("Recording replay"),
                (false, true) => Some("Recording demo"),
                (false, false) => None,
            },
        );
    indicator.0.set_if_neq(if label.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if let Some(label) = label.filter(|label| indicator.1.0 != *label) {
        indicator.1.0 = label.into();
    }
}

/// Records online matches to `replays/` beside the game (#255): each one
/// when `record_matches = true` is in settings.cfg, and on F9 by hand.
/// F9 starts or stops the recording until the next connection.
fn record_matches(
    keys: Res<ButtonInput<KeyCode>>,
    prefs: Res<settings::Settings>,
    link: Option<ResMut<net::Client>>,
    mut by_hand: Local<Option<bool>>,
) {
    let Some(mut link) = link else {
        *by_hand = None;
        return;
    };
    if keys.just_pressed(KeyCode::F9) {
        *by_hand = Some(link.recording().is_none());
    }
    if link.id == 0 || link.error.is_some() || link.demo_ticks().is_some() {
        return;
    }
    let wanted = by_hand.unwrap_or(prefs.record_matches());
    let name = |path: &std::path::Path| {
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    if wanted && link.recording().is_none() {
        let notice = match settings::replays_dir()
            .ok_or_else(|| std::io::Error::other("no folder beside the game"))
            .and_then(|dir| link.record_to(&dir, crate::version()))
        {
            Ok(path) => format!("Recording this match to replays/{}. F9 stops.", name(&path)),
            Err(e) => {
                // Do not try again every tick.
                *by_hand = Some(false);
                format!("Cannot record this match: {e}")
            }
        };
        link.chat_log().notice(notice);
    } else if !wanted && let Some(result) = link.stop_recording() {
        let notice = match result {
            Ok(path) => format!("Saved replays/{}.", name(&path)),
            Err(e) => format!("The recording could not be saved: {e}"),
        };
        link.chat_log().notice(notice);
    }
}

/// A spinner's model node, and how it stands at rest.
struct SpinNode {
    name: String,
    entity: Entity,
    rest: Transform,
}

/// Turns each spinner's model node as the map has it turned (#851, #852).
/// The nodes are found by name once their model has loaded.
fn spinners(
    map: Res<Range>,
    named: Query<(Entity, &Name), With<Children>>,
    parents: Query<&ChildOf>,
    globals: Query<&GlobalTransform>,
    mut poses: Query<&mut Transform>,
    mut nodes: Local<Vec<Option<SpinNode>>>,
    mut frame: Local<u32>,
) {
    let spinners = map.spinners();
    nodes.resize_with(spinners.len(), || None);
    *frame = frame.wrapping_add(1);
    for (spinner, slot) in spinners.iter().zip(nodes.iter_mut()) {
        let lost = slot
            .as_ref()
            .is_none_or(|n| n.name != spinner.node || poses.get(n.entity).is_err());
        if lost {
            *slot = None;
            // Look again every half second until the model has loaded.
            if *frame % 30 != 1 {
                continue;
            }
            let Some((entity, _)) = named.iter().find(|(_, name)| name.as_str() == spinner.node)
            else {
                continue;
            };
            let Ok(rest) = poses.get(entity) else {
                continue;
            };
            *slot = Some(SpinNode {
                name: spinner.node.clone(),
                entity,
                rest: *rest,
            });
        }
        let Some(node) = slot else {
            continue;
        };
        let parent = parents
            .get(node.entity)
            .ok()
            .and_then(|c| globals.get(c.parent()).ok())
            .map_or(bevy::math::Affine3A::IDENTITY, GlobalTransform::affine);
        let turn = bevy::math::Affine3A::from_translation(spinner.pivot)
            * bevy::math::Affine3A::from_axis_angle(spinner.axis, spinner.angle)
            * bevy::math::Affine3A::from_translation(-spinner.pivot);
        let local = parent.inverse() * turn * parent * node.rest.compute_affine();
        if let Ok(mut pose) = poses.get_mut(node.entity) {
            *pose = Transform::from_matrix(local.into());
        }
    }
}

/// Stands each door leaf where the map has it, sounds a leaf as it starts
/// to swing and as it shuts, and offers the door in view (#270).
fn doors(
    map: Res<Range>,
    p: Res<Player>,
    prefs: Res<settings::Settings>,
    mut c: ResMut<Controls>,
    mut leaves: Query<(&scene::DoorLeaf, &mut Transform)>,
    prompt: Single<(&mut Text, &mut Node), With<DoorPrompt>>,
    mut last: Local<Vec<f32>>,
) {
    let doors = map.doors();
    for (leaf, mut pose) in &mut leaves {
        if let Some(door) = doors.get(leaf.0) {
            // The leaf's slab and joinery are its children (#814).
            *pose = map.0[door.solid].pose;
        }
    }
    if last.len() != doors.len() {
        *last = doors.iter().map(|d| d.open).collect();
    }
    let now = c.elapsed;
    for (door, before) in doors.iter().zip(last.iter_mut()) {
        let (was, open) = (*before, door.open);
        *before = open;
        let centre = map.0[door.solid].pose.translation;
        let large =
            matches!(door.style, Some(sim::maps::DoorStyle::Firehouse)) || door.size.x >= 1.55;
        let sound = if was == 0. && open > 0. {
            Some((
                if large {
                    "gate-open.ogg"
                } else {
                    "door-open.ogg"
                },
                0.55,
                1.,
            ))
        } else if was != open && open == 0. {
            Some((
                if large {
                    "gate-close.ogg"
                } else {
                    "door-close.ogg"
                },
                0.7,
                1.,
            ))
        } else {
            None
        };
        if let Some((path, volume, speed)) = sound {
            let mut sound = Sound::distant(path, now, p.eye().distance(centre), volume);
            sound.source = Some(centre);
            sound.speed = speed;
            c.sounds.push(sound);
        }
    }
    let (mut text, mut node) = prompt.into_inner();
    match map.door_for(&p) {
        Some(door) => {
            let verb = if doors[door].opening { "Close" } else { "Open" };
            text.0 = format!("[{}] {verb} door", prefs.label(KeyCode::KeyV));
            node.display = Display::Flex;
        }
        None => node.display = Display::None,
    }
}

/// Shows each window pane as it stands: clouded once cracked and gone once
/// broken. A pane that breaks is heard shattering at the window, and its
/// shards fly the way the glass broke (#366).
#[allow(clippy::too_many_arguments)]
fn panes(
    mut commands: Commands,
    map: Res<Range>,
    p: Res<Player>,
    mut c: ResMut<Controls>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut glass: Query<(&scene::WindowPane, &mut Visibility, &mut glazing::Glazing)>,
    mut last: Local<Vec<sim::glass::State>>,
    mut alternate: Local<bool>,
    mut looks: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
) {
    use sim::glass::State;
    let panes = map.panes();
    let fresh = last.len() != panes.len();
    if fresh {
        *last = vec![State::Whole; panes.len()];
    }
    for (pane, mut visible, mut material) in &mut glass {
        let (Some(now), Some(was)) = (panes.get(pane.index), last.get(pane.index)) else {
            continue;
        };
        if fresh || now.state != *was {
            (*material, *visible) = pane.appearance(now.state);
        }
    }
    let (mesh, material) = looks
        .get_or_insert_with(|| {
            let sliver = meshes.add(Cuboid::default());
            let glass = materials.add(scene::glass_material(0xb8cdd2, true));
            (sliver, glass)
        })
        .clone();
    let elapsed = c.elapsed;
    for (i, pane) in panes.iter().enumerate() {
        let was = std::mem::replace(&mut last[i], pane.state);
        let State::Broken { outward } = pane.state else {
            continue;
        };
        if fresh || was.broken() {
            continue;
        }
        let away = pane.normal() * if outward { 1. } else { -1. };
        let centre = pane.pose.translation;
        let sill = centre + away * 0.35 - pane.pose.rotation * Vec3::Y * (pane.size.y * 0.5);
        let floor = map
            .ray(sill, Vec3::NEG_Y, 30.)
            .map_or(sill.y - 1., |h| h.point.y);
        shards::spawn(
            &mut commands,
            pane,
            away,
            floor,
            mesh.clone(),
            material.clone(),
        );
        // The marks left on the glass go with it.
        c.marks.retain(|m| m.hit.surface != pane.solid);
        let path = ["glass.ogg", "glass-alt.ogg"][usize::from(*alternate)];
        *alternate = !*alternate;
        let mut sound = Sound::distant(path, elapsed, p.eye().distance(centre), 1.);
        sound.source = Some(centre);
        c.sounds.push(sound);
    }
}

fn respawn_message(
    c: Res<Controls>,
    p: Res<Player>,
    link: Option<Res<net::Client>>,
    range: Res<server_controls::Offline>,
    mut panel: Single<&mut Node, With<DownPromptPanel>>,
    mut prompt: Single<&mut Text, With<DownPrompt>>,
    watch: Res<watch::Watch>,
) {
    if p.health.hp > 0 || watch.loose.is_some() {
        panel.display = Display::None;
        return;
    }
    panel.display = Display::Flex;
    if link.is_none() && range.left() == Some(0) {
        prompt.0 = "NO RESPAWNS LEFT. PRESS F5 AND RESET RANGE TO START OVER".into();
        return;
    }
    let left = link
        .as_ref()
        .map_or_else(|| range.left(), |l| l.respawns_left());
    let mode = link.as_ref().and_then(|l| l.game()).map(|g| g.mode);
    prompt.0 = down_prompt(
        respawn_wait(c.down_since, clock(link.as_deref())),
        left,
        mode,
    );
}

/// What a downed player reads: `left` respawns remain, `None` for no limit.
fn down_prompt(wait: u64, left: Option<u8>, mode: Option<net::GameMode>) -> String {
    use net::GameMode::{Deathmatch, Team};
    if left == Some(0) {
        let next = match mode {
            None | Some(Deathmatch | Team) => "MATCH",
            Some(_) => "ROUND",
        };
        return format!("NO RESPAWNS LEFT. WAIT FOR THE NEXT {next}");
    }
    let prompt = if wait == 0 {
        "LEFT-CLICK TO RESPAWN".into()
    } else {
        format!("RESPAWN IN {wait}...")
    };
    left.map_or(prompt.clone(), |n| format!("{prompt}   ({n} LEFT)"))
}

#[test]
fn the_down_prompt_counts_respawns_and_names_the_wait() {
    use net::GameMode::*;
    assert_eq!(down_prompt(2, None, None), "RESPAWN IN 2...");
    assert_eq!(
        down_prompt(0, Some(3), Some(Team)),
        "LEFT-CLICK TO RESPAWN   (3 LEFT)"
    );
    let out = |mode| down_prompt(0, Some(0), Some(mode));
    assert!(out(Deathmatch).ends_with("NEXT MATCH"));
    assert!(out(Elimination).ends_with("NEXT ROUND"));
}

/// How far the rifle is canted to work its bolt, `t` of the way through the
/// cycle after a shot: it rolls over as the handle lifts and settles back
/// once the bolt is home (#539).
fn bolt_cant(t: Option<f32>) -> f32 {
    let ease = |a: f32, b: f32, t: f32| {
        let x = ((t - a) / (b - a)).clamp(0., 1.);
        x * x * (3. - 2. * x)
    };
    t.map_or(0., |t| ease(0.02, 0.15, t) * (1. - ease(0.62, 0.82, t)))
}

fn position_rifle(
    rifle: &mut Transform,
    p: &Player,
    offset: Vec3,
    progress: f32,
    cycle: Option<f32>,
) {
    // Ease into and out of the cant with zero speed at both ends.
    let reload = (std::f32::consts::PI * progress).sin().powi(2);
    let work = bolt_cant(cycle);
    // The rifle rises from below the frame while it is brought up.
    let raise = (p.equip / EQUIP_SECONDS).clamp(0., 1.);
    rifle.translation = offset
        + vec3(-0.09, 0.015, -0.13) * reload
        + vec3(-0.035, 0.025, -0.02) * work
        + vec3(0.02, -0.22, 0.08) * raise * raise;
    rifle.rotation = Quat::from_euler(
        EulerRot::XYZ,
        0.16 * reload + 0.05 * work,
        -0.07 * reload - 0.1 * work,
        // Clockwise in first person brings the well towards the support hand.
        -0.46 * reload + 0.38 * work,
    );
    rifle.scale = vec3(1.0, 1.0, p.arm().specs().barrel_scale);
}

/// Whether the player looks through the M4A1's reflex sight, so its red dot
/// takes the place of the white one (#856).
fn reflex_dot_lit(p: &Player) -> bool {
    rifle_in_hand(p.slot)
        && rifle_models::Look::equipped(p) == rifle_models::Look::Coyote
        && p.ads > 0.9
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn display(
    prefs: Res<settings::Settings>,
    fixed: Res<Time<Fixed>>,
    link: Option<Res<net::Client>>,
    p: Res<Player>,
    c: Res<Controls>,
    map: Res<Range>,
    mut camera: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut rifle: Single<&mut Transform, (With<scene::Rifle>, Without<Camera3d>)>,
    mut rig_visibility: Query<
        (&mut Visibility, Has<scene::Rifle>),
        Or<(With<scene::Rifle>, With<scene::Reticle>)>,
    >,
    mut dot: Single<&mut BackgroundColor, With<scene::Reticle>>,
    mut death: Local<Option<DeathView>>,
    mut diagnostic_title: Single<&mut Text, (With<DiagnosticTitle>, Without<Hud>)>,
    mut hud: Single<&mut Text, (With<Hud>, Without<DiagnosticTitle>)>,
    mut gizmos: Gizmos,
    time: Res<Time>,
    (readouts, glasses): (Res<scene::Readouts>, Res<binoculars::Binoculars>),
) {
    let inspection_authorized = debug_geometry::authorized(link.as_deref());
    let fraction = fixed.overstep_fraction();
    let dead = p.health.hp == 0;
    // The scope draws its own crosshair.
    let scoped = scope::through_optic(&p) || p.rocket_sight_up();
    let stowed = !rifle_in_hand(p.slot);
    for (mut visibility, is_rifle) in &mut rig_visibility {
        visibility.set_if_neq(if dead || scoped || (is_rifle && stowed) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    if dead {
        let view = death.get_or_insert_with(|| DeathView::new(&p, *camera.0, link.as_deref()));
        *camera.0 = view.pose(&map, time.delta_secs());
    } else {
        *death = None;
        camera.0.translation = c.view.eye(p.eye(), fraction);
        camera.0.rotation = p.view_rotation(c.previous_gait.lerp(p.gait_sway(), fraction));
        if c.jolt > 0. {
            camera.0.rotation *= rocket_launcher::shaken(c.jolt, time.elapsed_secs());
        }
    }
    if let Projection::Perspective(lens) = &mut *camera.1 {
        let raised = c.previous_ads.lerp(p.ads, fraction)
            * death.as_ref().map_or(1., |v| 1. - v.fall.progress());
        lens.fov = if p.slot == WeaponSlot::Binoculars {
            binoculars::fov(1.05, glasses.magnification(), raised)
        } else if p.slot == WeaponSlot::Rocket {
            binoculars::fov(1.05, sim::rocket::SIGHT_POWER, raised)
        } else {
            1.05 - p.arm().specs().ads_zoom * raised
        };
        lens.near = 0.025;
    }
    position_rifle(
        &mut rifle,
        &p,
        c.previous_weapon.lerp(p.weapon_offset(), fraction),
        c.reload_view.progress(fraction),
        rifle_models::cycle(&p, fraction),
    );
    let offset = p.rot() * p.barrel();
    let obstruction = map.ray(p.eye(), offset.normalize(), offset.length() + 0.04);
    dot.0 = if obstruction.is_some_and(|h| p.eye().distance(h.point) <= offset.length()) {
        scene::color(0xff5726)
    } else if reflex_dot_lit(&p) {
        // The sight's own red dot marks the aim (#856).
        Color::NONE
    } else {
        Color::WHITE
    };
    if let Some(h) = obstruction {
        rifle.translation.z += (offset.length() - p.eye().distance(h.point) + 0.04).max(0.);
    }
    let tint = scene::color(0xffbf43).with_alpha(0.8);
    for tracer in &c.tracers {
        if let Some((tail, head)) = tracer.span(c.elapsed) {
            let points = (0..=4).map(|i| tracer.point(tail + (head - tail) * i as f32 / 4.));
            gizmos.linestrip(points, tint);
        }
    }
    if !scene::show_diagnostics(&c, link.as_deref()) {
        return;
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
    } else if c.semi {
        "SEMI"
    } else {
        "AUTO"
    };
    let result = p.last.map_or(String::new(), |s| {
        if let Some(hit) = s.strike
            && hit.immune()
        {
            return "IMMUNE  spawn protected".to_owned();
        }
        if let Some(hit) = s.strike {
            return format!(
                "{} -{} HP   hit {}   {}",
                hit.region.label(),
                hit.damage,
                hit.count,
                if hit.remaining == 0 {
                    "DOWN".to_owned()
                } else {
                    format!("{} HP left", hit.remaining)
                }
            );
        }
        match s.hit {
            Some(h) => format!("{}  {:.2} m", h.name, s.eye.distance(h.point)),
            None => "miss".into(),
        }
    });
    use KeyCode::*;
    let help = if c.active {
        format!(
            "{} run   {}/{} peek   {} down   {} up/jump   {} mode   {} reload   Esc Menu",
            prefs.label(ShiftLeft),
            prefs.label(KeyQ),
            prefs.label(KeyE),
            prefs.label(KeyZ),
            prefs.label(Space),
            prefs.label(KeyF),
            prefs.label(KeyR)
        )
    } else {
        format!(
            "Click to enter {}   Esc Menu   F8 Feedback   F12 Screenshot",
            map.title()
        )
    };
    let rifle_specs = p.rifle.specs();
    let role_tag = match p.role {
        UnitRole::Medic => format!(
            "{} ({}, {} MED)",
            p.role.specs().label,
            rifle_specs.label,
            p.medkits
        ),
        UnitRole::Grenadier if p.rocketeer() => format!(
            "{} ({}, {}+{} rockets)",
            p.role.specs().label,
            rifle_specs.label,
            u8::from(p.rocket_loaded),
            p.rockets
        ),
        UnitRole::Grenadier => {
            format!(
                "{} ({}, {}x40mm)",
                p.role.specs().label,
                rifle_specs.label,
                p.grenades
            )
        }
        _ => format!("{} ({})", p.role.specs().label, rifle_specs.label),
    };
    diagnostic_title.0 = format!("{role_tag}   /   {mode}");
    hud.0 = format!(
        "{state}   {:02} / {}   {result}   {}\n{help}",
        p.ammo,
        rifle_specs.capacity,
        readouts.line()
    );
    hud.0.push_str(&format!(
        "\n  Hits {}   HP {}   Taken {}   Frags {}",
        c.hits, p.health.hp, p.health.hits, p.frags
    ));
    if let Some(link) = &link {
        hud.0 = hud.0.replace("T reset   ", "");
        if let Some(progress) = link.join_progress() {
            hud.0 = if let Some(slug) = link.map_switching() {
                format!(" Switching to {slug}: {} ", progress.label())
            } else {
                format!(" Reconnecting: {} ", progress.label())
            };
        } else if let (Some(slug), Some(err)) = (link.map_switching(), &link.error) {
            hud.0 = format!(
                " Switching to {slug} failed ({err})  |  trying again (attempt {}) ",
                link.switch_failures() + 1
            );
        } else if let Some(err) = &link.error {
            hud.0 = format!(" Disconnected ({err})  |  Press Enter to rejoin ");
        } else if p.health.hp == 0 {
            hud.0 = format!(
                " DOWN   {}   {} hits taken ",
                p.health.last.map_or("", |region| region.label()),
                p.health.hits
            );
        } else if link.id == 0 {
            hud.0 = format!(" Joining {}... ", map.title());
        } else {
            hud.0.push_str(&format!(
                "\n  {} {}  |  {} online  |  {}  |  sync {:.0} mm  |  smoothing {:.0} mm  |  remote delay {:.0} ms",
                link.display_name(),
                if link.udp() { "UDP" } else { "TCP" },
                link.others.len() + 1,
                link.confirmation.map_or_else(
                    || "Shot RTT --".to_string(),
                    |(id, ms)| format!("Shot #{id} RTT {ms:.0} ms")
                ),
                link.correction * 1000.,
                c.view.residual() * 1000.,
                link.playback.delay_ms()
            ));
            if link.latency_ms > 0 {
                hud.0
                    .push_str(&format!("  |  simulated +{} ms RTT", link.latency_ms));
            }
        }
    }
    if c.debug && inspection_authorized {
        hud.0.push_str(
            "\n  Hitboxes: the pose you see; the server rewinds your shots to it (up to 250 ms)",
        );
        hud.0.push_str("\n  Head yellow | Chest cyan | Abdomen orange | Pelvis purple\n  Upper arm blue | Forearm mint | Thigh pink | Shin green | Collision teal (60m)");
        if let Some(trace) = link.as_deref().and_then(|l| l.traces().next_back()) {
            let scores = link.as_deref().map_or(&[][..], |l| l.scores());
            hud.0.push_str("\n  ");
            hud.0.push_str(
                &trace.summary(|id| scores.iter().find(|s| s.id == id).map(|s| s.name.as_str())),
            );
            hud.0
                .push_str("\n  Trace: path red, met pose drawn, gap white");
        }
        if let Some(s) = c.confirmed_shot.or(p.last) {
            gizmos.line(s.eye, s.aim, Color::WHITE);
            gizmos.line(
                s.muzzle,
                s.hit.map_or(s.end, |h| h.point),
                scene::color(0xffc435),
            );
            let result = s.strike.map_or_else(
                || s.hit.map_or("miss", |h| h.name),
                |strike| strike.region.label(),
            );
            hud.0.push_str(&format!(
                "\n  {}: aim {:.2}   muzzle {:.2}   impact {:.2} ({result})",
                if c.confirmed_shot.is_some() {
                    "Last confirmed shot"
                } else {
                    "Predicted shot"
                },
                s.aim,
                s.muzzle,
                s.end
            ));
        }
        hud.0.push_str("\n  ");
        hud.0.push_str(&c.predictions.summary());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn releasing_a_visible_free_cursor_does_not_notify_winit_again() {
        let mut world = World::new();
        let entity = world
            .spawn(CursorOptions {
                grab_mode: CursorGrabMode::Locked,
                visible: false,
                ..default()
            })
            .id();
        world.clear_trackers();
        let mut cursor = world.get_mut::<CursorOptions>(entity).unwrap();
        release_cursor(&mut cursor);
        assert!(cursor.is_changed());
        assert!(cursor.visible);
        assert_eq!(cursor.grab_mode, CursorGrabMode::None);

        world.clear_trackers();
        let mut cursor = world.get_mut::<CursorOptions>(entity).unwrap();
        release_cursor(&mut cursor);
        assert!(!cursor.is_changed());
    }

    #[test]
    fn touch_scroll_cycles_once_per_burst_and_wheel_ticks_stay_discrete() {
        let start = std::time::Instant::now();
        let mut wheel = WeaponScroll::default();
        let mut step = |ms, unit, y| {
            wheel.step(
                &AccumulatedMouseScroll {
                    unit,
                    delta: vec2(0., y),
                },
                start + std::time::Duration::from_millis(ms),
            )
        };
        use MouseScrollUnit::{Line, Pixel};
        assert_eq!(step(0, Pixel, 0.2), None);
        assert_eq!(step(10, Pixel, -5.), None);
        assert_eq!(step(20, Pixel, -4.), Some(1));
        for ms in (30..500).step_by(10) {
            assert_eq!(step(ms, Pixel, -1.), None);
        }
        assert_eq!(step(800, Pixel, 10.), Some(-1));
        assert_eq!(step(810, Line, -1.), Some(1));
        assert_eq!(step(820, Line, 1.), Some(-1));
    }

    use super::*;
    #[test]
    fn the_chat_shows_no_key_hints_until_typing() {
        assert_eq!(chat_prompt(None, false, 0), None);
        assert_eq!(
            chat_prompt(Some("hi"), false, 0).as_deref(),
            Some("hi_  Enter sends | Esc cancels | PgUp history")
        );
        assert_eq!(
            chat_prompt(Some(""), true, 2).as_deref(),
            Some("_  Wait a second and retry")
        );
        assert_eq!(
            chat_prompt(Some(""), false, 2).as_deref(),
            Some("_  2 newer below | PgDn")
        );
    }

    #[test]
    fn the_throw_meter_fills_with_the_hold() {
        assert_eq!(
            throw_meter(1. / 64.),
            "[|---------]",
            "a tap shows a sliver"
        );
        assert_eq!(throw_meter(0.5), "[|||||-----]");
        assert_eq!(throw_meter(1.), "[||||||||||]");
        assert_eq!(throw_meter(2.), "[||||||||||]");
    }
    #[test]
    fn magazine_waits_for_the_bolt_without_delaying_the_next_shot() {
        let rifle = RifleVariant::SniperBolt;
        let specs = rifle.specs();
        for delay in [net::DT, 0.5, 1.0] {
            let mut view = ReloadView::default();
            let mut last = 0.;
            for tick in 1..=140 {
                let elapsed = tick as f32 * net::DT;
                let cooldown = (specs.cooldown - delay - elapsed).max(0.);
                view.step(
                    (specs.reload_seconds - elapsed).max(0.),
                    rifle,
                    cooldown,
                    false,
                );
                let progress = view.progress(1.);
                if cooldown > 0. {
                    assert_eq!(progress, 0.);
                }
                assert!(progress >= last && progress - last < 0.018);
                last = progress;
            }
            assert_eq!(last, 1.);
        }
    }

    #[test]
    fn reload_does_not_rewind_or_stutter_on_corrected_ticks() {
        for rifle in [
            RifleVariant::Service,
            RifleVariant::Carbine,
            RifleVariant::Marksman,
            RifleVariant::SniperBolt,
            RifleVariant::SniperHeavy,
            RifleVariant::Suppressed,
            RifleVariant::Pistol,
        ] {
            let duration = rifle.specs().reload_seconds;
            for fps in [60, 120, 144, 240] {
                let mut view = ReloadView::default();
                let mut next = 0;
                for frame in 0..=(fps as f32 * duration).ceil() as usize {
                    let t = frame as f32 / fps as f32;
                    while next <= (t / net::DT) as usize {
                        let remaining = match next {
                            23 => 0.,
                            24 => 1.4,
                            68 => 0.08,
                            _ => duration - (next + 1) as f32 * net::DT,
                        };
                        view.step(remaining, rifle, 0., false);
                        next += 1;
                    }
                    assert!(
                        (view.progress((t / net::DT).fract()) - (t / duration).min(1.)).abs()
                            < 0.00001
                    );
                }
                view.step(0., rifle, 0., false);
                assert!(view.elapsed.is_none());
            }
        }
    }

    #[test]
    fn death_camera_settles_at_the_head_and_duplicate_hits_are_silent() {
        let map = Range::layout();
        let p = Player::default();
        let mut view = DeathView::new(&p, Transform::from_translation(p.eye()), None);
        assert_eq!(view.pose(&map, 0.).translation, p.eye());
        for _ in 0..180 {
            view.pose(&map, 1. / 60.);
        }
        let rest = view.pose(&map, 1. / 60.);
        assert!((0.13..0.45).contains(&rest.translation.y), "{rest:?}");
        assert!(rest.translation.z < -0.5);
        let health = injury::Health {
            hp: 0,
            hits: 3,
            ..default()
        };
        assert_eq!(
            wound_sounds(
                injury::Health {
                    hits: 1,
                    ..default()
                },
                health,
                1.
            )
            .count(),
            2
        );
        assert_eq!(wound_sounds(health, health, 1.).count(), 0);
        assert_eq!(wound_sounds(health, default(), 1.).count(), 0);
    }

    #[test]
    fn blast_after_a_limb_wound_has_no_limb_cue() {
        let mut hurt = injury::Health::default();
        hurt.wound(injury::Region::Shin, false);
        assert_eq!(
            wound_sounds(default(), hurt, 1.).next().unwrap().path,
            "wound-limb.ogg"
        );
        let before = hurt;
        assert!(hurt.blast(100));
        assert_eq!(
            wound_sounds(before, hurt, 2.).next().unwrap().path,
            "wound.ogg"
        );
    }

    #[test]
    fn embassy_footsteps_and_landings_keep_gravel_on_the_ballasted_roof() {
        let map = Level::Embassy.build();
        for (feet, name, bank, impact) in [
            (
                vec3(-63.95, -0.03, -24.55),
                "asphalt",
                PAVEMENT,
                "stone.ogg",
            ),
            (vec3(45., 0., -25.4), "ground", PAVEMENT, "stone.ogg"),
            (vec3(7., 6.4, -29.), "stone", TILE, "stone.ogg"),
            (vec3(33.75, 2.45, -13.75), "metal", STEEL, "metal.ogg"),
            (vec3(-28., 8.2, -18.35), "gravel", GRAVEL, "grit.ogg"),
        ] {
            assert_eq!(map.ground_surface(feet), Some(name), "{feet}");
            assert_eq!(footstep_bank(&map, feet), Some(bank), "{name}");
            for distance in [0., 6.] {
                let landing = hop_sounds(&map, feet, true, 0., distance, 0);
                assert_eq!(
                    landing.iter().map(|s| s.path).collect::<Vec<_>>(),
                    [bank[0], bank[1], impact],
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn jumping_into_the_temple_stream_lands_with_a_plunge_not_pitched_steps() {
        let file: sim::maps::MapFile =
            serde_json::from_slice(&std::fs::read("assets/maps/temple.map.json").unwrap()).unwrap();
        let map = file.to_range(Level::Castle).unwrap();
        // Where #844 was reported, wading in the stream.
        let feet = vec3(-17.04, map.surface_height(-17.04, 49.73).unwrap(), 49.73);
        assert_eq!(footstep_bank(&map, feet), Some(SPLASH));
        for index in 0..4 {
            for distance in [0., 6.] {
                let landing = hop_sounds(&map, feet, true, 0., distance, index);
                assert_eq!(landing[0].path, PLUNGE[index % 2]);
                assert!(landing.iter().all(|s| s.speed > 0.9), "pitched down");
                // No earth or footstep thud stacked under the plunge.
                assert!(
                    landing
                        .iter()
                        .all(|s| SPLASH.contains(&s.path) || PLUNGE.contains(&s.path))
                );
                assert!(landing[1..].iter().all(|s| s.volume < landing[0].volume));
                let takeoff = hop_sounds(&map, feet, false, 0., distance, index);
                assert_eq!(takeoff.len(), 1);
                assert!(SPLASH.contains(&takeoff[0].path));
            }
        }
        for name in PLUNGE {
            assert!(
                std::path::Path::new("assets").join(name).is_file(),
                "{name}"
            );
        }
    }

    #[test]
    fn crossing_a_bridge_uses_the_surface_above_the_creek() {
        let mut map = Range::layout();
        map.solids_mut().clear();
        map.5.terrain = None;
        map.block("water", vec3(0., -0.05, 0.), vec3(6., 0.1, 6.), 0);
        map.block("wood", vec3(0., 0.1, 0.), vec3(1., 0.1, 6.), 0);
        assert_eq!(footstep_bank(&map, Vec3::X), Some(SPLASH));
        let deck = Vec3::Y * 0.15;
        let steps = hop_sounds(&map, deck, false, 1., 5., 0);
        assert_eq!(steps[0].path, BOARDS[0]);
        assert_eq!(steps[0].source, Some(deck));
    }

    #[test]
    fn landing_on_converted_grass_trimesh_uses_soft_grass_and_dirt_audio_never_metal_or_stone() {
        let file = crate::sim::maps::MapFile {
            schema: crate::sim::maps::SCHEMA,
            id: "castle".into(),
            spawns: vec![
                crate::sim::maps::SpawnData {
                    pos: [-2., -2.],
                    yaw: 0.,
                },
                crate::sim::maps::SpawnData {
                    pos: [2., -2.],
                    yaw: 0.,
                },
                crate::sim::maps::SpawnData {
                    pos: [-2., 2.],
                    yaw: 0.,
                },
                crate::sim::maps::SpawnData {
                    pos: [2., 2.],
                    yaw: 0.,
                },
            ],
            solids: vec![crate::sim::maps::SolidData {
                name: "ground".into(),
                pos: [0., -2.0, 0.],
                rot: [0., 0., 0., 1.],
                size: [40., 1., 40.],
                color: 0x556644,
                collision_only: true,
                material: None,
            }],
            collision_mesh: Some(crate::sim::maps::CollisionMesh {
                vertices: vec![
                    [-4., 0., -4.],
                    [0., 0., -4.],
                    [0., 0., 4.],
                    [-4., 0., 4.],
                    [0., 0., -4.],
                    [4., 0., -4.],
                    [4., 0., 4.],
                    [0., 0., 4.],
                ],
                indices: vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]],
                materials: vec!["grass".into(), "metal".into()],
                tri_materials: vec![0, 0, 1, 1],
            }),
            ..crate::sim::maps::MapFile::default()
        };
        let map = file.to_range(Level::Castle).unwrap();
        // Landing on grass at (-2, 0, 0) (even inside Range's old gravel x/z box!) must play grass steps + dirt thud.
        let grass_land = hop_sounds(&map, vec3(-2., 0., 0.), true, 1.0, 0., 0);
        assert!(grass_land.iter().any(|s| s.path.starts_with("grass")));
        assert!(grass_land.iter().any(|s| s.path == "dirt.ogg"));
        assert!(
            !grass_land
                .iter()
                .any(|s| s.path == "metal.ogg" || s.path == "stone.ogg")
        );

        // Landing on metal plate at (2, 0, 0) plays hard steps + metal thud.
        let metal_land = hop_sounds(&map, vec3(2., 0., 0.), true, 1.0, 0., 0);
        assert!(metal_land.iter().any(|s| STEEL.contains(&s.path)));
        assert!(metal_land.iter().any(|s| s.path == "metal.ogg"));
    }

    #[test]
    fn impacts_follow_the_hit_not_the_shooter() {
        let map = Range::layout();
        let mut shot = map.shoot(Player::default().eye(), Quat::IDENTITY, MUZZLE);
        let hit = shot.hit.unwrap();
        for (name, x, path) in [
            ("glass", 2., "glass-chip.ogg"),
            (sim::glass::NAME, 2., "glass-chip.ogg"),
            ("metal", 2., "metal.ogg"),
            ("wood", 2., "wood.ogg"),
            ("stone", 2., MASONRY_IMPACT),
            ("grass", 2., "dirt.ogg"),
            ("dirt", 2., "dirt.ogg"),
            ("board", 0., "metal.ogg"),
            ("rail", 4., "impact-rail.ogg"),
            ("door", 4., "impact-door.ogg"),
            ("trunk", 4., "impact-trunk.ogg"),
            ("water", 4., "impact-water.ogg"),
            ("siding", -12., "wood.ogg"),
            ("siding", 11., MASONRY_IMPACT),
            ("ground", 0., "grit.ogg"),
            ("ground", -12., "dirt.ogg"),
        ] {
            // The brick-faced siding east of the track is masonry on the map.
            let material = match map
                .0
                .iter()
                .find(|s| s.name == name && s.pose.translation.x * x > 0.)
            {
                Some(s) if name == "siding" => s.material,
                _ => sim::material::Material::named(name),
            };
            shot.hit = Some(Hit {
                name,
                material,
                point: vec3(x, 0., -10.),
                ..hit
            });
            let sound = impact_sound(&shot, shot.eye, 1., 0).unwrap();
            assert_eq!(sound.path, path);
            assert_eq!(sound.damp_metal, path == "metal.ogg");
            assert_eq!(sound.source, Some(shot.hit.unwrap().point));
            assert!(sound.at > 1.);
            let remote = impact_sound(&shot, Vec3::X * 12., 1., 1).unwrap();
            assert_eq!((remote.path, remote.source), (path, sound.source));
        }
        shot.hit = None;
        assert!(impact_sound(&shot, shot.eye, 1., 0).is_none());
        shot.end = shot.eye + Vec3::NEG_Z * 25.0;
        shot.strike = Some(injury::Strike {
            region: injury::Region::Chest,
            damage: 50,
            remaining: 50,
            count: 1,
        });
        assert_eq!(
            impact_sound(&shot, shot.eye, 1., 0).unwrap().path,
            "body.ogg"
        );
    }

    #[test]
    fn an_armed_offline_40mm_round_is_seen_and_heard_and_a_dud_is_not() {
        let mut map = Range::layout();
        let mut blasts = vec![];
        let impact = vec3(0., 0., -30.);
        let round = |armed| sim::GrenadeBlast {
            muzzle: Vec3::ZERO,
            flight_seconds: 0.7,
            impact,
            armed,
            distance: 30.,
        };
        launch_offline(&mut map, round(false), &mut blasts);
        assert!(blasts.is_empty(), "a dud does not explode");
        launch_offline(&mut map, round(true), &mut blasts);
        assert_eq!(blasts, [impact], "#490");
    }

    #[test]
    fn every_surface_name_has_the_impact_sound_of_its_material() {
        // Every solid name, every converted collision-mesh material and the
        // door leaves, with the sound its look and its penetration class call
        // for (#221). A new name must be added here.
        let expected = |name: &str| {
            Some(match name {
                "metal" | "board" | "moving plate" | "rail" | "rail support" | "shutter" => {
                    "metal.ogg"
                }
                "stone" | "brick" | "wall" | "lintel" | "roof" | "facade" | "stucco"
                | "concrete" | "cobble" | "parapet" | "column" | "balcony" | "arch" | "floor"
                | "ceiling" | "partition" | "stair" | "platform" => "stone.ogg",
                "water" => "splash0.ogg",
                "glass" => "glass.ogg",
                // The Range backstop is drawn as planks.
                "wood" | "trunk" | "post" | "timber" | "beam" | "backstop" | "siding" | "gable"
                | "ridge" | "threshold" | "step" | "crawlspace" | "counter" | "door" => "wood.ogg",
                "asphalt" | "gravel" => "grit.ogg",
                "ground" | "bank" | "grass" | "lawn" | "dirt" => "dirt.ogg",
                _ => return None,
            })
        };
        let converted = ["dirt", "glass", "grass", "metal", "stone", "wood"];
        for &name in sim::maps::SOLID_NAMES
            .iter()
            .chain(&converted)
            .chain(&["door"])
        {
            let hit = Hit {
                surface: 0,
                name,
                material: sim::material::Material::named(name),
                // West of the Range's gravel.
                point: vec3(-12., 0., -10.),
                normal: Vec3::Y,
            };
            let want = expected(name).unwrap_or_else(|| panic!("no impact sound for '{name}'"));
            assert_eq!(surface_cue(&hit).0, want, "'{name}'");
        }
    }

    #[test]
    fn breathing_builds_with_the_sprint_and_fades_when_it_ends() {
        let dt = 1. / 60.;
        let run = |b: &mut Breath, sprinting, secs: f32| {
            let mut out = (b.gain, 0.);
            for _ in 0..(secs / dt).round() as usize {
                let before = b.gain;
                out = b.step(sprinting, dt);
                // No frame jumps: the loop never pops in or cuts off.
                assert!((out.0 - before).abs() <= 0.25 / 0.6 * dt + 1e-6);
            }
            out
        };

        // Standing still is silent.
        let mut b = Breath::default();
        assert_eq!(run(&mut b, false, 2.), (0., 0.9));

        // A short dash is faint and near normal pace; a long sprint is harder.
        let (short, short_pace) = run(&mut b, true, 1.);
        assert!(short > 0.05 && short < 0.15, "{short}");
        let (long, long_pace) = run(&mut b, true, 6.);
        assert!((long - 0.25).abs() < 1e-3, "{long}");
        assert!(long_pace > short_pace && (long_pace - 1.15).abs() < 1e-3);
        assert_eq!(run(&mut b, true, 10.).0, long, "it levels off");

        // Stopping (or jumping, or going down) fades it out over about 1.5 s.
        let (fading, _) = run(&mut b, false, 0.5);
        assert!(fading > 0.1 && fading < long, "{fading}");
        assert_eq!(run(&mut b, false, 1.1).0, 0.);

        // Effort lingers: sprinting again soon after starts harder than fresh.
        let mut fresh = Breath::default();
        let mut winded = b;
        assert!(run(&mut winded, true, 1.).1 > run(&mut fresh, true, 1.).1);
        // ...and is gone after a rest.
        run(&mut b, false, 4.);
        assert_eq!(b, Breath::default());
    }

    #[test]
    fn one_breathing_loop_is_spawned_and_its_clip_ships() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .add_systems(Startup, preload_audio);
        app.update();
        let world = app.world_mut();
        let mut loops = world.query_filtered::<&PlaybackSettings, With<BreathAudio>>();
        let settings: Vec<_> = loops.iter(world).collect();
        assert_eq!(settings.len(), 1, "a single breathing voice, never stacked");
        assert!(settings[0].paused);
        assert!(matches!(settings[0].mode, bevy::audio::PlaybackMode::Loop));
        let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/breath.ogg");
        assert!(clip.exists(), "{}", clip.display());
    }

    /// The breathing loop repeats every 2.34 s while sprinting, so a tone in
    /// it is heard as a recurring hum (#812). The recording's exhales ended
    /// in a voiced 132 Hz tail, 19 dB above the median of the spectrum.
    /// Breath is noise: nothing below 300 Hz may stand out from it.
    #[test]
    fn the_breathing_loop_has_no_low_hum() {
        use bevy::audio::Source;
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/breath.ogg");
        let clip = AudioSource {
            bytes: std::sync::Arc::from(std::fs::read(&file).unwrap()),
        };
        let decoder = clip.decoder();
        let (rate, channels) = (
            decoder.sample_rate().get() as f32,
            decoder.channels().get() as usize,
        );
        let raw: Vec<f32> = decoder.collect();
        let mono: Vec<f32> = raw
            .chunks(channels)
            .map(|frame| frame.iter().sum::<f32>() / channels as f32)
            .collect();
        let n = mono.len() as f32;
        let windowed: Vec<f32> = mono
            .iter()
            .enumerate()
            .map(|(i, x)| x * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1.)).cos()))
            .collect();
        // Goertzel power every 2 Hz from 60 Hz to 1.2 kHz.
        let power = |hz: f32| {
            let k = 2. * (std::f32::consts::TAU * hz / rate).cos();
            let (mut s1, mut s2) = (0f64, 0f64);
            for &x in &windowed {
                let s0 = x as f64 + k as f64 * s1 - s2;
                (s2, s1) = (s1, s0);
            }
            s1 * s1 + s2 * s2 - k as f64 * s1 * s2
        };
        let spectrum: Vec<(f32, f64)> = (30..600)
            .map(|i| i as f32 * 2.)
            .map(|hz| (hz, power(hz)))
            .collect();
        let mut sorted: Vec<f64> = spectrum.iter().map(|s| s.1).collect();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let (hz, loudest) = spectrum
            .iter()
            .filter(|s| s.0 < 300.)
            .copied()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let db = 10. * (loudest / median).log10();
        assert!(db < 6., "a {hz} Hz tone stands {db:.1} dB above the breath");
    }

    #[test]
    fn each_sniper_rifle_has_its_own_report_and_only_the_m24_works_a_bolt() {
        use RifleVariant::*;
        for level in [Level::Range, Level::Embassy] {
            let service = rifle_report(Service, level);
            let m24 = rifle_report(SniperBolt, level);
            let m82 = rifle_report(SniperHeavy, level);
            assert!(service != m24 && service != m82 && m24 != m82);
            assert_ne!(rifle_report(Carbine, level), service);
            assert_ne!(rifle_report(Marksman, level), service);
            assert!(![service, m24, m82].contains(&rifle_report(Suppressed, level)));
            assert!(![service, m24, m82].contains(&rifle_report(Pistol, level)));
        }
        // The suppressor softens the shot, more so the farther off it is.
        let heard = |rifle, away| Sound::report(rifle, Level::Range, 0., away, 1.).volume;
        assert_eq!(heard(Suppressed, 0.), heard(Carbine, 0.) * 0.85);
        assert!(heard(Suppressed, 20.) < heard(Carbine, 20.) * 0.6);
        assert!(heard(Suppressed, 150.) < heard(Carbine, 150.) * 0.4);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .add_systems(Startup, preload_audio);
        app.update();
        let audio = app.world().resource::<RangeAudio>();
        for rifle in [Service, SniperBolt, SniperHeavy, Suppressed, Pistol] {
            let path = rifle_report(rifle, Level::Range);
            assert!(audio.0.contains_key(path), "{path} is preloaded");
            let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets")
                .join(path);
            assert!(clip.exists(), "{}", clip.display());
        }

        // The M24's bolt goes back and home before it can fire again.
        let cooldown = SniperBolt.specs().cooldown;
        let strokes: Vec<_> = bolt_cycle(SniperBolt, 10., 0., None).collect();
        assert_eq!(strokes.len(), 2);
        assert!(strokes[0].at > 10. && strokes[0].at < strokes[1].at);
        assert!(strokes[1].at < 10. + cooldown);
        assert!(strokes.iter().all(|s| s.path == "reload-bolt.ogg"));
        // A distant shooter's bolt is placed on them and arrives later.
        let eye = Vec3::new(20., 1.6, 0.);
        let far: Vec<_> = bolt_cycle(SniperBolt, 10., 20., Some(eye)).collect();
        assert!(far.iter().all(|s| s.source == Some(eye)));
        assert!(far[0].at > strokes[0].at && far[0].volume < strokes[0].volume);
        assert_eq!(
            bolt_cycle(SniperBolt, 10., BOLT_HEARD + 1., Some(eye)).count(),
            0
        );
        // The M82A1 and service rifle cycle themselves.
        assert_eq!(bolt_cycle(SniperHeavy, 10., 0., None).count(), 0);
        assert_eq!(bolt_cycle(Service, 10., 0., None).count(), 0);
    }

    #[test]
    fn one_sniper_round_is_heard_once_with_only_a_quiet_echo() {
        use RifleVariant::*;
        use bevy::audio::{Decodable, Source};
        // Your own round and a nearby soldier's each queue one report.
        let eye = Vec3::new(4., 1.6, 0.);
        for rifle in [SniperBolt, SniperHeavy] {
            for heard in [None, Some((eye, 4.))] {
                let sounds: Vec<_> = shot_sounds(rifle, Level::Range, 10., heard, 1.).collect();
                let reports: Vec<_> = sounds
                    .iter()
                    .filter(|s| s.path == rifle_report(rifle, Level::Range))
                    .collect();
                assert_eq!(reports.len(), 1, "{rifle:?} {heard:?}");
                let mut others = sounds.iter().filter(|s| s.path != reports[0].path);
                assert!(others.all(|s| s.path == "reload-bolt.ogg" && s.volume < 0.5));
            }
        }
        // Two deliberate rounds stay two distinct reports.
        let cooldown = SniperBolt.specs().cooldown;
        let twice: Vec<_> = [10., 10. + cooldown]
            .into_iter()
            .flat_map(|now| shot_sounds(SniperBolt, Level::Range, now, None, 1.))
            .filter(|s| s.path == "shot-m24.ogg")
            .collect();
        assert_eq!(twice.len(), 2);
        assert!(twice[1].at - twice[0].at >= cooldown);

        // In the clip, once the report's loudness (RMS over 50 ms) falls 12
        // dB below its peak, no echo climbs back that close: a louder repeat
        // sounds like another round. The old clips came back to -8 and -6 dB.
        for path in ["shot-m24.ogg", "shot-m82.ogg"] {
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets")
                .join(path);
            let clip = AudioSource {
                bytes: std::sync::Arc::from(std::fs::read(&file).unwrap()),
            };
            let decoder = clip.decoder();
            let window =
                decoder.sample_rate().get() as usize * decoder.channels().get() as usize / 20;
            let samples: Vec<f32> = decoder.collect();
            let levels: Vec<f32> = samples
                .chunks(window)
                .map(|w| (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt())
                .collect();
            let peak = levels.iter().copied().fold(0., f32::max);
            let quiet = peak / 4.;
            let loudest = levels.iter().rposition(|&l| l == peak).unwrap();
            // The report is over once it falls 10 dB; echoes must stay 12 dB down.
            let over = peak / 10f32.sqrt();
            let after = loudest + levels[loudest..].iter().position(|&l| l < over).unwrap();
            let echo = levels[after + 1..].iter().copied().fold(0., f32::max);
            println!(
                "{path}: report ends at {} ms, loudest echo {:.1} dB",
                after * 50,
                20. * (echo / peak).log10()
            );
            assert!(
                echo < quiet,
                "{path}: an echo at {:.1} dB",
                20. * (echo / peak).log10()
            );
        }
    }

    #[test]
    fn the_rifle_stays_drawn_under_the_launcher_and_goes_away_for_grenades() {
        assert!(rifle_in_hand(WeaponSlot::Rifle));
        assert!(
            rifle_in_hand(WeaponSlot::Launcher),
            "the 40mm hangs under the rifle"
        );
        assert!(!rifle_in_hand(WeaponSlot::Frag));
        assert!(!rifle_in_hand(WeaponSlot::Smoke));
    }

    #[test]
    fn hitmarker_cues_tell_body_head_and_kill_apart_and_never_stack() {
        let strike = |region, damage, remaining| injury::Strike {
            region,
            damage,
            remaining,
            count: 1,
        };
        use injury::Region::{Chest, Head, Thigh};
        assert_eq!(HitKind::of(strike(Chest, 35, 65)), Some(HitKind::Body));
        assert_eq!(HitKind::of(strike(Thigh, 20, 80)), Some(HitKind::Body));
        assert_eq!(HitKind::of(strike(Head, 60, 40)), Some(HitKind::Head));
        assert_eq!(HitKind::of(strike(Chest, 50, 0)), Some(HitKind::Kill));
        assert_eq!(HitKind::of(strike(Head, 100, 0)), Some(HitKind::Kill));
        // Spawn protection: the round lands but does no harm, so no cue.
        assert_eq!(HitKind::of(strike(Chest, 0, 100)), None);

        // Each kind sounds different; all play at once, in 2D, at a bounded level.
        let mut marker = Hitmarker::default();
        let body = marker.cue(HitKind::Body, 1.).unwrap();
        let head = Hitmarker::default().cue(HitKind::Head, 1.).unwrap();
        let mut fatal = Controls::default();
        fatal.queue_hit(HitKind::Kill, 1.);
        fatal.queue_hit(HitKind::Kill, 1.01);
        assert_eq!(fatal.sounds.len(), 1);
        let kill = &fatal.sounds[0];
        assert!(Hitmarker::replaces_world_hit(Some(HitKind::Kill)));
        assert!((1.40..1.43).contains(&(kill.volume / body.volume)));
        assert_eq!((body.path, kill.path), ("hit-body.ogg", "hit-body.ogg"));
        assert!(head.speed > body.speed);
        for cue in [&body, &head, kill] {
            assert!(cue.source.is_none(), "hitmarkers are not positional");
            assert_eq!(cue.at, 1.);
            assert!(cue.volume > 0.3 && cue.volume <= 0.73);
        }

        // Hits closer than the gap play once unless they outrank the last cue;
        // automatic fire (about 86 ms between rounds) still ticks every hit.
        assert!(marker.cue(HitKind::Body, 1.01).is_none());
        assert!(marker.cue(HitKind::Head, 1.02).is_some());
        assert!(marker.cue(HitKind::Kill, 1.03).is_some());
        assert!(marker.cue(HitKind::Body, 1.04).is_none());
        let mut auto = Hitmarker::default();
        let ticks = (0..10)
            .filter(|&i| auto.cue(HitKind::Body, 2. + i as f32 * 0.086).is_some())
            .count();
        assert_eq!(ticks, 10);

        // The cues ship as short clips, so back-to-back ticks never overlap long.
        let mut burst = Hitmarker::default();
        for (i, expected) in [
            "hit-body.ogg",
            "hit-body-2.ogg",
            "hit-body-3.ogg",
            "hit-body.ogg",
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                burst.cue(HitKind::Body, i as f32 * 0.086).unwrap().path,
                expected
            );
        }
        for clip in [
            "hit-body.ogg",
            "hit-body-2.ogg",
            "hit-body-3.ogg",
            "hit.ogg",
        ] {
            let path = format!("{}/../../assets/{clip}", env!("CARGO_MANIFEST_DIR"));
            let len = std::fs::metadata(&path)
                .expect("hitmarker clip is shipped")
                .len();
            assert!((1_000..20_000).contains(&len), "{clip}: {len} bytes");
        }
    }

    #[test]
    fn a_short_tracer_still_shows_for_a_few_ticks() {
        let tracer = Tracer::new((1, 1), Vec3::ZERO, Vec3::NEG_Z * 5., 0., 850.).unwrap();
        let shown = (0..8)
            .filter(|&tick| tracer.span(tick as f32 * net::DT).is_some())
            .count();
        assert_eq!(shown, 3, "about TRACER_MIN_LIFE at 64 Hz");
    }

    #[test]
    fn each_shot_draws_one_tracer_however_its_confirmation_arrives() {
        let mut shot = Range::layout().shoot(vec3(0., 1.6, 0.), Quat::IDENTITY, sim::MUZZLE);
        shot.tracer = true;
        let confirmed = Shot {
            end: vec3(0.3, 1.2, -8.),
            ..shot
        };
        let mut c = Controls::default();
        // Fired locally, then the server's fired and landed events: one
        // tracer, starting when fired and ending at the confirmed impact.
        c.fire_tracer((7, 1), shot, default());
        assert_eq!(c.tracers.len(), 1);
        let predicted_end = c.tracers[0].end;
        assert_eq!(Some(predicted_end), shot.hit.map(|h| h.point));
        c.fire_tracer((7, 1), shot, default());
        c.land_tracer((7, 1), confirmed, default());
        c.land_tracer((7, 1), confirmed, default());
        assert_eq!(c.tracers.len(), 1);
        assert_eq!(c.tracers[0].end, confirmed.end);
        assert_eq!(c.tracers[0].start, shot.muzzle);
        // A late confirmation after the tracer finished adds nothing.
        c.tracers.clear();
        c.land_tracer((7, 1), confirmed, default());
        assert!(c.tracers.is_empty());
        // A rejected shot never confirms; its tracer just runs out.
        // A landing whose firing was never seen still shows its tracer once.
        c.land_tracer((8, 4), confirmed, default());
        c.land_tracer((8, 4), confirmed, default());
        assert_eq!(c.tracers.len(), 1);
        assert_eq!(c.tracers[0].end, confirmed.end);
        // Rounds without a tracer draw none, even if the confirmation has one.
        c.fire_tracer(
            (7, 2),
            Shot {
                tracer: false,
                ..shot
            },
            default(),
        );
        c.land_tracer((7, 2), confirmed, default());
        assert_eq!(c.tracers.len(), 1);
    }

    #[test]
    fn near_miss_bullet_triggers_zing_only_for_close_incoming_misses() {
        let listener = vec3(0., 1.6, 0.);
        // Shot passing 0.8 m past the listener's head from 20 m away triggers a zing.
        let close_miss = Shot {
            tracer: false,
            eye: vec3(0.8, 1.6, -20.),
            aim: Vec3::Z,
            muzzle: vec3(0.8, 1.6, -20.),
            end: vec3(0.8, 1.6, 10.),
            entry: None,
            hit: None,
            strike: None,
        };
        let zing = near_miss_zing_sound(&close_miss, listener, 2.0, 0).expect("close miss zings");
        assert_eq!(zing.path, "zing.ogg");
        assert!(zing.volume > 0.15 && zing.volume < 0.5);

        // Shot passing 5 m away does not zing.
        let far_miss = Shot {
            muzzle: vec3(5.0, 1.6, -20.),
            end: vec3(5.0, 1.6, 10.),
            ..close_miss
        };
        assert!(near_miss_zing_sound(&far_miss, listener, 2.0, 0).is_none());

        // Shot fired away from the listener does not zing.
        let away = Shot {
            muzzle: vec3(0.5, 1.6, -4.),
            end: vec3(0.5, 1.6, -30.),
            ..close_miss
        };
        assert!(near_miss_zing_sound(&away, listener, 2.0, 0).is_none());
    }

    #[test]
    fn stance_steps_stop_at_each_end() {
        use super::Stance::*;
        let mut stance = Standing;
        for (down, expected) in [
            (true, Crouched),
            (true, Prone),
            (true, Prone),
            (false, Crouched),
            (false, Standing),
            (false, Standing),
        ] {
            stance = stance.step(down);
            assert_eq!(stance, expected);
        }
    }

    #[test]
    fn delayed_plate_mark_tracks_the_original_contact() {
        let mut map = Range::layout();
        let original = map.move_plate(0.5);
        let hit = map
            .ray(original + vec3(0.18, 0., 1.), Vec3::NEG_Z, 2.)
            .unwrap();
        let now = map.move_plate(1.7);
        let mark = Impact::new(hit, original.x, 1.7);
        assert!(mark.position(&map).distance(now + vec3(0.18, 0., 0.05)) < 0.001);
        assert!((hit.point.x - original.x - 0.18).abs() < 0.001);
    }
}

#[test]
fn remote_footfalls_use_motion_and_reset_on_death() {
    let mut map = Range::default();
    map.block("ground", vec3(0., -0.5, 0.), vec3(90., 1., 90.), 0);
    let mut c = Controls::default();
    let mut o = net::Pose {
        id: 2,
        feet: Vec3::X * 3.,
        height: 1.75,
        hp: 100,
        speed: Vec3::X * 3.8,
        lean: 0.,
        yaw: 0.,
        pitch: 0.,
        stride: 0.,
        jumped: false,
        shuffle: false,
        reload: 0.,
        ammo: 0,
        recoil: 0.,
        aiming: false,
        glasses: false,
        torch: false,
        rocket: false,
        limp: crate::injury::Limp::None,
        action: Default::default(),
        pistol: false,
    };
    let eye = Vec3::Y * 1.6;
    for x in [3., 3., 3.8, 4.7, 4.7, 15.] {
        o.feet.x = x;
        remote_steps(&mut c, &[o], &map, eye);
    }
    assert_eq!(c.sounds.len(), 1);
    assert_eq!(c.sounds[0].source, Some(Vec3::X * 4.7));
    c.sounds.clear();
    o.feet = Vec3::X * 4.;
    remote_steps(&mut c, &[o], &map, eye);
    o.reload = 1.5;
    remote_steps(&mut c, &[o], &map, eye);
    assert!(c.sounds.is_empty());
    o.reload = 1.21;
    for _ in 0..3 {
        remote_steps(&mut c, &[o], &map, eye);
    }
    o.height = 0.7;
    remote_steps(&mut c, &[o], &map, eye);
    o.feet.x += 0.6;
    remote_steps(&mut c, &[o], &map, eye);
    assert_eq!(
        c.sounds.iter().map(|s| s.path).collect::<Vec<_>>(),
        ["reload-out.ogg", "crouch.ogg", "prone.ogg", "crawl-0.ogg"]
    );
    assert!(c.sounds.iter().all(|s| s.source.is_some()));
    o.hp = 0;
    remote_steps(&mut c, &[o], &map, eye);
    assert!(c.walkers.is_empty() && c.movement_audio.is_empty());
    c.sounds.clear();
    o.hp = 100;
    o.rocket = true;
    o.speed = Vec3::ZERO;
    for left in [0., 4., 3.9, 2.8, 1., 0.5, 0.] {
        o.reload = left;
        o.ammo = u8::from(left == 0.);
        nearby_actions(&mut c, &[o], eye);
    }
    assert_eq!(
        c.sounds.iter().map(|s| s.path).collect::<Vec<_>>(),
        [
            "rocket-latch.ogg",
            "rocket-load.ogg",
            "rocket-lock.ogg",
            "rocket-latch.ogg"
        ]
    );
}

#[test]
fn a_shuffling_opponent_is_quieter_and_heard_only_close_by() {
    let mut map = Range::default();
    map.block("ground", vec3(0., -0.5, 0.), vec3(90., 1., 90.), 0);
    // One footfall from a soldier walking past at `z` metres, as heard at the origin.
    let step = |shuffle: bool, z: f32| {
        let mut c = Controls::default();
        let mut o = net::Pose {
            id: 2,
            feet: vec3(-1., 0., z),
            height: 1.75,
            hp: 100,
            speed: Vec3::X * 1.5,
            lean: 0.,
            yaw: 0.,
            pitch: 0.,
            stride: 0.,
            jumped: false,
            shuffle,
            reload: 0.,
            ammo: 0,
            recoil: 0.,
            aiming: false,
            glasses: false,
            torch: false,
            rocket: false,
            limp: crate::injury::Limp::None,
            action: Default::default(),
            pistol: false,
        };
        for x in [-1., -0.2, 0.7] {
            o.feet.x = x;
            remote_steps(&mut c, &[o], &map, Vec3::Y * 1.6);
        }
        c.sounds.first().map(|s| s.volume)
    };
    let walk = step(false, 1.).unwrap();
    let shuffle = step(true, 1.).unwrap();
    assert!(shuffle < walk * 0.1, "walk {walk} shuffle {shuffle}");
    // Through a wall or round a corner at 5 m a walk carries; a shuffle does not.
    assert!(step(false, 5.).is_some());
    assert_eq!(step(true, 5.), None);
}

#[test]
fn remote_hops_play_one_takeoff_and_one_landing() {
    let mut map = Range::default();
    map.block("ground", vec3(0., -0.5, 0.), vec3(90., 1., 90.), 0);
    let mut c = Controls::default();
    let mut o = net::Pose {
        id: 2,
        // Grass, off the gravel paths.
        feet: vec3(6., 0., 8.),
        height: 1.75,
        hp: 100,
        speed: Vec3::ZERO,
        lean: 0.,
        yaw: 0.,
        pitch: 0.,
        stride: 0.,
        jumped: false,
        shuffle: false,
        reload: 0.,
        ammo: 0,
        recoil: 0.,
        aiming: false,
        glasses: false,
        torch: false,
        rocket: false,
        limp: crate::injury::Limp::None,
        action: Default::default(),
        pistol: false,
    };
    let eye = Vec3::Y * 1.6;
    remote_steps(&mut c, &[o], &map, eye);
    assert!(c.sounds.is_empty());
    // A jump in place: takeoff, a held airborne pose, then the landing.
    for (jumped, y) in [(true, 0.2), (true, 0.5), (false, 0.)] {
        o.jumped = jumped;
        o.feet.y = y;
        remote_steps(&mut c, &[o], &map, eye);
    }
    let (takeoff, landing) = c.sounds.split_at(1);
    assert_eq!(takeoff.len(), 1);
    // Both feet plus the surface thud, all placed at the opponent.
    assert_eq!(landing.len(), 3);
    assert!(c.sounds.iter().all(|s| s.source.is_some()));
    assert!(landing.iter().any(|s| s.path == "dirt.ogg"));
    // Opponents beyond earshot stay silent.
    c.sounds.clear();
    o.feet.x = 40.;
    for jumped in [true, false] {
        o.jumped = jumped;
        remote_steps(&mut c, &[o], &map, eye);
    }
    assert!(c.sounds.is_empty());
}

#[test]
fn separate_rocket_and_blast_frames_play_one_report_in_either_order() {
    let map = Range::default();
    let at = Vec3::X * 50.;
    let rocket = net::GrenadeCue::RocketHit {
        owner: 7,
        at,
        armed: true,
    };
    for rocket_first in [true, false] {
        let mut c = Controls::default();
        for is_rocket in [rocket_first, !rocket_first] {
            if is_rocket {
                grenade_audio::play(&mut c, &map, Vec3::ZERO, rocket);
            } else {
                queue_blast(&mut c, &map, at, Vec3::ZERO);
            }
            c.rocket_cues.clear();
            c.elapsed += 0.04;
        }
        assert_eq!(c.sounds.len(), 1);
        assert_eq!(c.sounds[0].path, "rocket-impact.ogg");
        queue_blast(&mut c, &map, at, Vec3::ZERO);
        assert_eq!(c.sounds.len(), 2);
    }
}
