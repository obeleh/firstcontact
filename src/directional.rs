//! Stereo cues for short positional sounds. The game thread publishes only
//! the azimuth. The audio thread owns all filter and delay history.
//!
//! Walls between the listener and a sound muffle it (#176): [`occlusion`]
//! traces the direct line and, when that is blocked, short detours round an
//! edge or through a doorway. A blocked sound plays quieter and darker in
//! both ears alike, so its direction still reads.
use bevy::{
    audio::{Decodable, Source},
    prelude::*,
};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use std::time::Duration;

#[derive(Asset, TypePath)]
pub struct Voice {
    pub(super) damp_metal: bool,
    pub(super) masonry_distance: f32,
    clip: AudioSource,
    angle: Arc<AtomicU32>,
    occlusion: f32,
}

/// Occlusion of a sound that reaches the listener only by bending round an
/// edge or through an opening.
pub const BENT: f32 = 0.5;
/// Share of the level an occluded sound keeps when fully blocked.
const BLOCKED_GAIN: f32 = 0.4;
/// Detour points sit this far from the listener or the source...
const DETOUR_REACH: [f32; 3] = [1.5, 3., 5.];
/// ...in this many directions round each.
const DETOUR_TURNS: usize = 12;

/// Whether nothing solid stands on the line from `a` to `b`. The last
/// stretch is left out, so a bullet's impact on a face still counts as
/// heard from that face's side.
fn clear(map: &crate::sim::Range, a: Vec3, b: Vec3) -> bool {
    let (dir, length) = (b - a).normalize_and_length();
    length < 0.3 || map.ray(a, dir, length - 0.25).is_none()
}

/// How much solid geometry stands between the listener at `eye` and a sound
/// at `source`: 0 on a clear line, [`BENT`] when a short detour round an edge
/// or through a doorway is clear, and 1 when the sound is shut out.
pub fn occlusion(map: &crate::sim::Range, eye: Vec3, source: Vec3) -> f32 {
    // Footsteps and impacts sit on a surface; listen just above it.
    let source = source + Vec3::Y * 0.3;
    if clear(map, eye, source) {
        return 0.;
    }
    for reach in DETOUR_REACH {
        for turn in 0..DETOUR_TURNS {
            let angle = turn as f32 / DETOUR_TURNS as f32 * std::f32::consts::TAU;
            let step = Vec3::new(angle.cos(), 0., angle.sin()) * reach;
            for corner in [eye + step, source + step] {
                if clear(map, eye, corner) && clear(map, corner, source) {
                    return BENT;
                }
            }
        }
    }
    1.
}

#[derive(Component)]
pub struct Emitter(Vec3, Arc<AtomicU32>);

fn bearing(source: Vec3, eye: Vec3, yaw: f32) -> f32 {
    let delta = Quat::from_rotation_y(-yaw) * (source - eye);
    if delta.xz().length_squared() < 0.0001 {
        0.
    } else {
        delta.x.atan2(-delta.z)
    }
}

impl Voice {
    /// A positional sound at `source`, muffled by `occlusion` (see [`occlusion`]).
    pub fn new(
        clip: AudioSource,
        source: Vec3,
        p: &crate::sim::Player,
        occlusion: f32,
    ) -> (Self, Emitter) {
        let angle = Arc::new(AtomicU32::new(bearing(source, p.eye(), p.yaw).to_bits()));
        (
            Self {
                clip,
                damp_metal: false,
                masonry_distance: 0.,
                angle: angle.clone(),
                occlusion: occlusion.clamp(0., 1.),
            },
            Emitter(source, angle),
        )
    }
}
pub fn update(p: Res<crate::sim::Player>, voices: Query<&Emitter>) {
    for Emitter(pos, angle) in &voices {
        angle.store(bearing(*pos, p.eye(), p.yaw).to_bits(), Ordering::Relaxed);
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

pub struct Stereo {
    steel: Option<Steel>,
    air: f32,
    input: <AudioSource as Decodable>::Decoder,
    angle: Arc<AtomicU32>,
    history: Vec<f32>,
    cursor: usize,
    filtered: [f32; 2],
    side: f32,
    rear: f32,
    occlusion: f32,
    right: Option<f32>,
}
impl Decodable for Voice {
    type Decoder = Stereo;
    fn decoder(&self) -> Stereo {
        let input = self.clip.decoder();
        let angle = f32::from_bits(self.angle.load(Ordering::Relaxed));
        let size = (input.sample_rate().get() as f32 * 0.00065).ceil() as usize + 2;
        Stereo {
            // Reuse the ear filters for air absorption. Clear within 8 m,
            // roughly 1 kHz cutoff straight ahead at 100 m.
            air: ((self.masonry_distance - 8.) / 92.).clamp(0., 1.)
                * input.sample_rate().get() as f32
                / 6900.,
            steel: self
                .damp_metal
                .then(|| Steel::new(input.sample_rate().get())),
            angle: self.angle.clone(),
            input,
            history: vec![0.; size],
            cursor: 0,
            filtered: [0.; 2],
            side: angle.sin(),
            rear: (-angle.cos()).max(0.),
            occlusion: self.occlusion,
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
        let angle = f32::from_bits(self.angle.load(Ordering::Relaxed));
        self.side += (angle.sin() - self.side) * 0.004;
        self.rear += ((-angle.cos()).max(0.) - self.rear) * 0.004;
        let mut pair = [0.; 2];
        for (ear, out) in pair.iter_mut().enumerate() {
            // The far ear hears a delayed, attenuated, darker transient.
            let pan = if ear == 0 { -self.side } else { self.side };
            let far = (-pan).max(0.);
            let delay = far * 0.00065 * self.input.sample_rate().get() as f32;
            let n = self.history.len();
            let a = (self.cursor + n - delay as usize) % n;
            let x = self.history[a].lerp(self.history[(a + n - 1) % n], delay.fract());
            // Walls take the top off both ears alike, which keeps the pan.
            let alpha = 1. / (1. + self.air + far * 1.6 + self.rear * 2.7 + self.occlusion * 6.);
            self.filtered[ear] += (x - self.filtered[ear]) * alpha;
            let gain = 1. - (1. - BLOCKED_GAIN) * self.occlusion;
            *out = self.filtered[ear] * (0.5 + 0.46 * pan).sqrt() * gain;
        }
        self.cursor = (self.cursor + 1) % self.history.len();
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
    assert_eq!(occlusion(&open, eye, behind), 0.);
    assert_eq!(occlusion(&wall, eye, behind), 1.);
    assert_eq!(occlusion(&door, eye, behind), BENT, "round the door jamb");
    // In line with the doorway the path is clear.
    assert_eq!(
        occlusion(&door, vec3(1.8, 1.6, 0.), vec3(1.8, 1.6, -10.)),
        0.
    );
    // An impact on the near face of the wall is heard plainly.
    assert_eq!(occlusion(&wall, eye, vec3(0., 1.2, -4.85)), 0.);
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
