//! Stereo cues for short positional sounds. The game thread publishes only
//! the azimuth. The audio thread owns all filter and delay history.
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
    clip: AudioSource,
    angle: Arc<AtomicU32>,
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
    pub fn new(clip: AudioSource, source: Vec3, p: &crate::sim::Player) -> (Self, Emitter) {
        let angle = Arc::new(AtomicU32::new(bearing(source, p.eye(), p.yaw).to_bits()));
        (
            Self {
                clip,
                angle: angle.clone(),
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

pub struct Stereo {
    input: <AudioSource as Decodable>::Decoder,
    angle: Arc<AtomicU32>,
    history: Vec<f32>,
    cursor: usize,
    filtered: [f32; 2],
    side: f32,
    rear: f32,
    right: Option<f32>,
}
impl Decodable for Voice {
    type DecoderItem = f32;
    type Decoder = Stereo;
    fn decoder(&self) -> Stereo {
        let input = self.clip.decoder();
        let angle = f32::from_bits(self.angle.load(Ordering::Relaxed));
        let size = (input.sample_rate() as f32 * 0.00065).ceil() as usize + 2;
        Stereo {
            angle: self.angle.clone(),
            input,
            history: vec![0.; size],
            cursor: 0,
            filtered: [0.; 2],
            side: angle.sin(),
            rear: (-angle.cos()).max(0.),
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
        let channels = self.input.channels();
        let mut sample = 0.;
        for _ in 0..channels {
            sample += self.input.next()? as f32;
        }
        self.history[self.cursor] = sample / (32768. * channels as f32);
        let angle = f32::from_bits(self.angle.load(Ordering::Relaxed));
        self.side += (angle.sin() - self.side) * 0.004;
        self.rear += ((-angle.cos()).max(0.) - self.rear) * 0.004;
        let mut pair = [0.; 2];
        for (ear, out) in pair.iter_mut().enumerate() {
            // The far ear hears a delayed, attenuated, darker transient.
            let pan = if ear == 0 { -self.side } else { self.side };
            let far = (-pan).max(0.);
            let delay = far * 0.00065 * self.input.sample_rate() as f32;
            let n = self.history.len();
            let a = (self.cursor + n - delay as usize) % n;
            let x = self.history[a].lerp(self.history[(a + n - 1) % n], delay.fract());
            let alpha = 1. / (1. + far * 1.6 + self.rear * 2.7);
            self.filtered[ear] += (x - self.filtered[ear]) * alpha;
            *out = self.filtered[ear] * (0.5 + 0.46 * pan).sqrt();
        }
        self.cursor = (self.cursor + 1) % self.history.len();
        self.right = Some(pair[1]);
        Some(pair[0])
    }
}
impl Source for Stereo {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        self.input.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.input.total_duration()
    }
}

#[test]
fn directional_shot_tracks_turn_and_softens_rear() {
    let clip = AudioSource {
        bytes: Arc::from(&include_bytes!("../assets/shot-embassy.ogg")[..]),
    };
    let mut p = crate::sim::Player::default();
    let levels = |p: &crate::sim::Player, source: Vec3| {
        let (voice, _) = Voice::new(clip.clone(), source, p);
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
