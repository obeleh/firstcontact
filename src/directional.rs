//! Stereo cues for short positional sounds. The game thread publishes each
//! lane's azimuth, level and muffling. The audio thread owns all filter and
//! delay history.
//!
//! Walls between the listener and a sound muffle it (#176). [`route`] traces
//! the direct line and, when that is blocked, short detours round an edge or
//! through a doorway. A blocked sound plays in two lanes from one history:
//! the sharper part arrives from the last opening on its way, and a quieter,
//! darker part comes straight through the wall from the source itself. With
//! no opening left only the muffled part remains. Live voices are re-routed
//! a few at a time, so a door that shuts fades the opening lane out.
use bevy::{
    audio::{Decodable, Source},
    platform::collections::HashMap,
    prelude::*,
};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use std::time::Duration;

#[derive(Asset, TypePath)]
pub struct Voice {
    /// Repeat dry audio before panning. PlaybackSettings::LOOP caches the
    /// rendered stereo, freezing the first pass's listener movements.
    pub(super) looped: bool,
    pub(super) damp_metal: bool,
    pub(super) masonry_distance: f32,
    clip: AudioSource,
    mix: Arc<Mix>,
}

/// Occlusion of a sound that reaches the listener only by bending round an
/// edge or through an opening.
pub const BENT: f32 = 0.5;
/// Share of the level an occluded sound keeps when fully blocked. A blocked
/// sound keeps this through the wall even when an opening also lets it by.
const BLOCKED_GAIN: f32 = 0.4;
/// Detour points sit this far from the listener or the source...
const DETOUR_REACH: [f32; 3] = [1.5, 3., 5.];
/// ...in this many directions round each.
const DETOUR_TURNS: usize = 12;
/// How long a lane takes to settle on a new level or muffling, in seconds,
/// so a door that swings or a corner the listener rounds never clicks.
const BLEND_SECS: f32 = 0.06;
/// A live routed voice looks for its path again at most this often...
const REROUTE_SECS: f32 = 0.1;
/// ...and no more than this many voices do so in one frame.
const REROUTES_PER_FRAME: usize = 4;
/// Detours are cached per pair of cells this many metres wide.
const ROUTE_CELL: f32 = 0.5;
/// The cache starts over once it holds this many pairs.
const ROUTE_CACHE: usize = 512;

/// How a sound reaches the listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    /// Whether solid geometry stands on the straight line.
    pub blocked: bool,
    /// Where a blocked sound bends towards the listener: the last opening on
    /// the shortest clear detour, if there is one.
    pub opening: Option<Vec3>,
}

impl Route {
    pub const CLEAR: Self = Self {
        blocked: false,
        opening: None,
    };

    /// Bearing, level and muffling of the arriving and the through-wall lane.
    fn lanes(&self, source: Vec3, eye: Vec3, yaw: f32) -> [[f32; 3]; 2] {
        let arrival = self.opening.unwrap_or(source);
        let open = match (self.blocked, self.opening) {
            (false, _) => [1., 0.],
            (true, Some(_)) => [1. - (1. - BLOCKED_GAIN) * BENT, BENT],
            (true, None) => [0., 1.],
        };
        let wall = if self.blocked { BLOCKED_GAIN } else { 0. };
        [
            [bearing(arrival, eye, yaw), open[0], open[1]],
            [bearing(source, eye, yaw), wall, 1.],
        ]
    }
}

/// Footsteps and impacts sit on a surface; listen just above it.
fn lift(source: Vec3) -> Vec3 {
    source + Vec3::Y * 0.3
}

/// Whether nothing solid stands on the line from `a` to `b`. The last
/// stretch is left out, so a bullet's impact on a face still counts as
/// heard from that face's side.
fn clear(map: &crate::sim::Range, a: Vec3, b: Vec3) -> bool {
    let (dir, length) = (b - a).normalize_and_length();
    length < 0.3 || map.ray(a, dir, length - 0.25).is_none()
}

/// The last opening on the shortest short detour from `eye` to a lifted
/// `source`, round an edge or through a doorway. Tries the same few dozen
/// points round each end, nearest path first, so the work per sound stays
/// bounded and the first clear one is the best.
fn detour(map: &crate::sim::Range, eye: Vec3, source: Vec3) -> Option<Vec3> {
    let mut corners = Vec::with_capacity(DETOUR_REACH.len() * DETOUR_TURNS * 2);
    for reach in DETOUR_REACH {
        for turn in 0..DETOUR_TURNS {
            let angle = turn as f32 / DETOUR_TURNS as f32 * std::f32::consts::TAU;
            let step = Vec3::new(angle.cos(), 0., angle.sin()) * reach;
            for corner in [eye + step, source + step] {
                corners.push((eye.distance(corner) + corner.distance(source), corner));
            }
        }
    }
    corners.sort_by(|a, b| a.0.total_cmp(&b.0));
    corners
        .into_iter()
        .map(|(_, corner)| corner)
        .find(|&corner| clear(map, eye, corner) && clear(map, corner, source))
}

/// How a sound at `source` reaches the listener at `eye`. See [`Route`].
pub fn route(map: &crate::sim::Range, eye: Vec3, source: Vec3) -> Route {
    let source = lift(source);
    if clear(map, eye, source) {
        return Route::CLEAR;
    }
    Route {
        blocked: true,
        opening: detour(map, eye, source),
    }
}

/// Detours found recently, so rapid fire from one spot and live voices
/// re-routing every few frames do not search again. The straight line is
/// always traced afresh, so a clear sound is never held back by the cache.
/// A door leaf that moves, a pane that breaks or a different map starts it
/// over.
#[derive(Resource, Default)]
pub struct Routes {
    /// Door leaves and glass panes as the cached detours found them.
    openings: Vec<u8>,
    solids: usize,
    detours: HashMap<(IVec3, IVec3), Option<Vec3>>,
    searches: usize,
}

impl Routes {
    fn sync(&mut self, map: &crate::sim::Range) {
        let mut openings = map.door_states();
        openings.extend(map.pane_states());
        if self.solids != map.0.len() || self.openings != openings {
            self.detours.clear();
            self.openings = openings;
            self.solids = map.0.len();
        }
    }

    /// [`route`], reusing a detour found from the same cells.
    pub fn get(&mut self, map: &crate::sim::Range, eye: Vec3, source: Vec3) -> Route {
        let lifted = lift(source);
        if clear(map, eye, lifted) {
            return Route::CLEAR;
        }
        self.sync(map);
        let cell = |p: Vec3| (p / ROUTE_CELL).floor().as_ivec3();
        let key = (cell(eye), cell(lifted));
        let opening = match self.detours.get(&key) {
            Some(&opening) => opening,
            None => {
                if self.detours.len() >= ROUTE_CACHE {
                    self.detours.clear();
                }
                self.searches += 1;
                let opening = detour(map, eye, lifted);
                self.detours.insert(key, opening);
                opening
            }
        };
        Route {
            blocked: true,
            opening,
        }
    }
}

/// One lane's bearing, level and muffling, published by the game thread.
#[derive(Default)]
struct Lane([AtomicU32; 3]);

impl Lane {
    fn store(&self, values: [f32; 3]) {
        for (slot, v) in self.0.iter().zip(values) {
            slot.store(v.to_bits(), Ordering::Relaxed);
        }
    }

    fn load(&self) -> [f32; 3] {
        self.0
            .each_ref()
            .map(|v| f32::from_bits(v.load(Ordering::Relaxed)))
    }
}

/// The arriving lane and the through-wall lane of one voice.
#[derive(Default)]
struct Mix([Lane; 2]);

#[derive(Component)]
pub struct Emitter {
    pub(super) source: Vec3,
    mix: Arc<Mix>,
    /// None for a voice that always plays straight from its source.
    route: Option<Route>,
    /// Seconds since the route was last looked for.
    age: f32,
}

fn bearing(source: Vec3, eye: Vec3, yaw: f32) -> f32 {
    let delta = Quat::from_rotation_y(-yaw) * (source - eye);
    if delta.xz().length_squared() < 0.0001 {
        0.
    } else {
        delta.x.atan2(-delta.z)
    }
}

impl Voice {
    /// A positional sound at `source` played straight from it and muffled
    /// by `occlusion`: 0 clear, [`BENT`] round an edge, 1 shut out.
    pub fn new(
        clip: AudioSource,
        source: Vec3,
        p: &crate::sim::Player,
        occlusion: f32,
    ) -> (Self, Emitter) {
        let occlusion = occlusion.clamp(0., 1.);
        let mix = Mix::default();
        mix.0[0].store([
            bearing(source, p.eye(), p.yaw),
            1. - (1. - BLOCKED_GAIN) * occlusion,
            occlusion,
        ]);
        Self::with(clip, source, mix, None)
    }

    /// A positional sound at `source` heard along `route` (see [`Routes`]),
    /// which follows doors and the listener while it plays.
    pub fn routed(
        clip: AudioSource,
        source: Vec3,
        p: &crate::sim::Player,
        route: Route,
    ) -> (Self, Emitter) {
        let mix = Mix::default();
        let lanes = route.lanes(source, p.eye(), p.yaw);
        for (lane, values) in mix.0.iter().zip(lanes) {
            lane.store(values);
        }
        Self::with(clip, source, mix, Some(route))
    }

    fn with(clip: AudioSource, source: Vec3, mix: Mix, route: Option<Route>) -> (Self, Emitter) {
        let mix = Arc::new(mix);
        (
            Self {
                clip,
                looped: false,
                damp_metal: false,
                masonry_distance: 0.,
                mix: mix.clone(),
            },
            Emitter {
                source,
                mix,
                route,
                age: 0.,
            },
        )
    }
}

/// Turns every voice with the listener and re-routes a few routed ones,
/// stalest first, so doors and corners change what is heard while it plays.
pub fn update(
    p: Res<crate::sim::Player>,
    c: Res<super::Controls>,
    map: Res<crate::sim::Range>,
    time: Res<Time>,
    mut routes: ResMut<Routes>,
    mut voices: Query<&mut Emitter>,
) {
    let listener = c.listener.as_ref().unwrap_or(&p);
    let (eye, yaw) = (listener.eye(), listener.yaw);
    let mut due: Vec<f32> = voices
        .iter_mut()
        .filter_map(|mut e| {
            e.age += time.delta_secs();
            (e.route.is_some() && e.age >= REROUTE_SECS).then_some(e.age)
        })
        .collect();
    due.sort_by(|a, b| b.total_cmp(a));
    let oldest = due
        .get(REROUTES_PER_FRAME - 1)
        .copied()
        .unwrap_or(REROUTE_SECS);
    let mut budget = REROUTES_PER_FRAME;
    for mut e in &mut voices {
        let Some(mut route) = e.route else {
            e.mix.0[0].0[0].store(bearing(e.source, eye, yaw).to_bits(), Ordering::Relaxed);
            continue;
        };
        if budget > 0 && e.age >= oldest.max(REROUTE_SECS) {
            budget -= 1;
            route = routes.get(&map, eye, e.source);
            e.route = Some(route);
            e.age = 0.;
        }
        for (lane, values) in e.mix.0.iter().zip(route.lanes(e.source, eye, yaw)) {
            lane.store(values);
        }
    }
}

// Keep the initial crack, then let the low knock outlast the bright
// overtones. Times are in clip seconds, before the slower playback rate.
struct Steel {
    hold: u32,
    gain: f32,
    decay: f32,
    low: f32,
    alpha: f32,
    bright: f32,
    fade: f32,
}

impl Steel {
    fn new(rate: u32) -> Self {
        let hz = rate as f32;
        Self {
            // The rifle report peaks after the crack. Keep the knock audible
            // through that peak (~95 ms at the usual 0.57 playback speed).
            hold: rate * 54 / 1000,
            gain: 1.,
            decay: (-1. / (0.023 * hz)).exp(),
            low: 0.,
            alpha: 1. - (-std::f32::consts::TAU * 540. / hz).exp(),
            bright: 1.,
            fade: (-1. / (0.004 * hz)).exp(),
        }
    }

    fn filter(&mut self, sample: f32) -> f32 {
        self.low += (sample - self.low) * self.alpha;
        let knock = (3.9 * self.low + 0.55 * sample).tanh();
        let output = self.gain * knock.lerp(sample, self.bright);
        self.bright *= self.fade;
        if self.hold > 0 {
            self.hold -= 1;
        } else {
            self.gain *= self.decay;
        }
        output
    }
}

/// One lane's ear filters and the levels it glides between.
struct Path {
    filtered: [f32; 2],
    side: f32,
    rear: f32,
    gain: f32,
    damp: f32,
}

impl Path {
    fn new([angle, gain, damp]: [f32; 3]) -> Self {
        Self {
            filtered: [0.; 2],
            side: angle.sin(),
            rear: (-angle.cos()).max(0.),
            gain,
            damp,
        }
    }
}

pub struct Stereo {
    steel: Option<Steel>,
    air: f32,
    input: Box<dyn Source + Send + Sync>,
    mix: Arc<Mix>,
    history: Vec<f32>,
    cursor: usize,
    paths: [Path; 2],
    /// Per-sample step towards a lane's new level and muffling.
    blend: f32,
    right: Option<f32>,
}
impl Decodable for Voice {
    type Decoder = Stereo;
    fn decoder(&self) -> Stereo {
        let input = self.clip.decoder();
        let rate = input.sample_rate().get() as f32;
        let size = (rate * 0.00065).ceil() as usize + 2;
        Stereo {
            // Reuse the ear filters for air absorption. Clear within 8 m,
            // roughly 1 kHz cutoff straight ahead at 100 m.
            air: ((self.masonry_distance - 8.) / 92.).clamp(0., 1.) * rate / 6900.,
            steel: self
                .damp_metal
                .then(|| Steel::new(input.sample_rate().get())),
            paths: self.mix.0.each_ref().map(|lane| Path::new(lane.load())),
            mix: self.mix.clone(),
            input: if self.looped {
                Box::new(input.repeat_infinite())
            } else {
                Box::new(input)
            },
            history: vec![0.; size],
            cursor: 0,
            blend: 1. - (-1. / (BLEND_SECS * rate)).exp(),
            right: None,
        }
    }
}
impl Iterator for Stereo {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.right.take() {
            return Some(r);
        }
        let channels = self.input.channels().get();
        let mut sample = 0.;
        for _ in 0..channels {
            sample += self.input.next()?;
        }
        sample /= channels as f32;
        if let Some(steel) = &mut self.steel {
            sample = steel.filter(sample);
        }
        self.history[self.cursor] = sample;
        let rate = self.input.sample_rate().get() as f32;
        let n = self.history.len();
        let mut pair = [0.; 2];
        for (lane, path) in self.mix.0.iter().zip(&mut self.paths) {
            let [angle, gain, damp] = lane.load();
            path.gain += (gain - path.gain) * self.blend;
            path.damp += (damp - path.damp) * self.blend;
            path.side += (angle.sin() - path.side) * 0.004;
            path.rear += ((-angle.cos()).max(0.) - path.rear) * 0.004;
            if path.gain < 1e-4 && gain == 0. {
                // A silent lane costs little and starts again from quiet.
                path.filtered = [0.; 2];
                continue;
            }
            for (ear, out) in pair.iter_mut().enumerate() {
                // The far ear hears a delayed, attenuated, darker transient.
                let pan = if ear == 0 { -path.side } else { path.side };
                let far = (-pan).max(0.);
                let delay = far * 0.00065 * rate;
                let a = (self.cursor + n - delay as usize) % n;
                let x = self.history[a].lerp(self.history[(a + n - 1) % n], delay.fract());
                // Walls take the top off both ears alike, which keeps the pan.
                let alpha = 1. / (1. + self.air + far * 1.6 + path.rear * 2.7 + path.damp * 6.);
                path.filtered[ear] += (x - path.filtered[ear]) * alpha;
                *out += path.filtered[ear] * (0.5 + 0.46 * pan).sqrt() * path.gain;
            }
        }
        self.cursor = (self.cursor + 1) % n;
        self.right = Some(pair[1]);
        Some(pair[0])
    }
}
impl Source for Stereo {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> std::num::NonZero<u16> {
        std::num::NonZero::<u16>::new(2).unwrap()
    }
    fn sample_rate(&self) -> std::num::NonZero<u32> {
        self.input.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }
}

#[test]
fn steel_keeps_the_crack_and_damps_the_ring() {
    let clip = AudioSource {
        bytes: Arc::from(&include_bytes!("../assets/metal.ogg")[..]),
    };
    let p = crate::sim::Player::default();
    let (mut voice, _) = Voice::new(clip, p.eye() + Vec3::NEG_Z, &p, 0.);
    let original = voice.decoder();
    voice.damp_metal = true;
    let damped = voice.decoder();
    let rate = original.sample_rate().get() as usize * 2;
    let mut attack = [0.; 2];
    let mut knock = [0.; 2];
    let mut tail = [0.; 2];
    for (i, (a, b)) in original.zip(damped).enumerate() {
        let energy = if i < rate / 200 {
            &mut attack
        } else if (rate / 50..rate / 18).contains(&i) {
            &mut knock
        } else if i > rate / 8 {
            &mut tail
        } else {
            continue;
        };
        energy[0] += a * a;
        energy[1] += b * b;
    }
    assert!(attack[1] > 0.4 * attack[0], "{attack:?}");
    // At 0.57x this overlaps the loudest part of the rifle report.
    assert!(knock[1] > knock[0], "{knock:?}");
    assert!(tail[1] < 0.01 * tail[0], "{tail:?}");
}

#[test]
fn directional_shot_tracks_turn_and_softens_rear() {
    let clip = AudioSource {
        bytes: Arc::from(&include_bytes!("../assets/shot-embassy.ogg")[..]),
    };
    let mut p = crate::sim::Player::default();
    let levels = |p: &crate::sim::Player, source: Vec3| {
        let (voice, _) = Voice::new(clip.clone(), source, p, 0.);
        let mut energy = [0.; 2];
        let mut last = 0.;
        let mut treble = 0.;
        for (i, x) in voice.decoder().take(24000).enumerate() {
            energy[i % 2] += x * x;
            if i % 2 == 0 {
                treble += (x - last) * (x - last);
                last = x;
            }
        }
        println!("channel energy {energy:?} transient {treble}");
        (energy, treble)
    };
    let (a, _) = levels(&p, p.eye() + Vec3::X);
    assert!(a[1] > 10. * a[0]);
    let (front, t) = levels(&p, p.eye() - Vec3::Z);
    assert_eq!(front[0], front[1]);
    assert!(levels(&p, p.eye() + Vec3::Z).1 < t);
    p.yaw = std::f32::consts::PI;
    let (b, _) = levels(&p, p.eye() + Vec3::X);
    assert!(b[0] > 10. * b[1]);
}

#[test]
fn walls_muffle_a_sound_and_a_doorway_lets_some_through() {
    use crate::sim::Range;
    let eye = vec3(0., 1.6, 0.);
    let open = Range::default();
    let mut wall = Range::default();
    wall.block("brick", vec3(0., 2., -5.), vec3(40., 4., 0.3), 0);
    // The same wall with a doorway from x = 1 to x = 2.6.
    let mut door = Range::default();
    door.block("brick", vec3(-9.5, 2., -5.), vec3(21., 4., 0.3), 0);
    door.block("brick", vec3(11.3, 2., -5.), vec3(17.4, 4., 0.3), 0);
    let behind = vec3(0., 1.6, -10.);
    assert_eq!(route(&open, eye, behind), Route::CLEAR);
    assert_eq!(route(&wall, eye, behind), SHUT);
    let jamb = route(&door, eye, behind);
    assert!(
        jamb.blocked && jamb.opening.is_some(),
        "round the door jamb"
    );
    // In line with the doorway the path is clear.
    assert_eq!(
        route(&door, vec3(1.8, 1.6, 0.), vec3(1.8, 1.6, -10.)),
        Route::CLEAR
    );
    // An impact on the near face of the wall is heard plainly.
    assert_eq!(route(&wall, eye, vec3(0., 1.2, -4.85)), Route::CLEAR);
}

#[test]
fn an_occluded_sound_is_quieter_and_darker_but_keeps_its_side() {
    let clip = AudioSource {
        bytes: Arc::from(&include_bytes!("../assets/shot-embassy.ogg")[..]),
    };
    let p = crate::sim::Player::default();
    let levels = |occlusion: f32| {
        let (voice, _) = Voice::new(
            clip.clone(),
            p.eye() + Vec3::X * 5. - Vec3::Z,
            &p,
            occlusion,
        );
        let (mut energy, mut treble, mut last) = ([0.; 2], 0., 0.);
        for (i, x) in voice.decoder().take(24000).enumerate() {
            energy[i % 2] += x * x;
            if i % 2 == 1 {
                treble += (x - last) * (x - last);
                last = x;
            }
        }
        (energy, treble)
    };
    let (clear, clear_treble) = levels(0.);
    let (bent, bent_treble) = levels(BENT);
    let (blocked, blocked_treble) = levels(1.);
    assert!(blocked[1] < bent[1] && bent[1] < clear[1]);
    assert!(blocked[1] < clear[1] * BLOCKED_GAIN * BLOCKED_GAIN * 1.01);
    // The high end goes faster than the level.
    assert!(blocked_treble / clear_treble < 0.5 * blocked[1] / clear[1]);
    assert!(bent_treble < clear_treble);
    // Still clearly on the right.
    for e in [clear, bent, blocked] {
        assert!(e[1] > 3. * e[0], "{e:?}");
    }
}

#[test]
fn masonry_loses_treble_progressively_with_distance() {
    let clip = AudioSource {
        bytes: Arc::from(&include_bytes!("../assets/impact-masonry.ogg")[..]),
    };
    let p = crate::sim::Player::default();
    let brightness = |meters| {
        let (mut voice, _) = Voice::new(clip.clone(), p.eye() + Vec3::NEG_Z, &p, 0.);
        voice.masonry_distance = meters;
        let (mut last, mut energy, mut change) = (0., 0., 0.);
        for x in voice.decoder().step_by(2) {
            change += (x - last) * (x - last);
            energy += x * x;
            last = x;
        }
        change / energy
    };
    let near = brightness(5.);
    let middle = brightness(45.);
    let far = brightness(100.);
    assert!(near > middle && middle > far && far > 0.);
}

/// Embassy with the listener inside the hall behind the double doors at
/// z = 9.06, facing them, and a shooter out on the street, 45° to the left
/// behind the façade.
#[cfg(test)]
fn embassy_hall(open: bool) -> (crate::sim::Range, crate::sim::Player, Vec3) {
    use crate::sim::{Level, maps::fixture};
    let mut map = fixture(Level::Embassy).to_range(Level::Embassy).unwrap();
    let doors: Vec<usize> = (0..map.doors().len())
        .filter(|&i| {
            let hinge = map.doors()[i].hinge;
            (hinge.z - 9.06).abs() < 0.01 && hinge.x > 30.
        })
        .collect();
    assert_eq!(doors.len(), 2, "the hall's double doors");
    if open {
        map.use_doors(&doors);
        for _ in 0..120 {
            map.swing_doors(&[]);
        }
    }
    let p = crate::sim::Player {
        feet: vec3(37., 0., 13.),
        yaw: 0.,
        ..default()
    };
    (map, p, vec3(31., 1.2, 7.))
}

#[cfg(test)]
fn shut_all(map: &mut crate::sim::Range) {
    let doors: Vec<usize> = (0..map.doors().len())
        .filter(|&i| map.doors()[i].open > 0.)
        .collect();
    map.use_doors(&doors);
    for _ in 0..120 {
        map.swing_doors(&[]);
    }
}

/// Energy per ear and the left ear's sample-to-sample change.
#[cfg(test)]
fn render(voice: &Voice, frames: usize) -> ([f32; 2], f32) {
    let (mut energy, mut treble, mut last) = ([0.; 2], 0., 0.);
    for (i, x) in voice.decoder().take(frames * 2).enumerate() {
        energy[i % 2] += x * x;
        if i % 2 == 0 {
            treble += (x - last) * (x - last);
            last = x;
        }
    }
    (energy, treble)
}

#[cfg(test)]
fn shot() -> AudioSource {
    AudioSource {
        bytes: Arc::from(&include_bytes!("../assets/shot-embassy.ogg")[..]),
    }
}

#[cfg(test)]
const SHUT: Route = Route {
    blocked: true,
    opening: None,
};

#[test]
fn a_clear_routed_sound_plays_exactly_as_before() {
    let p = crate::sim::Player::default();
    let source = p.eye() + vec3(3., 0., -2.);
    let (plain, _) = Voice::new(shot(), source, &p, 0.);
    let (routed, _) = Voice::routed(shot(), source, &p, Route::CLEAR);
    assert!(plain.decoder().take(48000).eq(routed.decoder().take(48000)));
}

#[test]
fn embassy_shot_arrives_through_the_open_doorway_and_hums_through_the_wall() {
    let (shut, p, source) = embassy_hall(false);
    let eye = p.eye();
    assert_eq!(route(&shut, eye, source), SHUT);
    let (open, _, _) = embassy_hall(true);
    let way = route(&open, eye, source);
    let opening = way.opening.expect("a way out through the open doors");
    assert!(way.blocked, "the façade still stands on the straight line");
    // The opening is seen through the doorway, between its jambs...
    let jambs = [vec3(35.2, 1.6, 9.06), vec3(38.8, 1.6, 9.06)].map(|j| bearing(j, eye, p.yaw));
    let towards = bearing(opening, eye, p.yaw);
    assert!(
        (jambs[0]..=jambs[1]).contains(&towards),
        "{towards} {jambs:?}"
    );
    // ...well to the right of where the shooter stands.
    assert!(towards > bearing(source, eye, p.yaw) + 0.4);

    let (heard_shut, shut_treble) = render(&Voice::routed(shot(), source, &p, SHUT).0, 12000);
    let (heard_open, open_treble) = render(&Voice::routed(shot(), source, &p, way).0, 12000);
    println!("shut {heard_shut:?} {shut_treble} open {heard_open:?} {open_treble}");
    // Through the wall alone it is dull and on the left.
    assert!(heard_shut[0] > 3. * heard_shut[1], "{heard_shut:?}");
    // The open doorway brings the sharp part, from nearly straight ahead.
    assert!(heard_open[0] + heard_open[1] > 2. * (heard_shut[0] + heard_shut[1]));
    assert!(
        open_treble > 3. * shut_treble,
        "{open_treble} {shut_treble}"
    );
    let lean = |e: [f32; 2]| e[0] / e[1];
    assert!(lean(heard_open) < 0.5 * lean(heard_shut));
    // A muffled share still comes from the shooter's side.
    assert!(heard_open[0] > heard_open[1]);
}

#[test]
fn a_door_that_shuts_mid_sound_glides_to_the_wall_without_a_dropout() {
    let (open, p, source) = embassy_hall(true);
    let way = route(&open, p.eye(), source);
    let (voice, emitter) = Voice::routed(shot(), source, &p, way);
    let mut stereo = voice.decoder();
    let rate = stereo.sample_rate().get() as usize;
    let before: Vec<f32> = stereo.by_ref().take(rate / 10 * 2).collect();
    assert!(before.iter().any(|x| x.abs() > 0.01));
    for (lane, values) in emitter.mix.0.iter().zip(SHUT.lanes(source, p.eye(), p.yaw)) {
        lane.store(values);
    }
    let start = stereo.paths[0].gain;
    let glide: Vec<f32> = stereo.by_ref().take(rate / 100 * 2).collect();
    // 10 ms on, the opening lane is fading, not gone, and the wall lane plays.
    let fading = stereo.paths[0].gain;
    assert!(fading < start && fading > 0.5 * start, "{start} {fading}");
    assert!((stereo.paths[1].gain - BLOCKED_GAIN).abs() < 1e-6);
    assert!(glide.iter().all(|x| x.is_finite()));
    assert!(glide.iter().map(|x| x * x).sum::<f32>() > 0.);
    // Within half a second only the wall is heard.
    let _ = stereo.by_ref().take(rate / 2 * 2).count();
    assert!(stereo.paths[0].gain < 1e-3, "{}", stereo.paths[0].gain);
}

#[test]
fn live_voices_follow_a_door_that_shuts() {
    use crate::sim::{Player, Range};
    let (open, p, source) = embassy_hall(true);
    let way = route(&open, p.eye(), source);
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Routes>()
        .init_resource::<super::Controls>()
        .insert_resource::<Player>(p.clone())
        .insert_resource::<Range>(open)
        .add_systems(Update, update);
    let (_, emitter) = Voice::routed(shot(), source, &p, way);
    let mix = emitter.mix.clone();
    app.world_mut().spawn(emitter);
    app.update();
    assert!(mix.0[0].load()[1] > 0.5, "the doorway is heard");
    shut_all(&mut app.world_mut().resource_mut::<Range>());
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(REROUTE_SECS));
    app.update();
    let [open_lane, wall_lane] = mix.0.each_ref().map(Lane::load);
    assert_eq!(open_lane[1], 0., "the doorway is shut");
    assert_eq!(wall_lane[1], BLOCKED_GAIN);
    assert_eq!(wall_lane[0], bearing(source, p.eye(), p.yaw));
}

#[test]
fn routes_reuse_detours_until_a_door_moves() {
    let (mut map, p, source) = embassy_hall(true);
    let mut routes = Routes::default();
    let first = routes.get(&map, p.eye(), source);
    assert_eq!(first, route(&map, p.eye(), source));
    // Rapid fire from the same spot, heard from the same spot.
    for _ in 0..10 {
        assert_eq!(routes.get(&map, p.eye(), source + Vec3::X * 0.01), first);
    }
    assert_eq!(routes.searches, 1);
    // A clear line never searches.
    assert_eq!(
        routes.get(&map, p.eye(), p.eye() - Vec3::Z * 2.),
        Route::CLEAR
    );
    assert_eq!(routes.searches, 1);
    shut_all(&mut map);
    assert_eq!(routes.get(&map, p.eye(), source), SHUT);
    assert_eq!(routes.searches, 2);
}

#[test]
fn a_sound_on_the_floor_above_stays_overhead_and_muffled() {
    use crate::sim::{Level, maps::fixture};
    let map = fixture(Level::Embassy).to_range(Level::Embassy).unwrap();
    let eye = vec3(4., 1.6, -22.);
    let above = vec3(4., 6.45, -22.);
    // No short way round the slab, so only the muffled part is heard, and
    // it comes from overhead rather than from a phantom opening.
    assert_eq!(route(&map, eye, above), SHUT);
    let p = crate::sim::Player {
        feet: eye - Vec3::Y * (crate::sim::Player::default().eye().y),
        ..default()
    };
    let lanes = SHUT.lanes(above, p.eye(), p.yaw);
    assert_eq!(lanes[0][1], 0.);
    assert_eq!(lanes[1][1], BLOCKED_GAIN);
}

#[test]
fn repeating_audio_tracks_a_listener_turn() {
    let clip = AudioSource {
        bytes: Arc::from(&include_bytes!("../assets/hit.ogg")[..]),
    };
    let p = crate::sim::Player::default();
    let (mut voice, emitter) = Voice::new(clip, p.eye() + Vec3::X, &p, 0.);
    let samples = voice.decoder().count();
    voice.looped = true;
    let mut stereo = voice.decoder();
    let energy = |stereo: &mut Stereo| {
        let mut ears = [0.; 2];
        for (i, sample) in stereo.take(samples).enumerate() {
            ears[i % 2] += sample * sample;
        }
        ears
    };
    emitter.mix.0[0].store([std::f32::consts::FRAC_PI_2, 1., 0.]);
    let first = energy(&mut stereo);
    emitter.mix.0[0].store([-std::f32::consts::FRAC_PI_2, 1., 0.]);
    let _ = energy(&mut stereo);
    let turned = energy(&mut stereo);
    assert!(first[1] > first[0] && turned[0] > turned[1]);
}
